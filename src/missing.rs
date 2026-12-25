//! An order that lacks one thing ("set a timer", "wake me up tomorrow", "remind me to call Max",
//! "send Max a message"): he asks for it, and Sir's next words complete the order, with his name
//! or without. (The language model guessed instead: a timer without a length became one of ten
//! minutes.) Read last of all, so only what no other rule understood whole comes here.

use crate::pattern::{re, Regex};
use serde_json::{json, Value};
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub const TOOL: &str = "ask_for_detail";
/// How long he waits for the answer once he has asked.
const WAITS: Duration = Duration::from_secs(20);

#[derive(Clone)]
struct Open {
    /// The orders the answer completes at its "{}"; the first he understands is the one.
    orders: Vec<String>,
    tool: String,
    until: Instant,
}

static OPEN: Mutex<Option<Open>> = Mutex::new(None);

fn open() -> MutexGuard<'static, Option<Open>> {
    OPEN.lock().unwrap_or_else(|e| e.into_inner())
}

const A: &str = "(?:(?:a|an|another|the|my|ein|eine|einen|den|meinen|noch einen)\\s+)?";
const SET: &str = "(?:(?:set|start|create|make|give|stell|stelle|starte|mach|mache)\\s+(?:me\\s+|mir\\s+)?)";
/// The order an answer to "Of what, and when?" completes: it may still lack its time.
const TO_REMIND: &str = "remind me to {}";
const DAY: &str = "(?P<day>today|tomorrow|heute|morgen|(?:on\\s+|am\\s+)?(?:mon|tues|wednes|thurs|fri|satur|sun)day|(?:am\\s+)?(?:mon|diens|donners|frei|sams|sonn)tag|(?:am\\s+)?mittwoch)";

/// (what lacks something, what he asks, the orders the answer completes, their tool)
static LACKS: LazyLock<Vec<(Regex, &str, &[&str], &str)>> = LazyLock::new(|| {
    vec![
        (
            re(&format!(r"^{SET}{A}(?:sleep\s?timer|einschlaftimer|schlaftimer)$")),
            "For how long, Sir?",
            &["set a sleep timer for {}", "set a sleep timer for {} minutes"],
            "sleep_timer",
        ),
        (
            re(&format!(r"^{SET}{A}(?:(?P<a>[a-zäöüß]+?)[\s-]?)?(?:timer|countdown)(?:\s+(?:for|für)\s+(?:the|my|some|die|den|das|meine|meinen|mein)\s+(?P<b>[a-zäöüß]+))?$|^put\s+(?:the|my|some)\s+(?P<c>[a-z]+)\s+on\s+a\s+timer$")),
            "For how long, Sir?",
            &["set a <> timer for {}", "set a <> timer for {} minutes"],
            "create_or_update_widget",
        ),
        (
            re(&format!(r"^(?:{SET}{A}(?:alarm|alarm\s+clock|wecker)|wake\s+me(?:\s+up)?|weck(?:e)?\s+mich)(?:\s+(?:for\s+|für\s+)?{DAY})?$")),
            "At what time, Sir?",
            &["wake me up <> {}", "wake me up <> at {}"],
            "set_smart_morning_alarm",
        ),
        (re(r"^(?:remind\s+me|set\s+(?:me\s+)?a\s+reminder|erinnere?\s+mich)$"), "Of what, and when, Sir?", &[TO_REMIND, "remind me {}", "remind me about {}"], "reminders"),
        (
            re(r"^(?P<a>(?:remind\s+me|erinnere?\s+mich)\s+(?:to|about|of|that|an|ans|daran)\s+.+)$"),
            "When, Sir?",
            &["<> {}", "<> at {}", "<> in {}"],
            "reminders",
        ),
        (
            re(r"^(?:take|make|write|add|start)\s+(?:a|another|me\s+a)\s+(?:quick\s+|new\s+)?note$|^(?:mach|mache|schreib|schreibe)\s+(?:dir\s+|mir\s+)?(?:eine|ne|noch\s+eine)\s+notiz$"),
            "What shall it say, Sir?",
            &["note: {}"],
            "notebook",
        ),
        (
            re(r"^(?:send|write)\s+(?:a\s+)?(?:whatsapp\s+)?(?:message|text)\s+to\s+(?P<a>[^\s:]+)$|^(?:send|write)\s+(?P<b>[^\s:]+)\s+a\s+(?:whatsapp\s+)?(?:message|text)$|^(?:message|text)\s+(?P<c>[^\s:]+)$|^(?:schick|schicke|schreib|schreibe)\s+(?P<d>[^\s:]+)\s+eine\s+(?:whatsapp[\s-]?)?nachricht$"),
            "What shall it say, Sir?",
            &["send <> a message: {}"],
            "send_whatsapp_message",
        ),
        (re(r"^(?:set|change|put|adjust|stell|stelle)\s+(?:the|my|die)\s+(?:volume|lautstärke)$"), "To how much, Sir?", &["set the volume to {}"], "control_audio_mixer"),
        (re(r"^(?:set|change|adjust|stell|stelle)\s+(?:the|my|die)\s+(?:screen\s+|monitor\s+)?(?:brightness|helligkeit)$"), "To how much, Sir?", &["set the brightness to {}"], "monitor_brightness"),
        (re(r"^(?:change|switch|set)\s+(?:the|my|your)\s+(?:theme|colou?r\s+theme)$"), "To which one, Sir?", &["change the theme to {}", "{} theme"], "configure_interface"),
        (
            re(r"^(?:add|put)\s+(?:something|an\s+item|one\s+more\s+thing)\s+(?:to|on)\s+(?:my|the)\s+(?P<a>(?:shopping\s+|to\s?do\s+|to-do\s+)?list)$|^(?:setz|setze|schreib|schreibe|pack)\s+(?:etwas|was)\s+auf\s+(?:meine|die)\s+(?P<b>liste|einkaufsliste|to-do-liste)$"),
            "What shall I add, Sir?",
            &["add {} to my <>"],
            "create_or_update_widget",
        ),
        (re(r"^(?:play|start|put\s+on)\s+(?:a|one\s+of\s+my)\s+playlists?$"), "Which one, Sir?", &["play the playlist {}"], "control_music"),
        (re(r"^(?:open|start|launch)\s+(?:an|a|some)\s+(?:app|application|program|website)$"), "Which one, Sir?", &["open {}"], "open_application"),
    ]
});

