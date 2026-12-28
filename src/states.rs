//! "Is night mode on?", "are the subtitles off?", "ist der Nachtmodus an?": how a switch of his
//! stands, read back. What "turn … on" would switch is asked of the fast path itself, so every
//! switch with a spoken order can be asked about; nothing is switched. (To the language model such
//! a question was one about the world, and it answered with a guess.) What `toggles` asks before it
//! picks an order is read here too: whether things stand as an order would have them (`stands`).

use crate::interface::InterfaceSettings;
use crate::pattern::{re, Regex};
use crate::tools::ToolContext;
use serde_json::{json, Value};
use std::sync::LazyLock;

pub const TOOL: &str = "switch_state";

static ASKS: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"^(?P<verb>is|are|ist|sind)\s+(?:(?:the|my|your|der|die|das|dein|deine|mein|meine)\s+)?(?P<what>.+?)\s+",
        r"(?:(?:still|already|currently|even|noch|schon)\s+)?(?:(?:turned|switched)\s+)?(?P<state>on|off|enabled|disabled|activated|active|open|closed|an|aus|ein|aktiv|eingeschaltet|ausgeschaltet|offen)$"
    ))
});

pub fn command(s: &str) -> Option<Value> {
    let c = ASKS.captures(s)?;
    let what = &c["what"];
    if what.split_whitespace().count() > 5 {
        return None;
    }
    // The order that would switch it on, in whichever words he knows it by.
    let (order, tool, args) = [format!("turn on {what}"), format!("turn on the {what}"), format!("schalte {what} ein")]
        .into_iter()
        .find_map(|order| call_of(&order).filter(|(tool, args)| asked_about(tool, args)).map(|(tool, args)| (order, tool, args)))?;
    let on = !matches!(&c["state"], "off" | "disabled" | "aus" | "ausgeschaltet" | "closed");
    let (many, german) = (matches!(&c["verb"], "are" | "sind"), matches!(&c["verb"], "ist" | "sind"));
    Some(json!({"tool": tool, "args": args, "on": on, "many": many, "order": if german { Value::Null } else { json!(order) }}))
}

/// The call a plain order of the fast path is.
pub(crate) fn call_of(order: &str) -> Option<(&'static str, Value)> {
    use crate::{brain::Fast, intents::Intent};
    match crate::brain::fast_as_said(order).or_else(|| crate::brain::another_way(order).map(|(_, found)| found))? {
        Fast::Intent(Intent::Tool { name, args }) => Some((name, args)),
        Fast::Intent(Intent::Silent(now)) => Some((now.tool, now.args)),
        Fast::Route(route) => Some((route.tool, route.args)),
        _ => None,
    }
}

/// What "is … on?" is answered for here. (A lamp, a program and a setting of the desktop have an
/// answer of their own.)
fn asked_about(tool: &str, args: &Value) -> bool {
    let action = args["action"].as_str().unwrap_or("");
    match tool {
        "configure_interface" => switch_of(args).is_some_and(|key| setting(&InterfaceSettings::default(), key).is_some()),
        "away_mode" => action == "on",
        "pc_helper" => action == "radio" && args["on"] == true || action == "theme",
        "room_camera" => action == "watch" || action == "gestures" && args["on"] == true,
        "party_lyrics" | "focus_mode" | "target_practice" | "light_pen" => action == "start",
        "control_music" => matches!(action, "set_shuffle" | "set_repeat") && args["state"] != "off",
        _ => false,
    }
}

/// The window of his own that this call opens, as it can be asked for.
pub(crate) fn window_of(tool: &str, args: &Value) -> Option<String> {
    const LOOKS: [(&str, &str); 8] =
        [("mixer_view", "mixer"), ("text_console", "console"), ("history", "history"), ("settings_panel", "settings"), ("protocol_window", "protocols"), ("feature_lab", "feature lab"), ("hotkeys_window", "hotkeys"), ("theme_studio", "theme studio")];
    match (tool, args["action"].as_str().unwrap_or("")) {
        ("configure_interface", _) => switch_of(args).and_then(|key| LOOKS.iter().find(|(look, _)| *look == key)).map(|(_, name)| name.to_string()),
        ("open_jai_view", "" | "show" | "open") => args["view"].as_str().map(|view| view.replace('_', " ")),
        ("chess", "start") | ("workshop", "open") => Some(tool.to_string()),
        ("create_or_update_widget", _) => args["title"].as_str().map(str::to_string),
        _ => None,
    }
}

/// Whether the state of what this call switches on can be read (`now`).
pub(crate) fn readable(tool: &str, args: &Value) -> bool {
    let action = args["action"].as_str().unwrap_or("");
    asked_about(tool, args)
        || window_of(tool, args).is_some()
        || match tool {
            "call_mute" => args["mute"] == true,
            "control_audio_mixer" => matches!(action, "mute_master" | "mute_app") && args["seconds"].is_null(),
            "control_music" => matches!(action, "play" | "resume") && args.as_object().is_some_and(|all| all.len() == 1),
            "open_application" => args["app_name"].as_str().is_some_and(crate::intents::known_app),
            "pc_setting" => action == "set" && args["value"].as_str().is_some_and(|value| !matches!(value, "+" | "-")),
            "room_camera" => action == "setup",
            "smart_home" => action == "on",
            "window_management" => action == "fullscreen",
            _ => false,
        }
}

