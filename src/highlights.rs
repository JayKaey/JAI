//! Highlights: while a game runs J.A.I. keeps the moments worth keeping by himself. Somebody laughs
//! out loud or shouts, at Sir's microphone or in his call (`sound_sense` tells it from talk), and the
//! last half minute is saved as "clip that" would save it. And the clips of a day become one film.

use crate::features::{find_tool, spoken, stamp};
use crate::pattern::{re, Regex};
use crate::sound_sense;
use crate::tools::ToolContext;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant, SystemTime};

const STORE: &str = "highlights";
/// How long a clip is, how long he waits for what comes of the moment, how far apart two clips are,
/// and how many one game gets.
const LONG: u64 = 30;
const AFTER: Duration = Duration::from_secs(6);
const APART: Duration = Duration::from_secs(60);
const MOST: usize = 15;
/// How the folder of a clip he saved by himself begins, and that of a joined film.
const MARK: &str = "Highlight ";
const FILM: &str = "Film ";
/// The model's window: two seconds at 16 kHz.
const WINDOW: usize = 32_000;

static ON: AtomicBool = AtomicBool::new(false);
/// The game, how many of its moments were kept, and when the last one was.
static KEPT: Mutex<Option<(String, usize, Instant)>> = Mutex::new(None);

pub fn on() -> bool {
    ON.load(Relaxed)
}

/// At the start: what Sir chose.
pub fn start() {
    ON.store(crate::kit::get(STORE, "on").is_some_and(|on| on == true), Relaxed);
}

/// Whether somebody laughs out loud or shouts (the model's kinds of sound: laughter, giggle, snicker,
/// belly laugh, chuckle; shout, bellow, whoop, yell, battle cry, screaming, cheering).
fn excited(scores: &[f32]) -> bool {
    let most = |kinds: &[usize]| kinds.iter().filter_map(|kind| scores.get(*kind)).copied().fold(0.0, f32::max);
    most(&[16, 18, 19, 20, 21]) >= 0.3 || most(&[8, 9, 10, 11, 12, 13, 14, 66]) >= 0.25
}

/// Something was said, by Sir or by a friend in his call (16 kHz).
pub fn heard(pcm: &[f32], tools: &ToolContext) {
    if !on() || pcm.len() < WINDOW / 4 || crate::platform::hands_off() || crate::kit_games::playing().is_none() {
        return;
    }
    let (pcm, tools) = (pcm.to_vec(), tools.clone());
    tokio::spawn(async move {
        let found = move || pcm.chunks(WINDOW).take(8).filter(|w| w.len() >= WINDOW / 4).any(|w| sound_sense::scores(w).is_ok_and(|scores| excited(&scores)));
        if tokio::task::spawn_blocking(found).await.unwrap_or(false) {
            moment(&tools).await;
        }
    });
}

/// A sound that is no word was heard at Sir's microphone, and the model's scores of it.
pub fn sounded(scores: Option<&[f32]>, tools: &ToolContext) {
    if on() && scores.is_some_and(excited) {
        let tools = tools.clone();
        tokio::spawn(async move { moment(&tools).await });
    }
}

/// Whether this moment of `game` is to be kept: not one right after another, and not without end.
fn worth(kept: &mut Option<(String, usize, Instant)>, game: &str, now: Instant) -> bool {
    let n = match kept {
        Some((of, n, at)) if of == game => {
            if now.duration_since(*at) < APART || *n >= MOST {
                return false;
            }
            *n + 1
        }
        _ => 1,
    };
    *kept = Some((game.to_string(), n, now));
    true
}

async fn moment(tools: &ToolContext) {
    let Some(game) = crate::kit_games::playing().filter(|_| tools.stark.features.replay.is_running()) else { return };
    if !worth(&mut KEPT.lock().unwrap_or_else(|e| e.into_inner()), &game, Instant::now()) {
        return;
    }
    tokio::time::sleep(AFTER).await;
    match tools.stark.features.replay.save(tools, &json!({ "seconds": LONG, "highlight": true })).await {
        Ok(_) => tracing::info!("[HIGHLIGHT] A moment of {game} is kept."),
        Err(e) => tracing::info!("[HIGHLIGHT] Not kept: {e}"),
    }
}

