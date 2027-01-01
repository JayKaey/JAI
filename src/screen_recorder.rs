//! "Record my screen", "record this window for two minutes with my microphone", "stop recording": a
//! monitor or a window with the PC's sound, as an MP4 in Videos/JAI_Recordings. On KDE the picture is
//! KWin's own screen cast and GStreamer encodes it, on the graphics card where that can; on Windows
//! ffmpeg does both. The file is whole at every moment: a recording broken off by a crash still plays.
use crate::kit::say;
use crate::pattern::{re, Regex};
use crate::tools::ToolContext;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, LazyLock, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

pub const TOOL: &str = "screen_recorder";
/// The free room a recording needs to begin, and with how little left it ends (bytes).
const NEEDS: u64 = 3 << 30;
const ENDS_AT: u64 = 3 << 29;
/// A film without an end, in pieces that play as they come (`live`).
pub(crate) const LIVE: &str = "-movflags +frag_keyframe+empty_moov+default_base_moof -frag_duration 100000 -flush_packets 1 -f mp4 pipe:1";
/// The largest picture the browser of a TV takes.
pub(crate) const TV: [i32; 2] = [1920, 1080];
/// Picture after picture, each in the place of the one before (`quick`), and how a browser is told of them.
const PICTURES: &str = "-an -c:v mjpeg -q:v 6 -threads 1 -f mpjpeg -boundary_tag jai -flush_packets 1 pipe:1";
pub(crate) const IN_PLACE: &str = "multipart/x-mixed-replace; boundary=jai";

/// What is recorded.
#[derive(Clone)]
pub(crate) enum Target {
    Screen(crate::monitors::Monitor),
    /// KDE's number of the window (Windows: its title), and its size (which ffmpeg asks Windows for itself).
    Window(String, #[cfg_attr(windows, allow(dead_code))] [i32; 2]),
    /// Nothing to see: only what the PC plays.
    Sound,
}

/// The last thing that went wrong with the programs that wrote it down in `log`.
pub(crate) fn fault(log: &Path) -> String {
    let said = std::fs::read_to_string(log).unwrap_or_default();
    said.lines().rev().find(|line| line.to_lowercase().contains("error")).unwrap_or("its programs ended").trim().chars().take(160).collect()
}

/// One recording, as its thread knows it.
struct Job {
    target: Target,
    /// Whether the PC's sound is on it.
    pc: bool,
    /// Whether he says aloud that he records.
    aloud: bool,
    /// The microphone that is on it, as `ears::heard_by` names it.
    microphone: Option<String>,
    file: PathBuf,
    /// How ffmpeg writes what goes to a TV.
    form: &'static str,
    /// Where its programs write what went wrong.
    log: PathBuf,
    /// Since when there are pictures.
    began: Arc<OnceLock<Instant>>,
    stop: Arc<AtomicBool>,
    /// The largest picture it may have.
    most: Option<[i32; 2]>,
}

impl Job {
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }

    fn fault(&self) -> String {
        fault(&self.log)
    }

    /// Why it ends by itself, if the drive is nearly full. (Looked at every few seconds.)
    fn full(&self, looked: &mut Instant) -> bool {
        let due = looked.elapsed() > Duration::from_secs(5);
        if due {
            *looked = Instant::now();
        }
        due && self.file.parent().and_then(crate::disk_map::disk_space).is_some_and(|(_, free)| free < ENDS_AT)
    }
}

struct Recording {
    /// "your screen", "Discord".
    what: String,
    file: PathBuf,
    /// Since when there are pictures.
    began: Arc<OnceLock<Instant>>,
    stop: Arc<AtomicBool>,
    over: mpsc::Receiver<Result<(), String>>,
    /// The order it was begun with.
    args: Value,
}

static NOW: Mutex<Option<Recording>> = Mutex::new(None);

fn now() -> MutexGuard<'static, Option<Recording>> {
    NOW.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether he records the screen.
pub fn recording() -> bool {
    now().is_some()
}

pub fn definition() -> Value {
    json!({"type":"function","function":{"name":TOOL,
    "description":"Records Sir's screen, one of his monitors or a window as a video with the PC's sound, stops the recording, says whether one runs, or shows the last one.",
    "parameters":{"type":"object","properties":{
        "action":{"type":"string","enum":["start","stop","discard","status","play","folder","trash"]},
        "what":{"type":"string","description":"'screen' (the one he uses), 'left monitor', 'window' (the one in front) or a program's name"},
        "microphone":{"type":"boolean"},
        "sound":{"type":"boolean","description":"false: no sound of the PC"}
    },"required":["action"]}}})
}

/// `s`: the fast path's normalised phrase.
pub fn command(s: &str) -> Option<Value> {
    // ("RECORDING": what a recording of the screen is called.)
    const RECORDING: &str = r"(?:(?:screen|desktop|display) ?recording|screen ?cast|recording|bildschirm ?aufnahme|bildschirm ?aufzeichnung|aufnahme|aufzeichnung)";
    static START: LazyLock<[Regex; 3]> = LazyLock::new(|| {
        [
            format!(r"^(?:(?:start|begin) (?:recording|filming|to record|to film)|(?:record|film)(?: a)?(?: new)?(?: video of)?|(?:make|take|start|begin|create|do)(?: a| the| another)?(?: new)? (?:{RECORDING}(?: of)?|(?:screen )?video of)) (?P<what>.+)$"),
            format!(r"^(?:start|begin) (?:recording|filming)$|^(?:make|take|start|begin|create|do)(?: a| the| another)?(?: new)? {RECORDING}$|^screen ?record$|^(?:(?:starte?|beginne?|mache?)(?: eine| die| ne)?(?: neue)? {RECORDING}|(?:die )?aufnahme (?:starten|an))$"),
            format!(r"^(?:nimm|nehme?|zeichne?) (?P<what>.+?) auf$|^(?:filme?) (?P<that>.+)$|^(?:starte?|beginne?|mache?)(?: eine| die| ne)?(?: neue)? {RECORDING} (?:von|vom|der|des) (?P<of>.+)$|^(?P<front>.+?) (?:aufnehmen|aufzeichnen|filmen)$"),
        ]
        .map(|way| re(&way))
    });
    static ENDS: LazyLock<[(&str, Regex); 7]> = LazyLock::new(|| {
        const THE: &str = r"(?:(?:the|my|this|that|your|die|meine|deine|diese) )?";
        const LAST: &str = r"(?:(?:last|latest|newest|letzten?|neueste) )?";
        [
            ("stop", format!(r"^(?:(?:stop|end|finish|quit) (?:recording|filming|{THE}{RECORDING})(?: (?:of )?(?:my|the) (?:screen|desktop|monitor|window))?|(?:stop|end|finish) and save {THE}{RECORDING}|save {THE}{RECORDING}|(?:stoppe?|beende|speichere?) {THE}{RECORDING}|{THE}{RECORDING} (?:beenden|stoppen|stopp|aus|speichern)|hör auf (?:aufzunehmen|zu filmen|mit der {RECORDING})|(?:turn|switch) off {THE}{RECORDING}|(?:turn|switch) {THE}{RECORDING} off)$")),
            ("discard", format!(r"^(?:(?:cancel|discard|abort|scrap) {THE}{RECORDING}|(?:stop|end) (?:recording|{THE}{RECORDING}) and (?:delete|discard) it|throw {THE}{RECORDING} away|(?:verwirf|verwerfe) {THE}{RECORDING}|brich {THE}{RECORDING} ab|{THE}{RECORDING} (?:abbrechen|verwerfen))$")),
            ("status", format!(r"^(?:are you (?:still )?(?:recording|filming)(?: (?:my|the) (?:screen|desktop|monitor))?|is (?:the|my|a) {RECORDING} (?:still )?(?:on|running|going)|is (?:my |the )?(?:screen|desktop|monitor) (?:still )?being (?:recorded|filmed)|am i (?:still )?(?:recording|being recorded)|(?:for )?how long (?:have you been (?:recording|filming)|(?:have i|am i) been recording|is the {RECORDING}(?: (?:already|now|by now))?)|nimmst du (?:noch |gerade |schon )*auf|läuft (?:die|eine|meine) {RECORDING}(?: noch)?|wie lange (?:läuft die {RECORDING}|nimmst du)(?: schon)?(?: auf)?)$")),
            ("trash", format!(r"^(?:(?:delete|remove|erase|trash|get rid of|lösche?|entferne?) {THE}{LAST}{RECORDING}|{THE}{LAST}{RECORDING} löschen)$")),
            ("pause", format!(r"^(?:(?:pause|pausiere?) {THE}{RECORDING}|{THE}{RECORDING} (?:pausieren|anhalten))$")),
            ("play", format!(r"^(?:(?:show|play|open|watch)(?: me)? {THE}{LAST}{RECORDING}|(?:zeige?|spiele?|öffne?)(?: mir)? {THE}{LAST}{RECORDING}(?: ab)?)$")),
            ("folder", r"^(?:where (?:is|are) (?:the|my|your) (?:last |latest )?(?:screen )?recordings?(?: saved| stored)?|(?:open|show)(?: me)? (?:the |my |all (?:the |my )?)?(?:screen )?recordings(?: folder)?|wo (?:ist|sind) (?:die|meine) (?:letzte )?(?:bildschirm)?aufnahmen?|(?:öffne|zeige?)(?: mir)? (?:die |meine |alle )*(?:bildschirm)?aufnahmen)$".to_string()),
        ]
        .map(|(action, ways)| (action, re(&ways)))
    });
    if let Some((action, _)) = ENDS.iter().find(|(_, ways)| ways.is_match(s)) {
        return Some(json!({ "action": action }));
    }
    // (What is to be heard on it stands behind, in any order. A recording has no end but his word.)
    static WITH: LazyLock<Regex> = LazyLock::new(|| {
        re(r"(?: and| but| und| aber|,)? (?:(?P<mic>(?:with|and|mit|und) (?:my |the |meinem |meiner |dem |der )?(?:mic(?:rophone)?|voice|mikro(?:fon)?|stimme)(?: (?:on|too|as well))?)|(?P<none>(?:without|with no|ohne) (?:any |the |den |die )?(?:sound|audio|ton|noise))|with (?:the )?(?:sound|audio|pc sound|game sound)|mit (?:dem )?ton|until i (?:say (?:so|stop|its enough)|tell you(?: to stop)?)|bis ich (?:es sage|stopp? sage|halt sage))(?P<verb> auf| aufnehmen| aufzeichnen| filmen)?$")
    });
    let (mut rest, mut sound, mut microphone) = (s.to_string(), true, false);
    while let Some(c) = WITH.captures(&rest) {
        microphone |= c.name("mic").is_some();
        sound &= c.name("none").is_none();
        let verb = c.name("verb").map_or("", |m| m.as_str()).to_string();
        rest.truncate(c.get(0).map_or(0, |m| m.start()));
        rest += &verb;
    }
    let what = START.iter().find_map(|way| way.captures(&rest)).and_then(|c| match ["what", "that", "of", "front"].iter().find_map(|name| c.name(name)) {
        Some(what) => target_named(what.as_str()),
        None => Some("screen".to_string()),
    })?;
    let mut args = json!({ "action": "start", "what": what });
    if microphone {
        args["microphone"] = true.into();
    }
    if !sound {
        args["sound"] = false.into();
    }
    Some(args)
}

