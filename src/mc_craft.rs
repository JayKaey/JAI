//! What Sir's own Minecraft knows, asked while he plays: a recipe, what an amount takes down to the raw material,
//! what a thing is good for, which enchantments go on it; and the game's sums (`mc_sums`).
//!
//! The recipes and the names, English and German, are read from the installed game when he asks: the profile
//! played last, with the recipes of its mods. They are kept for ten minutes and forgotten again. Nothing is
//! downloaded, and the running game is not touched.

use crate::briefing::join_and;
use crate::kit::say;
use crate::mc_assets::{jars, Image, Zip};
use crate::pattern::{re, Regex};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

// --------------------------------------------------------------------------- sentences ----

/// What is asked of the game. Outside it (`playing`) only a sentence that names it is one of these.
pub fn command(s: &str, playing: bool) -> Option<Value> {
    static NAMED: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:in|for) mine ?craft,? |,? (?:in|for) (?:my )?mine ?craft$"));
    static CRAFT: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:how (?:do|can|would) (?:i|you|we) (?:craft|make|create|smelt)|how to (?:craft|make|create|smelt)|(?:what(?:'?s| is) |show me |give me )?(?:the )?(?:crafting )?recipe (?:for|of)",
            r"|(?:what|which)(?: materials| ingredients)?(?: do i need| i need| are needed| does it take)(?: for| to (?:craft|make|build))|how many (?P<part>[\p{L} ]+?) do i need (?:for|to (?:craft|make|build))",
            r"|wie (?:crafte|craftet|mache|macht|baue|baut) (?:ich|man)|(?:zeig mir )?(?:das )?(?:crafting-?)?rezept (?:für|von)|was (?:brauche ich|braucht man) (?:für|um))",
            r" (?P<item>.+?)(?: zu (?:craften|machen|bauen))?$",
        ))
    });
    static USES: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:what (?:all )?(?:can|could) (?:i|you|we) (?:craft|make|build) (?:with|out of|from|using) (?P<a>.+)|was kann (?:ich|man) (?:alles )?(?:aus|mit) (?P<b>.+?) (?:alles )?(?:craften|machen|bauen|herstellen))$")
    });
    static ON: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:(?:what|which) (?:are the )?(?:best |possible )?enchantments (?:can i put|can i get|can go|go|goes|are there|work|fit|are possible|do i need|should i put)?(?: ?(?:on|for|with))+ (?P<a>.+)",
            r"|how (?:do|can|should) i enchant (?P<c>.+)|welche verzauberungen (?:gehen auf|gibt es für|passen auf|kann ich auf) (?P<b>.+?)(?: machen| packen| tun)?)$",
        ))
    });
    static LEVEL: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:what(?:'?s| is) the )?(?:max|maximum|highest)(?: possible)? level (?:of|for) (?P<a>.+)$|^how high (?:does|can) (?P<b>.+?) go$"));
    static BOTH: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:does|do|can|will|is|are|geht|gehen|passt|passen) (?:i (?:put|combine|have) )?(?P<a>.+?) (?:(?:go|work|be combined|compatible|combine|fit)(?: together)? with|and|with|mit|und) (?P<b>.+?)(?: (?:go|work|fit)(?: well)? together| on the same .+| together| zusammen)?$"));

    let named = NAMED.is_match(s) || ["crafting recipe", "crafting rezept", "crafting-rezept"].iter().any(|words| s.contains(words));
    let s = crate::calc::as_digits(&NAMED.replace_all(s, ""));
    let s = s.trim();
    if let Some(sum) = crate::mc_sums::command(s, named || playing) {
        return Some(sum);
    }
    // ("How do I craft a hopper?" asked at the desk: nobody crafts one anywhere else.)
    static CRAFTED: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:how (?:do|can|would) (?:i|you|we) craft|how to craft|wie (?:crafte|craftet) (?:ich|man)) (.+)$"));
    // (By its very name: a letter is no lectern.)
    let in_it = |item: &str| {
        let said = key(item.trim_end_matches('s'));
        book().is_ok_and(|book| book.find(item).is_some_and(|id| book.said.iter().any(|(name, of)| of == id && name.contains(&said))))
    };
    let named = named || CRAFTED.captures(s).is_some_and(|c| in_it(&amount(&c[1]).1));
    if !(named || playing) {
        return None;
    }
    let any = |c: &regex::Captures, names: &[&str]| names.iter().find_map(|n| c.name(n)).map(|m| m.as_str().trim().to_string());
    if let Some(on) = ON.captures(s).and_then(|c| any(&c, &["a", "b", "c"])) {
        return Some(json!({"action": "craft", "enchant": bare(&on)}));
    }
    if let Some(of) = LEVEL.captures(s).and_then(|c| any(&c, &["a", "b"])).filter(|of| an_enchantment(of)) {
        return Some(json!({"action": "craft", "level": of}));
    }
    if let Some((a, b)) = BOTH.captures(s).and_then(|c| Some((any(&c, &["a"])?, any(&c, &["b"])?))).filter(|(a, b)| an_enchantment(a) && an_enchantment(b)) {
        return Some(json!({"action": "craft", "both": [a, b]}));
    }
    if let Some(of) = USES.captures(s).and_then(|c| any(&c, &["a", "b"])) {
        return Some(json!({"action": "craft", "uses": bare(&of)}));
    }
    let c = CRAFT.captures(s)?;
    let (count, item) = amount(&c["item"]);
    // ("How do I make a cake?" said beside the game may be about a real one; an amount of something is not.)
    let of_the_game = named || count.is_some_and(|n| n > 1) || ["craft", "smelt", "recipe", "rezept"].iter().any(|word| s.contains(word));
    let one_thing = !item.is_empty() && item.split(' ').count() <= 6 && !item.split(' ').any(|w| matches!(w, "for" | "to" | "in" | "from" | "without" | "me" | "you" | "für" | "zu"));
    if !of_the_game || !one_thing {
        return None;
    }
    let mut args = json!({"action": "craft", "item": item});
    if let Some(n) = count.filter(|n| *n > 1) {
        args["count"] = json!(n);
    }
    if let Some(part) = c.name("part") {
        args["part"] = json!(bare(part.as_str()));
    }
    Some(args)
}

/// Without its article.
fn bare(said: &str) -> String {
    static ARTICLE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:an?|the|some|my|one|1|ein|eine|einen|einem|einer|das|die|der|den|dem|mein|meine|meinen|meinem|meiner) "));
    ARTICLE.replace(said.trim(), "").trim().to_string()
}

/// "64 hoppers", "a stack of torches", "2 stacks rails", "half a stack of rails".
fn amount(said: &str) -> (Option<u64>, String) {
    static MANY: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:(?P<half>half a|einen halben)|(?P<n>\d{1,7})|an?|einen?) )?(?P<stack>stacks? (?:of )?)?(?P<what>.+)$"));
    let Some(c) = MANY.captures(said.trim()) else { return (None, bare(said)) };
    let each = if c.name("stack").is_some() { 64 } else { 1 };
    let n = c.name("n").and_then(|n| n.as_str().parse::<u64>().ok());
    let count = if c.name("half").is_some() && each == 64 { Some(32) } else { n.map(|n| n * each).or((each == 64).then_some(64)) };
    (count, bare(&c["what"]))
}

