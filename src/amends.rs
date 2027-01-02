//! What he changes right after he ordered it: "make it eight" after an alarm, "at ten" after a
//! reminder, "fifteen minutes instead" after a timer, "push it back to four" after an appointment,
//! "cancel it". What his last order set is kept for two minutes, and anything else he says ends it.
//! (The model answered "make it eight" with the weather, 2026-12-25.)

use crate::intents::Intent;
use crate::pattern::{re, Regex};
use crate::reminders::Reminder;
use crate::widgets::{DynamicWidgetSpec, TimerMode, WidgetKind};
use chrono::{Datelike, Duration as Span, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone};
use serde_json::{json, Value};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

/// For how long "make it eight" still means what his last order set.
const STILL: Duration = Duration::from_secs(120);

/// What an order set.
#[derive(Debug, Clone, PartialEq)]
enum Set {
    /// An entry of the calendar, by its own id, its name, and when it is ("on Friday at 17:00").
    Entry(String, String, String),
    /// An alarm, by when it rings next, and whether it does again after that.
    Alarm(NaiveDateTime, bool),
    /// A reminder, by its number.
    Reminder(i64),
    /// A timer, by its widget's id (one he only asked about by its name; "": the one that runs).
    Timer(String),
    /// An order put off (`later` knows the last one).
    Order,
    /// One of these that he only asked about.
    Asked(Box<Set>),
}

/// What an order set, the seconds of the unit it was said in ("in ten minutes": 60; None: by the
/// clock), and since when.
type Kept = (Set, Option<i64>, Instant);

/// What his last order set.
static LAST: Mutex<Option<Kept>> = Mutex::new(None);

/// What his sentence took up, and what stood before his last change: "undo that" makes that "it" again.
static BEFORE: Mutex<(Option<Kept>, Option<Kept>)> = Mutex::new((None, None));

fn keep(set: Set, unit: Option<i64>) {
    *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some((set, unit, Instant::now()));
}

/// The appointment an order was about. `asked`: he was only told of it.
pub fn entry(e: &crate::calendar_client::CalEvent, asked: bool) {
    let day = crate::pim::on_day(e.start.date(), Local::now().date_naive());
    let entry = Set::Entry(e.uid.clone(), e.title.clone(), if e.all_day { day } else { format!("{day} at {}", e.start.format("%H:%M")) });
    keep(if asked { Set::Asked(Box::new(entry)) } else { entry }, None);
}

/// He goes on to something else.
pub fn forget() {
    *LAST.lock().unwrap_or_else(|e| e.into_inner()) = None;
    BEFORE.lock().unwrap_or_else(|e| e.into_inner()).0 = None;
}

/// Keeps what the order just carried out has set. `said`: the order in his words.
pub fn note(tool: &str, args: &Value, output: &str, said: &str) {
    static NUMBER: LazyLock<Regex> = LazyLock::new(|| re(r"^Reminder #(\d+)"));
    static AFTER: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\bin\s+(?:\S+\s+){1,4}?(seconds?|minutes?|mins?|hours?|sekunden?|minuten?|stunden?)\b"));
    static LASTS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(seconds?|minutes?|mins?|hours?|sekunden?|minuten?|stunden?)\b"));
    let mut before = BEFORE.lock().unwrap_or_else(|e| e.into_inner());
    if tool == "undo_last_action" {
        *LAST.lock().unwrap_or_else(|e| e.into_inner()) = before.1.take().map(|(set, unit, _)| (set, unit, Instant::now()));
        return;
    }
    if !crate::tools::only_looks(tool, args) {
        before.1 = before.0.take();
    }
    let action = args["action"].as_str().unwrap_or("set");
    // (What he only asked about: his next alarm, the one reminder there is, the timer set before.)
    static NEXT: LazyLock<Regex> = LazyLock::new(|| re(r"^\w+ (\d\d\.\d\d\.) (\d\d:\d\d)(?: .*)?\((once)?"));
    static ONE: LazyLock<Regex> = LazyLock::new(|| re(r"^#(\d+) [^\n]*$"));
    let asked = match (tool, action) {
        ("set_smart_morning_alarm", "list") => NEXT.captures(output).and_then(|c| Some(Set::Alarm(rings(&format!("({}) at {}", &c[1], &c[2]))?, c.get(3).is_none()))),
        ("reminders", "list" | "show" | "next") => ONE.captures(output.trim()).and_then(|c| c[1].parse().ok()).map(Set::Reminder),
        ("timer_left", _) => {
            let last = before.0.clone().map(|(set, ..)| if let Set::Asked(set) = set { *set } else { set }).filter(|set| args["name"].is_null() && matches!(set, Set::Timer(_)));
            Some(last.unwrap_or_else(|| Set::Timer(args["name"].as_str().unwrap_or("").to_lowercase())))
        }
        _ => None,
    };
    if let Some(set) = asked {
        let unit = matches!(set, Set::Timer(_)).then_some(60);
        return keep(Set::Asked(Box::new(set)), unit);
    }
    let set = match tool {
        "set_smart_morning_alarm" if matches!(action, "set" | "add" | "create" | "move" | "change") => rings(output).map(|at| Set::Alarm(at, args["repeat"].as_str().is_some_and(|again| !matches!(again, "" | "once" | "none")))),
        "school_day" if args["always"] == true => rings(output).map(|at| Set::Alarm(at, true)),
        "reminders" => NUMBER.captures(output).and_then(|c| c[1].parse().ok()).map(Set::Reminder),
        "create_or_update_widget" if args["mode"] == "countdown" || args["add_seconds"].is_number() || args["set_seconds"].is_number() => output.split('\'').nth(1).map(|id| Set::Timer(id.to_string())),
        // (One on his phone goes by the same name there; without one it is the last.)
        crate::phone_link::DO if args["kind"] == "timer" && args["args"]["cmd"].as_str().is_none_or(|cmd| matches!(cmd, "add" | "set to")) => {
            let called = args["args"]["label"].as_str().or(args["args"]["name"].as_str()).filter(|name| name.parse::<u64>().is_err()).unwrap_or("");
            Some(Set::Timer(format!("timer_{}", called.to_lowercase())))
        }
        crate::later::TOOL if output.starts_with("Planned for") => Some(Set::Order),
        _ => None,
    };
    let Some(set) = set else { return };
    let timer = matches!(set, Set::Timer(_));
    let unit = if timer { &LASTS } else { &AFTER }.captures(said).map(|c| match c[1].to_lowercase().chars().next() {
        Some('h') => 3600,
        Some('s') if c[1].to_lowercase().starts_with("se") => 1,
        Some('s') => 3600,
        _ => 60,
    });
    keep(set, unit.or(timer.then_some(60)));
}

