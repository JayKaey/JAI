//! "Undo that": the last change JAI made to something of his own, taken back.
//!
//! After every tool call that succeeded, what it changed is read off a snapshot taken before
//! and after it (`way_back`): the look and layout of the HUD, a window or widget of his that
//! opened or closed, a volume the mixer moved, the music he stopped, a file he edited. The way
//! back is kept here, one step, the latest (`keep`); "undo that" carries it out and forgets it
//! (`take`), so a second "undo that" finds nothing rather than redoing. Nothing of Sir's
//! (another program's window, a message) is ever taken back from here.

use crate::interface::InterfaceSettings;
use crate::widgets::{DynamicWidgetSpec, NativeWindowSpec};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How long "that" still means the last change.
pub const FRESH: Duration = Duration::from_secs(10 * 60);

/// What takes one change back.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    /// Said once it is done: "the volume is back as it was".
    pub done: &'static str,
    /// The interface as it was before the change, and as the change made it.
    pub interface: Option<InterfaceSettings>,
    pub made: Option<InterfaceSettings>,
    /// His windows and widgets the change closed, as they stood.
    pub windows: Vec<NativeWindowSpec>,
    pub widgets: Vec<DynamicWidgetSpec>,
    /// The calls that take the rest back, in order.
    pub calls: Vec<(&'static str, Value)>,
}

impl Step {
    fn empty() -> Self {
        Step { done: "", interface: None, made: None, windows: Vec::new(), widgets: Vec::new(), calls: Vec::new() }
    }

    pub fn takes_something_back(&self) -> bool {
        self.interface.is_some() || !self.windows.is_empty() || !self.widgets.is_empty() || !self.calls.is_empty()
    }

    /// As it is written down for one that outlives a restart (`later`, `goes_on`), and back.
    pub fn kept(&self) -> Value {
        json!({ "done": self.done, "interface": self.interface, "made": self.made, "windows": self.windows, "widgets": self.widgets, "calls": self.calls })
    }

    pub fn of(kept: &Value) -> Option<Step> {
        // (These few words live as long as he does, as those in his code do.)
        let word = |word: &Value| word.as_str().map(|word| &*Box::leak(word.to_string().into_boxed_str()));
        fn read<T: serde::de::DeserializeOwned>(from: &Value) -> Option<T> {
            serde_json::from_value(from.clone()).ok()
        }
        Some(Step {
            done: word(&kept["done"])?,
            interface: read(&kept["interface"])?,
            made: read(&kept["made"])?,
            windows: read(&kept["windows"])?,
            widgets: read(&kept["widgets"])?,
            calls: kept["calls"].as_array()?.iter().map(|call| Some((word(&call[0])?, call[1].clone()))).collect::<Option<_>>()?,
        })
    }

    /// Another order for a while, given before this one and `made` so, ends while this one lasts: this one goes back to
    /// where things stood before both. Whether anything of it changed.
    pub fn outlives(&mut self, other: &Step, made: &InterfaceSettings) -> bool {
        let before = self.clone();
        if let Some((mine, was)) = self.interface.as_mut().zip(other.interface.as_ref()) {
            if let Some(back) = interface_back(was, made, mine) {
                *mine = back;
            }
        }
        let puts_levels = |args: &Value| args["action"] == "put_levels";
        let his: Vec<&Value> = other.calls.iter().filter(|(_, args)| puts_levels(args)).flat_map(|(_, args)| args["levels"].as_array()).flatten().collect();
        for mine in self.calls.iter_mut().filter(|(_, args)| puts_levels(args)).filter_map(|(_, args)| args["levels"].as_array_mut()).flatten() {
            let Some(one) = his.iter().find(|one| one["name"] == mine["name"]) else { continue };
            for (what, at) in [("level", 0), ("muted", 1)] {
                let as_he_made_it = mine[what].as_f64().zip(one["made"][at].as_f64()).map_or(mine[what] == one["made"][at], |(a, b)| (a - b).abs() < 0.015);
                if as_he_made_it && !one[what].is_null() {
                    mine[what] = one[what].clone();
                }
            }
        }
        *self != before
    }

    /// Whether it still fits long after its time: what puts a setting back. (No music begins by itself the next
    /// morning, no lamp goes on, and nobody hears him in a call again.)
    pub fn may_come_late(&self) -> bool {
        const SETTINGS: &[&str] = &["control_audio_mixer", "monitor_brightness", "pc_warnings", "control_jai_lifecycle", "set_listening_mode", "configure_interface", "subtitle_place", crate::pc_settings::TOOL];
        let setting = |(tool, args): &(&str, Value)| SETTINGS.contains(tool) || *tool == "pc_helper" && args["action"] == "theme";
        self.windows.is_empty() && self.widgets.is_empty() && self.calls.iter().all(setting)
    }
}

/// Whether what a call changes is a state `way_back` can take back by itself, so that it may be
/// asked for a while ("make the HUD red for an hour", `later`): a look, a view, a volume, the
/// music paused, the brightness, how he listens. Not what happens once (a note, a reminder,
/// the next song).
pub fn has_way_back(tool: &str, args: &Value) -> bool {
    let action = args["action"].as_str().unwrap_or("");
    match tool {
        "configure_interface" | "open_jai_view" | "spawn_native_window" | "set_listening_mode" => true,
        "control_audio_mixer" => matches!(action, "set_master" | "change_master" | "mute_master" | "unmute_master" | "set_app" | "set_apps" | "change_app" | "mute_app" | "unmute_app" | "change_others" | "mute_others" | "quiet" | "loud" | "match_app" | "set_all_apps" | "no_sound" | "load_mix"),
        "media_and_volume_control" => matches!(action, "set_volume" | "volume_up" | "volume_down" | "mute" | "unmute"),
        "control_music" => matches!(action, "pause" | "stop_all" | "resume" | "play" | "play_from_playlist" | "pick_music") || action == "set_repeat" && args["state"] != "off",
        "close_application" => args["app_name"].as_str().is_some_and(crate::intents::known_app),
        crate::larger_mind::TOOL => matches!(args["use"].as_str(), Some("larger" | "small")),
        crate::room_camera::TOOL => matches!(action, "stop" | "watch") || action == "gestures" && args["on"].is_boolean(),
        crate::smart_home::TOOL => matches!(action, "on" | "off"),
        "monitor_brightness" => matches!(action, "set" | "step" | "off"),
        "subtitle_place" => action == "set",
        "take_dictation" | crate::screen_recorder::TOOL => action == "start",
        "pc_helper" => matches!(action, "awake" | "theme"),
        "control_jai_lifecycle" => action == "mute_tts",
        "hud_board" => matches!(action, "close" | "close_board"),
        crate::pc_settings::TOOL => action == "set",
        crate::call_mode::TOOL => args["mute"] == true,
        "pc_warnings" => matches!(action, "on" | "off"),
        // ("Don't play this song until tomorrow".)
        crate::music_memory::TOOL => action == "never",
        _ => false,
    }
}

/// The interface with what a change made of it put back as it `was`, wherever it still is as
/// the change `made` it (what Sir changed since stays his). None: nothing of it is left to put back.
pub fn interface_back(was: &InterfaceSettings, made: &InterfaceSettings, now: &InterfaceSettings) -> Option<InterfaceSettings> {
    let (Ok(Value::Object(old)), Ok(Value::Object(new)), Ok(Value::Object(mut back))) = (serde_json::to_value(was), serde_json::to_value(made), serde_json::to_value(now)) else { return None };
    let mut changed = false;
    for (key, value) in old {
        if new.get(&key) != Some(&value) && back.get(&key) == new.get(&key) {
            back.insert(key, value);
            changed = true;
        }
    }
    // (Not among the saved ones: whether the emblem stands aside.)
    let orb_aside = if made.orb_aside == now.orb_aside { was.orb_aside } else { now.orb_aside };
    changed |= orb_aside != now.orb_aside;
    changed.then(|| serde_json::from_value(Value::Object(back)).ok()).flatten().map(|back: InterfaceSettings| InterfaceSettings { orb_aside, ..back })
}

