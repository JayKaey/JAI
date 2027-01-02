//! The same for English (`german`): an everyday question or order said in more words than his rules have for it, or in
//! others, in the wording they read ("could you let me know if there's anything on my schedule for Friday" is "what's
//! on my calendar friday"). Every word of it must be understood here too. It counts only where nothing else has read
//! the sentence.

use crate::german::Said;
use crate::listening_lock::number_word;
use crate::pattern::{re, Regex};
use std::collections::HashSet;
use std::sync::{LazyLock, OnceLock};

/// Words that may stand anywhere and say nothing. (No "not", "if", "until", "every", "last": they say much.)
const IDLE: &str = "a|an|the|my|our|your|me|us|i|we|you|it|its|is|are|am|be|do|does|to|of|for|on|in|at|that|this|thats|there|theres|so|just|right|now|currently|please|kindly|can|could|would|will|want|need|wanna|gonna|got|have|has|ive|im|id|ill|youre|here|really|actually|maybe|perhaps|sir|jai|jay|hey|ok|okay|hi|hello|well|moment|quickly|quick|some|with|let|lets|thanks|thank|as|and|then|also|go|ahead|hows|whats|should|shall|must|may|might|were";
/// Words no name has in it: with them it is a sentence of its own.
const NO_NAME: &str = "if|when|because|until|before|after|not|dont|no|i|me|you|it|he|she|they|them|him|her|what|which|who|how|why|where|that|this|these|those|all|every|everything|any|anything|something|then|so|will|would|should|can|could|please|time|again|last|next|first|other|same|is|are|was|were|be|have|has|had|do|does|did|want|need|like|about|between|per|too|also|only|except|instead|than|or|but|while|since|percent|minutes|hours|item|items|one|ones|things|thing|stuff|everyone|someone|us|we|second|third|fourth|fifth|sixth|seventh|eighth|ninth|tenth|eleventh|twelfth|thirteenth|fourteenth|fifteenth|sixteenth|seventeenth|eighteenth|nineteenth|twentieth|thirtieth";
const ARTICLES: &str = "the|my|a|an|our|some";
const ASKS: &str = "what|whats|which|when|how|hows|any|anything|something|do i have|do we have|have i|have we|are there|is there|there any|show*|tell|list|check|read|see|look at|look up|know|give|view|display|find|say|pull up|bring up|remind|let me know|whether|open|name|names|get|announce";
const TAKES_OUT: &str = "delete*|remove*|removing|cancel*|erase|clear|clean|wipe|drop|dismiss|scrap|scratch|strike|take|rid|get rid|call off|empty|disregard|eliminate|cross|cut";
const MAKES: &str = "add|create|make|set|set up|put|book|arrange|plan|mark|block out|block|enter|insert|save|schedule|write|note|include|pencil|new|start|generate|begin|place|throw|stick|append|build";
const DAYS: &str = "today|todays|tonight|tonights|tomorrow morning|tomorrow afternoon|tomorrow evening|tomorrow night|tomorrow|tomorrows|the day after tomorrow|day after tomorrow|this morning|this afternoon|this evening|this week|this weeks|this weekend|this month|this year|next week|next weeks|next weekend|next month|the weekend|weekend|the week|the month|the rest of the week|rest of the week|the rest of the day|rest of the day|the rest of the month|rest of the month";
const WEEK: &str = "monday|tuesday|wednesday|thursday|friday|saturday|sunday|mondays|tuesdays|wednesdays|thursdays|fridays|saturdays|sundays";
const MONTHS: &str = "january|february|march|april|may|june|july|august|september|october|november|december";
const COLOURS: &str = "red|blue|green|yellow|orange|purple|pink|white|warm white|turquoise|gold|violet";
const ROOMS: &str = "living room|bedroom|bed room|kitchen|bathroom|hallway|hall|dining room|office|basement|garage|garden|balcony|porch|attic|den|study";

/// What was said there, as it was said.
fn words(s: &mut Said, any: &str) -> Option<String> {
    let at = s.find(any)?;
    s.used[at.clone()].fill(true);
    Some(s.w[at].join(" "))
}

/// "On Friday evening", "next Monday", "the 24th", "March 3rd": the day as it was said.
fn day(s: &mut Said) -> Option<String> {
    let nth = |word: &str| ["st", "nd", "rd", "th"].iter().find_map(|end| word.strip_suffix(end)).is_some_and(|n| n.parse::<u32>().is_ok_and(|n| (1..32).contains(&n)));
    if let Some(at) = s.find(MONTHS) {
        // ("The 3rd of March", "March 3rd", "March the 3rd"; "may" alone is no month.)
        let i = at.start;
        let is = |k: usize| s.w.get(k).is_some_and(|word| nth(word) || word.parse::<u32>().is_ok_and(|n| (1..32).contains(&n)));
        let from = if i > 1 && s.w[i - 1] == "of" && is(i - 2) { i - 2 } else if i > 0 && is(i - 1) { i - 1 } else { i };
        let to = if from == i && is(i + 1) { i + 2 } else if from == i && s.w.get(i + 1) == Some(&"the") && is(i + 2) { i + 3 } else { i + 1 };
        if from == i && to == i + 1 {
            return None;
        }
        s.used[from..to].fill(true);
        return Some(format!("on {}", s.w[from..to].join(" ")));
    }
    if let Some(at) = s.find(WEEK) {
        let i = at.start;
        let next = i > 0 && matches!(s.w[i - 1], "next" | "this" | "coming");
        let part = s.w.get(i + 1).is_some_and(|word| matches!(*word, "morning" | "afternoon" | "evening" | "night"));
        let to = i + 1 + usize::from(part);
        s.used[i - usize::from(next)..to].fill(true);
        let name = s.w[i].trim_end_matches('s');
        return Some(format!("{} {name}{}", if next && s.w[i - 1] == "next" { "next" } else { "on" }, if part { format!(" {}", s.w[i + 1]) } else { String::new() }));
    }
    if let Some(i) = (0..s.w.len()).find(|i| !s.used[*i] && nth(s.w[*i])) {
        s.used[i] = true;
        return Some(format!("on the {}", s.w[i]));
    }
    let said = words(s, DAYS)?;
    Some(match said.as_str() {
        "todays" => "today".into(),
        "tonights" => "tonight".into(),
        "tomorrows" => "tomorrow".into(),
        "this weeks" | "the week" | "the rest of the week" | "rest of the week" => "this week".into(),
        "the rest of the day" | "rest of the day" => "today".into(),
        "next weeks" => "next week".into(),
        "the weekend" | "weekend" => "this weekend".into(),
        "the month" | "the rest of the month" | "rest of the month" => "this month".into(),
        "day after tomorrow" => "the day after tomorrow".into(),
        _ => said,
    })
}

/// "At 7 pm", "at half past six", "by 10:30": the time as it was said, with the word before it.
fn time(s: &mut Said) -> Option<String> {
    let free = |i: usize| s.w.get(i).filter(|_| !s.used[i]).copied();
    let half = |word: Option<&str>| matches!(word, Some("am" | "pm" | "oclock"));
    let (at, to) = (0..s.w.len()).find_map(|i| {
        let word = free(i)?;
        if matches!(word, "noon" | "midnight") {
            return Some((i, i + 1));
        }
        if matches!(word, "half" | "quarter") && matches!(free(i + 1), Some("past" | "to")) && number_word(free(i + 2)?).is_some() {
            return Some((i, i + 3 + usize::from(half(free(i + 3)))));
        }
        let clock = word.split_once([':', '.']).is_some_and(|(h, m)| m.len() == 2 && h.parse::<u32>().is_ok_and(|h| h < 24) && m.parse::<u32>().is_ok_and(|m| m < 60));
        let hour = clock || number_word(word).is_some_and(|n| n < 25);
        let minutes = !clock && free(i + 1).is_some_and(|m| m.len() == 2 && m.parse::<u32>().is_ok_and(|m| m < 60));
        let end = i + 1 + usize::from(minutes);
        let o_clock = free(end) == Some("o") && free(end + 1) == Some("clock");
        let marked = half(free(end)) || o_clock || i > 0 && matches!(s.w[i - 1], "at" | "by" | "around") && !matches!(free(end), Some("percent" | "minutes" | "hours" | "minute" | "hour" | "days" | "times"));
        (hour && marked).then(|| (i, end + if o_clock { 2 } else { usize::from(half(free(end))) }))
    })?;
    s.used[at..to].fill(true);
    let said = s.w[at..to].join(" ").replace("o clock", "o'clock");
    // ("7 30 pm" is written without its colon.)
    let said = match said.split(' ').collect::<Vec<_>>()[..] {
        [h, m, ref rest @ ..] if m.len() == 2 && m.parse::<u32>().is_ok() && h.parse::<u32>().is_ok() => format!("{h}:{m}{}", rest.iter().map(|word| format!(" {word}")).collect::<String>()),
        _ => said,
    };
    Some(said)
}

/// What is to be put somewhere or taken away: it does not stand behind a "from" itself.
fn thing(s: &mut Said) -> Option<String> {
    let mut before = s.open()?.start;
    while before > 0 && ARTICLES.split('|').any(|article| article == s.w[before - 1]) {
        before -= 1;
    }
    (before == 0 || !matches!(s.w[before - 1], "from" | "off" | "on" | "in" | "for" | "to")).then(|| s.name("")).flatten()
}

/// A place on the map ("in my area" is none).
fn place(s: &mut Said) -> Option<String> {
    const NONE: &str = "area|city|town|place|world|zone|zones|country|state|region|neighborhood|neighbourhood|morning|evening|afternoon|night|week|month|year|day|days|weather|forecast|hour|hours|degrees|celsius|fahrenheit|house|home|work|school|room|location|car|outside|inside|north|south|east|west|capital|general|total|order|time|times|party|meeting|game|match|calendar|schedule|list|song|music|future";
    let name = s.name("in|for|at|of|around|near")?;
    (name.split(' ').count() < 4 && name.split(' ').all(|word| word.len() < 25 && !NONE.split('|').any(|no| no == word))).then_some(name)
}

/// "Let me know if there is a meeting" asks whether there is.
const WHETHER: &str = "know if|see if|check if|tell me if|whether|if there is|if there are|if there|if i have|if i";

/// A sentence that asks, or bids him tell: not one that only states ("I have a meeting tomorrow").
fn asks(s: &Said) -> bool {
    s.has(ASKS) || matches!(s.w[0], "is" | "are" | "do" | "does" | "will" | "should" | "can" | "shall" | "am" | "did" | "going")
}

fn then(before: &str, said: Option<String>) -> String {
    said.map_or(String::new(), |said| format!("{before}{said}"))
}

fn alarm(s: &mut Said) -> Option<String> {
    const ALARM: &str = "alarm|alarms|alarm clock|alarm clocks|wake up call|wakeup call|wake up alarm|wake up alert|wake up calls";
    if !s.has(ALARM) {
        // ("Alert me at 10 am", "I need to be up by six".)
        let up = s.take("get up|be up|wake up|be awake|waking up|be woken up|be woken|get me up|wake me up|wake me|wake|alert me|buzz me|rouse me|ring me|up");
        let (day, time) = (day(s), time(s)?);
        return (up && s.done()).then(|| format!("set an alarm for {time}{}", then(" ", day)));
    }
    // ("How do I set an alarm?" asks how.)
    if s.w[0] == "how" && s.w.get(1).is_some_and(|word| matches!(*word, "do" | "can" | "could" | "would" | "to" | "does" | "should")) {
        return None;
    }
    let next = s.take("next|upcoming");
    s.take(ALARM);
    let (day, time) = (day(s), time(s));
    let asked = (asks(s) || next || s.w[0].starts_with("alarm")) && !matches!(s.w[0], "set" | "add" | "create" | "make" | "put");
    if time.is_some() || !asked {
        let asked = asked && !s.w[0].starts_with("alarm");
        let made = s.take(MAKES) | s.take("activate|enable|turn on") || s.has("need|want");
        return match time {
            Some(time) if (made || !asked) && s.done() => Some(format!("set an alarm for {time}{}", then(" ", day))),
            None if made && s.done() => Some(format!("set an alarm{}", then(" for ", day.map(|day| day.trim_start_matches("on ").to_string())))),
            _ => None,
        };
    }
    s.take(ASKS);
    s.take("how many|many|all|every|if|about|set|active|current|listed|timing|timings|time|times|running|going|off|ring|rings|go|goes|already|existing|enabled|did|turned|planned|scheduled|available|other|details|status|morning");
    s.done().then(|| if next { "when is my next alarm".into() } else { format!("what alarms do I have{}", then(" ", day)) })
}

fn list(s: &mut Said) -> Option<String> {
    // ("What is a list?", "Max to my friends list", and what is for tomorrow.)
    if s.has("is it|what is a|whats a|friends|friends list|contact|contacts|if|when|every") || matches!(s.w[0], "in" | "of" | "from") || day(&mut s.clone()).is_some() {
        return None;
    }
    const SHOP: &str = "grocery list|groceries list|shopping list|grocery shopping list|list of groceries|list for groceries|groceries|food list";
    const TODO: &str = "to do list|todo list|to dos|todos|list of tasks|task list|tasks|list of chores|chores|chore list|to do lists|list of things to do|things to do list";
    let which = if s.take(SHOP) { "shopping list".to_string() } else if s.take(TODO) { "to-do list".into() } else if s.take("lists") { "lists".into() } else {
        let at = s.find("list")?;
        // ("My Christmas list": the word before it says which.)
        let before = at.start.checked_sub(1).filter(|i| !s.idle[*i] && !s.used[*i] && !"new|this|that|whole|entire|current|empty|blank|another|other|create|make|start|open|the|check|read|show|complete|full|latest|recent|last|next|first|playlist|music|song|contact|friends|guest|play|black|white|clear|delete|remove|erase|available|saved|above|following".split('|').any(|word| word == s.w[*i]));
        s.used[at.start] = true;
        match before {
            Some(i) => {
                s.used[i] = true;
                format!("{} list", s.w[i])
            }
            None => "list".into(),
        }
    };
    if s.has("playlist|song|songs|music|play|email|emails|contacts|contact|if|when|every") {
        return None;
    }
    day(s);
    let kinds = "called|named|titled|about|for|with the name";
    if which == "lists" {
        s.take(ASKS);
        s.take("all|every|current|existing|saved|available|different|active|created|made|far|about|present|out|loud|up|other|did|many|kind|kinds|name|off|own|state|mention|set|hear|items|on|content|contents");
        return (!s.has(TAKES_OUT) && s.done()).then(|| "what lists do I have".into());
    }
    if s.done() && s.w.len() < 5 && which != "list" {
        return Some(format!("what's on my {which}"));
    }
    let new = s.take("new|another|blank|empty|fresh");
    if s.has("add|put|write|note|include|insert|append|throw|stick|place|enter|save") && !(new && which == "list") && !s.has("what|did|how|show|read") {
        s.take("add|put|write|note|include|insert|append|throw|stick|place|enter|save|open|reopen|down|onto|into|item|existing");
        return thing(s).map(|thing| format!("add {thing} to my {which}"));
    }
    if s.has(TAKES_OUT) {
        s.take(TAKES_OUT);
        let off = s.take("from|off|out");
        return thing(s).filter(|_| off).map(|thing| format!("remove {thing} from my {which}"));
    }
    if new || s.has("create|creating|make|start|begin|generate|build|set up|prepare") {
        s.take("create|creating|make|start|begin|generate|build|set up|prepare|bring|add|open|up|give|get");
        if s.done() {
            return Some(if which == "list" { "create a list".into() } else { format!("create a {which}") });
        }
        return s.name(kinds).filter(|_| which == "list").map(|name| format!("create a list called {name}"));
    }
    if !asks(s) {
        return None;
    }
    s.take(ASKS);
    s.take("all|contents|content|items|item|things|thing|stuff|entries|everything|left|still|remaining|contain|contains|say|says|out|loud|aloud|back|about|else|current|over|written|down|already|open|outstanding|pending|whole|entire|complete|full|on there|up|by|inside|look|looks|like|remainder|rest|did|put|next|first|hear");
    s.done().then(|| format!("what's on my {which}"))
}

fn calendar(s: &mut Said) -> Option<String> {
    const PLANS: &str = "appointment|appointments|event|events|meeting|meetings|engagement|engagements|commitments|obligations|plans";
    const BOOK: &str = "calendar|calender|calendars|schedule|schedules|agenda|planner|diary|itinerary|program|programme";
    let (plan, book) = (s.find(PLANS).map(|at| s.w[at.start]), s.has(BOOK));
    s.take(WHETHER);
    if s.has("if|not|dont|didnt|yesterday|last|email|before|after|between|song|train|trains|tv|news|local|near|nearby|city|town|log|moved|over|go to") || s.has("you") && s.has("doing") && !s.has("i|we|my|our|me") {
        return None;
    }
    // ("Do you have plans for tonight?" is asked of him.)
    if plan == Some("plans") && !s.has("i|we|my|our|me") {
        return None;
    }
    let day = day(s);
    if plan.is_none() && !book {
        // ("What are we doing next week?", "do I have anything going on at 5?")
        let own = s.has("i|we|my|our|me");
        let what = s.take("doing|going on|planned|scheduled|coming up|lined up|anything|anywhere|somewhere|something|to do|happening|on the books|on my plate|supposed to do|supposed to be|be doing|be|busy with");
        let (time, asked) = (time(s), asks(s) || s.has("have i|do i|am i|are we"));
        s.take("what|whats|tell|do|have|got|else|special|important|set|up|show|going|supposed");
        return ((own || day.as_deref().is_some_and(|day| day != "today" && day != "tonight")) && what && asked && (day.is_some() || time.is_some()) && s.done()).then(|| format!("what's on my calendar {}", day.unwrap_or("today".into())));
    }
    if s.has(TAKES_OUT) && !s.has("what|which|how") || s.has("free up") {
        let all = s.take("all|every|everything|any|whole|entire|each|entries|completely|single|contents?");
        let next = s.take("next|upcoming|nearest");
        s.take(TAKES_OUT);
        if s.has("that|this|it|them|those|these|instead|reschedule") {
            return None;
        }
        s.take("of|off|out|from|up|free|make|leave|marked|content|details|scheduled|planned|entry|entries|item|items|reminder|existing|future|set");
        let time = time(s);
        if next && !all && time.is_none() && matches!(plan, Some("appointment" | "event" | "meeting") | None) {
            s.take(PLANS);
            s.take(BOOK);
            return s.done().then(|| format!("delete my next appointment{}", then(" ", day)));
        }
        let many = plan.is_some_and(|plan| plan.ends_with('s'));
        s.take(BOOK);
        // ("The meeting with Max": what is left is its name.)
        s.take(PLANS);
        if s.done() {
            return if all || many || plan.is_none() { time.is_none().then(|| format!("clear my calendar{}", then(" for ", day.map(|day| day.trim_start_matches("on ").to_string())))) } else {
                (day.is_some() || time.is_some()).then(|| format!("delete my next appointment{}", then(" ", day)))
            };
        }
        return thing(s).filter(|_| !all && !many).map(|name| format!("delete {name} from my calendar{}", then(" ", day)));
    }
    let first = (0..s.w.len()).find(|i| !s.idle[*i] && !s.used[*i]).map_or("", |i| s.w[i]);
    if !s.has("what|whats|which|how|hows|show|tell|check|list|did|know|see|read|look|give|is there|are there|any|do i have") && (MAKES.split('|').any(|makes| makes == first) && !(first == "schedule" && plan.is_none()) || s.has("add|put|create")) {
        let time = time(s);
        s.take("add|create|make|set|set up|put|book|arrange|plan|mark|block out|block|enter|insert|save|write|note|include|pencil|place|down|onto|into|new|up|calendar|calender|agenda|planner|diary|reminder");
        let first = first == "schedule";
        s.take(if first { "schedule|called|named|titled" } else { "my schedule|the schedule|schedule|called|named|titled" });
        let title = s.name("").or_else(|| plan.map(String::from).filter(|_| { s.take(PLANS); s.done() }))?;
        if title.ends_with("plans") || title.contains("kalender") || matches!(title.as_str(), "it" | "this" | "that" | "them" | "these" | "those" | "something" | "one" | "everything") {
            return None;
        }
        let bare = matches!(title.as_str(), "event" | "appointment" | "events" | "appointments");
        return Some(if bare && day.is_none() && time.is_none() { "create an event".into() } else { format!("create an event called {title}{}{}", then(" ", day), then(" at ", time)) });
    }
    // ("Appointments this Wednesday" asks as well.)
    if !(asks(s) || plan.is_some_and(|plan| plan.ends_with('s')) && first == plan.unwrap_or("") || first == "calendar" || first == "schedule" || first == "agenda") {
        return None;
    }
    let time = time(s);
    let next = s.take("next|upcoming|following") && day.is_none() && time.is_none() && matches!(plan, Some("appointment" | "event" | "meeting"));
    s.take(PLANS);
    s.take(BOOK);
    s.take(ASKS);
    s.take("all|else|planned|scheduled|set|coming|up|lined|happening|going|look|looks|looking|like|about|items|entries|details|left|remaining|more|other|important|current|whole|entire|full|things|thing|stuff|mine|many|times|time|out|loud|marked|busy|booked|by|over|attend|today|did|put|made|day|special|specific|content|contents|new|recent|latest|every");
    if !s.done() {
        return None;
    }
    Some(if next { "when is my next appointment".into() } else { format!("what's on my calendar{}", then(" ", day)) })
}

fn clock(s: &mut Said) -> Option<String> {
    s.take(WHETHER);
    // ("Give me more time", "in half an hour", "what time is it there?": no question for the time here.)
    if s.has("if|when|every|zone|zones|difference|event|meeting|alarm|timer|last|next|first|there|more|much|half|quarter|hour|hours|minutes|give|have time|a walk|date is that")
        || !s.has("what|whats|tell|current|currently|know|show|check|see|date|dates|time is it|late is it|have the time|got the time")
    {
        return None;
    }
    if s.take("date|dates") {
        let day = day(s);
        s.take(ASKS);
        s.take("current|exact|full|calendar|day|month|year|actual|correct|out|loud|and");
        return s.done().then(|| match day.as_deref() {
            None | Some("today") => "what's the date".into(),
            Some(day) => format!("what's the date {day}"),
        });
    }
    if s.has("day|weekday") {
        let nth = day(s).filter(|day| day.starts_with("on ") && day.contains(|c: char| c.is_ascii_digit()));
        let Some(nth) = nth else {
            s.take("day|weekday|week|today|the week");
            return (s.take("what|which") && !s.has("time") && { s.take("tell|know|give|name|see|time"); s.done() }).then(|| "what day is it".into());
        };
        s.take("what|which|day|weekday|week|tell|know|does|fall|falls|give|name|the week|on|it");
        return s.done().then(|| format!("what day is {}", nth.trim_start_matches("on ")));
    }
    if !s.take("time|times|hour|clock") {
        return None;
    }
    let (near, asked) = (s.has("local|current") || s.has("in|over in"), asks(s));
    s.take(ASKS);
    s.take("current|local|exact|present|precise|actual|correct|out|over|today|see|if|did|like|zone");
    s.take("day|find out|hour|clock|say|says");
    if s.done() {
        // ("What is time?" is another question.)
        return (asked && s.w.len() > 3).then(|| "what time is it".into());
    }
    // ("New York time.")
    const NO_PLACE: &str = "dinner|bed|bedtime|lunch|breakfast|game|party|quiet|screen|play|good|big|long|real|full|part|half|movie|story|tea|coffee|start|starting|end|travel|arrival|departure|summer|winter|run|running|up|down|times|start time|closing|opening|free|run time|hard|great|sleep|set|zone|mountain|central|eastern|western|pacific|atlantic|standard|daylight";
    if !s.has("in|over in|at") && asked && s.w.iter().position(|word| *word == "time") == s.open_end() {
        return s.name("").filter(|name| name.split(' ').count() < 3 && !name.split(' ').any(|word| NO_PLACE.split('|').any(|no| no == word))).map(|name| format!("what time is it in {name}"));
    }
    place(s).filter(|_| near).map(|place| format!("what time is it in {place}"))
}

fn weather(s: &mut Said) -> Option<String> {
    s.take(WHETHER);
    if s.has("if|every|news|yesterday|last|warning|warnings|remind|alert|notify|when's|room|cpu|gpu|computer|pc|oven|light|lights|not|dont|song|play|radar|map|over there|out there|it there|like there|weather there|raining there|snowing there|cold there|warm there|hot there|sunny there|be there|in a week|week from|weeks|can i do|to do|rainy day")
        || s.has("see|show") && !s.has("weather|forecast|temperature|outside")
        || s.w[0] == "will" && s.w.len() < 4
        || !asks(s)
    {
        return None;
    }
    const WEAR: &str = "wear|bring|take|carry|grab|put on|pack|along|or|outside|out|today|be needing|needing|going";
    // ("Do I look cool?", "are you cold?", "is it hot in here?")
    let outside = s.has("it|outside|out|weather|forecast|temperature|today|tonight|day") && !s.has("in here");
    let day = day(s);
    let when = s.take("when");
    let wear = s.has("wear|bring|take|carry|grab|pack|need|require|should i");
    if wear {
        let what = if s.take("umbrella|umbrellas|raincoat|rain coat|rain jacket|galoshes|rubber boots|rain boots|wellies|poncho|slicker|rain gear|rain shoes") {
            "do I need an umbrella"
        } else if s.take("jacket|coat|sweater|hoodie|gloves|scarf|hat|pullover|cardigan|fleece|winter coat|winter jacket|warm clothes|warm jacket|warm coat|mittens|boots|snow boots|light jacket|heavy coat|heavy jacket|warmer clothes") {
            "do I need a jacket"
        } else if s.take("sunglasses|sun glasses|sunscreen|sun cream|sunblock|sun hat|sun screen|shades") {
            "is it sunny"
        } else {
            return None;
        };
        s.take(WEAR);
        s.take("what|think|warm|thick|heavy|light|not|or not|does|tell|know|any");
        return s.done().then(|| format!("{what}{}", then(" ", day)));
    }
    s.take("outside|out|outdoors|weather conditions|conditions|condition|going|like|looking|look|looks|expected|expect|get|getting|report|update|updates|details|status|information|info|supposed|chance|chances|chance of|any|much|today|think|feel|feels|day|or|about|current|currently|exact|be|area|location|city|town|weatherman|celsius|fahrenheit|degrees|degree|predicted|prediction|predictions|now|around|very|too|enough|local|kind|sort|type|bit|little|more|probability|possible|possibly|likely|likelihood|possibility|week|soon|gonna|still|next|again|going|go|coming|sky|estimated|average|expecting|environment|air|level|levels");
    let what = [
        ("rain|raining|rainy|rains|shower|showers|rainfall|drizzle|drizzling|precipitation|wet", if when { "when will it rain" } else { "will it rain" }),
        ("snow|snowing|snowy|snows|snowfall", if when { "when will it snow" } else { "will it snow" }),
        ("sunny|sunshine|sun shining|sun shine|sun|clear skies", "is it sunny"),
        ("wind|windy|winds|windspeed|wind speed", "how windy is it"),
        ("cloudy|clouds|overcast|cloud", "is it cloudy"),
        ("foggy|fog", "is it foggy"),
        ("humid|humidity", "how humid is it"),
        ("storm|stormy|thunderstorm|thunderstorms|storms|thunder", "will there be a thunderstorm"),
        ("cold|chilly|freezing|cool|frosty|frost", "how cold is it"),
        ("hot|warm|mild|scorching|heat", "how warm is it"),
        ("temperature|temperatures|temp|temps", "what's the temperature outside"),
        ("weather|forecast|climate|weather forecast|forecasts", "what's the weather"),
    ];
    // (A word of the weather in general adds nothing to rain or snow.)
    let (_, canon) = what.iter().find(|(said, _)| s.take(said))?;
    if matches!(*canon, "how cold is it" | "how warm is it") && !outside && day.is_none() {
        return None;
    }
    s.take("weather|forecast|climate|temperature|temperatures|high|low|highs|lows");
    s.take(ASKS);
    if when && !canon.starts_with("when") {
        return None;
    }
    let place = if s.done() { None } else { Some(place(s)?) };
    Some(format!("{canon}{}{}", then(" ", day), then(" in ", place)))
}

fn music(s: &mut Said) -> Option<String> {
    const SONG: &str = "song|track|music|tune|piece|melody|songs|record|single|piece of music";
    const NOW: &str = "this|that|current|currently|now|playing|play|plays|played|listening|listening to|hear|hearing|on|just|radio|spotify|one|these";
    if s.has("sing me|sing us|sing a|sing it|am i|song is playing|song is on|if|not|dont|every|when|playlist|playlists|list|video|next|previous|last|alarm|by this|by that|by the same|from this|from that|of this artist|of this band") || !s.has(SONG) && !s.has("singing|playing|artist|singer|band") {
        return None;
    }
    let now = s.has("this|that|it|current|currently|now|playing|listening|hear|hearing|radio|on");
    let hears = s.has("hear|play|listen to|want");
    let song = s.take(SONG);
    s.take(NOW);
    if s.has("like|love|enjoy|loving|adore|dig|digging|liked|favorite|favourite|favorites|favourites") && song && now && !hears {
        s.take("like|love|enjoy|loving|adore|dig|digging|liked|favorite|favourite|favorites|favourites|a lot|very much|so much|much|save|add|mark|keep|store|as|to|really|totally|absolutely|library|by|am|remember|know|one of|collection");
        return (!asks(s) && s.done()).then(|| "add this song to my favourites".into());
    }
    if s.has("repeat|loop|replay") && song && !s.has("how|what|which|why|who") {
        s.take("repeat|loop|replay|put|set|again|over|keep|play|once more|forever|continuously|mode|turn|a loop");
        return s.done().then(|| "repeat this song".into());
    }
    if s.has("shuffle") && !s.has("how|what|which|why|who") {
        s.take("shuffle|mix|album|queue|up|put|play|mode|set|turn|all|random|order|start|through|list|playlist|songs");
        return s.done().then(|| "shuffle the music".into());
    }
    let who = s.take("who|whos|singer|singers|artist|artists|band|musician|performer|sings|sing|singing|sang|sung|performs|performing|performed|by|behind|whose|vocalist|group|recorded");
    let named = s.has("identify|recognize|recognise|title|name|shazam");
    let (album, asked) = (s.take("album|cd"), asks(s) && !s.has("hear|want|play|let"));
    let title = s.take("title|name|called|what|whats|which|identify|recognize|recognise|names|titled|shazam|detect|determine|figure out|find out|details|information|info");
    s.take(ASKS);
    s.take("tell|know|about|did|made|makes|it|exactly|again|background|the name|out|did you say|am|was|were");
    ((now || named || who) && (who || album || title || asked) && s.done()).then(|| if who { "who sings this song" } else if album { "what album is this from" } else { "what song is this" }.into())
}

fn volume(s: &mut Said) -> Option<String> {
    const LOUD: &str = "volume|sound|audio|loudness|speaker|speakers|volume level|sound level|volumes|sounds";
    if s.has("if|not|dont|every|until|when|alarm|light|lights|brightness|bass|left|right|discord|spotify|firefox|settings|setting|output|headphones") || !s.has(LOUD) && !(s.has("music|song|it|this") && s.has("louder|quieter|softer")) || matches!(s.w[0], "what" | "whats" | "how" | "where" | "why" | "is" | "it" | "its" | "that" | "thats") {
        return None;
    }
    let bit = s.take("a bit|bit|a little|little|slightly|a touch|a notch|notch");
    let number = (0..s.w.len()).find(|i| s.w[*i] != "one" && s.w[*i] != "a" && number_word(s.w[*i]).is_some_and(|n| n <= 100));
    let level = number.and_then(|i| {
        s.used[i] = true;
        number_word(s.w[i])
    });
    // ("Turn the volume down at eight": the hour, no level.)
    if number.is_some_and(|i| i > 0 && s.w[i - 1] == "at") && s.has("up|down|louder|quieter|softer|lower|higher|increase|raise|decrease|reduce") {
        return None;
    }
    let by = number.is_some_and(|i| i > 0 && s.w[i - 1] == "by");
    s.take(LOUD);
    s.take("music|song|media|system|computer|pc|master|main|overall|all|level|levels|turn|make|set|put|bring|change|adjust|percent|by|tv|please|way|even|much|more|play|hear|get|move|your|songs|playing|everything|current|own|device|to a|tone|voice");
    let most = s.take("max|maximum|full|highest|loudest|top|full blast|fullest|all the way");
    let up = s.take("up|louder|higher|increase|raise|boost|crank|amplify|high|loud|pump|increased|raised|jack|enhance|rise");
    let down = s.take("down|lower|quieter|softer|decrease|reduce|low|lowered|soft|slow|less|drop|soften|reduced|quiet|minimize|minimise|decreased|dim");
    if !s.done() || up && down {
        return None;
    }
    let a_bit = if bit { " a bit" } else { "" };
    Some(match level {
        _ if most && !down && level.is_none() => "set the volume to 100 percent".into(),
        Some(n) if by && up => format!("turn the volume up by {n} percent"),
        Some(n) if by && down => format!("turn the volume down by {n} percent"),
        Some(n) if !by => format!("set the volume to {n} percent"),
        None if up => format!("turn the volume up{a_bit}"),
        None if down => format!("turn the volume down{a_bit}"),
        _ => return None,
    })
}

