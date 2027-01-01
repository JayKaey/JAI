//! Whether Sir can hear him. A wireless headset that is switched off stays an output of the PC, since its receiver is still plugged in, and he
//! would speak into nothing (the owner, 2027-01-01: "when I turn off my headphones I can't hear him"). So he asks the headset itself, as he
//! does for its charge (`batteries::headset`), and while it is off he is heard from the screens' speakers, until it is on again. His own way
//! through Sir's mixer stays as it is: on Linux the speakers are linked to his stream beside it (`pipewire_graph::beside`), on Windows his
//! voice moves there and back. A headset that is on and lies on the table counts as worn.

use crate::config::ConfigStore;
use crate::ears::AudioControls;
use crate::pattern::{re, Regex};
use crate::tts::TtsController;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

pub const TOOL: &str = "headset";

/// `JaiConfig::headset_off_speaker`: every screen and speaker with sound.
pub const ALL: &str = "all";
/// He stays with the headset, on or off.
pub const NOWHERE: &str = "off";

/// How often a headset that is there is asked; and how often he looks whether there is one.
const EVERY: Duration = Duration::from_secs(3);
const SELDOM: Duration = Duration::from_secs(30);

/// He is heard from the speakers right now, the headset being off.
static ASIDE: AtomicBool = AtomicBool::new(false);

pub fn aside() -> bool {
    ASIDE.load(Ordering::Acquire)
}

/// His loudness is kept where it was set: over the speakers he has one of his own.
pub fn keep_loudness(config: &ConfigStore, pct: u8) {
    config.update(|c| *if aside() { &mut c.headset_off_loudness_pct } else { &mut c.loudness_pct } = pct.min(200));
}

/// What the headset's answers come to.
#[derive(Default)]
struct Answers {
    off: Option<bool>,
    doubt: bool,
}

impl Answers {
    /// Whether it is off, after one more answer (None: nobody answers for it, so there is none). On is believed at once and so is the first
    /// answer of all; anything else has to be said twice, since a lost word is no switch.
    fn hear(&mut self, on: Option<bool>) -> bool {
        let off = on == Some(false);
        self.doubt = match self.off {
            Some(before) if before != off && on != Some(true) && !self.doubt => true,
            _ => {
                self.off = Some(off);
                false
            }
        };
        self.off == Some(true)
    }
}

/// Follows the headset for as long as he runs.
pub fn watch(config: ConfigStore, tts: TtsController, controls: Arc<AudioControls>) {
    if crate::platform::hands_off() {
        return;
    }
    let follow = move || {
        // (`there`: what was wanted as he went, and where he is.)
        let (mut answers, mut there, mut looks, mut streams) = (Answers::default(), None::<(String, Vec<String>)>, 0u32, 0u32);
        loop {
            let (wanted, loudness) = config.read(|c| (c.headset_off_speaker.clone(), c.headset_off_loudness_pct));
            let headset = (wanted != NOWHERE).then(crate::batteries::headset).flatten();
            let off = answers.hear(headset.as_ref().map(|(_, on)| *on));
            // (Looked at often at first and whenever he opens his stream anew, since that has to be linked anew; else now and then: a screen is
            // plugged in, the sound server began again.)
            let opened = crate::tts::streams_opened();
            looks = if off && opened == streams { looks.saturating_add(1) } else { 0 };
            streams = opened;
            if off && (looks <= 5 || looks % 10 == 0 || there.as_ref().is_some_and(|(before, _)| *before != wanted)) {
                let name = headset.as_ref().map_or("", |(name, _)| name.as_str());
                match go(&tts, name, &wanted, there.as_ref().map_or(&[][..], |(_, from)| from)) {
                    Some(from) => {
                        if there.is_none() {
                            tracing::info!("[HEADSET] It is off: he is heard from {} until it is on again.", from.join(", "));
                            turned(&tts, &controls, loudness, true);
                        }
                        there = Some((wanted.clone(), from));
                    }
                    None if there.take().is_some() => back(&config, &tts, &controls),
                    None => {}
                }
            } else if !off && there.take().is_some() {
                back(&config, &tts, &controls);
            }
            // (Nothing is asked while he is to stay with the headset.)
            std::thread::sleep(if headset.is_some() || there.is_some() || wanted == NOWHERE { EVERY } else { SELDOM });
        }
    };
    if let Err(e) = std::thread::Builder::new().name("jai-headset".into()).spawn(follow) {
        tracing::warn!("[HEADSET] Nobody follows it: {e}");
    }
}

