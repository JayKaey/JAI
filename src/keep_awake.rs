//! Keeping the PC awake (Sir, 2026-12-03): "keep the PC awake for two hours", "don't let the PC
//! sleep until 6 pm", "keep it awake" (until he says otherwise), "keep the screen on", "lass den
//! PC zwei Stunden wach"; "let the PC sleep again" ends it. It ends by itself when its time is
//! over, and "what is scheduled" tells until when (`told`). When J.A.I. closes the PC may sleep
//! again; started anew within minutes, he keeps it awake on (`goes_on`).
//!
//! Windows: `SetThreadExecutionState` held on a thread of its own until the end (the screen too
//! only when he asked for the screen). KDE: the freedesktop power-management inhibit, and the
//! screen saver's for the screen, on the session bus (`kde`).

use chrono::{DateTime, Local};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, MutexGuard};

/// What holds the PC awake: until when (None: until he says otherwise), whether the screen too,
/// and the line to its thread (dropped, the thread lets go).
struct Hold {
    until: Option<DateTime<Local>>,
    screen: bool,
    _stop: Sender<()>,
    generation: u64,
}

static HOLD: Mutex<Option<Hold>> = Mutex::new(None);
static GENERATION: AtomicU64 = AtomicU64::new(0);

fn hold() -> MutexGuard<'static, Option<Hold>> {
    HOLD.lock().unwrap_or_else(|e| e.into_inner())
}

/// Keeps the PC (with `screen` the screen too) awake until `until`, or until `stop`. A hold
/// already there gives way to this one. (The caller guards it: never from a test.)
pub fn start(until: Option<DateTime<Local>>, screen: bool) -> Result<(), String> {
    let (stop, stopped) = channel::<()>();
    let generation = GENERATION.fetch_add(1, Ordering::AcqRel) + 1;
    let wait = until.map(|until| (until - Local::now()).to_std().unwrap_or_default());
    *hold() = Some(Hold { until, screen, _stop: stop, generation });
    let spawned = std::thread::Builder::new().name("jai-awake".into()).spawn(move || {
        let held = os::inhibit(screen);
        // (The line is dropped when it is stopped or replaced: then it lets go at once.)
        match wait {
            Some(wait) => drop(stopped.recv_timeout(wait)),
            None => drop(stopped.recv()),
        }
        os::release(held);
        let mut current = hold();
        if current.as_ref().is_some_and(|h| h.generation == generation) {
            *current = None;
            tracing::info!("[AWAKE] The PC may sleep again: its time is over");
        }
    });
    if let Err(e) = spawned {
        *hold() = None;
        return Err(e.to_string());
    }
    tracing::info!("[AWAKE] The PC stays awake{} until {}", if screen { ", the screen too," } else { "" }, until.map_or("Sir lets it sleep".to_string(), |u| u.format("%Y-%m-%d %H:%M").to_string()));
    Ok(())
}

/// The PC may sleep again. Whether it was being kept awake.
pub fn stop() -> bool {
    hold().take().is_some()
}

/// For his next start (`goes_on`).
pub fn stands() -> Option<serde_json::Value> {
    hold().as_ref().map(|h| serde_json::json!({ "until": h.until, "screen": h.screen }))
}

pub fn take_up(was: serde_json::Value) {
    let until = serde_json::from_value::<Option<DateTime<Local>>>(was["until"].clone()).ok().filter(|until| until.is_none_or(|until| until > Local::now()));
    if let Some(Err(e)) = until.map(|until| start(until, was["screen"] == true)) {
        tracing::warn!("[AWAKE] It could not go on: {e}");
    }
}

/// "The PC stays awake until 18:00", while it does (for "what is scheduled").
pub fn told(now: DateTime<Local>) -> Option<String> {
    hold().as_ref().map(|h| told_of(h.until, h.screen, now))
}

fn told_of(until: Option<DateTime<Local>>, screen: bool, now: DateTime<Local>) -> String {
    let who = if screen { "the PC and the screen stay" } else { "the PC stays" };
    match until {
        Some(until) => format!("{who} awake until {}", crate::later::clock(until, now)),
        None => format!("{who} awake until you let {} sleep again", if screen { "them" } else { "it" }),
    }
}

#[cfg(windows)]
mod os {
    #[link(name = "kernel32")]
    extern "system" {
        fn SetThreadExecutionState(flags: u32) -> u32;
    }
    const CONTINUOUS: u32 = 0x8000_0000;
    const SYSTEM_REQUIRED: u32 = 0x1;
    const DISPLAY_REQUIRED: u32 = 0x2;

    /// Held for as long as this thread keeps it (`release`).
    pub fn inhibit(screen: bool) {
        // SAFETY: a plain flag call on this thread; it holds until this thread changes it.
        unsafe { SetThreadExecutionState(CONTINUOUS | SYSTEM_REQUIRED | if screen { DISPLAY_REQUIRED } else { 0 }) };
    }

    pub fn release(_: ()) {
        // SAFETY: as above: this thread's request is withdrawn.
        unsafe { SetThreadExecutionState(CONTINUOUS) };
    }
}

#[cfg(not(windows))]
mod os {
    /// What was inhibited on the session bus: (service, path, interface, cookie).
    type Held = Vec<(&'static str, &'static str, &'static str, u32)>;

    pub fn inhibit(screen: bool) -> Held {
        #[cfg_attr(not(target_os = "linux"), allow(unused_mut))]
        let mut held = Held::new();
        #[cfg(target_os = "linux")]
        {
            let ask = |service: &'static str, path: &'static str, interface: &'static str| match crate::kde::call::<_, u32>(service, path, interface, "Inhibit", &("J.A.I.", "Sir asked to keep the PC awake")) {
                Ok(cookie) => Some((service, path, interface, cookie)),
                Err(e) => {
                    tracing::warn!("[AWAKE] {interface}.Inhibit failed: {e}");
                    None
                }
            };
            held.extend(ask("org.freedesktop.PowerManagement.Inhibit", "/org/freedesktop/PowerManagement/Inhibit", "org.freedesktop.PowerManagement.Inhibit"));
            if screen {
                held.extend(ask("org.freedesktop.ScreenSaver", "/ScreenSaver", "org.freedesktop.ScreenSaver"));
            }
        }
        #[cfg(not(target_os = "linux"))]
        let _ = screen;
        held
    }

    pub fn release(held: Held) {
        for (_service, _path, _interface, _cookie) in held {
            #[cfg(target_os = "linux")]
            let _ = crate::kde::call::<_, ()>(_service, _path, _interface, "UnInhibit", &(_cookie,));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn what_is_scheduled_tells_until_when_the_pc_stays_awake() {
        let at = |h: u32, m: u32| Local.with_ymd_and_hms(2026, 12, 3, h, m, 0).single().expect("a time");
        assert_eq!(told_of(Some(at(18, 0)), false, at(16, 0)), "the PC stays awake until 18:00");
        assert_eq!(told_of(Some(at(18, 0)), true, at(16, 0)), "the PC and the screen stay awake until 18:00");
        assert_eq!(told_of(None, false, at(16, 0)), "the PC stays awake until you let it sleep again");
        assert_eq!(told_of(Some(at(7, 0) + chrono::Duration::days(1)), false, at(22, 0)), "the PC stays awake until 07:00 tomorrow");
    }
}
