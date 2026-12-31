//! One gate for what he says unprompted (the films' J.A.R.V.I.S. never talks over Tony):
//! the guardian, the butler and the dry lines all ask here. He keeps quiet in a game, in a call,
//! in a focus session, over a full-screen video, at night, while the desktop says "do not disturb"
//! and while Sir talks. What is not
//! urgent is held meanwhile and said later as ONE line when Sir is next idle; a critical fault
//! is spoken now, and a minor one is a card on the HUD only. The same module keeps the late-night
//! remark (once a night) and the line for Sir's return after a long absence.

use chrono::{Local, NaiveDateTime, Timelike};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU8, Ordering};
use std::sync::Mutex;

/// How loudly a thing asks to be said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tier {
    /// A card on the HUD, never spoken.
    Minor,
    /// Spoken when Sir is idle and nothing quiet holds.
    Major,
    /// Spoken now, whatever Sir is doing.
    Critical,
}

/// What Sir is doing, as far as the gate cares.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Moment {
    pub game: bool,
    pub call: bool,
    pub focus: bool,
    pub fullscreen: bool,
    pub night: bool,
    pub talking: bool,
    pub hushed: bool,
    pub dnd: bool,
}

/// Why he keeps quiet now (None: he may speak).
pub fn quiet_reason(m: &Moment) -> Option<&'static str> {
    [(m.game, "a game"), (m.call, "a call"), (m.focus, "a focus session"), (m.fullscreen, "a full-screen app"), (m.night, "the night"), (m.talking, "Sir talking"), (m.hushed, "Sir's word"), (m.dnd, "do not disturb")].into_iter().find(|(on, _)| *on).map(|(_, why)| why)
}

/// Sir spoke this long ago (ms since epoch), the focus session and the turn, as the app's tick
/// last saw them.
static SIR_SPOKE: AtomicI64 = AtomicI64::new(0);
static FOCUS: AtomicBool = AtomicBool::new(false);
static BUSY: AtomicBool = AtomicBool::new(false);
/// When he was last told to be quiet, and when he last said what he had held.
static HUSHED: AtomicI64 = AtomicI64::new(0);
static TOLD: AtomicI64 = AtomicI64::new(0);
/// Told to be quiet, he keeps his remarks to himself for this long.
const HUSH_SECS: i64 = 300;
/// Sir talks for this long after his last words started.
const TALK_SECS: i64 = 6;
/// Idle (no key, no mouse) this long counts as "next idle" for a held line.
const IDLE_SECS: u64 = 4;
/// Away this long (idle) the held lines wait for the return line instead.
pub const ABSENT_SECS: u64 = 300;

pub fn sir_speaks() {
    SIR_SPOKE.store(Local::now().timestamp(), Ordering::Release);
}

/// He was told to be quiet while he spoke.
pub fn hush() {
    HUSHED.store(Local::now().timestamp(), Ordering::Release);
}

/// When that was last: what goes on by itself sees by it that it shall not.
pub fn hushed_at() -> i64 {
    HUSHED.load(Ordering::Acquire)
}

/// Whether he said what he had held within the last minute.
pub fn just_told() -> bool {
    Local::now().timestamp() - TOLD.load(Ordering::Acquire) < 60
}

/// The app's tick: the focus session and the turn.
pub fn set_state(focus: bool, busy: bool) {
    FOCUS.store(focus, Ordering::Release);
    BUSY.store(busy, Ordering::Release);
}

pub fn moment() -> Moment {
    Moment {
        game: crate::hud_feel::game_in_front(),
        call: crate::call_mode::active() || crate::discord_bot::in_call(),
        focus: FOCUS.load(Ordering::Acquire),
        fullscreen: crate::platform::foreground_is_fullscreen(),
        night: crate::hud_feel::night_active(),
        talking: Local::now().timestamp() - SIR_SPOKE.load(Ordering::Acquire) < TALK_SECS || BUSY.load(Ordering::Acquire),
        hushed: Local::now().timestamp() - HUSHED.load(Ordering::Acquire) < HUSH_SECS,
        dnd: !cfg!(test) && do_not_disturb(),
    }
}

