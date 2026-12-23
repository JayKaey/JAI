//! What he saw happen, as lines without a picture: Sir left and came back, someone else came in,
//! what Sir held up. Kept for a month in the kit's store; asked by word ("how long was I away?").
use crate::{kit, kit_notes::capitalised, reminders::spoken_duration};
use chrono::{DateTime, Local, TimeZone};
use serde_json::json;

const KIND: &str = "room_log";
const KEPT: i64 = 30 * 86_400;

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub at: DateTime<Local>,
    /// "left", "back", "visitor" or "shown".
    pub what: String,
    /// Who came in, what was held up.
    pub about: String,
}

impl Entry {
    /// As the window lists it.
    pub fn line(&self) -> String {
        match self.what.as_str() {
            "left" => "You left the room.".into(),
            "back" => "You came back.".into(),
            "visitor" => format!("{} came in.", if self.about.is_empty() { "Someone else".into() } else { capitalised(&self.about) }),
            _ => format!("You showed me {}.", self.about),
        }
    }
}

pub fn note(what: &str, about: &str) {
    if kit::put(KIND, &kit::stamp(), &json!({ "what": what, "about": about })).is_err() {
        tracing::warn!("[camera] What he saw could not be written down");
    }
    for (key, ..) in kit::list(KIND) {
        if key.parse::<i64>().is_ok_and(|ms| ms / 1000 > Local::now().timestamp() - KEPT) {
            break;
        }
        kit::remove(KIND, &key);
    }
}

pub fn clear() {
    kit::clear(KIND);
}

/// Oldest first.
pub fn entries() -> Vec<Entry> {
    let word = |value: &serde_json::Value, key: &str| value[key].as_str().unwrap_or("").to_string();
    kit::list(KIND).into_iter().filter_map(|(key, value, _)| Some(Entry { at: Local.timestamp_millis_opt(key.parse().ok()?).single()?, what: word(&value, "what"), about: word(&value, "about") })).collect()
}

/// "at 14:32", "yesterday at 14:32", "on Monday at 14:32".
fn when(at: DateTime<Local>, now: DateTime<Local>) -> String {
    let day = match (now.date_naive() - at.date_naive()).num_days() {
        0 => String::new(),
        1 => "yesterday ".to_string(),
        2..=6 => format!("on {} ", at.format("%A")),
        _ => format!("on {} ", at.format("%-d %B")),
    };
    format!("{day}at {}", at.format("%H:%M"))
}

/// The times he was out: left, and back again where that was seen.
fn absences(log: &[Entry]) -> Vec<(DateTime<Local>, Option<DateTime<Local>>)> {
    let mut out: Vec<(DateTime<Local>, Option<DateTime<Local>>)> = Vec::new();
    for entry in log {
        match entry.what.as_str() {
            "left" => out.push((entry.at, None)),
            "back" => {
                if let Some((_, back @ None)) = out.last_mut() {
                    *back = Some(entry.at);
                }
            }
            _ => {}
        }
    }
    out
}

