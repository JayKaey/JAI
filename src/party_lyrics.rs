//! Party lyrics (2026-12-15): the playing song's words over a whole monitor, in time with the
//! song, the way a lyric video shows them, in the colours of the song's cover (`party_colours`) and
//! in several styles in turn, or in the one Sir chose (`party_styles`). The "party lyrics"
//! protocol starts it; its step names the playlist he plays when nothing plays (`run`), in Sir's
//! words, changed in the protocol window like any step. "Move it to my third monitor" moves
//! it there (`to_monitor`). `gui_party` draws it.

use crate::config::ConfigStore;
use crate::party_styles::{self, Kind};
use crate::protocols::{Step, ORDER};
use crate::tools::ToolContext;
use crate::pattern::Regex;
use crate::crash_guard::lock;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

pub const TOOL: &str = "party_lyrics";
/// The protocol that starts it, one he comes with (`protocols::starter_protocols`).
pub const PROTOCOL: &str = "party lyrics";
/// Its window's title (what "move the party lyrics" finds it by, on KDE too).
pub const TITLE: &str = "Party lyrics \u{2014} J.A.I.";

static ON: AtomicBool = AtomicBool::new(false);
/// The monitor it stands on (1-based; 0: none yet, it opens on the one Sir works on).
static MONITOR: AtomicUsize = AtomicUsize::new(0);

/// Until when they stand on Sir's TV, drawn for it (`gui_party_tv`): with every picture a little longer.
static ON_TV: Mutex<Option<Instant>> = Mutex::new(None);

/// Whether they show: in a window here, or on the TV.
pub fn is_on() -> bool {
    here() || on_tv()
}

/// Whether their window stands on this PC.
pub fn here() -> bool {
    ON.load(Ordering::Acquire)
}

pub fn on_tv() -> bool {
    lock(&ON_TV).is_some_and(|until| Instant::now() < until)
}

/// They are to stand on the TV: whatever draws them there begins within this time.
pub fn to_tv() {
    *lock(&ON_TV) = Some(Instant::now() + Duration::from_secs(20));
}

/// They stand there still (false: Sir ended them).
pub fn still_on_tv() -> bool {
    let mut on = lock(&ON_TV);
    if on.is_some() {
        *on = Some(Instant::now() + Duration::from_secs(4));
    }
    on.is_some()
}

/// They leave the TV; with `here` they come up on this PC instead.
pub fn off_tv(here: bool) {
    let there = lock(&ON_TV).take().is_some();
    crate::tv_show::without_lyrics();
    if there && here {
        ON.store(true, Ordering::Release);
        crate::gui::refresh();
    }
}

/// Their window on this PC goes.
pub fn left_here() {
    ON.store(false, Ordering::Release);
    MONITOR.store(0, Ordering::Release);
    crate::gui::refresh();
}

/// The monitor it stands on, once it stands somewhere.
pub fn monitor() -> Option<usize> {
    Some(MONITOR.load(Ordering::Acquire)).filter(|m| *m > 0)
}

/// It stands on monitor `index` (1-based) from now on.
pub fn place(index: usize) {
    MONITOR.store(index, Ordering::Release);
}

/// For his next start (`goes_on`): they stand on this PC, and on which monitor.
pub fn stands() -> Option<Value> {
    here().then(|| json!(MONITOR.load(Ordering::Acquire)))
}

pub fn take_up(was: Value) {
    place(was.as_u64().unwrap_or(0) as usize);
    ON.store(true, Ordering::Release);
    crate::gui::refresh();
}

/// Ends it (his "stop", Escape, the window closed).
pub fn stop() {
    ON.store(false, Ordering::Release);
    MONITOR.store(0, Ordering::Release);
    off_tv(false);
}

const WORDS: &str = r"party[\s-]*(?:(?:lyrics?|songtexte?|liedtexte?)(?:[\s-]*(?:mode|modus|video))?|mode|modus)";
const NAME: &str = r"(?:(?:hey\s+)?(?:jai|jay|j\.a\.i\.?)[\s,]+)?(?:please\s+|bitte\s+)?";

// "Export me this song" always means the whole video. "Save this song" on its
// own still belongs to the player. A title or a question about a file stays one.
static EXPORT: LazyLock<Regex> = LazyLock::new(|| {
    let song = r"(?:(?:this|the (?:current|playing)) (?:song|track)(?:['’]?s)?|(?:dieses|das(?: aktuelle)?) lied|(?:diesen|den(?: aktuellen)?) (?:song|track))";
    let video = r"(?:(?:the |die |my |meine )?party[ -]*(?:lyrics?|songtexte?|liedtexte?)(?:[ -]*video)?)";
    Regex::new(&format!(
        r"(?i)^{NAME}(?:(?P<cancel>(?:cancel|stop|abort) (?:my |the )?(?:party lyrics |song |video )?export|(?:brich|stoppe?) (?:den )?(?:video[ -]?)?export(?: ab)?)|(?P<status>(?:how far (?:is|along is)|check|show|what['’]?s the status of) (?:the |my )?(?:party lyrics |song |video )?export|(?:video[ -]?)?export[ -]?status|wie weit ist (?:der )?export)|(?:export(?:ier(?:e)?)? (?:me |mir )?(?:{song}(?: {video})?|{video}(?: (?:of|for|to|von|für) {song})?)(?: (?:as|als) (?:a |an |ein )?(?:video|mp4))?|(?:save|speicher(?:e)?) (?:me |mir )?(?:{song} (?:as|als) (?:a |an |ein )?(?:video|mp4)|{video}(?: (?:as|als) (?:a |an |ein )?(?:video|mp4))?)))(?: please| bitte)?$"
    )).expect("valid party export order")
});

