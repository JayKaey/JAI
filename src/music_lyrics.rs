//! What plays, for the emblem and the lyric line (2026-11-12). While the music visuals or the
//! lyrics are on, the player is asked what plays and where it is (the system's media
//! session: read only, never a command to it); the words run on `lyric_clock`, set by its answers.
//! They come from `lyric_source` (only the title and the artist are sent), and the line that
//! is being sung is published for the HUD (`hud_feel::lyric_line`).

use crate::lyric_clock::{Clock, Told};
use crate::lyric_source::{Line, Lyrics, Song};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The track that plays.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub title: String,
    pub artist: String,
    /// The program that plays it, as Windows' media session names it ("sonora.exe").
    pub app: String,
    pub playing: bool,
    length: Option<f32>,
    /// Since when this title has been seen.
    since: Instant,
}

impl Track {
    fn song(&self) -> Song {
        Song { title: self.title.clone(), artist: self.artist.clone(), length: self.length }
    }
}

static TRACK: Mutex<Option<Track>> = Mutex::new(None);
/// The clock its words run on.
static CLOCK: LazyLock<Mutex<Clock>> = LazyLock::new(|| Mutex::new(Clock::new(Instant::now())));
static WANT_VISUALS: AtomicBool = AtomicBool::new(false);
static WANT_LYRICS: AtomicBool = AtomicBool::new(false);
static WANTED_AT: Mutex<Option<Instant>> = Mutex::new(None);
static RUNNING: AtomicBool = AtomicBool::new(false);

/// The HUD says each frame what it shows of the music; the lookup runs while it shows anything.
pub fn want(visuals: bool, lyrics: bool, rt: &tokio::runtime::Handle) {
    WANT_VISUALS.store(visuals, Ordering::Release);
    WANT_LYRICS.store(lyrics, Ordering::Release);
    if (visuals || lyrics) && (!crate::platform::in_test_session() || crate::platform::demo("music")) {
        *lock(&WANTED_AT) = Some(Instant::now());
        if !RUNNING.swap(true, Ordering::AcqRel) {
            rt.spawn(async {
                follow().await;
                RUNNING.store(false, Ordering::Release);
            });
        }
    }
}

fn wanted() -> bool {
    (WANT_VISUALS.load(Ordering::Acquire) || WANT_LYRICS.load(Ordering::Acquire)) && lock(&WANTED_AT).is_some_and(|at| at.elapsed() < Duration::from_secs(5))
}

/// A music player is making sound right now (looked up by `follow`).
static PLAYING: AtomicBool = AtomicBool::new(false);

/// Music is playing: a music player is making sound right now.
pub fn playing() -> bool {
    PLAYING.load(Ordering::Acquire)
}

/// The programs that play music.
const PLAYERS: [&str; 22] = [
    "sonora", "spotify", "musicbee", "foobar2000", "aimp", "winamp", "itunes", "applemusic", "apple music", "tidal", "deezer", "amazon music", "cider", "qobuz", "plexamp", "audacious", "clementine",
    "strawberry", "youtube music", "music.ui", "mediamonkey", "vlc",
];

fn one_of(process: &str, names: &[&str]) -> bool {
    let p = process.to_lowercase();
    let p = p.trim_end_matches(".exe");
    names.iter().any(|n| p == *n || p.starts_with(n))
}

/// Which of the programs making sound plays the music: a music player, and nothing else. (A
/// browser never: what it plays is as often a video as a song, and nothing tells the two
/// apart. Seen live 2026-11-12: the emblem moved to a video's talk, and the video's title
/// went to the lyrics service.)
pub fn music_app(audible: &[String]) -> Option<&str> {
    audible.iter().map(String::as_str).find(|a| is_music_player(a))
}

/// A program that plays music (Sonora, Spotify, …), by its process or by the name Windows'
/// media session gives it.
pub fn is_music_player(app: &str) -> bool {
    one_of(app, &PLAYERS)
}

