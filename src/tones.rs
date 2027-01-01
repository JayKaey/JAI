//! Tones of his own (2026-12-12): a metronome, Morse code and an interval timer. Each is a
//! track of beeps and the silence after them, made here and played on his own output beside
//! his voice (`tts` mixes it in, as it does the focus sounds): round and round for the
//! metronome's bar, once for a message in Morse and for the rounds of a workout. One track at
//! a time; "stop" ends it as it ends the music (`music::stop_all_active_media`).

use crate::kit::say;
use crate::kit_quick::{num, NUMBER};
use crate::pattern::{re, Regex};
use serde_json::{json, Value};
use std::f32::consts::TAU;
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::Instant;

pub const TOOL: &str = "tones";

/// One beep (`hz`; 0: none) for `on` seconds, and the silence after it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Step {
    hz: f32,
    on: f32,
    off: f32,
}

/// What a track is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum What {
    Metronome { bpm: u32, beats: u32 },
    Morse,
    Intervals { rounds: u32, work: u32, rest: u32 },
}

struct Track {
    what: What,
    steps: Vec<Step>,
    /// The step being played, the samples of it done and the beep's phase.
    at: usize,
    done: u32,
    phase: f32,
    since: Instant,
}

static TRACK: Mutex<Option<Track>> = Mutex::new(None);
/// The tempo and the bar the metronome last had: "start the metronome" takes them up again.
static LAST_BAR: Mutex<(u32, u32)> = Mutex::new((100, 4));

/// How loud a beep is (his own volume comes on top), and how long it takes to come and go: a
/// hard edge clicks.
const LEVEL: f32 = 0.3;
const EDGE: f32 = 0.004;
/// The metronome's click and its pitches: the one of a bar is higher.
const CLICK: f32 = 0.03;
const ONE_HZ: f32 = 1568.0;
const BEAT_HZ: f32 = 1046.5;
/// A dot at fifteen words a minute: a dash is three of it, the gap between letters three and
/// between words seven.
const DOT: f32 = 0.08;
const MORSE_HZ: f32 = 700.0;
/// The letters of one message at most (a minute of beeps).
const LONGEST: usize = 80;
/// Before the first round: room for his line, then three beeps a second apart.
const LEAD: f32 = 6.0;
const COUNT_IN: f32 = 3.0;
/// A round's beep: high to work, low to rest.
const BEEP: f32 = 0.5;
const WORK_HZ: f32 = 880.0;
const REST_HZ: f32 = 440.0;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn start(what: What, steps: Vec<Step>) {
    *lock(&TRACK) = Some(Track { what, steps, at: 0, done: 0, phase: 0.0, since: Instant::now() });
    crate::tts::wake_speaker();
}

/// Ends the track; whether one was playing.
pub fn stop() -> bool {
    lock(&TRACK).take().is_some_and(|t| t.at < t.steps.len())
}

/// What plays now, and since when.
fn playing() -> Option<(What, Instant)> {
    lock(&TRACK).as_ref().filter(|t| t.at < t.steps.len()).map(|t| (t.what, t.since))
}

/// For his next start (`goes_on`): the metronome, and the rounds where they are by then.
pub fn stands() -> Option<Value> {
    match playing()? {
        (What::Metronome { bpm, beats }, _) => Some(json!({ "action": "metronome", "bpm": bpm, "beats": beats })),
        (What::Intervals { rounds, work, rest }, since) => Some(json!({ "action": "intervals", "rounds": rounds, "work": work, "rest": rest, "since": crate::goes_on::clock::of(since) })),
        (What::Morse, _) => None,
    }
}

pub fn take_up(was: Value) {
    if run(&was).is_ok() {
        if let Some((track, since)) = lock(&TRACK).as_mut().zip(was["since"].as_i64()) {
            track.since = crate::goes_on::clock::at(since);
            track.pass(track.since.elapsed().as_secs_f32());
        }
    }
}

impl Track {
    /// As it stands `gone` seconds after it began: what is over is left out, and so is the beep of the step it is in.
    fn pass(&mut self, mut gone: f32) {
        while let Some(step) = self.steps.get_mut(self.at) {
            let long = step.on + step.off;
            if gone < long {
                *step = Step { hz: 0.0, on: 0.0, off: long - gone };
                return;
            }
            gone -= long;
            self.at += 1;
        }
    }
}

/// Whether a track of his beeps sounds now.
pub fn sounding() -> bool {
    playing().is_some()
}

/// Adds the track's beeps to `out` (mono, at `rate`), cleared first where nothing wrote it yet
/// (`clear`). None, and nothing written, while no track plays; else whether a beep sounded that
/// the microphone must take for his own (Morse and the rounds; under the metronome's click he
/// keeps listening). Called from the output's own callback: a track busy elsewhere this
/// instant is skipped, never waited for.
pub fn mix(out: &mut [f32], rate: u32, clear: bool) -> Option<bool> {
    let mut slot = TRACK.try_lock().ok()?;
    let t = slot.as_mut().filter(|t| t.at < t.steps.len())?;
    if clear {
        out.fill(0.0);
    }
    let rate = rate.max(8_000) as f32;
    let edge = (EDGE * rate).max(1.0);
    let round = matches!(t.what, What::Metronome { .. });
    let mut beeped = false;
    for s in out.iter_mut() {
        let Some(step) = t.steps.get(t.at).copied() else { break };
        let (on, all) = ((step.on * rate).round() as u32, ((step.on + step.off) * rate).round().max(1.0) as u32);
        if t.done < on && step.hz > 0.0 {
            *s += (t.phase * TAU).sin() * (t.done as f32 / edge).min((on - t.done) as f32 / edge).min(1.0) * LEVEL;
            t.phase = (t.phase + step.hz / rate).fract();
            beeped = true;
        }
        t.done += 1;
        if t.done >= all {
            (t.at, t.done, t.phase) = (t.at + 1, 0, 0.0);
            if round && t.at >= t.steps.len() {
                t.at = 0;
            }
        }
    }
    Some(beeped && !round)
}

