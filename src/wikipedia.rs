//! What Wikipedia says to a question: the first sentence of the article it is about, and from the
//! introductions of all it finds the sentences that tell most of what was asked. The first
//! paragraph alone rarely does: who won the last world cup stands in its last one.

use crate::deep_research_engine::{split_sentences, terms, STOPWORDS};
use crate::pattern::{re, Regex};
use serde_json::Value;
use std::sync::LazyLock;

/// It answers programs that say what they are, and sends one that calls itself a browser away
/// (429).
const HONEST: &str = "JAI/3 desktop assistant";
/// So many letters of it at most: few where they surely tell it (the model reads them all before
/// it says a word), more where it may stand anywhere.
const LETTERS: [usize; 2] = [1100, 500];

/// Words of a question that name nothing: what it asks with, and that it asks for a number or for
/// today. They stand in no answer.
static ASKING: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"^(?:tall|high|long|far|away|big|deep|old|fast|heavy|many|much|large|wide|hoch|groß|lang|weit|tief|alt|schnell|schwer|viele?|breit|when|wann|last|latest|current|currently|newest|today|letzte[nrms]?|neueste[nrms]?|aktuelle?[nrms]?|",
        r"derzeit|gerade|heute|what|which|where|whom|whose|does|did|was|were|have|has|had|welche[nrms]?|wer|wie|wo|ist|sind|hat|haben|wurden?|wird|der|das|den|dem|des|eine?[nrms]?|im|am|in|on|of|at|is|an|to|do|it|true|really|stimmt|",
        r"wirklich|tell|about|search|explain|there|suche|nach|such|erzähle?|erkläre?|mir|von|vom|über|gibt|es|me|for|und|a|the|who|how)$"
    ))
});

/// Whether a word of a question names nothing. ("Die" and "war" only in German.)
fn asks(word: &str, question: &str) -> bool {
    let word = word.to_lowercase();
    ASKING.is_match(&word) || matches!(word.as_str(), "die" | "war" | "waren") && german(question)
}

/// ("Who was …" is English, whatever "was" is in German.)
pub fn german(question: &str) -> bool {
    let lower = question.to_lowercase();
    lower.chars().any(|c| matches!(c, 'ä' | 'ö' | 'ü' | 'ß')) || ["wer ", "was ist ", "was war ", "was sind ", "wie ", "wann ", "welche"].iter().any(|w| lower.starts_with(w)) || crate::brain::looks_german(&lower)
}

/// A question with its short names written out, as the titles of an encyclopaedia are.
fn spelled_out(question: &str) -> String {
    static SHORT: LazyLock<Vec<(Regex, [&str; 2])>> = LazyLock::new(|| {
        [
            (r"\bUSA?\b|\bU\.S\.(?:A\.)?", ["United States", "Vereinigten Staaten"]),
            (r"\bUK\b|\bU\.K\.", ["United Kingdom", "Vereinigten Königreich"]),
            (r"\bEU\b", ["European Union", "Europäischen Union"]),
            (r"\bUN\b", ["United Nations", "Vereinten Nationen"]),
            (r"\bWorld War (?:1|One|one)\b", ["World War I"; 2]),
            (r"\bWorld War (?:2|Two|two)\b", ["World War II"; 2]),
        ]
        .into_iter()
        .map(|(short, long)| (re(short), long))
        .collect()
    });
    SHORT.iter().fold(question.to_string(), |said, (short, long)| short.replace_all(&said, long[usize::from(german(question))]).into_owned())
}

/// Whether lines that do not surely tell it still help: where a measure is asked for, and who or
/// what it is now. (Of 79 such questions they put a small model right 13 times and misled it 7
/// times, each time over a number of things, an age or a name; and every one cost it one and a
/// half seconds of reading, 2026-12-25.)
pub fn lines_help(question: &str) -> bool {
    static NO_MEASURE: LazyLock<Regex> = LazyLock::new(|| re(r"\bhow (?:long (?:do|does|did|can|will)|old|many)\b|\bwie (?:lange|alt|viele?)\b"));
    let question = question.to_lowercase();
    let wants = Wants::of(&question);
    wants.now || wants.figure.is_some() && !NO_MEASURE.is_match(&question)
}

/// What it says to a question.
#[derive(Debug)]
pub struct Found {
    /// The sentences that tell most of it.
    pub text: String,
    /// Whether they surely tell it.
    pub sure: bool,
    /// The answer in one sentence, where it stands there word for word (`fact_line`).
    pub line: Option<String>,
}

/// A league, a cup or a contest a question asks the winner of, and the articles of its years to look into, the last
/// one first: "2019–20 Bundesliga". (Its own article told of another year, and a small model named that one's
/// champion, 2026-12-29; it made Brazil the last world champion, 2026-12-30.)
fn season(question: &str, today: chrono::NaiveDate) -> Option<(&'static str, Vec<(i32, String)>)> {
    use chrono::Datelike;
    static WON: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:who|which (?:team|club|country|driver)) won\b|^(?:wer|welche mannschaft|welcher verein|welches land|welcher fahrer) (?:hat\b.*\bgewonnen|gewann)\b"));
    static SPAN: LazyLock<Regex> = LazyLock::new(|| re(r"\b((?:19|20)\d\d)(?: ?[/–-] ?(?:19|20)?\d\d)?\b"));
    // (Nothing else may be asked: no golden boot, no race, no match last night, no women's league.)
    const PLAIN: &[&str] = &[
        "who", "which", "team", "country", "driver", "won", "the", "last", "latest", "most", "recent", "in", "of", "for", "back", "year", "season", "this", "time", "title", "championship", "cup", "final",
        "men's", "mens", "world", "football", "soccer", "fifa", "uefa", "german", "english", "spanish", "italian", "french", "song", "contest", "wer", "welche", "welcher", "welches", "mannschaft", "verein", "land",
        "drivers", "drivers'", "driver's", "diesem", "fahrer", "hat", "gewonnen", "gewann", "die", "der", "den", "das", "letzte", "letzten", "letztes", "letzter", "zuletzt", "im", "jahr", "saison", "dieses", "diese", "fußball", "finale", "titel", "meisterschaft",
    ];
    // (Every so many years, and the remainder of such a year.)
    static NAMED: LazyLock<Vec<(Regex, &str, &str, i32, i32)>> = LazyLock::new(|| {
        [
            ("dfb.?pokal", "the DFB-Pokal", "{s} DFB-Pokal", 1, 0),
            ("bundesliga", "the Bundesliga", "{s} Bundesliga", 1, 0),
            ("premier league", "the Premier League", "{s} Premier League", 1, 0),
            ("la liga", "La Liga", "{s} La Liga", 1, 0),
            ("serie a", "Serie A", "{s} Serie A", 1, 0),
            ("ligue 1", "Ligue 1", "{s} Ligue 1", 1, 0),
            ("fa cup", "the FA Cup", "{s} FA Cup", 1, 0),
            ("europa league", "the Europa League", "{s} UEFA Europa League", 1, 0),
            ("champions league", "the Champions League", "{s} UEFA Champions League", 1, 0),
            ("european championship|euros?|(?:fu(?:ß|ss)ball-?)?(?:europameisterschaft|em)", "the European Championship", "UEFA Euro {y}", 4, 0),
            ("world cup|(?:fu(?:ß|ss)ball-?)?(?:weltmeisterschaft|wm)", "the World Cup", "{y} FIFA World Cup", 4, 2),
            ("eurovision|esc", "the Eurovision Song Contest", "Eurovision Song Contest {y}", 1, 0),
            ("(?:formula|formel) ?(?:1|one|eins)|f1", "the Formula One championship", "{y} Formula One World Championship", 1, 0),
        ]
        .map(|(said, named, title, every, rest)| (re(&format!(r"(?i)\b(?:{said})\b")), named, title, every, rest))
        .into()
    });
    if !WON.is_match(question) {
        return None;
    }
    let (said, named, title, every, rest) = NAMED.iter().find(|(said, ..)| said.is_match(question))?;
    // (The Club World Cup is another one.)
    let low = question.to_lowercase().replace("which club", "which");
    let more = SPAN.replace_all(&said.replace_all(&low, " "), " ").into_owned();
    if !more.split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|word| !word.is_empty()).all(|word| PLAIN.contains(&word)) {
        return None;
    }
    let says = |words: &[&str]| words.iter().any(|word| low.contains(word));
    // (Of the season that runs nobody knows it yet, and who won it the most is another question.)
    if says(&["this season", "diese saison", "dieser saison"]) || low.contains("most") && !low.contains("most recent") {
        return None;
    }
    let years: Vec<i32> = match SPAN.captures(question) {
        // ("In 2020" is the season that ended then, "2020/21" the one that began.)
        Some(c) => vec![c[1].parse::<i32>().ok()? + i32::from(c[0].len() > 4)],
        None if says(&["last year", "letztes jahr", "letzten jahr"]) => vec![today.year() - 1],
        None if says(&["this year", "dieses jahr", "diesem jahr"]) => vec![today.year()],
        None if says(&["last season", "letzte saison", "letzten saison"]) => vec![today.year() - i32::from(today.month() < 7)],
        // (This year's may not be over yet.)
        None => (0..2 * every).map(|back| today.year() - back).filter(|year| year.rem_euclid(*every) == *rest).collect(),
    };
    let titled = |year: i32| title.replace("{y}", &year.to_string()).replace("{s}", &if year % 100 == 0 { format!("{}–{year}", year - 1) } else { format!("{}–{:02}", year - 1, year % 100) });
    let titles: Vec<(i32, String)> = years.into_iter().filter(|year| year.rem_euclid(*every) == *rest).map(|year| (year, titled(year))).collect();
    (!titles.is_empty()).then_some((*named, titles))
}

