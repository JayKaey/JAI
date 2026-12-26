//! What he works out from ordinary words, beside the calculator (`calc`): a part or a multiple
//! ("half of 250", "double 36"), "add 19 percent to 250", the average of a few numbers, a
//! percentage, a prime, a height in feet and inches; and the calendar's own days: feasts, seasons,
//! the change of the clocks, how long a month is. A small language model guesses at all of these.

use crate::calc::{answer_math, as_digits, fix_commas, format_number, in_german, spoken_date, MONTHS};
use crate::pattern::{re, Regex};
use chrono::{Datelike, Duration, Local, NaiveDate, TimeZone, Weekday};
use std::sync::LazyLock;

/// A question of these answered in one sentence; None: it is none of them.
pub fn answer(text: &str, today: NaiveDate) -> Option<String> {
    let lower = text.trim().trim_end_matches(['?', '.', '!', ' ']).to_lowercase().replace('’', "'");
    when(&lower, today).or_else(|| until_the_clock(&lower)).or_else(|| sum(&as_digits(&fix_commas(&lower, in_german(&lower))), today))
}

// ----------------------------------------------------------------------------- sums ----

/// Two places where a figure is money, else as many as it has.
fn amount(value: f64, of: &str) -> String {
    let money = ["euro", "€", "dollar", "$", "pound", "£", "franc", "franken", "cent"].iter().any(|unit| of.contains(unit));
    let figure = if money && value.fract().abs() > 1e-9 { format!("{value:.2}") } else { format_number((value * 1000.).round() / 1000.) };
    format!("{figure}{of}")
}

/// "How long until midnight?", "how many hours till 6 pm?", "wie lange noch bis 18 Uhr?"
fn until_the_clock(said: &str) -> Option<String> {
    static ASKED: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:(?:how (?:long|much time)|how many (?:hours|minutes))(?: (?:is it|is there|are there|do i have|is left|are left|left))?(?: left)?|wie (?:lange|viel zeit|viele (?:stunden|minuten))(?: (?:ist es|sind es|noch|habe ich))*) (?P<until>(?:until|till|to|bis) (?:midnight|noon|midday|mitternacht|mittag|\d{1,2}(?::\d{2})? ?(?:am|pm|a\.m\.?|p\.m\.?|o'?clock|uhr)|\d{1,2}:\d{2}))$")
    });
    let hours = crate::listening_lock::times_in_figures(said, &["until", "till", "bis"]).unwrap_or_else(|| said.to_string());
    let until = ASKED.captures(&hours)?["until"].replacen("to ", "until ", 1);
    let now = Local::now();
    let secs = (crate::later::until(&until, now)? - now).num_seconds();
    Some(format!("{}, Sir.", crate::pim::capitalise(&crate::reminders::spoken_duration((secs + 30) / 60 * 60))))
}