fn light(s: &mut Said) -> Option<String> {
    const LIGHT: &str = "light|lights|lighting|lamp|lamps|bulb|bulbs|lightings";
    if s.has("if|not|dont|every|until|when|night light|nightlight|traffic|screen|monitor|sun|mode") || matches!(s.w[0], "what" | "whats" | "how" | "where" | "why" | "is" | "are" | "it" | "its") {
        return None;
    }
    // ("The light is on" is told, no order; "the lights are too bright" asks for less.)
    let (dazzles, dark) = (s.take("too bright"), s.take("too dark|too dim"));
    if s.has("i have to|i need to|i must|i should|we have to|you have to|we should") || s.has("is|are|was|were|has|been") && !dazzles && !dark {
        return None;
    }
    s.take("is|are|was|were");
    let room = words(s, ROOMS).map(|room| room.replace("bed room", "bedroom"));
    let light = s.take(LIGHT);
    if !light && !(s.take("room|house") || room.is_some()) {
        return None;
    }
    s.take("all|every|room|house|both|entire|whole|home|colour|color|colours|colors|colored|coloured|inside|set|change|make|put|turn|switch|get|bring|level|setting|brightness|shut|power|please|give|bit|little|more|ones|as|adjust|shade|too|much|system|smart|philips|hue");
    let at = then(" in the ", room);
    let level = (0..s.w.len()).find(|i| s.w[*i] != "one" && s.w[*i] != "a" && number_word(s.w[*i]).is_some_and(|n| n <= 100)).and_then(|i| {
        s.used[i] = true;
        number_word(s.w[i])
    });
    let level = level.filter(|_| s.take("percent"));
    let colour = words(s, COLOURS);
    let (off, on) = (s.take("off|out|kill|cut|extinguish|douse"), light && s.find("on").is_some_and(|at| at.end == s.w.len() || at.start > 0 && matches!(s.w[at.start - 1], "turn" | "switch" | "put" | "power")));
    let less = s.take("less");
    let up = s.take("brighter|brighten|increase|raise|up|boost|lighter|higher|bright|stronger") || dark;
    let down = s.take("dim|dimmer|darker|darken|lower|reduce|decrease|down|low|soften|softer|dimmed") || dazzles;
    // ("Less bright"; "down to 50 percent".)
    let (up, down) = if level.is_some() { (false, false) } else if less { (false, up) } else { (up, down) };
    if !s.done() || [off, up, down, colour.is_some(), level.is_some()].iter().filter(|said| **said).count() > 1 {
        return None;
    }
    if let Some(n) = level {
        return light.then(|| format!("set the lights{at} to {n} percent"));
    }
    match colour {
        Some(colour) => (s.w.len() > 2 && (light || !at.is_empty())).then(|| format!("make the lights{at} {colour}")),
        None if off => light.then(|| format!("turn off the lights{at}")),
        None if up => Some(format!("brighten the lights{at}")),
        None if down => Some(format!("dim the lights{at}")),
        None => on.then(|| format!("turn on the lights{at}")),
    }
}

const READS: [fn(&mut Said) -> Option<String>; 8] = [alarm, list, calendar, clock, weather, music, volume, light];

/// Whole sentences his rules know in other words, or took for something else: the words they know.
pub fn known(text: &str) -> Option<String> {
    // (A time keeps its colon, which goes with the other signs.)
    static CLOCK: LazyLock<Regex> = LazyLock::new(|| re(r"\b\d{1,2}:\d\d\b"));
    let s = CLOCK.find_iter(text).fold(crate::intents::normalize_phrase(text), |s, time| s.replacen(&time.as_str().replace(':', " "), time.as_str(), 1));
    // (Over his chess board that asks for a move, not for a game.)
    if s.starts_with("what should i play") && crate::chess::is_open() {
        return None;
    }
    // (The "no" in front is lost as a hem of the sentence, so this one is read as it was said. In a game it holds
    // until that ends, and else for every game to come.)
    static QUIET: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:(?:please|jai|jay)[, ]+)*(?:no (?:more )?|(?:don['’]?t|do not) show (?:me )?(?:any |the )?|keine )(?:notifications|messages|popups|pop-ups|benachrichtigungen|nachrichten) (?:while|when|whenever|wenn|während) (?:i['’]?m|i am|i|ich) (?:playing|gaming|play|in a game|spiele?|am spielen)(?: games| a game)?[.!]*$"));
    if QUIET.is_match(text.trim()) {
        return Some(if crate::vram_guard::game_now().is_some() { "turn on do not disturb while I'm playing" } else { "whenever I start a game turn on do not disturb" }.to_string());
    }
    // ("Put Discord on the left half of my second monitor": there first, then aside. Its bar is no window.)
    static HALF_OF: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(open|start|öffne|starte|put|place|move|snap|send|drag|pack|packe|stell|stelle|schieb|schiebe|verschieb|verschiebe) (?:the |my |den |die |das |mein |meinen )?(.+?) (?:on|to|onto|in|into|auf|an) (?:the |die |der |den )?",
            r"(left|right|linken?|rechten?)(?: (?:half|side|hälfte|seite|rand))? (?:of|on|from|von|vom|des|auf|am) ((?:(?:the|my|dem|meinem|den|meinen|des|meines) )?(?:[\p{L}\d]+ ?(?:monitor|screen|display|bildschirm)|(?:monitor|screen|display|bildschirm) \w+))s?$"
        ))
    });
    if let Some(c) = HALF_OF.captures(&s).filter(|c| !["taskbar", "taskleiste", "panel", "dock", "orb", "core", "clock", "uhr", "widget", "mouse", "pointer", "cursor", "maus"].iter().any(|no| c[2].contains(no))) {
        if let Some(monitor) = crate::intents::monitor_value(&c[4]).filter(|monitor| monitor != "here") {
            let monitor = monitor.as_str().map_or(format!("monitor {monitor}"), |which| format!("the {} monitor", if which == "primary" { "main" } else { which }));
            let (what, side) = (&c[2], if c[3].starts_with('l') { "left" } else { "right" });
            let first = if matches!(&c[1], "open" | "start" | "öffne" | "starte") { format!("open {what} on") } else { format!("move {what} to") };
            return Some(format!("{first} {monitor} and put {what} on the {side} half"));
        }
    }
    // (A programme's hour and a channel's evening stand there as well.)
    static ON_TV: LazyLock<Regex> = LazyLock::new(|| {
        const DAY: &str = "(?: today| tonight| now| right now| this evening| tomorrow| on new years (?:eve|day)| heute| heute abend| heute nacht| gerade| jetzt| morgen| morgen abend| an silvester| an neujahr)";
        let on = format!("(?:tv|telly|television|fernsehen|fernseher|ersten|zweiten|{})", crate::tv::CHANNELS.iter().map(|(_, said)| *said).collect::<Vec<_>>().join("|"));
        re(&format!(
            r"^(?:(?:show|tell) me )?(?:whats|what is) on (?:the )?{on}{DAY}?$|^was (?:läuft|kommt)(?: denn)?{DAY}? (?:im|in|auf|bei) (?:dem )?{on}{DAY}?$|^(?:when|what time) (?:does|is|will) (?P<a>.+) (?:(?:come|run|air|start|begin|shown|coming|running|starting)(?: up)? )?on (?:the )?{on}{DAY}?$|^wann (?:kommt|läuft|beginnt|fängt)(?: denn)?{DAY}? (?P<b>.+) (?:im|auf|bei) (?:dem )?{on}{DAY}?(?: an)?$|^wann (?:kommt|läuft|beginnt)(?: denn)?{DAY}? (?:im|auf|bei) (?:dem )?{on}{DAY}? (?P<c>.+)$|^(?:when|what time) (?:does|is|will) dinner for one(?: (?:come|run|air|start|begin|be|shown|coming|running|starting))?(?: on)?{DAY}?$|^wann (?:kommt|läuft|beginnt)(?: denn)?{DAY}? dinner for one{DAY}?$"
        ))
    });
    // (He himself, and what is his, stand in no programme: "when will the party lyrics start on the TV?".)
    static HIS: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:you|he|it|that|this|jai|du|er|es|das)(?: (?:(?:be|com|run|air|start|begin|show|go)\w*|to|back|up|again|next|wieder|denn|noch|mal))*$|^(?:the|my|your|die|der|das|meine?) (?:party ?lyrics|lyrics|music|musik|timer|count ?down|clock|uhr|earth|erde|weather|wetter|pictures?|bild(?:er)?|widgets?|window|fenster|app)\b"));
    let what = |c: &regex::Captures| ["a", "b", "c"].iter().find_map(|name| c.name(name)).is_some_and(|what| HIS.is_match(what.as_str()));
    // (Without a day it may ask what stands on his own TV: `tv::command`.)
    static THERE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:show|tell) me )?(?:whats|what is) on the (?:tv|telly|television)(?: now| right now)?$|^was läuft(?: denn)?(?: gerade| jetzt)? auf dem (?:tv|telly|fernseher)(?: gerade| jetzt)?$"));
    if ON_TV.captures(&s).is_some_and(|c| !what(&c)) && !(THERE.is_match(&s) && crate::tv::known().is_some()) {
        let asked = s.trim_start_matches("show me ").trim_start_matches("tell me ");
        return Some(crate::german::as_said(&format!("google {asked}"), text));
    }
    // (Scores and dates of matches stand on Google's own page, right and up to date.)
    if let Some(question) = crate::intents::match_asked(text) {
        return Some(format!("google {question}"));
    }
    // (Looked up on the web, unless it is something of his own that he looks for.)
    static SEARCH: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:suche?|google|googel[en]?|googl?e?) (?:(?:mal|bitte|kurz|eben|schnell) )*nach (.+)$"));
    static OWN: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:meine[mnrs]?|datei(?:en)?|ordner|bild(?:er|ern)?|fotos?|screenshots?|dokument(?:en?)?|pdfs?|updates?|geräten?|nachrichten?|nähe|nächste[nrms]?)\b"));
    if let Some(c) = SEARCH.captures(&s).filter(|c| !OWN.is_match(&c[1])) {
        return Some(crate::german::as_said(&format!("google {}", &c[1]), text));
    }
    in_other_words(&s).filter(|wording| *wording != s).map(|wording| crate::german::as_said(&wording, text))
}

/// "Ten to midnight", "half past midnight", "kurz vor Mitternacht", "an hour before noon": the time by the clock. (He
/// was to remind at ten, "midnight to go outside", 2026-12-30.) "From ten to midnight" is a span, "2 Minutes to
/// Midnight" after "play" a song, and what somebody is to be told stays as it was said.
pub fn round_twelve(text: &str) -> Option<String> {
    static ORDER: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"(?i)^(?:(?:please|bitte|jai|jay|hey|ok(?:ay)?|can you|could you|kannst du)[, ]+)*(?:remind|wake|set|turn|switch|play|pause|stop|start|mute|unmute|lock|shut|restart|open|close|add|put|create|schedule|lower|raise|record|clip|show|do not disturb|don['’]?t disturb",
            r"|be quiet|stay quiet|erinner|weck|stell|mach|schalt|spiel|pausier|stopp|öffne|schließ|trag|füg|sperr|fahr|lass|nicht stören|sei (?:still|ruhig|leise)|at |um |(?:shortly|just|right|kurz) (?:before|after|vor|nach))"
        ))
    });
    static NOTE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:notes?|notiz(?:en)?)\b"));
    static TOLD: LazyLock<Regex> = LazyLock::new(|| {
        re(r"(?i)^(?:(?:please|bitte|jai|jay|hey|ok(?:ay)?|can you|could you|kannst du)[, ]+)*(?:text|message|send|write|tell(?P<me> me\b)?|say|ask|answer|reply|translate|spell|search|google|look up|find|schreib|sag|schick|antwort|frag|notier|übersetz|such)")
    });
    static ROUND: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"(?i)\b(?:(?P<title>play|spiele?|queue|put on|start|starte|open|öffne|watch|sing|song|film|movie|video|track|lied|called|listen to|hear|add|of) )?(?:(?P<at>at|by|until|till|for|about|around|um|gegen|bis) )?",
            r"(?:(?P<soon>shortly|just|right|kurz|gleich|direkt)|(?P<fourth>a quarter of an hour|(?:eine )?viertelstunde)|(?P<n>half an|an?|eine halbe|eine[rn]?|a quarter|twenty[ -]five|\d{1,2}|\p{L}+)(?P<unit> (?:minutes?|hours?|minuten?|stunden?))?)",
            r" (?P<side>to|before|past|after|vor|nach) (?:(?P<what>midnight|noon|midday|mitternacht)|(?:the |dem )?(?P<year>new year(?:['’]?s)?(?: day)?|neujahr|neuen jahr|jahreswechsel))\b"
        ))
    });
    // ("Play Iron Maiden 2 Minutes to Midnight"; "play some music five minutes to midnight" is a time.)
    static TITLED: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:play|queue|put on|watch|hear|listen|sing|song|film|movie|video|album|spiele?|hören?|schauen?|lied)\b(?P<what>.*)$"));
    static ANY: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:music|musik|songs|lieder|something|etwas|playlist|radio|it|that|this|das|es)\b"));
    let order = ORDER.is_match(text);
    if !ROUND.is_match(text) || NOTE.is_match(text) || !order && TOLD.captures(text).is_some_and(|told| told.name("me").is_none()) {
        return None;
    }
    let timed = |c: &regex::Captures| {
        let (said_at, side) = (c.name("at").map(|at| at.as_str()), c["side"].to_lowercase());
        let at = said_at.map(str::to_lowercase);
        let at = at.as_deref();
        let hours = c.name("unit").map(|unit| unit.as_str().trim_start().starts_with(['h', 'H', 's', 'S']));
        let minutes = match (c.name("n").map(|n| n.as_str().to_lowercase()).as_deref(), hours) {
            (None, _) => if c.name("soon").is_some() { 5 } else { 15 },
            (Some("half an" | "eine halbe"), Some(true)) | (Some("half"), None) => 30,
            (Some("quarter" | "a quarter" | "viertel"), None) => 15,
            (Some("twenty-five" | "twenty five" | "fünfundzwanzig"), _) => 25,
            (Some(n), hours) => crate::reminders::number(n)? as i64 * if hours == Some(true) { 60 } else { 1 },
        };
        let bare = hours.is_none() && c.name("n").is_some();
        let before = matches!(side.as_str(), "to" | "before" | "vor");
        // ("At ten before midnight" is ten o'clock, "by 20 after midnight" how much, "for an hour before midnight" how long.)
        let how_much = matches!(side.as_str(), "after" | "nach") && !matches!(at, Some("at" | "um"));
        let named = at.is_none() && c.name("unit").is_some() && matches!(side.as_str(), "to" | "past") && TITLED.captures(&text[..c.get(0)?.start()]).is_some_and(|before| !ANY.is_match(&before["what"]));
        let no_time = named || !order && at.is_none() || if bare { at.is_none() || minutes > 30 || side == "before" || how_much } else { at == Some("for") };
        if c.name("title").is_some() || no_time || !(1..=660).contains(&minutes) || c.name("year").is_some() && (bare || !before) {
            return None;
        }
        let noon = c.name("what").is_some_and(|what| ["noon", "midday"].contains(&what.as_str().to_lowercase().as_str()));
        let clock = (if noon { 720 } else { 0 } + if before { -minutes } else { minutes }).rem_euclid(1440);
        let german = matches!(side.as_str(), "vor" | "nach");
        let day = match c.name("year") {
            Some(_) if german => "am 31. Dezember ",
            Some(_) => "on 31 December ",
            None => "",
        };
        Some(format!("{day}{} {}:{:02}", said_at.unwrap_or(if german { "um" } else { "at" }), clock / 60, clock % 60))
    };
    let out = ROUND.replace_all(text, |c: &regex::Captures| timed(c).unwrap_or_else(|| c[0].to_string())).into_owned();
    (out != text).then_some(out)
}

/// "Remind me ten minutes before eight to eat", "weck mich morgen eine halbe Stunde vor halb acht", "wake me an hour before 9":
/// the same with the time it comes to in figures, which the alarms and the reminders read alike.
fn counted_from_an_hour(s: &str) -> Option<String> {
    static ORDER: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:remind me|erinnere? mich|(?P<alarm>wake me(?: up)?|set (?:an|my|the) alarm|weckt? mich|stelle? (?:mir )?(?:einen|den|meinen) wecker))",
            r"(?: (?:today|tonight|tomorrow(?: morning| evening)?|on \w+day|heute(?: abend)?|morgen(?: früh| abend)?|am \w+tag)\b)?"
        ))
    });
    // (Behind the hour: "8 Mile starts" and "one of my meetings" are no time of day.)
    static HOUR: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^at (\d{1,2})(?::(\d\d))?(?: oclock| uhr)?(?: ?([ap]m))?((?: (?:to|about|that|i|im|because|so|for|on|in|at|today|tonight|tomorrow|this|next|every|each|please|and|then|with|sharp",
            r"|an|ans|dass|daran|damit|weil|zu|zum|zur|für|am|um|heute|morgen|morgens|abends|früh|jeden|nächsten|bitte|und|mit|ich)\b.*)?)$"
        ))
    });
    let order = ORDER.captures(s)?;
    let (alarm, german, head) = (order.name("alarm").is_some(), ["erinner", "weck", "stell"].iter().any(|verb| s.starts_with(verb)), order[0].split(' ').count());
    let spaced = s.replace("ty-five", "ty five");
    let w: Vec<&str> = spaced.split(' ').collect();
    let span = |words: &[&str]| crate::listening_lock::span_in(words).filter(|(_, all)| *all == (0..words.len())).map(|(by, _)| by.as_secs() as i64 / 60);
    (head + 1..w.len().max(1) - 1).filter(|i| ["to", "before", "past", "after", "vor", "nach"].contains(&w[*i])).find_map(|i| {
        // ("Ten before eight", "viertel vor acht": minutes, and right behind the order, "at ten before midnight" is ten o'clock.)
        let bare = head + usize::from(german && w[head] == "um" || ["at", "for"].contains(&w[head]) && ["to", "past"].contains(&w[i]));
        let (by, k) = (head.max(i.saturating_sub(6))..i).find_map(|k| Some((span(&w[k..i])?, k))).or_else(|| match &w[bare.min(i)..i] {
            ["quarter" | "viertel"] | ["a", "quarter"] => Some((15, bare)),
            ["half"] if w[i] == "past" => Some((30, bare)),
            number => span(&[number, &["minutes"]].concat()).filter(|by| !number.is_empty() && *by < 60).map(|by| (by, bare)),
        })?;
        let at = k > head && ["at", "um"].iter().chain(if alarm { &["for", "auf", "für"][..] } else { &[] }).any(|at| w[k - 1] == *at);
        if k > head && !at && ["in", "to", "for", "of", "auf", "für"].contains(&w[k - 1]) || !(1..720).contains(&by) {
            return None;
        }
        let hour = format!("at {}", w[i + 1..].join(" "));
        let hour = crate::listening_lock::times_in_figures(&hour, &["at"]).unwrap_or(hour);
        let c = HOUR.captures(&hour)?;
        let (hour, minute) = (c[1].parse::<i64>().ok()?, c.get(2).map_or(Some(0), |minute| minute.as_str().parse().ok())?);
        let half = c.get(3).map(|half| half.as_str());
        if hour > 23 || minute > 59 || half.is_some() && !(1..=12).contains(&hour) {
            return None;
        }
        let hour = half.map_or(hour, |half| hour % 12 + if half == "pm" { 12 } else { 0 });
        let sure = half.is_some() || ["noon", "midday"].contains(&w[i + 1]);
        // (An alarm's hours are those of the day; a reminder for "one" is for the next one o'clock.)
        let round = if alarm || sure || hour == 0 || hour > 12 { 1440 } else { 720 };
        let clock = (hour * 60 + minute + if ["to", "before", "vor"].contains(&w[i]) { -by } else { by }).rem_euclid(round);
        let hour = if round == 720 && clock < 60 { 12 } else { clock / 60 };
        let half = if sure && hour == 12 { " pm" } else if sure && (1..12).contains(&hour) { " am" } else { "" };
        Some(format!("{} {} {hour}:{:02}{half}{}", w[..k - usize::from(at)].join(" "), if german { "um" } else { "at" }, clock % 60, &c[4]))
    })
}

const DAY_NAME: &str = r"(?:(?:mon|tues|wednes|thurs|fri|satur|sun)days?|(?:mon|diens|donners|frei|sams|sonn)tags?|mittwochs?|sonnabends?)";

/// "Montags und freitags", "Monday to Thursday", "every day except Sunday", "but only on weekdays", said of an alarm or a
/// reminder: its days as both read them ("every Monday, Tuesday, Friday"). Days meant once stay for the planner (`each_day`).
fn days_in_a_row(s: &str) -> Option<String> {
    const D: &str = DAY_NAME;
    static OF: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:remind me|erinnere? mich|wake me|weckt? mich|wecker|alarm|(?:set|make|create|stelle?|add) .*(?:alarm|reminder|wecker|erinnerung))\b"));
    static ALL: LazyLock<Regex> = LazyLock::new(|| re(r" (?:every ?day|each day|daily|jeden tag|täglich|(?P<work>every weekday|on weekdays|werktags))\b"));
    static NOT: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(r" (?:(?P<but>(?:but|and|aber|und) )?(?:not|nicht)|(?P<except>(?:(?:but|and) )?except(?: for)?|other than|apart from|au(?:ß|ss)er))(?: on| at| am| an)?(?: the)? (?P<days>(?:{D}|weekends?|wochenenden?)(?:(?: and| und)?(?: on| am)? {D})*)\b"))
    });
    static ONLY: LazyLock<Regex> = LazyLock::new(|| re(r" (?:(?:but|and|aber|und) )?(?:(?:only|nur|just)(?: on| an| am)?(?: the)? (?P<days>weekdays|weekends?|werktags|werktagen|wochentags|wochentagen|wochenenden?)|(?:nur )?unter der woche|during the week)\b"));
    static RANGE: LazyLock<Regex> = LazyLock::new(|| re(&format!(r" (?:(?:from|von|on|am|every|jeden) )?(?P<from>{D}) (?:to|through|thru|till|until|bis)(?: am)? (?P<to>{D})\b")));
    static LIST: LazyLock<Regex> = LazyLock::new(|| re(&format!(r" (?P<each>(?:every|each|jeden|jede) )?(?:(?:on|am|immer) )?(?P<days>{D}(?:(?: and| und)?(?: on| am| every| jeden)? {D})+)\b")));
    if !OF.is_match(s) {
        return None;
    }
    let of = crate::reminders::days_mask;
    let its = |c: &regex::Captures| c.get(0).is_some_and(|days| crate::reminders::says_its_days(s, days.range()));
    let label = |mask: u8| format!(" {}", crate::reminders::repeat_label(mask));
    if let Some(c) = NOT.captures(s) {
        let all = ALL.captures(s);
        // ("Weck mich nicht am Montag" takes one back.)
        if all.is_none() && c.name("but").is_none() && c.name("except").is_none() {
            return None;
        }
        let days = if all.as_ref().is_some_and(|all| all.name("work").is_some()) { 31 } else { 127 } & !of(&c["days"])?;
        let said = all.map(|all| all[0].to_string());
        return (days != 0).then(|| match said {
            Some(all) => s.replacen(&c[0], "", 1).replacen(&all, &label(days), 1),
            None => s.replacen(&c[0], &label(days), 1),
        });
    }
    if let Some(c) = ONLY.captures(s).filter(|c| its(c)) {
        let days = c.name("days").map_or(Some(31), |days| of(days.as_str()))?;
        let rest = s.replacen(&c[0], &label(days), 1);
        return Some(ALL.find(s).filter(|all| !c[0].contains(all.as_str())).map_or(rest.clone(), |all| rest.replacen(all.as_str(), "", 1)));
    }
    // ("Erinnere mich am Montag, bis Freitag aufzuräumen" is one of Monday.)
    if let Some(c) = RANGE.captures(s).filter(|c| its(c) && (!s.starts_with("erinner") || [" um ", " gegen "].iter().any(|at| s.replacen(&c[0], "", 1).contains(at)))) {
        let (from, to) = (of(&c["from"])?.trailing_zeros(), of(&c["to"])?.trailing_zeros());
        return Some(s.replacen(&c[0], &label((0..=(to + 7 - from) % 7).fold(0, |mask, k| mask | 1 << ((from + k) % 7))), 1));
    }
    let c = LIST.captures(s).filter(|c| its(c))?;
    let often = |day: &str| day.ends_with("days") || ["tags", "wochs", "abends"].iter().any(|end| day.ends_with(end));
    (c.name("each").is_some() || c["days"].split(' ').any(often)).then(|| Some(s.replacen(&c[0], &label(of(&c["days"])?), 1)))?
}

/// "Remind me a week from Friday", "Freitag in einer Woche", "the Friday after next", "in a fortnight", "in two months": the day itself.
fn weeks_ahead(s: &str) -> Option<String> {
    use chrono::Datelike;
    const N: &str = r"two|three|four|five|six|\d{1,2}|zwei|drei|vier|fünf|sechs";
    static SAID: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(
            r"^(?P<order>remind me|erinnere? mich|wake me(?: up)?|weckt? mich) (?:(?:a|one|(?P<n>{N})) weeks? from (?:this |next )?(?P<from>today|tomorrow|{DAY_NAME})|(?:am )?(?P<on>heute|morgen|{DAY_NAME}) in (?:einer|(?P<m>{N})) wochen?|(?:on )?(?:the )?(?P<after>{DAY_NAME}) after next|(?:on )?(?P<week>{DAY_NAME}) week|in (?:(?:a|one|einem) |(?P<months>{N}) )(?P<unit>months?|monate?n?)|in (?:a fortnight|two weeks time|vierzehn tagen|14 tagen))(?P<rest>(?: .*)?)$"
        ))
    });
    let c = SAID.captures(s)?;
    let today = chrono::Local::now().date_naive();
    let many = |name: &str| c.name(name).map_or(Some(1), |n| crate::reminders::number(n.as_str()).map(|n| n as u32));
    let next = |day: &str, from: u64| {
        let day = crate::reminders::days_mask(day)?.trailing_zeros();
        Some(today + chrono::Days::new(from + u64::from((day + 7 - (today + chrono::Days::new(from)).weekday().num_days_from_monday()) % 7)))
    };
    let on = if c.name("unit").is_some() {
        today.checked_add_months(chrono::Months::new(many("months")?))?
    } else if let Some(day) = c.name("after").or(c.name("week")) {
        next(day.as_str(), 1)? + chrono::Days::new(7)
    } else if let Some(day) = c.name("from").or(c.name("on")) {
        let first = match day.as_str() {
            "today" | "heute" => today,
            "tomorrow" | "morgen" => today + chrono::Days::new(1),
            day => next(day, 0)?,
        };
        first + chrono::Days::new(7 * u64::from(many("n")?.max(many("m")?)))
    } else {
        today + chrono::Days::new(14)
    };
    let german = ["erinner", "weck"].iter().any(|verb| s.starts_with(verb));
    Some(format!("{} {} {} {}{}", &c["order"], if german { "am" } else { "on" }, on.day(), on.format("%B").to_string().to_lowercase(), &c["rest"]))
}

/// "Mach um zehn Prozent leiser", "die Lautstärke um zehn runter", "Spotify um fünf lauter": by so much, and nothing for ten o'clock.
fn by_so_much(s: &str) -> Option<String> {
    static SAID: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:(?:mach|dreh|stell|regel|regle)e? )?(?:(?:die|den|das) )?(?:(?P<what>\S+) )?um (?P<n>\S+)(?: prozent| punkte| stufen)? (?P<way>lauter|leiser|runter|herunter|niedriger|hoch|rauf|höher|heller|dunkler)$",
            r"|^(?:(?:mach|dreh|stell)e? )?(?:(?P<what2>\S+) )?(?P<way2>lauter|leiser) um (?P<n2>\S+)(?: prozent| punkte| stufen)?$",
            r"|^(?P<n3>\S+) prozent (?P<way3>lauter|leiser|heller|dunkler)$"
        ))
    });
    const OTHER: [&str; 13] = ["heizung", "thermostat", "licht", "lampe", "lampen", "rollos", "rollladen", "jalousien", "pc", "computer", "rechner", "temperatur", "fernseher"];
    if !s.contains("um ") && !s.contains(" prozent ") {
        return None;
    }
    let c = SAID.captures(s)?;
    let (what, way) = (c.name("what").or(c.name("what2")).map_or("", |what| what.as_str()), c.name("way").or(c.name("way2")).or(c.name("way3"))?.as_str());
    let by = crate::calc::as_digits(c.name("n").or(c.name("n2")).or(c.name("n3"))?.as_str()).parse::<u32>().ok().filter(|by| (1..=100).contains(by) && !OTHER.contains(&what))?;
    // ("Mach die Musik um acht leiser" is for eight o'clock.)
    if by % 5 != 0 && ![" prozent", " punkte", " stufen"].iter().any(|unit| s.contains(unit)) {
        return None;
    }
    if ["heller", "dunkler"].contains(&way) {
        return Some(format!("turn the brightness {} by {by}", if way == "heller" { "up" } else { "down" }));
    }
    let what = match what {
        "" | "lautstärke" | "es" | "ton" | "sound" | "laut" | "mal" => "the volume",
        "musik" => "the music",
        what => what,
    };
    Some(format!("turn {what} {} by {by}", if ["lauter", "hoch", "rauf", "höher"].contains(&way) { "up" } else { "down" }))
}

/// "Gib dem Timer noch zwei Minuten", "two more minutes on the pizza timer", "stell den Wecker eine halbe Stunde später": the one
/// that runs, longer or later. (A new timer began, or the alarm was set to ten.)
fn longer_or_later(s: &str) -> Option<String> {
    static TIMER: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:the|my|den|dem|meinen|meinem) (?P<name>\p{L}+ )?(?P<glued>\p{L}*)timer\b"));
    static MORE: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:more|extra|another|longer|noch|weitere|länger|mehr|drauf|dran|dazu)\b"));
    static LESS: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:shorter|less|kürzer|weniger)\b"));
    static VERB: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:give|add|put|tack|make|gib|gebe?|hänge?|packe?|lege?|tu|mache?|stelle?|setze?|noch|another)\b|\S+ more\b)"));
    static ALARM: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:stelle?|verschiebe?|schiebe?|lege?|setze?|mache?|set|push|put|make) (?:den|meinen|the|my) (?:wecker|alarm) (?:um |by )?(?P<by>.+?) (?:(?P<later>später|later|nach hinten)|früher|earlier|nach vorne?)$"));
    let whole = |said: &str| {
        let words: Vec<&str> = said.split(' ').collect();
        crate::listening_lock::span_in(&words).filter(|(_, all)| *all == (0..words.len())).map(|(by, _)| by.as_secs())
    };
    if !["timer", "wecker", "alarm"].iter().any(|one| s.contains(one)) {
        return None;
    }
    if let Some(c) = ALARM.captures(s) {
        return Some(format!("move my alarm {} minutes {}", whole(&c["by"])? / 60, if c.name("later").is_some() { "later" } else { "earlier" }));
    }
    let c = TIMER.captures(s)?;
    let less = LESS.is_match(s);
    // (The sleep timer is the music's, and none of those.)
    if !VERB.is_match(s) || !less && !MORE.is_match(s) || c.name("name").is_some_and(|name| name.as_str() == "sleep ") {
        return None;
    }
    let rest = s.replacen(&c[0], "timer", 1);
    let words: Vec<&str> = rest.split(' ').filter(|word| !["more", "extra", "another", "noch", "weitere"].contains(word)).collect();
    let (by, at) = crate::listening_lock::span_in(&words)?;
    // ("Stell den Timer noch mal auf fünf Minuten": anew.)
    if at.start > 0 && ["auf", "to", "for", "at"].contains(&words[at.start - 1]) {
        return None;
    }
    let name = c.name("name").map_or(String::new(), |name| name.as_str().to_string()) + &c["glued"];
    Some(format!("{} {} seconds {} the {}timer", if less { "take" } else { "add" }, by.as_secs(), if less { "off" } else { "to" }, if name.is_empty() || name.ends_with(' ') { name } else { format!("{name} ") }))
}

/// "Set the TV volume to fifteen", "Helligkeit auf dreißig Prozent", "switch to channel twelve", "nächster Sender": the words both
/// know, with the number in figures. (The TV's fifteen went to the PC.)
fn level_in_figures(s: &str) -> Option<String> {
    static TV: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:(?:set|put|turn|stelle?|mache?|drehe?) )?(?:the |my |den |die )?(?:(?:tv|television) (?:volume|sound)|(?:volume|sound) (?:of|on) (?:the )?(?:tv|television)|fernseher|(?:fernseh|fernseher)lautstärke|lautstärke (?:vom|am|des|auf dem) fernsehers?)",
            r"(?:(?: up| down)? (?:to|at|auf))? (?P<n>\S+(?:[ -]\S+)?)(?: percent| prozent)?$"
        ))
    });
    static BRIGHT: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:set|put|turn|stelle?|mache?) )?(?:the |die )?(?:screen |monitor )?(?:brightness|helligkeit|bildschirmhelligkeit)(?: up| down)? (?:to|at|auf) (?P<n>\p{L}\S*(?:[ -]\S+)?)(?: percent| prozent)?$"));
    static CHANNEL: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:switch|change|go|turn|put|put on|schalte?|mache?|geh|wechsle?)(?: it| mal)?(?: over)? (?:to |on |auf |zu |in )?)?(?:channel|programm|kanal|sender) (?P<n>\S+(?:[ -]\S+)?)(?: an| ein| um)?$"));
    static STEP: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:(?P<up>(?:go to the |switch to the )?next channel|channel up|(?:der |zum )?nächste[rn]? (?:sender|kanal)|nächstes programm|(?:sender|kanal|programm) (?:hoch|rauf|weiter))|(?:go to the )?previous channel|channel down|go back (?:a|one) channel|(?:der |zum )?(?:vorherige|letzte)[rn]? (?:sender|kanal)|(?:sender|kanal|programm) (?:runter|zurück))$")
    });
    if !["tv", "television", "fernseh", "brightness", "helligkeit", "channel", "programm", "kanal", "sender"].iter().any(|one| s.contains(one)) {
        return None;
    }
    let s = s.trim_end_matches(" percent").trim_end_matches(" prozent");
    let figure = |c: regex::Captures| crate::calc::as_digits(&c["n"]).parse::<u32>().ok();
    if let Some(c) = STEP.captures(s) {
        return Some(format!("TV channel {}", if c.name("up").is_some() { "up" } else { "down" }));
    }
    if let Some(n) = CHANNEL.captures(s).and_then(figure) {
        return Some(format!("channel {n} on the TV"));
    }
    if let Some(n) = BRIGHT.captures(s).and_then(figure).filter(|n| *n <= 100) {
        return Some(format!("set the brightness to {n} percent"));
    }
    // ("Turn the TV volume down 10": by so much.)
    static TV_BY: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:turn )?(?:the )?(?:tv|television) (?:volume |sound )?(?P<way>up|down) (?P<n>\S+)$"));
    if let Some((way, n)) = TV_BY.captures(s).and_then(|c| Some((c["way"].to_string(), figure(c)?))) {
        return Some(format!("turn the TV {way} by {n}"));
    }
    TV.captures(s).and_then(figure).filter(|n| *n <= 100).map(|n| format!("set the volume on the TV to {n}"))
}

