//! Work backwards from one deadline for several parallel tasks. Show the plan before
//! making reminders, and only make them for the plan that was just seen.
use crate::day_plan::{self, Item, Kind};
use crate::kit::say;
use chrono::{Duration, Local, NaiveDateTime, NaiveTime, TimeZone};
use crate::pattern::Regex;
use serde_json::{json, Value};
use std::sync::{LazyLock, Mutex};
use std::time::Instant;

pub const TOOL: &str = "finish_together";
static PENDING: Mutex<Option<(Instant, Vec<Item>)>> = Mutex::new(None);

pub fn definition() -> Value {
    json!({"type":"function","function":{"name":TOOL,
    "description":"Plan several tasks backwards from one finish time. Only accept on a separate request to set start reminders.",
    "parameters":{"type":"object","required":["action"],"properties":{
        "action":{"type":"string","enum":["plan","accept"]},"finish":{"type":"string","description":"24 hour HH:MM"},
        "tasks":{"type":"string","description":"Rice 20 minutes, vegetables 10 minutes"}
    }}}})
}

pub fn command(s: &str, original: &str) -> Option<Value> {
    if matches!(s, "set those start reminders" | "remind me when to start each one" | "set the start reminders" | "erinnere mich an die startzeiten") {
        return Some(json!({"action":"accept"}));
    }
    if !["ready", "finish", "fertig", "essen um"].iter().any(|w| s.contains(w)) {
        return None;
    }
    static WHEN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"^(?:(?:hey )?(?:jai|jay)[, ]+)?(?:please |bitte )?(?:(?:i want |i need |have )?(?:dinner|lunch|everything|it all) (?:to be )?ready (?:by|at)|(?:finish|ready|have it) (?:everything |all )?together (?:by|at)|alles (?:zusammen )?fertig (?:bis|um)|essen um) (\d{1,2})(?:[:.](\d\d))?\s*(am|pm|uhr)?[,.:; ]+(.+)$"
    ).unwrap()
    });
    let lower = original.trim().trim_end_matches(['.', '?', '!']).to_lowercase();
    let c = WHEN.captures(&lower)?;
    let mut hour = c[1].parse::<u32>().ok()?;
    let minute = c.get(2).map_or("0", |v| v.as_str()).parse::<u32>().ok()?;
    let half = c.get(3).map(|v| v.as_str());
    if matches!(half, Some("am" | "pm")) {
        if !(1..=12).contains(&hour) {
            return None;
        }
        hour = hour % 12 + if half == Some("pm") { 12 } else { 0 };
    }
    Some(json!({"action":"plan","finish":format!("{hour:02}:{minute:02}"),"tasks":c[4]}))
}

fn plan(finish: &str, tasks: &str, now: NaiveDateTime) -> Result<Vec<Item>, String> {
    let time = NaiveTime::parse_from_str(finish, "%H:%M").map_err(|_| "Give me a finish time like 19:00, Sir.")?;
    let mut end = now.date().and_time(time);
    if end <= now {
        end += Duration::days(1);
    }
    let text = tasks.replace([',', ';'], " ");
    let tokens = text.split_whitespace().collect::<Vec<_>>();
    let mut words = tokens.as_slice();
    let mut items = Vec::new();
    let explain = "Give each task a duration, Sir.";
    while !words.is_empty() {
        let (duration, range) = crate::listening_lock::span_in(words).ok_or(explain)?;
        if duration.as_secs() % 60 != 0 || duration.as_secs() >= 86400 || items.len() >= 12 {
            return Err("Use up to twelve tasks of one minute to less than a day each, Sir.".into());
        }
        let mut name = &words[..range.start];
        if matches!(name.first(), Some(&("and" | "und"))) {
            name = &name[1..];
        }
        if matches!(name.last(), Some(&("takes" | "needs" | "for" | "braucht" | "dauert"))) {
            name = &name[..name.len() - 1];
        }
        if name.is_empty() || name.len() > 10 || name.last().is_some_and(|s| s.ends_with(|c: char| c.is_ascii_digit())) {
            return Err(explain.into());
        }
        let label = name.join(" ");
        let start = end - Duration::seconds(duration.as_secs() as i64);
        if Local.from_local_datetime(&start).single().zip(Local.from_local_datetime(&end).single()).is_none_or(|(a, b)| b - a != end - start) {
            return Err("This plan crosses a clock change, Sir. Choose a different finish time.".into());
        }
        items.push(Item { start, end, label, kind: Kind::Block });
        words = &words[range.end..];
    }
    if items.len() < 2 {
        return Err(explain.into());
    }
    items.sort_by_key(|i| i.start);
    Ok(items)
}