/// The enchantments by name, so that "does this go with that?" is only taken for a question of the game when it is one.
fn an_enchantment(said: &str) -> bool {
    const NAMES: &[&str] = &[
        "aqua affinity", "bane of arthropods", "blast protection", "breach", "channeling", "curse of binding", "curse of vanishing", "density", "depth strider", "efficiency", "feather falling",
        "fire aspect", "fire protection", "flame", "fortune", "frost walker", "impaling", "infinity", "knockback", "looting", "loyalty", "luck of the sea", "lure", "mending", "multishot", "piercing", "power",
        "projectile protection", "protection", "punch", "quick charge", "respiration", "riptide", "sharpness", "silk touch", "smite", "soul speed", "sweeping edge", "swift sneak", "thorns", "unbreaking", "wind burst",
        "schärfe", "schutz", "haltbarkeit", "reparatur", "glück", "behutsamkeit", "effizienz", "unendlichkeit", "plünderung", "bann", "stärke", "schlag",
    ];
    NAMES.contains(&said)
}

// ------------------------------------------------------------------------------ the book ----

/// One way to get a thing. A slot is the choices for it: an item's id or a tag ("#minecraft:planks").
#[derive(Clone, Debug, PartialEq)]
pub struct Recipe {
    /// "crafting", "smelting", "stonecutting", a mod's machine.
    by: String,
    /// Its file bears the thing's own name: the usual way.
    own: bool,
    count: u32,
    /// The columns of the pattern; 0: the things lie in any order.
    width: usize,
    cells: Vec<Option<(Vec<String>, u32)>>,
}

struct Enchantment {
    max: u64,
    on: Vec<String>,
    against: Vec<String>,
}

#[derive(Default)]
struct Book {
    version: String,
    /// English names by id, and the ids by what is said (either language, letters alone).
    names: HashMap<String, String>,
    said: HashMap<String, String>,
    recipes: HashMap<String, Vec<Recipe>>,
    tags: HashMap<String, Vec<String>>,
    sets: HashMap<String, Vec<String>>,
    enchantments: HashMap<String, Enchantment>,
    /// The archive a namespace's pictures lie in.
    home: HashMap<String, PathBuf>,
}

/// "stick" is "minecraft:stick", "#planks" is "#minecraft:planks".
fn full(id: &str) -> String {
    let (tag, id) = id.strip_prefix('#').map_or(("", id), |id| ("#", id));
    if id.contains(':') { format!("{tag}{id}") } else { format!("{tag}minecraft:{id}") }
}

/// The choices a recipe names for one slot, in any of the ways the versions and the mods write them.
fn refs(v: &Value) -> Vec<String> {
    match v {
        Value::String(id) => vec![full(id)],
        Value::Array(all) => all.iter().flat_map(refs).collect(),
        Value::Object(o) => match o.get("tag").and_then(Value::as_str) {
            Some(tag) => vec![format!("#{}", full(tag))],
            None => ["item", "id", "items", "children", "base", "ingredient", "ingredients"].iter().find_map(|key| o.get(*key)).map(refs).unwrap_or_default(),
        },
        _ => Vec::new(),
    }
}

/// `file`: its name in the recipe folder, without the ending.
fn recipe(file: &str, data: &Value) -> Option<(String, Recipe)> {
    let find = |keys: &[&str]| keys.iter().map(|key| &data[*key]).find(|v| !v.is_null());
    let number = |v: &Value| ["count", "amount"].iter().find_map(|key| v[*key].as_u64());
    let one = |v: &Value| Some((refs(v), number(v).unwrap_or(1) as u32)).filter(|(any, _)| !any.is_empty());
    let kind = data["type"].as_str()?.rsplit([':', '/']).next()?;
    let result = find(&["result", "results", "output", "outputs"])?;
    let result = result.as_array().map_or(result, |all| all.first().unwrap_or(&Value::Null));
    let makes = refs(result).into_iter().next().filter(|id| !id.starts_with('#'))?;
    let count = number(result).or_else(|| number(data)).unwrap_or(1).clamp(1, 1728) as u32;
    let (width, cells) = if let Some(rows) = data["pattern"].as_array() {
        let rows: Vec<Vec<char>> = rows.iter().filter_map(Value::as_str).map(|row| row.chars().collect()).collect();
        let width = rows.iter().map(Vec::len).max().filter(|width| (1..=9).contains(width) && rows.len() <= 9)?;
        let mut cells = Vec::new();
        for row in &rows {
            for at in 0..width {
                let c = row.get(at).copied().unwrap_or(' ');
                cells.push(if c == ' ' { None } else { Some(one(&data["key"][c.to_string()])?) });
            }
        }
        (width, cells)
    } else if kind.starts_with("smithing") {
        (0, [&data["template"], &data["base"], &data["addition"]].into_iter().filter(|v| !v.is_null()).map(|v| one(v).map(Some)).collect::<Option<Vec<_>>>()?)
    } else if let Some(all) = find(&["ingredients", "inputs"]).and_then(Value::as_array) {
        (0, all.iter().map(|v| one(v).map(Some)).collect::<Option<Vec<_>>>()?)
    } else {
        (0, vec![Some(one(find(&["ingredient", "input", "ingredients"])?)?)])
    };
    let by = if kind.starts_with("crafting") { "crafting".to_string() } else { kind.replace('_', " ") };
    let own = makes.split(':').nth(1) == file.rsplit('/').next();
    (!cells.is_empty() && cells.iter().any(Option::is_some)).then_some((makes, Recipe { by, own, count, width, cells }))
}

