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

/// What is said of the newest clip or recording: "make the clip small enough for Discord", "trim the clip to 20 seconds",
/// "cut the first ten seconds off the clip", "copy the last clip", "make a GIF of the last clip".
pub(crate) fn asked(said: &str) -> Option<Value> {
    static WORDS: LazyLock<[Regex; 17]> = LazyLock::new(|| {
        const FILM: &str = r"(?:(?:the|my|that|this|de[nms]|das|die|mein(?:e[nms]?)?|diese[nms]?) )?(?:(?:last|latest|newest|letzte[nms]?|neue?ste[nms]?) )?(?:(?:saved|screen) )?(?:clip|(?P<recording>(?:bildschirm ?)?(?:recording|aufnahme)))(?: (?:of|from|von) (?P<day>today|yesterday|heute|gestern))?";
        let into: String = format!(r"(?: (?:enough |ready |down |genug )?(?:(?:for|to|into|in|on|für|zum teilen (?:in|auf)|to (?:fit|share|send|post|upload)(?: it)?(?: into| in| on| to| over)?) )?{CHAT})?");
        const TO: &str = r"(?: down)?(?: (?:to|at|auf))?(?: (?:under|below|unter|smaller than|less than|kleiner als|at most|höchstens))? (?P<mb>\d{1,4}) ?(?:mb|megs?|megabytes?)";
        [
            format!(r"^(?:make|get|prepare|mache?)(?: me| mir)? {FILM}(?: (?:a bit|a lot|much|etwas|viel))? (?:small|smaller|tiny|fit|ready|klein|kleiner|passend|fertig){into}(?:{TO})?$"),
            format!(r"^(?:shrink|compress|reduce|verkleinere?|komprimiere?) {FILM}{into}(?:{TO})?$"),
            format!(r"^(?:get|bring|make|bringe?|mache?) {FILM}{TO}$"),
            format!(r"^(?P<copy>copy|kopiere?)(?: me| mir)? {FILM}(?: (?:to|onto|into|in) (?:the |my |die )?(?:clipboard|zwischenablage))?{into}$"),
            format!(r"^(?P<cut>cut|trim|shorten|crop|kürze?|schneide?|trimme?) {FILM}(?: down)? (?:to|auf) (?:only |just |nur )?(?:(?:the |die )?(?:last|letzten?) )?(?P<span>.+?){into}$"),
            format!(r"^(?:only |just |nur )?(?P<cut>keep|behalte?)(?: only| just| nur)? (?:the last|die letzten?) (?P<span>.+?) (?:of|from|von|vom) {FILM}{into}$"),
            format!(r"^(?P<cut>make|mache?) {FILM} (?:only |just |nur )?(?P<span>.+?) (?:long|lang)$"),
            format!(r"^(?P<cut>cut|trim|remove|chop|drop|delete|take off)(?: off| out| away)? (?:the )?(?P<end>first|last) (?P<span>.+?)(?: (?:off|of|from|out|away))+ {FILM}{into}$"),
            format!(r"^(?P<cut>schneide?|nimm|entferne?|kürze?|lösche?) (?:die |den )?(?P<end>erste|letzte)n? (?P<span>.+?) (?:(?:vom|von|aus|an|am) )?{FILM}s?(?: ab| weg| raus| heraus)?$"),
            format!(r"^(?:make|create|mache?|erstelle?)(?: me| mir)? (?:an? |ein )?(?:animated )?(?P<gif>gif) (?:of|from|out of|with|aus|von|vom|mit) (?:(?:the |den )?(?:last|letzten?) (?P<span>.+?) (?:of|from|von|vom|aus) )?{FILM}{into}$"),
            format!(r"^(?:turn|convert|make) {FILM} (?:in)?to (?:an? )?(?P<gif>gif){into}$"),
            format!(r"^(?:mache?|erstelle?|wandle?)(?: mir)? (?:aus |von )?{FILM} (?:in )?(?:ein |einen )?(?P<gif>gif)(?: um)?$"),
            // ("It" is the clip where a chat, a GIF or its seconds are spoken of.)
            format!(r"^(?:make|get|mache?) (?:it|that|this|es|das) (?:small enough|small|smaller|fit|ready|klein genug|kleiner) (?:for|to fit(?: into| in)?|für) {CHAT}$"),
            format!(r"^(?P<copy>copy) (?:it|that|this) for {CHAT}$"),
            r"^(?:make|create|mache?|erstelle?)(?: me| mir)? (?:an? |ein )?(?P<gif>gif)(?: (?:(?:of|from|out of) (?:it|that|this)|davon|daraus))?$".to_string(),
            r"^(?P<cut>trim|cut) (?:it|that|this)(?: down)? to (?:(?:the )?last )?(?P<span>.+)$".to_string(),
            // (Of what the screen just showed.)
            r"^(?:make|create|mache?|erstelle?)(?: me| mir)? (?:an? |ein )?(?P<now>gif) (?:of|from|aus|von) (?:the |den |der )?(?:last|letzten?) (?P<span>.+)$".to_string(),
        ]
        .map(|words| re(&words))
    });
    let c = WORDS.iter().find_map(|words| words.captures(said))?;
    let words: Vec<&str> = c.name("span").map(|span| span.as_str().split_whitespace().collect()).unwrap_or_default();
    let span = match words[..] {
        [] => None,
        ["minute"] => Some(60),
        ["second" | "sekunde"] => Some(1),
        _ => Some(crate::listening_lock::span_in(&words).filter(|(_, at)| *at == (0..words.len()))?.0.as_secs()),
    };
    if c.name("now").is_some() {
        return Some(json!({ "seconds": span, "gif": true }));
    }
    let film = if c.name("recording").is_some() { "recording" } else { c.name("day").map_or("clip", |day| day_of(day.as_str())) };
    if c.name("gif").is_some() {
        return Some(json!({ "action": "gif", "of": film, "seconds": span }));
    }
    let limit = c.name("mb").and_then(|mb| mb.as_str().parse().ok()).or_else(|| c.name("chat").map(|chat| limit_of(chat.as_str())));
    let as_it_is = c.name("copy").is_some() || c.name("cut").is_some();
    let off = c.name("end").map(|end| if matches!(end.as_str(), "first" | "erste") { "front" } else { "back" });
    let mut args = json!({
        "action": "share",
        "of": film,
        "seconds": span.filter(|_| off.is_none()),
        "limit_mb": limit.or((!as_it_is).then_some(10.0)),
    });
    if let Some(off) = off {
        args[off] = span.into();
    }
    Some(args)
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

/// A day as the clips' days are named.
pub(crate) fn day_of(said: &str) -> &'static str {
    match said {
        "today" | "heute" => "today",
        "yesterday" | "gestern" => "yesterday",
        _ => "week",
    }
}

