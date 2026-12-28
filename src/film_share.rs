//! A clip or a recording of the screen made ready to be shared: small enough for a chat, or only its last seconds, and
//! on the clipboard, to be pasted anywhere. He sends nothing himself.

use crate::features::{find_tool, num_arg, spoken};
use crate::pattern::{re, Regex};
use crate::tools::ToolContext;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::Duration;

const MB: f64 = 1_048_576.0;
/// The chats, and what each takes as a file (Discord without Nitro; WhatsApp as a video).
const CHAT: &str = r"(?P<chat>discord|whatsapp|telegram|signal|(?:an? )?(?:e ?)?mail|(?:a |the |einen )?chat|sharing|zum teilen)";

fn limit_of(chat: &str) -> f64 {
    match chat {
        "whatsapp" => 16.0,
        chat if chat.contains("mail") => 20.0,
        _ => 10.0,
    }
}

/// "Clip that for Discord": how large the clip may be then.
pub(crate) fn limit_said(said: &str) -> Option<f64> {
    static FOR: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"\b(?:for|für) {CHAT}$")));
    FOR.captures(said.trim_end_matches(['.', '!', '?'])).map(|c| limit_of(&c["chat"]))
}

/// What is said of the newest clip or recording: "make the clip small enough for Discord", "cut the clip to the last ten
/// seconds", "copy the last clip".
pub(crate) fn asked(said: &str) -> Option<Value> {
    static WORDS: LazyLock<[Regex; 6]> = LazyLock::new(|| {
        const FILM: &str = r"(?:(?:the|my|that|this|den|das|die|meinen?|diesen?) )?(?:(?:last|latest|newest|letzten?|neue?sten?) )?(?:(?:saved|screen) )?(?:clip|(?P<recording>(?:bildschirm ?)?(?:recording|aufnahme)))";
        let into: String = format!(r"(?: (?:enough |ready |down |genug )?(?:(?:for|to|into|in|on|für|zum teilen (?:in|auf)|to (?:fit|share|send|post|upload)(?: it)?(?: into| in| on| to| over)?) )?{CHAT})?");
        const TO: &str = r"(?: down)?(?: (?:to|at|auf))?(?: (?:under|below|unter|smaller than|less than|kleiner als|at most|höchstens))? (?P<mb>\d{1,4}) ?(?:mb|megs?|megabytes?)";
        [
            format!(r"^(?:make|get|prepare|mache?)(?: me| mir)? {FILM}(?: (?:a bit|a lot|much|etwas|viel))? (?:small|smaller|tiny|fit|ready|klein|kleiner|passend|fertig){into}(?:{TO})?$"),
            format!(r"^(?:shrink|compress|reduce|verkleinere?|komprimiere?) {FILM}{into}(?:{TO})?$"),
            format!(r"^(?:get|bring|make|bringe?|mache?) {FILM}{TO}$"),
            format!(r"^(?P<copy>copy|kopiere?)(?: me| mir)? {FILM}(?: (?:to|onto|into|in) (?:the |my |die )?(?:clipboard|zwischenablage))?{into}$"),
            format!(r"^(?P<cut>cut|trim|shorten|crop|kürze?|schneide?|trimme?) {FILM}(?: down)? (?:to|auf) (?:only |just |nur )?(?:the |die )?(?:last|letzten?) (?P<span>.+?){into}$"),
            format!(r"^(?:only |just )?(?P<cut>keep)(?: only| just)? the last (?P<span>.+?) (?:of|from) {FILM}{into}$"),
        ]
        .map(|words| re(&words))
    });
    let c = WORDS.iter().find_map(|words| words.captures(said))?;
    let words: Vec<&str> = c.name("span").map(|span| span.as_str().split_whitespace().collect()).unwrap_or_default();
    let last = match words[..] {
        [] => None,
        ["minute"] => Some(60),
        _ => Some(crate::listening_lock::span_in(&words).filter(|(_, at)| *at == (0..words.len()))?.0.as_secs()),
    };
    let limit = c.name("mb").and_then(|mb| mb.as_str().parse().ok()).or_else(|| c.name("chat").map(|chat| limit_of(chat.as_str())));
    let as_it_is = c.name("copy").is_some() || c.name("cut").is_some();
    Some(json!({
        "action": "share",
        "of": if c.name("recording").is_some() { "recording" } else { "clip" },
        "seconds": last,
        "limit_mb": limit.or((!as_it_is).then_some(10.0)),
    }))
}

