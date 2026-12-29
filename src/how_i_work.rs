//! "Bring up your flow diagram", "how do you work?", "why was that so slow?": the way of Sir's last sentence
//! through him, stage by stage, with the times it really took. Kept in memory only, the last two of them;
//! `gui_how_i_work` draws it while it happens.

use crate::kit::say;
use crate::pattern::{re, Regex};
use crate::tools::ToolContext;
use chrono::{DateTime, Local};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::Instant;

pub const TOOL: &str = "how_i_work";

/// Who found out what Sir wants.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mind {
    /// A fixed rule, without a language model.
    Rules,
    /// The language model, which picks one of his orders by examples.
    Orders,
    /// The language model in conversation.
    Talk,
}

/// A tool of his at work, in milliseconds after the end of Sir's sentence.
#[derive(Debug, Clone, PartialEq)]
pub struct Used {
    pub name: String,
    pub from: u64,
    pub took: u64,
    pub worked: bool,
}

/// One sentence of Sir's on its way through him. Every time is in milliseconds after its end.
#[derive(Debug, Clone)]
pub struct Turn {
    pub words: String,
    pub at: DateTime<Local>,
    pub began: Instant,
    /// When it stood there in letters (none: it was typed).
    pub written: Option<u64>,
    pub mind: Option<(Mind, u64)>,
    pub tools: Vec<Used>,
    /// The language model's first word, his first sound, and the end.
    pub word: Option<u64>,
    pub sound: Option<u64>,
    pub over: Option<u64>,
}

/// What stands behind the stages on this PC.
#[derive(Debug, Clone, Default)]
pub struct Facts {
    pub whisper: String,
    pub model: String,
    pub voice: String,
    pub tools: usize,
}

/// The sentence on its way (or the last one), and the one before it.
static TURNS: Mutex<(Option<Turn>, Option<Turn>)> = Mutex::new((None, None));
static FACTS: Mutex<Option<Facts>> = Mutex::new(None);
static OPEN: AtomicBool = AtomicBool::new(false);

fn turns() -> MutexGuard<'static, (Option<Turn>, Option<Turn>)> {
    TURNS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Sir's sentence is there, `began` when he stopped speaking.
pub fn begins(words: &str, spoken: bool, began: Instant) {
    let mut turns = turns();
    let now = Turn {
        words: words.to_string(),
        at: Local::now(),
        began,
        written: spoken.then(|| began.elapsed().as_millis() as u64),
        mind: None,
        tools: Vec::new(),
        word: None,
        sound: None,
        over: None,
    };
    turns.1 = turns.0.replace(now);
    drop(turns);
    crate::gui::refresh();
}

/// Notes something of the sentence that is on its way, with the time since its end.
fn note(what: impl FnOnce(&mut Turn, u64)) {
    if let Some(turn) = turns().0.as_mut() {
        let at = turn.began.elapsed().as_millis() as u64;
        what(turn, at);
    }
}

pub fn decided(mind: Mind) {
    note(|turn, at| {
        turn.mind.get_or_insert((mind, at));
    });
}

/// A tool he used for it. (What runs once the sentence is answered is none of it.)
pub fn used(name: &str, took: u64, worked: bool) {
    note(|turn, at| {
        if turn.over.is_none() && turn.mind.is_some() && took <= at {
            turn.tools.push(Used { name: name.to_string(), from: at - took, took, worked });
        }
    });
}

pub fn first_word() {
    note(|turn, at| {
        turn.word.get_or_insert(at);
    });
}

pub fn first_sound() {
    note(|turn, at| {
        turn.sound.get_or_insert(at);
    });
}

pub fn over() {
    note(|turn, at| {
        turn.over.get_or_insert(at);
    });
}

pub fn last() -> Option<Turn> {
    turns().0.clone()
}

pub fn facts() -> Facts {
    FACTS.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default()
}

pub fn is_open() -> bool {
    OPEN.load(Ordering::Acquire)
}

pub fn close() {
    OPEN.store(false, Ordering::Release);
}

impl Turn {
    /// The stages in their order: what he did, from when to when.
    pub fn stages(&self) -> Vec<(Stage, u64, u64)> {
        let worked = self.tools.iter().map(|tool| tool.from + tool.took).max();
        let ends = [
            (Stage::Written, self.written),
            (Stage::Understood, self.mind.map(|(_, at)| at)),
            (Stage::Done, worked),
            (Stage::Worded, self.word),
            (Stage::Voice, self.sound),
        ];
        let mut from = 0;
        let mut stages = Vec::new();
        for (stage, end) in ends {
            // (A model's first word can come before the tool it calls for: no stage begins before the last ended.)
            if let Some(end) = end.filter(|end| *end >= from) {
                stages.push((stage, from, end));
                from = end;
            }
        }
        if let (None, Some(end)) = (self.sound, self.over.filter(|end| *end > from)) {
            stages.push((Stage::Shown, from, end));
        }
        stages
    }