/// The folder a clip lies in.
pub fn folder(args: &Value) -> String {
    if args["highlight"] == true { format!("{MARK}{}", stamp()) } else { stamp() }
}

/// The folders of clips whose name is one of these, oldest first (their names are their times).
fn folders(named: fn(&str) -> bool) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(crate::instant_replay::folder())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| named(&entry.file_name().to_string_lossy()))
        .map(|entry| entry.path())
        .collect();
    found.sort();
    found
}

/// The newest highlight, or the newest joined film.
fn play(tools: &ToolContext, film: bool) -> Result<String, String> {
    let newest = folders(if film { |name| name.starts_with(FILM) } else { by_himself }).pop().map(|folder| folder.join("clip.mp4"));
    let Some(newest) = newest.filter(|file| file.is_file()) else {
        let line = if film { "There is no film of your clips yet, Sir." } else { "There is no highlight yet, Sir." };
        return Ok(spoken(line, line));
    };
    tools.focus.note_file(&newest);
    crate::platform::open(&newest.to_string_lossy())?;
    Ok(spoken(format!("Playing {}", newest.display()), "Here it is, Sir."))
}

/// The clips he saved by himself: played, counted, or put into the bin after Sir's yes. (One Sir gave a name stays.)
pub fn own(tools: &ToolContext, args: &Value) -> Result<String, String> {
    use crate::duplicates::{to_trash, BIN};
    if crate::platform::hands_off() || crate::live_self_tester::dry() {
        return Ok(spoken(format!("The highlights: {}.", args["action"].as_str().unwrap_or("")), "Very good, Sir."));
    }
    if args["action"] == "play" {
        return play(tools, args["of"] == "film");
    }
    let own = folders(by_himself);
    let n = match own.len() {
        0 => return Ok(spoken("There are no highlights.", "There are no highlights, Sir.")),
        1 => "one highlight".to_string(),
        n => format!("{n} highlights"),
    };
    if args["action"] == "count" {
        return Ok(spoken(format!("{n}."), format!("You have {n}, Sir.")));
    }
    if args["confirmed"] == true {
        to_trash(&own)?;
        return Ok(spoken(format!("Into the {BIN}: {n}."), format!("They are in the {BIN}, Sir.")));
    }
    tools.focus.note_offer(crate::focus::PendingOffer { tool: "save_instant_replay".into(), args: json!({"action": "trash", "of": "highlights", "confirmed": true}), terminate: None });
    let asks = format!("Shall I put {n} into the {BIN}, Sir?");
    Ok(spoken(&asks, &asks))
}

fn by_himself(folder: &str) -> bool {
    folder.strip_prefix(MARK).is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit() || matches!(c, '-' | '_')))
}

