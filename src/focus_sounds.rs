//! Focus sounds (2026-12-03): rain, ocean waves and white, pink or brown noise, made here from
//! a random generator and a few filters, and played on his own output beside his voice (`tts`
//! mixes them in). They fade in and out, play an hour unless Sir says how long, step back while
//! he speaks, and "stop" ends them as it ends the music (`music::stop_all_active_media`).

use crate::pattern::Regex;
use serde_json::{json, Value};
use std::f32::consts::TAU;
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub const TOOL: &str = "focus_sounds";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Rain,
    Waves,
    White,
    Pink,
    Brown,
}

impl Kind {
    fn id(self) -> &'static str {
        match self {
            Kind::Rain => "rain",
            Kind::Waves => "waves",
            Kind::White => "white",
            Kind::Pink => "pink",
            Kind::Brown => "brown",
        }
    }

    fn named(word: &str) -> Option<Self> {
        [Kind::Rain, Kind::Waves, Kind::White, Kind::Pink, Kind::Brown].into_iter().find(|k| k.id() == word)
    }

    fn said(self) -> &'static str {
        match self {
            Kind::Rain => "rain sounds",
            Kind::Waves => "ocean waves",
            Kind::White => "white noise",
            Kind::Pink => "pink noise",
            Kind::Brown => "brown noise",
        }
    }
}

/// The sound being made, and where its loudness stands.
struct Bed {
    kind: Kind,
    noise: Noise,
    /// Where it is now: it glides in at the start, out at the end, down under his voice.
    gain: f32,
    /// How loud Sir wants it (0.05-1): "quieter", "louder".
    level: f32,
    until: Instant,
    stopping: bool,
}

static BED: Mutex<Option<Bed>> = Mutex::new(None);

/// How loud a bed starts, and the factor "quieter" and "louder" move it by.
const START_LEVEL: f32 = 0.35;
const STEP: f32 = 1.4;
/// Under his voice a bed falls to this share of its level.
const UNDER_VOICE: f32 = 0.4;
/// An hour, unless Sir says how long.
const LENGTH: Duration = Duration::from_secs(3600);

fn bed() -> MutexGuard<'static, Option<Bed>> {
    BED.lock().unwrap_or_else(|e| e.into_inner())
}

/// Starts `kind` for `length` (a bed already playing turns into it at its own loudness).
pub fn start(kind: Kind, length: Duration) {
    let mut slot = bed();
    let (gain, level) = slot.as_ref().filter(|b| !b.stopping).map_or((0.0, START_LEVEL), |b| (b.gain, b.level));
    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.subsec_nanos()) ^ 0x9E37_79B9;
    *slot = Some(Bed { kind, noise: Noise::new(seed), gain, level, until: Instant::now() + length, stopping: false });
    crate::tts::wake_speaker();
}

/// Fades the bed out; whether one was playing.
pub fn stop() -> bool {
    stop_if(None)
}

fn stop_if(kind: Option<&str>) -> bool {
    bed().as_mut().filter(|b| !b.stopping && kind.is_none_or(|k| b.kind.id() == k)).map(|b| b.stopping = true).is_some()
}

/// "Quieter" / "louder": the level the bed glides to now. None: nothing plays.
fn step(louder: bool) -> Option<f32> {
    let mut slot = bed();
    let b = slot.as_mut().filter(|b| !b.stopping)?;
    b.level = if louder { b.level * STEP } else { b.level / STEP }.clamp(0.05, 1.0);
    Some(b.level)
}

/// What plays and for how much longer.
pub fn playing() -> Option<(Kind, Duration)> {
    let now = Instant::now();
    bed().as_ref().filter(|b| !b.stopping && b.until > now).map(|b| (b.kind, b.until - now))
}

/// For his next start (`goes_on`).
pub fn stands() -> Option<Value> {
    bed().as_ref().filter(|b| !b.stopping && b.until > Instant::now()).map(|b| json!({ "kind": b.kind.id(), "level": b.level, "until": crate::goes_on::clock::of(b.until) }))
}

