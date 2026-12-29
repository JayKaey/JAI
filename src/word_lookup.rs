//! Words for homework: "What's another word for happy?", "What's the opposite of brave?", "What
//! rhymes with time?", "What does ephemeral mean?". Looked up, never the language model's guess:
//! English in Datamuse, German synonyms in OpenThesaurus, German meanings, opposites and rhymes and
//! single words in other languages in Wiktionary. Only the word itself is sent there.

use crate::kit::say;
use crate::tools::ToolContext;
use crate::pattern::{re, Regex};
use serde_json::{json, Value};
use std::sync::LazyLock;
use std::time::Duration;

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
        ("opposite", true, format!(r"{GIVE}(?:(?:das|ein) )?gegenteil (?:von|zu|für) {W}")),
        ("rhyme", true, format!(r"(?:was|welche[sr]? wort|welche wörter) reim(?:t|en) sich (?:auf|mit) {W}")),
        ("rhyme", true, format!(r"{GIVE}(?:(?:einen?|ein paar) )?(?:reime?|reimwort|reimwörter) (?:auf|zu|für) {W}")),
        ("meaning", true, format!(r"(?:was (?:heißt|bedeutet) (?:eigentlich )?{W}|(?:was ist )?die bedeutung von {W1}|definiere {W2})", W1 = W.replace("<w>", "<w1>"), W2 = W.replace("<w>", "<w2>"))),
        ("meaning", false, format!(r"(?:what does {W} mean|(?:whats|what is) the (?:meaning|definition) of {W1}|define {W2})", W1 = W.replace("<w>", "<w1>"), W2 = W.replace("<w>", "<w2>"))),
    ]
    .into_iter()
    .map(|(ask, german, said)| (ask, german, re(&format!("^(?:{said})$"))))
    .collect()
});

/// (What only points at something is no word: "what does it mean?", "the meaning of life".)
const POINTS: &[&str] = &[
    "it", "that", "this", "these", "those", "them", "he", "she", "they", "we", "you", "me", "my", "your", "his", "her", "our", "their", "life", "everything", "the", "an", "all", "in", "on", "es", "das", "dies", "sir", "jai", "sie", "ihn",
    "dieses", "diese", "dieser", "der", "die", "hier", "denn", "mein", "meine", "dein", "ein", "eine", "dir", "mir", "er",
    "light", "error", "message", "icon", "symbol", "sign", "zeichen", "fehler", "meldung", "licht",
];

