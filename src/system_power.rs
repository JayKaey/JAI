//! Shutting down, restarting, sleeping and locking the PC on Sir's request.
//!
//! Shutdown and restart never run on the first word: the brain asks "Sir, please confirm …",
//! shows a crimson confirmation card and waits up to 30 s for a clear "yes" (or the card's
//! button). Only then JAI says goodbye and, 1.2 s later (the goodbye is heard), runs
//! `shutdown /s /t 0` or `shutdown /r /t 0` hidden. Sleep and lock are harmless and run at once.
//! With a time ("… in half an hour", "… at 23:00") the order is planned (`later`); a minute
//! before it is due he says so and shows a card, and then silence means yes. So it is with
//! something to wait for ("… when the download is done"): that is `later`'s from the start.
//! "Shut down" on its own still quits JAI himself (`intents::SHUTDOWN`); only the PC named as
//! the object ("my PC", "the computer", "den Rechner") reaches this module.

use crate::pattern::Regex;
use serde_json::Value;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

/// How long a shutdown or restart question stays open.
pub const CONFIRM_WINDOW: Duration = Duration::from_secs(30);
/// How long after the question closed a bare "yes" or "no" is still taken as its late answer
/// (and told that nothing happened).
pub const LAPSED_ANSWER_WINDOW: Duration = Duration::from_secs(120);
/// Between the goodbye and the shutdown command, so the goodbye is heard.
pub const FAREWELL_DELAY: Duration = Duration::from_millis(1200);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerAction {
    Shutdown,
    Restart,
    Sleep,
    Lock,
}

impl PowerAction {
    /// Shutdown and restart end Sir's session: they are confirmed first.
    pub fn needs_confirmation(self) -> bool {
        matches!(self, Self::Shutdown | Self::Restart)
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Shutdown => "shutdown",
            Self::Restart => "restart",
            Self::Sleep => "sleep",
            Self::Lock => "lock",
        }
    }

    /// The double-check question. `when`: "right now", "in 30 minutes", "at 23:00".
    pub fn question(self, when: &str) -> String {
        format!("Sir, please confirm: would you like me to {} {when}?", self.wish())
    }

    pub fn wish(self) -> &'static str {
        match self {
            Self::Shutdown => "shut down your PC",
            Self::Restart => "restart your PC",
            Self::Sleep => "put your PC to sleep",
            Self::Lock => "lock your PC",
        }
    }

    /// The confirmation card's main button.
    pub fn card_label(self) -> &'static str {
        match self {
            Self::Restart => "Confirm PC Restart",
            Self::Sleep => "Confirm PC Sleep",
            _ => "Confirm PC Shutdown",
        }
    }

    /// It ends what Sir does at the PC: planned ahead, it is announced a minute before.
    pub fn is_announced(self) -> bool {
        self != Self::Lock
    }

    /// What the PC then does: "your PC …".
    pub fn deed(self) -> &'static str {
        match self {
            Self::Shutdown => "shuts down",
            Self::Restart => "restarts",
            Self::Sleep => "goes to sleep",
            Self::Lock => "locks",
        }
    }

    /// What JAI says a minute before he does what Sir planned.
    pub fn announcement(self, left: Duration) -> String {
        let deed = self.deed();
        match left.as_secs() {
            0..3 => format!("Your PC {deed} now, as planned, Sir."),
            secs @ 3..50 => format!("Your PC {deed} in {secs} seconds, Sir."),
            _ => format!("Your PC {deed} in one minute, Sir."),
        }
    }

    /// The order itself, as it is kept until it is due.
    pub fn order(self) -> &'static str {
        match self {
            Self::Shutdown => "Shut down the PC",
            Self::Restart => "Restart the PC",
            Self::Sleep => "Put the PC to sleep",
            Self::Lock => "Lock the PC",
        }
    }

    /// What JAI says as he carries it out.
    pub fn farewell(self) -> &'static str {
        match self {
            Self::Shutdown => "Shutting down all systems now. Goodbye, Sir.",
            Self::Restart => "Restarting your PC now. I'll be back with it, Sir.",
            Self::Sleep => "Putting your PC to sleep, Sir.",
            Self::Lock => "Locking your PC, Sir.",
        }
    }

    /// What JAI says when Sir says no or the question times out.
    pub fn aborted(self) -> &'static str {
        match self {
            Self::Restart => "Restart aborted, Sir.",
            Self::Sleep => "Your PC stays awake, Sir.",
            Self::Lock => "Your PC stays unlocked, Sir.",
            Self::Shutdown => "Shutdown aborted, Sir.",
        }
    }

    /// What it does to the PC ("what happens if I restart my PC?").
    pub fn consequence(self) -> &'static str {
        match self {
            Self::Shutdown => "Windows closes every program and switches the PC off, Sir; anything unsaved is lost.",
            Self::Restart => "Windows closes every program and starts again, Sir; anything unsaved is lost.",
            Self::Sleep => "The PC sleeps with everything left open, Sir, and wakes where you left it.",
            Self::Lock => "The PC locks, Sir, and everything keeps running behind the sign-in screen.",
        }
    }
}

/// A shutdown or restart Sir was asked about, or something he planned for his PC that is about
/// to happen.
pub struct Open {
    pub action: PowerAction,
    /// Its card.
    pub id: String,
    /// Until when an answer counts.
    pub closes: Instant,
    /// The order put off that a yes plans ("shut down the PC in half an hour").
    pub later: Option<Value>,
    /// What it would cut short, as `watch_and_tell` waits for it: "no, when it's done" plans it
    /// for then.
    pub busy: Option<Value>,
    /// He said yes long ago: silence means yes, and only a clear no calls it off.
    pub planned: bool,
}

/// What a sentence means for an `Open` one.
#[derive(Debug, PartialEq, Eq)]
pub enum Answer {
    Lapsed,
    No,
    Yes,
    /// Nothing to do with it, and it stays as it is.
    Stays,
    /// Not now: once what it would cut short is done.
    Once(Value),
    /// Sir moves on: the question is withdrawn.
    Withdrawn,
}