/// "Save my highlights automatically", "clip it whenever I scream", "make a highlight video of today".
pub fn command(s: &str) -> Option<Value> {
    const BEST: &str = r"(?:highlights?|highlight clips?|best (?:moments?|scenes?|bits|clips?)|funny moments|automatic clips|auto[ -]?clips?|besten (?:momente|szenen|clips)|lustigen momente|automatischen clips)";
    const ALONE: &str = r"(?:by yourself|yourself|automatically|on your own|automatisch|von selbst|von alleine?|selbst|selber)";
    const LOUD: &str = r"(?:laughs?|screams?|shouts?|yells?|cheers?|freaks? out|rages?|lachen?|lacht|schreien?|schreit|brüllen?|brüllt|jubeln?|jubelt|ausrasten?|ausrastet)";
    static ORDERS: LazyLock<[(&str, Regex); 7]> = LazyLock::new(|| {
        let who = r"(?:i|we|he|she|they|someone|somebody|anyone|one of us|my friends?|ich|wir|jemand|einer|meine freunde)";
        let when = format!(r"(?:whenever|when|every time|each time|if|(?:immer )?wenn|sobald) {who} {LOUD}(?: (?:or|and|oder|und) (?:{who} )?{LOUD})*");
        let mine = format!(r"(?:all )?(?:of )?(?:my |meine |alle (?:meine |die )?|todays |the saved ){BEST}");
        let clip = r"(?:clip (?:it|that|this|the game|my screen|everything)|clip|(?:save|make|take|record) (?:a |the )?clips?|(?:mache?|speichere?|nimm) (?:einen |nen |automatisch einen )?clips?(?: auf)?)";
        [
            ("off", format!(r"^(?:(?:turn off|switch off|disable|stop) (?:the |my |die )?{BEST}(?: any ?more)?|(?:turn|switch) (?:the |my )?{BEST} off|(?:schalte?|mache?) (?:die |meine )?{BEST} (?:aus|ab)|(?:stop|dont|do not|quit) (?:sav|clipp?|mak|keep|record)(?:ing|e)? (?:my |the |any )?(?:{BEST}|clips) {ALONE}(?: any ?more)?|(?:hör auf,? )(?:{ALONE} )?(?:{BEST}|clips) zu (?:machen|speichern))$")),
            ("on", format!(r"^(?:(?:turn|switch) on (?:the |my )?{BEST}|(?:turn|switch) (?:the |my )?{BEST} on|(?:enable|start|activate|aktiviere) (?:the |my |die |meine )?{BEST}|(?:schalte?|mache?) (?:die |meine )?{BEST} (?:an|ein)|(?:save|clip|keep|record|catch|make) (?:my |the |our |all )?(?:{BEST}|clips) {ALONE}(?: (?:while|when) i (?:play|am playing|game|am gaming))?|{ALONE} (?:save|clip|keep|record) (?:my |the |our )?{BEST}|(?:speichere?|behalte?|clippe?|nimm|mache?) (?:meine |die |unsere )?(?:{BEST}|clips) {ALONE}(?: auf)?|{clip} (?:{ALONE} )?{when}|{when},? {clip})$")),
            ("folder", format!(r"^(?:(?:open|show(?: me)?|zeige?(?: mir)?|öffne) {mine}|(?:which|what|welche) {BEST} (?:did you (?:save|make|keep)|have you (?:saved|made|kept)|do i have|hast du gespeichert|gibt es)(?: today| heute)?|(?:where are|wo sind) {mine})$")),
            ("play", format!(r"^(?:play|watch|spiele?) (?:the |the last |the latest |die |die letzten? )?(?:{mine}|{BEST})(?: ab)?$")),
            ("count", format!(r"^(?:how many {BEST} (?:do i have|are there|did you (?:save|make|keep)|have you (?:saved|made|kept))|wie viele {BEST} (?:habe ich|gibt es|hast du gespeichert))(?: today| heute)?$")),
            ("trash", format!(r"^(?:(?:delete|remove|trash|clear|lösche?|entferne?) (?:{mine}|(?:the|die) {BEST})|throw {mine} away)$")),
            ("status", format!(r"^(?:(?:are|is) (?:the |my )?{BEST} (?:still )?(?:on|running|active)|do you (?:still )?(?:save|keep|clip) (?:my |the )?{BEST}(?: {ALONE})?|sind (?:die |meine )?{BEST} (?:noch )?(?:an|aktiv|eingeschaltet))$")),
        ]
        .map(|(what, words)| (what, re(&words)))
    });
    // ("Clear the highlight": the mark the camera drew, `room_camera`.)
    if s.ends_with(" highlight") && !s.contains("my ") {
        return None;
    }
    if let Some(args) = film_command(&s.replace(['\'', '’'], "")) {
        return Some(args);
    }
    let what = ORDERS.iter().find(|(_, words)| words.is_match(s))?.0;
    Some(match what {
        "play" | "count" => json!({ "action": what, "of": "highlights" }),
        "status" => json!({ "action": "highlights" }),
        "folder" => json!({ "action": if s.starts_with('w') { "folder" } else { "show" } }),
        "trash" => json!({ "action": "trash", "of": "highlights" }),
        _ => json!({ "action": "highlights", "keep": what == "on" }),
    })
}

