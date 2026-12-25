//! "Is night mode on?", "are the subtitles off?", "ist der Nachtmodus an?": how a switch of his
//! stands, read back. What "turn … on" would switch is asked of the fast path itself, so every
//! switch with a spoken order can be asked about; nothing is switched. (To the language model such
//! a question was one about the world, and it answered with a guess.)

use crate::interface::InterfaceSettings;
use crate::pattern::{re, Regex};
use crate::tools::ToolContext;
use serde_json::{json, Value};
use std::sync::LazyLock;

pub const TOOL: &str = "switch_state";

static ASKS: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"^(?P<verb>is|are|ist|sind)\s+(?:(?:the|my|your|der|die|das|dein|deine|mein|meine)\s+)?(?P<what>.+?)\s+",
        r"(?:(?:still|already|currently|even|noch|schon)\s+)?(?:(?:turned|switched)\s+)?(?P<state>on|off|enabled|disabled|activated|active|an|aus|ein|aktiv|eingeschaltet|ausgeschaltet)$"
    ))
});

pub fn command(s: &str) -> Option<Value> {
    let c = ASKS.captures(s)?;
    let what = &c["what"];
    if what.split_whitespace().count() > 5 {
        return None;
    }
    // The order that would switch it on, in whichever words he knows it by.
    let (order, tool, args) = [format!("turn on {what}"), format!("turn on the {what}"), format!("schalte {what} ein")].into_iter().find_map(|order| match crate::brain::fast_as_said(&order) {
        Some(crate::brain::Fast::Intent(crate::intents::Intent::Tool { name, args })) if readable(name, &args) => Some((order, name, args)),
        _ => None,
    })?;
    let on = !matches!(&c["state"], "off" | "disabled" | "aus" | "ausgeschaltet");
    let (many, german) = (matches!(&c["verb"], "are" | "sind"), matches!(&c["verb"], "ist" | "sind"));
    Some(json!({"tool": tool, "args": args, "on": on, "many": many, "order": if german { Value::Null } else { json!(order) }}))
}

/// Whether the state of what this call switches on can be read.
fn readable(tool: &str, args: &Value) -> bool {
    match tool {
        "configure_interface" => switch_of(args).is_some_and(|key| setting(&InterfaceSettings::default(), key).is_some()),
        "away_mode" => args["action"] == "on",
        "pc_helper" => args["action"] == "radio" && args["on"] == true || args["action"] == "theme",
        "room_camera" => args["action"] == "watch",
        _ => false,
    }
}

/// The one switch a look order turns on ("turn on the subtitles").
fn switch_of(args: &Value) -> Option<&str> {
    let mut all = args.as_object()?.iter();
    let (key, value) = all.next()?;
    (all.next().is_none() && value == true).then_some(key.as_str())
}

/// How a switch of his own settings stands: it is on where turning it off would change something.
fn setting(now: &InterfaceSettings, key: &str) -> Option<bool> {
    if key == "night_now" {
        return Some(crate::hud_feel::night(now.night_mode));
    }
    let with = |on: bool| crate::interface::configure(now, &json!({ key: on })).ok().map(|done| done.settings);
    let (on, off) = (with(true)?, with(false)?);
    (on != off).then(|| off != *now)
}

pub async fn run(ctx: &ToolContext, args: &Value) -> Result<String, String> {
    let on = match args["tool"].as_str().unwrap_or("") {
        "configure_interface" => switch_of(&args["args"]).and_then(|key| ctx.config.read(|c| setting(&c.interface, key))),
        "away_mode" => Some(crate::away_mode::is_away()),
        "pc_helper" if args["args"]["action"] == "theme" => crate::kit_pc::is_dark().await.map(|dark| dark == (args["args"]["dark"] == true)),
        "pc_helper" => crate::kit_pc::radio_on(args["args"]["radio"].as_str().unwrap_or("wifi")),
        "room_camera" => Some(crate::room_camera::watching()),
        _ => None,
    };
    let line = match on {
        Some(on) => answer(on, args),
        None if args["args"]["action"] == "radio" => format!("This PC has no {}, Sir.", if args["args"]["radio"] == "bluetooth" { "Bluetooth" } else { "Wi-Fi radio" }),
        None => return Err("I can't tell how that stands, Sir.".into()),
    };
    Ok(crate::kit::say(&line, &line))
}

fn answer(on: bool, args: &Value) -> String {
    let (asked_on, it) = (args["on"].as_bool().unwrap_or(true), if args["many"] == true { "they're" } else { "it's" });
    let line = format!("{}, Sir, {it} {}.", if on == asked_on { "Yes" } else { "No" }, if on { "on" } else { "off" });
    match args["order"].as_str().filter(|_| asked_on && !on) {
        Some(order) => format!("{line} Shall I {order}?"),
        None => line,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn how_a_switch_stands_is_read_back_and_nothing_is_switched() {
        let asked = |said: &str| command(&crate::intents::normalize_phrase(said));
        for (said, tool, on) in [
            ("Is night mode on?", "configure_interface", true),
            ("Are the subtitles off?", "configure_interface", false),
            ("Is the edge light still on?", "configure_interface", true),
            ("Ist der Nachtmodus an?", "configure_interface", true),
            ("Is away mode on?", "away_mode", true),
            ("Is the Wi-Fi on?", "pc_helper", true),
            ("Is Bluetooth turned off?", "pc_helper", false),
        ] {
            let args = asked(said).unwrap_or_else(|| panic!("{said}"));
            assert_eq!((args["tool"].as_str().unwrap(), args["on"].as_bool().unwrap()), (tool, on), "{said}");
            assert!(crate::tools::only_looks(TOOL, &args), "{said}");
        }
        for other in ["is the kitchen light on", "is my homework on paper", "is the game on tonight", "is the timer on", "are you on", "is steam open", "is the music on", "is there something on"] {
            assert_eq!(asked(other), None, "{other}");
        }
        // On, off, and the order he offers, which a yes carries out.
        let (mut now, subtitles) = (InterfaceSettings::default(), asked("are the subtitles on").unwrap());
        for on in [true, false] {
            now = crate::interface::configure(&now, &json!({"subtitles": on})).unwrap().settings;
            assert_eq!(setting(&now, "subtitles"), Some(on));
        }
        assert_eq!(setting(&now, "settings_panel"), None, "no switch");
        assert_eq!(answer(true, &subtitles), "Yes, Sir, they're on.");
        let offer = answer(false, &subtitles);
        assert_eq!(offer, "No, Sir, they're off. Shall I turn on subtitles?");
        assert_eq!(crate::intents::offered_action(&offer), Some(("configure_interface", json!({"subtitles": true}))));
        assert_eq!(answer(false, &asked("is night mode off").unwrap()), "Yes, Sir, it's off.");
    }
}