/// "I'm out of coffee, put it on the shopping list", "Milch auf die Einkaufsliste", "add milk to the list, oh and eggs too".
fn on_the_list(s: &str) -> Option<String> {
    static NEEDS: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:(?:i|we)(?:m|re| am| are)? (?:almost )?(?:need|out of|running out of|running low on|low on|ran out of|have no) (?:some |more |any )?(?P<a>.+?) (?:so )?(?:put|add|write) (?:it|them|that|this|some)(?: down)?(?: (?:on|to|onto) (?:the|my|our) (?:shopping |grocery )?list)?",
            r"|(?:ich muss|wir müssen|ich brauche?|wir brauchen) (?:noch |unbedingt )*(?P<b>.+?)(?: kaufen| holen| besorgen| mitbringen)? (?:schreibe?|setze?|packe?|tu|notiere?) (?:das|es|sie|ihn|die) auf (?:die|den|meinen?|unsere) (?:einkaufs)?(?:liste|zettel))$"
        ))
    });
    static BARE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?P<what>.+?) (?:auf|on|onto) (?:die|den|the|my|meinen?) (?:einkaufsliste|einkaufszettel|shopping list|grocery list)$"));
    static ALSO: LazyLock<Regex> = LazyLock::new(|| re(r"^(?P<put>(?:add|put) .+?) (?P<list>(?:to|on) (?:the|my) (?:shopping |grocery )?list) (?:oh )?and (?:also )?(?:some )?(?P<more>.+?)(?: too| as well| also)$"));
    static AND_REMIND: LazyLock<Regex> = LazyLock::new(|| re(r"^(?P<put>(?:add|put) (?P<what>.+?) (?:to|on) (?:the|my) (?:shopping |grocery )?list) and remind me (?P<when>(?:at|in|on) .+|tomorrow.*|tonight.*)$"));
    if !["list", "zettel", " it", " them", " that", " some"].iter().any(|one| s.contains(one)) {
        return None;
    }
    if let Some(c) = NEEDS.captures(s) {
        return Some(format!("add {} to the shopping list", c.name("a").or(c.name("b"))?.as_str()));
    }
    if let Some(c) = ALSO.captures(s).filter(|c| !crate::typos::begins_an_order(&c["more"])) {
        return Some(format!("{} and {} {}", &c["put"], &c["more"], &c["list"]));
    }
    if let Some(c) = AND_REMIND.captures(s).filter(|c| ![" to ", " about ", " that "].iter().any(|what| c["when"].contains(what))) {
        return Some(format!("{} and remind me {} to buy {}", &c["put"], &c["when"], &c["what"]));
    }
    // (A question about the list, and what is to go from it.)
    const NO_THING: &str = "do does did are is am was were have has had can could will would should may what whats which who how where when why anything something nothing everything i we you he she they it this that there theres cross scratch strike tick \
        check look read see got any still not no steht stehen stand habt haben hab habe ist sind war waren wer wie wo gibt gibts ich wir du ihr er sie es fehlt fehlen kannst könntest streich streiche hak hake";
    BARE.captures(s).filter(|c| !crate::typos::begins_an_order(&c["what"]) && !c["what"].split(' ').any(|word| NO_THING.split_whitespace().any(|no| no == word))).map(|c| format!("add {} to the shopping list", &c["what"]))
}

/// "Dinner with Anna on Saturday at 7, put it in", "Zahnarzt am Montag um 10, trag das ein": an entry. (It pasted the clipboard.)
fn into_the_calendar(s: &str) -> Option<String> {
    static IN: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:(?:i|we)(?: have|ve)?(?: got)? (?:an? |the )?|(?:were|we are|im|i am) (?:writing|having|taking) (?:an? |the )?|theres (?:an? )?)?(?P<what>.+?) (?:so )?(?:put|add|write|enter) (?:it|that|this) (?:in|down|(?:in|into|to|on|down in) (?:my|the) (?:calendar|agenda|diary|schedule))$")
    });
    static EIN: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:(?:(?:ich|wir) (?:habe?n?|schreiben?) (?:eine[nrm]? |den |die |das )?)?(?P<a>.+?) (?:(?:trage?|schreibe?|setze?) (?:das|es|ihn|sie|den) (?:ein|in (?:den|meinen) kalender)|eintragen)",
            r"|(?:schreibe?|setze?|packe?) (?:den |die |das |eine[nrm]? )?(?P<b>.+?) in (?:den|meinen) kalender)$"
        ))
    });
    if ![" it ", " that ", " this ", "kalender", "eintragen", " ein"].iter().any(|one| s.contains(one)) {
        return None;
    }
    let fits = |what: &str| !crate::typos::begins_an_order(what) && (crate::reminders::says_when(&format!("remind me {what}")) || crate::pim::named_date(what, chrono::Local::now().date_naive()).is_some());
    if let Some(c) = IN.captures(s).filter(|c| fits(&c["what"])) {
        return Some(format!("add {} to my calendar", &c["what"]));
    }
    let c = EIN.captures(s)?;
    let what = c.name("a").or(c.name("b"))?.as_str();
    fits(what).then(|| format!("trag {what} ein"))
}

/// "Move the haircut an hour later", "push the meeting back an hour": by how much.
fn moved_by(s: &str) -> Option<String> {
    const BY: &str = r"(?:an|one|two|three|four|half an|\d{1,3}|ten|fifteen|twenty|thirty) (?:hours?|minutes?|days?|weeks?)";
    static SAID: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(r"^(?:move|push|shift|put) (?:the |my )?(?P<what>.+?) (?:(?:back (?:by )?(?P<a>{BY})|(?P<b>{BY}) (?:later|back))|(?:forward (?:by )?(?P<c>{BY})|(?P<d>{BY}) (?:earlier|forward)))$"))
    });
    let c = SAID.captures(s)?;
    let back = c.name("a").or(c.name("b"));
    let by = back.or(c.name("c")).or(c.name("d"))?.as_str();
    (!["alarm", "timer", "reminder", "window", "song", "video", "music", "it", "that"].iter().any(|own| c["what"].split(' ').any(|word| word == *own))).then(|| format!("move the {} {} by {by}", &c["what"], if back.is_some() { "back" } else { "forward" }))
}

/// "Max stummschalten", "Max ist zu laut", "Max entstummen": the friend in the call. (All of the PC went silent.)
fn friend_in_call(s: &str) -> Option<String> {
    static SAID: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:(?P<a>\S+?)(?: (?:in|im|auf) (?:discord|call))? (?:stumm ?schalten|muten)|(?P<b>\S+?)(?: (?:in|im|auf) (?:discord|call))? (?:entstummen|unmuten|laut ?schalten)|(?P<c>\S+) (?:is|ist) (?:way |much |viel |echt |so )*(?:too|zu) (?P<loud>loud|laut|quiet|leise))$")
    });
    const THINGS: &str = "discord spotify sonora musik music ton mikrofon mikro mic microphone pc computer alles everything youtube browser firefox chrome fernseher tv das es it that this ihn sie uns mich headset kopfhörer lautsprecher handy phone benachrichtigungen spiel game video steam alle jeder anruf call er she he they wir system windows teams zoom obs netflix twitch werbung klingel wecker alarm roblox minecraft radio stream film serie hund tür lüfter regen nachbar";
    if !["schalten", "muten", "stummen", "loud", "laut", "quiet", "leise"].iter().any(|one| s.ends_with(one)) {
        return None;
    }
    let c = SAID.captures(s)?;
    let name = c.name("a").or(c.name("b")).or(c.name("c"))?.as_str();
    // (Outside a call only the one whose name is a word for "as loud as it goes".)
    let of_a_call = name == "max" || crate::call_mode::in_call() || [" in discord ", " im call ", " in call "].iter().any(|there| s.contains(there));
    if !of_a_call || THINGS.split(' ').any(|thing| thing == name) || crate::whatsapp_client::person(name).is_none() || crate::audio_mixer::is_app_name(name) {
        return None;
    }
    Some(match c.name("loud").map(|loud| loud.as_str()) {
        Some("loud" | "laut") => format!("turn {name} down in Discord"),
        Some(_) => format!("turn {name} up in Discord"),
        None if c.name("a").is_some() => format!("mute {name} in Discord"),
        None => format!("unmute {name} in Discord"),
    })
}

