//! What a sentence means (2026-12-25).
//!
//! A small net turns a sentence, English or German, into a point, and two that mean the same lie
//! near each other whatever words they use: "I want this racket to stop" is near "pause the
//! music". Some three hundred of his orders he knows in a dozen ways each
//! (`assets/orders_said.txt`, with plain talk beside them), the others in the sentences his rules
//! read (`examples::seeds`). What Sir says that no rule reads is compared with all of them:
//!
//! - very near to one order and to no other: it is that order, carried out as the wording his
//!   rules read for it is, at once and without the language model (`order`);
//! - near to none: it is talk, and the router is not asked (`Reading::is_talk`);
//! - in between, the router is shown the orders it is nearest to (`Reading::nearest`).
//!
//! The net is paraphrase-multilingual-MiniLM-L12-v2 (Apache-2.0) in numbers of eight bits, with
//! the pieces of words that English and German use. How much a sentence sounds like an order at
//! all is one weighed sum of its point (`assets/meaning_talk.bin`, learnt from public sentences).

use crate::pattern::re;
use ort::session::Session;
use ort::value::Tensor;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, LazyLock, Mutex, OnceLock, RwLock};
use std::time::Instant;

/// The numbers of a point.
const W: usize = 384;
static NET: &[u8] = include_bytes!("../assets/meaning.onnx");
static TALK: &[u8] = include_bytes!("../assets/meaning_talk.bin");
/// His orders as Sir might say them. A line each: a mark, the wording his rules read, other
/// wordings. `=` an order that is always the same, `~` one with a name or a number of Sir's in it
/// (the router reads that out of the sentence), `-` plain talk.
static ORDERS: &str = include_str!("../assets/orders_said.txt");

/// It is that order when it is this near to it …
const SURE: f32 = 0.75;
/// … nearer than to any other by this much …
const LEAD: f32 = 0.05;
/// … and sounds at least this much like an order at all.
const ASKS: f32 = 0.5;
/// One as near as this needs only so much of a lead: the others are orders much like it.
const VERY: (f32, f32) = (0.88, 0.02);
/// The three of them for what only looks something up.
const SEEN: (f32, f32, f32) = (0.72, 0.10, 0.20);
/// A clause this near to an order, and so much nearer than to the one the whole sentence means,
/// asks for something else: behind an "and", or a remark behind a comma.
const ELSE: [f32; 2] = [0.70, 0.85];
const NEARER: f32 = 0.10;
/// Nearer than this to no order, or hardly sounding like one: talk.
const FAR: f32 = 0.55;
const HARDLY: f32 = 0.10;
/// How many orders a reading names.
const NAMED: usize = 8;

// ------------------------------------------------------------------------------ the net ----

/// The pieces of words the net knows, each with its number and how likely it is.
static PIECES: LazyLock<HashMap<&'static str, (i64, f32)>> = LazyLock::new(|| {
    include_str!("../assets/meaning.txt").lines().enumerate().filter_map(|(i, line)| line.split_once('\t').and_then(|(piece, score)| Some((piece, (i as i64, score.parse().ok()?))))).collect()
});
const LONGEST: usize = 24;
const START: i64 = 0;
const END: i64 = 2;
const UNKNOWN: i64 = 3;

/// A sentence as the net's numbers: each word cut into the likeliest pieces.
fn numbers(text: &str) -> Vec<i64> {
    let mut ids = vec![START];
    for word in text.split_whitespace() {
        let word = format!("▁{word}");
        let at: Vec<usize> = word.char_indices().map(|(i, _)| i).chain([word.len()]).collect();
        // (The best way to every place in the word: how likely, from where, by which piece.)
        let mut best = vec![(f32::NEG_INFINITY, 0usize, UNKNOWN); at.len()];
        best[0].0 = 0.0;
        for end in 1..at.len() {
            for start in end.saturating_sub(LONGEST)..end {
                let (id, score) = match PIECES.get(&word[at[start]..at[end]]) {
                    Some(known) => *known,
                    None if end - start == 1 => (UNKNOWN, -25.0),
                    None => continue,
                };
                let sum = best[start].0 + score;
                if sum > best[end].0 {
                    best[end] = (sum, start, id);
                }
            }
        }
        let first = ids.len();
        let mut end = at.len() - 1;
        while end > 0 {
            ids.push(best[end].2);
            end = best[end].1;
        }
        ids[first..].reverse();
    }
    ids.push(END);
    ids
}

static SESSION: Mutex<Option<Session>> = Mutex::new(None);
static LAST_ASKED: AtomicU64 = AtomicU64::new(0);


/// The point of a sentence, of length one.
fn point_by(session: &mut Session, text: &str) -> Result<[f32; W], String> {
    let ids = numbers(text);
    let n = ids.len();
    let row = |values: Vec<i64>| Tensor::from_array(([1usize, n], values)).map_err(|e| e.to_string());
    let outputs = session
        .run(ort::inputs!["input_ids" => row(ids)?, "attention_mask" => row(vec![1; n])?, "token_type_ids" => row(vec![0; n])?])
        .map_err(|e| e.to_string())?;
    let (_, all) = outputs[0].try_extract_tensor::<f32>().map_err(|e| e.to_string())?;
    let mut point = [0f32; W];
    for piece in all.chunks_exact(W) {
        point.iter_mut().zip(piece).for_each(|(sum, x)| *sum += x);
    }
    let length = point.iter().map(|x| x * x).sum::<f32>().sqrt();
    if !length.is_finite() || length == 0.0 {
        return Err("the net returned nothing usable".to_string());
    }
    point.iter_mut().for_each(|x| *x /= length);
    Ok(point)
}