fn sum(said: &str, today: NaiveDate) -> Option<String> {
    const N: &str = r"(-?\d+(?:\.\d+)?)";
    // (What the number counts: "250 euros", "60 minutes".)
    const OF: &str = r"( ?[€$£]| [a-zäöüß]+)?";
    static LEAD: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:what(?:'s| is| are|s)|how much (?:is|are)|calculate|compute|work out|was (?:ist|sind|macht|ergibt)|wie ?viel (?:ist|sind|macht)|berechne) )?(?:the |der |die |das )?"));
    static WAYS: LazyLock<[Regex; 14]> = LazyLock::new(|| {
        [
            format!(r"^(?:(?:an?|eine?) |(\d+) )?(half|hälfte|halbe|third|drittel|quarter|viertel|fifth|fünftel|sixth|sechstel|eighth|achtel|tenth|zehntel)s? (?:(?:of|von|der|des) )?{N}{OF}$"),
            format!(r"^(double|twice|triple|doppelte|dreifache)(?: of| von)? {N}{OF}$"),
            format!(r"^(?:add|addiere) {N}( ?%| percent| prozent)? (?:to|zu|and|und) {N}$"),
            format!(r"^(?:subtract|take|subtrahiere|zieh) {N}( ?%| percent| prozent)? (?:away )?(?:from|von) {N}(?: ab)?$"),
            format!(r"^(multiply|multipliziere|divide|teile|dividiere) {N} (?:by|with|mit|durch) {N}$"),
            r"^(sum|total|average|mean|product|difference|summe|durchschnitt|mittelwert|produkt|differenz) (?:of|between|von|aus|zwischen) (.+)$".to_string(),
            format!(r"^(?:(?:what|which|wie ?viel) (?:percentage|percent|prozent) (?:is|are|sind|ist) {N} (?:out )?(?:of|von)(?: the)? {N}|(?:what|which) (?:percentage|percent) of {N} is {N}|{N} is what (?:percentage|percent) of {N}|{N} (?:out )?(?:of|von) {N} (?:in|as an?) (?:percentage|percent|prozent))$"),
            r"^(?:is|ist) (\d{1,12})(?: an?| eine)? (?:prime(?: number)?|primzahl)$".to_string(),
            r"^(?:(?:factorial of|fakultät von) (\d{1,2})|(\d{1,2}) (?:factorial|fakultät))$".to_string(),
            format!(r"^{N}{OF} (?:split|divided|shared|geteilt|aufgeteilt) (?:between|among|by|durch|zwischen|auf|unter) (\d+)(?: (?:people|persons|friends|of us|personen|leuten?|freunden?))$"),
            format!(r"^(?:an? |ein )?{N}(?: ?%| percent| prozent) (?:tip|trinkgeld) (?:on|for|of|auf|bei|für|von) {N}{OF}$"),
            r"^(?:how (?:much|tall|long|high|big) is )?(\d+) ?(?:feet|foot|ft|fuß|') ?(?:and )?(\d{1,2})(?: ?(?:inches|inch|in|zoll|''|\x22))? (?:in|to) (centimet\w+|cm|zentimeter\w*|met\w+|m)$".to_string(),
            format!(r"^{N} ?(centimet\w+|cm|zentimeter\w*|met\w+|m) (?:in|to) (?:feet|foot|ft)(?: and inches)$"),
            r"^how old (?:is|are|am|was|would|will) (.+?) born in (\d{4})(?: be)?$".to_string(),
        ]
        .map(|way| re(&way))
    });
    // ("A dozen times 4".)
    static DOZENS: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:(\d+) |an? |ein )?(?:dozens?|dutzend)\b"));
    let dozens = |text: &str| DOZENS.replace_all(text, |c: &regex::Captures| (c.get(1).map_or(1, |n| n.as_str().parse().unwrap_or(1)) * 12).to_string()).into_owned();
    let said = LEAD.replace(said, "");
    let said = match said.split_once(" on top of ") {
        Some((more, base)) => format!("add {} to {base}", more.trim_start_matches("add ")),
        None => said.into_owned(),
    };
    let found = WAYS.iter().enumerate().find_map(|(way, form)| Some((way, form.captures(&said)?)));
    let Some((way, c)) = found else {
        if !DOZENS.is_match(&said) {
            return None;
        }
        let counted = dozens(&said);
        return match counted.parse::<f64>() {
            Ok(_) => Some(format!("That is {counted}, Sir.")),
            Err(_) => answer_math(&counted).map(|(spoken, value)| format!("{spoken} is {}, Sir.", format_number(value))),
        };
    };
    let text = |k: usize| c.get(k).map_or("", |m| m.as_str());
    let figure = |k: usize| text(k).parse::<f64>().ok();
    let reckoned = |expression: String| answer_math(&expression).map(|(spoken, value)| format!("{spoken} is {}, Sir.", format_number(value)));
    match way {
        0 => {
            const PARTS: [(&[&str], f64, &str); 7] = [
                (&["half", "hälfte", "halbe"], 2., "half"), (&["third", "drittel"], 3., "third"), (&["quarter", "viertel"], 4., "quarter"), (&["fifth", "fünftel"], 5., "fifth"), (&["sixth", "sechstel"], 6., "sixth"),
                (&["eighth", "achtel"], 8., "eighth"), (&["tenth", "zehntel"], 10., "tenth"),
            ];
            let (_, by, name) = PARTS.iter().find(|(names, ..)| names.contains(&text(2)))?;
            let (many, whole) = (figure(1).unwrap_or(1.), figure(3)?);
            let part = match (many == 1., *by == 2.) {
                (true, true) => "Half".to_string(),
                (true, _) => format!("{} {name}", if *name == "eighth" { "An" } else { "A" }),
                _ => format!("{} {name}s", format_number(many)),
            };
            Some(format!("{part} of {} is {}, Sir.", amount(whole, text(4)), amount(whole * many / by, text(4))))
        }
        1 => {
            let (by, name) = if matches!(text(1), "triple" | "dreifache") { (3., "Three times") } else { (2., "Twice") };
            Some(format!("{name} {} is {}, Sir.", amount(figure(2)?, text(3)), amount(figure(2)? * by, text(3))))
        }
        2 | 3 => reckoned(format!("{} {} {}{}", text(3), if way == 2 { "+" } else { "-" }, text(1), if text(2).is_empty() { "" } else { "%" })),
        4 => reckoned(format!("{} {} {}", text(2), if text(1).starts_with('m') { "*" } else { "/" }, text(3))),
        5 => {
            let said = text(2).replace(" and ", ",").replace(" und ", ",").replace('&', ",");
            let numbers = said.split(',').map(str::trim).filter(|n| !n.is_empty()).map(|n| n.parse::<f64>().ok()).collect::<Option<Vec<_>>>().filter(|numbers| numbers.len() > 1)?;
            let (name, value) = match text(1) {
                "product" | "produkt" => ("product", numbers.iter().product()),
                "sum" | "total" | "summe" => ("sum", numbers.iter().sum()),
                "difference" | "differenz" => ("difference", (numbers[0] - numbers.get(1).filter(|_| numbers.len() == 2)?).abs()),
                _ => ("average", numbers.iter().sum::<f64>() / numbers.len() as f64),
            };
            let (last, first) = numbers.split_last()?;
            Some(format!("The {name} {} {} and {} is {}, Sir.", if name == "difference" { "between" } else { "of" }, first.iter().map(|n| format_number(*n)).collect::<Vec<_>>().join(", "), format_number(*last), amount(value, "")))
        }
        6 => {
            let pair = [(1, 2), (4, 3), (5, 6), (7, 8)].into_iter().find_map(|(part, whole)| Some((figure(part)?, figure(whole)?)));
            let (part, whole) = pair.filter(|(_, whole)| *whole != 0.)?;
            Some(format!("{} is {} percent of {}, Sir.", format_number(part), format_number((part / whole * 1e4).round() / 100.), format_number(whole)))
        }
        7 => {
            let n: u64 = text(1).parse().ok()?;
            let by = (2..).take_while(|k| k * k <= n).find(|k| n % k == 0);
            Some(match by {
                Some(by) => format!("No, Sir. {n} is {by} times {}.", n / by),
                None if n < 2 => format!("No, Sir. The first prime number is 2, and {n} is less."),
                None => format!("Yes, Sir, {n} is a prime number."),
            })
        }
        8 => {
            let n: u64 = [text(1), text(2)].iter().find_map(|n| n.parse().ok()).filter(|n| *n <= 20)?;
            Some(format!("{n} factorial is {}, Sir.", (1..=n).product::<u64>()))
        }
        9 => {
            let (whole, people) = (figure(1)?, figure(3).filter(|people| *people >= 1.)?);
            Some(format!("{} between {people} people is {} each, Sir.", amount(whole, text(2)), amount(whole / people, if text(2).is_empty() { " euros" } else { text(2) }).trim_end_matches(if text(2).is_empty() { " euros" } else { "" })))
        }
        10 => {
            let (percent, bill) = (figure(1)?, figure(2)?);
            let of = if text(3).is_empty() { " euros" } else { text(3) };
            Some(format!("A {} percent tip on {} is {}, Sir: {} in all.", format_number(percent), amount(bill, of), amount(bill * percent / 100., of), amount(bill * (1. + percent / 100.), of)))
        }
        11 => {
            let centimetres = (figure(1)? * 12. + figure(2).filter(|inches| *inches < 12.)?) * 2.54;
            let told = if text(3).starts_with('m') { format!("{:.2} metres", centimetres / 100.) } else { format!("{} centimetres", format_number((centimetres * 10.).round() / 10.)) };
            Some(format!("{} feet {} is {told}, Sir.", text(1), text(2)))
        }
        12 => {
            let metres = text(2).starts_with('m');
            let inches = figure(1)? / 2.54 * if metres { 100. } else { 1. };
            // (To half an inch, as heights are told; 5 feet 12 is 6 feet.)
            let inches = (inches * 2.).round() / 2.;
            Some(format!("{} {} is {} feet {}, Sir.", text(1), if metres { "metres" } else { "centimetres" }, (inches / 12.).floor(), format_number(inches % 12.)))
        }
        _ => {
            let turns = today.year() - text(2).parse::<i32>().ok()?;
            let you = text(1).starts_with("i ") || text(1) == "i";
            (0..=130).contains(&turns).then(|| format!("Born in {}, {} {turns} this year, Sir.", text(2), if you { "you turn" } else { "one turns" }))
        }
    }
}

