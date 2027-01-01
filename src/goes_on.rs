//! What goes on after a restart. A new version restarts him at once, whatever he is in the middle of (Sir, 2026-12-31),
//! and a start used to know nothing of it: "mute Discord for ten minutes" muted it for good, "tell me when the download
//! is done" was forgotten, and told not to listen he listened again. Every few seconds he looks at what stands for a
//! while (`PARTS`), writes it down where it has changed, and his next start takes it up with the time that is left.
//!
//! Only a moment's absence goes on (`SHORT`): started by hand hours later he begins anew. Only what was muted for a
//! while comes to its end however long he was gone (`ALWAYS`). Orders for later keep themselves (`later`), and so do the
//! guests' page (`party_guests`), his timers and his lists (`widgets`).

use crate::crash_guard::lock;
use crate::tools::ToolContext;
use serde::{de::DeserializeOwned, Serialize};
use serde_json::{json, Map, Value};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tracing::info;

const KIND: &str = "goes_on";
/// So long he may have been gone for it to go on (ms).
pub const SHORT: i64 = 10 * 60_000;
/// How often he looks, and how often he writes that he is there while anything stands (ms).
const LOOK: Duration = Duration::from_secs(3);
const THERE: i64 = 60_000;
const ALWAYS: &[&str] = &["mutes"];
/// What changes at every look (a film's place, a command's output): written with the next "there" only, and as he quits.
const RESTLESS: &[&str] = &["windows", "tv page"];
/// What is back only once a window, a call or the TV is there: until then, for a minute, it counts as standing, or a
/// second restart would lose it.
const COMES_LATER: &[&str] = &["tv sound", "discord", "call", "recording"];
static COMING: Mutex<Option<(Instant, Map<String, Value>)>> = Mutex::new(None);