static START: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?i)^{NAME}(?:(?:start|show|open|play|begin|enable|engage|activate|(?:turn|switch|put)(?:\s+on)?|spiele?|starte|zeig(?:e)?(?:\s+mir)?|mach|aktivier(?:e)?|schalt(?:e)?)\s+(?:the\s+|my\s+|some\s+|die\s+|den\s+|das\s+)?)?{WORDS}(?:\s+(?:on|an|ein))?(?:[\s,;:-]+(?:and\s+|or\s+|else\s+|otherwise\s+|und\s+|sonst\s+)?(?:if|when|wenn|falls)\s+(?:no|nothing|keine?|nichts)\s+(?:music\s+|musik\s+)?(?:is\s+)?(?:playing|plays|on|l(?:ä|ae)uft|spielt)[\s,]+(?:then\s+|dann\s+)?(?:play|spiel(?:e)?)\s+(?:my\s+|the\s+|meine?\s+|die\s+)?(?P<list>.+?)(?:\s+play\s*liste?)?)?$"
    ))
    .expect("valid party lyrics regex")
});
static STOP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?i)^{NAME}(?:(?:stop|end|close|exit|quit|hide|deactivate|disable|disengage|turn\s+off|switch\s+off|beende|stopp(?:e)?|schlie(?:ß|ss)e?|deaktivier(?:e)?)\s+(?:the\s+|my\s+|die\s+|den\s+|das\s+)?{WORDS}|(?:(?:turn|switch|put|mach|schalt(?:e)?)\s+(?:the\s+|my\s+|die\s+|den\s+|das\s+)?)?{WORDS}\s+(?:off|aus|stop))$"
    ))
    .expect("valid party lyrics regex")
});

/// "The party lyrics are too late", "lyrics 200 ms earlier for every song".
static SHIFT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?i)^{NAME}(?:(?:make|move|shift|set|mach|schieb|stell)e?\s+)?(?:the\s+|my\s+|die\s+|den\s+|der\s+|das\s+)?(?:party[\s-]*)?(?:lyrics?|songtexte?|liedtexte?)\s+(?:(?:are|is|come|sind|ist|kommen|kommt)\s+)?(?:(?:by\s+|um\s+)?(?P<ms>\d{{1,4}})\s*(?:ms|milliseconds?|millisekunden?)\s+)?(?P<bit>(?:a\s+)?(?:(?:little\s+)?bit|little|touch)\s+|etwas\s+|ein\s+bisschen\s+)?(?P<how>lagging(?:\s+behind)?(?:\s+a\s+(?:bit|little))?|behind|delayed|(?:too\s+|zu\s+)?(?:late|spät|early|früh)|earlier|früher|later|später)(?P<all>\s+(?:for|in|on|bei|für)\s+(?:every|all|jede[mns]?|allen?)(?:\s+(?:the\s+)?(?:songs?|lied|liedern?))?)?$"
    ))
    .expect("valid lyrics shift regex")
});
static UNSHIFT: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"(?i)^{NAME}reset\s+(?:the\s+|my\s+)?(?:party[\s-]*)?lyrics?\s+(?:timing|shift|offset)(?P<all>\s+for\s+(?:every|all)(?:\s+songs?)?)?$")).expect("valid lyrics reset regex"));
static TIMING: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"(?i)^{NAME}(?:show|open|(?P<hide>hide|close))\s+(?:me\s+)?(?:the\s+)?(?:party[\s-]*)?lyrics?\s+timing$")).expect("valid lyrics timing regex"));

/// "Start party lyrics", "party lyrics off", and the protocol's own step: "show party lyrics, if
/// no music is playing play JaysRock" (the playlist as it was said, capitals and all).
pub fn command(said: &str) -> Option<Value> {
    let s = said.trim().trim_end_matches(['.', '!', '?']).trim();
    // ("Party mode" is the house party protocol's phrase, where he still has that one.)
    static MODE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\bparty[\s-]*(?:mode|modus)\b").expect("valid party mode regex"));
    if MODE.is_match(s) && crate::protocols::his_phrase("party mode").is_some() {
        return None;
    }
    if let Some(c) = EXPORT.captures(s) {
        return Some(json!({"action": if c.name("cancel").is_some() { "cancel_export" } else if c.name("status").is_some() { "export_status" } else { "export" }}));
    }
    if let Some(call) = shift(s).or_else(|| during_show(said, is_on())) {
        return Some(call);
    }
    if let Some(c) = UNSHIFT.captures(s) {
        return Some(json!({ "action": "reset_shift", "every_song": c.name("all").is_some() }));
    }
    if let Some(c) = TIMING.captures(s) {
        return Some(json!({ "action": if c.name("hide").is_some() { "hide_timing" } else { "show_timing" } }));
    }
    if STOP.is_match(s) {
        return Some(json!({ "action": "stop" }));
    }
    if let Some(chosen) = choice(s) {
        return Some(chosen);
    }
    static LETS: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"(?i)^{NAME}(?:(?:now\s+)?(?:it['’]?s|it is)\s+time\s+to\s+party|let['’]?s\s+party|lasst?\s+uns\s+party\s+machen|zeit\s+für\s+(?:eine\s+)?party)$")).expect("valid party time regex"));
    if LETS.is_match(s) {
        return Some(json!({ "action": "start" }));
    }
    let found = START.captures(s)?;
    Some(match found.name("list").map(|l| l.as_str().trim()).filter(|l| !l.is_empty()) {
        Some(list) => json!({ "action": "start", "playlist": list }),
        None => json!({ "action": "start" }),
    })
}