pub fn take_up(was: Value) {
    let left = was["until"].as_i64().and_then(|until| crate::goes_on::clock::at(until).checked_duration_since(Instant::now()));
    if let Some((kind, left)) = was["kind"].as_str().and_then(Kind::named).zip(left) {
        start(kind, left);
        if let Some((b, level)) = bed().as_mut().zip(was["level"].as_f64()) {
            b.level = level as f32;
        }
    }
}

/// The bed's sound for his output: `out` (mono, at `rate`) is written over; false, and nothing
/// written, while none plays. `voice`: his voice is playing now. Called from the output's own
/// callback: a bed busy elsewhere this instant is skipped, never waited for.
pub fn fill(out: &mut [f32], rate: u32, voice: bool) -> bool {
    let Ok(mut slot) = BED.try_lock() else { return false };
    let Some(b) = slot.as_mut() else { return false };
    let rate = rate.max(8_000) as f32;
    let over = b.stopping || Instant::now() >= b.until;
    let target = if over { 0.0 } else if voice { b.level * UNDER_VOICE } else { b.level };
    // In and out over a few seconds; under his voice within a moment.
    let k = 1.0 - (-1.0 / (rate * if voice && !over { 0.12 } else { 0.5 })).exp();
    for s in out.iter_mut() {
        b.gain += (target - b.gain) * k;
        *s = b.noise.next(b.kind, rate) * b.gain;
    }
    if over && b.gain < 1e-4 {
        *slot = None;
    }
    true
}

/// White noise from a small random generator (xorshift), and the few filters that make each
/// kind of it.
struct Noise {
    seed: u32,
    pink: [f32; 7],
    brown: f32,
    low: f32,
    drop: f32,
    /// Seconds into the wave that is rolling in, and how long it takes.
    wave_at: f32,
    wave_len: f32,
}

impl Noise {
    fn new(seed: u32) -> Self {
        Self { seed: seed | 1, pink: [0.0; 7], brown: 0.0, low: 0.0, drop: 0.0, wave_at: 0.0, wave_len: 10.0 }
    }

    /// -1 … 1, every value as likely.
    fn white(&mut self) -> f32 {
        let mut x = self.seed;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.seed = x;
        x as f32 / u32::MAX as f32 * 2.0 - 1.0
    }

    /// 0 … 1.
    fn chance(&mut self) -> f32 {
        (self.white() + 1.0) * 0.5
    }

    /// Paul Kellet's filter: 3 dB less every octave up.
    fn pink(&mut self) -> f32 {
        let w = self.white();
        let b = &mut self.pink;
        b[0] = 0.99886 * b[0] + w * 0.055_517_9;
        b[1] = 0.99332 * b[1] + w * 0.075_075_9;
        b[2] = 0.96900 * b[2] + w * 0.153_852;
        b[3] = 0.86650 * b[3] + w * 0.310_485_6;
        b[4] = 0.55000 * b[4] + w * 0.532_952_2;
        b[5] = -0.7616 * b[5] - w * 0.016_898;
        let out = b[0] + b[1] + b[2] + b[3] + b[4] + b[5] + b[6] + w * 0.5362;
        b[6] = w * 0.115_926;
        out * 0.11
    }

    /// 6 dB less every octave up: a running sum that leaks.
    fn brown(&mut self) -> f32 {
        self.brown = (self.brown + 0.02 * self.white()) / 1.02;
        self.brown * 3.5
    }