/// Whether the desktop says "do not disturb": by Sir's word, or Plasma by itself (a full-screen
/// program, a shared screen).
fn do_not_disturb() -> bool {
    #[cfg(windows)]
    {
        use windows::core::w;
        use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
        let (mut on, mut size) = (1u32, 4u32);
        // SAFETY: a sized read into a local; without the value Windows shows its messages.
        let _ = unsafe { RegGetValueW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\PushNotifications"), w!("ToastEnabled"), RRF_RT_REG_DWORD, None, Some((&mut on as *mut u32).cast()), Some(&mut size)) };
        on == 0
    }
    #[cfg(not(windows))]
    crate::kde::property("org.freedesktop.Notifications", "/org/freedesktop/Notifications", "org.freedesktop.Notifications", "Inhibited").unwrap_or(false)
}

/// Whether he may say something unprompted now. Never in a test session (nothing there speaks).
pub fn fit_to_speak() -> bool {
    !crate::platform::hands_off() && quiet_reason(&moment()).is_none()
}

static HELD: Mutex<Vec<String>> = Mutex::new(Vec::new());
const HOLD_MAX: usize = 8;

fn held() -> std::sync::MutexGuard<'static, Vec<String>> {
    HELD.lock().unwrap_or_else(|e| e.into_inner())
}

/// A line that wants to be said: the line to say now, or None (a card only, or held for later).
pub fn offer(line: String, tier: Tier) -> Option<String> {
    offer_in(line, tier, fit_to_speak())
}

fn offer_in(line: String, tier: Tier, fit: bool) -> Option<String> {
    match tier {
        Tier::Minor => None,
        Tier::Critical => Some(line),
        Tier::Major if fit && held().is_empty() => Some(line),
        Tier::Major => {
            let mut held = held();
            if !held.contains(&line) && held.len() < HOLD_MAX {
                held.push(line);
            }
            None
        }
    }
}

/// "Sir, the drive is full, Sir." as a bare sentence, for joining.
fn sentence(line: &str) -> String {
    let line = line.trim().replace(", Sir.", ".").replace(", Sir?", "?");
    match line.strip_prefix("Sir, ") {
        Some(rest) => {
            let mut chars = rest.chars();
            chars.next().map(|c| c.to_uppercase().collect::<String>() + chars.as_str()).unwrap_or_default()
        }
        None => line,
    }
}

/// Many held lines as one: "Sir, a few things came up while you were busy. …".
pub fn combine(lines: &[String]) -> Option<String> {
    match lines {
        [] => None,
        [one] => Some(one.clone()),
        many => {
            let shown: Vec<String> = many.iter().take(3).map(|l| sentence(l)).collect();
            let more = many.len().saturating_sub(3);
            Some(format!("Sir, a few things came up while you were busy. {}{}", shown.join(" "), if more > 0 { format!(" And {more} more.") } else { String::new() }))
        }
    }
}

/// The held lines as one, once Sir may be spoken to again (idle, nothing quiet holds). Called by
/// the app's tick. While he is away for good the lines wait for `return_line`.
pub fn due(idle: Option<u64>) -> Option<String> {
    if held().is_empty() {
        return None;
    }
    due_in(idle, fit_to_speak()).inspect(|_| TOLD.store(Local::now().timestamp(), Ordering::Release))
}

fn due_in(idle: Option<u64>, fit: bool) -> Option<String> {
    let idle = idle.unwrap_or(IDLE_SECS);
    if !fit || !(IDLE_SECS..ABSENT_SECS).contains(&idle) {
        return None;
    }
    let mut held = held();
    let line = combine(&held);
    held.clear();
    line
}

// ------------------------------------------------------------------- Sir's return ----

/// What was raised, when (unix seconds): the return line tells what changed since he left.
static LOG: Mutex<Vec<(i64, String)>> = Mutex::new(Vec::new());

/// Every line he raised (said or shown) is noted for the return line.
pub fn note_alert(line: &str) {
    let mut log = LOG.lock().unwrap_or_else(|e| e.into_inner());
    if log.len() >= 30 {
        log.remove(0);
    }
    log.push((Local::now().timestamp(), line.to_string()));
}

/// The lines raised in the last `secs` seconds, plus what was still held, each once.
pub fn missed_since(secs: i64) -> Vec<String> {
    let from = Local::now().timestamp() - secs;
    let mut out: Vec<String> = LOG.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|(at, _)| *at >= from).map(|(_, l)| l.clone()).collect();
    for line in held().drain(..) {
        if !out.contains(&line) {
            out.push(line);
        }
    }
    out
}