/// What is to be recorded, as `target` finds it: "screen", "window", "left monitor", "discord". None
/// where the words name no picture of the PC ("record a memo", "record the song").
fn target_named(said: &str) -> Option<String> {
    static SCREEN: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:what(?:s| is) (?:happening )?on |everything on |was auf )?(?:my |the |this |your |whole |entire |ganzen? |meinen |meinem |den |dem |diesen )*(?:pc |computer )?(?:screen|desktop|display|monitor|bildschirm|pc|computer)(?: (?:ist|passiert|zu sehen ist))?$|^(?:what|everything) i ?(?:a?m doing|do)(?: (?:here|on (?:my |the )?(?:pc|computer|screen)))?$|^(?:was|alles was) ich (?:hier |gerade )*(?:mache|tue)$")
    });
    static WINDOW: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:just |only |nur )?(?:this|the|my|that|the current|the active|dieses|das|das aktuelle) (?:(?:current|active|front|open) )?(?:window|program|app|application|fenster|programm)(?: in front| im vordergrund| i ?a?m (?:in|using))?$"));
    static GAMEPLAY: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:my|the|this|mein|das) )?game ?play$"));
    static MONITOR: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:(?:my|the|meinen|den|dem) )?(?:(?P<which>left|right|middle|main|primary|second|first|third|other|upper|lower|top|bottom|linken|rechten|mittleren|zweiten|ersten|dritten|anderen)(?:[- ]hand)? (?:screen|monitor|display|bildschirm)|(?:screen|monitor|display|bildschirm) (?P<number>one|two|three|four|\d|eins|zwei|drei|vier))$")
    });
    static ALL: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:all |both |alle |beide )(?:of )?(?:my |the |meine )?(?:screens|monitors|displays|bildschirme|monitore)$"));
    if SCREEN.is_match(said) || ALL.is_match(said) {
        return Some("screen".to_string());
    }
    if WINDOW.is_match(said) {
        return Some("window".to_string());
    }
    if GAMEPLAY.is_match(said) {
        return Some("game".to_string());
    }
    if let Some(c) = MONITOR.captures(said) {
        let which = c.name("which").or(c.name("number"))?.as_str();
        return Some(format!("{which} monitor"));
    }
    let program = ["the ", "my ", "das ", "mein ", "meinen "].iter().find_map(|word| said.strip_prefix(word)).unwrap_or(said);
    let program = program.trim_end_matches(" window").trim_end_matches(" fenster");
    (crate::winctl::the_game(program) || crate::apps::find_spec(program).is_some() || crate::appindex::is_known(program)).then(|| program.to_string())
}

pub async fn run(ctx: &ToolContext, args: &Value) -> Result<String, String> {
    let action = args["action"].as_str().unwrap_or("status");
    // (A test films nobody's screen and opens nothing on it.)
    if action != "status" && (crate::platform::hands_off() || crate::live_self_tester::dry()) {
        return Ok(say(format!("The recorder: {action}."), "Very good, Sir."));
    }
    match action {
        "start" => start(ctx, args).await,
        "stop" => stop(ctx, false).await,
        "discard" => stop(ctx, true).await,
        "play" => match newest() {
            Some(file) => {
                ctx.focus.note_file(&file);
                crate::platform::open(&file.to_string_lossy())?;
                Ok(say(format!("Playing {}", file.display()), "Here it is, Sir."))
            }
            None => none(),
        },
        // (While one runs, "delete the recording" may well mean that one.)
        "trash" if recording() => asks(ctx, "Shall I stop the recording and throw it away, Sir?", "discard"),
        "trash" => newest().map_or_else(none, |file| crate::kit_files::trash_newest(ctx, args, file, "recording", TOOL)),
        "pause" if recording() => asks(ctx, "I can't pause a recording, Sir. Shall I stop it?", "stop"),
        "pause" => Ok(say("Nothing is being recorded.", "I'm not recording, Sir.")),
        "folder" => {
            let folder = folder();
            if !folder.is_dir() {
                return none();
            }
            crate::platform::open(&folder.to_string_lossy())?;
            Ok(say(format!("Recordings: {}", folder.display()), "In your videos, Sir. I've opened the folder."))
        }
        _ => Ok(match now().as_ref() {
            Some(on) => say(format!("Recording {} for {}.", on.what, length(on)), format!("Yes, Sir. For {}.", length(on))),
            None => say("Nothing is being recorded.", "No, Sir."),
        }),
    }
}

fn none() -> Result<String, String> {
    Ok(say("There is no recording yet.", "There is no recording yet, Sir."))
}

/// A question that a yes answers with `action`.
fn asks(ctx: &ToolContext, question: &str, action: &str) -> Result<String, String> {
    ctx.focus.note_offer(crate::focus::PendingOffer { tool: TOOL.into(), args: json!({ "action": action }), terminate: None });
    Ok(say(question, question))
}

fn folder() -> PathBuf {
    crate::features::user_folder("Videos").join("JAI_Recordings")
}

/// The latest finished recording.
pub(crate) fn newest() -> Option<PathBuf> {
    let running = now().as_ref().map(|on| on.file.clone());
    let files = std::fs::read_dir(folder()).ok()?.flatten().map(|entry| entry.path());
    files.filter(|file| file.extension().is_some_and(|kind| kind == "mp4") && running.as_ref() != Some(file)).max_by_key(|file| file.metadata().and_then(|about| about.modified()).ok())
}

fn length(on: &Recording) -> String {
    crate::reminders::spoken_duration(on.began.get().map_or(0, |since| since.elapsed().as_secs() as i64).max(1))
}

/// "Record this window for two minutes with my microphone": its time last, as the orders with an end
/// are read (`later::order`).
pub(crate) fn time_last(text: &str) -> Option<String> {
    static LAST: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"(?i)^(?P<what>.*\b(?:record|film|recording|video|nimm|nehme?|zeichne|aufnahme)\b.*?),? (?P<time>(?:for|until|till|für|bis) .+?),? ",
            r"(?P<with>(?:with|without|mit|ohne) (?:my |the |any |no |meinem |meiner |dem |der |den )?(?:mic(?:rophone)?|voice|sound|audio|mikro(?:fon)?|stimme|ton)\b.*?)[.!\s]*$"
        ))
    });
    LAST.captures(text).map(|c| format!("{} {} {}", &c["what"], &c["with"], &c["time"]))
}

/// Held from the first look for a picture until there is one: a recording asked for twice begins once,
/// and a "stop" that comes in between waits for what it is to stop.
static BEGINS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn already() -> Option<String> {
    now().as_ref().map(|on| say(format!("Recording {} already.", on.what), format!("I'm recording already, Sir, for {}.", length(on))))
}

