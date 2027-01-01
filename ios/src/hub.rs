//! What the app does besides showing his page: it hears (the talk key, and "Hands-free" also behind other apps and with the
//! screen off), speaks with his voice, plays the PC's sound, and carries out what the PC asks of the phone. The page is told
//! of it (`/app/events`) and asks for it (`/app/…`). The phone's own frameworks stand behind `Phone`.

use crate::actions::{self, Action};
use crate::door::{Answer, Ask, House};
use crate::ear::{Ear, Heard, Talk};
use crate::line::{Keeper, Places};
use crate::wav;
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::io::Write;
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(|e| e.into_inner())
}

/// How an order of the PC's went.
pub type Done = Box<dyn FnOnce(bool, String) + Send>;

/// What only the phone itself can do.
pub trait Phone: Send + Sync + 'static {
    /// Opens the microphone or shuts it; what it hears comes to `Hub::hears`.
    fn microphone(&self, on: bool) -> Result<(), String>;
    /// Plays this (one channel) after what plays already, and nothing of it any more.
    fn speak(&self, sound: Vec<i16>, rate: u32);
    fn hush(&self);
    /// In the phone's own voice: where his can't be had.
    fn plainly(&self, text: &str);
    /// What the PC plays, from this address; None: no more.
    fn radio(&self, from: Option<String>);
    fn act(&self, order: Action, done: Done);
    /// What the PC is told of the phone.
    fn about(&self) -> Value;
    /// Until when the app's signature holds (s since 1970), since the PC renewed it.
    fn holds(&self, until: i64);
    fn place(&self, on: bool);
    fn tap(&self);
    /// Whether the phone itself plays something: its own Spotify.
    fn plays(&self) -> bool;
    /// The bar at the bottom or the rail at the side, as his page wants it (its keys, the one it is at, his colour): how tall the bar
    /// stands there, and whether the rail does.
    fn bar(&self, wanted: &Value) -> (f64, bool);
}

/// The key he talks at is down, or his sentence goes on.
struct Talking {
    heard: Talk,
    /// It ends with his sentence, and not with the key.
    open: bool,
    ends: Sender<Option<Vec<i16>>>,
}

#[derive(Default)]
struct Now {
    ear: bool,
    /// Why he hears nothing though he is to ("A call has the microphone.").
    deaf: String,
    /// What this phone calls itself on his page.
    at: String,
    aloud: bool,
    radio: bool,
    awaited: u8,
    /// An answer is on its way.
    busy: bool,
    /// When the last of what he says is over.
    says: Option<Instant>,
    /// More of it comes.
    more: bool,
    /// How many bytes of J.A.I. himself are on the phone, and of how many.
    along: (u64, u64),
}

pub struct Hub {
    places: Arc<Places>,
    keeper: Arc<dyn Keeper>,
    phone: OnceLock<Box<dyn Phone>>,
    now: Mutex<Now>,
    pages: Mutex<Vec<Sender<String>>>,
    /// What he heard while no page was there.
    missed: Mutex<VecDeque<String>>,
    talking: Mutex<Option<Talking>>,
    /// What he answered to the talk key's sentence before it was over. (Held while he is being asked.)
    early: Mutex<Option<Value>>,
    /// The sentences from afar he has carried out before they were over.
    done: Mutex<Vec<u64>>,
    sound: Mutex<Option<Sender<(Vec<f32>, f64)>>>,
    turn: AtomicU64,
    /// Where what he takes along from the PC is put, for J.A.I. inside the app.
    along: OnceLock<PathBuf>,
}

/// A few sentences at a time, the first by itself: it sounds the sooner.
fn pieces(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut one = String::new();
    let letters: Vec<char> = text.chars().collect();
    for (i, c) in letters.iter().enumerate() {
        one.push(*c);
        // (A point inside a number ends no sentence: "21.5 degrees".)
        let ends = matches!(c, '\n') || matches!(c, '.' | '!' | '?' | '…') && letters.get(i + 1).is_none_or(|next| next.is_whitespace());
        if ends && one.trim().len() > if out.is_empty() { 8 } else { 70 } {
            out.push(std::mem::take(&mut one));
        }
    }
    if !one.trim().is_empty() {
        out.push(one);
    }
    out.retain(|piece| !piece.trim().is_empty());
    out
}

fn bytes(sound: &[i16]) -> Vec<u8> {
    sound.iter().flat_map(|s| s.to_le_bytes()).collect()
}

