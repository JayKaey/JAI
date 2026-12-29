//! "Show an alert that says dinner is ready", "put happy birthday on the screen", "throw up a critical alert":
//! words of Sir's, as large as they fit, in the middle of the screen he is using until he takes them down.
//! `gui_big_words` draws them.

use crate::kit::say;
use crate::pattern::{re, Regex};
use serde_json::{json, Value};
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::Instant;

pub const TOOL: &str = "words_on_screen";
/// (More than this is a note, not a sign.)
const MOST: usize = 160;

#[derive(Debug, Clone)]
pub struct Sign {
    pub text: String,
    /// A warning: in the alert colour.
    pub alert: bool,
    pub since: Instant,
}

static SIGN: Mutex<Option<Sign>> = Mutex::new(None);

fn sign() -> MutexGuard<'static, Option<Sign>> {
    SIGN.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn shown() -> Option<Sign> {
    sign().clone()
}

pub fn is_open() -> bool {
    sign().is_some()
}

pub fn close() {
    *sign() = None;
}

pub fn definition() -> Value {
    json!({"type": "function", "function": {"name": TOOL,
        "description": "Words large on Sir's screen: an alert or a warning that says something, a message, happy birthday. show (text; alert: in red) or close (dismiss it).",
        "parameters": {"type": "object", "required": ["action"], "properties": {
            "action": {"type": "string", "enum": ["show", "close"]},
            "text": {"type": "string"},
            "alert": {"type": "boolean"}
        }}}})
}

const ON: &str = r"(?:(?:on|across|over) (?:the |my )?(?:whole |entire |big )?(?:screen|monitor|display)|auf (?:den|dem|meinen|meinem) (?:ganzen )?(?:bildschirm|monitor))";
const LOOKS: &str = r"(?:critical|red|urgent|emergency|big|huge|large|giant|full ?screen|große[ns]?|rote[ns]?|kritische[ns]?|dringende[ns]?)";

