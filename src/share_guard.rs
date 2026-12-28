//! Beside a screen share with sound, on Linux: against a fault of Discord's own. Its share (1.0.176 and
//! 1.0.177) records every program's stream by itself and reads on for ever, gigabytes a minute until it
//! crashes, once no stream is left that runs in step with its reading: the music is paused, its player closed or
//! J.A.I. quit, while a game it had begun to record a moment late plays on (Sir, 2026-12-22, -23 and -28). A
//! stream is in step from the moment it goes on after a pause. So a small process of its own plays silence that
//! has paused once: it outlives J.A.I. and ends with the share.

use futures_executor::block_on;
use pulseaudio::{protocol, AsPlaybackSource as _};
use std::process::{Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// `jai --share-guard`: the guard itself.
pub const FLAG: &str = "--share-guard";

/// Whether such a share records programs now: each has one guard, in a unit of its own (those of J.A.I.'s would
/// end with him; a second one of that name is refused).
pub fn watch(shared: bool) {
    static SHARED: AtomicBool = AtomicBool::new(false);
    if SHARED.swap(shared, Ordering::AcqRel) || !shared || crate::platform::hands_off() {
        return;
    }
    let Ok(exe) = std::env::current_exe() else { return };
    let begin = move || {
        Command::new("systemd-run")
            .args(["--user", "--collect", "--quiet", "--slice=app.slice", "--unit=jai-share-guard", "--"])
            .arg(&exe)
            .arg(FLAG)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
    };
    std::thread::spawn(move || {
        tracing::info!("[TTS] Discord shares the programs' sound: a silent stream keeps it in step");
        // (Refused while the guard of a share that ended a moment ago is there: it takes on this one, or it is
        // just leaving.)
        for _ in 0..4 {
            match begin() {
                Ok(done) if done.success() => return,
                Ok(_) => std::thread::sleep(Duration::from_secs(5)),
                // (No systemd: in his own process, then.)
                Err(_) => return drop(play()),
            }
        }
    });
}

/// The guard's whole life.
pub fn run() -> ExitCode {
    match play() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("The share's guard: {e}");
            ExitCode::FAILURE
        }
    }
}

fn play() -> Result<(), String> {
    let client = crate::pulse_mic::client()?;
    let mut props = protocol::Props::new();
    props.set(protocol::Prop::ApplicationName, c"J.A.I. (screen share)");
    props.set(protocol::Prop::MediaName, c"Silence");
    let params = protocol::PlaybackStreamParams {
        sample_spec: protocol::SampleSpec { format: protocol::SampleFormat::S16Le, channels: 2, sample_rate: 48_000 },
        channel_map: protocol::ChannelMap::stereo(),
        props,
        ..Default::default()
    };
    let silence = |out: &mut [u8]| {
        out.fill(0);
        out.len()
    };
    let stream = block_on(client.create_playback_stream(params, silence.as_playback_source())).map_err(|e| e.to_string())?;
    let wait = |ms| std::thread::sleep(Duration::from_millis(ms));
    // One pause for each recording of it (Discord notices that only of a stream it has already), until no
    // share is left. It looks often when a share has just begun or ended: the next one may follow at once.
    // (The sound server may not answer once.)
    let (mut shared, mut alone) = (Instant::now(), Instant::now());
    let mut in_step = Vec::new();
    while shared.elapsed() < Duration::from_secs(12) {
        match crate::audio_mixer::record_him() {
            Some(by) if !by.is_empty() => {
                shared = Instant::now();
                if by != in_step {
                    block_on(stream.cork()).map_err(|e| e.to_string())?;
                    wait(300);
                    block_on(stream.uncork()).map_err(|e| e.to_string())?;
                    in_step = by;
                }
            }
            Some(_) if !in_step.is_empty() => (in_step, alone) = (Vec::new(), Instant::now()),
            _ if crate::audio_mixer::discord_shares() == Some(true) => shared = Instant::now(),
            _ => {}
        }
        wait(if in_step.is_empty() && alone.elapsed() < Duration::from_secs(12) { 250 } else { 2_000 });
    }
    Ok(())
}