fn point(text: &str) -> Option<[f32; W]> {
    let mut slot = SESSION.lock().unwrap_or_else(|e| e.into_inner());
    if slot.is_none() {
        match crate::config::built_in_net(NET) {
            Ok(session) => *slot = Some(session),
            Err(e) => {
                static TOLD: OnceLock<()> = OnceLock::new();
                TOLD.get_or_init(|| tracing::warn!("[MEANING] The net could not be opened: {e}"));
                return None;
            }
        }
        crate::config::unload_when_idle(&SESSION, &LAST_ASKED, crate::config::SESSION_IDLE);
    }
    crate::config::touched(&LAST_ASKED);
    point_by(slot.as_mut()?, text).inspect_err(|e| tracing::warn!("[MEANING] {e}")).ok()
}

/// Opens the net while Sir's words are still being heard (a quarter of a second, once it was let
/// go for lying idle).
pub fn wake() {
    if known().is_some() && SESSION.try_lock().is_ok_and(|slot| slot.is_none()) {
        std::thread::spawn(|| point("hello"));
    }
}

/// A point in whole numbers of eight bits: a quarter of the memory, and as good for comparing.
fn small(point: &[f32; W]) -> [i8; W] {
    point.map(|x| (x * SCALE).round().clamp(-127.0, 127.0) as i8)
}
const SCALE: f32 = 400.0;

fn nearness(a: &[i8], b: &[i8]) -> f32 {
    a.iter().zip(b).map(|(a, b)| i32::from(*a) * i32::from(*b)).sum::<i32>() as f32 / (SCALE * SCALE)
}

/// How much a sentence sounds like an order at all (0 … 1).
fn asks(point: &[f32; W]) -> f32 {
    static WEIGHTS: LazyLock<Vec<f32>> = LazyLock::new(|| TALK.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect());
    let sum: f32 = point.iter().chain([&1.0]).zip(WEIGHTS.iter()).map(|(x, w)| x * w).sum();
    1.0 / (1.0 + (-sum).exp())
}

// ----------------------------------------------------------------------- what he knows ----

struct Order {
    /// The wording his rules read.
    say: String,
    /// It only looks something up.
    looks: bool,
    /// Always the same: no name and no number of Sir's in it.
    fixed: bool,
    /// The things its wordings speak of (`things`).
    things: HashSet<usize>,
}

struct Known {
    orders: Vec<Order>,
    /// The sentences he knows, each with its order (None: plain talk) …
    said: Vec<(String, Option<usize>)>,
    /// … and their points, one behind the other.
    points: Vec<i8>,
}

static KNOWN: RwLock<Option<Arc<Known>>> = RwLock::new(None);

fn known() -> Option<Arc<Known>> {
    KNOWN.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// What an order does, as two of them are told apart, and whether it only looks. None: his
/// rules do not read it.
fn deed(say: &str) -> Option<(String, bool)> {
    if let Some((tool, args)) = crate::examples::call_of(say) {
        return Some((format!("{tool} {args}"), crate::tools::only_looks(&tool, &args)));
    }
    // (The time, or something about the text he has selected: no tool does those.)
    let power = crate::system_power::request(say).map(|(action, _)| (format!("the PC's power: {action:?}"), false));
    power.or_else(|| crate::brain::fast_as_said(say).map(|_| (say.to_string(), true)))
}

/// A seed's own name or number ("open Discord", "volume 40"): what its call holds of its words.
fn holds_a_name(wording: &str, args: &serde_json::Value) -> bool {
    use serde_json::Value;
    // (Words of the order itself: `{"action": "start"}` in "start the party lyrics".)
    const ITS_OWN: &[&str] = &["action", "view", "ask", "state", "mode", "command", "scope", "kind", "what", "way", "id", "monitors", "reading", "window", "mode"];
    let words = crate::ear::words(wording);
    match args {
        Value::Object(map) => map.iter().any(|(key, value)| !ITS_OWN.contains(&key.as_str()) && holds_a_name(wording, value)),
        Value::Array(items) => items.iter().any(|item| holds_a_name(wording, item)),
        Value::String(value) => crate::ear::words(value).iter().any(|w| words.contains(w)),
        Value::Number(_) => words.iter().any(|w| figure(w).is_some()),
        _ => false,
    }
}

impl Known {
    /// Every sentence he knows, without its point: the lines of `ORDERS` and the seeds.
    fn gather(lines: &str, seeds: Vec<(String, String, serde_json::Value)>, deeds: &mut HashMap<String, Option<(String, bool)>>) -> Self {
        let mut found = Known { orders: Vec::new(), said: Vec::new(), points: Vec::new() };
        let mut of_deed: HashMap<String, usize> = HashMap::new();
        let mut seen: HashSet<String> = HashSet::new();
        let mut add = |found: &mut Known, wording: &str, order: Option<usize>| {
            if seen.insert(crate::ear::words(wording).join(" ")) {
                found.said.push((wording.trim().to_string(), order));
                if let Some(order) = order {
                    let of_it = things(wording);
                    found.orders[order].things.extend(of_it.into_iter().flatten());
                }
            }
        };
        let mut order = |found: &mut Known, (deed, looks): (String, bool), say: &str, fixed: bool| {
            *of_deed.entry(deed).or_insert_with(|| {
                found.orders.push(Order { say: say.to_string(), looks, fixed, things: HashSet::new() });
                found.orders.len() - 1
            })
        };
        for line in lines.lines() {
            let mut parts = line.split('\t');
            let (Some(mark), Some(say)) = (parts.next(), parts.next()) else { continue };
            if mark == "-" {
                add(&mut found, say, None);
                continue;
            }
            let Some(deed) = deeds.entry(say.to_string()).or_insert_with(|| deed(say)).clone() else {
                tracing::debug!("[MEANING] No rule reads '{say}' here");
                continue;
            };
            let its = order(&mut found, deed, say, mark == "=");
            for wording in [say].into_iter().chain(parts) {
                add(&mut found, wording, Some(its));
            }
        }
        for (wording, tool, args) in seeds {
            let its = order(&mut found, (format!("{tool} {args}"), crate::tools::only_looks(&tool, &args)), &wording, !holds_a_name(&wording, &args));
            add(&mut found, &wording, Some(its));
        }
        found
    }

    /// All the wordings of an order.
    fn wordings(&self, order: usize) -> impl Iterator<Item = &str> {
        self.said.iter().filter(move |(_, its)| *its == Some(order)).map(|(wording, _)| wording.as_str())
    }

    /// Their points: from the file they were kept in last time, the new ones worked out (one core
    /// for some twenty seconds the first time) and kept.
    fn place(&mut self, kept: Option<&Path>) -> Result<usize, String> {
        let name = |wording: &str| {
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            (NET.len(), wording).hash(&mut hasher);
            hasher.finish()
        };
        let mut old: HashMap<u64, [i8; W]> = HashMap::new();
        for entry in kept.and_then(|path| std::fs::read(path).ok()).unwrap_or_default().chunks_exact(8 + W) {
            let (name, point) = entry.split_at(8);
            old.insert(u64::from_le_bytes(name.try_into().unwrap_or_default()), std::array::from_fn(|i| point[i] as i8));
        }
        let (mut session, mut new) = (None, 0);
        self.points.clear();
        for (wording, _) in &self.said {
            let point = match old.get(&name(wording)) {
                Some(point) => *point,
                None => {
                    new += 1;
                    if session.is_none() {
                        session = Some(crate::config::built_in_net(NET)?);
                    }
                    small(&point_by(session.as_mut().ok_or("no net")?, wording)?)
                }
            };
            self.points.extend(point);
        }
        if let Some(path) = kept.filter(|_| new > 0) {
            let bytes: Vec<u8> = self.said.iter().zip(self.points.chunks_exact(W)).flat_map(|((wording, _), point)| name(wording).to_le_bytes().into_iter().chain(point.iter().map(|x| *x as u8))).collect();
            let partial = path.with_extension("part");
            if let Err(e) = std::fs::write(&partial, bytes).and_then(|()| std::fs::rename(&partial, path)) {
                tracing::warn!("[MEANING] The points could not be kept in {}: {e}", path.display());
            }
        }
        Ok(new)
    }
}

static MODELS: OnceLock<PathBuf> = OnceLock::new();

/// Where the points are kept from one start to the next: beside his models.
pub fn set_models_dir(dir: &Path) {
    let _ = MODELS.set(dir.to_path_buf());
}

pub fn models_dir() -> Option<&'static Path> {
    MODELS.get().map(PathBuf::as_path)
}

