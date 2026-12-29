//! "Stop" in its sizes (2026-12-19). What J.A.I. himself does (his voice, the party lyrics, his
//! rain and beeps, a memo, a ringing alarm, the Workshop's job) ends on "stop what you're doing";
//! that and every player besides on "stop everything". A bare "stop", "that's enough" or "it's
//! time to stop" is read off what is going on (`decide`): what he started a moment ago first,
//! else whatever of his runs, the music only where nothing of his does. "Shut up" is his voice, or,
//! when he was not speaking, the music he put on himself: what Sir started plays on (2026-12-24).
//! His voice itself is cut by the dispatcher before any of this (`TtsController::stop`), and the
//! turn he was busy with is cancelled there too.

use crate::pattern::{re, Regex};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

pub const TOOL: &str = "stop_activity";

/// What a stop ends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scope {
    /// Read off what is going on.
    Auto,
    /// His own doings only: the players play on.
    Jai,
    /// The players only.
    Media,
    /// Both.
    Everything,
    /// His voice; when he was not speaking, the music he put on.
    Speech,
}

impl Scope {
    pub fn of(args: &Value) -> Scope {
        match args["scope"].as_str().unwrap_or("auto") {
            "jai" | "yourself" | "own" => Scope::Jai,
            "media" | "music" => Scope::Media,
            "everything" | "all" => Scope::Everything,
            "speech" | "voice" => Scope::Speech,
            _ => Scope::Auto,
        }
    }
}

/// Who started what a stop may mean.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Side {
    Jai,
    Media,
}

/// What a stop could end, as it stands.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Going {
    /// He was speaking when the stop was said.
    pub speaking: bool,
    /// His own things that run ("the party lyrics", "the rain").
    pub his: Vec<&'static str>,
    /// The player that plays ("Spotify").
    pub media: Option<String>,
    /// It plays because he put it on.
    pub his_music: bool,
    /// What he started a moment ago, while it still runs.
    pub fresh: Option<Side>,
}

/// How long something he started counts as what "stop" means.
const FRESH: Duration = Duration::from_secs(12);
/// How long the dispatcher's word on his voice holds for the turn it began.
const HEARD: Duration = Duration::from_secs(5);

/// How long a player may take to begin what he put on.
const LOADING: Duration = Duration::from_secs(20);

/// What he last started, and when.
static STARTED: Mutex<Option<(Side, Instant)>> = Mutex::new(None);
/// The music he put on: when, and the player it was first seen in.
type Music = Option<(Instant, Option<String>)>;
static HIS_MUSIC: Mutex<Music> = Mutex::new(None);
/// Whether he was speaking when the newest turn began, and when it began.
static SPEAKING: Mutex<Option<(bool, Instant)>> = Mutex::new(None);
/// The dispatcher's count of turns: one stop to a turn, whichever roads its words take.
static TURN: AtomicU64 = AtomicU64::new(0);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The dispatcher, as a turn begins: whether his voice was sounding (it is cut right after).
pub fn turn_began(speaking: bool) {
    TURN.fetch_add(1, Ordering::Relaxed);
    *lock(&SPEAKING) = Some((speaking, Instant::now()));
}

/// A call that went through (`ToolContext::execute`): what it started, if anything; any other
/// change makes the last start old news.
pub fn note(tool: &str, args: &Value) {
    if tool != TOOL {
        let side = side_of(tool, args);
        *lock(&STARTED) = side.map(|side| (side, Instant::now()));
        if side == Some(Side::Media) && puts_on(args) {
            *lock(&HIS_MUSIC) = Some((Instant::now(), None));
            // (Which player it is has to be known before Sir puts something on himself.)
            if !crate::platform::hands_off() {
                tokio::spawn(async {
                    while matches!(*lock(&HIS_MUSIC), Some((at, None)) if at.elapsed() < LOADING) {
                        tokio::time::sleep(Duration::from_secs(2)).await;
                        crate::music::now_playing().await;
                    }
                });
            }
        } else if matches!(tool, crate::youtube::TOOL | "control_music") && args["action"].as_str().is_some_and(|action| action.starts_with("pause") || action.starts_with("stop")) {
            paused();
        }
    }
}

