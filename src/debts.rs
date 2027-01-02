//! "Max owes me 20 euros" (2027-01-02): who owes whom how much, one balance for each person. What Sir lent is added, what came back
//! is taken off, and at nothing the name is gone.

use crate::pattern::{re, Regex};
use chrono::Local;
use serde_json::{json, Value};
use std::sync::LazyLock;

pub const TOOL: &str = "money_owed";
const SUM: &str = r"(?:€ ?(?P<front>\d+(?:[.,]\d{1,2})?)|(?P<back>\d+(?:[.,]\d{1,2})?) ?(?:€|euros?|bucks)(?: (?:and |und )?(?P<rest>\d{1,2})(?: cents?)?)?|(?P<cents>\d+) ?cents?)";
const WHO: &str = r"(?P<who>[\pL][\pL'-]*(?: [\pL][\pL'-]*)?)";

/// The words as Sir said them, in small letters, with their number words as figures ("five euros").
fn plain(original: &str) -> String {
    let small = original.to_lowercase();
    let small = small.trim().trim_end_matches(['.', '!', '?']);
    let small = ["jay,", "jai,", "j.a.i.,"].iter().find_map(|name| small.strip_prefix(name)).unwrap_or(small).trim();
    let words: Vec<&str> = small.split_whitespace().collect();
    let mut out: Vec<String> = Vec::new();
    for (k, word) in words.iter().enumerate() {
        let counts = words.get(k + 1).is_some_and(|next| ["euro", "euros", "bucks", "cent", "cents"].contains(&next.trim_end_matches([',', '.'])));
        out.push(match crate::kit_quick::num(word).filter(|_| counts && word.starts_with(char::is_alphabetic)) {
            Some(number) => number.to_string(),
            None => word.trim_end_matches(',').to_string(),
        });
    }
    out.join(" ")
}

pub fn command(original: &str) -> Option<Value> {
    let small = original.to_lowercase();
    if !["owe", "debt", "lent", "loaned", "paid", "back", "schuld", "geliehen", "zurück"].iter().any(|word| small.contains(word)) {
        return None;
    }
    // (What came, which way: 1 is owed to Sir, -1 he owes.)
    static MOVES: LazyLock<Vec<(Regex, &str, i64)>> = LazyLock::new(|| {
        const FOR: &str = r"(?: (?:for|für) (?P<what>.{2,60}))?";
        [
            (format!(r"^(?:remember (?:that )?)?i (?:lent|loaned) {WHO} {SUM}{FOR}$"), "add", 1),
            (format!(r"^(?:remember (?:that )?)?i (?:lent|loaned) {SUM} to {WHO}{FOR}$"), "add", 1),
            (format!(r"^(?:remember (?:that )?)?{WHO} (?:still )?owes me {SUM}{FOR}$"), "add", 1),
            (format!(r"^(?:merk dir )?{WHO} schuldet mir (?:noch )?{SUM}{FOR}$"), "add", 1),
            (format!(r"^ich habe {WHO} {SUM} geliehen$"), "add", 1),
            (format!(r"^(?:remember (?:that )?)?i (?:still )?owe {WHO} {SUM}{FOR}$"), "add", -1),
            (format!(r"^(?:remember (?:that )?)?{WHO} (?:lent|loaned) me {SUM}{FOR}$"), "add", -1),
            (format!(r"^ich schulde {WHO} (?:noch )?{SUM}{FOR}$"), "add", -1),
            (format!(r"^{WHO} hat mir {SUM} geliehen$"), "add", -1),
            (format!(r"^{WHO} (?:has )?(?:paid|gave|given) me (?:back {SUM}|back)$"), "back", 1),
            (format!(r"^{WHO} (?:has )?(?:paid|gave|given) me (?:my |the )?(?:{SUM}|(?:the |my )?money) back$"), "back", 1),
            (format!(r"^{WHO} hat mir (?:{SUM}|das geld|mein geld) zurück ?(?:gegeben|gezahlt|bezahlt)$"), "back", 1),
            (format!(r"^i(?: have|'ve)? (?:paid|gave|given) {WHO} (?:back {SUM}|back)$"), "back", -1),
            (format!(r"^i(?: have|'ve)? (?:paid|gave|given) {WHO} (?:his |her |their |the )?(?:{SUM}|money) back$"), "back", -1),
            (format!(r"^ich habe {WHO} (?:{SUM}|das geld|sein geld|ihr geld) zurück ?(?:gegeben|gezahlt|bezahlt)$"), "back", -1),
        ]
        .into_iter()
        .map(|(pattern, action, way)| (re(&pattern), action, way))
        .collect()
    });
    static ALL: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?P<in>who (?:still )?owes me(?: (?:any )?money| something)?|does (?:anyone|anybody) owe me(?: (?:any )?money| something)?|wer schuldet mir (?:noch )?(?:geld|was|etwas))|(?P<out>(?:who|what|how much) do i (?:still )?owe(?: (?:any )?money(?: to)?| people)?|do i owe (?:anyone|anybody)(?: (?:any )?money| something)?|(?:wem|was) schulde ich(?: (?:noch )?(?:geld|was))?)|show (?:me )?(?:my |the )?debts)$"));
    static ONE: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^(?:(?:how much|what) does {WHO} (?:still )?owe me|does {} (?:still )?owe me (?:anything|something|(?:any )?money)|(?:how much|what) do i (?:still )?owe {}|wie ?viel schuldet mir {}|wie ?viel schulde ich {})$", WHO.replace("who", "b"), WHO.replace("who", "c"), WHO.replace("who", "d"), WHO.replace("who", "e"))));
    let s = plain(original);
    if let Some(c) = ALL.captures(&s) {
        return Some(json!({ "action": "list", "way": if c.name("in").is_some() { 1 } else if c.name("out").is_some() { -1 } else { 0 } }));
    }
    let name = |said: &str| {
        // (A name may have two words, a person no name of Sir's is none.)
        let words: Vec<&str> = said.split(' ').collect();
        let none = ["i", "he", "she", "they", "we", "you", "it", "who", "what", "someone", "somebody", "anyone", "nobody", "everyone", "if", "when", "the", "a", "my", "us", "them", "him", "her", "money", "back", "never", "not", "that", "er", "sie", "wir", "wer", "ihm", "ihr", "ihnen", "people", "bank", "to"];
        (!words.iter().any(|word| none.contains(word))).then(|| said.to_string())
    };
    if let Some(c) = ONE.captures(&s) {
        let who = ["who", "b", "c", "d", "e"].iter().find_map(|group| c.name(group))?;
        return Some(json!({ "action": "one", "person": name(who.as_str())? }));
    }
    let (c, action, way) = MOVES.iter().find_map(|(pattern, action, way)| Some((pattern.captures(&s)?, *action, *way)))?;
    let euros = |group: &str| c.name(group).and_then(|sum| sum.as_str().replace(',', ".").parse::<f64>().ok());
    let cents = euros("front").or_else(|| Some(euros("back")? + euros("rest").unwrap_or(0.0) / 100.0)).map(|sum| (sum * 100.0).round() as i64).or_else(|| euros("cents").map(|cents| cents as i64));
    let mut args = json!({ "action": action, "way": way, "person": name(&c["who"])? });
    if let Some(cents) = cents.filter(|cents| (1..=100_000_000).contains(cents)) {
        args["cents"] = json!(cents);
    } else if action == "add" {
        return None;
    }
    if let Some(what) = c.name("what") {
        args["for"] = json!(what.as_str());
    }
    Some(args)
}

