//! "Make flashcards about photosynthesis" (2027-01-02): sentences of a text, of Wikipedia or one Sir copied, each with a gap. The language
//! model only chooses the sentence and the word to leave out, so that nobody learns what a model made up.

use crate::pattern::{re, Regex};
use crate::tools::ToolContext;
use serde_json::{json, Value};
use std::sync::LazyLock;
use std::time::Duration;

/// How many sentences one question to the model holds, and how many cards it gives.
const PART: usize = 14;
const EACH: usize = 5;

/// "Make me ten flashcards about cells", "mach Karteikarten über die Zelle", "make flashcards from what I copied" (`s`: small letters).
pub fn command(s: &str) -> Option<Value> {
    static ABOUT: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:(?:make|create|write|generate|build|give)(?: me)?(?: some)?(?: (?P<n>\d{1,2}|five|ten|fifteen|twenty))?(?: new)? (?:flash ?cards|study cards) (?:about|on|for|from|of|out of) (?P<topic>.+?)",
            r"|(?:mach|mache|erstelle?|schreibe?)(?: mir)?(?: ein paar)?(?: (?P<n2>\d{1,2}|fünf|zehn|fünfzehn|zwanzig))?(?: neue)? (?:karteikarten|lernkarten) (?:über|zu|zum|zur|für|aus) (?P<topic2>.+?))(?: please| bitte)?$"
        ))
    });
    let c = ABOUT.captures(s)?;
    let german = c.name("topic2").is_some();
    let topic = c.name("topic").or(c.name("topic2"))?.as_str().trim();
    let n = c.name("n").or(c.name("n2")).map_or(10, |n| match n.as_str() {
        "five" | "fünf" => 5,
        "ten" | "zehn" => 10,
        "fifteen" | "fünfzehn" => 15,
        "twenty" | "zwanzig" => 20,
        figures => figures.parse().unwrap_or(10),
    });
    // (What is in a picture is for who reads it, and "it" is the photo he has just been shown.)
    if topic.split(" ").any(|word| ["screenshot", "picture", "photo", "bildschirmfoto", "foto", "bild"].contains(&word)) || ["it", "that", "them", "daraus", "davon"].contains(&topic) {
        return None;
    }
    let copied = ["this", "this text", "that text", "the clipboard", "my clipboard", "what i copied", "what i just copied", "the copied text", "the text i copied", "diesem text", "dem kopierten text", "dem kopierten", "der zwischenablage"].contains(&topic);
    let bare = ["the topic ", "the ", "my ", "dem thema ", "das thema ", "die ", "der ", "den ", "das ", "dem "].iter().find_map(|small| topic.strip_prefix(small)).unwrap_or(topic);
    Some(if copied { json!({ "action": "make", "from": "clipboard", "count": n }) } else { json!({ "action": "make", "topic": bare, "count": n, "german": german }) })
}

/// The sentences of a text that stand for themselves: no headings, none too long to learn, none about "it" or "this".
fn sentences(text: &str) -> Vec<String> {
    static ENDS: LazyLock<Regex> = LazyLock::new(|| re(r"(\p{Ll}{2}|\p{Lu}{2}|[)\d%])([.!?])\s+(\p{Lu})"));
    static LEANS: LazyLock<Regex> = LazyLock::new(|| re(r"^(?i:it|its|this|these|that|those|they|their|he|she|his|her|such|here|there|both|however|also|thus|then|but|and|dies\w*|er|sie|es|ihre?|dabei|dadurch|dazu|daher|dort|hier|damit|diese\w*|solche|beide|jedoch|außerdem|zudem|meist)\b"));
    let whole = text.lines().map(str::trim).filter(|line| !line.starts_with("==")).collect::<Vec<_>>().join("\n");
    let apart = ENDS.replace_all(&whole, "$1$2\n$3");
    let even = |line: &str| line.matches('(').count() == line.matches(')').count();
    apart.lines().map(str::trim).filter(|line| (45..=230).contains(&line.chars().count()) && line.ends_with('.') && even(line) && !LEANS.is_match(line)).map(str::to_string).collect()
}

/// The gap in a card's sentence, as it is written; aloud it is `said`.
pub const GAP: &str = "[ … ]";

