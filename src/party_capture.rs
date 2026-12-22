//! Make a stereo soundtrack. Prefer the actual file named by the player.
//! Streams are read through a connection to one application only.
use super::{check, progress, NowPlaying, RATE, STRIDE};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};
use tokio::runtime::Handle;

#[cfg_attr(target_os = "linux", path = "party_pipewire.rs")]
#[cfg_attr(windows, path = "party_loopback.rs")]
mod player;

const ISOLATE: &str = "I couldn't isolate that player's audio. Play a local file or try a single music player.";
const CHANGED: &str = "The player stopped, skipped or changed songs. Keep this song playing while I get its audio.";
const SEEK: &str = "I couldn't restart this exact track. Try a seekable song or a local audio file.";
const LOST: &str = "The player's separate audio stream disappeared. I discarded the incomplete recording.";
type Audio = Receiver<Vec<u8>>;

fn same(track: &NowPlaying, now: &NowPlaying) -> bool {
    now.playing
        && track.title == now.title
        && track.artist == now.artist
        && track.album == now.album
        && track.length.zip(now.length).is_none_or(|(a, b)| (a - b).abs() < 0.1)
}

fn sonora_file(track: &NowPlaying) -> Option<PathBuf> {
    use crate::sonora;
    if !track.app.to_ascii_lowercase().starts_with("sonora") {
        return None;
    }
    let reply = sonora::ask(&sonora::playback("current-track"), sonora::QUICK).ok()?;
    let current = &reply["current"];
    let t = &current["track"];
    let artist = t["artists"].as_array()?.iter().filter_map(|s| s.as_str()).collect::<Vec<_>>().join(", ");
    if current["provider"] != "local" || t["title"] != track.title || artist != track.artist {
        return None;
    }
    Some(PathBuf::from(t["id"].as_str()?.strip_prefix("local:")?))
}

pub(super) fn local(track: &NowPlaying) -> Option<PathBuf> {
    let path = sonora_file(track);
    #[cfg(target_os = "linux")]
    let path = path.or_else(|| player::file(track));
    path.filter(|p| {
        let ext = p.extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
        p.is_absolute()
            && !p.to_string_lossy().starts_with(['\\', '\0'])
            && !p.to_string_lossy().starts_with("//")
            && matches!(
                ext.as_str(),
                "flac" | "wav" | "mp3" | "m4a" | "aac" | "ogg" | "oga" | "opus" | "aif" | "aiff" | "alac" | "wma" | "wv" | "ape" | "mka" | "mp4" | "webm"
            )
            && p.is_file()
    })
}

fn packet(rx: &Audio, cancel: &AtomicBool) -> Result<Vec<u8>, String> {
    let start = Instant::now();
    loop {
        check(cancel)?;
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(bytes) if !bytes.is_empty() && bytes.len() % STRIDE as usize == 0 => return Ok(bytes),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) if start.elapsed().as_secs() < 3 => {}
            _ => return Err(LOST.into()),
        }
    }
}

/// A seek can leave old samples queued ahead of a short zero-filled gap.
/// Prefer its sample boundary near the measured output latency. Don't trim
/// a quiet intro or jump to the first beat of the song.
fn lead_in(pcm: &[u8], delay: f32) -> usize {
    let expected = (delay.clamp(0.0, 0.75) * RATE as f32).round() as usize;
    let mut silent = 0;
    for (i, frame) in pcm.chunks_exact(4).enumerate() {
        if frame == [0; 4] {
            silent += 1;
        } else {
            if silent >= RATE / 250 && i.abs_diff(expected) <= RATE as usize / 12 {
                return i * 4;
            }
            silent = 0;
        }
    }
    expected * 4
}

