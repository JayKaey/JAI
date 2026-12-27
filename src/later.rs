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
//! says that it has `happened`. Such an order does not outlive a restart: what it waited for is
//! no longer watched, and he says so.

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
    const DAY: &str = "tonight|this evening|this afternoon|this morning|today|tomorrow morning|tomorrow evening|tomorrow afternoon|tomorrow";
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
        let now = Local::now().naive_local();
        // ("Montagabend" is Monday, "Sonnabend" is a day.)
        let named = ["morgen", "früh", "nachmittag", "mittag", "abend"].iter().filter(|_| !named.ends_with("sonnabend")).find_map(|part| named.strip_suffix(part)).unwrap_or(named).trim();
        let (hour, minute) = (hour.clamp(0, 23) as u32, minute as u32);
        let day = crate::pim::parse_day(named, now.date())?;
        // (A Friday's time that is over, said on that Friday, is the next one's; a date's is over.)
        let weekday = named.split(' ').any(|word| word.len() >= 6 && crate::pim::weekday_named(word).is_some());
        let over = weekday && day == now.date() && NaiveTime::from_hms_opt(hour, minute, 0)? <= now.time();
        return Some((When::On { day: if over { day + Span::days(7) } else { day }, hour, minute }, tongue));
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
                let first = now.date_naive() + Span::days(i64::from(tomorrow));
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
    "in", "at", "um", "after", "nach", "tonight", "today", "tomorrow", "this", "heute", "morgen", "on", "next", "am", "nächsten", "kommenden", "diesen",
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
    let all = toks(text);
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
    if begins(first) {
        if let Some((to, when)) = (first + 1..=(first + LONGEST).min(last - 1)).rev().find_map(|to| when_of(&joined(first, to)).map(|(when, _)| (to, when))) {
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
    if after_verb < last && begins(after_verb) {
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
    static REPEATS: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"(?i)\b(?:every|each|jeden|jede|jedes)\s+(?:single\s+|other\s+|second\s+|zweiten\s+)?(?:day|morning|noon|afternoon|evening|night|week|weekday|weekend|month|tag|morgen|abend|nacht|woche|werktag|{DAYS})\b|\b(?:täglich|werktags|(?:on\s+)?weekdays|(?:on\s+)?weekends)\b|^(?:daily|nightly)\b|\b(?:daily|nightly)$")));
    static LAST: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"(?i)\b(?:on|am|next|this|nächsten|kommenden)\s+(?:the\s+)?(?:\S+\s+){{0,3}}?(?:{DAYS}|[0-9]{{1,2}}(?:st|nd|rd|th|\.)|(?:{MONTHS})(?:\s+[0-9]{{1,2}})?)$")));
    static FIRST: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"(?i)^(?:(?:on|am)\s+)?(?:{DAYS})\b")));
    REPEATS.is_match(rest) || if leads { FIRST.is_match(rest) } else { LAST.is_match(rest) }
}

