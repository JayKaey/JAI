//! Exact crafting recipes in the newest installed Java client. No downloads or game process access.
use crate::mc_assets::{jars, Zip};
use crate::pattern::Regex;
use serde_json::Value;
use std::sync::LazyLock;

pub fn item(s: &str, playing: bool) -> Option<String> {
    static ASK: LazyLock<Regex> = LazyLock::new(|| Regex::new(concat!(
        r"^((?:in )?mine ?craft,? )?",
        r"(?:how (?:do|can) i (?:craft|make)|what (?:materials |ingredients )?do i need to (?:craft|make)",
        r"|(?:(?:what(?:'s|s| is)|show me) (?:the )?)?(?:crafting )?recipe for|wie crafte ich) ",
        r"(?:(?:a|an|the|ein|eine|einen) )?([a-z0-9_]+(?: [a-z0-9_]+){0,4}?)( in mine ?craft)?$"
    )).unwrap());
    // Outside the game an ordinary crafting question belongs to the conversation.
    let c = ASK.captures(s)?;
    if c.get(1).is_none() && c.get(3).is_none() && (!playing || !s.split_whitespace().any(|w| matches!(w, "craft" | "crafting" | "crafte"))) {
        return None;
    }
    let item = &c[2];
    if item.split_whitespace().any(|w| matches!(w, "for" | "to" | "in" | "with" | "from" | "without")) {
        return None;
    }
    Some(item.replace(' ', "_"))
}

