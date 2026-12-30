//! What Sir reads and writes, caught for him. A message or an e-mail that names a day and a time
//! ("dinner at mom's Saturday at 7") is offered for his calendar, with who wrote it; one where he
//! promises something ("I'll send it tomorrow") or is asked for something ("can you send me the
//! photos by Friday?") is offered as a reminder. He only offers: the order stands on the HUD for a
//! minute, and Sir's "yes" carries it out through the same order Sir would say himself.

use chrono::{Duration as Span, Local, NaiveDateTime, NaiveTime, Timelike};
use crate::pattern::Regex;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

/// What was caught: the order a "yes" carries out and the line the HUD keeps.
#[derive(Debug, PartialEq)]
pub struct Caught {
    pub order: String,
    pub line: String,
}

/// How long the offer waits for his "yes".
const WAIT: Duration = Duration::from_secs(60);

/// Something Sir read (`mine` false: `from` wrote it) or wrote himself (to `from`): what it holds
/// is offered, once; whether it was. Nothing is offered in a test or a scripted session.
pub fn heard(text: &str, from: &str, mine: bool) -> bool {
    if cfg!(test) || crate::platform::in_test_session() || crate::live_self_tester::dry() {
        return false;
    }
    let Some(c) = caught(text, from, mine, Local::now().naive_local()) else { return false };
    static SEEN: Mutex<Vec<String>> = Mutex::new(Vec::new());
    {
        let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
        if seen.contains(&c.order) {
            return false;
        }
        seen.push(c.order.clone());
        if seen.len() > 50 {
            seen.remove(0);
        }
    }
    crate::hud_notify::record(&c.line, false);
    crate::hud_lines::offer_quietly(&c.order, WAIT);
    true
}

/// The first promise, request or appointment in `text`, as an order and a line.
pub fn caught(text: &str, from: &str, mine: bool, now: NaiveDateTime) -> Option<Caught> {
    if text.trim().is_empty() || text.len() > 2000 {
        return None;
    }
    let from = who(from);
    sentences(text).iter().find_map(|s| promise(s, &from, mine, now).or_else(|| appointment(s, &from, mine, now)))
}

/// A sender as a name: "Max Mustermann <max@example.com>" is Max Mustermann, a bare address its
/// part before the @, a phone number nobody.
fn who(from: &str) -> String {
    let name = from.split('<').next().unwrap_or_default().trim().trim_matches(['"', '\'']).trim();
    let name = if name.is_empty() { from.trim().trim_matches(['<', '>']) } else { name };
    let name = name.split('@').next().unwrap_or_default().trim();
    if name.chars().filter(char::is_ascii_digit).count() > 5 {
        String::new()
    } else {
        name.to_string()
    }
}

/// Sentences: a full stop counts only after a word, so "22.10." and "7.30" stay whole.
fn sentences(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut cur = String::new();
    for (i, &c) in chars.iter().enumerate() {
        cur.push(c);
        let end = matches!(c, '!' | '?' | '\n') || (c == '.' && i > 0 && chars[i - 1].is_alphabetic() && chars.get(i + 1).is_none_or(|n| n.is_whitespace()));
        if end {
            if !cur.trim().is_empty() {
                out.push(cur.trim().to_string());
            }
            cur.clear();
        }
    }
    if !cur.trim().is_empty() {
        out.push(cur.trim().to_string());
    }
    out
}

/// A sentence without its closing mark ("tomorrow." reads as a day; "12.12." keeps its dot).
fn bare(sentence: &str) -> &str {
    let s = sentence.trim().trim_end_matches(['!', '?']).trim_end();
    match s.strip_suffix('.') {
        Some(rest) if rest.ends_with(char::is_alphabetic) => rest,
        _ => s,
    }
}

/// Words that name a day, so "at 7" alone (an hour, not a date) is no appointment.
fn names_a_day(phrase: &str) -> bool {
    static DATE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d{1,2}\.\d{1,2}\.|\d{4}-\d{2}-\d{2}").expect("valid date regex"));
    DATE.is_match(phrase)
        || phrase.split_whitespace().map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase()).any(|w| {
            matches!(w.as_str(), "today" | "tonight" | "tomorrow" | "heute" | "morgen" | "übermorgen" | "uebermorgen")
                || (w.len() >= 5 && crate::pim::weekday_named(&w).is_some())
                || (w.len() >= 4 && crate::pim::month_named(&w).is_some())
        })
}

