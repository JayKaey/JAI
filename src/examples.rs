//! Orders by example (2026-12-01).
//!
//! What no rule of his reads is carried out by analogy. The orders he does know are found for
//! it (how each is said, and the call that carries it out), and the language model, shown the
//! nearest few and the tools they use, writes the call for the new sentence or says that it is
//! none. A small model on the processor does that well; it cannot choose among a hundred and
//! forty tool schemas, and reading them took the old one a graphics card.
//!
//! The orders he knows come from two places. The seeds are sentences his own fast path reads
//! (the verifier's and the self-test's, the ways of saying an order, the orders he offers),
//! each with the call the fast path makes for it: English, German and misheard. The learnt
//! ones are what the model worked out and Sir did not take back. Said again, such a sentence
//! needs no model at all (`remembered`): that is how he gets better at understanding Sir
//! without anything being trained.

use crate::brain::Fast;
use crate::intents::Intent;
use serde_json::{json, Value};
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

/// The router's instructions: the same for every sentence, so the engine reads them once.
pub const ROUTER: &str = "You are J.A.I., Sir's AI butler. Sir's orders are carried out by calls. Each message lists the TOOLS you may call and EXAMPLES of orders with their calls, then what Sir says NOW. Answer with the one call that carries out his order, written like the examples: \"Call:\", the tool's name, then its arguments as JSON, taken from his words alone. If none of the tools can do what he says, or he is only talking, answer: Call: none";
/// How many orders the router is shown (of one tool `PER_TOOL` at most), and how many tools.
const SHOWN: usize = 5;
const PER_TOOL: usize = 2;
const TOOL_LINES: usize = 4;
/// How likely a tool is meant: how near its nearest order is, plus this much of how much of
/// the sentence the tool's own words hold. The two are added: a tool both speak for is the one
/// ("put the core away": an order of the interface's is near and "core" is its word; "away" is
/// only the away mode's name). Measured 2026-12-01: a tool that is meant holds 0.2 to 0.5 of
/// the sentence and its order is 0.3 to 0.75 near; chance gives 0.1 to 0.2 and 0.2 to 0.35.
/// Most tools have no order among the seeds: without their own words the router was shown the
/// tools of whatever orders shared a few letters.
const OWN_WORDS: f32 = 1.0;
/// What chance gives counts for nothing: an order less near than this, a tool whose own words
/// hold less of the sentence than that. (Added up, a dozen faint likenesses outvoted the one
/// tool whose name the sentence said.)
const FAINT_ORDER: f32 = 0.2;
const FAINT_WORDS: f32 = 0.1;
/// A tool is shown beside the likeliest one when it is this much as likely.
const NEAR_TOP: f32 = 0.6;
/// A tool's line may be this long (in characters) with every argument in it.
const LINE: usize = 420;
/// The same call is shown at most this often (its English, German and misheard seeds are one
/// example to the model).
const PER_CALL: usize = 2;
/// What makes a sentence worth the router's time (two to four seconds of the processor's).
/// One that begins like an order: a tool at least `WORTH_ORDER` likely ("explain how a
/// transistor works" is near nothing of his). Any other, a question a tool answers or a remark
/// that is an order ("das Lied nervt, nächstes"): an order `WORTH` near, or a tool
/// `WORTH_LIKELY` likely whose name the sentence says, and three words at least; what is said
/// to him about himself, an order `WORTH_LIKELY` near. Measured 2026-12-01 over 46 sentences:
/// small talk is 0.2 to 0.43 near an order (it shares a word or two with one).
const WORTH_ORDER: f32 = 0.2;
pub const WORTH: f32 = 0.45;
const WORTH_LIKELY: f32 = 0.6;
/// A letter triple counts for this much of a whole word.
const GRAM: f32 = 0.3;
/// Where the learnt orders are kept (`kit`'s store), and the calls Sir took back.
const KIND: &str = "learnt_order";
const REFUSED: &str = "refused_order";
/// "That's not what I meant" takes back what was learnt or replayed within this time.
const TAKE_BACK: Duration = Duration::from_secs(180);
/// Tools no example may teach: another PC's orders, his own end, what Sir taught by hand.
const NOT_BY_EXAMPLE: &[&str] = &["other_pc", "shutdown_jai", "manage_voice_macro", "run_forged_tool", crate::later::TOOL, crate::situations::TOOL, crate::youtube::TOOL];
/// What a learnt order may replay without the model, besides what only reads or stays inside
/// JAI: the everyday things a wrong guess can be told to undo. (Messages, files, commands and
/// the like are worked out by the model each time, behind its own checks.)
const EVERYDAY: &[&str] = &["control_music", "media_and_volume_control", "open_application", "close_application", "open_website", "window_management", "move_window_to_monitor", "tile_windows", "focus_mode", "web_search"];

/// An order he knows: how it is said, and the call that carries it out.
#[derive(Debug, Clone, PartialEq)]
pub struct Known {
    pub wording: String,
    pub tool: String,
    pub args: Value,
    /// Worked out by the model for Sir (not a seed of the fast path's).
    pub learnt: bool,
}

struct Entry {
    known: Known,
    /// Its words and letter triples, weighted and of length one.
    vector: HashMap<u64, f32>,
}

struct Index {
    entries: Vec<Entry>,
    /// How telling a word or triple is: rare ones count for more.
    idf: HashMap<u64, f32>,
    /// What an unseen one counts.
    rare: f32,
    /// The learnt orders by their words alone: call and all.
    learnt: HashMap<String, (String, Value)>,
    /// What was last learnt, replayed or found by its meaning, with its call, and when ("that's
    /// not what I meant").
    last: Option<(String, Instant, (String, Value))>,
}

static INDEX: LazyLock<Mutex<Index>> = LazyLock::new(|| Mutex::new(build()));

fn index() -> std::sync::MutexGuard<'static, Index> {
    INDEX.lock().unwrap_or_else(|e| e.into_inner())
}

/// Builds the index ahead of the first sentence that needs it: the fast path reads its own
/// sentences, which takes a second or two (off the critical path, with the other warm-ups).
pub fn warm_up() {
    let started = Instant::now();
    let index = index();
    tracing::info!("[EXAMPLES] {} orders known by example, {} learnt from Sir ({} ms)", index.entries.iter().filter(|e| !e.known.learnt).count(), index.learnt.len(), started.elapsed().as_millis());
}

// ------------------------------------------------------------------------- the words ----

fn hashed(kind: u8, piece: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    kind.hash(&mut hasher);
    piece.hash(&mut hasher);
    hasher.finish()
}

/// The words of a sentence and the letter triples of the longer ones (a word misheard or
/// mistyped by a letter still shares most of its triples).
fn pieces(text: &str, weight: f32, into: &mut HashMap<u64, f32>) {
    for word in crate::ear::words(text) {
        // A title repeated on both sides of a comparison is still only one
        // clue. Count its triples once too, keeping the original over aliases.
        let std::collections::hash_map::Entry::Vacant(first) = into.entry(hashed(0, &word)) else { continue };
        first.insert(weight);
        if word.chars().nth(3).is_some() {
            let letters = format!("^{word}$");
            let offsets = letters.char_indices().map(|(i, _)| i);
            for (start, end) in offsets.clone().zip(offsets.skip(3).chain([letters.len()])) {
                *into.entry(hashed(1, &letters[start..end])).or_default() += weight * GRAM;
            }
        }
    }
}

/// The sentence as it is compared: its words alone ("Activate shuffle!" is "activate shuffle").
fn key(text: &str) -> String {
    crate::ear::words(text).join(" ")
}

impl Index {
    /// A sentence's pieces (and, at half weight, other words for the same thing), each by how
    /// telling it is, as a vector of length one.
    fn vector(&self, text: &str, others: &str) -> HashMap<u64, f32> {
        let mut vector = HashMap::new();
        pieces(text, 1.0, &mut vector);
        pieces(others, 0.5, &mut vector);
        for (piece, weight) in vector.iter_mut() {
            *weight *= self.idf.get(piece).copied().unwrap_or(self.rare);
        }
        let length = vector.values().map(|w| w * w).sum::<f32>().sqrt();
        if length > 0.0 {
            vector.values_mut().for_each(|w| *w /= length);
        }
        vector
    }

    fn add(&mut self, known: Known, others: &str) {
        let vector = self.vector(&known.wording, others);
        if known.learnt {
            self.learnt.insert(key(&known.wording), (known.tool.clone(), known.args.clone()));
        }
        self.entries.push(Entry { known, vector });
    }

    fn drop_learnt(&mut self, wording: &str) -> bool {
        let wording = key(wording);
        self.entries.retain(|e| !(e.known.learnt && key(&e.known.wording) == wording));
        self.learnt.remove(&wording).is_some()
    }

    /// Every order he knows with how near (0 … 1) it is to a sentence, the nearest first.
    fn ranked(&self, text: &str) -> Vec<(f32, &Known)> {
        let said = self.vector(text, "");
        let mut ranked: Vec<(f32, &Known)> = self.entries.iter().map(|e| (nearness(&said, &e.vector), &e.known)).collect();
        // (A learnt order before a seed just as near: it is Sir's own way of saying it.)
        ranked.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.learnt.cmp(&a.1.learnt)));
        ranked
    }
}

