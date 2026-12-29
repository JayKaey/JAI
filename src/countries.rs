//! Capitals and currencies ("what's the capital of Canada?", "welche Währung hat Japan?"): told at
//! once from a table of his own (`assets/countries.txt`, checked against Wikidata on 2026-12-25),
//! without the internet and without the model.

use crate::pattern::{re, Regex};
use std::sync::LazyLock;

struct Land {
    /// As he names it: "the Netherlands".
    told: &'static str,
    /// As it may be asked for, English and German ([`plain`]).
    names: Vec<String>,
    capital: &'static str,
    /// Empty: a state or a province.
    currency: &'static str,
    /// Where "The capital of X is Y" is not the whole truth.
    line: Option<&'static str>,
}

static LANDS: LazyLock<Vec<Land>> = LazyLock::new(|| {
    let land = |row: &'static str| {
        let cells: Vec<&str> = row.split('|').collect();
        let &[english, german, capital, ref more @ ..] = cells.as_slice() else { return None };
        let names = english.split(", ").chain(german.split(", ")).map(plain).collect();
        Some(Land { told: english.split(", ").next()?, names, capital, currency: more.first().unwrap_or(&""), line: more.get(1).copied() })
    };
    include_str!("../assets/countries.txt").lines().filter_map(land).collect()
});

/// A name without case, accents, marks and article.
fn plain(name: &str) -> String {
    let letters: String = name
        .to_lowercase()
        .chars()
        .filter_map(|c| match c {
            'à'..='å' | 'ā' => Some('a'),
            'ç' => Some('c'),
            'è'..='ë' => Some('e'),
            'ì'..='ï' => Some('i'),
            'ñ' => Some('n'),
            'ò'..='ö' => Some('o'),
            'ș' => Some('s'),
            'ù'..='ü' => Some('u'),
            '\'' | '’' | 'ʻ' | '.' => None,
            c if c.is_alphanumeric() => Some(c),
            _ => Some(' '),
        })
        .collect();
    let words: Vec<&str> = letters.split_whitespace().collect();
    let article = words.len() > 1 && matches!(words[0], "the" | "der" | "die" | "das" | "den" | "dem" | "des");
    words[usize::from(article)..].join(" ")
}

const CONTINENTS: &[(&str, &str)] = &[
    ("euro", "Albania,Andorra,Austria,Belarus,Belgium,Bosnia and Herzegovina,Bulgaria,Croatia,Cyprus,the Czech Republic,Denmark,Estonia,Finland,France,Germany,Greece,Hungary,Iceland,Ireland,Italy,Kosovo,Latvia,Liechtenstein,Lithuania,Luxembourg,Malta,Moldova,Monaco,Montenegro,the Netherlands,North Macedonia,Norway,Poland,Portugal,Romania,Russia,San Marino,Serbia,Slovakia,Slovenia,Spain,Sweden,Switzerland,Ukraine,the United Kingdom,Vatican City"),
    ("asi", "Afghanistan,Armenia,Azerbaijan,Bahrain,Bangladesh,Bhutan,Brunei,Cambodia,China,East Timor,Georgia,India,Indonesia,Iran,Iraq,Japan,Jordan,Kazakhstan,Kuwait,Kyrgyzstan,Laos,Lebanon,Malaysia,the Maldives,Mongolia,Myanmar,Nepal,North Korea,Oman,Pakistan,the Philippines,Qatar,Saudi Arabia,Singapore,South Korea,Sri Lanka,Syria,Taiwan,Tajikistan,Thailand,Turkey,Turkmenistan,the United Arab Emirates,Uzbekistan,Vietnam,Yemen"),
    ("afri", "Algeria,Angola,Benin,Botswana,Burkina Faso,Burundi,Cameroon,Cape Verde,the Central African Republic,Chad,the Comoros,the Republic of the Congo,the Democratic Republic of the Congo,Djibouti,Egypt,Equatorial Guinea,Eritrea,Eswatini,Ethiopia,Gabon,the Gambia,Ghana,Guinea,Guinea-Bissau,the Ivory Coast,Kenya,Lesotho,Liberia,Libya,Madagascar,Malawi,Mali,Mauritania,Mauritius,Morocco,Mozambique,Namibia,Niger,Nigeria,Rwanda,São Tomé and Príncipe,Senegal,the Seychelles,Sierra Leone,Somalia,South Africa,South Sudan,Sudan,Tanzania,Togo,Tunisia,Uganda,Zambia,Zimbabwe"),
    ("nor", "Antigua and Barbuda,the Bahamas,Barbados,Belize,Canada,Costa Rica,Cuba,Dominica,the Dominican Republic,El Salvador,Grenada,Guatemala,Haiti,Honduras,Jamaica,Mexico,Nicaragua,Panama,Saint Kitts and Nevis,Saint Lucia,Saint Vincent and the Grenadines,Trinidad and Tobago,the United States"),
    ("s", "Argentina,Bolivia,Brazil,Chile,Colombia,Ecuador,Guyana,Paraguay,Peru,Suriname,Uruguay,Venezuela"),
    ("o", "Australia,Fiji,Kiribati,the Marshall Islands,Micronesia,Nauru,New Zealand,Palau,Papua New Guinea,Samoa,the Solomon Islands,Tonga,Tuvalu,Vanuatu"),
];

