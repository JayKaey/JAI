//! What his protocols ask for besides what sets them off (Sir, 2026-12-11: "double claping plays
//! music and another protocol for when I double clap and say something"): words said right after
//! it, music, a game or a program, the time of day, the day. Of the protocols one thing sets off,
//! those run whose conditions hold, and the ones that ask for most take the place of the others
//! (`due`). And a protocol in one sentence (`protocol_of`), typed in the protocol window or said
//! aloud: "when I clap twice and say party time, play my party playlist".

use crate::ear::is_order;
use crate::kit_notes::{capitalised, is_read_out, is_tell_me, when_of, When};
use crate::protocols::{Protocol, ProtocolStore, Step};
use chrono::{Datelike, Timelike};
use crate::pattern::{re, Regex};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

// ------------------------------------------------------------------------- conditions ----

/// A condition, as its words say it (`if_of`).
#[derive(Debug, Clone, PartialEq)]
pub enum If {
    /// He says this right after what set the protocol off.
    Says(String),
    /// Music plays, or none does.
    Music(bool),
    /// A game runs, or none does.
    Game(bool),
    /// A program is open, or closed.
    Open(String, bool),
    /// From one minute of the day to another (past midnight too).
    Between(u32, u32),
    /// At the weekend, or on a weekday.
    Weekend(bool),
    Headset(bool),
    Standing(bool),
    /// In a voice call, or in none.
    Call(bool),
    /// Something of his that is switched ("the light is on", "I'm muted"), as he said it: it stands
    /// as the order `by` would have it, or not (`toggles::state_of`).
    Stands { what: String, line: String, by: String, yes: bool },
}

/// The minute of the day in "18 30", "6 pm".
fn clock(said: &str) -> Option<u32> {
    static CLOCK: LazyLock<Regex> = LazyLock::new(|| re(r"^(\d{1,2})(?: (\d{2}))? ?(am|pm)?"));
    let c = CLOCK.captures(said)?;
    let (mut h, m): (u32, u32) = (c[1].parse().ok()?, c.get(2).map_or(Some(0), |m| m.as_str().parse().ok())?);
    match c.get(3).map(|half| half.as_str()) {
        Some("pm") if h < 12 => h += 12,
        Some("am") if h == 12 => h = 0,
        _ => {}
    }
    (m < 60 && h * 60 + m <= 24 * 60).then_some(h * 60 + m)
}