/// "No, when it's done", "wait until it's finished", "erst wenn er fertig ist".
static WHEN_DONE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:(?:no|not yet|not now|yes|yeah|ok|okay|but|only|do it|do that|then|wait|nein|noch nicht|ja|aber|erst|mach es|mach das|warte) )*(?:(?:when|once|after|as soon as|until|till) (?:it|its|it's|that|that's|thats|everything|they|they're|the download|the downloads|the build|the installation)(?: is| are| has| have)?(?: all)? (?:done|finished|over|through|complete)|(?:wenn|sobald|bis) (?:er|es|sie|das|alles|der download|die downloads|der build|die installation) (?:fertig|durch|abgeschlossen) (?:ist|sind)|afterwards|danach)(?: please| bitte)?$").expect("valid regex")
});

impl Open {
    pub fn answer(&self, text: &str) -> Answer {
        let again = || request(text) == Some((self.action, self.later.clone()));
        let once = || self.busy.clone().filter(|_| WHEN_DONE.is_match(&bare(text)));
        if Instant::now() > self.closes {
            Answer::Lapsed
        } else if let Some(busy) = once() {
            Answer::Once(busy)
        } else if self.planned && !calls_off(text) && !is_plain_yes(text) && !again() {
            Answer::Stays
        } else if !self.planned && ENDS_ANOTHER.is_match(&bare(text)) {
            Answer::Withdrawn
        } else if calls_off(text) || (!self.planned && is_cancellation(text)) {
            Answer::No
        } else if is_confirmation(text) || again() {
            // (The order said again counts: he warned once, and does not lecture twice.)
            Answer::Yes
        } else {
            Answer::Withdrawn
        }
    }
}

/// "Stop the music after this song": an order of its own, no answer to what he asked.
static ENDS_ANOTHER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:(?:please|bitte) )?(?:stop|cancel|end|stopp|stoppe|beende) (?:the |my |this |that |all (?:my |the )?|die |das |den |diese[sn]? |meinen? )?(?:music|songs?|track|video|movie|film|radio|playlist|timers?|countdown|stopwatch|alarms?|reminders?|recording|stream|musik|lied|wecker|aufnahme|erinnerung(?:en)?)\b")
        .expect("valid regex")
});

/// His words without the name he calls J.A.I. by.
fn bare(text: &str) -> String {
    words(text).trim_start_matches("jai ").trim_end_matches(" jai").trim().to_string()
}

fn is_plain_yes(text: &str) -> bool {
    let s = bare(text);
    CONFIRM_WORDS.contains(&s.as_str()) || s.trim_start_matches("yes ").starts_with("confirm")
}

/// What may stand in front of the words that call it off, and behind them.
const HEM: &str = r"(?:(?:please|no|actually|just|jai|bitte|nein|(?:can|could|would|will) (?:you|we)|let'?s|kannst du|können wir) )*";
const END: &str = r"(?: (?:please|too|as well|also|again|bitte|auch|now|today|tonight|jetzt|heute))*";

/// "Cancel the PC shutdown", "no shutdown", "kein Neustart", "brich das Herunterfahren ab": the plan called off by its name.
fn plan_named() -> String {
    format!(
        r"(?:cancel|stop|abort|call off|forget|forget about|drop) (?:the |my |that |your )?(?:scheduled |planned )?(?:pc |computer )?(?:shut ?down|restart|reboot)(?: (?:of |for )?{PC})?|no (?:pc |computer )?(?:shut ?down|restart|reboot)|kein(?:en)? (?:pc |computer )?(?:shut ?down|neustart|herunterfahren|ausschalten)|(?:brich|breche|stopp|stoppe) (?:das |den )?(?:herunterfahren|ausschalten|neustart)(?: ab)?|(?:herunterfahren|ausschalten|neustart) abbrechen"
    )
}

/// "Cancel the shutdown", "don't shut down the PC", "leave the PC on", "lass den PC an".
static CALLS_OFF: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"^{HEM}(?:{}|(?:don't|dont|do not|not) (?:(?:shut|turn|switch|power) (?:it|{PC}) (?:down|off)|(?:(?:shut ?down|power off|restart|reboot)(?: (?:it|{PC}))?|(?:turn off|switch off) (?:it|{PC}))(?: (?:after all|any ?more|at all|yet|now|tonight|at (?:midnight|noon|\S+(?: o'?clock)?)))?|(?:put|send) (?:it|{PC}) to sleep)|leave {PC} (?:on|running)|lass {PC} (?:an|laufen)|(?:fahr|fahre|schalt|schalte|mach|mache|starte) {PC} (?:doch )?nicht\b.*|fahre? (?:doch )?nicht (?:herunter|runter)){END}$",
        plan_named()
    ))
    .expect("valid regex")
});

/// Whether a sentence is a plain no, or calls off what is to become of the PC in so many words.
fn calls_off(text: &str) -> bool {
    const STOP: &[&str] = &["stop", "stop it", "stop that", "stopp", "halt", "wait", "warte"];
    let s = bare(text);
    NO.contains(&s.as_str()) || STOP.contains(&s.as_str()) || calls_off_plan(text) || crate::stop_activity::told_to_wait(&s)
}

/// "Cancel the shutdown", said while nothing is asked: what is planned is called off (`later`).
pub fn calls_off_plan(text: &str) -> bool {
    CALLS_OFF.is_match(&without_the_no(text))
}

/// ("No, shut down!": that "no" is for what was before, and he does ask for it.)
fn without_the_no(text: &str) -> String {
    let text = text.trim_start();
    bare(["No, ", "no, ", "No. ", "Nein, ", "nein, ", "Nein. "].iter().find_map(|no| text.strip_prefix(no)).unwrap_or(text))
}