/// What JAI looked like around a call: enough to see what it changed of his own.
#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    pub interface: InterfaceSettings,
    pub windows: Vec<NativeWindowSpec>,
    pub widgets: Vec<DynamicWidgetSpec>,
    /// How many volume changes the mixer has carried out so far.
    pub volume_changes: u64,
    /// The mixer holds a change it can take back.
    pub volume_undoable: bool,
    /// The panels that are up (radar, disk map, Earth …), by title.
    pub panels: Vec<&'static str>,
    /// The file in hand: right after an edit the one that was edited.
    pub file: Option<std::path::PathBuf>,
}

/// Whether a tool moves, sizes or minimises the windows of Sir's programs.
pub fn moves_windows(tool: &str) -> bool {
    matches!(tool, "window_management" | "move_window_to_monitor" | "place_application_window" | "tile_windows" | "desk_layout")
}

/// The one step kept, and since when.
struct Slot(Option<(Step, Instant)>);

impl Slot {
    fn keep(&mut self, step: Step) {
        self.0 = Some((step, Instant::now()));
    }

    /// Taken out, so it is taken back once; a step gone stale is not "that" any more.
    fn take(&mut self) -> Option<Step> {
        self.0.take().filter(|(_, at)| at.elapsed() < FRESH).map(|(step, _)| step)
    }

    /// Taken out only when it is younger than `max` (an older step stays for "undo that").
    fn take_within(&mut self, max: Duration) -> Option<Step> {
        if self.0.as_ref().is_some_and(|(_, at)| at.elapsed() < max.min(FRESH)) {
            self.take()
        } else {
            None
        }
    }
}

static LAST: Mutex<Slot> = Mutex::new(Slot(None));
/// An undo is under way: what its calls change is not a new step.
static UNDOING: AtomicBool = AtomicBool::new(false);
/// A step was kept for the action under way; and: the last action that went through is the kept one.
static JUST_KEPT: AtomicBool = AtomicBool::new(false);
static LAST_IS_KEPT: AtomicBool = AtomicBool::new(false);

