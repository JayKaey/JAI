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

/// What a player asks again and again: how to do what, with what. The first names belong to no other game, so
/// they need no "in Minecraft"; the second do.
const KNOW: &[(&str, &[&str], &[&str], &str)] = &[
    ("beat", &["ender dragon", "enderdragon", "enderdrache", "enderdrachen"], &["dragon", "drachen"], "Shoot the crystals on the towers first, Sir: they heal the dragon. Then hit it whenever it lands on the portal in the middle. Slow falling potions and a water bucket save you from falls."),
    ("beat", &["wither"], &[], "Fight it deep underground in a narrow tunnel, Sir, so it can't fly off. Below half its health arrows no longer hurt it: take a sword with Smite, and milk against the withering."),
    ("beat", &["elder guardian", "elder guardians", "großen wächter"], &["guardian", "guardians", "wächter"], "Drink water breathing and go in close with a good sword, Sir. Three of them guard every monument, and milk ends their mining fatigue for a while."),
    ("beat", &[], &["warden"], "Better not at all, Sir. Sneak, throw something to send it the wrong way, and leave: all it drops is a sculk catalyst."),
    ("beat", &["endermen", "enderman"], &[], "Stand under a roof two blocks high, Sir: they are too tall to follow. Water hurts them, arrows never hit."),
    ("beat", &[], &["blaze", "blazes", "lohe", "lohen"], "Drink fire resistance, Sir: then their fireballs do nothing. Snowballs hurt them, too."),
    ("beat", &[], &["creeper", "creepers"], "Hit it and step back before it swells, Sir. A raised shield takes the whole blast, and creepers keep away from cats."),
    ("beat", &[], &["ghast", "ghasts"], "Hit its fireball back at it, Sir, or take a bow: two arrows are enough."),
    ("find", &["end portal", "endportal"], &["stronghold", "strongholds", "end"], "Throw eyes of ender, Sir, and follow them: where they sink into the ground, the stronghold is below you. Keep twelve for the portal."),
    ("find", &["nether fortress", "nether fortresses", "netherfestung"], &["fortress", "fortresses", "festung"], "Walk the Nether in one direction for a few hundred blocks, Sir, and look for long bridges of dark brick, often across the lava."),
    ("find", &["bastion remnant", "bastion remnants"], &["bastion", "bastions"], "In every part of the Nether but the basalt deltas, Sir. Wear something golden, so the piglins leave you alone; the brutes won't."),
    ("find", &["ancient city", "ancient cities", "antike stadt"], &[], "Under high mountains, Sir, in the deep dark around Y minus 51. Sneak there, or the warden comes."),
    ("find", &["trial chamber", "trial chambers"], &[], "Between Y minus 40 and minus 20, Sir, almost anywhere. A cartographer sells a map to one."),
    ("find", &["woodland mansion", "woodland mansions", "waldanwesen"], &["mansion", "mansions"], "In dark forests, Sir, often thousands of blocks away. A cartographer sells a map to one."),
    ("find", &["ocean monument", "ocean monuments", "ozeanmonument"], &["monument"], "In deep oceans, Sir. A cartographer sells a map to one."),
    ("find", &["elytra", "elytras"], &[], "In the ships beside the End cities, Sir. After the dragon, go through the small gateway and search the outer islands."),
    ("find", &["shulker shell", "shulker shells", "shulkers"], &[], "From the shulkers in the End cities, Sir, on the outer islands of the End."),
    ("find", &["nether wart", "nether warts", "netherwarzen"], &[], "By the stairs in nether fortresses, Sir. One piece is enough: it grows on soul sand."),
    ("find", &["blaze rod", "blaze rods", "lohenruten"], &["blaze", "blazes", "lohen"], "From blazes, Sir, at the spawners in a nether fortress."),
    ("find", &["ender pearl", "ender pearls", "enderperlen"], &[], "From endermen, Sir: most of them are in the warped forest of the Nether. Piglins trade them for gold, too."),
    ("find", &["wither skull", "wither skulls", "wither skeleton skull", "wither skeleton skulls"], &[], "From wither skeletons in nether fortresses, Sir. Few of them drop one, so take a sword with Looting."),
    ("find", &["heart of the sea", "herz des meeres"], &[], "In buried treasure, Sir. The maps to it lie in shipwrecks and ocean ruins."),
    ("find", &["totem of undying", "totem der unsterblichkeit"], &["totem"], "From evokers, Sir, in woodland mansions and in raids."),
    ("find", &["netherite upgrade", "netherite template", "netherite upgrade template"], &["smithing template"], "In bastions, Sir, surely in the treasure room. Seven diamonds and a block of netherrack make a second one of it."),
    ("find", &[], &["slime", "slimes", "slime balls", "slime ball", "slimeballs", "slimeball", "schleim"], "In swamps at night, Sir, most of all at full moon, and in some chunks below Y 40."),
    ("find", &[], &["trident", "dreizack"], "From drowned who carry one, Sir. Looting raises the chance."),
    ("find", &[], &["mending"], "From a librarian, Sir: put a lectern beside a villager without work, and break and place it again until the book is on offer."),
    ("find", &[], &["sponge", "sponges", "schwämme"], "From elder guardians, Sir, and in some rooms of ocean monuments."),
    ("find", &["nether"], &[], "Build a frame of obsidian four wide and five high, Sir, and light it with flint and steel. The corners may stay empty."),
    ("find", &["netherite", "netherite ingot", "netherite ingots", "netherit"], &[], "Ancient debris lies deep in the Nether, Sir, most of it at height 15. Four scraps of it from the furnace and four gold ingots make one ingot."),
    ("find", &["obsidian"], &[], "Pour water over still lava, Sir, and mine it with a diamond pickaxe."),
    ("find", &[], &["saddle", "saddles", "sattel"], "In the chests of dungeons, nether fortresses and villages, Sir, by fishing, or from a master leatherworker."),
    ("find", &[], &["beacon", "beacons"], "Five glass, three obsidian and a nether star, Sir. The star comes from the Wither."),
    ("find", &[], &["experience", "experience fast", "xp", "xp fast", "erfahrung"], "A mob farm is the quickest, Sir. Trading with villagers, smelting and nether quartz give plenty as well."),
    ("count", &["nether portal", "netherportal"], &["portal"], "Ten blocks, Sir, or fourteen with the corners."),
    ("make", &["nether portal", "netherportal"], &["portal"], "A frame of obsidian four wide and five high, Sir, lit with flint and steel. The corners may stay empty."),
    ("light", &["nether portal", "netherportal"], &["portal"], "With flint and steel, Sir, or a fire charge."),
    ("light", &[], &["beacon"], "On a pyramid of iron, gold, emerald, diamond or netherite blocks, Sir: nine for the smallest, 164 for the largest, with open sky above. Then give it an ingot or a gem."),
    ("tame", &[], &["wolf", "wolves", "dog", "dogs", "hund", "wölfe"], "With bones, Sir. Keep giving them until you see hearts."),
    ("tame", &[], &["cat", "cats", "katze", "katzen"], "With raw cod or salmon, Sir. Stand still and let it come to you."),
    ("tame", &[], &["parrot", "parrots", "papagei"], "With seeds, Sir. Never with cookies: they kill it."),
    ("tame", &[], &["horse", "horses", "donkey", "donkeys", "llama", "llamas", "pferd", "pferde"], "Mount it again and again until you see hearts, Sir."),
    ("tame", &[], &["fox", "foxes", "fuchs"], "A fox can't be tamed, Sir. But feed two of them sweet berries: their cub trusts you."),
    ("breed", &[], &["villager", "villagers", "dorfbewohner"], "They need a free bed and food, Sir: three loaves of bread each, or twelve carrots or potatoes."),
    ("breed", &[], &["cow", "cows", "sheep", "goats", "mooshrooms", "kühe", "schafe", "ziegen"], "With wheat, Sir, one for each of the two."),
    ("breed", &[], &["pig", "pigs", "schweine", "rabbits", "hasen"], "With carrots, Sir, one for each of the two."),
    ("breed", &[], &["chicken", "chickens", "hühner"], "With seeds, Sir, one for each of the two."),
    ("breed", &[], &["horse", "horses", "donkeys", "pferde"], "With golden apples or golden carrots, Sir, once both are tame."),
    ("breed", &[], &["wolf", "wolves", "dogs", "wölfe", "hunde"], "With any meat, Sir, once both are tame and healthy."),
    ("breed", &[], &["axolotls", "axolotl"], "With buckets of tropical fish, Sir, one for each of the two."),
    ("breed", &[], &["bees", "bee", "bienen"], "With any flower, Sir, one for each of the two."),
    ("breed", &[], &["turtles", "turtle", "schildkröten"], "With seagrass, Sir. They lay their eggs on the beach they come from."),
    ("cure", &["zombie villager", "zombie villagers", "zombiedorfbewohner"], &[], "Throw a splash potion of weakness at it and feed it a golden apple, Sir. It takes a few minutes; keep it out of the sun."),
];

