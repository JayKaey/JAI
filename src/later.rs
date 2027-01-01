//! Orders with a delay (Sir, 2026-11-13: "Play music in one minute" was taken for a song called
//! "music in one minute", the library was searched and "One" played).
//!
//! "Play music in one minute", "close the board at 18:30", "in ten minutes show the briefing",
//! "spiel in einer Minute Musik", "um 18:30 zeig mir das Briefing": an order he knows and when
//! it is to be carried out. The sentence is read for its time clause (`clause`: first or last
//! in English, also after the verb in German; a sober grammar, nothing that could mean two
//! times), and it is a delayed order only when
//!
//! * without the clause it is an order the fast path reads (`brain::fast_as_said`,
//!   `brain::another_way`, or several of them in one sentence), and
//! * as it stands it is not understood, or only by a rule that took the clause's words for
//!   part of a name (a song called "music in one minute") or read the sentence as if the
//!   clause were not there.
//!
//! What is understood as a whole stays what it was: timers, reminders, alarms, the sleep timer
//! ("stop the music in 20 minutes"), the PC's power dialogue, calendar entries, a note that
//! holds a time, and every question.
//!
//! The orders wait in the kit's store, so they survive a restart; one that fell due while he
//! was off is not run late: it is dropped, and he says so once at the next start (`load`).
//! When one falls due the app carries it out as if Sir had just said it (`fall_due`,
//! `Jai::run_put_off`). "What is scheduled", "cancel that" right after, "cancel the second
//! one", "cancel the scheduled music", "cancel everything scheduled" (`command`,
//! `cancel_just_made`); `planned` is for the HUD.
//!
//! Only orders the fast path reads can be put off: one that needs the language model would be
//! guessed at again, minutes later and with nobody there to be asked.
//!
//! An order can wait for something to happen instead ("when the download is done, shut down the
//! PC", "stop the music after this song"; `once`, `wait_for`): `watch_and_tell` looks for it and
//! says that it has `happened`. It goes on waiting when he is started anew within minutes
//! (`goes_on`); after longer, what it waited for is no longer known, and he says so.

use crate::brain::Fast;
use crate::intents::Intent;
use crate::kit::say;
use chrono::{DateTime, Duration as Span, Local, NaiveTime, TimeZone};
use crate::pattern::{re, Regex};
use serde_json::{json, Value};
use std::cell::Cell;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The kit's tool that keeps, lists and drops them.
pub const TOOL: &str = "scheduled_order";
/// Their kind in the kit's store, and their block on the board.
const KIND: &str = "later";
pub const BLOCK: &str = "kit_later";
/// How many may wait at once, and how far ahead one may lie.
const MOST: usize = 20;
const FARTHEST: i64 = 7 * 86_400;
/// How long before it is due a shutdown is announced.
const AHEAD: Span = Span::minutes(1);

// ---------------------------------------------------------------------- the time clause ----

/// When an order is to be carried out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    /// So many seconds after it is given.
    In(i64),
    /// The next time the clock shows this. `either`: said without its half of the day ("at
    /// half past six"), so the morning's or the evening's, whichever comes first. `tomorrow`:
    /// said for tomorrow.
    At { hour: u32, minute: u32, either: bool, tomorrow: bool },
    /// At this time of a day that was named ("on Sunday at eight", "am 31. Dezember um 20 Uhr").
    On { day: chrono::NaiveDate, hour: u32, minute: u32 },
}

/// Whose words a clause is in, where they say ("in einer Minute", "at 7 pm"); digits and
/// "minute" alone are anybody's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tongue {
    English,
    German,
    Either,
}

/// A sentence with a time clause: when, and the sentence without the clause as it was said.
#[derive(Debug, Clone, PartialEq)]
pub struct Clause {
    pub when: When,
    pub rest: String,
    /// The clause's own words, as words are compared (small letters, no punctuation).
    words: Vec<String>,
    /// It stood first ("in ten minutes show the briefing"): everything after it is put off.
    pub leads: bool,
}

const NUMBER: &str = r"\d{1,3}|a|an|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|fifteen|twenty five|twenty|thirty|forty five|forty|fifty|sixty|ninety|ein|eine|einer|einem|einen|zwei|drei|vier|fünf|sechs|sieben|acht|neun|zehn|elf|zwölf|fünfzehn|fünfundzwanzig|zwanzig|dreißig|fünfundvierzig|vierzig|fünfzig|sechzig|neunzig";
const UNIT: &str = r"seconds?|secs?|minutes?|mins?|hours?|hrs?|sekunden?|minuten?|stunden?";
const HOURS_EN: &str = "one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve";
const HOURS_DE: &str = "eins|ein|zwei|drei|vier|fünf|sechs|sieben|acht|neun|zehn|elf|zwölf";

/// "in one minute", "in 90 seconds", "in an hour and a half", "in two and a half hours", "in 2
/// hours and 10 minutes", "in half an hour", "in einer halben Stunde", "in anderthalb Stunden".
static SPAN: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        r"^in (?:(?P<half>half an hour|a half hour|half a minute|einer halben (?:stunde|minute))|(?P<quarter>a quarter of an hour|a quarter hour|einer viertelstunde|einer viertel stunde)|(?P<three>three quarters of an hour|einer dreiviertelstunde)|(?P<onehalf>anderthalb|eineinhalb) (?P<u0>stunden|minuten)|(?P<nh>{NUMBER}) and a half (?P<uh>minutes|hours)|(?P<ne>zwei|drei|vier|fünf)einhalb (?P<ue>stunden|minuten)|(?P<n>{NUMBER}) (?P<u>{UNIT})(?: (?:and|und) (?:(?P<ahalf>a half)|(?P<n2>{NUMBER}) (?P<u2>seconds?|secs?|minutes?|mins?|sekunden?|minuten?)))?)$"
    ))
});
/// A day that is named: "on Sunday", "next Monday evening", "on December 31st", "am Sonntag".
const NAMED_EN: &str = "(?:on |this |next )?(?:monday|tuesday|wednesday|thursday|friday|saturday|sunday)(?: morning| afternoon| evening| night)?|on (?:the )?[0-9]{1,2}(?:st|nd|rd|th)?(?: of)? (?:january|february|march|april|may|june|july|august|september|october|november|december)|on (?:january|february|march|april|may|june|july|august|september|october|november|december) [0-9]{1,2}(?:st|nd|rd|th)?(?: [0-9]{4})?|on the [0-9]{1,2}(?:st|nd|rd|th)";
const NAMED_DE: &str = "(?:am |diesen |nächsten |kommenden )?(?:montag|dienstag|mittwoch|donnerstag|freitag|samstag|sonnabend|sonntag)(?: ?(?:morgen|früh|mittag|nachmittag|abend))?|am [0-9]{1,2} (?:januar|februar|märz|april|mai|juni|juli|august|september|oktober|november|dezember)|am (?:january|february|march|april|may|june|july|august|september|october|november|december) [0-9]{1,2}(?:st|nd|rd|th)?(?: [0-9]{4})?";

/// "at 18:30", "at 7 pm", "at half past six", "at quarter to seven", "at six thirty", "at
/// noon", "tonight at 8", "at 8 tonight", "tomorrow at 7".
static AT_EN: LazyLock<Regex> = LazyLock::new(|| {
    const DAY: &str = "tonight|this evening|this afternoon|this morning|today|tomorrow morning|tomorrow evening|tomorrow afternoon|tomorrow night|tomorrow";
    re(&format!(
        r"^(?:(?P<day>{DAY}|(?P<on>{NAMED_EN})) )?at (?:(?P<named>noon|midday|midnight)|(?P<frac>half past|a quarter past|quarter past|a quarter to|quarter to|five past|ten past|twenty past|twenty five past|five to|ten to|twenty to|twenty five to) (?P<fh>\d{{1,2}}|{HOURS_EN})|(?P<h>\d{{1,2}})(?:[:.](?P<m>\d{{2}})| (?P<m2>\d{{2}}))?|(?P<hw>{HOURS_EN})(?: (?P<mw>thirty|fifteen|forty five|ten|twenty|fifty|oh five))?)(?: ?(?P<ampm>am|pm|oclock))?(?: (?P<day2>{DAY}|(?P<on2>{NAMED_EN})|in the morning|in the evening|in the afternoon))?$"
    ))
});
/// "um 18:30", "um 18 Uhr 30", "um halb sieben", "um viertel nach sechs", "heute Abend um 8",
/// "um 8 heute Abend", "morgen früh um 7".
static AT_DE: LazyLock<Regex> = LazyLock::new(|| {
    const DAY: &str = "heute abend|heute nacht|heute nachmittag|heute morgen|heute früh|heute mittag|heute|morgen früh|morgen abend|morgen nachmittag|morgen mittag|morgen";
    re(&format!(
        r"^(?:(?P<day>{DAY}|(?P<on>{NAMED_DE})) )?um (?:(?P<named>mitternacht)|(?P<frac>halb|viertel nach|viertel vor|fünf nach|zehn nach|zwanzig nach|fünf vor|zehn vor|zwanzig vor) (?P<fh>\d{{1,2}}|{HOURS_DE})|(?P<h>\d{{1,2}})(?:[:.](?P<m>\d{{2}}))?(?: uhr(?: (?P<m2>\d{{1,2}}))?)?|(?P<hw>{HOURS_DE})(?: uhr(?: (?P<mw>dreißig|fünfzehn|fünfundvierzig|zehn|zwanzig|fünf))?)?)(?: (?P<day2>{DAY}|(?P<on2>{NAMED_DE})|abends|nachmittags|morgens|früh|mittags))?$"
    ))
});

fn number(word: &str) -> Option<i64> {
    if let Ok(n) = word.parse::<i64>() {
        return Some(n);
    }
    Some(match word {
        "a" | "an" | "one" | "ein" | "eine" | "einer" | "einem" | "einen" | "eins" => 1,
        "two" | "zwei" => 2,
        "three" | "drei" => 3,
        "four" | "vier" => 4,
        "five" | "fünf" | "oh five" => 5,
        "six" | "sechs" => 6,
        "seven" | "sieben" => 7,
        "eight" | "acht" => 8,
        "nine" | "neun" => 9,
        "ten" | "zehn" => 10,
        "eleven" | "elf" => 11,
        "twelve" | "zwölf" => 12,
        "fifteen" | "fünfzehn" => 15,
        "twenty" | "zwanzig" => 20,
        "twenty five" | "fünfundzwanzig" => 25,
        "thirty" | "dreißig" => 30,
        "forty" | "vierzig" => 40,
        "forty five" | "fünfundvierzig" => 45,
        "fifty" | "fünfzig" => 50,
        "sixty" | "sechzig" => 60,
        "ninety" | "neunzig" => 90,
        _ => return None,
    })
}

fn unit_secs(unit: &str) -> i64 {
    if unit.starts_with("sec") || unit.starts_with("sek") {
        1
    } else if unit.starts_with('h') || unit.starts_with("stunde") {
        3600
    } else {
        60
    }
}

/// The time a clause's words say, when they are a clause and nothing else.
fn when_of(words: &str) -> Option<(When, Tongue)> {
    when_at(words, Local::now().naive_local())
}

/// `when_of`, said at `now`.
fn when_at(words: &str, now: chrono::NaiveDateTime) -> Option<(When, Tongue)> {
    let mut s = words.replace("a.m", "am").replace("p.m", "pm");
    // ("After ten minutes" is in ten minutes.)
    if let Some(span) = s.strip_prefix("after ").or_else(|| s.strip_prefix("nach ")) {
        s = format!("in {span}");
    }
    let s = s.as_str();
    if let Some(c) = SPAN.captures(s) {
        let of = |name: &str| c.name(name).map(|m| m.as_str());
        let german_word = |w: &str| matches!(w, "ein" | "eine" | "einer" | "einem" | "einen" | "zwei" | "drei" | "vier" | "fünf" | "sechs" | "sieben" | "acht" | "neun" | "zehn" | "elf" | "zwölf" | "fünfzehn" | "fünfundzwanzig" | "zwanzig" | "dreißig" | "fünfundvierzig" | "vierzig" | "fünfzig" | "sechzig" | "neunzig");
        let german_unit = |u: &str| matches!(u, "sekunde" | "sekunden" | "minuten" | "stunde" | "stunden");
        let english_unit = |u: &str| !german_unit(u) && u != "minute";
        let (secs, tongue) = if let Some(half) = of("half") {
            (if half.ends_with("minute") { 30 } else { 1800 }, if half.starts_with("einer") { Tongue::German } else { Tongue::English })
        } else if let Some(quarter) = of("quarter") {
            (900, if quarter.starts_with("einer") { Tongue::German } else { Tongue::English })
        } else if let Some(three) = of("three") {
            (2700, if three.starts_with("einer") { Tongue::German } else { Tongue::English })
        } else if of("onehalf").is_some() {
            (unit_secs(of("u0")?) * 3 / 2, Tongue::German)
        } else if let Some(n) = of("nh") {
            (number(n)? * unit_secs(of("uh")?) + unit_secs(of("uh")?) / 2, Tongue::English)
        } else if let Some(n) = of("ne") {
            (number(n)? * unit_secs(of("ue")?) + unit_secs(of("ue")?) / 2, Tongue::German)
        } else {
            let (n, unit) = (of("n")?, of("u")?);
            let mut secs = number(n)? * unit_secs(unit);
            if of("ahalf").is_some() {
                secs += unit_secs(unit) / 2;
            }
            if let (Some(n2), Some(u2)) = (of("n2"), of("u2")) {
                // ("In 10 minutes and 2 hours" is no way of saying a time.)
                if unit_secs(u2) >= unit_secs(unit) {
                    return None;
                }
                secs += number(n2)? * unit_secs(u2);
            }
            let tongue = if german_word(n) || german_unit(unit) || s.contains(" und ") {
                Tongue::German
            } else if english_unit(unit) || n.chars().any(char::is_alphabetic) {
                Tongue::English
            } else {
                Tongue::Either
            };
            (secs, tongue)
        };
        return (1..=FARTHEST).contains(&secs).then_some((When::In(secs), tongue));
    }
    let (c, german) = match AT_EN.captures(s) {
        Some(c) => (c, false),
        None => (AT_DE.captures(s)?, true),
    };
    let of = |name: &str| c.name(name).map(|m| m.as_str());
    // The day and its half, said before the time or after it ("heute morgen" is this morning,
    // "morgen" and "morgen früh" are tomorrow).
    let days = [of("day").unwrap_or(""), of("day2").unwrap_or("")];
    let says = |words: &[&str]| days.iter().any(|day| day.split(' ').any(|d| words.contains(&d)));
    let tomorrow = days.iter().any(|day| day.starts_with("tomorrow") || *day == "morgen" || day.starts_with("morgen "));
    let evening = says(&["tonight", "evening", "afternoon", "night", "abend", "nachmittag", "nacht", "abends", "nachmittags"]) || of("ampm") == Some("pm") || days.iter().any(|day| day.ends_with("abend") && !day.ends_with("sonnabend") || day.ends_with("nachmittag"));
    let morning = says(&["morning", "früh", "morgens"]) || days.contains(&"heute morgen") || of("ampm") == Some("am");
    let midday = says(&["mittag", "mittags"]);
    // The hour and the minute as they were said, on whichever clock.
    let mut written_24 = false;
    let (mut hour, minute): (i64, i64) = if let Some(named) = of("named") {
        written_24 = true;
        (if matches!(named, "noon" | "midday") { 12 } else { 0 }, 0)
    } else if let Some(frac) = of("frac") {
        let h = number(of("fh")?)?;
        match frac {
            "half past" => (h, 30),
            "halb" => (h - 1, 30),
            "a quarter past" | "quarter past" | "viertel nach" => (h, 15),
            "a quarter to" | "quarter to" | "viertel vor" => (h - 1, 45),
            other => {
                let (n, past) = other.rsplit_once(' ').map(|(n, word)| (number(n), matches!(word, "past" | "nach")))?;
                if past { (h, n?) } else { (h - 1, 60 - n?) }
            }
        }
    } else if let Some(h) = of("h") {
        // ("07:30" is the morning's, as it is written.)
        written_24 = h.len() == 2 && h.starts_with('0');
        (h.parse().ok()?, of("m").or(of("m2")).map_or(Some(0), |m| m.parse().ok())?)
    } else {
        (number(of("hw")?)?, of("mw").map_or(Some(0), number)?)
    };
    if !(0..=59).contains(&minute) || !(-1..=23).contains(&hour) {
        return None;
    }
    // ("Quarter to one" on the twelve-hour face is a quarter to after twelve.)
    if hour <= 0 && of("frac").is_some() {
        hour += 12;
    }
    let face = (1..=12).contains(&hour) && !written_24;
    // ("At 1 tonight", "at 2 am tonight", "um 2 heute Nacht": the small hours, not the afternoon.)
    let small_hours = of("ampm") == Some("am") || (of("ampm") != Some("pm") && says(&["tonight", "nacht"]) && matches!(hour, 1..=4 | 12));
    if face && small_hours {
        hour %= 12;
    } else if face && evening && hour < 12 {
        hour += 12;
    } else if face && morning && hour == 12 {
        hour = 0;
    } else if face && midday && hour <= 5 {
        hour += 12;
    }
    // Said without its half of the day: the next time the clock shows it. For tomorrow that
    // would be anybody's guess; it is taken as it is written, the morning's.
    let either = face && !evening && !morning && !midday && !tomorrow;
    let tongue = if german { Tongue::German } else { Tongue::English };
    let named = of("on").or(of("on2"));
    // (At one to five on another day nobody means the night.)
    if face && !evening && !morning && !midday && !small_hours && (tomorrow || named.is_some()) && hour <= 5 {
        hour += 12;
    }
    if let Some(named) = named {
        // ("Montagabend" is Monday, "Sonnabend" is a day.)
        let named = ["morgen", "früh", "nachmittag", "mittag", "abend"].iter().filter(|_| !named.ends_with("sonnabend")).find_map(|part| named.strip_suffix(part)).unwrap_or(named).trim();
        let (hour, minute) = (hour.clamp(0, 23) as u32, minute as u32);
        let day = crate::pim::parse_day(named, now.date())?;
        // (A Friday's time that is over, said on that Friday, is the next one's; a date's is over.)
        let weekday = named.split(' ').any(|word| word.len() >= 6 && crate::pim::weekday_named(word).is_some());
        let over = weekday && day == now.date() && NaiveTime::from_hms_opt(hour, minute, 0)? <= now.time();
        return Some((When::On { day: if over { day + Span::days(7) } else { day }, hour, minute }, tongue));
    }
    // ("Tomorrow night at one" is the night after tomorrow's evening.)
    if days.contains(&"tomorrow night") && matches!(hour, 12..=16) && face {
        let day = crate::pim::day_meant("day after tomorrow", now)?;
        return Some((When::On { day, hour: hour as u32 - 12, minute: minute as u32 }, tongue));
    }
    let when = When::At { hour: hour.clamp(0, 23) as u32, minute: minute as u32, either, tomorrow };
    Some((when, tongue))
}

impl When {
    /// When that is, from `now`.
    pub fn due(self, now: DateTime<Local>) -> Option<DateTime<Local>> {
        match self {
            When::In(secs) => Some(now + Span::seconds(secs.clamp(1, FARTHEST))),
            When::At { hour, minute, either, tomorrow } => {
                let hours = if either { vec![hour % 12, hour % 12 + 12] } else { vec![hour] };
                // (Said at one at night, "tomorrow" is the day that comes.)
                let comes = crate::pim::day_meant("tomorrow", now.naive_local()) == Some(now.date_naive()) && NaiveTime::from_hms_opt(hour, minute, 0).is_some_and(|at| at > now.time());
                let first = now.date_naive() + Span::days(i64::from(tomorrow && !comes));
                hours
                    .into_iter()
                    .filter_map(|h| {
                        let time = NaiveTime::from_hms_opt(h, minute, 0)?;
                        let on = |day: chrono::NaiveDate| Local.from_local_datetime(&day.and_time(time)).earliest();
                        on(first).filter(|due| *due > now).or_else(|| on(first + Span::days(1)))
                    })
                    .min()
            }
            When::On { day, hour, minute } => Local.from_local_datetime(&day.and_hms_opt(hour, minute, 0)?).earliest().filter(|due| *due > now),
        }
    }

    /// "in 30 minutes", "at 23:00": as he asks about it.
    pub fn told(self, now: DateTime<Local>) -> Option<String> {
        Some(match self {
            When::In(secs) => format!("in {}", span_words(secs)),
            When::At { .. } | When::On { .. } => format!("at {}", clock(self.due(now)?, now)),
        })
    }

    pub fn args(self, order: &str) -> Value {
        match self {
            When::In(secs) => json!({"action": "set", "order": order, "in_s": secs}),
            When::At { hour, minute, either, tomorrow } => json!({"action": "set", "order": order, "at": format!("{hour:02}:{minute:02}"), "either": either, "tomorrow": tomorrow}),
            When::On { day, hour, minute } => json!({"action": "set", "order": order, "at": format!("{hour:02}:{minute:02}"), "day": day.to_string()}),
        }
    }

    pub(crate) fn of_args(args: &Value) -> Option<When> {
        if let Some(secs) = args["in_s"].as_i64() {
            return (1..=FARTHEST).contains(&secs).then_some(When::In(secs));
        }
        let (hour, minute) = args["at"].as_str()?.split_once(':')?;
        let (hour, minute): (u32, u32) = (hour.parse().ok()?, minute.parse().ok()?);
        if let Some(day) = args["day"].as_str() {
            return Some(When::On { day: crate::pim::parse_day(day, Local::now().date_naive())?, hour, minute });
        }
        (hour < 24 && minute < 60).then_some(When::At { hour, minute, either: args["either"] == true, tomorrow: args["tomorrow"] == true })
    }
}

/// One word of a sentence: as it was said, and as it is compared.
struct Tok<'a> {
    raw: &'a str,
    plain: String,
}

fn toks(text: &str) -> Vec<Tok<'_>> {
    text.split_whitespace()
        .map(|raw| Tok { raw, plain: raw.to_lowercase().replace(['\'', '’'], "").trim_matches(|c: char| !c.is_alphanumeric()).replace('-', " ") })
        .filter(|t| !t.plain.is_empty())
        .collect()
}

/// Words a clause may begin with.
const BEGINS: &[&str] = &[
    "in", "at", "um", "after", "nach", "tonight", "today", "tomorrow", "this", "heute", "morgen", "übermorgen", "on", "next", "am", "nächsten", "kommenden", "diesen",
    "monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday", "montag", "dienstag", "mittwoch", "donnerstag", "freitag", "samstag", "sonntag",
];
/// What may stand before the order and is no part of it, and what may follow it.
const ADDRESS: &[&str] = &["jai", "jay", "hey", "ok", "okay", "please", "bitte", "and", "und", "then", "dann", "so", "also", "now"];
const COURTESY: &[&str] = &["please", "bitte", "sir", "jai", "jay", "thanks", "danke"];
/// What a German sentence may put between its verb and the clause ("zeig mir um 18:30 …").
const AFTER_THE_VERB: &[&str] = &["mir", "mal", "uns", "dir", "bitte", "doch"];
/// The part of a German verb that stands last ("mach das Board in zehn Minuten zu").
const LAST_PART: &[&str] = &["aus", "an", "auf", "zu", "ab", "ein", "weg", "leiser", "lauter", "hoch", "runter", "herunter", "neu", "weiter", "stumm", "her"];
/// The longest a clause is, in words ("tomorrow morning at a quarter past six").
const LONGEST: usize = 8;

/// Whether a sentence holds a word a time clause begins with: asked of every sentence the fast
/// path reads, so it costs next to nothing (no word is copied).
fn may_hold_a_clause(text: &str) -> bool {
    text.split_whitespace().any(|word| {
        let word = word.trim_matches(|c: char| !c.is_alphanumeric());
        BEGINS.iter().any(|begin| word.eq_ignore_ascii_case(begin))
    })
}

/// "Lock my screen after ten minutes" says how long the PC is left alone first: a setting of the
/// desktop (`pc_settings`), and nothing is put off.
pub fn is_idle_setting(text: &str) -> bool {
    static AFTER: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:after|nach)\s+(?:\S+\s+){1,4}?(?:seconds?|minutes?|hours?|sekunden?|minuten?|stunden?)\b"));
    static LEFT_ALONE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:lock|sleep|standby|suspend|hibernate|screens?|monitors?|displays?|sperr\w*|schlaf\w*|ruhezustand|bildschirme?|monitore?|automatic\w*|automatisch\w*)\b"));
    AFTER.is_match(text) && LEFT_ALONE.is_match(text)
}

/// The time clause of a sentence and what is left without it. None: it holds none, or more
/// than one, or the clause is all there is.
pub fn clause(text: &str) -> Option<Clause> {
    if !may_hold_a_clause(text) || is_idle_setting(text) {
        return None;
    }
    let dated = by_its_date(text);
    let all = toks(dated.as_deref().unwrap_or(text));
    if !(3..=28).contains(&all.len()) {
        return None;
    }
    let joined = |from: usize, to: usize| all[from..to].iter().map(|t| t.plain.as_str()).collect::<Vec<_>>().join(" ");
    let begins = |at: usize| BEGINS.contains(&all[at].plain.split(' ').next().unwrap_or(""));
    let first = all.iter().take_while(|t| ADDRESS.contains(&t.plain.as_str())).count();
    let last = all.len() - all.iter().rev().take_while(|t| COURTESY.contains(&t.plain.as_str())).count();
    if first + 3 > last {
        return None;
    }
    // (from, to, when, it leads, a last part of the verb behind it)
    let mut found: Vec<(usize, usize, When, bool)> = Vec::new();
    let mut take = |from: usize, to: usize, when: When, leads: bool| {
        if !found.iter().any(|(f, t, _, _)| *f == from && *t == to) {
            found.push((from, to, when, leads));
        }
    };
    // It stands first: "in ten minutes show the briefing" (the longest run of words that is one).
    let mut front = first;
    if begins(first) {
        if let Some((to, when)) = (first + 1..=(first + LONGEST).min(last - 1)).rev().find_map(|to| when_of(&joined(first, to)).map(|(when, _)| (to, when))) {
            front = to;
            take(first, to, when, true);
        }
    }
    // It stands last: "play Back in Black in ten minutes" (again the longest).
    if let Some((from, when)) = (last.saturating_sub(LONGEST).max(first + 1)..last).filter(|from| begins(*from)).find_map(|from| when_of(&joined(from, last)).map(|(when, _)| (from, when))) {
        take(from, last, when, false);
    }
    // German puts it after the verb ("spiel in einer Minute Musik", "zeig mir um 18:30 das
    // Briefing") or before the part of the verb that stands last ("mach es in zehn Minuten zu").
    // A personal update places "ich" before the verb ("ich bin in zehn Minuten wieder da").
    let verb = first + usize::from(all[first].plain == "ich");
    let after_verb = verb + 1 + usize::from(all.get(verb + 1).is_some_and(|t| AFTER_THE_VERB.contains(&t.plain.as_str())));
    // ("Heute um acht …": its "um acht" is no second time.)
    if (front..last).contains(&after_verb) && begins(after_verb) {
        if let Some((to, when)) = (after_verb + 1..=(after_verb + LONGEST).min(last - 1)).rev().find_map(|to| when_of(&joined(after_verb, to)).filter(|(_, tongue)| *tongue != Tongue::English).map(|(when, _)| (to, when))) {
            take(after_verb, to, when, false);
        }
    }
    if LAST_PART.contains(&all[last - 1].plain.as_str()) {
        let end = last - 1;
        if let Some((from, when)) = (end.saturating_sub(LONGEST).max(first + 1)..end).filter(|from| begins(*from)).find_map(|from| when_of(&joined(from, end)).filter(|(_, tongue)| *tongue != Tongue::English).map(|(when, _)| (from, when))) {
            take(from, end, when, false);
        }
    }
    // One clause, or none: two times in one sentence mean nothing certain.
    let [(from, to, when, leads)] = found.as_slice() else { return None };
    let (from, to, when, leads) = (*from, *to, *when, *leads);
    let rest = rest_of(&all, from, to, first, last);
    let again = from > 0 && matches!(all[from - 1].plain.as_str(), "every" | "each" | "jeden" | "jede" | "jedes" | "last" | "first" | "second" | "third" | "other" | "letzten" | "ersten" | "until" | "till" | "bis");
    if rest.is_empty() || clause_in(&rest) || again || other_day(&rest, leads) {
        return None;
    }
    Some(Clause { when, rest, words: crate::ear::words(&joined(from, to)), leads })
}

/// A day left standing beside the time, which the clause did not take: "every Monday at 8" is a
/// rule's (`kit_notes`), "on the last Friday of May at 8" is no day he can tell. Never today's.
fn other_day(rest: &str, leads: bool) -> bool {
    const DAYS: &str = r"(?:mon|tues|wednes|thurs|fri|satur|sun)days?|(?:mon|diens|donners|frei|sams|sonn)tags?|mittwochs?";
    // (A figure alone is no day: "open Discord on monitor 2 at eight".)
    const MONTHS: &str = "january|february|march|april|may|june|july|august|(?:septem|octo|okto|novem|decem|dezem)ber|januar|februar|märz|mai|juni|juli";
    static REPEATS: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"(?i)\b(?:every|each|jeden|jede|jedes)\s+(?:single\s+|other\s+|second\s+|zweiten\s+)?(?:day|morning|noon|afternoon|evening|night|week|weekday|weekend|month|tag|morgen|abend|nacht|woche|werktag|{DAYS})\b|\b(?:every|alle)\s+\w+\s+(?:days|weeks|months|tage|wochen|monate)\b|\b(?:täglich|werktags|weekdays|weekends|school\s?days)\b|\bon\s+(?:mon|tues|wednes|thurs|fri|satur|sun)days\b|\b(?:(?:mon|diens|donners|frei|sams|sonn)tags|mittwochs|morgens|mittags|abends|nachts)\b|^(?:daily|nightly)\b|\b(?:daily|nightly)$")));
    static LAST: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"(?i)\b(?:on|am|next|this|nächsten|kommenden)\s+(?:the\s+)?(?:\S+\s+){{0,3}}?(?:{DAYS}|[0-9]{{1,2}}(?:st|nd|rd|th|\.)|(?:{MONTHS})(?:\s+[0-9]{{1,2}})?)$")));
    static FIRST: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"(?i)^(?:(?:on|am)\s+)?(?:{DAYS})\b")));
    REPEATS.is_match(rest) || if leads { FIRST.is_match(rest) } else { LAST.is_match(rest) }
}