async fn start(ctx: &ToolContext, args: &Value) -> Result<String, String> {
    if let Some(on) = already() {
        return Ok(on);
    }
    let (target, what) = target(args["what"].as_str().unwrap_or("screen"))?;
    let folder = folder();
    std::fs::create_dir_all(&folder).map_err(|e| format!("I can't write into your videos folder, Sir: {e}."))?;
    if crate::disk_map::disk_space(&folder).is_some_and(|(_, free)| free < NEEDS) {
        return Err("There is too little room left on that drive for a recording, Sir.".to_string());
    }
    if let Some(offer) = lacking(ctx, TOOL, args).await? {
        return Ok(offer);
    }
    let Ok(_begins) = BEGINS.try_lock() else { return Ok(say("The recording begins already.", "It's beginning already, Sir.")) };
    if let Some(on) = already() {
        return Ok(on);
    }
    let microphone = (args["microphone"] == true).then(|| crate::ears::heard_by(ctx.config.read(|c| c.preferred_mic.clone())));
    // (On Linux no name is the sound server's own choice; ffmpeg on Windows needs one.)
    if cfg!(windows) && microphone == Some(None) {
        return Err("I find no microphone for it, Sir.".to_string());
    }
    let file = folder.join(format!("{}.mp4", chrono::Local::now().format("%Y-%m-%d_%H-%M-%S")));
    let (began, stop) = (Arc::new(OnceLock::new()), Arc::new(AtomicBool::new(false)));
    let ((ready, is_ready), (ended, over)) = (mpsc::channel(), mpsc::channel());
    let job = Job {
        target,
        pc: args["sound"] != false,
        aloud: ctx.modality.aloud(),
        microphone: microphone.map(Option::unwrap_or_default),
        file: file.clone(),
        form: LIVE,
        log: Path::new(&ctx.config.read(|c| c.log_file.clone())).with_file_name("jai-recorder.log"),
        began: began.clone(),
        stop: stop.clone(),
        most: None,
    };
    let others = if job.pc && crate::call_mode::in_call() { " The others in the call will be on it, too." } else { "" };
    let named = what.clone();
    std::thread::Builder::new()
        .name("jai-recorder".into())
        .spawn(move || {
            let end = record(&job, &ready, None);
            tracing::info!("[RECORD] The recording of {named} is over: {end:?}");
            // (First this, then the look at `NOW`: `start` does it the other way round, so one of the two
            // tells of an end that comes at once.)
            let _ = ended.send(end.clone().map(drop));
            // (Whoever stopped it by word took it out before and tells what came of it.)
            let by_itself = now().take_if(|on| on.file == job.file);
            if let Some(on) = by_itself {
                crate::later::ended(TOOL);
                crate::announcements::say(match &end {
                    Ok(Some(why)) => format!("{why}, Sir. The recording ends there, after {}.", length(&on)),
                    Ok(None) => "The recording is over, Sir.".to_string(),
                    Err(e) => format!("The recording broke off, Sir: {e}."),
                });
            }
        })
        .map_err(|e| e.to_string())?;
    // (Whether there is a picture at all is known before he says that he records.)
    let up = tokio::task::spawn_blocking(move || is_ready.recv_timeout(Duration::from_secs(8))).await.map_err(|e| e.to_string())?;
    match up {
        Ok(Ok(())) => {}
        Ok(Err(e)) => return Err(e),
        Err(_) => {
            stop.store(true, Ordering::Release);
            return Err("The screen's picture did not come, Sir.".to_string());
        }
    }
    {
        let mut on = now();
        if let Ok(Err(e)) = over.try_recv() {
            return Err(format!("The recording broke off, Sir: {e}."));
        }
        *on = Some(Recording { what: what.clone(), file, began, stop, over, args: args.clone() });
    }
    // (Kept here: only where one really began is there something to end.)
    crate::undo::keep(crate::undo::Step { done: "the recording is saved", interface: None, made: None, windows: Vec::new(), widgets: Vec::new(), calls: vec![(TOOL, json!({"action": "stop"}))] });
    Ok(say(format!("Recording {what}.{others}"), format!("Recording, Sir.{others}")))
}

async fn stop(ctx: &ToolContext, discard: bool) -> Result<String, String> {
    drop(BEGINS.lock().await);
    let Some(on) = now().take() else { return Ok(say("Nothing is being recorded.", "I'm not recording, Sir.")) };
    crate::later::ended(TOOL);
    let (file, length, begun) = (on.file.clone(), length(&on), on.began.get().is_some());
    on.stop.store(true, Ordering::Release);
    let end = tokio::task::spawn_blocking(move || on.over.recv_timeout(Duration::from_secs(12))).await.map_err(|e| e.to_string())?;
    if discard || !begun {
        let _ = std::fs::remove_file(&file);
        return Ok(say("The recording is discarded.", if begun { "Discarded, Sir." } else { "Nothing was recorded yet, Sir." }));
    }
    if !file.metadata().is_ok_and(|about| about.len() > 1000) {
        return Err(match end {
            Ok(Err(e)) => format!("Nothing came of the recording, Sir: {e}."),
            _ => "Nothing came of the recording, Sir.".to_string(),
        });
    }
    ctx.focus.note_file(&file);
    Ok(say(format!("Saved: {}", file.display()), format!("Saved, Sir: {length}.")))
}

/// For his next start (`goes_on`): he records on, into a second film.
pub fn stands() -> Option<Value> {
    now().as_ref().map(|on| on.args.clone())
}

pub fn take_up(ctx: &ToolContext, was: Value) {
    let ctx = ctx.clone();
    tokio::spawn(async move {
        // (No order of Sir's: "undo that" does not mean it.)
        crate::undo::set_undoing(true);
        let begun = start(&ctx, &was).await;
        crate::undo::set_undoing(false);
        match begun {
            Ok(_) => crate::hud_notify::record("I was restarted: the recording goes on in a second film.", false),
            Err(e) => crate::goes_on::tell_later(format!("Since I was restarted, Sir, I no longer record. {e}")),
        }
    });
}

/// J.A.I. quits: a recording that runs is finished first.
pub fn end() {
    if let Some(on) = now().take() {
        on.stop.store(true, Ordering::Release);
        let _ = on.over.recv_timeout(Duration::from_secs(6));
    }
}

/// `target` as a film without an end, or as a sound without one (`form`: how ffmpeg writes it), to the TV at the other
/// end of `to`, until `stop`, until it is over (why) or until nobody takes it any more.
pub(crate) fn live(target: Target, form: &'static str, to: &std::net::TcpStream, stop: &Arc<AtomicBool>) -> Result<Option<String>, String> {

    let job = Job { target, pc: true, aloud: false, microphone: None, file: PathBuf::new(), form, log: std::env::temp_dir().join("jai-live.log"), began: Arc::default(), stop: Arc::clone(stop), most: Some(TV) };
    record(&job, &mpsc::channel().0, Some(to))
}

/// The window of J.A.I.'s own of this title.
pub(crate) fn of_his(title: &str) -> Option<Target> {
    #[cfg(windows)]
    return Some(Target::Window(title.to_string(), [0, 0]));
    #[cfg(not(windows))]
    crate::plasma::windows().into_iter().find(|w| w.pid == std::process::id() && w.title == title).map(|w| Target::Window(w.uuid, [w.geometry[2], w.geometry[3]]))
}

/// What he records, and how he calls it.
pub(crate) fn target(what: &str) -> Result<(Target, String), String> {
    let monitors = crate::monitors::recent();
    let here = || crate::wallpaper::monitor_in_use(&monitors).or_else(|| monitors.iter().find(|m| m.primary).or(monitors.first()).cloned());
    if matches!(what, "" | "screen") {
        return here().map(|m| (Target::Screen(m), "your screen".to_string())).ok_or_else(|| "I see no screen here, Sir.".to_string());
    }
    if let Some(which) = what.strip_suffix(" monitor") {
        let current = here().map(|m| m.index);
        let n = crate::monitors::resolve(&json!(which), current, &monitors).ok_or_else(|| format!("I see no {which} monitor, Sir."))?;
        let there = monitors.iter().find(|m| m.index == n).cloned().ok_or_else(|| format!("I see no {which} monitor, Sir."))?;
        return Ok((Target::Screen(there), format!("the {which} monitor")));
    }
    window(what)
}

/// The window with that number (`Target::Window`), if it still stands.
pub(crate) fn that_window(id: &str) -> Option<(Target, String)> {
    #[cfg(not(windows))]
    return crate::plasma::windows().into_iter().find(|w| w.uuid == id).map(|w| (Target::Window(w.uuid.clone(), [w.geometry[2], w.geometry[3]]), crate::apps::display_name(&w.program())));
    #[cfg(windows)]
    window(id).ok()
}

