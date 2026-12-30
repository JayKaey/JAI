//! What he works out from ordinary words, beside the calculator (`calc`): a part or a multiple
//! ("half of 250", "double 36"), "add 19 percent to 250", the average of a few numbers, a
//! percentage, a prime, a height in feet and inches; and the calendar's own days: feasts, seasons,
//! the change of the clocks, how long a month is. A small language model guesses at all of these.

use crate::calc::{answer_math, as_digits, fix_commas, format_number, in_german, spoken_date, MONTHS};
use crate::pattern::{re, Regex};
use chrono::{DateTime, Datelike, Duration, FixedOffset, Local, NaiveDate, NaiveTime, TimeZone, Timelike, Weekday};
use std::sync::LazyLock;

/// A question of these answered in one sentence; None: it is none of them.
pub fn answer(text: &str, today: NaiveDate) -> Option<String> {
    let lower = text.trim().trim_end_matches(['?', '.', '!', ' ']).to_lowercase().replace('’', "'");
    when(&lower, today).or_else(|| new_year_round(&lower, Local::now().fixed_offset())).or_else(|| until_the_clock(&lower)).or_else(|| clock_sum(&lower, Local::now().time())).or_else(|| letters(&lower)).or_else(|| {
        let figures = as_digits(&fix_commas(&lower, in_german(&lower)));
        compared(&figures).or_else(|| sum(&figures, today)).or_else(|| crate::school_sums::answer(&figures))
    })
}

// ----------------------------------------------------------------------------- sums ----

/// Two places where a figure is money, else as many as it has.
pub(crate) fn amount(value: f64, of: &str) -> String {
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

/// "How many hours until New Year?", "how many seconds until midnight?", and on the day before it "how long until New
/// Year?" (he said "1 day" eight minutes before it, 2026-12-30): by the clock, to the midnight that day begins with.
pub fn until_the_day(said: &str, now: chrono::NaiveDateTime) -> Option<String> {
    static ASKED: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:(?:how (?:many (?P<en>hours|minutes|seconds|days)|long|much time)|wie (?:viele? (?P<de>stunden|minuten|sekunden|tage)|lange|viel zeit))",
            r"(?: (?:is it|is there|are there|do (?:i|we) have|is left|are left|left|ist es|sind es|haben wir|noch))*) (?:until|till|to|before|bis(?: zum| zur| zu)?) (?:the |dem |der )?(?P<day>\S.*)$"
        ))
    });
    let said = said.trim().trim_end_matches(['?', '.', '!', ' ']).to_lowercase().replace(['’', '\''], "");
    let c = ASKED.captures(&said)?;
    let (day, today) = (&c["day"], now.date());
    // (Not "New Year in Sydney".)
    static TURN: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:new years?(?: day)?|next year|neujahr(?:stag)?|(?:neue[ns]?|nächste[ns]?) jahr|jahreswechsel)(?: (?:starts|begins|comes|is here|still|now|noch|beginnt|anfängt))?)$"));
    let turn = TURN.is_match(day) || day.parse() == Ok(today.year() + 1);
    let midnight = matches!(day, "midnight" | "mitternacht" | "tomorrow" | "morgen");
    // (Days are counted as days, up to the last one: `calc`.)
    let unit = c.name("en").or(c.name("de")).map(|unit| unit.as_str()).filter(|unit| !matches!(*unit, "days" | "tage"));
    // ("Until Friday at 6 pm" is that hour; "until Friday evening" none.)
    let hour = match unit {
        Some(_) if day.contains(" at ") || day.contains(" um ") => Some(crate::pim::parse_datetime(day, now).filter(|(at, timed)| *timed && *at > now)?.0),
        _ => None,
    };
    let date = match day {
        _ if hour.is_some() => hour?.date(),
        _ if midnight => today.succ_opt()?,
        _ if turn => NaiveDate::from_ymd_opt(today.year() + 1, 1, 1)?,
        // ("Until 8" and "until 18 Uhr" are hours of the day.)
        _ if day.starts_with(|first: char| first.is_ascii_digit()) => return None,
        _ if unit.is_none() => return None,
        _ if ["morning", "noon", "evening", "night", "morgen", "mittag", "abend", "nacht"].iter().any(|part| day.contains(part)) || [" am", " pm", "uhr"].iter().any(|end| day.ends_with(end)) => return None,
        _ => crate::calc::parse_date(day, today, Some(today)).map(|found| found.0).or_else(|| crate::pim::parse_day(day, today))?,
    };
    if date == today && hour.is_none() {
        return Some("That is today, Sir.".into());
    }
    let left = (hour.unwrap_or(date.and_time(NaiveTime::MIN)) - now).num_seconds();
    let some = |n: i64, unit: &str| format!("{n} {unit}{}", if n == 1 { "" } else { "s" });
    let long = match unit {
        _ if left <= 0 => return None,
        Some("seconds" | "sekunden") => some(left, "second"),
        Some("minutes" | "minuten") => some(left / 60, "minute"),
        Some(_) if left >= 86_400 => some(left / 3600, "hour"),
        // ("How long until 2027?")
        None if date != today.succ_opt()? => return day.parse::<i32>().is_ok().then(|| format!("{}, Sir.", some((date - today).num_days(), "day"))),
        // (The last minute of the year.)
        _ if left < 60 => some(left, "second"),
        _ => crate::reminders::spoken_duration(left / 60 * 60),
    };
    Some(format!("{}, Sir.", crate::pim::capitalise(&long)))
}

/// "Where is it already 2027?", "where is New Year first?", "wo ist schon Neujahr?"
fn new_year_round(said: &str, now: DateTime<FixedOffset>) -> Option<String> {
    /// How far the clocks are ahead of Greenwich at the turn of the year, in minutes, the first to get there first.
    const CLOCKS: [(i64, &str); 35] = [
        (840, "Kiritimati in the Pacific"), (825, "Chatham Island"), (780, "Auckland"), (720, "Fiji"), (660, "Sydney"), (630, "Adelaide"), (600, "Brisbane"), (570, "Darwin"), (540, "Tokyo"), (480, "Beijing"),
        (420, "Bangkok"), (390, "Yangon"), (360, "Dhaka"), (345, "Kathmandu"), (330, "Delhi"), (300, "Karachi"), (270, "Kabul"), (240, "Dubai"), (210, "Tehran"), (180, "Moscow"),
        (120, "Athens"), (60, "Berlin"), (0, "London"), (-60, "the Azores"), (-120, "Nuuk in Greenland"), (-180, "Rio de Janeiro"), (-210, "Newfoundland"), (-240, "Halifax"), (-300, "New York"), (-360, "Chicago"),
        (-420, "Denver"), (-480, "Los Angeles"), (-540, "Anchorage"), (-600, "Honolulu"), (-660, "American Samoa"),
    ];
    static ASKED: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:where|who|(?:in )?(?:which|what) (?:countries|country|cities|city|places?)|wo|wer|(?:in )?welche[mnrs]? (?:länder|ländern|land|städte|städten|stadt))",
            r"(?: (?:is|it|has|have|gets?|to|enters?|celebrates?|starts?|begins?|begun|started|already|first|next|now|the|new|years?|year's|day|in|on|earth|world|ist|es|hat|haben|schon|bereits|jetzt|zuerst|als|erstes|nächstes|feiert|feiern|beginnt|begonnen|angefangen|das|neue|neues|jahr|neujahr|auf|der|welt|erde|20\d\d))+$",
        ))
    });
    static YEAR: LazyLock<Regex> = LazyLock::new(|| re(r"\b20\d\d\b"));
    if !ASKED.is_match(said) || !["already", "first", "next", "now", "schon", "bereits", "jetzt", "zuerst", "erstes", "nächstes"].iter().any(|word| said.split(' ').any(|w| w == *word)) {
        return None;
    }
    // (On New Year's Day it is still that day's midnight he asks about.)
    let year = if now.ordinal() == 1 { now.year() } else { now.year() + 1 };
    match YEAR.find(said) {
        Some(named) if named.as_str() != year.to_string() => return None,
        None if !["new year", "neue jahr", "neues jahr", "neujahr"].iter().any(|name| said.contains(name)) => return None,
        _ => {}
    }
    let midnight = NaiveDate::from_ymd_opt(year, 1, 1)?.and_time(NaiveTime::MIN).and_utc();
    let by_our_clock = |ahead: i64| {
        let at = (midnight - Duration::minutes(ahead)).with_timezone(now.offset());
        format!("{} at {}", on_by(at.date_naive(), now.naive_local()), at.format("%-H:%M"))
    };
    let there = CLOCKS.partition_point(|(ahead, _)| midnight - Duration::minutes(*ahead) <= now);
    let (first, name) = CLOCKS[0];
    if ["first", "zuerst", "erstes"].iter().any(|word| said.contains(word)) {
        return Some(format!("{name}, Sir: {} by our clock.", by_our_clock(first)));
    }
    let next = CLOCKS.get(there).map(|(ahead, name)| format!("Next is {name}, {} by our clock.", by_our_clock(*ahead)));
    Some(match (there, next) {
        (_, None) => "Everywhere by now, Sir.".to_string(),
        (0, _) => format!("Nowhere yet, Sir. {name} is first, {} by our clock.", by_our_clock(first)),
        (1, Some(next)) => format!("Only in {name}, Sir. {next}"),
        (n, Some(next)) => {
            let newest: Vec<String> = CLOCKS[n.saturating_sub(3)..n].iter().rev().map(|(_, name)| name.to_string()).collect();
            let east = if n > 3 { ", and east of them" } else { "" };
            format!("In {}{east}, Sir. {next}", crate::briefing::join_and(&newest))
        }
    })
}