/// The film itself: how long it is, its picture and how many of them a second.
#[derive(Debug, Clone, Copy, PartialEq)]
struct About {
    long: f64,
    width: f64,
    height: f64,
    fps: f64,
}

/// What ffmpeg tells of a file it is given.
fn about(told: &str) -> Option<About> {
    static LINE: LazyLock<Regex> = LazyLock::new(|| re(r"(?s)Duration: (\d+):(\d+):([\d.]+).*?Video: .*? (\d{2,5})x(\d{2,5})\b.*?([\d.]+) (?:fps|tbr)"));
    let c = LINE.captures(told)?;
    let figure = |at: usize| c[at].parse::<f64>().ok();
    Some(About { long: figure(1)? * 3600.0 + figure(2)? * 60.0 + figure(3)?, width: figure(4)?, height: figure(5)?, fps: figure(6)? })
}

/// How a film of `long` seconds is written so that it stays under `limit` bytes: the picture's bits a second, its height
/// and how many pictures a second. None: nothing would be left to see.
fn plan(film: About, long: f64, limit: f64) -> Option<(f64, f64, f64)> {
    let bits = limit * 0.93 * 8.0 / long.max(1.0) - 96_000.0;
    if bits < 250_000.0 {
        return None;
    }
    let fps = if bits > 2_500_000.0 { film.fps.min(60.0) } else { film.fps.min(30.0) };
    let shape = film.width / film.height.max(1.0);
    // (Some 0.04 bits for each point of the picture: with fewer H.264 falls into blocks.)
    let height = [2160.0, 1440.0, 1080.0, 720.0, 540.0, 432.0].into_iter().find(|h| h * h * shape * fps * 0.04 <= bits).unwrap_or(360.0);
    Some((bits, height.min(film.height), fps))
}

fn size(file: &Path) -> f64 {
    std::fs::metadata(file).map_or(0.0, |about| about.len() as f64)
}

/// `film`, or its last `seconds`, as a file of at most `limit` bytes. (Err(Some): how many seconds are too many for it.)
async fn fitted(film: &Path, seconds: Option<f64>, limit: Option<f64>) -> Result<PathBuf, Result<f64, String>> {
    if seconds.is_none() && limit.is_none_or(|limit| size(film) <= limit) {
        return Ok(film.to_path_buf());
    }
    let ffmpeg = find_tool("ffmpeg").ok_or(Err("I need ffmpeg for that, Sir, and it is not on this PC.".to_string()))?;
    let told = crate::shell::run_helper(&ffmpeg, [Path::new("-hide_banner"), Path::new("-i"), film], None, &[], Duration::from_secs(20)).await.map_err(|e| Err(e.to_string()))?;
    let about = about(&String::from_utf8_lossy(&told.stderr)).ok_or(Err("That film cannot be read, Sir.".to_string()))?;
    let long = seconds.map_or(about.long, |last| last.clamp(1.0, about.long));
    let name = film.file_stem().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let out = film.with_file_name(format!("{name} {}.mp4", if limit.is_some() { "small".to_string() } else { format!("last {long:.0} s") }));
    let Some(limit) = limit else {
        write(&ffmpeg, film, &out, long, None).await.map_err(Err)?;
        return Ok(out);
    };
    let mut how = plan(about, long, limit).ok_or(Ok(long))?;
    // (An encoder takes the figure it is given for an average: once more, a little smaller, where it came out too large.)
    for _ in 0..2 {
        write(&ffmpeg, film, &out, long, Some(how)).await.map_err(Err)?;
        if size(&out) <= limit {
            return Ok(out);
        }
        how.0 *= limit / size(&out) * 0.95;
    }
    Err(Err(format!("It stayed at {:.1} megabytes, Sir.", size(&out) / MB)))
}

