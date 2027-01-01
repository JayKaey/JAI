//! The voice journal (Sir chose it on 2026-12-04): "let's do my journal" in the evening, and he
//! asks three questions about the day; the answers are kept by date in the kit's store, on this
//! PC only. Later: "what did I do last Tuesday?", "how was my week?".
//!
//! While the questions run, what Sir says is his answer (`heard`, called from
//! `App::process_utterance` like the pronunciation coach), not an order: "skip" passes one,
//! "that's all" ends it early, and three quiet minutes end it with what was said.

use crate::kit::say;
use chrono::{Datelike, NaiveDate};
use crate::pattern::{re, Regex};
use serde_json::{json, Value};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

pub const TOOL: &str = "journal";
const KIND: &str = "journal";
const CARD: &str = "journal";
const QUESTIONS: [[&str; 3]; 2] = [
    ["How was your day, Sir?", "What went well today?", "Anything on your mind for tomorrow?"],
    ["Wie war Ihr Tag, Sir?", "Was lief heute gut?", "Was beschäftigt Sie für morgen?"],
];
/// Quiet this long, and the questions end with what was said.
const QUIET: Duration = Duration::from_secs(180);

static START: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:lets|let s|let us)\s+(?:do|write|fill in)|(?:start|open|begin|do)|time\s+for)\s+(?:my|the)\s+(?:journal|diary)(?:\s+(?:now|entry))?$|^(?:journal|diary)\s+time$"));
static STARTE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:lass\s+uns\s+)?(?:mein(?:en)?\s+|das\s+)?tagebuch\s+(?:schreiben|machen|führen|anfangen)$|^tagebuch\s*zeit$"));
static DAY: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:what\s+did\s+i\s+(?:do|write|say)|what\s+happened|how\s+was\s+my\s+day|what\s+is\s+in\s+my\s+journal|read\s+(?:me\s+)?my\s+journal)\s+(?:in\s+my\s+journal\s+)?(?:on\s+|from\s+|for\s+)?(?P<day>(?:last\s+|the\s+)?[a-z0-9 .]+?)$|^was\s+(?:habe|hab)\s+ich\s+(?:am\s+|letzten\s+|vergangenen\s+)?(?P<tag>[a-zäöü0-9 .]+?)\s+(?:gemacht|geschrieben)$")
});
static WEEK: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:how\s+was\s+my\s+week|what\s+did\s+i\s+do\s+this\s+week|(?:read|show)\s+(?:me\s+)?my\s+(?:journal|diary)(?:\s+(?:for|of)\s+(?:this|the)\s+week)?|wie\s+war\s+meine\s+woche|(?:zeig|lies)\s+(?:mir\s+)?mein\s+tagebuch)$"));
static STOP: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:stop|end|close|finish)\s+(?:my\s+|the\s+)?(?:journal|diary)$|^(?:thats\s+all|that s all|thats it|that s it|enough|done|im\s+done|stop|nothing\s+else|das\s+wars|das\s+war\s+s|fertig|genug|ende)$"));
static SKIP: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:skip(?:\s+it|\s+that)?|next(?:\s+question)?|pass|weiter|nächste\s+frage|überspringen)$"));

/// A journal order: the tool's arguments.
pub fn command(s: &str) -> Option<Value> {
    let s = s.trim().trim_end_matches(['?', '.', '!']).trim();
    if START.is_match(s) || STARTE.is_match(s) {
        return Some(json!({"action": "start", "german": STARTE.is_match(s)}));
    }
    if WEEK.is_match(s) {
        return Some(json!({"action": "week"}));
    }
    if STOP.is_match(s) && s.contains("journal") {
        return Some(json!({"action": "stop"}));
    }
    // ("What did I do today?" stays the evening recap's.)
    let c = DAY.captures(s)?;
    let said = c.name("day").or_else(|| c.name("tag"))?.as_str();
    let today = chrono::Local::now().date_naive();
    let day = past_day(said, today).filter(|d| *d != today)?;
    Some(json!({"action": "day", "date": day.format("%Y-%m-%d").to_string()}))
}

