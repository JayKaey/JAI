//! Guess the song (2026-12-24): a few seconds of one of Sir's own songs, from a place where its
//! title isn't sung, and he says what it is: a point for the song, one for the band.
//!
//! The songs are those he has listened to with their words on (`lyric_source` keeps them, so the
//! place can be picked), else any of his; or those of a playlist he names. Sonora plays them, and
//! while a song is asked for, none of J.A.I.'s windows tells its title (`secret`).
//!
//! While it runs, a song or a band of his, "is it …", "again", "a hint", "skip" and "stop" are
//! answers (`heard`, called from the app as the maths drill's is); every other sentence stays an
//! order. Two quiet minutes end it.

use crate::kit::say;
use crate::kit_quick::{num, NUMBER};
use crate::music::name_score;
use crate::pattern::{re, Regex};
use crate::sonora::Seek;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const TOOL: &str = "song_quiz";
const QUIET: Duration = Duration::from_secs(120);
/// How long a song plays before Sir has to know it (s).
const EXCERPT: f32 = 12.0;
/// Fewer songs than these make no quiz.
const FEWEST: usize = 4;

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
struct Song {
    title: String,
    artist: String,
    /// What Sonora plays (`music::IndexedTrack::path`).
    path: String,
    /// Where to begin (s), and what is sung there, if its words are known.
    at: Option<f32>,
    sung: String,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct Session {
    songs: Vec<Song>,
    at: usize,
    points: usize,
    /// What a song can bring: a point for itself and one for its band, unless all are one band's.
    each: usize,
    /// He has named this song's band already (or was told it), and guessed wrong once.
    band: bool,
    wrong: bool,
    missed: Vec<String>,
    #[serde(with = "crate::goes_on::clock")]
    since: Instant,
}

pub(crate) static SESSION: Mutex<Option<Session>> = Mutex::new(None);
/// Which excerpt is the newest: an older one stops nothing any more.
static PLAYS: AtomicU64 = AtomicU64::new(0);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// For his next start (`goes_on`), while it runs.
pub fn stands() -> Option<Value> {
    running().then(|| crate::goes_on::of(&SESSION)).flatten()
}

/// After a restart (`goes_on`) the quiz goes on. The song he is to guess has played on meanwhile: it is paused.
pub fn take_up(was: Value) {
    crate::goes_on::into(&SESSION, was);
    let plays = lock(&SESSION).as_ref().and_then(|s| s.songs.get(s.at)).map(|song| song.title.clone());
    if let Some(title) = plays {
        tokio::spawn(async move { crate::music::rest_of(&title).await });
    }
}

impl Song {
    fn named(&self) -> String {
        if self.artist.is_empty() { self.title.clone() } else { format!("{} by {}", self.title, self.artist) }
    }
}

impl Session {
    /// Plays the song that is asked for, once he has said his line.
    fn play(&mut self) {
        self.since = Instant::now();
        let song = self.songs[self.at].clone();
        let mine = PLAYS.fetch_add(1, Ordering::AcqRel) + 1;
        if crate::platform::hands_off() || crate::live_self_tester::dry() {
            return;
        }
        // (A percentage where its words are not known: past the opening, before the end.)
        let from = song.at.map_or(Seek::Percent(30 + (mine % 5) as u8 * 6), |at| Seek::To(at as u64));
        tokio::spawn(async move {
            after_his_words().await;
            let newest = || PLAYS.load(Ordering::Acquire) == mine;
            if !newest() {
                return;
            }
            if let Err(e) = crate::music::play_from(&song.path, from).await {
                tracing::warn!("[MUSIC] The quiz's song did not play, so it is over: {e}");
                if newest() {
                    *lock(&SESSION) = None;
                }
                return;
            }
            // (He stopped while the player was still opening.)
            if !newest() && !running() {
                return crate::music::rest_of(&song.title).await;
            }
            tokio::time::sleep(Duration::from_secs_f32(EXCERPT)).await;
            // (Unless he has put on something else meanwhile.)
            if newest() {
                crate::music::rest_of(&song.title).await;
            }
        });
    }

