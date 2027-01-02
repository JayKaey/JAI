//! Reminders in plain English or German: "remind me in 10 minutes to check the oven", "remind
//! me at 6 pm to call Mum", "erinnere mich morgen um 9 an den Zahnarzt". Persisted in
//! `jai_memory.db`, shown as a live "Reminders" widget in the HUD, and announced as alerts
//! when due (also the ones that fell due while JAI was offline).

use crate::widgets::WidgetEngine;
use chrono::{DateTime, Datelike, Duration as ChronoDuration, Local, NaiveTime, TimeZone, Timelike};
use crate::pattern::{re, Regex};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex, RwLock};
use std::time::{Duration, Instant};
use tokio::sync::broadcast;
use tracing::{info, warn};

const WIDGET_ID: &str = "reminders";

#[derive(Debug, Clone, PartialEq)]
pub struct Reminder {
    pub id: i64,
    pub text: String,
    pub due_ms: i64,
    /// 0: once. Else the days of the week (bit 0 Monday … bit 6 Sunday) in the low byte and the
    /// minute of the day above it (`repeat_code`): the time stays 7:00 across a clock change.
    pub repeat: i64,
}

impl Reminder {
    pub fn due(&self) -> DateTime<Local> {
        Local.timestamp_millis_opt(self.due_ms).single().unwrap_or_else(Local::now)
    }
}

/// "at 18:30", "tomorrow at 09:00", "on Friday at 14:00".
pub fn spoken_when(due: DateTime<Local>, now: DateTime<Local>) -> String {
    let time = due.format("%H:%M");
    let days = (due.date_naive() - now.date_naive()).num_days();
    match days {
        0 => format!("at {time}"),
        // (The one that comes: "tomorrow at 00:00" could be the next.)
        1 if (due.hour(), due.minute()) == (0, 0) => "at midnight".into(),
        1 if crate::pim::is_tomorrow(due.date_naive(), now.naive_local()) => format!("tomorrow at {time}"),
        1..=6 => format!("on {} at {time}", due.format("%A")),
        // (Nearly a year on, the day alone would be taken for this one.)
        300.. => format!("on {} at {time}", due.format("%-d %B %Y")),
        _ => format!("on {} at {time}", due.format("%-d %B")),
    }
}

/// "in 10 minutes", "in 2 hours and 5 minutes".
pub fn spoken_in(due: DateTime<Local>, now: DateTime<Local>) -> String {
    spoken_duration(((due - now).num_milliseconds().max(0) + 500) / 1000)
}

/// "10 minutes", "2 hours and 5 minutes", "45 seconds" (59 s reads as a minute: the clock
/// has moved on a little since Sir asked).
pub fn spoken_duration(secs: i64) -> String {
    let secs = if (55..60).contains(&secs) { 60 } else { secs.max(0) };
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    let unit = |n: i64, word: &str| format!("{n} {word}{}", if n == 1 { "" } else { "s" });
    match (h, m) {
        (0, 0) => unit(s.max(1), "second"),
        (0, m) => unit(m + i64::from(s >= 30), "minute"),
        (h, 0) => unit(h, "hour"),
        (h, m) => format!("{} and {}", unit(h, "hour"), unit(m, "minute")),
    }
}

/// What he is to be reminded of only when it rains: "take an umbrella" of "take an umbrella if it rains".
fn if_it_rains(text: &str) -> Option<&str> {
    static RAIN: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(.{3,}?),? (?:(?:if|when|in case) (?:it rains|its raining|it's raining|it is raining|it is going to rain)|(?:wenn|falls) es (?:regnet|regnen wird))\.?$"));
    RAIN.captures(text.trim())?.get(1).map(|what| what.as_str())
}

#[cfg(test)]
#[test]
fn a_reminder_for_rain_knows_what_it_is_about() {
    assert_eq!(if_it_rains("take an umbrella if it rains"), Some("take an umbrella"));
    assert_eq!(if_it_rains("den Regenschirm, falls es regnet"), Some("den Regenschirm"));
    assert_eq!(if_it_rains("check if it rains in the film"), None);
    assert_eq!(if_it_rains("buy milk"), None);
}

/// What is said when a reminder falls due. ("At midnight say happy new year": just that.)
fn told_now(what: &str) -> String {
    crate::light_talk::said_aloud(&format!("say {what}")).filter(|line| line.ends_with(", Sir.")).unwrap_or_else(|| format!("Sir, a reminder: {what}."))
}

/// Sir's own words turned towards him: "stretch my legs" → "stretch your legs".
pub fn addressed_to_sir(text: &str) -> String {
    text.split(' ')
        .map(|w| {
            let (core, tail) = w.split_at(w.trim_end_matches(|c: char| !c.is_alphanumeric() && c != '\'').len());
            let swapped = match core.to_lowercase().as_str() {
                "my" => "your",
                "me" => "you",
                "i" => "you",
                "mine" => "yours",
                "myself" => "yourself",
                "i'm" | "im" => "you're",
                "i've" => "you've",
                "i'll" => "you'll",
                "am" => "are",
                "our" => "your",
                _ => return w.to_string(),
            };
            format!("{swapped}{tail}")
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// "Dinner is ready", "the shop closes at six": something that is so, no deed of his.
pub fn is_told(text: &str) -> bool {
    static TOLD: LazyLock<Regex> = LazyLock::new(|| {
        re(r"(?i)^(?:(?:the|my|your|our|his|her|their|an?|der|die|das|mein\w*|dein\w*) (?:[\w'-]+ ){1,3}|[\w'-]+ )(?:is|are|has|was|were|will|starts?|ends?|begins?|opens?|closes?|ist|sind|hat|beginnt|endet|öffnet|schließt)\b")
    });
    TOLD.is_match(text)
}

/// "The milk", "your dentist appointment", "Max's birthday": reminded of, not to.
pub fn is_thing(what: &str) -> bool {
    static THING: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:the|your|a|an|his|her|their|some|that|this|\w+['’]s|der|die|das|den|dem|ein|eine|einen|mein\w*)\s"));
    THING.is_match(what)
}

// --------------------------------------------------------------------------- parsing ----

pub(crate) fn number(word: &str) -> Option<f64> {
    if let Ok(n) = word.replace(',', ".").parse::<f64>() {
        return Some(n);
    }
    Some(match word {
        "a" | "an" | "one" | "ein" | "eine" | "einer" | "einem" | "einen" | "eins" => 1.0,
        "two" | "zwei" | "couple" => 2.0,
        "three" | "drei" => 3.0,
        "four" | "vier" => 4.0,
        "five" | "fünf" | "fuenf" => 5.0,
        "six" | "sechs" => 6.0,
        "seven" | "sieben" => 7.0,
        "eight" | "acht" => 8.0,
        "nine" | "neun" => 9.0,
        "ten" | "zehn" => 10.0,
        "eleven" | "elf" => 11.0,
        "twelve" | "zwölf" | "zwoelf" => 12.0,
        "fifteen" | "fünfzehn" => 15.0,
        "twenty" | "zwanzig" => 20.0,
        "thirty" | "dreißig" | "dreissig" => 30.0,
        "forty" | "vierzig" => 40.0,
        "forty five" | "fünfundvierzig" => 45.0,
        "fifty" | "fünfzig" => 50.0,
        "sixty" | "sechzig" => 60.0,
        "ninety" | "neunzig" => 90.0,
        "anderthalb" | "eineinhalb" => 1.5,
        _ => return None,
    })
}

pub(crate) fn unit_secs(unit: &str) -> Option<i64> {
    let u = unit.trim_end_matches('s');
    Some(match u {
        "second" | "sec" | "sekunde" | "sekunden" => 1,
        "minute" | "min" | "minuten" => 60,
        "hour" | "hr" | "stunde" | "stunden" => 3600,
        "day" | "tag" | "tage" | "tagen" => 86_400,
        "week" | "woche" | "wochen" => 604_800,
        _ => return None,
    })
}

static RELATIVE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"\bin\s+(?:(?P<half>half an hour|a half hour|einer halben stunde|einer halbe stunde|halben stunde|a quarter of an hour|a quarter hour|einer viertelstunde|viertelstunde)|(?P<n1>[\d.,]+|a|an|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|fifteen|twenty|thirty|forty|fifty|sixty|ninety|couple of|ein|eine|einer|einem|zwei|drei|vier|fünf|sechs|sieben|acht|neun|zehn|elf|zwölf|zwanzig|dreißig|vierzig|fünfzig|sechzig|anderthalb|eineinhalb)\s+(?P<u1>seconds?|secs?|minutes?|mins?|hours?|hrs?|days?|weeks?|sekunden?|minuten?|stunden?|tagen?|tage|wochen?)(?:\s+(?:and|und)\s+(?:a\s+half|(?P<n2>[\d.,]+|a|an|one|two|three|four|five|ten|fifteen|twenty|thirty|forty|fifty|ein|eine|einer|zwei|drei|fünf|zehn|fünfzehn|zwanzig|dreißig|vierzig|fünfzig)\s+(?P<u2>seconds?|minutes?|mins?|sekunden?|minuten?)))?)\b")
});
static ABSOLUTE: LazyLock<Regex> = LazyLock::new(|| {
    const DAY: &str = "(?:tomorrow|this) (?:morning|afternoon|evening|night)|tomorrow|today|tonight|morgen (?:früh|frueh|mittag|nachmittag|abend)|heute (?:früh|morgen|mittag|nachmittag|abend|nacht)|morgen|heute";
    const PART: &str = "in the (?:morning|afternoon|evening)|at night|morgens|früh|vormittags|nachmittags|abends|nachts";
    re(&format!(
        r"\b(?:(?P<day>{DAY})\s+)?(?P<by>at|um|for|gegen)\s+(?P<h>\d{{1,2}})(?:[:.](?P<m>\d{{2}}))?(?:\s*(?P<part2>am (?:morgen|vormittag|nachmittag|abend))\b|\s*(?P<ampm>a\.?m\.?|p\.?m\.?|uhr|o'?clock)\b|\b)(?:\s+(?P<part>{PART})\b)?(?:\s+(?P<day2>{DAY})\b)?"
    ))
});
static NAMED_TIME: LazyLock<Regex> = LazyLock::new(|| {
    re(r"\b(?P<day>tomorrow|morgen)?\s*(?:at\s+|um\s+|am\s+)?(?P<name>noon|midday|mittag|mittags|midnight|mitternacht|tonight|heute abend|tomorrow morning|morgen früh|morgen frueh|this (?:afternoon|evening)|heute nachmittag|tomorrow (?:afternoon|evening|night)|morgen (?:nachmittag|abend)|in the (?:morning|afternoon|evening)|am (?:nachmittag|abend))\b")
});
/// A day said another way: "the day after tomorrow", "this weekend", "next week", "next week on
/// Friday".
static OTHER_DAY: LazyLock<Regex> = LazyLock::new(|| {
    const DAY: &str = "monday|tuesday|wednesday|thursday|friday|saturday|sunday|montag|dienstag|mittwoch|donnerstag|freitag|samstag|sonnabend|sonntag";
    re(&format!(
        r"\b(?:(?P<two>(?:the\s+)?day\s+after\s+tomorrow|übermorgen|uebermorgen)|(?P<end>(?:(?:at|on|over)\s+the|this)\s+weekend|(?:am|dieses)\s+wochenende)|(?:(?:on\s+|am\s+)?(?P<on>{DAY})\s+)?(?:next\s+week|nächsten?\s+woche)(?:\s+(?:on\s+|am\s+)?(?P<on2>{DAY}))?)\b"
    ))
});
static TOMORROW: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:tomorrow|morgen)\b"));
/// "On January 3", "on the 14th", "am 3. Januar": a day of the calendar. One without its "on"
/// belongs to the task ("about the May 5th party").
static ON_DATE: LazyLock<Regex> = LazyLock::new(|| {
    let month = crate::weather_history::MONTHS;
    re(&format!(r"\b(?:on|am)\s+(?P<date>(?:the\s+)?(?:{month}\b\.?\s+(?:the\s+)?\d{{1,2}}(?:st|nd|rd|th)?\b|\d{{1,2}}(?:st|nd|rd|th|\.)?\s+(?:of\s+)?{month}\b|\d{{1,2}}(?:(?:st|nd|rd|th)\b|\.(?:\d{{1,2}}\.(?P<in>20[2-9]\d\b)?)?(?:\s|$))))(?:,?\s*(?P<year>20[2-9]\d)\b)?"))
});
/// "on Monday", "next Friday", "am Montag", with a part of the day ("Friday evening").
static WEEKDAY: LazyLock<Regex> = LazyLock::new(|| {
    re(r"\b(?:(?:on|am|this|next|coming|nächsten|naechsten|kommenden|diesen)\s+)?(?:monday|tuesday|wednesday|thursday|friday|saturday|sunday|montag|dienstag|mittwoch|donnerstag|freitag|samstag|sonnabend|sonntag)(?:\s+(?P<part>morning|afternoon|evening|night|früh|frueh|vormittag|nachmittag|abend|nacht|morgen))?\b")
});

/// The day of the calendar `text` names: its date (the next one, once this year's or this
/// month's `tod` is over) and where it stands. `another`: he has said tomorrow already.
fn on_date(text: &str, tod: NaiveTime, now: chrono::NaiveDateTime, another: bool) -> Option<(chrono::NaiveDate, std::ops::Range<usize>)> {
    let c = ON_DATE.captures(text)?;
    let year = c.name("year").or(c.name("in")).map(|year| year.as_str());
    let mut said = c["date"].trim().replace(" the ", " ");
    if let Some(rest) = c.name("in").and_then(|year| said.strip_suffix(year.as_str())) {
        said = rest.to_string();
    }
    if said.trim_end_matches('.').parse::<u32>().is_ok() {
        said = format!("the {}th", said.trim_end_matches('.'));
    }
    let of_month = said.contains(|c: char| c.is_alphabetic() && !"thestndrd".contains(c)) || said.matches('.').count() > 1;
    // ("On the 2nd floor" is no day, nor is any number when he has said "tomorrow".)
    const COUNTED: &str = "floor story storey level shelf row page try attempt time place grade class period lesson street avenue quarter half season episode chapter week round game match one team stock etage stunde klasse platz seite kapitel folge mal reihe versuch gang spiel runde halbzeit woche regal";
    let next = text[c.get(0)?.end()..].split(|c: char| !c.is_alphanumeric()).find(|w| !w.is_empty()).unwrap_or("");
    if !of_month && (COUNTED.split(' ').any(|noun| noun == next) || another) {
        return None;
    }
    let date = crate::pim::parse_day(&said, now.date())?;
    let over = if of_month { 12 } else { 1 };
    let date = match year.and_then(|year| year.parse().ok()) {
        // ("On March 3rd 2028": in that year, and none that is over.)
        Some(year) => date.with_year(year).filter(|date| date.and_time(tod) > now)?,
        None if date.and_time(tod) > now => date,
        None => date.checked_add_months(chrono::Months::new(over))?,
    };
    Some((date, c.get(0)?.range()))
}

/// The weekday `text` names: its date, where it stands, and the hour its part of the day gives
/// (9, or 15 for the afternoon, 19 for the evening).
fn weekday(text: &str, today: chrono::NaiveDate) -> Option<(chrono::NaiveDate, std::ops::Range<usize>, u32)> {
    let c = WEEKDAY.captures_iter(text).find(|c| c.get(0).is_some_and(|m| !of_task(text, &m.range())))?;
    let hour = match c.name("part").map(|p| p.as_str()) {
        Some("afternoon" | "nachmittag") => 15,
        Some("evening" | "night" | "abend" | "nacht") => 19,
        _ => 9,
    };
    let all = c.get(0)?;
    Some((crate::pim::parse_day(all.as_str(), today)?, all.range(), hour))
}

// ---------------------------------------------------------------------- repeating ----

pub fn repeat_code(mask: u8, tod: NaiveTime) -> i64 {
    mask as i64 | ((tod.hour() * 60 + tod.minute()) as i64) << 8
}

/// A day word to its weekday bits: "monday(s)", "montags", "weekday", "werktage", "weekend", "day".
fn day_bits(word: &str) -> Option<u8> {
    let w = word.trim();
    [w, w.trim_end_matches('s'), w.trim_end_matches('e')].iter().find_map(|w| {
        Some(match *w {
            "monday" | "mon" | "montag" => 1,
            "tuesday" | "tue" | "dienstag" => 2,
            "wednesday" | "wed" | "mittwoch" => 4,
            "thursday" | "thu" | "donnerstag" => 8,
            "friday" | "fri" | "freitag" => 16,
            "saturday" | "sat" | "samstag" | "sonnabend" => 32,
            "sunday" | "sun" | "sonntag" => 64,
            "weekday" | "workday" | "werktag" | "wochentag" | "werktags" | "wochentags" => 31,
            "weekend" | "wochenende" => 96,
            "day" | "daily" | "tag" | "täglich" | "taeglich" => 127,
            _ => return None,
        })
    })
}

/// "weekdays", "monday and thursday", "jeden Montag, Mittwoch": the days' bits. None on any other word.
pub fn days_mask(spec: &str) -> Option<u8> {
    let lower = spec.to_lowercase();
    let mut mask = 0;
    for w in lower.split(|c: char| !c.is_alphabetic()).filter(|w| !matches!(*w, "" | "and" | "und" | "the" | "die" | "der" | "every" | "each" | "on" | "am" | "jeden" | "jede" | "my" | "meine" | "recurring" | "repeating")) {
        mask |= day_bits(w)?;
    }
    (mask != 0).then_some(mask)
}

/// "every day", "every weekday", "every Monday and Thursday", "on weekends".
pub fn repeat_label(mask: u8) -> String {
    const NAMES: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
    match mask {
        127 => "every day".into(),
        31 => "every weekday".into(),
        96 => "on weekends".into(),
        _ => {
            let days: Vec<&str> = (0..7).filter(|i| mask >> i & 1 == 1).map(|i| NAMES[i]).collect();
            format!("every {}", days.join(if days.len() == 2 { " and " } else { ", " }))
        }
    }
}

/// `tod` on `date` as a local time; a time the clocks skip (spring forward) moves an hour on.
fn local_at(date: chrono::NaiveDate, tod: NaiveTime) -> Option<DateTime<Local>> {
    Local.from_local_datetime(&date.and_time(tod)).earliest().or_else(|| Local.from_local_datetime(&date.and_time(tod + ChronoDuration::hours(1))).earliest())
}

/// The first moment after `now` that is at `tod` on one of the days in `mask`.
pub fn next_occurrence(mask: u8, tod: NaiveTime, now: DateTime<Local>) -> Option<DateTime<Local>> {
    (0..=8).filter_map(|d| {
        let date = now.date_naive() + ChronoDuration::days(d);
        (mask >> date.weekday().num_days_from_monday() & 1 == 1).then(|| local_at(date, tod)).flatten()
    }).find(|dt| *dt > now)
}

/// On a day of every month (`month` 0) or of every year: both stand above the time of day in the
/// same code, with no weekday below it.
fn date_code(day: u32, month: u32, tod: NaiveTime) -> i64 {
    repeat_code(0, tod) | (day as i64) << 20 | (month as i64) << 25
}

/// A weekday counted in every month ("every first Monday of the month") has its count for the day, the
/// last as the fifth, and this for the month; "every last Sunday in October" the month itself.
const COUNTED: u32 = 15;
const COUNTS: [&str; 5] = ["first", "second", "third", "fourth", "last"];

fn code_date(code: i64) -> (u32, u32) {
    ((code >> 20 & 31) as u32, (code >> 25 & 15) as u32)
}

/// Every so many minutes, above everything else in the same code: what stands below is then the
/// minute it ends at, counted as the clocks of computers do (0: no end to it).
fn every_code(mins: i64, end: Option<DateTime<Local>>) -> i64 {
    mins << 29 | end.map_or(0, |end| end.timestamp() / 60)
}

/// How many minutes lie between a reminder and its next, where it comes every so often, and when
/// that ends.
pub(crate) fn every(code: i64) -> Option<(i64, Option<DateTime<Local>>)> {
    let end = code & ((1 << 29) - 1);
    Some((code >> 29, (end > 0).then(|| Local.timestamp_opt(end * 60, 0).single()).flatten())).filter(|(mins, _)| *mins > 0)
}

/// The weekdays a reminder repeats on.
fn days_of(code: i64) -> u8 {
    if every(code).is_some() || code_date(code).0 > 0 { 0 } else { code as u8 }
}

/// The first, second … or last (5) of a weekday in the month that begins with `first`.
fn counted(nth: u32, day: chrono::Weekday, first: chrono::NaiveDate) -> Option<chrono::NaiveDate> {
    let at = |nth| chrono::NaiveDate::from_weekday_of_month_opt(first.year(), first.month(), day, nth);
    at(nth as u8).or_else(|| at(4))
}

/// When a repeating reminder rings next.
fn next_of(code: i64, now: DateTime<Local>) -> Option<DateTime<Local>> {
    if let Some((mins, end)) = every(code) {
        return Some(now + ChronoDuration::minutes(mins)).filter(|next| end.is_none_or(|end| *next < end + ChronoDuration::minutes(1)));
    }
    let ((day, month), tod) = (code_date(code), code_tod(code));
    if day == 0 {
        return next_occurrence(code as u8, tod, now);
    }
    let this_month = now.date_naive().with_day(1)?;
    (0..=12)
        .filter_map(|months| {
            let first = this_month.checked_add_months(chrono::Months::new(months))?;
            if code as u8 != 0 {
                let date = counted(day, chrono::Weekday::try_from((code as u8).trailing_zeros() as u8).ok()?, first)?;
                return (month == COUNTED || date.month() == month).then(|| local_at(date, tod)).flatten();
            }
            // (The 31st is a shorter month's last day, the 29th of February the 28th.)
            let date = (0..4).find_map(|less| first.with_day(day - less))?;
            (month == 0 || date.month() == month).then(|| local_at(date, tod)).flatten()
        })
        .find(|at| *at > now)
}

/// `next_of` for one that was due at `due`: what comes every so often keeps its step, and every few
/// days its time of day, however late it was said.
fn next_after(code: i64, due: DateTime<Local>, now: DateTime<Local>) -> Option<DateTime<Local>> {
    let Some((mins, end)) = every(code) else { return next_of(code, now) };
    let next = if mins % 1440 == 0 {
        (1..=400).find_map(|n| local_at(due.date_naive() + ChronoDuration::days(n * mins / 1440), due.time()).filter(|at| *at > now))?
    } else {
        due + ChronoDuration::minutes(((now - due).num_minutes().max(0) / mins + 1) * mins)
    };
    Some(next).filter(|next| end.is_none_or(|end| *next < end + ChronoDuration::minutes(1)))
}

/// "Every hour", "every 30 minutes until tomorrow at 18:00" (`every_in` reads it again).
pub(crate) fn so_often((mins, end): (i64, Option<DateTime<Local>>), now: DateTime<Local>) -> String {
    let until = end.map_or(String::new(), |end| format!(" until {}", spoken_when(end, now).trim_start_matches("at ").trim_start_matches("on ")));
    const DAY: i64 = 1440;
    match mins {
        60 => format!("every hour{until}"),
        days if days == 7 * DAY => format!("every week{until}"),
        days if days % (7 * DAY) == 0 => format!("every {} weeks{until}", days / (7 * DAY)),
        days if days > DAY && days % DAY == 0 => format!("every {} days{until}", days / DAY),
        hours if hours % 60 == 0 => format!("every {} hours{until}", hours / 60),
        _ => format!("every {mins} minute{}{until}", if mins == 1 { "" } else { "s" }),
    }
}

/// "Every weekday", "every month on the 1st", "every year on the 5th of March", "every 30 minutes".
pub fn repeats(code: i64) -> String {
    if let Some(often) = every(code) {
        return so_often(often, Local::now());
    }
    match code_date(code) {
        (0, _) => repeat_label(code as u8),
        (nth, COUNTED) => format!("every month on the {} {}", COUNTS[nth as usize - 1], repeat_label(code as u8).trim_start_matches("every ")),
        (nth, month) if code as u8 != 0 => {
            format!("every year on the {} {} in {}", COUNTS[nth as usize - 1], repeat_label(code as u8).trim_start_matches("every "), crate::pim::capitalise(crate::calc::MONTHS[month as usize - 1].0))
        }
        (31, 0) => "every month on the last day".into(),
        (day, 0) => format!("every month on the {}", crate::briefing::ordinal(day)),
        (day, month) => format!("every year on the {} of {}", crate::briefing::ordinal(day), crate::pim::capitalise(crate::calc::MONTHS[month as usize - 1].0)),
    }
}

/// "Every two hours", "make it every half an hour": how often, where nothing else is said.
pub fn every_said(said: &str) -> Option<String> {
    static ELSE: LazyLock<Regex> = LazyLock::new(|| {
        re(r"\b(?:(?:make|set|change|move|mach|stelle?|ändere?) (?:it|that|this|es|das|sie|ihn)(?: to| auf| zu)?|(?:remind me|erinnere? mich)(?: (?:of|about) (?:it|that)| daran)?|instead|please|rather|lieber|stattdessen|bitte)\b")
    });
    let now = Local::now();
    let (code, rest) = every_in(&said.to_lowercase(), now)?;
    let more = ELSE.replace_all(&rest, "").chars().any(char::is_alphanumeric);
    every(code).filter(|_| !more).map(|often| so_often(often, now))
}

/// `repeats` with its time of day, where it has one, and where it begins, when that is not at once:
/// "every weekday at 07:00", "every hour", "every week on Monday at 18:00", "every hour from 18:00 on".
pub fn repeats_at(code: i64, due: DateTime<Local>) -> String {
    let now = Local::now();
    match every(code) {
        None => format!("{} at {}", repeats(code), code_tod(code).format("%H:%M")),
        Some((mins, _)) if mins % (7 * 1440) == 0 => format!("{} {}", repeats(code), due.format("on %A at %H:%M")),
        Some((mins, _)) if mins % 1440 == 0 => format!("{} at {}", repeats(code), due.format("%H:%M")),
        Some((mins, _)) if due > now + ChronoDuration::minutes(mins + 1) => format!("{} from {} on", repeats(code), spoken_when(due, now).trim_start_matches("at ")),
        Some(_) => repeats(code),
    }
}

static END: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:until|till|til|(?P<de>bis)) (?:um )?"));

/// The time these words begin with, read as an end is ("six o'clock to stretch"; `hour`: a day's that
/// has none), and how many of them say it.
fn time_ahead(german: bool, words: &[&str], hour: i64, now: DateTime<Local>) -> Option<(DateTime<Local>, usize)> {
    let word = if german { "bis" } else { "until" };
    let first = |n: usize| words[..n].join(" ").trim_end_matches([',', '.', '!']).to_string();
    let most = words.len().min(5);
    // ("3 January at 22:00" is no three o'clock.)
    let dated = words.iter().take(3).any(|word| crate::pim::month_named(word.trim_end_matches(',')).is_some());
    let clock = (1..=most).rev().filter(|_| !dated).find_map(|n| crate::later::until(&format!("{word} {}", first(n)), now).map(|at| (at, n)));
    // (A day only where no clock is named: the "to" of "six to stretch" counts as a word of time.)
    let hangs = |word: &str| ["on", "onwards", "onward", "an", "to", "at", "um", "the", "of"].contains(&word);
    clock.or_else(|| (1..=most).rev().filter(|n| !hangs(words[n - 1])).find_map(|n| crate::later::day_ahead(&first(n), hour, now).map(|at| (at, n))))
}

/// "To call Max every hour until he answers", "every five minutes until the pizza is ready to check
/// the oven": an end only Sir sees. What is left without it; None: there is none, or it is a time.
fn without_open_end(rest: &str, now: DateTime<Local>) -> Option<String> {
    const NO_VERB: [&str; 14] = ["the", "a", "an", "my", "me", "you", "him", "her", "them", "it", "bed", "work", "school", "sleep"];
    let until = END.captures(rest)?;
    let whole = until.get(0)?;
    let words: Vec<&str> = rest[whole.end()..].split_whitespace().collect();
    if words.is_empty() || time_ahead(until.name("de").is_some(), &words, 7, now).is_some() {
        return None;
    }
    let front = rest[..whole.start()].trim_end_matches([' ', ',']);
    // (What he is to say stands in front of the end, or behind it.)
    if every_in(front, now).is_some_and(|(_, rest)| rest.split_whitespace().count() > 1) {
        return Some(front.to_string());
    }
    let behind = match rest[whole.end()..].split_once(", ") {
        Some((_, behind)) => behind.to_string(),
        None => words[(1..words.len()).rev().find(|at| words[*at] == "to" && words.get(at + 1).is_some_and(|next| !NO_VERB.contains(next)))?..].join(" "),
    };
    Some(format!("{front} {behind}"))
}

/// "… starting at six", "from six on", "ab sechs": when it is said for the first time, and what is left.
fn with_beginning(rest: &str, now: DateTime<Local>) -> (Option<DateTime<Local>>, String) {
    static LEAD: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:(?P<sure>(?:starting|beginning)(?: at| from| on| with)?)|from|(?P<de>ab)(?: um)?) "));
    let found = LEAD.captures(rest).and_then(|c| {
        let whole = c.get(0)?;
        let words: Vec<&str> = rest[whole.end()..].split_whitespace().collect();
        let (at, n) = time_ahead(c.name("de").is_some(), &words, 9, now)?;
        // ("From six on"; "from nine to five" has an end of its own.)
        let on = |at: usize| words.get(at).is_some_and(|word| ["on", "onwards", "onward", "an"].contains(word));
        (on(n) || c.name("sure").is_some() || c.name("de").is_some()).then(|| (at, format!("{} {}", rest[..whole.start()].trim_end(), words[n + usize::from(on(n))..].join(" "))))
    });
    found.map_or((None, rest.to_string()), |(at, rest)| (Some(at), rest))
}

