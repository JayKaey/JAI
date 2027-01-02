//! Sir's alarms and timers on this phone. The alarms are his own list (`phone_alarms`, on the PC and inside the app): it says what is to
//! ring when, and here that is handed to Apple's alarms (`ios/clock/`), which ring by themselves from then on, through silent mode and
//! while the app is closed. The timers are this phone's own.

use serde_json::{json, Value};

/// Where his list is asked for and changed.
pub const ALARMS: &str = "/api/alarms";

/// A timer that runs here, or rests.
#[derive(Clone, Debug, PartialEq)]
pub struct Timer {
    pub id: String,
    pub name: String,
    /// How long it is (s), and when it ends (ms since 1970).
    pub long: u64,
    pub ends: u64,
    /// How much of it is left (ms), while it rests.
    pub rests: Option<u64>,
}

impl Timer {
    pub fn left(&self, now: u64) -> u64 {
        self.rests.unwrap_or_else(|| self.ends.saturating_sub(now))
    }

    /// As the clock takes it: ringing in `left` ms.
    fn for_the_clock(&self, left: u64) -> Value {
        json!({ "id": self.id, "title": if self.name.is_empty() { "Timer" } else { &self.name }, "secs": left as f64 / 1000.0, "long": self.long as f64, "snooze": 0.0 })
    }
}

pub fn read(kept: &str) -> Vec<Timer> {
    let all: Value = serde_json::from_str(kept).unwrap_or_default();
    (all.as_array().into_iter().flatten())
        .filter_map(|of| Some(Timer { id: of["id"].as_str()?.into(), name: of["name"].as_str()?.into(), long: of["long"].as_u64()?, ends: of["ends"].as_u64()?, rests: of["rests"].as_u64() }))
        .collect()
}

pub fn written(timers: &[Timer]) -> String {
    json!(timers.iter().map(|t| json!({ "id": t.id, "name": t.name, "long": t.long, "ends": t.ends, "rests": t.rests })).collect::<Vec<_>>()).to_string()
}

/// "8 minutes and 12 seconds"; of more than two days only these and their hours.
pub fn spoken(ms: u64) -> String {
    let all = ms.div_ceil(1000);
    let parts = if all >= 48 * 3600 { vec![(all / 86_400, "day"), (all / 3600 % 24, "hour")] } else { vec![(all / 3600, "hour"), (all / 60 % 60, "minute"), (all % 60, "second")] };
    let parts: Vec<String> = parts.into_iter().filter(|(n, _)| *n > 0).map(|(n, of)| format!("{n} {of}{}", if n == 1 { "" } else { "s" })).collect();
    match parts.split_last() {
        None => "no time".into(),
        Some((last, [])) => last.clone(),
        Some((last, first)) => format!("{} and {last}", first.join(", ")),
    }
}

/// "8:12", "1:05:00".
pub fn figures(ms: u64) -> String {
    let all = ms.div_ceil(1000);
    if all < 3600 { format!("{}:{:02}", all / 60, all % 60) } else { format!("{}:{:02}:{:02}", all / 3600, all / 60 % 60, all % 60) }
}

/// What an order about a timer does: what the clock is to do for it, and what he says to it. `name`: what it is called, how long it is
/// ("600"), or nothing (the one set last); `new`: the name of a new one on the clock.
pub fn orders(timers: &mut Vec<Timer>, cmd: &str, name: &str, seconds: f64, now: u64, new: String) -> (Option<Value>, Result<String, String>) {
    timers.retain(|t| t.rests.is_some() || t.ends > now);
    let set = |off: &[String], on: &[Value]| Some(json!({ "what": "set", "off": off, "on": on }));
    if cmd == "set" {
        let long = (seconds.max(1.0).round() as u64).min(86_399);
        let one = Timer { id: new, name: name.trim().into(), long, ends: now + long * 1000, rests: None };
        timers.push(one.clone());
        return (set(&[], &[one.for_the_clock(long * 1000)]), Ok(format!("{} on the clock.", spoken(long * 1000))));
    }
    if timers.is_empty() {
        return (None, Err("no timer runs there.".into()));
    }
    if cmd == "cancel all" {
        let gone: Vec<String> = timers.drain(..).map(|t| t.id).collect();
        return (set(&gone, &[]), Ok(if gone.len() == 1 { "The timer is off.".into() } else { format!("All {} timers are off.", gone.len()) }));
    }
    let called = name.trim().to_lowercase();
    if cmd == "left" && called.is_empty() && timers.len() > 1 {
        let all: Vec<String> = timers.iter().map(|t| format!("{} on {}", spoken(t.left(now)), if t.name.is_empty() { format!("the one of {}", spoken(t.long * 1000)) } else { t.name.clone() })).collect();
        return (None, Ok(format!("{} timers: {}.", timers.len(), all.join(", "))));
    }
    let meant = timers.iter().rposition(|t| called.is_empty() || t.id == called || t.name.to_lowercase().contains(&called) || called == t.long.to_string());
    let Some(at) = meant else { return (None, Err(format!("no {name} timer runs there."))) };
    let (left, one) = (timers[at].left(now), &mut timers[at]);
    match cmd {
        "left" => (None, Ok(format!("{} left{}.", spoken(left), if one.rests.is_some() { ", and it rests" } else { "" }))),
        "pause" => {
            one.rests = Some(left);
            (Some(json!({ "what": "pause", "id": one.id })), Ok(format!("It rests, with {} left.", spoken(left))))
        }
        "go on" => {
            (one.rests, one.ends) = (None, now + left);
            (Some(json!({ "what": "resume", "id": one.id })), Ok(format!("It goes on: {} left.", spoken(left))))
        }
        "cancel" => {
            let gone = timers.remove(at);
            (set(&[gone.id], &[]), Ok("The timer is off.".into()))
        }
        "add" | "set to" | "restart" => {
            let (long, left) = match cmd {
                "add" => (one.long as f64 + seconds, left as f64 + seconds * 1000.0),
                "set to" => (seconds, seconds * 1000.0),
                _ => (one.long as f64, one.long as f64 * 1000.0),
            };
            if left < 1000.0 {
                return (None, Err("less than that isn't left on it.".into()));
            }
            let (old, left) = (std::mem::replace(&mut one.id, new), left as u64);
            (one.long, one.ends, one.rests) = ((long.max(1.0) as u64).min(86_399), now + left, None);
            (set(&[old], &[one.for_the_clock(left)]), Ok(format!("{} left now.", spoken(left))))
        }
        _ => (None, Err("that is no order for a timer.".into())),
    }
}