fn shift(s: &str) -> Option<Value> {
    let c = SHIFT.captures(s)?;
    let how = c["how"].to_lowercase();
    let ms: i64 = c.name("ms").and_then(|m| m.as_str().parse().ok()).unwrap_or(if c.name("bit").is_some() { 50 } else { 100 });
    // Words that come too late are wanted earlier.
    let earlier = how.starts_with("lagging") || ["late", "spät", "earlier", "früher", "behind", "delayed"].iter().any(|w| how.ends_with(w));
    Some(json!({ "action": "shift", "ms": if earlier { ms } else { -ms }, "every_song": c.name("all").is_some() }))
}

/// Only the show that's actually up supplies the missing noun. Match the whole
/// utterance so that a song title, a quote or a future plan stays one.
fn during_show(said: &str, showing: bool) -> Option<Value> {
    if !showing || said.contains(['"', '“', '”', '„', '?']) || said.trim_start().starts_with('\'') {
        return None;
    }
    let s = crate::intents::normalize_phrase(said);
    let s = s.strip_prefix("hey jay ").or_else(|| s.strip_prefix("jay ")).unwrap_or(&s);
    match s {
        "the party is over" | "party is over" | "partys over" | "the partys over" | "party over" | "the party is done" |
        "the party has ended" | "the party is finished" | "thats it for karaoke" | "karaoke is over" |
        "end the party" | "partys finished" | "thats enough karaoke" | "were done with karaoke" | "karaokes over" |
        "just the music" | "music only" | "leave just the music" | "hide the words" | "hide the lyrics" | "turn the lyrics off" |
        "i dont need the lyrics anymore" | "i dont need the lyrics any more" | "im done with the lyrics" |
        "die party ist vorbei" | "die party ist zu ende" | "party vorbei" | "die feier ist vorbei" | "die party ist aus" |
        "nur noch musik" | "weg mit dem text" | "blende die lyrics aus" => Some(json!({"action":"stop"})),
        "another style" | "next style" | "change the style" | "anderer stil" | "nächster stil" =>
            Some(json!({"action":"style","style":"next"})),
        "mix them up" | "keep changing styles" | "rotate the styles" | "go back to changing styles" | "wechsel die stile" =>
            Some(json!({"action":"style","style":"mix"})),
        "theyre out of sync" | "the words are out of sync" | "the timings off" | "das timing stimmt nicht" =>
            Some(json!({"action":"show_timing"})),
        "the words are ahead" | "theyre ahead of the song" => shift("lyrics too early"),
        "the words are behind" | "theyre behind the song" => shift("lyrics too late"),
        "more word effects" if said.to_lowercase().contains("no more word effects") => Some(json!({"action":"effects","effects":false})),
        "keine worteffekte mehr" | "worteffekte aus" | "schalte die worteffekte aus" => Some(json!({"action":"effects","effects":false})),
        "bring back the word effects" | "worteffekte wieder an" | "schalte die worteffekte wieder ein" => Some(json!({"action":"effects","effects":true})),
        _ if s.contains("word effects") || s.contains("word-effects") =>
            choice(&format!("lyrics {s}")).filter(|call| call["action"] == "effects"),
        _ => {
            if let Some(name) = ["switch to ", "change to ", "go to ", "go back to ", "use ", "try ", "wechsel zu ", "wechsel zum ", "wechsle zum ", "nimm "].into_iter().find_map(|p| s.strip_prefix(p)) {
                let name = name.strip_prefix("the ").or_else(|| name.strip_prefix("den ")).unwrap_or(name);
                let style = name.strip_suffix(" style").or_else(|| name.strip_suffix(" stil"))
                    .or_else(|| matches!(name, "highlighter" | "high lighter").then_some(name))?;
                let style = match style {
                    "next" | "another" | "a different" | "a new" | "nächsten" | "anderen" => "next",
                    _ => Kind::named(style)?.name(),
                };
                return Some(json!({"action":"style","style":style}));
            }
            let rest = ["theyre ", "they are ", "the words are ", "move them ", "shift them ", "make them ", "sie sind ", "die wörter sind ", "schieb sie "]
                .iter().find_map(|p| s.strip_prefix(p))?;
            shift(&format!("lyrics {rest}"))
        }
    }
}

