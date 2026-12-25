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
use std::time::Duration;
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
        1 => format!("tomorrow at {time}"),
        2..=6 => format!("on {} at {time}", due.format("%A")),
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

fn unit_secs(unit: &str) -> Option<i64> {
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
    re(&format!(r"\b(?:on|am)\s+(?P<date>(?:the\s+)?(?:{month}\b\.?\s+(?:the\s+)?\d{{1,2}}(?:st|nd|rd|th)?\b|\d{{1,2}}(?:st|nd|rd|th|\.)?\s+(?:of\s+)?{month}\b|\d{{1,2}}(?:(?:st|nd|rd|th)\b|\.(?:\d{{1,2}}\.)?(?:\s|$))))"))
});
/// "on Monday", "next Friday", "am Montag", with a part of the day ("Friday evening").
static WEEKDAY: LazyLock<Regex> = LazyLock::new(|| {
    re(r"\b(?:(?:on|am|this|next|coming|nächsten|naechsten|kommenden|diesen)\s+)?(?:monday|tuesday|wednesday|thursday|friday|saturday|sunday|montag|dienstag|mittwoch|donnerstag|freitag|samstag|sonnabend|sonntag)(?:\s+(?P<part>morning|afternoon|evening|night|früh|frueh|vormittag|nachmittag|abend|nacht|morgen))?\b")
});

/// The day of the calendar `text` names: its date (the next one, once this year's or this
/// month's `tod` is over) and where it stands. `another`: he has said tomorrow already.
fn on_date(text: &str, tod: NaiveTime, now: chrono::NaiveDateTime, another: bool) -> Option<(chrono::NaiveDate, std::ops::Range<usize>)> {
    let c = ON_DATE.captures(text)?;
    let mut said = c["date"].trim().replace(" the ", " ");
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
    let date = if date.and_time(tod) > now { date } else { date.checked_add_months(chrono::Months::new(over))? };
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

fn code_tod(code: i64) -> NaiveTime {
    let mins = (code >> 8) as u32;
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

/// "what are my recurring reminders", "welche wiederkehrenden erinnerungen habe ich".
pub fn asks_recurring(s: &str) -> bool {
    static ASK: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:(?:what are|list|show|read|whats|what s)(?: me)? (?:my|all|the|all my) (?:recurring|repeating|regular) reminders|(?:what|which) (?:recurring|repeating) reminders do i have|(?:welche|zeig(?: mir)?|liste) (?:meine |die )?(?:wiederkehrenden|regelmäßigen|regelmaessigen|wiederholenden) erinnerungen(?: habe ich)?)$")
    });
    ASK.is_match(s.trim())
}

/// "cancel the Monday reminder", "delete the vitamins reminder", "lösche die Erinnerung am
/// Montag": the words that name it.
pub fn cancel_words(s: &str) -> Option<String> {
    static CANCEL: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:cancel|delete|remove|stop|lösche|lösch|entferne|streiche)\s+(?:the\s+|my\s+|die\s+|meine\s+|den\s+|das\s+)?(?:(?:recurring|repeating|wiederkehrende|wiederholende)\s+)?(?:(?P<a>[a-zäöüß]+(?:\s+[a-zäöüß]+){0,2})\s+(?:reminders?|erinnerung)|(?:reminders?|erinnerung)\s+(?:on|for|am|für|zu|an)\s+(?P<b>[a-zäöüß]+))$")
    });
    let c = CANCEL.captures(s.trim())?;
    let w = c.name("a").or(c.name("b"))?.as_str();
    (!matches!(w, "all" | "alle" | "my" | "the" | "next" | "last")).then(|| w.to_string())
}

static REQUEST: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:jai\s*,?\s*)?(?:please\s+|bitte\s+|can you\s+|could you\s+|kannst du\s+|kannst du mich\s+)?(?:remind me|ping me|(?:don'?t|don t|do not|never) let me forget|make sure (?:that )?i (?:don'?t|don t|do not) forget|set a reminder|set reminder|create a reminder|add a reminder|erinnere mich|erinner mich|erinnere|stell eine erinnerung|erstelle eine erinnerung)\b(?P<rest>.*)$")
});

/// Whether the day at `at` is one of the task's: "the tickets for next week", "to pack for
/// Friday", "about tomorrow's test". ("A reminder for Friday" is for that day.)
fn of_task(text: &str, at: &std::ops::Range<usize>) -> bool {
    static BEFORE: LazyLock<Regex> = LazyLock::new(|| re(r"(?:^|\s)(?P<by>\S+)\s+(?:for|of|about|after|für|fuer|von|vom|über)\s+(?:the\s+|den\s+|die\s+|das\s+)?$"));
    text[at.end..].starts_with(['\'', '’'])
        || BEFORE.captures(&text[..at.start]).is_some_and(|c| !matches!(c["by"].trim_end_matches('s'), "reminder" | "erinnerung" | "alarm" | "wecker" | "timer" | "me" | "mich"))
}