// --------------------------------------------------------------------------- the tracks ----

/// A bar of the metronome: a higher click on the one.
fn bar(bpm: u32, beats: u32) -> Vec<Step> {
    (0..beats).map(|n| Step { hz: if n == 0 && beats > 1 { ONE_HZ } else { BEAT_HZ }, on: CLICK, off: 60.0 / bpm as f32 - CLICK }).collect()
}

/// Morse code (ITU): the letters, the digits and the German umlauts.
const MORSE: [(char, &str); 39] = [
    ('a', ".-"),
    ('b', "-..."),
    ('c', "-.-."),
    ('d', "-.."),
    ('e', "."),
    ('f', "..-."),
    ('g', "--."),
    ('h', "...."),
    ('i', ".."),
    ('j', ".---"),
    ('k', "-.-"),
    ('l', ".-.."),
    ('m', "--"),
    ('n', "-."),
    ('o', "---"),
    ('p', ".--."),
    ('q', "--.-"),
    ('r', ".-."),
    ('s', "..."),
    ('t', "-"),
    ('u', "..-"),
    ('v', "...-"),
    ('w', ".--"),
    ('x', "-..-"),
    ('y', "-.--"),
    ('z', "--.."),
    ('1', ".----"),
    ('2', "..---"),
    ('3', "...--"),
    ('4', "....-"),
    ('5', "....."),
    ('6', "-...."),
    ('7', "--..."),
    ('8', "---.."),
    ('9', "----."),
    ('0', "-----"),
    ('ä', ".-.-"),
    ('ö', "---."),
    ('ü', "..--"),
];

/// `text` in Morse: as it is written ("... --- ...", " / " between words) and as a track.
/// None when no letter of it can be sent.
fn morse(text: &str) -> Option<(String, Vec<Step>)> {
    let text = text.to_lowercase().replace('ß', "ss");
    let mut written: Vec<String> = Vec::new();
    // (A breath before the first beep.)
    let mut steps = vec![Step { hz: 0.0, on: 0.0, off: 0.4 }];
    for word in text.split_whitespace() {
        let letters: Vec<&str> = word.chars().filter_map(|c| MORSE.iter().find(|(letter, _)| *letter == c).map(|(_, code)| *code)).collect();
        for code in &letters {
            steps.extend(code.chars().map(|element| Step { hz: MORSE_HZ, on: if element == '.' { DOT } else { 3.0 * DOT }, off: DOT }));
            steps.last_mut()?.off = 3.0 * DOT;
        }
        if !letters.is_empty() {
            steps.last_mut()?.off = 7.0 * DOT;
            written.push(letters.join(" "));
        }
    }
    // (Sent, it is over: no gap after the last beep.)
    steps.last_mut()?.off = 0.0;
    (!written.is_empty()).then(|| (written.join(" / "), steps))
}

/// What Morse reads as, typed ("... --- ...", "/" between words) or said ("dot dot dot, dash
/// dash dash": a comma, a full stop or "pause" between the letters, "slash" between the
/// words). None when a letter of it is none.
fn unmorse(code: &str) -> Option<String> {
    static ELEMENT: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:(dot|dit|punkt|kurz)|(dash|dah|strich|lang))\b"));
    static GAP: LazyLock<Regex> = LazyLock::new(|| re(r"[.,;]|\b(?:pause|then|next|dann)\b"));
    static WORD_GAP: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:slash|space)\b"));
    let code = code.to_lowercase();
    let code = if ELEMENT.is_match(&code) {
        // (Said, a full stop ends a letter: it is the sentence's, never a dot.)
        let parted = WORD_GAP.replace_all(&GAP.replace_all(&code, "|"), "/").into_owned();
        ELEMENT.replace_all(&parted, |c: &regex::Captures| if c.get(1).is_some() { "." } else { "-" }).replace(' ', "").replace('|', " ")
    } else {
        code.replace(['·', '•'], ".").replace(['−', '–', '—', '_'], "-").replace([',', ';', '|'], " ")
    };
    let letter = |code: &str| match code {
        // (The distress call is sent as one sign, without a gap.)
        "...---..." => Some("SOS".to_string()),
        code => MORSE.iter().find(|(_, c)| *c == code).map(|(letter, _)| letter.to_uppercase().to_string()),
    };
    let words = code.split('/').map(|word| word.split_whitespace().map(letter).collect::<Option<String>>()).collect::<Option<Vec<String>>>()?;
    let text = words.into_iter().filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ");
    (!text.is_empty()).then_some(text)
}

/// The rounds of a workout as a track: three beeps in, a high beep to work and a low one to
/// rest, and three quick ones and a long one at the end.
fn rounds_track(rounds: u32, work: u32, rest: u32) -> Vec<Step> {
    let mut steps = vec![Step { hz: 0.0, on: 0.0, off: LEAD }];
    steps.extend([Step { hz: 660.0, on: 0.12, off: COUNT_IN / 3.0 - 0.12 }; 3]);
    for round in 0..rounds {
        steps.push(Step { hz: WORK_HZ, on: BEEP, off: work as f32 - BEEP });
        if round + 1 < rounds {
            steps.push(Step { hz: REST_HZ, on: BEEP, off: rest as f32 - BEEP });
        }
    }
    steps.extend([Step { hz: WORK_HZ, on: 0.15, off: 0.1 }; 3]);
    steps.push(Step { hz: WORK_HZ, on: 0.8, off: 0.2 });
    steps
}

/// "20 seconds", "1 minute", "2 minutes 30 seconds".
pub(crate) fn span(secs: u32) -> String {
    let unit = |n: u32, name: &str| format!("{n} {name}{}", if n == 1 { "" } else { "s" });
    match (secs / 60, secs % 60) {
        (0, s) => unit(s, "second"),
        (m, 0) => unit(m, "minute"),
        (m, s) => format!("{} {}", unit(m, "minute"), unit(s, "second")),
    }
}