/// `film`, or its last `seconds`, as a file of at most `limit` megabytes, and on the clipboard.
pub(crate) async fn ready(ctx: &ToolContext, film: &Path, seconds: Option<f64>, limit: Option<f64>) -> Result<String, String> {
    let out = match fitted(film, seconds, limit.map(|mb| mb * MB)).await {
        Ok(out) => out,
        Err(Err(why)) => return Err(why),
        Err(Ok(long)) => {
            ctx.focus.note_offer(crate::focus::PendingOffer { tool: "save_instant_replay".into(), args: json!({"action": "share", "film": film.to_string_lossy(), "seconds": 60, "limit_mb": limit}), terminate: None });
            let line = format!("It is {} long, Sir: at {:.0} megabytes nothing would be left to see. Shall I take its last minute?", crate::reminders::spoken_duration(long as i64), limit.unwrap_or_default());
            return Ok(spoken(&line, &line));
        }
    };
    let copied = crate::clipboard::write_file(&out).await;
    ctx.focus.note_file(&out);
    let mb = size(&out) / MB;
    let size = if mb < 10.0 { format!("{mb:.1}") } else { format!("{mb:.0}") };
    let display = format!("{size} MB{}.\nVideo: {}\nFolder: {}", if copied.is_ok() { ", on the clipboard" } else { "" }, out.display(), out.parent().unwrap_or(&out).display());
    Ok(spoken(display, if copied.is_ok() { format!("It has {size} megabytes and is on your clipboard, Sir.") } else { format!("It has {size} megabytes, Sir, and lies beside the original.") }))
}

/// The last `long` seconds of `film`, written small (`how`: bits, height, pictures a second) or as good as it is: by the
/// graphics card where there is one of NVIDIA's, otherwise by the processor, behind everything else.
async fn write(ffmpeg: &Path, film: &Path, out: &Path, long: f64, how: Option<(f64, f64, f64)>) -> Result<(), String> {
    let mut last = String::new();
    for card in [true, false] {
        let scale = if card { "scale_cuda" } else { "scale" };
        let encoder = match (card, how) {
            (true, Some((bits, ..))) => format!("-c:v h264_nvenc -preset p6 -tune hq -rc vbr -multipass fullres -spatial-aq 1 -bf 2 -b:v {bits:.0} -maxrate {:.0} -bufsize {:.0}", bits * 1.5, bits * 2.0),
            (false, Some((bits, ..))) => format!("-c:v libx264 -preset medium -pix_fmt yuv420p -b:v {bits:.0} -maxrate {:.0} -bufsize {:.0}", bits * 1.5, bits * 2.0),
            (true, None) => "-c:v h264_nvenc -cq 21".to_string(),
            (false, None) => "-c:v libx264 -preset veryfast -crf 21 -pix_fmt yuv420p".to_string(),
        };
        let filter = how.map_or(format!("{scale}=-2:trunc(ih/2)*2"), |(_, height, fps)| format!("fps={fps:.0},{scale}=-2:{:.0}", (height / 2.0).floor() * 2.0));
        let mut args: Vec<String> = if cfg!(unix) { vec!["-n".into(), "15".into(), ffmpeg.to_string_lossy().into_owned()] } else { Vec::new() };
        args.extend(["-hide_banner", "-loglevel", "error", "-y"].map(String::from));
        if card {
            args.extend(["-hwaccel", "cuda", "-hwaccel_output_format", "cuda"].map(String::from));
        }
        args.extend(["-sseof".into(), format!("-{long:.2}"), "-i".into(), film.to_string_lossy().into_owned(), "-vf".into(), filter]);
        args.extend(encoder.split(' ').map(String::from));
        args.extend(["-c:a", "aac", "-b:a", if how.is_some() { "96k" } else { "160k" }, "-movflags", "+faststart"].map(String::from));
        args.push(out.to_string_lossy().into_owned());
        match crate::shell::run_helper(if cfg!(unix) { Path::new("nice") } else { ffmpeg }, args, None, &[], Duration::from_secs(600)).await {
            Ok(done) if done.success() && size(out) > 2_000.0 => return Ok(()),
            Ok(done) => last = String::from_utf8_lossy(&done.stderr).trim().chars().take(200).collect(),
            Err(e) => last = e.to_string(),
        }
    }
    Err(format!("The film could not be written, Sir: {last}"))
}