// ------------------------------------------------------------------------- the calendar ----

/// Easter Sunday (the Gregorian reckoning after Meeus, Jones and Butcher).
fn easter(year: i32) -> Option<NaiveDate> {
    let (a, b, c) = (year % 19, year / 100, year % 100);
    let h = (19 * a + b - b / 4 - (b - (b + 8) / 25 + 1) / 3 + 15) % 30;
    let l = (32 + 2 * (b % 4) + 2 * (c / 4) - h - c % 4) % 7;
    let m = (a + 11 * h + 22 * l) / 451;
    let days = h + l - 7 * m + 114;
    NaiveDate::from_ymd_opt(year, (days / 31) as u32, (days % 31 + 1) as u32)
}

/// How a feast's day is found: a fixed day, so many days from Easter, or the nth such weekday of a
/// month (0: its last).
enum Day {
    On(u32, u32),
    Easter(i64),
    Nth(u32, Weekday, u8),
    Advent(i64),
}

/// The feasts he knows: the name he says back, and what Sir may call it (without "the", "of" and
/// apostrophes). Moving ones as they are kept in Germany.
const FEASTS: &[(&str, &[&str], Day)] = &[
    ("Christmas Eve", &["christmas eve", "heiligabend", "heilig abend"], Day::On(12, 24)),
    ("Christmas", &["christmas day", "christmas", "xmas", "weihnachten"], Day::On(12, 25)),
    ("Boxing Day", &["boxing day", "zweiter weihnachtsfeiertag", "zweite weihnachtsfeiertag"], Day::On(12, 26)),
    ("New Year's Eve", &["new years eve", "silvester"], Day::On(12, 31)),
    ("New Year's Day", &["new years day", "new year", "neujahr"], Day::On(1, 1)),
    ("Epiphany", &["epiphany", "three kings day", "heilige drei könige", "heiligen drei könige"], Day::On(1, 6)),
    ("Valentine's Day", &["valentines day", "valentinstag"], Day::On(2, 14)),
    ("Pi Day", &["pi day"], Day::On(3, 14)),
    ("St Patrick's Day", &["st patricks day", "saint patricks day"], Day::On(3, 17)),
    ("April Fools' Day", &["april fools day", "april fools"], Day::On(4, 1)),
    ("Labour Day", &["labour day", "labor day", "may day", "tag arbeit"], Day::On(5, 1)),
    ("Star Wars Day", &["star wars day"], Day::On(5, 4)),
    ("the Day of German Unity", &["day german unity", "german unity day", "tag deutschen einheit"], Day::On(10, 3)),
    ("Reformation Day", &["reformation day", "reformationstag"], Day::On(10, 31)),
    ("Halloween", &["halloween"], Day::On(10, 31)),
    ("All Saints' Day", &["all saints day", "allerheiligen"], Day::On(11, 1)),
    ("St Nicholas' Day", &["st nicholas day", "saint nicholas day", "nikolaus", "nikolaustag"], Day::On(12, 6)),
    ("Carnival Monday", &["carnival", "carnival monday", "rose monday", "rosenmontag", "karneval", "fasching"], Day::Easter(-48)),
    ("Ash Wednesday", &["ash wednesday", "aschermittwoch"], Day::Easter(-46)),
    ("Palm Sunday", &["palm sunday", "palmsonntag"], Day::Easter(-7)),
    ("Good Friday", &["good friday", "karfreitag"], Day::Easter(-2)),
    ("Easter", &["easter", "easter sunday", "ostern", "ostersonntag"], Day::Easter(0)),
    ("Easter Monday", &["easter monday", "ostermontag"], Day::Easter(1)),
    ("Ascension Day", &["ascension day", "ascension", "christi himmelfahrt", "himmelfahrt"], Day::Easter(39)),
    ("Father's Day", &["fathers day", "vatertag"], Day::Easter(39)),
    ("Whit Sunday", &["pentecost", "whit sunday", "whitsun", "pfingsten", "pfingstsonntag"], Day::Easter(49)),
    ("Whit Monday", &["whit monday", "pfingstmontag"], Day::Easter(50)),
    ("Corpus Christi", &["corpus christi", "fronleichnam"], Day::Easter(60)),
    ("Mother's Day", &["mothers day", "muttertag"], Day::Nth(5, Weekday::Sun, 2)),
    ("Thanksgiving", &["thanksgiving", "thanksgiving day"], Day::Nth(11, Weekday::Thu, 4)),
    ("the first Sunday of Advent", &["first advent", "1st advent", "1 advent", "erste advent", "erster advent", "first sunday advent", "advent"], Day::Advent(21)),
];

/// A feast by one of its names: what he calls it, and its day in that year.
pub(crate) fn feast(name: &str, year: i32) -> Option<(&'static str, NaiveDate)> {
    let plain: String = name.to_lowercase().replace(['\'', '’'], "").replace('.', " ");
    let plain = plain.split_whitespace().filter(|w| !matches!(*w, "the" | "of" | "der" | "die" | "das" | "den" | "dem" | "am" | "on")).collect::<Vec<_>>().join(" ");
    let (name, _, day) = FEASTS.iter().find(|(_, names, _)| names.contains(&plain.as_str()))?;
    let date = match day {
        Day::On(month, day) => NaiveDate::from_ymd_opt(year, *month, *day)?,
        Day::Easter(days) => easter(year)? + Duration::days(*days),
        Day::Nth(month, weekday, nth) => NaiveDate::from_weekday_of_month_opt(year, *month, *weekday, *nth)?,
        // (The fourth is the last Sunday before Christmas.)
        Day::Advent(before) => {
            let christmas = NaiveDate::from_ymd_opt(year, 12, 25)?;
            let past_sunday = i64::from(christmas.weekday().num_days_from_sunday());
            christmas - Duration::days(if past_sunday == 0 { 7 } else { past_sunday } + before)
        }
    };
    Some((name, date))
}

