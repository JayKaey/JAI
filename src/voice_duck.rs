//! "Turn the music down while I talk", "make the music quieter when someone talks in Discord":
//! the music's own level sinks while a voice is heard and rises again once it has been quiet for
//! a moment. Sir's voice is what the microphone's detector calls speech (`app.rs`), his friends'
//! is what is heard of the call (`discord_bridge.rs`).

use crate::audio_mixer as mixer;
use crate::pattern::{re, Regex};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering::Relaxed};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

/// Whose voice counts, as bits.
pub const SIR: u8 = 1;
pub const FRIENDS: u8 = 2;
/// What is left of its level where he named none.
const LEFT: f32 = 0.35;
/// So long it is quiet before the music rises (a breath is no end), and so long a voice may last
/// before its detector must have missed the end of it.
const QUIET_MS: u64 = 1_200;
const LONGEST_MS: u64 = 45_000;
const STORE: &str = "voice_duck";

static WHO: AtomicU8 = AtomicU8::new(0);
/// The level it sinks to in percent; 0: `LEFT` of its own.
static TO: AtomicU8 = AtomicU8::new(0);
static TALKS: AtomicU8 = AtomicU8::new(0);
static HEARD: AtomicU64 = AtomicU64::new(0);
static DOWN: AtomicBool = AtomicBool::new(false);

fn now() -> u64 {
    static SINCE: LazyLock<Instant> = LazyLock::new(Instant::now);
    SINCE.elapsed().as_millis() as u64
}

/// Whether the music is to be down: someone talks, or has only just stopped.
fn talking(who: u8, talks: u8, since: u64) -> bool {
    who != 0 && since < if talks & who == 0 { QUIET_MS } else { LONGEST_MS }
}

/// Someone begins to talk (`on`), or has stopped.
pub fn voice(who: u8, on: bool, rt: &tokio::runtime::Handle) {
    if WHO.load(Relaxed) & who == 0 || crate::platform::hands_off() {
        return;
    }
    if on {
        TALKS.fetch_or(who, Relaxed);
    } else {
        TALKS.fetch_and(!who, Relaxed);
    }
    HEARD.store(now(), Relaxed);
    if on && !DOWN.swap(true, Relaxed) {
        rt.spawn(async {
            duck().await;
            DOWN.store(false, Relaxed);
        });
    }
}

/// The music goes down, waits for quiet and comes back.
async fn duck() {
    let Some((app, before)) = mixer::musics_level().await else { return };
    let low = match TO.load(Relaxed) {
        0 => before * LEFT,
        to => (f32::from(to) / 100.0).min(before),
    };
    if before - low < 0.02 {
        return;
    }
    tracing::debug!("[DUCK] {app}: {:.0} % → {:.0} % while someone talks.", before * 100.0, low * 100.0);
    // (Kept, so a J.A.I. that ends meanwhile puts it right at his next start.)
    let _ = crate::kit::put(STORE, "down", &json!({ "app": app, "before": before, "low": low }));
    let (changes, mut at) = (mixer::changes(), before);
    loop {
        let want = if talking(WHO.load(Relaxed), TALKS.load(Relaxed), now().saturating_sub(HEARD.load(Relaxed))) { low } else { before };
        if at == want && want == before {
            break;
        }
        if at == want {
            tokio::time::sleep(Duration::from_millis(80)).await;
            continue;
        }
        // A level set by hand meanwhile stays: by his word, or in the mixer.
        let by_hand = at == low && mixer::musics_level().await.is_none_or(|(name, is)| name != app || (is - low).abs() > 0.03);
        let next = if want < at { (at - (before - low) / 3.0).max(want) } else { (at + (before - low) / 10.0).min(want) };
        if by_hand || mixer::changes() != changes || !mixer::set_silently(&app, next).await {
            tracing::debug!("[DUCK] {app} is left as it is ({}).", if by_hand { "set by hand" } else { "not to be moved" });
            break;
        }
        at = next;
        tokio::time::sleep(Duration::from_millis(if want == low { 35 } else { 60 })).await;
    }
    crate::kit::remove(STORE, "down");
}