/// The players were paused at a word of Sir's: whoever plays them again, it was not him.
pub fn paused() {
    *lock(&HIS_MUSIC) = None;
}

/// Whether a call that starts something playing puts the music on: the next song is still the
/// music he or Sir put on.
fn puts_on(args: &Value) -> bool {
    !matches!(args["action"].as_str(), Some("next" | "previous" | "next_track" | "previous_track" | "prev_track"))
}

/// What plays now, told by whoever looked.
pub fn saw(app: Option<&str>) {
    seen(&mut lock(&HIS_MUSIC), app);
}

/// His music is his until it ends or another player plays.
fn seen(his: &mut Music, app: Option<&str>) {
    match (his.as_mut(), app) {
        (Some((at, player @ None)), Some(app)) if at.elapsed() < LOADING => *player = Some(app.to_string()),
        (Some((_, player)), Some(app)) if player.as_deref() == Some(app) => {}
        (Some((at, None)), None) if at.elapsed() < LOADING => {}
        _ => *his = None,
    }
}

/// What a call starts that a stop may mean.
fn side_of(tool: &str, args: &Value) -> Option<Side> {
    let action = args["action"].as_str().unwrap_or("");
    match tool {
        crate::youtube::TOOL => matches!(action, "play" | "resume" | "next" | "previous" | "another").then_some(Side::Media),
        crate::party_lyrics::TOOL => (action != "stop" && args.get("effects").is_none()).then_some(Side::Jai),
        crate::focus_sounds::TOOL | crate::tones::TOOL | crate::voice_memos::TOOL => matches!(action, "play" | "start" | "morse" | "metronome" | "rounds" | "").then_some(Side::Jai),
        "control_music" => matches!(action, "play" | "start" | "shuffle" | "play_from_playlist" | "play_playlist" | "play_song" | "play_track" | "play_artist" | "play_album" | "pick_music" | "resume" | "next_track" | "previous_track" | "welcome_home").then_some(Side::Media),
        "media_and_volume_control" => matches!(action, "play_pause" | "next_track" | "prev_track").then_some(Side::Media),
        _ => None,
    }
}

/// What a stop with `scope` ends, given what is `going` on.
pub fn decide(scope: Scope, going: &Going) -> Scope {
    let his = going.speaking || !going.his.is_empty();
    match scope {
        // What he just started, while it still runs, is what "stop" means first.
        Scope::Auto => match going.fresh {
            Some(Side::Jai) if !going.his.is_empty() => Scope::Jai,
            Some(Side::Media) if going.media.is_some() => Scope::Media,
            // (Else whatever of his runs, and the music plays on: a second stop is the music's.)
            _ if !his && going.media.is_some() => Scope::Media,
            _ => Scope::Jai,
        },
        Scope::Speech if !going.speaking && going.his_music => Scope::Media,
        other => other,
    }
}

/// What he is doing himself now ("the party lyrics", "the alarm").
pub fn his_doings() -> Vec<&'static str> {
    [
        (crate::party_lyrics::is_on(), "the party lyrics"),
        (crate::focus_sounds::playing().is_some(), "the focus sounds"),
        (crate::tones::sounding(), "the beeps"),
        (crate::fireworks::sounding(), "the fireworks"),
        (crate::voice_memos::playing(), "the memo"),
        (crate::smart_alarm::ringing(), "the alarm"),
        (crate::workshop::working(), "the Workshop's job"),
    ]
    .into_iter()
    .filter_map(|(on, what)| on.then_some(what))
    .collect()
}