pub fn command(s: &str, original: &str) -> Option<Value> {
    let (ask, german, word) = ASKED.iter().find_map(|(ask, german, said)| {
        let c = said.captures(s)?;
        Some((*ask, *german, ["w", "w1", "w2"].iter().find_map(|name| c.name(name))?.as_str().to_string()))
    })?;
    // ("What does the light mean?" is about a lamp; "another word for light" is about the word.)
    let points = |part: &str| POINTS.iter().take(if ask == "meaning" { POINTS.len() } else { POINTS.len() - 10 }).any(|other| *other == part);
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

// ------------------------------------------------------------------- Wiktionary ----

/// How long a dictionary may take before he answers without it.
const WAIT: Duration = Duration::from_secs(5);

/// The entries of a word in a language's Wiktionary, the way it was said first: German nouns stand there with a
/// capital, and a word with many translations keeps them on a page of their own.
async fn pages(tongue: &str, word: &str) -> Vec<String> {
    let low = word.to_lowercase();
    entries(tongue, &format!("{low}|{}|{low}/translations", crate::kit_voice::capitalised(&low)), word).await
}

async fn entries(tongue: &str, titles: &str, first: &str) -> Vec<String> {
    let asked = [("action", "query"), ("prop", "revisions"), ("rvprop", "content"), ("rvslots", "main"), ("format", "json"), ("formatversion", "2"), ("titles", titles)];
    let Ok(url) = reqwest::Url::parse_with_params(&format!("https://{tongue}.wiktionary.org/w/api.php"), &asked) else { return Vec::new() };
    let Ok(found) = crate::live_layers::get_json_within(url.as_str(), WAIT).await else { return Vec::new() };
    // (Where there is a page of translations, the word's own has only the rest of them: "house" is a verb there.)
    let place = |title: &str| if title.ends_with("/translations") { 0 } else { 1 + u8::from(title != first) };
    let text = |page: &Value| Some((place(page["title"].as_str()?), page["revisions"][0]["slots"]["main"]["content"].as_str()?.to_string()));
    let mut found: Vec<(u8, String)> = found["query"]["pages"].as_array().into_iter().flatten().filter_map(text).collect();
    found.sort_by_key(|(place, _)| *place);
    found.into_iter().map(|(_, text)| text).collect()
}

/// An entry's parts by their language: "Deutsch" or "Englisch" in the German one, "German" in the English.
fn parts(page: &str) -> Vec<(String, &str)> {
    static HEAD: LazyLock<Regex> = LazyLock::new(|| re(r"(?m)^==([^=\n][^\n]*?)==[ \t]*$"));
    static TONGUE: LazyLock<Regex> = LazyLock::new(|| re(r"\{\{Sprache\|([^{}|]+)"));
    let heads: Vec<(usize, usize, String)> = HEAD
        .captures_iter(page)
        .filter_map(|c| {
            let whole = c.get(0)?;
            Some((whole.start(), whole.end(), TONGUE.captures(&c[1]).map_or_else(|| c[1].trim().to_string(), |tongue| tongue[1].to_string())))
        })
        .collect();
    heads.iter().enumerate().map(|(i, (_, from, tongue))| (tongue.clone(), &page[*from..heads.get(i + 1).map_or(page.len(), |next| next.0)])).collect()
}

/// A line of an entry as plain words: links as what they show, notes and templates gone.
fn plain(line: &str) -> String {
    static MARKS: LazyLock<Vec<(Regex, &str)>> = LazyLock::new(|| {
        [
            (r"<ref[^>]*/>|<ref[^>]*>.*?</ref>|<!--.*?-->|<[^>]+>", ""),
            (r"\{\{(?:l|m|link|mention|Ü)\|[^{}|]*\|([^{}|]+)[^{}]*\}\}", "$1"),
            (r"\{\{[^{}]*\}\}", ""),
            (r"\{\{[^{}]*\}\}", ""),
            (r"\[\[(?:[^\[\]|]*\|)?([^\[\]|]*)\]\]", "$1"),
            (r"'{2,}", ""),
            (r"^(?::\[[^\]]*\]|#)", ""),
            (r"\s*\([^()]*\)", ""),
            (r"\s+", " "),
            (r" ([,;.:])", "$1"),
            (r"^[\s,;:.]+|[\s,;:.]+$", ""),
        ]
        .into_iter()
        .map(|(mark, to)| (re(mark), to))
        .collect()
    });
    MARKS.iter().fold(line.to_string(), |line, (mark, to)| mark.replace_all(&line, *to).into_owned())
}

/// What a part of an entry says its word means.
fn meanings(part: &str) -> Vec<String> {
    let rows: Vec<&str> = match part.split_once("{{Bedeutungen}}") {
        Some((_, told)) => told.lines().skip(1).take_while(|line| !line.trim().is_empty()).filter(|line| line.starts_with(":[")).collect(),
        None => part.lines().filter(|line| line.starts_with("# ")).collect(),
    };
    rows.into_iter().map(plain).filter(|line| line.chars().count() > 1).collect()
}

/// The linked words below a heading of a German entry ("{{Gegenwörter}}"), each once.
fn linked(text: &str, word: &str) -> Vec<String> {
    static LINK: LazyLock<Regex> = LazyLock::new(|| re(r"\[\[(?:[^\[\]|]*\|)?([^\[\]|:]+)\]\]"));
    let mut words: Vec<String> = Vec::new();
    for c in LINK.captures_iter(text) {
        if !words.iter().any(|have| *have == c[1]) && c[1].to_lowercase() != word.to_lowercase() {
            words.push(c[1].to_string());
        }
    }
    words
}

/// What stands under a heading of a German entry, up to the next one.
fn below<'a>(part: &'a str, heading: &str) -> &'a str {
    let told = part.split_once(heading).map_or("", |(_, told)| told);
    told.split("\n\n").next().unwrap_or("")
}

