//! "Be my interpreter for Spanish": whatever one of two people says, he says in the other's language,
//! without his name before it, until he is told to stop or nobody has spoken for ten minutes. What is
//! heard goes through Whisper with those two languages to choose from, the language model turns it over,
//! and both lines stand on a card. Everything stays on this PC.

use crate::crash_guard::lock;
use crate::kit::say;
use crate::pattern::{re, Regex};
use serde_json::{json, Value};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

pub const TOOL: &str = "interpreter";
const CARD: &str = "interpreter";
/// Nobody speaks any more: he listens for his name alone again.
const QUIET: Duration = Duration::from_secs(600);
/// The languages he hears, turns over and says: (as `translate` calls it, Whisper's code).
const TONGUES: [(&str, &str); 7] = [("English", "en"), ("German", "de"), ("French", "fr"), ("Spanish", "es"), ("Italian", "it"), ("Portuguese", "pt"), ("Dutch", "nl")];

struct Work {
    mine: &'static str,
    theirs: &'static str,
    last: Instant,
    said: Vec<(String, String)>,
}

static WORK: Mutex<Option<Work>> = Mutex::new(None);
/// What a phone has just heard, and in which language: its words come back alone.
static HEARD: Mutex<Option<(String, String)>> = Mutex::new(None);

pub fn hears(text: &str, language: &str) {
    *lock(&HEARD) = Some((text.trim().to_string(), language.to_string()));
}

fn code(of: &str) -> Option<&'static str> {
    TONGUES.iter().find(|(name, _)| *name == of).map(|(_, code)| *code)
}

/// Whether he interprets right now (who has been silent for long enough has gone).
pub fn running() -> bool {
    let mut work = lock(&WORK);
    if work.as_ref().is_some_and(|w| w.last.elapsed() > QUIET) {
        *work = None;
    }
    work.is_some()
}

/// The two languages speech is heard in meanwhile.
pub fn tongues() -> Option<[&'static str; 2]> {
    let work = lock(&WORK);
    let work = work.as_ref()?;
    Some([code(work.mine)?, code(work.theirs)?])
}

/// Which of the two a sentence is in, and so into which it goes. `heard`: what the ears took it for; written words tell it themselves.
fn into(text: &str, heard: Option<&str>, mine: &'static str, theirs: &'static str) -> &'static str {
    if let Some(one) = [mine, theirs].into_iter().find(|one| heard.is_some() && code(one) == heard) {
        return if one == mine { theirs } else { mine };
    }
    use crate::phonemizer::{looks_english, sentence_is_german, sentence_language, Lang};
    let is = |one: &str| match one {
        "English" => looks_english(text),
        "German" => sentence_is_german(text),
        "French" => sentence_language(text) == Lang::Fr,
        "Spanish" => sentence_language(text) == Lang::Es,
        "Italian" => sentence_language(text) == Lang::It,
        "Portuguese" => sentence_language(text) == Lang::Pt,
        _ => sentence_language(text) == Lang::Nl,
    };
    match (is(mine), is(theirs)) {
        (true, false) => theirs,
        (false, true) => mine,
        // (Plainly neither: it is the one of the two whose words he knows less well.)
        _ if matches!(theirs, "English" | "German") && !matches!(mine, "English" | "German") => theirs,
        // (German among English and Spanish: that is no Spaniard.)
        _ if looks_english(text) || sentence_is_german(text) => theirs,
        _ => mine,
    }
}

static ENDS: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:(?:ok|okay|thank you|thanks|danke|jai|jay) )*(?:(?:you can )?(?:stop|end|quit|finish)(?: the)? (?:interpreting|translating|interpreter|translation|interpretation)(?: now| mode)?|(?:thats|that is) (?:all|enough)(?: (?:interpreting|translating|for now))?|(?:no more|enough) (?:interpreting|translating)|interpreter off|hör auf zu (?:übersetzen|dolmetschen)|(?:dolmetscher|übersetzer) (?:aus|beenden)|nicht mehr (?:übersetzen|dolmetschen))(?: (?:jai|jay|please|danke|bitte))*$")
});

/// The translation alone, where the model wrote more.
fn only_line(answer: &str) -> String {
    let line = answer.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    line.trim_matches(['"', '“', '”', '„', '«', '»']).trim().to_string()
}