/// "Cancel the shutdown", "no restart, please", while none is waiting: what he says then.
pub(crate) fn nothing_planned(text: &str) -> Option<String> {
    static NAMED: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!("^{HEM}(?:{}){END}$", plan_named())).expect("valid regex"));
    let s = without_the_no(text);
    let what = if ["restart", "reboot", "neustart"].iter().any(|word| s.contains(word)) { "restart" } else { "shutdown" };
    NAMED.is_match(&s).then(|| format!("No {what} is waiting, Sir. The PC stays on."))
}

const NO: &[&str] = &[
    "no", "nope", "nah", "nein", "cancel", "cancel it", "abort", "abbrechen", "no thanks", "no thank you", "never mind", "nevermind", "forget it",
    "vergiss es", "lass es", "lieber nicht", "nein danke", "don't", "dont", "do not", "no don't", "no dont", "no cancel", "nein abbrechen",
];

/// A bare "yes" or "no" to a shutdown / restart question that has closed: what JAI says
/// (nothing runs). None for anything else, which is a request of its own.
pub fn late_answer(action: PowerAction, text: &str) -> Option<String> {
    let s = bare(text);
    if CONFIRM_WORDS.contains(&s.as_str()) {
        let noun = if action == PowerAction::Restart { "restart" } else { "shutdown" };
        return Some(format!("That {noun} question has lapsed, Sir, so nothing happened."));
    }
    NO.contains(&s.as_str()).then(|| "It's already called off, Sir. Your PC stays as it is.".to_string())
}

/// Lower-case words, punctuation gone, umlauts kept.
fn words(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '\'' { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The PC itself as the object of the sentence ("my system" too, never "your system": that is
/// JAI). ("By PC": how the recogniser heard "my PC", 2026-11-16.)
const PC: &str = r"(?:(?:my |by |the |this |your |our |den |meinen |meinem |dem |mein |deinen )?(?:pc|computer|laptop|rechner|machine|desktop|workstation|gaming pc|gaming rig|rig)|(?:my |the |this |our |my whole |my entire |the whole |the entire |mein |meinen |das )system)";

static SHUTDOWN_PC: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        // ("Shut on my PC": how the recogniser hears "shut down" said quickly.)
        r"\b(?:shut\s*down|shutdown|shut on|shut off|turn off|switch off|power off|power down)\s+{PC}\b|\b(?:shut|turn|switch|power)\s+{PC}\s+(?:down|off)\b|\b{PC}\s+(?:shut\s*down|shutdown|herunterfahren|runterfahren|ausschalten|abschalten)\b|\b(?:fahr|fahre)\s+{PC}\s+(?:herunter|runter)\b|\b(?:schalt|schalte|mach|mache)\s+{PC}\s+aus\b|\b(?:put|send|set)\s+{PC}\s+(?:to|into|in)\s+(?:shut\s*down|shutdown|power off)(?:\s+mode)?\b"
    ))
    .expect("valid shutdown regex")
});
static RESTART_PC: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"\b(?:restart|reboot)\s+{PC}\b|\b{PC}\s+(?:neu starten|neustarten|neu booten|rebooten)\b|\b(?:starte|start|boote)\s+{PC}\s+neu\b|\bneustart (?:des|vom) (?:pcs?|computers?|rechners?)\b"
    ))
    .expect("valid restart regex")
});
static SLEEP_PC: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"\b(?:put|send|set)\s+{PC}\s+(?:to|into|in)\s+(?:sleep|standby|sleep mode)\b|\b(?:sleep|suspend|hibernate)\s+{PC}\b|\b{PC}\s+(?:in den )?(?:ruhezustand|standby|energiesparmodus|schlafmodus)\b|\b(?:schick|schicke)\s+{PC}\s+schlafen\b"
    ))
    .expect("valid sleep regex")
});
static LOCK_PC: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"\block\s+(?:{PC}|(?:my |the )?screen)\b|\b(?:{PC}|(?:den )?bildschirm)\s+sperren\b|\b(?:sperr|sperre)\s+(?:{PC}|(?:den )?bildschirm)\b"
    ))
    .expect("valid lock regex")
});
static NEGATED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(?:don't|dont|do not|never|nicht|nie|kein|keine|without)\b").expect("valid negation regex"));
/// "How do I shut down my PC?" asks for an explanation, not for the deed.
static EXPLANATION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:how|why|what|when|wie|warum|wieso|was|wann)\b").expect("valid explanation regex"));

/// The power action Sir asks for, if any ("shut down my PC", "fahre meinen PC herunter",
/// "restart the computer", "put my PC to sleep", "lock my screen").
pub fn power_request(text: &str) -> Option<PowerAction> {
    let action = power_meant(text)?;
    // ("Lock my PC when I leave the room" is a rule for later, not for now; nor is "shut down my
    // PC when the download is done". Nor "tonight" or "every evening", which he asks the hour of,
    // nor a moment he cannot tell.)
    // ("If I say good night, lock the PC" makes a protocol.)
    let ruled = || crate::kit_notes::parse_rule(&crate::intents::normalize_phrase(text)).is_some() || crate::kit_notes::tied(text).is_some() || crate::conditions::command(text).is_some() || crate::reminders::every_in(&text.to_lowercase(), chrono::Local::now()).is_some();
    // (Nor "install Blender, then shut down the PC".)
    (crate::later::once(text).is_none() && crate::github_install::with_what_follows(text).is_none() && !ruled() && crate::later::hourless(text).is_none() && crate::later::unheard_moment(text).is_none()).then_some(action)
}