/// The answer to one of the questions about it (`room_camera::command` names them).
pub fn answer(question: &str, log: &[Entry], now: DateTime<Local>) -> String {
    let absences = absences(log);
    let line = |at: DateTime<Local>| when(at, now);
    match question {
        "left" | "away" => match absences.last() {
            None => "I haven't seen you leave.".into(),
            Some((left, None)) => format!("You left {}. I didn't see when you came back.", line(*left)),
            Some((left, Some(back))) if question == "away" => format!("You were away for {}. You left {} and came back {}.", spoken_duration((*back - *left).num_seconds()), line(*left), line(*back)),
            Some((left, Some(back))) => format!("You left {} and came back {}.", line(*left), line(*back)),
        },
        "visitors" => {
            // Those since he last went out, else those of today.
            let last = absences.last();
            let visits: Vec<&Entry> = log.iter().filter(|e| e.what == "visitor").collect();
            let while_out: Vec<&&Entry> = visits.iter().filter(|e| last.is_some_and(|(left, back)| (*left..=back.unwrap_or(now)).contains(&e.at))).collect();
            // (Where he did not see Sir come back, he may have been in again.)
            let then = if last.is_some_and(|(_, back)| back.is_some()) { "while you were out" } else { "after you left" };
            let today: Vec<&&Entry> = visits.iter().filter(|e| e.at.date_naive() == now.date_naive()).collect();
            let who = |e: &Entry| if e.about.is_empty() { "someone".to_string() } else { capitalised(&e.about) };
            match (while_out.last(), today.last()) {
                (Some(e), _) => format!("Yes. I saw {} {}, {then}.", who(e), line(e.at)),
                (_, Some(e)) => format!("I saw {} here {}.", if e.about.is_empty() { "someone else".to_string() } else { who(e) }, line(e.at)),
                _ => "I saw nobody else today.".into(),
            }
        }
        "shown" => match log.iter().rev().find(|e| e.what == "shown") {
            None => "You haven't shown me anything yet.".into(),
            Some(e) => format!("{} you showed me {}.", capitalised(&line(e.at)), e.about),
        },
        // What he saw today.
        _ => {
            let today: Vec<(i64, bool)> = absences.iter().filter(|(left, _)| left.date_naive() == now.date_naive()).map(|(left, back)| ((back.unwrap_or(*left) - *left).num_seconds(), back.is_some())).collect();
            let mut lines = Vec::new();
            if !today.is_empty() {
                let times = if today.len() == 1 { "once".to_string() } else { format!("{} times", today.len()) };
                let away = today.iter().map(|(secs, _)| secs).sum::<i64>();
                lines.push(if away > 0 { format!("You left the room {times} and were away for {} in all.", spoken_duration(away)) } else { format!("You left the room {times}.") });
            }
            let visits = log.iter().filter(|e| e.what == "visitor" && e.at.date_naive() == now.date_naive()).count();
            if visits > 0 {
                lines.push(format!("Someone else came in {}.", if visits == 1 { "once".to_string() } else { format!("{visits} times") }));
            }
            let shown: Vec<&str> = log.iter().filter(|e| e.what == "shown" && e.at.date_naive() == now.date_naive()).map(|e| e.about.as_str()).collect();
            if !shown.is_empty() {
                lines.push(format!("You showed me {}.", shown.join(", ")));
            }
            if lines.is_empty() { "Nothing worth telling so far today.".into() } else { lines.join(" ") }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(day: u32, hour: u32, minute: u32) -> DateTime<Local> {
        Local.with_ymd_and_hms(2026, 12, day, hour, minute, 0).unwrap()
    }

    fn entry(at: DateTime<Local>, what: &str, about: &str) -> Entry {
        Entry { at, what: what.into(), about: about.into() }
    }

    #[test]
    fn what_he_saw_is_told_by_the_clock() {
        let now = at(23, 18, 0);
        assert_eq!(answer("left", &[], now), "I haven't seen you leave.");
        assert_eq!(answer("away", &[], now), "I haven't seen you leave.");
        assert_eq!(answer("visitors", &[], now), "I saw nobody else today.");
        assert_eq!(answer("today", &[], now), "Nothing worth telling so far today.");
        let mut log = vec![entry(at(22, 21, 0), "left", ""), entry(at(23, 14, 32), "left", ""), entry(at(23, 14, 40), "visitor", ""), entry(at(23, 14, 50), "back", ""), entry(at(23, 15, 2), "shown", "a blue mug")];
        assert_eq!(answer("left", &log, now), "You left at 14:32 and came back at 14:50.");
        assert_eq!(answer("away", &log, now), "You were away for 18 minutes. You left at 14:32 and came back at 14:50.");
        assert_eq!(answer("away", &log, at(24, 9, 0)), "You were away for 18 minutes. You left yesterday at 14:32 and came back yesterday at 14:50.");
        assert_eq!(answer("visitors", &log, now), "Yes. I saw someone at 14:40, while you were out.");
        assert_eq!(answer("shown", &log, now), "At 15:02 you showed me a blue mug.");
        assert_eq!(answer("today", &log, now), "You left the room once and were away for 18 minutes in all. Someone else came in once. You showed me a blue mug.");
        // He went out again, and J.A.I. was closed meanwhile: no return was seen.
        log.push(entry(at(23, 17, 5), "left", ""));
        for question in ["left", "away"] {
            assert_eq!(answer(question, &log, now), "You left at 17:05. I didn't see when you came back.");
        }
        let visited = [log.clone(), vec![entry(at(23, 17, 20), "visitor", "")]].concat();
        assert_eq!(answer("visitors", &visited, now), "Yes. I saw someone at 17:20, after you left.");
        // (A visit by day while he was in.)
        log.push(entry(at(23, 17, 5), "back", ""));
        log.push(entry(at(23, 17, 30), "visitor", "max"));
        assert_eq!(answer("visitors", &log, now), "I saw Max here at 17:30.");
        assert_eq!(when(at(22, 9, 5), now), "yesterday at 09:05");
        assert_eq!(when(at(20, 9, 5), now), "on Sunday at 09:05");
        assert_eq!(when(at(2, 9, 5), now), "on 2 December at 09:05");
    }

    #[test]
    fn what_he_saw_is_kept_for_a_month_and_forgotten_on_order() {
        let _one = kit::test_lock();
        let old = (Local::now().timestamp() - KEPT - 60) * 1000;
        kit::put(KIND, &old.to_string(), &json!({ "what": "left", "about": "" })).unwrap();
        note("shown", "a pen");
        let log = entries();
        assert_eq!(log.len(), 1, "{log:?}");
        assert_eq!((log[0].what.as_str(), log[0].about.as_str()), ("shown", "a pen"));
        clear();
        assert!(entries().is_empty());
    }
}
