//! Three small things Sir keeps with J.A.I. (2026-11-13): a notebook ("note: …", "what did I
//! note about …"), a sleep timer ("stop the music in 30 minutes") and his own rules ("whenever
//! Minecraft starts, set the music to 20 percent").
//!
//! Notes and rules live in the kit's store. A rule's order is carried out as if Sir had typed
//! it (`StarkEvent::RunMacro`), so a rule can do whatever an order of his can; it is only
//! kept when its order is one J.A.I. knows, or "tell me" (he then says what happened). A rule
//! can wait on a sound too ("whenever I clap twice, …", "when you hear knocking, tell me"). The
//! sleep timer lets the master volume sink for a few seconds, pauses every player and puts the
//! volume back where it stood.

use crate::fleet::PcEvent;
use crate::kit::say;
use crate::sound_sense::Sound;
use chrono::Timelike;
use crate::pattern::{re, Regex};
use serde_json::{json, Value};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

// ---------------------------------------------------------------------------- notebook ----

const NOTE: &str = "note";

/// The note he took last.
pub fn latest() -> Option<String> {
    let (_, note, _) = crate::kit::list(NOTE).into_iter().max_by(|a, b| a.2.cmp(&b.2))?;
    note["text"].as_str().map(str::to_string)
}
pub const NOTEBOOK: &str = "kit_notebook";

static NOTE_ADD: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i)^\s*(?:(?:jai|jay)[,.]?\s+)?(?:please\s+)?(?:note(?:\s+down)?(?:\s+that)?|take\s+a\s+note(?:\s+that)?|make\s+a\s+note(?:\s+of|\s+that)?|write\s+down(?:\s+that)?|jot\s+down|new\s+note|notiere?(?:\s+dir)?(?:,?\s+dass)?|notiz|neue\s+notiz|schreib\s+(?:dir\s+)?auf(?:,?\s+dass)?)\s*[:,]?\s+(?P<text>.+?)\s*$")
});
static NOTE_SHOW: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:show|open|read)\s+(?:me\s+)?(?:my\s+|the\s+)?(?:notes|notebook)|(?:my\s+)?notebook|what\s+(?:are|is\s+in)\s+my\s+notes|(?:zeig\s+(?:mir\s+)?)?(?:meine\s+notizen|mein\s+notizbuch)|mache?\s+(?:meine\s+notizen|mein\s+notizbuch)\s+auf)$"));
/// "What did I note yesterday?", "show me today's notes".
static NOTE_DAY: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^what\s+(?:did|have)\s+i\s+(?:noted?|write\s+down|written\s+down)\s+(yesterday|today)$|^(?:what\s+are|show|show\s+me|read|read\s+me)\s+(?:my\s+|the\s+)?notes\s+(?:from|of)\s+(yesterday|today)$|^(?:what\s+are|show|show\s+me|read|read\s+me)\s+(yesterday|today)s\s+notes$|^was\s+habe\s+ich\s+(gestern|heute)\s+notiert$")
});
static NOTE_SEARCH: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^what\s+did\s+i\s+(?:note|write\s+down|jot\s+down)\s+(?:about|on|for)\s+(.+)$|^(?:search|look\s+in|find\s+in)\s+(?:my\s+)?notes\s+(?:for\s+)?(.+)$|^was\s+habe\s+ich\s+(?:zu|über)\s+(.+?)\s+notiert$")
});
/// "What's the last note?", "read me my last note".
static NOTE_LAST: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:whats|what\s+(?:is|was)|read|show|read\s+me|show\s+me|was\s+(?:ist|war)|lies(?:\s+mir)?|zeig(?:\s+mir)?)\s+)?(?:the\s+|my\s+|meine\s+|die\s+)?(?:last|latest|newest|letzte|neueste)\s+(?:note|notiz)(?:\s+vor)?$|^what\s+did\s+i\s+(?:just\s+|last\s+)?(?:note|write\s+down|jot\s+down)(?:\s+last)?$"));
static NOTE_DELETE_LAST: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:delete|remove|scratch)\s+(?:the\s+|my\s+)?last\s+note$|^lösche?\s+die\s+letzte\s+notiz$"));
static NOTE_CLEAR: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:delete|clear|remove)\s+all\s+(?:of\s+)?(?:my\s+)?notes$|^lösche?\s+alle\s+(?:meine\s+)?notizen$"));

/// "Write that down for me", "schreib das auf": what was just said.
static NOTE_THAT: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:(?:write|note|jot) (?:that|this|it) down|(?:make|take) (?:a )?note of (?:that|this|it)|(?:note|jot down|write down) (?:that|this)|(?:put|write|add|save) (?:that|this|it) (?:in|into|to) (?:my |the )?(?:notes|notebook)|schreib(?:e)?(?: mir| dir)? das(?: mal)? auf|notiere?(?: mir| dir)? das)(?: for me| für mich)?$")
});

/// What "that" is: his question with the answer to it, or his own remark.
pub(crate) fn what_was_said(said: &str, answer: &str) -> String {
    let asked = said.trim_end().ends_with('?') || crate::intents::only_asks(said);
    let answer = answer.split("\nSpoken: ").next().unwrap_or_default().trim();
    let line = if asked && !answer.is_empty() { format!("{} {answer}", said.trim()) } else { said.trim().to_string() };
    crate::crash_guard::clip(&line, 600).to_string()
}

/// "Note: buy milk", "show my notes", "what did I note about the exam", "delete the last note".
pub fn notebook_command(s: &str, original: &str) -> Option<Value> {
    if NOTE_SHOW.is_match(s) {
        return Some(json!({"action": "show"}));
    }
    if let Some(c) = NOTE_DAY.captures(s) {
        let day = c.iter().flatten().last()?.as_str();
        return Some(json!({"action": "show", "day": if matches!(day, "yesterday" | "gestern") { "yesterday" } else { "today" }}));
    }
    if let Some(c) = NOTE_SEARCH.captures(s) {
        return Some(json!({"action": "show", "query": c.get(1).or(c.get(2)).or(c.get(3))?.as_str().trim()}));
    }
    if NOTE_LAST.is_match(s) {
        return Some(json!({"action": "show", "last": true}));
    }
    if NOTE_DELETE_LAST.is_match(s) {
        return Some(json!({"action": "delete_last"}));
    }
    if NOTE_CLEAR.is_match(s) {
        return Some(json!({"action": "clear"}));
    }
    if NOTE_THAT.is_match(s) {
        return Some(json!({"action": "add", "from_last_reply": true}));
    }
    // ("Note that my locker code is 4512", "make a note that …": what he is to remember for
    // good is the older order, his long-term memory.)
    if crate::intents::is_memory_command(original) || crate::intents::is_memory_command(s) {
        return None;
    }
    let text = NOTE_ADD.captures(original)?.name("text")?.as_str().trim();
    // ("Note that down" is about something said before, not a note of three words.)
    (text.chars().count() >= 3 && !matches!(crate::ear::words(text).join(" ").as_str(), "that" | "this" | "it" | "down" | "that down" | "this down" | "it down" | "das" | "das auf" | "auf")).then(|| json!({"action": "add", "text": text}))
}

/// What is still open on a list of his ("what's on my shopping list?"): that one, or the latest
/// where he only says "the list".
pub fn read_list(widgets: &[crate::widgets::DynamicWidgetSpec], args: &Value) -> Result<String, String> {
    use crate::widgets::WidgetKind::Checklist;
    let list = args["list"].as_str().unwrap_or("Checklist");
    let of = |w: &crate::widgets::DynamicWidgetSpec| match &w.kind {
        Checklist { items } => Some((w.title.clone(), items.clone())),
        _ => None,
    };
    // ("What lists do I have?")
    if args["action"] == "lists" {
        let all: Vec<_> = widgets.iter().filter_map(of).collect();
        let each: Vec<String> = all
            .iter()
            .map(|(title, items)| {
                let still = match items.iter().filter(|i| !i.done).count() {
                    _ if items.is_empty() => ", still empty".to_string(),
                    0 => ", all ticked off".to_string(),
                    1 => " with one thing".to_string(),
                    n => format!(" with {n} things"),
                };
                format!("the {}{still}", title.to_lowercase())
            })
            .collect();
        return Ok(match all.len() {
            0 => say("No list yet.", "None yet, Sir."),
            n => say(each.iter().map(|one| crate::pim::capitalise(one.trim_start_matches("the "))).collect::<Vec<_>>().join("\n"), format!("{}, Sir: {}.", if n == 1 { "One".to_string() } else { n.to_string() }, crate::briefing::join_and(&each))),
        });
    }
    let named = widgets.iter().rev().filter_map(of).find(|(title, _)| title.eq_ignore_ascii_case(list));
    let Some((title, items)) = named.or_else(|| widgets.iter().rev().find_map(of).filter(|_| list == "Checklist")) else {
        return Err(format!("There is no {} yet, Sir.", list.to_lowercase()));
    };
    // ("Is milk on my shopping list?")
    if let Some(item) = args["item"].as_str() {
        let wanted = item.to_lowercase();
        let there = items.iter().filter(|i| i.text.to_lowercase().contains(&wanted)).max_by_key(|i| !i.done);
        return Ok(match there {
            Some(i) if i.done => say(format!("[x] {}", i.text), "It was, Sir. It's ticked off."),
            Some(i) => say(format!("[ ] {}", i.text), "Yes, Sir, it's on there."),
            None => {
                let question = "No, Sir. Shall I add it?";
                crate::ask_first::hold(question, "create_or_update_widget", &json!({ "type": "Checklist", "title": title, "add_items": [{ "text": item }] }), question);
                say(question, question)
            }
        });
    }
    let open: Vec<&str> = items.iter().filter(|i| !i.done).map(|i| i.text.as_str()).collect();
    // ("How many things are on it?")
    let count = if args["count"] == true && open.len() > 1 { format!("{}: ", open.len()) } else { String::new() };
    let spoken = match open.split_last() {
        _ if items.is_empty() => "Nothing is on it, Sir.".to_string(),
        None => "Everything on it is ticked off, Sir.".to_string(),
        Some((one, [])) => format!("Only {one}, Sir."),
        Some((last, rest)) => format!("{count}{} and {last}, Sir.", rest.join(", ")),
    };
    let shown: Vec<String> = items.iter().map(|i| format!("{} {}", if i.done { "[x]" } else { "[ ]" }, i.text)).collect();
    Ok(say(format!("{title}\n{}", shown.join("\n")), crate::pim::capitalise(&spoken)))
}

/// The notes as they stand in the block: the newest first, each with its day and time. With
/// `query`, only those that hold all its words; with `day`, only that day's.
pub fn notes_text(query: Option<&str>, day: Option<&str>) -> (String, usize) {
    let wanted: Vec<String> = query.map(crate::docs::content_words).unwrap_or_default();
    let on = day.map(|day| (chrono::Local::now().date_naive() - chrono::Duration::days(i64::from(day == "yesterday"))).to_string());
    let notes: Vec<String> = crate::kit::list(NOTE)
        .into_iter()
        .rev()
        .filter(|(_, v, at)| {
            let text = v["text"].as_str().unwrap_or("").to_lowercase();
            wanted.iter().all(|w| text.contains(w.as_str())) && on.as_ref().is_none_or(|on| at.starts_with(on.as_str()))
        })
        .map(|(_, v, at)| format!("{}\n    {}", at.get(..16).unwrap_or(&at), v["text"].as_str().unwrap_or("")))
        .collect();
    let n = notes.len();
    (notes.join("\n\n"), n)
}

/// The newest thing he was told to note: out of the notebook, or what "note that …" kept as a fact.
pub fn last_note(ctx: &crate::tools::ToolContext) -> Result<String, String> {
    let note = crate::kit::list(NOTE).pop().map(|(_, note, at)| (at, note["text"].as_str().unwrap_or("").to_string()));
    let facts = ctx.memory.recall(None, None, 200).unwrap_or_default().into_iter().filter(|fact| !matches!(fact.category.as_str(), "persona" | "preference"));
    let fact = facts.max_by(|a, b| a.updated_at.cmp(&b.updated_at)).and_then(|fact| {
        let at = chrono::DateTime::parse_from_rfc3339(&fact.updated_at).ok()?.with_timezone(&chrono::Local);
        Some((at.format("%Y-%m-%d %H:%M:%S%.3f").to_string(), crate::facts::to_him(&fact.value).unwrap_or(fact.value)))
    });
    let (at, text) = note.into_iter().chain(fact).max().ok_or("The notebook is empty, Sir.")?;
    let text = capitalised(&text);
    Ok(say(format!("{}\n{text}", at.get(..16).unwrap_or(&at)), &text))
}

/// What stands in the notebook: each note's key and its words.
pub(crate) fn noted() -> Vec<(String, String)> {
    crate::kit::list(NOTE).into_iter().map(|(key, v, _)| (key, v["text"].as_str().unwrap_or("").to_string())).collect()
}

/// Takes one note out of the notebook.
pub(crate) fn forget(key: &str) {
    crate::kit::remove(NOTE, key);
    if crate::kit::text_is_up(NOTEBOOK) {
        crate::kit::show_text(NOTEBOOK, "Notebook // your notes", &notes_text(None, None).0, [460.0, 440.0]);
    }
}

pub fn notebook(args: &Value) -> Result<String, String> {
    match args["action"].as_str().unwrap_or("show") {
        "add" => {
            let text = args["text"].as_str().unwrap_or("").trim();
            if text.is_empty() {
                return Err("What shall I note, Sir?".to_string());
            }
            crate::kit::put(NOTE, &crate::kit::stamp(), &json!({"text": text}))?;
            if crate::kit::text_is_up(NOTEBOOK) {
                crate::kit::show_text(NOTEBOOK, "Notebook // your notes", &notes_text(None, None).0, [460.0, 440.0]);
            }
            Ok(say(format!("Noted: {text}"), "Noted, Sir."))
        }
        "delete_last" => match noted().pop() {
            Some((key, text)) => {
                forget(&key);
                Ok(say(format!("Deleted the note: {text}"), "The last note is gone, Sir."))
            }
            None => Err("There is no note to delete, Sir.".to_string()),
        },
        "clear" => {
            let n = crate::kit::clear(NOTE);
            crate::kit::close_text(NOTEBOOK);
            Ok(say(format!("{n} notes deleted."), if n == 0 { "The notebook was empty, Sir.".to_string() } else { format!("All {n} notes are gone, Sir.") }))
        }

        _ => {
            let (query, day) = (args["query"].as_str().filter(|q| !q.trim().is_empty()), args["day"].as_str());
            let (text, n) = notes_text(query, day);
            if n == 0 {
                return Ok(match (query, day) {
                    (Some(q), _) => say(format!("No note about \"{q}\"."), format!("I find no note about {q}, Sir.")),
                    (None, Some(day)) => say(format!("No note of {day}."), format!("You noted nothing {day}, Sir.")),
                    (None, None) => say("The notebook is empty.", "Your notebook is empty, Sir."),
                });
            }
            let title = match (query, day) {
                (Some(q), _) => format!("Notebook // about {q}"),
                (None, Some(day)) => format!("Notebook // {day}"),
                (None, None) => "Notebook // your notes".to_string(),
            };
            crate::kit::show_text(NOTEBOOK, &title, &text, [460.0, 440.0]);
            Ok(say(text, format!("{n} note{}, Sir. On the board.", if n == 1 { "" } else { "s" })))
        }
    }
}

// ------------------------------------------------------------------- where things are ----

/// Where Sir said a thing is: the thing (lower case) → {said, at}.
const PLACE: &str = "put_away";
const PREP: &str = r"in|on|under|behind|inside|next\s+to|at|im|in\s+der|in\s+den|auf|auf\s+dem|auf\s+der|unter|unterm|hinter|neben|am";

static PUT: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        r"^i\s+(?:put|left|placed|stored|hid|have\s+put|ve\s+put)\s+(?:my\s+|the\s+)?(?P<a>.+?)\s+(?P<pa>{PREP})\s+(?P<wa>.+)$|^my\s+(?P<b>.+?)\s+(?P<vb>is|are|s)\s+(?P<pb>{PREP})\s+(?P<wb>.+)$|^ich\s+habe?\s+(?:mein(?:e|en)?\s+|die\s+|den\s+|das\s+)?(?P<c>.+?)\s+(?P<pc>{PREP})\s+(?P<wc>.+?)\s+(?:gelegt|getan|gestellt|gepackt|versteckt|gelassen)$|^mein(?:e)?\s+(?P<d>.+?)\s+(?P<vd>ist|sind|liegt|liegen|steht|stehen)\s+(?P<pd>{PREP})\s+(?P<wd>.+)$"
    ))
});
static WHERE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^where\s+(?:did|have)\s+i\s+(?:put|left|leave|placed|place|stored|store|hid|hide)\s+(?:my\s+|the\s+)?(?P<a>.+)$|^wo\s+habe?\s+ich\s+(?:mein(?:e|en)?\s+|die\s+|den\s+|das\s+)?(?P<b>.+?)\s+(?:hingelegt|gelegt|gelassen|hingetan|hingestellt|versteckt)$")
});
static WHERE_IS: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:where\s+(?:is|are|s)|wheres|wo\s+(?:ist|sind|liegt|liegen))\s+(?:my|our|mein|meine|(?P<the>the|der|die|das))\s+(?P<a>.+)$"));

/// "Where is my bike?", of a thing whose place he told: that place, unless the camera has seen it since.
pub fn kept_where(s: &str) -> Option<Value> {
    let asked = place_command(s).filter(|a| a["action"] == "where")?;
    let (_, at) = kept_place(asked["thing"].as_str()?)?;
    (!crate::room_camera::seen_since(s, &at)).then_some(asked)
}

/// The thing as it is kept: without a plural "s" a question may drop or add.
fn thing_key(thing: &str) -> String {
    let thing = thing.trim().to_lowercase();
    thing.strip_suffix('s').filter(|t| t.chars().count() >= 3).unwrap_or(&thing).to_string()
}

fn kept_place(thing: &str) -> Option<(Value, String)> {
    let key = thing_key(thing);
    // (The thing itself before one like it: "my keys" are not the car keys he spoke of later.)
    let kept = crate::kit::list(PLACE);
    let like = |k: &str| k.contains(&key) || key.contains(k);
    kept.iter().rev().find(|(k, _, _)| *k == key).or_else(|| kept.iter().rev().find(|(k, _, _)| like(k))).map(|(_, v, at)| (v.clone(), at.clone()))
}

/// Every thing he told the place of, with his words for it ("your keys are in the kitchen").
pub fn kept_places() -> Vec<(String, String)> {
    crate::kit::list(PLACE).into_iter().filter_map(|(thing, v, _)| Some((thing, v["said"].as_str()?.to_string()))).collect()
}

/// "Where did I put the spare key", of a thing that has no place here.
pub fn nowhere_kept(s: &str) -> bool {
    WHERE.captures(s.trim_end_matches(['?', '.', '!'])).and_then(|c| c.name("a").or(c.name("b"))).is_some_and(|thing| kept_place(thing.as_str().trim()).is_none())
}

/// "My keys are in the top drawer", "I put the charger behind the TV", "ich habe den Schlüssel
/// in die Schublade gelegt"; "where did I put my keys", "wo ist mein Ladekabel". "Where is my
/// X" is only his when he told J.A.I. where X is: else it is a question for the rest of him.
pub fn place_command(s: &str) -> Option<Value> {
    let s = s.trim_end_matches(['?', '.', '!']);
    // ("The spare batteries are in the kitchen drawer": his own, as "my batteries" are.)
    let his = ["the spare ", "the extra ", "the other "].iter().find(|w| s.starts_with(**w)).map(|w| s.replacen(*w, &format!("my {}", &w[4..]), 1));
    let s = his.as_deref().unwrap_or(s);
    let pick = |c: &regex::Captures, names: &[&str]| names.iter().find_map(|n| c.name(n)).map(|m| m.as_str().trim().to_string());
    if let Some(c) = WHERE.captures(s) {
        return Some(json!({"action": "where", "thing": pick(&c, &["a", "b"])?}));
    }
    if let Some(c) = WHERE_IS.captures(s) {
        let thing = pick(&c, &["a"])?;
        // ("Where is the hammer?": the very thing he told the place of, nothing like it.)
        if c.name("the").is_some() && !kept_places().iter().any(|(kept, _)| *kept == thing_key(&thing)) {
            return None;
        }
        return kept_place(&thing).map(|_| json!({"action": "where", "thing": thing}));
    }
    let c = PUT.captures(s)?;
    let thing = pick(&c, &["a", "b", "c", "d"])?;
    // ("I put a pizza in the oven" is his pizza.)
    let thing = ["a ", "an ", "some ", "ein ", "eine ", "einen ", "etwas "].iter().find_map(|a| thing.strip_prefix(a)).map_or(thing.clone(), str::to_string);
    let mut place = pick(&c, &["wa", "wb", "wc", "wd"])?;
    let prep = pick(&c, &["pa", "pb", "pc", "pd"])?;
    // A place is "the drawer", "my bag", "im Auto": "my phone is on silent", "my PC is in game
    // mode" and "my name is in the credits" are not a thing put somewhere.
    const ARTICLE: &[&str] = &["the", "my", "a", "his", "her", "our", "der", "die", "das", "dem", "den", "meinem", "meiner", "meine", "meinen", "einer", "einem"];
    let placed = matches!(prep.as_str(), "im" | "am" | "unterm") || place.split_whitespace().next().is_some_and(|w| ARTICLE.contains(&w));
    if !placed || thing.split_whitespace().count() > 4 || matches!(thing.as_str(), "name" | "turn" | "birthday" | "head" | "life" | "mind" | "heart") {
        return None;
    }
    let german = c.name("c").or(c.name("d")).is_some();
    if c.name("c").is_some() {
        // ("… in die Schublade gelegt": where it lies now is "in der Schublade".)
        for (to, now) in [("die ", "der "), ("den ", "dem ")] {
            if let Some(rest) = place.strip_prefix(to) {
                place = format!("{now}{rest}");
            }
        }
    }
    let verb = pick(&c, &["vb", "vd"]).map(|v| if v == "s" { "is".to_string() } else { v }).unwrap_or_else(|| (if german { "liegt" } else if thing.ends_with('s') { "are" } else { "is" }).to_string());
    let said = if german { format!("{thing} {verb} {prep} {place}") } else { format!("your {thing} {verb} {prep} {place}") };
    Some(json!({"action": "put", "thing": thing, "said": said, "german": german}))
}

/// "today at 18:04", "yesterday at 7:30", "on Monday", "on 3 November".
pub(crate) fn when_said(at: &str, now: chrono::NaiveDateTime) -> String {
    let Ok(at) = chrono::NaiveDateTime::parse_from_str(at.get(..19).unwrap_or(at), "%Y-%m-%d %H:%M:%S") else { return "earlier".to_string() };
    match (now.date() - at.date()).num_days() {
        0 => format!("today at {}", at.format("%H:%M")),
        1 => format!("yesterday at {}", at.format("%H:%M")),
        2..=6 => format!("on {}", at.format("%A")),
        _ => format!("on {}", at.format("%-d %B")),
    }
}