/// When the alarm rings that was set or moved: "Alarm: tomorrow (26.12.) at 07:30".
fn rings(output: &str) -> Option<NaiveDateTime> {
    static AT: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:at|to) (\d\d:\d\d)\b"));
    static DAY: LazyLock<Regex> = LazyLock::new(|| re(r"\((\d\d)\.(\d\d)\.\)"));
    let (at, today) = (NaiveTime::parse_from_str(&AT.captures(output)?[1], "%H:%M").ok()?, Local::now().date_naive());
    let day = DAY.captures(output)?;
    let of = |year| NaiveDate::from_ymd_opt(year, day[2].parse().ok()?, day[1].parse().ok()?);
    of(today.year()).filter(|day| *day >= today).or_else(|| of(today.year() + 1)).map(|day| day.and_time(at))
}

/// "Thanks", "okay, perfect": that ends nothing.
pub fn only_thanks(text: &str) -> bool {
    static THANKS: LazyLock<Regex> = LazyLock::new(|| {
        re(r"(?i)^(?:(?:ok|okay|thanks|thank\s+you|cheers|good|great|perfect|nice|cool|awesome|super|alright|all\s+right|very\s+(?:good|well|much)|fine|got\s+it|danke(?:\s+(?:schön|dir))?|gut|prima|passt|alles\s+klar|jai|sir|so\s+much|a\s+lot)\b[\s,.!]*)+$")
    });
    THANKS.is_match(text.trim())
}

/// The order that changes what his last one set. None: he goes on to something else.
pub fn goes_on(text: &str, widgets: &[DynamicWidgetSpec], reminders: &[Reminder]) -> Option<Intent> {
    let last = LAST.lock().unwrap_or_else(|e| e.into_inner()).take().filter(|(.., at)| at.elapsed() < STILL);
    BEFORE.lock().unwrap_or_else(|e| e.into_inner()).0.clone_from(&last);
    let (set, unit, _) = last?;
    let told = when_of(&set, text, reminders);
    if told.is_some() {
        keep(set, unit);
        return told;
    }
    amended(&set, unit, text, widgets, reminders)
}

/// "When's that due?", "wann war das nochmal?" about what he has just set: told, and it stays what he talks about.
fn when_of(set: &Set, text: &str, reminders: &[Reminder]) -> Option<Intent> {
    if !asks_when(text) {
        return None;
    }
    let due = match set {
        Set::Asked(set) => return when_of(set, text, reminders),
        Set::Entry(_, title, when) => return Some(Intent::Answer(format!("{title}, {when}, Sir."))),
        Set::Timer(id) => return Some(Intent::Tool { name: "timer_left", args: if id.is_empty() { json!({}) } else { json!({ "name": id }) } }),
        Set::Order => match crate::later::last_set() {
            Some((.., due)) => due,
            None => return Some(Intent::Tool { name: crate::later::TOOL, args: json!({ "action": "list" }) }),
        },
        Set::Alarm(at, _) => chrono::TimeZone::from_local_datetime(&Local, at).earliest()?,
        Set::Reminder(id) => reminders.iter().find(|r| r.id == *id)?.due(),
    };
    let now = Local::now();
    let minutes = ((due - now).num_seconds() + 30) / 60;
    // (An alarm that rang: the next one.)
    if minutes < 1 && matches!(set, Set::Alarm(..)) {
        return Some(Intent::Tool { name: "set_smart_morning_alarm", args: json!({ "action": "list" }) });
    }
    let ahead = if minutes < 1440 { format!(", in {}", crate::reminders::spoken_duration(minutes.max(1) * 60)) } else { String::new() };
    Some(Intent::Answer(format!("{}, Sir{ahead}.", crate::pim::capitalise(&crate::reminders::spoken_when(due, now)))))
}

fn asks_when(text: &str) -> bool {
    static WHEN: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"(?i)^(?:(?:and|so|wait|ok|okay|und)[,\s]+)*(?:when(?:['’]?s|\s+is|\s+was|\s+will)\s+(?:that|it|this)(?:\s+be)?(?:\s+(?:due|again|for|set\s+for|going\s+off|planned(?:\s+for)?))*|",
            r"(?:for\s+)?(?:what\s+time|when)\s+(?:is|was|did\s+(?:i|you)\s+set)\s+(?:that|it|this)\s+(?:due|for|at|set\s+(?:for|to)|again)|wann\s+(?:ist|war|kommt|klingelt)\s+(?:das|der|die|er|sie|es)(?:\s+(?:fällig|noch\s?mal|gleich|dran))*)[.?!\s]*$"
        ))
    });
    WHEN.is_match(text.trim())
}

/// What a sentence would change right after an alarm, an appointment or an order put off (the route probe).
#[cfg(test)]
pub(crate) fn claims(text: &str) -> Vec<String> {
    let late = Local::now().date_naive().and_hms_opt(23, 50, 0).expect("a time");
    let all = [Set::Alarm(late, false), Set::Entry("1".into(), "Dentist".into(), String::new()), Set::Order];
    all.iter().filter_map(|set| Some(format!("{} {:?}", format!("{set:?}").split('(').next()?, amended(set, Some(60), text, &[], &[])?))).collect()
}