/// `s`: the normalised phrase; `original`: as it was said, whose words the sign takes.
pub fn command(s: &str, original: &str) -> Option<Value> {
    // ("… an alert that says X", "… a banner with the words X on my screen")
    static SAYS: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(concat!(
            r"^(?:(?:show|display|throw|put|bring|pop|flash|give|raise|post)(?: me| us)?(?: up)? an? (?:{LOOKS} )*(?:alert|warning|message|notification|banner|sign)|send(?: me| us)? an? (?:{LOOKS} )*(?:alert|warning|notification))(?: window| box)?(?: {ON})?",
            r" (?:(?:that |which )?(?:says?|saying|reads?|reading)|with (?:the )?(?:words?|text|message)|that)(?: that)? (?P<a>.+?)(?: {ON})?$",
            r"|^(?:zeige?|blende|mache?|gib)(?: mir| uns)?(?: mal)? eine?n? (?:{LOOKS} )*(?:warnung|warnmeldung|meldung|hinweis|schild|banner|benachrichtigung)(?: {ON})?(?: ein)?",
            r" (?:(?:(?:auf (?:der|dem) )?(?:die|der|das)? ?(?:sagt|steht)|mit (?:dem text|den worten|der aufschrift)) (?P<b>.+)|dass (?P<d>.+))$",
        ), LOOKS = LOOKS, ON = ON))
    });
    // ("Throw up a critical alert": what it says he asks.)
    static BARE: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(r"^(?:show|display|throw|put|bring|pop|flash|raise)(?: me| us)?(?: up)? an? (?:{LOOKS} )*(?:alert|warning)(?: window| box)?(?: {ON})?$|^(?:zeige?|blende)(?: mir| uns)?(?: mal)? eine (?:{LOOKS} )*(?:warnung|warnmeldung)(?: {ON})?(?: ein| an)?$"))
    });
    // ("Put the words game over on the screen", "write hello on my screen", "put happy birthday on the screen",
    // "show the words well done in big letters")
    static WORDS: LazyLock<Regex> = LazyLock::new(|| {
        const GREETS: &str = "happy|merry|welcome|hello|hi|good (?:morning|night|evening|luck)|congratulations|congrats|thank you|thanks|sorry|i love you|i miss you|game over|well done|alles gute|herzlichen glückwunsch|frohe|willkommen|hallo|danke|guten (?:morgen|abend)|gute nacht";
        const LARGE: &str = "in (?:big|large|huge|giant|großen) (?:letters|words|text|buchstaben)";
        re(&format!(concat!(
            r"^(?:put|show|display|write|print|flash|zeige?|schreibe?)(?: me| mir)?(?: up)? (?:the |die )?(?:words?|text|sentence|wort|worte|wörter) (?P<a>.+?) (?:{LARGE}|{ON})(?: {ON})?$",
            r"|^(?:write|schreibe?)(?: me| us| mir| uns)? (?P<b>.+?) (?:groß |big |large |{LARGE} )?{ON}$",
            r"|^(?:put|show|display|flash|blende|zeige?)(?: me| mir)?(?: up)? (?P<c>(?:{GREETS})(?: .+?)?) (?:{LARGE} )?(?:{ON}|{LARGE})(?: ein| an)?$",
        ), LARGE = LARGE, ON = ON, GREETS = GREETS))
    });
    // ("Write it on the screen", "write a note on my screen" are no words of a sign.)
    static NOT: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:an?|the|another|my|this|that|these|those|some|eine?n?|die|der|das|den|mein\w*) (?:\w+ )?(?:note|notes|memo|list|text|message|code|reminder|notiz|liste|nachricht|zettel)|it|that|this|something|down|es|das|was|etwas)\b"));
    static DOWN: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(concat!(
            r"^(?:dismiss|close|clear|hide|remove|take down|take away|get rid of|turn off|switch off|stop)(?: (?:the|this|that|your))? (?:{LOOKS} )*(?:alert|warning|banner|sign|message|words|text)(?: {ON})?$",
            r"|^take (?:the|this|that) (?:alert|warning|banner|sign|message|text) (?:down|away)$|^(?:dismiss|dismiss (?:it|that|this)|acknowledged?|got it|understood|verstanden)$",
            r"|^(?:schließe?|entferne?|blende|mache?|nimm) (?:die|das|den) (?:warnung|warnmeldung|meldung|hinweis|schild|banner|text|worte)(?: (?:aus|weg|zu|runter))?$",
        ), LOOKS = LOOKS, ON = ON))
    });
    let s = s.trim_end_matches(['?', '.', '!']);
    // (As on a bridge.)
    if matches!(s, "red alert" | "roter alarm" | "alarmstufe rot") {
        return Some(json!({"action": "show", "text": "Red alert", "alert": true}));
    }
    if matches!(s, "stand down" | "stand down red alert" | "cancel red alert" | "cancel the red alert" | "end the red alert" | "entwarnung") {
        return Some(json!({"action": "close"}));
    }
    if DOWN.is_match(s) {
        // ("Take the sign down" where none is up: he says so, and no program is looked for.)
        static NAMED: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:alert|warning|banner|sign|warnung|warnmeldung|schild)\b"));
        return (is_open() || NAMED.is_match(s)).then(|| json!({"action": "close"}));
    }
    if BARE.is_match(s) {
        return Some(json!({"action": "show", "alert": true}));
    }
    let (words, before) = if let Some(c) = SAYS.captures(s) {
        let words = ["a", "b", "d"].iter().find_map(|g| c.name(g))?;
        (words.as_str(), &s[..words.start()])
    } else {
        let c = WORDS.captures(s)?;
        (["a", "b", "c"].iter().find_map(|g| c.name(g))?.as_str(), "")
    };
    if NOT.is_match(words) && before.is_empty() {
        return None;
    }
    let alert = ["alert", "warn", "critical", "urgent", "emergency", " red ", " rote", "kritische", "dringende"].iter().any(|word| before.contains(word));
    let text = crate::ways::as_said(original, words);
    let mut args = json!({"action": "show", "text": if before.ends_with("dass ") { crate::whatsapp_client::main_clause(&text) } else { text }});
    if alert {
        args["alert"] = json!(true);
    }
    Some(args)
}