/// "Every hour" and what stands for it, before the words that say when.
const OFTEN: &str = r"(?:(?:every|each|alle|jede[nrs]?) (?:\S+ ){0,3}?(?:min(?:ute)?s?|minuten|hours?|stunden?)|hourly|stündlich)";

/// The day an interval goes with ("every hour tomorrow morning"): when that begins (None: it has),
/// when it ends, and the moment from which its hours are counted.
struct Day {
    base: DateTime<Local>,
    begins: Option<DateTime<Local>>,
    ends: DateTime<Local>,
}

/// "Every hour tomorrow", "every 20 minutes this evening", "tomorrow at nine every hour": the day beside
/// the interval, and the sentence without it (a clock in front of the interval goes behind it).
fn day_beside(rest: &str, now: DateTime<Local>) -> Option<(Day, String)> {
    const DAY: &str = concat!(
        r"(?:(?:on|this|next|am|diesen|nächsten|kommenden|the) )?(?P<day>day after tomorrow|tomorrow|today|tonight|übermorgen|morgen|heute|this|(?:mon|tues|wednes|thurs|fri|satur|sun)day|(?:mon|diens|donners|frei|sams|sonn)tag|mittwoch)",
        r"(?: (?P<part>morning|afternoon|evening|night|morgen|früh|vormittag|mittag|nachmittag|abend|nacht))?"
    );
    static BEHIND: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^(?P<front>.*?\b{OFTEN}),? {DAY}\b(?P<more>.*)$")));
    static BEFORE: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^\s*{DAY}(?P<clock> (?:at|um|from|between|ab|von|zwischen) [^,]+?)?,? (?P<front>{OFTEN})\b(?P<more>.*)$")));
    // ("From nine to five": with its day that is a beginning and an end.)
    static FROM_TO: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:(?P<en>from|between)|von|zwischen) (?P<from>\S+(?: \S+){0,3}?) (?:to|until|till|and|bis|und) "));
    let c = BEFORE.captures(rest).or_else(|| BEHIND.captures(rest))?;
    let today = now.date_naive();
    let day = match &c["day"] {
        "this" if c.name("part").is_none() => return None,
        "this" | "today" | "tonight" | "heute" => 0,
        "tomorrow" | "morgen" => i64::from(now.hour() >= 5),
        "day after tomorrow" | "übermorgen" => 1 + i64::from(now.hour() >= 5),
        // ("On Sunday", said on a Sunday, is the next one.)
        day => (crate::pim::weekday_named(day)?.num_days_from_monday() as i64 - today.weekday().num_days_from_monday() as i64 + 6).rem_euclid(7) + 1,
    };
    let at = |hour: i64| local_at(today + ChronoDuration::days(day + hour / 24), NaiveTime::from_hms_opt(hour as u32 % 24, 0, 0)?);
    let part = if &c["day"] == "tonight" { "night" } else { c.name("part").map_or("", |part| part.as_str()) };
    let (base, from, to) = match part {
        "morning" | "morgen" | "früh" | "vormittag" => (6, 9, 12),
        "mittag" => (11, 12, 14),
        "afternoon" | "nachmittag" => (12, 13, 18),
        // (Not "every hour tomorrow", said at one: he wants to sleep first.)
        "" if day == 0 && !matches!(&c["day"], "tomorrow" | "morgen") => (0, 0, if now.hour() < 21 { 22 } else { 24 }),
        "" => (6, 9, 22),
        _ => (17, 18, 24),
    };
    let (begins, ends) = (at(from)?, at(to)?);
    let base = (at(base)? - ChronoDuration::minutes(1)).max(now);
    let more = format!("{}{}", c.name("clock").map_or("", |clock| clock.as_str()), &c["more"]);
    let more = FROM_TO.replace(&more, |c: &regex::Captures| {
        let words: Vec<&str> = c["from"].split_whitespace().collect();
        let (german, all) = (c.name("en").is_none(), &c[0]);
        match time_ahead(german, &words, 9, base) {
            Some((_, n)) if n == words.len() && german => format!("ab {} bis ", &c["from"]),
            Some((_, n)) if n == words.len() => format!("starting at {} until ", &c["from"]),
            _ => all.to_string(),
        }
    });
    (ends > now).then(|| (Day { base, begins: Some(begins).filter(|at| *at > now), ends }, format!("{}{more}", &c["front"])))
}

/// "Every four hours at eight", "every hour on the hour", "every hour at half past": the clock right
/// behind the interval says when it begins, put here as `with_beginning` reads it.
fn beside(rest: &str, now: DateTime<Local>) -> String {
    static BESIDE: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^(?P<front>.*?\b{OFTEN}),? (?:(?P<full>on the hour|zur vollen stunde)|(?:at )?(?P<part>half|(?:a )?quarter) (?P<way>past|to)|(?:at|(?P<um>um)))\b(?P<more>.*)$")));
    let Some(c) = BESIDE.captures(rest) else { return rest.to_string() };
    let (front, more) = (&c["front"], &c["more"]);
    let words: Vec<&str> = more.split_whitespace().collect();
    if c.name("full").is_some() {
        format!("{front} starting at {}:00{more}", (now.hour() + 1) % 24)
    } else if let (Some(part), Some(way)) = (c.name("part"), c.name("way")) {
        // ("At half past six" is a clock, "every hour at half past" a minute.)
        let minute = match (part.as_str(), way.as_str()) { ("half", _) => 30, (_, "past") => 15, _ => 45 };
        let clock = words.first().is_some_and(|next| number(next).is_some());
        if clock { format!("{front} starting at {} {}{more}", part.as_str(), way.as_str()) } else { format!("{front} starting at {}:{minute}{more}", (now.hour() + u32::from(now.minute() >= minute)) % 24) }
    } else {
        let german = c.name("um").is_some();
        if time_ahead(german, &words, 9, now).is_none() { rest.to_string() } else { format!("{front} {}{more}", if german { "ab" } else { "starting at" }) }
    }
}

/// How often something comes, from when (None: at once) and until when, and what else is said.
struct Stretch {
    mins: i64,
    begins: Option<DateTime<Local>>,
    end: Option<DateTime<Local>>,
    /// It has an end that only Sir sees.
    open: bool,
    rest: String,
}

fn stretch(rest: &str, now: DateTime<Local>) -> Option<Stretch> {
    let (day, rest) = day_beside(rest, now).map_or((None, rest.to_string()), |(day, rest)| (Some(day), rest));
    let base = day.as_ref().map_or(now, |day| day.base);
    let rest = beside(&rest, base);
    let cut = without_open_end(&rest, base);
    let (begins, said) = with_beginning(cut.as_deref().unwrap_or(&rest), base);
    let begins = begins.or_else(|| day.as_ref()?.begins);
    let (mut code, rest) = every_in(&said, base)?;
    // ("Starting tomorrow at nine until five", "starting at six for an hour": its end is counted from there.)
    if let Some(at) = begins.filter(|at| !END.is_match(&said) || every(code).and_then(|(_, end)| end).is_some_and(|end| end <= *at)) {
        code = every_in(&said, at)?.0;
    }
    let (mins, end) = every(code)?;
    Some(Stretch { mins, begins, end: end.or_else(|| Some(day.filter(|_| cut.is_none())?.ends)), open: cut.is_some(), rest })
}

/// "Every hour", "every 30 minutes until six", "alle zwei Stunden bis 18 Uhr", "every ten minutes for
/// an hour": the code, and what else `lower` says.
pub(crate) fn every_in(lower: &str, now: DateTime<Local>) -> Option<(i64, String)> {
    static EVERY: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"\b(?:(?P<half>half[- ]hourly|(?:every|each) half(?:[- ]an)?[- ]hour|(?:alle|jede) halbe stunde|halbst(?:ü|ue)ndlich)|(?P<quarter>(?:every|each) quarter(?: of an)?[- ]hour|(?:alle|jede) viertelstunde)",
            r"|(?P<hour>hourly|once an hour|once every hour|(?:at )?(?:every|each) (?:full )?hour|on the hour|st(?:ü|ue)ndlich|(?:zu )?jede[rn]? (?:volle[rn]? )?stunde)(?P<more> and a half)?|(?:every|each|alle|jede) (?P<one>minute)",
            r"|(?:once )?(?:every|each|alle) (?P<n>[a-zäöüß\d.,]+(?: five)?)(?: of)? (?P<unit>min(?:ute)?s?|minuten|hours?|stunden?)",
            r"|(?P<week>(?:once )?(?:every|each) week|once a week|weekly|jede woche|wöchentlich|einmal (?:pro|die|in der) woche)|(?:every|each|alle|jeden?) (?P<nth>[a-zäöüß\d]+) (?P<long>days?|tage?n?|weeks?|wochen?))\b"
        ))
    });
    // ("Until I tell you to stop", "from now on", "while I'm at the PC": as it goes without a word.)
    static ANYWAY: LazyLock<Regex> = LazyLock::new(|| {
        re(r",? ?\b(?:(?:until|till|til) i (?:say|tell|ask)\b.*?\b(?:stop|otherwise|enough|so)|bis ich .{0,30}?\b(?:sage?|stoppe?)|from now on|starting now|ab (?:jetzt|sofort)|(?:while|when|as long as) i(?:['’]?m| am) (?:at|on|working (?:at|on)) (?:the|my) (?:pc|computer|desk)|(?:solange|wenn) ich am (?:pc|computer|rechner|schreibtisch) (?:bin|sitze|arbeite))\b,?")
    });
    static SPAN: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:for|over|during|für|in) "));
    let lower = &ANYWAY.replace_all(lower, " ");
    let c = EVERY.captures(lower)?;
    // ("Renew the hourly rate", "submit this weekly report": that is no repeat.)
    let before = lower[..c.get(0)?.start()].split_whitespace().last().unwrap_or_default();
    let behind = lower[c.get(0)?.end()..].split(|c: char| !c.is_alphanumeric()).find(|word| !word.is_empty()).unwrap_or_default();
    if (c[0].ends_with("hourly") || &c[0] == "weekly") && !before.is_empty() && (["the", "a", "an", "my", "our", "your", "their"].contains(&before) || !["", "at", "on", "to", "from", "until", "till", "starting", "for", "please"].contains(&behind)) {
        return None;
    }
    let mins = if c.name("half").is_some() {
        30
    } else if c.name("quarter").is_some() {
        15
    } else if c.name("hour").is_some() {
        if c.name("more").is_some() { 90 } else { 60 }
    } else if c.name("one").is_some() {
        1
    } else if c.name("week").is_some() {
        7 * 1440
    } else if let Some(long) = c.name("long") {
        let n = match &c["nth"] {
            "other" | "second" | "zweiten" | "zweite" => 2.,
            "third" | "dritten" | "dritte" | "few" | "paar" => 3.,
            n => number(n)?,
        };
        // ("Every single day" goes by the weekdays.)
        (n * if long.as_str().starts_with('w') { 7. } else { 1. }).round() as i64 * 1440
    } else {
        let n = match &c["n"] {
            "other" | "second" => 2.,
            "eineinhalb" | "anderthalb" => 1.5,
            "few" | "paar" => if c["unit"].starts_with("min") { 5. } else { 3. },
            n => number(n)?,
        };
        (n * unit_secs(&c["unit"])? as f64 / 60.).round() as i64
    };
    let all = c.get(0)?;
    let rest = format!("{} {}", lower[..all.start()].trim_end(), lower[all.end()..].trim_start());
    let (end, rest) = if let Some(until) = END.captures(&rest) {
        // (The end is as many of the words behind it as say a time.)
        let whole = until.get(0)?;
        let words = rest[whole.end()..].split_whitespace().collect::<Vec<_>>();
        let (at, n) = time_ahead(until.name("de").is_some(), &words, 7, now)?;
        (Some(at), format!("{} {}", rest[..whole.start()].trim_end(), words[n..].join(" ")))
    } else if let Some((c, secs)) = SPAN.find_iter(&rest).find_map(|lead| {
        let mut words = rest[lead.end()..].split(' ').take(6).collect::<Vec<_>>();
        let (secs, span) = loop {
            let span = words.join(" ");
            // ("Two days", "the next two days", "the next day".)
            let figure = || {
                let lead = words.iter().take_while(|w| matches!(**w, "the" | "next" | "coming" | "die" | "den" | "nächste" | "nächsten" | "kommenden")).count();
                let (count, unit) = match &words[lead..] {
                    [unit] if lead > 0 => (1.0, unit),
                    [count, unit] => (number(count)?, unit),
                    _ => return None,
                };
                Some((count * unit_secs(unit)? as f64) as i64)
            };
            match crate::later::span_secs(span.trim_end_matches([',', '.', '!'])).or_else(figure) {
                Some(secs) => break (secs, span),
                None => {
                    words.pop()?;
                }
            };
        };
        // ("Every hour to stretch for five minutes": that is the stretching's. Right behind the interval,
        // and "for the next hour", never is.)
        let beside = lead.start() == lower[..all.start()].trim_end().len() + 1;
        let least = if beside || ["next ", "coming ", "nächste"].iter().any(|next| span.contains(next)) { mins * 60 } else { mins * 120 };
        (secs >= least).then(|| (lead.start()..lead.end() + span.len(), secs))
    }) {
        (Some(now + ChronoDuration::seconds(secs)), format!("{} {}", rest[..c.start].trim_end(), rest[c.end..].trim_start()))
    } else {
        (None, rest)
    };
    (1..=60 * 1440).contains(&mins).then(|| (every_code(mins, end), rest))
}

/// "Tell me the time every hour": what he says then is what the clock shows.
const THE_TIME: &str = "what time it is";

/// "Tell me the time every hour", "every half an hour, say what time it is": the first time on the hour.
fn the_time_every(lower: &str, now: DateTime<Local>) -> Option<Often> {
    static CLOCK: LazyLock<Regex> = LazyLock::new(|| {
        const TELL: &str = r"(?:tell me|say|announce|call out|remind me(?: of)?|sag(?:e)?(?: mir)?(?: an)?|nenne? mir)(?: me)? (?:what time it is|the time|wie spät es ist|die uhrzeit|wie viel uhr es ist)(?: an)?";
        re(&format!(r"^(?:please |bitte |can you |could you |kannst du )*(?:{TELL} (?P<behind>.+?)|(?P<front>.+?),? {TELL}|sag(?:e)? mir (?P<middle>.+?),? (?:die uhrzeit|wie spät es ist))[\s.!?]*$"))
    });
    let c = CLOCK.captures(lower)?;
    let said = c.name("behind").or(c.name("front")).or(c.name("middle"))?.as_str().replace(" on the hour", "").replace(" zur vollen stunde", "");
    let Stretch { mins, begins, end, .. } = stretch(&said, now).filter(|said| said.rest.trim().is_empty() && 1440 % said.mins == 0)?;
    let first = match begins {
        Some(at) => at,
        None => local_at(now.date_naive(), NaiveTime::MIN)? + ChronoDuration::minutes(((now.hour() * 60 + now.minute()) as i64 / mins + 1) * mins),
    };
    end.is_none_or(|end| first <= end).then(|| Often { first, repeat: so_often((mins, end), now), what: THE_TIME.to_string(), open: false })
}

/// A reminder that comes every so often, as `parse_every` reads it.
#[derive(Debug, PartialEq)]
pub struct Often {
    pub first: DateTime<Local>,
    /// "every 30 minutes until 18:00" (`code_of` reads it again).
    pub repeat: String,
    pub what: String,
    /// It has an end that only Sir sees ("until he answers"): it goes on until he stops it.
    pub open: bool,
}

/// "Remind me every hour to drink water", "erinnere mich alle 30 Minuten bis sechs ans Dehnen": when
/// first, how often in words, and what. None for every other reminder, and where the end comes before
/// the first one.
pub fn parse_every(text: &str, now: DateTime<Local>) -> Option<Often> {
    // ("Every hour from nine to five" has a beginning, too: not known here.)
    static BEGINS: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:from|starting|beginning|between|ab|von|zwischen) (?:at |um )?(?:\d|tomorrow\b|morgen\b|(?:one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|noon|eins|zwei|drei|vier|fünf|sechs|sieben|acht|neun|zehn|elf|zwölf)\b)"));
    static KIND: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:a )?(?:recurring|repeating|regular) reminders?\b"));
    static FROM_NOW: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:from now on|starting now|ab (?:jetzt|sofort))\s*,?\s+"));
    let lower = text.trim().to_lowercase();
    let lower = FROM_NOW.replace(&lower, "");
    if let Some(clock) = the_time_every(&lower, now) {
        return Some(clock);
    }
    let lower = KIND.replace(&lower, "a reminder");
    let c = REQUEST.captures(&lower)?;
    let Stretch { mins, begins, end, open, rest } = stretch(c.name("rest")?.as_str(), now)?;
    let code = every_code(mins, end);
    // (What comes every few days has a time of day: his own, or nine as every other reminder.)
    let (first, rest) = match begins {
        Some(at) => (at, rest),
        None if mins > 1440 => parse_when(&rest, now).or_else(|| Some((next_occurrence(127, NaiveTime::from_hms_opt(9, 0, 0)?, now)?, rest.clone())))?,
        None => (next_of(code, now)?, rest),
    };
    let (what, repeat) = (clean_message(&rest, text), so_often((mins, end), now));
    // (Only what the tool reads again as it was meant.)
    let reads = every_in(&repeat.to_lowercase(), now).is_some_and(|(again, _)| again == code);
    let good = reads && !what.is_empty() && !BEGINS.is_match(&rest) && end.is_none_or(|end| first <= end);
    good.then_some(Often { first, repeat, what, open })
}

/// Whether nobody seems to be at the PC: half an hour without a key or the mouse, nobody before the
/// camera, and nothing that plays.
async fn nobody_there() -> bool {
    let still = crate::platform::idle_seconds().is_some_and(|secs| secs > 1800) || crate::away_mode::desktop_locked();
    still && crate::room_camera::reading().present != Some(true) && !crate::music::is_playing().await
}

/// What `repeat` asks for (a mask of weekdays, their names, "month" or "year", "every 30 minutes until
/// 18:00"), with the day and the time `due` holds.
pub fn code_of(repeat: &Value, due: DateTime<Local>) -> Option<i64> {
    if let Some((code, _)) = repeat.as_str().and_then(|said| every_in(&said.to_lowercase(), Local::now())) {
        return Some(code);
    }
    // ("Every month on the first Monday", "… on the last day", "every year on the last Sunday in October", as
    // `repeats` tells it.)
    let said = repeat.as_str().map(str::to_lowercase);
    if let Some(day) = said.as_deref().and_then(|said| ["every month on the ", "every year on the "].iter().find_map(|lead| said.trim().strip_prefix(lead))) {
        if day == "last day" {
            return Some(date_code(31, 0, due.time()));
        }
        let (nth, day) = day.split_once(' ')?;
        let nth = COUNTS.iter().position(|count| *count == nth)? as u32 + 1;
        let (day, month) = match day.split_once(" in ") {
            Some((day, month)) => (day, crate::weather_history::month_of(month)?),
            None => (day, COUNTED),
        };
        return Some(date_code(nth, month, due.time()) | 1 << crate::pim::weekday_named(day)?.num_days_from_monday());
    }
    match repeat.as_str().map(str::trim) {
        Some("year" | "yearly" | "annually" | "every year") => Some(date_code(due.day(), due.month(), due.time())),
        Some("month" | "monthly" | "every month") => Some(date_code(due.day(), 0, due.time())),
        _ => repeat.as_u64().map(|mask| mask as u8).or_else(|| days_mask(repeat.as_str()?)).filter(|mask| *mask != 0).map(|mask| repeat_code(mask, due.time())),
    }
}

fn code_tod(code: i64) -> NaiveTime {
    let mins = (code >> 8 & 0xfff) as u32;
    NaiveTime::from_hms_opt(mins / 60 % 24, mins % 60, 0).unwrap_or_default()
}

const DAYS: &str = r"\b(?:(?:every|each|jeden|jede)\s+(?P<days>[a-zäöüß]+(?:\s*(?:,|and|und|&)\s*[a-zäöüß]+)*)|(?:on\s+)?(?P<d2>daily|weekdays|weekends|mondays|tuesdays|wednesdays|thursdays|fridays|saturdays|sundays|täglich|taeglich|werktags|wochentags|montags|dienstags|mittwochs|donnerstags|freitags|samstags|sonntags))";
const TIME: &str = r"(?:at|um|gegen)\s+(?P<h>\d{1,2})(?:[:.](?P<m>\d{2}))?\s*(?P<ampm>a\.?m\.?|p\.?m\.?|uhr|o'?clock)?";
static REPEAT: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"{DAYS}(?:\s+(?:in the\s+)?(?P<part>morning|afternoon|evening|night|morgen|nachmittag|abend|nacht)\b)?(?:\s+{TIME})?")));
/// "Remind me at 5 to leave every day": the time apart from the days.
static TIME_APART: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"\b{TIME}")));

/// The days of an alarm that repeats: "every weekday", "jeden Samstag", "every morning", "daily".
pub fn days_said(lower: &str) -> Option<u8> {
    static SAID: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"{DAYS}\b")));
    let c = SAID.captures(lower)?;
    let days = c.name("days").or(c.name("d2"))?.as_str();
    if matches!(days, "morning" | "evening" | "night" | "morgen" | "abend" | "nacht") { Some(127) } else { days_mask(days) }
}

/// "every weekday at 7 remind me to take my vitamins": (days, time of day, what). None when it
/// repeats nothing or says no time.
pub fn parse_repeating(text: &str) -> Option<(u8, NaiveTime, String)> {
    let lower = crate::listening_lock::times_in_figures(text, &["at", "um", "gegen"]).unwrap_or_else(|| text.to_string()).trim().to_lowercase();
    let c = REPEAT.captures(&lower)?;
    // ("Tomorrow at 9 about the daily standup", "at 5 to check the weekends schedule": a word of
    // the task. "On the weekends" and "daily at 9" are days.)
    static OF_TASK: LazyLock<Regex> = LazyLock::new(|| {
        re(r"\b(?:tomorrow|today|tonight|morgen|heute)\b.*\b(?:about|to|for|of|that|an|ans|zu|dass|wegen)\b.*$|\b(?:(?P<by>\w+) )?(?:the|my|our|your|his|her|their|a|this|that|der|die|das|den|dem|mein\w*|unser\w*)\s*$")
    });
    if c.name("d2").is_some() && c.name("h").is_none() && OF_TASK.captures(&lower[..c.get(0)?.start()]).is_some_and(|c| c.name("by").is_none_or(|by| !matches!(by.as_str(), "on" | "at" | "during" | "over" | "an"))) {
        return None;
    }
    let mut rest = lower.clone();
    rest.replace_range(c.get(0)?.range(), " ");
    let bare = rest.clone();
    let apart = if c.name("h").is_none() { TIME_APART.captures(&bare) } else { None };
    if let Some(time) = apart.as_ref().and_then(|c| c.get(0)) {
        rest.replace_range(time.range(), " ");
    }
    // ("Every evening" is every day's. Without a time it is nine, or its part of the day.)
    let days = c.name("days").or(c.name("d2"))?.as_str();
    let part = |word: &str| Some(match word { "morning" | "morgen" => 8, "afternoon" | "nachmittag" => 15, "evening" | "abend" => 19, "night" | "nacht" => 21, _ => return None });
    let of_day = part(days).or_else(|| part(c.name("part")?.as_str()));
    let mask = if part(days).is_some() { 127 } else { days_mask(days)? };
    let c = apart.unwrap_or(c);
    let hour = c.name("h").map_or("", |h| h.as_str());
    let mut h: u32 = if hour.is_empty() { of_day.unwrap_or(9) } else { hour.parse().ok()? };
    let m: u32 = c.name("m").map_or(Some(0), |m| m.as_str().parse().ok())?;
    match c.name("ampm").map_or("", |a| a.as_str()).chars().next() {
        Some('p') if h < 12 => h += 12,
        Some('a') if h == 12 => h = 0,
        Some('a') => {}
        // ("Every day at 3" is the afternoon's, "every evening at 7" the evening's.)
        _ if (1..12).contains(&h) && !hour.starts_with('0') && (h < 6 && of_day != Some(8) || of_day.is_some_and(|part| part > 12)) => h += 12,
        _ => {}
    }
    let tod = NaiveTime::from_hms_opt(h, m, 0)?;
    let rest = REQUEST.captures(rest.trim())?.name("rest")?.as_str().to_string();
    let message = clean_message(&rest, text);
    Some((mask, tod, if message.is_empty() { "the thing you asked me to remind you about".into() } else { message }))
}

