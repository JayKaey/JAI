//! Instant Replay: "JAI, clip that." A native rolling screen recorder keeps the last minute of
//! the primary monitor in memory — 5 frames a second by default (light on the machine), scaled
//! to 1280 px with GDI's halftone StretchBlt and JPEG-compressed through the Windows Imaging
//! Component on a low-priority thread — and the conversation of the same time.
//!
//! The capture is a plain `SRCCOPY` of the composed desktop: never `CAPTUREBLT` (which makes
//! Windows hide and redraw the hardware mouse cursor on every frame — a visible cursor flicker)
//! and never the cursor icon itself. Saving writes the frames
//! to `Videos\JAI_Clips\<time>\` as an MP4 (ffmpeg fed through an image pipe) or, without
//! ffmpeg, as a Motion-JPEG AVI, checks that a real video came out, and adds the transcript.

use crate::config::ConfigStore;
use crate::features::{num_arg, spoken, user_folder};
use crate::pattern::{re, Regex};
use crate::tools::ToolContext;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};
use tracing::{info, warn};

/// What was said lately (time, who, text), for the clip's transcript.
static TRANSCRIPT: Mutex<VecDeque<(chrono::DateTime<chrono::Local>, String, String)>> = Mutex::new(VecDeque::new());

/// A saved video smaller than this is not a clip (a frame or two, or a failed encode).
const MIN_VIDEO_BYTES: u64 = 4 * 1024; // (Fifty seconds of a screen on which nothing moves take 60 KB.)
/// JPEG quality of the buffered frames (WIC ImageQuality, 0-1).
const JPEG_QUALITY: f32 = 0.6;

/// Notes a line of the conversation (Sir's words, JAI's replies).
pub fn note(who: &str, text: &str) {
    let text = text.trim();
    if text.is_empty() {
        return;
    }
    let mut t = TRANSCRIPT.lock().unwrap_or_else(|e| e.into_inner());
    t.push_back((chrono::Local::now(), who.to_string(), text.chars().take(2000).collect()));
    let cutoff = chrono::Local::now() - chrono::Duration::minutes(15);
    while t.front().is_some_and(|(at, _, _)| *at < cutoff) || t.len() > 200 {
        t.pop_front();
    }
}

/// One buffered screen frame.
struct Frame {
    at: Instant,
    jpeg: Vec<u8>,
}

/// Where his clips lie, each in a folder of its own, which carries its name.
pub(crate) fn folder() -> PathBuf {
    user_folder("Videos").join("JAI_Clips")
}

/// What is said about the kept screen: on, off and how long ("turn on instant replay", "keep the last two minutes of
/// my screen"), whether it is on, a clip of it ("mach einen Clip davon"), and the clips there are ("play the last clip").
pub(crate) fn asked(said: &str) -> Option<Value> {
    if let Some(args) = crate::highlights::command(said) {
        return Some(args);
    }
    static WORDS: LazyLock<Vec<(&str, Regex)>> = LazyLock::new(|| {
        const IT: &str = r"(?:the |my |die |das |den )?(?:instant[ -]?replays?|replay buffer|replay recorder|sofort[ -]?(?:wiederholung|replay)|replay)";
        const CLIP: &str = r"(?:(?:the|my|that|this|de[nms]|das|die|mein(?:e[nms]?)?|diese[nms]?) )?(?:(?:last|latest|newest|letzte[nms]?|neue?ste[nms]?) )?(?:(?:saved|screen) )?clip";
        const CLIPS: &str = r"(?:(?:the|my|our|all(?: of)?(?: the| my)?|die|meine|unsere|alle(?: meine)?) )?(?:(?:last|latest|newest|recent|letzten|neuesten)(?: (?:\d+|two|three|four|five|ten|few|paar|zwei|drei|vier|fünf|zehn))? )?(?:saved |gespeicherten )?clips";
        const DAY: &str = r"(?:today|yesterday|this week|heute|gestern|diese woche)";
        const SCREEN: &str = r"(?:of (?:my|the) screen|meines bildschirms|vom bildschirm)";
        [
            ("on", format!(r"^(?:(?:turn|switch) on {IT}|(?:turn|switch) {IT} on|(?:start|enable|activate|aktiviere?) {IT}|(?:schalte?|mache?|dreh) {IT} (?:ein|an))$")),
            ("off", format!(r"^(?:(?:turn|switch) off {IT}|(?:turn|switch) {IT} off|(?:stop|disable|deactivate|deaktiviere?) {IT}|(?:schalte?|mache?|dreh) {IT} (?:aus|ab)|stop keeping (?:the last .+ {SCREEN}|(?:my|the) screen))$")),
            ("long", format!(r"^(?:(?:set|change|stelle?) {IT} (?:to|auf)|(?:always keep|keep|behalte?|merk dir)(?: immer)? (?:the last|die letzten?)) (?P<span>.+?)(?: (?:{SCREEN}|instead|stattdessen)(?: ready| from now on| ab jetzt)?)?$")),
            ("status", format!(r"^(?:is {IT} (?:still )?(?:on|running|active)|are you (?:still )?keeping (?:my|the) screen|ist {IT} (?:noch )?(?:an|aktiv|eingeschaltet)|läuft {IT}(?: noch)?)$")),
            ("play", format!(r"^(?:play|show(?: me)?|open|watch|spiele?|zeige?(?: mir)?|öffne) {CLIP}(?: (?:of|from|von) (?P<day>{DAY}))?(?: again| ab)?$")),
            ("folder", format!(r"^(?:where (?:are|is) (?:{CLIPS}|{CLIP})(?: saved| stored)?|(?:open|show(?: me)?|zeige?(?: mir)?|öffne) (?:{CLIPS}|(?:the |my |den |meinen )?clips?)[ -]?(?:folder|ordner)|wo (?:sind|ist|liegen|liegt) (?:{CLIPS}|{CLIP}))$")),
            ("show", format!(r"^(?:(?:open|show(?: me)?|zeige?(?: mir)?|öffne|browse|list|let me see|look at) (?:{CLIPS}|(?:today|yesterday)'?s clips|die (?:heutigen|gestrigen) clips)(?: (?:window|gallery|(?:(?:of|from|von) )?{DAY}))?|(?:show me |zeig mir )?(?:which|what|welche) clips (?:do i have|i have|are there|did i (?:make|save)|i (?:made|saved)|have i (?:made|saved)|habe ich|ich habe|gibt es)(?: {DAY})?(?: gemacht| gespeichert)?)$")),
            ("trash", format!(r"^(?:(?:delete|remove|trash|lösche?|entferne?) {CLIP}(?: (?:of|from|von) (?P<day>{DAY}))?|throw {CLIP} away)$")),
            ("last", format!(r"^(?:(?:did|have) you (?:just )?(?:(?:saved?|get|got|keep|kept|catch|caught|record|recorded|make|made) {CLIP}|clip(?:ped)? (?:that|it|this))|(?:is|was) {CLIP} saved|when was {CLIP}(?: from| made| saved)?|hast du {CLIP} (?:gespeichert|gemacht)|hast du das geclippt|von wann ist {CLIP})$")),
            ("rename", format!(r"^(?:(?:rename|name|call) {CLIP}(?: to| as)?|save {CLIP} as|(?:nenne?|benenne) {CLIP}(?: in| um in)?) (?P<name>.{{2,60}}?)(?: um)?$")),
            ("count", format!(r"^(?:(?:how many clips (?:do i have|are there|have i (?:made|saved|got)|did i (?:make|save|get))|wie viele clips (?:habe ich|gibt es))(?: (?:(?:of|from|von) )?(?P<day>{DAY}))?(?: gemacht| gespeichert)?|how (?:much space|big|large) (?:do|does|are|is) {CLIPS}(?: use| take(?: up)?| need)?|wie viel (?:platz|speicher) (?:brauchen|belegen|nehmen) {CLIPS}(?: ein)?)$")),
            ("clip", r"^(?:(?:make|take|create|save|mache?|erstelle?)(?: me| mir)? (?:a|einen|nen) clip(?: (?:of (?:that|this|it)|davon|daraus))?|clippe?(?: mal)? (?:das|es)(?: mal)?|(?:speichere?|sichere?) die letzten? (?P<span>.+?)(?: (?:als clip|als video|vom bildschirm))?)$".to_string()),
        ]
        .into_iter()
        .map(|(what, words)| (what, re(&words)))
        .collect()
    });
    let (what, c) = WORDS.iter().find_map(|(what, words)| Some((*what, words.captures(said)?)))?;
    // ("The last minute", "die letzten zwei Minuten".)
    let span = c.name("span").map(|span| {
        let words: Vec<&str> = span.as_str().split_whitespace().collect();
        crate::listening_lock::span_in(&words).filter(|(_, at)| *at == (0..words.len())).map(|(span, _)| span.as_secs()).or_else(|| matches!(words[..], ["minute"]).then_some(60))
    });
    Some(match what {
        "on" | "off" => json!({ "keep": what == "on" }),
        "long" => json!({ "keep": true, "seconds": span?? }),
        "clip" => json!({ "seconds": span.map_or(Some(None), |span| span.map(Some))? }),
        "rename" => json!({ "action": what, "name": &c["name"] }),
        "count" | "play" | "trash" if c.name("day").is_some() => json!({ "action": what, "of": crate::film_share::day_of(&c["day"]) }),
        _ => json!({ "action": what }),
    })
}