/// One of them: its name, what stands of it now (None: nothing), and how it is taken up.
type Part = (&'static str, fn(&ToolContext) -> Option<Value>, fn(&ToolContext, Value));

/// One whose whole state lies in a slot.
macro_rules! slot {
    ($name:literal, $slot:path) => {
        ($name, |_| of(&$slot), |_, was| into(&$slot, was))
    };
}

/// In the order they are taken up: how he hears first.
const PARTS: &[Part] = &[
    ("ears", |_| crate::listening_lock::stands(), |_, was| crate::listening_lock::take_up(was)),
    ("standby", |_| crate::lifecycle::is_sleeping().then_some(Value::Null), |_, _| sleep_on()),
    ("headset", |_| crate::headset::stands(), |_, was| crate::headset::take_up(was)),
    ("no voice", |tools| tools.modality.voice_muted().then_some(Value::Null), |tools, _| tools.modality.set_voice_muted(true)),
    slot!("night", crate::hud_feel::NIGHT_OVERRIDE),
    ("guests", |_| crate::speaker_id::guests_stand(), |_, was| crate::speaker_id::guests_take_up(was)),
    ("dictation", |_| crate::kit_typing::stands(), |_, was| crate::kit_typing::take_up(was)),
    ("mutes", |_| crate::audio_mixer::mutes_stand(), |_, was| crate::audio_mixer::mutes_take_up(was)),
    ("volumes", |_| crate::audio_mixer::volumes_stand(), |_, was| crate::audio_mixer::volumes_take_up(was)),
    ("brightness", |_| crate::kit_screen::stands(), |_, was| crate::kit_screen::take_up(was)),
    ("fade", |_| crate::audio_mixer::fade_stands(), |_, was| crate::audio_mixer::fade_takes_up(was)),
    ("sleep timer", |_| crate::kit_notes::sleep_stands(), |_, was| crate::kit_notes::sleep_take_up(was)),
    ("awake", |_| crate::keep_awake::stands(), |_, was| crate::keep_awake::take_up(was)),
    ("focus", |tools| tools.protocols.stands(), |tools, was| tools.protocols.take_up(was, &tools.modality, &tools.widgets)),
    ("protocols", |_| crate::protocols::rests_stand(), |tools, was| crate::protocols::rests_take_up(tools, was)),
    ("sounds", |_| crate::focus_sounds::stands(), |_, was| crate::focus_sounds::take_up(was)),
    ("tones", |_| crate::tones::stands(), |_, was| crate::tones::take_up(was)),
    ("game", |_| crate::kit_games::stands(), |_, was| crate::kit_games::take_up(was)),
    ("watches", |_| crate::watch_and_tell::stands(), |_, was| crate::watch_and_tell::take_up(was)),
    ("undo", |_| crate::undo::stands(), |_, was| crate::undo::take_up(was)),
    ("alarm", |_| crate::smart_alarm::stands(), |tools, was| crate::smart_alarm::take_up(tools, was)),
    slot!("away", crate::away_mode::AWAY),
    ("missed", |_| crate::away_mode::missed_stands(), |_, was| into(&crate::away_mode::LAST, was)),
    ("breaks", |_| crate::situations::stands(), |_, was| crate::situations::take_up(was)),
    slot!("journal", crate::journal::SESSION),
    slot!("drill", crate::drill::SESSION),
    ("song quiz", |_| crate::song_quiz::stands(), |_, was| crate::song_quiz::take_up(was)),
    ("quiz", |_| of(&crate::party_quiz::QUIZ), |_, was| crate::party_quiz::take_up(was)),
    ("players", |_| crate::party_games::stands(), |_, was| crate::party_games::take_up(was)),
    ("new year", |_| crate::fireworks::stands(), |_, was| crate::fireworks::take_up(was)),
    ("lyrics", |_| crate::party_lyrics::stands(), |_, was| crate::party_lyrics::take_up(was)),
    ("tv page", |_| crate::tv_show::stands_there(), |_, was| crate::tv_show::take_up(was)),
    ("tv sound", |_| crate::tv_player::on().then_some(Value::Null), |tools, _| crate::tv_player::take_up(tools)),
    ("discord", |_| crate::discord_rpc::stands(), |tools, was| crate::discord_rpc::take_up(tools, was)),
    ("call", |_| crate::discord_bridge::stands(), |tools, was| crate::discord_bridge::take_up(tools, was)),
    ("recording", |_| crate::screen_recorder::stands(), |tools, was| crate::screen_recorder::take_up(tools, was)),
    ("dark screens", |_| crate::dark_screens::stands(), |_, was| crate::dark_screens::take_up(was)),
    ("installation", |_| crate::github_install::stands(), |_, was| crate::github_install::take_up(was)),
    ("workshop", |_| crate::workshop::stands(), |_, was| crate::workshop::take_up(was)),
    ("windows", windows_stand, windows_take_up),
];

/// What lies in a slot, as it is written down.
pub fn of<T: Serialize>(slot: &Mutex<Option<T>>) -> Option<Value> {
    lock(slot).as_ref().and_then(|standing| serde_json::to_value(standing).ok())
}

/// … and back into it. (Written by a version that kept it otherwise, it is let go.)
pub fn into<T: DeserializeOwned>(slot: &Mutex<Option<T>>, was: Value) {
    if let Ok(standing) = serde_json::from_value(was) {
        *lock(slot) = Some(standing);
    }
}

/// A moment of the running clock by the clock on the wall (ms), which still means the same after a restart:
/// `#[serde(with = "crate::goes_on::clock")]`.
pub mod clock {
    use serde::{Deserialize, Deserializer, Serializer};
    use std::time::{Duration, Instant};

    /// To the second: read again a moment later it is the same.
    pub fn of(at: Instant) -> i64 {
        let now = Instant::now();
        let away = if at > now { (at - now).as_millis() as i64 } else { -((now - at).as_millis() as i64) };
        (chrono::Utc::now().timestamp_millis() + away + 500).div_euclid(1000) * 1000
    }

    pub fn at(ms: i64) -> Instant {
        let (now, away) = (Instant::now(), ms - chrono::Utc::now().timestamp_millis());
        let span = Duration::from_millis(away.unsigned_abs());
        if away > 0 { now + span } else { now.checked_sub(span).unwrap_or(now) }
    }

    pub fn serialize<S: Serializer>(at: &Instant, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_i64(of(*at))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Instant, D::Error> {
        i64::deserialize(from).map(at)
    }
}

// ------------------------------------------------------------------------------ written down ----

/// What was written last and when (ms), and whether he quits: then nothing is written any more.
static WRITTEN: Mutex<(Option<Map<String, Value>>, i64, bool)> = Mutex::new((None, 0, false));

fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn write(tools: &ToolContext, quits: bool) {
    let mut written = lock(&WRITTEN);
    if written.2 {
        return;
    }
    let mut stand: Map<String, Value> = PARTS.iter().filter_map(|(name, stands, _)| Some((name.to_string(), stands(tools)?))).collect();
    if let Some((_, coming)) = lock(&COMING).as_mut().filter(|(since, _)| since.elapsed() < Duration::from_secs(60)) {
        coming.retain(|name, _| !stand.contains_key(name));
        stand.extend(coming.iter().map(|(name, was)| (name.clone(), was.clone())));
    }
    let (now, old) = (now(), written.0.take().unwrap_or_default());
    let calm = |parts: &Map<String, Value>| parts.iter().filter(|(name, _)| !RESTLESS.contains(&name.as_str())).map(|(name, was)| (name.clone(), was.clone())).collect::<Vec<_>>();
    let same = calm(&old) == calm(&stand) && old.len() == stand.len();
    if same && !quits && (stand.is_empty() || now - written.1 < THERE) {
        written.0 = Some(old);
        return;
    }
    if stand.is_empty() {
        crate::kit::remove(KIND, "now");
    } else if let Err(e) = crate::kit::put(KIND, "now", &json!({ "there": now, "parts": stand })) {
        tracing::warn!("[GOES ON] It could not be written down: {e}");
    }
    *written = (Some(stand), now, quits);
}

/// He quits: how everything stands at this moment, before any of it is put away.
pub fn end(tools: &ToolContext) {
    if !crate::platform::hands_off() {
        write(tools, true);
    }
}

/// What stood when he was last here is taken up; from then on he keeps it written down. (Behind `later::load`: an order
/// may wait for what he looks out for.)
pub async fn run(tools: ToolContext) {
    // (Taken out first: what he should fall over as he takes it up he falls over once.)
    let kept = crate::kit::get(KIND, "now");
    crate::kit::remove(KIND, "now");
    if let Some(kept) = kept {
        let parts = going_on(&kept, now());
        if !parts.is_empty() {
            let gone = (now() - kept["there"].as_i64().unwrap_or(0)) / 1000;
            info!("[GOES ON] He was gone for {gone} s. Taken up: {}", parts.iter().map(|(name, ..)| *name).collect::<Vec<_>>().join(", "));
        }
        *lock(&COMING) = Some((Instant::now(), parts.iter().filter(|(name, ..)| COMES_LATER.contains(name)).map(|(name, ..)| (name.to_string(), kept["parts"][name].clone())).collect()));
        for (name, _, take_up) in parts {
            take_up(&tools, kept["parts"][name].clone());
        }
    }
    crate::later::watched_still();
    for look in 1u64.. {
        tokio::time::sleep(LOOK).await;
        write(&tools, false);
        // (Every twenty seconds he asks Discord how he stands there, if he muted him.)
        if look % 7 == 0 && crate::discord_rpc::holds() {
            tokio::spawn(crate::discord_rpc::look(tools.pim.config().vault().clone()));
        }
    }
}

/// "Go to sleep": asleep at once, and off the graphics card again once what he starts with is loaded.
fn sleep_on() {
    crate::lifecycle::set_sleeping(true);
    tokio::spawn(async {
        tokio::time::sleep(Duration::from_secs(20)).await;
        if crate::lifecycle::is_sleeping() {
            crate::vram_guard::flush_with_reason("sleep mode");
        }
    });
}

/// What stood under this name before the restart, until it is taken up.
pub fn stood(name: &str) -> Option<Value> {
    let kept = crate::kit::get(KIND, "now")?;
    going_on(&kept, now()).iter().any(|(known, ..)| *known == name).then(|| kept["parts"][name].clone())
}

/// What goes on of it at `now`.
fn going_on(kept: &Value, now: i64) -> Vec<&'static Part> {
    let moments_ago = now - kept["there"].as_i64().unwrap_or(0) < SHORT;
    PARTS.iter().filter(|(name, ..)| kept["parts"].get(name).is_some() && (moments_ago || ALWAYS.contains(name))).collect()
}

// --------------------------------------------------------------------------------- his windows ----

/// The orders that open his own views, by their names with the dock, besides those the phone's page knows (`gui::far`). Not
/// among them: what shows something that is gone with him (a picture, a model, a street), and what asks for a password.
const OPENS: [(&str, &str); 11] = [
    ("departures", "show the departures"),
    ("protocols", "open my protocols"),
    ("theme_studio", "open the theme studio"),
    ("hotkeys", "show my hotkeys"),
    ("workshop", "open the workshop"),
    ("whatsapp", "open the whatsapp window"),
    ("integrations_hub", "open the integrations hub"),
    ("accounts", "show the accounts"),
    ("console", "open the console"),
    ("history", "open the history"),
    (crate::room_camera::TOOL, "show the room camera"),
];

fn order_for(id: &str) -> Option<&'static str> {
    OPENS.iter().find(|(known, _)| *known == id).map(|(_, order)| *order).or_else(|| crate::gui::far::order_for(id))
}

