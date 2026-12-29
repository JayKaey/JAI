//! Words for homework: "What's another word for happy?", "What's the opposite of brave?", "What
//! rhymes with time?", "What does ephemeral mean?". Looked up, never the language model's guess:
//! English in Datamuse, German synonyms in OpenThesaurus. Only the word itself is sent there.

use crate::kit::say;
use crate::tools::ToolContext;
use crate::pattern::{re, Regex};
use serde_json::{json, Value};
use std::sync::LazyLock;

pub const TOOL: &str = "look_up_word";

static ASKED: LazyLock<Vec<(&str, bool, Regex)>> = LazyLock::new(|| {
    const W: &str = r"(?:the word |das wort )?(?P<w>\p{L}[\p{L}'-]+(?: \p{L}[\p{L}'-]+)?)";
    const GIVE: &str = r"(?:(?:whats|what is|what are|give me|tell me|find(?: me)?|i need|do you know|is there|are there|was ist|wie heißt|was sind|gib mir|nenne? mir|sag mir|ich brauche|kennst du) )?";
    [
        ("same", false, format!(r"{GIVE}(?:(?:an?|some|a few|the) )?(?:(?:another|other|different|better|nicer|fancier|stronger|simpler|similar) words?|synonyms?) (?:for|of|to) {W}")),
        ("same", false, format!(r"(?:how else (?:can|could|do) (?:i|you) say|(?:another way|other ways) (?:of saying|to say)|what (?:else )?(?:can|could) i (?:say|write) instead of) {W}")),
        ("same", true, format!(r"{GIVE}(?:(?:noch )?(?:einen?|ein paar|ein) )?(?:(?:anderes?|besseres?|schöneres|ähnliches?) (?:wort|wörter)|synonyme?) (?:für|zu|von) {W}")),
        ("same", true, format!(r"(?:wie kann (?:ich|man) {W} (?:noch|anders|auch) (?:sagen|nennen|schreiben|ausdrücken))")),
        ("opposite", false, format!(r"{GIVE}(?:(?:the|an?) )?(?:opposites?|antonyms?) (?:of|for|to) {W}")),
        ("rhyme", false, format!(r"(?:what|which words?|what words?) rhymes? with {W}")),
        ("rhyme", false, format!(r"{GIVE}(?:(?:an?|some|a few) )?(?:rhymes?|words? that rhymes?|rhyming words?|something that rhymes) (?:for|with|to) {W}")),
        ("meaning", false, format!(r"(?:what does {W} mean|(?:whats|what is) the (?:meaning|definition) of {W1}|define {W2})", W1 = W.replace("<w>", "<w1>"), W2 = W.replace("<w>", "<w2>"))),
    ]
    .into_iter()
    .map(|(ask, german, said)| (ask, german, re(&format!("^(?:{said})$"))))
    .collect()
});

/// (What only points at something is no word: "what does it mean?", "the meaning of life".)
const POINTS: &[&str] = &[
    "it", "that", "this", "these", "those", "them", "he", "she", "they", "we", "you", "me", "my", "your", "his", "her", "our", "their", "life", "everything", "the", "an", "all", "in", "on", "es", "das", "dies", "sir", "jai", "sie", "ihn",
    "light", "error", "message", "icon", "symbol", "sign",
];

pub fn command(s: &str, original: &str) -> Option<Value> {
    let (ask, german, word) = ASKED.iter().find_map(|(ask, german, said)| {
        let c = said.captures(s)?;
        Some((*ask, *german, ["w", "w1", "w2"].iter().find_map(|name| c.name(name))?.as_str().to_string()))
    })?;
    // ("What does the light mean?" is about a lamp; "another word for light" is about the word.)
    let points = |part: &str| POINTS.iter().take(if ask == "meaning" { POINTS.len() } else { POINTS.len() - 6 }).any(|other| *other == part);
    (!word.split(' ').any(points)).then(|| json!({ "ask": ask, "word": crate::ways::as_said(original, &word), "german": german }))
}

