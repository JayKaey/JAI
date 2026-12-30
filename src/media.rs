//! System volume (exact percentages) and media transport keys.
//! Windows: Core Audio `IAudioEndpointVolume` + `SendInput` media keys.
//! Linux: `wpctl` (PipeWire) → `pactl` (PulseAudio) → `amixer` (ALSA); MPRIS (D-Bus) for media.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaAction {
    SetVolume(u8),
    VolumeUp(u8),
    VolumeDown(u8),
    Mute,
    Unmute,
    ToggleMute,
    PlayPause,
    Next,
    Previous,
    Stop,
    GetVolume,
}

impl MediaAction {
    pub fn parse(action: &str, level: Option<i64>) -> Option<Self> {
        let a = action.trim().to_lowercase().replace([' ', '-'], "_");
        let step = level.map(|l| l.clamp(1, 100) as u8).unwrap_or(10);
        Some(match a.as_str() {
            "set_volume" | "volume" | "set" => Self::SetVolume(level?.clamp(0, 100) as u8),
            "volume_up" | "louder" | "up" | "increase_volume" => Self::VolumeUp(step),
            "volume_down" | "quieter" | "down" | "decrease_volume" => Self::VolumeDown(step),
            "mute" => Self::Mute,
            "unmute" => Self::Unmute,
            "toggle_mute" => Self::ToggleMute,
            "play_pause" | "play" | "pause" | "resume" | "toggle_playback" => Self::PlayPause,
            "next_track" | "next" | "skip" => Self::Next,
            "prev_track" | "previous_track" | "previous" | "prev" | "back" => Self::Previous,
            "stop" | "stop_media" => Self::Stop,
            "get_volume" | "volume_level" | "current_volume" => Self::GetVolume,
            _ => return None,
        })
    }
}

#[cfg(windows)]
pub async fn execute(action: MediaAction) -> Result<String, String> {
    use crate::audio_mixer as mixer;
    use crate::win32;
    let pct = |v: f32| (v * 100.0).round() as i32;
    // The volume goes through the mixer's three layers (Core Audio, the PowerShell endpoint,
    // the volume keys), so it changes even when COM fails inside JAI.
    match action {
        MediaAction::SetVolume(level) => mixer::set_master_volume(level as f32 / 100.0).await.map(|_| format!("System volume set to {level}%.")),
        MediaAction::VolumeUp(step) | MediaAction::VolumeDown(step) => {
            let before = mixer::master_state().await.ok().map(|(l, _)| l);
            let delta = step as f32 * if matches!(action, MediaAction::VolumeUp(_)) { 1.0 } else { -1.0 };
            let out = mixer::change_master_volume(delta).await?;
            let after = mixer::master_state().await.ok().map(|(l, _)| l);
            Ok(match (before, after) {
                (Some(b), Some(a)) => format!("System volume changed from {}% to {}%.", pct(b), pct(a)),
                _ => out,
            })
        }
        MediaAction::Mute => mixer::set_master_mute(true).await.map(|_| "System audio muted.".to_string()),
        MediaAction::Unmute => mixer::set_master_mute(false).await.map(|_| "System audio unmuted.".to_string()),
        MediaAction::ToggleMute => {
            let (_, muted) = mixer::master_state().await?;
            mixer::set_master_mute(!muted).await?;
            Ok(if muted { "System audio unmuted." } else { "System audio muted." }.to_string())
        }
        MediaAction::GetVolume => {
            let (level, muted) = mixer::master_state().await?;
            Ok(format!("System volume is {}%{}.", pct(level), if muted { " (muted)" } else { "" }))
        }
        // A media key reaches whatever plays on the PC: never from a test.
        MediaAction::PlayPause | MediaAction::Next | MediaAction::Previous | MediaAction::Stop if crate::platform::hands_off() => Ok("Media key left alone: a test never touches Sir's players.".into()),
        MediaAction::PlayPause | MediaAction::Next | MediaAction::Previous | MediaAction::Stop => win32::call(move || -> Result<String, String> {
            match action {
                MediaAction::PlayPause => win32::tap_key(win32::VK_MEDIA_PLAY_PAUSE).map(|_| "Toggled play/pause.".to_string()),
                MediaAction::Next => win32::tap_key(win32::VK_MEDIA_NEXT_TRACK).map(|_| "Skipped to the next track.".to_string()),
                MediaAction::Previous => win32::tap_key(win32::VK_MEDIA_PREV_TRACK).map(|_| "Went back to the previous track.".to_string()),
                _ => win32::tap_key(win32::VK_MEDIA_STOP).map(|_| "Stopped playback.".to_string()),
            }
        })
        .await?,
    }
}