/// The way back from a call that succeeded, from what was there before and after it and what
/// the tool said of it. None: it changed nothing of his own that can be put back.
pub fn way_back(tool: &str, args: &Value, said: &str, before: &Snapshot, after: &Snapshot) -> Option<Step> {
    // Taking something back, or bringing it back, is no change to take back.
    if tool == "undo_last_action" || args.get("restore").is_some_and(|r| !r.is_null()) {
        return None;
    }
    let action = args["action"].as_str().unwrap_or("");
    let mut step = Step::empty();
    // The volume, through whichever tool it went (the mixer, the media keys, the player).
    if after.volume_changes != before.volume_changes && after.volume_undoable {
        step.calls.push(("control_audio_mixer", json!({ "action": "undo_last" })));
        step.done = "the volume is back as it was";
    }
    // Windows and widgets of his that are gone come back; ones that appeared go away.
    let gone = |was: &[String], is: &[String]| -> Vec<String> { was.iter().filter(|id| !is.contains(id)).cloned().collect() };
    let (windows_before, windows_after): (Vec<String>, Vec<String>) = (before.windows.iter().map(|w| w.id.clone()).collect(), after.windows.iter().map(|w| w.id.clone()).collect());
    let (widgets_before, widgets_after): (Vec<String>, Vec<String>) = (before.widgets.iter().map(|w| w.id.clone()).collect(), after.widgets.iter().map(|w| w.id.clone()).collect());
    let closed_windows = gone(&windows_before, &windows_after);
    let closed_widgets = gone(&widgets_before, &widgets_after);
    if !closed_windows.is_empty() || !closed_widgets.is_empty() {
        step.windows = before.windows.iter().filter(|w| closed_windows.contains(&w.id)).cloned().collect();
        step.widgets = before.widgets.iter().filter(|w| closed_widgets.contains(&w.id)).cloned().collect();
        step.done = if closed_windows.len() + closed_widgets.len() == 1 { "it is back" } else { "they are back" };
    }
    for id in gone(&windows_after, &windows_before) {
        step.calls.push(("close_native_window", json!({ "id": id })));
        step.done = "it is gone again";
    }
    for id in gone(&widgets_after, &widgets_before) {
        // (A widget that lives in a window of his goes with that window.)
        if !after.windows.iter().any(|w| w.widgets.contains(&id)) {
            step.calls.push(("remove_widget", json!({ "id": id })));
            step.done = "it is gone again";
        }
    }
    // A panel that came up (the radar, the disk map, the Earth) closes again.
    for title in after.panels.iter().filter(|title| !before.panels.contains(title)) {
        step.calls.push(("hud_board", json!({ "action": "close", "target": title })));
        step.done = "it is gone again";
    }
    // The interface: everything that is saved with it.
    if before.interface != after.interface {
        let (was, is) = (&before.interface, &after.interface);
        step.done = if was.span_all_monitors != is.span_all_monitors || was.fullscreen != is.fullscreen || was.background_all_monitors != is.background_all_monitors {
            "the board is as it was"
        } else if was.hud_palette != is.hud_palette {
            "the theme is as it was"
        } else if was.orb_board_pos != is.orb_board_pos || was.orb_aside != is.orb_aside {
            "I am back where I was"
        } else {
            "the interface is as it was"
        };
        (step.interface, step.made) = (Some(was.clone()), Some(is.clone()));
    }
    // What the window shows but the settings do not hold.
    if tool == "configure_interface" {
        // (And the requests of the moment: tonight's night mode, subtitles, lyrics, guests.)
        for key in ["core_view", "feature_lab", "theme_studio", "mixer_view", "text_console", "history", "night_now", "subtitles", "lyrics", "voice_guest"] {
            if let Some(on) = args.get(key).and_then(Value::as_bool) {
                step.calls.push(("configure_interface", json!({ key: !on })));
                if step.done.is_empty() {
                    step.done = "it is as it was";
                }
            }
        }
    }
    match (tool, action) {
        // (Where Sir's windows stood, and which filled its screen: `keep_the_desk`.)
        ("control_audio_mixer", "duck") => {
            let on = args["on"] != false;
            step.calls.push(("control_audio_mixer", json!({ "action": "duck", "who": args["who"], "on": !on })));
            step.done = if on { "the music stays as it is" } else { "the music goes down for a voice again" };
        }
        // ("Mute me in Discord for two minutes".)
        (crate::call_mode::TOOL, _) if args["mute"].is_boolean() => {
            let mute = args["mute"] == true;
            let mut back = json!({ "app": args["app"], "mute": !mute });
            if let Some(deaf) = args["deaf"].as_bool() {
                back["deaf"] = (!deaf).into();
            }
            step.calls.push((crate::call_mode::TOOL, back));
            step.done = if mute { "they hear you again" } else { "you're muted again" };
        }
        ("pc_warnings", "on" | "off") => {
            step.calls.push(("pc_warnings", json!({ "action": if action == "on" { "off" } else { "on" }, "what": args["what"] })));
            step.done = if action == "on" { "those warnings are off again" } else { "I warn you again" };
        }
        ("close_application", _) if said.starts_with("Closed ") => {
            // ("Close it": the program he found, by the name he told.)
            let told = said["Closed ".len()..].split(" (").next().unwrap_or("").trim_end_matches('.');
            let named = args["app_name"].as_str().filter(|app| !crate::focus::is_pronoun(app));
            if let Some(app) = named.or(Some(told).filter(|app| crate::intents::known_app(app))) {
                step.calls.push(("open_application", json!({ "app_name": app })));
                step.done = "it is open again";
            }
        }
        ("control_music", "pause" | "stop_all") => {
            step.calls.push(("control_music", json!({ "action": "resume" })));
            step.done = "the music plays again";
        }
        ("control_music", "resume") => {
            step.calls.push(("control_music", json!({ "action": "pause" })));
            step.done = "the music is paused again";
        }
        ("control_music", "play" | "play_from_playlist" | "pick_music") if said.contains("laying") || said.starts_with("Resumed") => {
            step.calls.push(("control_music", json!({ "action": "pause" })));
            step.done = "the music is paused";
        }
        ("control_music", "set_repeat") if args["state"] != "off" => {
            step.calls.push(("control_music", json!({ "action": "set_repeat", "state": "off" })));
            step.done = "it plays only once again";
        }
        (crate::smart_home::TOOL, "on" | "off") => {
            step.calls.push((crate::smart_home::TOOL, json!({ "action": if action == "on" { "off" } else { "on" }, "target": args["target"] })));
            step.done = "it is switched back";
        }
        ("control_music", "next_track") => {
            step.calls.push(("control_music", json!({ "action": "previous_track" })));
            step.done = "the previous song is back";
        }
        ("control_music", "previous_track") => {
            step.calls.push(("control_music", json!({ "action": "next_track" })));
            step.done = "the song is back";
        }
        ("edit_file_surgical" | "create_or_overwrite_file", _) => {
            // (That file, whichever he has looked at since.)
            step.calls.push(("undo_last_file_edit", after.file.as_ref().map_or(json!({}), |file| json!({ "file_path": file.to_string_lossy() }))));
            step.done = "that edit is undone";
        }
        // The board he took down (a named block is not the board; "no board up" took down nothing).
        ("hud_board", "close" | "close_board" | "clear" | "clear_view" | "clear_board") if said.contains("Board closed") || said.contains("and the board") => {
            step.calls.push(("hud_board", json!({ "action": "restore" })));
            step.done = "the board is back";
        }
        // The kit (2026-11-13): what it changed is taken back by its own tools.
        ("monitor_brightness", "off") => {
            step.calls.push(("monitor_brightness", json!({ "action": "on", "monitors": args["monitors"] })));
            step.done = if args["monitors"] == "all" { "the screens are on again" } else { "it is lit again" };
        }
        ("monitor_brightness", "set" | "step") => {
            step.calls.push(("monitor_brightness", json!({ "action": "back" })));
            step.done = "the monitors are as bright as they were";
        }
        ("control_jai_lifecycle", "mute_tts") => {
            step.calls.push(("control_jai_lifecycle", json!({ "action": "unmute_tts" })));
            step.done = "my voice is back";
        }
        ("notebook", "add") => {
            step.calls.push(("notebook", json!({ "action": "delete_last" })));
            step.done = "that note is gone";
        }
        (crate::processor_share::TOOL, _) if args["share"] != "normal" => {
            step.calls.push((crate::processor_share::TOOL, json!({ "program": args["program"], "share": "normal" })));
            step.done = "it has its normal share again";
        }
        ("focus_mode", "start") => {
            step.calls.push(("focus_mode", json!({ "action": "stop" })));
            step.done = "the focus session is over";
        }
        ("sleep_timer", "set") => {
            step.calls.push(("sleep_timer", json!({ "action": "cancel" })));
            step.done = "the sleep timer is off";
        }
        ("school_day", "homework_add") => {
            step.calls.push(("school_day", json!({ "action": "homework_drop", "key": crate::kit_school::noted_last() })));
            step.done = "that homework is gone";
        }
        ("school_day", "homework_drop") => {
            step.calls.push(("school_day", json!({ "action": "homework_back" })));
            step.done = "that homework is back";
        }
        ("school_day", "homework_done") => {
            step.calls.push(("school_day", json!({ "action": "homework_open" })));
            step.done = "that homework is open again";
        }
        ("whenever_rule", "add") => {
            step.calls.push(("whenever_rule", json!({ "action": "remove", "last": true })));
            step.done = "that rule is gone";
        }
        ("whenever_rule", "remove") => {
            step.calls.push(("whenever_rule", json!({ "action": "back" })));
            step.done = if args["all"] == true { "your rules are back" } else { "that rule is back" };
        }
        // An order he put off ("play music in one minute"): dropped again.
        ("scheduled_order", "set") => {
            step.calls.push(("scheduled_order", json!({ "action": "cancel", "which": "last" })));
            step.done = "that order is no longer planned";
        }
        // One carried out for a while ("make the HUD red for an hour"): its own way back, now
        // (it says what it took back), and its end no longer planned.
        ("scheduled_order", "for") => {
            step = Step::empty();
            step.calls.push(("scheduled_order", json!({ "action": "back_now" })));
        }
        ("subtitle_place", "set") => {
            step.calls.push(("subtitle_place", json!({ "action": "back" })));
            step.done = "the subtitles are back where they were";
        }
        // A reminder he just set ("Reminder #7 set …"): cancelled by its number.
        ("reminders", "set" | "add" | "create" | "before") => {
            if let Some(id) = said.strip_prefix("Reminder #").and_then(|rest| rest.split(' ').next()).filter(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_digit())) {
                step.calls.push(("reminders", json!({ "action": "cancel", "id": id })));
                step.done = "that reminder is cancelled";
            }
        }
        // His alarms, his reminders and his calendar, as they stood before that order.
        ("set_smart_morning_alarm", action) if !matches!(action, "list" | "snooze" | "stop" | "bring_back") && (said.starts_with("Alarm") || said.starts_with("Cancelled ") && !said.starts_with("Cancelled 0 ")) => {
            step.calls.push(("set_smart_morning_alarm", json!({ "action": "bring_back" })));
            step.done = "your alarms are as they were";
        }
        ("reminders", "move" | "change" | "reschedule" | "cancel" | "delete" | "remove") if said.starts_with("Reminder #") || said.starts_with("Cancelled ") => {
            step.calls.push(("reminders", json!({ "action": "bring_back" })));
            step.done = "your reminders are as they were";
        }
        ("create_calendar_event" | "modify_or_delete_calendar_event", _) if action != "bring_back" && crate::pim::changed() => {
            step.calls.push(("modify_or_delete_calendar_event", json!({ "action": "bring_back" })));
            step.done = "your calendar is as it was";
        }
        // How he listens: back to the mode before.
        ("set_listening_mode", _) => {
            if let Some(mode) = said.split("[was: ").nth(1).and_then(|rest| rest.split(']').next()) {
                step.calls.push(("set_listening_mode", json!({ "mode": mode })));
                step.done = "I listen as I did before";
            }
        }

        ("pc_helper", "theme") => {
            // (Dark already: nothing was changed.)
            if let Some(dark) = args["dark"].as_bool().filter(|_| said.contains(" now, Sir")) {
                let was = said.split("[was: ").nth(1).and_then(|rest| rest.split(']').next());
                step.calls.push(("pc_helper", was.map_or_else(|| json!({ "action": "theme", "dark": !dark }), |was| json!({ "action": "theme", "scheme": was }))));
                step.done = "the colours are back as they were";
            }
        }
        ("pc_helper", "awake") => {
            step.calls.push(("pc_helper", json!({ "action": "awake_off" })));
            step.done = "the PC may sleep again";
        }
        ("take_dictation", "start") => {
            step.calls.push(("take_dictation", json!({ "action": "stop" })));
            step.done = "dictation is off";
        }
        // (A snippet that replaced an older one of its name is not taken back by deleting it.)
        ("type_snippet", "save") if !said.contains("\" replaced (") => {
            if let Some(name) = args["name"].as_str().filter(|n| !n.is_empty()) {
                step.calls.push(("type_snippet", json!({ "action": "delete", "name": name })));
                step.done = "that snippet is forgotten again";
            }
        }
        // A fact he stored or corrected (2026-11-08: "Call me Earth." became the user_title).
        ("put_away", "forget") => {
            if let Some(place) = said.strip_prefix("Forgotten: ").and_then(|rest| rest.lines().next()) {
                step.calls.push(("put_away", json!({ "action": "put", "thing": args["thing"], "said": place.trim_end_matches('.') })));
                step.done = "I know where it is again";
            }
        }
        ("remember_fact" | "delete_memory", _) => {
            if let Some(call) = memory_way_back(said) {
                step.calls.push(call);
                step.done = "your memory is as it was";
            }
        }
        _ => {}
    }
    step.takes_something_back().then_some(step)
}