fn in_other_words(s: &str) -> Option<String> {
    use chrono::Datelike;
    let days = days_in_a_row(s).or_else(|| weeks_ahead(s));
    if let Some(timed) = counted_from_an_hour(days.as_deref().unwrap_or(s)).or(days) {
        return Some(timed);
    }
    if let Some(amount) = [by_so_much, longer_or_later, level_in_figures, on_the_list, into_the_calendar, moved_by, friend_in_call].iter().find_map(|read| read(s)) {
        return Some(amount);
    }
    let today = chrono::Local::now().date_naive();
    let last_day = today.format("%m-%d").to_string() == "12-31";
    // ("Stop reading the news", "enough weather": he looked them up anew, and talked on.)
    static ENOUGH: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:stop|skip|pause|mute|silence|shut up about|enough(?: of)?|(?:thats|that is) enough(?: of)?|stopp?|genug(?: von)?|schluss mit|hör auf(?: mit)?)",
            r"(?: (?:reading|telling|talking|saying|giving)(?: me)?(?: about)?)?(?: (?:the|all|this|that|die|den|das|dem|der))* (?:news|headlines?|weather|forecast|nachrichten|neuigkeiten|schlagzeilen|wetter(?:bericht)?)",
            r"(?: (?:now|aloud|out loud|report|vorzulesen|vorlesen|jetzt))*$"
        ))
    });
    if ENOUGH.is_match(s) {
        return Some("stop talking".into());
    }
    static BEST_GAME: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:whats|what is|what was|which was|which is) my (?:(?:top|favou?rite|best) )?game of the year$|^was war mein (?:lieblings)?spiel des jahres$"));
    if BEST_GAME.is_match(s) {
        return Some(format!("what did i play most {}", crate::look_back::of_the_year(today)));
    }
    // (On the last day of the year they are the same.)
    if matches!(s, "count down to midnight" | "countdown to midnight" | "start the countdown to midnight" | "zähl bis mitternacht" | "zähl bis mitternacht runter" | "zähl bis mitternacht herunter") {
        return Some(if last_day { "count down to new year" } else { "set a timer until midnight" }.into());
    }
    if last_day && (matches!(s, "tell me when its new year" | "tell me when its the new year" | "let me know when its new year" | "sag mir wenn neujahr ist") || s == format!("tell me when its {}", today.year() + 1)) {
        return Some("tell me when its midnight".into());
    }
    // ("Remind me in March to renew my passport", "next month", "next year": on the first of it, and he says the day.)
    // ("Next year in March": in March of that year.)
    static NEXT_YEAR: LazyLock<Regex> = LazyLock::new(|| re(r"^(remind me|erinnere? mich) (?:next year|nächstes jahr) ((?:in|im) (?:january|february|march|april|may|june|july|august|september|october|november|december|januar|februar|märz|mai|juni|juli|oktober|dezember)) (.+)$"));
    if let Some(c) = NEXT_YEAR.captures(s) {
        return in_other_words(&format!("{} {} {} {}", &c[1], &c[2], today.year() + 1, &c[3]));
    }
    static FIRST: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(remind me|erinnere? mich) (?:(?:in|im) (january|february|march|april|may|june|july|august|september|october|november|december|januar|februar|märz|mai|juni|juli|oktober|dezember)(?: (?:(?:on|am) )?(?:the |den |dem )?(\d{1,2})(?:st|nd|rd|th|ten|sten)?)?(?P<of> 20[2-9]\d)?|(?:next|nächste[ns]?) (?:(?:month|monat)(?: (?:on|am) (?:the |den |dem )?(\d{1,2})(?:st|nd|rd|th|ten|sten)?)?|(year|jahr))) (.+)$")
    });
    // ("Next month on the 15th", "next year in June": a day of its own, for the rules that know it.)
    static DATED: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:(?:on|at|in|by|the|am|im|um|den|dem|gegen) )*(?:\d|(?:first|second|third|fourth|fifth|sixth|seventh|eighth|ninth|tenth|eleventh|twelfth|thirteenth|fourteenth|fifteenth|twentieth|thirtieth|last|ersten|zweiten|dritten|letzten",
            r"|january|february|march|april|may|june|july|august|september|october|november|december|januar|februar|märz|mai|juni|juli|oktober|dezember|spring|summer|autumn|winter|sommer|herbst|frühling",
            r"|monday|tuesday|wednesday|thursday|friday|saturday|sunday|montag|dienstag|mittwoch|donnerstag|freitag|samstag|sonntag)\b)"
        ))
    });
    if let Some(c) = FIRST.captures(s).filter(|c| !DATED.is_match(&c[7])) {
        let (day, year) = (c.get(3).or(c.get(5)).map_or("1", |day| day.as_str()), c.name("of").map_or("", |year| year.as_str()));
        let month = match (c.get(2), &c[1] == "remind me") {
            (Some(month), _) => month.as_str().to_string(),
            _ if c.get(6).is_some() => "january".into(),
            _ => today.checked_add_months(chrono::Months::new(1))?.format("%B").to_string().to_lowercase(),
        };
        return Some(if &c[1] == "remind me" { format!("remind me on {day} {month}{year} {}", &c[7]) } else { format!("erinnere mich am {day} {month}{year} {}", &c[7]) });
    }
    // ("To buy it": he doesn't say which.)
    static BUY: LazyLock<Regex> = LazyLock::new(|| re(r"^do (?:i|we) still need to buy (?:any |some |the |more )?(\S+(?: \S+)??)(?: today| tomorrow| tonight| this week)?$"));
    const WHICH: [&str; 11] = ["it", "that", "them", "this", "these", "those", "this one", "that one", "anything", "something", "everything"];
    if let Some(item) = BUY.captures(s).map(|c| c[1].to_string()).filter(|item| !WHICH.contains(&item.as_str())) {
        return Some(format!("is {item} on my shopping list"));
    }
    // ("In maths", "in a week", "in total": no game.)
    static HOURS: LazyLock<Regex> = LazyLock::new(|| re(r"^how many hours do i have in (.+)$"));
    const NONE: [&str; 9] = ["a ", "an ", "the ", "one ", "my ", "total", "this week", "this month", "this year"];
    if let Some(game) = HOURS.captures(s).map(|c| c[1].to_string()).filter(|game| crate::pim::subject_aliases(game).is_empty() && !NONE.iter().any(|no| game.starts_with(no))) {
        return Some(format!("how many hours did i play {game}"));
    }
    const GAME: &str = r"(?:the |my |this )?game";
    const SUBJECT: &str = r"(maths?|mathematics|german|english|french|spanish|latin|physics|chemistry|biology|history|geography|art|music|religion|ethics|politics|computer science|science)";
    const WISH: &str = r"(happy (?:new year|birthday|easter|holidays|anniversary)|merry christmas|good ?night|good (?:morning|luck)|get well soon)";
    const WUNSCH: &str = r"((?:frohes|gutes|schönes) neues(?: jahr)?|guten rutsch|alles gute(?: zum geburtstag)?|frohe (?:weihnachten|ostern)|gute (?:nacht|besserung)|guten morgen|viel (?:glück|spaß|erfolg))";
    // (What German strews in: "mach das mal eben kurz".)
    const MAL: &str = r"(?:(?:mal|bitte|kurz|eben|schnell|jetzt|gleich|doch|einfach|noch|gerade|grad|denn|eigentlich|hier|da) )*";
    const NIGHT: &str = r"(?:tonight|tomorrow(?: night)?|on (?:new years (?:eve|day)|thursday|friday|\d{1,2} \p{L}+))";
    const POWER: &str = r"(?:shut down|turn off|switch off|power off|lock|restart) (?:my |the )?(?:pc|computer)";
    const TIME: &str = r"(in \S+ (?:seconds|minutes?|hours?)|at \S+(?: (?:am|pm|oclock))?)";
    const STROM: &str = r"(?:fahre?|schalte?|sperre?|starte) (?:den |meinen )?(?:pc|rechner|computer)(?: \S+)?";
    const ZEIT: &str = r"(in \S+ (?:sekunden|minuten?|stunden?)|um \S+(?: uhr(?: \d+)?)?)";
    const KITCHEN: &str = r"pizza|pasta|noodles|eggs?|rice|tea|coffee|bread|cake|cookies|fries|chicken|meat|steak|soup|lasagne|potatoes|popcorn|oven|laundry|washing|dryer|dishwasher|break|nap|workout|homework|nudeln|eier|ei|tee|reis|kaffee|brot|kuchen|kekse|pommes|kartoffeln|suppe|ofen|wäsche|pause";
    const LONG: &str = r"(?:\d+|an?|half|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|fifteen|twenty|thirty|forty|fifty|sixty|ninety|eine?|zwei|drei|vier|fünf|sechs|sieben|acht|neun|zehn|elf|zwölf|fünfzehn|zwanzig|dreißig)\b.*(?:seconds?|minutes?|hours?|sekunden?|minuten?|stunden?)";
    // (What he shows, in words that all mean its window or its place on the desktop.)
    const VIEW: &str = r"(?:weather(?: forecast| report)?|forecast|news|timetable|radar)";
    const SHOWN: &str = r"(?:clock|(?:party )?lyrics|subtitles|calendar|mixer|visuali[sz]er)";
    const PC: &str = r"(?:pcs?|computers?|laptops?|desktop)";
    const SOUND: &str = r"(?:sounds?|audio|volume|speakers?)";
    const TV: &str = r"(?:tvs?|telly|television)";
    const PLAYED: &str = r"(?:music|songs?|sounds?|audio|volume|speakers|radio|video|track|playlist|wi ?fi|bluetooth|notifications|subtitles)";
    const DEED: &str = r"(?:lock|mute|unmute|close|quit|shut|restart|reboot|pause|stop|start|play|turn|switch|open|show|hide|put|set|dim|call|text|message|send|wake|read|launch|skip|resume|say|wish)";
    // (An order that waits: no bare "play", since "When the Clock Strikes Twelve" may be the song, and no message, whose words stay as they are said.)
    const LATER: &str = r"(?:(?:lock|mute|unmute|close|quit|shut|restart|reboot|pause|stop|start|turn|switch|open|show|hide|set|dim|call|wake|read|launch|skip|resume)\b.*?|play \S+.*?|put \S+ \S.*?)";
    const SOON: &str = r"(?:(?:lock|mute|unmute|close|quit|shut|restart|reboot|pause|stop|start|turn|switch|open|hide|dim|call|wake|launch|skip|resume)\b.*?|play (?:some |the |my )?music\b.*?|put (?:the |my )?\S+ \S.*?)";
    const COUNT: &str = r"(?:\d{1,3}|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|fifteen|twenty|twenty five|thirty|forty|forty five|fifty|sixty|ninety)";
    const HOUR: &str = r"(?:one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|\d{1,2}(?::\d\d)?)(?: oclock| ?[ap]m)?";
    const ONCE: &str = r"(?:the moment|the second|the minute|as soon as|once|when)";
    const STRIKES: &str = r"(?:it(?:s| is| turns| strikes| hits| gets)|the clock (?:strikes|hits|turns))";
    const VERY: &str = r"(?:(?:so|really|very|pretty|quite|way|far|kind of|kinda|a bit|a little|super|extremely|much) )";
    const COLOURED: &str = r"(?:red|dark|light|black and white|black gold|white gold|black|white|yellow|gold|golden|blue|green|purple|violet|pink|orange|gr[ae]y|mono|arc reactor|hot rod|gamma|vibranium|neon rose|ember|graphite|gunmetal|war machine|dusk|aurora|nebula|viper|stark gold)";
    // (Asked for every sentence: all of them in one go, and only the one that matches is made a pattern of its own.)
    static SAID: LazyLock<(regex::RegexSet, Vec<(String, OnceLock<Regex>, &str)>)> = LazyLock::new(|| {
        let rows = [
            (r"^(?:show|list|open)(?: me)? (?:the |my )?(?:gesture list|list of gestures)$".to_string(), "which gestures do I have"),
            (r"^(?:(?:open|show|start)(?: me)? )?(?:the |my )?gestures? (?:editor|page|window)$".into(), "which gestures do I have"),
            (r"^(?:the |my )?connections$".into(), "open my integrations"),
            // ("Remove the weather" brought a forecast, "stop showing the weather and the clock" too.)
            (format!(r"^(?:(?:dont|do not|never|stop) show(?:ing)?(?: me)?|remove|clear|dismiss|take (?:away|down)|put away|turn off|switch off|get rid of) (?:the |my |any )?({VIEW})((?: and (?:the |my )?(?:{VIEW}|{SHOWN}))*)(?: (?:card|window))?(?: (?:now|any ?more|away))?$"), "hide the $1$2"),
            (format!(r"^(?:(?:dont|do not|never|stop) show(?:ing)?(?: me)?|take (?:away|down)|put away|get rid of) (?:the |my |any )?({SHOWN})((?: and (?:the |my )?(?:{VIEW}|{SHOWN}))*)(?: (?:now|any ?more|away))?$"), "hide the $1$2"),
            (format!(r"^(?:take|put) (?:the |my )?({VIEW}|{SHOWN})((?: and (?:the |my )?(?:{VIEW}|{SHOWN}))*) (?:away|down)$"), "hide the $1$2"),
            (format!(r"^(?:dont|do not|never|stop) show(?:ing)?(?: me)? (?:the |my )?(.{{2,30}}?) on (?:the |my )?{TV}(?: (?:now|any ?more))?$"), "take the $1 off the TV"),
            (format!(r"^(?:turn off|switch off|clear) (?:the |my )?({VIEW}|{SHOWN}|widgets?|countdown|sign|picture) on (?:the |my )?{TV}$"), "take the $1 off the TV"),
            // ("Turn off the desktop clock" asked whether to shut the PC down.)
            (r"^(?:turn off|switch off|shut down|shut off|disable|take (?:away|down)|get rid of|put away|clear|hide|remove|close) (?:the |my |that )?(?:desktop|pc|computer|screen|wall|background) clock$".into(), "hide the clock"),
            (format!(r"^(?:turn off|switch off|shut off|disable) (?:the |my |that )?clock(?: (?:on|from) (?:the |my )?(?:{PC}|screen|wallpaper|background))?$"), "hide the clock"),
            (format!(r"^(?:hide|remove|take|clear) (?:the |my |that )?(?:(?:{PC}|screen) )?clock (?:on|from|off) (?:the |my )?(?:{PC}|screen|wallpaper|background)$"), "hide the clock"),
            (format!(r"^(?:turn|switch) (?:the |my |that )?(?:(?:{PC}|screen) )?clock off$"), "hide the clock"),
            (format!(r"^(?:turn on|switch on|enable|show|bring back) (?:the |my )?(?:{PC}|screen|wall|background) clock$|^(?:turn|switch) (?:the |my )?(?:{PC}|screen) clock (?:back )?on$"), "show the clock on the desktop"),
            (r"^(?:(?:mache?|schalte?|nimm|blende|tu) )?(?:die )?(?:(?:desktop|pc)[ -]?)?uhr(?: (?:auf|vom|am|von) (?:dem )?(?:desktop|schreibtisch|bildschirm|hintergrund|pc))? (?:aus|weg)$".into(), "hide the clock"),
            // ("The PC sound" is no PC to be shut down, and "off on the PC" no "on".)
            (format!(r"^(?:turn off|switch off|shut off|shut down|mute|silence|kill|disable) (?:the |my )?{PC} {SOUND}$|^(?:turn|switch) (?:the |my )?{PC} {SOUND} off$"), "mute the pc"),
            (format!(r"^(?:turn on|switch on|unmute|enable) (?:the |my )?{PC} {SOUND}$|^(?:turn|switch) (?:the |my )?{PC} {SOUND} (?:back )?on$"), "unmute the pc"),
            (r"^(?:mache?|schalte?|stelle?|drehe?) (?:den |die |das )?(?:pc|computer|laptop|rechner)[ -]?(?:ton|sound|lautsprecher|boxen) (?:aus|ab|stumm)$".into(), "mute the pc"),
            (r"^(?:mache?|schalte?|stelle?|drehe?) (?:den |die |das )?(?:pc|computer|laptop|rechner)[ -]?(?:ton|sound|lautsprecher|boxen) (?:wieder )?(?:an|ein)$".into(), "unmute the pc"),
            (format!(r"^((?:turn|switch|shut) (?:off|on|up|down)|stop|pause|resume|mute|unmute|skip) (the |my |this )?({PLAYED}) (?:on|at|from) (?:the |my |this )?{PC}$"), "$1 $2$3"),
            (format!(r"^(turn|switch) (the |my |this )?({PLAYED}) ((?:back )?on|off|up|down) (?:on|at) (?:the |my |this )?{PC}$"), "$1 $2$3 $4"),
            (format!(r"^(play(?: some)? music) (?:on|at) (?:the |my |this )?{PC}$"), "$1"),
            (r"^(mache?|schalte?|stelle?|drehe?) (die |den |das )?(musik|ton|lautstärke|sound|video|radio|wlan|bluetooth) (?:am|auf dem|auf meinem) (?:pc|computer|laptop|rechner|desktop) (aus|an|ab|leiser|lauter|runter|hoch|stumm)$".into(), "$1 $2$3 $4"),
            (r"^(?:turn|switch) off (?:the |my )?(?:pc|computer|laptop|desktop)s? (?:screens?|monitors?|displays?)$|^put (?:the |my )?(?:pc|computer|laptop) (?:screens?|monitors?|displays?) to sleep$|^(?:mache?|schalte?) (?:den |die )?(?:pc|computer|laptop)[ -]?(?:bildschirme?|monitore?) aus$".into(), "turn off the screen"),
            (r"^(?:turn|switch) on (?:the |my )?(?:pc|computer|laptop|desktop)s? (?:screens?|monitors?|displays?)$".into(), "turn on the screen"),
            (format!(r"^(?:turn|switch) off (?:the )?(?:{TV} {SOUND}|{SOUND} (?:on|of|from) (?:the |my )?{TV})$|^(?:(?:turn|switch) )?(?:the )?{TV} {SOUND} off$|^(?:turn|switch) the {SOUND} (?:off on (?:the |my )?{TV}|on (?:the |my )?{TV} off)$"), "mute the TV"),
            (format!(r"^(?:turn|switch) (?:back )?on (?:the )?(?:{TV} {SOUND}|{SOUND} (?:on|of|from) (?:the |my )?{TV})$|^(?:(?:turn|switch) )?(?:the )?{TV} {SOUND} (?:back )?on$"), "unmute the TV"),
            // (When, in words the clock's own rules lacked: "lock the PC the moment it's midnight" did it at once.)
            (format!(r"^({LATER}),? (?:{ONCE} {STRIKES} |(?:on|at) the stroke of |come )(midnight|noon)$"), "$1 at $2"),
            (format!(r"^(?:{ONCE} {STRIKES} |(?:on|at) the stroke of |come )(midnight|noon),? ({DEED}\b.*)$"), "at $1 $2"),
            (format!(r"^({LATER}) {ONCE} {STRIKES} ({HOUR})$"), "$1 at $2"),
            (format!(r"^{ONCE} {STRIKES} ({HOUR}) ({DEED}\b.*)$"), "at $1 $2"),
            (format!(r"^({LATER}) (?:when|once|as soon as) the new year (?:starts|begins|comes|arrives|is here)$"), "$1 at midnight"),
            (format!(r"^(?:when|once|as soon as) the new year (?:starts|begins|comes|arrives|is here) ({DEED}\b.*)$"), "at midnight $1"),
            // ("Remind me 5 to 10 minutes before the film": ten, and no five o'clock.)
            (r"^(remind me|erinnere? mich) (?:\d{1,2}|five|ten|fifteen|twenty|fünf|zehn|fünfzehn|zwanzig) (?:to|or|bis|oder) (\d{1,2}|ten|fifteen|twenty|thirty|zehn|fünfzehn|zwanzig|dreißig) ((?:minutes?|hours?|days?|minuten?|stunden?|tage) (?:before|after|vor|nach) .+)$".into(), "$1 $2 $3"),
            (r"^wake me(?: up)? (.+?) before my (?:next |usual |normal )?alarm(?: goes off| rings)?$".into(), "set my alarm $1 earlier next time"),
            (r"^(weckt? mich|wake me(?: up)?|stelle? .*wecker|set an alarm)(.*?) (?:am wochenende|(?:on|at|over) the weekend|this weekend)\b(.*)$".into(), "$1$2 on Saturday and on Sunday$3"),
            (r"^(?:(?:kannst|könntest) du )?mir (in .+?|um .+?) bescheid (?:sagen|geben)$".into(), "sag mir $1 bescheid"),
            (r"^(?:set )?(?:a )?timers? for (?:the )?(\S+)(?: for)? (\S+) minutes and (?:one )?for (?:the )?(\S+)(?: for)? (\S+)(?: minutes)?$".into(), "set a $1 timer for $2 minutes and a $3 timer for $4 minutes"),
            (r"^(?:stelle? )?(?:einen )?timer (?:auf |für |mit )?(\S+) minuten und (?:noch )?einen (?:auf |für |mit )(\S+)(?: minuten)?$".into(), "set a $1 minute timer and a $2 minute timer"),
            // (Amounts, things and wordings he took for something else, found by nine testers on 2027-01-01.)
            (r"^(?:spule? vor|vorspulen|skip forward)$".into(), "skip forward 10 seconds"),
            (r"^zurückspulen$".into(), "spul zurück"),
            (r"^(\S+ sekunden) vorspulen$".into(), "spul $1 vor"),
            (r"^(\S+ sekunden) zurückspulen$".into(), "spul $1 zurück"),
            (r"^(?:(?:mache?|spiele?) )?(?:(?:mal|etwas|ein bisschen) )*(?:leisen? )?regen(?:geräusche|rauschen|sound|klänge)?(?: an| ab)? (?:(?:ganz |etwas )?leise|(?:aber )?nicht (?:so|zu) laut)(?: an| ab)?$|^(?:mache?|spiele?) (?:(?:mal|etwas) )*leisen? regen(?:geräusche|rauschen|sound|klänge)?(?: an| ab)?$".into(), "play rain sounds quietly"),
            (r"^(?:play|put on|spiele?)(?: me| mir)? (?:a couple of|a few|some more|ein paar|\d{1,2}|two|three|four|five|six|ten|zwei|drei|vier|fünf|sechs|zehn) (?:songs?|tracks?|lieder|titel) (?:by|from|of|von) (.+)$".into(), "play some songs by $1"),
            (r"^(?:add|put|queue(?: up)?) (?:a couple of|a few|some|\d{1,2}|two|three|four|five|six|ten) (?:songs?|tracks?) (?:by|from|of) (.+?)(?: (?:to|in|into|on) (?:the |my )?queue)?$".into(), "add $1 to the queue"),
            (r"^(?:add|put|queue(?: up)?) (?:a couple of|a few|some|\d{1,2}|two|three|four|five|six|ten) (.+?) (?:songs?|tracks?)(?: (?:to|in|into|on) (?:the |my )?queue)?$".into(), "add $1 to the queue"),
            // (Not "Now and Then".)
            (r"^queue(?: up)? (\S{4,}.*?) (?:and )?then (.+)$".into(), "queue $1 and queue $2"),
            (r"^(?:mache?|schalte?) (?:mal )?(?:das )?radio (?:an|ein)$".into(), "turn on the radio"),
            (r"^(?:play|put on) (?:some |the |my )?music (?:in|for) (?:the )?(?:kitchen|living room|bedroom|bathroom|office|room|house|hall|garage)$|^(?:spiele?|mache?) (?:mal |etwas )?musik (?:in der|im|in dem) (?:küche|wohnzimmer|schlafzimmer|bad|badezimmer|büro|zimmer|garage|flur)(?: an| ab)?$".into(), "play music"),
            (r"^play the (?:song|track|one) before(?: this(?: one)?)?(?: not this one)?$".into(), "previous song"),
            (r"^mache? (?:mal )?youtube (?:wieder )?zu$".into(), "close YouTube"),
            (r"^mache? (?:mal )?(?:den|diesen) tab (?:wieder )?zu$|^close (?:the|this) tab (?:in|on|of) (?:\S+|the browser|my browser)$".into(), "close this tab"),
            (r"^mache? (?:mal )?(?:die )?party ?lyrics (?:wieder )?(?:zu|aus|weg)$".into(), "stop the party lyrics"),
            (r"^mache? (?:das|es) (?:mal |wieder )?aus$".into(), "turn it off"),
            (r"^mache? (?:das|es) (?:mal |wieder )?an$".into(), "turn it on"),
            (r"^(?:close|schlie(?:ß|ss)e?) (?:all |alle )?(?:the |die )?(?:other )?(?:windows?|everything|alles|fenster|programs|apps|programme)(?: zu)? (?:except|but|besides|apart from|other than|au(?:ß|ss)er|bis auf) (?:for )?(?:this|this window|the current one|the active one|diese[msn]?(?: fenster| hier)?|das hier)$".into(), "close everything except this one"),
            (r"^(open|start|launch|öffne|starte) (.+?) (?:but|aber) (mute|minimi[sz]e|hide|maximi[sz]e) (?:it|es|das)$".into(), "$1 $2 and $3 it"),
            (r"^(?:open|start|launch|show(?: me)?)(?: up)? (?:the |my |a )?(?:file (?:manager|explorer|browser)|files app)$|^öffne (?:den |mal )?(?:datei ?manager|datei ?explorer|dateibrowser)$".into(), "open the explorer"),
            (r"^(?:starte? (?:dich )?neu|neu ?starten)$".into(), "restart"),
            (r"^mache? (?:mal )?(?:den|die|das) (letzten? (?:download|screenshot|aufnahme|datei)) auf$".into(), "öffne den $1"),
            (r"^mache? (?:mal )?das letzte (?:bild|foto) auf$|^öffne das letzte (?:bild|foto)$".into(), "show me my pictures"),
            (r"^(?:kill|close|end|quit|force quit|stop) (?:the |that |this )?(?:frozen|stuck|hanging|hung|unresponsive|crashed) (?:program|programme|app|application|window|process|one|thing)$|^(?:beende|schlie(?:ß|ss)e?) (?:das |die )?(?:eingefrorene|hängende|abgestürzte) (?:programm|app|fenster|anwendung)$".into(), "which program is frozen"),
            (r"^(record (?:the |my |this )?(?:screen|window)) (?:and )?(?:then )?stop(?: it| recording)? (?:after|in) (.+)$".into(), "$1 for $2"),
            // ("Dark mode" alone is his own look.)
            (r"^(?:switch|change|go|turn)(?: over| back)? (?:to|into) dark ?mode$|^(?:wechsle?|schalte?|geh) (?:in den |auf |zum |den )?(?:dunkelmodus|dunklen modus)(?: an| ein| um)?$".into(), "turn on dark mode"),
            (r"^(?:switch|change|go|turn)(?: over| back)? (?:to|into) light ?mode$|^(?:wechsle?|schalte?|geh) (?:in den |auf |zum |den )?(?:hellmodus|hellen modus)(?: an| ein| um)?$".into(), "turn on light mode"),
            (r"^(in .+?) (?:den (?:pc|computer) )?sperren$".into(), "lock the PC $1"),
            (r"^(?:schicke?|lege?|versetze?) (?:den |meinen )?(?:pc|computer|rechner) (in (?:\S+ ){1,2}(?:minuten?|stunden?)|um \S+(?: uhr)?) (?:schlafen|in den (?:ruhezustand|schlafmodus|schlaf|standby))$".into(), "put the PC to sleep $1"),
            (r"^drop (\S+) a (?:quick )?(?:line|note) (?:that|saying|to say(?: that)?) (.+)$".into(), "text $1 that $2"),
            (r"^send (\S+(?: \S+)??) a (?:quick )?(message|text|whatsapp) (?:that|which) says (.+)$".into(), "send $1 a $2 saying $3"),
            (r"^(?:gibts|gibt es|hab ich|habe ich|sind) (?:was |irgendwelche )?neue[sn]? (?:discord|whatsapp) nachrichten(?: da)?$".into(), "habe ich neue nachrichten"),
            (r"^(?:do i have|are there) (?:any )?(?:new )?(?:discord|whatsapp) messages$".into(), "do i have new messages"),
            (r"^weckt? mich(?: (?P<a>.+?))? (?:mit|per) (?:einem )?anruf(?: (?P<b>.+))?$".into(), "ruf mich $a$b an"),
            (r"^wake me(?: up)?(?: (?P<a>.+?))? (?:with|by) (?:an? )?(?:phone )?call(?: (?P<b>.+))?$".into(), "call me $a$b"),
            (r"^rufe? (?:(?:mal|eben|kurz|schnell|doch|einfach|jetzt) )+(?:bei )?(.+?)(?: (?:mal|eben|kurz|schnell))* an$|^rufe? bei (.+?)(?: (?:mal|eben|kurz|schnell))* an$".into(), "ruf $1$2 an"),
            (r"^mache? mich (?:wieder )?(?:laut|hörbar)$|^entstumme? mich$|^(?:hebe?|nimm) (?:die |meine )?stummschaltung (?:auf|weg|raus)$|^(?:take|get|bring) (?:me|my (?:mic|microphone|mike)) off mute$".into(), "unmute me"),
            (r"^(?:mache?|stelle?|schalte?) mich (?:mal )?stumm$|^stumme? mich(?: mal)?$".into(), "mute me"),
            (r"^(?:tell|text|message) ((?:my )?(?:mom|mum|mama|mommy|mummy|grandma|granny|oma|aunt|sister|girlfriend|wife)) (?:that )?i (love|miss) her( so much| very much| a lot| too)?$".into(), "text $1 I $2 you$3"),
            (r"^(?:tell|text|message) ((?:my )?(?:dad|daddy|papa|grandpa|opa|uncle|brother|boyfriend|husband)) (?:that )?i (love|miss) him( so much| very much| a lot| too)?$".into(), "text $1 I $2 you$3"),
            (r"^(?:sage?|schreibe?) ((?:meinem? |meiner )?(?:mama|oma|mutter|schwester|freundin|papa|opa|vater|bruder|freund)) dass ich (?:sie|ihn) lieb ?habe?$".into(), "schreib $1 ich hab dich lieb"),
            (r"^(?:sage?|schreibe?) ((?:meinem? |meiner )?(?:mama|oma|mutter|schwester|freundin|papa|opa|vater|bruder|freund)) dass ich (?:sie|ihn) (liebe|vermisse)$".into(), "schreib $1 ich $2 dich"),
            (r"^(text|message|call|ring) (\S+) when i (?:get|come|am|arrive|im) (?:back )?(home|back|there)$".into(), "remind me to $1 $2 when i get $3"),
            (format!(r"^(?:text|message|write|send) (\S+) ((?:tomorrow|tonight|on \w+day) at \S+(?: [ap]m| oclock)?) ({WISH}|(?:that|saying) .+)$"), "$2 text $1 $3"),
            (r"^(i .+?) (?:so )?(?:tick|check|cross) it off$".into(), "$1"),
            (format!(r"^(?:cross|tick|check|mark) off (?:the |my )?{SUBJECT} homework$|^(?:cross|tick|check|mark) (?:the |my )?{SUBJECT} homework off$|^(?:im |i am )?done with (?:the |my )?{SUBJECT} homework$|^(?:my |the )?{SUBJECT} homework is (?:done|finished)$"), "i finished the $1$2$3$4 homework"),
            (r"^(?:hake?|streiche?) (?:die |meine )?(.+?) ?hausaufgaben? ab$|^(?:ich )?(?:habe?|bin) (?:die |meine |mit den |mit der )?(.+?) ?hausaufgaben? (?:fertig|gemacht|erledigt)$|^(?:die |meine )(.+?) ?hausaufgaben? (?:sind |ist )?(?:fertig|gemacht|erledigt)$|^(mathe|deutsch|englisch|bio|physik|chemie|geschichte|französisch|latein|spanisch|erdkunde|religion|ethik|informatik|politik) (?:habe? ich |ist )(?:fertig|gemacht|erledigt)$".into(), "$1$2$3$4 hausaufgaben sind fertig"),
            (r"^(\S+) (?:gave|brought) back (?:the|my) (.+)$".into(), "$1 gave me the $2 back"),

            (r"^ich habe? (\S+) (?:das|den|die|sein|ihr|seinen|ihren|seine|ihre) (.+?) (?:zurückgegeben|wiedergegeben|zurückgebracht)$".into(), "i gave the $2 back to $1"),
            (r"^ich habe? (\S+) (?:mein|meinen|meine) (.+?) (?:geliehen|ausgeliehen|verliehen|geborgt)$".into(), "i lent $1 my $2"),
            (r"^(?:take|put) the (.+?) widget off (?:the|my) (?:screen|desktop)$|^(?:take|put|remove) the (weather|clock|calendar|music|news|cpu) (?:off|from) (?:the|my) (?:screen|desktop)$|^(?:mache?|nimm) (?:das |die |den )?(wetter|uhr|musik|kalender|nachrichten|timer|cpu|pc)[ -]?(?:widget|anzeige) (?:wieder )?weg$|^(wetter|uhr|musik|kalender|nachrichten|cpu|pc)[ -]?(?:widget|anzeige) weg$".into(), "remove the $1$2$3$4 widget"),
            (r"^(?:remove|delete|drop) the (.+?) from (?:the |my )?(.+?) widget$".into(), "take the $1 off the $2 widget"),
            (r"^(?:(?:die|das|den|der|the|my) )?(wetter|weather|nachrichten|news|erde|earth|schach|chess|fotos|photos|kalender|calendar|stundenplan|timetable) (?:auf den fernseher|aufs? den tv|on (?:the )?tv)$".into(), "put the $1 on the TV"),
            (r"^(?:(?:die|das|den|der|the|my) )?(wetter|weather|nachrichten|news|erde|earth|kalender|calendar|stundenplan|timetable) (?:aufs|auf das|auf mein|on my) (?:handy|telefon|iphone|phone)$".into(), "put the $1 on my phone"),
            (r"^(play (?:the |my )?music on (?:the )?tv) instead$".into(), "$1"),
            (r"^zeige? (?:mir )?(?:mal )?den (?:gäste ?code|code für die gäste)$|^open (?:the |a )?party for (?:my |the )?guests$".into(), "show the guest code"),
            (r"^close (?:the )?party for (?:my |the )?guests$|^(?:no )?more (?:song )?wishes$|^keine (?:lieder|song)?wünsche mehr$|^(?:kick|throw) (?:the |my |all )?guests out$|^(?:schmei(?:ß|ss)|wirf) (?:die |alle )?gäste raus$".into(), "no more wishes"),
            (r"^wake me(?: up)? with the tv (at .+)$|^wake me(?: up)? (at .+) with the tv$".into(), "wake me $1$2 and turn on the TV $1$2"),
            // ("Schnell" goes with the little words.)
            (r"^(?:spriche?|rede?) nicht so(?: schnell)?$".into(), "sprich langsamer"),
            (r"^(?:spriche?|rede?) nicht so langsam$".into(), "sprich schneller"),
            (r"^((?:will|is) it (?:be |going to be |gonna be )?(?:warm|cold|hot|cool|dry|nice|sunny|windy)) enough (?:for|to) .+?( (?:on \w+day|tomorrow|today|tonight|this weekend|next week))?$".into(), "$1$2"),
            (r"^(?:if|when) (?:its|it is) (\d{1,2}(?::\d\d)?) ?([ap]m) (.+)$".into(), "when its $1 $2 $3"),
            (r"^wenn es hier (\d{1,2}:\d\d)(?: uhr)? ist (?:wie spät|wie viel uhr) ist es (?:dann )?(in .+)$".into(), "when its $1 here what time is it $2"),
            (r"^wenn es hier (\d{1,2})(?: uhr)? ist (?:wie spät|wie viel uhr) ist es (?:dann )?(in .+)$".into(), "when its $1:00 here what time is it $2"),
            (r"^wenn es (in .+?) (\d{1,2}:\d\d)(?: uhr)? ist (?:wie spät|wie viel uhr) ist es (?:dann )?hier$".into(), "when its $2 $1 what time is it here"),
            (r"^wenn es (in .+?) (\d{1,2})(?: uhr)? ist (?:wie spät|wie viel uhr) ist es (?:dann )?hier$".into(), "when its $2:00 $1 what time is it here"),

            (r"^how late is it (?:now |right now )?in (.+?)(?: right now| now)?$".into(), "what time is it in $1"),
            (r"^(?:turn|set|put|crank) (?:up |down )?(?:the )?heat(?:ing|er)?(?: up| down)? to (\S+)(?: degrees?| celsius)*$|^(?:drehe?|mache?) (?:mal )?(?:die )?heizung (?:hoch |runter )?auf (\S+)(?: grad)?$".into(), "set the thermostat to $1$2 degrees"),
            (r"^google (?:it|this)$".into(), "look it up"),
            // (He posts nothing in Discord himself: the clip lies ready to be pasted there.)
            (r"^(clip (?:that|this|it)) and (?:send|post|share|put) (?:it|that) (?:to|on|in|into) (?:the |my |our )?discord(?: chat| server| channel)?$".into(), "$1 for discord"),
            (r"^(?:send|post|share|upload) (?:my|the) (?:last |latest |newest )?clip (?:to|on|in|into) (?:the |my |our )?discord(?: chat| server| channel)?$".into(), "make the clip small enough for discord"),
            // (The mouse and the notifications, as one complains of them: `pc_settings`.)
            (r"^(?:my|the) (?:mouse|cursor|pointer) is (?:way |much |far )?(?:too|so|very|really) (?:slow|sluggish)$|^(?:meine|die) maus ist (?:viel )?(?:zu|so|sehr) langsam$".into(), "make my mouse faster"),
            (r"^(?:my|the) (?:mouse|cursor|pointer) is (?:way |much |far )?(?:too|so|very|really) (?:fast|quick|sensitive)$|^(?:meine|die) maus ist (?:viel )?(?:(?:zu|so|sehr) (?:schnell|empfindlich)|zu)$".into(), "make my mouse slower"),
            (r"^(?:the )?scrolling is (?:way |much )?(?:too|so|very) slow$|^das scrollen ist (?:viel )?(?:zu|so) langsam$".into(), "make the mouse wheel faster"),
            (r"^(?:the )?scrolling is (?:way |much )?(?:too|so|very) (?:fast|quick)$|^das scrollen ist (?:viel )?zu(?: schnell)?$".into(), "make the mouse wheel slower"),
            (r"^(?:my|the) (?:mouse pointer|mouse cursor|cursor|pointer) is (?:way |much )?(?:too|so|very|really) (?:small|tiny)$|^(?:der|mein) mauszeiger ist (?:viel )?(?:zu|so|sehr) klein$|^i can(?:t|not) see (?:my|the) (?:mouse|mouse pointer|pointer|cursor) make it bigger$".into(), "make the mouse pointer bigger"),
            (r"^(?:my|the) (?:mouse pointer|mouse cursor|cursor|pointer) is (?:way |much )?(?:too|so|very|really) (?:big|large|huge)$|^(?:der|mein) mauszeiger ist (?:viel )?(?:zu|so|sehr) groß$".into(), "make the mouse pointer smaller"),
            (r"^scroll (faster|slower)$".into(), "make the mouse wheel $1"),
            (r"^(?:move|put|show|display|pin|place)(?: me)? (?:(?:the|my|desktop) )*notifications (?:to|in|at|on|into) (?:the )?(top|bottom|upper|lower) (left|right|middle|center|centre)(?: corner)?(?: of (?:the|my) screen)?$".into(), "notifications position $1 $2"),
            (r"^(?:zeige?|schiebe?|setze?|lege?|verschiebe?|mache?) (?:mir )?(?:(?:die|meine) )?(?:benachrichtigungen|mitteilungen) (?:nach )?(oben|unten) (links|rechts|in die mitte|in der mitte)(?: an| hin)?$".into(), "benachrichtigungen $1 $2"),
            // (More that nine testers said on 2027-01-01: questions about what runs, and orders with a little word in them.)
            (r"^(?:wann (?:ist|klingelt|endet) der (?:(\S+) ?)??timer(?: fertig| zu ende| vorbei)?|ist der (?:(\S+) ?)??timer (?:schon |bald )?(?:abgelaufen|fertig|vorbei)|wie viel zeit (?:ist|bleibt|hat) (?:noch )?(?:auf dem|der) (?:(\S+) ?)??timer(?: noch)?|did (?:my|the) (?:(\S+) )?timer go off|is (?:my|the) (?:(\S+) )?timer (?:still running|done|finished))$".into(), "how much time is left on the $1$2$3$4$5 timer"),
            (r"^(?:habe? ich (?:schon |gerade )?einen timer gestellt|hast du (?:schon |gerade )?einen timer gestellt|did (?:i|you) (?:already |just )?set a timer(?: already)?|how much time is left on my timers)$".into(), "how much time is left on the timer"),
            (r"^how (?:(?:long|much time)(?: is| are)? left|much longer) (?:on|for) the (pasta|eggs?|pizza|rice|oven|cake|noodles|potatoes|tea|laundry)$".into(), "how much time is left on the $1 timer"),
            (r"^wie (?:lange|viel zeit) (?:noch (?:für |haben |hat |brauchen |braucht )?|(?:haben|hat|brauchen|braucht) noch )(?:die |der |das |den )?(nudeln|eier|ei|pizza|reis|kuchen|kartoffeln|tee|wäsche)(?: noch)?$".into(), "how much time is left on the $1 timer"),
            (r"^(?:stop|end|kill) (?:the |my )?(egg|pasta|pizza|oven|rice|tea|cake|laundry|noodle|potato)s? timer$".into(), "cancel the $1 timer"),
            (r"^(?:brich|breche|stopp|stoppe|beende) (?:den |meinen )?(\p{L}+?)timer(?: ab)?$".into(), "cancel the $1 timer"),
            (r"^(?:den |meinen |the |my )?(?:(\S+?) ?)??timer (?:um |by )?(.+ (?:minuten?|sekunden?|stunden?|minutes?|seconds?|hours?)) (?:verlängern|länger|longer)$".into(), "make the $1 timer $2 longer"),
            (r"^(?:hast du|habe? ich) (?:den|meinen|einen) wecker (?:schon )?gestellt$|^wann (?:weckst du|werde ich|klingelst du) ?(?:mich)?(?: geweckt| morgen| wecken)?$|^when (?:will|do|are) you (?:going to )?wak(?:e|ing) me(?: up)?$".into(), "what alarms do i have"),
            (r"^what did i (?:ask|tell) you to remind me (?:about|of)$|^(?:wann|woran) (?:erinnerst du|wirst du) mich (?:an .+|erinnern|noch)$|^when will you remind me(?: about .+| of .+)?$".into(), "what reminders do i have"),
            (r"^wie hie(?:ß|ss) (?:das|dieses) (?:lied|song|stück)(?: (?:gerade|eben|von eben))?$".into(), "whats playing"),
            (r"^(?:this song|that song|this|it) (?:sucks|is (?:awful|terrible|boring|bad)|stinks) (?:so )?(?:play something else|put on something else|skip it|next)$|^(?:dieses lied|das lied|der song|dieser song) (?:nervt|ist (?:doof|blöd|schlecht|langweilig|furchtbar))(?: mich)?$|^nicht schon wieder (?:das|dieses) (?:lied|song)$".into(), "next song"),
            (r"^(?:skip this(?: song)? and )?play something with (?:more )?(?:energy|power|drive)$".into(), "play something energetic"),
            (r"^(?:turn|switch) off the music (?:completely|entirely|altogether)$|^(?:turn|switch) the music (?:completely|entirely) off$|^(?:the )?music (?:should|has to) be off$|^(?:die )?musik (?:komplett|ganz) aus$".into(), "turn off the music"),
            (r"^wann habe? ich (morgen|heute|am \w+tag) (?:schule|die erste stunde|unterricht)$".into(), "wann beginnt $1 die schule"),
            (r"^(fahre?|schalte?|mache?) (?:den |meinen )?(pc|computer|rechner) (runter|herunter|aus) (in (?:\S+ ){1,3}(?:minuten?|stunden?|sekunden?)|um (?:\d{1,2}(?::\d\d)?|eins|zwei|drei|vier|fünf|sechs|sieben|acht|neun|zehn|elf|zwölf|halb \S+)(?: uhr)?)$".into(), "$1 den $2 $4 $3"),
            (r"^i (?:have|need|want) to (?:go to bed|be in bed|sleep) (?:at|by) ((?:seven|eight|nine|ten|eleven|[789]|10|11)(?::\d\d)?)(?: tonight)?$".into(), "i have to go to bed at $1 pm"),
            (r"^(?:turn|switch) off the heating$|^(?:turn|switch) the heating off$|^(?:mache?|schalte?) die heizung aus$".into(), "turn off the thermostat"),
            (r"^was habe? ich (morgen|heute|übermorgen|am \w+tag) (?:so|alles|vor)$".into(), "habe ich $1 termine"),
            (r"^was hab ich (morgen|heute|übermorgen|am \w+tag)$".into(), "was habe ich $1"),
            (r"^when (?:do i (?:finish|get out)|am i (?:done|finished) (?:with school|at school)|can i go home)(?: today)?$".into(), "when is school over today"),
            (r"^ich bin (?:fertig mit (?:den|meinen) hausaufgaben|mit (?:den|meinen) hausaufgaben fertig)$".into(), "i finished my homework"),
            (r"^my (.+?) (test|exam|presentation|quiz) is (on (?:the )?\S+(?: of \S+)?|tomorrow|next \w+day)$".into(), "ive got a $1 $2 $3"),
            (r"^trage? ein dass ich ((?:am )?(?:(?:mon|diens|donners|frei|sams|sonn)tag|mittwoch|morgen|übermorgen)\b.+?) habe?$".into(), "trag $1 ein"),
            (r"^(meine augen (?:tun|brennen)(?: schon)? (?:weh|so)?|meine augen brennen)$".into(), "es ist zu hell"),
            (r"^du (?:redest|sprichst) (?:viel |so |etwas )?zu(?: schnell)?$".into(), "sprich langsamer"),
            (r"^what did you (?:say|tell me) about (.+)$".into(), "what did we say about $1"),
            (r"^(?:could you )?read me the news while .+$".into(), "read me the news"),
            (r"^(.+?)(?:s| is| are) too (loud|quiet) (?:so )?(?:can you |could you )?turn it (?:down|up)$".into(), "$1 is too $2"),
            (r"^set an? (\S+) timer for (\S+) minutes and an? (\S+) timer for (\S+)$".into(), "set a $1 timer for $2 minutes and a $3 timer for $4 minutes"),
            (r"^(?:stelle? )?(?:einen )?timer für (?:die |den |das )?(\S+) (?:auf |für )?(\S+) minuten und (?:einen )?für (?:die |den |das )?(\S+) (?:auf |für )?(\S+)(?: minuten)?$".into(), "set a $1 timer for $2 minutes and a $3 timer for $4 minutes"),
            (r"^stelle? (?:einen )?(\S+?)timer (?:auf|für) (\S+) minuten und (?:einen )?(\S+?)timer (?:auf|für) (\S+)(?: minuten)?$".into(), "set a $1 timer for $2 minutes and a $3 timer for $4 minutes"),
            (r"^(take a screenshot|(?:put|add) .+ (?:on|to) (?:the|my) (?:shopping |grocery )?list|turn (?:off|on) the lights?|turn the lights? (?:off|on)|lights? (?:off|on)) again$".into(), "$1"),
            (r"^(?:mache? )?(?:nochmal|noch mal|noch) (?:einen? )?screenshot$".into(), "take a screenshot"),
            (r"^((?:take|make) (?:a|another) (?:screenshot|picture of (?:this window|my screen|the screen))(?: of .+?)?)(?: and copy (?:it|that)| and put (?:it|that) (?:in|into|on) (?:the |my )?clipboard| (?:to|into|in) (?:the |my )?clipboard)$".into(), "$1 and copy the screenshot"),
            (r"^screenshot (?:to|into|in) (?:the |my )?clipboard$".into(), "take a screenshot and copy the screenshot"),
            (r"^add (\S+) more minutes$".into(), "add $1 minutes to the timer"), (r"^give me (\S+) more minutes$".into(), "$1 more minutes"),
            (r"^(text|tell|message) (mom|mum|mama|dad|papa|grandma|grandpa) (that .+?) and (mom|mum|mama|dad|papa|grandma|grandpa) too$".into(), "$1 $2 and $4 $3"),
            (r"^(add|put) (.+?) (to|on) (the|my) (shopping |grocery )?list not .+$".into(), "$1 $2 $3 $4 ${5}list"),
            (r"^(?:pause|stop) (?:only|just) the video$|^(?:pause|stop) the video (?:only|(?:but|and) (?:not|keep|leave) the music(?: on| playing| running)?)$".into(), "pause YouTube"),
            (r"^(?:(?:install|do|run) (?:the |all |any )*updates?|update(?: (?:everything|the pc|my pc|the computer|my computer|the system|windows))?) (?:and |then |and then )(?:shut ?down|restart|reboot|turn off|power off)(?: (?:the |my )?(?:pc|computer))?$|^update (?:everything|the pc|my pc|the computer|my computer) (?:and |then |and then )(?:shut|turn) (?:the |my )?(?:pc|computer) (?:down|off)$".into(), "update my computer and keep the PC on for the updates"),
            (r"^ich habe? (am \w+tag|morgen|übermorgen)( um \S+(?: uhr)?(?: \d\d)?)? (friseur|zahnarzt|arzt|tierarzt|training|fußball|fußballtraining|fahrstunde|nachhilfe|physiotherapie|klavier|gitarre|probe|besprechung)$".into(), "ich habe $1$2 einen termin $3"),
            (r"^wake me(?: up)? (.+?) after my (?:next |usual |normal )?alarm(?: goes off| rings)?$".into(), "set my alarm $1 later next time"),
            // ("Can you not …" is a "don't".)
            (r"^(?:(?:can|could|would) (?:you|we) )?(?:please )?not ((?:shut|turn|switch|restart|reboot|lock|close|open|play|pause|stop|mute|unmute|start|delete|cancel|skip|touch|change|move|read|send|call|wake|put|set|clean|clear|remind|interrupt)\b.+)$".into(), "dont $1"),
            (r"^remind me (?:in a (?:little )?(?:while|bit|moment)|later(?: on)? today|later on|at some point|some ?time(?: today| later)?) (to|about|that) (.+)$".into(), "remind me later $1 $2"),
            (r"^remind me (to|about) (.+?) (?:in a (?:little )?(?:while|bit|moment)|later(?: on)? today|at some point|some ?time(?: today| later)?)$".into(), "remind me later $1 $2"),
            (r"^(?:wake me(?: up)? (?:tomorrow (?:morning|early)|early tomorrow(?: morning)?|(?:early )?in the morning|early)|tomorrow(?: morning)? (?:wake me(?: up)?|set an alarm)|set an alarm (?:for )?(?:tomorrow(?: morning)?|the morning))$".into(), "wake me tomorrow"),
            (r"^skip (?:my alarm tomorrow|tomorrows alarm|the alarm tomorrow)$".into(), "no alarm tomorrow"),
            (r"^(cancel|delete|remove) ((?:the|my|all|all my|all the) reminders?) (?:on )?(tomorrow|today|tonight|(?:mon|tues|wednes|thurs|fri|satur|sun)day)$".into(), "$1 $2 for $3"),
            (r"^(?:lass uns|können wir|wollen wir) (?:mal |ein bisschen |etwas )?musik hören$".into(), "spiel musik"),
            (r"^(?:forget|never ?mind|scrap|drop) (?:the|my) (alarm|reminders?)$".into(), "cancel the $1"),
            (r"^(cancel|delete|remove|clear|forget|dismiss) ((?:the|my|that) reminder) at (.{1,24})$".into(), "$1 $2 for $3"),
            (format!(r"^({SOON}|lights off|(?:everything|music|tv) off) in (five|ten|fifteen|twenty|twenty five|thirty|forty|forty five|sixty|ninety|\d{{2}})$"), "$1 in $2 minutes"),
            (format!(r"^(?:set|start) (?:me )?an? ({COUNT}) and an? ({COUNT}) (second|minute|hour)s? timer$"), "set a timer for $1 and $2 ${3}s"),
            (format!(r"^(?:set|start) (?:me )?an? ({COUNT}) (second|minute|hour)s? and an? ({COUNT}) (second|minute|hour)s? timer$"), "set a timer for $1 ${2}s and set a timer for $3 ${4}s"),
            // ("Cancel the seven o'clock alarm and set one for eight": two orders, the second with its noun.)
            (r"^((?:cancel|delete|remove|disable|dismiss|turn off|switch off|get rid of) .*?\balarms?\b.*?),? (?:and|then|and then) (?:set|make|add|create) (?:me )?(?:one|another(?: one| alarm)?|a new (?:one|alarm)|it)(?: again)? ((?:for|at) .+)$".into(), "$1 and set an alarm $2"),
            (r"^((?:lösche?|entferne?|schalte?|mache?) .*?\bwecker\b.*?),? (?:und|dann|und dann) (?:stelle?|mache?|setze?) (?:mir )?(?:einen|ihn)(?: neuen| anderen)? ((?:um|auf|für) .+)$".into(), "$1 und stell einen wecker $2"),
            (r"^(?:set|start) (?:me )?(an? \w+ timer for \w+ minutes?) and (an? \w+ timer for \w+)(?: minutes?)?$".into(), "set $1 and set $2 minutes"),
            // (What runs, asked in other words.)
            (r"^how (?:much|many) (?:longer|more(?: time| minutes)?)(?: (?:is|are))?(?: left)?(?: (?:on|for|does) (?:the|my) timer)(?: (?:have|has|got))?(?: left)?$|^how long(?: is)? left on (?:the|my) timer$|^(?:whens|when is|is|when will) (?:the|my) timer (?:up|done|over|finished|ready|be done|be over|be up|go off)$|^(?:did i set|have i got) (?:a|any) timers?(?: running)?$|^(?:remind me )?what my timers are$".into(), "how much time is left on the timer"),
            (r"^how (?:long|much longer) (?:until|till) the alarm(?: goes off| rings)?$|^when(?: is|s| does| will) (?:the|my) alarm (?:going off|go off|ring)$".into(), "how long until my alarm goes off"),
            (r"^(?:remind me )?what my reminders are$".into(), "what are my reminders"),
            (r"^how much longer (?:is it )?(?:until|till|to) (?:it is |its )?midnight$|^how long (?:is it )?(?:till|til|to) midnight$".into(), "how long until midnight"),
            (r"^am i on mute$".into(), "am I muted"),
            // ("Remind me what my alarm at seven is for" is a question, and set another one.)
            (r"^remind me (what|why|who|where|which|how) ((?:[a-su-z]\S*|t[a-np-z]\S*|to\S+) .+)$".into(), "$1 $2"),
            (r"^(?:whats|what is) (?:showing|shown|running|up) on (?:the |my )?(?:tv|telly|television)$".into(), "what's playing on the TV"),
            // (Too loud, too quiet, too dark: without the "too".)
            (format!(r"^(?:(?:the|this|my) )?(music|tv|game|discord|spotify|video) is {VERY}*(loud|quiet)$"), "the $1 is too $2"),
            (format!(r"^this (?:song|track) is (?:too |way too )?{VERY}*loud$"), "the music is too loud"),
            (format!(r"^(?:(?:the|my) )?(?:volume|sound) is {VERY}*(?:too )?(?:high|loud)$"), "turn the volume down"),
            (format!(r"^(?:(?:the|my) )?(?:volume|sound) is {VERY}*(?:too )?(?:low|quiet|silent)$"), "turn the volume up"),
            (format!(r"^(?:the|this|my) (?:music|song|track) is {VERY}*(?:low|silent)$"), "turn the music up"),
            (format!(r"^its {VERY}+loud(?: in here| in my headphones| here| right now)?$|^its (?:way )?too loud (?:in here|in my headphones|here|right now)$"), "it's too loud"),
            (format!(r"^its {VERY}+quiet(?: in here| in my headphones| here| right now)?$|^its (?:way )?too quiet (?:in here|in my headphones|here|right now)$"), "it's too quiet"),
            (format!(r"^(?:the |my )?(?:screens?|monitors?|display|brightness) (?:is|are) {VERY}*(?:too )?(?:dim|dark|low)$|^its not bright enough$"), "make the screen brighter"),
            (format!(r"^(?:the |my )?(?:screens?|monitors?|display|brightness) (?:is|are) {VERY}*(?:too )?(?:bright|high)$"), "make the screen darker"),
            (r"^(?:my )?(?:mum|mom|dad|mother|father|sister|brother|neighbou?rs?|wife|husband|mama|papa) says? (?:that )?(?:to )?(turn (?:it|the music) (?:down|up|off)|its too loud)$".into(), "$1"),
            (r"^the (?:core|orb) is in (?:the|my) way$".into(), "you're in the way"),
            // (Good manners, and a word that hangs on.)
            (r"^(?:can|could) we (turn|switch|play|pause|stop|close|open|mute|watch|skip|dim|put|start|get) (.+)$".into(), "$1 $2"),
            (r"^(?:can|could) we have (some .+)$".into(), "can I have $1"),
            (r"^(?:do you think (?:you|we) (?:could|can)|would it be possible to|is it possible to|would you be able to|are you able to) (turn|switch|play|pause|stop|close|open|mute|skip|dim|put|start|show|set|make) (.+)$".into(), "$1 $2"),
            (r"^why dont you (turn|switch|play|pause|stop|close|open|mute|skip|dim|put|start|show) (.+)$".into(), "$1 $2"),
            (r"^((?:turn|switch|close|mute|pause|stop|quit|hide|shut) .+?) (?:too|as well)$".into(), "$1"),
            (r"^(?:the )?(lights?|tv|music|lamps?|fan|radio|heater) and (?:the )?(lights?|tv|music|lamps?|fan|radio|heater) (off|on)(?: please)?$".into(), "turn $3 the $1 and the $2"),
            (r"^(mute|unmute) me and (?:the |my )?music$".into(), "$1 myself and the music"),
            (r"^skip (?:this ones|this one is|its|this is|that one is|that ones|this song is) .{2,30}$".into(), "skip this song"),
            (r"^(?:(?:im|i am) (?:going|off|about) (?:(?:to )?(?:take|have|get|grab) a |for a |to )shower|(?:ill be|im|i am) in the shower)$".into(), "I'm taking a shower"),
            (r"^(?:switch (?:on |to )?(night light|do not disturb)|(night light)) for (.+)$".into(), "turn on $1$2 for $3"),
            (r"^(?:dont read(?: me)?(?: out)? (?:my|any) messages|no messages|stop reading(?: out)?(?: my)? messages) for (.+)$".into(), "dont disturb me for $1"),
            // (Written as it sounds, or half in the other language.)
            (r"^(turn|switch|shut) of ((?:the|my) (?:lights?|lamps?|tv|telly|television|music|pc|computer|screen|monitor|sound|fan|heater|camera|radio|wi ?fi|bluetooth))$".into(), "$1 off $2"),
            (r"^(turn|switch) ((?:the|my) (?:lights?|lamps?|tv|telly|television|music|pc|computer|screen|monitor|sound|fan|heater|camera|radio)) of$".into(), "$1 $2 off"),
            (r"^(whats|how is|hows|what is|show me|close|open|hide|read) the whether\b(.*)$".into(), "$1 the weather$2"),
            (r"^(whats the |show me the |read the |the )?weather for cast\b(.*)$".into(), "${1}weather forecast$2"),
            (r"^(.*)\btime table\b(.*)$".into(), "${1}timetable$2"),
            (r"^red (?:me )?((?:my|the) (?:messages|reminders|mails?|news))$".into(), "read $1"),
            (r"^(send .+?) a massage\b(.*)$".into(), "$1 a message$2"),
            (r"^(open|close|show)(?: me)? the work shop$".into(), "$1 the workshop"),
            (r"^(?:set|said|sat) an? remainder (.+)$".into(), "set a reminder $1"),
            (r"^set (?:an?|einen) wecker (?:for|at|um|auf) (.+)$".into(), "set an alarm for $1"),
            (r"^mute mich$".into(), "mute me"),
            (r"^mache? (?:einen |ein )?screenshot$".into(), "take a screenshot"),
            (r"^play das (nächste|letzte) lied$".into(), "spiel das $1 Lied"),
            (r"^play das lied noch ?mal$".into(), "spiel das Lied nochmal"),
            (r"^close das fenster$".into(), "close the window"),
            (r"^(?:skip|next)(?: (?:skip|next))+$".into(), "skip this song"),
            (r"^pause(?: pause)+$".into(), "pause"),
            (r"^louder(?: louder)+$".into(), "louder"),
            (r"^quieter(?: quieter)+$".into(), "quieter"),
            (r"^mache? den wecker weg$".into(), "Wecker aus"),
            (r"^morgen brauche? ich keinen wecker$|^ich (?:will|möchte|muss) morgen nicht geweckt werden$|^vergiss den wecker (?:für|von|am) morgen$".into(), "kein Wecker morgen"),
            (r"^keine wecker mehr$".into(), "lösche alle wecker"),
            // (Done with it, in other words.)
            (r"^(?:get|take|pull)(?: me)? out of (?:the|this|my) (?:discord )?call$".into(), "leave the call"),
            (r"^shut down (?:the |my |all (?:the )?)?(lights?|lamps?|tv|television|music|monitors?|screens?)$".into(), "turn off the $1"),
            (r"^(?:stop|quit|end|finish) (?:playing chess|(?:the |this |our )?chess(?: game)?|(?:the|this|our) game of chess)$|^(?:das )?schach(?:spiel)? (?:beenden|zumachen|schließen|aus|weg)$|^(?:beende|schließe?) (?:das )?schach(?:spiel)?$".into(), "close the chess"),
            (r"^(?:never ?mind|forget(?: about)?|scrap) (?:the|my|that) timer$|^(?:den )?timer (?:aus|weg|abbrechen|beenden)$|^(?:brich|breche?|stelle?|schalte?|mache?) (?:den|meinen) timer (?:ab|aus)$|^vergiss den timer$|^(?:turn|switch) off (?:the|my) timer$".into(), "delete the timer"),
            (r"^(?:(?:mache?|schalte?|nimm) )?(?:den )?countdown (?:aus|weg|beenden|abbrechen|schließen)$".into(), "close the countdown"),
            (r"^(?:(?:mache?|schalte?) )?(?:die )?stoppuhr (?:aus|beenden|stoppen|anhalten)$|^halte? (?:die )?stoppuhr an$".into(), "stop the stopwatch"),
            (r"^(?:turn|switch) off (?:all )?(?:the |my )?widgets$|^(?:(?:mache?|schalte?|nimm|blende) )?(?:die |alle )?widgets (?:aus|weg|ausblenden)$|^ich (?:will|möchte|brauche?) keine widgets(?: mehr)?$".into(), "hide the widgets"),
            (r"^ich (?:will|möchte|brauche?) keine widgets(?: mehr)? (?:auf dem|am) (?:fernseher|tv)$".into(), "take the widgets off the TV"),
            (r"^(?:(?:mache?|schalte?|nimm|blende) )?(?:die )?(party ?)?(?:lyrics|liedtexte?|songtexte?) (?:aus|weg)$".into(), "turn off the ${1}lyrics"),
            (r"^(?:(?:beende|stoppe?) (?:das )?quiz|(?:das )?quiz (?:beenden|stoppen|aus|weg)|(?:close|quit|leave) the quiz)$".into(), "stop the quiz"),
            (r"^(?:(?:beende|stoppe?) (?:das )?feuerwerk|(?:das )?feuerwerk (?:beenden|stoppen|aus|weg))$".into(), "stop the fireworks"),
            (r"^notifications off$|^(?:(?:mache?|schalte?) )?(?:die |alle )?benachrichtigungen aus$".into(), "turn off notifications"),
            (r"^notifications (?:back )?on$|^(?:(?:mache?|schalte?) )?(?:die |alle )?benachrichtigungen (?:wieder )?(?:an|ein)$".into(), "turn on notifications"),
            (format!(r"^(?:turn off|switch off|stop|remove|disable|dont use|do not use|get rid of|take off) (?:the |that |this )?{COLOURED} theme$"), "default theme"),
            (r"^(?:exit|quit|close|stop|end|leave|cancel) (?:the )?(guest|quiet|night|focus) mode$".into(), "turn off $1 mode"),
            (r"^(?:exit|quit|leave|stop|end|cancel|turn off|switch off) (?:the )?(?:stand ?by|sleep mode)(?: mode)?$".into(), "are you awake"),
            (r"^(?:dont|do not|never) look at (?:my|the) (?:screens?|desktop|monitors?)(?: any ?more| again)?$".into(), "stop looking at my screen"),
            (r"^(?:dont|do not|never) show (?:the |my |a )?screen ?saver$".into(), "turn off the screen saver"),
            (r"^(?:i dont want|ive had enough of|i have had enough of|enough of|forget(?: about)?) (?:any |the |this )?music(?: any ?more| now)?$|^enough music$|^musik weg$|^spiele? keine musik(?: mehr)?$".into(), "stop the music"),
            (r"^kamera zu$".into(), "turn off the camera"),
            (r"^(?:just )?(?:leave (?:it|that|them|everything) (?:alone|be|as (?:it|they) (?:is|are|was|were)|like (?:that|this))|do nothing|change nothing|(?:dont|do not) touch (?:it|that|them|anything)|lass (?:es|das|alles) (?:so|in ruhe|bleiben|(?:so )?wie es ist)|nichts (?:ändern|machen|tun))$".into(), "dont change anything"),
            // ("… again" behind the TV was lost on the order in front of it.)
            (format!(r"^((?:show|put|bring|open) .+ on (?:the |my )?{TV}) again$"), "$1"),
            (r"^((?:zeige?|mache?|öffne) .+?) (?:wieder|noch ?mal) (auf (?:dem|den) (?:fernseher|tv))$".into(), "$1 $2"),
            (r"^play (?:that|the) (?:last|previous) (?:song|one) (?:one more time|once more|again please)$".into(), "play the last song again"),
            // (Whatever midnight he names for this one, it is the turn of the year. "Tonight at midnight" on the 30th too.)
            (format!(r"^(?:wish|tell|send|text|message) (\S+) (?:an? )?(?:very )?happy new year (?:{NIGHT} )?at midnight(?: {NIGHT})?$"), "on 1 january at midnight text $1 happy new year"),
            (format!(r"^(?:wish|tell|send|text|message) (\S+) (?:{NIGHT} )?at midnight (?:an? )?(?:very )?happy new year$"), "on 1 january at midnight text $1 happy new year"),
            (r"^(?:wünsche?|sage?|schreibe?|schicke?) (\S+) (?:(?:heute|morgen|am freitag|an silvester) )?um mitternacht (?:einen? |ein )?((?:frohes|gutes|schönes) neues(?: jahr)?)$".into(), "am 1 januar um mitternacht text $1 $2"),
            (r"^(?:say happy new year at midnight|at midnight say happy new year)$".into(), "remind me on 1 january at midnight that happy new year"),
            (r"^sage? um mitternacht (frohes neues(?: jahr)?)$".into(), "remind me on 1 january at midnight that $1"),
            (r"^(.*?)\b(?:on new years eve at midnight|at midnight on new years eve)\b(.*)$".into(), "${1}on 1 january at midnight$2"),
            (r"^(.*?)\b(?:an silvester um mitternacht|um mitternacht an silvester)\b(.*)$".into(), "${1}am 1 januar um mitternacht$2"),
            (format!(r"^(?:wish|tell|send|text|message) (\S+) (?:an? )?(?:very )?{WISH} on new years day( at \S+(?: (?:am|pm|oclock))?)?$"), "on 1 january$3 text $1 $2"),
            (format!(r"^(?:wish|tell|send|text|message) (\S+) (?:an? )?(?:very )?{WISH} on new years eve( at \S+(?: (?:am|pm|oclock))?)?$"), "on 31 december$3 text $1 $2"),
            (format!(r"^(?:wish|tell|send|text|message) (\S+) (?:an? )?(?:very )?{WISH} (tomorrow|on (?:(?:mon|tues|wednes|thurs|fri|satur|sun)day|\d{{1,2}} \p{{L}}+))( at \S+(?: (?:am|pm|oclock))?)?$"), "$3$4 text $1 $2"),
            (format!(r"^(?:wish|tell|send|text|message) (\S+) (?:an? )?(?:very )?{WISH} {TIME}$"), "$3 text $1 $2"),
            (format!(r"^(?:wish|tell|send|text|message) (\S+) {TIME} (?:an? )?(?:very )?{WISH}$"), "$2 text $1 $3"),
            (format!(r"^(?:wish|tell|send|message) ((?:my )?\S+(?: and (?:my )?\S+)?) (?:an? )?(?:very )?{WISH}$"), "text $1 $2"),
            (format!(r"^(?:wünsche?|sage?|schreibe?|schicke?) (\S+) {ZEIT} (?:einen? |ein )?{WUNSCH}$"), "$2 text $1 $3"),
            (format!(r"^(?:wünsche?|sage?|schreibe?|schicke?) (\S+(?: und \S+)?) (?:einen? |ein )?{WUNSCH}$"), "text $1 $2"),
            (r"^(?:whats|what is|what was|which was|which is) (?:my|the) (?:most played game|game i (?:have )?played (?:the )?most)$".into(), "what did i play most"),
            (r"^(?:whats|what is|what was|which was|which is) my (?:(?:top|favou?rite|best) )?game (?:of )?this year$|^was war mein (?:lieblings)?spiel dieses jahr$".into(), "what did i play most this year"),
            (r"^(?:whats|what is|what was|which was|which is) (?:my|the) (?:most played game|game i (?:have )?played (?:the )?most) (?:of )?((?:this|last) (?:year|month|week))$".into(), "what did i play most $1"),
            (r"^(what|who|which) (?:was|were) my (most (?:played|heard|listened(?: to)?)|top) (songs?|tracks?|bands?|artists?|singers?|albums?)( (?:this|last) (?:year|month|week))?$".into(), "$1 is my $2 $3$4"),
            (r"^(?:what|how) (?:was|has) my year (?:like|been(?: like)?)$".into(), "how was my year"),
            (r"^(?:what(?: all)? happened this year|show my year)$".into(), "how was my year"),
            (r"^(?:what(?: all)? happened last year|show(?: me)? (?:my )?last year)$".into(), "how was last year"),
            (r"^when does (?:the|this) year end$".into(), "when does the new year start"),
            (r"^is it (?:already |nearly |almost )?midnight(?: yet| already| soon)?$".into(), "how long until midnight"),
            (r"^ist es (?:schon |bald |gleich )?mitternacht$".into(), "wie lange noch bis mitternacht"),
            (r"^how (?:much time|many (?:hours|minutes|seconds)) (?:is |are |do we have )?(?:still )?left (?:in |of )?(?:the|this) year$|^wie (?:lange|viele stunden) (?:geht|hat|dauert) das jahr noch$".into(), "how many hours until new year"),
            (r"^how (?:much time|many hours) (?:is |are |do i have )?(?:still )?left (?:today|in the day|of the day)$".into(), "how long until midnight"),
            (r"^how much of (?:the|this) year is (?:still )?left$".into(), "how many days are left this year"),
            (r"^how (?:long|many hours|much time)(?: is it| is left| left)? (?:until|till|to|before) (?:the )?new years?(?: day)? in (.+)$".into(), "when does the new year start in $1"),
            (r"^say ((?:happy|merry|good|goodnight|goodbye|hello|hi|welcome|cheers|congratulations)(?: .+?)?|.+ (?:is|are) .+?) (at (?:midnight|noon|\d{1,2}(?::\d\d)?(?: ?(?:am|pm))?|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve)(?: oclock)?)$".into(), "remind me $2 that $1"),
            (r"^whats (?:on|going on|happening) (tonight|this evening)$".into(), "what do i have $1"),
            (r"^(?:let me|i want to|id like to|i would like to) sleep (?:in|late|long) tomorrow$|^(?:lass mich|ich (?:will|möchte)) morgen (?:ausschlafen|lange schlafen)$|^morgen kein(?:en)? wecker$|^kein(?:en)? wecker morgen$".into(), "cancel my alarm for tomorrow"),
            (r"^sag(?: mir)?(?: bescheid)? wenn es mitternacht ist$".into(), "tell me when its midnight"),
            (r"^sag(?: mir)?(?: bescheid)? wenn es (\d{1,2})(?: uhr)? ist$".into(), "tell me when its ${1}:00"),
            (r"^sag(?: mir)?(?: bescheid)? wenn es (\d{1,2}:\d\d)(?: uhr)? ist$".into(), "tell me when its $1"),
            (r"^how many (?:songs|tracks) (?:did|have) i (?:listen(?:ed)? to|hear[d]?|play(?:ed)?)( .+)?$".into(), "how long did i listen to music$1"),
            (r"^wie ?viele (?:lieder|songs) habe ich (?:gehört|angehört)$".into(), "wie viel musik habe ich gehört"),
            (r"^wie ?viele (?:lieder|songs) habe ich (dieses jahr|diesen monat|diese woche|heute) (?:gehört|angehört)$".into(), "wie viel musik habe ich $1 gehört"),
            (r"^(?:was|welches) (?:war|ist) (?:dieses jahr )?mein(?:e?s)? (?:meist ?gespieltes spiel|lieblingsspiel)(?: dieses jahr| in diesem jahr)?$|^(?:was|welches spiel) habe ich (?:dieses jahr |in diesem jahr )?am (?:meisten|häufigsten|öftesten) gespielt$".into(), "what did i play most this year"),
            (r"^(?:was|wer|welches|welche) (?:war|ist) (dieses jahr|letztes jahr|diesen monat|letzten monat|diese woche) (meine? meist ?(?:gehörte|gespielte)[nrs]? (?:lied|song|band|künstler|album))$".into(), "was ist $2 $1"),
            (r"^(?:was|wer|welches|welche) war (meine? meist ?(?:gehörte|gespielte)[nrs]? (?:lied|song|band|künstler|album)(?: .+)?)$".into(), "was ist $1"),
            (r"^(welche[nrs]? (?:lied|song|band|künstler|album)) habe ich (dieses jahr|letztes jahr|diesen monat|letzten monat|diese woche) am (?:meisten|häufigsten|öftesten) (?:gehört|gespielt)$".into(), "$1 habe ich am meisten gehört $2"),
            (r"^(?:make (?:it|the music) )?half as loud$".into(), "turn the music down by half"),
            (r"^(?:halve|halbiere?) (?:the |die )?(volume|music|lautstärke|musik)$".into(), "turn the $1 down by half"),
            (r"^double (?:the )?(volume|music)$".into(), "turn the $1 up by double"),
            (r"^(?:make (?:it|the music) )?twice as loud$".into(), "turn the music up by double"),
            (r"^(?:find|search for|look up|look for|get|give)(?: me)? (?:a|an|some) ((?:(?:good|easy|quick|simple|cheap|healthy) )?(?:\S+ ){1,3})recipes?$".into(), "google ${1}recipe"),
            (r"^(?:find|search for|look up|look for|get|give)(?: me)? (?:a|an|some) ((?:(?:good|easy|quick|simple|cheap|healthy) )?recipes? for .+)$".into(), "google $1"),
            (r"^(?:suche?|finde?|gib|zeige?)(?: mir)? (?:ein(?:faches)? )?(rezept für .+)$".into(), "google $1"),
            (r"^(?:(?:show|list|name|open)(?: me)?(?: all)?(?: of)? (?:your |the )?|(?:what|which) )themes(?: do you have| are there| can you wear| do you know)?$|^(?:what|which) (?:other )?themes (?:have you got|can i choose(?: from)?)$".into(), "open the look settings"),
            (r"^how (?:do|can) i change (?:your|the) (?:colou?rs?|theme|look)$|^change your (?:colou?rs?|look)$".into(), "change the theme"),
            (r"^(?:get rid of|shut) this window$".into(), "close this window"),
            // (What his log of ten days had and he did not read.)
            (r"^(?:(?:show|give)(?: me)?|set|start|make|put up|begin) (?:a |an |the |my )?(?:timer|countdown|count down|clock) (?:until|till|to|for) (?:the )?new years?(?: eve| day)?$".into(), "start a countdown to new year"),
            (r"^(?:can (?:i|we)|will (?:i|we)) see the (?:iss|(?:international )?space station)(?: (?:here|tonight|today|tomorrow|now))*$|^(?:is|will|does) the (?:iss|(?:international )?space station) (?:be )?(?:visible|fly(?:ing)?(?: over| by)?|pass(?:ing)?(?: over| by)?|come (?:over|by))(?: (?:us|here|tonight|today|tomorrow|now))*$".into(), "when can i see the iss"),
            (r"^block (?:all |my |the )*distract(?:ions|ing (?:apps|sites|websites|programs|games)) for (?P<t>.+)$".into(), "start a focus session for $t"),
            (r"^(?:whats|what is) the temperature (?:of|on|at) the (nozzle|hot ?end|print ?bed|bed|build plate)(?: now| right now)?$".into(), "how hot is the $1"),
            (r"^open (?:the |my )?folder (pictures|documents|downloads|music|videos)$|^open (?:the |my )?(?P<b>pictures|documents|downloads|music|videos) folder$".into(), "open my $1$b"),
            (r"^(?:is|will) school (?:be )?(?:cancell?ed|off|closed)(?P<d> tomorrow| today)?$".into(), "do i have school$d"),
            (r"^(?:did|has|have) (?:my |the |any )?teachers? cancel(?:l?ed)? (?:anything|any lessons?|something|a lesson)(?P<d> tomorrow| today)?$".into(), "is anything cancelled$d"),
            (r"^(?:whats|what is) for homework(?: tomorrow| today)?$".into(), "what homework do i have"),
            (r"^(?:what|which) phase is the moon (?:in|at)(?: today| tonight| now)?$".into(), "whats the moon phase"),
            (r"^(?:whats|what is) (\d+(?:\.\d+)?) ?/ ?(\d+(?:\.\d+)?) (?:as a percentage|in percent|as percent)$".into(), "what percent is $1 of $2"),
            (r"^(?:tidy(?: up)?|clean up|sort|order) (?:all )?my windows$|^räume? meine fenster auf$".into(), "arrange my windows"),
            (r"^(?:remind me to )?take a break every (\d+) minutes$|^i want (?:to take )?a break every (\d+) minutes$".into(), "remind me to take a break every $1$2 minutes"),
            (r"^(?:what|which)(?:s| is)? (?:using|uses|eating|eats|taking|takes)(?: up)? (?:the )?most (?:of )?(?:my |the )?(?:memory|ram)$".into(), "which program uses the most memory"),
            (r"^(?:turn|set|put|crank) (?:the |my )?(?:screen )?brightness (?:all the way up|to (?:the )?max(?:imum)?|to full)$|^(?:full|max(?:imum)?) brightness$|^(?:make|turn) (?:the |my )?screens? as bright as (?:possible|it goes)$|^volle helligkeit$".into(), "set the brightness to 100 percent"),
            (r"^(?:turn|set|put) (?:the |my )?(?:screen )?brightness (?:all the way down|to (?:the )?min(?:imum)?)$|^min(?:imum|imal)? brightness$|^make (?:the |my )?screens? as dark as (?:possible|it goes)$".into(), "set the brightness to 5 percent"),
            (r"^(?:start|run|begin|do) (?:my |the )?morning routine$|^starte? (?:meine )?morgenroutine$".into(), "good morning"),
            (r"^(?:(?:show|tell) me the (?:way|route) to|navigate(?: me)? to|guide me to|(?:zeig|zeige|sag) mir den weg (?:nach|zu|zum|zur)|navigier(?:e)?(?: mich)? (?:nach|zu|zum|zur)) (.+)$".into(), "directions to $1"),
            // (From a sweep of three hundred sentences as one says them, 2027-01-02.)
            (r"^(?:play|start|shuffle|put on|spiele?) (?:all )?(?:my|meine) (?:liked|saved|gelikten) (?:songs|tracks|music|lieder)$".into(), "play my liked songs playlist"),
            (r"^(?:how long|how much time) (?:does it take|do i need|will it take|will i need)(?: me)?(?: to (?:get|go|drive|walk|cycle))? to (?:my |the )?school(?: today| tomorrow| now)?$|^how long (?:to get to|is (?:the|my) (?:way|drive|walk|ride) to) (?:my |the )?school$|^wie lange (?:brauche ich|dauert es|dauert der weg) (?:zur|bis zur|in die) schule$".into(), "when do i have to leave for school"),
            (r"^how long does it take(?: me)? to (?:get|go) to (the (?:(?:train |bus |central )?station|airport|city cent(?:re|er)|centre|town|mall|hospital|library|gym|beach|cinema|supermarket))$".into(), "directions to $1"),
            (r"^(?:check|scan) (?:my|the) (?:pc|computer)(?: for (?:problems|errors|issues))?$|^is (?:my|the) (?:pc|computer) (?:ok|okay|fine|healthy|alright|all right)$|^is everything (?:ok|okay|fine|alright|all right) with (?:my|the) (?:pc|computer)$|^ist (?:mein|der) pc (?:ok|okay|in ordnung)$".into(), "how is my pc doing"),
            (r"^how fast is (?:my|the) (?:internet|download|upload|connection|wifi|wi fi|wlan)(?: speed| connection)?(?: right now| now)?$|^wie schnell ist (?:mein|das) (?:internet|wlan)(?: gerade)?$".into(), "run a speed test"),
            (r"^what size (?:does|is|has) (?:the |my )?(?:folder )?(.+?)(?: folder)?(?: have)?$".into(), "how big is my $1 folder"),
            (r"^(?:make|plan|build|give) (?:me )?a (?:study|revision|learning) plan for (?:my |the )?(?:maths?|physics|chemistry|biology|english|german|french|spanish|latin|history|geography|politics|economics|computer science)$|^(?:mach|mache|erstelle?)(?: mir)? einen lernplan(?: für \p{L}+)?$".into(), "make me a study plan"),
            (r"^(?:time me|start timing(?: me)?|clock me|stopp(?:e)? (?:die|meine) zeit)$".into(), "start the stopwatch"),
            (r"^how much filament (?:is|s)(?: still)? (?:left|there|on the spool)$|^wie viel filament (?:ist|habe ich) noch(?: da| übrig)?$".into(), "show my spools"),
            (r"^(?:mach|mache|schalte?) (?:den |das )?regen(?:geräusche?)? an$|^(?:lass|lasse) es regnen$".into(), "play rain sounds"),
            (r"^(?:make|play) the video (?:a bit |a little )?(?:faster|quicker)$|^speed up the video$".into(), "play the video at 1.5x speed"),
            (r"^(?:make|play) the video (?:a bit |a little )?slower$|^slow down the video$".into(), "play the video at 0.75x speed"),
            (r"^(?:is|when does|when is|until when is|how long is) the (supermarket|pharmacy|bakery|post office|library|drugstore|gym|cinema)(?: still)? (?:open|close|closed|closing)(?: until| today| now)*$".into(), "is the nearest $1 open"),
            (r"^(?:put|add|show|place|pin) (?:the |a )?(.+ (?:price|rate)) (?:on|to) (?:my |the )?(?:desktop|screen|wallpaper)$".into(), "make a widget with the $1"),
            (r"^(?:who (?:wrote|messaged)(?: to)? me|do i have (?:any |new )?messages|read (?:me )?my messages|did (?:anyone|somebody) (?:write|message)(?: to)? me) (?:on|in) discord$".into(), "any messages on discord"),
            (r"^(?:spiele? )?noch ?mal (?:das|dieses) lied$|^(?:spiele? )?(?:das|dieses) lied (?:bitte )?(?:noch ?mal|noch einmal|von vorne?)$".into(), "play that again"),
            (r"^(?:mach|setz|pack|tu)e? (?:das|dieses) lied (?:zu|in|auf) (?:meinen? |die )?(?:favoriten|lieblingslieder(?:n)?)$|^(?:das|dieses) lied gefällt mir$".into(), "add this song to my favourites"),
            (r"^mache? (?:mir )?(?:ein )?(?:foto|bild) (?:vom|von dem|von meinem) bildschirm$".into(), "take a screenshot"),
            (r"^(?:hör|höre) auf (?:mir )?(?:zuzuschauen|zu schauen|zuzusehen|mich zu beobachten)$|^schau(?: mir)? nicht mehr zu$".into(), "stop watching"),
            (r"^(?:wechsle|wechsel|ändere?) (?:das|dein) (?:theme|design|farbschema)$".into(), "next theme"),
            (r"^was hat (\p{L}+) geschrieben$".into(), "did $1 write to me"),
            (r"^(?:mach|mache|schalte?) (?:den|meinen) ersten (?:monitor|bildschirm) aus$".into(), "turn off my first monitor"),
            (r"^(?:mach|mache|schalte?) (?:den|meinen) ersten (?:monitor|bildschirm) an$".into(), "turn on my first monitor"),
            (r"^(?:mach|mache|schalte?) (?:den|meinen) zweiten (?:monitor|bildschirm) aus$".into(), "turn off my second monitor"),
            (r"^(?:mach|mache|schalte?) (?:den|meinen) zweiten (?:monitor|bildschirm) an$".into(), "turn on my second monitor"),
            (r"^(?:mach|mache|schalte?) (?:den|meinen) dritten (?:monitor|bildschirm) aus$".into(), "turn off my third monitor"),
            (r"^(?:mach|mache|schalte?) (?:den|meinen) dritten (?:monitor|bildschirm) an$".into(), "turn on my third monitor"),
            (r"^(?:fight|paint|fine|mind|sign) ((?:my|the) [\p{L} ]+?) (?:with|in|on) (?:your|the) (?:camera|webcam)$".into(), "find $1 with your camera"),
            (r"^(?:fight|fine) (my \p{L}+(?: \p{L}+)?)$".into(), "find $1"),
            (r"^((?:de)?activate .+) j$".into(), "$1"),
            (format!(r"^(?:i think )?(?:i need|i want|set|start|make|give me|put on|stelle?|ich brauche|mache?|starte)(?: me| mir| mal)? (?:a|the|another|einen|den) timer (?:for|für) (?:(?:the|my|die|den|das|meinen?) )?({KITCHEN})(?: for| auf| of| von)? ({LONG})$"), "set a $1 timer for $2"),
            (r"^(?:shut|power|fahre?|schalte?) (?:everything|alles)(?: down| off| runter| herunter| aus)((?: in| at| um) .+)?$".into(), "shut down the pc$1"),

            (r"^(who|what|where|why|how|when|which)(s)? (?:the (?:hell|heck|fuck)|on earth|in the world) (.+)$".into(), "$1$2 $3"),
            (r"^(?:is there )?(?:anything|something) (?:important|planned|going on)(?: for)? (today|tomorrow)$|^(?:whats|what is) important (today|tomorrow)$".into(), "what do I have $1$2"),
            (r"^(?:gibts|gibt es|steht|ist) (heute|morgen) (?:irgend)?(?:et)?was (?:wichtiges|besonderes|an)(?: an)?$".into(), "was habe ich $1"),
            (r"^(play .+?) (?:but )?(?:not too loud|not so loud|quietly|softly)$".into(), "$1 at 30 percent"),
            (r"^shuffle (.+?) ((?:on|over|through) (?:the |my )?(?:tv|television|big screen))$".into(), "play $1 on shuffle $2"),
            (r"^(?:turn|switch) (on|off) (?:shuffle and repeat|repeat and shuffle)$".into(), "turn $1 shuffle and turn $1 repeat"),
            (r"^(play|put on) (?:the |a |some )?new (album|song|single) (by|from|of) (.+)$".into(), "$1 the newest $2 $3 $4"),
            (r"^play (?:that|the|this|a) song from (?:the )?(?:movie|film|show|series|game) (.+)$".into(), "play the $1 soundtrack"),
            (r"^(?:can|do) (?:they|the others|my friends|people) (?:still )?hear me(?: in (?:the|my) call| in discord| now)?$|^why (?:cant|cannot|doesnt|dont) (?:anyone|anybody|they|my friends|people) hear me(?: in (?:the|my) call| in discord)?$".into(), "am I muted in Discord"),
            (r"^(?:let me know|tell me|say something) when (half an|an?|\d+|one|two|three|four|five|ten|fifteen|twenty|thirty) (minutes?|hours?) (?:has|have|is|are) (?:passed|gone by|gone|over|up)$".into(), "set a timer for $1 $2"),
            (r"^tell me (how much time is left(?: on .+)?)$".into(), "$1"),
            (r"^(?:what|which) subject do (?:i|we) have first( .+)?$".into(), "what do I have first$1"),
            (r"^(?:which|what) room is my next (?:lesson|class) in$|^where do i have my next (?:lesson|class)$".into(), "where is my next lesson"),
            (r"^(?:who is|whos) my (?:teacher (?:for|in) (\p{L}+)|(\p{L}+) teacher)$".into(), "who do I have in $1$2"),
            (r"^(?:is|are)(?: there)? any (?:lessons?|class(?:es)?) cancell?ed( .+)?$".into(), "is anything cancelled$1"),
            (r"^when am i (?:done|finished) (?:with|at) school( .+)?$|^when (?:do|can) i (?:get|go) home from school( .+)?$".into(), "when does school end$1$2"),
            (r"^(?:did (?:i|we) get|do (?:i|we) have|is there|have (?:i|we) got) (?:any )?homework (?:in|for) \p{L}+$".into(), "what homework do I have"),
            (r"^how (?:many days|long)(?: is it| are there)? until (?:my|the) (?:next )?(?:test|exam)$".into(), "when is my next test"),
            (r"^(?:take|make|save|record) a (?:clip|video) of (the last .+)$".into(), "clip $1"),
            (r"^what (?:should|could|can) i play (?:tonight|now|today|next|with my friends)$".into(), "which games haven't I played"),
            (r"^(?:answer|respond to) (\p{L}+) that (.+)$".into(), "text $1 that $2"),
            (r"^write (?:to )?(\p{L}+) (happy birthday|happy new year|merry christmas|good luck|good night|good morning|thank you|thanks|get well soon)( .+)?$".into(), "text $1 $2$3"),
            (r"^add this to (?:my |the )?(.+) playlist$".into(), "add this song to my $1 playlist"),
            (r"^(?:make|create)(?: me)? a playlist (?:with|of|for) (.+)$".into(), "create a playlist called $1"),
            (r"^am i (?:still )?in (?:the |your )?(?:picture|frame|view|shot)$".into(), "can you see me"),
            (r"^is (?:anybody|anyone) behind me$".into(), "is someone behind me"),
            (r"^what am i looking at(?: here| right now| now)?$".into(), "what is on my screen"),
            (r"^(?:show|open)(?: me)? (?:(?:my |the )(?:newest|latest|most recent)|my last) (?:picture|photo|image|pic)(?: i (?:took|made|saved))?$".into(), "show me my pictures"),
            (r"^(?:show|open)(?: me)? (?:my |the )(?:newest|latest|most recent|last) screenshot (?:that )?i (?:took|made)$".into(), "show me the last screenshot"),
            (r"^(?:bring back|show|show me|restore|get back|where is|wheres) the window (?:that )?i (?:just )?(?:minimi[sz]ed|hid|put away)(?: again| just now)?$|^where did (?:my|the) window(?: just)? go(?: to)?$|^(?:my|the) window (?:is gone|disappeared|vanished)$|^wo ist mein fenster(?: hin)?$".into(), "restore the last window"),
            (r"^(?:show|list)(?: me)? (?:all )?(?:the |my )?minimi[sz]ed windows$|^(?:which|what) windows (?:are|did i) minimi[sz]ed?$".into(), "what windows are open"),
            (r"^(?:open|go back to|back to|show me|take me back to) the (?:last |previous )?(?:website|web page|webpage|page|site)(?: (?:that )?i (?:was|had been) (?:on|at|looking at)(?: before| earlier| last| just now)?)?$".into(), "go back a page"),
            (r"^what have you (?:learned|learnt) about me(?: so far| until now)?$".into(), "what do you know about me"),
            (format!(r"^{MAL}(?:mache? |machen wir )?{MAL}(?:eine? |ne )?pause(?: machen)?$|^{MAL}halte? {MAL}an$"), "pause"),
            (format!(r"^was (?:läuft|spielt|ist) (?:das )?{MAL}(?:für (?:(?:ein|n) )?)(?:lied|song|musik|track)$"), "what song is this"),
            (format!(r"^wann muss ich morgen {MAL}(?:raus|hoch|aufstehen|aus dem bett)$"), "what alarms do I have tomorrow"),
            (format!(r"^wann muss ich morgen {MAL}(?:los|zur schule|in (?:die|der) schule)(?: sein)?$"), "when does school start tomorrow"),
            (r"^wann (?:schreiben wir|schreibe? ich) (?:(?:die|eine|den|einen|ne) )?(?:nächste )?(mathe|deutsch|englisch|bio|physik|chemie|geschichts?|latein|französisch|spanisch|erdkunde|informatik|religions?|musik|politik)$".into(), "wann schreiben wir die ${1}arbeit"),
            (r"^wann habe? ich morgen (?:schluss|schulschluss|(?:die )?schule aus|aus|frei)$|^wann haben wir morgen (?:schluss|(?:die )?schule aus|aus|frei)$|^wann ist (?:die )?schule morgen (?:aus|vorbei|zu ende)$".into(), "when does school end tomorrow"),
            (r"^wann (?:habe? ich|haben wir) (?:heute )?(?:schluss|schulschluss|(?:die )?schule aus|aus|frei)$".into(), "when does school end"),
            (r"^wen (?:habe? ich|haben wir) in (.+)$".into(), "who do I have in $1"),
            (r"^wo (?:habe? ich|haben wir) (?:jetzt|gleich|als nächstes|nachher) (?:unterricht|schule|stunde)$".into(), "where is my next lesson"),
            (r"^was (?:habe? ich|haben wir) in (.+) auf$".into(), "what homework do we have in $1"),
            (format!(r"^lasse? (?:(?:den|meinen) )?(?:pc|rechner|computer) {MAL}(?:an|wach|laufen)$"), "keep my pc awake"),
            (format!(r"^(?:nimm|speichere?|sichere?) {MAL}die letzten (\S+) (sekunden|minuten) (?:auf|ab)$"), "speichere die letzten $1 $2"),
            (r"^(?:hören (?:die|sie|alle|meine freunde) mich|hören mich (?:die|alle|meine freunde)|können (?:die|sie|alle|meine freunde) mich hören|hört man mich|hört mich (?:jemand|einer|wer|man))(?: (?:im|in dem) (?:call|anruf|discord))?$".into(), "am I muted in Discord"),
            // (Right after an order it took that order back.)
            (r"^(?:(?:ach|nee|nein|ne|ja|ok|okay|na|das) )*(?:passt (?:schon|so)|schon (?:okay|ok|in ordnung))$".into(), "thats fine"),
            (r"^(?:(?:ach|nee|nein|ne|ja|ok|okay|na) )*(?:egal|ist (?:doch )?egal|lass (?:gut sein|stecken|es)|vergiss es|macht nichts|nicht so wichtig)$|^(?:(?:ach|nee|nein|ne|ok|na) )*lass(?: mal)?$".into(), "never mind"),
            (r"^(?:(?:ah|oh|nah|no|ok|okay|yeah|well) )*(?:its fine|its okay|it doesnt matter|doesnt matter|no worries|(?:its )?not (?:that )?important|dont bother)$".into(), "never mind"),
            (r"^is my (mouse|keyboard|headset|headphones|controller) (?:still |really )?(?:on|connected|charged|turned on|switched on|paired|empty|dead|off)$".into(), "how much battery does my $1 have"),
            (r"^ist meine? (maus|tastatur|headset|kopfhörer|controller) (?:noch |überhaupt )?(?:an|aus|verbunden|geladen|aufgeladen|leer|eingeschaltet)$".into(), "wie viel akku hat mein $1 noch"),
            (format!(r"^frage? mich {MAL}(?:(?:meine|die|ein paar) )?(?:vokabeln|vokabel) ab$|^(?:(?:meine|die) )?vokabeln? abfragen$|^(?:quiz|test) my (?:vocabulary|vocab)$"), "quiz me on vocabulary"),
            (format!(r"^frage? mich {MAL}(?:(?:meine|die|ein paar) )?englische?(?: |-)?vokabeln ab$"), "quiz me on English vocabulary"),
            (format!(r"^frage? mich {MAL}(?:(?:meine|die|ein paar) )?französische?(?: |-)?vokabeln ab$"), "quiz me on French vocabulary"),
            (format!(r"^frage? mich {MAL}(?:(?:meine|die|ein paar) )?latein(?:ische)?(?: |-)?vokabeln ab$"), "quiz me on Latin vocabulary"),
            (format!(r"^frage? mich {MAL}(?:(?:meine|die|ein paar) )?spanische?(?: |-)?vokabeln ab$"), "quiz me on Spanish vocabulary"),
            (r"^(?:(?:can|could) you )?(?:like )?(?:make|turn) (?:it|this|that|the music) (?:a (?:bit|little|tad)(?: bit)? )?(?:less loud|not (?:so|as|that) loud)$".into(), "turn the volume down a bit"),
            (r"^wake me(?: up)? (?:a (?:little |tiny )?(?:bit|little)|slightly|somewhat) (later|earlier)$".into(), "set the alarm 15 minutes $1 next time"),
            (r"^wake me(?: up)?(?: tomorrow (?:a (?:little |tiny )?(?:bit|little)|slightly|somewhat) (later|earlier)| (?:a (?:little |tiny )?(?:bit|little)|slightly|somewhat) (later|earlier) tomorrow)$".into(), "set the alarm 15 minutes $1$2 tomorrow"),
            (r"^wecke? mich (?:etwas|(?:ein )?bisschen|ein wenig) später(?: auf)?$".into(), "set the alarm 15 minutes later next time"),
            (r"^wecke? mich morgen (?:etwas|(?:ein )?bisschen|ein wenig) später(?: auf)?$".into(), "set the alarm 15 minutes later tomorrow"),
            (r"^wecke? mich (?:etwas|(?:ein )?bisschen|ein wenig) früher(?: auf)?$".into(), "set the alarm 15 minutes earlier next time"),
            (r"^wecke? mich morgen (?:etwas|(?:ein )?bisschen|ein wenig) früher(?: auf)?$".into(), "set the alarm 15 minutes earlier tomorrow"),
            (r"^(?:cancel|delete|drop|call off|clear) (?:everything|all my plans) (?:on |for |from )?(today|tomorrow|(?:mon|tues|wednes|thurs|fri|satur|sun)day|this week|next week)$".into(), "clear my calendar for $1"),
            (r"^sage? alles (?:am|für) (montag|dienstag|mittwoch|donnerstag|freitag|samstag|sonntag) ab$".into(), "clear my calendar for $1"),
            (r"^did (?:the|my|your) (?:last )?backup (?:run|work|go through|finish)$".into(), "when was the last backup"),
            (r"^send me (?:that|the last|this) clip$".into(), "send the last clip to my phone"),
            (r"^(?:go|switch|change) back to the old (?:one|wallpaper|background)$|^i (?:liked|prefer) the old (?:one|wallpaper|background)(?: better| more)?$".into(), "undo that"),
            (r"^i dont want to (?:talk to|be disturbed by|hear from) any(?:one|body)(?: right now| now| today| tonight)?$".into(), "turn on do not disturb"),
            (r"^(?:yo |hey |so )?what time is it over in (.+?)(?: right)?$".into(), "what time is it in $1"),
            (r"^put (?:me )?(something(?: \S+){1,3}|some (?:\S+ )?(?:music|tunes|songs|beats|jazz|rock|metal|pop|lofi|techno)) on$".into(), "play $1"),
            (r"^(?:the|my)(?: pcs?)? fans? (?:is|are|s) (?:going (?:crazy|wild|nuts|mad)|(?:so |really |very )?(?:loud|noisy)|spinning (?:like crazy|so fast|up))$".into(), "why is my PC so loud"),
            (r"^when (?:did|was) (?:i|the pc|my pc|the computer|my computer) last (?:restart(?:ed)?|reboot(?:ed)?|turned? on|start(?:ed)?|boot(?:ed)?)(?: (?:it|the pc|my pc|the computer))?$|^when was the last (?:restart|reboot)$".into(), "how long has the PC been on"),
            (r"^what(?:s| has| is) (?:changed|new|different) (?:in|with|since) (?:the|your) (?:last|latest|new|newest) (?:update|version)$|^what changed (?:in|with|since) (?:the|your) (?:last|latest|new|newest) (?:update|version)$".into(), "what's new with you"),
            (r"^show me the (?:last|latest) (?:picture|photo) (?:you|i) took$".into(), "show me my pictures"),
            (r"^did you see my (phone|keys?|wallet|glasses|headset|mouse|charger|bag|book|pen|cup|mug|bottle|remote|controller|jacket|watch)(?: anywhere| somewhere)?$".into(), "have you seen my $1"),
            (r"^what did i just copy$|^was habe? ich (?:gerade|eben) kopiert$".into(), "what's in my clipboard"),
            (r"^who (?:texted|messaged|wrote(?: to)?) me(?: last)?$|^wer hat mir (?:zuletzt )?geschrieben$".into(), "read my last message"),
            // (Not a jacket, the alarm, help or to get up.)
            (r"^do (?:i|we) still need to buy (?:any|some)thing(?: today| tomorrow| tonight| this week)?$".into(), "what's on my shopping list"),
            (r"^do (?:i|we) still need (?:to get )?(?:any |some |more )?(milk|eggs|bread|butter|cheese|water|flour|sugar|salt|rice|pasta|noodles|coffee|tea|juice|cola|crisps|chips|pizza|cereal|yogh?urt|ham|meat|chicken|fish|salad|lettuce|tomatoes|potatoes|onions|carrots|cucumbers?|apples|bananas|toilet paper|batteries|shampoo|toothpaste|detergent)$".into(), "is $1 on my shopping list"),
            (r"^how (?:long|much longer) can i still sleep$|^how much (?:longer|more) can i sleep$|^how much sleep (?:do i (?:have|get)|will i get)(?: left)?$|^wie lange kann ich noch schlafen$".into(), "when is my alarm"),
            (r"^this (?:song|track) (?:really |just )?(?:sucks|is (?:so |really )?(?:bad|terrible|trash|garbage|awful|annoying|boring))$|^i (?:really )?hate this (?:song|track)$".into(), "I don't like this song"),
            (r"^who (?:even|actually|the hell) (?:sings|plays|made) (?:this|that|it)(?: song)?$".into(), "who sings this"),
            (r"^loop (?:it|that|this(?: one| song| track)?)$|^put (?:it|this(?: song| one)?) on (?:loop|repeat)$".into(), "repeat this song"),
            (r"^what was i playing (yesterday|last week|last month|on \S+day)$".into(), "what did I play $1"),
            (r"^move (?:yourself |yourselves )?over(?: there| a bit)?$|^rutsch(?:e)? (?:mal )?(?:rüber|zur seite)$".into(), "you're in the way"),
            (r"^play (?:me )?(?:the|that|my) (?:song|track|one) (?:(?:that )?i (?:always|usually|mostly|keep) (?:listen(?:ing)? to|play(?:ing)?|hear(?:ing)?)|i like (?:the )?most)$".into(), "play my most played song"),
            (r"^record (?:for )?the next (.+)$".into(), "record the screen for $1"),
            (format!(r"^mache? (?:das|es) {MAL}(?:nochmal|noch mal|noch einmal|wieder)$|^wiederhole? (?:das|es)$"), "do that again"),
            (format!(r"^(?:mache?|schließe?) {MAL}(?:den |die |das |all(?:e|es) |all (?:den|die|das) )?(?:(?:ganzen?|gesamten?) )?(?:kram|zeug|mist|programme|ganzen programme) {MAL}(?:zu|weg)$|^(?:close|shut) (?:down )?(?:the whole lot|all of (?:it|this|that|them)|the whole thing)$"), "close everything"),
            (r"^wie komme? ich (?:am (?:besten|schnellsten) )?(?:nach hause|heim)$".into(), "directions to home"),
            (r"^wie komme? ich (?:am (?:besten|schnellsten) )?(?:zum|zur|nach) (\S+)$".into(), "directions to $1"),
            (r"^how (?:do|can|would) (?:i|we) (?:best )?get to ((?:the )?(?:(?:nearest|closest|next) )?(?:(?:train|bus|railway|central|main|petrol|gas|police|subway) station|airport|hospital|city centre|city center|old town|swimming pool|supermarket|library|cinema|town hall|bus stop)(?: (?:in|of) \S+)?)$".into(), "directions to $1"),
            (r"^wie ?(?:viel|lange) habe? ich (heute|gestern|diese woche|letzte woche) (?:gezockt|gespielt|gedaddelt)$".into(), "wie lange habe ich $1 gespielt"),
            (format!(r"^(?:(?:zeige?|sage?) mir )?{MAL}was heute {MAL}(?:so |alles )?(?:ansteht|anliegt|los ist|auf dem plan steht)$"), "what's on my calendar today"),
            (format!(r"^(?:(?:zeige?|sage?) mir )?{MAL}was morgen {MAL}(?:so |alles )?(?:ansteht|anliegt|los ist|auf dem plan steht)$"), "what's on my calendar tomorrow"),
            (r"^habe? ich (?:irgend)?(?:et)?was verpasst$".into(), "what did I miss"),
            (format!(r"^was (?:frisst|braucht|verbraucht|nutzt|belegt) {MAL}(?:so viel|am meisten|den ganzen|meinen ganzen|meinen) (?:ram|arbeitsspeicher|speicher)$"), "what is using so much memory"),
            (format!(r"^was (?:frisst|braucht|verbraucht|nutzt|belegt) {MAL}(?:so viel|am meisten|die ganze|meine ganze) (?:cpu|prozessor|leistung|rechenleistung)$"), "what is using so much cpu"),
            (r"^(?:mache? )?alles (?:wieder )?rückgängig(?: machen)?$".into(), "undo everything"),
            (format!(r"^packe? {MAL}(?:das|dieses|den) (?:lied|song) {MAL}in (?:meine|die) playlist$"), "add this song to my playlist"),
            (format!(r"^packe? {MAL}(?:das|dieses|den) (?:lied|song) {MAL}in (?:meine|die) (.+?)[ -]playlist$"), "add this song to my $1 playlist"),
            (r"^merke? dir (?:mal |bitte )?(?:dass )?(\S+) am (.+) geburtstag hat$".into(), "$1 hat am $2 geburtstag"),
            (format!(r"^mache? {MAL}(?:den|meinen) timer {MAL}(?:weg|aus|zu)$"), "cancel the timer"),
            (format!(r"^(?:mache?|packe?|tu|gib) {MAL}(\S+ (?:minuten?|sekunden?|stunden?)) (?:mehr |extra |noch )?(?:drauf|dazu|obendrauf|länger)$"), "verlängere den timer um $1"),
            (format!(r"^schicke? (?:mir )?(?:das|es) {MAL}(?:an|auf|aufs) (?:(?:mein|das) )?handy$"), "send this to my phone"),
            (format!(r"^schicke? mir {MAL}(?:den|diesen) link(?: (?:an|auf|aufs) (?:(?:mein|das) )?handy)?$|^send me (?:the|this) link$"), "send this page to my phone"),
            (r"^schicke? (\S+) (?:den|diesen) link$".into(), "text $1 the link to this page"),
            (r"^(?:send|give) (him|her|them|\S{3,}) (?:the|this) link$".into(), "text $1 the link to this page"),
            (format!(r"^mache? {MAL}alle fenster {MAL}(?:klein|weg|runter)$"), "minimize all windows"),
            (format!(r"^mache? {MAL}(?:das|dieses) fenster {MAL}(?:weg|klein|runter)$"), "minimize this window"),
            (format!(r"^mache? dich {MAL}(?:unsichtbar|weg)$|^verstecke? dich$|^make yourself invisible$"), "hide yourself"),
            (format!(r"^höre? {MAL}weg$"), "don't listen for a moment"),
            (r"^(?:(?:its|thats|this is) )?(?:(?:much|way|far|still|really|a bit|a little|a little bit) )?too bright$".into(), "make the screen darker"),
            (r"^(?:(?:its|thats|this is) )?(?:(?:much|way|far|still|really|a bit|a little|a little bit) )?too dark$".into(), "make the screen brighter"),
            (r"^(?:check|look up|find out|tell me) when (?:my|the) next (test|exam|lesson|class) is$".into(), "when is my next $1"),
            (r"^(?:im |i am |ich bin )(?:so |really |getting )*(?:tired|sick|bored) of this (?:song|track|music)$|^ich kann (?:das|dieses) lied nicht mehr hören$".into(), "next song"),
            (r"^(?:(?:ugh|oh no|no|argh) )?not this (?:song|one) again$".into(), "next song"),
            (r"^something (calmer|quieter|softer|faster|heavier|happier|sadder|different)$".into(), "play something $1"),
            (r"^what was the song before(?: this(?: one| song)?)?(?: called)?$".into(), "what was the last song"),
            (r"^put (?:something|some music|music) on for (.+)$".into(), "play music for $1"),
            (r"^what happened in the world(?: today)?$".into(), "what's the news"),
            (r"^why is everything so slow(?: right now| today)?$|^my (?:pc|computer) is (?:frozen|(?:so |really |very )?slow|lagging)$".into(), "why is my pc so slow"),
            (r"^im running out of (?:space|storage|disk space)$".into(), "what is taking up my disk space"),
            (r"^(?:youre|you are) (?:talking|speaking) (?:way )?too fast$".into(), "talk slower"),
            (r"^(?:youre|you are) (?:talking|speaking) (?:way )?too slow(?:ly)?$".into(), "talk faster"),
            (r"^show me (?:everything|all) (?:thats|that is|i have) open$|^show me all my windows$".into(), "which windows are open"),
            // (His own orb steps aside; it is no window to put away.)
            (r"^(?:get|move|put) (?:(?:the|your) )?(?:orb|core|yourself|you|jai) out of (?:the|my) way$".into(), "move the orb out of the way"),
            (r"^(?:get|move|put) (.+?) out of (?:the|my) way$".into(), "minimize $1"),
            (r"^what (?:was i doing|did i have open|was i working on) (yesterday|this morning|last night)$".into(), "what did I do $1"),
            (r"^what day(?: of the week)? is my birthday(?: on)?(?: this year| next year)?$".into(), "when is my birthday"),
            (r"^(?:give|tell|show) me something to laugh(?: about)?$|^make me laugh$".into(), "tell me a joke"),
            (r"^is my phone (?:fully )?(?:charged|full|empty|charging)$".into(), "what's my phone's battery"),
            (r"^((?:did|was) (?:anyone|anybody|someone|somebody) .*my room|who was in my room) today$".into(), "$1"),
            (r"^read (?:me )?(?:the|this) (?:article|page|website|site)(?: to me)?(?: out loud| aloud| out)?$".into(), "read this page to me"),
            (r"^help me (?:to )?(?:study|learn|revise|prepare) for (?:my |the )(.+? )?(test|exam)$".into(), "make a study plan for my ${1}$2"),

            (r"^where (?:is|did i (?:put|leave|lose)) my phone (?:and )?(?:can|could) you (?:please )?(?:ring|call) it$|^(?:make|let) my phone ring$|^wo ist mein handy (?:und )?(?:kannst du es |lass es )(?:anrufen|klingeln)(?: lassen)?$".into(), "ring my phone"),
            (r"^(?:find|get|bring up|open)(?: me)? ((?:that|the|those|my) (?:pictures?|photos?|pics?|screenshots?)(?: that)? (?:i|we) (?:took|made|shot) .+)$".into(), "show me $1"),
            (r"^(?:make|size|resize) this window (?:to )?half (?:of )?(?:the|my) (?:screen|monitor)$".into(), "put this window on the left half"),
            (r"^(?:how long (?:is it )?(?:until|till|before) my (?:next )?alarm(?: rings| goes off)?|(?:when|what time) do i (?:have to|need to|must) (?:get|wake) up(?: tomorrow)?|wann muss ich(?: morgen)? aufstehen|wann klingelt mein wecker)$".into(), "when is my next alarm"),
            (r"^pause (?:the )?(?:hand control|gestures?(?: control)?)(?: (for .+))?$".into(), "turn off hand control $1"),
            (r"^(?:find|search for|look for|where is|wheres) my (?:file|document) (?:called|named) (.+)$".into(), "find the file $1"),
            (r"^(?:find|search for|look for|where is|wheres) my ((?:\S+ ){0,3}(?:essay|presentation|document|pdf|paper|report|spreadsheet|slides|application|cv|letter))$".into(), "find the file $1"),
            (r"^rewind$|^spule? zurück$".into(), "rewind ten seconds"),
            (r"^(?:(?:spiele?|mach|starte) (?:das lied|den song|es|das) )?(?:noch(?: ?mal)? |nochmals |wieder )?von (?:vorne?|anfang)(?: an)?$".into(), "start this song over"),
            (r"^open (?:the |my )?(\S+(?: \S+)?) on the (left|right) (?:monitor|screen) and (?:the |my )?(\S+) on the (left|right) (?:one|monitor|screen)$".into(), "open $1 on the $2 monitor and open $3 on the $4 monitor"),
            (r"^turn (?:it|them|everyone|everybody|all of them) (up|down)(?: a (?:bit|little))? in (?:the )?(?:discord|call)$".into(), "turn discord $1"),
            (r"^(?:tell me|let me know|say so) when (github|discord|youtube|steam|twitch|spotify|netflix|reddit|wikipedia|google|whatsapp|webuntis|itslearning|roblox|\S+\.\S+) (?:is|comes|goes) online$".into(), "tell me when $1 is back online"),
            (r"^(?:where(?: is|s) )?(?:the |my )?(?:internet|wifi|wlan|network|connection)(?: connection)? (?:is(?: not|nt)|doesnt|does not|isnt) (?:working|work|there)(?: anymore)?$|^(?:the |my |das )?(?:internet|wifi|wlan) (?:is (?:down|broken|gone|dead)|geht nicht|ist weg)$".into(), "is my internet working"),
            (r"^(?:(?:no|keine) )?(?:more )?(?:games|gaming|playing|spiele)(?: anymore| mehr)? (?:after|past|nach) (.+)$|^(?:dont|do not) let me (?:play|game)(?: any ?more| longer)? (?:after|past) (.+)$|^stop me(?: from (?:playing|gaming))? at (.+)$".into(), "remind me at $1$2$3 to stop playing"),
            (r"^(?:keep an eye on|watch|look after) (?:the|my) print(?:er)?$".into(), "tell me when the print is finished"),
            (r"^(?:whats|what is) planned for later$|^was ist für später geplant$".into(), "what have you planned"),
            (r"^(tomorrow(?: morning| afternoon| evening| night)?|(?:on |next )?(?:mon|tues|wednes|thurs|fri|satur|sun)day|the day after tomorrow) (tell me (?:what|when|which|if|whether|my|about my)\b.+)$".into(), "$2 $1"),
            (r"^sage? mir was ich (heute|morgen|übermorgen|am \S+tag|am mittwoch) (?:habe|vorhabe|zu tun habe)$".into(), "was habe ich $1 vor"),
            (r"^was habe ich (heute|übermorgen|am \S+tag|am mittwoch)$".into(), "was habe ich $1 vor"),
            (format!(r"^(?:send|show|give)(?: me)? an? (?:notification|alert|reminder) {TIME} that (.+)$"), "remind me $1 that $2"),
            (r"^(?:(?:show|give|open|zeige?)(?: me| mir)? |whats |what is |was ist )?(?:the |das |heutige |todays )?(?:nasa |wikipedia )?(?:picture|photo|image|bild|foto) (?:of the day|des tages)$".into(), "show me a picture of the day"),
            (r"^(?:show|give)(?: me)? todays (?:nasa |wikipedia )?(?:picture|photo|image)$".into(), "show me a picture of the day"),
            (r"^(?:hast du )?(?:lust|bock) auf (?:eine (?:partie|runde) )?schach$".into(), "lets play chess"),
            (r"^(?:are you )?(?:up|in the mood) for (?:a (?:game|round) of )?chess$".into(), "lets play chess"),
            (r"^(?:set|make|turn|change|paint) (?:the |my )?(?:wallpaper|background)(?: picture)? (?:to )?(?:plain |just |all |completely )?black$".into(), "remove the wallpaper"),
            (r"^(?:show|display|open)(?: me)? (?:a|the) (?:timer|countdown) (?:for|of) (.+?)(?: on (?:the|my) screen)?$".into(), "set a timer for $1"),
            (r"^(?:show|put|throw|pull|bring|give|get)(?: me)?(?: up)? (?:a|the) (.+?)[ -](second|minute|hour)s? (?:timer|countdown)(?: up)?(?: on (?:the|my) screen)?$".into(), "set a timer for $1 ${2}s"),
            (r"^((?:in|at|tomorrow at) (?:[\w:]+ ){1,4}?)(?:say|tell (?:me|us|everyone|everybody|them)|announce|let (?:me|us|everyone) know) that (.+)$".into(), "remind me ${1}that $2"),
            (r"^((?:in|at|tomorrow at) (?:[\w:]+ ){1,4}?)say (.+ (?:is|are|has|have|was|we|you|its|time)(?: .+)?|(?:happy|merry|good|goodnight|goodbye|hello|hi|welcome|cheers|congratulations)(?: .+)?)$".into(), "remind me ${1}that $2"),
            (r"^(?:show(?: me)?|bring up|pull up|open|give me) the (?:report on the weather|weather report)$".into(), "show me the weather"),
            (r"^how (?:long|much time)(?: is it| is left| left)? (?:until|till|to|before) (?:midnight on new years eve|new years eve at midnight)$".into(), "how long until new year"),
            (r"^(heute|morgen|übermorgen|am \p{L}+) (um .+?) wecken$".into(), "weck mich $1 $2"),
            (r"^(?:(um .+?) wecken|wecken (um .+))$".into(), "weck mich $1$2"),
            (r"^hausaufgaben? (?:für|bis|auf|zu) (morgen|übermorgen|(?:nächsten |zum )?(?:montag|dienstag|mittwoch|donnerstag|freitag|samstag|sonntag)) in (\p{L}+) (.+)$".into(), "hausaufgabe $2 $3 bis $1"),
            (r"^(?:ist|hat) mein (?:pc|rechner|computer) (?:online|(?:gerade )?internet|im internet|mit dem internet verbunden)$|^habe? ich (?:gerade )?internet$|^(?:is|does) my (?:pc|computer) (?:online|connected(?: to the internet)?|have internet)$".into(), "am i online"),
            (r"^(?:send|give) me (?:the|that|my) (?:last )?clip$|^send (?:the|that|my) (?:last )?clip to me$|^schicke? mir (?:den|meinen) (?:letzten )?clip$".into(), "send my last clip to my phone"),
            (r"^(?:record|film|save|make (?:a |me a )?(?:video|film|recording) (?:of|from)) (?:the |these |my )?party lyrics(?: as a (?:video|film))?$".into(), "export the party lyrics"),
            (r"^(?:show|open|bring up|check)(?: me)? (?:the|my) timers?$|^zeige?(?: mir)? (?:den|meinen) timer$".into(), "how much time is left on the timer"),
            (r"^(?:remember|note|add|write down|save|keep) (?:my|a|this|the) new years resolution(?: that| is)?(?: i (?:will|want to|should))?(?: to)? (.+)$".into(), "my new years resolution is to $1"),
            (r"^wake me (?:up )?(tomorrow|on \p{L}+) (\S+ minutes|an hour|half an hour) (later|earlier)$".into(), "wake me $2 $3 $1"),
            (r"^(?:show|list|open)(?: me)? (?:my |the )?(?:flash ?cards|(?:flash ?card |vocabulary )?decks)$|^(?:which|what) (?:flash ?cards|(?:flash ?card |vocabulary )?decks) do i have$|^zeige?(?: mir)? meine karteikarten$".into(), "how many flashcards are due"),
            (r"^(?:is|are) (?:anyone|anybody|someone|somebody|any friends) in (?:my|the|our) (?:discord )?call$|^ist (?:jemand|wer) im (?:call|anruf)$".into(), "who is in my call"),
            (r"^(?:where (?:are|is)|wheres|wo sind) (?:my|meine) (downloads|documents|pictures|photos|screenshots|videos)(?: folder)?$".into(), "open my $1 folder"),
            (r"^(?:open|pull|bring|put|throw)(?: up)? (?:me )?(?:the |a )?(?:weather|forecast)(?: report| forecast)? (?:in|for) (.+)$".into(), "show me the weather in $1"),
            (r"^(?:open|pull|bring|put|throw)(?: up)? (?:me )?(?:the |a )?(?:weather|forecast)(?: report| forecast)?$".into(), "show me the weather"),
            (r"^get rid of the (weather|news|notebook|calendar|settings)(?: card| window| panel| view)?$".into(), "hide the $1"),
            (r"^how many (?:kilometers|kilometres|km|miles) (?:is it|are there|is there|are|lie) (?:from|between) (.+?) (?:to|and) (.+)$".into(), "how far is it from $1 to $2"),
            (r"^wie viele (?:kilometer|km) (?:sind es |ist es |liegen )?(?:von|zwischen) (.+?) (?:nach|bis|und) (.+)$".into(), "wie weit ist es von $1 nach $2"),
            (r"^is (?:my |the )?(?:pc|computer|system|everything) (?:secure|safe)$".into(), "is my network secure"),
            (r"^(?:open|show|bring|pull)(?: up| me)? (?:a|the) (?:world )?map(?: of the world)?$".into(), "open the earth"),
            (r"^(?:the )?lyrics are (?:a bit |a little |too )*ahead$".into(), "the lyrics are too early"),
            (r"^(?:make |move |shift |put )?(?:the )?lyrics (?:are )?half a second (?:too )?(late|early|earlier|later|behind|ahead)$".into(), "the lyrics are 500 milliseconds $1"),
            (r"^(?:make |move |shift |put )?(?:the )?lyrics (?:are )?(?:a|one) second (?:too )?(late|early|earlier|later|behind|ahead)$".into(), "the lyrics are 1000 milliseconds $1"),
            (r"^(?:(?:change|switch) the party (?:style|look)|(?:another|a different|next) party (?:style|look))$".into(), "next lyrics style"),
            (r"^(?:(?:start|show|open|play|put on)(?: me)? )?(?:the )?party lyrics on (?:the |my )?(second|third|other|left|right|main|primary) (?:monitor|screen)$".into(), "put the party lyrics on the $1 monitor"),
            (r"^(?:(?:start|show|open|play|put on)(?: me)? )?(?:the )?party lyrics on (?:monitor|screen) (one|two|three|1|2|3)$".into(), "move the party lyrics to monitor $1"),
            (r"^play (?:the|that|a) (?:song|track|music|songs|tracks)(?: that)? (?:i (?:heard|listened to|played) |from )(yesterday(?: morning| evening| afternoon| night)?|last (?:night|evening|week|weekend)|this (?:morning|afternoon))$".into(), "play what I listened to $1"),
            (r"^play (?:the|this|that) (?:whole )?album (?:again|once more|one more time|from the (?:start|beginning))$".into(), "play this album"),
            (r"^(?:stop|pause) (?:after|when) (?:this|the) (?:song|track)(?: is over| ends| is done)?$".into(), "stop the music after this song"),
            (r"^record (the last .+)$".into(), "save $1"),
            (format!(r"^(?:take a )?(?:screenshot|picture) (?:of )?{GAME}$"), "take a screenshot of this window"),
            (r"^(?:find|show me|where is|wheres) the (?:file|thing) (?:that )?i downloaded (yesterday|today|last week|this morning|last)$".into(), "what did I download $1"),
            (r"^where did i (?:(?:save|store) (?:the |my )?(?:file )?|put (?:the |my )?file )(.{3,40})$".into(), "find the file $1"),
            (r"^read (?:it |this |that )?(?:a bit |a little )?(faster|slower)$".into(), "talk $1"),
            (r"^(?:which|what) (?:lessons?|class(?:es)?|periods?) (?:was|were|got) cancell?ed(?: (today|tomorrow|this week))?$".into(), "is anything cancelled ${1:today}"),
            (r"^(?:which|what) (?:lessons?|class(?:es)?|periods?) (?:is|are) cancell?ed (today|tomorrow|this week)$".into(), "is anything cancelled $1"),
            (r"^(?:(?:was|were) (?:a|any|some|one)|is (?:a|one))(?: of my)? (?:lessons?|class(?:es)?|periods?) cancell?ed(?: (today|tomorrow|this week))?$".into(), "is anything cancelled ${1:today}"),
            (r"^how (?:long|much longer) (?:is|does|will) (?:the |my )?timer (?:still )?(?:going|run|running|take|last|go)(?: for| on)?$".into(), "how long is left on the timer"),
            (r"^how (?:long|much longer) (?:is|does|will) (?:the |my )?(.+?) timer (?:still )?(?:going|run|running|take|last|go)(?: for| on)?$".into(), "how long is left on the $1 timer"),
            (r"^wake me(?: up)? ((?:\S+ ){1,3}?(?:minutes?|hours?)) (later|earlier)$".into(), "set my alarm $1 $2 next time"),
            (r"^wake me(?: up)? ((?:\S+ ){1,3}?(?:minutes?|hours?)) (later|earlier) tomorrow$".into(), "set my alarm $1 $2 tomorrow"),

            (r"^what (?:happened|is happening|is going on|happens) in ([a-z ]{3,24}?)(?: today| right now| at the moment)?$".into(), "news from $1"),
            (r"^(?:how is|hows|how does) (?:my |the )?(?:3d )?print(?:er)? (?:doing|going|getting on|look|looking)$".into(), "printer status"),
            (r"^(?:what did|did) ([a-z]+) (?:text(?: me| us)?|(?:write|message) (?:me|us))(?: back)?$".into(), "read me the messages from $1"),
            (format!(r"^(?:start|open|launch|continue) (?:{GAME} (?:that )?i (?:last played|played last|played yesterday|was playing)|(?:the |my )?last game(?: i played| again)?|(?:the )?same game(?: again)?)$"), "start the last game"),
            (r"^(?:who called|did anyone call|did someone call|who tried to call)(?: me)?$".into(), "what did I miss"),
            (r"^i (?:cant|cannot|can not|can barely|can hardly) hear (?:my )?(?:friends|the others|them in discord|anyone in discord)$".into(), "turn Discord up"),
            (r"^(?:which|what) (?:speakers?|headphones|output) (?:am i using|are (?:you|we) using|is (?:on|active|in use))$".into(), "which audio device am I using"),
            (r"^(?:set (?:the )?|make (?:the )?)?(?:normal volume|volume (?:back )?to normal|volume normal)$".into(), "set the volume to 50 percent"),
            (r"^play (\S+) (?:more )?(?:songs|tracks),? (?:and )?then (?:stop|pause)(?: the music| it)?$".into(), "stop the music after $1 songs"),
            (r"^(?:play )?(?:just )?one more song,? (?:and )?then (?:stop|pause)(?: the music| it)?$".into(), "stop the music after two songs"),
            (r"^(?:stop|pause) (?:playing|the music|playback|music) (?:after|in) (?:another |the next )?(\S+) (?:more )?(?:songs|tracks)$".into(), "stop the music after $1 songs"),
            (r"^skip this (?:song|one) and the next(?: one)?$".into(), "skip two songs"),
            (r"^when i (?:come|get|am|im) back,? (?:continue|resume|go on with) (?:the |my )?music$".into(), "resume the music when I come back"),
            (r"^if it (?:rains|is raining|is going to rain) tomorrow,? remind me to ((?:\S+ ){1,8}?\S+)$".into(), "remind me tomorrow morning to $1 if it rains"),
            (r"^undo (?:everything|all)(?: (?:of )?(?:that|this|it))?(?: you(?: have|ve)? just did)?$".into(), "undo that"),
            (r"^(?:what(?: game)? should i play|(?:suggest|recommend) (?:me )?a game)(?: now| next| today)?$".into(), "which games haven't I played"),
            (r"^(?:start|set) (?:a |an |the )?(?:timer for )?(\S+?)[ -](minute|hour)s?(?: timer)? and (.+) when (?:its|it is|the timer is|that is) (?:done|over|up|finished|through)$".into(), "set a timer for $1 ${2}s and in $1 ${2}s $3"),
            // ("Close the game in ten minutes and shut down the PC": the time is said of both.)
            (format!(r"^((?:close|quit|end|stop|pause|mute|turn off|switch off|kill) .{{2,40}}?) {TIME} and (?:then )?({POWER})$"), "$2 $1 and $3"),
            (format!(r"^({POWER}) {TIME} and (?:then )?((?:close|quit|end|stop|pause|mute|save) .{{2,40}})$"), "$2 $3 and $1"),
            (r"^when did i last (?:take|have) a break$|^when was my last break$|^wann (?:habe|hab) ich (?:zuletzt|das letzte mal) (?:eine )?pause gemacht$".into(), "how long have I been at the PC"),
            (r"^how much screen ?time (?:did i have|have i had|do i have)(?: (?:so far|already))?( today| yesterday| this week| last week)$".into(), "how long was I at the PC$1"),
            // The same in German.
            (format!(r"^(mache?|schließe?|beende|stoppe?|pausiere?|schalte?|stelle?) {ZEIT} (.{{2,40}}?) und (?:dann )?({STROM})$"), "$2 $1 $3 und $4"),
            (format!(r"^(mache?|schließe?|beende|stoppe?|pausiere?|schalte?|stelle?) (.{{2,40}}?) {ZEIT}( zu| aus| ab)? und (?:dann )?({STROM})$"), "$3 $1 $2$4 und $5"),
            (format!(r"^(fahre?|schalte?|sperre?|starte) ((?:den |meinen )?(?:pc|rechner|computer)) {ZEIT}( \S+)? und (?:dann )?((?:mache?|schließe?|beende|stoppe?|pausiere?|speichere?) .{{2,40}})$"), "$3 $5 und $1 $2$4"),
            (r"^wenn es morgen regnet,? erinnere? mich (.+)$".into(), "erinner mich morgen früh $1 wenn es regnet"),
            (r"^spiele? (?:für )?eine halbe stunde(?: lang)? musik$".into(), "play music for half an hour"),
            (r"^spiele? (?:für )?(\S+) minuten(?: lang)? musik$".into(), "play music for $1 minutes"),
            (r"^spiele? (?:für )?(?:eine|1) stunde(?: lang)? musik$".into(), "play music for one hour"),
            (r"^spiele? (?:für )?(\S+) stunden(?: lang)? musik$".into(), "play music for $1 hours"),
            (r"^(?:verschiebe?|verlege?) (?:meinen|den) termin auf (.+)$".into(), "move my appointment to $1"),
            (r"^lies (?:mir )?(?:meine |die )?letzte e?[ -]?mail(?: vor)?$".into(), "read my last email"),
            (r"^wie lange (?:ist es |dauert es |sind es )?(?:noch )?bis (?:zu |zum |zur )?(weihnachten|heiligabend|silvester|neujahr|ostern|pfingsten|halloween|nikolaus)$".into(), "wie viele tage sind es noch bis $1"),
            (r"^wie lange (?:spiele?|zocke?) ich (?:heute )?schon$".into(), "how long have I been playing"),
            (r"^überrasche? mich(?: mit musik)?$".into(), "surprise me"),
            (r"^(?:starte?|mache?|lass uns) (?:mal )?(?:ein )?quiz(?: machen| spielen)?$".into(), "start a quiz"),
            (r"^mache? (?:das|dieses|mein) fenster (?:ganz )?(?:groß|maximal|so groß wie möglich)$".into(), "maximize this window"),
            (r"^(?:mache?|schalte?|stelle?) (?:den )?(?:dunkelmodus|dunklen modus|dark mode|darkmode) (?:an|ein)$".into(), "turn on dark mode"),
            (r"^(?:mache?|schalte?|stelle?) (?:den )?(?:dunkelmodus|dunklen modus|dark mode|darkmode) (?:ab|aus)$".into(), "turn off dark mode"),
            (r"^(?:stelle?|mache?|schalte?) (bis .{2,20}?|für .{2,20}?) (?:auf )?nicht stören(?: ein| an)?$".into(), "schalt nicht stören $1 ein"),
            (r"^(?:hörst|verstehst) du mich(?: noch| jetzt)?$".into(), "can you hear me"),
            (r"^wechs(?:le|el)e? (?:zum|zu dem) (?:anderen|vorigen|letzten) fenster$".into(), "switch to the other window"),
            (r"^spiele? (?:das|die|den) (?:lied|lieder|song|songs|musik|titel) (?:von|vom) gestern$".into(), "play what I listened to yesterday"),
            (r"^spiele? (?:das|die|den) (?:lied|lieder|song|songs|musik|titel) (?:von|vom) gestern abend$".into(), "play what I listened to yesterday evening"),
            (r"^spiele? (?:das|dieses) album (?:nochmal|noch mal|noch einmal|von vorne?|von anfang an)$".into(), "play this album"),
            (r"^(?:stopp?e?|pausiere?|halte?|hör auf|mach schluss) nach (?:diesem|dem) (?:lied|song|titel)(?: an| auf)?$".into(), "stop the music after this song"),
            (r"^(?:mache?|setze?|stelle?|spiele?|lege?) (?:das|dieses|den|diesen) (?:lied|song|titel) (?:auf|in) (?:dauerschleife|endlosschleife|der schleife|schleife|wiederholung|repeat)$".into(), "put this song on repeat"),
            (r"^(?:ich höre? (?:meine freunde|die anderen) (?:nicht|kaum)|ich kann (?:meine freunde|die anderen) (?:nicht|kaum) hören)$".into(), "turn Discord up"),
            (r"^(?:starte?|öffne|spiele?) (?:das letzte spiel|das spiel (?:von gestern|das ich (?:zuletzt|als letztes|gestern) gespielt habe))$".into(), "start the last game"),
            (r"^(?:mache?|nimm|schieße?) (?:einen |ein |nen )?(?:screenshot|bildschirmfoto|bild) (?:vom|von dem|von meinem) spiel(?: auf)?$".into(), "take a screenshot of this window"),
            (r"^öffne (?:die (?:zu)?letzte heruntergeladene datei|den letzten download|meinen letzten download)$".into(), "open the last download"),
            (r"^wo (?:habe|hab) ich (?:die |das |den |meine |meinen |mein )?(.{3,40}?) (?:gespeichert|abgespeichert|abgelegt|hingespeichert)$".into(), "find the file $1"),
            (r"^was (?:habe|hab) ich gestern (?:heruntergeladen|runtergeladen|gedownloadet)$".into(), "what did I download yesterday"),
            (r"^was (?:habe|hab) ich heute (?:heruntergeladen|runtergeladen|gedownloadet)$".into(), "what did I download today"),
            (r"^fasse? (?:mir )?(?:die|diese) (?:seite|webseite|website) (?:kurz )?zusammen$".into(), "summarise this page"),
            (r"^übersetze? (?:mir )?(?:das )?was ich kopiert habe$".into(), "translate what I copied"),
            (r"^wann (?:fängt|beginnt|geht) (?:die |meine )?schule morgen (?:an|los)$|^wann (?:fängt|beginnt|geht) morgen (?:die |meine )?schule(?: an| los)?$|^wann muss ich morgen (?:in der|in die|zur) schule(?: sein)?$".into(), "when does school start tomorrow"),
            (r"^wie lange (?:läuft|geht|dauert|braucht) der (.+?)[ -]?timer noch$".into(), "how long is left on the $1 timer"),
            (r"^wecke? mich (\S+) minuten (später|früher)(?: als sonst)?$".into(), "set my alarm $1 minutes $2 next time"),
            (r"^wecke? mich morgen (\S+) minuten (später|früher)(?: als sonst)?$".into(), "set my alarm $1 minutes $2 tomorrow"),
            (r"^ich (?:gehe?|bin|muss) (?:mal )?(?:kurz|schnell|eben) (?:mal )?(?:weg|afk|raus|aufs klo|was essen)$|^bin (?:gleich|kurz|sofort) (?:wieder da|weg|afk)$".into(), "I'll be right back"),
            (r"^was ist (?:heute |gerade |gestern )?in ([a-zäöü]{4,20}) (?:heute |gerade |gestern )?(?:passiert|los|geschehen)$".into(), "Nachrichten aus $1"),
            (r"^(?:rede?|sprich|sprech) (?:bitte )?(?:etwas |ein bisschen |mal )?(langsamer|schneller)$".into(), "talk $1"),
            (r"^wie (?:weit|läuft) (?:ist )?(?:der|mein) (?:3d[ -]?)?druck(?:er)?$".into(), "printer status"),
            (r"^wie lange (?:druckt|braucht) (?:er|der drucker|mein drucker) noch$|^wann ist (?:der|mein) druck fertig$".into(), "how long does the print still take"),
            (r"^(?:starte |öffne |zeig(?:e)? |mach(?:e)? )?(?:die )?party lyrics auf (?:dem|den|meinem|meinen) (zweiten|dritten|anderen|linken|rechten) (?:monitor|bildschirm)$".into(), "put the party lyrics on the $1 monitor"),
            (r"^wie lange (?:ist es |dauert es )?(?:noch )?bis (?:zum |zu den |zu |zur )?(wochenende|montag|dienstag|mittwoch|donnerstag|freitag|samstag|sonntag|weihnachten|silvester|ostern)$".into(), "wie viele tage bis $1"),
        ]
        .into_iter()
        .map(|(said, meant)| (said, OnceLock::new(), meant));
        let rows: Vec<_> = rows.collect();
        (crate::pattern::all_of(&rows.iter().map(|(said, ..)| said.clone()).collect::<Vec<_>>()), rows)
    });
    // ("Say happy new year on the TV at midnight", "wish everyone in the call a happy new year at midnight": said there, at
    // the turn of the year whatever midnight he names, and no reminder for him.)
    static THERE: LazyLock<Regex> = LazyLock::new(|| {
        re(r"\b(?:on (?:(?:the|my|our) )?(?:tv|telly|television)|(?:in|into) (?:(?:the|my|our) )?(?:(?:discord |voice )?call|discord)|downstairs|(?:im|am|auf dem) (?:discord|call|anruf|fernseher)|unten)\b")
    });
    static MIDNIGHT: LazyLock<Regex> = LazyLock::new(|| {
        const DAY: &str = r"(?:tonight|tomorrow(?: night)?|on new years eve|heute|morgen|an silvester)";
        re(&format!(r"(?:^| )(?:{DAY} )?(?:at midnight|um mitternacht)(?: {DAY})?(?: |$)"))
    });
    let there = THERE.is_match(s);
    if there && ["happy new year", "neues jahr"].iter().any(|wish| s.contains(wish)) && MIDNIGHT.is_match(s) && ![" and ", " und ", " then ", "januar"].iter().any(|other| s.contains(other)) {
        return Some(format!("on 1 january at midnight {}", MIDNIGHT.replace(s, " ").trim()));
    }
    let (said, pattern, meant) = &SAID.1[SAID.0.matches(s).iter().next()?];
    if there && meant.starts_with("remind me") {
        return None;
    }
    let said = pattern.get_or_init(|| re(said));
    // ("${1:today}": what he left out.)
    let named = said.captures(s)?.get(1).map(|m| m.as_str());
    // ("Did anyone message me?", "what happened in my room?": no name.)
    if ["read me the messages", "news from"].iter().any(|begin| meant.starts_with(begin)) && named.and_then(|name| name.split(' ').next()).is_some_and(|name| "anyone anybody someone somebody everyone he she they you it we i my the this that our your his her here there".split(' ').any(|no| no == name)) {
        return None;
    }

    let wording = said.replace(s, meant.replace("${1:today}", named.unwrap_or("today")).as_str()).into_owned();
    // ("Wish me luck", "tell everyone good night": no message to anybody.)
    if meant.contains("text $1") && named.is_some_and(|name| name.split(' ').any(|who| "me us you everyone everybody all guys people them it that this".split(' ').any(|no| no == who))) {
        return None;
    }
    // (What he named in German, where the wording is English.)
    const GERMAN: [(&str, &str); 19] = [
        ("später", "later"), ("früher", "earlier"), ("langsamer", "slower"), ("schneller", "faster"), ("zweiten", "second"), ("dritten", "third"), ("anderen", "other"), ("linken", "left"), ("rechten", "right"),
        ("zwei", "2"), ("drei", "3"), ("fünf", "5"), ("zehn", "10"), ("fünfzehn", "15"), ("zwanzig", "20"), ("dreißig", "30"), ("vierzig", "40"), ("fünfundvierzig", "45"), ("sechzig", "60"),
    ];
    let english = |word: &str| GERMAN.iter().find(|(german, _)| *german == word).map_or(word.to_string(), |(_, english)| english.to_string());
    Some(if ["set my alarm", "talk ", "put the party"].iter().any(|begin| wording.starts_with(begin)) { wording.split(' ').map(english).collect::<Vec<_>>().join(" ") } else { wording })
}

