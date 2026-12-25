//! A plain fact out of an article told in one sentence, without the language model: the dates of a
//! life or a war, how high or how long a thing is, how many people live in a place. (A small model
//! that had read "15 April 1452 – 2 May 1519" said "the 15th of May"; 2026-12-25.) Only what stands
//! there word for word; everything else is the model's to put into words.

use crate::calc::{spoken_date, MONTHS};
use crate::deep_research_engine::split_sentences;
use crate::pattern::{re, Regex};
use chrono::{Datelike, NaiveDate};
use std::sync::LazyLock;

/// A day, or the year where no more is told.
#[derive(Clone, Copy)]
enum When {
    Day(NaiveDate),
    Year(i32),
}

impl When {
    fn of(text: &str) -> Option<Self> {
        static DATE: LazyLock<Regex> = LazyLock::new(|| re(r"(?:(\d{1,2})\.? (\p{L}{3,9})\.?,? |(\p{L}{3,9}) (\d{1,2}),? )?\b(\d{3,4})\b"));
        let c = DATE.captures(text)?;
        let year = c[5].parse().ok()?;
        let day = c.get(1).or(c.get(4)).and_then(|day| day.as_str().parse().ok());
        let month = c.get(2).or(c.get(3)).and_then(|month| MONTHS.iter().find(|(name, _)| *name == month.as_str().to_lowercase())).map(|(_, month)| *month);
        Some(month.zip(day).and_then(|(month, day)| NaiveDate::from_ymd_opt(year, month, day)).map_or(Self::Year(year), Self::Day))
    }

    fn told(self, today: NaiveDate) -> String {
        match self {
            Self::Day(day) => format!("on {}", spoken_date(day, today)),
            Self::Year(year) => format!("in {year}"),
        }
    }

    /// The years from here to there, and whether that is sure to the year.
    fn years_to(self, end: Self) -> (i32, bool) {
        match (self, end) {
            (Self::Day(from), Self::Day(to)) => (to.year() - from.year() - i32::from((to.month(), to.day()) < (from.month(), from.day())), true),
            (from, to) => (to.year() - from.year(), false),
        }
    }

    fn year(self) -> i32 {
        match self {
            Self::Day(day) => day.year(),
            Self::Year(year) => year,
        }
    }
}

/// What stands in the brackets behind the name an article begins with, without what is in brackets
/// there itself.
fn brackets(article: &str) -> Option<String> {
    let (name, rest) = article.split_once('(')?;
    let told = name.split_whitespace().any(|word| matches!(word, "is" | "was" | "are" | "were" | "ist" | "war" | "sind" | "waren"));
    let (mut inside, mut deep) = (String::new(), 0);
    for c in rest.chars().take(400) {
        match c {
            '(' | '[' => deep += 1,
            ')' if deep == 0 => return (!told && (2..=140).contains(&name.chars().count())).then_some(inside),
            ')' | ']' => deep -= 1,
            c if deep == 0 => inside.push(c),
            _ => {}
        }
    }
    None
}

/// The dates in those brackets: "(15 April 1452 – 2 May 1519)", "(born August 5, 1930)",
/// "(* 28. August 1749 in …; † 22. März 1832 in …)". None: there are none, or only rough ones.
fn span(article: &str) -> Option<(When, Option<When>)> {
    // (Nor are the years of a reign those of a life: "(r. 240–270)".)
    static ROUGHLY: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:c|ca|fl|r|reg|reign(?:ed)?|ruled|regierte|circa|baptised|baptized|getauft|before|after|between|or|BCE?|v\. ?Chr|um|vor|nach|oder|zwischen)\b|\?"));
    let inside = brackets(article).filter(|inside| !ROUGHLY.is_match(inside))?;
    let (from, to) = inside.split_once(['–', '†', '—']).map_or((inside.as_str(), None), |(from, to)| (from, Some(to)));
    // (A year alone is no life: "(1984)".)
    let alone = to.is_none() && !from.contains("born") && !from.contains("geboren") && !from.contains('*');
    Some((When::of(from).filter(|_| !alone)?, to.and_then(When::of)))
}

/// What was asked, in one sentence. `names`: what the article is called, and what he called it, in
/// small letters: only what was asked about that very thing is read out of it. `sentence`: the one
/// in it that surely tells a measure.
pub fn told(question: &str, names: &[&str], article: &str, today: NaiveDate) -> Option<String> {
    let question = question.trim_end_matches(['?', '.', '!', ' ']);
    if let Some(line) = winner(question, names, article) {
        return Some(line);
    }
    // ("Mozart when he wrote Figaro", "the reign of Louis XIV", "the Danube in Germany".)
    let its = |name: &str| {
        let name = name.to_lowercase();
        let bare = ["the ", "der ", "die ", "das ", "den "].iter().find_map(|article| name.strip_prefix(article)).unwrap_or(&name);
        names.iter().any(|known| *known == name || *known == bare || known.strip_prefix("the ") == Some(bare))
    };
    dates(question, article, today).or_else(|| place(question, article, today)).or_else(|| measure(question, article)).filter(|(name, _)| its(name)).map(|(_, line)| line)
}

/// Whether a text is German, by the little words of both languages. (A name in it says nothing:
/// "Zürich has a population of 443,037".)
fn in_german(text: &str) -> bool {
    const LITTLE: [&[&str]; 2] = [&["the", "a", "an", "of", "and", "is", "was", "has", "with", "in", "its", "it"], &["der", "die", "das", "und", "ist", "war", "hat", "ein", "eine", "mit", "von", "auf", "in"]];
    let [english, german] = LITTLE.map(|little| text.split_whitespace().filter(|word| little.contains(&word.to_lowercase().as_str())).count());
    german > english
}

/// What a line tells of, and the line.
type Told = (String, String);

static WHERE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i)^(?:where|in (?:what|which) (?:city|town|place|country)) (?:was (.+?) (born)|did (.+?) die)$|^(?:wo|in welche[rmn] (?:stadt|ort|land)) (?:(?:wurde|ist) (.+?) (geboren)(?: worden)?|ist (.+?) (?:gestorben|verstorben)|starb (.+?))$")
});

/// Whether a question asks where somebody was born or died.
pub fn asks_where(question: &str) -> bool {
    WHERE.is_match(question.trim_end_matches(['?', '.', '!', ' ']))
}