/// The clip or the recording that is meant, made ready.
pub(crate) async fn share(ctx: &ToolContext, args: &Value, newest: Option<PathBuf>) -> Result<String, String> {
    let film = args["film"].as_str().map(PathBuf::from).or(newest);
    let Some(film) = film.filter(|film| film.is_file()) else { return Ok(spoken("There is none yet.", "There is none yet, Sir.")) };
    ready(ctx, &film, num_arg(args, &["seconds"]), num_arg(args, &["limit_mb"])).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clip_is_made_ready_by_word() {
        let clip = |seconds: Option<u64>, limit: Option<f64>| Some(json!({"action": "share", "of": "clip", "seconds": seconds, "limit_mb": limit}));
        for said in ["make the clip small enough for discord", "make the last clip smaller for discord", "make that clip fit discord", "shrink the clip for discord", "compress my last clip", "get the clip ready for discord", "make the clip smaller", "mach den clip klein genug für discord", "mach den letzten clip kleiner", "verkleinere den clip für discord", "komprimiere den clip", "copy the clip for discord", "kopier den clip für discord", "make the clip smaller than 10 mb"] {
            assert_eq!(asked(said), clip(None, Some(10.0)), "{said}");
        }
        assert_eq!(asked("shrink the clip to 25 megabytes"), clip(None, Some(25.0)));
        assert_eq!(asked("get the clip under 8 mb"), clip(None, Some(8.0)));
        assert_eq!(asked("make the clip small enough for whatsapp"), clip(None, Some(16.0)));
        assert_eq!(asked("copy the last clip"), clip(None, None));
        assert_eq!(asked("kopier mir den letzten clip in die zwischenablage"), clip(None, None));
        for said in ["cut the clip to the last ten seconds", "trim the last clip down to the last 10 seconds", "keep only the last ten seconds of the clip", "kürz den clip auf die letzten zehn sekunden", "schneide den clip auf die letzten 10 sekunden"] {
            assert_eq!(asked(said), clip(Some(10), None), "{said}");
        }
        assert_eq!(asked("cut the clip to the last 15 seconds for discord"), clip(Some(15), Some(10.0)));
        assert_eq!(asked("make the screen recording small enough for discord").unwrap()["of"], "recording");
        assert_eq!(asked("mach die aufnahme kleiner").unwrap()["of"], "recording");
        for said in ["make the window smaller", "copy that", "copy the text", "cut the grass", "clip that", "play the last clip", "make a clip", "make the video smaller", "delete the last clip", "send the clip to max", "cut the clip to the last song", "make the text smaller for discord"] {
            assert_eq!(asked(said), None, "{said}");
        }
        assert_eq!((limit_said("clip that for discord"), limit_said("clip the last 30 seconds for whatsapp."), limit_said("clip that")), (Some(10.0), Some(16.0), None));
    }

    /// The figures keep the film under its limit, and the picture as large as the bits carry.
    #[test]
    fn a_small_film_is_as_large_as_its_bits_allow() {
        let film = about("Input #0, mov, from 'clip.mp4':\n  Duration: 00:01:00.05, start: 0.000000, bitrate: 51000 kb/s\n  Stream #0:0[0x1](und): Video: h264 (High) (avc1 / 0x31637661), yuv420p(tv, bt709), 2560x1440 [SAR 1:1 DAR 16:9], 50800 kb/s, 60 fps, 60 tbr, 15360 tbn").unwrap();
        assert_eq!(film, About { long: 60.05, width: 2560.0, height: 1440.0, fps: 60.0 });
        let at = |long: f64, mb: f64| plan(film, long, mb * MB);
        assert_eq!(at(60.0, 10.0).map(|(_, height, fps)| (height, fps)), Some((720.0, 30.0)));
        assert_eq!(at(10.0, 10.0).map(|(_, height, fps)| (height, fps)), Some((1080.0, 60.0)));
        assert_eq!(at(20.0, 500.0).map(|(_, height, fps)| (height, fps)), Some((1440.0, 60.0)));
        assert_eq!(at(1800.0, 10.0), None);
        for (long, mb) in [(5.0, 10.0), (60.0, 10.0), (200.0, 10.0), (60.0, 16.0)] {
            let (bits, ..) = at(long, mb).unwrap();
            assert!((bits + 96_000.0) * long / 8.0 < mb * MB * 0.95, "{long} s in {mb} MB");
        }
    }

    /// By hand, with ffmpeg: `JAI_FILM=<a film> cargo test a_real_film_gets_small -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore = "writes a film beside the one it is given"]
    async fn a_real_film_gets_small() {
        let film = PathBuf::from(std::env::var("JAI_FILM").expect("JAI_FILM"));
        for (seconds, limit) in [(None, Some(10.0 * MB)), (Some(10.0), Some(10.0 * MB)), (Some(7.0), None), (None, Some(0.5 * MB))] {
            let since = std::time::Instant::now();
            let out = fitted(&film, seconds, limit).await.map(|out| (out.file_name().map(|name| name.to_owned()), size(&out) / MB));
            println!("{seconds:?} {limit:?}: {out:?} in {:.1} s", since.elapsed().as_secs_f32());
        }
    }
}