/// How much of the screen is kept, in words.
fn kept_for(tools: &ToolContext) -> String {
    crate::reminders::spoken_duration(tools.config.read(|c| c.features.replay_seconds.clamp(10, 300) as i64))
}

/// The rolling in-memory buffer and its recorder thread.
#[derive(Default)]
struct Recorder {
    /// Whether anything is to be kept, and that what is being kept now ends (another length, or nothing more).
    wanted: AtomicBool,
    stop: Arc<AtomicBool>,
    /// The film of the last while, where the graphics card makes one (there are no `frames` then).
    #[cfg(target_os = "linux")]
    ring: Mutex<crate::screen_ring::Ring>,
    frames: Mutex<VecDeque<Frame>>,
    bytes: AtomicU64,
    running: AtomicBool,
    /// Frames the recorder could not capture or encode (logged once in a while).
    failures: AtomicU64,
}

impl Recorder {
    /// The film of the last `span` and how long it is.
    fn film(&self, span: Duration) -> Option<(Vec<u8>, f32)> {
        #[cfg(target_os = "linux")]
        return self.ring.lock().unwrap_or_else(|e| e.into_inner()).last(span, Instant::now()).map(|(film, long)| (film, long.as_secs_f32())).filter(|(_, long)| *long >= 2.0);
        #[cfg(not(target_os = "linux"))]
        return { let _ = span; None };
    }