/// A name as it is looked up: its letters and digits alone ("Jack o'Lantern", "Block of Iron").
fn key(name: &str) -> String {
    name.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// The groups that are called by one word, whichever wood or colour it is.
const GROUPS: &[(&str, &str)] = &[("#minecraft:planks", "planks"), ("#minecraft:logs", "logs"), ("#minecraft:logs_that_burn", "logs"), ("#minecraft:wool", "wool"), ("#minecraft:wooden_slabs", "wooden slabs")];

impl Book {
    fn read(folder: &Path, jar: &Path) -> Result<Book, String> {
        let client = Zip::open(jar).map_err(|_| "I couldn't read the installed Minecraft, Sir.")?;
        let mut book = Book { version: version(&client).unwrap_or_else(|| "installed".into()), ..Default::default() };
        book.take_in(&client, jar);
        if let Some(words) = german(jar) {
            book.learn(&words, false);
        }
        let mut mods: Vec<PathBuf> = std::fs::read_dir(folder.join("mods")).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "jar")).collect();
        mods.sort();
        for path in &mods {
            if let Ok(zip) = Zip::open(path) {
                book.take_in(&zip, path);
            }
        }
        book.settle();
        Ok(book)
    }

    fn take_in(&mut self, zip: &Zip, path: &Path) {
        for name in zip.names() {
            let mut parts = name.splitn(4, '/');
            let (Some(tree), Some(space), Some(kind), Some(file)) = (parts.next(), parts.next(), parts.next(), parts.next()) else { continue };
            let read = || serde_json::from_slice::<Value>(&zip.read_limited(name, 4 << 20)?).ok();
            let named = || file.strip_suffix(".json");
            match (tree, kind) {
                ("data", "recipe" | "recipes") => {
                    if let Some((makes, recipe)) = named().and_then(|file| recipe(file, &read()?)) {
                        self.recipes.entry(makes).or_default().push(recipe);
                    }
                }
                ("data", "tags") => {
                    let Some((registry, tag)) = named().and_then(|file| file.split_once('/')) else { continue };
                    let all = match registry {
                        "item" | "items" => &mut self.tags,
                        "enchantment" => &mut self.sets,
                        _ => continue,
                    };
                    if let Some(data) = read() {
                        all.entry(format!("{space}:{tag}")).or_default().extend(refs(&data["values"]));
                    }
                }
                ("data", "enchantment") => {
                    if let (Some(file), Some(data)) = (named(), read()) {
                        self.enchantments.insert(format!("{space}:{file}"), Enchantment { max: data["max_level"].as_u64().unwrap_or(1), on: refs(&data["supported_items"]), against: refs(&data["exclusive_set"]) });
                    }
                }
                ("assets", "lang") if file == "en_us.json" || file == "de_de.json" => {
                    if let Some(words) = read() {
                        self.learn(&words, file == "en_us.json");
                    }
                }
                ("assets", "models") => {
                    self.home.entry(space.to_string()).or_insert_with(|| path.to_path_buf());
                }
                _ => {}
            }
        }
    }

    fn learn(&mut self, words: &Value, english: bool) {
        for (word, name) in words.as_object().into_iter().flatten() {
            let mut parts = word.split('.');
            let (Some(kind @ ("item" | "block" | "enchantment")), Some(space), Some(id), None) = (parts.next(), parts.next(), parts.next(), parts.next()) else { continue };
            let Some(name) = name.as_str().filter(|name| !name.contains(['§', '%'])) else { continue };
            // (An enchantment may be called as a thing is: "Channeling".)
            let id = if kind == "enchantment" { format!("enchantment/{space}:{id}") } else { format!("{space}:{id}") };
            let mark = if kind == "enchantment" { "enchantment " } else { "" };
            self.said.entry(format!("{mark}{}", key(name))).or_insert_with(|| id.clone());
            // (Many are called the same: which template it is stands in the id alone.)
            let name = match name {
                "Smithing Template" | "Banner Pattern" | "Music Disc" => id.split(':').nth(1).unwrap_or(name).split('_').map(crate::pim::capitalise).collect::<Vec<_>>().join(" "),
                _ => name.to_string(),
            };
            // (What lies in the hand is called by its item: "Wheat", not "Wheat Crops".)
            if english && kind == "item" {
                self.names.insert(id, name);
            } else if english {
                self.names.entry(id).or_insert(name);
            }
        }
    }

    /// What names a thing no installed mod has goes, and the ids can be said as well ("iron block").
    fn settle(&mut self) {
        let mut recipes = std::mem::take(&mut self.recipes);
        recipes.retain(|makes, ways| {
            ways.retain(|way| way.cells.iter().flatten().all(|(any, _)| self.first(any).is_some()));
            self.names.contains_key(makes) && !ways.is_empty()
        });
        self.recipes = recipes;
        let mut ids: Vec<&String> = self.names.keys().filter(|id| !id.starts_with("enchantment/")).collect();
        ids.sort_by_key(|id| (!id.starts_with("minecraft:"), id.len()));
        let spoken: Vec<(String, String)> = ids.into_iter().map(|id| (key(id.split(':').nth(1).unwrap_or(id)), id.clone())).collect();
        for (said, id) in spoken {
            self.said.entry(said).or_insert(id);
        }
    }

    fn items<'a>(&'a self, of: &'a str, deep: u8) -> Vec<&'a str> {
        match of.strip_prefix('#') {
            None => self.names.get_key_value(of).map(|(id, _)| id.as_str()).into_iter().collect(),
            Some(tag) if deep < 6 => self.tags.get(tag).into_iter().flatten().flat_map(|of| self.items(of, deep + 1)).collect(),
            Some(_) => Vec::new(),
        }
    }

    /// The one shown of a slot's choices: the game's own before a mod's.
    fn first<'a>(&'a self, any: &'a [String]) -> Option<&'a str> {
        let all: Vec<&str> = any.iter().flat_map(|of| self.items(of, 0)).collect();
        all.iter().find(|id| id.starts_with("minecraft:")).or(all.first()).copied()
    }

    /// What a slot is counted as: a group that has a word of its own, else its first choice.
    fn counted(&self, any: &[String]) -> String {
        match any {
            [only] if GROUPS.iter().any(|(group, _)| group == only) => only.replace("logs_that_burn", "logs"),
            _ => self.first(any).unwrap_or_default().to_string(),
        }
    }

    fn label(&self, id: &str) -> String {
        GROUPS.iter().find(|(group, _)| *group == id).map(|(_, word)| word.to_string()).or_else(|| self.names.get(id).map(|name| in_a_sentence(name))).unwrap_or_default()
    }

    /// The thing he means: by its name in either language, by a part of it ("comparator"), or as it was misheard.
    fn find(&self, said: &str) -> Option<&str> {
        /// What is often said for it.
        const ALSO: &[(&str, &str)] = &[("map", "empty map"), ("daylight sensor", "daylight detector"), ("workbench", "crafting table"), ("enchantment table", "enchanting table"), ("cobble", "cobblestone"), ("firework", "firework rocket"), ("fireworks", "firework rocket"), ("leash", "lead")];
        let said = ALSO.iter().find(|(word, _)| *word == said).map_or(said, |(_, name)| name);
        let singular = |w: &str| w.strip_suffix("ves").map(|w| format!("{w}f")).or_else(|| w.strip_suffix("ies").map(|w| format!("{w}y"))).or_else(|| w.strip_suffix("es").filter(|w| w.ends_with(['h', 'x', 's'])).map(String::from)).or_else(|| w.strip_suffix('s').filter(|w| !w.ends_with('s')).map(String::from)).unwrap_or_else(|| w.to_string());
        let words: Vec<&str> = said.split_whitespace().collect();
        let (last, front) = words.split_last()?;
        let one = format!("{} {}", front.join(" "), singular(last));
        let each = words.iter().map(|w| singular(w)).collect::<Vec<_>>();
        for name in [said.to_string(), one, each.join(" ")] {
            if let Some(id) = self.said.get(&key(&name)) {
                return Some(id);
            }
        }
        // (Of "wool" in all colours the white one.)
        let rank = |id: &str| (!self.recipes.contains_key(id), !id.starts_with("minecraft:"), !id.starts_with("minecraft:white_"), self.names[id].len(), id.to_string());
        let things = || self.names.iter().filter(|(id, _)| !id.starts_with("enchantment/"));
        let part = things().filter(|(_, name)| {
            let has: Vec<String> = name.to_lowercase().split_whitespace().map(singular).collect();
            each.iter().all(|w| has.contains(w))
        });
        if let Some((id, _)) = part.min_by_key(|(id, _)| rank(id)) {
            return Some(id);
        }
        // ("Schwert", "Treppen": German names are one word, "Eisenschwert", "Eichenholztreppe".)
        let end = key(said);
        for end in [end.as_str(), end.strip_suffix('n').unwrap_or_default(), end.strip_suffix("en").unwrap_or_default()].into_iter().filter(|end| end.chars().count() > 2) {
            let named = self.said.iter().filter(|(name, id)| name.ends_with(end) && self.names.contains_key(*id) && !id.starts_with("enchantment/"));
            if let Some((_, id)) = named.min_by_key(|(_, id)| rank(id)) {
                return Some(id);
            }
        }
        let heard = key(&each.join(" "));
        let least = if heard.chars().count() < 5 { return None } else if heard.chars().count() < 9 { 1 } else { 2 };
        let near = self.said.iter().filter(|(name, _)| !name.starts_with("enchantment ")).map(|(name, id)| (strsim::damerau_levenshtein(name, &heard), id)).filter(|(far, id)| *far <= least && self.names.contains_key(*id));
        near.min_by_key(|(far, id)| (*far, rank(id))).map(|(_, id)| id.as_str())
    }

    /// Whether this way only takes a block of the thing apart again (nine ingots of a block of iron).
    fn unpacks(&self, id: &str, way: &Recipe) -> bool {
        let of: Vec<&str> = way.cells.iter().flatten().filter_map(|(any, _)| self.first(any)).collect();
        let only = |other: &str, id: &str| self.recipes.get(other).into_iter().flatten().any(|way| way.by == "crafting" && way.cells.iter().flatten().all(|(any, _)| self.first(any) == Some(id)));
        way.by == "crafting" && of.iter().all(|other| *other == of[0]) && only(of[0], id)
    }

    /// The usual way to get it.
    fn best(&self, id: &str) -> Option<&Recipe> {
        let kind = |way: &Recipe| match way.by.as_str() {
            "crafting" if way.own && !(way.cells.len() == 1 && self.unpacks(id, way)) => 0,
            "crafting" if !self.unpacks(id, way) => 1,
            by if by.starts_with("smithing") => 2,
            "smelting" => 3,
            "crafting" => 7,
            "stonecutting" => 6,
            "blasting" | "smoking" | "campfire cooking" => 5,
            _ => 4,
        };
        // (Raw iron before its ore: that is what one has in the hand. White wool from string, not from black wool and dye.)
        let roundabout = |way: &Recipe| way.cells.iter().flatten().any(|(any, _)| self.first(any).is_some_and(|id| id.ends_with("_ore") || id.ends_with("_dye")));
        self.recipes.get(id)?.iter().min_by_key(|way| (kind(way), roundabout(way)))
    }

    /// What one round of a way takes, the most first.
    fn takes(&self, way: &Recipe) -> Vec<(String, u64)> {
        let mut all: Vec<(String, u64)> = Vec::new();
        for (any, n) in way.cells.iter().flatten() {
            let id = self.counted(any);
            match all.iter_mut().find(|(known, _)| *known == id) {
                Some((_, sum)) => *sum += u64::from(*n),
                None => all.push((id, u64::from(*n))),
            }
        }
        all.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
        all
    }

    /// Adds up what `n` of it take, down to what is found, mined or smelted; what a round makes too many of is used later.
    fn raw(&self, id: &str, n: u64, left: &mut HashMap<String, u64>, sum: &mut Vec<(String, u64)>, inside: &mut Vec<String>) {
        /// Crafted for once, found as a rule.
        const FOUND: &[&str] = &["minecraft:leather", "minecraft:white_wool", "minecraft:string", "minecraft:slime_ball", "minecraft:wheat", "minecraft:bone_meal"];
        let spare = left.entry(id.to_string()).or_default();
        let used = n.min(*spare);
        *spare -= used;
        let n = n - used;
        if n == 0 {
            return;
        }
        let round = match id {
            "#minecraft:planks" => Some((4, vec![("#minecraft:logs".to_string(), 1)])),
            "#minecraft:wooden_slabs" => Some((6, vec![("#minecraft:planks".to_string(), 3)])),
            id if FOUND.contains(&id) || inside.len() > 7 || inside.iter().any(|above| above == id) => None,
            id => self.best(id).filter(|way| way.by == "crafting" && !(way.cells.iter().flatten().count() == 1 && self.unpacks(id, way))).map(|way| (u64::from(way.count), self.takes(way))),
        };
        let Some((makes, takes)) = round else {
            match sum.iter_mut().find(|(known, _)| known == id) {
                Some((_, all)) => *all += n,
                None => sum.push((id.to_string(), n)),
            }
            return;
        };
        let rounds = n.div_ceil(makes);
        *left.entry(id.to_string()).or_default() += rounds * makes - n;
        inside.push(id.to_string());
        for (part, k) in takes {
            self.raw(&part, k * rounds, left, sum, inside);
        }
        inside.pop();
    }

    fn list(&self, all: &[(String, u64)]) -> String {
        join_and(&all.iter().map(|(id, n)| many(*n, &self.label(id))).collect::<Vec<_>>())
    }

    /// What it is used for: the names of the things, the game's own first.
    fn uses(&self, id: &str) -> Vec<String> {
        let made = self.recipes.iter().filter(|(_, ways)| ways.iter().any(|way| way.by != "stonecutting" && way.cells.iter().flatten().any(|(any, _)| any.iter().any(|of| self.items(of, 0).contains(&id)))));
        let all: BTreeSet<(bool, &String)> = made.map(|(makes, _)| (!makes.starts_with("minecraft:"), &self.names[makes])).collect();
        all.into_iter().map(|(_, name)| name.clone()).collect()
    }

    fn enchantment(&self, said: &str) -> Option<(&str, &Enchantment)> {
        let id = self.said.get(&format!("enchantment {}", key(said)))?;
        let (id, data) = self.enchantments.get_key_value(id.strip_prefix("enchantment/")?)?;
        Some((id, data))
    }
}