/// "Make a video of today's clips", "join my clips from yesterday", "mach aus meinen Clips ein Video", "play the highlight video".
fn film_command(s: &str) -> Option<Value> {
    const FILM: &str = r"(?:videos?|films?|movies?|reels?|montages?|compilations?|zusammenschnitt|best[ -]of)";
    const CLIPS: &str = r"(?:clips|highlights?|best (?:moments?|scenes|bits)|besten (?:momente|szenen))";
    const DAY: &str = r"(?:today|tonight|yesterday|(?:this|last|the) week|heute|gestern|(?:dieser|der) woche)";
    const ALL: &str = r"(?:(?:all|of|the|my|our|alle|allen|die|den|meine|meinen|unsere|unseren|todays|yesterdays|this weeks) )*";
    const MAKE: &str = r"(?:make|create|build|cut|edit|give|mache?|erstelle?|schneide?|baue?)(?: me| mir)?";
    static ORDERS: LazyLock<[Regex; 5]> = LazyLock::new(|| {
        [
            format!(r"^(?:play|show(?: me)?|watch|open|spiele?|zeige?(?: mir)?|öffne) (?:the |my |das |den |mein |meinen )?(?:last |latest |newest |letzten? )?(?:highlights?|best[ -]of|clips?)[ -]?{FILM}(?: ab)?$"),
            format!(r"^{MAKE} (?:(?:a|an|one|the|my|ein|einen|das) )?(?:(?:short|little|highlights?|best[ -]of|clips?|kurzes|kurzen)[ -])*{FILM}(?: (?:of|from|with|out of|von|aus|mit) (?:{ALL}{CLIPS}(?: (?:of |from |von |aus )?{DAY})?|{DAY}))?$"),
            format!(r"^(?:{MAKE}|turn) (?:(?:from|out of|aus|von) )?{ALL}{CLIPS}(?: (?:of|from|von|aus) {DAY})? (?:(?:into|to) )?(?:a|an|one|ein|einen)(?: single| einziges)? {FILM}$"),
            format!(r"^(?:join|merge|combine|stitch) {ALL}{CLIPS}(?: (?:of|from) {DAY})?(?: together)?(?: (?:into|to) (?:one|a)(?: single)?(?: {FILM})?)?$"),
            format!(r"^(?:put|füge?|schneide?|hänge?) {ALL}{CLIPS}(?: (?:of|from|von|aus) {DAY})? (?:together(?: (?:into|to) (?:one|a) {FILM})?|(?:into|to) (?:one|a)(?: single)? {FILM}|(?:zu (?:einem|nem) {FILM} )?(?:zusammen|aneinander))$"),
        ]
        .map(|words| re(&words))
    });
    let at = ORDERS.iter().position(|words| words.is_match(s))?;
    if at == 0 {
        return Some(json!({ "action": "play", "of": "film" }));
    }
    // ("Make a video" and "make a video of today" name no clips.)
    if !["clip", "highlight", "best of", "best-of", "best moment", "best scene", "best bits", "besten"].iter().any(|word| s.contains(word)) {
        return None;
    }
    let any = |days: &[&str]| days.iter().any(|day| s.contains(day));
    Some(json!({ "action": "film", "of": if any(&["yesterday", "gestern"]) { "yesterday" } else if any(&["week", "woche"]) { "week" } else { "today" } }))
}