/// A card's front as he says it.
pub fn said(front: &str) -> String {
    if front.contains(GAP) { front.replace(GAP, if crate::phonemizer::sentence_is_german(front) { "Lücke" } else { "blank" }) } else { front.to_string() }
}

/// The card of a word that is to be known: the sentence it stands in, with a gap in its place. (The model chooses the word and no more, so
/// whatever a card says stood in the text. Questions it worded itself were wrong in three of fifteen: "How many cells has the human body?
/// Several hundred.", where the text had several hundred kinds of them.)
fn gap(word: &str, number: Option<usize>, sentences: &[String]) -> Option<(usize, String, String)> {
    let word = word.trim().trim_matches(['"', '“', '”', '„', '*', '.', ' ']);
    if !(3..=48).contains(&word.chars().count()) || word.split_whitespace().count() > 5 {
        return None;
    }
    let small = word.to_lowercase();
    let stands = |k: &usize| sentences.get(*k).is_some_and(|sentence| sentence.to_lowercase().matches(&small).count() == 1);
    // (Its number is often muddled: then the first sentence that has the word.)
    let k = number.filter(stands).or_else(|| (0..sentences.len()).find(stands))?;
    let sentence = &sentences[k];
    let at = sentence.char_indices().map(|(at, _)| at).find(|at| sentence[*at..].to_lowercase().starts_with(&small))?;
    let end = at + sentence[at..].char_indices().nth(word.chars().count()).map_or(sentence.len() - at, |(end, _)| end);
    // (A whole word, or the end of one: of "Zellen" no card asks for "Zelle".)
    let inner = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    if inner(sentence[..at].chars().next_back()) || inner(sentence[end..].chars().next()) {
        return None;
    }
    let front = format!("{}{GAP}{}", &sentence[..at], &sentence[end..]);
    (front.split_whitespace().count() >= 7).then(|| (k, front, sentence[at..end].to_string()))
}

/// The cards in what the model wrote: "3 | cellulose", a line for each.
fn read(reply: &str, sentences: &[String]) -> Vec<(String, String)> {
    let mut used = Vec::new();
    let lines = reply.lines().filter_map(|line| line.split_once('|'));
    lines
        .filter_map(|(number, word)| {
            let number = number.chars().filter(char::is_ascii_digit).collect::<String>().parse::<usize>().ok().and_then(|n| n.checked_sub(1));
            let (k, front, back) = gap(word, number, sentences)?;
            (!used.contains(&k)).then(|| {
                used.push(k);
                (front, back)
            })
        })
        .collect()
}

/// What the model is asked about some sentences, in the language of the cards.
fn wish(sentences: &[String], german: bool) -> String {
    let all: Vec<String> = sentences.iter().enumerate().map(|(k, sentence)| format!("{}. {sentence}", k + 1)).collect();
    let ask = if german {
        "Aus diesen Sätzen werden Lückentexte für eine Klassenarbeit. Wähle die fünf wichtigsten Sätze. Schreibe für jeden eine Zeile: seine Nummer, dann \" | \", dann die ein bis drei Wörter aus diesem Satz, die man wissen muss.\n\nBeispiel: 3 | Cellulose"
    } else {
        "These sentences become gap texts for a school exam. Choose the five most important ones. Write one line for each: its number, then \" | \", then the one to three words of that sentence that one has to know.\n\nExample: 3 | cellulose"
    };
    format!("{ask}\n\n{}", all.join("\n"))
}

/// The lines of a printed page as running text: a word cut at a line's end is whole again.
fn unwrapped(text: &str) -> String {
    text.lines().map(str::trim).filter(|line| !line.is_empty()).fold(String::new(), |mut all, line| {
        if all.ends_with('-') && line.starts_with(char::is_lowercase) {
            all.pop();
        } else if !all.is_empty() {
            all.push(' ');
        }
        all + line
    })
}