    fn next(&mut self, kind: Kind, rate: f32) -> f32 {
        match kind {
            Kind::White => self.white() * 0.5,
            Kind::Pink => self.pink() * 1.5,
            Kind::Brown => self.brown(),
            Kind::Rain => {
                // The hiss of rain: pink noise without its rumble, quietly …
                let p = self.pink();
                self.low += (p - self.low) * (TAU * 500.0 / rate).min(1.0);
                let hiss = (p - self.low) * 0.7;
                // … and drops standing out of it, some forty a second, each its own size and a few
                // milliseconds long.
                if self.chance() < 40.0 / rate {
                    let size = self.chance();
                    self.drop = self.drop.max(0.2 + 0.8 * size * size * size);
                }
                let tick = self.white() * self.drop;
                self.drop *= 1.0 - 1.0 / (rate * 0.0025);
                hiss + tick * 1.1
            }
            Kind::Waves => {
                // The sea: a wave every eight to twelve seconds, swelling and falling back, its
                // crest brighter.
                self.wave_at += 1.0 / rate;
                if self.wave_at >= self.wave_len {
                    self.wave_at = 0.0;
                    self.wave_len = 8.0 + 4.0 * self.chance();
                }
                let swell = (0.5 - 0.5 * (TAU * self.wave_at / self.wave_len).cos()).powf(1.5);
                let surf = self.pink() * swell;
                (self.brown() * 0.8 + surf * 0.9) * (0.3 + 0.7 * swell)
            }
        }
    }
}

/// "An hour", "30 minutes", "2 hours".
fn span(length: Duration) -> String {
    match (length.as_secs() + 30) / 60 {
        1 => "a minute".to_string(),
        60 => "an hour".to_string(),
        m if m % 60 == 0 => format!("{} hours", m / 60),
        m => format!("{m} minutes"),
    }
}

