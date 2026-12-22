//! A complete Party Lyrics video for the song that was playing when asked.
//! Never records a window, the desktop mix or the microphone. Only an explicit
//! export can start a player tap. The worker owns it until the last sample.
use crate::lyric_source::{self, Lyrics, Song};
use crate::music::NowPlaying;
use crate::{gui::party_video, music_lyrics, tools::ToolContext};
use std::fs::{self, File};
use std::io::{BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::runtime::Handle;

#[path = "party_capture.rs"]
mod capture;

pub(crate) const FPS: u32 = 60;
pub(crate) const SIZE: [i32; 2] = [1920, 1080];
pub(crate) const RATE: u32 = 48_000;
const STRIDE: u32 = 4; // Stereo signed 16-bit, little endian.
const CANCELLED: &str = "The party lyrics export was cancelled.";

#[derive(Default)]
struct State {
    running: Option<Arc<AtomicBool>>,
    message: String,
}

static STATE: Mutex<State> = Mutex::new(State { running: None, message: String::new() });

impl State {
    fn begin(&mut self) -> Result<Arc<AtomicBool>, String> {
        if self.running.is_some() {
            return Err(self.message.clone());
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.running = Some(cancel.clone());
        self.message = "I'm preparing the party lyrics video.".into();
        Ok(cancel)
    }

    fn status(&mut self, cancel: bool) -> String {
        if cancel {
            let Some(flag) = &self.running else { return "No party lyrics export is running.".into() };
            flag.store(true, Ordering::Release);
            self.message = "I'm stopping the party lyrics export.".into();
        }
        if self.message.is_empty() {
            "No party lyrics export is running.".into()
        } else {
            self.message.clone()
        }
    }
}

fn progress(phase: &str, part: f64) {
    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if state.running.as_ref().is_some_and(|c| !c.load(Ordering::Acquire)) {
        state.message = format!("{phase} ({:.0}%).", 100.0 * part.clamp(0.0, 1.0));
    }
}

pub(crate) fn check(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Acquire) {
        Err(CANCELLED.into())
    } else {
        Ok(())
    }
}

pub(crate) async fn order(ctx: &ToolContext, action: &str) -> Result<String, String> {
    if action != "export" {
        return Ok(STATE.lock().unwrap_or_else(|e| e.into_inner()).status(action == "cancel_export"));
    }
    if crate::platform::hands_off() || crate::live_self_tester::dry() {
        return Ok("I'd export the song's party lyrics to Downloads.".into());
    }
    let previous = music_lyrics::track().map(|t| t.app).unwrap_or_default();
    let track = tokio::time::timeout(Duration::from_secs(3), crate::music::lyric_player(previous))
        .await
        .ok()
        .flatten()
        .filter(|t| t.playing && !t.title.trim().is_empty())
        .ok_or("Play the song in a music player first, then ask me to export it.")?;
    let ffmpeg = crate::features::find_tool("ffmpeg").ok_or("I need FFmpeg to export a video. Say “install the media tools”.")?;
    let dir = crate::study_assistant::downloads_dir().unwrap_or_else(|| crate::features::user_folder("Downloads"));
    let style = ctx.config.read(|c| {
        let i = &c.interface;
        party_video::Style {
            style: i.party_style.clone(),
            colours: i.party_colours.clone(),
            acts: i.party_effects,
            players: [i.party_hero.clone(), i.party_fairy.clone()],
        }
    });
    let cancel = STATE.lock().unwrap_or_else(|e| e.into_inner()).begin()?;
    let (rt, pim, title) = (Handle::current(), ctx.pim.clone(), track.title.clone());
    let worker = std::thread::Builder::new().name("jai-party-video".into()).spawn(move || {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| export(&rt, &track, style, &ffmpeg, &dir, &cancel)))
            .unwrap_or_else(|_| Err("The video renderer stopped.".into()));
        let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
        // Publish under the cancellation lock. No command can report a
        // cancellation between the final rename and completion.
        let result = result.and_then(|(file, song)| {
            check(&cancel)?;
            publish(file, &dir, &song)
        });
        state.running = None;
        let message = match result {
            Ok(path) => {
                state.message = format!("Your party lyrics video is in Downloads.\n{}", path.display());
                "Your party lyrics video is ready in Downloads.".to_string()
            }
            Err(_) if cancel.load(Ordering::Acquire) => {
                state.message = CANCELLED.into();
                return;
            }
            Err(reason) => {
                state.message = format!("I couldn't export the party lyrics. {reason}");
                state.message.clone()
            }
        };
        drop(state);
        pim.alert(message);
    });
    if worker.is_err() {
        let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
        *state = State::default();
        return Err("I couldn't start the video renderer.".into());
    }
    Ok(crate::kit::say(
        format!("Exporting {title} with music to Downloads. If it's a stream, I'll restart the song once. Leave it playing until I've got the audio."),
        "I'll make the whole video. If it's streaming I'll restart it once, Sir.",
    ))
}