/// A time of day in minutes. `Some(true)`: told by all 24 hours, `Some(false)`: by the half of the
/// day ("7 am", "noon"), None: neither is said ("half past three").
fn o_clock(said: &str) -> Option<(i64, Option<bool>)> {
    static TIME: LazyLock<Regex> = LazyLock::new(|| re(r"^at (\d{1,2})(?:[:.](\d{2}))? ?(?:(am|a\.m\.?|in the morning)|(pm|p\.m\.?|in the (?:afternoon|evening))|(uhr)|o'?clock)?$"));
    let said = match said.trim() {
        "midnight" | "mitternacht" => return Some((0, Some(false))),
        "noon" | "midday" | "mittag" => return Some((720, Some(false))),
        said => format!("at {said}"),
    };
    let said = crate::listening_lock::times_in_figures(&said, &["at"]).unwrap_or(said);
    let c = TIME.captures(&said)?;
    let (hour, minute) = (c[1].parse::<i64>().ok()?, c.get(2).map_or(Some(0), |m| m.as_str().parse::<i64>().ok())?);
    let (hour, told) = match (c.get(3), c.get(4)) {
        (Some(_), _) => (hour % 12, Some(false)),
        (_, Some(_)) => (hour % 12 + 12, Some(false)),
        _ => (hour, (c.get(5).is_some() || hour == 0 || hour > 12 || c[1].starts_with('0')).then_some(true)),
    };
    (hour < 24 && minute < 60).then_some((hour * 60 + minute, told))
}

/// How long "8 hours and 50 minutes", "2 hours 45 minutes", "anderthalb Stunden" is, in minutes.
fn minutes_in(words: &str) -> Option<i64> {
    static NO_AND: LazyLock<Regex> = LazyLock::new(|| re(r"\b(hours?|stunden?) (\d|[a-zäöüß]+ minute)"));
    let secs = crate::later::span_secs(words).or_else(|| crate::later::span_secs(&NO_AND.replace(words, "$1 and $2")))?;
    (secs % 60 == 0).then_some(secs / 60)
}

/// What o'clock it is so long before or after a time, and how long it is from one to another: "what
/// time is it in five hours?", "what is 2 hours 45 minutes before 7 am?", "how long is it from 9:40
/// to 13:15?", "a film starts at 20:15 and runs 142 minutes, when does it end?"
fn clock_sum(said: &str, now: NaiveTime) -> Option<String> {
    static FROM_NOW: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:what time (?:is it|is it going to be|will it be|was it|do we have)|what(?:'s| is| was| will be) the time|wie spät (?:ist|wird|war) es|wie ?viel uhr (?:ist|war|wird|haben wir)(?: es)?) (in |vor )?(.+?)( from now| ago)?$")
    });
    static FROM_A_TIME: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:what(?:'s| is| was| will be| time is it| time is| time will it be| time was it)|when is|was ist|wie spät ist es|wie ?viel uhr ist es|wann ist) (.+?) (after|past|later than|nach|before|prior to|vor) (.+)$")
    });
    static BETWEEN: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:how (?:long|much time|many hours|many minutes)(?: is it| is there| are there| is| are)?|wie (?:lange|viele? stunden|viele? minuten|viel zeit)(?: ist es| sind es| ist| sind| liegen| liegt)?) (?:from|between|von|zwischen) (.+?) (?:to|until|till|and|bis|und) (.+)$")
    });
    // "I slept from eleven to half past six, how many hours is that?", "how long do I work if I work from 9 to 17?"
    static SPENT: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:.+ (?:from|von) (.+?) (?:to|until|till|bis)(?: um)? (.+?)(?: (?:geschlafen|gearbeitet|gelernt|gespielt|trainiert|gewartet|telefoniert|wach|offen|geöffnet|unterwegs|weg|da|dort|schule|unterricht))?[,.;]? (?:how (?:long|much time|many hours)|wie (?:lange|viele? stunden))\b.{0,30}|(?:how (?:long|many hours)|wie (?:lange|viele? stunden)) .+ (?:from|von) (.+?) (?:to|until|till|bis)(?: um)? (.+))$")
    });
    // "If I go to bed at 11 and get up at 6, how long do I sleep?" (Two alarms or two appointments
    // are no stretch of time: it begins with one word of these and ends with another.)
    static FROM_BED: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"\b(?:bed|sleep|asleep|starts?|started|begins?|began|opens?|leaves?|left|departs?|bett|schlafen|ein|fange|fängt|beginn\w*|öffnet|fahre|fährt|gehe)\b.{0,16}? (?:at|um) (.+?)(?: ins bett| schlafen| to bed)?,? (?:and|und|then|dann)\b",
            r".*?\b(?:up|wake|woke|finish\w*|ends?|ended|closes?|arrives?|back|home|stehe|aufstehe|wache|aufwache|endet|schließt|fertig|zurück|ist|bin|komme|kommt)\b.{0,16}? (?:at|um) (.+?)(?: up| auf| an| zurück)?[,.;?]? *(?:(?:how (?:long|much time|many hours)|wie (?:lange|viele? stunden))\b.{0,40})?$"
        ))
    });
    static HOW_LONG: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:how (?:long|much time|many hours)|wie (?:lange|viele? stunden))\b"));
    let shown = |at: i64| format!("{:02}:{:02}", at.rem_euclid(1440) / 60, at.rem_euclid(60));
    let long = |minutes: i64| crate::reminders::spoken_duration(minutes * 60);
    let here = i64::from(now.num_seconds_from_midnight() / 60);
    if let Some(c) = FROM_NOW.captures(said) {
        let ago = matches!((c.get(1).map(|m| m.as_str()), c.get(3).map(|m| m.as_str())), (None, Some(" ago")) | (Some("vor "), None));
        let ahead = matches!((c.get(1).map(|m| m.as_str()), c.get(3).map(|m| m.as_str())), (None, Some(" from now")) | (Some("in "), None));
        if let Some(span) = minutes_in(&c[2]).filter(|_| ago || ahead) {
            let at = if ago { here - span } else { here + span };
            let day = match at.div_euclid(1440) {
                0 => "",
                1 => " tomorrow",
                -1 => " yesterday",
                _ => return None,
            };
            return Some(if ago { format!("{} ago it was {}{day}, Sir.", crate::pim::capitalise(&long(span)), shown(at)) } else { format!("In {} it is {}{day}, Sir.", long(span), shown(at)) });
        }
    }
    if let Some((c, span, (from, _))) = FROM_A_TIME.captures(said).and_then(|c| Some((minutes_in(&c[1])?, o_clock(&c[3])?)).map(|(span, at)| (c, span, at))) {
        let back = matches!(&c[2], "before" | "prior to" | "vor");
        let at = if back { from - span } else { from + span };
        let day = match at.div_euclid(1440) {
            0 => "",
            1 => " the next day",
            -1 => " the day before",
            _ => return None,
        };
        return Some(format!("{} {} {} is {}{day}, Sir.", crate::pim::capitalise(&long(span)), if back { "before" } else { "after" }, shown(from), shown(at)));
    }
    // ("How long does it take to count from 1 to 10?" tells no time of day.)
    static HOURS: LazyLock<Regex> = LazyLock::new(|| {
        re(r"\b(?:work\w*|slee?p\w*|slept|awake|away|(?:i|he|she) was|(?:we|they) were|ich war|wir waren|out|there|open|shift|school|class|lessons?|meeting|last\w*|busy|stay\w*|dr[io]v\w*|play\w*|train\w*|learn\w*|stud\w+|arbeite\w*|gearbeitet|schl[aä]f\w*|geschlafen|wach|offen|geöffnet|schule|unterricht|da|weg|dauert\w*|gedauert|gespielt|spiele|gelernt|lerne|gefahren|fahre|am|pm|uhr|noon|midnight|mittag|mitternacht)\b|\d:\d\d")
    });
    // (A second stretch, or a break in it: there is more to reckon than the two times.)
    static MORE: LazyLock<Regex> = LazyLock::new(|| {
        re(r"\b(?:from|von) .* (?:from|von) |\b(?:breaks?|pauses?|lunch|pausen?|mittags(?:pause|essen))\b|\b(?:how|wie)\b.*\b(?:with|without|minus|plus|less|mit|ohne|abzüglich)\b|\b(?:count(?:s|ed|ing)?|gezählt|zählen?|zählte?)\b")
    });
    let spent = || SPENT.captures(said).filter(|_| HOURS.is_match(said) && !MORE.is_match(said)).and_then(|c| Some((o_clock(c.get(1).or(c.get(3))?.as_str())?, o_clock(c.get(2).or(c.get(4))?.as_str())?)));
    let slept = || FROM_BED.captures(said).filter(|_| HOW_LONG.is_match(said) && !MORE.is_match(said)).and_then(|c| Some((o_clock(&c[1])?, o_clock(&c[2])?)));
    if let Some(((from, a), (to, b))) = BETWEEN.captures(said).and_then(|c| Some((o_clock(&c[1])?, o_clock(&c[2])?))).or_else(spent).or_else(slept) {
        // ("From 9 to 5" is the working day: of two times that say no half of the day the later one
        // is the next that comes. One in 24 hours speaks for both.)
        let day = if a == Some(true) || b == Some(true) || (a.is_some() && b.is_some()) { 1440 } else { 720 };
        let span = (to - from).rem_euclid(day);
        return Some(format!("{}, Sir.", crate::pim::capitalise(&long(if span == 0 { day } else { span }))));
    }
    // When something ends that starts at a time and takes so long, and when to begin for an end.
    static ASKS: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"\b(?:when|what time|wann|um wie ?viel uhr) (?:does|do|will|would|should|must|is|are|am|can|ist|sind|bin|soll|sollte|muss|kann|werde)\b.*?",
            r"\b(?:(ends?|finish|finished|over|done|ready|arrive|there|out|home|back|wake up|zu ende|fertig|aus|vorbei|da|dort|ankommen|zurück)|(?:starts?|begins?|leave|go|set off|put|turn on|losfahren|losgehen|los|fahren|gehen|anfangen|beginnen|aufbrechen))\b"
        ))
    });
    let end = ASKS.captures(said)?.get(1).is_some();
    let words: Vec<&str> = said.split(|c: char| c.is_whitespace() || c == ',').map(|word| word.trim_end_matches('.')).filter(|word| !word.is_empty()).collect();
    let part = |from: usize, to: usize| words[from..to].join(" ");
    let span_behind = |start: usize| (start..words.len()).flat_map(|from| (from + 2..=(from + 6).min(words.len())).rev().map(move |to| (from, to))).find_map(|(from, to)| Some((to, minutes_in(&part(from, to))?)));
    let (behind, span) = span_behind(0)?;
    // ("The drive takes 45 minutes and I need 15 to park": which of them count, he can't tell.)
    if span_behind(behind).is_some() {
        return None;
    }
    // ("It's 2 hours long and starts at 8": the 2 is no time of day.)
    // (Of two times of day, "I get up at 6 and work starts at 8", he can't tell which one counts.)
    let names_a_time = |i: usize| matches!(words[i], "at" | "by" | "um" | "bis" | "it's" | "its" | "ist") || words[i] == "is" && i > 0 && words[i - 1] == "it";
    let mut times = (0..words.len()).filter(|i| names_a_time(*i) && minutes_in(&part(i + 1, (i + 3).min(words.len()))).is_none()).filter_map(|i| (i + 2..=(i + 5).min(words.len())).rev().find_map(|to| o_clock(&part(i + 1, to))));
    let given = times.next();
    if times.any(|time| Some(time) != given) {
        return None;
    }
    // (An "at 8" that says no more is the next one there is. With no time at all it is now: "the
    // pizza needs twelve minutes, when is it ready?")
    let lasts = |word: &&str| matches!(*word, "now" | "jetzt" | "takes" | "take" | "needs" | "need" | "dauert" | "braucht" | "brauche");
    // (One gets up in the morning, whatever the time is now.)
    let early = |word: &&str| matches!(*word, "up" | "wake" | "aufstehen" | "stehe" | "wache" | "morning" | "tomorrow" | "morgen" | "school" | "schule");
    let at = match given {
        Some((at, None)) if at <= here && at + 720 > here && !words.iter().any(early) => at + 720,
        Some((at, _)) => at,
        None if end && words.iter().any(lasts) && !words.iter().any(|word| matches!(*word, "ago" | "vor")) => here,
        None => return None,
    };
    // ("I get up at half past six and need 40 minutes, when do I leave?": the way out begins there.)
    static FROM_THERE: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:get|gets|got|am|wake|wakes|woke) up (?:at|by) |\b(?:stehe?|wache?|aufstehe|aufwache) (?:ich )?um "));
    let to_bed = ["bed", "sleep", "bett", "schlaf"].iter().any(|word| said.contains(word));
    let ahead = end || !to_bed && FROM_THERE.is_match(said);
    Some(format!("At {}, Sir.", shown(if ahead { at + span } else { at - span })))
}