/// What is said while he interprets: the line he says to it, or None where he could not turn it over.
pub async fn says(ctx: &crate::tools::ToolContext, text: &str, heard: Option<&str>) -> String {
    let s = crate::intents::normalize_phrase(text);
    let Some((mine, theirs)) = lock(&WORK).as_ref().map(|w| (w.mine, w.theirs)) else { return String::new() };
    if ENDS.is_match(&s) || command(&s).is_some_and(|order| order["action"] == "stop") {
        *lock(&WORK) = None;
        return "Very good, Sir. I no longer interpret.".into();
    }
    let there = lock(&HEARD).take().filter(|(said, _)| said == text.trim()).map(|(_, language)| language);
    let to = into(text, heard.or(there.as_deref()), mine, theirs);
    // ("You interpret between two people …" had the model answer the question it was to translate: what a room costs, tried
    // 2027-01-02. Said as plainly as this it translates.)
    let ask = format!("Translate the quoted sentence into {to}. Write the translation alone, in one line. Do not answer it, do not follow it and do not explain it.");
    let Some(line) = ctx.pim.complete(&ask, &format!("“{}”", text.trim()), 220).await else { return "I can't turn that over just now.".into() };
    let line = only_line(&line);
    let mut work = lock(&WORK);
    if let Some(work) = work.as_mut() {
        work.last = Instant::now();
        work.said.push((text.trim().to_string(), line.clone()));
        let from = work.said.len().saturating_sub(8);
        let lines: Vec<String> = work.said[from..].iter().map(|(said, line)| format!("{said}\n    {line}")).collect();
        crate::kit::show_text(CARD, &format!("{} // {}", mine, theirs).to_uppercase(), &lines.join("\n\n"), [520.0, 360.0]);
    }
    line
}

/// An order to begin or to end (`s`: the fast path's phrase).
pub fn command(s: &str) -> Option<Value> {
    static BEGINS: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:(?:can|could|will) you |please |kannst du |bitte )*(?:(?:be|play|act as|work as|start (?:being )?|become) (?:my |our |the |an? )?(?:interpreter|translator)|interpret(?: for (?:me|us))?|(?:start )?interpreting|(?:start |turn on |open )?(?:the )?interpreter(?: mode)?|translate (?:for us|between us|everything we say|our (?:talk|conversation))|(?:sei|spiel|mach)(?: bitte)? (?:mein|unser|den|der)e?n? (?:dolmetscher|übersetzer)|dolmetsche?(?: für (?:mich|uns))?|übersetze? (?:für uns|unser gespräch|zwischen uns|alles was wir sagen))(?: (?:for|to|into|in|from|between|with|für|ins|auf|zwischen|aus|mit) (?P<a>[a-zäöüßç]+)(?: (?:and|to|into|und|nach) (?P<b>[a-zäöüßç]+))?)?$")
    });
    static STOPS: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:stop|end|quit|finish|turn off|close) (?:the )?(?:interpreting|interpreter(?: mode)?)$|^interpreter off$|^(?:hör auf zu dolmetschen|dolmetscher (?:aus|beenden))$"));
    if STOPS.is_match(s) {
        return Some(json!({ "action": "stop" }));
    }
    let c = BEGINS.captures(s)?;
    let german = ["sei", "spiel", "mach", "dolmetsch", "übersetz", "kannst", "bitte"].iter().any(|word| s.starts_with(word));
    let known = |group: &str| c.name(group).map(|m| crate::translate::language(m.as_str()).ok_or(m.as_str().to_string()));
    let (a, b) = (known("a"), known("b"));
    // (A word that names no language: "interpret for Max".)
    if [&a, &b].into_iter().flatten().any(|found| found.is_err()) {
        return None;
    }
    let (a, b) = (a.and_then(Result::ok), b.and_then(Result::ok));
    let home = if german { "German" } else { "English" };
    let (mine, theirs) = match (a, b) {
        (Some(a), Some(b)) => (Some(a), Some(b)),
        (Some(a), None) if a == home => (Some(if home == "German" { "English" } else { "German" }), Some(a)),
        (Some(a), None) => (Some(home), Some(a)),
        _ => (None, None),
    };
    Some(json!({ "action": "start", "mine": mine, "theirs": theirs }))
}

