//! Whether Sir can hear him. A wireless headset that is switched off stays an output of the PC, since its receiver is still plugged in, and he
//! would speak into nothing (the owner, 2027-01-01: "when I turn off my headphones I can't hear him"). So he asks the headset itself, as he
//! does for its charge (`batteries::headset`), and while it is off he is heard from the screens' speakers, until it is on again. So he is
//! while it is on and lies on the table (`Laid`): his eyes tell where they watch, and else Sir does ("I can't hear you"). His own way
//! through Sir's mixer stays as it is: on Linux the speakers are linked to his stream beside it (`pipewire_graph::beside`), on Windows his
//! voice moves there and back.

use crate::config::ConfigStore;
use crate::crash_guard::lock;
use crate::ears::AudioControls;
use crate::kit::say;
use crate::pattern::{re, Regex};
use crate::room_camera::Reading;
use crate::tts::TtsController;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, OnceLock};
use std::time::Duration;

pub const TOOL: &str = "headset";

/// `JaiConfig::headset_off_speaker`: every screen and speaker with sound.
pub const ALL: &str = "all";
/// He stays with the headset, on or off.
pub const NOWHERE: &str = "off";

/// How often a headset that is there is asked; and how often he looks whether there is one.
const EVERY: Duration = Duration::from_secs(3);
const SELDOM: Duration = Duration::from_secs(30);

/// He is heard from the speakers right now, the headset being off or not on Sir's head.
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
    told: Option<Option<bool>>,
    doubted: Option<Option<bool>>,
}

impl Answers {
    /// Whether it is on, after one more answer (None: nobody answers for it, so there is none). On is believed at once and so is the first
    /// answer of all; anything else has to be said twice, since a lost word is no switch.
    fn hear(&mut self, on: Option<bool>) -> Option<bool> {
        if on == Some(true) || self.told.is_none_or(|before| before == on) || self.doubted == Some(on) {
            (self.told, self.doubted) = (Some(on), None);
        } else {
            self.doubted = Some(on);
        }
        self.told.flatten()
    }
}

/// A headset that is on: whether it is on Sir's head.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Laid {
    /// What Sir said of it himself: whether he has it on. It stands against what the eyes see.
    said: Option<bool>,
    /// He doesn't hear him, and since then the eyes have seen it lie. So they will see when he puts it on again.
    agreed: bool,
    /// What the eyes make of it: it is not on his head.
    seen: bool,
    /// They have seen it on his head. Before that their "no" is worth nothing: they may not know this headset when they see it.
    known: bool,
    /// They missed it on his head for as long as `MISSED`, and he had to tell. So only his hands count, until it was switched off.
    wrong: bool,
    /// So many looks in a row without it, and at how many that is believed; and so many that told nothing.
    #[serde(skip)]
    missed: u32,
    #[serde(skip)]
    enough: u32,
    #[serde(skip)]
    unsure: u32,
}

/// Looks without it (`EVERY`) until he believes that it is off Sir's head: right after Sir's hands were there, and else. (The light changes,
/// or Sir turns to another screen. Wrong, he would speak aloud while Sir wears it, perhaps at night.)
const TAKEN_OFF: u32 = 2;
const MISSED: u32 = 20;
/// Looks that tell nothing, Sir being there, until what the eyes saw before is worth no more: five minutes. He may have put it on in the dark.
const UNSURE: u32 = 100;

static LAID: LazyLock<Mutex<Laid>> = LazyLock::new(Default::default);
/// Who follows the headset: woken when Sir has said something of it.
static FOLLOWS: OnceLock<std::thread::Thread> = OnceLock::new();

impl Laid {
    /// It is not on Sir's head, or he doesn't hear him in it.
    fn so(&self) -> bool {
        self.said.map_or(self.seen, |worn| !worn)
    }