pub fn run(store: &crate::reminders::ReminderStore, args: &Value) -> Result<String, String> {
    let now = Local::now().naive_local();
    let mut pending = PENDING.lock().unwrap_or_else(|e| e.into_inner());
    if args["action"] == "accept" {
        if crate::live_self_tester::dry() || crate::platform::hands_off() && !cfg!(test) {
            return Err("Reminders stay off in a rehearsal.".into());
        }
        let (_, items) = pending.take().filter(|(at, _)| at.elapsed().as_secs() < 600).ok_or("I have no finish time plan from the last ten minutes, Sir.")?;
        let n = day_plan::accept(&items, store, now);
        let past = items.len() - n;
        let mut line = format!("I set {n} start reminder{}.", if n == 1 { "" } else { "s" });
        if past > 0 {
            line.push_str(&format!(" {past} start times have already passed."));
        }
        return Ok(say(&line, &line));
    }
    *pending = None;
    let items = plan(args["finish"].as_str().unwrap_or(""), args["tasks"].as_str().unwrap_or(""), now)?;
    let first = &items[0];
    let deadline = first.end.format("%a %H:%M");
    let line = if first.start < now {
        format!("You're {} minutes short for {deadline}. The first task is {}.", ((now - first.start).num_seconds() + 59) / 60, first.label)
    } else {
        format!("Start {} at {} to finish together at {deadline}.", first.label, first.start.format("%a %H:%M"))
    };
    let text = format!("{line}\n\n{}", day_plan::lines(&items));
    let ask = if items.iter().any(|i| i.start > now) { " Shall I set those start reminders?" } else { "" };
    if !crate::platform::hands_off() {
        crate::kit::show_text(TOOL, "FINISH TOGETHER", &text, [510.0, 330.0]);
    }
    *pending = Some((Instant::now(), items));
    Ok(say(text, format!("{line}{ask}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    #[test]
    fn backwards_from_a_deadline_handles_midnight_and_spoken_durations() {
        let now = NaiveDate::from_ymd_opt(2026, 1, 5).unwrap().and_hms_opt(22, 0, 0).unwrap();
        let items = plan("00:15", "rice takes twenty minutes and soup takes an hour and a half, beans 5 minutes", now).unwrap();
        assert_eq!(items[0].start, now + Duration::minutes(45));
        assert_eq!(items[1].start, now + Duration::minutes(115));
        assert_eq!(items[2].start, now + Duration::minutes(130));
        let store = crate::reminders::ReminderStore::in_memory();
        assert_eq!(day_plan::accept(&items, &store, now + Duration::hours(1)), 2);
        for bad in ["rice 20 minutes", "rice 2 minutes and something else", "rice 5 minutes and beans 0 minutes", "rice 5 minutes and beans 35 seconds"] {
            assert!(plan("19:00", bad, now).is_err(), "{bad}");
        }
        assert!(plan("25:10", "A 5 min, B 20 min", now).is_err());
        for (said, end) in [
            ("I want dinner ready at 7 pm, rice 20 minutes and soup 30 minutes.", "19:00"),
            ("Alles fertig um 12:45, Reis 15 Minuten und Suppe 30 Minuten", "12:45"),
        ] {
            let args = command(&crate::intents::normalize_phrase(said), said).unwrap();
            assert_eq!(args["finish"], end);
            assert_eq!(plan(end, args["tasks"].as_str().unwrap(), now).unwrap().len(), 2);
        }
    }
}