/// Highlights on or off (`keep`), or whether they are.
pub async fn set(tools: &ToolContext, args: &Value) -> Result<String, String> {
    let Some(keep) = args["keep"].as_bool() else {
        let line = if on() { "Yes, Sir. In a game I keep the moments when somebody laughs or shouts." } else { "No, Sir. I save a clip only when you ask for one." };
        return Ok(spoken(if on() { "Highlights are on." } else { "Highlights are off." }, line));
    };
    if !crate::platform::hands_off() && !crate::live_self_tester::dry() {
        crate::kit::put(STORE, "on", &json!(keep))?;
        ON.store(keep, Relaxed);
        // (There is nothing to save where the screen is not kept.)
        if keep && !tools.stark.features.replay.is_running() {
            Box::pin(tools.stark.features.replay.save(tools, &json!({ "keep": true }))).await?;
        }
    }
    Ok(if keep { spoken("Highlights on.", "In a game I now keep the moments when somebody laughs or shouts, Sir. Friends in your call are heard in those clips, too.") } else { spoken("Highlights off.", "I save no clips by myself any more, Sir.") })
}

/// What ffmpeg tells of a clip: (its shape, how long it is). Clips of one shape are joined without
/// being written anew.
fn shape(told: &str) -> Option<(String, f64)> {
    static LINE: LazyLock<Regex> = LazyLock::new(|| re(r"(?s)Duration: (\d+):(\d+):([\d.]+).*?Video: (\w+).*? (\d{2,5}x\d{2,5})\b"));
    let c = LINE.captures(told)?;
    let figure = |at: usize| c[at].parse::<f64>().ok();
    Some((format!("{} {} {}", &c[4], &c[5], told.contains("Audio:")), figure(1)? * 3600.0 + figure(2)? * 60.0 + figure(3)?))
}

/// The clips of `of` (today, yesterday, week), oldest first; the joined films are none, and of one that was cut only the
/// part is.
pub(crate) fn clips_of(all: &Path, of: &str, now: chrono::NaiveDate) -> Vec<PathBuf> {
    let days = match of {
        "yesterday" => 1..=1,
        "week" => 0..=6,
        _ => 0..=0,
    };
    let mut found: Vec<(SystemTime, PathBuf)> = std::fs::read_dir(all)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| !entry.file_name().to_string_lossy().starts_with(FILM))
        .filter_map(|entry| {
            let clip = entry.path().join("clip.mp4");
            let at = std::fs::metadata(&clip).ok()?.modified().ok()?;
            days.contains(&(now - chrono::DateTime::<chrono::Local>::from(at).date_naive()).num_days()).then_some((at, clip))
        })
        .collect();
    found.sort();
    let names: Vec<String> = found.iter().map(|(_, clip)| crate::clip_shelf::name_of(clip)).collect();
    found.into_iter().map(|(_, clip)| clip).filter(|clip| !names.iter().any(|name| crate::film_share::cut_from(name, &crate::clip_shelf::name_of(clip)))).collect()
}