/// Wikipedia's article on it: its title and its text. (No page that only lists what a word can mean: "Zelle" had given cards about a spy.)
async fn article(topic: &str, german: bool) -> Option<(String, String)> {
    let host = if german { "https://de.wikipedia.org/w/api.php" } else { "https://en.wikipedia.org/w/api.php" };
    let ask = |query: Vec<(&'static str, String)>| async move { crate::websearch::HTTP.get(host).query(&query).send().await.ok()?.error_for_status().ok()?.json::<Value>().await.ok() };
    let found = ask(vec![("action", "query".into()), ("generator", "search".into()), ("gsrsearch", topic.into()), ("gsrlimit", "8".into()), ("prop", "pageprops".into()), ("ppprop", "disambiguation".into()), ("format", "json".into())]).await?;
    let title = an_article(&found)?;
    let page = ask(vec![("action", "query".into()), ("prop", "extracts".into()), ("explaintext", "1".into()), ("redirects", "1".into()), ("titles", title.clone()), ("format", "json".into())]).await?;
    let text = page["query"]["pages"].as_object()?.values().next()?["extract"].as_str()?.to_string();
    Some((title, text))
}

/// The first of the pages found that is an article.
fn an_article(found: &Value) -> Option<String> {
    let pages = found["query"]["pages"].as_object()?.values().filter(|page| page["pageprops"]["disambiguation"].is_null());
    pages.min_by_key(|page| page["index"].as_u64().unwrap_or(99))?["title"].as_str().map(str::to_string)
}

/// Makes the cards and lays them into the box: the deck's name, where from, and the cards.
pub async fn make(ctx: &ToolContext, args: &Value) -> Result<(String, String, Vec<(String, String)>), String> {
    let wanted = args["count"].as_u64().unwrap_or(10).clamp(3, 30) as usize;
    let (deck, from, text, german) = if args["from"] == "clipboard" {
        let text = crate::clipboard::read().await.ok().filter(|text| text.trim().len() > 200).ok_or("There is too little text in your clipboard to make cards of, Sir.")?;
        let german = crate::phonemizer::sentence_is_german(&text);
        ("Copied text".to_string(), "what you copied".to_string(), text, german)
    } else if args["from"] == "photo" {
        let text = args["text"].as_str().unwrap_or("");
        let deck = format!("Photo of {}", chrono::Local::now().format("%-d %B, %-H:%M"));
        // (A page of words and their meanings is cards already.)
        let pairs = crate::flashcards::pairs(text);
        if pairs.len() > 3 && pairs.len() * 2 > text.lines().count() {
            return Ok((deck, "your photo".into(), pairs.into_iter().take(40).collect()));
        }
        let text = unwrapped(text);
        if sentences(&text).len() < 3 {
            return Err("I can read too little in it to make cards of, Sir.".into());
        }
        let german = crate::phonemizer::sentence_is_german(&text);
        (deck, "your photo".to_string(), text, german)
    } else {
        let topic = args["topic"].as_str().map(str::trim).filter(|topic| !topic.is_empty()).ok_or("About what, Sir?")?;
        let german = args["german"] == true;
        let (title, text) = article(topic, german).await.ok_or_else(|| format!("I find no article about {topic}, Sir."))?;
        (title, "Wikipedia".to_string(), text, german)
    };
    let llm = ctx.pim.llm().ok_or("My language model is not there just now, Sir.")?;
    llm.wait_ready(Duration::from_secs(20)).await.map_err(|_| "My language model is not ready yet, Sir.")?;
    let mut cards: Vec<(String, String)> = Vec::new();
    let began = std::time::Instant::now();
    // (A part more than it would take: not every card holds.)
    for part in sentences(&text).chunks(PART).take(wanted.div_ceil(EACH) + 3) {
        let reply = llm.ask(json!([{ "role": "user", "content": wish(part, german) }]), false, 110, 0.1, Duration::from_secs(60)).await?;
        for (front, back) in read(&reply, part) {
            if !cards.iter().any(|(_, answer)| answer.eq_ignore_ascii_case(&back)) {
                cards.push((front, back));
            }
        }
        // (A tool has three quarters of a minute, and the model some eight seconds for a part: then these are the cards.)
        if cards.len() >= wanted || began.elapsed() > Duration::from_secs(33) {
            break;
        }
    }
    cards.truncate(wanted);
    if cards.len() < 2 { Err("I got no good cards out of that text, Sir.".into()) } else { Ok((deck, from, cards)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_are_asked_for() {
        for (said, args) in [
            ("make flashcards about photosynthesis", json!({ "action": "make", "topic": "photosynthesis", "count": 10, "german": false })),
            ("make me twenty flashcards on the french revolution", json!({ "action": "make", "topic": "french revolution", "count": 20, "german": false })),
            ("mach mir karteikarten über die zelle", json!({ "action": "make", "topic": "zelle", "count": 10, "german": true })),
            ("make flashcards from what i copied", json!({ "action": "make", "from": "clipboard", "count": 10 })),
            ("erstelle 5 karteikarten aus dem kopierten text", json!({ "action": "make", "from": "clipboard", "count": 5 })),
        ] {
            assert_eq!(command(said), Some(args), "{said}");
        }
        for other in ["make flashcards from my latest screenshot", "make a flashcard mitosis means division", "quiz me on my flashcards", "how many flashcards are due"] {
            assert_eq!(command(other), None, "{other}");
        }
    }

    #[test]
    fn a_word_leaves_a_gap_in_its_own_sentence() {
        let text = "== Cells ==\nThe wall of a plant cell is made of cellulose. It is rigid. Chloroplasts hold the green pigment chlorophyll, which takes up light. In 1838 Matthias Schleiden saw that all plants are made of cells. This was new at that time and changed biology for good.\nshort\n";
        let all = sentences(text);
        assert_eq!(all, ["The wall of a plant cell is made of cellulose.", "Chloroplasts hold the green pigment chlorophyll, which takes up light.", "In 1838 Matthias Schleiden saw that all plants are made of cells."]);
        let card = |word: &str, n: usize| gap(word, n.checked_sub(1), &all).map(|(_, front, back)| (front, back));
        assert_eq!(card("Cellulose", 1), Some(("The wall of a plant cell is made of [ … ].".into(), "cellulose".into())));
        // (The number muddled, the word is found.)
        assert_eq!(card("chlorophyll", 11), Some(("Chloroplasts hold the green pigment [ … ], which takes up light.".into(), "chlorophyll".into())));
        // What does not stand there, stands in a longer word, or leaves nothing of the sentence is no card.
        for none in ["Robert Hooke", "pigm", "In 1838 Matthias Schleiden saw that all plants are made", "a"] {
            assert_eq!(card(none, 1), None, "{none}");
        }
        let read = read("Here they are:\n1 | cellulose\n11 | chlorophyll\n3 | Matthias Schleiden\n3 | 1838\n4 | made up", &all);
        assert_eq!(read.iter().map(|(_, back)| back.as_str()).collect::<Vec<_>>(), ["cellulose", "chlorophyll", "Matthias Schleiden"]);
        assert_eq!((said(&read[0].0), said("What is osmosis?")), ("The wall of a plant cell is made of blank.".to_string(), "What is osmosis?".to_string()));
        assert!(wish(&all, false).contains("2. Chloroplasts hold"));
        let page = unwrapped("Die Photo-\nsynthese findet in den Chloro-\nplasten der Pflanzenzelle statt.\n\nPflanzen brauchen dazu Licht und\nWasser aus dem Boden sowie Kohlenstoffdioxid. Der Zellkern enthält die DNA. Die Ribosomen stellen die Eiweiße der Zelle her.");
        assert_eq!(sentences(&page), ["Die Photosynthese findet in den Chloroplasten der Pflanzenzelle statt.", "Pflanzen brauchen dazu Licht und Wasser aus dem Boden sowie Kohlenstoffdioxid.", "Die Ribosomen stellen die Eiweiße der Zelle her."]);
        assert!(command("make flashcards of it").is_none() && command("make flashcards from the photo").is_none());
        let found = json!({ "query": { "pages": { "1": { "title": "Zelle", "index": 1, "pageprops": { "disambiguation": "" } }, "7": { "title": "Zelle (Biologie)", "index": 2 }, "3": { "title": "Gefängniszelle", "index": 3 } } } });
        assert_eq!(an_article(&found).as_deref(), Some("Zelle (Biologie)"));
    }
}