    /// The line that ends this song, and the next one's; the score after the last.
    fn next(mut self, line: String) -> (String, Option<Session>) {
        (self.at, self.band, self.wrong) = (self.at + 1, self.each == 1, false);
        if self.at < self.songs.len() {
            self.play();
            return (line, Some(self));
        }
        hush();
        (format!("{line} {}", self.score()), None)
    }

    fn score(&self) -> String {
        if self.at == 0 {
            return "The quiz is over, Sir.".to_string();
        }
        let mut line = format!("{} of {} points, Sir.", self.points, self.at * self.each);
        if self.points == self.at * self.each {
            line = format!("All {} points, Sir. Nobody knows your music better.", self.points);
        } else if let Some(last) = self.missed.last() {
            line += &match self.missed.len() {
                1 => format!(" The one you missed was {last}."),
                n => format!(" You missed {n}, {last} among them."),
            };
        }
        line
    }
}

/// Stops the excerpt that plays, or is about to.
fn hush() {
    PLAYS.fetch_add(1, Ordering::AcqRel);
    if !crate::platform::hands_off() && !crate::live_self_tester::dry() {
        tokio::spawn(crate::music::rest());
    }
}

/// Waits until he has said his line (it begins within a second or two).
async fn after_his_words() {
    let (began, mut last, mut heard) = (Instant::now(), Instant::now(), false);
    while last.elapsed() < Duration::from_millis(if heard { 450 } else { 2500 }) && began.elapsed() < Duration::from_secs(20) {
        tokio::time::sleep(Duration::from_millis(50)).await;
        if crate::tts::voice_level() > 0.0005 {
            (last, heard) = (Instant::now(), true);
        }
    }
}

/// Whether a song waits for his answer.
pub fn running() -> bool {
    lock(&SESSION).as_ref().is_some_and(|s| s.since.elapsed() <= QUIET)
}

/// Whether what plays is what he is asked for: nothing of J.A.I.'s names it.
pub fn secret() -> bool {
    running()
}

// ------------------------------------------------------------------------- the songs ----

fn plain(name: &str) -> String {
    crate::music_lyrics::clean_title(name).to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// A line to begin at (s), and the words sung from there: one after which the title is not sung
/// for the length of an excerpt.
fn place(title: &str, lines: &[crate::lyric_source::Line], seed: u64) -> Option<(f32, String)> {
    let title = plain(title);
    let there = |from: f32| lines.iter().filter(move |l| l.at >= from - 6.0 && l.at < from + EXCERPT + 1.0);
    let good: Vec<f32> = lines.iter().map(|l| l.at).filter(|at| *at > 1.0 && !there(*at).any(|l| plain(&l.text).contains(&title))).collect();
    let at = *good.get(seed as usize % good.len().max(1))?;
    Some(((at - 0.6).max(0.0), there(at).map(|l| l.text.to_lowercase()).collect::<Vec<_>>().join(" ")))
}

/// `count` songs of his in an order of chance: of `playlist` or by `artist` if he names one, else
/// the ones whose words he has had on screen, else all.
fn songs(playlist: Option<&str>, artist: Option<&str>, count: usize, seed: u64) -> Result<Vec<Song>, String> {
    let mut tracks = crate::music::indexed_tracks();
    if let Some(name) = artist {
        tracks.retain(|t| name_score(name, &t.artist) >= 0.86);
        if tracks.is_empty() {
            return Err(format!("I know no songs by {name}, Sir."));
        }
    }
    if let Some(name) = playlist {
        tracks.retain(|t| name_score(name, &t.playlist) >= 0.86);
        if tracks.is_empty() {
            return Err(format!("I know no songs of a playlist called {name}, Sir."));
        }
    }
    let words: Vec<(String, crate::lyric_source::Lyrics)> = crate::lyric_source::all_kept();
    Ok(drawn(tracks, &words, playlist.is_some(), count, seed))
}

fn drawn(tracks: Vec<crate::music::IndexedTrack>, words: &[(String, crate::lyric_source::Lyrics)], any: bool, count: usize, seed: u64) -> Vec<Song> {
    let mut known = HashSet::new();
    let mut all: Vec<Song> = tracks
        .into_iter()
        .filter(|t| plain(&t.title).chars().count() >= 2 && known.insert((plain(&t.title), plain(&t.artist))))
        .enumerate()
        .map(|(n, t)| {
            let key = format!("{}|", plain(&t.title));
            let (at, sung) = words.iter().find(|(of, _)| of.starts_with(&key)).and_then(|(_, l)| place(&t.title, &l.lines, seed.rotate_left(n as u32 % 61) >> 3)).unzip();
            Song { title: crate::music_lyrics::clean_title(&t.title), artist: t.artist, path: t.path, at, sung: sung.unwrap_or_default() }
        })
        .collect();
    if !any && all.iter().filter(|s| s.at.is_some()).count() >= count {
        all.retain(|s| s.at.is_some());
    }
    // (Shuffled as far as it is needed.)
    let mut seed = seed | 1;
    for i in 0..count.min(all.len()) {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let other = i + seed as usize % (all.len() - i);
        all.swap(i, other);
    }
    all.truncate(count);
    all
}

// ----------------------------------------------------------------------- his answers ----

/// "I think it's Painkiller by Judas Priest" in its parts: the whole, and what stands before
/// and after the "by". Whether he said it as a guess ("is it …").
fn parts(said: &str) -> (Vec<&str>, bool) {
    static LEAD: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:(?:um|uh|hm+|oh|ah|well|ok|okay|yes|yeah|wait|also|ja|äh|ähm)\s+)*(?:(?:i\s+(?:think|guess|bet|know)|maybe|probably|ich\s+(?:glaube|denke)|vielleicht)\s+)?(?:(?:its|it\s+is|that\s+is|thats|this\s+is|is\s+(?:it|that|this)|das\s+ist|ist\s+(?:es|das))\s+)?(?:(?:the\s+song|der\s+song|das\s+lied)\s+)?")
    });
    static BY: LazyLock<Regex> = LazyLock::new(|| re(r"\s+(?:by|from|von)\s+(?:the\s+band\s+)?"));
    let from = LEAD.find(said).map_or(0, |m| m.end());
    let guess = said[from..].trim_end_matches(" sir").trim();
    let guess = guess.strip_prefix("by ").or(guess.strip_prefix("von ")).unwrap_or(guess);
    let mut parts = vec![guess];
    if let Some(m) = BY.find(guess) {
        parts.extend([&guess[..m.start()], &guess[m.end()..]]);
    }
    (parts, from > 0)
}