/// The PC's power as it stands in `text`: what is said before it in its own clause, and what behind.
/// ("Before I forget, lock the PC and open Discord": nothing, and nothing.)
fn around(text: &str) -> Vec<(String, String)> {
    // What goes on behind an "and": "remind me to save my work and lock the PC".
    static CONTENT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\b(?:remind\w*|erinner\w*|how) (?:\S+ ){0,8}?(?:to|daran)\b|\b(?:tell|ask|text) (?:\w+ ){1,3}?to\b|\b(?:he|she|they|er|sie) (?:should|must|has to|have to|needs? to|soll\w*|muss|müssen)\b").expect("valid words of others")
    });
    static JOINED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:.*\b(?:and|und|then|dann|so|but|aber|also)\b)?\s*").expect("valid links"));
    static GOES_ON: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(?:and|und|then|dann|but|aber)\b.*$").expect("valid links"));
    let find = |part: &str| [&*RESTART_PC, &*SHUTDOWN_PC, &*SLEEP_PC, &*LOCK_PC].iter().find_map(|phrase| phrase.find(part)).map(|found| found.range());
    let parts: Vec<String> = text.split([',', ';', '.', '!', '?']).map(words).filter(|part| find(part).is_some()).collect();
    let parts = if parts.is_empty() { vec![words(text)] } else { parts };
    let of = |part: &String| {
        let at = find(part)?;
        let (lead, behind) = (part[..at.start].trim(), part[at.end..].trim());
        let lead = if CONTENT.is_match(lead) { lead.into() } else { JOINED.replace(lead, "") };
        Some((lead.into_owned(), GOES_ON.replace(behind, "").trim().to_string()))
    };
    parts.iter().filter_map(of).collect()
}

/// Whether the PC's power is only spoken of: in a reminder, a message, a note, a search, by somebody.
/// ("Remind me to lock the PC" locked it at once.)
pub(crate) fn only_spoken_of(text: &str) -> bool {
    static SAYS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"^(?:(?:hey|jai|jay|ok|okay|please|bitte|can you|could you|would you|will you|kannst du) )*(?:(?:at|um|in|on|am|every|jeden) \S+ (?:\S+ ){0,3}?)?",
            r"(?:text|message|write|note|jot|add|search|google|look up|type|say|tell|ask|email|mail|dictate|translate|schreibe?|notiere?|suche?|sage?|frage?|füge?|trage?|übersetze?|diktiere?|merke?|whatsapp)\b"
        ))
        .expect("valid words of others")
    });
    static OF_IT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"\b(?:remind\w*|erinner\w*)\b|\b(?:how|forgot|forget|forgotten|remember\w*)\b.*\bto$|\bhow (?:do|can|could|should) (?:i|you|we)\b|\bwie (?:man|ich|du)\b",
            r"|\b(?:he|she|they|er|sie) (?:should|must|has to|have to|needs? to|can|could|soll\w*|muss|müssen|kann|könnte)$"
        ))
        .expect("valid words of others")
    });
    static KEPT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:to|on|onto|in|auf|zu|zur) (?:my |the |a |meiner? |die |der |den )?(?:\w+ ){0,2}(?:list|liste|notes?|notizen|calendar|kalender|clipboard|zwischenablage)\b").expect("valid places of words"));
    let spoken = |(lead, behind): &(String, String)| {
        let said: Vec<&str> = lead.split_whitespace().collect();
        // ("Max said I should lock it", "I told Max to lock it"; not "I told you to lock it", "as I said".)
        let somebody = said.iter().enumerate().any(|(at, word)| {
            let mine = said[at.saturating_sub(3)..at].iter().any(|who| ["i", "i've", "i'd", "ve", "ich", "we", "you", "wir", "du", "as"].contains(who));
            ["said", "says", "told", "asked", "sagt", "sagte", "meint", "meinte"].contains(word) && !mine || ["told", "asked", "tell", "ask"].contains(word) && said.get(at + 1).is_some_and(|whom| *whom != "you") && said.last() == Some(&"to")
        });
        // ("Sag mal, sperr den PC", heard without its comma.)
        let to_him = ["sag mal", "sag doch mal", "tell you what"].contains(&lead.as_str());
        somebody || !to_him && SAYS.is_match(lead) || OF_IT.is_match(lead) || KEPT.is_match(behind)
    };
    let around = around(text);
    !around.is_empty() && around.iter().all(spoken)
}

/// Whether it is asked for every so often ("lock the PC every hour"), not something else beside it.
pub(crate) fn so_often(text: &str) -> bool {
    const OFTEN: &str = r"(?:(?:every|each|jede[nrsm]?) (?:\S+ ){0,2}?(?:minutes?|minuten?|hours?|stunden?|days?|tage?|nights?|nacht|mornings?|afternoons?|evenings?|morgen|abend|weeks?|woche|weekends?|months?|monat|mittwoch|\w+(?:day|tag))|(?:(?:on|at) )?(?:weekdays|weekends|school ?days|\w+days)|daily|nightly|hourly|täglich|stündlich|werktags|abends|morgens|nachts|mittwochs|\w+tags)";
    static FRONT: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"^(?:(?:hey|jai|jay|ok|okay|please|bitte|and|und|so) )*{OFTEN} (\S+)")).expect("valid spans"));
    static BESIDE: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"^(?:(?:again|please|bitte|now|jetzt) )*{OFTEN}\b|\b{OFTEN}$")).expect("valid spans"));
    let first = words(text);
    FRONT.captures(&first).is_some_and(|c| crate::ears::COMMAND_VERBS.contains(&&c[1]) || matches!(&c[1], "sperr" | "sperre" | "fahr" | "fahre")) || around(text).iter().any(|(lead, behind)| BESIDE.is_match(lead) || BESIDE.is_match(behind))
}