/// For the quiz (`drill`): where the countries of a continent stand ("europe", "south american";
/// both Americas by "america", every continent's by anything else), one's name and its capital, and
/// whether a city is it.
pub fn on(continent: &str) -> Vec<usize> {
    let meant = |begins: &str| continent.starts_with(begins) || continent.starts_with("ameri") && ["nor", "s"].contains(&begins);
    let any = CONTINENTS.iter().any(|(begins, _)| meant(begins));
    let its: Vec<&str> = CONTINENTS.iter().filter(|(begins, _)| !any || meant(begins)).flat_map(|(_, lands)| lands.split(',')).collect();
    LANDS.iter().filter(|land| !land.currency.is_empty()).enumerate().filter(|(_, land)| its.contains(&land.told)).map(|(n, _)| n).collect()
}

pub fn nth(n: usize) -> (&'static str, &'static str) {
    LANDS.iter().filter(|land| !land.currency.is_empty()).nth(n).map_or(("", ""), |land| (land.told, land.capital))
}

pub fn is_capital_of(city: &str, n: usize) -> bool {
    LANDS.iter().filter(|land| !land.currency.is_empty()).nth(n).is_some_and(|land| is_capital(city, land))
}

fn land(name: &str) -> Option<&'static Land> {
    let name = plain(name);
    let named = |name: &str| LANDS.iter().find(|land| land.names.iter().any(|known| known == name));
    // ("The US state of Texas", "Frankreichs", "Canada's".)
    named(&name).or_else(|| named(name.strip_suffix('s')?)).or_else(|| {
        let inner = ["us state of ", "american state of ", "state of ", "country of ", "bundesstaates ", "bundesstaat ", "bundeslandes ", "bundesland "].iter().find_map(|kind| name.strip_prefix(kind))?;
        named(inner)
    })
}

fn is_capital(city: &str, land: &Land) -> bool {
    // ("Washington" for Washington, D.C.)
    let (city, capital) = (plain(city), plain(land.capital));
    city == capital || capital.strip_prefix(&city).is_some_and(|rest| rest == " d c" || rest == " dc")
}

/// Whether `city` is the capital of some country or state.
pub fn has_capital(city: &str) -> bool {
    LANDS.iter().any(|land| is_capital(city, land))
}

/// Whether `name` is a country or one of its states.
pub fn is_land(name: &str) -> bool {
    land(name).is_some()
}

fn capital(land: &Land) -> String {
    land.line.map_or_else(|| format!("The capital of {} is {}, Sir.", land.told, land.capital), String::from)
}

