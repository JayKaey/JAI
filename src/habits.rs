//! Habits and streaks: "log that I worked out", "I drank water", "did I work out today", "show my
//! streaks", "how long is my reading streak". One line per habit and day in the kit's store
//! (`jai_memory.db`); a streak is the run of days up to today (or up to yesterday while today
//! is still open). Once a day, at the time a habit is usually logged, a gentle nudge if today's
//! is missing (`start`; quiet in a game, a call, away mode and in a scripted session).

use crate::kit::say;
use chrono::{Duration as Days, Local, NaiveDate, NaiveDateTime, Timelike};
use crate::pattern::{re, Regex};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::sync::LazyLock;

pub const TOOL: &str = "habits";
const KIND: &str = "habit_log";
const NUDGED: &str = "habit_nudge";
const CARD: &str = "habits";
/// A habit needs this many logs before there is a "usual time" to nudge at.
const USUAL_FROM: usize = 3;
/// A nudge comes within this many minutes after the usual time, not at midnight.
const NUDGE_WINDOW: u32 = 180;

/// Habit name, then the phrases (cleaned: no "a", "my", "some" …) that mean it.
const ALIASES: &[(&str, &[&str])] = &[
    ("workout", &["worked out", "work out", "working out", "workout", "exercised", "exercise", "trained", "gym", "went gym", "went to gym", "trainiert", "trainieren", "training", "sport gemacht", "sport"]),
    ("water", &["drank water", "drink water", "drinking water", "water", "hydrated", "wasser getrunken", "wasser trinken", "wasser"]),
    ("reading", &["read", "reading", "read book", "read my book", "gelesen", "lesen", "buch gelesen"]),
    ("meditation", &["meditated", "meditate", "meditation", "meditiert", "meditieren"]),
    ("stretching", &["stretched", "stretching", "stretch", "gedehnt"]),
    ("vitamins", &["took vitamins", "take vitamins", "vitamins", "vitamine genommen", "vitamine"]),
    ("walk", &["went walk", "went for walk", "walked", "walk", "spaziert", "spaziergang gemacht", "spaziergang"]),
    ("running", &["ran", "went running", "went for run", "went for jog", "run", "running", "jogged", "gelaufen", "joggen", "gejoggt"]),
];

/// The words of a habit phrase that carry it ("drank a glass of water" is "drank water").
fn core(phrase: &str) -> String {
    const FILLER: &[&str] = &["i", "ich", "habe", "hab", "my", "the", "a", "an", "some", "enough", "glass", "glasses", "of", "just", "already", "today", "heute", "schon", "mein", "meine", "meinen", "did", "had", "have", "that", "dass", "eine", "ein", "einen", "wieder", "gerade"];
    phrase.split_whitespace().filter(|w| !FILLER.contains(w)).collect::<Vec<_>>().join(" ")
}

/// The habit a phrase names. `loose`: any other short phrase is a habit of its own ("log that I
/// practised guitar"); otherwise only the known ones count, so chat is not taken for a log.
fn canon(phrase: &str, loose: bool) -> Option<String> {
    let c = core(phrase.trim());
    if let Some((name, _)) = ALIASES.iter().find(|(name, words)| *name == c || words.contains(&c.as_str())) {
        return Some(name.to_string());
    }
    (loose && !c.is_empty() && c.split_whitespace().count() <= 4).then_some(c)
}

// -------------------------------------------------------------------------- orders ----

