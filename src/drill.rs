//! Mental maths, drilled aloud (2026-12-12): "quiz me on the 7 times table", "ten mental
//! maths questions". He asks, Sir says the number, he says whether it was right and asks the
//! next; at the end the score, the time and what to practise.
//!
//! While it runs, a sentence that is a number ("56", "fifty-six", "I think it's 56"), "skip",
//! "again" or "stop" is Sir's answer (`heard`, called from the app as the journal's is);
//! every other sentence stays an order. Two quiet minutes end it.

use crate::kit::say;
use crate::kit_quick::{num, NUMBER};
use crate::school_facts;
use crate::pattern::{re, Regex};
use serde_json::{json, Value};
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const TOOL: &str = "drill";
/// Quiet this long, and the drill is over.
const QUIET: Duration = Duration::from_secs(120);

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
enum Op {
    Plus,
    Minus,
    Times,
    Over,
    /// The capital of a country: `a` is its place in `countries`.
    Capital,
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
struct Question {
    a: u32,
    b: u32,
    op: Op,
}

impl Question {
    fn answer(self) -> i64 {
        let (a, b) = (self.a as i64, self.b as i64);
        match self.op {
            Op::Plus => a + b,
            Op::Minus => a - b,
            Op::Times => a * b,
            Op::Over => a / b,
            Op::Capital => a,
        }
    }

    /// The answer as he says it.
    fn told(self) -> String {
        match self.op {
            Op::Capital if self.b == 0 => crate::countries::nth(self.a as usize).1.to_string(),
            Op::Capital => school_facts::told(self.b as usize, self.a as usize),
            _ => self.answer().to_string(),
        }
    }

    /// Whether Sir's words are the answer. None: they are none at all.
    fn right(self, said: &str) -> Option<bool> {
        if self.op != Op::Capital {
            return Some(answer(said)? == self.answer());
        }
        // ("I think it's Madrid", "the capital of Spain is Madrid".)
        let named = said.rsplit_once(" is ").map_or(said, |(_, named)| named);
        let named = named.split_whitespace().skip_while(|w| BEFORE.contains(w)).collect::<Vec<_>>().join(" ");
        let right = match self.b {
            0 => crate::countries::is_capital_of(&named, self.a as usize) || crate::song_quiz::is_named(&[&named], &self.told(), ""),
            kind => school_facts::is(kind as usize, self.a as usize, &named),
        };
        if right {
            return Some(true);
        }
        (!named.is_empty() && named.split(' ').count() <= 4 && !crate::ears::known_command(said)).then_some(false)
    }

