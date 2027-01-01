//! The turn of the year: "count down to New Year" opens a window with the time that is left (`gui_fireworks`), ticks its
//! last ten seconds and sets off his fireworks at midnight. "Show me fireworks" has them at once. A rocket follows from
//! its number and the second alone, so the window and the speaker (`mix`) show and sound the same one.

use crate::kit::say;
use crate::pattern::{re, Regex};
use chrono::{Datelike, Local, TimeZone, Utc};
use serde_json::{json, Value};
use std::f32::consts::TAU;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicI64, AtomicU64, Ordering};
use std::sync::{LazyLock, OnceLock, RwLock};
use std::time::Duration;

/// When the first rockets burst (Unix time in milliseconds); 0: the window is closed.
static AT: AtomicI64 = AtomicI64::new(0);
/// The year that begins then; 0: fireworks without one.
static YEAR: AtomicI32 = AtomicI32::new(0);
/// Counts the openings: the thread of an older one ends.
static TURN: AtomicU64 = AtomicU64::new(0);

/// How long the show lasts, how long a rocket climbs, and how many go up: a salvo, one after another, the finale.
pub const SHOW: f32 = 86.0;
pub const CLIMB: f32 = 1.1;
const SALVO: u32 = 7;
const MIDDLE: u32 = 140;
const FINALE: u32 = 44;
/// The seconds that are ticked before it.
const TICKED: f32 = 10.0;

/// His voice, as samples at `tts::KOKORO_RATE`, and whether he is to be silent.
struct Voice {
    says: Box<dyn Fn(&str) -> Option<Vec<f32>> + Send + Sync>,
    silent: Box<dyn Fn() -> bool + Send + Sync>,
}
static VOICE: OnceLock<Voice> = OnceLock::new();
/// What he counts the last ten seconds with: the greeting first, then one to ten.
static COUNT: RwLock<[Vec<f32>; 11]> = RwLock::new([const { Vec::new() }; 11]);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Ball,
    Ring,
    Willow,
    Crackle,
}

/// One rocket: when it bursts, where (parts of the window's width and height), how wide it opens and how long it burns.
#[derive(Clone, Copy, Debug)]
pub struct Rocket {
    pub n: u32,
    pub bursts: f32,
    pub x: f32,
    pub high: f32,
    pub size: f32,
    pub life: f32,
    pub kind: Kind,
}

/// A figure from 0 to 1 that is always the same for the same two numbers.
pub fn chance(n: u32, k: u32) -> f32 {
    let mut x = n.wrapping_mul(0x9E37_79B9) ^ k.wrapping_mul(0x85EB_CA6B).wrapping_add(0x1234_5678);
    x = (x ^ (x >> 15)).wrapping_mul(0x2C1B_3C6D);
    x = (x ^ (x >> 12)).wrapping_mul(0x297A_2D39);
    (x ^ (x >> 15)) as f32 / u32::MAX as f32
}

fn rocket(n: u32) -> Rocket {
    let bursts = match n {
        _ if n < SALVO => n as f32 * 0.13,
        _ if n < SALVO + MIDDLE => 1.6 + (n - SALVO) as f32 * 0.51 + chance(n, 1) * 0.4,
        _ => 74.5 + (n - SALVO - MIDDLE) as f32 * 0.17,
    };
    let kind = match chance(n, 2) {
        _ if n % SALVO == 0 => Kind::Willow,
        c if c < 0.45 => Kind::Ball,
        c if c < 0.62 => Kind::Ring,
        c if c < 0.78 => Kind::Willow,
        _ => Kind::Crackle,
    };
    // (The golden section never puts two in a row over the same place.)
    Rocket { n, bursts, x: 0.1 + 0.8 * (n as f32 * 0.618_034 + 0.3).fract(), high: 0.5 + 0.34 * chance(n, 3), size: 0.75 + 0.5 * chance(n, 4), life: if kind == Kind::Willow { 3.6 } else { 2.4 + 0.6 * chance(n, 5) }, kind }
}

/// The rockets in the air `t` seconds after the beginning, on their way up too.
pub fn rockets(t: f32) -> impl Iterator<Item = Rocket> {
    (0..SALVO + MIDDLE + FINALE).map(rocket).filter(move |rocket| t >= rocket.bursts - CLIMB && t <= rocket.bursts + rocket.life)
}