/// A feast said as a day, as the date that whoever reads days knows: "remind me on New Year's Eve
/// to …" is "remind me on December 31st to …". Only in an order or a question about his own days
/// ("what do people do on New Year's Eve?" stays), and never where the feast belongs to a thing
/// ("on the Christmas tree", "a present for Christmas").
pub(crate) fn dated(text: &str, today: NaiveDate) -> Option<String> {
    static HIS: LazyLock<Regex> = LazyLock::new(|| {
        re(r"(?i)\b(?:remind|reminders?|alarm|wake|calendar|appointments?|meetings?|events?|schedule|plans?|planned|weather|forecast|snow|rain|sunny|temperature|school|am i|do i|have i|erinner\w*|weck\w*|kalender|termine?|wetter|schnei\w*|regne\w*|geplant|schule|bin ich|habe? ich|muss ich)\b|^(?:(?:please|bitte|jai)[\s,]+)*(?:add|put|open|close|play|start|stop|turn|switch|mute|shut|restart|lock|set|spiele?|öffne|schließe?|starte?|mache?|schalte?)\b")
    });
    const THINGS: &str = " party dinner lunch breakfast brunch meal market tree gift gifts present presents shopping show concert song songs music playlist carol carols movie movies film films holiday holidays break card cards cookies decorations lights service special celebration story time game sale list ";
    if !HIS.is_match(text) {
        return None;
    }
    let words: Vec<&str> = text.split_whitespace().collect();
    let plain = |word: &str| word.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    // ("Did I have any appointments on Christmas Eve?": the last one.)
    let german = crate::calc::in_german(text);
    let past = words.iter().any(|word| match plain(word).as_str() {
        "did" | "was" | "were" | "had" => !german,
        "war" | "waren" | "hatte" | "hatten" => german,
        _ => false,
    });
    (0..words.len()).find_map(|at| {
        let before = at.checked_sub(1).map_or(String::new(), |k| plain(words[k]));
        // ("An alarm for New Year's Day" names the day; "a present for Christmas" does not.)
        let for_a_day = " alarm wecker weather wetter forecast vorhersage schedule plan plans planned pläne geplant calendar anything something reminder meeting appointment termin ".contains(&format!(" {before} "));
        let german = match plain(words[at]).as_str() {
            "on" | "at" | "over" if !matches!(before.as_str(), "put" | "turn" | "switch") => false,
            // ("An Easter egg" has an article, "an Ostern" a day.)
            "an" | "zu" if german => true,
            "for" if for_a_day => false,
            "für" if for_a_day => true,
            _ => return None,
        };
        let from = at + 1 + usize::from(words.get(at + 1).is_some_and(|word| plain(word) == "the"));
        let (to, date) = (from + 1..=(from + 5).min(words.len())).rev().filter(|to| !matches!(plain(words[to - 1]).as_str(), "the" | "of" | "on" | "am" | "der" | "die" | "das" | "den" | "dem" | "")).find_map(|to| {
            let name = words[from..to].join(" ");
            let name = name.trim_matches(|c: char| !c.is_alphanumeric());
            let dates = (today.year() - 1..=today.year() + 1).filter_map(|year| feast(name, year)).map(|(_, date)| date);
            if past { dates.filter(|date| *date <= today).last() } else { dates.into_iter().find(|date| *date >= today) }.map(|date| (to, date))
        })?;
        let last = words[to - 1];
        let tail = &last[last.trim_end_matches(|c: char| !c.is_alphanumeric()).len()..];
        if tail.is_empty() && words.get(to).is_some_and(|next| THINGS.contains(&format!(" {} ", plain(next)))) {
            return None;
        }
        let day = format!("{} {}", date.format("%B"), crate::briefing::ordinal(date.day()));
        let year = if crate::pim::parse_day(&day, today) == Some(date) { String::new() } else { format!(" {}", date.year()) };
        let day = format!("{} {day}{year}{tail}", if german { "am" } else { "on" });
        Some([&words[..at], &[day.as_str()], &words[to..]].concat().join(" "))
    })
}

/// The day a season begins here (`quarter` 0 is spring): Meeus' mean equinoxes and solstices, right
/// to a quarter of an hour.
fn season(year: i32, quarter: usize) -> Option<NaiveDate> {
    const TERMS: [[f64; 5]; 4] = [
        [2_451_623.809_84, 365_242.374_04, 0.051_69, -0.004_11, -0.000_57],
        [2_451_716.567_67, 365_241.626_03, 0.003_25, 0.008_88, -0.000_30],
        [2_451_810.217_15, 365_242.017_67, -0.115_75, 0.003_37, 0.000_78],
        [2_451_900.059_52, 365_242.740_49, -0.062_23, -0.008_23, 0.000_32],
    ];
    let y = f64::from(year - 2000) / 1000.;
    let julian = TERMS[quarter].iter().rev().fold(0., |sum, term| sum * y + term);
    Local.timestamp_opt(((julian - 2_440_587.5) * 86_400.) as i64, 0).single().map(|at| at.date_naive())
}

/// The last Sunday of a month: when the clocks change.
fn last_sunday(year: i32, month: u32) -> Option<NaiveDate> {
    let end = NaiveDate::from_ymd_opt(year, month, 31)?;
    Some(end - Duration::days(i64::from(end.weekday().num_days_from_sunday())))
}

fn leap(year: i32) -> bool {
    NaiveDate::from_ymd_opt(year, 2, 29).is_some()
}

/// "On Sunday, the 28th of March 2027".
fn on(date: NaiveDate, today: NaiveDate) -> String {
    match (date - today).num_days() {
        0 => "today".to_string(),
        1 => "tomorrow".to_string(),
        -1 => "yesterday".to_string(),
        _ => format!("on {}, {}", date.format("%A"), spoken_date(date, today)),
    }
}