    /// "7 times 8", "84 geteilt durch 7".
    fn said(self, german: bool) -> String {
        if self.op == Op::Capital {
            return match self.b {
                0 => format!("the capital of {}", crate::countries::nth(self.a as usize).0),
                kind => school_facts::asked(kind as usize, self.a as usize),
            };
        }
        let word = match (self.op, german) {
            (Op::Capital, _) => "",
            (Op::Plus, _) => "plus",
            (Op::Minus, _) => "minus",
            (Op::Times, false) => "times",
            (Op::Times, true) => "mal",
            (Op::Over, false) => "divided by",
            (Op::Over, true) => "geteilt durch",
        };
        format!("{} {word} {}", self.a, self.b)
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct Session {
    questions: Vec<Question>,
    at: usize,
    right: usize,
    missed: Vec<Question>,
    german: bool,
    #[serde(with = "crate::goes_on::clock")]
    began: Instant,
    #[serde(with = "crate::goes_on::clock")]
    since: Instant,
}

impl Session {
    /// The question that waits.
    fn asks(&self) -> String {
        format!("{}?", crate::kit_notes::capitalised(&self.questions[self.at].said(self.german)))
    }

    /// How it went: the score, the time, and up to three of the missed ones to practise.
    fn score(self) -> String {
        let g = self.german;
        if self.at == 0 {
            return if g { "Die Abfrage ist beendet, Sir." } else { "The drill is over, Sir." }.to_string();
        }
        let secs = self.began.elapsed().as_secs() as u32;
        let took = if g { format!("{secs} Sekunde{}", if secs == 1 { "" } else { "n" }) } else { crate::tones::span(secs) };
        let mut line = match (self.right == self.at && self.at > 1, g) {
            (true, false) => format!("All {} right in {took}, Sir.", self.at),
            (true, true) => format!("Alle {} richtig in {took}, Sir.", self.at),
            (false, false) => format!("{} of {} right in {took}, Sir.", self.right, self.at),
            (false, true) => format!("{} von {} richtig in {took}, Sir.", self.right, self.at),
        };
        let mut practise: Vec<String> = Vec::new();
        for q in &self.missed {
            let is = if g { "ist" } else if q.op == Op::Capital && q.b == 4 { "are" } else { "is" };
            let fact = format!("{} {is} {}", q.said(g), q.told());
            if practise.len() < 3 && !practise.contains(&fact) {
                practise.push(fact);
            }
        }
        if !practise.is_empty() {
            line += &format!(" {} {}.", if g { "Zum Üben:" } else { "To practise:" }, practise.join(", "));
        }
        line
    }
}

pub(crate) static SESSION: Mutex<Option<Session>> = Mutex::new(None);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

// ------------------------------------------------------------------------- the questions ----

/// The next number below `n` (xorshift).
fn below(seed: &mut u64, n: u32) -> u32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    (*seed % n as u64) as u32
}

/// `count` questions: one times table (`table`), all of them up to ten, or (`maths`) sums,
/// differences, products and quotients for the head. None comes again within nine questions,
/// so ten questions of one table are the whole table.
fn questions(table: Option<u32>, maths: bool, count: usize, mut seed: u64) -> Vec<Question> {
    // (xorshift never leaves zero.)
    seed |= 1;
    let mut asked: Vec<Question> = Vec::with_capacity(count);
    while asked.len() < count {
        let mut pick = |from: u32, to: u32| from + below(&mut seed, to - from + 1);
        let q = if !maths {
            let (a, b) = match table {
                Some(table) => (table, pick(1, 10)),
                None => (pick(2, 10), pick(2, 10)),
            };
            // ("7 times 8" and "8 times 7" are both asked of the sevens.)
            let (a, b) = if pick(0, 1) == 0 { (a, b) } else { (b, a) };
            Question { a, b, op: Op::Times }
        } else {
            match pick(0, 3) {
                0 => Question { a: pick(11, 89), b: pick(11, 89), op: Op::Plus },
                1 => {
                    let a = pick(21, 99);
                    Question { a, b: pick(11, a - 1), op: Op::Minus }
                }
                2 => Question { a: pick(3, 19), b: pick(2, 9), op: Op::Times },
                _ => {
                    let b = pick(2, 12);
                    Question { a: b * pick(2, 12), b, op: Op::Over }
                }
            }
        };
        if !asked.iter().rev().take(9).any(|p| p.op == q.op && p.answer() == q.answer()) {
            asked.push(q);
        }
    }
    asked
}

// --------------------------------------------------------------------------- Sir's answer ----

/// A number below a thousand as Sir says it: "56", "fifty-six", "a hundred and eight",
/// "sechsundfünfzig". `words`: the sentence's words, in small letters.
fn number(words: &[&str]) -> Option<i64> {
    if let [digits] = words {
        if let Ok(n) = digits.parse::<i64>() {
            return Some(n);
        }
    }
    english(words).or_else(|| german(&words.concat()))
}

/// Whisper may spell out just one axis or a whole measurement. Keep units,
/// existing digits and decimal separators, and read the longest number first.
pub(crate) fn measurements(s: &str) -> String {
    let text = s.trim().trim_end_matches(['.', '?', '!']).to_lowercase();
    let words: Vec<_> = text.split_whitespace().collect();
    let mut rest = words.as_slice();
    let mut out = String::with_capacity(text.len());
    while let Some(&first) = rest.first() {
        if !out.is_empty() {
            out.push(' ');
        }
        let start = first.split('-').next().unwrap_or("");
        if first == "a" || start.starts_with(char::is_alphabetic) && number(&[start]).is_some() {
            let found = (1..=rest.len().min(6)).rev().find_map(|n| {
                if matches!(rest[n - 1], "and" | "und") {
                    return None;
                }
                let parts: Vec<_> = rest[..n].iter().flat_map(|w| w.split('-')).collect();
                number(&parts).map(|value| (n, value))
            });
            if let Some((n, value)) = found {
                out.push_str(&value.to_string());
                rest = &rest[n..];
                continue;
            }
        }
        out.push_str(first);
        rest = &rest[1..];
    }
    out.replace(" point ", ".").replace(" komma ", ".")
}

fn english(words: &[&str]) -> Option<i64> {
    const SMALL: [&str; 20] =
        ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen"];
    const TENS: [&str; 8] = ["twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];
    let small = |w: &str| SMALL.iter().position(|s| *s == w).map(|n| n as i64);
    let tens = |w: &str| TENS.iter().position(|t| *t == w).map(|n| (n as i64 + 2) * 10);
    let digit = |w: &str| small(w).filter(|n| (1..=9).contains(n));
    let words: Vec<&str> = words.iter().copied().filter(|w| *w != "and").collect();
    let (hundreds, rest) = match words.iter().position(|w| *w == "hundred") {
        Some(at) => (
            match &words[..at] {
                [] | ["a"] => 100,
                [n] => digit(n)? * 100,
                _ => return None,
            },
            &words[at + 1..],
        ),
        None => (0, &words[..]),
    };
    match rest {
        [] if hundreds > 0 => Some(hundreds),
        [n] => Some(hundreds + small(n).or_else(|| tens(n))?),
        [ten, one] => Some(hundreds + tens(ten)? + digit(one)?),
        _ => None,
    }
}

/// A German number in one word ("sechsundfünfzig", "einhundertacht"): its words joined.
fn german(word: &str) -> Option<i64> {
    const SMALL: [&str; 20] =
        ["null", "eins", "zwei", "drei", "vier", "fünf", "sechs", "sieben", "acht", "neun", "zehn", "elf", "zwölf", "dreizehn", "vierzehn", "fünfzehn", "sechzehn", "siebzehn", "achtzehn", "neunzehn"];
    const TENS: [&str; 8] = ["zwanzig", "dreißig", "vierzig", "fünfzig", "sechzig", "siebzig", "achtzig", "neunzig"];
    let small = |w: &str| if w == "ein" { Some(1) } else { SMALL.iter().position(|s| *s == w).map(|n| n as i64) };
    let tens = |w: &str| TENS.iter().position(|t| *t == w).map(|n| (n as i64 + 2) * 10);
    let digit = |w: &str| small(w).filter(|n| (1..=9).contains(n));
    let below_hundred = |w: &str| {
        small(w).or_else(|| tens(w)).or_else(|| {
            let (one, ten) = w.split_once("und")?;
            Some(digit(one)? + tens(ten)?)
        })
    };
    let word = word.replace("dreissig", "dreißig");
    match word.split_once("hundert") {
        Some((hundreds, rest)) => {
            let hundreds = if hundreds.is_empty() { 1 } else { digit(hundreds)? };
            let rest = rest.strip_prefix("und").unwrap_or(rest);
            Some(hundreds * 100 + if rest.is_empty() { 0 } else { below_hundred(rest)? })
        }
        None => below_hundred(&word),
    }
}

/// `count` countries, or facts of another kind (`school_facts::KINDS`), none twice.
fn capitals(count: usize, mut seed: u64, of: Option<&str>, kind: usize) -> Vec<Question> {
    seed |= 1;
    let lands = if kind == 0 { crate::countries::on(of.unwrap_or("")) } else { (0..school_facts::count(kind)).collect() };
    let mut asked: Vec<Question> = Vec::with_capacity(count);
    while asked.len() < count.min(lands.len()) {
        let q = Question { a: lands[below(&mut seed, lands.len() as u32) as usize] as u32, b: kind as u32, op: Op::Capital };
        if !asked.contains(&q) {
            asked.push(q);
        }
    }
    asked
}

/// What may stand before an answer.
const BEFORE: [&str; 30] = [
        "um", "uh", "hm", "hmm", "äh", "ähm", "well", "ok", "okay", "oh", "also", "i", "think", "guess", "say", "its", "it", "thats", "that", "the", "answer", "maybe", "ich", "glaube", "denke", "sage", "das", "es", "die", "antwort",
    ];

/// The number a sentence gives for an answer: alone, after "it's" or "I think", or at the
/// end of the sum said back ("7 times 8 is 56"). None for every other sentence.
fn answer(said: &str) -> Option<i64> {
    const AFTER: [&str; 11] = ["i", "think", "guess", "right", "maybe", "sir", "oder", "glaube", "denke", "ich", "vielleicht"];
    let said = said.replace('-', " ");
    let mut words: Vec<&str> = said.split_whitespace().collect();
    if let Some(is) = words.iter().rposition(|w| matches!(*w, "is" | "equals" | "makes" | "ist" | "sind" | "macht" | "gleich" | "ergibt" | "wäre")) {
        words.drain(..=is);
    }
    let from = words.iter().position(|w| !BEFORE.contains(w))?;
    let to = words.iter().rposition(|w| !AFTER.contains(w))? + 1;
    number(words.get(from..to)?)
}

static STOP: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:stop|stopp|enough|thats\s+enough|that\s+is\s+enough|im\s+done|i\s+am\s+done|done|finish|end|quit|genug|das\s+reicht|fertig|schluss|aufhören|(?:stop|end|quit|finish|stopp|stoppe|beende)\s+(?:the\s+|this\s+|my\s+|das\s+|die\s+)?(?:drill|quiz|questions|test|maths?|abfrage|fragen|einmaleins|kopfrechnen))$")
});
// (The fast path's phrase has lost a first "no" and every "mal": "no idea" is "idea" here, "noch mal" is "noch".)
static SKIP: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:skip(?:\s+(?:it|that|this(?:\s+one)?))?|pass|next(?:\s+(?:one|question))?|idea|i\s+dont\s+know|dont\s+know|i\s+do\s+not\s+know|weiter|nächste(?:\s+frage)?|überspringen|keine\s+ahnung|wei(?:ß|ss)\s+ich\s+nicht|ich\s+wei(?:ß|ss)\s+(?:es\s+)?nicht)$"));
static AGAIN: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:again|repeat(?:\s+(?:that|it|the\s+question))?|say\s+(?:that|it)\s+again|once\s+more|one\s+more\s+time|what|pardon|sorry|come\s+again|what\s+was\s+(?:that|it|the\s+question)|(?:sag\s+)?(?:das\s+)?noch(?:mal|\s+einmal)?(?:\s+sagen)?|wie\s+bitte|wie|was|wiederhol(?:e|en)?(?:\s+(?:das|die\s+frage))?)$")
});