pub fn place(args: &Value) -> Result<String, String> {
    let thing = args["thing"].as_str().unwrap_or("").trim();
    if thing.is_empty() {
        return Err("Which thing, Sir?".to_string());
    }
    if args["action"] == "put" {
        let said = args["said"].as_str().unwrap_or(thing);
        crate::kit::put(PLACE, &thing_key(thing), &json!({"said": said}))?;
        return Ok(say(format!("Kept: {said}."), if args["german"] == true { "Gemerkt, Sir." } else { "Noted, Sir." }));
    }
    if args["action"] == "forget" {
        let (key, said) = kept_places().into_iter().find(|(key, _)| *key == thing_key(thing)).ok_or("You haven't told me where that is, Sir.")?;
        crate::kit::remove(PLACE, &key);
        return Ok(say(format!("Forgotten: {said}."), "Forgotten, Sir."));
    }
    match kept_place(thing) {
        Some((v, at)) => {
            let said = v["said"].as_str().unwrap_or("").to_string();
            let when = when_said(&at, chrono::Local::now().naive_local());
            Ok(say(format!("You said {said}. That was {when}."), format!("You said {said}, Sir. That was {when}.")))
        }
        None => Ok(say(format!("You haven't told me where {thing} is."), format!("You haven't told me where you put {thing}, Sir."))),
    }
}

// --------------------------------------------------------------------------- birthdays ----
// "Max's birthday is on 3 March" / "Max hat am 3. März Geburtstag" keeps the day; "when is
// Max's birthday?" reads it; the butler notes it the evening before and on the morning.

const BIRTHDAY: &str = "birthday";
const WHO: &str = r"(?P<who>\p{L}[\p{L}.' -]{0,40}?)";

/// The name Sir's own birthday is kept under.
const SIR: &str = "you";

fn whose(name: &str) -> String {
    if name == SIR { "your".into() } else { format!("{name}'s") }
}

/// (pattern, German): the orders that keep a birthday; `who` and `date` are captured.
static BIRTHDAY_SET: LazyLock<Vec<(Regex, bool)>> = LazyLock::new(|| {
    [
        (r"^(?:(?:please |can you |could you |would you )?(?:remember |note |don'?t forget ))?(?:that )?{WHO}(?:'s|') birthday is (?:on )?(?P<date>.+)$", false),
        (r"^{WHO} has (?:(?:his|her|their) )?birthday on (?P<date>.+)$", false),
        (r"^(?:merk dir,? (?:dass )?)?{WHO} hat am (?P<date>.+?) geburtstag$", true),
        (r"^(?:der )?geburtstag von {WHO} ist am (?P<date>.+)$", true),
        (r"^{WHO}'? geburtstag ist am (?P<date>.+)$", true),
        (r"^(?:please |can you )?(?:mark|note|save|remember|enter|put)(?: down)? (?P<date>.+?) as {WHO}(?:'s|') birthday$", false),
        (r"^(?:please |can you )?(?:add|save|put|note|enter|remember)(?: down)? {WHO}(?:'s|') birthday (?:on |as |for |is |to )+(?P<date>.+?)(?: (?:in|into|on|to) (?:my|the) calendar)?$", false),
        // ("It's my mother's birthday today": today's date.)
        (r"^(?:it'?s|it is|today is|today's) {WHO}(?:'s|') birthday(?: today)?$", false),
        // (Sir's own: nobody is named.)
        (r"^(?:(?:please |can you |could you |would you )?(?:remember |note |don'?t forget ))?(?:that )?(?:my birthday is|i was born|i have (?:my )?birthday) (?:on )?(?P<date>.+)$", false),
        (r"^(?:it'?s|it is|today is|today's) my birthday(?: today)?$", false),
        (r"^(?:merk dir,? )?(?:mein geburtstag ist|ich habe?) am (?P<date>.+?)(?: geburtstag)?$", true),
        (r"^ich bin am (?P<date>.+?) geboren$", true),
        (r"^ich habe? heute geburtstag$", true),
    ]
    .into_iter()
    .map(|(p, german)| (re(&p.replace("{WHO}", WHO)), german))
    .collect()
});
static BIRTHDAY_ASK: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [r"^when(?:'s| is) {WHO}(?:'s|') birthday$", r"^when does {WHO} have (?:(?:his|her|their) )?birthday$", r"^when(?:'s| is) the birthday of {WHO}$", r"^is {WHO}(?:'s|') birthday (?:on|in) .+$", r"^wann hat {WHO} geburtstag$", r"^wann ist {WHO}'? geburtstag$", r"^wann ist der geburtstag von {WHO}$",
        r"^when(?:'s| is) my birthday$", r"^when do i have (?:my )?birthday$", r"^wann (?:habe? ich|ist mein) geburtstag$",
        r"^how (?:many (?:more )?(?:days|weeks)|long)(?: is it| are there| left)? (?:until|till|to|before) (?:my|{WHO}(?:'s|')) birthday$",
        r"^wie (?:viele tage|lange)(?: (?:noch|sind es noch|ist es noch|dauert es noch))? bis (?:zu )?(?:meinem|{WHO}'?) geburtstag$"]
        .into_iter()
        .map(|p| re(&p.replace("{WHO}", WHO)))
        .collect()
});
static DAY_MONTH: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    let months = crate::weather_history::MONTHS;
    [
        format!(r"^(?:the )?(?P<d>\d{{1,2}})(?:st|nd|rd|th|\.)?(?: of)? (?P<m>{months})\.?(?:,? (?P<y>\d{{4}}))?$"),
        format!(r"^(?P<m>{months})\.? (?:the )?(?P<d>\d{{1,2}})(?:st|nd|rd|th)?(?:,? (?P<y>\d{{4}}))?$"),
        r"^(?P<d>\d{1,2})\.(?P<n>\d{1,2})\.(?P<y>\d{4})?$".to_string(),
    ]
    .iter()
    .map(|p| re(p))
    .collect()
});

/// "3 March", "March 3rd, 2008", "the 3rd of March", "3. März", "03.03.2008" as (month, day, year).
pub fn day_month(text: &str) -> Option<(u32, u32, Option<i32>)> {
    let text = text.trim().trim_end_matches(['.', ',']).trim();
    let text = if text.ends_with(|c: char| c.is_ascii_digit()) && text.matches('.').count() == 1 { format!("{text}.") } else { text.to_string() };
    let c = DAY_MONTH.iter().find_map(|r| r.captures(&text))?;
    let month = match c.name("m") {
        Some(m) => crate::weather_history::month_of(m.as_str())?,
        None => c.name("n")?.as_str().parse().ok()?,
    };
    let day: u32 = c.name("d")?.as_str().parse().ok()?;
    let year = c.name("y").and_then(|y| y.as_str().parse().ok());
    chrono::NaiveDate::from_ymd_opt(year.unwrap_or(2024), month, day).map(|_| (month, day, year))
}

/// The birthday's next day from `today` on (29 February falls on the 28th in other years).
pub fn next_birthday(today: chrono::NaiveDate, month: u32, day: u32) -> chrono::NaiveDate {
    use chrono::Datelike;
    let on = |y: i32| chrono::NaiveDate::from_ymd_opt(y, month, day).or_else(|| chrono::NaiveDate::from_ymd_opt(y, month, day.saturating_sub(1))).unwrap_or(today);
    let this = on(today.year());
    if this >= today { this } else { on(today.year() + 1) }
}

/// The name as he typed it (its own capitals), from the lowercase match.
fn name_as_typed(original: &str, lower: &str, who: regex::Match) -> String {
    match original.get(who.range()).filter(|_| original.len() == lower.len()) {
        Some(typed) => typed.trim().to_string(),
        None => who.as_str().split_whitespace().map(capitalised).collect::<Vec<_>>().join(" "),
    }
}

pub fn birthday_command(original: &str) -> Option<Value> {
    // ("Whose birthday is it today?", "any birthdays this week?", "wer hat als Nächstes Geburtstag?")
    static WHOSE: LazyLock<Vec<Regex>> = LazyLock::new(|| {
        const WHEN: &str = r"(?P<when>today|tomorrow|this week|next week|this month|next month|next|soon|coming up|heute|morgen|diese woche|nächste woche|diesen monat|als nächstes|bald)";
        [
            r"^whose birthdays? (?:is|s|are|comes?) (?:it )?{WHEN}$",
            r"^who has (?:(?:their|a|his|her) )?(?:next )?birthday {WHEN}$",
            r"^(?:(?:are|is) there |do (?:i|we) have |does (?:anyone|anybody|someone) have (?:a |their )?|is it (?:anyone|anybody|someone)(?:'?s)? )?(?:any(?:one|body)?(?:'?s)? )?(?:upcoming )?birthdays?(?: are)? {WHEN}$",
            r"^(?:when is|when's|whens|what is|what's|whats|who has) the next birthday$",
            r"^(?:list|show|show me|tell me|what are|whats|what's|which)(?: all)?(?: (?:my|the|of the))? (?:(?:upcoming|next|coming) )?birthdays?(?: (?:do )?you (?:know|have|remember))?$",
            r"^wer hat (?:(?:hier|bei uns) )?{WHEN} geburtstag$",
            r"^hat (?:(?:heute|morgen|bald|diese woche) )?(?:jemand|irgendwer)(?: {WHEN})? geburtstag$",
            r"^welche geburtstage (?:stehen an|kommen|kennst du|gibt es)$",
        ]
        .iter()
        .map(|p| re(&p.replace("{WHEN}", WHEN)))
        .collect()
    });
    let typed = original.trim().trim_end_matches(['?', '!']).trim().replace('’', "'");
    let lower = typed.to_lowercase();
    if WHOSE.iter().any(|r| r.is_match(&lower)) {
        return Some(match days_asked(&lower, chrono::Local::now().date_naive()) {
            Some((from, to)) => json!({"action": "coming", "from": from, "to": to}),
            None => json!({"action": "coming"}),
        });
    }
    // ("My brother's birthday": one of his people is kept as "your brother".)
    static OF_HIS: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:my|our|mein|meine|meines|meiner) (?:(?:little|big|older|younger|elder|best|old|kleiner?|großer?|ältere[rs]?|jüngere[rs]?|beste[rs]?) )?(?:(?:step|grand|half|god)?(?:brother|sister|mother|father|son|daughter|parents)|mum|mom|dad|grandma|grandpa|granny|gran|aunt|uncle|cousin|nephew|niece|wife|husband|girlfriend|boyfriend|friend|partner|dog|cat|teacher|boss|neighbour|neighbor|bruder|schwester|mutter|vater|mama|papa|oma|opa|tante|onkel|cousine|freund|freundin|frau|mann|sohn|tochter|hund|katze)s?$"));
    let kept_as = |who: regex::Match| match who.as_str().split_once(' ') {
        Some((_, kin)) if OF_HIS.is_match(who.as_str()) => format!("your {kin}"),
        _ => name_as_typed(&typed, &lower, who),
    };
    let not_a_name = |who: &str| !OF_HIS.is_match(who) && matches!(who.split_whitespace().next().unwrap_or(""), "my" | "your" | "his" | "her" | "their" | "its" | "our" | "the" | "a" | "mein" | "meine" | "dein" | "deine" | "sein" | "seine" | "ihr" | "ihre" | "unser" | "der" | "die" | "das" | "it" | "es");
    for (r, german) in BIRTHDAY_SET.iter() {
        let Some(c) = r.captures(&lower) else { continue };
        let (who, date) = (c.name("who"), c.name("date").map_or("today", |date| date.as_str()));
        if who.is_some_and(|who| not_a_name(who.as_str())) {
            continue;
        }
        let now = chrono::Local::now().date_naive();
        let (month, day, year) = if date == "today" { (chrono::Datelike::month(&now), chrono::Datelike::day(&now), None) } else { day_month(date)? };
        return Some(json!({"action": "set", "name": who.map_or(SIR.into(), kept_as), "month": month, "day": day, "year": year, "german": german}));
    }
    let c = BIRTHDAY_ASK.iter().find_map(|r| r.captures(&lower))?;
    let who = c.name("who");
    (!who.is_some_and(|who| not_a_name(who.as_str()))).then(|| json!({"action": "when", "name": who.map_or(SIR.into(), kept_as)}))
}

/// Every kept birthday: (name, month, day, year).
pub fn birthdays() -> Vec<(String, u32, u32, Option<i32>)> {
    crate::kit::list(BIRTHDAY)
        .into_iter()
        .filter_map(|(_, v, _)| Some((v["name"].as_str()?.to_string(), v["month"].as_u64()? as u32, v["day"].as_u64()? as u32, v["year"].as_i64().map(|y| y as i32))))
        .collect()
}

/// A kept birthday by name: the same name, or one with a genitive "s" more or less ("Pauls").
pub(crate) fn birthday_of(name: &str) -> Option<(String, u32, u32, Option<i32>)> {
    let want = name.to_lowercase();
    birthdays().into_iter().find(|(n, ..)| {
        let n = n.to_lowercase();
        n == want || n.strip_suffix('s') == Some(want.as_str()) || want.strip_suffix('s') == Some(n.as_str())
    })
}

/// "3 March, Sir: in 107 days. He turns 18." (the answer's middle part).
pub fn birthday_when(today: chrono::NaiveDate, name: &str, month: u32, day: u32, year: Option<i32>) -> String {
    use chrono::Datelike;
    let next = next_birthday(today, month, day);
    let when = match (next - today).num_days() {
        0 => "That's today".to_string(),
        1 if !crate::pim::is_tomorrow(next, crate::pim::clock_on(today)) => format!("That's on {}", next.format("%A")),
        1 => "That's tomorrow".to_string(),
        n => format!("That's in {n} days"),
    };
    let turns = year.filter(|y| *y < next.year()).map(|y| format!(": {name} turn{} {}", if name == SIR { "" } else { "s" }, next.year() - y)).unwrap_or_default();
    let wish = if name == SIR && next == today { " Happy birthday!" } else { "" };
    format!("{} birthday is on {}, Sir. {when}{turns}.{wish}", crate::pim::capitalise(&whose(name)), next.format("%-d %B"))
}

/// "This week", "next month", "tomorrow" in a question about birthdays: the days from today on, the
/// first and the last. None: the next one alone.
fn days_asked(lower: &str, today: chrono::NaiveDate) -> Option<(i64, i64)> {
    use chrono::Datelike;
    let says = |words: &[&str]| words.iter().any(|w| lower.contains(w));
    let next = says(&["next ", "nächste"]);
    if says(&["today", "heute"]) {
        Some((0, 0))
    } else if says(&["tomorrow", "morgen"]) {
        let ahead = (crate::pim::parse_day("tomorrow", today)? - today).num_days();
        Some((ahead, ahead))
    } else if says(&["week", "woche"]) {
        let sunday = 6 - i64::from(today.weekday().num_days_from_monday());
        Some(if next { (sunday + 1, sunday + 7) } else { (0, sunday) })
    } else if says(&["month", "monat"]) {
        let begins = |ahead: u32| {
            let month = today.month0() + ahead;
            Some((chrono::NaiveDate::from_ymd_opt(today.year() + (month / 12) as i32, month % 12 + 1, 1)? - today).num_days())
        };
        Some(if next { (begins(1)?, begins(2)? - 1) } else { (0, begins(1)? - 1) })
    } else {
        None
    }
}

/// Who has a birthday on the days `span` (`days_asked`); without one, who has the next.
fn birthdays_coming(today: chrono::NaiveDate, span: Option<(i64, i64)>, mut people: Vec<(String, u32, u32, Option<i32>)>) -> String {
    use chrono::Datelike;
    let on = |p: &(String, u32, u32, Option<i32>)| next_birthday(today, p.1, p.2);
    people.sort_by_key(on);
    let Some(next) = people.first().map(on) else { return "I know of no birthdays yet, Sir.".into() };
    let told = |p: &(String, u32, u32, Option<i32>)| {
        let when = match (on(p) - today).num_days() {
            0 => "today".to_string(),
            1 if crate::pim::is_tomorrow(on(p), crate::pim::clock_on(today)) => "tomorrow".to_string(),
            _ => format!("on the {} of {}", crate::briefing::ordinal(on(p).day()), on(p).format("%B")),
        };
        format!("{} {when}{}", p.0, p.3.filter(|y| *y < on(p).year()).map(|y| format!(", turning {}", on(p).year() - y)).unwrap_or_default())
    };
    let hits: Vec<String> = people.iter().filter(|p| span.map_or(on(p) == next, |(from, to)| (from..=to).contains(&(on(p) - today).num_days()))).map(told).collect();
    if hits.is_empty() {
        let none = match span { Some((0, 0)) => "Nobody I know of today", Some((1, 1)) => "Nobody I know of tomorrow", _ => "None that I know of" };
        return format!("{none}, Sir. The next is {}.", told(&people[0]));
    }
    format!("{}, Sir.", crate::pim::capitalise(&crate::briefing::join_and(&hits)))
}

pub fn birthday(args: &Value) -> Result<String, String> {
    if args["action"] == "coming" {
        let span = args["from"].as_i64().zip(args["to"].as_i64());
        let line = birthdays_coming(chrono::Local::now().date_naive(), span, birthdays());
        return Ok(say(line.clone(), line));
    }
    let name = args["name"].as_str().unwrap_or("").trim();
    if name.is_empty() {
        return Err("Whose birthday, Sir?".to_string());
    }
    let today = chrono::Local::now().date_naive();
    if args["action"] == "set" {
        let (month, day) = (args["month"].as_u64().unwrap_or(0) as u32, args["day"].as_u64().unwrap_or(0) as u32);
        let shown = chrono::NaiveDate::from_ymd_opt(2024, month, day).ok_or("That is no day of the year, Sir.")?.format("%-d %B");
        crate::kit::put(BIRTHDAY, &name.to_lowercase(), &json!({"name": name, "month": month, "day": day, "year": args["year"]}))?;
        let line = format!("Noted, Sir: {} birthday is on {shown}.", whose(name));
        return Ok(say(line.clone(), if args["german"] == true { "Gemerkt, Sir.".to_string() } else { line }));
    }
    match birthday_of(name) {
        Some((name, month, day, year)) => {
            let line = birthday_when(today, &name, month, day, year);
            Ok(say(line.clone(), line))
        }
        None => {
            let line = format!("You haven't told me {} birthday yet, Sir.", whose(name));
            Ok(say(line.clone(), line))
        }
    }
}

/// The butler's birthday note when one is due: the evening before (19-23 h) or the morning of
/// the day (7-12 h). `calendar`: all-day events (day, title); those with "birthday" or
/// "Geburtstag" in the title count. (key that marks it told, card title, card body, spoken).
pub fn birthday_note(now: chrono::NaiveDateTime, people: &[(String, u32, u32, Option<i32>)], calendar: &[(chrono::NaiveDate, String)]) -> Option<(String, String, String, String)> {
    use chrono::Datelike;
    let today = now.date();
    let (day, when) = match now.hour() {
        7..=11 => (today, "today"),
        19..=22 => (today + chrono::Duration::days(1), "tomorrow"),
        _ => return None,
    };
    // (On his own he is congratulated, and told of it on no evening before.)
    let his = when == "today" && people.iter().any(|(name, m, d, _)| name == SIR && next_birthday(day, *m, *d) == day);
    let mut labels: Vec<String> = people
        .iter()
        .filter(|(name, m, d, _)| name != SIR && next_birthday(day, *m, *d) == day)
        .map(|(name, _, _, year)| match year.filter(|y| *y < day.year()) {
            Some(y) => format!("{name}, who turns {}", day.year() - y),
            None => name.clone(),
        })
        .collect();
    for (_, title) in calendar.iter().filter(|(on, _)| *on == day) {
        let low = title.to_lowercase();
        let named = people.iter().any(|(n, ..)| n != SIR && low.contains(&n.to_lowercase())) || his && (low.starts_with("my ") || low.starts_with("mein "));
        if (low.contains("birthday") || low.contains("geburtstag")) && !named && !labels.contains(title) {
            labels.push(title.clone());
        }
    }
    let mut spoken = Vec::new();
    if his {
        spoken.push("Happy birthday, Sir!".to_string());
    }
    if !labels.is_empty() {
        spoken.push(format!("{} {when}, Sir: {}.", if labels.len() == 1 { "A birthday" } else { "Birthdays" }, crate::briefing::join_and(&labels)));
    }
    if spoken.is_empty() {
        return None;
    }
    if his {
        labels.insert(0, "Yours".into());
    }
    let spoken = spoken.join(" ");
    Some((format!("{day}|{when}"), format!("BIRTHDAY // {}", when.to_uppercase()), labels.join("\n"), spoken))
}

// ------------------------------------------------------------------------- sleep timer ----

static SLEEP_SET: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:stop|pause|turn\s+off|switch\s+off)\s+(?:the\s+|my\s+)?(?P<what>music|everything|sound|playback|song|video)\s+(?:in|after)\s+(?P<a>.+)$|^(?:set\s+)?(?:a\s+|the\s+)?sleep\s+timer\s+(?:for\s+|of\s+|to\s+|in\s+)?(?P<b>.+)$|^(?P<what2>music|everything)\s+off\s+in\s+(?P<c>.+)$|^(?:mach\s+)?(?:die\s+)?musik\s+in\s+(?P<d>.+?)\s+aus$|^schlaftimer\s+(?:auf\s+|für\s+)?(?P<e>.+)$")
});
static SLEEP_CANCEL: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:cancel|stop|clear|end|forget)\s+(?:the\s+)?sleep\s+timer$|^sleep\s+timer\s+off$|^schlaftimer\s+(?:aus|abbrechen)$"));
static SLEEP_STATUS: LazyLock<Regex> =
    LazyLock::new(|| re(r"^how\s+(?:long|much\s+time)\s+(?:is\s+)?(?:left\s+)?(?:on|until|till)\s+the\s+sleep\s+timer(?:\s+is\s+up)?$|^sleep\s+timer(?:\s+status)?$|^is\s+(?:a|the)\s+sleep\s+timer\s+(?:set|on|running)$|^wie\s+lange\s+läuft\s+der\s+schlaftimer\s+noch$"));

/// "Stop the music in 30 minutes", "sleep timer 20 minutes", "cancel the sleep timer".
pub fn sleep_command(s: &str) -> Option<Value> {
    if SLEEP_CANCEL.is_match(s) {
        return Some(json!({"action": "cancel"}));
    }
    if SLEEP_STATUS.is_match(s) {
        return Some(json!({"action": "status"}));
    }
    let c = SLEEP_SET.captures(s)?;
    let span = ["a", "b", "c", "d", "e"].iter().find_map(|g| c.name(g))?.as_str();
    let minutes = (crate::listening_lock::duration_in(span)?.as_secs() / 60).clamp(1, 720);
    let what = c.name("what").or(c.name("what2")).map_or("music", |m| if m.as_str() == "everything" { "everything" } else { "music" });
    Some(json!({"action": "set", "minutes": minutes, "what": what}))
}

/// The timer that runs: its number (a newer one or a cancel makes an older one void), when it
/// is up, and what it ends.
static SLEEPING: Mutex<Option<(u64, Instant, String)>> = Mutex::new(None);
/// How long the volume sinks before the players are paused.
const FADE: Duration = Duration::from_secs(12);

fn minutes_words(minutes: u64) -> String {
    match minutes {
        1 => "a minute".to_string(),
        60 => "an hour".to_string(),
        m if m % 60 == 0 => format!("{} hours", m / 60),
        m => format!("{m} minutes"),
    }
}