/// How many letters a word has, how often one of them stands in it, a word backwards, and what comes
/// after which in the alphabet. (A language model reads words in pieces and miscounts these.)
fn letters(said: &str) -> Option<String> {
    // ("In the clipboard" and "in my name" are no words he spells: an article only before "word".)
    const WORD: &str = r#"(?:(?:the |das |dem )?(?:word|name|wort|namen) )?["'“„]?([a-zäöüß-]{2,40})["'”“]?"#;
    static MANY: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^(?:how many letters (?:are(?: there)? in|does|has)|wie ?viele buchstaben hat) {WORD}(?: have| has| contain)?$")));
    static ALPHABET: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:how many letters (?:are(?: there)? in|does|has) the alphabet(?: have)?|wie ?viele buchstaben hat das alphabet)$"));
    static EACH: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(r#"^(?:how many ["'“]?([a-zäöüß])["'”]?(?:'?s)? (?:are(?: there)? in|does)|how (?:often|many times) (?:does|is|are) (?:the letter |there an? )?["'“]?([a-zäöüß])["'”]? (?:(?:appear|occur|come up|stand) )?in|wie ?viele ["'„]?([a-zäöüß])["'“]?s? (?:hat|sind in|stecken in)) {WORD}(?: have| has| contain)?$"#))
    });
    static BACK: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(r"^(?:(?:say|spell|write|what(?:'s| is)|how do you (?:say|spell|write)|sag|buchstabiere|was ist|wie schreibt man) {WORD}(?: spelled| written)? (?:backwards?|in reverse|reversed|rückwärts)|(?:reverse|turn around) the word {WORD})$"))
    });
    static NEXT: LazyLock<Regex> = LazyLock::new(|| re(r#"^(?:what|which)(?: letter)? (?:comes|is|stands|follows)(?: right| directly)?( after| before)? (?:the letter )?["'“]?([a-z])["'”]?(?: in the alphabet)?$"#));
    static NTH: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:what|which)(?:'s| is)?(?: the)? )?(\d{1,2})(?:st|nd|rd|th) letter (?:of|in) the alphabet$"));
    static PLACE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:what|which) (?:number|place|position) (?:is|has)(?: the letter)? ([a-z])(?: have)? in the alphabet$"));
    let cap = |letter: char| letter.to_uppercase().to_string();
    // ("Say that backwards", "how many letters does it have": nothing he could spell. "How many g
    // are in kg" asks for grams.)
    let spelt = |word: &str| !crate::focus::is_pronoun(word) && !crate::calc::is_unit(word);
    if ALPHABET.is_match(said) {
        return Some("The alphabet has 26 letters, Sir.".into());
    }
    // ("How many letters does Greek have?" asks for its alphabet.)
    if let Some(c) = MANY.captures(said).filter(|c| spelt(&c[1]) && crate::translate::language(&c[1]).is_none()) {
        return Some(format!("{} has {} letters, Sir.", crate::pim::capitalise(&c[1]), c[1].chars().filter(|c| c.is_alphabetic()).count()));
    }
    if let Some(c) = EACH.captures(said).filter(|c| spelt(&c[4])) {
        let letter = [1, 2, 3].iter().find_map(|k| c.get(*k))?.as_str().chars().next()?;
        let times = match c[4].chars().filter(|c| *c == letter).count() {
            0 => return Some(format!("There is no {} in {}, Sir.", cap(letter), &c[4])),
            1 => "once".to_string(),
            2 => "twice".to_string(),
            n => format!("{n} times"),
        };
        return Some(format!("The letter {} stands {times} in {}, Sir.", cap(letter), &c[4]));
    }
    if let Some(word) = BACK.captures(said).and_then(|c| Some(c.get(1).or(c.get(2))?.as_str().to_string())).filter(|word| !crate::focus::is_pronoun(word)) {
        return Some(format!("{} backwards is {}, Sir.", crate::pim::capitalise(&word), word.chars().rev().collect::<String>()));
    }
    let nth = |n: u32| (1..=26).contains(&n).then(|| char::from_u32('A' as u32 + n - 1)).flatten();
    if let Some(c) = NEXT.captures(said) {
        // ("What follows Q" has its "after" in the verb.)
        let after = match c.get(1).map(|way| way.as_str()) {
            Some(way) => way == " after",
            None if said.contains("follows") => true,
            None => return None,
        };
        let here = c[2].chars().next()? as u32 - 'a' as u32 + 1;
        let there = nth(if after { here + 1 } else { here - 1 });
        return Some(there.map_or_else(|| format!("Nothing, Sir. {} is the {} letter.", cap(c[2].chars().next().unwrap_or('a')), if after { "last" } else { "first" }), |letter| format!("{letter}, Sir.")));
    }
    if let Some(letter) = NTH.captures(&crate::calc::ordinal_digits(said)).and_then(|c| nth(c[1].parse().ok()?)) {
        return Some(format!("{letter}, Sir."));
    }
    let letter = PLACE.captures(said)?[1].chars().next()?;
    Some(format!("{} is number {}, Sir.", cap(letter), letter as u32 - 'a' as u32 + 1))
}