/// Where the music is: the output device of the program that plays it (on a PC with a mixer
/// in front of the speakers, its own channel, with nothing else in it), else nowhere; and how
/// far its word for its place is ahead of the sound (s; None while no player is heard).
pub(crate) async fn music_source() -> (crate::pc_audio::Source, Option<f32>) {
    use crate::pc_audio::Source;
    let audible: Vec<String> = crate::audio_mixer::audible_apps().await.into_iter().map(|(name, _)| name).collect();
    let Some(app) = music_app(&audible).map(str::to_string) else {
        // (A player the mixer names otherwise, or doesn't see: what everything plays to.)
        return (if track().is_some_and(|t| is_music_player(&t.app)) { Source::Default } else { Source::Nothing }, None);
    };
    let (device, delay) = tokio::join!(crate::audio_mixer::app_output_device(&app), crate::audio_mixer::app_delay(&app));
    (device.map_or(Source::Default, Source::Device), Some(delay.unwrap_or(0.0)))
}

/// The playing track, as last looked up (None while nothing plays or nobody looks).
pub fn track() -> Option<Track> {
    lock(&TRACK).clone().filter(|t| t.playing)
}

/// "Back in Black — AC/DC" for the line under the emblem.
pub fn title_line() -> Option<String> {
    let t = track().filter(|t| is_music_player(&t.app))?;
    Some(if t.artist.trim().is_empty() { t.title } else { format!("{} \u{2014} {}", t.title, t.artist) })
}

/// The same while the song is new (its first seconds): the line under the emblem says what
/// began to play and then makes room again.
pub fn new_title_line() -> Option<String> {
    track().filter(|t| t.since.elapsed() < Duration::from_secs(8)).and_then(|_| title_line())
}

/// A song's title as the lyrics are filed under it: without what players add in brackets or
/// after a dash ("(Official Video)", "[Remastered 2011]", " - Live", " feat. X").
pub fn clean_title(title: &str) -> String {
    static EXTRAS: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| {
        crate::pattern::Regex::new(r"(?i)\s*[\(\[][^\)\]]*\b(official|video|audio|lyrics?|remaster(ed)?|live|version|edit|mix|explicit|feat|ft|hd|4k)\b[^\)\]]*[\)\]]|\s+-\s+(remaster(ed)?( \d{4})?|\d{4} remaster(ed)?|live.*|single version|radio edit|mono|stereo)$|\s+(feat\.?|ft\.?)\s+.*$").expect("valid title regex")
    });
    let mut t = title.to_string();
    for _ in 0..3 {
        let next = EXTRAS.replace_all(&t, "").trim().to_string();
        if next == t {
            break;
        }
        t = next;
    }
    t
}

/// The line being sung `position` seconds into the song: the last one that has begun, shown
/// from a little before its time; None before the first line and ten seconds after the last
/// one began (the song has moved on to its outro).
pub fn line_at(lines: &[Line], position: f32) -> Option<&str> {
    const EARLY: f32 = 0.25;
    let index = lines.iter().rposition(|l| l.at - EARLY <= position)?;
    // (Until the next line begins, ten seconds at most: a long break in the singing shows nothing.)
    let longest = lines[index].at + 10.0;
    (position < lines.get(index + 1).map_or(longest, |next| next.at.min(longest))).then_some(lines[index].text.as_str())
}

/// The words of the song that plays, and whether the search for them is over.
struct Words {
    song: Song,
    found: Option<Arc<Lyrics>>,
    searched: bool,
    /// They begin with another service's lines, for the picture's sake alone (`joined`).
    joined: bool,
    /// How much later than their times the words are sung, as the song's sound told: (where in the
    /// song, how much; s).
    late: Vec<(f32, f32)>,
}

static WORDS: Mutex<Option<Words>> = Mutex::new(None);

/// The lyrics for a picture that shows `shown` until now: those up to a line that stands in both,
/// after one that ends alike, and `better` from there on, so nothing jumps in the middle of a line,
/// comes twice or is missing. None where nothing has been sung yet, or no such line follows.
fn joined(shown: &Lyrics, better: &Lyrics, now: f32) -> Option<Lyrics> {
    let begun = shown.lines.iter().rposition(|l| l.at <= now + 0.3)?;
    let letters = |l: &Line| l.text.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<Vec<_>>();
    let (i, next) = (begun + 1..shown.lines.len()).find_map(|i| {
        let (before, line) = (letters(&shown.lines[i - 1]), letters(&shown.lines[i]));
        // (The two services may be seconds apart.)
        let same = |j: &usize| {
            let l = &better.lines[*j];
            l.at > now && (l.at - shown.lines[i].at).abs() < 3.0
                && letters(l).iter().zip(&line).take(6).all(|(a, b)| a == b)
                && letters(&better.lines[j - 1]).iter().rev().zip(before.iter().rev()).take(6).all(|(a, b)| a == b)
        };
        Some((i, (1..better.lines.len()).find(same)?))
    })?;
    Some(Lyrics { lines: shown.lines[..i].iter().chain(&better.lines[next..]).cloned().collect(), ..better.clone() })
}