/// Gathers what he knows, in the background, at the lowest priority. Until it is done every
/// sentence goes the way it went before.
pub fn warm_up() {
    std::thread::spawn(|| {
        crate::platform::lower_thread_priority();
        let started = Instant::now();
        let seeds = crate::examples::seeds();
        // (Which deed each of his lines is, as this build read them at its first start.)
        let of = format!("{} {}", ORDERS.len(), ORDERS.lines().count());
        let mut deeds = crate::examples::kept_deeds(&of);
        let known = deeds.len();
        let mut found = Known::gather(ORDERS, seeds, &mut deeds);
        if deeds.len() > known && !crate::platform::inside() && !crate::platform::in_test_session() {
            crate::examples::keep_deeds(&of, &deeds);
        }
        match found.place(models_dir().map(|dir| dir.join("jai_meaning.cache")).as_deref()) {
            Ok(new) => {
                tracing::info!("[MEANING] {} orders known in {} sentences, {new} of them new ({} ms)", found.orders.len(), found.said.len(), started.elapsed().as_millis());
                *KNOWN.write().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(found));
            }
            Err(e) => tracing::warn!("[MEANING] Not at hand: {e}"),
        }
    });
}

// -------------------------------------------------------------------------- a sentence ----

/// An order a sentence is near.
#[derive(Debug, Clone)]
pub struct Near {
    /// How near (0 … 1).
    pub near: f32,
    /// The wording his rules read for it.
    pub say: String,
    /// The wording the sentence is nearest to.
    pub wording: String,
    order: usize,
}

/// What a sentence means, as far as he can tell.
#[derive(Debug, Clone)]
pub struct Reading {
    /// The orders it is nearest to, the nearest first.
    pub nearest: Vec<Near>,
    /// How near the nearest plain talk is, and what it says.
    pub talk: (f32, String),
    /// How much it sounds like an order at all (0 … 1).
    pub asks: f32,
}

impl Reading {
    /// Near to no order of his, or hardly sounding like one.
    pub fn is_talk(&self) -> bool {
        self.asks < HARDLY || self.nearest.first().is_none_or(|n| n.near < FAR)
    }

    /// It asks for another order than this one, `near` that at least.
    fn is_other(&self, order: usize, near: f32) -> bool {
        let same = self.nearest.iter().find(|n| n.order == order).map_or(0.0, |n| n.near);
        self.asks >= ASKS && self.nearest.first().is_some_and(|best| best.near >= near && best.near - same >= NEARER)
    }

