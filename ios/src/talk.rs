//! The conversation on the Talk page: what Sir said, what came back, and what the PC sent on its own. Plain data; `talking.rs` shows it.

use crate::pages::Act;
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    Sir,
    Jai,
    /// What he brought on his own, or a word of the app's.
    Pushed,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub who: Who,
    /// (Empty: it is waited for.)
    pub text: String,
    /// A key under it: what it is called, and what it opens.
    pub key: Option<(String, Opens)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Opens {
    /// A window of his (its id and its title).
    Window(String, String),
    /// A file from the PC (its number there and its name).
    File(String, String),
    Link(String),
}

/// What the PC wants done on this device, besides showing a line.
#[derive(Clone, Debug, PartialEq)]
pub enum Order {
    /// His window, brought here by word.
    Shows(String, String),
    /// Hands-free on or off, and the PC's sound here on or off (None: as it is).
    Listens { ear: Option<bool>, sound: Option<bool> },
    /// The camera reads: a code, or a page of text.
    Scans(Act),
}

/// As many lines as a conversation keeps.
const MANY: usize = 200;

#[derive(Default)]
pub struct Talk {
    pub lines: Vec<Line>,
    /// The number of the last message of the PC's that was seen; whether any was asked for yet.
    since: u64,
    told: bool,
    inside: bool,
}

impl Talk {
    pub fn adds(&mut self, who: Who, text: &str) {
        self.lines.push(Line { who, text: text.into(), key: None });
        let over = self.lines.len().saturating_sub(MANY);
        self.lines.drain(..over);
    }

    /// Sir said that (None: it is still being written down), and his answer is waited for.
    pub fn asks(&mut self, text: Option<&str>) {
        self.adds(Who::Sir, text.unwrap_or(""));
        self.adds(Who::Jai, "");
    }

    pub fn waits(&self) -> bool {
        self.lines.iter().any(|line| line.text.is_empty())
    }

    /// The answer came: what he heard (at the talk key), what he says, and the window that goes with it: a key under his words, or
    /// one that is to open now.
    pub fn answered(&mut self, answer: &Value) -> Option<Opens> {
        let of = |what: &str| answer[what].as_str().filter(|text| !text.trim().is_empty()).map(str::to_string);
        let window = answer["view"]["id"].as_str().map(|id| (id.to_string(), answer["view"]["title"].as_str().unwrap_or("The window").to_string()));
        // (The newest that waits: what was heard hands-free has its lines under a question that still waits for its own answer.)
        let mut open = self.lines.iter_mut().rev().filter(|line| line.text.is_empty()).collect::<Vec<_>>();
        if let Some(line) = open.iter_mut().find(|line| line.who == Who::Sir) {
            line.text = of("heard").unwrap_or_else(|| "(nothing heard)".into());
        }
        if let Some(line) = open.iter_mut().find(|line| line.who == Who::Jai) {
            line.text = of("reply").or_else(|| of("error")).or_else(|| of("did")).unwrap_or_else(|| "Done.".into());
            line.key = window.clone().map(|(id, title)| (format!("Show {title}"), Opens::Window(id, title)));
        }
        window.filter(|_| answer["view"]["now"] == true).map(|(id, title)| Opens::Window(id, title))
    }

    /// Heard from afar, hands-free: both at once.
    pub fn heard(&mut self, answer: &Value) -> Option<Opens> {
        self.asks(None);
        self.answered(answer)
    }

    /// Where the PC goes on counting its messages from. (He numbers his own anew where he runs in the app itself.)
    pub fn since(&self) -> u64 {
        self.since
    }

    /// The PC's state came: the messages in it that are new, as lines here and as orders for the device. `me`: what this device is.
    pub fn takes(&mut self, state: &Value, me: &str) -> Vec<Order> {
        let inside = state["inside"] == true;
        if inside != self.inside {
            (self.inside, self.since, self.told) = (inside, 0, false);
        }
        let mut orders = Vec::new();
        for message in state["outbox"].as_array().into_iter().flatten() {
            let id = message["id"].as_u64().unwrap_or(0);
            if id <= self.since {
                continue;
            }
            self.since = id;
            orders.extend(self.pushed(message["text"].as_str().unwrap_or(""), me));
        }
        self.told = true;
        orders
    }