pub fn command(s: &str) -> Option<Value> {
    // ("Remind me to call Max when I get home": that is a when.)
    static UNTIL: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:when|once|if|whenever|before|after|while|until|every|wenn|sobald|bevor|nachdem|falls|jeden|jede)\b"));
    const NOBODY: &[&str] = &["him", "her", "them", "me", "you", "it", "us", "someone", "somebody", "everyone", "ihm", "ihr", "ihnen", "mir", "jemandem"];
    LACKS.iter().find_map(|(lacks, question, orders, tool)| {
        let c = lacks.captures(s)?;
        let named = ["a", "b", "c", "d", "day"].iter().find_map(|n| c.name(n)).map_or("", |m| m.as_str());
        // ("Remind me to call Max at five" says when.)
        let timed = || crate::reminders::parse_request(s, chrono::Local::now()).is_some() || crate::reminders::parse_repeating(s).is_some();
        if *tool == "reminders" && (UNTIL.is_match(named) || timed()) || *tool == "send_whatsapp_message" && NOBODY.contains(&named) {
            return None;
        }
        let orders: Vec<String> = orders.iter().map(|order| order.replace("<>", named).split_whitespace().collect::<Vec<_>>().join(" ")).collect();
        Some(json!({"question": question, "orders": orders, "tool": tool}))
    })
}

pub fn run(args: &Value) -> Result<String, String> {
    let question = args["question"].as_str().unwrap_or("What exactly, Sir?");
    // (Something to offer, not to ask for: his yes carries it out.)
    if let Some(tool) = args["offer"]["tool"].as_str() {
        crate::ask_first::hold(question, tool, &args["offer"]["args"], question);
        return Ok(crate::kit::say(question, question));
    }
    let orders = args["orders"].as_array().map(|all| all.iter().filter_map(|o| o.as_str().map(str::to_string)).collect()).unwrap_or_default();
    let speaking = Duration::from_millis(question.chars().count() as u64 * 66);
    *open() = Some(Open { orders, tool: args["tool"].as_str().unwrap_or("").to_string(), until: Instant::now() + speaking + WAITS });
    Ok(crate::kit::say(question, question))
}