fn label(value: &Value) -> Option<String> {
    let name = value.as_str().or_else(|| value["id"].as_str()).or_else(|| value["item"].as_str()).or_else(|| value["tag"].as_str())?;
    let name = name.trim_start_matches('#').strip_prefix("minecraft:")?;
    (name.len() <= 80 && !name.is_empty() && name.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_'))
        .then(|| name.replace('_', " "))
}

fn ingredient(value: &Value) -> Option<String> {
    let Some(choices) = value.as_array() else { return label(value) };
    if !(1..=16).contains(&choices.len()) {
        return None;
    }
    Some(choices.iter().map(label).collect::<Option<Vec<_>>>()?.join(" or "))
}

fn recipe(data: &Value, id: &str, version: &str) -> Option<String> {
    let result = label(&data["result"])?;
    if result != id.replace('_', " ") {
        return None;
    }
    let count = data["result"].get("count").map_or(Some(1), Value::as_u64).filter(|n| (1..=64).contains(n))?;
    let mut stock = std::collections::BTreeMap::new();
    let mut add = |v: &Value| {
        let name = ingredient(v)?;
        *stock.entry(name.clone()).or_insert(0_u8) += 1;
        Some(name)
    };
    let mut rows = Vec::new();
    match data["type"].as_str()? {
        "minecraft:crafting_shaped" => {
            let pattern = data["pattern"].as_array().filter(|p| (1..=3).contains(&p.len()))?;
            let width = pattern[0].as_str()?.len();
            for row in pattern {
                let row = row.as_str().filter(|s| s.is_ascii() && (1..=3).contains(&width) && s.len() == width)?;
                let mut cells = Vec::new();
                for c in row.chars() {
                    cells.push(if c == ' ' { "empty".to_owned() } else { add(&data["key"][c.to_string()])? });
                }
                rows.push(cells.join("   /   "));
            }
        }
        "minecraft:crafting_shapeless" => {
            for v in data["ingredients"].as_array().filter(|a| (1..=9).contains(&a.len()))? {
                add(v)?;
            }
            rows.push("Any arrangement".to_owned());
        }
        _ => return None,
    }
    if stock.is_empty() {
        return None;
    }
    let ingredients = stock.iter().map(|(name, n)| {
        if name.contains(" or ") {
            return if *n == 1 { name.clone() } else { format!("{n} of either {name}") };
        }
        let end = name.split_whitespace().last().unwrap_or_default();
        if *n == 1 && end.ends_with('s') && !end.ends_with("ss") {
            return format!("1 of the {name}");
        }
        let plural = *n > 1 && !end.ends_with('s') && !matches!(end,
            "leather" | "wood" | "ice" | "snow" | "wheat" | "string" | "paper" | "sand" | "redstone" | "coal" | "sugar" | "powder" | "wool" | "gravel");
        format!("{n} {name}{}", if plural { "s" } else { "" })
    }).collect::<Vec<_>>();
    let needed = crate::briefing::join_and(&ingredients);
    let display = format!("Minecraft Java {version} · Makes {count} × {result}\n{needed}\n{}", rows.join("\n"));
    let batch = if count > 1 { format!(" That makes {count}.") } else { String::new() };
    Some(crate::kit::say(display, format!("The {result} recipe uses {needed}.{batch}")))
}

pub fn lookup(item: &str) -> Result<String, String> {
    if item.is_empty() || item.len() > 80 || !item.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_') {
        return Err("Give me the English item name, Sir.".into());
    }
    let jar = jars().into_iter().next().ok_or("I need an installed Minecraft Java client to read the recipe, Sir.")?;
    let zip = Zip::open(&jar).map_err(|_| "I couldn't read the installed Minecraft client.")?;
    let read = |file: &str| serde_json::from_slice::<Value>(&zip.read_limited(file, 64 * 1024)?).ok();
    let meta = read("version.json").unwrap_or_default();
    let version = meta["id"].as_str().filter(|v| v.len() <= 40 && !v.contains(char::is_control)).unwrap_or("(installed)");
    for id in std::iter::once(item).chain(item.strip_suffix('s')) {
        for dir in ["recipe", "recipes"] {
            if let Some(data) = read(&format!("data/minecraft/{dir}/{id}.json")) {
                if let Some(answer) = recipe(&data, id, version) {
                    return Ok(answer);
                }
            }
        }
    }
    Err(format!("I couldn't verify that crafting recipe in Minecraft Java {version}. Try the English item name, Sir."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn crafting_needs_an_explicit_or_live_game() {
        assert_eq!(item("what do i need to craft a ladder", true).as_deref(), Some("ladder"));
        assert_eq!(item("how do i craft a carrot on a stick", true).as_deref(), Some("carrot_on_a_stick"));
        assert_eq!(item("how do i craft flint and steel", true).as_deref(), Some("flint_and_steel"));
        assert_eq!(item("how do i craft a stone pickaxe in mine craft", false).as_deref(), Some("stone_pickaxe"));
        assert_eq!(item("in minecraft how do i make an iron door", false).as_deref(), Some("iron_door"));
        assert_eq!(item("wie crafte ich eine ladder in minecraft", false).as_deref(), Some("ladder"));
        assert_eq!(item("how do i craft a ladder", false), None);
        for other in ["how do i craft a letter to max", "how do i make a cake", "how do i craft a ladder in another game", "tell me about minecraft"] {
            assert_eq!(item(other, true), None, "{other}");
        }
        assert_eq!(crate::phrasings::route("How do I craft a ladder in Minecraft?"),
            Some(("games".into(), json!({"action":"craft","item":"ladder"}))));
    }

    #[test]
    fn read_both_crafting_layouts_and_reject_other_outputs() {
        let mut v = json!({"type":"minecraft:crafting_shaped","pattern":["x x"," y "],
            "key":{"x":"minecraft:peg","y":{"tag":"minecraft:panels"}},"result":{"id":"minecraft:frame","count":2}});
        let answer = recipe(&v, "frame", "test").unwrap();
        for part in ["2 pegs", "peg   /   empty   /   peg", "1 of the panels", "makes 2"] {
            assert!(answer.contains(part), "{answer}");
        }
        assert!(recipe(&v, "peg", "test").is_none());
        v["key"]["x"] = Value::Null;
        assert!(recipe(&v, "frame", "test").is_none());
        let v = json!({"type":"minecraft:crafting_shapeless","ingredients":[{"item":"minecraft:clip"},["minecraft:wire","minecraft:cord"]],
            "result":{"item":"minecraft:coil"}});
        let answer = recipe(&v, "coil", "test").unwrap();
        assert!(answer.contains("Any arrangement") && answer.contains("wire or cord"));
        assert!(lookup("../test").is_err());
    }
}