/// "Block of Iron" within a sentence; "TNT" keeps its capitals.
fn in_a_sentence(name: &str) -> String {
    name.split(' ').map(|w| if w.len() > 1 && w.chars().all(char::is_uppercase) { w.to_string() } else { w.to_lowercase() }).collect::<Vec<_>>().join(" ")
}

/// "5 iron ingots", "1 chest", "3 cobblestone".
pub(crate) fn many(n: u64, name: &str) -> String {
    const MASS: &[&str] = &[
        "dust", "leather", "wood", "ice", "snow", "wheat", "string", "paper", "sand", "coal", "charcoal", "sugar", "powder", "wool", "gravel", "cobblestone", "stone", "dirt", "glass", "obsidian", "quartz", "flint", "clay",
        "netherrack", "granite", "diorite", "andesite", "deepslate", "basalt", "bamboo", "gunpowder", "tuff", "lazuli", "kelp", "iron", "gold", "copper", "redstone", "glowstone", "blackstone", "calcite", "steel", "cream", "hide", "meal", "wart", "moss", "honeycomb", "bread", "beef", "mutton", "terracotta", "concrete", "prismarine", "armor", "grass", "TNT",
    ];
    let (head, tail) = name.split_once(" of ").map_or((name, ""), |(head, _)| (head, &name[head.len()..]));
    let last = head.rsplit(' ').next().unwrap_or(head);
    if n == 1 && matches!(last, "logs" | "planks" | "slabs") {
        return format!("1 {}", &name[..name.len() - 1]);
    }
    if n == 1 || last.ends_with('s') || tail.is_empty() && MASS.contains(&last) {
        return format!("{n} {name}");
    }
    let plural = match head {
        h if h.ends_with("shelf") => format!("{}ves", &h[..h.len() - 1]),
        h if h.ends_with(['x']) || h.ends_with("ch") || h.ends_with("sh") => format!("{h}es"),
        h if h.ends_with('y') && !h.ends_with("ay") && !h.ends_with("ey") => format!("{}ies", &h[..h.len() - 1]),
        h => format!("{h}s"),
    };
    format!("{n} {plural}{tail}")
}