fn sum(cents: i64) -> String {
    let (euros, rest) = (cents.abs() / 100, cents.abs() % 100);
    match (euros, rest) {
        (0, rest) => format!("{rest} cents"),
        (1, 0) => "1 euro".into(),
        (euros, 0) => format!("{euros} euros"),
        (euros, rest) => format!("{euros}.{rest:02} euros"),
    }
}

fn called(person: &str) -> String {
    person.split(' ').map(crate::kit_notes::capitalised).collect::<Vec<_>>().join(" ")
}

/// "Max owes you 20 euros", "You owe Max 5 euros".
fn stands(person: &str, cents: i64) -> String {
    if cents > 0 { format!("{} owes you {}", called(person), sum(cents)) } else { format!("You owe {} {}", called(person), sum(cents)) }
}

/// The balance after something was lent or came back. (Back without a sum: all of it.)
fn after(before: i64, args: &Value) -> i64 {
    let way = args["way"].as_i64().unwrap_or(1);
    match (args["action"].as_str(), args["cents"].as_i64()) {
        (Some("back"), None) => 0,
        (Some("back"), Some(cents)) => before - way * cents,
        (_, cents) => before + way * cents.unwrap_or(0),
    }
}

pub fn run(args: &Value) -> Result<String, String> {
    let person = args["person"].as_str().unwrap_or("").trim().to_lowercase();
    let before = crate::kit::get(TOOL, &person);
    let owed = before.as_ref().and_then(|kept| kept["cents"].as_i64()).unwrap_or(0);
    match args["action"].as_str().unwrap_or("list") {
        "list" => {
            let way = args["way"].as_i64().unwrap_or(0);
            let mut all: Vec<(String, Value)> = crate::kit::list(TOOL).into_iter().map(|(person, kept, _)| (person, kept)).filter(|(_, kept)| way == 0 || kept["cents"].as_i64().unwrap_or(0).signum() == way).collect();
            all.sort_by_key(|(_, kept)| -kept["cents"].as_i64().unwrap_or(0).abs());
            if all.is_empty() {
                return Ok(match way {
                    1 => "Nobody owes you anything, Sir.",
                    -1 => "You owe nobody anything, Sir.",
                    _ => "All is even, Sir.",
                }
                .into());
            }
            let lines: Vec<String> = all
                .iter()
                .map(|(person, kept)| {
                    let what = kept["for"].as_str().map_or(String::new(), |what| format!(" for {what}"));
                    format!("{}{what}", stands(person, kept["cents"].as_i64().unwrap_or(0)))
                })
                .collect();
            Ok(format!("{}, Sir.", crate::briefing::join_and(&lines)))
        }
        "one" if owed == 0 => Ok(format!("Nothing is open with {}, Sir.", called(&person))),
        "one" => Ok(format!("{}{}, Sir.", stands(&person, owed), before.as_ref().and_then(|kept| kept["for"].as_str()).map_or(String::new(), |what| format!(" for {what}")))),
        action => {
            if person.is_empty() {
                return Err("With whom, Sir?".into());
            }
            if action == "back" && owed.signum() != args["way"].as_i64().unwrap_or(1) {
                return Ok(format!("I had nothing open there with {}, Sir.", called(&person)));
            }
            let now = after(owed, args);
            if crate::live_self_tester::dry() {
                return Ok("Money preview.".into());
            }
            if now == 0 {
                crate::kit::remove(TOOL, &person);
                return Ok(format!("You and {} are even, Sir.", called(&person)));
            }
            let what = args["for"].as_str().or_else(|| before.as_ref().filter(|_| action == "back")?["for"].as_str());
            let since = before.as_ref().and_then(|kept| kept["since"].as_str()).map_or_else(|| Local::now().format("%Y-%m-%d").to_string(), String::from);
            crate::kit::put(TOOL, &person, &json!({ "cents": now, "for": what, "since": since }))?;
            Ok(format!("{}{}, Sir.", stands(&person, now), if owed != 0 { " now" } else { "" }))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_owes_whom_is_read() {
        for (said, action, way, person, cents) in [
            ("Max owes me 20 euros", "add", 1, "max", 2000),
            ("Jay, Max owes me €12.50 for pizza.", "add", 1, "max", 1250),
            ("I lent Max Mustermann five euros", "add", 1, "max mustermann", 500),
            ("I lent 20 euros to Max", "add", 1, "max", 2000),
            ("I owe Max 80 cents", "add", -1, "max", 80),
            ("Max lent me 3,50 €", "add", -1, "max", 350),
            ("Max schuldet mir noch 7 Euro", "add", 1, "max", 700),
            ("Ich schulde Max 5 Euro für Eis", "add", -1, "max", 500),
            ("Max paid me back 10 euros", "back", 1, "max", 1000),
            ("Max gave me my 20 euros back", "back", 1, "max", 2000),
            ("Max paid me back 12 euros and 50 cents", "back", 1, "max", 1250),
            ("I paid Max back", "back", -1, "max", 0),
            ("Max hat mir das Geld zurückgegeben", "back", 1, "max", 0),
        ] {
            let got = command(said).unwrap_or_else(|| panic!("{said}"));
            assert_eq!((got["action"].as_str(), got["way"].as_i64(), got["person"].as_str(), got["cents"].as_i64().unwrap_or(0)), (Some(action), Some(way), Some(person), cents), "{said}");
        }
        assert_eq!(command("Ich schulde Max 5 Euro für Eis").unwrap()["for"], "eis");
        for (said, way) in [("Who owes me money?", 1), ("wer schuldet mir noch Geld", 1), ("What do I owe?", -1), ("Do I owe anyone money?", -1), ("show my debts", 0)] {
            assert_eq!(command(said), Some(json!({ "action": "list", "way": way })), "{said}");
        }
        assert_eq!(command("How much does Max owe me?"), Some(json!({ "action": "one", "person": "max" })));
        assert_eq!(command("How much do I owe Max?"), Some(json!({ "action": "one", "person": "max" })));
        for other in ["I lent Max my charger", "Max lent me a camera", "he owes me 20 euros", "go back 10 seconds", "how much is 20 euros in dollars", "I gave my money back", "Max gave it back", "you owe me an answer", "turn the volume back"] {
            assert_eq!(command(other), None, "{other}");
        }
    }

    #[test]
    fn a_balance_goes_up_and_down() {
        let (lent, part, rest) = (json!({ "action": "add", "way": 1, "cents": 2000 }), json!({ "action": "back", "way": 1, "cents": 1250 }), json!({ "action": "back", "way": 1 }));
        assert_eq!(after(0, &lent), 2000);
        assert_eq!(after(2000, &part), 750);
        assert_eq!(after(750, &rest), 0);
        assert_eq!(after(2000, &json!({ "action": "add", "way": -1, "cents": 2500 })), -500);
        assert_eq!(stands("max", 750), "Max owes you 7.50 euros");
        assert_eq!(stands("max", -100), "You owe Max 1 euro");
        assert_eq!(sum(80), "80 cents");
    }
}