    /// When Sir had his answer: his first sound, else the end.
    pub fn answered(&self) -> Option<u64> {
        self.sound.or(self.over)
    }

    /// "It took 1.4 seconds: 0.4 to write down what you said, 0.6 for the work itself, 0.3 until my voice was there."
    pub fn account(&self) -> Option<String> {
        let all = self.answered()?;
        let parts: Vec<String> = self.stages().iter().filter(|(_, from, to)| to - from >= 100).map(|(stage, from, to)| format!("{} {}", seconds(to - from), stage.words())).collect();
        Some(match parts.as_slice() {
            _ if all < 100 => "It took less than a tenth of a second".into(),
            [] | [_] => format!("It took {} seconds", seconds(all)),
            _ => format!("It took {} seconds: {}", seconds(all), crate::briefing::join_and(&parts)),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Stage {
    Written,
    Understood,
    Done,
    Worded,
    Voice,
    Shown,
}

impl Stage {
    fn words(self) -> &'static str {
        match self {
            Self::Written => "to write down what you said",
            Self::Understood => "to understand it",
            Self::Done => "for the work itself",
            Self::Worded => "until the language model's first word",
            Self::Voice => "until my voice was there",
            Self::Shown => "until it was done",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Written => "WRITTEN",
            Self::Understood => "UNDERSTOOD",
            Self::Done => "DONE",
            Self::Worded => "WORDED",
            Self::Voice => "VOICE",
            Self::Shown => "SHOWN",
        }
    }
}

/// "0.4", "12".
pub fn seconds(ms: u64) -> String {
    if ms < 9_950 { format!("{:.1}", ms as f32 / 1000.0) } else { format!("{}", (ms + 500) / 1000) }
}

pub fn definition() -> Value {
    json!({"type": "function", "function": {"name": TOOL,
        "description": "Show my flow diagram: how I work, stage by stage, live, with the times of the last answer. Or tell how long the last answer took and why it was slow.",
        "parameters": {"type": "object", "properties": {"action": {"type": "string", "enum": ["show", "time", "close"]}}}}})
}

pub fn command(s: &str) -> Option<Value> {
    static SHOW: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:(?:show me|show|bring up|pull up|put up|open up|open|throw up|let me see|give me)(?: me)? )?(?:(?:the|your|a|that) )?(?:flow ?(?:diagram|chart)|(?:work|process) ?flow|inner workings)(?: (?:of|for|on|about) (?:how you (?:work|function|think)|yourself|you|your mind))?$",
            r"|^how do you (?:actually |really )?(?:work|function)(?: inside| internally| under the hood)?$",
            r"|^(?:show me|explain|explain to me|tell me|let me see) how you (?:actually |really )?(?:work|function)(?: inside| internally)?$",
            r"|^wie (?:funktionierst|arbeitest) du(?: eigentlich| genau| denn)*$",
            r"|^(?:zeig|zeige|erklär|erkläre)(?: mir)?(?: mal)? (?:wie du (?:funktionierst|arbeitest)|dein (?:fluss|ablauf)diagramm)$",
        ))
    });
    static TIME: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:why (?:was|is) (?:that|this|it) (?:so|that|this) slow|why (?:did|does) (?:that|this|it) take (?:you )?(?:so|that|this) long|what took you so long|why were you so slow(?: just now)?",
            r"|how (?:long|much time) did (?:that|this|it) take(?: you)?|how fast (?:was|were) (?:that|you)|how long did you (?:take|need)(?: for that)?",
            r"|warum (?:hat|dauert|war) (?:das|es) (?:so|gerade so) (?:lange?|langsam)(?: gedauert)?|wie lange? hast du(?: dafür)? gebraucht|wie lange? hat das gedauert)$",
        ))
    });
    // (No program is called that.)
    static CLOSE: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:close|hide|dismiss|put away|get rid of|take down|remove) (?:(?:the|your|that) )?(?:flow ?(?:diagram|chart)|(?:work|process) ?flow)(?: window)?(?: again)?$|^(?:schließe?|mache?|blende) (?:das|dein) (?:fluss|ablauf)diagramm(?: (?:zu|aus|weg))?$")
    });
    let action = if SHOW.is_match(s) { "show" } else if CLOSE.is_match(s) { "close" } else { TIME.is_match(s).then_some("time")? };
    Some(json!({ "action": action }))
}

