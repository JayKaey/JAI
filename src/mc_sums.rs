//! The sums and the few standing facts of Minecraft that need no look into the game: the Nether's coordinates,
//! stacks and chests, the height an ore is found at, how a potion is brewed.

use crate::mc_craft::many;
use crate::pattern::{re, Regex};
use serde_json::{json, Value};
use std::sync::LazyLock;

/// Where an ore is found since 1.18: what it is called, and where to look.
const ORES: &[(&[&str], &str)] = &[
    (&["diamond", "diamant"], "Diamonds are most common around Y minus 59, Sir; there are none above 16."),
    (&["redstone"], "Redstone is most common around Y minus 59, Sir; there is none above 15."),
    (&["lapis", "lapislazuli"], "Lapis is most common around Y 0, Sir."),
    (&["gold"], "Gold is most common around Y minus 16, Sir, and in the badlands above 32."),
    (&["iron", "eisen"], "Iron is most common around Y 16, Sir, and high in the mountains around 232."),
    (&["copper", "kupfer"], "Copper is most common around Y 48, Sir, most of all in dripstone caves."),
    (&["coal", "kohle"], "Coal is most common around Y 96, Sir, and in the mountains."),
    (&["emerald", "smaragd"], "Emeralds are only in the mountains, Sir, most of them high up, around Y 232."),
    (&["debris", "netherite", "netherit"], "Ancient debris is in the Nether, Sir, most common around Y 15."),
    (&["quartz", "quarz"], "Quartz is all over the Nether, Sir, from Y 10 to 117."),
];

/// A potion's names, and what goes into the bottles one after the other.
const POTIONS: &[(&[&str], &str)] = &[
    (&["night vision", "nachtsicht"], "Nether wart, then a golden carrot"),
    (&["invisibility", "unsichtbarkeit"], "Nether wart, a golden carrot, then a fermented spider eye"),
    (&["leaping", "jump boost", "sprungkraft"], "Nether wart, then a rabbit's foot"),
    (&["fire resistance", "feuerresistenz", "feuerschutz"], "Nether wart, then magma cream"),
    (&["swiftness", "speed", "schnelligkeit"], "Nether wart, then sugar"),
    (&["slowness", "langsamkeit"], "Nether wart, sugar, then a fermented spider eye"),
    (&["turtle master", "schildkrötenmeister"], "Nether wart, then a turtle shell"),
    (&["water breathing", "unterwasseratmung"], "Nether wart, then a pufferfish"),
    (&["healing", "health", "heilung"], "Nether wart, then a glistering melon slice"),
    (&["harming", "damage", "schaden", "schadens"], "Nether wart, a glistering melon slice, then a fermented spider eye"),
    (&["poison", "vergiftung", "gift"], "Nether wart, then a spider eye"),
    (&["regeneration"], "Nether wart, then a ghast tear"),
    (&["strength", "stärke"], "Nether wart, then blaze powder"),
    (&["weakness", "schwäche"], "Just a fermented spider eye, no nether wart"),
    (&["slow falling", "sanften falls", "sanfter fall"], "Nether wart, then a phantom membrane"),
    (&["wind charging"], "Nether wart, then a breeze rod"),
    (&["weaving"], "Nether wart, then a cobweb"),
    (&["oozing"], "Nether wart, then a slime block"),
    (&["infestation"], "Nether wart, then stone"),
];