/// The condition in a line: "I say party time", "no music is playing", "Discord is open",
/// "between 18:00 and 23:00", "on weekdays".
pub fn if_of(line: &str) -> Option<If> {
    const AT: &str = r"(\d{1,2}(?: \d{2})?(?: ?(?:am|pm))?)(?: uhr)?";
    static LEAD: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:and|but|only|also|if|when|while|then|its|it is|und|aber|nur|wenn|während|dann|es ist) )+"));
    static SAYS: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:i |ich )?(?:then |dann )?(?:say|sage) (.+)$"));
    static MUSIC: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:the |my |die )?musi[ck] (?:is )?(?:playing|plays|on|läuft|spielt)$"));
    static NO_MUSIC: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:no |keine |the |my |die )?musi[ck] (?:is )?(?:not |isnt |nicht )(?:playing|on|läuft|spielt)$|^(?:no|keine) musi[ck] (?:is )?(?:playing|plays|on|läuft|spielt)$|^(?:the |my |die )?musi[ck] (?:is |ist )?(?:off|paused|stopped|aus)$|^nothing (?:is )?(?:playing|plays)$")
    });
    static GAME: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:a|any|ein) (?:game|spiel) (?:is )?(?:running|runs|open|on|läuft)$|^(?:im |i am )(?:gaming|playing(?: a game)?|in a game)$|^i play(?: a game)?$|^ich spiele$"));
    static NO_GAME: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:no|kein) (?:game|spiel) (?:is )?(?:running|runs|open|on|läuft)$|^(?:im |i am )not (?:gaming|playing(?: a game)?|in a game)$"));
    static BETWEEN: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^(?:between |from |zwischen |von )?{AT} (?:and|to|until|till|und|bis) {AT}$")));
    static AFTER: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^(after|before|nach|vor) {AT}$")));
    static WEEKDAY: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:on |a )?(?:weekdays?|work ?days?|school ?days?)$|^unter der woche$|^werktags$"));
    static WEEKEND: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:at |on |am )?(?:the |a )?(?:weekends?|wochenende)$"));
    static OPEN: LazyLock<Regex> = LazyLock::new(|| re(r"^(.+?) (?:is |ist )?(?:still |already |noch |schon |gerade )?(not |isnt |nicht )?(?:mehr |already )?(?:open|running|offen|läuft)(?: (?:ist|yet|already|anymore|now))?$"));
    static CLOSED: LazyLock<Regex> = LazyLock::new(|| re(r"^(.+?) (?:is |ist )?(?:still |already |noch |schon )?(?:closed|geschlossen)(?: ist)?$"));
    static CALL: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:im|i am) (not )?(?:in|on) (?:a|any|the|my) (?:\w+ )?call$|^ich (nicht )?(?:im|in einem) (?:\w+ ?)?(?:call|anruf|gespräch) bin$"));
    let said = crate::ear::words(line).join(" ");
    let s = LEAD.replace(&said, "");
    match s.as_ref() {
        "my headset is on" | "i have my headset on" | "i am wearing my headset" | "im wearing my headset" | "ich mein headset trage" => return Some(If::Headset(true)),
        "my headset is off" | "i have my headset off" | "i am not wearing my headset" | "im not wearing my headset" | "ich kein headset trage" => return Some(If::Headset(false)),
        "i am standing" | "im standing" | "ich stehe" => return Some(If::Standing(true)),
        "i am sitting" | "im sitting" | "i am seated" | "ich sitze" => return Some(If::Standing(false)),
        _ => {}
    }
    if let Some(c) = SAYS.captures(&s) {
        return Some(If::Says(c[1].to_string()));
    }
    for (found, what) in [(&*NO_MUSIC, If::Music(false)), (&*MUSIC, If::Music(true)), (&*NO_GAME, If::Game(false)), (&*GAME, If::Game(true)), (&*WEEKDAY, If::Weekend(false)), (&*WEEKEND, If::Weekend(true))] {
        if found.is_match(&s) {
            return Some(what);
        }
    }
    if let Some(c) = BETWEEN.captures(&s) {
        return Some(If::Between(clock(&c[1])?, clock(&c[2])?));
    }
    if let Some(c) = AFTER.captures(&s) {
        let at = clock(&c[2])?;
        return Some(if matches!(&c[1], "after" | "nach") { If::Between(at, 24 * 60) } else { If::Between(0, at) });
    }
    if let Some(c) = CALL.captures(&s) {
        return Some(If::Call(c.get(1).or(c.get(2)).is_none()));
    }
    if let Some(state) = crate::toggles::state_of(&s) {
        return Some(state);
    }
    let program = |app: &str| app.split(' ').count() <= 3 && !matches!(app, "it" | "its" | "this" | "that" | "i" | "es" | "er" | "sie" | "das");
    if let Some(c) = OPEN.captures(&s).filter(|c| program(&c[1])) {
        return Some(If::Open(c[1].to_string(), c.get(2).is_none()));
    }
    CLOSED.captures(&s).filter(|c| program(&c[1])).map(|c| If::Open(c[1].to_string(), false))
}

impl If {
    /// Its words, as they are kept and shown.
    pub fn line(&self) -> String {
        let at = |m: &u32| format!("{:02}:{:02}", m / 60, m % 60);
        match self {
            If::Says(words) => format!("I say \"{words}\""),
            If::Music(true) => "music is playing".into(),
            If::Music(false) => "no music is playing".into(),
            If::Game(true) => "a game is running".into(),
            If::Game(false) => "no game is running".into(),
            If::Open(app, open) => format!("{} is {}", capitalised(app), if *open { "open" } else { "closed" }),
            If::Between(from, to) => format!("between {} and {}", at(from), at(to)),
            If::Weekend(true) => "at the weekend".into(),
            If::Weekend(false) => "on weekdays".into(),
            If::Headset(on) => format!("my headset is {}", if *on { "on" } else { "off" }),
            If::Standing(up) => format!("I am {}", if *up { "standing" } else { "sitting" }),
            If::Call(on) => format!("I am {}in a call", if *on { "" } else { "not " }),
            If::Stands { line, .. } => line.clone(),
        }
    }