/// The clips of a day as one film, which is then the newest clip ("make it small enough for Discord").
pub async fn film(tools: &ToolContext, args: &Value) -> Result<String, String> {
    let of = args["of"].as_str().unwrap_or("today");
    if crate::platform::hands_off() || crate::live_self_tester::dry() {
        return Ok(spoken(format!("The clips of {of} in one film."), "Very good, Sir."));
    }
    let all = crate::instant_replay::folder();
    let clips = clips_of(&all, of, chrono::Local::now().date_naive());
    let day = if of == "week" { "this week" } else { of };
    if clips.len() < 2 {
        let line = if clips.is_empty() { format!("There is no clip from {day}, Sir.") } else { format!("There is only one clip from {day}, Sir.") };
        return Ok(spoken(&line, &line));
    }
    let ffmpeg = find_tool("ffmpeg").ok_or("I need ffmpeg for that, Sir, and it is not on this PC.")?;
    let mut known = Vec::new();
    for clip in &clips {
        let told = crate::shell::run_helper(&ffmpeg, [Path::new("-hide_banner"), Path::new("-i"), clip], None, &[], Duration::from_secs(20)).await.map_err(|e| e.to_string())?;
        known.extend(shape(&String::from_utf8_lossy(&told.stderr)).map(|(shape, long)| (clip, shape, long)));
    }
    // (Of the shape most of them have.)
    let common = known.iter().map(|(_, shape, _)| shape).max_by_key(|shape| known.iter().filter(|(_, other, _)| other == *shape).count()).cloned().unwrap_or_default();
    let fits: Vec<_> = known.iter().filter(|(_, shape, _)| *shape == common).collect();
    let long: f64 = fits.iter().map(|(_, _, long)| long).sum();
    let home = all.join(format!("{FILM}{}", stamp()));
    std::fs::create_dir_all(&home).map_err(|e| format!("{} could not be created: {e}", home.display()))?;
    let (list, out) = (home.join("clips.txt"), home.join("clip.mp4"));
    std::fs::write(&list, listed(fits.iter().map(|(clip, ..)| clip.as_path()))).map_err(|e| e.to_string())?;
    let told = ["-hide_banner", "-loglevel", "error", "-y", "-f", "concat", "-safe", "0", "-i"].map(PathBuf::from).into_iter().chain([list.clone()]).chain(["-c", "copy", "-movflags", "+faststart"].map(PathBuf::from)).chain([out.clone()]);
    let done = crate::shell::run_helper(&ffmpeg, told, None, &[], Duration::from_secs(600)).await.map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&list);
    if !done.success() || std::fs::metadata(&out).map_or(0, |about| about.len()) < 2_000 {
        let _ = std::fs::remove_dir_all(&home);
        return Err(format!("The film could not be written, Sir: {}", String::from_utf8_lossy(&done.stderr).trim().chars().take(160).collect::<String>()));
    }
    tools.focus.note_file(&out);
    let left = clips.len() - fits.len();
    let but = if left > 0 { format!(" {left} of another size {} left out.", if left == 1 { "is" } else { "are" }) } else { String::new() };
    let line = format!("{} clips in one film, Sir: {}.{but}", fits.len(), crate::reminders::spoken_duration(long as i64));
    Ok(spoken(format!("{line}\nVideo: {}\nFolder: {}", out.display(), home.display()), &line))
}