/// A German name of a place in English: "die Schweiz" is Switzerland. (He speaks English.)
fn in_english(name: &str) -> String {
    const ENGLISH: &[(&str, &str)] = &[
        ("Wien", "Vienna"), ("München", "Munich"), ("Köln", "Cologne"), ("Nürnberg", "Nuremberg"), ("Braunschweig", "Brunswick"), ("Rom", "Rome"), ("Mailand", "Milan"), ("Florenz", "Florence"), ("Venedig", "Venice"),
        ("Neapel", "Naples"), ("Turin", "Turin"), ("Genua", "Genoa"), ("Prag", "Prague"), ("Warschau", "Warsaw"), ("Krakau", "Krakow"), ("Moskau", "Moscow"), ("Sankt Petersburg", "Saint Petersburg"), ("Brüssel", "Brussels"),
        ("Lissabon", "Lisbon"), ("Athen", "Athens"), ("Kopenhagen", "Copenhagen"), ("Genf", "Geneva"), ("Zürich", "Zurich"), ("Straßburg", "Strasbourg"), ("Kairo", "Cairo"), ("Tokio", "Tokyo"), ("Peking", "Beijing"),
        ("Danzig", "Gdansk"), ("Breslau", "Wroclaw"), ("Den Haag", "The Hague"), ("Havanna", "Havana"), ("Mexiko-Stadt", "Mexico City"), ("Sevilla", "Seville"), ("Schloss Clos Lucé", "Château du Clos Lucé"),
        ("Deutschland", "Germany"), ("Deutsches Reich", "Germany"), ("Österreich", "Austria"), ("Schweiz", "Switzerland"), ("Frankreich", "France"), ("Italien", "Italy"), ("Spanien", "Spain"), ("Schottland", "Scotland"), ("Irland", "Ireland"),
        ("Nordirland", "Northern Ireland"), ("Vereinigtes Königreich", "the United Kingdom"), ("Niederlande", "the Netherlands"), ("Niederlanden", "the Netherlands"), ("Belgien", "Belgium"), ("Dänemark", "Denmark"), ("Schweden", "Sweden"), ("Norwegen", "Norway"), ("Finnland", "Finland"),
        ("Polen", "Poland"), ("Tschechien", "the Czech Republic"), ("Ungarn", "Hungary"), ("Rumänien", "Romania"), ("Griechenland", "Greece"), ("Türkei", "Turkey"), ("Russland", "Russia"), ("Ägypten", "Egypt"), ("Südafrika", "South Africa"),
        ("Indien", "India"), ("Vereinigte Staaten", "the United States"), ("Kanada", "Canada"), ("Mexiko", "Mexico"), ("Brasilien", "Brazil"), ("Argentinien", "Argentina"), ("Kuba", "Cuba"), ("Kalifornien", "California"), ("Australien", "Australia"),
        ("Neuseeland", "New Zealand"), ("Jamaika", "Jamaica"), ("Serbien", "Serbia"), ("Kroatien", "Croatia"), ("Bayern", "Bavaria"), ("Sachsen", "Saxony"), ("Steiermark", "Styria"), ("Tirol", "Tyrol"), ("Sansibar", "Zanzibar"), ("Thüringen", "Thuringia"), ("Toskana", "Tuscany"),
        ("USA", "the United States"), ("Slowakei", "Slovakia"), ("Slowenien", "Slovenia"), ("Bulgarien", "Bulgaria"), ("Lettland", "Latvia"), ("Litauen", "Lithuania"), ("Estland", "Estonia"), ("Luxemburg", "Luxembourg"),
        ("Island", "Iceland"), ("Grönland", "Greenland"), ("Weißrussland", "Belarus"), ("Belarus", "Belarus"), ("Georgien", "Georgia"), ("Südkorea", "South Korea"), ("Nordkorea", "North Korea"), ("Philippinen", "the Philippines"),
        ("Indonesien", "Indonesia"), ("Marokko", "Morocco"), ("Tunesien", "Tunisia"), ("Algerien", "Algeria"), ("Äthiopien", "Ethiopia"), ("Kenia", "Kenya"), ("Kolumbien", "Colombia"), ("Bolivien", "Bolivia"), ("Europa", "Europe"), ("Afrika", "Africa"),
        ("Asien", "Asia"), ("Nordamerika", "North America"), ("Südamerika", "South America"), ("Welt", "the world"), ("Eiffelturm", "The Eiffel Tower"), ("Kölner Dom", "Cologne Cathedral"), ("Berliner Fernsehturm", "The Berlin TV Tower"),
        ("Freiheitsstatue", "The Statue of Liberty"), ("Donau", "The Danube"), ("Rhein", "The Rhine"), ("Nil", "The Nile"), ("Amazonas", "The Amazon"), ("Wolga", "The Volga"), ("Mosel", "The Moselle"), ("Themse", "The Thames"),
        ("Bodensee", "Lake Constance"), ("Genfer See", "Lake Geneva"), ("Marianengraben", "The Mariana Trench"), ("Ärmelkanal", "The English Channel"), ("Chinesische Mauer", "The Great Wall of China"),
        ("Ostsee", "The Baltic Sea"), ("Nordsee", "The North Sea"), ("Mittelmeer", "The Mediterranean Sea"), ("Schwarze Meer", "The Black Sea"), ("Rote Meer", "The Red Sea"), ("Tote Meer", "The Dead Sea"), ("Kaspische Meer", "The Caspian Sea"),
        ("Pazifik", "The Pacific Ocean"), ("Atlantik", "The Atlantic Ocean"), ("Baikalsee", "Lake Baikal"), ("Suezkanal", "The Suez Canal"), ("Panamakanal", "The Panama Canal"), ("Eurotunnel", "The Channel Tunnel"),
        ("Gotthard-Basistunnel", "The Gotthard Base Tunnel"), ("Berliner Mauer", "The Berlin Wall"), ("Jangtsekiang", "The Yangtze"), ("Jangtse", "The Yangtze"), ("Nord-Ostsee-Kanal", "The Kiel Canal"), ("Hadrianswall", "Hadrian's Wall"), ("Transsibirische Eisenbahn", "The Trans-Siberian Railway"), ("Indische Ozean", "The Indian Ocean"), ("Indischer Ozean", "The Indian Ocean"),
    ("Fuji", "Mount Fuji"), ("Fudschijama", "Mount Fuji"), ("Vierwaldstättersee", "Lake Lucerne"), ("Zürichsee", "Lake Zurich"), ("Genfersee", "Lake Geneva"), ("Genfer See", "Lake Geneva"), ("Comer See", "Lake Como"), ("Gardasee", "Lake Garda"), ("Luzern", "Lucerne"), ("Ulmer Münster", "Ulm Minster"), ("Großglockner", "The Grossglockner"), ("Kilimandscharo", "Mount Kilimanjaro"), ("Vesuv", "Mount Vesuvius"), ("Ätna", "Mount Etna"),
    ];
    let bare = without_article(name);
    ENGLISH.iter().find(|(german, _)| german.eq_ignore_ascii_case(bare)).map_or(name, |(_, english)| english).to_string()
}

fn without_article(name: &str) -> &str {
    ["der ", "die ", "das ", "den ", "dem ", "Der ", "Die ", "Das "].iter().find_map(|article| name.strip_prefix(article)).unwrap_or(name)
}

/// "Where was he born", from the brackets of a German article: "(* 27. Januar 1756 in Salzburg,
/// Erzstift Salzburg; † 5. Dezember 1791 in Wien)".
fn place(question: &str, article: &str, today: NaiveDate) -> Option<Told> {
    static THERE: LazyLock<Regex> = LazyLock::new(|| re(r"\b(in|im|auf|bei|am) ((?:de[rnm] )?\p{Lu}[^;,†()]*(?:, [\p{L}-]+$)?)"));
    let c = WHERE.captures(question)?;
    let born = c.get(2).or(c.get(5)).is_some();
    let name = [1, 3, 4, 6, 7].into_iter().find_map(|k| c.get(k))?.as_str().trim();
    let (from, to) = span(article)?;
    let inside = brackets(article)?;
    let (birth, death) = inside.split_once('†').map_or((inside.as_str(), None), |(birth, death)| (birth, Some(death)));
    // (Up to what else is told there: "; eigentlich Lionardo di ser Piero".)
    let there = if born { birth } else { death? }.split(';').next()?;
    let probably = if ["vermutlich", "wahrscheinlich", "wohl"].iter().any(|word| there.contains(word)) { "probably " } else { "" };
    let there = THERE.captures(there.trim())?;
    let way = match &there[1] {
        "auf" | "am" => "at",
        "bei" => "near",
        _ => "in",
    };
    // ("In Hamburg als Angela Mustermann".)
    let there = there[2].split(" als ").next()?.trim().replace(" bei ", " near ").replace(" im heutigen ", ", now in ");
    let there = there.split(", ").map(in_english).collect::<Vec<_>>().join(", ");
    let (verb, when) = if born { ("was born", from) } else { ("died", to?) };
    Some((name.to_string(), format!("{name} {verb} {probably}{way} {there}, Sir, {}.", when.told(today))))
}

fn first<'a>(asked: &Regex, question: &'a str) -> Option<&'a str> {
    asked.captures(question).and_then(|c| (1..c.len()).find_map(|k| c.get(k))).map(|name| name.as_str().trim())
}

fn dates(question: &str, article: &str, today: NaiveDate) -> Option<Told> {
    static BORN: LazyLock<Regex> = LazyLock::new(|| {
        re(r"(?i)^(?:when|(?:in )?(?:what|which) year) (?:was|were) (.+?) born$|^when(?:'s|’s| is| was) (.+?)(?:'s|’s|'|’) birthday$|^(?:wann|in welchem jahr) (?:wurde|ist|war) (.+?) geboren(?: worden)?$|^wann hat(?:te)? (.+?) geburtstag$")
    });
    static DIED: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:when|(?:in )?(?:what|which) year) did (.+?) die$|^(?:wann|in welchem jahr) ist (.+?) (?:gestorben|verstorben)$|^(?:wann|in welchem jahr) starb (.+?)$"));
    static OLD: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^how old (?:is|was) (.+?)(?: (?:now|today|when (?:he|she|they) died))?$|^wie alt (?:ist|war|wurde) (.+?)$"));
    static WAR: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^when did (.+?) (start|begin|break out|end)$"));
    // (Somebody: not "the Eiffel Tower", which is old in another way.)
    let name = |asked: &Regex| first(asked, question).filter(|name| name.starts_with(char::is_uppercase) && !name.starts_with("The ") && !name.starts_with("Der ") && name.split_whitespace().count() <= 5);
    if let Some(c) = WAR.captures(question) {
        let (from, Some(to)) = span(article)? else { return None };
        let thing = capital(&c[1]);
        let line = if &c[2] == "end" { format!("{thing} ended {}, Sir.", to.told(today)) } else { format!("{thing} began {}, Sir.", from.told(today)) };
        return Some((thing, line));
    }
    if let Some(name) = name(&BORN) {
        return span(article).map(|(born, _)| (name.to_string(), format!("{name} was born {}, Sir.", born.told(today))));
    }
    if let Some(name) = name(&DIED) {
        let line = match span(article)? {
            (_, Some(died)) => format!("{name} died {}, Sir.", died.told(today)),
            (_, None) => format!("{name} is alive, Sir, as far as Wikipedia knows."),
        };
        return Some((name.to_string(), line));
    }
    let name = name(&OLD)?;
    let (born, died) = span(article)?;
    let (years, sure) = born.years_to(died.unwrap_or(When::Day(today)));
    let about = if sure { "" } else { "about " };
    // (Nobody is older: the brackets were about something else.)
    (0..=122).contains(&years).then(|| match died {
        Some(died) => format!("{name} died {}, Sir, at the age of {about}{years}.", died.told(today)),
        None => format!("{name} is {about}{years}, Sir, born {}.", born.told(today)),
    }).map(|line| (name.to_string(), line))
}

fn capital(name: &str) -> String {
    let mut letters = name.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

/// The value of a number, and its places behind the point. (None: "2,7" in an English text is no
/// 27, and "1.87" in a German one no 187.)
fn value(number: &str, sentence: &str) -> Option<(f64, usize)> {
    let (thousands, point) = if in_german(sentence) { ('.', ',') } else { (',', '.') };
    // (The Swiss write 440'935.)
    let number = number.replace(['\'', '’'], "");
    let (whole, places) = number.split_once(point).unwrap_or((&number, ""));
    if whole.split(thousands).skip(1).any(|group| group.len() != 3) {
        return None;
    }
    let value = format!("{}.{places}0", whole.replace(thousands, "")).parse().ok()?;
    Some((value, places.len()))
}

/// A number as English writes it: "1,141.2". ("2,917.727" metres are 2,918, "42.195" kilometres
/// are that.)
fn figure(number: &str, sentence: &str, unit: &str) -> Option<String> {
    let (value, places) = value(number, sentence)?;
    let text = if places > if unit == "kilometres" { 3 } else { 2 } { format!("{value:.0}") } else { format!("{value:.places$}") };
    let whole = text.split('.').next().unwrap_or_default().len();
    let digits = text.chars().enumerate().flat_map(|(at, c)| [(at > 0 && at < whole && (whole - at) % 3 == 0).then_some(','), Some(c)]);
    Some(digits.flatten().collect())
}

/// What of a thing is asked for.
#[derive(Clone, Copy, PartialEq)]
enum Way {
    High,
    Long,
    Deep,
    People,
}

/// How a measure is meant: a sea has a mean depth and a greatest one.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Plain,
    Mean,
    Most,
}