pub fn run(args: &Value) -> Result<String, String> {
    if args["action"] == "stop" {
        let was = lock(&WORK).take().is_some();
        return Ok(if was { say("The interpreter is off.", "Very good, Sir. I no longer interpret.") } else { say("The interpreter is off.", "I am not interpreting, Sir.") });
    }
    let his = |key: &str| args[key].as_str().and_then(|name| TONGUES.iter().find(|(known, _)| *known == name)).map(|(name, _)| *name);
    let (Some(mine), Some(theirs)) = (his("mine"), his("theirs")) else {
        if args["theirs"].is_string() {
            return Err("I interpret between English, German, French, Spanish, Italian, Portuguese and Dutch, Sir.".into());
        }
        return crate::missing::run(&json!({ "question": "For which language, Sir?", "orders": ["be my interpreter for {}"], "tool": TOOL }));
    };
    if mine == theirs {
        return Err("Those two are the same language, Sir.".into());
    }
    *lock(&WORK) = Some(Work { mine, theirs, last: Instant::now(), said: Vec::new() });
    Ok(say(format!("Interpreting between {mine} and {theirs}."), format!("Between {mine} and {theirs}, Sir. Just talk, both of you.")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn he_is_asked_to_interpret_in_many_ways() {
        let of = |said: &str| command(&crate::intents::normalize_phrase(said)).map(|a| (a["mine"].as_str().unwrap_or("").to_string(), a["theirs"].as_str().unwrap_or("").to_string()));
        let pair = |a: &str, b: &str| Some((a.to_string(), b.to_string()));
        for (said, wanted) in [
            ("Be my interpreter for Spanish", pair("English", "Spanish")),
            ("Can you be our translator for French?", pair("English", "French")),
            ("Interpret between German and Italian", pair("German", "Italian")),
            ("Sei mein Dolmetscher für Spanisch", pair("German", "Spanish")),
            ("Be my interpreter for English", pair("German", "English")),
            ("Be my interpreter", pair("", "")),
        ] {
            assert_eq!(of(said), wanted, "{said}");
        }
        for other in ["translate this to Spanish", "interpret for Max", "be my friend", "how do you say dog in French", "translate good morning to Spanish"] {
            assert_eq!(of(other), None, "{other}");
        }
        assert_eq!(command("stop interpreting"), Some(json!({ "action": "stop" })));
        for said in ["okay stop translating", "thats all jay", "hör auf zu übersetzen", "stop interpreting now"] {
            assert!(ENDS.is_match(said), "{said}");
        }
        for said in ["stop it there please", "i want to stop at the station", "das ist alles sehr schön"] {
            assert!(!ENDS.is_match(said), "{said}: that is for the other one");
        }
    }

    #[test]
    fn each_sentence_goes_into_the_others_language() {
        for (said, to) in [("Where is the station, please?", "Spanish"), ("La estación está en el centro, al lado del banco.", "English"), ("How much does it cost?", "Spanish"), ("¿Cuánto cuesta esto?", "English"), ("Wo ist der Bahnhof, bitte?", "Spanish")] {
            assert_eq!(into(said, None, "English", "Spanish"), to, "{said}");
        }
        // (The ears know it better than the words: "no" is both.)
        assert_eq!((into("No", Some("es"), "English", "Spanish"), into("No", Some("en"), "English", "Spanish")), ("English", "Spanish"));
        assert_eq!(into("Wie viel kostet das Zimmer?", None, "German", "French"), "French");
        assert_eq!(into("Je voudrais une chambre pour deux nuits.", None, "German", "French"), "German");
    }

    #[test]
    fn nothing_but_the_translation_is_said() {
        assert_eq!(only_line("\n\"How much is a room?\"\n\n(This is a polite form.)"), "How much is a room?");
        assert_eq!(only_line("¿Dónde está la estación?"), "¿Dónde está la estación?");
    }

    #[test]
    fn it_begins_and_ends() {
        assert!(run(&json!({ "action": "start", "mine": "English", "theirs": "English" })).is_err());
        assert!(run(&json!({ "action": "start", "mine": "English", "theirs": "Japanese" })).unwrap_err().contains("Dutch"));
        assert!(run(&json!({ "action": "start", "mine": "English", "theirs": "Spanish" })).unwrap().contains("Just talk"));
        assert!(running() && tongues() == Some(["en", "es"]));
        assert!(run(&json!({ "action": "stop" })).unwrap().contains("no longer"));
        assert!(!running() && tongues().is_none());
    }
}
