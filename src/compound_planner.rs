//! Several commands in one breath: "Set theme to Arc Cyan, move the orb to the top right, and
//! open my WebUntis schedule."
//!
//! One router answering for the whole sentence carries out the first thing it recognises and
//! drops the rest. Here the sentence is cut into its clauses, every clause is resolved on its
//! own by the same stateless parsers a single command goes through, and only when every one of
//! them resolves is the sentence a compound: the dispatcher switches privacy itself, the brain
//! runs the other clauses as tool calls — side by side where they touch different things, in
//! order where "then" says so.
//!
//! A sentence with a clause nothing recognises is not a compound and goes the way it always
//! went ("play rock and roll", "remind me to buy milk, eggs and bread"). A clause that needs
//! Sir's confirmation (power, sending, deleting) never runs from a list.

use crate::intent_engine::{IntentAction, Reflex, ReflexContext};
use crate::intents::{self, Intent};
use crate::listening_lock::LockCommand;
use serde_json::{json, Value};

/// The most clauses one sentence is cut into (more is dictation, not a list of commands).
pub const MAX_CLAUSES: usize = 6;

/// One clause as a tool call.
#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    /// Sir's words for it.
    pub clause: String,
    pub tool: &'static str,
    pub args: Value,
    /// Clauses of one stage run side by side; "then" begins the next stage.
    pub stage: usize,
}

/// A sentence of several commands, every one of them resolved.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Plan {
    /// "Stop listening" / "you can listen again": the dispatcher's.
    pub privacy: Option<LockCommand>,
    /// Everything else, in the order it was said.
    pub calls: Vec<Call>,
}

impl Plan {
    /// The words of the clauses that are tool calls, as one request for the brain.
    pub fn rest(&self) -> String {
        let mut out = String::new();
        let mut stage = 0;
        for (i, call) in self.calls.iter().enumerate() {
            if i > 0 {
                out.push_str(if call.stage != stage { ", then " } else if i + 1 == self.calls.len() { " and " } else { ", " });
            }
            stage = call.stage;
            out.push_str(&call.clause);
        }
        out
    }

    /// How many things the sentence asks for.
    pub fn count(&self) -> usize {
        self.calls.len() + usize::from(self.privacy.is_some())
    }
}

/// Separators that start a later stage ("…, then …") and ones that only list.
const THEN: &[&str] = &[", and then ", " and then ", ", then ", " then ", " und dann ", ", dann ", " dann ", ", danach ", " danach ", " after that ", ", after that ", ", afterwards ", " afterwards "];
const AND: &[&str] = &["; ", ", and also ", " and also ", ", and ", " and ", ", und ", " und ", ", sowie ", " sowie ", ", "];

/// Pairs whose "and" joins two words of one name, never two orders ("the black and white
/// theme" was cut into a black look and a white theme, seen in a silent run on 2026-11-19).
const PAIRS: &[&str] = &["black and white", "schwarz und weiß", "schwarz und weiss"];

/// Where `separator` first stands in `lower` from `from` on, outside every pair.
fn find_separator(lower: &str, from: usize, separator: &str) -> Option<usize> {
    let mut at = from;
    while let Some(i) = lower[at..].find(separator) {
        let hit = at + i;
        let in_pair = PAIRS.iter().any(|pair| lower.match_indices(pair).any(|(start, _)| start <= hit && hit + separator.len() <= start + pair.len()));
        if !in_pair {
            return Some(hit);
        }
        at = hit + separator.len();
    }
    None
}

/// Words that are a clause to nobody ("JAI, …", "…, please").
pub(crate) fn is_courtesy(clause: &str) -> bool {
    let lower = clause.to_lowercase();
    let words: Vec<&str> = lower.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    words.is_empty() || words.iter().all(|w| matches!(*w, "jai" | "hey" | "ok" | "okay" | "please" | "bitte" | "sir" | "now" | "jetzt" | "thanks" | "thank" | "you" | "danke" | "also" | "and" | "und" | "then" | "dann"))
}

/// Cuts `text` at the first of `separators` in every piece (ASCII separators, so byte offsets of
/// the lower-cased copy are the original's whenever the lengths agree).
fn cut(pieces: Vec<(String, bool)>, separators: &[&str], begins_stage: bool) -> Vec<(String, bool)> {
    let mut out = Vec::with_capacity(pieces.len() + 2);
    for (piece, staged) in pieces {
        let lower = piece.to_lowercase();
        if lower.len() != piece.len() {
            out.push((piece, staged));
            continue;
        }
        let mut from = 0;
        let mut first = true;
        loop {
            let next = separators.iter().filter_map(|s| find_separator(&lower, from, s).map(|at| (at, s.len()))).min_by_key(|(i, len)| (*i, std::cmp::Reverse(*len)));
            match next {
                Some((at, len)) if piece.is_char_boundary(at) && piece.is_char_boundary(at + len) => {
                    out.push((piece[from..at].to_string(), if first { staged } else { begins_stage }));
                    first = false;
                    from = at + len;
                }
                _ => {
                    out.push((piece[from..].to_string(), if first { staged } else { begins_stage }));
                    break;
                }
            }
        }
    }
    out
}

/// "Sag mir Bescheid, wenn …": that he is to be told, and when, are one order.
fn tells_when(last: &str, next: &str) -> bool {
    let (last, next) = (last.to_lowercase(), next.to_lowercase());
    ["bescheid", "let me know", "tell me", "sag mir", "sag es mir", "notify me", "alert me", "remind me", "erinnere mich", "erinner mich"].iter().any(|told| last.ends_with(told))
        && ["wenn ", "sobald ", "falls ", "when ", "once ", "if ", "as soon as "].iter().any(|word| next.starts_with(word))
}

/// "Remind me when I'm back, call Max": of what comes behind the comma.
fn reminds_when(last: &str) -> bool {
    let last = last.to_lowercase();
    ["remind me when ", "remind me once ", "remind me as soon as ", "erinnere mich wenn ", "erinner mich wenn ", "erinnere mich sobald "].iter().any(|head| last.replace(',', "").starts_with(head))
        && ![" to ", " that ", " about ", " an ", " daran"].iter().any(|what| last.contains(what))
}

/// "In an hour remind me to eat": a reminder with its time in front.
fn reminds_then(last: &str) -> bool {
    static AT: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| {
        crate::pattern::re(r"(?i)^(?:(?:jai|hey|ok|okay|please|bitte),? )*(?:in|at|um|on|am|tomorrow|tonight|morgen|heute)\b.{0,40}?\b(?:remind me (?:to|that|about)|erinnere? mich(?: bitte)?(?: daran| dass| an))\b")
    });
    AT.is_match(last)
}

/// Whether what follows a reminder (`last`) is one more order: another reminder, anything with a time of its own or for now,
/// a question, and the music where the reminder is for another day.
fn of_its_own(last: &str, clause: &str) -> bool {
    use crate::pattern::{re, Regex};
    static FOR_NOW: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| re(r"(?i)^(?:what|how|who|was|wie|wer|(?:right )?now|jetzt|sofort|can you|could you|kannst du|good ?night|gute nacht)\b|\b(?:now|right away|jetzt|sofort)(?: please| bitte)?$"));
    static A_DAY: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| re(r"(?i)\b(?:tomorrow|(?:mon|tues|wednes|thurs|fri|satur|sun)day|morgen|(?:mon|diens|donners|frei|sams|sonn)tag|mittwoch)\b.*\b(?:remind|erinner)"));
    static MUSIC: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| re(r"(?i)^(?:pause|stop|resume|skip|mute|unmute|pausiere?|stoppe?|turn (?:off|down|up)|mach) (?:(?:the|this|my|die|das) )?(?:music|song|track|video|musik|lied)\b|^turn (?:the |my )?music (?:off|down|up)$"));
    let clause = clause.to_lowercase();
    ["remind ", "erinner", "set ", "wake ", "stell", "weck"].iter().any(|word| clause.starts_with(word)) || FOR_NOW.is_match(&clause) || A_DAY.is_match(last) && MUSIC.is_match(&clause) || crate::later::clause(&clause).is_some()
}

/// The clauses of a sentence and whether each begins a later stage ("…, then …"). One clause:
/// an ordinary command.
pub fn clauses(text: &str) -> Vec<(String, bool)> {
    const EXCEPT: [&str; 7] = [" except ", " but ", " other than ", " apart from ", " besides ", " außer ", " bis auf "];
    let lower = text.to_lowercase();
    // (A price and its limit are one order, however he puts it.)
    if !THEN.iter().chain(AND).any(|s| lower.contains(s)) || crate::deal_sniper::order(text).is_some_and(|(tool, _)| tool == crate::deal_sniper::TOOL) {
        return vec![(text.trim().to_string(), false)];
    }
    // ("Tell Max and Tom I'm late and pause the music": the first "and" parts no orders.)
    let (names, rest) = text.split_at(crate::whatsapp_client::names_end(text));
    let mut pieces = cut(cut(vec![(rest.to_string(), false)], THEN, true), AND, false);
    pieces[0].0.insert_str(0, names);
    let mut out: Vec<(String, bool)> = Vec::new();
    // A stage marker on a clause that turns out to be a courtesy moves to the next real clause.
    let mut carried = false;
    for (piece, staged) in pieces {
        let clause = piece.trim().trim_end_matches(['.', '!', '?', ',', ';']).trim().to_string();
        if is_courtesy(&clause) {
            carried |= staged;
            continue;
        }
        if let Some((last, _)) = out.last_mut().filter(|(last, _)| tells_when(last, &clause) || reminds_when(last) && text.contains(&format!("{last}, {clause}")) || crate::telephone::goes_on(last, &clause) || crate::kit_school::same_homework(last, &clause) || crate::deal_sniper::goes_on(last, &clause)) {
            *last = format!("{last}, {clause}");
            continue;
        }
        // ("In an hour remind me to eat and turn off the TV": both are said of that hour.)
        if let Some((last, _)) = out.last_mut().filter(|(last, _)| !staged && reminds_then(last) && !of_its_own(last, &clause)) {
            *last = format!("{last}{}{clause}", if lower.contains(" und ") { " und " } else { " and " });
            continue;
        }
        // ("Good night, don't turn anything off.")
        if let Some((last, _)) = out.last_mut().filter(|(last, _)| crate::situations::goes_on(last, &clause)) {
            *last = format!("{last}, {clause}");
            continue;
        }
        // ("Make this picture black and white and brighter": one new picture.)
        if let Some((last, _)) = out.last_mut().filter(|(last, _)| crate::picture_edit::goes_on(last, &clause)) {
            *last = format!("{last} and {clause}");
            continue;
        }
        if let Some((last, _)) = out.last_mut().filter(|(last, _)| crate::webcams::goes_on(last, &clause)) {
            *last = format!("{last} and {clause}");
            continue;
        }
        // ("Close everything except Discord and Spotify": both are to stay.)
        let name = clause.to_lowercase();
        if let Some((last, _)) = out.last_mut().filter(|(last, _)| EXCEPT.iter().any(|word| last.to_lowercase().contains(word)) && intents::known_app(name.trim_start_matches("the ").trim_start_matches("my "))) {
            *last = format!("{last} and {clause}");
            continue;
        }
        out.push((clause, (staged || carried) && !out.is_empty()));
        carried = false;
    }
    out
}

/// Tools that wait for Sir's "yes" or cannot be taken back: never run from a list.
pub(crate) fn needs_confirmation(tool: &str) -> bool {
    ["shutdown", "power", "send", "reply", "delete", "cleanup", "restart", "lifecycle", "overwrite", "shell", "recompile", "forge", "beam", "teleport"].iter().any(|w| tool.contains(w))
}

/// What one clause asks for. A plain question only reads, whichever parser took it for an order:
/// what looks it up answers, or nothing does here.
fn resolve(clause: &str, ctx: &ReflexContext) -> Option<Resolved> {
    // ("Install updates and shut down": in the middle of them the PC stays on.)
    if clause.trim_end_matches('.').eq_ignore_ascii_case("keep the PC on for the updates") {
        return Some(Resolved::Call("quick_helper", json!({"action": "tell", "line": "The PC stays on until they are in, Sir."})));
    }
    // ("Don't leave the call and shut down the PC": the call stays. "Leave the lights on and turn off the TV": so do they.)
    static LEFT_ON: std::sync::LazyLock<crate::pattern::Regex> =
        std::sync::LazyLock::new(|| crate::pattern::re(r"(?i)^(?:(?:let['’]?s|please|just|bitte) )*(?:(?:leave|keep) (?:(?:all|the|my) )*(?:\w+ )?(?:lights?|lamps?) on|lass (?:bitte )?(?:das|die) (?:lichte?r?|lampen?) an)$"));
    if crate::typos::held_off(clause) || LEFT_ON.is_match(clause) {
        return told("Don't change anything");
    }
    match resolve_any(clause, ctx)? {
        // (What is typed goes to the window in front, and beside another order that may be any.)
        Resolved::Call("type_snippet", args) if args["text"].is_string() => None,
        Resolved::Call(tool, args) if intents::beyond_the_question(clause, tool, &args) => match intents::parse(clause)? {
            Intent::Tool { name, args } if !intents::beyond_the_question(clause, name, &args) => Some(Resolved::Call(name, args)),
            _ => None,
        },
        found => Some(found),
    }
}