/// "Remind me every first Monday of the month to pay the rent", "… on the last day of every month",
/// "erinner mich am letzten Freitag jedes Monats an die Miete": (how it repeats, the first time, what).
pub fn parse_nth(text: &str, now: DateTime<Local>) -> Option<(String, DateTime<Local>, String)> {
    static NTH: LazyLock<[Regex; 2]> = LazyLock::new(|| {
        [
            re(concat!(
                r"(?i)\b(?:(?:on )?(?P<each>every |each )?(?:(?:month|year) on )?(?:the )?(?P<nth>first|second|third|fourth|last|1st|2nd|3rd|4th) (?P<day>(?:mon|tues|wednes|thurs|fri|satur|sun)?day)(?: (?:of|in) (?P<of>the|every|each) month)?",
                r"|(?:at|by) the (?P<end>end) of (?:every|each) month|every month at the end(?: of the month)?)\b"
            )),
            re(concat!(
                r"(?i)\b(?:(?P<each>(?:jeden monat|jedes jahr) am |(?:an )?jede[nm] |am )(?P<nth>ersten|zweiten|dritten|vierten|letzten) (?P<day>(?:mon|diens|donners|frei|sams|sonn)?tag|mittwoch|sonnabend)(?: (?:im|des|(?P<of>jedes|jeden|eines jeden)) monats?)?",
                r"|(?:am|zum) (?P<end>ende) (?:jedes|eines jeden) monats|jeden monat am ende|jeden (?P<start>(?:monats)?ersten)(?: (?:im|des) monats?)?)\b"
            )),
        ]
    });
    let (c, german) = NTH.iter().zip([false, true]).find_map(|(pattern, german)| Some((pattern.captures(text)?, german)))?;
    let said = c[0].to_lowercase();
    let part = |name: &str| c.name(name).map_or(String::new(), |part| part.as_str().to_lowercase());
    let (nth, day, monthly) = (part("nth"), part("day"), said.contains("month") || said.contains("monat"));
    let mut each = nth.is_empty() || ["every", "each", "jede"].iter().any(|each| said.contains(each));
    let before = &text[..c.get(0)?.start()];
    let mut behind = &text[c.get(0)?.end()..];
    // ("… cancel the gym that charges at the end of every month": words of the task itself. And a quarter or a
    // term is nothing he counts by.)
    static ITS_TASKS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:to|an|daran)\b.*\b(?:that|which|who|whose|what|when|where|because|was|wenn|weil)\s+(?:\S+\s+){1,6}$"));
    static OF_ELSE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^\s+(?:(?:of|in)\s+(?:the|every|each)|im|des|jedes|jeden)\s+(?:quarter|term|semester|season|quartals?|halbjahr(?:es)?|semesters)\b"));
    if ITS_TASKS.is_match(before) || OF_ELSE.is_match(behind) {
        return None;
    }
    let count = match nth.as_str() {
        "first" | "1st" | "ersten" => 1,
        "second" | "2nd" | "zweiten" => 2,
        "third" | "3rd" | "dritten" => 3,
        "fourth" | "4th" | "vierten" => 4,
        _ => 5,
    };
    // ("Every last Sunday in October", "every last Friday of the year": once a year.)
    static OF_ONE: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(r"(?i)^\s+(?:(?:in|of|im)\s+(?P<month>{})|(?:of|in)\s+(?:the|every|each)\s+year|(?:im|des|jedes)\s+jahr(?:es)?)\b", crate::weather_history::MONTHS))
    });
    static EACH_YEAR: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^,?\s+(?:of\s+)?(?:(?:every|each)\s+year|yearly|annually|jedes\s+jahr(?:es)?|jährlich)\b"));
    let of_year = if count == 5 { 12 } else { 1 };
    let month = match OF_ONE.captures(behind) {
        Some(one) => {
            behind = &behind[one.get(0)?.end()..];
            if let Some(year) = EACH_YEAR.find(behind) {
                (behind, each) = (&behind[year.end()..], true);
            }
            Some(one.name("month").map_or(Some(of_year), |month| crate::weather_history::month_of(&month.as_str().to_lowercase()))?)
        }
        // ("Every year on the last Friday before Christmas": no month he counts in.)
        None if said.contains("year on") || said.starts_with("jedes jahr") => {
            let next = behind.split_whitespace().next().unwrap_or_default().to_lowercase();
            Some((!["of", "in", "before", "after", "im", "des", "vor", "nach"].contains(&next.as_str())).then_some(of_year)?)
        }
        None => None,
    };
    // ("On the first Monday of the month" comes once.)
    if !each {
        return None;
    }
    if month.is_some() && matches!(day.as_str(), "" | "day" | "tag") {
        return None;
    }
    let (repeat, month_day): (String, Option<u32>) = if nth.is_empty() {
        // ("Jeden Ersten an die Miete", but not "jeden ersten Advent".)
        let next = behind.split_whitespace().next().unwrap_or_default().trim_matches(',').to_lowercase();
        let first = !part("start").is_empty();
        if first && !matches!(next.as_str(), "" | "an" | "ans" | "daran" | "dran" | "um" | "zu" | "gegen" | "morgens" | "abends" | "erinner" | "erinnere") {
            return None;
        }
        if first { ("month".into(), Some(1)) } else { ("every month on the last day".into(), Some(31)) }
    } else if matches!(day.as_str(), "day" | "tag") {
        match count {
            1 if monthly => ("month".into(), Some(1)),
            5 if monthly => ("every month on the last day".into(), Some(31)),
            _ => return None,
        }
    } else {
        // ("Every third Friday" may as well be every three weeks.)
        if !monthly && month.is_none() && ![1, 5].contains(&count) {
            return None;
        }
        let day = format!("{} {}", COUNTS[count as usize - 1], repeat_label(1 << crate::pim::weekday_named(&day)?.num_days_from_monday()).trim_start_matches("every ").to_lowercase());
        (month.map_or(format!("every month on the {day}"), |month| format!("every year on the {day} in {}", crate::calc::MONTHS[month as usize - 1].0)), None)
    };
    // The first of them, by its date, and the rest is a reminder like any other.
    let today = now.date_naive();
    let date = (0..=12).find_map(|months| {
        let first = today.with_day(1)?.checked_add_months(chrono::Months::new(months))?;
        if month.is_some_and(|month| first.month() != month) {
            return None;
        }
        let date = match month_day {
            Some(day) => (0..4).find_map(|less| first.with_day(day - less))?,
            None => counted(count, crate::pim::weekday_named(&day)?, first)?,
        };
        (date >= today).then_some(date)
    })?;
    let dated = format!("{before}{} {}{behind}", if german { "am" } else { "on" }, crate::later::the_date(date, german));
    let dated = straight(&dated).unwrap_or(dated);
    let (due, what) = parse_request(&dated, now)?;
    let due = next_of(code_of(&json!(repeat), due)?, now)?;
    Some((repeat, due, what))
}

/// "Remind me every year on the 5th of March to buy flowers", "remind me on the 1st of every
/// month to pay the rent": ("year" or "month", the first time, what).
pub fn parse_dated(text: &str, now: DateTime<Local>) -> Option<(&'static str, DateTime<Local>, String)> {
    static FIRST: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:on\s+)?(?:every|each)\s+(?P<day>first|\d{1,2}(?:st|nd|rd|th))\s+(?:day\s+)?of\s+the\s+month\b"));
    static EACH: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:of\s+)?(?:(?:every|each|jede[sn]?)\s+(?P<a>year|month|jahr(?:es)?|monat(?:s)?)|(?P<b>yearly|annually|monthly|jährlich|monatlich))\b"));
    // It is the order's own beside its date or right after "remind me": "what I pay every month"
    // is the task.
    static BEFORE: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"(?i)(?:^|\b(?:me|mich|reminder|erinnerung|please|bitte|jai)|\d(?:st|nd|rd|th|\.)?|\b(?:first|{}))[\s,]*$", crate::weather_history::MONTHS)));
    static BEHIND: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"(?i)^[\s,]*(?:(?:on|at|am|um|the|der|den)\s+)*(?:\d|first|{})", crate::weather_history::MONTHS)));
    let text = FIRST.replace(text, |c: &regex::Captures| format!("on the {} of every month", if c["day"].eq_ignore_ascii_case("first") { "1st" } else { &c["day"] }));
    let c = EACH.captures(&text)?;
    // ("On the fifteenth of every month", "jeden Monat am ersten": its day in words.)
    let in_figures = |text: &str, lead: &str, last: bool| {
        let (front, words) = if last { text.trim_end().rsplit_once(lead)? } else { ("", text.trim_start().strip_prefix(lead.trim_start())?) };
        let words: Vec<&str> = words.split_whitespace().collect();
        (1..=words.len().min(2)).rev().filter(|n| !last || *n == words.len()).find_map(|n| {
            let day = crate::calc::ordinal_digits(&words[..n].join(" "));
            let day = day.strip_suffix("th")?.parse::<u32>().ok()?;
            Some(format!("{front}{lead}{day}{} {}", if lead == " am " { "." } else { "th" }, words[n..].join(" ")))
        })
    };
    let told = |text: &str, last: bool| [" on the ", " the ", " am "].iter().find_map(|lead| in_figures(text, lead, last)).unwrap_or_else(|| text.to_string());
    let (before, behind) = (told(&text[..c.get(0)?.start()], true), told(&text[c.get(0)?.end()..], false));
    let (before, behind) = (before.as_str(), behind.as_str());
    if !BEFORE.is_match(before) && !BEHIND.is_match(behind) {
        return None;
    }
    let each = if c.name("a").or(c.name("b"))?.as_str().to_lowercase().starts_with('m') { "month" } else { "year" };
    // ("Every year on March 5th remind me to buy flowers": its date stands first.)
    static AT_ITS_END: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^[\s,]*(?P<date>.+?)[\s,]+(?P<order>(?:please\s+)?remind\s+me\s.+|(?:bitte\s+)?erinnere?\s+mich\s.+)$"));
    let said = match AT_ITS_END.captures(behind).filter(|_| before.trim().is_empty()) {
        Some(c) => format!("{} {}", &c["order"], &c["date"]),
        None => format!("{} {}", before.trim_end(), behind.trim_start()),
    };
    // ("Remind me every month to pay the rent": on the first, at nine as every other reminder.)
    static DATED: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"(?i)\b(?:\d{{1,2}}(?:st|nd|rd|th|\.)|first|{})(?:\W|$)", crate::weather_history::MONTHS)));
    let at_nine = || match (DATED.is_match(&said), each) {
        (true, _) => parse_request(&format!("{said} at nine"), now),
        (false, "month") => parse_request(&format!("{said} on the 1st at nine"), now),
        _ => None,
    };
    let (due, what) = parse_request(&said, now).or_else(at_nine)?;
    Some((each, due, what))
}

/// A question about his reminders: ("list" or "next", the day he asks about).
pub fn asked(s: &str) -> Option<(&'static str, Option<String>)> {
    static ASK: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:(?:(?:can you |could you |please )*(?:what are|what|whats|what is|which|when is|whens|list|show|read|check|see|tell me|give me|go through|lets go through|let me see|how many|do i (?:still )?have|have i got|did i (?:set|leave|make)(?: myself)?|are there|open|display)(?: me| us)?(?: out| up| about)?) )?(?:any |all |of |my |the |those |set |pending |upcoming |current |active |remaining )*(?:(?P<next>next )reminder|reminders)(?: (?:do i still have|do i have|did i set|have i set|have i got|are there|are|set|left|open|pending|up|coming up|coming|scheduled|there))*(?P<day>(?: (?:for|on|this|next|later|today|tomorrow|tonight|week|weekend|\w+day))+)?$|^(?:wie viele|welche|was sind|habe ich|gibt es) (?:meine )?(?:noch )?(?:offene |offenen )?erinnerungen(?: habe ich| gibt es| stehen an)?(?P<tag>(?: (?:für|am|heute|morgen|diese|nächste|woche|\w+tag|mittwoch))+)?$")
    });
    // ("Did I tell you to remind me of anything today?")
    static OTHERWISE: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:did i (?:tell|ask) you to remind me (?:of|about) (?:anything|something)|is there (?:anything|something) (?:(?:that )?i should be reminded (?:of|about)|(?:that )?you (?:should|need to|have to|were going to) remind me (?:of|about))|what (?:should|were|do) you (?:going to |have to |supposed to )?remind me (?:of|about)|woran sollst du mich erinnern)(?: (?P<day>today|tomorrow|tonight|this week|heute|morgen))?$")
    });
    if let Some(c) = OTHERWISE.captures(s.trim()) {
        return Some(("list", c.name("day").and_then(|day| crate::integration_router::day_phrase(day.as_str()))));
    }
    // ("What are reminders for" asks about something else.)
    let c = ASK.captures(s.trim()).filter(|_| ![" for", " on", " this", " für", " am"].iter().any(|open| s.trim().ends_with(open)))?;
    let day = c.name("day").or(c.name("tag")).and_then(|day| crate::integration_router::day_phrase(day.as_str()));
    Some((if c.name("next").is_some() { "next" } else { "list" }, day))
}

/// "what are my recurring reminders", "welche wiederkehrenden erinnerungen habe ich".
pub fn asks_recurring(s: &str) -> bool {
    static ASK: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:(?:what are|list|show|read|whats|what s)(?: me)? (?:my|all|the|all my) (?:recurring|repeating|regular) reminders|(?:what|which) (?:recurring|repeating) reminders do i have|(?:what|which) reminders (?:are (?:recurring|repeating)|repeat|(?:keep )?com(?:e|ing) back)|welche erinnerungen wiederholen sich|(?:welche|zeig(?: mir)?|liste) (?:meine |die )?(?:wiederkehrenden|regelmäßigen|regelmaessigen|wiederholenden) erinnerungen(?: habe ich)?)$")
    });
    ASK.is_match(s.trim())
}

/// "cancel the Monday reminder", "delete the vitamins reminder", "lösche die Erinnerung am
/// Montag": the words that name it.
pub fn cancel_words(s: &str) -> Option<String> {
    static CANCEL: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:cancel|delete|remove|stop|lösche|lösch|entferne|streiche)\s+(?:the\s+|my\s+|die\s+|meine\s+|den\s+|das\s+)?(?:(?:recurring|repeating|wiederkehrende|wiederholende)\s+)?(?:(?P<a>[a-zäöüß]+(?:\s+[a-zäöüß]+){0,2})\s+(?:reminders?|erinnerung)|(?:reminders?|erinnerung)\s+(?:on|for|am|für|zu|an)\s+(?P<b>[a-zäöüß]+))$")
    });
    // "Stop reminding me to drink water", "don't remind me anymore", "no more water reminders". Without
    // a word of which: the one he told of last, or the only one.
    static STOP: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:(?:you can |you may )?(?:stop|quit) reminding me(?: (?:to|about|of) (?P<a>.+?))?(?: (?:every|each) .+)?(?: anymore| any ?more| any longer| again| now)?",
            r"|(?:don ?t|do not|never|you (?:don ?t|do not) (?:have|need) to|no need to) remind me(?: (?:(?:to|about|of) (?P<b>.+?)|(?:every|each) .+?))?(?: anymore| any ?more| any longer| again| of (?P<c>it|that))",
            r"|(?:don ?t|do not|never|you (?:don ?t|do not) (?:have|need) to|no need to) remind me (?:to|about|of) (?P<d>.+)",
            r"|no more (?P<e>.+?) reminders|no more reminders (?:about|for|of|to) (?P<f>.+)|(?P<all>no more reminders|keine erinnerungen mehr)",
            r"|(?P<clock>(?:stop|quit) (?:telling me|announcing|saying) (?:the time|what time it is)(?: (?:every|each) .+)?|(?:don ?t|do not) tell me the time (?:every .+|any ?more)|sag mir nicht mehr die uhrzeit|hör auf mir (?:(?:jede|alle) .+ )?die uhrzeit zu sagen)",
            // ("Tell me to drink water every hour" is kept as one, too.)
            r"|(?:stop|quit) telling me to (?P<k>.+?) (?:every|each) .+",
            r"|hör(?:e)? auf(?: damit)? mich (?:(?:ans?|daran)(?: die| das| den| meinen?)? (?P<g>.+?) )?zu erinnern|erinnere? mich nicht mehr(?: (?:ans?|daran)(?: die| das| den| meinen?)? (?P<h>.+))?",
            r"|keine erinnerungen mehr (?:ans?|daran)(?: die| das| den| meinen?)? (?P<i>.+)|(?:lösche?|streiche?|entferne?|beende?) (?:die |meine )?erinnerung (?:ans?|daran)(?: die| das| den| meinen?)? (?P<j>.+))$"
        ))
    });
    if let Some(c) = STOP.captures(s.trim()) {
        let which = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k"].iter().find_map(|name| c.name(name)).map(|which| which.as_str());
        return Some(if c.name("all").is_some() { "all" } else if c.name("clock").is_some() { THE_TIME } else { which.unwrap_or("that") }.to_string());
    }
    let c = CANCEL.captures(s.trim())?;
    let w = c.name("a").or(c.name("b"))?.as_str();
    (!matches!(w, "all" | "alle" | "my" | "the" | "next" | "last")).then(|| w.to_string())
}

static REQUEST: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:jai\s*,?\s*)?(?:please\s+|bitte\s+|can you\s+|could you\s+|kannst du\s+|kannst du mich\s+)?(?:remind me|ping me|(?:don'?t|don t|do not|never) let me forget|make sure (?:that )?i (?:don'?t|don t|do not) forget|(?:set|create|add|make|put in|give me)(?: me)?(?: up)?(?: a| another| the)?(?: new)? reminder|erinnere mich|erinner mich|erinnere|(?:stelle?|erstelle?|mache?|setze?)(?: mir)?(?: bitte)? eine(?: neue)? erinnerung)\b(?P<rest>.*)$")
});

/// A reminder asked for in another order of words, as "remind me …" has it: the time in front ("at
/// six, remind me to stretch"), "tell me in ten minutes to check the oven", "I need a reminder to
/// …", "kannst du mich um sechs an die Wäsche erinnern". None for every other sentence.
pub(crate) fn straight(text: &str) -> Option<String> {
    const HEAD: &str = r"(?i)^(?:(?:(?:hey|ok|okay) )?(?:jai|jay)[,\s]+|(?:please|bitte),? )*";
    static FIRST: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(r"{HEAD}(?:(?:can|could|will|would) you |(?:kannst|könntest) du )?(?P<when>.{{2,45}}?),? (?:(?:please|bitte|then|dann|also|can you|could you|will you|would you|i (?:want|need|would like) you to),? )*(?P<ask>remind me|tell me|erinnere? mich)\b(?P<what>.*)$"))
    });
    static TELL: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(r"{HEAD}(?:(?:can|could|will|would) you (?:please )?)?(?:tell me|let me know|(?:give me a |)(?:shout|nudge|ping|poke|heads[- ]up)(?: me)?|(?P<de>sag mir|gib mir)(?: bescheid)?) (?:(?P<to>to .+)|(?P<when>.{{3,45}}?)(?: bescheid)?(?:,? (?P<what>(?:to|that|dass) .+))?)$"))
    });
    static WANTED: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(r"{HEAD}(?:i(?: need| want| would like| d like|['’]d like) (?:(?:a|another) reminder|to be reminded|you to remind me)|(?P<de>lass mich nicht vergessen))\b,? (?P<what>.+)$"))
    });
    static LAST: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(r"{HEAD}(?:(?:kannst|könntest|würdest|magst|willst) du mich (?:bitte )?(?P<what>.+?) erinnern|ich (?:will|möchte|muss|würde gerne?) (?P<his>.+?) erinnert werden)\b(?P<more>.*)$"))
    });
    let text = text.trim().trim_end_matches(['.', '!', '?', ' ']);
    let lower = text.to_lowercase();
    if !["remind", "erinner", "tell me", "let me know", "sag mir", "gib mir", "vergessen", "shout", "nudge", "poke", "ping", "heads"].iter().any(|word| lower.contains(word)) {
        return None;
    }
    // ("Set a daily reminder at six to drink", "erstelle eine wöchentliche Erinnerung …": how often, behind it.)
    static OFTEN: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"(?i)^(?P<ask>(?:.*? )?(?:set|create|add|make|put in|give|need|want|stelle?|erstelle?|mache?|setze?)(?: up| in| me| mir| bitte)*) (?:(?:an?|another|eine)(?: new| neue)? )?",
            r"(?:(?P<hour>hourly|stündliche)|(?P<day>daily|tägliche)|(?P<week>weekly|wöchentliche)|(?P<month>monthly|monatliche)|yearly|annual|jährliche) (?:reminder|(?P<de>erinnerung))\b(?P<more>.*)$"
        ))
    });
    if let Some(c) = OFTEN.captures(text).filter(|c| every_said(&c["more"]).is_none()) {
        let (what, every) = if c.name("de").is_some() { ("eine Erinnerung", ["jede Stunde", "jeden Tag", "jede Woche", "jeden Monat", "jedes Jahr"]) } else { ("a reminder", ["every hour", "every day", "every week", "every month", "every year"]) };
        let often = ["hour", "day", "week", "month"].iter().position(|often| c.name(often).is_some()).unwrap_or(4);
        let turned = format!("{} {what} {}{}", &c["ask"], every[often], &c["more"]);
        return Some(straight(&turned).unwrap_or(turned));
    }
    let now = Local::now();
    // (The words are a time and nothing else.)
    let a_time = |words: &str| {
        let left = |rest: String| rest.split_whitespace().any(|word| !matches!(word.trim_matches(|c: char| !c.is_alphanumeric()), "" | "on" | "at" | "um" | "am" | "uhr" | "oclock" | "o'clock"));
        parse_when(words, now).is_some_and(|(_, rest)| !left(rest)) || parse_repeating(&format!("remind me {words} to rest")).is_some_and(|(.., what)| what == "rest") || every_in(&words.to_lowercase(), now).is_some_and(|(_, rest)| !left(rest))
    };
    // ("At six tell me to stretch", but not "at six tell me the news".)
    let tells = |c: &regex::Captures| c["ask"].eq_ignore_ascii_case("tell me");
    if let Some(c) = FIRST.captures(text).filter(|c| (!tells(c) || c["what"].starts_with(" to ")) && a_time(&c["when"])) {
        return Some(format!("{} {}{}", if tells(&c) { "remind me" } else { &c["ask"] }, &c["when"], &c["what"]));
    }
    if let Some(c) = TELL.captures(text) {
        let ask = if c.name("de").is_some() { "erinnere mich" } else { "remind me" };
        let turned = match (c.name("to"), c.name("when")) {
            (Some(to), _) => Some(format!("{ask} {}", to.as_str())).filter(|turned| parse_request(turned, now).is_some() || parse_every(turned, now).is_some()),
            (_, Some(when)) => a_time(when.as_str()).then(|| format!("{ask} {} {}", when.as_str(), c.name("what").map_or("", |what| what.as_str())).trim().to_string()),
            _ => None,
        };
        return turned;
    }
    // ("Remind me after ten minutes to call Max.")
    static AFTER: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?P<ask>(?:.*\b)?(?:remind me|erinnere? mich)) (?:after|nach) (?P<span>(?:[a-zäöüß]+ )?(?:\d+|[a-zäöüß]+) (?:min(?:ute)?s?|hours?|minuten?|stunden?)\b.*)$"));
    if let Some(c) = AFTER.captures(text) {
        return Some(format!("{} in {}", &c["ask"], &c["span"])).filter(|turned| parse_request(turned, now).is_some());
    }
    if let Some(c) = WANTED.captures(text) {
        return Some(if c.name("de").is_some() { format!("erinnere mich daran, {}", &c["what"]) } else { format!("remind me {}", &c["what"]) });
    }
    LAST.captures(text).map(|c| format!("erinnere mich {}{}", c.name("what").or(c.name("his")).map_or("", |what| what.as_str()), &c["more"]))
}

/// Whether the day at `at` is one of the task's: "the tickets for next week", "to pack for
/// Friday", "about tomorrow's test". ("A reminder for Friday" is for that day.)
fn of_task(text: &str, at: &std::ops::Range<usize>) -> bool {
    static BEFORE: LazyLock<Regex> = LazyLock::new(|| re(r"(?:^|\s)(?P<by>\S+)\s+(?:for|of|about|after|für|fuer|von|vom|über)\s+(?:the\s+|den\s+|die\s+|das\s+)?$"));
    text[at.end..].starts_with(['\'', '’'])
        || BEFORE.captures(&text[..at.start]).is_some_and(|c| !matches!(c["by"].trim_end_matches('s'), "reminder" | "erinnerung" | "alarm" | "wecker" | "timer" | "me" | "mich"))
}

/// Whether the days at `days` of a sentence say when its reminder comes, and not what it is about: they follow the order at once ("remind
/// me at six on Mondays and Fridays …"), or end it behind an "on" where nothing before them says when ("… water the plants on Monday and
/// Thursday"). "Remind me to ask if the shop opens Monday to Saturday" has none. An alarm is about nothing.
pub(crate) fn says_its_days(s: &str, days: std::ops::Range<usize>) -> bool {
    static REMINDS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:remind me|erinnere? mich|reminder|erinnerung)\b"));
    static AT_ONCE: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"(?i)^(?:please |bitte )?(?:remind me|erinnere? mich|(?:set|make|create|add|stelle?) .{0,24}?(?:reminder|erinnerung))",
            r"(?: (?:at|um|gegen) (?:half past |quarter (?:to|past) |halb |viertel (?:vor|nach) )?\S+(?: (?:am|pm|uhr|o['’]?clock|thirty|fifteen))?)?(?: (?:on|am|for|für))?$"
        ))
    });
    static ENDS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:(?:at|um|gegen) .{1,24})?[.!]*$"));
    static ON: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:on|am|every|each|jeden|jede)\b|\b(?:mon|tues|wednes|thurs|fri|satur|sun)days\b|\b(?:\p{L}+tags|mittwochs)\b"));
    static SAYS: LazyLock<Regex> = LazyLock::new(|| {
        re(r"(?i)\b(?:that|if|whether|when|what|which|how|who|dass|ob|wann|was|wie|wer|tomorrow|today|tonight|morgen|heute|(?:mon|tues|wednes|thurs|fri|satur|sun)day|(?:mon|diens|donners|frei|sams|sonn)tag|mittwoch|in \S+ (?:minutes?|hours?|days?|weeks?|minuten?|stunden?|tagen?|wochen?))\b")
    });
    if !REMINDS.is_match(s) {
        return true;
    }
    let (before, said, behind) = (s[..days.start].trim_end(), s[days.clone()].trim(), s[days.end..].trim());
    AT_ONCE.is_match(before) || ENDS.is_match(behind) && !SAYS.is_match(before) && (ON.is_match(said) || !behind.is_empty())
}

/// Whether the reminder these words ask for has its time.
pub(crate) fn says_when(text: &str) -> bool {
    let now = Local::now();
    straight(text).is_some_and(|plain| parse_request(&plain, now).is_some()) || parse_request(text, now).is_some() || parse_repeating(text).is_some() || parse_every(text, now).is_some()
}