/// An order for a day, or for later, whose hour he did not say ("open Discord tomorrow morning",
/// "shut down the PC tonight", "play music every Monday", "spiel morgen Musik"): the question for
/// it, which his answer completes (`missing`). None: it is no such order, or it is understood as
/// it stands ("add a party on Friday", "show me the weather tomorrow").
pub(crate) fn hourless(text: &str) -> Option<Value> {
    const EN: &str = "tonight|this (?:morning|afternoon|evening)|tomorrow(?: morning| afternoon| evening| night)?|(?:every|each)(?: single)? (?:day|morning|afternoon|evening|night|weekday|weekend|school ?day|monday|tuesday|wednesday|thursday|friday|saturday|sunday)|daily|(?:on|at) (?:weekdays|weekends|school ?days|(?:mon|tues|wednes|thurs|fri|satur|sun)days)";
    const DE: &str = "heute (?:nachmittag|abend|nacht)|morgen(?: früh| vormittag| nachmittag| abend)?|jeden (?:tag|morgen|vormittag|nachmittag|abend|werktag|schultag|montag|dienstag|mittwoch|donnerstag|freitag|samstag|sonntag)|jede nacht|täglich|werktags|(?:mon|diens|donners|frei|sams|sonn)tags|mittwochs";
    // (How it is said, and how with its hour: a "{}" stands for that.)
    const SOME: &str = concat!(
        "later(?: on| today| tonight| this week)?|(?:some ?time )?next (?:week|month|year)|some ?time (?:later|soon|today|tonight|tomorrow|this week)|in a (?:bit|while|moment|little(?: while| bit)?)",
        "|später|(?:irgendwann )?nächste woche|(?:irgendwann )?nächsten monat|irgendwann (?:heute|morgen|später)|in (?:einer weile|einem moment|einem augenblick|kürze)"
    );
    static SHAPES: LazyLock<[(Regex, &[&str]); 7]> = LazyLock::new(|| {
        [
            (re(&format!("(?i)^(?P<order>.+?),? (?P<day>{SOME})$")), &["<order> {}", "<order> in {}", "<order> at {}", "<order> um {}"]),
            (re(&format!("(?i)^(?P<day>{SOME}),? (?P<order>.+)$")), &["<order> {}", "<order> in {}", "<order> at {}", "<order> um {}"]),
            (re(&format!("(?i)^(?P<order>.+?),? (?P<day>{NAMED_EN}|{EN})$")), &["<order> <day> {}", "<order> <day> at {}"]),
            (re(&format!("(?i)^(?P<day>{NAMED_EN}|{EN}),? (?P<order>.+)$")), &["<day> {} <order>", "<day> at {} <order>"]),
            (re(&format!("(?i)^(?P<order>.+?),? (?P<day>{NAMED_DE}|{DE})$")), &["<order> <day> {}", "<order> <day> um {}"]),
            (re(&format!("(?i)^(?P<verb>[a-zäöüß]+) (?P<day>{NAMED_DE}|{DE}) (?P<order>.+)$")), &["<verb> <day> {} <order>", "<verb> <day> um {} <order>"]),
            (re(&format!("(?i)^(?P<day>{NAMED_DE}|{DE}) (?P<order>.+)$")), &["<day> {} <order>", "<day> um {} <order>"]),
        ]
    });
    static WEEKDAY: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:\w+day|\w+tag|mittwoch|sonnabend)\b"));
    static AROUND: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:(?:hey |ok |okay )?jai[,\s]+|please |bitte )+|[\s,]+(?:please|bitte|jai|sir|thanks|thank you|danke)$|[\s.!]+$"));
    if asking() || PROBING.with(Cell::get) || crate::brain::rewording() || crate::intents::only_asks(text) || crate::modality::parse_command(text).is_some() || crate::reminders::straight(text).is_some() || crate::reminders::parse_every(text, Local::now()).is_some() {
        return None;
    }
    // ("Am 31. Dezember": the dot is no sentence's end.)
    let said = AROUND.replace_all(text.trim(), "").into_owned();
    let said = by_its_date(&said).unwrap_or(said).replace(". ", " ");
    // ("In the evening" is this evening, "abends" every one.)
    static PART: LazyLock<Regex> = LazyLock::new(|| {
        const PARTS: &str = "in the (?:morning|afternoon|evening|night)|at night|am (?:morgen|nachmittag|abend)|in der nacht|morgens|abends|nachts";
        re(&format!(r"(?i)^(?:{PARTS})\b|\b(?:{PARTS})$"))
    });
    let said = PART.replace(&said, |c: &regex::Captures| match c[0].to_lowercase().as_str() {
        "in the morning" if chrono::Timelike::hour(&Local::now()) < 5 => "this morning",
        "in the morning" => "tomorrow morning",
        "in the afternoon" => "this afternoon",
        "in the evening" => "this evening",
        "in the night" | "at night" => "tonight",
        "am morgen" => "morgen früh",
        "am nachmittag" => "heute nachmittag",
        "am abend" => "heute abend",
        "in der nacht" => "heute nacht",
        "morgens" => "jeden morgen",
        "abends" => "jeden abend",
        _ => "jede nacht",
    });
    // ("Mach die Musik später aus", "öffne nächste Woche Discord".)
    static INSIDE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?P<front>\S+ (?:.+? )??)(?P<some>später|nächste woche|nächsten monat|irgendwann (?:heute|morgen|später)|in (?:einer weile|einem moment|einem augenblick|kürze)) (?P<rest>.+)$"));
    let said = INSIDE.replace(&said, "$front$rest $some");
    SHAPES.iter().enumerate().find_map(|(shape, (pattern, ways))| {
        let c = pattern.captures(&said)?;
        let part = |name: &str| c.name(name).map_or("", |part| part.as_str()).trim();
        let (day, bare) = (part("day"), format!("{} {}", part("verb"), part("order")));
        let bare = bare.trim();
        // (A bare weekday may be a song's, "Blue Monday"; a verb alone is no order, "play tomorrow"; and
        // "every day at 7:30 open my calendar" has its hour.)
        // (Nor is "play the" one: "play The Daily".)
        if WEEKDAY.is_match(day) || !bare.contains(' ') || clause_in(bare) || bare.ends_with(" the") {
            return None;
        }
        let full = |way: &str| way.replace("<verb>", part("verb")).replace("<day>", day).replace("<order>", part("order"));
        // ("Turn the music off in 8 minutes" is the sleep timer's, at eight it is not.)
        let probes: &[(&str, &str)] = if shape < 2 { &[(ways[1], "8 minutes"), (ways[2], "8")] } else { &[(ways[1], "8")] };
        let mut power = false;
        PROBING.with(|probing| probing.set(true));
        let tool = probes.iter().find_map(|(way, time)| {
            let probe = full(way).replace("{}", time);
            power = crate::system_power::request(&probe).is_some_and(|(_, ahead)| ahead.is_some());
            if power || order(&probe).is_some_and(|args| args["action"] == "set") {
                return Some(TOOL);
            }
            crate::kit_notes::rule_command(&crate::intents::normalize_phrase(&probe)).filter(|args| args["action"] == "add").map(|_| "whenever_rule")
        });
        PROBING.with(|probing| probing.set(false));
        let tool = tool?;
        ASKING.with(|asking| asking.set(true));
        // (What nobody reads but as a song's name may be one that is called so. "Lock the PC every night"
        // locked it at once: no router reads the PC's power.)
        // ("In a while, turn the music off": the comma is no part of either. "Google what happens on
        // Wednesday" ends in its own words.)
        let whole = !power && crate::system_power::power_meant(bare).is_none() && (understood_whole(&said.replace(", ", " "), bare, &crate::ear::words(day)) || matches!(shape, 0 | 2 | 4) && ends_in_its_text(&said) || matches!(reading(bare), Reading::Call(tool, args) if tool == "control_music" && args["song_name"].is_string()));
        // ("Every Monday, open my calendar": no look at Monday's.)
        let whole = whole && !(tool == "whenever_rule" && matches!(reading(&said), Reading::Call(tool, _) if tool == "get_calendar_schedule"));
        // ("Moon phase tonight" asks about tonight: nothing is to be done at an hour.)
        let looks = matches!(reading(bare), Reading::Call(tool, args) if crate::tools::only_looks(&tool, &args)) && !crate::did_you_mean::looks_like_an_order(bare);
        // ("A study plan for my maths test on Friday": the day is the test's.)
        let looks = looks || matches!(reading(bare), Reading::Call(_, args) if args["action"] == "study_plan");
        // ("Tomorrow, tell me what I have": the day is what he asks about, not when he wants to be told.)
        let about_it = |args: &Value| ["day", "date_or_range"].iter().any(|key| args[*key].as_str().is_some_and(|day| day != "today"));
        let once = !["every", "each", "jede", "täglich", "werktags"].iter().any(|word| day.to_lowercase().starts_with(word));
        let looks = looks || once && matches!(shape, 3 | 6) && matches!(reading(&format!("{bare} {day}")), Reading::Call(tool, args) if crate::tools::only_looks(&tool, &args) && about_it(&args));
        ASKING.with(|asking| asking.set(false));
        let question = match shape {
            0 | 1 => "When, Sir?".to_string(),
            2 | 3 => format!("At what time {}{}, Sir?", day[..1].to_lowercase(), &day[1..]),
            _ => "At what time, Sir?".to_string(),
        };
        (!whole && !looks).then(|| json!({"action": "ask", "question": question, "orders": ways.iter().map(|way| full(way)).collect::<Vec<_>>(), "tool": tool}))
    })
}

/// The order as it was said: without the clause (words `from..to`), the address in front and
/// the courtesies behind it ("JAI, play music in one minute, please" is "play music").
fn rest_of(all: &[Tok<'_>], from: usize, to: usize, first: usize, last: usize) -> String {
    let kept: Vec<&str> = all.iter().enumerate().filter(|(at, _)| (*at < from || *at >= to) && *at >= first && *at < last).map(|(_, t)| t.raw).collect();
    kept.join(" ").trim_matches(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | ':' | '.' | '!' | '?' | '\u{2014}' | '-')).to_string()
}

/// How long a span said with "for" lasts ("for an hour", "für eine halbe Stunde"), in its tongue.
fn span_of(words: &str) -> Option<(i64, Tongue)> {
    let rest = words.strip_prefix("for ").or_else(|| words.strip_prefix("für "))?;
    // ("For the next hour", "für die nächsten zehn Minuten".)
    let rest = match ["the next ", "the coming ", "die nächsten ", "den nächsten ", "die nächste "].iter().find_map(|next| rest.strip_prefix(next)) {
        Some("hour") => "an hour",
        Some("half hour") => "half an hour",
        Some("hour and a half") => "an hour and a half",
        Some("stunde") => "einer stunde",
        Some(span) => span,
        None => rest,
    };
    // ("Für eine halbe Stunde" is what "in einer halben Stunde" says after "in".)
    let rest = format!(" {rest} ").replace(" eine halbe ", " einer halben ").replace(" eine viertelstunde ", " einer viertelstunde ").replace(" eine dreiviertelstunde ", " einer dreiviertelstunde ");
    match when_of(&format!("in {}", rest.trim()))? {
        (When::In(secs), tongue) => Some((secs, tongue)),
        _ => None,
    }
}

/// "Make the HUD red for an hour", "set Discord to 20 percent for half an hour", "zeig das
/// Radar für zehn Minuten": an order and how long it is to last. The span stands last or first;
/// in German ("für") also after the verb or before the part of the verb that stands last.
fn span_clause(text: &str) -> Option<Clause> {
    if !text.split_whitespace().map(|word| word.trim_matches(|c: char| !c.is_alphanumeric())).any(|word| word.eq_ignore_ascii_case("for") || word.eq_ignore_ascii_case("für")) {
        return None;
    }
    let all = toks(text);
    if !(3..=28).contains(&all.len()) {
        return None;
    }
    let joined = |from: usize, to: usize| all[from..to].iter().map(|t| t.plain.as_str()).collect::<Vec<_>>().join(" ");
    let first = all.iter().take_while(|t| ADDRESS.contains(&t.plain.as_str())).count();
    let last = all.len() - all.iter().rev().take_while(|t| COURTESY.contains(&t.plain.as_str())).count();
    if first + 3 > last {
        return None;
    }
    // (from, to, seconds): the longest span from each "for". One, or none: two spans in one
    // sentence mean nothing certain.
    let found: Vec<(usize, usize, i64)> = (first..last)
        .filter(|from| matches!(all[*from].plain.as_str(), "for" | "für"))
        .filter_map(|from| (from + 2..=(from + LONGEST).min(last)).rev().find_map(|to| span_of(&joined(from, to)).map(|(secs, _)| (from, to, secs))))
        .collect();
    let [(from, to, secs)] = found.as_slice() else { return None };
    if !(*to == last || *from == first || all[*from].plain == "für") {
        return None;
    }
    let rest = rest_of(&all, *from, *to, first, last);
    if rest.is_empty() || clause_in(&rest) {
        return None;
    }
    Some(Clause { when: When::In(*secs), rest, words: crate::ear::words(&joined(*from, *to)), leads: *from == first })
}

/// How long "two hours", "for two hours", "für zwei Stunden" is, in seconds.
pub fn span_secs(words: &str) -> Option<i64> {
    let words = words.trim().to_lowercase();
    let words = if words.starts_with("for ") || words.starts_with("für ") { words } else { format!("for {words}") };
    span_of(&words).map(|(secs, _)| secs)
}

/// When "until 6 pm", "till 18:30", "bis morgen um sechs" is, from `now`.
pub fn until(words: &str, now: DateTime<Local>) -> Option<DateTime<Local>> {
    // ("6 p.m." reaches it as "6 p m".)
    let words = words.trim().to_lowercase().replace(" p m", " pm").replace(" a m", " am").replace(" at night", " tonight").replace(" nachts", " heute nacht");
    let (at, rest) = match ["until ", "till ", "til "].iter().find_map(|word| words.strip_prefix(word)) {
        Some(rest) => ("at", rest),
        None => ("um", words.strip_prefix("bis ")?),
    };
    // ("Until next year": its first minute.)
    static YEAR: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:the )?(?:new|next) year(?:'?s(?: day)?)?|(?:the )?end of the year|the year (?:is over|ends)|(?:the )?turn of the year|(?:zum )?jahreswechsel|(?:zum |ins )?(?:neue[ns]?|nächste[ns]?) jahr|neujahr|(?:zum )?jahresende)$"));
    if YEAR.is_match(rest) {
        use chrono::Datelike as _;
        return Local.with_ymd_and_hms(now.year() + 1, 1, 1, 0, 0, 0).earliest();
    }
    // ("18:30" reaches the fast path's phrase as "18 30".)
    static SPACED: LazyLock<Regex> = LazyLock::new(|| re(r"\b(\d{1,2}) (\d{2})\b"));
    let when = |words: &str| when_at(&SPACED.replace(words, "$1:$2"), now.naive_local());
    when(&format!("{at} {rest}")).or_else(|| when(rest))?.0.due(now)
}

/// "Turn on night light at sunset", "bis es dunkel wird": the sentence with the clock time that is
/// at Sir's home, the next one. None: nothing of the sun is in it, or he doesn't know the home.
pub(crate) fn by_the_sun(text: &str) -> Option<String> {
    sun_told(text).flatten()
}

/// `by_the_sun`; Some(None): the sun is meant, and he doesn't know the home.
fn sun_told(text: &str) -> Option<Option<String>> {
    static SUN: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"(?i)\b(?P<en>at|until|till|before|by|when|once|as soon as) (?:the )?(?:(?P<set>sunset|sundown|dusk|nightfall)|(?P<rise>sunrise|dawn)|it(?:'?s| is| gets| turns)(?: getting)? (?:(?P<dark>dark)|light|bright)(?: outside)?|sun (?:is )?(?:(?P<down>sets|goes down|down)|rises|comes up|goes up|up))\b",
            r"|\b(?P<de>bei|bis zum|bis|vor dem|bevor|wenn|sobald) (?:(?P<unter>sonnenuntergang|einbruch der dunkelheit)|sonnenaufgang|es (?:draußen )?(?:(?P<dunkel>dunkel)|hell) (?:wird|ist)|die sonne (?:(?P<geht>untergeht)|aufgeht))\b"
        ))
    });
    // (Asked of nearly every sentence: most hold none of these words.)
    let lower = text.to_lowercase();
    if !["sun", "dark", "light", "bright", "dusk", "dawn", "night", "sonne", "dunkel", "hell"].iter().any(|word| lower.contains(word)) {
        return None;
    }
    let c = SUN.captures(text)?;
    // (A song may be called that: "play When the Sun Goes Down", "play Killed by Dawn", "put on From Dusk Till Dawn".)
    static PLAYS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:please |can you |could you |jai,? )*(?:(play|queue|spiele?)|put on|leg)\b(?: from (?:dusk|dawn))?(.*)$"));
    static ANYTHING: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:music|musik|songs?|something|etwas|playlist|radio|album|sounds?|noise|lieder)\b"));
    if let Some(what) = PLAYS.captures(&text[..c.get(0)?.start()]) {
        let by = c.name("en").or(c.name("de")).is_some_and(|word| ["by", "before", "vor dem", "bevor"].contains(&word.as_str().to_lowercase().as_str()));
        if what[2].trim().is_empty() || by && what.get(1).is_some() && !ANYTHING.is_match(&what[2]) {
            return None;
        }
    }
    let falls = ["set", "dark", "down", "unter", "dunkel", "geht"].iter().any(|name| c.name(name).is_some());
    let at = |day: chrono::NaiveDate| crate::location_engine::home_sun(day).or(cfg!(test).then_some((NaiveTime::from_hms_opt(7, 45, 0)?, NaiveTime::from_hms_opt(16, 30, 0)?))).map(|(up, down)| if falls { down } else { up });
    let now = Local::now().naive_local();
    let Some(time) = at(now.date()).filter(|time| *time > now.time()).or_else(|| at(now.date().succ_opt()?)) else { return Some(None) };
    let word = match c.name("en").or(c.name("de"))?.as_str().to_lowercase().as_str() {
        "until" | "till" => "until",
        "before" => "before",
        "bis" | "bis zum" => "bis",
        "vor dem" | "bevor" => "vor",
        "bei" | "wenn" | "sobald" => "um",
        _ => "at",
    };
    let whole = c.get(0)?;
    Some(Some(format!("{}{word} {}{}", &text[..whole.start()], time.format("%H:%M"), &text[whole.end()..])))
}

/// "Turn the music off five minutes before midnight", "zehn Minuten nach acht": the sentence with the clock time that is.
fn beside_an_hour(text: &str) -> Option<String> {
    static BESIDE: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(
            r"(?i)\b(?:(?:at|um) )?(?:(?P<half>half (?:an?|one|1)|(?:eine )?halbe)|(?:(?P<tens>twenty|thirty|forty|fifty)[ -])?(?P<n>\w+)) min(?:ute)?[sn]? (?P<way>before|to|after|past|vor|nach) (?:(?P<noon>noon|midday|mittag)|(?P<night>midnight|mitternacht)|(?P<h>\d{{1,2}}|{HOURS_EN}|{HOURS_DE})(?::(?P<m>\d{{2}}))?(?: ?(?:(?P<pm>pm|p\.m\.?)|(?P<am>am|a\.m\.?)|uhr|o'?clock))?)(?P<rest>(?:,? (?:please|bitte|today|tonight|heute))?(?:[.,!?].*)?)$"
        ))
    });
    // (Asked of every order: most hold no "minutes".)
    let c = text.to_lowercase().contains(" min").then(|| BESIDE.captures(text))??;
    let figure = |name: &str| c.name(name).and_then(|word| number(&word.as_str().to_lowercase()));
    // ("Play Two Minutes to Midnight" is a song.)
    if c["rest"].trim().is_empty() && ["play", "spiel", "spiele"].contains(&text[..c.get(0)?.start()].trim().to_lowercase().as_str()) {
        return None;
    }
    // (Half a minute is the minute itself: he goes by those.)
    let n = if c.name("half").is_some() { 1 } else { figure("tens").unwrap_or(0) + figure("n")? };
    let m = figure("m").unwrap_or(0);
    let told = c.name("pm").is_some() || c.name("am").is_some();
    let (hour, sure) = match figure("h") {
        Some(h) if told => (h % 12 + if c.name("pm").is_some() { 12 } else { 0 }, true),
        Some(h) => (h, h > 12),
        None => (if c.name("noon").is_some() { 12 } else { 0 }, true),
    };
    if n > 59 || m > 59 || hour > 24 {
        return None;
    }
    let back = ["before", "to", "vor"].contains(&c["way"].to_lowercase().as_str());
    let at = (hour * 60 + m + if back { -n } else { n }).rem_euclid(1440);
    // ("Ten minutes before one" has two answers, as "at one" has: 12:50 and not 00:50.)
    let at = if !sure && at < 60 { at + 720 } else { at };
    let word = if ["vor", "nach"].contains(&c["way"].to_lowercase().as_str()) { "um" } else { "at" };
    let half = if told && at < 720 { " am" } else { "" };
    Some(format!("{}{word} {}{:02}{half}{}", &text[..c.get(0)?.start()], if sure { format!("{:02}:", at / 60) } else { format!("{}:", at / 60) }, at % 60, &c["rest"]))
}

/// Whether what is left of a sentence holds a time clause of its own.
fn clause_in(rest: &str) -> bool {
    let all = toks(rest);
    let joined = |from: usize, to: usize| all[from..to].iter().map(|t| t.plain.as_str()).collect::<Vec<_>>().join(" ");
    (0..all.len()).filter(|from| BEGINS.contains(&all[*from].plain.as_str())).any(|from| (from + 2..=(from + LONGEST).min(all.len())).any(|to| when_of(&joined(from, to)).is_some()))
}

// ---------------------------------------------------------------------- once it happens ----

/// Words that begin what an order waits for ("when the download is done", "nach diesem Lied"),
/// and the longest it is, in words.
const ONCE_BEGINS: &[&str] = &["when", "once", "after", "as", "if", "wenn", "sobald", "nachdem", "nach", "falls"];
const LONGEST_ONCE: usize = 14;

/// "When the download is done, shut down the PC", "stop the music after this song": what the
/// order waits for (`watch_and_tell::happening`) and the order without those words. None: there
/// are no such words, or more than one thing to wait for, or nothing else is said.
pub fn once(text: &str) -> Option<(Value, String)> {
    let mut ways = onces(text);
    // ("When I'm done playing Minecraft shut down the PC": whose the word in the middle is, the
    // order tells. It begins with what is to be done, or he knows it as it stands.)
    let order = |begins: bool| ways.iter().position(|(what, rest)| (!begins || BIDS.is_match(rest)) && is_known(what, rest));
    let order = if ways.len() > 1 { order(true).or_else(|| order(false)).unwrap_or(0) } else { 0 };
    (order < ways.len()).then(|| ways.swap_remove(order))
}

static BIDS: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i)^(?:open|close|start|stop|launch|play|pause|resume|skip|shut|turn|switch|put|lock|restart|reboot|power|mute|unmute|set|make|show|hide|move|bring|minimi[sz]e|maximi[sz]e|send|save|cancel|öffne|schließe?|starte?|stoppe?|spiele?|pausiere?|fahre?|schalte?|mache?|sperre?|setze?|zeige?|leg|bring|beende?)\b")
});

/// Each way to part a sentence into what it waits for and the order: as many words as they can
/// be for a condition that ends it, as few for one that begins it.
fn onces(text: &str) -> Vec<(Value, String)> {
    // ("Let the song finish and then pause".)
    static LET_IT: LazyLock<Regex> = LazyLock::new(|| {
        re(r"(?i)^((?:.*?\b)?)(?:let|lass) (?:the|this|that|das|den|dieses|diesen) (song|track|video|film|movie|episode|lied) (?:finish|end|play out|run out|zu ende (?:laufen|spielen))(?: first)?,?(?: and| und)? (?:then|dann) (.+)$")
    });
    if let Some(c) = LET_IT.captures(text) {
        return onces(&format!("{}when the {} is over {}", &c[1], &c[2], &c[3]));
    }
    if !text.split_whitespace().any(|word| ONCE_BEGINS.contains(&word.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase().as_str())) {
        return Vec::new();
    }
    let all = toks(text);
    let first = all.iter().take_while(|t| ADDRESS.contains(&t.plain.as_str())).count();
    let last = all.len() - all.iter().rev().take_while(|t| COURTESY.contains(&t.plain.as_str())).count();
    if first + 3 > last || all.len() > 40 {
        return Vec::new();
    }
    let joined = |from: usize, to: usize| all[from..to].iter().map(|t| t.plain.as_str()).collect::<Vec<_>>().join(" ");
    let mut found: Vec<(usize, Vec<(usize, Value)>)> = (first..last)
        .filter(|from| ONCE_BEGINS.contains(&all[*from].plain.as_str()))
        .map(|from| (from, (from + 2..=(from + LONGEST_ONCE).min(last)).filter_map(|to| Some((to, crate::watch_and_tell::happening(&joined(from, to))?))).collect()))
        .filter(|(_, ends): &(usize, Vec<_>)| !ends.is_empty())
        .collect();
    let [(from, ends)] = found.as_mut_slice() else { return Vec::new() };
    if *from > first {
        ends.reverse();
    }
    // ("When the download is done, then shut down the PC.")
    let then = |to: usize| if *from == first { all[to..last].iter().take_while(|t| ADDRESS.contains(&t.plain.as_str())).count() } else { 0 };
    ends.drain(..).map(|(to, what)| (what, rest_of(&all, *from, to + then(to), first, last))).filter(|(_, rest)| !rest.is_empty()).collect()
}

/// "Start it", "öffne ihn": "it" is what he waits for (the game, the site, the file).
static IT: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(open|start|launch|run|play|öffne|starte|spiele?) (?:it|them|es|ihn|sie)$"));

/// Whether he can carry out every order of these words, at a moment of their own.
pub(crate) fn carries_out(orders: &str) -> bool {
    is_known(&Value::Null, orders)
}

/// Whether he can carry out every order of `rest`, once `what` has happened.
fn is_known(what: &Value, rest: &str) -> bool {
    let it = matches!(what["watch"].as_str(), Some("download" | "online"));
    let known = |order: &str| {
        (it && IT.is_match(order))
            || crate::system_power::power_request(order).is_some()
            || crate::kit_notes::reminded(order).is_some()
            || crate::listening_lock::parse(order).is_some()
            || matches!(reading(order), Reading::Call(ref tool, _) if !matches!(tool.as_str(), TOOL | crate::situations::TOOL | "reminders"))
    };
    let clauses = crate::compound_planner::clauses(rest);
    if clauses.len() < 2 {
        return known(rest);
    }
    // ("Open Discord and Steam": the verb is said of both. A reminder has a time of its own.)
    let both = || crate::compound_planner::plan(rest, &Default::default()).is_some_and(|plan| plan.calls.iter().all(|call| ![TOOL, crate::situations::TOOL, "reminders"].contains(&call.tool)));
    clauses.iter().all(|(clause, _)| known(clause)) || both()
}

/// An order that waits for something. All of the sentence waits for it, wherever it is said:
/// "pause the music and shut down the PC when the download is done".
fn decide_once(text: &str, what: &Value, rest: &str) -> Option<Value> {
    if crate::intents::only_asks(rest) || crate::kit_notes::is_tell_me(rest) {
        return None;
    }
    // (What a rule of its own reads with the same words: "play X after this song" is queued,
    // "stop YouTube after this video" ends its running on, "remind me after the game …" is kept
    // until then.)
    if matches!(reading(text), Reading::Call(ref tool, ref args) if matches!(tool.as_str(), "games" | "reminders" | "sleep_timer") || matches!(args["action"].as_str(), Some("play_next" | "queue_add" | "autoplay"))) {
        return None;
    }
    // ("… shut down the PC in ten minutes": the time counts from then.)
    let (rest, wait) = match clause(rest) {
        Some(Clause { when: When::In(secs), rest, .. }) if crate::system_power::power_request(&rest).is_some() => (rest, secs),
        _ => (rest.to_string(), 0),
    };
    // ("Send Max a message that I'm free when the film is over": those words are the message's.)
    let behind = crate::ear::words(text).join(" ").starts_with(&crate::ear::words(&rest).join(" "));
    if behind && ends_in_its_text(&rest) {
        return None;
    }
    // ("Open Discord, then stop YouTube after this video": said of the last alone, which comes here by itself.)
    // (Beside an "and" too, where a rule of its own reads it: "open the mixer and stop YouTube after this video".)
    let own = || {
        let clauses = crate::compound_planner::clauses(text);
        clauses.len() >= 2 && clauses.last().is_some_and(|(last, _)| matches!(reading(last), Reading::Call(ref tool, ref args) if tool == "sleep_timer" || tool == crate::youtube::TOOL && args["action"] == "autoplay"))
    };
    if behind && (crate::compound_planner::clauses(&rest).last().is_some_and(|(_, then)| *then) || own()) {
        return None;
    }
    is_known(what, &rest).then(|| if wait > 0 { json!({"action": "set", "order": rest, "once": what, "in_s": wait}) } else { json!({"action": "set", "order": rest, "once": what}) })
}

// ----------------------------------------------------------------- is it a delayed order ----

thread_local! {
    /// Set while this thread asks the fast path what a sentence is without this module.
    static ASKING: Cell<bool> = const { Cell::new(false) };
    /// Set while it tries an order with an hour put into it (`hourless`).
    static PROBING: Cell<bool> = const { Cell::new(false) };
}

/// The sentences of the last moments and what each was taken for: one turn asks several times
/// (who it is for, whether it is an order, the fast path itself).
static DECIDED: Mutex<Vec<(String, Option<Value>, Instant)>> = Mutex::new(Vec::new());

/// What the fast path makes of a sentence without this module.
#[derive(Debug, PartialEq)]
enum Reading {
    /// Nothing: it is the language model's.
    Nothing,
    /// It is understood, and not by a tool with arguments: an answer, a cancel, his ear, the
    /// privacy lock, a request about the selection.
    Whole,
    /// An order or a read: the tool and its arguments.
    Call(String, Value),
}

fn reading(text: &str) -> Reading {
    let of = |found: &Fast| match found {
        // (An order that lacks something is none to put off: "remind me to call Max" – at five.)
        Fast::Intent(Intent::Tool { name, .. }) if *name == crate::missing::TOOL => Reading::Nothing,
        Fast::Intent(Intent::Tool { name, args }) => Reading::Call(name.to_string(), args.clone()),
        Fast::Intent(Intent::Silent(action)) => Reading::Call(action.tool.to_string(), action.args.clone()),
        Fast::Intent(Intent::Stop) => Reading::Call("(stop)".to_string(), json!({})),
        Fast::Route(route) => Reading::Call(route.tool.to_string(), route.args.clone()),
        Fast::Intent(Intent::Answer(_) | Intent::Time | Intent::Date) | Fast::Selection(_) | Fast::Other => Reading::Whole,
    };
    // (As the brain asks: said another way first, then as it stands.)
    match crate::brain::another_way(text) {
        Some((_, found)) => of(&found),
        None => crate::brain::fast_as_said(text).as_ref().map(of).or_else(|| plays_one(text)).or_else(|| wishes(text)).unwrap_or(Reading::Nothing),
    }
}

/// "Wish everyone a happy new year": his own words for the room, and no tool.
fn wishes(text: &str) -> Option<Reading> {
    static WISH: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:(?:please|can you|could you|bitte|kannst du) )*(?:wish|wünsche?) "));
    (WISH.is_match(text) && crate::light_talk::said_aloud(text).is_some()).then(|| Reading::Call("light_talk".to_string(), json!({})))
}

/// "Play Thunderstruck": one word may be a song, a game or a film, and nothing here tells which. With a time
/// it waits like any order, and what it is he finds out then. (It looked for a song "thunderstruck at eight".)
fn plays_one(text: &str) -> Option<Reading> {
    // ("Spiel Bohemian Rhapsody um acht": a song of several words.)
    if let Some(Intent::Tool { name, args }) = crate::intents::lone_song(text) {
        return Some(Reading::Call(name.to_string(), args));
    }
    static ONE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:please |bitte )?(?:play|spiele?|put on)(?: the song| das lied)? ([\w'’-]{3,})[.!]?$"));
    let name = ONE.captures(text.trim())?[1].to_lowercase();
    (!["that", "this", "them", "das", "ihn", "one", "some", "something", "anything", "nothing"].contains(&name.as_str()) && !only_a_time(&name) && number(&name).is_none()).then(|| Reading::Call("control_music".to_string(), json!({ "action": "play", "song_name": name })))
}

/// Whether an order goes on with words of Sir's to its end ("google why …", "take a note that …", "text Max
/// …"): what is said behind them is theirs.
pub(crate) fn ends_in_its_text(order: &str) -> bool {
    ends_in_text(order, &reading(order))
}

fn ends_in_text(order: &str, so: &Reading) -> bool {
    let Reading::Call(tool, args) = so else { return false };
    let last = |said: &str| crate::ear::words(said).pop();
    let end = last(order);
    // (A setting's "on" is no text of his.)
    let texts: &[&str] = if tool == "remember_fact" { &["value"] } else { &["text", "message", "message_text", "target_or_query", "query", "markdown"] };
    end.is_some() && texts.iter().any(|key| args[*key].as_str().is_some_and(|said| last(said) == end))
}

/// "When you're done", "if it's possible", "sobald du kannst": said for courtesy, and meant for now.
static POLITE: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"^(?:(?:when(?:ever)?|once|as soon as|if|after|wenn|sobald|falls) )(?:",
        r"you(?:re| are)? (?:all )?(?:done|ready|finished|free|able(?: to)?|set|not (?:too )?busy)(?: (?:with (?:that|this|it|everything)|again|there|sir))?",
        r"|you (?:can|could|want(?: to)?|like|dont mind|do not mind|get (?:to it|around to it|(?:a|the) (?:chance|moment|minute|second|sec)|time)|(?:have|find|got) (?:(?:a|the|some|one) )?(?:(?:spare|free|quiet) )?(?:time|moment|minute|second|sec|chance)(?: (?:for (?:that|it|me)|to spare|left))?)",
        r"|(?:its |it is |thats |that is )?(?:possible|convenient|okay|ok|alright|all right|fine|no (?:trouble|bother|problem))(?: (?:with|for|by) you)?|(?:it|that) (?:suits|works for) you",
        r"|du (?:(?:damit|hiermit|schon|dann|die|eine|einen|etwas|bisschen) )*(?:fertig bist|bereit bist|so ?weit bist|frei bist|(?:zeit|moment|minute|sekunde|augenblick) (?:hast|findest)|kannst|magst|willst|möchtest|dazu kommst|nichts dagegen hast)",
        r"|you(?:d| would)(?: (?:be so (?:kind|good|nice)|like|not mind))?|you wouldnt mind|youve got (?:(?:a|the|some|one) )?(?:(?:spare|free|quiet) )?(?:time|moment|minute|second|sec|chance)",
        r"|(?:its not|it isnt|it is not|thats not) too much (?:trouble|bother|work|to ask)|i may|du so (?:lieb|nett|gut|freundlich) (?:bist|wärst)|(?:es |das )?(?:dir )?keine (?:umstände|mühe) macht",
        r"|(?:es |das )?(?:dir )?(?:geht|passt|möglich(?: ist)?|nichts ausmacht|okay ist|ok ist))$"
    ))
});

/// A day by its date: "January 4th", "4. Januar".
pub(crate) fn the_date(day: chrono::NaiveDate, german: bool) -> String {
    use chrono::Datelike as _;
    const MONTHS: [&str; 12] = ["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"];
    if german {
        format!("{}. {}", day.day(), MONTHS[day.month0() as usize])
    } else {
        format!("{} {}", day.format("%B"), crate::briefing::ordinal(day.day()))
    }
}

/// "The first Monday of the month", "last Friday in March", "ersten Montag im nächsten Monat": the next
/// such day after `today`.
fn day_of_a_month(nth: &str, day: &str, next: bool, month: Option<&str>, today: chrono::NaiveDate) -> Option<chrono::NaiveDate> {
    use chrono::Datelike as _;
    let day = crate::pim::weekday_named(&day.to_lowercase())?;
    let nth = match nth.to_lowercase().as_str() {
        "first" | "ersten" => 1,
        "second" | "zweiten" => 2,
        "third" | "dritten" => 3,
        "fourth" | "vierten" => 4,
        _ => 5,
    };
    let of = |year: i32, month: u32| {
        let at = |nth| chrono::NaiveDate::from_weekday_of_month_opt(year, month, day, nth);
        at(nth).or_else(|| at(4))
    };
    match month {
        Some(name) => {
            let month = crate::pim::month_named(&name.to_lowercase())?;
            of(today.year(), month).filter(|day| *day > today).or_else(|| of(today.year() + 1, month))
        }
        None => {
            let after = if today.month() == 12 { (today.year() + 1, 1) } else { (today.year(), today.month() + 1) };
            of(today.year(), today.month()).filter(|day| *day > today && !next).or_else(|| of(after.0, after.1))
        }
    }
}

