//! "How's the air quality?", "how much pollen is there today?" (2027-01-02): what his widgets for them show, said aloud.

use crate::kit::say;
use crate::pattern::{re, Regex};
use crate::tools::ToolContext;
use serde_json::{json, Value};
use std::sync::LazyLock;

pub const TOOL: &str = "air_quality";

pub fn command(s: &str) -> Option<Value> {
    static AIR: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:hows|how is|whats|what is) the air(?: quality)?|is the air (?:good|bad|clean|ok|okay)|wie ist (?:die )?luft(?:qualität)?)(?: outside| here| today| now| right now| draußen| heute| gerade)*$"));
    static POLLEN: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:how much pollen is (?:there|in the air)|is there (?:any |much |a lot of )?pollen|(?:hows|how is|whats|what is) the pollen(?: count| level| forecast)?|pollen (?:count|forecast)|wie viele? pollen (?:fliegen|gibt es|sind in der luft)|(?:ist|gibt es)(?: heute)? pollenflug|wie ist der pollenflug)(?: in the air| outside| here| today| now| right now| heute| gerade)*$"));
    if POLLEN.is_match(s) {
        return Some(json!({ "ask": "pollen" }));
    }
    AIR.is_match(s).then(|| json!({ "ask": "air" }))
}

/// The plants that fly, each with how much, the strongest first.
fn pollen(rows: &[(String, String)]) -> String {
    const LEVELS: [&str; 4] = ["very high", "high", "moderate", "low"];
    let told: Vec<String> = LEVELS.iter().flat_map(|level| rows.iter().filter(move |(_, is)| is == level).map(|(plant, is)| format!("{} {is}", plant.to_lowercase()))).collect();
    if told.is_empty() { "No pollen to speak of, Sir.".into() } else { format!("{}, Sir.", crate::kit_notes::capitalised(&told.join(", "))) }
}

pub async fn run(ctx: &ToolContext, args: &Value) -> Result<String, String> {
    if crate::platform::hands_off() {
        return Ok(say("A test asks nobody.", "A test asks nobody, Sir."));
    }
    let of = if args["ask"] == "pollen" { "pollen" } else { "air" };
    let (tile, _) = crate::widget_data::read(ctx, of).await?;
    if of == "pollen" {
        let rows: Vec<(String, String)> = tile.rows.into_iter().map(|row| (row.left, row.right)).collect();
        let shown: Vec<String> = rows.iter().map(|(plant, is)| format!("{plant}: {is}")).collect();
        return Ok(say(shown.join("\n"), pollen(&rows)));
    }
    Ok(say(format!("Air quality index {}: {}. {}", tile.big, tile.after, tile.line), format!("The air is {} here, Sir: {} on the European index, where a hundred is very poor.", tile.after, tile.big)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_air_is_asked_about() {
        for (said, ask) in [("hows the air quality", "air"), ("is the air good outside today", "air"), ("wie ist die luft draußen", "air"), ("how much pollen is there today", "pollen"), ("is there much pollen in the air", "pollen"), ("wie viele pollen fliegen heute", "pollen")] {
            assert_eq!(command(said), Some(json!({ "ask": ask })), "{said}");
        }
        for other in ["whats in the air tonight", "play in the air tonight", "make a widget with the air quality", "is the air fryer on"] {
            assert_eq!(command(other), None, "{other}");
        }
    }

    #[test]
    fn what_flies_is_told_the_strongest_first() {
        let row = |plant: &str, is: &str| (plant.to_string(), is.to_string());
        assert_eq!(pollen(&[row("Alder", "low"), row("Birch", "high"), row("Grass", "none")]), "Birch high, alder low, Sir.");
        assert_eq!(pollen(&[row("Alder", "none")]), "No pollen to speak of, Sir.");
    }
}
