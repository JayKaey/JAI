//! Deterministic routing of integration questions — "what classes do I have tomorrow", "any
//! new emails", "what's in my calendar on Friday", "add dentist to my calendar tomorrow at 3",
//! "how can I use you on my phone" — straight to the right tool, typos included ("clases",
//! "webunits"). The language model then only phrases a result that is really there: a small
//! model left to itself announces "Checking your WebUntis timetable…", writes the call as text
//! and invents the lessons.
//!
//! `Mode::Verbatim` answers are read out by JAI himself (the exact timetable block in the
//! chat, its spoken summary aloud); `Mode::Phrase` results go through the LLM; `Mode::Act` tools
//! run on the fast path with a canned confirmation.

use chrono::{Datelike, Local, Timelike};
use serde_json::{json, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// JAI reads the tool's own text (display block + its "Spoken:" line).
    Verbatim,
    /// The LLM answers from the tool result.
    Phrase,
    /// An action with a canned confirmation.
    Act,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Route {
    pub tool: &'static str,
    pub args: Value,
    pub mode: Mode,
}

fn route(tool: &'static str, args: Value, mode: Mode) -> Option<Route> {
    Some(Route { tool, args, mode })
}

fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '.' || c == '-' || c == ':' { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .map(|w| w.trim_matches('.').to_string())
        .filter(|w| !w.is_empty())
        .collect()
}

/// A word that is (a misspelling of) one of `targets`. Jaro-Winkler alone is too generous with
/// a shared first letter ("cleaner" ≈ "calender" sent "make the interface cleaner" to the
/// calendar), so a fuzzy hit must also start like the target and differ by at most two edits.
fn fuzzy_has(ws: &[String], targets: &[&str]) -> bool {
    // Real words one or two letters from a keyword: "Terminal" is no "Termine" (2026-11-07 it
    // read his calendar), "then" no "when", "main" no "mail" ("move the protocol window to my main
    // monitor" read his inbox, 2026-11-22).
    const NEVER_FUZZY: &[&str] = &["terminal", "terminals", "terminate", "terminated", "termination", "determine", "then", "than", "thee", "main", "mall"];
    ws.iter().any(|w| {
        targets.iter().any(|t| {
            let same_start = w.chars().take(2).eq(t.chars().take(2));
            if w != t && NEVER_FUZZY.contains(&w.as_str()) {
                return false;
            }
            w == t
                || (w.len() >= 5 && t.len() >= 5 && same_start && strsim::jaro_winkler(w, t) >= 0.9 && strsim::damerau_levenshtein(w, t) <= 2)
                || (w.len() >= 4 && t.len() == w.len() && strsim::damerau_levenshtein(w, t) <= 1)
        })
    })
}

fn has_phrase(lower: &str, phrases: &[&str]) -> bool {
    phrases.iter().any(|p| lower.contains(p))
}

/// The day or range a question is about ("tomorrow", "Friday", "next week", "24.10."), as the
/// schedule tools take it.
pub fn day_phrase(text: &str) -> Option<String> {
    let lower = format!(" {} ", text.to_lowercase().replace(['?', '!', ','], " "));
    for (needle, value) in [
        (" day after tomorrow", "day after tomorrow"),
        (" übermorgen", "day after tomorrow"),
        (" uebermorgen", "day after tomorrow"),
        // (The weekends first: "this weekend" holds "this week".)
        (" next weekend", "next weekend"),
        (" nächstes wochenende", "next weekend"),
        (" nächsten wochenende", "next weekend"),
        (" weekend", "weekend"),
        (" wochenende", "weekend"),
        (" next week", "next week"),
        (" nächste woche", "next week"),
        (" naechste woche", "next week"),
        (" kommende woche", "next week"),
        (" this week", "this week"),
        (" diese woche", "this week"),
        (" the week", "this week"),
        (" tomorrow", "tomorrow"),
        (" tmrw", "tomorrow"),
        (" tommorow", "tomorrow"),
        (" tomorow", "tomorrow"),
        (" today", "today"),
        (" heute", "today"),
        (" tonight", "today"),
    ] {
        if lower.contains(needle) {
            return Some(value.to_string());
        }
    }
    // "morgen" alone (not "heute morgen" = this morning, not "morgens").
    if lower.contains(" morgen ") && !lower.contains("heute morgen") {
        return Some("tomorrow".into());
    }
    let today = Local::now().date_naive();
    // ("March 3rd", "3. März": its month belongs to it.)
    if let Some(date) = crate::pim::named_date(&lower, today) {
        return Some(date);
    }
    for w in words(text) {
        if crate::pim::parse_day(&w, today).is_some() && w.chars().any(|c| c.is_alphabetic() || c == '.' || c == '-') && w.len() >= 3 {
            // "next Friday": keep the "next".
            let before_next = lower.contains(&format!("next {w}")) || lower.contains(&format!("nächsten {w}"));
            return Some(if before_next { format!("next {w}") } else { w });
        }
    }
    None
}

/// Imperatives that are about apps and files, not questions ("open my school folder").
const ACTION_VERBS: &[&str] = &["open", "close", "start", "launch", "play", "move", "find", "search", "delete", "öffne", "oeffne", "starte", "schließe", "finde", "spiel", "sort", "clean", "organize", "sync"];
const QUESTION: &[&str] = &[
    "what", "which", "whats", "when", "do", "does", "have", "got", "any", "tell", "show", "list", "check", "read", "give", "was", "welche", "welcher",
    "wann", "hab", "habe", "zeig", "sag", "gibt", "how", "is", "are", "my", "meine", "mein",
];

/// A conservative safety boundary shared with the brain's contextual routing. Substrings are
/// intentional here: even "playlists" and "playing" must never reach a schedule fast path.
pub fn has_music_language(text: &str) -> bool {
    let lower = text.to_lowercase();
    ["playlist", "song", "music", "play", "sonora", "spotify", "track", "album", "loud", "quiet",
        "jaysrock", "jay's rock", "jays rock", "highway to hell", "musik", "lied"].iter().any(|word| lower.contains(word))
}

const CREATE_WORDS: &[&str] = &[
    "create", "creating", "add", "adding", "new", "make", "entry", "eintragen", "hinzufügen", "hinzufuegen", "erstelle", "erstellen", "neuen",
    "neuer", "neues", "trag", "trage", "füge", "fuege", "füg", "hinzu", "lege", "leg",
];
const CREATE_PHRASES: &[&str] = &["schedule a", "schedule an", "put ", "termin eintragen", "can you", "kannst du"];

/// Creation, modification and capability language: such a sentence never reads the calendar.
pub fn blocks_calendar_read(text: &str) -> bool {
    let lower = text.to_lowercase();
    words(text).iter().any(|w| CREATE_WORDS.contains(&w.as_str())) || CREATE_PHRASES.iter().any(|p| lower.contains(p))
}

/// "Can you create a new event in my calendar?": a request to add an event, details or not.
pub fn calendar_creation_intent(text: &str) -> bool {
    let ws = words(text);
    let lower = text.to_lowercase();
    let event = fuzzy_has(&ws, &["calendar", "kalender", "calender", "calandar"])
        || ws.iter().any(|w| matches!(w.as_str(), "event" | "events" | "appointment" | "appointments" | "termin" | "termine" | "entry" | "eintrag"));
    let create = ws.iter().any(|w| matches!(w.as_str(), "create" | "add" | "new" | "make" | "schedule" | "put" | "book" | "eintragen" | "hinzufügen" | "hinzufuegen" | "erstelle" | "erstellen" | "neuen" | "trag" | "trage" | "füge" | "fuege" | "füg" | "hinzu" | "lege" | "leg"))
        || has_phrase(&lower, &["termin eintragen", "schedule a", "set an event", "set an appointment", "set a meeting", "set up an event", "set up an appointment", "set up a meeting"]);
    event && create && !has_music_language(text)
}

/// The title Sir named for a new event ("... called Tharnaz Tamme?").
pub fn calendar_title(text: &str) -> Option<String> {
    static TITLE: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| {
        crate::pattern::Regex::new(r#"(?i)\b(?:called|named|titled|namens|mit dem titel)\s+["']?([^"'?.!]+)"#).expect("valid calendar title regex")
    });
    let fixed = crate::typos::normalize_user_input_typos(text);
    let title = TITLE.captures(&fixed)?.get(1)?.as_str().trim().to_string();
    // "called Test for 15h tomorrow": the date and time are no part of the title.
    let tokens: Vec<&str> = title.split_whitespace().collect();
    let mut kept: Vec<&str> = match when_span(&tokens, Local::now().naive_local()) {
        Some((a, b, _, _)) => tokens[..a].iter().chain(&tokens[b..]).copied().collect(),
        None => tokens,
    };
    while kept.last().is_some_and(|w| matches!(w.to_lowercase().as_str(), "for" | "on" | "at" | "am" | "um" | "to" | "from" | "in" | "von" | "für")) {
        kept.pop();
    }
    let title = kept.join(" ");
    (!title.is_empty() && title.split_whitespace().count() <= 8).then(|| crate::pim::capitalise(&title))
}

/// The details Sir gives after "What is it called, and when is it?": "Maths exam on Friday at
/// 9 AM", or only the time when the title is already known.
pub fn calendar_details(text: &str, title: Option<&str>) -> Option<Route> {
    // (A question or a reminder said instead is an order of its own: "what's on my calendar tomorrow?".)
    static OTHER: std::sync::LazyLock<crate::pattern::Regex> =
        std::sync::LazyLock::new(|| crate::pattern::re(r"(?i)^(?:what|whats|who|when|where|why|which|how|is|are|do|does|did|can|could|was|wer|wann|wo|warum|welche[rsn]?|wie|remind|erinnere?|wake|wecke?|tell|sag|set|stelle?)\b"));
    if OTHER.is_match(text.trim()) {
        return None;
    }
    let clean = text.trim().trim_end_matches(['.', '!', '?']).trim();
    let now = Local::now().naive_local();
    if let Some(title) = title.filter(|t| !t.trim().is_empty()) {
        let when = clean.trim_start_matches("on ").trim_start_matches("at ").trim_start_matches("am ").trim_start_matches("um ");
        if crate::pim::parse_datetime(when, now).is_some() {
            return route("create_calendar_event", json!({ "title": crate::pim::capitalise(title), "start_time": when }), Mode::Act);
        }
    }
    let body = format!("add {clean}");
    calendar_create(&body, true)
}

/// "Which lessons do I have tomorrow?", "what do I have at school on Monday?".
static SCHOOL_DAY: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| crate::pattern::re(r"^(?:(?:what|which) (?:lessons|subjects) (?:do|will) (?:i|we) have|what (?:do|will) (?:i|we) have (?:at|in) school|welche (?:fächer|stunden) habe?n? (?:ich|wir))\b"));

pub fn explicit_school_request(text: &str) -> bool {
    if has_music_language(text) { return false; }
    let ws = words(text);
    ws.iter().any(|w| matches!(w.as_str(), "timetable" | "webuntis" | "stundenplan" | "classes" | "ausfall"))
        || text.to_lowercase().contains("school schedule")
        || SCHOOL_DAY.is_match(&crate::intents::normalize_phrase(text))
}

/// Capability questions describe the registry; they must not start music or reuse an old intent.
pub fn capability_topic(text: &str) -> Option<&'static str> {
    let lower = text.to_lowercase();
    let s = lower.trim().trim_end_matches(['?', '.', '!']);
    if ["what can you do", "show me what you can do", "what are you able to do", "what can i ask you", "was du alles kannst", "list all your features", "list your features", "all your capabilities", "what are your features",
        "what are your capabilities", "was kannst du", "zeige alle funktionen"].iter().any(|p| s.contains(p)) {
        return Some("all");
    }
    // ("Can you pause the music" is an order.)
    let asks = ["are you able", "do you support", "is it possible"].iter().any(|p| s.starts_with(p));
    if (asks && s.contains("music") || (asks || s.starts_with("can you") || s.starts_with("kannst du")) && ["specific playlist", "any playlist", "a playlist", "playlists", "specific song", "specific track", "eine playlist"].iter().any(|p| s.contains(p)))
        && has_music_language(s) {
        return Some("music");
    }
    None
}