    /// The one order it can only be, of those its words leave (`unlike`). (A question hardly
    /// sounds like an order: "should I expect to get wet today?" What only looks may do with less
    /// of that, if it stands out for it.)
    fn sure(&self, known: &Known, text: &str) -> Option<&Near> {
        let mut left = self.nearest.iter().filter(|near| unlike(known, text, near).is_none());
        let best = left.next()?;
        let next = left.next().or(self.nearest.last()).filter(|next| next.order != best.order);
        let lead = best.near - next.map_or(0.0, |n| n.near).max(self.talk.0);
        let clear = (best.near >= SURE && lead >= LEAD || best.near >= VERY.0 && lead >= VERY.1) && self.asks >= ASKS;
        (clear || known.orders[best.order].looks && best.near >= SEEN.0 && lead >= SEEN.1 && self.asks >= SEEN.2).then_some(best)
    }
}

fn read_by(known: &Known, text: &str, without: &str) -> Option<Reading> {
    let point = point(text.trim().trim_end_matches(['.', '!', '?']))?;
    let place = small(&point);
    let mut best: Vec<(f32, usize)> = vec![(f32::MIN, 0); known.orders.len()];
    let mut talk = (0.0, 0);
    for (i, ((wording, order), other)) in known.said.iter().zip(known.points.chunks_exact(W)).enumerate() {
        let near = nearness(&place, other);
        let held = match order {
            Some(order) => &mut best[*order],
            None => &mut talk,
        };
        if near > held.0 && wording != without {
            *held = (near, i);
        }
    }
    let mut nearest: Vec<Near> = best
        .into_iter()
        .enumerate()
        .filter(|(_, (near, _))| *near > 0.0)
        .map(|(order, (near, i))| Near { near, say: known.orders[order].say.clone(), wording: known.said[i].0.clone(), order })
        .collect();
    nearest.sort_by(|a, b| b.near.total_cmp(&a.near));
    nearest.truncate(NAMED);
    Some(Reading { nearest, talk: (talk.0, known.said.get(talk.1).map(|(said, _)| said.clone()).unwrap_or_default()), asks: asks(&point) })
}

/// What a sentence means. None: he does not know yet (he has only just started).
pub fn read(text: &str) -> Option<Reading> {
    read_by(&*known()?, text, "")
}

/// The order a sentence can only be, as the wording his rules read for it. None: it may be
/// another, it names something of its own, or it is none.
pub fn order(text: &str) -> Option<String> {
    let known = known()?;
    let reading = read_by(&known, text, "")?;
    let near = reading.sure(&known, text)?;
    if let Some(what) = against(&known, text, near) {
        tracing::debug!("[MEANING] '{text}' is near '{}', but for {what}", near.wording);
        return None;
    }
    Some(near.say.clone())
}

// -------------------------------------------------------------- what the point leaves out ----

/// Points tell a subject well and a detail badly: "one tab to the left" is as near to "one tab to
/// the right" as a sentence can be. What in the words says that this order is not the one meant,
/// nor a rival of the one that is.
fn unlike(known: &Known, text: &str, near: &Near) -> Option<&'static str> {
    let order = &known.orders[near.order];
    if [&near.wording, &near.say].iter().any(|known| opposed(&turned(text), &turned(known))) {
        Some("the opposite")
    } else if things(text).iter().any(|classes| !classes.iter().any(|class| order.things.contains(class))) {
        Some("another thing")
    } else if order.fixed && !known.wordings(near.order).any(|wording| figures(wording) == figures(text)) {
        Some("another number")
    } else {
        None
    }
}

/// What in the words speaks against the one order it can only be, if anything.
fn against(known: &Known, text: &str, near: &Near) -> Option<&'static str> {
    let (said, wording, say) = (crate::ear::words(text), crate::ear::words(&near.wording), crate::ear::words(&near.say));
    let no = denies(text);
    if !known.orders[near.order].fixed {
        Some("a name or a number of its own")
    } else if let Some(what) = unlike(known, text, near) {
        Some(what)
    } else if known.orders[near.order].looks && another_deed(known, text, near) {
        Some("a deed")
    } else if no != denies(&near.wording) && (no || known.wordings(near.order).all(denies)) {
        Some("a no")
    } else if says(&said, MORE) && !says(&wording, MORE) && !AFTER_THIS.is_match(&said.join(" ")) {
        Some("a condition or another time")
    } else if said.iter().any(|w| w.len() > 3 && !wording.contains(w) && !say.contains(w) && !every_day(w) && things(w).is_empty() && crate::kit_notes::known_app(w)) {
        Some("a program's name")
    } else if several(known, text, near) {
        Some("more than one order")
    } else if crate::compound_planner::clauses(text).iter().all(|(clause, _)| crate::intents::only_tells(clause)) && !crate::intents::only_tells(&near.wording) {
        Some("only told")
    } else {
        None
    }
}

/// Whether he wants something done, and none of the wordings of what only looks has that deed
/// ("delete all events from my calendar" is no look at it).
fn another_deed(known: &Known, text: &str, near: &Near) -> bool {
    const DEEDS: &str = "delete remove erase cancel clear add insert create set make put send reply forward write compose call dial play book reserve buy rename move archive mark save schedule start \
        lösche lösch löschen entferne entfernen streiche streichen leere leeren füge hinzufügen trag trage eintragen erstelle erstellen stelle stell stellen setze setz schick schicke schicken sende senden antworte antworten \
        schreib schreibe schreiben verfasse verfassen ruf rufe anrufen spiel spiele spielen abspielen buche buchen reserviere reservieren kaufe kaufen ändere ändern verschiebe verschieben archiviere archivieren markiere markieren \
        speichere speichern plane planen starte starten";
    let said = crate::ear::words(&crate::ways::bare(&crate::intents::normalize_phrase(text)));
    let deed = |w: &String| DEEDS.split_whitespace().any(|deed| deed == w.as_str()) && !known.wordings(near.order).any(|own| crate::ear::words(own).contains(w));
    said.first().into_iter().chain(said.last()).any(deed)
}

