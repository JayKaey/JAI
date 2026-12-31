//! Orders that look first how things stand (Sir, 2026-12-26: "I also want to be able to create commands
//! like this"): "toggle mute", "schalte das Licht um", "if I'm unmuted, mute, if I'm muted, unmute",
//! "turn on the lamp unless music is playing". Such a sentence is read into orders and what must hold
//! for each (`choice`). How things stand now picks one, and that is what Sir said from there on
//! (`settled`, asked by `Brain::run_turn`). "Whenever …" is a rule (`kit_notes`) and no such order.

use crate::conditions::{conditions, if_of, If};
use crate::ear::{is_order, words};
use crate::pattern::{re, Regex};
use crate::states::{call_of, readable, window_of};
use crate::tools::ToolContext;
use serde_json::{json, Value};
use std::sync::LazyLock;

/// Orders, and what must hold for each of them.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    cases: Vec<(Vec<If>, String)>,
    otherwise: Option<String>,
}

/// What no "turn on …" switches, by what it may be called: the orders that switch it on and off.
const NAMED: &[(&[&str], [&str; 2])] = &[
    (&["mute", "the mute", "the sound", "sound", "all sound", "all the sound", "the audio", "audio", "the volume", "volume", "ton", "den ton", "der ton", "stumm"], ["mute", "unmute"]),
    (&["me", "my mute", "mich", "call mute", "my call mute"], ["mute me", "unmute me"]),
    (&["discord mute", "my discord mute", "mute in discord", "mute me in discord", "me in discord", "my mute in discord", "my mic in discord"], ["mute me in discord", "unmute me in discord"]),
    (&["deafen", "deafen me", "me deafened", "deaf", "discord deafen", "my deafen", "deafen in discord"], ["deafen me", "undeafen me"]),
    (&["my mic", "my microphone", "the mic", "mic", "the microphone", "microphone", "mein mikro", "mein mikrofon", "mikro", "das mikro", "mikrofon", "das mikrofon"], ["mute my mic", "unmute my mic"]),
    (&["play", "pause", "playback", "play pause", "wiedergabe", "die wiedergabe"], ["resume the music", "pause the music"]),
    (&["fullscreen", "full screen", "the fullscreen", "fullscreen mode", "vollbild", "vollbildmodus"], ["go fullscreen", "exit fullscreen"]),
];

/// The orders that switch a thing of his on and off, where how it stands can be read. A program is
/// shown and minimised, never closed; a window of his own closes.
fn switch(what: &str) -> Option<[String; 2]> {
    static THE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:the|my|der|die|das|den|dem|mein|meine|meinen) "));
    const WAYS: [[&str; 2]; 6] = [["turn on {}", "turn off {}"], ["start {}", "stop {}"], ["open {}", "close {}"], ["show {}", "hide {}"], ["schalte {} ein", "schalte {} aus"], ["{} an", "{} aus"]];
    if let Some((_, [on, off])) = NAMED.iter().find(|(names, _)| names.contains(&what)) {
        return Some([on.to_string(), off.to_string()]);
    }
    if let Some(app) = what.strip_prefix("mute for ").or(what.strip_prefix("mute on ")).or(what.strip_suffix(" mute")) {
        return Some([format!("mute {app}"), format!("unmute {app}")]).filter(|[on, _]| call_of(on).is_some_and(|(tool, args)| readable(tool, &args)));
    }
    let bare = THE.replace(what, "");
    if bare.is_empty() || bare.split(' ').count() > 5 || matches!(bare.as_ref(), "it" | "that" | "this" | "them" | "es" | "music" | "musik") {
        return None;
    }
    let named = [bare.to_string(), format!("the {bare}")];
    WAYS.iter().flat_map(|ways| named.iter().map(move |name| ways.map(|way| way.replace("{}", name)))).find_map(|[on, off]| {
        let (is, not) = (call_of(&on)?, call_of(&off)?);
        // (A program is opened: "turn on the settings" would look for one of that name, "open" knows his own.)
        if is == not || !readable(is.0, &is.1) || is.0 == "open_application" && !on.starts_with("open ") {
            return None;
        }
        let program = not.0 == "close_application" && window_of(is.0, &is.1).is_none();
        Some([on, if program { format!("minimize {bare}") } else { off }])
    })
}