/// His loudness there; and how much of himself the microphone hears is not known yet.
fn turned(tts: &TtsController, controls: &AudioControls, loudness: u8, aside: bool) {
    ASIDE.store(aside, Ordering::Release);
    tts.set_volume(loudness);
    controls.forget_echo();
}

fn back(config: &ConfigStore, tts: &TtsController, controls: &AudioControls) {
    #[cfg(target_os = "linux")]
    crate::pipewire_graph::beside_no_more();
    #[cfg(not(target_os = "linux"))]
    tts.set_output_device(config.read(|c| c.preferred_speaker.clone()));
    turned(tts, controls, config.read(|c| c.loudness_pct), false);
    tracing::info!("[HEADSET] He speaks on it alone again.");
}

/// Lets him be heard from `wanted`, and says from where he is. None: his voice doesn't go to the headset `name`, or there is nothing else.
/// (`at`: where he was put before.)
#[cfg(target_os = "linux")]
fn go(tts: &TtsController, _name: &str, wanted: &str, _at: &[String]) -> Option<Vec<String>> {
    crate::pipewire_graph::beside(wanted, tts.requested_device().as_deref())
}

/// (Windows gives a stream one output: the one Sir chose, else the first that is no headset.)
#[cfg(not(target_os = "linux"))]
fn go(tts: &TtsController, name: &str, wanted: &str, at: &[String]) -> Option<Vec<String>> {
    use cpal::traits::{DeviceTrait as _, HostTrait as _};
    let speakers = speakers();
    let speaker = speakers.iter().find(|s| *s == wanted).or(speakers.first())?;
    let now = tts.requested_device().or_else(|| cpal::default_host().default_output_device()?.name().ok())?;
    // (He goes from the headset or from where he was put. Elsewhere he stands by Sir's own choice.)
    if !is_it(&now, name) && !at.contains(&now) {
        return None;
    }
    if now != *speaker {
        tts.set_output_device(Some(speaker.clone()));
    }
    Some(vec![speaker.clone()])
}

/// Whether the output `output` is the headset `name` ("Logitech G733 Gaming Headset").
#[cfg(any(not(target_os = "linux"), test))]
fn is_it(output: &str, name: &str) -> bool {
    let name = name.to_lowercase();
    let name = name.trim_start_matches("logitech ").trim();
    !name.is_empty() && output.to_lowercase().contains(name)
}

/// What he could be heard from instead, as Sir knows it: a screen by its own name.
pub fn speakers() -> Vec<String> {
    #[cfg(target_os = "linux")]
    return crate::pipewire_graph::speakers();
    #[cfg(not(target_os = "linux"))]
    crate::tts::list_output_devices()
        .into_iter()
        .filter(|output| !["headset", "headphone", "kopfhörer", "ohrhörer", "virtual", "digital output", "digitale ausgabe"].iter().any(|no| output.to_lowercase().contains(no)))
        .collect()
}

pub fn definition() -> Value {
    json!({"type":"function","function":{"name":TOOL,
    "description":"Where Sir hears him while his wireless headset is switched off: from all monitors and speakers, from one monitor by its name, or not at all ('speak over my monitors when my headset is off'). On Windows one speaker at a time.",
    "parameters":{"type":"object","properties":{
        "speaker":{"type":"string","description":"'all', 'off', or the name of the monitor or speaker"}
    },"required":["speaker"]}}})
}