/// Whether an order found by its meaning is carried out unasked: it only looks, stays inside
/// him, or one more word takes it back. The rest (a bin emptied, a note deleted, an alarm called
/// off, a page printed, the camera switched on) is asked about first.
pub fn at_once(tool: &str, args: &serde_json::Value) -> bool {
    let is = |key: &str, value: &str| args[key] == value;
    // (His board and the places of windows are soon filled again.)
    let deletes = ["delete", "delete_last", "remove", "clear", "forget"].iter().any(|what| is("action", what)) && !matches!(tool, "hud_board" | "block_places");
    let opens_the_camera = tool == crate::room_camera::TOOL && !crate::room_camera::watching() && (is("action", "watch") || is("action", "calibrate") || is("action", "preview") || is("action", "gestures") && args["on"] != false);
    if deletes || opens_the_camera {
        return false;
    }
    crate::examples::replayable(tool, args)
        || match tool {
            "press_keys" => !is("keys", "enter"),
            "sleep_timer" | "monitor_brightness" | "portrait_dashboard" | "memory_backup" | "quick_helper" | "take_dictation" | "call_mute" | "party_lyrics" | "screenshot" | "clipboard" | "away_mode"
            | "manage_flashcards" | "stop_activity" | "save_instant_replay" => true,
            "room_camera" => !["uncalibrate", "unlearn", "clear_locations"].iter().any(|what| is("action", what)),
            "pc_setting" => is("id", "do_not_disturb") || is("id", "night_light"),
            "pc_helper" => is("action", "radio") && args["on"] == true,
            _ => false,
        }
}

/// Whether one of the words is among them.
fn says(said: &[String], words: &str) -> bool {
    words.split(' ').any(|word| said.iter().any(|w| w == word))
}

/// Whether its clauses ask for different things ("pause the music and print this"). What he says
/// beside an order ("crank it up, I want it blasting") is near none, or near the same one.
fn several(known: &Known, text: &str, near: &Near) -> bool {
    // ("Schau mal nach, ob es Updates gibt" is one.)
    static GOES_ON: LazyLock<crate::pattern::Regex> = LazyLock::new(|| re(r"^(?:ob|wie|was|wo|wann|wer|wen|warum|dass|damit|weil|welche[nrs]?|if|whether|what|which|where|how|why|who|so|because)\b"));
    let clauses = crate::compound_planner::clauses(text);
    let joined = |clause: &str| {
        let before = text.find(clause).map(|at| text[..at].trim_end().to_lowercase()).unwrap_or_default();
        [" and", " und", " then", " dann", "&"].iter().any(|word| before.ends_with(word))
    };
    (0..clauses.len()).any(|i| {
        let clause = clauses[i].0.as_str();
        let part = GOES_ON.is_match(&clause.to_lowercase()) || clauses.get(i + 1).is_some_and(|(next, _)| GOES_ON.is_match(&next.to_lowercase()));
        clauses.len() > 1 && !part && clause.contains(' ') && {
            let and = i == 0 && clauses.get(1).is_some_and(|(next, _)| joined(next)) || joined(clause);
            read_by(known, clause, "").is_none_or(|read| read.is_other(near.order, ELSE[usize::from(!and)]))
        }
    })
}

/// Words that turn a sentence round.
const NOT: &str = "not dont never no nothing nobody without cant nicht nichts nie niemand nein kein keine keinen keiner ohne";

/// Whether it says no. (Not "no more shuffle", which ends something, and not what the order is
/// for: "lock it so nobody gets in", "without me noticing".)
fn denies(text: &str) -> bool {
    static BESIDE: LazyLock<crate::pattern::Regex> = LazyLock::new(|| re(r"\b(?:(?:dont|not|cant|cannot|doesnt|isnt)\b.*\b(?:anymore|any more|any longer)|no longer|no more|nicht mehr|so (?:that )?(?:no ?one|nobody|nothing|it doesnt|they dont|they cant)|without (?:me|you|us|him|her|them|anyone|anybody|my)|damit (?:keiner|niemand|nichts))\b.*"));
    let said = crate::ear::words(text).join(" ");
    says(&BESIDE.replace(&said, "").split(' ').map(str::to_string).collect::<Vec<_>>(), NOT)
}

/// "What comes after this one?" is no condition.
static AFTER_THIS: LazyLock<crate::pattern::Regex> = LazyLock::new(|| re(r"\bafter (?:this|that)(?: \w+)?$"));

/// The words that say which way an order goes. German has them at the end of a clause ("mach das
/// Licht aus"): elsewhere they are something else ("auf dem Bildschirm"), and so they are beside
/// other verbs ("was steht an?", "ich bin weg").
fn turned(text: &str) -> Vec<String> {
    static SWITCHES: LazyLock<crate::pattern::Regex> = LazyLock::new(|| re(r"^(?:mach|mache|machst|machen|schalt|schalte|schaltest|schalten|stell|stelle|dreh|drehe|geht|gehen|lass)$"));
    let mut words = Vec::new();
    for clause in text.split([',', '.', ';', '!', '?', ':']) {
        let said = crate::ear::words(clause);
        let last = said.iter().rposition(|w| !matches!(w.as_str(), "bitte" | "mal" | "jetzt" | "wieder" | "sir" | "please" | "kurz"));
        let switches = said.len() <= 3 || said.iter().any(|w| SWITCHES.is_match(w));
        words.extend(said.into_iter().enumerate().filter(|(i, w)| match w.as_str() {
            "an" | "aus" | "weg" => Some(*i) == last && switches,
            "auf" | "zu" => Some(*i) == last,
            _ => true,
        }).map(|(_, w)| w));
    }
    // ("No more shuffle", "take the mute off".)
    let all = words.join(" ");
    if ["no more", "nicht mehr", "anymore", "any more", "any longer", "no longer"].iter().any(|end| all.contains(end)) {
        words.extend(["off", "stop", "hide"].map(String::from));
    }
    if says(&words, "off") && says(&words, "mute deafen") {
        words.retain(|w| w != "off");
        words.iter_mut().filter(|w| matches!(w.as_str(), "mute" | "deafen")).for_each(|w| *w = format!("un{w}"));
    }
    words
}
/// Words that add something to an order: a condition, another time, an exception.
const MORE: &str = "if when whenever once until till unless after before every each always later tomorrow tonight except only instead but yesterday wenn sobald bis nachdem bevor jeden jede jedes immer später morgen außer nur statt aber falls nachher gestern";