/// How a thing of his stands, as a sentence says it: "I'm muted", "the light isn't on", "das Licht aus
/// ist". (A program that is open is `If::Open`.) `s`: its words, without what leads into it.
pub fn state_of(s: &str) -> Option<If> {
    const NOW: &str = "(?:(?:currently|already|still|right now|just|gerade|noch|schon) )?";
    static MUTED: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(
            r"^(?:(?P<who>i ?(?:am|m|a) |ich bin |bin ich |(?P<what>.+?) (?:is|are|ist|sind)(?P<nt>nt)? )?(?P<not>not |nicht )?{NOW}(?P<un>un)?(?P<state>muted?|deafened|deaf|stumm(?:geschaltet)?|taub)(?P<app> in \w+)?|ich (?P<nicht>nicht )?(?P<bin>stumm(?:geschaltet)?|taub) bin)$"
        ))
    });
    static ON: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(
            r"^(?P<what>.+?) (?:(?:is|are|ist|sind)(?P<nt>nt)? )?(?P<not>not |nicht )?{NOW}(?:(?:turned|switched) )?(?P<state>on|off|enabled|disabled|activated|active|inactive|running|open|opened|closed|visible|shown|showing|hidden|an|aus|ein|eingeschaltet|ausgeschaltet|aktiv|inaktiv|offen|geöffnet|zu|geschlossen)(?: ist| sind)?$"
        ))
    });
    let stands = |what: &str, by: String, yes: bool| Some(If::Stands { what: what.to_string(), line: s.to_string(), by, yes });
    if let Some(c) = MUTED.captures(s) {
        let state = c.name("state").or(c.name("bin"))?.as_str();
        // ("Mute" alone is the order.)
        if state == "mute" && c.name("who").is_none() {
            return None;
        }
        let deaf = matches!(state, "deafened" | "deaf" | "taub");
        let what = c.name("what").map_or("me", |what| what.as_str()).to_string() + c.name("app").map_or("", |app| app.as_str());
        let muted = || match what.as_str() {
            "everything" | "alles" | "the pc" => Some("mute".to_string()),
            what => switch(what).map(|[on, _]| on).filter(|on| on.starts_with("mute")).or_else(|| Some(format!("mute {what}")).filter(|by| call_of(by).is_some_and(|(tool, args)| readable(tool, &args)))),
        };
        let by = if deaf { "deafen me".to_string() } else { muted()? };
        let not = ["nt", "not", "un", "nicht"].iter().filter(|not| c.name(not).is_some()).count() % 2 == 1;
        return stands(&what, by, !not);
    }
    let c = ON.captures(s)?;
    let what = &c["what"];
    let [by, _] = switch(what)?;
    if call_of(&by).is_some_and(|(tool, _)| tool == "open_application") {
        return None;
    }
    let off = matches!(&c["state"], "off" | "disabled" | "inactive" | "closed" | "hidden" | "aus" | "ausgeschaltet" | "inaktiv" | "zu" | "geschlossen");
    let not = c.name("nt").is_some() || c.name("not").is_some();
    // (The sound and the microphone are on while neither is muted; "the mute is on" is said of the mute.)
    let mute = by.starts_with("mute") && !what.contains("mute");
    stands(what, by, !(off ^ not ^ mute))
}

/// "Toggle party lyrics", "turn the light on or off", "schalte den Ton um", "toggle between dark mode and
/// light mode". `s`: its words.
fn toggle(s: &str) -> Option<Choice> {
    static OVER: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:(?:toggle[sd]?|toggel[nt]?|togle|toddle|tuggle|doggle|flip|switch over|invert) (?P<a>.+?)(?: (?:on|off) (?:and |or |slash )?(?:on|off))?",
            r"|(?:turn|switch|schalte?|mache?) (?P<b>.+?) (?:(?:on|off) (?:and|or|slash) (?:on|off)|(?:an|ein|aus) (?:oder|und) (?:an|ein|aus)|um)",
            r"|(?:turn|switch) (?:on|off) (?:and|or|slash) (?:turn |switch )?(?:on|off) (?P<c>.+)",
            r"|(?:start|open|show) (?:and|or|slash) (?:stop|close|hide) (?P<d>.+)",
            r"|(?P<e>.+?) (?:umschalten|toggeln|toggle|(?:an|ein|aus) (?:oder|und) (?:an|ein|aus))",
            r"|(?:mute (?:(?:and|or|slash) )?unmute|unmute (?:(?:and|or|slash) )?mute)(?: (?P<f>.+))?)$"
        ))
    });
    static BETWEEN: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:toggle|switch|alternate|change|flip|schalte?|wechsle?) (?:between|zwischen) (.+?) (?:and|und) (.+?)(?: um| hin und her)?$"));
    // (Its state is asked by the order that switches it on: `states::stands`.)
    let either = |on: String, off: String| Choice { cases: vec![(vec![If::Stands { what: String::new(), line: on.clone(), by: on.clone(), yes: true }], off)], otherwise: Some(on) };
    if let Some(c) = BETWEEN.captures(s) {
        let order = |said: &str| [said.to_string(), format!("turn on {said}")].into_iter().find(|order| call_of(order).is_some_and(|(tool, args)| readable(tool, &args)));
        let (one, other) = (order(&c[1])?, order(&c[2])?);
        return (call_of(&one) != call_of(&other)).then(|| either(one, other));
    }
    let c = OVER.captures(s)?;
    let what = ["a", "b", "c", "d", "e", "f"].iter().find_map(|name| c.name(name)).map_or("mute", |what| what.as_str());
    let [on, off] = switch(what)?;
    Some(either(on, off))
}

/// "Schließ es": an order about what its own condition names.
pub(crate) fn of_itself(order: &str) -> bool {
    static ITSELF: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:schließe?|mache?|öffne|starte|beende) (?:es|ihn|sie)\b"));
    ITSELF.is_match(order)
}