/// "In about ten minutes", "an hour from now", "around eight", "in a few minutes", "on the first of
/// January": the same times in the words every router knows. None: he said none of these, or no router
/// reads it any better so. What a message, a note or a search says stays as it was said.
pub(crate) fn said_plainly(text: &str) -> Option<String> {
    const ABOUT: &str = r"(?:about|around|roughly|approximately|exactly|precisely|ungefähr|etwa|circa|ca\.?|genau|punkt|rund|so)";
    const UNITS: &str = r"(?:seconds?|minutes?|hours?|days?|weeks?|sekunden?|minuten?|(?:drei)?(?:viertel)?stunden?|tagen?|wochen?)";
    const HOUR: &str = concat!(
        r"(?:(?:(?:half|a quarter|quarter|five|ten|twenty) (?:past|to) |(?:viertel|fünf|zehn|zwanzig) (?:vor|nach) |halb )?",
        r"(?:\d{1,2}(?:[:.]\d{2})?|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|eins|zwei|drei|vier|fünf|sechs|sieben|acht|neun|zehn|elf|zwölf)|noon|midnight|mitternacht)"
    );
    const TAIL: &str = r"(?:(?: o['’]?clock| uhr)?(?: (?:am|pm|[ap]\.m\.?|tonight|today|tomorrow|abends|morgens|nachts|heute abend|in the (?:morning|afternoon|evening)))?)";
    const MONTH: &str = "january|february|march|april|may|june|july|august|september|october|november|december|januar|februar|märz|mai|juni|juli|oktober|dezember";
    const NTH: &str = r"(?:(?:twenty|thirty)[ -])?(?:first|second|third|[a-z]+th)|[a-zäöüß]+te[nr]?";
    static TEXTS: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"(?i)^(?:(?:hey|ok|okay|jai|jay|please|bitte|can you|could you|kannst du)[\s,]+)*(?:(?:write|text|message|send|tell|say|google|search|look up|translate|dictate|type|schreibe?|schicke?|sage?|sende?|antworte|merke?|suche?|übersetze?|diktiere?|tippe?|erzähle?)\b",
            r"|(?:\S+ ){0,3}?(?:note|notiz|notiere?|memo)\b)"
        ))
    });
    static MUSIC: LazyLock<Regex> = LazyLock::new(|| {
        re(r"(?i)^(?:(?:hey|ok|okay|jai|jay|please|bitte|can you|could you|would you|will you|kannst du|könntest du)[\s,]+)*(?:play|spiele?|put on|queue|watch|listen)\b|\b(?:queue|playlist|warteschlange)\b|\bspielen\W*$")
    });
    static SAME: LazyLock<[(Regex, &str); 5]> = LazyLock::new(|| {
        [
            (re(&format!(r"(?i)\b(?P<lead>in|after|for|nach|für) (?:just |maybe |vielleicht )?{ABOUT} (?P<rest>(?:half|{NUMBER})(?: \S+){{0,3}}? {UNITS})\b")), "$lead $rest"),
            (re(&format!(r"(?i)\b(?P<lead>at|um) (?:just )?{ABOUT} (?P<rest>{HOUR})\b")), "$lead $rest"),
            (re(&format!(r"(?i)\b{ABOUT} (?P<lead>at|um) (?P<rest>{HOUR})\b")), "$lead $rest"),
            (re(&format!(r"(?i)\b(?:in )?(?P<rest>(?:half an|a quarter of an|{NUMBER})(?: and a half)? {UNITS}(?: and a half)?) from (?:now|today)\b")), "in $rest"),
            (re(&format!(r"(?i)\b(?P<rest>{UNITS}|{HOUR}) (?:or so|oder so|sharp|on the dot|exactly|precisely)\b")), "$rest"),
        ]
    });
    // ("Around eight", "gegen acht": where a time stands, not "from around 1980" and not "'Round Midnight".)
    static NEAR: LazyLock<[Regex; 3]> = LazyLock::new(|| {
        const LAST: &str = "aus|an|auf|zu|ab|ein|weg|leiser|lauter|hoch|runter|herunter";
        [
            re(&format!(r"(?i)^(?P<before>(?:(?:hey|ok|okay|jai|jay|please|bitte)[\s,]+)*)(?P<near>around|about|gegen) (?P<rest>{HOUR}{TAIL},? \S+ .+)$")),
            re(&format!(r"(?i)^(?P<before>(?:(?:hey|ok|okay|jai|jay|please|bitte)[\s,]+)*(?:(?:remind|wake) (?:me|us)(?: up)?|(?:erinnere?|wecke?) (?:mich|uns)|öffne|mache?|schalte?|starte|stelle?|sperre?|fahre?) )(?P<near>around|gegen) (?P<rest>{HOUR}\b.*)$")),
            re(&format!(r"(?i)^(?P<before>.*?(?P<word>\S+) )(?P<near>around|gegen) (?P<rest>{HOUR}{TAIL}(?: (?:{LAST}))?[.!?]*)$")),
        ]
    });
    static FEW: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?P<lead>in|for|after|für|nach) (?:just )?(?P<few>a couple(?: of)?|a few|some|several|ein paar|einigen?|wenigen) (?P<unit>(?:seconds|minutes|sekunden|minuten)|(?:hours|days|weeks|stunden|tagen?|wochen))\b"));
    static DATED: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"(?i)\b(?:(?:the )?(?P<day>{NTH})(?P<of> of)? (?P<month>{MONTH})|(?P<month2>{MONTH}) (?:the )?(?P<day2>{NTH}))\b")));
    static NTH_DAY: LazyLock<Regex> = LazyLock::new(|| {
        const DAY: &str = "monday|tuesday|wednesday|thursday|friday|saturday|sunday|montag|dienstag|mittwoch|donnerstag|freitag|samstag|sonnabend|sonntag";
        re(&format!(
            r"(?i)\b(?P<every>(?:every|each|jede[nmrs]?) )?(?:the )?(?P<nth>first|second|third|fourth|last|ersten|zweiten|dritten|vierten|letzten) (?P<day>{DAY}) (?:(?:of|in|im|des|in diesem) )?(?:(?:the|this|diesen|dieses) )?(?P<next>(?:next|nächsten) )?(?:months?|monats?|(?P<month>{MONTH}))\b"
        ))
    });
    static NTH_ONE: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"(?i)^(?P<verb>(?:(?:hey|ok|okay|jai|jay|please|bitte)[\s,]+)*(?:remind|wake|erinnere?|wecke?) \S+(?: up)?) (?P<on>on the|am) (?P<day>{NTH})(?P<rest> (?:to|that|at|um|an|dass)\b.*)$")));
    if asking() || TEXTS.is_match(text) || crate::intents::is_memory_command(text) {
        return None;
    }
    let music = MUSIC.is_match(text);
    let german = |word: &str| ["gegen", "am"].contains(&word.to_lowercase().as_str());
    let nth = |day: &str| crate::calc::ordinal_digits(day).strip_suffix("th").and_then(|day| day.parse::<u32>().ok()).filter(|day| (1..=31).contains(day));
    // (What he wants to be reminded of may tell a time of its own: "that dinner is around eight".)
    let own = [" that ", " dass "].iter().filter_map(|word| text.find(word)).min().filter(|_| crate::reminders::straight(text).is_some() || crate::brain::fast_as_said(text).is_none());
    let (head, own) = text.split_at(own.unwrap_or(text.len()));
    let mut said = head.to_string();
    for (pattern, plain) in SAME.iter() {
        said = pattern.replace(&said, *plain).into_owned();
    }
    // ("Um einundzwanzig Uhr dreißig"; the hours up to twelve are known as words.)
    static HOURS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?P<lead>um|bis|ab|von) (?P<h>[a-zäöüß]+) uhr(?P<tail>(?: (?P<null>null))?(?: (?P<m>[a-zäöüß]+))?)\b"));
    said = HOURS
        .replace_all(&said, |c: &regex::Captures| {
            let number = |name: &str| c.name(name).and_then(|word| crate::listening_lock::number_word(&word.as_str().to_lowercase()));
            // ("Um acht Uhr zwei Lieder": no minutes; "acht Uhr null zwei" has them.)
            let minute = number("m").filter(|m| (10..60).contains(m) || *m == 5 || c.name("null").is_some() && (1..10).contains(m));
            match number("h").filter(|h| *h <= 24 && (*h > 12 || minute.is_some_and(|m| ![5, 10, 15, 20, 30, 45].contains(&m)))) {
                Some(hour) => format!("{} {} Uhr{}", &c["lead"], hour % 24, minute.map_or(c["tail"].to_string(), |m| format!(" {m:02}"))),
                None => c[0].to_string(),
            }
        })
        .into_owned();
    // ("Remind me every other Friday", "erinner mich jeden zweiten Freitag".)
    static OTHER: LazyLock<[(Regex, &str); 2]> = LazyLock::new(|| {
        [
            (re(r"(?i)\bevery (?:other|second) (?P<day>(?:mon|tues|wednes|thurs|fri|satur|sun)day)s?\b"), "every two weeks on $day"),
            (re(r"(?i)\b(?:jeden zweiten|alle zwei wochen) (?:am )?(?P<day>(?:mon|diens|donners|frei|sams|sonn)tag|mittwoch|sonnabend)s?\b"), "alle zwei Wochen am $day"),
        ]
    });
    // ("Every second Friday of the month", "every second Sunday in May" are another thing.)
    static OF_ONE: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(r"(?i)\b(?:\w+day\s+(?:in|of)|(?:\w+tag|mittwoch|sonnabend)\s+(?:im|des))\s+(?:(?:the\s+|every\s+)?(?:year|quarter|term|semester)|jahr(?:es)?|quartals?|halbjahr(?:es)?|{})\b", crate::weather_history::MONTHS))
    });
    let has = |words: [&str; 2]| words.iter().any(|word| said.to_lowercase().contains(word));
    if has(["remind", "erinner"]) && !has(["month", "monat"]) && !OF_ONE.is_match(&said) {
        for (pattern, plain) in OTHER.iter() {
            said = pattern.replace(&said, *plain).into_owned();
        }
    }
    said = FEW
        .replace(&said, |c: &regex::Captures| {
            let (few, unit) = (c["few"].to_lowercase(), c["unit"].to_lowercase());
            let brief = unit.starts_with("sec") || unit.starts_with("sek") || unit.starts_with("min");
            let many = match (few.starts_with("a couple"), brief, crate::brain::looks_german(&said) || few.starts_with("ein") || few == "wenigen") {
                (true, ..) => "two",
                (_, true, true) => "fünf",
                (_, true, _) => "five",
                (.., true) => "drei",
                _ => "three",
            };
            format!("{} {many} {}", &c["lead"], &c["unit"])
        })
        .into_owned();
    said = in_minutes(&said).unwrap_or(said);
    if let Some(c) = NEAR.iter().find_map(|pattern| pattern.captures(&said)) {
        let word = c.name("word").map_or(String::new(), |word| word.as_str().to_lowercase());
        // ("Put on Around Midnight" names a song, "play some jazz around eight" a time.)
        let named = music && (c["near"].starts_with(char::is_uppercase) || ["on", "song", "track", "queue", "lied", "titel"].contains(&word.as_str()));
        if !named && !["to", "by", "from", "for", "of", "is", "was", "are", "at", "than", "play", "spiel", "spiele"].contains(&word.as_str()) {
            let near = if german(&c["near"]) { "um" } else { "at" };
            said = format!("{}{near} {}", &c["before"], &c["rest"]);
        }
    }
    // ("Every first Monday" is a series, and no router knows one of that kind.)
    let series = ["always", "monthly", "immer", "monatlich", "every year", "each year", "yearly", "annually", "jedes jahr", "jährlich"].iter().any(|word| said.to_lowercase().contains(word));
    if let Some(c) = NTH_DAY.captures(&said).filter(|c| c.name("every").is_none() && !series) {
        if let Some(day) = day_of_a_month(&c["nth"], &c["day"], c.name("next").is_some(), c.name("month").map(|month| month.as_str()), Local::now().date_naive()) {
            said = said.replacen(&c[0], &the_date(day, c["nth"].ends_with("en")), 1);
        }
    }
    if let Some(c) = NTH_ONE.captures(&said) {
        if let Some(day) = nth(&c["day"]) {
            let day = if german(&c["on"]) { format!("{day}.") } else { crate::briefing::ordinal(day) };
            said = format!("{} {} {day}{}", &c["verb"], &c["on"], &c["rest"]);
        }
    }
    if !music {
        said = DATED
            .replace(&said, |c: &regex::Captures| {
                let part = |one: &str, other: &str| c.name(one).or_else(|| c.name(other)).map_or("", |part| part.as_str());
                let (day, month) = (part("day", "day2"), part("month", "month2"));
                // ("The second march" is no date, "der zweite März" is.)
                let german = day.to_lowercase().trim_end_matches(['n', 'r']).ends_with("te");
                match nth(day).filter(|_| german || c.name("of").is_some() || c.name("day2").is_some()) {
                    Some(day) if german => format!("{day}. {month}"),
                    Some(day) => format!("{month} {}", crate::briefing::ordinal(day)),
                    None => c[0].to_string(),
                }
            })
            .into_owned();
    }
    said.push_str(own);
    if said == text {
        return None;
    }
    let ahead = |text: &str| crate::system_power::request(text).is_some_and(|(_, ahead)| ahead.is_some());
    let better = ahead(&said) && !ahead(text) || !matches!(reading(&said), Reading::Nothing | Reading::Whole) && reading(&said) != reading(text);
    better.then_some(said)
}

/// "In 1 hour 30 minutes", "in an hour and a half", "in einer Dreiviertelstunde" as "in 90 minutes": most
/// routers read the first of two numbers only ("wake me in 7 hours 45 minutes" was seven hours).
fn in_minutes(said: &str) -> Option<String> {
    let words: Vec<&str> = said.split_whitespace().collect();
    let bare = |word: &str| word.trim_end_matches(|c: char| !c.is_alphanumeric()).len();
    let plain: Vec<String> = words.iter().map(|word| word[..bare(word)].to_lowercase()).collect();
    let w: Vec<&str> = plain.iter().map(String::as_str).collect();
    (0..w.len()).filter(|i| matches!(w[*i], "in" | "nach" | "after")).find_map(|i| {
        // ("In 1 Stunde 30 an den Ofen", "in an hour thirty to call Max": what is meant begins there.)
        let stop = (i + 2..w.len()).find(|k| matches!(w[*k], "to" | "that" | "an" | "ans" | "dass" | "daran")).unwrap_or(w.len());
        // ("In 1 day 2 hours".)
        let days = w.get(i + 2).filter(|word| matches!(**word, "day" | "days" | "tag" | "tage" | "tagen")).and_then(|_| crate::listening_lock::number_word(w[i + 1]));
        let first = if days.is_some() { i + 3 + usize::from(matches!(w.get(i + 3), Some(&("and" | "und")))) } else { i + 1 };
        let (span, at) = [stop, w.len()].into_iter().filter_map(|end| crate::listening_lock::span_in(w.get(first..end)?)).max_by_key(|(_, at)| at.end)?;
        let (secs, end) = (span.as_secs() + days.unwrap_or(0) * 24 * 3600, first + at.end);
        // ("In an hour", "in half an hour" are known everywhere.)
        let known = days.is_none() && (at.len() == 2 && crate::listening_lock::number_word(w[i + 1]).is_some() && !w[i + 2].ends_with("viertelstunde") || secs <= 1800 && secs % 60 == 0);
        if at.start != 0 || known || secs >= 7 * 24 * 3600 || days.is_none() && secs >= 24 * 3600 {
            return None;
        }
        let german = w[i + 1..end].iter().any(|word| word.contains("stunde") || word.starts_with("minuten") || word.starts_with("sekunde"));
        let (n, unit) = if secs % 60 == 0 { (secs / 60, if german { "Minuten" } else { "minutes" }) } else { (secs, if german { "Sekunden" } else { "seconds" }) };
        let last = words[end - 1];
        let span = format!("{n} {unit}{}", &last[bare(last)..]);
        Some(words[..=i].iter().copied().chain([span.as_str()]).chain(words[end..].iter().copied()).collect::<Vec<_>>().join(" "))
    })
}

/// An order with its time as every router reads it: said plainly, without the pause beside it, without "today".
pub(crate) fn its_time_plain(text: &str) -> Option<String> {
    let mut said: Option<String> = None;
    for step in [said_plainly, for_today, without_the_pause, until_he_says_so, from_then_to] {
        said = step(said.as_deref().unwrap_or(text)).or(said);
    }
    said
}

/// "Turn on do not disturb from eight to ten", "block YouTube tomorrow from four to six", "every day from eight
/// to ten …", "night light on from ten": the order at the first time, until the second (it was carried out at
/// once and had no end). Only what can last a while: "I'm at school from eight to one" is none.
fn from_then_to(text: &str) -> Option<String> {
    static BETWEEN: LazyLock<Regex> = LazyLock::new(|| {
        let hour = r"(?:now|jetzt|noon|midnight|sunset|sunrise|mittag|mitternacht|(?:(?:half|(?:a )?quarter) (?:past|to) |halb |viertel (?:vor|nach) )?(?:\d{1,2}(?:[:.]\d\d)?|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|eins?|zwei|drei|vier|fünf|sechs|sieben|acht|neun|zehn|elf|zwölf)(?: uhr(?: \d\d)?)?(?: ?[ap]\.?m\b\.?)?(?: o['’]?clock)?)";
        let days = r"(?:mon|tues|wednes|thurs|fri|satur|sun)day";
        let day = format!(r"(?:tomorrow|today|tonight|(?:on|every) {days}|every (?:day|morning|evening|night|weekday)|morgen|heute(?: abend)?|jeden (?:tag|morgen|abend|(?:mon|diens|donners|frei|sams|sonn)tag|mittwoch)|am (?:(?:mon|diens|donners|frei|sams|sonn)tag|mittwoch))");
        let span = |p: &str, a: &str, b: &str| format!(r"(?P<{p}>from|between|starting (?:at|from)|after|von|zwischen|ab|nach) (?P<{a}>{hour})(?: (?:to|until|till|and|bis|und) (?P<{b}>{hour})| on(?:wards?)?)?");
        re(&format!(
            r"(?i)^(?:(?P<day0>{day}),? )?(?:(?P<order>\S+ .+?) (?:(?P<day1>{day}) )?{}(?: (?P<tail>on|off|ein|aus|an|ab))?(?: (?P<day2>{day}))?|{},? (?P<order2>\S+ .+?))[.!]?$",
            span("p", "a", "b"),
            span("p2", "a2", "b2")
        ))
    });
    let lower = text.to_lowercase();
    if !["from ", "between ", "starting ", "after ", "von ", "zwischen ", "ab ", "nach "].iter().any(|word| lower.contains(word)) {
        return None;
    }
    let c = BETWEEN.captures(text.trim())?;
    let of = |names: &[&str]| names.iter().find_map(|name| c.name(name)).map(|m| m.as_str());
    let (order, a, b) = (of(&["order", "order2"])?, of(&["a", "a2"])?, of(&["b", "b2"]));
    // ("Turn the volume up from ten to twenty": no times.)
    if asking() || ["volume", "sound", "brightness", "temperature", "percent", "lautstärke", "helligkeit", "temperatur", "prozent"].iter().any(|word| order.to_lowercase().contains(word)) {
        return None;
    }
    let german = matches!(of(&["p", "p2"])?.to_lowercase().as_str(), "von" | "zwischen" | "ab" | "nach");
    let order = format!("{order}{}", c.name("tail").map_or(String::new(), |tail| format!(" {}", tail.as_str())));
    let ends = b.map_or(order.clone(), |b| format!("{order} {} {b}", if german { "bis" } else { "until" }));
    let lasts = match reading(&ends) {
        _ if self::order(&ends).is_some_and(|args| args["action"] == "for") => true,
        Reading::Call(tool, args) if b.is_none() => ["pc_setting", "control_audio_mixer", "configure_interface"].contains(&tool.as_str()) && crate::undo::has_way_back(&tool, &args),
        Reading::Call(tool, args) => tool == "screen_time_report" && args["action"] == "block" || tool == "pc_helper" && args["action"] == "awake",
        _ => false,
    };
    if !lasts {
        return None;
    }
    if matches!(a.to_lowercase().as_str(), "now" | "jetzt") {
        return Some(ends);
    }
    // ("From 8 to 10 pm": both in the evening; "from 11 to 1 pm": the first before noon.)
    let half = |said: &str| said.to_lowercase().replace('.', "").trim_end().strip_suffix('m').and_then(|rest| rest.chars().last()).filter(|half| matches!(half, 'a' | 'p'));
    let figure = |said: &str| said.split(|ch: char| !ch.is_alphanumeric()).next().and_then(|word| word.trim_end_matches(|ch: char| ch.is_alphabetic() && word.starts_with(|first: char| first.is_ascii_digit())).parse().ok().or_else(|| number(&word.to_lowercase())));
    let end = b.unwrap_or("");
    let a = match (half(a), half(end), figure(a), figure(end)) {
        (None, Some(late), Some(first), Some(last)) => format!("{a} {}m", if first % 12 < last % 12 { late } else if late == 'p' { 'a' } else { 'p' }),
        _ => a.to_string(),
    };
    let day = of(&["day0", "day1", "day2"]).map_or(String::new(), |day| format!("{day} "));
    Some(format!("{day}{} {a} {ends}", if german { "um" } else { "at" }))
}

/// "Turn on night light until I say stop", "mach das Nachtlicht an, bis ich stopp sage": the order without that
/// end, which is no word of the order (the "stop" switched it off).
fn until_he_says_so(text: &str) -> Option<String> {
    static UNTIL: LazyLock<Regex> = LazyLock::new(|| {
        re(r"(?i)^(?P<order>\S+ .+?),? (?:(?:until|till|'?til) I (?:say|tell you)(?: so| (?:to )?stop| otherwise| enough| something else| no)?|bis ich (?:(?:es|dir) )?(?:(?:stopp?|halt|nein|genug|(?:was|etwas) anderes) )?sage?)[.!]?$")
    });
    let order = UNTIL.captures(text.trim())?.name("order")?.as_str();
    // ("Be quiet until I say so" is more than the end of this sentence; "block YouTube until I say so" needs one.)
    let hush = matches!(reading(order), Reading::Call(tool, _) if tool == "stop_activity" || tool == "ask_for_detail");
    (!asking() && !hush && !ends_in_its_text(order) && carries_out(order)).then(|| order.to_string())
}

/// "Today open Discord", "heute, mach die Musik aus": now. Not where a router reads the day
/// ("today, cancel my alarm").
fn for_today(text: &str) -> Option<String> {
    static TODAY: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:(?:hey|ok|okay|jai|jay|please|bitte|so|well)[\s,]+)*(?:today|heute),? (?P<order>\S+ .+)$"));
    let order = TODAY.captures(text.trim())?.name("order")?.as_str();
    // ("Heute um acht", "today at five" name more than the day.)
    let more = time_in_front(text).is_some_and(|end| !["today", "heute"].iter().any(|day| text[..end].trim_matches([' ', ',']).to_lowercase().ends_with(day)));
    if asking() || more || crate::intents::only_asks(order) {
        return None;
    }
    let known = |order: &str| matches!(reading(order), Reading::Call(..));
    let several = crate::compound_planner::clauses(order);
    let done = known(order) || several.len() > 1 && several.iter().all(|(clause, _)| known(clause)) || crate::system_power::power_meant(order).is_some();
    (done && reading(&text.replace(',', "")) == Reading::Nothing).then(|| order.to_string())
}

/// "The day after tomorrow", "in two days", "in einer Woche": that day by its name or its date, as every
/// pattern for a day knows it.
pub(crate) fn by_its_date(text: &str) -> Option<String> {
    use chrono::Datelike as _;
    const DAYS: [&str; 7] = ["Montag", "Dienstag", "Mittwoch", "Donnerstag", "Freitag", "Samstag", "Sonntag"];
    static AHEAD: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(
            r"(?i)\b(?P<lead>(?:for|by|until|till|from|on|für|bis|ab) )?(?:(?:the )?day after tomorrow|(?P<zwei>übermorgen|uebermorgen)|in (?P<n>{NUMBER}) (?:days?|(?P<weeks>weeks?)|(?P<tage>tagen?)|(?P<wochen>wochen?))(?:['’]?s? time)?)\b"
        ))
    });
    let c = AHEAD.captures(text)?;
    // (A song or a film may be called that: "play Day After Tomorrow".)
    let capital = |word: &str| word.starts_with(char::is_uppercase);
    if c.get(0)?.start() > 0 && capital(&c[0]) || c[0].split(' ').nth(1).is_some_and(capital) {
        return None;
    }
    let has = |name: &str| c.name(name).is_some();
    // (The day after tomorrow, by night: `pim::day_meant`.)
    let after = crate::pim::parse_day("day after tomorrow", Local::now().date_naive()).map_or(2, |day| (day - Local::now().date_naive()).num_days());
    let ahead = c.name("n").map_or(Some(after), |n| number(&n.as_str().to_lowercase()))? * if has("weeks") || has("wochen") { 7 } else { 1 };
    let day = Local::now().date_naive() + Span::days(Some(ahead).filter(|days| (1..=300).contains(days))?);
    let german = has("zwei") || has("tage") || has("wochen");
    let named = match (german, ahead < 7) {
        (true, true) => DAYS[day.weekday().num_days_from_monday() as usize].to_string(),
        (false, true) => day.format("%A").to_string(),
        _ => the_date(day, german),
    };
    let on = if german { "am " } else { "on " };
    let lead = match c.name("lead").map(|lead| lead.as_str()) {
        // ("Turn the lights on in two days", "schalt die Anlage ab in zwei Tagen": the verb's.)
        Some(verbs) if has("n") && ["on ", "ab "].contains(&verbs.to_lowercase().as_str()) => format!("{verbs}{on}"),
        lead => lead.unwrap_or(on).to_string(),
    };
    Some(text.replacen(&c[0], &format!("{lead}{named}"), 1))
}

/// "In ten minutes, turn the music off", "turn the volume down, at eight": what he said with a pause beside
/// the time, heard as a comma. With it every router reads an order for now and something else beside it.
pub(crate) fn without_the_pause(text: &str) -> Option<String> {
    let commas: Vec<usize> = text.match_indices(',').map(|(at, _)| at).collect();
    if let Some(at) = commas.iter().rev().find(|at| only_a_time(&text[..**at])) {
        let (time, order) = (text[..*at].replace(',', ""), text[at + 1..].trim());
        // ("At eight, nine and ten, …" are three.)
        let number = |word: &str| crate::listening_lock::number_word(word).is_some_and(|n| n > 1) || word.starts_with(|c: char| c.is_ascii_digit());
        let more = commas.iter().filter(|comma| *comma <= at).any(|comma| crate::ear::words(&text[comma + 1..]).first().is_none_or(|next| number(next)));
        return (!more && !crate::intents::only_asks(order)).then(|| format!("{time} {order}"));
    }
    let at = *commas.iter().find(|at| only_a_time(&text[**at + 1..]))?;
    let (order, time) = (text[..at].trim(), text[at + 1..].replace(',', ""));
    // ("No, at eight", "write Max I'm coming, at eight".)
    (order.contains(' ') && crate::brain::fast_as_said(order).is_some() && !ends_in_its_text(order)).then(|| format!("{order} {}", time.trim()))
}

/// "In ten minutes, Jay, pause the music", "until six, Jay, mute Discord": whether what he said before is the
/// time of the order (without it the order reads another way).
pub(crate) fn times(before: &str, order: &str) -> bool {
    let all = format!("{before}, {}", order.trim());
    let all = said_plainly(&all).unwrap_or(all);
    if !only_a_time(before) && !all.split_once(',').is_some_and(|(time, _)| only_a_time(time)) {
        return false;
    }
    let all = without_the_pause(&all).unwrap_or(all);
    match reading(&all) {
        Reading::Nothing => false,
        // (The PC's power has a dialogue of its own.)
        Reading::Whole => crate::system_power::request(&all).is_some_and(|(_, ahead)| ahead.is_some()),
        so => so != reading(order),
    }
}

/// Where the time ends that a sentence begins with ("until six| mute Discord").
pub(crate) fn time_in_front(text: &str) -> Option<usize> {
    text.char_indices().filter(|(_, c)| c.is_whitespace() || *c == ',').map(|(at, _)| at).take(9).filter(|at| only_a_time(&text[..*at])).last()
}

/// "In ten minutes", "tomorrow at eight", "jeden Abend um acht", "until six": a time and nothing else.
/// ("One day", "the other night" begin a tale.)
pub(crate) fn only_a_time(said: &str) -> bool {
    const TIMES: &[&str] = &[
        "tomorrow", "tonight", "today", "noon", "midnight", "morning", "afternoon", "evening", "night", "day", "week", "weekday", "weekend", "month", "minute", "minutes", "hour", "hours", "second", "seconds", "oclock", "am", "pm", "monday",
        "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday", "heute", "morgen", "übermorgen", "abend", "abends", "morgens", "vormittag", "mittag", "mittags", "nachmittag", "nacht", "nachts", "mitternacht", "uhr", "minuten",
        "stunde", "stunden", "sekunde", "sekunden", "tag", "tage", "tagen", "woche", "wochen", "werktag", "wochenende", "montag", "dienstag", "mittwoch", "donnerstag", "freitag", "samstag", "sonnabend", "sonntag",
        "sunset", "sundown", "dusk", "nightfall", "sunrise", "dawn", "sonnenuntergang", "sonnenaufgang", "later", "später", "days", "weeks", "january", "february", "march", "april", "may", "june", "july", "august", "september", "october",
        "november", "december", "januar", "februar", "märz", "mai", "juni", "juli", "oktober", "dezember",
    ];
    // (What is a time by itself. "Morning!" and "Morgen, Jay" greet him, "second" counts.)
    const ALONE: &[&str] = &["tomorrow", "tonight", "today", "later", "heute", "übermorgen", "abends", "mittags", "morgens", "nachts", "später"];
    const FIRST: &[&str] = &["at", "in", "on", "by", "from", "until", "till", "for", "after", "every", "each", "next", "this", "um", "am", "im", "ab", "bis", "für", "gegen", "nach", "bei", "jeden", "jede", "jedes", "alle", "nächsten", "nächste", "diesen"];
    const BESIDE: &[&str] = &[
        "the", "coming", "and", "half", "quarter", "past", "to", "of", "about", "around", "exactly", "sharp", "or", "so", "please", "early", "late", "und", "der", "den", "dem", "die", "vor", "halb", "halbe", "halben", "viertel", "dreiviertel",
        "genau", "etwa", "ungefähr", "circa", "früh", "spät", "bitte",
    ];
    let words: Vec<String> = said.to_lowercase().replace(['\'', '’'], "").replace("a.m", "am").replace("p.m", "pm").split(|c: char| !c.is_alphanumeric() && c != ':').filter(|w| !w.is_empty()).map(str::to_string).collect();
    // ("OK, in ten minutes", "please, at eight".)
    let words: Vec<&str> = words.iter().map(String::as_str).skip_while(|w| ["ok", "okay", "please", "bitte", "so", "and", "und", "then", "dann", "well", "also", "jai", "jay", "hey", "right"].contains(w)).collect();
    let number = |w: &str| crate::listening_lock::number_word(w).is_some() || w.starts_with(|c: char| c.is_ascii_digit());
    let time = |w: &str| TIMES.contains(&w) || number(w);
    let begins = match words[..] {
        ["later", "on"] => return true,
        [alone] => ALONE.contains(&alone),
        ["the", next, ..] => ["day", "next"].contains(&next),
        [first, ..] => FIRST.contains(&first) || TIMES.contains(&first),
        [] => false,
    };
    // (It ends in one, too: "until eight on the" is cut off.)
    let ends = words.last().is_some_and(|last| time(last) || ["sharp", "exactly", "early", "late", "so", "please", "genau", "früh", "spät", "bitte"].contains(last)) || words.ends_with(&["and", "a", "half"]);
    begins && ends && words.len() <= 9 && words.iter().any(|w| time(w)) && words.iter().all(|w| time(w) || FIRST.contains(w) || BESIDE.contains(w))
}

/// An order with nothing but courtesy beside it ("when you're done, close Discord", "close Discord if it's
/// possible"): the order.
pub(crate) fn at_leisure(text: &str) -> Option<String> {
    static BEHIND: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?P<order>.+?),? (?P<when>(?:when(?:ever)?|once|as soon as|if|after|wenn|sobald|falls) .+)$"));
    static FRONT: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?P<when>(?:when(?:ever)?|once|as soon as|if|after|wenn|sobald|falls) [^,]+),\s*(?:then |dann )?(?P<order>.+)$"));
    // ("Remember that I can call him when it's convenient": a fact, to its last word.)
    if crate::intents::is_memory_command(text) {
        return None;
    }
    let front = FRONT.captures(text);
    let behind = front.is_none();
    let c = front.or_else(|| BEHIND.captures(text)).filter(|c| POLITE.is_match(&crate::intents::normalize_phrase(&c["when"])))?;
    // (A song may be called so, and a message may say it: "play If You Want".)
    let so = Some(reading(&c["order"])).filter(|so| *so != Reading::Nothing && !(behind && (ends_in_text(&c["order"], so) || matches!(so, Reading::Call(tool, args) if titled(tool, args)))))?;
    (!behind || matches!(so, Reading::Call(..))).then(|| c["order"].to_string())
}

/// A song or a film, by its name: that may be anything ("Wake Me Up When September Ends").
fn titled(tool: &str, args: &Value) -> bool {
    matches!(tool, "control_music" | crate::youtube::TOOL) && NAMES.iter().any(|(of, keys)| *of == tool && keys.iter().any(|key| !args[*key].is_null()))
}

/// A lasting setting of his that names its moment itself: "no gestures while I play", "be quiet when I'm gaming".
pub(crate) fn a_setting(text: &str) -> bool {
    crate::room_camera::hands_in_games(text) || crate::modality::parse_command(text).is_some()
}