/// What these words ask of the PC's power, whenever that is to be.
pub(crate) fn power_meant(text: &str) -> Option<PowerAction> {
    // ("Turn off the desktop clock", "the PC sound", "the computer screen": a thing of the PC's, not the PC.)
    static SCREEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"\b{PC}(?:'?s)?[ -](?:screens?|monitors?|displays?|bildschirme?|monitore?)\b")).expect("valid regex"));
    static OF_IT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(&format!(
            r"\b{PC}(?:'?s)?[ -](?:clock|widgets?|icons?|background|wallpaper|lyrics|notifications?|sounds?|audio|volume|speakers?|music|mic|microphone|lights?|leds?|rgb|camera|webcam|voice|apps?|programs?|games?|windows?|fans?|wi ?fi|wlan|bluetooth|keyboard|mouse|effects?|uhr|ton|boxen|lautsprecher|musik|mikrofon|licht|lichter|kamera|hintergrund|symbole|programme?|spiele?|fenster|lüfter|tastatur|maus)\b"
        ))
        .expect("valid regex")
    });
    let s = words(text);
    let s = SCREEN.replace_all(&s, "the screen");
    let s = OF_IT.replace_all(&s, "that");
    // "Should I lock my PC?", "is it safe to restart the computer?": a question, never the deed
    // (2026-11-07: sleep and lock run without a double-check).
    // ("Not the PC, shut down the TV.")
    static SPARED: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"^(?:(?:no|nein),? )?(?:not|nicht) (?:(?:the|my|this|that|den|meinen|diesen) )?{PC}\b")).expect("valid regex"));
    if s.is_empty() || SPARED.is_match(&s) || NEGATED.is_match(&s) || EXPLANATION.is_match(&s) || CALLS_OFF.is_match(&s) || only_spoken_of(text) || crate::intents::only_asks(text) || crate::intents::no_order(text) || text.split_once(',').is_some_and(|(told, rest)| crate::intents::no_order(told) && power_request(rest).is_none()) {
        return None;
    }
    let action = if RESTART_PC.is_match(&s) {
        PowerAction::Restart
    } else if SHUTDOWN_PC.is_match(&s) {
        PowerAction::Shutdown
    } else if SLEEP_PC.is_match(&s) {
        PowerAction::Sleep
    } else if LOCK_PC.is_match(&s) {
        PowerAction::Lock
    } else {
        return None;
    };
    if matches!(action, PowerAction::Sleep | PowerAction::Lock) && crate::later::is_idle_setting(text) {
        return None;
    }
    Some(action)
}

/// The power action Sir asks for, and, if he names a time ("shut down my PC in half an hour",
/// "fahr den PC um 23 Uhr herunter"), the order put off as `later` keeps it.
pub fn request(text: &str) -> Option<(PowerAction, Option<Value>)> {
    let ahead = crate::later::clause(text).and_then(|found| {
        let action = power_request(&found.rest)?;
        // ("In half an hour pause the music and shut down the PC": both are put off.)
        let all = found.leads && crate::compound_planner::before_the_power(&found.rest, &crate::intent_engine::ReflexContext::live()).is_some();
        Some((action, Some(found.when.args(if all { &found.rest } else { action.order() }))))
    });
    ahead.or_else(|| Some((power_request(text)?, None)))
}

/// A whole answer that says yes (the late answer only takes these, not "ok, play music").
const CONFIRM_WORDS: &[&str] = &[
    "yes", "yeah", "yep", "yup", "ja", "jawohl", "jo", "confirm", "confirmed", "i confirm", "do it", "go ahead", "go", "yes please", "yes do it",
    "please do", "shut it down", "restart it", "reboot it", "mach es", "mach das", "mach", "machs", "mach's", "tu es", "bestätigen", "bestätige",
    "bestaetigen", "ok", "okay", "sure", "affirmative", "absolutely", "of course", "klar", "genau", "los", "ja bitte", "ja mach", "ja mach es",
    "proceed", "yes sir", "do that", "make it so", "engage", "execute", "yes shut it down", "yes restart it", "ja fahr ihn runter",
];

/// "Yes", "ja", "confirm", "do it", "shut it down", "yes please", "mach es": the go-ahead.
pub fn is_confirmation(text: &str) -> bool {
    let s = words(text);
    if s.is_empty() || is_cancellation(text) {
        return false;
    }
    let trimmed = s.trim_start_matches("jai ").trim_end_matches(" jai").trim();
    CONFIRM_WORDS.contains(&trimmed)
        || trimmed.starts_with("confirm")
        || crate::ask_first::insists(text)
        || trimmed.starts_with("yes ")
        || trimmed.starts_with("ja ")
        || trimmed.starts_with("ok ")
        || trimmed.starts_with("okay ")
}

/// "No", "cancel", "stop", "abbrechen", "wait": the question is withdrawn.
pub fn is_cancellation(text: &str) -> bool {
    let s = words(text);
    static CANCEL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\b(?:no|nope|nah|nein|cancel|cancelled|stop|stopp|abort|abbrechen|abbruch|halt|wait|warte|never mind|nevermind|forget it|vergiss es|don't|dont|do not|nicht|lass es|lieber nicht)\b")
            .expect("valid cancel regex")
    });
    CANCEL.is_match(&s)
}

/// Carries the action out (after the confirmation, where one is needed).
pub async fn execute(action: PowerAction) -> Result<String, String> {
    imp::execute(action).await
}

/// `shutdown.exe` run exactly as `execute` runs it, with other arguments: the real-PC check
/// (`live_checks`) schedules a shutdown and a restart ten minutes out and calls each off at once.
#[cfg(all(test, windows))]
pub(crate) async fn run_shutdown_exe(args: &[&str]) -> Result<(), String> {
    imp::shutdown(args).await
}

#[cfg(windows)]
pub(crate) use imp::{lock_pc, sleep_pc};

#[cfg(windows)]
mod imp {
    use super::PowerAction;
    use std::path::PathBuf;
    use std::time::Duration;

    fn shutdown_exe() -> PathBuf {
        let root = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        root.join("System32").join("shutdown.exe")
    }

    /// `shutdown.exe` hidden (CREATE_NO_WINDOW, no busy cursor) with `args`.
    pub(super) async fn shutdown(args: &[&str]) -> Result<(), String> {
        let out = crate::shell::run_helper(&shutdown_exe(), args, None, &[], Duration::from_secs(10)).await.map_err(|e| format!("shutdown.exe could not start: {e}"))?;
        if out.success() {
            Ok(())
        } else {
            let why = String::from_utf8_lossy(&out.stderr).trim().to_string();
            Err(if why.is_empty() { format!("shutdown.exe ended with code {:?}", out.code) } else { why })
        }
    }