/// Orders, and what must hold for each: "if … (then) …", another "if …" or "otherwise …" after it, or the
/// order first ("mute me if I'm unmuted and unmute me if I'm muted").
fn cases(text: &str) -> Option<Choice> {
    static MARK: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:if|falls|wenn|unless|otherwise|or else|else|sonst|ansonsten|andernfalls)\b"));
    // ("Tell me if …" and "check if …" ask, "whenever …" is a rule, and "something else" is nothing of it.)
    static OTHER: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"(?i)\b(?:whenever|when|(?:every|each) time|as soon as|(?:immer|jedes mal|auch) wenn|sobald|(?:even|as|what) if|(?:tell|show|ask|warn|alert|notify|inform) (?:me|us) if|(?:check|know|see|look|wonder|out|sure|test|ask) if",
            r"|(?:some|any|every|no)(?:thing|one|body|where) else|(?:what|who|where) else|protocols?|commands?|rules?|gestures?|macros?|protokoll|befehl|regel|geste|makro)\b"
        ))
    });
    // An order that holds words of his own: what follows is theirs ("tell Max I'll come if the music is on").
    static WORDS: LazyLock<Regex> = LazyLock::new(|| {
        re(r"(?i)^(?:tell|text|write|message|send|note|remind|remember|type|say|search|google|look up|ask|translate|spell|answer|reply|sag|schreib|schick|notier|erinner|merk|tipp|such|frag|übersetz|antwort)")
    });
    static NOT: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:(?:it|they|that|i|es|sie|er|ich)['’]?\s*(?:is|are|am|s|re|m|ist|sind|bin)?\s*)?(?:not|nicht|isn['’]?t|aren['’]?t)\b[\s,:]*(.+)$"));
    if OTHER.is_match(text) {
        return None;
    }
    let marks: Vec<_> = MARK.find_iter(text).collect();
    let (mut cases, mut otherwise): (Vec<(Vec<If>, String)>, Option<String>) = (Vec::new(), None);
    // (An order that comes before what must hold for it.)
    let mut waits = Some(trimmed(&text[..marks.first()?.start()])).filter(|lead| !lead.is_empty());
    if waits.is_some_and(|lead| WORDS.is_match(lead)) {
        return None;
    }
    for (n, mark) in marks.iter().enumerate() {
        let rest = trimmed(&text[mark.end()..marks.get(n + 1).map_or(text.len(), |next| next.start())]);
        let word = mark.as_str().to_lowercase();
        let (is_if, unless) = (matches!(word.as_str(), "if" | "falls" | "wenn"), word == "unless");
        // ("Otherwise if …")
        if rest.is_empty() && !is_if && !unless && n + 1 < marks.len() {
            continue;
        }
        // ("Close Discord if it's still open": what the order is about.)
        let named = || call_of(waits?)?.1["app_name"].as_str().map(str::to_string);
        let before = cases.first().and_then(|(all, _)| thing(all)).or_else(named);
        // ("Otherwise …", "if not, …", "if it isn't, …": all the rest.)
        let or_else = if is_if && !cases.is_empty() && waits.is_none() { NOT.captures(rest).and_then(|c| ordered(c.get(1)?.as_str(), before.as_deref())) } else { None };
        if or_else.is_some() || !is_if && !unless {
            let order = or_else.or_else(|| ordered(rest, before.as_deref())).or_else(|| flipped(&cases.last()?.1, rest))?;
            if waits.is_some() || cases.is_empty() || otherwise.replace(order).is_some() {
                return None;
            }
            continue;
        }
        if otherwise.is_some() {
            return None;
        }
        let holds = |said: &str| all_of(said, before.as_deref()).and_then(|all| if unless { opposite(all) } else { Some(all) });
        let about = |all: &[If]| thing(all).or_else(|| before.clone());
        if let Some(order) = waits.take() {
            let (all, next) = holds(rest).map(|all| (all, None)).or_else(|| parts(rest).find_map(|(head, tail)| Some((holds(head)?, ordered(tail, None).map(|_| tail)?)).map(|(all, tail)| (all, Some(tail)))))?;
            let order = ordered(order, about(&all).as_deref())?;
            cases.push((all, order));
            waits = next;
        } else {
            cases.push(parts(rest).find_map(|(head, tail)| {
                let all = holds(head)?;
                let order = ordered(tail, about(&all).as_deref())?;
                Some((all, order))
            })?);
        }
    }
    if waits.is_some() {
        return None;
    }
    // ("Wenn Discord startet, …" is a rule as well as this: only what it says of now is this.)
    if cases.len() == 1 && otherwise.is_none() && marks[0].as_str().eq_ignore_ascii_case("wenn") && !of_itself(text) && crate::kit_notes::rule_command(&crate::intents::normalize_phrase(text)).is_some() {
        return None;
    }
    let mut choice = Choice { cases, otherwise };
    choice.whose_mute();
    Some(choice)
}

/// A piece of a sentence without what joined it to the rest.
fn trimmed(said: &str) -> &str {
    static HEAD: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:[\s,;:.!?]|(?:and|but|then|und|aber|dann|please|bitte)\b)+"));
    static TAIL: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)(?:[\s,;:.!?]|\b(?:and|but|only|then|und|aber|nur|dann))+$"));
    let said = HEAD.find(said).map_or(said, |m| &said[m.end()..]);
    TAIL.find(said).map_or(said, |m| &said[..m.start()])
}