/// An order for a day, or for later, whose hour he did not say ("open Discord tomorrow morning",
/// "shut down the PC tonight", "play music every Monday", "spiel morgen Musik"): the question for
/// it, which his answer completes (`missing`). None: it is no such order, or it is understood as
/// it stands ("add a party on Friday", "show me the weather tomorrow").
pub(crate) fn hourless(text: &str) -> Option<Value> {
    const EN: &str = "tonight|this (?:afternoon|evening)|tomorrow(?: morning| afternoon| evening| night)?|every (?:day|morning|afternoon|evening|night|weekday|weekend|monday|tuesday|wednesday|thursday|friday|saturday|sunday)";
    const DE: &str = "heute (?:nachmittag|abend|nacht)|morgen(?: früh| vormittag| nachmittag| abend)?|jeden (?:tag|morgen|abend|werktag|montag|dienstag|mittwoch|donnerstag|freitag|samstag|sonntag)";
    // (How it is said, and how with its hour: a "{}" stands for that.)
    static SHAPES: LazyLock<[(Regex, &[&str]); 6]> = LazyLock::new(|| {
        [
            (re(r"(?i)^(?P<order>.+?),? (?P<day>later(?: on| today| tonight)?|später)$"), &["<order> {}", "<order> in {}", "<order> at {}"]),
            (re(&format!("(?i)^(?P<order>.+?),? (?P<day>{NAMED_EN}|{EN})$")), &["<order> <day> {}", "<order> <day> at {}"]),
            (re(&format!("(?i)^(?P<day>{NAMED_EN}|{EN}),? (?P<order>.+)$")), &["<day> {} <order>", "<day> at {} <order>"]),
            (re(&format!("(?i)^(?P<order>.+?),? (?P<day>{NAMED_DE}|{DE})$")), &["<order> <day> {}", "<order> <day> um {}"]),
            (re(&format!("(?i)^(?P<verb>[a-zäöüß]+) (?P<day>{NAMED_DE}|{DE}) (?P<order>.+)$")), &["<verb> <day> {} <order>", "<verb> <day> um {} <order>"]),
            (re(&format!("(?i)^(?P<day>{NAMED_DE}|{DE}) (?P<order>.+)$")), &["<day> {} <order>", "<day> um {} <order>"]),
        ]
    });
    static WEEKDAY: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:\w+day|\w+tag|mittwoch|sonnabend)\b"));
    static AROUND: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:(?:hey |ok |okay )?jai[,\s]+|please |bitte )+|[\s,]+(?:please|bitte|jai|sir|thanks|thank you|danke)$|[\s.!]+$"));
    if asking() || crate::brain::rewording() || crate::intents::only_asks(text) || crate::reminders::straight(text).is_some() {
        return None;
    }
    // ("Am 31. Dezember": the dot is no sentence's end.)
    let said = AROUND.replace_all(text.trim(), "").replace(". ", " ");
    SHAPES.iter().enumerate().find_map(|(shape, (pattern, ways))| {
        let c = pattern.captures(&said)?;
        let part = |name: &str| c.name(name).map_or("", |part| part.as_str()).trim();
        let (day, bare) = (part("day"), format!("{} {}", part("verb"), part("order")));
        let bare = bare.trim();
        // (A bare weekday may be a song's, "Blue Monday"; a verb alone is no order, "play tomorrow"; and
        // "every day at 7:30 open my calendar" has its hour.)
        if WEEKDAY.is_match(day) || !bare.contains(' ') || clause_in(bare) {
            return None;
        }
        let full = |way: &str| way.replace("<verb>", part("verb")).replace("<day>", day).replace("<order>", part("order"));
        let probe = full(ways[1]).replace("{}", if shape == 0 { "8 minutes" } else { "8" });
        let power = crate::system_power::request(&probe).is_some_and(|(_, ahead)| ahead.is_some());
        let tool = if power || order(&probe).is_some_and(|args| args["action"] == "set") {
            TOOL
        } else if crate::kit_notes::rule_command(&crate::intents::normalize_phrase(&probe)).is_some_and(|args| args["action"] == "add") {
            "whenever_rule"
        } else {
            return None;
        };
        ASKING.with(|asking| asking.set(true));
        // (What nobody reads but as a song's name may be one that is called so.)
        let whole = !power && (understood_whole(&said, bare, &crate::ear::words(day)) || matches!(reading(bare), Reading::Call(tool, args) if tool == "control_music" && args["song_name"].is_string()));
        // ("Moon phase tonight" asks about tonight: nothing is to be done at an hour.)
        let looks = matches!(reading(bare), Reading::Call(tool, args) if crate::tools::only_looks(&tool, &args)) && !crate::did_you_mean::looks_like_an_order(bare);
        ASKING.with(|asking| asking.set(false));
        let question = match shape {
            0 => "When, Sir?".to_string(),
            1 | 2 => format!("At what time {}{}, Sir?", day[..1].to_lowercase(), &day[1..]),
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
    let rest = match ["the next ", "the coming ", "die nächsten ", "die nächste "].iter().find_map(|next| rest.strip_prefix(next)) {
        Some("hour") => "an hour",
        Some("half hour") => "half an hour",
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
    // ("18:30" reaches the fast path's phrase as "18 30".)
    static SPACED: LazyLock<Regex> = LazyLock::new(|| re(r"\b(\d{1,2}) (\d{2})\b"));
    let when = |words: &str| when_of(&SPACED.replace(words, "$1:$2"));
    when(&format!("{at} {rest}")).or_else(|| when(rest))?.0.due(now)
}

/// "Turn on night light at sunset", "bis es dunkel wird": the sentence with the clock time that is
/// at Sir's home, the next one. None: nothing of the sun is in it, or he doesn't know the home.
pub(crate) fn by_the_sun(text: &str) -> Option<String> {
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
    let time = at(now.date()).filter(|time| *time > now.time()).or_else(|| at(now.date().succ_opt()?))?;
    let word = match c.name("en").or(c.name("de"))?.as_str().to_lowercase().as_str() {
        "until" | "till" => "until",
        "before" => "before",
        "bis" | "bis zum" => "bis",
        "vor dem" | "bevor" => "vor",
        "bei" | "wenn" | "sobald" => "um",
        _ => "at",
    };
    let whole = c.get(0)?;
    Some(format!("{}{word} {}{}", &text[..whole.start()], time.format("%H:%M"), &text[whole.end()..]))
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
    if clauses.len() < 2 { known(rest) } else { clauses.iter().all(|(clause, _)| known(clause)) }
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
    is_known(what, &rest).then(|| if wait > 0 { json!({"action": "set", "order": rest, "once": what, "in_s": wait}) } else { json!({"action": "set", "order": rest, "once": what}) })
}

// ----------------------------------------------------------------- is it a delayed order ----

thread_local! {
    /// Set while this thread asks the fast path what a sentence is without this module.
    static ASKING: Cell<bool> = const { Cell::new(false) };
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
        None => crate::brain::fast_as_said(text).as_ref().map_or(Reading::Nothing, of),
    }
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
    ("open_jai_view", &["view", "name"]),
    ("find_files", &["query"]),
    ("open_website", &["platform_or_url", "target_or_query"]),
    ("desk_layout", &["name"]),
    ("type_snippet", &["name"]),
    ("manage_stark_protocol", &["protocol_name"]),
    ("manage_voice_macro", &["name"]),
    ("configure_interface", &["theme", "load_theme", "hud_palette", "accent_color"]),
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
    let holds = |value: &str| {
        let words = kept(&crate::ear::words(value));
        // (A song of his that is really called that is what he asked for.)
        words.windows(clause.len()).any(|window| window == clause) && !(tool == "control_music" && crate::music::quick_lookup(value).is_some())
    };
    keys.iter().any(|key| match &args[*key] {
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
    // ("Sei eine Stunde still", "stör mich bis sechs nicht": the end stands in the middle.)
    static MIDDLE: LazyLock<Regex> = LazyLock::new(|| {
        re(r"(?i)^(?P<verb>(?:(?:jai|jay|bitte)[\s,]+)*(?:sei|bleib|sprich|störe? mich|lass mich))(?: bitte)? (?P<span>(?:für )?(?:eine|\d+|zwei|drei|vier|fünf|zehn|fünfzehn|zwanzig|dreißig)(?: halbe| viertel)? ?(?:stunden?|viertelstunde|minuten)|bis .+?)(?: lang)? (?P<rest>still|ruhig|leise|nicht|in ruhe)[\s.!]*$")
    });
    let turned = MIDDLE.captures(text).map(|c| format!("{} {} {}{}", &c["verb"], &c["rest"], if ["bis ", "für "].iter().any(|word| c["span"].to_lowercase().starts_with(word)) { "" } else { "für " }, &c["span"]));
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
    } else if let Some(found) = clause(text) {
        Some(decide(text, &found))
    } else {
        span_clause(text).or_else(|| until_clause(text)).map(|found| decide_span(text, &found))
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
    if crate::intents::only_asks(text) || tells(text) || tells(rest) || crate::system_power::power_request(text).is_some() || crate::system_power::power_request(rest).is_some() {
        return None;
    }
    let ctx = crate::intent_engine::ReflexContext::live();
    let clauses = crate::compound_planner::clauses(rest);
    if clauses.len() >= 2 {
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
    if !matches!(reading(rest), Reading::Call(ref tool, _) if order(tool)) && crate::listening_lock::parse(rest).is_none() {
        return None;
    }
    // … and with it, nothing that is understood as it stands.
    if understood_whole(text, rest, &found.words) {
        return None;
    }
    Some(found.when.args(rest))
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

/// "Be quiet", "don't talk": his voice is off as long as he says ("for an hour", "until six").
static HUSH: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:please |bitte )?(?:(?:be|stay|keep|remain) (?:quiet|silent)|shut up|(?:do not|don['’]?t) wake me(?: up)?|weck mich nicht(?: auf)?|(?:do not|don['’]?t) (?:(?:talk|speak)(?: to me)?|say (?:anything|a word)|make (?:a|any) (?:sound|noise)s?)|stop (?:talking|speaking)|(?:sei|bleib) (?:still|leise|ruhig)|sprich nicht|sag nichts)[.!]?$"));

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
    let ends = until(&c["words"], now).or_else(|| {
        // ("Until I'm done with these 2 emails" is no time.)
        let at = crate::listening_lock::hours_in_figures(&format!("at {}", &c["end"]));
        let (end, timed) = crate::pim::parse_datetime(&at, now.naive_local()).filter(|_| at.split_whitespace().all(crate::integration_router::when_word))?;
        // ("Until tomorrow": till seven in the morning.)
        let end = Local.from_local_datetime(&(end + Span::hours(if timed { 0 } else { 7 }))).earliest()?;
        [end, end + Span::days(1)].into_iter().find(|end| *end > now)
    })?;
    // (Rounded up: at 18:00, not at 17:59.)
    let secs = ((ends - now).num_milliseconds() + 999) / 1000;
    let rest = format!("{}{}", &c["order"], c.name("last").map_or("", |last| last.as_str()));
    (60 < secs && secs <= 36 * 3600).then(|| Clause { when: When::In(secs), rest, words: crate::ear::words(&c["words"]), leads: false })
}

/// What a sentence asks of the orders that wait, as the arguments of `scheduled_order`: one
/// more to be put off, the one just put off dropped again, or their list and the orders that
/// drop them in so many words. The brain asks this before every other router (`run_turn`,
/// `fast_before_the_parser`): "what is scheduled" would otherwise be the calendar's, "cancel
/// that" the conversation's.
pub fn route(text: &str) -> Option<Value> {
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
    /// due, and the interface as the order made it (`hold`). Held while he runs, never stored.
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
/// So is the end of an order that was to last a while: its way back did not outlive him.
pub fn load() {
    let (missed, kept, unwatched) = load_at(Local::now());
    let lines: Vec<String> = [missed_line(&missed), kept_line(&kept), unwatched_line(&unwatched)].into_iter().flatten().collect();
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

/// What is still ahead is kept; what fell due meanwhile is taken out of the store and returned
/// (missed), and so is every end of an order that was to last a while (kept as it is) and
/// every order that waited for something to happen (its words).
#[allow(clippy::type_complexity)]
fn load_at(now: DateTime<Local>) -> (Vec<(DateTime<Local>, String)>, Vec<(DateTime<Local>, String)>, Vec<String>) {
    let mut unwatched: Vec<String> = Vec::new();
    let mut ahead: Vec<Planned> = Vec::new();
    let mut missed: Vec<(DateTime<Local>, String)> = Vec::new();
    let mut kept: Vec<(DateTime<Local>, String)> = Vec::new();
    for (key, value, _) in crate::kit::list(KIND) {
        // (What he waited for is no longer watched: told as an order he did not carry out.)
        if let Some(told) = value["once"].as_str() {
            crate::kit::remove(KIND, &key);
            unwatched.push(format!("\u{201C}{}\u{201D} {told}", value["order"].as_str().unwrap_or_default()));
            continue;
        }
        let entry = value["order"].as_str().zip(value["due_ms"].as_i64().and_then(|ms| Local.timestamp_millis_opt(ms).single()));
        if value["back"] == true {
            crate::kit::remove(KIND, &key);
            kept.extend(entry.map(|(order, due)| (due, order.to_string())));
            continue;
        }
        match entry {
            Some((order, due)) if due > now => ahead.push(Planned { key, due, order: order.to_string(), back: None, power: crate::system_power::power_request(order), once: None }),
            Some((order, due)) => {
                crate::kit::remove(KIND, &key);
                missed.push((due, order.to_string()));
            }
            None => {
                crate::kit::remove(KIND, &key);
            }
        }
    }
    ahead.sort_by_key(|p| p.due);
    missed.sort_by_key(|(due, _)| *due);
    kept.sort_by_key(|(due, _)| *due);
    waiting(|w| w.planned = ahead);
    (missed, kept, unwatched)
}

/// What he says of the orders whose moment nobody watches for after a restart.
fn unwatched_line(orders: &[String]) -> Option<String> {
    (!orders.is_empty()).then(|| format!("Since I was restarted, Sir, I no longer wait to do this: {}.", orders.join("; ")))
}

/// What he says of the orders whose end a restart dropped: they stay as they are.
fn kept_line(kept: &[(DateTime<Local>, String)]) -> Option<String> {
    let told = |(due, order): &(DateTime<Local>, String)| format!("\u{201C}{}\u{201D} ({})", order, due.format("%H:%M"));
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
        1 => format!("{} tomorrow", due.format("%H:%M")),
        2..=6 => format!("{} on {}", due.format("%H:%M"), due.format("%A")),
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
        Some("for") => hold(ctx, args).await,
        Some("back_now") => back_now(ctx).await,
        // ("Open Discord tomorrow morning": at what time?)
        Some("ask") => crate::missing::run(args),
        // ("When the timer is done": the time it rings is known.)
        Some("set") if args["once"]["watch"] == "timer" => {
            let left = ctx.widgets.rings_in(args["once"]["target"].as_str().unwrap_or("")).ok_or("I see no such timer running, Sir.")?;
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
    let order = args["order"].as_str().unwrap_or("").trim().to_string();
    let secs = args["for_s"].as_i64().filter(|secs| (1..=FARTHEST).contains(secs)).ok_or("I did not catch for how long, Sir.")?;
    ASKING.with(|asking| asking.set(true));
    let read = reading(&order);
    ASKING.with(|asking| asking.set(false));
    let Reading::Call(tool, call) = read else { return Err(format!("I do not know how to \u{201C}{order}\u{201D}, Sir.")) };
    if !crate::undo::has_way_back(&tool, &call) {
        return Err("That is nothing I could take back by myself, Sir.".to_string());
    }
    if waiting(|w| w.planned.len()) >= MOST {
        return Err(format!("{MOST} orders are waiting already, Sir, and that is as many as I keep."));
    }
    let setting = tool == crate::pc_settings::TOOL;
    // (Plasma ends its do not disturb by itself, also when he is closed meanwhile.)
    let ends = Local::now() + Span::seconds(secs);
    let by_itself = cfg!(target_os = "linux") && setting && call["id"] == "do_not_disturb" && call["value"] == "on";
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
    let Some(mut step) = back else { return Ok(outcome.output) };
    // (The mixer's own undo takes back its latest change, whatever it is by then: these levels.)
    for (tool, args) in &mut step.calls {
        if *tool == "control_audio_mixer" && args["action"] == "undo_last" {
            *args = json!({"action": "put_levels", "levels": crate::audio_mixer::last_levels()});
        }
    }
    let done = outcome.output.split("\nSpoken: ").next().unwrap_or("").trim().to_string();
    keep_back(&order, secs, step, after.interface, &done, Local::now())
}

/// "Shut down the PC when the download is done": the order is kept, and `watch_and_tell` looks
/// for what it waits for. Nothing is asked first, not for the PC's power either: that is
/// announced a minute before, with its way out (`Jai::announce_power`).
async fn wait_for(args: &Value, now: DateTime<Local>) -> Result<String, String> {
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
    crate::kit::put(KIND, &key, &json!({"order": order, "once": told}))?;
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
            let wait = w.planned[at].once.take().map_or(0, |(_, wait)| wait);
            if wait == 0 && !w.planned[at].power.is_some_and(|action| action.is_announced()) {
                let p = w.planned.remove(at);
                w.now.push((p.order.clone(), quiet));
                gone.push(p);
            } else {
                w.planned[at].due = now + AHEAD.max(Span::seconds(wait));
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
/// words.
pub fn called_off(keys: &[String]) -> Vec<String> {
    if keys.is_empty() {
        return Vec::new();
    }
    let gone: Vec<Planned> = waiting(|w| {
        let (gone, kept) = w.planned.drain(..).partition(|p| keys.contains(&p.key));
        w.planned = kept;
        gone
    });
    for p in &gone {
        crate::kit::remove(KIND, &p.key);
        tracing::info!("[LATER] '{}' is dropped: it cannot happen any more", p.order);
    }
    show_again();
    gone.into_iter().map(|p| p.order).collect()
}

/// Keeps the way back of an order carried out for `secs` (`hold`).
fn keep_back(order: &str, secs: i64, step: crate::undo::Step, made: crate::interface::InterfaceSettings, done: &str, now: DateTime<Local>) -> Result<String, String> {
    let due = now + Span::seconds(secs);
    let key = crate::kit::stamp();
    crate::kit::put(KIND, &key, &json!({"order": order, "due_ms": due.timestamp_millis(), "back": true}))?;
    waiting(|w| {
        w.planned.push(Planned { key: key.clone(), due, order: order.to_string(), back: Some(Box::new((step, made))), power: None, once: None });
        w.planned.sort_by_key(|p| p.due);
        w.last_set = Some((key, Instant::now()));
    });
    tracing::info!("[LATER] '{order}' lasts until {}", due.format("%Y-%m-%d %H:%M:%S"));
    show_again();
    Ok(say(format!("{done}\nUntil {}: then it is as it was.", clock(due, now)), lasting(secs, due, now)))
}

/// "For one hour, Sir.", or for an order that was given its end: "Until 18:00, Sir."
fn lasting(secs: i64, due: DateTime<Local>, now: DateTime<Local>) -> String {
    if secs % 60 == 0 || secs < 600 { format!("For {}, Sir.", span_words(secs)) } else { format!("Until {}, Sir.", clock(due, now)) }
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
        let day = crate::pim::parse_day(day, now.date_naive()).expect("a day");
        let over = day == now.date_naive() && NaiveTime::from_hms_opt(hour, minute, 0).expect("a time") <= now.time();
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
        assert_eq!(hourless("play music every Monday").map(|asked| asked["tool"].clone()), Some(json!("whenever_rule")));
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
        // … and the end of an order that was to last an hour: its way back did not outlive him.
        crate::kit::put(KIND, "4", &json!({"order": "make the HUD red", "due_ms": at(18, 30).timestamp_millis(), "back": true})).unwrap();
        // … and one that waited for something nobody watches for any more.
        crate::kit::put(KIND, "5", &json!({"order": "shut down the PC", "once": "when your download is done"})).unwrap();
        let (missed, kept, unwatched) = load_at(now);
        assert_eq!(unwatched_line(&unwatched).as_deref(), Some("Since I was restarted, Sir, I no longer wait to do this: \u{201C}shut down the PC\u{201D} when your download is done."));
        assert_eq!(missed, [(at(17, 30), "Play music".to_string()), (at(18, 0), "close the board".to_string())]);
        assert_eq!(kept, [(at(18, 30), "make the HUD red".to_string())]);
        assert_eq!(planned(), [(at(19, 0), "open the mixer".to_string())], "what is still ahead waits on");
        assert_eq!(crate::kit::list(KIND).len(), 1, "what was missed is out of the store: it is told once");
        assert_eq!(fall_due(now), (vec![], None), "nothing that was missed runs late");
        assert_eq!(missed_line(&missed).as_deref(), Some("While I was off, Sir, 2 orders of yours fell due and were not carried out: \u{201C}Play music\u{201D} at 17:30, and \u{201C}close the board\u{201D} at 18:00."));
        assert_eq!(missed_line(&missed[..1]).as_deref(), Some("While I was off, Sir, an order of yours fell due and was not carried out: \u{201C}Play music\u{201D} at 17:30."));
        assert_eq!(kept_line(&kept).as_deref(), Some("Since I was restarted, Sir, the end of \u{201C}make the HUD red\u{201D} (18:30) is dropped: it stays as it is."));
        assert!(load_at(now) == (Vec::new(), Vec::new(), Vec::new()) && missed_line(&[]).is_none() && kept_line(&[]).is_none() && unwatched_line(&[]).is_none(), "a second start has nothing to tell");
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
        for said in ["Play Wait Until Tomorrow", "Play Until It Sleeps", "Keep the PC awake until ten", "Mute the microphone until six", "Add training from 5 until 6 pm to my calendar", "I'm working until six.", "Is the shop open until six?", "Pause the music until I'm done with these 2 emails", "Show the clock until ten and mute Discord", "Open Discord until six"] {
            assert_eq!(held(said), None, "{said}");
        }
        for said in ["Jay, be quiet until I ask you.", "mute for ten minutes", "Keep the PC awake for two hours", "set a timer for ten minutes", "stop the music in 20 minutes", "search for an hour glass", "what is the weather for the next hour"] {
            assert_eq!(held(said), None, "{said}");
        }
    }

    #[test]
    fn the_end_of_an_order_for_a_while_waits_is_listed_and_falls_due_once() {
        let _dock = crate::hud_dock::test_lock();
        let _kit = crate::kit::test_lock();
        forget_all();
        let now = at(17, 0);
        let step = crate::undo::Step { done: "the theme is as it was", interface: Some(Default::default()), made: None, windows: Vec::new(), widgets: Vec::new(), calls: Vec::new() };
        let said = keep_back("make the HUD red", 3600, step.clone(), Default::default(), "Theme: red.", now).expect("kept");
        assert!(said.starts_with("Theme: red.\nUntil 18:00: then it is as it was.") && said.ends_with("Spoken: For one hour, Sir."), "{said}");
        assert_eq!(planned(), [(at(18, 0), "the end of \u{201C}make the HUD red\u{201D}".to_string())]);
        assert!(run_at(&json!({"action": "list"}), now).unwrap().contains("18:00  \u{00B7}  the end of \u{201C}make the HUD red\u{201D}"));
        assert_eq!(crate::kit::list(KIND)[0].1["back"], true, "the store knows it is an end: a restart drops it");
        // Its time is not an order's: it is never run as if Sir had said it.
        assert_eq!(fall_due(at(18, 1)), (vec![], None));
        let due = backs_due(at(18, 1));
        assert_eq!(due.len(), 1);
        assert_eq!((due[0].0.as_str(), &due[0].1), ("make the HUD red", &step));
        assert!(backs_due(at(18, 2)).is_empty() && crate::kit::list(KIND).is_empty(), "it falls due once");
        // "Cancel that" right after drops the end: it stays as it is.
        keep_back("show the radar", 600, step, Default::default(), "Radar.", now).unwrap();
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