/// "I know this one", "that's a hard one": talk about the song, and no guess.
static TALK: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"^(?:(?:it|this|that|these|one|song|songs|band|the|a|an|my|your|so|too|very|really|pretty|quite|not|hard|harder|easy|easier|tough|tricky|difficult|good|great|nice|cool|cute|fun|funny|old|new|classic|",
        r"favou?rite|now|i|ive|have|heard|know|before|somewhere|what|all|fair|right|wrong|true|lied|das|die|der|den|dies|dieses?|ein|eine|zu|echt|ganz|schwer|leicht|einfach|gut|toll|doch|aber)(?:\s+|$))+$"
    ))
});

/// Whether one of `parts` is `name`. The `other` one, the band beside the song, may stand with it.
pub(crate) fn is_named(parts: &[&str], name: &str, other: &str) -> bool {
    let (name_plain, other) = (plain(name), plain(other));
    let size = name_plain.chars().count();
    // (A short name has to be said as it is: "One" is inside half of all sentences. A longer
    // one may have a word or two about it, but a sentence that only holds it is no answer.)
    size > 0
        && parts.iter().any(|part| {
            let said = plain(part);
            let beside = if other != name_plain && said.contains(&other) { other.chars().count() } else { 0 };
            if size < 5 { said == name_plain } else { said.chars().count() <= size * 7 / 5 + 3 + beside && name_score(part, name) >= 0.86 }
        })
}