// ------------------------------------------------------------------------------- the window ----

pub fn is_open() -> bool {
    AT.load(Ordering::Acquire) != 0
}

pub fn close() {
    AT.store(0, Ordering::Release);
    TURN.fetch_add(1, Ordering::AcqRel);
}

/// Seconds since the beginning (before it: below nought) and the year that begins.
pub fn now() -> Option<(f64, Option<i32>)> {
    let at = Some(AT.load(Ordering::Acquire)).filter(|at| *at != 0)?;
    Some(((Utc::now().timestamp_millis() - at) as f64 / 1000.0, Some(YEAR.load(Ordering::Acquire)).filter(|year| *year != 0)))
}

/// Whether he is heard: the last ten seconds, and the show.
pub fn sounding() -> bool {
    now().is_some_and(|(t, year)| t < SHOW as f64 && t > if year.is_some() { -TICKED as f64 } else { -60.0 })
}

/// "Stop" ends a show that is heard; a countdown that still waits stays.
pub fn stop() -> bool {
    let heard = sounding();
    if heard {
        close();
    }
    heard
}

/// For his next start (`goes_on`): the countdown to the new year, for as long as that is ahead.
pub fn stands() -> Option<Value> {
    let (at, year) = (AT.load(Ordering::Acquire), YEAR.load(Ordering::Acquire));
    (year > 0 && at > Utc::now().timestamp_millis()).then(|| json!({ "at": at, "year": year }))
}

pub fn take_up(was: Value) {
    if let Some((at, year)) = was["at"].as_i64().zip(was["year"].as_i64()).filter(|(at, _)| *at > Utc::now().timestamp_millis()) {
        open(at, Some(year as i32));
    }
}

fn open(at: i64, year: Option<i32>) {
    let turn = TURN.fetch_add(1, Ordering::AcqRel) + 1;
    YEAR.store(year.unwrap_or(0), Ordering::Release);
    AT.store(at, Ordering::Release);
    crate::gui::sync_windows();
    // Wakes the speaker in time and greets the year, whether his window is seen or not.
    let _ = std::thread::Builder::new().name("jai-new-year".into()).spawn(move || {
        while TURN.load(Ordering::Acquire) == turn {
            let left = (at - Utc::now().timestamp_millis()) as f32 / 1000.0;
            if left < TICKED + 2.0 {
                crate::tts::wake_speaker();
            }
            if year.is_some() && left < REHEARSED {
                rehearse(at);
                silent();
            }
            if left < -2.0 {
                if year.is_some() && !greets() {
                    crate::kit_games::alert("Happy New Year, Sir.".into());
                }
                return;
            }
            std::thread::sleep(Duration::from_secs_f32((left - TICKED - 1.0).clamp(0.5, 30.0)));
        }
    });
}

// --------------------------------------------------------------------------------- the count ----

/// So many seconds before midnight he gets his voice ready for it.
pub(crate) const REHEARSED: f32 = 90.0;

/// The voice he counts with.
pub fn counts_with(says: impl Fn(&str) -> Option<Vec<f32>> + Send + Sync + 'static, silent: impl Fn() -> bool + Send + Sync + 'static) {
    let _ = VOICE.set(Voice { says: Box::new(says), silent: Box::new(silent) });
}

/// Whether he is to be silent, as it was asked last: the sound card's own thread has no time to ask.
static SILENT: AtomicBool = AtomicBool::new(true);

fn silent() -> bool {
    let silent = VOICE.get().is_none_or(|voice| (voice.silent)());
    SILENT.store(silent, Ordering::Release);
    silent
}