/// The line for Sir's first activity after a long absence: only what changed (the reminders he
/// asked for, what was raised meanwhile, the next appointment within the hour). None, and so
/// silence, when nothing did.
pub fn return_line(reminders: Option<String>, missed: &[String], next_event: Option<(String, String)>) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    if !missed.is_empty() {
        let shown: Vec<String> = missed.iter().take(3).map(|l| sentence(l)).collect();
        let more = missed.len().saturating_sub(3);
        parts.push(format!("{}{}", shown.join(" "), if more > 0 { format!(" And {more} more.") } else { String::new() }));
    }
    if let Some((title, at)) = next_event {
        parts.push(format!("Next up is {title} at {at}."));
    }
    match (reminders, parts.is_empty()) {
        (None, true) => None,
        (Some(r), true) => Some(r),
        (Some(r), false) => Some(format!("{r} Meanwhile: {}", parts.join(" "))),
        (None, false) => Some(format!("Welcome back, Sir. {}", parts.join(" "))),
    }
}

// --------------------------------------------------------------------- the late hour ----

static LATE_HOUR: AtomicU8 = AtomicU8::new(2);
/// The night (its date, by the clock six hours back) he already remarked on.
static LATE_SAID: Mutex<String> = Mutex::new(String::new());

pub fn set_late_night_hour(hour: u8) {
    LATE_HOUR.store(hour, Ordering::Release);
}

fn late_words(hour: u32) -> &'static str {
    ["midnight", "one", "two", "three", "four", "five"].get(hour as usize).copied().unwrap_or("late")
}

/// Sir gives an order past the late hour (before six): one dry line a night about the time.
fn late_line_at(now: NaiveDateTime, from: u8, said: &mut String) -> Option<String> {
    let hour = now.hour();
    if from == 0 || hour < from as u32 || hour >= 6 {
        return None;
    }
    let night = (now - chrono::Duration::hours(6)).format("%Y-%m-%d").to_string();
    if *said == night {
        return None;
    }
    *said = night;
    Some(if hour == 0 { "It is gone midnight, Sir.".to_string() } else { format!("It is gone {} in the morning, Sir.", late_words(hour)) })
}

/// Who asks for the time knows how late it is.
fn asks_the_time(order: &str) -> bool {
    static TIME: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| crate::pattern::re(r"(?i)\b(?:time|late|clock|uhr|uhrzeit|spät)\b"));
    TIME.is_match(order)
}