    fn pushed(&mut self, text: &str, me: &str) -> Option<Order> {
        let mut parts = text.split('|');
        let (kind, mut next) = (parts.next().unwrap_or(""), || parts.next().unwrap_or("").to_string());
        let for_me = |to: &str| to.is_empty() || to == me || to == "tablet" && me == "iPad";
        // (What he did here before the app was opened anew is over.)
        let old = !self.told;
        match kind {
            // (An order for the app's own hands: `hub`.)
            "ACT" => None,
            "VIEW" => {
                let (id, title, to) = (next(), next(), next());
                (!old && for_me(&to)).then_some(Order::Shows(id, title))
            }
            "OFFER" => {
                let (id, title, to) = (next(), next(), next());
                if !old && for_me(&to) {
                    // (Where he has answered nothing here, on another device of Sir's, it gets a line of its own.)
                    if !self.lines.iter().any(|line| line.who == Who::Jai && line.key.is_none()) {
                        self.adds(Who::Jai, &format!("{title} is open."));
                    }
                    if let Some(line) = self.lines.iter_mut().rev().find(|line| line.who == Who::Jai && line.key.is_none()) {
                        line.key = Some((format!("Show {title}"), Opens::Window(id, title)));
                    }
                }
                None
            }
            "LISTEN" => {
                let (to, how) = (next(), next());
                (!old && for_me(&to)).then(|| match how.as_str() {
                    "ear" => Order::Listens { ear: Some(true), sound: None },
                    "deaf" => Order::Listens { ear: Some(false), sound: Some(false) },
                    how => Order::Listens { ear: None, sound: Some(how == "on") },
                })
            }
            "AIRDROP" => {
                let (id, name) = (next(), next());
                self.adds(Who::Pushed, &format!("From the PC: {name}"));
                if let Some(line) = self.lines.last_mut() {
                    line.key = Some(("Save it".into(), Opens::File(id, name)));
                }
                None
            }
            "SCAN" => (!old).then(|| {
                self.adds(Who::Pushed, "J.A.I. opened the scanner.");
                Order::Scans(if text.ends_with("document") { Act::Paper } else { Act::Code })
            }),
            _ => {
                self.adds(Who::Pushed, text);
                let link = text.split_whitespace().find(|word| word.starts_with("https://") || word.starts_with("http://"));
                if let (Some(link), Some(line)) = (link, self.lines.last_mut()) {
                    line.key = Some(("Open the link".into(), Opens::Link(link.trim_end_matches(['.', ',', ')']).into())));
                }
                None
            }
        }
    }
}

/// The word under him: what he does now (`waits`: an answer is on its way; `hears`: Sir speaks at the talk key; `ear`: hands-free).
pub fn word(state: &Value, lost: bool, says: bool, waits: bool, hears: bool, ear: bool, empty: bool) -> String {
    let (does, detail) = (state["state"].as_str().unwrap_or("idle").to_lowercase(), state["detail"].as_str().unwrap_or("").trim_end_matches('…'));
    if !state["paused"].is_null() {
        return "Paused".into();
    }
    match () {
        () if says || does == "speaking" => "Speaking".into(),
        () if waits || does == "thinking" => if does == "thinking" && !detail.is_empty() { detail.into() } else { "Thinking".into() },
        () if hears || does == "listening" => "Listening".into(),
        () if lost => String::new(),
        () if ear => "Listening for \u{201C}Jay\u{201D}".into(),
        () if empty => "Tap and talk".into(),
        () => String::new(),
    }
}

/// What stands at the top: that he can't be reached, else where he is when he is not here, or who of his guests this is.
pub fn whose(state: &Value, lost: bool) -> String {
    match () {
        () if lost => "No connection to the PC".into(),
        () if state["role"] == "guest" => state["name"].as_str().unwrap_or("").into(),
        () if state["inside"] == true => "Without the PC".into(),
        () if state["tv"]["there"] == true => "On the TV".into(),
        () => String::new(),
    }
}