/// What his rules take for another thing, each of them an order of every day: "kill the lights" ended a program of that
/// name, "repeat the last song" told his last reply once more, "go to the next episode" looked for a window.
fn mistaken(s: &mut Said) -> Option<String> {
    if s.has("light|lights") && s.has("kill|bring up|minimize|minimise") {
        s.take("minimize|minimise").then(|| s.take("the"));
        return light(s).or_else(|| s.done().then(|| "dim the lights".into()));
    }
    if s.has("repeat|replay") && s.take("last song|previous song|last track|previous track") {
        s.take("repeat|replay|once more|again|one more time");
        return s.done().then(|| "play the previous song".into());
    }
    if s.take("next episode|next video|next podcast|next clip") {
        s.take("go|skip|jump|switch|move|play|start|on|over|show|open");
        return s.done().then(|| "next song".into());
    }
    if s.has("switch|change|go|jump|move") && s.take("playlist") {
        s.take("switch|change|jump|move|over|back");
        return s.name("to").map(|name| format!("play my {name} playlist"));
    }
    if s.take("playing again|music again|continue playing|resume playing") {
        s.take("start|continue|resume|music|on");
        return s.done().then(|| "resume the music".into());
    }
    if s.take("look like|looks like|looking like") && s.take("what|how|whats|hows") {
        let day = day(s)?;
        s.take("schedule|calendar|agenda|plan|day|going|looking");
        return s.done().then(|| format!("what do I have {day}"));
    }
    // ("Take a note of this page" noted "of this page".)
    if s.has("note") && s.has("take|make") && s.take("this page|this article|this site|this website|this tab|this link|this video") {
        return s.take("take a note of|make a note of|take note of").then(|| s.done().then(|| "save this page".into())).flatten();
    }
    // (It was read as a rule for whenever "did I" starts.)
    if s.take("when did i start|since when have i been|since when am i") && s.take("playing|gaming") {
        return s.done().then(|| "how long have I been playing".into());
    }

    // ("Make the voices in Discord louder", "lower my voice chat".)
    if s.has("voices|voice chat|call|friends|guys|discord") && s.take("voices in|voice chat|friends in|guys in|people in|voices|everyone in") {
        s.take("discord|call|voice chat");
        let up = s.take("louder|raise|up|increase");
        if up || s.take("quieter|softer|lower|down|decrease|reduce") {
            s.take("make|turn|my|the");
            return s.done().then(|| format!("turn discord {}", if up { "up" } else { "down" }));
        }
        return None;
    }
    // ("Mark my calendar for therapy on Tuesday at eleven": he read the calendar out.)
    if s.has("mark|block") && s.has("calendar|schedule|agenda") {
        return calendar(s);
    }
    (s.take("what|whats") && s.take("current temperature") && s.done()).then(|| "what's the temperature outside".into())
}