/// The integration a sentence asks about, if any.
pub fn route_text(text: &str) -> Option<Route> {
    let lower = text.to_lowercase();
    let ws = words(text);
    // (A sign-in, "connect my calendar", is the parser's: it asks nothing of the calendar; "every day
    // at 7:30 open my calendar" is a rule.)
    // (So is "wake me an hour before my first appointment", an alarm.)
    if ws.is_empty() || crate::intents::signs_in(text) || crate::kit_notes::comes_again(text) || crate::kit_school::wakes(text) {
        return None;
    }
    // ---- one address that never changes: "what do I have to do to set it up so that I can
    // use you as a website that has a static domain" (a long sentence, hence before the length
    // rule), "can your link stay the same", "eine feste Domain für dich einrichten" ----
    let fixed_address = has_phrase(&lower, &[
        "static domain", "fixed domain", "permanent domain", "own domain", "my domain", "custom domain", "static address", "permanent address", "fixed address",
        "static url", "permanent url", "fixed url", "permanent link", "static link", "fixed link", "feste domain", "eigene domain", "eigenen domain", "feste adresse", "permanente adresse",
        "statische domain", "statische adresse", "fester link", "festen link",
    ]) || (has_phrase(&lower, &["never changes", "never change", "doesn't change", "doesnt change", "does not change", "not change", "always the same", "stay the same", "stays the same", "immer gleich", "nicht ändert", "nie ändert"])
        && fuzzy_has(&ws, &["domain", "address", "link", "url", "website", "adresse", "webseite"]));
    let about_him = fuzzy_has(&ws, &["you", "your", "jai", "website", "webseite", "page", "site", "phone", "satellite", "tunnel", "dich", "dir", "deine", "dein", "it"]);
    if fixed_address && about_him && ws.len() <= 40 && !lower.contains("whatsapp") {
        return route("show_mobile_satellite_instructions", json!({ "topic": "permanent_address" }), Mode::Act);
    }
    if ws.len() > 22 {
        return None;
    }
    // ---- the weather here, and nothing else ----
    if let Some(args) = crate::location_engine::plain_question(text) {
        return route("get_precise_location_weather", args, Mode::Verbatim);
    }
    if let Some(args) = crate::location_engine::drive_asked(text) {
        return route("find_nearby_places_or_route", args, Mode::Verbatim);
    }
    let asks = fuzzy_has(&ws, QUESTION) || lower.trim_end().ends_with('?');
    let imperative = ws.first().is_some_and(|w| ACTION_VERBS.contains(&w.as_str())) || (ws.first().is_some_and(|w| w == "jai") && ws.get(1).is_some_and(|w| ACTION_VERBS.contains(&w.as_str())));

    // ---- the phone: "how can I use you on my phone", "connect my phone", "mobile link" ----
    // ("Also ich kann die Bücher hier nutzen auf meinem Handy. So kann ich hier Rezepte lesen und so, weißt du?" told a friend.)
    let told = ws.len() > 9 && has_phrase(&lower, &["ich kann", "i can", "du kannst", "weißt du", "you know"]) && !ws.iter().any(|w| matches!(w.as_str(), "how" | "wie" | "want" | "will" | "damit"));
    let phone = fuzzy_has(&ws, &["phone", "handy", "iphone", "ipad", "smartphone", "mobile", "tablet", "telefon"]) && !told;
    // "… without being on the same Wi-Fi", "outside my Wi-Fi", "unterwegs", "over 4G": anywhere.
    let anywhere = has_phrase(&lower, &[
        "same wifi", "same wi-fi", "same wi fi", "same network", "outside my wifi", "outside my wi-fi", "outside of my wifi", "outside the wifi", "outside my network",
        "not at home", "away from home", "from anywhere", "anywhere in the world", "on the go", "mobile data", "außer haus", "ausser haus", "nicht zuhause",
        "nicht zu hause", "mobilen daten", "mobile daten", "anderen wlan", "ohne wlan", "gleichen wlan", "selben wlan",
    ]) || ws.iter().any(|w| matches!(w.as_str(), "4g" | "5g" | "lte" | "cellular" | "unterwegs"));
    let use_jai = has_phrase(&lower, &["use you", "use jai", "reach you", "talk to you", "access you", "dich nutzen", "dich benutzen", "dich erreichen", "jai nutzen", "jai benutzen"]);
    static HIM_THERE: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| crate::pattern::re(r"\b(?:you|jai|jay|app|page|website|site|dich|seite|webseite|webapp) (?:\w+ )?(?:on|from|with|over|auf|mit|vom|von|am|über) (?:(?:my|the|a|meinem|meinen|dem|einem) )?(?:phone|iphone|handy|smartphone|ipad|tablet|telefon)\b|\b(?:control|steer|operate|command|steuern?|bedienen?) .*\b(?:from|with|over|mit|vom|von|über|per) (?:(?:my|the|a|meinem|meinen|dem|einem) )?(?:phone|iphone|handy|smartphone|ipad|tablet|telefon)\b|\b(?:mit|vom|über|per) (?:(?:meinem|dem) )?(?:handy|telefon|smartphone|ipad|tablet) (?:aus )?(?:steuern|bedienen)\b"));
    if ((phone
        && (use_jai
            || ws.iter().any(|w| matches!(w.as_str(), "link" | "linked" | "linking" | "pair" | "paired" | "pairing" | "qr"))
            || has_phrase(&lower, &["use you", "connect", "satellite", "set up", "setup", "verbind", "koppel", "benutz", "nutzen", "talk to you", "access you", "get you on", "get jai on"])
            // (He himself there, not "take a screenshot on my phone".)
            || HIM_THERE.is_match(&lower)
            || lower.contains("mobile link")
            || anywhere))
        || (anywhere && use_jai)
        // ("Pairing mode", "pairing code" by themselves, 2026-12-10: five seconds of the model each.)
        || (ws.len() <= 4 && has_phrase(&lower, &["pairing mode", "pairing code", "kopplungsmodus", "kopplungscode"]) && !fuzzy_has(&ws, &["bluetooth", "headset", "controller", "headphones", "kopfhörer"])))
        && !lower.contains("whatsapp")
        // ("Scan the QR code on my phone": one he holds up to the webcam.)
        && crate::qr_read::command(&crate::intents::normalize_phrase(&lower)).is_none() {
            return route("show_mobile_satellite_instructions", json!({}), Mode::Act);
        }

    // ---- diagnostics ----
    if has_phrase(&lower, &["diagnose", "test all connections", "test my connections", "check my connections", "check all connections", "test my integrations", "check my integrations", "integration status", "connection status", "teste alle verbindungen"]) {
        return route("diagnose_integrations", json!({}), Mode::Phrase);
    }

    // ---- calendar: adding an event ----
    let calendar_word = fuzzy_has(&ws, &["calendar", "kalender", "calender", "calandar"]);
    if let Some(r) = calendar_create(text, calendar_word).or_else(|| calendar_change(text)).or_else(|| calendar_statement(text)) {
        return Some(r);
    }

    // ---- school: exams / class tests ----
    // "schule" only exactly ("schedule" is close enough to fool a fuzzy match).
    let school = explicit_school_request(text);
    let exams = has_phrase(&lower, &["class test", "class tests", "exam", "klausur", "klassenarbeit", "test coming", "tests coming", "arbeit schreiben", "upcoming test"]);
    if exams && school && !lower.contains("stress test") {
        return route("check_school_schedule", json!({ "target_date": "next 14 days", "include_exams": true, "only_exams": true }), Mode::Phrase);
    }

    // ---- school: the timetable ----
    let calendar_only = calendar_word && !fuzzy_has(&ws, &["class", "classes", "lesson", "lessons", "timetable", "webuntis", "school", "stundenplan"]);
    if school && !calendar_only && !imperative && (asks || ws.len() <= 4) && !has_phrase(&lower, &["leave for school", "to school", "zur schule"]) {
        let day = day_phrase(text).unwrap_or_else(|| "today".into());
        let only = has_phrase(&lower, &["cancel", "entfall", "ausfall", "free period", "freistunde", "substitut", "vertretung", "room change", "fällt", "faellt"]);
        // "Do I have physics tomorrow?", "when does school start": the LLM answers from the data.
        let specific = has_phrase(&lower, &["when ", "wann ", "what time", "how many", "first", "last", "room", "raum", "erste", "letzte", "start", "end"])
            || ws.iter().any(|w| crate::pim::english_subject(w).is_some() && w.len() > 3);
        let mut args = json!({ "target_date": day });
        if only {
            args["only_cancellations"] = json!(true);
        }
        return route("check_school_schedule", args, if specific { Mode::Phrase } else { Mode::Verbatim });
    }

    // ---- "my schedule" / "my day": the timetable and the calendar together ----
    if school && !calendar_word && !imperative && asks && lower.contains("school schedule") && !lower.contains("leave") {
        let day = day_phrase(text).unwrap_or_else(|| "today".into());
        return route("check_school_schedule", json!({ "target_date": day, "include_calendar": true }), Mode::Verbatim);
    }

    // ---- his own day: the calendar and the lessons together ----
    if let Some(args) = his_day(text).or_else(|| one_of_his(text)) {
        return route("get_calendar_schedule", args, Mode::Verbatim);
    }

    // ---- calendar: reading ----
    // Only explicit calendar words read the calendar: "what's on my screen" is a look at the
    // monitor, never the agenda.

    let empties = matches!(ws.first().map(String::as_str), Some("clear" | "empty" | "wipe" | "erase" | "reset" | "clean" | "delete" | "remove" | "cancel" | "leere" | "lösche" | "lösch"))
        || matches!((ws.first().map(String::as_str), ws.last().map(String::as_str)), (Some("mach" | "mache" | "räum" | "räume"), Some("frei" | "leer")));
    let explicit_calendar = !empties && (calendar_word || fuzzy_has(&ws, &["appointments", "appointment", "termine", "termin", "events", "agenda"]));
    let agenda = explicit_calendar || (has_phrase(&lower, &["my plans", "am i free", "busy on"]) && day_phrase(text).is_some());
    // ("What calendar week is it?" asks for a number.)
    // ("Remind me at eight that I have a dentist appointment tomorrow".)
    // (… and "remind me an hour before my dentist appointment".)
    if agenda && asks && !imperative && crate::reminders::parse_request(text, Local::now()).is_none() && crate::reminders::parse_before(text, Local::now()).is_none() && !has_music_language(text) && !blocks_calendar_read(text) && !crate::intents::is_screen_question(text) && !lower.contains("calendar week") {
        // ("When's my next appointment?" looks ahead.)
        let ahead = ws.iter().any(|w| matches!(w.as_str(), "next" | "when" | "whens" | "when's" | "wann" | "nächster" | "nächste" | "nächsten"));
        let day = day_phrase(text).unwrap_or_else(|| if ahead { "next 30 days" } else { "today" }.into());
        let specific = has_phrase(&lower, &["when ", "wann ", "what time", "am i free", "busy", "conflict"]);
        return route("get_calendar_schedule", json!({ "date_or_range": day }), if specific { Mode::Phrase } else { Mode::Verbatim });
    }

    // ---- messages ----
    let whatsapp = lower.contains("whatsapp") || lower.contains("whats app");
    let sending = fuzzy_has(&ws, &["send", "schick", "schicke", "reply", "antworte", "write", "schreib", "forward", "text"]);
    // (His link's own orders, "is WhatsApp linked?", "read my WhatsApp messages out", are the
    // kit's door's: `whatsapp_client::order`.)
    match crate::whatsapp_client::order(&crate::intents::normalize_phrase(text), text) {
        // ("What should I answer him?": the model says it, with the messages before it.)
        Some((tool @ "check_whatsapp_messages", args)) => return route(tool, args, Mode::Phrase),
        Some(_) if whatsapp => return None,
        _ => {}
    }
    // His messages are read when he asks for them, not when the talk is about them: "I hate
    // getting emails from school", "is WhatsApp down?", "how do you say email in German?".
    static WANTED: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| {
        crate::pattern::re(r"^(?:(?:hey|ok|okay|so|and|please|now|can you|could you|would you|will you|id like(?: you)? to|i want(?: you)? to|i need to|kannst du|könntest du|bitte|mal) )*(?:(?:any|check|read|show|list|see|get|which|whats|what|how many|tell me|give me|let me (?:see|hear)|do (?:i|we) have|have (?:i|we)|did (?:i|we) (?:get|have|receive|miss)|did (?:any|some)(?:one|body)|has (?:any|some)(?:one|body)|who|is there|are there|anything|new|unread|gibt|hab|habe|haben|zeig|zeige|lies|prüf|prüfe|welche|wer|neue|ungelesene|sag mir|wie viele|was)\b|(?:open )?(?:(?:my|the|meine|mein|die|new|unread|latest|last|neue|neuen|ungelesene|ungelesenen) )*(?:e[ -]?mails?|mails?|inbox|gmail|posteingang|whats ?app|messages|nachrichten)(?: messages| nachrichten| check| please| now)*$)")
    });
    let wanted = WANTED.is_match(&crate::intents::normalize_phrase(text)) && !text.contains('@') && !has_phrase(&lower, &["spell", "stand for", "stands for", " say ", " mean", "address", "adresse", " tab", "routine", "macro", "protocol", " broken", " down"]);
    if whatsapp && !sending && wanted && (asks || fuzzy_has(&ws, &["messages", "message", "nachrichten", "nachricht", "unread", "new"])) {
        return route("check_whatsapp_messages", json!({ "unread_only": !lower.contains("recent") && !lower.contains("last") }), Mode::Phrase);
    }
    // (Short ones word for word: "fails", "nails" and "rail" are one letter off.)
    let mail = ws.iter().any(|w| matches!(w.as_str(), "email" | "e-mail" | "mail" | "mails" | "gmail" | "inbox")) || fuzzy_has(&ws, &["emails", "e-mails", "posteingang"]);
    // ("Did I get an email from Amazon?": theirs, read or not.)
    static FROM: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| crate::pattern::re(r"\b(?:e-?mails?|mails?|anything|was|etwas)\b.*?\b(?:from|von)\s+(?:the\s+|my\s+|der\s+|dem\s+|meiner\s+|meinem\s+)?(?P<who>[^\s?!]*[^\s?!.,](?:\s[^\s?!]*[^\s?!.,]){0,2}?)(?:\s+(?:yet|today|lately|heute|schon|bekommen|gekommen))*[?.!]*$"));
    if let Some(who) = FROM.captures(&lower).map(|c| c["who"].to_string()).filter(|who| mail && !sending && wanted && !matches!(who.as_str(), "today" | "yesterday" | "this week" | "last week" | "heute" | "gestern" | "him" | "her" | "them" | "ihm" | "ihr" | "ihnen")) {
        return route("search_emails", json!({ "query": who }), Mode::Phrase);
    }
    // ("Give me the main points" has no mail in it: "main" only sounds like one.)
    if mail && !sending && wanted && (asks || fuzzy_has(&ws, &["new", "unread", "neue", "ungelesene"])) && !lower.contains("summar") && !lower.contains("main point") {
        return route("check_unread_emails", json!({ "limit": 5 }), Mode::Phrase);
    }
    // ("Did anyone message me?", "read my last message".)
    static MESSAGES: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| {
        crate::pattern::re(r"^(?:(?:do i have|have i got|are there|is there|got) (?:any )?(?:new |unread )?messages?|did (?:any|some) ?(?:one|body) (?:message|text|write(?: to)?|contact) me|(?:who )?(?:has|have)(?: any ?one| any ?body| some ?one)? (?:messaged|texted|written(?: to)?|contacted) me|who (?:messaged|texted|wrote(?: to)?|contacted) me|wer hat mir geschrieben|(?:read|show)(?: me)?(?: out)? (?:my |the )?(?:new |latest |last |unread )?messages?|hat mir (?:jemand|wer)(?: was| etwas)? geschrieben|(?:lies|zeig)(?: mir)? (?:meine (?:neuen |letzten )?|die neuen |die letzten )nachrichten(?: vor)?)(?: today| lately| yet| heute)?$")
    });
    if MESSAGES.is_match(&crate::intents::normalize_phrase(text)) {
        return route("check_all_communications", json!({}), Mode::Phrase);
    }
    if has_phrase(&lower, &["all my messages", "any messages", "any new messages", "check my messages", "neue nachrichten", "all communications", "everything new", "anything new on discord", "what's new on discord", "whats new on discord"]) && !sending {
        return route("check_all_communications", json!({}), Mode::Phrase);
    }

    // ---- itslearning ----
    static OPEN_IT: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| crate::pattern::re(r"^(?:open|launch|go to|öffne|geh auf|geh zu) (?:up )?(?:the |my |mein )?its ?learning(?: (?:website|web page|page|site|portal|seite))?$"));
    if OPEN_IT.is_match(&crate::intents::normalize_phrase(text)) {
        return route("open_website", json!({"platform_or_url": "itslearning", "action_type": "direct_url"}), Mode::Act);
    }
    // (Homework by that word is `kit_school`'s, WebUntis's with it: "I have to do my homework" and
    // "music while I do my homework" ask for nothing.)
    static HANDED: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| crate::pattern::re(r"^(?:(?:please|can you|could you) )?(?:what|which|is|are|any|do (?:i|we) have|have (?:i|we)|did (?:i|we|they) |show|check|list|read|tell me|give me|get me|how m|when|new|my |was|welche|wann|gibt|hab|zeig|sag mir|lies|prüf|neue|meine )|^\S+$"));
    let lms = has_phrase(&lower, &["itslearning", "its learning", "it's learning"]) && (asks || ws.len() <= 4)
        || fuzzy_has(&ws, &["assignments", "worksheets", "arbeitsblätter"]) && HANDED.is_match(&crate::intents::normalize_phrase(text));
    if lms && !has_phrase(&lower, &["summar", "zusammenfass"]) {
        return route("check_course_updates", json!({}), Mode::Phrase);
    }
    None
}

/// "Add dentist to my calendar tomorrow at 3 pm", "put football practice in my calendar on
/// Friday at 17:00", "schedule a meeting with Max next Monday at 10", "trag Zahnarzt morgen um
/// 15 Uhr in meinen Kalender ein".
fn calendar_create(text: &str, calendar_word: bool) -> Option<Route> {
    // ("A meeting between me and Max": with him.)
    static BETWEEN_US: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| crate::pattern::re(r"(?i)\b(meeting|appointment|call|lunch|dinner|termin)\s+(?:between|zwischen)\s+(?:me|myself|us|mir)\s+(?:and|und)\s+"));
    let text = &*BETWEEN_US.replace(text, "$1 with ");
    calendar_create_sentence(text, calendar_word).or_else(|| {
        let sentences: Vec<&str> = text.split_inclusive(['.', '?', '!']).map(str::trim).filter(|s| !s.is_empty()).collect();
        if sentences.len() < 2 {
            return None;
        }
        sentences.iter().find_map(|s| calendar_create_sentence(s, calendar_word || fuzzy_has(&words(s), &["calendar", "kalender", "calender", "calandar"])))
    })
}