/// When a time expression in `text` points to, and the text with that expression removed.
pub fn parse_when(text: &str, now: DateTime<Local>) -> Option<(DateTime<Local>, String)> {
    // ("A reminder for six to stretch": right behind the reminder a "for" is the time's.)
    // (But "a reminder for two birthday presents" counts them.)
    static FOR_HOUR: LazyLock<Regex> = LazyLock::new(|| re(r"^\s*(?:for|für) (?P<at>\d{1,2}(?::\d{2})?(?: ?(?:uhr|o'?clock|[ap]\.?m\b\.?))?)(?P<then>\s*(?:$|,|:(?:\s|$)|(?:to|that|about|today|tonight|tomorrow|this|next|every|on|in the|at night|please|sir|an|daran|dass|zum|heute|morgens?|abends|nachmittags|früh|am|nächste\w*|jeden|bitte|(?:mon|tues|wednes|thurs|fri|satur|sun)day|(?:mon|diens|donners|frei|sams|sonn)tag|mittwoch|sonnabend)\b))"));
    // ("For eight o'clock laundry": whatever follows. "Two eggs" are "2:00 eggs" by now.)
    static FOR_CLOCK: LazyLock<Regex> = LazyLock::new(|| re(r"^\s*(?:for|für) (?P<at>\d{1,2}(?::\d{2})?(?: ?(?:uhr|o'?clock|[ap]\.?m\b\.?))?)(?P<then>)"));
    static A_CLOCK: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^\s*(?:for|für) [^\s,]+ ?(?:uhr|o'?clock|[ap]\.?m)\b"));
    static MINUTES: LazyLock<Regex> = LazyLock::new(|| re(r"^\s*(?:for|für) \d{1,2}:(?:0[1-9]|[1-5]\d)"));
    let in_figures = |after: &[&str]| crate::listening_lock::times_in_figures(text, after).unwrap_or_else(|| text.to_string()).to_lowercase();
    let with_for_said = in_figures(&["for", "für"]);
    let sure = A_CLOCK.is_match(text) || MINUTES.is_match(&with_for_said);
    let mut lower = [(&*FOR_CLOCK, sure), (&*FOR_HOUR, true)].into_iter().find(|(hour, may)| *may && hour.is_match(&with_for_said)).map(|(hour, _)| hour).map_or_else(|| in_figures(&["at", "um", "gegen"]), |hour| hour.replace(&with_for_said, "at $at$then").into_owned());
    // ("A reminder for tomorrow to call Max": the "for" is the day's.)
    let with_for = |text: &str, at: std::ops::Range<usize>| at.start - ["for ", "für "].iter().find(|word| text[..at.start].ends_with(**word)).map_or(0, |word| word.len())..at.end;
    // (A time or a day, and then the task: "at 5 to plan next week".)
    let in_task = |before: &str| {
        static TASK: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:to|that|about|of|daran|dass|an|zu)\b"));
        [&*ABSOLUTE, &*NAMED_TIME, &*TOMORROW, &*WEEKDAY].iter().any(|said| said.find(before).is_some_and(|m| TASK.is_match(&before[m.end()..])))
    };
    // The day, whether it is the weekend's, and its hour when no time is said.
    let mut other = None;
    if let Some((c, span)) = OTHER_DAY.captures(&lower).and_then(|c| c.get(0).map(|m| m.range()).map(|span| (c, span))).filter(|(_, span)| !of_task(&lower, span) && !in_task(&lower[..span.start]) && !RELATIVE.is_match(&lower)) {
        let since_monday = now.weekday().num_days_from_monday() as i64;
        let weekend = c.name("end").is_some();
        let on = c.name("on").or(c.name("on2")).and_then(|day| crate::pim::weekday_named(day.as_str())).map_or(0, |day| day.num_days_from_monday() as i64);
        let days = if c.name("two").is_some() { 1 + i64::from(now.hour() >= 5) } else if weekend { (5 - since_monday).max(0) } else { 7 - since_monday + on };
        // ("This weekend", said on a Sunday: its evening.)
        other = Some((now.date_naive() + ChronoDuration::days(days), weekend, if weekend && since_monday == 6 { 19 } else { 9 }));
        let span = with_for(&lower, span);
        lower.replace_range(span, " ");
    }
    // ("Freitag Morgen" is Friday's morning.)
    let of_weekday = |start: usize| lower[..start].split_whitespace().next_back().is_some_and(|w| crate::pim::weekday_named(w).is_some());
    if let Some(c) = RELATIVE.captures(&lower) {
        let mut secs = if c.name("half").is_some() {
            let w = &c["half"];
            if w.contains("quarter") || w.contains("viertel") { 900 } else { 1800 }
        } else {
            let n = number(c.name("n1")?.as_str().trim_end_matches(" of"))?;
            let mut s = (n * unit_secs(c.name("u1")?.as_str())? as f64) as i64;
            if c.get(0)?.as_str().contains("and a half") {
                s += unit_secs(c.name("u1")?.as_str())? / 2;
            }
            if let (Some(n2), Some(u2)) = (c.name("n2"), c.name("u2")) {
                s += (number(n2.as_str())? * unit_secs(u2.as_str())? as f64) as i64;
            }
            s
        };
        secs = secs.max(1);
        let m = c.get(0)?;
        let rest = format!("{} {}", &lower[..m.start()], &lower[m.end()..]);
        return Some((now + ChronoDuration::seconds(secs), rest));
    }
    // (Its half of the day is not known: "at 3".)
    let mut either = false;
    // ("Book a table for 4 at 6 pm": the time is the "at"'s. A "for" alone needs more of a time
    // about it, or the reminder right before it.)
    let clock = |c: &regex::Captures| {
        let whole = ["m", "ampm", "part", "part2", "day", "day2"].iter().any(|n| c.name(n).is_some());
        let before = lower[..c.get(0).map_or(0, |m| m.start())].trim_end();
        &c["by"] != "for" || whole || before.ends_with("reminder")
    };
    let mut times: Vec<regex::Captures> = ABSOLUTE.captures_iter(&lower).filter(clock).collect();
    times.sort_by_key(|c| &c["by"] == "for");
    let timed = if let Some(c) = times.first() {
        let mut h: u32 = c["h"].parse().ok()?;
        let m: u32 = c.name("m").map_or(Some(0), |m| m.as_str().parse().ok())?;
        let said = |n: &str| c.name(n).map_or("", |m| m.as_str());
        let ampm = said("ampm").replace('.', "");
        let of_day = format!("{} {} {} {}", said("day"), said("part"), said("part2"), said("day2"));
        let has = |words: &[&str]| words.iter().any(|w| of_day.contains(w));
        let mut tomorrow = has(&["tomorrow"]) || [said("day"), said("day2")].iter().any(|d| d.starts_with("morgen")) && !of_weekday(c.get(0)?.start());
        let night = has(&["night", "nacht"]);
        if ampm.starts_with('p') && h < 12 || h < 12 && has(&["evening", "afternoon", "abend", "nachmittag"]) || (5..12).contains(&h) && night {
            h += 12;
        } else if h == 12 && (ampm.starts_with('a') || night) {
            h = 0;
        } else {
            let morning = has(&["morning", "früh", "frueh", "vormittag", "heute morgen", "am morgen", "morgens"]) || night;
            // (A plain "9:05" or "09:00" is a clock's; "9 Uhr" too, but nobody means 3 in the night.)
            either = (1..12).contains(&h) && !morning && !ampm.starts_with('a') && !c["h"].starts_with('0') && (h < 6 || ampm != "uhr");
        }
        // ("Tonight at 1" is in the coming night.)
        tomorrow |= night && h < 5 && now.hour() >= 5;
        Some((NaiveTime::from_hms_opt(h, m, 0)?, tomorrow, c.get(0)?.range()))
    } else if let Some(c) = NAMED_TIME.captures(&lower) {
        let (h, tomorrow) = match &c["name"] {
            "noon" | "midday" | "mittag" | "mittags" => (12, false),
            "midnight" | "mitternacht" => (0, true),
            "tonight" | "heute abend" => (20, false),
            "this evening" => (19, false),
            "this afternoon" | "heute nachmittag" | "in the afternoon" | "am nachmittag" => (15, false),
            "in the evening" | "am abend" => (19, false),
            "in the morning" => (8, false),
            "tomorrow afternoon" | "morgen nachmittag" => (15, true),
            "tomorrow evening" | "tomorrow night" | "morgen abend" => (19, true),
            _ => (8, true),
        };
        Some((NaiveTime::from_hms_opt(h, 0, 0)?, tomorrow || c.name("day").is_some(), c.get(0)?.range()))
    } else {
        // ("Tomorrow" alone is at 9, as a weekday is. "Heute Morgen", "am Morgen" is the morning.)
        TOMORROW
            .find_iter(&lower)
            .find(|m| !of_task(&lower, &m.range()) && !of_weekday(m.start()) && !["heute ", "am ", "guten ", "jeden "].iter().any(|before| lower[..m.start()].ends_with(before)))
            .and_then(|m| Some((NaiveTime::from_hms_opt(9, 0, 0)?, true, m.range())))
    };
    // The words once the time is out. A weekday among them ("on Monday", "Friday evening") is
    // the day, at 9 (or its part of the day) when no time was said.
    let mut rest = lower.clone();
    let mut timed = timed;
    let mut on_tomorrow = false;
    if let Some((_, tomorrow, span)) = &mut timed {
        on_tomorrow = *tomorrow && ["tomorrow", "morgen"].iter().any(|w| lower[span.clone()].contains(w));
        let whole = if ["at ", "um ", "gegen "].iter().any(|by| lower[span.start..].starts_with(by)) { span.clone() } else { with_for(&lower, span.clone()) };
        rest.replace_range(whole.clone(), &" ".repeat(whole.len()));
        // ("Tomorrow to call Max at 5": the day stands apart from its time.)
        if let Some(day) = TOMORROW.find(&rest).map(|m| m.range()).filter(|day| !*tomorrow && other.is_none() && rest[..day.start].trim().is_empty() && !of_task(&rest, day)) {
            rest.replace_range(day, " ");
            (*tomorrow, on_tomorrow) = (true, true);
        }
    }
    // ("On New Year's Eve at eleven", said at noon of that very day: tonight, not next year.)
    let evening = timed.as_ref().filter(|(time, tomorrow, _)| either && !tomorrow && time.hour() < 12 && *time <= now.time()).map(|(time, ..)| *time + ChronoDuration::hours(12)).filter(|time| *time > now.time());
    if let Some((date, range, time)) = evening.and_then(|time| on_date(&rest, time, now.naive_local(), false).map(|(date, range)| (date, range, time))).filter(|(date, ..)| *date == now.date_naive()) {
        rest.replace_range(range, " ");
        return Some((local_at(date, time)?, rest));
    }
    // ("On January 3 at 10", and without a time at 9.)
    let nine = NaiveTime::from_hms_opt(9, 0, 0)?;
    if let Some((date, range)) = on_date(&rest, timed.as_ref().map_or(nine, |(time, ..)| *time), now.naive_local(), timed.as_ref().is_some_and(|(_, tomorrow, _)| *tomorrow)) {
        let time = timed.map_or(nine, |(time, ..)| if either && time.hour() < 6 { time + ChronoDuration::hours(12) } else { time });
        rest.replace_range(range, " ");
        return Some((local_at(date, time)?, rest));
    }
    // (Tomorrow is tomorrow, whatever weekday the task names.)
    let day = other.map(|(date, _, hour)| (date, 0..0, hour)).or_else(|| if on_tomorrow { None } else { weekday(&rest, now.date_naive()) });
    let (mut time, tomorrow) = match timed {
        Some((time, tomorrow, _)) => (time, tomorrow),
        None => (NaiveTime::from_hms_opt(day.as_ref()?.2, 0, 0)?, false),
    };
    // (This evening, said later than that: in an hour.)
    if ["tonight", "this evening", "this afternoon", "heute abend", "heute nachmittag"].iter().any(|part| lower.contains(part)) && !tomorrow && day.is_none() && lower.find(|c: char| c.is_ascii_digit()).is_none() && now.time() >= time {
        return Some((now + ChronoDuration::hours(1), rest));
    }
    let noon = ChronoDuration::hours(12);
    let mut date = now.date_naive();
    if let Some((on, range, hour)) = &day {
        // "Friday evening at 7": 19:00.
        if *hour > 12 && time.hour() < 12 {
            time += noon;
            either = false;
        }
        date = *on;
        let range = with_for(&rest, range.clone());
        rest.replace_range(range, " ");
    } else if tomorrow {
        // (Said at one at night: the day that comes, he has not slept yet.)
        let rings = if either && time.hour() < 6 { time + noon } else { time };
        date += ChronoDuration::days(i64::from(now.hour() >= 5 || rings <= now.time()));
    }
    // "At 3" is the next time the clock shows it, and in the afternoon: nobody means the night,
    // unless it is night.
    if either {
        let another_day = tomorrow || day.is_some();
        let past = date.and_time(time) <= now.naive_local();
        let afternoon = if time.hour() < 6 { another_day || past || now.hour() >= 6 } else { !another_day && past && date.and_time(time) + noon > now.naive_local() };
        if afternoon {
            time += noon;
        }
    }
    // (Days on the calendar, not 24 hours each: the clocks may change in between.)
    if date.and_time(time) <= now.naive_local() && (!tomorrow || day.is_some()) {
        // (A Saturday that is over leaves the weekend its Sunday.)
        let weekend = other.is_some_and(|(day, weekend, _)| weekend && day.weekday() == chrono::Weekday::Sat);
        date += ChronoDuration::days(if day.is_some() && !weekend { 7 } else { 1 });
    }
    Some((Local.from_local_datetime(&date.and_time(time)).single()?, rest))
}

/// What to be reminded of, from what is left once the time is removed.
fn clean_message(rest: &str, original: &str) -> String {
    let mut s = rest.split_whitespace().collect::<Vec<_>>().join(" ");
    s = s.trim_matches(|c: char| matches!(c, ',' | '.' | '!' | '?' | ':') || c.is_whitespace()).to_string();
    // ("Create a reminder for the laundry at 8 pm": for a thing.)
    static FOR: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:for|für)\s+(?:(?:my|the|a|an|our|die|den|das|meine?n?)\s|\p{L}{4,}|[\p{L}\d]+\s\p{L}{3,})"));
    if ["for", "für", "on", "at", "to", "about", "please", "bitte", "sir"].contains(&s.as_str()) {
        return String::new();
    }
    if FOR.is_match(&s) {
        s = s.split_once(' ').map(|(_, thing)| thing.to_string()).unwrap_or(s);
    }

    for _ in 0..3 {
        for prefix in ["to ", "that ", "about ", "of ", "an ", "ans ", "daran, ", "daran ", "dass ", "zu ", "please ", "bitte ", "me to ", "mich an ", "mich "] {
            if let Some(r) = s.strip_prefix(prefix) {
                s = r.trim().to_string();
            }
        }
        for suffix in [" please", " bitte", " sir", " jai"] {
            if let Some(r) = s.strip_suffix(suffix) {
                s = r.trim().to_string();
            }
        }
    }
    let s = s.trim_matches(|c: char| c == ',' || c.is_whitespace()).to_string();
    // Restore Sir's capitalisation where the text is still found in the original.
    let restored = original
        .to_lowercase()
        .find(&s)
        .and_then(|i| original.get(i..i + s.len()))
        .map(str::to_string)
        .unwrap_or(s);
    restored.trim().to_string()
}

/// "When I'm back", "once I get back", "wenn ich zurück bin", "sobald ich wieder da bin".
static BACK: LazyLock<Regex> = LazyLock::new(|| {
    re(r",?\s*\b(?:when|once|as soon as|after) i(?:'m|’m|m| am| get| come) (?:back|home)(?: home| again)*(?: from (?:the |my )?[a-z]+)?\b|,?\s*\b(?:wenn|sobald) ich (?:wieder )?(?:nach hause komme|heimkomme|zuhause bin|zu hause bin|daheim bin)\b|,?\s*\b(?:when|once|as soon as) i return\b|,?\s*\b(?:wenn|sobald) ich (?:wieder )?(?:zurück|da) bin\b|,?\s*\b(?:wenn|sobald) ich (?:wieder )?zurückkomme\b")
});

/// A "remind me … when I'm back" request: what to be reminded of. None when it is not one, or
/// when it names a time ("remind me at six when I'm back" is the time's).
pub fn parse_back(text: &str) -> Option<String> {
    let lower = text.trim().to_lowercase();
    // ("When I get home, remind me to feed the cat.")
    static FRONT: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:jai|jay|hey jai|please|bitte),? )*(?P<when>(?:when|once|as soon as|after|wenn|sobald) (?:i|ich)\b.{2,40}?),? (?:(?:please|bitte|then|dann|can you|could you|will you|would you|i (?:want|need|would like) you to),? )*(?P<ask>remind me|erinnere? mich)\b"));
    let lower = FRONT.captures(&lower).map(|c| format!("{} {}{}", &c["ask"], &c["when"], &lower[c.get(0).map_or(0, |all| all.end())..])).unwrap_or(lower);
    let rest = REQUEST.captures(&lower)?.name("rest")?.as_str().to_string();
    let m = BACK.find(&rest)?;
    if parse_when(&rest, Local::now()).is_some() {
        return None;
    }
    // ("Back from football practice to call Max": where he was may be two words; "back from work
    // buy milk, eggs and bread" goes on at once.)
    static LONGER: LazyLock<Regex> = LazyLock::new(|| re(r"^ (?:practice|training|class|classes|lessons?|course|school|games?|match|stores?|shops?|office|gym|station|meeting|appointment|trip|house|place|camp|party|club|pool|court|field|market|cent(?:er|re)|concert|shopping|rehearsals?|shifts?|session|interview|lecture|workout|hospital|airport|library|pharmacy|festival|tournament|exam|hall|holidays?|vacation)\b,?"));
    let (before, behind) = (&rest[..m.start()], &rest[m.end()..]);
    let behind = match LONGER.find(behind).filter(|_| m.as_str().contains(" from ")) {
        Some(more) if more.end() < behind.len() || !before.trim().is_empty() => &behind[more.end()..],
        _ => behind,
    };
    let remaining = format!("{before} {behind}");
    Some(clean_message(&remaining, text)).filter(|message| !message.is_empty())
}

/// The reminders for when Sir is back, in the kit's store (they outlive a restart).
const BACK_KIND: &str = "when_back";

fn back_list() -> Vec<(String, String)> {
    crate::kit::list(BACK_KIND).into_iter().filter_map(|(key, value, _)| Some((key, value["text"].as_str()?.to_string()))).collect()
}

/// Whether Sir has just come back: he was away (keyboard and mouse still for five minutes, the
/// screen locked, Away Mode on) and is at them again. `was_away` is kept between two looks.
pub fn back_now(was_away: &mut bool, idle_secs: u64, locked: bool, away_mode: bool) -> bool {
    if idle_secs >= 300 || locked || away_mode {
        *was_away = true;
        return false;
    }
    let back = *was_away && idle_secs < 60;
    *was_away &= !back;
    back
}

/// What he says now that Sir is back: the reminders for that moment, taken out of the store.
pub fn due_when_back() -> Option<String> {
    let back = back_list();
    for (key, _) in &back {
        crate::kit::remove(BACK_KIND, key);
    }
    let texts: Vec<String> = back.into_iter().map(|(_, text)| text).collect();
    match texts.as_slice() {
        [] => None,
        [one] => Some(format!("Welcome back, Sir. You asked me to remind you: {one}.")),
        many => Some(format!("Welcome back, Sir. You asked me to remind you of {} things: {}.", many.len(), many.join("; "))),
    }
}

/// "I have to call Max, remind me at five", "the pizza is in the oven, remind me in ten minutes",
/// "I have a dentist appointment tomorrow at three, remind me an hour before": the same as one
/// order ("remind me at five to call Max"). None: it is no remark with a reminder behind it.
pub fn of_remark(text: &str, now: DateTime<Local>) -> Option<String> {
    static REMARK: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"(?i)^(?:(?:jai|hey|okay|ok|oh|so|well|also)[,\s]+)*(?P<what>(?:i|i['’]ve|we|we['’]ve|my|our|the|there|there['’]?s|it|it['’]?s|ich|wir|mein|meine|der|die|das|es|[\w.-]+['’]?s\s+(?:birthday|wedding|party|anniversary|geburtstag|hochzeit|feier))\s.*?)(?P<mark>[,.;])?\s+",
            r"(?P<so>(?:(?:so|and|then|please|can\s+you|could\s+you|also|und|dann|bitte|kannst\s+du)\s+)*)(?:remind\s+me|(?:set|send|create|make)\s+(?:me\s+)?a\s+reminder|erinnere?\s+mich)(?:\s+(?:of|about|for)\s+(?:it|that|this)|\s+daran)?(?:\s+(?P<when>.+?))?[.!?\s]*$"
        ))
    });
    // ("My mom will remind me at five" is told, not asked.)
    static GOES_ON: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:to|will|can|could|should|must|would|might|may|not|never|always|dont|don['’]t|doesnt|doesn['’]t|did|didnt|didn['’]t|he|she|they|you|i|we|let|that|who|which|soll|wird|kann|muss)$"));
    static BEFORE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?P<span>.+?)\s+(?:before|beforehand|earlier|in\s+advance|vorher|davor|früher)(?:\s+(?:that|it|then))?$"));
    static LATER: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:later(?:\s+on)?|some\s*time|später|nachher)$"));
    static DO: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:(?:i|we)(?:\s+(?:still\s+)?(?:have|need|want|ought|got)\s+to|\s+(?:must|should|gotta)|['’]ve\s+got\s+to)|(?P<german>ich|wir)\s+(?:muss|müssen|soll|sollte|will|wollte|möchte)(?:\s+noch)?)\s+(?P<do>.+)$"));
    static HAVE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:i|we)(?:\s+have(?:\s+got)?|['’]ve\s+got|\s+got)\s+(?:a|an|my|the)\s+(?P<thing>.+)$"));
    // ("Remind me at eight I have a dentist appointment tomorrow": the "that" is left out.)
    static THAT: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:jai[,\s]+)?(?:please\s+|can\s+you\s+|could\s+you\s+)?remind\s+me\s+(?P<when>.+?),?\s+(?P<what>(?:(?:i|we)\s+(?:have|need|got|must|should)|(?:i|we)['’]ve\s+got|there['’]?s|there\s+(?:is|are))\s.+)$"));
    if let Some(c) = THAT.captures(text.trim()).filter(|c| parse_when(&c["when"], now).is_some_and(|(_, more)| more.trim().is_empty())) {
        return Some(format!("Remind me {} that {}", &c["when"], &c["what"]));
    }
    let c = REMARK.captures(text.trim())?;
    let what = c["what"].trim();
    if c.name("mark").is_none() && c["so"].is_empty() && GOES_ON.is_match(what) || crate::intents::only_asks(what) {
        return None;
    }
    let lower = text.to_lowercase();
    let german = lower.contains("erinner");
    let tail = |what: &str| match (DO.captures(what), HAVE.captures(what)) {
        (Some(c), _) if german => format!("daran, {}", &c["do"]),
        (Some(c), _) => format!("to {}", &c["do"]),
        (_, Some(c)) => format!("about the {}", &c["thing"]),
        _ if german => format!("daran, dass {what}"),
        _ => format!("that {what}"),
    };
    let lead = if german { "Erinnere mich" } else { "Remind me" };
    let when = c.name("when").map_or("", |w| w.as_str()).trim();
    if when.is_empty() || LATER.is_match(when) {
        return Some(format!("{lead} {}", tail(what)));
    }
    if let Some(c) = BEFORE.captures(when) {
        // (What he told of has its own time, and the reminder is that much earlier.)
        let (event, timed) = crate::pim::parse_datetime(&crate::listening_lock::hours_in_figures(what), now.naive_local())?;
        let event = if timed { crate::pim::in_the_evening(event, what, now.naive_local()) } else { event };
        let span = c["span"].trim().to_lowercase();
        let due = if matches!(span.as_str(), "the day" | "the evening" | "the night" | "am tag" | "am abend") {
            (event.date() - ChronoDuration::days(1)).and_hms_opt(19, 0, 0)?
        } else {
            event - (parse_when(&format!("in {span}"), now)?.0 - now)
        };
        if !timed && due.date() == event.date() || due <= now.naive_local() {
            return None;
        }
        // ("The concert is on Saturday at eight" is told as it was said; "a test on Friday" is
        // "the test" by then.)
        let told = if DO.is_match(what) || HAVE.is_match(what) {
            let at = if timed { format!(" at {}", event.format("%H:%M")) } else { String::new() };
            format!("{}{at}", tail(&clean_message(&parse_when(what, now)?.1, text)))
        } else {
            tail(what)
        };
        return Some(format!("Remind me on {} at {} {told}", due.format("%B %-d"), due.format("%H:%M")));
    }
    let (_, more) = parse_when(when, now)?;
    more.trim().is_empty().then(|| format!("{lead} {when} {}", tail(what)))
}

/// "Remind me an hour before my dentist appointment", "remind me two days before Christmas to buy a
/// present": the time hangs on something else. A day or an hour that is known sets the reminder at once,
/// the rest is looked up in the calendar (`Pim::remind_before`).
pub fn parse_before(text: &str, now: DateTime<Local>) -> Option<Value> {
    static ASKED: LazyLock<[Regex; 2]> = LazyLock::new(|| {
        const SPAN: &str = r"(?P<span>(?:the\s+)?(?:day|evening|night)|(?:an?|one|two|three|four|five|six|seven|ten|half\s+an|half\s+a|a\s+couple\s+of|\d+)\s+(?:minutes?|mins?|hours?|days?|weeks?)(?:\s+and\s+a\s+half)?)";
        const DAVOR: &str = r"(?P<span>am\s+(?:tag|abend)|(?:(?:ein(?:e|en|er|em)?|zwei|drei|vier|fünf|zehn|\d+)\s+)?(?:halbe\s+)?(?:minuten?|(?:viertel)?stunden?|tage?|wochen?))";
        [
            re(&format!(r"(?i)^(?:jai[,\s]+)?(?:(?:please|can\s+you|could\s+you|would\s+you)\s+)*(?:(?:remind|alert|notify|warn)\s+me|let\s+me\s+know|(?:set|give|send)\s+(?:me\s+)?(?:a|another)\s+reminder)(?:\s+(?P<task>(?:to|about|of|that|my|the)\s+.+?))?(?:\s+for)?\s+{SPAN}\s+(?:before|ahead\s+of|prior\s+to)(?:\s+(?P<what>.+?))?(?:,?\s+(?P<then>(?:to|that)\s+.+?))?[.!?\s]*$")),
            re(&format!(r"(?i)^(?:jai[,\s]+)?(?:bitte\s+)?erinnere?\s+mich\s+(?:bitte\s+)?{DAVOR}\s+vor\s+(?P<what>.+?)(?:,?\s+(?P<then>(?:daran|an|ans)\s+.+?))?[.!?\s]*$")),
        ]
    });
    // ("Before the film starts": the film. "Before I leave" is no time anybody knows.)
    static STARTS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\s+(?:starts?|begins?|beginnt|anfängt|losgeht)$"));
    static MINE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:(?:my|the|our|an?|next|upcoming|meine[mnr]?|de[mnr]|die|das|einem|unsere[mnr]?|nächsten?)\s+)+"));
    static CLAUSE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:i|we|he|she|they|you|it|leaves?|ends?|goes|gets?|comes?|arrives?|is|are|ich|wir|er|sie|es|ist)\b"));
    static THAT: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:about|of|to|that|daran|ans?)[\s,]+"));
    static KIND: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)(?:^|\s*)(?:appointment|event|meeting|termin)$"));
    static WITH: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:appointment|event|meeting|termin)\s+(?:with|at|mit|bei|beim)\s+(?:the\s+|my\s+|dem\s+|der\s+)?"));
    static BIRTHDAY: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?P<who>.+?)(?:['’]s?|s)?\s+(?:birthday|geburtstag)$|^geburtstag\s+von\s+(?P<whose>.+)$"));
    let c = ASKED.iter().find_map(|asked| asked.captures(text.trim()))?;
    let told = |name: &str| c.name(name).map(|m| m.as_str().trim());
    let what = STARTS.replace(told("what").unwrap_or(""), "").into_owned();
    let (mut task, mut about) = (told("then").or(told("task")).map(|task| THAT.replace(task, "").into_owned()), MINE.replace(&what, "").trim().to_string());
    // ("Remind me about the dentist an hour before it starts".)
    if matches!(about.to_lowercase().as_str(), "" | "it" | "that" | "this" | "then" | "hand") {
        about = MINE.replace(&task.take().filter(|_| told("task").is_some_and(|task| ["about ", "of ", "my ", "the "].iter().any(|of| task.to_lowercase().starts_with(of))))?, "").into_owned();
    }
    if CLAUSE.is_match(&about) {
        return None;
    }
    let span = told("span")?.to_lowercase();
    // ("The day before", "am Abend vor": the evening before.)
    let minutes = if ["day", "evening", "night", "am tag", "am abend"].contains(&span.trim_start_matches("the ")) { None } else { Some(match crate::later::span_secs(&span) { Some(secs) => secs / 60, _ => (parse_when(&format!("in {span}"), now)?.0 - now).num_minutes() }) };
    let today = now.date_naive();
    let figures = crate::listening_lock::hours_in_figures(&about);
    let words: Vec<&str> = figures.split_whitespace().collect();
    // (A feast, one of the birthdays he was told, a date, an hour: whatever has a day already.)
    let known = (today.year()..=today.year() + 1)
        .filter_map(|year| crate::sums::feast(&about, year))
        .find(|(_, date)| *date >= today)
        .map(|(name, date)| (name.to_string(), date, None))
        .or_else(|| {
            let c = BIRTHDAY.captures(&about)?;
            let who = c.name("who").or(c.name("whose"))?.as_str();
            let (name, month, day, _) = crate::kit_notes::birthday_of(who).or_else(|| crate::kit_notes::birthday_of(&format!("your {who}")))?;
            Some((format!("{name}'s birthday"), crate::kit_notes::next_birthday(today, month, day), None))
        })
        .or_else(|| {
            let (.., at, timed) = crate::integration_router::when_span(&words, now.naive_local()).filter(|(from, to, ..)| *from == 0 && *to == words.len())?;
            Some((about.clone(), at.date(), timed.then(|| at.time())))
        });
    let Some((name, date, hour)) = known else {
        let day = crate::integration_router::day_phrase(&about);
        let about = match crate::integration_router::when_span(&words, now.naive_local()) {
            Some((from, to, ..)) => words[..from].iter().chain(&words[to..]).copied().collect::<Vec<_>>().join(" "),
            None => about,
        };
        let about = KIND.replace(&WITH.replace(&about, ""), "").trim().to_string();
        let mut args = json!({ "action": "before", "about": about });
        if let Some(minutes) = minutes {
            args["in_minutes"] = json!(minutes);
        }
        if let Some(day) = day {
            args["day"] = json!(day);
        }
        if let Some(task) = task {
            args["text"] = json!(task);
        }
        return Some(args);
    };
    let due = moment_before(date.and_time(hour.unwrap_or(NaiveTime::MIN)), hour.is_none(), minutes)?;
    let due = Local.from_local_datetime(&due).earliest()?;
    // ("Ten minutes before 5 pm", said in the evening: tomorrow's.)
    let passed = due <= now && hour.is_some() && crate::integration_router::day_phrase(&about).is_none();
    let due = Some(if passed { due + chrono::Duration::days(1) } else { due }).filter(|due| *due > now)?;
    let is = match (date - due.date_naive()).num_days() {
        _ if hour.is_some() => String::new(),
        1 => " is tomorrow".to_string(),
        7 => " is in a week".to_string(),
        days => format!(" is in {days} days"),
    };
    let mut args = json!({ "action": "set", "due_ms": due.timestamp_millis(), "text": task.clone().unwrap_or_else(|| format!("{name}{is}")) });
    if task.is_none() {
        args["of"] = json!(name);
    }
    Some(args)
}

/// The moment so many minutes before something, or on the evening before it (None). What takes a whole
/// day has no hour: that many days before, at nine.
pub fn moment_before(start: chrono::NaiveDateTime, whole_day: bool, minutes: Option<i64>) -> Option<chrono::NaiveDateTime> {
    match minutes {
        Some(minutes) if !whole_day => Some(start - ChronoDuration::minutes(minutes)),
        Some(minutes) if minutes >= 24 * 60 => (start.date() - ChronoDuration::days(minutes / (24 * 60))).and_hms_opt(9, 0, 0),
        Some(_) => None,
        None => (start.date() - ChronoDuration::days(1)).and_hms_opt(19, 0, 0),
    }
}

/// What rang last: a reminder, by its words, or a timer, by its name ("" without one).
#[derive(Debug, Clone, PartialEq)]
pub enum Rang {
    Reminder(String),
    Timer(String),
}

static RANG: Mutex<Option<(Instant, Rang)>> = Mutex::new(None);
/// So long "five more minutes" is about what rang.
const RANG_FOR: Duration = Duration::from_secs(600);

pub fn rang(what: Rang) {
    *RANG.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), what));
}