async fn look_for(song: Song) {
    let show = |found: Option<Lyrics>, searched: bool| {
        let now = position().0;
        let late = found.as_ref().map(|l| kept_timing(&song, l)).unwrap_or_default();
        if let Some(words) = lock(&WORDS).as_mut().filter(|w| w.song == song) {
            words.searched = searched;
            // (Nothing better than what shows already: it stays as it is.)
            if words.found.as_ref().map(|l| &l.source) != found.as_ref().map(|l| &l.source) {
                let whole = words.found.take().zip(found.as_ref()).and_then(|(shown, better)| joined(&shown, better, now));
                (words.joined, words.late) = (whole.is_some(), late);
                words.found = whole.or(found).map(Arc::new);
            }
        }
    };
    let exact = || {
        let song = song.clone();
        async move { tokio::task::spawn_blocking(move || crate::lyric_source::from_sonora(&song)).await.ok().flatten() }
    };
    // (Twice more when nothing came: the network may have been away, or the service busy.)
    for wait in [0, 20, 60] {
        tokio::time::sleep(Duration::from_secs(wait)).await;
        if !lock(&WORDS).as_ref().is_some_and(|w| w.song == song) {
            return;
        }
        let mut found = exact().await;
        if found.is_none() {
            found = crate::lyric_source::find(&song, |lines| show(Some(lines), false)).await;
        }
        let tell = |found: &Option<Lyrics>| {
            let what = found.as_ref().map_or("none of this version".to_string(), |l| format!("{} lines from {}, timed by {}", l.lines.len(), l.source, if l.by_word() { "the word" } else if l.guessed() { "nobody" } else { "the line" }));
            tracing::info!("[MUSIC] Lyrics for '{}': {what}", song.title);
        };
        tell(&found);
        let source = found.as_ref().map(|l| l.source.clone());
        show(found, true);
        // (Sonora looks a song up itself as it begins: what it found is there seconds later.)
        for wait in if source.as_deref() == Some(crate::lyric_source::EXACT) { &[][..] } else { &[2, 3, 5, 10][..] } {
            tokio::time::sleep(Duration::from_secs(*wait)).await;
            if let found @ Some(_) = exact().await {
                tell(&found);
                return show(found, true);
            }
        }
        if source.is_some() {
            return;
        }
    }
}

/// What `Words::late` is kept under.
const LATE: &str = "lyrics_late";

fn late_key(song: &Song, source: &str) -> String {
    format!("{}|{source}", song.key())
}

fn kept_timing(song: &Song, lyrics: &Lyrics) -> Vec<(f32, f32)> {
    crate::kit::get(LATE, &late_key(song, &lyrics.source)).and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default()
}

#[cfg(any(windows, target_os = "linux"))]
pub(crate) fn for_export(song: &Song) -> Option<Arc<Lyrics>> {
    // (Not while better ones are still being asked for: a film keeps what it begins with.)
    lock(&WORDS).as_ref().filter(|w| w.searched && !w.joined && w.song == *song)?.found.clone().filter(|l| !l.lines.is_empty() && !l.rough())
}

/// Keep the same corrections for every frame even if another song starts. The
/// audio in a file has no speaker latency or jitter from the player's clock.
#[cfg(any(windows, target_os = "linux"))]
pub(crate) fn file_clock(song: &Song, lyrics: &Lyrics) -> impl Fn(f32) -> f32 {
    file_position(kept_shift(song), kept_timing(song, lyrics))
}

#[cfg(any(windows, target_os = "linux"))]
fn file_position(shift: Shift, late: Vec<(f32, f32)>) -> impl Fn(f32) -> f32 {
    move |t| t - late_at(&late, t) + (shift.all + shift.song) as f32 * 0.001
}