/// Every sentence that is read here has one of these words: without one it costs a look and nothing more.
static THINGS: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    const ALL: &str = "note|voices|voice|friends|guys|gaming|alarm|alarms|wake|waking|awake|woken|wakeup|up|alert|buzz|list|lists|grocery|groceries|todo|tasks|chores|todos|dos|appointment|appointments|event|events|meeting|meetings|engagement|engagements|commitments|obligations|plans|calendar|calender|calendars|schedule|schedules|agenda|planner|diary|itinerary|program|programme|doing|planned|scheduled|anything|anywhere|happening|going|supposed|date|dates|day|weekday|time|hour|clock|umbrella|umbrellas|raincoat|coat|galoshes|boots|wellies|poncho|slicker|jacket|sweater|hoodie|gloves|scarf|hat|pullover|cardigan|fleece|mittens|clothes|sunglasses|glasses|sunscreen|sunblock|shades|rain|raining|rainy|rains|shower|showers|rainfall|drizzle|precipitation|wet|snow|snowing|snowy|snows|snowfall|sunny|sunshine|sun|skies|wind|windy|winds|cloudy|clouds|overcast|foggy|fog|humid|humidity|storm|stormy|thunderstorm|thunderstorms|storms|cold|chilly|freezing|cool|frosty|frost|hot|warm|mild|scorching|heat|temperature|temperatures|temp|weather|forecast|climate|song|songs|track|music|tune|piece|melody|singing|playing|artist|singer|band|volume|sound|audio|loudness|speaker|speakers|louder|quieter|softer|light|lights|lighting|lamp|lamps|bulb|bulbs|room|house|brighter|darker|episode|video|podcast|playlist|look|looks|looking";
    ALL.split('|').chain(ROOMS.split('|')).collect()
});