/// Only reuse the full score for this recording, never a live splice.
fn words(rt: &Handle, track: &NowPlaying, song: &Song, cancel: &AtomicBool) -> Result<Arc<Lyrics>, String> {
    if let Some(lyrics) = music_lyrics::for_export(song) {
        return Ok(lyrics);
    }
    if track.app.to_ascii_lowercase().starts_with("sonora") {
        if let Some(lyrics) = lyric_source::from_sonora(song) {
            return Ok(Arc::new(lyrics));
        }
    }
    check(cancel)?;
    rt.block_on(async {
        let find = lyric_source::find(song, |_| {});
        tokio::pin!(find);
        loop {
            tokio::select! {
                lyrics = &mut find => return lyrics.filter(|l| !l.lines.is_empty()).map(Arc::new).ok_or("I couldn't find timed lyrics for this recording.".into()),
                _ = tokio::time::sleep(Duration::from_millis(100)) => check(cancel)?,
            }
        }
    })
}

fn export(
    rt: &Handle,
    track: &NowPlaying,
    style: party_video::Style,
    ffmpeg: &Path,
    dir: &Path,
    cancel: &AtomicBool,
) -> Result<(tempfile::NamedTempFile, Song), String> {
    let song = Song { artist: track.artist.clone(), title: track.title.clone(), length: track.length };
    let local = capture::local(track);
    let lyrics = words(rt, track, &song, cancel)?;
    let video = party_video::Video::new(rt, track, style, &lyrics, cancel)?;
    check(cancel)?;
    fs::create_dir_all(dir).map_err(|_| "I couldn't make the Downloads folder.")?;
    let audio = tempfile::Builder::new().prefix(".jai-").suffix(".pcm").tempfile_in(dir).map_err(|_| "I couldn't write in Downloads.")?;
    let file = tempfile::Builder::new().prefix(".jai-").suffix(".part.mp4").tempfile_in(dir).map_err(|_| "I couldn't create the video in Downloads.")?;
    match local {
        Some(path) => decode(ffmpeg, &path, audio.path(), cancel)?,
        None => capture::record(rt, track, audio.as_file(), cancel)?,
    }
    check(cancel)?;
    let samples = audio.as_file().metadata().map_err(|_| "I couldn't check the song.")?.len() / STRIDE as u64;
    let duration = samples as f64 / RATE as f64;
    if samples == 0 || track.length.is_some_and(|s| (s as f64 - duration).abs() > 1.1) {
        return Err("The length of the recording didn't match the song.".into());
    }
    progress("Rendering the party lyrics", 0.0);
    let clock = music_lyrics::file_clock(&song, &lyrics);
    encode(ffmpeg, file.path(), audio.path(), samples, cancel, |count, send| video.draw(audio.path(), clock, cancel, count, send))?;
    Ok((file, song))
}

fn publish(mut file: tempfile::NamedTempFile, dir: &Path, song: &Song) -> Result<PathBuf, String> {
    let mut name = format!("{} - {}", song.artist.trim(), song.title.trim())
        .chars()
        .map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    while name.len() > 175 {
        name.pop();
    }
    let stem = name.trim_matches([' ', '.', '-']);
    for i in 1..=999 {
        let copy = if i == 1 { String::new() } else { format!(" ({i})") };
        let path = dir.join(format!("Party Lyrics - {stem}{copy}.mp4"));
        match file.persist_noclobber(&path) {
            Ok(_) => return Ok(path),
            Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => file = e.file,
            Err(_) => break,
        }
    }
    Err("I couldn't put the finished MP4 in Downloads.".into())
}