impl Hub {
    pub fn new(places: Arc<Places>, keeper: Arc<dyn Keeper>) -> Arc<Self> {
        let aloud = keeper.read("aloud").as_deref() != Some("no");
        let this = Arc::new(Self {
            places,
            keeper,
            phone: OnceLock::new(),
            now: Mutex::new(Now { aloud, at: "phone".into(), ..Default::default() }),
            pages: Mutex::default(),
            missed: Mutex::default(),
            talking: Mutex::default(),
            early: Mutex::default(),
            done: Mutex::default(),
            sound: Mutex::default(),
            turn: AtomicU64::new(0),
            along: OnceLock::new(),
        });
        let (to, from) = channel();
        *lock(&this.sound) = Some(to);
        let of = Arc::clone(&this);
        let _ = std::thread::Builder::new().name("ear".into()).spawn(move || of.listens(from));
        let of = Arc::clone(&this);
        let _ = std::thread::Builder::new().name("orders".into()).stack_size(512 * 1024).spawn(move || of.orders());
        this
    }

    /// From now on he takes along from the PC what J.A.I. inside the app needs to know, into this file.
    pub fn takes_along(self: &Arc<Self>, into: PathBuf) {
        let _ = self.along.set(into);
        let of = Arc::clone(self);
        let _ = std::thread::Builder::new().name("him along".into()).stack_size(512 * 1024).spawn(move || of.takes_models());
    }

    /// What Sir had written down without the PC, by J.A.I. inside the app: the PC gets it as soon as it is there again.
    fn hands_over(&self) {
        let Some(journal) = self.along.get().map(|into| into.with_file_name("without_the_pc.jsonl")).filter(|_| !self.places.is_inside()) else { return };
        // (He inside may write on meanwhile: that begins a new one.)
        let sent = journal.with_extension("sent");
        if !sent.exists() && std::fs::rename(&journal, &sent).is_err() {
            return;
        }
        let Ok(all) = std::fs::read(&sent) else { return };
        if matches!(self.places.ask("POST", "/api/phone/journal", Some(("application/octet-stream", &all)), Duration::from_secs(60)), Ok((200, _))) && !self.places.is_inside() {
            let _ = std::fs::remove_file(&sent);
        }
    }