/// Whether things stand as this order would have them; an error in his words where that cannot be read.
pub(crate) async fn stands(ctx: &ToolContext, order: &str) -> Result<bool, String> {
    if let Some(command) = crate::listening_lock::parse(order) {
        return Ok(crate::listening_lock::is_locked() != matches!(command, crate::listening_lock::LockCommand::Resume));
    }
    let (tool, args) = call_of(order).ok_or("I can't tell how that stands, Sir.")?;
    now(ctx, tool, &args).await
}

/// Whether what this call switches on is on.
async fn now(ctx: &ToolContext, tool: &str, args: &Value) -> Result<bool, String> {
    if let Some(name) = window_of(tool, args) {
        // (A list or a note is up as long as it is there, drawn or not.)
        if tool == "create_or_update_widget" {
            return Ok(ctx.widgets.has(&name));
        }
        return Ok(crate::own_windows::open(&name) || !crate::hud_dock::blocks_named(&name).is_empty());
    }
    let named = |key: &str| args[key].as_str().unwrap_or("");
    let vault = ctx.pim.config().vault();
    let on = match (tool, named("action")) {
        ("configure_interface", _) => switch_of(args).and_then(|key| ctx.config.read(|c| setting(&c.interface, key))),
        ("away_mode", _) => Some(crate::away_mode::is_away()),
        ("pc_helper", "theme") => crate::kit_pc::is_dark().await.map(|dark| dark == (args["dark"] == true)),
        ("pc_helper", _) => {
            let radio = if named("radio") == "bluetooth" { "bluetooth" } else { "wifi" };
            return crate::kit_pc::radio_on(radio).ok_or_else(|| format!("This PC has no {}, Sir.", if radio == "bluetooth" { "Bluetooth" } else { "Wi-Fi radio" }));
        }
        ("room_camera", "watch") => Some(crate::room_camera::watching()),
        ("room_camera", "gestures") => Some(!crate::room_camera::Setup::load(vault).hands_off),
        ("room_camera", _) => Some(crate::room_camera::is_open()),
        ("party_lyrics", _) => Some(crate::party_lyrics::is_on()),
        ("focus_mode", _) => Some(ctx.protocols.focus_remaining_ms().is_some()),
        ("target_practice", _) => Some(crate::target_practice::is_open()),
        ("light_pen", _) => Some(crate::light_pen::pen().mode == crate::light_pen::Mode::Draws),
        ("call_mute", _) => return crate::call_mode::stands(vault, args).await,
        ("control_audio_mixer", "mute_app") => return crate::audio_mixer::app_muted(named("app")).await,
        ("control_audio_mixer", _) => Some(crate::audio_mixer::is_muted().await),
        ("control_music", "set_shuffle") => return crate::music::switched("shuffle").await,
        ("control_music", "set_repeat") => return crate::music::switched("repeat").await,
        ("control_music", _) => Some(crate::music::is_playing().await),
        ("open_application", _) => Some(crate::winctl::shown(named("app_name")).await),
        ("pc_setting", _) => return crate::pc_settings::stands(args).await,
        ("smart_home", _) => return crate::smart_home::is_on(vault, args).await,
        ("window_management", _) => Some(crate::platform::foreground_is_fullscreen()),
        _ => None,
    };
    on.ok_or_else(|| "I can't tell how that stands, Sir.".into())
}

/// The one switch a look order turns on ("turn on the subtitles").
fn switch_of(args: &Value) -> Option<&str> {
    let mut all = args.as_object()?.iter();
    let (key, value) = all.next()?;
    (all.next().is_none() && value == true).then_some(key.as_str())
}

/// How a switch of his own settings stands: it is on where turning it off would change something.
fn setting(now: &InterfaceSettings, key: &str) -> Option<bool> {
    // (He is always the desktop's background.)
    if key == "desktop_background" {
        return Some(true);
    }
    if key == "night_now" {
        return Some(crate::hud_feel::night(now.night_mode));
    }
    let with = |on: bool| crate::interface::configure(now, &json!({ key: on })).ok().map(|done| done.settings);
    let (on, off) = (with(true)?, with(false)?);
    (on != off).then(|| off != *now)
}

pub async fn run(ctx: &ToolContext, args: &Value) -> Result<String, String> {
    if let Some(order) = args["choose"].as_str() {
        return crate::toggles::run(ctx, order).await;
    }
    let line = match now(ctx, args["tool"].as_str().unwrap_or(""), &args["args"]).await {
        Ok(on) => answer(on, args),
        Err(why) if why.starts_with("This PC has no") => why,
        Err(why) => return Err(why),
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

    /// (For two versions "what's my chess record?" went to the language model, which knows nothing of it.)
    #[test]
    fn no_question_of_the_changes_page_is_left_undone() {
        let said = crate::changes::EXPLANATIONS.iter().flat_map(|e| e.say).map(|say| say.trim_start_matches("Jay, "));
        let left: Vec<&str> = said.filter(|say| call_of(say).is_some_and(|(tool, args)| crate::intents::beyond_the_question(say, tool, &args))).collect();
        assert!(left.is_empty(), "{left:#?}");
    }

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
            ("Is party lyrics open?", "party_lyrics", true),
            ("Is hand control on?", "room_camera", true),
            ("Is shuffle on?", "control_music", true),
            ("Is focus mode off?", "focus_mode", false),
        ] {
            let args = asked(said).unwrap_or_else(|| panic!("{said}"));
            assert_eq!((args["tool"].as_str().unwrap(), args["on"].as_bool().unwrap()), (tool, on), "{said}");
            assert!(crate::tools::only_looks(TOOL, &args), "{said}");
        }
        for other in ["is the kitchen light on", "is my homework on paper", "is the game on tonight", "is the timer on", "are you on", "is steam open", "is the music on", "is there something on", "is the shop open", "is the window closed"] {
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