/// How long a film is, by what ffmpeg tells of it.
pub(crate) fn length(told: &str) -> Option<f64> {
    about(told).map(|about| about.long)
}

/// What is kept of a film of `long` seconds, and its name: the last `seconds`, or all but its `front` or its `back`. (True:
/// it ends where the film does.) None: there is nothing to cut.
fn part(args: &Value, long: f64) -> Option<(bool, f64, String)> {
    let secs = |name: &str| num_arg(args, &[name]).map(|secs| secs.max(1.0)).filter(|secs| *secs < long);
    let last = secs("seconds").map(|last| (true, last, format!("last {last:.0} s")));
    last.or_else(|| secs("front").map(|front| (true, long - front, format!("from {front:.0} s")))).or_else(|| secs("back").map(|back| (false, long - back, format!("first {:.0} s", long - back))))
}

/// Whether the clip `name` was cut out of the clip `whole`.
pub(crate) fn cut_from(name: &str, whole: &str) -> bool {
    static PART: LazyLock<Regex> = LazyLock::new(|| re(r"^ (?:last|from|first) \d+ s\b"));
    name.strip_prefix(whole).is_some_and(|rest| PART.is_match(rest))
}

/// Where `film` goes when it is made anew. A part of a clip is a clip of its own, in a folder that carries its name;
/// anything else lies beside the whole.
fn place(film: &Path, part: Option<&str>) -> PathBuf {
    let name = |of: Option<&std::ffi::OsStr>| of.map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let stem = name(film.file_stem());
    match (part, film.parent()) {
        (Some(part), Some(home)) if stem == "clip" => home.with_file_name(format!("{} {part}", name(home.file_name()))).join("clip.mp4"),
        (part, _) => film.with_file_name(format!("{stem} {}.mp4", part.unwrap_or("small"))),
    }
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

/// `film`, or the part of it that is asked for, as a file of at most `limit` bytes, and how long a part is. (Err(Some): how
/// many seconds are too many for it.)
async fn fitted(film: &Path, args: &Value, limit: Option<f64>) -> Result<(PathBuf, Option<f64>), Result<f64, String>> {
    let small = limit.is_none_or(|limit| size(film) <= limit);
    let cut = ["seconds", "front", "back"].iter().any(|part| num_arg(args, &[part]).is_some());
    if !cut && small {
        return Ok((film.to_path_buf(), None));
    }
    let ffmpeg = find_tool("ffmpeg").ok_or(Err(NO_FFMPEG.to_string()))?;
    let told = crate::shell::run_helper(&ffmpeg, [Path::new("-hide_banner"), Path::new("-i"), film], None, &[], Duration::from_secs(20)).await.map_err(|e| Err(e.to_string()))?;
    let about = about(&String::from_utf8_lossy(&told.stderr)).ok_or(Err("That film cannot be read, Sir.".to_string()))?;
    let part = part(args, about.long);
    if part.is_none() && small {
        return if limit.is_some() { Ok((film.to_path_buf(), None)) } else { Err(Err(format!("It is only {} long, Sir.", crate::reminders::spoken_duration(about.long as i64)))) };
    }
    let out = place(film, part.as_ref().map(|(.., name)| name.as_str()));
    let (at_end, long, _) = part.clone().unwrap_or((true, about.long, String::new()));
    let mut how = limit.map(|limit| plan(about, long, limit).ok_or(Ok(long))).transpose()?;
    let home = out.parent().unwrap_or(film);
    std::fs::create_dir_all(home).map_err(|e| Err(format!("{} could not be created: {e}", home.display())))?;
    let mut done = write(&ffmpeg, film, &out, (at_end, long), how).await;
    // (An encoder takes the figure it is given for an average: once more, a little smaller, where it came out too large.)
    if let (Ok(()), Some(limit), Some(bits)) = (&done, limit, how.as_mut().map(|(bits, ..)| bits)) {
        if size(&out) > limit {
            *bits *= limit / size(&out) * 0.95;
            done = write(&ffmpeg, film, &out, (at_end, long), how).await;
        }
        if done.is_ok() && size(&out) > limit {
            done = Err(format!("It stayed at {:.1} megabytes, Sir.", size(&out) / MB));
        }
    }
    if done.is_err() && part.is_some() {
        let _ = std::fs::remove_file(&out);
        let _ = std::fs::remove_dir(home); // (Only a folder with nothing in it goes.)
    }
    done.map(|()| (out, part.map(|_| long))).map_err(Err)
}

const NO_FFMPEG: &str = "I need ffmpeg for that, Sir, and it is not on this PC.";

/// `film`, or the part of it that is asked for, as a file of at most `limit` megabytes, and on the clipboard.
pub(crate) async fn ready(ctx: &ToolContext, film: &Path, args: &Value, limit: Option<f64>) -> Result<String, String> {
    match fitted(film, args, limit.map(|mb| mb * MB)).await {
        Ok((out, long)) => Ok(handed(ctx, &out, long).await),
        Err(Err(why)) => Err(why),
        Err(Ok(long)) => {
            ctx.focus.note_offer(crate::focus::PendingOffer { tool: "save_instant_replay".into(), args: json!({"action": "share", "film": film.to_string_lossy(), "seconds": 60, "limit_mb": limit}), terminate: None });
            let line = format!("It is {} long, Sir: at {:.0} megabytes nothing would be left to see. Shall I take its last minute?", crate::reminders::spoken_duration(long as i64), limit.unwrap_or_default());
            Ok(spoken(&line, &line))
        }
    }
}

/// `film` as a file of at most `mb` megabytes, for a chat he sends it to himself.
pub(crate) async fn fit(film: &Path, mb: f64) -> Result<PathBuf, String> {
    match fitted(film, &json!({}), Some(mb * MB)).await {
        Ok((out, _)) => Ok(out),
        Err(Err(why)) => Err(why),
        Err(Ok(long)) => Err(format!("It is {} long, Sir: too long for {mb:.0} megabytes.", crate::reminders::spoken_duration(long as i64))),
    }
}

/// `out` on the clipboard, and what he says of it (`long`: how long a part is).
async fn handed(ctx: &ToolContext, out: &Path, long: Option<f64>) -> String {
    let copied = crate::clipboard::write_file(out).await.is_ok();
    ctx.focus.note_file(out);
    let mb = size(out) / MB;
    let size = if mb < 10.0 { format!("{mb:.1}") } else { format!("{mb:.0}") };
    let display = format!("{size} MB{}.\nVideo: {}\nFolder: {}", if copied { ", on the clipboard" } else { "" }, out.display(), out.parent().unwrap_or(out).display());
    let line = match long {
        Some(long) => format!("It is {} long now{}, Sir.", crate::reminders::spoken_duration(long.round() as i64), if copied { " and on your clipboard" } else { "" }),
        None if copied => format!("It has {size} megabytes and is on your clipboard, Sir."),
        None => format!("It has {size} megabytes, Sir, and lies beside the original."),
    };
    spoken(display, line)
}

/// ffmpeg, behind everything else.
pub(crate) async fn run(ffmpeg: &Path, args: Vec<String>, limit: Duration) -> std::io::Result<crate::shell::HelperOutput> {
    if cfg!(unix) {
        let args = ["-n".to_string(), "15".into(), ffmpeg.to_string_lossy().into_owned()].into_iter().chain(args);
        return crate::shell::run_helper(Path::new("nice"), args, None, &[], limit).await;
    }
    crate::shell::run_helper(ffmpeg, args, None, &[], limit).await
}

/// The last (or the first) `long` seconds of `film`, written small (`how`: bits, height, pictures a second) or as good as it
/// is: by the graphics card where there is one of NVIDIA's, otherwise by the processor.
async fn write(ffmpeg: &Path, film: &Path, out: &Path, (at_end, long): (bool, f64), how: Option<(f64, f64, f64)>) -> Result<(), String> {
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
        let mut args = ["-hide_banner", "-loglevel", "error", "-y"].map(String::from).to_vec();
        if card {
            args.extend(["-hwaccel", "cuda", "-hwaccel_output_format", "cuda"].map(String::from));
        }
        args.extend(if at_end { ["-sseof".into(), format!("-{long:.2}")] } else { ["-t".into(), format!("{long:.2}")] });
        args.extend(["-i".into(), film.to_string_lossy().into_owned(), "-vf".into(), filter]);
        args.extend(encoder.split(' ').map(String::from));
        args.extend(["-c:a", "aac", "-b:a", if how.is_some() { "96k" } else { "160k" }, "-movflags", "+faststart"].map(String::from));
        args.push(out.to_string_lossy().into_owned());
        match run(ffmpeg, args, Duration::from_secs(600)).await {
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
    ready(ctx, &film, args, num_arg(args, &["limit_mb"])).await
}

/// The last seconds of a clip or a recording as a GIF that a chat takes, and on the clipboard.
pub(crate) async fn gif(ctx: &ToolContext, args: &Value, newest: Option<PathBuf>) -> Result<String, String> {
    let Some(film) = newest.filter(|film| film.is_file()) else { return Ok(spoken("There is none yet.", "There is none yet, Sir.")) };
    let out = film.with_extension("gif");
    animate(&find_tool("ffmpeg").ok_or(NO_FFMPEG)?, &film, &out, num_arg(args, &["seconds"])).await?;
    Ok(handed(ctx, &out, None).await)
}

/// (A GIF keeps its pictures nearly whole: eight seconds of one take what a minute of film does.)
async fn animate(ffmpeg: &Path, film: &Path, out: &Path, seconds: Option<f64>) -> Result<(), String> {
    for (width, fps) in [(480, 15), (400, 12), (320, 8)] {
        let filter = format!("fps={fps},scale={width}:-2:flags=lanczos,split[a][b];[a]palettegen=stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=4:diff_mode=rectangle");
        let last = format!("-{:.2}", seconds.unwrap_or(8.0).clamp(1.0, 30.0));
        let args = ["-hide_banner", "-loglevel", "error", "-y", "-sseof", &last, "-i", &film.to_string_lossy(), "-an", "-vf", &filter, &out.to_string_lossy()].map(String::from).to_vec();
        let done = run(ffmpeg, args, Duration::from_secs(180)).await.map_err(|e| e.to_string())?;
        if !done.success() {
            return Err(format!("The GIF could not be written, Sir: {}", String::from_utf8_lossy(&done.stderr).trim().chars().take(160).collect::<String>()));
        }
        if size(out) <= 10.0 * MB {
            break;
        }
    }
    Ok(())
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
        for said in ["trim the last clip to 20 seconds", "cut this clip down to 20 seconds", "make the clip only 20 seconds long", "kürze den letzten clip auf 20 sekunden", "behalte nur die letzten 20 sekunden vom clip"] {
            assert_eq!(asked(said), clip(Some(20), None), "{said}");
        }
        for (said, off, seconds) in [
            ("cut the first ten seconds off the last clip", "front", 10), ("remove the first second from this clip", "front", 1), ("schneide die ersten zehn sekunden vom letzten clip ab", "front", 10),
            ("cut off the last 5 seconds of the clip", "back", 5), ("trim the last 5 seconds off the clip", "back", 5), ("lösche die letzten fünf sekunden des clips", "back", 5),
        ] {
            let args = asked(said).unwrap_or_default();
            assert_eq!((&args[off], &args["seconds"], &args["limit_mb"]), (&json!(seconds), &Value::Null, &Value::Null), "{said}");
        }
        assert_eq!(asked("make a gif of the last ten seconds"), Some(json!({"seconds": 10, "gif": true})));
        assert_eq!(asked("make it small enough for discord"), clip(None, Some(10.0)));
        assert_eq!(asked("trim it to 20 seconds"), clip(Some(20), None));
        assert_eq!(asked("trim the clip from yesterday to 20 seconds").unwrap()["of"], "yesterday");
        for (said, seconds) in [("make a gif of it", None), ("mach ein gif davon", None), ("make a gif of the last clip", None), ("make me a gif out of this clip", None), ("make a gif of the last five seconds of the clip", Some(5)), ("turn the clip into a gif for discord", None), ("mach aus dem letzten clip ein gif", None), ("mach ein gif aus dem clip", None)] {
            assert_eq!(asked(said), Some(json!({"action": "gif", "of": "clip", "seconds": seconds})), "{said}");
        }
        assert_eq!(asked("make the screen recording small enough for discord").unwrap()["of"], "recording");
        assert_eq!(asked("mach die aufnahme kleiner").unwrap()["of"], "recording");
        for said in ["make the window smaller", "copy that", "copy the text", "cut the grass", "clip that", "play the last clip", "make a clip", "make the video smaller", "delete the last clip", "send the clip to max", "cut the clip to the last song", "cut the clip to pieces", "make it small", "copy it", "cut it to size", "trim it", "make a gif of the last party", "cut the first scene of the clip", "make a gif of my cat", "trim the hedge to 20 centimetres", "make the text smaller for discord"] {
            assert_eq!(asked(said), None, "{said}");
        }
        assert_eq!((limit_said("clip that for discord"), limit_said("clip the last 30 seconds for whatsapp."), limit_said("clip that")), (Some(10.0), Some(16.0), None));
    }

    /// A part of a clip is a clip of its own beside it; a part of a recording lies in the recordings' folder.
    #[test]
    fn a_part_of_a_clip_is_a_clip() {
        let kept = |args: Value| part(&args, 60.0);
        assert_eq!(kept(json!({"seconds": 20})), Some((true, 20.0, "last 20 s".into())));
        assert_eq!(kept(json!({"front": 10})), Some((true, 50.0, "from 10 s".into())));
        assert_eq!(kept(json!({"back": 5})), Some((false, 55.0, "first 55 s".into())));
        assert_eq!((kept(json!({"seconds": 90})), kept(json!({"back": 60})), kept(json!({}))), (None, None, None));
        let clip = Path::new("/clips/best goal/clip.mp4");
        assert_eq!(place(clip, Some("last 20 s")), Path::new("/clips/best goal last 20 s/clip.mp4"));
        assert_eq!(place(clip, None), Path::new("/clips/best goal/clip small.mp4"));
        assert_eq!(place(Path::new("/films/screen 1.mp4"), Some("last 20 s")), Path::new("/films/screen 1 last 20 s.mp4"));
        assert!(cut_from("best goal last 20 s", "best goal") && cut_from("best goal from 10 s last 20 s", "best goal"));
        assert!(!cut_from("best goal", "best goal") && !cut_from("best goal last round", "best goal") && !cut_from("best goals", "best goal"));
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
        for (args, limit) in [(json!({}), Some(10.0 * MB)), (json!({"seconds": 10}), Some(10.0 * MB)), (json!({"seconds": 7}), None), (json!({"front": 3}), None), (json!({"back": 3}), None), (json!({}), Some(0.5 * MB)), (json!({"seconds": 900}), None)] {
            let since = std::time::Instant::now();
            let out = fitted(&film, &args, limit).await.map(|(out, long)| (size(&out) / MB, long, out));
            println!("{args} {limit:?}: {out:?} in {:.1} s", since.elapsed().as_secs_f32());
        }
        let (since, out) = (std::time::Instant::now(), film.with_extension("gif"));
        let done = animate(&find_tool("ffmpeg").unwrap(), &film, &out, None).await;
        println!("gif: {done:?} {:.1} MB in {:.1} s", size(&out) / MB, since.elapsed().as_secs_f32());
        let since = std::time::Instant::now();
        let (long, picture) = crate::clip_shelf::look(&find_tool("ffmpeg").unwrap(), &film).await;
        let light = picture.map(|p| (p.size, p.pixels.iter().map(|c| c.g() as usize).sum::<usize>() / p.pixels.len()));
        println!("picture: {long:?} s, {light:?} in {:.1} s", since.elapsed().as_secs_f32());
    }
}