/// The first `most` of `ranked`, the same call among them `PER_CALL` times at most.
fn distinct<'a>(ranked: impl Iterator<Item = (f32, &'a Known)>, most: usize) -> Vec<(f32, Known)> {
    let mut shown: HashMap<String, usize> = HashMap::new();
    ranked
        .filter(|(_, known)| {
            let times = shown.entry(format!("{} {}", known.tool, known.args)).or_default();
            *times += 1;
            *times <= PER_CALL
        })
        .take(most)
        .map(|(near, known)| (near, known.clone()))
        .collect()
}

fn nearness(a: &HashMap<u64, f32>, b: &HashMap<u64, f32>) -> f32 {
    let (small, large) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    small.iter().filter_map(|(piece, weight)| large.get(piece).map(|other| weight * other)).sum()
}

// ------------------------------------------------------------------------- the seeds ----

/// What the fast path does with a sentence, when that is a call.
pub(crate) fn call_of(say: &str) -> Option<(String, Value)> {
    let (tool, args) = match crate::brain::fast_as_said(say)? {
        Fast::Intent(Intent::Tool { name, args }) => (name.to_string(), args),
        Fast::Intent(Intent::Silent(action)) => (action.tool.to_string(), action.args),
        Fast::Route(route) => (route.tool.to_string(), route.args),
        _ => return None,
    };
    // (A call too long to show is no example.)
    (!NOT_BY_EXAMPLE.contains(&tool.as_str()) && args.to_string().len() <= 220).then_some((tool, args))
}

/// Every sentence the fast path reads, with its call, for `meaning`.
pub fn seeds() -> Vec<(String, String, Value)> {
    index().entries.iter().filter(|e| !e.known.learnt).map(|e| (e.known.wording.clone(), e.known.tool.clone(), e.known.args.clone())).collect()
}

/// An order's wording with its blanks filled, so that the fast path reads it.
fn filled(order: &str) -> Option<String> {
    let said = [("{n}", "2"), ("{span}", "10 minutes"), ("{name}", "study"), ("{text}", "hello there"), ("{app}", "Discord"), ("{place}", "top"), ("{lang}", "German")]
        .iter()
        .fold(order.to_string(), |said, (blank, with)| said.replace(blank, with));
    (!said.contains('{')).then_some(said)
}

/// Which call each of his sentences is, as it was worked out here, beside his models: the phone takes it along. (There it took a minute
/// and more, and whoever asked him something meanwhile waited for it.)
/// (Its name says of which version it is: the phone takes another file along, and not one of the same length for the old one.)
pub const KEPT: &str = concat!("jai_examples-", env!("CARGO_PKG_VERSION"), ".json");

fn kept_in() -> Option<std::path::PathBuf> {
    crate::meaning::models_dir().map(|dir| dir.join(KEPT))
}

/// What the file holds, where it fits: on a phone that of the same version (the PC worked it out), on a PC only what this very
/// build wrote, since two builds of one version may read a sentence differently. (Worked out anew at every start, it took the
/// processor 9 to 22 seconds, and he is started several times a day: measured 2027-01-02.)
fn kept_file() -> Option<Value> {
    let kept: Value = serde_json::from_slice(&std::fs::read(kept_in()?).ok()?).ok()?;
    (crate::platform::inside() || kept["by"] == crate::fleet::BUILD).then_some(kept)
}

/// A call that holds a moment ("in ten minutes"): it was right on the day it was worked out.
fn dated(args: &Value) -> bool {
    match args {
        Value::Number(n) => n.as_f64().is_some_and(|n| n >= 1_600_000_000.0),
        Value::String(s) => s.as_bytes().windows(7).any(|w| w.starts_with(b"20") && w[2..4].iter().all(u8::is_ascii_digit) && w[4] == b'-' && w[5..].iter().all(u8::is_ascii_digit)) || s.split(|c: char| !c.is_ascii_digit()).any(|n| n.len() >= 12),
        Value::Array(all) => all.iter().any(dated),
        Value::Object(all) => all.values().any(dated),
        _ => false,
    }
}