    /// What he hears, speaks and thinks with, for J.A.I. inside the app: two gigabytes, over the Wi-Fi at home alone, one file
    /// after the other. What was cut off goes on where it stopped.
    fn takes_models(&self) {
        let Some(home) = self.along.get().and_then(|into| into.parent()) else { return };
        let mut done = false;
        loop {
            std::thread::sleep(Duration::from_secs(if done { 3600 } else { 20 }));
            if self.places.key().is_empty() || !self.places.at_home() {
                continue;
            }
            let Ok((200, list)) = self.places.ask("GET", "/api/phone/models", None, Duration::from_secs(20)) else { continue };
            let list: Value = serde_json::from_slice(&list).unwrap_or_default();
            let files: Vec<(String, u64)> = list["files"].as_array().into_iter().flatten().filter_map(|f| Some((f["path"].as_str()?.to_string(), f["size"].as_u64()?))).collect();
            let (all, mut have) = (files.iter().map(|(_, size)| size).sum::<u64>(), 0);
            done = !files.is_empty();
            for (path, size) in &files {
                // (Only what lies below his own folder.)
                if !std::path::Path::new(path).components().all(|part| matches!(part, std::path::Component::Normal(_))) {
                    continue;
                }
                let (to, part) = (home.join(path), home.join(format!("{path}.part")));
                // (What he worked out himself grows here too: the longer one stays.)
                if std::fs::metadata(&to).is_ok_and(|m| m.len() == *size || path.ends_with(".cache") && m.len() > *size) {
                    have += size;
                    continue;
                }
                let from = std::fs::metadata(&part).map_or(0, |m| m.len()).min(*size);
                let _ = to.parent().map(std::fs::create_dir_all);
                let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&part) else { continue };
                let (mut got, mut told) = (from, Instant::now());
                let query = crate::pair::percent_encode(path);
                let went = self.places.stream("GET", &format!("/api/phone/models?file={query}&from={from}"), None, Duration::from_secs(20), |piece| {
                    got += piece.len() as u64;
                    if told.elapsed() > Duration::from_secs(1) {
                        told = Instant::now();
                        self.comes_along(have + got, all);
                    }
                    got <= *size && file.write_all(piece).is_ok()
                }, |_| {});
                drop(file);
                if matches!(went, Ok(200)) && got == *size && std::fs::rename(&part, &to).is_ok() {
                    have += size;
                } else {
                    // (Another file than the one that was begun: from the start the next time.)
                    if got > *size {
                        let _ = std::fs::remove_file(&part);
                    }
                    done = false;
                    break;
                }
            }
            self.comes_along(have, all);
        }
    }

    /// How much of him is on the phone.
    fn comes_along(&self, have: u64, all: u64) {
        lock(&self.now).along = (have, all);
        self.tell(&json!({ "along": [have, all] }));
    }

    /// A copy of what the PC knows, every few hours. (Whether it came.)
    fn take_along(&self) -> bool {
        let Some(into) = self.along.get().filter(|_| !self.places.is_inside()) else { return true };
        let Ok((200, package)) = self.places.ask("GET", "/api/phone/self", None, Duration::from_secs(60)) else { return false };
        let new = into.with_extension("new");
        let kept = into.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&new, package)).and_then(|()| std::fs::rename(&new, into));
        !self.places.is_inside() && kept.is_ok()
    }

    pub fn on(&self, phone: Box<dyn Phone>) {
        let _ = self.phone.set(phone);
    }

    fn phone(&self) -> Option<&dyn Phone> {
        self.phone.get().map(AsRef::as_ref)
    }

    /// Tells every page that listens.
    fn tell(&self, what: &Value) {
        let line = what.to_string();
        lock(&self.pages).retain(|page| page.send(line.clone()).is_ok());
    }

    fn ear_now(&self) -> Value {
        let now = lock(&self.now);
        json!({ "ear": { "on": now.ear, "hears": now.ear && now.deaf.is_empty(), "why": now.deaf }, "radio": now.radio, "along": [now.along.0, now.along.1] })
    }

    // ---- hearing ----

    /// What the microphone hears, at so many samples a second. (On the thread of the sound: nothing here waits.)
    pub fn hears(&self, sound: &[f32], rate: f64) {
        if let Some(to) = lock(&self.sound).as_ref() {
            let _ = to.send((sound.to_vec(), rate));
        }
    }

    /// The phone took the microphone away (why) or gave it back (nothing).
    pub fn deaf(&self, why: &str) {
        let changed = std::mem::replace(&mut lock(&self.now).deaf, why.to_string()) != why;
        if changed {
            self.tell(&self.ear_now());
        }
    }

    /// What a request says where the phone itself plays: then "pause" means the phone.
    fn plays(&self) -> &'static str {
        if self.phone().is_some_and(Phone::plays) { "&plays=1" } else { "" }
    }

    /// Whether the microphone is wanted open.
    pub fn wanted(&self) -> bool {
        lock(&self.now).ear || lock(&self.talking).is_some()
    }

    fn listens(self: Arc<Self>, from: Receiver<(Vec<f32>, f64)>) {
        let mut ear: Option<(Ear, f64)> = None;
        // (The sentence he was shown before it was over, and who asks about it.)
        let mut shown: Option<(u64, Sender<Heard>)> = None;
        for (sound, rate) in from {
            let (on, quiet, awaited) = {
                let now = lock(&self.now);
                (now.ear, now.busy || now.more || now.says.is_some_and(|until| until > Instant::now()), now.awaited)
            };
            let mut over = None;
            if let Some(talking) = lock(&self.talking).as_mut() {
                let (loud, ends, so_far) = talking.heard.hears(&sound, rate);
                if let Some(pcm) = so_far.filter(|_| talking.open && !ends) {
                    let of = Arc::clone(&self);
                    let _ = std::thread::Builder::new().stack_size(512 * 1024).spawn(move || of.shows(&pcm));
                }
                if loud > 0.0 {
                    self.tell(&json!({ "sirs": (loud * 1.5).min(1.0) }));
                }
                over = (ends && talking.open).then(|| talking.heard.words());
            }
            if let Some(words) = over {
                self.talked(!words);
            }
            if !on {
                ear = None;
                continue;
            }
            // (Another microphone may hear at another rate: headphones were put on.)
            ear.take_if(|(_, was)| *was != rate);
            let (ear, _) = ear.get_or_insert_with(|| (Ear::new(rate), rate));
            let quiet = quiet || lock(&self.talking).is_some();
            for of in std::mem::take(&mut *lock(&self.done)) {
                ear.done(of);
            }
            let mut all = Vec::new();
            ear.hears(&sound, quiet, awaited, |heard| all.push(heard));
            // (Somebody begins to talk: lines stand ready by the time he is through.)
            if ear.listens() {
                self.places.awake(Duration::from_secs(4));
            }
            for heard in all {
                // (One after the other about one sentence: the whole of it only where he made nothing of its beginning.)
                let (number, goes_on) = (heard.of, heard.so_far);
                let same = shown.take_if(|(of, _)| *of == number && !heard.sound).map(|(_, to)| to);
                let to = same.unwrap_or_else(|| {
                    let (to, from) = channel::<Heard>();
                    let of = Arc::clone(&self);
                    let _ = std::thread::Builder::new().stack_size(512 * 1024).spawn(move || {
                        for heard in from {
                            if of.afar(&heard) && heard.so_far {
                                return lock(&of.done).push(heard.of);
                            }
                        }
                    });
                    to
                });
                let _ = to.send(heard);
                if goes_on {
                    shown = Some((number, to));
                }
            }
        }
    }

    /// A sentence he heard from afar: the PC says whether it was for him, and of one that may go on, whether it was a whole
    /// order already. Whether he did something.
    fn afar(self: &Arc<Self>, heard: &Heard) -> bool {
        let at = lock(&self.now).at.clone();
        let path = format!("/api/voice?afar=1&views=1&at={at}{}{}", self.plays(), if heard.sound { "&sound=1" } else if heard.so_far { "&maybe=1" } else { "" });
        let Ok((200, body)) = self.places.ask("POST", &path, Some(("application/octet-stream", &bytes(&heard.pcm))), Duration::from_secs(190)) else { return false };
        let Ok(answer) = serde_json::from_slice::<Value>(&body) else { return false };
        // (Not for him: nothing of it is kept.)
        if answer["heard"].as_str().unwrap_or("").is_empty() {
            return false;
        }
        let line = json!({ "heard": answer });
        if lock(&self.pages).is_empty() {
            let mut missed = lock(&self.missed);
            missed.push_back(line.to_string());
            if missed.len() > 20 {
                missed.pop_front();
            }
        } else {
            self.tell(&line);
        }
        self.answers(&answer);
        true
    }

    /// Says what he answers, where it is not said from the TV.
    fn answers(self: &Arc<Self>, answer: &Value) {
        if answer["tv"] != true && lock(&self.now).aloud {
            self.says(answer["reply"].as_str().unwrap_or(""));
        }
    }

    /// Begins to say it, and doesn't wait.
    fn says(self: &Arc<Self>, text: &str) {
        if !text.trim().is_empty() {
            let (of, text) = (Arc::clone(self), text.to_string());
            let _ = std::thread::Builder::new().stack_size(512 * 1024).spawn(move || of.say(&text));
        }
    }

    fn ear(&self, on: bool) -> Result<(), String> {
        let phone = self.phone().ok_or("The app is still starting.")?;
        if on {
            phone.microphone(true)?;
        }
        {
            let mut now = lock(&self.now);
            now.ear = on;
            now.deaf.clear();
        }
        self.keeper.keep("ear", if on { "yes" } else { "no" });
        if !on && lock(&self.talking).is_none() {
            phone.microphone(false)?;
        }
        self.tell(&self.ear_now());
        Ok(())
    }

    /// As it was when the app was last open: he listens again, without a touch.
    pub fn again(&self) {
        if self.keeper.read("ear").as_deref() == Some("yes") {
            let _ = self.ear(true);
        }
    }

    // ---- the talk key ----

    /// From the touch until the answer, which is what the page gets.
    fn talk(self: &Arc<Self>, open: bool) -> Answer {
        let Some(phone) = self.phone() else { return Answer::json(&json!({ "error": "The app is still starting." })) };
        self.hush();
        let (ends, ended) = channel();
        *lock(&self.early) = None;
        *lock(&self.talking) = Some(Talking { heard: Talk::new(), open, ends });
        if let Err(why) = phone.microphone(true) {
            *lock(&self.talking) = None;
            return Answer::json(&json!({ "error": why }));
        }
        phone.tap();
        let pcm = ended.recv_timeout(Duration::from_secs(70)).ok().flatten();
        *lock(&self.talking) = None;
        if !lock(&self.now).ear {
            let _ = phone.microphone(false);
        }
        let Some(pcm) = pcm else { return Answer::json(&json!({ "nothing": true })) };
        self.tell(&json!({ "talk": "over" }));
        let at = {
            let mut now = lock(&self.now);
            now.busy = true;
            now.at.clone()
        };
        // (Perhaps he has done it already, or is at it: `shows`.)
        let early = lock(&self.early).take();
        let answer = early.unwrap_or_else(|| {
            match self.places.ask("POST", &format!("/api/voice?views=1&at={at}{}", self.plays()), Some(("application/octet-stream", &bytes(&pcm))), Duration::from_secs(190)) {
                Ok((_, body)) => serde_json::from_slice(&body).unwrap_or_else(|_| json!({ "error": "The PC said nothing that can be read." })),
                Err(why) => json!({ "error": why }),
            }
        });
        lock(&self.now).busy = false;
        self.answers(&answer);
        Answer::json(&answer)
    }

    /// "Hey Siri, Jay": he listens at once, and his page shows what came of it.
    pub fn talk_now(self: &Arc<Self>) {
        let answer = self.talk(true);
        let answer: Value = serde_json::from_slice(&answer.body).unwrap_or_default();
        if answer["nothing"] != true {
            self.tell(&json!({ "heard": answer }));
        }
    }

    /// What he has said at the talk key so far, in a pause: where that is a whole order, it is carried out and the sentence is
    /// over.
    fn shows(self: &Arc<Self>, pcm: &[i16]) {
        let Ok(mut early) = self.early.try_lock() else { return };
        let at = lock(&self.now).at.clone();
        let path = format!("/api/voice?views=1&maybe=1&at={at}{}", self.plays());
        let Ok((200, body)) = self.places.ask("POST", &path, Some(("application/octet-stream", &bytes(pcm))), Duration::from_secs(190)) else { return };
        let answer: Value = serde_json::from_slice(&body).unwrap_or_default();
        if answer["heard"].as_str().is_some_and(|heard| !heard.is_empty()) {
            *early = Some(answer);
            drop(early);
            self.talked(false);
        }
    }

    /// The sentence is over, or the key was let go (`nothing`: it was no sentence).
    fn talked(&self, nothing: bool) {
        if let Some(talking) = lock(&self.talking).take() {
            let pcm = talking.heard.end();
            let _ = talking.ends.send((!nothing && pcm.len() >= 4800).then_some(pcm));
        }
    }

    // ---- speaking ----

    /// He is silent at once. Gives the number of the turn that begins.
    pub fn hush(&self) -> u64 {
        let turn = self.turn.fetch_add(1, Ordering::AcqRel) + 1;
        let was = {
            let mut now = lock(&self.now);
            now.more = false;
            now.says.take().is_some()
        };
        if let Some(phone) = self.phone() {
            phone.hush();
        }
        if was {
            self.tell(&json!({ "says": null }));
        }
        turn
    }

    pub fn say(&self, text: &str) {
        let Some(phone) = self.phone() else { return };
        let mine = self.hush();
        lock(&self.now).more = true;
        let parts = pieces(text);
        for (i, part) in parts.iter().enumerate() {
            let got = self.places.ask("POST", "/api/tts", Some(("application/json", json!({ "text": part, "views": true, "at": "app" }).to_string().as_bytes())), Duration::from_secs(20));
            if self.turn.load(Ordering::Acquire) != mine {
                return;
            }
            let Some((rate, sound)) = got.ok().filter(|(status, _)| *status == 200).and_then(|(_, body)| wav::samples(&body).ok()) else {
                // (Without him, the phone's own voice.)
                phone.plainly(&parts[i..].concat());
                break;
            };
            let long = Duration::from_secs_f64(sound.len() as f64 / f64::from(rate.max(1)));
            let starts = {
                let mut now = lock(&self.now);
                let starts = now.says.unwrap_or_else(Instant::now).max(Instant::now());
                now.says = Some(starts + long);
                starts
            };
            // (His page draws him from it: every third sample, in eight bits, and in how long it begins.)
            let seen: Vec<u8> = sound.chunks(3).map(|s| ((s[0] >> 8) + 128) as u8).collect();
            self.tell(&json!({ "says": { "in": starts.saturating_duration_since(Instant::now()).as_millis() as u64, "rate": rate / 3, "wave": STANDARD.encode(seen) } }));
            phone.speak(sound, rate);
        }
        lock(&self.now).more = false;
        // (His page draws him until the last of it has sounded.)
        loop {
            let until = lock(&self.now).says;
            let Some(left) = until.filter(|_| self.turn.load(Ordering::Acquire) == mine).map(|until| until.saturating_duration_since(Instant::now())) else { return };
            if left.is_zero() {
                lock(&self.now).says = None;
                return self.tell(&json!({ "says": null }));
            }
            std::thread::sleep(left.min(Duration::from_millis(50)));
        }
    }

    // ---- what the PC asks of the phone ----

    fn orders(self: Arc<Self>) {
        let (mut told, mut since, mut took): (Option<Instant>, Option<i64>, Option<Instant>) = (None, None, None);
        let mut misses = 0;
        loop {
            if self.phone().is_none() || !self.places.known() || self.places.key().is_empty() {
                std::thread::sleep(Duration::from_millis(700));
                continue;
            }
            if told.is_none_or(|at| at.elapsed() > Duration::from_secs(60)) {
                let about = self.phone().map(Phone::about).unwrap_or_default();
                let hello = self.places.ask("POST", "/api/phone/hello", Some(("application/json", about.to_string().as_bytes())), Duration::from_secs(15));
                // (He says where he is found from now on: at home, and in the world.)
                if let Some(pc) = hello.ok().filter(|(status, _)| *status == 200).and_then(|(_, body)| serde_json::from_slice::<Value>(&body).ok()) {
                    if let (Some(until), Some(phone)) = (pc["until"].as_i64(), self.phone()) {
                        phone.holds(until);
                    }
                    let of = |name: &str| pc[name].as_str().unwrap_or("").to_string();
                    if let Some(at) = crate::pair::Pairing::of(&of("home"), &of("print"), &of("world")) {
                        self.places.told((!at.home.is_empty()).then_some((&at.home, &at.print)), pc["world"].is_string().then_some(at.world.as_str()));
                    }
                }
                told = Some(Instant::now());
                self.hands_over();
                // (At home often: it is two megabytes, and what Sir puts on a list now he may ask for on the way.)
                let often = Duration::from_secs(if self.places.at_home() { 20 * 60 } else { 3 * 3600 });
                if took.is_none_or(|at| at.elapsed() > often) && self.take_along() {
                    took = Some(Instant::now());
                    self.places.tells_inside("/api/phone/along");
                }
            }
            // (The first time it asks where his list stands, and gets what somebody waits for this very moment: what came while the app
            // was closed is over.)
            let path = format!("/api/phone/events?since={}&wait={}", since.unwrap_or(i64::MAX / 2), if since.is_some() { 85 } else { 0 });
            let got = self.places.waits(&path, Duration::from_secs(110)).ok().filter(|(status, _)| *status == 200);
            let Some(events) = got.and_then(|(_, body)| actions::parse_events(&String::from_utf8_lossy(&body)).ok()) else {
                (told, since) = (None, None);
                // (The first time at once: there may be another one to ask now.)
                std::thread::sleep(Duration::from_millis(if misses == 0 { 100 } else { 4000 }));
                misses += 1;
                continue;
            };
            misses = 0;
            since = Some(events.next);
            for order in events.actions {
                let (id, of) = (order.id, Arc::clone(&self));
                let done: Done = Box::new(move |ok, detail| {
                    std::thread::spawn(move || of.places.ask("POST", "/api/phone/ack", Some(("application/json", json!({ "id": id, "ok": ok, "detail": detail }).to_string().as_bytes())), Duration::from_secs(15)));
                });
                if let Some(phone) = self.phone() {
                    phone.act(order, done);
                }
            }
        }
    }

    /// Where the phone is, told to his page (which shows it and tells the PC).
    pub fn placed(&self, place: &Value) {
        self.tell(&json!({ "place": place }));
    }

    /// What the PC plays stopped, or plays.
    pub fn radio_is(&self, on: bool) {
        if std::mem::replace(&mut lock(&self.now).radio, on) != on {
            self.tell(&self.ear_now());
        }
    }

    /// A key of the lock screen's, as an order of Sir's.
    pub fn order(self: &Arc<Self>, words: &'static str) {
        let of = Arc::clone(self);
        std::thread::spawn(move || of.places.ask("POST", "/api/chat", Some(("application/json", json!({ "text": words }).to_string().as_bytes())), Duration::from_secs(60)));
    }
}