/// `what` goes quiet at `due`.
fn sleep_at(due: Instant, what: &str) {
    let (id, ends) = (crate::kit::stamp().parse::<u64>().unwrap_or(0), what.to_string());
    *lock(&SLEEPING) = Some((id, due, ends.clone()));
    tokio::spawn(async move {
        tokio::time::sleep_until(tokio::time::Instant::from_std(due.checked_sub(FADE).unwrap_or(due))).await;
        if lock(&SLEEPING).as_ref().is_none_or(|(now, _, _)| *now != id) {
            return;
        }
        fall_silent(&ends, move || lock(&SLEEPING).as_ref().is_some_and(|(now, _, _)| *now == id)).await;
        let mut running = lock(&SLEEPING);
        if running.as_ref().is_some_and(|(now, _, _)| *now == id) {
            *running = None;
        }
    });
}

/// For his next start (`goes_on`): the music stops when it was to.
pub fn sleep_stands() -> Option<Value> {
    lock(&SLEEPING).as_ref().map(|(_, due, what)| json!({ "due": crate::goes_on::clock::of(*due), "what": what }))
}

pub fn sleep_take_up(was: Value) {
    if let Some(due) = was["due"].as_i64() {
        sleep_at(crate::goes_on::clock::at(due), was["what"].as_str().unwrap_or("music"));
    }
}

/// How long the sleep timer has left, in a few words (None: none runs).
pub fn sleep_left() -> Option<String> {
    let (_, due, what) = lock(&SLEEPING).clone()?;
    let left = due.saturating_duration_since(Instant::now()).as_secs();
    Some(format!("{} off in {}", if what == "everything" { "everything" } else { "music" }, if left < 90 { format!("{left} s") } else { format!("{} min", left.div_ceil(60)) }))
}

pub fn sleep_timer(args: &Value) -> Result<String, String> {
    match args["action"].as_str().unwrap_or("status") {
        "cancel" => Ok(match lock(&SLEEPING).take() {
            Some(_) => say("Sleep timer cancelled.", "The sleep timer is off, Sir."),
            None => say("No sleep timer was running.", "No sleep timer was set, Sir."),
        }),
        "set" => {
            let minutes = args["minutes"].as_u64().unwrap_or(30).clamp(1, 720);
            let what = if args["what"] == "everything" { "everything" } else { "music" };
            sleep_at(Instant::now() + Duration::from_secs(minutes * 60), what);
            tracing::info!("[SLEEP TIMER] Set: {what} off in {minutes} min");
            let span = minutes_words(minutes);
            Ok(say(format!("Sleep timer: {what} off in {span}."), if what == "everything" { format!("Everything goes quiet in {span}, Sir.") } else { format!("The music stops in {span}, Sir.") }))
        }
        _ => Ok(match sleep_left() {
            Some(left) => say(format!("Sleep timer: {left}."), format!("The sleep timer says {left}, Sir.")),
            None => say("No sleep timer is running.", "No sleep timer is set, Sir."),
        }),
    }
}

/// The master volume (0-1), for the timer's fade.
async fn master_volume() -> Option<f32> {
    #[cfg(windows)]
    return crate::win32::call(crate::win32::get_volume).await.ok().and_then(Result::ok).map(|(level, _)| level);
    #[cfg(not(windows))]
    return crate::audio_mixer::master_state().await.ok().map(|(level, _)| level);
}

async fn set_master_volume(level: f32) {
    #[cfg(windows)]
    let _ = crate::win32::call(move || crate::win32::set_volume(level)).await;
    #[cfg(not(windows))]
    let _ = crate::media::execute(crate::media::MediaAction::SetVolume((level.clamp(0.0, 1.0) * 100.0).round() as u8)).await;
}

/// The timer is up: the volume sinks, every player is paused (with "everything", J.A.I.'s own
/// voice too), and the volume stands again where it stood. A test touches nothing.
async fn fall_silent(what: &str, still_wanted: impl Fn() -> bool) {
    if crate::platform::hands_off() {
        tracing::info!("[SLEEP TIMER] Up: a test session leaves Sir's players and his volume alone");
        return;
    }
    let stood = master_volume().await;
    if let Some(level) = stood.filter(|l| *l > 0.02) {
        let steps = 24;
        for k in 1..=steps {
            // (Cancelled, or set anew, while the volume sinks: it stands again, nothing is paused.)
            if !still_wanted() {
                set_master_volume(level).await;
                tracing::info!("[SLEEP TIMER] Called off while the volume sank: it stands where it stood");
                return;
            }
            set_master_volume(level * (1.0 - 0.9 * k as f32 / steps as f32)).await;
            tokio::time::sleep(FADE / steps).await;
        }
    }
    let stopped = crate::music::stop_all_active_media().await;
    let _ = what;
    if let Some(level) = stood {
        tokio::time::sleep(Duration::from_millis(600)).await;
        set_master_volume(level).await;
    }
    tracing::info!("[SLEEP TIMER] Up: {} player(s) paused, the volume stands where it stood", stopped.sessions.len() + stopped.windows.len());
    crate::hud_notify::record("The sleep timer was up: I paused what was playing.", false);
}

// ----------------------------------------------------------------------- whenever-rules ----

const RULE: &str = "rule";
pub const RULES: &str = "kit_rules";

/// When a rule fires.
#[derive(Debug, Clone, PartialEq)]
pub enum When {
    Starts(String),
    Closes(String),
    /// Every day at this hour and minute.
    At(u32, u32),
    /// On these days of the week (`reminders::days_mask`) at this hour and minute.
    On(u8, u32, u32),
    /// Every so many minutes by the clock, counted from midnight: every ten at 9:00, 9:10, 9:20 …
    Every(u32),
    /// What the PC of an account does (its name as said: "max", "maxs"; "i" is this PC), as
    /// Sir's PC hears it (`fleet::events`).
    Pc(String, PcEvent),
    /// A sound he hears (`sound_sense`): two claps, a knock, the doorbell, someone else's voice.
    Hears(Sound),
    Sees(crate::room_camera::Event),
    /// A WhatsApp message from someone, as Sir calls them ("mom", "tim"; "": from anyone).
    Writes(String),
}

impl When {
    pub fn words(&self) -> String {
        match self {
            When::Starts(app) => format!("whenever {app} starts"),
            When::Closes(app) => format!("whenever {app} closes"),
            When::At(h, m) => format!("every day at {h:02}:{m:02}"),
            When::On(days, h, m) => format!("{} at {h:02}:{m:02}", crate::reminders::repeat_label(*days)),
            When::Every(mins) => crate::reminders::so_often((*mins as i64, None), chrono::Local::now()),
            When::Hears(sound) => format!("whenever {}", sound.words()),
            When::Sees(event) => format!("whenever {}", event.words()),
            When::Writes(who) if who.is_empty() => "whenever someone messages me".to_string(),
            When::Writes(who) => format!("whenever {} messages me", names(who)),
            When::Pc(who, what) => {
                let me = who == "i";
                let (who, s) = if me { ("I".to_string(), "") } else { (capitalised(who), "s") };
                match what {
                    PcEvent::Online if me => "whenever the PC starts".to_string(),
                    PcEvent::Online => format!("whenever {who}'s PC comes online"),
                    PcEvent::Offline => format!("whenever {who}'s PC goes offline"),
                    PcEvent::Plays(game) if game.is_empty() => format!("whenever {who} start{s} a game"),
                    PcEvent::Plays(game) => format!("whenever {who} play{s} {game}"),
                    PcEvent::Stops(game) => format!("whenever {who} stop{s} playing{}", if game.is_empty() { String::new() } else { format!(" {game}") }),
                }
            }
        }
    }

    /// As a protocol's WHEN line has it: "I clap twice", "Every day at 07:30".
    pub fn line(&self) -> String {
        capitalised(self.words().trim_start_matches("whenever "))
    }

    fn to_json(&self) -> Value {
        match self {
            When::Starts(app) => json!({"kind": "starts", "app": app}),
            When::Closes(app) => json!({"kind": "closes", "app": app}),
            When::At(h, m) => json!({"kind": "at", "hour": h, "minute": m}),
            When::On(days, h, m) => json!({"kind": "at", "hour": h, "minute": m, "days": days}),
            When::Every(mins) => json!({"kind": "every", "minutes": mins}),
            When::Pc(who, what) => {
                let (event, game) = match what {
                    PcEvent::Online => ("online", ""),
                    PcEvent::Offline => ("offline", ""),
                    PcEvent::Plays(game) => ("plays", game.as_str()),
                    PcEvent::Stops(game) => ("stops", game.as_str()),
                };
                json!({"kind": "pc", "who": who, "event": event, "game": game})
            }
            When::Hears(sound) => json!({"kind": "hears", "sound": sound.key()}),
            When::Sees(event) => json!({"kind": "sees", "event": event}),
            When::Writes(who) => json!({"kind": "writes", "who": who}),
        }
    }

    /// What J.A.I. says when Sir asked to be told ("when Max comes online, tell me").
    pub fn news(&self) -> String {
        match self {
            When::Starts(app) => format!("{} has just started, Sir.", capitalised(app)),
            When::Closes(app) => format!("{} has just closed, Sir.", capitalised(app)),
            When::At(h, m) | When::On(_, h, m) => format!("It is {h:02}:{m:02}, Sir."),
            When::Every(_) => format!("It is {}, Sir.", chrono::Local::now().format("%H:%M")),
            When::Hears(sound) => sound.news().to_string(),
            When::Sees(event) => event.news().to_string(),
            // (What is said of a message names who really wrote it: `message_line`.)
            When::Writes(_) => "You have a new WhatsApp message, Sir.".to_string(),
            When::Pc(who, what) => {
                let who = if who == "i" { "You".to_string() } else { capitalised(who) };
                match what {
                    PcEvent::Online if who == "You" => "The PC is up, Sir.".to_string(),
                    PcEvent::Online => format!("{who}'s PC has come online, Sir."),
                    PcEvent::Offline => format!("{who}'s PC has gone offline, Sir."),
                    PcEvent::Plays(game) if game.is_empty() => format!("{who} started a game, Sir."),
                    PcEvent::Plays(game) => format!("{who} started {game}, Sir."),
                    PcEvent::Stops(game) => format!("{who} stopped playing{}, Sir.", if game.is_empty() { String::new() } else { format!(" {game}") }),
                }
            }
        }
    }

    fn of(v: &Value) -> Option<When> {
        match v["kind"].as_str()? {
            "hears" => Sound::of_key(v["sound"].as_str()?).map(When::Hears),
            "sees" => Some(When::Sees(serde_json::from_value(v["event"].clone()).ok()?)),
            "writes" => Some(When::Writes(v["who"].as_str().unwrap_or("").to_string())),
            "starts" => Some(When::Starts(v["app"].as_str()?.to_string())),
            "closes" => Some(When::Closes(v["app"].as_str()?.to_string())),
            "at" => {
                let (h, m) = (v["hour"].as_u64()? as u32, v["minute"].as_u64()? as u32);
                Some(v["days"].as_u64().filter(|days| (1..127).contains(days)).map_or(When::At(h, m), |days| When::On(days as u8, h, m)))
            }
            "every" => v["minutes"].as_u64().filter(|mins| (1..1440).contains(mins)).map(|mins| When::Every(mins as u32)),
            "pc" => {
                let game = v["game"].as_str().unwrap_or("").to_string();
                let what = match v["event"].as_str()? {
                    "online" => PcEvent::Online,
                    "offline" => PcEvent::Offline,
                    "plays" => PcEvent::Plays(game),
                    "stops" => PcEvent::Stops(game),
                    _ => return None,
                };
                Some(When::Pc(v["who"].as_str()?.to_string(), what))
            }
            _ => None,
        }
    }

    /// Whether it holds for the programs that have just started and closed, the minute of the
    /// day that has just begun and what the PCs have just done.
    pub fn fires(&self, started: &[String], closed: &[String], minute: Option<(u32, u32)>, pcs: &[(String, PcEvent)]) -> bool {
        let game = |wanted: &str, game: &str| {
            let compact = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
            wanted.is_empty() || compact(game).contains(&compact(wanted))
        };
        match self {
            When::Starts(app) => started.iter().any(|p| is_app(app, p)),
            When::Closes(app) => closed.iter().any(|p| is_app(app, p)),
            When::At(h, m) => minute == Some((*h, *m)),
            When::On(days, h, m) => minute == Some((*h, *m)) && days >> chrono::Datelike::weekday(&chrono::Local::now()).num_days_from_monday() & 1 == 1,
            When::Every(mins) => minute.is_some_and(|(h, m)| (h * 60 + m) % mins == 0),
            // (A sound is heard as it happens, `heard`; a message comes in as it does, `wrote`.)
            When::Hears(_) | When::Writes(_) | When::Sees(_) => false,
            When::Pc(who, what) => pcs.iter().any(|(name, done)| {
                crate::fleet::names_in(who).contains(name)
                    && match (what, done) {
                        (PcEvent::Online, PcEvent::Online) | (PcEvent::Offline, PcEvent::Offline) => true,
                        (PcEvent::Plays(wanted), PcEvent::Plays(played)) | (PcEvent::Stops(wanted), PcEvent::Stops(played)) => game(wanted, played),
                        _ => false,
                    }
            }),
        }
    }
}

/// What a PC does, said at the start of `s` in plain words: "max comes online", "maxs pc goes
/// offline", "max starts a game", "max plays minecraft", "max stops playing", "i start a game"
/// (this PC). With `whole` the words are that alone (a protocol's line); else the order follows.
fn pc_event(s: &str, whole: bool) -> Option<(When, String)> {
    // ("When I turn on the PC, open Discord", "wenn ich mich anmelde, …": his own.)
    static STARTS: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:i(?: have| ve)? (?:turn|switch|power|boot|start)(?:ed)? (?:up |on )?(?:the |my |this )?(?:pc|computer|laptop)(?: up| on)?|i (?:log|sign) (?:in|on)(?: to (?:the |my )?(?:pc|computer|laptop))?|i boot up",
            r"|(?:the |my |this )?(?:pc|computer|laptop) (?:starts|boots|turns on|comes on|is (?:turned|switched) on|has (?:started|booted)|is up)(?: up)?",
            r"|ich (?:den |meinen )?(?:pc|computer|rechner|laptop) (?:starte|hochfahre|anmache|anschalte|einschalte)|ich mich (?:anmelde|einlogge)|(?:der |mein )?(?:pc|computer|rechner|laptop) (?:startet|hochfährt|angeht|an ist))(?: (?:then |dann )?(?P<order>.+))?$"
        ))
    });
    if let Some(c) = STARTS.captures(s) {
        let order = c.name("order").map_or("", |order| order.as_str());
        let first = order.split(' ').next().unwrap_or("");
        let bids = crate::ears::COMMAND_VERBS.contains(&first) || matches!(first, "say" | "dim" | "sperr" | "sperre" | "fahr" | "fahre");
        return (whole == order.is_empty() && (whole || bids)).then(|| (When::Pc("i".into(), PcEvent::Online), order.to_string()));
    }
    let words: Vec<&str> = s.split_whitespace().collect();
    let who = *words.first()?;
    let pc = words.get(1).is_some_and(|w| matches!(*w, "pc" | "computer" | "laptop" | "rechner"));
    let me = matches!(who, "i" | "im" | "ich");
    // (A program's own name is the app rule's: "discord starts".)
    if (!pc && !me && known_app(who)) || !who.chars().all(char::is_alphanumeric) {
        return None;
    }
    let rest = &words[1 + pc as usize..];
    // The game named, then the order: in a rule the longest run of words that names a program he
    // knows (one word else); in a protocol's line all of them.
    let named = |from: &[&str], needed: bool| -> Option<(String, String)> {
        if whole {
            return Some((from.join(" "), String::new()));
        }
        let take = (1..=from.len().saturating_sub(1).min(3)).rev().find(|n| known_app(&from[..*n].join(" ")));
        match take.or(needed.then_some(1)) {
            Some(n) if from.len() > n => Some((from[..n].join(" "), from[n..].join(" "))),
            _ if needed => None,
            _ => Some((String::new(), from.join(" "))),
        }
    };
    let (what, order) = match rest {
        [is, "online", after @ ..] if !me && matches!(*is, "comes" | "goes" | "is" | "kommt" | "ist") => (PcEvent::Online, after.join(" ")),
        [is, "offline", after @ ..] if !me && matches!(*is, "goes" | "is" | "geht" | "ist") => (PcEvent::Offline, after.join(" ")),
        [start, "a", "game", after @ ..] if matches!(*start, "starts" | "start" | "plays" | "play" | "playing") => (PcEvent::Plays(String::new()), after.join(" ")),
        ["play"] if who == "i" => (PcEvent::Plays(String::new()), String::new()),
        // ("When I'm playing …")
        ["gaming" | "playing", after @ ..] if who == "im" => {
            let (game, order) = named(after, false)?;
            (PcEvent::Plays(game), order)
        }
        [start, "gaming" | "playing", after @ ..] if matches!(*start, "starts" | "start" | "is" | "am") => {
            let (game, order) = named(after, false)?;
            (PcEvent::Plays(game), order)
        }
        [stop, "gaming" | "playing", after @ ..] if matches!(*stop, "stops" | "stop") => {
            let (game, order) = named(after, false)?;
            (PcEvent::Stops(game), order)
        }
        // ("When I play, turn on do not disturb": whatever he plays.)
        [play, verb, after @ ..] if matches!(*play, "plays" | "play") && !whole && crate::ears::COMMAND_VERBS.contains(verb) && !known_app(verb) => (PcEvent::Plays(String::new()), format!("{verb} {}", after.join(" "))),
        [play, after @ ..] if !after.is_empty() && matches!(*play, "plays" | "play" | "spielt" | "spiele") => {
            let (game, order) = named(after, true)?;
            (PcEvent::Plays(game), order)
        }
        // ("max starts minecraft": a program he knows, or on that PC.)
        [start, after @ ..] if !me && !after.is_empty() && matches!(*start, "starts" | "launches" | "opens") && (pc || whole || named(after, false).is_some_and(|(game, _)| !game.is_empty())) => {
            let (game, order) = named(after, true)?;
            (PcEvent::Plays(game), order)
        }
        [quit, after @ ..] if !me && !after.is_empty() && matches!(*quit, "quits" | "closes") && (pc || whole) => {
            let (game, order) = named(after, true)?;
            (PcEvent::Stops(game), order)
        }
        _ => return None,
    };
    let order = order.trim_start_matches("then ").trim_start_matches("dann ").trim().to_string();
    (whole == order.is_empty()).then(|| (When::Pc(if me { "i".into() } else { who.to_string() }, what), order))
}

/// A protocol's WHEN line ("Minecraft starts", "every day at 7:30", "Max comes online", "I start
/// a game"): the rules' grammar, without an order.
pub fn when_of(line: &str) -> Option<When> {
    // ("When you see me leave": when I leave.)
    let said = crate::ear::words(line).join(" ").replace("you see me ", "i ").replace("you see that i ", "i ");
    let s = RULE_WHEN.captures(&said).and_then(|c| c.get(1)).map_or(said.as_str(), |m| m.as_str());
    // ("… when I start a game from now on": a rule is that anyhow.)
    static ANYHOW: LazyLock<Regex> = LazyLock::new(|| re(r"(?: (?:from now on|again|too|as well|always|ab jetzt|ab sofort|von jetzt an|wieder|auch|immer))+$"));
    let s = ANYHOW.find(s).map_or(s, |tail| &s[..tail.start()]);
    if let Some((event, rest)) = crate::room_camera::Event::said(s) {
        return rest.is_empty().then_some(When::Sees(event));
    }
    if let Some((sound, rest)) = crate::sound_sense::said(s) {
        return rest.is_empty().then_some(When::Hears(sound));
    }
    if let Some((when, _)) = pc_event(s, true) {
        return Some(when);
    }
    if let Some((mins, None, rest)) = so_often(s) {
        return rest.is_empty().then_some(When::Every(mins));
    }
    // (The rules' grammar wants an order after it: one is lent.)
    // (And nothing but it may be left: "Discord starts a call", "I close Discord and Steam" are other moments.)
    let read = parse_rule(&format!("{s} then x")).or_else(|| parse_rule(&format!("when {s} then x"))).filter(|(_, order)| order.trim_start_matches("then ") == "x").map(|(when, _)| when);
    // ("I start Lampfall Racer": a name he does not know, to its end.)
    let named = |c: &regex::Captures| {
        let words: Vec<&str> = c["rest"].split(' ').collect();
        (2..=4).contains(&words.len()) && !words.iter().any(|w| matches!(*w, "the" | "my" | "a" | "and" | "und" | "or" | "oder" | "die" | "der" | "das" | "den"))
    };
    read.or_else(|| RULE_I.captures(s).filter(named).map(|c| if c.name("starts").is_some() { When::Starts(c["rest"].into()) } else { When::Closes(c["rest"].into()) }))
}