/// What an entry of the calendar is called by its kind.
const APPOINTMENT: &str = r"appointment|event|meeting|calendar\s+entry|termin|veranstaltung|ereignis";
/// What people have at a time, said without the word "appointment".
const ENGAGEMENT: &str = r"dentist|doctors?|haircut|interview|exam|test|contest|competition|tournament|lesson|training|practice|rehearsal|game|match|party|date|flight|concert|call|zahnarzt|arzt|friseur|klausur|prüfung|arbeit|unterricht|probe|spiel|feier|konzert|flug|turnier";

/// A question in the words the patterns know, its clock times whole ("9:30 pm": the normaliser takes
/// every colon out).
fn plainly(text: &str) -> String {
    static COLON: std::sync::LazyLock<[crate::pattern::Regex; 2]> = std::sync::LazyLock::new(|| [crate::pattern::re(r"(\d):(\d\d)\b"), crate::pattern::re(r"(\d)%(\d\d)\b")]);
    let said = crate::calc::ordinal_digits(&crate::intents::normalize_phrase(&COLON[0].replace_all(text, "$1%$2")));
    COLON[1].replace_all(&said, "$1:$2").into_owned()
}

/// The hours of a day a question is about ("between 1 and 3 pm", "after five", "before noon"), as
/// "HH:MM", and the sentence without them.
fn hours_asked(said: &str) -> Option<(String, String, String)> {
    use crate::pattern::{re, Regex};
    static HOURS: std::sync::LazyLock<[Regex; 2]> = std::sync::LazyLock::new(|| {
        let clock = |n: &str| format!(r"(?P<h{n}>\d{{1,2}}|noon|midday|midnight|mittag)(?::(?P<m{n}>\d{{2}}))? ?(?P<half{n}>[ap]\.?m\.?)?(?: uhr| o'?clock)?");
        [
            re(&format!(r" (?:between|from|zwischen|von) {} (?:and|to|till|until|und|bis) {}( |$)", clock("1"), clock("2"))),
            re(&format!(r" (?P<way>after|before|until|till|nach|vor|bis) {}( |$)", clock("1"))),
        ]
    });
    let c = HOURS.iter().find_map(|hours| hours.captures(said))?;
    // ("Between 1 and 3 pm": both are; without a word, one to seven are the afternoon's.)
    let at = |n: &str, other: Option<&str>| -> Option<u32> {
        let minute = c.name(&format!("m{n}")).map_or(Some(0), |m| m.as_str().parse::<u32>().ok())?;
        let hour = match &c[&*format!("h{n}")] {
            "midnight" => 24,
            "noon" | "midday" | "mittag" => 12,
            hour => {
                let hour: u32 = hour.parse().ok().filter(|hour| *hour <= 24)?;
                match c.name(&format!("half{n}")).map(|half| half.as_str()).or(other).map(|half| half.starts_with('p')) {
                    Some(true) if hour < 12 => hour + 12,
                    Some(false) if hour == 12 => 0,
                    None if (1..8).contains(&hour) => hour + 12,
                    _ => hour,
                }
            }
        };
        Some(hour * 60 + minute)
    };
    let (from, to) = match c.name("way").map(|way| way.as_str()) {
        Some("after" | "nach") => (at("1", None)?, 24 * 60),
        Some(_) => (0, at("1", None)?),
        None => {
            let to = at("2", None)?;
            let same_half = c.name("half2").map(|half| half.as_str()).filter(|half| at("1", Some(half)).is_some_and(|from| from < to));
            (at("1", same_half)?, to)
        }
    };
    let written = |at: u32| format!("{:02}:{:02}", at / 60, at % 60);
    let whole = c.get(0)?;
    (from < to).then(|| (format!("{} {}", &said[..whole.start()], &said[whole.end()..]).trim().to_string(), written(from), written(to)))
}

/// A question about his own day, as the calendar tool answers it: "what's my schedule tomorrow?",
/// "do I have anything planned on Friday?", "am I free on Saturday at four?", "when is my next
/// meeting?".
fn his_day(text: &str) -> Option<Value> {
    // (Lessons and exams: `kit_school::HOURS`.)
    let lower = text.to_lowercase();
    let exam = [" exam", " test", "klausur", "arbeit"].iter().any(|word| lower.contains(word));
    if lower.contains("have first") || exam && crate::kit_school::school_command(&crate::intents::normalize_phrase(text)).is_some_and(|args| args["ask"] == "exam") {
        return None;
    }
    // (Only words of time may stand behind it: "anything on my shopping list today" is another matter.)
    const WHEN: &str = r"(?P<when>(?: (?:for|on|in|at|the|this|next|coming|upcoming|later|now|else|again|rest|of|my|day|days|today|tonight|tomorrow|after|morning|afternoon|evening|night|noon|weeks?|weekend|month|a\.?m|p\.?m|oclock|\w+day|january|february|march|april|may|june|july|august|september|october|november|december|januar|februar|märz|mai|juni|juli|oktober|dezember|\d{1,2}(?:st|nd|rd|th|\.)?|\d{1,2}[:.]\d{2}|heute|morgen|früh|abend|nachmittag|vormittag|wochenende|woche|am|um|uhr|diese[ns]?|nächste[ns]?|für|den|der|\w+tag|mittwoch))*)";
    static ASKED: std::sync::LazyLock<Vec<(crate::pattern::Regex, &str)>> = std::sync::LazyLock::new(|| {
        let asks = |core: &str, ask| (crate::pattern::re(&format!("^(?:(?:so|and|ok|okay|hey|also|please|can you|could you) )*(?:{})$", if core.contains("<when>") { core.replacen("<when>", WHEN, 1) } else { format!("(?:{core}){WHEN}") })), ask);
        vec![
            asks(r"what do i have (?:planned |scheduled |coming up )next", "next"),
            // ("Plans": with no day it is today's.)
            asks(r"(?:(?:whats|what is|what are|hows|how is|tell me|read me|read|list|list out|check) )?my (?:schedule|plans|day plan|diary)(?: like| looking(?: like)?)?", "plans"),
            asks(r"(?:what|how) (?:does|do|will) my (?:upcoming |coming )?(?:schedule|day|week|weekend|diary|plans|morning|afternoon|evening|tomorrow)(?: today| tomorrow)? look(?: like)?|(?:what|how) (?:does|do|will) (?:next week|the rest of (?:my|the) week) look(?: like)?", "plans"),
            asks(r"(?:hows|how is|whats|what is) my (?:day|week|weekend|schedule|morning|afternoon|evening)(?: today| tomorrow)? (?:look(?:ing)?(?: like)?|like)", "plans"),
            asks(r"what (?:do i have|have i got|do i got|am i doing)(?: (?:planned|scheduled|booked|going on|coming up|lined up|on))+", "plans"),
            asks(r"(?:what|which) days (?:am i (?:busy|booked)|do i have (?:something|anything|plans)(?: on| planned)?)", "plans"),
            asks(r"(?:do i have|have i got|is there|are there)(?: (?:anything|something|any plans|plans))(?: else)?(?: (?:planned|scheduled|booked|set(?: up)?|going on|coming up|lined up))+|anything (?:planned|scheduled|going on|coming up)|any plans(?: planned)?", "plans"),
            asks(r"who am i (?:meeting|seeing)", "plans"),
            asks(r"was habe? ich<when> (?:vor|geplant|an terminen)", "plans"),
            asks(r"wie sieht meine? (?:kommender? |nächster? |heutiger |morgiger )?(?:tag|morgen|abend|wochenende|woche|terminplan|zeitplan|kalender)<when> aus|wie sieht (?:nächste|kommende) woche aus", "plans"),
            asks(r"(?:was ist |wie ist |zeig(?:e)? (?:mir )?)?mein(?:en)? (?:zeitplan|terminplan|tagesplan)", "plans"),

            // (These only with a day; "what's on tonight?" is the television's, "what's happening
            // today?" may be the world's.)
            asks(r"(?:what (?:do i have|have i got|do i got|am i doing)|do i have (?:anything|something|plans|any plans)|have i got (?:anything|something|plans)|anything|(?:whats|what is) (?:planned|scheduled)|(?:whats |what is )?(?:the |my )?plans?|is there anything)(?: on)?", "a day"),
            asks(r"(?:whats|what is) (?:happening|going on|on)", "another day"),
            asks(r"what (?:do|should) i (?:still )?(?:have|need) to (?:do|get done)", "another day"),
            // ("Open my calendar" alone is the window.)
            asks(r"(?:open|pull|bring|display|look at)(?: me)?(?: up)? (?:my |the )?(?:calendar|schedule|agenda|planner)", "a day"),
            asks(&format!(r"(?:do i have|have i got)(?: got)? (?:an? |any |my )?(?:[\w-]+ ){{0,2}}(?:{ENGAGEMENT})s?"), "a day"),
            asks(r"was (?:habe ich|steht|ist)<when> (?:an|los)", "a day"),
            // His next appointment.
            asks(r"(?:when is|whens|whats|what is|what time is|when do i have) my next (?:meeting|appointment|event)|(?:whats|what is) next (?:on|in) my (?:calendar|schedule|agenda)|(?:was|wann) ist (?:mein|meine|das|die|der) nächste[rs]? (?:termin|veranstaltung|ereignis|meeting)", "next"),
            asks(r"(?:do i have|have i got|are there|is there)(?: got)? (?:an? |any |some )?(?:\w+ )?meetings?(?: (?:set|planned|scheduled|booked))?|(?:show me |tell me |read me |list |list out |what are |whats |show )(?:all )?(?:of )?my meetings|(?:what|how many) meetings do i have", "plans"),
            // Whether he has time.
            asks(r"am i (?:still |completely )?(?:free|available)|do i have (?:any |some )?(?:free )?time|is my (?:schedule|calendar|day|afternoon|evening|morning) (?:free|open|clear|empty)", "free"),
            asks(r"is my (?:schedule|calendar|day)<when> (?:completely |totally |still )?(?:free|open|clear|empty)", "free"),
            asks(r"bin ich<when> (?:frei|verfügbar)", "free"),
            asks(r"(?:habe|hab) ich<when> zeit", "free"),
            asks(r"am i (?:very |already )?(?:busy|booked|occupied)|is my (?:schedule|calendar|day|afternoon|evening|morning) (?:full|busy)", "busy"),
            asks(r"(?:habe|hab) ich<when> (?:schon |bereits )?(?:etwas|was|irgendwas) (?:vor|geplant)", "busy"),
            asks(r"bin ich<when> (?:verplant|beschäftigt|ausgebucht)", "busy"),
        ]
    });
    // ("After five", "between three and five": both ends in figures.)
    let ends = |said: String| crate::listening_lock::times_in_figures(&said, &["after", "before", "until", "till", "between", "and", "nach", "vor", "bis", "zwischen", "und"]).unwrap_or(said);
    let said = plainly(&ends(ends(crate::listening_lock::hours_in_figures(text))));
    let (said, hours) = hours_asked(&said).map_or((said, None), |(rest, from, to)| (rest, Some((from, to))));
    let (c, ask) = ASKED.iter().find_map(|(asked, ask)| Some((asked.captures(&said)?, *ask)))?;
    // (The day may stand in the middle: "what does my day look like tomorrow", "how's my week looking".)
    let when = format!("{} ", if c["when"].trim().is_empty() || !said.ends_with(&c["when"]) { said.as_str() } else { &c["when"] });
    let day = day_phrase(&when).or_else(|| when.contains("month").then(|| "next 30 days".into())).or_else(|| [" my week", " meine woche", "coming week"].iter().any(|week| said.contains(week)).then(|| "this week".into()));
    let part = [("morning", "morning"), ("vormittag", "morning"), ("morgen früh", "morning"), ("afternoon", "afternoon"), ("nachmittag", "afternoon"), ("evening", "evening"), ("tonight", "evening"), ("abend", "evening")].iter().find(|(part, _)| said.contains(part)).map(|(_, part)| *part);
    let named = day.is_some() || part.is_some() || hours.is_some();
    if !named && (ask == "a day" || said.contains(" time")) || ask == "another day" && hours.is_none() && matches!(day.as_deref(), None | Some("today")) || when.contains(" after ") && !when.contains("day after") {
        return None;
    }
    let ask = if ask.ends_with("day") { "plans" } else { ask };
    let mut args = json!({ "date_or_range": day.unwrap_or_else(|| if ask == "next" { "next 30 days" } else { "today" }.into()), "ask": ask });
    if let Some(part) = part {
        args["part"] = json!(part);
    }
    if let Some((from, to)) = hours {
        args["from"] = json!(from);
        args["to"] = json!(to);
        return Some(args);
    }
    // (A time of its own: "tonight" and "tomorrow afternoon" are parts of the day.)
    let words: Vec<&str> = when.split_whitespace().collect();
    if let Some((at, true)) = when_span(&words, Local::now().naive_local()).map(|(_, _, at, timed)| (at, timed && says_clock(&words))) {
        args["at"] = json!(at.format("%H:%M").to_string());
    }
    Some(args)
}

/// A question about one appointment of his: "when is my dentist appointment?", "where is my
/// meeting tomorrow?", "how long is the project meeting?".
fn one_of_his(text: &str) -> Option<Value> {
    static ASKED: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| {
        const ASKS: &str = r"(?P<when>whens?(?: is| does)?|(?:at )?what (?:time|day|date) (?:is|does)|wann (?:ist|habe ich|beginnt)|um wie ?viel uhr ist)|(?P<where>wheres|where(?: is)?|wo ist|wo findet)|(?P<long>how long (?:is|does|will)|wie lange (?:dauert|geht))";
        // (Of what is only called a party or a match, his own is meant only where he says "my".)
        crate::pattern::re(&format!(
            r"^(?:(?:so|and|ok|okay|hey|please|can you|could you|do you know|tell me|remind me) )*(?:{ASKS}) (?:(?:my|the|our|mein|meine|der|die|das|den) (?:upcoming |coming )?(?P<about>.*?) ?(?:{APPOINTMENT})|(?:my|mein|meine) (?P<engaged>(?:[\w-]+ ){{0,2}}(?:{ENGAGEMENT}|dinner|lunch|breakfast|brunch|coffee)(?: with [\w-]+)?))(?P<rest>.*)$"
        ))
    });
    let said = plainly(text);
    let c = ASKED.captures(&said)?;
    let ask = ["when", "where", "long"].into_iter().find(|ask| c.name(ask).is_some())?;
    // (Only its day, or a word or two that belong to the question, may stand behind it.)
    let day = day_phrase(&c["rest"]);
    let idle = |w: &str| matches!(w, "again" | "exactly" | "scheduled" | "planned" | "set" | "start" | "starts" | "starting" | "begin" | "take" | "last" | "for" | "going" | "to" | "be" | "at" | "on" | "this" | "next" | "the" | "with" | "statt" | "nochmal");
    let rest: Vec<&str> = c["rest"].split_whitespace().collect();
    let with = rest.first() == Some(&"with");
    if rest.iter().enumerate().any(|(i, w)| !idle(w) && !(with && i == 1) && !when_word(w)) {
        return None;
    }
    let about = c.name("about").or_else(|| c.name("engaged")).map_or("", |m| m.as_str()).trim();
    // ("When is the next event": the next one of all.)
    if matches!(about, "next" | "nächste" | "nächster" | "nächsten" | "first" | "last") || about.split(' ').any(|w| matches!(w, "s" | "school" | "exam" | "test")) {
        return None;
    }
    // (A lesson stands in the timetable, not in his calendar.)
    if crate::kit_school::school_command(&crate::intents::normalize_phrase(text)).is_some() {
        return None;
    }
    let about = if with { format!("{about} {}", rest.get(1)?).trim().to_string() } else { about.to_string() };
    Some(json!({ "date_or_range": day.unwrap_or_else(|| "next 90 days".into()), "ask": ask, "about": about }))
}

