//! Physical items out on loan, in either direction. A return must identify exactly one entry.
use crate::kit;
use chrono::Local;
use crate::pattern::Regex;
use serde_json::{json, Value};
use std::sync::LazyLock;

pub const TOOL: &str = "item_loans";

pub fn definition() -> Value {
    json!({"type":"function","function":{"name":TOOL,
    "description":"Keep track of items I lent or borrowed, find who has something, or record its return.",
    "parameters":{"type":"object","required":["action"],"properties":{
        "action":{"type":"string","enum":["lend","borrow","list","return","history"]},
        "item":{"type":"string"},"person":{"type":"string"},"direction":{"type":"string","enum":["in","out"]}
    }}}})
}

fn item(s: &str) -> &str {
    ["my ", "the ", "your ", "a ", "an ", "meine ", "meinen ", "mein ", "meinem ", "das ", "den ", "die ", "ein ", "eine ", "einen "]
        .iter()
        .find_map(|p| s.strip_prefix(p))
        .unwrap_or(s)
}

pub fn command(s: &str) -> Option<Value> {
    let list = |direction| Some(json!({"action":"list","direction":direction}));
    match s {
        "what did i lend out" | "what have i lent out" | "who has my stuff" | "was habe ich verliehen" => return list("out"),
        "what have i borrowed" | "what do i need to give back" | "what do i need to return" | "was muss ich zurückgeben" => return list("in"),
        "show my item loans" | "show my borrowed and lent items" | "show my lending list" | "zeig meine leihgaben" => return Some(json!({"action":"list"})),
        "show my lending history" => return Some(json!({"action":"history"})),
        _ => {}
    }
    for (prefix, direction) in [
        ("who has my ", "out"),
        ("who borrowed my ", "out"),
        ("who did i lend ", "out"),
        ("wer hat mein ", "out"),
        ("wer hat meine ", "out"),
        ("wer hat meinen ", "out"),
        ("who did i borrow ", "in"),
    ] {
        if let Some(what) = s.strip_prefix(prefix) {
            let what = what.trim_end_matches(" to").trim_end_matches(" from");
            return Some(json!({"action":"list","item":item(what),"direction":direction}));
        }
    }
    if !["lent ", "loaned ", "borrowed ", "returned ", " back", "geliehen", "verliehen", "zurückgegeben"].iter().any(|w| s.contains(w)) {
        return None;
    }
    // A name can contain a space. Keep the two forms of "lent" separate.
    static ORDERS: LazyLock<Vec<(Regex, &str, &str)>> = LazyLock::new(|| {
        [
            (r"^i (?:lent|loaned) (?P<item>.+?) to (?P<who>.+)$", "lend", "out"),
            (r"^i lent (?P<who>.+?) (?:my|a|an|the) (?P<item>.+)$", "lend", "out"),
            (r"^i borrowed (?P<item>.+?) from (?P<who>.+)$", "borrow", "in"),
            (r"^(?P<who>[\pL -]+?) (?:lent|loaned) me (?P<item>.+)$", "borrow", "in"),
            (r"^(?P<who>[\pL -]+?) borrowed my (?P<item>.+)$", "lend", "out"),
            (r"^ich habe mir (?P<item>.+?) von (?P<who>.+?) (?:aus)?geliehen$", "borrow", "in"),
            (r"^(?P<who>[\pL -]+?) hat mir (?P<item>.+?) (?:aus)?geliehen$", "borrow", "in"),
            (r"^ich habe (?P<who>.+?) (?:mein|meine|meinen) (?P<item>.+?) (?:verliehen|geliehen)$", "lend", "out"),
            (r"^(?P<who>[\pL -]+?) (?:gave|brought) (?:me )?(?P<item>.+?) back$", "return", "out"),
            (r"^(?P<who>[\pL -]+?) returned my (?P<item>.+)$", "return", "out"),
            (r"^i got my (?P<item>.+?) back(?: from (?P<who>.+))?$", "return", "out"),
            (r"^i (?:gave (?P<gave>.+?) back|returned (?P<item>.+?)) to (?P<who>.+)$", "return", "in"),
            (r"^(?P<who>[\pL -]+?) hat mir (?P<item>.+?) zurückgegeben$", "return", "out"),
            (r"^ich habe (?P<who>[\pL-]+) (?P<item>.+?) zurückgegeben$", "return", "in"),
        ]
        .into_iter()
        .map(|(r, a, d)| (Regex::new(r).unwrap(), a, d))
        .collect()
    });
    let s = s.strip_prefix("remember that ").unwrap_or(s);
    let (c, action, direction) = ORDERS.iter().find_map(|(re, a, d)| Some((re.captures(s)?, *a, *d)))?;
    let person = c.name("who").map_or("", |v| v.as_str());
    let what = item(c.name("item").or_else(|| c.name("gave"))?.as_str());
    let not_a_name = |w| matches!(w, "i" | "who" | "what" | "you" | "he" | "she" | "they" | "if" | "when" | "did" | "never" | "not" | "wer" | "ich" | "wenn" | "nie" | "nicht");
    if person.split_whitespace().any(not_a_name) || person.split_whitespace().count() > 3 || what.is_empty() || action == "borrow" && what == "hand" {
        return None;
    }
    let what = if action == "return" && matches!(what, "it" | "es" | "them") && !person.is_empty() { "" } else { what };
    Some(json!({"action":action,"direction":direction,"item":what,"person":person}))
}