static LOG: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:please\s+)?(?:log|note|track|mark|record|write down|count)(?:\s+(?:that|down))?\s+(?:i|ich)\s+(?P<h>.+?)|(?:i|ich)\s+(?P<k>[a-zäöü ]+?)|(?:trag|trage)\s+(?:ein\s+)?(?:dass\s+)?ich\s+(?P<g>.+?)(?:\s+habe)?)$"));
static CHECK: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:did i|have i|had i)\s+(?P<h>.+?)(?:\s+(?:today|yet|already))?$|^(?:habe ich|hab ich)\s+(?:heute\s+)?(?P<g>.+?)(?:\s+heute)?$"));
static ALL: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:show|list|read|what are|whats|what s)(?:\s+me)?\s+(?:all\s+)?(?:my\s+)?(?:habit\s+)?(?:streaks|habits)|(?:zeig|zeige)(?:\s+mir)?\s+meine\s+(?:streaks|serien|gewohnheiten)|meine\s+(?:streaks|serien))$"));
static ONE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:how\s+long\s+is|what\s+is|whats|what\s+s|how\s+(?:big|long)\s+is)\s+my\s+(?P<h>.+?)\s+streak$|^wie\s+lang(?:e)?\s+ist\s+meine\s+(?P<g>.+?)[\s-]*(?:streak|serie)$"));

/// A habit order: the tool's arguments.
pub fn command(s: &str) -> Option<Value> {
    let s = s.trim();
    if ALL.is_match(s) {
        return Some(json!({"action": "streaks"}));
    }
    if let Some(c) = ONE.captures(s) {
        return Some(json!({"action": "streak", "habit": canon(c.name("h").or(c.name("g"))?.as_str(), true)?}));
    }
    if let Some(c) = CHECK.captures(s) {
        return Some(json!({"action": "check", "habit": canon(c.name("h").or(c.name("g"))?.as_str(), false)?}));
    }
    let c = LOG.captures(s)?;
    // ("I read …" bare is only a log when it is a habit he keeps: "I drank water", not "I think …".)
    // ("Note that I have to pay Tom" is a note.)
    let noted = ["note", "write"].iter().any(|w| s.trim_start_matches("please ").starts_with(w));
    let habit = match (c.name("h").or(c.name("g")), c.name("k")) {
        (Some(h), _) => canon(h.as_str(), !noted)?,
        (_, Some(k)) => canon(k.as_str(), false)?,
        _ => return None,
    };
    Some(json!({"action": "log", "habit": habit}))
}

// ------------------------------------------------------------------------ the store ----

fn key(habit: &str, day: NaiveDate) -> String {
    format!("{habit}|{day}")
}

/// Every (habit, day, minute of the day) logged.
fn all_logs() -> Vec<(String, NaiveDate, u32)> {
    crate::kit::list(KIND)
        .into_iter()
        .filter_map(|(k, v, _)| {
            let (habit, day) = k.split_once('|')?;
            Some((habit.to_string(), day.parse().ok()?, v["min"].as_u64().unwrap_or(0) as u32))
        })
        .collect()
}

fn days_of(logs: &[(String, NaiveDate, u32)], habit: &str) -> BTreeSet<NaiveDate> {
    logs.iter().filter(|(h, _, _)| h == habit).map(|(_, d, _)| *d).collect()
}

/// (the run up to today, or up to yesterday while today is open; the longest run ever).
pub fn streaks(days: &BTreeSet<NaiveDate>, today: NaiveDate) -> (u32, u32) {
    let mut current = 0;
    let mut day = if days.contains(&today) { today } else { today - Days::days(1) };
    while days.contains(&day) {
        current += 1;
        day -= Days::days(1);
    }
    let (mut best, mut run, mut last) = (0, 0, None::<NaiveDate>);
    for d in days {
        run = if last.is_some_and(|l| *d - l == Days::days(1)) { run + 1 } else { 1 };
        best = best.max(run);
        last = Some(*d);
    }
    (current, best)
}

/// Every habit of the last two months: (its name, its run of days up to now, whether it is done today), what is open first.
pub fn running(today: NaiveDate) -> Vec<(String, u32, bool)> {
    let logs = all_logs();
    let names: BTreeSet<&String> = logs.iter().filter(|(_, day, _)| *day + Days::days(60) > today).map(|(name, ..)| name).collect();
    let mut all: Vec<(String, u32, bool)> = names.into_iter().map(|name| { let days = days_of(&logs, name); (name.clone(), streaks(&days, today).0, days.contains(&today)) }).collect();
    all.sort_by_key(|(_, streak, done)| (*done, std::cmp::Reverse(*streak)));
    all
}