/// The list ffmpeg joins files by.
fn listed<'a>(clips: impl Iterator<Item = &'a Path>) -> String {
    clips.map(|clip| format!("file '{}'\n", clip.to_string_lossy().replace('\'', r"'\''"))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mark_of_the_camera_is_no_clip() {
        for said in ["clear the highlight", "remove the highlight", "turn off the highlight", "stop the highlight"] {
            assert_eq!(command(said), None, "{said}");
            assert_eq!(crate::room_camera::command(said), Some(json!({"action": "manual"})), "{said}");
        }
        assert_eq!(command("delete my highlights"), Some(json!({ "action": "trash", "of": "highlights" })));
        assert_eq!(crate::room_camera::command("highlight the mug on my desk"), Some(json!({"action": "locate", "target": "cup"})));
        assert_eq!(crate::room_camera::command("mark the bottle on the table"), Some(json!({"action": "locate", "target": "bottle"})));
    }

    #[test]
    fn the_orders_for_highlights_and_films_are_read() {
        let read = |said: &str| command(&crate::intents::normalize_phrase(said));
        for said in [
            "Save my highlights automatically", "Turn on highlights", "Clip it whenever I scream", "Clip that when we laugh or scream", "Save the best moments by yourself", "Automatically save my highlights", "Make a clip every time someone laughs",
            "Whenever I scream, make a clip", "Speicher meine besten Momente automatisch", "Mach einen Clip, wenn ich schreie", "Mach die Highlights an", "Save clips automatically while I play",
        ] {
            assert_eq!(read(said), Some(json!({"action": "highlights", "keep": true})), "{said}");
        }
        for said in ["Turn off highlights", "Stop saving clips by yourself", "Stop saving my highlights automatically", "Mach die Highlights aus"] {
            assert_eq!(read(said), Some(json!({"action": "highlights", "keep": false})), "{said}");
        }
        for (said, of) in [
            ("Make a highlight video", "today"), ("Make a video of today's clips", "today"), ("Make me a highlight reel of yesterday", "yesterday"), ("Join my clips from today", "today"), ("Put today's clips together", "today"), ("Combine all my clips into one video", "today"),
            ("Make a montage of my clips from this week", "week"), ("Make a best of of today", "today"), ("Make a movie out of my clips from this week", "week"), ("Turn my clips into a video", "today"), ("Mach aus meinen Clips ein Video", "today"), ("Schneid die Clips von heute zu einem Video zusammen", "today"), ("Mach ein Highlight-Video von gestern", "yesterday"), ("Füg die Clips von heute zusammen", "today"), ("Mach ein Video aus meinen Clips", "today"),
        ] {
            assert_eq!(read(said), Some(json!({"action": "film", "of": of})), "{said}");
        }
        assert_eq!(read("Are highlights on?"), Some(json!({"action": "highlights"})));
        assert_eq!(read("Play the highlight video"), Some(json!({"action": "play", "of": "film"})));
        assert_eq!(read("Play my highlights"), Some(json!({"action": "play", "of": "highlights"})));
        assert_eq!(read("How many highlights do I have?"), Some(json!({"action": "count", "of": "highlights"})));
        assert_eq!(read("Show me my highlights"), Some(json!({"action": "show"})));
        assert_eq!(read("Where are my highlights?"), Some(json!({"action": "folder"})));
        assert!(!by_himself("Highlight 2026-12-28_11-00-00 last 20 s"));
        assert_eq!(read("Lösch meine Highlights"), Some(json!({"action": "trash", "of": "highlights"})));
        assert!(by_himself("Highlight 2026-12-28_11-00-00") && !by_himself("Highlight of the year"));
        for said in ["Clip that", "Show me the highlights of the match", "Make a video", "Make a video of my screen", "Make a video call", "Record a video", "Make a video of today", "Make the highlight video small enough for Discord", "Put my clips", "When I scream, stay calm", "Put the clips on my desktop", "Highlight this word", "What are the highlights of Berlin?"] {
            assert_eq!(read(said), None, "{said}");
        }
    }

    #[test]
    fn a_moment_is_kept_once_and_not_without_end() {
        let (mut kept, start) = (None, Instant::now());
        assert!(worth(&mut kept, "Test Quest", start));
        assert!(!worth(&mut kept, "Test Quest", start + Duration::from_secs(20)), "the same moment");
        assert!(worth(&mut kept, "Other Quest", start + Duration::from_secs(21)), "another game");
        let n = (1..100).filter(|n| worth(&mut kept, "Other Quest", start + APART * (*n + 1))).count();
        assert_eq!(n, MOST - 1);
        let mut scores = vec![0.01; 527];
        assert!(!excited(&scores));
        scores[16] = 0.4;
        assert!(excited(&scores), "laughter");
    }

    #[test]
    fn a_days_clips_are_found_and_listed() {
        let all = std::env::temp_dir().join(format!("jai-highlights-{}", std::process::id()));
        for name in ["2026-12-28_10-00-00", "Highlight 2026-12-28_11-00-00", "Film 2026-12-28_12-00-00"] {
            std::fs::create_dir_all(all.join(name)).unwrap();
            std::fs::write(all.join(name).join("clip.mp4"), b"x").unwrap();
        }
        let today = chrono::Local::now().date_naive();
        assert_eq!(clips_of(&all, "today", today).len(), 2, "a film is no clip");
        assert_eq!(clips_of(&all, "yesterday", today).len(), 0);
        assert_eq!(clips_of(&all, "yesterday", today + chrono::Duration::days(1)).len(), 2);
        std::fs::remove_dir_all(&all).unwrap();
        assert_eq!(listed([Path::new("/a/Max's best.mp4")].into_iter()), "file '/a/Max'\\''s best.mp4'\n");
        let told = "  Duration: 00:01:30.50, start: 0.000000, bitrate: 40000 kb/s\n  Stream #0:0: Video: h264 (High), yuv420p(tv), 2560x1440, 60 fps\n  Stream #0:1: Audio: aac";
        assert_eq!(shape(told), Some(("h264 2560x1440 true".into(), 90.5)));
    }
}