/// "Delete the dentist appointment", "move my dentist appointment to four", "verschieb den
/// Zahnarzttermin auf Freitag um drei".
fn calendar_change(text: &str) -> Option<Route> {
    use crate::pattern::{re, Regex};
    use std::sync::LazyLock;
    static CHANGE: LazyLock<Regex> = LazyLock::new(|| {
        const LEAD: &str = r"(?:(?:hey|ok|okay)\s+)?(?:jai[,\s]+)?(?:(?:please|bitte)\s+|(?:can|could|would|will)\s+you\s+(?:please\s+)?|i\s+(?:need|want)\s+(?:you\s+)?to\s+|kannst\s+du\s+)?";
        const THE: &str = r"(?:(?:the|my|that|this|an?|den|meinen|das|mein|die|meine|diese[ns]?)\s+)?";
        const MOVE: &str = r"(?:move|reschedule|shift|postpone|delay|push|bring|change|rearrange|verschiebe?|verlege?|änder[en]?)";
        const WAY: &str = r"back|forward|up|nach\s+hinten|nach\s+vorne";
        re(&format!(
            r"(?i)^{LEAD}(?:take\s+{THE}(?P<taken>.+?)\s+off\s+(?:of\s+)?(?:my|the)\s+(?:calendar|schedule|agenda)|(?:delete|remove|cancel|erase|clear|scrap|wipe|drop|call\s+off|get\s+rid\s+of|lösche?|entferne?|streiche?)\s+{THE}(?P<what>.+?)|{MOVE}\s+{THE}(?P<shifted>.+?)(?:\s+(?P<way>{WAY})(?:\s+by|\s+um)?|\s+by|\s+um)\s+(?P<span>(?:\S+\s+){{1,3}}(?:minutes?|mins?|hours?|days?|weeks?|minuten?|stunden?|tage?n?|wochen?))(?:\s+(?P<way2>{WAY}|later|earlier|später|früher))?|{MOVE}\s+{THE}(?P<moved>.+?)\s+(?:back\s+|up\s+|forward\s+)?(?:to|until|till|auf)\s+(?P<when>.+?)|(?:rename|retitle)\s+{THE}(?P<named>.+?)\s+(?:to|as)\s+(?P<title>.+?)|benenne?\s+{THE}(?P<named2>.+?)\s+in\s+(?P<title2>.+?)\s+um)(?:\s+(?:please|bitte))?$"
        ))
    });
    static KIND: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"(?i)\s*(?:{APPOINTMENT}|appointments|events|meetings|termine|veranstaltungen|ereignisse)$")));
    static ENGAGED: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"(?i)(?:^|\s)(?:{ENGAGEMENT}|dinner|lunch|breakfast|brunch|coffee)(?:\s+with\s+.+)?$")));
    // ("The meeting with Max", "my appointment at the dentist": named by what stands behind it.)
    static WITH: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"(?i)^(?P<kind>.*?)\s*\b(?:{APPOINTMENT})\s+(?:with|at|for|about|called|named|titled|mit|bei|beim|für|namens)\s+(?:(?:the|my|dem|der)\s+)?(?P<who>.+)$")));
    // ("Next Monday's meeting", "… from tomorrow's calendar", "the event I have scheduled for Friday": the
    // day stands apart, and the calendar and his having it are no part of the name.)
    static DAYS_OWN: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^((?:(?:this|next)\s+)?(?:today|tonight|tomorrow|\w+day|morning|afternoon|evening))['’]?s\s+(.+)$"));
    static CALENDAR: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)(?:^|\s+)(?:from|off|on|in|of|aus|von)\s+(?:(?:my|the|meinem|dem)\s+)?(?:(today|tomorrow)['’]?s\s+)?(?:calendar|schedule|agenda|kalender)\b"));
    static HAS_IT: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\s+(?:(?:that|which)\s+)?(?:(?:i\s+have|i['’]?ve(?:\s+got)?|is|are)\s+)?(?:scheduled|planned|booked|set(?:\s+up)?)\b|\s+(?:(?:that|which)\s+)?i\s+have\b"));
    static LOOSE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\s+(?:for|on|at|with|from|this|für|am|um)$|^(?:for|on|at)$"));
    static ALL: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:(?:everything|all|any|whole|entire)(?:\s+(?:of|the|my|else|calendar|schedule|agenda|data|entries))*|(?:calendar|schedule|agenda|day|morning|afternoon|evening|week|month)(?:\s+(?:clean|empty|completely|entirely|of|from|for|the|my|this|next|week|month|year|everything|all|any|events|meetings|appointments))*)?$"));
    // ("Cancel my meeting with Lisa on Tuesday and reschedule it for Thursday": it is moved.)
    static INSTEAD: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:cancel|delete|remove|take)\s+(?P<what>.+?)\s+and\s+(?:reschedule|move|put|schedule|set)\s+(?:it|that)\s+(?:for|to|on|at)\s+(?P<when>.+)$"));
    static POINTED: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"(?i)\b(?:this|that|diese[ns]?)\s+(?:{APPOINTMENT})")));
    // ("Cancel my reminder for the dentist tomorrow": that is no appointment.)
    static ANOTHER: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:reminders?|timers?|alarms?|alerts?|erinnerung(?:en)?|weckers?)\b"));
    if ANOTHER.is_match(text) {
        return None;
    }
    if let Some(c) = INSTEAD.captures(text) {
        return calendar_change(&format!("move {} to {}", &c["what"], &c["when"]));
    }
    let fixed = crate::listening_lock::hours_in_figures(text);
    let c = CHANGE.captures(fixed.trim().trim_end_matches(['.', '!', '?']))?;
    let said = ["taken", "what", "shifted", "moved", "named", "named2"].into_iter().find_map(|name| c.name(name))?.as_str();
    let said = DAYS_OWN.captures(said).map_or_else(|| said.to_string(), |c| format!("{} {}", &c[2], &c[1]));
    // (Several by their hours, "everything after three", are not one: he asks which.)
    if hours_asked(&format!(" {}", said.to_lowercase())).is_some() {
        return None;
    }
    // ("Clear my day", "clear my afternoon": today's.)
    let part = said.to_lowercase().split(' ').next().unwrap_or("").to_string();
    if c.name("what").is_some() && ["day", "morning", "afternoon", "evening"].contains(&part.as_str()) && ALL.is_match(&said) {
        return route("modify_or_delete_calendar_event", json!({"title_or_uid": if part == "day" { "all" } else { "next" }, "action": "delete", "day": "today"}), Mode::Act);
    }
    let on_calendar = c.name("taken").is_some() || CALENDAR.is_match(&said) || [" scheduled", " planned", " booked"].iter().any(|kept| said.contains(kept)) && HAS_IT.is_match(&said);
    let said = HAS_IT.replace(&CALENDAR.replace(&said, " $1"), "").trim().to_string();
    // ("The dentist appointment on Friday": the day is not in its name.)
    let words: Vec<&str> = said.split_whitespace().collect();
    let now = Local::now().naive_local();
    let span = when_span(&words, now);
    let at = span.filter(|(a, b, _, timed)| *timed && says_clock(&words[*a..*b])).map(|(_, _, at, _)| at.format("%H:%M").to_string());
    let mut name = span.map_or_else(|| said.clone(), |(a, b, ..)| words[..a].iter().chain(&words[b..]).copied().collect::<Vec<_>>().join(" "));
    let engaged = ENGAGED.is_match(LOOSE.replace(&name, "").trim());
    let mut says_event = on_calendar || matches!(name.split(' ').next(), Some("calendar" | "schedule" | "agenda"));
    if let Some(c) = WITH.captures(&name.clone()) {
        says_event = true;
        name = if c["kind"].trim().is_empty() { c["who"].to_string() } else { c["kind"].trim().to_string() };
    }
    loop {
        let before = name.len();
        says_event |= KIND.is_match(&name);
        name = LOOSE.replace(&KIND.replace(&name, ""), "").trim().to_string();
        if name.len() == before {
            break;
        }
    }
    // (Which one, "the appointment" and "all appointments" do not say; "my meeting tomorrow", "my
    // three o'clock meeting" and "my next meeting" do.)
    let day = day_phrase(&said);
    // ("Delete this appointment", after he told of the next one: he names it and asks first.)
    let pointed = name.is_empty() && c.name("what").is_some() && POINTED.is_match(text);
    // ("Clear my calendar for Friday", "cancel all my meetings tomorrow": every one of them.)
    static EVERY: LazyLock<Regex> = LazyLock::new(|| {
        re(r"(?i)^(?:all|every|everything|whole|entire|calendar|schedule|agenda|appointments|events|meetings|alle|alles|jeden|ganzen|kalender|termine|veranstaltungen|ereignisse)\b")
    });
    let every = says_event && !pointed && at.is_none() && day.is_some() && c.name("what").is_some() && EVERY.is_match(&said) && ALL.is_match(&name);
    if says_event && (pointed || matches!(name.to_lowercase().as_str(), "next" | "upcoming" | "coming" | "following" | "nächste" | "nächsten" | "nächstes" | "nachfolgende" | "folgende") || ALL.is_match(&name) && (day.is_some() || at.is_some())) {
        name = "next".to_string();
    }
    if every {
        name = "all".to_string();
    }
    let which = name.split_whitespace().next().unwrap_or("").to_lowercase();
    if !every && (ALL.is_match(&name) || name != "next" && matches!(which.as_str(), "all" | "every" | "any" | "each" | "everything" | "next" | "last" | "first" | "alle" | "jeden" | "nächsten" | "letzten" | "calendar" | "schedule" | "agenda")) {
        return None;
    }
    let mut args = json!({"title_or_uid": name, "action": "move"});
    if let Some(day) = &day {
        args["day"] = json!(day);
    }
    if let Some(at) = at {
        args["at"] = json!(at);
    }
    if c.name("what").or(c.name("taken")).is_some() {
        // ("Cancel dinner tonight": what people have at a time, with its day.)
        args["action"] = json!("delete");
        return (says_event || engaged && day.is_some()).then(|| route("modify_or_delete_calendar_event", args, Mode::Act)).flatten();
    }
    // ("Rename my dentist appointment to checkup".)
    if let Some(title) = c.name("title").or(c.name("title2")) {
        args["new_title"] = json!(crate::pim::capitalise(title.as_str().trim()));
        return says_event.then(|| route("modify_or_delete_calendar_event", args, Mode::Act)).flatten();
    }
    if !says_event && !engaged {
        return None;
    }
    // ("Push it back by an hour".)
    if let Some(span) = c.name("span") {
        let minutes = crate::later::span_secs(span.as_str())? / 60;
        let earlier = c.name("way").or(c.name("way2")).is_some_and(|way| matches!(way.as_str().to_lowercase().as_str(), "forward" | "up" | "earlier" | "früher") || way.as_str().to_lowercase().ends_with("vorne"));
        args["shift_minutes"] = json!(if earlier { -minutes } else { minutes });
        return route("modify_or_delete_calendar_event", args, Mode::Act);
    }
    // ("To four": at four.)
    let when = c["when"].trim();
    let at = crate::listening_lock::hours_in_figures(&format!("at {when}"));
    let when = if at[3..].starts_with(|c: char| c.is_ascii_digit()) { at } else { when.to_string() };
    crate::pim::parse_datetime(&when, now)?;
    args["new_time"] = json!(when);
    route("modify_or_delete_calendar_event", args, Mode::Act)
}

/// Whether words of time name an hour: "tonight" and "tomorrow afternoon" are parts of a day.
fn says_clock(words: &[&str]) -> bool {
    words.iter().any(|w| *w == "noon" || *w == "midnight" || w.contains(':') || w.starts_with(|c: char| c.is_ascii_digit()) && !w.ends_with("th"))
}

/// "On Friday at two I have a meeting", "morgen habe ich um drei einen Zahnarzttermin": with what
/// stands in front behind it, as he mostly says it. None: no day and no time does.
fn time_last(said: &str) -> Option<String> {
    static TURNED: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| crate::pattern::re(r"(?i)^(habe?|treffe) ich\b"));
    let figures = crate::listening_lock::hours_in_figures(said);
    let words: Vec<&str> = figures.split_whitespace().collect();
    // (The hour may come later: "tomorrow I have a meeting at two".)
    let tells = words.iter().position(|w| matches!(w.to_lowercase().replace('’', "'").as_str(), "i" | "i'm" | "i've" | "we" | "we're" | "we've" | "habe" | "hab" | "treffe"))?;
    let (_, end, ..) = when_span(&words[..tells], Local::now().naive_local()).filter(|(begin, ..)| *begin == 0)?;
    let mut when = words[..end].join(" ");
    if let Some(first) = when.get_mut(..1).filter(|_| crate::pim::weekday_named(&words[0].to_lowercase()).is_none()) {
        first.make_ascii_lowercase();
    }
    Some(format!("{} {}", TURNED.replace(&words[end..].join(" "), "ich $1"), when.trim_end_matches(',')))
}

/// "I have a dentist appointment tomorrow at three", "ich habe morgen um drei einen
/// Zahnarzttermin": he offers to enter it (and does so on a yes).
fn calendar_statement(text: &str) -> Option<Route> {
    static HAVE: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| {
        crate::pattern::re(&format!(r"(?i)^(?:jai[,\s]+)?(?:i\s+have|i['’]?ve\s+got|i\s+got|ich\s+habe?)\s+(?P<what>.*?\b(?:a|an|my|einen|ein|eine|meinen?|meine)\s+(?:\S+\s+){{0,3}}?(?:{APPOINTMENT}|{ENGAGEMENT}|\S+(?:termin|arbeit|probe|prüfung|klausur|unterricht|training|ballspiel|heimspiel|feier|konzert|turnier))(?:\s.*)?|(?:(?:today|tomorrow|tonight|heute|morgen|(?:on|am|at|um|this|next|heute|morgen)\s+\S+)\s+){{0,2}}(?:\S+\s+)?(?:dinner|lunch|brunch|training|practice|rehearsal|lessons?|abendessen|mittagessen|unterricht|probe)(?:\s.*)?|(?:\S+\s+){{1,3}}(?:every|each|jede[nrs]?)\s+(?:(?:other|second|zweiten?)\s+)?(?:(?:mon|tues|wednes|thurs|fri|satur|sun)day|(?:mon|diens|donners|frei|sams|sonn)tag|mittwoch)s?\s.*\b(?:at|um|from|von)\s.+)$"))
    });
    // ("… so remind me at eight": the reminder is what he asks for.)
    static ASKS: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| crate::pattern::re(r"(?i)\?|\b(?:remind|erinner|wake\s+me|weck|alarm|timer)"));
    if ASKS.is_match(text) {
        return None;
    }
    // ("I'm meeting Max tomorrow at three", "meet with Max on Friday at six".)
    static MEETS: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| crate::pattern::re(r"(?i)^(?:jai[,\s]+)?(?:(?:i\s+am|i['’]?m|we\s+are|we['’]?re)\s+meeting(?:\s+up)?(?:\s+with)?|meet(?:ing)?\s+with|ich\s+treffe(?:\s+mich\s+mit)?)\s+(?P<who>\S+(?:\s+and\s+\S+)?\s.+)$"));
    let said = text.trim().trim_end_matches(['.', '!']);
    let read = |said: &str| HAVE.captures(said).map(|c| c["what"].to_string()).or_else(|| MEETS.captures(said).map(|c| format!("meeting with {}", &c["who"])));
    let what = read(said).or_else(|| read(&time_last(said)?))?;
    let entry = calendar_create_sentence(&format!("add {what} to my calendar"), true)?.args;
    // (With no day and no time there is nothing to enter.)
    let words: Vec<String> = crate::listening_lock::hours_in_figures(&what).split_whitespace().map(str::to_string).collect();
    let (a, b, at, _) = when_span(&words.iter().map(String::as_str).collect::<Vec<_>>(), Local::now().naive_local())?;
    let evening = if entry["start_time"].as_str()?.ends_with(&at.format("%H:%M").to_string()) { "" } else { " in the evening" };
    let every = entry["repeat"].as_str().map_or("", |every| if every.contains("other ") { "every other " } else { "every " });
    // ("At 3:00" is said as it was: at 3.)
    let when: Vec<&str> = words[a..b].iter().map(|w| w.strip_suffix(":00").filter(|hour| hour.parse::<u32>().is_ok_and(|hour| hour <= 12)).unwrap_or(w)).collect();
    let question = format!("Shall I enter \"{}\", {every}{}{evening}, in your calendar, Sir?", entry["title"].as_str()?, when.join(" "));
    route(crate::missing::TOOL, json!({"question": question, "offer": {"tool": "create_calendar_event", "args": entry}}), Mode::Act)
}

