//! "What happened on this day?", "who was born today?", "what happened on the 20th of July?": out of Wikipedia's own list
//! for that day, three of it aloud and the rest on a card.

use crate::kit::say;
use crate::pattern::{re, Regex};
use chrono::{Datelike, Local, NaiveDate};
use serde_json::{json, Value};
use std::sync::LazyLock;

pub const TOOL: &str = "this_day";
const CARD: &str = "this_day";

/// An order about a day in history (`s`: the fast path's phrase).
pub fn command(s: &str) -> Option<Value> {
    const DAY: &str = r"(?:this (?:very )?day|(?:todays|today s) date|today|(?:the )?(?P<d>\d{1,2})(?:st|nd|rd|th)?(?: of)? (?P<m>[a-z]+)|(?P<m2>[a-z]+) (?:the )?(?P<d2>\d{1,2})(?:st|nd|rd|th)?)";
    static EVENTS: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(r"^(?:(?:tell me |do you know )?what (?:(?:important |interesting |famous |historic(?:al)? )?(?:things? )?)?(?:happened|took place|went on) (?:on )?{DAY}(?: (?:in history|in the past|years ago|throughout history))|(?:tell me |do you know )?what (?:(?:important |interesting |famous )?(?:things? )?)?happened on {DAY2}(?: in history)?|(?:today|this day) in history|was (?:ist|geschah|passierte) (?:heute|an diesem tag)(?: in der geschichte| vor (?:vielen )?jahren| früher)(?: passiert| geschehen)?|was (?:geschah|passierte) an diesem tag)$", DAY2 = DAY.replace("?P<d>", "?P<e>").replace("?P<m>", "?P<n>").replace("?P<m2>", "?P<n2>").replace("?P<d2>", "?P<e2>").replace("|today|", "|")))
    });
    static BORN: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:tell me )?(?:who|which (?:famous )?(?:people|persons?)|what famous people) (?:was|were|is|are) born (?:today|on this day)|(?:famous )?(?:birthdays|births) (?:today|on this day)|wer (?:wurde|ist|hat) (?:heute|an diesem tag) (?:geboren|geburtstag))$"));
    if BORN.is_match(s) {
        return Some(json!({ "what": "births" }));
    }
    let c = EVENTS.captures(s)?;
    let group = |names: [&str; 2]| names.iter().find_map(|n| c.name(n)).map(|m| m.as_str());
    let (day, month) = (group(["d", "d2"]).or(group(["e", "e2"])), group(["m", "m2"]).or(group(["n", "n2"])));
    match (day, month) {
        (Some(day), Some(month)) => {
            let (m, d, _) = crate::kit_notes::day_month(&format!("{day} {month}"))?;
            Some(json!({ "what": "selected", "day": d, "month": m }))
        }
        _ => Some(json!({ "what": "selected" })),
    }
}

/// (Year, what it was), the newest first, as Wikipedia lists them.
fn read(list: &Value, what: &str) -> Vec<(i64, String)> {
    (list[what].as_array().into_iter().flatten()).filter_map(|e| Some((e["year"].as_i64()?, e["text"].as_str()?.split_whitespace().collect::<Vec<_>>().join(" ")))).filter(|(_, text)| text.len() > 8).collect()
}

/// Three to tell: from different times, and none of the many that are about deaths.
fn three(all: &[(i64, String)]) -> Vec<&(i64, String)> {
    const GRIM: &[&str] = &["kill", "death", "dead", "died", "massacre", "murder", "bomb", "crash", "execut", "assassinat", "genocide", "shoot", "attack"];
    let light: Vec<&(i64, String)> = all.iter().filter(|(_, text)| !GRIM.iter().any(|w| text.to_lowercase().contains(w)) && text.chars().count() < 190).collect();
    let of = if light.len() >= 3 { light } else { all.iter().collect() };
    match of.len() {
        0..=3 => of,
        n => vec![of[0], of[n / 2], of[n - 1]],
    }
}

fn in_year(year: i64) -> String {
    if year < 0 { format!("{} BC", -year) } else { year.to_string() }
}