/// The minute of the day a habit is usually logged at (None: too few logs).
fn usual_minute(logs: &[(String, NaiveDate, u32)], habit: &str) -> Option<u32> {
    let mins: Vec<u32> = logs.iter().filter(|(h, _, _)| h == habit).map(|(_, _, m)| *m).collect();
    (mins.len() >= USUAL_FROM).then(|| mins.iter().sum::<u32>() / mins.len() as u32)
}

fn days_word(n: u32) -> String {
    if n == 1 { "1 day".into() } else { format!("{n} days") }
}

/// The habit a word means: its canonical name, or the one kept habit that contains the word.
fn find(word: &str, logs: &[(String, NaiveDate, u32)]) -> String {
    let name = canon(word, true).unwrap_or_else(|| word.trim().to_string());
    if logs.iter().any(|(h, _, _)| *h == name) {
        return name;
    }
    logs.iter().map(|(h, _, _)| h).find(|h| h.contains(&name)).cloned().unwrap_or(name)
}

pub fn run(args: &Value) -> Result<String, String> {
    let now = Local::now();
    let today = now.date_naive();
    let logs = all_logs();
    let habit = args["habit"].as_str().map(|h| find(h, &logs)).unwrap_or_default();
    match args["action"].as_str().unwrap_or("streaks") {
        "log" => {
            if habit.is_empty() {
                return Err("Which habit, Sir?".into());
            }
            let mut days = days_of(&logs, &habit);
            if !days.insert(today) {
                let n = streaks(&days, today).0;
                return Ok(say(format!("{habit}: already logged today, streak {}.", days_word(n)), format!("That is already logged for today, Sir. Your {habit} streak stands at {}.", days_word(n))));
            }
            crate::kit::put(KIND, &key(&habit, today), &json!({"min": now.hour() * 60 + now.minute()}))?;
            let (n, best) = streaks(&days, today);
            let extra = if n > 1 && n >= best { " That is your best yet." } else { "" };
            Ok(say(format!("{habit}: logged. Streak {}.", days_word(n)), format!("Logged, Sir. That is {} of {habit} in a row.{extra}", days_word(n))))
        }
        "check" => {
            let done = days_of(&logs, &habit).contains(&today);
            Ok(say(format!("{habit}: {}", if done { "done today" } else { "not yet today" }), if done { format!("Yes, Sir, your {habit} is logged for today.") } else { "No, Sir, not yet today. Shall I log it?".to_string() }))
        }
        "streak" => {
            let days = days_of(&logs, &habit);
            if days.is_empty() {
                return Ok(say(format!("{habit}: nothing logged yet"), format!("You have no {habit} logged yet, Sir.")));
            }
            let (n, best) = streaks(&days, today);
            Ok(say(format!("{habit}: streak {} (best {})", days_word(n), days_word(best)), format!("Your {habit} streak is {}, Sir. Your best is {}.", days_word(n), days_word(best))))
        }
        _ => {
            let names: BTreeSet<&String> = logs.iter().map(|(h, _, _)| h).collect();
            if names.is_empty() {
                return Ok(say("No habits logged yet.", "No habits are logged yet, Sir."));
            }
            let mut rows: Vec<(String, u32, u32, bool)> = names.into_iter().map(|h| {
                let days = days_of(&logs, h);
                let (n, best) = streaks(&days, today);
                (h.clone(), n, best, days.contains(&today))
            }).collect();
            rows.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            let text = rows.iter().map(|(h, n, best, done)| format!("{:<12} {:>3} {:<4}   BEST {:>3}   {}", h.to_uppercase(), n, if *n == 1 { "DAY" } else { "DAYS" }, best, if *done { "TODAY" } else { "-" })).collect::<Vec<_>>().join("\n");
            crate::kit::show_text(CARD, "HABITS // STREAKS", &text, [440.0, 90.0 + 24.0 * rows.len() as f32]);
            let spoken = rows.iter().take(4).map(|(h, n, _, _)| format!("{h}, {}", days_word(*n))).collect::<Vec<_>>().join("; ");
            Ok(say(text, format!("Your streaks, Sir: {spoken}.")))
        }
    }
}