/// What is going on now.
async fn going() -> Going {
    let speaking = lock(&SPEAKING).is_some_and(|(on, at)| on && at.elapsed() < HEARD);
    let his = his_doings();
    // (A test never asks the desktop what plays.)
    let media = if crate::platform::hands_off() { None } else { crate::music::now_playing().await.filter(|s| s.playing).map(|s| crate::apps::display_name(&s.app)) };
    // (A ringing alarm is what "stop" means first.)
    let fresh = if crate::smart_alarm::ringing() { Some(Side::Jai) } else { lock(&STARTED).filter(|(_, at)| at.elapsed() < FRESH).map(|(side, _)| side) };
    // (`now_playing` has just told `saw` what plays.)
    let his_music = media.is_some() && lock(&HIS_MUSIC).is_some();
    Going { speaking, his, media, his_music, fresh }
}

/// One stop's result, shared by the roads the same words take in one turn (the dispatcher's
/// instant stop, the brain's call).
static LAST: tokio::sync::Mutex<Option<(u64, Instant, Scope, String)>> = tokio::sync::Mutex::const_new(None);

/// Stops what `scope` means; his line on what stopped.
pub async fn stop(scope: Scope) -> String {
    let mut last = LAST.lock().await;
    let turn = TURN.load(Ordering::Relaxed);
    if let Some((_, _, _, line)) = last.as_ref().filter(|(t, at, was, _)| *t == turn && at.elapsed() < HEARD && *was == scope) {
        return line.clone();
    }
    let going = going().await;
    if going.speaking || crate::room_camera::plays_a_round() {
        crate::speech_gate::hush();
    }
    let reading = decide(scope, &going);
    tracing::info!("[STOP] {scope:?} read as {reading:?} ({going:?})");
    let mut stopped: Vec<String> = Vec::new();
    if matches!(reading, Scope::Jai | Scope::Everything) {
        if crate::party_lyrics::is_on() {
            crate::party_lyrics::stop();
            crate::gui::refresh();
            stopped.push("the party lyrics".into());
        }
        for (done, what) in [(crate::focus_sounds::stop(), "the focus sounds"), (crate::tones::stop(), "the beeps"), (crate::fireworks::stop(), "the fireworks"), (crate::voice_memos::stop_playback(), "the memo"), (crate::smart_alarm::hush(), "the alarm")] {
            if done {
                stopped.push(what.into());
            }
        }
        if crate::workshop::working() {
            crate::workshop::stop();
            stopped.push("the Workshop's job".into());
        }
    }
    let mut playing_on = None;
    if matches!(reading, Scope::Media | Scope::Everything) {
        if !crate::platform::hands_off() {
            // ("Shut up" is for his own music's player alone.)
            if scope == Scope::Speech {
                if let Some(now) = crate::music::now_playing().await.filter(|n| n.playing) {
                    if crate::music::pause_one(&now).await {
                        stopped.extend(going.media.clone());
                    }
                }
            } else {
                let paused = crate::music::stop_everything().await;
                stopped.extend(paused.sessions.into_iter().chain(paused.windows).fold(Vec::<String>::new(), |mut names, n| {
                    if !names.iter().any(|m| m.eq_ignore_ascii_case(&n)) {
                        names.push(n);
                    }
                    names
                }));
            }
            paused();
        }
    } else {
        playing_on = going.media.clone();
    }
    let line = line(&stopped, going.speaking, playing_on.as_deref());
    // (What was just started has had its stop.)
    *lock(&STARTED) = None;
    *last = Some((turn, Instant::now(), scope, line.clone()));
    line
}

/// His line on a stop: what stopped, and what plays on where he left it.
fn line(stopped: &[String], was_speaking: bool, playing_on: Option<&str>) -> String {
    let list = |items: &[String]| match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    };
    let on = playing_on.map(|p| format!(" {p} plays on.")).unwrap_or_default();
    match (stopped.is_empty(), was_speaking) {
        (false, _) => format!("Stopped {}, Sir.{on}", list(stopped)),
        (true, true) => format!("Quiet, Sir.{on}"),
        (true, false) => format!("Nothing of mine is running, Sir.{on}"),
    }
}