    /// The other way round ("unless"). None: his words have none.
    pub fn not(self) -> Option<If> {
        Some(match self {
            If::Says(_) => return None,
            If::Music(on) => If::Music(!on),
            If::Game(on) => If::Game(!on),
            If::Open(app, open) => If::Open(app, !open),
            If::Between(from, to) => If::Between(to, from),
            If::Weekend(yes) => If::Weekend(!yes),
            If::Headset(on) => If::Headset(!on),
            If::Standing(up) => If::Standing(!up),
            If::Call(on) => If::Call(!on),
            If::Stands { what, line, by, yes } => If::Stands { what, line, by, yes: !yes },
        })
    }

    /// Whether it holds now (his words are waited for: `due`). `ctx`: what reads how things stand.
    pub(crate) async fn holds(&self, ctx: Option<&crate::tools::ToolContext>, view: crate::room_camera::Reading) -> Result<bool, String> {
        let now = chrono::Local::now();
        Ok(match self {
            If::Says(_) => true,
            If::Music(on) => crate::music::is_playing().await == *on,
            If::Game(on) => crate::vram_guard::game_now().is_some() == *on,
            If::Open(app, open) => (crate::own_windows::open(app) || crate::apps::is_running(app).await) == *open,
            If::Between(from, to) => within(now.hour() * 60 + now.minute(), *from, *to),
            If::Weekend(yes) => (now.weekday().num_days_from_monday() >= 5) == *yes,
            If::Headset(on) => view.wearing == Some(*on),
            If::Standing(up) => view.standing == Some(*up),
            If::Call(on) => crate::call_mode::in_call() == *on,
            If::Stands { by, yes, .. } => crate::states::stands(ctx.ok_or("I can't tell how that stands, Sir.")?, by).await? == *yes,
        })
    }
}

fn within(now: u32, from: u32, to: u32) -> bool {
    if from <= to { (from..to).contains(&now) } else { now >= from || now < to }
}

/// What he may say for a protocol that waits for words (any of them; none: it waits for none).
fn words_for(p: &Protocol) -> Vec<String> {
    p.only_if.iter().filter_map(|line| if let Some(If::Says(words)) = if_of(line) { Some(words) } else { None }).collect()
}

/// Whether a protocol waits for words of his after what sets it off.
pub fn waits_for_words(p: &Protocol) -> bool {
    !words_for(p).is_empty()
}

/// Of the protocols whose conditions hold, the ones that run once it is known what he `said`
/// after it: those that ask for most.
fn chosen(ready: Vec<Protocol>, said: Option<&str>) -> Vec<Protocol> {
    let mut run: Vec<Protocol> = ready
        .into_iter()
        .filter(|p| match (words_for(p), said) {
            (words, None) => words.is_empty(),
            (words, Some(said)) => words.iter().any(|w| w == said),
        })
        .collect();
    let most = run.iter().map(|p| p.only_if.len()).max().unwrap_or(0);
    run.retain(|p| p.only_if.len() == most);
    run
}

/// Of what one thing sets off (his rules' orders, his protocols) what runs now. A rule asks for
/// nothing, so a protocol that asks for something takes its place. Where one waits for words of
/// his, he has a moment to say them.
pub async fn due(ctx: Option<&crate::tools::ToolContext>, rules: Vec<String>, protocols: Vec<Protocol>, view: crate::room_camera::Reading) -> (Vec<String>, Vec<Protocol>) {
    let since = Instant::now();
    let mut ready = Vec::new();
    for p in protocols {
        let mut holds = true;
        for line in &p.only_if {
            holds = holds && match if_of(line) {
                Some(condition) => condition.holds(ctx, view).await.unwrap_or(false),
                None => false,
            };
        }
        if holds {
            ready.push(p);
        }
    }
    let words: Vec<String> = ready.iter().flat_map(words_for).collect();
    let said = if words.is_empty() { None } else { words_after(words, since).await };
    let run = chosen(ready, said.as_deref());
    (if run.iter().any(|p| !p.only_if.is_empty()) { Vec::new() } else { rules }, run)
}

// ---------------------------------------------------------------- the words after a sound ----