/// The day and time Sir would say: "today", "tomorrow", "on Friday", "on December 12", with
/// "at 19:00" when a time was named.
fn when_said(at: NaiveDateTime, timed: bool, now: NaiveDateTime) -> String {
    let day = match (at.date() - now.date()).num_days() {
        0 => "today".to_string(),
        1 if crate::pim::is_tomorrow(at.date(), now) => "tomorrow".to_string(),
        1..=6 => format!("on {}", at.format("%A")),
        _ => format!("on {}", at.format("%B %-d")),
    };
    if timed {
        format!("{day} at {}", at.format("%H:%M"))
    } else {
        day
    }
}

/// A message's bare "at 7" is evening, as people write it; "8 for dinner" too.
fn evening(at: NaiveDateTime, phrase: &str, sentence: &str) -> NaiveDateTime {
    static SAID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\d\s*(?:am|pm|a\.m|p\.m|uhr|h\b)|\d:\d|\d\.\d").expect("valid clock regex"));
    static LATE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\b(?:dinner|supper|party|drinks|tonight|evening|abend|abends|abendessen|essen|feier|kino|cinema|movie|film)\b").expect("valid evening regex"));
    let h = at.hour();
    if SAID.is_match(phrase) || h == 0 || h >= 12 || (h > 7 && !LATE.is_match(sentence)) {
        at
    } else {
        at + Span::hours(12)
    }
}

/// Words a title starts with that are not the thing itself ("are you coming to the party").
const FILLER: &[&str] = &[
    "hey", "hi", "hello", "hallo", "so", "i'll", "be", "ok", "okay", "and", "also", "btw", "are", "you", "we", "were", "we're", "i", "i'm", "is", "it's", "it", "there's",
    "there", "coming", "come", "going", "go", "to", "the", "a", "an", "our", "my", "your", "have", "has", "got", "let's", "lets", "wanna", "want", "join",
    "us", "meet", "for", "how", "about", "don't", "dont", "forget", "remember", "reminder", "kommst", "du", "kommt", "ihr", "wir", "haben", "hast", "habt",
    "treffen", "uns", "zum", "zur", "zu", "der", "die", "das", "den", "dem", "ein", "eine", "einen", "unser", "unsere", "vergiss", "nicht", "denk", "an",
    "ist", "gibt", "es", "gehen", "geht", "lass", "lasst", "on", "at", "am", "um",
];
const TRAIL: &[&str] = &["on", "at", "by", "for", "to", "am", "um", "zum", "zur", "and", "und", "with", "mit", "from", "von", "in", "this", "next", "is", "ist"];

/// Words of a title, the filler at both ends cut away.
fn title_of(tokens: &[&str]) -> String {
    let mut words: Vec<String> = tokens.iter().map(|t| t.trim_matches(|c: char| matches!(c, ',' | ';' | ':' | '"' | '!' | '?' | '(' | ')' | '-')).to_string()).filter(|t| !t.is_empty()).collect();
    while words.first().is_some_and(|w| FILLER.contains(&w.to_lowercase().as_str())) {
        words.remove(0);
    }
    while words.last().is_some_and(|w| TRAIL.contains(&w.to_lowercase().as_str()) || FILLER.contains(&w.to_lowercase().as_str())) {
        words.pop();
    }
    let keep = words.len().saturating_sub(6);
    words[keep..].join(" ")
}