/// The call that takes a change of his memory back: a new fact is deleted, a corrected one gets its
/// old value (and kind) again, a forgotten one is known again. None for anything else ("Kept memory
/// …" changed nothing).
fn memory_way_back(said: &str) -> Option<(&'static str, Value)> {
    let line = said.lines().next()?.trim();
    if let Some(rest) = line.strip_prefix("Stored memory '") {
        let key = rest.split('\'').next().filter(|k| !k.is_empty())?;
        return Some(("delete_memory", json!({ "id_or_key": key })));
    }
    if let Some((key, rest)) = line.strip_prefix("Deleted memory '").and_then(|rest| rest.split_once("' [")) {
        let (kind, value) = rest.split_once("]: ")?;
        let (category, importance) = kind.split_once(", ")?;
        return Some(("remember_fact", json!({ "key": key, "value": value, "category": category, "importance": importance.parse::<i64>().ok()?, "restore": true })));
    }
    let rest = line.strip_prefix("Updated memory '")?;
    let (key, rest) = rest.split_once('\'')?;
    let rest = rest.strip_prefix(" (was: \"")?;
    // `<old>" [<category>, <importance>]): <new>`, or `<old>"): <new>` without the kind (the
    // new value may hold anything, so only what comes before the first "]): " is read).
    let kinded = rest.find("]): ").and_then(|end| rest[..end].rfind("\" [").map(|i| (&rest[..i], &rest[i + 3..end])));
    let (old, kind) = match kinded {
        Some((old, kind)) => (old, Some(kind)),
        None => (rest.split("\"): ").next()?, None),
    };
    let mut args = json!({ "key": key, "value": old, "restore": true });
    if let Some((category, importance)) = kind.and_then(|k| k.split_once(", ")) {
        args["category"] = json!(category.trim());
        if let Ok(n) = importance.trim().parse::<i64>() {
            args["importance"] = json!(n);
        }
    }
    Some(("remember_fact", args))
}

/// Keeps `step` as the one "undo that" takes (not while an undo is under way: what its own
/// calls change is the undo, not a new step).
pub fn keep(step: Step) {
    if UNDOING.load(Ordering::Acquire) {
        return;
    }
    LAST.lock().unwrap_or_else(|e| e.into_inner()).keep(step);
    JUST_KEPT.store(true, Ordering::Release);
}

/// The last thing he did is the kept step, and it was a moment ago ("cancel that").
pub fn just_did() -> bool {
    LAST_IS_KEPT.load(Ordering::Acquire) && kept_for().is_some_and(|age| age < Duration::from_secs(90))
}