/// What excludes each other: a sentence that says one of them is no order that says another.
const OPPOSITES: &[&[&str]] = &[
    &["on enable enabled activate an aktiviere aktivier einschalten anschalten anmachen", "off disable disabled deactivate aus deaktiviere deaktivier ausschalten abschalten ausmachen"],
    &["start begin starte beginne los", "stop end quit finish done finished stopp beende aufhören fertig enough genug reicht hör"],
    &["open öffne show zeig zeige auf aufmachen display anzeigen", "close hide shut schließ schließe zu zumachen versteck verstecke weg ausblenden"],
    &["up louder higher brighter increase raise more hoch rauf lauter heller höher mehr", "down quieter softer lower darker dimmer decrease reduce less runter leiser dunkler niedriger weniger"],
    &["left links linke linken linker", "right rechts rechte rechten rechter"],
    &["next nächste nächsten nächster nächstes weiter forward vorwärts vor", "previous last back backwards zurück vorherige vorherigen letzte letzten letztes"],
    &["top oben start beginning anfang first up", "bottom unten end ende last down"],
    &["bigger larger größer", "smaller kleiner"],
    &["faster schneller", "slower langsamer"],
    &["mute stumm", "unmute"],
    &["deafen", "undeafen"],
    &["lock sperr sperre", "unlock entsperr entsperre"],
    &["add put hinzufügen füge pack", "remove delete lösch lösche entfern entferne"],
    &["remember merk merke", "forget vergiss"],
    &["light hell helle", "dark dunkel dunkle"],
    &["install installier installiere", "uninstall deinstallier deinstalliere"],
    &["connect verbinde", "disconnect trenne"],
    &["pause pausier pausiere", "resume continue weiter fortsetzen unpause"],
    &["maximise maximize maximiere fullscreen vollbild", "minimise minimize minimiere"],
    &["allow erlaub erlaube", "forbid verbiete"],
    &["today heute", "tomorrow morgen", "yesterday gestern"],
    &["monday montag", "tuesday dienstag", "wednesday mittwoch", "thursday donnerstag", "friday freitag", "saturday samstag", "sunday sonntag"],
    &["morning früh", "noon mittag", "afternoon nachmittag", "evening abend", "night nacht"],
    &["german deutsch deutsche", "english englisch englische", "french französisch", "spanish spanisch", "italian italienisch"],
];

fn opposed(said: &[String], known: &[String]) -> bool {
    let out = |words: &[String]| words.iter().any(|w| matches!(w.as_str(), "out" | "raus" | "rauszoomen" | "herauszoomen" | "weg"));
    let zoom = |words: &[String]| words.iter().any(|w| w.contains("zoom"));
    if zoom(said) && zoom(known) && out(said) != out(known) {
        return true;
    }
    OPPOSITES.iter().any(|sides| {
        let of = |words: &[String]| -> Vec<bool> { sides.iter().map(|side| says(words, side)).collect() };
        let (a, b) = (of(said), of(known));
        a.contains(&true) && b.contains(&true) && !a.iter().zip(&b).any(|(a, b)| *a && *b)
    })
}

/// A number, in figures or as a word.
fn figure(word: &str) -> Option<String> {
    const WORDS: &[&str] = &[
        "zero null", "", "two zwei", "three drei", "four vier", "five fünf", "six sechs", "seven sieben", "eight acht", "nine neun", "ten zehn", "eleven elf", "twelve zwölf", "thirteen dreizehn", "fourteen vierzehn",
        "fifteen fünfzehn", "sixteen sechzehn", "seventeen siebzehn", "eighteen achtzehn", "nineteen neunzehn", "twenty zwanzig",
    ];
    const TENS: &[&str] = &["thirty dreißig", "forty vierzig", "fifty fünfzig", "sixty sechzig", "seventy siebzig", "eighty achtzig", "ninety neunzig", "hundred hundert"];
    if word.starts_with(|c: char| c.is_ascii_digit()) {
        return Some(word.trim_start_matches('0').to_string());
    }
    let of = |list: &[&str]| list.iter().position(|names| names.split(' ').any(|name| name == word && !name.is_empty()));
    of(WORDS).map(|n| n.to_string()).or_else(|| of(TENS).map(|n| (n * 10 + 30).to_string())).or_else(|| matches!(word, "half" | "halb" | "halbe" | "halben" | "quarter" | "viertel").then(|| word[..2].to_string()))
}

fn figures(text: &str) -> HashSet<String> {
    crate::ear::words(text).iter().filter_map(|w| figure(w)).collect()
}