/// Where the rounds stand `at` seconds after they were ordered.
fn round_at(at: f32, rounds: u32, work: u32, rest: u32) -> String {
    let t = at - LEAD - COUNT_IN;
    if t < 0.0 {
        return "About to begin, Sir.".to_string();
    }
    let cycle = (work + rest) as f32;
    let round = ((t / cycle) as u32).min(rounds - 1);
    let within = t - round as f32 * cycle;
    let left = |secs: f32| span(secs.ceil().max(1.0) as u32);
    if within < work as f32 {
        format!("Round {} of {rounds}, Sir: {} of work left.", round + 1, left(work as f32 - within))
    } else if round + 1 == rounds {
        "That was the last round, Sir.".to_string()
    } else {
        format!("Round {} of {rounds} is done, Sir: {} of rest left.", round + 1, left(cycle - within))
    }
}

// ----------------------------------------------------------------------------- the tool ----

/// Carries out an order of the tones.
pub fn run(args: &Value) -> Result<String, String> {
    let n = |key: &str| args[key].as_u64().map(|v| v.min(100_000) as u32);
    let quiet = || "No tones of mine are playing, Sir.".to_string();
    match args["action"].as_str().unwrap_or("") {
        "metronome" => {
            let (bpm, beats) = match playing() {
                Some((What::Metronome { bpm, beats }, _)) => (bpm, beats),
                _ => *lock(&LAST_BAR),
            };
            // ("Faster" and "slower" stay inside what it can tick; a tempo by its number must be one.)
            let bpm = n("bpm").unwrap_or_else(|| (bpm as i64 + args["step"].as_i64().unwrap_or(0)).clamp(30, 240) as u32);
            let beats = n("beats").unwrap_or(beats);
            if !(30..=240).contains(&bpm) {
                return Err(format!("My metronome ticks 30 to 240 times a minute, Sir, not {bpm}."));
            }
            if !(1..=12).contains(&beats) {
                return Err("One to twelve beats in a bar, Sir.".to_string());
            }
            *lock(&LAST_BAR) = (bpm, beats);
            start(What::Metronome { bpm, beats }, bar(bpm, beats));
            Ok(say(format!("Metronome: {bpm} beats a minute, {beats} in a bar."), ""))
        }
        "morse" => {
            let text = args["text"].as_str().unwrap_or("").trim();
            if text.chars().filter(|c| !c.is_whitespace()).count() > LONGEST {
                return Err(format!("Morse is for short messages, Sir: {LONGEST} letters at most."));
            }
            let (written, steps) = morse(text).ok_or("Morse has letters and digits, Sir: give me some of them.")?;
            start(What::Morse, steps);
            Ok(say(format!("{}\n{written}", text.to_uppercase()), ""))
        }
        "decode" => {
            let code = args["code"].as_str().unwrap_or("").trim();
            let text = unmorse(code).ok_or("I can't read that as Morse, Sir: a pause or a comma between the letters helps.")?;
            // (A word is said as a word; three letters or fewer are letters.)
            let spoken = if text.chars().count() <= 3 { text.clone() } else { text.to_lowercase() };
            Ok(say(format!("{code}\n{text}"), format!("That reads {spoken}, Sir.")))
        }
        "intervals" => {
            let (rounds, work, rest) = (n("rounds").unwrap_or(8), n("work").unwrap_or(20), n("rest").unwrap_or(10));
            if !(1..=50).contains(&rounds) || !(3..=1800).contains(&work) || !(3..=1800).contains(&rest) {
                return Err("My rounds, Sir: 1 to 50 of them, each with 3 seconds to 30 minutes of work and of rest.".to_string());
            }
            start(What::Intervals { rounds, work, rest }, rounds_track(rounds, work, rest));
            let (on, off, all) = (span(work), span(rest), span(rounds * work + (rounds - 1) * rest));
            Ok(say(
                format!("{rounds} rounds: {on} on, {off} off, {all} in all. Three beeps, then go: a high beep starts the work, a low one the rest."),
                format!("{rounds} rounds, Sir: {on} on, {off} off. Three beeps, then go."),
            ))
        }
        "status" => match playing() {
            Some((What::Metronome { bpm, beats }, _)) => Ok(say(format!("{bpm} beats a minute, {beats} in a bar."), format!("{bpm} beats a minute, Sir."))),
            Some((What::Intervals { rounds, work, rest }, since)) => {
                let line = round_at(since.elapsed().as_secs_f32(), rounds, work, rest);
                Ok(say(&line, &line))
            }
            Some((What::Morse, _)) => Ok(say("Morse is beeping.", "")),
            None => Err(quiet()),
        },
        "stop" => {
            let what = playing().map(|(what, _)| what);
            if !stop() {
                return Err(quiet());
            }
            Ok(say(
                match what {
                    Some(What::Metronome { .. }) => "The metronome stops.",
                    Some(What::Intervals { .. }) => "The rounds are over.",
                    _ => "The beeps stop.",
                },
                "",
            ))
        }
        other => Err(format!("tones has no action '{other}' (metronome, morse, decode, intervals, status, stop).")),
    }
}

/// "A metronome at 120", "faster", "say SOS in Morse", "what does dot dot dot mean", "eight
/// rounds of 20 seconds on and 10 off", "stop the metronome". `s`: the fast path's normalised
/// phrase; `original`: the words as they were said (Morse to be read keeps its dots and commas).
pub fn command(s: &str, original: &str) -> Option<Value> {
    // (Under test a track another test plays is not this sentence's business.)
    parse(s, original, if cfg!(test) { None } else { playing().map(|(what, _)| what) })
}

