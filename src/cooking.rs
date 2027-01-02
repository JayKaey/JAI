//! "Let's cook pancakes" (2027-01-02): he finds a recipe on the web, says what it needs, and goes through it step by step, as fast as Sir
//! does. A recipe is what its page marks as one for machines (schema.org's `Recipe`), never what a model makes of a page. A step with a time
//! in it ends with the question for that timer. It is kept in the store, so a restart between two steps costs nothing.

use crate::kit::say;
use crate::pattern::{re, Regex};
use serde_json::{json, Value};
use std::sync::LazyLock;

pub const TOOL: &str = "cooking";
const CARD: &str = "cooking";
/// How long after its last step a dish is still the one on the stove.
const HOURS: i64 = 2;

/// A new dish, by its name (`s`: the fast path's phrase).
pub fn command(s: &str) -> Option<Value> {
    static COOK: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:(?:lets|let us|can we|help me(?: to)?|i want to|i would like to|id like to|we want to|teach me(?: how)? to|show me how to|walk me through|guide me through)(?: now)? (?:cook|bake|cooking|baking)",
            r"|(?:cook|bake)|start cooking|koch(?:e)?(?: mit mir)?|back(?:e)? mit mir|lass uns|hilf mir beim kochen von|ich (?:will|möchte))",
            r" (?:(?:some|a|an|the|eine?|einen|ein paar) )?(?P<dish>[\p{L}][\p{L} '-]{2,40}?)(?P<with> with me| together| step by step| kochen| backen| schritt für schritt)*(?: now| please| bitte| jetzt)?$"
        ))
    });
    let c = COOK.captures(s)?;
    let dish = c["dish"].trim();
    // ("Cook the books", "cook something up", "lass uns Musik hören": no dish. A bare "cook pasta" is for a cook, so it says with whom.)
    let bare = s.starts_with("cook ") || s.starts_with("bake ");
    let german = s.starts_with("lass uns ") || s.starts_with("ich ");
    if (bare && c.name("with").is_none()) || (german && !s.contains(" kochen") && !s.contains(" backen")) || ["something", "books", "it", "that", "dinner", "lunch", "breakfast", "was", "etwas", "up"].contains(&dish) {
        return None;
    }
    let german = german || s.starts_with("koch") || s.starts_with("back") || s.starts_with("hilf");
    Some(json!({ "action": "start", "dish": dish, "german": german }))
}

/// An order about the dish that is being cooked. (Nobody else's "next step" while there is none.)
pub fn under_way(text: &str) -> Option<Value> {
    static WAYS: LazyLock<[(Regex, &str); 7]> = LazyLock::new(|| {
        [
            (re(r"^(?:(?:and |ok(?:ay)? |so )?(?:(?:read |tell me |whats |what is |go to |show me )?(?:the )?(?:next|first) (?:step|one)|whats next|what is next|what now|what do i do (?:now|next)|done|im done(?: with (?:that|this|it))?|thats done|(?:lies |sag mir )?(?:den )?(?:nächsten?|ersten?)r? schritt|(?:und )?was (?:jetzt|nun|kommt (?:jetzt|als nächstes))|fertig|erledigt))$"), "next"),
            (re(r"^(?:(?:go )?(?:one |a )?(?:step )?back(?: a step| one step)?|(?:read |tell me |whats |what was |go to )?(?:the )?(?:previous|last) (?:step|one)|(?:einen )?schritt zurück|(?:den )?(?:vorigen|letzten) schritt)$"), "back"),
            (re(r"^(?:(?:read|say|repeat|tell me) (?:the |that |this )?(?:current )?step(?: again)?|(?:which|what) step (?:am i|are we) (?:on|at)|where (?:was i|are we|were we)|(?:den )?schritt (?:nochmal|noch einmal|wiederholen))$"), "again"),
            (re(r"^(?:(?:read |tell me |show me |list )?(?:me )?(?:the |all the )?ingredients(?: again)?|what (?:all )?do i need(?: for (?:it|that|this))?|(?:lies (?:mir )?)?(?:die )?zutaten(?: nochmal)?|was brauche ich(?: alles)?)$"), "needs"),
            (re(r"^how (?:much|many) (?P<of>[\p{L} -]{3,24}?)(?: (?:do i need|does it need|goes in|go in|is it|are there|was it|do we need))$|^wie ?viel(?:e)? (?P<von>[\p{L} -]{3,24}?) (?:brauche ich|kommt rein|kommen rein|sind es|ist es)$"), "how_much"),
            (re(r"^(?:(?:go to |read )?(?:step|schritt) (?P<n>\d{1,2}))$"), "step"),
            (re(r"^(?:(?:stop|finish|end|quit) (?:cooking|baking|the recipe)|im done cooking|were done cooking|(?:dinner|lunch|breakfast|the food) is ready|(?:das )?essen ist fertig|(?:hör auf zu|fertig mit dem) kochen)$"), "stop"),
        ]
    });
    let s = crate::intents::normalize_phrase(text);
    let (c, action) = WAYS.iter().find_map(|(way, action)| Some((way.captures(&s)?, *action)))?;
    // (Looked up only for a sentence that may be one.)
    on_the_stove()?;
    let mut args = json!({ "action": action });
    if let Some(of) = ["of", "von"].iter().find_map(|name| c.name(name)) {
        args["of"] = json!(of.as_str());
    }
    if let Some(n) = c.name("n") {
        args["step"] = json!(n.as_str().parse::<u64>().unwrap_or(1));
    }
    Some(args)
}