/// The things orders are about, each in all its words. "Turn off the camera" is no "turn off the
/// microphone", however near the two are.
const THINGS: &[&str] = &[
    "music musik song songs lied lieder track tracks titel album albums playlist playlists tune",
    "volume lautstärke sound sounds ton audio",
    "microphone mic mikrofon mikro",
    "camera cam webcam kamera",
    "screen screens monitor monitors display displays bildschirm bildschirme bildschirmen bildschirms",
    "window windows fenster fenstern",
    "tab tabs",
    "page pages seite seiten website webseite",
    "folder folders ordner",
    "file files datei dateien document documents dokument dokumente",
    "download downloads downloaded heruntergeladen",
    "note notes notiz notizen",
    "list lists liste listen shopping einkaufsliste",
    "reminder reminders erinnerung erinnerungen",
    "alarm alarms wecker",
    "timer timers",
    "stopwatch stoppuhr",
    "countdown countdowns",
    "calendar kalender appointment appointments termin termine schedule stundenplan timetable",
    "exam exams test tests klausur klausuren prüfung prüfungen",
    "homework hausaufgabe hausaufgaben",
    "lesson lessons class classes stunde stunden unterricht school schule",
    "email emails mail mails",
    "message messages nachricht nachrichten whatsapp",
    "notification notifications benachrichtigung benachrichtigungen",
    "weather wetter rain raining regen regnet jacket jacke",
    "news nachrichten",
    "wifi wlan network netzwerk internet netz",
    "bluetooth",
    "battery akku batterie",
    "clipboard zwischenablage",
    "snippet snippets",
    "rule rules regel regeln",
    "layout layouts",
    "protocol protocols protokoll protokolle",
    "theme themes design color colour colors colours farbe farben",
    "wallpaper hintergrund background hintergrundbild desktophintergrund",
    "subtitle subtitles untertitel caption captions",
    "lyrics songtext songtexte liedtext liedtexte",
    "backup backups sicherung sicherungen",
    "snapshot snapshots",
    "update updates aktualisierung aktualisierungen",
    "voice voices stimme stimmen",
    "game games spiel spiele",
    "chess schach",
    "joke jokes witz witze",
    "riddle riddles rätsel",
    "earth erde globe globus",
    "orb",
    "core kern",
    "brain gehirn hirn",
    "phone handy iphone smartphone telefon",
    "bus busse",
    "train trains zug züge bahn",
    "light lights licht lichter lampe lamp",
    "discord",
    "spotify",
    "browser",
    "workshop werkstatt",
    "journal diary tagebuch",
    "flashcard flashcards karteikarten",
    "password passwort",
    "trash bin papierkorb",
    "mouse maus pointer mauszeiger",
    "hand hands hände",
    "finger fingers",
    "keyboard tastatur",
    "printer drucker",
    "headphones headset kopfhörer speakers speaker lautsprecher",
];

/// What a sentence speaks of: for each word that names a thing, the things it may be.
fn things(text: &str) -> Vec<Vec<usize>> {
    static OF: LazyLock<HashMap<&'static str, Vec<usize>>> = LazyLock::new(|| {
        let mut of: HashMap<&'static str, Vec<usize>> = HashMap::new();
        for (i, words) in THINGS.iter().enumerate() {
            words.split(' ').for_each(|word| of.entry(word).or_default().push(i));
        }
        of
    });
    crate::ear::words(text).iter().filter_map(|w| OF.get(w.as_str()).cloned()).collect()
}