/// He gets ready to count down to `at`, once: the highest figure first, and none that would come too late.
pub(crate) fn rehearse(at: i64) {
    static READY: AtomicI64 = AtomicI64::new(0);
    const WORDS: [&str; 10] = ["One!", "Two!", "Three!", "Four!", "Five!", "Six!", "Seven!", "Eight!", "Nine!", "Ten!"];
    if READY.swap(at, Ordering::AcqRel) == at {
        return;
    }
    let _ = std::thread::Builder::new().name("jai-count".into()).spawn(move || {
        let Some(voice) = VOICE.get() else { return };
        for figure in (0..=10usize).rev() {
            let word = if figure > 0 { WORDS[figure - 1] } else if crate::party_guests::is_open() { "Happy New Year, everyone!" } else { "Happy New Year, Sir!" };
            let left = || (at - Utc::now().timestamp_millis()) as f32 / 1000.0 - figure as f32;
            let said = if left() < 0.8 { None } else { (voice.says)(word) }.filter(|_| left() > 0.0).unwrap_or_default();
            // (It begins on the stroke: without the breath before it.)
            let starts = said.iter().position(|s| s.abs() > 0.02).unwrap_or(0).saturating_sub(crate::tts::KOKORO_RATE as usize / 100);
            COUNT.write().unwrap_or_else(|e| e.into_inner())[figure] = said[starts..].to_vec();
        }
    });
}

/// Whether he greets the year himself, on the stroke.
pub(crate) fn greets() -> bool {
    !silent() && COUNT.read().is_ok_and(|count| !count[0].is_empty())
}

