//! Call mode: while another program records from the microphone in a call (Discord, Zoom,
//! Teams, a browser's meeting), he says nothing unprompted (`speech_gate`) and the music goes
//! down to a quarter; when the call ends the music comes back. Linux: PipeWire's source
//! outputs through `pactl`; Windows: the capture sessions of the audio-session API
//! (`audio_mixer::capture_apps`).

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

static ACTIVE: AtomicBool = AtomicBool::new(false);

/// Whether Sir is in a call now.
pub fn active() -> bool {
    ACTIVE.load(Ordering::Acquire)
}

/// Programs that hold calls; the browsers carry meetings (Meet, Teams on the web).
const CALL_APPS: &[&str] = &["discord", "zoom", "teams", "skype", "slack", "webex", "signal", "element", "jitsi", "telegram", "whatsapp", "firefox", "chrome", "chromium", "brave", "msedge", "vivaldi", "opera", "zen"];

/// The program of a call among those recording, if any (J.A.I. himself never counts).
pub fn call_app(recording: &[String]) -> Option<String> {
    recording.iter().find(|name| {
        let n = name.to_lowercase();
        !n.starts_with("jai") && CALL_APPS.iter().any(|a| n.contains(a))
    }).cloned()
}

/// A call starts after two looks in a row that find one and ends after two that do not (a
/// browser's microphone blip is no call).
#[derive(Default)]
pub struct Debounce {
    streak: u8,
    on: bool,
}

impl Debounce {
    /// The change this look makes: Some(true) a call began, Some(false) it ended.
    pub fn step(&mut self, seen: bool) -> Option<bool> {
        if seen == self.on {
            self.streak = 0;
            return None;
        }
        self.streak += 1;
        if self.streak < 2 {
            return None;
        }
        self.streak = 0;
        self.on = seen;
        Some(seen)
    }
}

/// Looks every 5 s while the setting is on; ducks the music for the length of a call.
pub fn start(config: crate::config::ConfigStore, stop: tokio_util::sync::CancellationToken) {
    if cfg!(test) || crate::platform::in_test_session() {
        return;
    }
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(5));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut debounce = Debounce::default();
        let mut ducked: Vec<(String, f32)> = Vec::new();
        loop {
            tokio::select! {
                _ = stop.cancelled() => break,
                _ = tick.tick() => {}
            }
            let wanted = config.read(|c| c.call_mode);
            let recording = if wanted { crate::audio_mixer::capture_apps().await } else { Vec::new() };
            let call = call_app(&recording);
            match debounce.step(call.is_some()) {
                Some(true) => {
                    tracing::info!("[CALL] {} is in a call: nothing unprompted, music down", call.as_deref().unwrap_or("?"));
                    ACTIVE.store(true, Ordering::Release);
                    ducked = crate::audio_mixer::duck_others(&recording).await;
                }
                Some(false) => {
                    tracing::info!("[CALL] the call is over: music back");
                    ACTIVE.store(false, Ordering::Release);
                    crate::audio_mixer::lift_duck(std::mem::take(&mut ducked)).await;
                }
                None => {}
            }
        }
        ACTIVE.store(false, Ordering::Release);
        crate::audio_mixer::lift_duck(ducked).await;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_call_is_a_call_program_recording_and_never_jai_himself() {
        assert_eq!(call_app(&names(&["Discord"])).as_deref(), Some("Discord"));
        assert_eq!(call_app(&names(&["ms-teams", "obs"])).as_deref(), Some("ms-teams"));
        assert_eq!(call_app(&names(&["zoom.exe"])).as_deref(), Some("zoom.exe"));
        assert_eq!(call_app(&names(&["firefox"])).as_deref(), Some("firefox"));
        assert_eq!(call_app(&names(&["jai", "obs", "audacity"])), None);
        assert_eq!(call_app(&[]), None);
    }

    #[test]
    fn two_looks_start_a_call_and_two_end_it_so_a_blip_is_none() {
        let mut d = Debounce::default();
        assert_eq!(d.step(true), None);
        assert_eq!(d.step(false), None, "a blip");
        assert_eq!(d.step(true), None);
        assert_eq!(d.step(true), Some(true));
        assert_eq!(d.step(true), None);
        assert_eq!(d.step(false), None);
        assert_eq!(d.step(true), None, "still the same call");
        assert_eq!(d.step(false), None);
        assert_eq!(d.step(false), Some(false));
    }
}
