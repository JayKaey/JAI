//! One friend's voice in Discord's call, louder, quieter or silent for Sir's ears alone: "make Max louder", "I can't
//! hear Max", "mute Max in Discord". Discord keeps such a level itself (100 percent as they come, 200 at most) and takes
//! it over the connection that presses Sir's own mute (`discord_rpc`). The others notice nothing of it.

use crate::discord_rpc::{self, Person};
use crate::pattern::{re, Regex};
use crate::tools::ToolContext;
use serde_json::{json, Value};
use std::sync::LazyLock;

/// Discord makes nobody louder.
const MOST: i64 = 200;

/// "Make Max louder in the call", "Max is too quiet", "mach Max in Discord leiser": the tool and its arguments. Without
/// the place it is read so only while Sir is in a call.
pub fn command(text: &str) -> Option<(&'static str, Value)> {
    asked(&crate::intents::normalize_phrase(text), crate::call_mode::in_call())
}

fn asked(s: &str, in_call: bool) -> Option<(&'static str, Value)> {
    const WHO: &str = r"(?P<who>[\p{L}\d][\p{L}\d_-]*(?: [\p{L}\d_-]+){0,2}?)";
    const MUCH: &str = r"a (?:little )?bit|a little|a tad|slightly|etwas|ein (?:bisschen|wenig)|much|way|far|a lot|viel|deutlich";
    static PLACE: LazyLock<Regex> = LazyLock::new(|| {
        re(r" (?:(?:in|on) (?:discord|(?:(?:the|my|our|this) )?(?:discord |voice )?(?:call|chat))|(?:im|in) (?:(?:dem|meinem|unserem) )?(?:discord|anruf|gespräch|call|sprachchat))\b")
    });
    // What is asked, and which way it goes where its words don't say so.
    static ASK: LazyLock<Vec<Regex>> = LazyLock::new(|| {
        [
            format!(r"(?:make|turn|get|mache?|drehe?|stelle?|schalte?) {WHO}(?:s volume| volume)?(?: (?P<much>{MUCH}))? (?P<way>louder|up|quieter|down|softer|lower|lauter|leiser|hoch|auf|runter|stumm|wieder laut|wieder an)(?: (?P<more>{MUCH}))?"),
            format!(r"turn (?P<way>up|down) {WHO}(?:s volume| volume)?(?: (?P<more>{MUCH}))?"),
            format!(r"{WHO} (?:is|sounds|ist|klingt) (?:(?P<much>{MUCH}) )?(?:too|zu) (?P<way>loud|quiet|low|soft|laut|leise)"),
            format!(r"(?P<way>mute|unmute|silence) {WHO}"),
            format!(r"(?:set|put|turn|stelle?|setze?|mache?) {WHO}(?:s volume| volume)? (?:to|at|on|auf) (?P<to>\d{{1,3}}) ?(?:%|percent|prozent)?"),
            format!(r"(?P<how>how loud is|wie laut ist) {WHO}"),
            format!(r"i (?P<hear>can ?not|cant|can (?:hardly|barely)|hardly|barely|dont|do not) (?:hear|understand) {WHO}(?: (?:(?:very )?well|properly|right|at all|any ?more))?"),
            format!(r"ich (?P<hear>höre?|verstehe?) {WHO} (?:gar nicht|nicht|kaum|schlecht)(?: (?:mehr|gut|richtig))?"),
            format!(r"ich (?P<hear>kann) {WHO} (?:gar nicht|nicht|kaum|schlecht)(?: (?:mehr|gut|richtig))? (?:hören|verstehen)"),
        ]
        .iter()
        .map(|form| re(&format!("^(?:please |bitte |can you |kannst du )?{form}(?: please| bitte)?$")))
        .collect()
    });
    let s = s.trim_end_matches(['.', '!', '?']);
    let placed = PLACE.is_match(s);
    if !placed && !in_call {
        return None;
    }
    let s = PLACE.replace(s, "");
    let c = ASK.iter().find_map(|form| form.captures(&s))?;
    let word = |name: &str| c.name(name).map(|m| m.as_str());
    let way = word("way").unwrap_or("");
    let step = match word("much").or(word("more")) {
        Some("much" | "way" | "far" | "a lot" | "viel" | "deutlich") => 60,
        Some(_) => 15,
        None => 30,
    };
    // ("Too loud" is to become quieter.)
    let by = match way {
        "louder" | "up" | "lauter" | "hoch" | "auf" | "quiet" | "low" | "soft" | "leise" => step,
        _ => -step,
    };
    let who = word("who")?;
    let all = matches!(who, "everyone" | "everybody" | "the call" | "my call" | "the others" | "my friends" | "alle" | "die anderen" | "den anruf" | "den call") || placed && matches!(who, "them" | "sie");
    if all && word("way").is_some() && !matches!(way, "mute" | "unmute" | "silence" | "stumm" | "wieder laut" | "wieder an") {
        // (All of them at once: Discord itself.)
        return Some(("control_audio_mixer", json!({ "action": "change_app", "app": "discord", "delta": by / 3 })));
    }
    if all && matches!(way, "mute" | "unmute" | "silence" | "stumm" | "wieder laut" | "wieder an") {
        return Some(("control_audio_mixer", json!({ "action": if matches!(way, "mute" | "silence" | "stumm") { "mute_app" } else { "unmute_app" }, "app": "discord" })));
    }
    // ("Set opacity to 80": without the call named, a level is a setting's.)
    if all || !somebody(who) || !placed && (word("to").is_some() || crate::intents::known_app(who) || who.split(' ').any(|word| THINGS.contains(&word))) {
        return None;
    }
    let mut args = json!({ "friend": who });
    match way {
        _ if word("how").is_some() => args["asked"] = true.into(),
        _ if word("hear").is_some() => args["hear"] = true.into(),
        _ if word("to").is_some() => args["to"] = word("to")?.parse::<i64>().ok()?.min(MOST).into(),
        "mute" | "silence" | "stumm" => args["silent"] = true.into(),
        "unmute" | "wieder laut" | "wieder an" => args["silent"] = false.into(),
        _ => args["by"] = by.into(),
    }
    Some((crate::call_mode::TOOL, args))
}