fn describe(record: &Value) -> String {
    let (what, who) = (record["item"].as_str().unwrap_or(""), record["person"].as_str().unwrap_or(""));
    let who = who.split_whitespace().map(crate::kit_notes::capitalised).collect::<Vec<_>>().join(" ");
    if record["direction"] == "out" {
        format!("{who} has your {what}")
    } else {
        format!("You borrowed the {what} from {who}")
    }
}

pub fn run(args: &Value) -> Result<String, String> {
    let arg = |key: &str| args[key].as_str().unwrap_or("").trim().to_lowercase();
    let (action, what, who) = (arg("action"), arg("item"), arg("person"));
    let direction = match action.as_str() {
        "lend" => "out",
        "borrow" => "in",
        _ => args["direction"].as_str().unwrap_or(""),
    };
    let writing = matches!(action.as_str(), "lend" | "borrow" | "return");
    if writing && crate::live_self_tester::dry() {
        return Ok("Item loan preview.".into());
    }
    let today = Local::now().format("%Y-%m-%d").to_string();
    let mut found = kit::list(TOOL).into_iter().filter(|(_, r, _)| {
        (action == "history" || r["returned"].is_null())
            && (direction.is_empty() || r["direction"] == direction)
            && (who.is_empty() || r["person"] == who)
            && (what.is_empty() || r["item"] == what)
    });
    let line = match action.as_str() {
        "lend" | "borrow" => {
            if what.is_empty() || who.is_empty() || what.len() > 160 || who.len() > 80 || matches!(what.as_str(), "it" | "them") {
                return Err("Tell me the item and the person, Sir.".into());
            }
            if found.next().is_some() {
                return Ok(kit::say("Already on the list.", "I already have that loan, Sir."));
            }
            let record = json!({"person":who,"item":what,"direction":direction,"since":today});
            kit::put(TOOL, &kit::stamp(), &record)?;
            format!("{}.", describe(&record))
        }
        "return" => {
            if who.is_empty() && what.is_empty() {
                return Err("Which item came back, Sir?".into());
            }
            let (id, mut record, _) = found.next().ok_or("I have no matching item out on loan, Sir.")?;
            if found.next().is_some() {
                return Err("Several loans match, Sir. Tell me the item and the person.".into());
            }
            record["returned"] = json!(today);
            kit::put(TOOL, &id, &record)?;
            format!("Marked the {} as returned.", record["item"].as_str().unwrap_or("item"))
        }
        "list" | "history" => {
            let rows: Vec<_> = found
                .map(|(_, r, _)| {
                    let since = r["since"].as_str().unwrap_or("");
                    match r["returned"].as_str() {
                        Some(end) => format!("{since} to {end}   {} returned  /  {}", r["item"].as_str().unwrap_or(""), r["person"].as_str().unwrap_or("")),
                        None => format!("{} since {since}", describe(&r)),
                    }
                })
                .collect();
            if rows.is_empty() {
                return Ok(kit::say("No matching loans.", "I have no matching items on the list, Sir."));
            }
            let text = rows.join("\n");
            let spoken = if rows.len() == 1 { format!("{text}, Sir.") } else { format!("{} entries, Sir. I've put the list up.", rows.len()) };
            if !crate::platform::hands_off() {
                kit::show_text(TOOL, "LENT AND BORROWED", &text, [480.0, 320.0]);
            }
            return Ok(kit::say(text, spoken));
        }
        _ => return Err("Say who lent or borrowed which item, Sir.".into()),
    };
    Ok(kit::say(&line, &line))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_sides_can_describe_the_same_loan() {
        let _kit = kit::test_lock();
        let ask = |said| run(&command(said).unwrap());
        assert!(ask("max mustermann lent me a camera").unwrap().contains("from Max Mustermann"));
        assert!(ask("i borrowed the camera from max mustermann").unwrap().contains("Already"));
        ask("max mustermann borrowed my camera").unwrap();
        ask("max mustermann gave it back").unwrap();
        assert!(ask("who has my camera").unwrap().contains("No matching"));
        assert!(ask("what have i borrowed").unwrap().contains("camera"));
        ask("i gave it back to max mustermann").unwrap();
        ask("max hat mir ein buch geliehen").unwrap();
        assert!(ask("was muss ich zurückgeben").unwrap().contains("buch"));
        for s in ["who lent me a book", "i never borrowed my jacket", "max never borrowed my camera", "if max gave it back", "max lent me a hand"] {
            assert!(command(s).is_none(), "{s}");
        }
    }

    #[test]
    fn matches_only_the_right_loan_even_when_two_items_have_the_same_name() {
        let _kit = kit::test_lock();
        let ask = |said| run(&command(said).unwrap());
        assert!(ask("i lent max my charger").unwrap().contains("Max has"));
        assert!(ask("i lent my charger to max").unwrap().contains("Already"));
        ask("i borrowed a charger from max").unwrap();
        ask("ich habe kim mein ladegerät geliehen").unwrap();
        ask("i lent my charger to kim").unwrap();
        assert_eq!(kit::list(TOOL).len(), 4);
        assert!(ask("i got my charger back").is_err());
        assert!(ask("kim gave it back").is_err());
        ask("max gave it back").unwrap();
        let out = ask("who has my charger").unwrap();
        assert!(out.contains("Kim has") && !out.contains("Max"));
        assert!(ask("what do i need to return").unwrap().contains("from Max"));
        ask("i gave it back to max").unwrap();
        assert!(ask("what do i need to give back").unwrap().contains("No matching"));
        assert!(ask("show my lending history").unwrap().contains("returned"));
        for other in ["did i lend my book to max", "i never borrowed a book from max", "who returned my book", "i came back", "i lent a hand"] {
            assert!(command(other).is_none(), "{other}");
        }
    }
}