pub fn run(args: &Value) -> Result<String, String> {
    if args["action"] == "close" {
        return sign().take().map(|_| say("Taken down.", "Done, Sir.")).ok_or_else(|| "There is no alert on your screen, Sir.".into());
    }
    let alert = args["alert"] == true;
    let text: String = args["text"].as_str().unwrap_or("").trim().chars().take(MOST).collect();
    if text.is_empty() {
        let order = if alert { "show an alert that says {}" } else { "show a message that says {}" };
        return crate::missing::run(&json!({"question": "What should it say, Sir?", "orders": [order], "tool": TOOL}));
    }
    let line = format!("On the screen: {text}");
    *sign() = Some(Sign { text, alert, since: Instant::now() });
    Ok(say(line, "It's up, Sir."))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(said: &str) -> Option<Value> {
        command(&crate::intents::normalize_phrase(said), said)
    }

    #[test]
    fn big_words_are_read_out_of_the_order() {
        for (said, text, alert) in [
            ("Show an alert that says dinner is ready", "dinner is ready", true),
            ("Show an alert that says: Don't forget the pizza!", "Don't forget the pizza", true),
            ("Throw up a big red warning saying Max is coming on my screen", "Max is coming", true),
            ("Put up a sign that says Do Not Disturb", "Do Not Disturb", false),
            ("Show a message on my screen that says I'll be back in 5 minutes", "I'll be back in 5 minutes", false),
            ("Put happy birthday Max on the screen", "happy birthday Max", false),
            ("Write hello on my screen", "hello", false),
            ("Show the words game over in big letters", "game over", false),
            ("Schreib Hallo auf den Bildschirm", "Hallo", false),
            ("Zeig eine rote Warnung mit dem Text Essen ist fertig", "Essen ist fertig", true),
        ] {
            let args = order(said).unwrap_or_else(|| panic!("{said}"));
            assert_eq!((args["action"].as_str(), args["text"].as_str(), args["alert"] == true), (Some("show"), Some(text), alert), "{said}");
        }
        for said in ["Throw up a critical alert", "Show a warning on the screen", "Zeig eine Warnung auf dem Bildschirm"] {
            assert_eq!(order(said), Some(json!({"action": "show", "alert": true})), "{said}");
        }
        for not in [
            "write a note on my screen", "write me a note on my screen", "show the weather on my screen", "put Discord on the screen", "write it on the screen", "show me the message from Max", "alert me at five", "alert me when the download is done",
            "show me the words of this song", "write hello", "put the timer on my screen", "show me the text on the screen", "say dinner is ready", "show me the warnings", "put a picture of a cat on my screen",
        ] {
            assert_eq!(order(not), None, "{not}");
        }
    }

    #[test]
    fn a_sign_stands_until_it_is_taken_down() {
        assert_eq!(order("dismiss"), None, "nothing is up");
        assert_eq!(order("take the sign down"), Some(json!({"action": "close"})), "he says that there is none");
        assert_eq!(order("Red alert!"), Some(json!({"action": "show", "text": "Red alert", "alert": true})));
        assert_eq!(order("Stand down."), Some(json!({"action": "close"})));
        assert_eq!(order("show a notification that says hello"), Some(json!({"action": "show", "text": "hello"})));
        assert_eq!(order("send a notification that dinner is ready"), Some(json!({"action": "show", "text": "dinner is ready"})));
        assert_eq!(order("zeig eine Benachrichtigung, dass das Essen fertig ist"), Some(json!({"action": "show", "text": "das Essen ist fertig"})));
        assert!(run(&json!({"action": "close"})).is_err());
        run(&json!({"action": "show", "text": "Dinner", "alert": true})).unwrap();
        assert!(shown().is_some_and(|sign| sign.text == "Dinner" && sign.alert));
        for said in ["Dismiss", "dismiss the alert", "close the alert", "Take the warning down", "Schließ die Warnung"] {
            assert_eq!(order(said), Some(json!({"action": "close"})), "{said}");
        }
        assert!(run(&json!({"action": "close"})).is_ok() && !is_open());
        assert!(run(&json!({"action": "show", "alert": true})).unwrap().contains("What should it say"));
    }
}