/// "Which is bigger, 9.9 or 9.11?", "is 0.4 more than 3/8?" (Told by the length of the figures by
/// many a language model.)
fn compared(said: &str) -> Option<String> {
    const MORE: &str = "bigger|larger|greater|higher|more|größer|höher|mehr";
    const LESS: &str = "smaller|less|lower|kleiner|weniger|niedriger";
    static WHICH: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^(?:(?:what|which)(?: number| one)?(?:'s| is|s)?|was ist|welche zahl ist|welche ist) (?:the |die )?(?:({MORE})|{LESS})(?: one| number| zahl)?[,:]? (.+?),? (?:or|oder) (.+)$")));
    static IS_IT: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^(?:is|ist) (.+?) (?:({MORE})|{LESS}) (?:than|als) (.+)$")));
    let value = |side: &str| -> Option<f64> {
        let side = side.trim();
        let whole = side.trim_end_matches("percent").trim_end_matches("prozent").trim_end_matches('%').trim();
        let value = match whole.split_once('/') {
            Some((top, bottom)) => top.trim().parse::<f64>().ok()? / bottom.trim().parse::<f64>().ok().filter(|n| *n != 0.)?,
            None => whole.parse().ok()?,
        };
        Some(if whole.len() < side.len() { value / 100. } else { value })
    };
    let asked = WHICH.captures(said);
    let (first, second, more) = match &asked {
        Some(c) => (c[2].to_string(), c[3].to_string(), c.get(1).is_some()),
        None => IS_IT.captures(said).map(|c| (c[1].to_string(), c[3].to_string(), c.get(2).is_some()))?,
    };
    let (a, b) = (value(&first)?, value(&second)?);
    if a == b {
        return Some(if asked.is_some() { "They are the same, Sir.".into() } else { "No, Sir. They are the same.".into() });
    }
    // (A fraction beside a decimal: what it comes to is said with it.)
    let named = |side: &str, value: f64| if side.contains('/') { format!("{side}, which is {},", format_number((value * 1e4).round() / 1e4)) } else { side.to_string() };
    let ((big, high), (small, low)) = if a > b { ((&first, a), (&second, b)) } else { ((&second, b), (&first, a)) };
    let line = if more { format!("{} is bigger than {}", named(big, high), named(small, low)) } else { format!("{} is smaller than {}", named(small, low), named(big, high)) };
    let line = line.trim_end_matches(',');
    let yes = (a > b) == more;
    Some(match asked {
        Some(_) => format!("{line}, Sir."),
        None if yes => format!("Yes, Sir. {line}."),
        None => format!("No, Sir. {} is {} than {}.", named(&first, a), if more { "smaller" } else { "bigger" }, named(&second, b).trim_end_matches(',')),
    })
}

fn sum(said: &str, today: NaiveDate) -> Option<String> {
    const N: &str = r"(-?\d+(?:\.\d+)?)";
    // (What the number counts: "250 euros", "60 minutes".)
    const OF: &str = r"( ?[€$£]| [a-zäöüß]+)?";
    static LEAD: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:what(?:'s| is| are|s)|how (?:much|many) (?:is|are)|calculate|compute|work out|was (?:ist|sind|macht|ergibt)|wie ?viel (?:ist|sind|macht)|berechne) )?(?:the |der |die |das )?"));
    static WAYS: LazyLock<[Regex; 17]> = LazyLock::new(|| {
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
            format!(r"^(?:an? |ein )?{N}(?: ?%| percent| prozent) (tip|trinkgeld|tax|sales tax|vat|mehrwertsteuer|steuern?|discount|rabatt) (?:on|for|of|auf|bei|für|von) {N}{OF}$"),
            r"^(?:how (?:much|tall|long|high|big) is |convert |change |turn |rechne )?(\d+) ?(?:feet|foot|ft|fuß|') ?(?:and )?(\d{1,2})(?: ?(?:inches|inch|in|zoll|''|\x22))? (?:in|to) (centimet\w+|cm|zentimeter\w*|met\w+|m)$".to_string(),
            format!(r"^(?:how tall is )?{N} ?(centimet\w+|cm|zentimeter\w*|met\w+|m)(?: tall)? (?:in|to) (?:feet|foot|ft)( and inches)?$"),
            r"^how old (?:is|are|am|was|would|will|were) (.+?)(?: in (\d{4}))?(?:,? (?:if|when) (?:i|he|she|they|you)(?:'m| am| was| is| were)?)? born in (\d{4})(?: be)?(?: in (\d{4}))?$".to_string(),
            format!(r"^(?:(?:how much (?:does|do|would|has|have) )?(?:each|everyone|everybody)(?: one| person| of us| of them)?(?: (?:pay|get|have to pay|owe))?,? (?:if|when) )?(\d+) (?:people|persons|friends|of us|personen|leute|freunde) (?:share|split|pay|teilen(?: sich)?) (?:a bill of |the bill of )?{N}{OF}(?:,? (?:how much|what|wie ?viel) [^\d%]{{1,40}})?$"),
            r"^(?:(prime factors of|prime factori[sz]ation of|factori[sz]e|primfaktoren von|primfaktorzerlegung von|faktorisiere)|(?:all )?(?:factors|divisors) of|(?:alle )?teiler von) (\d{1,12})$".to_string(),
            r"^(?:is |ist )?(\d{1,15}) (?:divisible by (\d{1,15})|durch (\d{1,15}) teilbar)$|^(?:remainder|rest) (?:of|when you divide|von|bei) (\d{1,15}) (?:divided by|by|durch|geteilt durch) (\d{1,15})$".to_string(),
        ]
        .map(|way| re(&way))
    });
    // ("A dozen times 4".)
    static DOZENS: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:(\d+) |an? |ein )?(?:dozens?|dutzend)\b"));
    let dozens = |text: &str| DOZENS.replace_all(text, |c: &regex::Captures| (c.get(1).map_or(1, |n| n.as_str().parse().unwrap_or(1)) * 12).to_string()).into_owned();
    // "How many centimetres is 6 foot 2?" is "6 foot 2 in centimetres".
    static TURNED: LazyLock<Regex> = LazyLock::new(|| re(r"^how many (centimet\w+|cm|met(?:er|re)s?) (?:is|are|are in|is in) (.*\d ?(?:feet|foot|ft)\b.*)$"));
    let said = TURNED.replace(said, "$2 in $1");
    let said = LEAD.replace(&said, "");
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
            let (percent, bill) = (figure(1)?, figure(3)?);
            let of = if text(4).is_empty() { " euros" } else { text(4) };
            Some(match text(2) {
                "discount" | "rabatt" => reduced(percent, bill, of),
                kind => {
                    let name = if matches!(kind, "tip" | "trinkgeld") { format!("A {} percent tip", format_number(percent)) } else { format!("{} percent tax", format_number(percent)) };
                    format!("{name} on {} is {}, Sir: {} in all.", amount(bill, of), amount(bill * percent / 100., of), amount(bill * (1. + percent / 100.), of))
                }
            })
        }
        11 => {
            let centimetres = (figure(1)? * 12. + figure(2).filter(|inches| *inches < 12.)?) * 2.54;
            let told = if text(3).starts_with('m') { format!("{:.2} metres", centimetres / 100.) } else { format!("{} centimetres", format_number((centimetres * 10.).round() / 10.)) };
            Some(format!("{} feet {} is {told}, Sir.", text(1), text(2)))
        }
        12 => {
            // (A height is told in both, a way in feet alone.)
            if text(3).is_empty() && !said.starts_with("how tall") {
                return None;
            }
            let metres = text(2).starts_with('m');
            let inches = figure(1)? / 2.54 * if metres { 100. } else { 1. };
            // (To half an inch, as heights are told; 5 feet 12 is 6 feet.)
            let inches = (inches * 2.).round() / 2.;
            Some(format!("{} {} is {} feet {}, Sir.", text(1), if metres { "metres" } else { "centimetres" }, (inches / 12.).floor(), format_number(inches % 12.)))
        }
        13 => {
            let year = [text(2), text(4)].iter().find_map(|year| year.parse::<i32>().ok());
            let turns = year.unwrap_or(today.year()) - text(3).parse::<i32>().ok()?;
            let you = text(1).starts_with("i ") || text(1) == "i";
            let when = year.filter(|year| *year != today.year()).map_or("this year".to_string(), |year| format!("in {year}"));
            let turn = if year.is_some_and(|year| year < today.year()) { "turned" } else if you { "turn" } else { "turns" };
            (0..=130).contains(&turns).then(|| format!("Born in {}, {} {turn} {turns} {when}, Sir.", text(3), if you { "you" } else { "one" }))
        }
        14 => {
            let (people, whole) = (figure(1).filter(|people| *people >= 1.)?, figure(2)?);
            let of = if text(3).is_empty() { " euros" } else { text(3) };
            Some(format!("{} between {people} people is {} each, Sir.", amount(whole, of), amount(whole / people, of)))
        }
        15 if text(1).is_empty() => {
            let n: u64 = text(2).parse().ok().filter(|n| *n >= 1)?;
            let low: Vec<u64> = (1..).take_while(|k| k * k <= n).filter(|k| n % k == 0).collect();
            let mut all: Vec<String> = low.iter().map(u64::to_string).collect();
            all.extend(low.iter().rev().filter(|k| *k * *k != n).map(|k| (n / k).to_string()));
            let last = all.pop()?;
            Some(match all.len() {
                0 => "1 has no divisor but itself, Sir.".into(),
                1..=23 => format!("{n} can be divided by {} and {last}, Sir.", all.join(", ")),
                more => format!("{n} has {} divisors, Sir.", more + 1),
            })
        }
        16 => {
            let number = |k: usize| text(k).parse::<u64>().ok();
            let (n, by) = (number(1).or(number(4))?, number(2).or(number(3)).or(number(5)).filter(|by| *by > 0)?);
            let (times, rest) = (n / by, n % by);
            Some(match (text(1).is_empty(), rest) {
                (true, _) => format!("{rest}, Sir. {by} goes into {n} {times} times."),
                (_, 0) => format!("Yes, Sir. {n} is {by} times {times}."),
                _ => format!("No, Sir. {n} divided by {by} leaves {rest}."),
            })
        }
        _ => {
            let mut rest: u64 = text(2).parse().ok().filter(|n| *n >= 2)?;
            let n = rest;
            let mut factors = Vec::new();
            while let Some(by) = (2..).take_while(|k| k * k <= rest).find(|k| rest % k == 0) {
                factors.push(by.to_string());
                rest /= by;
            }
            factors.push(rest.to_string());
            Some(if factors.len() == 1 { format!("{n} is a prime number itself, Sir.") } else { format!("{n} is {}, Sir.", factors.join(" times ")) })
        }
    }
}