/// What one clause says, from the stateless parsers in the order a single command meets them:
/// the reflex router (privacy, JAI's own controls), the deterministic actions, the HUD's
/// views and look, quick commands, the mixer, the deterministic routes, then the exact command
/// grammar.
fn resolve_any(clause: &str, ctx: &ReflexContext) -> Option<Resolved> {
    // "… and play music in one minute": this clause is put off, the others are not (`later`).
    if let Some(args) = crate::later::order(clause) {
        return Some(Resolved::Call(crate::later::TOOL, args));
    }
    // ("Turn the volume down on Max's computer, then open Discord": 100 percent here was the "max" in it.)
    if let Some(args) = crate::fleet::command(clause) {
        return Some(Resolved::Call("other_pc", args));
    }
    if let Some((tool, args)) = crate::phone_link::command(clause, crate::phone_link::app_turn()) {
        return Some(Resolved::Call(tool, args));
    }
    if let Some((tool, args)) = crate::brain::before_the_sound(clause) {
        return Some(Resolved::Call(tool, args));
    }
    if let Some(routed) = crate::intent_engine::route(clause, ctx) {
        return Some(match routed.reflex {
            Reflex::Privacy(cmd) => Resolved::Privacy(cmd),
            Reflex::Silent(action) => Resolved::Call(action.tool, action.args),
        });
    }
    if let Some(action) = crate::intent_engine::deterministic_action(clause) {
        return Some(match action {
            IntentAction::CloseSecondaryWindows => Resolved::Call("close_all_secondary_windows", json!({})),
            IntentAction::ExitJaiApplication => Resolved::Call("shutdown_jai", json!({})),
        });
    }
    let of = |intent: Option<Intent>| match intent {
        Some(Intent::Tool { name, args }) => Some(Resolved::Call(name, args)),
        Some(Intent::Silent(action)) => Some(Resolved::Call(action.tool, action.args)),
        _ => None,
    };
    let call = |tool: &'static str| move |args: Value| Resolved::Call(tool, args);
    of(intents::hud_view_command(clause))
        .or_else(|| crate::dynamic_popups::voice_command(clause).map(call("control_popups")))
        .or_else(|| intents::silent_quick_command(clause).map(|a| Resolved::Call(a.tool, a.args)))
        .or_else(|| intents::orb_mode_command(clause).map(call("control_orb_mode")))
        .or_else(|| intents::listening_mode_command(clause).map(call("set_listening_mode")))
        // ("Start the metronome and open the console": his beeps, not a program of that name.)
        .or_else(|| crate::brain::own_sound_order(clause).map(|(name, args)| Resolved::Call(name, args)))
        .or_else(|| intents::mixer_command(clause).map(call("control_audio_mixer")))
        .or_else(|| intents::internal_view_command(clause).map(call("open_jai_view")))
        .or_else(|| {
            crate::features::route_text(clause)
                .or_else(|| crate::integration_router::route_text(clause))
                .filter(|route| route_allowed(clause, route.tool))
                .map(|route| Resolved::Call(route.tool, route.args))
        })
        .or_else(|| of(intents::parse(clause)))
        .or_else(|| intents::ui_layout_command(clause).map(call("control_jai_interface")))
        // ("How much screen time did I have today": said another way than the rule that fetches it.)
        .or_else(|| match crate::brain::another_way(clause)?.1 {
            crate::brain::Fast::Route(route) => Some(Resolved::Call(route.tool, route.args)),
            _ => None,
        })
}

/// A schedule route only for words that mean the schedule (never a playlist called "classes").
pub fn route_allowed(text: &str, tool: &str) -> bool {
    match tool {
        "check_school_schedule" => crate::integration_router::explicit_school_request(text),
        "get_calendar_schedule" => !crate::integration_router::has_music_language(text),
        _ => true,
    }
}

enum Resolved {
    Privacy(LockCommand),
    Call(&'static str, Value),
}

/// What one spoken command asks for, as the stateless parsers see it: the tool and its
/// arguments, with the dispatcher's privacy switch as "listening_lock" `{"command": …}` (the
/// name a dry run records it under). As in a turn, JAI's own words
/// are spelt right first ("close your car" is the core) and a sentence that matches nothing
/// but sounds like a command is taken for it. None: nothing deterministic — the brain's
/// dialogue state or the language model decides.
pub fn resolve_one(text: &str, ctx: &ReflexContext) -> Option<(String, Value)> {
    let said = crate::typos::normalize_user_input_typos(text.trim());
    let said = said.trim().trim_end_matches(['.', '!', '?']);
    let song = || match intents::lone_song(said)? {
        Intent::Tool { name, args } => Some(Resolved::Call(name, args)),
        _ => None,
    };
    let resolved = resolve(said, ctx).or_else(|| crate::intent_engine::phonetic_rescue(said, ctx).and_then(|meant| resolve(meant, ctx))).or_else(song)?;
    Some(match resolved {
        Resolved::Privacy(cmd) => ("listening_lock".to_string(), json!({ "command": format!("{cmd:?}") })),
        Resolved::Call(tool, args) => (tool.to_string(), args),
    })
}

/// "Every day at 7 open Discord and play music": the time comes first and is said of both. ("Turn
/// off the lights and set an alarm every day at 7": of the last one alone.)
fn one_rule(text: &str) -> bool {
    let said = crate::intents::normalize(text);
    crate::kit_notes::rule_command(&said).is_some_and(|rule| rule["then"].as_str().is_some_and(|orders| said.ends_with(orders)))
}

/// "Turn off the music and the lights", "mach Discord und Steam zu": one verb said once for several things, as
/// an order of its own for each. None where one of them has a verb of its own, or he knows none.
pub(crate) fn one_each(text: &str) -> Option<Vec<String>> {
    static FRONT: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| crate::pattern::re(r"^(?P<verb>(?:turn|switch|shut) (?:on|off|up|down)|mute|unmute|pause|close|quit|open|show(?: me)?|hide|minimi[sz]e|maximi[sz]e|restart|reopen|enable|disable|activate|deactivate|start|stop|lower|raise|dim|cancel|delete|remove|clear|dismiss|lösche?|entferne?|öffne|starte|schließe?|beende|minimiere|maximiere|pausiere|zeige?(?: mir)?|aktiviere|deaktiviere) (?P<thing>.+)$"));
    static SPLIT: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| crate::pattern::re(r"^(?P<verb>turn|switch|set|put|mache?|schalte?|drehe?|stelle?) (?P<thing>.+)$"));
    static END: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| crate::pattern::re(r"^(?P<thing>.+?) (?P<end>on|off|up|down|to \S+(?: percent)?|an|aus|ein|ab|auf|zu|lauter|leiser|heller|dunkler|hoch|runter|auf \S+(?: prozent)?)$"));
    /// Said alone, these are orders too.
    const VERBS: &[&str] = &["continue", "sleep", "shut", "lock", "next", "skip", "louder", "quieter", "hibernate", "say", "count", "dim", "quit", "toggle", "shuffle", "repeat", "wait", "let", "go", "come", "stay", "keep", "be", "make", "then", "it", "that", "them", "everything", "all", "me", "i", "ill", "im", "ive", "id", "we", "you", "he", "she", "they", "please", "no", "not", "ich", "du", "er", "wir", "bitte", "kein", "keine", "keinen"];
    /// With more words behind them these are orders of their own ("clear the board", "type hello"); alone they
    /// may be names ("Code", "Draw").
    const MORE: &[&str] = &[
        "recap", "clear", "quiet", "silence", "kill", "type", "press", "call", "answer", "hang", "record", "clip", "click", "scroll", "restore", "undo", "redo", "wake", "watch", "draw", "erase", "wipe", "connect", "disconnect", "download", "install",
        "uninstall", "print", "scan", "reset", "arrange", "snap", "focus", "swap", "share", "paste", "cut", "empty", "eject", "rename", "throw", "roll", "flip", "define", "measure", "test", "ask", "change", "use",
        "compare", "sort", "buy", "join", "log", "sign", "learn", "forget", "remember", "fix", "code", "build", "describe", "unlock", "expand", "collapse", "reload", "refresh", "rewind", "jump", "queue", "load",
        "export", "import", "post", "reply", "archive", "snooze", "dismiss", "end", "finish", "continue", "hold", "sing", "speak", "talk", "dictate", "mark", "calibrate", "tidy", "tippe", "tipp", "drück", "drücke",
        "ruf", "rufe", "nimm", "leere", "räum", "räume", "kopier", "kopiere", "füg", "füge", "scrolle", "klick", "klicke", "verbinde", "trenne", "lad", "lade", "druck", "drucke", "wirf", "wecke", "weck", "beende",
        "lass", "frag", "frage", "vergiss", "merk", "merke", "notier", "notiere", "übersetz", "übersetze", "berechne", "rechne", "zähl", "zähle", "geh", "gehe", "komm", "hör", "warte", "schau", "gib", "nenn",
        "nenne", "sperr", "sperre", "dreh", "drehe", "dimm", "dimme", "erhöh", "erhöhe", "minimier", "minimiere", "maximier", "maximiere", "sortier", "sortiere", "zeichne", "antworte", "leg", "lege",
    ];
    let mut things: Vec<String> = clauses(text).into_iter().map(|(clause, _)| intents::normalize_phrase(&clause)).collect();
    // ("Start a chess game, I'll take black" and "open the mixer, no sound" join nothing.)
    let lower = text.to_lowercase();
    if !(2..=4).contains(&things.len()) || ![" and ", " und ", " & ", " plus "].iter().any(|join| lower.contains(join)) {
        return None;
    }
    let first = things.first()?.clone();
    // ("Open Discord and Spotify to 20 percent": the last one is an order of its own. "… and Discord at ten": when, for both.)
    static OWN: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| crate::pattern::re(concat!(
        r" (?:to|at|auf|bei|mit|um) \S+(?: ?%| percent| prozent| uhr(?: \S+)?| o'?clock| [ap]\.?m\.?)?$| in (?:\S+ ){1,3}(?:seconds?|minutes?|hours?|sekunden?|minuten?|stunden?)$",
        r"| (?:until|till|bis|when|once|if|wenn|sobald|falls) \S"
    )));
    static FOR: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| crate::pattern::re(r"^(?P<thing>.+?)(?P<tail> (?:for|für) (?:\S+ ){1,3}(?:seconds?|minutes?|hours?|sekunden?|minuten?|stunden?))$"));
    let (verb, end) = if let Some(c) = FRONT.captures(&first) {
        let last = things.last()?.clone();
        // ("Open Discord at eight and Steam at nine": each has its time.)
        if OWN.is_match(&last) && !OWN.is_match(&first) {
            return None;
        }
        // ("Mute Discord and Spotify for ten minutes": both of them, unless the first has its own.)
        // ("Cancel the alarm and the reminder for tomorrow": both of that day.)
        static DAY: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| crate::pattern::re(r"^(?P<thing>.+?) (?:for |für |on |am )?(?P<day>tomorrow|today|tonight|morgen|heute|\w{3,6}day|\w{4,7}tag)$"));
        let goes = ["cancel", "delete", "remove", "clear", "lösch", "lösche", "entfern", "entferne"].contains(&&c["verb"]);
        let tail = FOR.captures(&last).or_else(|| DAY.captures(&last).filter(|_| goes)).filter(|_| !FOR.is_match(&first) && !(goes && DAY.is_match(&first)));
        if let Some(tail) = &tail {
            *things.last_mut()? = tail["thing"].to_string();
        }
        things[0] = c["thing"].to_string();
        // ("… on Friday", "… tomorrow" would be when to do it.)
        let of = if c["verb"].starts_with(['l', 'e']) { "für" } else { "for" };
        (c["verb"].to_string(), tail.map_or(String::new(), |tail| tail.name("day").map_or_else(|| tail["tail"].to_string(), |day| format!(" {of} {}", day.as_str()))))
    } else {
        // ("Mach das Licht aus und die Musik an": each has its own. "Turn the lights off and the TV": the one of the first.)
        let (c, last) = (SPLIT.captures(&first)?, things.last()?.clone());
        let named = ["the ", "my ", "das ", "die ", "den ", "meinen ", "meine "].iter().any(|the| last.starts_with(the));
        let (e, at) = match (END.captures(&c["thing"]), END.captures(&last)) {
            (Some(e), None) if named => (e, 0),
            (None, Some(e)) => (e, things.len() - 1),
            _ => return None,
        };
        things[0] = c["thing"].to_string();
        things[at] = e["thing"].to_string();
        (c["verb"].to_string(), format!(" {}", &e["end"]))
    };
    let thing = |said: &String| {
        let words: Vec<&str> = said.split(' ').collect();
        words.len() <= 4 && !VERBS.contains(&words[0]) && !crate::ears::COMMAND_VERBS.contains(&words[0]) && (words.len() == 1 || !MORE.contains(&words[0]))
    };
    // ("Cancel the timer and the alarm": what runs down or rings. "Delete the file and the folder" is asked back for elsewhere.)
    static KEPT: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| {
        crate::pattern::re(r"^(?:.+ )?(?:alarms?|timers?|reminders?|countdowns?|stopwatch|wecker|erinnerung(?:en)?|stoppuhr)(?: (?:at|for|um|für) .+)?$")
    });
    if ["cancel", "delete", "remove", "clear", "dismiss", "lösch", "lösche", "entfern", "entferne"].contains(&verb.as_str()) && !things.iter().all(|thing| KEPT.is_match(thing)) {
        return None;
    }
    // ("Cancel all timers and alarms", "delete both timers and the alarm".)
    if let Some(few) = ["all ", "both "].iter().find_map(|all| things[0].strip_prefix(all)).filter(|_| things.iter().all(|thing| KEPT.is_match(thing))).map(str::to_string) {
        let bare = |thing: &String| !["the ", "my ", "all ", "that "].iter().any(|own| thing.starts_with(own));
        things = std::iter::once(few).chain(things[1..].iter().cloned()).map(|thing| if bare(&thing) { format!("all {thing}") } else { thing }).collect();
        return Some(things.iter().map(|thing| format!("{verb} {thing}{end}")).collect());
    }
    // ("The timer and the alarm for tomorrow": a timer has no day.)
    let end_of = |thing: &str| if (end.starts_with(" for ") || end.starts_with(" für ")) && verb != "mute" && KEPT.is_match(thing) && ["timer", "countdown", "stopwatch", "stoppuhr"].iter().any(|runs| thing.contains(runs)) { "" } else { end.as_str() };
    things.iter().all(thing).then(|| things.iter().map(|thing| format!("{verb} {thing}{}", end_of(thing))).collect())
}

