//! "Write a letter to my future self: … Open it in a year": kept as a reminder of that day, told as what it is.

use crate::pattern::{re, Regex};
use chrono::{Datelike, Local, Months, NaiveDate, TimeZone};
use serde_json::{json, Value};
use std::sync::LazyLock;

/// The day a letter is opened: "in a year", "in 6 months", "on the 3rd of March 2029", "next year"; None where it is no day to come.
fn day(said: &str, today: NaiveDate) -> Option<NaiveDate> {
    static SPAN: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^in (?P<n>an?|one|two|three|four|five|six|ten|\d{1,2}|einem|einer|zwei|drei|fünf|zehn) (?P<of>day|week|month|year|tag|woche|monat|jahr)\w*$"));
    let day = if let Some(c) = SPAN.captures(said) {
        let n = match c["n"].to_lowercase().as_str() {
            "two" | "zwei" => 2,
            "three" | "drei" => 3,
            "four" => 4,
            "five" | "fünf" => 5,
            "six" => 6,
            "ten" | "zehn" => 10,
            other => other.parse().unwrap_or(1),
        };
        match c["of"].to_lowercase().as_str() {
            "day" | "tag" => today + chrono::Days::new(n),
            "week" | "woche" => today + chrono::Days::new(7 * n),
            "month" | "monat" => today.checked_add_months(Months::new(n as u32))?,
            _ => today.checked_add_months(Months::new(12 * n as u32))?,
        }
    } else if re(r"(?i)^(?:next year|nächstes jahr)$").is_match(said) {
        today.checked_add_months(Months::new(12))?
    } else {
        let (month, day, year) = crate::kit_notes::day_month(said)?;
        let of = |year| NaiveDate::from_ymd_opt(year, month, day);
        year.map_or_else(|| of(today.year()).filter(|d| *d > today).or_else(|| of(today.year() + 1)), of)?
    };
    (day > today).then_some(day)
}

/// An order to keep such a letter (`original`: as he said it): the reminder that opens it.
pub fn command(original: &str) -> Option<Value> {
    static LETTER: LazyLock<Regex> = LazyLock::new(|| {
        re(r"(?is)^\W*(?:(?:jai|jay|please|can you|could you|bitte)\W+)*(?:(?:write|leave|send|keep|record|make|take|schreibe?|schick)\s+(?:me\s+|mir\s+)?)?(?:an?\s+|eine?n?\s+)?(?:message|letter|note|nachricht|brief|notiz)\s+(?:to|for|an)\s+(?:my\s+future\s+self|future\s+me|mein\s+zukünftiges\s+ich|mich\s+in\s+der\s+zukunft)\s*(?:that|dass|[:,.\-–])?\s*(?P<text>.+?)\s*$")
    });
    static OPENS: LazyLock<Regex> = LazyLock::new(|| {
        re(r"(?is)[\s,.;!–-]+(?:and\s+|und\s+)?(?:open|read|deliver|show|give|tell|öffne|lies|zeig)\w*\s+(?:it|this|that|es|ihn|sie|mir)?\s*(?:to\s+me\s+|mir\s+|vor\s+)?(?P<when>(?:in|on|next|am|nächstes)\s+[\p{L}\d .]+?)\s*[.!]*$")
    });
    static IN_YEARS: LazyLock<Regex> = LazyLock::new(|| re(r"(?is)^\W*(?:(?:jai|jay|please)\W+)*tell\s+me\s+(?P<when>in\s+(?:an?|one|two|three|four|five|ten|\d{1,2})\s+(?:years?|months?))\s+that\s+(?P<text>.+?)\s*$"));
    let today = Local::now().date_naive();
    let (text, when) = if let Some(c) = IN_YEARS.captures(original) {
        (c["text"].to_string(), Some(c["when"].to_string()))
    } else {
        let text = LETTER.captures(original)?["text"].to_string();
        match OPENS.captures(&text).map(|c| (c.get(0).map_or(0, |m| m.start()), c["when"].to_string())) {
            Some((at, when)) => (text[..at].to_string(), Some(when)),
            None => (text, None),
        }
    };
    let text = text.trim().trim_matches(['"', '“', '”', '„']).trim().to_string();
    let opened = when.as_deref().map_or_else(|| today.checked_add_months(Months::new(12)), |when| day(when.trim().trim_start_matches("on ").trim_start_matches("am ").trim_start_matches("the "), today))?;
    if text.split_whitespace().count() < 2 {
        return None;
    }
    let due = Local.from_local_datetime(&opened.and_hms_opt(10, 0, 0)?).earliest()?;
    Some(json!({ "action": "set", "due_ms": due.timestamp_millis(), "text": format!("your letter to yourself of {}: {}", today.format("%-d %B %Y"), text.trim_end_matches(['.', '!'])) }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_letter_is_opened_on_its_day() {
        let today = NaiveDate::from_ymd_opt(2027, 1, 31).unwrap();
        let of = |y, m, d| NaiveDate::from_ymd_opt(y, m, d);
        for (said, wanted) in [("in a year", of(2028, 1, 31)), ("in 1 month", of(2027, 2, 28)), ("in two weeks", of(2027, 2, 14)), ("next year", of(2028, 1, 31)), ("3 march 2029", of(2029, 3, 3)), ("5 january", of(2028, 1, 5)), ("3 march 2020", None), ("soon", None)] {
            assert_eq!(day(said, today), wanted, "{said}");
        }
    }

    #[test]
    fn it_is_kept_as_a_reminder() {
        for (said, ends) in [
            ("Write a message to my future self: I hope you passed your exams, open it in a year", "I hope you passed your exams"),
            ("Jay, leave a letter for future me that the robot was the best idea. Open it in 6 months.", "the robot was the best idea"),
            ("Schreib eine Nachricht an mein zukünftiges Ich: Hab Spaß am Leben", "Hab Spaß am Leben"),
            ("Tell me in one year that I started this project today", "I started this project today"),
        ] {
            let args = command(said).unwrap_or_else(|| panic!("{said}"));
            assert!(args["text"].as_str().unwrap().starts_with("your letter to yourself of ") && args["text"].as_str().unwrap().ends_with(ends), "{said}: {args}");
            assert!(args["due_ms"].as_i64().unwrap() > Local::now().timestamp_millis() + 86_400_000 * 27, "{said}");
        }
        for other in ["write a message to Max", "tell me in ten minutes that the pizza is ready", "write a letter to my future boss", "a letter to my future self"] {
            assert_eq!(command(other), None, "{other}");
        }
    }
}