fn reduced(percent: f64, price: f64, of: &str) -> String {
    format!("{} with {} percent off is {}, Sir: {} less.", amount(price, of), format_number(percent), amount(price * (1. - percent / 100.), of), amount(price * percent / 100., of))
}

/// "A shirt costs 40 euros and is 30 percent off, what does it cost?", in any order of its parts.
pub(crate) fn discounted(text: &str) -> Option<String> {
    static ASKS: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:how much|what|was|wie ?viel)\b.*\b(?:costs?|pay|price|is|now|left|kostet|gekostet|zahle|preis)\b"));
    static LESS: LazyLock<Regex> = LazyLock::new(|| re(r"\b(\d+(?:\.\d+)?) ?(?:%|percent|prozent) (?:off|discount|cheaper|reduced|reduction|less|rabatt|reduziert|günstiger|billiger)\b"));
    static PRICE: LazyLock<Regex> = LazyLock::new(|| re(r"([€$£]) ?(\d+(?:\.\d+)?)|\b(\d+(?:\.\d+)?)( ?[€$£]| (?:euros?|dollars?|bucks|pounds?)\b)"));
    let lower = text.trim().to_lowercase();
    let said = as_digits(&fix_commas(&lower, in_german(&lower)));
    // "It is 30 percent off and now costs 42 euros, what did it cost before?" (The question begins
    // at its last word that asks: "it was 60 euros before …, what do I pay?" asks for the new one.)
    static WORD: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:how much|what|was|wie ?viel)\b"));
    const OLD: &str = r"(?:before|originally|original|(?:full|regular|old|normal|usual|list) price|normally|usually|used to (?:cost|be)|vorher|davor|ursprünglich\w*|normalerweise|(?:regulär|alt|normal)e[rn]? preis)";
    static BEFORE: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"\b{OLD}\b")));
    // ("Originally 80 euros", "the full price of 50 euros", "60 euros before": the old price is given.)
    static GIVEN: LazyLock<Regex> = LazyLock::new(|| {
        let price = r"(?:[€$£] ?\d+(?:\.\d+)?|\d+(?:\.\d+)? ?(?:[€$£]|euros?|dollars?|bucks|pounds?))";
        re(&format!(r"\b{OLD}(?: price| preis)?(?: (?:was|is|of|at|costs?|war|ist|von|kostete?t?))? {price}|{price} {OLD}\b"))
    });
    static PERCENT: LazyLock<Regex> = LazyLock::new(|| re(r"%|\b(?:percent|prozent)\b"));
    // (What was paid or saved, and what it costs now, is told of the price after it.)
    static AFTER: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:without|paid|(?:now|only) costs|sav(?:e|ed|ing)|ohne|bezahlt|gezahlt|gespart|spare|(?:jetzt|nur noch) kostet|kostet (?:jetzt|nur noch))\b"));
    let before = WORD.find_iter(&said).last().is_some_and(|m| BEFORE.is_match(&said[m.start()..])) && !GIVEN.is_match(&said);
    // (… nor "20 percent off 80 euros and another 10 percent".)
    if (!before && AFTER.is_match(&said)) || PERCENT.find_iter(&said).count() > 1 {
        return None;
    }
    let (mut less, mut price) = (LESS.captures_iter(&said), PRICE.captures_iter(&said));
    let (Some(off), None, Some(cost), None) = (less.next(), less.next(), price.next(), price.next()) else { return None };
    let bill: f64 = cost.get(2).or(cost.get(3))?.as_str().parse().ok()?;
    let of = match cost.get(1).or(cost.get(4))?.as_str().trim() {
        "€" | "euro" | "euros" => " euros",
        "£" | "pound" | "pounds" => " pounds",
        _ => " dollars",
    };
    let percent: f64 = ASKS.is_match(&said).then(|| off[1].parse().ok()).flatten().filter(|percent| *percent <= 100.)?;
    if before {
        return (percent < 100.).then(|| format!("{} before, Sir: {} percent off makes it {}.", amount(bill / (1. - percent / 100.), of), crate::calc::format_number(percent), amount(bill, of)));
    }
    Some(reduced(percent, bill, of))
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
    ("New Year's Day", &["new years day", "new years", "new year", "neujahr"], Day::On(1, 1)),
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