/// The champion in the box of a season's article: "| champions = [[RB Leipzig]] (1st title)", "| champions = ARG".
fn champion(page: &str) -> Option<String> {
    static BOX: LazyLock<Regex> = LazyLock::new(|| re(r"(?m)^\|\s*(?:champions?|winners?)(?:_other)?[ \t]*=[ \t]*(\S.*)$"));
    static LINK: LazyLock<Regex> = LazyLock::new(|| re(r"\[\[(?:[^\[\]|]*\|)?([^\[\]|]*)\]\]"));
    static FLAG: LazyLock<Regex> = LazyLock::new(|| re(r"\{\{(?:fbaicon|flagicon)\b[^{}]*\}\}\s*"));
    const LANDS: [(&str, &str); 19] = [
        ("ARG", "Argentina"), ("BEL", "Belgium"), ("BRA", "Brazil"), ("COL", "Colombia"), ("CRO", "Croatia"), ("ENG", "England"), ("ESP", "Spain"), ("FRA", "France"), ("FRG", "West Germany"), ("GER", "Germany"),
        ("ITA", "Italy"), ("JPN", "Japan"), ("MAR", "Morocco"), ("MEX", "Mexico"), ("NED", "the Netherlands"), ("NOR", "Norway"), ("POR", "Portugal"), ("SEN", "Senegal"), ("URU", "Uruguay"),
    ];
    let told = LINK.replace_all(&FLAG.replace_all(&BOX.captures(page)?[1], ""), "$1").into_owned();
    let told = ["{{nowrap|", "{{esc|", "Drivers' Champion: "].iter().fold(told.as_str(), |told, front| told.trim_start_matches(front));
    let who = told.split(['<', '(', '{', '}', '|']).next()?.trim();
    if let Some((_, land)) = LANDS.iter().find(|(code, _)| *code == who) {
        return Some(land.to_string());
    }
    // (A land he doesn't know by its three letters, "TBD", "To be determined".)
    (who.chars().count() > 2 && !who.contains("determined") && !(who.len() == 3 && who.chars().all(|c| c.is_ascii_uppercase()))).then(|| who.to_string())
}

/// Who won that year, or the last time.
async fn season_winner(question: &str) -> Option<Found> {
    let (named, titles) = season(question, chrono::Local::now().date_naive())?;
    for (year, title) in titles {
        let asked = [("action", "query"), ("prop", "revisions"), ("rvprop", "content"), ("rvslots", "main"), ("rvsection", "0"), ("redirects", "1"), ("format", "json"), ("formatversion", "2"), ("titles", title.as_str())];
        let url = reqwest::Url::parse_with_params("https://en.wikipedia.org/w/api.php", &asked).ok()?;
        let found = crate::live_layers::get_json_within(url.as_str(), std::time::Duration::from_secs(4)).await.ok()?;
        if let Some(who) = found["query"]["pages"][0]["revisions"][0]["slots"]["main"]["content"].as_str().and_then(champion) {
            return Some(Found { text: format!("{title}: won by {who}."), sure: true, line: Some(format!("{} won {named} in {year}, Sir.", crate::pim::capitalise(&who))) });
        }
    }
    None
}

/// What it says to a question.
pub async fn answers(query: &str) -> Option<Found> {
    if let Some(told) = season_winner(query.trim_end_matches(['?', '.', '!'])).await {
        return Some(told);
    }
    let query = &spelled_out(query);
    let (topic, names) = (topic(query)?, names(query));
    // (Where somebody was born and died stands behind the name in every German article.)
    for lang in if german(query) || crate::fact_line::asks_where(query) { ["de", "en"] } else { ["en", "de"] } {
        // (The article on what he names is seldom the first one found: asked for by its title, and
        // alone where it tells it. Twelve requests in half a minute, and it answers none.)
        let named = if names.is_empty() { Value::Null } else { ask(lang, &[("titles", names.as_str()), ("redirects", "1")]).await };
        if let Some(told) = telling(query, &articles(&Value::Null, &named)).filter(|told| told.sure) {
            return Some(told);
        }
        let found = ask(lang, &[("generator", "search"), ("gsrsearch", topic.as_str()), ("gsrlimit", "4")]).await;
        let found = articles(&found, &named);
        if !found.is_empty() {
            let told = telling(query, &found);
            // (A year's prizes often have an article of their own in the other language only.)
            if told.is_some() || crate::websearch::won_in(query).is_none() {
                return told;
            }
        }
    }
    None
}

/// What of a question is looked up: its words that name something. (Every one of them has to be in
/// an article it finds: "how long is the Nile" finds none, "Nile" does.)
fn topic(question: &str) -> Option<String> {
    let named = |word: &&str| !word.is_empty() && !asks(word, question) && !STOPWORDS.contains(&word.to_lowercase().as_str());
    let words: Vec<&str> = question.split(|c: char| !c.is_alphanumeric() && c != '-').filter(named).collect();
    (1..=9).contains(&words.len()).then(|| words.join(" "))
}

/// The names in a question ("The Lord of the Rings"), as titles to ask for: `A|B`.
fn names(question: &str) -> String {
    let mut runs: Vec<Vec<&str>> = vec![Vec::new()];
    for word in question.split_whitespace().map(|word| word.trim_matches(|c: char| !c.is_alphanumeric())).skip(1) {
        let word = word.trim_end_matches("'s").trim_end_matches("’s");
        let run = runs.last_mut().expect("never empty");
        if word.starts_with(char::is_uppercase) || !run.is_empty() && (word.starts_with(|c: char| c.is_ascii_digit()) || matches!(word, "of" | "the" | "and" | "de" | "van" | "von" | "der" | "und")) {
            run.push(word);
        } else if !run.is_empty() {
            runs.push(Vec::new());
        }
    }
    for run in &mut runs {
        run.truncate(run.iter().rposition(|word| !word.starts_with(char::is_lowercase)).map_or(0, |last| last + 1));
    }
    // ("Die Hauptstadt von Kanada": what it is asked of has the article. German writes every noun
    // like a name.)
    if german(question) {
        for run in runs.iter_mut().filter(|run| run.first().is_some_and(|word| tells(&word.to_lowercase()).is_some())) {
            if let Some(of) = run.iter().position(|word| matches!(*word, "von" | "der" | "des" | "vom")).filter(|of| of + 1 < run.len()) {
                run.drain(..=of);
            }
        }
    }
    let mut names: Vec<String> = runs.iter().filter(|run| !run.is_empty()).map(|run| run.join(" ")).collect();
    // (What comes round every few years has an article for each: "2014 World Cup", "Super Bowl 2020".)
    static YEAR: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:19|20)\d\d\b"));
    if let Some(year) = YEAR.find(question).map(|year| year.as_str()).filter(|year| !names.iter().any(|name| name.contains(year))) {
        names.extend(names.clone().iter().flat_map(|name| [format!("{year} {name}"), format!("{name} {year}")]));
    }
    names.join("|")
}