/// "Pause the music when the ad comes": an order he knows, for a moment he cannot tell. Every router would
/// carry it out at once, the moment unheard: he asks, with these arguments for `missing::TOOL`.
pub(crate) fn unheard_moment(text: &str) -> Option<Value> {
    // (Without a home there is no sunset he could tell, and "at sunset" would be now.)
    if sun_told(text) == Some(None) && !asking() && !crate::intents::only_asks(text) {
        return Some(json!({"question": "I don't know where your home is, so I can't tell when that is, Sir."}));
    }
    // (When he talks, that he hears.)
    if crate::voice_duck::command(&crate::intents::normalize_phrase(text)).is_some() {
        return None;
    }
    const LEAD: &str = r"(?:whenever|(?:every|each) time|(?:the )?next time|when|if|falls|as soon as|once (?:i|i['’]m|we|it|it['’]s|its|the|my|that|this)|after|(?:(?:immer|jedes(?: mal)?|(?:das )?nächstes?(?: mal)?),? )?wenn|sobald|nachdem)";
    static BEHIND: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"(?i)^(?P<order>.+?),? (?P<when>{LEAD} .+?)[\s.!?]*$")));
    static FRONT: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"(?i)^(?P<when>{LEAD} [^,]+),\s*(?:then |dann )?(?P<order>.+?)[\s.!?]*$")));
    static COURTEOUS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:(?:hey|ok|okay|jai|jay|please|bitte|just|(?:can|could|would|will) you|kannst du|i (?:want|need) you to|i['’]d like you to)[\s,]+)+"));
    // ("When you have a minute", "after that", "wenn es geht": meant for now.)
    static NOW: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:(?:when|whenever|once|as soon as|after) (?:(?:you|u)(?:re| are)? (?:all )?(?:done|ready|finished|free|back|through|able|set|can|could|want|like|feel like|finish|get|have|got|find)|youve (?:got|finished)|possible|convenient|it suits you)\b.*",
            r"|(?:after|once|when) (?:that|this|all|it)(?: is| are)?(?: done| said and done)?|(?:when|once|after) thats done",
            r"|sobald (?:wie )?(?:möglich|es geht)|(?:wenn|sobald) (?:du|es|das|dus) (?:.+ )?(?:bist|kannst|magst|willst|möchtest|hast|kommst|geht|passt|möglich ist|ausmacht)|wenn(?:s| es| das)? (?:geht|passt|möglich)|wenn ich bitten (?:darf|dürfte))$"
        ))
    });
    const SOUND: &[&str] = &["control_music", "control_audio_mixer", "media_and_volume_control"];
    if asking() || crate::brain::rewording() || text.len() > 240 || crate::kit_notes::SEEKS.is_match(text) || crate::intents::only_asks(text) || a_setting(text) {
        return None;
    }
    // ("Lock the PC every hour": not now, and he keeps no such rule.)
    if crate::system_power::so_often(text) && clause(text).is_none() {
        let phrase = crate::intents::normalize_phrase(text);
        let power = crate::system_power::power_meant(text).filter(|_| crate::kit_notes::parse_rule(&phrase).is_none() && crate::conditions::command(text).is_none() && hourless(text).is_none());
        if let Some(power) = power {
            return Some(json!({"question": format!("I can't do that every so often, Sir. Shall I {} now?", power.wish())}));
        }
    }
    let said = COURTEOUS.replace(text.trim(), "");
    let parts = |c: regex::Captures| Some((&said[c.name("order")?.range()], &said[c.name("when")?.range()]));
    let front = FRONT.captures(&said).and_then(parts);
    // (And a bare time no router knows: "by eight, turn the music off". "From one to ten, pick a number" has none.)
    // ("Today turn off the PC" waits for nothing.)
    let today = |end: usize| matches!(said[..end].trim_matches([' ', ',']).to_lowercase().as_str(), "today" | "heute");
    // ("Every night lock the PC at eleven" is a rule's.)
    let timed = || time_in_front(&said).filter(|end| !today(*end) && !crate::kit_notes::comes_again(&said) && !said.to_lowercase().starts_with("from ") && clause(&said).is_none()).map(|end| (said[end..].trim_matches([' ', ',', '.', '!', '?']), &said[..end]));
    let behind = front.is_none() && timed().is_none();
    let (mut order, when) = front.or_else(timed).or_else(|| BEHIND.captures(&said).and_then(parts))?;
    let moment = crate::intents::normalize_phrase(when);
    let bids = |order: &str| crate::ear::words(order).first().is_some_and(|first| crate::ears::COMMAND_VERBS.contains(&first.as_str()));
    // ("I drank water after lunch" tells something, "if Discord is open" is how things stand.)
    static TOLD: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:(?:and|so|well|und|also|remember(?: that)?|merk dir|dass)[\s,]+)*(?:i|we|he|she|they|it|ich|wir|er|sie|es)\s+(\w+)"));
    let told = TOLD.captures(order).is_some_and(|c| !["want", "wanna", "need", "would", "can", "could", "should", "must", "will", "have", "möchte", "will", "muss", "müssen", "können", "könnten", "sollten"].contains(&c[1].to_lowercase().as_str()));
    let stands = || moment.split_once(' ').is_some_and(|(lead, how)| ["if", "falls"].contains(&lead) && crate::conditions::conditions(how).is_some_and(|all| !all.iter().any(|one| one.starts_with("I say "))));
    if told {
        // ("I go to bed, lock the PC when I'm asleep": the order stands behind what he tells.)
        let last = order.rsplit([',', ';', '.']).next().filter(|last| last.len() < order.len())?.trim_start();
        order = ["so ", "then ", "and ", "also ", "dann ", "und "].iter().find_map(|link| last.strip_prefix(link)).unwrap_or(last);
        if !bids(order) && crate::system_power::power_meant(order).is_none() {
            return None;
        }
    }
    // (Of several orders, each is asked by itself: the planner's.)
    if NOW.is_match(&moment) || POLITE.is_match(&moment) || stands() || crate::compound_planner::clauses(order).len() > 1 {
        return None;
    }
    // ("Lock the PC when I leave the room": that he sees, and it is a rule.)
    let seen = || crate::kit_notes::parse_rule(&crate::intents::normalize_phrase(text)).is_some_and(|(when, _)| matches!(when, crate::kit_notes::When::Sees(_)));
    if matches!(crate::system_power::power_meant(order), Some(crate::system_power::PowerAction::Lock | crate::system_power::PowerAction::Sleep)) && seen() {
        return None;
    }
    let power = crate::system_power::power_meant(order).filter(|power| crate::system_power::power_meant(text) == Some(*power) && crate::conditions::command(text).is_none());
    ASKING.with(|asking| asking.set(true));
    let (alone, so) = if power.is_some() { (Reading::Nothing, Reading::Nothing) } else { (reading(order), reading(text)) };
    ASKING.with(|asking| asking.set(false));
    // ("Google life after death": the words behind a search or a note are its own.)
    if behind && ends_in_text(order, &alone) {
        return None;
    }
    let clause = crate::ear::words(when);
    // ("The ad comes", "the movie starts": a rule takes whatever words stand there for a program's name.)
    let strange = |app: &str| {
        let name = crate::ear::words(app);
        let a_thing = |at: &[String]| matches!(at[0].as_str(), "the" | "a" | "an" | "my" | "this" | "that" | "our") && at[1..] == name[..];
        (clause.ends_with(&name) || clause.windows(name.len() + 1).any(a_thing)) && !crate::kit_notes::known_app(app)
    };
    let misread = matches!(&so, Reading::Call(tool, its) if tool == "whenever_rule" && its["when"]["app"].as_str().is_some_and(strange));
    let offer = match &alone {
        _ if power.is_some() => None,
        Reading::Call(tool, args) => {
            let deaf = match &so {
                _ if alone == so => true,
                // (No order of sound has a place for a moment: "mach die Musik leiser, wenn jemand anruft".)
                Reading::Call(other, its) if [tool, other].iter().all(|one| SOUND.contains(&one.as_str())) => !titled(other, its),
                Reading::Call(other, its) if tool == other => swallowed(other, its, &clause),
                Reading::Call(..) => misread,
                // (No router reads it, and the model could only promise it.)
                Reading::Nothing => !titled(tool, args),
                Reading::Whole => false,
            };
            let theirs = TIME_IS_THEIRS.contains(&tool.as_str()) && !misread || tool == crate::situations::TOOL || tool.starts_with('(') || args["start_with_system"].is_boolean() || crate::tools::only_looks(tool, args);
            if !deaf || theirs {
                return None;
            }
            Some(json!({"tool": tool, "args": args}))
        }
        _ => return None,
    };
    // ("Shall I pause the music now?"; a German order would make two languages of it.)
    const GERMAN: &[&str] = &[
        "mach", "mache", "spiel", "spiele", "zeig", "zeige", "starte", "stopp", "stoppe", "such", "suche", "sag", "sage", "stell", "stelle", "schalt", "schalte", "trag", "trage", "lies", "schreib", "schreibe", "schick", "schicke", "pausiere",
    ];
    let german = crate::brain::looks_german(text) || crate::ear::words(order).first().is_some_and(|first| GERMAN.contains(&first.as_str()));
    let mut deed = order.trim_matches(|c: char| !c.is_alphanumeric()).to_string();
    if let Some(first) = deed.get_mut(..1) {
        first.make_ascii_lowercase();
    }
    let deed = match power {
        Some(power) => power.wish().to_string(),
        None if bids(order) && !german => crate::reminders::addressed_to_sir(&deed),
        None => "do it".to_string(),
    };
    let mut args = json!({"question": format!("I can't tell when that is, Sir. Shall I {deed} now?")});
    // (The PC's power has a dialogue of its own, which asks this and takes the yes: `Brain::power_dialogue`.)
    if let Some(offer) = offer {
        args["offer"] = offer;
    }
    Some(args)
}

/// Tools that read a time as part of what they are asked: a sentence one of them reads is
/// understood as a whole, whatever its words are.
const TIME_IS_THEIRS: &[&str] = &[
    crate::finish_together::TOOL,
    "reminders", "create_calendar_event", "modify_or_delete_calendar_event", "set_smart_morning_alarm", "sleep_timer", "whenever_rule", "focus_mode", "create_or_update_widget", "set_auto_responder",
    "manage_deep_research", TOOL,
];

/// Arguments that hold a name: where a rule takes whatever words follow for the name of a
/// song, an app or a window, a time clause among them was swallowed, not meant. (A note, a
/// message or a search holds whatever Sir said, a time too: those are understood as they stand.)
const NAMES: &[(&str, &[&str])] = &[
    ("control_music", &["song_name", "playlist_name", "artist_name", "album_name"]),
    (crate::youtube::TOOL, &["topic", "exclude"]),
    ("open_application", &["app_name"]),
    ("close_application", &["app_name"]),
    ("close_applications", &["exclude_names"]),
    ("os_system", &["packages"]),
    ("show_live_camera", &["place"]),
    ("song_quiz", &["artist"]),
    ("phone_do", &["/args/to"]),
    ("is_app_running", &["app_name"]),
    ("window_management", &["target_window"]),
    ("move_window_to_monitor", &["app_or_window_name"]),
    ("place_application_window", &["app_name"]),
    ("control_audio_mixer", &["app", "apps", "name"]),
    ("smart_home", &["target"]),
    ("hud_board", &["target"]),
    ("arrange_jai_window", &["target", "other"]),
    ("remove_widget", &["id"]),
    ("close_native_window", &["id", "title"]),
    ("open_jai_view", &["view", "name", "from", "to"]),
    ("find_files", &["query"]),
    ("open_website", &["platform_or_url", "target_or_query"]),
    ("desk_layout", &["name"]),
    ("type_snippet", &["name"]),
    ("manage_stark_protocol", &["protocol_name"]),
    ("manage_voice_macro", &["name"]),
    ("configure_interface", &["theme", "load_theme", "hud_palette", "accent_color"]),
    // (Only a list of his that is sent: `swallowed`.)
    ("send_whatsapp_message", &[]),
];

/// Whether a name among `args` holds the clause's words ("music in one minute").
fn swallowed(tool: &str, args: &Value, clause: &[String]) -> bool {
    let Some((_, keys)) = NAMES.iter().find(|(name, _)| *name == tool) else { return false };
    // ("Mach um 22 Uhr die Musik aus" is read as "22 Uhr die Musik", closed, and "öffne Discord morgen
    // früh um 8" as "discord morgen früh 8": their "um" went to the verb.)
    let kept = |words: &[String]| words.iter().filter(|word| !matches!(word.as_str(), "um" | "at" | "in")).cloned().collect::<Vec<_>>();
    let clause = kept(clause);
    if clause.is_empty() {
        return false;
    }
    // ("Text Max the shopping list in ten minutes": a list's name holds no time, as a message may.)
    if tool == "send_whatsapp_message" {
        let words = args["message_text"].as_str().map(|what| kept(&crate::ear::words(what))).unwrap_or_default();
        return words.strip_suffix(clause.as_slice()).is_some_and(|name| name.len() <= 4 && name.last().is_some_and(|last| last.ends_with("list") || last.ends_with("liste")));
    }
    let holds = |value: &str| {
        // (A package is written with dashes: "firefox-in-ten-minutes".)
        let words = kept(&crate::ear::words(&value.replace('-', " ")));
        // (A song of his that is really called that is what he asked for.)
        words.windows(clause.len()).any(|window| window == clause) && !(tool == "control_music" && crate::music::quick_lookup(value).is_some())
    };
    keys.iter().any(|key| match if key.starts_with('/') { args.pointer(key).unwrap_or(&Value::Null) } else { &args[*key] } {
        Value::String(value) => holds(value),
        Value::Array(values) => values.iter().filter_map(Value::as_str).any(holds),
        _ => false,
    })
}

/// Whether a sentence is understood as it stands, time and all. Not when nothing reads it,
/// when the only rule that does took the clause's words for part of a name, or when the clause
/// went unheard.
fn understood_whole(text: &str, rest: &str, clause: &[String]) -> bool {
    match reading(text) {
        Reading::Nothing => false,
        Reading::Whole => true,
        Reading::Call(tool, args) => TIME_IS_THEIRS.contains(&tool.as_str()) || !(swallowed(&tool, &args, clause) || unheard(rest, clause, &Reading::Call(tool, args))),
    }
}

/// Whether an order reads `so` without its time, or with any other as well: a rule that lets words
/// pass took it ("dim the screen until six" was a step darker, and stayed it).
fn unheard(rest: &str, clause: &[String], so: &Reading) -> bool {
    let others = match clause.first().map_or("", String::as_str) {
        "for" => ["for seven hours", "for nine hours"],
        "für" => ["für sieben Stunden", "für neun Stunden"],
        "until" | "till" | "til" => ["until seven", "until nine"],
        "bis" => ["bis sieben", "bis neun"],
        "um" | "heute" | "morgen" | "übermorgen" => ["um sieben", "um neun"],
        _ => ["at seven", "at nine"],
    };
    reading(rest) == *so || others.iter().all(|other| reading(&format!("{rest} {other}")) == *so)
}

/// Whether this thread is in the middle of asking what a sentence is without this module
/// (`brain::another_way` keeps no memory of what it answers then).
pub(crate) fn asking() -> bool {
    ASKING.with(Cell::get)
}

/// The order a sentence puts off, as the arguments of `scheduled_order`: "play music in one
/// minute" is {"action": "set", "order": "play music", "in_s": 60}. None for every sentence
/// that is no order with a delay (see the module's head).
pub fn order(text: &str) -> Option<Value> {
    // (The routers this asks ask it in their turn; and what is being read another way is
    // read without it: `brain::another_way_knowing` asks it first, for the sentence itself.)
    if asking() || crate::brain::rewording() {
        return None;
    }
    let by_sun = by_the_sun(text);
    let text = by_sun.as_deref().unwrap_or(text);
    let beside = beside_an_hour(text);
    let text = beside.as_deref().unwrap_or(text);
    let whole = without_the_pause(text);
    let text = whole.as_deref().unwrap_or(text);
    // ("Turn hand control off while I play" ends with no game; "in ten minutes, turn …" has its time.)
    if a_setting(text) && clause(text).is_none() {
        return None;
    }
    let dated = by_its_date(text);
    let text = dated.as_deref().unwrap_or(text);
    let time_last = crate::screen_recorder::time_last(text);
    let text = time_last.as_deref().unwrap_or(text);
    // ("Sei eine Stunde still", "stör mich bis sechs nicht": the end stands in the middle.)
    static MIDDLE: LazyLock<Regex> = LazyLock::new(|| {
        re(r"(?i)^(?P<verb>(?:(?:jai|jay|bitte)[\s,]+)*(?:sei|bleib|sprich|störe? mich|lass mich))(?: bitte)? (?P<span>(?:für )?(?:eine|\d+|zwei|drei|vier|fünf|zehn|fünfzehn|zwanzig|dreißig)(?: halbe| viertel)? ?(?:stunden?|viertelstunde|minuten)|bis .+?)(?: lang)? (?P<rest>still|ruhig|leise|nicht|in ruhe)[\s.!]*$")
    });
    let turned = MIDDLE.captures(text).map(|c| format!("{} {} {}{}", &c["verb"], &c["rest"], if ["bis ", "für "].iter().any(|word| c["span"].to_lowercase().starts_with(word)) { "" } else { "für " }, &c["span"]));
    // ("Until six, mute Discord.")
    let turned = turned.or_else(|| {
        let until = ["until ", "till ", "bis "].iter().any(|word| text.get(..word.len()).is_some_and(|begins| begins.eq_ignore_ascii_case(word)));
        let (end, order) = text.split_at(until.then(|| time_in_front(text)).flatten()?);
        Some(format!("{} {}", order.trim_matches([' ', ',', '.', '!']), end.trim().to_lowercase()))
    });
    // ("Text Max in ten minutes that I'm late": the time stands between whom and what.)
    static BETWEEN: LazyLock<Regex> = LazyLock::new(|| {
        re(r"(?i)^(?P<front>(?:(?:please|bitte) )?(?:text|message|write(?: to)?|tell|whatsapp|schreibe?|sage?|schicke?) (?P<whom>.+?)),? (?P<time>(?:(?:tomorrow|tonight|today|morgen|heute)(?: \w+)? )?(?:in|at|um) .+?),? (?P<rest>(?:that|dass) .+)$")
    });
    let turned = turned.or_else(|| {
        let c = BETWEEN.captures(text).filter(|c| only_a_time(&c["time"]) && !["me", "us", "mir", "uns"].contains(&c["whom"].to_lowercase().as_str()))?;
        Some(format!("{}, {} {}", &c["time"], &c["front"], &c["rest"]))
    });
    // ("Start the countdown at ten to twelve on the TV": when stands before where. "Two Minutes to Midnight" is a song, and
    // what is to be written there may hold a time of its own.)
    static THERE: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"(?i)^(?P<what>(?:(?:please|bitte),? )?(?:start|begin|show|put|play|open|launch|switch|turn|watch|stop|pause|zeige?|starte?|spiele?|öffne|schalte?|mach) .+?),? ",
            r"(?P<where>(?:on|auf) (?:the |my |our |dem |meinem |unserem )?(?:living room )?(?:tv|television|big screen|fernseher))[.!?\s]*$"
        ))
    });
    static WHEN: LazyLock<Regex> = LazyLock::new(|| {
        re(r"(?i)^(?:(?:(?:tomorrow|tonight|today|heute|morgen)(?: \w+)? )?(?:at|um|gegen) |in (?:\d|an? |half |one |two |three |five |ten |fifteen |twenty |thirty |einer? |zwei |drei |fünf |zehn |fünfzehn |zwanzig |dreißig ))")
    });
    let turned = turned.or_else(|| {
        let c = THERE.captures(text)?;
        let what = c.name("what")?.as_str();
        let at = what.match_indices(' ').skip(1).map(|(at, _)| at).find(|at| {
            let time = &what[at + 1..];
            WHEN.is_match(time) && only_a_time(time)
        })?;
        // ("Put welcome, dinner at eight on the TV", "put the volume at 20 on the TV": no time of the order's.)
        ASKING.with(|asking| asking.set(true));
        let so = reading(text);
        ASKING.with(|asking| asking.set(false));
        let lower = what.to_lowercase();
        if matches!(&so, Reading::Call(tool, args) if tool == "tv" && (args["what"] == "sign" || args["action"] == "say")) || lower.contains("volume") || lower.contains("lautstärke") {
            return None;
        }
        Some(format!("{} {}{}", &what[..at], &c["where"], &what[at..]))
    });
    let text = turned.as_deref().unwrap_or(text);
    if !cfg!(test) {
        if let Some((_, decided, _)) = lock(&DECIDED).iter().find(|(said, _, at)| said == text && at.elapsed() < Duration::from_secs(2)) {
            return decided.clone();
        }
    }
    // (What it waits for first, then a time clause; else a span: "make the HUD red for an hour".)
    ASKING.with(|asking| asking.set(true));
    let decided = if let Some((what, rest)) = once(text) {
        Some(decide_once(text, &what, &rest))
    } else if let Some(mut found) = clause(text) {
        // ("Turn the music on Friday at six": the "on" is the verb's, too.)
        let on = format!("{} on", found.rest);
        if !found.leads && found.words.first().is_some_and(|word| word == "on") && reading(&found.rest) == Reading::Nothing && matches!(reading(&on), Reading::Call(..)) {
            found.rest = on;
        }
        Some(decide(text, &found))
    } else {
        let timed = span_clause(text).or_else(|| until_clause(text)).map(|found| decide_span(text, &found));
        timed.or_else(|| until_it_happens(text).map(|(rest, what)| decide_until(text, &rest, what)))
    };
    ASKING.with(|asking| asking.set(false));
    let decided = decided?;
    if !cfg!(test) {
        let mut known = lock(&DECIDED);
        known.retain(|(said, _, at)| said != text && at.elapsed() < Duration::from_secs(2));
        known.push((text.to_string(), decided.clone(), Instant::now()));
        if known.len() > 6 {
            known.remove(0);
        }
    }
    decided
}

/// "Wait until the download is done, then close Steam", "wait ten minutes and open the mixer", "warte,
/// bis das Lied vorbei ist, und …": the order with its moment in front, as every reader of orders knows it.
pub(crate) fn waited(text: &str) -> Option<String> {
    static WAIT: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"(?i)^(?:(?:hey|ok|okay|jai|jay|please|bitte|(?:can|could|would) you|kannst du)[\s,]+)*(?:wait|hold on|warte?)(?: bitte)?,? ",
            r"(?:(?:until|till|(?P<bis>bis)) (?P<until>.+?)|for (?P<thing>(?:the|my|this|that) .+?) to (?:(?P<done>finish|complete|be (?:done|finished|ready))|end|stop|be over)|(?:for |noch )?(?P<span>(?:(?:an?|half|a few|\S+)(?: an?)? )(?:seconds?|minutes?|hours?|sekunden?|minuten?|stunden?)))",
            r"(?:(?P<then>,? (?:and |und )?(?:then|dann)|,? and|,? und),?|(?P<comma>,)) (?P<order>.+)$"
        ))
    });
    // ("The next time it gets dark, …", "… the download is done, …": what comes once is a "when".)
    static NEXT: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:(?P<de>(?:das )?nächste mal,? wenn)|(?:the )?next time(?: that| when)?) "));
    if let Some(c) = NEXT.captures(text) {
        let turned = NEXT.replace(text, if c.name("de").is_some() { "wenn " } else { "when " }).to_string();
        return (by_the_sun(&turned).is_some() || once(&turned).is_some()).then_some(turned);
    }
    let c = WAIT.captures(text.trim())?;
    // ("Wait a second, play the other one" waits for nothing.)
    if c.name("span").is_some() && c.name("comma").is_some() {
        return None;
    }
    let order = c["order"].replace(" dann ", " ");
    Some(if let Some(span) = c.name("span") {
        format!("in {}, {order}", span.as_str())
    } else if let Some(thing) = c.name("thing") {
        format!("when {} is {}, {order}", thing.as_str(), if c.name("done").is_some() { "done" } else { "over" })
    } else {
        let (german, end) = (c.name("bis").is_some(), &c["until"]);
        let clock = until(&format!("{} {end}", if german { "bis" } else { "until" }), Local::now()).is_some();
        // (What only a rule knows, "until I'm back", is waited for once: `kit_notes::rule_command`.)
        let when = format!("{} {end}", if german { "wenn" } else { "when" });
        let known = by_the_sun(&when).is_some() || crate::watch_and_tell::happening(&crate::intents::normalize_phrase(&when)).is_some();
        let lead = match (clock, known, german) {
            (true, _, true) => "um",
            (true, _, false) => "at",
            (_, true, true) => "wenn",
            (_, true, false) => "when",
            (_, _, true) => "das nächste Mal, wenn",
            _ => "the next time",
        };
        format!("{lead} {end}, {order}")
    })
}

fn decide(text: &str, found: &Clause) -> Option<Value> {
    let rest = found.rest.as_str();
    // ("At half past six I have an appointment and it takes 45 minutes. When is it over?")
    if text.trim_end().rsplit_once(". ").is_some_and(|(_, last)| crate::intents::only_asks(last)) {
        return None;
    }
    // ("Mute my mic, I have a meeting at six" is an order for this moment.)
    if crate::listening_lock::for_now(text) {
        return None;
    }
    // A time in a personal update belongs to the speaker. "I'll be back in
    // half an hour" never asks for a media pause half an hour from now.
    let order = |tool: &str| !matches!(tool, TOOL | crate::situations::TOOL | crate::missing::TOOL);
    // A plain question never changes anything, what he only tells is no order ("I have a dentist
    // appointment on Friday at three", "at six I have an appointment"), and the PC's power has its own
    // dialogue, with its double check ("shut down my PC in ten minutes" is asked about now, as it always was).
    static TURNED: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:habe?|haben|treffe|treffen) (?:ich|wir)\b"));
    let tells = |said: &str| crate::compound_planner::clauses(said).iter().all(|(clause, _)| crate::intents::only_tells(clause) || TURNED.is_match(clause));
    // (A riddle is made up, and "in ten minutes" is when he wants it.)
    static RIDDLE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:give me|tell me|gib mir|erzähle? mir) (?:a|an|another|eine?n?) (?:\w+ )?(?:riddle|joke|fact|story|rätsel|witz|geschichte)[.!]?$"));
    let riddle = RIDDLE.is_match(rest);
    if crate::intents::only_asks(text) || !riddle && (tells(text) || tells(rest)) || crate::system_power::power_request(text).is_some() || crate::system_power::power_request(rest).is_some() {
        return None;
    }
    let ctx = crate::intent_engine::ReflexContext::live();
    let clauses = crate::compound_planner::clauses(rest);
    // ("Open Discord and Steam at eight": the verb is said once for both, and so is the time.)
    let last = clauses.last().map_or("", |(clause, _)| clause.as_str());
    // ("Play some music, remind me at five": the last is an order of its own, and the time is its. Only the mixer
    // reads "Steam at ten" by itself.)
    let own = || match crate::compound_planner::clauses(text).last().map_or(Reading::Nothing, |(timed, _)| reading(timed)) {
        Reading::Call(tool, _) => tool != "control_audio_mixer",
        so => so == Reading::Whole,
    };
    let shared = clauses.len() >= 2 && !found.leads && (crate::intents::known_app(last) || reading(last) == Reading::Nothing && !own() || crate::compound_planner::one_each(rest).is_some());
    if shared && !understood_whole(text, rest, &found.words) && crate::compound_planner::plan(rest, &ctx).is_some_and(|plan| plan.privacy.is_none() && plan.calls.iter().all(|call| order(call.tool))) {
        return Some(found.when.args(rest));
    }
    if clauses.len() >= 2 && !shared {
        // Several orders. With the time first, all of them are put off ("in ten minutes close
        // the board and show the briefing"). With the time last it is said of the last one
        // alone ("open the mixer and play music in one minute"): the planner reads the
        // sentence clause by clause, and that clause comes back here on its own.
        if !found.leads {
            return None;
        }
        let all_orders = crate::compound_planner::plan(rest, &ctx).is_some_and(|plan| plan.privacy.is_none() && plan.calls.len() >= 2 && plan.calls.iter().all(|call| order(call.tool)));
        // (Its first order with the time in front may be something understood as a whole:
        // "in 20 minutes stop the music and close the board" sets the sleep timer.)
        let first_with_time = crate::compound_planner::clauses(text).into_iter().next().map(|(clause, _)| clause).unwrap_or_default();
        if !all_orders || understood_whole(&first_with_time, &clauses[0].0, &found.words) {
            return None;
        }
        return Some(found.when.args(rest));
    }
    // Without the clause it must be an order the fast path reads, or one for his ear …
    let so = reading(rest);
    // ("At four, mute Discord until six": what lasts a while begins then.)
    let lasts = || span_clause(rest).or_else(|| until_clause(rest)).is_some_and(|inner| decide_span(rest, &inner).is_some());
    // ("In ten minutes tell me about black holes", "give me a riddle in ten minutes": told by the model, then. "Explain
    // it in two minutes" is how long it may take.)
    static TOLD: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:tell me|explain|erzähle? mir|erkläre? mir) (?:about|something|more|how|why|what|etwas|was|von|wie|warum)\b.{3,}"));
    let told = !matches!(so, Reading::Call(..)) && (found.leads && TOLD.is_match(rest) || riddle);
    if !told && !matches!(so, Reading::Call(ref tool, _) if order(tool)) && crate::listening_lock::parse(rest).is_none() && !lasts() {
        return None;
    }
    // ("Play Dinner at Eight": the hour is the song's.)
    let last = text.trim_end_matches(['.', '!']).split_whitespace().last().filter(|word| word.starts_with(char::is_uppercase));
    if matches!(so, Reading::Call(ref tool, ref args) if titled(tool, args)) && last.is_some_and(|word| crate::listening_lock::number_word(&word.to_lowercase()).is_some()) {
        return None;
    }
    // ("Regnet es in drei Stunden?" asks about then, with its mark or without.)
    let asks = text.trim_end().ends_with('?') || crate::ear::words(rest).first().is_some_and(|first| ["regnet", "schneit", "scheint", "hagelt", "gewittert", "wird", "ist"].contains(&first.as_str()));
    if asks && matches!(so, Reading::Call(ref tool, _) if tool == "get_precise_location_weather") {
        return None;
    }
    // … and with it, nothing that is understood as it stands. (A time said first is when, also for what
    // reads a number of its own or leaves the words to another device: "in ten minutes clip that".)
    // ("Turn on Max's computer at eight": it is off, and reads no order with an hour.)
    let theirs = ["save_instant_replay", "phone_do", "other_pc", "show_mobile_satellite_instructions"];
    let when = found.leads && matches!(reading(text), Reading::Call(ref tool, _) if theirs.contains(&tool.as_str())) || matches!(so, Reading::Call(ref tool, ref args) if tool == "other_pc" && args["wake"] == true);
    if !when && understood_whole(text, rest, &found.words) {
        return None;
    }
    // ("Tomorrow, tell me what I have" asks about tomorrow, not at what time.)
    Some(found.when.args(rest)).filter(|args| !told || args["action"] != "ask")
}

/// An order that is to last so long ("make the HUD red for an hour"): carried out now and taken
/// back when the span is over (`hold`). Only one order the fast path reads and `undo` can take
/// back, and nothing that reads its own span (a mute for ten minutes, the sleep timer, a timer,
/// keeping the PC awake). Several orders: the planner brings the last one back here alone.
fn decide_span(text: &str, found: &Clause) -> Option<Value> {
    let When::In(secs) = found.when else { return None };
    if crate::intents::only_asks(text) || crate::compound_planner::clauses(&found.rest).len() >= 2 {
        return None;
    }
    let rest = if HUSH.is_match(found.rest.trim()) { "mute yourself" } else { found.rest.as_str() };
    let Reading::Call(tool, args) = reading(rest) else { return None };
    let (first, words) = (found.words.first().map_or("", String::as_str), found.words.join(" "));
    // ("Play Wait Until Tomorrow": what is played by its name ends by the clock.)
    let named = tool == "control_music" && ["song_name", "artist_name", "album_name", "playlist_name"].iter().any(|key| args[*key].is_string());
    let title = named && !matches!(first, "for" | "für") && until(&words, Local::now()).is_none();
    if tool == TOOL || title || !crate::undo::has_way_back(&tool, &args) || rest == found.rest && understood_whole(text, rest, &found.words) {
        return None;
    }
    Some(json!({"action": "for", "order": rest, "for_s": secs}))
}

/// "Do not disturb until the film is over", "mute Discord while I'm playing", "nicht stören bis der
/// Download fertig ist": an order and what ends it (`watch_and_tell::happening`).
fn until_it_happens(text: &str) -> Option<(String, Value)> {
    static UNTIL: LazyLock<Regex> = LazyLock::new(|| {
        re(r"(?i)^(?:(?:jai|please|bitte)[\s,]+)*(?P<order>.+?),?\s+(?:(?P<until>until|till|bis)|while|as long as|during|for the rest of|während|solange)\s+(?P<end>.+?)(?:,?\s+(?:please|bitte))?[\s.!?]*$")
    });
    // ("While I'm playing, turn on do not disturb.")
    static FRONT: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:(?:jai|please|bitte)[\s,]+)*(?:while|as long as|during|während|solange)\s+(?P<end>[^,]+),\s*(?P<order>.+?)[\s.!?]*$"));
    static PLAYING: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:im|i am) (?:playing|gaming|in (?:the|a|my) game)|i play|(?P<de>ich (?:am )?(?:spiele|zocken?|zocke)))(?: .+)?$"));
    static CALLING: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:im|i am) (?:in (?:the|a|my|this) (?:\w+ )?(?:call|meeting)|on (?:the phone|(?:a|the|my) call))|ich (?:telefoniere|(?:am telefon|im call|im anruf|im gespräch|im meeting|in einem (?:call|gespräch|meeting)) bin))$"));
    static RUNS: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:(?:the|this|that|my) (?P<en>\w+)(?: (?:is (?:running|on|playing|going)|runs|plays|lasts))?|(?P<de>(?:der|das|die|dieser|dieses|diese|mein|meine) \w+) (?:läuft|spielt|dauert))$")
    });
    let c = FRONT.captures(text.trim()).or_else(|| UNTIL.captures(text.trim()))?;
    let end = crate::intents::normalize_phrase(&c["end"]);
    // ("Mute me until I'm back".)
    static BACK: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:im|i am|i get|i come) (?:back|home)(?: again| home)?|i return|ich (?:wieder (?:da|hier|zurück|zuhause)|zurück|zuhause) bin|ich (?:zurück|wieder)komme)$"));
    if c.name("until").is_some() && BACK.is_match(&end) {
        return Some((c["order"].to_string(), json!({"watch": "back"})));
    }
    let words = if c.name("until").is_some() {
        vec![format!("when {end}"), format!("wenn {end}")]
    } else if let Some(c) = PLAYING.captures(&end) {
        vec![if c.name("de").is_some() { "wenn ich fertig gespielt habe" } else { "when im done playing" }.to_string()]
    } else if CALLING.is_match(&end) {
        vec!["when the call is over".to_string()]
    } else {
        let c = RUNS.captures(&end)?;
        vec![c.name("en").map_or_else(|| format!("wenn {} vorbei ist", &c["de"]), |what| format!("when the {} is over", what.as_str()))]
    };
    let what = words.iter().find_map(|words| crate::watch_and_tell::happening(words)).filter(|what| what["watch"] != "unknown")?;
    Some((c["order"].to_string(), what))
}

/// As `decide_span`, for an order that is to last until something has happened.
fn decide_until(text: &str, rest: &str, what: Value) -> Option<Value> {
    if crate::intents::only_asks(text) || crate::compound_planner::clauses(rest).len() >= 2 {
        return None;
    }
    let rest = if HUSH.is_match(rest.trim()) { "mute yourself" } else { rest };
    let Reading::Call(tool, args) = reading(rest) else { return None };
    // (Another tool reads the whole of it: "keep the PC awake until the download is done".)
    let other = matches!(reading(text), Reading::Call(ref whole, _) if *whole != tool);
    (!other && tool != TOOL && crate::undo::has_way_back(&tool, &args)).then(|| json!({"action": "for", "order": rest, "once": what}))
}

/// "Be quiet", "don't talk": his voice is off as long as he says ("for an hour", "until six").
static HUSH: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:please |bitte )?(?:(?:be|stay|keep|remain) (?:quiet|silent)|shut up|(?:do not|don['’]?t) wake me(?: up)?|weck mich nicht(?: auf)?|(?:do not|don['’]?t) (?:(?:talk|speak)(?: to me)?|say (?:anything|a word)|make (?:a|any) (?:sound|noise)s?)|stop (?:talking|speaking)|(?:sei|bleib) (?:still|leise|ruhig)|sprich nicht|sag nichts)[.!]?$"));

/// "Tomorrow", "Friday at six": when that is, if it lies ahead (`hour`: a day's that has none). None
/// for words that say no time ("I'm done with these 2 emails").
pub(crate) fn day_ahead(words: &str, hour: i64, now: DateTime<Local>) -> Option<DateTime<Local>> {
    let at = crate::listening_lock::hours_in_figures(&format!("at {words}"));
    let (day, timed) = crate::pim::parse_datetime(&at, now.naive_local()).filter(|_| at.split_whitespace().all(crate::integration_router::when_word))?;
    let at = Local.from_local_datetime(&(day + Span::hours(if timed { 0 } else { hour }))).earliest()?;
    [at, at + Span::days(1)].into_iter().find(|at| *at > now)
}