/// "When is the next public holiday?", "is tomorrow a holiday?": the nine kept in all of Germany,
/// and those of some of its states.
fn day_off(said: &str, today: NaiveDate) -> Option<String> {
    static NEXT: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:(?:when|what|which|wann|was|welcher)(?:['’]?s| is| ist)? |tell me )?(?:the |der )?(?:next|coming|upcoming|nächster?|kommender?) (?:public |bank |national |legal |gesetzlicher? )?(?:holiday|feiertag)(?: in germany| in deutschland)?$")
    });
    static ONE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:is|ist) (today|tomorrow|heute|morgen) (?:an? |ein )?(?:public |bank |national |legal |gesetzlicher )?(?:holiday|feiertag)(?: today| tomorrow| in germany| in deutschland)?$"));
    const EVERYWHERE: [&str; 9] = ["new years day", "good friday", "easter monday", "labour day", "ascension day", "whit monday", "german unity day", "christmas day", "boxing day"];
    let on_day = |names: &[&str], date: NaiveDate| names.iter().filter_map(|name| feast(name, date.year())).find(|(_, day)| *day == date);
    let next = |from: NaiveDate| from.iter_days().find_map(|date| on_day(&EVERYWHERE, date));
    if NEXT.is_match(said) {
        let (name, date) = next(today)?;
        return Some(format!("The next public holiday in all of Germany is {name}, {}, Sir.", on(date, today)));
    }
    let c = ONE.captures(said)?;
    let day = if matches!(&c[1], "today" | "heute") { today } else { today.succ_opt()? };
    if let Some((name, _)) = on_day(&EVERYWHERE, day) {
        return Some(format!("Yes, Sir. It is {name}."));
    }
    if let Some((name, _)) = on_day(&["epiphany", "corpus christi", "reformation day", "all saints day"], day) {
        return Some(format!("In some states, Sir. It is {name}."));
    }
    let (name, date) = next(day)?;
    Some(format!("No, Sir. The next one in all of Germany is {name}, {}.", on(date, today)))
}

/// What today is, and where a weekday falls: "what month is it?", "is it Friday?", "when is the next
/// Friday the 13th?", "how many Saturdays are in March?".
fn of_today(said: &str, today: NaiveDate) -> Option<String> {
    const WEEKDAY: &str = "monday|tuesday|wednesday|thursday|friday|saturday|sunday|montag|dienstag|mittwoch|donnerstag|freitag|samstag|sonnabend|sonntag";
    static PART: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:(?:what|which|welcher|welches|welchen) (day,? month,? and year|month and year|month|year|monat|jahr)(?: is it| is this| is today| are we in| do we have| ist es| ist das| ist heute| haben wir)",
            r"|(?:(?:what(?:'s|s| is)|tell me) )?(?:the )?(?:current|present) (day,? month,? and year|month and year|month|year))(?: now| today| currently| gerade| jetzt| heute)*$"
        ))
    });
    static IS_IT: LazyLock<Regex> = LazyLock::new(|| re(r"^(is it|isn'?t it|is today|is this|ist heute|ist es|is tomorrow|ist morgen|was yesterday|war gestern)(?: already| schon| really| actually)? (?:a |the |ein |der )?(.+?)( today| heute| already| now| yet| schon| tomorrow| morgen)*$"));
    static NTH: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^(?:when(?:'s|s| is| will be)|wann ist) (?:the |der )?(?:next |nächste |nächster )?({WEEKDAY}),?(?: the| der)? (\d{{1,2}})(?:st|nd|rd|th|\.)(?: be)?$")));
    static COUNT: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^(?:how many|wie ?viele) ({WEEKDAY})(?:s|e)?(?: are(?: there)?| does| do we have| gibt es| hat| has)?(?: in| im)?(?: the month of)? (this month|next month|this year|next year|diesem monat|diesen monat|nächsten monat|diesem jahr|dieses jahr|nächstes jahr|[a-zä]+)(?: (\d{{4}}))?(?: have| has)?$")));
    static LEFT: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:how many|wie ?viele) (days|weeks|tage|wochen) (?:(?:are|do we have) (?:there )?(?:still )?left|are (?:there )?(?:still )?left|left|remain|are remaining|hat|bleiben)(?: (?:in|of|noch))* (?:the |this |der |diese[rs] |das |diesen )?(year|month|jahr|monat)(?: noch)?$"));
    let named = |date: NaiveDate| format!("{}, {}", date.format("%A"), spoken_date(date, today));
    if let Some(c) = PART.captures(said) {
        return Some(match c.get(1).or(c.get(2))?.as_str() {
            "month" | "monat" => format!("{}, Sir.", today.format("%B")),
            "year" | "jahr" => format!("{}, Sir.", today.year()),
            "month and year" => format!("{}, Sir.", today.format("%B %Y")),
            _ => format!("{} {}, Sir.", named(today), today.year()),
        });
    }
    if let Some(c) = NTH.captures(&crate::calc::ordinal_digits(said)) {
        let (weekday, day) = (crate::pim::weekday_named(&c[1])?, c[2].parse::<u32>().ok()?);
        let first = today.with_day(1)?;
        let date = (0..120).filter_map(|n| first.checked_add_months(chrono::Months::new(n))?.with_day(day)).find(|date| *date >= today && date.weekday() == weekday)?;
        return Some(format!("The next {} the {} is {}, Sir.", date.format("%A"), crate::briefing::ordinal(day), if date == today { "today".to_string() } else { format!("in {}", date.format("%B %Y")) }));
    }
    if let Some(c) = COUNT.captures(said) {
        let weekday = crate::pim::weekday_named(&c[1])?;
        let first = today.with_day(1)?;
        let of_month = |from: NaiveDate| Some((from, from.checked_add_months(chrono::Months::new(1))?, from.format("%B %Y").to_string()));
        let of_year = |year: i32| Some((NaiveDate::from_ymd_opt(year, 1, 1)?, NaiveDate::from_ymd_opt(year + 1, 1, 1)?, year.to_string()));
        let (from, until, name) = match &c[2] {
            "this month" | "diesem monat" | "diesen monat" => of_month(first)?,
            "next month" | "nächsten monat" => of_month(first.checked_add_months(chrono::Months::new(1))?)?,
            "this year" | "diesem jahr" | "dieses jahr" => of_year(today.year())?,
            "next year" | "nächstes jahr" => of_year(today.year() + 1)?,
            month => {
                let month = MONTHS.iter().find(|(name, _)| *name == month)?.1;
                // (A month that is over is next year's.)
                let year = c.get(3).and_then(|year| year.as_str().parse().ok()).unwrap_or(today.year() + i32::from(month < today.month()));
                of_month(NaiveDate::from_ymd_opt(year, month, 1)?)?
            }
        };
        let count = from.iter_days().take_while(|date| *date < until).filter(|date| date.weekday() == weekday).count();
        let count = match count {
            4 => "four".to_string(),
            5 => "five".to_string(),
            n => n.to_string(),
        };
        return Some(format!("{name} has {count} {}s, Sir.", NaiveDate::from_isoywd_opt(2026, 1, weekday)?.format("%A")));
    }
    if let Some(c) = LEFT.captures(said) {
        let year = matches!(&c[2], "year" | "jahr");
        let end = if year { NaiveDate::from_ymd_opt(today.year(), 12, 31)? } else { today.with_day(1)?.checked_add_months(chrono::Months::new(1))?.pred_opt()? };
        let days = (end - today).num_days();
        let one = |n: i64, unit: &str| format!("{n} {unit}{}", if n == 1 { "" } else { "s" });
        let left = match (days, c[1].starts_with('w')) {
            (0, _) => return Some(format!("None, Sir. Today is the last day of the {}.", if year { "year" } else { "month" })),
            (days, true) if days >= 7 && days % 7 != 0 => format!("{} and {}", one(days / 7, "week"), one(days % 7, "day")),
            (days, true) if days >= 7 => one(days / 7, "week"),
            (days, _) => one(days, "day"),
        };
        return Some(format!("{left} after today, Sir."));
    }
    let c = IS_IT.captures(said)?;
    let asked = c[2].trim();
    let (day, lead) = match &c[1] {
        "is tomorrow" | "ist morgen" => (today.succ_opt()?, "Tomorrow is"),
        "was yesterday" | "war gestern" => (today.pred_opt()?, "Yesterday was"),
        _ if said.ends_with(" tomorrow") || said.ends_with(" morgen") => (today.succ_opt()?, "Tomorrow is"),
        _ => (today, "It's"),
    };
    let told = |yes: bool, day: String| Some(format!("{}, Sir. {lead} {day}.", if yes { "Yes" } else { "No" }));
    if WEEKDAY.split('|').any(|name| name == asked) {
        return told(Some(day.weekday()) == crate::pim::weekday_named(asked), named(day));
    }
    let weekend = matches!(day.weekday(), Weekday::Sat | Weekday::Sun);
    match asked {
        "weekend" | "wochenende" => return told(weekend, day.format("%A").to_string()),
        "weekday" | "workday" | "wochentag" => return told(!weekend, day.format("%A").to_string()),
        _ => {}
    }
    if let Some(month) = MONTHS.iter().find(|(name, _)| *name == asked) {
        return told(month.1 == day.month(), named(day));
    }
    if let Some((name, date)) = feast(asked, day.year()) {
        return if date == day { told(true, name.to_string()) } else { when(&format!("when is {asked}"), today).map(|line| format!("No, Sir. {}", line.replace(", Sir", ""))) };
    }
    // (Only a day with its number: "is it now?" asks for nothing.)
    let numbered = crate::calc::ordinal_digits(asked);
    let date = crate::pim::parse_day(&numbered, day).filter(|_| numbered.starts_with(|first: char| first.is_ascii_digit()) && numbered.contains(char::is_alphabetic) && numbered.split_whitespace().all(|w| w.starts_with(|first: char| first.is_ascii_digit()) || w == "of" || crate::pim::month_named(w).is_some()))?;
    told(date == day, named(day))
}