/// "Speak over my monitors when my headset is off", "wenn mein Headset aus ist, sprich über die Lautsprecher", "stay quiet when my headphones
/// are off". (`s`: small letters, no punctuation.)
pub fn command(s: &str) -> Option<Value> {
    const OFF: &str = r"(?:when(?:ever)?|while|if|once|as long as) (?:(?:my |the )?(?:headsets?|headphones?)(?: is| are)? (?:turned |switched )?(?:off|dead|empty)|i (?:turn|switch) (?:off (?:my |the )?(?:headset|headphones)|(?:my |the )?(?:headset|headphones) off))";
    const AUS: &str = r"(?:wenn|solange|falls|sobald) (?:(?:mein|das|meine|die) (?:headset|kopfhörer) (?:aus|leer|ausgeschaltet) (?:ist|sind)|ich (?:mein|das|meine|die) (?:headset|kopfhörer) (?:ausschalte|ausmache))";
    // ("Play music when my headset is off" is no such order.)
    const SPEAK: &str = r"(?:always )?(?:(?:speak|talk|switch|play|go|be heard)(?: to me)? (?:over|through|on|from|via|to|out of)|use)";
    const SPRICH: &str = r"(?:(?:sprich|rede|sprech)(?: mit mir)? (?:über|auf|aus|durch)|nimm|benutz\w*|nutz\w*)";
    static WHERE: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(
            r"^(?:{SPEAK} (?P<a>.+?) {OFF}|{OFF} (?:then |please )?{SPEAK} (?P<b>.+?)|{SPRICH} (?P<c>.+?) {AUS}|{AUS} (?:dann |bitte )?{SPRICH} (?P<d>.+?))$"
        ))
    });
    static SILENT: LazyLock<Regex> = LazyLock::new(|| {
        const QUIET: &str = r"(?:stay|be|keep) (?:silent|quiet)|(?:dont|do not|never) (?:speak|talk)(?: to me)?(?: over| through| on| from)?(?: (?:my |the )?(?:monitors?|speakers?|screens?))?";
        const STILL: &str = r"(?:sei|bleib) (?:still|leise|stumm)|sprich nicht(?: über (?:die |meine )?(?:monitore?|bildschirme?|lautsprecher))?";
        re(&format!(r"^(?:(?:{QUIET}) {OFF}|{OFF} (?:{QUIET})|(?:{STILL}) {AUS}|{AUS} (?:{STILL}))$"))
    });
    static EVERY_ONE: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:(?:all|both|the|my|of|alle|beide|die|den|meine?n?|meinem) )*(?:(?:monitors?|screens?|bildschirm|pc|computer) ?)?(?:monitors?|screens?|displays?|speakers?|loudspeakers?|monitore?n?|bildschirme?n?|lautsprechern?|boxen)$")
    });
    if SILENT.is_match(s) {
        return Some(json!({ "speaker": NOWHERE }));
    }
    let c = WHERE.captures(s)?;
    let place = ["a", "b", "c", "d"].iter().find_map(|group| c.name(group))?.as_str();
    let article = ["the ", "my ", "den ", "die ", "das ", "meinen ", "meine ", "mein "].iter().find_map(|article| place.strip_prefix(article)).unwrap_or(place);
    Some(json!({ "speaker": if EVERY_ONE.is_match(place) { ALL } else { article } }))
}

/// The one of `speakers` Sir means by `name`.
fn named(speakers: &[String], name: &str) -> Option<String> {
    let plain = |text: &str| text.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let name = plain(name);
    let is_it = |speaker: String| !name.is_empty() && !speaker.is_empty() && (speaker.contains(&name) || name.contains(&speaker));
    speakers.iter().find(|speaker| is_it(plain(speaker))).cloned()
}