/// How much later the words are sung at `place`, by what was told before and behind it.
fn late_at(told: &[(f32, f32)], place: f32) -> f32 {
    let next = told.partition_point(|t| t.0 < place);
    match (next.checked_sub(1).map(|i| told[i]), told.get(next)) {
        (Some(a), Some(b)) => a.1 + (b.1 - a.1) * (place - a.0) / (b.0 - a.0),
        (Some(one), None) | (None, Some(&one)) => one.1,
        (None, None) => 0.0,
    }
}

/// The sound told that about `place` the words of `of` are sung `by` later than their times.
pub async fn sung_later(of: &Arc<Lyrics>, place: f32, by: f32) {
    /// How much of the song one answer stands for (s).
    const PART: f32 = 8.0;
    let place = (place / PART).round() * PART;
    let (key, told) = {
        let mut words = lock(&WORDS);
        let Some(words) = words.as_mut().filter(|w| w.found.as_ref().is_some_and(|found| Arc::ptr_eq(found, of))) else { return };
        if words.late.iter().any(|t| t.0 == place && (t.1 - by).abs() < 0.01) {
            return;
        }
        words.late.retain(|t| t.0 != place);
        words.late.insert(words.late.partition_point(|t| t.0 < place), (place, by));
        (late_key(&words.song, &of.source), serde_json::json!(words.late))
    };
    tracing::debug!("[MUSIC] About {place:.0} s the words are sung {:+.0} ms off their times", by * 1000.0);
    if let Ok(Err(e)) = tokio::task::spawn_blocking(move || crate::kit::put(LATE, &key, &told)).await {
        tracing::warn!("[MUSIC] How late the words are was not kept: {e}");
    }
}

/// How much later than their times the words are shown right now, and when that was.
static LATE_NOW: Mutex<Option<(f32, Instant)>> = Mutex::new(None);

/// How much later than their times the words are sung where the song is: it goes to what the
/// sound told a little at a time, so no word jumps or comes twice.
fn late(place: f32, running: bool) -> f32 {
    /// How much faster or slower than the song they may run meanwhile.
    const PACE: f32 = 0.12;
    let told = lock(&WORDS).as_ref().map_or(0.0, |w| late_at(&w.late, place));
    let mut now = lock(&LATE_NOW);
    let (was, since) = now.unwrap_or((told, Instant::now()));
    let step = if running { since.elapsed().as_secs_f32() * PACE } else { 0.0 };
    let is = was + (told - was).clamp(-step, step);
    *now = Some((is, Instant::now()));
    is
}

/// Sir's own shift of the words (ms, more brings them earlier): for every song, and this one's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shift {
    pub all: i32,
    pub song: i32,
}

static SHIFT: Mutex<Shift> = Mutex::new(Shift { all: 0, song: 0 });
/// When he last moved them.
static SHIFTED: Mutex<Option<Instant>> = Mutex::new(None);
const SHIFTS: &str = "lyrics_shift";
const EVERY_SONG: &str = "every song";

fn kept_shift(song: &Song) -> Shift {
    let kept = |key: &str| crate::kit::get(SHIFTS, key).and_then(|v| v.as_i64()).unwrap_or(0) as i32;
    Shift { all: kept(EVERY_SONG), song: kept(&song.key()) }
}

/// Moves the words by `ms` more (None: back to where they were timed) for the song that plays
/// or for every song, and keeps it so.
pub fn shift(ms: Option<i32>, every_song: bool) -> Result<Shift, String> {
    let key = if every_song { EVERY_SONG.to_string() } else { lock(&TRACK).as_ref().map(|t| t.song().key()).ok_or("No song is playing, Sir.")? };
    let moved = {
        let mut shift = lock(&SHIFT);
        let part = if every_song { &mut shift.all } else { &mut shift.song };
        *part = ms.map_or(0, |ms| (*part + ms).clamp(-10_000, 10_000));
        *shift
    };
    *lock(&SHIFTED) = Some(Instant::now());
    if crate::party_lyrics::is_on() {
        crate::gui::wake_lyrics();
    }
    crate::kit::put(SHIFTS, &key, &serde_json::json!(if every_song { moved.all } else { moved.song }))?;
    Ok(moved)
}