pub fn run(ctx: &ToolContext, args: &Value) -> Result<String, String> {
    if args["action"] == "close" {
        close();
        return Ok(say("Closed.", ""));
    }
    if args["action"] == "time" {
        // (The question itself is the sentence on its way: asked is the one before.)
        let line = turns().1.as_ref().and_then(Turn::account).map_or("There is nothing I could tell you about yet, Sir.".to_string(), |account| format!("{account}, Sir."));
        return Ok(say(&line, &line));
    }
    let file = |path: &str| std::path::Path::new(path).file_stem().map(|name| name.to_string_lossy().trim_start_matches("ggml-").to_string()).unwrap_or_default();
    let facts = ctx.config.read(|c| Facts {
        whisper: file(if c.whisper_gpu { &c.whisper_gpu_model_path } else { &c.whisper_model_path }),
        model: crate::larger_mind::answering().unwrap_or_else(|| c.primary_model.clone()),
        voice: c.kokoro_voice.clone(),
        tools: 0,
    });
    *FACTS.lock().unwrap_or_else(|e| e.into_inner()) = Some(Facts { tools: ctx.definitions().len(), ..facts });
    OPEN.store(true, Ordering::Release);
    crate::gui::refresh();
    let line = "This is how I work, Sir: I write down what you say, find out what you want, do it and answer.";
    Ok(say(line, line))
}

/// Three made-up sentences: a rule's, the model's, a typed one.
#[cfg(test)]
pub fn samples() -> [Turn; 3] {
    let turn = |words: &str, written, mind, tools: &[(&str, u64, u64)], word, sound, over| Turn {
        words: words.into(),
        at: Local::now(),
        began: Instant::now(),
        written,
        mind: Some(mind),
        tools: tools.iter().map(|(name, from, took)| Used { name: name.to_string(), from: *from, took: *took, worked: true }).collect(),
        word,
        sound,
        over: Some(over),
    };
    [
        turn("What's the weather tomorrow?", Some(420), (Mind::Rules, 430), &[("get_precise_location_weather", 432, 610)], None, Some(1310), 4200),
        turn("Why is the sky blue?", Some(510), (Mind::Talk, 540), &[], Some(1490), Some(1980), 9100),
        turn("Turn on the night light and open Discord", None, (Mind::Orders, 1240), &[("night_light", 1250, 90), ("open_application", 1345, 240)], None, None, 1620),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn he_tells_where_the_time_went() {
        let [rule, talk, typed] = samples();
        assert_eq!(rule.account().unwrap(), "It took 1.3 seconds: 0.4 to write down what you said, 0.6 for the work itself and 0.3 until my voice was there");
        assert_eq!(talk.account().unwrap(), "It took 2.0 seconds: 0.5 to write down what you said, 0.9 until the language model's first word and 0.5 until my voice was there");
        assert_eq!(typed.account().unwrap(), "It took 1.6 seconds: 1.2 to understand it and 0.3 for the work itself");
        let quick = Turn { mind: Some((Mind::Rules, 4)), tools: vec![], over: Some(8), ..typed };
        assert_eq!(quick.account().unwrap(), "It took less than a tenth of a second");
        assert!(Turn { over: None, ..quick }.account().is_none(), "still on its way");
        // Every stage begins where the last one ended, and the last ends with the answer.
        let stages = rule.stages();
        assert!(stages.windows(2).all(|two| two[0].2 == two[1].1) && stages.last().unwrap().2 == 1310, "{stages:?}");
    }

    #[test]
    fn he_shows_it_when_asked() {
        for said in ["bring up your flow diagram of how you work", "how do you work", "show me how you work", "show me the flow chart", "wie funktionierst du", "zeig mir wie du arbeitest"] {
            assert_eq!(command(said), Some(json!({"action": "show"})), "{said}");
        }
        for said in ["why was that so slow", "why did that take so long", "how long did that take", "what took you so long", "warum hat das so lange gedauert", "wie lange hast du gebraucht"] {
            assert_eq!(command(said), Some(json!({"action": "time"})), "{said}");
        }
        for said in ["close the flow diagram", "hide the flow chart again", "schließ das flussdiagramm"] {
            assert_eq!(command(said), Some(json!({"action": "close"})), "{said}");
        }
        for said in ["how does a fridge work", "how do you work out a percentage", "how long did the film take", "show me the diagram", "why is my internet so slow"] {
            assert_eq!(command(said), None, "{said}");
        }
    }
}