/// A word that can be part of a date or time: digits ("3", "16:00", "25th", "22.10."), day and
/// time words in English and German, weekday and month names, and the little words that join
/// them ("on", "at", "the", "um", "am").
pub(crate) fn when_word(word: &str) -> bool {
    let w = word.trim_matches(|c: char| !c.is_alphanumeric() && c != ':' && c != '.' && c != '\'').trim_end_matches('.').to_lowercase();
    if w.is_empty() {
        return false;
    }
    if w.starts_with(|c: char| c.is_ascii_digit()) {
        // (A house number is no time: "at 123 Main Street"; a year has its four figures.)
        let bare = w.chars().all(|c| c.is_ascii_digit());
        return if bare && w.len() > 2 { w.len() == 4 && (w.starts_with("19") || w.starts_with("20")) } else { w.len() <= 10 };
    }
    const WORDS: &[&str] = &[
        "today", "tomorrow", "tonight", "heute", "morgen", "übermorgen", "uebermorgen", "next", "this", "coming", "nächsten", "nächste", "naechsten",
        "naechste", "kommenden", "kommende", "diesen", "on", "at", "the", "of", "am", "um", "pm", "a.m", "p.m", "uhr", "o'clock", "oclock", "noon",
        "midnight", "morning", "afternoon", "evening", "mittag", "mitternacht", "früh", "frueh", "vormittag", "nachmittag", "abend", "abends", "week",
        "woche", "day", "after", "den", "dem", "from", "von", "to", "until", "till", "bis", "in", "hours", "hour", "minutes", "stunden", "stunde", "minuten",
    ];
    WORDS.contains(&w.as_str())
        || (crate::pim::weekday_named(&w).is_some() && w.len() >= 6)
        || (crate::pim::month_named(&w).is_some() && w.len() >= 4)
        || w == "mai"
}

/// The longest run of date/time words in `tokens` that really reads as a point in time, as
/// (first, end) token indices with the parsed start (and whether it had a time of day).
pub(crate) fn when_span(tokens: &[&str], now: chrono::NaiveDateTime) -> Option<(usize, usize, chrono::NaiveDateTime, bool)> {
    let mut best: Option<(usize, usize, chrono::NaiveDateTime, bool)> = None;
    // (May is a month beside a number: "May 12th", "the 12th of May".)
    let digit = |i: Option<usize>| i.and_then(|i| tokens.get(i)).is_some_and(|t| t.starts_with(|c: char| c.is_ascii_digit()));
    let may = |i: usize| tokens[i].trim_end_matches([',', '.']).eq_ignore_ascii_case("may") && (digit(Some(i + 1)) || digit(i.checked_sub(1)) || digit(i.checked_sub(2)));
    let when = |i: usize| when_word(tokens[i]) || may(i);
    let mut i = 0;
    while i < tokens.len() {
        if !when(i) {
            i += 1;
            continue;
        }
        let mut j = i;
        while j < tokens.len() && when(j) {
            j += 1;
        }
        // Inside the run, the longest sub-span that parses ("Room 7 on Friday at 9": the run
        // "7 on Friday at 9" does not, "on Friday at 9" does).
        'run: for len in (1..=j - i).rev() {
            for a in i..=j - len {
                let b = a + len;
                let phrase: Vec<String> = tokens[a..b].iter().map(|t| t.trim_matches(|c: char| matches!(c, ',' | ';' | '!' | '?' | '"')).to_string()).collect();
                let phrase = phrase.join(" ");
                let words_only = phrase.split_whitespace().all(|w| matches!(w.to_lowercase().as_str(), "on" | "at" | "the" | "of" | "am" | "um" | "den" | "dem" | "in" | "to" | "from" | "von" | "bis" | "until" | "till"));
                if words_only {
                    continue;
                }
                // ("At 4 pm at school": the second "at" is the school's.)
                let last = tokens[b - 1].to_lowercase();
                if len > 1 && (matches!(last.as_str(), "at" | "on" | "the" | "in" | "to" | "from" | "for" | "of" | "um" | "den" | "dem" | "der" | "von" | "bis" | "für") || last == "am" && !tokens[b - 2].starts_with(|c: char| c.is_ascii_digit())) {
                    continue;
                }
                if let Some((start, timed)) = crate::pim::parse_datetime(&phrase, now) {
                    if best.is_none_or(|(x, y, _, _)| len > y - x) {
                        best = Some((a, b, start, timed));
                    }
                    break 'run;
                }
            }
        }
        i = j;
    }
    best
}

/// The day and the hour of an entry, and the words left for its title. They may stand apart: "at 3 pm
/// with Dr Mueller on Friday", "on May 5th for the graduation at three".
fn day_and_hour<'a>(tokens: &[&'a str], now: chrono::NaiveDateTime) -> Option<(Vec<&'a str>, chrono::NaiveDateTime, bool)> {
    let (a, b, start, timed) = when_span(tokens, now)?;
    let rest: Vec<&str> = tokens[..a].iter().chain(&tokens[b..]).copied().collect();
    let here = tokens[a..b].join(" ");
    let clock = |words: &str| [" at ", " um ", " gegen "].iter().any(|at| format!(" {words}").to_lowercase().starts_with(at)) || words.contains(':');
    if let Some((c, d, _, other)) = when_span(&rest, now).filter(|(_, _, _, other)| *other != timed) {
        let there = rest[c..d].join(" ");
        let (day, hour) = if timed { (&there, &here) } else { (&here, &there) };
        let whole = if day_phrase(hour).is_none() && (timed || clock(hour)) { crate::pim::parse_datetime(&format!("{day} {hour}"), now) } else { None };
        if let Some((at, true)) = whole.filter(|_| other != timed) {
            return Some((rest[..c].iter().chain(&rest[d..]).copied().collect(), at, true));
        }
    }
    Some((rest, start, timed))
}

fn calendar_create_sentence(text: &str, calendar_word: bool) -> Option<Route> {
    static CREATE: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| {
        crate::pattern::Regex::new(r"(?i)^(?:(?:hey|ok|okay)\s+)?(?:jai[,\s]+)?(?:please\s+|bitte\s+|can you\s+|could you\s+|would you\s+|kannst du\s+|könntest du\s+)?(add|put|schedule|create|enter|make|book|set up|set|plan|note|trag|trage|erstelle|erstell|leg|lege|füge|fuege|setz|setze|notier|notiere|mach|mache)\s+(.+)$")
            .expect("valid calendar create regex")
    });
    // "add a new in my calender called test for 15h tommorw": the words spelt right first, so
    // "tomorrow" is a date and never part of the title.
    let fixed = crate::typos::normalize_user_input_typos(text);
    // ("Dentist tomorrow at three", "from three to five": the times in figures.)
    let mut fixed = crate::listening_lock::hours_in_figures(&fixed);
    // ("New appointment: dentist tomorrow at three", "Neuer Termin Zahnarzt morgen um drei".)
    if ["new ", "a new ", "neuer ", "neuen ", "ein neuer ", "einen neuen "].iter().any(|new| fixed.to_lowercase().starts_with(new)) {
        fixed.insert_str(0, "add ");
    }
    let (every, until) = take_repetition(&mut fixed).map_or((None, None), |(every, until)| (Some(every), until));
    let clean = fixed.trim().trim_end_matches(['.', '!', '?']).trim();
    let c = CREATE.captures(clean)?;
    let lower = clean.to_lowercase();
    // ("Set an appointment with Max", never "set a reminder for the meeting" or "set the event light to red".)
    static SETS: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| crate::pattern::re(&format!(r"^(?:me\s+|us\s+)?(?:an?|the|my|another)\s+(?:new\s+)?(?:[\w-]+\s+){{0,2}}?(?:{APPOINTMENT})(?:\s+(?:for|on|at|with|to|in|called|named|today|tomorrow|next|this)\b|$)")));
    if c[1].eq_ignore_ascii_case("set") && (!SETS.is_match(&c[2].to_lowercase()) || has_phrase(&lower, &["remind", "timer", "alarm"])) {
        return None;
    }
    // ("Mach meinen Kalender für Samstag frei": there is nothing to enter.)
    if c[1].to_lowercase().starts_with("mach") && (lower.ends_with(" frei") || lower.ends_with(" leer")) {
        return None;
    }
    let calendar_word = calendar_word || fuzzy_has(&words(clean), &["calendar", "kalender", "calender", "calandar"]);
    // (A "Zahnarzttermin" is one, a "terminal" is not: "make my terminal font 14".)
    let says_event = calendar_word || has_phrase(&lower.replace("terminal", ""), &["appointment", "event", "termin", "meeting", "eintrag"]);
    // "Schedule physics study tomorrow at 4 pm": scheduling something at a time is an event, too
    // (reminders, timers and alarms have their own tools).
    let scheduling = matches!(c[1].to_lowercase().as_str(), "schedule" | "plan" | "book")
        && !has_phrase(&lower, &["remind", "reminder", "timer", "alarm", "wecker", "erinner"]);
    // ("Trag morgen um 3 Zahnarzt ein": that is what a calendar is for.)
    // ("Trag am Montag Deutschtest ein": a day says it as well.)
    static ON_A_DAY: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| crate::pattern::re(r" (?:(?:(?:am|für|nächsten|diesen) )?(?:(?:mon|diens|donners|frei|sams|sonn)tag|mittwoch|sonnabend)|(?:für )?(?:morgen|übermorgen)|(?:am|für den) \d{1,2}\.)"));
    let entered = c[1].to_lowercase().starts_with("trag") && lower.ends_with(" ein") && (lower.contains(" um ") || ON_A_DAY.is_match(&lower)) && !["liste", "zettel"].iter().any(|list| lower.contains(list));
    // ("Add a party on New Year's Eve at 8 pm", "put dinner with grandma on Sunday at 6": what people
    // have at a time, on a day.)
    static ENGAGED: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| {
        crate::pattern::re(&format!(r"^(?:add|enter|put|create|set up)\s+(?:down\s+|in\s+)?(?:an?\s+|the\s+|my\s+)?(?:\w+\s+){{0,2}}?(?:{ENGAGEMENT}|dinner|lunch|breakfast|brunch|barbecue|bbq|wedding|sleepover|movie\s+night)\b"))
    });
    let engaged = || ENGAGED.is_match(lower.trim_start_matches("jai").trim_start_matches([',', ' '])) && !has_phrase(&lower, &["list", "timer", "alarm", "remind", "queue", "monitor", "screen", "widget"]) && day_phrase(clean).is_some();
    if !says_event && !scheduling && !entered && !engaged() {
        return None;
    }
    let mut body = c[2].to_string();
    // "to my (Apple) calendar", "in meinen Kalender ein", "zu meinem Kalender hinzu", wherever.
    static CAL_PART: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| {
        crate::pattern::Regex::new(r"(?i)\s*(?:to|in|into|on|onto|zu|in den|in meinen|in meinem|im|zum)\s+(?:my\s+|the\s+|meinen\s+|meinem\s+|den\s+|dem\s+)?(?:apple\s+|icloud\s+|google\s+)?(?:calendar|kalender|calender)(?:\s+(?:ein|hinzu|an))?\b").expect("valid calendar part regex")
    });
    body = CAL_PART.replace_all(&body, " ").to_string();
    // "a new calendar event", "einen neuen Termin": the kind of entry, not its title.
    static KIND: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| {
        crate::pattern::Regex::new(r"(?i)^(?:an?\s+|ein(?:en|e)?\s+)?(?:new\s+|neue[nrs]?\s+)?(?:calendar\s+|kalender)?(?:event|entry|appointment|termin|eintrag)\s*(?:for\s+|für\s+|fuer\s+)?").expect("valid calendar kind regex")
    });
    let before_kind = body.trim().to_string();
    // The kind word itself names an event Sir gives no title ("füge einen Termin um 15 Uhr
    // hinzu" is a "Termin" at 15:00).
    static KIND_WORD: std::sync::LazyLock<crate::pattern::Regex> =
        std::sync::LazyLock::new(|| crate::pattern::Regex::new(r"(?i)\b(event|entry|appointment|termin|eintrag)\b").expect("valid calendar kind word regex"));
    let kind_word = KIND.find(&before_kind).filter(|m| !m.as_str().trim().is_empty()).and_then(|m| KIND_WORD.find(m.as_str())).map(|w| crate::pim::capitalise(w.as_str()));
    body = KIND.replace(&before_kind, "").to_string();
    // "Add a new in my calendar called Test": the kind word left out ("a new", "einen neuen").
    if body == before_kind {
        // Only when the title or the time follows at once ("a new called Test", "a new for
        // tomorrow"): "add new year party" keeps its "new".
        static KIND_BARE: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| {
            crate::pattern::Regex::new(r"(?i)^(?:an?\s+|ein(?:en|e)?\s+)?(?:new|neue[nrs]?)\s+(?:one\s+)?((?:called|named|titled|namens|mit dem titel|titel|for|für|fuer|on|at|am|um|tomorrow|today|morgen|heute)\b.*)$")
                .expect("valid bare calendar kind regex")
        });
        body = KIND_BARE.replace(&before_kind, "$1").to_string();
    }
    // "all day" / "ganztägig".
    static ALL_DAY: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| {
        crate::pattern::Regex::new(r"(?i)\b(?:as an all[- ]day event|all[- ]day|the whole day|whole day|ganztägig|ganztaegig|ganztags|den ganzen tag)\b").expect("valid all-day regex")
    });
    let all_day_said = ALL_DAY.is_match(&body);
    body = ALL_DAY.replace_all(&body, " ").to_string();
    // "… called Gym" / "namens Zahnarzt": the title Sir names explicitly (a time may follow it).
    static NAMED: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| {
        crate::pattern::Regex::new(r"(?i)\b(?:called|named|titled|with the title|namens|mit dem titel|titel)\s+(.+)$").expect("valid named-title regex")
    });
    let (rest, named) = match NAMED.captures(&body) {
        Some(c) => (body[..c.get(0).map_or(0, |m| m.start())].to_string(), Some(c[1].trim_matches(|ch: char| ch == '"' || ch == '\'' || ch == ':').to_string())),
        None => (body.clone(), None),
    };
    let now = Local::now().naive_local();
    // The date and time: in the rest, else in the tail of the named title ("called Gym at 5").
    let rest_tokens: Vec<&str> = rest.split_whitespace().collect();
    let named_tokens: Vec<&str> = named.as_deref().map(|n| n.split_whitespace().collect()).unwrap_or_default();
    let (title_tokens, start, timed): (Vec<&str>, chrono::NaiveDateTime, bool) = if let Some((left, start, timed)) = day_and_hour(&rest_tokens, now) {
        (if named.is_some() { named_tokens.clone() } else { left }, start, timed)
    } else {
        day_and_hour(&named_tokens, now)?
    };
    // (A series begins on the first of its days whose hour is still to come.)
    let start = match &every {
        Some(every) => {
            // ("Gym every Friday at six": this evening's is still to come.)
            let start = if timed { crate::pim::in_the_evening(start, &body, now) } else { start };
            let days = crate::reminders::days_mask(&every.replace("other ", "")).unwrap_or(127);
            let fits = |at: chrono::NaiveDateTime| days >> at.weekday().num_days_from_monday() & 1 == 1 && if timed { at > now } else { at.date() >= now.date() };
            (0..14).map(|ahead| start + chrono::Duration::days(ahead)).find(|at| fits(*at)).unwrap_or(start)
        }
        None => start,
    };
    // An end time: "from 3 to 5 pm", "von 15 bis 17 Uhr" (inside the parsed span or after it).
    let end = {
        static UNTIL: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| {
            crate::pattern::Regex::new(r"(?i)\b(?:to|until|till|bis|-)\s+(\d{1,2}(?::\d{2})?\s*(?:am|pm|uhr)?)").expect("valid end-time regex")
        });
        UNTIL.captures(&body).and_then(|c| crate::pim::parse_datetime(&format!("at {}", &c[1]), start)).map(|(t, _)| start.date().and_time(t.time())).filter(|e| *e > start && timed)
    };
    const LEAD: &[&str] = &["mir", "uns", "a", "an", "the", "my", "ein", "eine", "einen", "der", "die", "das", "den", "mein", "meinen", "meine", "for", "für", "fuer", "to", "zu", "on", "at", "am", "um", "and", "und", ":", "-"];
    const TRAIL: &[&str] = &["on", "at", "for", "to", "am", "um", "zum", "zur", "für", "from", "von", "in", "and", "und", "with", ":", "-", "ein", "hinzu", "an"];
    let mut title: Vec<String> = title_tokens.iter().map(|t| t.trim_matches(|c: char| matches!(c, ',' | ';' | ':' | '"' | '\'')).to_string()).filter(|t| !t.is_empty()).collect();
    // ("The party for tomorrow at Max's": the day took nothing but its own words.)
    while let Some(left) = title.windows(2).position(|two| ["for", "on", "für", "am"].contains(&two[0].as_str()) && ["at", "in", "with", "im", "bei", "mit"].contains(&two[1].as_str())) {
        title.remove(left);
    }
    while title.first().is_some_and(|w| LEAD.contains(&w.to_lowercase().as_str())) {
        title.remove(0);
    }
    while title.last().is_some_and(|w| TRAIL.contains(&w.to_lowercase().as_str())) {
        title.pop();
    }
    let title = title.join(" ");
    // ("Dinner with Max at eight".)
    let evening = |at| crate::pim::in_the_evening(at, &format!("{title} {body}"), now);
    let (start, end) = if timed { (evening(start), end.map(evening)) } else { (start, end) };
    // ("A meeting at six", said at noon: this morning's six is over, this evening's is not.)
    let half = chrono::Duration::hours(12);
    let over = timed && every.is_none() && start.date() == now.date() && (1..12).contains(&start.hour()) && end.unwrap_or(start) <= now && start + half > now && !crate::pim::MORNING.is_match(&body);
    let (start, end) = if over { (start + half, end.map(|end| end + half)) } else { (start, end) };
    let title = match kind_word {
        Some(kind) if title.is_empty() && timed => kind,
        // ("An appointment with the dentist".)
        Some(kind) if ["with ", "mit "].iter().any(|with| title.to_lowercase().starts_with(with)) => format!("{kind} {title}"),
        _ => title,
    };
    if title.is_empty() {
        return None;
    }
    let all_day = all_day_said || !timed;
    let mut args = json!({
        "title": crate::pim::capitalise(&title),
        "start_time": start.format("%Y-%m-%d %H:%M").to_string(),
        "all_day": all_day,
    });
    if let Some(end) = end.filter(|_| !all_day) {
        args["end_time"] = json!(end.format("%Y-%m-%d %H:%M").to_string());
    }
    if let Some(every) = every {
        args["repeat"] = json!(every);
    }
    if let Some(until) = until {
        args["until"] = json!(until.to_string());
    }
    // ("Put that in my calendar for Friday": what "that" is, the conversation knows.)
    if args["title"].as_str().is_some_and(|title| ["it", "that", "this", "them", "das", "es", "dies"].contains(&title.to_lowercase().as_str())) {
        return None;
    }
    route("create_calendar_event", args, Mode::Act)
}