/// The introductions of the articles asked for; the last ones are kept, for the next question about
/// the same thing.
async fn ask(lang: &str, which: &[(&str, &str)]) -> Value {
    static KEPT: std::sync::Mutex<Vec<(String, Value)>> = std::sync::Mutex::new(Vec::new());
    let key = format!("{lang} {which:?}");
    let kept = || KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, found)) = kept().iter().find(|(asked, _)| *asked == key) {
        return found.clone();
    }
    let told = [("action", "query"), ("format", "json"), ("formatversion", "2"), ("prop", "extracts|pageprops"), ("ppprop", "disambiguation"), ("exintro", "1"), ("explaintext", "1"), ("exlimit", "4")];
    let found = async { crate::websearch::HTTP.get(format!("https://{lang}.wikipedia.org/w/api.php")).header(reqwest::header::USER_AGENT, HONEST).query(&told).query(which).send().await?.error_for_status()?.json::<Value>().await };
    match found.await {
        Ok(found) => {
            let mut kept = kept();
            if kept.len() >= 24 {
                kept.remove(0);
            }
            kept.push((key, found.clone()));
            found
        }
        Err(e) => {
            tracing::warn!("[TOOL] Wikipedia ({lang}) does not answer: {e}");
            *REFUSED.lock().unwrap_or_else(|e| e.into_inner()) = Some(std::time::Instant::now());
            Value::Null
        }
    }
}

/// When it last did not answer at all (no network, or asked too often).
static REFUSED: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);

/// Whether it does not answer just now: nobody waits for it a second time.
pub fn silent() -> bool {
    REFUSED.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|at| at.elapsed() < std::time::Duration::from_secs(10))
}

/// It took longer than anybody waits.
pub fn too_late() {
    *REFUSED.lock().unwrap_or_else(|e| e.into_inner()) = Some(std::time::Instant::now());
}

/// An article: its title, its introduction, and what Sir called it where he named it himself
/// ("America": United States).
struct Article {
    title: String,
    text: String,
    named: Option<String>,
}

/// What a search found, the best first, and then what stands under the names in the question.
fn articles(found: &Value, named: &Value) -> Vec<Article> {
    let called = |found: &Value, title: &str| found["query"]["redirects"].as_array().into_iter().flatten().find(|way| way["to"] == title).and_then(|way| way["from"].as_str()).unwrap_or(title).to_lowercase();
    let read = |found: &Value, by_name: bool| {
        let mut pages: Vec<&Value> = found["query"]["pages"].as_array().into_iter().flatten().filter(|page| page["pageprops"]["disambiguation"].is_null()).collect();
        pages.sort_by_key(|page| page["index"].as_i64());
        pages
            .into_iter()
            .filter_map(|page| {
                let title = page["title"].as_str()?;
                Some(Article { title: title.to_string(), text: plain(page["extract"].as_str().filter(|text| text.len() > 40)?), named: by_name.then(|| called(found, title)) })
            })
            .collect::<Vec<_>>()
    };
    let mut all = read(found, false);
    for one in read(named, true) {
        match all.iter_mut().find(|known| known.title == one.title) {
            Some(known) => known.named = one.named,
            None => all.push(one),
        }
    }
    all
}

/// An introduction without how a name is spoken ("(ˈaɪfəl; born 15 December 1832)").
fn plain(text: &str) -> String {
    static ASIDE: LazyLock<Regex> = LazyLock::new(|| re(r"\s*\(([^()]*)\)"));
    static SPOKEN: LazyLock<Regex> = LazyLock::new(|| re(r"[ˈˌːəɪʊɛɔɑʁʒʃŋɐθðɡʏœɾ]|(?i)\b(?:pronounced|listen|IPA|-[a-zə]+$)"));
    let text = ASIDE.replace_all(text, |aside: &regex::Captures| {
        let parts: Vec<&str> = aside[1].split(';').map(str::trim).filter(|part| !part.is_empty() && !SPOKEN.is_match(part)).collect();
        if parts.is_empty() { String::new() } else { format!(" ({})", parts.join("; ")) }
    });
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn words(text: &str) -> Vec<String> {
    text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).map(String::from).collect()
}

/// Whether a question names an article: its title stands in it word for word ("how tall is the
/// Eiffel Tower" finds Gustave Eiffel first). (A single word is no name: "who invented the light
/// bulb" finds Light as well.)
fn names_it(question: &str, title: &str) -> bool {
    let (asked, title) = (words(question), words(title));
    title.len() > 1 && title.iter().all(|word| asked.contains(word))
}

/// The figures a question can ask for: how it asks, the units, and the words that say what is
/// measured. A height is a length beside "tall"; a number of visitors is none.
static FIGURES: LazyLock<Vec<[Regex; 3]>> = LazyLock::new(|| {
    const LENGTH: &str = r"\d[\d.,]*[ -]?(?:m|km|cm|mm|met(?:re|er)n?s?|kilomet(?:re|er)n?s?|miles?|mi|feet|ft|foot|light-years?|lichtjahre?n?)\b";
    [
        (r"\bhow (?:tall|high)\b|\bheight of\b|\bwie (?:hoch|groß)\b|\bhöhe\b", LENGTH, r"tall(?:est)?|high(?:est)?|height|elevation|above (?:mean )?sea level|hoch|hohe|höhe|meereshöhe|höchste[nrs]?|ü\. ?NHN"),
        (r"\bhow long is\b|\blength of\b|\bwie lang ist\b|\blänge\b", LENGTH, r"long|(?:[\w]+-)?longest|length|distance|lang|lange|(?:\w+)?längste[nrs]?|\w*länge|distanz|strecke"),
        (
            r"\bhow long (?:do|does|did|can|will)\b|\bwie lange\b",
            r"\d[\d.,]*(?: ?[–-] ?\d+)? (?:years?|months?|weeks?|days?|hours?|minutes?|seconds?|jahre?n?|monate?n?|wochen?|tage?n?|stunden?|minuten?|sekunden?)\b",
            r"lives?|lived|lifespan|life expectancy|lasts?|lasted|took|takes|duration|long|lebenserwartung|dauern|dauerte?|dauer|leben|lang",
        ),
        (r"\bhow deep\b|\bdepth of\b|\bwie tief\b|\btiefe\b", LENGTH, r"deep|depth|tief|tiefe"),
        (r"\bhow far\b|\bdistance\b|\bwie weit\b|\bentfernung\b", LENGTH, r"distances?|away|from|orbits?|entfernt|entfernung|abstand"),
        (r"\bhow (?:big|large)\b|\bsize of\b|\barea of\b|\bfläche\b", r"\d[\d.,]*[ -]?(?:km2|km²|square \w+|sq mi|quadratkilomet\w+|m|km|met(?:re|er)s?|kilomet(?:re|er)s?|miles?)\b|km²", r"area|large|largest|covers?|covering|diameter|size|fläche|groß|große|durchmesser"),
        (r"\bhow old\b|\bwie alt\b|\bage of\b", r"\d[\d.,]*(?: ?[±–-] ?[\d.,]+)? (?:(?:billion|million|milliarden|millionen) )?(?:years?|jahre?n?)\b|\b1\d{3}\b|\b20\d\d\b", r"old|age|ago|formed|founded|born|built|established|alt|alter|gegründet|geboren|entstand|\* \d"),
        (r"\bhow fast\b|\bspeed of\b|\bwie schnell\b|\bgeschwindigkeit\b", r"\d[\d.,]* ?(?:km/h|mph|m/s|knots|kilomet\w+ per \w+|met\w+ per second|miles per hour)", r"speeds?|fast|fastest|run|dive|velocity|schnell|schnellste|geschwindigkeit"),
        (r"\bhow heavy\b|\bhow much does\b|\bweight of\b|\bwie schwer\b|\bgewicht\b", r"\d[\d.,]*[ -]?(?:kg|kilogram\w*|tonnes?|tons?|tonnen|pounds?|lb|grams?|g)\b", r"weigh|weighs|weight|weighing|mass|heavy|heaviest|gewicht|wiegt|schwer|masse"),
        (r"\bhow (?:hot|cold)\b|\bwie (?:heiß|kalt|warm)\b", r"\d ?(?:°|k\b|degrees|kelvin|grad)", r"temperatures?|hot|hottest|cold|coldest|heiß|kalt|temperatur\w*"),
        (r"\bhow many (?:people|inhabitants)\b|\bpopulation\b|\bwie viele (?:menschen|einwohner|leute)\b|\beinwohnerzahl\b|\bbevölkerung\b", r"\d[\d.,]*", r"population|inhabitants|residents|einwohnern?|einwohnerzahl|bevölkerung|people live"),
    ]
    .map(|(asked, unit, word)| [re(asked), re(&format!("(?i){unit}")), re(&format!(r"(?i)(?:^|\W)(?:{word})(?:\W|$)"))])
    .into_iter()
    .collect()
});