    pub(crate) fn lock_pc() -> Result<(), String> {
        #[link(name = "user32")]
        extern "system" {
            fn LockWorkStation() -> i32;
        }
        // SAFETY: documented parameterless API acting on this interactive session.
        if unsafe { LockWorkStation() } != 0 {
            Ok(())
        } else {
            Err(std::io::Error::last_os_error().to_string())
        }
    }

    pub(crate) fn sleep_pc() -> Result<(), String> {
        #[link(name = "PowrProf")]
        extern "system" {
            fn SetSuspendState(hibernate: u8, force: u8, disable_wake_events: u8) -> u8;
        }
        // SAFETY: documented BOOLEAN arguments: suspend (not hibernate), no forced close.
        if unsafe { SetSuspendState(0, 0, 0) } != 0 {
            Ok(())
        } else {
            Err(std::io::Error::last_os_error().to_string())
        }
    }

    pub async fn execute(action: PowerAction) -> Result<String, String> {
        match action {
            PowerAction::Shutdown => shutdown(&["/s", "/t", "0"]).await.map(|_| "The PC is shutting down.".to_string()),
            PowerAction::Restart => shutdown(&["/r", "/t", "0"]).await.map(|_| "The PC is restarting.".to_string()),
            PowerAction::Sleep => tokio::task::spawn_blocking(sleep_pc).await.map_err(|e| e.to_string())?.map(|_| "The PC went to sleep.".to_string()),
            PowerAction::Lock => tokio::task::spawn_blocking(lock_pc).await.map_err(|e| e.to_string())?.map(|_| "The PC is locked.".to_string()),
        }
    }
}

/// logind's Manager on the system bus: the PC's own power verbs (polkit decides who may).
#[cfg(not(windows))]
pub(crate) fn logind(method: &str) -> Result<(), String> {
    let bus = zbus::blocking::Connection::system().map_err(|e| format!("no system bus: {e}"))?;
    bus.call_method(Some("org.freedesktop.login1"), "/org/freedesktop/login1", Some("org.freedesktop.login1.Manager"), method, &(false,)).map(drop).map_err(|e| e.to_string())
}

/// KDE's own screen locker, by the freedesktop name.
#[cfg(not(windows))]
pub(crate) fn lock_pc() -> Result<(), String> {
    crate::kde::call::<_, ()>("org.freedesktop.ScreenSaver", "/ScreenSaver", "org.freedesktop.ScreenSaver", "Lock", &())
}

#[cfg(not(windows))]
pub(crate) fn sleep_pc() -> Result<(), String> {
    logind("Suspend")
}

#[cfg(not(windows))]
mod imp {
    use super::PowerAction;