/// Sir ordered something: said when it is very late, once a night, however often J.A.I. was started in it. Not in a test
/// session.
pub fn late_night(now: NaiveDateTime, order: &str) -> Option<String> {
    if crate::platform::hands_off() {
        return None;
    }
    let mut said = LATE_SAID.lock().unwrap_or_else(|e| e.into_inner());
    if said.is_empty() {
        *said = crate::kit::get("speech", "late_night").and_then(|night| night.as_str().map(String::from)).unwrap_or_default();
    }
    let line = late_line_at(now, LATE_HOUR.load(Ordering::Acquire), &mut said)?;
    let _ = crate::kit::put("speech", "late_night", &serde_json::json!(*said));
    (!asks_the_time(order)).then_some(line)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(day: u32, h: u32) -> NaiveDateTime {
        chrono::NaiveDate::from_ymd_opt(2026, 12, day).unwrap().and_hms_opt(h, 30, 0).unwrap()
    }

    #[test]
    fn he_keeps_quiet_for_each_of_the_eight_reasons_and_speaks_otherwise() {
        assert_eq!(quiet_reason(&Moment::default()), None);
        for (m, why) in [
            (Moment { game: true, ..Moment::default() }, "a game"),
            (Moment { call: true, ..Moment::default() }, "a call"),
            (Moment { focus: true, ..Moment::default() }, "a focus session"),
            (Moment { fullscreen: true, ..Moment::default() }, "a full-screen app"),
            (Moment { night: true, ..Moment::default() }, "the night"),
            (Moment { talking: true, ..Moment::default() }, "Sir talking"),
            (Moment { hushed: true, ..Moment::default() }, "Sir's word"),
            (Moment { dnd: true, ..Moment::default() }, "do not disturb"),
        ] {
            assert_eq!(quiet_reason(&m), Some(why));
        }
        hush();
        assert!(moment().hushed);
        HUSHED.store(Local::now().timestamp() - HUSH_SECS, Ordering::Release);
        assert!(!moment().hushed, "for five minutes");
    }

    #[test]
    fn minor_is_a_card_major_waits_and_critical_is_said_now() {
        held().clear();
        assert_eq!(offer_in("Sir, the disk is low.".into(), Tier::Minor, true), None);
        assert_eq!(offer_in("Sir, the GPU is on fire.".into(), Tier::Critical, false).as_deref(), Some("Sir, the GPU is on fire."), "critical ignores the quiet");
        assert_eq!(offer_in("Sir, the disk is low.".into(), Tier::Major, true).as_deref(), Some("Sir, the disk is low."), "free: said at once");
        assert_eq!(offer_in("Sir, the disk is low.".into(), Tier::Major, false), None, "in a call: held");
        assert_eq!(held().len(), 1);
        held().clear();
    }

    #[test]
    fn held_lines_come_out_as_one_line_when_sir_is_idle_and_not_away() {
        held().clear();
        for l in ["Sir, the build finished.", "Sir, the drive is nearly full, Sir.", "Sir, a download is done.", "Sir, a fourth thing."] {
            offer_in(l.to_string(), Tier::Major, false);
        }
        assert_eq!(due_in(Some(1), true), None, "Sir is still typing");
        assert_eq!(due_in(Some(10), false), None, "still in a call");
        assert_eq!(due_in(Some(ABSENT_SECS + 1), true), None, "away: the return line has them");
        let line = due_in(Some(10), true).expect("one combined line");
        assert!(line.starts_with("Sir, a few things came up while you were busy. The build finished."), "{line}");
        assert!(line.contains("The drive is nearly full.") && line.ends_with("And 1 more."), "{line}");
        assert_eq!(due_in(Some(10), true), None, "said once");
        held().clear();
    }

    #[test]
    fn a_single_held_line_is_said_as_it_was_and_repeats_are_not_held_twice() {
        held().clear();
        offer_in("Sir, the build failed.".into(), Tier::Major, false);
        offer_in("Sir, the build failed.".into(), Tier::Major, false);
        assert_eq!(due_in(Some(9), true).as_deref(), Some("Sir, the build failed."));
    }

    #[test]
    fn the_late_remark_comes_once_a_night_and_only_past_the_set_hour() {
        let mut said = String::new();
        assert_eq!(late_line_at(at(10, 1), 2, &mut said), None, "before the hour");
        assert_eq!(late_line_at(at(10, 2), 0, &mut said), None, "switched off");
        assert_eq!(late_line_at(at(10, 9), 2, &mut said), None, "morning");
        let line = late_line_at(at(10, 2), 2, &mut said).expect("a line");
        assert_eq!(line, "It is gone two in the morning, Sir.");
        assert_eq!(late_line_at(at(10, 3), 2, &mut said), None, "once the night");
        assert!(late_line_at(at(11, 3), 2, &mut said).is_some(), "the next night again");
        let mut said = String::new();
        assert_eq!(late_line_at(at(10, 23), 2, &mut said), None, "evening is no late night");
        assert!(["What time is it?", "How late is it?", "Wie spät ist es?", "Wie viel Uhr ist es?"].into_iter().all(asks_the_time));
        assert!(!asks_the_time("Set a timer for ten minutes") && !asks_the_time("Play some music"));
    }

    #[test]
    fn the_return_line_tells_only_what_changed_and_is_silent_otherwise() {
        assert_eq!(return_line(None, &[], None), None);
        let missed = vec!["Sir, the render is done: 4 minutes.".to_string()];
        let line = return_line(None, &missed, Some(("Standup".into(), "10:30".into()))).unwrap();
        assert_eq!(line, "Welcome back, Sir. The render is done: 4 minutes. Next up is Standup at 10:30.");
        let r = return_line(Some("Welcome back, Sir. You asked me to remind you: call Max.".into()), &[], None).unwrap();
        assert!(r.contains("call Max") && !r.contains("Meanwhile"));
        assert!(return_line(Some("Welcome back, Sir. Reminder.".into()), &missed, None).unwrap().contains("Meanwhile: The render is done"));
    }
}