/// The window in front, or that program's: the one that is to be seen.
fn window(what: &str) -> Result<(Target, String), String> {
    use crate::winctl::WindowTarget;
    let asked = if what == "window" { WindowTarget::Active } else { WindowTarget::Named(what.to_string()) };
    let none = || format!("I see no window of {}, Sir.", crate::apps::display_name(what));
    const HIDDEN: &str = "That window is in the taskbar, Sir. There is nothing to see of it.";
    #[cfg(not(windows))]
    {
        let mut all = crate::winctl::kde_windows(&asked)?;
        all.sort_by_key(|w| w.is(crate::plasma::state::MINIMIZED));
        let it = all.into_iter().next().ok_or_else(none)?;
        if it.is(crate::plasma::state::MINIMIZED) {
            return Err(HIDDEN.to_string());
        }
        Ok((Target::Window(it.uuid.clone(), [it.geometry[2], it.geometry[3]]), crate::apps::display_name(&it.program())))
    }
    #[cfg(windows)]
    {
        let it = crate::winctl::find_windows(&asked)?.into_iter().next().ok_or_else(none)?;
        let ([l, t, r, b], _, minimised) = crate::win32::window_state(it.hwnd).ok_or_else(none)?;
        if minimised {
            return Err(HIDDEN.to_string());
        }
        Ok((Target::Window(it.title.clone(), [r - l, b - t]), crate::apps::display_name(&it.process)))
    }
}

/// The parts of GStreamer a recording is made of, and Arch's packages with them.
#[cfg(target_os = "linux")]
const PARTS: [(&str, &str); 5] = [
    ("queue", "gstreamer"),
    ("pipewiresrc", "gst-plugin-pipewire"),
    ("opusenc", "gst-plugins-base"),
    ("h264parse", "gst-plugins-bad"),
    ("mpegtsmux", "gst-plugins-bad"),
];

/// The encoders, the graphics cards' first (GStreamer has theirs only where the card can), each with
/// what it needs before it and how it is set; whether the picture may come 60 times a second.
#[cfg(target_os = "linux")]
const ENCODERS: [(&str, &str, bool); 4] = [
    ("nvh264enc", "nvh264enc rc-mode=vbr const-quality=23 max-bitrate=50000 gop-size=120 zerolatency=true", true),
    ("vah264enc", "videoconvert ! video/x-raw,format=NV12 ! vah264enc rate-control=cqp qpi=23 qpp=25 key-int-max=120", true),
    ("x264enc", "videoconvert ! video/x-raw,format=NV12 ! x264enc pass=qual quantizer=23 speed-preset=veryfast tune=zerolatency key-int-max=120", false),
    ("openh264enc", "videoconvert ! openh264enc complexity=low bitrate=12000000 gop-size=120", false),
];

#[cfg(target_os = "linux")]
fn has_part(name: &str) -> bool {
    Command::new("gst-inspect-1.0").args(["--exists", name]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
}

#[cfg(target_os = "linux")]
fn encoder() -> Option<(&'static str, bool)> {
    ENCODERS.iter().find(|(name, ..)| has_part(name)).map(|(_, line, fast)| (*line, *fast))
}

/// What this PC lacks for a recording: his offer to install it, or that done on Sir's yes.
#[cfg(target_os = "linux")]
pub(crate) async fn lacking(ctx: &ToolContext, tool: &str, args: &Value) -> Result<Option<String>, String> {
    let look = || {
        let mut packages: Vec<&str> = PARTS.iter().filter(|(name, _)| !has_part(name)).map(|(_, package)| *package).collect();
        packages.dedup();
        if encoder().is_none() {
            packages.push("gst-plugins-ugly");
        }
        if crate::features::find_tool("ffmpeg").is_none() {
            packages.push("ffmpeg");
        }
        packages
    };
    let lacks = tokio::task::spawn_blocking(look).await.map_err(|e| e.to_string())?;
    if lacks.is_empty() {
        return Ok(None);
    }
    if crate::apps::which("pacman").is_none() {
        return Err(format!("This PC lacks what I record with, Sir: {}.", lacks.join(", ")));
    }
    if args["install"] == true {
        crate::github_build::system_install(&lacks).await?;
        return if tokio::task::spawn_blocking(look).await.map_err(|e| e.to_string())?.is_empty() { Ok(None) } else { Err("Something I record with is missing still, Sir.".to_string()) };
    }
    let mut yes = args.clone();
    yes["install"] = true.into();
    ctx.focus.note_offer(crate::focus::PendingOffer { tool: tool.into(), args: yes, terminate: None });
    Ok(Some(say(format!("Not installed yet: {}.", lacks.join(", ")), "What I record with is not installed yet, Sir. Shall I install it?")))
}

#[cfg(not(target_os = "linux"))]
pub(crate) async fn lacking(_: &ToolContext, _: &str, _: &Value) -> Result<Option<String>, String> {
    crate::features::find_tool("ffmpeg").map(|_| None).ok_or_else(|| "I need FFmpeg to record the screen, and it is not installed.".to_string())
}

/// Records until it is stopped, or until it ends by itself (why). `ready` hears whether there is a picture.
/// It goes into the job's file, or at once `to` whoever watches.
#[cfg(target_os = "linux")]
fn record(job: &Job, ready: &mpsc::Sender<Result<(), String>>, to: Option<&std::net::TcpStream>) -> Result<Option<String>, String> {
    // (On the TV Sir's pointer has no business.)
    let mut cast = match (!matches!(job.target, Target::Sound)).then(|| cast::open(&job.target, to.is_none())).transpose() {
        Ok(cast) => cast,
        Err(e) => {
            let _ = ready.send(Err(e.clone()));
            return Err(e);
        }
    };
    let _ = ready.send(Ok(()));
    if job.pc && to.is_none() {
        his_word(job);
    }
    if job.stopped() {
        return Ok(None);
    }
    let (line, fast) = encoder().ok_or("no encoder")?;
    // (Over the air, and seen from the sofa.)
    let line = &if to.is_some() { line.replace("const-quality=23 max-bitrate=50000", "const-quality=26 max-bitrate=12000") } else { line.to_string() };
    let _ = std::fs::write(&job.log, "");
    let began = *job.began.get_or_init(Instant::now);
    let card = stays_on_the_card(job, line);
    let end = film(&mut cast, job, line, fast, card, to);
    if card && end.is_err() && began.elapsed() < Duration::from_secs(6) {
        COPIED.store(true, Ordering::Relaxed);
        return film(&mut cast, job, line, fast, false, to);
    }
    end
}


/// Whether the graphics card failed to take KWin's pictures from its own memory here: they are copied since.
#[cfg(target_os = "linux")]
static COPIED: AtomicBool = AtomicBool::new(false);

/// Whether the pictures need not leave the graphics card on their way from KWin to its encoder (NVIDIA's, and a
/// whole screen, whose size is right as it is): a third of the processor's work.
#[cfg(target_os = "linux")]
fn stays_on_the_card(job: &Job, encoder: &str) -> bool {
    encoder.starts_with("nvh264enc") && matches!(job.target, Target::Screen(_)) && !COPIED.load(Ordering::Relaxed) && has_part("glupload")
}

/// Starts what turns the cast into a stream of film.
#[cfg(target_os = "linux")]
fn source(node: u32, job: &Job, encoder: &str, fast: bool, card: bool, heard: Stdio) -> Result<Child, String> {
    let errors = std::fs::OpenOptions::new().append(true).create(true).open(&job.log).map_or_else(|_| Stdio::null(), Stdio::from);
    child(Command::new("gst-launch-1.0").args(["-q", "-e"]).args(pipeline(node, job, encoder, fast, card).split_whitespace()).stdin(heard).stdout(Stdio::piped()).stderr(errors))
}

/// Keeps the last `keep` of the screen in use in `ring` until `stop`, with the PC's sound. Only where the graphics
/// card does it all (else false): on the processor it would cost a game its pictures.
#[cfg(target_os = "linux")]
pub(crate) fn roll(ring: &Mutex<crate::screen_ring::Ring>, keep: Duration, stop: &Arc<AtomicBool>) -> Result<bool, String> {
    use std::io::Read;
    /// (Three minutes at the most it is allowed to need, and more of a quiet picture.)
    const MOST: usize = 256 << 20;
    let Some((line, _)) = encoder().filter(|_| PARTS.iter().all(|(name, _)| has_part(name))) else { return Ok(false) };
    let job = Job { target: target("")?.0, pc: true, aloud: false, microphone: None, file: PathBuf::new(), form: LIVE, log: std::env::temp_dir().join("jai-replay.log"), began: Arc::default(), stop: Arc::clone(stop), most: None };
    if !stays_on_the_card(&job, line) {
        return Ok(false);
    }
    let _ = std::fs::write(&job.log, "");
    let mut cast = cast::open(&job.target, true)?;
    let mut gst = source(cast.node, &job, &line.replace("const-quality=23 max-bitrate=50000", "const-quality=27 max-bitrate=16000"), true, true, Stdio::null())?;
    let mut from = gst.stdout.take().ok_or("no pipe")?;
    std::thread::scope(|scope| {
        scope.spawn(move || {
            let mut part = vec![0; 1 << 16];
            while let Ok(n @ 1..) = from.read(&mut part) {
                ring.lock().unwrap_or_else(|e| e.into_inner()).push(&part[..n], Instant::now(), keep, MOST);
            }
        });
        let end = loop {
            cast.wait(500);
            if job.stopped() {
                break Ok(true);
            }
            if cast.over() || matches!(gst.try_wait(), Ok(Some(_))) {
                break Err(job.fault());
            }
        };
        // SAFETY: a signal to his own child, which is not waited for yet.
        unsafe { libc::kill(gst.id() as i32, libc::SIGINT) };
        finish(&mut gst, Duration::from_secs(2));
        end
    })
}

/// `target` as single pictures, `to` a TV on which Sir's fingers steer it, for as long as `goes_on`. A film is seconds
/// behind there; these come at once, smaller and without sound. `pointer`: with Sir's mouse pointer, where he moves that.
#[cfg(target_os = "linux")]
pub(crate) fn quick(target: &Target, pointer: bool, to: &std::net::TcpStream, goes_on: impl Fn() -> bool) -> Result<(), String> {
    let (size, whole) = match target {
        Target::Window(_, size) => (*size, false),
        Target::Screen(m) => ([m.width(), m.height()], true),
        Target::Sound => return Err("nothing to see".to_string()),
    };
    let [w, h] = fitted(size, [1280, 720]);
    let ffmpeg = crate::features::find_tool("ffmpeg").ok_or("ffmpeg is missing")?;
    let mut cast = cast::open(target, pointer)?;
    // (A whole screen is made small on the graphics card, where that can: to copy it large costs the PC's own smoothness.)
    let small = if whole && !COPIED.load(Ordering::Relaxed) && has_part("nvh264enc") && has_part("glupload") {
        format!("! video/x-raw(memory:DMABuf),max-framerate=30/1 ! glupload ! glcolorconvert ! glcolorscale ! video/x-raw(memory:GLMemory),width={w},height={h} ! gldownload")
    } else {
        format!("always-copy=true ! video/x-raw,max-framerate=30/1 ! videoscale add-borders=true ! video/x-raw,width={w},height={h},pixel-aspect-ratio=1/1")
    };
    let line = format!("pipewiresrc path={} do-timestamp=true {small} ! videoconvert ! video/x-raw,format=I420 ! queue max-size-buffers=1 leaky=downstream ! fdsink", cast.node);
    let mut gst = child(Command::new("gst-launch-1.0").arg("-q").args(line.split_whitespace()).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()))?;
    let from = gst.stdout.take().ok_or("no pipe")?;
    let mut command = Command::new(ffmpeg);
    command.args(format!("-hide_banner -loglevel error -f rawvideo -pix_fmt yuv420p -video_size {w}x{h} -framerate 30 -i pipe:0 {PICTURES}").split(' ')).stdin(from).stderr(Stdio::null());
    let end = sent(&mut command, Some(to)).and_then(|(writer, gone)| {
        until(writer, &gone, || {
            cast.wait(100);
            goes_on() && !cast.over()
        })
    });
    finish(&mut gst, Duration::ZERO);
    end
}