static STOP: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:stop|enough|thats\s+enough|im\s+done|i\s+am\s+done|quit|genug|das\s+reicht|schluss|aufhören|(?:stop|end|quit|finish|stopp|beende)\s+(?:the\s+|this\s+|das\s+)?(?:(?:song|music|songs|musik|lieder)\s*-?\s*)?(?:quiz|game|spiel|raten))$")
});
// (The fast path's phrase has lost a first "no": "no idea" is "idea" here.)
static SKIP: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:skip(?:\s+(?:it|that|this(?:\s+(?:one|song))?))?|pass|next(?:\s+(?:one|song))?|idea|clue|i\s+(?:dont|do\s+not)\s+know(?:\s+(?:it|this\s+one|that\s+one))?|dont\s+know|i\s+give\s+up|tell\s+me|weiter|nächstes?(?:\s+lied)?|ahnung|(?:das\s+)?weiß\s+ich\s+nicht|ich\s+gebe\s+auf)$")
});
static AGAIN: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"^(?:again|once\s+more|one\s+more\s+time|play\s+(?:it|this|that|(?:the|this|that)\s+(?:song|one|part|bit))\s+(?:again|once\s+more|one\s+more\s+time)|",
        r"repeat(?:\s+(?:it|this|that|the\s+song))?|more|longer|play\s+more|(?:spiele?s?\s+(?:(?:es|das|das\s+lied|den\s+song)\s+)?)?noch\s*(?:(?:ein)?mal)?)$"
    ))
});
static HINT: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:give\s+me\s+)?(?:another\s+|an?\s+)?(?:hint|tip)|(?:give\s+me\s+)?a\s+clue|help(?:\s+me)?|(?:who\s+is|whos)\s+it\s+by|(?:gib\s+mir\s+)?(?:(?:noch\s+)?einen\s+)?(?:tipp|hinweis))$"));
/// What would give it away.
static ASKS: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:whats|what\s+is)\s+(?:playing|this(?:\s+song)?|that(?:\s+song)?|the\s+song)|what\s+song\s+is\s+(?:this|that|it)|which\s+song\s+is\s+(?:this|that|it)|was\s+(?:läuft|ist\s+das)(?:\s+(?:da|gerade))?|welches\s+lied\s+ist\s+das)$"));

/// What Sir said while a song is asked for: his verdict, to be said, and the next song plays.
/// None when no quiz runs, and for a sentence that is no answer.
pub fn heard(text: &str) -> Option<String> {
    let said = crate::intents::normalize_phrase(&crate::wake::canon(text));
    let mut guard = lock(&SESSION);
    if guard.as_ref()?.since.elapsed() > QUIET {
        *guard = None;
        return None;
    }
    if STOP.is_match(&said) {
        hush();
        return guard.take().map(|s| s.score());
    }
    let s = guard.as_mut()?;
    let song = s.songs[s.at].clone();
    if AGAIN.is_match(&said) {
        s.play();
        return Some("Once more, Sir.".to_string());
    }
    if ASKS.is_match(&said) || crate::intents::WHAT_PLAYING.is_match(&said) {
        s.since = Instant::now();
        return Some("That's for you to say, Sir.".to_string());
    }
    if HINT.is_match(&said) {
        s.since = Instant::now();
        if s.band || song.artist.is_empty() {
            return Some(format!("It begins with {}, Sir.", song.title.chars().next().unwrap_or_default().to_uppercase()));
        }
        s.band = true;
        return Some(format!("It's by {}, Sir.", song.artist));
    }
    let (parts, guessed) = parts(&said);
    let guessed = guessed && !TALK.is_match(parts[0]);
    // (The singer's words, which the microphone hears as well, are nobody's guess. The title is
    // not among them.)
    let words: Vec<&str> = said.split_whitespace().collect();
    let sung = crate::intents::normalize_phrase(&song.sung);
    let sings = |word: &&&str| sung.split_whitespace().any(|w| w == **word);
    if words.len() > 2 && words.iter().filter(sings).count() * 4 >= words.len() * 3 && !parts.iter().any(|part| plain(part) == plain(&song.title)) {
        return None;
    }
    // ("Turn on the light" is an order, though the song is called "Light".)
    let order = !guessed && crate::ears::known_command(text);
    let named = |name: &str, other: &str| if order { parts.iter().any(|part| plain(part) == plain(name)) } else { is_named(&parts, name, other) };
    let (title, band) = (named(&song.title, &song.artist), named(&song.artist, &song.title));
    if title {
        let both = band && !s.band;
        s.points += 1 + usize::from(both);
        let line = if both || s.band || song.artist.is_empty() { "Right, Sir.".to_string() } else { format!("Right, Sir: {}.", song.named()) };
        return advance(guard, line);
    }
    if SKIP.is_match(&said) {
        s.missed.push(song.named());
        return advance(guard, format!("That was {}.", song.named()));
    }
    if band && !s.band {
        (s.points, s.band, s.since) = (s.points + 1, true, Instant::now());
        return Some("The band is right, Sir. And the song?".to_string());
    }
    // (A song or a band of his is a guess, and what he says as one. An order is an order, and the
    // rest is talk.)
    let of_his = || crate::music::indexed_tracks().iter().any(|t| parts.iter().any(|part| name_score(part, &t.title).max(name_score(part, &t.artist)) > 0.92));
    if order || !guessed && !of_his() {
        // (Other music he asks for ends the quiz.)
        if order && crate::ears::music_request(text) {
            PLAYS.fetch_add(1, Ordering::AcqRel);
            *guard = None;
        }
        return None;
    }
    if !s.wrong {
        s.wrong = true;
        s.play();
        return Some("No, Sir. Listen again.".to_string());
    }
    s.missed.push(song.named());
    advance(guard, format!("No, Sir. That was {}.", song.named()))
}