    /// Keeps what the graphics card films until it is told to stop; false where none does.
    #[cfg(target_os = "linux")]
    fn films(&self, keep: Duration) -> bool {
        let (mut known, mut tries) = (false, 0);
        loop {
            let began = Instant::now();
            let why = match crate::screen_recorder::roll(&self.ring, keep, &self.stop) {
                Ok(done) => return done,
                Err(why) => why,
            };
            // (A monitor that was switched off, or KWin started anew: it goes on when the picture is back.)
            known |= began.elapsed() > Duration::from_secs(20);
            tries += 1;
            if tries > 2 && !known {
                warn!("[REPLAY] The graphics card films nothing ({why}): single pictures instead.");
                return false;
            }
            for _ in 0..50 {
                if self.stop.load(Ordering::Acquire) {
                    return true;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }

    fn push(&self, frame: Frame, keep: Duration) {
        let mut frames = self.frames.lock().unwrap_or_else(|e| e.into_inner());
        self.bytes.fetch_add(frame.jpeg.len() as u64, Ordering::Relaxed);
        let now = frame.at;
        frames.push_back(frame);
        while frames.front().is_some_and(|f| now.duration_since(f.at) > keep) {
            if let Some(old) = frames.pop_front() {
                self.bytes.fetch_sub(old.jpeg.len() as u64, Ordering::Relaxed);
            }
        }
    }

    fn forget(&self) {
        self.frames.lock().unwrap_or_else(|e| e.into_inner()).clear();
        self.bytes.store(0, Ordering::Relaxed);
        #[cfg(target_os = "linux")]
        {
            *self.ring.lock().unwrap_or_else(|e| e.into_inner()) = Default::default();
        }
    }

    /// The frames of the last `span` (oldest first) and how many seconds they cover.
    fn recent(&self, span: Duration) -> (Vec<Vec<u8>>, f32) {
        let frames = self.frames.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        let picked: Vec<&Frame> = frames.iter().filter(|f| now.duration_since(f.at) <= span).collect();
        let covered = match (picked.first(), picked.last()) {
            (Some(a), Some(b)) => b.at.duration_since(a.at).as_secs_f32(),
            _ => 0.0,
        };
        (picked.iter().map(|f| f.jpeg.clone()).collect(), covered)
    }
}

#[derive(Clone, Default)]
pub struct Replay {
    recorder: Arc<Recorder>,
}

impl Replay {
    /// Starts the rolling recorder (when enabled in the settings).
    pub fn start(&self, config: ConfigStore) {
        let settings = config.read(|c| c.features.clone());
        if !settings.replay_enabled {
            info!("[REPLAY] Rolling recorder off.");
            return;
        }
        // A test never records Sir's screen (nor spends his game's frame time on it).
        if crate::platform::hands_off() {
            info!("[REPLAY] Rolling recorder off: a test session never records Sir's screen.");
            return;
        }
        self.recorder.wanted.store(true, Ordering::SeqCst);
        // (It runs already: it begins anew with the settings as they are now.)
        if self.recorder.running.swap(true, Ordering::SeqCst) {
            self.recorder.stop.store(true, Ordering::SeqCst);
            return;
        }
        let recorder = Arc::clone(&self.recorder);
        let spawned = std::thread::Builder::new().name("jai-replay".into()).spawn(move || loop {
            recorder.stop.store(false, Ordering::SeqCst);
            if !recorder.wanted.load(Ordering::SeqCst) {
                recorder.running.store(false, Ordering::SeqCst);
                // (Switched on again at this very moment.)
                if !recorder.wanted.load(Ordering::SeqCst) || recorder.running.swap(true, Ordering::SeqCst) {
                    break;
                }
            }
            let settings = config.read(|c| c.features.clone());
            let keep = Duration::from_secs(settings.replay_seconds.clamp(10, 300) as u64 + 2);
            #[cfg(target_os = "linux")]
            let films = recorder.films(keep);
            #[cfg(not(target_os = "linux"))]
            let films = false;
            if !films {
                // At most 5 frames a second in the background: plenty for a replay, light on the GPU.
                capture::run(&recorder, settings.replay_fps.clamp(1.0, 5.0), settings.replay_width.clamp(320, 1920), keep);
            }
            recorder.forget();
            // (It ended by itself: nothing here can be kept.)
            if !recorder.stop.load(Ordering::SeqCst) {
                recorder.wanted.store(false, Ordering::SeqCst);
            }
        });
        match spawned {
            Ok(_) => info!("[REPLAY] Rolling recorder: the last {} s in memory", settings.replay_seconds.clamp(10, 300)),
            Err(e) => {
                self.recorder.running.store(false, Ordering::Release);
                warn!("[REPLAY] The recorder thread could not start: {e}");
            }
        }
    }

    /// Whether it is on, and what is done with the clips there are.
    fn clips(&self, action: &str, args: &Value, tools: &ToolContext) -> Result<String, String> {
        if action == "status" {
            let on = tools.config.read(|c| c.features.replay_enabled) && self.is_running();
            return Ok(if on { spoken("Instant Replay is on.", format!("Yes, Sir. I keep the last {} of your screen.", kept_for(tools))) } else { spoken("Instant Replay is off.", "No, Sir.") });
        }
        // (A test opens nothing on his screen.)
        if crate::platform::hands_off() || crate::live_self_tester::dry() {
            return Ok(spoken(format!("The clips: {action}."), "Very good, Sir."));
        }
        let all = folder();
        let Some(newest) = meant(&all, args) else {
            let line = match day(args) {
                Some("week") => "There is no clip from this week, Sir.".to_string(),
                Some(day) => format!("There is no clip from {day}, Sir."),
                None => "There is no clip yet, Sir.".to_string(),
            };
            return Ok(spoken(&line, &line));
        };
        match action {
            "show" => {
                crate::clip_shelf::open();
                Ok(spoken("Your clips.", "Here they are, Sir."))
            }
            "play" => {
                tools.focus.note_file(&newest);
                crate::platform::open(&newest.to_string_lossy())?;
                Ok(spoken(format!("Playing {}", newest.display()), "Here it is, Sir."))
            }
            // (A clip lies in a folder of its own, which carries the name.)
            "rename" => {
                let name: String = args["name"].as_str().unwrap_or("").chars().filter(|c| c.is_alphanumeric() || " -_'&+,()".contains(*c)).collect();
                let name = name.trim();
                let folder = newest.parent().ok_or("There is no clip yet, Sir.")?;
                if name.is_empty() {
                    return Err("I need a name for it, Sir.".into());
                }
                if all.join(name).exists() {
                    return Err(format!("There is a clip called {name} already, Sir."));
                }
                std::fs::rename(folder, all.join(name)).map_err(|e| format!("I couldn't rename it: {e}"))?;
                Ok(spoken(format!("The clip is now \"{name}\"."), format!("It's called {name} now, Sir.")))
            }
            "count" if day(args).is_some() => {
                let of = day(args).unwrap_or_default();
                let n = crate::highlights::clips_of(&all, of, chrono::Local::now().date_naive()).len();
                let line = format!("{} {}, Sir.", if n == 1 { "One clip".to_string() } else { format!("{n} clips") }, if of == "week" { "this week" } else { of });
                Ok(spoken(&line, &line))
            }
            "count" => {
                let (bytes, clips) = clips_in(&all);
                let size = crate::disk_map::spoken_size(bytes);
                Ok(spoken(format!("{clips} {}, {size}: {}", if clips == 1 { "clip" } else { "clips" }, all.display()), if clips == 1 { format!("One clip, Sir. It takes {size}.") } else { format!("You have {clips} clips, Sir. Together they take {size}.") }))
            }
            // ("Did you get that clip?")
            "last" => {
                let at = chrono::DateTime::<chrono::Local>::from(newest.metadata().and_then(|about| about.modified()).map_err(|e| e.to_string())?);
                Ok(spoken(format!("The last clip: {}", newest.display()), format!("The last clip is from {} {}, Sir.", at.format("%H:%M"), crate::pim::on_day(at.date_naive(), chrono::Local::now().date_naive()))))
            }
            // (With what was said meanwhile, which lies beside it.)
            "trash" => crate::kit_files::trash_newest(tools, args, newest.parent().unwrap_or(&all).to_path_buf(), "clip", "save_instant_replay"),
            _ => {
                crate::platform::open(&all.to_string_lossy())?;
                Ok(spoken(format!("Clips: {}", all.display()), "In your videos, Sir. I've opened the folder."))
            }
        }
    }

    /// Keeps nothing any more, and forgets what is there.
    pub fn stop(&self) {
        self.recorder.wanted.store(false, Ordering::SeqCst);
        self.recorder.stop.store(true, Ordering::SeqCst);
        self.recorder.forget();
    }

    pub fn is_running(&self) -> bool {
        self.recorder.running.load(Ordering::Acquire)
    }

    /// `save_instant_replay`; the window with the clips, where it is open, then shows them as they are.
    pub async fn save(&self, tools: &ToolContext, args: &Value) -> Result<String, String> {
        let done = self.carry_out(tools, args).await;
        crate::clip_shelf::changed();
        done
    }

    /// The last `seconds` of screen and conversation, or what else is to be done with the clips (`action`).
    async fn carry_out(&self, tools: &ToolContext, args: &Value) -> Result<String, String> {
        match args["action"].as_str() {
            Some("highlights") => return crate::highlights::set(tools, args).await,
            Some("film") => return crate::highlights::film(tools, args).await,
            Some("play" | "count" | "trash") if args["of"] == "highlights" || args["of"] == "film" => return crate::highlights::own(tools, args),
            _ => {}
        }
        if let Some(keep) = args["keep"].as_bool() {
            tools.config.update(|c| {
                c.features.replay_enabled = keep;
                if let Some(secs) = args["seconds"].as_u64() {
                    c.features.replay_seconds = secs.clamp(10, 300) as _;
                }
            });
            if keep {
                self.start(tools.config.clone());
                return Ok(spoken("Instant Replay on.", format!("From now on I keep the last {} of your screen, Sir.", kept_for(tools))));
            }
            self.stop();
            return Ok(spoken("Instant Replay off.", "I keep nothing of your screen any more, Sir."));
        }
        if matches!(args["action"].as_str(), Some("share" | "gif")) && !crate::platform::hands_off() && !crate::live_self_tester::dry() {
            let film = if args["of"] == "recording" { crate::screen_recorder::newest() } else { meant(&folder(), args) };
            return if args["action"] == "gif" { crate::film_share::gif(tools, args, film).await } else { crate::film_share::share(tools, args, film).await };
        }
        if let Some(action) = args["action"].as_str().filter(|action| *action != "clip") {
            return self.clips(action, args, tools);
        }
        let settings = tools.config.read(|c| c.features.clone());
        let seconds = num_arg(args, &["seconds", "duration", "last_seconds"]).unwrap_or(settings.replay_seconds as f64).clamp(5.0, 300.0);
        let span = Duration::from_secs_f64(seconds);
        let film = self.recorder.film(span);
        let (frames, covered) = film.as_ref().map_or_else(|| self.recorder.recent(span), |(_, long)| (Vec::new(), *long));
        let transcript: Vec<String> = {
            let t = TRANSCRIPT.lock().unwrap_or_else(|e| e.into_inner());
            let from = chrono::Local::now() - chrono::Duration::seconds(seconds as i64 + 30);
            t.iter().filter(|(at, _, _)| *at >= from).map(|(at, who, text)| format!("[{}] {who}: {text}", at.format("%H:%M:%S"))).collect()
        };
        if film.is_none() && frames.len() < 2 && !settings.replay_enabled {
            tools.focus.note_offer(crate::focus::PendingOffer { tool: "save_instant_replay".into(), args: json!({"keep": true}), terminate: None });
            return Ok(spoken("Instant Replay is off: nothing of the screen was kept.", "I did not keep your screen, Sir. Shall I keep its last moments from now on?"));
        }
        if film.is_none() && frames.len() < 2 {
            return Err(if self.is_running() {
                "The replay buffer is still filling, Sir; give it a few seconds.".into()
            } else {
                "The screen recorder is not running, so there is nothing to clip yet.".into()
            });
        }
        // The real capture rate (a busy machine drops frames): the video plays in real time.
        let fps = if covered > 0.5 { ((frames.len() - 1) as f32 / covered).clamp(1.0, 30.0) } else { settings.replay_fps.clamp(1.0, 5.0) };
        let folder = folder().join(crate::highlights::folder(args));
        std::fs::create_dir_all(&folder).map_err(|e| format!("{} could not be created: {e}", folder.display()))?;
        let mut notes = Vec::new();
        let mut video: Option<PathBuf> = None;
        if let Some(ffmpeg) = crate::features::find_tool("ffmpeg") {
            let mp4 = folder.join("clip.mp4");
            let done = match &film {
                Some((film, _)) => write_mp4(&ffmpeg, &["-f", "mpegts"], &["-c:v", "copy", "-c:a", "aac", "-b:a", "192k"], film, &mp4).await,
                None => encode_mp4(&ffmpeg, &frames, fps, &mp4).await,
            };
            match done {
                Ok(()) if file_size(&mp4) >= MIN_VIDEO_BYTES => video = Some(mp4),
                Ok(()) => notes.push(format!("ffmpeg wrote only {} KB", file_size(&mp4) / 1024)),
                Err(e) => notes.push(format!("ffmpeg failed: {e}")),
            }
        }
        if video.is_none() && film.is_none() {
            let avi = folder.join("clip.avi");
            let bytes = mjpeg_avi(&frames, fps).ok_or("The buffered frames could not be read as JPEG.")?;
            std::fs::write(&avi, bytes).map_err(|e| format!("{} could not be written: {e}", avi.display()))?;
            if file_size(&avi) >= MIN_VIDEO_BYTES {
                video = Some(avi);
            } else {
                notes.push(format!("the AVI is only {} KB", file_size(&avi) / 1024));
            }
        }
        if !transcript.is_empty() {
            let _ = std::fs::write(folder.join("transcript.txt"), transcript.join("\n"));
        }
        let Some(video) = video else {
            let _ = std::fs::remove_dir_all(&folder);
            return Err(format!("The clip came out empty ({}). Nothing usable was saved.", notes.join("; ")));
        };
        let size_mb = file_size(&video) as f64 / 1_048_576.0;
        // ("… and open it".)
        tools.focus.note_file(&video);
        info!("[REPLAY] Saved {} frames ({covered:.1} s at {fps:.1} fps, {size_mb:.1} MB) to {}", frames.len(), video.display());
        tools.stark.pulse(&["brain", "replay", "vision"], false);
        if args["gif"] == true {
            return crate::film_share::gif(tools, args, Some(video)).await;
        }
        // ("Clip that for Discord".)
        if let Some(limit) = num_arg(args, &["limit_mb"]) {
            return crate::film_share::ready(tools, &video, &json!({}), Some(limit)).await;
        }
        let pictures = if film.is_some() { "with the PC's sound".to_string() } else { format!("{} frames at {fps:.1} fps", frames.len()) };
        let display = format!(
            "Instant Replay saved: the last {:.0} s ({pictures}, {size_mb:.1} MB{}).\nVideo: {}\nFolder: {}",
            covered.max(1.0),
            if transcript.is_empty() { String::new() } else { ", with transcript".into() },
            video.display(),
            folder.display(),
        );
        Ok(spoken(display, format!("Clipped, Sir. The last {:.0} seconds are saved; the video is in your chat.", covered.max(1.0).round())))
    }
}

/// What the clips take on the disk, and how many there are.
fn clips_in(all: &Path) -> (u64, usize) {
    let folders = std::fs::read_dir(all).into_iter().flatten().flatten().map(|entry| entry.path()).filter(|path| path.is_dir());
    folders.fold((0, 0), |(bytes, clips), folder| {
        let films: Vec<PathBuf> = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path()).collect();
        (bytes + films.iter().map(|film| file_size(film)).sum::<u64>(), clips + usize::from(films.iter().any(|film| film.file_stem().is_some_and(|name| name == "clip"))))
    })
}

/// The film in a clip's folder.
pub(crate) fn film_in(folder: PathBuf) -> Option<PathBuf> {
    ["clip.mp4", "clip.avi"].map(|name| folder.join(name)).into_iter().find(|file| file.is_file())
}

/// The day whose clips are meant.
fn day(args: &Value) -> Option<&str> {
    args["of"].as_str().filter(|of| matches!(*of, "today" | "yesterday" | "week"))
}

/// The clip whose folder is named (`path`), otherwise the newest, or the newest of a day.
fn meant(all: &Path, args: &Value) -> Option<PathBuf> {
    let named = args["path"].as_str().map(PathBuf::from).filter(|folder| folder.parent() == Some(all)).and_then(film_in);
    named.or_else(|| match day(args) {
        Some(day) => crate::highlights::clips_of(all, day, chrono::Local::now().date_naive()).pop(),
        None => newest_clip(all),
    })
}

/// The film of the clip saved last.
pub(crate) fn last_clip() -> Option<PathBuf> {
    newest_clip(&folder())
}

fn newest_clip(all: &Path) -> Option<PathBuf> {
    std::fs::read_dir(all).ok()?.flatten().filter_map(|entry| film_in(entry.path())).max_by_key(|file| file.metadata().and_then(|about| about.modified()).ok())
}

fn file_size(path: &Path) -> u64 {
    std::fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

/// ffmpeg reads the JPEG frames from a pipe (`image2pipe`) and writes an H.264 MP4.
async fn encode_mp4(ffmpeg: &Path, frames: &[Vec<u8>], fps: f32, out: &Path) -> Result<(), String> {
    let rate = format!("{fps:.3}");
    let x264 = ["-c:v", "libx264", "-preset", "veryfast", "-crf", "23", "-pix_fmt", "yuv420p", "-vf", "scale=trunc(iw/2)*2:trunc(ih/2)*2"];
    write_mp4(ffmpeg, &["-f", "image2pipe", "-c:v", "mjpeg", "-framerate", &rate], &x264, &frames.concat(), out).await
}

/// ffmpeg reads `film` from a pipe, as `form` says, and writes it to `out` as `how` says.
async fn write_mp4(ffmpeg: &Path, form: &[&str], how: &[&str], film: &[u8], out: &Path) -> Result<(), String> {
    use tokio::io::AsyncWriteExt;
    let mut cmd = tokio::process::Command::new(ffmpeg);
    cmd.args(["-y", "-loglevel", "error"]).args(form).args(["-i", "-"]).args(how).args(["-movflags", "+faststart"])
        .arg(out)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    crate::shell::hide_console(&mut cmd);
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    let mut stdin = child.stdin.take().ok_or("no pipe to ffmpeg")?;
    let write = async move {
        stdin.write_all(film).await?;
        stdin.shutdown().await
    };
    let fed = tokio::time::timeout(Duration::from_secs(120), write).await;
    let done = tokio::time::timeout(Duration::from_secs(120), child.wait_with_output()).await.map_err(|_| "ffmpeg timed out".to_string())?.map_err(|e| e.to_string())?;
    match fed {
        Ok(Ok(())) => {}
        Ok(Err(e)) => return Err(format!("the pipe broke: {e}")),
        Err(_) => return Err("feeding ffmpeg timed out".into()),
    }
    if done.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&done.stderr).lines().next().unwrap_or("unknown error").to_string())
    }
}