/// Whether he has just asked for a missing word.
pub fn waits() -> bool {
    open().as_ref().is_some_and(|o| o.until > Instant::now())
}

/// Whether these words are the answer he waits for.
pub fn would_answer(text: &str) -> bool {
    // (Never with the lock held: to read the whole order is to ask every router.)
    let asked = open().clone();
    // (And what is said to someone else in the room is no task of his: "to call Max" is, and what
    // names its time.)
    static TASK: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:to|that|about|of|an|dass|daran)\s"));
    let meant = |o: &Open| whole(o, text).is_some_and(|order| o.orders[0] != TO_REMIND || TASK.is_match(text.trim()) || text.split_whitespace().count() < 4 || command(&crate::intents::normalize_phrase(&order)).is_none());
    asked.filter(|o| o.until > Instant::now()).is_some_and(|o| meant(&o))
}

/// The order his words complete. Any other sentence ends the question and is what it is.
pub fn answer(text: &str) -> Option<String> {
    let asked = open().take().filter(|o| o.until > Instant::now())?;
    whole(&asked, text)
}

fn whole(asked: &Open, text: &str) -> Option<String> {
    // ("For ten minutes", "at seven", "make it ten": the order holds that word itself.)
    static LEAD: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:(?:make\s+it|let(?:'|’)?s\s+say|say|it\s+should\s+(?:be|say))\s+)?(?:for|at|to|about|in|um|auf|für|in|that)?\s*"));
    static DISMISSED: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:jai[,\s]+)?(?:(?:just\s+|please\s+)?(?:cancel|forget|drop|leave|scrap|skip)(?:\s+(?:it|that|this))?|nothing|nobody|no\s+one|nichts|niemand(?:em)?|vergiss\s+(?:es|das)|abbrechen|lass\s+es)(?:\s+(?:please|sir|jai))?$"));
    static QUESTION: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:what|whats|what's|who|whos|who's|when|where|why|which|how|is|are|do|does|did|can|could|was|wer|wann|wo|warum|welche[rsn]?|wie|kannst)\b"));
    static ORDER: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:open|close|play|pause|stop|start|skip|turn|switch|set|show|hide|tell|read|mute|unmute|remind|wake|öffne|schließ\w*|spiele?|stoppe?|starte|mach|zeige?|stell\w*|schalte?)\s"));
    let said = text.trim().trim_end_matches(['.', '!', '?', ',']);
    if said.is_empty() || crate::intents::is_negation(said) || DISMISSED.is_match(said) {
        return None;
    }
    // ("Which one, Sir?" – "Open Discord": an order of its own. What a note or a message shall
    // say may read like one.)
    let words_of_his = matches!(asked.tool.as_str(), "notebook" | "send_whatsapp_message");
    if !words_of_his && (QUESTION.is_match(said) || ORDER.is_match(said) && crate::brain::fast_as_said(said).is_some()) {
        return None;
    }
    let bare = LEAD.replace(said, "");
    // (Or it still lacks its time: "Of what, and when?", "Call Max." – "When, Sir?")
    let lacks_time = asked.orders.first().is_some_and(|order| order == TO_REMIND);
    let is = |tool: &str| tool == asked.tool || lacks_time && tool == TOOL;
    let meant = |fast: Option<crate::brain::Fast>| match fast {
        Some(crate::brain::Fast::Intent(crate::intents::Intent::Tool { name, .. })) => is(name),
        Some(crate::brain::Fast::Intent(crate::intents::Intent::Silent(action))) => is(&action.tool),
        Some(crate::brain::Fast::Route(route)) => is(route.tool),
        _ => false,
    };
    let orders: Vec<String> = asked.orders.iter().flat_map(|order| [order.replace("{}", said).replace(" to to ", " to "), order.replace("{}", &bare)]).collect();
    // (As it stands first, then put another way: "to forty".)
    let as_said = orders.iter().find(|order| meant(crate::brain::fast_as_said(order)));
    as_said.or_else(|| orders.iter().find(|order| meant(crate::brain::another_way(order).map(|(_, fast)| fast)))).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What he asks for this order, and the order an answer makes of it.
    fn asked(said: &str) -> Option<Open> {
        let args = command(&crate::intents::normalize_phrase(said))?;
        Some(Open {
            orders: args["orders"].as_array().unwrap().iter().map(|o| o.as_str().unwrap().to_string()).collect(),
            tool: args["tool"].as_str().unwrap().to_string(),
            until: Instant::now() + WAITS,
        })
    }

    #[test]
    fn what_an_order_lacks_is_asked_for_and_the_next_words_complete_it() {
        for (said, answer, want) in [
            ("Set a timer", "ten minutes", "set a timer for ten minutes"),
            ("Set a timer", "Ten.", "set a timer for Ten minutes"),
            ("Set a timer for the pizza", "for twelve minutes", "set a pizza timer for twelve minutes"),
            ("Put the pizza on a timer", "make it half an hour", "set a pizza timer for half an hour"),
            ("Stell einen Timer", "zehn Minuten", "set a timer for zehn Minuten"),
            ("Set an alarm", "Seven.", "wake me up at Seven"),
            ("Set an alarm", "tomorrow at half past six", "wake me up tomorrow at half past six"),
            ("Wake me up tomorrow", "at seven", "wake me up tomorrow at seven"),
            ("Remind me", "to call Max at five", "remind me to call Max at five"),
            ("Remind me to call Max", "at five", "remind me to call max at five"),
            ("Remind me to call Max", "in ten minutes", "remind me to call max in ten minutes"),
            ("Take a note", "Buy milk.", "note: Buy milk"),
            ("Send Max a message", "I am late", "send max a message: I am late"),
            ("Message Max", "I am late", "send max a message: I am late"),
            ("Set the volume", "to forty", "set the volume to forty"),
            ("Set a sleep timer", "half an hour", "set a sleep timer for half an hour"),
            ("Add something to my shopping list", "milk and eggs", "add milk and eggs to my shopping list"),
        ] {
            let open = asked(said).unwrap_or_else(|| panic!("{said}"));
            assert_eq!(whole(&open, answer).as_deref(), Some(want), "{said} – {answer}");
        }
        // "Of what, and when?" – "Call Max." – "When, Sir?"
        let next = whole(&asked("Set a reminder").unwrap(), "call Max").unwrap();
        assert_eq!((next.as_str(), asked(&next).is_some()), ("remind me to call Max", true));
        // What is no answer stays what it is.
        for (said, other) in [
            ("Set a timer", "open Discord"),
            ("Set a timer", "what time is it"),
            ("Set an alarm", "never mind"),
            ("Set the volume", "I am hungry"),
            ("Remind me", "what time is it?"),
            ("Remind me to call Max", "open Discord"),
            ("Remind me to call Max", "I am hungry"),
            ("Take a note", "forget it"),
            ("Send Max a message", "Cancel that."),
            ("Play a playlist", "open Discord"),
        ] {
            assert_eq!(whole(&asked(said).unwrap(), other), None, "{said} – {other}");
        }
        for whole_or_other in ["remind me to call Max at five", "remind me to call Max tomorrow at five", "remind me to call Max in ten minutes", "remind me to take my vitamins daily", "set a timer for ten minutes", "wake me up at seven", "remind me to call Max when I am back", "message her", "take a break", "what is a timer", "start the game"] {
            assert!(asked(whole_or_other).is_none(), "{whole_or_other}");
        }
    }

    #[test]
    fn he_waits_a_while_and_asks_once() {
        let _alone = crate::kit::test_lock();
        run(&command("set a timer").unwrap()).unwrap();
        assert!(waits() && would_answer("ten minutes") && !would_answer("what time is it"));
        assert_eq!(answer("ten minutes").as_deref(), Some("set a timer for ten minutes"));
        assert!(!waits() && answer("ten minutes").is_none());
        // Without his name only what can be meant for him: the room talks on.
        run(&command("remind me").unwrap()).unwrap();
        for said in ["to call Max", "call Max at five", "the laundry"] {
            assert!(would_answer(said), "{said}");
        }
        for said in ["yes mom I am coming down now", "what are you doing up there"] {
            assert!(!would_answer(said), "{said}");
        }
        *open() = None;
    }
}