/// The badge for a stop: its line without the courtesy ("Stopped the party lyrics").
pub fn badge(line: &str) -> String {
    line.split(", Sir").next().unwrap_or(line).trim_end_matches('.').to_string()
}

pub async fn run(args: &Value) -> Result<String, String> {
    Ok(stop(Scope::of(args)).await)
}

/// Sir's words for a stop, beyond the bare ones of the quick table: "it's time to stop",
/// "that's enough", "stop what you're doing", "stop it all", "shut up", "das reicht",
/// "Feierabend". The scope as the tool's arguments.
pub fn order(text: &str) -> Option<Value> {
    let s = words(text);
    // (The bare words are the quick table's, carried out before the turn queues.)
    if s == "stop everything" {
        return None;
    }
    let scope = if EVERYTHING.is_match(&s) {
        "everything"
    } else if JAI.is_match(&s) {
        "jai"
    } else if SPEECH.is_match(&s) {
        "speech"
    } else if AUTO.is_match(&s) {
        "auto"
    } else {
        return None;
    };
    Some(json!({ "scope": scope }))
}

/// The words of a sentence, lower case, without punctuation, his name or the courtesies at
/// either end ("Alright Jay, it's time to stop now." → "its time to stop").
fn words(text: &str) -> String {
    let lower: String = text.to_lowercase().chars().filter(|c| !matches!(c, '\'' | '\u{2019}' | '`')).map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    let mut w: Vec<&str> = lower.split_whitespace().collect();
    const LEAD: &[&str] = &["ok", "okay", "alright", "allright", "right", "so", "well", "hey", "yo", "and", "oh", "jai", "jay", "please", "bitte", "also", "gut", "na", "ja", "sir", "man", "dude", "now"];
    const TAIL: &[&str] = &["please", "bitte", "now", "jetzt", "jai", "jay", "sir", "already", "mal", "then", "dann"];
    while w.first().is_some_and(|f| LEAD.contains(f)) {
        w.remove(0);
    }
    while w.last().is_some_and(|l| TAIL.contains(l)) {
        w.pop();
    }
    w.join(" ")
}

/// Everything, his and the players'.
static EVERYTHING: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:stop|halt|end|freeze)(?: it)? (?:it all|all of it|all of this|all of that|everything|all the things|all that stuff|all this stuff)(?: (?:that is |thats )?(?:playing|running|going on))?$|^(?:everything|all of it) (?:stop|off)$|^(?:alles|alle) (?:stoppen|stopp|anhalten|beenden)$|^(?:stopp|stoppe|stop|halte?|beende) alles(?: an)?$|^(?:hör|hoer) (?:auf mit allem|mit allem auf)$")
});

/// His own doings, the players left alone.
static JAI: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:stop|quit) (?:what|what ?ever|everything|all) (?:that )?(?:you are|youre|your|u are|ur|you re) doing$|^stop doing (?:that|this|it)$|^stop (?:your|ur) (?:stuff|things|thing|show|effects)$|^abort(?: (?:that|it|this|the task|mission))?$|^(?:hör|hoer) auf mit dem was du (?:machst|tust)$|^(?:hör|hoer) auf damit$|^lass das$|^abbrechen$")
});

/// His voice.
static SPEECH: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:(?:you (?:can|may) )?(?:shut up|be quiet|stop talking|stop speaking|stop yapping)|quiet|hush|shush|sh+|p?sch+t?|ps+t+|zip it|(?:enough|no more) talking|sei (?:still|ruhig|leise)|ruhe|halt die klappe|klappe|(?:hör|hoer) auf zu (?:reden|sprechen)|du kannst aufhören zu (?:reden|sprechen))$")
});

/// Whether words said over him can only mean that he is to be quiet.
pub fn silences(text: &str) -> bool {
    let s = words(text);
    SPEECH.is_match(&s) || matches!(&*s, "stop" | "stopp" | "halt" | "enough" | "silence" | "genug" | "schluss")
}