#[cfg(all(test, windows))]
pub(crate) use capture::screen_pixels;
#[cfg(windows)]
pub(crate) use capture::screen_bgra;

/// GDI capture of the primary monitor and WIC JPEG encoding, on the recorder's own thread.
#[cfg(windows)]
mod capture {
    use super::{Frame, Recorder, JPEG_QUALITY};
    use std::time::{Duration, Instant};
    use tracing::{info, warn};
    use windows::core::PWSTR;
    use windows::Win32::Foundation::{BOOL, HGLOBAL, HWND};
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC, SelectObject, SetStretchBltMode, StretchBlt,
        BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HALFTONE, HBITMAP, HDC, SRCCOPY,
    };
    use windows::Win32::Graphics::Imaging::{
        CLSID_WICImagingFactory, GUID_ContainerFormatJpeg, GUID_WICPixelFormat24bppBGR, IWICBitmapFrameEncode, IWICImagingFactory, WICBitmapEncoderNoCache,
    };
    use windows::Win32::System::Com::StructuredStorage::{CreateStreamOnHGlobal, GetHGlobalFromStream, IPropertyBag2, PROPBAG2};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, STREAM_SEEK_CUR};
    use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
    use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};

    /// GDI objects of one capture size, reused frame after frame.
    struct Surface {
        screen: HDC,
        memory: HDC,
        bitmap: HBITMAP,
        old: windows::Win32::Graphics::Gdi::HGDIOBJ,
        source: [i32; 4],
        size: (i32, i32),
    }

    impl Surface {
        fn new(source: [i32; 4], width: u32) -> Option<Self> {
            let (sw, sh) = (source[2] - source[0], source[3] - source[1]);
            if sw <= 0 || sh <= 0 {
                return None;
            }
            let w = (width as i32).min(sw) & !1;
            let h = ((sh as i64 * w as i64 / sw as i64) as i32) & !1;
            // SAFETY: screen DC of the desktop, a compatible memory DC and bitmap; released in Drop.
            unsafe {
                let screen = GetDC(HWND(0));
                if screen.is_invalid() {
                    return None;
                }
                let memory = CreateCompatibleDC(screen);
                let bitmap = CreateCompatibleBitmap(screen, w, h);
                if memory.is_invalid() || bitmap.is_invalid() {
                    let _ = ReleaseDC(HWND(0), screen);
                    return None;
                }
                let old = SelectObject(memory, bitmap);
                SetStretchBltMode(memory, HALFTONE);
                Some(Self { screen, memory, bitmap, old, source, size: (w, h) })
            }
        }

        /// The current screen as 24-bit BGR rows, top-down.
        fn grab(&self) -> Option<Vec<u8>> {
            Some(self.bgra()?.chunks_exact(4).flat_map(|px| [px[0], px[1], px[2]]).collect())
        }

        /// The current screen as 32-bit BGRA rows, top-down.
        fn bgra(&self) -> Option<Vec<u8>> {
            let (w, h) = self.size;
            let [l, t, r, b] = self.source;
            // SAFETY: valid DCs and bitmap owned by `self`; the buffer holds w*h*4 bytes.
            unsafe {
                // SRCCOPY only: with desktop composition the screen DC already holds layered
                // windows, and CAPTUREBLT would hide and redraw the mouse cursor every frame.
                if !StretchBlt(self.memory, 0, 0, w, h, self.screen, l, t, r - l, b - t, SRCCOPY).as_bool() {
                    return None;
                }
                let mut info = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: w,
                        biHeight: -h,
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB.0,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let mut bgra = vec![0u8; (w * h * 4) as usize];
                let lines = GetDIBits(self.memory, self.bitmap, 0, h as u32, Some(bgra.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
                if lines != h {
                    return None;
                }
                Some(bgra)
            }
        }
    }

    impl Drop for Surface {
        fn drop(&mut self) {
            // SAFETY: the objects were created in `new` and are released exactly once.
            unsafe {
                SelectObject(self.memory, self.old);
                let _ = DeleteObject(self.bitmap);
                let _ = DeleteDC(self.memory);
                let _ = ReleaseDC(HWND(0), self.screen);
            }
        }
    }

    /// What the composed screen shows in `rect` (left, top, right, bottom) right now, as
    /// 24-bit BGR rows: for the probe that measures whether a window of his is see-through.
    /// (Held in memory to be compared, never saved: it is Sir's screen.)
    #[cfg(test)]
    pub(crate) fn screen_pixels(rect: [i32; 4]) -> Option<Vec<u8>> {
        Surface::new(rect, (rect[2] - rect[0]).max(2) as u32)?.grab()
    }

    /// The screen in `rect` (left, top, right, bottom) as 32-bit BGRA rows, at most `width`
    /// pixels wide (scaled, halftone): (pixels, width, height). For reading it (OCR).
    pub(crate) fn screen_bgra(rect: [i32; 4], width: u32) -> Option<(Vec<u8>, u32, u32)> {
        let surface = Surface::new(rect, width)?;
        let (w, h) = surface.size;
        Some((surface.bgra()?, w as u32, h as u32))
    }

    /// A JPEG of `bgr` (24-bit rows, top-down) through WIC.
    pub(super) fn encode(factory: &IWICImagingFactory, bgr: &[u8], (w, h): (i32, i32)) -> windows::core::Result<Vec<u8>> {
        // SAFETY: COM is initialised on this thread; every interface comes from WIC itself and the
        // HGLOBAL is read only while locked.
        unsafe {
            let stream = CreateStreamOnHGlobal(HGLOBAL::default(), BOOL::from(true))?;
            let encoder = factory.CreateEncoder(&GUID_ContainerFormatJpeg, std::ptr::null())?;
            encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
            let mut frame: Option<IWICBitmapFrameEncode> = None;
            let mut options: Option<IPropertyBag2> = None;
            encoder.CreateNewFrame(&mut frame, &mut options)?;
            let frame = frame.ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?;
            if let Some(options) = &options {
                let mut name: Vec<u16> = "ImageQuality".encode_utf16().chain(std::iter::once(0)).collect();
                let bag = PROPBAG2 { pstrName: PWSTR(name.as_mut_ptr()), ..Default::default() };
                let quality = windows::core::VARIANT::from(JPEG_QUALITY);
                let _ = options.Write(1, &bag, &quality);
            }
            frame.Initialize(options.as_ref())?;
            frame.SetSize(w as u32, h as u32)?;
            let mut format = GUID_WICPixelFormat24bppBGR;
            frame.SetPixelFormat(&mut format)?;
            if format != GUID_WICPixelFormat24bppBGR {
                return Err(windows::core::Error::from(windows::Win32::Foundation::E_FAIL));
            }
            frame.WritePixels(h as u32, (w * 3) as u32, bgr)?;
            frame.Commit()?;
            encoder.Commit()?;
            let mut written = 0u64;
            stream.Seek(0, STREAM_SEEK_CUR, Some(&mut written as *mut u64))?;
            let global = GetHGlobalFromStream(&stream)?;
            let ptr = GlobalLock(global) as *const u8;
            if ptr.is_null() {
                return Err(windows::core::Error::from_win32());
            }
            let bytes = std::slice::from_raw_parts(ptr, written as usize).to_vec();
            let _ = GlobalUnlock(global);
            Ok(bytes)
        }
    }

    /// The recorder loop: capture, encode, keep — at `fps`, at below-normal priority.
    pub(super) fn run(recorder: &Recorder, fps: f32, width: u32, keep: Duration) {
        // SAFETY: called once at the start of this thread.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
        }
        // SAFETY: WIC factory on this COM-initialised thread.
        let factory: IWICImagingFactory = match unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) } {
            Ok(f) => f,
            Err(e) => {
                warn!("[REPLAY] The Windows Imaging Component is unavailable: {}", e.message());
                return;
            }
        };
        let interval = Duration::from_secs_f32(1.0 / fps);
        let mut surface: Option<Surface> = None;
        let mut checked = Instant::now() - Duration::from_secs(10);
        let mut logged = Instant::now();
        while !recorder.stop.load(std::sync::atomic::Ordering::Acquire) {
            let started = Instant::now();
            // The primary monitor (re-read every few seconds: resolution or layout changes).
            if surface.is_none() || checked.elapsed() > Duration::from_secs(5) {
                checked = Instant::now();
                let primary = crate::win32::displays().into_iter().find(|d| d.primary).map(|d| d.rect);
                if let Some(rect) = primary {
                    if surface.as_ref().is_none_or(|s| s.source != rect) {
                        surface = Surface::new(rect, width);
                        if let Some(s) = &surface {
                            info!("[REPLAY] Capturing {}×{} → {}×{}", rect[2] - rect[0], rect[3] - rect[1], s.size.0, s.size.1);
                        }
                    }
                }
            }
            let frame = surface.as_ref().and_then(|s| s.grab().map(|bgr| (bgr, s.size)));
            match frame.map(|(bgr, size)| encode(&factory, &bgr, size)) {
                Some(Ok(jpeg)) => recorder.push(Frame { at: Instant::now(), jpeg }, keep),
                Some(Err(e)) => {
                    recorder.failures.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if logged.elapsed() > Duration::from_secs(60) {
                        logged = Instant::now();
                        warn!("[REPLAY] Frame encoding failed: {}", e.message());
                    }
                }
                None => {
                    recorder.failures.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    // A locked workstation or a secure desktop: try again in a moment.
                    surface = None;
                }
            }
            if logged.elapsed() > Duration::from_secs(300) {
                logged = Instant::now();
                let frames = recorder.frames.lock().unwrap_or_else(|e| e.into_inner()).len();
                info!(
                    "[REPLAY] Buffer: {frames} frames, {:.1} MB, {} failures",
                    recorder.bytes.load(std::sync::atomic::Ordering::Relaxed) as f64 / 1_048_576.0,
                    recorder.failures.load(std::sync::atomic::Ordering::Relaxed)
                );
            }
            let spent = started.elapsed();
            std::thread::sleep(interval.saturating_sub(spent).max(Duration::from_millis(5)));
        }
    }
}