static RULE_LIST: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:list|show)\s+(?:me\s+)?(?:my\s+|the\s+|all\s+)?rules$|^what\s+rules\s+(?:do\s+(?:i|you)\s+have|are\s+there)$|^(?:zeig\s+(?:mir\s+)?)?meine\s+regeln$"));
static RULE_REMOVE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:delete|remove|forget|drop)\s+(?:the\s+|my\s+)?rule\s+(?:number\s+)?(?:the\s+)?(?P<n>\d+|one|two|three|four|five|first|second|third|fourth|fifth|last)(?:\s+(?:one|rule))?$|^(?:delete|remove|forget|drop)\s+(?:the\s+|my\s+)?(?P<nth>first|second|third|fourth|fifth|last)\s+rule$|^(?:delete|remove|forget|drop)\s+(?:the\s+|my\s+)?rule\s+(?:about|for|with)\s+(?P<about>.+)$|^(?:delete|remove|forget)\s+(?P<all>all)\s+(?:my\s+)?rules$|^lösche?\s+regel\s+(?P<n2>\d+)$|^(?:(?:delete|remove|forget|drop|cancel)\s+(?:that|this|the)\s+rule|lösche?\s+(?:die|diese)\s+regel)$")
});
static POSTURE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:(?P<off>stop|dont|don t|do not|hör auf)\s+)?(?:(?:watch|watching|track|tracking|mind|minding|monitor|monitoring|keep\s+an\s+eye\s+on|keeping\s+an\s+eye\s+on|pay\s+attention\s+to|paying\s+attention\s+to|look\s+after|looking\s+after)\s+(?:my\s+posture|how\s+i\s+sit)|(?:remind|reminding|tell|telling)\s+me\s+(?:to\s+sit\s+(?:up\s+)?(?:straight|upright)(?:ly)?(?:\s+when(?:ever)?\s+i(?:\s+a)?m?\s+slouch(?:ing)?)?|(?:when|if|that)\s+i(?:\s+a)?m?\s+slouch(?:ing)?)|(?:achte|pass)\s+auf\s+meine\s+haltung(?:\s+auf)?|(?:auf\s+)?meine\s+haltung\s+zu\s+achten|erinner(?:e)?\s+mich\s+(?:daran\s+)?(?:gerade|aufrecht)\s+zu\s+sitzen(?:\s+wenn\s+ich\s+krumm\s+sitze)?)(?:\s+(?:please|for\s+me|from\s+now\s+on|any\s*more|today|bitte|ab\s+jetzt))*$")
});
static RULE_WHEN: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:whenever|every\s+time|each\s+time|when|as\s+soon\s+as|immer\s+wenn|jedes\s+(?:mal\s+)?wenn|sobald|wenn)\s+(.+)$"));
/// What he plays that is no game of the PC's.
static NO_GAME: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"^(?:(?:an?|the|my|some|any|die|das|den|meine?|ein|eine|etwas) )?(?:music|musik|songs?|lied|lieder|videos?|films?|filme|movies?|playlists?|albums?|(?:a )?tricks?|sports?|cards|karten|catch|outside|draußen",
        r"|piano|guitar|drums|violin|bass|keyboard|ukulele|flute|trumpet|cello|sax(?:ophone)?|gitarre|klavier|schlagzeug|geige|flöte|trompete|football|soccer|basketball|volleyball|tennis|golf|fußball|handball)\b"
    ))
});
static RULE_IF: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:if|falls)\s+(.+)$"));
static RULE_SUBJECT: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?P<app>.+?)\s+(?:(?P<starts>(?:starts|opens)\s+up|starts|opens|launches|(?:has|is|has\s+been)\s+(?:started|opened)|is\s+open|comes\s+up|is\s+running|startet|aufgeht|(?:geöffnet|gestartet)\s+(?:wird|ist|wurde)|offen\s+ist|läuft)|(?P<closes>closes|quits|exits|ends|(?:is|has|has\s+been)\s+closed|shuts\s+down|zugeht|(?:geschlossen|beendet)\s+(?:wird|ist|wurde)))\s+(?:then\s+|dann\s+)?(?P<order>.+)$")
});
static RULE_I: LazyLock<Regex> = LazyLock::new(|| re(r"^i\s+(?:(?P<starts>start|open|launch|run)|(?P<closes>close|quit|exit|leave|shut))(?:\s+(?:up|down))?\s+(?P<rest>.+)$"));
/// "Every day at 7:30 open my calendar", "play music every Friday evening at 8", "jeden Werktag um
/// 7 …": the days, the time and the order, which may stand first.
static RULE_DAILY: LazyLock<[Regex; 6]> = LazyLock::new(|| {
    const DAY: &str = r"(?:mon|tues|wednes|thurs|fri|satur|sun)days?|(?:mon|diens|donners|frei|sams|sonn)tags?|mittwochs?";
    let days = format!(r"(?P<days>(?:every|each|jeden|jede)\s+(?:single\s+)?(?:day|week\s?day|work\s?day|week\s?end|school\s?day|tag|werktag|wochentag|schultag|wochenende|{DAY})(?:(?:\s+(?:and|und))?(?:\s+(?:every|jeden))?\s+(?:{DAY}))*|(?:every|each|jeden|jede)\s+(?:single\s+)?(?P<part_of_all>morning|afternoon|evening|night|morgen|vormittag|nachmittag|abend|nacht)|daily|täglich|werktags|(?:(?:on|at)\s+)?(?:week\s?days|week\s?ends|school\s?days)|on\s+(?:(?:mon|tues|wednes|thurs|fri|satur|sun)days)(?:(?:\s+and)?\s+(?:(?:mon|tues|wednes|thurs|fri|satur|sun)days))*|(?:montags|dienstags|mittwochs|donnerstags|freitags|samstags|sonntags))(?:\s+(?P<part>morning|afternoon|evening|night|morgen|nachmittag|abend))?");
    const TIME: &str = r"(?:at|um)\s+(?P<h>\d{1,2})(?:\s*[:.]?\s*(?P<m>\d{2}))?\s*(?P<half>am|pm|a\.m\.?|p\.m\.?)?(?:\s+(?:uhr|oclock))?";
    // ("Fahr den PC jeden Abend um elf herunter", "every morning play music at seven".)
    const OFF: &str = r"(?:\s+(?P<off>herunter|hinunter|runter|aus|an|auf|ab|zu|ein|leiser|lauter))?";
    [
        re(&format!(r"^{days}\s+{TIME}\s+(?:then\s+|dann\s+)?(?P<order>.+)$")),
        re(&format!(r"^{TIME}\s+{days}\s+(?:then\s+|dann\s+)?(?P<order>.+)$")),
        re(&format!(r"^(?P<order>.+?)\s+{days}\s+{TIME}{OFF}$")),
        re(&format!(r"^(?P<order>.+?)\s+{TIME}\s+{days}{OFF}$")),
        re(&format!(r"^{days}\s+(?P<order>.+?)\s+{TIME}{OFF}$")),
        // ("Mach jeden Abend um zehn die Musik aus".)
        re(&format!(r"^(?P<verb>[a-zäöüß]+)\s+{days}\s+{TIME}\s+(?P<order>.+)$")),
    ]
});

/// Whether a sentence is a rule of a time that comes again ("every day at 7:30 open my calendar").
pub fn comes_again(text: &str) -> bool {
    daily(&crate::intents::normalize(text)).is_some()
}

/// The rule of a time that comes again: see `RULE_DAILY`.
fn daily(s: &str) -> Option<(When, String)> {
    // ("At half past seven", "um acht": in figures.)
    let s = crate::listening_lock::hours_in_figures(s);
    let (leads, c) = RULE_DAILY.iter().enumerate().find_map(|(at, rule)| Some((at < 2, rule.captures(&s)?)))?;
    let part = |name: &str| c.name(name).map_or("", |part| part.as_str());
    let (order, said) = (format!("{} {} {}", part("verb"), part("order").trim(), part("off")), c["days"].to_string());
    let order = order.trim();
    // (An order that stands first has to begin like one; alarms and reminders repeat by themselves.)
    let first = order.split(' ').next().unwrap_or("");
    // ("Every day at eight I open Discord" tells something, "… I want you to open it" does not.)
    let told = crate::wake::TOLD.contains(&first) && !order.split(' ').nth(1).is_some_and(|second| ["want", "wanna", "need", "would", "like", "möchte", "will"].contains(&second));
    let ordered = || crate::ears::COMMAND_VERBS.contains(&first) || !crate::ears::QUESTION_WORDS.contains(&first) && crate::later::carries_out(order);
    if told || !leads && (!ordered() || ["remind", "erinner", "wake", "weck"].iter().any(|own| first.starts_with(own)) || ["alarm", "wecker", "reminder", "erinnerung"].iter().any(|own| order.contains(own))) {
        return None;
    }
    // ("Add gym to my calendar every Monday at six" is an entry, no order of that hour.)
    if matches!(first, "add" | "put" | "create" | "schedule" | "enter" | "plan" | "book" | "trag" | "trage" | "füg" | "füge" | "erstell" | "erstelle") && ["calendar", "appointment", "meeting", "event", "kalender", "termin"].iter().any(|kept| order.contains(kept)) {
        return None;
    }
    let part = c.name("part_of_all").or(c.name("part")).map_or("", |part| part.as_str());
    // (Every school day is not every day.)
    let said = said.trim_start_matches("at ").replace("school day", "weekday").replace("schoolday", "weekday").replace("schultag", "werktag").replace("single ", "").replace("week day", "weekday").replace("week end", "weekend").replace("work day", "workday");
    let days = if c.name("part_of_all").is_some() || said.ends_with(" day") || said.ends_with(" tag") { 127 } else { crate::reminders::days_mask(&said)? };
    let (mut h, m): (u32, u32) = (c["h"].parse().ok()?, c.name("m").map_or(Some(0), |m| m.as_str().parse().ok())?);
    let half = c.name("half").map_or("", |half| &half.as_str()[..1]);
    match (half, part) {
        ("p", _) | ("", "afternoon" | "evening" | "nachmittag" | "abend") if h < 12 => h += 12,
        ("", "night" | "nacht") if (6..12).contains(&h) => h += 12,
        ("a", _) | ("", "night" | "nacht") if h == 12 => h = 0,
        // ("Every weekday at three": nobody means the night, as for tomorrow's three.)
        ("", "") if (1..=5).contains(&h) && !c["h"].starts_with('0') => h += 12,
        _ => {}
    }
    (h < 24 && m < 60).then(|| (if days == 127 { When::At(h, m) } else { When::On(days, h, m) }, order.to_string()))
}

/// Someone writes to him on WhatsApp, in the rules' words.
const WRITES_ME: &str = r"(?:(?:messages|texts|writes|whatsapps)\s+(?:to\s+)?me|sends\s+me\s+(?:a\s+)?(?:message|text|whats\s?app)|mir\s+(?:schreibt|(?:eine\s+nachricht|was)\s+schickt))(?:\s+(?:on|per|bei|auf)\s+whats\s?app)?";
/// "(When) mom messages me, read it out", "(wenn) Mama mir schreibt, sag mir Bescheid".
static RULE_WRITES: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^(?P<who>.+?)\s+{WRITES_ME}(?:\s+(?:then|dann))?\s+(?P<order>.+)$")));
/// "(When) I get a message from mom, read it out".
static RULE_I_GET: LazyLock<Regex> =
    LazyLock::new(|| re(r"^i\s+(?:get|receive|have)\s+(?:a\s+|an\s+)?(?:new\s+)?(?:whats\s?app\s+)?(?:message|text)(?:\s+(?:on|per)\s+whats\s?app)?(?:\s+from\s+(?P<from>.+)|\s+(?:then\s+)?(?P<order>.+))$"));
/// "Always tell me when mom messages me, even when you're not listening": the order first.
static RULE_WRITES_AFTER: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(r"^(?P<order>.+?)\s+(?:whenever|when|every\s+time|each\s+time|as\s+soon\s+as|if|wenn|sobald|falls)\s+(?P<who>.+?)\s+{WRITES_ME}(?P<tail>\s+(?:even|auch)\s+.+)?$"))
});

/// Who a message rule is about, as Sir said it: "my mom" → "mom", "someone" → "" (anyone).
fn writer(who: &str) -> Option<String> {
    let who = ["my ", "mein ", "meine ", "the "].iter().find_map(|my| who.strip_prefix(my)).unwrap_or(who).trim();
    if matches!(who, "someone" | "anyone" | "somebody" | "anybody" | "anyone at all" | "a person" | "people" | "jemand" | "irgendwer" | "irgendjemand") {
        return Some(String::new());
    }
    (!who.is_empty() && who.split(' ').count() <= 3 && !matches!(who, "i" | "it" | "you" | "he" | "she" | "they")).then(|| who.to_string())
}

/// A message rule in a sentence that begins with its WHEN (`rest`: what follows "whenever").
fn writes_rule(rest: &str) -> Option<(When, String)> {
    if let Some(c) = RULE_WRITES.captures(rest) {
        return Some((When::Writes(writer(&c["who"])?), c["order"].trim().to_string()));
    }
    let c = RULE_I_GET.captures(rest)?;
    let Some(from) = c.name("from") else { return Some((When::Writes(String::new()), c["order"].trim().to_string())) };
    // "… from max mustermann read it out": the name ends where what follows is an order.
    let words: Vec<&str> = from.as_str().split_whitespace().filter(|w| !matches!(*w, "then" | "dann")).collect();
    // shortcut: before any other order a name is one word ("… from max mustermann pause the
    // music" reads "max"); upgrade by reading the comma of the words as said.
    let ends = |said: &dyn Fn(&str) -> bool| (1..words.len().min(4)).find(|n| said(&words[*n..].join(" ")));
    let names = ends(&|order| is_tell_me(order) || is_read_out(order) || order == "x").or_else(|| ends(&|order| crate::ear::is_order(order)))?;
    Some((When::Writes(writer(&words[..names].join(" "))?), words[names..].join(" ")))
}

/// A name as it is written: every word with its capital.
fn names(who: &str) -> String {
    who.split_whitespace().map(capitalised).collect::<Vec<_>>().join(" ")
}

/// Whether `name` is exactly what a program J.A.I. knows of is called (a built-in one by its
/// name or one of its other names, or an installed one).
pub(crate) fn known_app(name: &str) -> bool {
    // (Two games whose program is called otherwise: `vram_guard::game_title`.)
    matches!(name, "minecraft" | "roblox") || crate::apps::find_spec(name).is_some_and(|spec| spec.id == name || spec.display.eq_ignore_ascii_case(name) || spec.aliases.contains(&name)) || crate::appindex::is_known(name)
}

/// Whether `app` stands in his words as a name, though no program here is called so: "when I start
/// Terraria", but not "when I start cooking", "when I close the door".
fn by_its_name(text: &str, app: &str) -> bool {
    const DONE: &[&str] = &["start", "open", "launch", "run", "close", "quit", "exit", "up", "down", "ich"];
    const NO_NAME: &[&str] = &[
        "to", "an", "all", "another", "new", "ein", "eine", "einen", "mein", "meine", "meinen", "it", "them", "this", "that", "some", "something", "anything", "everything", "again", "over", "out", "late", "early", "work", "school", "homework", "dinner", "lunch", "breakfast", "class", "practice", "presents", "gifts", "doors", "windows",
        "tabs", "files", "mails", "emails", "pictures", "photos", "es", "sie", "ihn", "etwas", "alles", "arbeit", "schule", "hausaufgaben", "kochen", "essen", "fenster", "türen", "geschenke", "licht", "dateien", "bilder", "fotos",
    ];
    let said: Vec<&str> = text.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).collect();
    let first = app.split(' ').next().unwrap_or_default();
    let Some(at) = said.iter().position(|word| word.to_lowercase() == first).filter(|at| *at > 0) else { return false };
    // ("Discord at night" is Discord.)
    let words: Vec<&str> = app.split(' ').collect();
    if (1..words.len()).any(|n| ["at", "in", "on", "after", "before", "with", "um", "am", "im", "nach", "vor", "mit"].contains(&words[n]) && known_app(&words[..n].join(" "))) {
        return false;
    }
    // (In German every thing has a capital.)
    let name = said[at].starts_with(|c: char| c.is_uppercase() || c.is_numeric()) && !crate::brain::looks_german(text);
    DONE.contains(&said[at - 1].to_lowercase().as_str()) && (name || !(app.split(' ').any(|word| NO_NAME.contains(&word)) || first.ends_with("ing") || NO_GAME.is_match(app)))
}

/// "Wenn ich Steam öffne", "sobald ich ein Spiel starte", "immer wenn ich spiele", as the rules have it:
/// "when i open steam", "whenever i start a game".
fn done_by_me(s: &str) -> std::borrow::Cow<'_, str> {
    static ICH: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"\b(?:(?P<each>(?:immer|jedes)(?: mal)? wenn)|wenn|sobald|falls) ich (?:(?P<playing>spiele|zocke)|(?:(?P<game>(?:ein|das|mein) spiel)|(?P<app>.+?)) ",
            r"(?:(?P<on>öffne|starte|aufmache|anmache)|(?P<plays>spiele|zocke)|schließe|schliesse|beende|zumache|ausmache))\b"
        ))
    });
    // ("When I play games", "when I'm playing online with friends": whatever he plays.)
    static ANY: LazyLock<Regex> = LazyLock::new(|| {
        re(r"\bi(?P<am>m| am)? (?:start(?:ing)? )?(?:play(?:ing)?|gaming) (?:(?:(?:any|some|a|my|video|computer|pc|online) ){0,3}games?|(?:something |games? )?(?:online|alone|solo|with (?:my |a |some )?(?:friends?|buddies|others|someone|people)))(?: online)?(?: with (?:my |a |some )?(?:friends?|buddies|others|someone|people))?\b")
    });
    static WHATEVER: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:irgendein|irgend ein|online|video|computer)? ?spiele?|etwas|was|irgendwas|online|alleine?|(?:online )?mit (?:meinen? )?(?:freund(?:en)?|kumpels?|anderen|jemandem))$"));
    // ("Wenn ich den PC starte": no program of that name.)
    static PC: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:den|meinen|diesen) )?(?:pc|computer|rechner|laptop)$"));
    let s = ANY.replace(s, "i start a game");
    ICH.replace(&s, |c: &regex::Captures| {
        let done = match c.name("app").map(|app| app.as_str()) {
            Some(app) if PC.is_match(app) && c.name("on").is_some() => "start the pc".to_string(),
            Some(app) if PC.is_match(app) => return c[0].to_string(),
            Some(app) if c.name("plays").is_some() && WHATEVER.is_match(app) => "start a game".to_string(),
            Some(app) if c.name("plays").is_some() => format!("play {app}"),
            Some(app) => format!("{} {app}", if c.name("on").is_some() { "open" } else { "close" }),
            None if c.name("playing").or(c.name("on")).or(c.name("plays")).is_some() => "start a game".to_string(),
            None => "stop gaming".to_string(),
        };
        format!("{} i {done}", if c.name("each").is_some() { "whenever" } else { "when" })
    }).into_owned().into()
}

/// "Play jazz when I open Steam", "spiel Jazz, wenn ich Steam öffne": the rule with its music in
/// front, for a program he knows. (Songs have such names, too: "Wake Me Up When September Ends".)
fn play_first(s: &str) -> Option<(When, String)> {
    static PLAY: LazyLock<Regex> = LazyLock::new(|| re(r"^(?P<order>(?:play|put on|spiele?) .+) (?P<when>(?:whenever|every ?time|each time|any ?time|when|as soon as|if|once) (?:i|the|a|any|my) .+)$"));
    let c = PLAY.captures(s)?;
    let (when, order) = parse_rule(&format!("{} {}", &c["when"], &c["order"]))?;
    let known = match &when {
        When::Starts(app) | When::Closes(app) => known_app(app),
        When::Pc(..) => true,
        _ => false,
    };
    (known && order == c["order"]).then_some((when, order))
}

/// "I start <app> <order>" has no comma once it is normalised: the app is the longest run of
/// words that names a program he knows.
fn split_app(rest: &str) -> Option<(String, String)> {
    let words: Vec<&str> = rest.split_whitespace().filter(|w| !matches!(*w, "then" | "dann")).collect();
    let words: Vec<&str> = if matches!(words.first(), Some(&("the" | "my" | "a"))) { words[1..].to_vec() } else { words };
    if words.len() < 2 {
        return None;
    }
    let known = (1..=words.len().saturating_sub(1).min(3)).rev().find(|n| known_app(&words[..*n].join(" ")));
    // (A name he does not know ends where an order begins: "lampfall racer open discord".)
    let take = known.or_else(|| (1..words.len().min(5)).find(|n| crate::ears::COMMAND_VERBS.contains(&words[*n]))).unwrap_or(1);
    Some((words[..take].join(" "), words[take..].join(" ")))
}

/// "Remind me to take my keys" as the order of something that waits (a rule, a planned order, a
/// protocol's step): what he says once its moment has come. None where it names a time itself.
pub(crate) fn reminded(order: &str) -> Option<String> {
    static REMIND: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:please |bitte )?(?:(?:remind me|erinnere? mich)(?: please| bitte)?,? (?:to|that|about|of|an|ans|daran),?|tell me to) (?P<what>.+?)[.!\s]*$"));
    let c = REMIND.captures(order.trim())?;
    crate::reminders::parse_when(&c["what"], chrono::Local::now()).is_none().then(|| format!("You asked me to remind you: {}, Sir.", to_him(&c["what"])))
}

/// Sir's words as J.A.I. says them to him: "take your keys". (German ones stay.)
pub(crate) fn to_him(words: &str) -> String {
    if crate::brain::looks_german(words) { words.to_string() } else { crate::reminders::addressed_to_sir(words) }
}

/// Whether a rule is meant for each time ("whenever …"), not for the next one only.
fn each_time(s: &str) -> bool {
    ["whenever ", "every time ", "each time ", "always ", "immer ", "jedes "].iter().any(|word| s.contains(word))
}

/// A rule that was meant for once ("when I leave, remind me to take my keys") has had its moment.
fn had_its_moment(fits: impl Fn(&When) -> bool, then: &str) {
    for (key, ..) in rules().into_iter().filter(|(key, when, its)| its == then && fits(when) && crate::kit::get(RULE, key).is_some_and(|v| v["once"] == true)) {
        drop_rule(&key);
    }
}

/// "The next time I open Minecraft, play jazz" ("wait until I'm back, then …"): the same as a rule for
/// each time. ("Open Spotify, the next time close Spotify" is a protocol's.)
fn next_time(s: &str) -> Option<String> {
    static NEXT: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:(?P<de>(?:das )?nächstes? wenn) |(?P<ich>wenn ich das nächste) |(?:the )?next time (?:that |when )?)(?P<rest>.+)$"));
    let c = NEXT.captures(s).filter(|c| c["rest"].split(' ').next().is_none_or(|first| !crate::ears::COMMAND_VERBS.contains(&first)))?;
    let when = if c.name("de").is_some() { "wenn" } else if c.name("ich").is_some() { "wenn ich" } else { "when" };
    let front = s[..c.get(0)?.start()].trim_end();
    // ("Remind me the next time I open Steam to …" stays as it is; another order in front goes behind.)
    let (before, behind) = if ["remind me", "erinnere mich", "erinner mich"].contains(&front) { (front, "") } else { ("", front) };
    Some(format!("{before} {when} {} {behind}", &c["rest"]).trim().to_string())
}

/// Every so many minutes (below a day), until when, and what else the sentence holds.
fn so_often(s: &str) -> Option<(u32, Option<i64>, String)> {
    let (code, rest) = crate::reminders::every_in(s, chrono::Local::now())?;
    let (mins, end) = crate::reminders::every(code).filter(|(mins, _)| *mins < 1440)?;
    Some((mins as u32, end.map(|end| end.timestamp()), rest.split_whitespace().collect::<Vec<_>>().join(" ")))
}

/// "Take a screenshot every ten minutes until six", "every hour, turn on night light": a rule by the clock.
/// "Stop taking a screenshot every ten minutes" ends it.
fn every_so_often(text: &str, s: &str) -> Option<Value> {
    /// What repeats by itself, or has hours of its own.
    static OTHERS: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:remind\w*|erinner\w*|wake|weck\w*|alarms?|timers?|weather|forecast|wetter|vorhersage)\b"));
    static ENDS: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?P<order>stop|quit) (?P<doing>\w+ing\b)?|dont |do not |no more |hör auf |nicht mehr )|\bkein\w*\b.* mehr$|\bnicht mehr$"));
    let (mins, until, order) = so_often(s)?;
    let when = When::Every(mins);
    // ("Tell me to drink water every hour" is one of them.)
    let reminds = |said: &str| crate::reminders::parse_every(said, chrono::Local::now()).is_some();
    if OTHERS.is_match(&order) || reminds(text) || crate::reminders::straight(text).is_some_and(|said| reminds(&said)) {
        return None;
    }
    // (Which of them: the one whose order speaks of the same. "Stop the music every hour" is an order itself.)
    if let Some(ends) = ENDS.captures(&order).filter(|c| c.name("order").is_none() || c.name("doing").is_some() || !crate::later::carries_out(&order)) {
        // ("Stop telling me the time every hour": he told it as a reminder.)
        if crate::reminders::cancel_words(s).is_some() {
            return None;
        }
        let what = |said: &str| -> Vec<String> { crate::ear::words(said).into_iter().map(|w| w.trim_end_matches('s').to_string()).filter(|w| w.chars().count() > 3 && !crate::ears::COMMAND_VERBS.contains(&w.as_str())).collect() };
        let about = what(ends.name("doing").map_or(order.as_str(), |doing| &order[doing.end()..]));
        let which = rules().iter().position(|(_, its, then)| *its == when && what(then).iter().any(|word| about.contains(word)));
        // ("Stop taking a screenshot every ten minutes" where none does: there is no rule number 0, and he
        // says so.)
        let none = ends.name("doing").is_some() && !about.is_empty();
        return which.map(|which| which + 1).or(none.then_some(0)).map(|number| json!({"action": "remove", "number": number}));
    }
    // ("Play Every Hour" is a song, "I check my mail every hour" tells something, the PC's power is asked about.)
    let told = order.split(' ').next().is_none_or(|first| crate::wake::TOLD.contains(&first));
    // ("Every hour write a note that says buy milk": what stands in front is no part of a text.)
    let behind = order.split(' ').next().is_some_and(|first| s.starts_with(first));
    let theirs = s.starts_with("play every ") || crate::system_power::power_meant(&order).is_some() || behind && crate::later::ends_in_its_text(&order);
    // ("Minimize everything every hour": a window is put away, none is closed.)
    // ("Every thirty minutes play a cat video.")
    let weighty = |asked: crate::brain::Asked| asked.weighty && !(asked.call.starts_with("window_management ") && !asked.call.contains("\"close") || asked.call.starts_with("control_youtube ") && asked.call.contains("\"play\""));
    if told || theirs || !crate::later::carries_out(&order) || crate::brain::asked_of(&order).is_some_and(weighty) {
        return None;
    }
    let mut rule = json!({"action": "add", "when": when.to_json(), "then": order});
    if let Some(until) = until {
        rule["until"] = until.into();
    }
    Some(rule)
}