/// "Hold on", "warte mal", "let me think": he stops speaking and listens.
pub fn told_to_wait(text: &str) -> bool {
    static WAIT: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:(?:im )?sorry |entschuldigung )?(?:(?:wait|hold on|hang on|hold up)(?: (?:just )?(?:a|one) (?:moment|second|sec|minute|min))?|(?:just |only |give me |give me just )?(?:a|one) (?:quick )?(?:moment|second|sec)|(?:just|give me|give me just) (?:a|one) (?:minute|min)",
            r"|let me (?:just )?(?:think|check|see)(?: about (?:it|that)| for a (?:moment|second|minute)| first| quickly)?|(?:wart|warte)(?: kurz)?(?: (?:einen|eine|ne) (?:moment|sekunde|minute))?",
            r"|(?:gib mir )?(?:(?:nur |noch )*(?:einen|ne|eine) )?(?:kurzen |kleinen |kurze |kleine )?(?:moment|sekunde|augenblick)|gib mir (?:eine|ne) minute|lass mich (?:(?:kurz|mal|eben) )*(?:überlegen|nachdenken|nachsehen|nachschauen))$"
        ))
    });
    WAIT.is_match(&words(text))
}

/// Whatever it is.
static AUTO: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:its|it is) time to (?:stop|quit|call it a day|wrap (?:it|this|things) up)$|^time to (?:stop|quit|call it a day)$|^(?:thats|that is|that will be|thatll be) enough(?: for (?:now|today|tonight))?$|^enough(?: of (?:this|that|it))?$|^(?:i am|im|we are|were) done(?: (?:here|for (?:now|today|tonight)))?$|^(?:lets|let us) (?:stop|call it a day|wrap (?:it|this) up)(?: here)?$|^(?:wrap (?:it|this|things) up|call it a day|knock it off|cut it out)$|^stop (?:it|that|this) already$|^stop stop(?: stop)?$|^(?:das reicht|reicht|genug|schluss|schluss jetzt|feierabend)(?: für heute)?$|^(?:ich bin|bin) fertig(?: für heute)?$|^(?:hör|hoer) auf$|^(?:es ist|wird) zeit aufzuhören$|^lass uns aufhören$")
});

#[cfg(test)]
mod tests {
    use super::*;