/// KWin screenshots of the first monitor, scaled and JPEG-encoded, on the recorder's own thread.
#[cfg(not(windows))]
mod capture {
    use super::{Frame, Recorder, JPEG_QUALITY};
    use std::time::{Duration, Instant};
    use tracing::warn;

    /// One frame as JPEG, `width` pixels wide.
    pub(super) fn encode(shot: &image::RgbaImage, width: u32) -> Result<Vec<u8>, String> {
        let height = (u64::from(shot.height()) * u64::from(width) / u64::from(shot.width().max(1))).max(2) as u32;
        let small = image::imageops::resize(shot, width.min(shot.width()).max(2), height.min(shot.height()).max(2), image::imageops::FilterType::Triangle);
        let rgb = image::DynamicImage::ImageRgba8(small).to_rgb8();
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, (JPEG_QUALITY * 100.0) as u8).encode_image(&rgb).map_err(|e| e.to_string())?;
        Ok(jpeg)
    }

    pub(super) fn run(recorder: &Recorder, fps: f32, width: u32, keep: Duration) {
        let interval = Duration::from_secs_f32(1.0 / fps);
        let mut logged = Instant::now() - Duration::from_secs(60);
        while !recorder.stop.load(std::sync::atomic::Ordering::Acquire) {
            let started = Instant::now();
            let shot = crate::plasma::outputs().into_iter().next().map_or(crate::kde::Shot::Workspace, crate::kde::Shot::Screen);
            match crate::kde::screenshot(&shot).and_then(|s| encode(&s, width)) {
                Ok(jpeg) => recorder.push(Frame { at: Instant::now(), jpeg }, keep),
                Err(e) => {
                    recorder.failures.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    // A locked screen or a busy compositor: try again in a moment, log rarely.
                    if logged.elapsed() > Duration::from_secs(60) {
                        logged = Instant::now();
                        warn!("[REPLAY] A frame could not be captured: {e}");
                    }
                    std::thread::sleep(Duration::from_secs(1));
                }
            }
            std::thread::sleep(interval.saturating_sub(started.elapsed()).max(Duration::from_millis(5)));
        }
    }
}