fn amended(set: &Set, unit: Option<i64>, text: &str, widgets: &[DynamicWidgetSpec], reminders: &[Reminder]) -> Option<Intent> {
    static BEFORE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:(?:and|please|und|bitte)[,\s]+)*(?P<remind>remind\s+me\s+.+?\s+before)(?:\s+(?:it|that))?$"));
    let said = text.trim().trim_end_matches(['.', '!', '?']);
    // ("Never mind" after a question lets go of the question, not of the appointment.)
    static LETS_GO: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:never\s*mind|forget|vergiss)\b"));
    // ("Delete that reminder", "move this alarm to eight": "it", where that is what was set.)
    static NAMED: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:that|this|diese[nrs]?)\s+(?:(reminder|erinnerung)|(alarm|wecker)|(timer)|(appointment|event|meeting|entry|termin))\b"));
    let named = NAMED.captures(said);
    if let Set::Asked(set) = set {
        return if named.is_none() && LETS_GO.is_match(said) { None } else { amended(set, unit, text, widgets, reminders) };
    }
    let kind = match set {
        Set::Reminder(_) => 1,
        Set::Alarm(..) => 2,
        Set::Timer(_) => 3,
        Set::Entry(..) => 4,
        _ => 0,
    };
    let its = named.filter(|c| kind > 0 && c.get(kind).is_some()).map(|c| said.replacen(&c[0], "it", 1));
    let said = its.as_deref().unwrap_or(said);
    if let (Set::Entry(_, title, _), Some(c)) = (set, BEFORE.captures(said)) {
        return crate::intents::parse(&format!("{} the {title}", &c["remind"]));
    }
    // ("No, every two hours", "make it every half an hour".)
    if let Set::Reminder(id) = set {
        if let Some(every) = crate::reminders::every_said(&righted(said).0).filter(|_| reminders.iter().any(|r| r.id == *id)) {
            return Some(Intent::Tool { name: "reminders", args: json!({ "action": "move", "id": id.to_string(), "repeat": every }) });
        }
    }
    let change = change(said)?;
    let now = Local::now().naive_local();
    let tool = |name: &'static str, args: Value| Some(Intent::Tool { name, args });
    // (When it comes now, if it was to come at `was`; "twenty minutes" counts from now.)
    let to = |was: NaiveDateTime, nights: bool| match &change {
        Change::Off => None,
        Change::By(secs) => Some(was + Span::seconds(*secs)),
        Change::To(words, clock) => span(words, unit).filter(|_| !clock).map(|secs| now + Span::seconds(secs)).or_else(|| crate::pim::moved(was, &moment(words, now)?, now, nights)),
    };
    let off = matches!(change, Change::Off);
    match set {
        Set::Entry(uid, ..) => tool(
            "modify_or_delete_calendar_event",
            match &change {
                Change::Off => json!({ "title_or_uid": uid, "action": "delete" }),
                Change::By(secs) => json!({ "title_or_uid": uid, "action": "move", "shift_minutes": secs / 60 }),
                Change::To(words, _) => json!({ "title_or_uid": uid, "action": "move", "new_time": moment(words, now)? }),
            },
        ),
        Set::Alarm(at, _) if off => tool("set_smart_morning_alarm", json!({ "action": "cancel", "wake_time": at.format("%H:%M").to_string(), "last": true })),
        Set::Alarm(at, again) => {
            let rings = to(*at, true)?;
            let mut args = json!({ "action": "move", "from": at.format("%H:%M").to_string(), "wake_time": rings.format("%H:%M").to_string(), "last": true });
            // (One that repeats is on another day only where he names one.)
            let named = matches!(&change, Change::To(words, _) if moment(words, now).is_some_and(|words| crate::pim::has_date(&words, now.date())));
            if named || !again && rings.date() != at.date() {
                args["to_day"] = json!(rings.date().to_string());
            }
            // (One that rings so long before his first lesson has that span changed by it, and no hour: `smart_alarm_ahead`.)
            match &change {
                Change::By(secs) => args["by_minutes"] = json!(secs / 60),
                Change::To(words, false) => args["span_minutes"] = json!(span(words, unit).map(|secs| secs / 60)),
                _ => {}
            }
            tool("set_smart_morning_alarm", args)
        }
        Set::Reminder(id) if off => tool("reminders", json!({ "action": "cancel", "id": id.to_string() })),
        Set::Reminder(id) => {
            let was = reminders.iter().find(|r| r.id == *id)?.due().naive_local();
            let due = Local.from_local_datetime(&to(was, false)?).earliest()?;
            tool("reminders", json!({ "action": "move", "id": id.to_string(), "due_ms": due.timestamp_millis() }))
        }
        Set::Timer(id) => {
            let runs = || widgets.iter().filter(|w| matches!(w.kind, WidgetKind::CountdownOrStopwatch { mode: TimerMode::Countdown, .. }));
            let named: Vec<_> = runs().filter(|w| w.title.to_lowercase().contains(id.as_str())).collect();
            let here = runs().find(|w| w.id == *id).or(if let [one] = named[..] { Some(one) } else { None }).map(|w| w.id.clone());
            let id = &here.or_else(|| crate::phone_link::timer_on(id.trim_start_matches("timer_")).map(|_| id.clone()))?;
            match &change {
                Change::Off => tool("remove_widget", json!({ "id": id })),
                Change::By(secs) => tool("create_or_update_widget", json!({ "id": id, "add_seconds": secs })),
                Change::To(_, true) => None,
                Change::To(words, _) => tool("create_or_update_widget", json!({ "id": id, "set_seconds": span(words, unit)? })),
            }
        }
        Set::Order if off => tool(crate::later::TOOL, json!({ "action": "cancel", "which": "last" })),
        Set::Order => {
            let (key, order, due) = crate::later::last_set()?;
            let new = to(due.naive_local(), true)?;
            tool(crate::later::TOOL, json!({ "action": "set", "order": order, "at": new.format("%H:%M").to_string(), "day": new.date().to_string(), "instead": key }))
        }
        Set::Asked(_) => None,
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Change {
    /// To another time, in his words, and whether an hour is meant by them ("at five").
    To(String, bool),
    /// Later by so many seconds, below 0 earlier.
    By(i64),
    /// It goes.
    Off,
}

/// His words without what only puts something right ("no, …", "I meant …", "… instead", "not eight,
/// nine"), whether there was any of that, and what he says is wrong.
pub(crate) fn righted(said: &str) -> (String, bool, Option<String>) {
    static LEAD: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:(?:and|und|then|also|please|bitte|ok|okay|well|oh|ach|uh|hm+|jai)\b[\s,.!]*|um,\s*|(?:can|could|would)\s+you\s+|let(?:['’]?s|\s+us)\s+)"));
    // (He puts it right.)
    static RIGHTS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:let(?:['’]?s|\s+us)\s+say|no|nope|actually|sorry|wait|rather|better|i\s+(?:mean|meant|said)|on\s+second\s+thoughts?|nein|doch|eigentlich|warte|besser|lieber|ich\s+(?:meine|meinte|sagte))\b[\s,.!]*"));
    static TAIL: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)[\s,]+(?:(?P<instead>instead|rather|stattdessen|lieber)|please|then|bitte|thanks|thank\s+you|danke|sir|jai)$"));
    static NOT: LazyLock<[Regex; 2]> = LazyLock::new(|| [re(r"(?i)^(?:not|nicht)\s+(?P<wrong>.+?)(?:,\s*(?:but\s+|sondern\s+)?|\s+(?:but|sondern)\s+)(?P<right>.+)$"), re(r"(?i)^(?P<right>.+?),?\s+(?:and\s+|und\s+)?(?:not|nicht)\s+(?P<wrong>.+)$")]);

    let (mut said, mut rights) = (said.trim().to_string(), false);
    while let Some(rest) = RIGHTS.find(&said).inspect(|_| rights = true).or_else(|| LEAD.find(&said)).map(|lead| said[lead.end()..].trim().to_string()) {
        said = rest;
    }
    while let Some((tail, instead)) = TAIL.captures(&said).and_then(|c| Some((c.get(0)?.start(), c.name("instead").is_some()))) {
        said.truncate(tail);
        rights |= instead;
    }
    // ("Open Discord if it's not open", "tell Max I'm not coming": that tells how things are and puts nothing right.)
    static IS: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"(?i)(?:^|\s)(?:\S+['’](?:s|m|re|ve|ll|d)|its|im|youre|theyre|were|is|are|am|was|be|been|do|does|did|has|have|had|can|could|will|would|should|may|might|must|shall|why|if|or|whether|better|",
            r"ist|bin|bist|sind|seid|war|waren|hat|habe|haben|hast|kann|kannst|will|willst|soll|sollte|muss|darf|wird|werde|wenn|falls|ob|oder|warum|es|ich|du|er|sie|wir|",
            // ("Cancel all alarms but not the one at seven", "all of them, not that one": an exception, and no correction.)
            r"but|aber|just|only|nur|no|nein)$|\b(?:all|every|everything|both|any|alle[nrs]?|beiden?|alles)\b"
        ))
    });
    // ("Delete the reminder, not the one about milk": which one goes is not said.)
    static KIND: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:(?:the|that|this)\s+ones?\s+(?:about|with|for|at|on|in|from|of|to|named|called)|(?:den|die|das)\s+(?:einen?|mit|vom|von|über|um|für))\b"));
    let not = NOT.iter().find_map(|not| not.captures(&said)).map(|c| (c["right"].trim().to_string(), c["wrong"].trim().to_string()));
    match not {
        Some((right, wrong)) if IS.is_match(&right) || KIND.is_match(&wrong) && crate::typos::begins_an_order(&right) => (said, false, None),
        Some((right, wrong)) => (right, true, Some(wrong)),
        None => (said, rights, None),
    }
}