/// "Snooze", "remind me again in ten minutes": what rang a moment ago rings again in so many seconds.
pub fn again(s: &str) -> Option<(Rang, u64)> {
    let more = more(s)?;
    let (then, what) = RANG.lock().unwrap_or_else(|e| e.into_inner()).clone()?;
    let usual = Duration::from_secs(if matches!(what, Rang::Timer(_)) { 300 } else { 600 });
    (then.elapsed() < RANG_FOR).then(|| (what, more.unwrap_or(usual).as_secs()))
}

/// "Five more minutes", "snooze it for ten", "erinnere mich später nochmal": how much later
/// something is to ring once more (Some(None): he says no time).
pub fn more(s: &str) -> Option<Option<Duration>> {
    static MORE: LazyLock<Regex> = LazyLock::new(|| {
        const ME: &str = "(?:(?:remind|tell|warn|nudge) me|erinner[en]? mich)(?: (?:(?:of|about) )?(?:it|that|this|daran))?";
        const AGAIN: &str = "(?:again|once more|one more time|nochmal|noch mal|noch einmal|wieder)(?: daran)?";
        const LATER: &str = "(?:a (?:bit|little) )?(?:later|später|nachher)";
        const NOT_NOW: &str = "(?:not (?:right )?now|nicht jetzt|jetzt nicht)";
        re(&format!(
            r"^(?:(?:snooze|schlummern?)(?: (?:it|that|this|(?:the|my) \w+))?(?: (?:for|um|für))?(?: (?P<a>.+))?|{ME} {AGAIN} (?:in|after) (?P<b>.+)|{ME} in (?P<c>.+?) {AGAIN}|{ME} {AGAIN}|(?P<later>(?:{ME}|{NOT_NOW}) (?:{AGAIN} )?{LATER}(?: {AGAIN})?)|{NOT_NOW} (?:in|after) (?P<i>.+)|(?:(?:give|allow) me |gib mir |i need |just |let me sleep (?:for )?|lass mich )?(?:another (?P<d>.+)|noch (?P<e>.+?)(?: schlafen)?|(?P<f>.+?) more (?P<g>minutes?|hours?)|(?P<h>.+?) longer))$"
        ))
    });
    let c = MORE.captures(s)?;
    let part = |name: &str| c.name(name).map(|m| m.as_str());
    if part("later").is_some() {
        return Some(Some(Duration::from_secs(1800)));
    }
    let Some(said) = ["a", "b", "c", "d", "e", "f", "h", "i"].into_iter().find_map(part) else { return Some(None) };
    let said = format!("{said} {}", part("g").unwrap_or("")).replace("a few", "5").replace("ein paar", "5");
    let mut words: Vec<&str> = said.split_whitespace().collect();
    // ("Snooze it for ten." But "another one" is of something else.)
    if words.len() == 1 && ["a", "b", "c"].into_iter().any(|name| part(name).is_some()) {
        words.push("minutes");
    }
    let (span, at) = crate::listening_lock::span_in(&words)?;
    (at == (0..words.len())).then_some(Some(span))
}

/// A full "remind me …" request: (when, what). None when it is not one or has no time.
pub fn parse_request(text: &str, now: DateTime<Local>) -> Option<(DateTime<Local>, String)> {
    // ("Every last Friday of the quarter": he counts by months and years only, and the next Friday is wrong.)
    static BY_ELSE: LazyLock<Regex> = LazyLock::new(|| {
        re(r"(?i)\b(?:every|each|jede[nrsm]?)\s+(?:first|second|third|fourth|last|ersten|zweiten|dritten|vierten|letzten)\s+\S+\s+(?:(?:of|in)\s+(?:the|every|each)|im|des|jedes)\s+(?:quarter|term|semester|season|quartals?|halbjahr(?:es)?|semesters)\b")
    });
    if BY_ELSE.is_match(text) {
        return None;
    }
    // ("Remind me to water the plants at sunset.")
    let by_sun = crate::later::by_the_sun(text);
    let text = by_sun.as_deref().unwrap_or(text);
    let lower = text.trim().to_lowercase();
    let c = REQUEST.captures(&lower)?;
    let rest = c.name("rest")?.as_str();
    let (due, remaining) = parse_when(rest, now)?;
    let message = clean_message(&remaining, text);
    // ("Remind me what's on my calendar tomorrow": he wants to know it now.)
    static ASKED: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:what|who|whose|where|which|how|was|wer|wo|welche[rsn]?|wie)(?:['’]?s)?\b"));
    let figures = crate::listening_lock::hours_in_figures(rest);
    if ASKED.is_match(&message) && !figures.contains(|c: char| c.is_ascii_digit()) {
        return None;
    }
    // (Behind "that" everything is told as he said it, its own times too.)
    static THAT: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\s(?:that|dass)\s+(?P<told>.+?)[.!?\s]*$"));
    let told = THAT.captures(text).map(|c| c["told"].to_string()).filter(|told| crate::listening_lock::hours_in_figures(told).eq_ignore_ascii_case(&message));
    let message = told.unwrap_or(message);
    Some((due, if message.is_empty() { "the thing you asked me to remind you about".into() } else { message }))
}


/// "I have to call Max at three", "ich muss um drei Max anrufen": what he must do and when, told
/// as it is (he offers to remind Sir). None without an hour or a span, and for a longer story.
pub fn must(text: &str, now: DateTime<Local>) -> Option<(DateTime<Local>, String)> {
    static MUST: LazyLock<Regex> = LazyLock::new(|| {
        re(r"(?i)^(?:jai[,\s]+)?(?:(?:i|we)(?:['’]?ve)?\s+(?:still\s+|also\s+|really\s+)?(?:have\s+to|need\s+to|must|gotta|got\s+to|have\s+got\s+to|should)\s+(?P<en>.+)|(?:ich|wir)\s+(?:muss|müssen|sollte|sollten|soll)\s+(?P<de>.+))$")
    });
    static MORE: LazyLock<Regex> = LazyLock::new(|| {
        re(r"(?i)\?|\b(?:and\s+(?:i|we|it|then)|but|because|so|if|or|remind|wake\s+me|alarm|timer|every|und\s+(?:ich|wir|dann)|aber|weil|wenn|falls|oder|erinner\w*|weck\w*|jeden|jede)\b")
    });
    static HOUR: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\d|\b(?:noon|midnight|minutes?|hours?|mittag|mitternacht|minuten?|stunden?)\b"));
    let said = text.trim().trim_end_matches(['.', '!']);
    let c = MUST.captures(said).filter(|_| said.split_whitespace().count() <= 14 && !MORE.is_match(said) && HOUR.is_match(&crate::listening_lock::hours_in_figures(said)))?;
    // ("I should have been there at eight": that is over.)
    static OVER: LazyLock<Regex> = LazyLock::new(|| {
        re(r"(?i)\b(?:should|must)(?:['’]?ve|\s+have)\s+(?:been|left|gone|done|had|got|gotten|seen|said|told|come|called|made|put|lost|taken|known|forgotten|\w+ed)\b|\b(?:\w*ge|ver|be|er|ent|zer)\w+(?:t|en)\s+(?:haben|sein)$")
    });
    if OVER.is_match(said) {
        return None;
    }
    let asked = match c.name("de") {
        Some(rest) => format!("erinnere mich {}", rest.as_str()),
        None => format!("remind me to {}", &c["en"]),
    };
    // (To get up is the alarm's: `features::route_text`.)
    static UP: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:get up|wake up|be up|be awake|aufstehen|aufwachen|wach sein)\b"));
    parse_request(&asked, now).filter(|(due, what)| *due > now && !UP.is_match(what))
}

// ----------------------------------------------------------------------------- store ----

struct Inner {
    conn: Option<Mutex<Connection>>,
    items: RwLock<Vec<Reminder>>,
    alerts: broadcast::Sender<String>,
    widgets: Option<WidgetEngine>,
    next_id: Mutex<i64>,
    /// What his last order cancelled or moved, as it was (and the words of those for when he is
    /// back): "undo that" brings it back.
    before: Mutex<(Vec<Reminder>, Vec<String>)>,
    /// The one he has just set, moved or reminded Sir of: "that reminder".
    told: Mutex<Option<(i64, Instant)>>,
}

/// "Delete that reminder", "lösche diese Erinnerung".
fn points(target: &str) -> bool {
    matches!(target.trim().to_lowercase().as_str(), "that" | "this" | "it" | "that one" | "this one" | "diese" | "den" | "die")
}

#[derive(Clone)]
pub struct ReminderStore {
    inner: Arc<Inner>,
}

impl ReminderStore {
    pub fn open<P: AsRef<Path>>(db_path: P, widgets: WidgetEngine) -> Result<Self, rusqlite::Error> {
        let conn = Connection::open(db_path.as_ref())?;
        conn.busy_timeout(Duration::from_secs(3))?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS reminders (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 text TEXT NOT NULL,
                 due_ms INTEGER NOT NULL,
                 created_ms INTEGER NOT NULL
             );",
        )?;
        // (Added later: an old database gets the column, a new one already has it.)
        let _ = conn.execute("ALTER TABLE reminders ADD COLUMN repeat INTEGER NOT NULL DEFAULT 0", []);
        let items = Self::kept(&conn)?;
        info!("[REMIND] {} pending reminder(s)", items.len());
        let store = Self::with(items, Some(conn), Some(widgets));
        store.sync_widget();
        Ok(store)
    }

    fn kept(conn: &Connection) -> Result<Vec<Reminder>, rusqlite::Error> {
        let mut stmt = conn.prepare("SELECT id, text, due_ms, repeat FROM reminders ORDER BY due_ms ASC")?;
        let rows = stmt.query_map([], |r| Ok(Reminder { id: r.get(0)?, text: r.get(1)?, due_ms: r.get(2)?, repeat: r.get(3)? }))?;
        Ok(rows.flatten().collect())
    }

    /// As they stand in the database, which is another one now (`phone_self::takes_over`).
    pub fn reload(&self) {
        let Some(conn) = &self.inner.conn else { return };
        if let Ok(items) = Self::kept(&conn.lock().unwrap_or_else(|e| e.into_inner())) {
            *self.inner.items.write().unwrap_or_else(|e| e.into_inner()) = items;
        }
        self.sync_widget();
    }

    pub fn in_memory() -> Self {
        Self::with(Vec::new(), None, None)
    }

    fn with(items: Vec<Reminder>, conn: Option<Connection>, widgets: Option<WidgetEngine>) -> Self {
        let (alerts, _) = broadcast::channel(16);
        let next = items.iter().map(|r| r.id).max().unwrap_or(0) + 1;
        Self {
            inner: Arc::new(Inner { conn: conn.map(Mutex::new), items: RwLock::new(items), alerts, widgets, next_id: Mutex::new(next), before: Mutex::default(), told: Mutex::default() }),
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<String> {
        self.inner.alerts.subscribe()
    }

    pub fn list(&self) -> Vec<Reminder> {
        self.inner.items.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn add(&self, text: &str, due: DateTime<Local>) -> Reminder {
        self.add_repeating(text, due, 0)
    }

    pub fn add_repeating(&self, text: &str, due: DateTime<Local>, repeat: i64) -> Reminder {
        let text: String = text.trim().chars().take(300).collect();
        let due_ms = due.timestamp_millis();
        let id = match &self.inner.conn {
            Some(conn) => {
                let conn = conn.lock().unwrap_or_else(|e| e.into_inner());
                match conn.execute("INSERT INTO reminders (text, due_ms, created_ms, repeat) VALUES (?1, ?2, ?3, ?4)", params![text, due_ms, Local::now().timestamp_millis(), repeat]) {
                    Ok(_) => conn.last_insert_rowid(),
                    Err(e) => {
                        warn!("[REMIND] Could not save the reminder: {e}");
                        self.next_id()
                    }
                }
            }
            None => self.next_id(),
        };
        let reminder = Reminder { id, text, due_ms, repeat };
        {
            let mut items = self.inner.items.write().unwrap_or_else(|e| e.into_inner());
            items.push(reminder.clone());
            items.sort_by_key(|r| r.due_ms);
        }
        info!("[REMIND] #{id} '{}' at {}", reminder.text, reminder.due().format("%Y-%m-%d %H:%M:%S"));
        self.sync_widget();
        reminder
    }

    fn next_id(&self) -> i64 {
        let mut n = self.inner.next_id.lock().unwrap_or_else(|e| e.into_inner());
        *n += 1;
        *n - 1
    }

    fn delete(&self, ids: &[i64]) {
        self.inner.items.write().unwrap_or_else(|e| e.into_inner()).retain(|r| !ids.contains(&r.id));
        if let Some(conn) = &self.inner.conn {
            let conn = conn.lock().unwrap_or_else(|e| e.into_inner());
            for id in ids {
                let _ = conn.execute("DELETE FROM reminders WHERE id = ?1", params![id]);
            }
        }
        self.sync_widget();
    }

    /// A repeating reminder that has gone off waits for its next day; one that is moved gets its
    /// new days too.
    fn reschedule(&self, id: i64, due_ms: i64, repeat: i64) {
        {
            let mut items = self.inner.items.write().unwrap_or_else(|e| e.into_inner());
            if let Some(r) = items.iter_mut().find(|r| r.id == id) {
                (r.due_ms, r.repeat) = (due_ms, repeat);
            }
            items.sort_by_key(|r| r.due_ms);
        }
        if let Some(conn) = &self.inner.conn {
            let _ = conn.lock().unwrap_or_else(|e| e.into_inner()).execute("UPDATE reminders SET due_ms = ?1, repeat = ?2 WHERE id = ?3", params![due_ms, repeat, id]);
        }
        self.sync_widget();
    }

    /// Which reminders `said` names: those that hold its words as words of their own ("tea" is not
    /// in "call the team"); where none does, those that hold it anywhere, if it is a word long
    /// enough to mean something ("Zahnarzt" in "Zahnarzttermin").
    fn named(&self, said: &str) -> impl Fn(&str) -> bool {
        let plain = |s: &str| format!(" {} ", s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" "));
        let (part, words) = (said.trim().to_lowercase(), plain(said));
        // ("The drinking reminder": to drink water.)
        let part = part.strip_suffix("ing").filter(|stem| stem.chars().count() > 3).unwrap_or(&part).to_string();
        let whole = self.list().into_iter().map(|r| r.text).chain(back_list().into_iter().map(|(_, text)| text)).any(|text| plain(&text).contains(&words));
        move |text| if whole { plain(text).contains(&words) } else { part.chars().count() > 3 && text.to_lowercase().contains(&part) }
    }

    /// The reminders a question is about: all of them, those of one `day`, or the "next".
    pub fn asked_for(&self, args: &Value) -> Vec<Reminder> {
        let mut items = self.list();
        if let Some(day) = crate::tools::str_arg(args, &["day"]) {
            let range = crate::pim::parse_range(Some(day), Local::now().date_naive());
            items.retain(|r| (range.from..=range.to).contains(&r.due().date_naive()));
        }
        if args["action"] == "next" {
            items.truncate(1);
        }
        items
    }

    fn told_of(&self, id: i64) {
        *self.inner.told.lock().unwrap_or_else(|e| e.into_inner()) = Some((id, Instant::now()));
    }

    /// By id, "all", "last"/"next", "that" (the one just told of, or the only one), or words of the
    /// text (or, for a repeating one, its days).
    fn meant(&self, target: &str) -> Vec<Reminder> {
        let items = self.list();
        let t = target.trim().to_lowercase();
        if t == "all" || t == "alle" || t == "everything" {
            items
        } else if t == "next" || t == "first" {
            items.into_iter().take(1).collect()
        } else if points(&t) {
            let told = self.inner.told.lock().unwrap_or_else(|e| e.into_inner()).filter(|(_, at)| at.elapsed() < Duration::from_secs(1800));
            let only = items.len() == 1;
            items.into_iter().filter(|r| told.map_or(only, |(id, _)| r.id == id)).collect()
        } else if matches!(t.as_str(), "hourly" | "recurring" | "repeating" | "regular" | "stündliche" | "wiederkehrende" | "wiederholende") {
            items.into_iter().filter(|r| r.repeat != 0 && (every(r.repeat).is_some_and(|(mins, _)| mins == 60) || t != "hourly" && t != "stündliche")).collect()
        } else if matches!(t.as_str(), "last" | "latest") {
            items.into_iter().max_by_key(|r| r.id).into_iter().collect()
        } else if let Ok(id) = t.trim_start_matches('#').parse::<i64>() {
            items.into_iter().filter(|r| r.id == id).collect()
        } else {
            let named = self.named(&t);
            let by_text: Vec<Reminder> = items.iter().filter(|r| named(&r.text)).cloned().collect();
            if !by_text.is_empty() {
                return by_text;
            }
            let today = Local::now().date_naive();
            let once = |on: &dyn Fn(chrono::NaiveDate) -> bool| items.iter().filter(|r| r.repeat == 0 && on(r.due().date_naive())).cloned().collect::<Vec<_>>();
            match (t.as_str(), days_mask(&t)) {
                ("today" | "tonight" | "heute", _) => once(&|day| day == today),
                ("tomorrow" | "morgen", _) => once(&|day| day == today + ChronoDuration::days(1)),
                // ("The Monday one": the one that repeats on exactly those days, else what comes once on one of them, else
                // any that repeats on one, but none of every day: that one is more than a Monday's.)
                (_, Some(d)) => {
                    let exact: Vec<Reminder> = items.iter().filter(|r| r.repeat != 0 && days_of(r.repeat) == d).cloned().collect();
                    let once = if exact.is_empty() { once(&|day| day < today + ChronoDuration::days(8) && d >> day.weekday().num_days_from_monday() & 1 == 1) } else { exact };
                    if once.is_empty() { items.into_iter().filter(|r| r.repeat != 0 && d & days_of(r.repeat) != 0 && days_of(r.repeat).count_ones() < 5).collect() } else { once }
                }
                _ => by_text,
            }
        }
    }

    pub fn cancel(&self, target: &str) -> Vec<Reminder> {
        let hits = self.meant(target);
        if !hits.is_empty() {
            self.delete(&hits.iter().map(|r| r.id).collect::<Vec<_>>());
            *self.inner.before.lock().unwrap_or_else(|e| e.into_inner()) = (hits.clone(), Vec::new());
        }
        hits
    }

    /// "Move my reminder to call Max to five": the next one that is meant.
    fn shift(&self, args: &Value, now: DateTime<Local>) -> Result<String, String> {
        let target = crate::tools::str_arg(args, &["id", "text", "target"]).unwrap_or("next");
        let r = self.meant(target).into_iter().next().ok_or_else(|| if self.list().is_empty() { "No reminder is pending.".to_string() } else { format!("No reminder matches '{target}'.") })?;
        // ("No, every two hours.")
        let often = args["repeat"].as_str().and_then(|said| every_in(&said.to_lowercase(), now)).map(|(code, _)| code);
        let due = if let Some(code) = often {
            // (Every few days: its day and its time of day stay.)
            if every(code).is_some_and(|(mins, _)| mins % 1440 == 0) { Some(r.due()).filter(|due| *due > now).or_else(|| next_after(code, r.due(), now)) } else { next_of(code, now) }
        } else if let Some(ms) = args["due_ms"].as_i64() {
            Local.timestamp_millis_opt(ms).single()
        } else if let Some(minutes) = args["by_minutes"].as_i64() {
            Some(r.due() + ChronoDuration::minutes(minutes))
        } else {
            let at = crate::tools::str_arg(args, &["at", "when", "time"]).ok_or("reminders(move) needs 'at' or 'by_minutes'.")?;
            crate::pim::moved(r.due().naive_local(), at, now.naive_local(), false).and_then(|at| Local.from_local_datetime(&at).earliest())
        };
        let due = due.ok_or("I could not understand the time.")?;
        if due <= now {
            return Ok("That time is over.\nSpoken: That time is already over, Sir.".into());
        }
        // (One that repeats keeps its days; one of a single day or date goes to the new one.)
        let repeat = match (r.repeat, code_date(r.repeat)) {
            _ if often.is_some() => often.unwrap_or_default(),
            (0, _) => 0,
            (code, _) if every(code).is_some() => code,
            // (A counted weekday keeps its count, and its day unless another one is named. Moved by a week or to
            // a date on the same weekday, the first Monday is the second.)
            (code, (nth, month)) if nth > 0 && code as u8 != 0 => {
                let (day, was) = (due.date_naive(), r.due().date_naive());
                let same = day.weekday() == was.weekday();
                let by_name = crate::tools::str_arg(args, &["at", "when", "time"]).is_some_and(|at| at.to_lowercase().split_whitespace().any(|word| crate::pim::weekday_named(word).is_some()));
                let (nth, month) = if same && day != was && !by_name {
                    let last = nth == 5 && (day + ChronoDuration::days(7)).month() != day.month();
                    (if last { 5 } else { (day.day() - 1) / 7 + 1 }, if month == COUNTED { month } else { day.month() })
                } else {
                    (nth, month)
                };
                date_code(nth, month, due.time()) | if same { code & 0xff } else { 1 << day.weekday().num_days_from_monday() }
            }
            (code, (0, _)) => repeat_code(if (code as u8).count_ones() == 1 { 1 << due.weekday().num_days_from_monday() } else { code as u8 }, due.time()),
            (_, (_, month)) => date_code(due.day(), if month == 0 { 0 } else { due.month() }, due.time()),
        };
        let due = next_of(repeat, now).filter(|_| repeat != 0 && every(repeat).is_none()).unwrap_or(due);
        let when = if repeat == 0 { spoken_when(due, now) } else { repeats_at(repeat, due) };
        self.reschedule(r.id, due.timestamp_millis(), repeat);
        self.told_of(r.id);
        *self.inner.before.lock().unwrap_or_else(|e| e.into_inner()) = (vec![r.clone()], Vec::new());
        info!("[REMIND] #{} '{}' moved to {}", r.id, r.text, due.format("%Y-%m-%d %H:%M"));
        Ok(format!("Reminder #{} moved to {when}: {}\nSpoken: Very good, Sir. I'll remind you {when} instead.", r.id, r.text))
    }

    /// Mirrors the pending reminders into the HUD's "Reminders" widget.
    fn sync_widget(&self) {
        let Some(widgets) = &self.inner.widgets else { return };
        let items = self.list();
        if items.is_empty() {
            if widgets.widget(WIDGET_ID).is_some() {
                widgets.remove(WIDGET_ID);
            }
            return;
        }
        let now = Local::now();
        let rows: Vec<Value> = items
            .iter()
            .take(12)
            .map(|r| json!({ "key": spoken_when(r.due(), now).trim_start_matches("at ").to_string(), "value": r.text }))
            .collect();
        let _ = widgets.create_or_update(&json!({ "id": WIDGET_ID, "type": "KeyValueList", "title": "Reminders", "items": rows }));
    }

    /// Announces due reminders (and those that fell due while JAI was off).
    pub fn start_runtime(&self) {
        let store = self.clone();
        tokio::spawn(async move {
            let started = Local::now();
            let mut tick = tokio::time::interval(Duration::from_millis(500));
            let mut last_minute = started.minute();
            loop {
                tick.tick().await;
                // (He starts before he can speak: what fell due while he was off was struck off the
                // list and told to nobody.)
                if store.inner.alerts.receiver_count() == 0 {
                    continue;
                }
                let now = Local::now();
                let due: Vec<Reminder> = store.list().into_iter().filter(|r| r.due_ms <= now.timestamp_millis()).collect();
                if !due.is_empty() {
                    let once: Vec<i64> = due.iter().filter(|r| r.repeat == 0).map(|r| r.id).collect();
                    store.delete(&once);
                    for r in &due {
                        match next_after(r.repeat, r.due(), now).filter(|_| r.repeat != 0) {
                            Some(next) => store.reschedule(r.id, next.timestamp_millis(), r.repeat),
                            None if r.repeat != 0 => store.delete(&[r.id]),
                            None => {}
                        }
                    }
                    // (What comes every few minutes or hours is for while he is there: nothing of what
                    // fell due while J.A.I. was off, and not a word all night. His pills are.)
                    let often = |r: &Reminder| every(r.repeat).is_some_and(|(mins, _)| mins < 240);
                    let missed = |r: &Reminder| r.due_ms < started.timestamp_millis() - 60_000;
                    let alone = due.iter().any(often) && nobody_there().await;
                    for mut r in due.into_iter().filter(|r| !often(r) || !alone && !missed(r)) {
                        // ("Take an umbrella if it rains": told only when it does. Without a forecast it is told as it was said.)
                        if let Some(what) = if_it_rains(&r.text).map(str::to_string) {
                            match crate::commute_advisor::rain_soon().await {
                                Some(false) => {
                                    info!("[REMIND] #{} is for rain, and none is forecast.", r.id);
                                    continue;
                                }
                                Some(true) => r.text = format!("{what}; it looks like rain"),
                                None => {}
                            }
                        }
                        store.told_of(r.id);
                        let missed = missed(&r);
                        let what = addressed_to_sir(r.text.trim_end_matches('.'));
                        let message = if r.text == THE_TIME {
                            format!("It's {}, Sir.", crate::brain::spoken_time(now))
                        } else if missed {
                            format!("Sir, while I was offline you asked to be reminded {}: {what}.", spoken_when(r.due(), now))
                        } else {
                            told_now(&what)
                        };
                        info!("[REMIND] Due: #{} '{}'", r.id, r.text);
                        rang(Rang::Reminder(r.text.clone()));
                        let _ = store.inner.alerts.send(message);
                    }
                }
                // Keep "tomorrow at …" labels right across midnight.
                if now.minute() != last_minute {
                    last_minute = now.minute();
                    if now.hour() == 0 && now.minute() == 0 {
                        store.sync_widget();
                    }
                }
            }
        });
    }

    /// The `reminders` tool: set / list / cancel.
    pub fn tool(&self, args: &Value) -> Result<String, String> {
        let action = crate::tools::str_arg(args, &["action"]).unwrap_or("set").to_lowercase();
        let now = Local::now();
        match action.as_str() {
            "set" | "add" | "create" => {
                let text = crate::tools::str_arg(args, &["text", "message", "what", "reminder"]).ok_or("reminders(set) needs 'text'.")?;
                let often = args["repeat"].as_str().and_then(|said| every_in(&said.to_lowercase(), now)).map(|(code, _)| code);
                let due = if let Some(ms) = args.get("due_ms").and_then(Value::as_i64) {
                    Local.timestamp_millis_opt(ms).single().ok_or("invalid due time")?
                } else if let Some(mins) = args.get("in_minutes").and_then(|v| v.as_f64().or_else(|| v.as_str()?.parse().ok())) {
                    now + ChronoDuration::seconds((mins * 60.0).round().max(1.0) as i64)
                } else if let Some(when) = crate::tools::str_arg(args, &["at", "when", "time"]) {
                    let spec = if when.chars().next().is_some_and(|c| c.is_ascii_digit()) { format!("at {when}") } else { when.to_string() };
                    // ("2026-12-25T09:00", "24.12. 18:00", "tomorrow 9:00": a date is read as one.)
                    let as_date = || {
                        let (at, _) = crate::pim::parse_datetime(when, now.naive_local()).filter(|(_, timed)| *timed)?;
                        Local.from_local_datetime(&at).earliest().filter(|at| *at > now)
                    };
                    let dated = when.matches(['-', '.']).count() > 1;
                    // ("Every Monday at 9:00", said at ten in the morning, is no nine in the evening.)
                    let clock = args["repeat"].is_string() && ["at ", "um "].iter().any(|at| spec.starts_with(at));
                    let from = clock.then(|| Local.from_local_datetime(&now.date_naive().and_time(NaiveTime::MIN)).earliest()).flatten().unwrap_or(now);
                    let due = dated.then(as_date).flatten().or_else(|| parse_when(&spec, from).map(|(d, _)| d)).or_else(as_date).ok_or_else(|| format!("I could not understand the time '{when}'."))?;
                    if due > now { due } else { due + ChronoDuration::days(1) }
                } else if let Some(first) = often.and_then(|code| next_of(code, now)) {
                    first
                } else {
                    parse_when(text, now).map(|(d, _)| d).ok_or("reminders(set) needs 'in_minutes' or 'at'.")?
                };
                // "repeat": it goes off at `due`'s time of day on those days, or on its date.
                if let Some(code) = code_of(&args["repeat"], due) {
                    let first = if often.is_some() { due } else { next_of(code, now).unwrap_or(due) };
                    let r = self.add_repeating(text, first, code);
                    self.told_of(r.id);
                    return Ok(format!("Reminder #{} set {}: {}", r.id, repeats_at(code, first), r.text));
                }
                let r = self.add(text, due);
                self.told_of(r.id);
                Ok(format!("Reminder #{} set {} (in {}): {}", r.id, spoken_when(due, now), spoken_in(due, now), r.text))
            }
            // "Remind me to call Max when I'm back": said once he is back (`due_when_back`).
            "when_back" => {
                let text = crate::tools::str_arg(args, &["text", "message", "what", "reminder"]).ok_or("reminders(when_back) needs 'text'.")?;
                crate::kit::put(BACK_KIND, &crate::kit::stamp(), &json!({ "text": text }))?;
                Ok(format!("Reminder set for when you are back: {text}"))
            }
            "recurring" => {
                let items: Vec<String> = self.list().iter().filter(|r| r.repeat != 0).map(|r| format!("#{} {}: {}", r.id, repeats_at(r.repeat, r.due()), r.text)).collect();
                if items.is_empty() { Ok("No recurring reminders.".into()) } else { Ok(items.join("\n")) }
            }
            "list" | "show" | "next" => {
                let items = self.asked_for(args);
                let back = if args.get("day").is_some() || action == "next" { Vec::new() } else { back_list() };
                if items.is_empty() && back.is_empty() {
                    return Ok("No reminders are pending.".into());
                }
                if let [only] = items.as_slice() {
                    self.told_of(only.id);
                }
                Ok(items
                    .iter()
                    .map(|r| match r.repeat {
                        0 => format!("#{} {} (in {}): {}", r.id, spoken_when(r.due(), now), spoken_in(r.due(), now), r.text),
                        c => format!("#{} {}: {}", r.id, repeats_at(c, r.due()), r.text),
                    })
                    .chain(back.iter().map(|(_, text)| format!("When you are back: {text}")))
                    .collect::<Vec<_>>()
                    .join("\n"))
            }
            "move" | "change" | "reschedule" => self.shift(args, now),
            // ("Undo that": what he cancelled or moved last, as it was.)
            "bring_back" => {
                let (before, back) = std::mem::take(&mut *self.inner.before.lock().unwrap_or_else(|e| e.into_inner()));
                for text in &back {
                    crate::kit::put(BACK_KIND, &crate::kit::stamp(), &json!({ "text": text }))?;
                }
                for r in &before {
                    if self.list().iter().any(|is| is.id == r.id) {
                        self.reschedule(r.id, r.due_ms, r.repeat);
                    } else {
                        self.add_repeating(&r.text, r.due(), r.repeat);
                    }
                }
                let texts: Vec<&str> = before.iter().map(|r| &r.text).chain(&back).map(String::as_str).collect();
                if texts.is_empty() { Err("No reminder to bring back.".into()) } else { Ok(format!("Back: {}", texts.join("; "))) }
            }
            "cancel" | "delete" | "remove" => {
                let target = crate::tools::str_arg(args, &["id", "text", "target"]).unwrap_or("next");
                let named = self.named(target);
                let mut removed: Vec<String> = self.cancel(target).into_iter().map(|r| r.text).collect();
                // (One for when he is back goes by "all" or by words of its text.)
                let words = target.trim().to_lowercase();
                for (key, text) in back_list() {
                    if matches!(words.as_str(), "all" | "alle" | "everything") || (words != "next" && !words.chars().all(|c| c.is_ascii_digit() || c == '#') && named(&text)) {
                        crate::kit::remove(BACK_KIND, &key);
                        self.inner.before.lock().unwrap_or_else(|e| e.into_inner()).1.push(text.clone());
                        removed.push(text);
                    }
                }
                if removed.is_empty() && points(target) {
                    let texts: Vec<String> = self.list().into_iter().take(4).map(|r| r.text).collect();
                    if texts.is_empty() || self.inner.told.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|(_, at)| at.elapsed() < Duration::from_secs(1800)) {
                        return Ok("It is gone already.\nSpoken: That one is gone already, Sir.".into());
                    }
                    let which = format!("Which one, Sir: {}?", texts.join("; "));
                    crate::missing::run(&json!({ "question": which, "orders": ["cancel the reminder about {}", "delete the {} reminder"], "tool": "reminders" }))
                } else if removed.is_empty() {
                    Err(format!("No reminder matches '{target}'."))
                } else {
                    Ok(format!("Cancelled {} reminder(s): {}", removed.len(), removed.join("; ")))
                }
            }
            other => Err(format!("Unknown reminders action '{other}' (set, when_back, list, move, cancel).")),
        }
    }
}

