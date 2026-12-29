//! "How many calories does a banana have?", "how much protein is in 200 grams of rice?", "what are the nutrients
//! in this?" (what he holds up): the usual figures of everyday food, kept here, so no lookup and no guess.
//! Rounded figures of the common food tables, per 100 grams; a piece is one of ordinary size.

use crate::kit::say;
use crate::pattern::{re, Regex};
use crate::tools::ToolContext;
use serde_json::{json, Value};
use std::sync::LazyLock;

pub const TOOL: &str = "food_facts";

/// The names it goes by (the first is how he says it; one with an article names a piece), then for
/// 100 grams: kilocalories, protein, carbohydrates, fat; and what one of it weighs (0: it has no pieces).
struct Food(&'static str, f32, f32, f32, f32, f32);

const FOODS: &[Food] = &[
    Food("an apple|apples|apfel|äpfel", 52.0, 0.3, 14.0, 0.2, 182.0),
    Food("an apricot|apricots|aprikose|aprikosen", 48.0, 1.4, 11.0, 0.4, 35.0),
    Food("an avocado|avocados", 160.0, 2.0, 9.0, 15.0, 150.0),
    Food("a banana|bananas|banane|bananen", 89.0, 1.1, 23.0, 0.3, 118.0),
    Food("blueberries|blueberry|blaubeeren|heidelbeeren", 57.0, 0.7, 14.0, 0.3, 0.0),
    Food("a cherry|cherries|kirsche|kirschen", 63.0, 1.1, 16.0, 0.2, 8.0),
    Food("a clementine|clementines|a mandarin|mandarins|a tangerine|tangerines|mandarine|mandarinen", 47.0, 0.9, 12.0, 0.2, 74.0),
    Food("grapes|grape|trauben|weintrauben", 69.0, 0.7, 18.0, 0.2, 0.0),
    Food("a grapefruit|grapefruits", 42.0, 0.8, 11.0, 0.1, 246.0),
    Food("a kiwi|kiwis", 61.0, 1.1, 15.0, 0.5, 69.0),
    Food("a lemon|lemons|zitrone|zitronen", 29.0, 1.1, 9.0, 0.3, 58.0),
    Food("a mango|mangos|mangoes", 60.0, 0.8, 15.0, 0.4, 336.0),
    Food("watermelon|watermelons|wassermelone", 30.0, 0.6, 8.0, 0.2, 0.0),
    Food("an orange|oranges|orangen", 47.0, 0.9, 12.0, 0.1, 131.0),
    Food("a peach|peaches|pfirsich|pfirsiche", 39.0, 0.9, 10.0, 0.3, 150.0),
    Food("a pear|pears|birne|birnen", 57.0, 0.4, 15.0, 0.1, 178.0),
    Food("pineapple|pineapples|ananas", 50.0, 0.5, 13.0, 0.1, 0.0),
    Food("a plum|plums|pflaume|pflaumen", 46.0, 0.7, 11.0, 0.3, 66.0),
    Food("raspberries|raspberry|himbeeren", 52.0, 1.2, 12.0, 0.7, 0.0),
    Food("a strawberry|strawberries|erdbeere|erdbeeren", 32.0, 0.7, 8.0, 0.3, 12.0),
    Food("broccoli|brokkoli", 34.0, 2.8, 7.0, 0.4, 0.0),
    Food("a carrot|carrots|karotte|karotten|möhre|möhren", 41.0, 0.9, 10.0, 0.2, 61.0),
    Food("a cucumber|cucumbers|gurke|gurken", 15.0, 0.7, 3.6, 0.1, 300.0),
    Food("lettuce|salad|salat", 15.0, 1.4, 2.9, 0.2, 0.0),
    Food("an onion|onions|zwiebel|zwiebeln", 40.0, 1.1, 9.0, 0.1, 110.0),
    Food("a pepper|peppers|a bell pepper|bell peppers|paprika", 31.0, 1.0, 6.0, 0.3, 119.0),
    Food("a boiled potato|boiled potatoes|a potato|potatoes|kartoffel|kartoffeln", 87.0, 1.9, 20.0, 0.1, 136.0),
    Food("fries|french fries|pommes|pommes frites", 312.0, 3.4, 41.0, 15.0, 0.0),
    Food("a sweet potato|sweet potatoes|süßkartoffel|süßkartoffeln", 90.0, 2.0, 21.0, 0.2, 114.0),
    Food("a tomato|tomatoes|tomate|tomaten", 18.0, 0.9, 3.9, 0.2, 123.0),
    Food("mushrooms|mushroom|pilze|champignons", 22.0, 3.1, 3.3, 0.3, 0.0),
    Food("corn|sweetcorn|sweet corn|mais", 96.0, 3.4, 21.0, 1.5, 0.0),
    Food("peas|erbsen", 81.0, 5.4, 14.0, 0.4, 0.0),
    Food("lentils|linsen", 116.0, 9.0, 20.0, 0.4, 0.0),
    Food("beans|kidney beans|bohnen", 127.0, 8.7, 23.0, 0.5, 0.0),
    Food("tofu", 76.0, 8.0, 1.9, 4.8, 0.0),
    Food("an egg|eggs|a boiled egg|boiled eggs|ei|eier", 155.0, 13.0, 1.1, 11.0, 50.0),
    Food("a glass of milk|glasses of milk|milk|whole milk|milch|ein glas milch|gläser milch", 61.0, 3.2, 4.8, 3.3, 244.0),
    Food("yoghurt|yogurt|plain yoghurt|plain yogurt|joghurt", 61.0, 3.5, 4.7, 3.3, 0.0),
    Food("butter", 717.0, 0.9, 0.1, 81.0, 0.0),
    Food("a slice of cheese|slices of cheese|cheese|gouda|käse|eine scheibe käse|scheiben käse", 356.0, 25.0, 2.2, 27.0, 28.0),
    Food("mozzarella", 280.0, 28.0, 3.1, 17.0, 0.0),
    Food("a slice of bread|slices of bread|bread|white bread|toast|a slice of toast|slices of toast|brot|eine scheibe brot|scheiben brot|toastbrot", 265.0, 9.0, 49.0, 3.2, 28.0),
    Food("a bread roll|bread rolls|a roll|brötchen|semmel", 270.0, 9.0, 52.0, 2.0, 55.0),
    Food("a pretzel|pretzels|brezel|breze|brezeln", 338.0, 8.0, 69.0, 3.1, 85.0),
    Food("a croissant|croissants", 406.0, 8.2, 46.0, 21.0, 57.0),
    Food("cooked rice|rice|reis", 130.0, 2.7, 28.0, 0.3, 0.0),
    Food("cooked pasta|pasta|noodles|spaghetti|nudeln", 158.0, 5.8, 31.0, 0.9, 0.0),
    Food("oats|oatmeal|haferflocken", 389.0, 17.0, 66.0, 7.0, 0.0),
    Food("cornflakes", 357.0, 7.5, 84.0, 0.4, 0.0),
    Food("a slice of pizza|slices of pizza|pieces of pizza|a piece of pizza|pizza|ein stück pizza|stücke pizza", 266.0, 11.0, 33.0, 10.0, 107.0),
    Food("a hamburger|hamburgers|a burger|burgers", 254.0, 13.0, 30.0, 10.0, 105.0),
    Food("a cheeseburger|cheeseburgers", 263.0, 13.0, 28.0, 12.0, 119.0),
    Food("a hot dog|hot dogs|hotdog", 247.0, 10.6, 18.0, 14.8, 98.0),
    Food("a döner|döners|doner|a doner kebab|kebab|döner kebab", 215.0, 12.0, 19.0, 10.0, 350.0),
    Food("cooked chicken breast|chicken breast|chicken|hähnchenbrust|hähnchen|hühnchen", 165.0, 31.0, 0.0, 3.6, 0.0),
    Food("a steak|steaks|beef|rindfleisch", 243.0, 27.0, 0.0, 14.0, 200.0),
    Food("salmon|lachs", 206.0, 22.0, 0.0, 12.0, 0.0),
    Food("tuna|thunfisch", 116.0, 26.0, 0.0, 0.8, 0.0),
    Food("a bratwurst|bratwursts|a sausage|sausages|wurst|würstchen", 333.0, 14.0, 2.9, 29.0, 85.0),
    Food("bacon|speck", 541.0, 37.0, 1.4, 42.0, 0.0),
    Food("ham|schinken", 145.0, 21.0, 1.5, 6.0, 0.0),
    Food("a bar of chocolate|bars of chocolate|chocolate|milk chocolate|schokolade|eine tafel schokolade|tafeln schokolade", 535.0, 7.7, 59.0, 30.0, 100.0),
    Food("dark chocolate|zartbitterschokolade", 598.0, 7.8, 46.0, 43.0, 0.0),
    Food("a cookie|cookies|a biscuit|biscuits|keks|kekse", 488.0, 5.1, 64.0, 24.0, 16.0),
    Food("a donut|donuts|a doughnut|doughnuts", 403.0, 6.4, 44.0, 22.8, 60.0),
    Food("a slice of chocolate cake|slices of chocolate cake|cake|chocolate cake|a slice of cake|slices of cake|a piece of cake|pieces of cake|kuchen|ein stück kuchen|stücke kuchen", 367.0, 4.1, 55.0, 16.0, 95.0),
    Food("a scoop of ice cream|scoops of ice cream|ice cream|vanilla ice cream|eis|eine kugel eis|kugeln eis", 207.0, 3.5, 24.0, 11.0, 66.0),
    Food("crisps|potato chips|chips", 536.0, 7.0, 53.0, 35.0, 0.0),
    Food("popcorn", 387.0, 13.0, 78.0, 4.5, 0.0),
    Food("a pancake|pancakes|pfannkuchen", 227.0, 6.4, 28.0, 10.0, 38.0),
    Food("a waffle|waffles|waffel|waffeln", 291.0, 7.9, 33.0, 14.0, 75.0),
    Food("gummy bears|gummibärchen", 343.0, 6.9, 77.0, 0.5, 0.0),
    Food("almonds|mandeln", 579.0, 21.0, 22.0, 50.0, 0.0),
    Food("walnuts|walnüsse", 654.0, 15.0, 14.0, 65.0, 0.0),
    Food("peanuts|erdnüsse", 567.0, 26.0, 16.0, 49.0, 0.0),
    Food("cashews|cashewkerne", 553.0, 18.0, 30.0, 44.0, 0.0),
    Food("hazelnuts|haselnüsse", 628.0, 15.0, 17.0, 61.0, 0.0),
    Food("peanut butter|erdnussbutter", 588.0, 25.0, 20.0, 50.0, 0.0),
    Food("hazelnut spread|nutella", 539.0, 6.3, 57.5, 30.9, 0.0),
    Food("honey|honig", 304.0, 0.3, 82.0, 0.0, 0.0),
    Food("jam|marmelade", 278.0, 0.4, 69.0, 0.1, 0.0),
    Food("sugar|zucker", 387.0, 0.0, 100.0, 0.0, 0.0),
    Food("olive oil|olivenöl", 884.0, 0.0, 0.0, 100.0, 0.0),
    Food("a can of cola|cans of cola|cola|coke|cokes|cans of coke|a can of coke|eine dose cola|dosen cola", 42.0, 0.0, 10.6, 0.0, 330.0),
    Food("a glass of orange juice|glasses of orange juice|orange juice|orangensaft|ein glas orangensaft", 45.0, 0.7, 10.0, 0.2, 248.0),
    Food("an energy drink|energy drinks|red bull|cans of red bull|energydrink|energydrinks", 45.0, 0.0, 11.0, 0.0, 250.0),
    Food("a cup of black coffee|cups of black coffee|black coffee|coffee|a cup of coffee|cups of coffee|kaffee|schwarzer kaffee|eine tasse kaffee|tassen kaffee", 1.0, 0.1, 0.0, 0.0, 240.0),
];

impl Food {
    fn names(&self) -> impl Iterator<Item = &'static str> {
        self.0.split('|')
    }

    fn said(&self) -> &'static str {
        self.names().next().unwrap_or_default()
    }

    fn one(&self) -> Option<f32> {
        (self.5 > 0.0).then_some(self.5)
    }
}