/// "Remind me at 5 to feed the cat and at 7 to take out the trash": two reminders.
fn both_reminders(text: &str) -> Option<[String; 2]> {
    static BOTH: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| {
        const WHEN: &str = r"(?:(?:at|in|on|next|this) .+?|tomorrow(?: .+?)?|tonight|today)";
        crate::pattern::re(&format!(r"(?i)^(?:please )?remind me (?P<a>{WHEN}) to (?P<x>.+?),? and (?:then )?(?:remind me )?(?P<b>{WHEN}) to (?P<y>.+)$"))
    });
    // ("Remind me at midnight and at one to drink water.")
    static TWICE: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| {
        const AT: &str = r"(?:at|in) \S+(?: (?:minutes?|hours?|[ap]m|o'?clock|thirty|fifteen))?";
        crate::pattern::re(&format!(r"(?i)^(?:please )?remind me (?P<a>{AT}),? and (?:(?:then )?again )?(?P<b>{AT}) (?P<x>(?:to|that|about) .+)$"))
    });
    if let Some(c) = TWICE.captures(text.trim()) {
        return Some(["a", "b"].map(|at| format!("remind me {} {}", &c[at], &c["x"])));
    }
    let c = BOTH.captures(text.trim())?;
    Some([format!("remind me {} to {}", &c["a"], &c["x"]), format!("remind me {} to {}", &c["b"], &c["y"])])
}

/// Whether a sentence holds more than one errand.
pub(crate) fn several(text: &str) -> bool {
    one_each(&crate::intents::normalize_phrase(text)).is_some() || both_reminders(text).is_some() || both_times(text).is_some() || each_day(text).is_some() || clauses(text).len() > 1
}

/// "Wake me on Monday and Wednesday at six", "remind me on Monday at six and on Thursday at seven to run", "weck mich morgen und am
/// Samstag um zehn": the same order, a sentence for each day. (Only the first of them was kept.)
fn each_day(text: &str) -> Option<Vec<String>> {
    use crate::pattern::{re, Regex};
    const DAY: &str = r"(?:(?:on |am )?(?:(?:mon|tues|wednes|thurs|fri|satur|sun)day|(?:mon|diens|donners|frei|sams|sonn)tag|mittwoch|sonnabend)|tomorrow|übermorgen|morgen|today|heute)";
    const AT: &str = r"(?: (?:at|um) (?:half past |quarter (?:past|to) |halb |viertel (?:vor|nach) )?\S+?(?: (?:uhr|[ap]m|o['’]?clock|thirty|fifteen))?)";
    static DAYS: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| re(&format!(r"(?i)^(?P<head>.*?) (?P<days>{DAY}{AT}?(?:(?:,| and| und|, and) {DAY}{AT}?)+)(?P<tail>(?: .*)?)$")));
    static ONE: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| re(&format!(r"(?i)^(?P<day>{DAY})(?P<at>{AT})?$")));
    static JOIN: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| re(r"(?i), and |, | and | und "));
    static OF: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| re(r"(?i)^(?:please |bitte )?(?:remind me|erinnere? mich|wake me|weckt? mich|(?:set|make|create|stelle?) .*(?:alarm|wecker|reminder|erinnerung))\b"));
    let text = text.trim().trim_end_matches(['.', '!']);
    // ("Every Monday and Thursday", "next Monday and Tuesday": read as they stand.)
    const LEADS: [&str; 11] = ["every", "each", "jeden", "jede", "next", "this", "last", "nächsten", "diesen", "until", "bis"];
    let c = DAYS.captures(text).filter(|c| OF.is_match(text) && !LEADS.contains(&c["head"].split(' ').last().unwrap_or_default().to_lowercase().as_str()))?;
    let each: Vec<(String, String)> = JOIN.split(&c["days"]).map(|one| ONE.captures(one).map(|one| (one["day"].to_string(), one.name("at").map_or(String::new(), |at| at.as_str().to_string())))).collect::<Option<_>>()?;
    if !crate::reminders::says_its_days(text, c.name("days")?.range()) {
        return None;
    }
    // ("On Monday and Wednesday at six": both at six.)
    let last = each.last()?.1.clone();
    // ("Set a reminder for Monday and Thursday.")
    let on = if c["head"].ends_with(" for") || c["head"].ends_with(" für") { "" } else if ["erinner", "weck", "stell"].iter().any(|verb| text.to_lowercase().starts_with(verb)) { "am " } else { "on " };
    let named = |day: &str| if day.contains(' ') || ["tomorrow", "übermorgen", "morgen", "today", "heute"].contains(&day.to_lowercase().as_str()) { day.to_string() } else { format!("{on}{day}") };
    (2..=5).contains(&each.len()).then(|| each.iter().map(|(day, at)| format!("{} {}{}{}", &c["head"], named(day), if at.is_empty() { &last } else { at }, &c["tail"])).collect())
}

/// "Wake me at eight and at nine", "a timer for ten minutes and one for twenty": the same order for two times, as
/// a sentence for each.
fn both_times(text: &str) -> Option<[String; 2]> {
    static TIMES: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| {
        let time = r"(?:(?:half|(?:a )?quarter) (?:past|to) |halb |dreiviertel |viertel (?:vor|nach) )?(?:\d{1,2}(?::\d\d)?|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|fifteen|twenty|thirty|forty|fifty|ein|eins|zwei|drei|vier|fünf|sechs|sieben|acht|neun|zehn|elf|zwölf|fünfzehn|zwanzig|dreißig)(?: uhr(?: \d\d)?| ?[ap]\.?m\.?| o'?clock| thirty| fifteen)?";
        let unit = r"seconds?|minutes?|hours?|sekunden?|minuten?|stunden?";
        crate::pattern::re(&format!(r"(?i)^(?P<head>.*?\b(?:at|um|for|für|in|(?:timer|wecker) auf)) (?P<a>{time})(?: (?P<of>{unit}))?,? (?:and|und) (?:(?:another|one|a second|noch einen?|einen?)(?: one)? )?(?:(?:at|um|for|für|in) )?(?P<b>{time})(?: (?P<also>{unit}))?(?P<tail>(?:,? (?:to|that|about|tomorrow|tonight|today|on|every|an|ans|daran|dass|morgen|heute|jeden|(?:for|für) (?:tomorrow|tonight|today|morgen|heute|\w+day|\w+tag)|in the (?:morning|afternoon|evening)|abends|morgens)\b.*)?)[.!]?$"))
    });
    let c = TIMES.captures(text.trim())?;
    let (of, also) = (c.name("of").map(|m| m.as_str()), c.name("also").map(|m| m.as_str()));
    // ("In one hour and thirty minutes" is one time.)
    if of.zip(also).is_some_and(|(a, b)| a.to_lowercase().chars().next() != b.to_lowercase().chars().next()) {
        return None;
    }
    let unit = of.or(also).map_or(String::new(), |unit| format!(" {unit}"));
    // ("Set timers for ten and twenty minutes", "set two alarms, one at eight and one at nine": one, and one.)
    static SEVERAL: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| crate::pattern::re(r"(?i)\b(?:(?:two |both )?(?:(?P<timers>timers)|(?P<alarms>alarms))|zwei (?P<zwei>wecker|timer))(?:,? (?:one|einen))?(?P<at> (?:at|for|um|für|auf))$"));
    let head = SEVERAL.replace(&c["head"], |c: &regex::Captures<'_>| {
        let one = if c.name("timers").is_some() { "a timer".to_string() } else { c.name("zwei").map_or("an alarm".to_string(), |what| format!("einen {}", what.as_str())) };
        format!("{one}{}", &c["at"])
    });
    // ("At 6 and 7 pm": both in the evening. "At 11 and 1 pm": not the first.)
    static HALF: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| crate::pattern::re(r"(?i)^(.+?) ?([ap]\.?m\.?)$"));
    let hour = |at: &str| crate::calc::as_digits(at).split(':').next().and_then(|hour| hour.trim().parse::<u32>().ok()).map(|hour| hour % 12);
    let first = match (HALF.is_match(&c["a"]), HALF.captures(&c["b"])) {
        (false, Some(b)) if of.is_none() && hour(&c["a"]).zip(hour(&b[1])).is_some_and(|(a, b)| a <= b) => format!("{} {}", &c["a"], &b[2]),
        _ => c["a"].to_string(),
    };
    Some([first, c["b"].to_string()].map(|at| format!("{head} {at}{unit}{}", &c["tail"])))
}

/// "Play Painkiller and then Breaking the Law": the first song is played and the others wait behind it, the last
/// of them put there first, since each goes right behind what plays. "Play Painkiller and Breaking the Law" is
/// two songs where he has both.
fn one_after_another(text: &str) -> Option<Vec<String>> {
    static THEN: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| {
        crate::pattern::re(r",? (?:(?:and|und) )?(?:then|after that|afterwards|dann|danach) (?:(?:play|put on|spiele?) )?|,? (?:followed by|gefolgt von) ")
    });
    let said = text.trim().trim_end_matches(['.', '!']).to_lowercase();
    let (play, songs) = ["play ", "put on ", "spiele ", "spiel "].iter().find_map(|lead| Some((*lead, said.strip_prefix(lead)?)))?;
    let mut each: Vec<&str> = THEN.split(songs).map(str::trim).collect();
    if each.len() == 1 {
        each = songs.split_once(" and ").or_else(|| songs.split_once(" und ")).filter(|(a, b)| crate::music::called(a).is_some() && crate::music::called(b).is_some()).map(|(a, b)| vec![a, b])?;
    }
    // ("Now and Then by The Beatles", "… and then stop it", "… and then something else": no song waits.)
    let is_song = |name: &&str| {
        const NO_SONG: &[&str] = &["", "and", "und", "by", "von", "it", "this", "that", "something", "some", "music", "etwas", "was", "es"];
        !NO_SONG.contains(&name.split(' ').next().unwrap_or_default())
            && !matches!(*name, "the music" | "the next" | "the next one" | "the next song" | "the last song")
            && !crate::typos::begins_an_order(name)
            && crate::later::clause(name).is_none()
    };
    if !(2..=5).contains(&each.len()) || !each.iter().all(is_song) {
        return None;
    }
    let first = format!("{play}{}", each.remove(0));
    Some(std::iter::once(first).chain(each.into_iter().rev().map(|song| format!("play {song} next"))).collect())
}

/// How a song is to be played, said behind its name ("play Bohemian Rhapsody on repeat", "… quietly", "… at half
/// volume"), as the orders for it: the words were searched with the title (2026-12-28).
fn as_played(text: &str) -> Option<Vec<String>> {
    // (Not "loud", "softly", "again" or "twice": "Thinking Out Loud", "Killing Me Softly", "Here I Go Again".)
    static HOW: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| {
        crate::pattern::re(concat!(
            r"^(?P<play>(?:play|put on|spiele?) (?P<what>.+?)),? (?:(?:and|und) )?(?:",
            r"(?P<repeat>on (?:repeat|loop)(?: (?:all (?:night|evening|day)|the whole (?:night|evening|time)|forever))?|in a loop|and (?:then )?(?:repeat|loop) (?:it|this|that)|and (?:then )?put (?:it|this|that) on (?:repeat|loop)|in (?:der |einer )?(?:dauer|endlos)?schleife|auf wiederholung|und (?:dann )?wiederhole? (?:es|sie|ihn|das))",
            r"|(?P<shuffle>on shuffle|shuffled|in shuffle(?: mode)?|in (?:a )?random order|(?:auf|im) shuffle|in (?:einer )?zufälliger reihenfolge|gemischt)|(?P<order>without shuffle|not shuffled|no shuffle|in (?:the right |its )?order|ohne shuffle|der reihe nach|in (?:der richtigen )?reihenfolge)",
            r"|(?P<low>quietly|(?:ganz |etwas )?leise)|(?:(?:a (?:little |tiny )?bit|a little|much|etwas|ein bisschen|ein wenig|viel) )?(?:(?P<loud>louder|lauter)|(?P<less>quieter|leiser))",
            r"|(?:at|bei|mit|auf) (?P<level>half|halber|\d{1,3}(?: ?%| percent| prozent))(?: (?:volume|lautstärke))?)$"
        ))
    });
    // ("Play everything on shuffle", "this album on repeat": whatever plays, and no song of that name.)
    static WHATEVER: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| {
        crate::pattern::re(r"^(?:(?:some|the|my|all|all the|all my|die|meine|alle|alle meine) )?(?:music|musik|songs|lieder|everything|alles)$|^(?:this|that|the|my|die|diese|das|dieses) (?:album|playlist|queue|list|library|warteschlange)$")
    });
    let said = text.trim().trim_end_matches(['.', '!']).to_lowercase();
    let another = |play: &str| clauses(play).iter().skip(1).any(|(clause, _)| crate::ear::words(clause).first().is_some_and(|first| crate::ears::COMMAND_VERBS.contains(&first.as_str())));
    // ("Next, play Dancing Queen": behind this song, and not the next one first.)
    if let Some(play) = said.strip_prefix("next, ").filter(|play| play.starts_with("play ") && !another(play)) {
        // (Not "next, play chess" or "next, play some rock": no song.)
        let song = crate::brain::precision_music_intent(play).or_else(|| intents::lone_song(play));
        if matches!(song, Some(Intent::Tool { name: "control_music", args }) if args["action"] == "play" && !args["song_name"].is_null()) {
            return Some(vec![format!("{play} next")]);
        }
    }
    let c = HOW.captures(&said)?;
    let (mut play, what) = (c["play"].to_string(), &c["what"]);
    // ("Play it quietly": no name. "Play Thunderstruck and set the volume to 30 percent": another order.)
    if another(&play) || crate::music::called(said.split_once(&play[..play.len() - what.len()])?.1).is_some() {
        return None;
    }
    let one = ["it", "this", "that", "es", "das", "this song", "the song", "this track", "dieses lied", "das lied", "diesen song", "den song"].contains(&what);
    if one {
        let ways = [("repeat", "repeat this song"), ("shuffle", "turn on shuffle"), ("loud", "turn the music up"), ("less", "turn the music down")];
        return ways.iter().find(|(way, _)| c.name(way).is_some()).map(|(_, order)| vec![order.to_string()]);
    }
    if WHATEVER.is_match(what) {
        if c.name("loud").is_some() {
            return Some(vec!["turn the music up".to_string()]);
        }
        if c.name("less").is_some() {
            return Some(vec!["turn the music down".to_string()]);
        }
        // ("My playlist": which one? "Play music quietly" has a level of its own in `plain_english`.)
        if c.name("low").is_some() || what == "my playlist" {
            return None;
        }
        play = "play music".to_string();
    }
    let Some(Intent::Tool { name: "control_music", args }) = crate::brain::precision_music_intent(&play).or_else(|| intents::lone_song(&play)) else { return None };
    Some(if c.name("repeat").is_some() {
        vec![play, if args["song_name"].is_string() { "repeat this song" } else { "repeat the playlist" }.to_string()]
    } else if c.name("shuffle").is_some() {
        vec!["turn on shuffle".to_string(), play]
    } else if c.name("order").is_some() {
        vec!["turn off shuffle".to_string(), play]
    } else if c.name("low").or(c.name("less")).is_some() {
        vec![play, "turn the music down".to_string()]
    } else if c.name("loud").is_some() {
        vec![play, "turn the music up".to_string()]
    } else {
        let level: String = c["level"].chars().filter(char::is_ascii_digit).collect();
        vec![format!("set the music to {} percent", if level.is_empty() { "50" } else { &level }), play]
    })
}