/// "Dinner at mom's Saturday at 7": into the calendar, with who wrote it.
fn appointment(sentence: &str, from: &str, mine: bool, now: NaiveDateTime) -> Option<Caught> {
    static EVENT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:dinner|lunch|breakfast|party|meeting|appointment|birthday|wedding|concert|game|match|exam|test|class|training|practice|termin|treffen|geburtstag|hochzeit|konzert|spiel|klausur|prüfung|training|feier|essen|abendessen)\b").expect("valid event regex")
    });
    static PAST: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(?:was|were|had|did|went|war|waren|hatte|hatten|gewesen)\b").expect("valid past regex"));
    if PAST.is_match(sentence) {
        return None;
    }
    let sentence = bare(sentence);
    let tokens: Vec<&str> = sentence.split_whitespace().collect();
    let (a, b, at, timed) = crate::integration_router::when_span(&tokens, now)?;
    let phrase = tokens[a..b].join(" ");
    if !names_a_day(&phrase) || !(timed || EVENT.is_match(sentence)) {
        return None;
    }
    let at = if timed { evening(at, &phrase, sentence) } else { at };
    if at <= now {
        return None;
    }
    let mut title = title_of(&tokens[..a]);
    if title.is_empty() {
        title = title_of(&tokens[b..]);
    } else {
        // The place after the time: "… um 19 Uhr in der Schule", "… at 8 at my place, bring …".
        let lead = tokens[a..b].last().filter(|w| w.eq_ignore_ascii_case("in")).copied();
        let at_place = lead.is_some() || tokens.get(b).is_some_and(|w| matches!(w.to_lowercase().as_str(), "in" | "im" | "bei" | "beim" | "at" | "near"));
        if at_place {
            let mut place: Vec<&str> = lead.into_iter().collect();
            for w in tokens[b..].iter().take(4) {
                place.push(w.trim_end_matches([',', ';', ':']));
                if w.ends_with([',', ';', ':']) {
                    break;
                }
            }
            title = format!("{title} {}", place.join(" "));
        }
    }
    if title.is_empty() {
        title = "Meeting".into();
    }
    let first = from.split_whitespace().next().unwrap_or_default();
    if !from.is_empty() && !title.to_lowercase().contains(&first.to_lowercase()) {
        title = format!("{title} with {from}");
    }
    let title = crate::pim::capitalise(&title);
    let when = when_said(at, timed, now);
    let who = if from.is_empty() { "A message".to_string() } else if mine { format!("You wrote to {from}") } else { format!("{from} wrote") };
    Some(Caught { order: format!("add {title} to my calendar {when}"), line: format!("{who}: {title}, {when}. Into your calendar?") })
}