#[cfg(windows)]
pub(crate) fn quick(target: &Target, pointer: bool, to: &std::net::TcpStream, goes_on: impl Fn() -> bool) -> Result<(), String> {
    let mut command = Command::new(crate::features::find_tool("ffmpeg").ok_or("ffmpeg is missing")?);
    command.args(seen_by_gdi(target, pointer)).args(["-vf", "scale='min(1280,iw)':'min(720,ih)':force_original_aspect_ratio=decrease:force_divisible_by=2,format=yuvj420p"]).args(PICTURES.split(' ')).stdin(Stdio::null()).stderr(Stdio::null());
    let (writer, gone) = sent(&mut command, Some(to))?;
    until(writer, &gone, || {
        std::thread::sleep(Duration::from_millis(100));
        goes_on()
    })
}

/// Lets `writer` work until it is no longer wanted or nobody takes it any more; an error if it broke off before.
#[cfg(any(windows, target_os = "linux"))]
fn until(mut writer: Child, gone: &AtomicBool, mut goes_on: impl FnMut() -> bool) -> Result<(), String> {
    let end = loop {
        if !goes_on() || gone.load(Ordering::Acquire) {
            break Ok(());
        }
        if !matches!(writer.try_wait(), Ok(None)) {
            break Err("its programs ended".to_string());
        }
    };
    finish(&mut writer, Duration::ZERO);
    end
}

#[cfg(not(any(windows, target_os = "linux")))]
pub(crate) fn quick(_: &Target, _: bool, _: &std::net::TcpStream, _: impl Fn() -> bool) -> Result<(), String> {
    Err("no screen here".to_string())
}

/// The largest size of these proportions that `most` has room for. (H.264 wants even ones.)
#[cfg(target_os = "linux")]
fn fitted([w, h]: [i32; 2], [most_w, most_h]: [i32; 2]) -> [i32; 2] {
    let by = (most_w as f32 / w.max(1) as f32).min(most_h as f32 / h.max(1) as f32).min(1.0);
    [w, h].map(|side| (side as f32 * by).round() as i32 & !1)
}

/// Films the cast into the job's file, or `to` whoever watches, until it is stopped or ends by itself (why).
#[cfg(target_os = "linux")]
fn film(cast: &mut Option<cast::Cast>, job: &Job, encoder: &str, fast: bool, card: bool, to: Option<&std::net::TcpStream>) -> Result<Option<String>, String> {
    let (mut ear, heard) = match to.and_then(|_| crate::pipewire_graph::Ear::open()) {
        Some((ear, heard)) => (Some(ear), Stdio::from(heard)),
        None if to.is_some() => return Err("PipeWire's recorder did not start".to_string()),
        None => (None, Stdio::null()),
    };
    let mut gst = source(cast.as_ref().map_or(0, |cast| cast.node), job, encoder, fast, card, heard)?;
    let errors = || std::fs::OpenOptions::new().append(true).create(true).open(&job.log).map_or_else(|_| Stdio::null(), Stdio::from);
    let from = gst.stdout.take().ok_or("no pipe")?;
    let ffmpeg = crate::features::find_tool("ffmpeg").ok_or("ffmpeg is missing")?;
    let mut command = Command::new(ffmpeg);
    // (On a busy PC the first pictures can come too late and be left out: it waits for the next whole one, 120 pictures
    // on at the most. Begun without one, no TV and no player takes the film. `scan_all_pmts`: it looks for no other
    // programme in the stream; ffmpeg's own setting does, always for the whole ten seconds.)
    command.args(["-hide_banner", "-loglevel", "error", "-y", "-scan_all_pmts", "0", "-analyzeduration", "10000000", "-probesize", "50000000", "-f", "mpegts", "-i", "pipe:0", "-c:v", "copy", "-c:a", "aac", "-b:a", "192k"]).stdin(Stdio::from(from)).stderr(errors());
    // (Written in pieces that are whole each, so the file plays even where he was cut off.)
    if to.is_some() { command.args(job.form.split(' ')) } else { command.args(["-movflags", "+hybrid_fragmented"]).arg(&job.file).stdout(Stdio::null()) };
    let (mut writer, gone) = sent(&mut command, to).inspect_err(|_| { let _ = gst.kill(); })?;
    let mut looked = Instant::now();
    let mut listened: Option<Instant> = None;
    let end = loop {
        if let Some(ear) = ear.as_mut().filter(|_| listened.is_none_or(|at| at.elapsed() > Duration::from_secs(1))) {
            ear.follow(|| sounds_with(&job.target));
            listened = Some(Instant::now());
        }
        match cast.as_mut() {
            Some(cast) => cast.wait(200),
            None => std::thread::sleep(Duration::from_millis(200)),
        }
        if job.stopped() || gone.load(Ordering::Acquire) {
            break Ok(None);
        }
        if cast.as_ref().is_some_and(cast::Cast::over) {
            break Ok(Some(if matches!(job.target, Target::Window(..)) { "The window is closed" } else { "The monitor is gone" }.to_string()));
        }
        if matches!(gst.try_wait(), Ok(Some(_))) || matches!(writer.try_wait(), Ok(Some(_))) {
            break Err(job.fault());
        }
        if job.full(&mut looked) {
            break Ok(Some("The drive is nearly full".to_string()));
        }
    };
    // SAFETY: a signal to his own child, which is not waited for yet.
    unsafe { libc::kill(gst.id() as i32, libc::SIGINT) };
    finish(&mut gst, Duration::from_secs(4));
    finish(&mut writer, Duration::from_secs(4));
    end
}

/// The program whose sound belongs to what is shown (none: all of them): a window's own, and with a window of J.A.I.'s,
/// such as the party lyrics, the player's.
#[cfg(target_os = "linux")]
fn sounds_with(target: &Target) -> Option<u32> {
    match target {
        Target::Screen(_) => None,
        Target::Sound => crate::media::mpris::player(),
        Target::Window(id, _) => match crate::plasma::windows().into_iter().find(|w| w.uuid == *id)?.pid {
            pid if pid == std::process::id() => crate::media::mpris::player(),
            pid => Some(pid),
        },
    }
}