/// The call a phrase asks for. `now`: what plays: "faster", "in three four", "the beeps" and
/// "how many rounds are left" are orders of his only while their track does.
fn parse(s: &str, original: &str, now: Option<What>) -> Option<Value> {
    const NOUN: &str = r"metronom(?:e)?";
    const TIMER: &str = r"interval\s*timer|intervall\s*timer";
    let ticking = matches!(now, Some(What::Metronome { .. }));
    let beats = |c: &regex::Captures| c.name("beats").and_then(|m| num(m.as_str()));

    if !original.contains(['?', '"', '“', '”']) {
        match s {
            "i cant keep up" | "thats too fast" | "the beats too fast" | "das ist zu schnell" | "ich komme nicht mit" if ticking =>
                return Some(json!({"action":"metronome","step":-10})),
            "thats too slow" | "the beats too slow" | "das ist zu langsam" if ticking =>
                return Some(json!({"action":"metronome","step":10})),
            "practice is over" | "im done practicing" | "genug geübt" if ticking => return Some(json!({"action":"stop"})),
            "workouts over" | "workout is over" | "im done exercising" | "training beendet" if matches!(now, Some(What::Intervals { .. })) =>
                return Some(json!({"action":"stop"})),
            _ => {}
        }
    }

    // Morse to be read, on the words as they were said.
    static DECODE: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:(?:hey\s+)?(?:jai|jay)[,.!]?\s+)?(?P<verb>what\s+(?:does|is)|what'?s|decode|translate|read|was\s+(?:heißt|bedeutet|ist)|entschlüssele?|übersetze?)\s+(?:the\s+morse(?:\s+code)?\s+)?(?P<code>(?:[.\-·•−–—_/|,;\s]|\b(?:dot|dit|dash|dah|punkt|strich|kurz|lang|slash|space|pause|then|next|dann)\b)+)(?P<tail>mean|in\s+(?:morse(?:\s+code)?|letters|english|text|buchstaben)|from\s+morse(?:\s+code)?)?\s*[?!.]*$")
    });
    static SAID: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:dot|dit|dash|dah|punkt|strich|kurz|lang)\b"));
    let as_said = original.trim().to_lowercase();
    if let Some(c) = DECODE.captures(&as_said) {
        // (A full stop after a word ends the sentence: it is no dot.)
        let code = c["code"].trim();
        let code = code.strip_suffix('.').filter(|rest| rest.ends_with(char::is_alphabetic)).unwrap_or(code);
        let said = SAID.find_iter(code).count();
        let written = code.chars().any(|ch| matches!(ch, '.' | '-' | '·' | '•' | '−' | '–' | '—' | '_'));
        let asks = c["verb"].starts_with("what") || c["verb"].starts_with("was");
        // (A question is Morse where it says so or names more than one sign: "what does dash
        // mean?" asks about a word, "what is ...?" about nothing. And a gap alone is no sign:
        // "read next" is another's order.)
        let sure = as_said.contains("morse") || !asks || said >= 2 || written && c.name("tail").is_some();
        if sure && (said > 0 || written) {
            return Some(json!({ "action": "decode", "code": code }));
        }
    }

    static STOP: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(
            r"^(?:stop|end|turn\s+off|switch\s+off|kill|cancel|stopp|stoppe|beende|beend)\s+(?:(?:the|my|that|this|your|das|den|die|dein)\s+)?(?:(?P<any>beeps?|beeping|tones?|rounds|piepen|piepsen|töne|runden)|{NOUN}|morse(?:\s*code)?|intervals?|{TIMER}|interval\s+training|tabata|hiit|intervalle?)$|^(?:(?:the|das|den)\s+)?(?:{NOUN}|{TIMER})\s+(?:off|aus)$|^(?:turn|switch|mach|mache|schalt|schalte)\s+(?:(?:the|my|das|den)\s+)?(?:{NOUN}|{TIMER})\s+(?:off|aus)$"
        ))
    });
    if let Some(c) = STOP.captures(s) {
        return (c.name("any").is_none() || now.is_some()).then(|| json!({ "action": "stop" }));
    }

    static TABATA: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:start|begin|run|give\s+me|do|starte|mach|mache)\s+)?(?:(?:a|the|my|ein|das)\s+)?tabata(?:\s+timer)?$"));
    if TABATA.is_match(s) {
        return Some(json!({ "action": "intervals", "rounds": 8, "work": 20, "rest": 10 }));
    }
    static ROUNDS: LazyLock<Regex> = LazyLock::new(|| {
        const UNIT: &str = r"seconds?|secs?|minutes?|mins?|sekunden?|minuten?";
        re(&format!(
            r"^(?:(?:start|begin|run|give\s+me|do|set|starte|mach|mache|gib\s+mir)\s+)?(?:(?:an?|the|my|einen?|den|das)\s+)?(?:(?:{TIMER}|intervals?|interval\s+training|hiit(?:\s+timer)?|intervalle?|intervall\s*training)\s+)?(?:(?:with|of|for|mit|für)\s+)?(?P<rounds>{NUMBER})\s+(?:rounds?|sets?|runden?|s(?:ä|ae)tzen?)\s+(?:(?:of|with|each|mit|je|zu)\s+)?(?P<work>{NUMBER})\s+(?:(?P<wu>{UNIT})\s+)?(?:on|of\s+work|work|an|arbeit|belastung)\s+(?:(?:and|und)\s+)?(?P<rest>{NUMBER})\s+(?:(?P<ru>{UNIT})\s+)?(?:off|of\s+rest|rest|break|pause|aus)$"
        ))
    });
    if let Some(c) = ROUNDS.captures(s) {
        // (Seconds, unless it says minutes.)
        let secs = |n: &str, unit: &str| num(&c[n])?.checked_mul(if c.name(unit).is_some_and(|u| u.as_str().starts_with('m')) { 60 } else { 1 });
        return Some(json!({ "action": "intervals", "rounds": num(&c["rounds"])?, "work": secs("work", "wu")?, "rest": secs("rest", "ru")? }));
    }

    static MORSE_SAY: LazyLock<[Regex; 4]> = LazyLock::new(|| {
        const CODE: &str = r"morse(?:\s*code|\s*alphabet|\s*zeichen)?";
        [
            re(&format!(r"^(?:say|play|send|beep|tap|give\s+me|sag|sage|spiel|spiele|sende|piep|piepse|funk|funke|morse)\s+(?:mir\s+)?(.+?)\s+(?:in|as|im|als|auf)\s+{CODE}$")),
            re(&format!(r"^(?:what\s+is|whats|what\s+s|how\s+is|hows|how\s+(?:do|would)\s+you\s+say|was\s+ist|wie\s+ist|wie\s+geht|wie\s+heißt|wie\s+lautet)\s+(.+?)\s+(?:in|im|auf)\s+{CODE}$")),
            re(r"^(?:(?:the|der|whats\s+the|what\s+is\s+the)\s+)?morse\s*code\s+(?:for|of|für|von)\s+(.+)$"),
            re(r"^morse\s+(?:mir\s+)?(.+)$"),
        ]
    });
    if let Some(text) = MORSE_SAY.iter().find_map(|pattern| pattern.captures(s)).map(|c| c[1].trim().to_string()).filter(|text| !text.starts_with("code")) {
        return Some(json!({ "action": "morse", "text": text }));
    }

    static START: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(
            r"^(?:(?:start|give\s+me|play|put\s+on|(?:turn|switch)(?:\s+on)?|set|i\s+need|i\s+want|starte|gib\s+mir|spiel|spiele|mach|mache|stell|stelle|schalt|schalte)\s+)?(?:(?:a|the|my|your|ein|das|dein)\s+)?{NOUN}(?:\s+(?:to|at|on|with|auf|mit|bei|an|ein))?(?:\s+(?P<bpm>\d{{2,3}})(?:\s*(?:bpm|beats?(?:\s+(?:per|a)\s+minute)?|schl(?:ä|ae)gen?(?:\s+pro\s+minute)?))?)?(?:\s+(?:in|im)\s+(?P<beats>{NUMBER})\s+(?:4|four|vier|viertel|8|eight|acht|achtel)(?:\s*(?:time|takt))?)?(?:\s+(?:an|ein|on))?$"
        ))
    });
    static BPM: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:give\s+me|play|start|set|gib\s+mir|spiele?)\s+)?(?:(?:(?:a|an|the|einen?)\s+)?(?:drum\s*|click\s*)?(?:beat|track|click)\s+(?:at|with|of|in|mit)\s+)?(?P<bpm>\d{2,3})\s*(?:bpm|beats\s+(?:per|a)\s+minute|schl(?:ä|ae)ge\s+pro\s+minute)$"));
    // "The metronome at ninety", "at one twenty" (120 is said so).
    static ONE_TWENTY: LazyLock<Regex> = LazyLock::new(|| re(r"\b([12]) (\d{2})\b"));
    let spelled = s.split_once("metronom").map(|(before, after)| ONE_TWENTY.replace_all(&format!("{before}metronom{}", crate::drill::measurements(after)), "$1$2").into_owned());
    if let Some(c) = START.captures(s).or_else(|| BPM.captures(s)).or_else(|| START.captures(spelled.as_deref()?)) {
        let mut call = json!({ "action": "metronome" });
        if let Some(bpm) = c.name("bpm").and_then(|m| m.as_str().parse::<u32>().ok()) {
            call["bpm"] = json!(bpm);
        }
        if let Some(beats) = beats(&c) {
            call["beats"] = json!(beats);
        }
        return Some(call);
    }
    static TEMPO: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(
            r"^(?:(?:make|mach|mache)\s+)?(?:(?:(?:the|das|den)\s+)?(?:(?P<named>{NOUN})|tempo|beat|takt|it|es)\s+)?(?:(?P<bit>a\s+bit|a\s+little|a\s+tad|slightly|etwas|ein\s+bisschen|ein\s+wenig)\s+)?(?P<way>faster|quicker|slower|schneller|langsamer)$"
        ))
    });
    if let Some(c) = TEMPO.captures(s).filter(|c| ticking || c.name("named").is_some()) {
        let step = if c.name("bit").is_some() { 5 } else { 10 };
        return Some(json!({ "action": "metronome", "step": if matches!(&c["way"], "slower" | "langsamer") { -step } else { step } }));
    }
    static BAR: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^(?:(?:(?:the|das)\s+)?(?P<named>{NOUN})\s+)?(?:in|im)\s+(?P<beats>{NUMBER})\s+(?:4|four|vier|viertel|8|eight|acht|achtel)(?:\s*(?:time|takt))?$")));
    if let Some(c) = BAR.captures(s).filter(|c| ticking || c.name("named").is_some()) {
        return Some(json!({ "action": "metronome", "beats": beats(&c)? }));
    }

    static ROUND_Q: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:how\s+many\s+rounds\s+(?:are\s+)?(?:left|to\s+go|remaining)|(?:which|what)\s+round(?:\s+(?:is\s+(?:it|this|that)|are\s+we\s+(?:on|in)))?|how\s+long\s+(?:is\s+)?(?:left|to\s+go)|wie\s+viele\s+runden\s+(?:noch|sind\s+(?:es\s+)?noch|bleiben(?:\s+noch)?)|welche\s+runde(?:\s+ist\s+(?:es|das))?)$")
    });
    static TEMPO_Q: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^(?:how\s+fast\s+is\s+(?:the\s+)?(?:{NOUN}|beat)|what\s+(?:tempo|speed)\s+is\s+(?:the\s+{NOUN}|that|this|it)|(?:whats|what\s+is|what\s+s)\s+the\s+tempo|wie\s+schnell\s+ist\s+das\s+metronom|welches\s+tempo(?:\s+ist\s+das)?)$")));
    ((matches!(now, Some(What::Intervals { .. })) && ROUND_Q.is_match(s)) || (ticking && TEMPO_Q.is_match(s))).then(|| json!({ "action": "status" }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The one track: a test that plays one has it to itself.
    static ONE_TRACK: Mutex<()> = Mutex::new(());

    fn asked(said: &str, now: Option<What>) -> Option<Value> {
        parse(&crate::intents::normalize_phrase(said), said, now)
    }

    /// Sir's words for the metronome, Morse and the rounds, in English and German; what is an
    /// order only while its track plays; and sentences that are none of his.
    #[test]
    fn the_tones_are_asked_for_in_his_words() {
        let ticks = Some(What::Metronome { bpm: 100, beats: 4 });
        let rounds = Some(What::Intervals { rounds: 8, work: 20, rest: 10 });
        for (said, now, wanted) in [
            ("Give me a metronome at 120.", None, json!({"action": "metronome", "bpm": 120})),
            ("Start the metronome", None, json!({"action": "metronome"})),
            ("Set the metronome to 90 BPM", None, json!({"action": "metronome", "bpm": 90})),
            ("metronome 72 beats per minute in 3/4", None, json!({"action": "metronome", "bpm": 72, "beats": 3})),
            ("Turn the metronome on", None, json!({"action": "metronome"})),
            ("140 BPM", None, json!({"action": "metronome", "bpm": 140})),
            ("Metronom auf 100", None, json!({"action": "metronome", "bpm": 100})),
            ("Set the metronome to ninety", None, json!({"action": "metronome", "bpm": 90})),
            ("metronome at one twenty", None, json!({"action": "metronome", "bpm": 120})),
            ("Mach das Metronom an", None, json!({"action": "metronome"})),
            ("Faster", ticks, json!({"action": "metronome", "step": 10})),
            ("A bit slower.", ticks, json!({"action": "metronome", "step": -5})),
            ("I can't keep up.", ticks, json!({"action":"metronome", "step":-10})),
            ("Das ist zu langsam!", ticks, json!({"action":"metronome", "step":10})),
            ("Practice is over.", ticks, json!({"action":"stop"})),
            ("I'm done exercising.", rounds, json!({"action":"stop"})),
            ("Make the metronome faster", None, json!({"action": "metronome", "step": 10})),
            ("Etwas schneller", ticks, json!({"action": "metronome", "step": 5})),
            ("In three four", ticks, json!({"action": "metronome", "beats": 3})),
            ("The metronome in six eight time", None, json!({"action": "metronome", "beats": 6})),
            ("How fast is the metronome?", ticks, json!({"action": "status"})),
            ("Stop the metronome.", None, json!({"action": "stop"})),
            ("Turn the metronome off", None, json!({"action": "stop"})),
            ("Metronom aus", None, json!({"action": "stop"})),
            ("Stop the beeping", rounds, json!({"action": "stop"})),
            ("Say SOS in Morse.", None, json!({"action": "morse", "text": "sos"})),
            ("What is hello world in Morse code?", None, json!({"action": "morse", "text": "hello world"})),
            ("Morse code for hello", None, json!({"action": "morse", "text": "hello"})),
            ("Sag Hallo im Morsecode", None, json!({"action": "morse", "text": "hallo"})),
            ("What does dot dot dot, dash dash dash, dot dot dot mean?", None, json!({"action": "decode", "code": "dot dot dot, dash dash dash, dot dot dot"})),
            ("Decode .- / -...", None, json!({"action": "decode", "code": ".- / -..."})),
            ("What is ... --- ... in Morse?", None, json!({"action": "decode", "code": "... --- ..."})),
            ("What does dot dash mean.", None, json!({"action": "decode", "code": "dot dash"})),
            ("Decode dot dot dot.", None, json!({"action": "decode", "code": "dot dot dot"})),
            ("What is dash in Morse code?", None, json!({"action": "decode", "code": "dash"})),
            ("Eight rounds of 20 seconds on and 10 seconds off", None, json!({"action": "intervals", "rounds": 8, "work": 20, "rest": 10})),
            ("Start an interval timer with 5 rounds of 1 minute work and 30 seconds rest.", None, json!({"action": "intervals", "rounds": 5, "work": 60, "rest": 30})),
            ("Interval timer: 10 rounds, 45 on, 15 off", None, json!({"action": "intervals", "rounds": 10, "work": 45, "rest": 15})),
            ("Intervalltimer mit 6 Runden 30 Sekunden Belastung und 15 Sekunden Pause", None, json!({"action": "intervals", "rounds": 6, "work": 30, "rest": 15})),
            ("Start a Tabata", None, json!({"action": "intervals", "rounds": 8, "work": 20, "rest": 10})),
            ("How many rounds are left?", rounds, json!({"action": "status"})),
            ("Stop the interval timer", None, json!({"action": "stop"})),
        ] {
            assert_eq!(asked(said, now), Some(wanted), "{said}");
        }
        // Alone they are his only while their track plays; and these are none of his at all.
        for (said, now) in [
            ("Faster", None),
            ("Slower", rounds),
            ("I can't keep up", rounds),
            ("Practice is over", None),
            ("I'm done exercising", ticks),
            ("That's too fast?", ticks),
            ("In three four", None),
            ("Stop the beeping", None),
            ("How many rounds are left?", ticks),
            ("How fast is the metronome?", None),
            ("What is ...?", None),
            ("What does dash mean?", None),
            ("Was heißt kurz?", None),
            ("What does next mean?", None),
            ("Read next.", None),
            ("Translate then", None),
            ("5 rounds of 99999999 minutes on and 10 seconds off", None),
            ("What is the time in Tokyo?", None),
            ("Play Morse by Nightwish", None),
            ("Say hello in French", None),
            ("Stop", ticks),
            ("Stop the music", ticks),
            ("Stop the timer", rounds),
            ("Read my mail", None),
            ("Three rounds of applause", None),
        ] {
            assert_eq!(asked(said, now), None, "{said}");
        }
    }

    /// The metronome ticks on the beat to the sample, higher on the one, round and round, and
    /// the microphone keeps listening under it; stopped, it writes nothing.
    #[test]
    fn the_metronome_ticks_on_the_beat() {
        let _one = ONE_TRACK.lock().unwrap_or_else(|e| e.into_inner());
        assert!(run(&json!({"action": "metronome", "bpm": 120, "beats": 3})).unwrap().starts_with("Metronome: 120 beats a minute, 3 in a bar."));
        let mut heard = Vec::new();
        let mut block = [1.0f32; 480];
        for _ in 0..400 {
            assert_eq!(mix(&mut block, 48_000, true), Some(false), "his own click is no reason to stop listening");
            heard.extend_from_slice(&block);
        }
        // Where each click begins (the sample after a silence), and how often its wave turns.
        let begins: Vec<usize> = (1..heard.len()).filter(|&i| heard[i] != 0.0 && heard[i - 1] == 0.0 && heard[i.saturating_sub(100)..i].iter().all(|s| *s == 0.0)).collect();
        assert_eq!(begins, [1, 24_001, 48_001, 72_001, 96_001, 120_001, 144_001, 168_001], "a beat is half a second, to the sample (each click rises from a zero)");
        let turns = |from: usize| heard[from..from + 1_440].windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
        assert!(turns(0) > turns(24_000) + 10 && turns(72_000) > turns(96_000) + 10 && turns(24_000) == turns(48_000), "the one of each bar of three is higher: {} {} {}", turns(0), turns(24_000), turns(72_000));
        assert!(heard.iter().all(|s| s.abs() <= LEVEL + 1e-3) && heard[..1_440].iter().any(|s| s.abs() > LEVEL * 0.9));
        // Faster and slower from where it ticks; a tempo it cannot tick is said, and it ticks on.
        assert!(run(&json!({"action": "metronome", "step": 10})).unwrap().starts_with("Metronome: 130 beats a minute, 3 in a bar."));
        assert!(run(&json!({"action": "metronome", "step": -500})).unwrap().starts_with("Metronome: 30 beats"));
        assert!(run(&json!({"action": "metronome", "bpm": 500})).is_err() && run(&json!({"action": "metronome", "beats": 40})).is_err());
        assert!(matches!(playing(), Some((What::Metronome { bpm: 30, beats: 3 }, _))));
        assert!(run(&json!({"action": "status"})).unwrap().starts_with("30 beats a minute, 3 in a bar."));
        // Over it another sound stays as it is: the clicks are added.
        assert!(run(&json!({"action": "stop"})).unwrap().starts_with("The metronome stops.") && run(&json!({"action": "stop"})).is_err());
        let mut block = [0.25f32; 480];
        assert_eq!(mix(&mut block, 48_000, true), None);
        assert!(block.iter().all(|s| *s == 0.25), "nothing plays: nothing written");
        // The next one starts with the tempo and the bar of the last.
        run(&json!({"action": "metronome"})).unwrap();
        assert!(matches!(playing(), Some((What::Metronome { bpm: 30, beats: 3 }, _))));
        let mut block = [0.25f32; 480];
        assert_eq!(mix(&mut block, 48_000, false), Some(false));
        assert!(block[100] != 0.25 && block[479] != 0.25, "added to what the bed wrote");
        assert!(stop());
        *lock(&LAST_BAR) = (100, 4);
    }

    /// A message goes out in dots and dashes of the right lengths and is over when it is sent;
    /// Morse typed or said reads back as its letters.
    #[test]
    fn morse_goes_out_and_reads_back() {
        let (written, steps) = morse("SOS").unwrap();
        assert_eq!(written, "... --- ...");
        let unit = |s: &Step| ((s.on / DOT).round() as u32, (s.off / DOT).round() as u32);
        assert_eq!(steps[1..].iter().map(unit).collect::<Vec<_>>(), [(1, 1), (1, 1), (1, 3), (3, 1), (3, 1), (3, 3), (1, 1), (1, 1), (1, 0)]);
        assert_eq!(morse("an e").unwrap().1[1..].iter().map(unit).collect::<Vec<_>>(), [(1, 1), (3, 3), (3, 1), (1, 7), (1, 0)], "seven between words");
        assert_eq!(morse("Grüße an JAI 7").unwrap().0, "--. .-. ..-- ... ... . / .- -. / .--- .- .. / --...");
        assert!(morse("?!").is_none() && morse("").is_none());
        for (code, text) in [
            ("... --- ...", "SOS"),
            (".- / -...", "A B"),
            ("dot dot dot, dash dash dash, dot dot dot", "SOS"),
            ("Dot dash. Dash dot dot dot.", "AB"),
            ("dot dot dot dash dash dash dot dot dot", "SOS"),
            ("dit dah slash dah dit dit dit", "A B"),
            ("Punkt Strich Pause Strich Punkt Punkt Punkt", "AB"),
            ("·− −···", "AB"),
            (".... . .-.. .-.. --- / .--- .- ..", "HELLO JAI"),
        ] {
            assert_eq!(unmorse(code).as_deref(), Some(text), "{code}");
        }
        for sentence in ["hello world", "jai 2026", "süße grüße"] {
            assert_eq!(unmorse(&morse(sentence).unwrap().0), Some(sentence.to_uppercase().replace('ß', "SS")), "{sentence}");
        }
        assert!(unmorse("........").is_none() && unmorse("hello").is_none() && unmorse(" / ").is_none());

        let _one = ONE_TRACK.lock().unwrap_or_else(|e| e.into_inner());
        assert!(run(&json!({"action": "morse", "text": "e"})).unwrap().starts_with("E\n.\nSpoken:"));
        assert!(matches!(playing(), Some((What::Morse, _))));
        // A breath, a dot of 80 ms, and it is over: the microphone takes the beep for his own.
        let mut block = [0.0f32; 4_800];
        let guarded: Vec<Option<bool>> = (0..6).map(|_| mix(&mut block, 48_000, true)).collect();
        assert_eq!(guarded, [Some(false), Some(false), Some(false), Some(false), Some(true), None]);
        assert!(playing().is_none() && !stop());
        assert!(run(&json!({"action": "morse", "text": "x".repeat(81)})).is_err() && run(&json!({"action": "morse", "text": "..."})).is_err());
        assert!(run(&json!({"action": "decode", "code": "... --- ..."})).unwrap().ends_with("Spoken: That reads SOS, Sir."));
        assert!(run(&json!({"action": "decode", "code": ".... . .-.. .-.. ---"})).unwrap().ends_with("Spoken: That reads hello, Sir."));
        assert!(run(&json!({"action": "decode", "code": "what"})).is_err() && playing().is_none());
    }

    /// The rounds: three beeps in, a high beep to work and a low one to rest, an end; where
    /// they stand is told by the clock; and rounds he cannot time are said.
    #[test]
    fn after_a_restart_the_rounds_are_where_they_would_be() {
        let all: f32 = rounds_track(3, 20, 10).iter().map(|s| s.on + s.off).sum();
        for (gone, next) in [(0.0, LEAD), (LEAD + COUNT_IN + 5.0, 15.0), (LEAD + COUNT_IN + 24.0, 6.0)] {
            let mut track = Track { what: What::Intervals { rounds: 3, work: 20, rest: 10 }, steps: rounds_track(3, 20, 10), at: 0, done: 0, phase: 0.0, since: Instant::now() };
            track.pass(gone);
            let left: f32 = track.steps[track.at..].iter().map(|s| s.on + s.off).sum();
            assert!((all - gone - left).abs() < 1e-3, "{gone}: {left} of {all}");
            let now = track.steps[track.at];
            assert!(now.hz == 0.0 && (now.off - next).abs() < 1e-3, "{gone}: {now:?}");
        }
        let mut over = Track { what: What::Morse, steps: rounds_track(1, 20, 10), at: 0, done: 0, phase: 0.0, since: Instant::now() };
        over.pass(500.0);
        assert_eq!(over.at, over.steps.len());
    }

    #[test]
    fn the_rounds_of_a_workout_are_timed_by_beeps() {
        let steps = rounds_track(2, 20, 10);
        assert_eq!(steps.len(), 1 + 3 + 3 + 4);
        let length: f32 = steps.iter().map(|s| s.on + s.off).sum();
        assert!((length - (LEAD + COUNT_IN + 20.0 + 10.0 + 20.0 + 0.75 + 1.0)).abs() < 1e-3, "{length}");
        assert_eq!(steps[4..7].iter().map(|s| (s.hz, s.on + s.off)).collect::<Vec<_>>(), [(WORK_HZ, 20.0), (REST_HZ, 10.0), (WORK_HZ, 20.0)]);
        assert_eq!((span(20), span(60), span(150), span(1), span(61)), ("20 seconds".into(), "1 minute".into(), "2 minutes 30 seconds".into(), "1 second".into(), "1 minute 1 second".into()));
        let at = |secs: f32| round_at(LEAD + COUNT_IN + secs, 3, 20, 10);
        assert_eq!(round_at(2.0, 3, 20, 10), "About to begin, Sir.");
        assert_eq!(at(0.0), "Round 1 of 3, Sir: 20 seconds of work left.");
        assert_eq!(at(19.5), "Round 1 of 3, Sir: 1 second of work left.");
        assert_eq!(at(22.0), "Round 1 of 3 is done, Sir: 8 seconds of rest left.");
        assert_eq!(at(35.0), "Round 2 of 3, Sir: 15 seconds of work left.");
        assert_eq!(at(60.0), "Round 3 of 3, Sir: 20 seconds of work left.");
        assert_eq!(at(80.5), "That was the last round, Sir.");

        let _one = ONE_TRACK.lock().unwrap_or_else(|e| e.into_inner());
        let said = run(&json!({"action": "intervals", "rounds": 8, "work": 20, "rest": 10})).unwrap();
        assert!(said.starts_with("8 rounds: 20 seconds on, 10 seconds off, 3 minutes 50 seconds in all.") && said.ends_with("Spoken: 8 rounds, Sir: 20 seconds on, 10 seconds off. Three beeps, then go."), "{said}");
        assert!(matches!(playing(), Some((What::Intervals { rounds: 8, work: 20, rest: 10 }, _))));
        assert_eq!(run(&json!({"action": "status"})).unwrap(), "About to begin, Sir.\nSpoken: About to begin, Sir.");
        // His line first: nothing sounds while he says it.
        let mut block = [0.0f32; 48_000];
        assert_eq!(mix(&mut block, 48_000, true), Some(false));
        assert!(block.iter().all(|s| *s == 0.0));
        assert!(run(&json!({"action": "stop"})).unwrap().starts_with("The rounds are over."));
        for bad in [json!({"rounds": 0}), json!({"rounds": 51}), json!({"work": 2}), json!({"rest": 4000})] {
            let mut call = json!({"action": "intervals"});
            call.as_object_mut().unwrap().extend(bad.as_object().unwrap().clone());
            assert!(run(&call).is_err() && playing().is_none(), "{call}");
        }
        assert!(run(&json!({"action": "status"})).is_err() && run(&json!({"action": "nothing"})).is_err());
    }

    /// Without the model, before the music, the mixer and the translator, which would take
    /// "play", "stop" and "say … in …" for theirs; what the changes page tells Sir to say works.
    #[test]
    fn tone_orders_take_their_road() {
        let _dock = crate::hud_dock::test_lock();
        let _kit = crate::kit::test_lock();
        let road = |said: &str| crate::phrasings::route(&crate::wake::canon(said)).map(|(tool, args)| (tool, args["action"].as_str().unwrap_or("").to_string()));
        for (id, action) in [("metronome", "metronome"), ("morse_code", "morse"), ("interval_timer", "intervals")] {
            let feature = crate::changes::EXPLANATIONS.iter().find(|e| e.id == id).expect("explained");
            assert_eq!(road(feature.say[0]), Some((TOOL.to_string(), action.to_string())), "{}", feature.say[0]);
            for said in feature.say {
                assert!(road(said).is_some_and(|(tool, _)| tool == TOOL), "{said}");
            }
        }
        for other in ["Play Back in Black", "Stop", "Pause", "Louder", "Say hello in French", "Set a timer for 20 seconds", "Faster"] {
            assert!(!road(other).is_some_and(|(tool, _)| tool == TOOL), "{other}");
        }
    }
}