/// What a question wants to hear of besides its own words.
struct Wants {
    figure: Option<&'static [Regex; 3]>,
    /// The question, where a sentence has to tell the thing's own measure (`fact_line::measures`).
    own: Option<String>,
    /// How many of what: a number right before it.
    many: Option<Regex>,
    date: bool,
    now: bool,
}

impl Wants {
    fn of(question: &str) -> Self {
        static MANY: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:how many|wie viele) (\w{4,})"));
        static DATE: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:when|wann|what year|which year|welche[ms] jahr|birthday|geburtstag)\b"));
        static NOW: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:last|latest|current|currently|newest|now|today|reigning|letzte[nrms]?|neueste[nrms]?|aktuelle?[nrms]?|jetzt|derzeit|gerade|heute)\b|^(?:who is|who's|who’s|wer ist) (?:the|der|die|das)\b"));
        let figure = FIGURES.iter().find(|[asked, ..]| asked.is_match(question));
        let many = MANY.captures(question).filter(|_| figure.is_none()).map(|many| {
            let of: String = many[1].chars().take(many[1].chars().count() - 1).collect();
            re(&format!(r"(?i)\b(?:\d[\d.,]*|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|sixteen|zwei|drei|vier|fünf|sechs|sieben|acht|neun|zehn|elf|zwölf|sechzehn) (?:[\w-]+ ){{0,3}}{}", regex::escape(&of)))
        });
        Self { figure, own: crate::fact_line::measures(question, "").map(|_| question.to_string()), many, date: DATE.is_match(question), now: NOW.is_match(question) }
    }

    /// How much of it a sentence has, and whether that is all of it.
    fn has(&self, sentence: &str) -> (f32, bool) {
        static YEAR: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b1\d{3}\b|\b20\d\d\b|\b(?:AD|BC) \d{1,3}\b|\b\d{1,4} (?:AD|BCE?|CE|[vn]\. ?Chr)\b"));
        static CURRENT: LazyLock<Regex> = LazyLock::new(|| {
            re(concat!(
                r"(?i)\b(?:reigning|current|currently|incumbent|defending|latest|most recent|most recently|newest|as of|since (?:\w+ ){0,3}20\d\d|amtierende?[nrs]?|amtsinhaber\w*|aktuelle?[nrs]?|derzeit\w*|",
                r"seit (?:dem )?(?:\d+\. \w+ )?20\d\d|zuletzt|jüngste?[nrs]?|titelverteidiger\w*)\b"
            ))
        });
        let mut had = Vec::new();
        if let Some([_, unit, word]) = self.figure {
            // (The number stands beside the word it measures: "the deepest trench on Earth, located …
            // about 200 km east of" tells no depth.)
            let apart = |a: &regex::Match, b: &regex::Match| if a.end() <= b.start() { sentence[a.end()..b.start()].split_whitespace().count() } else if b.end() <= a.start() { sentence[b.end()..a.start()].split_whitespace().count() } else { 0 };
            // (How many live on a square kilometre is not how many there are.)
            static DENSE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?: (?:einwohnern?|menschen|people|inhabitants|residents|persons))? ?(?:/|per |pro |je |to the )"));
            let units: Vec<_> = unit.find_iter(sentence).filter(|unit| !DENSE.is_match(&sentence[unit.end()..])).collect();
            had.push(match units.is_empty() {
                true => 0.,
                false if self.own.as_ref().map_or_else(|| word.find_iter(sentence).any(|word| units.iter().any(|unit| apart(unit, &word) <= 14)), |question| crate::fact_line::measures(question, sentence) == Some(true)) => 1.2,
                false => 0.2,
            });
        }
        if let Some(many) = &self.many {
            had.push(if many.is_match(sentence) { 1.2 } else { 0. });
        }
        if self.date {
            had.push(if YEAR.is_match(sentence) { 0.6 } else { 0. });
        }
        if self.now {
            // (Who held it in 1931 is not who holds it.)
            let past = YEAR.find_iter(sentence).filter_map(|year| year.as_str().parse::<i32>().ok()).max().is_some_and(|year| year + 12 < chrono::Datelike::year(&chrono::Local::now()));
            had.push(if CURRENT.is_match(sentence) && !past { 1. } else { 0. });
        }
        (had.iter().sum(), had.iter().all(|much| *much > 0.5))
    }
}

/// What tells the answer to a word of a question, where that is another word: "written by" and
/// "a play by" tell who wrote it, "(1935 – 1977)" when somebody died. True: only that tells it, the
/// word itself does not ("capital punishment").
fn tells(asked: &str) -> Option<(&'static Regex, bool)> {
    static TELLS: LazyLock<Vec<(Regex, Regex, bool)>> = LazyLock::new(|| {
        [
            (r"(?:wrote|author|schrieb|geschrieben)", r"\b(?:written|novel|books?|play|tragedy|poem|works?|series|opera|roman|drama|oper|werk) (?:[\w-]+ ){0,6}(?:by|von)\b|\bstory (?:written )?by\b|\b(?:author|playwright|autor|verfasser)\b", false),
            (r"(?:painted|malte|gemalt)", r"\b(?:painting|portrait|oil|work|gemälde|ölgemälde) (?:[\w-]+ ){0,8}(?:by|von)\b", false),
            (r"(?:composed|komponiert\w*)", r"\b(?:opera|symphony|music|composition|song|oper|sinfonie|musik) (?:[\w-]+ ){0,8}(?:by|von)\b|\bcomposer\b", false),
            (r"(?:directed|director)", r"\bdirected\b|\bfilm by\b|\bregie\b", false),
            (r"(?:built|build|gebaut|erbaut|baute)", r"\b(?:built|constructed|construction|erected|completed|opened|erbaut\w*|errichtet\w*|fertiggestellt|gebaut|eröffnet)\b", false),
            (r"(?:founded|founder|formed|gegründet|gründete|gründer)", r"\b(?:founded|formed|established|incorporated|gegründet\w*|gründung|founders?|gründer\w*)\b", true),
            (r"(?:currency|währung)", r"\bofficial currency\b|\bis the (?:[\w-]+ ){0,2}currency\b|\bcurrency (?:of (?:\w+ ){1,3})?is\b|\bwährung (?:ist|der|des|von)\b", true),
            (r"(?:die|died|death|starb|gestorben)", r"\b\d{4} ?[–-] ?[^()]{0,30}\b\d{4}\b|\b(?:died|death|killed|starb|verstarb|verstorben)\b|†", true),
            (r"(?:born|geboren|birthday|geburtstag)", r"\([^()]{0,60}\b\d{4}\b|\b(?:born|geboren)\b|\* \d", false),
            (r"(?:won|win|winner|gewann|gewonnen|sieger)", r"\b(?:won|winners?|victor\w*|defeat\w*|beat|gewann|gewonnen|sieger|(?:welt|europa)?meister)\b|\bchampions? (?:is|are|were|was)\b|\b(?:reigning|defending|current|crowned) (?:\w+ ){0,3}champions?\b", true),
            (r"(?:live|population|inhabitant|people|einwohner|bevölkerung|menschen|leben)", r"\b(?:population|inhabitants|residents|people|lifespan|life expectancy|einwohner\w*|bevölkerung|lebenserwartung)\b", false),
            (r"(?:released|release|came|erschien|erschienen|veröffentlicht)", r"\b(?:released?|launched|published|premiered|introduced|erschien\w*|veröffentlicht\w*)\b", false),
            (r"(?:end|ended|over|fall|fell|endete|vorbei|fiel)", r"\b(?:ended|end|until|surrender\w*|fell|fall|endete|ende|bis)\b|\b\d{4} ?[–-] ?(?:\w+ ){0,3}\d{2,4}\b", false),
            (r"(?:begin|began|start|started|begann|anfing)", r"\b(?:began|begin|started|from|begann|beginn)\b|\b\d{4} ?[–-] ?(?:\w+ ){0,3}\d{2,4}\b", false),
            (r"(?:sing|sang|singer|singt|sänger|sängerin)", r"\b(?:singers?|vocalists?|vocals|sung|sänger\w*|gesang)\b", false),
            (r"(?:discovered|invented|entdeckt|entdeckte|erfunden|erfand)", r"\b(?:discover(?:ed|y)|invent(?:ed|ion|or)|credited|(?:was|were|who|he|she|first|independently) developed|developed (?:by|the)|patented|entdeckte?|entdeckung|erf[ua]nd\w*|entwickelte?)\b", true),
            (r"(?:man|woman|person|human|mann|frau|mensch)", r"\b(?:man|woman|person|human|people|astronaut|cosmonaut|mann|frau|mensch)\b", false),
            (r"(?:(?:larg|bigg)est|größte[nmrs]?)", r"\b(?:larg|bigg|great)est\b|\bgrößte[nmrs]?\b", false),
            (r"(?:(?:tall|high)est|höchste[nmrs]?)", r"\b(?:tall|high)est\b|\bhöchste[nmrs]?\b", false),
            (r"(?:tall|high|hoch|groß)", r"\b(?:tall|high|height|elevation|altitude|above (?:sea|ground) level|hoch|hohe[nrs]?|höhe|groß)\b|\bü\. ?(?:NHN|NN|M)\b", false),
            (r"(?:capital|hauptstadt)", r"\bcapital(?:,| and| is| city|\)|\.)|\b(?:is|whose) (?:the )?capital\b|\bcapital of\b|\bhauptstadt\b", true),
        ]
        .into_iter()
        .map(|(asked, told, alone)| (re(&format!("^{asked}$")), re(&format!("(?i){told}")), alone))
        .collect()
    });
    TELLS.iter().find(|(word, ..)| word.is_match(asked)).map(|(_, told, alone)| (told, *alone))
}