/// The way from KWin's picture and the sound server to the writer's pipe.
#[cfg(target_os = "linux")]
fn pipeline(node: u32, job: &Job, encoder: &str, fast: bool, card: bool) -> String {
    let rate = if fast { 60 } else { 30 };
    // (A film keeps its size when the window changes its own.)
    let fitted = |w: i32, h: i32| fitted([w, h], job.most.unwrap_or([i32::MAX; 2]));
    let (size, scaled) = match &job.target {
        Target::Window(_, [w, h]) => {
            let [w, h] = fitted(*w, *h);
            (format!("videoscale add-borders=true ! video/x-raw,width={w},height={h},pixel-aspect-ratio=1/1 ! "), String::new())
        }
        Target::Screen(m) if job.most.is_some_and(|[w, h]| m.width() > w || m.height() > h) => match fitted(m.width(), m.height()) {
            [w, h] if card => (String::new(), format!("glcolorscale ! video/x-raw(memory:GLMemory),width={w},height={h} ! glcolorconvert ! ")),
            [w, h] => (format!("videoscale ! video/x-raw,width={w},height={h} ! "), String::new()),
        },
        Target::Screen(_) => Default::default(),
        Target::Sound => Default::default(),
    };
    let (copy, picture) = if card {
        ("", format!("video/x-raw(memory:DMABuf),max-framerate={rate}/1 ! glupload ! glcolorconvert ! {scaled}video/x-raw(memory:GLMemory),format=NV12"))
    } else {
        (" always-copy=true", format!("video/x-raw,max-framerate={rate}/1"))
    };
    // (For the TV as many pictures every second, evenly: one that shows 60 stumbles over KWin's, which come as they are drawn.)
    let even = match job.most {
        Some(_) if card => format!("videorate ! video/x-raw(memory:GLMemory),framerate={rate}/1 ! "),
        Some(_) => format!("videorate ! video/x-raw,framerate={rate}/1 ! "),
        None => String::new(),
    };
    let mut line = if matches!(job.target, Target::Sound) { String::new() } else { format!("pipewiresrc path={node} do-timestamp=true keepalive-time=200{copy} ! {picture} ! {size}{even}{encoder} ! h264parse config-interval=-1 ! queue ! m. ") };
    // (The TV's sound comes from the programs themselves: `pipewire_graph::Ear`.)
    let pc = if job.most.is_some() { "fdsrc fd=0 do-timestamp=true ! audio/x-raw,format=S16LE,layout=interleaved,channels=2,rate=48000 ! audiorate tolerance=60000000" } else { "pipewiresrc stream-properties=props,stream.capture.sink=true do-timestamp=true" };
    let microphone = job.microphone.as_ref().map(|source| if source.is_empty() { "pipewiresrc do-timestamp=true".to_string() } else { format!("pipewiresrc target-object={source} do-timestamp=true") });
    let heard = |from: &str| format!("{from} ! audio/x-raw,rate=48000 ! queue ! audioconvert ! audioresample ! audio/x-raw,channels=2 ! ");
    // (The stream names what is in it when it begins, and ffmpeg takes that alone: so it begins with the picture, however
    // late a busy PC brings that one, and the sound waits.)
    const OPUS: &str = "opusenc bitrate=256000 ! queue max-size-time=0 max-size-buffers=0 max-size-bytes=0 ! m. ";
    match (job.pc, microphone) {
        (true, Some(microphone)) => line += &format!("audiomixer name=both ! {OPUS}{}both. {}both. ", heard(pc), heard(&microphone)),
        (true, None) => line += &format!("{}{OPUS}", heard(pc)),
        (false, Some(microphone)) => line += &format!("{}{OPUS}", heard(&microphone)),
        (false, None) => {}
    }
    line + "mpegtsmux name=m latency=8000000000 ! fdsink"
}

/// How many samples of silence belong behind the `written` ones after so long at `rate` a second.
/// (Windows hands over nothing while nothing plays; a fifth of a second is left to what is on its way.)
#[cfg(any(windows, test))]
fn silence(written: usize, since: Duration, rate: usize) -> usize {
    let due = (since.as_secs_f64() - 0.2).max(0.) * rate as f64;
    (due as usize).saturating_sub(written)
}

#[cfg(windows)]
fn words(line: &str) -> Vec<String> {
    line.split_whitespace().map(str::to_string).collect()
}

/// What ffmpeg is told to see `target` on Windows.
#[cfg(windows)]
fn seen_by_gdi(target: &Target, pointer: bool) -> Vec<String> {
    let mut inputs = words(&format!("-hide_banner -loglevel error -y -f gdigrab -draw_mouse {} -framerate 30", u8::from(pointer)));
    match target {
        Target::Screen(m) => inputs.extend(words(&format!("-offset_x {} -offset_y {} -video_size {}x{} -i desktop", m.rect[0], m.rect[1], (m.rect[2] - m.rect[0]) & !1, (m.rect[3] - m.rect[1]) & !1))),
        Target::Window(title, _) => inputs.extend(["-i".to_string(), format!("title={title}")]),
        Target::Sound => inputs = words("-hide_banner -loglevel error -y"),
    }
    inputs
}

/// Windows: ffmpeg takes the picture from the desktop, and the PC's sound comes down its pipe.
// shortcut: GDI's picture, 30 a second and black where a game owns the whole screen; ddagrab once
// it can be tried on a real Windows PC.
#[cfg(windows)]
fn record(job: &Job, ready: &mpsc::Sender<Result<(), String>>, to: Option<&std::net::TcpStream>) -> Result<Option<String>, String> {
    use std::io::Write;
    let _ = ready.send(Ok(()));
    if job.pc && to.is_none() {
        his_word(job);
    }
    if job.stopped() {
        return Ok(None);
    }
    let ffmpeg = crate::features::find_tool("ffmpeg").ok_or("ffmpeg is missing")?;
    let heard = if job.pc { crate::pc_audio::open(&crate::pc_audio::Source::Default) } else { None };
    let rate = heard.as_ref().map_or(48_000, |(_, _, rate, _)| *rate);
    let mut inputs = seen_by_gdi(&job.target, to.is_none());
    if job.pc {
        inputs.extend(words(&format!("-f f32le -ar {rate} -ac 1 -i pipe:0")));
    }
    if let Some(name) = &job.microphone {
        inputs.extend(["-f", "dshow", "-i"].map(str::to_string));
        inputs.push(format!("audio={name}"));
    }
    if job.pc && job.microphone.is_some() {
        inputs.extend(words("-filter_complex [1:a][2:a]amix=inputs=2:duration=first:normalize=0[a] -map 0:v -map [a]"));
    }
    let _ = std::fs::write(&job.log, "");
    // (The graphics cards' encoders first; one that is not there ends at once.)
    const ENCODERS: [&str; 4] = ["h264_nvenc -cq 23", "h264_amf -rc cqp -qp_i 23 -qp_p 25", "h264_qsv -global_quality 23", "libx264 -preset veryfast -crf 23"];
    let mut end = Err("no encoder".to_string());
    for encoder in ENCODERS {
        let log = std::fs::OpenOptions::new().append(true).create(true).open(&job.log).map_or_else(|_| Stdio::null(), Stdio::from);
        let mut command = Command::new(&ffmpeg);
        command.args(&inputs).stdin(Stdio::piped()).stderr(log);
        if !matches!(job.target, Target::Sound) {
            let size = job.most.map_or("crop=trunc(iw/2)*2:trunc(ih/2)*2".to_string(), |[w, h]| format!("scale='min({w},iw)':'min({h},ih)':force_original_aspect_ratio=decrease:force_divisible_by=2"));
            command.args(["-vf", size.as_str(), "-pix_fmt", "yuv420p", "-c:v"]).args(words(encoder)).args(["-g", "120"]);
        }
        command.args(words("-c:a aac -b:a 192k -shortest"));
        if to.is_some() { command.args(words(job.form)) } else { command.args(words("-movflags +frag_keyframe+empty_moov")).arg(&job.file).stdout(Stdio::null()) };
        let (mut writer, gone) = sent(&mut command, to)?;
        let mut pipe = writer.stdin.take().ok_or("no pipe")?;
        let (since, mut looked, mut written) = (Instant::now(), Instant::now(), 0);
        let _ = job.began.set(since);
        end = loop {
            std::thread::sleep(Duration::from_millis(30));
            if job.stopped() || gone.load(Ordering::Acquire) {
                break Ok(None);
            }
            if matches!(writer.try_wait(), Ok(Some(_))) {
                break Err(job.fault());
            }
            if job.full(&mut looked) {
                break Ok(Some("The drive is nearly full".to_string()));
            }
            if job.pc {
                let mut samples: Vec<f32> = heard.iter().flat_map(|(.., sound)| sound.try_iter()).flatten().collect();
                samples.resize(samples.len() + silence(written + samples.len(), since.elapsed(), rate), 0.);
                written += samples.len();
                let _ = pipe.write_all(&samples.iter().flat_map(|sample| sample.to_le_bytes()).collect::<Vec<u8>>());
            }
        };
        // (The end of its sound is the end of the film; without one it takes a "q".)
        if !job.pc {
            let _ = pipe.write_all(b"q\n");
        }
        drop(pipe);
        finish(&mut writer, Duration::from_secs(5));
        if end.is_ok() || since.elapsed() > Duration::from_secs(4) {
            break;
        }
    }
    end
}