    /// One more look of the eyes: what they see, and whether his hands have just been at his head. None: he is not watching, and what he saw
    /// while he did is worth nothing any more.
    fn look(&mut self, eyes: Option<(Reading, bool)>) {
        let worn = eyes.as_ref().and_then(|(seen, _)| seen.wearing);
        // (Out of the room, all is as it was.)
        self.unsure = if worn.is_some() || eyes.as_ref().is_some_and(|(seen, _)| seen.present == Some(false)) { 0 } else { self.unsure + 1 };
        if eyes.is_none() || self.unsure >= UNSURE {
            (self.seen, self.missed) = (false, 0);
        }
        match worn {
            Some(true) => {
                self.known = true;
                if self.said != Some(false) || self.agreed {
                    (self.said, self.agreed, self.seen, self.missed) = (None, false, false, 0);
                }
            }
            Some(false) => {
                self.agreed |= self.said == Some(false);
                let hands = matches!(eyes, Some((_, true)));
                if self.missed == 0 || hands && self.enough == u32::MAX {
                    self.enough = match (hands, self.wrong) {
                        (true, _) => self.missed + TAKEN_OFF,
                        (_, true) => u32::MAX,
                        _ => MISSED,
                    };
                }
                self.missed += 1;
                self.seen |= self.known && self.missed >= self.enough;
            }
            None => {}
        }
    }

    /// Sir says whether he has it on.
    fn say(&mut self, worn: bool) {
        let wrong = self.wrong || worn && self.said.is_none() && self.seen && self.enough == MISSED;
        *self = Self { said: Some(worn), known: self.known, wrong, ..Self::default() };
    }

    /// It was switched off. Whoever switches it on again puts it on.
    fn off(&mut self) {
        *self = Self { known: self.known, ..Self::default() };
    }
}

/// Whether the headset is on and lies somewhere, after one more look at it. (`on`: what it answers. No answer is no switch.)
fn laid(on: Option<bool>) -> bool {
    let mut laid = lock(&LAID);
    match on {
        // (In a call he hears the others in it, and they would hear him from the speakers: then the eyes only tell that he wears it.)
        Some(true) => laid.look(crate::room_camera::headset().filter(|(seen, _)| seen.wearing == Some(true) || !crate::call_mode::in_call())),
        Some(false) => laid.off(),
        None => return false,
    }
    laid.so()
}

/// What of it goes on after a restart (`goes_on`).
pub fn stands() -> Option<Value> {
    Some(lock(&LAID).clone()).filter(|laid| laid.so() || laid.wrong).map(|laid| json!(laid))
}

pub fn take_up(was: Value) {
    if let Ok(laid) = serde_json::from_value(was) {
        *lock(&LAID) = laid;
    }
}

/// Follows the headset for as long as he runs.
pub fn watch(config: ConfigStore, tts: TtsController, controls: Arc<AudioControls>) {
    if crate::platform::hands_off() {
        return;
    }
    let follow = move || {
        let _ = FOLLOWS.set(std::thread::current());
        // (`there`: what was wanted as he went, and where he is.)
        let (mut answers, mut there, mut looks, mut streams) = (Answers::default(), None::<(String, Vec<String>)>, 0u32, 0u32);
        loop {
            let (wanted, loudness) = config.read(|c| (c.headset_off_speaker.clone(), c.headset_off_loudness_pct));
            let headset = (wanted != NOWHERE).then(crate::batteries::headset).flatten();
            let on = answers.hear(headset.as_ref().map(|(_, on)| *on));
            let laid = laid(on);
            let aside = laid || on == Some(false);
            // (Looked at often at first and whenever he opens his stream anew, since that has to be linked anew; else now and then: a screen is
            // plugged in, the sound server began again.)
            let opened = crate::tts::streams_opened();
            looks = if aside && opened == streams { looks.saturating_add(1) } else { 0 };
            streams = opened;
            if aside && (looks <= 5 || looks % 10 == 0 || there.as_ref().is_some_and(|(before, _)| *before != wanted)) {
                let name = headset.as_ref().map_or("", |(name, _)| name.as_str());
                match go(&tts, name, &wanted, there.as_ref().map_or(&[][..], |(_, from)| from)) {
                    Some(from) => {
                        if there.is_none() {
                            tracing::info!("[HEADSET] It is {}: he is heard from {}.", if laid { "on, but not on Sir's head" } else { "off" }, from.join(", "));
                            turned(&tts, &controls, loudness, true);
                        }
                        there = Some((wanted.clone(), from));
                    }
                    None if there.take().is_some() => back(&config, &tts, &controls),
                    None => {}
                }
            } else if !aside && there.take().is_some() {
                back(&config, &tts, &controls);
            }
            // (Nothing is asked while he is to stay with the headset.)
            std::thread::park_timeout(if headset.is_some() || there.is_some() || wanted == NOWHERE { EVERY } else { SELDOM });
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
    "description":"Where Sir hears him while his wireless headset is switched off: from all monitors and speakers, from one monitor by its name, or not at all ('speak over my monitors when my headset is off'). On Windows one speaker at a time. Right now: Sir can't hear him, has taken his headset off or has it on again.",
    "parameters":{"type":"object","properties":{
        "speaker":{"type":"string","description":"'all', 'off', or the name of the monitor or speaker"},
        "hears":{"type":"boolean","description":"false: Sir can't hear him. true: he hears him again"},
        "worn":{"type":"boolean","description":"false: Sir has taken his headset off, speak over his monitors now. true: he has it on again"}
    }}}})
}