/// The two parts of a piece: at a comma or "then" first, else between any two words.
fn parts(said: &str) -> impl Iterator<Item = (&str, &str)> {
    static JOINT: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)[,;:.]\s+|\s+(?:then|dann)\s+"));
    // ("After 8 pm" is one time.)
    static HOUR: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:am|pm|uhr|a\.m|p\.m|o['’]?clock)\b"));
    let joints = JOINT.find_iter(said).map(|m| (&said[..m.start()], &said[m.end()..]));
    joints.chain(said.match_indices(' ').map(|(at, _)| said.split_at(at))).map(|(head, tail)| (trimmed(head), trimmed(tail))).filter(|(head, tail)| !head.is_empty() && !tail.is_empty() && !HOUR.is_match(tail))
}

/// All that must hold, as a piece of the sentence says it; "it" is the `thing` spoken of before.
fn all_of(said: &str, thing: Option<&str>) -> Option<Vec<If>> {
    static IT: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:it|they|es|sie|er)(?:(['’]?s|['’]re)|\b)"));
    let named = thing.zip(IT.captures(said)).map(|(thing, c)| format!("{thing}{}{}", if c.get(1).is_some() { " is" } else { "" }, &said[c[0].len()..]));
    let all: Vec<If> = conditions(named.as_deref().unwrap_or(said))?.iter().filter_map(|line| if_of(line)).collect();
    (!all.is_empty() && !all.iter().any(|one| matches!(one, If::Says(_)))).then_some(all)
}

fn opposite(mut all: Vec<If>) -> Option<Vec<If>> {
    let one = all.pop().filter(|_| all.is_empty())?;
    Some(vec![one.not()?])
}

/// What "it" is beside these conditions.
fn thing(all: &[If]) -> Option<String> {
    all.iter().find_map(|one| match one {
        If::Music(_) => Some("the music".into()),
        If::Open(app, _) => Some(app.clone()),
        If::Stands { what, .. } if what != "me" => Some(what.clone()),
        _ => None,
    })
}

/// An order he can carry out, or several; "it" is what its condition is `about`.
fn ordered(said: &str, about: Option<&str>) -> Option<String> {
    static IT: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:it|them|that|this|es|ihn|sie)\b"));
    static AND: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\s*[,;]\s+(?:(?:and|then|und|dann)\s+)*|\s+(?:and\s+then|and|then|und\s+dann|und|dann)\s+"));
    let said = trimmed(said);
    // ("Say good night" is one here.)
    let one = |order: &str| is_order(order) || crate::light_talk::said_aloud(order).is_some() || crate::system_power::power_meant(order).is_some();
    let known = |order: &str| !order.is_empty() && (one(order) || AND.is_match(order) && AND.split(order).all(one));
    let named = about.filter(|_| IT.is_match(said)).map(|thing| IT.replace(said, regex::NoExpand(thing)).into_owned());
    named.filter(|order| known(order)).or_else(|| known(said).then(|| said.to_string()))
}

/// "… turn it on, otherwise off": the same order the other way.
fn flipped(order: &str, to: &str) -> Option<String> {
    static WAY: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:on|off|an|ein|aus)\b"));
    let other = matches!(to.to_lowercase().as_str(), "on" | "off" | "an" | "ein" | "aus").then(|| WAY.replace(order, to).into_owned())?;
    (other != order && is_order(&other)).then_some(other)
}

impl Choice {
    /// "I'm muted" is said of what the orders beside it switch: "mute" is all the sound, "mute me" the
    /// call, "mute my mic" his ears.
    fn whose_mute(&mut self) {
        let mutes = |order: &String| match call_of(order) {
            Some(("control_audio_mixer", args)) => matches!(args["action"].as_str(), Some("mute_master" | "unmute_master")).then_some("mute"),
            Some(_) => None,
            None => crate::listening_lock::parse(order).map(|_| "mute my mic"),
        };
        let Some(meant) = self.cases.iter().map(|(_, order)| order).chain(&self.otherwise).find_map(mutes) else { return };
        for one in self.cases.iter_mut().flat_map(|(all, _)| all) {
            if let If::Stands { by, .. } = one {
                if by == "mute me" {
                    *by = meant.to_string();
                }
            }
        }
    }
}

/// The orders in a sentence of his that looks first how things stand. None: it is no such sentence.
pub fn choice(text: &str) -> Option<Choice> {
    static MAYBE: LazyLock<Regex> = LazyLock::new(|| {
        re(r"(?i)\b(?:to[gd]+(?:le|el)[sdnt]?|tuggle|flip|invert|over|alternate|between|zwischen|if|falls|wenn|unless|umschalten|um|(?:un)?mute\W+(?:(?:or|and)\W+)?(?:un)?mute|(?:on|off|start|open|show|an|ein|aus)\W+(?:or|and|oder|und)?\W*(?:turn |switch )?(?:on|off|stop|close|hide|an|ein|aus))\b")
    });
    static LEAD: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:(?:hey|ok|okay|please|bitte|jai|jay|j\.a\.i\.|can you|could you|will you|kannst du|könntest du|just|so|well|also)[,.!]?\s+)+"));
    if text.len() > 400 || !MAYBE.is_match(text) {
        return None;
    }
    let text = LEAD.replace(text.trim(), "");
    // ("Be quiet if a game is running" is how he is to be from now on: `modality`.)
    static HIMSELF: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:(?:be|stay|keep|remain) (?:quiet|silent|muted?)|mute (?:yourself|your voice)|(?:don'?t|do not|stop) (?:talk|speak)(?:ing)?|sei (?:leise|still|ruhig))$"));
    let himself = |choice: &Choice| matches!(&choice.cases[..], [(_, order)] if choice.otherwise.is_none() && HIMSELF.is_match(order));
    toggle(words(&text).join(" ").trim_end_matches(" please").trim_end_matches(" bitte")).or_else(|| cases(&text)).filter(|choice| !himself(choice))
}