/// Whether he moved them a moment ago.
pub fn just_shifted() -> bool {
    lock(&SHIFTED).is_some_and(|at| at.elapsed() < Duration::from_secs(2))
}

/// How far the player's word for its place is ahead of the sound (s, as bits of an f32).
static DELAY: AtomicU32 = AtomicU32::new(0);

/// Where the song that can be heard is (s): by the clock, less the player's delay.
fn sounding() -> (f32, bool) {
    let mut clock = lock(&CLOCK);
    (clock.now(Instant::now()) - f32::from_bits(DELAY.load(Ordering::Relaxed)), clock.running())
}

/// Where its words are (s): the same, as much earlier as they are sung late, with Sir's own shift
/// of them.
fn position() -> (f32, bool) {
    let shift = *lock(&SHIFT);
    let (place, running) = sounding();
    (place - late(place, running) + (shift.all + shift.song) as f32 / 1000.0, running)
}

/// Which song plays, where it is (s), its lyrics, and how much later than their times its words are
/// sung there, for what listens along (`lyric_ear`).
pub fn to_hear() -> Option<(Song, f32, Arc<Lyrics>, f32)> {
    let song = lock(&TRACK).as_ref().filter(|t| t.playing && is_music_player(&t.app)).map(Track::song)?;
    let (place, running) = sounding();
    if !running {
        return None;
    }
    let words = lock(&WORDS);
    let words = words.as_ref().filter(|w| w.song == song)?;
    let (found, late) = (words.found.clone()?, late_at(&words.late, place));
    Some((song, place, found, late))
}

/// Words that he heard only later (`lyric_ear::PutBy`): kept, and shown if the song plays again.
pub async fn learnt(song: Song, lyrics: Lyrics) {
    if let Some(words) = lock(&WORDS).as_mut().filter(|w| w.song == song && w.found.as_ref().is_some_and(|found| found.source == lyrics.source)) {
        words.found = Some(Arc::new(lyrics.clone()));
    }
    let _ = tokio::task::spawn_blocking(move || crate::lyric_source::keep(&song, &lyrics)).await;
}

/// Works what was heard into `of`, if these lyrics still show (the second service's may have come
/// meanwhile, with other lines), and keeps them.
pub async fn heard(of: &Arc<Lyrics>, work_in: impl FnOnce(&mut Lyrics)) {
    let (song, lyrics) = {
        let mut words = lock(&WORDS);
        let Some(words) = words.as_mut() else { return };
        let Some(found) = words.found.as_mut().filter(|found| Arc::ptr_eq(found, of)) else { return };
        work_in(Arc::make_mut(found));
        // (The whole of the better ones is kept already.)
        if words.joined {
            return;
        }
        (words.song.clone(), Arc::clone(found))
    };
    let _ = tokio::task::spawn_blocking(move || crate::lyric_source::keep(&song, &lyrics)).await;
}

/// How long the music counts as playing after the player last made a sound.
const MUSIC_LINGERS: Duration = Duration::from_secs(6);
/// How often the player is asked where it is: while the party lyrics show (Windows tells since
/// when its answer is true, so it need not be caught moving), for the line under the emblem, and
/// for the light alone.
const ASKED_FOR_PARTY: Duration = Duration::from_millis(if cfg!(windows) { 100 } else { 35 });
const ASKED_FOR_LINE: Duration = Duration::from_millis(250);
const ASKED_FOR_LIGHT: Duration = Duration::from_millis(1500);