/// "Be quiet until six", "turn on night light until tomorrow", "stelle Discord bis acht stumm": an
/// order and how long it is till its end.
fn until_clause(text: &str) -> Option<Clause> {
    static UNTIL: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"(?i)^(?:(?:jai|please|bitte)[\s,]+)*(?P<order>.+?),?\s+(?P<words>(?:until|till|bis)\s+(?P<end>.+?))",
            r"(?P<last>\s+(?:aus|an|zu|ab|ein|weg|leiser|lauter|runter|stumm))?(?:,?\s+(?:please|bitte))?[\s.!?]*$"
        ))
    });
    // ("From five until six" is a span of the calendar's.)
    static FROM: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:from|von|vom|ab)(?:\s+\S+){1,3}$"));
    let c = UNTIL.captures(text.trim()).filter(|c| !FROM.is_match(&c["order"]))?;
    let now = Local::now();
    // ("Until ten", said in the last minute before: the next ten. "Until tomorrow": till seven in the morning.)
    let soon = now + Span::minutes(1);
    let ends = until(&c["words"], now).filter(|end| *end > soon).or_else(|| until(&c["words"], soon)).or_else(|| day_ahead(&c["end"], 7, now))?;
    // (Rounded up: at 18:00, not at 17:59.)
    let secs = ((ends - now).num_milliseconds() + 999) / 1000;
    let rest = format!("{}{}", &c["order"], c.name("last").map_or("", |last| last.as_str()));
    // ("Until the day after tomorrow", said just after midnight, is more than two days.)
    (60 < secs && secs <= FARTHEST).then(|| Clause { when: When::In(secs), rest, words: crate::ear::words(&c["words"]), leads: false })
}

/// What a sentence asks of the orders that wait, as the arguments of `scheduled_order`: one
/// more to be put off, the one just put off dropped again, or their list and the orders that
/// drop them in so many words. The brain asks this before every other router (`run_turn`,
/// `fast_before_the_parser`): "what is scheduled" would otherwise be the calendar's, "cancel
/// that" the conversation's.
pub fn route(text: &str) -> Option<Value> {
    // ("Call Mom and ask her when dinner is ready": the question holds the "when".)
    if crate::telephone::command(text).is_some_and(|args| args["what"].is_string()) {
        return None;
    }
    let whole = without_the_pause(text).or_else(|| crate::telephone::time_first(text));
    let text = whole.as_deref().unwrap_or(text);
    order(text).or_else(|| hourless(text)).or_else(|| cancel_just_made(text)).or_else(|| command(&crate::intents::normalize_phrase(text)))
}

/// "Cancel that", "never mind", "vergiss es" right after an order was put off: that order is
/// what is dropped (the arguments that do it). None once a minute has passed, or when it has
/// been carried out or dropped already.
pub fn cancel_just_made(text: &str) -> Option<Value> {
    let still_waits = waiting(|w| w.last_set.as_ref().is_some_and(|(key, at)| at.elapsed() < JUST_NOW && w.planned.iter().any(|p| p.key == *key)));
    (still_waits && crate::intent_engine::is_cancel(text)).then(|| json!({"action": "cancel", "which": "last"}))
}

// ------------------------------------------------------------------------- the phrases ----

static LIST: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:what(?:s| is| are)? (?:scheduled|planned)|what (?:have you got|have you|do you have|have i got|do i have) (?:scheduled|planned)|what (?:have|did) i (?:scheduled|schedule|planned|plan)|(?:is|are) (?:there )?(?:anything|something|any orders?) (?:scheduled|planned)|(?:show|list|tell|read)(?: me)? (?:the |my |all |all the |all my )?(?:scheduled|planned|delayed) (?:orders|commands|things|tasks)|(?:show|tell)(?: me)? what(?:s| is) (?:scheduled|planned)|(?:scheduled|planned) (?:orders|commands)|was ist geplant|was hast du geplant|was habe ich geplant|ist (?:etwas|was|irgendwas) geplant|(?:zeig|zeige|liste|nenn|nenne)(?: mir)? (?:die |meine |alle )?geplanten (?:befehle|aufträge|sachen|aufgaben)|(?:zeig|zeige|sag)(?: mir)? was geplant ist|geplante (?:befehle|aufträge))$")
});
static CANCEL_ALL: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:cancel|drop|delete|remove|forget|clear|scrap|call off) (?:everything|all|all of it|anything)(?: that is| thats| you have| i have)? (?:scheduled|planned)$|^(?:cancel|drop|delete|remove|forget|clear|scrap|call off) (?:all |all the |all my |all of the |all of my |every )(?:scheduled |planned |delayed )(?:orders?|commands?|things|tasks)$|^(?:streich|streiche|lösch|lösche|vergiss|storniere) alles geplante$|^(?:streich|streiche|lösch|lösche|vergiss|storniere) alle geplanten (?:befehle|aufträge|sachen|aufgaben)$")
});
static CANCEL_NTH: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:cancel|drop|delete|remove|forget|scrap|call off) (?:the )?(?P<kind>scheduled |planned )?(?:order |command )?(?:number |nummer )?(?P<n>\d|one|two|three|four|five|first|second|third|fourth|fifth|1st|2nd|3rd|4th|5th|last)(?P<kind1> scheduled| planned)?(?: one| order| command)?$|^(?:streich|streiche|lösch|lösche|storniere) (?:den |die |das )?(?P<n2>ersten?|zweiten?|dritten?|vierten?|fünften?|letzten?|\d)(?P<kind2> geplanten?)?(?: befehl| auftrag)?$")
});
static CANCEL_ABOUT: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:cancel|drop|delete|remove|forget|scrap|call off) (?:the |my |that )?(?:scheduled|planned|delayed) (?P<what>.+)$|^(?:streich|streiche|lösch|lösche|vergiss|storniere) (?:den |die |das |meinen |meine |mein )?geplante[nrs]? (?P<was>.+)$")
});

/// "What is scheduled", "cancel everything scheduled", "cancel the second one", "cancel the
/// scheduled music". `s`: the fast path's normalised phrase.
pub fn command(s: &str) -> Option<Value> {
    if LIST.is_match(s) {
        return Some(json!({"action": "list"}));
    }
    if CANCEL_ALL.is_match(s) {
        return Some(json!({"action": "cancel", "which": "all"}));
    }
    // ("Cancel the shutdown", "leave the PC on": what is planned for the PC itself.)
    if crate::system_power::calls_off_plan(s) && waiting(|w| w.planned.iter().any(|p| p.power.is_some())) {
        return Some(json!({"action": "cancel", "which": "power"}));
    }
    if let Some(c) = CANCEL_NTH.captures(s) {
        // "The second one" is one of these only while their list is fresh in his mind (it
        // was just read out, or one was just put off); "the second scheduled order" always.
        let named = c.name("kind").or(c.name("kind1")).or(c.name("kind2")).is_some();
        if named || recently() {
            let n = c.name("n").or(c.name("n2"))?.as_str();
            return Some(match n {
                "last" | "letzte" | "letzten" => json!({"action": "cancel", "which": "last"}),
                "1" | "one" | "first" | "1st" | "erste" | "ersten" => json!({"action": "cancel", "number": 1}),
                "2" | "two" | "second" | "2nd" | "zweite" | "zweiten" => json!({"action": "cancel", "number": 2}),
                "3" | "three" | "third" | "3rd" | "dritte" | "dritten" => json!({"action": "cancel", "number": 3}),
                "4" | "four" | "fourth" | "4th" | "vierte" | "vierten" => json!({"action": "cancel", "number": 4}),
                "5" | "five" | "fifth" | "5th" | "fünfte" | "fünften" => json!({"action": "cancel", "number": 5}),
                other => json!({"action": "cancel", "number": other.parse::<u64>().ok()?}),
            });
        }
        return None;
    }
    let c = CANCEL_ABOUT.captures(s)?;
    let about = c.name("what").or(c.name("was"))?.as_str().trim();
    (!matches!(about, "order" | "orders" | "command" | "commands" | "one" | "befehl" | "auftrag")).then(|| json!({"action": "cancel", "about": about}))
}

// --------------------------------------------------------------------------- the store ----

#[derive(Debug, Clone, PartialEq)]
struct Planned {
    /// Its key in the kit's store: the moment it was put off, so the latest sorts last.
    key: String,
    due: DateTime<Local>,
    order: String,
    /// An order carried out for a while ("make the HUD red for an hour"): the way back that is
    /// due, and the interface as the order made it (`hold`).
    back: Option<Box<(crate::undo::Step, crate::interface::InterfaceSettings)>>,
    /// It is for the PC itself ("shut down the PC at 23:00").
    power: Option<crate::system_power::PowerAction>,
    /// What it waits for ("when your download is done"; `due` is ages away until then), and how
    /// many seconds after that it is due.
    once: Option<(String, i64)>,
}

impl Planned {
    /// When he begins with it: what ends what Sir does at the PC is announced a minute ahead.
    fn begins(&self) -> DateTime<Local> {
        if self.power.is_some_and(|action| action.is_announced()) { self.due - AHEAD } else { self.due }
    }

    /// What is due, as a list tells it.
    fn told(&self) -> String {
        if self.back.is_some() {
            format!("the end of \u{201C}{}\u{201D}", self.order)
        } else {
            self.order.clone()
        }
    }

    /// When it is due: "18:30", "when your download is done".
    fn when(&self, now: DateTime<Local>) -> String {
        match &self.once {
            Some((told, 0)) => told.clone(),
            Some((told, wait)) => format!("{} after that, {told}", span_words(*wait)),
            None => clock(self.due, now),
        }
    }

    /// "Play music at 18:30", "shut down the PC when your download is done".
    fn told_with_time(&self, now: DateTime<Local>) -> String {
        format!("{}{} {}", self.told(), if self.once.is_some() { "" } else { " at" }, self.when(now))
    }
}

/// What waits, as he holds it while he runs (the kit's store holds it across a restart).
struct Waiting {
    /// The orders that wait, the next one first.
    planned: Vec<Planned>,
    /// The one put off last (its key), and when: "cancel that" means it for a minute.
    last_set: Option<(String, Instant)>,
    /// When the list was last read out: "cancel the second one" means one of these for a while.
    listed: Option<Instant>,
    /// Orders whose moment has come (`happened`), and whether it was a song's end: then
    /// nothing is said before they are carried out.
    now: Vec<(String, bool)>,
}

/// The order for a time he put off last, while it waits: its key, its words and when it is due.
pub fn last_set() -> Option<(String, String, DateTime<Local>)> {
    waiting(|w| {
        let (key, _) = w.last_set.as_ref()?;
        w.planned.iter().find(|p| p.key == *key && p.once.is_none() && p.back.is_none()).map(|p| (p.key.clone(), p.order.clone(), p.due))
    })
}

#[cfg(not(test))]
static WAITING: Mutex<Waiting> = Mutex::new(Waiting { planned: Vec::new(), last_set: None, listed: None, now: Vec::new() });
#[cfg(test)]
thread_local! {
    /// (A test has what waits to itself: other tests ask the fast path about "cancel that"
    /// at the same time.)
    static WAITING: std::cell::RefCell<Waiting> = const { std::cell::RefCell::new(Waiting { planned: Vec::new(), last_set: None, listed: None, now: Vec::new() }) };
}

fn waiting<R>(f: impl FnOnce(&mut Waiting) -> R) -> R {
    #[cfg(not(test))]
    {
        f(&mut lock(&WAITING))
    }
    #[cfg(test)]
    {
        WAITING.with(|waiting| f(&mut waiting.borrow_mut()))
    }
}

const JUST_NOW: Duration = Duration::from_secs(60);

fn recently() -> bool {
    waiting(|w| w.listed.is_some_and(|at| at.elapsed() < Duration::from_secs(90)) || w.last_set.as_ref().is_some_and(|(_, at)| at.elapsed() < JUST_NOW))
}

/// What is planned, the next one first, as the lines beside the emblem show it: "18:30  Play
/// music", "shut down the PC when your download is done".
pub fn lines(most: usize) -> Vec<String> {
    waiting(|w| w.planned.iter().take(most).map(|p| if p.once.is_some() { p.told_with_time(p.due) } else { format!("{}  {}", p.due.format("%H:%M"), p.told()) }).collect())
}

#[cfg(test)]
fn planned() -> Vec<(DateTime<Local>, String)> {
    waiting(|w| w.planned.iter().map(|p| (p.due, p.told())).collect())
}

/// Reads what was put off before he was last closed (called once the kit knows its database;
/// a scripted session has none and starts with nothing planned). What fell due while he was
/// off is not carried out late: it is dropped, and he says so once, when the greeting is over.
/// The end of an order that was to last a while is made up for: then it is as it was.
pub fn load() {
    *UP_AT.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now() + Duration::from_secs(15));
    let (missed, kept) = load_at(Local::now());
    tell_late([missed_line(&missed), kept_line(&kept)]);
}

/// An end that fell due while he was off is carried out once all it may concern is up again (the recording it ends, the
/// mixer, his own window).
static UP_AT: Mutex<Option<Instant>> = Mutex::new(None);

/// Said once, when the greeting is over.
fn tell_late<const N: usize>(lines: [Option<String>; N]) {
    let lines: Vec<String> = lines.into_iter().flatten().collect();
    if !lines.is_empty() {
        let line = lines.join(" ");
        tracing::info!("[LATER] {line}");
        let _ = std::thread::Builder::new().name("jai-later-missed".into()).spawn(move || {
            std::thread::sleep(Duration::from_secs(25));
            crate::hud_notify::record(&line, false);
            crate::announcements::say(line);
        });
    }
}

/// Once `goes_on` has taken up what he looks out for: an order that waited for anything else is dropped and told, and
/// what was to last until then ends now.
pub fn watched_still() {
    let (kept, unwatched) = unwatched(Local::now());
    tell_late([kept_line(&kept), unwatched_line(&unwatched)]);
}

/// What nobody looks out for any more: the ends that are dropped with it (what they waited for, and the order; it stays
/// as it is), and the orders.
fn unwatched(now: DateTime<Local>) -> (Vec<(String, String)>, Vec<String>) {
    let (mut kept, mut orders) = (Vec::new(), Vec::new());
    waiting(|w| {
        let (gone, stay): (Vec<Planned>, Vec<Planned>) = w.planned.drain(..).partition(|p| p.once.is_some() && !crate::watch_and_tell::waits_for(&p.key));
        w.planned = stay;
        for mut p in gone {
            let (told, _) = p.once.take().unwrap_or_default();
            if p.back.as_ref().is_some_and(|back| back.0.may_come_late()) {
                p.due = now;
                w.planned.push(p);
                continue;
            }
            crate::kit::remove(KIND, &p.key);
            match p.back {
                Some(_) => kept.push((told, p.order)),
                None => orders.push(format!("\u{201C}{}\u{201D} {told}", p.order)),
            }
        }
        w.planned.sort_by_key(|p| p.due);
    });
    (kept, orders)
}

/// What is still ahead is kept, and so is what waits for something to happen (`watched_still`); what fell due meanwhile
/// is taken out of the store and returned (missed), and so is an end that would come too late (`Step::may_come_late`).
#[allow(clippy::type_complexity)]
fn load_at(now: DateTime<Local>) -> (Vec<(DateTime<Local>, String)>, Vec<(String, String)>) {
    let mut ahead: Vec<Planned> = Vec::new();
    let mut missed: Vec<(DateTime<Local>, String)> = Vec::new();
    let mut kept: Vec<(String, String)> = Vec::new();
    for (key, value, _) in crate::kit::list(KIND) {
        let order = value["order"].as_str().unwrap_or_default().to_string();
        let once = value["once"].as_str().map(|told| (told.to_string(), value["wait"].as_i64().unwrap_or(0)));
        let due = if once.is_some() { Some(now + Span::days(36_500)) } else { value["due_ms"].as_i64().and_then(|ms| Local.timestamp_millis_opt(ms).single()) };
        let Some(due) = due.filter(|_| !order.is_empty()) else {
            crate::kit::remove(KIND, &key);
            continue;
        };
        if value["back"] == true {
            let back = crate::undo::Step::of(&value["step"]).zip(serde_json::from_value(value["made"].clone()).ok());
            match back.filter(|(step, _)| now - due < Span::milliseconds(crate::goes_on::SHORT) || step.may_come_late()) {
                Some(back) => ahead.push(Planned { key, due, order, back: Some(Box::new(back)), power: None, once }),
                None => {
                    crate::kit::remove(KIND, &key);
                    kept.push((once.map_or_else(|| due.format("%H:%M").to_string(), |(told, _)| told), order));
                }
            }
        } else if due > now {
            let power = crate::system_power::power_request(&order);
            ahead.push(Planned { key, due, order, back: None, power, once });
        } else {
            crate::kit::remove(KIND, &key);
            missed.push((due, order));
        }
    }
    ahead.sort_by_key(|p| p.due);
    missed.sort_by_key(|(due, _)| *due);
    kept.sort();
    waiting(|w| w.planned = ahead);
    (missed, kept)
}

/// What he says of the orders whose moment nobody watches for after a restart.
fn unwatched_line(orders: &[String]) -> Option<String> {
    (!orders.is_empty()).then(|| format!("Since I was restarted, Sir, I no longer wait to do this: {}.", orders.join("; ")))
}

/// What he says of the orders whose end a restart dropped: they stay as they are.
fn kept_line(kept: &[(String, String)]) -> Option<String> {
    let told = |(ends, order): &(String, String)| format!("\u{201C}{order}\u{201D} ({ends})");
    match kept {
        [] => None,
        [one] => Some(format!("Since I was restarted, Sir, the end of {} is dropped: it stays as it is.", told(one))),
        many => Some(format!("Since I was restarted, Sir, the ends of {} are dropped: they stay as they are.", many.iter().map(told).collect::<Vec<_>>().join(", "))),
    }
}

/// What he says of the orders that fell due while he was off.
fn missed_line(missed: &[(DateTime<Local>, String)]) -> Option<String> {
    let told = |(due, order): &(DateTime<Local>, String)| format!("\u{201C}{}\u{201D} at {}", order, due.format("%H:%M"));
    match missed {
        [] => None,
        [one] => Some(format!("While I was off, Sir, an order of yours fell due and was not carried out: {}.", told(one))),
        many => {
            let (last, rest) = many.split_last()?;
            // (More than three are counted, not read out.)
            if many.len() > 3 {
                return Some(format!("While I was off, Sir, {} orders of yours fell due and were not carried out; the first was {}.", many.len(), told(&many[0])));
            }
            Some(format!("While I was off, Sir, {} orders of yours fell due and were not carried out: {}, and {}.", many.len(), rest.iter().map(told).collect::<Vec<_>>().join(", "), told(last)))
        }
    }
}

/// The orders that are due now, in the order they fall due: taken out of the store, to be
/// carried out as if Sir had just said them (`Jai::run_put_off`). Those that fell due while the
/// PC slept are not carried out late, as those of a restart are not: what he says of them.
/// What shuts the PC down, restarts it or puts it to sleep comes a minute early (`begins`).
pub fn fall_due(now: DateTime<Local>) -> (Vec<(DateTime<Local>, String)>, Option<String>) {
    let (missed, due): (Vec<_>, Vec<_>) = take_due(now, false).into_iter().map(|p| (p.due, p.order)).partition(|(due, _)| now - *due > Span::minutes(5));
    (due, missed_line(&missed))
}

/// The orders whose time is over ("make the HUD red for an hour"): each with its way back and
/// the interface as it made it, to be carried out (`ToolContext::take_back`).
pub fn backs_due(now: DateTime<Local>) -> Vec<(String, crate::undo::Step, crate::interface::InterfaceSettings)> {
    if UP_AT.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|at| Instant::now() < at) {
        return Vec::new();
    }
    take_due(now, true)
        .into_iter()
        .filter_map(|p| {
            let (step, made) = *p.back?;
            Some((p.order, step, made))
        })
        .collect()
}

/// What is due now of the orders (`backs`: false) or of the ends of orders (true): taken out.
fn take_due(now: DateTime<Local>, backs: bool) -> Vec<Planned> {
    let due: Vec<Planned> = waiting(|w| {
        if w.planned.first().is_none_or(|next| next.due - AHEAD > now) {
            return Vec::new();
        }
        let (due, ahead): (Vec<Planned>, Vec<Planned>) = w.planned.drain(..).partition(|p| p.back.is_some() == backs && p.begins() <= now);
        w.planned = ahead;
        // ("Volume 20 for ten minutes", then "volume 50 for an hour": that one's end goes back to before both, also where
        // both are over by now.)
        let mut due = due;
        for at in 0..due.len() {
            let (over, after) = due.split_at_mut(at + 1);
            let over = &over[at];
            for p in after.iter_mut().chain(w.planned.iter_mut()).filter(|p| p.key > over.key) {
                let changed = p.back.as_mut().zip(over.back.as_ref()).is_some_and(|(mine, over)| mine.0.outlives(&over.0, &over.1));
                if changed {
                    let _ = store_end(p);
                }
            }
        }
        due
    });
    if due.is_empty() {
        return Vec::new();
    }
    for p in &due {
        crate::kit::remove(KIND, &p.key);
    }
    show_again();
    due
}

/// Whether an order that falls due may be carried out in this session. In a scripted session
/// only a silent one runs it, where every tool that reaches outside J.A.I. is noted and left
/// undone (`tools::stays_inside`); any other test session leaves it alone, as it leaves the
/// rules alone.
pub fn may_run_here() -> bool {
    !crate::platform::in_test_session() || crate::tools::silent_session()
}

/// Whether an order is carried out without a word (a badge is all its answer: "pause",
/// "close the board"): when one of these falls due he says a short word first, so that what
/// happens is no surprise.
pub fn runs_without_a_word(order: &str) -> bool {
    matches!(crate::brain::fast_as_said(order), Some(Fast::Intent(Intent::Silent(_) | Intent::Stop)))
}

// ---------------------------------------------------------------------------- the tool ----

/// "one minute", "10 minutes", "90 seconds", "an hour and a half", "2 hours and 10 minutes".
fn span_words(secs: i64) -> String {
    let unit = |n: i64, one: &str| if n == 1 { format!("one {one}") } else { format!("{n} {one}s") };
    match (secs / 3600, secs % 3600 / 60, secs % 60) {
        (0, 0, s) => unit(s, "second"),
        (0, m, 0) => unit(m, "minute"),
        (0, 1, _) => format!("{secs} seconds"),
        (0, m, s) => format!("{} and {}", unit(m, "minute"), unit(s, "second")),
        (h, 0, _) => unit(h, "hour"),
        (1, 30, _) => "an hour and a half".to_string(),
        (h, 30, _) => format!("{h} and a half hours"),
        (h, m, _) => format!("{} and {}", unit(h, "hour"), unit(m, "minute")),
    }
}

/// "18:30", "18:30 tomorrow", "07:00 on Friday", "20:00 on the 31st of December": a time of day as
/// it is told from `now`.
pub(crate) fn clock(due: DateTime<Local>, now: DateTime<Local>) -> String {
    match (due.date_naive() - now.date_naive()).num_days() {
        0 => due.format("%H:%M").to_string(),
        1 if due.time() == NaiveTime::MIN => "midnight".into(),
        1 if crate::pim::is_tomorrow(due.date_naive(), now.naive_local()) => format!("{} tomorrow", due.format("%H:%M")),
        1..=6 => format!("{} on {}", due.format("%H:%M"), due.format("%A")),
        _ => format!("{} on {}", due.format("%H:%M"), crate::calc::spoken_date(due.date_naive(), now.date_naive())),
    }
}

fn list_text(planned: &[Planned], now: DateTime<Local>) -> String {
    let lines: Vec<String> = planned.iter().enumerate().map(|(k, p)| format!("{}.  {}  \u{00B7}  {}", k + 1, p.when(now), p.told())).collect();
    lines.join("\n")
}

/// The block on the board follows what waits, while it is up.
fn show_again() {
    if !crate::kit::text_is_up(BLOCK) {
        return;
    }
    let planned = waiting(|w| w.planned.clone());
    if planned.is_empty() {
        crate::kit::close_text(BLOCK);
    } else {
        crate::kit::show_text(BLOCK, "Planned // orders put off", &list_text(&planned, Local::now()), [480.0, 300.0]);
    }
}

pub fn run(args: &Value) -> Result<String, String> {
    run_at(args, Local::now())
}

/// The kit's door: an order to carry out for a while, its end brought forward, or the rest.
pub async fn run_tool(ctx: &crate::tools::ToolContext, args: &Value) -> Result<String, String> {
    match args["action"].as_str() {
        Some("for") if args["once"]["watch"] == "timer" => {
            let called = args["once"]["target"].as_str().unwrap_or("");
            let left = ctx.widgets.rings_in(called).or_else(|| crate::phone_link::rings_in(called)).ok_or("I see no such timer running, Sir.")?;
            hold(ctx, &json!({"action": "for", "order": args["order"], "for_s": left + 1})).await
        }
        Some("for") => hold(ctx, args).await,
        Some("back_now") => back_now(ctx).await,
        // ("Open Discord tomorrow morning": at what time?)
        Some("ask") => crate::missing::run(args),
        // ("When the timer is done": the time it rings is known.)
        Some("set") if args["once"]["watch"] == "timer" => {
            let called = args["once"]["target"].as_str().unwrap_or("");
            let left = ctx.widgets.rings_in(called).or_else(|| crate::phone_link::rings_in(called)).ok_or("I see no such timer running, Sir.")?;
            run(&json!({"action": "set", "order": args["order"], "in_s": left + 1 + args["in_s"].as_i64().unwrap_or(0)}))
        }
        Some("set") if args["once"].is_object() => wait_for(args, Local::now()).await,
        _ => run(args),
    }
}

/// "Make the HUD red for an hour": the order carried out now, and the way back from what it
/// changed (`undo::way_back`) kept for that order, to be carried out when the hour is over
/// (`backs_due`). It is not the one step "undo that" takes.
async fn hold(ctx: &crate::tools::ToolContext, args: &Value) -> Result<String, String> {
    use crate::watch_and_tell::{self as watch, Nothing};
    let order = args["order"].as_str().unwrap_or("").trim().to_string();
    let once = args["once"].is_object();
    let secs = args["for_s"].as_i64().filter(|secs| (1..=FARTHEST).contains(secs)).or(once.then_some(0)).ok_or("I did not catch for how long, Sir.")?;
    ASKING.with(|asking| asking.set(true));
    let read = reading(&order);
    ASKING.with(|asking| asking.set(false));
    let Reading::Call(tool, call) = read else { return Err(format!("I do not know how to \u{201C}{order}\u{201D}, Sir.")) };
    // (What the order offered instead of doing it, and Sir's yes to that: see below.)
    let call = args.get("call").filter(|call| call.is_object()).cloned().unwrap_or(call);
    if !crate::undo::has_way_back(&tool, &call) {
        return Err("That is nothing I could take back by myself, Sir.".to_string());
    }
    if waiting(|w| w.planned.len()) >= MOST {
        return Err(format!("{MOST} orders are waiting already, Sir, and that is as many as I keep."));
    }
    let until = if once {
        let of = |key: &str| args["once"][key].as_str().unwrap_or("").to_string();
        Some(watch::look(&of("watch"), &of("target")).await.map_err(|(Nothing::Already(line) | Nothing::No(line))| format!("{line}, Sir."))?)
    } else {
        None
    };
    let setting = tool == crate::pc_settings::TOOL;
    // (Plasma ends its do not disturb by itself, also when he is closed meanwhile.)
    let ends = Local::now() + Span::seconds(secs);
    let by_itself = !once && cfg!(target_os = "linux") && setting && call["id"] == "do_not_disturb" && call["value"] == "on";
    let call = if by_itself { json!({"action": "set", "id": "do_not_disturb", "value": ends.format("%Y,%-m,%-d,%-H,%-M,%-S").to_string(), "raw": true}) } else { call };
    let (before, since) = (ctx.snapshot(), std::time::Instant::now());
    let outcome = Box::pin(ctx.execute(&tool, &call)).await;
    if !outcome.success {
        return Err(outcome.output.trim_start_matches("Error: ").to_string());
    }
    if by_itself {
        crate::undo::keep(crate::undo::Step { done: "the notifications are back", interface: None, made: None, windows: Vec::new(), widgets: Vec::new(), calls: vec![(crate::pc_settings::TOOL, json!({"action": "set", "id": "do_not_disturb", "value": "off"}))] });
        return Ok(say(format!("Do not disturb is on until {}.", clock(ends, Local::now())), lasting(secs, ends, Local::now())));
    }
    let after = ctx.snapshot();
    // (Some keep their own step back, where they changed something: a setting of the desktop, his watching.)
    let back = crate::undo::way_back(&tool, &outcome.args, &outcome.output, &before, &after).or_else(|| crate::undo::take_within(since.elapsed()));
    let Some(mut step) = back else {
        // ("Shall I install it?": a yes is for the whole order, its end with it.)
        if let Some(offer) = ctx.focus.take_offer() {
            let offer = if offer.tool != tool { offer } else {
                let mut whole = args.clone();
                whole["call"] = offer.args;
                crate::focus::PendingOffer { tool: TOOL.into(), args: whole, terminate: None }
            };
            ctx.focus.note_offer(offer);
        }
        return Ok(outcome.output);
    };
    // (The mixer's own undo takes back its latest change, whatever it is by then: these levels.)
    for (tool, args) in &mut step.calls {
        if *tool == "control_audio_mixer" && args["action"] == "undo_last" {
            *args = json!({"action": "put_levels", "levels": crate::audio_mixer::last_levels()});
        }
    }
    let done = outcome.output.split("\nSpoken: ").next().unwrap_or("").trim().to_string();
    keep_back(&order, secs, until, step, after.interface, &done, Local::now())
}

/// "Shut down the PC when the download is done": the order is kept, and `watch_and_tell` looks
/// for what it waits for. Nothing is asked first, not for the PC's power either: that is
/// announced a minute before, with its way out (`Jai::announce_power`).
pub(crate) async fn wait_for(args: &Value, now: DateTime<Local>) -> Result<String, String> {
    use crate::watch_and_tell::{self as watch, Nothing};
    let order = args["order"].as_str().unwrap_or("").trim();
    if order.is_empty() {
        return Err("And what shall I do then, Sir?".to_string());
    }
    if waiting(|w| w.planned.len()) >= MOST {
        return Err(format!("{MOST} orders are waiting already, Sir, and that is as many as I keep."));
    }
    let of = |key: &str| args["once"][key].as_str().unwrap_or("").to_string();
    let found = match watch::look(&of("watch"), &of("target")).await {
        Ok(found) => found,
        // (It has happened already: a yes carries the order out. In German the question would
        // hold two languages; the PC's power has questions of its own.)
        Err(Nothing::Already(line)) if !crate::brain::looks_german(order) && !IT.is_match(order) && crate::system_power::power_request(order).is_none() => {
            let shall = format!("{line}, Sir. Shall I {}?", order.trim_end_matches('.'));
            return Ok(say(&shall, &shall));
        }
        Err(Nothing::Already(line) | Nothing::No(line)) => return Err(format!("{line}, Sir.")),
    };
    keep_until(order, args["in_s"].as_i64().unwrap_or(0), found, now)
}

/// Keeps an order until `found` has happened (and `wait` seconds more).
fn keep_until(order: &str, wait: i64, found: crate::watch_and_tell::Wait, now: DateTime<Local>) -> Result<String, String> {
    let clauses: Vec<String> = crate::compound_planner::clauses(order).into_iter().map(|(clause, _)| clause).collect();
    let order = match IT.captures(order).zip(found.it.as_ref()) {
        Some((c, it)) => format!("{} {it}", &c[1]),
        None if clauses.iter().any(|clause| IT.is_match(clause)) && found.it.is_some() => {
            let it = found.it.as_deref().unwrap_or_default();
            clauses.iter().map(|clause| IT.captures(clause).map_or(clause.clone(), |c| format!("{} {it}", &c[1]))).collect::<Vec<_>>().join(" and ")
        }
        None => order.to_string(),
    };
    let (key, told) = (crate::kit::stamp(), found.told.clone());
    let power = crate::system_power::power_request(&order);
    // (Kept before the watch begins: it may happen at once.)
    crate::kit::put(KIND, &key, &json!({"order": order, "once": told, "wait": wait}))?;
    let planned = Planned { key: key.clone(), due: now + Span::days(36_500), order: order.clone(), back: None, power, once: Some((told.clone(), wait)) };
    let when = planned.when(now);
    waiting(|w| {
        w.planned.push(planned);
        w.last_set = Some((key.clone(), Instant::now()));
    });
    if let Err(why) = crate::watch_and_tell::wait(found, &key) {
        called_off(&[key]);
        return Err(why);
    }
    tracing::info!("[LATER] '{order}' waits: {when}");
    show_again();
    let spoken = match power {
        Some(action) => format!("{}, your PC {}, Sir.", crate::watch_and_tell::capitalised(&when), action.deed()),
        None => format!("{}, Sir.", crate::watch_and_tell::capitalised(&when)),
    };
    Ok(say(format!("Planned {when}: {order}"), spoken))
}

/// What the orders of these keys waited for has happened. They are carried out now (`due_now`);
/// what ends what Sir does at the PC, and what is to come some time after, falls due like any
/// other planned order. `quiet`: a song has ended, and nothing is said over the next one.
pub fn happened(keys: &[String], quiet: bool, now: DateTime<Local>) {
    if keys.is_empty() {
        return;
    }
    let gone: Vec<Planned> = waiting(|w| {
        let mut gone = Vec::new();
        for key in keys {
            let Some(at) = w.planned.iter().position(|p| p.key == *key && p.once.is_some()) else { continue };
            let (told, wait) = w.planned[at].once.take().unwrap_or_default();
            if w.planned[at].back.is_some() {
                // (What was to last until then: `backs_due`.)
                w.planned[at].due = now;
            } else if wait == 0 && !w.planned[at].power.is_some_and(|action| action.is_announced()) {
                let p = w.planned.remove(at);
                w.now.push((crate::telephone::with_reason(&p.order, &told).unwrap_or_else(|| p.order.clone()), quiet));
                gone.push(p);
            } else {
                w.planned[at].due = now + AHEAD.max(Span::seconds(wait));
                // (From here on it is an order for a time, after a restart too.)
                let _ = crate::kit::put(KIND, key, &json!({"order": w.planned[at].order, "due_ms": w.planned[at].due.timestamp_millis()}));
            }
        }
        w.planned.sort_by_key(|p| p.due);
        gone
    });
    for p in &gone {
        crate::kit::remove(KIND, &p.key);
    }
    show_again();
}

/// The orders whose moment has come: taken, to be carried out (`Jai::run_put_off`).
pub fn due_now() -> Vec<(String, bool)> {
    waiting(|w| std::mem::take(&mut w.now))
}

/// What the orders of these keys waited for will not happen any more: they are dropped. Their
/// words. What was to last until then ends now.
pub fn called_off(keys: &[String]) -> Vec<String> {
    if keys.is_empty() {
        return Vec::new();
    }
    let gone: Vec<Planned> = waiting(|w| {
        let (gone, kept) = w.planned.drain(..).partition(|p| keys.contains(&p.key) && p.back.is_none());
        w.planned = kept;
        for p in w.planned.iter_mut().filter(|p| keys.contains(&p.key)) {
            (p.due, p.once) = (Local::now(), None);
        }
        w.planned.sort_by_key(|p| p.due);
        gone
    });
    for p in &gone {
        crate::kit::remove(KIND, &p.key);
        tracing::info!("[LATER] '{}' is dropped: it cannot happen any more", p.order);
    }
    show_again();
    gone.into_iter().map(|p| p.order).collect()
}