// --------------------------------------------------------------------------- nudges ----

/// The nudges due at `now`: a habit with a usual time that has come (within the window), not
/// logged today and not yet nudged today. Marks each as nudged.
pub fn nudges(now: NaiveDateTime) -> Vec<String> {
    let (today, minute) = (now.date(), now.hour() * 60 + now.minute());
    let logs = all_logs();
    let habits: BTreeSet<&String> = logs.iter().map(|(h, _, _)| h).collect();
    let mut lines = Vec::new();
    for habit in habits {
        let Some(usual) = usual_minute(&logs, habit) else { continue };
        let days = days_of(&logs, habit);
        if days.contains(&today) || minute < usual || minute > usual + NUDGE_WINDOW || crate::kit::get(NUDGED, &key(habit, today)).is_some() {
            continue;
        }
        if crate::kit::put(NUDGED, &key(habit, today), &json!({})).is_err() {
            continue;
        }
        let n = streaks(&days, today).0;
        let streak = if n >= 2 { format!(" Your {} streak is waiting.", days_word(n)) } else { String::new() };
        lines.push(format!("Sir, no {habit} logged yet today; you usually do it around {:02}:{:02}.{streak}", usual / 60, usual % 60));
    }
    lines
}

/// Looks once a minute; speaks through the announcements, so the modality gate applies too.
pub fn start(tools: crate::tools::ToolContext, stop: tokio_util::sync::CancellationToken) {
    if cfg!(test) || crate::platform::in_test_session() {
        return;
    }
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(std::time::Duration::from_secs(60));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                _ = stop.cancelled() => return,
                _ = tick.tick() => {}
            }
            let quiet = !tools.config.read(|c| c.proactive_alerts)
                || crate::live_self_tester::running()
                || crate::away_mode::is_away()
                || crate::discord_bot::in_call()
                || crate::vram_guard::game_now().is_some();
            if !quiet {
                for line in nudges(Local::now().naive_local()) {
                    crate::announcements::say(line);
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 3, d).unwrap()
    }

    fn set(days: &[u32]) -> BTreeSet<NaiveDate> {
        days.iter().map(|d| day(*d)).collect()
    }

    #[test]
    fn a_note_about_him_is_no_habit() {
        for said in ["note that i have to pay tom", "note that i owe tom 5 euros", "write down that i need new shoes"] {
            assert_eq!(command(said), None, "{said}");
        }
        assert_eq!(command("log that i fed the fish"), Some(json!({"action": "log", "habit": "fed fish"})));
    }

    #[test]
    fn a_streak_runs_to_today_or_to_yesterday_and_breaks_on_a_gap() {
        assert_eq!(streaks(&set(&[]), day(10)), (0, 0));
        assert_eq!(streaks(&set(&[8, 9, 10]), day(10)), (3, 3));
        assert_eq!(streaks(&set(&[7, 8, 9]), day(10)), (3, 3), "today is still open");
        assert_eq!(streaks(&set(&[6, 7, 8]), day(10)), (0, 3), "yesterday missed: broken");
        assert_eq!(streaks(&set(&[1, 2, 3, 4, 5, 9, 10]), day(10)), (2, 5));
        let across: BTreeSet<NaiveDate> = [(2, 27), (2, 28), (3, 1)].iter().map(|(m, d)| NaiveDate::from_ymd_opt(2026, *m, *d).unwrap()).collect();
        assert_eq!(streaks(&across, day(1)), (3, 3), "across a month end");
    }

    fn said(s: &str) -> Option<(String, String)> {
        command(s).map(|a| (a["action"].as_str().unwrap().to_string(), a["habit"].as_str().unwrap_or("").to_string()))
    }

    #[test]
    fn habit_orders_in_english_and_german() {
        let pair = |a: &str, b: &str| Some((a.to_string(), b.to_string()));
        assert_eq!(said("log that i worked out"), pair("log", "workout"));
        assert_eq!(said("i drank water"), pair("log", "water"));
        assert_eq!(said("i drank a glass of water"), pair("log", "water"));
        assert_eq!(said("log that i practiced guitar"), pair("log", "practiced guitar"));
        assert_eq!(said("did i work out today"), pair("check", "workout"));
        assert_eq!(said("have i read today"), pair("check", "reading"));
        assert_eq!(said("how long is my reading streak"), pair("streak", "reading"));
        assert_eq!(said("show my streaks"), pair("streaks", ""));
        assert_eq!(said("ich habe trainiert"), pair("log", "workout"));
        assert_eq!(said("habe ich heute meditiert"), pair("check", "meditation"));
        assert_eq!(said("zeig mir meine streaks"), pair("streaks", ""));
        for no in ["i think so", "i am tired", "did i miss a call", "did i leave the oven on", "what is my name", "i read somewhere that it rains", "show my notes"] {
            assert!(command(no).is_none(), "{no}");
        }
    }

    #[test]
    fn logging_checks_and_streaks_through_the_tool() {
        let _kit = crate::kit::test_lock();
        let today = Local::now().date_naive();
        for back in 1..=3 {
            crate::kit::put(KIND, &key("workout", today - Days::days(back)), &json!({"min": 18 * 60 + 30})).unwrap();
        }
        let out = run(&json!({"action": "check", "habit": "work out"})).unwrap();
        assert!(out.contains("not yet"), "{out}");
        let out = run(&json!({"action": "log", "habit": "workout"})).unwrap();
        assert!(out.contains("4 days"), "{out}");
        assert!(run(&json!({"action": "log", "habit": "workout"})).unwrap().contains("already"));
        assert!(run(&json!({"action": "streak", "habit": "workout"})).unwrap().contains("4 days"));
        assert!(run(&json!({"action": "check", "habit": "workout"})).unwrap().contains("done today"));
        assert!(run(&json!({"action": "streaks"})).unwrap().contains("WORKOUT"));
        assert!(run(&json!({"action": "streak", "habit": "juggling"})).unwrap().contains("no juggling logged yet"), "an empty streak is an answer, not a fault");
    }

    #[test]
    fn the_nudge_comes_once_at_the_usual_time_and_only_if_missing() {
        let _kit = crate::kit::test_lock();
        let today = Local::now().date_naive();
        for back in 1..=3 {
            crate::kit::put(KIND, &key("workout", today - Days::days(back)), &json!({"min": 18 * 60})).unwrap();
        }
        let at = |h, m| today.and_hms_opt(h, m, 0).unwrap();
        assert!(nudges(at(17, 59)).is_empty(), "before the usual time");
        let lines = nudges(at(18, 5));
        assert_eq!(lines.len(), 1);
        assert!(lines[0].contains("18:00") && lines[0].contains("3 days"), "{}", lines[0]);
        assert!(nudges(at(18, 10)).is_empty(), "only once a day");
        crate::kit::remove(NUDGED, &key("workout", today));
        assert!(nudges(at(23, 30)).is_empty(), "not at midnight hours after");
        crate::kit::put(KIND, &key("workout", today), &json!({"min": 1100})).unwrap();
        assert!(nudges(at(18, 30)).is_empty(), "already logged today");
    }

    #[test]
    fn two_logs_are_no_usual_time() {
        let _kit = crate::kit::test_lock();
        let today = Local::now().date_naive();
        crate::kit::put(KIND, &key("water", today - Days::days(1)), &json!({"min": 600})).unwrap();
        assert!(nudges(today.and_hms_opt(10, 30, 0).unwrap()).is_empty());
    }
}