/// "Gym every Monday at six until March" is an entry that repeats: "every monday" and its last day, and
/// the sentence without them.
fn take_repetition(sentence: &mut String) -> Option<(String, Option<chrono::NaiveDate>)> {
    static EVERY: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| {
        const DAY: &str = "(?:mon|tues|wednes|thurs|fri|satur|sun)day|montag|dienstag|mittwoch|donnerstag|freitag|samstag|sonnabend|sonntag";
        crate::pattern::re(&format!(
            r"(?i)[\s,]+(?:(?:(?:for|für|on|am)\s+)?(?:every|each|jede[nrs]?)\s+(?P<other>(?:other|second|two|zweiten?|zwei)\s+)?(?P<each>(?:{DAY})(?:(?:\s*,\s*(?:and\s+|und\s+)?|\s+and\s+|\s+und\s+)(?:every\s+|jeden\s+)?(?:{DAY}))*|days?|tage?|weekday|weekend|werktag|wochenende|weeks?|wochen?|months?|monate?|years?|jahre?|(?P<daily>morning|afternoon|evening|night|morgen|abend))|on\s+(?P<on>(?:{DAY})s|weekdays|weekends))(?:\s+(?P<part>morning|afternoon|evening|night|abend|nachmittag))?\b"
        ))
    });
    if !EVERY.is_match(sentence) {
        return None;
    }
    let until = take_its_end(sentence, Local::now().date_naive());
    // ("Every month on the first": a day in words.)
    static ON_THE: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| crate::pattern::re(r"(?i)\b(?:month|monthly) on the (\p{L}+)\b|\bon the (\p{L}+) (?:of )?every month\b"));
    let first = ON_THE.captures(sentence).and_then(|c| c.get(1).or(c.get(2)).map(|word| (word.range(), crate::calc::ordinal_digits(word.as_str()).trim().to_string())));
    if let Some((word, day)) = first.filter(|(_, day)| day.starts_with(|c: char| c.is_ascii_digit())) {
        sentence.replace_range(word, &day);
    }
    let (range, every, part) = {
        let c = EVERY.captures(sentence)?;
        let part = c.name("daily").or(c.name("part")).map(|part| part.as_str().to_lowercase());
        let each = if c.name("daily").is_some() { "day" } else { c.name("each").or(c.name("on"))?.as_str() };
        (c.get(0)?.range(), format!("every {}{}", if c.name("other").is_some() { "other " } else { "" }, each.to_lowercase()), part)
    };
    // (Without a day of its own it begins today, or on the first day that fits.)
    let rest = format!("{}{}", &sentence[..range.start], &sentence[range.end..]);
    let today = match part.as_deref() {
        _ if day_phrase(&rest).is_some() => String::new(),
        Some("abend") => " heute Abend".to_string(),
        Some("nachmittag") => " heute Nachmittag".to_string(),
        Some("morgen") => " heute".to_string(),
        Some(part) => format!(" this {part}"),
        None => " today".to_string(),
    };
    sentence.replace_range(range, &today);
    Some((every, until))
}

/// "… until the 5th of March", "… this week": the last day of what repeats, and the sentence without it.
fn take_its_end(sentence: &mut String, today: chrono::NaiveDate) -> Option<chrono::NaiveDate> {
    let lower = sentence.to_lowercase();
    if lower.len() != sentence.len() {
        return None;
    }
    for week in [" this week", " diese woche"] {
        if let Some(at) = lower.find(week) {
            sentence.replace_range(at..at + week.len(), "");
            return Some(today + chrono::Duration::days(6 - i64::from(today.weekday().num_days_from_monday())));
        }
    }
    let (at, from) = [" until ", " till ", " bis zum ", " bis "].iter().find_map(|word| lower.find(word).map(|at| (at, at + word.len())))?;
    let ends: Vec<usize> = lower[from..].char_indices().filter(|(_, c)| *c == ' ').map(|(space, _)| from + space).chain([lower.len()]).take(5).collect();
    let (end, day) = ends.into_iter().rev().find_map(|end| {
        let words = lower[from..end].trim_matches(|c: char| !c.is_alphanumeric());
        // ("Until March": its first day.)
        crate::pim::parse_day(words, today).or_else(|| crate::pim::parse_day(&format!("1 {words}"), today).filter(|_| words.chars().all(char::is_alphabetic))).map(|day| (end, day))
    })?;
    sentence.replace_range(at..end, "");
    Some(day)
}