/// "Party lyrics in the torque style", "next lyrics style", "party lyrics colours from the cover",
/// "party lyrics effects off": said in these words alone, with a style's name or a set of colours
/// among them.
fn choice(said: &str) -> Option<Value> {
    const SONG: &[&str] = &["lyric", "lyrics", "songtext", "songtexte", "songtexten", "liedtext", "liedtexte"];
    const STYLE: &[&str] = &["style", "styles", "look", "looks", "animation", "animations", "effect", "effects", "stil", "stile", "stilen", "animationen", "effekt", "effekte", "effekten"];
    const OFF: &[&str] = &["off", "without", "no", "disable", "deactivate", "stop", "hide", "remove", "aus", "ohne", "keine", "deaktivier", "deaktiviere"];
    const ON: &[&str] = &["on", "with", "enable", "activate", "an", "ein", "mit", "aktivier", "aktiviere"];
    const WORD: &[&str] = &["word", "words", "special", "back", "wort", "worte", "wörter", "wieder", "schalt", "schalte"];
    const COLOURS: &[&str] = &["colour", "colours", "color", "colors", "farbe", "farben"];
    const CHANGE: &[&str] = &["change", "switch", "next", "another", "different", "other", "new", "wechsle", "wechsel", "ändere", "ändre", "nächste", "nächster", "nächsten", "nächstes", "andere", "anderer", "anderen", "neue", "neuer", "neuen"];
    const SHOW: &[&str] = &["show", "start", "open", "play", "begin", "activate", "starte", "zeig", "zeige", "spiel", "spiele", "aktiviere"];
    const ALL: &[&str] = &["all", "every", "alle", "allen"];
    const MIX: &[&str] = &["mix", "mixed", "changing", "shuffle", "turn", "abwechselnd", "wechselnd", "wechselnden"];
    const SET: &[&str] = &["use", "set", "make", "put", "give", "let", "pick", "take", "mix", "shuffle", "nimm", "mach", "stell", "stelle"];
    const FILLER: &[&str] = &["hey", "jai", "jay", "please", "bitte", "party", "mode", "the", "a", "an", "my", "me", "in", "to", "into", "with", "for", "of", "from", "on", "as", "der", "die", "das", "den", "dem", "des", "im", "mit", "auf", "für", "von", "vom", "aus", "mir", "einen", "einem", "einer", "eine"];
    let said = said.to_lowercase();
    let words: Vec<&str> = said.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let has = |list: &[&str]| words.iter().any(|w| list.contains(w));
    if !has(SONG) {
        return None;
    }
    let own: Vec<usize> = (0..words.len()).filter(|i| [SONG, STYLE, COLOURS, CHANGE, SHOW, ALL, MIX, SET, FILLER].iter().all(|l| !l.contains(&words[*i]))).collect();
    // (What words do while they are sung, on or off; "next lyrics effect" is the next style.)
    if words.iter().any(|w| w.starts_with("effe") && STYLE.contains(w)) && (has(OFF) || has(ON)) && own.iter().all(|i| [OFF, ON, WORD].iter().any(|l| l.contains(&words[*i]))) {
        let shown = has(&["show", "start", "with", "without", "mit", "ohne", "zeig", "zeige", "starte"]);
        return Some(json!({ "action": if shown { "start" } else { "effects" }, "effects": !has(OFF) }));
    }
    let name = own.iter().map(|i| words[*i]).collect::<Vec<_>>().join(" ");
    // (A name alone counts where it is said as one: "in neon", not "clear the lyrics".)
    let as_one = own.first().is_some_and(|i| *i > 0 && ["in", "to", "as", "im", "auf"].contains(&words[i - 1]));
    // (Named without a verb, "party lyrics in silver type", they are shown in it, as by "party lyrics".)
    let action = |what: &str| if has(SHOW) || !has(SET) && !has(CHANGE) { "start" } else { what }.to_string();
    if has(COLOURS) || (as_one && party_styles::set_named(&name).is_some()) {
        let colours = match name.as_str() {
            "" if has(CHANGE) => "next",
            "cover" | "album" | "album cover" | "cover art" | "artwork" => "cover",
            set => choices(true).into_iter().find(|s| *s == set && !s.is_empty())?,
        };
        return Some(json!({ "action": action("colours"), "colours": colours }));
    }
    let style = match Kind::named(&name) {
        Some(kind) if as_one || has(STYLE) => kind.name(),
        None if name.is_empty() && has(STYLE) && has(ALL) => "all",
        None if name.is_empty() && has(STYLE) && has(MIX) => "mix",
        None if name == "glow" && (as_one || has(STYLE)) => "glow",
        None if name.is_empty() && has(STYLE) && has(CHANGE) => "next",
        _ => return None,
    };
    Some(json!({ "action": action("style"), "style": style }))
}

/// What Sir can choose: every style in turn, those made for the glow, or one; or a set of
/// colours. "" stands for the glow's styles and the others by turns, or for the colours of the
/// song's cover.
pub fn choices(colours: bool) -> Vec<&'static str> {
    let names: Vec<&str> = if colours { party_styles::SETS.iter().map(|s| s.0).collect() } else { [party_styles::EVERY, party_styles::GLOWING].into_iter().chain(Kind::all().map(Kind::name)).collect() };
    std::iter::once("").chain(names).collect()
}

/// When he last chose one.
static CHOSEN: Mutex<Option<Instant>> = Mutex::new(None);

/// Whether he chose one a moment ago.
pub fn just_chosen() -> bool {
    CHOSEN.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|at| at.elapsed() < Duration::from_secs(2))
}

/// Keeps the style, or the colours, Sir chose: a name, "next", or any other word for the
/// first choice. Says which it is now ("" as in `choices`).
pub fn choose(config: &ConfigStore, colours: bool, choice: &str) -> &'static str {
    let all = choices(colours);
    let mut now = "";
    config.update(|c| {
        let kept = if colours { &mut c.interface.party_colours } else { &mut c.interface.party_style };
        now = match choice {
            "next" => all[(all.iter().position(|n| n == kept).unwrap_or(0) + 1) % all.len()],
            "all" if !colours => party_styles::EVERY,
            "glow" if !colours => party_styles::GLOWING,
            name => all.iter().find(|n| n.eq_ignore_ascii_case(name)).copied().unwrap_or(""),
        };
        *kept = now.to_string();
    });
    *CHOSEN.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
    now
}

/// Whether words act out what they say from now on (None: the other way round than now).
pub fn set_effects(config: &ConfigStore, on: Option<bool>) {
    config.update(|c| c.interface.party_effects = on.unwrap_or(!c.interface.party_effects));
    *CHOSEN.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
}