/// Midnight on an eve is the end of it: "New Year's Eve at midnight" is the turn of the year.
fn is_eve(name: &str) -> bool {
    let name = name.trim_end_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    ["eve", "silvester", "heiligabend"].iter().any(|eve| name.ends_with(eve))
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
    let german = crate::calc::in_german(text) || ["erinner", "weck"].iter().any(|order| text.to_lowercase().starts_with(order));
    // ("Was habe ich an Weihnachten gehört?")
    let done = words.last().map(|word| plain(word)).is_some_and(|last| (last.starts_with("ge") || last.starts_with("ange")) && last.ends_with('t') && last != "geplant");
    let past = words.iter().any(|word| match plain(word).as_str() {
        "did" | "was" | "were" | "had" => !german,
        "have" => !german && words.iter().any(|w| matches!(plain(w).as_str(), "heard" | "listened" | "played" | "done" | "been" | "spent" | "watched" | "seen" | "eaten" | "slept")),
        "war" | "waren" | "hatte" | "hatten" => german,
        "habe" | "hab" | "haben" => german && done,
        _ => false,
    });
    // ("Next year at Easter", "at Christmas last year": which one he means.)
    let of_a_year = |at: usize| match (plain(words.get(at)?).as_str(), plain(words.get(at + 1)?).as_str()) {
        ("next" | "nächstes" | "nächsten", "year" | "jahr" | "jahres") => Some(1),
        ("this" | "dieses" | "diesen", "year" | "jahr" | "jahres") => Some(0),
        ("last" | "letztes" | "letzten", "year" | "jahr" | "jahres") => Some(-1),
        _ => None,
    };
    (0..words.len()).find_map(|at| {
        let before = at.checked_sub(1).map_or(String::new(), |k| plain(words[k]));
        // ("An alarm for New Year's Day" names the day; "a present for Christmas" does not.)
        let for_a_day = " alarm wecker weather wetter forecast vorhersage schedule plan plans planned pläne geplant calendar anything something reminder meeting appointment termin ".contains(&format!(" {before} "));
        let german = match plain(words[at]).as_str() {
            "on" | "at" | "over" if !matches!(before.as_str(), "put" | "turn" | "switch") => false,
            // ("Next Christmas", with no word before it that belongs to a day.)
            // ("Play next Halloween": a song, after this one.)
            "next" if !matches!(before.as_str(), "on" | "at" | "over" | "the" | "play") => false,
            "nächstes" | "nächste" | "nächsten" if german && !matches!(before.as_str(), "an" | "am" | "zu") => true,
            // ("An Easter egg" has an article, "an Ostern" a day.)
            "an" | "zu" if german => true,
            "for" if for_a_day => false,
            "für" if for_a_day => true,
            _ => return None,
        };
        let from = at + 1 + usize::from(words.get(at + 1).is_some_and(|word| plain(word) == "the"));
        let year_before = at.checked_sub(2).and_then(of_a_year);
        let (to, behind, date) = (from + 1..=(from + 5).min(words.len())).rev().filter(|to| !matches!(plain(words[to - 1]).as_str(), "the" | "of" | "on" | "am" | "der" | "die" | "das" | "den" | "dem" | "")).find_map(|to| {
            let name = words[from..to].join(" ");
            let name = name.trim_matches(|c: char| !c.is_alphanumeric());
            let year_behind = of_a_year(to);
            if let Some(by) = year_before.or(year_behind) {
                return feast(name, today.year() + by).map(|(_, date)| (to, if year_behind.is_some() { to + 2 } else { to }, date));
            }
            let dates = (today.year() - 1..=today.year() + 1).filter_map(|year| feast(name, year)).map(|(_, date)| date);
            if past { dates.filter(|date| *date <= today).last() } else { dates.into_iter().find(|date| *date >= today) }.map(|date| (to, to, date))
        })?;
        let last = words[to - 1];
        let midnight = |word: &str| matches!(word, "midnight" | "mitternacht");
        let date = if is_eve(last) && (midnight(&before) || words.get(to + 1).is_some_and(|word| midnight(&plain(word)))) { date.succ_opt()? } else { date };
        let tail = &last[last.trim_end_matches(|c: char| !c.is_alphanumeric()).len()..];
        if tail.is_empty() && words.get(to).is_some_and(|next| THINGS.contains(&format!(" {} ", plain(next)))) {
            return None;
        }
        let day = format!("{} {}", date.format("%B"), crate::briefing::ordinal(date.day()));
        // (The weather "on March 28th" is the last one's: too far ahead is said to be so.)
        let weather = ["weather", "forecast", "snow", "rain", "sun", "temperature", "wetter", "schnei", "regne"].iter().any(|word| text.to_lowercase().contains(word));
        let year = if !(weather && date.year() > today.year()) && crate::pim::parse_day(&day, today) == Some(date) { String::new() } else { format!(" {}", date.year()) };
        let day = format!("{} {day}{year}{tail}", if german { "am" } else { "on" });
        Some([&words[..if year_before.is_some() { at - 2 } else { at }], &[day.as_str()], &words[behind..]].concat().join(" "))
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

const SEASONS: [(&str, &[&str]); 4] = [
    ("Spring", &["spring", "springtime", "frühling", "der frühling", "frühjahr", "das frühjahr"]), ("Summer", &["summer", "sommer", "der sommer"]), ("Autumn", &["autumn", "fall", "herbst", "der herbst"]),
    ("Winter", &["winter", "der winter"]),
];

/// The next day on which a season begins, by its name.
pub(crate) fn season_begins(name: &str, today: NaiveDate) -> Option<NaiveDate> {
    let quarter = SEASONS.iter().position(|(_, names)| names.contains(&name.trim()))?;
    (today.year()..=today.year() + 1).filter_map(|year| season(year, quarter)).find(|date| *date >= today)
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
    on_by(date, crate::pim::clock_on(today))
}

fn on_by(date: NaiveDate, now: chrono::NaiveDateTime) -> String {
    let today = now.date();
    match (date - today).num_days() {
        0 => "today".to_string(),
        // (By night tomorrow is the day that comes: "No, Sir. The next one is New Year's Day, tomorrow".)
        1 if crate::pim::is_tomorrow(date, now) => "tomorrow".to_string(),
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
    let day = crate::pim::parse_day(&c[1], today)?;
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
            r"^(?:(?:what|which|welcher|welches|welchen) (day,? month,? and year|month and year|month|year|quarter|monat|jahr|quartal)(?: is it| is this| is today| are we in| do we have| ist es| ist das| ist heute| haben wir)",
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
            "quarter" | "quartal" => format!("The {} quarter, Sir.", ["first", "second", "third", "fourth"][today.month0() as usize / 3]),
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
    // (By the calendar: the units' year has 365.25 days and 52.179 weeks.)
    static A_YEAR: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:how many (days|weeks) (?:are(?: there)? in|does|has) (?:a|one|the) year(?: have)?|wie ?viele (tage|wochen) hat (?:ein|das) jahr)$"));
    if let Some(c) = A_YEAR.captures(said) {
        let days = matches!(c.get(1).or(c.get(2))?.as_str(), "days" | "tage");
        return Some(if days { "365, Sir, and 366 in a leap year.".into() } else { "52 weeks and a day, Sir.".into() });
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
    let when = on(date, today);
    let weekday = if !when.starts_with("on ") && ["day", "tag"].iter().any(|day| said.split(' ').any(|word| word.ends_with(day))) { format!(", a {}", date.format("%A")) } else { String::new() };
    Some(format!("{name} {} {when}{weekday}, Sir.", if date < today { "was" } else { "is" }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_new_year_goes_round_the_world() {
        let at = |said: &str| DateTime::parse_from_rfc3339(said).unwrap();
        for (now, said, told) in [
            ("2026-12-29T03:00:00+01:00", "where is it already 2027", "Nowhere yet, Sir. Kiritimati in the Pacific is first, on Thursday, the 31st of December at 11:00 by our clock."),
            ("2026-12-31T11:05:00+01:00", "where is it already 2027", "Only in Kiritimati in the Pacific, Sir. Next is Chatham Island, today at 11:15 by our clock."),
            ("2026-12-31T16:30:00+01:00", "where is it already the new year", "In Tokyo, Darwin and Brisbane, and east of them, Sir. Next is Beijing, today at 17:00 by our clock."),
            ("2026-12-31T16:30:00+01:00", "wo ist schon neujahr", "In Tokyo, Darwin and Brisbane, and east of them, Sir. Next is Beijing, today at 17:00 by our clock."),
            ("2026-12-31T23:59:00+01:00", "where is new year next", "In Athens, Moscow and Tehran, and east of them, Sir. Next is Berlin, tomorrow at 0:00 by our clock."),
            ("2027-01-01T00:10:00+01:00", "which country is it already 2027 in", "In Berlin, Athens and Moscow, and east of them, Sir. Next is London, today at 1:00 by our clock."),
            ("2027-01-01T18:00:00+01:00", "where is it already 2027", "Everywhere by now, Sir."),
            ("2026-12-29T03:00:00+01:00", "who celebrates new year first", "Kiritimati in the Pacific, Sir: on Thursday, the 31st of December at 11:00 by our clock."),
            ("2026-12-31T20:00:00-05:00", "where is it already 2027", "In the Azores, London and Berlin, and east of them, Sir. Next is Nuuk in Greenland, today at 21:00 by our clock."),
        ] {
            assert_eq!(new_year_round(said, at(now)).as_deref(), Some(told), "{now} {said}");
        }
        for other in ["where is it", "where is it 2027", "where is new year", "where is it already 2031", "who is first", "where is the new year's party", "where was i on new year now", "who has the new car already"] {
            assert_eq!(new_year_round(other, at("2026-12-31T16:30:00+01:00")), None, "{other}");
        }
    }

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
            ("How tall is 180 cm in feet?", "180 centimetres is 5 feet 11, Sir."),
            ("How many cm is 6 foot 2?", "6 feet 2 is 188 centimetres, Sir."),
            ("How many is two dozen?", "That is 24, Sir."),
            ("How old is someone born in 1990?", "Born in 1990, one turns 36 this year, Sir."),
            ("How old am I if I was born in 2009?", "Born in 2009, you turn 17 this year, Sir."),
            ("How old will I be in 2040 if I was born in 2009?", "Born in 2009, you turn 31 in 2040, Sir."),
            ("How old was someone in 1969 born in 1930?", "Born in 1930, one turned 39 in 1969, Sir."),
            ("How much is each if five people share 112 euros?", "112 euros between 5 people is 22.40 euros each, Sir."),
            ("Three friends split a bill of 45 euros, how much does each pay?", "45 euros between 3 people is 15 euros each, Sir."),
            ("What's 19 percent tax on 80 euros?", "19 percent tax on 80 euros is 15.20 euros, Sir: 95.20 euros in all."),
            ("What is a 30 percent discount on 40 euros?", "40 euros with 30 percent off is 28 euros, Sir: 12 euros less."),
            ("What are the prime factors of 84?", "84 is 2 times 2 times 3 times 7, Sir."),
            ("Primfaktorzerlegung von 97", "97 is a prime number itself, Sir."),
            ("What are the factors of 12?", "12 can be divided by 1, 2, 3, 4, 6 and 12, Sir."),
            ("Teiler von 49", "49 can be divided by 1, 7 and 49, Sir."),
            ("Is 84 divisible by 7?", "Yes, Sir. 84 is 7 times 12."),
            ("Ist 85 durch 7 teilbar?", "No, Sir. 85 divided by 7 leaves 1."),
            ("What's the remainder of 17 divided by 5?", "2, Sir. 5 goes into 17 3 times."),
            ("How many letters are in the alphabet?", "The alphabet has 26 letters, Sir."),
            ("Which is bigger, 9.9 or 9.11?", "9.9 is bigger than 9.11, Sir."),
            ("What is bigger 3/8 or 0.4", "0.4 is bigger than 3/8, which is 0.375, Sir."),
            ("Which number is smaller, 0.5 or 5 percent?", "5 percent is smaller than 0.5, Sir."),
            ("Is 9.11 bigger than 9.9?", "No, Sir. 9.11 is smaller than 9.9."),
            ("Ist 0,4 größer als 3/8?", "Yes, Sir. 0.4 is bigger than 3/8, which is 0.375."),
            ("How many letters are in the word banana?", "Banana has 6 letters, Sir."),
            ("Wie viele Buchstaben hat Donaudampfschiff?", "Donaudampfschiff has 16 letters, Sir."),
            ("How many r's are in strawberry?", "The letter R stands 3 times in strawberry, Sir."),
            ("How many times does the letter s appear in Mississippi?", "The letter S stands 4 times in mississippi, Sir."),
            ("How many z are in banana?", "There is no Z in banana, Sir."),
            ("Reverse the word lemon.", "Lemon backwards is nomel, Sir."),
            ("Spell lemon backwards", "Lemon backwards is nomel, Sir."),
            ("What comes after Q in the alphabet?", "R, Sir."),
            ("Which letter comes before the letter K?", "J, Sir."),
            ("What's the tenth letter of the alphabet?", "J, Sir."),
            ("What number is P in the alphabet?", "P is number 16, Sir."),
            ("What quarter are we in?", "The fourth quarter, Sir."),
        ] {
            assert_eq!(answer(said, day(2026, 12, 25)).as_deref(), Some(told), "{said}");
        }
        for clock in ["How long until midnight?", "how many hours till 6 pm", "Wie lange noch bis 18 Uhr?"] {
            let line = answer(clock, NaiveDate::from_ymd_opt(2026, 12, 25).unwrap()).unwrap_or_else(|| panic!("{clock}"));
            assert!(line.ends_with(", Sir.") && line.contains(['h', 'm']), "{line}");
        }
        assert_eq!(until_the_clock("how long until dinner"), None);
        let at = |text: &str| chrono::NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M:%S").unwrap();
        for (now, said, told) in [
            ("2026-12-31 23:52:00", "How long until New Year?", Some("8 minutes, Sir.")),
            ("2026-12-31 23:59:30", "How long until 2027?", Some("30 seconds, Sir.")),
            ("2026-12-29 15:00:00", "How long until 2027?", Some("3 days, Sir.")),
            ("2026-12-31 18:30:00", "How long is it until the new year?", Some("5 hours and 30 minutes, Sir.")),
            ("2026-12-31 18:30:00", "Wie lange noch bis Neujahr?", Some("5 hours and 30 minutes, Sir.")),
            ("2026-12-31 18:30:00", "How many seconds until midnight?", Some("19800 seconds, Sir.")),
            ("2026-12-31 18:30:00", "How many minutes until New Year?", Some("330 minutes, Sir.")),
            ("2026-12-30 15:00:00", "How many hours until New Year's Day?", Some("33 hours, Sir.")),
            ("2026-12-30 15:00:00", "How many hours until Friday?", Some("33 hours, Sir.")),
            ("2026-12-30 15:00:00", "Wie viele Stunden sind es noch bis Silvester?", Some("9 hours, Sir.")),
            ("2026-12-31 22:00:00", "How long until tomorrow?", Some("2 hours, Sir.")),
            // ("Wie lange noch bis Neujahr?" comes here as this one.)
            ("2026-12-31 20:10:00", "wie viele tage sind es noch bis neujahr", Some("3 hours and 50 minutes, Sir.")),
            ("2026-12-31 18:30:00", "Wie viele Stunden sind es noch bis Silvester?", Some("That is today, Sir.")),
            ("2026-12-31 18:30:00", "How many hours until Thursday?", Some("That is today, Sir.")),
            // (Days ahead, they are counted as days, and an hour of the day by the clock.)
            ("2026-12-30 15:00:00", "How long until New Year?", None),
            ("2026-12-30 15:00:00", "How many days until New Year?", None),
            ("2026-12-31 18:30:00", "How long until Christmas?", None),
            ("2026-12-31 18:30:00", "How many hours until 8?", None),
            ("2026-12-31 18:30:00", "How many hours until dinner?", None),
            ("2026-12-31 20:10:00", "How long until New Year in Sydney?", None),
            ("2026-12-31 20:10:00", "How many hours until New Year in New York?", None),
            ("2026-12-30 15:00:00", "How many hours until Friday at 6 pm?", Some("51 hours, Sir.")),
            ("2026-12-30 15:00:00", "How many minutes until Friday evening?", None),
        ] {
            assert_eq!(until_the_day(said, at(now)).as_deref(), told, "{now} {said}");
        }
        let early = NaiveTime::from_hms_opt(6, 40, 20).unwrap();
        for (said, told) in [
            ("what time is it in five hours", "In 5 hours it is 11:40, Sir."),
            ("what time will it be in an hour and a half", "In 1 hour and 30 minutes it is 08:10, Sir."),
            ("what time was it three hours ago", "3 hours ago it was 03:40, Sir."),
            ("what time was it eight hours ago", "8 hours ago it was 22:40 yesterday, Sir."),
            ("wie spät ist es in zwanzig minuten", "In 20 minutes it is 07:00, Sir."),
            ("wie spät war es vor zwei stunden", "2 hours ago it was 04:40, Sir."),
            ("what is 8 hours and 50 minutes after 14:45", "8 hours and 50 minutes after 14:45 is 23:35, Sir."),
            ("what's 2 hours 45 minutes before 7 am", "2 hours and 45 minutes before 07:00 is 04:15, Sir."),
            ("what is ten hours after half past three", "10 hours after 03:30 is 13:30, Sir."),
            ("what is two hours after 11 pm", "2 hours after 23:00 is 01:00 the next day, Sir."),
            ("how long is it from 9:40 to 13:15", "3 hours and 35 minutes, Sir."),
            ("how many hours are between 9 am and 5:30 pm", "8 hours and 30 minutes, Sir."),
            ("how long is it from 9 to 5", "8 hours, Sir."),
            ("how long is it from 8 to 22", "14 hours, Sir."),
            ("how long is it from 10 pm to 6 am", "8 hours, Sir."),
            ("wie lange ist es von 8 uhr bis 17 uhr", "9 hours, Sir."),
            ("if a film starts at 20:15 and runs 142 minutes when does it end", "At 22:37, Sir."),
            ("when does the film end that starts at 20:15 and runs for two hours and ten minutes", "At 22:25, Sir."),
            ("when do i have to leave to be there at 8 if it takes 45 minutes", "At 07:15, Sir."),
            ("if i leave now and it takes 35 minutes, when will i be there", "At 07:15, Sir."),
            ("the pizza needs twelve minutes, when is it ready", "At 06:52, Sir."),
            ("it's 2 hours long and starts at 8 pm, when does it end", "At 22:00, Sir."),
            ("der film ist 2 stunden lang und fängt um 20 uhr an, wann ist er aus", "At 22:00, Sir."),
            ("i slept from eleven to half past six. how many hours is that", "7 hours and 30 minutes, Sir."),
            ("ich habe von elf bis halb sieben geschlafen. wie viele stunden sind das", "7 hours and 30 minutes, Sir."),
            ("i was at max's place from two to quarter to six. how long was that", "3 hours and 45 minutes, Sir."),
            ("es ist 19:45 und der film dauert 2 stunden. wann ist er aus", "At 21:45, Sir."),
            ("how long do i work if i work from 9 to 17:30", "8 hours and 30 minutes, Sir."),
            ("if i go to bed at 11 and get up at 6 how long do i sleep", "7 hours, Sir."),
            ("i get up at half past six and need 40 minutes. when do i leave", "At 07:10, Sir."),
            ("ich stehe um 6:30 auf und brauche 40 minuten, wann muss ich los", "At 07:10, Sir."),
            ("school starts at 8 and i need 40 minutes, when must i leave", "At 07:20, Sir."),
            ("when do i have to go to bed if i get up at 6 and need 8 hours of sleep", "At 22:00, Sir."),
            ("i work at the counter from 9 to 5, how long is that", "8 hours, Sir."),
            ("how long do i sleep if i go to bed at 23:30 and get up at quarter past six", "6 hours and 45 minutes, Sir."),
            ("school starts at 7:50 and ends at 13:00. how long is that", "5 hours and 10 minutes, Sir."),
            ("ich gehe um 22:30 ins bett und stehe um 6 auf, wie lange schlafe ich", "7 hours and 30 minutes, Sir."),
            ("wann muss ich losfahren, wenn ich um 8 uhr da sein muss und es 45 minuten dauert", "At 07:15, Sir."),
        ] {
            assert_eq!(clock_sum(said, early).as_deref(), Some(told), "{said}");
        }
        for other in ["i have to be at work at 8, i get up at 6 and the drive takes 30 minutes, when do i leave", "i work from 9 to 12 and from 13 to 17, how long do i work", "i work from 9 to 17, how many hours is that with a 1 hour break", "i work from 9 to 17, how long is that without lunch", "what time is it in tokyo", "what time is it in london", "how long is it from berlin to hamburg", "what is the day after tomorrow", "what happened after 1945", "when does the bus leave", "remind me at 8 to leave in 20 minutes",
            "how long does it take to count from 1 to 10", "when do i have to leave to be there at 8 if the drive takes 45 minutes and i need 15 minutes to park", "wake me at 7 and at 7:15, how long can i sleep", "i have a meeting at 3 and call max at 5, how long is the film", "he left at 5 and came back at 3 percent, how long did it last",
            "when will the download be done that takes 20 minutes and started 5 minutes ago", "how long do i drive from berlin to hamburg", "when is dinner ready", "what's before 7", "how long is the film from 1999", "what time is it", "when does the shop close at 8"] {
            assert_eq!(clock_sum(other, early), None, "{other}");
        }
        // An "at 8" in the afternoon is this evening's.
        let later = NaiveTime::from_hms_opt(14, 0, 0).unwrap();
        assert_eq!(clock_sum("when do i have to leave to be there at 8 if it takes 45 minutes", later).as_deref(), Some("At 19:15, Sir."));
        assert_eq!(clock_sum("a film starts at 20:15 and runs 142 minutes, when does it end", later).as_deref(), Some("At 22:37, Sir."));
        assert_eq!(clock_sum("when do i have to get up if i leave at seven and need 45 minutes", later).as_deref(), Some("At 06:15, Sir."));
        for (said, told) in [
            ("A shirt costs 40 euros and is 30 percent off, what does it cost?", "40 euros with 30 percent off is 28 euros, Sir: 12 euros less."),
            ("How much do I pay for a game that costs $60 with 25% off?", "60 dollars with 25 percent off is 45 dollars, Sir: 15 dollars less."),
        ] {
            assert_eq!(discounted(said).as_deref(), Some(told), "{said}");
        }
        assert_eq!(discounted("The game is 30 percent off and costs 40 euros."), None);
        for (said, told) in [
            ("A game is 30 percent off and now costs 42 euros, what did it cost before?", "60 euros before, Sir: 30 percent off makes it 42 euros."),
            ("I got 20 percent off and paid 40 euros. What was the original price?", "50 euros before, Sir: 20 percent off makes it 40 euros."),
            ("It was 60 euros before and is 25 percent off now. What do I pay?", "60 euros with 25 percent off is 45 euros, Sir: 15 euros less."),
            ("How much is a jacket that was originally 80 euros with 25 percent off?", "80 euros with 25 percent off is 60 euros, Sir: 20 euros less."),
            ("What is 25 percent off the original price of 80 euros?", "80 euros with 25 percent off is 60 euros, Sir: 20 euros less."),
            ("What do I pay with 20 percent off if the full price is €50?", "50 euros with 20 percent off is 40 euros, Sir: 10 euros less."),
            ("It costs 42 euros after 30 percent off, what was the regular price?", "60 euros before, Sir: 30 percent off makes it 42 euros."),
            ("What did it cost before if I paid 42 euros with 30 percent off?", "60 euros before, Sir: 30 percent off makes it 42 euros."),
        ] {
            assert_eq!(discounted(said).as_deref(), Some(told), "{said}");
        }
        assert_eq!(discounted("What is 20 percent off 80 euros and another 10 percent?"), None);
        assert_eq!(answer("4 people split 80 euros, how much is it each with a 10 percent tip?", day(2026, 12, 25)), None);
        assert_eq!(discounted("I paid 40 euros with 20 percent off, how much did I save now?"), None);
        assert_eq!(discounted("I got 20 percent off and paid 40 euros, what was the price?"), None);
        for other in ["How many characters does Overwatch have?", "How many letters does Greek have?", "say it backwards", "spell that backwards", "how many characters are in the clipboard", "how many letters does it have", "how many letters are in my name", "how many g are in kg", "how many s are in minutes", "go backwards", "play it backwards", "how many letters did I get", "how many are in the box", "what comes after this song", "what comes next", "which is better, a cat or a dog", "Is it more than that?", "Is Discord louder than the game?", "half an hour", "What's half of my playlist?", "double click", "How old is the Eiffel Tower?", "take 5", "What's the average height of a man?", "add milk to the list", "What's the total?", "divide the screen", "Is 5 enough?"] {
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
        let (today, now) = (chrono::Local::now().date_naive(), chrono::Local::now().naive_local());
        assert_eq!(super::on(today.succ_opt().unwrap(), today) == "tomorrow", crate::pim::is_tomorrow(today.succ_opt().unwrap(), now));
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
            ("Remind me on New Year's Eve at midnight to call Max", Some("Remind me on January 1st at midnight to call Max")),
            ("Remind me at midnight on New Year's Eve to call Max", Some("Remind me at midnight on January 1st to call Max")),
            ("Erinnere mich an Silvester um Mitternacht an Max", Some("Erinnere mich am January 1st um Mitternacht an Max")),
            ("Remind me on New Year's Day at midnight to call Max", Some("Remind me on January 1st at midnight to call Max")),
            ("Will it snow at Christmas?", Some("Will it snow on December 25th?")),
            ("What will the weather be at Easter?", Some("What will the weather be on March 28th 2027?")),
            ("Remind me next year at Easter to hide the eggs", Some("Remind me on March 28th to hide the eggs")),
            ("Remind me at Easter next year to hide the eggs", Some("Remind me on March 28th to hide the eggs")),
            ("Remind me next Easter to hide the eggs", Some("Remind me on March 28th to hide the eggs")),
            ("Erinnere mich an Ostern daran, Oma anzurufen", Some("Erinnere mich am March 28th daran, Oma anzurufen")),
            ("Was habe ich an Heiligabend gehört?", Some("Was habe ich am December 24th gehört?")),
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
            ("How many days are in a year?", "365, Sir, and 366 in a leap year."),
            ("Wie viele Wochen hat ein Jahr?", "52 weeks and a day, Sir."),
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