/// An offer in JAI's last reply ("Shall I check your WebUntis timetable?") that Sir's "yes"
/// accepts.
pub fn route_offer(reply: &str) -> Option<Route> {
    let lower = reply.to_lowercase();
    for sentence in lower.split(['.', '!', '?', '\n']) {
        let s = sentence.trim();
        for opener in ["shall i ", "should i ", "would you like me to ", "do you want me to ", "want me to ", "may i ", "soll ich "] {
            if let Some(i) = s.find(opener) {
                let rest = &s[i + opener.len()..];
                if let Some(r) = route_text(&format!("check {rest}?")) {
                    return Some(r);
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(text: &str) -> Option<&'static str> {
        route_text(text).map(|r| r.tool)
    }

    #[test]
    fn his_day_is_asked_about_in_everyday_words() {
        let asked = |text: &str| route_text(text).filter(|r| r.tool == "get_calendar_schedule" && r.args["ask"].is_string()).map(|r| ["date_or_range", "ask", "part", "at"].map(|key| r.args[key].as_str().unwrap_or("").to_string()));
        for (said, day, ask, part, at) in [
            ("What's my schedule for today?", "today", "plans", "", ""),
            ("what's my schedule like tomorrow", "tomorrow", "plans", "", ""),
            ("What does my upcoming week look like?", "this week", "plans", "", ""),
            ("what days am I busy this week", "this week", "plans", "", ""),
            ("what does my morning look like tomorrow", "tomorrow", "plans", "morning", ""),
            ("What does my day look like?", "today", "plans", "", ""),
            ("how does my week look", "this week", "plans", "", ""),
            ("How does next week look?", "next week", "plans", "", ""),
            ("Wie sieht meine Woche aus?", "this week", "plans", "", ""),
            ("Wie sieht meine kommende Woche aus?", "next week", "plans", "", ""),
            ("Was ist die nächste Veranstaltung?", "next 30 days", "next", "", ""),
            ("What have I got on tomorrow?", "tomorrow", "plans", "", ""),
            ("What do I have planned for this week?", "this week", "plans", "", ""),
            ("Do I have anything planned on Friday?", "friday", "plans", "", ""),
            ("do I have plans tonight", "today", "plans", "evening", ""),
            ("anything on today?", "today", "plans", "", ""),
            ("What's on tomorrow?", "tomorrow", "plans", "", ""),
            ("What's happening on Friday?", "friday", "plans", "", ""),
            ("who am I meeting today", "today", "plans", "", ""),
            ("Do I have a meeting this afternoon?", "today", "plans", "afternoon", ""),
            ("Is there a meeting on Saturday?", "saturday", "plans", "", ""),
            ("show me my meetings this Friday", "friday", "plans", "", ""),
            ("When is my next meeting?", "next 30 days", "next", "", ""),
            ("What do I have planned next?", "next 30 days", "next", "", ""),
            ("Am I free on Saturday?", "saturday", "free", "", ""),
            ("Am I free tomorrow at 4 pm?", "tomorrow", "free", "", "16:00"),
            ("do I have any meetings tomorrow at half past nine pm", "tomorrow", "plans", "", "21:30"),
            ("Do I have time tomorrow afternoon?", "tomorrow", "free", "afternoon", ""),
            ("Am I busy tomorrow?", "tomorrow", "busy", "", ""),
            ("open the calendar for next week", "next week", "plans", "", ""),
            ("do I have anything set for Friday", "friday", "plans", "", ""),
            ("What do I have to do this week?", "this week", "plans", "", ""),
            ("do I have football practice on Friday", "friday", "plans", "", ""),
            ("Was habe ich morgen vor?", "tomorrow", "plans", "", ""),
            ("Bin ich am Freitag frei?", "freitag", "free", "", ""),
            ("Habe ich am Freitag etwas vor?", "freitag", "busy", "", ""),
        ] {
            assert_eq!(asked(said), Some([day, ask, part, at].map(str::to_string)), "{said}");
        }
        let between = |text: &str| route_text(text).map(|r| ["date_or_range", "ask", "from", "to"].map(|key| r.args[key].as_str().unwrap_or("").to_string()));
        for (said, day, ask, from, to) in [
            ("What do I have between 1 and 3 pm tomorrow?", "tomorrow", "plans", "13:00", "15:00"),
            ("what's going on today from 10 to 2 pm", "today", "plans", "10:00", "14:00"),
            ("Am I free after five on Friday?", "friday", "free", "17:00", "24:00"),
            ("Am I free tomorrow after 5:30 pm?", "tomorrow", "free", "17:30", "24:00"),
            ("do I have anything before noon tomorrow", "tomorrow", "plans", "00:00", "12:00"),
        ] {
            assert_eq!(between(said), Some([day, ask, from, to].map(str::to_string)), "{said}");
        }
        for other in [
            "Do I have a test this week?", "What's on tonight?", "What's happening today?", "what's on my screen", "do I have time", "what do I have in my pocket", "am I free to go", "what's my day been like", "do I have anything on my shopping list today", "is there anything on Netflix tonight",
            "every day at 7:30 open my calendar", "clear my calendar", "clear my calendar for the dentist", "what are you doing tomorrow", "what's the plan", "do I have school tomorrow", "what's planned", "my schedule is a mess", "what have I got in my hand", "do I have new messages", "what's next", "how's my day",
        ] {
            assert_eq!(asked(other), None, "{other}");
        }
        // One appointment he names.
        let one = |text: &str| route_text(text).filter(|r| r.args["about"].is_string()).map(|r| ["ask", "about", "date_or_range"].map(|key| r.args[key].as_str().unwrap_or("").to_string()));
        for (said, ask, about, day) in [
            ("When is my dentist appointment?", "when", "dentist", "next 90 days"),
            ("what time is my meeting tomorrow", "when", "", "tomorrow"),
            ("Where is my meeting with Max?", "where", "max", "next 90 days"),
            ("how long is the project meeting on Friday", "long", "project", "friday"),
            ("When does my football practice start?", "when", "football practice", "next 90 days"),
            ("Wann ist mein Zahnarzttermin?", "when", "zahnarzt", "next 90 days"),
        ] {
            assert_eq!(one(said), Some([ask, about, day].map(str::to_string)), "{said}");
        }
        for other in ["when is the party", "when is the next event", "where is the meeting point", "what time is the match on tonight", "when is my next meeting", "how long is my flight simulator session", "when is my train"] {
            assert_eq!(one(other), None, "{other}");
        }
    }

    #[test]
    fn an_entry_is_moved_deleted_and_offered() {
        let args = |text: &str| route_text(text).map(|r| (r.tool, r.args));
        const CHANGE: &str = "modify_or_delete_calendar_event";
        for (said, name) in [("Delete the dentist appointment", "dentist"), ("Lösche den Zahnarzttermin", "Zahnarzt"), ("remove the project meeting", "project"), ("cancel my next meeting", "next"), ("Delete this appointment", "next"), ("Lösche diesen Termin", "next"), ("delete the following event", "next"), ("delete the next event", "next")] {
            assert_eq!(args(said), Some((CHANGE, json!({"title_or_uid": name, "action": "delete"}))), "{said}");
        }
        for (said, name, day) in [("cancel my dentist appointment on Friday", "dentist", "friday"), ("delete my meeting tomorrow", "next", "tomorrow"), ("cancel dinner tonight", "dinner", "today"), ("delete the appointment on Saturday", "next", "saturday")] {
            assert_eq!(args(said), Some((CHANGE, json!({"title_or_uid": name, "action": "delete", "day": day}))), "{said}");
        }
        // (Said in many ways, 2026-12-25: most of them only showed him the calendar.)
        for (said, name, day, at) in [
            ("remove the dentist from my calendar", "dentist", None, None),
            ("take the dentist off my calendar", "dentist", None, None),
            ("Please cancel the meeting with Max", "Max", None, None),
            ("delete the event I have scheduled for Friday", "next", Some("friday"), None),
            ("cancel tomorrow's meeting", "next", Some("tomorrow"), None),
            ("cancel my 3 pm meeting", "next", None, Some("15:00")),
            ("clear my calendar for Saturday", "all", Some("saturday"), None),

            ("cancel all my meetings tomorrow", "all", Some("tomorrow"), None),
            ("clear my day", "all", Some("today"), None),
            ("cancel my meeting tomorrow", "next", Some("tomorrow"), None),
            ("delete the meeting on Friday from my calendar", "next", Some("friday"), None),
            ("cancel all my appointments tomorrow", "all", Some("tomorrow"), None),
            ("remove my dinner event for Monday", "dinner", Some("monday"), None),
            ("call off the project meeting please", "project", None, None),
            ("clear my schedule for today", "all", Some("today"), None),
            ("clear my afternoon", "next", Some("today"), None),
            ("clear my day from meetings", "all", Some("today"), None),
        ] {
            let (tool, args) = args(said).unwrap_or_else(|| panic!("{said}"));
            assert_eq!((tool, args["action"].as_str(), args["title_or_uid"].as_str(), args["day"].as_str(), args["at"].as_str()), (CHANGE, Some("delete"), Some(name), day, at), "{said}: {args}");
        }
        for (said, name, minutes) in [("push my dentist appointment back by an hour", "dentist", 60), ("move the training up 30 minutes", "training", -30), ("Verschieb den Zahnarzttermin um eine Stunde", "Zahnarzt", 60)] {
            assert_eq!(args(said), Some((CHANGE, json!({"title_or_uid": name, "action": "move", "shift_minutes": minutes}))), "{said}");
        }
        assert_eq!(args("cancel my meeting with Lisa on Tuesday and reschedule it for Thursday"), Some((CHANGE, json!({"title_or_uid": "Lisa", "action": "move", "new_time": "Thursday", "day": "tuesday"}))));
        assert_eq!(args("move my meeting tomorrow to 3 pm"), Some((CHANGE, json!({"title_or_uid": "next", "action": "move", "new_time": "at 3 pm", "day": "tomorrow"}))));
        for (said, name, when) in [
            ("move the dentist appointment to four", "dentist", "at 4:00"),
            ("Change my dentist appointment to four", "dentist", "at 4:00"),
            ("Change the project meeting to Friday", "project", "Friday"),
            ("Move my dentist appointment to Friday at 3", "dentist", "Friday at 3"),
            ("reschedule the training to tomorrow", "training", "tomorrow"),
            ("Verschieb den Zahnarzttermin auf Freitag um drei", "Zahnarzt", "Freitag um 3:00"),
        ] {
            assert_eq!(args(said), Some((CHANGE, json!({"title_or_uid": name, "action": "move", "new_time": when}))), "{said}");
        }
        let at = |said: &str| args(said).filter(|(tool, _)| *tool == "create_calendar_event").map(|(_, args)| (args["title"].as_str().unwrap_or("").to_string(), args["all_day"] == true)).unwrap_or_else(|| panic!("{said}"));
        assert_eq!(at("Add an event lunch at one of the cafés on Friday"), ("Lunch at one of the cafés".to_string(), true));
        assert_eq!(args("Rename my dentist appointment to checkup"), Some((CHANGE, json!({"title_or_uid": "dentist", "action": "move", "new_title": "Checkup"}))));
        assert!(args("rename the project meeting in Room 4 to Standup").is_none_or(|(_, args)| args["new_title"] == "Standup"));
        assert_eq!(args("benenne den Zahnarzttermin in Kontrolle um").map(|(_, args)| args["new_title"].clone()), Some(json!("Kontrolle")));
        for not_one in ["rename the file to notes", "change the party mode to seven", "change the wallpaper to the meeting picture", "Cancel my reminder for the dentist tomorrow", "move the window to the left", "move my alarm to 7", "delete the file", "cancel the timer", "cancel the meeting", "delete all appointments", "move Discord to the second monitor", "delete the event log", "clear my calendar", "cancel all my appointments after 3 pm today", "cancel everything", "remove the timer", "clear the notifications", "push the window back by an inch"] {
            assert!(args(not_one).is_none_or(|(tool, _)| tool != CHANGE), "{not_one}");
        }
        // What he tells of himself is offered, not carried out and not looked up.
        for (said, title, at) in [("I have a dentist appointment tomorrow at three", "Dentist appointment", "15:00"), ("I've got a maths test on Friday", "Maths test", "00:00"), ("I have a haircut at 5 pm", "Haircut", "17:00")] {
            let (tool, args) = args(said).expect(said);
            assert_eq!((tool, args["offer"]["tool"].as_str()), (crate::missing::TOOL, Some("create_calendar_event")), "{said}");
            assert_eq!(args["offer"]["args"]["title"], title, "{said}");
            assert!(args["offer"]["args"]["start_time"].as_str().is_some_and(|t| t.ends_with(at)) && args["question"].as_str().is_some_and(|q| q.starts_with("Shall I enter")), "{said}: {args}");
        }
        for (said, title, at) in [("I have dinner with Max on Friday at eight", "Dinner with Max", "20:00"), ("I have football practice tomorrow at five", "Football practice", "17:00"), ("I have a concert on Saturday at eight", "Concert", "20:00"), ("I'm meeting Max tomorrow at three", "Meeting with Max", "15:00"), ("Ich habe am Freitag um sechs Training", "Training", "18:00")] {
            let (_, args) = args(said).filter(|(tool, _)| *tool == crate::missing::TOOL).unwrap_or_else(|| panic!("{said}"));
            let entry = &args["offer"]["args"];
            assert!(entry["title"] == title && entry["start_time"].as_str().is_some_and(|t| t.ends_with(at)), "{said}: {entry}");
        }
        for (said, title, at) in [("Tomorrow at three I have a dentist appointment", "Dentist appointment", "15:00"), ("Tomorrow I have a dentist appointment at three", "Dentist appointment", "15:00"), ("Morgen habe ich um drei einen Zahnarzttermin", "Zahnarzttermin", "15:00"), ("On May 5th I have a meeting at two", "Meeting", "14:00"), ("On Friday at two I have a meeting.", "Meeting", "14:00"), ("Am Freitag um zwei habe ich einen Zahnarzttermin", "Zahnarzttermin", "14:00"), ("Tomorrow at six pm I'm meeting Max", "Meeting with Max", "18:00")] {
            let (_, args) = args(said).filter(|(tool, _)| *tool == crate::missing::TOOL).unwrap_or_else(|| panic!("{said}"));
            let (entry, question) = (&args["offer"]["args"], args["question"].as_str().unwrap_or(""));
            assert!(entry["title"] == title && entry["start_time"].as_str().is_some_and(|t| t.ends_with(at)), "{said}: {entry}");
            assert!(!question.contains(" Tomorrow") && !question.contains(" On ") && !question.contains(" Am "), "{question}");
        }
        // An hour of today that is over is the evening's, unless he says the morning.
        let (_, entry) = args("Add a meeting at 06:00 to my calendar").expect("an entry");
        assert!(entry["start_time"].as_str().is_some_and(|t| t.ends_with("06:00")), "{entry}");
        let (_, entry) = args("Add a meeting today at six to my calendar").expect("an entry");
        let six = if Local::now().hour() < 6 { "06:00" } else { "18:00" };
        assert!(entry["start_time"].as_str().is_some_and(|t| t.ends_with(six)) || Local::now().hour() >= 18, "{entry}");
        for talk in ["I have no time for training tomorrow", "I have dinner ready", "I have to go to practice tomorrow", "I have a dentist appointment tomorrow so remind me at eight", "I have an update to install tonight", "Ich habe ein Beispiel für morgen", "I have a question about tomorrow", "Do I have an appointment tomorrow?", "I have a headache", "I had a dentist appointment yesterday", "I have a game"] {
            assert!(args(talk).is_none_or(|(tool, _)| tool != crate::missing::TOOL), "{talk}");
        }
    }

    #[test]
    fn explicit_school_questions_reach_webuntis() {
        for t in ["tell me what classes i have tomorrow", "tell me everything about my webuntis", "Was ist mein Stundenplan heute", "what's on my timetable on Friday?", "school schedule tomorrow"] {
            assert_eq!(tool(t), Some("check_school_schedule"), "{t}");
        }
        assert_eq!(route_text("what classes do i have tomorrow").unwrap().args["target_date"], "tomorrow");
        assert_eq!(route_text("what classes do i have tomorrow").unwrap().mode, Mode::Verbatim);
        assert_eq!(route_text("when do classes start tomorrow?").unwrap().mode, Mode::Phrase);
        assert_eq!(route_text("are any classes cancelled tomorrow").unwrap().args["only_cancellations"], true);
        assert_eq!(route_text("do i have any exams in my classes coming up?").unwrap().args["only_exams"], true);
        assert_eq!(tool("When do I need to leave for school tomorrow?"), None, "commute, not the timetable");
    }

    /// Homework is asked for at `kit_school`; to have some, to do it or to need music for it asks
    /// for nothing. His school's page is a page.
    #[test]
    fn homework_and_itslearning_are_no_magic_words() {
        for said in ["I have to do my homework", "play some music while I do my homework", "help me with my homework", "remind me to do my homework", "what homework do I have?", "I have to finish my assignments", "let me do my homework"] {
            assert_eq!(tool(said), None, "{said}");
        }
        for said in ["any new assignments?", "what assignments do I have", "what's new on itslearning", "check itslearning"] {
            assert_eq!(tool(said), Some("check_course_updates"), "{said}");
        }
        for said in ["Open itslearning.", "open my itslearning page", "öffne itslearning"] {
            assert_eq!(tool(said), Some("open_website"), "{said}");
        }
    }

    #[test]
    fn the_day_a_question_is_about() {
        for (said, day) in [
            ("what's in my calendar this weekend?", "weekend"),
            ("anything on the weekend", "weekend"),
            ("was habe ich nächstes Wochenende vor", "next weekend"),
            ("my calendar for next week", "next week"),
            ("what's planned for the week", "this week"),
            ("what's on my calendar on March 3rd?", "march 3rd"),
            ("what do I have on 3 March", "3 march"),
        ] {
            assert_eq!(day_phrase(said).as_deref(), Some(day), "{said}");
        }
    }

    #[test]
    fn calendar_mail_messages_and_phone() {
        assert_eq!(tool("what's in my calendar on Friday?"), Some("get_calendar_schedule"));
        let tomorrow = crate::pim::parse_day("tomorrow", Local::now().date_naive()).unwrap().to_string();
        let add = route_text("add dentist to my calendar tomorrow at 3 pm").unwrap();
        assert_eq!((add.tool, add.args["title"].as_str(), add.args["start_time"].as_str()), ("create_calendar_event", Some("Dentist"), Some(format!("{tomorrow} 15:00").as_str())));
        let add = route_text("Schedule a meeting with Max next Friday at 10 AM").unwrap();
        assert_eq!(add.args["title"], "Meeting with Max");
        for (said, title) in [("create an appointment with the dentist tomorrow at 3", "Appointment with the dentist"), ("trag morgen um 3 Zahnarzt ein", "Zahnarzt")] {
            let add = route_text(said).unwrap_or_else(|| panic!("{said}"));
            assert_eq!((add.args["title"].as_str(), add.args["start_time"].as_str()), (Some(title), Some(format!("{tomorrow} 15:00").as_str())), "{said}");
        }
        assert_eq!(tool("trag Milch in die Einkaufsliste ein"), None);
        assert_eq!(tool("do i have any new emails?"), Some("check_unread_emails"));
        for (said, who) in [("did I get an email from Amazon?", "amazon"), ("any emails from the school", "school"), ("have I got anything by mail from amazon.de?", "amazon.de"), ("habe ich eine Mail von Max Mustermann bekommen?", "max mustermann")] {
            assert_eq!(route_text(said).map(|r| (r.tool, r.args)), Some(("search_emails", json!({"query": who}))), "{said}");
        }
        assert_eq!(tool("any emails from today?"), Some("check_unread_emails"));
        assert_eq!(tool("anything new on Discord?"), Some("check_all_communications"));
        for said in ["Did anyone message me?", "Do I have new messages?", "Read my last message", "Hat mir jemand geschrieben?", "Who wrote to me?", "Who has texted me today?", "Did somebody message me?", "Wer hat mir geschrieben?"] {
            assert_eq!(tool(said), Some("check_all_communications"), "{said}");
        }
        assert_eq!(route_text("Zeig mir die Nachrichten"), None, "the news");
        // (jai.log, 2026-11-22: it read his inbox and the window stayed.)
        assert_eq!(tool("move the protocol window to my main monitor"), None);
        assert_eq!(tool("any new whatsapp messages?"), Some("check_whatsapp_messages"));
        assert_eq!(tool("send that to Max on WhatsApp"), None);
        assert_eq!(tool("how can i use you from my phone"), Some("show_mobile_satellite_instructions"));
        assert_eq!(tool("connect my phone"), Some("show_mobile_satellite_instructions"));
        assert_eq!(tool("pair my phone"), Some("show_mobile_satellite_instructions"));
        // ("Repair" holds "pair", "blink" holds "link".)
        assert_ne!(tool("how much does it cost to repair a phone"), Some("show_mobile_satellite_instructions"));
        assert_ne!(tool("why does my phone blink"), Some("show_mobile_satellite_instructions"));
        for s in ["pair my iPhone", "pair the iphone app", "Handy koppeln", "mein Handy mit dem PC verbinden", "Pairing mode", "Pairing Code."] {
            assert_eq!(tool(s), Some("show_mobile_satellite_instructions"), "{s}");
        }
        assert_eq!(tool("Also ich kann die Bücher hier nutzen auf meinem Handy. So kann ich hier Rezepte lesen und so, weißt du? Ja"), None, "told a friend");
        assert_eq!(tool("Bluetooth pairing mode"), None);
        assert_eq!(route_text("how can i use you from my phone").unwrap().args.get("topic"), None);
        // One address that never changes: the setup guide (Sir's own long sentence among them).
        for text in [
            "What do I have to do to set it up that I can use you as a website that has a static domain?",
            "How do I give your website a permanent address?",
            "Can you get a link that never changes?",
            "how can i use you with my own domain",
            "JAI, set up a static domain for your website",
            "Wie richte ich eine feste Domain für dich ein?",
        ] {
            let r = route_text(text).unwrap_or_else(|| panic!("{text}: not routed"));
            assert_eq!((r.tool, r.args["topic"].as_str()), ("show_mobile_satellite_instructions", Some("permanent_address")), "{text}");
        }
        assert_eq!(tool("what is a static domain"), None, "a question about the term, not about him");
        for text in [
            "How can I use you on my phone without being on the same Wi-Fi?",
            "Use JAI outside my Wi-Fi",
            "Wie kann ich dich unterwegs auf dem Handy nutzen?",
            "Can I reach you from anywhere over 4G?",
            "How do I get you on my iPad?",
            "Can I use Jai on my iPad?",
            "Kann ich dich auf meinem iPad benutzen?",
        ] {
            assert_eq!(tool(text), Some("show_mobile_satellite_instructions"), "{text}");
        }
        for text in ["How do I open your page on my phone?", "Can I control my PC from my phone?", "Kann ich den PC mit meinem Handy steuern?", "Can you hear me? I want JAI on my phone", "Wie kann ich dich auf meinem Handy öffnen?"] {
            assert_eq!(tool(text), Some("show_mobile_satellite_instructions"), "{text}");
        }
        for text in ["How do I take a screenshot on my phone?", "Why is Spotify crashing on my phone?", "Wie mache ich einen Screenshot auf meinem Handy?", "Netflix doesn't work on my iPad", "I watched a great film on my tablet yesterday", "Ich habe gestern am iPad gezockt"] {
            assert_eq!(tool(text), None, "{text}");
        }
        assert_eq!(tool("open spotify"), None);
        assert_eq!(tool("open my calendar"), None);
        assert_eq!(tool("open my school folder"), None);
        assert_eq!(route_text("what's my schedule tomorrow?").map(|r| r.args), Some(json!({ "ask": "plans", "date_or_range": "tomorrow" })));
        assert_eq!(route_offer("Shall I check your WebUntis timetable for tomorrow?").map(|r| r.tool), Some("check_school_schedule"));
    }

    #[test]
    fn music_never_uses_a_schedule_fast_path() {
        for text in ["Can you play a specific playlist?", "list my playlists", "what song is playing", "play my school schedule playlist",
            "Spotify calendar", "what is my timetable while music plays", "Can you play Highway to Hell?", "JaysRock", "keep my classes quiet", "what can you do?"] {
            assert!(!route_text(text).is_some_and(|route| matches!(route.tool, "check_school_schedule" | "get_calendar_schedule")), "{text}");
        }
        assert_eq!(capability_topic("Can you play a specific playlist?"), Some("music"));
        assert_eq!(capability_topic("What can you do?"), Some("all"));
        assert_eq!(capability_topic("Can you play my playlist JaysRock?"), None);
        assert_eq!((capability_topic("Can you pause the music?"), capability_topic("Are you able to play music?")), (None, Some("music")));
    }

    #[test]
    fn creation_and_interface_requests_never_read_the_calendar() {
        for text in ["Can you create a new event in my calendar?", "Can you create a new event?", "can you make the interface cleaner?",
            "Kannst du einen Termin eintragen?", "add a new entry to my calendar", "Make the interface less full"] {
            assert!(!route_text(text).is_some_and(|r| r.tool == "get_calendar_schedule"), "{text}");
        }
        assert!(calendar_creation_intent("Can you create a new event in my calendar?"));
        assert!(!calendar_creation_intent("What's in my calendar tomorrow?"));
        assert_eq!(calendar_title("Can you create a new event called Maths exam?").as_deref(), Some("Maths exam"));
        let add = route_text("Add Maths exam on Friday at 9 AM to my calendar").unwrap();
        assert_eq!((add.tool, add.args["title"].as_str()), ("create_calendar_event", Some("Maths exam")));
        let details = calendar_details("Maths exam on Friday at 9 AM", None).unwrap();
        assert_eq!(details.tool, "create_calendar_event");
        assert_eq!(calendar_details("Friday at 9 AM", Some("maths exam")).unwrap().args["title"], "Maths exam");
        assert_eq!(tool("what's in my calendar on Friday?"), Some("get_calendar_schedule"), "reading still works");
        assert_eq!(tool("what's in my calender tomorrow"), Some("get_calendar_schedule"), "a misspelling still works");
    }

    #[test]
    fn screen_questions_never_read_the_calendar() {
        for text in ["What's on my screen right now?", "what is on my monitor", "Was ist auf meinem Bildschirm?", "what's on today", "what do you see on my display?"] {
            assert!(!route_text(text).is_some_and(|r| r.tool == "get_calendar_schedule"), "{text}");
        }
        assert_eq!(tool("what events do I have today?"), Some("get_calendar_schedule"));
        assert_eq!(tool("am I free on Friday?"), Some("get_calendar_schedule"));
        assert_eq!(tool("remind me what's in my calendar tomorrow"), Some("get_calendar_schedule"));
        assert_eq!(tool("remind me at eight that I have a dentist appointment tomorrow"), None, "a reminder");
    }

    #[test]
    fn calendar_creation_reads_every_phrasing() {
        let today = Local::now().date_naive();
        let day = |d: i64| match d { 1 => crate::pim::parse_day("tomorrow", today).unwrap(), 2 => crate::pim::parse_day("day after tomorrow", today).unwrap(), _ => today + chrono::Duration::days(d) }.to_string();
        let add = |text: &str| route_text(text).unwrap_or_else(|| panic!("no route for '{text}'")).args;
        let a = add("Add Dentist to my calendar on Friday at 4 PM");
        assert_eq!(a["title"], "Dentist");
        assert!(a["start_time"].as_str().unwrap().ends_with("16:00") && a["all_day"] == false, "{a}");
        // An entry that repeats: how often, and the first of its days.
        for (said, title, repeat, weekday, time) in [
            ("Add gym to my calendar every Monday at 6 pm", "Gym", "every monday", Some(0), "18:00"),
            ("Put piano lessons in my calendar every Tuesday and Thursday at half past four", "Piano lessons", "every tuesday and thursday", None, "16:30"),
            ("Schedule a team meeting every other Friday at 10 am", "Team meeting", "every other friday", Some(4), "10:00"),
            ("Add an event called Guitar every evening at 8", "Guitar", "every day", None, "20:00"),
            ("Add rent to my calendar every month on the first", "Rent", "every month", None, "all day"),
            ("Trage für jeden Tag um 12:30 Mittagessen ein", "Mittagessen", "every tag", None, "12:30"),
            ("Trag jeden Montag um 18 Uhr Training in meinen Kalender ein", "Training", "every montag", Some(0), "18:00"),
        ] {
            let a = add(said);
            assert_eq!((a["title"].as_str(), a["repeat"].as_str()), (Some(title), Some(repeat)), "{said}: {a}");
            let first = chrono::NaiveDateTime::parse_from_str(a["start_time"].as_str().unwrap(), "%Y-%m-%d %H:%M").unwrap();
            assert_eq!(if a["all_day"] == true { "all day".to_string() } else { first.format("%H:%M").to_string() }, time, "{said}: {a}");
            assert!(weekday.is_none_or(|day| first.weekday().num_days_from_monday() == day) && first.date() >= today, "{said}: {a}");
            assert!(title != "Rent" || first.day() == 1, "{said}: {a}");
        }
        let sunday = today + chrono::Duration::days(6 - i64::from(today.weekday().num_days_from_monday()));
        let a = add("Add lunch with Max to my calendar every day this week at noon");
        assert_eq!((a["title"].as_str(), a["until"].as_str()), (Some("Lunch with Max"), Some(sunday.to_string().as_str())), "{a}");
        let a = add("Add swimming every Tuesday until March 5th to my calendar");
        assert!(a["title"] == "Swimming" && a["repeat"] == "every tuesday" && a["until"].as_str().unwrap().ends_with("-03-05"), "{a}");
        // ("I have gym every Monday at six" is offered as well.)
        let a = add("I have gym every Monday at six");
        assert_eq!((a["offer"]["args"]["title"].as_str(), a["offer"]["args"]["repeat"].as_str()), (Some("Gym"), Some("every monday")), "{a}");
        assert!(a["question"].as_str().unwrap().contains("every Monday at 6"), "{a}");
        let a = add("Create a calendar event for tomorrow at 5 pm called Gym");
        assert_eq!((a["title"].as_str(), a["start_time"].as_str()), (Some("Gym"), Some(format!("{} 17:00", day(1)).as_str())));
        let a = add("Trag Zahnarzt morgen um 16 Uhr in meinen Kalender ein");
        assert_eq!((a["title"].as_str(), a["start_time"].as_str()), (Some("Zahnarzt"), Some(format!("{} 16:00", day(1)).as_str())));
        let a = add("Trag Mathe Klausur übermorgen in meinen Kalender ein");
        assert_eq!((a["title"].as_str(), a["all_day"].as_bool()), (Some("Mathe Klausur"), Some(true)));
        assert!(a["start_time"].as_str().unwrap().starts_with(&crate::pim::parse_day("day after tomorrow", today).unwrap().to_string()));
        let a = add("Füge Elternabend am Freitag um 19 Uhr zu meinem Kalender hinzu");
        assert_eq!(a["title"], "Elternabend");
        assert!(a["start_time"].as_str().unwrap().ends_with("19:00"));
        let a = add("Add Gym to my calendar all day on Saturday");
        assert_eq!((a["title"].as_str(), a["all_day"].as_bool()), (Some("Gym"), Some(true)));
        // (The day and the hour stand apart: until 2026-12-25 such an entry was made for today.)
        for (said, title, on, at) in [
            ("Add a dentist appointment at 3 pm with Dr Mueller the day after tomorrow", "Dentist appointment with Dr Mueller", 2, "15:00"),
            ("Schedule a meeting at 10 with Max about the project tomorrow", "Meeting with Max about the project", 1, "10:00"),
            ("Add a meeting at 4 pm at school tomorrow", "Meeting at school", 1, "16:00"),
            ("Create an event tomorrow for the graduation at 3 pm", "Graduation", 1, "15:00"),
            ("Add dinner with Max at 7 at the Italian place tomorrow", "Dinner with Max at the Italian place", 1, "19:00"),
            ("Add the birthday party for tomorrow 2 p.m. at 123 Main Street to my calendar", "Birthday party at 123 Main Street", 1, "14:00"),
        ] {
            let a = add(said);
            assert_eq!((a["title"].as_str(), a["start_time"].as_str(), a["all_day"].as_bool()), (Some(title), Some(format!("{} {at}", day(on)).as_str()), Some(false)), "{said}");
        }
        let a = add("Put football practice in my calendar next week");
        assert_eq!(a["title"], "Football practice");
        assert!(a["start_time"].as_str().unwrap().starts_with(&day(7)));
        let a = add("Add a new event: Team call from 3 pm to 5 pm tomorrow");
        assert_eq!(a["title"], "Team call");
        assert!(a["start_time"].as_str().unwrap().ends_with("15:00") && a["end_time"].as_str().unwrap().ends_with("17:00"), "{a}");
        let a = add("Schedule Room 101 review in my calendar on Monday at 9");
        assert_eq!(a["title"], "Room 101 review");
        assert!(a["start_time"].as_str().unwrap().ends_with("09:00"));
        let a = add("Erstelle einen Termin ganztägig am Sonntag namens Familienfest");
        assert_eq!((a["title"].as_str(), a["all_day"].as_bool()), (Some("Familienfest"), Some(true)));
        // Times said in words, and an entry that begins with what it is.
        for (said, title, start, end) in [
            ("Add an event dentist tomorrow at three", "Dentist", "15:00", None),
            ("Put dentist in my calendar tomorrow at half past nine", "Dentist", "09:30", None),
            ("Add an event training from three to five tomorrow", "Training", "15:00", Some("17:00")),
            ("Add an event party tomorrow at eight in the evening", "Party", "20:00", None),
            ("Trag morgen um drei Zahnarzt ein", "Zahnarzt", "15:00", None),
            ("Neuer Termin: Zahnarzt morgen um halb vier", "Zahnarzt", "15:30", None),
            ("New appointment dentist tomorrow at quarter to four", "Dentist", "15:45", None),
        ] {
            let a = add(said);
            assert_eq!((a["title"].as_str(), a["start_time"].as_str()), (Some(title), Some(format!("{} {start}", day(1)).as_str())), "{said}: {a}");
            assert_eq!((a["all_day"].as_bool(), a["end_time"].as_str()), (Some(false), end.map(|end| format!("{} {end}", day(1))).as_deref()), "{said}: {a}");
        }
        // Without a date there is nothing to add: JAI asks instead.
        assert!(route_text("Add a new event to my calendar").is_none_or(|r| r.tool != "create_calendar_event"));
    }

    #[test]
    fn typos_missing_noun_and_european_time() {
        let tomorrow = crate::pim::parse_day("tomorrow", Local::now().date_naive()).unwrap().to_string();
        // The screenshot: no "event", "calender", "tommorw" and "15h".
        let a = route_text("add a new in my calender called test for 15h tommorw").unwrap();
        assert_eq!(a.tool, "create_calendar_event");
        assert_eq!((a.args["title"].as_str(), a.args["start_time"].as_str(), a.args["all_day"].as_bool()), (Some("Test"), Some(format!("{tomorrow} 15:00").as_str()), Some(false)));
        let a = route_text("schedule physics study tomorrow at 4pm").unwrap().args;
        assert_eq!((a["title"].as_str(), a["start_time"].as_str()), (Some("Physics study"), Some(format!("{tomorrow} 16:00").as_str())));
        let a = route_text("trag morgen um 15 uhr test in meinen kalender ein").unwrap().args;
        assert_eq!((a["title"].as_str(), a["start_time"].as_str()), (Some("Test"), Some(format!("{tomorrow} 15:00").as_str())));
        let a = route_text("put dentist in my calendar for 15h30 tomorrow").unwrap().args;
        assert_eq!((a["title"].as_str(), a["start_time"].as_str()), (Some("Dentist"), Some(format!("{tomorrow} 15:30").as_str())));
        // "new" stays when it is part of the title.
        let a = route_text("add new year party to my calendar tomorrow at 20:00").unwrap().args;
        assert_eq!(a["title"], "New year party");
        // A reminder is no calendar event.
        assert!(route_text("schedule a reminder tomorrow at 4pm").is_none_or(|r| r.tool != "create_calendar_event"));
        assert_eq!(calendar_title("add a new event called test for 15h tommorw").as_deref(), Some("Test"));
    }

    #[test]
    fn german_date_before_calendar_title() {
        let route = route_text("Trag morgen um 16 Uhr Mathe lernen in meinen Kalender ein").unwrap();
        assert_eq!(route.tool, "create_calendar_event");
        assert_eq!(route.args["title"], "Mathe lernen");
        assert!(route.args["start_time"].as_str().unwrap().ends_with("16:00"));
    }
}