/// The step "undo that" takes now, if there is one fresh enough.
pub fn take() -> Option<Step> {
    LAST.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// The step "that's not what I said" takes: only one from the last `max` (the request he just
/// misheard), never an older change.
pub fn take_within(max: Duration) -> Option<Step> {
    LAST.lock().unwrap_or_else(|e| e.into_inner()).take_within(max)
}

/// What a kept step would take back is over already (a recording he stopped by word): "undo that" is
/// not said of it any more.
pub fn forget(over: impl Fn(&Step) -> bool) {
    LAST.lock().unwrap_or_else(|e| e.into_inner()).0.take_if(|(step, _)| over(step));
}

/// How long ago the kept step was made, while one is kept and fresh (the [ UNDO ] chip shows
/// for a few seconds after a change).
pub fn kept_for() -> Option<Duration> {
    LAST.lock().unwrap_or_else(|e| e.into_inner()).0.as_ref().map(|(_, at)| at.elapsed()).filter(|age| *age < FRESH)
}

/// For his next start (`goes_on`): "undo that" still means the last change.
pub fn stands() -> Option<Value> {
    kept_for()?;
    LAST.lock().unwrap_or_else(|e| e.into_inner()).0.as_ref().map(|(step, at)| json!({ "step": step.kept(), "at": crate::goes_on::clock::of(*at) }))
}

pub fn take_up(was: Value) {
    if let Some((step, at)) = Step::of(&was["step"]).zip(was["at"].as_i64()) {
        LAST.lock().unwrap_or_else(|e| e.into_inner()).0 = Some((step, crate::goes_on::clock::at(at)));
    }
}

/// Marks the start and the end of an undo.
pub fn set_undoing(on: bool) {
    UNDOING.store(on, Ordering::Release);
}

/// How long the windows take to where an order sends them.
const ARRIVES: Duration = Duration::from_millis(1200);
/// Orders whose windows are still on their way: what they changed is not known yet.
static ON_THEIR_WAY: AtomicUsize = AtomicUsize::new(0);

/// After an order that moves Sir's windows (`was`: how they stood before it): once they have
/// arrived, what it changed of them is its way back. It changed nothing: the change before stays
/// the last one. (Two such orders in one sentence are one change; one of another kind that came
/// meanwhile is "that".) Full screen, which `args` asked for, goes back at that very window.
pub fn keep_the_desk(was: Vec<crate::aside::Stands>, args: &Value) {
    use crate::winctl::WindowAction;
    if was.is_empty() || UNDOING.load(Ordering::Acquire) {
        return;
    }
    let screen = match args["action"].as_str().and_then(WindowAction::parse) {
        Some(WindowAction::Fullscreen) => Some(("exit_fullscreen", "it is a window again")),
        Some(WindowAction::ExitFullscreen) => Some(("fullscreen", "it fills the screen again")),
        _ => None,
    };
    let since = || LAST.lock().unwrap_or_else(|e| e.into_inner()).0.as_ref().map(|(_, at)| *at);
    let before = since();
    ON_THEIR_WAY.fetch_add(1, Ordering::AcqRel);
    tokio::spawn(async move {
        tokio::time::sleep(ARRIVES).await;
        let left = crate::aside::off_the_window(crate::aside::standing).await.unwrap_or_default();
        let back = match screen {
            Some((action, done)) => crate::aside::switched(&was, &left).map(|window| (done, "window_management", json!({ "action": action, "window": window }))),
            None => (!crate::aside::changed(&was, &left).is_empty()).then(|| ("the windows are back where they were", "move_window_to_monitor", json!({ "back": was, "left": left }))),
        };
        if let Some((done, tool, args)) = back.filter(|_| since() == before) {
            keep(Step { done, calls: vec![(tool, args)], ..Step::empty() });
        }
        ON_THEIR_WAY.fetch_sub(1, Ordering::AcqRel);
    });
}

/// "Undo that" right behind such an order waits until it is known what it did.
pub async fn arrived() {
    let asked = Instant::now();
    while ON_THEIR_WAY.load(Ordering::Acquire) > 0 && asked.elapsed() < ARRIVES * 2 {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// How long ago he last did something.
pub fn last_done() -> Option<Duration> {
    DONE.lock().unwrap_or_else(|e| e.into_inner()).last().map(|(at, _)| at.elapsed())
}

/// How many of his last actions are kept for "what did you just do?", and how many it tells.
const DONE_KEPT: usize = 12;
const DONE_TOLD: usize = 3;

/// His last actions, the latest last: when, and what the tool said of it.
static DONE: Mutex<Vec<(Instant, String)>> = Mutex::new(Vec::new());

/// An action went through (never a read): what its tool said, as it can be read out. (The calls
/// of an undo are the undo; it is noted once, by itself.)
pub fn note_done(said: &str) {
    if UNDOING.load(Ordering::Acquire) || changed_nothing(said) {
        return;
    }
    LAST_IS_KEPT.store(JUST_KEPT.swap(false, Ordering::AcqRel), Ordering::Release);
    let line = plain(said);
    if line.is_empty() {
        return;
    }
    let mut done = DONE.lock().unwrap_or_else(|e| e.into_inner());
    if done.len() >= DONE_KEPT {
        done.remove(0);
    }
    done.push((Instant::now(), line));
}

/// What a tool says when it moved nothing: never told as something he did (2026-11-07: "Did you
/// close the mixer?" was answered "Just now: No block 'mixer' is open").
fn changed_nothing(said: &str) -> bool {
    let first = said.lines().next().unwrap_or("").trim();
    const OPENINGS: &[&str] = &["No block", "No widget", "No window", "No open window", "Nothing ", "Noted, not carried out", "Nothing was done", "Not carried out"];
    OPENINGS.iter().any(|opening| first.starts_with(opening)) || first.contains(" already ") || first.contains(" isn't open") || first.contains(" isn't running") || first.starts_with("Shall I ")
}

/// A window's id as Sir would name it ("drive_space"; "window_2" has no name to speak of).
fn window_name(id: &str) -> String {
    if id.is_empty() || id.strip_prefix("window_").is_some_and(|n| n.chars().all(|c| c.is_ascii_digit())) {
        "a window".to_string()
    } else {
        format!("the {} window", id.replace('_', " "))
    }
}

/// A widget's id as Sir would name it ("timer_300", "note_1794004337503_3").
fn widget_name(id: &str) -> &'static str {
    match id.split('_').next().unwrap_or("") {
        "note" => "a note",
        "timer" => "a timer",
        "stopwatch" => "a stopwatch",
        "checklist" => "a checklist",
        _ if id.ends_with("chart") => "a chart",
        _ if id.ends_with("list") => "a list",
        _ => "a widget",
    }
}

/// The first sentence of what a tool said, fit to be told: no asides in brackets ("window(s)",
/// sizes, how to detach it), no ids, cut at a word.
pub(crate) fn plain(said: &str) -> String {
    const LONGEST: usize = 120;
    // "Created widget 'id' (Checklist, "Shopping list") in the widgets panel of the HUD."
    for (opening, told) in [("Created widget '", "Added"), ("Updated widget '", "Updated")] {
        if let Some(title) = said.strip_prefix(opening).and_then(|rest| rest.split('"').nth(1)) {
            return format!("{told} {title}");
        }
    }
    let mut depth = 0usize;
    let mut flat = String::new();
    for c in said.lines().next().unwrap_or("").chars() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            c if depth == 0 => flat.push(c),
            _ => {}
        }
    }
    let first = flat.split(". ").next().unwrap_or("").trim().trim_end_matches('.').trim();
    let told = if let Some(rest) = first.strip_prefix("Opened window '").or_else(|| first.strip_prefix("Opened native window '")) {
        format!("Opened {}", window_name(rest.split('\'').next().unwrap_or("")))
    } else if let Some(id) = first.strip_prefix("Closed 1 window: ") {
        format!("Closed {}", window_name(id.trim()))
    } else if let Some((count, ids)) = first.strip_prefix("Closed ").and_then(|rest| rest.split_once(" window: ")) {
        format!("Closed {count} windows: {}", ids.replace('_', " "))
    } else if let Some(what) = first.strip_prefix("Undone: ") {
        format!("Took the last change back: {what}")
    } else if let Some(id) = first.strip_prefix("Removed widget '") {
        format!("Removed {}", widget_name(id.trim_end_matches('\'')))
    } else if let Some(what) = first.strip_prefix("Interface updated: ").or_else(|| first.strip_prefix("Interface layout: ")) {
        // "Interface updated: theme Stark Gold": the change, not the machinery around it.
        let mut letters = what.chars();
        letters.next().map_or(String::new(), |c| c.to_uppercase().chain(letters).collect())
    } else {
        first.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    if told.chars().count() <= LONGEST {
        return told;
    }
    let cut: String = told.chars().take(LONGEST).collect();
    cut.rsplit_once(' ').map_or(cut.as_str(), |(kept, _)| kept).trim_end_matches([',', ';', ':', ' ']).to_string()
}

/// "What did you just do?": his last actions, the latest first.
pub fn report_done() -> String {
    let done = DONE.lock().unwrap_or_else(|e| e.into_inner());
    told(&done.iter().rev().take(DONE_TOLD).map(|(at, said)| (at.elapsed(), said.as_str())).collect::<Vec<_>>())
}

/// "Did you mute Discord?": what he lately did to it, from the same record ("mixer" for "did you
/// close the mixer?").
pub fn report_about(about: &str) -> String {
    let about = about.trim();
    let wanted = about.to_lowercase();
    let done = DONE.lock().unwrap_or_else(|e| e.into_inner());
    let hits = done.iter().rev().filter(|(_, said)| said.to_lowercase().contains(&wanted)).take(DONE_TOLD).map(|(at, said)| (at.elapsed(), said.as_str())).collect::<Vec<_>>();
    if hits.is_empty() {
        let name = if crate::apps::find_spec(about).is_some() || crate::appindex::is_known(about) { crate::apps::display_name(about) } else { format!("The {about}") };
        return format!("No, Sir. {name} isn't among the last things I did.");
    }
    told(&hits)
}

fn told(done: &[(Duration, &str)]) -> String {
    let when = |ago: Duration| match ago.as_secs() {
        0..=59 => "Just now".to_string(),
        60..=119 => "A minute ago".to_string(),
        120..=3599 => format!("{} minutes ago", ago.as_secs() / 60),
        3600..=7199 => "An hour ago".to_string(),
        secs => format!("{} hours ago", secs / 3600),
    };
    if done.is_empty() {
        return "Nothing so far, Sir: I have not changed anything in this session.".to_string();
    }
    // One "just now" for everything of the same minute (2026-11-07: "Just now: … Just now: …").
    let mut groups: Vec<(String, Vec<&str>)> = Vec::new();
    for (ago, said) in done {
        let label = when(*ago);
        match groups.last_mut() {
            Some((last, items)) if *last == label => items.push(said),
            _ => groups.push((label, vec![*said])),
        }
    }
    groups.iter().map(|(label, items)| format!("{label}: {}.", listed(items))).collect::<Vec<_>>().join(" ")
}

/// "Removed a chart", "Closed the drive space window" → "Removed a chart and closed the drive
/// space window": a verb after the first is lowercased, a name ("Discord muted") stays.
fn listed(items: &[&str]) -> String {
    const IRREGULAR: &[&str] = &["Took", "Set", "Put", "Made", "Sent", "Shut", "Hid", "Ran", "Brought", "Gave", "Kept", "Left", "Went", "Undid", "Began", "Wrote"];
    let lowered = |said: &str| -> String {
        let first = said.split_whitespace().next().unwrap_or("");
        if first.ends_with("ed") || IRREGULAR.contains(&first) {
            let mut letters = said.chars();
            letters.next().map_or(String::new(), |c| c.to_lowercase().chain(letters).collect())
        } else {
            said.to_string()
        }
    };
    match items {
        [] => String::new(),
        [only] => only.to_string(),
        [first, rest @ ..] => {
            let mut parts = vec![first.to_string()];
            parts.extend(rest.iter().map(|said| lowered(said)));
            let last = parts.pop().unwrap_or_default();
            format!("{} and {last}", parts.join(", "))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the kit changes has its way back, and so have the requests of the moment.
    #[test]
    fn the_kits_changes_and_the_requests_of_the_moment_are_taken_back() {
        let s = snapshot();
        let back = |tool: &str, args: Value| way_back(tool, &args, "", &s, &s).map(|step| (step.calls, step.done));
        assert_eq!(back("monitor_brightness", json!({"action": "set", "level": 40})), Some((vec![("monitor_brightness", json!({"action": "back"}))], "the monitors are as bright as they were")));
        // Sir's own programs: closed by "it" as well.
        let told = |tool: &str, args: Value, said: &str| way_back(tool, &args, said, &s, &s).map(|step| step.calls);
        let opens = |app: &str| Some(vec![("open_application", json!({ "app_name": app }))]);
        assert_eq!(told("close_application", json!({"app_name": "discord"}), "Closed Discord."), opens("discord"));
        assert_eq!(told("close_application", json!({"app_name": "it"}), "Closed Discord."), opens("Discord"));
        assert_eq!(told("close_application", json!({"app_name": "it"}), "Closed Discord (3 process(es), 1 terminated forcefully)."), opens("Discord"));
        for (app, said) in [("it", "Closed 2 File Explorer window(s)."), ("it", "closed the tab in 'News'"), ("discord", "Restarted Discord."), ("discord", "Discord is still open, Sir. It may be asking whether to save.")] {
            assert_eq!(told("close_application", json!({ "app_name": app }), said), None, "{said}");
        }
        for (action, said) in [("fullscreen", "Put 'Notes' in full screen."), ("minimize", "minimised 'Notes'")] {
            assert_eq!(told("window_management", json!({ "action": action }), said), None, "what became of the windows is seen once they stand");
        }
        assert_eq!(back("notebook", json!({"action": "add", "text": "x"})), Some((vec![("notebook", json!({"action": "delete_last"}))], "that note is gone")));
        assert_eq!(back("sleep_timer", json!({"action": "set", "minutes": 30})), Some((vec![("sleep_timer", json!({"action": "cancel"}))], "the sleep timer is off")));
        assert_eq!(back("whenever_rule", json!({"action": "add"})), Some((vec![("whenever_rule", json!({"action": "remove", "last": true}))], "that rule is gone")));
        assert_eq!(back("whenever_rule", json!({"action": "remove", "number": 2})), Some((vec![("whenever_rule", json!({"action": "back"}))], "that rule is back")));
        let homework = |action: &str| back("school_day", json!({ "action": action })).map(|(calls, done)| (calls[0].1["action"].as_str().unwrap().to_string(), done));
        assert_eq!(homework("homework_add"), Some(("homework_drop".into(), "that homework is gone")));
        assert_eq!(homework("homework_drop"), Some(("homework_back".into(), "that homework is back")));
        assert_eq!(homework("homework_done"), Some(("homework_open".into(), "that homework is open again")));
        assert_eq!(back("scheduled_order", json!({"action": "set", "order": "play music", "in_s": 60})), Some((vec![("scheduled_order", json!({"action": "cancel", "which": "last"}))], "that order is no longer planned")));
        assert_eq!(back("scheduled_order", json!({"action": "list"})), None);
        assert_eq!(back("type_snippet", json!({"action": "save", "name": "address"})).map(|(calls, _)| calls), Some(vec![("type_snippet", json!({"action": "delete", "name": "address"}))]));
        // Looking takes nothing back, nor does typing.
        assert_eq!(back("notebook", json!({"action": "show"})), None);
        assert_eq!(back("monitor_brightness", json!({"action": "off", "monitors": "all"})), Some((vec![("monitor_brightness", json!({"action": "on", "monitors": "all"}))], "the screens are on again")));
        assert_eq!(back("monitor_brightness", json!({"action": "status"})), None);
        assert_eq!(back("type_snippet", json!({"action": "type", "name": "address"})), None);
        // Guest mode and tonight's night mode are requests of the moment.
        assert_eq!(back("configure_interface", json!({"voice_guest": true})).map(|(calls, _)| calls), Some(vec![("configure_interface", json!({"voice_guest": false}))]));
        assert_eq!(back("configure_interface", json!({"night_now": false})).map(|(calls, _)| calls), Some(vec![("configure_interface", json!({"night_now": true}))]));
    }

    fn snapshot() -> Snapshot {
        Snapshot { interface: InterfaceSettings::default(), windows: Vec::new(), widgets: Vec::new(), volume_changes: 0, volume_undoable: false, panels: Vec::new(), file: None }
    }

    #[test]
    fn a_change_for_a_while_has_its_own_way_back() {
        // What can last a while: states, not what happens once.
        for (tool, args) in [("configure_interface", json!({"hud_palette": "red"})), ("open_jai_view", json!({"view": "radar"})), ("control_audio_mixer", json!({"action": "set_app", "app": "discord", "level": 20})), ("control_music", json!({"action": "pause"})), ("monitor_brightness", json!({"action": "set", "level": 30}))] {
            assert!(has_way_back(tool, &args), "{tool} {args}");
        }
        for (tool, args) in [("close_application", json!({"app_name": "discord"})), ("control_music", json!({"action": "pick_music", "style": "jazz"})), (crate::larger_mind::TOOL, json!({"use": "small"})), (crate::room_camera::TOOL, json!({"action": "stop"}))] {
            assert!(has_way_back(tool, &args), "{tool} {args}");
        }
        let back = way_back("pc_helper", &json!({"action": "theme", "dark": true}), "KDE is dark now, Sir. [was: Mine]", &snapshot(), &snapshot()).expect("a way back");
        assert_eq!(back.calls, vec![("pc_helper", json!({"action": "theme", "scheme": "Mine"}))]);
        assert!(has_way_back("pc_helper", &json!({"action": "awake"})) && !has_way_back("pc_helper", &json!({"action": "awake_off"})));
        assert!(has_way_back(crate::music_memory::TOOL, &json!({"action": "never"})) && !has_way_back(crate::music_memory::TOOL, &json!({"action": "forget"})));
        assert!(!has_way_back("close_application", &json!({"app_name": "it"})) && !has_way_back(crate::larger_mind::TOOL, &json!({"use": "status"})) && !has_way_back(crate::room_camera::TOOL, &json!({"action": "look"})));
        assert!(crate::ask_first::weighty("close_application", &json!({"app_name": "discord"})), "a nod closes nothing");
        for (tool, args) in [("notebook", json!({"action": "add"})), ("control_music", json!({"action": "next_track"})), ("reminders", json!({"action": "set"})), ("control_audio_mixer", json!({"action": "list"})), ("scheduled_order", json!({"action": "set"}))] {
            assert!(!has_way_back(tool, &args), "{tool} {args}");
        }
        // An edit is undone in the file that was edited, not in the one looked at since.
        let mut after = snapshot();
        after.file = Some("/home/max/notes.txt".into());
        let step = way_back("edit_file_surgical", &json!({}), "", &snapshot(), &after).expect("a way back");
        assert_eq!(step.calls, vec![("undo_last_file_edit", json!({"file_path": "/home/max/notes.txt"}))]);
        // A panel that came up closes again.
        let mut after = snapshot();
        after.panels = vec!["Network radar"];
        let step = way_back("open_jai_view", &json!({"view": "radar"}), "", &snapshot(), &after).expect("a way back");
        assert_eq!((step.calls, step.done), (vec![("hud_board", json!({"action": "close", "target": "Network radar"}))], "it is gone again"));
        // "Undo that" right after: the order's own way back, now.
        let step = way_back("scheduled_order", &json!({"action": "for", "order": "make the HUD red", "for_s": 3600}), "", &snapshot(), &after).expect("a way back");
        assert_eq!((step.calls, step.interface), (vec![("scheduled_order", json!({"action": "back_now"}))], None));
        // When the hour is over, what Sir changed since stays his.
        let was = InterfaceSettings::default();
        let mut made = was.clone();
        made.hud_palette = "custom:#FF0000".to_string();
        made.opacity = 80;
        let mut now = made.clone();
        now.opacity = 60;
        let back = interface_back(&was, &made, &now).expect("the theme goes back");
        assert_eq!((back.hud_palette, back.opacity), (was.hud_palette.clone(), 60));
        now.hud_palette = "mono".to_string();
        now.opacity = was.opacity;
        assert!(interface_back(&was, &made, &now).is_none(), "nothing of it is left");
        // The emblem stands aside, which is not saved: called back all the same.
        let aside = InterfaceSettings { orb_aside: true, ..was.clone() };
        assert_eq!(interface_back(&was, &aside, &aside), Some(was.clone()));
    }

    #[test]
    fn the_way_back_is_read_off_what_a_call_changed() {
        let before = snapshot();
        // A look change: the settings as they were, said for what they were.
        let mut after = snapshot();
        after.interface.hud_palette = "arc_reactor".to_string();
        let step = way_back("configure_interface", &json!({"hud_palette": "arc_reactor"}), "", &before, &after).expect("a theme change has a way back");
        assert_eq!((step.done, step.interface.as_ref(), step.calls.len()), ("the theme is as it was", Some(&before.interface), 0));
        let mut spanned = snapshot();
        spanned.interface.span_all_monitors = true;
        assert_eq!(way_back("configure_interface", &json!({"span_all_monitors": true}), "", &before, &spanned).unwrap().done, "the board is as it was");
        // The core view lives in the window, not in the settings: the inverse call.
        let step = way_back("configure_interface", &json!({"core_view": true}), "", &before, &snapshot()).unwrap();
        assert_eq!(step.calls, vec![("configure_interface", json!({"core_view": false}))]);
        // A volume change, through whichever tool: the mixer's own one step back.
        let mut louder = snapshot();
        louder.volume_changes = 1;
        assert!(way_back("media_and_volume_control", &json!({"action": "volume_up"}), "", &before, &louder).is_none(), "a change the mixer cannot take back is no step");
        louder.volume_undoable = true;
        let step = way_back("media_and_volume_control", &json!({"action": "volume_up"}), "", &before, &louder).unwrap();
        assert_eq!((step.done, step.calls), ("the volume is back as it was", vec![("control_audio_mixer", json!({"action": "undo_last"}))]));
        // A closed window of his comes back as it stood; an opened one goes away again.
        let window = NativeWindowSpec { id: "drive_space".to_string(), title: "Drive Space".to_string(), ..NativeWindowSpec::default() };
        let mut open = snapshot();
        open.windows.push(window.clone());
        let step = way_back("close_native_window", &json!({"id": "drive_space"}), "", &open, &before).unwrap();
        assert_eq!((step.done, step.windows.len(), step.calls.len()), ("it is back", 1, 0));
        let step = way_back("spawn_native_window", &json!({"live": "drive_space"}), "", &before, &open).unwrap();
        assert_eq!((step.done, step.calls), ("it is gone again", vec![("close_native_window", json!({"id": "drive_space"}))]));
        // The music he stopped plays again; a read changes nothing.
        assert_eq!(way_back("control_music", &json!({"action": "stop_all"}), "", &before, &before).unwrap().calls, vec![("control_music", json!({"action": "resume"}))]);
        assert!(way_back("get_system_status", &json!({}), "", &before, &before).is_none());
        // The board comes back when it was up; "no board up" took nothing down.
        assert_eq!(way_back("hud_board", &json!({"action": "close"}), "Board closed.", &before, &before).unwrap().calls, vec![("hud_board", json!({"action": "restore"}))]);
        assert!(way_back("hud_board", &json!({"action": "close"}), "No board up.", &before, &before).is_none());
        assert!(way_back("hud_board", &json!({"action": "close", "target": "feature lab"}), "Closed: Feature Lab", &before, &before).is_none());
        // Bringing things back and the undo itself are no steps.
        assert!(way_back("spawn_native_window", &json!({"restore": "recent"}), "", &before, &open).is_none());
        assert!(way_back("undo_last_action", &json!({}), "", &open, &before).is_none());
        // His alarms and reminders come back as they stood; one that was only asked about changed nothing.
        let back = |tool: &str, action: &str, said: &str| way_back(tool, &json!({ "action": action }), said, &before, &before).map(|step| (step.calls[0].0, step.calls[0].1["action"].as_str().unwrap().to_string()));
        for (tool, action, said, there) in [
            ("set_smart_morning_alarm", "set", "Alarm set for 07:30 tomorrow, Sir.", true),
            ("set_smart_morning_alarm", "move", "Alarm moved from 07:30 to 08:00 (26.12.).", true),
            ("set_smart_morning_alarm", "cancel", "Cancelled 1 alarm.", true),
            ("set_smart_morning_alarm", "cancel", "Cancelled 0 alarms.", false),
            ("set_smart_morning_alarm", "list", "Alarm: tomorrow at 07:30", false),
            ("reminders", "move", "Reminder #3 moved to tomorrow at 10:00.", true),
            ("reminders", "cancel", "Cancelled reminder #3: call Max", true),
            ("reminders", "cancel", "No reminder like that.", false),
            ("reminders", "list", "Reminder #3 tomorrow at 10:00: call Max", false),
        ] {
            assert_eq!(back(tool, action, said), there.then(|| (tool, "bring_back".to_string())), "{tool} {action} {said}");
        }
    }

    #[test]
    fn his_last_actions_are_told_latest_first_with_their_age() {
        assert!(told(&[]).starts_with("Nothing so far"));
        let said = told(&[(Duration::from_secs(4), "Firefox lowered to 50 %"), (Duration::from_secs(70), "The theme is Stark Gold"), (Duration::from_secs(600), "Done"), (Duration::from_secs(3700), "Older"), (Duration::from_secs(9000), "Oldest")]);
        assert_eq!(said, "Just now: Firefox lowered to 50 %. A minute ago: The theme is Stark Gold. 10 minutes ago: Done. An hour ago: Older. 2 hours ago: Oldest.");
        // Repro (silent session p4, 2026-11-07): "Just now: Removed a chart. Just now: Closed …".
        let said = told(&[(Duration::from_secs(2), "Removed a chart"), (Duration::from_secs(5), "Closed the drive space window"), (Duration::from_secs(9), "Opened the drive space window"), (Duration::from_secs(80), "Discord muted")]);
        assert_eq!(said, "Just now: Removed a chart, closed the drive space window and opened the drive space window. A minute ago: Discord muted.");
        let said = told(&[(Duration::from_secs(2), "Discord muted"), (Duration::from_secs(3), "Took the last change back: the theme")]);
        assert_eq!(said, "Just now: Discord muted and took the last change back: the theme.");
    }

    #[test]
    fn what_moved_nothing_is_not_told_as_done() {
        for said in ["No block 'mixer' is open. Spoken: The mixer isn't open, Sir.", "The master volume is already at 100 %.", "Firefox isn't running, Sir.", tools_refusal()] {
            assert!(changed_nothing(said), "{said}");
        }
        for said in ["Master volume now 90 %.", "Interface updated: Theme Studio closed.", "Removed widget 'note_1'.", "Closed 1 window(s): drive_space."] {
            assert!(!changed_nothing(said), "{said}");
        }
    }

    fn tools_refusal() -> &'static str {
        crate::tools::NOT_CARRIED_OUT
    }

    #[test]
    fn what_he_did_to_one_thing_is_told_alone() {
        // (The record is the process's own: what other tests did may be in it, but never a mute
        // of a made-up program.)
        assert_eq!(report_about("zorblax"), "No, Sir. The zorblax isn't among the last things I did.");
        assert!(report_about("mixer").contains("ixer"));
    }

    #[test]
    fn what_a_tool_said_is_told_in_plain_words() {
        // Repro: the window engine's summary came out whole, cut off inside a bracket.
        let opened = "Opened window 'drive_space' as a block inside the HUD (\"detach it\" gives it its own window) (\"Drive Space\", 640×306) with live drive_space (refreshed every second), 0 widget(s) and 1 content block(s).";
        assert_eq!(plain(opened), "Opened the drive space window");
        assert_eq!(plain("Opened native window 'window_2' (\"Plan\", 640×306)."), "Opened a window");
        assert_eq!(plain("Closed 1 window(s): drive_space."), "Closed the drive space window");
        assert_eq!(plain("Undone: it is gone again. Closed 1 window(s): drive_space."), "Took the last change back: it is gone again");
        assert_eq!(plain("Firefox lowered to 50 %."), "Firefox lowered to 50 %");
        assert_eq!(plain("Interface updated: core view open. Current interface: theme custom."), "Core view open");
        assert_eq!(plain("Interface updated: theme Stark Gold. Current interface: theme stark_gold, accent #ffb800."), "Theme Stark Gold");
        assert_eq!(plain("Interface layout: orb enlarged. Now: audio devices shown."), "Orb enlarged");
        assert_eq!(plain("Closed 3 window(s): a, b, drive_space."), "Closed 3 windows: a, b, drive space");
        assert_eq!(plain("Removed widget 'timer_300'."), "Removed a timer");
        assert_eq!(plain("Removed widget 'note_1794004337503_3'."), "Removed a note");
        assert_eq!(plain("Removed widget 'cpu_load_chart'."), "Removed a chart");
        assert_eq!(plain("Removed widget 'shopping_list'."), "Removed a list");
        assert_eq!(plain("Created widget 'note_17_3' (MarkdownNoteCard, \"Note: buy milk\") in the widgets panel of the HUD."), "Added Note: buy milk");
        assert_eq!(plain("Updated widget 'x' (Checklist, \"Shopping list\")."), "Updated Shopping list");
        // Long lines end at a word.
        let long = plain(&"word ".repeat(60));
        assert!(long.len() <= 120 && long.ends_with("word"), "{long}");
        assert_eq!(plain(""), "");
    }

    #[test]
    fn one_step_is_kept_and_taken_once() {
        let mut slot = Slot(None);
        assert!(slot.take().is_none());
        let step = Step { done: "it is as it was", ..Step::empty() };
        slot.keep(Step { done: "the music plays again", ..Step::empty() });
        slot.keep(step.clone());
        assert_eq!(slot.take().as_ref(), Some(&step), "the latest step, not the first");
        assert!(slot.take().is_none(), "taken back once");
        // A step gone stale is not "that" any more (and it is gone).
        let long_ago = Instant::now().checked_sub(FRESH + Duration::from_secs(1)).expect("the machine has been up long enough");
        slot.0 = Some((step, long_ago));
        assert!(slot.take().is_none() && slot.0.is_none());
    }

    /// "That's not what I said" only takes back the change of the request just misheard.
    #[test]
    fn a_misheard_change_is_taken_within_its_window_only() {
        let mut slot = Slot(None);
        slot.keep(Step { done: "your memory is as it was", ..Step::empty() });
        assert!(slot.take_within(Duration::from_secs(120)).is_some());
        let three_minutes_ago = Instant::now().checked_sub(Duration::from_secs(180)).expect("the machine has been up long enough");
        slot.0 = Some((Step { done: "x", ..Step::empty() }, three_minutes_ago));
        assert!(slot.take_within(Duration::from_secs(120)).is_none(), "an older change stays");
    }

    /// Repro (jai.log, 2026-11-08 23:3x): "Call me Earth." — misheard over JAI's voice —
    /// overwrote the seed "Always address the user respectfully as 'Sir'." (persona, 10) with
    /// "Sir should be addressed as Earth.", and nothing could take it back.
    #[test]
    fn a_remembered_fact_is_taken_back() {
        let said = "Updated memory 'user_title' (was: \"Always address the user respectfully as 'Sir'.\" [persona, 10]): Sir should be addressed as Earth.";
        assert_eq!(
            memory_way_back(said),
            Some(("remember_fact", json!({"key": "user_title", "value": "Always address the user respectfully as 'Sir'.", "restore": true, "category": "persona", "importance": 10})))
        );
        let step = way_back("remember_fact", &json!({"key": "user_title", "value": "Sir should be addressed as Earth."}), said, &snapshot(), &snapshot()).expect("a way back");
        assert_eq!(step.calls.len(), 1);
        assert_eq!(step.calls[0].0, "remember_fact");
        // The restoring call is no new change of its own.
        assert!(way_back("remember_fact", &step.calls[0].1, "Updated memory 'user_title' (was: \"x\"): y", &snapshot(), &snapshot()).is_none());
        // Older results without the kind, new facts, and facts that stayed.
        assert_eq!(memory_way_back("Updated memory 'coffee' (was: \"black\"): with milk"), Some(("remember_fact", json!({"key": "coffee", "value": "black", "restore": true}))));
        assert_eq!(memory_way_back("Stored memory 'user_title' [persona]: Sir should be addressed as Earth."), Some(("delete_memory", json!({"id_or_key": "user_title"}))));
        assert_eq!(memory_way_back("Kept memory 'coffee' [preference]: black"), None);
        // A new value with brackets of its own does not confuse the old one.
        assert_eq!(
            memory_way_back("Updated memory 'k' (was: \"old\" [fact, 5]): new \"x\" [y]): z").map(|(_, a)| a["value"].clone()),
            Some(json!("old"))
        );
    }
}