/// One of his rings as the clock takes it (`Clock.swift`). `moment`: an hour of a day where the phone is, in s since 1970.
pub fn for_the_clock(ring: &Value, moment: impl Fn(&str) -> Option<f64>) -> Option<Value> {
    let mut of = json!({ "id": ring["id"].as_str()?, "title": ring["title"], "sound": ring["sound"].as_str().unwrap_or(""), "snooze": ring["snooze"].as_f64().unwrap_or(0.0) * 60.0 });
    if let Some(at) = ring["at"].as_str() {
        of["at"] = json!(moment(at)?);
    } else {
        let (hour, minute) = ring["time"].as_str()?.split_once(':')?;
        (of["hour"], of["minute"]) = (json!(hour.parse::<u8>().ok()?), json!(minute.parse::<u8>().ok()?));
        // (His week begins on a Monday, 0; Apple's on a Sunday, 1.)
        of["days"] = json!(ring["days"].as_array()?.iter().filter_map(|day| Some((day.as_u64()? + 1) % 7 + 1)).collect::<Vec<_>>());
    }
    Some(of)
}

/// The name of a ring carries the colour it was set in ("ffd400"): in another colour of his it is another ring, and is set anew.
pub fn worn(id: &str, colour: &str) -> String {
    id.get(..30).map_or_else(|| id.to_string(), |first| format!("{first}{colour}"))
}

/// That colour as Apple takes it: red, green, blue.
pub fn parts(colour: &str) -> [f64; 3] {
    [0, 2, 4].map(|at| colour.get(at..at + 2).and_then(|two| u8::from_str_radix(two, 16).ok()).map_or(1.0, |n| f64::from(n) / 255.0))
}

/// What the clock has to let go and to take so that it rings with `wanted` alone. What rings just now or sleeps on is left alone, also in
/// another colour (it is set anew once it is done), and the timers are none of it.
pub fn differs(wanted: &[Value], there: &Value, timers: &[Timer]) -> (Vec<String>, Vec<Value>) {
    let stands: Vec<(&str, &str)> = there["alarms"].as_array().into_iter().flatten().filter_map(|of| Some((of["id"].as_str()?, of["state"].as_str()?))).collect();
    let off = stands.iter().filter(|(id, state)| *state == "scheduled" && !wanted.iter().any(|ring| ring["id"] == *id) && !timers.iter().any(|t| t.id == *id)).map(|(id, _)| id.to_string()).collect();
    let same = |ring: &Value, id: &str, state: &str| ring["id"] == id || state != "scheduled" && ring["id"].as_str().and_then(|ring| ring.get(..30)).is_some_and(|ring| id.starts_with(ring));
    let mut on: Vec<Value> = wanted.iter().filter(|ring| !stands.iter().any(|(id, state)| same(ring, id, state))).cloned().collect();
    // (Those that come back by the week first, then the nearest: a phone may take only so many.)
    on.sort_by(|one, other| one["at"].as_f64().unwrap_or(0.0).total_cmp(&other["at"].as_f64().unwrap_or(0.0)));
    (off, on)
}

#[cfg(target_os = "ios")]
pub use phone::*;

#[cfg(target_os = "ios")]
mod phone {
    use super::*;
    use crate::app::{ask_main, in_front, kept, keeps, on_main, PARTS};
    use crate::device::Done;
    use crate::screens::accent;
    use std::ffi::{c_char, c_void, CStr, CString};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{channel, Sender};
    use std::sync::{Mutex, MutexGuard, OnceLock};
    use std::time::Duration;

    /// Why nothing rings here, where the phone does not let him.
    pub const NOT_ALLOWED: &str = "the phone doesn't let me ring: allow it in Settings, J.A.I., Alarms.";

    /// One thing after the other: two looks at his list at once would set each alarm twice.
    static ONE: Mutex<()> = Mutex::new(());