async fn follow() {
    tracing::debug!("[MUSIC] Following what plays");
    let mut heard_music: Option<Instant> = None;
    let mut listened: Option<Instant> = None;
    let mut search: Option<tokio::task::JoinHandle<()>> = None;
    let mut last_seen = Instant::now();
    while wanted() {
        let party = crate::party_lyrics::is_on();
        let previous = lock(&TRACK).clone();
        let read = async {
            if party {
                crate::music::lyric_player(previous.as_ref().map(|t| t.app.clone()).unwrap_or_default()).await
            } else {
                crate::music::now_playing().await
            }
        };
        // (What a quiz asks for is told by none of his windows.)
        let now = tokio::time::timeout(Duration::from_millis(800), read).await.ok().flatten().filter(|_| !crate::song_quiz::secret());
        // A missed reply while a player changes state must not flash the waiting screen.
        if party && now.is_none() && previous.is_some() && last_seen.elapsed() < ASKED_FOR_LINE {
            tokio::time::sleep(ASKED_FOR_PARTY).await;
            continue;
        }
        let mut wake = false;
        let track = now.filter(|n| !n.title.trim().is_empty()).map(|n| {
            last_seen = Instant::now();
            let since = previous.as_ref().filter(|t| t.title == n.title && t.artist == n.artist).map_or(last_seen, |t| t.since);
            let track = Track { title: n.title, artist: n.artist, app: n.app, playing: n.playing, length: n.length, since };
            let told = Told { position: n.position, playing: n.playing, rate: n.rate.unwrap_or(1.0), read: n.position_at.unwrap_or(last_seen) };
            let mut clock = lock(&CLOCK);
            let (running, place) = (clock.running(), clock.told());
            clock.hear(&track.song().key(), told);
            wake = !running && (clock.running() || place != clock.told());
            track
        });
        *lock(&TRACK) = track.clone();
        if party && (wake || previous != track) {
            crate::gui::wake_lyrics();
        }
        // Where the music is right now: the emblem listens there, and nowhere while none plays.
        if WANT_VISUALS.load(Ordering::Acquire) && listened.is_none_or(|at| at.elapsed() >= ASKED_FOR_LIGHT) {
            listened = Some(Instant::now());
            let (source, delay) = music_source().await;
            if let Some(delay) = delay.filter(|_| track.as_ref().is_some_and(|t| t.playing)) {
                DELAY.store(delay.to_bits(), Ordering::Relaxed);
            }
            // (The silence between two songs, or a rest in one, is not the end of the music: it
            // is over once nothing has played for a few seconds.)
            if source != crate::pc_audio::Source::Nothing {
                heard_music = Some(Instant::now());
            }
            if source != crate::pc_audio::Source::Nothing || heard_music.is_none_or(|at| at.elapsed() > MUSIC_LINGERS) {
                PLAYING.store(source != crate::pc_audio::Source::Nothing, Ordering::Release);
                crate::pc_audio::listen_to(crate::pc_audio::Use::Spectrum, source);
            }
        }
        let words = WANT_LYRICS.load(Ordering::Acquire);
        // (Only a music player's songs are looked up: a browser's "track" is as often a video,
        // and its title is nobody's business.)
        let mut line = None;
        // (A paused one's too: it may be the one he opened them for, or skipped to.)
        if let Some(track) = track.filter(|t| words && is_music_player(&t.app)) {
            let song = track.song();
            let new = lock(&WORDS).as_ref().is_none_or(|w| w.song != song);
            if new {
                // (A song skipped past takes its search with it: its words never come up late.)
                if let Some(old) = search.take() {
                    old.abort();
                }
                *lock(&SHIFT) = kept_shift(&song);
                *lock(&WORDS) = Some(Words { song: song.clone(), found: None, searched: false, joined: false, late: Vec::new() });
                *lock(&LATE_NOW) = None;
                search = Some(tokio::spawn(look_for(song)));
            }
            let found = lock(&WORDS).as_ref().and_then(|w| w.found.clone());
            // (Lines at guessed places are for the party lyrics alone, where he hears them right.)
            line = found.filter(|l| track.playing && !l.rough()).and_then(|l| line_at(&l.lines, position().0).map(str::to_string));
        }
        crate::hud_feel::publish_lyric_line(line);
        tokio::time::sleep(if crate::party_lyrics::is_on() { ASKED_FOR_PARTY } else if words { ASKED_FOR_LINE } else { ASKED_FOR_LIGHT }).await;
    }
    if let Some(search) = search {
        search.abort();
    }
    (*lock(&TRACK), *lock(&WORDS)) = (None, None);
    PLAYING.store(false, Ordering::Release);
    crate::pc_audio::listen_to(crate::pc_audio::Use::Spectrum, crate::pc_audio::Source::Nothing);
    crate::hud_feel::publish_lyric_line(None);
}

/// Whether lyrics were looked for and none were found for the playing track (he says so once).
pub fn none_found() -> bool {
    timed().is_some_and(|t| t.searched && t.lyrics.is_none_or(|l| l.rough()))
}