/// What is being cooked: {"dish", "from", "needs", "steps", "at", "since"}.
fn on_the_stove() -> Option<Value> {
    crate::kit::get(TOOL, "now").filter(|now| chrono::Utc::now().timestamp() - now["since"].as_i64().unwrap_or(0) < HOURS * 3600)
}

/// The dish on the stove for the phone's page, with the time the step he is at asks for (`dish` null: nothing is being cooked).
pub fn page() -> Value {
    let Some(mut now) = on_the_stove() else { return json!({ "dish": null }) };
    let step = (now["at"].as_u64().unwrap_or(0) as usize).checked_sub(1).and_then(|k| now["steps"][k].as_str());
    now["timer"] = json!(step.and_then(time_in));
    now
}

/// Words as a page for machines holds them: without tags and doubled spaces.
fn plain(text: &str) -> String {
    let once = scraper::Html::parse_fragment(text).root_element().text().collect::<Vec<_>>().join(" ");
    // (Many pages write "&amp;nbsp;": what was escaped twice.)
    let twice = if once.contains('&') && once.contains(';') { scraper::Html::parse_fragment(&once).root_element().text().collect::<Vec<_>>().join(" ") } else { once };
    twice.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The recipe a page holds for machines, wherever in its data it stands.
fn recipe_in(page: &str) -> Option<Value> {
    fn find(data: &Value) -> Option<&Value> {
        match data {
            Value::Object(of) => {
                let named = |kind: &Value| kind.as_str() == Some("Recipe");
                let is = of.get("@type").is_some_and(|kind| named(kind) || kind.as_array().is_some_and(|all| all.iter().any(named)));
                if is && of.contains_key("recipeInstructions") { Some(data) } else { of.values().find_map(find) }
            }
            Value::Array(all) => all.iter().find_map(find),
            _ => None,
        }
    }
    static MARKED: LazyLock<scraper::Selector> = LazyLock::new(|| scraper::Selector::parse(r#"script[type="application/ld+json"]"#).expect("a selector"));
    let page = scraper::Html::parse_document(page);
    // (Line breaks inside a string are no JSON, and many pages have them.)
    page.select(&MARKED).find_map(|data| {
        let data = data.text().collect::<String>().replace(['\n', '\r', '\t'], " ");
        find(&serde_json::from_str::<Value>(&data).ok()?).cloned()
    })
}

/// A recipe's name, what it needs and its steps, each no longer than one listens to at once; None for one without.
fn dish_of(recipe: &Value) -> Option<(String, Vec<String>, Vec<String>)> {
    fn steps(of: &Value, all: &mut Vec<String>) {
        match of {
            Value::String(text) => all.extend(text.split("\n").map(plain)),
            Value::Array(parts) => parts.iter().for_each(|part| steps(part, all)),
            Value::Object(part) => match part.get("itemListElement").or_else(|| part.get("text")).or_else(|| part.get("name")) {
                Some(of) => steps(of, all),
                None => {}
            },
            _ => {}
        }
    }
    let needs: Vec<String> = recipe["recipeIngredient"].as_array()?.iter().filter_map(Value::as_str).map(|line| plain(line).replace('?', "")).filter(|line| !line.is_empty()).take(40).collect();
    let mut whole = Vec::new();
    steps(&recipe["recipeInstructions"], &mut whole);
    let mut short: Vec<String> = Vec::new();
    for step in whole {
        let mut part = String::new();
        // (A question of the page's is none of his: a yes would carry it out.)
        for sentence in sentences(&step).into_iter().filter(|sentence| !sentence.contains('?')) {
            if !part.is_empty() && part.len() + sentence.len() > 240 {
                short.push(std::mem::take(&mut part));
            }
            part = format!("{part} {sentence}").trim().to_string();
        }
        if part.chars().filter(|c| c.is_alphabetic()).count() > 3 {
            short.push(part);
        }
    }
    (needs.len() > 1 && short.len() > 1).then(|| (plain(recipe["name"].as_str().unwrap_or("")).replace('?', ""), needs, short.into_iter().take(60).collect()))
}

fn sentences(text: &str) -> Vec<String> {
    static ENDS: LazyLock<Regex> = LazyLock::new(|| re(r"([.!?])\s+(\p{Lu})"));
    ENDS.replace_all(text, "$1\n$2").lines().map(|line| line.trim().to_string()).filter(|line| !line.is_empty()).collect()
}

/// "… for 20 minutes", "20-25 Minuten": the timer a step asks for (the shorter time: one looks then).
fn time_in(step: &str) -> Option<String> {
    static TIME: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?P<n>\d{1,3})(?: ?(?:-|–|to|bis|or|oder) ?\d{1,3})? ?(?P<unit>minutes?|mins?|minuten?|hours?|hrs?|stunden?)\b"));
    let c = TIME.captures(step)?;
    let n: u32 = c["n"].parse().ok().filter(|n| *n > 0)?;
    let unit = if c["unit"].to_lowercase().starts_with(['h', 's']) { "hour" } else { "minute" };
    Some(format!("{n} {unit}{}", if n == 1 { "" } else { "s" }))
}

/// The step he is at, as he says it, and the card with all of them.
fn tells(now: &Value) -> String {
    let steps: Vec<&str> = now["steps"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let at = now["at"].as_u64().unwrap_or(0) as usize;
    shows(now);
    let Some(step) = at.checked_sub(1).and_then(|k| steps.get(k)) else { return needs(now) };
    let last = if at == steps.len() { "The last step: " } else { "" };
    let timer = time_in(step).map(|time| format!(" Shall I set a timer for {time}?")).unwrap_or_default();
    let aloud = format!("{last}{step}{timer}");
    say(format!("{at} of {}: {step}{timer}", steps.len()), aloud)
}

fn needs(now: &Value) -> String {
    let all: Vec<&str> = now["needs"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    say(all.join("\n"), format!("You need: {}.", all.join("; ")))
}

fn shows(now: &Value) {
    let list = |name: &str| now[name].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect::<Vec<_>>();
    let at = now["at"].as_u64().unwrap_or(0) as usize;
    let steps: Vec<String> = list("steps").iter().enumerate().map(|(k, step)| format!("{} {}. {step}", if k + 1 == at { ">" } else { " " }, k + 1)).collect();
    let text = format!("{}\n\n{}\n\nFrom {}", list("needs").join("\n"), steps.join("\n\n"), now["from"].as_str().unwrap_or(""));
    crate::kit::show_text(CARD, &format!("COOKING // {}", now["dish"].as_str().unwrap_or("").to_uppercase()), &text, [460.0, 620.0]);
}

/// The BBC's recipes: a list of all of them (some ten thousand) that it keeps for programs, by weight and with their steps marked.
const BBC: &str = "https://www.bbc.co.uk/food/";

/// The names in that list, fetched once a month (three megabytes, of which a tenth is kept).
async fn listed() -> Option<String> {
    let kept = crate::meaning::models_dir()?.join("jai_recipes.txt");
    let fresh = std::fs::metadata(&kept).and_then(|file| file.modified()).is_ok_and(|at| at.elapsed().is_ok_and(|old| old.as_secs() < 30 * 86400));
    if let Some(names) = fresh.then(|| std::fs::read_to_string(&kept).ok()).flatten() {
        return Some(names);
    }
    // (Three megabytes: on a slow line longer than a page may take. Where it does not come, the old list is better than none.)
    let asked = crate::websearch::HTTP.get(format!("{BBC}sitemap.xml")).timeout(std::time::Duration::from_secs(40)).send().await.and_then(|r| r.error_for_status());
    let Some(list) = (match asked { Ok(answer) => answer.text().await.ok(), Err(_) => None }) else { return std::fs::read_to_string(&kept).ok() };
    let mut names: Vec<&str> = list.split("/food/recipes/").skip(1).filter_map(|rest| rest.split('<').next()).filter(|name| name.len() < 60 && !name.contains('/')).collect();
    names.sort_unstable();
    names.dedup();
    let names = names.join("\n");
    if names.len() > 1000 {
        let _ = std::fs::write(&kept, &names);
    }
    Some(names)
}

/// Those of them that are the dish, the plainest first. (Their names are run together and cut: "americanpancakeswith_86498".)
fn ranked<'a>(names: &'a str, dish: &str) -> Vec<&'a str> {
    const ALSO: [(&str, &str); 4] = [("lasagna", "lasagne"), ("chili", "chilli"), ("omelet", "omelette"), ("donut", "doughnut")];
    /// What is said of a dish that is still that dish.
    const PRAISE: [&str; 12] = ["howtomake", "classic", "perfect", "foolproof", "simple", "basic", "best", "easy", "quick", "homemade", "traditional", "the"];
    let words: Vec<String> = (dish.to_lowercase().split(|c: char| !c.is_alphanumeric()))
        .filter(|word| !word.is_empty() && !["and", "with", "of", "the", "a", "s"].contains(word))
        .map(|word| ALSO.iter().find(|(said, _)| *said == word).map_or(word, |(_, name)| name))
        .map(|word| if word.len() > 3 { word.trim_end_matches('s').to_string() } else { word.to_string() })
        .collect();
    let mut found: Vec<(usize, &str)> = (names.lines())
        .filter_map(|name| {
            let mut rest: String = name.trim_end_matches(|c: char| c.is_ascii_digit()).replace('_', "");
            for word in &words {
                let at = rest.find(word.as_str())?;
                rest.replace_range(at..at + word.len(), " ");
            }
            PRAISE.iter().for_each(|word| rest = rest.replace(word, ""));
            Some((rest.chars().filter(|c| c.is_alphabetic()).count(), name))
        })
        .collect();
    found.sort_unstable();
    // (More about something else than about the dish: "beef cheddar and onion" for pancakes is none.)
    let most = words.iter().map(String::len).sum::<usize>().max(6) + 4;
    found.into_iter().filter(|(rest, _)| !words.is_empty() && *rest <= most).map(|(_, name)| name).collect()
}

/// The recipe that stands on a page: its name, where from, what it needs and the steps.
async fn on_page(url: String) -> Option<(String, String, Vec<String>, Vec<String>)> {
    let page = crate::websearch::HTTP.get(&url).send().await.ok()?.error_for_status().ok()?.text().await.ok()?;
    // (A page is a megabyte at times: not on the thread that hears him.)
    let (name, needs, steps) = tokio::task::spawn_blocking(move || dish_of(&recipe_in(&page)?)).await.ok()??;
    let from = url.trim_start_matches("https://").trim_start_matches("www.").split('/').next().unwrap_or("").to_string();
    Some((name, from, needs, steps))
}

/// The best recipe for it that the web's pages hold whole: in the language he asked in, and by weight rather than in cups.
async fn found(dish: &str, german: bool) -> Result<Value, String> {
    let this = |(name, from, needs, steps): (String, String, Vec<String>, Vec<String>)| json!({ "dish": if name.is_empty() { dish } else { &name }, "from": from, "needs": needs, "steps": steps, "at": 0, "since": chrono::Utc::now().timestamp() });
    // (Whether anybody answered at all: else it is the line, and not the dish.)
    let mut reached = false;
    if let Some(names) = if german { None } else { listed().await } {
        for name in ranked(&names, dish).into_iter().take(3) {
            if let Some(recipe) = on_page(format!("{BBC}recipes/{name}")).await {
                return Ok(this(recipe));
            }
        }
    }
    let queries = if german { [format!("{dish} Rezept"), format!("{dish} Rezept chefkoch")] } else { [format!("{dish} recipe"), format!("{dish} recipe grams method")] };
    let mut seen: Vec<String> = Vec::new();
    for query in queries {
        let Ok(result) = crate::websearch::search(&query).await else { continue };
        reached = true;
        let pages: Vec<String> = crate::websearch::sources_of(&result).into_iter().map(|(_, url)| url).filter(|url| url.starts_with("https://") && !seen.contains(url)).take(8).collect();
        seen.extend(pages.iter().cloned());
        let all = futures_util::future::join_all(pages.into_iter().map(on_page)).await;
        let mut all: Vec<_> = all.into_iter().flatten().filter(|(_, _, _, steps)| crate::phonemizer::sentence_is_german(&steps.join(" ")) == german).collect();
        if !all.is_empty() {
            return Ok(this(all.swap_remove(all.iter().position(|(_, _, needs, _)| by_weight(needs)).unwrap_or(0))));
        }
    }
    Err(if reached { format!("I find no recipe for {dish} that I can read step by step, Sir.") } else { "I can't get through to the recipes just now, Sir.".into() })
}

fn by_weight(needs: &[String]) -> bool {
    static WEIGHT: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\d ?(?:g|gr|gramm?s?|kg|ml|l)\b"));
    needs.iter().any(|line| WEIGHT.is_match(line))
}

pub async fn run(args: &Value) -> Result<String, String> {
    let action = args["action"].as_str().unwrap_or("next");
    if action == "start" {
        let dish = args["dish"].as_str().map(str::trim).filter(|dish| !dish.is_empty()).ok_or("Which dish, Sir?")?;
        if crate::platform::hands_off() {
            return Ok(say("A test cooks nothing.", "A test cooks nothing, Sir."));
        }
        let now = found(dish, args["german"] == true).await?;
        crate::kit::put(TOOL, "now", &now)?;
        shows(&now);
        let all = |name: &str| now[name].as_array().map_or(0, Vec::len);
        let needs: Vec<&str> = now["needs"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let (title, from) = (now["dish"].as_str().unwrap_or(dish), now["from"].as_str().unwrap_or(""));
        let ask = "Shall I read the first step?";
        return Ok(say(format!("{title}, from {from}: {} steps.\n{}\n{ask}", all("steps"), needs.join("\n")), format!("{title}, Sir, in {} steps. You need: {}. {ask}", all("steps"), needs.join("; "))));
    }
    let mut now = on_the_stove().ok_or("Nothing is being cooked, Sir.")?;
    let (at, last) = (now["at"].as_u64().unwrap_or(0), now["steps"].as_array().map_or(0, Vec::len) as u64);
    let to = match action {
        "stop" => {
            crate::kit::remove(TOOL, "now");
            crate::kit::close_text(CARD);
            return Ok(say("The recipe is put away.", "Enjoy your meal, Sir."));
        }
        "needs" => return Ok(needs(&now)),
        "how_much" => {
            let of = args["of"].as_str().unwrap_or("").to_lowercase();
            let word = of.trim_end_matches('s');
            let found: Vec<&str> = now["needs"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|line| !word.is_empty() && line.to_lowercase().contains(word)).collect();
            return Ok(if found.is_empty() { say(format!("No {of} in it."), format!("There is no {of} in it, Sir.")) } else { say(found.join("\n"), format!("{}, Sir.", found.join(", and "))) });
        }
        "back" => at.saturating_sub(1).max(1),
        "again" => at.max(1),
        "step" => args["step"].as_u64().unwrap_or(1).clamp(1, last),
        _ if at >= last => {
            crate::kit::remove(TOOL, "now");
            return Ok(say("That was the last step.", "That was the last step, Sir. Enjoy your meal."));
        }
        _ => at + 1,
    };
    (now["at"], now["since"]) = (json!(to), json!(chrono::Utc::now().timestamp()));
    crate::kit::put(TOOL, "now", &now)?;
    Ok(tells(&now))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dish_is_asked_for() {
        for (said, dish, german) in [
            ("lets cook pancakes", "pancakes", false), ("help me cook a lasagne", "lasagne", false), ("cook spaghetti carbonara with me", "spaghetti carbonara", false), ("lets bake chocolate chip cookies step by step", "chocolate chip cookies", false),
            ("walk me through cooking risotto", "risotto", false), ("lass uns pfannkuchen kochen", "pfannkuchen", true), ("koch mit mir kartoffelsuppe", "kartoffelsuppe", true), ("lass uns einen apfelkuchen backen", "apfelkuchen", true),
        ] {
            assert_eq!(command(said), Some(json!({ "action": "start", "dish": dish, "german": german })), "{said}");
        }
        for other in ["cook the books", "cook pasta", "lass uns musik hören", "ich will nach hause", "lets cook something", "how do i cook rice", "the cook is here", "lets play", "cook"] {
            assert_eq!(command(other), None, "{other}");
        }
    }

    #[test]
    fn a_page_gives_its_recipe_in_steps() {
        let page = r#"<html><script type="application/ld+json">{"@context":"https://schema.org","@graph":[{"@type":"WebPage","name":"x"},{"@type":["Recipe","NewsArticle"],"name":"Made-up pancakes","recipeIngredient":["100g plain flour","2 large eggs","300ml milk",""],
"recipeInstructions":[{"@type":"HowToSection","name":"Batter","itemListElement":[{"@type":"HowToStep","text":"<p>Put it all into a bowl &amp;amp; whisk.</p>"},{"@type":"HowToStep","text":"Rest for 20-30 minutes. Shall I go on?"}]},{"@type":"HowToStep","text":"Fry for 1 minute
on each side."}]}]}</script></html>"#;
        let (name, needs, steps) = dish_of(&recipe_in(page).unwrap()).unwrap();
        assert_eq!((name.as_str(), needs.len()), ("Made-up pancakes", 3));
        assert_eq!(steps, ["Put it all into a bowl & whisk.", "Rest for 20-30 minutes.", "Fry for 1 minute on each side."]);
        assert_eq!(steps.iter().map(|step| time_in(step)).collect::<Vec<_>>(), [None, Some("20 minutes".to_string()), Some("1 minute".to_string())]);
        // One long text is told in parts.
        let long = json!({ "@type": "Recipe", "name": "Soup", "recipeIngredient": ["water", "salt"], "recipeInstructions": "Cut the vegetables into small and even pieces, all of them. ".repeat(12) });
        let (_, _, steps) = dish_of(&long).unwrap();
        assert!(steps.len() > 2 && steps.iter().all(|step| step.len() <= 300), "{steps:?}");
        assert!(recipe_in("<html>no recipe</html>").is_none());
        assert!(dish_of(&json!({ "recipeIngredient": ["salt"], "recipeInstructions": "Salt it." })).is_none());
    }

    #[test]
    fn the_plainest_of_a_list_is_the_dish() {
        let names = "americanpancakeswith_86498\nbananabread_74771\nbanana_bread_with_nuts_11111\nbasicpancakes_66226\nbeef_cheddar_and_onion_38155\nbest_vegetable_lasagne_50381\nhow_to_make_scrambled_93136\nlasagne_10001\nmac_and_cheese_12345\nlobster_mac_n_cheese_90457\nperfect_apple_pie_73735\npork_chops_apple_pie_44847\nspaghetti_carbonara_16890\nchilli_con_carne_with_35538";
        for (dish, first) in [
            ("pancakes", "basicpancakes_66226"), ("banana bread", "bananabread_74771"), ("lasagna", "lasagne_10001"), ("apple pie", "perfect_apple_pie_73735"), ("mac and cheese", "mac_and_cheese_12345"),
            ("spaghetti carbonara", "spaghetti_carbonara_16890"), ("chili con carne", "chilli_con_carne_with_35538"),
        ] {
            assert_eq!(ranked(names, dish).first().copied(), Some(first), "{dish}");
        }
        assert!(ranked(names, "sushi").is_empty() && ranked(names, "the").is_empty());
    }

    #[tokio::test]
    async fn step_by_step() {
        let _one = crate::kit::test_lock();
        assert_eq!(under_way("next step"), None, "nothing is being cooked");
        let now = json!({ "dish": "Soup", "from": "example.com", "needs": ["200 g carrots", "1 onion"], "steps": ["Cut them.", "Cook for 25 minutes.", "Serve."], "at": 0, "since": chrono::Utc::now().timestamp() });
        crate::kit::put(TOOL, "now", &now).unwrap();
        let does = |said: &str| under_way(said).unwrap_or_else(|| panic!("{said}"));
        assert_eq!(does("How many carrots do I need?")["of"], "carrots");
        assert!(crate::kit::only_looks(TOOL, &does("How many carrots do I need?")), "a question may ask for it");
        assert!(run(&does("how many carrots do I need")).await.unwrap().contains("200 g carrots"));
        assert!(run(&does("what do I need?")).await.unwrap().contains("1 onion"));
        assert!(run(&does("read the first step")).await.unwrap().contains("Cut them."));
        let second = run(&does("Next step")).await.unwrap();
        assert!(second.contains("Shall I set a timer for 25 minutes?"), "{second}");
        assert!(run(&does("go back a step")).await.unwrap().contains("Cut them."));
        assert!(run(&does("step 3")).await.unwrap().contains("The last step"));
        assert!(run(&does("done")).await.unwrap().contains("last step, Sir"));
        assert_eq!(under_way("next step"), None);
        for other in ["next song", "play the next one", "go back to sleep", "how much is the fish"] {
            crate::kit::put(TOOL, "now", &now).unwrap();
            assert_eq!(under_way(other), None, "{other}");
        }
        crate::kit::remove(TOOL, "now");
    }

    /// `cargo test --release a_real_recipe -- --ignored --nocapture`: a few dishes from the web.
    #[tokio::test]
    #[ignore]
    async fn a_real_recipe() {
        for (dish, german) in [("pancakes", false), ("spaghetti carbonara", false), ("banana bread", false), ("chicken curry", false), ("butter chicken", false), ("pizza", false), ("Kartoffelsuppe", true), ("Apfelkuchen", true)] {
            match found(dish, german).await {
                Ok(now) => println!("{dish}: {} from {}, {} ingredients, {} steps, the longest {}", now["dish"], now["from"], now["needs"].as_array().unwrap().len(), now["steps"].as_array().unwrap().len(), now["steps"].as_array().unwrap().iter().map(|s| s.as_str().unwrap().len()).max().unwrap()),
                Err(e) => println!("{dish}: {e}"),
            }
        }
    }
}