/// The food a name means: "banana", "the bananas", "eine Banane".
fn food(name: &str) -> Option<&'static Food> {
    const ARTICLES: [&str; 12] = ["a ", "an ", "the ", "one ", "some ", "my ", "ein ", "eine ", "einen ", "einem ", "einer ", "der "];
    let bare = |name: &str| ARTICLES.iter().find_map(|a| name.strip_prefix(a)).unwrap_or(name).trim().to_string();
    let asked = bare(&name.trim().to_lowercase());
    FOODS.iter().find(|food| food.names().any(|name| bare(name) == asked))
}

/// The first food named in what he told of a hand ("You're holding a banana, Sir.").
fn food_in(told: &str) -> Option<&'static Food> {
    let words: Vec<String> = told.split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect();
    (0..words.len()).find_map(|i| (1..=3).rev().filter(|n| i + n <= words.len()).find_map(|n| food(&words[i..i + n].join(" "))))
}

/// What is asked for: everything, or one of them.
const PARTS: [(&str, &str); 4] = [
    ("energy", "calories|kalorien|kilocalories|kcal"),
    ("protein", "protein|proteins|eiweiß|protein"),
    ("carbs", "carbs|carbohydrates|kohlenhydrate"),
    ("fat", "fat|fett"),
];

pub fn definition() -> Value {
    json!({"type": "function", "function": {"name": TOOL,
        "description": "Calories, protein, carbohydrates and fat of everyday food and drink, for a piece, some pieces or a weight in grams; food \"this\" is what Sir holds up to the camera.",
        "parameters": {"type": "object", "required": ["food"], "properties": {
            "food": {"type": "string"}, "pieces": {"type": "number"}, "grams": {"type": "number"},
            "part": {"type": "string", "enum": ["energy", "protein", "carbs", "fat"]}
        }}}})
}