/// A word that is a program's name and an everyday word at once: one his orders use themselves
/// ("the computer", "off the internet") …
fn every_day(word: &str) -> bool {
    static OFTEN: LazyLock<HashSet<&'static str>> = LazyLock::new(|| {
        let mut seen = HashSet::new();
        ORDERS.split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() > 3 && w.starts_with(char::is_lowercase) && !seen.insert(*w)).collect()
    });
    static WORDS: LazyLock<crate::pattern::Regex> = LazyLock::new(|| re(r"^(?:files?|music|mail|maps?|notes?|clock|calculator|camera|settings?|terminal|browser|editor|photos?|videos?|calendar|weather|games?|steam|store|help|info|manager|monitor|desktop|system|update|print|scan|code|meet|teams|word|paint|pages|numbers|signal|telegram|zoom|spiele?|musik|kamera|kalender|einstellungen|rechner|uhr|wetter|dateien|bilder)$"));
    OFTEN.contains(word) && word != "discord" || WORDS.is_match(word)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A handful of orders and all of the plain talk, in place.
    fn a_few(says: &[&str]) -> Known {
        let lines: String = ORDERS.lines().filter(|line| line.starts_with('-') || line.split('\t').nth(1).is_some_and(|say| says.contains(&say))).map(|line| format!("{line}\n")).collect();
        let mut known = Known::gather(&lines, Vec::new(), &mut HashMap::new());
        known.place(None).unwrap();
        known
    }

    /// What a sentence is taken for among these orders, or what speaks against that.
    fn meant(known: &Known, text: &str) -> Result<String, &'static str> {
        let reading = read_by(known, text, "").unwrap();
        let near = reading.sure(known, text).ok_or("not near enough")?;
        against(known, text, near).map_or_else(|| Ok(near.say.clone()), Err)
    }

    #[test]
    fn an_order_is_known_by_its_meaning_and_no_detail_is_lost() {
        let known = a_few(&[
            "make it loud", "turn on shuffle", "turn off shuffle", "next tab", "previous tab", "take a screenshot", "show my clipboard history", "turn on do not disturb", "turn off do not disturb", "turn off bluetooth",
            "turn on bluetooth", "review the chess game", "show the world clocks", "are there system updates", "black out the side monitors", "pause the timer", "stop the timer", "do I have homework", "tell me a joke",
        ]);
        for (said, order) in [
            ("Crank it up, I want it blasting.", "make it loud"),
            ("What have I copied lately, show me the list.", "show my clipboard history"),
            ("I don't need bluetooth anymore, shut it off.", "turn off bluetooth"),
            ("Schau mal nach, ob es neue Updates gibt.", "are there system updates"),
            ("Zeig mir, wie spät es gerade rund um die Welt ist.", "show the world clocks"),
        ] {
            assert_eq!(meant(&known, said).as_deref(), Ok(order), "{said}");
        }
        for said in [
            "Crank it up and take a screenshot.",
            "Take a picture of my screen and turn bluetooth off.",
            "When the film is over, black out the side monitors.",
            "Don't black out the side monitors.",
            "Go two tabs to the right.",
            "My brother always listens on shuffle and it drives me crazy.",
            "How are you today?",
            "Bluetooth is named after some old Danish king, apparently.",
            "The timer on the oven is broken.",
        ] {
            assert!(meant(&known, said).is_err(), "{said}: {:?}", meant(&known, said));
        }
    }

    #[test]
    fn what_turns_an_order_round_is_heard_where_it_stands() {
        let has = |text: &str, word: &str| turned(text).iter().any(|w| w == word);
        assert!(has("Mach das Licht aus", "aus") && has("mach das Licht bitte wieder an", "an"));
        assert!(!has("Was steht heute an?", "an") && !has("Zeig das auf dem Bildschirm", "auf") && !has("Ich bin jetzt weg, sperr den PC", "weg"));
        assert!(has("no more shuffle", "off") && has("Take the mute off", "unmute") && !has("Take the mute off", "off"));
        assert!(denies("don't stop the music") && denies("Mach keine Musik an") && denies("do it without the music"));
        assert!(!denies("no more shuffle") && !denies("lock it so nobody gets in") && !denies("Sperr den PC, damit keiner drankommt"));
    }

    #[test]
    fn a_sentence_is_cut_into_the_nets_pieces() {
        assert_eq!(PIECES.len(), 28_000);
        let pieces = |text: &str| -> Vec<&str> {
            let of: HashMap<i64, &str> = PIECES.iter().map(|(piece, (id, _))| (*id, *piece)).collect();
            numbers(text).iter().map(|id| of[id]).collect()
        };
        assert_eq!(pieces("pause the music"), ["<s>", "▁pause", "▁the", "▁music", "</s>"]);
        assert_eq!(pieces("Lautstärke")[..2], ["<s>", "▁Laut"]);
        assert_eq!(numbers(""), [START, END]);
        assert!(numbers("\u{2603}").contains(&UNKNOWN));
    }

    /// Where each sentence of a file (a label, a tab, the sentence) leads by its meaning, for
    /// setting the limits: `JAI_MEANS=<file> … what_these_sentences_mean --ignored --nocapture`.
    /// The points are kept in `JAI_MEANS_CACHE`; `JAI_MEANS_WITHOUT=1` leaves the sentence
    /// itself out of what he knows.
    #[test]
    #[ignore]
    fn what_these_sentences_mean() {
        let mut known = Known::gather(ORDERS, crate::examples::seeds(), &mut HashMap::new());
        let started = Instant::now();
        let new = known.place(std::env::var("JAI_MEANS_CACHE").ok().map(PathBuf::from).as_deref()).unwrap();
        println!("= {} orders, {} sentences, {new} new, {} ms", known.orders.len(), known.said.len(), started.elapsed().as_millis());
        for line in ORDERS.lines().filter(|line| !line.starts_with('-')) {
            let say = line.split('\t').nth(1).unwrap();
            let how = match (crate::system_power::request(say), crate::examples::call_of(say)) {
                (Some(_), _) => "power".to_string(),
                (None, Some((tool, args))) => format!("{}\t{tool}\t{args}", if crate::tools::only_looks(&tool, &args) { "looks" } else if at_once(&tool, &args) { "at once" } else { "asks" }),
                (None, None) => "NOT READ".to_string(),
            };
            println!("+ {}\t{say}\t{how}", &line[..1]);
        }
        let without = std::env::var("JAI_MEANS_WITHOUT").is_ok();
        for line in std::fs::read_to_string(std::env::var("JAI_MEANS").unwrap()).unwrap().lines() {
            let Some((label, text)) = line.split_once('\t') else { continue };
            let mut reading = read_by(&known, text, if without { text } else { "" }).unwrap();
            // (Those its words leave come first.)
            let last = reading.nearest.last().cloned();
            let (mut left, unlike): (Vec<Near>, Vec<Near>) = std::mem::take(&mut reading.nearest).into_iter().partition(|near| unlike(&known, text, near).is_none());
            if left.len() == 1 {
                left.extend(last.filter(|last| last.order != left[0].order));
            }
            reading.nearest = if left.is_empty() { unlike } else { left };
            let best = &reading.nearest[0];
            let why = against(&known, text, best).unwrap_or("-");
            for (clause, _) in Some(crate::compound_planner::clauses(text)).filter(|c| c.len() > 1).into_iter().flatten() {
                let part = read_by(&known, &clause, "").unwrap();
                let same = part.nearest.iter().find(|n| n.order == best.order).map_or(0.0, |n| n.near);
                println!("/ {clause}\t{:.3}\t{same:.3}\t{:.3}\t{}", part.nearest[0].near, part.asks, part.nearest[0].say);
            }
            let rest: Vec<String> = reading.nearest.iter().map(|n| format!("{:.3} {}", n.near, n.say)).collect();
            println!("* {label}\t{text}\t{:.3}\t{:.3}\t{:.3}\t{why}\t{}\t{}\t{}", best.near, reading.talk.0, reading.asks, best.wording, reading.talk.1, rest.join("\t"));
        }
    }
}