/// What is asked for, as he said it ("tall", "is"), and of what.
struct Asked<'a> {
    way: Way,
    word: &'static str,
    verb: &'static str,
    thing: &'a str,
}

fn asked(question: &str) -> Option<Asked<'_>> {
    static HOW: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:how|wie) (tall|high|long|deep|hoch|lang|tief) (is|are|ist|sind) (.+)$|^what(?:'s|’s| is) the (height|length|depth) of (.+)$"));
    static MANY: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"(?i)^how many (?:people|inhabitants|residents) (?:live|are|are there|are living) in (.+?)$|^how many (?:people|inhabitants|residents) does (.+?) have$|^what(?:'s|’s| is) the population of (.+?)$",
            r"|^wie viele (?:einwohner|menschen) (?:hat|leben in|wohnen in|gibt es in) (.+?)$"
        ))
    });
    let question = question.trim_end_matches(['?', '.', '!', ' ']);
    // ("How many people live there", said of the Eiffel Tower.)
    let is_place = |thing: &str| !["tower", "turm", "bridge", "brücke", "building", "church", "cathedral", "museum", "stadium", "palace", "castle", "mountain", "river", "lake"].iter().any(|no| thing.to_lowercase().ends_with(no));
    if let Some(thing) = first(&MANY, question).filter(|place| place.split_whitespace().count() <= 4 && is_place(place)) {
        return Some(Asked { way: Way::People, word: "", verb: "", thing });
    }
    let c = HOW.captures(question)?;
    let (way, word) = match c.get(1).or(c.get(4))?.as_str().to_lowercase().as_str() {
        "high" | "hoch" | "height" => (Way::High, "high"),
        "tall" => (Way::High, "tall"),
        "long" | "lang" | "length" => (Way::Long, "long"),
        _ => (Way::Deep, "deep"),
    };
    let verb = if c.get(2).is_some_and(|verb| ["are", "sind"].iter().any(|many| verb.as_str().eq_ignore_ascii_case(many))) { "are" } else { "is" };
    let thing = c.get(3).or(c.get(5))?.as_str().trim();
    // (An article tells the mountain's height, not its face's.)
    let a_part = ["nordwand", "südwand", "ostwand", "westwand", " face"].iter().any(|part| thing.to_lowercase().ends_with(part));
    (!a_part && thing.split_whitespace().count() <= 6).then_some(Asked { way, word, verb, thing })
}

/// Whether a sentence tells the measure a question asks for, and of the thing itself. None: it asks
/// for no such measure.
pub fn measures(question: &str, sentence: &str) -> Option<bool> {
    let asked = asked(question)?;
    Some(if asked.way == Way::People { inhabitants(sentence).is_some() } else { !own(&asked, sentence).is_empty() })
}