/// Of this version's sentences, or none.
fn kept(sentences: &[(String, &'static str)]) -> Option<Vec<Option<(String, Value)>>> {
    let kept = kept_file()?;
    let calls = kept["calls"].as_array().filter(|calls| kept["of"] == json!(of_these(sentences)) && calls.len() == sentences.len())?;
    let call = |call: &Value, say: &str| {
        let (tool, args) = (call[0].as_str()?.to_string(), call[1].clone());
        if dated(&args) { call_of(say) } else { Some((tool, args)) }
    };
    Some(calls.iter().zip(sentences).map(|(kept, (say, _))| call(kept, say)).collect())
}

/// What `meaning` made of its own lines, from the same file: `of` names the lines.
pub fn kept_deeds(of: &str) -> HashMap<String, Option<(String, bool)>> {
    let kept = kept_file().filter(|kept| kept["deeds_of"] == of).unwrap_or_default();
    let deed = |deed: &Value| Some((deed[0].as_str()?.to_string(), deed[1].as_bool()?));
    kept["deeds"].as_object().into_iter().flatten().map(|(say, kept)| (say.clone(), deed(kept))).collect()
}

/// Keeps them beside the calls, which are there by now (`seeds`).
pub fn keep_deeds(of: &str, deeds: &HashMap<String, Option<(String, bool)>>) {
    if let (Some(mut kept), Some(path)) = (kept_file(), kept_in()) {
        (kept["deeds_of"], kept["deeds"]) = (json!(of), json!(deeds));
        let _ = std::fs::write(path, kept.to_string());
    }
}

/// What these sentences are, and the version that reads them.
fn of_these(sentences: &[(String, &'static str)]) -> String {
    let mut hasher = DefaultHasher::new();
    (env!("CARGO_PKG_VERSION"), sentences).hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

fn build() -> Index {
    // (Sentence, other words for the same thing.)
    let mut sentences: Vec<(String, &'static str)> = Vec::new();
    sentences.extend(crate::exhaustive_scenario_verifier::CASES.iter().map(|case| (case.say.to_string(), "")));
    sentences.extend(crate::live_self_tester::sentences().map(|say| (say.to_string(), "")));
    sentences.extend(crate::did_you_mean::known().iter().filter_map(|(order, others)| Some((filled(order)?, *others))));
    sentences.extend(crate::ways::canons().into_iter().filter_map(|order| Some((filled(order)?, ""))));
    // (What his changes page tells Sir to say for each feature, without his name before it.)
    sentences.extend(crate::changes::EXPLANATIONS.iter().flat_map(|e| e.say).map(|say| (say.trim_start_matches("Jay, ").to_string(), "")));
    let mut seen = HashSet::new();
    sentences.retain(|(say, _)| seen.insert(key(say)));
    let calls = kept(&sentences).unwrap_or_else(|| {
        let calls: Vec<Option<(String, Value)>> = sentences.iter().map(|(say, _)| call_of(say)).collect();
        if !cfg!(test) && !crate::platform::in_test_session() && !crate::platform::inside() {
            if let Some(path) = kept_in() {
                let _ = std::fs::write(&path, json!({ "of": of_these(&sentences), "by": crate::fleet::BUILD, "calls": calls }).to_string());
                // (Those of the versions before it are of no use to anybody.)
                let old = path.parent().and_then(|dir| std::fs::read_dir(dir).ok()).into_iter().flatten().flatten().map(|file| file.path());
                old.filter(|file| *file != path && file.file_name().and_then(|name| name.to_str()).is_some_and(|name| name.starts_with("jai_examples-") && name.ends_with(".json"))).for_each(|file| _ = std::fs::remove_file(file));
            }
        }
        calls
    });
    let seeds: Vec<(Known, &'static str)> = (sentences.into_iter().zip(calls))
        .filter_map(|((say, others), call)| call.map(|(tool, args)| (Known { wording: say.trim_end_matches('.').to_string(), tool, args, learnt: false }, others)))
        .collect();
    // (An order learnt while the fast path did not know its words, which it now reads another
    // way, is forgotten: "activate party lyrics mode" was learnt as the HUD's lyrics on 3.23.1,
    // and as an example it would lead the router there again.)
    let learnt: Vec<Known> = crate::kit::list(KIND)
        .into_iter()
        .filter_map(|(_, kept, _)| Some(Known { wording: kept["said"].as_str()?.to_string(), tool: kept["tool"].as_str()?.to_string(), args: kept["args"].clone(), learnt: true }))
        .filter(|known| {
            // (Only a plain other call: an answer, or a call no example shows, may be the fast
            // path reading it out of the context it was learnt in.)
            let stale = leans(&known.wording) || call_of(&known.wording).is_some_and(|call| call != (known.tool.clone(), known.args.clone()));
            if stale {
                crate::kit::remove(KIND, &key(&known.wording));
                tracing::info!("[EXAMPLES] Forgotten: '{}' is no longer {} {}, the fast path reads it", known.wording, known.tool, known.args);
            }
            !stale
        })
        .collect();
    // How telling each piece is, among the seeds.
    let mut found_in: HashMap<u64, f32> = HashMap::new();
    for (known, others) in &seeds {
        let mut own = HashMap::new();
        pieces(&known.wording, 1.0, &mut own);
        pieces(others, 1.0, &mut own);
        for piece in own.into_keys() {
            *found_in.entry(piece).or_default() += 1.0;
        }
    }
    let total = seeds.len().max(1) as f32;
    let mut index = Index {
        entries: Vec::with_capacity(seeds.len() + learnt.len()),
        idf: found_in.into_iter().map(|(piece, n)| (piece, ((total + 1.0) / (n + 1.0)).ln() + 1.0)).collect(),
        rare: (total + 1.0).ln() + 1.0,
        learnt: HashMap::new(),
        last: None,
    };
    for (known, others) in seeds {
        index.add(known, others);
    }
    for known in learnt {
        index.add(known, "");
    }
    index
}

// ------------------------------------------------------------------------ the nearest ----

/// The orders he knows nearest to a sentence, the nearest first, with how near (0 … 1). The
/// same call is among them `PER_CALL` times at most.
#[cfg(test)]
fn nearest(text: &str, most: usize) -> Vec<(f32, Known)> {
    distinct(index().ranked(text).into_iter().filter(|(near, _)| *near > 0.0), most)
}

/// What the router is asked for a sentence.
pub struct Brief {
    /// The message: the tools, the examples, the sentence.
    pub message: String,
    /// How near the nearest order he knows is (0 … 1).
    pub best: f32,
    /// How likely the likeliest tool is meant (0 … 1): by an order of it, or by its own words.
    pub likely: f32,
    /// The sentence says a word of that tool's name that few tools bear ("screen time", not
    /// "check" or "manage").
    named: bool,
    /// The tools that may be meant, the likeliest first (some have no schema: the fast path's own).
    pub tools: Vec<String>,
    /// By what it means, the sentence is no order at all (`meaning`).
    talk: bool,
}

/// The router's message for a sentence: the tools that may be meant, orders he knows of those
/// tools with their calls, and the sentence itself. A tool may be meant by an order of its own
/// that is near the sentence, or by its own words (name, arguments, description) holding the
/// sentence's. `defs`: every tool's schema (`ToolContext::definitions`).
pub fn brief(text: &str, defs: &[Value]) -> Brief {
    let reading = crate::meaning::read(text);
    // (Before the index is held: the fast path is asked what each wording calls.)
    let meant: Vec<(f32, Known)> = reading
        .iter()
        .flat_map(|reading| &reading.nearest)
        .filter_map(|n| call_of(&n.say).map(|(tool, args)| (as_by_words(n.near), Known { wording: n.wording.clone(), tool, args, learnt: false })))
        .collect();
    let index = index();
    let mut ranked = index.ranked(text);
    ranked.extend(meant.iter().map(|(near, known)| (*near, known)));
    ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
    let best = ranked.first().map_or(0.0, |(near, _)| *near);
    let mut likely: Vec<(f32, &str)> = Vec::new();
    for (near, known) in ranked.iter().take_while(|(near, _)| *near >= FAINT_ORDER) {
        if !likely.iter().any(|(_, tool)| *tool == known.tool) {
            likely.push((*near, known.tool.as_str()));
        }
    }
    for (share, def) in by_their_own_words(text, defs).into_iter().filter(|(share, _)| *share >= FAINT_WORDS) {
        let Some(name) = def["function"]["name"].as_str() else { continue };
        match likely.iter_mut().find(|(_, tool)| *tool == name) {
            Some((score, _)) => *score += share * OWN_WORDS,
            None => likely.push((share * OWN_WORDS, name)),
        }
    }
    likely.sort_by(|a, b| b.0.total_cmp(&a.0));
    // Only the tools about as likely as the likeliest: where one stands out, the model reads
    // that one and its orders, not four (the processor takes five milliseconds a token).
    let top = likely.first().map_or(0.0, |(score, _)| *score);
    likely.retain(|(score, _)| *score >= top * NEAR_TOP);
    likely.truncate(TOOL_LINES);
    // The orders shown are those of the tools shown, the nearest of each, and the likeliest
    // tool's last: the model leans on what it read last. (An order of a tool the sentence does
    // not mean, shown for a few shared letters, was followed.)
    let each = if likely.len() == 1 { PER_TOOL + 1 } else { PER_TOOL };
    let mut examples: Vec<(f32, Known)> = Vec::new();
    for (_, tool) in likely.iter().rev() {
        let of_it = distinct(ranked.iter().filter(|(_, known)| known.tool == *tool).copied(), each);
        examples.extend(of_it.into_iter().rev());
    }
    examples.drain(..examples.len().saturating_sub(SHOWN));
    if examples.is_empty() {
        // (None of those tools has an order among the seeds: the nearest two show how a call is written.)
        examples = distinct(ranked.iter().copied(), PER_TOOL);
        examples.reverse();
    }
    let mut message = String::from("TOOLS\n");
    for def in likely.iter().filter_map(|(_, tool)| defs.iter().find(|d| d["function"]["name"] == *tool)) {
        message.push_str(&line(def, &examples, text));
        message.push('\n');
    }
    message.push_str("\nEXAMPLES\n");
    for (_, known) in &examples {
        message.push_str(&format!("Sir: {}\nCall: {} {}\n", known.wording, known.tool, known.args));
    }
    message.push_str(&format!("\nNOW\nSir: {}", text.trim()));
    let said = crate::ear::words(text);
    let bearers = |word: &str| defs.iter().filter(|d| d["function"]["name"].as_str().is_some_and(|name| name.split('_').any(|w| w == word))).count();
    let named = likely.first().is_some_and(|(_, tool)| tool.split('_').any(|word| word.len() >= 4 && said.iter().any(|w| w == word) && bearers(word) <= 3));
    let talk = reading.is_some_and(|reading| reading.is_talk());
    Brief { message, best, likely: likely.first().map_or(0.0, |(score, _)| score.min(1.0)), named, tools: likely.into_iter().map(|(_, tool)| tool.to_string()).collect(), talk }
}

/// How near two sentences are in meaning, on the scale of their words: 0.9 is the same thing,
/// 0.5 only the same subject.
fn as_by_words(near: f32) -> f32 {
    ((near - 0.4) / 0.5).clamp(0.0, 1.0)
}

/// A tool's line in the brief. One with dozens of arguments (the interface's has forty-six)
/// shows those the examples use, those it cannot do without and those whose own words the
/// sentence shares: the rest would be a page the model reads for nothing.
fn line(def: &Value, examples: &[(f32, Known)], text: &str) -> String {
    let full = crate::tools::signature(def);
    if full.len() <= LINE {
        return full;
    }
    let f = &def["function"];
    let said: HashSet<String> = crate::ear::words(text).into_iter().collect();
    let used: HashSet<&str> = examples.iter().filter(|(_, known)| f["name"] == known.tool.as_str()).filter_map(|(_, known)| known.args.as_object()).flat_map(|args| args.keys().map(String::as_str)).collect();
    let required: Vec<&str> = f["parameters"]["required"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let mut slim = def.clone();
    if let Some(arguments) = slim["function"]["parameters"]["properties"].as_object_mut() {
        arguments.retain(|argument, _| used.contains(argument.as_str()) || required.contains(&argument.as_str()) || argument.split('_').any(|word| said.contains(word)));
    }
    crate::tools::signature(&slim)
}

/// For each word or triple, the tools that carry it and how much it counts there.
struct ToolWords {
    definitions: Vec<Value>,
    hits: HashMap<u64, Vec<(usize, f32)>>,
}

fn tool_words(defs: &[Value]) -> ToolWords {
    let mut hits: HashMap<u64, Vec<(usize, f32)>> = HashMap::new();
    for (i, def) in defs.iter().enumerate() {
        let f = &def["function"];
        let arguments: Vec<String> = f["parameters"]["properties"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(name, p)| format!("{name} {}", p["enum"].as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>().join(" ")))
            .collect();
        // A word counts by where the tool has it: in its name wholly, among its arguments and
        // their values for less, in its description for least (a description holds half the
        // dictionary: "screen", "left", "up" and "full" each named a dozen tools).
        let mut card: HashMap<u64, f32> = HashMap::new();
        for (words, counts) in [(f["name"].as_str().unwrap_or("").replace('_', " "), 1.0), (arguments.join(" ").replace('_', " "), 0.6), (f["description"].as_str().unwrap_or("").to_string(), 0.3)] {
            let mut held = HashMap::new();
            pieces(&words, 1.0, &mut held);
            for piece in held.into_keys() {
                let has = card.entry(piece).or_default();
                *has = has.max(counts);
            }
        }
        for (piece, weight) in card {
            hits.entry(piece).or_default().push((i, weight));
        }
    }
    ToolWords { definitions: defs.to_vec(), hits }
}

/// Score only tools with words in common. A skill can change under the same name, so
/// keep just the current set and compare its full definitions, in order.
fn by_their_own_words<'a>(text: &str, defs: &'a [Value]) -> Vec<(f32, &'a Value)> {
    static WORDS: Mutex<Option<ToolWords>> = Mutex::new(None);
    let mut previous = WORDS.lock().unwrap_or_else(|e| e.into_inner());
    if previous.as_ref().is_none_or(|p| p.definitions != defs) {
        *previous = Some(tool_words(defs));
    }
    let hits = &previous.as_ref().unwrap().hits;
    let total = defs.len().max(1) as f32;
    let mut said = HashMap::new();
    pieces(text, 1.0, &mut said);
    let mut whole = 0.0;
    let mut scores = vec![0.0; defs.len()];
    for (piece, weight) in said {
        let tools = hits.get(&piece).map(Vec::as_slice).unwrap_or_default();
        let telling = ((total + 1.0) / (tools.len() as f32 + 1.0)).ln() + 1.0;
        let amount = weight * telling;
        whole += amount;
        for &(i, has) in tools {
            scores[i] += amount * has;
        }
    }
    scores.into_iter().zip(defs).filter(|(score, _)| *score > 0.0).map(|(score, def)| (score / whole, def)).collect()
}

/// Words of talking: what begins with one is said, not done ("tell me a joke").
const TALKING: &[&str] = &["tell", "explain", "describe", "say", "define", "sing", "teach", "erzähl", "erklär", "erkläre", "sag", "beschreib"];

/// Whether Sir asks for something to be done ("turn off the kitchen lights", "can you book me a
/// flight"), not said ("tell me a joke", "can you write me a poem"). When no call carried it
/// out, the conversation is told so: a small model given no tools says it is done (2026-12-02
/// lab: "turn off the kitchen lights" → "I have turned off the kitchen lights").
pub fn asks_a_deed(text: &str) -> bool {
    const ASKING: &[&str] = &["can", "could", "would", "will", "you", "please", "hey", "jay", "jai", "kannst", "könntest", "du", "bitte", "mal"];
    const SAYING: &[&str] = &[
        "give", "recommend", "suggest", "summarize", "summarise", "translate", "guess", "imagine", "compare", "calculate", "write", "erzähle", "erkläre", "beschreibe", "gib", "empfiehl",
        "übersetz", "übersetze", "schreib", "schreibe",
    ];
    let words = crate::ear::words(text);
    let said = words.iter().find(|w| !ASKING.contains(&w.as_str())).is_some_and(|w| TALKING.contains(&w.as_str()) || SAYING.contains(&w.as_str()));
    !said && text.split([',', ';', '.', '!']).any(crate::did_you_mean::looks_like_an_order)
}

impl Brief {
    /// Whether the sentence is worth the router's time (`WORTH`): small talk and what nothing
    /// of his is near go straight to the conversation. A question may be worth it: what the
    /// router then calls for it may only read (the turn's own check).
    pub fn worth_routing(&self, text: &str) -> bool {
        if self.talk {
            return false;
        }
        // What begins with a word of talking is the conversation's unless a tool plainly is
        // meant ("tell me a joke" shared its "tell me" with an order and came back as a rule
        // for when he hears a joke; "tell me what is on my calendar" is a rule's anyway).
        let words = crate::ear::words(text);
        let talks = words.first().is_some_and(|first| TALKING.contains(&first.as_str()));
        // (An order may follow a remark: "I can't hear anything, make it louder".)
        if !talks && text.split([',', ';', '.', '!']).any(crate::did_you_mean::looks_like_an_order) {
            return self.likely >= WORTH_ORDER;
        }
        // What is said to him about himself is talk ("how are you today?" came back as the
        // screen time of today, live, 2026-12-01: it shares "today" with that order and with the
        // tool's values): only an order that is very near makes it one of his. Any other remark
        // or question needs an order that is near, or a tool that is likely and named.
        let to_him = words.iter().any(|w| ["you", "your", "youre", "yourself", "du", "dich", "dir", "dein", "deine"].contains(&w.as_str()));
        // ("I'm so tired" muted the music, "I failed my test" looked for a note: how he is and what happened to him is
        // talk, unless it says nearly what one of his orders does. What he can't do is a wish.)
        let of_himself = words.first().is_some_and(|first| ["i", "im", "ive", "my", "we", "ich", "mein", "meine", "wir"].contains(&first.as_str()));
        let trouble = words.iter().any(|w| ["cant", "cannot", "dont", "doesnt", "wont", "can't", "don't", "doesn't", "won't", "nicht", "kein", "keine"].contains(&w.as_str()));
        if of_himself && !trouble && crate::intents::only_tells(text) {
            return self.best >= 0.72;
        }
        let near = self.best >= (if to_him { WORTH_LIKELY } else { WORTH });
        words.len() >= 3 && (near || (!to_him && self.named && self.likely >= WORTH_LIKELY))
    }
}

// -------------------------------------------------------------------- the router's answer ----

/// The calls in the router's answer ("Call: control_music {"action":"next_track"}", one a
/// line). `known`: the names a call may bear; one the model spelt its own way is put right,
/// one that is no tool is no call. Empty: "Call: none", or nothing that can be carried out.
pub fn calls(answer: &str, known: &[String]) -> Vec<(String, Value)> {
    answer
        .lines()
        .filter_map(|line| line.trim().strip_prefix("Call:"))
        .filter_map(|call| {
            let call = call.trim();
            let (name, args) = match call.find('{') {
                Some(at) => (&call[..at], serde_json::from_str::<Value>(&call[at..call.rfind('}')? + 1]).ok()?),
                None => (call, json!({})),
            };
            let name = crate::tools::canonical_tool_name(name.trim().trim_end_matches([':', ',']), known)?;
            Some((name, tidy(args)))
        })
        .take(3)
        .collect()
}

/// Arguments without what a model writes for "nothing": null and the empty string.
fn tidy(args: Value) -> Value {
    match args {
        Value::Object(map) => Value::Object(map.into_iter().filter(|(_, v)| !v.is_null() && v.as_str() != Some("")).collect()),
        other => other,
    }
}

/// A call as its tool takes it. Arguments the tool does not have are left out. One that must
/// be one of a fixed set of values and is not (the model's own word for it: "skip_track",
/// "set_shuffle_on") becomes the value that shares most of its words, else the value the
/// nearest order of that tool has there, when one is near the sentence. None: nothing says
/// which value was meant, and the call is not carried out; nor is one Sir took back for this
/// very sentence. `defs`: every tool's schema (a tool without one, the fast path's own, is
/// taken as written).
#[cfg(test)]
pub fn fitted(text: &str, call: (String, Value), defs: &[Value]) -> Option<(String, Value)> {
    fitted_after("", text, call, defs)
}

/// The same for a sentence that goes on with the one `before` ("and what about tomorrow?"): its names are his too.
pub fn fitted_after(before: &str, text: &str, call: (String, Value), defs: &[Value]) -> Option<(String, Value)> {
    let (tool, mut args) = fit(text, call, defs)?;
    let foreign = copied(&format!("{before} {text}"), &tool, &args, defs);
    if !foreign.is_empty() {
        tracing::info!("[EXAMPLES] {tool} {args}: {} stands in an example, not in his sentence", foreign.join(", "));
        if !crate::tools::only_looks(&tool, &args) {
            return None;
        }
        args.as_object_mut()?.retain(|slot, _| !foreign.contains(slot));
    }
    Some((tool, args)).filter(|(tool, args)| {
        // A model guess must never become a search query or an unverified shortcut.
        // Situations have their own bounded, scene-aware interpretation.
        if matches!(tool.as_str(), crate::situations::TOOL | crate::youtube::TOOL) || unsupported_guess(text, tool, args) {
            return false;
        }
        if tool == crate::printing::TOOL && !crate::print_job::names_spool(text, args) {
            return false;
        }
        let taken_back = refused(text, tool, args);
        if taken_back {
            tracing::info!("[EXAMPLES] {tool} {args} is what Sir took back for this sentence: not again");
        }
        !taken_back
    })
}

/// The arguments that hold a name out of an example ("Not now, in two hours" set a limit for Fortnite,
/// 2026-12-29): it stands with a capital in an order he knows, and nothing Sir said sounds like it.
fn copied(text: &str, tool: &str, args: &Value, defs: &[Value]) -> Vec<String> {
    let slots = defs.iter().find(|d| d["function"]["name"] == tool).map(|d| &d["function"]["parameters"]["properties"]);
    let sound = |words: &[String]| crate::intent_engine::sound_key(&words.concat());
    let said = crate::ear::words(text);
    let heard = |name: &str| {
        let words = crate::ear::words(name);
        let key = sound(&words);
        (1..=words.len() + 1).any(|many| said.windows(many).any(|part| crate::intent_engine::sound_similarity(&sound(part), &key) >= 0.7))
    };
    let named = |wording: &str, name: &str| wording.to_lowercase().find(&name.to_lowercase()).filter(|at| *at > 0).and_then(|at| wording.get(at..)).is_some_and(|rest| rest.starts_with(char::is_uppercase));
    let index = index();
    let known = |slot: &str, name: &str| index.entries.iter().map(|entry| &entry.known).any(|known| known.tool == tool && known.args[slot].as_str().is_some_and(|value| value.eq_ignore_ascii_case(name)) && named(&known.wording, name));
    let free = |slot: &str| slots.is_none_or(|slots| slots[slot]["enum"].is_null());
    args.as_object().into_iter().flatten().filter(|(slot, value)| free(slot) && value.as_str().is_some_and(|name| known(slot, name) && !heard(name))).map(|(slot, _)| slot.clone()).collect()
}

fn fit(text: &str, (tool, args): (String, Value), defs: &[Value]) -> Option<(String, Value)> {
    let Some(properties) = defs.iter().find(|d| d["function"]["name"] == tool.as_str()).and_then(|d| d["function"]["parameters"]["properties"].as_object()) else { return Some((tool, args)) };
    let Some(given) = args.as_object() else { return Some((tool, args)) };
    let words = |value: &str| value.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect::<HashSet<String>>();
    let mut fitted = serde_json::Map::new();
    for (name, value) in given.iter().filter(|(name, _)| properties.contains_key(*name)) {
        if tool == crate::printing::TOOL && name == "eur_kg" && !crate::print_job::gave_price(text, value) {
            continue;
        }
        let allowed: Vec<&str> = properties[name]["enum"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let Some(written) = value.as_str().filter(|v| !allowed.is_empty() && !allowed.contains(v)) else {
            fitted.insert(name.clone(), value.clone());
            continue;
        };
        // A hardware ID or material can't be inferred from a similar order.
        if tool == crate::printing::TOOL && name == "material" {
            fitted.insert(name.clone(), json!(crate::print_job::material(written)?));
            continue;
        }
        if tool == crate::esp32::TOOL && name == "board" {
            let id = written.to_ascii_lowercase().replace([' ', '-', '.'], "");
            let key = crate::circuits::board(written).map_or_else(|| id.strip_prefix("esp32").unwrap_or(&id), |b| b.key);
            fitted.insert(name.clone(), json!(allowed.into_iter().find(|&v| v == key)?));
            continue;
        }
        let own = words(written);
        let mut shared: Vec<(usize, &str)> = allowed.iter().map(|v| (words(v).intersection(&own).count(), *v)).collect();
        shared.sort_by(|a, b| b.0.cmp(&a.0));
        let meant = match shared.as_slice() {
            [(most, value), rest @ ..] if *most > 0 && rest.first().is_none_or(|(next, _)| next < most) => Some(value.to_string()),
            _ => index().ranked(text).into_iter().take_while(|(near, _)| *near >= WORTH).filter(|(_, known)| known.tool == tool).find_map(|(_, known)| known.args[name].as_str().filter(|v| allowed.contains(v)).map(str::to_string)),
        };
        tracing::info!("[EXAMPLES] {tool}: \"{written}\" is no {name}; {}", meant.as_ref().map_or("nothing says which was meant".to_string(), |m| format!("taken as \"{m}\"")));
        fitted.insert(name.clone(), Value::String(meant?));
    }
    // (A timer without its length ran one minute: it is as long as he said.)
    if tool == "create_or_update_widget" && fitted.get("mode").is_some_and(|mode| mode == "countdown") && !fitted.contains_key("duration_secs") {
        let said = crate::ear::words(text);
        if let Some((span, _)) = crate::listening_lock::span_in(&said.iter().map(String::as_str).collect::<Vec<_>>()) {
            fitted.insert("duration_secs".into(), json!(span.as_secs_f64()));
        }
    }
    // (Every argument it wrote was one the tool has not: what it meant is not known.)
    if fitted.is_empty() && !given.is_empty() {
        tracing::info!("[EXAMPLES] {tool} has none of the arguments written for it ({args}): no call");
        return None;
    }
    Some((tool, Value::Object(fitted)))
}

// --------------------------------------------------------------------------- the learnt ----

pub(crate) fn replayable(tool: &str, args: &Value) -> bool {
    !NOT_BY_EXAMPLE.contains(&tool) && (EVERYDAY.contains(&tool) || crate::tools::only_looks(tool, args) || crate::tools::stays_inside(tool, args))
}

/// An elliptical follow-up changes meaning from one conversation to the next.
/// Don't memorise e.g. "and tomorrow?" as a permanent calendar order.
pub fn continues_read(text: &str) -> bool {
    static MORE: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| crate::pattern::Regex::new(
        r"^(?:(?:jai|jay|hey|please|bitte) )*(?:what about|how about|and (?:what|how|for|on|in|the|next|last|this|tomorrow|today)|same (?:for|but)|instead (?:for|of)|und (?:was|wie|für|am|in|im|nächste\w*|morgen|heute)|wie siehts? .* aus|das gleiche (?:für|mit))\b"
    ).expect("read follow-ups"));
    let s = crate::ear::words(text).join(" ");
    s.len() <= 150 && MORE.is_match(&s) && !asks_a_deed(text)
}

/// "Push it back to four", "tell her I am late": who and what that is only the talk before it says,
/// and the model, which sees the sentence alone, guesses ("window: show", 2026-12-25).
pub(crate) fn leans(text: &str) -> bool {
    let words = crate::ear::words(text);
    // ("Turn it on if …", "toggle …", "…, otherwise …": how things stand picks the order, each time anew.)
    let asks = |before: &[String]| before.iter().rev().take(2).any(|w| matches!(w.as_str(), "check" | "see" | "know" | "look" | "ask" | "tell" | "find" | "out" | "sure" | "test"));
    if words.iter().enumerate().any(|(at, w)| matches!(w.as_str(), "toggle" | "unless" | "otherwise" | "falls") || matches!(w.as_str(), "if" | "wenn") && !asks(&words[..at])) {
        return true;
    }
    // ("What time is it", "is it going to rain", "I like it when …": that is nothing named before.)
    let empty = |before: &str| matches!(before, "is" | "was" | "will" | "does" | "did" | "has" | "can" | "could" | "would" | "should" | "when" | "if" | "how" | "that" | "ist" | "wird" | "wie" | "ob" | "wenn");
    words.iter().any(|w| matches!(w.as_str(), "them" | "him" | "her" | "ihn" | "ihm" | "ihnen" | "again" | "nochmal")) || words.windows(2).any(|w| matches!(w[1].as_str(), "it" | "es") && !empty(&w[0]))
}

/// Whether an order he knows is near enough to a sentence for its call to be kept for good: of
/// thirteen calls learnt from afar, nine were wrong, and a wrong one is made again every time.
pub fn sure(text: &str) -> bool {
    const NEAR: f32 = 0.72;
    brief(text, &[]).best >= NEAR
}

/// The model worked out what Sir meant and it was carried out: from now on that sentence is
/// an order he knows, and the nearest example for the ones like it. (Never in a dry run.)
pub fn learn(wording: &str, tool: &str, args: &Value) {
    let said = key(wording);
    if said.split(' ').count() < 2 || crate::live_self_tester::dry() || NOT_BY_EXAMPLE.contains(&tool) || continues_read(wording) || leans(wording) || unsupported_guess(wording, tool, args) {
        return;
    }
    let uses = crate::kit::get(KIND, &said).and_then(|kept| kept["uses"].as_u64()).unwrap_or(0) + 1;
    if crate::kit::put(KIND, &said, &json!({ "said": wording.trim(), "tool": tool, "args": args, "uses": uses })).is_err() {
        return;
    }
    tracing::info!("[EXAMPLES] Learnt: '{}' is {tool} {args}", wording.trim());
    let mut index = index();
    index.drop_learnt(wording);
    index.add(Known { wording: wording.trim().to_string(), tool: tool.to_string(), args: args.clone(), learnt: true }, "");
    index.last = Some((said, Instant::now(), (tool.to_string(), args.clone())));
}

/// An order found by its meaning is carried out: "that's not what I meant" is about it.
pub fn understood(wording: &str, tool: &str, args: &Value) {
    index().last = Some((key(wording), Instant::now(), (tool.to_string(), args.clone())));
}

/// The call of a sentence Sir has said before and the model worked out then, when it may be
/// replayed without asking the model again.
pub fn remembered(text: &str) -> Option<(String, Value)> {
    if continues_read(text) || leans(text) { return None; }
    let said = key(text);
    let mut index = index();
    let (tool, args) = index.learnt.get(&said).filter(|(tool, args)| replayable(tool, args))?.clone();
    // ("Move the party lyrics to my TV" was learnt as an order for the second monitor.)
    let elsewhere = tool == "move_window_to_monitor" && crate::tv::named(text);
    if elsewhere || unsupported_guess(text, &tool, &args) || tool == crate::printing::TOOL && !crate::print_job::names_spool(text, &args) {
        return None;
    }
    index.last = Some((said, Instant::now(), (tool.clone(), args.clone())));
    Some((tool, args))
}

/// A duration alone is neither a sleep calculation nor permission to change
/// all the PC's sound. Apply the same check to older learnt calls.
fn unsupported_guess(text: &str, tool: &str, args: &Value) -> bool {
    let action = args["action"].as_str().unwrap_or_default();
    if tool == crate::kit_quick::TOOL && action == "sleep" {
        return !crate::intents::only_asks(text)
            && !crate::ear::words(text).iter().any(|w| matches!(w.as_str(), "when" | "wann" | "calculate" | "berechne" | "cycles" | "schlafzyklen" | "much" | "long" | "lange" | "viel"));
    }
    if !matches!(tool, "control_audio_mixer" | "media_and_volume_control") {
        return false;
    }
    let cues: &[&str] = match action {
        "mute_master" | "mute" => &["mute", "silence", "sound off", "audio off", "stumm", "stummschalten", "lautlos", "ton aus"],
        "unmute_master" | "unmute" => &["unmute", "sound on", "audio on", "sound back", "ton an", "ton wieder an", "laut schalten"],
        "set_master" | "change_master" | "set_volume" | "volume_up" | "volume_down" =>
            &["volume", "sound", "audio", "quieter", "louder", "softer", "turn it down", "turn it up", "lautstärke", "lautstaerke", "leiser", "lauter", "ton"],
        _ => return false,
    };
    let words = crate::ear::words(text);
    let phrase = format!(" {} ", words.join(" "));
    crate::intents::only_asks(text) || words.iter().any(|w| matches!(w.as_str(), "dont" | "not" | "never" | "nicht" | "nie"))
        || !cues.iter().any(|cue| phrase.contains(&format!(" {cue} ")))
}

/// "That's not what I meant": what was learnt or replayed a moment ago is forgotten, and that
/// call is never made for that sentence again (the model, asked anew, would write it again).
/// The sentence it was, if there was one.
fn take_back() -> Option<String> {
    let mut index = index();
    let (said, _, (tool, args)) = index.last.take().filter(|(_, at, _)| at.elapsed() < TAKE_BACK)?;
    let _ = crate::kit::put(REFUSED, &said, &json!({ "tool": tool, "args": args }));
    crate::kit::remove(KIND, &said);
    index.drop_learnt(&said);
    Some(said)
}

/// Whether Sir took this very call back for this very sentence.
pub fn refused(text: &str, tool: &str, args: &Value) -> bool {
    crate::kit::get(REFUSED, &key(text)).is_some_and(|was| was["tool"] == tool && was["args"] == *args)
}

/// The orders learnt from Sir, the newest last.
pub fn learnt() -> Vec<Known> {
    index().entries.iter().filter(|e| e.known.learnt).map(|e| e.known.clone()).collect()
}

/// What Sir says about what he learnt ("what have you learnt", "forget what you learnt",
/// "that's not what I meant"), carried out, with his answer.
pub fn command(text: &str) -> Option<String> {
    let said = key(text);
    let said = said.trim_start_matches("jai ").trim_start_matches("jay ");
    let any = |phrases: &[&str]| phrases.iter().any(|p| said == *p || said.strip_prefix(p).is_some_and(|rest| rest.starts_with(' ')));
    if any(&["thats not what i meant", "that is not what i meant", "that was wrong", "that was the wrong thing", "das meinte ich nicht", "das habe ich nicht gemeint", "das war falsch"]) {
        return Some(match take_back() {
            Some(order) => format!("My mistake, Sir. \"{order}\" won't do that again."),
            None => "I have learnt nothing just now that I could take back, Sir.".to_string(),
        });
    }
    if any(&["forget what you learnt", "forget what you learned", "forget everything you learnt", "forget everything you learned", "forget the orders you learnt", "forget the orders you learned", "vergiss was du gelernt hast"]) {
        let all = learnt();
        let mut index = index();
        for known in &all {
            crate::kit::remove(KIND, &key(&known.wording));
            index.drop_learnt(&known.wording);
        }
        crate::kit::clear(REFUSED);
        return Some(match all.len() {
            0 => "There was nothing to forget, Sir.".to_string(),
            1 => "Forgotten, Sir: the one order I had learnt from you.".to_string(),
            n => format!("Forgotten, Sir: all {n} orders I had learnt from you."),
        });
    }
    if any(&["what have you learnt", "what have you learned", "what did you learn", "which orders have you learnt", "which orders have you learned", "was hast du gelernt"]) {
        let all = learnt();
        if all.is_empty() {
            return Some("Nothing yet, Sir: every order so far was one I knew already.".to_string());
        }
        let list: Vec<String> = all.iter().rev().take(12).map(|known| format!("- \"{}\" is {} {}", known.wording, known.tool, known.args)).collect();
        let spoken = if all.len() == 1 { "One order so far, Sir. It is in the chat.".to_string() } else { format!("{} orders so far, Sir. The newest are in the chat.", all.len()) };
        return Some(format!("What I have learnt from you:\n{}\nSpoken: {spoken}", list.join("\n")));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_worked_out_once_is_right_later_too() {
        // A moment is worked out anew, a day that was named and everything else is not.
        for late in [json!({ "due_ms": 1798904700000i64 }), json!({ "offer": { "start_time": "2027-01-08 15:00" } }), json!({ "id": "note_1798841615678_0" }), json!({ "until": 1798873200 })] {
            assert!(dated(&late), "{late}");
        }
        for plain in [json!({ "at": "16:00", "day": "tomorrow" }), json!({ "level": 2048, "year": "2024" }), json!({ "n": 100.5, "list": ["a", 7] }), json!(null)] {
            assert!(!dated(&plain), "{plain}");
        }
    }

    fn tools_shown(said: &str) -> Vec<String> {
        brief(said, &crate::tools::definitions_with(Vec::new())).tools
    }

    #[test]
    fn a_repeated_name_does_not_outweigh_the_request() {
        let mut once = HashMap::new();
        pieces("which camera is better, red or blue?", 1.0, &mut once);
        let mut repeated = HashMap::new();
        pieces("which camera is better, red camera or blue CAMERA?", 1.0, &mut repeated);
        pieces("camera", 0.5, &mut repeated);
        assert_eq!(once, repeated);
    }

    #[test]
    fn tool_word_index_tracks_edits_order_and_unicode() {
        let mut word = HashMap::new();
        pieces("Äpfel", 1.0, &mut word);
        assert_eq!(word.len(), 6);
        for triple in ["^äp", "äpf", "pfe", "fel", "el$"] {
            assert_eq!(word[&hashed(1, triple)], GRAM);
        }
        let mut defs = vec![
            json!({"function":{"name":"shuffle"}}),
            json!({"function":{"name":"music","description":"shuffle"}}),
            json!({"function":{"name":"player","parameters":{"properties":{"mode":{"enum":["shuffle"]}}}}}),
        ];
        let scores = |defs: &[Value]| {
            by_their_own_words("shuffle", defs).iter().map(|(score, _)| (score * 100.0).round() as i32).collect::<Vec<_>>()
        };
        assert_eq!(scores(&defs), [100, 30, 60]);
        assert_eq!(scores(&defs), [100, 30, 60]);
        defs[1]["function"]["description"] = json!("pause");
        defs.reverse();
        assert_eq!(scores(&defs), [60, 100]);
        assert!(scores(&[]).is_empty());
        assert!(by_their_own_words("", &defs).is_empty());
    }

    /// What no call carried out is told to the conversation as not done; what is only said
    /// ("can you tell me a joke") is never taken for a deed.
    #[test]
    fn deeds_and_words_are_told_apart() {
        for deed in ["turn off the kitchen lights", "can you turn off the lights", "book me a flight to London", "please send Max a message", "Jay, close the garage"] {
            assert!(asks_a_deed(deed), "{deed}");
        }
        for words in [
            "tell me a joke", "can you tell me a joke", "write me a poem", "give me an idea for dinner", "erzähl mir einen Witz", "what is the capital of Australia", "who wrote Faust",
            "how are you today", "can you explain gravity",
        ] {
            assert!(!asks_a_deed(words), "{words}");
        }
    }

    /// The seeds are there: hundreds of sentences the fast path reads, each with its call,
    /// German and misheard ones among them, and none of a tool no example may teach.
    #[test]
    fn he_knows_hundreds_of_orders_by_example() {
        let index = index();
        let seeds: Vec<&Known> = index.entries.iter().map(|e| &e.known).filter(|k| !k.learnt).collect();
        println!("{} seeds, {} tools", seeds.len(), seeds.iter().map(|k| k.tool.as_str()).collect::<HashSet<_>>().len());
        assert!(seeds.len() >= 300, "only {} seeds", seeds.len());
        assert!(seeds.iter().any(|k| k.wording == "Zeig mir deinen Core"), "the German ones");
        assert!(seeds.iter().all(|k| !NOT_BY_EXAMPLE.contains(&k.tool.as_str())));
    }

    /// Sentences no rule reads (his log's, said his way) have the tool they mean among the
    /// few the model is shown: by an order of it he knows, or by the tool's own words ("activate
    /// shuffle" and "a pendulum" are near no order; the nearest ones, by a few shared letters,
    /// were the subtitles' and a picture's, and theirs were the only tools shown).
    #[test]
    fn a_new_wording_finds_the_orders_it_is_like() {
        let cases = [
            ("activate shuffle", "control_music"),
            ("skip this track please", "control_music"),
            ("das Lied nervt, nächstes", "control_music"),
            ("make it a bit quieter in here", "control_audio_mixer"),
            ("show me the devices in my network", "open_jai_view"),
            ("could you put the core away", "configure_interface"),
            ("mach mal den Core zu", "configure_interface"),
            ("shoe me a pendulum", "launch_interactive_simulation"),
            ("I would like to see the earth", "open_jai_view"),
        ];
        let mut missed = Vec::new();
        for (said, tool) in cases {
            let shown = tools_shown(said);
            if !shown.iter().any(|t| t == tool) {
                missed.push(format!("'{said}' ({tool}) found {shown:?}"));
            }
        }
        assert!(missed.len() <= 1, "{}", missed.join("; "));
    }

    /// A probe: how near an order, and how likely a tool, sentences of each kind are (orders
    /// said a new way, questions a tool answers, small talk). `WORTH` is set by what it prints.
    #[test]
    #[ignore = "prints; run it to set the thresholds"]
    fn probe_how_near_sentences_are() {
        let defs = crate::tools::definitions_with(Vec::new());
        let kinds: [(&str, &[&str]); 3] = [
            ("ORDER", &["activate shuffle", "skip this track please", "das Lied nervt, nächstes", "make it a bit quieter in here", "could you put the core away", "mach mal den Core zu", "mach den Core zu", "close the core", "shoe me a pendulum", "I would like to see the earth", "track the price of the RTX 5070 and tell me when it drops below 500 euros", "set an auto reply on WhatsApp that I am gaming for an hour", "search the web for the latest Minecraft update", "put on something relaxing", "get the calculator up", "I need a timer for my pizza, twelve minutes", "remember that my locker code is on the fridge", "throw the browser onto the left screen", "dim the lights of the interface a little", "give me the news from Germany", "write an email to my teacher that I am ill"]),
            ("ASKED", &["how much screen time did I have today", "do I have homework due tomorrow", "is there anything in my inbox", "how warm is it outside right now", "what's on my calendar on Friday", "how full is my disk", "who is on my network", "wie viel Uhr ist es in Tokio", "when does my next lesson start", "did anyone write to me on WhatsApp"]),
            ("TALK ", &["what do you think of pineapple on pizza?", "you are talking nonsense", "how old is the universe", "which is the better film, Iron Man or Iron Man 3?", "good morning", "whats up?", "explain briefly how a transistor works", "was ist die Hauptstadt von Kanada?", "tell me a joke", "I am so tired today", "that was a great game yesterday", "do you ever get bored", "thanks, that helped", "why is the sky blue", "I think I will go to bed soon", "you sound different today"]),
        ];
        for (kind, sentences) in kinds {
            for said in sentences {
                let brief = brief(said, &defs);
                // (What a rule of his reads never comes to the router at all.)
                let rule = call_of(said).map_or(String::new(), |(tool, args)| format!("  [a rule reads it: {tool} {args}]"));
                println!("{kind} best {:.2} likely {:.2} routed {}  '{said}' → {:?}{rule}", brief.best, brief.likely, brief.worth_routing(said) as u8, &brief.tools[..brief.tools.len().min(3)]);
                if std::env::var_os("JAI_PROBE_WHY").is_some() {
                    let orders: Vec<String> = nearest(said, 4).into_iter().map(|(near, known)| format!("{near:.2} {} '{}'", known.tool, known.wording)).collect();
                    let mut cards = by_their_own_words(said, &defs);
                    cards.sort_by(|a, b| b.0.total_cmp(&a.0));
                    let cards: Vec<String> = cards.iter().take(6).map(|(share, def)| format!("{share:.2} {}", def["function"]["name"].as_str().unwrap_or(""))).collect();
                    println!("      orders: {}\n      words:  {}", orders.join(" | "), cards.join(" | "));
                }
            }
        }
    }

    /// Small talk and what nothing of his is near never reach the router; an order said a new
    /// way does, and so does a question one of his tools answers.
    #[test]
    fn small_talk_is_near_no_order() {
        let defs = crate::tools::definitions_with(Vec::new());
        let routed = |said: &str| {
            let brief = brief(said, &defs);
            (brief.worth_routing(said), format!("'{said}': {:.2} near an order, a tool {:.2} likely", brief.best, brief.likely))
        };
        let talk = [
            "what do you think of pineapple on pizza?", "you are talking nonsense", "how old is the universe", "which is the better film, Iron Man or Iron Man 3?", "whats up?", "explain briefly how a transistor works",
            "was ist die Hauptstadt von Kanada?", "I am so tired today", "that was a great game yesterday", "do you ever get bored", "thanks, that helped", "why is the sky blue", "you sound different today", "tell me about the Romans",
            "how are you today?", "how are you doing today", "wie geht es dir heute?", "I had a long day today", "I'm stressed about my test", "I failed my test", "I'm so tired",
        ];
        for said in talk {
            let (worth, why) = routed(said);
            assert!(!worth, "{why}");
        }
        let his = [
            "activate shuffle", "can you put the core away", "mach mal den Core zu", "das Lied nervt, nächstes", "track the price of the RTX 5070 and tell me when it drops below 500 euros", "how much screen time did I have today",
            "do I have homework due tomorrow", "who is on my network",
        ];
        for said in his {
            let (worth, why) = routed(said);
            assert!(worth, "{why}");
        }
    }

    /// The router's message holds the tools, the examples with the nearest last, and the
    /// sentence; and it stays small (the processor reads every token of it).
    #[test]
    fn the_brief_is_small_and_ends_with_the_sentence() {
        let defs = crate::tools::definitions_with(Vec::new());
        let brief = brief("activate shuffle", &defs);
        println!("{}", brief.message);
        assert!(brief.message.starts_with("TOOLS\n") && brief.message.contains("\nEXAMPLES\n") && brief.message.ends_with("\nNOW\nSir: activate shuffle"));
        assert!(brief.message.contains("control_music(") && brief.message.contains("\nCall: control_music {"), "the tool it means, with an order of it");
        assert!((1..=SHOWN).contains(&brief.message.matches("\nCall: ").count()));
        let tokens = brief.message.len() / 4;
        assert!(tokens < 900, "{tokens} tokens");
        // (By the tool's own words, too: most have no order he knows by heart.)
        let said = "track the price of the RTX 5070 and tell me when it drops below 500 euros";
        let brief = super::brief(said, &defs);
        assert!(brief.message.contains("manage_price_sniper("), "{}", brief.message);
        assert!(by_their_own_words(said, &defs).iter().any(|(share, def)| *share >= FAINT_WORDS && def["function"]["name"] == "manage_price_sniper"));
    }

    #[test]
    fn the_routers_answer_is_read_as_calls() {
        let known: Vec<String> = ["control_music", "control_audio_mixer", "web_search", "open_application"].map(String::from).to_vec();
        assert_eq!(calls("Call: control_music {\"action\":\"next_track\"}", &known), vec![("control_music".to_string(), json!({"action": "next_track"}))]);
        assert!(calls("Call: none", &known).is_empty() && calls("I'm afraid I cannot, Sir.", &known).is_empty());
        // What a model writes for "nothing" is left out; a name spelt its own way is put right.
        assert_eq!(calls("Call: control_music {\"action\":\"play\",\"playlist_name\":\"\",\"song_name\":null,\"artist_name\":\"Queen\"}", &known), vec![("control_music".to_string(), json!({"action": "play", "artist_name": "Queen"}))]);
        assert_eq!(calls("Call: search_web {\"query\":\"weather in Berlin\"}", &known)[0].0, "web_search");
        // No tool of his: no call. Without arguments: none are needed.
        assert!(calls("Call: control_thoughts {\"action\":\"ask\"}", &known).is_empty());
        assert_eq!(calls("Call: web_search", &known), vec![("web_search".to_string(), json!({}))]);
        // Two orders in one sentence: two calls, in his order; broken JSON is no call.
        let two = calls("Call: control_audio_mixer {\"action\":\"mute_app\",\"app\":\"Chrome\"}\nCall: open_application {\"app_name\":\"Discord\"}", &known);
        assert_eq!(two.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["control_audio_mixer", "open_application"]);
        assert!(calls("Call: control_music {\"action\":", &known).is_empty());
    }

    #[test]
    fn contextual_guesses_are_never_permanent_or_unrequested_searches() {
        assert!(fitted("it's time to go to sleep", (crate::kit_quick::TOOL.into(), json!({"action":"sleep","bed":"now"})), &[]).is_none());
        assert!(fitted("When should I get up?", (crate::kit_quick::TOOL.into(), json!({"action":"sleep","bed":"now"})), &[]).is_some());
        assert!(fitted("I like films", (crate::youtube::TOOL.into(), json!({"action":"play","topic":"anything"})), &[]).is_none());
        assert!(fitted("I might take a nap", (crate::situations::TOOL.into(), json!({"action":"bedtime"})), &[]).is_none());
        assert!(!replayable(crate::youtube::TOOL, &json!({"action":"list"})));
        assert!(!replayable(crate::situations::TOOL, &json!({"action":"break"})));
    }

    #[test]
    fn a_name_out_of_an_example_is_not_his() {
        index().add(Known { wording: "limit Fortnite to two hours a day".into(), tool: "screen_time_report".into(), args: json!({"action":"limit","app":"Fortnite","secs":7200}), learnt: true }, "");
        index().add(Known { wording: "how is the weather in Musterstadt".into(), tool: "get_precise_location_weather".into(), args: json!({"ask":"weather","place":"Musterstadt"}), learnt: true }, "");
        let limit = |said: &str, app: &str| fitted(said, ("screen_time_report".into(), json!({"action":"limit","app":app,"secs":7200})), &[]);
        assert!(limit("Not now, in two hours", "Fortnite").is_none());
        // (Said, misheard, or no name he knows from an example.)
        assert!(limit("not more than two hours of fortnite", "Fortnite").is_some() && limit("two hours of fort night a day at most", "Fortnite").is_some());
        assert!(limit("two hours of my game", "Minesweeper").is_some());
        let weather = |before: &str| fitted_after(before, "and what about the wind", ("get_precise_location_weather".into(), json!({"ask":"weather","place":"Musterstadt"})), &[]).map(|(_, args)| args["place"].is_string());
        assert_eq!([weather("how is the weather in Musterstadt"), weather("how is the weather")], [Some(true), Some(false)], "named the sentence before");
        // (What only looks goes on without it.)
        assert_eq!(fitted("is it warm where she lives", ("get_precise_location_weather".into(), json!({"ask":"weather","place":"Musterstadt"})), &[]).map(|(_, args)| args), Some(json!({"ask":"weather"})));
    }

    #[test]
    fn a_personal_update_cannot_mute_or_change_the_master_volume() {
        let accepts = |said: &str, tool: &str, action: &str| fitted(said, (tool.into(), json!({"action":action,"seconds":1800})), &[]).is_some();
        for (tool, action) in [("control_audio_mixer", "mute_master"), ("media_and_volume_control", "mute")] {
            for said in ["I will be back in half an hour", "Ich bin gleich wieder da", "I like this music", "Don't mute me", "Why did you mute the PC?", "Unmute everything"] {
                assert!(!accepts(said, tool, action), "{said}");
            }
            assert!(accepts("Could you mute everything for half an hour?", tool, action));
            assert!(accepts("Mach alles stumm", tool, action));
        }
        assert!(!accepts("I'm back", "control_audio_mixer", "unmute_master"));
        assert!(accepts("Turn the sound back on", "control_audio_mixer", "unmute_master"));
        assert!(!accepts("I need 20 minutes", "media_and_volume_control", "set_volume"));
        assert!(accepts("Make it a little quieter", "control_audio_mixer", "change_master"));
    }

    /// The model's own word for a fixed value is put right or the call is dropped: a tool is
    /// never handed an action it does not have (2026-12-01, live: "skip this track please" came
    /// back as `{"action":"skip_track"}`, which the player has no such action for).
    #[test]
    fn a_call_is_fitted_to_its_tool() {
        let defs = crate::tools::definitions_with(Vec::new());
        let fit = |said: &str, args: Value| fitted(said, ("control_music".to_string(), args), &defs).map(|(_, args)| args);
        // By the words it shares with one value alone; an argument the tool has not is left out.
        assert_eq!(fit("activate shuffle", json!({"action": "set_shuffle_on", "mood": "fine"})), Some(json!({"action": "set_shuffle"})));
        // What is right stays as it is, free text too.
        assert_eq!(fit("play Queen", json!({"action": "play", "artist_name": "Queen"})), Some(json!({"action": "play", "artist_name": "Queen"})));
        // A word that fits no value better than another, far from every order of the tool: no call.
        assert_eq!(fit("zxqv the blorp", json!({"action": "blorp_track"})), None);
        // Nothing it wrote is an argument of the tool's: what it meant is not known, and nothing is done.
        assert_eq!(fit("dim the lights a little", json!({"brightness": "low"})), None);
        // A tool without a schema (the fast path's own) is taken as written.
        assert_eq!(fitted("x", ("privacy_board".to_string(), json!({"action": "show"})), &[]), Some(("privacy_board".to_string(), json!({"action": "show"}))));
    }

    #[test]
    fn a_maker_call_never_guesses_a_spool_or_board_from_an_example() {
        let _kit = crate::kit::test_lock();
        let defs = [crate::printing::definition(), crate::esp32::definition()];
        let spool = |text: &str, id: &str| fitted(text, (crate::printing::TOOL.into(),
            json!({"action":"set_spool","material":id,"grams":50,"eur_kg":20})), &defs).map(|(_, a)| a);
        let said = "My PLACF spool has 50 grams left";
        let a = spool(said, "PLACF").unwrap();
        assert_eq!(a["material"], "PLA-CF");
        assert!(a.get("eur_kg").is_none());
        assert!(spool(said, "PLA").is_none());
        assert!(spool(said, "ABS").is_none());
        for wrong in ["PLA+", "PLA-CF", "PETG", "unknown", "PLA and TPU"] {
            assert!(spool(&format!("My {wrong} spool has 50 g left"), "PLA").is_none());
        }
        let a = spool("Meine PLA-CF-Spule hat noch 50 g zu 20 Euro pro kg", "pla cf").unwrap();
        assert_eq!(a["eur_kg"], 20);
        let board = |id: &str| fitted("select my ESP32 board", (crate::esp32::TOOL.into(),
            json!({"action":"select","board":id})), &defs).map(|(_, a)| a["board"].clone());
        assert_eq!(board("ESP32-C3"), Some(json!("c3")));
        assert_eq!(board("esp32:esp32:esp32s3"), Some(json!("s3")));
        assert!(board("ESP32-S2").is_none());
        assert!(board("ESP32-C3 or C6").is_none());
    }

    #[test]
    fn what_only_the_talk_before_explains_is_never_learnt() {
        for said in ["Push it back to four", "tell her I am late", "put them on the wall", "close it again", "schieb es auf vier", "give it to me"] {
            assert!(leans(said), "{said}");
        }
        for said in ["What time is it in Tokyo?", "is it going to rain", "put the shuffle thing on", "I like it loud", "wie spät ist es", "make the screen bright when it gets dark"] {
            assert_eq!(leans(said), said == "I like it loud", "{said}");
        }
    }

    /// What the model worked out once is known from then on, replayed without it when that is
    /// safe, shown to the model as the nearest example, and forgotten on Sir's word.
    #[test]
    fn an_order_worked_out_once_is_known_from_then_on() {
        // (What it learns lives in the kit's store, which another test's lock clears.)
        let _kit = crate::kit::test_lock();
        let said = "Put the shuffle thing on for me, test seven";
        assert!(remembered(said).is_none());
        learn(said, "control_music", &json!({"action": "set_shuffle", "state": "on"}));
        assert_eq!(remembered("put the shuffle thing on for me test seven!"), Some(("control_music".to_string(), json!({"action": "set_shuffle", "state": "on"}))));
        let (near, first) = nearest("put the shuffle thing on, test seven", 1).remove(0);
        assert!(first.learnt && near > 0.7, "{first:?} at {near:.2}");
        assert!(command("what have you learnt").unwrap().contains("shuffle thing"));
        assert!(command("that's not what I meant").unwrap().contains("put the shuffle thing on for me test seven"));
        assert!(remembered(said).is_none() && !learnt().iter().any(|k| k.wording == said));
        assert!(command("that's not what I meant").unwrap().contains("nothing"), "taken back once");
        // What he took back is not done for that sentence again, though the model writes it again.
        let again = ("control_music".to_string(), json!({"action": "set_shuffle", "state": "on"}));
        assert_eq!(fitted(said, again.clone(), &[]), None);
        assert_eq!(fitted("turn the shuffle on, test seven", again.clone(), &[]), Some(again.clone()), "another sentence: its own affair");
        // A message is worked out anew each time: never replayed from memory.
        learn("tell my brother I am late, test seven", "send_whatsapp_message", &json!({"contact": "brother", "message": "I am late"}));
        assert!(remembered("tell my brother I am late, test seven").is_none());
        assert!(command("forget what you learnt").unwrap().starts_with("Forgotten"));
        assert!(learnt().is_empty() && command("open the mixer").is_none());
    }

    /// An order learnt before the fast path knew its words is forgotten once it reads them
    /// another way; one it still does not know, or reads the same, stays.
    #[test]
    fn an_order_the_fast_path_now_reads_otherwise_is_forgotten() {
        let _kit = crate::kit::test_lock();
        let keep = |said: &str, tool: &str, args: Value| crate::kit::put(KIND, &key(said), &json!({ "said": said, "tool": tool, "args": args, "uses": 1 })).unwrap();
        keep("activate party lyrics mode", "configure_interface", json!({"lyrics": true}));
        keep("the purple banana thing for me, test eight", "control_music", json!({"action": "set_shuffle", "state": "on"}));
        let index = build();
        assert!(!index.learnt.contains_key("activate party lyrics mode") && crate::kit::get(KIND, "activate party lyrics mode").is_none());
        let kept = key("the purple banana thing for me, test eight");
        assert!(index.learnt.contains_key(&kept), "{:?}", index.learnt.keys().collect::<Vec<_>>());
        crate::kit::remove(KIND, &kept);
    }
}