/// "A hopper", "An observer", "Rails".
fn a(name: &str) -> String {
    let last = name.rsplit(' ').next().unwrap_or(name);
    let article = if last.ends_with('s') && !last.ends_with("ss") || many(2, name) == format!("2 {name}") { "" } else if name.starts_with(['a', 'e', 'i', 'o', 'u']) { "An " } else { "A " };
    crate::pim::capitalise(&format!("{article}{name}"))
}

pub(crate) fn version(client: &Zip) -> Option<String> {
    let about: Value = serde_json::from_slice(&client.read_limited("version.json", 64 << 10)?).ok()?;
    about["id"].as_str().filter(|id| id.len() <= 40).map(String::from)
}

/// The game's German words: they lie in the launcher's store beside the clients, under their checksum.
fn german(jar: &Path) -> Option<Value> {
    let store = jar.ancestors().map(|dir| dir.join("assets")).find(|dir| dir.join("indexes").is_dir())?;
    let mut lists: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(store.join("indexes")).ok()?.flatten().filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path()))).collect();
    lists.sort();
    let read = |path: &Path| serde_json::from_slice::<Value>(&std::fs::read(path).ok()?).ok();
    lists.iter().rev().find_map(|(_, list)| {
        let list = read(list)?;
        let hash = list["objects"]["minecraft/lang/de_de.json"]["hash"].as_str()?;
        read(&store.join("objects").join(hash.get(..2)?).join(hash))
    })
}

/// The folder of the profile played last, and the client it runs: its log names the version.
pub(crate) fn played() -> Option<(PathBuf, PathBuf)> {
    let jars = jars();
    let logs = crate::minecraft_doctor::instance_roots_from("").into_iter().map(|root| root.join("logs/latest.log"));
    let Some((_, log)) = logs.filter_map(|log| Some((log.metadata().ok()?.modified().ok()?, log))).max() else {
        return jars.first().map(|jar| (jar.with_extension(""), jar.clone()));
    };
    let mut head = Vec::new();
    let _ = std::fs::File::open(&log).ok()?.take(64 << 10).read_to_end(&mut head);
    let head = String::from_utf8_lossy(&head);
    let words: std::collections::HashSet<&str> = head.split(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))).map(|w| w.trim_matches('.')).collect();
    let jar = jars.iter().find(|jar| Zip::open(jar).ok().and_then(|zip| version(&zip)).is_some_and(|id| words.contains(id.as_str()))).or(jars.first())?;
    Some((log.parent()?.parent()?.to_path_buf(), jar.clone()))
}

static BOOK: Mutex<Option<(PathBuf, Arc<Book>, Instant)>> = Mutex::new(None);
const KEEP: Duration = Duration::from_secs(600);

fn book() -> Result<Arc<Book>, String> {
    let (folder, jar) = played().ok_or("I need an installed Minecraft to read that from, Sir.")?;
    let mut held = BOOK.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, book, used)) = held.as_mut().filter(|(of, ..)| *of == folder) {
        *used = Instant::now();
        return Ok(book.clone());
    }
    let first = held.is_none();
    let book = Arc::new(Book::read(&folder, &jar)?);
    *held = Some((folder, book.clone(), Instant::now()));
    if let (true, Ok(runtime)) = (first, tokio::runtime::Handle::try_current()) {
        runtime.spawn(async {
            loop {
                tokio::time::sleep(KEEP).await;
                let mut held = BOOK.lock().unwrap_or_else(|e| e.into_inner());
                if held.as_ref().is_none_or(|(.., used)| used.elapsed() >= KEEP) {
                    *held = None;
                    return;
                }
            }
        });
    }
    Ok(book)
}

// ------------------------------------------------------------------------------- answers ----

/// A thing in the window's grid.
pub struct Thing {
    pub name: String,
    pub count: u32,
    pub picture: Option<Image>,
}

/// The recipe the window shows.
pub struct Shown {
    pub title: String,
    pub by: String,
    pub any_order: bool,
    pub columns: usize,
    pub cells: Vec<Option<Thing>>,
    pub makes: Thing,
    /// "IRON INGOT", "320".
    pub takes: Vec<(String, u64)>,
    pub raw: Vec<(String, u64)>,
    pub version: String,
    pub opened: Instant,
}

static OPEN: Mutex<Option<Arc<Shown>>> = Mutex::new(None);