/// The measures in a sentence that are the thing's own, as they are told, with how far from its
/// word each stands. Not a part's ("its 1,800-metre north face", "2,415 km of its length are
/// navigable"), nor an old one ("initially standing at 146.6 metres"), nor another thing's.
fn own(asked: &Asked, sentence: &str) -> Vec<(usize, String, Kind)> {
    static METRES: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"(?i)(?:\b(about|around|approximately|roughly|some|nearly|almost|rund|etwa|circa|ca\.|ungefähr|knapp|more than|over|at least|über|mehr als|mindestens) )?\b(\d[\d.,'’]*\d|\d)(?: ?± ?[\d.,]*\d)?(?: ?(?:–|-|to|bis) ?(\d[\d.,'’]*\d|\d))?",
            r"(?: |-|\x{a0})?(m|km|cm|mm|met(?:re|er)n?s?|kilomet(?:re|er)n?s?|(?:c|z)entimet(?:re|er)n?s?)\b"
        ))
    });
    /// The words of each way before a measure and behind it, the nouns that have it ("a
    /// 3,967-metre mountain"), and what makes a measure somebody else's, anywhere beside it or only
    /// before it.
    static WORDS: LazyLock<[[Regex; 5]; 3]> = LazyLock::new(|| {
        [
            [
                r"(?:heights?|elevation|altitude|(?:tall|high)est|\w*höhe|höchste[nrs]?)",
                r"(?:tall|high|height|elevation|(?:tall|high)est|hoch|hohe[nrs]?|\w*höhe|höchste[nrs]?|ü\.|above (?:mean )?(?:sea level|the (?:sea|adriatic))|über (?:dem|der) (?:meer\w*|adria))",
                r"(?:mountain|peak|hill|summit|\w*volcano|\w*tower|skyscraper|building|structure|statue|monument|obelisk|\w*falls?|pyramid|church|cathedral|\w*berg|\w*gipfel|\w*vulkan|\w*turm|\w*haus|\w*gebäude|\w*bauwerk)",
                concat!(
                    r"(?:(?:north|south|east|west)(?:ern)? (?:face|wall|side)|(?:nord|süd|ost|west)wand|cliffs?|clouds?|plumes?|ash|smoke|erupt\w*|ausbruch\w*|gain|climb\w*|ascen\w*|camps?|stations?|railway|cable car|seilbahn|",
                    r"bergstation|prominence|schartenhöhe|dominanz|craters?|kraters?|waves?|tsunami|snow|schnee|schneefall|plateau|platforms?|(?:observation|viewing) (?:deck|level|platform)|decks?|\w*plattform|pedestal|sockel|initial\w*|original\w*|",
                    r"former\w*|previous\w*|at the time|until|errichtungszeitpunkt|damals|ursprünglich\w*|einst|(?:average|mean) (?:height|elevation|altitude)|durchschnittlich\w*|lower|less|smaller|(?:tall|high)er than|höher als|niedriger|",
                    r"distance|planned|proposed|geplant\w*|width|breadth|\w*breite|length|\w*länge|diameter|\w*durchmesser|aussicht\w*|\w*etage|\w*restaurants?)"
                ),
                r"(?:peaks|summits|mountains|gipfeln|bergen|roof\w*|helipad|will|would|unknown|rang(?:ed|es|ing) (?:from|between))",
            ],
            [
                r"(?:lengths?|long|longest|distance|lang|\w*länge|längste[nrs]?)",
                r"(?:long|longest|length|lang|lange[nrs]?|\w*länge|längste[nrs]?)",
                r"(?:\w*tunnel|river|road|highway|route|motorway|\w*bridge|canal|wall|trail|railway|line|strait|fjord|reef|pier|race|\w*fluss|\w*strom|\w*straße|autobahn|\w*brücke|\w*kanal|\w*mauer|\w*strecke)",
                concat!(
                    r"(?:navigable|schiffbar\w*|sections?|portions?|parts?|stretch of|\w*abschnitt\w*|teil\w*|under (?:the )?(?:sea|water)|unter (?:dem )?(?:meer|wasser)\w*|combined|together|gemeinsam\w*|zusammen|",
                    r"borders?|\w*grenze|coast\w*|\w*küste\w*|spans?|\w*spannweite|delta|initial\w*|original\w*|ursprünglich\w*|planned|geplant\w*|former\w*|extended|extension|away|entfernt|apart|catchment|basin|einzugsgebiet\w*|",
                    r"width|breadth|\w*breite|height|\w*höhe|depth|\w*tiefe|diameter|\w*durchmesser)"
                ),
                concat!(
                    r"(?:(?:its|whose|ihre[nmr]?|seine[nmr]?|dessen|deren) (?:[\w-]+ ){0,2}(?:tributary|nebenfluss\w*)|tributaries|nebenflüsse\w*|oberlauf|quellfl\w*|head(?:water|stream)s?|furthest source|direct distance|luftlinie|direkte|descend\w*|drops?|elevation|altitude|gefälle|höhenunterschied|",
                    r"(?:unter|ober|erst|letzt|restlich)en|lower|upper|first|last|remaining|will|would)"
                ),
            ],
            [
                r"(?:depths?|deep|deepest|tief|\w*tiefe|tiefste[nrs]?)",
                r"(?:deep|depth|deepest|tief|tiefe[nrs]?|\w*tiefe|tiefste[nrs]?)",
                r"(?:trench|canyon|gorge|hole|graben|schlucht)",
                concat!(
                    r"(?:(?:de|in)creas\w*|drop\w*|fall\w*|fell|ris\w*|rose|sink\w*|sank|lower\w*|shr[iau]nk\w*|snow|schnee|visib\w*|sicht\w*|div(?:e|ed|er|ers|ing)|\w*tauch\w*|drill\w*|gebohrt|less than|weniger als|sediment\w*|",
                    r"width|breadth|\w*breite|length|\w*länge|height|\w*höhe|calderas?|craters?|\w*krater)"
                ),
                r"(?:will|would|(?:between|zwischen) [\d.,]+ (?:and|und)|(?:at|in|from|aus) (?:an? |the |einer )?(?:depths?|tiefe) (?:of|von))",
            ],
        ]
        .map(|words| words.map(|words| re(&format!(r"(?i)(?:^|\W){words}(?:$|\W)"))))
    });
    /// "Its 242.6 m spire"; "will decrease by 9 m".
    static ITS_MAST: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^\W*(?:[\w-]+ ){0,2}(?:spire|antenna|mast|pedestal|spitze|antenne)\b"));
    static BY: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:by|um)\s*$"));
    /// "Before glaciation it was 7,000 m high"; "mit einer Länge von 164 km eröffnet".
    static WAS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:was|were|had been|used to be|war|waren)(?: [\w-]+){0,3}\s*$"));
    static THEN: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^\W*(?:[\w-]+ ){0,2}(?:eröffnet|(?:hoch|lang|tief) war|when (?:it )?(?:opened|completed|built)|at (?:its|the) opening)\b"));
    /// Before the whole of it: "its current height of 67 m".
    static TOTAL: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:(?:current|total|overall|full) (?:height|length|depth)|gesamt(?:höhe|länge|tiefe)|insgesamt)\W+(?:(?:of|is|von|beträgt) )?$"));
    /// Said right behind another measure of it.
    static ELSE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?: \([^)]*\))?,? ?(?:wide|broad|breit|in diameter|per |pro |/|²|³|square|quadrat|(tall|high|hoch)|(long|lang)|(deep|tief))"));
    /// "Kathmandu (1,400 m", "after Mount Everest at 8,849 m", "after Crater Lake in Oregon (1,949 ft
    /// or 594 m".
    static NAMED: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"(\p{Lu}[\p{L}'’-]{2,})(?: \((?:insgesamt |rund |etwa |about )?|,? (?:at|with) )$",
            r"|\b(?:after|than|behind|followed by|compared (?:to|with)|like|nach|als|hinter|vor) (?:the |der |dem |den |die |das )?(\p{Lu}[^,;()]{2,40}?) \([^()]*$"
        ))
    });
    /// "The highest mountain in Seeland at 1,038 metres": that is where it stands.
    static THERE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:in|of|on|im|der|des) ((?:[\p{L}'’-]+ ){0,4}?[\p{L}'’-]+),? (?:at|with) $"));
    /// "1,000 metres above the city around it"; "7500 m Höhe über dem Meeresboden".
    static ABOVE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^\W*(?:\w+ )?(?:above|over|über) (?:the |its |their |dem |der |den |ihrem |seinem )?(?:(sea|mean|ground|water|street|adria\w*|meer\w*|normal\w*|nn|nhn|wasser\w*|boden|grund|erd\w*)\b(?: (floor|bed|bottom))?|\w+)"));
    /// "At an altitude of 1,750 m is the hut".
    static THERE_IS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^\W*(?:is|are|lies?|stands?|sits?|there|liegt|steht|befindet) "));
    static AT_HEIGHT: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:at|in|auf) (?:an? |the |einer )?(?:altitude|elevation|height|höhe) (?:of|von)\s*$"));
    static OF_IT: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:of which|davon|darunter|wovon)\b"));
    static BRACKETS: LazyLock<Regex> = LazyLock::new(|| re(r" ?\([^()]*\)"));
    /// "110 kilometres northwest of Hamburg".
    static AWAY: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^\W*(?:[\w-]+ )?(?:(?:north|south|east|west)\w* (?:of|from)|away|from|off|downstream|upstream|entfernt|(?:nörd|süd|öst|west|nordöst|nordwest|südöst|südwest)lich)\b"));
    /// "At 157 m (515 ft), the cathedral is the tallest …".
    static FIRST: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:at|with|mit)\s*$"));
    /// "The highest peak rises to 2,917 metres".
    static RISES: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:rises?|rising|stands?|standing|reach(?:es|ing)|towers?|soars?|culminat(?:es|ing))(?: to| at| in)?\s*$"));
    static AN: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:an?|the|ein|eine[rnms]?|der|die|das) (?:[\w-]+,? ){0,2}$"));
    static RUNS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:flow|run|stretch|extend|travers|fließ|verl[aä]uf|erstreck)\w*\b([^.;]*)$"));
    static THROUGH: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:through|within|across|inside|parallel|durch|innerhalb)\b"));
    static MEAN: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:average|mean|durchschnittlich\w*|mittlere\w*|im mittel|im durchschnitt)\b"));
    static MOST: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:maximum|maximal\w*|max\.|deepest|greatest|tiefste\w*|größte\w*|höchstens)"));
    let which = match asked.way {
        Way::High => 0,
        Way::Long => 1,
        Way::Deep => 2,
        Way::People => return Vec::new(),
    };
    let [ahead, behind, nouns, never, never_before] = &WORDS[which];
    let thing = asked.thing.to_lowercase();
    let its = |name: &str| thing.contains(name) || thing.split_whitespace().any(|word| word.chars().count() > 3 && name.contains(word));
    let (mut found, mut last) = (Vec::new(), 0);
    for c in METRES.captures_iter(sentence) {
        let at = c.get(0).expect("the whole").range();
        // (What stands before another measure belongs to that.)
        let before = &sentence[last..at.start];
        let before = BRACKETS.replace_all(before, "");
        let before = before.char_indices().rev().nth(120).map_or(&*before, |(from, _)| &before[from..]);
        last = at.end;
        let rest = &sentence[at.end..];
        let mut after = rest.to_string();
        if let Some((open, close)) = rest.find('(').filter(|open| *open < 14).and_then(|open| rest[open..].find(')').map(|close| (open, open + close + 1))) {
            after = format!("{}{}", rest[..open].trim_end(), &rest[close..]);
        }
        let after: String = after.split([',', ';', ':']).next().unwrap_or_default().split(" and ").next().unwrap_or_default().split(" und ").next().unwrap_or_default().chars().take(60).collect();
        // (Its word stands right behind the measure, or somewhere before it.)
        let far_behind = behind.find(&after).map(|word| word.start());
        let place = THERE.captures(before).is_some_and(|c| !["after", "than", "behind"].iter().any(|not| c[1].contains(not)));
        // (Behind the bracket it stands in the sentence speaks of something else.)
        let another = !place && NAMED.captures(before).and_then(|c| c.get(1).or(c.get(2))).is_some_and(|name| !its(&name.as_str().to_lowercase())) && far_behind.is_none_or(|far| far > 25 || rest.starts_with(')'));
        let not_ground = asked.way == Way::High && ABOVE.captures(&after).is_some_and(|c| c.get(1).is_none_or(|over| over.as_str().eq_ignore_ascii_case("meeresboden") || over.as_str().eq_ignore_ascii_case("meeresgrund")) || c.get(2).is_some());
        let elsewhere = ELSE.captures(rest).is_some_and(|other| other.get(which + 1).is_none()) || never.is_match(before) || never.is_match(&after) || never_before.is_match(before);
        if elsewhere || another || not_ground || OF_IT.is_match(before) || (AT_HEIGHT.is_match(before) && THERE_IS.is_match(&after)) || BY.is_match(before) || WAS.is_match(before) || ITS_MAST.is_match(&after) || AWAY.is_match(&after) || THEN.is_match(&after) {
            continue;
        }
        let far = [
            TOTAL.is_match(before).then_some(0),
            far_behind.map(|far| far + 1),
            (AN.is_match(before) && nouns.is_match(&after)).then_some(1),
            ahead.find_iter(before).last().map(|word| before.len() - word.end() + 3),
            (asked.way == Way::High && RISES.is_match(before)).then_some(10),
            (asked.way == Way::Long && RUNS.captures(before).is_some_and(|c| !THROUGH.is_match(&c[1]))).then_some(20),
            (FIRST.is_match(before) && behind.is_match(&rest.chars().take(70).collect::<String>())).then_some(30),
        ];
        let Some(far) = far.into_iter().flatten().min() else { continue };
        let unit = match c[4].to_lowercase().as_str() {
            unit if unit.starts_with('k') => "kilometres",
            unit if unit.starts_with('c') || unit.starts_with('z') => "centimetres",
            "mm" => "millimetres",
            _ => "metres",
        };
        // (Only a word right beside it makes a height of kilometres.)
        if asked.way == Way::High && unit == "kilometres" && far > 25 {
            continue;
        }
        let Some(much) = figure(&c[2], sentence, unit) else { continue };
        let much = match c.get(3).and_then(|to| figure(to.as_str(), sentence, unit)) {
            Some(to) => format!("{much} to {to}"),
            None => much,
        };
        let about = match c.get(1).map(|about| about.as_str().to_lowercase()).as_deref() {
            None => "",
            Some("more than" | "over" | "at least" | "über" | "mehr als" | "mindestens") => "more than ",
            Some(_) => "about ",
        };
        let said = format!("{before} {after}");
        let kind = if asked.way != Way::Deep { Kind::Plain } else if MEAN.is_match(&said) { Kind::Mean } else if MOST.is_match(&said) { Kind::Most } else { Kind::Plain };
        // (Of two that stand beside their word the first is the thing's: "368 metres, the highest
        // in the country, with a bar at a height of 203 metres".)
        let far = match far { 0 => 0, 1..=25 => 1, far => far };
        found.push((far, format!("{about}{much} {unit}"), kind));
    }
    found.sort_by_key(|(far, ..)| *far);
    found
}