/// The sentence as his rules read it (lower case, without its marks, as the fast path keeps it), or None: not all of it
/// is understood. (`original`: the words as they were said, for the capitals of a name.) With it whether it goes before
/// what his rules make of the sentence.
pub fn plainly(s: &str, original: &str) -> Option<(String, bool)> {
    // ("Not the PC, turn off the TV", with nothing before it that this puts right.)
    static NOT_THAT: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:(?:no|nein|nee),? )?(?:not|nicht) ([\p{L}\d'’ ]{2,30}), (.+)$"));
    // (What he puts off or advises against is not done: "not yet, restart", "not until the download is done, shut down".)
    static NOT_YET: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:just )?(?:yet|until|till|before|unless|if|when|while|noch|bis|bevor|wenn|solange|an? \w+ idea|so fast|so schnell)\b"));
    static THE_END: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:(?:shut ?down|power (?:off|down)|turn off|switch off|restart|reboot|log ?(?:out|off)|quit|exit|close|end|stop|sleep|goodbye|bye)(?: (?:the (?:pc|computer|system)|yourself|now|please|jai|jay|j\.a\.i\.?|it))*|(?:fahr|starte?|schalte?|mach|beende)\b.*\b(?:herunter|runter|neu|dich|pc|computer|rechner)\b.*)[.!]?$"));
    if let Some(order) = NOT_THAT.captures(original).filter(|c| !NOT_YET.is_match(&c[1]) && !THE_END.is_match(&c[2])).map(|c| c[2].to_string()).filter(|order| crate::typos::begins_an_order(order)) {
        return Some((order, true));
    }
    if let Some(wording) = in_other_words(s) {
        return Some((crate::german::as_said(&wording, original), true));
    }
    let w: Vec<&str> = s.split([' ', '-']).filter(|word| !word.is_empty()).collect();
    if !(2..=20).contains(&w.len()) || !w.iter().any(|word| THINGS.contains(word)) {
        return None;
    }
    let said = Said { used: vec![false; w.len()], idle: w.iter().map(|word| IDLE.split('|').any(|idle| idle == *word)).collect(), w, articles: ARTICLES, no_name: NO_NAME };
    let (wording, sure) = mistaken(&mut said.clone()).map(|wording| (wording, true)).or_else(|| READS.iter().find_map(|read| read(&mut said.clone())).map(|wording| (wording, false)))?;
    Some((crate::german::as_said(&wording, original), sure)).filter(|(wording, _)| wording.to_lowercase().replace('\'', "") != s)
}

#[cfg(test)]
mod tests {
    /// A sweep of three hundred sentences as one says them: those he had not read, or read as something else (2027-01-02).
    #[test]
    fn as_one_says_it() {
        for (said, tool, part) in [
            ("play my liked songs", "control_music", "liked songs"),
            ("is my PC okay", "get_system_status", "{}"), ("how fast is my internet", "diagnose_network_and_ping", "full"),
            ("what size does the folder documents have", "file_helper", "documents"), ("make me a study plan for maths", "school_day", "study_plan"), ("time me", "create_or_update_widget", "stopwatch"),
            ("how much filament is left", "print_desk", "spools"), ("zeig mir den Drucker", "printer_link", "status"), ("mach Regen an", "focus_sounds", "rain"), ("make the video faster", "control_youtube", "150"),
            ("put the bitcoin price on my desktop", "screen_widgets", "bitcoin"), ("who wrote to me on discord", "check_all_communications", "{}"),
        ] {
            let to = crate::phrasings::route(said).map(|(tool, args)| format!("{tool} {args}")).unwrap_or_default();
            assert!(to.starts_with(tool) && to.contains(part), "{said}: {to}");
        }
        // (What the model puts into words is no call yet: how it is said there.)
        for (said, meant) in [
            ("how long does it take to school", "when do i have to leave for school"), ("wie lange brauche ich zur schule", "when do i have to leave for school"),
            ("das lied nochmal", "play that again"), ("nochmal das lied", "play that again"), ("mach das lied zu meinen favoriten", "add this song to my favourites"), ("mach ein foto vom bildschirm", "take a screenshot"),
            ("hör auf zuzuschauen", "stop watching"), ("wechsle das theme", "next theme"), ("was hat max geschrieben", "did max write to me"), ("mach den zweiten monitor aus", "turn off my second monitor"),
            ("whats the temperature of the nozzle", "how hot is the nozzle"), ("open the folder pictures", "open my pictures"), ("open my downloads folder", "open my downloads"),
            ("is school cancelled tomorrow", "do i have school tomorrow"), ("did my teacher cancel anything", "is anything cancelled"), ("what phase is the moon in", "whats the moon phase"),
            ("show me the way to musterstadt", "directions to musterstadt"), ("navigate to musterstadt", "directions to musterstadt"), ("zeig mir den weg nach musterstadt", "directions to musterstadt"),
            ("tidy up my windows", "arrange my windows"), ("take a break every 45 minutes", "remind me to take a break every 45 minutes"), ("what uses the most memory", "which program uses the most memory"),
            ("turn the brightness all the way up", "set the brightness to 100 percent"), ("maximum brightness", "set the brightness to 100 percent"), ("start my morning routine", "good morning"),
            ("how long does it take to get to the train station", "directions to the train station"), ("is the supermarket still open", "is the nearest supermarket open"),
        ] {
            assert_eq!(super::in_other_words(said).as_deref(), Some(meant), "{said}");
        }
        assert_eq!(super::in_other_words("das lied"), None);
    }

    /// Kinds of sentences that ten days of his log had and he did not read (2027-01-02).
    #[test]
    fn what_ten_days_had_missed() {
        let to = |said: &str| crate::phrasings::route(said).map(|(tool, args)| format!("{tool} {args}")).unwrap_or_default();
        for said in ["Set a timer for New Year", "show me a countdown until the new year", "start a clock to New Year's Eve"] {
            assert!(to(said).contains("new_year"), "{said}: {}", to(said));
        }
        for (said, tool, part) in [
            ("activate the aim trainer", "target_practice", "start"),
            ("connect to my 3D printer", "printer", "status"),
            ("paint my keys with your camera", "room_camera", "\"find\""),
            ("fight my wallet", "room_camera", "wallet"),
            ("next theme", "configure_interface", "next"),
        ] {
            assert!(to(said).contains(tool) && to(said).contains(part), "{said}: {}", to(said));
        }
        for said in ["turn off the phone", "restart my phone", "switch my iPhone off"] {
            assert!(!to(said).contains("phone_do"), "{said}: {}", to(said));
        }
        assert!(to(&crate::typos::imperative_after_name("connects to my TV")).contains("talk"));
        assert_eq!(crate::typos::normalize_user_input_typos("stop wathcing"), "stop watching");
        // What only sounds like one of them stays what it is.
        assert!(!to("set a timer for 5 minutes").contains("new_year"));
        assert!(!to("find a new year's party").contains("countdown"));
    }
    #[test]
    fn what_is_to_go_and_what_is_too_much() {
        for (said, meant) in [
            ("Remove the weather", "hide the weather"), ("Stop showing the weather and the clock", "hide the weather and the clock"), ("Take the news away", "hide the news"), ("Don't show the lyrics on the TV", "take the lyrics off the TV"),
            ("Turn off the desktop clock", "hide the clock"), ("Turn off the clock on the desktop", "hide the clock"), ("Mach die Uhr aus", "hide the clock"), ("Show the desktop clock", "show the clock on the desktop"),
            ("Turn off the PC sound", "mute the pc"), ("Mach den PC-Ton aus", "mute the pc"), ("Turn on the computer sound", "unmute the pc"), ("Turn off the sound on the PC", "turn off the sound"), ("Turn the music down on my computer", "turn the music down"),
            ("Turn off the PC screen", "turn off the screen"), ("Turn off the TV sound", "mute the TV"), ("TV sound on", "unmute the TV"), ("Get out of the call", "leave the call"), ("Stop playing chess", "close the chess"),
            ("Never mind the timer", "delete the timer"), ("Brich den Timer ab", "delete the timer"), ("Quiz beenden", "stop the quiz"), ("Mach die Lyrics aus", "turn off the lyrics"), ("Schalte die Party Lyrics aus", "turn off the party lyrics"),
            ("Turn off the red theme", "default theme"), ("Exit guest mode", "turn off guest mode"), ("Leave it as it is", "dont change anything"), ("I've had enough of the music", "stop the music"),
            ("Lock the PC the moment it's midnight", "lock the pc at midnight"), ("Once it's ten lock the PC", "at ten lock the pc"), ("Turn off the TV on the stroke of midnight", "turn off the tv at midnight"), ("When the new year starts play music", "at midnight play music"),
            ("Remind me ten to midnight to get ready", "remind me at 23:50 to get ready"), ("Remind me in a bit to eat", "remind me later to eat"), ("Wake me tomorrow morning", "wake me tomorrow"), ("Lock the PC in ten", "lock the pc in ten minutes"),
            ("Set a 5 and a 10 minute timer", "set a timer for 5 and 10 minutes"), ("How much longer on the timer", "how much time is left on the timer"), ("When's the timer up", "how much time is left on the timer"), ("Remind me what my alarm at seven is for", "what my alarm at seven is for"),
            ("The music is so loud", "the music is too loud"), ("This song is too loud", "the music is too loud"), ("The volume is too high", "turn the volume down"), ("The sound is so low", "turn the volume up"), ("The screen is really dark", "make the screen brighter"),
            ("It's too loud in here", "it's too loud"), ("Can we turn the TV off", "turn the tv off"), ("TV and lights off", "turn off the tv and the lights"), ("Turn off the TV too", "turn off the tv"), ("Turn of the lights", "turn off the lights"),
            ("I'm going for a shower", "I'm taking a shower"), ("Night light for two hours", "turn on night light for two hours"),
        ] {
            assert_eq!(known(said).map(|s| s.to_lowercase()).as_deref(), Some(meant.to_lowercase().as_str()), "{said}");
        }
        // (Songs, questions, conditions and orders of their own.)
        for other in [
            "Turn off the PC", "Turn off the lights on the TV", "Remind me what to buy at five", "Remind me who to call", "Tell me when it's midnight", "Play Once in a Lifetime", "Open Discord in two windows", "What is the weather", "Clear the weather cache",
            "Turn of the century", "It's too loud", "The screen is broken", "Turn off the theme music", "Show the clock", "Remove the weather widget from the TV", "How long until midnight",
        ] {
            let now = known(other);
            assert!(now.as_deref().is_none_or(|now| !["hide the", "mute the", "turn off the", "how long until midnight", "what to", "who to", "it's too loud", "default theme"].iter().any(|own| now.starts_with(own))), "{other}: {now:?}");
        }
    }

    use super::*;

    fn read(said: &str) -> Option<String> {
        plainly(&crate::intents::normalize_phrase(said), said).map(|(wording, _)| wording)
    }

    #[test]
    fn a_title_and_a_message_keep_their_words() {
        assert_eq!([read("How do I set an alarm?"), read("how can I set an alarm for tomorrow")], [None, None]);
        for whole in [
            "Text Max I'll be there in ten", "Send a message to Max saying dinner is in thirty", "Send Max a message saying meet me once it's eight", "Play Summer in 69", "Play Paris in ninety", "Play Come Midnight", "Play When It Strikes Twelve",
            "Play Once It's Ten", "Play At the Stroke of Midnight", "Play When the New Year Starts", "Set a two and a half minute timer", "Start a one and a half hour timer", "do not disturb for two hours",
        ] {
            assert_eq!(read(whole), None, "{whole}");
        }
        for (said, meant) in [
            ("Lock the PC in ten", "lock the pc in ten minutes"), ("Call Max in ten", "call max in ten minutes"), ("Play some music in ten", "play some music in ten minutes"),
            ("Lock the PC when it strikes twelve", "lock the pc at twelve"), ("Play Auld Lang Syne at the stroke of midnight", "play auld lang syne at midnight"), ("Turn off the lights when the new year starts", "turn off the lights at midnight"),
            ("Set a ten and a twenty minute timer", "set a timer for ten and twenty minutes"), ("Set a 10 minute and a 30 second timer", "set a timer for 10 minutes and set a timer for 30 seconds"),
            ("Cancel the seven o'clock alarm and set one for eight", "cancel the seven o'clock alarm and set an alarm for eight"), ("Lösche den Wecker um sieben und stell einen um acht", "lösche den wecker um sieben und stell einen wecker um acht"),
        ] {
            assert_eq!(read(said).map(|read| read.to_lowercase()).as_deref(), Some(meant), "{said}");
        }
    }

    /// Whole sentences that ended with the language model, or with the wrong order.
    #[test]
    fn what_comes_on_tv_is_looked_up() {
        let looks = |said: &str| known(said).is_some_and(|wording| wording.to_lowercase().starts_with("google w"));
        for said in [
            "What's on TV tonight?", "What's on TV on New Year's Eve?", "Show me what is on TV", "Was läuft an Silvester im Fernsehen?", "Was läuft heute Abend im Ersten?",
            "Wann kommt im Fernsehen Dinner for One?", "Wann kommt Dinner for One auf dem Fernseher?", "Wann kommt das Traumschiff im ZDF?", "When does the news start on ZDF?",
        ] {
            assert!(looks(said), "{said}: {:?}", known(said));
        }
        for said in ["When will the party lyrics start on the TV?", "When will you be on the TV?", "When does it start on TV?", "Wann kommt es im Fernsehen?", "When is it coming on TV?", "When will it be shown on TV?", "When is it going to be on TV?", "Wann kommt es wieder im Fernsehen?"] {
            assert!(!looks(said), "{said}");
        }
    }

    #[test]
    fn an_order_in_other_words_is_the_order_he_knows() {
        let day = |y, m, d| crate::look_back::of_the_year(chrono::NaiveDate::from_ymd_opt(y, m, d).unwrap());
        assert_eq!((day(2026, 12, 31), day(2027, 1, 1), day(2027, 1, 7), day(2027, 1, 8)), ("this year", "last year", "last year", "this year"));
        assert_eq!(in_other_words("is it midnight yet").as_deref(), Some("how long until midnight"));
        assert_eq!(in_other_words("what was my game of the year").unwrap(), format!("what did i play most {}", crate::look_back::of_the_year(chrono::Local::now().date_naive())));
        for (said, meant) in [
            ("Show me the gesture list", "which gestures do i have"),
            ("Noch mal von vorne", "start this song over"),

            ("Stop reading the news", "stop talking"),
            ("That's enough weather", "stop talking"),
            ("Hör auf die Nachrichten vorzulesen", "stop talking"),
            ("Halve the volume", "turn the volume down by half"),
            ("Change your colour", "change the theme"),
            ("Pause hand control for ten minutes", "turn off hand control for ten minutes"),
            ("No games after ten", "remind me at ten to stop playing"),
            ("Tell me when GitHub is online", "tell me when github is back online"),
            ("Spiel das Lied noch mal von vorne", "start this song over"),

            ("The lyrics are half a second late", "the lyrics are 500 milliseconds late"),
            ("Change the party style", "next lyrics style"),
            ("Party lyrics on the second monitor", "put the party lyrics on the second monitor"),
            ("Show the party lyrics on monitor two", "move the party lyrics to monitor two"),
            ("Play the song from yesterday evening", "play what i listened to yesterday evening"),
            ("Play the album again", "play this album"),
            ("Stop after this song", "stop the music after this song"),
            ("Record the last two minutes", "save the last two minutes"),
            ("Screenshot the game", "take a screenshot of this window"),
            ("Find the file I downloaded yesterday", "what did i download yesterday"),
            ("Where did I save the biology essay?", "find the file biology essay"),
            ("Which lessons were cancelled?", "is anything cancelled today"),
            ("Which lessons are cancelled tomorrow?", "is anything cancelled tomorrow"),
            ("How long is the pizza timer still going?", "how long is left on the pizza timer"),
            ("Wake me ten minutes later tomorrow", "set my alarm ten minutes later tomorrow"),
            ("What happened in Germany today?", "news from germany"),
            ("How is my printer doing?", "printer status"),
            ("Start the game I played last", "start the last game"),
            ("I can't hear my friends", "turn discord up"),
            ("Play three songs and then stop", "stop the music after three songs"),
            ("One more song and then stop the music", "stop the music after two songs"),
            ("Skip this song and the next one", "skip two songs"),
            ("When I come back continue the music", "resume the music when i come back"),
            ("If it rains tomorrow remind me to take an umbrella", "remind me tomorrow morning to take an umbrella if it rains"),
            ("Undo everything you just did", "undo that"),
            ("What should I play?", "which games haven't i played"),
            ("Which speakers am I using?", "which audio device am i using"),
            ("Spiel das Lied von gestern Abend", "play what i listened to yesterday evening"),
            ("Spiel das Album nochmal", "play this album"),
            ("Stopp nach diesem Lied", "stop the music after this song"),
            ("Mach das Lied auf Dauerschleife", "put this song on repeat"),
            ("Mach einen Screenshot vom Spiel", "take a screenshot of this window"),
            ("Öffne die letzte heruntergeladene Datei", "open the last download"),
            ("Wo habe ich den Aufsatz gespeichert?", "find the file aufsatz"),
            ("Was habe ich gestern heruntergeladen?", "what did i download yesterday"),
            ("Wann fängt die Schule morgen an?", "when does school start tomorrow"),
            ("Wie lange läuft der Pizza Timer noch?", "how long is left on the pizza timer"),
            ("Weck mich morgen zehn Minuten später", "set my alarm 10 minutes later tomorrow"),
            ("Red langsamer", "talk slower"),
            ("Was ist heute in Deutschland passiert?", "nachrichten aus deutschland"),
            ("Party Lyrics auf dem zweiten Monitor", "put the party lyrics on the second monitor"),
            ("Spiel eine halbe Stunde lang Musik", "play music for half an hour"),
            ("Spiel zwanzig Minuten Musik", "play music for zwanzig minutes"),
            ("Verschieb meinen Termin auf Donnerstag um drei", "move my appointment to donnerstag um drei"),
            ("Lies mir die letzte Mail vor", "read my last email"),
            ("Wie lange noch bis Weihnachten?", "wie viele tage sind es noch bis weihnachten"),
            ("Wie lange spiele ich schon?", "how long have i been playing"),
            ("Überrasch mich", "surprise me"),
            ("Starte ein Quiz", "start a quiz"),
            ("Mach das Fenster groß", "maximize this window"),
            ("Mach den Dunkelmodus an", "turn on dark mode"),
            ("Schalt bis acht Uhr nicht stören ein", "schalt nicht stören bis acht uhr ein"),
            ("Hörst du mich?", "can you hear me"),
            ("Wenn es morgen regnet, erinner mich an den Regenschirm", "erinner mich morgen früh an den regenschirm wenn es regnet"),
            ("When did I last take a break?", "how long have i been at the pc"),
            ("How much screen time did I have this week?", "how long was i at the pc this week"),
            ("Wie lange druckt er noch?", "how long does the print still take"),
        ] {
            assert_eq!(read(said).map(|wording| wording.to_lowercase()), Some(meant.to_string()), "{said}");
            if meant != "start the last game" {
                assert!(crate::brain::fast_as_said(meant).is_some(), "{meant}");
            }
        }
        // (The weather elsewhere and what is hidden have routes of their own beside the fast one.)
        for (said, meant) in [("Open up the weather in Singapore", "show me the weather in singapore"), ("Get rid of the weather", "hide the weather"), ("How many kilometers is it from Berlin to Tokyo?", "how far is it from berlin to tokyo")] {
            assert_eq!(read(said).map(|wording| wording.to_lowercase()), Some(meant.to_string()), "{said}");
        }
        // (These two end at the PC's power, whose route is asked beside the fast one.)
        for (said, meant) in [
            ("Close the game in ten minutes and shut down the PC", "in ten minutes close the game and shut down the pc"),
            ("Lock the PC in one hour and pause the music", "in one hour pause the music and lock the pc"),
            ("Mach in zehn Minuten das Spiel zu und fahr den PC herunter", "in zehn minuten mach das spiel zu und fahr den pc herunter"),
            ("Mach das Spiel in zehn Minuten zu und fahr den PC herunter", "in zehn minuten mach das spiel zu und fahr den pc herunter"),
            ("Fahr den PC in einer Stunde herunter und mach die Musik aus", "in einer stunde mach die musik aus und fahr den pc herunter"),
        ] {
            assert_eq!(read(said).map(|wording| wording.to_lowercase()), Some(meant.to_string()), "{said}");
            assert!(crate::later::clause(meant).is_some_and(|found| found.leads), "{meant}");
            assert_eq!(crate::typos::normalize_user_input_typos(said).to_lowercase(), meant, "read so before any rule");
        }
        for said in ["Did anyone message me?", "What happened in my room today?", "I can't hear Discord", "Ich höre Discord nicht", "Which lessons are cancelled?", "What did Goethe write?", "If it rains tomorrow, remind me at seven and open the mixer", "Where did I put my keys and why?", "Read the last message", "What happened in the last episode of that show?", "Wake me up later"] {
            assert_eq!(in_other_words(&crate::intents::normalize_phrase(said)), None, "{said}");
        }
    }