fn advance(mut guard: MutexGuard<'_, Option<Session>>, line: String) -> Option<String> {
    let (line, left) = guard.take()?.next(line);
    *guard = left;
    Some(line)
}

// ------------------------------------------------------------------------------ the tool ----

/// "Song quiz", "guess the song with my playlist Rock", "quiz me on my music", "Liederraten".
/// `s`: the fast path's normalised phrase.
pub fn command(s: &str) -> Option<Value> {
    static START: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(
            r"^(?:(?:lets|let\s+us|can\s+we|i\s+(?:want|would\s+like)\s+to|id\s+like\s+to|lass\s+uns)\s+)?(?:(?:play|start|do|have|begin|spiel(?:en)?|starte|mach(?:en)?)\s+)?(?:(?:an?|the|another|some|das|ein(?:en?)?)\s+)?(?:round\s+of\s+|game\s+of\s+|runde\s+)?(?:(?:song|songs|music|musik|lieder)\s*-?\s*(?:quiz|raten|guessing(?:\s+game)?)|guess\s+(?:the|that|my)\s+(?:songs?|tune|music))(?:\s+(?:with|mit)\s+(?:(?:my|the|our|meinen?|meiner|den|der)\s+)?(?:friends?|family|brothers?|sisters?|mum|mom|dad|parents|me|us|mir|uns|freunden?|familie|bruder|schwester|eltern))?(?:\s+(?:with|of|mit)\s+(?P<count>{NUMBER})\s+(?:songs?|rounds?|lieder(?:n)?))?(?:\s+(?:with|from|on|of|mit|aus)\s+(?:(?:my|the|meiner|der)\s+)?(?:playlist\s+(?P<list>.+)|(?P<list2>.+?)\s+playlist))?$|^(?:quiz|test)\s+me\s+(?:on|about|with)\s+(?:(?:my|the)\s+)?(?:songs|music(?:\s+taste)?|playlist\s+(?P<list3>.+)|(?P<list4>.+?)\s+playlist)$"
        ))
    });
    // ("Stop the quiz" gets here only when no quiz of any kind runs.)
    static END: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:stop|end|quit|cancel|finish|stopp|beende)\s+(?:the\s+|this\s+|das\s+)?(?:(?:song|music|songs|musik|lieder)\s*-?\s*)?(?:quiz|raten)$"));
    // One band's songs: "song quiz with Iron Maiden", "a quiz with my Iron Maiden songs", "quiz me
    // on songs by Iron Maiden".
    static BAND: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?P<what>.+?)\s+(?:with|on|about|from|of|by|mit|von|über|zu)\s+(?:(?:my|the|some|only|just|meinen?|nur)\s+)*",
            r"(?:(?:songs|music|lieder(?:n)?|musik)\s+(?:by|from|of|von)\s+(?P<by>.+)|(?P<its>.+?)\s+(?:songs|lieder(?:n)?)|(?P<name>.+))$"
        ))
    });
    static QUIZ: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:(?:start|play|do|make|starte|mach(?:en)?)\s+)?(?:(?:an?|another|ein(?:en?)?)\s+)?quiz|(?:quiz|test)\s+me)$"));
    let s = s.trim();
    let s = [" starten", " spielen", " machen"].iter().find_map(|verb| s.strip_suffix(verb)).unwrap_or(s);
    if END.is_match(s) {
        return Some(json!({"action": "stop"}));
    }
    let Some(c) = START.captures(s) else {
        let c = BAND.captures(s)?;
        let (name, songs) = c.name("by").or(c.name("its")).map(|m| (m, true)).or(c.name("name").map(|m| (m, false)))?;
        let what = c["what"].to_string();
        let asked = START.captures(&what).is_some_and(|c| c.iter().flatten().count() == 1) || songs && QUIZ.is_match(&what);
        return asked.then(|| json!({"action": "start", "artist": name.as_str()}));
    };
    let mut call = json!({"action": "start"});
    if let Some(list) = ["list", "list2", "list3", "list4"].iter().find_map(|name| c.name(name)) {
        call["playlist"] = json!(list.as_str());
    }
    if let Some(count) = c.name("count").and_then(|m| num(m.as_str())) {
        call["count"] = json!(count);
    }
    Some(call)
}