#[cfg(not(any(windows, target_os = "linux")))]
fn record(_: &Job, ready: &mpsc::Sender<Result<(), String>>, _: Option<&std::net::TcpStream>) -> Result<Option<String>, String> {
    let _ = ready.send(Err("There is no screen to record here, Sir.".to_string()));
    Err("no screen here".to_string())
}

/// Waits until he has said that he records, so his own word is not the film's first.
fn his_word(job: &Job) {
    let (asked, mut quiet) = (Instant::now(), Instant::now());
    let mut spoken = false;
    // (The first sound is taken a third of a second later; in a call he says two sentences.)
    let pause = if crate::call_mode::in_call() { 500 } else { 150 };
    while job.aloud && asked.elapsed() < Duration::from_secs(5) && !job.stopped() {
        if crate::tts::output_level() > 0.01 {
            (spoken, quiet) = (true, Instant::now());
        }
        if quiet.elapsed() > Duration::from_millis(if spoken { pause } else { 1500 }) {
            return;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
}

/// Starts what writes a film; what it says goes `to` whoever watches, and whether nobody takes it any more.
pub(crate) fn sent(command: &mut Command, to: Option<&std::net::TcpStream>) -> Result<(Child, Arc<AtomicBool>), String> {
    let to = to.map(|to| to.try_clone()).transpose().map_err(|e| e.to_string())?;
    if to.is_some() {
        command.stdout(Stdio::piped());
    }
    let mut writer = child(command)?;
    let gone = Arc::new(AtomicBool::new(false));
    if let Some((mut film, mut to)) = writer.stdout.take().zip(to) {
        let gone = Arc::clone(&gone);
        std::thread::spawn(move || gone.store(std::io::copy(&mut film, &mut to).is_err(), Ordering::Release));
    }
    Ok((writer, gone))
}

/// A program of his that ends with him, however he ends.
fn child(command: &mut Command) -> Result<Child, String> {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::process::CommandExt;
        // SAFETY: only prctl, which is async-signal-safe, runs between fork and exec.
        unsafe {
            command.pre_exec(|| {
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
                Ok(())
            });
        }
    }
    crate::shell::hide_console_std(command);
    command.spawn().map_err(|e| format!("{} did not start: {e}", command.get_program().to_string_lossy()))
}

pub(crate) fn finish(child: &mut Child, within: Duration) {
    let asked = Instant::now();
    while asked.elapsed() < within {
        if !matches!(child.try_wait(), Ok(None)) {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// KWin's screen cast: the picture of a monitor or a window as a stream in PipeWire.
#[cfg(target_os = "linux")]
mod cast {
    use super::Target;
    use std::os::fd::AsRawFd;
    use std::time::{Duration, Instant};
    use wayland_client::protocol::{wl_output, wl_registry};
    use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle};
    use wayland_protocols_plasma::screencast::v1::client::zkde_screencast_stream_unstable_v1::{self, ZkdeScreencastStreamUnstableV1};
    use wayland_protocols_plasma::screencast::v1::client::zkde_screencast_unstable_v1::{self, ZkdeScreencastUnstableV1};

    #[derive(Default)]
    struct Seen {
        cast: Option<ZkdeScreencastUnstableV1>,
        outputs: Vec<(wl_output::WlOutput, String)>,
        node: Option<u32>,
        over: Option<String>,
    }

    impl Dispatch<wl_registry::WlRegistry, ()> for Seen {
        fn event(seen: &mut Self, registry: &wl_registry::WlRegistry, event: wl_registry::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
            let wl_registry::Event::Global { name, interface, version } = event else { return };
            match interface.as_str() {
                "zkde_screencast_unstable_v1" => seen.cast = Some(registry.bind(name, version.min(1), qh, ())),
                "wl_output" => seen.outputs.push((registry.bind(name, version.min(4), qh, ()), String::new())),
                _ => {}
            }
        }
    }

    impl Dispatch<wl_output::WlOutput, ()> for Seen {
        fn event(seen: &mut Self, output: &wl_output::WlOutput, event: wl_output::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
            if let wl_output::Event::Name { name } = event {
                if let Some(known) = seen.outputs.iter_mut().find(|(known, _)| known == output) {
                    known.1 = name;
                }
            }
        }
    }

    impl Dispatch<ZkdeScreencastUnstableV1, ()> for Seen {
        fn event(_: &mut Self, _: &ZkdeScreencastUnstableV1, _: zkde_screencast_unstable_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
    }

    impl Dispatch<ZkdeScreencastStreamUnstableV1, ()> for Seen {
        fn event(seen: &mut Self, _: &ZkdeScreencastStreamUnstableV1, event: zkde_screencast_stream_unstable_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
            match event {
                zkde_screencast_stream_unstable_v1::Event::Created { node } => seen.node = Some(node),
                zkde_screencast_stream_unstable_v1::Event::Failed { error } => seen.over = Some(error),
                zkde_screencast_stream_unstable_v1::Event::Closed => seen.over = Some("closed".to_string()),
                _ => {}
            }
        }
    }

    pub struct Cast {
        conn: Connection,
        queue: EventQueue<Seen>,
        seen: Seen,
        stream: ZkdeScreencastStreamUnstableV1,
        /// The stream's number in PipeWire.
        pub node: u32,
    }

    /// `pointer`: whether Sir's mouse pointer is in it.
    pub fn open(target: &Target, pointer: bool) -> Result<Cast, String> {
        const REFUSED: &str = "KDE does not show me the screen's picture here, Sir";
        let conn = Connection::connect_to_env().map_err(|_| REFUSED.to_string())?;
        let (mut seen, mut queue) = (Seen::default(), conn.new_event_queue());
        conn.display().get_registry(&queue.handle(), ());
        for _ in 0..2 {
            queue.roundtrip(&mut seen).map_err(|e| e.to_string())?;
        }
        let cast = seen.cast.clone().ok_or_else(|| format!("{REFUSED}."))?;
        // (KWin's numbers for "left out" and "in the picture".)
        let pointer = if pointer { 2 } else { 1 };
        let stream = match target {
            Target::Sound => return Err("nothing to see".to_string()),
            Target::Window(id, _) => cast.stream_window(id.clone(), pointer, &queue.handle(), ()),
            Target::Screen(monitor) => {
                let output = seen.outputs.iter().find(|(_, name)| *name == monitor.name).or(seen.outputs.first()).ok_or_else(|| format!("{REFUSED}."))?.0.clone();
                cast.stream_output(&output, pointer, &queue.handle(), ())
            }
        };
        let asked = Instant::now();
        while seen.node.is_none() && seen.over.is_none() && asked.elapsed() < Duration::from_secs(4) {
            wait(&conn, &mut queue, &mut seen, 100);
        }
        match (seen.node, seen.over.take()) {
            (Some(node), None) => Ok(Cast { conn, queue, seen, stream, node }),
            (_, why) => Err(format!("KDE gave me no picture of it, Sir{}.", why.map_or(String::new(), |why| format!(": {why}")))),
        }
    }

    /// Reads what KWin has sent, waiting for it for so many milliseconds at most.
    fn wait(conn: &Connection, queue: &mut EventQueue<Seen>, seen: &mut Seen, for_ms: i32) {
        let _ = conn.flush();
        if let Some(guard) = queue.prepare_read() {
            let mut there = libc::pollfd { fd: guard.connection_fd().as_raw_fd(), events: libc::POLLIN, revents: 0 };
            // SAFETY: one valid descriptor, held open by `guard`.
            if unsafe { libc::poll(&mut there, 1, for_ms) } > 0 {
                let _ = guard.read();
            }
        }
        if queue.dispatch_pending(seen).is_err() {
            seen.over = Some("the connection is gone".to_string());
        }
    }

    impl Cast {
        pub fn wait(&mut self, for_ms: i32) {
            wait(&self.conn, &mut self.queue, &mut self.seen, for_ms);
        }

        pub fn over(&self) -> bool {
            self.seen.over.is_some()
        }
    }

    impl Drop for Cast {
        fn drop(&mut self) {
            self.stream.close();
            let _ = self.conn.flush();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_recorded_is_named_in_plain_words() {
        let screen = json!({ "action": "start", "what": "screen" });
        for said in [
            "Record my screen", "Start recording", "Start recording my screen", "Start a recording", "Start a screen recording", "Record the screen", "Record this screen", "Record my desktop", "Record what's happening on my screen", "Make a screen recording", "Take a screen recording",
            "Make a video of my screen", "Film my screen", "Begin recording", "Start screen recording", "Screen record", "Record all my screens", "Nimm meinen Bildschirm auf", "Nimm den Bildschirm auf", "Starte eine Bildschirmaufnahme", "Starte die Aufnahme", "Bildschirm aufnehmen", "Film meinen Bildschirm", "Mach eine Bildschirmaufnahme",
        ] {
            assert_eq!(command(&crate::intents::normalize_phrase(said)), Some(screen.clone()), "{said}");
        }
        for (said, args) in [
            ("Record this window", json!({ "action": "start", "what": "window" })),
            ("Record the window in front", json!({ "action": "start", "what": "window" })),
            ("Nimm dieses Fenster auf", json!({ "action": "start", "what": "window" })),
            ("Record my gameplay", json!({ "action": "start", "what": "game" })),
            ("Record what I'm doing", json!({ "action": "start", "what": "screen" })),
            ("Record Discord", json!({ "action": "start", "what": "discord" })),
            ("Record my left monitor", json!({ "action": "start", "what": "left monitor" })),
            ("Record monitor 2", json!({ "action": "start", "what": "2 monitor" })),
            ("Nimm den linken Bildschirm auf", json!({ "action": "start", "what": "linken monitor" })),
            ("Record my screen with my microphone", json!({ "action": "start", "what": "screen", "microphone": true })),
            ("Record my screen and my voice", json!({ "action": "start", "what": "screen", "microphone": true })),
            ("Start recording with sound and my mic", json!({ "action": "start", "what": "screen", "microphone": true })),
            ("Record my screen without sound", json!({ "action": "start", "what": "screen", "sound": false })),
            ("Record my screen with my mic but without sound", json!({ "action": "start", "what": "screen", "microphone": true, "sound": false })),
            ("Nimm meinen Bildschirm mit meinem Mikrofon auf", json!({ "action": "start", "what": "screen", "microphone": true })),
            ("Record my screen until I say stop", json!({ "action": "start", "what": "screen" })),
            ("Stop recording", json!({ "action": "stop" })),
            ("Stop the recording", json!({ "action": "stop" })),
            ("Stop recording my screen", json!({ "action": "stop" })),
            ("End the screen recording", json!({ "action": "stop" })),
            ("Save the recording", json!({ "action": "stop" })),
            ("Stoppe die Aufnahme", json!({ "action": "stop" })),
            ("Beende die Bildschirmaufnahme", json!({ "action": "stop" })),
            ("Hör auf aufzunehmen", json!({ "action": "stop" })),
            ("Discard the recording", json!({ "action": "discard" })),
            ("Stop recording and delete it", json!({ "action": "discard" })),
            ("Verwirf die Aufnahme", json!({ "action": "discard" })),
            ("Delete the last recording", json!({ "action": "trash" })),
            ("Lösche die letzte Aufnahme", json!({ "action": "trash" })),
            ("Pause the recording", json!({ "action": "pause" })),
            ("Are you recording?", json!({ "action": "status" })),
            ("Is my screen being recorded?", json!({ "action": "status" })),
            ("Are you still recording my screen?", json!({ "action": "status" })),
            ("How long have you been recording?", json!({ "action": "status" })),
            ("Nimmst du noch auf?", json!({ "action": "status" })),
            ("Show me the recording", json!({ "action": "play" })),
            ("Play my last screen recording", json!({ "action": "play" })),
            ("Zeig mir die letzte Aufnahme", json!({ "action": "play" })),
            ("Where are my recordings?", json!({ "action": "folder" })),
            ("Open the recordings folder", json!({ "action": "folder" })),
            ("Wo sind meine Aufnahmen?", json!({ "action": "folder" })),
        ] {
            assert_eq!(command(&crate::intents::normalize_phrase(said)), Some(args), "{said}");
        }
        for other in [
            "Record a voice memo", "Record a memo", "Record that I ate lunch at noon", "What's the world record?", "Put on a record", "Record a video", "Record me", "Record the song", "Record the meeting", "Record a macro", "Record my voice", "What was the record?", "Break the record",
            "Record my expenses", "Record a new gesture", "Take a screenshot", "Clip that", "Save the last minute", "Capture my screen", "Show my screen", "Is my mic on?", "Start the video", "Play the video", "Stop", "Nimm das Telefon ab", "Nimm Milch auf die Liste", "Nimm eine Notiz auf", "Record weight 80", "Record this gesture",
        ] {
            assert_eq!(command(&crate::intents::normalize_phrase(other)), None, "{other}");
        }
    }

    #[test]
    fn a_time_in_the_middle_goes_behind() {
        for (said, turned, order, seconds) in [
            ("Record this window for two minutes with my microphone", "Record this window with my microphone for two minutes", "Record this window with my microphone", 120),
            ("Record my screen for ten minutes without sound.", "Record my screen without sound for ten minutes", "Record my screen without sound", 600),
            ("Nimm meinen Bildschirm für zwei Minuten mit meinem Mikrofon auf", "Nimm meinen Bildschirm mit meinem Mikrofon auf für zwei Minuten", "Nimm meinen Bildschirm mit meinem Mikrofon auf", 120),
        ] {
            assert_eq!(time_last(said).as_deref(), Some(turned), "{said}");
            let ends = crate::later::order(said).unwrap_or_default();
            assert_eq!((ends["action"].as_str(), ends["order"].as_str(), ends["for_s"].as_i64()), (Some("for"), Some(order), Some(seconds)), "{said}: {ends}");
        }
        for as_it_is in ["Record my screen with my microphone for two minutes", "Record my screen for two minutes", "Play a video for ten minutes"] {
            assert_eq!(time_last(as_it_is), None, "{as_it_is}");
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_way_of_picture_and_sound_fits_what_is_recorded() {
        let job = |target, pc, microphone: Option<&str>| Job { target, pc, aloud: false, microphone: microphone.map(str::to_string), file: PathBuf::new(), form: LIVE, log: PathBuf::new(), began: Arc::default(), most: None, stop: Arc::default() };
        let window = |pc, microphone| pipeline(7, &job(Target::Window("{id}".into(), [801, 601]), pc, microphone), "nvh264enc", true, false);
        let line = window(true, None);
        assert!(line.starts_with("pipewiresrc path=7 ") && line.contains("max-framerate=60/1 ! videoscale") && line.contains("width=800,height=600,"), "even sizes: {line}");
        assert!(line.ends_with("mpegtsmux name=m latency=8000000000 ! fdsink") && line.contains("stream.capture.sink=true") && !line.contains("audiomixer"), "{line}");
        let line = window(true, Some("54"));
        assert!(line.contains("audiomixer name=both ! opusenc") && line.matches("both. ").count() == 2 && line.contains("target-object=54 "), "{line}");
        let line = window(false, Some(""));
        assert!(line.contains("pipewiresrc do-timestamp=true ! audio") && !line.contains("capture.sink") && line.matches("! m. ").count() == 2, "the standard microphone alone: {line}");
        assert_eq!(window(false, None).matches("! m. ").count(), 1, "no sound at all");
        let screen = crate::monitors::Monitor { index: 1, name: "DP-1".into(), rect: [0, 0, 2560, 1440], work: [0, 0, 2560, 1440], primary: true };
        let screen = job(Target::Screen(screen), true, None);
        assert!(!pipeline(7, &screen, "x264enc", false, false).contains("videoscale"));
        let line = pipeline(7, &screen, "nvh264enc", true, true);
        assert!(line.contains("memory:DMABuf),max-framerate=60/1 ! glupload") && line.contains("format=NV12 ! nvh264enc ! h264parse") && !line.contains("always-copy"), "the picture stays on the card: {line}");
        // For the TV: no larger than its screen, and the sound alone without a picture.
        let screen = Job { most: Some(TV), ..screen };
        let line = pipeline(7, &screen, "nvh264enc", true, true);
        assert!(line.contains("glcolorscale ! video/x-raw(memory:GLMemory),width=1920,height=1080 ! glcolorconvert ! video/x-raw(memory:GLMemory),format=NV12 ! videorate ! video/x-raw(memory:GLMemory),framerate=60/1 ! nvh264enc"), "{line}");
        assert!(pipeline(7, &screen, "x264enc", false, false).contains("videoscale ! video/x-raw,width=1920,height=1080 ! videorate ! video/x-raw,framerate=30/1 ! x264enc"));
        let wide = Job { most: Some(TV), ..job(Target::Window("{id}".into(), [3440, 1441]), true, None) };
        assert!(pipeline(7, &wide, "x264enc", false, false).contains("add-borders=true ! video/x-raw,width=1920,height=804,"));
        let heard = Job { most: Some(TV), ..job(Target::Sound, true, None) };
        let line = pipeline(0, &heard, "nvh264enc", true, true);
        assert!(line.starts_with("fdsrc fd=0 ") && !line.contains("pipewiresrc") && !line.contains("nvh264enc") && line.matches("! m. ").count() == 1, "the programs themselves, not the headset's mix: {line}");
    }

    #[test]
    fn silence_fills_what_windows_does_not_hand_over() {
        assert_eq!(silence(0, Duration::from_millis(150), 48_000), 0, "a fifth of a second is on its way");
        assert_eq!(silence(0, Duration::from_millis(1_200), 48_000), 48_000);
        assert_eq!(silence(47_000, Duration::from_millis(1_200), 48_000), 1_000);
        assert_eq!(silence(60_000, Duration::from_millis(1_200), 48_000), 0, "more came than was due");
    }
}