/// "Open Discord at startup", "öffne Discord beim Hochfahren": when the PC starts. (A widget "at startup" is
/// one that J.A.I. keeps open at his own: `intents::keep_at_start_command`.)
fn at_startup(s: &str) -> Option<Value> {
    static AT_START: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?P<order>.+?) (?:(?:at|on|after) (?:the |every |each )?(?:(?:pc|system|computer|windows|linux) )?(?:startup|start up|boot|login|log in|sign in)|(?:at|on|after) (?:the |every |each )?(?:pc|system) start",
            r"|(?:beim|nach dem|bei jedem) (?:(?:pc|system)\s?)?(?:start|hochfahren|einschalten|anmelden|login)(?: (?:des|vom|von meinem|meines) (?:pcs?|computers?|rechners?|laptops?))?)$"
        ))
    });
    static HIS: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:widgets?|gauges?|windows?|fenster|blocks?|clock|uhr|it|that|this|them|es|dieses)\b|\bdas$"));
    let order = AT_START.captures(s)?.name("order")?.as_str();
    let theirs = crate::later::ends_in_its_text(order) || crate::brain::asked_of(order).is_some_and(|asked| asked.weighty);
    (!HIS.is_match(order) && !is_tell_me(order) && !is_read_out(order) && !theirs && crate::later::carries_out(order)).then(|| json!({"action": "add", "when": When::Pc("i".into(), PcEvent::Online).to_json(), "then": order}))
}

/// Whether Sir has just logged in to this PC (it was turned on, or he came back to it) and nothing was done
/// about that yet, however often J.A.I. is started in the meantime.
fn just_logged_in() -> bool {
    let mut system = sysinfo::System::new();
    system.refresh_processes_specifics(sysinfo::ProcessesToUpdate::All, sysinfo::ProcessRefreshKind::new());
    // (The desktop comes up with him.)
    let desktop = if cfg!(windows) { "explorer.exe" } else { "plasmashell" };
    let began = system.processes().values().filter(|p| p.name().to_string_lossy().eq_ignore_ascii_case(desktop)).map(|p| p.start_time()).min();
    let now = chrono::Local::now().timestamp().max(0) as u64;
    let Some(began) = began.filter(|began| now.saturating_sub(*began) < 300) else { return false };
    let before = crate::kit::get("pc_start", "last").and_then(|at| at.as_u64());
    let _ = crate::kit::put("pc_start", "last", &json!(began));
    before.is_none_or(|before| before.abs_diff(began) > 10)
}

/// An order and the moment it is for, wherever that stands ("lock the PC when I close Discord", "when I
/// start a game, turn on do not disturb"): its rule, where he knows both. Asked before every router that
/// would carry the order out at once.
pub(crate) fn tied(text: &str) -> Option<Value> {
    const LEAD: &str = r"(?:whenever|(?:every|each|any) ?time|(?:the )?next time(?: that| when)?|when|as soon as|if|(?:(?:immer|jedes(?: mal)?|(?:das )?nächstes?(?: mal)?),? )?wenn|sobald|falls)";
    static BEHIND: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^(?:(?P<order>.+?) )?(?P<lead>{LEAD}) (?P<moment>.+)$")));
    static FRONT: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"(?i)^(?:(?:(?:hey |ok |okay )?(?:jai|jay)|please|bitte)[\s,]+)*(?P<lead>{LEAD}) (?P<moment>[^,]+),\s*(?:then |dann )?(?P<order>.+)$")));
    static MAKES: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:rules?|protocols?|routines?|automations?|regeln?|protokolle?)\b"));

    if text.len() > 240 || SEEKS.is_match(text) || crate::intents::only_asks(text) || crate::later::a_setting(text) || crate::telephone::command(text).is_some() {
        return None;
    }
    let s = crate::intents::normalize_phrase(text);
    // ("Start yourself automatically when I log in": his own place in the autostart.)
    if crate::hud_feel::start_order(&s).is_some() {
        return None;
    }
    if let Some(rule) = at_startup(&s).or_else(|| every_so_often(text, &s)) {
        return Some(rule);
    }
    let behind = BEHIND.captures(&s)?;
    // ("When I give a thumbs up, play my playlist" is a gesture, "pause my video when I leave" the camera's own.)
    if crate::room_camera::command(&s).is_some() {
        return None;
    }
    let plain = |words: &str| crate::intents::normalize_phrase(words);
    // The two parts where a comma or the word for "when" stands between them; else what the rules read.
    let parted = FRONT.captures(text.trim()).map(|c| (plain(&c["lead"]), plain(&c["moment"]), plain(&c["order"])));
    let leads = parted.is_some();
    let parted = parted.or_else(|| Some((behind["lead"].to_string(), behind["moment"].to_string(), behind.name("order")?.as_str().to_string())));
    let sure = |rule: &Value, parted: bool| {
        let order = rule["then"].as_str().unwrap_or("");
        let known = match When::of(&rule["when"]) {
            Some(When::Starts(app) | When::Closes(app)) => known_app(&app) || parted && by_its_name(text, &app),
            Some(When::Pc(_, PcEvent::Plays(game) | PcEvent::Stops(game))) => game.is_empty() || known_app(&game) || parted && !NO_GAME.is_match(&game),
            Some(When::Pc(who, _)) => who == "i" || !NO_PROGRAM.is_match(&who),
            Some(When::At(..) | When::On(..)) | None => false,
            Some(_) => true,
        };
        known && !is_tell_me(order) && !is_read_out(order) && reminded(order).is_none() && !MAKES.is_match(order) && crate::later::carries_out(order)
    };
    // ("If Discord is open, …", "wenn Discord offen ist, schließ es": how things stand now.)
    let now = |(lead, moment, order): &(String, String, String)| (["if", "falls"].contains(&lead.as_str()) || lead == "wenn" && crate::toggles::of_itself(order)) && crate::conditions::conditions(moment).is_some();
    if parted.as_ref().is_some_and(now) {
        return None;
    }
    let rule = parted.and_then(|(lead, moment, order)| {
        // ("Google why my PC gets slow when I open Steam": its words.)
        if !leads && crate::later::ends_in_its_text(&order) {
            return None;
        }
        let next = lead.contains("next") || lead.contains("nächste") || moment.contains("das nächste ");
        let german = ["wenn", "sobald", "falls"].iter().any(|word| lead.ends_with(word));
        let when = when_of(&done_by_me(&format!("{} {}", if german { "wenn" } else { "when" }, moment.replace("das nächste ", ""))))?;
        let mut rule = json!({"action": "add", "when": when.to_json(), "then": order});
        if next {
            rule["once"] = true.into();
        }
        sure(&rule, true).then_some(rule)
    });
    rule.or_else(|| rule_command(&s).filter(|rule| sure(rule, false) && (leads || !crate::later::ends_in_its_text(rule["then"].as_str().unwrap_or("")))))
}

/// "Look up when Bayern plays next": what stands behind these is looked for, and ties nothing.
pub(crate) static SEEKS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:please )?(?:look up|find out|check|google|search(?: for)?|see|schau nach|finde heraus) (?:when|if|whether|wann|wenn|ob)\b"));

/// No program and no PC is called that ("stop the music when it's over", "close Discord when you're done").
static NO_PROGRAM: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:its?|you|youre|your|hes?|shes?|they|theyre|we|i|im|ive|some(?:one|body|thing)|any(?:one|body|thing)|no(?:body|thing)|every(?:one|body|thing)|theres?|this|thats?|es|er|sie|du|wir|ich|jemand|niemand|etwas|alles)\b")
});

/// The rule in a sentence: when it fires and what is then to be done.
pub fn parse_rule(s: &str) -> Option<(When, String)> {
    if let Some(turned) = next_time(s) {
        return parse_rule(&turned);
    }
    let s = &*done_by_me(s);
    if let Some(found) = daily(s) {
        return Some(found);
    }
    // A WhatsApp message, its order behind it or (no "whenever" in front) before it.
    if let Some(found) = RULE_WHEN.captures(s).or_else(|| RULE_IF.captures(s)).and_then(|c| writes_rule(c.get(1)?.as_str())) {
        return Some(found);
    }
    if let Some(c) = RULE_WRITES_AFTER.captures(s).filter(|_| !RULE_WHEN.is_match(s)) {
        return Some((When::Writes(writer(&c["who"])?), format!("{}{}", c["order"].trim(), c.name("tail").map_or("", |tail| tail.as_str()))));
    }
    // ("When I get home, remind me to feed the cat" is the reminders' own: `reminders::parse_back`.)
    let once_back = |event: crate::room_camera::Event, order: &str| event == crate::room_camera::Event::Return && reminded(order).is_some() && !each_time(s);
    if let Some((event, order)) = RULE_WHEN.captures(s).or_else(|| RULE_IF.captures(s)).and_then(|c| crate::room_camera::Event::said(c.get(1)?.as_str())) {
        return (!order.is_empty() && !once_back(event, order)).then(|| (When::Sees(event), order.into()));
    }
    // "Pause the music when I leave the room", "tell me when someone comes in": the order first.
    // (What he asks is no order.)
    if let Some((event, order)) = crate::room_camera::Event::at_the_end(s) {
        let first = order.split(' ').next().unwrap_or("");
        if is_tell_me(order) {
            return Some((When::Sees(event), "tell me".into()));
        }
        let bids = (first == "say" || crate::ears::COMMAND_VERBS.contains(&first)) && !first.starts_with("remind") && !first.starts_with("erinner");
        return (bids || reminded(order).is_some() && !once_back(event, order)).then(|| (When::Sees(event), order.into()));
    }
    // "Remind me to eat when I open Steam", "remind me when I open Steam to eat".
    static REMINDED: LazyLock<[Regex; 2]> = LazyLock::new(|| {
        const WHEN: &str = "(?P<when>(?:whenever|every time|each time|when|as soon as|if|immer wenn|jedes (?:mal )?wenn|wenn|sobald) .+";
        [re(&format!("^(?P<ask>remind me|tell me|erinnere? mich) (?P<what>.+) {WHEN})$")), re(&format!("^(?P<ask>remind me|tell me|erinnere? mich) {WHEN}?) (?P<what>(?:to|that|about|of|an|ans|daran) .+)$"))]
    });
    let parted = REMINDED.iter().filter_map(|way| way.captures(s)).map(|c| (c["when"].to_string(), format!("{} {}", &c["ask"], &c["what"])));
    if let Some((event, order)) = parted.into_iter().find(|(_, order)| reminded(order).is_some()) {
        let (when, order) = parse_rule(&format!("{event} {order}"))?;
        // ("… when the store opens": no program of his.)
        let strange = matches!(&when, When::Starts(app) | When::Closes(app) if !known_app(app));
        return (!strange).then_some((when, order));
    }
    if let Some(found) = play_first(s) {
        return Some(found);
    }
    // A sound (said with "if" too: "if I clap twice, turn on the lights").
    if let Some((sound, order)) = RULE_WHEN.captures(s).or_else(|| RULE_IF.captures(s)).and_then(|c| crate::sound_sense::said(c.get(1)?.as_str())) {
        return Some((When::Hears(sound), order));
    }
    let as_it_is = [" is running", " is open", " läuft", " offen ist"].iter().any(|now| s.contains(now));
    let rest = RULE_WHEN.captures(s).or_else(|| RULE_IF.captures(s).filter(|_| !as_it_is))?.get(1)?.as_str();
    // ("When the game starts, turn the lights off": whichever he plays.)
    static A_GAME: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:the|a|any|my|das|ein|mein) (?:game|spiel) (?:(?P<on>starts|opens|launches|begins|is (?:started|running)|startet|läuft|beginnt)|closes|ends|quits|is (?:over|closed)|endet|zugeht)\b")
    });
    let of_a_game = A_GAME.replace(rest, |c: &regex::Captures| if c.name("on").is_some() { "i start a game" } else { "i stop gaming" });
    let rest = of_a_game.as_ref();
    if let Some(found) = pc_event(rest, false) {
        return Some(found);
    }
    if let Some(c) = RULE_I.captures(rest) {
        let (app, order) = split_app(c.name("rest")?.as_str())?;
        return Some((if c.name("starts").is_some() { When::Starts(app) } else { When::Closes(app) }, order));
    }
    let c = RULE_SUBJECT.captures(rest)?;
    let app = c.name("app")?.as_str().trim_start_matches("the ").trim_start_matches("my ").trim().to_string();
    let order = c.name("order")?.as_str().trim().to_string();
    // (What he does himself is no program: "when I get home, turn on the lights".)
    // (Nor is a film that "starts at eight and lasts two hours, when is it over?".)
    let more = matches!(order.split(' ').next(), Some("at" | "um" | "on" | "am" | "in" | "for" | "and" | "und"));
    let his = (more || matches!(app.split(' ').next(), Some("i" | "we" | "ich" | "wir" | "das" | "die" | "den" | "der" | "ein" | "eine" | "einen"))) && !known_app(&app);
    (!app.is_empty() && !his && app.split(' ').count() <= 3).then(|| (if c.name("starts").is_some() { When::Starts(app) } else { When::Closes(app) }, order))
}

/// "Whenever Minecraft starts, set the music to 20 percent", "every day at 7:30 open my
/// calendar", "list my rules", "delete rule 2", "delete the rule about Minecraft".
pub fn rule_command(s: &str) -> Option<Value> {
    // ("Call me when my alarm goes off": the telephone's own setting, no sound to listen for.)
    if SEEKS.is_match(s) || crate::telephone::command(s).is_some() {
        return None;
    }
    if RULE_LIST.is_match(s) {
        return Some(json!({"action": "list"}));
    }
    if let Some(c) = RULE_REMOVE.captures(s) {
        if c.name("all").is_some() {
            return Some(json!({"action": "remove", "all": true}));
        }
        return Some(match c.name("n").or(c.name("nth")).or(c.name("n2")).map(|n| n.as_str()) {
            Some("last") => json!({"action": "remove", "last": true}),
            Some(n) => {
                const NTH: [&str; 10] = ["one", "two", "three", "four", "five", "first", "second", "third", "fourth", "fifth"];
                json!({"action": "remove", "number": n.parse().ok().or_else(|| Some(NTH.iter().position(|nth| *nth == n)? as u64 % 5 + 1))?})
            }
            None => json!({"action": "remove", "about": c.name("about").map_or("", |about| about.as_str().trim())}),
        });
    }
    // "Watch my posture" is "tell me when I slouch", and "stop watching my posture" takes that back.
    if let Some(c) = POSTURE.captures(s) {
        let when = When::Sees(crate::room_camera::Event::Slouch);
        return Some(if c.name("off").is_some() { json!({"action": "remove", "about": when.words()}) } else { json!({"action": "add", "when": when.to_json(), "then": "tell me"}) });
    }
    // "Always tell me that, even when you're not listening": the message rule he has just made.
    if RULE_INSIST.is_match(s) {
        return Some(json!({"action": "insist"}));
    }
    let nothing_of_his = |when: &When| match when {
        When::Starts(app) | When::Closes(app) => NO_PROGRAM.is_match(app) && !known_app(app),
        When::Pc(_, PcEvent::Plays(game) | PcEvent::Stops(game)) => NO_GAME.is_match(game),
        _ => false,
    };
    // ("When does Queen play near me?" asks.)
    static ASKS: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:when|wann) (?:does|did|do (?:i|you|we|they|the)|is the (?:next|last)|are the|will|spielt|kommt|ist) "));
    if ASKS.is_match(s) && !s.contains(',') && !s.starts_with("when do not") {
        return None;
    }
    let (when, order) = parse_rule(s).filter(|(when, _)| !nothing_of_his(when))?;
    // ("Look up when Bayern plays next" asks for the day.)

    // ("Tell me to sit up straight when I slouch".)
    let order = if POSTURE.is_match(&order) { "tell me".to_string() } else { order };
    // (Only what he can carry out is a rule: "when Discord closes I feel lonely" is talk.)
    (!order.is_empty() && (is_tell_me(&order) || is_read_out(&order) || crate::ear::is_order(&order) || crate::light_talk::said_aloud(&order).is_some() || crate::screen_time::block_order(&order).is_some_and(|block| block.is_ok()) || crate::system_power::power_request(&order).is_some())).then(|| {
        let mut rule = json!({"action": "add", "when": when.to_json(), "then": order});
        // ("When I leave, remind me to take my keys": the next time, not each time.)
        if next_time(s).is_some() || reminded(&order).is_some() && !each_time(s) {
            rule["once"] = json!(true);
        }
        rule
    }).filter(|rule| rule["when"]["kind"] != "at" || reminded(rule["then"].as_str().unwrap_or("")).is_none()) // ("Every day at six remind me …" is a reminder that repeats.)
}

/// His rules: (the key each is kept by, when, what then).
pub(crate) fn rules() -> Vec<(String, When, String)> {
    // ("Every ten minutes until six" ends by itself.)
    let now = chrono::Local::now().timestamp();
    let (over, kept): (Vec<_>, Vec<_>) = crate::kit::list(RULE).into_iter().partition(|(_, v, _)| v["until"].as_i64().is_some_and(|until| until + 60 < now));
    for (key, ..) in over {
        crate::kit::remove(RULE, &key);
    }
    kept.into_iter().filter_map(|(key, v, _)| Some((key, When::of(&v["when"])?, v["then"].as_str()?.to_string()))).collect()
}

/// The rules' card on the board shows them as they are now.
fn refresh_rules_card() {
    if crate::kit::text_is_up(RULES) {
        crate::kit::show_text(RULES, "Rules // whenever … then …", &rules_text(), [500.0, 380.0]);
    }
}

/// Drops the rule kept by `key` (the protocol window).
pub(crate) fn drop_rule(key: &str) {
    crate::kit::remove(RULE, key);
    refresh_rules_card();
}

/// The rules removed last, as they stood in the store: "undo that" brings them back.
static GONE: Mutex<Vec<(String, Value)>> = Mutex::new(Vec::new());

/// The rules a removal takes. None: "delete that rule", and there are several.
pub(crate) fn rules_to_go(args: &Value) -> Option<Vec<(String, When, String)>> {
    let mut all = rules();
    if args["all"] == true {
        return Some(all);
    }
    if args["last"] == true {
        return Some(all.pop().into_iter().collect());
    }
    if let Some(n) = args["number"].as_u64() {
        return Some(all.into_iter().nth((n as usize).wrapping_sub(1)).into_iter().collect());
    }
    let about = args["about"].as_str().unwrap_or("").to_lowercase();
    if about.is_empty() && all.len() > 1 {
        return None;
    }
    all.retain(|(_, when, then)| when.words().to_lowercase().contains(&about) || then.to_lowercase().contains(&about));
    Some(all)
}

fn rules_text() -> String {
    let all = rules();
    if all.is_empty() {
        return "No rules yet.".to_string();
    }
    let lines: Vec<String> = all.iter().enumerate().map(|(k, (_, when, then))| format!("{}.  {}\n    → {then}", k + 1, capitalised(&when.words()))).collect();
    lines.join("\n\n")
}

pub(crate) fn capitalised(text: &str) -> String {
    let mut c = text.chars();
    c.next().map_or(String::new(), |first| first.to_uppercase().chain(c).collect())
}

pub fn rule(args: &Value) -> Result<String, String> {
    match args["action"].as_str().unwrap_or("list") {
        "add" => {
            let when = When::of(&args["when"]).ok_or("I did not catch when the rule should hold, Sir.")?;
            let then = args["then"].as_str().unwrap_or("").trim().to_string();
            if then.is_empty() {
                return Err("And what shall I do then, Sir?".to_string());
            }
            let kept = rules();
            // (What nobody watches for never comes.)
            let blind = match &when {
                When::Sees(_) if !crate::room_camera::watching() => " I'm not watching, though. Shall I start watching?".to_string(),
                When::Starts(app) | When::Closes(app) if !known_app(app) && !crate::platform::hands_off() => format!(" I know no program called {app}, though."),
                _ => String::new(),
            };
            let once = args["once"] == true;
            // (One kept for the next time only is no rule for each time yet.)
            if kept.iter().any(|(key, w, t)| *w == when && *t == then && crate::kit::get(RULE, key).is_none_or(|v| (once || v["once"] != true) && v["until"] == args["until"])) {
                return Ok(say("That rule is kept already.", format!("I have that rule already, Sir.{blind}")));
            }
            // The same order once more, with or without its "always": it takes the old one's place.
            if let Some((key, ..)) = kept.iter().find(|(_, w, t)| *w == when && bare(t).0 == bare(&then).0) {
                crate::kit::remove(RULE, key);
            }
            let until = args["until"].as_i64().and_then(|until| chrono::DateTime::from_timestamp(until, 0)).map(|at| at.with_timezone(&chrono::Local));
            let mut rule = json!({"when": when.to_json(), "then": then});
            if once {
                rule["once"] = true.into();
            }
            if let Some(until) = until {
                rule["until"] = until.timestamp().into();
            }
            crate::kit::put(RULE, &crate::kit::stamp(), &rule)?;
            refresh_rules_card();
            tracing::info!("[RULES] Kept: {} → {then}", when.words());
            let (tell, read) = (is_tell_me(&then), is_read_out(&then));
            // (An order in German is none for an English sentence.)
            let his = if !crate::brain::looks_german(&then) { to_him(&then) } else if reminded(&then).is_some() { "remind you".to_string() } else { "see to it".to_string() };
            let will = if tell { "tell you" } else if read { "read it out" } else { his.as_str() };
            let always = if (tell || read) && insists(&then) { ", whatever mode I am in" } else { "" };
            // (Said to Sir it is he who does it.)
            let words = match when {
                When::Every(mins) if until.is_some() => crate::reminders::so_often((mins as i64, until), chrono::Local::now()),
                _ => when.words(),
            };
            let whenever = capitalised(&words).replace("Whenever I ", "Whenever you ").replace(" my ", " your ");
            let whenever = if once { whenever.replacen("Whenever ", "When ", 1) } else { whenever };
            Ok(say(format!("Rule kept: {} → {then}", when.words()), format!("Understood, Sir. {whenever}, I'll {will}{always}.{blind}")))
        }
        "remove" => {
            let Some(gone) = rules_to_go(args) else {
                crate::kit::show_text(RULES, "Rules // whenever … then …", &rules_text(), [500.0, 380.0]);
                return crate::missing::run(&json!({"question": "Which one, Sir?", "orders": ["delete rule {}", "delete the rule about {}"], "tool": "whenever_rule"}));
            };
            if gone.is_empty() {
                return Err("I have no such rule, Sir.".to_string());
            }
            *lock(&GONE) = gone.iter().filter_map(|(key, ..)| Some((key.clone(), crate::kit::get(RULE, key)?))).collect();
            for (key, _, _) in &gone {
                crate::kit::remove(RULE, key);
            }
            refresh_rules_card();
            let told = match gone.as_slice() {
                [(_, when, then)] => format!("The rule '{then} {}' is gone, Sir.", when.words()),
                all => format!("{} rules are gone, Sir.", all.len()),
            };
            Ok(say(format!("{} rule(s) removed.", gone.len()), told))
        }
        "back" => {
            let gone = std::mem::take(&mut *lock(&GONE));
            for (key, value) in &gone {
                crate::kit::put(RULE, key, value)?;
            }
            refresh_rules_card();
            Ok(format!("{} rule(s) kept again.", gone.len()))
        }
        _ => {
            let n = rules().len();
            let text = rules_text();
            crate::kit::show_text(RULES, "Rules // whenever … then …", &text, [500.0, 380.0]);
            Ok(say(text, if n == 0 { "You have no rules yet, Sir.".to_string() } else { format!("{n} rule{}, Sir. On the board.", if n == 1 { "" } else { "s" }) }))
        }
    }
}