/// Whether a question of the drill waits for his answer.
pub fn running() -> bool {
    lock(&SESSION).as_ref().is_some_and(|s| s.since.elapsed() <= QUIET)
}

/// What Sir said while a drill runs: his verdict and the next question (or the score, after
/// the last one or "stop"), to be said. None when no drill runs, and for a sentence that is no
/// answer: it is an order like any other.
pub fn heard(text: &str) -> Option<String> {
    let mut guard = lock(&SESSION);
    let s = guard.as_mut()?;
    if s.since.elapsed() > QUIET {
        *guard = None;
        return None;
    }
    let said = crate::intents::normalize_phrase(&crate::wake::canon(text));
    if STOP.is_match(&said) {
        return guard.take().map(Session::score);
    }
    let q = s.questions[s.at];
    let g = s.german;
    if AGAIN.is_match(&said) {
        s.since = Instant::now();
        return Some(s.asks());
    }
    let verdict = if SKIP.is_match(&said) {
        s.missed.push(q);
        format!("{}.", q.told())
    } else if q.right(&said)? {
        s.right += 1;
        if g { "Richtig." } else { "Right." }.to_string()
    } else {
        s.missed.push(q);
        format!("{} {}.", if g { "Nein," } else { "No," }, q.told())
    };
    s.at += 1;
    s.since = Instant::now();
    if s.at < s.questions.len() {
        return Some(format!("{verdict} {}", s.asks()));
    }
    guard.take().map(|done| format!("{verdict} {}", done.score()))
}