fn know_how(s: &str, ours: bool) -> Option<Value> {
    static ASKED: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:(?:how (?:do|can|should|would) (?:i|you|we)(?: best| easily)?|how to|what do (?:i|you|we) need to|whats the (?:best|easiest) way to|where (?:do|can) (?:i|you|we)) (?P<do>beat|kill|defeat|fight|slay|survive|win against|find|get to|get|locate|reach|tame|breed|cure|heal|make|build|light|open|activate|power)",
            r"|(?P<count>how (?:much|many)(?: blocks of| blocks)?(?: obsidian)? do (?:i|you|we) need for|wie ?viel obsidian brauche ich für)|(?P<make>what do (?:i|you|we) need for|how big is|was brauche ich für|wie groß ist)|wie (?:komme|kommt) (?:ich|man) (?:in|ins|zu|zum|zur)",
            r"|(?:wie|wo) (?P<tu>besiege|besiegt|töte|tötet|bekämpfe|finde|findet|bekomme|bekommt|kriege|zähme|zähmt|züchte|vermehre|heile|baue|baut|aktiviere) (?:ich|man)|(?P<is>where (?:is|are)|wo (?:ist|sind)))",
            r" (?:an? |the |some |ein(?:en?)? |den |die |das )?(?P<what>[\p{L} ]+?)$",
        ))
    });
    let c = ASKED.captures(s)?;
    let way = match c.name("do").or(c.name("tu")).map_or("find", |m| m.as_str()) {
        "beat" | "kill" | "defeat" | "fight" | "slay" | "survive" | "win against" | "besiege" | "besiegt" | "töte" | "tötet" | "bekämpfe" => "beat",
        "tame" | "zähme" | "zähmt" => "tame",
        "breed" | "züchte" | "vermehre" => "breed",
        "cure" | "heal" | "heile" => "cure",
        "make" | "build" | "baue" | "baut" => "make",
        "light" | "open" | "activate" | "power" | "aktiviere" => "light",
        _ if c.name("count").is_some() => "count",
        _ if c.name("make").is_some() => "make",
        _ => "find",
    };
    let what = &c["what"];
    let known = |way: &str| KNOW.iter().position(|(how, alone, with, _)| *how == way && (alone.contains(&what) || ours && with.contains(&what)));
    // ("How do I get a nether portal?" is how to build one.)
    let at = known(way).or_else(|| if way == "find" { known("make") } else { None })?;
    Some(json!({"action": "craft", "know": at}))
}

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
            r"^(?:(?:where|how) (?:do|can|should) (?:i|you|we) (?:find|mine|get|look for) (?P<a>.+)",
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
    if let Some(known) = know_how(s, ours) {
        return Some(known);
    }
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
    if let Some(at) = args["know"].as_u64() {
        return KNOW.get(at as usize).map(|(.., line)| line.to_string());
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

    /// "How do I beat the Ender Dragon?" was answered by the language model: it was "a concept of destruction".
    #[test]
    fn what_a_player_asks_again_and_again_is_known() {
        let alone = |said: &str| command(said, false).and_then(|args| answer(&args));
        for (said, begins) in [
            ("how do i beat the ender dragon", "Shoot the crystals"), ("wie besiege ich den enderdrachen", "Shoot the crystals"), ("where do i find an ancient city", "Under high mountains"),
            ("how do i get an elytra", "In the ships"), ("how do i make a nether portal", "A frame of obsidian"), ("how do i get a nether portal", "A frame of obsidian"), ("what do i need for a nether portal", "A frame of obsidian"), ("wie baue ich ein netherportal", "A frame of obsidian"),
            ("how do i get to the nether", "Build a frame"), ("wie komme ich in den nether", "Build a frame"), ("how do i get netherite", "Ancient debris"), ("how do i get obsidian", "Pour water"), ("how many obsidian do i need for a nether portal", "Ten blocks"), ("how do i find a nether fortress", "Walk the Nether"),
            ("how can i cure a zombie villager", "Throw a splash potion"), ("whats the best way to kill the wither", "Fight it deep"),
        ] {
            assert!(alone(said).is_some_and(|line| line.starts_with(begins)), "{said}: {:?}", alone(said));
        }
        for (said, begins) in [
            ("how do i tame a cat", "With raw cod"), ("how do i breed villagers", "They need a free bed"), ("how do i get to the end", "Throw eyes of ender"), ("how do i get a saddle", "In the chests"),
            ("how do i find diamonds", "Diamonds are"), ("how do i activate a beacon", "On a pyramid"), ("where is the stronghold", "Throw eyes"),
        ] {
            assert!(told(said).is_some_and(|line| line.starts_with(begins)), "{said}: {:?}", told(said));
            assert_eq!(alone(said), None, "{said}: only of the game");
        }
        for said in ["how do i kill a process", "where is my phone", "how do i make a beacon", "how do i get to the station", "how do i open the door"] {
            assert_eq!(know_how(said, true), None, "{said}");
        }
        for (_, alone, with, line) in KNOW {
            assert!(!(alone.is_empty() && with.is_empty()) && line.contains("Sir") && line.ends_with('.') && line.len() < 220, "{line}");
        }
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