/// Reap the encoder, decoder or single-stream recorder even on a broken pipe,
/// a cancelled export, or an unwinding renderer.
struct Process(Child);

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn media(ffmpeg: &Path) -> Command {
    let mut cmd = Command::new(ffmpeg);
    crate::shell::hide_console_std(&mut cmd);
    cmd.args(["-nostdin", "-v", "error", "-xerror", "-y", "-threads", "2"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    cmd
}

fn wait(child: &mut Process, cancel: &AtomicBool, seconds: u64) -> Result<(), String> {
    let start = Instant::now();
    loop {
        check(cancel)?;
        match child.0.try_wait() {
            Ok(Some(s)) if s.success() => return Ok(()),
            Ok(None) if start.elapsed().as_secs() < seconds => std::thread::sleep(Duration::from_millis(40)),
            _ => return Err("FFmpeg couldn't finish. Check the media tools and the free space in Downloads.".into()),
        }
    }
}

fn decode(ffmpeg: &Path, input: &Path, out: &Path, cancel: &AtomicBool) -> Result<(), String> {
    let mut decoder = Process(
        media(ffmpeg)
            .args(["-protocol_whitelist", "file", "-format_whitelist", "mp3,flac,wav,mov,ogg,aac,asf,aiff,ape,wv,matroska,webm", "-i"])
            .arg(input)
            .args(["-map", "0:a:0", "-ac", "2", "-ar", &RATE.to_string(), "-f", "s16le"])
            .arg(out)
            .spawn()
            .map_err(|_| "I couldn't open FFmpeg.")?,
    );
    wait(&mut decoder, cancel, 300).map_err(|_| "I couldn't decode the local audio file.".into())
}

type SendFrame<'a> = dyn FnMut(&[u8]) -> Result<(), String> + 'a;

fn encode(
    ffmpeg: &Path,
    out: &Path,
    audio: &Path,
    samples: u64,
    cancel: &AtomicBool,
    draw: impl FnOnce(u64, &mut SendFrame) -> Result<(), String>,
) -> Result<(), String> {
    let count = (samples * FPS as u64).div_ceil(RATE as u64);
    let [width, height] = SIZE;
    let mut encoder = Process(
        media(ffmpeg)
            .args(["-f", "rawvideo", "-pixel_format", "rgba", "-video_size", &format!("{width}x{height}"), "-framerate", &FPS.to_string(), "-i", "pipe:0"])
            .args(["-f", "s16le", "-ar", &RATE.to_string(), "-ac", "2", "-i"])
            .arg(audio)
            .args([
                "-map",
                "0:v:0",
                "-map",
                "1:a:0",
                "-map_metadata",
                "-1",
                "-filter_threads",
                "2",
                "-vf",
                "vflip,scale=out_color_matrix=bt709,format=yuv420p",
                "-colorspace",
                "bt709",
                "-color_primaries",
                "bt709",
                "-color_trc",
                "bt709",
                "-c:v",
                "libx264",
                "-threads",
                "3",
                "-preset",
                "veryfast",
                "-crf",
                "17",
                "-c:a",
                "aac",
                "-b:a",
                "256k",
                "-movflags",
                "+faststart",
            ])
            .arg(out)
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|_| "I couldn't start the MP4 encoder.")?,
    );
    let mut input = encoder.0.stdin.take().ok_or("The MP4 encoder has no input.")?;
    // The writer can block while the encoder is full. A cancellation must still
    // be able to close it. Pre-building a large set may take longer than a frame.
    std::thread::scope(|scope| {
        let (tick, ticks) = std::sync::mpsc::channel();
        let guard = scope.spawn(move || {
            let mut last = Instant::now();
            loop {
                check(cancel)?;
                match ticks.recv_timeout(Duration::from_millis(100)) {
                    Ok(()) => last = Instant::now(),
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return wait(&mut encoder, cancel, 90),
                    Err(_) if last.elapsed().as_secs() > 120 => return Err("The MP4 encoder stopped responding.".into()),
                    Err(_) => {}
                }
            }
        });
        let mut written = 0;
        let result = draw(count, &mut |frame| {
            check(cancel)?;
            if frame.len() != (width * height * 4) as usize || written >= count {
                return Err("The renderer sent a frame of the wrong size.".into());
            }
            input.write_all(frame).map_err(|_| "FFmpeg stopped accepting frames. Check for H.264 and AAC support and free space in Downloads.")?;
            written += 1;
            if written % (FPS / 2) as u64 == 0 {
                let _ = tick.send(());
                progress("Rendering the party lyrics", written as f64 / count as f64);
            }
            Ok(())
        });
        drop(input);
        drop(tick);
        let done = guard.join().map_err(|_| "The encoder stopped.")?;
        result?;
        done?;
        if written != count {
            return Err("The video is incomplete.".into());
        }
        Ok::<(), String>(())
    })?;
    check(cancel)?;
    progress("Checking the finished video", 1.0);
    verify(out, count, samples as f64 / RATE as f64)
}

fn verify(path: &Path, frames: u64, seconds: f64) -> Result<(), String> {
    use mp4::{Mp4Reader, TrackType};
    let checked = || {
        let file = File::open(path).ok()?;
        let size = file.metadata().ok()?.len();
        let movie = Mp4Reader::read_header(BufReader::new(file), size).ok()?;
        let track = |kind| movie.tracks().values().find(|t| t.track_type().ok() == Some(kind));
        let video = track(TrackType::Video)?;
        let sound = track(TrackType::Audio)?;
        let valid = [video.width() as i32, video.height() as i32] == SIZE
            && video.sample_count() as u64 == frames
            && sound.sample_count() > 0
            && [video, sound].iter().all(|t| (t.duration().as_secs_f64() - seconds).abs() < 0.06);
        valid.then_some(())
    };
    checked().ok_or("I couldn't verify the full video and its soundtrack.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn party_export_is_single_and_can_be_cancelled_before_the_first_frame() {
        let mut state = State::default();
        assert!(state.status(true).starts_with("No "));
        let cancel = state.begin().unwrap();
        assert_eq!(state.begin().unwrap_err(), state.status(false));
        check(&cancel).unwrap();
        state.status(true);
        assert_eq!(check(&cancel).unwrap_err(), CANCELLED);
        assert!(state.begin().is_err());
    }

    #[test]
    fn party_export_never_replaces_an_existing_file_or_uses_a_title_as_a_path() {
        let dir = tempfile::tempdir().unwrap();
        let mut song = Song { artist: "A/B".into(), title: "Flight: *?\n #1".into(), length: None };
        let save = |song: &Song| publish(tempfile::NamedTempFile::new_in(dir.path()).unwrap(), dir.path(), song).unwrap();
        let first = save(&song);
        fs::write(&first, b"keep").unwrap();
        let second = save(&song);
        assert_eq!(second, dir.path().join("Party Lyrics - A B - Flight #1 (2).mp4"));
        assert_eq!(fs::read(first).unwrap(), b"keep");
        song.title = format!("../\\..//{}", "界".repeat(200));
        let path = save(&song);
        assert_eq!(path.parent(), Some(dir.path()));
        assert!(path.file_name().unwrap().len() < 205);
    }

    #[test]
    fn party_export_ends_on_the_last_sample_and_rejects_an_incomplete_movie() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("song.mp4");
        fs::write(&file, b"incomplete").unwrap();
        assert!(verify(&file, 3, 0.05).is_err());
        let Some(ffmpeg) = crate::features::find_tool("ffmpeg") else { return };
        let pcm = dir.path().join("test.pcm");
        // Not a whole number of video frames. Stereo with sound in both channels.
        let samples = 2399u64;
        let mut bytes = Vec::new();
        for i in 0..samples {
            let wave = if i % 64 < 32 { 1000i16 } else { -1000i16 };
            bytes.extend_from_slice(&wave.to_le_bytes());
            bytes.extend_from_slice(&(-wave).to_le_bytes());
        }
        fs::write(&pcm, bytes).unwrap();
        let cancel = AtomicBool::new(false);
        encode(&ffmpeg, &file, &pcm, samples, &cancel, |n, send| {
            assert_eq!(n, 3);
            let black = vec![0; (SIZE[0] * SIZE[1] * 4) as usize];
            for _ in 0..n {
                send(&black)?;
            }
            Ok(())
        })
        .unwrap();
        assert!(verify(&file, 4, 0.05).is_err());
        assert!(verify(&file, 3, 1.0).is_err());
    }
}