/// Whether the running program `process` (lower case, without ".exe") is the app a rule names.
fn is_app(app: &str, process: &str) -> bool {
    let named = app.to_lowercase();
    if let Some(spec) = crate::apps::find_spec(&named) {
        if spec.processes.contains(&process) {
            return true;
        }
    }
    let compact: String = named.chars().filter(|c| c.is_alphanumeric()).collect();
    let running: String = process.chars().filter(|c| c.is_alphanumeric()).collect();
    // (The program itself or a build of it, "discordptb", "codeinsiders": not a helper whose
    // name merely begins the same, "steamwebhelper".)
    const BUILDS: &[&str] = &["ptb", "canary", "beta", "dev", "development", "nightly", "insiders", "preview", "x64", "64", "32", "portable"];
    compact.len() >= 3 && (running == compact || running.strip_prefix(compact.as_str()).is_some_and(|rest| BUILDS.contains(&rest)))
}

/// "Tell me", "let me know", "sag mir Bescheid": the order of a rule or a protocol's step that
/// only has J.A.I. say what happened.
static TELL_ME: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:please\s+|just\s+|then\s+)?(?:tell\s+me|let\s+me\s+know|warn\s+me|alert\s+me|notify\s+me|inform\s+me|give\s+me\s+a\s+(?:shout|heads\s+up)|say\s+so|sag\s+(?:es\s+)?(?:mir\s+)?(?:bescheid|das)|sag\s+es\s+mir|gib\s+mir\s+bescheid|warne?\s+mich|benachrichtige\s+mich|informiere\s+mich)(?:\s+(?:about\s+it|about\s+that|right\s+away|immediately|at\s+once|please|sir|sofort|bitte|davon))*$")
});

pub fn is_tell_me(order: &str) -> bool {
    TELL_ME.is_match(&bare(order).0)
}

/// "Always …", "… even when you're not listening": Sir wants it said whatever mode J.A.I. is in.
static ALWAYS: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:(?P<lead>always|immer|in\s+any\s+case|no\s+matter\s+what)\s+)?(?P<order>.+?)(?P<tail>\s+(?:always|immer|no\s+matter\s+what|(?:even|auch)\s+(?:when|if|while|in|wenn|im)\s+.+))?$")
});
/// "Read it out", "read me the message", "lies sie mir vor": a message rule's order that has
/// J.A.I. say what was written.
static READ_OUT: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:please\s+|just\s+|then\s+)?(?:read\s+(?:it|that|them|(?:the|her|his|their)\s+messages?|what\s+(?:she|he|they)\s+(?:wrote|said|writes?))(?:\s+out)?(?:\s+(?:aloud|loud|loudly))?|read\s+out\s+(?:(?:the|her|his|their)\s+messages?|it|that|what\s+(?:she|he|they)\s+(?:wrote|writes?))|read\s+me\s+(?:(?:the|her|his|their)\s+messages?|it|that)(?:\s+out)?|tell\s+me\s+what\s+(?:she|he|they|it)\s+(?:wrote|said|says|writes?)|lies\s+(?:es|sie|die\s+nachricht)(?:\s+mir)?\s+vor|lies\s+mir\s+(?:die\s+nachricht|sie|es)\s+vor)(?:\s+(?:to\s+me|please|sir|bitte))*$")
});
/// "Always tell me that, even when you're not listening", "do that even while you are muted".
static RULE_INSIST: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:and\s+)?(?:always\s+)?(?:tell\s+me|say|do|read)\s+(?:that|it|this|so)(?:\s+out)?(?:\s+always)?\s+(?:even|auch)\s+(?:when|if|while|in|wenn)\s+.+$|^(?:and\s+)?always\s+(?:tell\s+me|say|do|read)\s+(?:that|it|this)(?:\s+out)?$")
});

/// An order without its "always" and its "even when …" (in plain words), and whether it had one.
pub fn bare(order: &str) -> (String, bool) {
    let said = crate::ear::words(order).join(" ");
    match ALWAYS.captures(&said) {
        Some(c) => (c["order"].to_string(), c.name("lead").is_some() || c.name("tail").is_some()),
        None => (said, false),
    }
}

/// Whether an order is to be said even while J.A.I. is silent or not listening.
pub fn insists(order: &str) -> bool {
    bare(order).1
}

pub fn is_read_out(order: &str) -> bool {
    READ_OUT.is_match(&bare(order).0)
}

/// What J.A.I. says of a message for the orders that wait on it ("tell me", "read it out"), and
/// whether one of them insists on it; None when none of them has him say anything.
/// `group`: the group it was written in.
pub fn message_line(orders: &[String], sender: &str, group: Option<&str>, text: &str) -> Option<(String, bool)> {
    let (tell, read) = (orders.iter().any(|o| is_tell_me(o)), orders.iter().any(|o| is_read_out(o)));
    let always = orders.iter().any(|o| insists(o) && (is_tell_me(o) || is_read_out(o)));
    let text: String = text.trim().chars().take(600).collect();
    let line = match (read, group) {
        (true, None) => format!("{sender} writes: {text}"),
        (true, Some(crate::whatsapp_client::GROUP)) => format!("{sender} writes in a group: {text}"),
        (true, Some(group)) => format!("{sender} writes in {group}: {text}"),
        (false, None) => format!("{sender} has written to you on WhatsApp, Sir."),
        (false, Some(crate::whatsapp_client::GROUP)) => format!("{sender} has written in a WhatsApp group, Sir."),
        (false, Some(group)) => format!("{sender} has written in the group {group}, Sir."),
    };
    (tell || read).then_some((line, always))
}

/// A WhatsApp message came in: the rules and protocols that wait on its sender are carried out
/// ("tell me" and "read it out" are said at once; while J.A.I. is not listening only when Sir
/// said always, else they go to the board). Whether any did. (A test and a scripted session
/// run none.)
pub async fn wrote(tools: &crate::tools::ToolContext, m: &crate::whatsapp_client::WhatsAppMessage) -> bool {
    use crate::stark::StarkEvent;
    if cfg!(test) || crate::platform::in_test_session() {
        return false;
    }
    let cc = tools.config.read(|c| c.whatsapp.default_country_code.clone());
    let sender = crate::contacts::fold(&m.sender);
    // A group left out (the groups switch off) reaches only the rules that name its writer.
    let anyone = m.source != crate::whatsapp_client::LEFT_OUT;
    let from = |when: &When| match when {
        When::Writes(who) if who.is_empty() => anyone,
        When::Writes(who) => {
            crate::whatsapp_client::fits(&crate::contacts::fold(who), &sender) > 0 || tools.stark.whatsapp.who(&tools.stark.contacts, who, &cc).is_ok_and(|p| crate::contacts::fold(&p.name) == sender)
        }
        _ => false,
    };
    let orders: Vec<String> = rules().into_iter().filter(|(_, when, _)| from(when)).map(|(_, _, then)| then).collect();
    // (None that waits for words of his: he does not know of the message yet.)
    let protocols: Vec<crate::protocols::Protocol> = tools.protocols.list().into_iter().filter(|p| !crate::conditions::waits_for_words(p) && p.when.iter().any(|line| when_of(line).is_some_and(|when| from(&when)))).collect();
    let (orders, protocols) = crate::conditions::due(Some(tools), orders, protocols, crate::room_camera::reading()).await;
    if orders.is_empty() && protocols.is_empty() {
        return false;
    }
    tracing::info!("[RULES] A message from {}: {} rule(s), {} protocol(s)", m.sender, orders.len(), protocols.len());
    let says = |order: &str| is_tell_me(order) || is_read_out(order);
    let said: Vec<String> = orders.iter().cloned().chain(protocols.iter().flat_map(|p| p.steps.iter().filter(|s| s.tool == crate::protocols::ORDER).filter_map(|s| s.args["order"].as_str().map(str::to_string)))).filter(|o| says(o)).collect();
    if let Some((line, always)) = message_line(&said, &m.sender, m.group(), &m.message_text) {
        if said.iter().any(|o| is_read_out(o)) {
            tools.stark.whatsapp.mark_read(&[m.id]);
        }
        let _ = tools.stark.events.send(if always {
            StarkEvent::Insist(line)
        } else if crate::listening_lock::is_locked() {
            StarkEvent::Notice(line)
        } else {
            StarkEvent::Alert(line)
        });
    }
    for then in orders {
        had_its_moment(from, &then);
        if says(&then) {
            continue;
        }
        crate::hud_notify::record(&format!("Rule: a message from {} → {then}", m.sender), false);
        let _ = tools.stark.events.send(StarkEvent::RunMacro { name: format!("rule (a message from {})", m.sender), steps: vec![then], quiet: false });
    }
    for p in protocols {
        crate::hud_notify::record(&format!("A message from {} → {}", m.sender, crate::protocols::display_name(&p.name)), false);
        let tools = tools.clone();
        // (Its "tell me" and "read it out" are said above: `message` has it leave them out.)
        tokio::spawn(async move {
            let _ = tools.execute("manage_stark_protocol", &json!({ "action": "execute_protocol", "protocol_name": p.name, "message": true })).await;
        });
    }
    true
}

/// "Always tell me that, even when you're not listening": the newest message rule that has him
/// say something now insists; with none, he always tells of what the message protocols wait on.
pub fn insist(tools: &crate::tools::ToolContext) -> Result<String, String> {
    let newest = rules().into_iter().rev().find(|(_, when, then)| matches!(when, When::Writes(_)) && (is_tell_me(then) || is_read_out(then)));
    let always: Vec<(When, String)> = match newest {
        Some((_, when, then)) => vec![(when, format!("always {}", bare(&then).0))],
        None => tools.protocols.list().iter().flat_map(|p| p.when.iter().filter_map(|line| when_of(line))).filter(|when| matches!(when, When::Writes(_))).map(|when| (when, "always tell me".to_string())).collect(),
    };
    let Some((first, _)) = always.first() else { return Err("I have no rule about a message yet, Sir.".to_string()) };
    let words = capitalised(&first.words());
    for (when, then) in &always {
        rule(&json!({"action": "add", "when": when.to_json(), "then": then}))?;
    }
    Ok(say(format!("{words}: said whatever mode J.A.I. is in."), format!("Understood, Sir. {words}, I'll say so even while I am silent or not listening.")))
}

/// Whether what set a rule or a protocol off was no word to him (a clap, a snap, a knock): then
/// he does what it says without a word of his own, unless it says to say something (Sir,
/// 2026-11-22).
fn without_a_word(when: &When) -> bool {
    matches!(when, When::Hears(_) | When::Sees(_) | When::Every(_))
}

/// Something happened that rules and protocols of his wait on: of those, the ones whose
/// conditions hold (`conditions::due`) are carried out, a rule's order as if Sir had typed it
/// ("tell me" is said at once, with what happened). Whether any was.
async fn set_off(tools: &crate::tools::ToolContext, when: &When) -> bool {
    let matches = |wanted: &When| match (wanted, when) {
        (When::Sees(w), When::Sees(event)) => w.accepts(*event),
        _ => wanted == when,
    };
    let orders = rules().into_iter().filter(|(_, w, _)| matches(w)).map(|(_, _, then)| then).collect();
    let protocols = tools.protocols.list().into_iter().filter(|p| p.when.iter().any(|line| when_of(line).as_ref().is_some_and(matches))).collect();
    // At departure the live views are already empty. Use the last confident reading at the exit.
    let view = match when {
        When::Sees(crate::room_camera::Event::Leave(wearing)) => crate::room_camera::Reading { present: Some(false), wearing: *wearing, ..Default::default() },
        _ => crate::room_camera::reading(),
    };
    let (orders, protocols) = crate::conditions::due(Some(tools), orders, protocols, view).await;
    let any = !orders.is_empty() || !protocols.is_empty();
    let words = when.words();
    for then in orders {
        tracing::info!("[RULES] {words}: {then}");
        had_its_moment(matches, &then);
        crate::hud_notify::record(&format!("Rule: {words} → {then}"), false);
        let quiet = without_a_word(when) && !crate::protocols::wants_an_answer(&then);
        let event = if is_tell_me(&then) { crate::stark::StarkEvent::Alert(when.news()) } else { crate::stark::StarkEvent::RunMacro { name: format!("rule ({words})"), steps: vec![then], quiet } };
        let _ = tools.stark.events.send(event);
    }
    for p in protocols {
        tracing::info!("[PROTOCOL] {words}: the {} protocol", p.name);
        crate::hud_notify::record(&format!("{} → {}", capitalised(&words), crate::protocols::display_name(&p.name)), false);
        let tools = tools.clone();
        let args = json!({ "action": "execute_protocol", "protocol_name": p.name, "because": when.news(), "quiet": without_a_word(when) });
        tokio::spawn(async move {
            let _ = tools.execute("manage_stark_protocol", &args).await;
        });
    }
    any
}

/// A sound was heard: the rules and protocols that wait on it are carried out. Whether any was
/// (Sir's own rule for a sound takes the place of J.A.I.'s own reaction to it). (A test and a
/// scripted session run none.)
pub async fn heard(tools: &crate::tools::ToolContext, sound: Sound) -> bool {
    !cfg!(test) && !crate::platform::in_test_session() && set_off(tools, &When::Hears(sound)).await
}

/// The room camera saw something: as `heard`, and whether any of them ran.
pub async fn seen(tools: &crate::tools::ToolContext, event: crate::room_camera::Event) -> bool {
    !crate::smart_home::guarded() && set_off(tools, &When::Sees(event)).await
}