// ------------------------------------------------------------------------------ the tool ----

/// "Quiz me on …", "ask me ten …", "a … quiz", "frag mich … ab": how Sir asks for questions about `what`.
fn quiz_on(what: &str) -> Regex {
    let what = format!("(?:{what})");
    re(&format!(
        r"^(?:(?:quiz|test|drill)\s+me\s+(?:on|about|in|with)\s+(?:my\s+)?{what}|(?:(?:ask|give)\s+me|lets\s+do|lets\s+play|start|do|play)\s+(?:an?\s+|some\s+)?(?:(?P<count>{NUMBER})\s+)?{what}(?:\s+(?:quiz|questions?))?|(?:an?\s+)?{what}\s*-?\s*quiz|frage?\s+mich\s+(?:nach\s+)?{what}(?:\s+ab)?|{what}\s+abfragen)$"
    ))
}

/// "Quiz me on the 7 times table", "ten mental maths questions", "frag mich das 7er-Einmaleins
/// ab", "Kopfrechnen üben", "stop the drill". `s`: the fast path's normalised phrase.
pub fn command(s: &str) -> Option<Value> {
    // "Quiz me on the periodic table", "the capitals of the US states", "irregular verbs".
    static FACTS: LazyLock<Vec<(&str, Regex)>> = LazyLock::new(|| school_facts::SAID.iter().map(|(kind, what)| (*kind, quiz_on(what))).collect());
    if let Some((kind, c)) = FACTS.iter().find_map(|(kind, phrase)| Some((*kind, phrase.captures(s)?))) {
        let mut call = json!({"action": "start", "kind": kind});
        if let Some(count) = c.name("count").and_then(|m| num(m.as_str())) {
            call["count"] = json!(count);
        }
        return Some(call);
    }
    // (Each: the phrase, whether it is maths for the head, whether it is German.)
    static STARTS: LazyLock<[(Regex, bool, bool); 4]> = LazyLock::new(|| {
        const ASK: &str = r"(?:quiz|test|drill)\s+me\s+(?:on|about|in|with)\s+|(?:lets\s+|let\s+us\s+)?(?:practi[cs]e|do|train|revise)\s+|i\s+(?:want|need|would\s+like)\s+to\s+(?:practi[cs]e|do|train|revise)\s+";
        [
            (
                re(&format!(
                    r"^(?:{ASK}|(?:ask|give)\s+me\s+(?:(?P<count>{NUMBER})\s+)?(?:questions?\s+)?(?:on|about|from|of)\s+)(?:the\s+|my\s+|an?\s+)?(?:(?P<n>{NUMBER})\s+)?times\s+tables?(?:\s+(?:of|for)\s+(?P<n2>{NUMBER}))?$"
                )),
                false,
                false,
            ),
            (
                re(&format!(
                    r"^(?:{ASK}|(?:ask|give)\s+me\s+|start\s+)?(?:some\s+|a\s+bit\s+of\s+|a\s+few\s+|an?\s+)?(?:(?P<count>{NUMBER})\s+)?(?:mental\s+(?:maths?|arithmetic)|head\s+maths?)(?:\s+(?:questions?|problems?|sums?|drill|quiz|practice|training))?$"
                )),
                true,
                false,
            ),
            (
                re(&format!(
                    r"^(?:lass\s+uns\s+|ich\s+(?:will|möchte)\s+|frag(?:e)?\s+mich\s+)?(?:das\s+|mein\s+)?(?:kleine\s+|große\s+)?(?:(?P<n>{NUMBER})er\s*-?\s*)?einmaleins(?:\s+(?:mit|von)\s+(?:der\s+)?(?P<n2>{NUMBER}))?\s+(?:ab|abfragen|üben|lernen|trainieren)$"
                )),
                false,
                true,
            ),
            (
                re(&format!(
                    r"^(?:lass\s+uns\s+|ich\s+(?:will|möchte)\s+)?(?:(?P<count>{NUMBER})\s+(?:aufgaben\s+|fragen\s+)?)?kopfrechnen(?:\s+(?:üben|machen|trainieren))?$|^(?:gib|stell|stelle)\s+mir\s+(?:(?P<n>{NUMBER})\s+)?kopfrechen\s*aufgaben$|^frag(?:e)?\s+mich\s+(?:im\s+)?kopfrechnen(?:\s+ab)?$"
                )),
                true,
                true,
            ),
        ]
    });
    static END: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:stop|end|quit|cancel|finish|stopp|stoppe|beende)\s+(?:the\s+|my\s+|this\s+|das\s+|die\s+)?(?:(?:mental\s+)?(?:maths?\s+)?drill|maths?\s+quiz|times\s+tables?(?:\s+(?:drill|quiz))?|mental\s+(?:maths?|arithmetic)|einmaleins|kopfrechnen)$")
    });
    let s = s.trim();
    if END.is_match(s) {
        return Some(json!({"action": "stop"}));
    }
    // "I want you to quiz me …", "(kannst du) mich das Einmaleins abfragen".
    let s = ["i want you to ", "id like you to ", "ich will dass du ", "mich "].iter().find_map(|lead| s.strip_prefix(lead)).unwrap_or(s);
    // "Quiz me on my 7s", "drill me on the 12s". (From 20 on such numbers are years: "the 80s".)
    static SEVENS: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:quiz|test|drill)\s+me\s+(?:on|in)\s+(?:my|the)\s+(1?\d)s$"));
    if let Some(table) = SEVENS.captures(s).and_then(|c| c[1].parse::<u32>().ok()).filter(|n| *n >= 2) {
        return Some(json!({"action": "start", "kind": "times", "table": table}));
    }
    // "Ask me ten times table questions": ten of them, not the table of ten.
    static SO_MANY: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^(?:ask|give)\s+me\s+({NUMBER})\s+times\s+tables?\s+(?:questions?|problems?|sums?)$")));
    if let Some(count) = SO_MANY.captures(s).and_then(|c| num(&c[1])) {
        return Some(json!({"action": "start", "kind": "times", "count": count}));
    }
    // "Quiz me on capitals", "ten capital cities", "a capitals quiz".
    static CAPITALS: LazyLock<Regex> = LazyLock::new(|| quiz_on(r"(?:(?:the\s+)?(?:world\s+)?capitals?(?:\s+cities)?(?:\s+of\s+(?:the\s+world|(?:all\s+)?(?:the\s+)?countries))?|(?:die\s+)?hauptstädten?|hauptstadt)"));
    // ("The capitals of Europe", "ten African capitals".)
    static OF: LazyLock<Regex> = LazyLock::new(|| {
        re(r"\s+(?:of|in|from|von)\s+(?:the\s+)?(?:countries\s+(?:of|in)\s+)?(?P<of>(?:north |south |nord|süd)?ameri[ck]a|europ[ea]|asi(?:a|en)|afri[ck]a|oceania|ozeanien)\b|\b(?P<by>(?:north |south )?american|european|asian|african)\s+")
    });
    let of = OF.captures(s).and_then(|c| c.name("of").or(c.name("by")).map(|m| m.as_str().to_string()));
    if let Some(c) = CAPITALS.captures(&OF.replace(s, "")) {
        let mut call = json!({"action": "start", "kind": "capitals"});
        if let Some(of) = of {
            call["of"] = json!(of);
        }
        if let Some(count) = c.name("count").and_then(|m| num(m.as_str())) {
            call["count"] = json!(count);
        }
        return Some(call);
    }
    let (c, maths, german) = STARTS.iter().find_map(|(phrase, maths, german)| Some((phrase.captures(s)?, *maths, *german)))?;
    // ("A times table" is no table of one.)
    let n = |name: &str| c.name(name).map(|m| m.as_str()).filter(|word| !matches!(*word, "a" | "an")).and_then(num);
    let mut call = json!({"action": "start", "kind": if maths { "maths" } else { "times" }});
    // (German's second pattern counts its sums under `n`: one name once in a pattern.)
    let (table, count) = if maths { (None, n("count").or_else(|| n("n"))) } else { (n("n").or_else(|| n("n2")), n("count")) };
    if let Some(table) = table {
        call["table"] = json!(table);
    }
    if let Some(count) = count {
        call["count"] = json!(count);
    }
    if german {
        call["german"] = json!(true);
    }
    Some(call)
}