/// The frame header (SOF segment, from its length on) of a baseline/progressive JPEG.
fn frame_header(data: &[u8]) -> Option<&[u8]> {
    let mut i = 2;
    while i + 9 < data.len() {
        if data[i] != 0xFF {
            i += 1;
            continue;
        }
        let marker = data[i + 1];
        let len = u16::from_be_bytes([data[i + 2], data[i + 3]]) as usize;
        if matches!(marker, 0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF) {
            return data.get(i + 2..i + 2 + len).filter(|sof| sof.len() >= 8);
        }
        i += 2 + len;
    }
    None
}

/// Width and height of a baseline/progressive JPEG (its SOF marker).
fn jpeg_size(data: &[u8]) -> Option<(u32, u32)> {
    let sof = frame_header(data)?;
    Some((u16::from_be_bytes([sof[5], sof[6]]) as u32, u16::from_be_bytes([sof[3], sof[4]]) as u32))
}

/// A Motion-JPEG AVI (RIFF, one video stream, an idx1 index) of `frames` at `fps`.
pub fn mjpeg_avi(frames: &[Vec<u8>], fps: f32) -> Option<Vec<u8>> {
    let (w, h) = jpeg_size(frames.first()?)?;
    let le = |v: u32| v.to_le_bytes();
    let chunk = |id: &[u8; 4], body: &[u8]| -> Vec<u8> {
        let mut c = Vec::with_capacity(body.len() + 9);
        c.extend_from_slice(id);
        c.extend_from_slice(&le(body.len() as u32));
        c.extend_from_slice(body);
        if body.len() % 2 == 1 {
            c.push(0);
        }
        c
    };
    let list = |kind: &[u8; 4], body: &[u8]| -> Vec<u8> {
        let mut inner = kind.to_vec();
        inner.extend_from_slice(body);
        chunk(b"LIST", &inner)
    };
    let n = frames.len() as u32;
    let biggest = frames.iter().map(Vec::len).max().unwrap_or(0) as u32;
    let rate = (fps * 1000.0).round() as u32;
    let micro = (1_000_000.0 / fps) as u32;
    let mut avih = Vec::new();
    for v in [micro, biggest.saturating_mul(fps.ceil() as u32), 0, 0x10, n, 0, 1, biggest, w, h, 0, 0, 0, 0] {
        avih.extend_from_slice(&le(v));
    }
    let mut strh = Vec::new();
    strh.extend_from_slice(b"vidsMJPG");
    for v in [0u32, 0, 0, 1000, rate, 0, n, biggest, u32::MAX, 0] {
        strh.extend_from_slice(&le(v));
    }
    for v in [0u16, 0, w as u16, h as u16] {
        strh.extend_from_slice(&v.to_le_bytes());
    }
    let mut strf = Vec::new();
    strf.extend_from_slice(&le(40));
    strf.extend_from_slice(&le(w));
    strf.extend_from_slice(&le(h));
    strf.extend_from_slice(&1u16.to_le_bytes());
    strf.extend_from_slice(&24u16.to_le_bytes());
    strf.extend_from_slice(b"MJPG");
    for v in [w * h * 3, 0, 0, 0, 0] {
        strf.extend_from_slice(&le(v));
    }
    let strl = list(b"strl", &[chunk(b"strh", &strh), chunk(b"strf", &strf)].concat());
    let hdrl = list(b"hdrl", &[chunk(b"avih", &avih), strl].concat());
    let mut movi = Vec::new();
    let mut idx = Vec::new();
    for f in frames {
        // Offsets count from the 'movi' fourcc.
        let offset = 4 + movi.len() as u32;
        movi.extend_from_slice(&chunk(b"00dc", f));
        idx.extend_from_slice(b"00dc");
        idx.extend_from_slice(&le(0x10));
        idx.extend_from_slice(&le(offset));
        idx.extend_from_slice(&le(f.len() as u32));
    }
    let body = [b"AVI ".to_vec(), hdrl, list(b"movi", &movi), chunk(b"idx1", &idx)].concat();
    Some(chunk(b"RIFF", &body))
}