#[cfg(not(windows))]
pub async fn execute(action: MediaAction) -> Result<String, String> {
    tokio::task::spawn_blocking(move || linux::execute(action))
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(not(windows))]
mod linux {
    use super::MediaAction;
    use crate::apps::which;
    use std::process::Command;

    fn run(program: &str, args: &[&str]) -> Result<String, String> {
        let out = Command::new(program).args(args).output().map_err(|e| format!("{program}: {e}"))?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).to_string())
        } else {
            Err(format!("{program} failed: {}", String::from_utf8_lossy(&out.stderr).trim()))
        }
    }

    enum Mixer {
        Wpctl,
        Pactl,
        Amixer,
    }

    fn mixer() -> Result<Mixer, String> {
        if which("wpctl").is_some() {
            Ok(Mixer::Wpctl)
        } else if which("pactl").is_some() {
            Ok(Mixer::Pactl)
        } else if which("amixer").is_some() {
            Ok(Mixer::Amixer)
        } else {
            Err("No audio mixer found (install wireplumber, pulseaudio-utils or alsa-utils).".into())
        }
    }

    /// Current volume (0-100) and mute state.
    fn get() -> Result<(u8, bool), String> {
        match mixer()? {
            Mixer::Wpctl => {
                // "Volume: 0.40 [MUTED]"
                let out = run("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"])?;
                let v: f32 = out
                    .split_whitespace()
                    .nth(1)
                    .and_then(|s| s.parse().ok())
                    .ok_or("could not parse wpctl output")?;
                Ok(((v * 100.0).round().clamp(0.0, 150.0) as u8, out.contains("MUTED")))
            }
            Mixer::Pactl => {
                let vol = run("pactl", &["get-sink-volume", "@DEFAULT_SINK@"])?;
                let pct = vol
                    .split('/')
                    .nth(1)
                    .and_then(|s| s.trim().trim_end_matches('%').parse::<u8>().ok())
                    .ok_or("could not parse pactl output")?;
                let mute = run("pactl", &["get-sink-mute", "@DEFAULT_SINK@"])?.contains("yes");
                Ok((pct, mute))
            }
            Mixer::Amixer => {
                let out = run("amixer", &["sget", "Master"])?;
                let pct = out
                    .split('[')
                    .find_map(|s| s.split(']').next().and_then(|v| v.strip_suffix('%')).and_then(|v| v.parse().ok()))
                    .ok_or("could not parse amixer output")?;
                Ok((pct, out.contains("[off]")))
            }
        }
    }

    fn set(level: u8) -> Result<(), String> {
        match mixer()? {
            Mixer::Wpctl => run("wpctl", &["set-volume", "@DEFAULT_AUDIO_SINK@", &format!("{:.2}", level as f32 / 100.0)]).map(|_| ()),
            Mixer::Pactl => run("pactl", &["set-sink-volume", "@DEFAULT_SINK@", &format!("{level}%")]).map(|_| ()),
            Mixer::Amixer => run("amixer", &["-q", "sset", "Master", &format!("{level}%")]).map(|_| ()),
        }
    }

    fn mute(on: Option<bool>) -> Result<(), String> {
        let arg = match on {
            Some(true) => "1",
            Some(false) => "0",
            None => "toggle",
        };
        match mixer()? {
            Mixer::Wpctl => run("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", arg]).map(|_| ()),
            Mixer::Pactl => run("pactl", &["set-sink-mute", "@DEFAULT_SINK@", arg]).map(|_| ()),
            Mixer::Amixer => {
                let a = match on {
                    Some(true) => "mute",
                    Some(false) => "unmute",
                    None => "toggle",
                };
                run("amixer", &["-q", "sset", "Master", a]).map(|_| ())
            }
        }
    }

    /// A transport call (PlayPause, Next …) to the player that plays, else the first one.
    fn player(method: &str) -> Result<(), String> {
        let names = super::mpris::names()?;
        let name = super::mpris::preferred(&names).ok_or("No media player is running: none answers on the session bus.")?;
        super::mpris::control(&name, method)
    }

    pub fn execute(action: MediaAction) -> Result<String, String> {
        if matches!(action, MediaAction::PlayPause | MediaAction::Next | MediaAction::Previous | MediaAction::Stop) && crate::platform::hands_off() {
            return Ok("Media key left alone: a test never touches Sir's players.".into());
        }
        match action {
            MediaAction::SetVolume(level) => {
                set(level)?;
                mute(Some(false))?;
                Ok(format!("System volume set to {level}%."))
            }
            MediaAction::VolumeUp(step) | MediaAction::VolumeDown(step) => {
                let (current, _) = get()?;
                let next = if matches!(action, MediaAction::VolumeUp(_)) {
                    current.saturating_add(step).min(100)
                } else {
                    current.saturating_sub(step)
                };
                set(next)?;
                Ok(format!("System volume changed from {current}% to {next}%."))
            }
            MediaAction::Mute => mute(Some(true)).map(|_| "System audio muted.".into()),
            MediaAction::Unmute => mute(Some(false)).map(|_| "System audio unmuted.".into()),
            MediaAction::ToggleMute => mute(None).map(|_| "Toggled mute.".into()),
            MediaAction::GetVolume => {
                let (level, muted) = get()?;
                Ok(format!("System volume is {level}%{}.", if muted { " (muted)" } else { "" }))
            }
            MediaAction::PlayPause => player("PlayPause").map(|_| "Toggled play/pause.".into()),
            MediaAction::Next => player("Next").map(|_| "Skipped to the next track.".into()),
            MediaAction::Previous => player("Previous").map(|_| "Went back to the previous track.".into()),
            MediaAction::Stop => player("Stop").map(|_| "Stopped playback.".into()),
        }
    }
}