pub fn command(s: &str) -> Option<Value> {
    static ASKED: LazyLock<Regex> = LazyLock::new(|| {
        let part = "(?P<part>calories|kilocalories|kcal|proteins?|carbs|carbohydrates|fat|kalorien|eiweiß|kohlenhydrate|fett)";
        re(&format!(concat!(
            r"^how (?:many|much) {part} (?:do|does|are in|is in|are there in|is there in) (?P<food>.+?)(?: have| contain| got)?$",
            r"|^(?:whats|what is|what are|tell me|show me) (?:the )?(?:nutrients|nutrition(?:al)?(?: (?:facts|values?|info))?|macros) (?:in|of|for) (?P<all>.+)$",
            r"|^(?:wie ?viele?|wieviel) {de} (?:hat|haben|sind in|ist in|stecken in|steckt in) (?P<essen>.+)$",
            r"|^(?:was sind )?(?:die )?(?:nährwerte|nährstoffe) (?:von|in|für) (?P<alles>.+)$",
            // ("What's in a banana?", where he knows the food.)
            r"|^(?:whats|what is) in (?P<it>(?:an? |one |two |\d).+)$",
        ), part = part, de = part.replace("part", "teil")))
    });
    static AMOUNT: LazyLock<Regex> = LazyLock::new(|| re(r"^(?P<n>\d+(?:[.,]\d+)?|[a-zäöü]+) ?(?P<g>g|grams?|gramm|kg|kilos?|kilograms?)?(?: of| von)? (?P<what>.+)$"));
    let c = ASKED.captures(s)?;
    let named = ["food", "all", "essen", "alles", "it"].iter().find_map(|g| c.name(g))?.as_str().trim();
    let part = c.name("part").or_else(|| c.name("teil")).and_then(|said| PARTS.iter().find(|(_, words)| words.split('|').any(|word| word == said.as_str())).map(|(part, _)| *part));
    let mut args = json!({});
    if let Some(part) = part {
        args["part"] = json!(part);
    }
    if ["this", "that", "this thing", "das", "das hier", "dem hier", "dies"].contains(&named) {
        args["food"] = json!("this");
        return Some(args);
    }
    let (name, amount) = match food(named) {
        Some(food) => (food, None),
        None => {
            let c = AMOUNT.captures(named)?;
            let n = crate::reminders::number(&c["n"]).map(|n| n as f32).or_else(|| c["n"].replace(',', ".").parse().ok())?;
            let grams = c.name("g").map(|unit| if unit.as_str().starts_with('k') { n * 1000.0 } else { n });
            (food(&c["what"])?, Some((n, grams)))
        }
    };
    args["food"] = json!(name.said());
    match amount {
        Some((_, Some(grams))) => args["grams"] = json!(grams),
        Some((n, None)) => args["pieces"] = json!(n),
        None => {}
    }
    Some(args)
}