/// At the start: what he chose, and a music left low by a J.A.I. that ended while someone talked.
pub async fn start() {
    let Some(kept) = crate::kit::get(STORE, "who") else { return };
    WHO.store(kept["who"].as_u64().unwrap_or(0) as u8, Relaxed);
    TO.store(kept["to"].as_u64().unwrap_or(0) as u8, Relaxed);
    tracing::info!("[DUCK] The music sinks while someone talks (for {}).", WHO.load(Relaxed));
    if let Some(down) = crate::kit::get(STORE, "down").filter(|_| !crate::platform::hands_off()) {
        let level = |key: &str| down[key].as_f64().unwrap_or(1.0) as f32;
        if let Some((app, is)) = mixer::musics_level().await.filter(|(app, is)| down["app"] == app.as_str() && (is - level("low")).abs() < 0.03 && *is < level("before")) {
            tracing::info!("[DUCK] {app} was left at {:.0} %: back to its own level.", is * 100.0);
            mixer::set_silently(&app, level("before")).await;
        }
        crate::kit::remove(STORE, "down");
    }
}

/// "Turn the music down while I talk", "… to 20 percent when my friends talk", "don't turn the
/// music down when I talk any more".
pub fn command(s: &str) -> Option<Value> {
    const MUSIC: &str = r"(?:the |my |die |meine )?(?:music|songs?|musik|lieder|sonora|spotify)";
    const DOWN: &str = r"(?:down|quieter|softer|lower|low|leiser|leise|runter|herunter)";
    const WHO: &str = concat!(
        r"(?:when(?:ever)?|while|as long as|if|(?:every|each) time|wenn|während|solange|sobald|immer wenn) (?:(?P<me>i|im|i am|ich)|(?P<all>anyone|anybody|any of us|we|wir)|",
        r"(?P<they>someone|somebody|people|the others|others|they|a friend|one of my friends|(?:my |the )?(?:friends|mates|guys|buddies)|jemand|einer|die anderen|(?:meine )?freunde|meine kumpels)(?: is| are)?) ",
        r"(?:(?:in|im|auf|on) (?:discord|the call|the voice chat|dem anruf|call|voice chat) )?(?:talk|talks|talking|speak|speaks|speaking|(?:say|says|saying) something|rede|redet|reden|spreche|spricht|sprechen|(?:etwas|was) (?:sage|sagt|sagen))",
        r"(?: (?:in|im|auf|on|over) (?:my |the |my friends in )?(?:discord|call|voice chat|anruf))?"
    );
    static ORDERS: LazyLock<[Regex; 2]> = LazyLock::new(|| {
        let to = r"(?: (?:to|auf) (?P<to>\d{1,2})(?: ?%| percent| prozent)?)?";
        let less = format!(r"(?P<off>(?:stop|dont|do not|quit|hör auf|höre auf) )?(?:(?:turn|turning|make|making|bring|bringing|put|putting|mache?|dreh|drehe|stelle?) {MUSIC}(?: (?P<not>nicht(?: mehr| länger)?))?(?: a (?:bit|little)| etwas| ein bisschen)? {DOWN}|(?:turn|turning) down {MUSIC}|(?:lower|lowering|duck|ducking|quieten) {MUSIC}|{MUSIC} leiser (?:zu )?(?:machen|drehen))(?: a (?:little )?(?:bit|little))?{to}(?: automatically| automatisch)?");
        let alone = format!(r"(?P<alone>(?:leave|lass) {MUSIC} (?:alone|as it is|in ruhe|wie sie ist))");
        [re(&format!(r"^(?:{less}|{alone}) {WHO}(?: any ?more| again| automatically)?$")), re(&format!(r"^{WHO}(?: then| dann)? (?:{less}|{alone})(?: any ?more)?$"))]
    });
    let c = ORDERS.iter().find_map(|order| order.captures(s))?;
    let who = if c.name("me").is_some() { "me" } else if c.name("all").is_some() { "all" } else { "friends" };
    let on = ["off", "not", "alone"].iter().all(|no| c.name(no).is_none());
    let mut args = json!({ "action": "duck", "who": who, "on": on });
    if let Some(to) = c.name("to").and_then(|to| to.as_str().parse::<u8>().ok()).filter(|_| on) {
        args["level"] = to.into();
    }
    Some(args)
}