pub async fn run(args: &Value) -> Result<String, String> {
    let today = Local::now().date_naive();
    let (day, month) = (args["day"].as_u64().unwrap_or(today.day().into()) as u32, args["month"].as_u64().unwrap_or(today.month().into()) as u32);
    let what = if args["what"] == "births" { "births" } else { "selected" };
    // (A leap year, so that the 29th of February is a day.)
    let date = NaiveDate::from_ymd_opt(2024, month, day).ok_or("There is no such day, Sir.")?;
    if crate::platform::hands_off() {
        return Ok(say("A test asks nobody.", "A test asks nobody, Sir."));
    }
    let url = format!("https://en.wikipedia.org/api/rest_v1/feed/onthisday/{what}/{month:02}/{day:02}");
    let list: Value = crate::websearch::HTTP.get(url).timeout(std::time::Duration::from_secs(12)).send().await.and_then(|r| r.error_for_status()).map_err(|_| "I can't reach the list of that day just now, Sir.")?.json().await.map_err(|_| "I can't read the list of that day, Sir.")?;
    let all = read(&list, what);
    if all.is_empty() {
        return Err("I find nothing for that day, Sir.".into());
    }
    let shown = all.iter().take(40).map(|(year, text)| format!("{}  {text}", in_year(*year))).collect::<Vec<_>>().join("\n");
    crate::kit::show_text(CARD, &format!("{} // {}", if what == "births" { "BORN" } else { "THIS DAY" }, date.format("%-d %B")).to_uppercase(), &format!("{shown}\n\nFrom Wikipedia."), [560.0, 420.0]);
    let told: Vec<String> = three(&all).iter().map(|(year, text)| if what == "births" { format!("{}, in {}", text.split(',').next().unwrap_or(text), in_year(*year)) } else { format!("In {}: {}", in_year(*year), text.trim_end_matches('.')) }).collect();
    let aloud = if what == "births" { format!("Born on this day, Sir: {}.", told.join("; ")) } else { format!("On the {}, Sir. {}.", date.format("%-d of %B"), told.join(". ")) };
    Ok(say(shown, aloud))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_in_history_is_asked_for() {
        for said in ["what happened today in history", "what happened on this day", "tell me what happened on this day in history", "today in history", "was geschah an diesem tag", "was ist heute in der geschichte passiert"] {
            assert_eq!(command(said), Some(json!({ "what": "selected" })), "{said}");
        }
        assert_eq!(command("what happened on the 20th of july"), Some(json!({ "what": "selected", "day": 20, "month": 7 })));
        assert_eq!(command("what happened on july 20th in history"), Some(json!({ "what": "selected", "day": 20, "month": 7 })));
        for said in ["who was born on this day", "famous birthdays today", "wer wurde heute geboren"] {
            assert_eq!(command(said), Some(json!({ "what": "births" })), "{said}");
        }
        for other in ["what happened", "what happened today", "what happened to my file", "what happened on the server", "what is today", "who was born first"] {
            assert_eq!(command(other), None, "{other}");
        }
    }

    #[test]
    fn three_are_told_and_the_grim_ones_stay_on_the_card() {
        let list = json!({ "selected": [
            { "year": 2011, "text": "A storm leads to 200 deaths." }, { "year": 1997, "text": "A chess computer wins." }, { "year": 1969, "text": "Men walk on the Moon." },
            { "year": 1901, "text": "A bridge opens." }, { "year": 1804, "text": "A steam engine  pulls a train." }, { "year": -44, "text": "x" },
        ] });
        let all = read(&list, "selected");
        assert_eq!(all.len(), 5, "what says nothing is left out");
        assert_eq!(three(&all).iter().map(|(year, _)| *year).collect::<Vec<_>>(), [1997, 1901, 1804]);
        assert_eq!((in_year(-44), in_year(1969)), ("44 BC".to_string(), "1969".to_string()));
        assert_eq!(three(&all[..1]).len(), 1, "where there is nothing else, that");
    }
}