/// Whether it is one with more than one way to go: a single "if …, …" is what a protocol asks for before
/// its steps (`conditions::protocol_of`).
pub fn several(text: &str) -> bool {
    choice(text).is_some_and(|c| c.cases.len() + usize::from(c.otherwise.is_some()) > 1)
}

/// Such an order as a call: for the routers, and as one of several.
pub fn command(text: &str) -> Option<Value> {
    choice(text).map(|_| json!({ "choose": text }))
}

/// The order that how things stand now picks from a sentence of Sir's; an error, in his words, where none
/// is to be carried out. None: it is no such sentence.
pub async fn settled(ctx: &ToolContext, text: &str) -> Option<Result<String, String>> {
    let choice = choice(text)?;
    let view = crate::room_camera::reading();
    for (all, order) in choice.cases {
        let mut holds = true;
        for one in &all {
            match one.holds(Some(ctx), view).await {
                Ok(is) => holds &= is,
                Err(why) => return Some(Err(why)),
            }
        }
        if holds {
            return Some(Ok(order));
        }
    }
    Some(choice.otherwise.ok_or_else(|| "That isn't so just now, Sir, so I've left it.".into()))
}

/// "Toggle <what he knows no switch of>": said so, where the model would guess at something else.
pub fn unknown(text: &str) -> Option<crate::intents::Intent> {
    // (What only Discord itself can do. The language model said it was done.)
    static DISCORDS: LazyLock<Vec<(Regex, &str)>> = LazyLock::new(|| {
        vec![
            (re(r"(?i)^(?:please )?(?:turn|make|set) (?:\w+|\w+'?s volume|\w+'?s voice) (?:down|quieter|lower)(?: a (?:bit|little))? in (?:the )?(?:discord|call)[.!]?$"), "I can't set one person's volume in Discord, Sir. Shall I turn Discord down?"),
            (re(r"(?i)^(?:please )?(?:turn|make|set) (?:\w+|\w+'?s volume|\w+'?s voice) (?:up|louder|higher)(?: a (?:bit|little))? in (?:the )?(?:discord|call)[.!]?$"), "I can't set one person's volume in Discord, Sir. Shall I turn Discord up?"),
            (re(r"(?i)^(?:please )?(?:(?:start|stop|end) )?(?:shar(?:e|ing)|stream(?:ing)?)(?: my| the)?(?: screen| game)? (?:in|on|to) discord[.!]?$|^(?:please )?stop (?:sharing|streaming) my screen[.!]?$|^go live (?:in|on) discord[.!]?$"), "Discord lets only you start or end a share, Sir."),
            (re(r"(?i)^(?:tell me|let me know|notify me|say so) (?:when|once|if) (?:my friend )?(?:[\p{L}]{3,}|he) (?:comes|is|gets|goes) online[.!]?$"), "I can't see who is online, Sir."),
            (re(r"(?i)^(?:please )?(?:don'?t|do not) (?:pick up|answer)(?: the phone| (?:any |my )?calls?| it)?(?: if (?:someone|anyone|somebody|anybody) (?:calls|rings))?[.!]?$|^geh nicht (?:ans telefon|ran)[.!]?$"), "Only a call from your own number gets through to me, Sir. The others I leave ringing."),
            (re(r"(?i)^(?:please )?(?:invite \w+(?: (?:to|into) .+)?|join (?:my|a) friends?(?:'s)?(?: (?:game|party|call|server))?)[.!]?$"), "An invitation only goes from you, Sir: I can't send or take one."),
            (re(r"(?i)^(?:what (?:game )?(?:are|is) (?:my friends?|\w+) playing|(?:which|who) of my friends (?:is|are) online|are (?:any of )?my friends online|is any(?:one|body) online|who(?:'?s| is) online(?: (?:in|on) discord)?|is \w{3,} online(?: (?:in|on) discord)?|(?:ist \w{3,}|wer ist)(?: gerade| alles| schon)* online)(?: right now| now)?\??$"), "Discord and Steam don't tell me that, Sir."),
            (re(r"(?i)^(?:please )?let me sleep (?:in|longer|late)(?: tomorrow)?[.!]?$|^(?:ich will|ich möchte|lass mich) morgen ausschlafen[.!]?$"), "Shall I turn off your alarm for tomorrow, Sir?"),
            (re(r"(?i)^(?:my|the) game (?:(?:has )?(?:just )?crashed|froze|is frozen)[.!]?$"), "Shall I start the last game again, Sir?"),
            (re(r"(?i)^i (?:can'?t|cannot) find my phone[.!]?$|^i(?:'ve| have)? lost my phone[.!]?$|^ich finde mein handy nicht[.!]?$"), "Shall I ring your phone, Sir?"),
        ]
    });
    if let Some((_, line)) = DISCORDS.iter().find(|(asked, _)| asked.is_match(text.trim())) {
        return Some(crate::intents::Intent::Answer(line.to_string()));
    }
    // ("Discord is not responding": what helps, if he likes.)
    static STUCK: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:my |the )?(?P<app>[\w.' -]{2,30}?) (?:is (?:frozen|stuck|hanging|not (?:responding|reacting))|(?:has )?(?:frozen|crashed|hung up|stopped (?:responding|working))|isn'?t (?:responding|reacting)|keeps (?:freezing|crashing)|hängt(?: sich auf)?|reagiert nicht(?: mehr)?|ist abgestürzt)[.!]?$"));
    if let Some(app) = STUCK.captures(text.trim()).map(|c| c["app"].to_string()).filter(|app| crate::kit_notes::known_app(&app.to_lowercase())) {
        return Some(crate::intents::Intent::Answer(format!("Shall I restart {app}, Sir?")));
    }
    static ONLY: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:(?:please|hey|jai|jay|can you|could you)[, ]+)*(?:toggle|toggeln?) (?P<what>[\w' -]{2,40}?)(?:,? please)?[.!?]*$"));
    let what = ONLY.captures(text.trim()).filter(|_| choice(text).is_none())?["what"].to_lowercase();
    Some(if matches!(what.as_str(), "it" | "that" | "this" | "them" | "something") {
        crate::intents::Intent::Tool { name: crate::missing::TOOL, args: json!({ "question": "Toggle what, Sir?", "orders": ["toggle {}"], "tool": crate::states::TOOL }) }
    } else {
        let what = what.strip_prefix("my ").map_or(what.clone(), |rest| format!("your {rest}"));
        crate::intents::Intent::Answer(format!("I can't tell how {what} stands, Sir, so I've left it."))
    })
}

/// An order about his own ears ("mute my mic") is no turn's to carry out: done here, with his line for it.
pub fn his_ears(order: &str) -> Option<String> {
    let command = if call_of(order).is_some() { None } else { crate::listening_lock::parse(order) }?;
    crate::listening_lock::apply(command);
    Some(crate::listening_lock::reply(command))
}

/// Such an order as one clause of several, or a protocol's step. (Boxed: it is a tool that calls tools.)
pub fn run<'a>(ctx: &'a ToolContext, text: &'a str) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<String, String>> + Send + 'a>> {
    Box::pin(async move {
        if !ctx.caller.is_sir() {
            return Err("That is for Sir to say.".into());
        }
        let order = settled(ctx, text).await.ok_or("I can't make out what you want switched, Sir.")??;
        if let Some(line) = his_ears(&order) {
            return Ok(crate::kit::say(&line, &line));
        }
        // (What needs his yes first, or is several orders, goes the way of what he says.)
        let Some((tool, args)) = call_of(&order).filter(|(tool, args)| crate::ask_first::risk_line(tool, args).is_none()) else {
            let _ = ctx.stark.events.send(crate::stark::StarkEvent::RunMacro { name: "as things stand".into(), steps: vec![order], quiet: true });
            return Ok(crate::kit::say("Very well, Sir.", "Very well, Sir."));
        };
        let done = ctx.execute(tool, &args).await;
        if done.success { Ok(done.output) } else { Err(done.output.trim_start_matches("Error: ").to_string()) }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    type Read = (Vec<(Vec<(String, bool)>, String)>, Option<String>);

    fn read(said: &str) -> Option<Read> {
        let by = |one: &If| match one {
            If::Stands { by, yes, .. } => (by.clone(), *yes),
            other => (other.line(), true),
        };
        choice(said).map(|c| (c.cases.iter().map(|(all, order)| (all.iter().map(by).collect(), order.clone())).collect(), c.otherwise))
    }

    #[test]
    fn a_toggle_is_the_order_things_do_not_stand_by() {
        let mut wrong = Vec::new();
        for (said, on, off) in [
            ("Toggle mute", "mute", "unmute"),
            ("toggle the sound", "mute", "unmute"),
            ("Mute or unmute", "mute", "unmute"),
            ("mute/unmute", "mute", "unmute"),
            ("mute or unmute me", "mute me", "unmute me"),
            ("toggle my mic", "mute my mic", "unmute my mic"),
            ("Jay, toggle deafen", "deafen me", "undeafen me"),
            ("toggle discord mute", "mute me in discord", "unmute me in discord"),
            ("toggle Spotify mute", "mute spotify", "unmute spotify"),
            ("toggle party lyrics", "turn on party lyrics", "turn off party lyrics"),
            ("toddle the party lyrics", "turn on party lyrics", "turn off party lyrics"),
            ("start or stop party lyrics", "turn on party lyrics", "turn off party lyrics"),
            ("Toggle the kitchen light, please.", "turn on kitchen light", "turn off kitchen light"),
            ("turn the kitchen light on or off", "turn on kitchen light", "turn off kitchen light"),
            ("toggle night light", "turn on night light", "turn off night light"),
            ("toggle do not disturb", "turn on do not disturb", "turn off do not disturb"),
            ("toggle dark mode", "turn on dark mode", "turn off dark mode"),
            ("toggle bluetooth", "turn on bluetooth", "turn off bluetooth"),
            ("toggle shuffle", "turn on shuffle", "turn off shuffle"),
            ("toggle focus mode", "turn on focus mode", "turn off focus mode"),
            ("toggle hand control", "turn on hand control", "turn off hand control"),
            ("toggle target practice", "start target practice", "stop target practice"),
            ("toggle the mixer", "open mixer", "close mixer"),
            ("toggle the settings", "open settings", "close settings"),
            ("toggle the protocol window", "open protocol window", "close protocol window"),
            ("toggle the feature lab", "open feature lab", "close feature lab"),
            ("toggle chess", "start chess", "stop chess"),
            ("toggle the console", "open console", "close console"),
            ("toggle the history", "open history", "close history"),
            ("toggle fullscreen", "go fullscreen", "exit fullscreen"),
            ("toggle the shopping list", "open shopping list", "close shopping list"),
            ("toggle the light pen", "turn on light pen", "turn off light pen"),
            ("toggle voice lock", "turn on voice lock", "turn off voice lock"),
            ("toggle the workshop", "open workshop", "close workshop"),
            ("toggle the disk map", "open disk map", "close disk map"),
            ("toggle the calendar", "open calendar", "close calendar"),
            ("toggle Discord", "open discord", "minimize discord"),
            ("toggle play", "resume the music", "pause the music"),
            ("Schalte den Ton um", "mute", "unmute"),
            ("Party Lyrics umschalten", "turn on party lyrics", "turn off party lyrics"),
            ("toggle between dark mode and light mode", "turn on dark mode", "turn on light mode"),
        ] {
            let found = read(said);
            if found != Some((vec![(vec![(on.to_string(), true)], off.to_string())], Some(on.to_string()))) {
                wrong.push(format!("{said}: {found:?}"));
            }
            // The routers know it as one order, and nothing carries it out before he has looked.
            let call = call_of(said);
            if !is_order(said) || !call.as_ref().is_some_and(|(tool, args)| *tool == crate::states::TOOL && !crate::tools::only_looks(tool, args)) {
                wrong.push(format!("{said}: {} {call:?}", is_order(said)));
            }
        }
        for other in ["toggle", "toggle it", "toggle the banana", "Wecke mich um sieben", "stell den Wecker um", "play something else", "turn the volume up", "come over", "between you and me", "turn it on", "what is a toggle"] {
            if let Some(found) = read(other) {
                wrong.push(format!("{other}: {found:?}"));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn a_switch_he_does_not_know_is_no_guess() {
        use crate::intents::Intent;
        assert!(matches!(unknown("toggle everything"), Some(Intent::Answer(line)) if line == "I can't tell how everything stands, Sir, so I've left it."));
        assert!(matches!(unknown("Toggle it, please."), Some(Intent::Tool { name: crate::missing::TOOL, .. })));
        assert!(unknown("toggle mute").is_none() && unknown("what happens if I toggle mute").is_none());
    }

    #[test]
    fn an_order_waits_for_what_must_hold_for_it() {
        let wrong = std::cell::RefCell::new(Vec::new());
        let is = |said: &str, wanted: Option<Read>| {
            let found = read(said);
            if found != wanted {
                wrong.borrow_mut().push(format!("{said}: {found:?}"));
            }
            if wanted.is_some() && (!is_order(said) || crate::reasons::order_alone(said).is_some()) {
                wrong.borrow_mut().push(format!("{said}: {} {:?}", is_order(said), crate::reasons::order_alone(said)));
            }
        };
        let yes = |by: &str| (by.to_string(), true);
        let no = |by: &str| (by.to_string(), false);
        let two = |said: &str, one: ((String, bool), &str), other: ((String, bool), &str)| {
            is(said, Some((vec![(vec![one.0], one.1.into()), (vec![other.0], other.1.into())], None)));
        };
        let either = |said: &str, holds: (String, bool), then: &str, or: Option<&str>| {
            is(said, Some((vec![(vec![holds], then.into())], or.map(str::to_string))));
        };
        // (As the owner typed the first one.)
        two("if iam unmuted mute if i a muted unmute", (no("mute"), "mute"), (yes("mute"), "unmute"));
        two("If I'm unmuted, mute me. If I'm muted, unmute me.", (no("mute me"), "mute me"), (yes("mute me"), "unmute me"));
        two("mute me if I'm unmuted and unmute me if I'm muted", (no("mute me"), "mute me"), (yes("mute me"), "unmute me"));
        either("if I am muted then unmute me otherwise mute me", yes("mute me"), "unmute me", Some("mute me"));
        either("if muted unmute, else mute", yes("mute"), "unmute", Some("mute"));
        either("if the music is playing pause it, if not play it", yes("music is playing"), "pause the music", Some("play the music"));
        either("If the kitchen light is on, turn it off, otherwise turn it on", yes("turn on kitchen light"), "turn the kitchen light off", Some("turn the kitchen light on"));
        either("if party lyrics are open close them otherwise open them", yes("turn on party lyrics"), "close party lyrics", Some("open party lyrics"));
        either("if Discord is open, minimise it, or else open it", yes("Discord is open"), "minimise discord", Some("open discord"));
        either("turn on the kitchen light unless music is playing", yes("no music is playing"), "turn on the kitchen light", None);
        either("if it's after 8 pm turn on the night light", yes("between 20:00 and 24:00"), "turn on the night light", None);
        either("pause the music if I'm in a call", yes("I am in a call"), "pause the music", None);
        either("if it's before 6 am say good night", yes("between 00:00 and 06:00"), "say good night", None);
        either("wenn ich stumm bin, mach mein Mikro an, sonst aus", yes("mute my mic"), "mach mein Mikro an", Some("mach mein Mikro aus"));
        either("Falls das Licht in der Küche an ist, mach es aus", yes("turn on licht in der küche"), "mach das licht in der küche aus", None);
        either("Close Discord if it's still open", yes("Discord is open"), "Close Discord", None);
        either("Start Steam if it isn't running", yes("Steam is closed"), "Start Steam", None);
        either("Open Discord if it's not open yet", yes("Discord is closed"), "Open Discord", None);
        either("Close Steam if it is still running", yes("Steam is open"), "Close Steam", None);
        either("Schließ Steam, wenn es noch läuft", yes("Steam is open"), "Schließ Steam", None);
        either("Falls Discord geschlossen ist, öffne es", yes("Discord is closed"), "öffne discord", None);
        assert_eq!(read("Lock the PC if no game is running"), Some((vec![(vec![yes("no game is running")], "Lock the PC".into())], None)), "the PC's power as well");
        either("Wenn Discord offen ist, schließ es", yes("Discord is open"), "schließ discord", None);
        // Several orders for one case, and several things that must hold.
        is("if the music is playing and dark mode is off, pause the music and turn on dark mode", Some((vec![(vec![yes("music is playing"), no("turn on dark mode")], "pause the music and turn on dark mode".into())], None)));
        for other in [
            "tell me if the music is playing",
            "check if Discord is open",
            "whenever I'm muted, turn on the kitchen light",
            "when I clap twice, toggle the lights",
            "play something else",
            "what if I'm muted",
            "tell Max I'll come if the music is playing",
            "if you like, play some jazz",
            "play some jazz if you like",
            "if Discord opens, mute the music",
            "if it is raining tell me to take an umbrella",
            "remind me to buy milk if the light is on",
            "if I'm muted I feel lonely",
            "make a protocol that mutes me if I'm unmuted",
        ] {
            is(other, None);
        }
        assert!(wrong.borrow().is_empty(), "{:#?}", wrong.borrow());
    }

    /// Two orders that look first are two, one that holds an "and" is one, also as a protocol's step.
    #[test]
    fn it_stays_one_order_wherever_it_is_kept() {
        let said = "mute me if I'm unmuted and unmute me if I'm muted";
        assert!(crate::compound_planner::plan(said, &crate::intent_engine::ReflexContext::live()).is_none());
        // (It is worked out anew each time, never learnt as what it did once.)
        assert!(crate::examples::leans("turn on the lamp if nobody is here") && crate::examples::leans("toggle the banana") && !crate::examples::leans("check if there is any mail"));
        assert_eq!(crate::macros::split_steps("if I'm muted, unmute me, otherwise mute me").len(), 1);
        // (What stops at once is no part of it.)
        for said in ["pause if I'm in a call", "stop the music if I'm in a call", "stop unless music is playing", "mute if music is playing", "pause unless Discord is open"] {
            assert!(choice(said).is_some() && crate::intents::instant_stop(said).is_none(), "{said}");
        }
        for (said, order) in [
            ("when I clap twice, if I'm muted, unmute me, otherwise mute me", "if I'm muted, unmute me, otherwise mute me"),
            ("when I clap twice, mute me if I'm unmuted and unmute me if I'm muted", "mute me if I'm unmuted and unmute me if I'm muted"),
        ] {
            let p = crate::conditions::protocol_of(said).unwrap_or_else(|| panic!("{said}"));
            assert_eq!((p.steps.iter().map(|step| step.words()).collect::<Vec<_>>(), p.next.len()), (vec![order.to_string()], 0), "{said}");
        }
        // A single "if" is what the protocol asks for.
        let p = crate::conditions::protocol_of("when I clap twice, if music is playing, pause the music").unwrap();
        assert_eq!((p.only_if, p.steps.len()), (vec!["music is playing".to_string()], 1));
        // What he keeps as a condition of a protocol is read back the same.
        for line in ["the kitchen light is on", "i am muted", "party lyrics is off", "I am in a call", "I am not in a call"] {
            assert_eq!(if_of(line).map(|one| one.line()).as_deref(), Some(line), "{line}");
        }
        assert_eq!(if_of("the sound is on"), if_of("the sound is on").and_then(If::not).and_then(If::not));
    }
}