/// How long he has to begin, how soon what he said is with the transcriber once he is silent,
/// and the longest all of it may take.
const BEGINS: Duration = Duration::from_secs(2);
const HANDED_ON: Duration = Duration::from_millis(500);
const LONGEST: Duration = Duration::from_secs(10);

// shortcut: one start at a time waits for words; keep a list if two ever overlap.
struct Waiting {
    words: Vec<String>,
    since: Instant,
    tell: tokio::sync::oneshot::Sender<Option<String>>,
}

static WAITING: Mutex<Option<Waiting>> = Mutex::new(None);
static SPOKE: Mutex<Option<Instant>> = Mutex::new(None);

/// Someone is speaking just now (`ears`, while it lasts).
pub fn speaking() {
    *lock(&SPOKE) = Some(Instant::now());
}

/// The one of `words` he says after `since`; None when he says something else, or nothing.
async fn words_after(words: Vec<String>, since: Instant) -> Option<String> {
    let (tell, mut told) = tokio::sync::oneshot::channel();
    *lock(&WAITING) = Some(Waiting { words, since, tell });
    loop {
        if let Ok(said) = tokio::time::timeout(Duration::from_millis(100), &mut told).await {
            // (An error: the next clap has taken this one's place.)
            return said.ok().flatten();
        }
        let quiet = lock(&SPOKE).map_or(Duration::MAX, |at| at.elapsed());
        let silent = quiet > HANDED_ON && crate::app::STT_PENDING.load(Ordering::Acquire) == 0;
        if since.elapsed() > LONGEST || (since.elapsed() > BEGINS && silent) {
            lock(&WAITING).take();
            return None;
        }
    }
}

/// Whether a protocol waits for words of his right now.
pub fn waits() -> bool {
    lock(&WAITING).is_some()
}

/// A sentence in his voice, spoken until `ended`: whether it is what a protocol waits for (then
/// it is no order of its own).
pub fn said_next(text: &str, ended: Instant) -> bool {
    let mut waiting = lock(&WAITING);
    // (Words from before the clap are not the words after it.)
    if waiting.as_ref().is_none_or(|w| w.since > ended) {
        return false;
    }
    let Some(w) = waiting.take() else { return false };
    let said = w.words.iter().filter_map(|wanted| Some((fit(wanted, text)?, wanted))).max_by(|a, b| a.0.total_cmp(&b.0));
    let hit = said.is_some();
    let _ = w.tell.send(said.map(|(_, wanted)| wanted.clone()));
    hit
}

/// How well what he said fits the words waited for: it holds them (the more of them the better),
/// it is nearly them, or they are "something", which is anything. None: not at all.
fn fit(wanted: &str, said: &str) -> Option<f64> {
    let (wanted, said) = (crate::ear::words(wanted).join(" "), crate::ear::words(said).join(" "));
    if said.is_empty() || wanted.is_empty() {
        return None;
    }
    if matches!(wanted.as_str(), "something" | "anything" | "irgendwas") {
        return Some(0.0);
    }
    if format!(" {said} ").contains(&format!(" {wanted} ")) {
        return Some(1.0 + wanted.len() as f64);
    }
    // (Close enough for "party dime", not for "lights off" where "lights on" is meant.)
    Some(strsim::jaro_winkler(&said, &wanted)).filter(|near| *near >= 0.95)
}

// ------------------------------------------------------------- a protocol in one sentence ----

/// "And", "while", "only if" between conditions.
static JOINT: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\s+(?:and|but|while|if|when|only|then|und|aber|während|wenn|nur|dann)(?:\s+(?:and|then|only|also|if|when|while|dann|nur|wenn))*\s+"));
/// What a sentence opens with that a start does without.
static OPENS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:(?:hey\s+)?ja[iy][,.!]?\s+)?(?:please\s+)?(?:whenever|every\s+time|each\s+time|when|as\s+soon\s+as|if|immer\s+wenn|jedes\s+mal\s+wenn|sobald|wenn|falls)\s+"));
/// "Toggle between A and B (when …)".
static TOGGLES: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:(?:hey\s+)?ja[iy][,.!]?\s+)?(?:toggle|switch|alternate)\s+between\s+(.+?)\s+and\s+(.+?)(?:\s+(?:whenever|when|every\s+time|each\s+time)\s+(.+))?$"));
/// What a toggle does the second time follows.
static AGAIN: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i)^(?:(?:the\s+|das\s+|beim\s+)?(?:next|second|other|nächste|nächsten|zweite)\s+(?:time|one|mal)|when\s+i\s+(?:do\s+(?:it|that)|\w+(?:\s+(?:twice|my\s+fingers))?)\s+again|otherwise|sonst)\b[\s:]*")
});