pub async fn run(ctx: &crate::tools::ToolContext, args: &Value) -> Result<String, String> {
    let asked = args["speaker"].as_str().unwrap_or(ALL).trim();
    let speaker = if [ALL, NOWHERE].contains(&asked) {
        asked.to_string()
    } else {
        let speakers = if crate::platform::in_test_session() { Vec::new() } else { tokio::task::spawn_blocking(speakers).await.map_err(|e| e.to_string())? };
        match named(&speakers, asked) {
            Some(speaker) => speaker,
            None if speakers.is_empty() => return Err("I find no speaker here besides your headset, Sir.".into()),
            None => return Err(format!("I find no speaker called {asked}, Sir. There is {}.", crate::briefing::join_and(&speakers))),
        }
    };
    ctx.config.update(|c| c.headset_off_speaker = speaker.clone());
    let line = match speaker.as_str() {
        ALL if cfg!(windows) => "Very good, Sir. While your headset is off, you hear me from your speakers.".to_string(),
        ALL => "Very good, Sir. While your headset is off, you hear me from every monitor and speaker.".to_string(),
        NOWHERE => "Very good, Sir. I stay with your headset, on or off.".to_string(),
        name => format!("Very good, Sir. While your headset is off, you hear me from {name}."),
    };
    Ok(crate::kit::say(&line, &line))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_has_to_be_said_twice_and_on_is_believed_at_once() {
        let after = |said: &[Option<bool>]| {
            let mut answers = Answers::default();
            said.iter().map(|on| answers.hear(*on)).collect::<Vec<_>>()
        };
        let (on, off, nobody) = (Some(true), Some(false), None);
        assert_eq!(after(&[off, off]), [true, true], "off from the start: his first words are heard");
        assert_eq!(after(&[on, off, on, off, off, on]), [false, false, false, false, true, false], "one lost word is no switch");
        assert_eq!(after(&[off, nobody, off, nobody, nobody]), [true, true, true, true, false], "the receiver is pulled out");
        assert_eq!(after(&[nobody, nobody, off, off]), [false, false, false, true]);
    }

    #[test]
    fn where_he_speaks_without_the_headset_is_said_in_his_own_words() {
        for (said, speaker) in [
            ("speak over my monitors when my headset is off", ALL),
            ("when my headset is off speak over my monitor speakers", ALL),
            ("talk to me through the speakers whenever my headphones are turned off", ALL),
            ("when i turn my headphones off speak over my monitors", ALL),
            ("wenn ich mein headset ausschalte sprich über die lautsprecher", ALL),
            ("speak through the speakers when my headsets off", ALL),
            ("use the mm2400 when my headset is off", "mm2400"),
            ("talk to me over the monitors speakers when my headset is off", ALL),
            ("sprich über die monitorlautsprecher wenn mein headset aus ist", ALL),
            ("wenn mein headset aus ist sprich über die monitore", ALL),
            ("sprich über den mm2400 wenn mein headset aus ist", "mm2400"),
            ("stay quiet when my headset is off", NOWHERE),
            ("dont speak over my monitors when my headset is off", NOWHERE),
            ("wenn mein headset aus ist sei still", NOWHERE),
        ] {
            assert_eq!(command(said), Some(json!({ "speaker": speaker })), "{said}");
        }
        for other in ["pause the music when my headset is off", "is my headset off", "turn my headset off", "speak louder", "when my headset is off turn off the lights", "speak over my monitors", "play music when my headset is off", "switch off the lights when my headset is off", "speak german when my headset is off"] {
            assert_eq!(command(other), None, "{other}");
        }
        let speakers = ["XY27", "Muster-Q-100", "MM2400"].map(String::from);
        assert_eq!(named(&speakers, "mm2400").as_deref(), Some("MM2400"));
        assert_eq!(named(&speakers, "muster q 100").as_deref(), Some("Muster-Q-100"));
        assert_eq!(named(&speakers, "kitchen radio"), None);
        assert_eq!((named(&speakers, ""), named(&["—".to_string()], "mm2400")), (None, None));
    }

    #[test]
    fn a_headset_is_known_among_the_outputs() {
        assert!(is_it("Kopfhörer (2- G733 Gaming Headset)", "Logitech G733 Gaming Headset"));
        assert!(!is_it("MM2400 (NVIDIA High Definition Audio)", "Logitech G733 Gaming Headset"));
        assert!(!is_it("MM2400 (NVIDIA High Definition Audio)", ""));
    }
}