/// Writes the end of an order down, with its way back.
fn store_end(p: &Planned) -> Result<(), String> {
    let Some((step, made)) = p.back.as_deref() else { return Ok(()) };
    let mut stored = json!({"order": p.order, "back": true, "step": step.kept(), "made": made});
    match &p.once {
        Some((told, _)) => stored["once"] = json!(told),
        None => stored["due_ms"] = json!(p.due.timestamp_millis()),
    }
    crate::kit::put(KIND, &p.key, &stored)
}

/// Keeps the way back of an order carried out for `secs`, or until something has happened (`hold`).
fn keep_back(order: &str, secs: i64, until: Option<crate::watch_and_tell::Wait>, step: crate::undo::Step, made: crate::interface::InterfaceSettings, done: &str, now: DateTime<Local>) -> Result<String, String> {
    let due = now + if until.is_some() { Span::days(36_500) } else { Span::seconds(secs) };
    let (key, told) = (crate::kit::stamp(), until.as_ref().map(|until| until.told.clone()));
    // (What a recording ends in is a film.)
    let then = if step.calls.iter().any(|(tool, _)| *tool == crate::screen_recorder::TOOL) { "" } else { ": then it is as it was" };
    let planned = Planned { key: key.clone(), due, order: order.to_string(), back: Some(Box::new((step, made))), power: None, once: told.clone().map(|told| (told, 0)) };
    store_end(&planned)?;
    waiting(|w| {
        w.planned.push(planned);
        w.planned.sort_by_key(|p| p.due);
        w.last_set = Some((key.clone(), Instant::now()));
    });
    if let Some(Err(why)) = until.map(|until| crate::watch_and_tell::wait(until, &key)) {
        // (Nobody watches for its end: it stays as it is.)
        waiting(|w| w.planned.retain(|p| p.key != key));
        crate::kit::remove(KIND, &key);
        return Ok(say(format!("{done}\n{why}"), why));
    }
    show_again();
    let Some(told) = told else {
        tracing::info!("[LATER] '{order}' lasts until {}", due.format("%Y-%m-%d %H:%M:%S"));
        return Ok(say(format!("{done}\nUntil {}{then}.", clock(due, now)), lasting(secs, due, now)));
    };
    let until = told.trim_start_matches("when ").trim_start_matches("after ");
    tracing::info!("[LATER] '{order}' lasts until {until}");
    Ok(say(format!("{done}\nUntil {until}{then}."), format!("Until {until}, Sir.")))
}

/// "For one hour, Sir.", or for an order that was given its end: "Until 18:00, Sir."
fn lasting(secs: i64, due: DateTime<Local>, now: DateTime<Local>) -> String {
    if secs % 60 == 0 || secs < 600 { format!("For {}, Sir.", span_words(secs)) } else { format!("Until {}, Sir.", clock(due, now)) }
}

/// What an order of this tool was to end has ended by itself or by Sir's word: that end is planned no
/// longer, and nothing of it is left to undo.
pub fn ended(tool: &str) {
    let (gone, newest) = waiting(|w| {
        // ("Undo that" takes back the newest of them: `back_now`.)
        let newest = w.planned.iter().filter(|p| p.back.is_some()).map(|p| p.key.clone()).max();
        let (gone, kept): (Vec<Planned>, Vec<Planned>) = w.planned.drain(..).partition(|p| p.back.as_ref().is_some_and(|back| back.0.calls.iter().any(|(of, _)| *of == tool)));
        w.planned = kept;
        let newest = gone.iter().any(|p| Some(&p.key) == newest.as_ref());
        (gone, newest)
    });
    for p in &gone {
        crate::kit::remove(KIND, &p.key);
    }
    if !gone.is_empty() {
        show_again();
    }
    crate::undo::forget(|step| step.calls.iter().any(|(of, args)| *of == tool || *of == TOOL && args["action"] == "back_now" && newest));
}

/// "Undo that" right after an order carried out for a while: its way back now, and its end no
/// longer planned.
async fn back_now(ctx: &crate::tools::ToolContext) -> Result<String, String> {
    let last = waiting(|w| {
        let at = (0..w.planned.len()).filter(|at| w.planned[*at].back.is_some()).max_by(|a, b| w.planned[*a].key.cmp(&w.planned[*b].key))?;
        Some(w.planned.remove(at))
    });
    let Some(Planned { key, back: Some(back), .. }) = last else { return Err("Nothing of it is left to take back, Sir.".to_string()) };
    crate::kit::remove(KIND, &key);
    show_again();
    let (step, made) = *back;
    ctx.take_back(step, &made).await
}

fn run_at(args: &Value, now: DateTime<Local>) -> Result<String, String> {
    match args["action"].as_str().unwrap_or("list") {
        "set" => {
            let order = args["order"].as_str().unwrap_or("").trim();
            if order.is_empty() {
                return Err("And what shall I do then, Sir?".to_string());
            }
            let when = When::of_args(args).ok_or("I did not catch when, Sir.")?;
            let Some(due) = when.due(now) else { return Ok(say("That time is over.", "That time is already over, Sir.")) };
            // ("Make it nine": the one he has just put off goes for this one.)
            if let Some(old) = args["instead"].as_str() {
                waiting(|w| w.planned.retain(|p| p.key != old));
                crate::kit::remove(KIND, old);
            }
            if waiting(|w| w.planned.len()) >= MOST {
                return Err(format!("{MOST} orders are waiting already, Sir, and that is as many as I keep."));
            }
            let key = crate::kit::stamp();
            crate::kit::put(KIND, &key, &json!({"order": order, "due_ms": due.timestamp_millis()}))?;
            let power = crate::system_power::power_request(order);
            waiting(|w| {
                w.planned.push(Planned { key: key.clone(), due, order: order.to_string(), back: None, power, once: None });
                w.planned.sort_by_key(|p| p.due);
                w.last_set = Some((key, Instant::now()));
            });
            tracing::info!("[LATER] '{order}' is put off until {}", due.format("%Y-%m-%d %H:%M:%S"));
            show_again();
            let spoken = match when {
                When::In(secs) => format!("In {}, Sir.", span_words(secs)),
                When::At { .. } | When::On { .. } => format!("At {}, Sir.", clock(due, now)),
            };
            Ok(say(format!("Planned for {}: {order}", clock(due, now)), spoken))
        }
        "cancel" => {
            let (nothing_waits, gone): (bool, Vec<Planned>) = waiting(|w| {
                let planned = &w.planned;
                let gone: Vec<Planned> = if args["which"] == "all" {
                    planned.clone()
                } else if args["which"] == "power" {
                    planned.iter().filter(|p| p.power.is_some()).cloned().collect()
                } else if args["which"] == "last" {
                    // (The one put off last, not the one that is due last.)
                    planned.iter().max_by(|a, b| a.key.cmp(&b.key)).cloned().into_iter().collect()
                } else if let Some(n) = args["number"].as_u64() {
                    planned.get((n as usize).wrapping_sub(1)).cloned().into_iter().collect()
                } else {
                    const NO_WORDS: &[&str] = &["the", "my", "a", "an", "that", "this", "order", "orders", "one", "den", "die", "das", "der", "befehl", "auftrag"];
                    let about: Vec<String> = crate::ear::words(args["about"].as_str().unwrap_or("")).into_iter().filter(|w| !NO_WORDS.contains(&w.as_str())).collect();
                    planned.iter().filter(|p| !about.is_empty() && { let words = crate::ear::words(&p.order); about.iter().all(|a| words.contains(a)) }).cloned().collect()
                };
                let nothing_waits = planned.is_empty();
                w.planned.retain(|p| !gone.iter().any(|g| g.key == p.key));
                (nothing_waits, gone)
            });
            if nothing_waits {
                return Err("Nothing is scheduled, Sir.".to_string());
            }
            if gone.is_empty() {
                return Err("I have no such order waiting, Sir.".to_string());
            }
            for p in &gone {
                crate::kit::remove(KIND, &p.key);
            }
            crate::watch_and_tell::forget(&gone.iter().map(|p| p.key.clone()).collect::<Vec<_>>());
            show_again();
            tracing::info!("[LATER] Dropped: {}", gone.iter().map(|p| format!("'{}'", p.told())).collect::<Vec<_>>().join(", "));
            let told = |p: &Planned| p.told_with_time(now);
            Ok(match gone.as_slice() {
                [one] => say(format!("No longer planned: {}.", told(one)), format!("Cancelled, Sir: {}.", told(one))),
                many => say(format!("No longer planned: {}.", many.iter().map(told).collect::<Vec<_>>().join("; ")), if many.len() == 2 { "Both are cancelled, Sir.".to_string() } else { format!("All {} are cancelled, Sir.", many.len()) }),
            })
        }
        _ => {
            let planned = waiting(|w| w.planned.clone());
            // (Keeping the PC awake is planned too: until when it stays awake.)
            let awake = crate::keep_awake::told(now);
            if planned.is_empty() {
                return Ok(match awake {
                    Some(awake) => say(format!("Nothing is scheduled, but {awake}."), format!("Nothing is scheduled, Sir, but {awake}.")),
                    None => say("Nothing is scheduled.", "Nothing is scheduled, Sir."),
                });
            }
            waiting(|w| w.listed = Some(Instant::now()));
            let text = list_text(&planned, now);
            let told = |p: &Planned| p.told_with_time(now);
            let spoken = match planned.as_slice() {
                [one] => format!("One order, Sir: {}.", told(one)),
                [first, second] => format!("Two, Sir: {}, and {}.", told(first), told(second)),
                [first, second, third] => format!("Three, Sir: {}, {}, and {}.", told(first), told(second), told(third)),
                many => {
                    crate::kit::show_text(BLOCK, "Planned // orders put off", &text, [480.0, 300.0]);
                    format!("{} orders are waiting, Sir; the next is {}. They are on the board.", many.len(), told(&many[0]))
                }
            };
            Ok(match awake {
                Some(awake) => say(format!("{text}\n\nAnd {awake}."), format!("{spoken} And {awake}.")),
                None => say(text, spoken),
            })
        }
    }
}

#[cfg(test)]
pub(crate) fn forget_all() {
    waiting(|w| {
        w.planned.clear();
        w.last_set = None;
        w.listed = None;
        w.now.clear();
    });
    crate::kit::clear(KIND);
}

#[cfg(test)]
mod tests {
    #[test]
    fn when_may_stand_before_where() {
        for (said, at, told) in [
            ("Start the countdown at 11:50 pm on the TV", "23:50", "Start the countdown on the TV"),

            ("Zeig den Countdown um 23:50 Uhr auf dem Fernseher", "23:50", "Zeig den Countdown auf dem Fernseher"),

            ("Show the fireworks at midnight on the TV", "00:00", "Show the fireworks on the TV"),
        ] {
            let args = crate::phrasings::route(said).unwrap_or_default().1;
            assert_eq!((args["at"].as_str(), args["order"].as_str()), (Some(at), Some(told)), "{said}");
        }
        for said in ["Play two minutes to midnight on the TV", "Play the day after tomorrow on the TV", "Play Rock Around the Clock on the TV", "Put the volume at 20 on the TV", "Write dinner at eight on the TV", "Put a sign that says dinner at eight on the TV", "Put welcome, dinner at eight on the TV", "Start the countdown on the TV"] {
            assert_eq!(order(said), None, "{said}");
        }
    }

    #[test]
    fn what_the_model_tells_waits_for_its_time() {
        for (said, told) in [("In ten minutes tell me about black holes", "tell me about black holes"), ("Give me a riddle in ten minutes", "Give me a riddle"), ("Tell me a joke in ten minutes", "Tell me a joke"), ("In zehn Minuten erzähl mir etwas über Rom", "erzähl mir etwas über Rom")] {
            let args = order(said).unwrap_or_default();
            assert_eq!((&args["in_s"], args["order"].as_str()), (&json!(600), Some(told)), "{said}");
        }
        for said in ["Tomorrow, tell me what I have", "Explain black holes in two minutes", "Tell me about black holes in ten minutes", "Give me a riddle"] {
            assert_eq!(order(said), None, "{said}");
        }
    }

    #[test]
    fn a_day_in_front_of_a_question_is_its_day_and_a_time_between_is_the_orders() {
        let route = |said: &str| crate::phrasings::route(said).unwrap_or_default();
        for said in ["Tomorrow, tell me what I have", "On Friday tell me what I have", "Tomorrow tell me my first lesson"] {
            assert_eq!(super::hourless(said), None, "{said}");
        }
        for said in ["On Friday tell me a joke", "Every morning tell me the news", "Tomorrow morning tell me the news"] {
            assert_eq!((route(said).0.as_str(), &route(said).1["action"]), (TOOL, &json!("ask")), "{said}");
        }
        for (said, meant) in [("Text Max in ten minutes that I'm late", "Text Max that I'm late"), ("Schreib Max in zehn Minuten, dass ich losfahre", "Schreib Max dass ich losfahre")] {
            assert_eq!((&order(said).unwrap_or_default()["in_s"], order(said).unwrap_or_default()["order"].as_str()), (&json!(600), Some(meant)), "{said}");
        }
        assert_eq!(route("Text Max at eight that I'm on my way").1["order"], "Text Max that I'm on my way");
        assert_eq!(route("Text Max that I'll be there in ten minutes").0, "send_whatsapp_message");
        assert_eq!(route("Tell me in ten minutes that dinner is ready").0, "reminders");
    }

    #[test]
    fn until_he_is_back_is_waited_for() {
        for said in ["Mute me until I'm back", "Deafen me until I come back", "Stell Discord stumm, bis ich wieder da bin"] {
            let args = order(said).unwrap_or_default();
            assert_eq!((&args["action"], &args["once"]["watch"]), (&json!("for"), &json!("back")), "{said}: {args}");
        }
    }

    #[test]
    fn an_order_from_one_time_to_another_begins_then_and_ends_then() {
        let plain = |said: &str| super::from_then_to(said);
        for (said, meant) in [
            ("Turn on do not disturb from eight to ten.", "at eight Turn on do not disturb until ten"),
            ("Turn on do not disturb tomorrow from eight to ten", "tomorrow at eight Turn on do not disturb until ten"),
            ("Turn on do not disturb every day from 8 to 10 pm", "every day at 8 pm Turn on do not disturb until 10 pm"),
            ("Turn on do not disturb from 11 to 1 pm", "at 11 am Turn on do not disturb until 1 pm"),
            ("From eight to ten, turn on do not disturb", "at eight turn on do not disturb until ten"),
            ("Turn on do not disturb from now to ten", "Turn on do not disturb until ten"),
            ("Block YouTube tomorrow from four to six", "tomorrow at four Block YouTube until six"),
            ("Keep the PC awake from nine to eleven", "at nine Keep the PC awake until eleven"),
            ("Schalte nicht stören von acht bis zehn ein", "um acht Schalte nicht stören ein bis zehn"),
            ("Mute Discord tomorrow from four to six", "tomorrow at four Mute Discord until six"),
            ("Turn on night light from ten", "at ten Turn on night light"),
            ("Turn on night light every evening from ten on", "every evening at ten Turn on night light"),
            ("Ab zehn Uhr nicht stören", "um zehn Uhr nicht stören"),
        ] {
            assert_eq!(plain(said).as_deref(), Some(meant), "{said}");
        }
        for said in ["I'm at school from eight to one", "Turn the volume up from ten to twenty", "Count from one to ten", "Add an event tomorrow from four to six", "What's on from eight to ten?", "Show me trains from Musterstadt to Musterdorf", "From now on call me Max", "Close Discord after ten", "Play music from ten"] {
            assert_eq!(plain(said), None, "{said}");
        }
        let later = |said: &str| super::order(said).map(|args| (args["action"].clone(), args["order"].clone()));
        for (said, then) in [("At four mute Discord until six", "mute Discord until six"), ("Tomorrow at two be quiet until three", "be quiet until three"), ("At eight, do not disturb until ten", "do not disturb until ten")] {
            assert_eq!(later(said), Some((json!("set"), json!(then))), "{said}");
        }
    }

    #[test]
    fn a_time_behind_a_name_is_a_time() {
        let _one = crate::kit::test_lock();
        for (said, order, wait) in [
            ("Close everything except Discord in ten minutes", "Close everything except Discord", 600),
            ("Call Max on my phone in ten minutes", "Call Max on my phone", 600),
            ("In ten minutes turn on Max's computer", "turn on Max's computer", 600),
            ("In ten minutes clip that", "clip that", 600),
            ("Turn on Max's computer in ten minutes", "Turn on Max's computer", 600),
        ] {
            let args = super::route(said).unwrap_or_else(|| panic!("{said}"));
            assert_eq!((args["order"].as_str(), args["in_s"].as_i64()), (Some(order), Some(wait)), "{said}: {args}");
        }
        // ("Clip the last ten minutes" has none, and what ends after this video is the last order alone.)
        for said in ["Clip the last ten minutes", "Open Discord, then stop YouTube after this video", "Open the mixer and stop YouTube after this video"] {
            assert!(super::route(said).is_none(), "{said}: {:?}", super::route(said));
        }
    }

    #[test]
    fn the_sun_tells_the_time_too() {
        let order = |said: &str| super::order(said).map(|a| (a["action"].as_str().unwrap_or("").to_string(), a["order"].as_str().unwrap_or("").to_string(), a["at"].as_str().unwrap_or("").to_string()));
        for (said, what, at) in [
            ("Turn on night light at sunset.", "Turn on night light", "16:30"),
            ("Turn on night light when it gets dark.", "Turn on night light", "16:30"),
            ("Turn off night light at sunrise.", "Turn off night light", "07:45"),
            ("Schalte bei Sonnenuntergang das Nachtlicht ein.", "Schalte das Nachtlicht ein", "16:30"),
        ] {
            assert_eq!(order(said), Some(("set".to_string(), what.to_string(), at.to_string())), "{said}");
        }
        assert_eq!(order("Do not disturb until sunset.").map(|a| a.0), Some("for".to_string()));
        // The German end in the middle, and the night's hours.
        for (said, what, secs) in [("Sei eine Stunde still.", "mute yourself", 3600), ("Sei fünf Minuten still", "mute yourself", 300), ("Lass mich eine halbe Stunde lang in Ruhe.", "Lass mich in Ruhe", 1800), ("Stör mich fünfzehn Minuten nicht", "Stör mich nicht", 900)] {
            assert_eq!(super::order(said).map(|a| (a["order"].as_str().unwrap_or("").to_string(), a["for_s"].as_i64())), Some((what.to_string(), Some(secs))), "{said}");
        }
        for (words, hour) in [("until ten at night", 22), ("bis elf uhr nachts", 23)] {
            assert_eq!(super::until(words, Local::now()).map(|end| chrono::Timelike::hour(&end)), Some(hour), "{words}");
        }
        for (words, told) in [("until next year", true), ("until the new year", true), ("bis zum neuen jahr", true), ("until new years eve", false), ("until next year's exam", false)] {
            let end = super::until(words, Local::now()).filter(|end| (chrono::Datelike::ordinal(end), chrono::Timelike::hour(end)) == (1, 0));
            assert_eq!(end.is_some(), told, "{words}");
        }
        for (said, meant) in [
            ("Turn the music off five minutes before midnight.", "Turn the music off at 23:55."),
            ("Turn the music off twenty five minutes before midnight.", "Turn the music off at 23:35."),
            ("Start the playlist half a minute before midnight", "Start the playlist at 23:59"),
            ("Start the playlist half one minute before midnight", "Start the playlist at 23:59"),
            ("Play Two Minutes to Midnight", ""),
            ("Play the news two minutes before eight pm", "Play the news at 19:58"),
            ("Turn the TV off 10 minutes after midnight", "Turn the TV off at 00:10"),
            ("Start the playlist ten minutes before one", "Start the playlist at 12:50"),
            ("Pause the music five minutes before eight pm", "Pause the music at 19:55"),
            ("Pause the music five minutes before eight am, please.", "Pause the music at 07:55 am, please."),
            ("Mach die Musik fünf Minuten vor acht aus", ""),
            ("Mach die Musik aus zehn Minuten nach acht", "Mach die Musik aus um 8:10"),
            ("Remind me five minutes before the film", ""),
            ("Set a timer for ten minutes", ""),
        ] {
            assert_eq!(super::beside_an_hour(said).unwrap_or_default(), meant, "{said}");
        }
        assert_eq!(order("Turn the music off five minutes before midnight."), Some(("set".to_string(), "Turn the music off".to_string(), "23:55".to_string())));
        assert_eq!(order("Wish everyone a happy new year at midnight.").map(|a| (a.0, a.1, a.2)), Some(("set".to_string(), "Wish everyone a happy new year".to_string(), "00:00".to_string())));
        // What stands behind its time may be told, not ordered; the full stop of "p.m." ends no sentence.
        for told in ["At six I have an appointment.", "Um sechs habe ich einen Termin.", "At half past six I have an appointment and it takes 45 minutes. When is it over?"] {
            assert_eq!(super::order(told), None, "{told}");
        }
        assert_eq!(order("Can you pause the music at 5 p.m. today?").map(|a| (a.0, a.1)), Some(("set".to_string(), "Can you pause the music".to_string())));
        for other in ["When is sunset?", "Show me pictures of a sunset at the sea.", "Is it dark outside?", "Play Sunrise Avenue.", "Turn the light on when I come home.", "Play When the Sun Goes Down.", "Play Killed by Dawn.", "Play Before Sunset.", "Put on From Dusk Till Dawn."] {
            assert_eq!(super::by_the_sun(other), None, "{other}");
        }
        for music in ["Play some music at sunset.", "Play music when the sun goes down.", "Play Metallica at sunset.", "Put on the night light when it gets dark.", "Play something calm before sunset."] {
            assert!(super::by_the_sun(music).is_some_and(|said| said.ends_with("16:30.")), "{music}");
        }
        assert_eq!(super::by_the_sun("Spiele Jazz, bis es dunkel wird.").as_deref(), Some("Spiele Jazz, bis 16:30."));
    }

    use super::*;
    use chrono::Timelike;

    fn at(hour: u32, minute: u32) -> DateTime<Local> {
        Local.with_ymd_and_hms(2026, 11, 13, hour, minute, 0).single().expect("a time of that day")
    }

    fn put_off(said: &str) -> Option<(String, When)> {
        clause(said).map(|c| (c.rest, c.when))
    }

    /// This time of the named day that comes next.
    fn on(day: &str, hour: u32, minute: u32) -> When {
        let now = Local::now();
        let dated = day.contains(|c: char| c.is_ascii_digit());
        let day = crate::pim::parse_day(day, now.date_naive()).expect("a day");
        // (A date that is over stays over.)
        let over = !dated && day == now.date_naive() && NaiveTime::from_hms_opt(hour, minute, 0).expect("a time") <= now.time();
        When::On { day: if over { day + Span::days(7) } else { day }, hour, minute }
    }

    #[test]
    fn an_order_for_a_day_without_its_hour_is_asked_about() {
        let _dock = crate::hud_dock::test_lock();
        let _kit = crate::kit::test_lock();
        forget_all();
        // For a day, and no hour: he is asked for it, and the answer completes the order.
        for (said, question, answer, order, when) in [
            ("Open Discord tomorrow morning", "At what time tomorrow morning, Sir?", "at eight", "Open Discord", When::At { hour: 8, minute: 0, either: false, tomorrow: true }),
            ("play music on Sunday, please", "At what time on Sunday, Sir?", "half past seven", "play music", on("sunday", 7, 30)),
            ("Close Discord tonight.", "At what time tonight, Sir?", "at nine", "Close Discord", When::At { hour: 21, minute: 0, either: false, tomorrow: false }),
            ("open the mixer later", "When, Sir?", "in ten minutes", "open the mixer", When::In(600)),
            ("open the mixer later", "When, Sir?", "at half past nine", "open the mixer", When::At { hour: 9, minute: 30, either: true, tomorrow: false }),
            ("spiel morgen Musik", "At what time, Sir?", "um acht", "spiel Musik", When::At { hour: 8, minute: 0, either: false, tomorrow: true }),
            ("Öffne Discord morgen früh", "At what time, Sir?", "um acht", "Öffne Discord", When::At { hour: 8, minute: 0, either: false, tomorrow: true }),
            ("schließ Discord heute Abend", "At what time, Sir?", "um neun", "schließ Discord", When::At { hour: 21, minute: 0, either: false, tomorrow: false }),
        ] {
            let asked = hourless(said).unwrap_or_else(|| panic!("{said}"));
            assert_eq!(asked["question"], question, "{said}");
            let whole = crate::missing::completed(&asked, answer).unwrap_or_else(|| panic!("{said} – {answer}"));
            assert_eq!(put_off(&whole), Some((order.to_string(), when)), "{whole}");
        }
        // What names no hour completes nothing. ("Skip" locked the PC at once.)
        for said in ["Lock the screen this evening", "shut down the PC tonight", "put the PC to sleep later", "Open Discord tomorrow morning", "play music every Monday"] {
            let asked = hourless(said).unwrap_or_else(|| panic!("{said}"));
            for other in ["skip", "Skip that song", "hello", "okay", "yes", "the second one", "I don't know", "what?", "thanks"] {
                assert_eq!(crate::missing::completed(&asked, other), None, "{said} – {other}");
            }
            assert!(crate::missing::completed(&asked, "at nine").is_some(), "{said}");
        }
        // What he only tells is no order to be put off.
        for said in ["I have a dentist appointment on Friday at three", "I have a dentist appointment tomorrow", "I have an exam today at ten", "my appointment is on Friday at three", "we have football practice tonight at six"] {
            assert_eq!((order(said), hourless(said)), (None, None), "{said}");
        }
        for said in ["play music every Monday", "Lock the PC every night", "Every night lock the PC", "Shut down the PC every evening"] {
            assert_eq!(hourless(said).map(|asked| asked["tool"].clone()), Some(json!("whenever_rule")), "{said}");
            assert_eq!(crate::system_power::power_request(said), None, "{said}");
        }
        assert_eq!(crate::system_power::power_request("Lock the PC every hour"), None);
        for said in ["Moon phase tonight", "golden hour tomorrow", "Mondphase heute Nacht", "every Monday at 8 pm play music", "will I need to wear a jacket next Wednesday", "open my calendar tomorrow", "play Blue Monday", "play tomorrow", "see you tomorrow", "show me the weather tomorrow", "remind me tomorrow to call Max", "add a party on Friday", "what's on TV tonight", "maybe later", "I'll be back later", "let's play tomorrow", "open Discord"] {
            assert_eq!(hourless(said), None, "{said}");
        }
    }

    #[test]
    fn a_dates_hour_that_is_over_moves_to_no_other_day() {
        let today = Local::now().date_naive();
        let Some((When::On { day, .. }, _)) = when_of(&format!("on {} at midnight", today.format("%B %-d")).to_lowercase()) else { panic!("a date") };
        assert_eq!((day, When::On { day, hour: 0, minute: 0 }.due(Local::now())), (today, None));
    }

    #[test]
    fn a_time_clause_is_read_first_last_and_in_german_after_the_verb() {
        let face = |hour, minute| When::At { hour, minute, either: true, tomorrow: false };
        let sure = |hour, minute| When::At { hour, minute, either: false, tomorrow: false };
        for (said, order, when) in [
            ("Play music in one minute.", "Play music", When::In(60)),
            ("close the board at 18:30", "close the board", sure(18, 30)),
            ("In ten minutes show the briefing", "show the briefing", When::In(600)),
            ("In ten minutes, show the briefing.", "show the briefing", When::In(600)),
            ("JAI, play music in one minute, please", "play music", When::In(60)),
            ("open the mixer in half an hour", "open the mixer", When::In(1800)),
            ("open the mixer in 90 seconds", "open the mixer", When::In(90)),
            ("open the mixer in an hour and a half", "open the mixer", When::In(5400)),
            ("open the mixer in two and a half hours", "open the mixer", When::In(9000)),
            ("open the mixer in 2 hours and 10 minutes", "open the mixer", When::In(7800)),
            ("open the mixer in a quarter of an hour", "open the mixer", When::In(900)),
            ("close the board at half past six", "close the board", face(6, 30)),
            ("close the board at quarter to seven", "close the board", face(6, 45)),
            ("close the board at ten past six", "close the board", face(6, 10)),
            ("close the board at 7 pm", "close the board", sure(19, 0)),
            ("close the board at 7 p.m.", "close the board", sure(19, 0)),
            ("close the board at 7:15 am", "close the board", sure(7, 15)),
            ("close the board at six thirty", "close the board", face(6, 30)),
            ("close the board at 6 o'clock", "close the board", face(6, 0)),
            ("close the board at noon", "close the board", sure(12, 0)),
            ("close the board at midnight", "close the board", sure(0, 0)),
            ("Tonight at 8 play music", "play music", sure(20, 0)),
            ("play music at 8 tonight", "play music", sure(20, 0)),
            ("close the board at 1 tonight", "close the board", sure(1, 0)),
            ("close the board tonight at 2 am", "close the board", sure(2, 0)),
            ("close the board at half past twelve tonight", "close the board", sure(0, 30)),
            ("Schließ das Board heute Nacht um 2", "Schließ das Board", sure(2, 0)),
            ("Schließ das Board heute Nacht um 11", "Schließ das Board", sure(23, 0)),
            ("play music at 07:30", "play music", sure(7, 30)),
            ("play music tomorrow at 7", "play music", When::At { hour: 7, minute: 0, either: false, tomorrow: true }),
            ("play music tomorrow at 3", "play music", When::At { hour: 15, minute: 0, either: false, tomorrow: true }),
            ("play music on Friday at five", "play music", on("friday", 17, 0)),
            ("Schließ Discord am Sonnabend um 20 Uhr", "Schließ Discord", on("saturday", 20, 0)),
            ("open Discord on monitor 2 in 10 minutes", "open Discord on monitor 2", When::In(600)),
            ("play my Daily Mix in 10 minutes", "play my Daily Mix", When::In(600)),
            ("play Back in Black in 10 minutes", "play Back in Black", When::In(600)),
            // German: first, last, after the verb, before the part of the verb that stands last.
            ("Spiel in einer Minute Musik.", "Spiel Musik", When::In(60)),
            ("Um 18:30 zeig mir das Briefing", "zeig mir das Briefing", sure(18, 30)),
            ("Zeig mir um 18:30 das Briefing", "Zeig mir das Briefing", sure(18, 30)),
            ("spiel Musik in zehn Minuten", "spiel Musik", When::In(600)),
            ("schließ das Board in einer halben Stunde", "schließ das Board", When::In(1800)),
            ("mach den Mixer in 10 Minuten zu", "mach den Mixer zu", When::In(600)),
            ("öffne den Mixer in anderthalb Stunden", "öffne den Mixer", When::In(5400)),
            ("schließ das Board um halb sieben", "schließ das Board", face(6, 30)),
            ("schließ das Board um viertel nach sechs", "schließ das Board", face(6, 15)),
            ("schließ das Board um 18 Uhr 30", "schließ das Board", sure(18, 30)),
            ("spiel heute Abend um 8 Musik", "spiel Musik", sure(20, 0)),
            ("spiel Musik um 8 heute Abend", "spiel Musik", sure(20, 0)),
            ("spiel morgen früh um 7 Musik", "spiel Musik", When::At { hour: 7, minute: 0, either: false, tomorrow: true }),
        ] {
            assert_eq!(put_off(said), Some((order.to_string(), when)), "{said}");
        }
        // A day that is named, before the time or behind it.
        for (said, order, when) in [
            ("Close Discord on Sunday at 8 pm", "Close Discord", on("sunday", 20, 0)),
            ("close Discord at 8 pm on Sunday", "close Discord", on("sunday", 20, 0)),
            ("play music next Monday at 7", "play music", on("next monday", 7, 0)),
            ("On Saturday evening at half past six open the mixer", "open the mixer", on("saturday", 18, 30)),
            ("play music on December 31st at 8 pm", "play music", on("december 31st", 20, 0)),
            ("play music on the 31st of December at 20:00", "play music", on("december 31st", 20, 0)),
            ("Schließ Discord am Sonntag um 20 Uhr", "Schließ Discord", on("sunday", 20, 0)),
            ("spiel am Montag um acht Musik", "spiel Musik", on("monday", 8, 0)),
            ("spiel Musik am 31. Dezember um 20 Uhr", "spiel Musik", on("december 31st", 20, 0)),
            ("mach am Freitagabend um 9 den Mixer zu", "mach den Mixer zu", on("friday", 21, 0)),
        ] {
            assert_eq!(put_off(said), Some((order.to_string(), when)), "{said}");
            assert_eq!(When::of_args(&when.args(order)), Some(when), "{said}");
        }
        assert_eq!(clock(at(20, 0) + Span::days(9), at(18, 2)).split(" on ").next(), Some("20:00"), "a day farther than a week is told by its date");
        // A day he can't tell, or one that comes again and again, is never taken for today.
        for said in ["play music every Monday at 8 pm", "play music at 8 pm every day", "play music on Mondays at 8", "close Discord on weekdays at 8 pm", "open the mixer on the last Friday of May at 8", "spiel jeden Montag um acht Musik"] {
            assert_eq!(put_off(said), None, "{said}");
        }
        // No clause: no time at all, a span that is no delay, two times, a time and nothing else.
        for said in [
            "play music",
            "play In the End",
            "set a timer for 5 minutes",
            "play music for ten minutes",
            "open the mixer in a new window",
            "what is the weather in Berlin",
            "in ten minutes",
            "at 18:30",
            "in ten minutes play music in one minute",
            "play music at 25:00",
            "set the brightness at 40",
            "play music in one",
            "play music in 10 minutes and 2 hours",
            "play in one minute some music",
            "I will be back in ten minutes, wait for me then",
        ] {
            assert_eq!(put_off(said), None, "{said}");
        }
        // The clause's own words, as they are looked for in what a rule took for a name.
        assert_eq!(clause("close the board at 18:30").map(|c| c.words), Some(vec!["at".to_string(), "18".to_string(), "30".to_string()]));
        assert!(clause("In ten minutes show the briefing").is_some_and(|c| c.leads) && clause("show the briefing in ten minutes").is_some_and(|c| !c.leads));
    }