/// What is no friend's name.
const THINGS: &[&str] = &[
        "he", "she", "er", "screen", "monitor", "opacity", "transparency", "keyboard", "sleep", "night", "mouse", "sensitivity", "contrast", "saturation", "text", "font", "window", "windows", "clock", "core", "orb", "wallpaper", "zoom", "speed",
        "temperature", "colour", "color", "bildschirm", "helligkeit", "tastatur", "schrift", "fenster", "uhr",
        "it", "this", "that", "these", "those", "me", "myself", "us", "you", "yourself", "jai", "jay", "everything", "everyone", "everybody", "all", "they", "them", "the", "a", "an", "my", "your", "our", "his", "some",
        "any", "anything", "anyone", "anybody", "nothing", "nobody", "something", "someone", "somebody", "no", "nichts", "niemanden", "niemand", "jemanden", "etwas", "uns", "euch", "ihr", "what", "music", "song", "video", "movie", "film", "game", "games", "system", "browser", "master", "desktop", "media", "stream", "radio", "podcast", "party", "lyrics", "sound", "sounds", "audio", "volume", "voice", "mic", "microphone", "tv", "pc", "computer", "browser", "discord", "call", "chat", "brightness", "light",
        "lights", "heating", "bass", "treble", "notifications", "alarm", "timer", "speaker", "speakers", "headset", "headphones", "phone", "es", "das", "die", "der", "den", "dem", "dies", "alles", "alle", "mein",
        "meine", "meinen", "mich", "mir", "dich", "dir", "dein", "deine", "ton", "musik", "lautstärke", "licht", "mikro", "mikrofon", "spiel", "fernseher", "sie",
];

/// Whether a word can be somebody's name, where it might as well be a thing.
fn somebody(who: &str) -> bool {
    // ("Mute and deafen me": a name begins with no "and", and "me" is Sir.)
    let first = who.split(' ').next().unwrap_or("");
    !THINGS.contains(&first) && !matches!(first, "and" | "und") && !who.split(' ').any(|word| matches!(word, "me" | "myself" | "mich" | "mir")) && !who.chars().all(|c| c.is_ascii_digit())
}

fn he_or_she(said: &str) -> bool {
    matches!(said, "him" | "her" | "ihn")
}