    fn going(speaking: bool, his: &[&'static str], media: Option<&str>, fresh: Option<Side>) -> Going {
        Going { speaking, his: his.to_vec(), media: media.map(str::to_string), his_music: false, fresh }
    }

    #[test]
    fn words_that_only_ask_for_quiet_are_told_from_other_stops() {
        for said in ["JAI, Shut up", "Jay. Shut up.", "be quiet", "Stop!", "stop talking, please", "Sei still!", "psst", "okay, enough"] {
            assert!(silences(said), "{said}");
        }
        for said in ["stop everything", "stop the music", "stop the timer", "Jay's shark", "shut down the PC", "shut up the shop", "stop watching me", ""] {
            assert!(!silences(said), "{said}");
        }
    }

    #[test]
    fn a_stop_is_read_off_what_is_going_on() {
        use Scope::*;
        // Only the music plays: the music. He is busy: he, and the music plays on.
        assert_eq!(decide(Auto, &going(false, &[], Some("Spotify"), None)), Media);
        assert_eq!(decide(Auto, &going(false, &["the party lyrics"], None, None)), Jai);
        assert_eq!(decide(Auto, &going(true, &[], None, None)), Jai);
        assert_eq!(decide(Auto, &going(false, &["the party lyrics"], Some("Spotify"), None)), Jai);
        assert_eq!(decide(Auto, &going(true, &[], Some("Sonora"), None)), Jai);
        // What he just started comes first, while it still runs.
        assert_eq!(decide(Auto, &going(false, &["the party lyrics"], Some("Spotify"), Some(Side::Jai))), Jai);
        assert_eq!(decide(Auto, &going(false, &["the focus sounds"], Some("Spotify"), Some(Side::Media))), Media);
        assert_eq!(decide(Auto, &going(false, &[], Some("Spotify"), Some(Side::Jai))), Media, "what he started has ended");
        // "Shut up": his voice, or the music he put on when he was not speaking. Sir's plays on.
        let his_music = |speaking| Going { his_music: true, ..going(speaking, &[], Some("Spotify"), None) };
        assert_eq!(decide(Speech, &his_music(true)), Speech);
        assert_eq!(decide(Speech, &his_music(false)), Media);
        assert_eq!(decide(Speech, &going(false, &[], Some("Spotify"), None)), Speech);
        assert_eq!(decide(Speech, &going(false, &[], Some("Spotify"), Some(Side::Media))), Speech, "he only skipped a song of Sir's");
        assert_eq!(decide(Speech, &going(false, &[], None, None)), Speech);
        // Said outright, it is what was said.
        assert_eq!(decide(Jai, &going(false, &[], Some("Spotify"), None)), Jai);
        assert_eq!(decide(Everything, &going(false, &[], None, None)), Everything);
    }

    #[test]
    fn his_music_is_his_until_it_ends_or_another_player_plays() {
        assert!(puts_on(&json!({"action": "play"})) && puts_on(&json!({"action": "resume"})) && !puts_on(&json!({"action": "next_track"})));
        let after = |since: Instant, looks: &[Option<&str>]| {
            let mut his: Music = Some((since, None));
            looks.iter().for_each(|app| seen(&mut his, *app));
            his.is_some()
        };
        let now = Instant::now();
        assert!(after(now, &[None, None]), "the player still loads it");
        assert!(after(now, &[None, Some("spotify"), Some("spotify")]));
        assert!(!after(now, &[Some("spotify"), None]), "paused: whoever plays it again, it was not him");
        assert!(!after(now, &[Some("spotify"), Some("firefox")]), "Sir's video");
        for looks in [&[None][..], &[Some("firefox")]] {
            assert!(now.checked_sub(LOADING).is_none_or(|long_ago| !after(long_ago, looks)), "it never played: {looks:?}");
        }
        let mut sirs: Music = None;
        seen(&mut sirs, Some("spotify"));
        assert!(sirs.is_none());
    }

    #[test]
    fn what_starts_something_is_what_a_stop_means_next() {
        assert_eq!(side_of(crate::party_lyrics::TOOL, &json!({})), Some(Side::Jai));
        assert_eq!(side_of(crate::party_lyrics::TOOL, &json!({"action": "stop"})), None);
        assert_eq!(side_of("control_music", &json!({"action": "play", "query": "x"})), Some(Side::Media));
        assert_eq!(side_of("control_music", &json!({"action": "shuffle", "playlist_name": "x"})), Some(Side::Media));
        assert_eq!(side_of("control_music", &json!({"action": "stop_all"})), None);
        assert_eq!(side_of(crate::focus_sounds::TOOL, &json!({"action": "play", "kind": "rain"})), Some(Side::Jai));
        assert_eq!(side_of("open_application", &json!({"app_name": "discord"})), None);
    }

    #[test]
    fn sirs_words_for_a_stop_find_their_scope() {
        let scope = |text: &str| order(text).map(|a| a["scope"].as_str().unwrap_or("").to_string());
        for (said, want) in [
            ("Alright, it's time to stop.", "auto"),
            ("Okay Jay, that's enough for today", "auto"),
            ("I'm done.", "auto"),
            ("alright I'm done", "auto"),
            ("Let's call it a day", "auto"),
            ("Das reicht jetzt!", "auto"),
            ("Feierabend", "auto"),
            ("Ich bin fertig", "auto"),
            ("Hör auf", "auto"),
            ("stop what you're doing", "jai"),
            ("Abort", "jai"),
            ("stop doing that", "jai"),
            ("stop what ever your doing", "jai"),
            ("Stop everything you're doing!", "jai"),
            ("Hör auf mit allem", "everything"),
            ("Stop it all", "everything"),
            ("stop everything that's playing", "everything"),
            ("Alles stoppen", "everything"),
            ("Shut up", "speech"),
            ("JAI, be quiet!", "speech"),
            ("sei still", "speech"),
            ("you can stop talking", "speech"),
            ("Psst!", "speech"),
        ] {
            assert_eq!(scope(said).as_deref(), Some(want), "{said}");
        }
        for not in ["stop the timer", "I'm done with my homework", "that's enough salt", "what does stop mean", "quieter", "stop the music on Max's PC", "time to wake up", "is it enough"] {
            assert_eq!(scope(not), None, "{not}");
        }
    }

    #[test]
    fn he_waits_at_a_word() {
        for said in [
            "Wait.", "Jay, hold on.", "okay hang on a second", "Just a moment, please", "One second", "give me a minute", "Warte mal", "Warte kurz", "Moment mal", "Sorry, one second", "I'm sorry, just a second",
            "Let me think about it", "Let me check.", "einen Moment bitte", "nur eine Sekunde", "Lass mich kurz überlegen", "gib mir eine Minute",
        ] {
            assert!(told_to_wait(said), "{said}");
        }
        for said in ["one", "one minute", "a minute", "eine Minute", "give me one", "wait for the download", "hold the window", "wait what", "go on", "in a second", "let me see my files", "let me hear it", "sorry"] {
            assert!(!told_to_wait(said), "{said}");
        }
    }

    #[test]
    fn his_line_says_what_stopped_and_what_plays_on() {
        assert_eq!(line(&["the party lyrics".into()], true, Some("Spotify")), "Stopped the party lyrics, Sir. Spotify plays on.");
        assert_eq!(line(&["the party lyrics".into(), "Spotify".into()], false, None), "Stopped the party lyrics and Spotify, Sir.");
        assert_eq!(line(&[], true, None), "Quiet, Sir.");
        assert_eq!(line(&[], false, None), "Nothing of mine is running, Sir.");
        assert_eq!(badge("Stopped the party lyrics, Sir. Spotify plays on."), "Stopped the party lyrics");
    }

    /// The whole fast path, as a turn takes it (`phrasings::route`): Sir's words for a stop, for
    /// closing his programs, for focus and for a sound that hurts, and the neighbours that keep
    /// their own roads.
    #[test]
    fn sirs_sentences_take_the_new_roads() {
        let road = |said: &str| crate::phrasings::route(said).map(|(tool, _)| tool);
        for (said, tool) in [
            ("Stop", TOOL),
            ("JAI, stop.", TOOL),
            ("Stop everything", TOOL),
            ("Alright, it's time to stop.", TOOL),
            ("That's enough", TOOL),
            ("I'm done", TOOL),
            ("ok jay stop what you're doing", TOOL),
            ("Shut up", TOOL),
            ("Das reicht!", TOOL),
            ("Pause", "control_music"),
            ("stop the music", "control_music"),
            ("Close everything except Discord", crate::close_apps::TOOL),
            ("close all my apps except discord and spotify", crate::close_apps::TOOL),
            ("Close all apps but a few random ones", crate::close_apps::TOOL),
            ("close all programs except this one", crate::close_apps::TOOL),
            ("Clear my screen", crate::close_apps::TOOL),
            ("There's way too much stuff open", crate::close_apps::TOOL),
            ("close everything including background tasks", crate::close_apps::TOOL),
            ("Schließ alle Programme außer Discord", crate::close_apps::TOOL),
            ("close all windows", "close_all_secondary_windows"),
            ("close everything", "close_all_secondary_windows"),
            ("close Discord", "close_application"),
            ("I need to focus", "focus_mode"),
            ("I can't focus", "focus_mode"),
            ("Lock in mode", "focus_mode"),
            ("My ears!", "control_audio_mixer"),
            ("It's way too loud", "control_audio_mixer"),
        ] {
            assert_eq!(road(said).as_deref(), Some(tool), "{said}");
        }
    }
}