/// Starts a drill or ends it.
pub fn run(args: &Value) -> Result<String, String> {
    match args["action"].as_str().unwrap_or("") {
        "start" => {
            let german = args["german"].as_bool().unwrap_or(false);
            let maths = args["kind"] == "maths";
            let table = args["table"].as_u64();
            let count = args["count"].as_u64().unwrap_or(10);
            if table.is_some_and(|n| !(1..=99).contains(&n)) {
                return Err("A times table from 1 to 99, Sir.".to_string());
            }
            if !(1..=50).contains(&count) {
                return Err("One to fifty questions at a time, Sir.".to_string());
            }
            let seed = SystemTime::now().duration_since(UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
            let fact = school_facts::KINDS.iter().position(|(kind, _)| args["kind"] == *kind);
            let asked = match fact {
                Some(kind) => capitals(count as usize, seed, args["of"].as_str(), kind),
                None => questions(table.map(|n| n as u32), maths, count as usize, seed),
            };
            let count = asked.len();
            let s = Session { questions: asked, at: 0, right: 0, missed: Vec::new(), german, began: Instant::now(), since: Instant::now() };
            let what = match (maths, table, german) {
                _ if fact.is_some() => school_facts::KINDS[fact.unwrap_or(0)].1.to_string(),
                (true, _, false) => "Mental maths".to_string(),
                (true, _, true) => "Kopfrechnen".to_string(),
                (false, Some(n), false) => format!("The {n} times table"),
                (false, Some(n), true) => format!("Das {n}er-Einmaleins"),
                (false, None, false) => "The times tables".to_string(),
                (false, None, true) => "Das Einmaleins".to_string(),
            };
            let many = match (german, count) {
                (false, 1) => "one question".to_string(),
                (false, n) => format!("{n} questions"),
                (true, 1) => "eine Frage".to_string(),
                (true, n) => format!("{n} Fragen"),
            };
            let line = format!("{what}, Sir: {many}. {}", s.asks());
            *lock(&SESSION) = Some(s);
            Ok(say(&line, &line))
        }
        "stop" => match lock(&SESSION).take() {
            Some(s) => {
                let line = s.score();
                Ok(say(&line, &line))
            }
            None => Err("No drill is running, Sir.".to_string()),
        },
        other => Err(format!("drill has no action '{other}' (start, stop).")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The one drill: a test that runs one has it to itself.
    static ONE_DRILL: Mutex<()> = Mutex::new(());

    fn asked(said: &str) -> Option<Value> {
        command(&crate::intents::normalize_phrase(said))
    }

    /// Sir's words for a drill, in English and German, and sentences that are another's.
    #[test]
    fn a_drill_is_asked_for_in_his_words() {
        for (said, wanted) in [
            ("Quiz me on the 7 times table.", json!({"action": "start", "kind": "times", "table": 7})),
            ("I want you to quiz me on the nine times table", json!({"action": "start", "kind": "times", "table": 9})),
            ("quiz me on my 7s", json!({"action": "start", "kind": "times", "table": 7})),
            ("drill me on the 12s", json!({"action": "start", "kind": "times", "table": 12})),
            ("kannst du mich das kleine Einmaleins abfragen", json!({"action": "start", "kind": "times", "german": true})),
            ("Test me on the seven times table", json!({"action": "start", "kind": "times", "table": 7})),
            ("Drill me on my times tables", json!({"action": "start", "kind": "times"})),
            ("Let's practise the 12 times table", json!({"action": "start", "kind": "times", "table": 12})),
            ("I want to practice a times table", json!({"action": "start", "kind": "times"})),
            ("Ask me 20 questions on the 8 times table", json!({"action": "start", "kind": "times", "table": 8, "count": 20})),
            ("Ask me ten times table questions", json!({"action": "start", "kind": "times", "count": 10})),
            ("Quiz me on the times table of 9", json!({"action": "start", "kind": "times", "table": 9})),
            ("Ten mental maths questions", json!({"action": "start", "kind": "maths", "count": 10})),
            ("Give me five mental math problems", json!({"action": "start", "kind": "maths", "count": 5})),
            ("Quiz me on mental arithmetic", json!({"action": "start", "kind": "maths"})),
            ("Let's do some mental maths", json!({"action": "start", "kind": "maths"})),
            ("Mental maths", json!({"action": "start", "kind": "maths"})),
            ("Quiz me on capitals", json!({"action": "start", "kind": "capitals"})),
            ("Quiz me on the periodic table", json!({"action": "start", "kind": "elements"})),
            ("Frag mich das Periodensystem ab", json!({"action": "start", "kind": "elements"})),
            ("Quiz me on the capitals of the US states", json!({"action": "start", "kind": "us_states"})),
            ("Frag mich die Bundesländer ab", json!({"action": "start", "kind": "german_states"})),
            ("Ask me ten irregular verbs", json!({"action": "start", "kind": "verbs", "count": 10})),
            ("Frag mich unregelmäßige Verben ab", json!({"action": "start", "kind": "verbs"})),
            ("Quiz me on the capitals of Europe", json!({"action": "start", "kind": "capitals", "of": "europe"})),
            ("Ask me ten African capitals", json!({"action": "start", "kind": "capitals", "of": "african", "count": 10})),
            ("Ask me ten capitals", json!({"action": "start", "kind": "capitals", "count": 10})),
            ("Let's do a capitals quiz", json!({"action": "start", "kind": "capitals"})),
            ("Frag mich Hauptstädte ab", json!({"action": "start", "kind": "capitals"})),
            ("Frag mich das 7er-Einmaleins ab", json!({"action": "start", "kind": "times", "table": 7, "german": true})),
            ("Frag mich das Siebener Einmaleins ab", json!({"action": "start", "kind": "times", "table": 7, "german": true})),
            ("Lass uns das Einmaleins üben", json!({"action": "start", "kind": "times", "german": true})),
            ("Einmaleins mit der 6 üben", json!({"action": "start", "kind": "times", "table": 6, "german": true})),
            ("Kopfrechnen üben", json!({"action": "start", "kind": "maths", "german": true})),
            ("Zehn Aufgaben Kopfrechnen", json!({"action": "start", "kind": "maths", "count": 10, "german": true})),
            ("Gib mir 5 Kopfrechenaufgaben", json!({"action": "start", "kind": "maths", "count": 5, "german": true})),
            ("Stop the drill", json!({"action": "stop"})),
            ("End the times tables", json!({"action": "stop"})),
            ("Beende das Kopfrechnen", json!({"action": "stop"})),
        ] {
            assert_eq!(asked(said), Some(wanted), "{said}");
        }
        for other in [
            "Quiz me on my flashcards",
            "Quiz me on photosynthesis",
            "Test me on chapter 3",
            "Quiz me",
            "What is 7 times 8?",
            "Stop the quiz",
            "Stop",
            "Show me the times table",
            "Mental maths is hard",
            "Frag mich ab in Biologie",
        ] {
            assert_eq!(asked(other), None, "{other}");
        }
    }

    /// Ten questions of one table are the whole table, the head's sums come out whole and
    /// above zero, nothing comes twice in a row, and a seed gives the same drill again.
    #[test]
    fn the_questions_are_fair() {
        for seed in [0, 1, 7, 2026, u64::MAX] {
            let sevens = questions(Some(7), false, 10, seed);
            let mut others: Vec<u32> = sevens.iter().map(|q| if q.a == 7 { q.b } else { q.a }).collect();
            others.sort_unstable();
            assert_eq!(others, (1..=10).collect::<Vec<_>>(), "seed {seed}: {sevens:?}");
            assert!(sevens.iter().all(|q| q.op == Op::Times && (q.a == 7 || q.b == 7) && q.answer() == (q.a * q.b) as i64));
            assert_eq!(questions(Some(7), false, 10, seed), sevens, "the same seed, the same drill");

            let all = questions(None, false, 30, seed);
            assert!(all.len() == 30 && all.iter().all(|q| (2..=10).contains(&q.a) && (2..=10).contains(&q.b)), "{all:?}");
            let maths = questions(None, true, 50, seed);
            assert_eq!(maths.len(), 50);
            for q in &maths {
                let fair = match q.op {
                    Op::Capital => false,
                    Op::Plus => q.answer() == (q.a + q.b) as i64 && q.a > 10 && q.b > 10,
                    Op::Minus => q.a > q.b && q.answer() == (q.a - q.b) as i64,
                    Op::Times => q.a < 20 && q.b < 10 && q.answer() == (q.a * q.b) as i64,
                    Op::Over => q.a % q.b == 0 && q.answer() >= 2 && q.answer() * q.b as i64 == q.a as i64,
                };
                assert!(fair && q.answer() > 0, "{q:?}");
            }
            assert!(maths.windows(2).all(|w| w[0] != w[1]));
            assert!([Op::Plus, Op::Minus, Op::Times, Op::Over].iter().all(|op| maths.iter().any(|q| q.op == *op)), "seed {seed}: every kind in fifty");
        }
        assert_eq!(questions(Some(99), false, 3, 5).len(), 3);
        assert_eq!((Question { a: 84, b: 7, op: Op::Over }.said(false), Question { a: 84, b: 7, op: Op::Over }.said(true)), ("84 divided by 7".to_string(), "84 geteilt durch 7".to_string()));
    }

    /// A number as Sir says it or Whisper writes it; and sentences that are no answer.
    #[test]
    fn an_answer_is_a_number_however_it_is_said() {
        for (said, n) in [
            ("56", 56),
            ("56.", 56),
            ("Fifty-six.", 56),
            ("fifty six", 56),
            ("It's 56.", 56),
            ("I think it's fifty-six", 56),
            ("Um, 56, I think", 56),
            ("That's 56, right?", 56),
            ("7 times 8 is 56", 56),
            ("Jay, 56", 56),
            ("Is it 54?", 54),
            ("zero", 0),
            ("Twelve", 12),
            ("nineteen", 19),
            ("Ninety", 90),
            ("a hundred", 100),
            ("One hundred and eight", 108),
            ("one hundred forty-four", 144),
            ("two hundred", 200),
            ("Sechsundfünfzig", 56),
            ("sechs und fünfzig", 56),
            ("Das ist 56", 56),
            ("Ich glaube, einundzwanzig", 21),
            ("Zwölf", 12),
            ("dreißig", 30),
            ("Hundert", 100),
            ("einhundertvierundvierzig", 144),
            ("hundertacht", 108),
            ("7 mal 8 ist sechsundfünfzig", 56),
            ("990", 990),
        ] {
            assert_eq!(answer(&crate::intents::normalize_phrase(&crate::wake::canon(said))), Some(n), "{said}");
        }
        for other in ["", "Louder", "Set the volume to 50 percent", "What time is it?", "five six", "a", "and", "I think", "hundred hundred", "fifty twelve", "Play Back in Black", "7 times 8", "undzwanzig", "Open the mixer"] {
            assert_eq!(answer(&crate::intents::normalize_phrase(other)), None, "{other}");
        }
    }

    /// A whole drill: right, wrong, passed, asked again, an order in between, the score; one
    /// stopped early; one that ran out in the quiet.
    #[test]
    fn a_drill_runs_from_the_first_question_to_the_score() {
        let _one = ONE_DRILL.lock().unwrap_or_else(|e| e.into_inner());
        let times = |a: u32, b: u32| Question { a, b, op: Op::Times };
        let set = |questions: Vec<Question>| lock(&SESSION).as_mut().expect("a drill runs").questions = questions;
        assert!(heard("56").is_none(), "no drill: a number is a sentence like any other");

        let said = run(&json!({"action": "start", "kind": "times", "table": 7, "count": 4})).unwrap();
        assert!(said.starts_with("The 7 times table, Sir: 4 questions. ") && said.contains("\nSpoken: The 7 times table, Sir: 4 questions. ") && said.trim_end().ends_with('?'), "{said}");
        set(vec![times(7, 8), times(7, 6), times(9, 7), times(7, 3)]);
        assert_eq!(heard("What?").as_deref(), Some("7 times 8?"));
        assert_eq!(heard("Fifty-six.").as_deref(), Some("Right. 7 times 6?"));
        assert!(heard("Louder").is_none() && heard("Open the mixer").is_none(), "an order stays an order, and the question waits");
        assert_eq!(heard("I think it's 48").as_deref(), Some("No, 42. 9 times 7?"));
        assert_eq!(heard("Skip").as_deref(), Some("63. 7 times 3?"));
        let end = heard("Jay, 21").unwrap();
        assert!(end.starts_with("Right. 2 of 4 right in ") && end.ends_with(", Sir. To practise: 7 times 6 is 42, 9 times 7 is 63."), "{end}");
        assert!(heard("21").is_none() && run(&json!({"action": "stop"})).is_err(), "it is over");

        // All right, in German; and one stopped after the first answer, and before it.
        let said = run(&json!({"action": "start", "kind": "maths", "count": 2, "german": true})).unwrap();
        assert!(said.starts_with("Kopfrechnen, Sir: 2 Fragen. "), "{said}");
        set(vec![Question { a: 84, b: 7, op: Op::Over }, Question { a: 47, b: 38, op: Op::Plus }]);
        assert_eq!(heard("Wie bitte?").as_deref(), Some("84 geteilt durch 7?"));
        assert_eq!(heard("Noch mal?").as_deref(), Some("84 geteilt durch 7?"));
        assert_eq!(heard("Zwölf").as_deref(), Some("Richtig. 47 plus 38?"));
        let end = heard("fünfundachtzig").unwrap();
        assert!(end.starts_with("Richtig. Alle 2 richtig in ") && end.contains(" Sekunde") && end.ends_with(", Sir."), "{end}");

        assert!(run(&json!({"action": "start", "kind": "times"})).unwrap().starts_with("The times tables, Sir: 10 questions. "));
        set(vec![times(6, 6), times(4, 9), times(5, 5)]);
        assert_eq!(heard("thirty-five").as_deref(), Some("No, 36. 4 times 9?"));
        assert_eq!(heard("No idea.").as_deref(), Some("36. 5 times 5?"));
        let end = heard("That's enough").unwrap();
        assert!(end.starts_with("0 of 2 right in ") && end.ends_with(", Sir. To practise: 6 times 6 is 36, 4 times 9 is 36."), "{end}");
        run(&json!({"action": "start", "kind": "maths", "count": 1})).unwrap();
        assert!(run(&json!({"action": "stop"})).unwrap().starts_with("The drill is over, Sir."));

        // Two quiet minutes: the next sentence is no answer any more.
        run(&json!({"action": "start", "kind": "times", "table": 3})).unwrap();
        if let Some(long_ago) = Instant::now().checked_sub(QUIET + Duration::from_secs(1)) {
            lock(&SESSION).as_mut().unwrap().since = long_ago;
            assert!(heard("9").is_none() && lock(&SESSION).is_none());
        }
        *lock(&SESSION) = None;
        for bad in [json!({"table": 0}), json!({"table": 100}), json!({"count": 0}), json!({"count": 51})] {
            let mut call = json!({"action": "start"});
            call.as_object_mut().unwrap().extend(bad.as_object().unwrap().clone());
            assert!(run(&call).is_err() && lock(&SESSION).is_none(), "{call}");
        }
        assert!(run(&json!({"action": "nothing"})).is_err());
    }

    /// Without the model, and before the exam coach, which takes "quiz me on …" for a subject;
    /// what the changes page tells Sir to say works.
    #[test]
    fn drill_orders_take_their_road() {
        let _dock = crate::hud_dock::test_lock();
        let _kit = crate::kit::test_lock();
        let road = |said: &str| crate::phrasings::route(&crate::wake::canon(said)).map(|(tool, args)| (tool, args["action"].as_str().unwrap_or("").to_string()));
        let feature = crate::changes::EXPLANATIONS.iter().find(|e| e.id == "maths_drill").expect("explained");
        for said in feature.say {
            assert_eq!(road(said), Some((TOOL.to_string(), "start".to_string())), "{said}");
        }
        for said in ["Frag mich das 7er-Einmaleins ab", "Kopfrechnen üben", "Test me on the times tables"] {
            assert_eq!(road(said), Some((TOOL.to_string(), "start".to_string())), "{said}");
        }
        for other in ["Quiz me on my flashcards", "Quiz me on photosynthesis", "What is 7 times 8?", "Stop"] {
            assert!(!road(other).is_some_and(|(tool, _)| tool == TOOL), "{other}");
        }
    }
}