pub fn tool_definition() -> Value {
    json!({"type": "function", "function": {
        "name": "reminders",
        "description": "Reminders for Sir: action set (text + in_minutes, or at 'HH:MM' / 'tomorrow 9:00'; add repeat 'weekdays' / 'monday' / 'every day' / 'month' / 'year' / 'every 30 minutes until 18:00' for a recurring one), before (about: an appointment of his, in_minutes: how long before it), recurring (list those), when_back (text: said when Sir is back at the PC), list, next, move (id or words of the text, and at: the new time, or repeat: 'every 2 hours'), or cancel (id, words of the text, 'next' or 'all'). JAI announces them when due.",
        "parameters": {"type": "object", "properties": {
            "action": {"type": "string", "enum": ["set", "before", "when_back", "list", "next", "recurring", "move", "cancel"]},
            "day": {"type": "string", "description": "With list: today, tomorrow, this week, a weekday"},
            "text": {"type": "string", "description": "What to remind Sir of"},
            "in_minutes": {"type": "number"},
            "about": {"type": "string", "description": "With before: the appointment, empty for the next one"},
            "at": {"type": "string", "description": "e.g. 18:30, 6 pm, tomorrow 9:00"},
            "id": {"type": "string"},
            "repeat": {"type": "string", "description": "days it repeats on, e.g. weekdays, monday, every day; month or year for the same date; every hour, every 30 minutes until 18:00"}
        }, "required": ["action"]}
    }})
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(h: u32, m: u32) -> DateTime<Local> {
        Local.with_ymd_and_hms(2026, 10, 21, h, m, 0).unwrap()
    }

    #[test]
    fn what_rang_rings_again_when_he_wants_it_to() {
        let min = |n: u64| Some(Some(Duration::from_secs(n * 60)));
        for (said, want) in [
            ("snooze", Some(None)),
            ("snooze the reminder", Some(None)),
            ("snooze it for five minutes", min(5)),
            ("snooze that for ten", min(10)),
            ("five more minutes", min(5)),
            ("give me 5 more minutes", min(5)),
            ("a few more minutes", min(5)),
            ("another ten minutes", min(10)),
            ("half an hour longer", min(30)),
            ("remind me again in ten minutes", min(10)),
            ("remind me of that again in an hour", min(60)),
            ("remind me in ten minutes again", min(10)),
            ("remind me again", Some(None)),
            ("remind me later", min(30)),
            ("remind me again a bit later", min(30)),
            ("noch fünf minuten", min(5)),
            ("erinnere mich in zehn minuten nochmal daran", min(10)),
            ("erinnere mich später nochmal", min(30)),
            ("not now in two hours", min(120)),
            ("not now later", min(30)),
            ("nicht jetzt in einer stunde", min(60)),
            ("let me sleep ten more minutes", min(10)),
            ("let me sleep another half an hour", min(30)),
            ("lass mich noch zehn minuten schlafen", min(10)),
            ("let me sleep", None),
            ("remind me in ten minutes to call max", None),
            ("remind me again in ten minutes to call max", None),
            ("another beer", None),
            ("noch ein lied", None),
            ("make it longer", None),
            ("tell me more", None),
        ] {
            assert_eq!(more(said), want, "{said}");
        }
        rang(Rang::Reminder("call Max".into()));
        assert_eq!(again("snooze"), Some((Rang::Reminder("call Max".into()), 600)));
        rang(Rang::Timer("pizza".into()));
        assert_eq!(again("snooze"), Some((Rang::Timer("pizza".into()), 300)));
        assert_eq!(again("five more minutes").map(|(_, secs)| secs), Some(300));
        *RANG.lock().unwrap() = None;
        assert_eq!(again("five more minutes"), None, "nothing rang");
    }

    #[test]
    fn a_reminder_before_something_takes_its_time_from_it() {
        let now = at(10, 0);
        let read = |said: &str| parse_before(said, now);
        for (said, about, minutes) in [
            ("Remind me an hour before my dentist appointment", "dentist", Some(60)),
            ("remind me about my meeting with Max 10 minutes before it starts", "Max", Some(10)),
            ("set a reminder half an hour before the next meeting", "", Some(30)),
            ("Remind me the day before my flight", "flight", None),
            ("Notify me an hour before my dentist appointment", "dentist", Some(60)),
            ("let me know ten minutes before my meeting", "", Some(10)),
            ("remind me an hour before school starts", "school", Some(60)),
            ("Erinnere mich eine Stunde vor meinem Zahnarzttermin", "Zahnarzt", Some(60)),
        ] {
            let args = read(said).unwrap_or_else(|| panic!("{said}"));
            assert_eq!((args["action"].as_str(), args["about"].as_str(), args["in_minutes"].as_i64()), (Some("before"), Some(about), minutes), "{said}: {args}");
        }
        let args = read("Remind me to take the papers 30 minutes before my dentist appointment tomorrow").unwrap();
        assert_eq!((args["text"].as_str(), args["about"].as_str(), args["day"].as_str()), (Some("take the papers"), Some("dentist"), Some("tomorrow")), "{args}");
        let when = |d: u32, h: u32, m: u32| Local.with_ymd_and_hms(2026, 12, d, h, m, 0).unwrap().timestamp_millis();
        let args = read("Remind me two days before Christmas to buy a present").unwrap();
        assert_eq!((args["action"].as_str(), args["text"].as_str(), args["due_ms"].as_i64()), (Some("set"), Some("buy a present"), Some(when(23, 9, 0))), "{args}");
        let args = read("remind me the evening before Christmas").unwrap();
        assert_eq!((args["text"].as_str(), args["due_ms"].as_i64()), (Some("Christmas is tomorrow"), Some(when(24, 19, 0))), "{args}");
        assert_eq!(read("remind me ten minutes before 5 pm").unwrap()["due_ms"].as_i64(), Some(at(16, 50).timestamp_millis()));
        assert_eq!(read("remind me ten minutes before 8 am").unwrap()["due_ms"].as_i64(), Some((at(7, 50) + chrono::Duration::days(1)).timestamp_millis()));
        for other in ["remind me before I leave", "remind me ten minutes before the film ends", "remind me an hour before I have to go", "remind me in an hour to call Max", "remind me to call Max before the film"] {
            assert_eq!(read(other), None, "{other}");
        }
    }

    #[test]
    fn relative_reminders() {
        let now = at(10, 0);
        let (due, what) = parse_request("Remind me in 10 minutes to check the oven", now).unwrap();
        assert_eq!((due, what.as_str()), (at(10, 10), "check the oven"));
        let (due, what) = parse_request("JAI, remind me in an hour and 15 minutes that the pizza is ready", now).unwrap();
        assert_eq!((due, what.as_str()), (at(11, 15), "the pizza is ready"));
        let (due, what) = parse_request("Erinnere mich in 5 Minuten an den Tee", now).unwrap();
        assert_eq!((due, what.as_str()), (at(10, 5), "den Tee"));
        let (due, _) = parse_request("remind me in half an hour to stretch", now).unwrap();
        assert_eq!(due, at(10, 30));
        let (due, _) = parse_request("Erinnere mich in einer halben Stunde ans Lüften", now).unwrap();
        assert_eq!(due, at(10, 30));
        let (due, _) = parse_request("remind me in two hours to call Tony", now).unwrap();
        assert_eq!(due, at(12, 0));
    }

    #[test]
    fn absolute_reminders() {
        let now = at(10, 0);
        let (due, what) = parse_request("Remind me at 6 pm to call Mum", now).unwrap();
        assert_eq!((due, what.as_str()), (at(18, 0), "call Mum"));
        let (due, what) = parse_request("Erinnere mich um 18:30 Uhr, die Wäsche aufzuhängen", now).unwrap();
        assert_eq!((due, what.as_str()), (at(18, 30), "die Wäsche aufzuhängen"));
        let (due, _) = parse_request("remind me at 9 to stand up", now).unwrap();
        assert_eq!(due, at(21, 0), "this morning's 9 has passed: this evening's");
        let next = |h, m| at(h, m) + ChronoDuration::days(1);
        for (said, now, due) in [
            // Said at one in the afternoon, 3 is no hour of the night.
            ("remind me at 3 to call Max", at(13, 0), at(15, 0)),
            ("remind me at 3:30 to call Max", at(13, 0), at(15, 30)),
            ("remind me at 3 to call Max", at(16, 0), next(15, 0)),
            ("Erinnere mich um 3 Uhr an den Zahnarzt", at(13, 0), at(15, 0)),
            ("remind me tomorrow at 3 to call Max", at(13, 0), next(15, 0)),
            ("Erinnere mich morgen um 3 an den Zahnarzt", at(13, 0), next(15, 0)),
            ("remind me at 3 am to call Max", at(13, 0), next(3, 0)),
            ("remind me at 2 to go to bed", at(0, 30), at(2, 0)),
            ("remind me at 8 to call Max", at(22, 0), next(8, 0)),
            ("remind me at 11 to call Max", at(10, 0), at(11, 0)),
            ("Erinnere mich um 9 Uhr an den Zahnarzt", at(10, 0), next(9, 0)),
            ("remind me at 09:00 to call Max", at(10, 0), next(9, 0)),
            ("remind me at 12 to eat", at(10, 0), at(12, 0)),
            // The part of the day, before or after.
            ("remind me at 7 in the evening to call Max", at(10, 0), at(19, 0)),
            ("remind me tomorrow evening at 8 to call Max", at(10, 0), next(20, 0)),
            ("remind me tomorrow morning at 5 to call Max", at(10, 0), next(5, 0)),
            ("Erinnere mich morgen Nachmittag um 3 an den Zahnarzt", at(10, 0), next(15, 0)),
            ("Erinnere mich um 7 abends an den Zahnarzt", at(10, 0), at(19, 0)),
            ("Erinnere mich um 7 am Abend an den Zahnarzt", at(10, 0), at(19, 0)),
            ("remind me tonight at 1 to go to bed", at(22, 0), next(1, 0)),
            ("remind me to book a table for 4 at 6 pm", at(10, 0), at(18, 0)),
            ("set a reminder for 5 to call Max", at(10, 0), at(17, 0)),
            // In words, and its quarters and halves.
            ("Remind me at half past three to call Max", at(13, 0), at(15, 30)),
            ("Erinnere mich um halb acht an die Wäsche", at(13, 0), at(19, 30)),
            ("Erinnere mich morgen um viertel nach drei an den Zahnarzt", at(13, 0), next(15, 15)),
            ("remind me at seven to call Max", at(13, 0), at(19, 0)),
        ] {
            let (is, what) = parse_request(said, now).unwrap_or_else(|| panic!("{said}"));
            assert_eq!(is, due, "{said}");
            assert!(["call Max", "den Zahnarzt", "die Wäsche", "go to bed", "eat", "book a table for 4"].contains(&what.as_str()), "{said}: {what}");
        }
        assert!(parse_request("remind me to buy food for 2", now).is_none(), "for two people");
        let (due, what) = parse_request("remind me tomorrow at 9:15 about the dentist", now).unwrap();
        assert_eq!((due, what.as_str()), (at(9, 15) + ChronoDuration::days(1), "the dentist"));
        let (due, _) = parse_request("Erinnere mich morgen um 7 an das Meeting", now).unwrap();
        assert_eq!(due, at(7, 0) + ChronoDuration::days(1));
        let (due, _) = parse_request("remind me at noon to eat", now).unwrap();
        assert_eq!(due, at(12, 0));
        assert!(parse_request("remind me to buy milk", now).is_none(), "no time: the LLM asks when");
        assert!(parse_request("What time is it", now).is_none());
    }

    /// "On Monday", "next Friday", "am Montag": that day, at 9 unless a time or a part of the day
    /// was said. (The catcher's "yes" says "on Monday at 09:00": it was set for tomorrow at 9,
    /// "on monday" left in its words.)
    #[test]
    fn reminders_on_a_weekday() {
        let now = at(10, 0); // Wednesday, 21 October
        // (By the clock on the wall: summer time ends on Sunday the 25th.)
        let on = |day, h| Local.with_ymd_and_hms(2026, 10, day, h, 0, 0).unwrap();
        let (due, what) = parse_request("remind me on Monday at 09:00 to Max Mustermann die Rechnung schicken", now).unwrap();
        assert_eq!((due, what.as_str()), (on(26, 9), "Max Mustermann die Rechnung schicken"));
        let (due, what) = parse_request("Remind me on Monday to call Max", now).unwrap();
        assert_eq!((due, what.as_str()), (on(26, 9), "call Max"));
        let (due, what) = parse_request("Erinnere mich am Montag um 7 an den Zahnarzt", now).unwrap();
        assert_eq!((due, what.as_str()), (on(26, 7), "den Zahnarzt"));
        let (due, what) = parse_request("remind me Friday evening to water the plants", now).unwrap();
        assert_eq!((due, what.as_str()), (on(23, 19), "water the plants"));
        assert_eq!(parse_request("remind me Friday evening at 8 to call Max", now).unwrap().0, on(23, 20));
        assert_eq!(parse_request("remind me at 6 am monday to run", now).unwrap().0, on(26, 6), "its 'am' is the hour's, not the German day's");
        // Its own weekday: today while the hour is ahead, else a week on; "next" a week on.
        assert_eq!(parse_request("remind me on Wednesday at 11 to stretch", now).unwrap().0, on(21, 11));
        assert_eq!(parse_request("remind me on Wednesday at 9 to stretch", now).unwrap().0, on(28, 9));
        assert_eq!(parse_request("remind me next Wednesday to stretch", now).unwrap().0, on(28, 9));
        // A day without a time is at nine, a part of the day at its hour.
        for (said, when, what) in [
            ("remind me tomorrow to call Max", on(22, 9), "call Max"),
            ("Remind me to call Max tomorrow", on(22, 9), "call Max"),
            ("Erinnere mich morgen an den Zahnarzt", on(22, 9), "den Zahnarzt"),
            ("remind me the day after tomorrow to call Max", on(23, 9), "call Max"),
            ("remind me the day after tomorrow at 5 pm to call Max", on(23, 17), "call Max"),
            ("Erinnere mich übermorgen um 8 an den Müll", on(23, 8), "den Müll"),
            ("remind me this weekend to tidy up", on(24, 9), "tidy up"),
            ("remind me next week to call the bank", on(26, 9), "call the bank"),
            ("remind me in the evening to water the plants", on(21, 19), "water the plants"),
            ("remind me in the morning to water the plants", on(22, 8), "water the plants"),
            ("remind me tomorrow in the evening to water the plants", on(22, 19), "water the plants"),
        ] {
            assert_eq!(parse_request(said, now), Some((when, what.to_string())), "{said}");
        }
        // The day is the reminder's or the task's: only one is when.
        for (said, when, what) in [
            ("remind me tomorrow to call Max at five", on(22, 17), "call Max"),
            ("remind me tomorrow to book the tickets for next week", on(22, 9), "book the tickets for next week"),
            ("remind me tomorrow to prepare for Friday", on(22, 9), "prepare for Friday"),
            ("remind me at five to plan next week", on(21, 17), "plan next week"),
            ("remind me tonight to pack for Friday", on(21, 20), "pack for Friday"),
            ("remind me next week on Friday to call the bank", on(30, 9), "call the bank"),
            ("remind me on Wednesday to pack for tomorrow", on(28, 9), "pack for tomorrow"),
            ("Erinnere mich Freitag Morgen an den Müll", on(23, 9), "den Müll"),
            ("Erinnere mich Freitag Morgen um 8 an den Müll", on(23, 8), "den Müll"),
            ("set a reminder for tomorrow to call Max", on(22, 9), "call Max"),
            ("set a reminder for Friday to call Max", on(23, 9), "call Max"),
            ("remind me this weekend at eleven to tidy up", on(24, 11), "tidy up"),
        ] {
            assert_eq!(parse_request(said, now), Some((when, what.to_string())), "{said}");
        }
        // The weekend that has begun is the one.
        for (now, when) in [(on(24, 8), on(24, 9)), (on(24, 14), on(25, 9)), (on(25, 10), on(25, 19))] {
            assert_eq!(parse_request("remind me this weekend to tidy up", now).unwrap().0, when, "{now}");
        }
        for (said, why) in [("remind me about tomorrow's test", "whose test it is, not when"), ("remind me to pack my bag for tomorrow", "what the bag is for"), ("remind me to book the tickets for next week", "the tickets' week")] {
            assert!(parse_request(said, now).is_none(), "{said}: {why}");
        }
        assert!(parse_request("remind me on Mondays to stretch", now).is_none(), "every Monday is no one day");
        // A day of the calendar, and a part of one.
        for (said, due, about) in [
            ("Remind me on January 3 at 10 to cancel Netflix", (2027, 1, 3, 10), "cancel Netflix"),
            ("remind me on January 3rd to cancel Netflix", (2027, 1, 3, 9), "cancel Netflix"),
            ("Remind me on March 3rd, 2028 to renew my passport", (2028, 3, 3, 9), "renew my passport"),
            ("Remind me on 3 March 2028 at 10 to renew my passport", (2028, 3, 3, 10), "renew my passport"),
            ("Erinnere mich am 3.3.2028 an meinen Pass", (2028, 3, 3, 9), "meinen Pass"),
            ("remind me on March 3rd at 5 pm to call grandma", (2027, 3, 3, 17), "call grandma"),
            ("remind me at 3 on the 14th to pay rent", (2026, 11, 14, 15), "pay rent"),
            ("remind me tomorrow at 9 to meet Max on the 2nd floor", (2026, 10, 22, 9), "meet Max on the 2nd floor"),
            ("remind me at 9 to meet Max on the 2nd floor", (2026, 10, 21, 21), "meet Max on the 2nd floor"),
            ("remind me on the 30th at 6 pm to pay rent", (2026, 10, 30, 18), "pay rent"),
            ("Erinnere mich am 3. Januar um 10 Uhr, Netflix zu kündigen", (2027, 1, 3, 10), "Netflix zu kündigen"),
            ("Erinnere mich am 25. an die Miete", (2026, 10, 25, 9), "die Miete"),
            ("remind me at 6 pm about the May 5th party", (2026, 10, 21, 18), "the May 5th party"),
            ("remind me tomorrow evening to pack my bag", (2026, 10, 22, 19), "pack my bag"),
            ("remind me tomorrow afternoon to call Max", (2026, 10, 22, 15), "call Max"),
            ("Don't let me forget to feed the cat at 6 p.m.", (2026, 10, 21, 18), "feed the cat"),
            ("Ping me at 4:30 pm about football practice", (2026, 10, 21, 16), "football practice"),
        ] {
            let (is, what) = parse_request(said, now).unwrap_or_else(|| panic!("{said}"));
            assert_eq!(((is.year(), is.month(), is.day(), is.hour()), what.as_str()), (due, about), "{said}");
        }
        // ("On the 21st at 11", said that day at four: tonight. At noon of the day before: in the morning.)
        assert_eq!(parse_request("remind me on October 21st at 11 to call Max", on(21, 16)).unwrap().0, on(21, 23));
        assert_eq!(parse_request("remind me on October 21st at 11 to call Max", on(20, 12)).unwrap().0, on(21, 11));
        assert_eq!(parse_request("remind me this evening to call Max", on(21, 20)).unwrap().0, on(21, 21), "the evening has begun");
        assert!(parse_request("ping me", now).is_none());
        // The night the clocks go back: 9 tomorrow is still 9 (it was 8, 24 hours on).
        assert_eq!(parse_request("remind me tomorrow at 9 to stand up", on(24, 10)).unwrap().0, on(25, 9));
    }

    #[test]
    fn a_weekday_is_counted_in_every_month() {
        let now = Local.with_ymd_and_hms(2026, 12, 25, 10, 30, 0).unwrap();
        let nth = |text: &str| parse_nth(text, now).map(|(each, due, what)| (each, due.format("%Y-%m-%d %H:%M").to_string(), what));
        for (said, each, due, what) in [
            ("Remind me every first Monday of the month to pay the rent", "every month on the first monday", "2027-01-04 09:00", "pay the rent"),
            ("Every first Monday of the month, remind me to pay the rent", "every month on the first monday", "2027-01-04 09:00", "pay the rent"),
            ("Remind me to pay the rent every first Monday of the month at eight", "every month on the first monday", "2027-01-04 08:00", "pay the rent"),
            ("Remind me on the last Friday of every month at four to back up my files", "every month on the last friday", "2026-12-25 16:00", "back up my files"),
            ("Remind me every last Friday to back up my files", "every month on the last friday", "2027-01-29 09:00", "back up my files"),
            ("Remind me every month on the second Tuesday to water the plants", "every month on the second tuesday", "2027-01-12 09:00", "water the plants"),
            ("Remind me every second Tuesday of the month to water the plants", "every month on the second tuesday", "2027-01-12 09:00", "water the plants"),
            ("Remind me on the last day of every month to pay the rent", "every month on the last day", "2026-12-31 09:00", "pay the rent"),
            ("Remind me at the end of every month to pay the rent", "every month on the last day", "2026-12-31 09:00", "pay the rent"),
            ("Erinner mich jeden ersten Montag im Monat an die Miete", "every month on the first monday", "2027-01-04 09:00", "die Miete"),
            ("Erinner mich am letzten Freitag jedes Monats an die Miete", "every month on the last friday", "2027-01-29 09:00", "die Miete"),
            ("Erinner mich am Ende jedes Monats an die Miete", "every month on the last day", "2026-12-31 09:00", "die Miete"),
            ("Erinner mich an jedem ersten Montag im Monat an die Miete", "every month on the first monday", "2027-01-04 09:00", "die Miete"),
            ("Erinner mich jeden Ersten an die Miete", "month", "2027-01-01 09:00", "die Miete"),
            ("Remind me every last Sunday in October to change the clocks", "every year on the last sunday in october", "2027-10-31 09:00", "change the clocks"),
            ("Remind me every second Sunday in May to call my mother", "every year on the second sunday in may", "2027-05-09 09:00", "call my mother"),
            ("Erinner mich jeden letzten Sonntag im Oktober an die Uhren", "every year on the last sunday in october", "2027-10-31 09:00", "die Uhren"),
            ("Erinner mich jedes Jahr am letzten Sonntag im Oktober an die Uhren", "every year on the last sunday in october", "2027-10-31 09:00", "die Uhren"),
            ("Remind me every year on the last Friday in November to order gifts", "every year on the last friday in november", "2027-11-26 09:00", "order gifts"),
            ("Every year on the last Friday in November, remind me to order gifts", "every year on the last friday in november", "2027-11-26 09:00", "order gifts"),
            ("Remind me on the last Friday in November every year to order gifts", "every year on the last friday in november", "2027-11-26 09:00", "order gifts"),
            ("Remind me every year on the last Sunday of the year to back up my files", "every year on the last sunday in december", "2026-12-27 09:00", "back up my files"),
            ("Remind me every last Friday of the year to say thank you", "every year on the last friday in december", "2027-12-31 09:00", "say thank you"),
        ] {
            assert_eq!(nth(said), Some((each.to_string(), due.to_string(), what.to_string())), "{said}");
        }
        for other in [
            "Remind me on the first Monday of the month to pay the rent", "Remind me on the last Friday in November to order gifts", "Remind me every second Friday to call Max", "Remind me every third Friday to call Max", "Remind me on Monday to call Max",
            "Erinner mich jeden ersten Advent an die Kerzen", "Remind me every day at 9 to stretch", "Remind me every last Friday of the quarter to file taxes", "Remind me every second Friday of the quarter to send the report",
            "Remind me every year on the first Sunday of Advent to buy candles", "Remind me every year on the last Friday before Christmas to call Max",
            "Remind me tomorrow to cancel the gym that charges at the end of every month",
        ] {
            assert_eq!(nth(other), None, "{other}");
        }
        let nine = Local.with_ymd_and_hms(2027, 1, 4, 9, 0, 0).unwrap();
        let first = code_of(&json!("every month on the first Monday"), nine).unwrap();
        assert_eq!((next_of(first, nine).unwrap().format("%Y-%m-%d %H:%M").to_string(), repeats(first), days_of(first), every(first).is_none()), ("2027-02-01 09:00".into(), "every month on the first Monday".into(), 0, true));
        let last = code_of(&json!("every month on the last friday"), nine).unwrap();
        assert_eq!((next_of(last, nine).unwrap().format("%Y-%m-%d").to_string(), repeats(last)), ("2027-01-29".into(), "every month on the last Friday".into()));
        let clocks = code_of(&json!("every year on the last Sunday in October"), nine).unwrap();
        let next = next_of(clocks, nine).unwrap();
        assert_eq!((next.format("%Y-%m-%d").to_string(), repeats(clocks), days_of(clocks)), ("2027-10-31".into(), "every year on the last Sunday in October".into(), 0));
        assert_eq!(next_of(clocks, next).unwrap().format("%Y-%m-%d").to_string(), "2028-10-29");
        // It keeps its day when only its hour is moved.
        let store = ReminderStore::in_memory();
        store.tool(&json!({"action": "set", "text": "pay the rent", "at": "9:00", "repeat": "every month on the first monday"})).unwrap();
        store.tool(&json!({"action": "move", "id": "rent", "at": "at ten"})).unwrap();
        assert_eq!((repeats(store.list()[0].repeat), code_tod(store.list()[0].repeat).format("%H:%M").to_string()), ("every month on the first Monday".into(), "10:00".into()));
        store.tool(&json!({"action": "move", "id": "rent", "at": "friday"})).unwrap();
        assert_eq!(repeats(store.list()[0].repeat), "every month on the first Friday");
        store.tool(&json!({"action": "move", "id": "rent", "by_minutes": 7 * 1440})).unwrap();
        assert_eq!(repeats(store.list()[0].repeat), "every month on the second Friday");
    }

    #[test]
    fn a_reminder_of_every_month_or_year_and_questions_about_them() {
        let now = Local.with_ymd_and_hms(2026, 12, 25, 10, 30, 0).unwrap();
        let dated = |text: &str| parse_dated(text, now).map(|(each, due, what)| (each, due.format("%Y-%m-%d %H:%M").to_string(), what));
        for (said, each, due, what) in [
            ("remind me every year on the 5th of March to buy flowers", "year", "2027-03-05 09:00", "buy flowers"),
            ("Remind me every month on the 1st to pay the rent", "month", "2027-01-01 09:00", "pay the rent"),
            ("remind me to pay the rent on the 1st of every month at 8 pm", "month", "2027-01-01 20:00", "pay the rent"),
            ("remind me every first of the month to read the meter", "month", "2027-01-01 09:00", "read the meter"),
            ("Every year on March 5th remind me to buy flowers", "year", "2027-03-05 09:00", "buy flowers"),
            ("Remind me every month to pay the rent", "month", "2027-01-01 09:00", "pay the rent"),
            ("Remind me on the first of every month to pay the rent", "month", "2027-01-01 09:00", "pay the rent"),
            ("Remind me every month on the fifteenth at ten to pay the rent", "month", "2027-01-15 10:00", "pay the rent"),
            ("Remind me to pay the rent on the twenty first of every month", "month", "2027-01-21 09:00", "pay the rent"),
            ("Erinnere mich jeden Monat am ersten an die Miete", "month", "2027-01-01 09:00", "die Miete"),
        ] {
            assert_eq!(dated(said), Some((each, due.to_string(), what.to_string())), "{said}");
        }
        for other in ["remind me tomorrow to check what I pay every month", "remind me every day at 9 to stretch", "remind me tomorrow at 5 to cancel the yearly subscription"] {
            assert_eq!(dated(other), None, "{other}");
        }
        let next = |code: i64| next_of(code, now).unwrap().format("%Y-%m-%d %H:%M").to_string();
        let nine = NaiveTime::from_hms_opt(9, 0, 0).unwrap();
        assert_eq!((next(date_code(31, 0, nine)), next(date_code(25, 12, nine)), next(date_code(29, 2, nine))), ("2026-12-31 09:00".into(), "2027-12-25 09:00".into(), "2027-02-28 09:00".into()));
        assert_eq!((code_tod(date_code(29, 12, nine)), repeats(date_code(5, 3, nine)), repeats(date_code(1, 0, nine)), repeats(repeat_code(31, nine))), (nine, "every year on the 5th of March".to_string(), "every month on the 1st".to_string(), "every weekday".to_string()));
        let store = ReminderStore::in_memory();
        store.tool(&json!({"action": "set", "text": "pay the rent", "at": "9:00", "repeat": "month"})).unwrap();
        assert_ne!(code_date(store.list()[0].repeat).0, 0);
        for (said, what, day) in [
            ("whats my next reminder", "next", None),
            ("how many reminders do i have", "list", None),
            ("show pending reminders", "list", None),
            ("what reminders do i have for tomorrow", "list", Some("tomorrow")),
            ("do i have any reminders today", "list", Some("today")),
            ("what reminders did i set", "list", None),
            ("my reminders", "list", None),
        ] {
            assert_eq!(asked(said), Some((what, day.map(str::to_string))), "{said}");
        }
        for other in ["set a reminder", "delete all my reminders", "reminder", "what are reminders for", "remind me tomorrow"] {
            assert_eq!(asked(other), None, "{other}");
        }
        assert!(is_thing("the milk") && is_thing("Max's birthday") && !is_thing("call Max"));
        assert!(is_told("dinner is ready") && is_told("the shop closes at six") && !is_told("check if the oven is hot") && !is_told("call the doctor") && !is_told("the milk"));
        assert_eq!(parse_request("create a reminder for the laundry at 8 pm", now).map(|(_, what)| what).as_deref(), Some("the laundry"));
        assert_eq!(parse_request("don't let me forget the milk at 6 pm", now).map(|(_, what)| what).as_deref(), Some("the milk"));
    }

    #[test]
    fn what_comes_every_so_often_is_asked_for_in_many_ways() {
        let now = Local.with_ymd_and_hms(2026, 12, 28, 14, 10, 20).unwrap();
        for (said, mins, end, what) in [
            ("Remind me every hour to drink water", 60, "", "drink water"),
            ("remind me to stand up every 30 minutes.", 30, "", "stand up"),
            ("Remind me every half hour until six to stretch", 30, "28 18:00", "stretch"),
            ("Remind me every two hours until tomorrow at noon to water the plants", 120, "29 12:00", "water the plants"),
            ("Remind me every hour until Friday at 3 pm to look at the printer", 60, "1 15:00", "look at the printer"),
            ("Remind me every ten minutes for the next hour to check the oven", 10, "28 15:10", "check the oven"),
            ("Remind me every 20 minutes for two hours to turn the bread", 20, "28 16:10", "turn the bread"),
            ("Remind me every hour to stretch for five minutes", 60, "", "stretch for five minutes"),
            ("Set an hourly reminder to drink water", 60, "", "drink water"),
            ("Set a recurring reminder every 45 minutes to call Max", 45, "", "call Max"),
            ("Remind me every hour and a half to rest my eyes", 90, "", "rest my eyes"),
            ("Remind me every couple of hours to eat something", 120, "", "eat something"),
            ("Remind me every few hours to drink", 180, "", "drink"),
            ("From now on remind me every 20 minutes to look away until I tell you to stop", 20, "", "look away"),
            ("Remind me every hour while I'm at the PC to stand up", 60, "", "stand up"),
            ("Every hour, remind me to drink water", 60, "", "drink water"),
            ("Every 30 minutes until six tell me to stretch", 30, "28 18:00", "stretch"),
            ("Tell me every half an hour to sit straight", 30, "", "sit straight"),
            ("Erinnere mich jede Stunde daran, Wasser zu trinken", 60, "", "Wasser zu trinken"),
            ("Erinnere mich alle 30 Minuten bis sechs ans Dehnen", 30, "28 18:00", "Dehnen"),
            ("Erinnere mich alle zwei Stunden bis 20 Uhr an die Wäsche", 120, "28 20:00", "die Wäsche"),
            ("Erinnere mich stündlich ans Trinken", 60, "", "Trinken"),
            ("Alle halbe Stunde erinnere mich ans Aufstehen", 30, "", "Aufstehen"),
        ] {
            let text = straight(said).unwrap_or_else(|| said.to_string());
            let Often { first, repeat: often, what: is, open } = parse_every(&text, now).unwrap_or_else(|| panic!("{said}: {text}"));
            assert_eq!(open, said.contains("until I tell you"), "{said}");
            let (every, until) = every(every_in(&often.to_lowercase(), now).unwrap().0).unwrap();
            assert_eq!((every, until.map_or(String::new(), |until| until.format("%-d %H:%M").to_string()).as_str(), is.as_str()), (mins, end, what), "{said}: {often}");
            assert_eq!(first, now + ChronoDuration::minutes(mins), "{said}");
        }
        // A beginning, an end only Sir sees, every few days and weeks, and the time itself.
        for (said, first, repeat, what, open) in [
            ("Remind me every hour starting at six to drink", "28 18:00", "every hour", "drink", false),
            ("Remind me every two hours from four on to stretch", "28 16:00", "every 2 hours", "stretch", false),
            ("Erinnere mich ab 16 Uhr jede Stunde ans Trinken", "28 16:00", "every hour", "Trinken", false),
            ("Remind me to call Max every hour until he answers", "28 15:10", "every hour", "call Max", true),
            ("Remind me every five minutes until the pizza is ready to check the oven", "28 14:15", "every 5 minutes", "check the oven", true),
            ("Remind me every hour until the meeting to stretch", "28 15:10", "every hour", "stretch", true),
            ("Remind me every other day to water the plants", "29 09:00", "every 2 days", "water the plants", false),
            ("Remind me every two days at six to water the plants", "28 18:00", "every 2 days", "water the plants", false),
            ("Erinnere mich alle drei Tage um 18 Uhr ans Gießen", "28 18:00", "every 3 days", "Gießen", false),
            ("Remind me every week to call grandma", "29 09:00", "every week", "call grandma", false),
            ("Remind me every hour from tomorrow on to drink", "29 09:00", "every hour", "drink", false),
            ("Sag mir jede halbe Stunde, wie spät es ist", "28 14:30", "every 30 minutes", THE_TIME, false),
            ("Remind me every two weeks on Friday at five to take the bins out", "1 17:00", "every 2 weeks", "take the bins out", false),
            ("Remind me every 4 hours at 8 to take my pills", "28 20:00", "every 4 hours", "take my pills", false),
            ("Remind me every hour on the hour to stretch", "28 15:00", "every hour", "stretch", false),
            ("Remind me every hour at half past to stretch", "28 14:30", "every hour", "stretch", false),
            ("Remind me every hour at half past six to stretch", "28 18:30", "every hour", "stretch", false),
            ("Remind me every ten minutes for the next half hour to check the oven", "28 14:20", "every 10 minutes until 14:40", "check the oven", false),
            ("Remind me every ten minutes for half an hour to check the oven", "28 14:20", "every 10 minutes until 14:40", "check the oven", false),
            ("Remind me every 30 minutes for an hour and a half to check the oven", "28 14:40", "every 30 minutes until 15:40", "check the oven", false),
            ("Remind me every 30 minutes today until six to stretch", "28 14:40", "every 30 minutes until 18:00", "stretch", false),
            ("Tell me the time every hour tomorrow", "29 09:00", "every hour until tomorrow at 22:00", THE_TIME, false),
            ("Remind me every hour tomorrow to drink water", "29 09:00", "every hour until tomorrow at 22:00", "drink water", false),
            ("Remind me to drink water every hour today", "28 15:10", "every hour until 22:00", "drink water", false),
            ("Erinnere mich morgen jede Stunde ans Trinken", "29 09:00", "every hour until tomorrow at 22:00", "Trinken", false),
            ("Remind me every two hours on Friday to drink", "1 09:00", "every 2 hours until Friday at 22:00", "drink", false),
            ("Remind me every hour tomorrow morning to drink", "29 09:00", "every hour until tomorrow at 12:00", "drink", false),
            ("Tell me the time every hour tomorrow morning", "29 09:00", "every hour until tomorrow at 12:00", THE_TIME, false),
            ("Remind me every hour tomorrow until six to drink", "29 09:00", "every hour until tomorrow at 18:00", "drink", false),
            ("Remind me every hour tomorrow from nine to five to drink", "29 09:00", "every hour until tomorrow at 17:00", "drink", false),
            ("Remind me tomorrow at ten every hour to drink", "29 10:00", "every hour until tomorrow at 22:00", "drink", false),
            ("Remind me every 30 minutes this evening to drink", "28 18:00", "every 30 minutes until midnight", "drink", false),
            ("Remind me every hour on Monday to drink", "4 09:00", "every hour until 4 January at 22:00", "drink", false),
            ("Erinnere mich übermorgen jede Stunde ans Trinken", "30 09:00", "every hour until Wednesday at 22:00", "Trinken", false),
            ("Remind me hourly to drink.", "28 15:10", "every hour", "drink", false),
            ("Remind me every 20 minutes for two and a half hours to turn the bread", "28 14:30", "every 20 minutes until 16:40", "turn the bread", false),
            ("Remind me every 30 minutes for the next hour and a half to check the oven", "28 14:40", "every 30 minutes until 15:40", "check the oven", false),
            ("Remind me every hour starting tomorrow at 9 until 5 to drink water", "29 09:00", "every hour until tomorrow at 17:00", "drink water", false),
            ("Remind me every ten minutes starting at six for an hour to stretch", "28 18:00", "every 10 minutes until 19:00", "stretch", false),
            ("Remind me every two hours for the next day to stretch", "28 16:10", "every 2 hours until tomorrow at 14:10", "stretch", false),
            ("Remind me every two hours for the next two days to stretch", "28 16:10", "every 2 hours until Wednesday at 14:10", "stretch", false),
            ("Remind me every 45 minutes for the next hour to check the oven", "28 14:55", "every 45 minutes until 15:10", "check the oven", false),
            ("Set a weekly reminder to clean my desk", "29 09:00", "every week", "clean my desk", false),
            ("Set a weekly reminder on Friday at five to clean my desk", "1 17:00", "every week", "clean my desk", false),
            ("Erstelle eine stündliche Erinnerung ans Trinken", "28 15:10", "every hour", "Trinken", false),
            ("Tell me the time every hour", "28 15:00", "every hour", THE_TIME, false),
            ("Every half an hour, tell me what time it is.", "28 14:30", "every 30 minutes", THE_TIME, false),
            ("Sag mir jede Stunde die Uhrzeit", "28 15:00", "every hour", THE_TIME, false),
        ] {
            let text = straight(said).unwrap_or_else(|| said.to_string());
            let often = parse_every(&text, now).unwrap_or_else(|| panic!("{said}: {text}"));
            assert_eq!((often.first.format("%-d %H:%M").to_string().as_str(), often.repeat.as_str(), often.what.as_str(), often.open), (first, repeat, what, open), "{said}");
        }
        for (said, plain) in [
            ("Set a daily reminder at six to drink", "Set a reminder every day at six to drink"),
            ("Set me up a new monthly reminder to pay the rent.", "Set me up a reminder every month to pay the rent"),
            ("I need a yearly reminder on the 5th of March to buy flowers", "remind me every year on the 5th of March to buy flowers"),
            ("Erstelle mir eine tägliche Erinnerung um acht ans Lüften", "Erstelle mir eine Erinnerung jeden Tag um acht ans Lüften"),
        ] {
            assert_eq!(straight(said).as_deref(), Some(plain), "{said}");
            assert!(parse_repeating(plain).is_some() || parse_dated(plain, now).is_some(), "{plain}");
        }
        assert_eq!(straight("Cancel the daily reminder"), None);
        assert_eq!(straight("Make the hourly reminder every two hours"), None);
        // No reminder of this kind: another repeat, a beginning and an end of every day, none left before the end, or nothing said.
        for no in [
            "Remind me every day at 9 to stretch", "Remind me every Monday at 6 pm to call Max", "Remind me in an hour to drink water",
            "Remind me every hour from nine to five to stretch", "Remind me every hour until half past two to stretch", "Tell me the time", "Tell me the time in Tokyo every day",
            "Remind me every hour", "Remind me to renew the hourly rate at six", "How often do you remind me every hour?", "Remind me to send my weekly report on Friday at five",
            "Remind me at five to submit this weekly report", "Remind me tomorrow to cancel that weekly subscription", "Remind me at six about Max's hourly rate",
        ] {
            assert!(parse_every(no, now).is_none(), "{no}: {:?}", parse_every(no, now));
        }
    }

    #[test]
    fn what_comes_every_so_often_goes_on_until_its_end() {
        let at = |h, m| Local.with_ymd_and_hms(2026, 12, 28, h, m, 5).unwrap();
        let code = every_code(30, Some(at(18, 0)));
        assert_eq!((next_of(code, at(17, 30)), next_of(code, at(17, 31)), next_of(every_code(60, None), at(23, 30))), (Some(at(18, 0)), None, Some(at(23, 30) + ChronoDuration::minutes(60))));
        assert_eq!((repeats_at(every_code(60, None), Local::now()), repeats(every_code(120, None)), repeats(every_code(1, None))), ("every hour".into(), "every 2 hours".into(), "every 1 minute".into()));
        // Said late, it keeps its step; every few days, its time of day.
        let days = |n: i64| ChronoDuration::days(n);
        assert_eq!(next_after(every_code(120, None), at(10, 0), at(15, 30)), Some(at(16, 0)));
        assert_eq!(next_after(every_code(60, None), at(15, 0), at(15, 0) + ChronoDuration::milliseconds(400)), Some(at(16, 0)));
        assert_eq!(next_after(every_code(2 * 1440, None), at(18, 0), at(20, 30)), Some(at(18, 0) + days(2)));
        assert_eq!(next_after(every_code(2 * 1440, None), at(18, 0), at(8, 0) + days(5)), Some(at(18, 0) + days(6)));
        assert_eq!(repeats_at(every_code(2 * 1440, None), at(18, 0)), "every 2 days at 18:00");
        assert_eq!(repeats_at(every_code(7 * 1440, None), at(18, 0)), "every week on Monday at 18:00");
        assert_eq!(cancel_words("stop telling me the time").as_deref(), Some(THE_TIME));
        // The tool: the model's own words do, too, and the reminder is found by its text, never by a day.
        let store = ReminderStore::in_memory();
        let told = store.tool(&json!({ "action": "set", "text": "drink water", "repeat": "every 2 hours" })).unwrap();
        assert!(told.ends_with("set every 2 hours: drink water"), "{told}");
        let r = store.list().remove(0);
        assert!((r.due() - Local::now()).num_minutes() >= 118, "{r:?}");
        assert!(store.tool(&json!({ "action": "recurring" })).unwrap().contains("every 2 hours: drink water"));
        assert!(store.cancel("monday").is_empty());
        let told = store.tool(&json!({ "action": "move", "id": "water", "repeat": "every 30 minutes" })).unwrap();
        assert!(told.ends_with("I'll remind you every 30 minutes instead."), "{told}");
        assert!((store.list()[0].due() - Local::now()).num_minutes() < 31);
        assert_eq!((store.cancel("drinking").len(), store.list().len()), (1, 0));
    }

    #[test]
    fn he_stops_reminding_when_told_to() {
        for (said, which) in [
            ("stop reminding me to drink water", "drink water"), ("stop reminding me", "that"), ("stop reminding me every hour", "that"), ("stop telling me to drink water every hour", "drink water"), ("hör auf mir jede stunde die uhrzeit zu sagen", THE_TIME), ("you can stop reminding me now", "that"),
            ("dont remind me to drink water anymore", "drink water"), ("dont remind me anymore", "that"), ("dont remind me of the bins", "the bins"), ("you dont need to remind me about the bins anymore", "the bins"),
            ("no more water reminders", "water"), ("no more reminders about the oven", "the oven"), ("no more reminders", "all"), ("cancel the hourly reminder", "hourly"),
            ("hör auf mich ans trinken zu erinnern", "trinken"), ("hör auf mich zu erinnern", "that"), ("erinnere mich nicht mehr ans trinken", "trinken"), ("erinnere mich nicht mehr", "that"),
            ("lösche die erinnerung an die wäsche", "wäsche"), ("keine erinnerungen mehr", "all"),
        ] {
            assert_eq!(cancel_words(said).as_deref(), Some(which), "{said}");
        }
        for no in ["dont remind me", "stop reading", "remind me to stop", "no more music", "dont let me forget the oven"] {
            assert_eq!(cancel_words(no), None, "{no}");
        }
    }

    #[test]
    fn repeating_requests_in_both_orders_and_both_languages() {
        let (mask, tod, what) = parse_repeating("Every weekday at 7 remind me to take my vitamins").unwrap();
        assert_eq!((mask, tod, what.as_str()), (31, NaiveTime::from_hms_opt(7, 0, 0).unwrap(), "take my vitamins"));
        let (mask, tod, what) = parse_repeating("remind me to put the bins out every Monday at 18:00").unwrap();
        assert_eq!((mask, tod.hour(), what.as_str()), (1, 18, "put the bins out"));
        assert_eq!(parse_repeating("every day at 9 remind me to stretch").map(|r| (r.0, r.1.hour())), Some((127, 9)));
        assert_eq!(parse_repeating("every day at 3 remind me to stretch").map(|r| r.1.hour()), Some(15));
        assert_eq!(parse_repeating("every weekday at half past seven remind me to stretch").map(|r| (r.0, r.1.hour(), r.1.minute())), Some((31, 7, 30)));
        assert_eq!(parse_repeating("On weekdays at 7 remind me to take my vitamins"), Some((31, NaiveTime::from_hms_opt(7, 0, 0).unwrap(), "take my vitamins".to_string())));
        assert_eq!([days_said("every weekday"), days_said("jeden samstag und sonntag"), days_said("every morning"), days_said("on fridays"), days_said("every second tuesday"), days_said("on friday")], [Some(31), Some(96), Some(127), Some(16), None, None]);
        assert_eq!(parse_repeating("remind me every Monday and Thursday at 6:30 pm to water the plants").map(|r| (r.0, r.1.hour(), r.1.minute())), Some((9, 18, 30)));
        assert_eq!(parse_repeating("every weekend at 10 am remind me to call Mum").map(|r| (r.0, r.1.hour())), Some((96, 10)));
        let (mask, tod, what) = parse_repeating("Erinnere mich jeden Montag um 18 Uhr an die Mülltonne").unwrap();
        assert_eq!((mask, tod.hour(), what.as_str()), (1, 18, "die Mülltonne"));
        assert_eq!(parse_repeating("erinnere mich täglich um 8 Uhr an die Tabletten").map(|r| (r.0, r.1.hour())), Some((127, 8)));
        for no in [
            "remind me at 7 to take my vitamins",
            "every weekday at 7 the train leaves",
            "remind me every blue moon at 7 to sleep",
            "remind me to water the plants every other sunday",
            "remind me tomorrow at 9 about the daily standup",
            "remind me tomorrow at 9 about daily standup",
            "remind me at 5 to check the weekends schedule",
        ] {
            assert!(parse_repeating(no).is_none(), "{no}");
        }
        // Without a time, and with it somewhere else.
        for (said, days, hour, what) in [
            ("Remind me every Sunday to pack my bag", 64, 9, "pack my bag"),
            ("remind me every Sunday evening to pack my bag", 64, 19, "pack my bag"),
            ("every morning remind me to take my pill", 127, 8, "take my pill"),
            ("remind me every night at 10 to brush my teeth", 127, 22, "brush my teeth"),
            ("remind me at 5 to leave every weekday", 31, 17, "leave"),
            ("remind me at 7 pm every Sunday to pack my bag", 64, 19, "pack my bag"),
            ("Erinnere mich jeden Abend an die Tabletten", 127, 19, "die Tabletten"),
            ("every day remind me to smile", 127, 9, "smile"),
        ] {
            let (mask, tod, is) = parse_repeating(said).unwrap_or_else(|| panic!("{said}"));
            assert_eq!((mask, tod.hour(), is.as_str()), (days, hour, what), "{said}");
        }
    }

    #[test]
    fn day_words_and_labels() {
        assert_eq!(days_mask("weekdays"), Some(31));
        assert_eq!(days_mask("the Monday"), Some(1));
        assert_eq!(days_mask("montags"), Some(1));
        assert_eq!(days_mask("mondays and fridays"), Some(17));
        assert_eq!(days_mask("every day"), Some(127));
        assert_eq!(days_mask("dentist"), None);
        assert_eq!(repeat_label(31), "every weekday");
        assert_eq!(repeat_label(9), "every Monday and Thursday");
        assert_eq!(repeat_label(21), "every Monday, Wednesday, Friday");
        assert_eq!(cancel_words("cancel the monday reminder").as_deref(), Some("monday"));
        assert_eq!(cancel_words("delete the vitamins reminder").as_deref(), Some("vitamins"));
        assert_eq!(cancel_words("lösche die erinnerung am montag").as_deref(), Some("montag"));
        assert_eq!(cancel_words("cancel all reminders"), None);
        assert!(asks_recurring("what are my recurring reminders") && asks_recurring("welche wiederkehrenden erinnerungen habe ich") && !asks_recurring("what are my reminders"));
    }

    #[test]
    fn the_next_occurrence_skips_to_the_right_day_and_survives_a_clock_change() {
        let tod = NaiveTime::from_hms_opt(7, 0, 0).unwrap();
        // 2026-10-21 is a Wednesday.
        let wed = at(10, 0);
        assert_eq!(next_occurrence(31, tod, wed).unwrap(), Local.with_ymd_and_hms(2026, 10, 22, 7, 0, 0).unwrap());
        assert_eq!(next_occurrence(31, tod, at(6, 0)).unwrap(), Local.with_ymd_and_hms(2026, 10, 21, 7, 0, 0).unwrap(), "later today");
        assert_eq!(next_occurrence(1, tod, wed).unwrap(), Local.with_ymd_and_hms(2026, 10, 26, 7, 0, 0).unwrap(), "next Monday");
        assert_eq!(next_occurrence(4, tod, wed).unwrap(), Local.with_ymd_and_hms(2026, 10, 28, 7, 0, 0).unwrap(), "today's time has passed: next Wednesday");
        assert_eq!(next_occurrence(96, tod, wed).unwrap(), Local.with_ymd_and_hms(2026, 10, 24, 7, 0, 0).unwrap());
        assert!(next_occurrence(0, tod, wed).is_none());
        // Whatever zone the test runs in, an occurrence always carries the same local time of day.
        for day in 0..400 {
            let next = next_occurrence(127, tod, wed + ChronoDuration::days(day)).unwrap();
            assert!(next.time() == tod || (next.hour() == 8 && next.minute() == 0), "{next}");
        }
        assert_eq!(code_tod(repeat_code(31, tod)), tod);
    }

    #[test]
    fn a_day_names_what_comes_once_on_it_and_no_daily_series() {
        let store = ReminderStore::in_memory();
        store.tool(&json!({"action": "set", "text": "take my vitamins", "at": "07:00", "repeat": "every day"})).unwrap();
        let day = Local::now() + ChronoDuration::days(1);
        for said in ["tomorrow", "morgen", day.format("%A").to_string().as_str()] {
            store.tool(&json!({"action": "set", "text": "bring the book", "due_ms": day.timestamp_millis()})).unwrap();
            assert!(store.cancel("today").is_empty());
            assert_eq!(store.cancel(said).iter().map(|r| r.text.as_str()).collect::<Vec<_>>(), ["bring the book"], "{said}");
            assert!(store.cancel(said).is_empty(), "the vitamins stay: {said}");
        }
        assert_eq!(store.list().len(), 1);
    }

    #[test]
    fn a_repeating_reminder_stays_and_moves_on_and_cancels_by_words() {
        let store = ReminderStore::in_memory();
        let now = Local::now();
        let r = store.tool(&json!({"action": "set", "text": "take my vitamins", "at": "07:00", "repeat": "weekdays"})).unwrap();
        assert!(r.contains("every weekday at 07:00"), "{r}");
        store.tool(&json!({"action": "set", "text": "put the bins out", "at": "18:00", "repeat": 1})).unwrap();
        store.tool(&json!({"action": "set", "text": "call the dentist", "in_minutes": 5})).unwrap();
        let list = store.list();
        assert_eq!(list.iter().filter(|r| r.repeat != 0).count(), 2);
        assert!(list.iter().all(|r| r.due() > now - ChronoDuration::seconds(5)));
        let rec = store.tool(&json!({"action": "recurring"})).unwrap();
        assert!(rec.contains("every weekday at 07:00: take my vitamins") && rec.contains("every Monday at 18:00") && !rec.contains("dentist"), "{rec}");
        // Going off moves it on, it does not delete it.
        let bins = list.iter().find(|r| r.text.contains("bins")).unwrap().clone();
        store.reschedule(bins.id, bins.due_ms + 7 * 86_400_000, bins.repeat);
        assert_eq!(store.list().len(), 3);
        assert!(store.cancel("monday").iter().all(|r| r.text.contains("bins")), "by its day");
        assert_eq!(store.cancel("vitamins").len(), 1);
        assert_eq!(store.cancel("dentist").len(), 1);
        assert!(store.list().is_empty());
    }

    #[test]
    fn a_reminder_is_moved_and_brought_back() {
        let _kit = crate::kit::test_lock();
        let store = ReminderStore::in_memory();
        let nine = (Local::now().date_naive() + ChronoDuration::days(1)).and_hms_opt(9, 0, 0).unwrap();
        let at = |h, days| nine.date().and_hms_opt(h, 0, 0).unwrap() + ChronoDuration::days(days);
        let call = store.add("call Max", Local.from_local_datetime(&nine).earliest().unwrap());
        let due = |id: i64| store.list().into_iter().find(|r| r.id == id).map(|r| r.due().naive_local());
        let told = store.tool(&json!({"action": "move", "id": "call max", "at": "at 10:00"})).unwrap();
        let when = spoken_when(Local.from_local_datetime(&at(10, 0)).earliest().unwrap(), Local::now());
        assert!(told.starts_with(&format!("Reminder #{} moved to {when}: call Max", call.id)) && told.ends_with(&format!("Spoken: Very good, Sir. I'll remind you {when} instead.")), "{told}");
        store.tool(&json!({"action": "move", "id": "next", "by_minutes": 120})).unwrap();
        assert_eq!(due(call.id), Some(at(12, 0)));
        store.tool(&json!({"action": "bring_back"})).unwrap();
        assert_eq!(due(call.id), Some(at(10, 0)), "as it was before the last order");
        assert!(store.tool(&json!({"action": "bring_back"})).is_err());
        assert!(store.tool(&json!({"action": "move", "id": "next", "by_minutes": -100_000})).unwrap().contains("already over"));
        assert!(store.tool(&json!({"action": "move", "id": "the plants", "at": "at 10:00"})).is_err());
        // One that repeats: its hour, or its one day.
        store.tool(&json!({"action": "set", "text": "take my vitamins", "at": "07:00", "repeat": "weekdays"})).unwrap();
        let told = store.tool(&json!({"action": "move", "id": "vitamins", "at": "at 8:00"})).unwrap();
        assert!(told.contains("every weekday at 08:00"), "{told}");
        store.tool(&json!({"action": "set", "text": "put the bins out", "at": "18:00", "repeat": "monday"})).unwrap();
        assert!(store.tool(&json!({"action": "move", "id": "bins", "at": "Tuesday"})).unwrap().contains("every Tuesday at 18:00"));
        // Cancelled by mistake.
        assert_eq!(store.meant("that").first().map(|r| r.id), store.list().iter().map(|r| r.id).max(), "the one he set last");
        assert_eq!(store.cancel("all").len(), 3);
        store.tool(&json!({"action": "bring_back"})).unwrap();
        let mut back: Vec<_> = store.list().into_iter().map(|r| (r.text, r.repeat != 0)).collect();
        back.sort();
        assert_eq!(back, [("call Max".to_string(), false), ("put the bins out".to_string(), true), ("take my vitamins".to_string(), true)]);
    }

    #[test]
    fn an_old_database_gets_the_repeat_column() {
        let path = std::env::temp_dir().join(format!("jai-remind-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        {
            let c = Connection::open(&path).unwrap();
            c.execute_batch("CREATE TABLE reminders (id INTEGER PRIMARY KEY AUTOINCREMENT, text TEXT NOT NULL, due_ms INTEGER NOT NULL, created_ms INTEGER NOT NULL); INSERT INTO reminders (text, due_ms, created_ms) VALUES ('old one', 4102444800000, 0);").unwrap();
        }
        let store = ReminderStore::open(&path, crate::widgets::WidgetEngine::in_memory()).unwrap();
        assert_eq!(store.list().iter().map(|r| (r.text.as_str(), r.repeat)).collect::<Vec<_>>(), [("old one", 0)]);
        store.add_repeating("new", Local::now() + ChronoDuration::hours(1), repeat_code(127, NaiveTime::from_hms_opt(9, 0, 0).unwrap()));
        drop(store);
        let again = ReminderStore::open(&path, crate::widgets::WidgetEngine::in_memory()).unwrap();
        assert_eq!(again.list().len(), 2);
        assert!(again.list().iter().any(|r| r.text == "new" && r.repeat != 0));
        let _ = std::fs::remove_file(&path);
    }

    /// He starts before he can speak: what fell due while he was off waits until he can be heard.
    #[tokio::test]
    async fn a_missed_reminder_waits_until_somebody_listens() {
        let store = ReminderStore::in_memory();
        store.add("feed the cat", Local::now() - ChronoDuration::hours(2));
        store.start_runtime();
        tokio::time::sleep(Duration::from_millis(700)).await;
        assert_eq!(store.list().len(), 1, "nobody could hear it yet");
        let mut heard = store.subscribe();
        let said = tokio::time::timeout(Duration::from_secs(3), heard.recv()).await.unwrap().unwrap();
        assert!(said.contains("while I was offline") && said.contains("feed the cat"), "{said}");
        assert!(store.list().is_empty());
    }

    #[test]
    fn that_reminder_is_the_one_he_has_just_told_of() {
        let store = ReminderStore::in_memory();
        let cancel = || store.tool(&json!({ "action": "cancel", "id": "that" })).unwrap();
        let hour = Local::now() + ChronoDuration::hours(1);
        store.add("feed the cat", hour);
        assert!(cancel().contains("feed the cat"), "the only one");
        assert!(cancel().contains("gone already"));
        let first = store.add("water the plants", hour);
        store.add("call Max", hour + ChronoDuration::hours(1));
        assert!(cancel().contains("Which one"), "two, and none was told of");
        assert_eq!(store.list().len(), 2);
        store.told_of(first.id);
        assert!(cancel().contains("water the plants"), "not the one set last");
        assert!(cancel().contains("gone already"), "and the other one stays");
        assert_eq!(store.list().len(), 1);
    }

    #[test]
    fn store_and_tool() {
        let store = ReminderStore::in_memory();
        let out = store.tool(&json!({"action": "set", "text": "Feed the cat", "in_minutes": 30})).unwrap();
        assert!(out.contains("Feed the cat") && out.contains("30 minutes"), "{out}");
        store.tool(&json!({"action": "set", "text": "Call Pepper", "at": "23:59"})).unwrap();
        assert_eq!(store.list().len(), 2);
        assert!(store.tool(&json!({"action": "list"})).unwrap().contains("Call Pepper"));
        assert_eq!(store.cancel("cat").len(), 1);
        assert_eq!(store.cancel("all").len(), 1);
        assert!(store.list().is_empty());
        // "The tea reminder" is not the one about the team, nor the steak.
        for text in ["make tea", "call the team", "Zahnarzttermin"] {
            store.tool(&json!({"action": "set", "text": text, "in_minutes": 30})).unwrap();
        }
        let gone = |said: &str| store.cancel(said).into_iter().map(|r| r.text).collect::<Vec<_>>();
        assert_eq!((gone("tea"), gone("tea"), gone("zahnarzt")), (vec!["make tea".to_string()], vec![], vec!["Zahnarzttermin".to_string()]));
        store.cancel("all");
        // A time with its date is that day, not the next clock time in it.
        let day = Local::now().date_naive() + ChronoDuration::days(3);
        for when in [format!("{}T09:00", day.format("%Y-%m-%d")), format!("{} 9:00", day.format("%d.%m.%Y")), format!("{} at 9am", day.format("%Y-%m-%d"))] {
            store.tool(&json!({"action": "set", "text": "the dentist", "at": when})).unwrap();
            assert_eq!(store.list()[0].due().naive_local(), day.and_hms_opt(9, 0, 0).unwrap(), "{when}");
            store.cancel("all");
        }
        store.tool(&json!({"action": "set", "text": "the dentist", "at": "tomorrow 9:00"})).unwrap();
        assert_eq!(store.list()[0].due().naive_local(), crate::pim::day_meant("tomorrow", Local::now().naive_local()).unwrap().and_hms_opt(9, 0, 0).unwrap());
        store.cancel("all");
        assert_eq!(spoken_in(at(10, 0) + ChronoDuration::seconds(5430), at(10, 0)), "1 hour and 30 minutes");
        assert_eq!(spoken_in(at(10, 1), at(10, 0) + ChronoDuration::milliseconds(1100)), "1 minute");
        assert_eq!(spoken_duration(10), "10 seconds");
        assert_eq!(addressed_to_sir("stretch my legs"), "stretch your legs");
        assert_eq!(addressed_to_sir("call me, I'm late for my train."), "call you, you're late for your train.");
        assert_eq!(addressed_to_sir("den Tee"), "den Tee");
        assert_eq!(told_now("happy new year"), "Happy new year, Sir.");
        assert_eq!(told_now("buy bread"), "Sir, a reminder: buy bread.");
        assert_eq!(told_now("good luck message to Max"), "Sir, a reminder: good luck message to Max.");
    }

    #[test]
    fn a_remark_and_remind_me_is_one_order() {
        let now = Local.with_ymd_and_hms(2026, 10, 21, 10, 0, 0).unwrap(); // a Wednesday
        for (said, order) in [
            ("I have to call Max, remind me at five", "Remind me at five to call Max"),
            ("I need to take out the trash, so remind me tonight.", "Remind me tonight to take out the trash"),
            ("The pizza is in the oven, remind me in ten minutes", "Remind me in ten minutes that The pizza is in the oven"),
            ("I have a dentist appointment tomorrow so remind me at eight", "Remind me at eight about the dentist appointment tomorrow"),
            ("I've got a test on Friday, can you remind me tomorrow?", "Remind me tomorrow about the test on Friday"),
            ("I have to call Max, remind me later", "Remind me to call Max"),
            ("Ich muss Max anrufen, erinnere mich um fünf", "Erinnere mich um fünf daran, Max anrufen"),
        ] {
            assert_eq!(of_remark(said, now).as_deref(), Some(order), "{said}");
        }
        for asked in ["Remind me what's on my calendar tomorrow", "Can you remind me what I have to do tomorrow?"] {
            assert_eq!(parse_request(asked, now), None, "{asked}");
        }
        assert!(parse_request("Remind me at five what to buy", now).is_some());
        // "An hour before": reckoned from the time of what he told.
        let earlier = of_remark("I have a dentist appointment tomorrow at three, remind me an hour before", now).unwrap();
        let (due, what) = parse_request(&earlier, now).unwrap();
        assert_eq!((due, what.as_str()), (Local.with_ymd_and_hms(2026, 10, 22, 14, 0, 0).unwrap(), "the dentist appointment at 15:00"), "{earlier}");
        let (due, what) = parse_request(&of_remark("I have a test on Friday, remind me the day before", now).unwrap(), now).unwrap();
        assert_eq!((due, what.as_str()), (Local.with_ymd_and_hms(2026, 10, 22, 19, 0, 0).unwrap(), "the test"));
        for (said, when, what) in [("I have to call Max, remind me at five", 17, "call Max"), ("Ich muss Max anrufen, erinnere mich um fünf", 17, "Max anrufen"), ("The pizza is in the oven, remind me at noon", 12, "The pizza is in the oven")] {
            assert_eq!(parse_request(&of_remark(said, now).unwrap(), now), Some((Local.with_ymd_and_hms(2026, 10, 21, when, 0, 0).unwrap(), what.to_string())), "{said}");
        }
        for (said, order) in [
            ("Max's birthday is on Sunday, remind me the day before", "Remind me on October 24 at 19:00 that Max's birthday is on Sunday"),
            ("The concert is on Saturday at eight, remind me two hours earlier", "Remind me on October 24 at 18:00 that The concert is on Saturday at eight"),
            ("Remind me at eight I have a dentist appointment tomorrow", "Remind me at eight that I have a dentist appointment tomorrow"),
        ] {
            assert_eq!(of_remark(said, now).as_deref(), Some(order), "{said}");
        }
        for (said, day, hour, what) in [("Max's birthday is on Sunday, remind me the day before", 24, 19, "Max's birthday is on Sunday"), ("The concert is on Saturday at eight, remind me two hours earlier", 24, 18, "The concert is on Saturday at eight"), ("Remind me at eight I have a dentist appointment tomorrow", 21, 20, "I have a dentist appointment tomorrow")] {
            assert_eq!(parse_request(&of_remark(said, now).unwrap(), now), Some((Local.with_ymd_and_hms(2026, 10, day, hour, 0, 0).unwrap(), what.to_string())), "{said}");
        }
        for other in ["Remind me what I have to do tomorrow", "Remind me about the thing I have to do", "My mom will remind me at five", "I asked him to remind me at five", "remind me at five to call Max", "Play some music, remind me at five", "I have a test, remind me an hour before", "That reminds me of Max", "I have to call Max, remind me when I'm back"] {
            assert_eq!(of_remark(other, now), None, "{other}");
        }
    }

    /// However the words stand, it is the reminder the plain sentence makes.
    #[test]
    fn a_reminder_is_asked_for_in_any_order_of_words() {
        let _kit = crate::kit::test_lock();
        for (said, plain) in [
            ("At six, remind me to stretch", "remind me at six to stretch"),
            ("At half past six remind me to call Max", "remind me at half past six to call Max"),
            ("Tomorrow at nine, remind me to call Max", "remind me tomorrow at nine to call Max"),
            ("On Friday, remind me to pay the rent", "remind me on Friday to pay the rent"),
            ("Tonight remind me to charge my phone", "remind me tonight to charge my phone"),
            ("In ten minutes, can you remind me to check the oven?", "remind me in ten minutes to check the oven"),
            ("Can you at six remind me to stretch?", "remind me at six to stretch"),
            ("Tell me in ten minutes to check the oven", "remind me in ten minutes to check the oven"),
            ("Tell me to go home at six", "remind me to go home at six"),
            ("At six, tell me to go home", "remind me to go home at six"),
            ("Make a reminder for six: stretch", "remind me at six to stretch"),
            ("Set a reminder for six next Monday to call Max", "remind me next Monday at six to call Max"),
            ("Set a reminder for six please", "set a reminder for six"),
            ("Stell eine Erinnerung für 6 Uhr abends, Wäsche", "remind me at 6 pm to Wäsche"),
            ("Stell eine Erinnerung für acht Uhr Wäsche", "erinnere mich um acht Uhr an Wäsche"),
            ("I'd like a reminder to call Max at six", "remind me to call Max at six"),
            ("Set a reminder for two birthday presents tomorrow", "remind me of two birthday presents tomorrow"),
            ("Set a reminder for 2 birthday presents tomorrow", "remind me of 2 birthday presents tomorrow"),
            ("Stell eine Erinnerung für sechs Uhr: Wäsche", "erinnere mich um sechs Uhr an Wäsche"),
            ("Let me know at six that dinner is ready", "remind me at six that dinner is ready"),
            ("Give me a shout in ten minutes", "remind me in ten minutes"),
            ("Remind me after ten minutes to call Max", "remind me in ten minutes to call Max"),
            ("Set a reminder for six to stretch", "remind me at six to stretch"),
            ("I need a reminder to call Max at six", "remind me to call Max at six"),
            ("I want to be reminded to call Max at six", "remind me to call Max at six"),
            ("Um sechs erinnere mich ans Dehnen", "erinnere mich um sechs ans Dehnen"),
            ("Morgen um neun, erinnere mich an den Zahnarzt", "erinnere mich morgen um neun an den Zahnarzt"),
            ("Kannst du mich um sechs an die Wäsche erinnern?", "erinnere mich um sechs an die Wäsche"),
            ("Kannst du mich in zehn Minuten daran erinnern, die Pizza rauszuholen?", "erinnere mich in zehn Minuten daran, die Pizza rauszuholen"),
            ("Ich will um sechs an die Wäsche erinnert werden", "erinnere mich um sechs an die Wäsche"),
            ("Lass mich nicht vergessen, um sechs Max anzurufen", "erinnere mich um sechs daran, Max anzurufen"),
            ("Sag mir um sechs, dass ich los muss", "erinnere mich um sechs daran, dass ich los muss"),
            ("Mach mir eine Erinnerung für morgen um neun, Max anrufen", "erinnere mich morgen um neun daran, Max anrufen"),
            ("Every day at six remind me to stretch", "remind me every day at six to stretch"),
        ] {
            let of = |said: &str| crate::phrasings::route(said).unwrap_or_else(|| panic!("{said}"));
            let ((tool, args), (_, its)) = (of(said), of(plain));
            let due = |args: &Value| args["due_ms"].as_i64().unwrap_or(0);
            assert_eq!((tool.as_str(), &args["text"], &args["repeat"]), ("reminders", &its["text"], &its["repeat"]), "{said}: {args}");
            assert!((due(&args) - due(&its)).abs() < 2_000, "{said}: {args}, {its}");
        }
        // No time in front, no reminder at all, or none of his.
        for other in ["Tell me about tomorrow", "Tell me the weather at six", "At six tell me the news", "Tell me a joke in ten minutes", "Let me know when the download is done", "Ich muss Max an die Hausaufgaben erinnern", "When I get home, remind me to feed the cat", "Tell me to turn on the lamp when I come in", "Did you remind me to call Max?", "In my room remind me to look up"] {
            assert_eq!(straight(other), None, "{other}");
        }
    }

    #[test]
    fn a_reminder_for_when_he_is_back_waits_for_him() {
        let _kit = crate::kit::test_lock();
        for (said, what) in [
            ("Remind me to call Max when I'm back", "call Max"),
            ("remind me to water the plants once I get back", "water the plants"),
            ("Remind me when I get home to feed the cat", "feed the cat"),
            ("Remind me when I'm back home to call Max", "call Max"),
            ("Remind me to do my homework when I'm back from school", "do my homework"),
            ("Remind me when I get back from the gym to drink water", "drink water"),
            ("Remind me when I'm back home from work to call Max", "call Max"),
            ("Remind me when I get back from football practice to call Max", "call Max"),
            ("Remind me to call Max when I'm back from football practice", "call Max"),
            ("Remind me when I'm back from work buy milk, eggs and bread", "buy milk, eggs and bread"),
            ("Remind me when I'm back from work ask Max about the car", "ask Max about the car"),
            ("Remind me when I'm back from the grocery store, call Max", "call Max"),
            ("Remind me when I'm back from band rehearsal to call Max", "call Max"),
            ("Remind me when I'm back from work tell Max to call", "tell Max to call"),
            ("When I get home, remind me to feed the cat", "feed the cat"),
            ("Wenn ich nach Hause komme, erinnere mich an die Wäsche", "die Wäsche"),
            ("When I get home, can you remind me to feed the cat?", "feed the cat"),
            ("When I get home I want you to remind me to feed the cat", "feed the cat"),
            ("Remind me when I'm back from work talk to Mom", "talk to Mom"),
            ("Remind me when I'm back from school that the oven is on", "the oven is on"),
            ("remind me to feed the cat when I come home", "feed the cat"),
            ("Erinnere mich an die Wäsche, wenn ich nach Hause komme", "die Wäsche"),
            ("JAI, remind me when I am back to check the oven", "check the oven"),
            ("Erinnere mich, wenn ich zurück bin, Max anzurufen", "Max anzurufen"),
            ("erinnere mich sobald ich wieder da bin an den Müll", "den Müll"),
        ] {
            assert_eq!(parse_back(said).as_deref(), Some(what), "{said}");
        }
        // What he must do at an hour is offered; what has none, or is a story, is not.
        for (said, tool, asks, what) in [
            ("I have to call Max at three", "reminders", "Shall I remind you", "call Max"),
            ("I need to leave in twenty minutes.", "reminders", "Shall I remind you in 20 minutes, Sir?", "leave"),
            ("Jay, I must take my pills at eight in the evening", "reminders", "Shall I remind you", "take my pills"),
            ("Ich muss um drei Max anrufen", "reminders", "Shall I remind you", "Max anrufen"),
            ("I need to get up at seven tomorrow", "set_smart_morning_alarm", "Shall I wake you at 7:00 tomorrow, Sir?", ""),
            ("I still have to get up at seven", "set_smart_morning_alarm", "Shall I wake you at 7:00, Sir?", ""),
            ("Ich muss morgen um halb sieben aufstehen", "set_smart_morning_alarm", "Shall I wake you at 6:30 tomorrow, Sir?", ""),
        ] {
            let (asked, args) = crate::phrasings::route(said).unwrap_or_else(|| panic!("{said}"));
            assert_eq!((asked.as_str(), args["offer"]["tool"].as_str()), (crate::missing::TOOL, Some(tool)), "{said}: {args}");
            assert!(args["question"].as_str().is_some_and(|q| q.starts_with(asks)), "{said}: {args}");
            assert!(what.is_empty() || args["offer"]["args"]["text"] == what, "{said}: {args}");
        }
        let at = |day: u32, hour: u32| Local.with_ymd_and_hms(2026, 3, day, hour, 0, 0).unwrap();
        for (said, now, due) in [
            ("I have to call Max at seven", at(3, 14), at(3, 19)),
            ("I have to leave in two hours", at(3, 14), at(3, 16)),
        ] {
            assert_eq!(must(said, now).map(|(due, _)| due), Some(due), "{said}");
        }
        for said in ["I should have been there at 8", "I must have left my phone there at 5", "Ich muss um acht mein Handy dort vergessen haben", "I have to buy milk", "I have to go now", "I should go to bed", "I have to hand in 3 essays and I have no idea how", "I must say that was good", "I have to call Max at three, remind me at two"] {
            assert_eq!(must(said, Local::now()), None, "{said}");
        }
        // A time is the time's; without "back" it is no such reminder.
        for said in ["remind me at 6 pm when I'm back to call Max", "remind me to call Max in ten minutes", "remind me to call Max", "when I'm back, play music"] {
            assert_eq!(parse_back(said), None, "{said}");
        }
        // Stored, listed, said once when he is back, and kept across a restart (the kit's store).
        let store = ReminderStore::in_memory();
        assert_eq!(store.tool(&json!({"action": "when_back", "text": "call Max"})).unwrap(), "Reminder set for when you are back: call Max");
        assert!(store.tool(&json!({"action": "list"})).unwrap().contains("When you are back: call Max"));
        let mut was_away = false;
        assert!(!back_now(&mut was_away, 20, false, false), "he never left");
        assert!(!back_now(&mut was_away, 400, false, false) && was_away, "five minutes still: away");
        assert!(!back_now(&mut was_away, 90, false, false), "not at the keyboard yet");
        assert!(!back_now(&mut was_away, 3, true, false), "the screen is still locked");
        assert!(back_now(&mut was_away, 3, false, false) && !was_away, "back");
        assert_eq!(due_when_back().as_deref(), Some("Welcome back, Sir. You asked me to remind you: call Max."));
        assert_eq!(due_when_back(), None, "said once");
        // Cancelled by its words, like any other.
        store.tool(&json!({"action": "when_back", "text": "call Max"})).unwrap();
        assert!(store.tool(&json!({"action": "cancel", "id": "max"})).unwrap().contains("call Max"));
        assert_eq!(due_when_back(), None);
        assert!(crate::phrasings::route(&crate::wake::canon("Remind me to call Max when I'm back")).is_some_and(|(name, args)| name == "reminders" && args["action"] == "when_back"));
    }
}