    fn one() -> MutexGuard<'static, ()> {
        ONE.lock().unwrap_or_else(|e| e.into_inner())
    }

    type Told = extern "C" fn(usize, *const c_char);
    type Clock = unsafe extern "C" fn(*const c_char, usize, Told);
    type Hears = unsafe extern "C" fn(usize, Told);

    /// The line to Apple's alarms, where the phone has them (since iOS 26): what is asked of them, and what they say by themselves.
    fn line() -> Option<(Clock, Hears)> {
        static LINE: OnceLock<Option<(Clock, Hears)>> = OnceLock::new();
        *LINE.get_or_init(|| {
            if !objc2::available!(ios = 26.0) {
                return None;
            }
            // SAFETY: the app's own library, whose two functions are of these kinds (`Clock.swift`).
            unsafe {
                let library = libc::dlopen(c"@executable_path/Frameworks/JaiClock.framework/JaiClock".as_ptr(), libc::RTLD_NOW);
                if library.is_null() {
                    eprintln!("clock: {}", CStr::from_ptr(libc::dlerror()).to_string_lossy());
                    return None;
                }
                let (asks, hears) = (libc::dlsym(library, c"jai_clock".as_ptr()), libc::dlsym(library, c"jai_clock_hears".as_ptr()));
                (!asks.is_null() && !hears.is_null()).then(|| (std::mem::transmute::<*mut c_void, Clock>(asks), std::mem::transmute::<*mut c_void, Hears>(hears)))
            }
        })
    }

    /// Asks it, and waits for its answer. (Never on the main thread: Sir may be asked first whether he may.)
    fn clock(asked: &Value) -> Option<Value> {
        // (Only one of the pictures is of a phone that really rings.)
        #[cfg(feature = "demo")]
        if crate::demo::part() != "rings" && !crate::demo::part().starts_with("inside") {
            return Some(json!({ "may": "yes", "alarms": timers().iter().map(|t| json!({ "id": t.id, "state": "countdown" })).collect::<Vec<_>>() }));
        }
        extern "C" fn told(to: usize, said: *const c_char) {
            // SAFETY: the box made below, which comes back once; text that stands while this runs.
            let (to, said) = unsafe { (Box::from_raw(to as *mut Sender<String>), CStr::from_ptr(said).to_string_lossy().into_owned()) };
            let _ = to.send(said);
        }
        let (line, text) = (line()?.0, CString::new(asked.to_string()).ok()?);
        let (to, from) = channel::<String>();
        // SAFETY: as `line` says, and the box comes back through `told`.
        unsafe { line(text.as_ptr(), Box::into_raw(Box::new(to)) as usize, told) };
        let said: Value = serde_json::from_str(&from.recv_timeout(Duration::from_secs(if asked["what"] == "ask" { 300 } else { 20 })).ok()?).ok()?;
        if let Some(why) = said["why"].as_str().filter(|why| !why.is_empty()) {
            eprintln!("clock: {} {why}", asked["what"]);
        }
        Some(said)
    }

    /// One of them rings just now; and since when the app is looked at.
    static RINGS: AtomicBool = AtomicBool::new(false);
    static OPENED: Mutex<Option<std::time::Instant>> = Mutex::new(None);

    pub fn ring() -> bool {
        RINGS.load(Ordering::Acquire)
    }

    /// From now on he knows when the phone rings: "stop" and "turn the alarm off" mean that one then.
    pub fn hears() {
        extern "C" fn told(_: usize, said: *const c_char) {
            // SAFETY: text that stands while this runs.
            let rings = unsafe { *said } != 0;
            if RINGS.swap(rings, Ordering::AcqRel) != rings {
                on_main(leads);
                std::thread::spawn(|| {
                    if let Some(parts) = PARTS.get() {
                        let _ = parts.hub.greets();
                    }
                    tidies();
                });
            }
        }
        std::thread::spawn(|| {
            if let Some((_, hears)) = line() {
                // SAFETY: as `line` says.
                unsafe { hears(0, told) };
            }
        });
    }

    /// The app is looked at.
    pub fn opened() {
        *OPENED.lock().unwrap_or_else(|e| e.into_inner()) = Some(std::time::Instant::now());
        leads();
    }

    /// Opened while one rings (that was put aside), the app shows the page where it can be stopped.
    fn leads() {
        let just = OPENED.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|at| at.elapsed() < Duration::from_secs(6));
        if ring() && just {
            crate::screens::goes("alarm");
        }
        crate::screens::timed();
    }

    /// What rings just now is stopped by a key of the app, or sleeps on for a while (`on`).
    pub fn stops(on: bool) {
        let _one = one();
        for id in alerting() {
            // (One that has no second key can't sleep on.)
            if !on || clock(&json!({ "what": "snooze", "id": id })).is_none_or(|said| said["why"] != "") {
                clock(&json!({ "what": "stop", "id": id }));
            }
        }
    }

    /// The names of those that ring just now.
    fn alerting() -> Vec<String> {
        let there = clock(&json!({ "what": "may" })).unwrap_or_default();
        there["alarms"].as_array().into_iter().flatten().filter(|one| one["state"] == "alerting").filter_map(|one| one["id"].as_str()).map(str::to_string).collect()
    }

    /// What rings, or sleeps on until it rings again, falls silent (`of`: those alone), and an alarm comes back on its next day. Whether any did.
    fn silences(said: &Value, of: impl Fn(&str) -> bool) -> bool {
        let timers = timers();
        let mut any = false;
        for one in said["alarms"].as_array().into_iter().flatten() {
            let (id, state) = (one["id"].as_str().unwrap_or(""), one["state"].as_str().unwrap_or(""));
            // (A timer that counts is none that sleeps on.)
            if (state == "alerting" || state == "countdown" && !timers.iter().any(|t| t.id == id)) && of(id) {
                any = true;
                // (Where Apple's clock stops only what rings, one that sleeps on is taken away: `holds` sets it anew for its next day.)
                if clock(&json!({ "what": "stop", "id": id })).is_none_or(|said| said["why"] != "") {
                    clock(&json!({ "what": "set", "off": [id] }));
                }
            }
        }
        any
    }

    /// "Stop", said to him while the phone rings.
    pub fn silence() {
        let _one = one();
        if let Some(said) = clock(&json!({ "what": "may" })) {
            silences(&said, |_| true);
        }
    }

    /// Whether the phone lets him ring. Sir is asked with the first alarm, while the app is in front.
    fn allowed(ask: bool) -> Option<Value> {
        let said = clock(&json!({ "what": "may" }))?;
        if ask && said["may"] == "ask" && ask_main(in_front) == Some(true) { clock(&json!({ "what": "ask" })) } else { Some(said) }
    }

    /// Whether his alarms ring on this device: an iPhone does, an iPad beside it only where Sir wants that.
    pub fn rings_here() -> bool {
        kept("rings").map_or_else(|| *crate::wire::DEVICE.get().unwrap_or(&"iPhone") != "iPad", |rings| rings == "yes")
    }

    /// The timers as the PC hears of them.
    pub fn told() -> Value {
        timers().iter().map(|t| json!({ "name": t.name, "long": t.long, "left": t.left(now()), "rests": t.rests.is_some() })).collect()
    }

    pub fn timers() -> Vec<Timer> {
        kept("timers").map(|kept| read(&kept)).unwrap_or_default()
    }

    pub fn now() -> u64 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis() as u64
    }

    /// "2027-01-04T07:35:00" where the phone is, in s since 1970.
    fn moment(at: &str) -> Option<f64> {
        let n: Vec<i32> = at.split(['-', 'T', ':']).filter_map(|n| n.parse().ok()).collect();
        let [year, month, day, hour, minute, second] = n[..] else { return None };
        // SAFETY: plain numbers; the phone's own clock fills in the rest.
        let secs = unsafe {
            let mut tm: libc::tm = std::mem::zeroed();
            (tm.tm_year, tm.tm_mon, tm.tm_mday, tm.tm_hour, tm.tm_min, tm.tm_sec, tm.tm_isdst) = (year - 1900, month - 1, day, hour, minute, second, -1);
            libc::mktime(&mut tm)
        };
        (secs > 0).then_some(secs as f64)
    }

    /// "06:45" as a moment of today, for the wheels; and back.
    pub fn moment_of(hour: &str) -> Option<f64> {
        let now = tm_of(now() as f64 / 1000.0);
        moment(&format!("{}-{}-{}T{hour}:00", now.tm_year + 1900, now.tm_mon + 1, now.tm_mday))
    }

    pub fn hour_of(moment: f64) -> String {
        let at = tm_of(moment);
        format!("{:02}:{:02}", at.tm_hour, at.tm_min)
    }

    /// The moment as his list writes it.
    #[cfg(feature = "demo")]
    pub fn written_hour(moment: f64) -> String {
        let at = tm_of(moment);
        format!("{}-{:02}-{:02}T{:02}:{:02}:{:02}", at.tm_year + 1900, at.tm_mon + 1, at.tm_mday, at.tm_hour, at.tm_min, at.tm_sec)
    }

    fn tm_of(moment: f64) -> libc::tm {
        // SAFETY: a number, and a place for what it means where the phone is.
        unsafe {
            let mut tm: libc::tm = std::mem::zeroed();
            libc::localtime_r(&(moment as libc::time_t), &mut tm);
            tm
        }
    }

    /// To his list, on the PC or inside the app, through the app's own door.
    pub fn ask(method: &str, what: Option<&Value>) -> Result<(u16, Vec<u8>), String> {
        let (door, body) = (PARTS.get().ok_or("The app is still starting.")?.door.address(), what.map(Value::to_string));
        crate::wire::ask(&door, method, ALARMS, body.as_ref().map(|body| ("application/json", body.as_bytes())), Duration::from_secs(20))
    }

    /// The pages show how it stands.
    fn shows(may: &str) {
        let may = may.to_string();
        on_main(move || crate::screens::rings(&may));
    }

    /// Each ring wears that colour, and has a sound that is there.
    fn coloured(mut ring: Value, colour: &str) -> Value {
        if ring["sound"].as_str().is_none_or(|sound| crate::tones::ready(sound).is_err()) {
            ring["sound"] = json!("");
        }
        // (Without the part that counts down on the lock screen Apple may let an alarm that sleeps on, or a timer, drop: they ring once
        // then, at their hour.)
        static COUNTS: OnceLock<bool> = OnceLock::new();
        if !COUNTS.get_or_init(|| std::env::current_exe().is_ok_and(|app| app.with_file_name("PlugIns").join("JaiLive.appex").exists())) {
            ring["snooze"] = json!(0.0);
            if let Some(secs) = ring.as_object_mut().and_then(|ring| ring.remove("secs")).and_then(|secs| secs.as_f64()) {
                ring["at"] = json!(now() as f64 / 1000.0 + secs);
            }
        }
        ring["colour"] = json!(parts(colour));
        ring
    }

    /// The app wears other colours: so does everything that rings here or counts down, also what was set before.
    pub fn recolours() {
        std::thread::spawn(|| {
            {
                let (_one, colour, mut all) = (one(), accent(), timers());
                let there = clock(&json!({ "what": "may" })).unwrap_or_default();
                let counts = |id: &str| there["alarms"].as_array().into_iter().flatten().any(|one| one["id"] == id && one["state"] != "alerting");
                let fine = |said: Option<Value>| said.is_some_and(|said| said["why"] == "");
                for timer in all.iter_mut().filter(|timer| !timer.id.ends_with(&colour) && counts(&timer.id)) {
                    let (new, left) = (Timer { id: worn(&timer.id, &colour), ..timer.clone() }, timer.left(now()));
                    let mut ring = new.for_the_clock(left);
                    ring["sound"] = json!(kept("timer_sound").unwrap_or_default());
                    // (The new one first: where the clock doesn't take it, the old one counts on.)
                    if fine(clock(&json!({ "what": "set", "on": [coloured(ring, &colour)] }))) {
                        if new.rests.is_some() {
                            clock(&json!({ "what": "pause", "id": new.id }));
                        }
                        clock(&json!({ "what": "set", "off": [timer.id] }));
                        *timer = new;
                    }
                }
                keeps("timers", &written(&all));
            }
            on_main(crate::screens::timed);
            looks(false);
        });
    }

    /// What stands on his lock screen, beside the clock or below it: the next alarms this phone rings with, one after the other (`Live.swift`).
    fn leaves(answer: &Value, rings: bool) {
        static LEFT: Mutex<String> = Mutex::new(String::new());
        // (A PC of before this version doesn't say: then nothing is claimed.)
        let Some(coming) = answer["coming"].as_array() else { return };
        let next = json!(coming.iter().filter(|_| rings).filter_map(|of| Some(json!({ "at": moment(of["at"].as_str()?)?, "name": of["name"], "what": of["what"] }))).collect::<Vec<_>>()).to_string();
        let mut left = LEFT.lock().unwrap_or_else(|e| e.into_inner());
        if *left != next && clock(&json!({ "what": "shows", "next": next })).is_some_and(|said| said["why"] == "") {
            *left = next;
        }
    }

    /// Days of school are ahead of which nobody knows yet when they begin, and no alarm rings then: he says so here on the evening before each,
    /// whatever has become of the PC until then. Once it is known he doesn't.
    fn warns(blind: &Value) {
        static SET: Mutex<Option<String>> = Mutex::new(None);
        let (new, mut set) = (blind.to_string(), SET.lock().unwrap_or_else(|e| e.into_inner()));
        if set.as_ref() != Some(&new) {
            let says = blind["says"].as_str().unwrap_or("");
            let all = blind["told"].as_array().into_iter().flatten().filter_map(|at| Some((moment(at.as_str()?)?, says.to_string()))).filter(|(at, _)| *at > now() as f64 / 1000.0).collect();
            on_main(move || crate::device::says_later(all));
            *set = Some(new);
        }
    }

    /// His list as it was just answered: the phone rings with it from now on, and with nothing else. Whether it does.
    pub fn holds(answer: &Value) -> bool {
        let Some(rings) = answer["rings"].as_array() else { return false };
        let (_one, colour, Some(parts)) = (one(), accent(), PARTS.get()) else { return false };
        let in_colour = |ring: &Value| {
            let mut ring = ring.clone();
            ring["id"] = json!(worn(ring["id"].as_str().unwrap_or(""), &colour));
            ring
        };
        let rings: Vec<Value> = rings.iter().map(in_colour).collect();
        if answer["inside"] != true {
            parts.hub.keeps_beside("alarms_of_the_pc.json", &answer["rows"].to_string());
            // (Also before one that may ring after all: a lesson that was cancelled is held, or a morning becomes known.)
            let may = answer["listens"].as_str().and_then(moment).map(|at| (at * 1000.0) as i64);
            let next = answer["alarms"].as_array().into_iter().flatten().filter(|a| a["on"] == true).filter_map(|a| a["at"].as_i64()).chain(may).min().unwrap_or(i64::MAX);
            keeps("alarms_known", &format!("{} {next}", answer["stamp"].as_str().unwrap_or("")));
        }
        let wanted: Vec<Value> = if rings_here() { rings.iter().filter_map(|ring| for_the_clock(ring, moment)).collect() } else { Vec::new() };
        // (Also with one that has nothing to ring before yet: what it rings before becomes known while the app sleeps, and nobody can ask then.)
        let set = answer["alarms"].as_array().into_iter().flatten().any(|a| a["on"] == true);
        let Some(mut said) = allowed(rings_here() && set) else {
            shows("never");
            return false;
        };
        let may = said["may"].as_str().unwrap_or("no").to_string();
        if may == "yes" {
            // (One he cancelled while it rings or sleeps on does not ring again. Which alarm a ring belongs to is kept here.)
            let names: Value = kept("alarm_ids").and_then(|kept| serde_json::from_str(&kept).ok()).unwrap_or_default();
            let gone = |id: &str| names[id].is_string() && answer["gone"].as_array().is_some_and(|gone| gone.contains(&names[id]));
            if silences(&said, gone) {
                said = clock(&json!({ "what": "may" })).unwrap_or(said);
            }
            let (off, on) = differs(&wanted, &said, &timers());
            if !(off.is_empty() && on.is_empty()) {
                said = clock(&json!({ "what": "set", "off": off, "on": on.into_iter().map(|ring| coloured(ring, &colour)).collect::<Vec<_>>() })).unwrap_or(said);
            }
            let stands = said["alarms"].as_array().into_iter().flatten().filter_map(|of| of["id"].as_str());
            let now: serde_json::Map<String, Value> = stands.filter_map(|id| Some((id.to_string(), rings.iter().find(|ring| ring["id"] == id).map(|ring| ring["alarm"].clone()).or(names[id].is_string().then(|| names[id].clone()))?))).collect();
            keeps("alarm_ids", &Value::Object(now).to_string());
        }
        shows(&may);
        news(&answer["news"]);
        warns(if may == "yes" && rings_here() { &answer["blind"] } else { &Value::Null });
        leaves(answer, may == "yes" && rings_here());
        // (He is told what rings here by itself, whenever that is something else than before, and every few hours that it still does: what
        // rings here does not ring on the PC.)
        let (_, missing) = differs(&wanted, &said, &[]);
        let held: Vec<&Value> = rings.iter().filter(|ring| may == "yes" && wanted.iter().any(|one| one["id"] == ring["id"]) && !missing.iter().any(|one| one["id"] == ring["id"])).collect();
        static TOLD: Mutex<(String, u64)> = Mutex::new((String::new(), 0));
        let (now, device) = (format!("{} {}", answer["inside"], json!(held)), crate::wire::DEVICE.get().unwrap_or(&"iPhone"));
        let told = || TOLD.lock().unwrap_or_else(|e| e.into_inner());
        let is_new = { let told = told(); told.0 != now || told.1 + 3 * 3_600_000 < self::now() };
        if is_new && matches!(ask("POST", Some(&json!({ "do": "holds", "device": device, "rings": held }))), Ok((200, _))) {
            *told() = (now, self::now());
        }
        may == "yes" && missing.is_empty()
    }

    /// What the PC said last: how its list stood (its own word for it), and when the next of them rings (ms since 1970).
    pub fn known() -> Option<(String, i64)> {
        let kept = kept("alarms_known")?;
        let (stamp, next) = kept.split_once(' ')?;
        Some((stamp.into(), next.parse().ok()?))
    }

    /// What the PC has to tell (an alarm of his rings at another time without his doing, a lesson was cancelled): each once, and without a
    /// sound at night.
    fn news(all: &Value) {
        let last = kept("alarm_news").and_then(|last| last.parse::<u64>().ok()).unwrap_or(0);
        let night = !(8..22).contains(&tm_of(now() as f64 / 1000.0).tm_hour);
        for of in all.as_array().into_iter().flatten() {
            let (Some(at), Some(text)) = (of["at"].as_u64(), of["text"].as_str().map(str::to_string)) else { continue };
            if rings_here() && at > last && at + 18 * 3_600_000 > now() {
                keeps("alarm_news", &at.to_string());
                on_main(move || crate::device::tells(&text, night));
            }
        }
    }

    /// Asks for his list, shows it and rings with it. `woken`: by the phone, for a moment: only the PC is asked then, and he inside the app
    /// is not started. Not on the main thread.
    pub fn looks(woken: bool) -> bool {
        let Some(parts) = PARTS.get().filter(|parts| !parts.places.key().is_empty()) else { return false };
        // (What he is told goes through the app's own door, which the phone may have taken away while the app slept.)
        if woken {
            crate::app::opens_again();
        }
        let asks = || {
            let came = if woken { parts.places.ask_the_pc("GET", ALARMS, None, Duration::from_secs(12)) } else { ask("GET", None) };
            came.ok().filter(|(status, _)| *status == 200).and_then(|(_, body)| serde_json::from_slice::<Value>(&body).ok())
        };
        let Some(mut answer) = asks() else { return false };
        // (What was set here without the PC goes there before the PC's list counts: that lacks it, and it would be gone.)
        if answer["inside"] != true && parts.hub.owes_the_pc() {
            parts.hub.hands_over(woken);
            let Some(again) = asks().filter(|_| !parts.hub.owes_the_pc()) else { return false };
            answer = again;
        }
        // (He said "stop" to the PC while this phone rings and the app slept.)
        if woken && answer["stop"] == true {
            silence();
        }
        let shown = answer.clone();
        on_main(move || crate::screens::heard(ALARMS, shown));
        holds(&answer)
    }

    /// His answer to what was changed on the page: rung with, unless the PC lacks something yet.
    pub fn takes(answer: &Value) -> bool {
        if answer["inside"] != true && PARTS.get().is_some_and(|parts| parts.hub.owes_the_pc()) { looks(false) } else { holds(answer) }
    }

    /// An order about a timer, by a key or by word. `sound`: what it rings with (None: as the timers do).
    pub fn timer(cmd: String, name: String, seconds: f64, sound: Option<String>, done: Done) {
        let _ = std::thread::Builder::new().name("timer".into()).stack_size(512 * 1024).spawn(move || {
            let (ok, says) = {
                let _one = one();
                let mut all = timers();
                // (One that rings is what "stop the timer" means.)
                if matches!(cmd.as_str(), "cancel" | "cancel all" | "pause") {
                    let ringing: Vec<String> = alerting().into_iter().filter(|id| all.iter().any(|t| t.id == *id)).collect();
                    if !ringing.is_empty() {
                        ringing.iter().for_each(|id| _ = clock(&json!({ "what": "stop", "id": id })));
                        all.retain(|t| !ringing.contains(&t.id));
                        keeps("timers", &written(&all));
                        on_main(crate::screens::timed);
                        return done(true, "The timer is off.".into());
                    }
                }
                let colour = accent();
                let (asked, said) = orders(&mut all, &cmd, &name, seconds, now(), worn(&uuid(), &colour));
                match (asked, said) {
                    (None, said) => (said.is_ok(), said.unwrap_or_else(|why| why)),
                    (Some(mut asked), said) => match allowed(true) {
                        // (A phone without such alarms: a notification, as far as silent mode lets one through.)
                        None if cmd == "set" => {
                            let says = if name.trim().is_empty() { "Your timer is up.".to_string() } else { name.clone() };
                            return on_main(move || crate::device::notify("J.A.I. timer", &says, seconds, "", done));
                        }
                        Some(may) if may["may"] == "yes" => {
                            for ring in asked["on"].as_array_mut().into_iter().flatten() {
                                ring["sound"] = json!(sound.clone().or_else(|| kept("timer_sound")).unwrap_or_default());
                                *ring = coloured(ring.take(), &colour);
                            }
                            match clock(&asked).and_then(|said| said["why"].as_str().map(|why| why.is_empty())) {
                                Some(true) => {
                                    keeps("timers", &written(&all));
                                    (true, said.unwrap_or_default())
                                }
                                _ => (false, "the phone's clock didn't take it.".into()),
                            }
                        }
                        _ => (false, NOT_ALLOWED.into()),
                    },
                }
            };
            on_main(crate::screens::timed);
            // (First the PC hears which ones run here now: what follows in the same sentence may be about it.)
            if let Some(parts) = PARTS.get() {
                let _ = parts.hub.greets();
            }
            done(ok, says);
        });
    }

    /// A timer that was stopped on the lock screen is none any more.
    pub fn tidies() {
        let _one = one();
        let all = timers();
        if all.is_empty() {
            return;
        }
        let Some(said) = clock(&json!({ "what": "may" })) else { return };
        let stands: Vec<Timer> = all.iter().filter(|t| said["alarms"].as_array().into_iter().flatten().any(|of| of["id"] == t.id.as_str())).cloned().collect();
        if stands.len() < all.len() {
            keeps("timers", &written(&stands));
        }
        on_main(crate::screens::timed);
    }

    fn uuid() -> String {
        objc2_foundation::NSUUID::UUID().UUIDString().to_string().to_lowercase()
    }

    #[link(name = "BackgroundTasks", kind = "framework")]
    extern "C" {}

    /// The names under which the phone wakes the app (Info.plist has them too): now and then, and at night on the charger.
    const WOKEN: [&str; 2] = ["io.github.jaykaey.jai.looks", "io.github.jaykaey.jai.night"];

    /// What the app does when the phone wakes it: a look at his list, for a lesson that was cancelled, or an alarm set at the PC. (Said
    /// before the app is done starting, as Apple wants it.)
    pub fn wakes() {
        use objc2::runtime::{AnyObject, Bool};
        use objc2::{class, msg_send};
        for name in WOKEN {
            let woken = block2::RcBlock::new(|task: *mut AnyObject| {
                let task = task as usize;
                std::thread::spawn(move || {
                    let fine = looks(true);
                    on_main(|| {
                        asks_to_be_woken();
                        crate::night::stands_by();
                    });
                    // SAFETY: the task stands until it is told that it is done.
                    let _: () = unsafe { msg_send![task as *mut AnyObject, setTaskCompletedWithSuccess: fine] };
                });
            });
            // SAFETY: Apple's keeper of such tasks, a name that stands in Info.plist, and its own queue.
            unsafe {
                let keeper: *mut AnyObject = msg_send![class!(BGTaskScheduler), sharedScheduler];
                let _: Bool = msg_send![keeper, registerForTaskWithIdentifier: &*objc2_foundation::NSString::from_str(name), usingQueue: std::ptr::null_mut::<AnyObject>(), launchHandler: &*woken];
            }
        }
    }

    /// Asks the phone to wake the app again. (When it does is its own affair.)
    pub fn asks_to_be_woken() {
        use objc2::rc::Retained;
        use objc2::runtime::{AnyObject, Bool};
        use objc2::{class, msg_send};
        for (k, name) in WOKEN.iter().enumerate() {
            let kind = if k == 0 { class!(BGAppRefreshTaskRequest) } else { class!(BGProcessingTaskRequest) };
            // SAFETY: requests of these kinds, made as Apple says, and a date.
            unsafe {
                let keeper: *mut AnyObject = msg_send![class!(BGTaskScheduler), sharedScheduler];
                let made: *mut AnyObject = msg_send![kind, alloc];
                let Some(request) = Retained::<AnyObject>::from_raw(msg_send![made, initWithIdentifier: &*objc2_foundation::NSString::from_str(name)]) else { continue };
                let soon = objc2_foundation::NSDate::dateWithTimeIntervalSinceNow(20.0 * 60.0);
                let _: () = msg_send![&*request, setEarliestBeginDate: &*soon];
                if k == 1 {
                    let _: () = msg_send![&*request, setRequiresNetworkConnectivity: true];
                    let _: () = msg_send![&*request, setRequiresExternalPower: true];
                }
                let _: Bool = msg_send![keeper, submitTaskRequest: &*request, error: std::ptr::null_mut::<*mut AnyObject>()];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids() -> impl FnMut() -> String {
        let mut n = 0;
        move || {
            n += 1;
            format!("t{n}")
        }
    }

    /// Set, looked at, paused, gone on with, made longer, begun anew and switched off: by word or by a key it is the same.
    #[test]
    fn a_timer_obeys() {
        let (mut all, mut id) = (Vec::new(), ids());
        let mut does = |cmd: &str, name: &str, seconds: f64, now: u64| orders(&mut all, cmd, name, seconds, now, id());
        let (asked, said) = does("set", "Pizza", 720.0, 0);
        assert_eq!((asked.unwrap()["on"][0].clone(), said), (json!({ "id": "t1", "title": "Pizza", "secs": 720.0, "long": 720.0, "snooze": 0.0 }), Ok("12 minutes on the clock.".into())));
        assert_eq!(does("left", "", 0.0, 60_500).1, Ok("10 minutes and 60 seconds left.".replace("10 minutes and 60 seconds", "11 minutes"))); // (half a second is a whole one)
        assert_eq!(does("pause", "pizza", 0.0, 120_000).0, Some(json!({ "what": "pause", "id": "t1" })));
        assert_eq!(does("left", "", 0.0, 900_000).1, Ok("10 minutes left, and it rests.".into()));
        assert_eq!(does("go on", "", 0.0, 900_000), (Some(json!({ "what": "resume", "id": "t1" })), Ok("It goes on: 10 minutes left.".into())));
        let (asked, said) = does("add", "", 300.0, 900_000);
        let asked = asked.unwrap();
        assert_eq!((asked["off"].clone(), asked["on"][0]["secs"].clone(), said), (json!(["t1"]), json!(900.0), Ok("15 minutes left now.".into())));
        assert!(does("add", "", -3600.0, 900_000).1.is_err());
        // A second one: which of them is meant is said by its name, by its length, or it is the last.
        assert!(does("set", "", 600.0, 900_000).1.is_ok());
        assert_eq!(does("left", "", 0.0, 900_000).1, Ok("2 timers: 15 minutes on Pizza, 10 minutes on the one of 10 minutes.".into()));
        assert_eq!(does("left", "600", 0.0, 900_000).1, Ok("10 minutes left.".into()));
        assert!(does("left", "tea", 0.0, 900_000).1.unwrap_err().contains("no tea timer"));
        assert!(does("cancel", "", 0.0, 900_000).0.is_some());
        assert_eq!(does("restart", "", 0.0, 1_000_000).0.unwrap()["on"][0]["secs"], 1020.0);
        assert_eq!(does("cancel all", "", 0.0, 1_000_000).1, Ok("The timer is off.".into()));
        // What is over is none any more, and where none runs he says so.
        assert!(does("set", "", 5.0, 0).1.is_ok());
        assert!(does("left", "", 0.0, 6_000).1.unwrap_err().contains("no timer"));
    }

    #[test]
    fn timers_outlast_the_app() {
        let all = vec![Timer { id: "a".into(), name: "Tea".into(), long: 180, ends: 5_000_000_000_000, rests: None }, Timer { id: "b".into(), name: String::new(), long: 60, ends: 1, rests: Some(30_000) }];
        assert_eq!(read(&written(&all)), all);
        assert!(read("").is_empty() && read("{}").is_empty() && read(r#"[{"id":1}]"#).is_empty());
        assert_eq!([figures(0), figures(59_001), figures(3_599_000), figures(3_900_000)], ["0:00", "1:00", "59:59", "1:05:00"]);
        assert_eq!([spoken(0), spoken(1_000), spoken(3_661_000), spoken(214_260_000)], ["no time", "1 second", "1 hour, 1 minute and 1 second", "2 days and 11 hours"]);
    }

    /// In another colour of his the same ring is another one, and in the same it stays as it is.
    #[test]
    fn a_ring_is_known_by_its_colour_too() {
        let id = "0f1e2d3c-4b5a-4968-8776-655443322110";
        let yellow = worn(id, "ffd400");
        assert_eq!((yellow.as_str(), worn(&yellow, "ffd400") == yellow, worn(&yellow, "ffffff").ends_with("ffffff")), ("0f1e2d3c-4b5a-4968-8776-655443ffd400", true, true));
        assert_eq!((parts("ff0080"), parts("")), ([1.0, 0.0, 128.0 / 255.0], [1.0; 3]));
        assert_eq!(worn("t1", "ffd400"), "t1");
        // (What waits is set anew in the other colour; what sleeps on just now only once it is done, or it would ring twice the next day.)
        let (white, there) = (json!({ "id": worn(id, "ffffff") }), |state: &str| json!({ "alarms": [{ "id": yellow, "state": state }] }));
        let all = std::slice::from_ref(&white);
        assert_eq!(differs(all, &there("scheduled"), &[]), (vec![yellow.clone()], vec![white.clone()]));
        assert_eq!(differs(all, &there("countdown"), &[]), (vec![], vec![]));
    }

    /// The clock gets what it lacks and lets go what nobody wants any more; what stands as it is, what rings or sleeps on, and the timers
    /// stay untouched.
    #[test]
    fn only_what_differs_is_set_anew() {
        let moment = |at: &str| (at == "2027-01-04T07:35:00").then_some(1_000.0);
        let week = for_the_clock(&json!({ "id": "w", "title": "School", "time": "06:45", "days": [0, 4, 6], "sound": "Dawn.caf", "snooze": 9 }), moment).unwrap();
        assert_eq!(week, json!({ "id": "w", "title": "School", "hour": 6, "minute": 45, "days": [2, 6, 1], "sound": "Dawn.caf", "snooze": 540.0 }));
        let once = for_the_clock(&json!({ "id": "o", "title": "", "at": "2027-01-04T07:35:00" }), moment).unwrap();
        assert_eq!((once["at"].clone(), once["snooze"].clone()), (json!(1_000.0), json!(0.0)));
        for bad in [json!({}), json!({ "id": "x" }), json!({ "id": "x", "time": "six", "days": [] }), json!({ "id": "x", "at": "soon" })] {
            assert_eq!(for_the_clock(&bad, moment), None, "{bad}");
        }
        let there = json!({ "alarms": [{ "id": "w", "state": "scheduled" }, { "id": "old", "state": "scheduled" }, { "id": "now", "state": "alerting" }, { "id": "sleeps", "state": "countdown" }, { "id": "t", "state": "scheduled" }] });
        let timers = [Timer { id: "t".into(), name: String::new(), long: 1, ends: 1, rests: None }];
        assert_eq!(differs(&[week.clone(), once.clone()], &there, &timers), (vec!["old".to_string()], vec![once]));
        assert_eq!(differs(std::slice::from_ref(&week), &json!({ "alarms": [{ "id": "w", "state": "countdown" }] }), &[]), (vec![], vec![]));
        let at = |id: &str, at: f64| json!({ "id": id, "at": at });
        assert_eq!(differs(&[at("b", 9.0), at("a", 5.0), week.clone()], &json!({}), &[]).1, [week, at("a", 5.0), at("b", 9.0)]);
    }
}