/// "How tall is the Eiffel Tower" from "The tower is 330 metres (1,083 ft) tall": the first sentence
/// of the article that tells it.
fn measure(question: &str, article: &str) -> Option<Told> {
    let asked = asked(question)?;
    let thing = asked.thing;
    if asked.way == Way::People {
        let many = split_sentences(article).iter().find_map(|sentence| inhabitants(sentence))?;
        return Some((thing.to_string(), format!("About {} people live in {}, Sir.", rounded(many), in_english(thing))));
    }
    let bare = without_article(thing);
    let called = match in_english(thing) {
        english if english != thing => english,
        // ("Der Mount Everest", "der K2".)
        _ if bare != thing && (["Mount ", "Mont ", "Monte ", "Lake ", "Loch ", "Ben "].iter().any(|of_its_own| bare.starts_with(of_its_own)) || bare.chars().any(|c| c.is_ascii_digit())) => bare.to_string(),
        _ if bare != thing => format!("The {bare}"),
        same => capital(&same),
    };
    let found: Vec<_> = split_sentences(article).iter().map(|sentence| own(&asked, sentence)).filter(|own| !own.is_empty()).collect();
    let of = |kind: Kind| found.iter().flatten().find(|(.., one)| *one == kind).map(|(_, much, _)| much);
    let (word, verb) = (asked.word, asked.verb);
    let line = match (of(Kind::Plain), of(Kind::Mean), of(Kind::Most)) {
        (_, Some(mean), Some(most)) => format!("{called} {verb} {mean} {word} on average, Sir, and {most} at the deepest point."),
        (_, None, Some(most)) => format!("{called} {verb} {most} {word} at the deepest point, Sir."),
        (Some(much), ..) => format!("{called} {verb} {much} {word}, Sir."),
        (None, Some(mean), None) => format!("{called} {verb} {mean} {word} on average, Sir."),
        (None, None, None) => return None,
    };
    Some((thing.to_string(), line))
}

/// "1.87 million", "105,000", "5,280".
fn rounded(number: f64) -> String {
    let short = |value: f64| format!("{value:.2}").trim_end_matches('0').trim_end_matches('.').to_string();
    match number {
        n if n >= 1e9 => format!("{} billion", short(n / 1e9)),
        n if n >= 1e6 => format!("{} million", short(n / 1e6)),
        n if n >= 1e4 => format!("{:.0},000", n / 1e3),
        n => format!("{:.0},{:03.0}", (n / 1e3).floor(), n % 1e3),
    }
}

/// How many live there, from "rund 1,87 Millionen Einwohnern". Not those of the region about it,
/// nor those of long ago, nor how many were killed there.
fn inhabitants(sentence: &str) -> Option<f64> {
    const WORDS: [&[&str]; 10] = [
        &["one", "eine", "einer"], &["two", "zwei"], &["three", "drei"], &["four", "vier"], &["five", "fünf"], &["six", "sechs"], &["seven", "sieben"], &["eight", "acht"], &["nine", "neun"], &["ten", "zehn"],
    ];
    static MANY: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(
            concat!(
                r"(?i)(?:\b(\d[\d.,'’]*\d|\d)(?: (million|millionen|billion|milliarden))?|\b({0}) (million|millionen|billion|milliarden?))(?: [\w-]+){{0,3}}? (?:inhabitants|people|residents|einwohnern?|einwohnerinnen|menschen)\b",
                r"|\bpopulation (?:of|is|was|stood at|reached|estimated at|over|around|about|exceeding)\b[^.;:\d]{{0,40}}?(?:(\d[\d.,]*\d|\d)(?: (million|billion))?|\b({0}) (million|billion)\b)"
            ),
            WORDS.concat().join("|")
        ))
    });
    static AROUND: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:metro|metropolitan|agglomerations?\w*|\w+region|urban|greater|larger|wider|conurbation|\w*ballungs\w*|großraum|verdichtungsraum|einzugsgebiet|umland|density|bevölkerungsdichte)\b"));
    /// Said right behind how many there are to a square kilometre.
    static DENSE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:\)|,)? ?(?:/|per |pro |je |to the |a square)"));
    static OTHERS: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"(?i)\b(?:kill\w*|died|dead|deaths?|murder\w*|displac\w*|fled|homeless|\w*visit\w*|touris\w*|\w*speak\w*|\w*sprech\w*|employ\w*|work\w*|students?|\w*migrants?|refugees?|jews|juden|soldiers?|getötet\w*|starben|tote[nr]?|",
            r"\w*besuch\w*|pilger\w*|pilgrims?|born|abroad|attend\w*|ascend\w*|climb\w*|facing|risk|hung(?:er|ry)|starv\w*|affected|infected|suffer\w*|declin\w*|of which|davon|less than|fewer than|weniger als|between|zwischen|will|would|project\w*|predict\w*|forecast\w*|wird|werden|voraussichtlich)\b"
        ))
    });
    /// "Other cities with more than 400,000 inhabitants are …".
    static CITIES: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:cities|towns|municipalities|countries|\w*städten?|gemeinden|ländern?)\b"));
    /// "Its capital is Musterstadt, with 1.8 million people".
    static ITS_CITY: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"(?i)\b(?:its|whose|the (?:country|state|region|island)['’]s|ihre|seine|deren|dessen) (?:[\w-]+,? ){0,6}(?:capital|city|hauptstadt|stadt|town)\b",
            r"|\b(?:\w*hauptstadt|stadt|capital|city) (?:(?:of|and|und) [\w -]{0,40})?(?:is|ist) (?-i:\p{Lu})",
            r"|\b(?:einzige|größte|only|largest|biggest) (?:\w*stadt|city|town)\b[^.]*\b(?:is|ist)\b"
        ))
    });
    static YEAR: LazyLock<Regex> = LazyLock::new(|| re(r"\b[12]\d{3}s?\b|\b1\dth century"));
    let clause = |rest: &str| rest.split([',', ';', '(']).next().unwrap_or_default().split(" and ").next().unwrap_or_default().split(" und ").next().unwrap_or_default().to_string();
    let c = MANY.captures_iter(sentence).find(|c| {
        let at = c.get(0).expect("the whole").range();
        let (before, rest) = (&sentence[..at.end], &sentence[at.end..]);
        let near = &sentence[sentence[..at.start].char_indices().rev().nth(40).map_or(0, |(from, _)| from)..at.end];
        let behind = clause(rest);
        // ("Wurde 1909 zur Großstadt und ist mit 302.000 Einwohnern …" is said of today.)
        static NOW: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:is|has|are|have|ist|hat|sind|haben)\b"));
        let ahead = &near[..near.len() - at.len()];
        // (Not "the 11th-most populous".)
        let ordinal = c.get(5).is_some_and(|number| c.get(6).is_none() && sentence[number.end()..].starts_with(char::is_alphabetic));
        let old = YEAR.find_iter(ahead).last().is_some_and(|year| year.as_str().starts_with('1') && !NOW.is_match(&ahead[year.end()..])) || YEAR.find(&behind).is_some_and(|year| year.as_str().starts_with('1'));
        !old && !ordinal && !CITIES.is_match(ahead) && !ITS_CITY.is_match(before) && !DENSE.is_match(rest) && !AROUND.is_match(before) && !AROUND.is_match(&behind) && !behind.contains("region") && !OTHERS.is_match(near) && !OTHERS.is_match(&behind)
    })?;
    let number = match c.get(1).or(c.get(5)) {
        Some(number) => value(number.as_str(), sentence)?.0,
        None => WORDS.iter().position(|words| c.get(3).or(c.get(7)).is_some_and(|said| words.contains(&said.as_str().to_lowercase().as_str())))? as f64 + 1.,
    };
    let number = number * match c.get(2).or(c.get(4)).or(c.get(6)).or(c.get(8)).map(|word| word.as_str().to_lowercase()).as_deref() {
        Some("million" | "millionen") => 1e6,
        Some(_) => 1e9,
        None => 1.,
    };
    // (Fewer make no town: something else was counted.)
    (number >= 1e3).then_some(number)
}

/// Who won what comes round every few years: "Who won the football World Cup in 2018" from
/// "France won the match 4–2, claiming their second World Cup", in the article on that year's. (The
/// language model made Americans of them.)
fn winner(question: &str, names: &[&str], article: &str) -> Option<String> {
    static ASKED: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:and |so )?(?:who|which (?:team|country|club|nation)) won (.*\b((?:19|20)\d\d)\b.*)$"));
    let c = ASKED.captures(question)?;
    // (The article on that year's: every name in the question stands in what it is called.)
    let its = |name: &&str| name.contains(&c[2]) && c[1].split(|c: char| !c.is_alphanumeric()).filter(|word| word.starts_with(char::is_uppercase)).all(|word| name.contains(&word.to_lowercase()));
    names.iter().any(its).then_some(())?;
    let name = split_sentences(article).iter().find_map(|sentence| won_it(sentence, &c[2]))?;
    // ("The Denver Broncos", but "Tottenham Hotspur".)
    let american = ["super bowl", "nba", "stanley cup", "world series"].iter().any(|cup| c[1].to_lowercase().contains(cup)) && !name.to_lowercase().starts_with("the ");
    Some(format!("{}{} won {}, Sir.", if american { "The " } else { "" }, capital(&name), &c[1]))
}