/// The media players of a KDE session: MPRIS over the session bus (Spotify, Firefox, VLC, mpv,
/// Elisa, Haruna …). Every call that changes a player is the caller's to guard with `hands_off`.
#[cfg(not(windows))]
pub mod mpris {
    use crate::kde;
    use std::collections::HashMap;
    use zbus::zvariant::{OwnedValue, Value};

    const PREFIX: &str = "org.mpris.MediaPlayer2.";
    const PATH: &str = "/org/mpris/MediaPlayer2";
    const PLAYER: &str = "org.mpris.MediaPlayer2.Player";

    /// What one player shows right now.
    #[derive(Debug, Clone, PartialEq)]
    pub struct Info {
        pub app: String,
        pub playing: bool,
        pub title: String,
        pub artist: String,
        pub album: String,
        /// Seconds into the track, and when the player said so.
        pub position: Option<f32>,
        pub read: std::time::Instant,
        /// How long the track is (s), and how fast it plays.
        pub length: Option<f32>,
        pub rate: Option<f32>,
        /// Where its cover is (`file://…`, `https://…`), or nothing.
        pub cover: String,
        pub uri: String,
        pub track_id: Option<zbus::zvariant::OwnedObjectPath>,
        pub can_seek: bool,
    }

    /// The bus names of the running players.
    pub fn names() -> Result<Vec<String>, String> {
        let all: Vec<String> = kde::call("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "ListNames", &())?;
        Ok(all.into_iter().filter(|n| n.starts_with(PREFIX)).collect())
    }

    /// The process of the player that plays, else of one that is open.
    #[cfg(target_os = "linux")]
    pub fn player() -> Option<u32> {
        let names = names().ok()?;
        let name = names.iter().find(|name| info(name).is_some_and(|i| i.playing)).or(names.first())?;
        kde::call("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "GetConnectionUnixProcessID", &(name,)).ok()
    }

    /// "org.mpris.MediaPlayer2.firefox.instance_1_23" → "firefox".
    pub fn short(name: &str) -> &str {
        name.strip_prefix(PREFIX).unwrap_or(name).split('.').next().unwrap_or(name)
    }

    /// The names whose short name contains `app` ("spotify"), case-insensitive.
    pub fn named(names: &[String], app: &str) -> Vec<String> {
        names.iter().filter(|n| short(n).to_lowercase().contains(&app.to_lowercase())).cloned().collect()
    }

    /// The player that plays, else the first.
    pub fn preferred(names: &[String]) -> Option<String> {
        names.iter().find(|n| info(n).is_some_and(|i| i.playing)).or_else(|| names.first()).cloned()
    }

    pub fn control(name: &str, method: &str) -> Result<(), String> {
        kde::call::<_, ()>(name, PATH, PLAYER, method, &())
    }

    #[cfg(target_os = "linux")]
    pub fn restart(name: &str, track: &zbus::zvariant::OwnedObjectPath) -> Result<(), String> {
        kde::call(name, PATH, PLAYER, "SetPosition", &(track, 0i64))
    }

    /// A track URI the player opens itself (`spotify:track:…`).
    pub fn open_uri(name: &str, uri: &str) -> Result<(), String> {
        kde::call::<_, ()>(name, PATH, PLAYER, "OpenUri", &(uri,))
    }

    /// Text of a metadata entry: a string, or the strings of a list joined.
    fn text(meta: &HashMap<String, OwnedValue>, key: &str) -> String {
        match meta.get(key).map(|v| &**v) {
            Some(Value::Str(s)) => s.to_string(),
            Some(Value::Array(a)) => a.iter().filter_map(|v| if let Value::Str(s) = v { Some(s.to_string()) } else { None }).collect::<Vec<_>>().join(", "),
            _ => String::new(),
        }
    }

    pub fn info(name: &str) -> Option<Info> {
        // (All in one answer: asked one by one, a skip gives one song's name and another's place.)
        let mut all: HashMap<String, OwnedValue> = kde::call(name, PATH, "org.freedesktop.DBus.Properties", "GetAll", &(PLAYER,)).ok()?;
        let read = std::time::Instant::now();
        let status = String::try_from(all.remove("PlaybackStatus")?).ok()?;
        let mut meta: HashMap<String, OwnedValue> = all.remove("Metadata").and_then(|v| v.try_into().ok()).unwrap_or_default();
        // (Microseconds: signed by the standard, unsigned from some players.)
        let seconds = |v: &OwnedValue| i64::try_from(v).ok().or_else(|| u64::try_from(v).ok().map(|us| us as i64)).map(|us| us as f32 / 1e6);
        Some(Info {
            app: short(name).to_string(),
            playing: status == "Playing",
            title: text(&meta, "xesam:title"),
            artist: text(&meta, "xesam:artist"),
            album: text(&meta, "xesam:album"),
            // (Some players leave it out of the whole.)
            position: all.get("Position").and_then(seconds).or_else(|| kde::property::<i64>(name, PATH, PLAYER, "Position").ok().map(|us| us as f32 / 1e6)),
            read,
            length: meta.get("mpris:length").and_then(seconds).filter(|s| *s > 0.0),
            rate: all.get("Rate").and_then(|r| f64::try_from(r).ok()).map(|r| r as f32).filter(|r| *r > 0.0),
            cover: text(&meta, "mpris:artUrl"),
            uri: text(&meta, "xesam:url"),
            track_id: meta.remove("mpris:trackid").and_then(|v| v.try_into().ok()),
            can_seek: all.get("CanSeek").is_some_and(|v| bool::try_from(v) == Ok(true)),
        })
    }

    pub fn all() -> Vec<Info> {
        names().unwrap_or_default().iter().filter_map(|n| info(n)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(windows))]
    #[test]
    fn mpris_names_are_told_apart() {
        let names = vec!["org.mpris.MediaPlayer2.spotify".to_string(), "org.mpris.MediaPlayer2.firefox.instance_1_23".to_string()];
        assert_eq!(mpris::short(&names[1]), "firefox");
        assert_eq!(mpris::named(&names, "Spotify"), vec![names[0].clone()]);
        assert!(mpris::named(&names, "vlc").is_empty());
    }

    #[test]
    fn parses_actions() {
        assert_eq!(MediaAction::parse("set_volume", Some(55)), Some(MediaAction::SetVolume(55)));
        assert_eq!(MediaAction::parse("set_volume", Some(400)), Some(MediaAction::SetVolume(100)));
        assert_eq!(MediaAction::parse("set_volume", None), None);
        assert_eq!(MediaAction::parse("volume_up", None), Some(MediaAction::VolumeUp(10)));
        assert_eq!(MediaAction::parse("play pause", None), Some(MediaAction::PlayPause));
        assert_eq!(MediaAction::parse("prev_track", None), Some(MediaAction::Previous));
    }

    /// A test never presses a media key: it would pause or skip whatever Sir is playing.
    #[tokio::test]
    async fn a_test_never_presses_a_media_key() {
        for action in [MediaAction::PlayPause, MediaAction::Next, MediaAction::Previous, MediaAction::Stop] {
            assert_eq!(execute(action).await, Ok("Media key left alone: a test never touches Sir's players.".to_string()), "{action:?}");
        }
    }
}