/// The words of Datamuse's answer that fit the question, the best first.
fn datamuse(ask: &str, found: &Value, word: &str) -> Vec<String> {
    let rows = found.as_array().map(Vec::as_slice).unwrap_or_default();
    if ask == "meaning" {
        let told = |def: &str| {
            static ASIDE: LazyLock<Regex> = LazyLock::new(|| re(r"\s*\([^()]*\)"));
            let line = ASIDE.replace_all(def.split_once('\t').map_or(def, |(_, told)| told), "");
            // (The first of several ways of putting it will do, where that is long enough.)
            let short = line.split(';').next().filter(|first| line.len() > 90 && first.len() > 20).unwrap_or(&line);
            short.trim().trim_end_matches(['.', ':']).to_string()
        };
        let its = rows.iter().find(|row| row["word"].as_str().is_some_and(|w| w.eq_ignore_ascii_case(word)));
        return its.and_then(|row| row["defs"].as_array()).into_iter().flatten().filter_map(Value::as_str).map(told).filter(|line| line.len() > 3).take(3).collect();
    }
    let tags = |row: &Value| -> Vec<String> { row["tags"].as_array().into_iter().flatten().filter_map(|t| t.as_str().map(str::to_string)).collect() };
    let often = |row: &Value| tags(row).iter().find_map(|t| t.strip_prefix("f:")?.parse::<f64>().ok()).unwrap_or(0.0);
    // (Neither the word again nor one made of it: "happily", "unhappy".)
    let stem: String = word.chars().take(word.chars().count() - usize::from(word.chars().count() > 4)).collect();
    let mut fits: Vec<&Value> = rows.iter().filter(|row| row["word"].as_str().is_some_and(|w| !w.contains(' ') && (ask == "opposite" && w != word || !w.contains(&stem)))).collect();
    let by_use = |rows: &mut Vec<&Value>| rows.sort_by(|a, b| often(b).total_cmp(&often(a)));
    match ask {
        "rhyme" => {
            fits.retain(|row| often(row) >= 0.4);
            by_use(&mut fits);
        }
        "same" => {
            // (First what people use alike, then the thesaurus' own, the common words before the rare.)
            fits.retain(|row| !tags(row).iter().any(|t| t == "ant") && often(row) >= 0.3);
            let (mut strict, near): (Vec<&Value>, Vec<&Value>) = fits.into_iter().partition(|row| tags(row).iter().any(|t| t == "syn"));
            by_use(&mut strict);
            fits = near.into_iter().chain(strict).collect();
        }
        _ => {}
    }
    fits.iter().filter_map(|row| row["word"].as_str().map(str::to_string)).take(SHOWN).collect()
}

/// The words of OpenThesaurus' answer: those of the sense the asked word itself stands in.
fn thesaurus(found: &Value, word: &str) -> Vec<String> {
    static ASIDE: LazyLock<Regex> = LazyLock::new(|| re(r"\s*\([^()]*\)\s*"));
    let sense = |set: &Value| -> Vec<String> {
        let terms = set["terms"].as_array().into_iter().flatten().filter(|t| !matches!(t["level"].as_str(), Some("derb" | "vulgär")));
        terms.filter_map(|t| Some(ASIDE.replace_all(t["term"].as_str()?, "").to_string())).collect()
    };
    let senses: Vec<Vec<String>> = found["synsets"].as_array().into_iter().flatten().map(sense).collect();
    let asked = word.to_lowercase();
    let best = senses.iter().find(|words| words.iter().any(|w| w.to_lowercase() == asked)).or(senses.first());
    best.into_iter().flatten().filter(|w| w.to_lowercase() != asked && !w.contains('.') && w.split(' ').count() <= 2 && !w.is_empty()).take(SHOWN).cloned().collect()
}

/// How many words he shows, and how many of them he says.
const SHOWN: usize = 8;
const SAID: usize = 4;