/// "two", "200", "1.5".
fn plain(n: f32) -> String {
    if n.fract() == 0.0 && (1.0..=12.0).contains(&n) { crate::hud_board::number_words(n as usize) } else { format!("{n:.1}").trim_end_matches(".0").to_string() }
}

/// What he says and what stands in the chat.
fn answer(food: &Food, args: &Value) -> (String, String) {
    let Food(_, energy, protein, carbs, fat, _) = food;
    let (pieces, grams) = (args["pieces"].as_f64().map(|n| n as f32), args["grams"].as_f64().map(|n| n as f32));
    let weight = grams.or_else(|| Some(pieces.unwrap_or(1.0) * food.one()?));
    let names: Vec<&str> = food.names().collect();
    let many = names.get(1).copied().unwrap_or(names[0]);
    let what = match (grams, pieces, food.one()) {
        (Some(grams), ..) => format!("{} grams of {}", plain(grams), if food.one().is_some() { many.rsplit(" of ").next().unwrap_or(many) } else { food.said() }),
        (_, Some(n), Some(_)) if n != 1.0 => format!("{} {many}", plain(n)),
        (_, _, Some(_)) => food.said().to_string(),
        _ => format!("100 grams of {}", food.said()),
    };
    let share = weight.unwrap_or(100.0) / 100.0;
    let g = |value: f32| {
        let value = value * share;
        if value >= 10.0 { format!("{value:.0}") } else { format!("{value:.1}").trim_end_matches(".0").to_string() }
    };
    let plural = grams.is_some() || weight.is_none() || pieces.is_some_and(|n| n != 1.0);
    let have = if plural { "have" } else { "has" };
    let line = match args["part"].as_str() {
        Some("energy") => format!("{what} {have} about {:.0} calories, Sir.", energy * share),
        Some("protein") => format!("{what} {have} about {} grams of protein, Sir.", g(*protein)),
        Some("carbs") => format!("{what} {have} about {} grams of carbohydrates, Sir.", g(*carbs)),
        Some("fat") => format!("{what} {have} about {} grams of fat, Sir.", g(*fat)),
        _ => format!("{what} {have} about {:.0} calories, Sir: {} grams of protein, {} of carbohydrates and {} of fat.", energy * share, g(*protein), g(*carbs), g(*fat)),
    };
    let line = line.chars().next().map(|c| c.to_uppercase().to_string() + &line[c.len_utf8()..]).unwrap_or(line);
    (format!("{line}\nPer 100 g: {energy:.0} kcal, {protein} g protein, {carbs} g carbohydrates, {fat} g fat."), line)
}