/// `ours`: the sentence names the game, or it runs.
pub fn command(s: &str, ours: bool) -> Option<Value> {
    static NUMBERS: LazyLock<Regex> = LazyLock::new(|| re(r"(?:\b(?P<minus>minus) |(?P<dash>[-−]))?\b(?P<n>\d{1,8})\b"));
    static TO: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:to|in(?:to)?|im|nach|in der|in die|in den) (?:the |den |die |der )?(nether|overworld|oberwelt)\b"));
    static OF: LazyLock<Regex> = LazyLock::new(|| re(r"\b(nether|overworld|oberwelt)[ -]?(?:coordinates|coords|koordinaten)\b"));
    static STACKS: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:how many stacks (?:is|are|does|do|make|makes)|wie ?viele stacks sind) (?P<n>\d{1,9})(?: (?P<what>[\p{L} ]+?))?(?: (?:make|take|need|fill))?$|^convert (?P<m>\d{1,9})(?: \p{L}+)? (?:to|into) stacks$"));
    static ITEMS: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:how (?:many|much)(?: (?:items|blocks))? (?:is|are|in)|wie ?viele?(?: (?:items|blöcke))? sind) (?P<n>\d{1,6}) stacks$"));
    static CHESTS: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:how many (?P<box>(?:double |large |big )?chests|shulker boxes|shulkers|barrels)(?: do i need| i need| are needed)?(?: for| to (?:store|hold|keep))|wie ?viele (?P<kiste>(?:doppel|große )?(?:kisten|truhen)|shulker) brauche ich für) (?P<n>\d{1,9})(?P<stacks> stacks(?: of)?)?(?: (?P<what>[\p{L} ]+))?$")
    });
    static ORE: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:where (?:do|can|should) (?:i|you|we) (?:find|mine|get|look for) (?P<a>.+)",
            r"|(?:what(?:'?s| is) the best |what(?:'?s| is) the |at what |at which |what |which |best )(?:y[- ]?)?(?:level|height|layer|y)(?: is best| do i find| can i find| should i mine| is there| has)?(?: (?:for|to find|to mine|do|does|of|the most))* (?P<b>.+?)(?: spawn| spawns| at)?",
            r"|(?:auf welcher|in welcher) (?:höhe|ebene) (?:finde ich|gibt es|spawnen|spawnt|sind|ist) (?P<c>.+)|wo finde ich (?P<d>.+))$",
        ))
    });
    static BREW: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:how (?:do|can) (?:i|you|we) (?:brew|make|craft)|what(?:'?s| is) the recipe for|recipe for|what do i need (?:for|to brew)|wie braue ich|wie braut man|wie mache ich) (?:an? |the |einen |den )?(?:splash |lingering )?",
            r"(?:potion of (?:the |instant )?(?P<a>.+)|(?P<b>.+?) potion|(?:wurf)?trank (?:der|des|von|mit) (?P<c>.+))$",
        ))
    });
    if ["nether", "overworld", "oberwelt"].iter().any(|word| s.contains(word)) {
        let at: Vec<i64> = NUMBERS.captures_iter(s).map(|c| if c.name("minus").or(c.name("dash")).is_some() { -1 } else { 1 } * c["n"].parse::<i64>().unwrap_or(0)).collect();
        let to = OF.captures(s).or_else(|| TO.captures_iter(s).last())?;
        return (2..=3).contains(&at.len()).then(|| json!({"action": "craft", "at": at, "to": if &to[1] == "nether" { "nether" } else { "overworld" }}));
    }
    if let Some(c) = STACKS.captures(s) {
        return Some(json!({"action": "craft", "stacks_of": c.name("n").or(c.name("m"))?.as_str().parse::<u64>().ok()?}));
    }
    if let Some(c) = ITEMS.captures(s) {
        return Some(json!({"action": "craft", "stacks": c["n"].parse::<u64>().ok()?}));
    }
    if let Some(c) = CHESTS.captures(s) {
        let name = c.name("box").or(c.name("kiste")).map_or("", |m| m.as_str());
        let double = ["double", "large", "big", "doppel", "große"].iter().any(|w| name.contains(w));
        let kind = if double { "double chest" } else if name.contains("shulker") { "shulker box" } else if name.contains("barrel") { "barrel" } else { "chest" };
        let n = c["n"].parse::<u64>().ok()? * if c.name("stacks").is_some() { 64 } else { 1 };
        return Some(json!({"action": "craft", "store": n, "in": kind}));
    }
    if !ours {
        return None;
    }
    if let Some(c) = BREW.captures(s) {
        let of = c.name("a").or(c.name("b")).or(c.name("c"))?.as_str().trim_start_matches("instant ").to_string();
        return POTIONS.iter().any(|(names, _)| names.contains(&of.as_str())).then(|| json!({"action": "craft", "potion": of}));
    }
    let c = ORE.captures(s)?;
    let of = ["a", "b", "c", "d"].iter().find_map(|name| c.name(name))?.as_str();
    let words: Vec<&str> = of.split(' ').filter(|w| !matches!(*w, "the" | "some" | "any" | "most" | "more" | "ancient" | "ore" | "ores" | "nether" | "lazuli" | "erz" | "erze" | "das" | "die" | "antiker" | "schrott" | "best" | "nearest")).collect();
    let [one] = words[..] else { return None };
    let known = |name: &str| one == name || one.strip_prefix(name).is_some_and(|end| matches!(end, "s" | "en" | "e" | "erz" | "erze"));
    ORES.iter().find(|(names, _)| names.iter().any(|name| known(name))).map(|(names, _)| json!({"action": "craft", "ore": names[0]}))
}