/// What Sir says of right now: "I can't hear you", "I took my headset off", "speak over my monitors", "I have my headset on again".
fn of_now(s: &str) -> Option<Value> {
    const IT: &str = r"(?:headsets?|headphones?|kopfhörer)";
    const MY: &str = r"(?:my|the|mein|das|meine|meinen|die|den)";
    const LEAD: &str = r"(?:(?:hallo|hello|hey|hi|so|ok|okay|yes|yeah|ja|but|aber|sorry|now|jetzt|um|uh|äh|ähm|bro|dude|digga|alter) )*";
    const NOW: &str = r"(?: (?:at all|any ?more|right now|now|again|yet|instead|too|as well|only|alone|please|(?:from|over|up|down) here|from now on|real quick|for a (?:sec|second|moment|minute|bit|while)|sir|wieder|jetzt|bitte|kurz|mal|hier))*";
    const GRAD: &str = r"(?: (?:gerade|grad|jetzt|eben|immer noch|überhaupt|gar|leider|wieder|schon|kurz|mal))*";
    const REALLY: &str = r"(?:(?:still|really|even|literally|actually|honestly) )?";
    const GUT: &str = r"(?: (?:jetzt|wieder|gut|besser|klar|super|perfekt|laut und deutlich))*";
    static UNHEARD: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(
            r"^{LEAD}(?:(?:why )?(?:i |we )?{REALLY}(?:cant|cannot|can not|dont|do not) (?:i |we )?{REALLY}hear (?:you|your (?:voice|answers?)|a word(?: (?:from you|of it|you say|youre saying))?|anything (?:from you|you say|youre saying)|what youre saying|what you(?: are)? say(?:ing)?)|i hear nothing (?:from|of) you|(?:ich |warum )?höre? (?:ich )?dich{GRAD} (?:nicht|null)(?: mehr)?|(?:ich |warum )?kann (?:ich )?dich{GRAD} nicht(?: mehr)? hören|(?:ich )?höre? (?:gar )?(?:nichts|nix) (?:mehr )?von dir){NOW}$"
        ))
    });
    // ("I can hear you now": nothing is to be done. It went to the language model, which took it for an order.)
    static HEARD_AGAIN: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(
            r"^{LEAD}(?:(?:i|we) (?:can )?(?:now )?hear you(?: (?:just )?(?:now|again|fine|well|better|good|clearly|perfectly|loud and clear))*|(?:ich )?(?:höre?(?: ich)? dich{GUT}|kann(?: ich)? dich{GUT} hören)){NOW}$"
        ))
    });
    static OFF: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(
            r"^{LEAD}(?:(?:i(?: just| have| have just)? (?:took|taken)|ive (?:just )?taken|i(?:m| am)(?: just)? taking) (?:off {MY} {IT}|{MY} {IT} off)|(?:i have|i got|i have got|ive got) {MY} {IT} off|i(?:m| am) (?:not wearing|without) (?:{MY}|a|any) {IT}|i (?:dont|do not) (?:have {MY} {IT}(?: on)?|wear {MY} {IT})|i (?:havent|have not) got {MY} {IT} on|{MY} {IT} (?:is not|isnt|are not|arent) on(?: my head)?|(?:ich )?(?:hab|habe)(?: ich)?{GRAD} (?:{MY} {IT}{GRAD} (?:nicht(?: mehr)? (?:auf|an)|abgesetzt|abgenommen|abgelegt|ausgezogen)|kein(?:en|e)? {IT}{GRAD} (?:auf|an))|(?:ich )?(?:nehme?|setze?)(?: ich)?{GRAD} {MY} {IT}{GRAD} ab|(?:ich )?trage{GRAD} (?:{MY} {IT}{GRAD} nicht(?: mehr)?|kein(?:en|e)? {IT})){NOW}$"
        ))
    });
    static ON: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(
            r"^{LEAD}(?:(?:i have|ive got|i got|i have got|i put|ive put|i have put) {MY} {IT} (?:back )?on(?: my head)?|(?:i put on|ive put on|im wearing|i am wearing) {MY} {IT}|{MY} {IT}(?: is| are)? on(?: my head)?|(?:{MY} )?{IT}(?: is| are)? back on(?: my head)?|(?:ich )?(?:hab|habe)(?: ich)?{GRAD} {MY} {IT}{GRAD} (?:auf|an|drauf|aufgesetzt)|(?:ich )?trage(?: ich)?{GRAD} {MY} {IT}|(?:{MY} )?{IT} (?:ist|sind){GRAD} (?:auf|an|drauf)){NOW}$"
        ))
    });
    static SPEAK: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(
            r"^{LEAD}(?:(?:you can |du kannst )?(?:(?:speak|talk|answer|reply)(?: (?:to me|again|only|now))* (?:over|through|on|from|via|out of|into|in|at)|(?:sprich|sprech|rede|red)(?: (?:mit mir|wieder|jetzt|bitte|nur|ab jetzt))* (?:übers?|aufs?|aus|durchs?|in)) (?P<place>.+?){NOW}|(?:du kannst )?(?:(?:mit mir|wieder|jetzt|nur|ab jetzt) )*(?:übers?|aufs?|aus|durchs?) (?P<ort>.+?){NOW} (?:sprechen|reden))$"
        ))
    });
    static ITSELF: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^(?:(?:{MY}|your) )?{IT}$")));
    // (2027-01-01: "I want to hear you from my headset" was taken for "from every monitor" by the model.)
    static HOME: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(
            r"^{LEAD}(?:(?:i (?:just |only )?(?:want|wanna|would like|need|like|prefer)(?: to)?|let me|can i|could i) (?:only |just )?hear (?:you|your voice)(?: (?:only|just|again))*|(?:only|just) (?:speak|talk|answer|play|be heard)(?: to me)?|(?:go|come) back|stay) (?:over|through|on|from|via|in|into|with|to) (?:only )?{MY} {IT}{NOW}$|^{LEAD}(?:ich (?:will|möchte|würde) dich(?: gerne?| nur| wieder)* (?:über|auf|aus|in) {MY} {IT}(?: wieder)? hören|(?:sprich|rede) nur(?: noch| wieder)* (?:über|auf|in) {MY} {IT}){NOW}$"
        ))
    });
    if UNHEARD.is_match(s) || HEARD_AGAIN.is_match(s) {
        return Some(json!({ "hears": HEARD_AGAIN.is_match(s) }));
    }
    let worn = if OFF.is_match(s) {
        false
    } else if ON.is_match(s) || HOME.is_match(s) {
        true
    } else {
        let c = SPEAK.captures(s)?;
        let place = c.name("place").or(c.name("ort"))?.as_str();
        if !ITSELF.is_match(place) && !EVERY_ONE.is_match(place) {
            return None;
        }
        ITSELF.is_match(place)
    };
    Some(json!({ "worn": worn }))
}