/// The plan for a sentence of two to six commands, or None when it is one command, too long a
/// list, or any clause is not a command on its own.
pub fn plan(text: &str, ctx: &ReflexContext) -> Option<Plan> {
    // One command (the usual case) costs a substring scan and nothing more.
    // (A protocol in one sentence holds orders, and is none to carry out now; "mute and deafen
    // me in Discord" is one button there, and no mute of the PC.)
    // ("I give up, what is it?" is one answer to his riddle, and "every day at 7 open Discord and
    // play music" is one rule: the music played at once, 2026-12-25. All of "type salt and pepper" is typed.
    // Of "mute me if I'm unmuted and unmute me if I'm muted" only one half is carried out: `toggles`.)
    let played = one_after_another(text).or_else(|| as_played(text));
    if clauses(text).len() < 2 && played.is_none() || crate::tv::wakes_it(text) || crate::github_install::with_what_follows(text).is_some() || crate::fleet::of_all(text) || crate::intents::restarts(text) || crate::toggles::choice(text).is_some() || crate::call_friends::command(text).is_some() || crate::conditions::command(text).is_some() || crate::call_mode::command(text).is_some() || crate::light_talk::would_answer(text) || crate::kit_typing::words_to_type(text).is_some() || one_rule(text) || crate::tiles::whole(text) {
        return None;
    }
    // ("Play Shut Up and Dance": a song he has.)
    let said = intents::normalize_phrase(text);
    if ["play ", "put on ", "spiel ", "spiele "].iter().find_map(|lead| said.strip_prefix(lead)).is_some_and(|name| crate::music::called(name).is_some()) {
        return None;
    }
    // JAI's own words spelt right first, as a single command gets them ("close your car").
    let text = crate::typos::normalize_user_input_typos(text.trim());
    if let Some(each) = both_reminders(&text).or_else(|| both_times(&text)).map(Vec::from).or_else(|| each_day(&text)) {
        let tools = ["set_smart_morning_alarm", "reminders", "create_or_update_widget", crate::later::TOOL];
        let count = each.len();
        let plan = resolved(each.into_iter().map(|one| (one, false)).collect(), ctx);
        if let Some(plan) = plan.filter(|plan| plan.calls.len() == count && plan.calls.iter().all(|call| call.tool == plan.calls[0].tool) && tools.contains(&plan.calls[0].tool)) {
            return Some(plan);
        }
    }
    // ("Turn off night light and do not disturb": the second alone would turn it on.)
    if let Some(each) = one_each(&text) {
        let of = |each: Vec<String>| resolved(each.into_iter().map(|one| (one, false)).collect(), ctx);
        if let Some(plan) = of(each.clone()).filter(|plan| plan.count() >= 2) {
            return Some(plan);
        }
        // ("Close the weather and the news", of which one is not open: the second alone would open it.)
        // (Only what is to go from the screen: of "turn off the TV and the PC" no half is done alone.)
        if ["close ", "quit ", "hide ", "schließ ", "schließe "].iter().any(|ends| each[0].starts_with(ends)) && !each.iter().any(|one| crate::system_power::request(one).is_some()) {
            return of(each.into_iter().filter(|one| resolve(one, ctx).is_some()).collect()).filter(|plan| plan.count() >= 1);
        }
    }
    // ("Open Discord and play Thunderstruck on repeat": three orders.)
    let of_a_clause = |(clause, then): (String, bool)| match as_played(&clause) {
        Some(each) => each.into_iter().map(|one| (one, then)).collect(),
        None => vec![(clause, then)],
    };
    let parts: Vec<_> = match played {
        Some(each) => each.into_iter().map(|one| (one, false)).collect(),
        None => clauses(&text).into_iter().flat_map(of_a_clause).collect(),
    };
    if parts.len() > MAX_CLAUSES {
        return None;
    }
    // ("Add socks and a toothbrush to my list and open Discord": what begins with no verb goes on with the part before it.)
    let mut joined: Vec<(String, bool)> = Vec::new();
    for (clause, then) in &parts {
        match joined.last_mut().filter(|_| !then && !crate::typos::begins_an_order(clause)) {
            Some((last, _)) => *last = format!("{last}{}{clause}", if text.contains(" und ") { " und " } else { " and " }),
            None => joined.push((clause.clone(), *then)),
        }
    }
    let shorter = (2..parts.len()).contains(&joined.len());
    resolved(parts, ctx).or_else(|| shorter.then(|| resolved(joined, ctx)).flatten()).filter(|plan| plan.count() >= 1)
}

/// "Set an alarm for 7 and put the PC to sleep": the orders to carry out first, and the one for
/// the PC's power, which has a dialogue of its own (`system_power`). None when an order beside
/// it is none he knows.
pub fn before_the_power(text: &str, ctx: &ReflexContext) -> Option<(Vec<Call>, String)> {
    let text = crate::typos::normalize_user_input_typos(text.trim());
    // ("Turn off the PC and the lights": one verb for both.)
    let mut parts = one_each(&text).map_or_else(|| clauses(&text), |each| each.into_iter().map(|one| (one, false)).collect());
    // ("In ten minutes pause the music and lock the PC": the time is said of both.)
    // (Nor is "remind me to save my work and lock the PC" one for now.)
    if !(2..=MAX_CLAUSES).contains(&parts.len()) || crate::github_install::with_what_follows(&text).is_some() || crate::later::clause(&text).is_some_and(|found| found.leads) || crate::system_power::only_spoken_of(&text) {
        return None;
    }
    let (at, action) = parts.iter().enumerate().find_map(|(at, (clause, _))| Some((at, crate::system_power::request(clause)?.0)))?;
    // (What follows "restart the PC" is meant for afterwards.)
    if action == crate::system_power::PowerAction::Restart && at + 1 < parts.len() {
        return None;
    }
    let (power, _) = parts.remove(at);
    resolved(parts, ctx).filter(|plan| plan.privacy.is_none()).map(|plan| (plan.calls, power))
}

/// The one order whose question may have more behind it (`then`).
const MESSAGE: &str = "send_whatsapp_message";

/// Whether a message says all it has to say: "I'm running late", "happy new year", "dinner is ready", no wish
/// or plan that may go on ("I'll go and …").
pub(crate) fn whole_message(message: &str) -> bool {
    use crate::pattern::{re, Regex};
    static SAYS: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| {
        re(concat!(
            r"^(?:that )?(?:(?:hey|hi|hello|hallo|sorry|ok|okay|yes|yeah|no|ja|nein|also),? )*(?:",
            r"(?:i'?m|i am|we'?re|we are|he'?s|she'?s|it'?s|they'?re|you'?re|that'?s|there'?s|there (?:is|are)) .+",
            r"|(?:i|we|he|she|they) (?:love|miss|got|made|left|arrived|finished|lost|found|forgot|bought|won|passed|failed|was|were|had|did|saw|ate|slept|liked?|hate|agree|know|think|hope|already|just|landed|reached|booked|paid|fixed|sent|called|woke|start|started)\b.*",
            r"|(?:[\w'-]+ ){1,5}(?:is|are|was|were|isn't|aren't|wasn't|starts|started|works|worked|came|arrived|begins|ended)(?: .+)?",
            r"|(?:are|is|was|were|did|does|do|have|has|when|where|what|who|how|why|which) .+",
            r"|(?:a )?(?:very )?happy (?:new year|birthday|easter|holidays|anniversary)\b.*|merry christmas\b.*|good ?(?:night|morning|evening|afternoon|luck)\b.*|(?:many )?thanks\b.*|thank you\b.*|congrat\w*\b.*|see you\b.*|get well soon\b.*|sweet dreams\b.*|well done\b.*",
            r"|ich (?:bin|habe?|hatte|war|komme|liebe|vermisse|gehe|fahre|bleibe|brauche|esse|schlafe)\b.*|wir (?:sind|haben|waren|kommen|gehen|fahren|essen)\b.*|(?:\S+ ){1,3}(?:ist|sind|war|waren|kommt)\b.*",
            r"|(?:ein )?(?:frohes|gutes|schönes) neues\b.*|guten (?:rutsch|morgen|abend)\b.*|alles gute\b.*|frohe (?:weihnachten|ostern)\b.*|gute (?:nacht|besserung)\b.*|danke\b.*|bis (?:gleich|später|bald|morgen|dann)\b.*|viel (?:glück|spaß|erfolg)\b.*)$"
        ))
    });
    static GOES_ON: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| {
        re(r"\b(?:going to|gonna|about to|ha(?:ve|s|d) to|needs? to|wants? to|wanna|gotta|got to|able to|trying to|supposed to|allowed to|ready to|will|can|can't|cannot|could|would|should|shall|may|might|must|let's|let me|please|muss|musst|müssen|wollen|kann|können|soll|sollte|werde|werden|würde|bitte)\b|'ll\b")
    });
    // ("I'll be late" is told like "I'm late", and "going to bed" is a way.)
    static A_WAY: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| re(r"\bgoing to (?:bed|sleep|school|work|church|town|training|practice|class|(?:the|my|a) \w+)\b"));
    let message = message.to_lowercase().replace('’', "'").replace("'ll be ", "'m ");
    let message = A_WAY.replace_all(&message, "away");
    SAYS.is_match(&message) && !GOES_ON.is_match(&message)
}

/// Whether a message ends before what follows it, since only he can be meant by that: "tell Max I'm running late
/// and pause the music". ("Tell mom I'm home and bring pizza", "text Max open Discord and join us": all theirs.)
fn message_ends(message: &str, behind: &[(String, bool)], ctx: &ReflexContext) -> bool {
    use crate::pattern::{re, Regex};
    static HIS: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| {
        re(concat!(
            r"(?i)^(?:(?:also|please|bitte|jai),? )*(?:pause|mute|unmute|resume|skip|minimi[sz]e|maximi[sz]e|lower|raise|dim|lock|turn|switch|shut|set|cancel|stop|start|play|open|close|launch|quit|hide|restart|(?:remind|wake) me|take a screenshot",
            r"|mache?|schalte?|stelle?|pausiere?|stoppe?|sperre?|schließe?|öffne|starte|spiele?|drehe?|fahre?|überspringe?|(?:erinnere?|wecke?) mich)\b"
        ))
    });
    // (What nobody writes to a friend, whatever stands before it.)
    static ONLY_HIS: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| {
        re(concat!(
            r"(?i)^(?:(?:also|please|bitte|jai),? )*(?:(?:pause|resume|skip|stop) (?:(?:the|my|this) )?(?:music|song|track|video|playback|playlist)|(?:mute|unmute|deafen|undeafen) (?:me|my \w+|discord|spotify|the (?:music|sound|pc))|(?:remind|wake) me",
            r"|(?:set|start) (?:(?:a|an|the|my) )?(?:[\w-]+ ){0,3}(?:timer|alarm|stopwatch|volume)|turn (?:(?:up|down|off) (?:the |my )?(?:music|volume|sound)|(?:the |my )?(?:music|volume|sound) (?:up|down|off))",
            r"|(?:erinnere?|wecke?) mich|(?:pausiere?|stoppe?|mache?|schalte?) (?:die )?musik)\b"
        ))
    });
    static THEIRS: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| re(r"(?i)\b(?:me|us|him|her|them|your|yours|without|mir|uns|dein\w*|ohne)\b"));
    static OF_HIS: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| re(r"(?i)\b(?:remind|wake|mute|unmute|deafen|undeafen) me\b(?: (?:to|that|about) .*)?"));
    // ("I'll go and turn off the music": one thing he is about to do.)
    static A_PAIR: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| re(r"(?i)(?:['’]ll|\b(?:will|can|could|should|must|let me|gonna|(?:going|want|try) to)) (?:go|come|try)$"));
    let (whole, open) = (whole_message(message), !crate::typos::begins_an_order(message) && !A_PAIR.is_match(message));
    behind.iter().all(|(clause, _)| {
        let known = match resolve(clause, ctx) {
            Some(Resolved::Call("open_application" | "close_application", args)) => args["app_name"].as_str().is_some_and(intents::known_app),
            Some(Resolved::Call(tool, args)) => tool != crate::smart_home::TOOL || !matches!(args["action"].as_str(), Some("open" | "close")),
            Some(Resolved::Privacy(_)) => true,
            None => false,
        };
        let power = crate::system_power::request(clause).is_some();
        (power && (whole || open) || known && (whole && HIS.is_match(clause) || open && ONLY_HIS.is_match(clause))) && !THEIRS.is_match(&OF_HIS.replace_all(clause, ""))
    })
}