pub fn tool_definition() -> Value {
    json!({"type": "function", "function": {
        "name": "save_instant_replay",
        "description": "Instant Replay: save the last minute (or `seconds`) of the screen as a real video (MP4, or AVI without ffmpeg) plus the conversation's transcript in Videos\\JAI_Clips. Use for 'clip that', 'clip the last 30 seconds', 'save that', 'instant replay'. With action share the last clip or screen recording is made small enough for Discord or cut to its last seconds, and copied to the clipboard; with gif it becomes a GIF. With action show all clips stand in a window as pictures. With action highlights he saves the highlights of a game by himself whenever somebody laughs or shouts; with film the clips of today are joined to one video.",
        "parameters": {"type": "object", "properties": {
            "seconds": {"type": "integer", "description": "How far back (default: the whole buffer, 60 s)"},
            "keep": {"type": "boolean", "description": "Only to turn Instant Replay on (true: keep the last minute of the screen from now on) or off (false)"},
            "action": {"type": "string", "enum": ["clip", "play", "show", "folder", "trash", "status", "share", "gif", "rename", "count", "last", "highlights", "film"], "description": "clip (default), or play, find, rename or delete the last clip; show: all clips as pictures; gif: a GIF of its last seconds; count: how many clips and how large; last: whether and when the last one was saved; share: make it small, cut it, copy it; highlights: save them by himself (keep true or false); film: join the clips of a day"},
            "name": {"type": "string", "description": "rename: the clip's new name"},
            "front": {"type": "integer", "description": "share: cut this many seconds off its beginning"},
            "back": {"type": "integer", "description": "share: cut this many seconds off its end"},
            "of": {"type": "string", "enum": ["clip", "recording", "highlights", "film", "today", "yesterday", "week"], "description": "What is shared, played, counted or deleted: the last clip (default), the last screen recording, the highlights, or the joined film; action film: the clips of which day"},
            "limit_mb": {"type": "number", "description": "The most megabytes it may have (Discord: 10, WhatsApp: 16)"}
        }}
    }})
}

#[cfg(test)]
mod tests {
    use super::*;

