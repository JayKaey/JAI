//! Notes on the desktop (Sir chose them on 2026-12-04): "put a note on my screen: call mom at
//! 5" draws the note in light on the desktop, a card of its own that stays (across restarts:
//! `restore`) until Sir says it is done: "done with the mom note", "the milk note is done",
//! "take all notes off my screen". Closing its window is done too (`closed`). Kept in the kit's
//! store.

use crate::kit::say;
use crate::pattern::{re, Regex};
use serde_json::{json, Value};
use std::sync::LazyLock;

pub const TOOL: &str = "desktop_notes";
const KIND: &str = "desktop_notes";
/// A note's card: this and its key.
const CARD: &str = "note:";

static PUT: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:put|stick|pin|place|leave|write|make)\s+(?:me\s+)?(?:a\s+)?note\s+(?:on|onto|to)\s+(?:my|the)\s+(?:screen|desktop|monitor)(?:\s+(?:that\s+says|saying))?\s+(?P<text>.+)$|^(?:leg|kleb|pinn?e?|schreib|mach)\s+(?:mir\s+)?(?:eine\s+)?notiz\s+auf\s+(?:den\s+|meinen\s+)?(?:bildschirm|desktop)\s+(?P<text2>.+)$")
});
static DONE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:im\s+|i\s+am\s+)?done\s+with\s+the\s+(?P<a>.+?)\s+note$|^(?:the\s+)?(?P<b>.+?)\s+note\s+is\s+(?:done|finished)$|^(?:remove|delete|take\s+(?:down|away|off)|clear)\s+the\s+(?P<c>.+?)\s+note(?:\s+(?:from|off)\s+my\s+(?:screen|desktop))?$|^(?:remove|delete|take\s+down)\s+the\s+note\s+(?:about|with|that\s+says)\s+(?P<d>.+)$|^(?:die\s+)?(?P<e>.+?)\s*notiz\s+ist\s+erledigt$|^(?:entferne|lösche)\s+die\s+(?P<f>.+?)\s*notiz$")
});
static ALL: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:clear|remove|delete|take)\s+(?:all\s+)?(?:the\s+|my\s+)?(?:desktop\s+|screen\s+)?notes\s+(?:from|off)\s+(?:my|the)\s+(?:screen|desktop)$|^(?:clear|remove|delete)\s+all\s+(?:my\s+)?(?:desktop\s+|screen\s+)?notes$|^(?:entferne|lösche)\s+alle\s+notizen\s+(?:vom|von\s+meinem)\s+(?:bildschirm|desktop)$"));

/// A desktop note order: the tool's arguments. (`original`: the words as said, for the note's
/// own capitals and commas.)
pub fn command(s: &str, original: &str) -> Option<Value> {
    let s = s.trim().trim_end_matches(['?', '.', '!']).trim();
    if ALL.is_match(s) {
        return Some(json!({"action": "clear"}));
    }
    // ("Put a note on my desktop": what it says he asks.)
    static EMPTY: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:put|stick|pin|leave|write|make|add)\s+(?:me\s+)?(?:up\s+)?(?:a|another)\s+(?:sticky\s+|new\s+)?note\s+(?:on|onto)\s+(?:my|the)\s+(?:screen|desktop|monitor)$|^(?:kleb|pinn?|schreib|mach)e?\s+(?:mir\s+)?eine\s+notiz\s+auf\s+(?:den|meinen)\s+(?:bildschirm|desktop)$"));
    if EMPTY.is_match(s) {
        return Some(json!({"action": "put"}));
    }
    if let Some(c) = PUT.captures(s) {
        let heard = c.name("text").or_else(|| c.name("text2"))?.as_str().trim_start_matches(':').trim();
        // (What follows "screen" as it was said, with its capitals and its "5:30".)
        let lower = original.to_lowercase();
        let text = ["screen", "desktop", "monitor", "bildschirm"]
            .iter()
            .filter_map(|w| lower.find(w).map(|i| i + w.len()))
            .min()
            .and_then(|i| original.get(i..))
            .map(|t| t.trim_start_matches(|c: char| c == ':' || c == ',' || c.is_whitespace()))
            .map(|t| t.strip_prefix("that says ").or_else(|| t.strip_prefix("saying ")).unwrap_or(t).trim_end_matches('.').trim())
            .filter(|t| !t.is_empty())
            .unwrap_or(heard);
        return Some(json!({"action": "put", "text": text}));
    }
    let c = DONE.captures(s)?;
    let what = ["a", "b", "c", "d", "e", "f"].iter().find_map(|g| c.name(g))?.as_str().trim();
    // ("Delete the last note" is the notebook's; the last note on the screen is the newest here.)
    if newest(what) && !["screen", "desktop", "bildschirm"].iter().any(|w| s.contains(w)) {
        return None;
    }
    (!what.is_empty()).then(|| json!({"action": "done", "what": what}))
}