/// A day gone by as Sir names it: "Tuesday", "last Tuesday", "yesterday", "3 days ago", "the
/// 1st of December", "Dienstag", "vor 3 Tagen".
fn past_day(said: &str, today: NaiveDate) -> Option<NaiveDate> {
    let s = said.split_whitespace().filter(|w| !matches!(*w, "last" | "letzten" | "letzte" | "vergangenen" | "the" | "on" | "am")).collect::<Vec<_>>().join(" ");
    match s.as_str() {
        "yesterday" | "gestern" => return today.pred_opt(),
        "day before yesterday" | "vorgestern" => return today.checked_sub_days(chrono::Days::new(2)),
        "today" | "heute" => return Some(today),
        _ => {}
    }
    const DAYS: [[&str; 2]; 7] = [["monday", "montag"], ["tuesday", "dienstag"], ["wednesday", "mittwoch"], ["thursday", "donnerstag"], ["friday", "freitag"], ["saturday", "samstag"], ["sunday", "sonntag"]];
    if let Some(n) = DAYS.iter().position(|names| names.contains(&s.as_str())) {
        // (Today's own weekday is the one a week ago: today itself he calls "today".)
        let back = (today.weekday().num_days_from_monday() + 6 - n as u32) % 7 + 1;
        return today.checked_sub_days(chrono::Days::new(back.into()));
    }
    static AGO: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(\d+)\s+days?\s+ago|vor\s+(\d+)\s+tagen)$"));
    if let Some(c) = AGO.captures(&s) {
        let n: u64 = c.get(1).or_else(|| c.get(2))?.as_str().parse().ok()?;
        return today.checked_sub_days(chrono::Days::new(n));
    }
    // (A date without a year that lies ahead is last year's.)
    let (day, _) = crate::calc::parse_date(&s, today, None)?;
    Some(if day > today { day.with_year(day.year() - 1)? } else { day })
}

// ---------------------------------------------------------------------- the questions ----

#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct Session {
    at: usize,
    german: bool,
    answers: Vec<(String, String)>,
    #[serde(with = "crate::goes_on::clock")]
    since: Instant,
    /// The evening it is about: what is left unfinished is only put away the next time he speaks.
    day: NaiveDate,
}

pub(crate) static SESSION: Mutex<Option<Session>> = Mutex::new(None);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn question(s: &Session) -> &'static str {
    QUESTIONS[usize::from(s.german)][s.at]
}

/// The card while the questions run: each question with Sir's answer.
fn show_card(s: &Session) {
    let mut text: Vec<String> = s.answers.iter().map(|(q, a)| format!("{}\n{a}", q.to_uppercase())).collect();
    if let Some(q) = QUESTIONS[usize::from(s.german)].get(s.at) {
        text.push(q.to_uppercase());
    }
    crate::kit::show_text(CARD, "JOURNAL", &text.join("\n\n"), [420.0, 120.0 + 46.0 * s.at as f32]);
}

/// The answers kept under their day (after any kept earlier the same day); his last line.
fn finish(s: Session) -> String {
    crate::kit::close_text(CARD);
    if s.answers.is_empty() {
        return if s.german { "Nichts aufgeschrieben, Sir." } else { "Nothing kept, Sir." }.to_string();
    }
    let date = s.day.format("%Y-%m-%d").to_string();
    let mut answers: Vec<Value> = crate::kit::get(KIND, &date).and_then(|v| v["answers"].as_array().cloned()).unwrap_or_default();
    answers.extend(s.answers.iter().map(|(q, a)| json!({"q": q, "a": a})));
    if let Err(why) = crate::kit::put(KIND, &date, &json!({"answers": answers})) {
        tracing::warn!("[JOURNAL] Not kept: {why}");
        return format!("I couldn't keep it, Sir: {why}");
    }
    if s.german { "Danke, Sir. Es steht in Ihrem Tagebuch." } else { "Thank you, Sir. It's in your journal." }.to_string()
}

/// Whether a question of the journal waits for his answer.
pub fn running() -> bool {
    lock(&SESSION).as_ref().is_some_and(|s| s.since.elapsed() <= QUIET)
}

/// A sentence Sir said while the questions run: his answer, "skip" or "that's all". The line
/// he says next (the next question, or his thanks); None when no questions run (or they ran
/// out in the quiet), and the sentence goes on as an order.
pub fn heard(text: &str) -> Option<String> {
    let mut guard = lock(&SESSION);
    let s = guard.as_mut()?;
    let said = crate::ear::words(text).join(" ");
    let said = said.trim_start_matches("jai ").trim_start_matches("jay ").trim();
    if s.since.elapsed() > QUIET {
        let quiet = guard.take()?;
        drop(guard);
        tracing::info!("[JOURNAL] The questions ran out in the quiet: {}", finish(quiet));
        return None;
    }
    if said.is_empty() {
        return None;
    }
    if !STOP.is_match(said) {
        if !SKIP.is_match(said) {
            let q = question(s).to_string();
            s.answers.push((q, text.trim().to_string()));
        }
        s.at += 1;
        s.since = Instant::now();
        if s.at < QUESTIONS[0].len() {
            show_card(s);
            return Some(question(s).to_string());
        }
    }
    let done = guard.take()?;
    drop(guard);
    Some(finish(done))
}

// ------------------------------------------------------------------------ looking back ----