/// Piece `n` of the count as a sound for the TV, which asks in good time.
pub(crate) async fn piece(n: usize) -> Option<Vec<u8>> {
    for _ in 0..30 {
        if silent() {
            return None;
        }
        if let Some(said) = COUNT.read().ok()?.get(n).filter(|said| !said.is_empty()) {
            return Some(crate::tts::wav_i16(said, crate::tts::KOKORO_RATE));
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    None
}

/// What he says at `t`, where he has a word for that second.
fn counted(count: &[Vec<f32>; 11], t: f32) -> Option<f32> {
    let figure = if t < 0.0 { -t.floor() as usize } else { 0 };
    let said = count.get(figure).filter(|said| !said.is_empty())?;
    let at = (t + figure as f32) * crate::tts::KOKORO_RATE as f32;
    let of = |n: usize| said.get(n).copied().unwrap_or(0.0);
    let n = at as usize;
    (figure > 0 || n < said.len()).then(|| of(n) + (of(n + 1) - of(n)) * at.fract())
}

// ------------------------------------------------------------------------------- the sounds ----

/// Noise that turns `per_sec` times a second, the same at the same moment.
fn rumble(seed: u32, tau: f32, per_sec: f32) -> f32 {
    let at = tau * per_sec;
    let of = |k: f32| chance(seed, k as u32) * 2.0 - 1.0;
    of(at.floor()) + (of(at.floor() + 1.0) - of(at.floor())) * at.fract()
}

/// What one rocket sounds like `tau` seconds after its burst: a faint whistle before, the thump, and what crackles after.
fn sound(rocket: &Rocket, tau: f32) -> f32 {
    if tau < 0.0 {
        let up = tau + CLIMB;
        let whistles = rocket.n % 3 == 0 && up > 0.0 && tau < -0.12;
        return if whistles { (TAU * (1500.0 * up - 300.0 * up * up)).sin() * 0.022 * (up * 6.0).min(1.0) * (-tau * 5.0).min(1.0) } else { 0.0 };
    }
    let thump = (tau * 400.0).min(1.0) * (rumble(rocket.n, tau, 120.0) * (-3.6 * tau).exp() * 0.30 + rumble(rocket.n + 999, tau, 1100.0) * (-11.0 * tau).exp() * 0.16);
    let crackles = rocket.kind == Kind::Crackle && (0.8..2.0).contains(&tau) && chance(rocket.n, (tau * 170.0) as u32 + 7000) > 0.72;
    let crackle = if crackles { rumble(rocket.n + 5, tau, 9000.0) * (-(tau * 170.0).fract() * 7.0).exp() * 0.09 } else { 0.0 };
    (thump + crackle) * (0.5 + 0.5 * rocket.size)
}

/// Adds the count and the fireworks to `out`, as `tones::mix` adds its beeps; whether anything plays.
pub fn mix(out: &mut [f32], rate: u32, clear: bool) -> bool {
    /// The moment the samples have reached: the clock itself jitters from one call to the next.
    static REACHED: AtomicU64 = AtomicU64::new(0);
    let Some((clock, year)) = now().filter(|(t, _)| *t > -(TICKED as f64) - 3.0 && *t < SHOW as f64 + 4.0) else { return false };
    if clear {
        out.fill(0.0);
    }
    let reached = f64::from_bits(REACHED.load(Ordering::Relaxed));
    let from = if (reached - clock).abs() < 0.25 { reached } else { clock };
    let rate = rate.max(8_000) as f64;
    REACHED.store((from + out.len() as f64 / rate).to_bits(), Ordering::Relaxed);
    let mut heard = [rocket(0); 24];
    let mut many = 0;
    for rocket in rockets(from as f32).chain(rockets((from + out.len() as f64 / rate) as f32)) {
        if many < heard.len() && !heard[..many].iter().any(|there| there.n == rocket.n) && from as f32 - rocket.bursts < 2.2 {
            heard[many] = rocket;
            many += 1;
        }
    }
    let count = COUNT.try_read().ok().filter(|_| year.is_some() && !SILENT.load(Ordering::Acquire));
    for (i, s) in out.iter_mut().enumerate() {
        let t = (from + i as f64 / rate) as f32;
        let said = count.as_ref().and_then(|count| counted(count, t));
        *s += said.unwrap_or(0.0);
        // (Without his voice the seconds tick.)
        if said.is_none() && year.is_some() && (-TICKED..0.0).contains(&t) {
            let (second, tau) = (t.floor(), t - t.floor());
            let hz = if second >= -3.0 { 1174.7 } else { 880.0 };
            if tau < 0.09 {
                *s += (TAU * hz * tau).sin() * 0.22 * (tau * 300.0).min(1.0) * (1.0 - tau / 0.09);
            }
        }
        // (His greeting stands above the thunder.)
        *s += heard[..many].iter().map(|rocket| sound(rocket, t - rocket.bursts)).sum::<f32>() * if said.is_some() { 0.45 } else { 1.0 };
    }
    true
}

// ------------------------------------------------------------------------------- the orders ----

/// "Count down to New Year", "New Year's countdown", "show me fireworks", "stop the fireworks".
pub fn command(s: &str) -> Option<Value> {
    const LEAD: &str = r"^(?:(?:please|bitte) )?(?:(?:start|begin|show(?: me| us)?|open|give me|do|make|launch|light|let off|set off|put on|(?:let'?s )?(?:have|see)|i want(?: to see)?|starte?|zeige?(?: mir| uns)?|mache?|öffne) )?(?:(?:the|a|an|some|your|my|den|das|ein|einen|etwas) )?";
    const YEAR: &str = r"(?:(?:the |das |zum |zu |ins )?(?:new year'?s?(?: day)?|neujahr|neuen? jahr|jahreswechsel|turn of the year)|(?:the year )?(?P<year>20\d\d))";
    const ALOUD: &str = "(?: (?:out loud|aloud|loudly|laut|(?:for|with|mit|für) (?:us|me|everyone|everybody|uns|alle)))?";
    static COUNT: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(r"{LEAD}(?:count ?down (?:to|until|till|for|bis|zu|zum) {YEAR}|(?:new year'?s?(?: eve)?|neujahrs?|silvester)[ -]?count ?down|count ?down the last (?:\w+ )?seconds (?:of the (?:old )?year|(?:to|until|till|before) (?:midnight|(?:the )?new year))){ALOUD}$|^zähle? (?:die (?:zeit|stunden|sekunden) )?bis (?:neujahr|zum neuen jahr)(?: (?:runter|herunter))?{ALOUD}$"))
    });
    // ("Start the countdown", "count down the last ten seconds": on the year's last day there is but one.)
    static TODAY: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^(?:(?:please|bitte) )?(?:(?:(?:start(?: up)?|begin|launch|do|make|have|put(?: on| up)?|bring(?: up)?|give (?:me|us)|run|show(?: me| us)?|open|starte?|beginne?|mache?|zeige?(?: mir| uns)?|öffne) )?(?:the |our |a |den |einen )?count ?down(?: up| on| an| los)?(?: (?:to|until|till|bis) (?:midnight|mitternacht))?|put the count ?down on (?:my |the |this )?(?:screen|pc|monitor)|(?:show|display|put|zeige?)(?: me| us| mir| uns)? (?:how long (?:it is |its |we have |there is )?(?:left )?(?:until|till|to)|the (?:time|minutes) (?:left )?(?:until|till|to)|wie lange (?:es )?noch (?:ist )?bis|die zeit bis) (?:midnight|mitternacht)|count(?: ?down)? the last (?:\w+ )?seconds|zähle? die letzten (?:\w+ )?sekunden(?: bis (?:mitternacht|neujahr|zum neuen jahr))?(?: (?:runter|herunter))?)(?: now| jetzt)?{ALOUD}$")));
    static FIRE: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"{LEAD}(?:fireworks?(?: show| display)?|feuerwerk)$")));
    static END: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:stop|end|close|cancel|turn off|beende|stoppe?|schließe?|mach) (?:the |my |das |den )?(?:fireworks?(?: show)?|feuerwerk|(?:new year'?s?|neujahrs?|silvester)[ -]?count ?down)(?: aus| zu)?$"));
    let s = &s.trim().trim_end_matches(['?', '.', '!']).trim().replacen("count us down", "count down", 1);
    // (While it stands there "the countdown" is this one.)
    static THIS_ONE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:stop|close|end|cancel|hide|beende|stoppe?|schließe?) (?:the |den )?count ?down$"));
    if END.is_match(s) || is_open() && THIS_ONE.is_match(s) {
        return Some(json!({"action": "end_show"}));
    }
    if FIRE.is_match(s) {
        return Some(json!({"action": "fireworks"}));
    }
    if last_day(Local::now().date_naive()) && TODAY.is_match(s) {
        return Some(json!({"action": "new_year"}));
    }
    let c = COUNT.captures(s)?;
    let next = Local::now().year() + 1;
    c.name("year").is_none_or(|year| year.as_str().parse() == Ok(next)).then(|| json!({"action": "new_year"}))
}