/// His house with the pages that came with the app.
pub struct Home {
    pub hub: Arc<Hub>,
    /// Where the radio is heard: the door's own address and its pass.
    pub radio: OnceLock<Box<dyn Fn() -> String + Send + Sync>>,
}

impl House for Home {
    fn ask(&self, ask: &Ask) -> Answer {
        let hub = &self.hub;
        let said: Value = serde_json::from_slice(&ask.body).unwrap_or_default();
        let fine = || Answer::json(&json!({ "ok": true }));
        match ask.path.as_str() {
            "/app/ear" => match hub.ear(said["on"] == true) {
                Ok(()) => Answer::json(&hub.ear_now()),
                Err(why) => Answer::json(&json!({ "error": why })),
            },
            "/app/talk" => hub.talk(said["open"] == true),
            "/app/talk/open" => {
                if let Some(talking) = lock(&hub.talking).as_mut() {
                    talking.open = true;
                }
                fine()
            }
            "/app/talk/end" => {
                hub.talked(said["nothing"] == true);
                fine()
            }
            "/app/say" => {
                hub.says(said["text"].as_str().unwrap_or(""));
                fine()
            }
            "/app/hush" => {
                hub.hush();
                fine()
            }
            "/app/radio" => {
                let on = said["on"] == true;
                if let Some(phone) = hub.phone() {
                    phone.radio(on.then(|| self.radio.get().map(|of| of())).flatten());
                }
                hub.radio_is(on);
                fine()
            }
            "/app/place" => {
                if let Some(phone) = hub.phone() {
                    phone.place(true);
                }
                fine()
            }
            "/app/tap" => {
                if let Some(phone) = hub.phone() {
                    phone.tap();
                }
                fine()
            }
            // (What the phone itself plays no app is told by name.)
            // (Its version, and until when its signature holds: for the settings page.)
            "/app/about" => Answer::json(&hub.phone().map_or(Value::Null, |phone| phone.about())),
            "/app/plays" => Answer::json(&json!({ "plays": !hub.plays().is_empty() })),
            "/app/bar" => {
                let (tall, side) = hub.phone().map(|phone| phone.bar(&said)).unwrap_or_default();
                Answer::json(&json!({ "tall": tall, "side": side }))
            }
            // What the page knows: what it stands on, whether answers are spoken, and which sounds he waits for.
            "/app/set" => {
                let mut now = lock(&hub.now);
                if let Some(at) = said["at"].as_str() {
                    now.at = at.to_string();
                }
                if let Some(aloud) = said["aloud"].as_bool() {
                    now.aloud = aloud;
                    hub.keeper.keep("aloud", if aloud { "yes" } else { "no" });
                }
                if let Some(awaited) = said["awaited"].as_u64() {
                    now.awaited = awaited.min(2) as u8;
                }
                drop(now);
                Answer::json(&hub.ear_now())
            }
            _ => Answer { status: 404, form: "text/plain", body: Vec::new() },
        }
    }