/// Whom a sentence calls the winner of that year.
fn won_it(sentence: &str, year: &str) -> Option<String> {
    static YEAR: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:1[89]|20)\d\d\b"));
    static WON: LazyLock<Regex> = LazyLock::new(|| {
        const NAME: &str = r"((?:the )?\p{Lu}[\p{L}.'’-]*(?: (?:(?:of|de|del|da|van|and) (?:the )?)?\p{Lu}[\p{L}.'’-]*){0,4})";
        const PRIZE: &str = r"(?i:match|final|title|trophy|tournament|championship|cup|contest|league|race|edition)";
        re(&format!(
            concat!(
                r"(?:^|, |: |; |\bwhile |\bchampions? )(?:(?:the )?(?:hosts?|host nation|home team|favourites) )?{0}(?: [\d(][^ ]*|, [^,;]{{3,60}},)? (?:won (?:the |their |its |his |her |a )?((?:[\w'’-]+ ){{0,3}}){1}\b",
                r"|(defeated|beat) )|\b(?:the )?winners? (?:was|were) {0}|\b{1} was won by {0}"
            ),
            NAME, PRIZE
        ))
    });
    /// Won on the way there, or beside it.
    static NOT_IT: LazyLock<Regex> = LazyLock::new(|| {
        re(r"(?i)\b(?:semi-?\s?finals?|quarter-?\s?finals?|group stage|play-?offs?|third place|round of|(?:first|second) leg|qualif\w*|golden|award|ball|boot|runners?-up|defending|previous\w*|jury vote|televote|sprint)\b")
    });
    if NOT_IT.is_match(sentence) {
        return None;
    }
    // (The team's championship is not the driver's. Who only beat somebody won something else, if no
    // final is spoken of.)
    let final_one = ["final", " win ", " title", "champion"].iter().any(|word| sentence.contains(word));
    // (Where it speaks of another year before that, it tells who won then.)
    let that_year = |won: &regex::Captures| YEAR.find_iter(&sentence[..won.get(0).map_or(0, |all| all.end())]).all(|said| said.as_str() == year);
    let won = WON.captures_iter(sentence).filter(that_year).find(|won| !won.get(2).is_some_and(|what| ["constructor", "manufacturer", "team"].iter().any(|not| what.as_str().to_lowercase().contains(not))) && (won.get(3).is_none() || final_one))?;
    let name = won.get(1).or(won.get(4)).or(won.get(5))?.as_str();
    // ("Red Bull Racing's Sebastian Vettel", "Max Verstappen of Red Bull Racing".)
    let name = name.rsplit_once("'s ").or(name.rsplit_once("’s ")).map_or(name, |(_, name)| name);
    let name = if sentence.contains("Drivers") { name.split(" of ").next().unwrap_or(name) } else { name };
    // ("In 2018" is no team.)
    let months = MONTHS.iter().any(|(month, _)| name.eq_ignore_ascii_case(month));
    (!months && !["It", "He", "She", "They", "This", "That", "In", "The", "Both"].contains(&name)).then(|| name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).unwrap()
    }

    /// `told`, for an article on any of the things these tests ask about.
    fn told(question: &str, article: &str, sentence: Option<&str>, today: NaiveDate) -> Option<String> {
        const NAMES: &[&str] = &[
            "max mustermann", "erika mustermann", "johann mustermann", "tom muster", "second pond war", "glass tower", "pond mountain", "pond trench", "pond", "pond bridge", "musterberg", "musterstadt", "musterland", "film",
        ];
        super::told(question, NAMES, sentence.unwrap_or(article), today)
    }

    #[test]
    fn only_what_was_asked_about_the_very_thing_is_read_out() {
        let today = day(2026, 12, 25);
        let king = "Max Mustermann (5 September 1638 – 1 September 1715) was King of Musterland from 1643 until his death.";
        for question in ["When did the reign of Max Mustermann start?", "How old was Max Mustermann when he wrote Figaro?", "How old is Max Mustermann's dog?", "When was Max Mustermann's daughter born?", "When did Max Mustermann's war end?"] {
            assert_eq!(told(question, king, None, today), None, "{question}");
        }
        assert_eq!(told("When was Max Mustermann born?", "Max Mustermann (r. 240–270) was a king.", None, today), None);
        assert_eq!(told("How long is the Pond in Musterland?", "", Some("The pond is 40 km long."), today), None);
        for (sentence, line) in [
            ("Zürich has a population of 443,037.", "About 443,000 people live in Musterstadt, Sir."),
            ("Musterstadt, am Zürichsee, hat 443.037 Einwohner und ist die größte Stadt des Landes.", "About 443,000 people live in Musterstadt, Sir."),
        ] {
            assert_eq!(told("How many people live in Musterstadt?", "", Some(sentence), today).as_deref(), Some(line), "{sentence}");
        }
        // How many there are to a square kilometre is not how many there are, and he speaks English.
        let country = "Mit rund 220 Einwohnern pro Quadratkilometer und insgesamt 9,1 Millionen Einwohnern ist sie dicht besiedelt.";
        assert_eq!(super::told("Wie viele Einwohner hat die Schweiz?", &["schweiz"], country, today).as_deref(), Some("About 9.1 million people live in Switzerland, Sir."));
        assert_eq!(super::told("Wie viele Einwohner hat die Schweiz?", &["schweiz"], "Es hat rund 220 Einwohner pro Quadratkilometer.", today), None);
        assert_eq!(super::told("Wie lang ist die Donau?", &["donau"], "Sie hat eine Gesamtlänge von 2857 Kilometern.", today).as_deref(), Some("The Danube is 2,857 kilometres long, Sir."));
    }

    #[test]
    fn who_won_is_read_out_of_the_article_on_that_year() {
        let won = |question: &str, sentence: &str| super::told(question, &["2018 pond cup", "2018 nba pond cup"], sentence, day(2026, 12, 25));
        for (question, sentence, line) in [
            ("Who won the Pond Cup in 2018?", "Musterland won the match 4–2, claiming their second Pond Cup after Seeland in 2014.", "Musterland won the Pond Cup in 2018, Sir."),
            ("Who won the 2018 Pond Cup?", "In the final, Musterland defeated Seeland 1–0 after extra time.", "Musterland won the 2018 Pond Cup, Sir."),
            ("Who won the 2018 NBA Pond Cup?", "In the final, Musterland Ducks defeated Seeland 1–0 after extra time.", "The Musterland Ducks won the 2018 NBA Pond Cup, Sir."),
            ("Who won the Pond Cup in 2018?", "Real Musterstadt won the match 2–0 for a record-extending 15th title.", "Real Musterstadt won the Pond Cup in 2018, Sir."),
            ("Who won the Pond Cup in 2018?", "The winner was Musterland with the song \"The Pond\".", "Musterland won the Pond Cup in 2018, Sir."),
            ("Who won the Pond Cup in 2018?", "Tom Muster won the World Drivers' Championship for the first time.", "Tom Muster won the Pond Cup in 2018, Sir."),
            ("Who won the Pond Cup in 2018?", "Pond Racing won its first Constructors' Championship in the south, while Pond Racing's Tom Muster won the Drivers' Championship at the end.", "Tom Muster won the Pond Cup in 2018, Sir."),
            ("Who won the Pond Cup in 2018?", "It was played to determine the winners of the 2017–18 season. The match was won by Inter Musterstadt, who beat Seeland 2–0.", "Inter Musterstadt won the Pond Cup in 2018, Sir."),
            ("Who won the Pond Cup in 2018?", "In the final, Musterland, the lake champions, beat Seeland 1–0 to win their first title.", "Musterland won the Pond Cup in 2018, Sir."),
        ] {
            assert_eq!(won(question, sentence).as_deref(), Some(line), "{sentence}");
        }
        for (question, sentence) in [
            ("Who won the Pond Cup in 2014?", "Musterland won the match 4–2, claiming their second Pond Cup."),
            ("Who won the Pond Cup in 2018?", "Tom Muster won the Golden Boot as he scored the most goals during the tournament."),
            ("Who won the Pond Cup in 2018?", "Musterland defeated Seeland 7–1 in the semi-final."),
            ("Who won the Pond Cup in 2018?", "Musterland had come far since Seeland won the final in 2014."),
            ("Who won the Pond Cup in 2018?", "Pond Racing won its first Constructors' Championship in the south."),
            ("Who won the Pond Cup in 2018?", "Musterland defeated Seeland 7–1 on the opening day."),
            ("Who won the Pond Cup in 2018?", "The former vice president Tom Muster defeated the incumbent."),
            ("How many goals won the Pond Cup in 2018?", "Musterland won the match 4–2."),
            ("Who won the Reed Cup in 2018?", "Musterland won the match 4–2."),
        ] {
            assert_eq!(won(question, sentence), None, "{sentence}");
        }
    }

    #[test]
    fn the_dates_of_a_life_are_told_as_they_stand_there() {
        let today = day(2026, 12, 25);
        let old = "Max Mustermann (15 April 1452 – 2 May 1519) was a painter of ponds.";
        let now = "Erika Mustermann (born December 26, 1989) is an American singer.";
        let german = "Johann Mustermann (* 28. August 1749 in Musterstadt; † 22. März 1832 in Musterdorf) war ein Dichter.";
        for (question, article, line) in [
            ("When was Max Mustermann born", old, "Max Mustermann was born on the 15th of April 1452, Sir."),
            ("When did Max Mustermann die?", old, "Max Mustermann died on the 2nd of May 1519, Sir."),
            ("How old was Max Mustermann when he died", old, "Max Mustermann died on the 2nd of May 1519, Sir, at the age of 67."),
            ("How old is Erika Mustermann", now, "Erika Mustermann is 36, Sir, born on the 26th of December 1989."),
            ("When is Erika Mustermann's birthday", now, "Erika Mustermann was born on the 26th of December 1989, Sir."),
            ("When did Erika Mustermann die", now, "Erika Mustermann is alive, Sir, as far as Wikipedia knows."),
            ("Wann wurde Johann Mustermann geboren", german, "Johann Mustermann was born on the 28th of August 1749, Sir."),
            ("Wann ist Johann Mustermann gestorben", german, "Johann Mustermann died on the 22nd of March 1832, Sir."),
            ("When did the Second Pond War end", "The Second Pond War (1 September 1939 – 2 September 1945) was a war.", "The Second Pond War ended on the 2nd of September 1945, Sir."),
            ("When was Tom Muster born", "Tom Muster (born 1984) is a player.", "Tom Muster was born in 1984, Sir."),
            ("How old is Tom Muster", "Tom Muster (born 1984) is a player.", "Tom Muster is about 42, Sir, born in 1984."),
        ] {
            assert_eq!(told(question, article, None, today).as_deref(), Some(line), "{question}");
        }
        for (question, article) in [
            ("When was Max Mustermann born", "Max Mustermann (c. 563 – c. 483 BCE) was a teacher."),
            ("When was Max Mustermann born", "Max Mustermann is a film about a man (1950 – 1980)."),
            ("When was Max Mustermann born", "Max Mustermann (1984) is a novel."),
            ("When was Max Mustermann born", "Max Mustermann (baptised 17 December 1770 – 26 March 1827) was a composer."),
            ("How old is the Glass Tower", "The Glass Tower (born 1984) is a tower."),
            ("When was the Glass Tower built", old),
        ] {
            assert_eq!(told(question, article, None, today), None, "{question}");
        }
    }

    #[test]
    fn where_somebody_was_born_stands_behind_the_name() {
        let today = day(2026, 12, 25);
        let article = "Johann Mustermann (* 27. Januar 1756 in Salzburg, Erzstift Salzburg; † 5. Dezember 1791 in Wien) war ein Komponist.";
        let far = "Max Mustermann (* 8. Januar 1935 in Tupelo, Mississippi; † 16. August 1977 auf Schloss Muster, Musterstadt) war ein Sänger.";
        for (question, article, line) in [
            ("Where was Johann Mustermann born?", article, "Johann Mustermann was born in Salzburg, Sir, on the 27th of January 1756."),
            ("Where did Johann Mustermann die", article, "Johann Mustermann died in Vienna, Sir, on the 5th of December 1791."),
            ("Wo ist Johann Mustermann gestorben?", article, "Johann Mustermann died in Vienna, Sir, on the 5th of December 1791."),
            ("In which city was Max Mustermann born?", far, "Max Mustermann was born in Tupelo, Mississippi, Sir, on the 8th of January 1935."),
            ("Where did Max Mustermann die?", far, "Max Mustermann died at Schloss Muster, Musterstadt, Sir, on the 16th of August 1977."),
            ("Where was Tom Muster born?", "Tom Muster (* 3. März 1847 in Edinburgh, Schottland; † 2. August 1922 in Baddeck, Kanada) war ein Erfinder.", "Tom Muster was born in Edinburgh, Scotland, Sir, on the 3rd of March 1847."),
        ] {
            assert!(asks_where(question));
            assert_eq!(told(question, article, None, today).as_deref(), Some(line), "{question}");
        }
        let nested = "Max Mustermann [ˈmaks] (* 15. April 1452, vermutlich in Vinci (Toskana); † 2. Mai 1519 auf Schloss Muster, Musterstadt; eigentlich Maximus [Sohn des (Mes)ser Moritz aus Vinci]) war ein Maler.";
        assert_eq!(told("Where was Max Mustermann born", nested, None, today).as_deref(), Some("Max Mustermann was born probably in Vinci, Sir, on the 15th of April 1452."));
        assert_eq!(told("Where did Max Mustermann die", nested, None, today).as_deref(), Some("Max Mustermann died at Schloss Muster, Musterstadt, Sir, on the 2nd of May 1519."));
        for (article, line) in [
            ("Max Mustermann (geboren am 6. Mai 1856 als Maximus Mustermann in Musterau, gestorben 1939) war ein Arzt.", "Max Mustermann was born in Musterau, Sir, on the 6th of May 1856."),
            ("Max Mustermann (* 17. Juli 1954 in Hamburg als Max Meier) ist ein Maler.", "Max Mustermann was born in Hamburg, Sir, on the 17th of July 1954."),
            ("Max Mustermann (* 22. Juni 1910 in Musterdorf im heutigen Berlin; † 1995 in Wien) war ein Maler.", "Max Mustermann was born in Musterdorf, now in Berlin, Sir, on the 22nd of June 1910."),
        ] {
            assert_eq!(told("Where was Max Mustermann born", article, None, today).as_deref(), Some(line));
        }
        assert!(!asks_where("Where did Max live?") && !asks_where("Where is Rome?"));
        assert_eq!(told("Where was Max Mustermann born", "Max Mustermann (15 April 1452 – 2 May 1519) was a painter in Rome.", None, today), None);
    }

    #[test]
    fn a_measure_is_the_number_beside_its_own_word() {
        let today = day(2026, 12, 25);
        for (question, sentence, line) in [
            ("How tall is the Glass Tower", "The tower is 330 metres (1,083 ft) tall, about the same height as an 81-storey building.", "The Glass Tower is 330 metres tall, Sir."),
            ("How high is Pond Mountain", "Its height was most recently measured in 2020 as 8,848.86 m (29,031 ft).", "Pond Mountain is 8,848.86 metres high, Sir."),
            ("How deep is the Pond Trench", "The maximum known depth is 10,984 ± 25 metres (36,037 ± 82 ft).", "The Pond Trench is 10,984 metres deep at the deepest point, Sir."),
            ("How deep is the Pond", "It has an average depth of 1,500 m (4,900 ft) and the deepest recorded point is 5,109 ± 1 m (16,762 ± 3 ft) in the south.", "The Pond is 1,500 metres deep on average, Sir, and 5,109 metres at the deepest point."),
            ("Wie tief ist der Pond", "Er hat eine relativ geringe mittlere Tiefe von etwa 55 Metern.", "The Pond is about 55 metres deep on average, Sir."),
            // Not a part's, nor an old one, nor another thing's.
            ("How high is Pond Mountain", "Climbers fly into Musterdorf, then trek to the base camp, making the climb to the summit about 6,000 m (20,000 ft) in elevation gain. Its height was measured in 2020 as 8,848.86 m (29,031 ft).", "Pond Mountain is 8,848.86 metres high, Sir."),
            ("How high is Pond Mountain", "Its best known feature is its nearly 1,800-metre-high (5,900 ft) north face of rock. Pond Mountain is a 3,967-metre (13,015 ft) mountain in the south.", "Pond Mountain is 3,967 metres high, Sir."),
            ("How tall is the Glass Tower", "Initially standing at 146.6 metres (481 feet), it was the tallest for ages. Over time its casing was lost, which lowered the tower's height to the current 138.5 metres (454.4 ft).", "The Glass Tower is 138.5 metres tall, Sir."),
            ("Wie hoch ist der Musterberg", "Der zum Errichtungszeitpunkt noch 312 Meter hohe Turm war der höchste. Er ist ein 1330 Meter hoher Turm in Musterstadt.", "The Musterberg is 1,330 metres high, Sir."),
            ("How tall is the Glass Tower", "It has a roof height of 1,250 feet (380 m) and stands a total of 1,454 feet (443.2 m) tall including its antenna.", "The Glass Tower is 443.2 metres tall, Sir."),
            ("How long is the Pond", "Today, 2,415 km (1,501 mi) of its total length are navigable. Originating in the south, it flows southeast for 2,850 km (1,770 mi), passing through ten towns.", "The Pond is 2,850 kilometres long, Sir."),
            ("How long is the Pond Bridge", "It has the longest underwater section of any, at 37.9 km (23.5 miles), reaching a depth of 75 m. It is a 50.46-kilometre (31.35 mi) railway bridge.", "The Pond Bridge is 50.46 kilometres long, Sir."),
            ("How high is Pond Mountain", "It is the highest free-standing mountain above sea level, at 5,895 m (19,341 ft) above sea level and 4,900 m (16,100 ft) above its plateau.", "Pond Mountain is 5,895 metres high, Sir."),
            ("How high is Pond Mountain", "Pond Mountain, also known as Mount Muster, at 8,611 metres (28,251 ft) above sea level, is the second-highest mountain on Earth, after Mount Far at 8,849 metres (29,032 ft).", "Pond Mountain is 8,611 metres high, Sir."),
            ("How high is Pond Mountain", "It lies about 80 km (50 mi) southwest from Musterstadt. The highest peak rises to 2,917.727 metres (9,572.60 ft).", "Pond Mountain is 2,918 metres high, Sir."),
            ("How tall is the Glass Tower", "At 157 m (515 ft), it is the tallest of its kind. At 143 m (469 ft) it gives a view of the town.", "The Glass Tower is 157 metres tall, Sir."),
            ("Wie hoch ist der Musterberg", "Er ist mit 368 Metern das höchste Bauwerk des Landes, mit einer Bar auf 203 Metern Höhe.", "The Musterberg is 368 metres high, Sir."),
            ("Wie lang ist der Pond", "Der Pond ist ein Nebenfluss von 362 km Länge – mit dem längeren Oberlauf von 380 km –, der im Süden entspringt.", "The Pond is 362 kilometres long, Sir."),
            ("How long is the Pond", "It flows into the sea at Musterdorf, 110 kilometres (68 miles) northwest of Musterstadt. Its total length is 1,094 km (680 mi).", "The Pond is 1,094 kilometres long, Sir."),
            ("How long is the Pond", "It is a race with a distance of 42.195 kilometres.", "The Pond is 42.195 kilometres long, Sir."),
            ("Wie viele Einwohner hat Musterstadt", "Seit 1875 Großstadt, zählte sie 2025 mit 558.051 Einwohnern zu den 14 einwohnerreichsten Städten.", "About 558,000 people live in Musterstadt, Sir."),
            ("How tall is the Glass Tower", "These victories inspired the sculpture of a goddess, 8.3 metres (27 ft) high, giving the tower its current height of 67 m.", "The Glass Tower is 67 metres tall, Sir."),
            ("How tall is the Glass Tower", "It is a 123-story, 555 metres (1,821 ft) supertall skyscraper in the south.", "The Glass Tower is 555 metres tall, Sir."),
            ("How high is Pond Mountain", "Before glaciation, it was 7,000 m (23,000 ft) high. Some other peaks over 4,000 m (13,000 ft) are in the south. Its main summit culminates at 4,634 m (15,203 ft).", "Pond Mountain is 4,634 metres high, Sir."),
            ("How long is the Pond", "The 325-kilometre-long (202 mi) Pond is a right tributary. However, the direct distance from its source to its mouth is only 94 kilometres (58 mi).", "The Pond is 325 kilometres long, Sir."),
            ("Wie lang ist der Pond", "Seit 1990 sind die unteren 124 km des Ponds eine Bundeswasserstraße. Er wurde mit einer Länge von 164 km eröffnet und ist heute insgesamt 193,3 km lang.", "The Pond is 193.3 kilometres long, Sir."),
            ("How deep is the Pond", "It partly fills a 2,148-foot-deep (655 m) caldera. Its depth is 1,645 ft (501 m), making it the second deepest in the land after Mustersee in Seeland (1,949 ft or 594 m).", "The Pond is 501 metres deep, Sir."),
            ("Wie viele Einwohner hat Musterstadt", "Die Stadt wurde 1909 zur Großstadt und ist mit knapp 302.000 Einwohnern die drittgrößte.", "About 302,000 people live in Musterstadt, Sir."),
            ("Wie viele Einwohner hat Musterland", "Weitere Städte mit über 400.000 Einwohnern sind Musterdorf und Musterau. Die Hauptstadt ist Musterstadt mit 1,5 Millionen Einwohnern. Das Land ist mit 36,3 Millionen Einwohnern das fünfte.", "About 36.3 million people live in Musterland, Sir."),
            ("How high is Pond Mountain", "Pond Mountain (, POND-mown-tin; Irish: Corrán) is the highest mountain in Seeland at 1,038.6 metres (3,407 feet 6 inches). Walks are the 26-kilometre (16 mi) Pond Walk.", "Pond Mountain is 1,038.6 metres high, Sir."),
            ("How high is Pond Mountain", "Before 1992 its elevation was unknown and measurements ranged from 5,959 to 6,050 metres. An expedition fixed the current height of 5,959 metres (19,551 ft).", "Pond Mountain is 5,959 metres high, Sir."),
            ("How high is Pond Mountain", "At an altitude of 1,750 m is the Reichenhaller Haus. Its top rises about 1,000 m above the surrounding city. Its highest point is 1,085 m (3,560 ft) above sea level.", "Pond Mountain is 1,085 metres high, Sir."),
            ("Wie hoch ist der Musterberg", "Der mit 7500 m Höhe über dem Meeresboden dritthöchste Vulkan ist mit 3715 m Höhe über dem Meer der höchste Berg.", "The Musterberg is 3,715 metres high, Sir."),
            ("How long is the Pond", "During this distance it descends 1,565 m (5,135 ft). The Pond is 295 kilometres (183 mi) long.", "The Pond is 295 kilometres long, Sir."),
            ("Wie lang ist der Pond", "Der Pond (deutsch im obersten Teilstück der Rotten) ist ein Fluss von etwa 807 km Länge, davon 264 km in der Schweiz.", "The Pond is about 807 kilometres long, Sir."),
            ("Wie lang ist der Pond", "Mit rund 775 Kilometern Länge ist er neben der Loire (1004 Kilometer) und den Verläufen von Doubs und Saône (insgesamt 1025 Kilometer) einer der längsten.", "The Pond is about 775 kilometres long, Sir."),
            ("How many people live in Musterstadt", "As of 2026, it has a population of about two million, making it the 11th-most populous city.", "About 2 million people live in Musterstadt, Sir."),
            ("How many people live in Musterland", "It has a population of more than five million and an area of 10,452 square kilometres.", "About 5 million people live in Musterland, Sir."),
            ("How many people live in Musterland", "It has an estimated population over 19 million, of which 2.7 million live in the capital.", "About 19 million people live in Musterland, Sir."),
            ("How many people live in Musterland", "During the summer, about 5,000 people reside there.", "About 5,000 people live in Musterland, Sir."),
            ("How many people live in Musterstadt", "Its 18 regions span a combined area of 632,702 km2, with a total population estimated at over 69.1 million in 2026.", "About 69.1 million people live in Musterstadt, Sir."),
            ("How many people live in Musterstadt", "It has over one million inhabitants in the city proper and over 3.1 million people in the Musterstadt urban region.", "About 1 million people live in Musterstadt, Sir."),
            ("Wie viele Einwohner hat Musterstadt", "Die Stadt ist mit 440'935 Einwohnern (Stand 1. Januar 2026) die grösste und weist eine Bevölkerungsdichte von 5015 Einwohnern pro Quadratkilometer auf.", "About 441,000 people live in Musterstadt, Sir."),
            ("How long is the Pond", "It is about 6,650 km (4,130 mi) long and 3 km wide.", "The Pond is about 6,650 kilometres long, Sir."),
            ("How long is the Pond Bridge", "The bridge is 227 m high and 2.7 km long.", "The Pond Bridge is 2.7 kilometres long, Sir."),
            ("How long is the Pond", "Draining an area of 185,000 km2, it is the second-longest pond in Central and Western Musterland (after the Mustersee), at about 1,230 km (760 mi) with an average discharge of 2,900 m3/s.", "The Pond is about 1,230 kilometres long, Sir."),
            ("How high is the Pond Bridge", "The bridge is 227 m high and 2.7 km long.", "The Pond Bridge is 227 metres high, Sir."),
            ("Wie hoch ist der Musterberg", "Der Musterberg ist mit 2.962,06 m ü. NHN der höchste Gipfel des Landes.", "The Musterberg is 2,962.06 metres high, Sir."),
            ("How many people live in Musterstadt", "Musterstadt hat rund 1,87 Millionen Einwohner und ist die größte Stadt des Landes.", "About 1.87 million people live in Musterstadt, Sir."),
            ("Wie viele Einwohner hat Musterstadt", "As of June 2024, its estimated population was 473,855.", "About 474,000 people live in Musterstadt, Sir."),
            ("What's the population of Musterland", "With 83.5 million inhabitants it is the largest country there.", "About 83.5 million people live in Musterland, Sir."),
        ] {
            assert_eq!(told(question, "", Some(sentence), today).as_deref(), Some(line), "{question}");
        }
        for (question, sentence) in [
            ("How tall is the Glass Tower", "The tower was opened in 1889 and has 400 steps."),
            ("How long is the film", "The film is 194 minutes long."),
            ("How big is the Pond", "The pond covers 12 km of shore."),
            ("How many people live in Musterstadt", "The metropolitan region has about 6 million inhabitants."),
            ("How many people live in Musterstadt", "In 1950, the city had 500,000 inhabitants."),
            ("How many people live in Musterstadt", "An estimated 20,000 people were killed in the flood."),
            ("How high is Pond Mountain", "The eruption ejected a cloud of stones and ash to a height of 33 km (21 mi)."),
            ("How high is Pond Mountain", "After Mount Muster (8,849 m), it is the second-highest mountain."),
            ("How deep is the Pond", "The Pond is the deepest one, located about 200 kilometers (124 mi) east of Musterstadt."),
            ("How many people live in Musterstadt", "The larger urban zone, with 2.7 million people, is the second largest."),
            ("How many people live in Musterstadt", "Its population is estimated to be between 17 and 21 million residents."),
            ("How many people live in Musterland", "Based on projections, its population will exceed 3.8 billion people by 2100."),
            ("How many people live in Musterstadt", "It is the largest town, with an urban population of 1.4 million."),
            ("How tall is the Glass Tower", "It has a helipad near the roof, at a height of 210 m (689 ft) above ground."),
            ("How deep is the Pond", "The first core of ice was obtained at a depth of 3,406 m (11,175 ft)."),
            ("How high is the Pond north face", "Pond Mountain is 3,967 metres high."),
            ("How many people live in the Glass Tower", "In 2022 some 6.91 million people live beside it."),

            ("How many people live in Musterstadt", "The population of Musterstadt declined from 70,000 in the late 18th century, through 19,000 in 1870, to 11,649 in 1878."),
            ("How many people live in Musterstadt", "It is the largest one, having reached one million inhabitants in the 1940s."),
            ("How many people live in Musterstadt", "Metro Musterstadt has a population of 432,000 as of June 2026."),
            ("How many people live in Musterland", "The United Nations warned that six million people or one third were facing food crises."),
            ("Wie viele Einwohner hat Musterland", "Die einzige Großstadt unter den 84 Städten des Landes ist die Regiopole Musterau mit über 200.000 Einwohnern."),
            ("How deep is the Pond", "It is predicted that the depth of the sea will decrease by 9–18 m (30–60 ft)."),
            ("How long is the Pond Bridge", "The bridge is 2,7 km long."),
        ] {
            assert_eq!(told(question, "", Some(sentence), today), None, "{question}");
        }
    }
}