/// The mixer's `duck`.
pub fn set(args: &Value) -> Result<String, String> {
    let who = match args["who"].as_str() {
        Some("me") => SIR,
        Some("friends") => FRIENDS,
        _ => SIR | FRIENDS,
    };
    let was = WHO.load(Relaxed);
    let to = args["level"].as_u64().map_or(TO.load(Relaxed), |to| to.min(99) as u8);
    let now = if args["on"] == false { was & !who } else { was | who };
    if !crate::platform::hands_off() {
        crate::kit::put(STORE, "who", &json!({ "who": now, "to": to }))?;
        WHO.store(now, Relaxed);
        TO.store(to, Relaxed);
    }
    Ok(match (args["on"] == false, who) {
        (true, _) => "I'll leave the music as it is, Sir.".into(),
        (_, SIR) => "The music goes down while you talk, Sir.".into(),
        (_, FRIENDS) => "The music goes down while someone talks in your call, Sir.".into(),
        _ => "The music goes down while anyone talks, Sir.".into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_music_goes_down_for_the_voice_he_names() {
        let read = |said: &str| command(&crate::intents::normalize_phrase(said));
        for (said, who, on) in [
            ("Turn the music down while I talk", "me", true),
            ("Turn down the music when I'm talking.", "me", true),
            ("Lower my music whenever I speak", "me", true),
            ("When I talk, turn the music down", "me", true),
            ("Make the music quieter when someone talks in Discord", "friends", true),
            ("Make the music quieter when my friends are talking", "friends", true),
            ("Turn the music down when anyone talks", "all", true),
            ("Turn the music down a bit while we talk", "all", true),
            ("Stop turning the music down when I talk", "me", false),
            ("Don't turn the music down when I talk anymore", "me", false),
            ("Leave the music alone when I talk", "me", false),
            ("Mach die Musik leiser wenn ich rede", "me", true),
            ("Mach die Musik leiser, wenn jemand in Discord spricht", "friends", true),
            ("Mach die Musik nicht mehr leiser wenn ich rede", "me", false),
        ] {
            assert_eq!(read(said), Some(json!({ "action": "duck", "who": who, "on": on })), "{said}");
            assert_eq!(crate::phrasings::route(said).map(|(tool, args)| (tool, args["who"].as_str() == Some(who))), Some(("control_audio_mixer".into(), true)), "{said}");
        }
        assert_eq!(read("Turn the music down to 20 percent when I talk").unwrap()["level"], 20);
        assert_eq!(crate::phrasings::route("Turn the music down to 20 percent when I talk").map(|(_, args)| args["level"] == 20), Some(true), "not a level for now");
        for said in ["Turn the music down", "Turn the music down when the game starts", "Stop the music when I talk", "When I talk nobody listens", "Mute the music while I'm in a call"] {
            assert_eq!(read(said), None, "{said}");
        }
    }

    #[test]
    fn it_stays_down_over_a_breath_and_a_lost_voice_ends() {
        assert!(talking(SIR, SIR, 5_000) && talking(SIR, 0, 900), "a breath is no end");
        assert!(!talking(SIR, 0, QUIET_MS), "then it rises");
        assert!(!talking(SIR, SIR, LONGEST_MS), "a voice that never ends has lost its detector");
        assert!(!talking(0, SIR, 100), "switched off meanwhile");
        assert!(!talking(SIR, FRIENDS, 2_000), "a friend's voice is not his");
    }
}