/// "I'll send it tomorrow" (Sir's own word) or "can you send me the photos by Friday?" (asked of
/// him): a reminder, on the day, with who it is for.
fn promise(sentence: &str, from: &str, mine: bool, now: NaiveDateTime) -> Option<Caught> {
    static PROMISE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:i'?ll|i will|i'?m going to|i am going to|i'?m gonna|i can|let me|(?P<de>ich werde|ich werd|ich))\s+(?P<what>.+)$").expect("valid promise regex")
    });
    static ASKED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:can you|could you|would you|will you|please|pls|don'?t forget to|remember to|(?P<de>kannst du|könntest du|koenntest du|würdest du|wuerdest du|bitte|vergiss nicht,?\s*|denk(?:e)? (?:daran|dran),?\s*))\s+(?P<what>.+)$")
            .expect("valid request regex")
    });
    // What Sir does in German: the verb stays with what is done ("ich schicke dir morgen …").
    static GERMAN_DEED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^(?:schicke|schick|sende|bringe|bring|mache|mach|rufe|ruf|melde|kümmere|kuemmere|gebe|geb|zahle|überweise|ueberweise|kaufe|hole|hol|frage|erledige|schreibe|schreib|besorge|suche|such|werde|werd)\b").expect("valid German deed regex")
    });
    static MEETING: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)^(?:be|come|join|meet|see|go|sein|kommen|komm|treffen|gehen)\b").expect("valid meeting regex"));
    static FORGET: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)forget|remember|vergiss|denk").expect("valid forget regex"));
    let sentence = bare(sentence);
    let c = if mine { PROMISE.captures(sentence) } else { ASKED.captures(sentence) }?;
    let german = c.name("de").is_some();
    let what = c.name("what")?.as_str();
    // "Ich habe morgen Schule": only a deed is a promise; "I'll be there" is an appointment.
    if (mine && german && !c[0].to_lowercase().starts_with("ich werd") && !GERMAN_DEED.is_match(what)) || MEETING.is_match(what) {
        return None;
    }
    let tokens: Vec<&str> = what.split_whitespace().collect();
    let span = crate::integration_router::when_span(&tokens, now);
    static LATER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(?:later|soon|asap|später|spaeter|gleich|bald|nachher)\b").expect("valid later regex"));
    let (due, said) = match span {
        Some((a, b, at, timed)) if names_a_day(&tokens[a..b].join(" ")) => {
            let at = if timed { evening(at, &tokens[a..b].join(" "), sentence) } else { at.date().and_time(NaiveTime::from_hms_opt(9, 0, 0)?) };
            if at > now {
                (Some((a, b)), when_said(at, true, now))
            } else if at.date() == now.date() {
                (Some((a, b)), "in 2 hours".to_string())
            } else {
                return None;
            }
        }
        _ if LATER.is_match(what) || FORGET.is_match(&c[0]) => (None, "in 2 hours".to_string()),
        _ => return None,
    };
    const DROP: &[&str] = &["by", "until", "till", "before", "bis", "vor", "later", "soon", "asap", "später", "spaeter", "gleich", "bald", "nachher", "please", "pls", "bitte", "ok", "okay", "then", "dann", "noch", "mal"];
    let mut words: Vec<String> = Vec::new();
    let mut named = false;
    for (i, t) in tokens.iter().enumerate() {
        if due.is_some_and(|(a, b)| i >= a && i < b) {
            continue;
        }
        let bare = t.trim_matches(|c: char| !c.is_alphanumeric() && c != '\'').to_lowercase();
        if bare.is_empty() || DROP.contains(&bare.as_str()) {
            continue;
        }
        let them: &[&str] = if mine { &["you", "ya", "dich", "dir", "euch"] } else { &["me", "mir", "mich", "us", "uns"] };
        if !from.is_empty() && them.contains(&bare.as_str()) {
            words.push(from.to_string());
            named = true;
        } else {
            words.push(t.trim_matches(|c: char| matches!(c, ',' | ';' | ':' | '"' | '!' | '?' | '.')).to_string());
        }
    }
    words.truncate(12);
    let mut deed = words.join(" ");
    if deed.is_empty() {
        return None;
    }
    if !from.is_empty() && !named {
        deed = format!("{deed} {} {from}", if german { "für" } else { "for" });
    }
    let who = if from.is_empty() { "A message".to_string() } else if mine { format!("You promised {from}") } else { format!("{from} asked") };
    Some(Caught { order: format!("remind me {said} to {deed}"), line: format!("{who}: {deed}. A reminder {said}?") })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Datelike, NaiveDate, TimeZone};

    /// Thursday, 3 December 2026, 10:00.
    fn now() -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, 3).unwrap().and_hms_opt(10, 0, 0).unwrap()
    }

    fn order(text: &str, from: &str, mine: bool) -> Option<String> {
        caught(text, from, mine, now()).map(|c| c.order)
    }

    #[test]
    fn a_date_in_a_message_is_offered_for_the_calendar() {
        assert_eq!(order("Hey! Dinner at mom's Saturday at 7?", "Max Mustermann", false).as_deref(), Some("add Dinner at mom's with Max Mustermann to my calendar on Saturday at 19:00"));
        assert_eq!(order("Are you coming to the party tomorrow at 8? Bring snacks", "Max Mustermann", false).as_deref(), Some("add Party with Max Mustermann to my calendar tomorrow at 20:00"));
        assert_eq!(order("Meeting with Max on Monday at 10:30.", "Max Mustermann", false).as_deref(), Some("add Meeting with Max to my calendar on Monday at 10:30"));
        assert_eq!(order("Elternabend am Freitag um 19 Uhr in der Schule", "Erika", false).as_deref(), Some("add Elternabend in der Schule with Erika to my calendar tomorrow at 19:00"));
        assert_eq!(order("Birthday party on December 12!", "", false).as_deref(), Some("add Birthday party to my calendar on December 12"));
        // An hour with no day, a day gone by and a chat with no event are no appointment.
        for text in ["I'm there at 7", "Dinner was great on Monday at 7", "How was your weekend?", "See you tomorrow", "Guten Morgen!"] {
            assert_eq!(order(text, "Max Mustermann", false), None, "{text}");
        }
        // The line names who wrote it.
        let c = caught("Dinner at mom's Saturday at 7", "Max Mustermann", false, now()).unwrap();
        assert!(c.line.starts_with("Max Mustermann wrote: Dinner at mom's") && c.line.contains("on Saturday at 19:00"), "{}", c.line);
    }

    #[test]
    fn a_promise_or_a_request_is_offered_as_a_reminder() {
        assert_eq!(order("Sure, I'll send it tomorrow.", "Max Mustermann", true).as_deref(), Some("remind me tomorrow at 09:00 to send it for Max Mustermann"));
        assert_eq!(order("I'll call you tonight", "Max Mustermann", true).as_deref(), Some("remind me today at 19:00 to call Max Mustermann"));
        assert_eq!(order("Can you send me the photos by Friday?", "Max Mustermann", false).as_deref(), Some("remind me tomorrow at 09:00 to send Max Mustermann the photos"));
        assert_eq!(order("Kannst du mir bis Montag die Rechnung schicken?", "Erika", false).as_deref(), Some("remind me on Monday at 09:00 to Erika die Rechnung schicken"));
        assert_eq!(order("Ich schicke dir morgen die Fotos", "Erika", true).as_deref(), Some("remind me tomorrow at 09:00 to schicke Erika die Fotos"));
        assert_eq!(order("Don't forget to buy milk!", "Erika", false).as_deref(), Some("remind me in 2 hours to buy milk for Erika"));
        assert_eq!(order("I'll do it later", "", true).as_deref(), Some("remind me in 2 hours to do it"));
        // Someone else's promise, an idle "can you" and "I'll be there" are no reminder of his.
        assert_eq!(order("I'll send it tomorrow.", "Max Mustermann", false), None);
        assert_eq!(order("Can you hear me?", "Max Mustermann", false), None);
        assert_eq!(order("Ich habe morgen Schule", "Erika", true), None);
        assert!(order("I'll be there tomorrow at 7", "Max Mustermann", true).is_none_or(|o| o.starts_with("add ")), "an appointment, not a promise");
    }

    #[test]
    fn what_is_offered_is_an_order_he_carries_out() {
        // The reminder's sentence sets the reminder at the time the offer named.
        let at = Local.from_local_datetime(&now()).single().unwrap();
        for (text, from, mine, hour) in [("Sure, I'll send it tomorrow.", "Max Mustermann", true, 9), ("I'll call you tonight", "Max Mustermann", true, 19), ("Can you send me the photos by Friday?", "Max Mustermann", false, 9)] {
            let o = order(text, from, mine).unwrap();
            let (due, what) = crate::reminders::parse_request(&o, at).unwrap_or_else(|| panic!("{o}"));
            assert_eq!((due.hour(), due.minute()), (hour, 0), "{o}");
            assert!(what.contains("Max Mustermann") && !what.contains("09:00"), "{o} → {what}");
        }
        let o = order("Kannst du mir bis Montag die Rechnung schicken?", "Erika", false).unwrap();
        let (due, what) = crate::reminders::parse_request(&o, at).unwrap();
        assert_eq!((due.weekday(), due.hour(), what.as_str()), (chrono::Weekday::Mon, 9, "Erika die Rechnung schicken"));
        // The calendar's sentence (said today: "tomorrow" stays tomorrow) and the reminder's
        // take their road through the fast path.
        let today = Local::now().naive_local();
        let road = |said: &str| crate::phrasings::route(&crate::wake::canon(said)).map(|(tool, args)| (tool.to_string(), args));
        let add = caught("Dinner at mom's tomorrow at 7", "Max Mustermann", false, today).unwrap().order;
        let (tool, args) = road(&add).unwrap_or_else(|| panic!("{add}"));
        assert_eq!(tool, "create_calendar_event", "{add}");
        assert_eq!(args["title"], "Dinner at mom's with Max Mustermann");
        assert!(args["start_time"].as_str().unwrap().ends_with("19:00"), "{args}");
        let remind = caught("I'll send it tomorrow", "Max Mustermann", true, today).unwrap().order;
        assert_eq!(road(&remind).map(|(t, _)| t).as_deref(), Some("reminders"), "{remind}");
    }

    #[test]
    fn a_sender_is_a_name() {
        assert_eq!(who("Max Mustermann <max@example.com>"), "Max Mustermann");
        assert_eq!(who("\"Erika\" <erika@example.com>"), "Erika");
        assert_eq!(who("max@example.com"), "max");
        assert_eq!(who("+49 151 12345678"), "");
    }

    #[test]
    fn sentences_keep_their_dates() {
        assert_eq!(sentences("Party am 12.12. um 20 Uhr. Kommst du?"), vec!["Party am 12.12. um 20 Uhr.", "Kommst du?"]);
        assert_eq!(sentences("Lunch at 12.30 tomorrow!"), vec!["Lunch at 12.30 tomorrow!"]);
    }
}