/// Conditions joined by "and".
pub(crate) fn conditions(words: &str) -> Option<Vec<String>> {
    let split = JOINT.find_iter(words).find_map(|m| Some([conditions(&words[..m.start()])?, conditions(&words[m.end()..])?].concat()));
    split.or_else(|| if_of(words).map(|c| vec![c.line()]))
}

/// The places between two words.
fn gaps(words: &str) -> impl Iterator<Item = (&str, &str)> {
    words.match_indices(' ').map(|(at, _)| (&words[..at], words[at..].trim()))
}

/// What sets a protocol off, and what else it asks for ("I clap twice and say party time"), or
/// the phrase he says for it ("I say party time").
fn start(words: &str) -> Option<Protocol> {
    let found = gaps(words).find_map(|(head, tail)| Some((when_of(head)?, conditions(tail)?))).or_else(|| Some((when_of(words)?, Vec::new())));
    match found {
        Some((when, only_if)) => Some(Protocol { when: vec![when.line()], only_if, ..Protocol::default() }),
        None => match if_of(words)? {
            If::Says(phrase) => Some(Protocol { trigger_phrases: vec![phrase], ..Protocol::default() }),
            _ => None,
        },
    }
}

/// An order as it can be a step.
fn known(order: &str) -> bool {
    is_tell_me(order) || is_read_out(order) || is_order(order) || crate::system_power::power_meant(order).is_some()
}

/// The steps in a piece of the sentence: orders joined by "and" are one each.
fn steps(piece: &str) -> Vec<Step> {
    static AND: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\s+(?:and\s+then|and|then|und\s+dann|und|dann)\s+"));
    let parts: Vec<&str> = AND.split(piece).collect();
    // ("Mute me if I'm unmuted and unmute me if I'm muted" is one order.)
    let whole = parts.len() == 1 || crate::toggles::choice(piece).is_some() || !parts.iter().all(|part| known(part));
    (if whole { vec![piece] } else { parts }).into_iter().filter_map(Step::of_line).collect()
}

/// A protocol in one sentence (without its name): what sets it off, its conditions, its orders
/// and what it does the next time, between commas. Without a comma the orders begin with the
/// first words he knows for one.
pub fn protocol_of(said: &str) -> Option<Protocol> {
    static PIECES: LazyLock<Regex> = LazyLock::new(|| re(r"[,;]\s*|[.!]\s+"));
    static JOINS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:(?:and|but|und|aber)\s+)?(?:(?:then|dann)\s+)?"));
    static AND: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:and|but|und|aber|only|if|while|nur)\s"));
    static AT_THE_END: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\s+(?:but\s+)?(?:only\s+(?:if|when|while)|nur\s+wenn)\s+"));
    let said = said.trim().trim_end_matches(['.', '!', ' ']);
    if let Some((c, words)) = TOGGLES.captures(said).and_then(|c| c.get(3).map(|words| (c, words.as_str()))) {
        return Some(Protocol { steps: steps(&c[1]), next: steps(&c[2]), ..start(words)? });
    }
    let said = OPENS.replace(said, "");
    let mut pieces: Vec<&str> = PIECES.split(&said).map(str::trim).filter(|p| !p.is_empty()).collect();
    if pieces.is_empty() {
        return None;
    }
    let first = pieces.remove(0);
    // ("…, if I'm muted, unmute, otherwise mute": one order that looks how things stand.)
    if let Some((_, order)) = said.split_once(first).map(|(lead, rest)| (lead, rest.trim_start_matches([',', ';', ' ']))).filter(|(_, rest)| crate::toggles::several(rest)) {
        pieces = vec![order];
    }
    let alone = pieces.first().is_none_or(|next| AGAIN.is_match(&JOINS.replace(next, "")));
    let ordered = || gaps(first).filter(|(_, tail)| !AND.is_match(tail)).find_map(|(head, tail)| start(head).filter(|_| known(tail)).map(|found| (found, tail)));
    let mut p = match alone.then(ordered).flatten() {
        Some((found, order)) => {
            pieces.insert(0, order);
            found
        }
        None => start(first)?,
    };
    let mut again = false;
    for whole in pieces {
        let bare = JOINS.replace(whole, "");
        let mut piece = bare.trim();
        // ("…, and say party time, …", "…, only if no music is playing, …": before its orders.)
        if p.steps.is_empty() && AND.is_match(whole) {
            if let Some(more) = conditions(whole) {
                p.only_if.extend(more);
                continue;
            }
        }
        if let Some(m) = AGAIN.find(piece) {
            again = true;
            piece = piece[m.end()..].trim();
        }
        if let Some((order, more)) = AT_THE_END.find(piece).and_then(|m| Some((&piece[..m.start()], conditions(&piece[m.end()..])?))) {
            p.only_if.extend(more);
            piece = order;
        }
        match TOGGLES.captures(piece).filter(|c| !known(piece) && known(&c[1]) && known(&c[2])) {
            Some(c) => {
                p.steps.extend(steps(&c[1]));
                p.next.extend(steps(&c[2]));
            }
            None if again => p.next.extend(steps(piece)),
            None => p.steps.extend(steps(piece)),
        }
    }
    (!p.steps.is_empty()).then_some(p)
}