/// A question for a capital or a currency answered in one sentence.
pub fn answer(text: &str) -> Option<String> {
    static CAPITAL: LazyLock<[Regex; 3]> = LazyLock::new(|| {
        const THE: &str = r"(?:the |die )?(?:capital(?: city)?|(?:landes)?hauptstadt)";
        [
            re(&format!(r"^(?:(?:what|which(?: city)?|was|welche(?: stadt)?|what city)(?:'s| is|s| ist)? |wie (?:hei(?:ß|ss)t|lautet) |do you know |kennst du |name |nenne? (?:mir )?)?(?:the name of )?{THE} (?:of |von |vom |in )?(.+?)(?: called)?$")),
            re(r"^(?:what|which)(?:'s| is|s) (.+?)(?:'s|s'|s)? capital(?: city)?$"),
            re(&format!(r"^(?:is|ist) (?P<city>.+?) (?:really |wirklich |not |nicht )?{THE} (?:of |von |vom )?(?P<land>.+)$")),
        ]
    });
    static WHOSE: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:(?:what|which)(?: country| state)? is (.+?) the capital(?: city)? of|(?:what|which) (?:country|state)(?:'s capital is| has the capital) (.+)|whose capital is (.+)|(.+?) is the capital(?: city)? of (?:what|which)(?: country| state)?|(?:wovon|von welchem land) ist (.+?) (?:die )?hauptstadt)$")
    });
    static MONEY: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:(?:(?:what|which)(?:'s| is|s) )?(?:the )?(?:official |national |local )?currency (?:of|in|for|used in) (.+)|(?:what|which)(?: kind of)? (?:currency|money) (?:do (?:they|people|you|i) (?:use|have|need|pay with)|is (?:used|there)) in (.+)",
            r"|(?:what|which)(?: kind of)? (?:currency|money) (?:does|do|has) (.+?)(?: (?:use|have|got|pay with))?|what(?:'?s| is) (.+?)'?s currency|(?:what|how) do (?:they|you|people) pay (?:with )?in (.+)",
            r"|welche währung (?:hat|haben|nutzt|benutzt|verwendet|gilt in|gibt es in|braucht man in) (.+)|(?:(?:was|wie) (?:ist|heißt) )?die währung (?:von|in|der|des|vom) (.+)|währung (?:von|in|der) (.+)|(?:womit|mit was) (?:be)?zahlt man in (.+))$"
        ))
    });
    let said = text.trim().trim_end_matches(['?', '.', '!', ' ']).to_lowercase().replace('’', "'");
    let of = |c: &regex::Captures| crate::intents::capture(c).map(String::from);
    if let Some(c) = CAPITAL[2].captures(&said) {
        let land = land(&c["land"])?;
        // ("Is Kiev the capital of Ukraine?": an older or a German name is no "no".)
        return Some(if land.line.is_none() && is_capital(&c["city"], land) { format!("Yes, Sir, {} is the capital of {}.", land.capital, land.told) } else { capital(land) });
    }
    if let Some(city) = WHOSE.captures(&said).and_then(|c| of(&c)) {
        let land = LANDS.iter().find(|land| is_capital(&city, land))?;
        return Some(format!("{} is the capital of {}, Sir.", land.capital, land.told));
    }
    if let Some(land) = CAPITAL[..2].iter().find_map(|asked| land(&of(&asked.captures(&said)?)?)) {
        return Some(capital(land));
    }
    let land = land(&of(&MONEY.captures(&said)?)?).filter(|land| !land.currency.is_empty())?;
    let mut told = land.told.to_string();
    told[..1].make_ascii_uppercase();
    Some(format!("{told} uses the {}, Sir.", land.currency))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_country_has_its_capital_and_no_name_means_two() {
        let mut seen = std::collections::HashMap::new();
        for land in LANDS.iter() {
            assert!(!land.capital.is_empty() && land.line.is_none_or(|line| line.contains("Sir") && line.ends_with('.')), "{}", land.told);
            assert_eq!(answer(&format!("What is the capital of {}?", land.told)), Some(capital(land)), "{}", land.told);
            for name in &land.names {
                assert!(seen.insert(name.clone(), land.told).is_none_or(|other| other == land.told), "{name}");
            }
        }
        // (All the rows were read.)
        assert_eq!(LANDS.len(), include_str!("../assets/countries.txt").lines().count());
        // Every name there is in the table (England, Greenland and their like are no countries of their own).
        for (begins, lands) in CONTINENTS {
            assert_eq!(on(begins).len(), lands.split(',').count(), "{begins}");
        }
        assert_eq!(on("").len(), LANDS.iter().filter(|land| !land.currency.is_empty()).count() - 7);
        assert_eq!(on("america").len(), on("north america").len() + on("südamerika").len());
        assert!(LANDS.iter().filter(|land| !land.currency.is_empty()).count() > 190);
    }

    #[test]
    fn a_capital_or_a_currency_is_told_however_it_is_asked() {
        for (asked, told) in [
            ("What's the capital of Canada?", "The capital of Canada is Ottawa, Sir."), ("Hauptstadt von Kanada", "The capital of Canada is Ottawa, Sir."), ("Was ist die Hauptstadt der Schweiz?", "The capital of Switzerland is Bern, Sir."),
            ("Wie heißt die Hauptstadt Frankreichs?", "The capital of France is Paris, Sir."), ("What is Japan's capital?", "The capital of Japan is Tokyo, Sir."), ("which city is the capital of the USA", "The capital of the United States is Washington, D.C., Sir."),
            ("Is Istanbul the capital of Turkey?", "The capital of Turkey is Ankara, Sir."), ("Is Paris the capital of France?", "Yes, Sir, Paris is the capital of France."), ("Is Washington the capital of America?", "Yes, Sir, Washington, D.C. is the capital of the United States."),
            ("What country is Nairobi the capital of?", "Nairobi is the capital of Kenya, Sir."), ("Bogota is the capital of which country?", "Bogotá is the capital of Colombia, Sir."), ("What's the capital of the state of Texas?", "The capital of Texas is Austin, Sir."),
            ("Hauptstadt von Bayern", "The capital of Bavaria is Munich, Sir."), ("What currency does Japan use?", "Japan uses the yen, Sir."), ("What's the currency of the Netherlands?", "The Netherlands uses the euro, Sir."),
            ("Welche Währung hat Polen?", "Poland uses the złoty, Sir."), ("What currency do they use in Sweden?", "Sweden uses the Swedish krona, Sir."), ("Womit zahlt man in Dänemark?", "Denmark uses the Danish krone, Sir."),
        ] {
            assert_eq!(answer(asked).as_deref(), Some(told), "{asked}");
        }
        assert!(answer("What is the capital of South Africa?").unwrap().contains("three") && answer("What is the capital of Georgia?").unwrap().contains("Atlanta"));
        for other in ["What is the capital of Atlantis?", "How much capital do I need?", "Is Berlin nice?", "What's the capital letter for?", "Show me the capital of France", "What currency is Bitcoin?", "How do they pay in Texas?"] {
            assert_eq!(answer(other), None, "{other}");
        }
    }
}