/// A German word's meaning, opposite or rhymes.
async fn german_entry(ask: &str, word: &str) -> Vec<String> {
    let found = pages("de", word).await;
    let mut all: Vec<(String, &str)> = found.iter().flat_map(|page| parts(page)).collect();
    all.sort_by_key(|(tongue, _)| tongue != "Deutsch");
    let mut told = match ask {
        "opposite" => all.iter().map(|(_, part)| linked(below(part, "{{Gegenwörter}}"), word)).find(|words| !words.is_empty()).unwrap_or_default(),
        "rhyme" => {
            static SOUND: LazyLock<Regex> = LazyLock::new(|| re(r"\{\{Reim\|([^{}|]+)\|Deutsch"));
            let Some(sound) = all.iter().find_map(|(_, part)| Some(SOUND.captures(part)?[1].to_string())) else { return Vec::new() };
            let rhymes = entries("de", &format!("Reim:Deutsch:-{sound}"), "").await.concat();
            let words = linked(rhymes.split_once("Reimwörter").map_or("", |(_, words)| words), word);
            by_use(words).await
        }
        _ => all.iter().map(|(_, part)| meanings(part)).find(|told| !told.is_empty()).unwrap_or_default(),
    };
    told.truncate(if ask == "meaning" { 3 } else { SHOWN });
    told
}

/// The words people use most first: they have the longest entries. ("maus" and "Maus" are one here.)
async fn by_use(words: Vec<String>) -> Vec<String> {
    let mut long: Vec<(u64, String)> = Vec::new();
    // (Fifty at a time is what it answers.)
    for some in words.chunks(50).take(2) {
        let titles = some.join("|");
        let asked = [("action", "query"), ("prop", "info"), ("format", "json"), ("formatversion", "2"), ("titles", &titles)];
        let Ok(url) = reqwest::Url::parse_with_params("https://de.wiktionary.org/w/api.php", &asked) else { return words };
        let Ok(found) = crate::live_layers::get_json_within(url.as_str(), WAIT).await else { break };
        long.extend(found["query"]["pages"].as_array().into_iter().flatten().filter_map(|page| Some((page["length"].as_u64()?, page["title"].as_str()?.to_string()))));
    }
    long.sort_by_key(|(length, _)| std::cmp::Reverse(*length));
    let mut best: Vec<String> = Vec::new();
    for (_, word) in long {
        if !best.iter().any(|have| have.to_lowercase() == word.to_lowercase()) {
            best.push(word);
        }
    }
    if best.is_empty() { words } else { best }
}

/// The languages he translates single words into, as the English and the German Wiktionary call them, and
/// whether their script needs its sound beside it.
const TONGUES: &[(&str, &str, &str, bool)] = &[
    ("French", "fr", "fr", false), ("Spanish", "es", "es", false), ("Italian", "it", "it", false), ("Portuguese", "pt", "pt", false), ("Dutch", "nl", "nl", false), ("Polish", "pl", "pl", false),
    ("Turkish", "tr", "tr", false), ("Swedish", "sv", "sv", false), ("Norwegian", "nb", "no", false), ("Danish", "da", "da", false), ("Finnish", "fi", "fi", false), ("Czech", "cs", "cs", false),
    ("Hungarian", "hu", "hu", false), ("Romanian", "ro", "ro", false), ("Latin", "la", "la", false), ("Irish", "ga", "ga", false), ("Esperanto", "eo", "eo", false), ("Russian", "ru", "ru", true),
    ("Ukrainian", "uk", "uk", true), ("Greek", "el", "el", true), ("Arabic", "ar", "ar", true), ("Hebrew", "he", "he", true), ("Persian", "fa", "fa", true), ("Hindi", "hi", "hi", true),
    ("Chinese", "cmn", "zh", true), ("Japanese", "ja", "ja", true), ("Korean", "ko", "ko", true), ("Thai", "th", "th", true),
];

/// A language's word under an entry's translations: the first of the first sense that has one.
fn translation(page: &str, code: &str, sounded: bool) -> Option<String> {
    let one = re(&format!(r"\{{\{{(?:tt?\+?|Üt?)\|{code}\|([^{{}}|]+)((?:\|[^{{}}]*)?)\}}\}}"));
    static SOUND: LazyLock<Regex> = LazyLock::new(|| re(r"\|(?:tr=)?([^|={}]*\p{Latin}[^|={}]*)"));
    page.lines().take_while(|line| !line.contains("{{checktrans-top")).find_map(|line| {
        let c = one.captures(line)?;
        let word = plain(&c[1]);
        if !sounded {
            return Some(word);
        }
        // ("ちょう, chō": how it is said stands last.)
        let sound = SOUND.captures(&c[2])?[1].rsplit(',').next()?.trim().to_string();
        (sound.len() > 1).then(|| format!("{word} ({sound})"))
    })
}