/// "last", "latest": the newest note, not one holding the word.
fn newest(what: &str) -> bool {
    matches!(what, "last" | "latest" | "newest" | "letzte" | "neueste")
}

/// The notes kept: (key, text), oldest first.
fn notes() -> Vec<(String, String)> {
    crate::kit::list(KIND).into_iter().map(|(key, v, _)| (key, v["text"].as_str().unwrap_or("").to_string())).collect()
}

fn show(key: &str, text: &str) {
    let lines = (text.chars().count() / 30 + 1).min(8) as f32;
    crate::kit::show_text(&format!("{CARD}{key}"), "NOTE", text, [300.0, 70.0 + 22.0 * lines]);
}

/// The notes back on the desktop when he starts.
pub fn restore() {
    for (key, text) in notes() {
        show(&key, &text);
    }
}

/// A note's card was closed by hand: the note is done.
pub fn closed(card: &str) {
    if let Some(key) = card.strip_prefix(CARD) {
        crate::kit::remove(KIND, key);
    }
}

/// The note Sir means by a few of its words ("the mom note"): the one holding most of them,
/// the newest of equals.
fn meant(what: &str) -> Option<(String, String)> {
    if newest(what) {
        return notes().pop();
    }
    fitting(notes(), what).map(|(_, key, text)| (key, text))
}

/// The one of these `notes` that holds most of his words, the newest of equals: how many it lacks, its key, its text.
fn fitting(notes: Vec<(String, String)>, what: &str) -> Option<(usize, String, String)> {
    let asked: Vec<String> = crate::ear::words(what).into_iter().filter(|w| !matches!(w.as_str(), "the" | "a" | "my" | "about" | "die" | "meine")).collect();
    notes
        .into_iter()
        .map(|(key, text)| {
            let words = crate::ear::words(&text);
            let held = asked.iter().filter(|w| words.iter().any(|n| n == *w || (w.len() > 3 && n.starts_with(w.as_str())))).count();
            (held, key, text)
        })
        .filter(|(held, _, _)| *held > 0)
        .max_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)))
        .map(|(held, key, text)| (asked.len() - held, key, text))
}