    #[test]
    fn a_time_without_its_half_of_the_day_is_the_next_time_the_clock_shows_it() {
        let due = |when: When, now| when.due(now).map(|d| (d.date_naive() == at(0, 0).date_naive(), d.hour(), d.minute()));
        let half_past_six = When::At { hour: 6, minute: 30, either: true, tomorrow: false };
        assert_eq!(due(half_past_six, at(18, 2)), Some((true, 18, 30)), "said at two minutes past six in the evening");
        assert_eq!(due(half_past_six, at(5, 0)), Some((true, 6, 30)));
        assert_eq!(due(half_past_six, at(19, 0)), Some((false, 6, 30)), "both have passed: tomorrow morning");
        let seven_pm = When::At { hour: 19, minute: 0, either: false, tomorrow: false };
        assert_eq!(due(seven_pm, at(18, 2)), Some((true, 19, 0)));
        assert_eq!(due(seven_pm, at(19, 30)), Some((false, 19, 0)), "seven has passed: tomorrow's");
        assert_eq!(due(When::At { hour: 12, minute: 0, either: true, tomorrow: false }, at(13, 0)), Some((false, 0, 0)), "\"at twelve\" after noon is midnight");
        assert_eq!(due(When::At { hour: 7, minute: 0, either: false, tomorrow: true }, at(6, 0)), Some((false, 7, 0)));
        assert_eq!(When::In(60).due(at(18, 2)), Some(at(18, 3)));
        assert_eq!((span_words(60), span_words(600), span_words(90), span_words(5400), span_words(3600), span_words(9000), span_words(7800), span_words(45)), ("one minute".into(), "10 minutes".into(), "90 seconds".into(), "an hour and a half".into(), "one hour".into(), "2 and a half hours".into(), "2 hours and 10 minutes".into(), "45 seconds".into()));
        assert_eq!((clock(at(18, 30), at(18, 2)), clock(at(18, 30) + Span::days(1), at(18, 2)), clock(at(7, 0) + Span::days(3), at(18, 2))), ("18:30".to_string(), "18:30 tomorrow".to_string(), "07:00 on Monday".to_string()));
    }

    #[test]
    fn an_order_is_put_off_when_it_is_one_without_its_time_and_none_with_it() {
        // What his ear is told waits for its time as well.
        for (said, order) in [("Mute my mic at eight", "Mute my mic"), ("In ten minutes, mute my mic", "mute my mic"), ("Turn on the microphone at six", "Turn on the microphone"), ("Mach um acht das Mikro aus", "Mach das Mikro aus")] {
            assert_eq!(super::order(said).unwrap_or_default()["order"], order, "{said}");
        }
        let _dock = crate::hud_dock::test_lock();
        let _kit = crate::kit::test_lock();
        forget_all();
        let secs = |order: &str, secs: i64| Some(json!({"action": "set", "order": order, "in_s": secs}));
        let clock = |order: &str, at: &str, either: bool| Some(json!({"action": "set", "order": order, "at": at, "either": either, "tomorrow": false}));
        for (said, want) in [
            // What Sir said on 2026-11-13: the music rule had taken the clause for the song's name.
            ("Play music in one minute.", secs("Play music", 60)),
            ("Play me some YouTube in ten minutes", secs("Play me some YouTube", 600)),
            ("Play a video about space on YouTube in one minute", secs("Play a video about space on YouTube", 60)),
            ("close the board at 18:30", clock("close the board", "18:30", false)),
            ("In ten minutes show the briefing", secs("show the briefing", 600)),
            ("Spiel in einer Minute Musik", secs("Spiel Musik", 60)),
            ("Um 18:30 zeig mir das Briefing", clock("zeig mir das Briefing", "18:30", false)),
            ("open the mixer in half an hour", secs("open the mixer", 1800)),
            ("open the mixer in 90 seconds", secs("open the mixer", 90)),
            ("open the mixer in an hour and a half", secs("open the mixer", 5400)),
            ("open the mixer at half past six", clock("open the mixer", "06:30", true)),
            ("open the mixer at 7 pm", clock("open the mixer", "19:00", false)),
            ("Tonight at 8 open the mixer", clock("open the mixer", "20:00", false)),
            ("Can you play music in one minute?", secs("Can you play music", 60)),
            ("mute discord in ten minutes", secs("mute discord", 600)),
            ("open the mixer after five minutes", secs("open the mixer", 300)),
            ("After half an hour open the mixer", secs("open the mixer", 1800)),
            ("Öffne den Mixer nach zehn Minuten", secs("Öffne den Mixer", 600)),
            ("pause in 5 minutes", secs("pause", 300)),
            ("night mode at 22:00", clock("night mode", "22:00", false)),
            ("could you kill that sleep timer in ten minutes", secs("could you kill that sleep timer", 600)),
            // One verb for both: so is the time.
            ("Open Discord and Steam at eight", clock("Open Discord and Steam", "08:00", true)),
            ("Close Discord and Steam in ten minutes", secs("Close Discord and Steam", 600)),
            ("Open Discord and YouTube at eight", clock("Open Discord and YouTube", "08:00", true)),
            ("Turn off the music and the lights at ten", clock("Turn off the music and the lights", "10:00", true)),
            ("Turn off night light and do not disturb at ten", clock("Turn off night light and do not disturb", "10:00", true)),
            ("Öffne Discord und Steam um acht", clock("Öffne Discord und Steam", "08:00", true)),
            ("Mute Discord and Spotify in ten minutes", secs("Mute Discord and Spotify", 600)),
            ("Play Simon and Garfunkel in ten minutes", secs("Play Simon and Garfunkel", 600)),
            // Several orders with the time in front: all of them wait.
            ("In ten minutes close the board and open the mixer", secs("close the board and open the mixer", 600)),
        ] {
            assert_eq!(order(said), want, "{said}");
            assert!(matches!(crate::brain::fast_as_said(said), Some(Fast::Intent(Intent::Tool { name: TOOL, .. }))), "{said}: the fast path's own answer");
            assert!(matches!(crate::intents::parse(said), Some(Intent::Tool { name: TOOL, .. })), "{said}: the parser's");
            assert!(crate::brain::another_way(said).is_none(), "{said}: understood as it stands");
        }
    }

    #[test]
    fn what_is_understood_as_a_whole_is_left_as_it_was() {
        let _dock = crate::hud_dock::test_lock();
        let _kit = crate::kit::test_lock();
        forget_all();
        for said in [
            // Timers, reminders, the sleep timer, the PC's power, the calendar, rules, notes.
            "set a timer for 5 minutes",
            "start a timer in 5 minutes",
            "remind me in 10 minutes to check the oven",
            "remind me at 6 pm to call the dentist",
            "stop the music in 20 minutes",
            "stop the music after 20 minutes",
            "lock my screen after five minutes",
            "sperr den Bildschirm automatisch nach 5 Minuten",
            "turn the music off in 20 minutes",
            "mach die Musik in 15 Minuten aus",
            "sleep timer in 30 minutes",
            "shut down my PC in 10 minutes",
            "restart the computer at 8 pm",
            "add dentist to my calendar tomorrow at 3 pm",
            "every day at 7:30 open my calendar",
            "note: call the dentist at 6 pm",
            // Questions never change anything.
            "what is scheduled at 18:30?",
            "what time is it in ten minutes?",
            "is the board still open at 6 pm?",
            "should I close the board in ten minutes?",
            // No order without the clause: the language model's, as before.
            "tell me about Rome in ten minutes",
            "in ten minutes I have to leave",
            "at 7 pm there is a show on TV",
            "the train leaves in ten minutes",
            "I will be back in half an hour",
            "I'll be right back in a minute",
            "I'm going to bed in 20 minutes",
            "In ten minutes I'm taking a call",
            "Ich gehe schlafen um 22 Uhr",
            "we could go for a walk in an hour",
            // The time is the last order's own.
            "Play some music, remind me at five",
            "Spiel Musik und weck mich um sieben",
            // A setting with a number is no time.
            "set the volume at 5",
            "brightness at 40",
        ] {
            assert_eq!(order(said), None, "{said}");
            assert!(!matches!(crate::brain::fast_as_said(said), Some(Fast::Intent(Intent::Tool { name: TOOL, .. }))), "{said}");
        }
        // The sleep timer's own phrase is still the sleep timer's.
        assert!(matches!(crate::intents::parse("stop the music in 20 minutes"), Some(Intent::Tool { name: "sleep_timer", .. })));
        assert!(matches!(crate::intents::parse("turn the music off in 20 minutes"), Some(Intent::Tool { name: "sleep_timer", .. })));
        // With several orders and the time last, it is said of the last one: the planner
        // reads the sentence clause by clause.
        assert_eq!(order("open the mixer and play music in one minute"), None);
        let plan = crate::compound_planner::plan("open the mixer and play music in one minute", &crate::intent_engine::ReflexContext::live()).expect("two orders");
        assert_eq!((plan.calls.len(), plan.calls[0].clause.as_str(), plan.calls[1].tool), (2, "open the mixer", TOOL), "the mixer opens now");
        assert_ne!(plan.calls[0].tool, TOOL);
        assert_eq!(plan.calls[1].args, json!({"action": "set", "order": "play music", "in_s": 60}));
        // "In 20 minutes stop the music and close the board": its first order is the sleep timer's.
        assert_eq!(order("in 20 minutes stop the music and close the board"), None);
    }

    #[test]
    fn orders_wait_are_listed_dropped_and_fall_due() {
        let _dock = crate::hud_dock::test_lock();
        let _kit = crate::kit::test_lock();
        forget_all();
        let now = at(18, 2);
        assert!(run_at(&json!({"action": "list"}), now).unwrap().contains("Nothing is scheduled, Sir."));
        assert!(run_at(&json!({"action": "cancel", "which": "all"}), now).is_err());
        // His answer is short and names the time.
        let said = run_at(&json!({"action": "set", "order": "Play music", "in_s": 60}), now).unwrap();
        assert!(said.ends_with("Spoken: In one minute, Sir.") && said.starts_with("Planned for 18:03: Play music"), "{said}");
        let said = run_at(&json!({"action": "set", "order": "close the board", "at": "18:30", "either": false, "tomorrow": false}), now).unwrap();
        assert!(said.ends_with("Spoken: At 18:30, Sir."), "{said}");
        let said = run_at(&json!({"action": "set", "order": "open the mixer", "at": "06:30", "either": true, "tomorrow": false}), now).unwrap();
        assert!(said.ends_with("Spoken: At 18:30, Sir."), "half past six, said at two past six in the evening: {said}");
        let said = run_at(&json!({"action": "set", "order": "night mode", "at": "07:00", "either": false, "tomorrow": false}), now).unwrap();
        assert!(said.ends_with("Spoken: At 07:00 tomorrow, Sir."), "{said}");
        assert_eq!(planned().iter().map(|(due, order)| (due.format("%d %H:%M").to_string(), order.clone())).collect::<Vec<_>>(), [("13 18:03".to_string(), "Play music".to_string()), ("13 18:30".into(), "close the board".into()), ("13 18:30".into(), "open the mixer".into()), ("14 07:00".into(), "night mode".into())]);
        // They are kept where they survive a restart.
        assert_eq!(crate::kit::list(KIND).len(), 4);
        // Listed with their times; a question lists and never drops.
        let listed = run_at(&json!({"action": "list"}), now).unwrap();
        assert!(listed.contains("1.  18:03  \u{00B7}  Play music") && listed.contains("4.  07:00 tomorrow  \u{00B7}  night mode") && listed.contains("4 orders are waiting, Sir; the next is Play music at 18:03."), "{listed}");
        assert!(crate::tools::only_looks(TOOL, &json!({"action": "list"})) && !crate::tools::only_looks(TOOL, &json!({"action": "cancel", "which": "all"})) && !crate::tools::only_looks(TOOL, &json!({"action": "set"})));
        assert!(crate::intents::beyond_the_question("is the music still scheduled, or did you cancel everything scheduled?", TOOL, &json!({"action": "cancel", "which": "all"})));
        // Dropped by its number, by what it is about, the one put off last, all of them.
        assert!(run_at(&json!({"action": "cancel", "number": 2}), now).unwrap().ends_with("Spoken: Cancelled, Sir: close the board at 18:30."));
        assert!(run_at(&json!({"action": "cancel", "about": "the music"}), now).unwrap().contains("Cancelled, Sir: Play music at 18:03."));
        assert!(run_at(&json!({"action": "cancel", "about": "the lights"}), now).is_err() && run_at(&json!({"action": "cancel", "number": 9}), now).is_err());
        assert!(run_at(&json!({"action": "cancel", "which": "last"}), now).unwrap().contains("night mode at 07:00 tomorrow"), "the one put off last, not the one due last");
        assert_eq!(planned().len(), 1);
        run_at(&json!({"action": "set", "order": "pause", "in_s": 300}), now).unwrap();
        assert!(run_at(&json!({"action": "cancel", "which": "all"}), now).unwrap().ends_with("Spoken: Both are cancelled, Sir."));
        assert!(planned().is_empty() && crate::kit::list(KIND).is_empty());
        // Falling due: in their order, once, and gone from the store.
        run_at(&json!({"action": "set", "order": "open the mixer", "in_s": 120}), now).unwrap();
        run_at(&json!({"action": "set", "order": "Play music", "in_s": 60}), now).unwrap();
        run_at(&json!({"action": "set", "order": "close the board", "in_s": 3600}), now).unwrap();
        assert_eq!(fall_due(now + Span::seconds(59)), (vec![], None));
        let orders = |(due, told): (Vec<(DateTime<Local>, String)>, Option<String>)| (due.into_iter().map(|(_, order)| order).collect::<Vec<_>>(), told);
        assert_eq!(orders(fall_due(now + Span::seconds(121))), (vec!["Play music".to_string(), "open the mixer".to_string()], None));
        assert_eq!(fall_due(now + Span::seconds(122)), (vec![], None), "each falls due once");
        assert_eq!((planned().len(), crate::kit::list(KIND).len()), (1, 1));
        // The PC slept past its time: told, not carried out.
        let (due, told) = fall_due(now + Span::hours(9));
        assert!(due.is_empty() && told.is_some_and(|line| line.contains("close the board")) && planned().is_empty());
        // What makes no sense is refused in his words.
        assert!(run_at(&json!({"action": "set", "order": "", "in_s": 60}), now).is_err() && run_at(&json!({"action": "set", "order": "pause"}), now).is_err());
        forget_all();
        crate::kit::close_text(BLOCK);
    }

    /// The PC's own end is announced: it falls due a minute early, the lock on time.
    #[test]
    fn a_planned_shutdown_comes_a_minute_early_and_is_called_off_by_name() {
        let _dock = crate::hud_dock::test_lock();
        let _kit = crate::kit::test_lock();
        forget_all();
        let now = at(22, 0);
        let shutdown = When::In(1800).args("Shut down the PC");
        assert!(run_at(&shutdown, now).unwrap().contains("22:30: Shut down the PC"));
        assert!(command("cancel the shutdown").is_some_and(|args| run_at(&args, now).unwrap().contains("Cancelled, Sir: Shut down the PC at 22:30.")));
        assert_eq!((command("cancel the shutdown"), command("leave the pc on")), (None, None), "nothing of the kind is planned");
        run_at(&shutdown, now).unwrap();
        run_at(&When::In(1800).args("Lock the PC"), now).unwrap();
        assert_eq!(fall_due(at(22, 28)), (vec![], None));
        assert_eq!(fall_due(at(22, 29)), (vec![(at(22, 30), "Shut down the PC".to_string())], None));
        assert_eq!(fall_due(at(22, 30)), (vec![(at(22, 30), "Lock the PC".to_string())], None));
        forget_all();
    }

    /// "Shut down the PC when the download is done": read wherever the words stand, never taken
    /// for now, and left alone where a rule of its own reads them.
    #[test]
    fn an_order_that_waits_for_something_is_read_with_what_it_waits_for() {
        for (said, waits, watch) in [
            ("When the download is done, shut down the PC.", "shut down the PC", "download"),
            ("When the download is done then shut down my PC please", "shut down my PC", "download"),
            ("Shut down the PC when the download is done", "Shut down the PC", "download"),
            ("Fahr den PC runter, wenn der Download fertig ist", "Fahr den PC runter", "download"),
            ("Sobald der Download fertig ist, fahr den PC herunter", "fahr den PC herunter", "download"),
            ("Pause the music and shut down the PC when the download is done", "Pause the music and shut down the PC", "download"),
            ("When the download is done, open Discord and Steam", "open Discord and Steam", "download"),
            ("When the download is done open it", "open it", "download"),
            ("When GitHub is back up, open it", "open it", "online"),
            ("Stop the music after this song", "Stop the music", "over"),
            ("After this song stop the music", "stop the music", "over"),
            ("Let the song finish and then pause the music", "pause the music", "over"),
            ("When the film is over, put the PC to sleep", "put the PC to sleep", "over"),
            ("Mach die Musik nach diesem Lied aus", "Mach die Musik aus", "over"),
            ("When I'm done playing, open the mixer", "open the mixer", "played"),
            ("when I'm done playing Minecraft shut down the PC", "shut down the PC", "played"),
            ("open the mixer when I am done playing Minecraft", "open the mixer", "played"),
            ("When the timer is done, stop the music", "stop the music", "timer"),
            ("Stop the music when my pasta timer rings", "Stop the music", "timer"),
            ("When dinner is ready, stop the music", "stop the music", "unknown"),
        ] {
            let args = order(said).unwrap_or_else(|| panic!("{said}"));
            assert_eq!((args["action"].as_str(), args["order"].as_str(), args["once"]["watch"].as_str()), (Some("set"), Some(waits), Some(watch)), "{said}: {args}");
            assert_eq!(crate::system_power::request(said), None, "{said}: not now");
        }
        // (Ten minutes from then.)
        let args = order("When the download is done, shut down the PC in ten minutes").unwrap();
        assert_eq!((args["order"].as_str(), args["in_s"].as_i64()), (Some("shut down the PC"), Some(600)));
        for said in [
            "Tell me when the download is done",
            "When the download is done, tell me",
            "When is the download done?",
            "Remind me after the game to do my homework",
            "When Discord closes, mute the music",
            "When the download is done, what should I do?",
            "Shut down the PC",
        ] {
            assert!(order(said).is_none(), "{said}: {:?}", order(said));
        }
    }

    /// Kept, listed, dropped with its watch; carried out when it has happened, the PC's end a
    /// minute after it was announced; dropped and told when it cannot happen any more.
    #[test]
    fn an_order_for_a_moment_he_cannot_tell_is_asked_about() {
        for (said, deed, tool) in [
            ("Pause the music when the ad comes", "pause the music", "control_music"),
            ("When the ad comes, pause the music.", "pause the music", "control_music"),
            ("Can you pause the music as soon as Max is back from lunch?", "pause the music", "control_music"),
            ("Pause the music when Discord starts a call", "pause the music", "control_music"),
            ("Close Discord when I'm tired", "close Discord", "close_application"),
            ("“Pause the music” when the ad comes", "pause the music", "control_music"),
            ("Turn on night light once I'm asleep", "turn on night light", "pc_setting"),
            ("Mach die Musik aus, sobald ich schlafe", "do it", "control_music"),
            ("Mach die Musik aus, wenn ich Gitarre spiele", "do it", "control_music"),
            ("Pause the music if Max calls", "pause the music", "control_music"),
            ("If Max calls, pause the music", "pause the music", "control_music"),
            ("Skip this song if it gets boring", "skip this song", "control_music"),
            ("Set a timer for ten minutes when I start cooking", "set a timer for ten minutes", "create_or_update_widget"),
            ("When I start work, pause the music", "pause the music", "control_music"),
            ("When the movie starts, pause the music", "pause the music", "control_music"),
            ("When I close the door, pause the music", "pause the music", "control_music"),
            ("When I leave Berlin, pause the music", "pause the music", "control_music"),
            ("We can pause the music when Max arrives", "do it", "control_music"),
            ("Mach Discord auf, wenn Max da ist", "do it", "open_application"),
            ("Mach die Musik leiser, wenn jemand anruft", "do it", "control_audio_mixer"),
        ] {
            let asked = unheard_moment(said).unwrap_or_else(|| panic!("{said}"));
            assert_eq!((asked["question"].as_str(), asked["offer"]["tool"].as_str()), (Some(format!("I can't tell when that is, Sir. Shall I {deed} now?").as_str()), Some(tool)), "{said}");
            assert_eq!(crate::phrasings::route(said).map(|(tool, _)| tool).as_deref(), Some(crate::missing::TOOL), "{said}");
        }
        for (said, deed) in [("Lock the PC when I'm done", "lock your PC"), ("Lock the PC if I say so", "lock your PC"), ("I go to bed, lock the PC when I'm asleep", "lock your PC"), ("Ich gehe ins Bett, sperr den PC sobald ich schlafe", "lock your PC"), ("Shut down my PC when I close Discord and Steam", "shut down your PC"), ("Fahr den PC herunter, sobald ich schlafe", "shut down your PC")] {
            assert_eq!(unheard_moment(said), Some(json!({"question": format!("I can't tell when that is, Sir. Shall I {deed} now?")})), "{said}");
            assert_eq!(crate::system_power::power_request(said), None, "{said}");
        }
        // Meant for now, his to know, a name, somebody's own words, or no order at all.
        for no in [
            "Pause the music when you're done", "Close Discord when you have a minute", "After that, close Discord", "Close Discord, wenn es geht", "Pause the music", "Pause the music when I start a game",
            "Close Discord when the download is done", "Play Wake Me Up When September Ends", "Google what to do when the PC freezes", "Google why my PC gets slow when I open Steam", "What happens when the music stops?",
            "Google life after death", "Search YouTube for Life After People", "Mach die Musik aus, sobald du kannst", "Mach die Musik aus, sobald wie möglich", "Pause the music as soon as possible",
            "Remind me to eat when I'm hungry", "Show me the weather when I wake up", "Lock the PC when you can", "I was happy when the music stopped", "Lock the PC when I leave the room.",
            "I drank water after lunch", "I went to the gym after work", "I always pause the music when somebody calls", "I turn off the PC when I go to bed", "Ich sperre den PC immer, wenn ich gehe",
            "Close Discord when it's convenient", "Close Discord if it's possible", "If you don't mind, close Discord", "Close Discord if Discord is running", "Tell me if Discord is open",
        ] {
            assert_eq!(unheard_moment(no).filter(|_| order(no).is_none() && crate::kit_notes::tied(no).is_none()), None, "{no}");
        }
        // A game he has never heard of: the rule is made all the same.
        for (said, kind, app, then) in [
            ("When I start Lampfall Racer, open Discord", "starts", "lampfall racer", "open discord"),
            ("when i start lampfall racer, open discord", "starts", "lampfall racer", "open discord"),
            ("When I start Lampfall Racer open Discord", "starts", "lampfall racer", "open discord"),
            ("Every time I start Lampfall, open Discord", "starts", "lampfall", "open discord"),
            ("Open Discord whenever I launch Lampfall", "starts", "lampfall", "open discord"),
            ("open discord every time i start lampfall", "starts", "lampfall", "open discord"),
            ("Pause the music when I close Lampfall", "closes", "lampfall", "pause the music"),
            ("When Lampfall starts, open Discord", "starts", "lampfall", "open discord"),
            ("Wenn ich Lampfall starte, öffne Discord", "starts", "lampfall", "öffne discord"),
            ("Öffne Discord immer wenn ich Lampfall starte", "starts", "lampfall", "öffne discord"),
            ("When I start Minecraft, open Discord", "starts", "minecraft", "open discord"),
            ("Open Discord when I start Minecraft", "starts", "minecraft", "open discord"),
        ] {
            let (tool, args) = crate::phrasings::route(said).unwrap_or_else(|| panic!("{said}"));
            assert_eq!((tool.as_str(), &args["when"]), ("whenever_rule", &json!({"kind": kind, "app": app})), "{said}");
            assert_eq!(args["then"], then, "{said}");
        }
        for polite in [
            "Close Discord when you're done", "Close Discord when you have time, please", "Schließ Discord, wenn du fertig bist", "Close Discord when it's convenient", "Close Discord if it is possible",
            "Close Discord if that's okay with you", "If you don't mind, close Discord", "If possible, close Discord", "As soon as possible, close Discord", "When you have a second, close Discord",
            "Wenn du Zeit hast, schließ Discord", "Sobald du kannst, schließ Discord", "Schließ Discord, sobald es geht",
            "Close Discord, if you would.", "If it isn't too much trouble, close Discord", "Close Discord if you've got a second", "Close Discord, if you'd be so kind", "Schließ Discord, wenn du so lieb bist",
        ] {
            assert_eq!(crate::phrasings::route(polite).map(|(tool, args)| (tool, args["app_name"].as_str().unwrap_or("").to_lowercase())), Some(("close_application".to_string(), "discord".to_string())), "{polite}");
        }
        assert_eq!(at_leisure("Remember that I can call him when it's convenient"), None);
        for no in ["Send Max a message that I'm free when the film is over", "Take a note that the build is slow when the download is done"] {
            assert_eq!(order(no), None, "{no}");
        }
    }

    #[tokio::test]
    async fn an_order_that_waits_is_carried_out_when_it_has_happened() {
        use crate::watch_and_tell as watch;
        let _dock = crate::hud_dock::test_lock();
        let _kit = crate::kit::test_lock();
        forget_all();
        let now = at(22, 0);
        // (This very test is a program that runs; its name is cut to 15 letters on Linux.)
        let own = std::env::current_exe().unwrap().file_stem().unwrap().to_string_lossy().chars().filter(|c| c.is_alphanumeric()).take(12).collect::<String>();
        let found = || async { watch::look("closes", &own).await.expect("this test runs") };
        let told = found().await.told;
        let key = |order: &str| crate::kit::list(KIND).into_iter().find(|(_, value, _)| value["order"] == order).map(|(key, _, _)| key).unwrap_or_default();
        let said = keep_until("open the mixer", 0, found().await, now).unwrap();
        assert!(said.contains(&format!("Planned {told}: open the mixer")) && said.ends_with(", Sir."), "{said}");
        let said = keep_until("shut down the PC", 0, found().await, now).unwrap();
        assert!(said.ends_with(", your PC shuts down, Sir."), "{said}");
        assert_eq!(lines(3), [format!("open the mixer {told}"), format!("shut down the PC {told}")]);
        assert!(run_at(&json!({"action": "list"}), now).unwrap().contains(&format!("Two, Sir: open the mixer {told}, and shut down the PC {told}.")));
        assert_eq!((fall_due(now + Span::days(300)), due_now()), ((vec![], None), vec![]), "nothing has happened");
        // It has: the order now, the PC's end in a minute, announced at once. (The watch ends with
        // it: `watch_and_tell::check`.)
        let happened = |orders: &[&str]| {
            let keys: Vec<String> = orders.iter().map(|order| key(order)).collect();
            super::happened(&keys, false, now);
            watch::forget(&keys);
        };
        happened(&["open the mixer", "shut down the PC"]);
        assert_eq!(due_now(), [("open the mixer".to_string(), false)]);
        assert_eq!(due_now(), [], "once");
        assert_eq!(fall_due(now), (vec![(at(22, 1), "shut down the PC".to_string())], None));
        assert!(planned().is_empty() && crate::kit::list(KIND).is_empty());
        // "It" is what he waited for, and a time counts from then.
        keep_until("open it", 0, found().await, now).unwrap();
        assert!(planned()[0].1.starts_with("open ") && planned()[0].1 != "open it", "{:?}", planned());
        keep_until("lock the PC", 600, found().await, now).unwrap();
        happened(&["lock the PC"]);
        assert_eq!((due_now(), fall_due(at(22, 9)), fall_due(at(22, 10))), (vec![], (vec![], None), (vec![(at(22, 10), "lock the PC".to_string())], None)));
        // Dropped by Sir, and nobody watches for it any more; dropped because it cannot happen.
        assert!(watch::live_context().contains("to close"));
        assert!(run_at(&json!({"action": "cancel", "which": "all"}), now).unwrap().contains(&told));
        assert!(watch::live_context().is_empty(), "{}", watch::live_context());
        keep_until("open the mixer", 0, found().await, now).unwrap();
        let gone = [key("open the mixer")];
        assert_eq!(called_off(&gone), ["open the mixer"]);
        watch::forget(&gone);
        assert!(planned().is_empty() && crate::kit::list(KIND).is_empty());
        // Nothing to wait for: said, and nothing is kept.
        let args = json!({"action": "set", "order": "open the mixer", "once": {"watch": "closes", "target": "nosuchprogram"}});
        assert_eq!(wait_for(&args, now).await, Err("Nosuchprogram isn't running, Sir.".to_string()));
        let args = json!({"action": "set", "order": "open the mixer", "once": {"watch": "starts", "target": own}});
        assert!(wait_for(&args, now).await.unwrap().contains("Shall I open the mixer?"));
        assert_eq!(wait_for(&json!({"action": "set", "order": "stop the music", "once": {"watch": "unknown", "target": "the pizza"}}), now).await, Err("I can't tell when the pizza is done, Sir.".to_string()));
        assert!(planned().is_empty());
        forget_all();
    }

    #[test]
    fn what_fell_due_while_he_was_off_is_dropped_and_told_once() {
        let _dock = crate::hud_dock::test_lock();
        let _kit = crate::kit::test_lock();
        forget_all();
        let now = at(18, 2);
        // As the store holds them after a restart: two that fell due meanwhile, one still ahead.
        for (key, order, due) in [("1", "Play music", at(17, 30)), ("2", "close the board", at(18, 0)), ("3", "open the mixer", at(19, 0))] {
            crate::kit::put(KIND, key, &json!({"order": order, "due_ms": due.timestamp_millis()})).unwrap();
        }
        // … and the end of an order that was to last an hour, as a version kept it that did not write down its way back.
        crate::kit::put(KIND, "4", &json!({"order": "make the HUD red", "due_ms": at(18, 30).timestamp_millis(), "back": true})).unwrap();
        // … and one that waited for something nobody watches for any more.
        crate::kit::put(KIND, "5", &json!({"order": "shut down the PC", "once": "when your download is done"})).unwrap();
        let (missed, kept) = load_at(now);
        let (ends, unwatched) = unwatched(now);
        assert!(ends.is_empty());
        assert_eq!(unwatched_line(&unwatched).as_deref(), Some("Since I was restarted, Sir, I no longer wait to do this: \u{201C}shut down the PC\u{201D} when your download is done."));
        assert_eq!(missed, [(at(17, 30), "Play music".to_string()), (at(18, 0), "close the board".to_string())]);
        assert_eq!(kept, [("18:30".to_string(), "make the HUD red".to_string())]);
        assert_eq!(planned(), [(at(19, 0), "open the mixer".to_string())], "what is still ahead waits on");
        assert_eq!(crate::kit::list(KIND).len(), 1, "what was missed is out of the store: it is told once");
        assert_eq!(fall_due(now), (vec![], None), "nothing that was missed runs late");
        assert_eq!(missed_line(&missed).as_deref(), Some("While I was off, Sir, 2 orders of yours fell due and were not carried out: \u{201C}Play music\u{201D} at 17:30, and \u{201C}close the board\u{201D} at 18:00."));
        assert_eq!(missed_line(&missed[..1]).as_deref(), Some("While I was off, Sir, an order of yours fell due and was not carried out: \u{201C}Play music\u{201D} at 17:30."));
        assert_eq!(kept_line(&kept).as_deref(), Some("Since I was restarted, Sir, the end of \u{201C}make the HUD red\u{201D} (18:30) is dropped: it stays as it is."));
        assert!(load_at(now) == (Vec::new(), Vec::new()) && missed_line(&[]).is_none() && kept_line(&[]).is_none() && unwatched_line(&[]).is_none(), "a second start has nothing to tell");
        forget_all();
    }

    #[test]
    fn an_order_for_a_while_is_read_with_its_span() {
        // The span, last or first, in English and German; the order without it.
        for (said, rest, secs) in [
            ("Make the HUD red for an hour", "Make the HUD red", 3600),
            ("set Discord to 20 percent for half an hour", "set Discord to 20 percent", 1800),
            ("JAI, show the radar for ten minutes, please", "show the radar", 600),
            ("for 2 hours make the HUD red", "make the HUD red", 7200),
            ("zeig das Radar für zehn Minuten", "zeig das Radar", 600),
            ("mach das HUD für eine halbe Stunde rot", "mach das HUD rot", 1800),
            ("stell Discord für eine Stunde auf 20 Prozent", "stell Discord auf 20 Prozent", 3600),
        ] {
            let found = span_clause(said).unwrap_or_else(|| panic!("{said}: no span"));
            assert_eq!((found.rest.as_str(), found.when), (rest, When::In(secs)), "{said}");
        }
        // No span, or one that is no span of time, or two of them.
        for said in ["Thanks for the help", "search for an hour glass", "make the HUD red", "for an hour", "make it red for an hour for two hours", "look for ten minutes of footage online"] {
            assert!(span_clause(said).is_none(), "{said}");
        }
        assert_eq!((span_secs("two hours"), span_secs("für 90 Minuten"), span_secs("a while")), (Some(7200), Some(5400), None));
        let now = at(14, 0);
        assert_eq!((until("until 6 pm", now), until("bis 18:30", now), until("till half past six", now), until("whenever", now)), (Some(at(18, 0)), Some(at(18, 30)), Some(at(18, 30)), None));
        assert_eq!((until("until tomorrow at six", now), until("bis morgen um 8", now), until("until it sleeps", now)), (Some(at(6, 0) + Span::days(1)), Some(at(8, 0) + Span::days(1)), None));
        assert_eq!((lasting(3600, at(15, 0), now), lasting(14_399, at(18, 0), now)), ("For one hour, Sir.".to_string(), "Until 18:00, Sir.".to_string()));
        assert!(lasting(230_000, at(6, 0) + Span::days(3), now).contains("day"), "an end days ahead names its day");
    }

    #[test]
    fn a_time_alone_is_known_from_a_tale_and_a_greeting() {
        for said in ["In ten minutes", "At half past eight", "tomorrow at 7:30", "OK, in an hour", "every evening at eight", "the day after tomorrow at six", "until six", "Tonight", "Um halb neun", "In einer halben Stunde", "Morgen früh um sieben", "jeden Abend um acht", "Bis morgen", "am Freitag um sechs"] {
            assert!(only_a_time(said), "{said}");
        }
        for said in ["", "Morning", "Morgen", "One day", "The other night", "It's eight", "See you at eight", "Dinner is in ten minutes", "In ten minutes I have to go", "At eight we eat", "I'm tired", "In Berlin", "next", "Wir essen um acht", "Es ist spät"] {
            assert!(!only_a_time(said), "{said}");
        }
    }