/// Watches what starts and closes, the clock and the PCs, and has the rules' orders carried out
/// as if Sir had typed them and the protocols that wait on it engaged. (A test and a scripted
/// session run no rules.)
pub fn start(tools: crate::tools::ToolContext, stop: tokio_util::sync::CancellationToken) {
    if cfg!(test) || crate::platform::in_test_session() {
        return;
    }
    tokio::spawn(async move {
        let mut running: Option<std::collections::HashSet<String>> = None;
        let mut last_minute = None;
        let mut last_game: Option<Option<String>> = None;
        let mut ticks = 0u64;
        let mut tick = tokio::time::interval(Duration::from_secs(4));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                _ = stop.cancelled() => return,
                _ = tick.tick() => {}
            }
            // (What the dashboard on the upright monitor shows, while it is on; and, once a
            // minute, the names of the desk layouts for the fast path.)
            crate::kit_screen::gather(&tools);
            // The guests' time is up: said on the board, not aloud.
            if crate::speaker_id::guests_just_left() {
                crate::hud_notify::record("Guest mode is over: I answer to you alone again.", false);
            }
            if ticks % 15 == 0 {
                crate::kit_screen::sync_layouts(&tools);
                crate::countdowns::refresh();
            }
            if ticks == 0 {
                crate::desktop_notes::restore();
            }
            ticks += 1;
            let all = rules();
            let protocols = tools.protocols.list();
            let waiting: Vec<When> = all.iter().map(|(_, when, _)| when.clone()).chain(protocols.iter().flat_map(|p| &p.when).filter_map(|line| when_of(line))).collect();
            // (The radar listens for every kind of sound while something waits on one.)
            let sounds = waiting.iter().any(|when| matches!(when, When::Hears(_)));
            let others = waiting.iter().any(|when| matches!(when, When::Hears(crate::sound_sense::Sound::SomeoneElse)));
            crate::sound_sense::set_awaited(sounds, sounds && protocols.iter().any(crate::conditions::waits_for_words), others);
            // What the other PCs did, and the game on this one ("i": the first look only learns it).
            let mut pcs = crate::fleet::events();
            let game = crate::vram_guard::game_now().map(|(game, _)| game);
            if let Some(before) = last_game.replace(game.clone()).filter(|before| *before != game) {
                pcs.extend(before.map(|g| ("i".to_string(), PcEvent::Stops(g))));
                pcs.extend(game.map(|g| ("i".to_string(), PcEvent::Plays(g))));
            }
            // (By his third look he is up himself.)
            let starts = When::Pc("i".into(), PcEvent::Online);
            if ticks == 3 && waiting.contains(&starts) && just_logged_in() {
                pcs.push(("i".to_string(), PcEvent::Online));
            }
            if waiting.is_empty() {
                running = None;
                continue;
            }
            let (mut started, mut closed) = (Vec::new(), Vec::new());
            if waiting.iter().any(|when| matches!(when, When::Starts(_) | When::Closes(_))) {
                let now: std::collections::HashSet<String> = crate::platform::programs().iter().map(|name| name.to_lowercase().trim_end_matches(".exe").to_string()).collect();
                // (The first look only learns what runs: a rule fires on a change, not on a start of his own.)
                if let Some(before) = &running {
                    started = now.difference(before).cloned().collect();
                    closed = before.difference(&now).cloned().collect();
                }
                running = Some(now);
            }
            let clock = chrono::Local::now();
            let minute = (clock.hour(), clock.minute());
            let new_minute = (last_minute != Some(minute)).then_some(minute);
            last_minute = Some(minute);
            let mut done: Vec<When> = Vec::new();
            for when in waiting.into_iter().filter(|when| when.fires(&started, &closed, new_minute, &pcs)) {
                // (What several of them wait on is one happening.)
                if !done.contains(&when) {
                    done.push(when.clone());
                    let tools = tools.clone();
                    tokio::spawn(async move { set_off(&tools, &when).await });
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(text: &str) -> String {
        crate::ear::words(text).join(" ")
    }

    /// The orders of the rules that fire.
    fn fired(started: &[String], closed: &[String], minute: Option<(u32, u32)>, pcs: &[(String, PcEvent)]) -> Vec<(When, String)> {
        rules().into_iter().filter(|(_, when, _)| when.fires(started, closed, minute, pcs)).map(|(_, when, then)| (when, then)).collect()
    }

    #[test]
    fn notes_are_taken_shown_searched_and_deleted() {
        let _one = crate::kit::test_lock();
        let said = "Jay, note: Maths test on Friday, chapters 3 and 4.";
        assert_eq!(notebook_command(&plain(said), said), Some(json!({"action": "add", "text": "Maths test on Friday, chapters 3 and 4."})), "the note keeps its capitals and commas");
        for (said, text) in [("Take a note that the bike needs air", "the bike needs air"), ("write down buy milk", "buy milk"), ("Notiz: Zahnarzt anrufen", "Zahnarzt anrufen")] {
            assert_eq!(notebook_command(&plain(said), said), Some(json!({"action": "add", "text": text})), "{said}");
        }
        // What he is to remember for good is the older order: his long-term memory, not a note.
        for said in ["Notiere dir, dass Oma am Sonntag kommt", "Note that my locker code is 4512"] {
            assert!(crate::intents::is_memory_command(said), "{said}");
            assert_eq!(notebook_command(&plain(said), said), None, "{said}");
        }
        assert_eq!(notebook_command("show my notes", "x"), Some(json!({"action": "show"})));
        for said in ["whats the last note", "what was my last note", "read me my last note", "show me the last note", "was ist meine letzte notiz", "what did i just write down"] {
            assert_eq!(notebook_command(said, "x"), Some(json!({"action": "show", "last": true})), "{said}");
        }
        assert_eq!(notebook_command("what did i note about the test", "x"), Some(json!({"action": "show", "query": "the test"})));
        assert_eq!(notebook_command("delete the last note", "x"), Some(json!({"action": "delete_last"})));
        for said in ["Write that down for me", "note that down", "make a note of that", "Schreib das auf", "put that in my notes"] {
            assert_eq!(notebook_command(&crate::intents::normalize_phrase(said), said), Some(json!({"action": "add", "from_last_reply": true})), "{said}");
        }
        assert_eq!(what_was_said("What is 15 percent of 80?", "12, Sir."), "What is 15 percent of 80? 12, Sir.");
        assert_eq!(what_was_said("My locker is number 45", "Very well, Sir."), "My locker is number 45");
        for said in ["what is a note", "play a high note", "I noted nothing"] {
            assert_eq!(notebook_command(&plain(said), said), None, "{said}");
        }
        // Kept, found by their words, and gone on his word.
        assert!(notebook(&json!({"action": "show"})).unwrap().contains("empty"));
        notebook(&json!({"action": "add", "text": "Maths test on Friday"})).unwrap();
        notebook(&json!({"action": "add", "text": "Buy milk"})).unwrap();
        assert_eq!(notes_text(None, None).1, 2);
        let (found, n) = notes_text(Some("maths friday"), None);
        assert!(n == 1 && found.contains("Maths test on Friday"), "{found}");
        assert!(notes_text(None, None).0.find("Buy milk") < notes_text(None, None).0.find("Maths test"), "the newest first");
        assert!(notebook(&json!({"action": "delete_last"})).unwrap().contains("Buy milk"));
        assert!(notebook(&json!({"action": "clear"})).unwrap().contains("1 notes deleted"));
        assert!(notebook(&json!({"action": "delete_last"})).is_err());
        crate::kit::close_text(NOTEBOOK);
    }

    #[test]
    fn birthdays_are_kept_by_voice_and_noted_the_evening_before() {
        let set = |m: u32, d: u32, y: Option<i32>, name: &str, german: bool| Some(json!({"action": "set", "name": name, "month": m, "day": d, "year": y, "german": german}));
        for (said, want) in [
            ("Max's birthday is on 3 March", set(3, 3, None, "Max", false)),
            ("Remember that Max Mustermann's birthday is on March 3rd, 2008.", set(3, 3, Some(2008), "Max Mustermann", false)),
            ("Anna has her birthday on the 29th of February", set(2, 29, None, "Anna", false)),
            ("Thomas’ birthday is 12.10.", set(10, 12, None, "Thomas", false)),
            ("Max hat am 3. März Geburtstag", set(3, 3, None, "Max", true)),
            ("Der Geburtstag von Herr Müller ist am 03.03.1970", set(3, 3, Some(1970), "Herr Müller", true)),
            ("Pauls Geburtstag ist am 1. Mai", set(5, 1, None, "Pauls", true)),
            ("My brother's birthday is on the 20th of April", set(4, 20, None, "your brother", false)),
            ("mark the 20th of April as my little sister's birthday", set(4, 20, None, "your little sister", false)),
            ("Add my brother's birthday on April 20th", set(4, 20, None, "your brother", false)),
        ] {
            assert_eq!(birthday_command(said), want, "{said}");
        }
        for (said, name) in [("When is Max's birthday?", "Max"), ("when does Anna have her birthday", "Anna"), ("Wann hat Paul Geburtstag?", "Paul"), ("wann ist Thomas' Geburtstag", "Thomas"), ("When is my brother's birthday?", "your brother")] {
            assert_eq!(birthday_command(said), Some(json!({"action": "when", "name": name})), "{said}");
        }
        for (said, day) in [("Whose birthday is it today?", Some(0)), ("who has a birthday tomorrow", Some(1)), ("Who has their birthday next?", None), ("Whose birthdays are coming up?", None), ("whose birthday is coming up", None), ("whose birthday comes next", None), ("when is the next birthday", None), ("Wer hat heute Geburtstag?", Some(0)), ("Wer hat als nächstes Geburtstag?", None), ("Hat morgen jemand Geburtstag?", Some(1)), ("are there any birthdays coming up", None)] {
            // (By night tomorrow is the day that comes.)
            let today = chrono::Local::now().date_naive();
            let day = day.map(|day| if day == 1 { (crate::pim::parse_day("tomorrow", today).unwrap() - today).num_days() } else { day });
            assert_eq!(birthday_command(said), Some(day.map_or(json!({"action": "coming"}), |day| json!({"action": "coming", "from": day, "to": day}))), "{said}");
        }
        // Sir's own.
        for (said, want) in [
            ("My birthday is on 3 May", set(5, 3, None, "you", false)),
            ("I was born on May 3rd, 2009.", set(5, 3, Some(2009), "you", false)),
            ("Remember that my birthday is the 3rd of May", set(5, 3, None, "you", false)),
            ("Mein Geburtstag ist am 3. Mai", set(5, 3, None, "you", true)),
            ("Ich habe am 3. Mai Geburtstag", set(5, 3, None, "you", true)),
        ] {
            assert_eq!(birthday_command(said), want, "{said}");
        }
        for (said, name) in [("When is my birthday?", "you"), ("How many days until my birthday?", "you"), ("wann habe ich Geburtstag", "you"), ("Wie lange noch bis zu meinem Geburtstag?", "you"), ("how long until Max's birthday", "Max")] {
            assert_eq!(birthday_command(said), Some(json!({"action": "when", "name": name})), "{said}");
        }
        for not in ["what do people do on birthdays", "I was born in Musterstadt", "I was born on a Monday", "his birthday is on 3 March", "Max's birthday is on Friday", "Max's birthday is on 31 February", "when is the birthday party", "the birthday cake is in the fridge", "wann hat die Bäckerei geöffnet"] {
            assert_eq!(birthday_command(not), None, "{not}");
        }
        let day = |y: i32, m: u32, d: u32| chrono::NaiveDate::from_ymd_opt(y, m, d).unwrap();
        assert_eq!(next_birthday(day(2026, 11, 16), 3, 3), day(2027, 3, 3), "past this year: next year");
        assert_eq!(next_birthday(day(2026, 3, 3), 3, 3), day(2026, 3, 3), "today is today");
        assert_eq!(next_birthday(day(2026, 11, 16), 2, 29), day(2027, 2, 28), "29 February outside a leap year");
        assert_eq!(next_birthday(day(2027, 11, 16), 2, 29), day(2028, 2, 29));
        assert_eq!(birthday_when(day(2026, 11, 16), "Max", 3, 3, Some(2008)), "Max's birthday is on 3 March, Sir. That's in 107 days: Max turns 19.");
        assert_eq!(birthday_when(day(2026, 3, 2), "Anna", 3, 3, None), "Anna's birthday is on 3 March, Sir. That's tomorrow.");
        assert_eq!(birthday_when(day(2026, 5, 1), "you", 5, 3, Some(2009)), "Your birthday is on 3 May, Sir. That's in 2 days: you turn 17.");
        assert_eq!(birthday_when(day(2026, 5, 3), "you", 5, 3, None), "Your birthday is on 3 May, Sir. That's today. Happy birthday!");
        let known = || vec![("Max".to_string(), 3, 3, Some(2008)), ("your brother".to_string(), 4, 20, None), ("Anna".to_string(), 3, 4, None)];
        assert_eq!(birthdays_coming(day(2026, 3, 3), Some((0, 0)), known()), "Max today, turning 18, Sir.");
        assert_eq!(birthdays_coming(day(2026, 3, 3), Some((0, 6)), known()), "Max today, turning 18 and Anna tomorrow, Sir.");
        assert_eq!(birthdays_coming(day(2026, 3, 10), Some((0, 0)), known()), "Nobody I know of today, Sir. The next is your brother on the 20th of April.");
        assert_eq!(birthdays_coming(day(2026, 3, 10), None, known()), "Your brother on the 20th of April, Sir.");
        assert_eq!(birthdays_coming(day(2026, 3, 10), None, Vec::new()), "I know of no birthdays yet, Sir.");
        // (A Friday.)
        let asked = |said: &str| days_asked(said, day(2026, 12, 25));
        assert_eq!((asked("any birthdays this week"), asked("any birthdays next week")), (Some((0, 2)), Some((3, 9))));
        assert_eq!((asked("who has a birthday this month"), asked("any birthdays next month")), (Some((0, 6)), Some((7, 37))));

        let at = |d: u32, h: u32| day(2026, 3, d).and_hms_opt(h, 0, 0).unwrap();
        let people = [("Max".to_string(), 3, 3, Some(2008)), ("Anna".to_string(), 3, 4, None)];
        let calendar = [(day(2026, 3, 3), "Geburtstag Oma".to_string()), (day(2026, 3, 3), "Max's Birthday".to_string()), (day(2026, 3, 3), "Dentist".to_string())];
        let (key, title, body, spoken) = birthday_note(at(2, 20), &people, &calendar).expect("the evening before");
        assert_eq!((key.as_str(), title.as_str()), ("2026-03-03|tomorrow", "BIRTHDAY // TOMORROW"));
        assert_eq!(body, "Max, who turns 18\nGeburtstag Oma", "a calendar birthday of a kept name is not doubled; other events are not birthdays");
        assert_eq!(spoken, "Birthdays tomorrow, Sir: Max, who turns 18 and Geburtstag Oma.");
        assert_eq!(birthday_note(at(3, 8), &people, &[]).map(|n| n.3), Some("A birthday today, Sir: Max, who turns 18.".to_string()));
        assert_eq!(birthday_note(at(3, 20), &people, &[]).map(|n| n.0), Some("2026-03-04|tomorrow".to_string()), "Anna's is the next evening's");
        let own = [("you".to_string(), 3, 3, None), ("Max".to_string(), 3, 3, None)];
        let told = |at, people: &[_]| birthday_note(at, people, &[(day(2026, 3, 3), "Mein Geburtstag".to_string())]).map(|n| (n.2, n.3));
        assert_eq!(told(at(3, 8), &own[..1]), Some(("Yours".into(), "Happy birthday, Sir!".into())));
        assert_eq!(told(at(3, 8), &own), Some(("Yours\nMax".into(), "Happy birthday, Sir! A birthday today, Sir: Max.".into())));
        assert_eq!(birthday_note(at(2, 20), &own[..1], &[]), None, "no word the evening before");
        for quiet in [at(2, 18), at(2, 23), at(3, 6), at(3, 12), at(10, 20)] {
            assert_eq!(birthday_note(quiet, &people, &calendar), None, "{quiet}");
        }
    }

    #[test]
    fn where_he_put_a_thing_is_kept_and_told() {
        let _one = crate::kit::test_lock();
        let heard = |said: &str| place_command(&crate::intents::normalize_phrase(said));
        let said = |said: &str| heard(said).and_then(|a| a["said"].as_str().map(str::to_string));
        assert_eq!(said("My keys are in the top drawer.").as_deref(), Some("your keys are in the top drawer"));
        assert_eq!(said("I put the charger behind the TV").as_deref(), Some("your charger is behind the tv"));
        assert_eq!(said("Ich habe den Schlüssel in die Schublade gelegt").as_deref(), Some("schlüssel liegt in der schublade"));
        assert_eq!(said("Meine Brille liegt auf dem Schreibtisch").as_deref(), Some("brille liegt auf dem schreibtisch"));
        assert_eq!(said("Mein Handy liegt im Auto").as_deref(), Some("handy liegt im auto"));
        assert_eq!(said("The spare batteries are in the kitchen drawer").as_deref(), Some("your spare batteries are in the kitchen drawer"));
        assert_eq!(said("I put a pizza in the oven").as_deref(), Some("your pizza is in the oven"));
        // Not a thing put somewhere: a mode, a state, a name, a question.
        for said in ["my phone is on silent", "my pc is in game mode", "my name is in the credits", "my next lesson is in room 3", "what is in my notes", "where is the iss", "the weather is in the news"] {
            assert_eq!(heard(said), None, "{said}");
        }
        // "Where did I put …" is always his; "where is my …" only once he told J.A.I.
        assert_eq!(heard("where is my wallet"), None);
        assert_eq!(heard("where are the spare batteries"), None);
        assert!(place(&json!({"action": "where", "thing": "wallet"})).unwrap().contains("haven't told me"));
        for said in ["My keys are in the top drawer.", "Ich habe meinen Ladekabel in die Tasche gelegt"] {
            place(&heard(said).unwrap()).unwrap();
        }
        for (asked, answer) in [("Where did I put my keys?", "your keys are in the top drawer"), ("where are my key", "your keys are in the top drawer"), ("Wo ist mein Ladekabel?", "ladekabel liegt in der tasche"), ("wo habe ich mein ladekabel hingelegt", "ladekabel liegt in der tasche")] {
            let args = heard(asked).unwrap_or_else(|| panic!("{asked}"));
            let told = place(&args).unwrap();
            assert!(told.contains(answer) && told.contains("today at"), "{asked}: {told}");
        }
        // The newest place wins; the day is said as he would.
        place(&heard("my keys are on the kitchen table").unwrap()).unwrap();
        assert!(place(&json!({"action": "where", "thing": "keys"})).unwrap().contains("kitchen table"));
        // Another thing with that word in its name, told later, is not the thing itself.
        place(&heard("my car keys are in the red box").unwrap()).unwrap();
        assert!(place(&json!({"action": "where", "thing": "keys"})).unwrap().contains("kitchen table"));
        let now = chrono::NaiveDate::from_ymd_opt(2026, 11, 16).unwrap().and_hms_opt(9, 0, 0).unwrap();
        assert_eq!(when_said("2026-11-15 18:04:00.000", now), "yesterday at 18:04");
        assert_eq!(when_said("2026-11-12 07:00:00.000", now), "on Thursday");
        assert_eq!(when_said("2026-10-03 07:00:00.000", now), "on 3 October");
    }

    #[test]
    fn the_sleep_timer_is_set_asked_about_and_cancelled() {
        for (said, minutes, what) in [
            ("stop the music in 30 minutes", 30, "music"),
            ("turn off everything in an hour", 60, "everything"),
            ("sleep timer 20 minutes", 20, "music"),
            ("set a sleep timer for half an hour", 30, "music"),
            ("everything off in 10 minutes", 10, "everything"),
            ("mach die musik in 15 minuten aus", 15, "music"),
        ] {
            assert_eq!(sleep_command(said), Some(json!({"action": "set", "minutes": minutes, "what": what})), "{said}");
        }
        assert_eq!(sleep_command("cancel the sleep timer"), Some(json!({"action": "cancel"})));
        assert_eq!(sleep_command("how long is left on the sleep timer"), Some(json!({"action": "status"})));
        for said in ["stop the music", "stop the music in the kitchen", "sleep", "set a timer for 20 minutes"] {
            assert_eq!(sleep_command(said), None, "{said}");
        }
        // Stopping the music at once stays what it was.
        assert!(crate::intents::is_media_stop("stop the music") && !crate::intents::is_media_stop("stop the music in 30 minutes"));
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            *lock(&SLEEPING) = None;
            assert!(sleep_timer(&json!({"action": "status"})).unwrap().contains("No sleep timer"));
            assert!(sleep_timer(&json!({"action": "set", "minutes": 30, "what": "music"})).unwrap().contains("in 30 minutes"));
            assert_eq!(sleep_left().as_deref(), Some("music off in 30 min"));
            assert!(sleep_timer(&json!({"action": "cancel"})).unwrap().contains("cancelled"));
            assert_eq!(sleep_left(), None);
        });
        assert_eq!((minutes_words(1), minutes_words(60), minutes_words(120), minutes_words(45)), ("a minute".to_string(), "an hour".to_string(), "2 hours".to_string(), "45 minutes".to_string()));
    }

    /// Sir's PCs and his friends' (2026-11-21: "when a friend of mine on his pc does something"):
    /// what they do in a rule and in a protocol's WHEN line, and this PC's own game.
    #[test]
    fn what_another_pc_does_is_a_rule_and_a_protocols_when() {
        let pc = |who: &str, what: PcEvent| When::Pc(who.into(), what);
        for (line, when) in [
            ("Max comes online", pc("max", PcEvent::Online)),
            ("Whenever Max's PC goes offline", pc("maxs", PcEvent::Offline)),
            ("max starts a game", pc("max", PcEvent::Plays(String::new()))),
            ("Max plays Rocket League", pc("max", PcEvent::Plays("rocket league".into()))),
            ("max starts minecraft", pc("max", PcEvent::Plays("minecraft".into()))),
            ("Max stops playing", pc("max", PcEvent::Stops(String::new()))),
            ("I start a game", pc("i", PcEvent::Plays(String::new()))),
            ("Minecraft starts", When::Starts("minecraft".into())),
            ("when Discord closes", When::Closes("discord".into())),
            ("every day at 7:30", When::At(7, 30)),
        ] {
            assert_eq!(when_of(line), Some(when), "{line}");
        }
        for line in ["", "max", "what a nice day", "i feel like it"] {
            assert_eq!(when_of(line), None, "{line}");
        }
        // In a rule the order follows.
        assert_eq!(parse_rule("whenever max comes online play my playlist"), Some((pc("max", PcEvent::Online), "play my playlist".into())));
        assert_eq!(parse_rule("whenever max starts a game then mute the music"), Some((pc("max", PcEvent::Plays(String::new())), "mute the music".into())));
        for said in ["when i start a game open discord", "when the game starts open discord", "whenever a game starts open discord", "wenn das spiel startet open discord"] {
            assert_eq!(parse_rule(said), Some((pc("i", PcEvent::Plays(String::new())), "open discord".into())), "{said}");
        }
        assert_eq!(parse_rule("whenever a game closes open discord"), Some((pc("i", PcEvent::Stops(String::new())), "open discord".into())));
        // The music in front, for a program he knows; a song's own "when" is none.
        for said in ["play my gym playlist when i open steam", "play my gym playlist every time i start steam"] {
            assert_eq!(parse_rule(said), Some((When::Starts("steam".into()), "play my gym playlist".into())), "{said}");
        }
        assert_eq!(parse_rule("spiel jazz wenn ich steam schließe"), Some((When::Closes("steam".into()), "spiel jazz".into())));
        assert_eq!(parse_rule("play something loud when the game starts"), Some((pc("i", PcEvent::Plays(String::new())), "play something loud".into())));
        for song in ["play wake me up when september ends", "play when i come around", "play only when i sleep", "play what if i start over"] {
            assert_eq!(parse_rule(song), None, "{song}");
        }
        assert_eq!(parse_rule("when i open spotify set the volume to 30"), Some((When::Starts("spotify".into()), "set the volume to 30".into())), "his own program stays the app rule");
        // Fired by what the PC did: its name as said ("maxs": Max's), any game or the one named.
        let heard = [("max".to_string(), PcEvent::Plays("Minecraft: Java Edition".into()))];
        assert!(pc("maxs", PcEvent::Plays(String::new())).fires(&[], &[], None, &heard));
        assert!(pc("max", PcEvent::Plays("minecraft".into())).fires(&[], &[], None, &heard));
        assert!(!pc("max", PcEvent::Plays("fortnite".into())).fires(&[], &[], None, &heard));
        assert!(!pc("erika", PcEvent::Plays(String::new())).fires(&[], &[], None, &heard));
        assert!(!pc("max", PcEvent::Online).fires(&[], &[], None, &heard));
        // Kept and read back as a rule, and said in words.
        let when = pc("max", PcEvent::Plays("minecraft".into()));
        assert_eq!(When::of(&when.to_json()), Some(when.clone()));
        assert_eq!(when.words(), "whenever Max plays minecraft");
        assert_eq!(pc("i", PcEvent::Plays(String::new())).words(), "whenever I start a game");
    }

    /// Sir, 2026-11-21: "when I clap twice do this and this, or when you hear knocking tell me".
    /// A sound in a rule (English, German, with "if") and in a protocol's WHEN line; "tell me" is
    /// an order of its own, and what he then says.
    #[test]
    fn a_sound_is_a_rule_and_a_protocols_when() {
        let hears = When::Hears;
        assert_eq!(parse_rule("when i clap twice turn on the lights"), Some((hears(Sound::Claps(2)), "turn on the lights".into())));
        assert_eq!(parse_rule("whenever i clap three times then pause the music"), Some((hears(Sound::Claps(3)), "pause the music".into())));
        assert_eq!(parse_rule("if i snap my fingers next song"), Some((hears(Sound::Snap), "next song".into())));
        assert_eq!(parse_rule("wenn ich zweimal klatsche mach musik an"), Some((hears(Sound::Claps(2)), "mach musik an".into())));
        assert_eq!(parse_rule("if it rains tomorrow open my calendar"), None, "an if that is no sound is no rule");
        assert_eq!(rule_command("when you hear knocking tell me"), Some(json!({"action": "add", "when": {"kind": "hears", "sound": "knock"}, "then": "tell me"})));
        assert_eq!(rule_command("wenn es klopft sag mir bescheid"), Some(json!({"action": "add", "when": {"kind": "hears", "sound": "knock"}, "then": "sag mir bescheid"})));
        assert_eq!(rule_command("when the doorbell rings pause the music"), Some(json!({"action": "add", "when": {"kind": "hears", "sound": "doorbell"}, "then": "pause the music"})));
        assert_eq!(rule_command("when i clap twice i feel happy"), None, "talk, not an order");
        for (line, sound) in [("I clap twice", Sound::Claps(2)), ("someone knocks", Sound::Knock), ("When the doorbell rings", Sound::Doorbell), ("someone else talks", Sound::SomeoneElse)] {
            assert_eq!(when_of(line), Some(hears(sound)), "{line}");
        }
        assert_eq!(when_of("I clap twice open spotify"), None, "a WHEN line is only the when");
        for sound in Sound::ALL {
            assert_eq!(When::of(&hears(sound).to_json()), Some(hears(sound)));
            assert_eq!(when_of(&hears(sound).words()), Some(hears(sound)), "{sound:?}: what the window writes is read back");
        }
        assert!(!hears(Sound::Knock).fires(&["discord".into()], &[], Some((7, 30)), &[]), "a sound fires when it is heard");
        // Set off by a sound, he says nothing of his own; set off by a time, he still says what he does.
        assert!(without_a_word(&hears(Sound::Claps(2))) && without_a_word(&hears(Sound::Snap)));
        assert!(!without_a_word(&When::At(7, 0)) && !without_a_word(&When::Starts("discord".into())));
        for order in ["tell me", "Tell me!", "let me know right away", "warn me", "sag mir bescheid", "please notify me"] {
            assert!(is_tell_me(order), "{order}");
        }
        for order in ["tell me a joke", "tell me the time", "open spotify"] {
            assert!(!is_tell_me(order), "{order}");
        }
        assert_eq!(hears(Sound::Knock).news(), "Sir, someone is knocking.");
        assert_eq!(When::Pc("max".into(), PcEvent::Online).news(), "Max's PC has come online, Sir.");
        let starts = When::Pc("i".into(), PcEvent::Online);
        assert_eq!((starts.news().as_str(), starts.line().as_str(), when_of(&starts.line())), ("The PC is up, Sir.", "The PC starts", Some(starts.clone())));
        assert!(starts.fires(&[], &[], None, &[("i".into(), PcEvent::Online)]) && !starts.fires(&[], &[], None, &[("max".into(), PcEvent::Online)]) && When::of(&starts.to_json()) == Some(starts));
        assert_eq!(When::Starts("minecraft".into()).news(), "Minecraft has just started, Sir.");
    }

    /// Sir, 2026-12-04: "when a specific person messages me … he always tells me and … reads out
    /// the message", "even when I have him in don't listen mode". A message is a rule's and a
    /// protocol's WHEN; "always" and "even when …" stay in the order and make it insist.
    #[test]
    fn a_message_is_a_rule_and_a_protocols_when() {
        let _one = crate::kit::test_lock();
        let from = |who: &str| When::Writes(who.into());
        let add = |who: &str, then: &str| Some(json!({"action": "add", "when": {"kind": "writes", "who": who}, "then": then}));
        for (said, who, then) in [
            ("whenever mom messages me read it out", "mom", "read it out"),
            ("when my mom texts me then tell me", "mom", "tell me"),
            ("wenn mama mir schreibt sag mir bescheid", "mama", "sag mir bescheid"),
            ("when i get a message from mom read it out", "mom", "read it out"),
            ("when i get a message from max mustermann read it out", "max mustermann", "read it out"),
            ("when i get a message from mom pause the music", "mom", "pause the music"),
            ("whenever someone messages me on whatsapp tell me", "", "tell me"),
            ("when i get a message tell me", "", "tell me"),
            ("always tell me when tim texts me even when you re not listening", "tim", "always tell me even when you re not listening"),
            ("read it out when mom writes me", "mom", "read it out"),
        ] {
            assert_eq!(rule_command(said), add(who, then), "{said}");
        }
        for said in ["when mom messages me i am always happy", "what did mom write me", "when is my next lesson", "tell me when the timer is over"] {
            assert_eq!(rule_command(said), None, "{said}");
        }
        for said in ["always tell me that even when you re not listening", "do that even while you are muted", "and always read it out"] {
            assert_eq!(rule_command(said), Some(json!({"action": "insist"})), "{said}");
        }
        assert_eq!(rule_command("read it out"), None, "an order alone is no rule");
        // A protocol's WHEN line, and what the windows write of it, read back.
        assert_eq!((when_of("Mom messages me"), when_of("Someone messages me"), when_of("Max Mustermann texts me")), (Some(from("mom")), Some(from("")), Some(from("max mustermann"))));
        for when in [from(""), from("mom"), from("max mustermann")] {
            assert_eq!(When::of(&when.to_json()), Some(when.clone()));
            assert_eq!(when_of(&when.words()), Some(when.clone()), "{}", when.words());
        }
        assert_eq!(from("max mustermann").words(), "whenever Max Mustermann messages me");
        assert!(!from("mom").fires(&["whatsapp".into()], &[], Some((7, 30)), &[]), "a message fires when it comes");
        // What an order is without its "always", and what he then says of a message.
        assert_eq!(bare("Always read it out, even when you're not listening"), ("read it out".to_string(), true));
        assert_eq!(bare("tell me"), ("tell me".to_string(), false));
        for order in ["read it out", "read me the message", "read out what she wrote", "tell me what he wrote", "lies sie mir vor", "always read it out"] {
            assert!(is_read_out(order) && !is_tell_me(order), "{order}");
        }
        assert!(is_tell_me("always tell me even when you re not listening") && insists("immer sag mir bescheid") && !insists("tell me") && !is_read_out("read my calendar"));
        let line = |orders: &[&str]| message_line(&orders.iter().map(|o| o.to_string()).collect::<Vec<_>>(), "Mama", None, " Dinner is ready ");
        assert_eq!(line(&["tell me"]), Some(("Mama has written to you on WhatsApp, Sir.".to_string(), false)));
        assert_eq!(line(&["tell me", "always read it out"]), Some(("Mama writes: Dinner is ready".to_string(), true)));
        assert_eq!(line(&["pause the music"]), None, "an order that says nothing");
        // Written in a group: he says where (Sir, 2026-12-10: "also … when my mom writes something in a group").
        let in_group = |group: &str, order: &str| message_line(&[order.to_string()], "Mama", Some(group), "Who brings cake?").map(|(line, _)| line);
        assert_eq!(in_group("Familie", "tell me").as_deref(), Some("Mama has written in the group Familie, Sir."));
        assert_eq!(in_group("Familie", "read it out").as_deref(), Some("Mama writes in Familie: Who brings cake?"));
        assert_eq!(in_group(crate::whatsapp_client::GROUP, "tell me").as_deref(), Some("Mama has written in a WhatsApp group, Sir."));
        // Said once more with "always", the rule takes the old one's place.
        assert!(rule(&add("mom", "read it out").unwrap()).unwrap().contains("Whenever Mom messages me, I'll read it out."));
        assert!(rule(&add("mom", "always read it out").unwrap()).unwrap().contains("I'll read it out, whatever mode I am in."));
        assert_eq!(rules().into_iter().map(|(_, when, then)| (when, then)).collect::<Vec<_>>(), [(from("mom"), "always read it out".to_string())]);
        assert!(rule(&json!({"action": "list"})).unwrap().contains("Whenever Mom messages me"));
        rule(&json!({"action": "remove", "all": true})).unwrap();
        crate::kit::close_text(RULES);
    }

    #[test]
    fn an_order_waits_for_its_moment_wherever_that_stands() {
        let _one = crate::kit::test_lock();
        for (said, when, then) in [
            ("Lock the PC when I close Discord", "whenever discord closes", "lock the pc"),
            ("Shut down the PC when Discord closes", "whenever discord closes", "shut down the pc"),
            ("Pause the music when Discord closes", "whenever discord closes", "pause the music"),
            ("Set the music to 20 percent when I start a game", "whenever I start a game", "set the music to 20 percent"),
            ("Turn on do not disturb whenever I play", "whenever I start a game", "turn on do not disturb"),
            ("Mute Discord when I start a game from now on", "whenever I start a game", "mute discord"),
            ("When I start a game, turn on do not disturb", "whenever I start a game", "turn on do not disturb"),
            ("When I play Minecraft, turn on do not disturb", "whenever I play minecraft", "turn on do not disturb"),
            ("When Discord opens, turn on night light", "whenever discord starts", "turn on night light"),
            ("Mute the music and open the mixer when Discord opens", "whenever discord starts", "mute the music and open the mixer"),
            ("Mach die Musik aus, wenn ich Discord öffne", "whenever discord starts", "mach die musik aus"),
            ("Öffne den Mixer, wenn Discord startet", "whenever discord starts", "öffne den mixer"),
            ("Wenn ich ein Spiel starte, mach die Musik leiser", "whenever I start a game", "mach die musik leiser"),
            ("The next time I play a game, turn on do not disturb", "whenever I start a game", "turn on do not disturb"),
            ("Turn on do not disturb when I play a game", "whenever I start a game", "turn on do not disturb"),
            ("When I'm playing, turn on do not disturb", "whenever I start a game", "turn on do not disturb"),
            ("When I play Red Dead Redemption, turn on do not disturb", "whenever I play red dead redemption", "turn on do not disturb"),
            ("Open Discord when Max plays Minecraft", "whenever Max plays minecraft", "open discord"),
            ("Pause the music when I play games", "whenever I start a game", "pause the music"),
            ("When I'm playing online with friends, open Discord", "whenever I start a game", "open discord"),
            ("Mach die Musik aus, wenn ich mit Freunden spiele", "whenever I start a game", "mach die musik aus"),
            ("Lower the music when I open up Discord", "whenever discord starts", "lower the music"),
            ("Close Spotify when Discord is open", "whenever discord starts", "close spotify"),
            ("Close Spotify when Discord has started", "whenever discord starts", "close spotify"),
            ("Turn on do not disturb, wenn ich Minecraft spiele", "whenever I play minecraft", "turn on do not disturb"),
            ("The next time Discord opens, turn on night light", "whenever discord starts", "turn on night light"),
            ("When I turn on the PC, open Discord and Steam", "whenever the PC starts", "open discord and steam"),
            ("When I turn the PC on, play music", "whenever the PC starts", "play music"),
            ("Open Discord when the PC starts", "whenever the PC starts", "open discord"),
            ("Open Discord every time I start my computer", "whenever the PC starts", "open discord"),
            ("When I log in, turn the volume to 30", "whenever the PC starts", "turn the volume to 30"),
            ("Wenn ich den PC starte, öffne Discord", "whenever the PC starts", "öffne discord"),
            ("Öffne Discord, wenn ich den PC anmache", "whenever the PC starts", "öffne discord"),
            ("Immer wenn ich meinen Computer starte, öffne Discord", "whenever the PC starts", "öffne discord"),
            ("Öffne Discord, wenn der PC hochfährt", "whenever the PC starts", "öffne discord"),
            ("Open Discord at startup", "whenever the PC starts", "open discord"),
            ("Play music on every boot", "whenever the PC starts", "play music"),
            ("Öffne Discord beim Hochfahren des PCs", "whenever the PC starts", "öffne discord"),
            ("Öffne das Terminal beim Hochfahren", "whenever the PC starts", "öffne das terminal"),
            ("The next time I turn on the PC, open Discord", "whenever the PC starts", "open discord"),
        ] {
            let rule = tied(said).unwrap_or_else(|| panic!("{said}"));
            let words = When::of(&rule["when"]).map(|when| when.words()).unwrap_or_default();
            assert_eq!((words.as_str(), rule["then"].as_str(), rule["once"] == true), (when, Some(then), said.starts_with("The next time")), "{said}");
            assert_eq!(crate::phrasings::route(said).map(|(tool, _)| tool).as_deref(), Some("whenever_rule"), "{said}");
            assert!(crate::system_power::power_request(said).is_none(), "{said}");
        }
        for no in [
            "Tell me when Discord closes", "What happens when I open Discord", "Remind me when I open Discord to call Max", "Create a protocol that opens Discord when I start a game",
            "Stop the music when it's over", "Close Discord when you're done", "Turn the music down when someone talks", "Do you mute the music when I open Discord?",
            "Lower the lights when I play music", "Turn on do not disturb", "When I open Discord, Steam and Spotify, that's a lot",
            "Pause the music when Discord starts a call", "Shut down the PC when I close Discord and Steam", "Shut down the PC when I close Discord at night", "Pause the music when I play guitar", "Mute Discord, wenn ich Gitarre spiele",
            "Google why my PC gets slow when I open Steam", "Take a note that the game crashes when I start a game", "Tell me to sit up straight when I slouch", "Close Steam if Discord is open",
            "Start Steam if Steam is closed", "Falls Discord geschlossen ist, öffne es", "Mute Discord if I'm playing", "Wenn Discord offen ist, schließ es", "I always lock the PC when I leave",
            "Google how to run a script at startup", "Take a note that the fan is loud at startup", "Open that widget at startup", "Keep the CPU gauge open at startup", "What starts at startup?", "When I start my computer science homework, play lofi", "My PC is slow when it starts", "Open Discord on the next start",
        ] {
            assert!(tied(no).is_none(), "{no}: {:?}", tied(no));
        }
    }

    #[test]
    fn an_order_every_so_often_is_a_rule_by_the_clock() {
        let _g = crate::kit::test_lock();
        for (said, mins, then) in [
            ("Take a screenshot every ten minutes", 10, "take a screenshot"),
            ("Every ten minutes, take a screenshot.", 10, "take a screenshot"),
            ("Every hour turn on night light", 60, "turn on night light"),
            ("Pause the music every two hours", 120, "pause the music"),
            ("Skip the song every two minutes", 2, "skip the song"),
            ("Minimize everything every hour", 60, "minimize everything"),
            ("Mach alle zehn Minuten einen Screenshot", 10, "mach einen screenshot"),
            ("Öffne alle zwei Stunden YouTube", 120, "öffne youtube"),
        ] {
            assert_eq!(tied(said), Some(json!({"action": "add", "when": {"kind": "every", "minutes": mins}, "then": then})), "{said}");
        }
        let until = tied("Take a screenshot every minute for the next ten minutes").unwrap();
        // (By the minute.)
        assert!((530..=610).contains(&(until["until"].as_i64().unwrap() - chrono::Local::now().timestamp())), "{until}");
        for said in [
            "Tell me the time every hour", "Tell me to drink water every hour", "Remind me every hour to drink", "I check my mail every ten minutes", "Google why my PC crashes every hour", "Lock the PC every hour", "Set a timer every hour",
            "Show me the weather every hour", "Play Every Hour", "Stop talking every ten minutes", "Don't forget that I take my medicine every eight hours", "Why do you take a screenshot every ten minutes?",
        ] {
            assert_eq!(tied(said).filter(|rule| rule["when"]["kind"] == "every" || rule["action"] == "remove"), None, "{said}");
        }
        let none = tied("Stop taking a screenshot every ten minutes").unwrap();
        assert_eq!(none, json!({"action": "remove", "number": 0}));
        assert_eq!(rule(&none).unwrap_err(), "I have no such rule, Sir.");
        // Which of them ends, and what is an order itself. (One of the same with another end takes its place.)
        for (mins, then) in [(60, "turn on night light"), (10, "skip the song"), (10, "take a screenshot")] {
            rule(&json!({"action": "add", "when": {"kind": "every", "minutes": mins}, "then": then})).unwrap();
        }
        for (said, number) in [("Stop taking a screenshot every ten minutes", 3), ("Stop the screenshots every ten minutes", 3), ("Don't skip the song every ten minutes", 2), ("Mach alle zehn Minuten keinen Screenshot mehr", 3)] {
            assert_eq!(tied(said), Some(json!({"action": "remove", "number": number})), "{said}");
        }
        assert_eq!(tied("Stop the music every hour"), Some(json!({"action": "add", "when": {"kind": "every", "minutes": 60}, "then": "stop the music"})));
        for said in ["Stop telling me the time every hour", "Stop telling me to drink water every hour", "Stop reminding me every hour to drink water"] {
            assert_eq!(tied(said), None, "{said}: a reminder ends");
        }
        // (A program may hold work that is not saved: none is closed by the clock.)
        assert_eq!(tied("Quit Discord every hour"), None);
        let until = chrono::Local::now().timestamp() + 600;
        assert!(!rule(&json!({"action": "add", "when": {"kind": "every", "minutes": 10}, "then": "take a screenshot", "until": until})).unwrap().contains("already"));
        assert!(rules().len() == 3 && crate::kit::list(RULE).iter().any(|(_, v, _)| v["until"] == until));
        rule(&json!({"action": "remove", "all": true})).unwrap();
        let every = When::Every(10);
        assert_eq!(when_of("Every 10 minutes"), Some(every.clone()));
        assert_eq!(When::of(&every.to_json()), Some(every.clone()));
        assert!(every.fires(&[], &[], Some((9, 20)), &[]) && !every.fires(&[], &[], Some((9, 21)), &[]) && !every.fires(&[], &[], None, &[]));
    }

    #[test]
    fn a_rule_says_when_and_what_and_fires_on_the_change() {
        let _one = crate::kit::test_lock();
        assert_eq!(parse_rule("whenever discord starts mute the music"), Some((When::Starts("discord".into()), "mute the music".into())));
        assert_eq!(parse_rule("when i open spotify set the volume to 30"), Some((When::Starts("spotify".into()), "set the volume to 30".into())));
        assert_eq!(parse_rule("every time steam closes then open the mixer"), Some((When::Closes("steam".into()), "open the mixer".into())));
        assert_eq!(parse_rule("every day at 7 30 open my calendar"), Some((When::At(7, 30), "open my calendar".into())));
        assert_eq!(parse_rule("every day at 9 pm night mode"), Some((When::At(21, 0), "night mode".into())));
        assert_eq!(parse_rule("every day at three night mode"), Some((When::At(15, 0), "night mode".into())));
        assert_eq!(parse_rule("every day at 3 am night mode"), Some((When::At(3, 0), "night mode".into())));
        for (said, when, order) in [
            ("every monday at 8 pm play music", When::On(1, 20, 0), "play music"),
            ("every weekday at 7 open discord", When::On(31, 7, 0), "open discord"),
            ("play music every friday evening at 8", When::On(16, 20, 0), "play music"),
            ("play music every tuesday and thursday at half past six", When::On(10, 6, 30), "play music"),
            ("play music at 8 pm every day", When::At(20, 0), "play music"),
            ("turn on night mode every evening at 10", When::At(22, 0), "turn on night mode"),
            ("turn on night mode every night at 11", When::At(23, 0), "turn on night mode"),
            ("open discord on weekends at 10", When::On(96, 10, 0), "open discord"),
            ("jeden montag um acht mach musik an", When::On(1, 8, 0), "mach musik an"),
            ("every morning play music at 7", When::At(7, 0), "play music"),
            ("every evening dim the lights at 8", When::At(20, 0), "dim the lights"),
            ("every night lock the pc at 11", When::At(23, 0), "lock the pc"),
            ("at 11 every night lock the pc", When::At(23, 0), "lock the pc"),
            ("fahr den pc jeden abend um 11 herunter", When::At(23, 0), "fahr den pc herunter"),
            ("mach jeden abend um 10 die musik aus", When::At(22, 0), "mach die musik aus"),
            ("spiel jeden morgen um 7 musik", When::At(7, 0), "spiel musik"),
            ("lock the pc every single night at 11", When::At(23, 0), "lock the pc"),
            ("lock the pc at weekends at 11", When::On(96, 11, 0), "lock the pc"),
            ("at weekends open discord at 10", When::On(96, 10, 0), "open discord"),
            ("every school day at 7 open my calendar", When::On(31, 7, 0), "open my calendar"),
            ("every day at 8 i want you to open discord", When::At(8, 0), "i want you to open discord"),
        ] {
            assert_eq!(parse_rule(said), Some((when.clone(), order.into())), "{said}");
            assert_eq!(When::of(&when.to_json()), Some(when), "{said}");
        }
        for said in ["Every evening at eight, turn on night light", "Turn on do not disturb every night at ten", "Jeden Abend um acht mach das Nachtlicht an", "At eight every evening, turn on night light"] {
            assert_eq!(crate::phrasings::route(said).map(|(tool, _)| tool).as_deref(), Some("whenever_rule"), "{said}");
        }
        // (What he tells of, an alarm and a reminder are no rules of the PC's.)
        for said in ["add gym to my calendar every monday at 6 pm", "i go to school every day at 8", "remind me every day at 8 to eat", "set an alarm every weekday at 7", "what happens every monday at 8", "every day wake me at 7", "every day i go to school at 8", "every night remind me to lock the pc at 11", "what do i have every monday at 8", "is discord open every day at 8", "we close discord every day at 8", "every day at 8 i open discord", "i lock the pc daily at 11", "am i free every monday at 8", "whats on my calendar every monday at 8", "every day at school i have lunch at 12"] {
            assert_eq!(parse_rule(said), None, "{said}");
        }
        assert!(When::On(96, 10, 0).words() == "on weekends at 10:00" && When::On(127, 7, 30).fires(&[], &[], Some((7, 30)), &[]) && !When::On(127, 7, 30).fires(&[], &[], Some((7, 31)), &[]));
        assert_eq!(parse_rule("when is my next lesson"), None);
        assert_eq!(rule_command("when i get home turn on the lights"), Some(json!({"action": "add", "when": {"kind": "sees", "event": "return"}, "then": "turn on the lights"})), "what he does himself is no program");
        // A reminder for a moment, once unless he says "whenever". (Coming back is the reminders' own.)
        assert_eq!(rule_command("when i get home remind me to feed the cat"), None);
        let (leave, back) = (json!({"kind": "sees", "event": {"leave": null}}), json!({"kind": "sees", "event": "return"}));
        for (said, when, then, once) in [
            ("when i leave the room remind me to take my keys", leave.clone(), "remind me to take my keys", true),
            ("remind me to take my keys when i leave the room", leave.clone(), "remind me to take my keys", true),
            ("remind me when i leave the room to take my keys", leave.clone(), "remind me to take my keys", true),
            ("remind me to take my keys whenever i leave the room", leave.clone(), "remind me to take my keys", false),
            ("jedes wenn ich den raum verlasse erinnere mich an die schlüssel", leave, "erinnere mich an die schlüssel", false),
            ("the next time i come back play music", back.clone(), "play music", true),
            ("remind me the next time i open steam to update my games", json!({"kind": "starts", "app": "steam"}), "remind me to update my games", true),
            ("next time i start discord open the mixer", json!({"kind": "starts", "app": "discord"}), "open the mixer", true),
            ("open the mixer the next time discord opens", json!({"kind": "starts", "app": "discord"}), "open the mixer", true),
            ("das nächste wenn discord startet öffne den mixer", json!({"kind": "starts", "app": "discord"}), "öffne den mixer", true),
            ("wenn ich das nächste discord öffne öffne den mixer", json!({"kind": "starts", "app": "discord"}), "öffne den mixer", true),
            ("every time i come back remind me to wash my hands", back, "remind me to wash my hands", false),
            ("remind me to eat when i open steam", json!({"kind": "starts", "app": "steam"}), "remind me to eat", true),
            ("if discord opens remind me to eat", json!({"kind": "starts", "app": "discord"}), "remind me to eat", true),
            ("remind me to do my homework when discord closes", json!({"kind": "closes", "app": "discord"}), "remind me to do my homework", true),
            ("when max messages me remind me to call back", json!({"kind": "writes", "who": "max"}), "remind me to call back", true),
        ] {
            let found = rule_command(said).unwrap_or_default();
            assert_eq!((&found["when"], found["then"].as_str(), found["once"] == true), (&when, Some(then), once), "{said}");
        }
        for said in [
            "remind me to buy milk when the store opens", "remind me to leave when the movie ends", "if spotify is running remind me to pause it", "every day at six remind me to stretch",
            "if a film starts at 20 15 and runs 142 minutes when does it end", "if the film starts at eight and lasts two hours when is it over",
        ] {
            assert_eq!(rule_command(said), None, "{said}");
        }
        // What he says then.
        assert_eq!(reminded("remind me to take my keys").as_deref(), Some("You asked me to remind you: take your keys, Sir."));
        assert_eq!(reminded("Remind me to turn the music down again.").as_deref(), Some("You asked me to remind you: turn the music down again, Sir."));
        assert_eq!(reminded("erinnere mich an die Wäsche").as_deref(), Some("You asked me to remind you: die Wäsche, Sir."));
        assert_eq!((reminded("remind me to call Max at six"), reminded("remind me at six to call Max"), reminded("open Discord")), (None, None, None));
        assert_eq!(parse_rule("whenever i feel like it"), None);
        // Only an order he knows makes a rule.
        assert_eq!(rule_command("whenever discord starts open the mixer"), Some(json!({"action": "add", "when": {"kind": "starts", "app": "discord"}, "then": "open the mixer"})));
        assert_eq!(rule_command("whenever discord closes i feel a little lonely"), None);
        assert_eq!(rule_command("list my rules"), Some(json!({"action": "list"})));
        assert_eq!(rule_command("delete rule 2"), Some(json!({"action": "remove", "number": 2})));
        assert_eq!(rule_command("delete the rule about discord"), Some(json!({"action": "remove", "about": "discord"})));
        assert_eq!(rule_command("delete that rule"), Some(json!({"action": "remove", "about": ""})));
        // (Its question is answered by place, too: "the first one", "two", "the last".)
        for (said, which) in [("delete rule the first one", json!({"action": "remove", "number": 1})), ("delete rule two", json!({"action": "remove", "number": 2})), ("delete the third rule", json!({"action": "remove", "number": 3})), ("delete rule the last one", json!({"action": "remove", "last": true}))] {
            assert_eq!(rule_command(said), Some(which), "{said}");
        }
        // Kept, fired by what starts and closes and by the clock, and removed.
        rule(&json!({"action": "add", "when": {"kind": "starts", "app": "discord"}, "then": "open the mixer"})).unwrap();
        rule(&json!({"action": "add", "when": {"kind": "closes", "app": "spotify"}, "then": "night mode"})).unwrap();
        rule(&json!({"action": "add", "when": {"kind": "at", "hour": 7, "minute": 30}, "then": "open my calendar"})).unwrap();
        assert!(rule(&json!({"action": "add", "when": {"kind": "starts", "app": "discord"}, "then": "open the mixer"})).unwrap().contains("already"));
        assert_eq!(fired(&["discord".into()], &[], None, &[]), [(When::Starts("discord".into()), "open the mixer".to_string())]);
        assert_eq!(fired(&["notepad".into()], &["spotify".into()], None, &[]).len(), 1);
        assert_eq!(fired(&[], &[], Some((7, 30)), &[]), [(When::At(7, 30), "open my calendar".to_string())]);
        assert!(fired(&[], &[], Some((7, 31)), &[]).is_empty() && fired(&["discordptb".into()], &[], None, &[]).len() == 1);
        assert!(is_app("minecraft", "minecraft") && is_app("Discord", "discord") && !is_app("discord", "disk"));
        assert!(rule(&json!({"action": "list"})).unwrap().contains("1.  Whenever discord starts"));
        // ("Delete that rule" with several of them: which one, before whether.)
        let risk = |args: Value| crate::ask_first::risk_line("whenever_rule", &args);
        assert!(rules_to_go(&json!({"about": ""})).is_none() && risk(json!({"action": "remove", "about": ""})).is_none());
        assert!(risk(json!({"action": "remove", "number": 1})).is_none(), "\"undo that\" brings it back");
        assert!(risk(json!({"action": "remove", "all": true})).unwrap().starts_with("That deletes 3 rules") && risk(json!({"action": "remove", "number": 9})).is_none());
        // (One that is back stands at the end of the list.)
        let all = || {
            let mut all = rules();
            all.sort_by(|a, b| a.0.cmp(&b.0));
            all
        };
        let stood = all();
        assert!(rule(&json!({"action": "remove", "number": 1})).unwrap().contains("The rule 'open the mixer whenever discord starts' is gone"));
        assert!(rules().len() == 2 && rule(&json!({"action": "back"})).is_ok() && all() == stood);
        assert!(rule(&json!({"action": "back"})).is_ok() && all() == stood, "only once");
        assert!(rule(&json!({"action": "remove", "number": 1})).is_ok());
        assert!(rule(&json!({"action": "remove", "about": "calendar"})).is_ok());
        assert_eq!(rules().len(), 1);
        assert!(rule(&json!({"action": "remove", "number": 9})).is_err());
        assert!(rule(&json!({"action": "remove", "all": true})).unwrap().contains("1 rule"));
        crate::kit::close_text(RULES);
    }
}