pub fn shown() -> Option<Arc<Shown>> {
    OPEN.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

pub fn close() {
    *OPEN.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn page(book: &Book, id: &str, way: &Recipe, takes: &[(String, u64)], raw: &[(String, u64)], count: u32) -> Shown {
    let shelf = crate::mc_items::Shelf::new(&book.home);
    let thing = |id: &str, count: u32| Thing { name: book.names.get(id).cloned().unwrap_or_default(), count, picture: shelf.picture(id) };
    let cells: Vec<Option<Thing>> = way.cells.iter().map(|cell| cell.as_ref().and_then(|(any, n)| Some(thing(book.first(any)?, *n)))).collect();
    let rows = |all: &[(String, u64)]| all.iter().map(|(id, n)| (book.label(id), *n)).collect();
    let columns = if way.width > 0 { way.width } else { cells.len().min(3) };
    Shown { title: book.names[id].clone(), by: way.by.clone(), any_order: way.width == 0 && way.by == "crafting", columns, cells, makes: thing(id, count), takes: rows(takes), raw: rows(raw), version: book.version.clone(), opened: Instant::now() }
}

/// The answer in words, and the way it tells of with what it takes.
fn told<'a>(book: &'a Book, id: &str, count: Option<u64>) -> (String, Option<(&'a Recipe, Vec<(String, u64)>, Vec<(String, u64)>)>) {
    let name = book.label(id);
    let Some(way) = book.best(id) else { return (format!("{} can't be crafted, Sir.", a(&name)), None) };
    let rounds = count.map_or(1, |n| n.div_ceil(u64::from(way.count)));
    let takes: Vec<(String, u64)> = book.takes(way).into_iter().map(|(part, n)| (part, n * rounds)).collect();
    let (mut raw, mut left) = (Vec::new(), HashMap::new());
    if way.by == "crafting" {
        for (part, n) in &takes {
            book.raw(part, *n, &mut left, &mut raw, &mut vec![id.to_string()]);
        }
        raw.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    }
    let same = |a: &[(String, u64)], b: &[(String, u64)]| a.len() == b.len() && a.iter().all(|part| b.contains(part));
    if same(&raw, &takes) {
        raw.clear();
    }
    let needed = book.list(&takes);
    let subject = count.map_or_else(|| a(&name), |n| many(n, &name));
    let several = count.is_some_and(|n| n > 1) || !(subject.starts_with("A ") || subject.starts_with("An ")) && name.ends_with('s') && !name.ends_with("ss");
    let mut line = match way.by.as_str() {
        "crafting" => format!("{subject} {} {needed}, Sir", if several { "take" } else { "takes" }),
        by if by.starts_with("smithing") => format!("{subject} {} made at the smithing table, Sir, from {needed}", if several { "are" } else { "is" }),
        by => format!("{subject} {} from {by} {needed}, Sir", if several { "come" } else { "comes" }),
    };
    if way.count > 1 && count.is_none() {
        line += &format!(", and you get {}", way.count);
    }
    line.push('.');
    if count.is_some() && !raw.is_empty() {
        line += &format!(" From scratch that's {}.", book.list(&raw));
    }
    (line, Some((way, takes, raw)))
}

fn answer(book: &Book, args: &Value) -> Result<String, String> {
    let unknown = |said: &str| format!("I don't find \"{said}\" in your Minecraft {}, Sir.", book.version);
    let named = |of: &str| book.find(of).ok_or_else(|| unknown(of));
    if let Some(of) = args["uses"].as_str() {
        // ("Copper" is its ingot, "Kupfer" its "Kupferbarren".)
        let id = match [format!("{of} ingot"), format!("{of}barren")].iter().find_map(|name| book.said.get(&key(name))) {
            Some(id) => id.as_str(),
            None => named(of)?,
        };
        let (name, all) = (book.label(id), book.uses(id));
        if all.is_empty() {
            return Ok(say("", format!("Nothing is crafted from {}, Sir.", name)));
        }
        let few: Vec<String> = all.iter().take(if all.len() > 6 { 5 } else { 6 }).map(|name| in_a_sentence(name)).collect();
        let line = if all.len() > few.len() { format!("{}, and {} more", few.join(", "), all.len() - few.len()) } else { join_and(&few) };
        crate::kit::show_text("craft_uses", &format!("{} // USED FOR", name.to_uppercase()), &all.join("\n"), [360.0, 460.0]);
        return Ok(say(all.join(", "), format!("From {name}, Sir: {line}.")));
    }
    if let Some(on) = args["enchant"].as_str() {
        let id = named(on)?;
        let mut all: Vec<String> = book.enchantments.iter().filter(|(_, e)| e.on.iter().any(|of| book.items(of, 0).contains(&id))).filter_map(|(e, data)| {
            let name = book.names.get(&format!("enchantment/{e}"))?;
            Some(if data.max > 1 { format!("{name} {}", data.max) } else { name.clone() })
        }).collect();
        all.sort();
        return Ok(match (all.is_empty(), book.enchantments.is_empty()) {
            (_, true) => say("", format!("Your Minecraft {} doesn't tell its enchantments, Sir.", book.version)),
            (true, _) => say("", format!("{} can't be enchanted, Sir.", a(&book.label(id)))),
            _ => {
                crate::kit::show_text("craft_enchantments", &format!("{} // ENCHANTMENTS", book.names[id].to_uppercase()), &all.join("\n"), [360.0, 420.0]);
                say(all.join(", "), format!("{}, Sir: {}.", a(&book.label(id)), join_and(&all)))
            }
        });
    }
    if let Some(of) = args["level"].as_str() {
        let (id, data) = book.enchantment(of).ok_or_else(|| unknown(of))?;
        return Ok(say("", format!("{} goes up to {}, Sir.", book.names[&format!("enchantment/{id}")], data.max)));
    }
    if let (Some(one), Some(other)) = (args["both"][0].as_str(), args["both"][1].as_str()) {
        let ((one, a), (other, b)) = (book.enchantment(one).ok_or_else(|| unknown(one))?, book.enchantment(other).ok_or_else(|| unknown(other))?);
        let bars = |data: &Enchantment, id: &str| data.against.iter().any(|of| of == id || of.strip_prefix('#').and_then(|set| book.sets.get(set)).is_some_and(|set| set.iter().any(|of| of == id)));
        let names = [one, other].map(|id| book.names[&format!("enchantment/{id}")].clone());
        return Ok(say("", if bars(a, other) || bars(b, one) { format!("No, Sir: {} and {} exclude each other.", names[0], names[1]) } else { format!("Yes, Sir, {} and {} go together.", names[0], names[1]) }));
    }
    let id = named(args["item"].as_str().ok_or("Which item, Sir?")?)?;
    let count = args["count"].as_u64().filter(|n| *n > 1);
    let (line, way) = told(book, id, count);
    let Some((way, takes, raw)) = way else { return Ok(say("", line)) };
    // ("How many iron ingots do I need for 10 pistons?")
    if let Some(part) = args["part"].as_str().and_then(|part| book.find(part)) {
        let label = book.label(part);
        let n = |all: &[(String, u64)]| all.iter().find(|(id, _)| id == part || book.label(id) == label).map(|(_, n)| *n);
        let line = n(&raw).or_else(|| n(&takes)).map_or_else(|| format!("None, Sir. {line}"), |n| format!("{}, Sir.", crate::pim::capitalise(&many(n, &label))));
        return Ok(say("", line));
    }
    let made = count.map_or(way.count, |n| (n.div_ceil(u64::from(way.count)) * u64::from(way.count)).min(u64::from(u32::MAX)) as u32);
    *OPEN.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(page(book, id, way, &takes, &raw, made)));
    crate::gui::refresh();
    Ok(say(format!("Minecraft {}: {line}", book.version), line))
}

pub async fn run(args: Value) -> Result<String, String> {
    if let Some(line) = crate::mc_sums::answer(&args) {
        return Ok(say("", line));
    }
    tokio::task::spawn_blocking(move || answer(&*book()?, &args)).await.map_err(|e| e.to_string())?
}

/// A recipe with plain pictures, for the window's own.
#[cfg(test)]
pub(crate) fn sample() -> Shown {
    let square = |rgb: [u8; 3]| Some(Image { w: 1, h: 1, rgba: vec![rgb[0], rgb[1], rgb[2], 255] });
    let thing = |name: &str, count: u32, picture: Option<Image>| Some(Thing { name: name.into(), count, picture });
    let cells = "ppp cic crc".split(' ').flat_map(str::chars).map(|c| match c {
        'p' => thing("Planks", 1, square([180, 140, 80])),
        'c' => thing("Cobblestone", 1, square([110, 110, 110])),
        'i' => thing("Iron Ingot", 1, square([220, 220, 220])),
        _ => thing("Redstone Dust", 1, None),
    });
    let rows = |all: &[(&str, u64)]| all.iter().map(|(name, n)| (name.to_string(), *n)).collect();
    Shown {
        title: "Piston".into(), by: "crafting".into(), any_order: false, columns: 3, cells: cells.collect(), makes: Thing { name: "Piston".into(), count: 20, picture: square([150, 120, 90]) },
        takes: rows(&[("cobblestone", 80), ("planks", 60), ("iron ingot", 20), ("redstone dust", 20)]), raw: rows(&[("cobblestone", 80), ("logs", 15), ("iron ingot", 20), ("redstone dust", 20)]),
        version: "1.21.1".into(), opened: Instant::now(),
    }
}

/// A sentence asked of the installed game while it runs, as `run` answers it.
#[cfg(test)]
pub(crate) fn ask(said: &str) -> Result<String, String> {
    let args = command(said, true).or_else(|| command(&format!("how do i craft {said}"), true)).ok_or("not a question of the game")?;
    crate::mc_sums::answer(&args).map_or_else(|| answer(&*book()?, &args), Ok)
}

/// Every recipe of the installed game read out and its picture drawn: how many there are, how many things of the
/// mods have no picture, and which of the game's own.
#[cfg(test)]
pub(crate) fn every_one() -> (usize, usize, Vec<String>) {
    let book = book().expect("an installed Minecraft");
    let shelf = crate::mc_items::Shelf::new(&book.home);
    let (mut own, mut of_mods) = (Vec::new(), 0);
    for id in book.recipes.keys() {
        let (line, way) = told(&book, id, Some(64));
        assert!(way.is_some() && !line.contains("  ") && !line.contains(" ,") && !line.contains(" ."), "{line}");
        match shelf.picture(id) {
            None if id.starts_with("minecraft:") => own.push(id.clone()),
            None => of_mods += 1,
            Some(_) => {}
        }
    }
    own.sort();
    (book.recipes.len(), of_mods, own)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(said: &str, playing: bool) -> Option<String> {
        command(said, playing).map(|mut args| {
            args.as_object_mut().unwrap().remove("action");
            args.to_string()
        })
    }

    #[test]
    fn a_question_of_the_game_is_told_from_one_of_the_kitchen() {
        for (said, args) in [
            ("how do i craft a piston", r#"{"item":"piston"}"#),
            ("how do i craft a carrot on a stick", r#"{"item":"carrot on a stick"}"#),
            ("how do i craft flint and steel", r#"{"item":"flint and steel"}"#),
            ("what's the recipe for a minecart with chest", r#"{"item":"minecart with chest"}"#),
            ("whats the recipe for an arrow", r#"{"item":"arrow"}"#),
            ("how do i craft arrows", r#"{"item":"arrows"}"#),
            ("what do i need to craft a ladder", r#"{"item":"ladder"}"#),
            ("what do i need for 64 hoppers", r#"{"count":64,"item":"hoppers"}"#),
            ("what do i need for two stacks of rails", r#"{"count":128,"item":"rails"}"#),
            ("what do i need to craft a stack of torches", r#"{"count":64,"item":"torches"}"#),
            ("how many iron ingots do i need for 10 pistons", r#"{"count":10,"item":"pistons","part":"iron ingots"}"#),
            ("wie crafte ich einen kolben", r#"{"item":"kolben"}"#),
            ("was brauche ich für 20 trichter", r#"{"count":20,"item":"trichter"}"#),
            ("rezept für einen kompass", r#"{"item":"kompass"}"#),
            ("what can i craft with copper", r#"{"uses":"copper"}"#),
            ("was kann ich aus kupfer craften", r#"{"uses":"kupfer"}"#),
            ("what enchantments can i put on a bow", r#"{"enchant":"bow"}"#),
            ("what are the best enchantments for a diamond sword", r#"{"enchant":"diamond sword"}"#),
            ("what's the max level of sharpness", r#"{"level":"sharpness"}"#),
            ("does mending go with infinity", r#"{"both":["mending","infinity"]}"#),
            ("can i put mending and infinity on the same bow", r#"{"both":["mending","infinity"]}"#),
        ] {
            assert_eq!(asked(said, true).as_deref(), Some(args), "{said}");
            assert_eq!(asked(said, false), None, "outside the game: {said}");
            assert_eq!(asked(&format!("{said} in minecraft"), false).as_deref(), Some(args), "named: {said}");
        }
        assert_eq!(asked("in minecraft how do i make a cake", false).as_deref(), Some(r#"{"item":"cake"}"#));
        assert_eq!(asked("in minecraft how do i create a cake", false).as_deref(), Some(r#"{"item":"cake"}"#));
        for other in ["how do i make a cake", "how do i craft a letter to max", "how do i craft a ladder in another game", "what do i need for school", "what do i need for tomorrow", "does the red one go with blue", "tell me about minecraft", "what's the max level of water", "how do i make it louder"] {
            assert_eq!(asked(other, true), None, "{other}");
        }
        assert_eq!(crate::phrasings::route("How do I craft a ladder in Minecraft?"), Some(("games".into(), json!({"action": "craft", "item": "ladder"}))));
    }

    /// A small game of made-up things, and some whose recipes are the real ones.
    fn book() -> Book {
        let mut book = Book { version: "test".into(), ..Default::default() };
        let words = json!({
            "item.minecraft.iron_ingot": "Iron Ingot", "item.minecraft.iron_nugget": "Iron Nugget", "block.minecraft.iron_block": "Block of Iron", "item.minecraft.raw_iron": "Raw Iron", "item.minecraft.stick": "Stick",
            "block.minecraft.oak_planks": "Oak Planks", "block.minecraft.oak_log": "Oak Log", "block.minecraft.chest": "Chest", "block.minecraft.hopper": "Hopper", "block.minecraft.rail": "Rail", "block.minecraft.comparator": "Redstone Comparator",
            "item.minecraft.ender_eye": "Eye of Ender", "item.minecraft.elytra": "Elytra", "item.minecraft.bow": "Bow", "item.gears.cog": "Cog", "enchantment.minecraft.mending": "Mending", "enchantment.minecraft.infinity": "Infinity", "enchantment.minecraft.power": "Power",
            "item.minecraft.wheat": "Wheat", "item.minecraft.iron_sword": "Iron Sword", "item.minecraft.trim_smithing_template": "Smithing Template", "item.minecraft.note": "§cNo", "item.minecraft.a.b": "Nested", "block.minecraft.wheat": "Wheat Crops"});
        book.learn(&words, true);
        book.learn(&json!({"block.minecraft.hopper": "Trichter", "item.minecraft.iron_sword": "Eisenschwert", "item.minecraft.iron_ingot": "Eisenbarren"}), false);
        let ways = [
            ("hopper", json!({"type": "minecraft:crafting_shaped", "pattern": ["I I", "ICI", " I "], "key": {"C": {"item": "minecraft:chest"}, "I": {"item": "minecraft:iron_ingot"}}, "result": {"id": "minecraft:hopper", "count": 1}})),
            ("chest", json!({"type": "minecraft:crafting_shaped", "pattern": ["###", "# #", "###"], "key": {"#": {"tag": "minecraft:planks"}}, "result": {"id": "minecraft:chest"}})),
            ("oak_planks", json!({"type": "minecraft:crafting_shapeless", "ingredients": ["minecraft:oak_log"], "result": {"id": "minecraft:oak_planks", "count": 4}})),
            ("stick", json!({"type": "minecraft:crafting_shaped", "pattern": ["#", "#"], "key": {"#": "#minecraft:planks"}, "result": {"item": "minecraft:stick", "count": 4}})),
            ("rail", json!({"type": "minecraft:crafting_shaped", "pattern": ["X X", "X#X", "X X"], "key": {"X": [{"item": "minecraft:iron_ingot"}], "#": {"item": "minecraft:stick"}}, "result": {"id": "minecraft:rail", "count": 16}})),
            ("iron_block", json!({"type": "minecraft:crafting_shaped", "pattern": ["###", "###", "###"], "key": {"#": {"item": "minecraft:iron_ingot"}}, "result": {"id": "minecraft:iron_block"}})),
            ("iron_ingot_from_iron_block", json!({"type": "minecraft:crafting_shapeless", "ingredients": [{"item": "minecraft:iron_block"}], "result": {"id": "minecraft:iron_ingot", "count": 9}})),
            ("iron_nugget", json!({"type": "minecraft:crafting_shapeless", "ingredients": [{"item": "minecraft:iron_ingot"}], "result": {"id": "minecraft:iron_nugget", "count": 9}})),
            ("iron_ingot_from_smelting_raw_iron", json!({"type": "minecraft:smelting", "ingredient": {"item": "minecraft:raw_iron"}, "result": {"id": "minecraft:iron_ingot"}})),
            ("cogs/cog", json!({"type": "gears:pressing", "ingredients": [{"tag": "minecraft:planks", "count": 2}], "results": [{"id": "gears:cog", "count": 3}]})),
            ("lost", json!({"type": "minecraft:crafting_shapeless", "ingredients": [{"item": "absent:thing"}], "result": {"id": "minecraft:elytra"}})),
        ];
        for (file, data) in ways {
            let (makes, way) = recipe(file, &data).unwrap_or_else(|| panic!("{file}"));
            book.recipes.entry(makes).or_default().push(way);
        }
        book.tags.insert("minecraft:planks".into(), vec!["absent:planks".into(), "minecraft:oak_planks".into()]);
        book.tags.insert("minecraft:enchantable/bow".into(), vec!["minecraft:bow".into()]);
        book.sets.insert("minecraft:exclusive_set/bow".into(), vec!["minecraft:infinity".into(), "minecraft:mending".into()]);
        for (id, max, against) in [("mending", 1, vec![]), ("infinity", 1, vec!["#minecraft:exclusive_set/bow".to_string()]), ("power", 5, vec![])] {
            book.enchantments.insert(format!("minecraft:{id}"), Enchantment { max, on: vec!["#minecraft:enchantable/bow".into()], against });
        }
        book.settle();
        book
    }

    #[test]
    fn the_book_finds_adds_up_and_takes_apart() {
        let book = book();
        let spoken = |args: Value| {
            let line = answer(&book, &args).unwrap_or_else(|e| e);
            line.rsplit("Spoken: ").next().unwrap_or_default().trim().to_string()
        };
        for (said, id) in [("hopper", "hopper"), ("hoppers", "hopper"), ("trichter", "hopper"), ("iron block", "iron_block"), ("blocks of iron", "iron_block"), ("eyes of ender", "ender_eye"), ("comparator", "comparator"), ("hoper", "hopper"), ("schwert", "iron_sword"), ("schwerten", "iron_sword"), ("wheat", "wheat"), ("trim smithing template", "trim_smithing_template")] {
            assert_eq!(book.find(said), Some(format!("minecraft:{id}").as_str()), "{said}");
        }
        assert_eq!(book.find("pancakes"), None);
        assert_eq!(["minecraft:wheat", "minecraft:trim_smithing_template"].map(|id| book.label(id)), ["wheat", "trim smithing template"]);
        assert!(spoken(json!({"uses": "eisen"})).starts_with("From iron ingot, Sir: "));
        assert_eq!(spoken(json!({"item": "hopper"})), "A hopper takes 5 iron ingots and 1 chest, Sir.");
        assert_eq!(spoken(json!({"item": "hoppers", "count": 64})), "64 hoppers take 320 iron ingots and 64 chests, Sir. From scratch that's 320 iron ingots and 128 logs.");
        let shown = shown().expect("the window");
        assert_eq!((shown.columns, shown.cells.len(), shown.cells.iter().flatten().count(), shown.makes.count, shown.raw.len()), (3, 9, 6, 64, 2));
        assert_eq!(spoken(json!({"item": "rail"})), "A rail takes 6 iron ingots and 1 stick, Sir, and you get 16.");
        assert_eq!(spoken(json!({"item": "rails", "count": 100})), "100 rails take 42 iron ingots and 7 sticks, Sir. From scratch that's 42 iron ingots and 1 log.", "7 rounds; 2 rounds of sticks are 4 planks");
        assert_eq!(spoken(json!({"item": "iron ingot"})), "An iron ingot comes from smelting 1 raw iron, Sir.", "no block is taken apart for it");
        assert_eq!(spoken(json!({"item": "block of iron"})), "A block of iron takes 9 iron ingots, Sir.");
        assert_eq!(spoken(json!({"item": "iron nugget"})), "An iron nugget takes 1 iron ingot, Sir, and you get 9.");
        assert_eq!(spoken(json!({"item": "cog"})), "A cog comes from pressing 2 planks, Sir, and you get 3.");
        assert_eq!(spoken(json!({"item": "elytra"})), "An elytra can't be crafted, Sir.", "what an absent mod adds is left out");
        assert_eq!(spoken(json!({"item": "pancake"})), "I don't find \"pancake\" in your Minecraft test, Sir.");
        assert_eq!(spoken(json!({"item": "hoppers", "count": 10, "part": "iron ingots"})), "50 iron ingots, Sir.");
        assert_eq!(spoken(json!({"item": "hoppers", "count": 4, "part": "oak logs"})), "None, Sir. 4 hoppers take 20 iron ingots and 4 chests, Sir. From scratch that's 20 iron ingots and 8 logs.");
        assert_eq!(spoken(json!({"uses": "iron"})), "From iron ingot, Sir: block of iron, hopper, iron nugget and rail.");
        assert_eq!(spoken(json!({"enchant": "bow"})), "A bow, Sir: Infinity, Mending and Power 5.");
        assert_eq!(spoken(json!({"enchant": "stick"})), "A stick can't be enchanted, Sir.");
        assert_eq!(spoken(json!({"level": "power"})), "Power goes up to 5, Sir.");
        assert_eq!(spoken(json!({"both": ["mending", "infinity"]})), "No, Sir: Mending and Infinity exclude each other.");
        assert_eq!(spoken(json!({"both": ["power", "infinity"]})), "Yes, Sir, Power and Infinity go together.");
        close();
    }

    #[test]
    fn amounts_are_said_as_they_are_counted() {
        for (n, name, said) in [(1, "logs", "1 log"), (1, "oak planks", "1 oak plank"), (5, "TNT", "5 TNT"), (1, "chest", "1 chest"), (3, "torch", "3 torches"), (4, "bookshelf", "4 bookshelves"), (9, "block of iron", "9 blocks of iron"), (2, "redstone dust", "2 redstone dust"), (5, "planks", "5 planks"), (2, "eye of ender", "2 eyes of ender"), (6, "glass", "6 glass"), (7, "ruby", "7 rubies")] {
            assert_eq!(many(n, name), said);
        }
        assert_eq!((a("observer"), a("planks"), a("glass"), a("hopper")), ("An observer".into(), "Planks".into(), "Glass".into(), "A hopper".into()));
    }
}