pub async fn run(ctx: &ToolContext, args: &Value) -> Result<String, String> {
    let named = args["food"].as_str().unwrap_or("").trim();
    let found = if named == "this" {
        let told = Box::pin(ctx.execute(crate::room_camera::TOOL, &json!({"action": "holding"}))).await.output;
        food_in(&told).ok_or_else(|| {
            let told = told.split("\nSpoken:").next().unwrap_or("").trim();
            // (No camera, nothing in his hand: that alone is the answer.)
            if told.starts_with("You're holding") { format!("{told} I don't know its figures.") } else { told.to_string() }
        })?
    } else {
        food(named).ok_or_else(|| format!("I don't have the figures for {named}, Sir."))?
    };
    let (shown, said) = answer(found, args);
    Ok(say(shown, said))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everyday_food_has_its_figures() {
        let said = |text: &str| {
            let args = command(text).unwrap_or_else(|| panic!("{text}"));
            answer(food(args["food"].as_str().unwrap()).unwrap(), &args).1
        };
        assert_eq!(said("how many calories does a banana have"), "A banana has about 105 calories, Sir.");
        assert_eq!(said("how many calories does an apricot have"), "An apricot has about 17 calories, Sir.");
        assert_eq!(said("how many calories are in two eggs"), "Two eggs have about 155 calories, Sir.");
        assert_eq!(said("how many calories are in 3 slices of pizza"), "Three slices of pizza have about 854 calories, Sir.");
        assert_eq!(said("how much fat is in 150 g of cheese"), "150 grams of cheese have about 40 grams of fat, Sir.");
        assert_eq!(said("how much protein is in 200 grams of rice"), "200 grams of cooked rice have about 5.4 grams of protein, Sir.");
        assert_eq!(said("wie viele kalorien hat ein apfel"), "An apple has about 95 calories, Sir.");
        assert_eq!(said("what are the nutrients in broccoli"), "100 grams of broccoli have about 34 calories, Sir: 2.8 grams of protein, 7 of carbohydrates and 0.4 of fat.");
        assert_eq!(command("what are the nutrients in this"), Some(json!({"food": "this"})));
        assert_eq!(command("how many calories does this have"), Some(json!({"food": "this", "part": "energy"})));
        assert_eq!((command("whats in a banana"), command("whats in a name")), (command("what are the nutrients in a banana"), None));
        for other in ["how many calories did i burn", "how much fat is in my diet", "how many calories does a dinosaur need", "what are the nutrients in soil"] {
            assert_eq!(command(other), None, "{other}");
        }
        assert_eq!(food_in("You're holding a hot dog, Sir.").map(Food::said), Some("a hot dog"));
        assert_eq!(food_in("You're holding a phone, Sir.").map(Food::said), None);
    }

    /// Every figure adds up: protein and carbohydrates give 4 kilocalories a gram, fat 9 (fibre a little less).
    #[test]
    fn the_figures_add_up() {
        for Food(name, energy, protein, carbs, fat, _) in FOODS {
            let sum = 4.0 * (protein + carbs) + 9.0 * fat;
            assert!((sum - energy).abs() <= 15.0_f32.max(0.17 * energy), "{name}: {sum:.0} against {energy}");
        }
        let mut names: Vec<&str> = FOODS.iter().flat_map(|food| food.names()).collect();
        let all = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), all, "no name twice");
    }
}