/// His windows from before the restart, while something fills the screen: they come back once it is gone.
static CLOSED: Mutex<Option<Value>> = Mutex::new(None);

/// "Close all windows": those that still wait, too.
pub fn closes_the_windows() {
    *lock(&CLOSED) = None;
}

/// The windows he made, with what they show, the views of his that stand on this PC, and where each of them stands.
fn windows_stand(tools: &ToolContext) -> Option<Value> {
    use crate::widgets::{Dock, WidgetKind};
    if let Some(closed) = lock(&CLOSED).clone() {
        return Some(closed);
    }
    let windows: Vec<_> = tools.widgets.windows().into_iter().filter(|w| !w.keep_at_start).collect();
    let mut widgets = tools.widgets.widgets();
    widgets.retain(|w| {
        let runs_by_itself = matches!(w.kind, WidgetKind::CountdownOrStopwatch { .. } | WidgetKind::Checklist { .. }) || w.id == "reminders";
        windows.iter().any(|window| window.widgets.contains(&w.id)) || w.dock == Dock::Panel && !w.keep_at_start && !runs_by_itself
    });
    let views: Vec<String> = crate::gui::far::views().into_iter().map(|(id, _)| id).filter(|id| !crate::gui::far::away(id) && order_for(id).is_some()).collect();
    let any = !windows.is_empty() || !widgets.is_empty() || !views.is_empty();
    any.then(|| json!({ "windows": windows, "widgets": widgets, "views": views, "places": crate::own_windows::standing() }))
}