/// The step in the protocol window's words, which `command` reads back.
pub fn words(args: &Value) -> String {
    let all = if args["every_song"] == true { " for every song" } else { "" };
    let look = match (args["style"].as_str(), args["colours"].as_str()) {
        (Some("all"), _) => " in all styles".into(),
        (Some("glow"), _) => " in the glow styles".into(),
        (Some("mix"), _) => " in changing styles".into(),
        (Some(style), _) => format!(" in the {style} style"),
        (_, Some("cover")) => " in the colours of the cover".into(),
        (_, Some(set)) => format!(" in {set} colours"),
        _ => args["effects"].as_bool().map_or("", |on| if on { " with effects" } else { " without effects" }).into(),
    };
    match (args["action"].as_str(), args["playlist"].as_str().map(str::trim).filter(|p| !p.is_empty())) {
        (Some("stop"), _) => "Stop the party lyrics".into(),
        (Some("export"), _) => "Export this song's party lyrics".into(),
        (Some("cancel_export"), _) => "Cancel the party lyrics export".into(),
        (Some("export_status"), _) => "How far is the party lyrics export".into(),
        (Some("shift"), _) => {
            let ms = args["ms"].as_i64().unwrap_or(100);
            format!("Party lyrics {} ms {}{all}", ms.abs(), if ms < 0 { "later" } else { "earlier" })
        }
        (Some("reset_shift"), _) => format!("Reset the party lyrics timing{all}"),
        (Some("show_timing"), _) => "Show the party lyrics timing".into(),
        (Some("hide_timing"), _) => "Hide the party lyrics timing".into(),
        (Some("effects"), _) => format!("Party lyrics effects {}", if args["effects"] == false { "off" } else { "on" }),
        (Some("style"), _) if args["style"] == "next" => "Next party lyrics style".into(),
        (Some("colours"), _) if args["colours"] == "next" => "Next party lyrics colours".into(),
        (Some("style" | "colours"), _) => format!("Put the party lyrics{look}"),
        (_, Some(list)) => format!("Show party lyrics, if no music is playing play {list}"),
        _ => format!("Show party lyrics{look}"),
    }
}

/// Whether Sir means the party lyrics by a window's name ("the party lyrics", "the lyrics").
pub fn named(name: &str) -> bool {
    let n = name.to_lowercase();
    ["party", "lyric", "songtext", "liedtext"].iter().any(|w| n.contains(w))
}

/// The playlist a protocol's steps name for it (his own words or the built-in step).
fn playlist_in(steps: &[Step]) -> Option<String> {
    steps.iter().find_map(|step| {
        let args = match step.tool.as_str() {
            ORDER => command(step.args["order"].as_str()?)?,
            TOOL => step.args.clone(),
            _ => return None,
        };
        args["playlist"].as_str().map(str::to_string)
    })
}

static TIMING_SHOWN: AtomicBool = AtomicBool::new(false);

/// Whether the words' timing stands in the corner.
pub fn timing_shown() -> bool {
    TIMING_SHOWN.load(Ordering::Acquire)
}

pub fn show_timing(on: bool) {
    TIMING_SHOWN.store(on, Ordering::Release);
}

/// A shift in words: "50 ms earlier".
pub fn shift_in_words(ms: i32) -> String {
    match ms {
        0 => "as timed".into(),
        _ => format!("{} ms {}", ms.abs(), if ms > 0 { "earlier" } else { "later" }),
    }
}

/// The orders about the words' timing; None for every other order.
fn set_timing(args: &Value) -> Option<Result<String, String>> {
    use crate::kit::say;
    let every_song = args["every_song"] == true;
    let moved = match args["action"].as_str()? {
        "shift" => crate::music_lyrics::shift(Some(args["ms"].as_i64().unwrap_or(100).clamp(-10_000, 10_000) as i32), every_song),
        "reset_shift" => crate::music_lyrics::shift(None, every_song),
        shown @ ("show_timing" | "hide_timing") => {
            show_timing(shown == "show_timing");
            return Some(Ok(say(if shown == "show_timing" { "The lyrics' timing is on the screen." } else { "The lyrics' timing is hidden." }, "Very good, Sir.")));
        }
        _ => return None,
    };
    Some(moved.map(|s| {
        let (ms, songs) = if every_song { (s.all, "every song") } else { (s.song, "this song") };
        say(format!("The words of {songs} come {} now.", shift_in_words(ms)), format!("{}, Sir.", shift_in_words(ms)))
    }))
}

pub async fn run(ctx: &ToolContext, args: &Value) -> Result<String, String> {
    use crate::kit::say;
    if crate::live_self_tester::dry() {
        return Ok(say("Party lyrics.", "Party lyrics, Sir."));
    }
    if let Some(action @ ("export" | "cancel_export" | "export_status")) = args["action"].as_str() {
        #[cfg(any(windows, target_os = "linux"))]
        return crate::party_export::order(ctx, action).await;
        #[cfg(not(any(windows, target_os = "linux")))]
        return Err(format!("Please ask the PC for the {}.", action.replace('_', " ")));
    }
    if let Some(answer) = set_timing(args) {
        return answer;
    }
    if args["action"] == "stop" {
        let was = is_on();
        stop();
        crate::gui::refresh();
        return Ok(if was { say("Party lyrics off.", "Party's over, Sir.") } else { say("The party lyrics were not on.", "They were not on, Sir.") });
    }
    if let Some(on) = args["effects"].as_bool() {
        set_effects(&ctx.config, Some(on));
        if args["action"] == "effects" || is_on() {
            crate::gui::refresh();
            let now = if on { "on" } else { "off" };
            return Ok(say(format!("The party lyrics' word effects are {now}."), format!("Word effects {now}, Sir.")));
        }
    }
    for (what, colours) in [("style", false), ("colours", true)] {
        let only = args["action"] == what;
        let Some(choice) = args[what].as_str().or(only.then_some("next")) else { continue };
        let now = match (choose(&ctx.config, colours, choice), colours) {
            ("", false) => "Changing styles and each song's own effects",
            (party_styles::EVERY, _) => "Every style in turn",
            (party_styles::GLOWING, _) => "The six glow styles in turn",
            ("", true) => "The cover's colours",
            (name, _) => name,
        };
        if only || is_on() {
            crate::gui::refresh();
            return Ok(say(format!("The party lyrics' {what}: {now}{}.", if is_on() { "" } else { ", once they are on" }), format!("{now}, Sir.")));
        }
    }
    // (For the TV no window of theirs is needed here: `tv_show`.)
    let tv = args["tv"] == true;
    if tv {
        to_tv();
    } else {
        ON.store(true, Ordering::Release);
        crate::gui::refresh();
    }
    let up = if tv { "The party lyrics are on the TV" } else { "Party lyrics on" };
    let said = if tv { "The party lyrics are on the TV, Sir" } else { "Party lyrics, Sir" };
    // (Said without a playlist, "show party lyrics" takes the one his protocol names.)
    let playlist = args["playlist"].as_str().map(str::to_string).or_else(|| ctx.protocols.get(PROTOCOL).and_then(|p| playlist_in(&p.steps))).filter(|p| !p.trim().is_empty());
    let Some(list) = playlist else { return Ok(say(format!("{up}."), format!("{said}."))) };
    let playing = tokio::time::timeout(Duration::from_secs(2), crate::music::now_playing()).await.ok().flatten().is_some_and(|n| n.playing);
    if playing {
        return Ok(say(format!("{up}."), format!("{said}.")));
    }
    let played = Box::pin(ctx.execute("control_music", &json!({ "action": "play", "playlist_name": list }))).await;
    // (The player's window comes up over them as the music starts: they come back in front, at
    // once and again when a slow player has opened, without taking the keyboard.)
    if played.success && !tv {
        tokio::spawn(async {
            for wait in [0, 3] {
                tokio::time::sleep(Duration::from_secs(wait)).await;
                crate::own_windows::to_front(TITLE);
            }
        });
    }
    Ok(if played.success {
        say(format!("{up}, with {list}."), format!("{said}, with {list}."))
    } else {
        say(format!("{up}, but {list} would not play: {}", played.output), format!("{said}, but the playlist would not play."))
    })
}