/// What a foreign word means, as few words: "obwohl, obgleich" out of "obwohl, obgleich; auch: obzwar, …".
fn in_short(told: &[String]) -> String {
    let mut words: Vec<&str> = Vec::new();
    for (i, sense) in told.iter().enumerate().take(3) {
        for word in sense.split([',', ';']).map(|word| word.trim().trim_start_matches("auch:").trim()).filter(|word| !word.is_empty()).take(if i == 0 { 2 } else { 1 }) {
            // (A second sense told at length is no word for it: "any insect of the order …".)
            if !words.contains(&word) && words.len() < 3 && (words.is_empty() || word.split(' ').count() <= 3) {
                words.push(word);
            }
        }
    }
    words.join(", ")
}

/// One word in another language out of a dictionary, never the small model's guess: "although" in German is
/// "obwohl, obgleich". None: more than a word, or in no dictionary. (`german`: he asked in German.)
pub async fn translated(words: &str, into: &str, german: bool) -> Option<String> {
    static ONE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:(?:the word|das wort|the|an?|to|der|die|das|den|eine?|einen) )?(\p{L}[\p{L}'’-]+)$"));
    let word = ONE.captures(words.trim().trim_matches(['"', '“', '”', '„', '.', '?', '!']))?[1].to_string();
    let found = match into {
        "English" | "German" => {
            let (tongue, own, order) = if into == "English" { ("en", "English", ["German", "French", "Latin", "Spanish", "Italian"]) } else { ("de", "Deutsch", ["Englisch", "Französisch", "Latein", "Spanisch", "Italienisch"]) };
            let found = pages(tongue, &word).await;
            let mut all: Vec<(String, &str)> = found.iter().flat_map(|page| parts(page)).filter(|(tongue, _)| tongue != own).collect();
            all.sort_by_key(|(tongue, _)| order.iter().position(|first| first == tongue).unwrap_or(order.len()));
            let told = all.iter().map(|(_, part)| in_short(&meanings(part))).find(|told| !told.is_empty()).unwrap_or_default();
            if told.is_empty() && into == "German" { pages("en", &word).await.iter().find_map(|page| translation(page, "de", false)).unwrap_or_default() } else { told }
        }
        _ => {
            let (_, there, here, sounded) = TONGUES.iter().find(|(name, ..)| *name == into)?;
            let mut told = String::new();
            for (tongue, code) in if german { [("de", here), ("en", there)] } else { [("en", there), ("de", here)] } {
                told = pages(tongue, &word).await.iter().find_map(|page| translation(page, code, *sounded)).unwrap_or_default();
                if !told.is_empty() {
                    break;
                }
            }
            told
        }
    };
    (!found.is_empty() && found.chars().count() < 120).then_some(found)
}

/// All a word can mean: an English one in German, one of another language in English. Empty where the dictionary has no
/// such word or does not answer.
pub async fn means(word: &str, tongue: &str) -> Vec<String> {
    static GERMAN: LazyLock<Regex> = LazyLock::new(|| re(r"\{\{tt?\+?\|de\|([^{}|]+)"));
    let found = pages("en", word).await;
    let told: Vec<String> = if tongue == "English" {
        found.iter().flat_map(|page| GERMAN.captures_iter(page)).map(|c| plain(&c[1])).collect()
    } else {
        let told = found.iter().flat_map(|page| parts(page)).filter(|(own, _)| own == tongue).flat_map(|(_, part)| meanings(part));
        told.flat_map(|line| line.split([',', ';']).map(|one| one.trim().to_string()).collect::<Vec<_>>()).collect()
    };
    let mut right: Vec<String> = Vec::new();
    for one in told.into_iter().filter(|one| !one.is_empty() && one.split(' ').count() < 5) {
        if !right.contains(&one) {
            right.push(one);
        }
    }
    right
}

/// How many words he shows, and how many of them he says.
const SHOWN: usize = 8;
const SAID: usize = 4;

/// The answer: the list to read, and its best to hear.
fn told(ask: &str, word: &str, found: &[String], german: bool) -> String {
    if ask == "meaning" {
        let first = &found[0];
        let lines = found.iter().map(|line| format!("- {line}")).collect::<Vec<_>>().join("\n");
        let mut low = first.chars();
        // (A German noun keeps its capital.)
        let low = if german { first.clone() } else { low.next().map_or(String::new(), |c| c.to_lowercase().chain(low).collect()) };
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
    if german && ask != "same" {
        let found = german_entry(ask, word).await;
        if !found.is_empty() {
            return Ok(told(ask, word, &found, true));
        }
    }
    let url = match (german, ask) {
        (true, _) => url("https://www.openthesaurus.de/synonyme/search", &[("q", word), ("format", "application/json")]),
        (_, "opposite") => url("https://api.datamuse.com/words", &[("rel_ant", &low), ("max", "20")]),
        (_, "rhyme") => url("https://api.datamuse.com/words", &[("rel_rhy", &low), ("md", "f"), ("max", "120")]),
        (_, "meaning") => url("https://api.datamuse.com/words", &[("sp", &low), ("md", "d"), ("max", "1")]),
        _ => url("https://api.datamuse.com/words", &[("ml", &low), ("md", "f"), ("max", "300")]),
    }?;
    let found = crate::live_layers::get_json(&url).await.map(|found| if german { thesaurus(&found, word) } else { datamuse(ask, &found, &low) });
    if let Some(found) = found.ok().filter(|found| !found.is_empty() && (!german || ask == "same")) {
        return Ok(told(ask, word, &found, german));
    }
    // ("What does Fernweh mean?": a word of another language, told in English.)
    if let Some(found) = if ask == "meaning" && !german { translated(word, "English", false).await } else { None } {
        return Ok(told(ask, word, &[found], false));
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
            ("Was ist das Gegenteil von mutig?", "opposite", "mutig", true),
            ("Gegenteil von groß", "opposite", "groß", true),
            ("Was reimt sich auf Haus?", "rhyme", "Haus", true),
            ("Was bedeutet Fernweh?", "meaning", "Fernweh", true),
            ("Was heißt eigentlich Resilienz?", "meaning", "Resilienz", true),
        ] {
            assert_eq!(asked(said), Some((ask.to_string(), word.to_string(), german)), "{said}");
        }
        for said in ["Was heißt das?", "Was bedeutet das Zeichen?", "Was bedeutet dieser Fehler?", "Was heißt although auf Deutsch?", "What does it mean?", "What does that mean?", "What's the meaning of life?", "What does this error mean?", "What does he mean?", "What's the word for bread in French?", "What can I use instead of eggs?", "What does the red light mean?", "Find me another song"] {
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
        assert_eq!(told("same", "happy", &words, false), "Other words for happy: cheerful, delighted, content, golden.\nSpoken: Cheerful, delighted, content or golden, Sir.");
        let found = json!([{"word": "paradigm", "tags": ["f:9.2"]}, {"word": "stime", "tags": ["f:0.01"]}, {"word": "prime", "tags": ["f:30.3"]}, {"word": "lifetime", "tags": ["f:28.0"]}]);
        assert_eq!(datamuse("rhyme", &found, "time"), ["prime", "paradigm"]);
        assert_eq!(datamuse("opposite", &json!([{"word": "sad"}, {"word": "unhappy"}]), "happy"), ["sad", "unhappy"]);
        let found = json!([{"word": "ephemeral", "defs": ["adj\tLasting for a short period of time. ", "adj\t(biology) Existing for only one day, as with some flowers. "]}]);
        let told_so = told("meaning", "ephemeral", &datamuse("meaning", &found, "ephemeral"), false);
        assert!(told("meaning", "Fernweh", &["Sehnsucht nach der Ferne".to_string()], true).ends_with("Spoken: Fernweh: Sehnsucht nach der Ferne, Sir."));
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

    #[test]
    fn an_entry_is_read_by_its_languages() {
        let page = "{{Siehe auch|[[amaré]]}}\n== although ({{Sprache|Englisch}}) ==\n=== {{Wortart|Konjunktion|Englisch}} ===\n\n{{Bedeutungen}}\n:[1] {{K|Subjunktion|spr=en}} [[obwohl]], [[obgleich]]; ''auch:'' [[obzwar]], [[wenn auch]]\n:[2] [[trotzdem]]<ref>Ein Buch</ref> (selten)\n\n{{Synonyme}}\n:[1] [[though]]\n\n== although ({{Sprache|Deutsch}}) ==\n{{Gegenwörter}}\n:[1] [[klein]], [[winzig|winzige]], [[klein]]\n\n{{Beispiele}}\n:[1] [[nichts]]\n";
        let all = parts(page);
        assert_eq!(all.iter().map(|(tongue, _)| tongue.as_str()).collect::<Vec<_>>(), ["Englisch", "Deutsch"]);
        assert_eq!(meanings(all[0].1), ["obwohl, obgleich; auch: obzwar, wenn auch", "trotzdem"]);
        assert_eq!(in_short(&meanings(all[0].1)), "obwohl, obgleich, trotzdem");
        assert_eq!(linked(below(all[1].1, "{{Gegenwörter}}"), "groß"), ["klein", "winzige"]);
        let page = "==German==\n===Noun===\n{{de-noun|m}}\n\n# [[butterfly]] {{gloss|insect}}\n#: {{ux|de|x|y}}\n# {{lb|de|swimming}} [[butterfly stroke|butterfly]]\n\n==English==\n# none";
        assert_eq!(in_short(&meanings(parts(page)[0].1)), "butterfly");
    }

    #[test]
    fn the_first_word_of_the_first_sense_is_the_translation() {
        let page = "{{trans-top|to obtain}}\n* French: {{t+|fr|obtenir}}, {{t+|fr|avoir}}\n* German: {{t+|de|besorgen}}\n{{trans-bottom}}\n{{trans-top|to receive}}\n* French: {{t+|fr|[[recevoir]]}}\n{{trans-top|a game}}\n* French: {{t|fr|le papa et la maman}}\n* Spanish: {{tt+|es|casa|f}}, {{t+|es|casalicio|m}}\n* Japanese: {{t+|ja|受け取る|tr=うけとる, uketoru}}\n{{checktrans-top}}\n* French: {{t+check|fr|nada}}, {{t|fr|rien}}";
        assert_eq!(translation(page, "fr", false).as_deref(), Some("obtenir"));
        assert_eq!(translation(page, "es", false).as_deref(), Some("casa"));
        assert_eq!(translation(page, "ja", true).as_deref(), Some("受け取る (uketoru)"));
        assert!(translation(page, "ru", true).is_none());
        let page = "{{Ü-Tabelle|1|G=Insekt|Ü-Liste=\n*{{fr}}: {{Ü|fr|papillon}} {{m}}\n*{{ja}}: {{Üt|ja|蝶|ちょう, chō}}\n}}";
        assert_eq!((translation(page, "fr", false).as_deref(), translation(page, "ja", true).as_deref()), (Some("papillon"), Some("蝶 (chō)")));
    }

    /// `JAI_LIVE_WORDS=1`: the real dictionaries, with plain words.
    #[tokio::test]
    #[ignore = "asks the real dictionaries"]
    async fn the_real_wiktionary_answers() {
        // (`JAI_LIVE_WORDS="house:French,rhyme:Haus"`: more than ten questions in a row are refused.)
        let asked = std::env::var("JAI_LIVE_WORDS").unwrap_or_default();
        for (one, other) in asked.split(',').filter_map(|pair| pair.split_once(':')) {
            if matches!(one, "opposite" | "rhyme" | "meaning") {
                let found = german_entry(one, other).await;
                println!("{one} {other}: {}", if found.is_empty() { "nothing".to_string() } else { told(one, other, &found, true) });
            } else {
                println!("{one} in {other}: {:?}", translated(one, other, one.starts_with(char::is_uppercase)).await);
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    }

    /// `JAI_LIVE_WORDS=1`: the real dictionaries, with plain words.
    #[tokio::test]
    #[ignore = "asks the real dictionaries"]
    async fn the_real_dictionaries_answer() {
        for (ask, word) in [("same", "said"), ("same", "important"), ("opposite", "early"), ("rhyme", "night"), ("meaning", "ambiguous")] {
            let key = match ask { "opposite" => "rel_ant", "rhyme" => "rel_rhy", "meaning" => "sp", _ => "ml" };
            let found = reqwest::get(format!("https://api.datamuse.com/words?{key}={word}&md=fd&max=300")).await.unwrap().json::<Value>().await.unwrap();
            println!("{ask} {word}: {}", told(ask, word, &datamuse(ask, &found, word), false));
        }
    }
}