fn when(said: &str, today: NaiveDate) -> Option<String> {
    if let Some(line) = of_today(said, today) {
        return Some(line);
    }
    static WHEN: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:when(?: exactly)?|(?:on )?(?:what|which) (?:day|date|weekday)|wann(?: genau)?|an welchem tag) (is|are|does|do|will|was|were|did|ist|sind|war|waren|beginnt|fängt|startet|feiert man|wird)\s+(?:the )?(.+?)",
            r"(?:\s+(this year|next year|last year|dieses jahr|nächstes jahr|letztes jahr|(?:in )?\d{4}))?(?:\s+(?:start|begin|be|an|celebrated|gefeiert|happen|take place))?$"
        ))
    });
    static CLOCKS: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:when (?:(?:do|will|are) (?:the )?clocks? (?:change|changed|be changed|go|going to change)|(?:do|will) (?:we|you|they) (?:change|put|set|turn) the clocks?)(?: (?:back|forward))?(?: next| again)?|wann (?:wird|werden) (?:die )?(?:uhr|uhren|zeit) umgestellt|when (?:is|does) (?:the )?(?:next )?(?:time change|daylight saving(?: time)?|summer ?time|winter ?time)(?: (?:start|begin|end))?|wann ist (?:die )?(?:nächste )?zeitumstellung)$"));
    static MONTH: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:how many days (?:are (?:there )?in|does|has)|wie ?viele tage hat) (?:der |the |month of )?([a-zä]+)(?: (\d{4}))?(?: have)?$"));
    static LEAP: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:how many days (?:are (?:there )?in|does|has) a leap year(?: have)?|wie ?viele tage hat ein schaltjahr|(?:when|what|which year) is the next leap year|wann ist (?:das )?nächste schaltjahr)$"));
    static IS_LEAP: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:is|was|ist|war) (\d{4}|this year|next year|dieses jahr|nächstes jahr) (?:a leap year|ein schaltjahr)$"));
    let year_of = |said: &str| match said {
        "this year" | "dieses jahr" => Some(today.year()),
        "next year" | "nächstes jahr" => Some(today.year() + 1),
        "last year" | "letztes jahr" => Some(today.year() - 1),
        _ => said.trim_start_matches("in ").parse().ok(),
    };
    if let Some(line) = day_off(said, today) {
        return Some(line);
    }
    let next_leap = || (today.year()..).find(|year| leap(*year) && (*year > today.year() || today.month() < 3));
    if LEAP.is_match(said) {
        let next = next_leap()?;
        return Some(if said.contains("next") || said.contains("nächste") { format!("The next leap year is {next}, Sir.") } else { format!("366, Sir. The next leap year is {next}.") });
    }
    if let Some(c) = IS_LEAP.captures(said) {
        let year = year_of(&c[1])?;
        return Some(if leap(year) { format!("Yes, Sir. {year} is a leap year.") } else { format!("No, Sir. The next one is {}.", next_leap()?) });
    }
    if matches!(said, "how many months are in a year" | "how many months are there in a year" | "how many months does a year have" | "wie viele monate hat ein jahr") {
        return Some("Twelve, Sir.".into());
    }
    if let Some(c) = MONTH.captures(said) {
        let month = MONTHS.iter().find(|(name, _)| *name == &c[1])?.1;
        let year = c.get(2).and_then(|y| y.as_str().parse::<i32>().ok());
        let days = (28..=31).rev().find(|day| NaiveDate::from_ymd_opt(year.unwrap_or(2026), month, *day).is_some())?;
        let name = NaiveDate::from_ymd_opt(2026, month, 1)?.format("%B").to_string();
        return Some(match (month == 2, year) {
            (true, None) => format!("February has 28 days, Sir, and 29 in a leap year. The next one is {}.", next_leap()?),
            (_, Some(year)) => format!("{name} {year} has {days} days, Sir."),
            _ => format!("{name} has {days} days, Sir."),
        });
    }
    if CLOCKS.is_match(said) {
        let (date, forward) = (today.year()..=today.year() + 1).flat_map(|year| [(last_sunday(year, 3), true), (last_sunday(year, 10), false)]).find_map(|(date, forward)| date.filter(|date| *date >= today).map(|date| (date, forward)))?;
        return Some(format!("The clocks go {} {}, Sir.", if forward { "forward an hour" } else { "back an hour" }, on(date, today)));
    }
    let c = WHEN.captures(said)?;
    let (verb, name, year) = (&c[1], c[2].trim(), c.get(3).and_then(|y| year_of(y.as_str())));
    let past = matches!(verb, "was" | "were" | "did" | "war" | "waren");
    const SEASONS: [(&str, &[&str]); 4] = [
        ("Spring", &["spring", "springtime", "frühling", "der frühling", "frühjahr", "das frühjahr"]), ("Summer", &["summer", "sommer", "der sommer"]), ("Autumn", &["autumn", "fall", "herbst", "der herbst"]),
        ("Winter", &["winter", "der winter"]),
    ];
    if let Some(quarter) = SEASONS.iter().position(|(_, names)| names.contains(&name)) {
        let starts = |year| season(year, quarter);
        // (Asked a few days after it began: that beginning, not the next one.)
        let date = match year {
            Some(year) => starts(year)?,
            None if past => (today.year() - 1..=today.year()).rev().filter_map(starts).find(|date| *date <= today)?,
            None => (today.year() - 1..=today.year() + 1).filter_map(starts).find(|date| *date + Duration::days(45) >= today)?,
        };
        return Some(format!("{} {} {}, Sir.", SEASONS[quarter].0, if date < today { "began" } else { "begins" }, on(date, today)));
    }
    let date = match year {
        Some(year) => feast(name, year)?,
        None if past => (today.year() - 1..=today.year()).rev().filter_map(|year| feast(name, year)).find(|(_, date)| *date < today)?,
        None => (today.year()..=today.year() + 1).filter_map(|year| feast(name, year)).find(|(_, date)| *date >= today)?,
    };
    let (name, date) = date;
    let mut letters = name.chars();
    let name: String = letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default();
    // ("On what weekday is Christmas?", asked the day after.)
    let weekday = if (date - today).num_days().abs() < 2 && ["day", "tag"].iter().any(|day| said.split(' ').any(|word| word.ends_with(day))) { format!(", a {}", date.format("%A")) } else { String::new() };
    Some(format!("{name} {} {}{weekday}, Sir.", if date < today { "was" } else { "is" }, on(date, today)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).unwrap()
    }

    #[test]
    fn everyday_sums_are_worked_out_from_words() {
        for (said, told) in [
            ("What is half of 250?", "Half of 250 is 125, Sir."),
            ("What's 19 percent on top of 80?", "80 plus 19% is 95.2, Sir."),
            ("What's a third of 90?", "A third of 90 is 30, Sir."),
            ("three quarters of 200", "3 quarters of 200 is 150, Sir."),
            ("What's half of 45 euros?", "Half of 45 euros is 22.50 euros, Sir."),
            ("Was ist die Hälfte von 90?", "Half of 90 is 45, Sir."),
            ("Was ist ein Drittel von 60?", "A third of 60 is 20, Sir."),
            ("What is double 36?", "Twice 36 is 72, Sir."),
            ("What's twice 45?", "Twice 45 is 90, Sir."),
            ("Add 19 percent to 250.", "250 plus 19% is 297.5, Sir."),
            ("Subtract 17 from 80", "80 minus 17 is 63, Sir."),
            ("Divide 144 by 12.", "144 divided by 12 is 12, Sir."),
            ("Multiply 23 by 17.", "23 times 17 is 391, Sir."),
            ("What's the average of 4, 8 and 15?", "The average of 4, 8 and 15 is 9, Sir."),
            ("What's the sum of 12, 45 and 7?", "The sum of 12, 45 and 7 is 64, Sir."),
            ("Was ist der Durchschnitt von 2 und 5?", "The average of 2 and 5 is 3.5, Sir."),
            ("What percentage is 30 of 120?", "30 is 25 percent of 120, Sir."),
            ("What percent of 120 is 30?", "30 is 25 percent of 120, Sir."),
            ("30 is what percent of 120", "30 is 25 percent of 120, Sir."),
            ("Wie viel Prozent sind 30 von 120?", "30 is 25 percent of 120, Sir."),
            ("Is 97 a prime number?", "Yes, Sir, 97 is a prime number."),
            ("Ist 91 eine Primzahl?", "No, Sir. 91 is 7 times 13."),
            ("What's 10 factorial?", "10 factorial is 3628800, Sir."),
            ("How much is 3 dozen?", "That is 36, Sir."),
            ("What's a dozen times 4?", "12 times 4 is 48, Sir."),
            ("How much is 200 euros split between 3 people?", "200 euros between 3 people is 66.67 euros each, Sir."),
            ("What's a 10 percent tip on 45 euros?", "A 10 percent tip on 45 euros is 4.50 euros, Sir: 49.50 euros in all."),
            ("How much is 5 feet 11 in centimeters?", "5 feet 11 is 180.3 centimetres, Sir."),
            ("180 cm in feet and inches", "180 centimetres is 5 feet 11, Sir."),
            ("How old is someone born in 1990?", "Born in 1990, one turns 36 this year, Sir."),
            ("How old am I if I was born in 2009?", "Born in 2009, you turn 17 this year, Sir."),
        ] {
            assert_eq!(answer(said, day(2026, 12, 25)).as_deref(), Some(told), "{said}");
        }
        for clock in ["How long until midnight?", "how many hours till 6 pm", "Wie lange noch bis 18 Uhr?"] {
            let line = answer(clock, NaiveDate::from_ymd_opt(2026, 12, 25).unwrap()).unwrap_or_else(|| panic!("{clock}"));
            assert!(line.ends_with(", Sir.") && line.contains(['h', 'm']), "{line}");
        }
        assert_eq!(until_the_clock("how long until dinner"), None);
        for other in ["half an hour", "What's half of my playlist?", "double click", "How old is the Eiffel Tower?", "take 5", "What's the average height of a man?", "add milk to the list", "What's the total?", "divide the screen", "Is 5 enough?"] {
            assert_eq!(answer(other, day(2026, 12, 25)), None, "{other}");
        }
    }

    #[test]
    fn what_today_is_and_where_a_weekday_falls() {
        let today = day(2026, 12, 25);
        for (said, told) in [
            ("What month is it?", "December, Sir."),
            ("what year is it", "2026, Sir."),
            ("Is it Friday?", "Yes, Sir."),
            ("When is the next Friday the 13th?", "The next Friday the 13th is in August 2027, Sir."),
            ("How many Saturdays are in March 2027?", "March 2027 has four Saturdays, Sir."),
            ("how many Mondays are there in May 2027", "May 2027 has five Mondays, Sir."),
            ("How many days are left this year?", "6 days"),
        ] {
            assert!(answer(said, today).is_some_and(|line| line.starts_with(told.trim_end_matches("Sir."))), "{said}: {:?}", answer(said, today));
        }
        for other in ["is it over", "is it Friday's list", "how many days do I have", "what year was the moon landing", "is it real"] {
            assert_eq!(answer(other, today), None, "{other}");
        }
    }

    #[test]
    fn the_next_day_off_is_one_of_all_of_germany() {
        let on = |date: NaiveDate, said: &str| answer(said, date).unwrap_or_else(|| panic!("{said}"));
        for said in ["When is the next public holiday?", "Wann ist der nächste Feiertag?", "What's the next bank holiday in Germany?"] {
            assert_eq!(on(day(2026, 12, 27), said), "The next public holiday in all of Germany is New Year's Day, on Friday, the 1st of January 2027, Sir.", "{said}");
        }
        assert_eq!(on(day(2026, 12, 25), "Is tomorrow a public holiday?"), "Yes, Sir. It is Boxing Day.");
        assert_eq!(on(day(2027, 1, 5), "Ist morgen ein Feiertag?"), "In some states, Sir. It is Epiphany.");
        assert_eq!(on(day(2027, 2, 3), "is today a holiday"), "No, Sir. The next one in all of Germany is Good Friday, on Friday, the 26th of March.");
        // (His own time off is no public one.)
        assert_eq!(answer("When is my next holiday?", day(2026, 12, 27)), None);
        assert_eq!(on(day(2026, 12, 26), "On what weekday is Christmas this year?"), "Christmas was yesterday, a Friday, Sir.");
    }

    #[test]
    fn feasts_seasons_and_months_are_the_calendars() {
        let today = day(2026, 12, 25);
        for (said, as_a_date) in [
            ("Remind me on New Year's Eve to buy fireworks", Some("Remind me on December 31st to buy fireworks")),
            ("Will it snow at Christmas?", Some("Will it snow on December 25th?")),
            ("set an alarm for New Year's Day at 10", Some("set an alarm on January 1st at 10")),
            ("Am I free on Easter Monday, Jay?", Some("Am I free on March 29th, Jay?")),
            ("Was habe ich an Silvester vor?", Some("Was habe ich am December 31st vor?")),
            ("Any plans for New Year's Eve?", Some("Any plans on December 31st?")),
            ("Did I have any appointments on Christmas Eve?", Some("Did I have any appointments on December 24th?")),
            ("Remind me to buy an Easter egg", None),
            ("Remind me to buy a present for Christmas", None),
            ("What do people do on New Year's Eve?", None),
            ("put on Christmas music", None),
            ("Add a party on Friday at the Christmas market", None),
            ("remind me to put lights on the Christmas tree", None),
        ] {
            assert_eq!(dated(said, today).as_deref(), as_a_date, "{said}");
        }
        for (said, told) in [
            ("When is Christmas?", "Christmas is today, Sir."),
            ("When is Easter?", "Easter is on Sunday, the 28th of March 2027, Sir."),
            ("When was Easter this year?", "Easter was on Sunday, the 5th of April, Sir."),
            ("Wann ist Ostern?", "Easter is on Sunday, the 28th of March 2027, Sir."),
            ("When is Mother's Day?", "Mother's Day is on Sunday, the 9th of May 2027, Sir."),
            ("Wann ist Pfingsten?", "Whit Sunday is on Sunday, the 16th of May 2027, Sir."),
            ("Wann ist Christi Himmelfahrt?", "Ascension Day is on Thursday, the 6th of May 2027, Sir."),
            ("When is New Year's Eve?", "New Year's Eve is on Thursday, the 31st of December, Sir."),
            ("When does winter start?", "Winter began on Monday, the 21st of December, Sir."),
            ("When does summer begin?", "Summer begins on Monday, the 21st of June 2027, Sir."),
            ("Wann beginnt der Frühling?", "Spring begins on Saturday, the 20th of March 2027, Sir."),
            ("Wann fängt der Herbst an?", "Autumn begins on Thursday, the 23rd of September 2027, Sir."),
            ("When do the clocks change?", "The clocks go forward an hour on Sunday, the 28th of March 2027, Sir."),
            ("When do we change the clocks?", "The clocks go forward an hour on Sunday, the 28th of March 2027, Sir."),
            ("Wann ist die Zeitumstellung?", "The clocks go forward an hour on Sunday, the 28th of March 2027, Sir."),
            ("How many days does February have?", "February has 28 days, Sir, and 29 in a leap year. The next one is 2028."),
            ("Wie viele Tage hat der März?", "March has 31 days, Sir."),
            ("How many days are in February 2028?", "February 2028 has 29 days, Sir."),
            ("How many days are in a leap year?", "366, Sir. The next leap year is 2028."),
            ("Is 2028 a leap year?", "Yes, Sir. 2028 is a leap year."),
            ("Is 2100 a leap year?", "No, Sir. The next one is 2028."),
            ("How many months are in a year?", "Twelve, Sir."),
        ] {
            assert_eq!(answer(said, today).as_deref(), Some(told), "{said}");
        }
        for other in ["So when do we go?", "When will we go back?", "When do the plans change?", "When is my exam?", "When is dinner?", "When does the film start?", "When is the next lesson?", "What day is it?", "When was Mozart born?", "How many days until Easter?", "When does school start?"] {
            assert_eq!(answer(other, today), None, "{other}");
        }
        // Easter Sundays and first Sundays of Advent that are known.
        for (year, month, date) in [(2024, 3, 31), (2025, 4, 20), (2026, 4, 5), (2030, 4, 21), (2038, 4, 25)] {
            assert_eq!(easter(year), Some(day(year, month, date)));
        }
        assert_eq!(feast("first Advent", 2026).unwrap().1, day(2026, 11, 29));
        assert_eq!(feast("first Advent", 2022).unwrap().1, day(2022, 11, 27), "Christmas on a Sunday");
    }
}