/// When a time expression in `text` points to, and the text with that expression removed.
pub fn parse_when(text: &str, now: DateTime<Local>) -> Option<(DateTime<Local>, String)> {
    let mut lower = crate::listening_lock::times_in_figures(text, &["at", "um", "gegen"]).unwrap_or_else(|| text.to_string()).to_lowercase();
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
        let days = if c.name("two").is_some() { 2 } else if weekend { (5 - since_monday).max(0) } else { 7 - since_monday + on };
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
        &c["by"] != "for" || whole || before.is_empty() || before.ends_with("reminder")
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
        date += ChronoDuration::days(1);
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
    s = s.trim_matches(|c: char| c == ',' || c == '.' || c == '!' || c == '?' || c.is_whitespace()).to_string();

    for _ in 0..3 {
        for prefix in ["to ", "that ", "about ", "of ", "an ", "daran, ", "daran ", "dass ", "zu ", "please ", "bitte ", "me to ", "mich an ", "mich "] {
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
    re(r",?\s*\b(?:when|once|as soon as|after) i(?:'m|’m|m| am| get| come) back\b|,?\s*\b(?:when|once|as soon as) i return\b|,?\s*\b(?:wenn|sobald) ich (?:wieder )?(?:zurück|da) bin\b|,?\s*\b(?:wenn|sobald) ich (?:wieder )?zurückkomme\b")
});

/// A "remind me … when I'm back" request: what to be reminded of. None when it is not one, or
/// when it names a time ("remind me at six when I'm back" is the time's).
pub fn parse_back(text: &str) -> Option<String> {
    let lower = text.trim().to_lowercase();
    let rest = REQUEST.captures(&lower)?.name("rest")?.as_str().to_string();
    let m = BACK.find(&rest)?;
    let remaining = format!("{} {}", &rest[..m.start()], &rest[m.end()..]);
    if parse_when(&remaining, Local::now()).is_some() {
        return None;
    }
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
            r"(?P<so>(?:(?:so|and|then|please|can\s+you|could\s+you|also|und|dann|bitte|kannst\s+du)\s+)*)(?:remind\s+me|erinnere?\s+mich)(?:\s+(?:of|about)\s+(?:it|that|this)|\s+daran)?(?:\s+(?P<when>.+?))?[.!?\s]*$"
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
        let event = if timed { crate::pim::in_the_evening(event, what) } else { event };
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

/// A full "remind me …" request: (when, what). None when it is not one or has no time.
pub fn parse_request(text: &str, now: DateTime<Local>) -> Option<(DateTime<Local>, String)> {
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

// ----------------------------------------------------------------------------- store ----

struct Inner {
    conn: Option<Mutex<Connection>>,
    items: RwLock<Vec<Reminder>>,
    alerts: broadcast::Sender<String>,
    widgets: Option<WidgetEngine>,
    next_id: Mutex<i64>,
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
        let items: Vec<Reminder> = {
            let mut stmt = conn.prepare("SELECT id, text, due_ms, repeat FROM reminders ORDER BY due_ms ASC")?;
            let rows = stmt.query_map([], |r| Ok(Reminder { id: r.get(0)?, text: r.get(1)?, due_ms: r.get(2)?, repeat: r.get(3)? }))?;
            rows.flatten().collect()
        };
        info!("[REMIND] {} pending reminder(s)", items.len());
        let store = Self::with(items, Some(conn), Some(widgets));
        store.sync_widget();
        Ok(store)
    }

    pub fn in_memory() -> Self {
        Self::with(Vec::new(), None, None)
    }

    fn with(items: Vec<Reminder>, conn: Option<Connection>, widgets: Option<WidgetEngine>) -> Self {
        let (alerts, _) = broadcast::channel(16);
        let next = items.iter().map(|r| r.id).max().unwrap_or(0) + 1;
        Self {
            inner: Arc::new(Inner { conn: conn.map(Mutex::new), items: RwLock::new(items), alerts, widgets, next_id: Mutex::new(next) }),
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

    /// A repeating reminder that has gone off waits for its next day.
    fn reschedule(&self, id: i64, due_ms: i64) {
        {
            let mut items = self.inner.items.write().unwrap_or_else(|e| e.into_inner());
            if let Some(r) = items.iter_mut().find(|r| r.id == id) {
                r.due_ms = due_ms;
            }
            items.sort_by_key(|r| r.due_ms);
        }
        if let Some(conn) = &self.inner.conn {
            let _ = conn.lock().unwrap_or_else(|e| e.into_inner()).execute("UPDATE reminders SET due_ms = ?1 WHERE id = ?2", params![due_ms, id]);
        }
        self.sync_widget();
    }

    /// Which reminders `said` names: those that hold its words as words of their own ("tea" is not
    /// in "call the team"); where none does, those that hold it anywhere, if it is a word long
    /// enough to mean something ("Zahnarzt" in "Zahnarzttermin").
    fn named(&self, said: &str) -> impl Fn(&str) -> bool {
        let plain = |s: &str| format!(" {} ", s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" "));
        let (part, words) = (said.trim().to_lowercase(), plain(said));
        let whole = self.list().into_iter().map(|r| r.text).chain(back_list().into_iter().map(|(_, text)| text)).any(|text| plain(&text).contains(&words));
        move |text| if whole { plain(text).contains(&words) } else { part.chars().count() > 3 && text.to_lowercase().contains(&part) }
    }

    /// By id, "all", "last"/"next", or words of the text (or, for a repeating one, its days).
    pub fn cancel(&self, target: &str) -> Vec<Reminder> {
        let items = self.list();
        let t = target.trim().to_lowercase();
        let hits: Vec<Reminder> = if t == "all" || t == "alle" || t == "everything" {
            items
        } else if t == "next" || t == "first" {
            items.into_iter().take(1).collect()
        } else if t == "last" || t == "latest" {
            items.into_iter().max_by_key(|r| r.id).into_iter().collect()
        } else if let Ok(id) = t.trim_start_matches('#').parse::<i64>() {
            items.into_iter().filter(|r| r.id == id).collect()
        } else {
            let named = self.named(&t);
            let by_text: Vec<Reminder> = items.iter().filter(|r| named(&r.text)).cloned().collect();
            match days_mask(&t) {
                // ("The Monday one": the one that repeats on exactly those days, else any that does on one of them.)
                Some(d) if by_text.is_empty() => {
                    let exact: Vec<Reminder> = items.iter().filter(|r| r.repeat != 0 && r.repeat as u8 == d).cloned().collect();
                    if exact.is_empty() { items.into_iter().filter(|r| r.repeat != 0 && d & r.repeat as u8 != 0).collect() } else { exact }
                }
                _ => by_text,
            }
        };
        let ids: Vec<i64> = hits.iter().map(|r| r.id).collect();
        if !ids.is_empty() {
            self.delete(&ids);
        }
        hits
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
                        match next_occurrence(r.repeat as u8, code_tod(r.repeat), now).filter(|_| r.repeat != 0) {
                            Some(next) => store.reschedule(r.id, next.timestamp_millis()),
                            None if r.repeat != 0 => store.delete(&[r.id]),
                            None => {}
                        }
                    }
                    for r in due {
                        let missed = r.due_ms < started.timestamp_millis() - 60_000;
                        let what = addressed_to_sir(r.text.trim_end_matches('.'));
                        let message = if missed {
                            format!("Sir, while I was offline you asked to be reminded {}: {what}.", spoken_when(r.due(), now))
                        } else {
                            format!("Sir, a reminder: {what}.")
                        };
                        info!("[REMIND] Due: #{} '{}'", r.id, r.text);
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
                    dated.then(as_date).flatten().or_else(|| parse_when(&spec, now).map(|(d, _)| d)).or_else(as_date).ok_or_else(|| format!("I could not understand the time '{when}'."))?
                } else {
                    parse_when(text, now).map(|(d, _)| d).ok_or("reminders(set) needs 'in_minutes' or 'at'.")?
                };
                // "repeat": the days (a bit mask or words); it goes off at `due`'s time of day on those days.
                let mask = args.get("repeat").and_then(|v| v.as_u64().map(|n| n as u8).or_else(|| days_mask(v.as_str()?)));
                if let Some(mask) = mask.filter(|m| *m != 0) {
                    let code = repeat_code(mask, due.time());
                    let first = next_occurrence(mask, due.time(), now).unwrap_or(due);
                    let r = self.add_repeating(text, first, code);
                    return Ok(format!("Reminder #{} set {} at {}: {}", r.id, repeat_label(mask), due.format("%H:%M"), r.text));
                }
                let r = self.add(text, due);
                Ok(format!("Reminder #{} set {} (in {}): {}", r.id, spoken_when(due, now), spoken_in(due, now), r.text))
            }
            // "Remind me to call Max when I'm back": said once he is back (`due_when_back`).
            "when_back" => {
                let text = crate::tools::str_arg(args, &["text", "message", "what", "reminder"]).ok_or("reminders(when_back) needs 'text'.")?;
                crate::kit::put(BACK_KIND, &crate::kit::stamp(), &json!({ "text": text }))?;
                Ok(format!("Reminder set for when you are back: {text}"))
            }
            "recurring" => {
                let items: Vec<String> = self.list().iter().filter(|r| r.repeat != 0).map(|r| format!("#{} {} at {}: {}", r.id, repeat_label(r.repeat as u8), code_tod(r.repeat).format("%H:%M"), r.text)).collect();
                if items.is_empty() { Ok("No recurring reminders.".into()) } else { Ok(items.join("\n")) }
            }
            "list" | "show" => {
                let items = self.list();
                let back = back_list();
                if items.is_empty() && back.is_empty() {
                    return Ok("No reminders are pending.".into());
                }
                Ok(items
                    .iter()
                    .map(|r| match r.repeat {
                        0 => format!("#{} {} (in {}): {}", r.id, spoken_when(r.due(), now), spoken_in(r.due(), now), r.text),
                        c => format!("#{} {} at {}: {}", r.id, repeat_label(c as u8), code_tod(c).format("%H:%M"), r.text),
                    })
                    .chain(back.iter().map(|(_, text)| format!("When you are back: {text}")))
                    .collect::<Vec<_>>()
                    .join("\n"))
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
                        removed.push(text);
                    }
                }
                if removed.is_empty() {
                    Err(format!("No reminder matches '{target}'."))
                } else {
                    Ok(format!("Cancelled {} reminder(s): {}", removed.len(), removed.join("; ")))
                }
            }
            other => Err(format!("Unknown reminders action '{other}' (set, when_back, list, cancel).")),
        }
    }
}