/// Who of them is meant by a name as Sir's ears heard it: "Max" is "xX_Max_2010" there.
fn meant<'a>(people: &'a [Person], said: &str) -> Option<&'a Person> {
    if let [one] = people {
        if he_or_she(said) {
            return Some(one);
        }
    }
    let plain = |name: &str| name.chars().filter(|c| c.is_alphabetic()).flat_map(char::to_lowercase).collect::<String>();
    let name = plain(said);
    let near = |other: &String| {
        let other = plain(other);
        match (name.chars().count(), other.chars().count()) {
            (0, _) | (_, 0) => 0.0,
            _ if name == other => 1.0,
            (3.., 3..) if other.contains(&name) || name.contains(&other) => 0.95,
            _ => strsim::jaro_winkler(&name, &other),
        }
    };
    let best = |one: &Person| one.names.iter().map(near).fold(0.0, f64::max);
    people.iter().find(|one| one.id == said).or_else(|| people.iter().map(|one| (best(one), one)).filter(|(how, _)| *how >= 0.85).max_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, one)| one))
}

/// What becomes of one of them: the change for Discord (None: nothing is to change), and what he says to it.
fn change(one: &Person, called: &str, args: &Value) -> (Option<Value>, String) {
    if let Some([volume, silent]) = args["was"].as_array().map(Vec::as_slice) {
        return (Some(json!({ "volume": volume, "mute": silent })), format!("You hear {called} as before, Sir."));
    }
    if args["asked"] == true {
        return (None, if one.silent { format!("{called} is muted for you, Sir.") } else { format!("{called} is at {} percent, Sir.", one.volume) });
    }
    if let Some(silent) = args["silent"].as_bool() {
        return (Some(json!({ "mute": silent })), if silent { format!("You don't hear {called} any more, Sir.") } else { format!("You hear {called} again, Sir.") });
    }
    if args["hear"] == true {
        if one.off {
            return (None, format!("{called} is muted in Discord, Sir. Nobody hears them."));
        }
        if one.silent {
            return (Some(json!({ "mute": false })), format!("You had {called} muted, Sir. You hear them again."));
        }
    }
    let to = args["to"].as_i64().unwrap_or(one.volume + args["by"].as_i64().unwrap_or(50)).clamp(0, MOST);
    if to == one.volume && !one.silent {
        return (None, if to == MOST { format!("{called} is at {MOST} percent already, Sir. Discord goes no further.") } else { format!("{called} is at {to} percent already, Sir.") });
    }
    (Some(json!({ "volume": to, "mute": false })), format!("{called} is at {to} percent now, Sir."))
}