/// "Play rain sounds and write mom that I'll be home late": the orders to carry out first, and the one that
/// asks before it acts. None when an order beside it is none he knows. (What is sent ends the sentence, "tell Max
/// to open Discord and play Minecraft" is all Max's, unless it is over before (`message_ends`). A list of his ends
/// itself. What has to wait for the answer, the PC's power or a second message, goes along as `then`.)
pub fn before_the_question(text: &str, ctx: &ReflexContext) -> Option<(Vec<Call>, Call)> {
    let text = crate::typos::normalize_user_input_typos(text.trim());
    let mut parts = clauses(&text);
    if !(2..=MAX_CLAUSES).contains(&parts.len()) || crate::later::clause(&text).is_some_and(|found| found.leads) {
        return None;
    }
    // ("Clip that and send it to Max", "take a screenshot and send it to mom": what was made a moment before.)
    let sends = (1..parts.len()).find_map(|at| match resolve(&parts[at - 1].0, ctx)? {
        Resolved::Call(tool, args) if tool == "screenshot" || makes_a_clip(tool, &args) => Some((at, crate::whatsapp_media::sends_it(&parts[at].0, tool != "screenshot")?)),
        _ => None,
    });
    if let Some((at, file)) = sends {
        let (clause, _) = parts.remove(at);
        let plan = resolved(parts, ctx).filter(|plan| plan.privacy.is_none())?;
        let stage = plan.calls.last().map_or(0, |last| last.stage + 1);
        return Some((plan.calls, Call { clause, tool: crate::whatsapp_media::TOOL, args: file, stage }));
    }
    let asks = |clause: &str| match resolve(clause, ctx)? {
        Resolved::Call(tool, args) if needs_confirmation(tool) => Some((tool, args)),
        _ => None,
    };
    let mut asking = parts.iter().enumerate().filter_map(|(at, (clause, _))| Some((at, asks(clause)?)));
    let (at, (tool, mut args)) = asking.next()?;
    let second = match asking.next() {
        None => parts.len(),
        Some((next, (other, _))) if tool == MESSAGE && other == tool => next,
        Some(_) => return None,
    };
    let message = args["message_text"].as_str().unwrap_or("").to_string();
    let after = parts.split_off(second);
    let last = at + 1 == parts.len() && after.is_empty();
    let over = tool == MESSAGE && message_ends(&message, &parts[at + 1..], ctx) && (after.is_empty() || whole_message(&message));
    let (clause, _) = parts.remove(at);
    // ("Text Max I'm late and call him": once it is sent.)
    static CALL: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| crate::pattern::re(r"(?i)^(?:then )?(?:call|ring|phone) (?P<who>him|her|them|\S+)$"));
    let call = (tool == MESSAGE && whole_message(&message) && parts.len() == 1 && at == 0).then(|| CALL.captures(&parts[0].0).map(|c| c["who"].to_string())).flatten();
    if let Some(who) = call {
        let who = if ["him", "her", "them"].contains(&who.to_lowercase().as_str()) { args["recipient_name_or_phone"].as_str()?.to_string() } else { who };
        args["then"] = json!(args["then"].as_str().map_or(String::new(), |then| format!("{then} and ")) + &format!("call {who}"));
        return Some((Vec::new(), Call { clause, tool, args, stage: 0 }));
    }
    let power = (tool == MESSAGE && !crate::system_power::only_spoken_of(&text)).then(|| parts.iter().position(|(clause, _)| crate::system_power::request(clause).is_some())).flatten().map(|at| parts.remove(at).0);
    // (The same message to the others goes before them.)
    let others = args["then"].as_str().map(str::to_string);
    if let Some(then) = others.into_iter().chain(power).chain(after.into_iter().map(|(clause, _)| clause)).reduce(|all, clause| format!("{all} and {clause}")) {
        args["then"] = json!(then);
    }
    let plan = resolved(parts, ctx).filter(|plan| plan.privacy.is_none())?;
    let ends = !tool.contains("send") || crate::context_graph::sends_a_list(&clause);
    (last || over || ends && !plan.calls.iter().any(|call| call.tool.contains("calendar"))).then_some((plan.calls, Call { clause, tool, args, stage: 0 }))
}

/// "Open Discord and summarise this page": the orders said before and after the one thing he has to look at and
/// put into words. None when there is no such thing or more than one, or an order beside it is none he knows, and
/// for a question that needs both its parts ("what shall I wear on Saturday, if it rains?") or that he can work out.
pub fn around_the_words(text: &str, ctx: &ReflexContext) -> Option<(Vec<Call>, String, Vec<Call>)> {
    let text = crate::typos::normalize_user_input_typos(text.trim());
    let parts = clauses(&text);
    // (How a part begins that says nothing without the one before it.)
    static HANGS: std::sync::LazyLock<crate::pattern::Regex> =
        std::sync::LazyLock::new(|| crate::pattern::re(r"(?i)^(?:if|when|while|unless|because|since|although|though|so that|wenn|falls|weil|während|obwohl|damit|sodass|ob)\b"));
    if !(2..=MAX_CLAUSES).contains(&parts.len()) || crate::later::clause(&text).is_some_and(|found| found.leads) {
        return None;
    }
    if parts.iter().any(|(clause, _)| HANGS.is_match(clause)) || matches!(intents::parse(&text), Some(Intent::Answer(_))) {
        return None;
    }
    let told = |clause: &str| resolve(clause, ctx).is_none() && (intents::upfront_tool(clause).is_some() || crate::location_engine::upfront(clause).is_some());
    let mut telling = parts.iter().enumerate().filter(|(_, (clause, _))| told(clause));
    let (at, (words, _)) = telling.next().filter(|_| telling.next().is_none())?;
    let orders = |parts: &[(String, bool)]| match parts {
        [] => Some(Vec::new()),
        parts => resolved(parts.to_vec(), ctx).filter(|plan| plan.privacy.is_none()).map(|plan| plan.calls),
    };
    Some((orders(&parts[..at])?, words.clone(), orders(&parts[at + 1..])?))
}

/// The orders beside the one for the PC's power ("pause the music" of "pause the music and shut
/// down the PC"); None: there are none.
pub fn beside_the_power(text: &str) -> Option<String> {
    let parts = clauses(text);
    let others: Vec<&str> = parts.iter().map(|(clause, _)| clause.as_str()).filter(|clause| crate::system_power::power_request(clause).is_none()).collect();
    (!others.is_empty() && others.len() < parts.len()).then(|| others.join(" and "))
}

/// Verbs that hold for what comes after the "and" as well: "open Discord and Spotify", "put
/// Discord on the left and Firefox on the right".
const CARRIED: &[&str] = &["open", "launch", "start", "close", "quit", "kill", "put", "move", "throw", "bring", "snap", "send", "öffne", "starte", "schließ", "schließe", "beende", "schieb", "schiebe", "verschieb", "verschiebe", "bewege"];

/// Whether `clause`, read with the verb of the one before it, is an order of its own: a program
/// he knows, a view of his, or a window's place.
fn carried(verb: &str, clause: &str, found: &Resolved) -> bool {
    let what = clause[verb.len()..].trim().to_lowercase();
    !verb.is_empty() && match found {
        Resolved::Call("open_application" | "close_application", _) => intents::known_app(what.trim_start_matches("the ").trim_start_matches("my ")),
        // ("Open Discord and YouTube": a site he knows by its name.)
        Resolved::Call("open_website", args) => args["platform_or_url"].as_str() == Some(what.as_str()),
        Resolved::Call("open_jai_view" | "hud_board", _) => what.split_whitespace().count() <= 4,
        Resolved::Call("window_management", args) => args["target_window"].is_string(),
        Resolved::Call("move_window_to_monitor", args) => args["app_or_window_name"].as_str().is_some_and(intents::known_app),
        _ => false,
    }
}

/// Whether this call saves the last moments as a film.
fn makes_a_clip(tool: &str, args: &Value) -> bool {
    tool == "save_instant_replay" && args["action"].is_null() && args["gif"] != true
}

/// Whether this call leaves a file that "it" means in the next order.
fn makes_a_file(call: Option<&Call>) -> bool {
    call.is_some_and(|call| call.tool == "screenshot" || makes_a_clip(call.tool, &call.args) || call.tool == "file_helper" && matches!(call.args["action"].as_str(), Some("rename" | "zip" | "unzip" | "shrink" | "pdf")))
}

/// Whether this call ends of itself after its time.
fn ends_by_itself(call: Option<&Call>) -> bool {
    call.is_some_and(|call| matches!((call.tool, call.args["action"].as_str()), ("sleep_timer", Some("set")) | (crate::later::TOOL, Some("for"))))
}

fn only_stops(clause: &str, ctx: &ReflexContext) -> bool {
    matches!(resolve(clause, ctx), Some(Resolved::Call(tool, args)) if tool == "stop_activity" || tool == "control_music" && matches!(args["action"].as_str(), Some("pause" | "stop" | "stop_all")))
}

/// What he can tell at once ("what time is it?") and what he shall say himself ("say hello to
/// Max"), as a call like the others.
fn told(clause: &str) -> Option<Resolved> {
    // (A greeting or a thank-you beside an order is no part of it.)
    if intents::courtesy(clause).is_some() {
        return None;
    }
    let line = intents::parse(clause).and_then(|intent| crate::brain::told_at_once(&intent)).or_else(|| crate::light_talk::said_aloud(clause))?;
    Some(Resolved::Call(crate::kit_quick::TOOL, json!({ "action": "tell", "line": line })))
}

/// "Play Bohemian Rhapsody" beside another order: a song by its name, whether he has it or not.
fn song(clause: &str) -> Option<Resolved> {
    match crate::brain::precision_music_intent(clause).or_else(|| intents::lone_song(clause))? {
        Intent::Tool { name, args } if args["song_name"].is_string() || args["album_name"].is_string() => Some(Resolved::Call(name, args)),
        _ => None,
    }
}

/// What each clause asks for, or None when one of them is no command on its own.
fn resolved(parts: Vec<(String, bool)>, ctx: &ReflexContext) -> Option<Plan> {
    let mut plan = Plan::default();
    let (mut stage, mut songs) = (0, 0);
    // A panel opened by a clause is up for the clauses after it: "open the Earth and zoom into
    // New York" (Sir, 2026-12-03; "zoom into New York" means the Earth only while it is up).
    let (mut up, mut opened) = (intents::PanelsUp::now(), false);
    let mut verb = String::new();
    for (mut clause, begins_stage) in parts {
        if begins_stage && !plan.calls.is_empty() {
            stage += 1;
        }
        // ("… and open Discord too": the little word goes as it does from an order alone.)
        if [" too", " as well", " also", " auch"].iter().any(|end| clause.to_lowercase().trim_end_matches(['.', '!', '?', ' ']).ends_with(end)) {
            clause = crate::typos::normalize_user_input_typos(&clause);
        }
        let video = plan.calls.last().filter(|c| c.tool == crate::youtube::TOOL)
            .and_then(|_| crate::youtube::control(&intents::normalize_phrase(&clause)));
        // ("Zip my school folder and open it": once that file is there.)
        let made = makes_a_file(plan.calls.last()) && intents::normalize_phrase(&clause).split(' ').any(|word| matches!(word, "it" | "es" | "sie" | "ihn" | "screenshot"));
        if made && !begins_stage {
            stage += 1;
        }
        let found = match (opened.then(|| intents::panel_command(&clause, up)).flatten(), video) {
            _ if made && intents::opens_it(&clause) => Resolved::Call("file_helper", json!({"action": "open_named"})),
            // ("Clip that and copy it": the film, and not his last answer.)
            _ if made && plan.calls.last().is_some_and(|call| makes_a_clip(call.tool, &call.args)) && matches!(intents::normalize_phrase(&clause).as_str(), "copy it" | "copy that" | "copy the clip" | "kopier es" | "kopiere es" | "kopier ihn") => {
                Resolved::Call("save_instant_replay", json!({"action": "share", "of": "clip", "seconds": null, "limit_mb": null}))
            }
            (Some(args), _) => Resolved::Call("open_jai_view", args),
            (_, Some(args)) => Resolved::Call(crate::youtube::TOOL, args),
            // "Then stop it" after "let the music run for 15 minutes" says how that ends.
            _ if ends_by_itself(plan.calls.last()) && only_stops(&clause, ctx) => continue,
            _ => match resolve(&clause, ctx) {
                // ("Write a note that says buy milk and play Thunderstruck": only a guess at a song, and its words go on.)
                Some(Resolved::Call("control_music", args)) if intents::lone_song(&clause).is_some_and(|song| matches!(song, Intent::Tool { args: song, .. } if song == args)) && plan.calls.last().is_some_and(|last| crate::later::ends_in_its_text(&last.clause)) => return None,
                Some(found) => found,
                None => {
                    // ("The browser on the left monitor and Discord on the right one": the right monitor.)
                    static ONE: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| crate::pattern::re(r"(?i)\b((?:on|to|onto|auf) (?:the|my|den|dem) [a-zäöü]+)(?: one)?[.!]?$"));
                    let monitor = plan.calls.last().is_some_and(|last| last.tool == "move_window_to_monitor");
                    let said = if monitor { ONE.replace(&clause, "$1 monitor") } else { clause.as_str().into() };
                    let with_verb = format!("{verb} {said}");
                    match resolve(&with_verb, ctx).filter(|found| carried(&verb, &with_verb, found)) {
                        // ("Mute my mic and Discord at ten": both at ten, not the first at once.)
                        Some(Resolved::Call("scheduled_order" | "later" | "sleep_timer", _)) => return None,
                        Some(found) => {
                            clause = with_verb;
                            found
                        }
                        None => match told(&clause) {
                            Some(told) => told,
                            // ("Remind me at five to feed the cat and play with the dog": its words go on.)
                            None if plan.calls.last().is_some_and(|last| crate::later::ends_in_its_text(&last.clause)) => return None,
                            None => {
                                songs += 1;
                                song(&clause)?
                            }
                        },
                    }
                }
            },
        };
        // ("Pause the music and Discord at ten": the hour, no volume. "Spotify at 20 and Discord at 50" and "… and
        // Discord to 20 percent" are.)
        static HOUR: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| crate::pattern::re(r"(?i)^(?P<first>[^\s]+)(?: [^\s]+){0,2} (?:at|um) [^\s%]+(?: uhr| o'?clock| ?[ap]\.?m\.?)?[.!]?$"));
        let other = plan.privacy.is_some() || plan.calls.last().is_some_and(|last| last.tool != "control_audio_mixer");
        let an_hour = || HOUR.captures(&clause).is_some_and(|c| !crate::ears::COMMAND_VERBS.contains(&c["first"].to_lowercase().as_str()));
        // ("Remind me to turn off the lights and the TV at eleven.")
        let level = match &found {
            Resolved::Call("control_audio_mixer", args) if args["action"] == "set_apps" => args["apps"][0]["level"].as_u64(),
            Resolved::Call(crate::tv::TOOL, args) if args["action"] == "volume" => args["to"].as_u64(),
            _ => None,
        };
        if other && level.is_some_and(|level| level <= 24) && an_hour() {
            return None;
        }
        if let Some(first) = clause.split_whitespace().map(str::to_lowercase).find(|word| CARRIED.contains(&word.as_str())) {
            verb = first;
        }
        match found {
            // The same switch twice in one sentence is one switch; opposite ones are a slip.
            Resolved::Privacy(cmd) if plan.privacy.is_none_or(|known| known == cmd) => plan.privacy = Some(cmd),
            Resolved::Privacy(_) => return None,
            Resolved::Call(tool, _) if needs_confirmation(tool) => return None,
            // ("I hate this song, skip it": one song is skipped.)
            Resolved::Call(tool, args) if matches!(tool, "control_music" | "open_jai_view" | "respond_to_situation") && plan.calls.last().is_some_and(|last| last.tool == tool && last.args == args) => {}
            Resolved::Call(tool, args) => {
                let panel = match (tool, args["view"].as_str()) {
                    ("open_jai_view", Some("earth")) => Some(&mut up.earth),
                    ("open_jai_view", Some("network_radar")) => Some(&mut up.radar),
                    ("open_jai_view", Some("disk_map")) => Some(&mut up.disk),
                    _ => None,
                };
                if let Some(panel) = panel {
                    *panel = true;
                    opened = true;
                }
                plan.calls.push(Call { clause, tool, args, stage });
            }
        }
    }
    // ("Play Sit Down and Shut Up", "… Turn Around and Count to Ten", "… Kiss and Say Goodbye" and "… Up and
    // Down" are titles, and two songs cannot play at once.)
    let beside = |call: &Call| call.tool == "control_music" || ["louder", "lauter", "quieter", "leiser"].contains(&call.clause.as_str()) || call.tool != "stop_activity" && call.args["kind"] != "count" && call.clause.contains(' ') && !call.clause.to_lowercase().starts_with("say ");
    (songs == 0 || songs == 1 && plan.calls.iter().all(beside)).then_some(plan)
}