    /// By hand, in a hidden KWin: `JAI_REPLAY_OUT=<folder> cargo test the_screen_is_kept_and_clipped -- --ignored --nocapture`.
    #[test]
    #[cfg(target_os = "linux")]
    #[ignore = "films a real screen"]
    fn the_screen_is_kept_and_clipped() {
        let out = PathBuf::from(std::env::var("JAI_REPLAY_OUT").expect("JAI_REPLAY_OUT names a folder"));
        let secs = std::env::var("JAI_REPLAY_SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(14);
        let recorder = Arc::new(Recorder::default());
        let films = std::thread::spawn({
            let recorder = Arc::clone(&recorder);
            move || recorder.films(Duration::from_secs(10))
        });
        let ffmpeg = crate::features::find_tool("ffmpeg").expect("ffmpeg");
        let run = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        for clip in 1..=2 {
            std::thread::sleep(Duration::from_secs(secs));
            let began = Instant::now();
            let (film, long) = recorder.film(Duration::from_secs(8)).expect("a film of the last seconds");
            let file = out.join(format!("clip{clip}.mp4"));
            run.block_on(write_mp4(&ffmpeg, &["-f", "mpegts"], &["-c:v", "copy", "-c:a", "aac", "-b:a", "192k"], &film, &file)).expect("the clip");
            println!("clip {clip}: {long:.2} s, {} KB in memory, written in {} ms", film.len() / 1024, began.elapsed().as_millis());
        }
        let began = Instant::now();
        recorder.stop.store(true, Ordering::Release);
        assert!(films.join().unwrap(), "it ended because it was told to");
        println!("ended in {} ms", began.elapsed().as_millis());
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "records Sir's real screen: run by hand while he is away"]
    fn a_few_seconds_make_a_real_video() {
        let r = Arc::new(Recorder::default());
        let rr = Arc::clone(&r);
        std::thread::spawn(move || capture::run(&rr, 5.0, 1280, Duration::from_secs(10)));
        std::thread::sleep(Duration::from_secs(4));
        let (frames, covered) = r.recent(Duration::from_secs(60));
        // A machine without a desktop session has nothing to record.
        if frames.len() < 8 {
            return;
        }
        let fps = (frames.len() - 1) as f32 / covered.max(0.1);
        // 5 fps alone; the whole test suite running in parallel can slow it.
        assert!(fps > 2.0 && fps < 6.5, "the light background rate: {fps:.1} fps");
        let avi = mjpeg_avi(&frames, fps).unwrap();
        assert!(avi.len() as u64 > MIN_VIDEO_BYTES, "{} bytes", avi.len());
    }

    /// Windows' own players (Media Foundation's MJPEG decoder) show 4:4:4 frames in false colours
    /// (seen 2026-12-03 in a clip of the image crate's frames): the recorder's are 4:2:0.
    #[cfg(windows)]
    #[test]
    fn the_recorders_frames_are_four_two_zero() {
        use windows::Win32::Graphics::Imaging::{CLSID_WICImagingFactory, IWICImagingFactory};
        use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
        // SAFETY: COM on this test's thread, then the WIC factory on it.
        let factory: IWICImagingFactory = unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).expect("WIC")
        };
        let (w, h) = (64, 32);
        let bgr: Vec<u8> = (0..w * h).flat_map(|i| [(i % 251) as u8, 40, 200]).collect();
        let jpeg = capture::encode(&factory, &bgr, (w, h)).unwrap();
        assert_eq!(jpeg_size(&jpeg), Some((64, 32)));
        let sof = frame_header(&jpeg).unwrap();
        let sampling: Vec<u8> = (0..usize::from(sof[7])).map(|k| sof[8 + 3 * k + 1]).collect();
        assert_eq!(sampling, [0x22, 0x11, 0x11], "luma 2×2, each chroma 1×1");
    }

    #[test]
    fn mjpeg_avi_is_a_well_formed_riff() {
        // A minimal JPEG header: SOI, SOF0 (8-bit, 4×2 pixels), EOI.
        let jpeg = vec![0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x11, 0x08, 0x00, 0x02, 0x00, 0x04, 0x03, 0x01, 0x22, 0x00, 0x02, 0x11, 0x01, 0x03, 0x11, 0x01, 0xFF, 0xD9];
        assert_eq!(jpeg_size(&jpeg), Some((4, 2)));
        let avi = mjpeg_avi(&[jpeg.clone(), jpeg.clone(), jpeg], 2.0).unwrap();
        assert_eq!(&avi[0..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(avi[4..8].try_into().unwrap()) as usize, avi.len() - 8);
        assert_eq!(&avi[8..12], b"AVI ");
        let movi = avi.windows(4).position(|w| w == b"movi").unwrap();
        // The first index entry points at the first frame chunk.
        let idx = avi.windows(4).position(|w| w == b"idx1").unwrap();
        let first = u32::from_le_bytes(avi[idx + 16..idx + 20].try_into().unwrap()) as usize;
        assert_eq!(&avi[movi + first..movi + first + 4], b"00dc");
        note("Sir", "clip that");
        assert!(TRANSCRIPT.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|(_, w, t)| w == "Sir" && t == "clip that"));
    }

    #[cfg(not(windows))]
    #[test]
    fn a_screenshot_becomes_a_scaled_jpeg() {
        let shot = image::RgbaImage::from_pixel(64, 32, image::Rgba([200, 30, 30, 255]));
        let jpeg = capture::encode(&shot, 16).unwrap();
        assert_eq!(&jpeg[..2], &[0xFF, 0xD8]);
        assert_eq!(jpeg_size(&jpeg), Some((16, 8)));
    }

    #[test]
    fn the_ring_keeps_only_the_last_minute() {
        let r = Recorder::default();
        let start = Instant::now();
        for i in 0..10u64 {
            r.push(Frame { at: start + Duration::from_secs(i * 10), jpeg: vec![0; 100] }, Duration::from_secs(60));
        }
        let frames = r.frames.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(frames.len(), 7, "70 s … 90 s back are gone");
        assert_eq!(r.bytes.load(Ordering::Relaxed), 700);
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "records Sir's real screen: run by hand while he is away"]
    fn a_real_frame_is_captured_and_encoded() {
        let r = Arc::new(Recorder::default());
        let rr = Arc::clone(&r);
        std::thread::spawn(move || capture::run(&rr, 10.0, 640, Duration::from_secs(5)));
        let deadline = Instant::now() + Duration::from_secs(10);
        while r.frames.lock().unwrap_or_else(|e| e.into_inner()).is_empty() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(100));
        }
        let frames = r.frames.lock().unwrap_or_else(|e| e.into_inner());
        // A machine without a desktop (CI service) has nothing to capture.
        if let Some(f) = frames.front() {
            assert_eq!(&f.jpeg[..2], &[0xFF, 0xD8], "a JPEG");
            let (w, h) = jpeg_size(&f.jpeg).expect("a JPEG frame header");
            assert!(w <= 640 && h > 0);
        }
    }
}