fn windows_take_up(tools: &ToolContext, was: Value) {
    fn read<T: DeserializeOwned + Default>(from: &Value) -> T {
        serde_json::from_value(from.clone()).unwrap_or_default()
    }
    let tools = tools.clone();
    *lock(&CLOSED) = Some(was.clone());
    tokio::spawn(async move {
        // (Once his own window is up, and it is known whether a game runs.)
        for _ in 0..60 {
            if crate::gui::windows_supported() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        tokio::time::sleep(Duration::from_secs(6)).await;
        // (A game, a film, or the party lyrics he watches: they stood beneath it before. Not his own board.)
        fn fills() -> bool {
            let own = || crate::platform::foreground_process().is_some_and(|program| program.to_lowercase().starts_with("jai"));
            crate::vram_guard::game_now().is_some() || crate::party_lyrics::here() || crate::platform::foreground_is_fullscreen() && !own()
        }
        let filled = || async { tokio::task::spawn_blocking(fills).await.unwrap_or(false) };
        let since = Instant::now();
        if filled().await {
            info!("[GOES ON] The windows wait: something fills the screen");
        }
        while filled().await && since.elapsed() < Duration::from_secs(12 * 3600) {
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
        // (Nothing waits any more: Sir has closed all windows.)
        if lock(&CLOSED).take().is_none() || !crate::gui::windows_supported() {
            return;
        }
        crate::own_windows::stood(read(&was["places"]));
        // (No order of Sir's: "undo that" does not mean them.)
        crate::undo::set_undoing(true);
        tools.widgets.put_back(read(&was["windows"]), read(&was["widgets"]));
        let open: Vec<String> = crate::gui::far::views().into_iter().map(|(id, _)| id).collect();
        for id in read::<Vec<String>>(&was["views"]).into_iter().filter(|id| !open.contains(id)) {
            if let Some((tool, args)) = order_for(&id).and_then(crate::gui::far::call_of) {
                let done = tools.execute(&tool, &args).await;
                if !done.success {
                    info!("[GOES ON] '{id}' did not open again: {}", done.output.lines().next().unwrap_or(""));
                }
            }
        }
        crate::undo::set_undoing(false);
        crate::gui::sync_windows();
        crate::gui::refresh();
    });
}

/// An order of his that a restart cut off is told once the greeting is over.
pub fn tell_later(line: String) {
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(25)).await;
        crate::hud_notify::record(&line, false);
        crate::announcements::say(line);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn a_moment_means_the_same_after_a_restart() {
        for secs in [-3600i64, -5, 0, 7, 86_400] {
            let span = Duration::from_secs(secs.unsigned_abs());
            let at = if secs < 0 { Instant::now().checked_sub(span).unwrap() } else { Instant::now() + span };
            let back = clock::at(clock::of(at));
            let off = if back > at { back - at } else { at - back };
            assert!(off < Duration::from_millis(700), "{secs}: {off:?}");
        }
    }

    #[test]
    fn hours_later_only_a_mute_still_comes_to_its_end() {
        let names: std::collections::HashSet<&str> = PARTS.iter().map(|(name, ..)| *name).collect();
        assert!(names.len() == PARTS.len() && ALWAYS.iter().chain(RESTLESS).chain(COMES_LATER).all(|name| names.contains(name)));
        let kept = json!({ "there": 1_000_000, "parts": { "ears": {}, "standby": null, "mutes": { "timed": [["Master", 1]] }, "of an older version": 1 } });
        let after = |ms: i64| going_on(&kept, 1_000_000 + ms).into_iter().map(|(name, ..)| *name).collect::<Vec<_>>();
        assert_eq!(after(9_000), ["ears", "standby", "mutes"]);
        assert_eq!(after(SHORT + 1), ["mutes"]);
        assert!(going_on(&json!({}), 5).is_empty());
    }

    #[test]
    fn each_of_his_views_has_an_order_that_opens_it() {
        for (id, order) in OPENS {
            let (tool, args) = crate::gui::far::call_of(order).unwrap_or_else(|| panic!("{id}: '{order}' is no order he knows"));
            assert!(!matches!(tool.as_str(), "open_application" | "show_image"), "{id}: {tool} {args}");
        }
        assert_eq!((order_for("earth"), order_for("image_viewer")), (Some("show me the earth"), None));
    }
}