/// "Largest", "most", "höchste". (Mount Everest and a contest are none.)
fn superlative(word: &str) -> bool {
    static SUPERLATIVE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:\w{3,}est|most|(?:größ|höch|läng|ält|tief|schnell|schwer|klein|kürz|jüng|kält|heiß|reich|meist|breit)e?s?te[nmrs]?)$"));
    const NONE: &[&str] = &["everest", "contest", "forest", "interest", "request", "protest", "harvest", "priest", "digest", "conquest", "budapest", "bucharest", "southwest", "northwest", "midwest", "arrest", "ernest", "honest", "modest", "manifest", "suggest", "invest"];
    SUPERLATIVE.is_match(word) && !NONE.contains(&word)
}

/// Whether an English question asks for a name. (German writes every noun like one.)
fn most_or_who(question: &str) -> bool {
    static WHICH: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:who|whose|which|what)\b"));
    static NAME: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:who|whose)\b"));
    !german(question) && (NAME.is_match(question) || WHICH.is_match(question) && words(question).iter().any(|word| word == "capital" || superlative(word)))
}

/// Whether a sentence holds a name the question does not: a capital inside it, or its first word
/// where that is what the article is called ("Canberra is the capital …").
fn names_someone(sentence: &str, question: &str, title: &str) -> bool {
    const NONE: &[&str] = &["the", "an", "in", "it", "its", "he", "she", "his", "her", "this", "these", "january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];
    let (asked, title) = (words(question), words(title));
    sentence.split(|c: char| !c.is_alphanumeric() && c != '-').filter(|word| !word.is_empty()).enumerate().any(|(at, word)| {
        let lower = word.to_lowercase();
        let name = word.starts_with(char::is_uppercase) && word.chars().skip(1).any(char::is_lowercase);
        name && (at > 0 || title.contains(&lower)) && !NONE.contains(&lower.as_str()) && !asked.contains(&lower)
    })
}

/// A sentence of an article: which one, the how manieth, and which asked words it has.
struct Line {
    article: usize,
    nth: usize,
    text: String,
    has: Vec<bool>,
}

/// The sentences of these articles that tell most of a question, the article it is about first;
/// and whether they tell what was asked: all of its words, and what it wants besides. None: they
/// are about something else.
fn telling(question: &str, articles: &[Article]) -> Option<Found> {
    static WORK: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^.{0,140}?\b(?:is|was|ist|war) (?:an?|the|eine?|der|die|das) (?:[\w'’-]+ ){0,8}?(?:album|song|single|film|movie|episode|television|series|video game|game mode|novel|band|soundtrack|magazine|lied|fernsehserie|computerspiel|roman)\b"));
    /// ("The capital of the province" is not the country's.)
    static PART: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"(?i)\b(?:capital(?: city)?|hauptstadt) (?:of|der|des|vom|im) (?:the |den )?(?:[\w-]+ ){0,2}",
            r"(?:province|state|region|canton|county|department|prefecture|district|territory|provinz|bundesstaate?s|bundeslande?s|kantons?|departements?|bezirks|landkreises|woiwodschaft|distrikts?)\b"
        ))
    });
    static ONE_OF: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:one of|among|lists? of|second|third|fourth|fifth|\w+th|eine[rs]?|zweit|dritt|viert|fünft)[ -]?(?:the |der |des )?(?:[\w-]+ )?\w{3,}(?:est|sten?)\b"));
    // (Its short names and numbers count too: "K2", "Apollo 11", "the first TV".)
    let short = question.split(|c: char| !c.is_alphanumeric()).filter(|word| word.chars().count() < 3 && word.chars().any(|c| c.is_ascii_digit()) || word.len() == 2 && word.chars().all(char::is_uppercase));
    let short: Vec<String> = short.map(str::to_lowercase).collect();
    // (What is no name: in German every noun looks like one.)
    let as_asked = question;
    let common: Vec<String> = question.split(|c: char| !c.is_alphanumeric()).filter(|word| german(question) || word.starts_with(char::is_lowercase)).map(str::to_lowercase).collect();
    let question = question.to_lowercase();
    let question = question.as_str();
    let asked: Vec<String> = terms(question).into_iter().filter(|word| !asks(word, question)).chain(short).collect();
    let wants = Wants::of(question);
    let tellers: Vec<Option<(&Regex, bool)>> = asked.iter().map(|word| tells(word)).collect();
    // ("Invented" is in "inventor"; a short word has to be there itself.)
    let holds = |text: &str, word: &str| {
        let letters = word.chars().count();
        if letters < 5 { words(text).iter().any(|w| w == word || w.strip_suffix('s') == Some(word)) } else { text.contains(&word.chars().take((letters - 2).max(4)).collect::<String>()) }
    };
    let dated = asked.iter().any(|word| word.len() == 4 && word.chars().all(|c| c.is_ascii_digit()));
    let of_a_part = PART.is_match(question);
    let said: Vec<Line> = articles
        .iter()
        .enumerate()
        .flat_map(|(article, one)| split_sentences(&one.text).into_iter().enumerate().map(move |(nth, text)| (article, nth, text)))
        .map(|(article, nth, text)| {
            let lower = text.to_lowercase();
            // (Who came as the defending champion did not win it that year.)
            let of_before = dated && ["defending champion", "defending the title", "titelverteidiger", "had won", "previously won", "last won"].iter().any(|word| lower.contains(word));
            let whole = if of_a_part { text.as_str().into() } else { PART.replace_all(&text, "") };
            let has = asked.iter().zip(&tellers).map(|(word, told)| !of_before && told.is_some_and(|(told, _)| told.is_match(&whole)) || !told.is_some_and(|(_, alone)| alone) && holds(&lower, word)).collect();
            Line { article, nth, text, has }
        })
        .collect();
    // (A word that stands in every sentence says little.)
    let weight: Vec<f32> = (0..asked.len()).map(|w| 1. / (said.iter().filter(|line| line.has[w]).count().max(1) as f32).sqrt()).collect();
    let (titles, named): (Vec<String>, Vec<bool>) = articles.iter().map(|one| (one.title.to_lowercase(), one.named.is_some() || names_it(question, &one.title))).unzip();
    // (The final of 2024 is not told by the season "2024–25".)
    let years = |title: &str| words(title).iter().filter(|word| word.starts_with(|c: char| c.is_ascii_digit())).count();
    let by_title = |article: usize, w: usize| {
        let number = asked[w].starts_with(|c: char| c.is_ascii_digit());
        let there = holds(&titles[article], &asked[w]) && (!number || years(&titles[article]) == 1)
            // ("Super Bowl 2020" is what its article calls the fifty-fourth.)
            || articles[article].named.as_ref().is_some_and(|called| holds(called, &asked[w])) && (!number || asked[w].len() < 4 || match years(&titles[article]) { 0 => articles[article].text.contains(&asked[w]), years => years == 1 });
        // (An article on "Japanese currency" does not tell which it is by its title.)
        there && !tellers[w].is_some_and(|(_, alone)| alone)
    };
    // (Nor does its first sentence tell more than what it is about: "the football World Cup" is
    // one of football.)
    let about: Vec<String> = articles.iter().map(|one| split_sentences(&one.text).first().map(|text| text.to_lowercase()).unwrap_or_default()).collect();
    let titled = |article: usize, w: usize| by_title(article, w) || named[article] && tellers[w].is_none() && asked[w].chars().count() > 3 && !asked[w].starts_with(|c: char| c.is_ascii_digit()) && !superlative(&asked[w]) && holds(&about[article], &asked[w]);
    let in_title = |article: usize| (0..asked.len()).filter(|w| by_title(article, *w)).count();
    // (A song called like what he asks about, or a namesake: "Mozart (footballer)", and the London
    // Colosseum beside the Colosseum he named.)
    let of_name = (0..articles.len()).filter(|at| articles[*at].named.is_some()).map(in_title).max().unwrap_or(0);
    // Who, and which is the largest, is a name; one that is not in the question.
    let who = most_or_who(question) || question.starts_with("wer ");
    // (Who invented the Pizza Hawaii did not invent the pizza.)
    let special = |title: &str| {
        const TOLD: &[&str] = &["history", "list", "timeline", "geschichte", "liste"];
        let mut words = words(title);
        words.retain(|word| word.chars().count() > 2 && !STOPWORDS.contains(&word.as_str()) && !TOLD.contains(&word.as_str()));
        let of_it = |word: &String| asked.iter().any(|asked| holds(word, asked) && common.iter().any(|common| holds(common, asked)));
        who && !wants.now && words.iter().any(of_it) && !words.iter().all(|word| asked.iter().any(|asked| holds(word, asked)))
    };
    let beside: Vec<bool> = articles
        .iter()
        .enumerate()
        .map(|(at, one)| {
            let bare = one.title.split(" (").next().unwrap_or_default();
            let word_for_word = words(bare).iter().all(|word| words(question).iter().any(|asked| asked.trim_end_matches('s') == word.trim_end_matches('s')));
            // (A number, and when it was, are told by the thing's own article: how many play in a
            // football team, not in Senegal's.)
            let measured = wants.date || wants.figure.is_some() || wants.many.is_some();
            // ("The Iron Maidens" beside the band he named.)
            let namesake = of_name > 0 && in_title(at) == of_name && !one.title.ends_with(')');
            !named[at] && (namesake || special(bare) || !word_for_word && (one.title.ends_with(')') || WORK.is_match(&one.text) || measured))
        })
        .collect();
    let first_named = named.iter().position(|named| *named).unwrap_or(0);
    let score = |line: &Line| {
        // (What the article is about anyway says nothing for one sentence of it.)
        let told: f32 = (0..asked.len()).map(|w| if titled(line.article, w) { 0.3 } else if line.has[w] { weight[w].max(0.3) } else { 0. }).sum();
        let place = if line.article == first_named || named[line.article] { 0.3 } else { -0.1 * line.article as f32 };
        let aside = if beside[line.article] { 1. } else if articles[line.article].title.ends_with(')') { 0.5 } else { 0. };
        told + wants.has(&line.text).0 + place - 0.02 * line.nth as f32 - aside
    };
    let mut best: Vec<(f32, &Line)> = said.iter().map(|line| (score(line), line)).collect();
    best.sort_by(|a, b| b.0.total_cmp(&a.0));
    let told = |line: &Line| (0..asked.len()).filter(|w| line.has[*w] || titled(line.article, *w)).count();
    let surely = |line: &Line| {
        // (Which is the largest is told by a sentence that says so, not by one of "one of the largest".)
        let most = asked.iter().zip(&line.has).all(|(word, has)| !superlative(word) || *has && !ONE_OF.is_match(&line.text) && {
            // ("The largest in the Solar System", not "moons at their largest".)
            let said = words(&line.text);
            said.iter().enumerate().any(|(at, one)| superlative(one) && said[at + 1..].iter().take(5).any(|next| asked.iter().any(|other| other != word && holds(next, other))))
        });
        let name = !most_or_who(question) || names_someone(&line.text, question, &articles[line.article].title);
        told(line) == asked.len() && most && name && wants.has(&line.text).1 && !beside[line.article]
    };
    let top = *best.first()?;
    // (One nearly as good as the best goes before it where it tells the whole; at 0.5 moons went
    // before planets.)
    let first = best.iter().take_while(|(good, _)| *good > top.0 - 0.3).map(|(_, line)| *line).find(|line| surely(line)).unwrap_or(top.1);
    if told(first) * 2 < asked.len() {
        return None;
    }
    let sure = surely(first);
    let main = named.iter().position(|named| *named).filter(|_| !sure).unwrap_or(first.article);
    // What the article is about comes first; where it is sure, the sentence that tells it does.
    let mut lines: Vec<&Line> = std::iter::once(first).chain(best.iter().map(|(_, line)| *line).filter(|line| !std::ptr::eq(*line, first))).filter(|line| line.article != main || line.nth > 0).take(5).collect();
    if let Some(about) = said.iter().find(|line| line.article == main && line.nth == 0) {
        lines.insert(usize::from(sure && (first.article, first.nth) != (main, 0)).min(lines.len()), about);
    }
    // (Who won in 2020 is not told by an article on all the years, but for its line on that one.)
    if let Some(year) = crate::websearch::won_in(as_asked).filter(|_| !sure) {
        let on_it = |text: &str| crate::websearch::on_year(text, year);
        let start = |article: usize| said.iter().filter(|line| line.article == article && line.nth < 4).map(|line| line.text.as_str()).collect::<Vec<_>>().join(" ");
        let whole = |article: usize| on_it(&articles[article].title) || articles[article].named.as_deref().is_some_and(on_it) || in_title(article) > 0 && on_it(&start(article));
        // ("He won it in 2009, 2010, 2011, 2012, 2015 and 2020" does tell it; "a remake of the 2020 film" does not.)
        static GIVEN: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:awarded|received|crowned|went to|champions?|erhielt|bekam|ausgezeichnet|ging an)\b"));
        let won = |text: &str| crate::websearch::of_year(text, year) && (GIVEN.is_match(text) || tells("won").is_some_and(|(win, _)| win.is_match(text)));
        lines.retain(|line| won(&line.text) || whole(line.article));
    }
    let (mut out, mut of) = (String::new(), usize::MAX);
    for line in lines {
        let more = if line.article == of { format!(" {}", line.text) } else { format!(" {}: {}", articles[line.article].title, line.text) };
        if out.is_empty() || out.chars().count() + more.chars().count() <= LETTERS[usize::from(sure)] {
            out.push_str(&more);
            of = line.article;
        }
    }
    // (The one he named, and no other: its own dates and measures.)
    let line = (0..articles.len()).filter(|at| named[*at]).find_map(|at| {
        let called = [titles[at].as_str(), articles[at].named.as_deref().unwrap_or_default()];
        crate::fact_line::told(as_asked, &called, &articles[at].text, chrono::Local::now().date_naive())
    });
    // (Who won stands in the article on that year's, however he called it.)
    let line = line.or_else(|| crate::fact_line::told(as_asked, &[titles[first.article].as_str()], &articles[first.article].text, chrono::Local::now().date_naive()).filter(|_| sure));
    (!out.is_empty() || line.is_some()).then(|| Found { text: out.trim().chars().take(LETTERS[0] * 2).collect(), sure: sure || line.is_some(), line })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_is_about_the_article_it_names() {
        assert!(names_it("how tall is the eiffel tower", "Eiffel Tower") && names_it("wie hoch ist der kölner dom?", "Kölner Dom"));
        for (question, title) in [("how tall is the eiffel tower", "Gustave Eiffel"), ("who won the last football world cup", "FIFA World Cup"), ("who invented the light bulb", "Light"), ("who invented the light bulb", "Incandescent light bulb")] {
            assert!(!names_it(question, title), "{title}");
        }
        for (question, titles) in [
            ("How tall is the Glass Tower?", "Glass Tower"), ("Who wrote The Lord of the Ponds?", "The Lord of the Ponds"), ("When did the Second Pond War end?", "Second Pond War"), ("Is Musterstadt bigger than Musterdorf?", "Musterstadt|Musterdorf"),
            ("how many hearts does an octopus have", ""), ("What is the capital of Musterland's north?", "Musterland"), ("Was ist die Hauptstadt von Musterland?", "Musterland"),
        ] {
            assert_eq!(names(question), titles, "{question}");
        }
        assert_eq!(topic("When did the Second Pond War end?").as_deref(), Some("Second Pond War end"));
        for (question, looked_up) in [
            ("Who won the last pond regatta?", "won pond regatta"), ("What is a regatta?", "regatta"), ("How tall is the Glass Tower?", "Glass Tower"), ("Wie viele Einwohner hat Musterstadt?", "Einwohner Musterstadt"),
            ("Is it true that goldfish have a three second memory?", "goldfish three second memory"), ("Tell me about the EU.", "EU"), ("suche nach Regatta", "Regatta"),
        ] {
            assert_eq!(topic(question).as_deref(), Some(looked_up), "{question}");
        }
        assert_eq!(topic("?"), None);
        for helped in ["How long is the Rhine?", "How hot is lava?", "Wie hoch ist der Kölner Dom?", "Who won the last football World Cup?", "Who is the king of Musterland?"] {
            assert!(lines_help(helped), "{helped}");
        }
        for alone in ["How many calories are in a banana?", "How many hearts does an octopus have?", "Wie alt wird eine Katze?", "How long does it take to boil an egg?", "Who wrote Faust?", "Wer hat das Auto erfunden?"] {
            assert!(!lines_help(alone), "{alone}");
        }
        for (question, long) in [
            ("Who is the president of the US?", "Who is the president of the United States?"), ("When did World War 2 end?", "When did World War II end?"), ("Wie viele Einwohner hat die EU?", "Wie viele Einwohner hat die Europäischen Union?"),
            ("Tell us how old the U.S.A. is", "Tell us how old the United States is"),
        ] {
            assert_eq!(spelled_out(question), long);
        }
    }

    #[test]
    fn the_sentence_that_answers_is_found_wherever_it_stands() {
        let of = |articles: &[(&str, &str)]| articles.iter().map(|(title, text)| Article { title: title.to_string(), text: text.to_string(), named: None }).collect::<Vec<_>>();
        let line = |question: &str, articles: &[Article]| super::telling(question, articles).and_then(|found| found.line);
        let telling = |question: &str, articles: &[Article]| super::telling(question, articles).map(|found| (found.text, found.sure));
        let cup = of(&[
            ("Pond Cup", "The Pond Cup is a sailing contest of model boats. It was first held in 1931 on a village pond. Forty teams take part in each summer. The reigning champion is the village of Musterdorf, who won their third title at the 2026 contest."),
            ("Pond", "A pond is a small area filled with water. Ducks live on it."),
        ]);
        let (text, sure) = telling("who won the last pond cup", &cup).unwrap();
        assert!(text.starts_with("Pond Cup: The reigning champion is the village of Musterdorf") && text.contains("sailing contest") && sure, "{text}");
        let tower = of(&[
            ("Max Mustermann", "Max Mustermann was an engineer who built the Glass Tower."),
            ("Glass Tower", "The Glass Tower is a lookout in Musterstadt. It is named after its windows. It opened in 1904. The tower is 88 metres (289 ft) tall and has 400 steps."),
        ]);
        let (text, sure) = telling("how tall is the glass tower", &tower).unwrap();
        assert!(text.starts_with("Glass Tower: The tower is 88 metres") && sure, "{text}");
        assert_eq!(line("How tall is the Glass Tower", &tower).as_deref(), Some("The Glass Tower is 88 metres tall, Sir."));
        assert_eq!(line("When was the Glass Tower opened", &tower), None);
        // A number of something else is no height, and one of the highest not the highest.
        let steps = of(&[("Glass Tower", "The Glass Tower is a lookout in Musterstadt. In 2015 it had 6 million visitors on 400 steps. It is among the highest towers of the country.")]);
        assert!(!telling("how tall is the glass tower", &steps).unwrap().1);
        assert!(!telling("what is the highest tower of the country", &steps).unwrap().1);
        // The tower he named, not another one's namesake; and what its article does not tell, it
        // does not tell.
        let mut two = of(&[("Old Glass Tower", "The Old Glass Tower was built in 1827."), ("Glass Tower", "The Glass Tower is a lookout. Its construction ended in AD 80.")]);
        two[1].named = Some("glass tower".to_string());
        assert!(telling("when was the glass tower built", &two).unwrap().0.starts_with("Glass Tower: Its construction ended in AD 80."));
        assert!(!telling("who designed the glass tower", &two).unwrap().1);
        // Who invented one kind of it did not invent it.
        let pie = of(&[("Pie Musterland", "The Pie Musterland was invented in 1962 by Max Mustermann. It has fruit on it."), ("Pie", "A pie is a baked dish.")]);
        assert!(!telling("Who invented pie?", &pie).unwrap().1 && telling("Who invented the Pie Musterland?", &pie).unwrap().1);
        // Who it was is a name, and the largest is one thing's.
        let club = of(&[("Pond Club", "Among its 32 teams, 20 have won a Pond Cup.")]);
        assert!(!telling("who won the pond cup", &club).unwrap().1);
        let ducks = of(&[("Pond World", "The Pond World holds ducks from tiny ones at their largest to ducklings."), ("Quack", "Quack is the fifth duck of the Pond World, and the largest in the Pond World.")]);
        let (text, sure) = telling("what is the largest duck in the pond world", &ducks).unwrap();
        assert!(text.starts_with("Quack: Quack is") && sure, "{text}");
        // An album called like the question tells nothing about it.
        let album = of(&[("Discover Musterland", "Discover Musterland is an album by the pop singer Max Mustermann.")]);
        assert!(!telling("who discovered musterland", &album).is_some_and(|(_, sure)| sure));
        let country = of(&[("Musterland", "Musterland is a country in the north. A developed country, Musterland ranks high in innovation.")]);
        assert!(!telling("Who discovered Musterland?", &country).is_some_and(|(_, sure)| sure));
        let mut play = of(&[("Regatta (footballer)", "Regatta (born 8 May 1979) is a footballer."), ("Max Regatta", "Max Regatta (27 January 1756 – 5 December 1791) was a composer.")]);
        play[1].named = Some("regatta".to_string());
        let (text, sure) = telling("when was regatta born", &play).unwrap();
        assert!(text.starts_with("Max Regatta: Max Regatta (27 January 1756") && sure, "{text}");
        let (text, sure) = telling("when was the glass tower opened", &tower).unwrap();
        assert!(text.contains("It opened in 1904.") && sure, "{text}");
        // Who won it that year: not who came as the champion, nor who had won another cup; and
        // that it is one of sailing stands in its first sentence.
        let mut year = of(&[(
            "2014 Pond Cup",
            "The 2014 Pond Cup was the 20th Pond Cup, a contest of sailing boats. Musterdorf, the defending champions, were eliminated early. The host village of Musterbach, who had won the 2013 Lake Cup, lost to Musterstadt in the semi-finals. In the final, Musterstadt defeated Musterau to win the tournament.",
        )]);
        year[0].named = Some("2014 pond cup".to_string());
        let (text, sure) = telling("Who won the sailing Pond Cup in 2014?", &year).unwrap();
        assert!(text.starts_with("2014 Pond Cup: In the final, Musterstadt defeated Musterau") && sure, "{text}");
        let peak = of(&[("Musterberg", "The Musterberg, at 2,962 m (9,718 ft) above sea level, is the highest peak of the country. It has a cable car whose station lies at 2,805 m.")]);
        assert_eq!(line("How high is the Musterberg?", &[Article { named: Some("musterberg".into()), ..of(&[("Musterberg", &peak[0].text)]).remove(0) }]).as_deref(), Some("The Musterberg is 2,962 metres high, Sir."));
        // A contest is no superlative, and a province's capital not the country's.
        let contest = of(&[("Pond Contest 2024", "The Pond Contest 2024 was the 68th edition of the contest. The village staged the event after winning the 2023 contest. The winner was Musterland with the song \"The Pond\".")]);
        assert_eq!(line("Who won the Pond Contest in 2024?", &contest).as_deref(), Some("Musterland won the Pond Contest in 2024, Sir."));
        let town = of(&[("Musterdorf", "Musterdorf ist mit drei Millionen Einwohnern die größte Stadt Musterlands und die Hauptstadt der Provinz Seeland.")]);
        assert!(!telling("Was ist die Hauptstadt von Musterland?", &town).is_some_and(|(_, sure)| sure) && telling("Was ist die Hauptstadt der Provinz Seeland?", &town).unwrap().1);
        let dense = of(&[("Musterland", "Musterland zählt mit 220 Einwohnern pro Quadratkilometer zu den dichter besiedelten Staaten.")]);
        assert!(!telling("Wie viele Einwohner hat Musterland?", &dense).unwrap().1);
        // Another one's number, and a short name nobody mentions.
        let ponds = of(&[("Pond 7", "Pond 7 is a pond. It was opened in 1931.")]);
        assert!(telling("When was Pond 7 opened?", &ponds).unwrap().1 && !telling("When was Pond 11 opened?", &ponds).unwrap().1 && !telling("When was the TV pond opened?", &ponds).unwrap().1);
        // The article that answers goes first, wherever it was found; one about something else is
        // no answer.
        let people = of(&[("Ducks in Musterland", "Many people in Musterland keep ducks."), ("Musterland", "Musterland is a country. In 2025 its population was 12 million people who live in 40 towns.")]);
        let (text, sure) = telling("how many people live in musterland", &people).unwrap();
        assert!(text.starts_with("Musterland: In 2025 its population was 12 million") && sure, "{text}");
        assert!(telling("why do goldfish forget everything", &tower).is_none());
        // (One on all the years does not tell who won in one of them.)
        let boot = of(&[("Pond Boot", "The Pond Boot is a prize for the best scorer of the Pond League. It was called the Reed Boot from 1994 to 2001, the Frog Boot from 2002 to 2004, the Duck Boot from 2017 to 2020 and the Toad Boot from 2022 to 2024. Max Mustermann won the Pond Boot of the Pond League with 26 goals in the 2012–13 season.")]);
        let told = telling("Who won the Pond Boot in the Pond League in 2020?", &boot);
        assert!(told.as_ref().is_none_or(|(text, sure)| text.is_empty() && !sure), "{told:?}");
        let film = of(&[("The Duck", "The Duck is a film of 2026. It is a picture of life on a pond, a remake of the best film of 2020, The Frog.")]);
        assert!(telling("Who won best picture in 2020?", &film).is_none());
        let often = of(&[("Max Mustermann", "Max Mustermann is a scorer of the Pond League. He won the Pond Boot of the Pond League in 2009, 2010, 2011, 2012, 2015 and 2020.")]);
        assert!(telling("Who won the Pond Boot in the Pond League in 2020?", &often).unwrap().0.contains("and 2020"));
        assert_eq!(plain("The Eiffel Tower (  EYE-fəl; French: [tuʁ ɛfɛl] ) is tall. He (ˈmaks; 3 May 1900 – 4 June 1980) was."), "The Eiffel Tower is tall. He (3 May 1900 – 4 June 1980) was.");
    }

    /// `JAI_ASKED=<folder>` with 1.json, 1.txt …: what he takes from an answer of Wikipedia's to
    /// the question in the text.
    #[test]
    #[ignore]
    fn what_he_takes_from_it() {
        let folder = std::path::PathBuf::from(std::env::var("JAI_ASKED").expect("JAI_ASKED"));
        for n in 1.. {
            let read = |kind: &str| std::fs::read_to_string(folder.join(format!("{n}.{kind}"))).ok();
            let Some(question) = read("txt") else { break };
            let found = |kind: &str| serde_json::from_str(&read(kind).unwrap_or_default()).unwrap_or_default();
            let question = spelled_out(&question);
            // (As he asks: what he names first, and the search only where that does not tell it.)
            let (by_name, all) = (telling(&question, &articles(&Value::Null, &found("named"))), telling(&question, &articles(&found("json"), &found("named"))));
            let alone = by_name.as_ref().is_some_and(|told| told.sure);
            let told = by_name.filter(|told| told.sure).or(all);
            println!("{n}\t{}\t{}\t{:?}\t{}\t{}", topic(&question).unwrap_or_default(), names(&question), told.as_ref().map(|told| (&told.text, told.sure)), u8::from(alone), told.as_ref().and_then(|told| told.line.as_deref()).unwrap_or("-"));
        }
    }

    #[test]
    fn a_seasons_article_names_its_champion() {
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 29).unwrap();
        for (said, title) in [
            ("Who won the Bundesliga in 2020", "2019–20 Bundesliga"),
            ("Who won the 2022 DFB Pokal", "2021–22 DFB-Pokal"),
            ("Who won the Bundesliga in 2000", "1999–2000 Bundesliga"),
            ("Who won the Premier League 2020/21", "2020–21 Premier League"),
            ("Wer hat 2020 die Bundesliga gewonnen", "2019–20 Bundesliga"),
            ("Who won the Bundesliga last season", "2025–26 Bundesliga"),
            ("Who won the Bundesliga last year", "2024–25 Bundesliga"),
            ("Wer hat im letzten Jahr die Bundesliga gewonnen", "2024–25 Bundesliga"),
            ("Who won the most recent World Cup", "2026 FIFA World Cup"),
            ("Who won the European championship in 2024", "UEFA Euro 2024"),
            ("Who won the last World Cup", "2026 FIFA World Cup"),
            ("Who won the World Cup in 2014", "2014 FIFA World Cup"),
            ("Wer hat die letzte Fußball-WM gewonnen", "2026 FIFA World Cup"),
            ("Who won the Champions League 2023", "2022–23 UEFA Champions League"),
            ("Wer hat den ESC 2026 gewonnen", "Eurovision Song Contest 2026"),
            ("Who won the F1 championship last year", "2025 Formula One World Championship"),
        ] {
            assert_eq!(season(said, today).map(|(_, titles)| titles[0].1.clone()).as_deref(), Some(title), "{said}");
        }
        let first = chrono::NaiveDate::from_ymd_opt(2027, 1, 3).unwrap();
        assert_eq!(season("Who won the Bundesliga", first).unwrap().1.into_iter().map(|(_, title)| title).collect::<Vec<_>>(), ["2026–27 Bundesliga", "2025–26 Bundesliga"], "this year's may not be over");
        for other in [
            "Who won the women's Bundesliga in 2020", "Who won the handball Bundesliga in 2020", "Who won the Bundesliga match yesterday", "Who won the golden boot in the Premier League in 2020", "Who won the World Cup in 2015",
            "How many teams played in the Bundesliga in 2020", "Who won the Formula 1 race in Monaco", "Who won the first World Cup", "Who won the World Cup the most", "Who won the Club World Cup", "Who won the FIFA Club World Cup in 2022", "Wer hat die Club-WM gewonnen", "Who won the Premier League this season", "Who won the 2. Bundesliga in 2020", "Who won the rugby World Cup", "Who won the lottery",
        ] {
            assert_eq!(season(other, today), None, "{other}");
        }
        assert_eq!(champion("| champions = \n| champions_other = {{fbaicon|ENG}} [[Manchester City F.C.|Manchester City]]\n").as_deref(), Some("Manchester City"));
        assert_eq!(champion("| champions      = ESP\n").as_deref(), Some("Spain"));
        assert_eq!(champion("| champions      = TBD\n"), None);
        assert_eq!(champion("| winner = {{esc|Bulgaria|y=2026}}<br>\"[[Some Song]]\"\n").as_deref(), Some("Bulgaria"));
        assert_eq!(champion("| champions      = {{nowrap|[[List of champions|Drivers' Champion]]: [[Max Mustermann]]}} <br>{{nowrap|[[Others]]}}\n").as_deref(), Some("Max Mustermann"));
        assert_eq!(champion("{{Infobox\n|season = 2020\n|champions                  = [[FC Bayern Munich|Bayern Munich]]<br>29th title\n}}").as_deref(), Some("Bayern Munich"));
        assert_eq!(champion("| champions = [[RB Leipzig]] (1st title)\n").as_deref(), Some("RB Leipzig"));
        assert_eq!(champion("| champions    = Spain\n").as_deref(), Some("Spain"));
        assert_eq!(champion("| champions = \n| relegated = [[Musterstadt]]\n"), None, "not over yet");
    }

    /// `JAI_ASK="who won the last world cup|…"`: what it says to each, asked for real.
    #[tokio::test]
    #[ignore]
    async fn what_wikipedia_says() {
        for ask in std::env::var("JAI_ASK").expect("JAI_ASK").split('|') {
            let begun = std::time::Instant::now();
            let found = answers(ask).await;
            let told = found.as_ref().map(|found| (found.sure, found.line.as_deref().unwrap_or("-"), found.text.as_str()));
            println!("* {ask} [{} ms]: {told:?}", begun.elapsed().as_millis());
            tokio::time::sleep(std::time::Duration::from_secs(4)).await;
        }
    }
}