/// "Make it eight", "no, at ten", "nine instead", "not eight, nine", "push it back by an hour", "ten
/// minutes earlier", "cancel it". The time is read by what is changed: eight o'clock, or eight minutes.
fn change(said: &str) -> Option<Change> {
    const IT: &str = r"(?:it|that|this|es|ihn|das|sie)";
    const VERB: &str = r"(?:make|set|change|move|push|put|bring|shift|pull|reschedule|mach|stelle?|ändere?|verschiebe?|verlege?)";
    static OFF: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"(?i)^(?:(?:cancel|delete|remove|drop|scrap|forget(?:\s+about)?|erase|scratch|lösche?|streiche?|vergiss)\s+{IT}(?:\s+again|\s+wieder)?|call\s+{IT}\s+off|never\s*mind(?:\s+{IT})?)$")));
    static MORE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:more|mehr)\s+(seconds?|minutes?|mins?|hours?|sekunden?|minuten?|stunden?)$"));
    static BY: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(concat!(
            r"(?i)^(?:(?:(?P<sure>delay|postpone|extend|lengthen|shorten|verlängere?|verkürze?)|{verb})\s+{it}\s+)?(?:(?P<way>back|forward|up|nach\s+hinten|nach\s+vorne?)\s+)?(?P<by>by\s+|um\s+)?(?P<another>another\s+|noch\s+)?",
            r"(?P<span>.+?)(?:\s+(?P<how>later|earlier|sooner|longer|shorter|more|less|später|früher|länger|kürzer|mehr|weniger))?(?:\s+(?P<way2>back|forward|up|nach\s+hinten|nach\s+vorne?))?$"
        ), verb = VERB, it = IT))
    });
    static TO: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"(?i)^{VERB}\s+{IT}(?:\s+(?:back|forward|up))?\s+(?:(?:to|at|for|on|until|till|auf|um|zu|am|in)\s+)?(.+)$")));
    static AT: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:at|um|on|am|for|für|to|auf|in)\s+(.+)$"));

    let (said, rights, _) = righted(said);
    if OFF.is_match(&said) {
        return Some(Change::Off);
    }
    let more = MORE.replace(&said, "$1 more").into_owned();
    if let Some(c) = BY.captures(&more) {
        let has = |name: &str| c.name(name).map(|m| m.as_str().to_lowercase());
        let way = has("way").or(has("way2"));
        let verb = more.split_whitespace().nth(1).is_some_and(|it| re(&format!("(?i)^{IT}$")).is_match(it));
        if way.is_some() || has("how").is_some() || has("another").is_some() || has("sure").is_some() || verb && has("by").is_some() {
            if let Some(secs) = lasts(&c["span"]) {
                let earlier = way.is_some_and(|way| matches!(way.as_str(), "forward" | "up") || way.contains("vorn")) || has("how").is_some_and(|how| matches!(how.as_str(), "earlier" | "sooner" | "shorter" | "less" | "früher" | "kürzer" | "weniger")) || has("sure").is_some_and(|verb| verb == "shorten" || verb.starts_with("verkürz"));
                return Some(Change::By(if earlier { -secs } else { secs }));
            }
        }
    }
    // ("Sorry, one second": he is to wait.)
    static WAIT: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:just\s+)?(?:a|one|einen?|eine)\s+(?:sec|second|moment|min|minute|sekunde|augenblick)$"));
    static FROM: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:from|von)\s+.+?\s+(?:to|auf)\s+(.+)$"));
    let to = TO.captures(&said).map(|c| c[1].to_string()).or_else(|| AT.captures(&said).map(|c| c[1].to_string())).or((rights && !WAIT.is_match(&said)).then(|| said.clone())).filter(|to| !to.is_empty())?;
    let to = [&*FROM, &*AT].iter().fold(to, |to, lead| lead.captures(&to).map_or(to.clone(), |c| c[1].to_string()));
    let clock = said[..said.len() - to.len()].split_whitespace().next_back().is_some_and(|before| ["at", "um"].contains(&before.to_lowercase().as_str()));
    Some(Change::To(to, clock))
}

/// "Fifteen", "20". (Not "max", which is a hundred to a volume and somebody's name here.)
pub(crate) fn number(word: &str) -> Option<i64> {
    let level = || crate::intents::spoken_level(word).filter(|_| !["max", "maximum", "full", "half", "halb"].contains(&word)).map(|n| n as i64);
    word.parse().ok().or_else(level)
}

/// How many seconds a span lasts: "half an hour", "a day", "two weeks".
fn lasts(words: &str) -> Option<i64> {
    let words = words.trim().to_lowercase();
    crate::later::span_secs(&words).or_else(|| {
        let (many, unit) = words.rsplit_once(' ')?;
        let days = match unit {
            "day" | "days" | "tag" | "tage" => 1,
            "week" | "weeks" | "woche" | "wochen" => 7,
            _ => return None,
        };
        Some(days * 86_400 * if ["a", "an", "einen", "eine"].contains(&many) { 1 } else { number(many)? })
    })
}

/// How many seconds "fifteen minutes" are, or "fifteen" alone in the unit he used before.
fn span(words: &str, unit: Option<i64>) -> Option<i64> {
    let words = words.trim().to_lowercase();
    crate::later::span_secs(&words).or_else(|| Some(number(&words)? * unit?).filter(|secs| *secs > 0))
}

/// A day, an hour or both, and nothing else, as the calendar reads it: "at 8:00", "friday at 9:00".
fn moment(words: &str, now: NaiveDateTime) -> Option<String> {
    if crate::later::span_secs(words).is_some() {
        return None;
    }
    let at = crate::listening_lock::hours_in_figures(&format!("at {words}"));
    let said = if at.get(3..).is_some_and(|hour| hour.starts_with(|c: char| c.is_ascii_digit())) { at } else { crate::listening_lock::hours_in_figures(words) };
    (said.split_whitespace().all(crate::integration_router::when_word) && crate::pim::parse_datetime(&said, now).is_some()).then_some(said)
}