/// "Move the party lyrics to my third monitor": the whole of that monitor from then on.
pub fn to_monitor(target: &Value) -> Result<String, String> {
    let monitors = crate::monitors::recent();
    let current = monitor().or_else(|| crate::own_windows::find(TITLE).and_then(|w| crate::monitors::monitor_at(&monitors, (w.rect[0] + w.rect[2]) / 2, (w.rect[1] + w.rect[3]) / 2)));
    let index = crate::monitors::resolve(target, current, &monitors).ok_or_else(|| crate::monitors::only(monitors.len()))?;
    place(index);
    // (From the TV they come back to this PC; those here as well move alone.)
    if !here() {
        off_tv(true);
    }
    crate::gui::refresh();
    Ok(format!("The party lyrics fill Monitor {index} now.\nSpoken: On monitor {index}, Sir."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_the_tv_they_need_no_window_here() {
        stop();
        assert!(!is_on() && !still_on_tv());
        to_tv();
        assert!(is_on() && on_tv() && !here() && still_on_tv());
        // "Move them to my main monitor", or back: off the TV, in their window.
        off_tv(true);
        assert!(here() && !on_tv() && !still_on_tv());
        // Moved to the TV they leave the PC.
        to_tv();
        left_here();
        assert!(!here() && is_on());
        stop();
        assert!(!is_on() && !still_on_tv());
        // What was not there does not come up here.
        off_tv(true);
        assert!(!here());
    }

    #[test]
    fn party_lyrics_are_asked_for_in_his_words() {
        for said in [
            "Party lyrics.", "start party lyrics", "Jay, show the party lyrics", "party lyrics mode on", "turn on party lyrics", "starte den Party Songtext", "zeig mir die Party-Lyrics",
            // (Sir's own words, 2026-12-15, and their kin.)
            "activate party lyrics mode", "Jay activate party lyrics mode.", "Activate party lyrics", "enable the party lyrics", "turn the party lyrics on", "switch party lyrics mode on", "aktiviere den Party-Songtext-Modus", "schalte die Party-Songtexte ein",
        ] {
            assert_eq!(command(said), Some(json!({ "action": "start" })), "{said}");
        }
        for said in [
            "stop the party lyrics", "Party lyrics off.", "close party lyrics", "end party lyrics mode", "beende den party songtext", "party songtext aus",
            "deactivate party lyrics mode", "Jay, disable the party lyrics", "turn the party lyrics off", "turn off party lyrics mode", "deaktiviere die Party-Songtexte", "mach die Party-Lyrics aus", "schalte die Party-Songtexte aus",
        ] {
            assert_eq!(command(said), Some(json!({ "action": "stop" })), "{said}");
        }
        for (said, list) in [
            ("Show party lyrics, if no music is playing play JaysRock", "JaysRock"),
            ("party lyrics and if nothing is playing play my Party Hits playlist", "Party Hits"),
            ("start party lyrics, when no music plays, then play Summer 2026.", "Summer 2026"),
            ("Party Lyrics, wenn keine Musik läuft spiel meine Partyhits", "Partyhits"),
        ] {
            assert_eq!(command(said), Some(json!({ "action": "start", "playlist": list })), "{said}");
        }
        for said in ["show the lyrics", "house party mode", "party time", "play party music", "what are the lyrics of this party song", "lyrics on", "when is it time to party"] {
            assert_eq!(command(said), None, "{said}");
        }
        // (His words of 2026-12-15 to 2026-12-22, which the model took for a new protocol.)
        assert_eq!(command("It's time to party!"), Some(json!({ "action": "start" })));
        assert!(START.is_match("activate party mode") && STOP.is_match("turn party mode off") && !START.is_match("activate house party mode"));
    }

    #[test]
    fn the_party_is_over_only_while_the_lyrics_are_up() {
        for said in ["The party is over.", "Hey Jay, the party’s over!", "Party over", "Just the music now", "Die Feier ist vorbei.", "JAI, die Party ist zu Ende!"] {
            assert_eq!(during_show(said, true), Some(json!({"action":"stop"})), "{said}");
            assert_eq!(during_show(said, false), None, "{said}");
        }
        for said in ["play The Party Is Over", "The party isn't over", "Don't end the party", "Is the party over?", "The party is over?", "When the party is over", "The party is over tomorrow", "Is it true the party is over", "“the party is over”", "they are going to be late", "change the song"] {
            assert_eq!(during_show(said, true), None, "{said}");
        }
        for (said, ms) in [("They're too early.", -100), ("The words are behind", 100), ("Move them 250 ms earlier.", 250), ("Sie sind zu spät", 100)] {
            assert_eq!(during_show(said, true), Some(json!({"action":"shift","ms":ms,"every_song":false})), "{said}");
            assert_eq!(during_show(said, false), None);
        }
        assert_eq!(during_show("Next style", true).unwrap()["style"], "next");
        assert_eq!(during_show("Switch to the Highlighter style.", true).unwrap()["style"], "Highlighter");
        assert_eq!(during_show("Use Highlighter", false), None);
        assert_eq!(during_show("Switch to Minecraft", true), None);
        assert_eq!(during_show("No more word effects", true).map(|a|a["effects"].clone()), Some(json!(false)));
        assert_eq!(during_show("Rotate the styles", true).unwrap()["style"], "mix");
        assert_eq!(during_show("They're out of sync", true).unwrap()["action"], "show_timing");
    }

    #[test]
    fn a_style_or_word_effect_change_belongs_to_the_active_lyrics() {
        for (said, args) in [
            ("Hey Jay, switch to the next style.", json!({"action":"style","style":"next"})),
            ("Change to a different style", json!({"action":"style","style":"next"})),
            ("Try a different style", json!({"action":"style","style":"next"})),
            ("Wechsle bitte zum nächsten Stil", json!({"action":"style","style":"next"})),
            ("Try the high lighter style", json!({"action":"style","style":"Highlighter"})),
            ("Turn the word effects back on.", json!({"action":"effects","effects":true})),
            ("Switch on word effects", json!({"action":"effects","effects":true})),
            ("Turn off the word effects", json!({"action":"effects","effects":false})),
            ("Word effects off", json!({"action":"effects","effects":false})),
            ("Schalte die Worteffekte wieder ein", json!({"action":"effects","effects":true})),
        ] {
            assert_eq!(during_show(said, true), Some(args), "{said}");
            assert_eq!(during_show(said, false), None, "{said}");
        }
        for said in ["Switch to Minecraft", "Switch to the next song", "Don't switch to the next style", "Are the word effects on?", "Play Word Effects", "Don't turn the word effects off"] {
            assert_eq!(during_show(said, true), None, "{said}");
        }
        assert_eq!(command("Turn the party lyrics word effects back on"), Some(json!({"action":"effects","effects":true})));
    }

    #[test]
    fn party_export_orders_are_specific_and_round_trip() {
        for (said, action) in [
            ("Export me this songs party lyrics", "export"),
            ("Jay, export me this song.", "export"),
            ("Export this song’s party-lyrics video please", "export"),
            ("Export the party lyrics for the current track", "export"),
            ("Save this song as an MP4", "export"),
            ("Exportiere mir dieses Lied", "export"),
            ("Speichere mir die Party-Songtexte als Video", "export"),
            ("How far is the export?", "export_status"),
            ("Check my party lyrics export", "export_status"),
            ("Wie weit ist der Export?", "export_status"),
            ("Stop the video export", "cancel_export"),
            ("Brich den Export ab", "cancel_export"),
        ] {
            let (tool, args) = crate::phrasings::route(&crate::wake::canon(said)).unwrap_or_default();
            assert_eq!((tool.as_str(), args["action"].as_str()), (TOOL, Some(action)), "{said}: {args}");
            assert_eq!(command(&words(&args)), Some(args), "{said}");
        }
        for said in ["save this song", "play export this song", "how do I export this song", "export this song to the car", "don't export this song", "export this playlist", "export the video from Downloads"] {
            assert!(command(said).is_none(), "{said}");
        }
    }

    /// What he says reaches them on the fast path, before the music takes "play …" for a song.
    #[test]
    fn his_orders_reach_the_party_lyrics() {
        for (said, action) in [
            ("show party lyrics", "start"), ("Stop the party lyrics.", "stop"), ("Show party lyrics, if no music is playing play JaysRock", "start"), ("turn on party lyrics", "start"), ("party lyrics off", "stop"),
            // (On 3.23.1 "activate party lyrics" took the protocol "party mode", by its likeness.)
            ("The party lyrics are too late.", "shift"), ("the lyrics are late", "shift"), ("the lyrics are lagging behind", "shift"), ("the lyrics are lagging a bit", "shift"), ("die Songtexte sind zu früh", "shift"), ("make the lyrics a bit earlier", "shift"), ("party lyrics 200 ms later for every song", "shift"), ("der Songtext ist zu spät", "shift"), ("reset the lyrics timing", "reset_shift"), ("show the party lyrics timing", "show_timing"),
            ("Party lyrics in the torque style", "start"), ("next lyrics style", "style"), ("Jay, change the party lyrics style.", "style"), ("party lyrics in all styles", "start"), ("set the party lyrics style to warp", "style"), ("party lyrics colours from the cover", "start"), ("next party lyrics colours", "colours"), ("show the party lyrics in the warp style", "start"), ("Party Lyrics im Stil Fisheye", "start"),
            ("Jay activate party lyrics mode.", "start"), ("activate party lyrics", "start"), ("Jay, deactivate party lyrics mode", "stop"), ("turn the party lyrics off", "stop"),
            ("party lyrics in the neon sign style", "start"), ("Jay, turn off the party lyrics effects.", "effects"), ("party lyrics effects on", "effects"), ("party lyrics without effects", "start"), ("Party-Songtexte ohne Effekte", "start"),
        ] {
            let (tool, args) = crate::phrasings::route(&crate::wake::canon(said)).unwrap_or_default();
            assert_eq!((tool.as_str(), args["action"].as_str()), (TOOL, Some(action)), "{said}: {args}");
        }
        for said in ["Move the party lyrics to my 3rd monitor", "move it to my third monitor", "move the lyrics to monitor 3"] {
            let (tool, args) = crate::phrasings::route(said).unwrap_or_default();
            assert_eq!(tool, "move_window_to_monitor", "{said}: {args}");
            assert!(args.to_string().contains('3'), "{said}: {args}");
        }
    }

    /// The protocol window shows the step in words; changed there, it is read back as the same call.
    #[test]
    fn the_step_reads_back_as_it_is_shown() {
        for args in [json!({ "action": "start", "playlist": "JaysRock" }), json!({ "action": "start" }), json!({ "action": "stop" }), json!({ "action": "start", "style": "Ship" }), json!({ "action": "start", "style": "all" }), json!({ "action": "start", "style": "glow" }), json!({ "action": "start", "style": "mix" }), json!({ "action": "start", "effects": true }), json!({ "action": "start", "effects": false }), json!({ "action": "effects", "effects": true }), json!({ "action": "effects", "effects": false }), json!({ "action": "start", "colours": "neon" }), json!({ "action": "start", "colours": "cover" }), json!({ "action": "style", "style": "next" }), json!({ "action": "style", "style": "all" }), json!({ "action": "style", "style": "Fisheye Visual" }), json!({ "action": "colours", "colours": "next" }), json!({ "action": "colours", "colours": "cover" }), json!({ "action": "colours", "colours": "neon" })] {
            assert_eq!(command(&words(&args)), Some(args.clone()), "{}", words(&args));
        }
        let steps = [Step { tool: "open_application".into(), args: json!({"app_name": "spotify"}) }, Step { tool: ORDER.into(), args: json!({"order": "show party lyrics, if no music is playing play Party Hits"}) }];
        assert_eq!(playlist_in(&steps).as_deref(), Some("Party Hits"));
        assert_eq!(playlist_in(&[Step { tool: TOOL.into(), args: json!({"action": "start", "playlist": "JaysRock"}) }]).as_deref(), Some("JaysRock"));
        assert_eq!(playlist_in(&steps[..1]), None);
        assert!(named("the party lyrics") && named("Lyrics") && !named("the console"));
    }

    /// A style or colours by name, in either language and as Whisper hears them; what only
    /// sounds like one is left to the others.
    #[test]
    fn a_style_is_asked_for_by_its_name() {
        for (said, what, choice) in [
            ("party lyrics in the Torque style", "style", "Torque"), ("set the party lyrics style to warp", "style", "Warp"), ("party lyrics in fish eye", "style", "Fisheye"), ("lyrics style real", "style", "Reel"), ("use the fisheye visual style for the party lyrics", "style", "Fisheye Visual"),
            ("next party lyrics style", "style", "next"), ("change the lyrics style", "style", "next"), ("another look for the party lyrics", "style", "next"), ("Nächster Songtext-Stil", "style", "next"), ("mix the party lyrics styles", "style", "mix"), ("party lyrics in changing styles", "style", "mix"), ("next lyrics effect", "style", "next"), ("party lyrics with the warp effect", "style", "Warp"), ("party lyrics in neon signs", "style", "Neon Sign"), ("party lyrics in all styles", "style", "all"),
            ("party lyrics in neon", "colours", "neon"), ("set the party lyrics colours to ember", "colours", "ember"), ("next party lyrics colors", "colours", "next"), ("party lyrics in the colours of the album cover", "colours", "cover"), ("Party-Songtexte in den Farben vom Cover", "colours", "cover"),
        ] {
            let args = command(said).unwrap_or_default();
            assert_eq!(args[what].as_str(), Some(choice), "{said}: {args}");
        }
        for kind in Kind::all() {
            let said = format!("party lyrics in the {} style", kind.name());
            assert_eq!(command(&said).map(|a| a["style"].clone()), Some(json!(kind.name())), "{said}");
        }
        assert_eq!(command("party lyrics in the glow styles").map(|a| a["style"].clone()), Some(json!("glow")));
        assert_eq!(command("show the party lyrics in the ship style"), Some(json!({ "action": "start", "style": "Ship" })));
        for said in ["clear the lyrics", "show the real lyrics", "lyrics for real", "change the style", "what style are the lyrics in", "next song", "the lyrics are visual", "party lyrics in purple", "change the lyrics"] {
            assert_eq!(command(said), None, "{said}");
        }
        let config = ConfigStore::new(crate::config::JaiConfig::default());
        let seen: Vec<&str> = (0..choices(false).len()).map(|_| choose(&config, false, "next")).collect();
        assert_eq!((seen[0], seen[1], seen[2], seen.last()), (party_styles::EVERY, party_styles::GLOWING, "Reel", Some(&"")), "each once, then by turns again: {seen:?}");
        assert_eq!((choose(&config, true, "NEON"), choose(&config, true, "cover")), ("neon", ""));
        assert_eq!((choose(&config, false, "all"), choose(&config, false, "glow"), choose(&config, false, "mix")), (party_styles::EVERY, party_styles::GLOWING, ""));
        assert_eq!((choose(&config, false, "warp"), config.read(|c| c.interface.party_style.clone())), ("Warp", "Warp".to_string()));
        let effects = |on| { set_effects(&config, on); config.read(|c| c.interface.party_effects) };
        assert_eq!([effects(None), effects(None), effects(Some(false)), effects(Some(true))], [false, true, false, true]);
    }
}