pub fn tool_definition() -> Value {
    json!({"type": "function", "function": {
        "name": "reminders",
        "description": "Reminders for Sir: action set (text + in_minutes, or at 'HH:MM' / 'tomorrow 9:00'; add repeat 'weekdays' / 'monday' / 'every day' for a recurring one), recurring (list those), when_back (text: said when Sir is back at the PC), list, or cancel (id, words of the text, 'next' or 'all'). JAI announces them when due.",
        "parameters": {"type": "object", "properties": {
            "action": {"type": "string", "enum": ["set", "when_back", "list", "recurring", "cancel"]},
            "text": {"type": "string", "description": "What to remind Sir of"},
            "in_minutes": {"type": "number"},
            "at": {"type": "string", "description": "e.g. 18:30, 6 pm, tomorrow 9:00"},
            "id": {"type": "string"},
            "repeat": {"type": "string", "description": "days it repeats on, e.g. weekdays, monday, every day"}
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
        assert_eq!(parse_request("remind me this evening to call Max", on(21, 20)).unwrap().0, on(21, 21), "the evening has begun");
        assert!(parse_request("ping me", now).is_none());
        // The night the clocks go back: 9 tomorrow is still 9 (it was 8, 24 hours on).
        assert_eq!(parse_request("remind me tomorrow at 9 to stand up", on(24, 10)).unwrap().0, on(25, 9));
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
        store.reschedule(bins.id, bins.due_ms + 7 * 86_400_000);
        assert_eq!(store.list().len(), 3);
        assert!(store.cancel("monday").iter().all(|r| r.text.contains("bins")), "by its day");
        assert_eq!(store.cancel("vitamins").len(), 1);
        assert_eq!(store.cancel("dentist").len(), 1);
        assert!(store.list().is_empty());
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
        assert_eq!(store.list()[0].due().naive_local(), (Local::now().date_naive() + ChronoDuration::days(1)).and_hms_opt(9, 0, 0).unwrap());
        store.cancel("all");
        assert_eq!(spoken_in(at(10, 0) + ChronoDuration::seconds(5430), at(10, 0)), "1 hour and 30 minutes");
        assert_eq!(spoken_in(at(10, 1), at(10, 0) + ChronoDuration::milliseconds(1100)), "1 minute");
        assert_eq!(spoken_duration(10), "10 seconds");
        assert_eq!(addressed_to_sir("stretch my legs"), "stretch your legs");
        assert_eq!(addressed_to_sir("call me, I'm late for my train."), "call you, you're late for your train.");
        assert_eq!(addressed_to_sir("den Tee"), "den Tee");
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

    #[test]
    fn a_reminder_for_when_he_is_back_waits_for_him() {
        let _kit = crate::kit::test_lock();
        for (said, what) in [
            ("Remind me to call Max when I'm back", "call Max"),
            ("remind me to water the plants once I get back", "water the plants"),
            ("JAI, remind me when I am back to check the oven", "check the oven"),
            ("Erinnere mich, wenn ich zurück bin, Max anzurufen", "Max anzurufen"),
            ("erinnere mich sobald ich wieder da bin an den Müll", "den Müll"),
        ] {
            assert_eq!(parse_back(said).as_deref(), Some(what), "{said}");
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