/// Starts a quiz or ends it.
pub async fn run(args: &Value) -> Result<String, String> {
    match args["action"].as_str().unwrap_or("") {
        "start" => {
            let count = args["count"].as_u64().unwrap_or(10);
            if !(1..=50).contains(&count) {
                return Err("One to fifty songs at a time, Sir.".to_string());
            }
            let seed = SystemTime::now().duration_since(UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
            let artist = args["artist"].as_str();
            let songs = songs(args["playlist"].as_str(), artist, count as usize, seed)?;
            if songs.len() < FEWEST.min(count as usize) {
                return Err(match artist {
                    Some(name) => format!("I know only {} of your songs by {}, Sir: too few for a quiz.", songs.len(), songs.first().map_or(name, |song| song.artist.as_str())),
                    None => "I don't know enough songs of yours for a quiz yet, Sir.".to_string(),
                });
            }
            if !crate::platform::hands_off() && !crate::live_self_tester::dry() && crate::music::sonora_up().await.is_none() {
                return Err("Sonora does not answer, so there is nothing to guess, Sir.".to_string());
            }
            let line = match artist {
                Some(_) => format!("{} songs by {}, Sir: a point for each.", songs.len(), songs[0].artist),
                None => format!("{} songs, Sir: a point for each, and one for the band.", songs.len()),
            };
            let mut s = Session { songs, at: 0, points: 0, each: if artist.is_some() { 1 } else { 2 }, band: artist.is_some(), wrong: false, missed: Vec::new(), since: Instant::now() };
            s.play();
            *lock(&SESSION) = Some(s);
            Ok(say(&line, &line))
        }
        "stop" => {
            let s = lock(&SESSION).take().ok_or("No quiz is running, Sir.")?;
            hush();
            Ok(say(s.score(), s.score()))
        }
        other => Err(format!("song_quiz has no action '{other}' (start, stop).")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lyric_source::{Line, Lyrics};
    use crate::music::IndexedTrack;

    /// The one quiz: a test that runs one has it to itself.
    static ONE_QUIZ: Mutex<()> = Mutex::new(());

    fn quiz(songs: &[(&str, &str)]) {
        let songs = songs.iter().map(|(title, artist)| Song { title: title.to_string(), artist: artist.to_string(), path: String::new(), at: None, sung: "so come on and let us see it through".into() }).collect();
        *lock(&SESSION) = Some(Session { songs, at: 0, points: 0, each: 2, band: false, wrong: false, missed: Vec::new(), since: Instant::now() });
    }

    #[test]
    fn a_quiz_is_asked_for_in_his_words() {
        for (said, wanted) in [
            ("Song quiz", json!({"action": "start"})),
            ("Let's play guess the song", json!({"action": "start"})),
            ("start a music quiz", json!({"action": "start"})),
            ("Can we do a song quiz with 5 songs?", json!({"action": "start", "count": 5})),
            ("guess the song with my playlist Rock", json!({"action": "start", "playlist": "rock"})),
            ("quiz me on my gym playlist", json!({"action": "start", "playlist": "gym"})),
            ("Quiz me on my music", json!({"action": "start"})),
            ("Lass uns Liederraten spielen", json!({"action": "start"})),
            ("Starte ein Musikquiz", json!({"action": "start"})),
            ("Songquiz starten", json!({"action": "start"})),
            ("Let's play a song quiz with my friends", json!({"action": "start"})),
            ("Song quiz with Iron Maiden", json!({"action": "start", "artist": "iron maiden"})),
            ("start a quiz with my Iron Maiden songs", json!({"action": "start", "artist": "iron maiden"})),
            ("Quiz me on songs by the Scorpions", json!({"action": "start", "artist": "the scorpions"})),
            ("Mach ein Quiz mit Liedern von Helloween", json!({"action": "start", "artist": "helloween"})),
            ("Songquiz mit Metallica starten", json!({"action": "start", "artist": "metallica"})),
            ("stop the song quiz", json!({"action": "stop"})),
            ("stop the quiz", json!({"action": "stop"})),
        ] {
            assert_eq!(command(&crate::intents::normalize_phrase(said)), Some(wanted), "{said}");
        }
        for other in ["Quiz me on the French revolution", "play a song", "guess what", "I lost the music quiz yesterday", "quiz me on the 7 times table", "start a quiz about black holes", "quiz me on the history of music"] {
            assert_eq!(command(&crate::intents::normalize_phrase(other)), None, "{other}");
        }
    }

    #[test]
    fn he_judges_what_is_said() {
        let _one = lock(&ONE_QUIZ);
        quiz(&[("Painkiller", "Judas Priest"), ("One", "Metallica"), ("Back in Black", "AC/DC"), ("Tarot Woman", "Rainbow")]);
        let answer = |said: &str| heard(said).unwrap_or_else(|| "(an order)".into());
        // Talk and orders are none of his answers.
        assert_eq!(answer("turn the volume down"), "(an order)");
        assert_eq!(answer("I had pasta for dinner"), "(an order)");
        assert_eq!(answer("Is it so? Come on, let us see it through"), "(an order)", "the singer's own words");
        assert_eq!(answer("What song is this?"), "That's for you to say, Sir.");
        assert_eq!(answer("who sings this?"), "That's for you to say, Sir.");
        assert_eq!(answer("Was ist das für ein Lied?"), "That's for you to say, Sir.");
        assert_eq!(answer("I think it's Pain Killer by Judas Priest"), "Right, Sir.");
        // (A short title only as it is said.)
        assert_eq!(answer("No one knows, I have got one phone"), "(an order)");
        assert_eq!(answer("Is it by Metallica?"), "The band is right, Sir. And the song?");
        assert_eq!(answer("Is it Enter Sandman?"), "No, Sir. Listen again.");
        assert_eq!(answer("One"), "Right, Sir.");
        assert_eq!(answer("a hint please"), "It's by AC/DC, Sir.");
        assert_eq!(answer("another hint"), "It begins with B, Sir.");
        assert_eq!(answer("back in black by AC/DC"), "Right, Sir.", "the band was told");
        assert!(running() && secret());
        assert_eq!(answer("no idea"), "That was Tarot Woman by Rainbow. 5 of 8 points, Sir. The one you missed was Tarot Woman by Rainbow.");
        assert!(!running());
        assert_eq!(heard("Painkiller"), None, "no quiz runs");
        // One band's songs bring a point each: the band is known.
        quiz(&[("Painkiller", "Judas Priest"), ("Turbo Lover", "Judas Priest")]);
        lock(&SESSION).iter_mut().for_each(|s| (s.each, s.band) = (1, true));
        assert_eq!(answer("Painkiller by Judas Priest"), "Right, Sir.");
        assert_eq!(answer("Turbo Lover"), "Right, Sir. All 2 points, Sir. Nobody knows your music better.");
        // Wrong twice is told; stopped, he says how it stands.
        quiz(&[("Painkiller", "Judas Priest"), ("One", "Metallica")]);
        assert_eq!(answer("is it Paranoid"), "No, Sir. Listen again.");
        assert_eq!(answer("it's Iron Man then"), "No, Sir. That was Painkiller by Judas Priest.");
        assert_eq!(answer("stop the quiz"), "0 of 2 points, Sir. The one you missed was Painkiller by Judas Priest.");
        assert!(tokio::runtime::Runtime::new().unwrap().block_on(run(&json!({"action": "stop"}))).is_err());
        // An order that holds the title is an order, and so is talk about it no answer. The band
        // may stand beside the song without a "by"; other music ends the quiz.
        quiz(&[("Light", "The Harbour"), ("Painkiller", "Judas Priest"), ("One", "Metallica")]);
        assert_eq!(answer("turn on the light"), "(an order)");
        assert_eq!(answer("I have to switch the light off in the kitchen later"), "(an order)");
        assert_eq!(answer("the light"), "Right, Sir: Light by The Harbour.");
        assert_eq!(answer("Painkiller Judas Priest"), "Right, Sir.");
        assert_eq!(answer("play Back in Black by AC/DC"), "(an order)");
        assert!(!running());
        // Talk about the song is no guess; it is played again however he asks; and the title
        // counts though each of its words is sung.
        quiz(&[("See It Through", "The Harbour"), ("One", "Metallica")]);
        for said in ["I know this one!", "That's a hard one", "I think I've heard this before", "Das ist aber schwer"] {
            assert_eq!(answer(said), "(an order)", "{said}");
        }
        for said in ["play that song again", "play it one more time", "spiel das nochmal", "Spiel es noch mal", "noch einmal"] {
            assert_eq!(answer(said), "Once more, Sir.", "{said}");
        }
        assert_eq!(answer("is it see it through"), "Right, Sir: See It Through by The Harbour.");
        *lock(&SESSION) = None;
    }

    /// The title is not sung in what he plays, and a song without its words is still played.
    #[test]
    fn songs_begin_where_the_title_is_not_sung() {
        let line = |at: f32, text: &str| Line { at, text: text.into(), words: Vec::new() };
        let lines = [line(10., "One lamp is lit"), line(20., "the night lamps glow"), line(40., "Two boats go by"), line(55., "Four winds are still"), line(80., "Night lamps, night lamps")];
        for seed in 0..40 {
            let (at, sung) = place("Night Lamps (Remastered 2011)", &lines, seed).unwrap();
            assert!([(39.4, "two boats go by"), (54.4, "four winds are still")].iter().any(|(good, words)| (at - good).abs() < 0.01 && sung == *words), "{at}: {sung}");
        }
        assert_eq!(place("Night Lamps", &lines[4..], 3), None);
        let track = |title: &str, artist: &str| IndexedTrack { title: title.into(), artist: artist.into(), album: String::new(), path: format!("/{title}"), playlist: "Evening".into(), source: String::new() };
        let tracks = || vec![track("Night Lamps", "Max Mustermann"), track("Night Lamps (Live)", "Max Mustermann"), track("Two Boats", "The Harbour"), track("Winds", "The Harbour"), track("Bells", "")];
        let words = [("nightlamps|maxmustermann|200".to_string(), Lyrics { lines: lines.to_vec(), source: String::new(), placed: true })];
        let all = drawn(tracks(), &words, false, 10, 77);
        assert_eq!(all.len(), 4, "a song twice is one: {all:?}");
        assert_eq!(all.iter().filter(|s| s.at.is_some()).count(), 1);
        let known = drawn(tracks(), &words, false, 1, 5);
        assert!(known[0].title == "Night Lamps" && known[0].at.is_some(), "the ones he knows come first");
    }
}