/// A view of his stands on the PC that the fingers can work: what the key is called that leads to them.
pub fn steers(state: &Value) -> Option<String> {
    match state["touch"][0].as_str()? {
        "Earth" => Some("Steer the Earth".into()),
        view => Some(format!("Steer {view}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn texts(talk: &Talk) -> Vec<&str> {
        talk.lines.iter().map(|line| line.text.as_str()).collect()
    }

    #[test]
    fn a_question_waits_for_its_answer() {
        let mut talk = Talk::default();
        talk.asks(Some("What time is it?"));
        assert!(talk.waits());
        talk.answered(&json!({ "reply": "It is 9:41, Sir." }));
        assert_eq!((texts(&talk), talk.waits()), (vec!["What time is it?", "It is 9:41, Sir."], false));
        // At the talk key: what was heard comes with the answer, and a window with it.
        talk.asks(None);
        assert_eq!(talk.answered(&json!({ "heard": "Show me the Earth", "reply": "", "did": "There it is.", "view": { "id": "earth", "title": "Earth" } })), None);
        assert_eq!(texts(&talk)[2..], ["Show me the Earth", "There it is."]);
        assert_eq!(talk.lines[3].key, Some(("Show Earth".into(), Opens::Window("earth".into(), "Earth".into()))));
        assert!(talk.heard(&json!({ "error": "Link lost", "view": { "id": "chess", "title": "Chess", "now": true } })).is_some());
        assert_eq!(texts(&talk)[4..], ["(nothing heard)", "Link lost"]);
        // Heard hands-free while a typed question waits: each answer comes to its own.
        talk.asks(Some("Who wrote Faust?"));
        talk.heard(&json!({ "heard": "Pause", "reply": "Paused." }));
        talk.answered(&json!({ "reply": "Goethe, Sir." }));
        assert_eq!(texts(&talk)[6..], ["Who wrote Faust?", "Goethe, Sir.", "Pause", "Paused."]);
        for n in 0..300 {
            talk.adds(Who::Pushed, &n.to_string());
        }
        assert_eq!(talk.lines.len(), MANY);
    }

    /// Each message once; what was done before the app was opened is not done again; and only what is meant for this device.
    #[test]
    fn what_the_pc_sends_comes_once_and_to_the_right_one() {
        let state = |from: u64, all: &[&str]| json!({ "outbox": all.iter().enumerate().map(|(n, text)| json!({ "id": from + n as u64, "text": text })).collect::<Vec<_>>() });
        let mut talk = Talk::default();
        assert_eq!(talk.takes(&state(1, &["SCAN|code", "See https://example.org/a."]), "phone"), []);
        assert_eq!((texts(&talk), talk.since()), (vec!["See https://example.org/a."], 2));
        assert_eq!(talk.lines[0].key, Some(("Open the link".into(), Opens::Link("https://example.org/a".into()))));
        assert_eq!(talk.takes(&state(1, &["VIEW|chess|Chess", "See it"]), "phone"), [], "seen already");
        // (A window he opened for another device: nothing was said here that it could hang on.)
        let mut other = Talk::default();
        other.takes(&state(1, &[]), "iPad");
        other.takes(&state(1, &["OFFER|chess|Chess|iPad", "OFFER|earth|Earth|phone"]), "iPad");
        assert_eq!((texts(&other), other.waits()), (vec!["Chess is open."], false));
        assert_eq!(other.lines[0].key, Some(("Show Chess".into(), Opens::Window("chess".into(), "Chess".into()))));
        let now = talk.takes(&state(3, &["VIEW|earth|Earth|phone", "VIEW|chess|Chess|iPad", "LISTEN|phone|ear", "LISTEN||off", "SCAN|document", "AIRDROP|7|plan.pdf", "ACT|9|call"]), "phone");
        assert_eq!(now, [Order::Shows("earth".into(), "Earth".into()), Order::Listens { ear: Some(true), sound: None }, Order::Listens { ear: None, sound: Some(false) }, Order::Scans(Act::Paper)]);
        assert_eq!(talk.lines.last().unwrap().key, Some(("Save it".into(), Opens::File("7".into(), "plan.pdf".into()))));
        // Inside the app he counts his own messages, from the beginning.
        let mut inside = state(1, &["Hello"]);
        inside["inside"] = json!(true);
        talk.takes(&inside, "phone");
        assert_eq!(talk.lines.last().unwrap().text, "Hello");
    }

    #[test]
    fn the_word_under_him_says_what_he_does() {
        let of = |state: &str, detail: &str| json!({ "state": state, "detail": detail });
        assert_eq!(word(&of("idle", ""), false, false, false, false, false, true), "Tap and talk");
        assert_eq!(word(&of("idle", ""), false, false, false, false, true, false), "Listening for \u{201C}Jay\u{201D}");
        assert_eq!(word(&of("thinking", "Looking it up…"), false, false, true, false, false, false), "Looking it up");
        assert_eq!(word(&of("idle", ""), false, true, true, false, false, false), "Speaking");
        assert_eq!(word(&of("idle", ""), true, false, false, false, true, true), "");
        assert_eq!(word(&json!({ "paused": "18:00" }), false, false, false, false, false, false), "Paused");
        assert_eq!((steers(&json!({ "touch": ["Earth", "Chess"] })), steers(&json!({ "touch": [] }))), (Some("Steer the Earth".into()), None));
        assert_eq!(whose(&json!({ "role": "sir", "inside": true }), false), "Without the PC");
        assert_eq!(whose(&json!({ "role": "sir", "tv": { "there": true } }), true), "No connection to the PC");
        assert_eq!((whose(&json!({ "role": "guest", "name": "max" }), false), whose(&json!({ "role": "sir" }), false)), ("max".into(), String::new()));
    }
}