    /// "In ten minutes, turn the music off" was done at once, whenever he heard the pause.
    #[test]
    fn a_time_said_roughly_is_that_time() {
        for (said, plain) in [
            ("Turn the music off in about ten minutes", "Turn the music off in ten minutes"),
            ("In about ten minutes, turn the music off", "In ten minutes turn the music off"),
            ("Turn the music off ten minutes from now", "Turn the music off in ten minutes"),
            ("An hour from now, open Discord", "in An hour open Discord"),
            ("Turn the music off around eight", "Turn the music off at eight"),
            ("Around eight, open Discord", "at eight open Discord"),
            ("Open Discord at around half past eight", "Open Discord at half past eight"),
            ("Open Discord at eight sharp", "Open Discord at eight"),
            ("Open Discord in ten minutes or so", "Open Discord in ten minutes"),
            ("Open Discord in a couple of hours", "Open Discord in two hours"),
            ("Remind me in 1 hour 30 minutes to check the oven", "Remind me in 90 minutes to check the oven"),
            ("Wake me in 7 hours and 45 minutes.", "Wake me in 465 minutes."),
            ("Weck mich in anderthalb Stunden", "Weck mich in 90 Minuten"),
            ("Erinnere mich in einer Dreiviertelstunde an den Ofen", "Erinnere mich in 45 Minuten an den Ofen"),
            ("Erinnere mich in einer Stunde 30 an den Ofen", "Erinnere mich in 90 Minuten an den Ofen"),
            ("Remind me in two hours fifteen to check the oven", "Remind me in 135 minutes to check the oven"),
            ("Turn on night light in 2 hours 15 minutes", "Turn on night light in 135 minutes"),
            ("Shut down the PC in 1 hour 5 minutes", "Shut down the PC in 65 minutes"),
            ("Remind me in 2 minutes 30 seconds to check the tea", "Remind me in 150 seconds to check the tea"),
            ("Remind me in a few minutes to check the oven", "Remind me in five minutes to check the oven"),
            ("Remind me around eight to call Max", "Remind me at eight to call Max"),
            ("Erinner mich so um acht an Max", "Erinner mich um acht an Max"),
            ("Um einundzwanzig Uhr dreißig mach die Musik aus", "Um 21 Uhr 30 mach die Musik aus"),
            ("Mach die Musik um einundzwanzig Uhr aus", "Mach die Musik um 21 Uhr aus"),
            ("Mach die Musik um siebzehn Uhr zweiunddreißig aus", "Mach die Musik um 17 Uhr 32 aus"),
            ("Mach die Musik um einundzwanzig Uhr null fünf aus", "Mach die Musik um 21 Uhr 05 aus"),
            ("Erinner mich in ein paar Minuten an den Ofen", "Erinner mich in fünf Minuten an den Ofen"),
            ("Mach die Musik gegen acht aus", "Mach die Musik um acht aus"),
            ("Öffne Discord in etwa einer Stunde", "Öffne Discord in einer Stunde"),
            ("Shut down the PC around eleven", "Shut down the PC at eleven"),
            ("Fahr den PC gegen elf herunter", "Fahr den PC um elf herunter"),
            ("Shut down the PC an hour from now", "Shut down the PC in an hour"),
            ("Wake me around eight", "Wake me at eight"),
            ("Wake me on the first of January at eight", "Wake me on January 1st at eight"),
            ("Wake me on January first at eight", "Wake me on January 1st at eight"),

            ("Öffne Discord am einunddreißigsten Dezember um acht", "Öffne Discord am 31. Dezember um acht"),
            ("Open Discord on the twenty-second of March at eight", "Open Discord on March 22nd at eight"),
            ("Remind me on the first to pay the rent", "Remind me on the 1st to pay the rent"),
            ("Remind me every other Friday at eight to water the plants", "Remind me every two weeks on Friday at eight to water the plants"),
            ("Erinner mich jeden zweiten Freitag an die Blumen", "Erinner mich alle zwei Wochen am Freitag an die Blumen"),
            ("Today, open Discord", "open Discord"),
            ("Today open Discord", "open Discord"),
            ("Heute mach die Musik aus", "mach die Musik aus"),
            ("Today, close Discord and open Steam", "close Discord and open Steam"),
            ("Play some jazz around eight", "Play some jazz at eight"),
            ("Turn on night light until I say stop", "Turn on night light"),
            ("Mach das Nachtlicht an, bis ich stopp sage", "Mach das Nachtlicht an"),
            ("Mute Discord until I tell you otherwise", "Mute Discord"),
            ("Remind me in 1 day 2 hours to call Max", "Remind me in 1560 minutes to call Max"),
            ("Erinner mich in zwei Tagen und drei Stunden an den Ofen", "Erinner mich in 3060 Minuten an den Ofen"),
        ] {
            assert_eq!(its_time_plain(said).as_deref(), Some(plain), "{said}");
        }
        for said in [
            "Be quiet until I say so", "Sei still, bis ich es sage",
            "Set the volume to around 50", "Remind me every second Sunday in May to call my mother", "Remind me every second Friday of the quarter to send the report", "Play something from around 1980", "Play Fourth of July", "Play Around Midnight", "Write Max I'll be there around eight", "Write Max I'll be there in about ten minutes",
            "Schreib Max ich komme so um acht", "Note that the train leaves around eight", "Remind me that dinner is around eight", "Tell me about ten countries", "Today cancel my alarm", "Turn the music off in ten minutes",
            "Put Discord on the second monitor", "Open Discord", "Today at five, open Discord on monitor two and close it", "Can you play Fourth of July?", "Put on Around Midnight", "Play the song Around Midnight",
            "Add Fourth of July to the queue", "Remember that I usually eat around eight", "Remind me every second Friday of the month to pay the rent", "Erinner mich an jedem ersten Montag im Monat an die Miete",
        ] {
            assert_eq!(said_plainly(said).or_else(|| for_today(said)), None, "{said}");
        }
        for said in ["Today turn off the PC at eleven", "Heute fahr den PC um elf herunter", "Today at eleven, turn off the PC"] {
            assert!(crate::system_power::request(said).is_some_and(|(_, ahead)| ahead.is_some_and(|args| args["at"] == "11:00")), "{said}");
        }
        for (said, tool) in [
            ("Every night lock the PC at eleven", "whenever_rule"),
            ("Every night at eleven lock the PC", "whenever_rule"),
            ("At eleven every night lock the PC", "whenever_rule"),
            ("Jeden Abend um elf sperr den PC", "whenever_rule"),
            ("Disable gestures while I play", "room_camera"),
            ("Read my hands while I'm gaming", "room_camera"),
        ] {
            assert_eq!(crate::phrasings::route(said).map(|(name, _)| name).as_deref(), Some(tool), "{said}");
        }
        for said in ["Google what happens in two days", "Google what happens on Wednesday", "Regnet es in drei Stunden?", "Regnet es in drei Stunden", "Schneit es in zwei Stunden?", "Regnet es in ein paar Stunden?"] {
            assert_ne!(crate::phrasings::route(said).map(|(name, _)| name).as_deref(), Some(TOOL), "{said}");
        }
        // "The first Monday of the month": this month's, else the next one's.
        let on = |y, m, d| chrono::NaiveDate::from_ymd_opt(y, m, d).unwrap();
        for (nth, day, next, month, today, then) in [
            ("first", "Monday", false, None, on(2026, 12, 28), on(2027, 1, 4)),
            ("last", "Friday", false, None, on(2026, 12, 7), on(2026, 12, 25)),
            ("last", "Friday", true, None, on(2026, 12, 7), on(2027, 1, 29)),
            ("second", "Tuesday", false, Some("March"), on(2026, 12, 28), on(2027, 3, 9)),
            ("ersten", "Montag", false, Some("Dezember"), on(2026, 12, 7), on(2027, 12, 6)),
        ] {
            assert_eq!(day_of_a_month(nth, day, next, month, today), Some(then), "{nth} {day}");
        }
        for said in ["Remind me on the first Monday of the month to pay the rent", "Erinner mich am ersten Montag im Monat an die Miete", "Open Discord on the last Friday in March at eight"] {
            assert!(said_plainly(said).is_some_and(|plain| !plain.contains("Mon") && !plain.contains("Fri")), "{said}");
        }
        assert_eq!(said_plainly("Remind me every first Monday of the month to pay the rent"), None);
        let set = |text: &str| order(text).map(|args| (args["at"].as_str().unwrap_or_default().to_string(), args["day"].as_str().map(str::to_string), args["tomorrow"] == true));
        let day = |days: i64| Some((Local::now().date_naive() + Span::days(days)).format("%Y-%m-%d").to_string());
        assert_eq!(set("Tomorrow night at eight, turn the music off"), Some(("20:00".to_string(), None, true)));
        assert_eq!(set("Turn the music off at one tomorrow night"), Some(("01:00".to_string(), crate::pim::parse_day("day after tomorrow", Local::now().date_naive()).map(|day| day.to_string()), false)));
        assert_eq!(set("Turn the lights on in two days at eight"), Some(("08:00".to_string(), day(2), false)));
        for said in ["In an hour and a half", "At 8 p.m.", "On January 3rd at eight in the morning", "in about ten minutes", "Am 3. Januar um acht"] {
            assert!(only_a_time(said), "{said}");
        }
        for said in ["Turn the music off in a bit", "In a while, turn the music off", "Mach die Musik in einer Weile aus"] {
            assert!(hourless(said).is_some_and(|args| args["question"] == "When, Sir?"), "{said}");
        }
    }

    #[test]
    fn a_pause_beside_the_time_makes_no_order_for_now() {
        let _dock = crate::hud_dock::test_lock();
        let _kit = crate::kit::test_lock();
        let put_off = |said: &str| crate::phrasings::route(said).filter(|(name, args)| name == TOOL && args["action"] == "set").map(|(_, args)| (args["order"].as_str().unwrap_or_default().to_lowercase(), args["in_s"].as_i64(), args["at"].as_str().map(str::to_string)));
        for (said, order, secs) in [
            ("In ten minutes, turn the music off", "turn the music off", 600),
            ("OK, in half an hour, turn the music down.", "turn the music down", 1800),
            ("In ten minutes, turn the volume up", "turn the volume up", 600),
            ("Mach die Musik aus, in zehn Minuten", "mach die musik aus", 600),
            ("In zehn Minuten, mach die Musik leiser.", "mach die musik leiser", 600),
            ("After ten minutes, turn the music off", "turn the music off", 600),
            ("In ten minutes, turn off hand control in games", "turn off hand control in games", 600),
            ("Play Thunderstruck in ten minutes", "play thunderstruck", 600),
            ("In zehn Minuten, spiel Thunderstruck", "spiel thunderstruck", 600),
        ] {
            assert_eq!(put_off(said), Some((order.to_string(), Some(secs), None)), "{said}");
        }
        for (said, order, at) in [
            ("At eight, turn the music off", "turn the music off", "08:00"),
            ("Turn the volume down, at eight.", "turn the volume down", "08:00"),
            ("Tonight at eight, turn the music off", "turn the music off", "20:00"),
            ("Tomorrow, at eight, turn the music on", "turn the music on", "08:00"),
            ("On Friday at six, turn the music on", "turn the music on", "06:00"),
            ("Heute um acht, mach die Musik aus", "mach die musik aus", "08:00"),
            ("Morgen um acht mach die Musik an", "mach die musik an", "08:00"),
            ("At sunset, turn the music off", "turn the music off", "16:30"),
            ("Play Thunderstruck, at eight", "play thunderstruck", "08:00"),
            ("Tomorrow at seven, play Thunderstruck", "play thunderstruck", "07:00"),
        ] {
            assert_eq!(put_off(said), Some((order.to_string(), None, Some(at.to_string()))), "{said}");
        }
        // The day after tomorrow is no tomorrow.
        let day = |days: i64| (Local::now().date_naive() + Span::days(days)).to_string();
        let after = (crate::pim::parse_day("day after tomorrow", Local::now().date_naive()).unwrap() - Local::now().date_naive()).num_days();
        for (said, days) in [
            ("Open Discord the day after tomorrow at eight", after),
            ("The day after tomorrow at eight, open Discord", after),
            ("Öffne Discord übermorgen um acht", after),
            ("Übermorgen um acht, öffne Discord", after),
            ("Turn the music on the day after tomorrow at eight", after),
            ("Open Discord in three days at eight", 3),
            ("In einer Woche um acht, öffne Discord", 7),
            ("In two weeks at eight, open Discord", 14),
        ] {
            let found = crate::phrasings::route(said);
            assert_eq!(found.as_ref().map(|(name, args)| (name.as_str(), args["day"].as_str(), args["order"].as_str().map(str::to_lowercase))), Some((TOOL, Some(day(days).as_str()), Some(if said.contains("ffne") { "öffne discord" } else if said.contains("music") { "turn the music on" } else { "open discord" }.to_string()))), "{said}");
        }
        let alarm = |said: &str| crate::phrasings::route(said).filter(|(name, _)| name == "set_smart_morning_alarm").and_then(|(_, args)| crate::pim::parse_day(args["day"].as_str()?, Local::now().date_naive())).map(|day| day.to_string());
        for said in ["Wake me the day after tomorrow at seven", "Weck mich übermorgen um sieben", "Set an alarm for the day after tomorrow at six", "Wake me in two days at seven"] {
            assert_eq!(alarm(said), Some(day(if said.contains("two") { 2 } else { after })), "{said}");
        }
        // Without its hour he asks, and never does it at once.
        for said in [
            "Tomorrow, turn the music off", "Tonight, turn the music off", "In the evening, turn the volume down", "At night, turn the volume down", "Later, turn the music off", "Later on, turn the music off", "Turn the music off later", "Later today, turn the music off", "Mach die Musik später aus", "Next week, turn the music on", "Open Discord next week",
            "Open Discord in two days", "The day after tomorrow, open Discord", "Every Monday, open my calendar", "Every evening, turn the music off", "Abends, mach die Musik leiser",
        ] {
            assert_eq!(crate::phrasings::route(said).map(|(name, args)| (name, args["action"].as_str().map(str::to_string))), Some((TOOL.to_string(), Some("ask".to_string()))), "{said}");
        }
        assert_eq!(crate::phrasings::route("By eight, turn the music off").map(|(name, _)| name).as_deref(), Some(crate::missing::TOOL));
        for said in ["Until six mute Discord", "Bis morgen stelle Discord stumm", "For the next hour, turn the volume down"] {
            assert_eq!(crate::phrasings::route(said).map(|(name, args)| (name, args["action"].as_str().map(str::to_string))), Some((TOOL.to_string(), Some("for".to_string()))), "{said}");
        }
        // What is no time of the order stays as it is.
        for (said, whole) in [
            ("Later today, turn the music off", Some("Later today turn the music off")),
            ("No, at eight", None),
            ("Write Max I'm coming, at eight", None),
            ("At eight, nine and ten, open Discord", None),
            ("Tomorrow, what's the weather like?", None),
            ("I'm tired, turn it off", None),
            ("Second, turn it off", None),
        ] {
            assert_eq!(without_the_pause(said).as_deref(), whole, "{said}");
        }
        for said in ["Play Dinner at Eight", "Play Tomorrow", "Play Friday", "Play Tonight", "Play Two Minutes to Midnight", "Play At Seventeen"] {
            assert_eq!(route(said), None, "{said}");
        }
        for said in ["Play Day After Tomorrow", "Play the movie The Day After Tomorrow", "Play In Two Days", "What did I do two days ago?", "Spiel Übermorgen"] {
            assert_eq!(by_its_date(said), None, "{said}");
        }
    }

    /// On the whole fast path an order for a while lands here; one that reads its own span (or
    /// that cannot be taken back) stays its own.
    #[test]
    fn an_order_for_a_while_lands_here_and_one_with_its_own_time_stays_its_own() {
        let _dock = crate::hud_dock::test_lock();
        let _kit = crate::kit::test_lock();
        let held = |said: &str| crate::phrasings::route(&crate::wake::canon(said)).filter(|(name, args)| name == TOOL && args["action"] == "for").map(|(_, args)| (args["order"].as_str().unwrap_or_default().to_lowercase(), args["for_s"].as_i64().unwrap_or_default()));
        for (said, order, secs) in [
            ("Jay, make the HUD red for an hour.", "make the hud red", 3600),
            ("Jay, set Discord to 20 percent for half an hour.", "set discord to 20 percent", 1800),
            ("Jay, show the radar for ten minutes.", "show the radar", 600),
            ("mach das HUD für eine Stunde rot", "mach das hud rot", 3600),
            ("Jay, show the radar for the next hour.", "show the radar", 3600),
            ("For ten minutes, mute Discord.", "mute discord", 600),
            ("Jay, be quiet for an hour.", "mute yourself", 3600),
            ("Jay, don't talk for the next 20 minutes.", "mute yourself", 1200),
            ("Jay, turn off notifications for an hour.", "turn off notifications", 3600),
            ("do not disturb for two hours", "do not disturb", 7200),
            ("Nicht stören für eine Stunde", "nicht stören", 3600),
        ] {
            assert_eq!(held(said), Some((order.to_string(), secs)), "{said}");
        }
        for said in ["Jay, be quiet until tomorrow.", "Jay, don't talk until six."] {
            assert!(held(said).is_some_and(|(order, secs)| order == "mute yourself" && (60..=36 * 3600).contains(&secs)), "{said}: {:?}", held(said));
        }
        for (said, order) in [("Jay, do not disturb until six.", "do not disturb"), ("turn off notifications until tomorrow", "turn off notifications")] {
            assert!(held(said).is_some_and(|(kept, secs)| kept == order && (60..=36 * 3600).contains(&secs)), "{said}: {:?}", held(said));
        }
        // Whatever can be taken back has an end by the clock, and what is played does.
        for (said, order) in [
            ("Turn on night light until six.", "turn on night light"),
            ("Until six, mute Discord.", "mute discord"),
            ("Bis sechs, stelle Discord stumm", "stelle discord stumm"),
            ("Turn on night light until tomorrow at six.", "turn on night light"),
            ("Turn on night light until tomorrow.", "turn on night light"),
            ("Make the HUD red until midnight", "make the hud red"),
            ("Dim the screen until six.", "dim the screen"),
            ("Dim the screen for an hour", "dim the screen"),
            ("Stelle Discord bis sechs stumm", "stelle discord stumm"),
            ("Play music until 6 pm.", "play music"),
            ("Play some jazz until six.", "play some jazz"),
            ("Play some jazz for an hour.", "play some jazz"),
            ("Play jazz until it gets dark.", "play jazz"),
            ("Play music until 6 p.m.", "play music"),
            ("Pause the music until tomorrow", "pause the music"),
            ("Close Discord until six.", "close discord"),
            ("Don't wake me for an hour.", "mute yourself"),
            ("Don't bother me until six.", "don't bother me"),
            ("Stop watching me for an hour", "stop watching me"),
            ("Use the small model for an hour", "use the small model"),
            ("Show the clock until ten", "show the clock"),
        ] {
            assert!(held(said).is_some_and(|(kept, secs)| kept == order && (60..=36 * 3600).contains(&secs)), "{said}: {:?}", held(said));
        }
        // Something that ends is an end, too.
        let until = |said: &str| crate::phrasings::route(&crate::wake::canon(said)).filter(|(name, args)| name == TOOL && args["action"] == "for").map(|(_, args)| (args["order"].as_str().unwrap_or_default().to_lowercase(), args["once"]["watch"].as_str().unwrap_or_default().to_string()));
        for (said, order, watch) in [
            ("Turn on do not disturb until the film is over.", "turn on do not disturb", "over"),
            ("Mute Discord until the download is done", "mute discord", "download"),
            ("Do not disturb while I'm playing", "do not disturb", "played"),
            ("Turn on do not disturb while I play", "turn on do not disturb", "played"),
            ("While I'm playing, turn on do not disturb", "turn on do not disturb", "played"),
            ("While the film is running, dim the screen", "dim the screen", "over"),
            ("Mute Firefox while I'm in a call", "mute firefox", "call"),
            ("Do not disturb until the call is over", "do not disturb", "call"),
            ("Pause the music during the meeting", "pause the music", "call"),
            ("Nicht stören, während ich telefoniere", "nicht stören", "call"),
            ("Turn the lights off until the movie is over", "turn the lights off", "over"),
            ("Pause the music until the timer rings", "pause the music", "timer"),
            ("Dim the screen while the film is running", "dim the screen", "over"),
            ("Dim the screen for the rest of the movie", "dim the screen", "over"),
            ("Be quiet until the movie is over", "mute yourself", "over"),
            ("Stelle Discord stumm, bis der Film vorbei ist", "stelle discord stumm", "over"),
            ("Nicht stören, während ich spiele", "nicht stören", "played"),
            ("Keep the PC awake until the download is done", "keep the pc awake", "download"),
        ] {
            assert_eq!(until(said), Some((order.to_string(), watch.to_string())), "{said}");
        }
        for said in ["Play music until I say stop", "Mute Discord until the pizza is done", "What can I do until the film is over?", "I'm busy until the download is done"] {
            assert_eq!(until(said), None, "{said}");
        }
        // "Wait until …, then …" is that order with its moment in front.
        for (said, turned, action) in [
            ("Wait until the song is over, then open the mixer", "when the song is over, open the mixer", "set"),
            ("Wait for the download to finish, then close Steam", "when the download is done, close Steam", "set"),
            ("Wait ten minutes and then open the mixer", "in ten minutes, open the mixer", "set"),
            ("Please wait until six and open the mixer", "at six, open the mixer", "set"),
            ("Warte zehn Minuten und öffne dann den Mixer", "in zehn Minuten, öffne den Mixer", "set"),
            ("Warte, bis das Lied vorbei ist, und öffne den Mixer", "wenn das Lied vorbei ist, öffne den Mixer", "set"),
        ] {
            assert_eq!(waited(said).as_deref(), Some(turned), "{said}");
            let found = crate::phrasings::route(said);
            assert!(matches!(&found, Some((name, args)) if name == TOOL && args["action"] == action), "{said}: {found:?}");
        }
        for said in ["Wait a second, play the other song", "Wait", "Wait for me", "Wait until I'm back", "Wait here and there"] {
            assert_eq!(waited(said), None, "{said}");
        }
        let back = crate::phrasings::route("Wait until I'm back, then play music").unwrap_or_default();
        assert_eq!((back.0.as_str(), back.1["once"].as_bool()), ("whenever_rule", Some(true)), "{back:?}");
        assert_eq!(waited("Wait until it's dark, then turn on night light").as_deref(), Some("when it's dark, turn on night light"));
        assert_eq!(waited("The next time the download is done, open the mixer").as_deref(), Some("when the download is done, open the mixer"));
        assert!(crate::system_power::request("the next time I leave, lock the PC").is_none(), "not now");
        let film = crate::phrasings::route("Can you wait until the film is over and then dim the screen?").unwrap_or_default();
        assert_eq!((film.0.as_str(), film.1["once"]["watch"].as_str()), (TOOL, Some("over")), "{film:?}");
        for said in ["Play Wait Until Tomorrow", "Play Until It Sleeps", "Keep the PC awake until ten", "Mute the microphone until six", "Add training from 5 until 6 pm to my calendar", "I'm working until six.", "Is the shop open until six?", "Pause the music until I'm done with these 2 emails", "Show the clock until ten and mute Discord", "Open Discord until six"] {
            assert_eq!(held(said), None, "{said}");
        }
        for said in ["Jay, be quiet until I ask you.", "mute for ten minutes", "Keep the PC awake for two hours", "set a timer for ten minutes", "stop the music in 20 minutes", "search for an hour glass", "what is the weather for the next hour"] {
            assert_eq!(held(said), None, "{said}");
        }
    }

    #[test]
    fn of_two_orders_for_a_while_the_later_end_goes_back_to_before_both() {
        let _dock = crate::hud_dock::test_lock();
        let _kit = crate::kit::test_lock();
        forget_all();
        let now = at(17, 0);
        let look = |palette: &str| crate::interface::InterfaceSettings { hud_palette: palette.into(), ..Default::default() };
        let back = |was: &str, level: f32, made: f32| {
            let levels = json!([{"name": "Master", "level": level, "muted": null, "made": [made, false]}]);
            crate::undo::Step { done: "it is as it was", interface: Some(look(was)), made: None, windows: Vec::new(), widgets: Vec::new(), calls: vec![("control_audio_mixer", json!({"action": "put_levels", "levels": levels}))] }
        };
        keep_back("make it red and quiet", 600, None, back("mono", 0.8, 0.2), look("red"), "Done.", now).unwrap();
        keep_back("make it blue and loud", 3600, None, back("red", 0.2, 0.9), look("blue"), "Done.", now).unwrap();
        assert_eq!(backs_due(at(17, 10)).len(), 1);
        // (In the store as well: a restart before its end changes nothing of it.)
        assert_eq!(load_at(at(17, 20)), (Vec::new(), Vec::new()));
        let ends = backs_due(at(18, 0));
        assert_eq!((ends.len(), ends[0].1.interface.as_ref().unwrap().hud_palette.as_str()), (1, "mono"));
        // … also when he was off while both of them ended.
        keep_back("make it red and quiet", 600, None, back("mono", 0.8, 0.2), look("red"), "Done.", now).unwrap();
        keep_back("make it blue and loud", 3600, None, back("red", 0.2, 0.9), look("blue"), "Done.", now).unwrap();
        let late = backs_due(at(23, 0));
        assert_eq!(late.iter().map(|(_, step, _)| step.interface.as_ref().unwrap().hud_palette.as_str()).collect::<Vec<_>>(), ["mono", "mono"]);
        assert!(crate::kit::list(KIND).is_empty());
        assert!((ends[0].1.calls[0].1["levels"][0]["level"].as_f64().unwrap() - 0.8).abs() < 0.001);
        // One within the other: the shorter one's end is the longer one's beginning, as before.
        keep_back("make it red", 3600, None, back("mono", 0.8, 0.2), look("red"), "Done.", now).unwrap();
        keep_back("make it blue", 600, None, back("red", 0.2, 0.9), look("blue"), "Done.", now).unwrap();
        assert_eq!(backs_due(at(17, 10))[0].1.interface.as_ref().unwrap().hud_palette, "red");
        assert_eq!(backs_due(at(18, 0))[0].1.interface.as_ref().unwrap().hud_palette, "mono");
        forget_all();
    }

    #[test]
    fn the_end_of_an_order_for_a_while_waits_is_listed_and_falls_due_once() {
        let _dock = crate::hud_dock::test_lock();
        let _kit = crate::kit::test_lock();
        forget_all();
        let now = at(17, 0);
        let step = crate::undo::Step { done: "the theme is as it was", interface: Some(Default::default()), made: None, windows: Vec::new(), widgets: Vec::new(), calls: Vec::new() };
        let said = keep_back("make the HUD red", 3600, None, step.clone(), Default::default(), "Theme: red.", now).expect("kept");
        assert!(said.starts_with("Theme: red.\nUntil 18:00: then it is as it was.") && said.ends_with("Spoken: For one hour, Sir."), "{said}");
        assert_eq!(planned(), [(at(18, 0), "the end of \u{201C}make the HUD red\u{201D}".to_string())]);
        assert!(run_at(&json!({"action": "list"}), now).unwrap().contains("18:00  \u{00B7}  the end of \u{201C}make the HUD red\u{201D}"));
        // A new version restarts him: the end waits on with its way back. Hours later it still puts a setting back, while
        // no music begins by itself.
        for hour in [17, 23] {
            assert_eq!(load_at(at(hour, 30)), (Vec::new(), Vec::new()));
            assert_eq!(waiting(|w| w.planned[0].back.clone()).map(|back| back.0), Some(step.clone()));
        }
        let plays = crate::undo::Step { done: "the music plays again", interface: None, made: None, windows: Vec::new(), widgets: Vec::new(), calls: vec![("control_music", json!({"action": "resume"}))] };
        keep_back("pause the music", 600, None, plays.clone(), Default::default(), "Paused.", now).expect("kept");
        assert_eq!((load_at(at(17, 15)), planned().len()), ((Vec::new(), Vec::new()), 2), "a moment late it plays again");
        assert_eq!(load_at(at(17, 25)), (Vec::new(), vec![("17:10".to_string(), "pause the music".to_string())]));
        assert_eq!(planned().len(), 1);
        // Its time is not an order's: it is never run as if Sir had said it.
        assert_eq!(fall_due(at(18, 1)), (vec![], None));
        let due = backs_due(at(18, 1));
        assert_eq!(due.len(), 1);
        assert_eq!((due[0].0.as_str(), &due[0].1), ("make the HUD red", &step));
        assert!(backs_due(at(18, 2)).is_empty() && crate::kit::list(KIND).is_empty(), "it falls due once");
        // One that lasts until something has happened ends then, or when that will not happen any more.
        for ends in [true, false] {
            let once = Some(("when your download is done".to_string(), 0));
            waiting(|w| w.planned.push(Planned { key: "1".into(), due: now + Span::days(36_500), order: "mute Discord".into(), back: Some(Box::new((step.clone(), Default::default()))), power: None, once }));
            assert_eq!(lines(1), ["the end of \u{201C}mute Discord\u{201D} when your download is done"]);
            assert!(backs_due(now).is_empty());
            if ends {
                happened(&["1".to_string()], false, now);
            } else {
                assert!(called_off(&["1".to_string()]).is_empty(), "no order is dropped");
            }
            assert!(due_now().is_empty(), "an end is never run as an order");
            assert_eq!(backs_due(Local::now().max(now)).len(), 1);
        }
        crate::kit::put(KIND, "2", &json!({"order": "mute Discord", "once": "when your download is done", "back": true})).unwrap();
        let (missed, kept) = load_at(now);
        assert!(missed.is_empty());
        // What was to last until a download nobody watches any more ends at once; where that would start something, it stays.
        for (back, ends) in [(&step, 1), (&plays, 0)] {
            crate::kit::put(KIND, "3", &json!({"order": "be quiet", "once": "when your download is done", "back": true, "step": back.kept(), "made": crate::interface::InterfaceSettings::default()})).unwrap();
            assert_eq!(load_at(now), (Vec::new(), Vec::new()));
            assert_eq!(unwatched(now), (if ends == 1 { Vec::new() } else { vec![("when your download is done".to_string(), "be quiet".to_string())] }, Vec::new()));
            assert_eq!(backs_due(now).len(), ends);
        }
        assert_eq!(kept_line(&kept).as_deref(), Some("Since I was restarted, Sir, the end of \u{201C}mute Discord\u{201D} (when your download is done) is dropped: it stays as it is."));
        // "Cancel that" right after drops the end: it stays as it is.
        // A recording that has ended has no end planned any more, and nothing of it is left to undo.
        let recorder = crate::undo::Step { done: "the recording is saved", interface: None, made: None, windows: Vec::new(), widgets: Vec::new(), calls: vec![(crate::screen_recorder::TOOL, json!({"action": "stop"}))] };
        keep_back("record my screen", 600, None, recorder, Default::default(), "Recording.", now).unwrap();
        ended("another_tool");
        assert_eq!(crate::kit::list(KIND).len(), 1);
        ended(crate::screen_recorder::TOOL);
        assert!(crate::kit::list(KIND).is_empty() && backs_due(now + Span::hours(1)).is_empty());
        keep_back("show the radar", 600, None, step, Default::default(), "Radar.", now).unwrap();
        assert_eq!(cancel_just_made("cancel that"), Some(json!({"action": "cancel", "which": "last"})));
        assert!(run_at(&json!({"action": "cancel", "which": "last"}), now).unwrap().starts_with("No longer planned: the end of \u{201C}show the radar\u{201D} at 17:10."));
        assert!(planned().is_empty());
        forget_all();
        crate::kit::close_text(BLOCK);
    }

    #[test]
    fn the_planned_orders_are_asked_about_and_cancelled_in_his_words() {
        let _dock = crate::hud_dock::test_lock();
        let _kit = crate::kit::test_lock();
        forget_all();
        let phrase = |said: &str| command(&crate::intents::normalize_phrase(said));
        for said in ["What is scheduled?", "what's scheduled", "What have you got planned?", "what is planned", "show me the scheduled orders", "is anything scheduled?", "Was ist geplant?", "Was hast du geplant?", "zeig mir die geplanten Befehle"] {
            assert_eq!(phrase(said), Some(json!({"action": "list"})), "{said}");
            assert!(matches!(crate::intents::parse(said), Some(Intent::Tool { name: TOOL, .. })), "{said}");
        }
        for said in ["cancel everything scheduled", "Cancel everything that is scheduled.", "cancel all scheduled orders", "drop everything planned", "Streich alles Geplante", "lösche alle geplanten Befehle"] {
            assert_eq!(phrase(said), Some(json!({"action": "cancel", "which": "all"})), "{said}");
        }
        assert_eq!(phrase("cancel the scheduled music"), Some(json!({"action": "cancel", "about": "music"})));
        assert_eq!(phrase("streich die geplante Musik"), Some(json!({"action": "cancel", "about": "musik"})));
        assert_eq!(phrase("cancel the second scheduled order"), Some(json!({"action": "cancel", "number": 2})));
        // "The second one" means one of these only while their list is fresh.
        assert_eq!(phrase("cancel the second one"), None);
        assert_eq!(cancel_just_made("cancel that"), None, "nothing was put off");
        run_at(&json!({"action": "set", "order": "Play music", "in_s": 60}), at(18, 2)).unwrap();
        assert_eq!(phrase("cancel the second one"), Some(json!({"action": "cancel", "number": 2})));
        assert_eq!(phrase("cancel the last one"), Some(json!({"action": "cancel", "which": "last"})));
        assert_eq!(phrase("streich den zweiten"), Some(json!({"action": "cancel", "number": 2})));
        // "Cancel that" right after putting one off drops it; anything else is no cancel.
        for said in ["Cancel that.", "never mind", "Vergiss es"] {
            assert_eq!(cancel_just_made(said), Some(json!({"action": "cancel", "which": "last"})), "{said}");
        }
        assert_eq!(cancel_just_made("cancel the timer"), None);
        assert!(matches!(crate::brain::fast_as_said("cancel that"), Some(Fast::Intent(Intent::Tool { name: TOOL, .. }))));
        run_at(&json!({"action": "cancel", "which": "last"}), at(18, 2)).unwrap();
        assert_eq!(cancel_just_made("cancel that"), None, "it is gone already");
        assert!(matches!(crate::brain::fast_as_said("cancel that"), Some(Fast::Other)), "the conversation's cancel again");
        // Talk about plans and the timetable is nobody's list.
        for said in ["what is planned for tomorrow", "what's on the schedule", "cancel the plan", "my schedule", "I planned a trip"] {
            assert_eq!(phrase(said), None, "{said}");
        }
        forget_all();
    }

    #[test]
    fn a_silent_order_gets_a_word_first_and_a_test_session_leaves_the_pc_alone() {
        let _dock = crate::hud_dock::test_lock();
        let _kit = crate::kit::test_lock();
        assert!(runs_without_a_word("pause") && runs_without_a_word("mute"));
        assert!(!runs_without_a_word("show the briefing") && !runs_without_a_word("open the mixer"));
        // (Under `cargo test` no app runs and nothing falls due; a scripted session carries
        // one out only where its tools stay inside J.A.I.)
        assert!(may_run_here() || crate::platform::in_test_session());
        assert!(crate::kit::stays_inside(TOOL, &json!({"action": "set"})) && crate::kit::is_tool(TOOL));
    }
}