/// "Move my reminder to call Max to five", "push the dentist reminder back by an hour": what names it
/// ("next" where nothing does), and the change as the reminders' tool takes it.
pub fn reminder_moved(text: &str) -> Option<Value> {
    static MOVE: LazyLock<Regex> = LazyLock::new(|| {
        re(r"(?i)^(?:jai[,\s]+)?(?:(?:please|bitte|can\s+you|could\s+you|kannst\s+du)\s+)*(?:move|change|shift|push|bring|reschedule|postpone|delay|(?P<set>set)|verschiebe?|verlege?|ändere?)\s+(?:my|the|that|this|meine|die|diese)\s+(?:(?P<named>.+?)\s+)?(?:reminder|erinnerung)\s+(?P<rest>.+)$")
    });
    // ("Make the hourly reminder every two hours", "change my water reminder to daily".)
    static OFTEN: LazyLock<Regex> = LazyLock::new(|| {
        re(r"(?i)^(?:jai[,\s]+)?(?:(?:please|bitte|can\s+you|could\s+you|kannst\s+du)\s+)*(?:make|change|set|turn|switch|mache?|ändere?|stelle?)\s+(?:my|the|that|this|meine|die|diese)\s+(?:(?P<named>.+?)\s+)?(?:reminder|erinnerung)\s+(?:(?:to|into|auf|zu)\s+)?(?:(?:be|come|repeat|ring|go\s+off)\s+)?(?P<often>(?:every|each|alle|jede[nrs]?)\s+.+|hourly|stündlich)$")
    });
    if let Some(c) = OFTEN.captures(text.trim().trim_end_matches(['.', '!', '?'])) {
        let repeat = crate::reminders::every_said(&c["often"])?;
        return Some(json!({ "action": "move", "id": c.name("named").map_or("next", |named| named.as_str()), "repeat": repeat }));
    }
    static ABOUT: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:about|for|to|of|that|an|für|zu)\s+(?:(?:the|my|den|die|das|meinen?)\s+)?"));
    let c = MOVE.captures(text.trim().trim_end_matches(['.', '!', '?']))?;
    let (now, rest) = (Local::now().naive_local(), c["rest"].split_whitespace().collect::<Vec<_>>());
    // (The time is what stands last, and the first words that can be one begin it: "to ten to eight".)
    let (from, args) = (0..rest.len()).find_map(|from| {
        let args = match change(&format!("move it {}", rest[from..].join(" ")))? {
            Change::Off => return None,
            Change::By(secs) => json!({ "action": "move", "by_minutes": secs / 60 }),
            Change::To(words, _) => json!({ "action": "move", "at": moment(&words, now)? }),
        };
        Some((from, args))
    })?;
    let about = rest[..from].join(" ");
    let named = c.name("named").map(|named| named.as_str().to_string()).filter(|named| !named.is_empty());
    let what = named.unwrap_or_else(|| ABOUT.replace(&about, "").trim().to_string());
    // ("Set the reminder to call Max at five" makes one.)
    if c.name("set").is_some() && !what.is_empty() {
        return None;
    }
    let mut args = args;
    args["id"] = json!(if what.is_empty() { "next" } else { &what });
    Some(args)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(set: &Set, unit: Option<i64>, said: &str, widgets: &[DynamicWidgetSpec], reminders: &[Reminder]) -> Option<(&'static str, Value)> {
        amended(set, unit, said, widgets, reminders).map(|order| match order {
            Intent::Tool { name, args } => (name, args),
            other => panic!("{said}: {other:?}"),
        })
    }

    #[test]
    fn how_often_a_reminder_comes_is_changed_by_its_name() {
        for (said, id, repeat) in [
            ("Make the hourly reminder every two hours", "hourly", "every 2 hours"),
            ("Change my water reminder to every 30 minutes.", "water", "every 30 minutes"),
            ("Can you set the reminder to every three hours?", "next", "every 3 hours"),
        ] {
            assert_eq!(reminder_moved(said), Some(json!({"action": "move", "id": id, "repeat": repeat})), "{said}");
        }
    }

    /// Said right after any of these, they are about something else.
    const ELSE: &[&str] = &[
        "What time is it in Tokyo?", "make it louder", "make it ten percent", "turn it up", "take it off", "is it far", "close it", "change it to blue", "make that a widget", "put it on my list", "eight", "no", "yes",
        "at the station", "move it to the left monitor", "set it to twenty degrees", "at ten I have to leave", "actually, play some music", "no, that's wrong", "wait", "for Max", "on YouTube", "what about nine?", "not now", "make it stop",
    ];

    #[test]
    fn right_after_an_alarm_it_is_that_alarm() {
        let day = Local::now().date_naive() + Span::days(3);
        let at = |h, m| Set::Alarm(day.and_hms_opt(h, m, 0).unwrap(), false);
        let (seven, evening) = (at(7, 30), at(19, 0));
        for (set, said, wake) in [
            (&seven, "Actually make it eight", "08:00"), (&seven, "Make it eight.", "08:00"), (&seven, "No, eight", "08:00"), (&seven, "no, at quarter to eight", "07:45"), (&seven, "Eight instead", "08:00"), (&seven, "Wait, make it nine", "09:00"), (&seven, "At ten", "10:00"),
            (&seven, "Um, at ten", "10:00"), (&seven, "um zehn", "10:00"), (&seven, "I meant six thirty", "06:30"), (&seven, "not half past seven, seven", "07:00"), (&seven, "eight, not half past seven", "08:00"), (&seven, "Let's say nine", "09:00"), (&seven, "could you make it 8:15 please", "08:15"),
            (&seven, "an hour later", "08:30"), (&seven, "ten minutes earlier please", "07:20"), (&seven, "push it back by half an hour", "08:00"), (&seven, "push it back half an hour", "08:00"), (&seven, "make it an hour earlier", "06:30"),
            (&seven, "make it seven in the evening", "19:00"), (&seven, "mach acht draus", ""), (&seven, "Nein, um acht", "08:00"), (&seven, "mach es um acht", "08:00"), (&seven, "eine Stunde später", "08:30"), (&seven, "stell ihn auf viertel vor acht", "07:45"),
            (&evening, "make it eight", "20:00"), (&evening, "make it 21:15", "21:15"),
        ] {
            let got = of(set, None, said, &[], &[]);
            if wake.is_empty() {
                assert_eq!(got, None, "{said}");
                continue;
            }
            let (name, args) = got.unwrap_or_else(|| panic!("{said}"));
            assert_eq!((name, &args["action"], &args["wake_time"], args.get("to_day")), ("set_smart_morning_alarm", &json!("move"), &json!(wake), None), "{said}");
        }
        // (Of one that rings so long before his first lesson that is how long: the alarm itself knows.)
        let long = |said: &str| of(&seven, None, said, &[], &[]).map(|(_, args)| (args["by_minutes"].clone(), args["span_minutes"].clone()));
        assert_eq!([long("ten minutes earlier"), long("make it 90 minutes"), long("make it eight")], [Some((json!(-10), Value::Null)), Some((Value::Null, json!(90))), Some((Value::Null, Value::Null))]);
        let (_, args) = of(&seven, None, "make it Friday", &[], &[]).unwrap();
        let friday = crate::pim::parse_day("friday", Local::now().date_naive()).unwrap();
        // (On a Friday whose half past seven is over, the next one.)
        let friday = if friday.and_hms_opt(7, 30, 0).unwrap() > Local::now().naive_local() { friday } else { friday + Span::days(7) };
        assert_eq!((&args["wake_time"], &args["to_day"]), (&json!("07:30"), &json!(friday.to_string())));
        // Over midnight it is another day's, and one of every day stays that.
        for (set, said, wake, to_day) in [
            (at(0, 30), "an hour earlier", "23:30", Some(-1)), (at(23, 30), "an hour later", "00:30", Some(1)), (at(7, 30), "a day later", "07:30", Some(1)), (at(7, 30), "make it two days earlier", "07:30", Some(-2)),
            (Set::Alarm(day.and_hms_opt(23, 30, 0).unwrap(), true), "an hour later", "00:30", None),
        ] {
            let (_, args) = of(&set, None, said, &[], &[]).unwrap_or_else(|| panic!("{said}"));
            assert_eq!((&args["wake_time"], args.get("to_day").cloned()), (&json!(wake), to_day.map(|days| json!((day + Span::days(days)).to_string()))), "{said}");
        }
        for off in ["Actually, cancel it", "Never mind.", "No, never mind", "scratch that", "vergiss es"] {
            assert_eq!(of(&seven, None, off, &[], &[]), Some(("set_smart_morning_alarm", json!({ "action": "cancel", "wake_time": "07:30", "last": true }))), "{off}");
        }
        for said in ELSE {
            assert_eq!(of(&seven, None, said, &[], &[]), None, "{said}");
        }
    }

    #[test]
    fn right_after_a_reminder_it_is_that_reminder() {
        assert!(asks_when("When's that due?") && !asks_when("What time is it?"));
        let nine = (Local::now().date_naive() + Span::days(1)).and_hms_opt(9, 0, 0).unwrap();
        let reminders = [Reminder { id: 7, text: "water the plants".into(), due_ms: Local.from_local_datetime(&nine).earliest().unwrap().timestamp_millis(), repeat: 0 }];
        for (said, hour, days) in [("At ten", 10, 0), ("make it noon", 12, 0), ("No, at five", 17, 0), ("make it eight in the evening", 20, 0), ("a day later", 9, 1), ("two hours later", 11, 0), ("um zehn", 10, 0)] {
            let (name, args) = of(&Set::Reminder(7), None, said, &[], &reminders).unwrap_or_else(|| panic!("{said}"));
            let due = Local.from_local_datetime(&(nine.date() + Span::days(days)).and_hms_opt(hour, 0, 0).unwrap()).earliest().unwrap().timestamp_millis();
            assert_eq!((name, args), ("reminders", json!({ "action": "move", "id": "7", "due_ms": due })), "{said}");
        }
        // (Set for "in ten minutes": twenty are minutes from now.)
        let (_, args) = of(&Set::Reminder(7), Some(60), "make it twenty", &[], &reminders).unwrap();
        assert!((args["due_ms"].as_i64().unwrap() - (Local::now() + Span::minutes(20)).timestamp_millis()).abs() < 5_000);
        // ("Not now, in two hours", and when it comes.)
        for said in ["Not now, in two hours", "no, in two hours", "In two hours", "Nicht jetzt, in zwei Stunden"] {
            let (name, args) = of(&Set::Reminder(7), None, said, &[], &reminders).unwrap_or_else(|| panic!("{said}"));
            assert!(name == "reminders" && (args["due_ms"].as_i64().unwrap() - (Local::now() + Span::hours(2)).timestamp_millis()).abs() < 5_000, "{said}: {args}");
        }
        let when = crate::pim::capitalise(&crate::reminders::spoken_when(Local.from_local_datetime(&nine).earliest().unwrap(), Local::now()));
        for said in ["When's that due?", "When is that?", "and when was that again", "What time is that for?", "Wann war das nochmal?", "Wann ist das?"] {
            let told = when_of(&Set::Asked(Box::new(Set::Reminder(7))), said, &reminders);
            assert!(matches!(&told, Some(Intent::Answer(line)) if line.starts_with(&format!("{when}, Sir"))), "{said}: {told:?}");
        }
        for said in ["What time is it?", "When is it going to rain?", "When is that film on?", "Wann ist das Spiel?", "When is it dark?"] {
            assert_eq!(when_of(&Set::Reminder(7), said, &reminders), None, "{said}");
        }
        let (_, args) = of(&Set::Reminder(7), Some(60), "No, at five", &[], &reminders).unwrap();
        assert_eq!(args["due_ms"], json!(Local.from_local_datetime(&nine.date().and_hms_opt(17, 0, 0).unwrap()).earliest().unwrap().timestamp_millis()), "five o'clock");
        assert_eq!(of(&Set::Reminder(7), Some(60), "Sorry, one second", &[], &reminders), None);
        assert_eq!(of(&Set::Reminder(7), None, "forget it", &[], &reminders), Some(("reminders", json!({ "action": "cancel", "id": "7" }))));
        for said in ["Delete that reminder.", "cancel this reminder", "forget that reminder", "Lösche diese Erinnerung"] {
            assert_eq!(of(&Set::Reminder(7), None, said, &[], &reminders), Some(("reminders", json!({ "action": "cancel", "id": "7" }))), "{said}");
        }
        for (said, every) in [("No, every two hours.", "every 2 hours"), ("Make it every half an hour", "every 30 minutes"), ("every 45 minutes instead", "every 45 minutes"), ("Nein, lieber jede Stunde", "every hour")] {
            assert_eq!(of(&Set::Reminder(7), None, said, &[], &reminders), Some(("reminders", json!({ "action": "move", "id": "7", "repeat": every }))), "{said}");
        }
        assert_eq!(of(&Set::Reminder(7), None, "delete that alarm", &[], &reminders), None, "it set a reminder, no alarm");
        assert_eq!(of(&Set::Reminder(8), None, "at ten", &[], &reminders), None, "gone already");
        for said in ELSE {
            assert_eq!(of(&Set::Reminder(7), None, said, &[], &reminders), None, "{said}");
        }
    }

    #[test]
    fn right_after_a_timer_it_is_that_timer() {
        let engine = crate::widgets::WidgetEngine::in_memory();
        engine.create_or_update(&json!({ "id": "timer_600", "type": "CountdownOrStopwatch", "title": "10 minute timer", "mode": "countdown", "duration_secs": 600.0, "running": true })).unwrap();
        let widgets = engine.widgets();
        let timer = Set::Timer("timer_600".into());
        for (said, unit, key, secs) in [
            ("make it fifteen", 60, "set_seconds", 900), ("Actually, fifteen minutes", 60, "set_seconds", 900), ("no, half an hour", 60, "set_seconds", 1800), ("make it an hour", 60, "set_seconds", 3600), ("make it two", 3600, "set_seconds", 7200),
            ("five more minutes", 60, "add_seconds", 300), ("another five minutes", 60, "add_seconds", 300), ("two minutes longer", 60, "add_seconds", 120), ("make it a minute shorter", 60, "add_seconds", -60), ("make it twenty, thank you", 60, "set_seconds", 1200), ("nein, zwanzig Minuten", 60, "set_seconds", 1200),
        ] {
            assert_eq!(of(&timer, Some(unit), said, &widgets, &[]), Some(("create_or_update_widget", json!({ "id": "timer_600", key: secs }))), "{said}");
        }
        assert_eq!(of(&timer, Some(60), "cancel that", &widgets, &[]), Some(("remove_widget", json!({ "id": "timer_600" }))));
        assert_eq!(of(&timer, Some(60), "make it fifteen", &[], &[]), None, "it is gone");
        // ("How long is left?", "How long is left on the pizza timer?")
        let asked = |name: &str| Set::Asked(Box::new(Set::Timer(name.into())));
        let six = |id: &str| Some(("create_or_update_widget", json!({ "id": id, "set_seconds": 360 })));
        assert_eq!((of(&asked(""), Some(60), "make it six", &widgets, &[]), of(&asked(""), Some(60), "never mind", &widgets, &[])), (six("timer_600"), None));
        engine.create_or_update(&json!({ "id": "timer_pizza", "type": "CountdownOrStopwatch", "title": "Pizza timer", "mode": "countdown", "duration_secs": 300.0, "running": true })).unwrap();
        let two = engine.widgets();
        assert_eq!((of(&asked(""), Some(60), "make it six", &two, &[]), of(&asked("pizza"), Some(60), "make it six", &two, &[])), (None, six("timer_pizza")));
        assert_eq!(of(&timer, Some(60), "at ten", &widgets, &[]), None, "an hour is no timer's");
        for said in ELSE {
            assert_eq!(of(&timer, Some(60), said, &widgets, &[]), None, "{said}");
        }
    }

    #[test]
    fn right_after_an_appointment_it_is_that_one() {
        let dentist = Set::Entry("uid-1".into(), "Dentist appointment".into(), "on Friday at 17:00".into());
        let asked = Set::Asked(Box::new(dentist.clone()));
        assert_eq!((of(&asked, None, "Never mind", &[], &[]), of(&asked, None, "cancel it", &[], &[]).is_some()), (None, true));
        for (said, key, want) in [
            ("Push it back to four", "new_time", json!("at 4:00")),
            ("Make it five.", "new_time", json!("at 5:00")),
            ("Actually, make it half past five", "new_time", json!("at 5:30")),
            ("move it to Friday", "new_time", json!("Friday")),
            ("move it to Friday at nine", "new_time", json!("Friday at 9:00")),
            ("Push it back by an hour", "shift_minutes", json!(60)),
            ("Can you bring that forward by half an hour?", "shift_minutes", json!(-30)),
            ("No, cancel it", "action", json!("delete")),
            ("call it off", "action", json!("delete")),
            ("verschieb ihn auf Freitag", "new_time", json!("Freitag")),
        ] {
            let (name, args) = of(&dentist, None, said, &[], &[]).unwrap_or_else(|| panic!("{said}"));
            assert_eq!((name, &args["title_or_uid"], &args[key]), ("modify_or_delete_calendar_event", &json!("uid-1"), &want), "{said}: {args}");
        }
        for said in ["Remind me an hour before", "and remind me an hour before it"] {
            let (name, args) = of(&dentist, None, said, &[], &[]).unwrap_or_else(|| panic!("{said}"));
            assert!(name == "reminders" && args["about"].as_str().is_some_and(|about| about.to_lowercase().contains("dentist")), "{said}: {args}");
        }
        for said in ELSE.iter().chain(&["make it two hours"]) {
            assert_eq!(of(&dentist, None, said, &[], &[]), None, "{said}");
        }
    }

    #[test]
    fn right_after_an_order_put_off_it_is_that_order() {
        let _kit = crate::kit::test_lock();
        crate::later::forget_all();
        let tomorrow = Local::now().date_naive() + Span::days(1);
        crate::later::run(&json!({ "action": "set", "order": "play music", "at": "20:00", "day": tomorrow.to_string() })).unwrap();
        let (name, args) = of(&Set::Order, None, "Actually, make it nine", &[], &[]).unwrap();
        assert_eq!((name, &args["order"], &args["at"], &args["day"]), (crate::later::TOOL, &json!("play music"), &json!("21:00"), &json!(tomorrow.to_string())));
        crate::later::run(&args).unwrap();
        // (One order, not two.)
        assert_eq!(crate::later::last_set().map(|(_, order, due)| (order, due.naive_local())), Some(("play music".to_string(), tomorrow.and_hms_opt(21, 0, 0).unwrap())));
        assert_eq!(crate::later::run(&json!({ "action": "cancel", "which": "all" })).map(|told| told.contains("Cancelled, Sir")), Ok(true));
        assert_eq!(of(&Set::Order, None, "make it ten", &[], &[]), None, "it waits no longer");
        crate::later::forget_all();
    }

    #[test]
    fn what_an_order_set_is_kept_until_he_says_something_else() {
        // (When that is: of the very one, not of the next.)
        keep(Set::Entry("1".into(), "Meeting".into(), "on Friday at 17:00".into()), None);
        assert_eq!(goes_on("When is that?", &[], &[]), Some(Intent::Answer("Meeting, on Friday at 17:00, Sir.".into())));
        let later = (Local::now() + Span::days(3)).naive_local();
        keep(Set::Alarm(later, false), None);
        let Some(Intent::Answer(told)) = goes_on("When is that?", &[], &[]) else { panic!("no answer") };
        assert!(told.contains(&later.format("%H:%M").to_string()) && !told.contains(", in "), "{told}");
        assert!(matches!(goes_on("When is that?", &[], &[]), Some(Intent::Answer(_))), "it stays what he talks about");
        assert_eq!(goes_on("What time is it?", &[], &[]), None);
        let set = |tool: &str, args: Value, output: &str, said: &str| {
            *LAST.lock().unwrap() = None;
            note(tool, &args, output, said);
            LAST.lock().unwrap().clone().map(|(set, unit, _)| (set, unit))
        };
        // (The 26th of December, this year's or the next.)
        let today = Local::now().date_naive();
        let day = [today.year(), today.year() + 1].into_iter().filter_map(|year| NaiveDate::from_ymd_opt(year, 12, 26)).find(|day| *day >= today).unwrap();
        let at = |h, m| day.and_hms_opt(h, m, 0).unwrap();
        assert_eq!(set("set_smart_morning_alarm", json!({ "action": "set", "wake_time": "07:30" }), "Alarm: tomorrow (26.12.) at 07:30", "wake me up at half past seven"), Some((Set::Alarm(at(7, 30), false), None)));
        assert_eq!(set("set_smart_morning_alarm", json!({ "action": "set", "wake_time": "07:30", "repeat": "daily" }), "Alarm: tomorrow (26.12.) at 07:30, daily", "wake me every day at half past seven"), Some((Set::Alarm(at(7, 30), true), None)));
        assert_eq!(set("set_smart_morning_alarm", json!({ "action": "move", "wake_time": "08:00" }), "Alarm moved from 07:30 to 08:00 (26.12.).", "make it eight"), Some((Set::Alarm(at(8, 0), false), None)));
        assert_eq!(set("school_day", json!({ "action": "wake", "always": true, "before": 60 }), "Alarm: tomorrow (26.12.) at 07:30, every weekday, 1 hour before your first lesson (Maths at 08:30)", "always wake me an hour before my first lesson"), Some((Set::Alarm(at(7, 30), true), None)));
        let asked = |set: Set| Set::Asked(Box::new(set));
        assert_eq!(set("set_smart_morning_alarm", json!({ "action": "list" }), "Sat 26.12. 07:30 (once)\nSun 27.12. 09:00 (daily)\nSpoken: Your next alarm is Saturday at 07:30, Sir.", "when is my alarm"), Some((asked(Set::Alarm(at(7, 30), false)), None)));
        assert_eq!(set("set_smart_morning_alarm", json!({ "action": "list" }), "Sat 26.12. 07:30 \"call Max\" (daily)", "when is my alarm"), Some((asked(Set::Alarm(at(7, 30), true)), None)));
        assert_eq!(set("set_smart_morning_alarm", json!({ "action": "list" }), "No alarms are set.", "when is my alarm"), None);
        assert_eq!(set("reminders", json!({ "action": "list" }), "#12 today at 17:00 (in 3 hours): call Max", "what reminders do I have"), Some((asked(Set::Reminder(12)), None)));
        assert_eq!(set("reminders", json!({ "action": "list" }), "#12 today at 17:00 (in 3 hours): call Max\n#13 today at 18:00 (in 4 hours): eat", "what reminders do I have"), None, "which one?");
        // "Set a timer for ten minutes", "how long is left?", "make it six".
        note("create_or_update_widget", &json!({ "mode": "countdown" }), "Created widget 'timer_600' (…)", "set a timer for ten minutes");
        assert!(goes_on("How long is left?", &[], &[]).is_none());
        note("timer_left", &json!({}), "ten minutes left on the timer, Sir.", "How long is left?");
        assert_eq!(LAST.lock().unwrap().clone().map(|(set, unit, _)| (set, unit)), Some((asked(Set::Timer("timer_600".into())), Some(60))));
        assert_eq!(set("reminders", json!({ "action": "set" }), "Reminder #12 set at 14:20 (in 10 minutes): call Max", "remind me in ten minutes to call Max"), Some((Set::Reminder(12), Some(60))));
        assert_eq!(set("reminders", json!({ "action": "cancel" }), "Cancelled 1 reminder(s): call Max", "cancel it"), None);
        assert_eq!(set("create_or_update_widget", json!({ "mode": "countdown" }), "Created widget 'timer_600' (…)", "set a timer for ten minutes"), Some((Set::Timer("timer_600".into()), Some(60))));
        assert_eq!(set("create_or_update_widget", json!({ "mode": "countdown" }), "Created widget 'timer_7200' (…)", "Set a timer for two hours"), Some((Set::Timer("timer_7200".into()), Some(3600))));
        assert_eq!(set("create_or_update_widget", json!({ "mode": "countdown" }), "Created widget 'timer_150' (…)", "Set a timer for two minutes and 30 seconds"), Some((Set::Timer("timer_150".into()), Some(60))));
        assert_eq!(set("control_music", json!({ "action": "pause" }), "Paused.", "pause"), None);
        keep(Set::Alarm(at(7, 30), false), None);
        assert!(goes_on("What's the weather?", &[], &[]).is_none() && goes_on("make it eight", &[], &[]).is_none());
        // "Set an alarm", "make it eight", "undo that": it is the first one again; then "volume up" ends it.
        let last = || LAST.lock().unwrap().clone().map(|(set, ..)| set);
        let moved = json!({ "action": "move", "wake_time": "08:00" });
        note("set_smart_morning_alarm", &json!({ "action": "set", "wake_time": "07:30" }), "Alarm: tomorrow (26.12.) at 07:30", "");
        assert!(goes_on("make it eight", &[], &[]).is_some());
        note("set_smart_morning_alarm", &moved, "Alarm moved from 07:30 to 08:00 (26.12.).", "make it eight");
        assert_eq!(last(), Some(Set::Alarm(at(8, 0), false)));
        assert!(goes_on("Undo that", &[], &[]).is_none());
        note("undo_last_action", &json!({}), "The alarms are as they were.", "Undo that");
        assert_eq!(last(), Some(Set::Alarm(at(7, 30), false)));
        assert!(goes_on("turn it up", &[], &[]).is_none());
        note("media_and_volume_control", &json!({ "action": "volume_up" }), "", "turn it up");
        assert_eq!(last(), None);
        for thanks in ["Thanks.", "Okay, thank you", "Perfect, thanks Jai!", "danke"] {
            assert!(only_thanks(thanks), "{thanks}");
        }
        for other in ["Okay, make it eight", "thanks, and cancel it", "good night", "fine, at ten"] {
            assert!(!only_thanks(other), "{other}");
        }
    }

    #[test]
    fn a_reminder_is_moved_by_its_name() {
        for (said, id, key, want) in [
            ("move my reminder to ten", "next", "at", json!("at 10:00")),
            ("Move the reminder to call Max to five", "call Max", "at", json!("at 5:00")),
            ("move my reminder to call Max to tomorrow", "call Max", "at", json!("tomorrow")),
            ("push my reminder back by an hour", "next", "by_minutes", json!(60)),
            ("change my dentist reminder to nine", "dentist", "at", json!("at 9:00")),
            ("move the reminder about the plants to Friday at ten to eight", "plants", "at", json!("Friday at 7:50")),
            ("delay my reminder by ten minutes", "next", "by_minutes", json!(10)),
            ("move my reminder from nine to ten", "next", "at", json!("at 10:00")),
            ("verschieb meine Erinnerung auf zehn Uhr", "next", "at", json!("at 10:00")),
        ] {
            let args = reminder_moved(said).unwrap_or_else(|| panic!("{said}"));
            assert_eq!((&args["id"], &args[key]), (&json!(id), &want), "{said}: {args}");
        }
        for said in ["set a reminder for ten", "set the reminder to call Max at five", "change my reminder", "set the reminder sound to loud", "move my appointment to ten", "remind me at ten"] {
            assert_eq!(reminder_moved(said), None, "{said}");
        }
    }
}