/// The answers kept for a day: (question, answer).
fn kept(day: NaiveDate) -> Vec<(String, String)> {
    crate::kit::get(KIND, &day.format("%Y-%m-%d").to_string())
        .and_then(|v| v["answers"].as_array().cloned())
        .unwrap_or_default()
        .iter()
        .map(|a| (a["q"].as_str().unwrap_or("").to_string(), a["a"].as_str().unwrap_or("").to_string()))
        .collect()
}

/// How he names a day: "yesterday", "Tuesday", "Tuesday, 25 November".
fn day_name(day: NaiveDate, today: NaiveDate) -> String {
    match (today - day).num_days() {
        1 => "yesterday".to_string(),
        2..=6 => day.format("%A").to_string(),
        _ => day.format("%A, %-d %B").to_string(),
    }
}

/// An answer's first sentence (what a look back says of it).
fn first_sentence(answer: &str) -> &str {
    let end = answer.find(['.', '!', '?']).map_or(answer.len(), |i| i + 1);
    answer[..end].trim()
}

pub fn run(args: &Value) -> Result<String, String> {
    let today = chrono::Local::now().date_naive();
    match args["action"].as_str().unwrap_or("") {
        "start" => {
            let left = lock(&SESSION).take_if(|s| s.since.elapsed() > QUIET);
            if let Some(left) = left {
                finish(left);
            }
            let mut guard = lock(&SESSION);
            let s = guard.get_or_insert_with(|| Session { at: 0, german: args["german"].as_bool().unwrap_or(false), answers: Vec::new(), since: Instant::now(), day: today });
            s.since = Instant::now();
            show_card(s);
            let q = question(s);
            Ok(say(q, q))
        }
        "stop" => match lock(&SESSION).take() {
            Some(s) => {
                let line = finish(s);
                Ok(say(&line, &line))
            }
            None => Err("No journal questions are running, Sir.".to_string()),
        },
        "day" => {
            let day = args["date"].as_str().and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()).ok_or("Which day, Sir?")?;
            let name = day_name(day, today);
            let answers = kept(day);
            if answers.is_empty() {
                return Ok(say(format!("Your journal has nothing for {name}."), format!("Your journal has nothing for {name}, Sir.")));
            }
            let text = answers.iter().map(|(q, a)| format!("{}\n{a}", q.to_uppercase())).collect::<Vec<_>>().join("\n\n");
            crate::kit::show_text(CARD, &format!("JOURNAL // {}", day.format("%-d %b").to_string().to_uppercase()), &text, [420.0, 90.0 + 46.0 * answers.len() as f32]);
            let spoken = answers.iter().map(|(_, a)| a.trim().trim_end_matches('.')).collect::<Vec<_>>().join(". ");
            let mut shown = name.clone();
            shown[..1].make_ascii_uppercase();
            Ok(say(format!("{shown}: {spoken}."), format!("On {name} you said: {spoken}.")))
        }
        _ => {
            let days: Vec<(NaiveDate, Vec<(String, String)>)> = (0..7).rev().filter_map(|back| today.checked_sub_days(chrono::Days::new(back))).map(|d| (d, kept(d))).filter(|(_, a)| !a.is_empty()).collect();
            if days.is_empty() {
                return Ok(say("Your journal has nothing from this week yet.", "Your journal has nothing from this week yet, Sir."));
            }
            let text = days.iter().map(|(d, a)| format!("{}\n{}", d.format("%A").to_string().to_uppercase(), a.iter().map(|(_, a)| a.as_str()).collect::<Vec<_>>().join(" "))).collect::<Vec<_>>().join("\n\n");
            crate::kit::show_text(CARD, "JOURNAL // THIS WEEK", &text, [460.0, 90.0 + 52.0 * days.len() as f32]);
            let spoken = days.iter().map(|(d, a)| format!("{}: {}", if *d == today { "Today".to_string() } else { d.format("%A").to_string() }, first_sentence(&a[0].1).trim_end_matches('.'))).collect::<Vec<_>>().join(". ");
            Ok(say(format!("Your week: {spoken}."), format!("Your week, Sir. {spoken}.")))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sir chose it on 2026-12-04: "let's do my journal", three questions, kept by date; "what
    /// did I do last Tuesday?" and "how was my week?" read it back.
    #[test]
    fn the_journal_asks_keeps_and_reads_back() {
        let _kit = crate::kit::test_lock();
        for start in ["lets do my journal", "let s do my journal", "start my journal", "journal time", "lass uns tagebuch schreiben"] {
            assert_eq!(command(start).map(|a| a["action"].clone()), Some(json!("start")), "{start}");
        }
        assert_eq!(command("lass uns tagebuch schreiben").map(|a| a["german"].clone()), Some(json!(true)));
        assert_eq!(command("how was my week"), Some(json!({"action": "week"})));
        assert_eq!(command("what did i do today"), None, "today is the evening recap's");
        for not in ["what did i do wrong", "what did i say", "read my emails", "do my homework"] {
            assert_eq!(command(not), None, "{not}");
        }
        assert!(heard("I went for a walk.").is_none(), "nothing is taken while no questions run");

        run(&json!({"action": "start"})).unwrap();
        assert!(lock(&SESSION).is_some(), "the questions run");
        assert_eq!(heard("Long, but good. The exam went fine.").as_deref(), Some("What went well today?"));
        assert_eq!(heard("skip").as_deref(), Some("Anything on your mind for tomorrow?"));
        assert_eq!(heard("Jay, the dentist at nine.").as_deref(), Some("Thank you, Sir. It's in your journal."));
        assert!(lock(&SESSION).is_none(), "and ended");
        // Left unfinished in the evening and put away the next day: it belongs to that evening.
        let evening = NaiveDate::from_ymd_opt(2026, 11, 3).unwrap();
        finish(Session { at: 1, german: false, answers: vec![("What went well?".into(), "The test.".into())], since: Instant::now(), day: evening });
        assert_eq!(kept(evening), vec![("What went well?".to_string(), "The test.".to_string())]);
        let today = chrono::Local::now().date_naive();
        assert_eq!(kept(today).iter().map(|(_, a)| a.as_str()).collect::<Vec<_>>(), ["Long, but good. The exam went fine.", "Jay, the dentist at nine."]);
        // A second round the same day adds to it; "that's all" ends it early.
        run(&json!({"action": "start", "german": true})).unwrap();
        assert_eq!(heard("Ganz gut.").as_deref(), Some("Was lief heute gut?"));
        assert_eq!(heard("das wars").as_deref(), Some("Danke, Sir. Es steht in Ihrem Tagebuch."));
        assert_eq!(kept(today).len(), 3);

        let week = run(&json!({"action": "week"})).unwrap();
        assert!(week.contains("Today: Long, but good"), "{week}");
        let yesterday = (today - chrono::Duration::days(1)).format("%Y-%m-%d").to_string();
        assert!(run(&json!({"action": "day", "date": yesterday})).unwrap().contains("nothing for yesterday"));
    }

    /// The journal's and the desktop notes' sentences reach them without the model; the
    /// evening recap, the notebook and WhatsApp keep theirs.
    #[test]
    fn journal_and_note_orders_take_their_road() {
        let _dock = crate::hud_dock::test_lock();
        let road = |said: &str| crate::phrasings::route(&crate::wake::canon(said)).map(|(tool, _)| tool.to_string());
        for (id, tool) in [("journal", TOOL), ("desktop_notes", crate::desktop_notes::TOOL)] {
            let feature = crate::changes::EXPLANATIONS.iter().find(|e| e.id == id).expect("explained");
            for said in feature.say.iter().copied().chain(if id == "journal" { ["Jay, what did I write in my journal last Monday?", "Jay, was habe ich gestern gemacht?"] } else { ["Jay, stick a note on my desktop: buy milk.", "Jay, the milk note is done."] }) {
                assert_eq!(road(said).as_deref(), Some(tool), "{said}");
            }
        }
        for (said, not) in [("Jay, what did I do today?", TOOL), ("Jay, make a note: buy milk.", crate::desktop_notes::TOOL), ("Jay, write mom that I'm late.", crate::desktop_notes::TOOL), ("Jay, show my notes.", crate::desktop_notes::TOOL)] {
            assert_ne!(road(said).as_deref(), Some(not), "{said}");
        }
    }

    #[test]
    fn a_day_gone_by_is_found_by_its_name() {
        // A Thursday.
        let today = NaiveDate::from_ymd_opt(2026, 12, 3).unwrap();
        let day = |s: &str| past_day(s, today).map(|d| d.format("%Y-%m-%d").to_string());
        assert_eq!(day("tuesday").as_deref(), Some("2026-12-01"));
        assert_eq!(day("last tuesday").as_deref(), Some("2026-12-01"));
        assert_eq!(day("friday").as_deref(), Some("2026-11-27"));
        assert_eq!(day("thursday").as_deref(), Some("2026-11-26"), "today's own name: a week ago");
        assert_eq!(day("last thursday").as_deref(), Some("2026-11-26"));
        assert_eq!(day("yesterday").as_deref(), Some("2026-12-02"));
        assert_eq!(day("3 days ago").as_deref(), Some("2026-11-30"));
        assert_eq!(day("dienstag").as_deref(), Some("2026-12-01"));
        assert_eq!(day("vor 2 tagen").as_deref(), Some("2026-12-01"));
        assert_eq!(day("the 24th of december").as_deref(), Some("2025-12-24"), "a date ahead is last year's");
        assert_eq!(day("the weather"), None);
        assert_eq!(command("what did i do last tuesday").map(|a| a["action"].clone()), Some(json!("day")));
        assert_eq!(command("was habe ich am dienstag gemacht").map(|a| a["action"].clone()), Some(json!("day")));
    }
}