/// Carries out an order of the focus sounds.
pub fn run(args: &Value) -> Result<String, String> {
    let action = args["action"].as_str().unwrap_or("play");
    let quiet = || "No sounds of mine are playing, Sir.".to_string();
    match action {
        "play" => {
            let kind = args["kind"].as_str().and_then(Kind::named).ok_or("focus_sounds needs kind: rain, waves, white, pink or brown.")?;
            let length = args["minutes"].as_f64().filter(|m| *m > 0.0).map_or(LENGTH, |m| Duration::from_secs_f64(m.min(24.0 * 60.0) * 60.0));
            start(kind, length);
            let (said, how_long) = (kind.said(), span(length));
            Ok(crate::kit::say(format!("{} for {how_long}, fading in.", capital(said)), format!("{}, Sir, for {how_long}.", capital(said))))
        }
        "stop" => if stop_if(args["kind"].as_str()) { Ok(crate::kit::say("The sounds fade out.", "")) } else { Err("That sound isn't playing, Sir.".into()) },
        "quieter" | "louder" => match step(action == "louder") {
            Some(level) => Ok(crate::kit::say(format!("The sounds {action}: {:.0} %.", level * 100.0), "")),
            None => Err(quiet()),
        },
        other => Err(format!("focus_sounds has no action '{other}' (play, stop, quieter, louder).")),
    }
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// The kind a phrase names: "rain sounds", "ocean waves", "white noise", "Regengeräusche".
fn kind_in(words: &str) -> Option<Kind> {
    let w = words.trim();
    Some(if w.starts_with("rain") || w.starts_with("reign") || w.starts_with("rein") || w.starts_with("regen") {
        Kind::Rain
    } else if w.starts_with("ocean") || w.starts_with("sea") || w.starts_with("wave") || w.starts_with("surf") || w.starts_with("meer") || w.starts_with("welle") {
        Kind::Waves
    } else if w.starts_with("white") || w.starts_with("weiß") || w.starts_with("weiss") {
        Kind::White
    } else if w.starts_with("pink") || w.starts_with("rosa") {
        Kind::Pink
    } else if w.starts_with("brown") || w.starts_with("braun") {
        Kind::Brown
    } else {
        return None;
    })
}

/// Whisper sometimes turns "can stop" into "can't stop". Never discard
/// the negation or look up the weather on this ambiguous voice follow-up.
pub fn check_heard_stop(text: &str) -> Option<String> {
    let (kind, _) = playing()?;
    match (kind, crate::intents::normalize_phrase(text).as_str()) {
        (Kind::Rain, "the rain cant stop" | "the rain cannot stop") |
        (Kind::Waves, "the ocean cant stop" | "the ocean cannot stop") => {}
        _ => return None,
    }
    let question = format!("Did you want me to stop the {}, Sir?", kind.said());
    crate::ask_first::hold(text, TOOL, &json!({"action":"stop","kind":kind.id()}), &question);
    Some(question)
}

/// "Play rain sounds", "brown noise for an hour", "spiel Regengeräusche"; "stop the rain",
/// "the sounds quieter". `s`: the fast path's normalised phrase. "The sounds" alone is the
/// bed's only while one plays (otherwise it is the mixer's, or the universal stop's).
pub fn command(s: &str) -> Option<Value> {
    if matches!(s, "im done focusing" | "my focus session is over" | "the rain can stop" | "the ocean can stop" | "konzentrationszeit vorbei" | "ich bin fertig mit lernen") {
        let (kind, _) = playing()?;
        if (s == "the rain can stop" && kind != Kind::Rain) || (s == "the ocean can stop" && kind != Kind::Waves) {
            return None;
        }
        return Some(json!({"action":"stop"}));
    }
    parse(s).filter(|(_, any_sound)| !any_sound || playing().is_some()).map(|(call, _)| call)
}

/// The call a phrase asks for, and whether it names no kind ("the sounds").
fn parse(s: &str) -> Option<(Value, bool)> {
    // What is played: a kind with its noun ("rain" alone may be a song).
    const SOUND: &str = r"(?:the\s+)?(?:sounds?\s+of\s+(?:the\s+)?(?:rain|ocean|sea|waves)|(?:rain|rainfall|reign|rein|ocean|sea|wave|surf)\s*(?:sounds?|noises?|waves?)|ocean\s+waves?|(?:white|pink|brown|brownian)\s+(?:noises?|nose)|regen\s*geräusche?|regen\s*rauschen|meeres\s*rauschen|meeres\s*geräusche|wellen\s*rauschen|wellen\s*geräusche|meeres\s*wellen|(?:weißes|weisses|rosa|rosanes|braunes)\s+rauschen)";
    static PLAY: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(&format!(r"^(?:(?:play|start|put\s+on|turn\s+on|give\s+me|i\s+want|i\s+need|spiel|spiele|starte|mach|mache)\s+(?:me\s+|mir\s+)?(?:some\s+|a\s+bit\s+of\s+|etwas\s+|ein\s+bisschen\s+)?)?({SOUND})(?:\s+(?:ab|an))?(?:\s+((?:for|für|fuer)\s+.+))?$")).expect("focus sounds pattern")
    });
    if let Some(c) = PLAY.captures(s) {
        let kind = kind_in(c[1].trim_start_matches("the ").trim_start_matches("sounds of the ").trim_start_matches("sound of the ").trim_start_matches("sounds of ").trim_start_matches("sound of "))?;
        let mut call = json!({ "action": "play", "kind": kind.id() });
        if let Some(how_long) = c.get(2) {
            call["minutes"] = json!(crate::listening_lock::duration_in(how_long.as_str())?.as_secs_f64() / 60.0);
        }
        return Some((call, false));
    }
    const NAMED: &str = r"(?:rain|rain\s+sounds|ocean|ocean\s+waves|ocean\s+sounds|waves|wave\s+sounds|sea|white\s+noise|pink\s+noise|brown\s+noise|regen|regengeräusche|meeresrauschen|wellen|rauschen)";
    static STOP: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(&format!(r"^(?:stop|end|turn\s+off|switch\s+off|kill)\s+(?:the\s+|my\s+|those\s+|these\s+)?(?:(focus\s+sounds|background\s+sounds|sounds|noises)|{NAMED})$|^(?:the\s+)?(?:(sounds)|{NAMED})\s+off$|^(?:stopp|stoppe|beende|beend)\s+(?:die\s+|das\s+|den\s+)?(?:(geräusche)|{NAMED})$|^(?:mach|mache|schalt|schalte)\s+(?:die\s+|das\s+|den\s+)?(?:(geräusche)|{NAMED})\s+aus$")).expect("focus sounds stop pattern")
    });
    if let Some(c) = STOP.captures(s) {
        return Some((json!({ "action": "stop" }), c.iter().skip(1).flatten().next().is_some()));
    }
    static LEVEL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(&format!(r"^(?:make\s+|turn\s+)?(?:the\s+)?(?:(sounds)|{NAMED})\s+(?:a\s+(?:bit|little)\s+)?(quieter|softer|lower|down|louder|up)$|^turn\s+(?:the\s+)?(?:(sounds)|{NAMED})\s+(down|up)$|^(?:mach|mache|stell|stelle)?\s*(?:die\s+|den\s+|das\s+)?(?:(geräusche)|{NAMED})\s+(?:etwas\s+)?(leiser|lauter)$")).expect("focus sounds level pattern")
    });
    let c = LEVEL.captures(s)?;
    let any_sound = [1, 3, 5].iter().any(|&i| c.get(i).is_some());
    let way = [2, 4, 6].iter().find_map(|&i| c.get(i))?.as_str();
    let louder = matches!(way, "louder" | "up" | "lauter");
    Some((json!({ "action": if louder { "louder" } else { "quieter" } }), any_sound))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The one bed: a test that plays one has it to itself.
    static ONE_BED: Mutex<()> = Mutex::new(());

    /// Sir's words for them, in English and German and as Whisper mishears them; "the sounds"
    /// alone only while one plays; a song called "Rain" stays a song.
    #[test]
    fn focus_sounds_are_asked_for_in_his_words() {
        let call = |s: &str| parse(&crate::intents::normalize_phrase(s)).map(|(call, any)| (call["action"].as_str().unwrap_or("").to_string(), call["kind"].as_str().unwrap_or("").to_string(), call["minutes"].as_f64(), any));
        let play = |kind: &str, minutes: Option<f64>| Some(("play".to_string(), kind.to_string(), minutes, false));
        for (said, wanted) in [
            ("Play rain sounds", play("rain", None)),
            ("play the sound of rain", play("rain", None)),
            ("Play reign sounds.", play("rain", None)),
            ("brown noise for an hour", play("brown", Some(60.0))),
            ("Play brown nose for 30 minutes", play("brown", Some(30.0))),
            ("play ocean waves", play("waves", None)),
            ("Can you play some white noise?", play("white", None)),
            ("pink noise", play("pink", None)),
            ("Spiel Regengeräusche", play("rain", None)),
            ("spiel Meeresrauschen für zwei Stunden", play("waves", Some(120.0))),
            ("Mach weißes Rauschen an", play("white", None)),
            ("Stop the rain sounds", Some(("stop".into(), String::new(), None, false))),
            ("stop the sounds", Some(("stop".into(), String::new(), None, true))),
            ("Mach den Regen aus", Some(("stop".into(), String::new(), None, false))),
            ("The sounds quieter", Some(("quieter".into(), String::new(), None, true))),
            ("make the rain a bit louder", Some(("louder".into(), String::new(), None, false))),
            ("Regen leiser", Some(("quieter".into(), String::new(), None, false))),
        ] {
            assert_eq!(call(said), wanted, "{said}");
        }
        for not_mine in ["play Rain by the Beatles", "play rain", "will it rain tomorrow", "turn off the sound", "what is brown noise", "play waves"] {
            assert_eq!(call(not_mine), None, "{not_mine}");
        }
        let _one = ONE_BED.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(command("stop the sounds"), None, "\"the sounds\" alone is the bed's only while one plays");
        start(Kind::Rain, Duration::from_secs(60));
        assert_eq!(command("stop the sounds"), Some(json!({ "action": "stop" })));
        assert!(stop());
        *bed() = None;
    }

    /// Each kind sounds as it should: none silent or clipping, brown darker than white, rain
    /// with drops standing out of its hiss, the sea rising and falling over seconds.
    #[test]
    fn every_kind_of_focus_sound_is_made_as_it_should() {
        const RATE: f32 = 48_000.0;
        let make = |kind: Kind, seconds: f32| {
            let mut noise = Noise::new(12345);
            (0..(RATE * seconds) as usize).map(|_| noise.next(kind, RATE)).collect::<Vec<f32>>()
        };
        let rms = |x: &[f32]| (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt();
        // How much of it moves from one sample to the next: the brightness.
        let bright = |x: &[f32]| x.windows(2).map(|w| (w[1] - w[0]).abs()).sum::<f32>() / x.len() as f32 / rms(x);
        for kind in [Kind::Rain, Kind::Waves, Kind::White, Kind::Pink, Kind::Brown] {
            let x = make(kind, 2.0);
            let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(x.iter().all(|v| v.is_finite()) && (0.04..0.45).contains(&rms(&x)) && peak < 1.6, "{kind:?}: rms {:.3}, peak {peak:.2}", rms(&x));
        }
        assert!(bright(&make(Kind::Brown, 1.0)) < 0.3 * bright(&make(Kind::White, 1.0)), "brown noise is darker than white");
        // (Sharp drops in a hiss: more of its loudness in rare peaks than plain noise has.)
        let peaky = |x: &[f32]| x.iter().map(|v| v.powi(4)).sum::<f32>() / x.len() as f32 / rms(x).powi(4);
        let (rain, pink) = (peaky(&make(Kind::Rain, 2.0)), peaky(&make(Kind::Pink, 2.0)));
        assert!(rain > pink + 0.4, "drops stand out of the rain's hiss: {rain:.2} against plain noise's {pink:.2}");
        let sea = make(Kind::Waves, 24.0);
        let seconds: Vec<f32> = sea.chunks(RATE as usize / 2).map(rms).collect();
        let (low, high) = seconds.iter().fold((f32::MAX, 0.0f32), |(l, h), v| (l.min(*v), h.max(*v)));
        assert!(high > 2.5 * low, "the sea swells and falls back: {low:.3} … {high:.3}");
    }

    #[test]
    fn a_relative_volume_change_stays_with_the_sound_he_just_started() {
        let _dock = crate::hud_dock::test_lock();
        let _one = ONE_BED.lock().unwrap_or_else(|e| e.into_inner());
        start(Kind::Rain, Duration::from_secs(60));
        crate::just_did::note(TOOL, &json!({"action":"play", "kind":"rain"}));
        for (said, action) in [
            ("That's too loud.", "quieter"), ("Make it a little quieter", "quieter"), ("Make that a bit softer", "quieter"),
            ("Mach es lauter!", "louder"), ("Mach das ein bisschen leiser", "quieter"), ("Fade it out", "stop"),
        ] {
            assert_eq!(crate::just_did::follow_up(said), Some((TOOL, json!({"action":action}))));
        }
        assert_eq!(crate::just_did::follow_up("Make the music quieter"), None);
        assert_eq!(crate::just_did::follow_up("Make the game a little quieter"), None);
        assert_eq!(crate::just_did::follow_up("No louder"), None);
        assert_eq!(crate::just_did::follow_up("Don't make it a bit louder"), None);
        assert_eq!(command("the rain can stop"), Some(json!({"action":"stop"})));
        assert_eq!(command("the ocean can stop"), None);
        assert_eq!(command("im done focusing"), Some(json!({"action":"stop"})));
        stop();
        assert_eq!(command("im done focusing"), None);
        assert_eq!(crate::just_did::follow_up("Make it quieter"), None);
        *bed() = None;
    }

    #[test]
    fn a_misheard_stop_waits_for_a_yes_about_that_sound_only() {
        use crate::ask_first::{self, Answer};
        let _one = ONE_BED.lock().unwrap_or_else(|e| e.into_inner());
        *bed() = None;
        assert!(check_heard_stop("the rain can't stop").is_none());
        start(Kind::Rain, Duration::from_secs(60));
        for other in ["the rain can stop", "don't stop the rain", "the ocean can't stop", "when will the rain stop?", "the rain can't stop me"] {
            assert!(check_heard_stop(other).is_none());
        }
        assert!(check_heard_stop("The rain can't stop.").unwrap().contains("rain sounds"));
        assert_eq!(ask_first::answer("no"), Some(Answer::No));
        assert_eq!(playing().unwrap().0, Kind::Rain);
        check_heard_stop("The rain can’t stop.").unwrap();
        let Some(Answer::Yes(held)) = ask_first::answer("yes") else { panic!("no stop offer") };
        assert_eq!(held.tool, TOOL);
        start(Kind::Waves, Duration::from_secs(60));
        assert!(run(&held.args).is_err());
        assert_eq!(playing().unwrap().0, Kind::Waves);
        check_heard_stop("the ocean cannot stop").unwrap();
        let Some(Answer::Yes(held)) = ask_first::answer("ja") else { panic!("no ocean offer") };
        assert!(run(&held.args).is_ok());
        assert!(playing().is_none());
        *bed() = None;
    }

    /// A bed fades in, steps back under his voice, follows "quieter" and "louder", and fades out
    /// to nothing when stopped (and is gone then).
    #[test]
    fn a_focus_sound_fades_in_ducks_and_fades_out() {
        let _one = ONE_BED.lock().unwrap_or_else(|e| e.into_inner());
        let mut block = vec![0.0f32; 480];
        let loudness = |block: &[f32]| block.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        start(Kind::Pink, Duration::from_secs(60));
        assert!(fill(&mut block, 48_000, false));
        let first = loudness(&block);
        for _ in 0..300 {
            fill(&mut block, 48_000, false);
        }
        let full = bed().as_ref().map(|b| b.gain).unwrap_or(0.0);
        assert!(first < 0.05 && (full - START_LEVEL).abs() < 0.01, "fades in: {first:.3} at first, gain {full:.3} after 3 s");
        for _ in 0..100 {
            fill(&mut block, 48_000, true);
        }
        let under = bed().as_ref().map(|b| b.gain).unwrap_or(0.0);
        assert!((under - START_LEVEL * UNDER_VOICE).abs() < 0.01, "steps back under his voice: {under:.3}");
        assert!(step(false).is_some_and(|l| l < START_LEVEL) && step(true).is_some_and(|l| (l - START_LEVEL).abs() < 1e-4));
        assert!(matches!(playing(), Some((Kind::Pink, left)) if left > Duration::from_secs(50)));
        assert!(stop() && !stop(), "stopped once");
        assert!(playing().is_none());
        for _ in 0..1000 {
            if !fill(&mut block, 48_000, false) {
                break;
            }
        }
        assert!(bed().is_none(), "faded out to nothing, and gone");
        assert!(!fill(&mut block, 48_000, false) && step(true).is_none());
    }

    /// Without the model, before the music and the mixer; a song, the mute and the universal
    /// stop keep their roads.
    #[test]
    fn focus_sound_orders_take_their_road() {
        let _dock = crate::hud_dock::test_lock();
        let road = |said: &str| crate::phrasings::route(&crate::wake::canon(said)).map(|(tool, args)| (tool, args["action"].as_str().unwrap_or("").to_string(), args["kind"].as_str().unwrap_or("").to_string()));
        let feature = crate::changes::EXPLANATIONS.iter().find(|e| e.id == "focus_sounds").expect("explained");
        for said in feature.say.iter().copied().chain(["Play rain sounds", "Jay, play the sound of rain.", "Can you play some white noise?", "Mach weißes Rauschen an"]) {
            assert_eq!(road(said).map(|(tool, action, kind)| (tool, action, kind_in(&kind).is_some())), Some((TOOL.to_string(), "play".to_string(), true)), "{said}");
        }
        assert_eq!(road("Stop the rain sounds"), Some((TOOL.to_string(), "stop".to_string(), String::new())));
        for other in ["Play Rain by the Beatles", "Play Back in Black", "turn off the sound", "Mute", "Stop", "Pause", "Louder", "Turn it down"] {
            assert!(!road(other).is_some_and(|(tool, ..)| tool == TOOL), "{other}");
        }
    }
}