    fn tell(&self, mut page: TcpStream) {
        let (to, from) = channel();
        let missed: Vec<String> = lock(&self.hub.missed).drain(..).collect();
        for line in std::iter::once(self.hub.ear_now().to_string()).chain(missed) {
            let _ = to.send(line);
        }
        lock(&self.hub.pages).push(to);
        let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n";
        let mut sends = |text: &str| page.write_all(text.as_bytes()).is_ok();
        if !sends(head) {
            return;
        }
        loop {
            let goes = match from.recv_timeout(Duration::from_secs(10)) {
                Ok(line) => sends(&format!("data: {line}\n\n")),
                // (A page that is gone is noticed by what can't be sent to it.)
                Err(RecvTimeoutError::Timeout) => sends(":\n\n"),
                Err(RecvTimeoutError::Disconnected) => false,
            };
            if !goes {
                return;
            }
        }
    }

    fn adds(&self) -> &'static str {
        if self.hub.plays().is_empty() { "" } else { "X-Phone-Plays: 1\r\n" }
    }

    fn brought(&self, path: &str) -> Option<(&'static str, Vec<u8>)> {
        #[cfg(feature = "demo")]
        if path == "/satellite" {
            return crate::brought::file(path).map(|(form, page)| (form, crate::demo::page(String::from_utf8_lossy(&page).into_owned()).into_bytes()));
        }
        crate::brought::file(path)
    }

    #[cfg(feature = "demo")]
    fn instead(&self, path: &str) -> Option<Answer> {
        crate::demo::answer(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::sync::atomic::AtomicUsize;

    struct Drawer(String);
    impl Keeper for Drawer {
        fn read(&self, what: &str) -> Option<String> {
            (what == "home").then(|| self.0.clone())
        }
        fn keep(&self, _: &str, _: &str) {}
    }

    #[derive(Default)]
    struct Pretended {
        spoken: Arc<AtomicUsize>,
    }
    impl Phone for Pretended {
        fn microphone(&self, _: bool) -> Result<(), String> {
            Ok(())
        }
        fn speak(&self, _: Vec<i16>, _: u32) {
            self.spoken.fetch_add(1, Ordering::AcqRel);
        }
        fn hush(&self) {}
        fn plainly(&self, _: &str) {}
        fn radio(&self, _: Option<String>) {}
        fn act(&self, _: Action, _: Done) {}
        fn about(&self) -> Value {
            json!({})
        }
        fn holds(&self, _: i64) {}
        fn place(&self, _: bool) {}
        fn plays(&self) -> bool {
            false
        }
        fn bar(&self, _: &Value) -> (f64, bool) {
            (0.0, false)
        }
        fn tap(&self) {}
    }

    /// A PC whose voice says a fifth of a second of anything, and which hears "what time is it" in every sentence.
    fn pc() -> String {
        let door = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}", door.local_addr().unwrap());
        std::thread::spawn(move || {
            for line in door.incoming() {
                let mut line = line.unwrap();
                std::thread::spawn(move || {
                    let mut from = BufReader::new(line.try_clone().unwrap());
                    let (mut head, mut length) = (String::new(), 0);
                    while !head.ends_with("\r\n\r\n") {
                        if from.read_line(&mut head).unwrap_or(0) == 0 {
                            return;
                        }
                    }
                    for row in head.lines() {
                        length = row.strip_prefix("Content-Length: ").map_or(length, |n| n.parse().unwrap());
                    }
                    std::io::Read::read_exact(&mut from, &mut vec![0; length]).unwrap();
                    let body = if head.starts_with("POST /api/tts") { wav::make(24_000, &[500; 4800]) } else { br#"{"heard":"What time is it?","reply":"Ten past two. Good night."}"#.to_vec() };
                    let _ = line.write_all(&[format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).as_bytes(), &body].concat());
                });
            }
        });
        at
    }

    #[test]
    fn a_long_answer_begins_with_a_short_piece() {
        let text = "It is 21.5 degrees. Tomorrow it will rain from seven in the morning until late at night. Take an umbrella. And a coat!";
        let all = pieces(text);
        assert_eq!(all.concat(), text);
        assert_eq!(all[0], "It is 21.5 degrees.");
        assert!(all.len() == 3 && pieces("Done").len() == 1 && pieces(" \n").is_empty(), "{all:?}");
    }

    #[test]
    fn the_talk_key_gives_the_answer_before_he_has_said_it_and_he_ends() {
        let drawer = || Drawer(pc());
        let hub = Hub::new(Places::new(Box::new(drawer())), Arc::new(drawer()));
        let phone = Pretended::default();
        let spoken = Arc::clone(&phone.spoken);
        hub.on(Box::new(phone));
        let (to, page) = channel();
        lock(&hub.pages).push(to);
        let of = Arc::clone(&hub);
        let asked = std::thread::spawn(move || of.talk(false));
        while lock(&hub.talking).is_none() {
            std::thread::sleep(Duration::from_millis(5));
        }
        hub.hears(&[0.1; 48_000], 48_000.0);
        std::thread::sleep(Duration::from_millis(150));
        hub.talked(false);
        let answer: Value = serde_json::from_slice(&asked.join().unwrap().body).unwrap();
        assert_eq!(answer["reply"], "Ten past two. Good night.");
        // What the page is told: his sentence is over, two pieces of his voice, and the end of it.
        let mut told = Vec::new();
        while !told.iter().any(|l: &String| l.contains(r#""says":null"#)) {
            told.push(page.recv_timeout(Duration::from_secs(5)).expect("he ends"));
        }
        assert!(told.iter().any(|l| l.contains(r#""talk":"over""#)));
        assert_eq!((spoken.load(Ordering::Acquire), told.iter().filter(|l| l.contains("wave")).count()), (2, 2), "{told:?}");
        assert!(lock(&hub.now).says.is_none() && !lock(&hub.now).busy);
    }
}