    #[test]
    fn days_amounts_lists_and_friends_are_read_as_he_means_them() {
        for (said, meant) in [
            ("Weck mich montags und freitags um sieben", "weck mich every monday and friday um sieben"),
            ("Wake me Monday to Thursday at six", "wake me every monday, tuesday, wednesday, thursday at six"),
            ("Wake me every day at seven except on weekends", "wake me every weekday at seven"),
            ("Weck mich jeden Tag außer Sonntag um acht", "weck mich every monday, tuesday, wednesday, thursday, friday, saturday um acht"),
            ("Set an alarm for seven but only on weekdays", "set an alarm for seven every weekday"),
            ("Mach um zehn Prozent leiser", "turn the volume down by 10"),
            ("Um fünf Prozent lauter", "turn the volume up by 5"),
            ("My mouse is too slow", "make my mouse faster"),
            ("Die Maus ist viel zu schnell", "make my mouse slower"),
            ("I can't see my mouse, make it bigger", "make the mouse pointer bigger"),
            ("Move the notifications to the top right corner", "notifications position top right"),
            ("Das Scrollen ist zu langsam", "make the mouse wheel faster"),
            ("Helligkeit auf dreißig Prozent", "set the brightness to 30 percent"),
            ("Sprich nicht so schnell", "sprich langsamer"),
            ("Wenn es hier 15 Uhr ist, wie spät ist es in Tokio?", "when its 15:00 here what time is it in tokio"),
            ("If it is 9pm in London, what time is it here?", "when its 9 pm in london what time is it here"),
            ("I'm done with my German homework", "i finished the german homework"),
            ("Take a screenshot and copy it", "take a screenshot and copy the screenshot"),
            ("Die Lautstärke um zehn runter", "turn the volume down by 10"),
            ("Spotify um fünf lauter", "turn spotify up by 5"),
            ("Mach den Bildschirm um zehn Prozent heller", "turn the brightness up by 10"),
            ("Gib dem Timer noch zwei Minuten", "add 120 seconds to the timer"),
            ("Two more minutes on the pizza timer", "add 120 seconds to the pizza timer"),
            ("Stell den Wecker eine halbe Stunde später", "move my alarm 30 minutes later"),
            ("Set the TV volume to fifteen", "set the volume on the tv to 15"),
            ("Switch to channel twelve", "channel 12 on the tv"),
            ("Max stummschalten", "mute max in discord"),
            ("I'm out of coffee, put it on the shopping list", "add coffee to the shopping list"),
            ("Dinner with Anna on Saturday at 7, put it in", "add dinner with anna on saturday at 7 to my calendar"),
            ("Move the haircut an hour later", "move the haircut back by an hour"),
        ] {
            assert_eq!(known(said).map(|found| found.to_lowercase()).as_deref(), Some(meant), "{said}");
        }
        for said in ["weck mich nicht am montag", "fahr den pc um zehn runter", "schalte den bildschirm um zehn aus", "stell den timer noch mal auf fünf minuten", "stell noch einen timer auf fünf minuten", "mach die musik um acht leiser", "discord stummschalten", "die musik ist zu laut", "whats on the shopping list", "remind me on monday and thursday at six to run", "play music on the tv"] {
            assert!([days_in_a_row, by_so_much, longer_or_later, level_in_figures, on_the_list, into_the_calendar, moved_by, friend_in_call].iter().all(|read| read(said).is_none()), "{said}");
        }
        use chrono::Datelike;
        let on = |ahead: u64| (chrono::Local::now().date_naive() + chrono::Days::new(ahead)).day().to_string();
        assert!(weeks_ahead("remind me in a fortnight to pay").unwrap().starts_with(&format!("remind me on {} ", on(14))));
        assert!(weeks_ahead("erinnere mich heute in einer woche an den müll").unwrap().starts_with(&format!("erinnere mich am {} ", on(7))));
    }

    /// (Such a wording made the program fall over: "open the browser on the left monitor and Discord on the right one".)
    #[test]
    fn a_wording_is_not_put_in_other_words_again_and_again() {
        let _one = crate::kit::test_lock();
        let mut wrong: Vec<String> = Vec::new();
        for said in ["Open the browser on the left monitor and Discord on the right one", "Get rid of this window", "Pause hand control for an hour", "No games after ten", "Find my English essay", "The internet is not working"] {
            let wording = known(said).unwrap_or_default();
            assert!(!wording.is_empty() && known(&wording).is_none(), "{said}: {wording}, {:?}", known(&wording));
        }
        for (said, wording) in [("Find me an easy recipe for pancakes", "google easy recipe for pancakes"), ("Search for a pancake recipe", "google pancake recipe"), ("Such mir ein Rezept für Pfannkuchen", "google rezept für pfannkuchen")] {
            assert_eq!(known(said).map(|found| found.to_lowercase()).as_deref(), Some(wording), "{said}");
        }
        assert_eq!(known("Find my file called report").as_deref(), Some("find the file report"));
        for (said, order) in [("Not the PC, turn off the TV", "turn off the TV"), ("No, not Spotify, close Discord", "close Discord")] {
            assert_eq!(crate::brain::another_way(said).map(|(wording, _)| wording).as_deref(), Some(order), "{said}");
        }
        for stays in ["Not now, shut down", "Not yet, restart", "Not until the download is done, shut down", "Not yet, turn off the TV", "No, not yet, close JAI", "Nicht jetzt, fahr den PC herunter"] {
            assert!(!crate::brain::another_way(stays).is_some_and(|(wording, _)| stays.ends_with(wording.as_str())), "{stays}");
        }
        assert_eq!(known("Remind me 5 to 10 minutes before the film to get popcorn").as_deref(), Some("remind me 10 minutes before the film to get popcorn"));
        for own in ["Remind me 10 minutes before the film to get popcorn", "Remind me 10 minutes before 8 Mile starts", "Remind me ten minutes before one of my meetings", "Remind me 2 to 3 times a day to drink",
            "Remind me to watch channel 5 after 8", "Remind me in 10 to 15 minutes to eat", "Remind me two days before 8 March to pack", "Remind me at 7:50 to eat", "Remind me to take 10 to eight friends"] {
            assert_eq!(known(own), None, "{own}");
        }
        let minute = |said: &str| crate::phrasings::route(&crate::typos::normalize_user_input_typos(said)).and_then(|(_, args)| chrono::DateTime::from_timestamp_millis(args["due_ms"].as_i64()?)).map(|due| due.format("%M").to_string());
        for (said, at) in [("Remind me 10 minutes before 8 to call Max", "50"), ("Remind me 15 minutes before 7:30 to leave", "15"), ("Remind me ten minutes after eight to eat", "10"), ("Erinnere mich 10 Minuten vor 8 Uhr an den Bus", "50"), ("Erinnere mich eine halbe Stunde vor 8 an den Bus", "30")] {
            assert_eq!(minute(said).as_deref(), Some(at), "{said}");
        }
        for (said, wording) in [
            ("I think I need a timer for the pizza, twelve minutes", "set a pizza timer for twelve minutes"),
            ("Set a timer for the pizza for twelve minutes", "set a pizza timer for twelve minutes"),
            ("I need a timer for pasta, 9 minutes", "set a pasta timer for 9 minutes"),
            ("Show me the last screenshot I took", "show me the last screenshot"), ("Show me my newest picture", "show me my pictures"), ("Where did my window go?", "restore the last window"), ("Bring back the window I minimized", "restore the last window"),
            ("Show me the minimized windows", "what windows are open"), ("Open the website I was on before", "go back a page"), ("Go back to the last website", "go back a page"), ("who the hell is singing this", "who is singing this"),
            ("Anything important today?", "what do i have today"), ("Find that picture I took yesterday", "show me that picture i took yesterday"),
            ("Where did I put my phone, can you ring it?", "ring my phone"), ("Shut everything down in an hour", "shut down the pc in an hour"),
            ("Play the new album by Sabaton", "play the newest album by sabaton"), ("Play that song from the movie Shrek", "play the shrek soundtrack"),
            ("Why can't anyone hear me?", "am i muted in discord"), ("Let me know when an hour has passed", "set a timer for an hour"),
            ("Tell me how much time is left on my timer", "how much time is left on my timer"), ("What subject do I have first tomorrow?", "what do i have first tomorrow"),
            ("Which room is my next lesson in?", "where is my next lesson"), ("Who's my teacher for biology?", "who do i have in biology"), ("Who is my maths teacher?", "who do i have in maths"),
            ("Is there any lesson cancelled tomorrow?", "is anything cancelled tomorrow"), ("When am I done with school on Friday?", "when does school end on friday"),
            ("Did we get any homework in maths?", "what homework do i have"), ("How many days until my test?", "when is my next test"), ("Take a clip of the last minute", "clip the last minute"),
            ("What should I play tonight?", "which games haven't i played"), ("Answer Max that I'm late", "text max that i'm late"), ("Write Max happy birthday", "text max happy birthday"),
            ("What am I looking at?", "what is on my screen"), ("Ugh, not this song again", "next song"), ("I'm so tired of this song", "next song"), ("Something calmer, please", "play something calmer"),
            ("What was the song before this one called?", "what was the last song"), ("Put something on for studying", "play music for studying"), ("What happened in the world today?", "what's the news"),
            ("Why is everything so slow right now?", "why is my pc so slow"), ("You're talking too fast", "talk slower"), ("Show me everything that's open", "which windows are open"),
            ("Get Discord out of the way", "minimize discord"), ("Move yourself out of the way", "move the orb out of the way"), ("What did I have open yesterday?", "what did i do yesterday"), ("Give me something to laugh about", "tell me a joke"),
            ("Is my phone charged?", "what's my phone's battery"), ("Check when my next test is", "when is my next test"), ("Did anyone come into my room today?", "did anyone come into my room"), ("Read me the article", "read this page to me"), ("Help me study for my history test", "make a study plan for my history test"),
            ("No notifications while I'm playing", "whenever i start a game turn on do not disturb"),
            ("Kannst du mal kurz Pause machen?", "pause"), ("Halt mal kurz an", "pause"), ("Was läuft da gerade für ein Lied?", "what song is this"), ("Wann muss ich morgen raus?", "what alarms do i have tomorrow"),
            ("Wann schreiben wir Mathe?", "wann schreiben wir die mathearbeit"), ("Wann hab ich Schluss?", "when does school end"), ("Wann haben wir morgen Schluss?", "when does school end tomorrow"),
            ("Wen hab ich in Mathe?", "who do i have in mathe"), ("Was haben wir in Deutsch auf?", "what homework do we have in deutsch"), ("Lass den PC an", "keep my pc awake"),
            ("Nimm die letzten dreißig Sekunden auf", "speichere die letzten dreißig sekunden"), ("Hören die mich?", "am i muted in discord"), ("Passt schon", "thats fine"), ("Nee, lass mal", "never mind"), ("Ach egal", "never mind"),
            ("Wake me a bit later", "set the alarm 15 minutes later next time"), ("Wake me up a little earlier tomorrow", "set the alarm 15 minutes earlier tomorrow"), ("Weck mich morgen etwas früher", "set the alarm 15 minutes earlier tomorrow"),
            ("Cancel everything on Friday", "clear my calendar for friday"), ("Sag alles am Freitag ab", "clear my calendar for freitag"), ("Did the backup run?", "when was the last backup"), ("Send me that clip", "send the last clip to my phone"),
            ("Go back to the old one", "undo that"), ("I don't want to talk to anyone right now", "turn on do not disturb"),
            ("Text Max at 8 good morning", "at 8 text max good morning"), ("Tell Max good night", "text max good night"), ("Wish Max and Tom a happy new year", "text max and tom happy new year"),
            ("Can you not open Discord", "dont open discord"), ("Wake me half an hour before my alarm", "set my alarm half an hour earlier next time"), ("Erinnere mich zehn vor acht an die Schule", "erinnere mich um 7:50 an die schule"),
            ("Remind me 10 minutes before 8 to call Max", "remind me at 7:50 to call max"), ("Remind me tomorrow five minutes after eight to eat", "remind me tomorrow at 8:05 to eat"), ("Wake me twenty-five minutes before eight", "wake me at 7:35"), ("Wake me at twenty five to eight", "wake me at 7:35"), ("Remind me at twenty-five past eight to eat", "remind me at 8:25 to eat"),
            ("Remind me to eat half an hour before eight", "remind me to eat at 7:30"), ("Erinnere mich 10 Minuten vor 8 an den Bus", "erinnere mich um 7:50 an den bus"), ("Erinnere mich eine halbe Stunde vor acht an den Bus", "erinnere mich um 7:30 an den bus"),
            ("Wake me an hour before 8", "wake me at 7:00"), ("Wake me an hour and a half before 9", "wake me at 7:30"), ("Wake me ten minutes before one", "wake me at 0:50"), ("Remind me ten minutes before one to eat", "remind me at 12:50 to eat"),
            ("Remind me 10 minutes before eight thirty to leave", "remind me at 8:20 to leave"), ("Remind me 15 minutes before 7:30 to leave", "remind me at 7:15 to leave"), ("Remind me ten minutes after 12 pm to eat", "remind me at 12:10 pm to eat"),
            ("Remind me ten before noon to eat", "remind me at 11:50 am to eat"), ("Set an alarm for ten minutes before 7", "set an alarm at 6:50"), ("Weck mich morgen 10 vor 7", "weck mich morgen um 6:50"), ("Weck mich um fünf vor halb acht", "weck mich um 7:25"),
            ("Stell einen Wecker 10 Minuten vor 7", "stell einen wecker um 6:50"), ("Weck mich eine halbe Stunde vor 7:30", "weck mich um 7:00"), ("Erinnere mich morgen 10 Minuten vor 8 an den Bus", "erinnere mich morgen um 7:50 an den bus"),
            ("Wish Max a happy new year", "text max happy new year"), ("Text Max happy new year at midnight", "on 1 january at midnight text max happy new year"), ("Text Max happy new year on Friday at midnight", "on 1 january at midnight text max happy new year"),
            ("Text Max happy birthday at midnight", "at midnight text max happy birthday"), ("Text Max happy birthday on Friday at midnight", "on friday at midnight text max happy birthday"), ("Wish Max a merry Christmas on 24 December", "on 24 december text max merry christmas"), ("Say good night at 22:30", "remind me at 22:30 that good night"),
            ("Wish Max a happy new year on New Year's Day", "on 1 january text max happy new year"), ("Text Max happy new year on New Year's Eve at 23:59", "on 31 december at 23:59 text max happy new year"),
            ("Show fireworks on New Year's Eve at midnight", "show fireworks on 1 january at midnight"), ("Erinnere mich an Silvester um Mitternacht an Max", "erinnere mich am 1 januar um mitternacht an max"), ("Send Max a very merry Christmas", "text max merry christmas"),
            ("Wünsch Max ein frohes neues Jahr", "text max frohes neues jahr"), ("Schreib Max um Mitternacht frohes neues Jahr", "am 1 januar um mitternacht text max frohes neues jahr"),
            ("What was my most played song this year?", "what is my most played song this year"), ("Who was my top artist last month?", "who is my top artist last month"), ("What was my most played song?", "what is my most played song"),
            ("What was my most played game this year?", "what did i play most this year"), ("What was my game this year?", "what did i play most this year"), ("What was my year like?", "how was my year"),
            ("What happened this year?", "how was my year"), ("Show my last year", "how was last year"), ("When does the year end?", "when does the new year start"), ("What's on tonight?", "what do i have tonight"),
            ("How many hours are left in the year?", "how many hours until new year"), ("How much time is left today?", "how long until midnight"),
            ("Let me sleep in tomorrow", "cancel my alarm for tomorrow"), ("Lass mich morgen ausschlafen", "cancel my alarm for tomorrow"), ("Morgen kein Wecker", "cancel my alarm for tomorrow"),
            ("How much of the year is left?", "how many days are left this year"), ("How long until New Year in New York?", "when does the new year start in new york"),
            ("Remind me in March 5th to call Max", "remind me on 5 march to call max"), ("Remind me in March on the 5th to pay rent", "remind me on 5 march to pay rent"), ("Say happy new year at midnight", "remind me on 1 january at midnight that happy new year"), ("At midnight say happy new year", "remind me on 1 january at midnight that happy new year"),
            ("Sag mir Bescheid, wenn es Mitternacht ist", "tell me when its midnight"), ("Sag mir, wenn es 8 Uhr ist", "tell me when its 8:00"),
            ("How many songs did I listen to this year?", "how long did i listen to music this year"),
            ("Was war dieses Jahr mein meistgehörtes Lied?", "was ist mein meistgehörtes lied dieses jahr"), ("Was war mein meistgehörtes Lied?", "was ist mein meistgehörtes lied"),
            ("Welches Lied habe ich dieses Jahr am meisten gehört?", "welches lied habe ich am meisten gehört dieses jahr"), ("Welches Spiel habe ich dieses Jahr am meisten gespielt?", "what did i play most this year"),
            ("Remind me in March to renew my passport", "remind me on 1 march to renew my passport"), ("Remind me in March 2028 to renew my passport", "remind me on 1 march 2028 to renew my passport"), ("Remind me next year to buy lemonade", "remind me on 1 january to buy lemonade"), ("Erinnere mich im Januar an die Steuer", "erinnere mich am 1 januar an die steuer"),
            ("Can you like make it a bit less loud?", "turn the volume down a bit"), ("Yo, what time is it over in Tokyo right now?", "what time is it in tokyo"), ("Put me something chill on", "play something chill"),
            ("The fan is going crazy", "why is my pc so loud"), ("When did I last restart?", "how long has the pc been on"), ("Move over there", "you're in the way"), ("Play the song I always listen to", "play my most played song"), ("What changed in the last update?", "what's new with you"), ("Did you see my phone?", "have you seen my phone"),
            ("Show me the last picture you took", "show me my pictures"), ("What did I just copy?", "what's in my clipboard"), ("Who texted me last?", "read my last message"), ("Do I still need tomatoes?", "is tomatoes on my shopping list"), ("Do I still need to buy milk today?", "is milk on my shopping list"),
            ("How long can I still sleep?", "when is my alarm"), ("This song sucks", "i don't like this song"), ("Who even sings this?", "who sings this"), ("Loop it", "repeat this song"), ("What was I playing last week?", "what did i play last week"),
            ("How many hours do I have in Minecraft?", "how many hours did i play minecraft"), ("Record the next five minutes", "record the screen for five minutes"),
            ("Is my headset on?", "how much battery does my headset have"), ("Ist mein Headset an?", "wie viel akku hat mein headset noch"), ("Frag mich Vokabeln ab", "quiz me on vocabulary"), ("Frag mich mal englische Vokabeln ab", "quiz me on english vocabulary"),
            ("Mach das nochmal", "do that again"), ("Mach den ganzen Kram zu", "close everything"), ("Close the whole lot", "close everything"), ("Wie komm ich zum Bahnhof?", "directions to bahnhof"),
            ("How do I get to the train station?", "directions to the train station"), ("Wie viel hab ich heute gezockt?", "wie lange habe ich heute gespielt"), ("Zeig mir, was heute ansteht", "what's on my calendar today"), ("Sag mir mal, was morgen so ansteht", "what's on my calendar tomorrow"),
            ("Was frisst so viel Arbeitsspeicher?", "what is using so much memory"), ("Pack das Lied in meine Playlist", "add this song to my playlist"), ("Merk dir, dass Max am 5. Mai Geburtstag hat", "max hat am 5. mai geburtstag"),
            ("Mach den Timer weg", "cancel the timer"), ("Mach mal fünf Minuten mehr drauf", "verlängere den timer um fünf minuten"), ("Schick das an mein Handy", "send this to my phone"), ("Schick Max den Link", "text max the link to this page"),
            ("Send Max the link", "text max the link to this page"), ("Mach alle Fenster klein", "minimize all windows"), ("Mach das Fenster weg", "minimize this window"), ("Such mal nach guten Horrorspielen", "google guten horrorspielen"), ("Wie komme ich nach Hause?", "directions to home"),
            ("Mach dich unsichtbar", "hide yourself"), ("Hör mal kurz weg", "don't listen for a moment"), ("Much too bright", "make the screen darker"),
            ("Put Discord on the left half of my second monitor", "move discord to monitor 2 and put discord on the left half"), ("Put the changes on the right half of the left monitor", "move changes to the left monitor and put changes on the right half"),
            ("Open Discord on the left side of my second monitor", "open discord on monitor 2 and put discord on the left half"), ("Pack Discord auf die linke Hälfte vom zweiten Monitor", "move discord to monitor 2 and put discord on the left half"),
            ("Add this to my metal playlist", "add this song to my metal playlist"), ("Am I still in the picture?", "can you see me"), ("Is anybody behind me?", "is someone behind me"),
        ] {
            let (found, again) = (known(said).map(|found| found.to_lowercase()), crate::intents::normalize_phrase(wording));
            if found.as_deref() != Some(wording) {
                wrong.push(format!("{said}: {found:?}, not {wording}"));
            }
            if known(wording).is_some_and(|more| crate::intents::normalize_phrase(&more) != again) {
                wrong.push(format!("{wording} is read again"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        for said in ["Do I still need to buy it?", "Do I still need to buy that today?", "Do I still need a jacket?", "Do I still need the alarm?", "Do I still need to get up?", "Do I still need help?", "How many hours do I have on Monday?", "How many hours do I have in maths?", "How many hours do I have in a week?", "Set a timer for five minutes", "Set a timer for ten minutes thirty seconds", "Shut everything", "What the hell", "Play it at 30 percent"] {
            assert_eq!(known(said), None, "{said}");
        }
        assert_eq!(known("Kill this window"), None, "that ends its program");
        let next = chrono::Local::now().date_naive().checked_add_months(chrono::Months::new(1)).unwrap().format("%B").to_string().to_lowercase();
        for (said, day, what) in [("Remind me next month to pay the rent", 1, "to pay the rent"), ("Remind me next month on the 15th to pay the rent", 15, "to pay the rent")] {
            assert_eq!(known(said).map(|found| found.to_lowercase()), Some(format!("remind me on {day} {next} {what}")), "{said}");
        }
        assert_eq!(crate::typos::normalize_user_input_typos("Open the browser on the left monitor and Discord on the right one"), "open browser on the left monitor and open Discord on the right monitor");
    }

    /// What was read as something else, or by nothing.
    #[test]
    fn a_page_a_voice_chat_and_a_start_are_read_for_what_they_are() {
        for (said, meant) in [
            ("Take a note of this page.", "save this page"),
            ("When did I start playing?", "how long have I been playing"),
            ("Make the voices in Discord louder.", "turn discord up"),
            ("Lower my voice chat.", "turn discord down"),
            ("Turn my friends in Discord down.", "turn discord down"),
        ] {
            assert_eq!(read(said).map(|wording| wording.to_lowercase()), Some(meant.to_lowercase()), "{said}");
            assert!(crate::brain::fast_as_said(meant).is_some(), "{meant}");
        }
        for said in ["Take a note that the page is torn.", "Make your voice louder.", "Turn your voice up.", "Tell my friends I'm playing."] {
            assert_eq!(read(said), None, "{said}");
        }
    }

    /// What the readers once took for an order or a question of theirs: talk, a place he spoke of, half a sentence.
    #[test]
    fn talk_and_places_and_halves_are_left_alone() {
        for said in [
            "Give me more time.", "How much time?", "Do I have time?", "In half an hour.", "We could go for a walk in an hour.", "What time is it there?", "What date is that?",
            "What is a list?", "Add Max to my friends list.", "In the group's list.", "Is it Friday's list?", "Tomorrow, add milk to my shopping list.",
            "Note that the meeting moved.", "Add it to my calendar.", "Delete the event log.", "What are you doing tomorrow?", "New events go to.",
            "What's the weather there?", "What's the weather in a week?", "What can I do on a rainy day?", "May I see the clouds?", "Will the sun.",
            "Sing me a song.", "What am I playing?", "My favourite song is playing.", "The kitchen light is on.", "The light is on.", "I have to switch the light off in the kitchen.",
            "Turn the volume down at eight.",
        ] {
            assert_eq!(read(said), None, "{said}");
        }
        assert_eq!(read("The lights are too bright.").as_deref(), Some("dim the lights"));
        assert_eq!(read("The kitchen is too dark.").as_deref(), Some("brighten the lights in the kitchen"));
        let german = |said: &str| crate::german::in_english(&crate::intents::normalize_phrase(said), said);
        for said in ["Zeig mir den Wind.", "Zeig mir die Temperaturen.", "Zeig mir meine Jacke.", "Regnet es da gerade?", "Sag es laut."] {
            assert_eq!(german(said), None, "{said}");
        }
    }

    /// Everyday questions and orders with more words in them than a rule has, each word understood.
    #[test]
    fn everyday_english_has_the_wording_his_rules_read() {
        for (said, meant) in [
            ("Could you tell me what time it currently is?", "what time is it"),
            ("Tell me the current local time in Lisbon.", "what time is it in Lisbon"),
            ("Let me know if there are any meetings on my schedule for Friday.", "what's on my calendar on friday"),
            ("Do I have anything planned this weekend?", "what's on my calendar this weekend"),
            ("Today's appointments, please.", "what's on my calendar today"),
            ("Take the dentist out of my schedule.", "delete dentist from my calendar"),
            ("Get rid of all my appointments next week.", "clear my calendar for next week"),
            ("Set up a meeting with Max Mustermann on Tuesday at 4 pm.", "create an event called meeting with Max Mustermann on tuesday at 4 pm"),
            ("Mark my calendar for therapy on Tuesday at 11.", "create an event called therapy on tuesday at 11"),
            ("Block my calendar for the dentist tomorrow at 3 pm.", "create an event called dentist tomorrow at 3 pm"),
            ("What lists do I have at the moment?", "what lists do I have"),
            ("Read out everything on my shopping list.", "what's on my shopping list"),
            ("Write bananas down on the shopping list.", "add bananas to my shopping list"),
            ("Make a new list for the camping trip.", "create a list called camping trip"),
            ("Will it be snowing in Innsbruck this weekend?", "will it snow this weekend in Innsbruck"),
            ("Should I wear a jacket today?", "do I need a jacket today"),
            ("Tell me the name of the song that is playing.", "what song is this"),
            ("Who is the artist of this track?", "who sings this song"),
            ("Raise the volume of the speakers a bit.", "turn the volume up a bit"),
            ("Make the lights in the kitchen less bright.", "dim the lights in the kitchen"),
            ("How many alarms have I set?", "what alarms do I have"),
            ("I need to be up at 6:30 tomorrow.", "set an alarm for 6:30 tomorrow"),
        ] {
            assert_eq!(read(said).unwrap_or_default().to_lowercase(), meant.to_lowercase(), "{said}");
            assert!(!matches!(crate::brain::fast_as_said(meant), None | Some(crate::brain::Fast::Other)), "{meant}");
        }
    }

    /// What only sounds like one of them, or says a word more than he knows, is left alone.
    #[test]
    fn ten_to_midnight_is_an_hour_of_the_clock() {
        for (said, meant) in [
            ("Remind me at five to midnight to open the lemonade", "Remind me at 23:55 to open the lemonade"),
            ("Remind me at quarter to midnight to call Max", "Remind me at 23:45 to call Max"),
            ("Remind me at half past midnight to go to bed", "Remind me at 0:30 to go to bed"),
            ("Remind me at five past midnight to call Max", "Remind me at 0:05 to call Max"),
            ("Remind me one minute before midnight to go outside", "Remind me at 23:59 to go outside"),
            ("Remind me shortly before midnight to go outside", "Remind me at 23:55 to go outside"),
            ("Set an alarm for twenty-five to midnight", "Set an alarm for 23:35"),
            ("Turn the music off at one minute to midnight", "Turn the music off at 23:59"),
            ("Lock the PC half an hour after midnight", "Lock the PC at 0:30"),
            ("Do not disturb until ten to midnight", "Do not disturb until 23:50"),
            ("At ten to midnight, turn the music down", "At 23:50, turn the music down"),
            ("Remind me at quarter to noon to eat", "Remind me at 11:45 to eat"),
            ("Remind me an hour before noon to eat", "Remind me at 11:00 to eat"),
            ("Weck mich um zehn vor Mitternacht", "Weck mich um 23:50"),
            ("Mach die Musik kurz vor Mitternacht aus", "Mach die Musik um 23:55 aus"),
            ("Erinnere mich eine Viertelstunde vor Mitternacht ans Feuerwerk", "Erinnere mich um 23:45 ans Feuerwerk"),
            ("Lower the music five minutes before midnight", "Lower the music at 23:55"),
            ("Tell me at ten to midnight to go outside", "Tell me at 23:50 to go outside"),
            ("What's the weather at half past midnight?", "What's the weather at 0:30?"),
            ("AT TEN TO MIDNIGHT TURN THE MUSIC DOWN", "AT 23:50 TURN THE MUSIC DOWN"),
            ("Play some music five minutes to midnight", "Play some music at 23:55"),
            ("Remind me two minutes to midnight to go outside", "Remind me at 23:58 to go outside"),
            ("Remind me ten minutes before New Year to go outside", "Remind me on 31 December at 23:50 to go outside"),
            ("Erinnere mich zehn Minuten vor Neujahr ans Feuerwerk", "Erinnere mich am 31. Dezember um 23:50 ans Feuerwerk"),
        ] {
            assert_eq!(round_twelve(said).as_deref(), Some(meant), "{said}");
            assert_eq!(round_twelve(meant), None, "{meant}");
        }
        for same in [
            "Do not disturb from ten to midnight", "Play 2 Minutes to Midnight", "Play Five Minutes to Midnight in the kitchen", "Text Max that I'm home shortly after midnight", "Remind me at midnight to call Max",
            "Make a note that the film ends shortly before midnight", "Add a note: home shortly after midnight", "Remind me at ten before midnight to call Max", "Remind me two days before New Year to buy lemonade",
            "What is 2 Minutes to Midnight about?", "Turn the volume from 20 to 50", "Lock the PC for an hour before midnight", "Turn the volume down by 20 after midnight", "Tell Max I'm there at ten to midnight", "Schreib Max, dass ich um zehn vor Mitternacht komme",
        ] {
            assert_eq!(round_twelve(same), None, "{same}");
        }
    }

    #[test]
    fn ordinary_talk_is_no_order() {
        for said in [
            "Is that clear?",
            "Do I look cool?",
            "Are you cold?",
            "Is it hot in here?",
            "Do you have plans for tonight?",
            "What is time?",
            "I have a meeting tomorrow.",
            "I want to hear my favourite song.",
            "Erase that from my calendar.",
            "Show me music by that artist.",
            "How do I repeat a song?",
            "Do you like this song?",
            "Don't turn the volume up.",
            "Remove the list from the database.",
            "Make plans.",
            "That sounds low.",
            "What events shaped the last century?",
        ] {
            assert_eq!(read(said), None, "{said}");
        }
    }

    /// These a rule of his took for something else: "kill the lights" ended a program of that name.
    #[test]
    fn what_his_rules_took_for_another_thing() {
        for (said, meant) in [
            ("Kill the lights.", "turn off the lights"),
            ("Repeat the last song.", "play the previous song"),
            ("Go to the next episode.", "next song"),
            ("Switch to my workout playlist.", "play my workout playlist"),
            ("Start playing again.", "resume the music"),
            ("What does tomorrow look like?", "what do I have tomorrow"),
        ] {
            assert_eq!(crate::brain::another_way(said).map(|(wording, _)| wording).as_deref(), Some(meant), "{said}");
        }
    }
}