pub fn run(args: &Value) -> Result<String, String> {
    match args["action"].as_str().unwrap_or("") {
        "put" => {
            let Some(text) = args["text"].as_str().map(str::trim).filter(|t| !t.is_empty()) else {
                return crate::missing::run(&json!({"question": "What shall the note say, Sir?", "orders": ["write a note on my screen that says {}"], "tool": TOOL}));
            };
            let mut text = text.to_string();
            if let Some(first) = text.get(..1) {
                text.replace_range(..1, &first.to_uppercase());
            }
            let key = crate::kit::stamp();
            crate::kit::put(KIND, &key, &json!({"text": text}))?;
            show(&key, &text);
            Ok(say(format!("A note is on your desktop: {text}"), "It's on your desktop, Sir."))
        }
        "done" => {
            let what = args["what"].as_str().unwrap_or("");
            let Some((key, text)) = meant(what) else {
                // (One of the notebook's, where it holds every word: "take a note, the garage code is 4711".)
                let (_, key, text) = fitting(crate::kit_notes::noted(), what).filter(|(lacks, ..)| *lacks == 0).ok_or_else(|| format!("I have no note about {what}, Sir."))?;
                crate::kit_notes::forget(&key);
                return Ok(say(format!("Deleted the note: {text}"), "That note is gone, Sir."));
            };
            crate::kit::remove(KIND, &key);
            crate::kit::close_text(&format!("{CARD}{key}"));
            Ok(say(format!("Note done: {text}"), "Done, Sir. The note is gone."))
        }
        "clear" => {
            let all = notes();
            for (key, _) in &all {
                crate::kit::close_text(&format!("{CARD}{key}"));
            }
            crate::kit::clear(KIND);
            Ok(match all.len() {
                0 => say("There are no notes on your desktop.", "There are no notes on your desktop, Sir."),
                n => say(format!("{n} note{} taken off your desktop.", if n == 1 { "" } else { "s" }), "Your desktop is clear, Sir."),
            })
        }
        other => Err(format!("Desktop notes can't '{other}'.")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_of_the_notebook_goes_by_all_its_words() {
        let _kit = crate::kit::test_lock();
        for text in ["The garage code is 4711", "The code of the gym is 12"] {
            crate::kit_notes::notebook(&json!({"action": "add", "text": text})).unwrap();
        }
        let gone = |what: &str| run(&json!({"action": "done", "what": what}));
        assert!(gone("the cellar code").is_err() && crate::kit_notes::noted().len() == 2, "none that holds only a word of it");
        assert!(gone("the garage code").is_ok());
        assert_eq!(crate::kit_notes::noted().into_iter().map(|(_, text)| text).collect::<Vec<_>>(), ["The code of the gym is 12"]);
    }

    /// Sir chose them on 2026-12-04: "put a note on my screen: call mom at 5" stays until
    /// "done with the mom note".
    #[test]
    fn a_note_stays_on_the_desktop_until_it_is_done() {
        let _kit = crate::kit::test_lock();
        assert_eq!(command("put a note on my screen call mom at 5", "Put a note on my screen: call Mom at 5."), Some(json!({"action": "put", "text": "call Mom at 5"})));
        assert_eq!(command("stick a note on my desktop buy milk", "stick a note on my desktop buy milk"), Some(json!({"action": "put", "text": "buy milk"})));
        assert_eq!(command("leg mir eine notiz auf den bildschirm zahnarzt anrufen", "leg mir eine Notiz auf den Bildschirm Zahnarzt anrufen"), Some(json!({"action": "put", "text": "Zahnarzt anrufen"})));
        assert_eq!(command("put a note on my screen meeting at 5 30", "Put a note on my screen meeting at 5:30"), Some(json!({"action": "put", "text": "meeting at 5:30"})));
        assert_eq!(command("done with the mom note", ""), Some(json!({"action": "done", "what": "mom"})));
        assert_eq!(command("the milk note is done", ""), Some(json!({"action": "done", "what": "milk"})));
        assert_eq!(command("remove the note about the dentist", ""), Some(json!({"action": "done", "what": "the dentist"})));
        assert_eq!(command("take all notes off my screen", ""), Some(json!({"action": "clear"})));
        assert_eq!(command("delete the last note", ""), None, "the notebook's");
        assert_eq!(command("lösche die letzte notiz", ""), None, "the notebook's");
        assert_eq!(command("remove the last note from my screen", ""), Some(json!({"action": "done", "what": "last"})));
        for not in ["make a note", "note that the meeting moved", "put it on my screen", "show my notes"] {
            assert_eq!(command(not, not), None, "{not}");
        }

        run(&json!({"action": "put", "text": "call Mom at 5"})).unwrap();
        run(&json!({"action": "put", "text": "buy milk"})).unwrap();
        let cards = || notes().iter().filter(|(key, _)| crate::kit::text_is_up(&format!("{CARD}{key}"))).count();
        assert_eq!(cards(), 2, "each note is a card of its own");
        assert!(run(&json!({"action": "done", "what": "dentist"})).is_err());
        assert!(run(&json!({"action": "done", "what": "mom"})).unwrap().contains("Call Mom at 5"));
        assert_eq!(notes().iter().map(|(_, t)| t.as_str()).collect::<Vec<_>>(), ["Buy milk"]);
        // Closed by hand: done as well; and what is kept comes back when he starts.
        let (key, _) = notes().remove(0);
        crate::kit::close_text(&format!("{CARD}{key}"));
        restore();
        assert_eq!(cards(), 1);
        closed(&format!("{CARD}{key}"));
        assert!(notes().is_empty());
        run(&json!({"action": "put", "text": "water the plants"})).unwrap();
        run(&json!({"action": "put", "text": "feed the cat"})).unwrap();
        assert!(run(&json!({"action": "done", "what": "last"})).unwrap().contains("Feed the cat"), "the newest");
        assert!(run(&json!({"action": "clear"})).unwrap().contains("1 note taken off"));
        assert_eq!(cards(), 0);
    }
}