/// A spoken or typed sentence only a protocol can keep (a condition, a toggle, a phrase he says for
/// it; any other "when …, …" is a rule): what `manage_stark_protocol` makes of it.
pub fn command(original: &str) -> Option<Value> {
    // (Asked first: the orders in it are read by the same parsers, which ask this again.)
    if !OPENS.is_match(original) && !TOGGLES.is_match(original) {
        return None;
    }
    let p = protocol_of(original)?;
    let orders = p.steps.iter().chain(&p.next).all(|step| known(&step.words()));
    (orders && !(p.only_if.is_empty() && p.next.is_empty() && p.trigger_phrases.is_empty())).then(|| json!({ "action": "create", "sentence": original }))
}

/// A name for a protocol he gave none: the words said for it, else what sets it off, else what it
/// does.
pub fn name_for(p: &Protocol, store: &ProtocolStore) -> String {
    let starts = p.when.first().map(|line| match when_of(line) {
        Some(When::Hears(sound)) => ["a ", "an ", "the "].iter().find_map(|the| sound.name().strip_prefix(the)).unwrap_or(sound.name()).to_string(),
        _ => line.clone(),
    });
    let named = words_for(p).into_iter().next().or_else(|| p.trigger_phrases.first().cloned()).or(starts).or_else(|| p.steps.first().map(Step::words)).unwrap_or_default();
    let name = crate::ear::words(&named).into_iter().take(5).collect::<Vec<_>>().join(" ");
    (1..).map(|n| if n == 1 { name.clone() } else { format!("{name} {n}") }).find(|name| store.get(name).is_none()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_protocol_may_end_with_the_pcs_power() {
        for said in ["If I say good night, lock the PC", "When I say good night, pause the music and shut down the PC"] {
            let p = protocol_of(said).unwrap_or_else(|| panic!("{said}"));
            assert_eq!((p.trigger_phrases.as_slice(), command(said).is_some()), (&["good night".to_string()][..], true), "{said}");
            assert_eq!(crate::system_power::power_request(said), None, "{said}");
        }
    }

    /// Every condition in his words, and as it is kept: read back the same.
    #[test]
    fn a_condition_is_read_in_his_words() {
        let open = |app: &str, yes: bool| If::Open(app.into(), yes);
        for (line, condition) in [
            ("I say \"Party time\"", If::Says("party time".into())),
            ("and say party time", If::Says("party time".into())),
            ("ich sage feierabend", If::Says("feierabend".into())),
            ("music is playing", If::Music(true)),
            ("only if no music is playing", If::Music(false)),
            ("the music isn't playing", If::Music(false)),
            ("keine Musik läuft", If::Music(false)),
            ("while a game is running", If::Game(true)),
            ("I'm not gaming", If::Game(false)),
            ("Discord is open", open("discord", true)),
            ("Discord isn't running", open("discord", false)),
            ("Visual Studio Code is closed", open("visual studio code", false)),
            ("between 18:00 and 23:30", If::Between(18 * 60, 23 * 60 + 30)),
            ("from 10 pm to 6 am", If::Between(22 * 60, 6 * 60)),
            ("it's after 18:00", If::Between(18 * 60, 24 * 60)),
            ("before 8 am", If::Between(0, 8 * 60)),
            ("on weekdays", If::Weekend(false)),
            ("at the weekend", If::Weekend(true)),
        ] {
            assert_eq!(if_of(line), Some(condition.clone()), "{line}");
            assert_eq!(if_of(&condition.line()), Some(condition), "{line}: as it is kept");
        }
        for line in ["", "music", "I feel like it", "between 25:00 and 99:00", "it is open"] {
            assert_eq!(if_of(line), None, "{line}");
        }
        assert!(within(60, 22 * 60, 6 * 60) && within(23 * 60, 22 * 60, 6 * 60) && !within(12 * 60, 22 * 60, 6 * 60), "past midnight");
        assert!(within(18 * 60, 18 * 60, 24 * 60) && !within(17 * 60 + 59, 18 * 60, 24 * 60));
    }

    /// A clap alone plays music, a clap and "party time" does something else, and while a game
    /// runs a third one does: the one that asks for more, never two at once.
    #[test]
    fn the_protocol_that_asks_for_more_runs_instead() {
        let p = |name: &str, only_if: &[&str]| Protocol { name: name.into(), only_if: only_if.iter().map(|s| s.to_string()).collect(), ..Protocol::default() };
        let names = |run: Vec<Protocol>| run.into_iter().map(|p| p.name).collect::<Vec<_>>();
        let (plain, said, other) = (p("plain", &[]), p("said", &["I say party time"]), p("other", &["I say good night"]));
        assert_eq!(names(chosen(vec![plain.clone(), said.clone(), other.clone()], None)), ["plain"]);
        assert_eq!(names(chosen(vec![plain.clone(), said.clone(), other.clone()], Some("party time"))), ["said"]);
        assert_eq!(names(chosen(vec![said.clone()], None)), Vec::<String>::new(), "it waits for its words");
        let game = p("game", &["a game is running"]);
        assert_eq!(names(chosen(vec![plain.clone(), game], None)), ["game"]);
        assert_eq!(names(chosen(vec![plain.clone(), p("too", &[])], None)), ["plain", "too"], "two that ask for nothing run together, as ever");
        assert!(waits_for_words(&said) && !waits_for_words(&plain));
        for (wanted, heard, yes) in [("party time", "Party time!", true), ("party time", "Jay, party time please.", true), ("party time", "Party dime.", true), ("party time", "What is the time?", false), ("lights on", "Lights off.", false), ("something", "Anything at all.", true), ("music", "", false)] {
            assert_eq!(fit(wanted, heard).is_some(), yes, "{wanted} / {heard}");
        }
        let best = |heard: &str| ["something", "party", "party dime", "party time"].into_iter().max_by(|a, b| fit(a, heard).unwrap_or(-1.0).total_cmp(&fit(b, heard).unwrap_or(-1.0)));
        assert_eq!([best("party time"), best("a party"), best("hello")], [Some("party time"), Some("party"), Some("something")]);
    }

    /// His words after the clap reach the protocol that waits for them; others are his to say,
    /// and silence ends it.
    #[tokio::test]
    async fn the_words_after_a_clap_are_waited_for() {
        let ask = || tokio::spawn(words_after(vec!["party time".into()], Instant::now()));
        let before = Instant::now();
        let waits = ask();
        while lock(&WAITING).is_none() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert!(!said_next("party time", before), "said before the clap");
        assert!(said_next("Party time!", Instant::now()));
        assert_eq!(waits.await.unwrap().as_deref(), Some("party time"));
        assert!(!said_next("party time", Instant::now()), "nothing waits any more");
        let waits = ask();
        while lock(&WAITING).is_none() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert!(!said_next("what's the weather", Instant::now()), "that is an order of his");
        assert_eq!(waits.await.unwrap(), None);
        let began = Instant::now();
        assert_eq!(ask().await.unwrap(), None);
        assert!(began.elapsed() >= BEGINS && began.elapsed() < LONGEST);
    }

    #[test]
    fn a_protocol_is_made_in_one_sentence() {
        let parts = |said: &str| {
            let p = protocol_of(said).unwrap_or_else(|| panic!("{said}"));
            let words = |steps: &[Step]| steps.iter().map(Step::words).collect::<Vec<_>>();
            (p.when[0].clone(), p.only_if.clone(), words(&p.steps), words(&p.next))
        };
        let is = |when: &str, only_if: &[&str], steps: &[&str], next: &[&str]| {
            let own = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
            (when.to_string(), own(only_if), own(steps), own(next))
        };
        let party = is("I clap twice", &["I say \"party time\""], &["open Spotify"], &[]);
        for said in [
            "When I clap twice and say party time, open Spotify.",
            "Jay, when I clap twice and I say \"party time\", open Spotify",
            "I double clap and then say party time, open Spotify",
            "when I clap twice and say party time open Spotify",
            "Whenever I clap twice, and I say party time, then open Spotify",
        ] {
            assert_eq!(parts(said), party, "{said}");
        }
        assert_eq!(parts("when I snap my fingers, open Spotify, the next time close Spotify"), is("I snap my fingers", &[], &["open Spotify"], &["close Spotify"]));
        assert_eq!(parts("Toggle between open Spotify and close Spotify when I snap my fingers."), is("I snap my fingers", &[], &["open Spotify"], &["close Spotify"]));
        assert_eq!(parts("when I snap my fingers, toggle between open Spotify and close Spotify"), is("I snap my fingers", &[], &["open Spotify"], &["close Spotify"]));
        assert_eq!(parts("When Discord starts, only if no music is playing, open Spotify and set the volume to 30"), is("Discord starts", &["no music is playing"], &["open Spotify", "set the volume to 30"], &[]));
        assert_eq!(parts("when I clap twice, pause the music only if a game is running"), is("I clap twice", &["a game is running"], &["pause the music"], &[]));
        assert_eq!(parts("every day at 7:30 on weekdays, open Spotify").0, "Every day at 07:30");
        assert_eq!(parts("I snap my fingers, play or pause the music"), is("I snap my fingers", &[], &["play or pause the music"], &[]));
        for said in ["When I say party time, open Spotify.", "when I say party time open Spotify"] {
            let p = protocol_of(said).expect(said);
            assert_eq!((p.trigger_phrases.join(" + "), p.when.len() + p.only_if.len(), p.steps.len()), ("party time".to_string(), 0, 1), "{said}");
        }
        for talk in ["", "when I clap twice", "when it rains, I stay in", "open Spotify", "what a nice day"] {
            assert!(protocol_of(talk).is_none(), "{talk}");
        }
        // Said aloud: only what a rule cannot keep is a protocol, and only orders he knows.
        for said in ["When I clap twice and say party time, open Spotify.", "Jay, when I snap my fingers, open Spotify, the next time close Spotify.", "Toggle between open Spotify and close Spotify when I snap my fingers"] {
            assert!(command(said).is_some(), "{said}");
            let (tool, args) = crate::phrasings::route(said).unwrap_or_default();
            assert_eq!((tool.as_str(), args["action"].as_str()), ("manage_stark_protocol", Some("create")), "{said}");
        }
        for said in ["When I clap twice, open Spotify.", "When I clap twice and say hello, I feel happy.", "open Spotify", "switch between the two monitors"] {
            assert_eq!(command(said), None, "{said}");
        }
        assert_eq!(crate::phrasings::route("When I snap my fingers, play or pause the music.").map(|(tool, args)| (tool, args["then"].clone())), Some(("whenever_rule".to_string(), json!("play or pause the music"))));
        // It names itself.
        let store = ProtocolStore::in_memory();
        assert_eq!(name_for(&protocol_of("when I clap twice and say party time, open Spotify").unwrap(), &store), "party time");
        assert_eq!(name_for(&protocol_of("when I snap my fingers, open Spotify").unwrap(), &store), "finger snap");
        assert_eq!(name_for(&Protocol { trigger_phrases: vec!["gaming".into()], ..Protocol::default() }, &store), "gaming 2", "a name that is taken gets a number");
    }
}