pub async fn run(tools: &ToolContext, args: &Value) -> Result<String, String> {
    let (vault, said) = (tools.pim.config().vault(), args["friend"].as_str().unwrap_or(""));
    let people = discord_rpc::people(vault).await?.ok_or("You're in no Discord call, Sir.")?;
    let names: Vec<String> = people.iter().filter_map(|one| one.names.first().cloned()).collect();
    let there = crate::call_mode::who_line("", &names);
    // ("Mute Max and Tom": nothing happens unless each of them is there.)
    let find = |said| match meant(&people, said) {
        Some(one) => Ok((one, said)),
        None if people.is_empty() || he_or_she(said) => Err(there.clone()),
        None => Err(format!("I see nobody called {} there, Sir. {there}", crate::pim::capitalise(said))),
    };
    let wanted = said.split(" and ").flat_map(|some| some.split(" und ")).map(find).collect::<Result<Vec<_>, _>>()?;
    let (mut lines, mut back) = (Vec::new(), Vec::new());
    for (one, said) in wanted {
        // (An id is what "undo that" names them by.)
        let called = if he_or_she(said) || said == one.id { one.names.first().cloned().unwrap_or_else(|| "They".into()) } else { crate::pim::capitalise(said) };
        let (change, line) = change(one, &called, args);
        if let Some(change) = change {
            discord_rpc::hear(vault, &one.id, &change).await?;
            back.push((crate::call_mode::TOOL, json!({ "friend": one.id, "was": [one.volume, one.silent] })));
        }
        lines.push(line);
    }
    if !back.is_empty() && args["was"].is_null() {
        crate::undo::keep(crate::undo::Step { done: "you hear them as before", interface: None, made: None, windows: Vec::new(), widgets: Vec::new(), calls: back });
    }
    let line = lines.join(" ");
    Ok(crate::kit::say(&line, &line))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_friend_is_louder_or_silent_only_in_a_call() {
        let friend = |args: Value| Some((crate::call_mode::TOOL, args));
        for (said, args) in [
            ("Make Tom louder", json!({ "friend": "tom", "by": 30 })),
            ("Make Max louder", json!({ "friend": "max", "by": 30 })),
            ("Turn Max up a bit in Discord", json!({ "friend": "max", "by": 15 })),
            ("Turn down Tom", json!({ "friend": "tom", "by": -30 })),
            ("Tom is way too loud", json!({ "friend": "tom", "by": -60 })),
            ("Max is too quiet in the call", json!({ "friend": "max", "by": 30 })),
            ("I can't hear Max", json!({ "friend": "max", "hear": true })),
            ("I can barely hear Tom", json!({ "friend": "tom", "hear": true })),
            ("Mute Max", json!({ "friend": "max", "silent": true })),
            ("Mute Max and Tom", json!({ "friend": "max and tom", "silent": true })),
            ("Unmute Max in Discord", json!({ "friend": "max", "silent": false })),
            ("Set Max to 150 percent in Discord", json!({ "friend": "max", "to": 150 })),
            ("How loud is Max?", json!({ "friend": "max", "asked": true })),
            ("Mach Max etwas lauter", json!({ "friend": "max", "by": 15 })),
            ("Mach Tom im Call leiser", json!({ "friend": "tom", "by": -30 })),
            ("Max ist zu leise", json!({ "friend": "max", "by": 30 })),
            ("Ich höre Max kaum", json!({ "friend": "max", "hear": true })),
            ("Ich kann Tom nicht verstehen", json!({ "friend": "tom", "hear": true })),
            ("Turn him up", json!({ "friend": "him", "by": 30 })),
        ] {
            assert_eq!(asked(&crate::intents::normalize_phrase(said), true), friend(args), "{said}");
        }
        assert_eq!(asked("make everyone louder", true), Some(("control_audio_mixer", json!({ "action": "change_app", "app": "discord", "delta": 10 }))));
        assert_eq!(asked("mute everyone in discord", false), Some(("control_audio_mixer", json!({ "action": "mute_app", "app": "discord" }))));
        // (In no call a name alone is nobody of Discord's, but the place says so.)
        for said in ["make tom louder", "mute max", "i cant hear max"] {
            assert_eq!(asked(said, false), None, "{said}");
        }
        assert_eq!(asked("mute tom in discord", false), friend(json!({ "friend": "tom", "silent": true })));
        for other in ["mute me in discord", "mute discord", "make it louder", "turn the music down", "make spotify louder", "turn the brightness up", "mute the game", "mute and deafen me in the discord call", "i cant hear you", "i cant hear anything", "set screen brightness to 40 percent", "turn keyboard brightness down", "he is too loud", "set opacity to 80 percent", "set sleep timer to 30", "turn the sleep timer up", "mach die musik lauter", "turn it up to max", "make the text louder"] {
            assert_eq!(asked(other, true), None, "{other}");
        }
    }

    #[test]
    fn a_name_as_he_heard_it_finds_the_one_in_the_call() {
        let one = |id: &str, names: &[&str]| Person { id: id.into(), names: names.iter().map(|n| n.to_string()).collect(), volume: 100, silent: false, off: false };
        let people = [one("1", &["xX_Max_2010"]), one("2", &["Erika", "erika.m"]), one("3", &["Der Käse", "kaese"])];
        let id = |said: &str| meant(&people, said).map(|one| one.id.as_str());
        assert_eq!((id("max"), id("erica"), id("käse"), id("tom"), id("him"), id("2")), (Some("1"), Some("2"), Some("3"), None, None, Some("2")));
        assert_eq!(meant(&people[..1], "him").map(|one| one.id.as_str()), Some("1"), "only one is there");
    }

    #[test]
    fn he_says_how_loud_they_are_now() {
        let max = Person { id: "1".into(), names: vec!["Max".into()], volume: 180, silent: false, off: false };
        let told = |one: &Person, args: Value| change(one, "Max", &args);
        assert_eq!(told(&max, json!({ "by": 30 })), (Some(json!({ "volume": 200, "mute": false })), "Max is at 200 percent now, Sir.".into()));
        assert!(told(&Person { volume: 200, ..max.clone() }, json!({ "by": 30 })).0.is_none());
        assert_eq!(told(&Person { off: true, ..max.clone() }, json!({ "hear": true })), (None, "Max is muted in Discord, Sir. Nobody hears them.".into()));
        assert_eq!(told(&Person { silent: true, ..max.clone() }, json!({ "hear": true })).0, Some(json!({ "mute": false })));
        assert_eq!(told(&max, json!({ "was": [100, true] })).0, Some(json!({ "volume": 100, "mute": true })));
        assert_eq!(told(&max, json!({ "asked": true })), (None, "Max is at 180 percent, Sir.".into()));
    }
}