/// The order a plan's calls run in, as indices into `calls`: stages one after another; within a
/// stage, lanes side by side; within a lane (calls on the same thing), the order they were said.
pub fn lanes(calls: &[Call]) -> Vec<Vec<Vec<usize>>> {
    let mut out: Vec<Vec<Vec<usize>>> = Vec::new();
    let stages = calls.iter().map(|c| c.stage).max().map_or(0, |last| last + 1);
    for stage in 0..stages {
        let members: Vec<usize> = (0..calls.len()).filter(|i| calls[*i].stage == stage).collect();
        let steps: Vec<crate::protocols::Step> = members.iter().map(|i| crate::protocols::Step { tool: calls[*i].tool.to_string(), args: calls[*i].args.clone() }).collect();
        for planned in crate::protocols::plan(&steps) {
            out.push(planned.into_iter().map(|lane| lane.into_iter().map(|step| members[step]).collect()).collect());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_order_for_several_days_is_one_for_each() {
        assert_eq!(each_day("Wake me on Monday and Wednesday at six").unwrap(), ["Wake me on Monday at six", "Wake me on Wednesday at six"]);
        assert_eq!(each_day("Remind me on Monday at six and on Thursday at seven to run").unwrap(), ["Remind me on Monday at six to run", "Remind me on Thursday at seven to run"]);
        assert_eq!(each_day("Weck mich morgen und am Samstag um zehn").unwrap(), ["Weck mich morgen um zehn", "Weck mich am Samstag um zehn"]);
        assert!(each_day("Remind me every Monday and Thursday at six about football").is_none() && each_day("Remind me to buy tickets for Saturday and Sunday").is_none());
        for about in ["Remind me to watch the Saturday and Sunday games", "Remind me to book Saturday and Sunday off", "Remind me on Friday to call Max about Monday and Tuesday"] {
            assert!(each_day(about).is_none(), "{about}");
        }
        assert_eq!(each_day("Remind me to water the plants on Monday and Thursday").unwrap().len(), 2);
        assert_eq!(each_day("Set a reminder for Monday and Thursday at six to go running").unwrap()[1], "Set a reminder for Thursday at six to go running");
        assert!(each_day("Cancel my alarms on Monday and Tuesday").is_none() && each_day("Wake me on Monday at six").is_none());
    }

    #[test]
    fn what_rings_or_runs_goes_together() {
        let each = |text: &str| super::one_each(text).unwrap_or_default().join(" + ");
        assert_eq!(each("cancel the timer and the alarm"), "cancel the timer + cancel the alarm");
        assert_eq!(each("cancel all timers and alarms"), "cancel all timers + cancel all alarms");
        assert_eq!(each("delete both timers and the alarm"), "delete all timers + delete the alarm");
        assert_eq!(each("delete the file and the folder"), "");
        assert_eq!(super::both_reminders("Remind me at 5 to feed the cat and at 7 to take out the trash").unwrap(), ["remind me at 5 to feed the cat", "remind me at 7 to take out the trash"]);
        assert_eq!(super::both_reminders("Remind me at midnight and at one to drink water").unwrap(), ["remind me at midnight to drink water", "remind me at one to drink water"]);
        assert!(super::both_reminders("Remind me at five to call Max and Tom").is_none());
    }

    use super::*;

    #[test]
    fn it_is_the_file_the_order_before_made() {
        for (said, calls) in [
            ("Zip my school folder and open it", [("file_helper", json!({"action": "zip", "folder": "school"})), ("file_helper", json!({"action": "open_named"}))]),
            ("Rename the last screenshot to map and open it", [("file_helper", json!({"action": "rename", "name": "map", "shot": "last"})), ("file_helper", json!({"action": "open_named"}))]),
            ("Take a screenshot and open it", [("screenshot", json!({})), ("file_helper", json!({"action": "open_named"}))]),
            ("Take a screenshot and copy it", [("screenshot", json!({})), ("clipboard", json!({"action": "copy_screenshot"}))]),
            ("Clip that and open it", [("save_instant_replay", json!({"seconds": null})), ("file_helper", json!({"action": "open_named"}))]),
            ("Clip that and copy it", [("save_instant_replay", json!({"seconds": null})), ("save_instant_replay", json!({"action": "share", "of": "clip", "seconds": null, "limit_mb": null}))]),
        ] {
            let plan = plan(said, &ReflexContext::default()).unwrap_or_else(|| panic!("{said}"));
            assert_eq!(plan.calls.iter().map(|call| (call.tool, call.args.clone())).collect::<Vec<_>>(), calls, "{said}");
            assert!(plan.calls[0].stage < plan.calls[1].stage, "{said}: once that file is there");
        }
        let (before, last) = before_the_question("Take a screenshot and send it to my phone", &ReflexContext::default()).expect("what is sent asks first");
        assert_eq!((before[0].tool, last.tool, &last.args["content"]), ("screenshot", "beam_to_device", &json!("it")));
        for (said, made, action) in [
            ("Clip that and send it to Max", "save_instant_replay", "send_clip"),
            ("Save the last 30 seconds and send it to Max", "save_instant_replay", "send_clip"),
            ("Take a screenshot and send it to Max", "screenshot", "send_screenshot"),
            ("Clip that, send it to Max and open Discord", "save_instant_replay", "send_clip"),
        ] {
            let (before, last) = before_the_question(said, &ReflexContext::default()).unwrap_or_else(|| panic!("{said}"));
            assert_eq!((before[0].tool, last.tool, last.args), (made, crate::whatsapp_media::TOOL, json!({"action": action, "to": "max"})), "{said}");
        }
    }

    #[test]
    fn a_message_ends_where_the_next_order_begins() {
        let ctx = ReflexContext::default();
        let said = |text: &str| before_the_question(text, &ctx).map(|(calls, last)| (calls.len(), last.args["message_text"].as_str().unwrap_or("").to_lowercase(), last.args["then"].as_str().map(str::to_lowercase)));
        for (text, first, message, then) in [
            ("Tell Max I'm running late and pause the music", 1, "i'm running late", None),
            ("Pause the music and tell Max I'm late", 1, "i'm late", None),
            ("Text mom happy new year and turn the music down", 1, "happy new year", None),
            ("Sag Max ich bin gleich da und mach die Musik aus", 1, "ich bin gleich da", None),
            // (What has to wait for the answer.)
            ("Tell Max I'm coming and turn off the PC", 0, "i'm coming", Some("turn off the pc")),
            ("Tell Max I'm late and tell mom I'm home", 0, "i'm late", Some("tell mom i'm home")),
        ] {
            assert_eq!(said(text), Some((first, message.to_string(), then.map(String::from))), "{text}");
        }
        // (All of it is for the other one.)
        for text in ["Tell mom I'm home and bring pizza", "Tell Max I'll go and turn off the music", "Text Max open Discord and join us"] {
            assert!(said(text).is_none(), "{text}");
        }
        assert!(whole_message("I'm going to bed") && !whole_message("I'm going to cook"));
    }

    #[test]
    fn the_time_in_front_is_for_all_of_a_reminder() {
        let ctx = ReflexContext::default();
        for text in ["In an hour remind me to eat and turn off the TV", "In zehn Minuten erinnere mich daran zu lüften und mach Musik an", "Remind me to turn off the lights and the TV at 11"] {
            assert!(plan(text, &ctx).is_none(), "{text}");
        }
        let (tool, args) = crate::phrasings::route("In an hour remind me to eat and turn off the TV").expect("a reminder");
        assert_eq!((tool.as_str(), args["text"].as_str()), ("reminders", Some("eat and turn off the TV")));
        for text in ["At 8 remind me to call mom and remind me at 9 to eat", "In an hour remind me to eat and what's the weather", "On Monday remind me to call mom and pause the music", "In an hour remind me to eat and stop the music now"] {
            assert_eq!(plan(text, &ctx).map(|plan| plan.calls.len()), Some(2), "{text}");
        }
        assert_eq!(plan("Play my gym playlist without shuffle", &ctx).map(|plan| (plan.calls[0].args["state"].clone(), plan.calls.len())), Some((json!("off"), 2)));
    }

    #[test]
    fn a_part_may_be_for_another_device_or_ask_first() {
        let ctx = ReflexContext::default();
        let tools = |said: &str| plan(said, &ctx).map(|plan| plan.calls.iter().map(|call| call.tool).collect::<Vec<_>>());
        assert_eq!(tools("Turn the volume down on Max's computer, then open Discord"), Some(vec!["other_pc", "open_application"]));
        assert_eq!(tools("Find my phone, then open Discord"), Some(vec!["phone_do", "open_application"]));
        // (What has no verb of its own belongs to the part before it.)
        assert_eq!(tools("Add socks and a toothbrush to my packing list and open Discord").map(|tools| tools.len()), Some(2));
        assert_eq!(tools("Open the mixer and continue the music").map(|tools| tools.len()), Some(2));
        assert!(!crate::fleet::of_all("Open Discord and turn on Max's computer"));
        // (The PC said last is meant for both.)
        assert_eq!(tools("Open Discord and mute Spotify on Max's PC"), None);
        assert_eq!(crate::fleet::command("Open Discord and mute Spotify on Max's PC").expect("Max's")["order"], "Open Discord and mute Spotify");
        let asks = |said: &str| before_the_question(said, &ctx).map(|(calls, last)| (calls.iter().map(|call| call.tool).collect::<Vec<_>>(), last.tool));
        assert_eq!(asks("Open Discord, then write mom that I'll be home late"), Some((vec!["open_application"], "send_whatsapp_message")));
        assert_eq!(asks("Push my dentist appointment back by an hour, then open Discord"), Some((vec!["open_application"], "modify_or_delete_calendar_event")));
        assert_eq!(asks("Text Max the shopping list and open Discord"), Some((vec!["open_application"], "send_whatsapp_message")));
        assert_eq!(tools("Mute me in the game and open Discord"), Some(vec!["call_mute", "open_application"]));
        // What he looks at first and puts into words, with the orders around it.
        let around = |said: &str| around_the_words(said, &ctx).map(|(before, words, after)| (before.iter().map(|call| call.tool).collect::<Vec<_>>(), words, after.iter().map(|call| call.tool).collect::<Vec<_>>()));
        assert_eq!(around("Summarise this page and open Discord"), Some((vec![], "Summarise this page".to_string(), vec!["open_application"])));
        assert_eq!(around("Open Discord, then read the text on my screen"), Some((vec!["open_application"], "read the text on my screen".to_string(), vec![])));
        for one in ["Summarise this page", "Read the text on my screen and tell me if it's right", "Open Discord and play music", "Was soll ich am Samstag in Berlin anziehen, wenn es regnet?", "What should I wear on Saturday in Berlin, if it rains?", "I get up at half past six and need 40 minutes. When do I leave?"] {
            assert_eq!(around(one), None, "{one}");
        }
        assert_eq!(tools("Let's leave the lights on and turn off the TV"), Some(vec![crate::kit_quick::TOOL, "tv"]));
        for one in ["Tell Max to open Discord and play Minecraft", "Open Discord and play music", "Write mom that I'll be home late", "Tell Max and Tom to open Discord and play Minecraft"] {
            assert_eq!(asks(one), None, "{one}");
        }
        // To two people: the orders behind it are no part of what they read.
        let told = |said: &str| before_the_question(said, &ctx).map(|(calls, last)| (calls.len(), last.args["message_text"].as_str().unwrap_or("").to_string(), last.args["then"].as_str().unwrap_or("").to_string()));
        assert_eq!(told("Tell Max and Tom I'm late and turn off the PC"), Some((0, "I'm late".into(), "Tell Tom I'm late and turn off the PC".into())));
        assert_eq!(told("Tell Max and Tom I'm late and pause the music"), Some((1, "I'm late".into(), "Tell Tom I'm late".into())));
        let app = before_the_question("Tell Max I'm ready and open Discord too", &ctx).map(|(calls, _)| calls[0].args["app_name"].clone());
        assert_eq!(app, Some(json!("discord")));
        assert_eq!(plan("Play some music and open Discord too", &ctx).map(|plan| plan.calls[1].args["app_name"].clone()), Some(json!("discord")));
    }

    /// `JAI_LINES=<file>`: where a part of a longer sentence is read otherwise than the same words alone.
    #[test]
    #[ignore = "a probe over a list of one's own"]
    fn parts_read_as_alone() {
        let ctx = ReflexContext::live();
        for line in std::fs::read_to_string(std::env::var("JAI_LINES").expect("JAI_LINES")).expect("the list").lines() {
            let part = match resolve(line, &ctx) {
                Some(Resolved::Call(tool, args)) => format!("{tool} {args}"),
                Some(Resolved::Privacy(command)) => format!("listening_lock {command:?}"),
                None => "-".into(),
            };
            let alone = crate::phrasings::route(line).map_or("-".to_string(), |(tool, args)| format!("{tool} {args}"));
            if part != alone {
                println!("PART {line}  [{alone}]  {part}");
            }
        }
    }

    fn idle() -> ReflexContext {
        ReflexContext::default()
    }

    #[test]
    fn songs_said_one_after_another_wait_in_that_order() {
        let calls = |said: &str| plan(said, &idle()).map(|p| p.calls.iter().map(|c| format!("{} {}", c.args["action"].as_str().unwrap_or(c.tool), c.args["song_name"].as_str().unwrap_or(""))).collect::<Vec<_>>());
        for said in ["Play Painkiller and then Breaking the Law.", "play Painkiller, then play Breaking the Law", "Play Painkiller, followed by Breaking the Law", "Spiel Painkiller und danach Breaking the Law"] {
            assert_eq!(calls(said), Some(["play painkiller", "play_next breaking the law"].map(str::to_string).to_vec()), "{said}");
        }
        assert_eq!(calls("play Painkiller, then Breaking the Law and then Electric Eye"), Some(["play painkiller", "play_next electric eye", "play_next breaking the law"].map(str::to_string).to_vec()));
        for said in ["Play Now and Then by The Beatles", "play And Then There Was Silence", "play Painkiller and then stop it", "play something by Metallica, then something by AC/DC"] {
            assert!(calls(said).is_none_or(|all| all.iter().all(|call| !call.starts_with("play_next"))), "{said}: {:?}", calls(said));
        }
    }

    #[test]
    fn a_verb_holds_for_what_comes_after_the_and() {
        let calls = |said: &str| plan(said, &idle()).map(|p| p.calls.iter().map(|c| format!("{} {}", c.args["action"].as_str().unwrap_or(c.tool), c.args["app_name"].as_str().or(c.args["target_window"].as_str()).unwrap_or(""))).collect::<Vec<_>>());
        for (said, wanted) in [
            ("open discord and spotify", ["open_application discord", "open_application spotify"]),
            ("close steam and discord", ["close_application steam", "close_application discord"]),
            ("put discord on the left and firefox on the right", ["snap_left discord", "snap_right firefox"]),
            ("snap discord to the left and steam to the right", ["snap_left discord", "snap_right steam"]),
            ("put discord in the top left corner and steam in the bottom right corner", ["snap_top_left discord", "snap_bottom_right steam"]),
            ("send discord to the left and chrome to the right", ["snap_left discord", "snap_right chrome"]),
        ] {
            assert_eq!(calls(said), Some(wanted.map(str::to_string).to_vec()), "{said}");
        }
        // (No program of that name: the model's.)
        assert_eq!(calls("open discord and write a nice letter"), None);
        // One thing said twice is done once, and what ends by itself is not stopped at once.
        assert_eq!(plan("play music for 30 minutes and then stop it", &idle()).map(|p| p.calls.len()), Some(1));
        assert_eq!(plan("I hate this song, skip it", &idle()).map(|p| p.calls.len()), Some(1));
    }

    /// Sir, 2026-12-03: "JAI, can you open the earth and zoom into New York?" was no compound:
    /// "zoom into New York" means the Earth only while it is up, and it was not up yet. A panel
    /// a clause opens is up for the clauses after it; without it the words stay nobody's.
    /// (2026-12-24: "what's the weather and what time is it" waited eleven seconds for the model.)
    #[test]
    fn a_question_he_answers_at_once_is_part_of_a_plan() {
        let calls = |said: &str| plan(said, &idle()).map(|p| p.calls.iter().map(|c| (c.tool, c.args["line"].as_str().unwrap_or("").to_string())).collect::<Vec<_>>());
        let both = calls("What's the weather and what time is it?").expect("two questions");
        assert!(both.len() == 2 && both[0].0 == "get_precise_location_weather" && both[1].0 == "quick_helper" && both[1].1.starts_with("It's "), "{both:?}");
        assert!(calls("Pause the music and tell me what 12 times 12 is").expect("an order and a sum")[1].1.contains("144"));
        assert_eq!(calls("Say hello to Max and open Firefox").expect("words and an order")[0], (crate::kit_quick::TOOL, "Hello, Max.".to_string()));
        for one in ["Set a timer for one minute and 30 seconds", "What time is it and why do you ask", "Tell me a story and what time it is there", "Say hello and goodbye"] {
            assert_eq!(calls(one), None, "{one}");
        }
    }

    #[test]
    fn a_panel_opened_in_the_sentence_is_up_for_the_rest_of_it() {
        // (No other test has the Earth up meanwhile.)
        let _earth = crate::earth::test_lock();
        let views =|said: &str| plan(said, &idle()).map(|p| p.calls.iter().map(|c| format!("{} {} {}", c.args["view"].as_str().unwrap_or(c.tool), c.args["action"].as_str().unwrap_or(""), c.args["place"].as_str().unwrap_or(""))).collect::<Vec<_>>());
        for said in ["JAI, can you open the earth and zoom into New York?", "open the earth and then fly to New York", "Show me the earth and zoom in on new york"] {
            let calls = views(said).unwrap_or_else(|| panic!("{said}: no plan"));
            assert_eq!(calls.len(), 2, "{said}: {calls:?}");
            assert!(calls[0].starts_with("earth ") && calls[1].starts_with("earth ") && calls[1].to_lowercase().contains("new york"), "{said}: {calls:?}");
        }
        // (A place known by its name is the Earth's, up or not.)
        assert_eq!(views("zoom into New York and pause the music").map(|calls| calls.len()), Some(2));
        assert_eq!(views("zoom into the report and pause the music"), None, "no Earth up: not the Earth's");
    }

    /// "Play Bohemian Rhapsody and turn it up" was searched for as one name (2026-12-28).
    #[test]
    fn a_song_by_its_name_stands_beside_another_order() {
        for (said, song, other) in [
            ("Play Bohemian Rhapsody and turn it up", "bohemian rhapsody", "control_audio_mixer"),
            ("Play Madhouse and open Discord", "madhouse", "open_application"),
            ("Open Discord and play Never Gonna Give You Up", "never gonna give you up", "open_application"),
            ("Spiel Highway to Hell und mach Discord zu", "highway to hell", "close_application"),
            ("Play Yellow Submarine and tell me the time", "yellow submarine", crate::kit_quick::TOOL),
            ("Play Bohemian Rhapsody and louder", "bohemian rhapsody", "control_audio_mixer"),
            ("Play Bohemian Rhapsody a bit louder", "bohemian rhapsody", "control_audio_mixer"),
        ] {
            let plan = plan(said, &idle()).unwrap_or_else(|| panic!("{said}: no plan"));
            let songs: Vec<&str> = plan.calls.iter().filter_map(|call| call.args["song_name"].as_str()).collect();
            assert_eq!((plan.calls.len(), songs), (2, vec![song]), "{said}: {:?}", plan.calls);
            assert!(plan.calls.iter().any(|call| call.tool == other), "{said}: {:?}", plan.calls);
        }
        for said in ["Play Shut Up and Dance", "Play Sit Down and Shut Up", "Play Simon and Garfunkel", "Play Thunderstruck and play Madhouse", "Play Thunderstruck, my mum is calling", "Play Turn Around and Count to Ten", "Play Kiss and Say Goodbye", "Play Up and Down", "Pause the music and Discord at ten", "Mute my mic and Discord at ten", "Remind me at five to feed the cat and play with the dog", "Write a note that says buy milk and play Thunderstruck"] {
            assert_eq!(plan(said, &idle()), None, "{said}");
        }
        for said in ["Pause the music and please turn Discord down to 20", "Mach die Musik aus und Discord auf 20 Prozent", "Pause the music and Discord to 20 percent"] {
            assert_eq!(plan(said, &idle()).map(|plan| plan.calls.len()), Some(2), "{said}");
        }
    }

    /// "Turn off night light and do not disturb" had turned the second on, "mach Musik und Licht aus" played music
    /// (2026-12-28).
    #[test]
    fn one_verb_said_for_two_things_is_an_order_for_each() {
        for (said, want) in [
            ("Turn off the music and the lights", vec!["turn off the music", "turn off the lights"]),
            ("Turn the lights off and the TV", vec!["turn the lights off", "turn the tv off"]),
            ("Mach das Licht aus und den Fernseher", vec!["mach das licht aus", "mach den fernseher aus"]),
            ("Turn the music and the lights off, please", vec!["turn the music off", "turn the lights off"]),
            ("Turn off the music, the lights and the heater", vec!["turn off the music", "turn off the lights", "turn off the heater"]),
            ("Turn off night light and do not disturb", vec!["turn off night light", "turn off do not disturb"]),
            ("Cancel the alarm and the reminder for tomorrow", vec!["cancel the alarm for tomorrow", "cancel the reminder for tomorrow"]),
            ("Cancel the alarm and the reminder on Friday", vec!["cancel the alarm for friday", "cancel the reminder for friday"]),
            ("Lösche den Wecker und die Erinnerung am Freitag", vec!["lösche den wecker für freitag", "lösche die erinnerung für freitag"]),
            ("Delete the timer and the alarm for tomorrow", vec!["delete the timer", "delete the alarm for tomorrow"]),
            ("Mach Musik und Licht aus", vec!["mach musik aus", "mach licht aus"]),
            ("Mach Discord und Steam zu", vec!["mach discord zu", "mach steam zu"]),
            ("Can you close the weather and the calendar?", vec!["close the weather", "close the calendar"]),
        ] {
            assert_eq!(one_each(said), Some(want.into_iter().map(String::from).collect()), "{said}");
        }
        for said in [
            "Turn off the music and lock the PC", "Turn off the music and sleep", "Open Discord and mute it", "Close Discord and shut down the PC", "Turn it off and on again", "Open the door and let him in please now",
            "Turn off the music and close Discord", "Mach das Licht aus und die Musik an", "Play Simon and Garfunkel", "Stop and go", "Open Discord",
        ] {
            assert_eq!(one_each(said), None, "{said}");
        }
        let calls = |said: &str| plan(said, &idle()).map(|plan| plan.calls.iter().map(|call| (call.tool, call.args["action"].as_str().or(call.args["value"].as_str()).unwrap_or("").to_string())).collect::<Vec<_>>()).unwrap_or_default();
        assert_eq!(calls("Mach Musik und Licht aus"), [("control_music", "pause".to_string()), (crate::smart_home::TOOL, "off".to_string())]);
        assert_eq!(calls("Close Discord and Steam").len(), 2);
        // (The news are not open: they are not opened now.)
        assert_eq!(plan("Close Discord and the news", &idle()).map(|plan| plan.calls.iter().map(|call| call.tool).collect::<Vec<_>>()), Some(vec!["close_application"]));
        // (Each at its own time.)
        assert_eq!(calls("Open Discord at eight and Steam at nine").len(), 2);
        assert_eq!(calls("Turn off the lights at ten and the music at eleven").len(), 2);
        assert_eq!(calls("Mute Discord for ten minutes and Spotify for twenty minutes").len(), 2);
    }

    #[test]
    fn how_a_song_is_played_is_no_part_of_its_name() {
        for (said, want) in [
            ("Play Bohemian Rhapsody on repeat", vec!["play bohemian rhapsody", "repeat this song"]),
            ("Play Bohemian Rhapsody and put it on repeat.", vec!["play bohemian rhapsody", "repeat this song"]),
            ("Play Shut Up and Dance on loop", vec!["play shut up and dance", "repeat this song"]),
            ("Play my gym playlist on repeat", vec!["play my gym playlist", "repeat the playlist"]),
            ("Play Bohemian Rhapsody quietly", vec!["play bohemian rhapsody", "turn the music down"]),
            ("Play Bohemian Rhapsody at 30%", vec!["set the music to 30 percent", "play bohemian rhapsody"]),
            ("Play Bohemian Rhapsody at half volume", vec!["set the music to 50 percent", "play bohemian rhapsody"]),
            ("Play this song on repeat", vec!["repeat this song"]),
            ("Spiel Bohemian Rhapsody in Dauerschleife", vec!["spiel bohemian rhapsody", "repeat this song"]),
            ("Spiel meine Playlist Gym in zufälliger Reihenfolge", vec!["turn on shuffle", "spiel meine playlist gym"]),
            ("Play this song on repeat all night", vec!["repeat this song"]),
            ("Play it on repeat", vec!["repeat this song"]),
            ("Play it on shuffle", vec!["turn on shuffle"]),
            ("Play it a bit louder", vec!["turn the music up"]),
            ("Play everything on shuffle", vec!["turn on shuffle", "play music"]),
            ("Play all my songs shuffled", vec!["turn on shuffle", "play music"]),
            ("Play this album in shuffle mode", vec!["turn on shuffle", "play music"]),
            ("Spiel Musik auf Shuffle", vec!["turn on shuffle", "play music"]),
            ("Play music on repeat", vec!["play music", "repeat the playlist"]),
            ("Play music at 30 percent", vec!["set the music to 30 percent", "play music"]),
            ("Play the music louder", vec!["turn the music up"]),
            ("Spiel die Musik etwas leiser", vec!["turn the music down"]),
            ("Next, play Dancing Queen.", vec!["play dancing queen next"]),
        ] {
            assert_eq!(as_played(said), Some(want.into_iter().map(String::from).collect()), "{said}");
        }
        for said in [
            "Play On Repeat", "Play Over and Over", "Play Thinking Out Loud", "Play Killing Me Softly", "Play it quietly", "Play music quietly", "Spiel Thunderstruck und stell die Lautstärke auf 30 Prozent", "Play chess on repeat",
            "Play Bohemian Rhapsody", "Set the volume to 30 percent", "Play Route 66", "Play my playlist on shuffle", "Next, play chess", "Next, play some rock music", "Next, open Discord",
        ] {
            assert_eq!(as_played(said), None, "{said}");
        }
        let calls = |said: &str| plan(said, &idle()).map(|plan| plan.calls.iter().map(|call| (call.tool, call.args["action"].as_str().unwrap_or("").to_string())).collect::<Vec<_>>()).unwrap_or_default();
        assert_eq!(calls("Play Bohemian Rhapsody on repeat"), [("control_music", "play".to_string()), ("control_music", "set_repeat".to_string())]);
        assert_eq!(calls("Close Discord and play Bohemian Rhapsody on repeat").len(), 3);
        assert_eq!(calls("Play everything on shuffle"), [("control_music", "set_shuffle".to_string()), ("control_music", "play".to_string())]);
    }

    #[test]
    fn one_order_for_two_times_is_two_orders() {
        for (said, one, two) in [
            ("Wake me at eight and at nine", "Wake me at eight", "Wake me at nine"),
            ("Wake me at 6 and 7 pm", "Wake me at 6 pm", "Wake me at 7 pm"),
            ("Wake me at 11 and 1 pm", "Wake me at 11", "Wake me at 1 pm"),
            ("Set alarms for 7 and 8 for tomorrow", "Set an alarm for 7 for tomorrow", "Set an alarm for 8 for tomorrow"),
            ("Wake me at 7:30 and 8 tomorrow", "Wake me at 7:30 tomorrow", "Wake me at 8 tomorrow"),
            ("Weck mich um acht und um neun", "Weck mich um acht", "Weck mich um neun"),
            ("Remind me at eight and at nine to take my pills", "Remind me at eight to take my pills", "Remind me at nine to take my pills"),
            ("Set a timer for ten minutes and one for twenty", "Set a timer for ten minutes", "Set a timer for twenty minutes"),
            ("Set timers for ten and twenty minutes", "Set a timer for ten minutes", "Set a timer for twenty minutes"),
            ("Set two alarms, one at eight and one at nine", "Set an alarm at eight", "Set an alarm at nine"),
            ("Set two alarms for 7 and 8 tomorrow", "Set an alarm for 7 tomorrow", "Set an alarm for 8 tomorrow"),
            ("Stell zwei Timer auf zehn und zwanzig Minuten", "Stell einen Timer auf zehn Minuten", "Stell einen Timer auf zwanzig Minuten"),
            ("Stell zwei Wecker, einen um acht und einen um neun", "Stell einen Wecker um acht", "Stell einen Wecker um neun"),
        ] {
            assert_eq!(both_times(said), Some([one.to_string(), two.to_string()]), "{said}");
        }
        for said in ["Wake me in one hour and thirty minutes", "Remind me at eight to call Max and Anna", "Set a timer for an hour and a half", "Remind me at eight and nine people come", "Wake me at eight"] {
            assert_eq!(both_times(said), None, "{said}");
        }
        let two = plan("Wake me at eight and at nine", &idle()).expect("two alarms");
        assert!(two.calls.len() == 2 && two.calls.iter().all(|call| call.tool == "set_smart_morning_alarm"), "{:?}", two.calls);
        for (said, tool) in [("Set timers for ten and twenty minutes", "create_or_update_widget"), ("Set two alarms, one at eight and one at nine", "set_smart_morning_alarm"), ("Stell zwei Timer auf zehn und zwanzig Minuten", "create_or_update_widget"), ("Stell zwei Wecker, einen um acht und einen um neun", "set_smart_morning_alarm")] {
            assert_eq!(plan(said, &idle()).map(|plan| plan.calls.iter().map(|call| call.tool).collect::<Vec<_>>()), Some(vec![tool; 2]), "{said}");
        }
    }

    /// His beeps are his in a compound too: "start the metronome" is no program to open there.
    /// One order of theirs with commas in it stays one order.
    #[test]
    fn the_metronome_is_his_in_a_compound() {
        let first = |said: &str| plan(said, &idle()).map(|p| (p.calls.len(), p.calls[0].tool));
        assert_eq!(first("Start the metronome and open the console"), Some((2, crate::tones::TOOL)));
        assert_eq!(first("Play rain sounds and open the console"), Some((2, crate::focus_sounds::TOOL)));
        assert_eq!(first("Play my last memo and open the console"), Some((2, crate::voice_memos::TOOL)));
        assert_eq!(first("What does dot dot dot, dash dash dash, dot dot dot mean?"), None);
    }

    #[test]
    fn a_sentence_is_cut_at_commas_and_conjunctions_and_then_starts_a_new_stage() {
        let parts = clauses("Set theme to Arc Cyan, move the orb to the top right, and open my WebUntis schedule.");
        let words: Vec<&str> = parts.iter().map(|(c, _)| c.as_str()).collect();
        assert_eq!(words, ["Set theme to Arc Cyan", "move the orb to the top right", "open my WebUntis schedule"]);
        assert!(parts.iter().all(|(_, staged)| !staged));
        assert_eq!(clauses("Open the feature lab and then close it"), vec![("Open the feature lab".to_string(), false), ("close it".to_string(), true)]);
        assert_eq!(clauses("Mach das Theme rot und dann zeig mir den Stundenplan"), vec![("Mach das Theme rot".to_string(), false), ("zeig mir den Stundenplan".to_string(), true)]);
        // The wake word and a courtesy are nobody's clause; one command stays one command.
        assert_eq!(clauses("JAI, pause the music, please."), vec![("pause the music".to_string(), false)]);
        assert_eq!(clauses("What time is it?"), vec![("What time is it?".to_string(), false)]);
        for (text, orders) in [("Remind me when I'm back, call Max", 1), ("Remind me when I'm back to call mom, open Discord", 2), ("Remind me when the download is done and open Discord", 2)] {
            assert_eq!(clauses(text).len(), orders, "{text}");
        }
        assert_eq!(clauses("JAI, and then, please"), Vec::new());
    }

    /// "Black and white" names one theme: the sentence is one order with one answer, and a
    /// list that holds the pair is still cut at its other joins.
    /// 2026-12-24: "set an alarm for 7 and put the PC to sleep" put the PC to sleep and set none.
    #[test]
    fn the_orders_beside_the_pcs_power_run_before_it() {
        let tools = |said: &str| before_the_power(said, &idle()).map(|(calls, power)| (calls.iter().map(|call| call.tool).collect::<Vec<_>>(), power));
        for (said, first, power) in [
            ("Set an alarm for 7 and put the PC to sleep", vec!["set_smart_morning_alarm"], "put the PC to sleep"),
            ("Pause the music, close Discord and shut down my PC in ten minutes.", vec!["control_music", "close_application"], "shut down my PC in ten minutes"),
            ("Lock my PC and set a timer for ten minutes", vec!["create_or_update_widget"], "Lock my PC"),
            ("Weck mich um halb sieben und fahr den PC herunter", vec!["set_smart_morning_alarm"], "fahr den PC herunter"),
            ("Lock the PC and wake me at seven", vec!["set_smart_morning_alarm"], "Lock the PC"),
            ("Sperr den PC und weck mich um sieben", vec!["set_smart_morning_alarm"], "Sperr den PC"),
        ] {
            assert_eq!(tools(said), Some((first, power.to_string())), "{said}");
        }
        for said in ["Shut down my PC", "Restart the PC and open Discord", "In ten minutes pause the music and lock the PC", "Pause the music and close Discord", "Tell me about Rust and shut down the PC"] {
            assert_eq!(tools(said), None, "{said}");
        }
    }

    #[test]
    fn black_and_white_is_one_theme_not_two_orders() {
        for said in ["Switch to the black and white theme", "JAI, make the interface black and white", "Nimm das Schwarz und Weiß Theme"] {
            assert_eq!(clauses(said).len(), 1, "{said}: {:?}", clauses(said));
            assert!(plan(said, &idle()).is_none(), "{said}: one order");
            assert_eq!(resolve_one(said, &idle()), Some(("configure_interface".to_string(), json!({"hud_palette": "mono"}))), "{said}");
        }
        // What homework is made of belongs to it ("page 45" alone turned a page, 2026-12-27).
        for said in ["I have maths homework for Monday, page 45", "Add physics homework by Friday, read chapter 4", "Mathehausaufgaben für Montag, Seite 45 und Aufgabe 3", "Note my maths homework, page 45, exercise 3 and 4"] {
            assert_eq!(clauses(said).len(), 1, "{said}: {:?}", clauses(said));
        }
        let homework = clauses("I have maths homework for Monday, page 45, and set a timer for ten minutes");
        assert_eq!(homework.iter().map(|(clause, _)| clause.as_str()).collect::<Vec<_>>(), ["I have maths homework for Monday, page 45", "set a timer for ten minutes"]);
        assert_eq!(clauses("I have maths homework for Monday, read my notifications").len(), 2);
        assert_eq!(clauses("Open the image viewer, page 3").len(), 2);
        let list = clauses("Open the mixer and switch to the black and white theme and then close it");
        assert_eq!(list, vec![("Open the mixer".to_string(), false), ("switch to the black and white theme".to_string(), false), ("close it".to_string(), true)]);
    }

    /// (The music played at once, 2026-12-25.)
    #[test]
    fn a_rule_for_two_orders_is_one_order() {
        for (said, then) in [
            ("Every day at 7 open Discord and play music", "open discord and play music"),
            ("When I start Minecraft, open Discord and play music", "open discord and play music"),
            ("Jeden Tag um 7 öffne Discord und spiel Musik", "öffne discord und spiel musik"),
        ] {
            assert!(plan(said, &idle()).is_none(), "{said}");
            let (tool, args) = crate::phrasings::route(said).unwrap_or_else(|| panic!("{said} not routed"));
            assert_eq!((tool.as_str(), &args["then"]), ("whenever_rule", &json!(then)), "{said}");
        }
        assert!(plan("Pause the music and set an alarm every day at 7", &idle()).is_some_and(|plan| plan.count() == 2));
    }

    #[test]
    fn the_three_command_sentence_resolves_every_clause() {
        let plan = plan("Set theme to Arc Cyan, move the orb to the top right, and open my WebUntis schedule.", &idle()).expect("a compound");
        assert_eq!(plan.privacy, None);
        let tools: Vec<&str> = plan.calls.iter().map(|c| c.tool).collect();
        assert_eq!(plan.calls.len(), 3, "{tools:?}");
        assert!(!tools.iter().any(|t| t.contains("music")), "never the music player: {tools:?}");
        assert_eq!(plan.calls[0].tool, "configure_interface");
        assert_eq!(plan.calls[0].args["hud_palette"], "arc_reactor", "{}", plan.calls[0].args);
        assert!(plan.calls[1].args.to_string().contains("top"), "the orb goes to the top right: {} {}", plan.calls[1].tool, plan.calls[1].args);
        assert!(plan.calls[2].args.to_string().to_lowercase().contains("schedule") || plan.calls[2].tool.contains("schedule"), "{} {}", plan.calls[2].tool, plan.calls[2].args);
        assert_eq!(plan.rest(), "Set theme to Arc Cyan, move the orb to the top right and open my WebUntis schedule");
        // The look, the orb and the schedule view all draw in the HUD: one stage, one lane, in
        // the order they were said.
        assert_eq!(lanes(&plan.calls), vec![vec![vec![0, 1, 2]]]);
        // What touches different things runs side by side: the player beside the HUD.
        let mixed = super::plan("Pause the music, set theme to Arc Cyan and open my system stats", &idle()).expect("a compound");
        let order = lanes(&mixed.calls);
        assert_eq!(order.len(), 1, "one stage: {order:?}");
        assert_eq!(order[0].len(), 2, "two lanes side by side: {order:?}");
        assert!(order[0].contains(&vec![0]) && order[0].contains(&vec![1, 2]), "{order:?}");
    }

    #[test]
    fn german_and_mixed_sentences_plan_the_same_way() {
        let plan = plan("Zeig mir deinen Core und mach das Theme blau", &idle()).expect("a compound");
        assert_eq!(plan.calls.len(), 2);
        assert_eq!(plan.calls[1].tool, "configure_interface", "{}", plan.calls[1].args);
        let plan = super::plan("Pause the music and close the feature lab", &idle()).expect("a compound");
        assert_eq!(plan.calls.len(), 2);
        assert_eq!((plan.calls[0].tool, plan.calls[1].tool), ("control_music", "hud_board"), "{:?}", plan.calls);
    }

    #[test]
    fn then_runs_in_order_and_a_stranger_clause_means_no_compound() {
        let plan = plan("Open the feature lab, then close the feature lab", &idle()).expect("a compound");
        assert_eq!(plan.calls.iter().map(|c| c.stage).collect::<Vec<_>>(), [0, 1]);
        assert_eq!(lanes(&plan.calls).len(), 2, "two stages, one after the other");
        assert_eq!(plan.rest(), "Open the feature lab, then close the feature lab");
        // One command, a list inside one command, small talk: never a compound.
        for text in ["Play rock and roll", "Remind me to buy milk, eggs and bread", "Switch back to JAI and tell me a joke", "What is the weather like today?", "Mute and deafen me in Discord"] {
            assert_eq!(super::plan(text, &idle()), None, "{text}");
        }
        // Two levels for the mixer are two mixer calls on one lane, in the order they were said.
        let mixer = super::plan("Set Sonora to 30 % and Discord to 100 %", &idle()).expect("two mixer calls");
        assert!(mixer.calls.iter().all(|c| c.tool == "control_audio_mixer"), "{:?}", mixer.calls);
        assert_eq!(lanes(&mixer.calls), vec![vec![vec![0, 1]]]);
        // Nothing that needs a yes runs from a list, and a seventh clause is dictation.
        assert_eq!(super::plan("Pause the music and quit JAI", &idle()), None);
        assert_eq!(super::plan("mute, pause, mute, pause, mute, pause, mute", &idle()), None);
        // Opposite switches in one breath are a slip of the tongue, not a plan.
        assert_eq!(super::plan("Stop listening and you can listen again", &idle()), None);
    }

    #[test]
    fn planning_a_sentence_stays_far_inside_the_reflex_budget() {
        let ctx = idle();
        let text = "Set theme to Arc Cyan, move the orb to the top right, and open my WebUntis schedule.";
        let _ = plan(text, &ctx);
        let started = std::time::Instant::now();
        for _ in 0..50 {
            assert!(plan(text, &ctx).is_some());
        }
        let per_plan = started.elapsed().as_secs_f64() * 1000.0 / 50.0;
        assert!(per_plan < 15.0, "planning three commands took {per_plan:.2} ms");
        // An ordinary sentence costs a substring scan.
        let started = std::time::Instant::now();
        for _ in 0..2000 {
            assert_eq!(plan("What time is it?", &ctx), None);
        }
        assert!(started.elapsed().as_secs_f64() * 1000.0 / 2000.0 < 0.05);
    }
}