/// "My monitors", "the speakers", "alle Bildschirme": wherever there is sound.
static EVERY_ONE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:(?:all|both|the|my|your|of|alle|beide|die|den|meine?n?|meinem) )*(?:(?:monitors?|screens?|bildschirm|pc|computer) ?)?(?:monitors?|screens?|displays?|speakers?|loudspeakers?|monitore?n?|bildschirme?n?|lautsprechern?|boxen)$")
});

/// "Speak over my monitors when my headset is off", "wenn mein Headset aus ist, sprich über die Lautsprecher", "stay quiet when my headphones
/// are off". (`s`: small letters, no punctuation.)
pub fn command(s: &str) -> Option<Value> {
    const OFF: &str = r"(?:when(?:ever)?|while|if|once|as long as) (?:(?:my |the |your )?(?:headsets?|headphones?)(?: is| are)? (?:turned |switched )?(?:off|dead|empty|not on(?: my head)?)|i (?:turn|switch|take) (?:off (?:my |the )?(?:headset|headphones)|(?:my |the )?(?:headset|headphones) off)|i(?:m not wearing| dont wear) (?:my |the |a )?(?:headset|headphones))";
    const AUS: &str = r"(?:wenn|solange|falls|sobald) (?:(?:mein|das|meine|die) (?:headset|kopfhörer) (?:aus|leer|ausgeschaltet|nicht auf) (?:ist|sind)|ich (?:mein|das|meine|die) (?:headset|kopfhörer) (?:ausschalte|ausmache|abnehme|absetze|ablege|nicht (?:trage|aufhabe|auf habe))|ich kein headset (?:trage|aufhabe|auf habe))";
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
    if SILENT.is_match(s) {
        return Some(json!({ "speaker": NOWHERE }));
    }
    let Some(c) = WHERE.captures(s) else { return of_now(s) };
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

/// Sir says whether he has it on. Whether he is heard there by now: his answer has to reach him already.
async fn told(ctx: &crate::tools::ToolContext, worn: bool) -> bool {
    if stays(ctx) {
        return false;
    }
    lock(&LAID).say(worn);
    if let Some(follows) = FOLLOWS.get() {
        follows.unpark();
    }
    for _ in 0..40 {
        if aside() != worn {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    false
}

/// "I can't hear you": what silences him ends. Or he speaks into a headset that lies somewhere, or too low.
async fn unheard(ctx: &crate::tools::ToolContext) -> Result<String, String> {
    let was = aside();
    let found = crate::audio_mixer::tool(&json!({ "action": "no_sound", "app": "jai" })).await.ok().filter(|line| line.starts_with("Found it"));
    let line = if ctx.modality.voice_muted() {
        ctx.modality.set_voice_muted(false);
        "I was told to be silent, Sir. I speak again."
    } else if let Some(found) = &found {
        found
    } else if !crate::tts::voice_exclusive() && is_on().await == Some(true) && told(ctx, false).await && !was {
        HEARD
    } else {
        Box::pin(ctx.execute("media_and_volume_control", &json!({ "action": "jai_louder" }))).await;
        "Is this better, Sir?"
    };
    Ok(say(line, line))
}

const HEARD: &str = if cfg!(windows) { "You hear me from your speakers now, Sir." } else { "You hear me from your monitors as well now, Sir." };

async fn is_on() -> Option<bool> {
    if crate::platform::in_test_session() {
        return None;
    }
    // (Once more where no answer came: it may have been busy.)
    tokio::task::spawn_blocking(|| crate::batteries::headset().or_else(crate::batteries::headset)).await.ok().flatten().map(|(_, on)| on)
}

/// He is to stay with the headset, whatever becomes of it.
fn stays(ctx: &crate::tools::ToolContext) -> bool {
    ctx.config.read(|c| c.headset_off_speaker == NOWHERE)
}

/// "I took my headset off", "speak over my monitors", "I have my headset on again".
async fn wears(ctx: &crate::tools::ToolContext, worn: bool) -> Result<String, String> {
    // (From the TV he comes home for it.)
    let home = !worn && crate::tv::go_home(ctx, false).await;
    let (was, on) = (aside(), is_on().await);
    let line = match (worn, on) {
        (true, Some(false)) => return crate::batteries::run(&json!({ "device": "headset" })).await,
        (true, _) => {
            told(ctx, true).await;
            if was { "Very good, Sir. I speak into your headset alone again." } else { "Very good, Sir." }
        }
        (false, Some(_)) if stays(ctx) => "You told me to stay with your headset, Sir. Shall I speak over your monitors when your headset is off?",
        // (What he says is kept though the eyes have seen it already: it outlasts them.)
        (false, Some(true)) if told(ctx, false).await && !was => HEARD,
        (false, Some(_)) if was || on == Some(false) => "You hear me from your speakers, Sir.",
        (false, _) if home => "I'm back at the PC, Sir.",
        (false, _) => "I don't speak into a wireless headset, Sir, so I stay where I am.",
    };
    Ok(say(line, line))
}

pub async fn run(ctx: &crate::tools::ToolContext, args: &Value) -> Result<String, String> {
    match args["hears"].as_bool() {
        Some(false) => return unheard(ctx).await,
        Some(true) => return Ok(say("Very good, Sir.", "Very good, Sir.")),
        None => {}
    }
    if let Some(worn) = args["worn"].as_bool() {
        return wears(ctx, worn).await;
    }
    let asked = args["speaker"].as_str().ok_or("From which speaker, Sir?")?.trim();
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
    Ok(say(&line, &line))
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
        assert_eq!(after(&[off, off]), [off, off], "off from the start: his first words are heard");
        assert_eq!(after(&[on, off, on, off, off, on]), [on, on, on, on, off, on], "one lost word is no switch");
        assert_eq!(after(&[on, nobody, on, nobody, nobody]), [on, on, on, on, nobody], "nor for one that lies on the table");
        assert_eq!(after(&[off, nobody, off, nobody, nobody]), [off, off, off, off, nobody], "the receiver is pulled out");
        assert_eq!(after(&[nobody, nobody, off, off]), [nobody, nobody, nobody, off]);
    }

    #[test]
    fn a_headset_on_the_table_is_told_from_one_on_his_head() {
        // What the eyes see, and whether his hands have just been at his head.
        let sees = |present, wearing, hands| Some((Reading { present, wearing, ..Reading::default() }, hands));
        let (worn, bare, taken) = (sees(Some(true), Some(true), false), sees(Some(true), Some(false), false), sees(Some(true), Some(false), true));
        let (unsure, dark, out) = (sees(Some(true), None, false), sees(None, None, false), sees(Some(false), None, false));
        let look = |laid: &mut Laid, eyes: Option<(Reading, bool)>, times: u32| {
            (0..times).for_each(|_| laid.look(eyes));
            laid.so()
        };
        let known = || Laid { known: true, ..Laid::default() };
        // He takes it off, and puts it on again.
        let mut laid = Laid::default();
        assert_eq!([(worn, 3), (taken, 1), (taken, 1), (bare, 50), (worn, 1)].map(|(eyes, times)| look(&mut laid, eyes, times)), [false, false, true, true, false]);
        // Missed for a while without a hand of his: the light changed, he turned to another screen. (And he scratches his head meanwhile.)
        assert_eq!([(bare, MISSED - 2), (taken, 1), (worn, 1), (bare, MISSED - 1)].map(|(eyes, times)| look(&mut laid, eyes, times)), [false; 4]);
        assert!(look(&mut laid, bare, 1), "a minute without it");
        // Eyes that never saw it on his head say nothing by not seeing it.
        assert!(!look(&mut Laid::default(), taken, 1000));
        // He goes out without it, for hours. In the dark what was seen is worth no more after a while, and nothing once he watches no longer.
        let mut laid = known();
        assert_eq!([(taken, 2), (out, 5000), (dark, UNSURE - 1), (unsure, 1)].map(|(eyes, times)| look(&mut laid, eyes, times)), [true, true, true, false]);
        assert!(look(&mut laid, taken, 2) && !look(&mut laid, None, 1));
        // "I can't hear you" stands though the eyes see it on his head; once they saw it off and on again it is over.
        let mut laid = known();
        laid.say(false);
        assert_eq!([(worn, 50), (None, 1), (bare, 1), (None, 5000), (worn, 1)].map(|(eyes, times)| look(&mut laid, eyes, times)), [true, true, true, true, false]);
        // Without eyes it stands until he says so or switches it off.
        laid.say(false);
        assert!(look(&mut laid, None, 5000));
        laid.say(true);
        assert!(!look(&mut laid, None, 1));
        laid.say(false);
        laid.off();
        assert_eq!(laid, known());
        // "I have it on again" said right after he put it on, before the eyes saw that: they go on watching.
        assert!(look(&mut laid, taken, 2));
        laid.say(true);
        assert_eq!([(bare, 1000), (worn, 1), (taken, 2)].map(|(eyes, times)| look(&mut laid, eyes, times)), [false, false, true]);
        // They missed it on his head for a minute, and he had to tell: from now on his hands alone count, until it was off.
        let mut laid = known();
        assert!(look(&mut laid, bare, MISSED));
        laid.say(true);
        assert_eq!([(worn, 1), (bare, 5000), (worn, 1), (taken, 2)].map(|(eyes, times)| look(&mut laid, eyes, times)), [false, false, false, true]);
        // (Also where they missed it for long before.)
        assert_eq!([(worn, 1), (bare, 5000), (taken, 1), (bare, 1)].map(|(eyes, times)| look(&mut laid, eyes, times)), [false, false, false, true]);
        laid.off();
        assert!(look(&mut laid, bare, MISSED));
        // A restart in between changes nothing.
        let mut again: Laid = serde_json::from_value(json!(laid)).unwrap();
        assert!(again.so() && !look(&mut again, worn, 1));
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
            ("speak over my monitors when i take my headset off", ALL),
            ("wenn ich mein headset nicht aufhabe sprich über die monitore", ALL),
        ] {
            assert_eq!(command(said), Some(json!({ "speaker": speaker })), "{said}");
        }
        for other in [
            "pause the music when my headset is off",
            "pause the music when i take my headset off",
            "is my headset off",
            "is my headset on",
            "turn my headset off",
            "speak louder",
            "when my headset is off turn off the lights",
            "play music when my headset is off",
            "switch off the lights when my headset is off",
            "speak german when my headset is off",
            "i can hear you talking to somebody",
            "can you hear me",
            "ich kann dich nicht mehr leiden",
            "i cant hear the music",
            "i cant hear you over the music",
            "i can barely hear you",
            "i didnt hear you",
            "i dont want to hear you",
            "i dont have a headset",
            "my headset is on the desk",
            "take my headset off the list",
            "speak on my behalf",
            "talk to me on my phone",
            "speak over the tv",
            "talk on discord",
            "ich verstehe dich nicht",
            "ich höre dich kaum",
        ] {
            assert_eq!(command(other), None, "{other}");
        }
        let speakers = ["XY27", "Muster-Q-100", "MM2400"].map(String::from);
        assert_eq!(named(&speakers, "mm2400").as_deref(), Some("MM2400"));
        assert_eq!(named(&speakers, "muster q 100").as_deref(), Some("Muster-Q-100"));
        assert_eq!(named(&speakers, "kitchen radio"), None);
        assert_eq!((named(&speakers, ""), named(&["—".to_string()], "mm2400")), (None, None));
    }

    #[test]
    fn what_sir_says_of_right_now_is_read() {
        for said in ["i cant hear you", "i cant hear you right now", "why cant i hear you", "i still cant hear you", "i dont hear you any more", "i cant hear what youre saying", "i cant hear a word you say", "i hear nothing from you", "ich höre dich nicht", "ich hör dich nicht mehr", "ich kann dich gerade nicht hören", "warum höre ich dich nicht", "warum kann ich dich nicht hören", "ich höre nichts von dir"] {
            assert_eq!(command(said), Some(json!({ "hears": false })), "{said}");
        }
        for said in ["i can hear you", "yes i can hear you now", "now i can hear you again", "i hear you loud and clear", "ich höre dich", "jetzt höre ich dich wieder", "ja ich kann dich gut hören"] {
            assert_eq!(command(said), Some(json!({ "hears": true })), "{said}");
        }
        for (said, worn) in [
            ("i want to hear you from my headset", true),
            ("i want to hear you from my headset again", true),
            ("only speak through my headset", true),
            ("come back to my headset", true),
            ("ich will dich wieder über mein headset hören", true),
            ("sprich nur noch über mein headset", true),
            ("i took my headset off", false),
            ("ive just taken off my headphones", false),
            ("im not wearing my headset", false),
            ("i dont have my headset on right now", false),
            ("my headset isnt on my head", false),
            ("speak over my monitors", false),
            ("talk to me through the speakers instead", false),
            ("speak over the monitors too please", false),
            ("ich habe mein headset nicht auf", false),
            ("ich hab mein headset gerade abgesetzt", false),
            ("ich trage gerade kein headset", false),
            ("sprich über die monitore", false),
            ("über meine monitore sprechen", false),
            ("rede wieder über die lautsprecher", false),
            ("i have my headset on again", true),
            ("ive got my headphones back on", true),
            ("i put my headset on", true),
            ("im wearing my headset again", true),
            ("my headset is on again", true),
            ("speak over my headset again", true),
            ("speak only through my headset", true),
            ("ich hab mein headset wieder auf", true),
            ("ich trage mein headset wieder", true),
            ("sprich wieder über mein headset", true),
        ] {
            assert_eq!(command(said), Some(json!({ "worn": worn })), "{said}");
        }
    }

    #[test]
    fn a_yes_to_his_question_is_the_order_in_it() {
        let asked = "You told me to stay with your headset, Sir. Shall I speak over your monitors when your headset is off?";
        assert_eq!(crate::intents::offered_action(asked), Some((TOOL, json!({ "speaker": ALL }))));
    }

    #[test]
    fn a_headset_is_known_among_the_outputs() {
        assert!(is_it("Kopfhörer (2- G733 Gaming Headset)", "Logitech G733 Gaming Headset"));
        assert!(!is_it("MM2400 (NVIDIA High Definition Audio)", "Logitech G733 Gaming Headset"));
        assert!(!is_it("MM2400 (NVIDIA High Definition Audio)", ""));
    }
}