    pub async fn execute(action: PowerAction) -> Result<String, String> {
        let (done, work): (&str, fn() -> Result<(), String>) = match action {
            PowerAction::Shutdown => ("The PC is shutting down.", || super::logind("PowerOff")),
            PowerAction::Restart => ("The PC is restarting.", || super::logind("Reboot")),
            PowerAction::Sleep => ("The PC went to sleep.", super::sleep_pc),
            PowerAction::Lock => ("The PC is locked.", super::lock_pc),
        };
        crate::kde::blocking(work).await??;
        Ok(done.to_string())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_planned_shutdown_is_called_off_in_other_words() {
        for said in ["Don't shut down after all", "Don't shut down at midnight", "Don't shut down anymore", "Don't shut down the PC tonight", "Don't restart", "Don't turn off the PC after all", "No shutdown, please", "Can we cancel the PC shutdown", "Cancel the shutdown too", "Kein Neustart bitte", "Can you not shut down the PC"] {
            assert!(calls_off_plan(said), "{said}");
        }
        assert_eq!(nothing_planned("No restart, please").as_deref(), Some("No restart is waiting, Sir. The PC stays on."));
        assert_eq!(request(&crate::typos::normalize_user_input_typos("Put the PC to sleep in an hour too")).map(|(action, later)| (action, later.is_some())), Some((PowerAction::Sleep, true)));
        for (said, answer) in [("No shutdown, please", "No shutdown is waiting, Sir. The PC stays on."), ("Cancel the PC shutdown too", "No shutdown is waiting, Sir. The PC stays on."), ("Can you not shut down the PC", "Very good, Sir. I'll leave it as it is."), ("Don't lock my screen", "Very good, Sir. I'll leave it as it is.")] {
            assert_eq!(crate::intents::parse(&crate::typos::normalize_user_input_typos(said)), Some(crate::intents::Intent::Answer(answer.to_string())), "{said}");
        }
        for said in ["Don't turn off", "Don't turn off the lights", "Shut down at midnight", "Don't shut down Discord", "No, shut down", "No, shut down the PC", "No, restart"] {
            assert!(!calls_off_plan(said), "{said}");
        }
    }

    #[test]
    fn a_thing_of_the_pc_is_not_the_pc() {
        for no in [
            "Turn off the desktop clock", "Shut down the desktop clock", "Turn off the PC sound", "Turn off the computer's sound", "Switch off the PC lights", "Turn off the PC screen", "Mach den PC-Ton aus", "Turn off my desktop icons", "Turn off my laptop speakers",
            "Restart the PC clock", "Shut off the desktop widgets",
        ] {
            assert_eq!(power_meant(no), None, "{no}");
        }
        for (said, action) in [
            ("Turn off the PC", PowerAction::Shutdown), ("Shut down my computer", PowerAction::Shutdown), ("Mach den PC aus", PowerAction::Shutdown), ("Turn off the desktop", PowerAction::Shutdown), ("Lock the PC screen", PowerAction::Lock),
            ("Restart the computer", PowerAction::Restart), ("Put the PC to sleep", PowerAction::Sleep),
        ] {
            assert_eq!(power_meant(said), Some(action), "{said}");
        }
    }

    use super::*;
    use crate::later::When;
    use serde_json::json;

    #[test]
    fn requests_in_english_and_german() {
        for t in ["JAI, shut down my PC", "Turn off the computer", "Fahre meinen PC herunter", "shutdown my pc please", "schalte den Rechner aus", "PC herunterfahren"] {
            assert_eq!(power_request(t), Some(PowerAction::Shutdown), "{t}");
        }
        for t in ["Restart my PC", "reboot the computer", "Starte den PC neu", "Rechner neu starten"] {
            assert_eq!(power_request(t), Some(PowerAction::Restart), "{t}");
        }
        assert_eq!(power_request("put my pc to sleep"), Some(PowerAction::Sleep));
        assert_eq!(power_request("PC in den Ruhezustand"), Some(PowerAction::Sleep));
        assert_eq!(power_request("lock my screen"), Some(PowerAction::Lock));
        assert_eq!(power_request("sperre den PC"), Some(PowerAction::Lock));
        // An order in good manners is still the order.
        assert_eq!(power_request("Can you lock my PC?"), Some(PowerAction::Lock));
        assert_eq!(power_request("Lock my PC when I leave the room"), None, "a rule, not for now");
        for t in [
            "Remind me to lock the PC", "Remind me at eleven to lock the PC", "Remind me every night at eleven to lock the PC", "Set a daily reminder to lock the PC", "Erinnere mich daran, den PC zu sperren", "Tell me to lock the PC at eleven",
            "Write down that I have to lock the PC", "Add lock the PC to my list", "Note: lock the PC every night", "Text Max that he should lock the PC", "Search how to lock the PC", "Show me how to lock the PC", "I forgot to lock my PC",
            "Max said I should lock the PC", "Max told me to lock the PC", "I told Max to lock the PC", "Tell Max, he should lock the PC", "Remind me to save my work and lock the PC", "Text Max that he should go home and lock the PC", "I lock the PC daily at eleven", "On weekdays I lock my PC at ten", "I lock the PC at night",
            // Every so often: at no hour he knows.
            "Lock the PC daily", "Lock the PC every single night", "Lock the PC on weekdays", "Lock the PC on Mondays", "Sperr den PC jede Nacht", "Sperr montags den PC", "Sperr abends den PC", "Lock the PC every hour", "Every hour, lock the PC", "Every hour pause the music and lock the PC", "Every ten minutes lock the PC", "Lock the PC hourly", "Lock the PC at weekends", "Lock the PC in the evening every day",
        ] {
            assert_eq!(request(t), None, "{t}");
        }
        for t in [
            "Send the PC to sleep", "In that case put my PC to sleep", "OK, then lock the PC", "I want you to lock the PC", "I'm going to bed, lock the PC", "I go to school now, lock my PC", "I told you to lock the PC", "As I said, lock the PC",
            "Before I forget, lock the PC", "Before I forget lock the PC", "I forgot my lunch, shut down the PC", "Sag mal, sperr den PC", "Sag mal sperr den PC", "Tell you what, lock the PC", "I've told you to lock the PC", "We told you to lock the PC",
            "Like you said lock the PC", "Nothing left on my to-do list, shut down the PC", "Type hello and lock my PC", "Tell Max I'm leaving and lock the PC", "Play my daily mix and lock the PC", "Lock the PC and open my daily notes", "My mum says good night, lock the PC",
        ] {
            assert!(power_request(t).is_some(), "{t}");
        }
        // (Every evening at ten: `reasons::order_alone` turns it into a rule.)
        assert_eq!(request("Sperr den PC abends um zehn"), None);
        for t in ["Lock the PC tonight at eleven", "Sperr den PC um zehn abends"] {
            assert!(request(t).is_some_and(|(_, ahead)| ahead.is_some()), "{t}");
        }
        assert_eq!(power_request("Could you restart the computer?"), Some(PowerAction::Restart));
        assert_eq!((power_request("Not the PC, shut down the TV"), power_request("Not the TV, shut down the PC")), (None, Some(PowerAction::Shutdown)));
        // Sir's own words (2026-11-07): his system, a shutdown mode, and "shut on" as heard.
        for t in ["Please shutdown my system.", "shut down my system", "Can you put my PC into shutdown mode?", "can you shut on my PC please?", "restart the whole system"] {
            assert!(power_request(t).is_some(), "{t}");
        }
        assert_eq!(power_request("restart the whole system"), Some(PowerAction::Restart));
        // 2026-11-16: "shut off" closed an app called "off my pc"; "by PC" is "my PC" misheard.
        for t in ["please shut off my PC", "please power down by PC", "shut off my computer", "power off my PC", "power down my PC", "turn off my PC", "fahr den PC runter", "schalte den PC aus"] {
            assert_eq!(power_request(t), Some(PowerAction::Shutdown), "{t}");
        }
    }

    #[test]
    fn not_requests() {
        for t in ["shut down", "close yourself", "don't shut down my PC", "how do I shut down my PC?", "turn down the volume", "shut down Discord", "restart Spotify", "Should I lock my PC?", "Should I restart my PC?", "Is it safe to put my PC to sleep?", "Soll ich den PC sperren?", "shut down your system", "shut down all systems", "shut off Spotify", "shut Discord", "close Spotify"] {
            assert_eq!(power_request(t), None, "{t}");
        }
    }

    #[test]
    fn a_late_yes_is_told_the_question_lapsed_and_nothing_else_is_taken() {
        let line = late_answer(PowerAction::Restart, "Yes").expect("a late yes");
        assert!(line.contains("restart question has lapsed"), "{line}");
        assert!(late_answer(PowerAction::Shutdown, "Yes, please").unwrap().contains("shutdown question has lapsed"));
        assert!(late_answer(PowerAction::Shutdown, "No").unwrap().contains("called off"));
        // A request of its own is no answer to the old question.
        for t in ["ok play some music", "stop the music", "yes open Spotify", "what's the time?", "restart my PC"] {
            assert_eq!(late_answer(PowerAction::Restart, t), None, "{t}");
        }
    }

    #[test]
    fn an_order_for_later_keeps_its_time_and_is_called_off_by_a_clear_no_alone() {
        for (said, action, when) in [
            ("Shut down the PC in half an hour", PowerAction::Shutdown, When::In(1800)),
            ("JAI, turn my PC off in ten minutes please", PowerAction::Shutdown, When::In(600)),
            ("Shut down the PC after ten minutes", PowerAction::Shutdown, When::In(600)),
            ("Fahr den PC in zehn Minuten herunter", PowerAction::Shutdown, When::In(600)),
            ("Mach den PC in einer halben Stunde aus", PowerAction::Shutdown, When::In(1800)),
            ("Shut down the PC at 23:00", PowerAction::Shutdown, When::At { hour: 23, minute: 0, either: false, tomorrow: false }),
            ("Fahr den PC um halb elf herunter", PowerAction::Shutdown, When::At { hour: 10, minute: 30, either: true, tomorrow: false }),
            ("Starte den PC in zehn Minuten neu", PowerAction::Restart, When::In(600)),
            ("Restart the PC in five minutes", PowerAction::Restart, When::In(300)),
            ("Put the PC to sleep in an hour", PowerAction::Sleep, When::In(3600)),
            ("Lock the PC in five minutes", PowerAction::Lock, When::In(300)),
        ] {
            assert_eq!(request(said), Some((action, Some(when.args(action.order())))), "{said}");
        }
        // Several orders behind the time are all put off, the PC's among them.
        let both = "pause the music and lock the PC";
        assert_eq!(request(&format!("In ten minutes {both}")), Some((PowerAction::Lock, Some(When::In(600).args(both)))));
        assert_eq!(request("Shut down the PC when the download is done"), None, "not now");
        assert_eq!(request("Shut the PC down"), Some((PowerAction::Shutdown, None)));
        // (How long the PC is left alone before it locks or sleeps is a setting of the desktop.)
        for said in ["What happens if I shut down the PC in ten minutes?", "Don't shut down the PC in ten minutes", "Cancel the PC shutdown", "Lock my screen automatically after 10 minutes", "Put the PC to sleep after half an hour", "Sperr den Bildschirm nach fünf Minuten"] {
            assert_eq!(request(said), None, "{said}");
        }
        // Asked first: anything else he says withdraws the question; another time is a new one.
        let open = |later: Option<When>, planned: bool| Open {
            action: PowerAction::Shutdown,
            id: String::new(),
            closes: Instant::now() + CONFIRM_WINDOW,
            later: later.map(|when| when.args(PowerAction::Shutdown.order())),
            busy: None,
            planned,
        };
        // "A download is still running. Shall I shut down regardless?"
        let download = json!({"watch": "download"});
        let busy = Open { busy: Some(download.clone()), ..open(None, false) };
        for said in ["No, when it's done", "Wait until it's finished", "once the download is done please", "erst wenn er fertig ist", "Nein, wenn der Download fertig ist"] {
            assert_eq!(busy.answer(said), Answer::Once(download.clone()), "{said}");
            assert_ne!(open(None, false).answer(said), Answer::Once(download.clone()), "{said}: nothing is cut short");
        }
        assert_eq!((busy.answer("Yes"), busy.answer("No")), (Answer::Yes, Answer::No));
        let asked = open(Some(When::In(1800)), false);
        for (said, means) in [
            ("Yes", Answer::Yes),
            ("Shut down the PC in half an hour", Answer::Yes),
            ("Shut down the PC in ten minutes", Answer::Withdrawn),
            ("Shut down the PC", Answer::Withdrawn),
            ("no, don't", Answer::No),
            ("Play some music", Answer::Withdrawn),
            ("Stop the music after this song.", Answer::Withdrawn),
            ("Cancel my alarm", Answer::Withdrawn),
            ("Stop the shutdown", Answer::No),
            ("Stop", Answer::No),
        ] {
            assert_eq!(asked.answer(said), means, "{said}");
        }
        // Planned and a minute away: what he says of other things does not touch it.
        let ahead = open(None, true);
        for (said, means) in [
            ("Stop the music", Answer::Stays),
            ("Don't play this song", Answer::Stays),
            ("Ok play some music", Answer::Stays),
            ("No", Answer::No),
            ("JAI, stop", Answer::No),
            ("Hold on a second", Answer::No),
            ("Cancel the shutdown", Answer::No),
            ("Don't shut the PC down", Answer::No),
            ("Lass den PC an", Answer::No),
            ("Fahr den PC doch nicht herunter", Answer::No),
            ("Yes", Answer::Yes),
            // (The card's two buttons.)
            ("Yes, confirm.", Answer::Yes),
            ("No, cancel.", Answer::No),
            ("Shut down the PC", Answer::Yes),
        ] {
            assert_eq!(ahead.answer(said), means, "{said}");
        }
        assert_eq!(Open { closes: Instant::now() - Duration::from_secs(1), ..open(None, false) }.answer("Yes"), Answer::Lapsed);
    }

    #[test]
    fn confirmations_and_cancellations() {
        for t in ["Yes", "Ja", "Confirm", "Do it", "Shut it down", "Yes please", "Mach es", "confirm pc shutdown", "Yes, do it."] {
            assert!(is_confirmation(t), "{t}");
        }
        for t in ["No", "Cancel", "Stop", "Abbrechen", "no, don't", "wait", "cancel pc shutdown"] {
            assert!(is_cancellation(t), "{t}");
            assert!(!is_confirmation(t), "{t}");
        }
        assert!(!is_confirmation("what's the weather"));
    }

    #[test]
    fn only_shutdown_and_restart_are_double_checked() {
        assert!(PowerAction::Shutdown.needs_confirmation() && PowerAction::Restart.needs_confirmation());
        assert!(!PowerAction::Sleep.needs_confirmation() && !PowerAction::Lock.needs_confirmation());
    }
}