/// "Will you count down tonight?", "When does the countdown start?": a question about it, on the year's last day.
pub fn asked(said: &str) -> Option<String> {
    static ASKED: LazyLock<Regex> = LazyLock::new(|| {
        re(r"(?i)^(?:(?:and|so|hey|jai|jay)[, ]+)*(?:(?:will|do|are) you (?:going to |gonna )?(?:count|counting)(?: us)? down(?: (?:with us|for us|aloud|out loud|tonight|at midnight))*|(?:when|what time) (?:does|do|will|is) (?:the |your |you )?count ?down(?: (?:start|begin|be|tonight))*|zählst du (?:heute (?:abend|nacht) )?(?:mit uns |für uns )?runter|wann (?:beginnt|startet|ist|kommt) der countdown)[?.! ]*$")
    });
    ASKED.is_match(said.trim()).then(|| if is_open() { "It is running, Sir. The last ten seconds I say aloud.".into() } else { "Whenever you like, Sir. Shall I start the countdown?".into() })
}

pub(crate) fn last_day(today: chrono::NaiveDate) -> bool {
    (today.month(), today.day()) == (12, 31)
}

pub fn run(args: &Value) -> Result<String, String> {
    match args["action"].as_str().unwrap_or("") {
        "end_show" => {
            let was = is_open();
            close();
            Ok(if was { say("Closed.", "Closed, Sir.") } else { say("Not open.", "It isn't open, Sir.") })
        }
        "fireworks" => {
            // (The first rockets climb before they burst.)
            open(Utc::now().timestamp_millis() + 1500, None);
            Ok(say("Fireworks.", "Enjoy, Sir."))
        }
        _ => {
            let year = Local::now().year() + 1;
            let at = Local.with_ymd_and_hms(year, 1, 1, 0, 0, 0).earliest().ok_or("The clock knows no such midnight, Sir.")?;
            open(at.timestamp_millis(), Some(year));
            let left = (at - Local::now()).num_seconds();
            // (Days and hours, or hours and minutes; the seconds are on the clock.)
            let (days, rest) = (left / 86_400, left % 86_400);
            let span = match days {
                0 => crate::reminders::spoken_duration((rest + 30) / 60 * 60),
                1 if rest < 3600 => "1 day".to_string(),
                _ if rest < 3600 => format!("{days} days"),
                _ => format!("{days} day{} and {}", if days == 1 { "" } else { "s" }, crate::reminders::spoken_duration(rest - rest % 3600)),
            };
            let line = if left < 60 { "Any moment now, Sir.".to_string() } else { format!("{span} to go, Sir.") };
            Ok(say(&line, &line))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn he_counts_on_the_stroke() {
        let mut count: [Vec<f32>; 11] = Default::default();
        count[3] = vec![0.5; 12_000];
        count[0] = vec![0.25; 24_000];
        let at = |t: f32| counted(&count, t);
        // Three for half a second, then nothing until the next, which he has no word for: it ticks.
        assert_eq!((at(-3.0), at(-2.6), at(-2.2), at(-1.9), at(-3.1)), (Some(0.5), Some(0.5), Some(0.0), None, None));
        // The greeting is over after a second, and before the ten there is nothing.
        assert_eq!((at(0.0), at(0.9), at(1.5), at(-10.5)), (Some(0.25), Some(0.25), None, None));
        // With nobody to ask he is silent, and it ticks.
        assert!(VOICE.get().is_some() || silent() && SILENT.load(Ordering::Acquire));
    }

    #[test]
    fn the_orders_are_read() {
        for said in ["count down to new year", "countdown to new years", "start the new years countdown", "show me the new year's countdown", "countdown bis neujahr", "silvester countdown", "start the new year's eve countdown", "count us down to the new year", "zähle bis neujahr runter", "count down to new year out loud", "count down the last ten seconds of the year", "count down the last 20 seconds to midnight with us"] {
            assert_eq!(command(said), Some(json!({"action": "new_year"})), "{said}");
        }
        assert_eq!(command(&format!("count down to {}", Local::now().year() + 1)), Some(json!({"action": "new_year"})));
        for said in ["show me fireworks", "fireworks", "let off some fireworks", "zeig mir ein feuerwerk", "start the fireworks"] {
            assert_eq!(command(said), Some(json!({"action": "fireworks"})), "{said}");
        }
        for said in ["show me the countdown", "zeig mir den countdown", "put the countdown on my screen", "start the countdown", "count down the last ten seconds", "begin the countdown now", "start the countdown to midnight", "count us down to midnight", "count the last ten seconds out loud", "zähl die letzten zehn sekunden bis mitternacht runter", "zähl die letzten zehn sekunden runter"] {
            assert_eq!(command(said).is_some(), last_day(Local::now().date_naive()), "{said}");
        }
        assert_eq!(command("stop the fireworks"), Some(json!({"action": "end_show"})));
        for said in ["put on some fireworks", "lets have some fireworks", "start the fireworks"] {
            assert_eq!(command(said), Some(json!({"action": "fireworks"})), "{said}");
        }
        for said in ["count down to new years eve", "count down to 2099", "play fireworks by katy perry", "when is new year", "buy fireworks", "count down from ten", "show me the new year photos"] {
            assert_eq!(command(said), None, "{said}");
        }
    }

    #[test]
    fn the_show_begins_on_the_second_and_never_grows_too_large() {
        let all: Vec<Rocket> = (0..SALVO + MIDDLE + FINALE).map(rocket).collect();
        assert_eq!(all[0].bursts, 0.0);
        assert!(all.iter().all(|r| r.bursts + r.life <= SHOW && (0.1..=0.9).contains(&r.x) && (0.5..=0.84).contains(&r.high)));
        let most = (0..860).map(|i| rockets(i as f32 / 10.0).count()).max().unwrap();
        assert!((20..=32).contains(&most), "{most} at once");
        // (No gap in the middle of the show.)
        assert!((0..780).all(|i| rockets(i as f32 / 10.0).next().is_some()));
    }

    #[test]
    fn a_burst_is_heard_loudest_at_its_beginning_and_never_clips() {
        let loud = |from: f32, to: f32| {
            let n = ((to - from) * 24_000.0) as usize;
            let at = |i: usize| from + i as f32 / 24_000.0;
            (0..n).map(|i| rockets(at(i)).map(|r| sound(&r, at(i) - r.bursts)).sum::<f32>()).fold((0.0f32, 0.0f32), |(peak, power), s| (peak.max(s.abs()), power + s * s / n as f32))
        };
        let ((peak, first), (_, later)) = (loud(0.0, 1.0), loud(1.2, 1.6));
        assert!(first > 4.0 * later, "{first} {later}");
        assert!(peak < 0.95 && loud(80.0, 81.0).0 < 0.95, "{peak}");
    }
}