pub(super) fn record(rt: &Handle, track: &NowPlaying, file: &File, cancel: &AtomicBool) -> Result<(), String> {
    let length = track.length.filter(|t| t.is_finite() && *t > 0.0).ok_or(SEEK)?;
    let normal = |n: &NowPlaying| n.position.is_some_and(|s| s.is_finite()) && (n.rate.unwrap_or(1.0) - 1.0).abs() < 0.01;
    if !normal(track) {
        return Err(SEEK.into());
    }
    let stream = player::open(rt, track)?;
    let delay = rt.block_on(crate::audio_mixer::app_delay(&track.app)).unwrap_or_default();
    let mut out = BufWriter::new(file);
    let per_second = (RATE * STRIDE) as f64;
    let total = ((length as f64 * RATE as f64).round() as u64) * STRIDE as u64;
    packet(&stream.audio, cancel)?;
    stream.now().filter(|n| normal(n) && same(track, n)).ok_or(CHANGED)?;
    stream.connected()?;
    check(cancel)?;
    stream.restart(delay)?;
    let start = Instant::now();
    let mut skipping = Some(Vec::new());
    let mut written = 0u64;
    let mut next_read = 0.0;
    let mut next_check = 1.0;
    let mut restarted = false;
    let mut sounded = false;
    while written < total {
        let data = packet(&stream.audio, cancel)?;
        let time = start.elapsed().as_secs_f32();
        if time > length + 4.0 {
            return Err(LOST.into());
        }
        if time >= next_check {
            next_check = time + 1.0;
            stream.connected()?;
        }
        let into = (written as f64 / per_second) as f32;
        if time >= next_read && (!restarted || into + 0.30 < length) {
            next_read = time + if restarted { 0.24 } else { 0.045 };
            let n = stream.now().filter(|n| normal(n) && same(track, n)).ok_or(CHANGED)?;
            let pos = n.position.unwrap_or_default();
            if !restarted {
                if pos <= time + 0.18 {
                    restarted = true;
                } else if time > 1.5 {
                    return Err(SEEK.into());
                }
            } else if (pos - time).abs() > 1.95 {
                return Err(CHANGED.into());
            }
            progress("Capturing the song", into as f64 / length as f64);
        }
        let mut bytes = &data[..];
        let first;
        if let Some(head) = &mut skipping {
            head.extend_from_slice(bytes);
            if head.len() < ((delay.clamp(0.0, 0.75) + 0.20) as f64 * per_second) as usize {
                continue;
            }
            first = skipping.take().unwrap();
            bytes = &first[lead_in(&first, delay)..];
        }
        bytes = &bytes[..bytes.len().min((total - written) as usize)];
        sounded |= bytes.chunks_exact(2).any(|p| i16::from_le_bytes([p[0], p[1]]).unsigned_abs() > 15);
        out.write_all(bytes).map_err(|_| "I couldn't save the audio. Check free space in Downloads.")?;
        written += bytes.len() as u64;
    }
    if !restarted {
        return Err(SEEK.into());
    }
    if !sounded {
        return Err("The player provided only silence. Try a local audio file.".into());
    }
    out.flush().map_err(|_| "I couldn't finish the recording.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn party_export_discards_the_old_buffer_but_keeps_a_quiet_intro() {
        let mut pcm = vec![0; RATE as usize * 4];
        pcm[..320].fill(91);
        let boundary = 4800 * 4;
        pcm[boundary..].fill(1);
        assert_eq!(lead_in(&pcm, 0.095), boundary);
        pcm[..boundary * 2].fill(0);
        assert_eq!(lead_in(&pcm, 0.1), boundary);
        assert_eq!(lead_in(&pcm, 0.0), 0);
        // An isolated zero sample is not a seek gap.
        pcm.fill(1);
        pcm[400..404].fill(0);
        assert_eq!(lead_in(&pcm, 0.0), 0);
    }

    #[test]
    fn party_export_cancellation_or_a_lost_channel_ends_capture() {
        let (tx, rx) = std::sync::mpsc::channel();
        let cancel = AtomicBool::new(true);
        assert!(packet(&rx, &cancel).is_err());
        let next = AtomicBool::new(false);
        tx.send(vec![1, 2, 3, 4]).unwrap();
        tx.send(vec![1, 2]).unwrap();
        drop(tx);
        assert_eq!(packet(&rx, &next).unwrap(), [1, 2, 3, 4]);
        assert_eq!(packet(&rx, &next).unwrap_err(), LOST);
        assert_eq!(packet(&rx, &next).unwrap_err(), LOST);
    }
}
