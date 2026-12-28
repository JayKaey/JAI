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

/// The clauses of a sentence and whether each begins a later stage ("…, then …"). One clause:
/// an ordinary command.
pub fn clauses(text: &str) -> Vec<(String, bool)> {
    let lower = text.to_lowercase();
    // (A price and its limit are one order, however he puts it.)
    if !THEN.iter().chain(AND).any(|s| lower.contains(s)) || crate::deal_sniper::order(text).is_some_and(|(tool, _)| tool == crate::deal_sniper::TOOL) {
        return vec![(text.trim().to_string(), false)];
    }
    let pieces = cut(vec![(text.to_string(), false)], THEN, true);
    let pieces = cut(pieces, AND, false);
    let mut out: Vec<(String, bool)> = Vec::new();
    // A stage marker on a clause that turns out to be a courtesy moves to the next real clause.
    let mut carried = false;
    for (piece, staged) in pieces {
        let clause = piece.trim().trim_end_matches(['.', '!', '?', ',', ';']).trim().to_string();
        if is_courtesy(&clause) {
            carried |= staged;
            continue;
        }
        if let Some((last, _)) = out.last_mut().filter(|(last, _)| tells_when(last, &clause) || crate::kit_school::same_homework(last, &clause) || crate::deal_sniper::goes_on(last, &clause)) {
            *last = format!("{last}, {clause}");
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
    let resolved = resolve(said, ctx).or_else(|| crate::intent_engine::phonetic_rescue(said, ctx).and_then(|meant| resolve(meant, ctx)))?;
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

/// The plan for a sentence of two to six commands, or None when it is one command, too long a
/// list, or any clause is not a command on its own.
pub fn plan(text: &str, ctx: &ReflexContext) -> Option<Plan> {
    // One command (the usual case) costs a substring scan and nothing more.
    // (A protocol in one sentence holds orders, and is none to carry out now; "mute and deafen
    // me in Discord" is one button there, and no mute of the PC.)
    // ("I give up, what is it?" is one answer to his riddle, and "every day at 7 open Discord and
    // play music" is one rule: the music played at once, 2026-12-25. All of "type salt and pepper" is typed.
    // Of "mute me if I'm unmuted and unmute me if I'm muted" only one half is carried out: `toggles`.)
    if clauses(text).len() < 2 || crate::intents::restarts(text) || crate::toggles::choice(text).is_some() || crate::conditions::command(text).is_some() || crate::call_mode::command(text).is_some() || crate::light_talk::would_answer(text) || crate::kit_typing::words_to_type(text).is_some() || one_rule(text) {
        return None;
    }
    // JAI's own words spelt right first, as a single command gets them ("close your car").
    let text = crate::typos::normalize_user_input_typos(text.trim());
    let parts = clauses(&text);
    if !(2..=MAX_CLAUSES).contains(&parts.len()) {
        return None;
    }
    resolved(parts, ctx).filter(|plan| plan.count() >= 1)
}

/// "Set an alarm for 7 and put the PC to sleep": the orders to carry out first, and the one for
/// the PC's power, which has a dialogue of its own (`system_power`). None when an order beside
/// it is none he knows.
pub fn before_the_power(text: &str, ctx: &ReflexContext) -> Option<(Vec<Call>, String)> {
    let text = crate::typos::normalize_user_input_typos(text.trim());
    let mut parts = clauses(&text);
    // ("In ten minutes pause the music and lock the PC": the time is said of both.)
    // (Nor is "remind me to save my work and lock the PC" one for now.)
    if !(2..=MAX_CLAUSES).contains(&parts.len()) || crate::later::clause(&text).is_some_and(|found| found.leads) || crate::system_power::only_spoken_of(&text) {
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
        Resolved::Call("open_jai_view" | "hud_board", _) => what.split_whitespace().count() <= 4,
        Resolved::Call("window_management", args) => args["target_window"].is_string(),
        Resolved::Call("move_window_to_monitor", args) => args["app_or_window_name"].as_str().is_some_and(intents::known_app),
        _ => false,
    }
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
    let line = intents::parse(clause).and_then(|intent| crate::brain::told_at_once(&intent)).or_else(|| crate::light_talk::said_aloud(clause))?;
    Some(Resolved::Call(crate::kit_quick::TOOL, json!({ "action": "tell", "line": line })))
}

/// What each clause asks for, or None when one of them is no command on its own.
fn resolved(parts: Vec<(String, bool)>, ctx: &ReflexContext) -> Option<Plan> {
    let mut plan = Plan::default();
    let mut stage = 0;
    // A panel opened by a clause is up for the clauses after it: "open the Earth and zoom into
    // New York" (Sir, 2026-12-03; "zoom into New York" means the Earth only while it is up).
    let (mut up, mut opened) = (intents::PanelsUp::now(), false);
    let mut verb = String::new();
    for (mut clause, begins_stage) in parts {
        if begins_stage && !plan.calls.is_empty() {
            stage += 1;
        }
        let video = plan.calls.last().filter(|c| c.tool == crate::youtube::TOOL)
            .and_then(|_| crate::youtube::control(&intents::normalize_phrase(&clause)));
        let found = match (opened.then(|| intents::panel_command(&clause, up)).flatten(), video) {
            (Some(args), _) => Resolved::Call("open_jai_view", args),
            (_, Some(args)) => Resolved::Call(crate::youtube::TOOL, args),
            // "Then stop it" after "let the music run for 15 minutes" says how that ends.
            _ if ends_by_itself(plan.calls.last()) && only_stops(&clause, ctx) => continue,
            _ => match resolve(&clause, ctx) {
                Some(found) => found,
                None => {
                    // ("The browser on the left monitor and Discord on the right one": the right monitor.)
                    static ONE: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| crate::pattern::re(r"(?i)\b((?:on|to|onto|auf) (?:the|my|den|dem) [a-zäöü]+)(?: one)?[.!]?$"));
                    let monitor = plan.calls.last().is_some_and(|last| last.tool == "move_window_to_monitor");
                    let said = if monitor { ONE.replace(&clause, "$1 monitor") } else { clause.as_str().into() };
                    let with_verb = format!("{verb} {said}");
                    match resolve(&with_verb, ctx).filter(|found| carried(&verb, &with_verb, found)) {
                        Some(found) => {
                            clause = with_verb;
                            found
                        }
                        None => told(&clause)?,
                    }
                }
            },
        };
        if let Some(first) = clause.split_whitespace().map(str::to_lowercase).find(|word| CARRIED.contains(&word.as_str())) {
            verb = first;
        }
        match found {
            // The same switch twice in one sentence is one switch; opposite ones are a slip.
            Resolved::Privacy(cmd) if plan.privacy.is_none_or(|known| known == cmd) => plan.privacy = Some(cmd),
            Resolved::Privacy(_) => return None,
            Resolved::Call(tool, _) if needs_confirmation(tool) => return None,
            // ("I hate this song, skip it": one song is skipped.)
            Resolved::Call(tool, args) if matches!(tool, "control_music" | "open_jai_view") && plan.calls.last().is_some_and(|last| last.tool == tool && last.args == args) => {}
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
    Some(plan)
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
    use super::*;

    fn idle() -> ReflexContext {
        ReflexContext::default()
    }

    #[test]
    fn a_verb_holds_for_what_comes_after_the_and() {
        let calls = |said: &str| plan(said, &idle()).map(|p| p.calls.iter().map(|c| format!("{} {}", c.args["action"].as_str().unwrap_or(c.tool), c.args["app_name"].as_str().or(c.args["target_window"].as_str()).unwrap_or(""))).collect::<Vec<_>>());
        for (said, wanted) in [
            ("open discord and spotify", ["open_application discord", "open_application spotify"]),
            ("close steam and discord", ["close_application steam", "close_application discord"]),
            ("put discord on the left and firefox on the right", ["snap_left discord", "snap_right firefox"]),
            ("snap discord to the left and steam to the right", ["snap_left discord", "snap_right steam"]),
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
        assert_eq!(views("zoom into New York and pause the music"), None, "no Earth up: not the Earth's");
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