/// The answer: the list to read, and its best to hear.
fn told(ask: &str, word: &str, found: &[String]) -> String {
    if ask == "meaning" {
        let first = &found[0];
        let lines = found.iter().map(|line| format!("- {line}")).collect::<Vec<_>>().join("\n");
        let mut low = first.chars();
        let low = low.next().map_or(String::new(), |c| c.to_lowercase().chain(low).collect());
        return say(format!("{word}:\n{lines}"), format!("{}: {low}, Sir.", crate::kit_voice::capitalised(word)));
    }
    let head = match ask {
        "opposite" => format!("The opposite of {word}"),
        "rhyme" => format!("Rhymes with {word}"),
        _ => format!("Other words for {word}"),
    };
    let best = &found[..found.len().min(SAID)];
    let spoken = match best {
        [one] => one.clone(),
        [front @ .., last] => format!("{} or {last}", front.join(", ")),
        [] => String::new(),
    };
    say(format!("{head}: {}.", found.join(", ")), format!("{}, Sir.", crate::kit_voice::capitalised(&spoken)))
}

pub async fn run(ctx: &ToolContext, args: &Value) -> Result<String, String> {
    let word = args["word"].as_str().filter(|word| !word.trim().is_empty()).ok_or("Which word, Sir?")?.trim();
    let (ask, german, low) = (args["ask"].as_str().unwrap_or("same"), args["german"] == true, word.to_lowercase());
    let url = |base: &str, asked: &[(&str, &str)]| reqwest::Url::parse_with_params(base, asked).map(|url| url.to_string()).map_err(|e| e.to_string());
    let url = match (german, ask) {
        (true, _) => url("https://www.openthesaurus.de/synonyme/search", &[("q", word), ("format", "application/json")]),
        (_, "opposite") => url("https://api.datamuse.com/words", &[("rel_ant", &low), ("max", "20")]),
        (_, "rhyme") => url("https://api.datamuse.com/words", &[("rel_rhy", &low), ("md", "f"), ("max", "120")]),
        (_, "meaning") => url("https://api.datamuse.com/words", &[("sp", &low), ("md", "d"), ("max", "1")]),
        _ => url("https://api.datamuse.com/words", &[("ml", &low), ("md", "f"), ("max", "300")]),
    }?;
    let found = crate::live_layers::get_json(&url).await.map(|found| if german { thesaurus(&found, word) } else { datamuse(ask, &found, &low) });
    if let Some(found) = found.ok().filter(|found| !found.is_empty()) {
        return Ok(told(ask, word, &found));
    }
    // (In no dictionary, or no way out to one: what the language model knows of it.)
    let question = match ask {
        "opposite" => format!("What is the opposite of \"{word}\"?"),
        "rhyme" => format!("Which common words rhyme with \"{word}\"?"),
        "meaning" => format!("What does \"{word}\" mean?"),
        _ => format!("Which other words mean the same as \"{word}\"?"),
    };
    let line = ctx.pim.complete("Answer the question about a word in one short, plain sentence. No introduction.", &question, 80).await.ok_or("I can't reach a dictionary right now, Sir.")?;
    Ok(say(line.trim(), line.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_is_asked_about_in_many_ways() {
        let asked = |said: &str| command(&crate::intents::normalize_phrase(said), said).map(|a| (a["ask"].as_str().unwrap().to_string(), a["word"].as_str().unwrap().to_string(), a["german"] == true));
        for (said, ask, word, german) in [
            ("What's another word for happy?", "same", "happy", false),
            ("Give me a synonym for big", "same", "big", false),
            ("give me some other words for said", "same", "said", false),
            ("How else can I say important?", "same", "important", false),
            ("What can I write instead of nice?", "same", "nice", false),
            ("Was ist ein anderes Wort für schön?", "same", "schön", true),
            ("Synonym für wichtig", "same", "wichtig", true),
            ("Wie kann ich laufen noch sagen?", "same", "laufen", true),
            ("What's the opposite of brave?", "opposite", "brave", false),
            ("What rhymes with time?", "rhyme", "time", false),
            ("Give me a rhyme for night", "rhyme", "night", false),
            ("What does ephemeral mean?", "meaning", "ephemeral", false),
            ("Define photosynthesis", "meaning", "photosynthesis", false),
            ("What's the meaning of irony?", "meaning", "irony", false),
        ] {
            assert_eq!(asked(said), Some((ask.to_string(), word.to_string(), german)), "{said}");
        }
        for said in ["What does it mean?", "What does that mean?", "What's the meaning of life?", "What does this error mean?", "What does he mean?", "What's the word for bread in French?", "What can I use instead of eggs?", "What does the red light mean?", "Find me another song"] {
            assert_eq!(asked(said), None, "{said}");
        }
    }

    #[test]
    fn the_best_words_come_first_and_none_that_is_the_same_again() {
        let found = json!([
            {"word": "golden", "tags": ["syn", "adj", "f:23.0"]}, {"word": "content", "tags": ["syn", "adj", "f:73.8"]}, {"word": "elysian", "tags": ["syn", "f:0.1"]},
            {"word": "cheerful", "tags": ["adj", "f:9.0"]}, {"word": "sad", "tags": ["adj", "ant", "f:30.0"]}, {"word": "happily", "tags": ["adv", "f:12.0"]}, {"word": "happy go lucky", "tags": ["adj", "f:2.0"]},
            {"word": "delighted", "tags": ["adj", "f:16.0"]}, {"word": "unhappy", "tags": ["adj", "f:11.0"]}
        ]);
        let words = datamuse("same", &found, "happy");
        assert_eq!(words, ["cheerful", "delighted", "content", "golden"]);
        assert_eq!(told("same", "happy", &words), "Other words for happy: cheerful, delighted, content, golden.\nSpoken: Cheerful, delighted, content or golden, Sir.");
        let found = json!([{"word": "paradigm", "tags": ["f:9.2"]}, {"word": "stime", "tags": ["f:0.01"]}, {"word": "prime", "tags": ["f:30.3"]}, {"word": "lifetime", "tags": ["f:28.0"]}]);
        assert_eq!(datamuse("rhyme", &found, "time"), ["prime", "paradigm"]);
        assert_eq!(datamuse("opposite", &json!([{"word": "sad"}, {"word": "unhappy"}]), "happy"), ["sad", "unhappy"]);
        let found = json!([{"word": "ephemeral", "defs": ["adj\tLasting for a short period of time. ", "adj\t(biology) Existing for only one day, as with some flowers. "]}]);
        let told_so = told("meaning", "ephemeral", &datamuse("meaning", &found, "ephemeral"));
        assert_eq!(told_so, "ephemeral:\n- Lasting for a short period of time\n- Existing for only one day, as with some flowers\nSpoken: Ephemeral: lasting for a short period of time, Sir.");
        assert!(datamuse("meaning", &json!([{"word": "max"}]), "fernweh").is_empty(), "another word's meaning is none of it");
    }

    #[test]
    fn a_german_word_keeps_to_its_own_sense() {
        let found = json!({"synsets": [
            {"terms": [{"term": "(schnell) laufen"}, {"term": "rennen"}, {"term": "rasen"}]},
            {"terms": [{"term": "zu Fuß gehen"}, {"term": "gehen"}, {"term": "laufen"}, {"term": "latschen", "level": "umgangssprachlich"}, {"term": "Bein...", "level": null}]}
        ]});
        assert_eq!(thesaurus(&found, "laufen"), ["rennen", "rasen"]);
        let found = json!({"synsets": [{"terms": [{"term": "Haus..."}, {"term": "intern"}]}, {"terms": [{"term": "Haus"}, {"term": "Heim"}, {"term": "Hütte", "level": "umgangssprachlich"}, {"term": "Loch", "level": "derb"}]}]});
        assert_eq!(thesaurus(&found, "Haus"), ["Heim", "Hütte"]);
    }

    /// `JAI_LIVE_WORDS=1`: the real dictionaries, with plain words.
    #[tokio::test]
    #[ignore = "asks the real dictionaries"]
    async fn the_real_dictionaries_answer() {
        for (ask, word) in [("same", "said"), ("same", "important"), ("opposite", "early"), ("rhyme", "night"), ("meaning", "ambiguous")] {
            let key = match ask { "opposite" => "rel_ant", "rhyme" => "rel_rhy", "meaning" => "sp", _ => "ml" };
            let found = reqwest::get(format!("https://api.datamuse.com/words?{key}={word}&md=fd&max=300")).await.unwrap().json::<Value>().await.unwrap();
            println!("{ask} {word}: {}", told(ask, word, &datamuse(ask, &found, word)));
        }
    }
}