/// The song the party lyrics show (a paused one stands still), where it is (s), and its words
/// once they are found (`searched`: the search is over).
pub struct Timed {
    /// The player it plays in.
    pub app: String,
    pub title: String,
    pub artist: String,
    pub position: f32,
    pub running: bool,
    pub lyrics: Option<Arc<Lyrics>>,
    pub searched: bool,
}

pub fn timed() -> Option<Timed> {
    let t = lock(&TRACK).clone().filter(|t| is_music_player(&t.app))?;
    let song = t.song();
    let (lyrics, searched) = lock(&WORDS).as_ref().filter(|w| w.song == song).map_or((None, false), |w| (w.found.clone(), w.searched));
    let (position, running) = position();
    Some(Timed { app: t.app, title: t.title, artist: t.artist, position, running, lyrics, searched })
}

/// How the clock does, for the timing Sir can look at: the place the player last told (s), how
/// far off that the clock still is (ms), how much the sound is behind it and the words are sung
/// behind their times (ms), and the shifts.
pub fn timing() -> (f32, f32, f32, f32, Shift) {
    let late = lock(&LATE_NOW).map_or(0.0, |(by, _)| by * 1000.0);
    let clock = lock(&CLOCK);
    (clock.told(), clock.error() * 1000.0, f32::from_bits(DELAY.load(Ordering::Relaxed)) * 1000.0, late, *lock(&SHIFT))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(any(windows, target_os = "linux"))]
    #[test]
    fn party_export_clock_follows_the_recording_even_after_a_seek() {
        let clock = file_position(Shift { all: 200, song: -75 }, vec![(3.0, 0.125), (11.0, 0.625)]);
        for (t, want) in [(0.0, 0.0), (12.0, 11.5), (7.0, 6.75), (3.0, 3.0), (7.0, 6.75)] {
            assert!((clock(t) - want).abs() < 0.0001);
        }
    }

    #[test]
    fn the_line_being_sung_is_found() {
        let lines = crate::lyric_source::parse_lrc("[00:12.50] First line\n[00:17.00]Second line\n[00:21.10][01:02.00] The chorus\n");
        for (position, sung) in [
            (5.0, None),
            (12.3, Some("First line")),
            (16.7, Some("First line")),
            (16.9, Some("Second line")),
            (40.0, None),
            (63.0, Some("The chorus")),
            (80.0, None),
        ] {
            assert_eq!(line_at(&lines, position), sung, "at {position} s");
        }
    }

    /// The better lyrics come seconds after the first ones: they take over where a line begins in
    /// both, never in the middle of one.
    #[test]
    fn better_lyrics_take_over_between_two_lines() {
        let of = |lines: &[(f32, &str)]| Lyrics { lines: lines.iter().map(|(at, text)| Line { at: *at, text: text.to_string(), words: Vec::new() }).collect(), source: String::new(), placed: false };
        let shown = of(&[(10.0, "One lamp is lit"), (13.0, "Two boats go by"), (16.0, "Three bells ring out"), (19.0, "Four winds are still")]);
        let better = of(&[(11.4, "One lamp is lit,"), (14.4, "Two boats"), (15.5, "go by"), (17.3, "Three bells ring out"), (20.5, "Four winds are still")]);
        let at = |now: f32| joined(&shown, &better, now).map(|l| l.lines.iter().map(|l| l.at).collect::<Vec<_>>());
        assert_eq!(at(5.0), None, "nothing has been sung yet: all of the better ones");
        assert_eq!(at(11.0).unwrap(), [10.0, 14.4, 15.5, 17.3, 20.5]);
        assert_eq!(at(12.8).unwrap(), [10.0, 13.0, 17.3, 20.5], "the next line all but stands already");
        assert_eq!(at(19.5), None, "the last line is up: nothing follows");
        assert_eq!(joined(&shown, &of(&[(13.0, "Two boats go by"), (16.0, "Nobody rings")]), 11.0), None);
    }

    #[test]
    fn how_late_the_words_are_follows_what_the_sound_told() {
        let told = [(16.0, 0.3), (24.0, 0.1), (48.0, -0.1)];
        for (place, late) in [(0.0, 0.3), (16.0, 0.3), (20.0, 0.2), (36.0, 0.0), (48.0, -0.1), (200.0, -0.1)] {
            assert!((late_at(&told, place) - late).abs() < 1e-4, "at {place} s: {}", late_at(&told, place));
        }
        assert_eq!(late_at(&[], 5.0), 0.0);
    }

    /// What makes sound right now, what Windows' media session says, and where the emblem would
    /// listen (read only; no title is printed).
    /// `cargo test --bin jai where_the_music_is -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn where_the_music_is() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let (audible, track, source) = rt.block_on(async {
            let audible = crate::audio_mixer::audible_apps().await;
            let track = tokio::time::timeout(Duration::from_millis(1500), crate::music::now_playing()).await.ok().flatten();
            let (source, _) = music_source().await;
            (audible, track, source)
        });
        println!("making sound: {:?}", audible.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>());
        println!("media session: {}", track.map_or("none".to_string(), |t| format!("{} (playing: {}, a title: {}, its position known: {})", t.app, t.playing, !t.title.is_empty(), t.position.is_some())));
        println!("the emblem would listen to: {source:?}");
    }

    /// The emblem's ears on the music for two seconds, where `music_source` says it is: what it
    /// hears, in numbers (read only). `cargo test --bin jai the_emblem_hears -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn the_emblem_hears_the_music() {
        use crate::pc_audio::{self, Use};
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let (source, _) = rt.block_on(music_source());
        println!("listening to {source:?}");
        pc_audio::listen_to(Use::Spectrum, source);
        let (mut loudest, mut beats, mut seen) = (0.0f32, 0.0f32, [0.0f32; pc_audio::BANDS]);
        for _ in 0..40 {
            pc_audio::want(Use::Spectrum, true);
            std::thread::sleep(Duration::from_millis(50));
            let (bass, level) = pc_audio::bass_and_level();
            loudest = loudest.max(level);
            beats = beats.max(bass);
            for (s, b) in seen.iter_mut().zip(pc_audio::bands()) {
                *s = s.max(b);
            }
        }
        pc_audio::want(Use::Spectrum, false);
        pc_audio::listen_to(Use::Spectrum, pc_audio::Source::Nothing);
        println!("loudest level {loudest:.2}, strongest beat {beats:.2}, the bands at their highest {:?}", seen.map(|b| (b * 100.0) as u32));
    }

    #[test]
    fn the_music_is_what_a_player_plays_not_everything_that_sounds() {
        let apps = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        assert_eq!(music_app(&apps(&["Discord", "sonora", "firefox"])), Some("sonora"));
        assert_eq!(music_app(&apps(&["Spotify.exe"])), Some("Spotify.exe"));
        // A browser never counts (a video is no song), nor a call or a game.
        assert_eq!(music_app(&apps(&["firefox", "Discord"])), None);
        assert_eq!(music_app(&apps(&["Discord", "JAI", "javaw"])), None);
        assert_eq!(music_app(&[]), None);
        // The media session's names for them: lyrics are looked up for a player's songs only.
        assert!(is_music_player("sonora.exe") && is_music_player("Spotify.exe") && !is_music_player("firefox.exe") && !is_music_player("308046B0AF4A39CB"));
    }

    #[test]
    fn a_title_as_the_lyrics_are_filed_under_it() {
        for (raw, want) in [
            ("Back in Black", "Back in Black"),
            ("Bohemian Rhapsody (Official Video)", "Bohemian Rhapsody"),
            ("Heroes - 2017 Remaster", "Heroes"),
            ("Paranoid [Remastered 2012]", "Paranoid"),
            ("Stan feat. Dido", "Stan"),
            ("Smoke on the Water - Live", "Smoke on the Water"),
            ("(I Can't Get No) Satisfaction", "(I Can't Get No) Satisfaction"),
        ] {
            assert_eq!(clean_title(raw), want, "{raw}");
        }
    }

    #[test]
    fn sirs_shift_adds_up_and_is_kept() {
        assert_eq!(shift(Some(50), true).map(|s| s.all), Ok(50));
        assert_eq!(shift(Some(-120), true).map(|s| s.all), Ok(-70));
        let song = Song { title: "Night Lamps".into(), artist: "Max Mustermann".into(), length: Some(200.0) };
        assert_eq!(kept_shift(&song), Shift { all: -70, song: 0 });
        assert_eq!(shift(None, true).map(|s| s.all), Ok(0));
    }
}