/// The answer in one sentence; None: it is a question for the book.
pub fn answer(args: &Value) -> Option<String> {
    if let Some(at) = args["at"].as_array() {
        let nether = args["to"] == "nether";
        let at: Vec<i64> = at.iter().filter_map(Value::as_i64).collect();
        let there = |n: i64| if nether { n.div_euclid(8) } else { n.saturating_mul(8) };
        let said = |n: i64| if n < 0 { format!("minus {}", -n) } else { n.to_string() };
        let (x, z) = (*at.first()?, *at.last()?);
        // (The height stays as it is.)
        let y = if at.len() == 3 { format!(", Y {}", said(at[1])) } else { String::new() };
        return Some(format!("X {}{y} and Z {} in the {}, Sir.", said(there(x)), said(there(z)), if nether { "Nether" } else { "Overworld" }));
    }
    let stacks = |n: u64| match (n / 64, n % 64) {
        (0, rest) => format!("less than one, {rest}"),
        (full, 0) => many(full, "stack"),
        (full, rest) => format!("{} and {rest}", many(full, "stack")),
    };
    if let Some(n) = args["stacks_of"].as_u64() {
        return Some(format!("{}, Sir.", crate::pim::capitalise(&stacks(n))));
    }
    if let Some(n) = args["stacks"].as_u64() {
        return Some(format!("{}, Sir.", n * 64));
    }
    if let Some(n) = args["store"].as_u64() {
        let kind = args["in"].as_str().unwrap_or("chest");
        let holds = if kind == "double chest" { 54 * 64 } else { 27 * 64 };
        return Some(format!("{}, Sir: that's {}.", crate::pim::capitalise(&many(n.div_ceil(holds).max(1), kind)), stacks(n)));
    }
    if let Some(ore) = args["ore"].as_str() {
        return ORES.iter().find(|(names, _)| names[0] == ore).map(|(_, line)| line.to_string());
    }
    let potion = args["potion"].as_str()?;
    POTIONS.iter().find(|(names, _)| names.contains(&potion)).map(|(_, how)| format!("{how}, Sir."))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(said: &str) -> Option<String> {
        command(said, true).and_then(|args| answer(&args))
    }

    #[test]
    fn the_games_sums_are_worked_out() {
        for (said, line) in [
            ("nether coordinates for 800 and minus 1200", "X 100 and Z minus 150 in the Nether, Sir."),
            ("what's 800 -1201 in the nether", "X 100 and Z minus 151 in the Nether, Sir."),
            ("convert 800 70 -1200 to nether coordinates", "X 100, Y 70 and Z minus 150 in the Nether, Sir."),
            ("overworld coordinates for 100 and minus 150 in the nether", "X 800 and Z minus 1200 in the Overworld, Sir."),
            ("what is 100 200 from the nether in the overworld", "X 800 and Z 1600 in the Overworld, Sir."),
            ("how many stacks is 1000", "15 stacks and 40, Sir."),
            ("convert 2000 blocks to stacks", "31 stacks and 16, Sir."),
            ("whats the best level for diamonds", "Diamonds are most common around Y minus 59, Sir; there are none above 16."),
            ("how many stacks are 640 cobblestone", "10 stacks, Sir."),
            ("wie viele stacks sind 50", "Less than one, 50, Sir."),
            ("how much is 12 stacks", "768, Sir."),
            ("how many chests do i need for 5000 blocks", "3 chests, Sir: that's 78 stacks and 8."),
            ("how many double chests for 100 stacks of cobblestone", "2 double chests, Sir: that's 100 stacks."),
            ("where do i find diamonds", "Diamonds are most common around Y minus 59, Sir; there are none above 16."),
            ("what's the best y level for iron", "Iron is most common around Y 16, Sir, and high in the mountains around 232."),
            ("at what height do diamonds spawn", "Diamonds are most common around Y minus 59, Sir; there are none above 16."),
            ("what level is best for ancient debris", "Ancient debris is in the Nether, Sir, most common around Y 15."),
            ("auf welcher höhe finde ich diamanten", "Diamonds are most common around Y minus 59, Sir; there are none above 16."),
            ("how do i brew a potion of strength", "Nether wart, then blaze powder, Sir."),
            ("how do i make an invisibility potion", "Nether wart, a golden carrot, then a fermented spider eye, Sir."),
            ("wie braue ich einen trank der stärke", "Nether wart, then blaze powder, Sir."),
        ] {
            assert_eq!(told(said).as_deref(), Some(line), "{said}");
        }
    }

    #[test]
    fn what_is_not_of_the_game_stays_out() {
        for said in ["where do i find diamonds", "what level is best for iron", "how do i brew a potion of strength"] {
            assert_eq!(command(said, false), None, "{said}");
        }
        for said in ["where do i find my keys", "where can i get coffee", "how do i brew coffee", "tell me about the nether", "how many stacks of plates are there", "where do i find gold medal winners", "how many chests are there", "what is the best level"] {
            assert_eq!(command(said, true), None, "{said}");
        }
    }
}
