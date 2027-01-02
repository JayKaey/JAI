//! What Sir listened to: every song of his music player that played for half a minute, kept on this
//! PC alone ("what was the last song?", "how often have I heard this one?", "play what I listened to
//! yesterday"), and the songs he never wants to hear again, skipped as they begin.
use crate::kit::say;
use crate::music::{IndexedTrack, NowPlaying};
use crate::pattern::{re, Regex};
use crate::tools::ToolContext;
use chrono::{DateTime, Datelike, Duration as Span, Local, NaiveDate, TimeZone};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub const TOOL: &str = "music_memory";
/// The songs he never wants to hear again (`kit`).
const NEVER: &str = "never_song";
/// From here on a song counts as heard (s), or from half its length.
const COUNTS: f32 = 30.;
/// So many of them in a row are skipped at most (a list may hold nothing else).
const SKIPS: usize = 6;
/// So many songs are played of what he remembers.
const LIST: usize = 30;

/// A song that was heard: since when and for how long (s).
#[derive(Debug, Clone, PartialEq)]
struct Heard {
    title: String,
    artist: String,
    album: String,
    at: DateTime<Local>,
    secs: i64,
}

/// The song in the player.
struct On {
    song: Heard,
    app: String,
    length: Option<f32>,
    played: Duration,
    /// Since when it plays (none: it is paused).
    since: Option<Instant>,
}

#[derive(Default)]
struct State {
    db: Option<PathBuf>,
    on: Option<On>,
    /// The songs since his start, those skipped among them; the newest last.
    lately: Vec<Heard>,
    skipped: usize,
    /// Whether he writes down what he hears (`config.music_memory`).
    keeps: bool,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn with<R>(look: impl FnOnce(&mut State) -> R) -> R {
    let mut state: MutexGuard<Option<State>> = STATE.lock().unwrap_or_else(|e| e.into_inner());
    look(state.get_or_insert_with(State::default))
}

pub fn set_home(db: &str) {
    with(|s| s.db = Some(PathBuf::from(db)));
}

/// What tells two songs apart, whatever version it is: "one|metallica" of "One (Remastered 2018)".
fn key(title: &str, artist: &str) -> String {
    let first = artist.split([',', ';', '&']).next().unwrap_or_default();
    format!("{}|{}", crate::music::compact(&crate::music_lyrics::clean_title(title)), crate::music::compact(first))
}

fn named(title: &str, artist: &str) -> String {
    if artist.is_empty() { title.to_string() } else { format!("{title} by {artist}") }
}

// ------------------------------------------------------------------------ remembering ----

fn open(db: &Path) -> rusqlite::Result<rusqlite::Connection> {
    let conn = rusqlite::Connection::open(db)?;
    conn.busy_timeout(Duration::from_secs(3))?;
    conn.execute_batch("CREATE TABLE IF NOT EXISTS songs_heard (at INTEGER NOT NULL, title TEXT NOT NULL, artist TEXT NOT NULL, album TEXT NOT NULL, secs INTEGER NOT NULL); CREATE INDEX IF NOT EXISTS songs_heard_at ON songs_heard (at);")?;
    Ok(conn)
}

/// What a song that is over leaves behind: one entry for each time it played (on repeat).
fn over(state: &mut State, mut on: On, at: Instant) {
    if !state.keeps {
        return;
    }
    if let Some(since) = on.since.take() {
        on.played += at.saturating_duration_since(since);
    }
    let played = on.played.as_secs_f32();
    if played >= 2. {
        on.song.secs = played as i64;
        state.lately.push(on.song.clone());
        let more = state.lately.len().saturating_sub(40);
        state.lately.drain(..more);
    }
    let length = on.length.filter(|length| *length >= 20.);
    if played < length.map_or(COUNTS, |length| COUNTS.min(length / 2.)) {
        return;
    }
    let times = length.map_or(1, |length| ((played / length).round() as i64).clamp(1, 200));
    let Some(Ok(conn)) = state.db.as_deref().map(open) else { return };
    for time in 0..times {
        let secs = on.song.secs / times;
        let began = on.song.at.timestamp() + secs * time;
        let kept = conn.execute("INSERT INTO songs_heard (at, title, artist, album, secs) VALUES (?1, ?2, ?3, ?4, ?5)", rusqlite::params![began, on.song.title, on.song.artist, on.song.album, secs]);
        if let Err(e) = kept {
            tracing::warn!("[MUSIC] The song was not written down: {e}");
        }
    }
}

/// What the player says now. The song that ended is written down; true: the one that begins is one
/// Sir never wants to hear again.
fn note(now: Option<&NowPlaying>, at: Instant, clock: DateTime<Local>, keeps: bool) -> bool {
    let now = now.filter(|now| !now.title.trim().is_empty());
    with(|state| {
        state.keeps = keeps;
        let same = state.on.as_ref().zip(now).is_some_and(|(on, now)| on.song.title == now.title && on.song.artist == now.artist);
        if !same {
            if let Some(on) = state.on.take() {
                over(state, on, at);
            }
        }
        let Some(now) = now else { return false };
        let on = state.on.get_or_insert_with(|| On {
            song: Heard { title: now.title.clone(), artist: now.artist.clone(), album: now.album.clone(), at: clock, secs: 0 },
            app: now.app.clone(),
            length: None,
            played: Duration::ZERO,
            since: None,
        });
        on.length = now.length.or(on.length);
        // (Seen while it was paused, it begins when it plays.)
        let begins = now.playing && on.since.is_none() && on.played.is_zero();
        if let Some(since) = on.since.take() {
            on.played += at.saturating_duration_since(since);
        }
        on.since = now.playing.then_some(at);
        if !begins {
            return false;
        }
        let skip = never(&now.title, &now.artist) && state.skipped < SKIPS;
        state.skipped = if skip { state.skipped + 1 } else { 0 };
        skip
    })
}

/// Follows the music player for as long as he runs: on Linux it tells when something changes, on
/// Windows it is asked.
pub async fn watch(config: crate::config::ConfigStore) {
    if crate::platform::hands_off() || crate::platform::in_test_session() {
        return;
    }
    #[cfg(target_os = "linux")]
    let changed = {
        let changed = std::sync::Arc::new(tokio::sync::Notify::new());
        let told = changed.clone();
        let listens = std::thread::Builder::new().name("jai-songs".into()).spawn(move || {
            let rule = zbus::MatchRule::builder().msg_type(zbus::message::Type::Signal).interface("org.freedesktop.DBus.Properties").and_then(|r| r.path("/org/mpris/MediaPlayer2")).map(|r| r.build());
            let Ok(bus) = crate::kde::bus() else { return };
            let Ok(signals) = rule.and_then(|rule| zbus::blocking::MessageIterator::for_match_rule(rule, bus, Some(64))) else { return };
            for _ in signals.flatten() {
                told.notify_one();
            }
        });
        if let Err(e) = listens {
            tracing::warn!("[MUSIC] Nobody listens to the players: {e}");
        }
        changed
    };
    let mut looked = Instant::now();
    loop {
        #[cfg(target_os = "linux")]
        let told = tokio::time::timeout(Duration::from_secs(60), changed.notified()).await.is_ok();
        #[cfg(target_os = "linux")]
        if told {
            // (A new song is told in several parts.)
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        #[cfg(not(target_os = "linux"))]
        let told = false;
        #[cfg(not(target_os = "linux"))]
        tokio::time::sleep(Duration::from_secs(if nothing_banned() { 10 } else { 2 })).await;
        tokio::spawn(crate::theme_song::look());
        let remembers = config.read(|c| c.music_memory);
        // (What a quiz asks for is no song he chose.)
        if !remembers && nothing_banned() || crate::song_quiz::secret() {
            with(|s| s.on = None);
            continue;
        }
        let app = with(|s| s.on.as_ref().map(|on| on.app.clone())).unwrap_or_default();
        let now = crate::music::lyric_player(app).await;
        // (A player that was closed tells nothing: what is sure of its song is up to the last look.)
        let at = if now.is_none() && !told { looked } else { Instant::now() };
        looked = Instant::now();
        let skip = note(now.as_ref(), at, Local::now(), remembers);
        let Some(now) = now.filter(|_| skip) else { continue };
        if crate::music::asked_for(&now.title) {
            continue;
        }
        tracing::info!("[MUSIC] A song Sir never wants to hear is skipped");
        crate::music::next_in(&now.app).await;
    }
}

/// The song that plays is written down (he quits).
pub fn end() {
    with(|state| {
        if let Some(on) = state.on.take() {
            over(state, on, Instant::now());
        }
    });
}

/// The title and the artist of a song J.A.I. knows by its sound, however Whisper wrote it: one heard
/// here before, the newest first, or one with a show of its own in the party lyrics. (On 2026-12-27
/// "Hell Bent for Leather" was written "Hellband for ladder", and "Hellbound" by somebody played.)
pub(crate) fn known_song(said: &str, artist: Option<&str>) -> Option<(String, String)> {
    let heard = with(|state| {
        let rows = |conn: rusqlite::Connection| -> rusqlite::Result<Vec<(String, String)>> {
            let mut asked = conn.prepare("SELECT title, artist FROM songs_heard GROUP BY title, artist ORDER BY MAX(at) DESC")?;
            let rows = asked.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
            rows.collect()
        };
        state.db.as_deref().and_then(|db| open(db).and_then(rows).ok()).unwrap_or_default()
    });
    let shows = crate::party_shows::BY_NAME.iter().map(|(title, by)| (title.to_string(), by.to_string()));
    let by_him = |by: &str| artist.is_none_or(|a| a.is_empty() || crate::music::name_score(a, by) >= 0.78 || crate::music::compact(by).contains(&crate::music::compact(a)));
    heard.into_iter().map(|(title, by)| (crate::music_lyrics::clean_title(&title), by)).chain(shows).find(|(title, by)| crate::music::sounds_same(said, title) && by_him(by))
}

/// What was heard between `from` and `to`, the oldest first, with what plays now.
fn heard(from: DateTime<Local>, to: DateTime<Local>) -> Vec<Heard> {
    with(|state| {
        let rows = |conn: rusqlite::Connection| -> rusqlite::Result<Vec<Heard>> {
            let mut asked = conn.prepare("SELECT at, title, artist, album, secs FROM songs_heard WHERE at >= ?1 AND at < ?2 ORDER BY at")?;
            let rows = asked.query_map([from.timestamp(), to.timestamp()], |row| {
                let at = Local.timestamp_opt(row.get(0)?, 0).single().unwrap_or_default();
                Ok(Heard { at, title: row.get(1)?, artist: row.get(2)?, album: row.get(3)?, secs: row.get(4)? })
            })?;
            rows.collect()
        };
        let mut all = state.db.as_deref().and_then(|db| open(db).and_then(rows).ok()).unwrap_or_default();
        if let Some(on) = state.on.as_ref().filter(|on| on.song.at >= from && on.song.at < to) {
            let played = on.played + on.since.map_or(Duration::ZERO, |since| since.elapsed());
            if played.as_secs_f32() >= COUNTS {
                all.push(Heard { secs: played.as_secs() as i64, ..on.song.clone() });
            }
        }
        all
    })
}

// ------------------------------------------------------------------------- never again ----

fn nothing_banned() -> bool {
    crate::kit::list(NEVER).is_empty()
}

/// Whether Sir never wants to hear it: the song (named without its artist, whoever's it is), or anything
/// of its artist.
fn never(title: &str, artist: &str) -> bool {
    let (song, named, whole) = (key(title, artist), key(title, ""), key("", artist));
    crate::kit::list(NEVER).iter().any(|(kept, ..)| *kept == song || [&named, &whole].contains(&kept) && kept.len() > 1)
}

/// What stands on that list, as he names it.
fn banned() -> Vec<(String, String)> {
    crate::kit::list(NEVER).into_iter().map(|(key, value, _)| (key, value["name"].as_str().unwrap_or_default().to_string())).collect()
}

// ------------------------------------------------------------------------ what he asks ----

/// The day a moment belongs to: his ends at five in the morning.
pub(crate) fn his_day(at: DateTime<Local>) -> NaiveDate {
    (at - Span::hours(5)).date_naive()
}

/// The stretch of time he means ("yesterday", "last night", "this week"; "": all there is), and how
/// it is told. (His day ends at five in the morning.)
pub(crate) fn stretch(words: &str, now: DateTime<Local>) -> Option<(DateTime<Local>, DateTime<Local>, String)> {
    let words = words.trim();
    let today = his_day(now);
    let at = |day: NaiveDate, hour: u32| Local.from_local_datetime(&day.and_hms_opt(hour, 0, 0)?).earliest();
    let whole = |from: NaiveDate, to: NaiveDate, told: &str| Some((at(from, 5)?, at(to + Span::days(1), 5)?, told.to_string()));
    if words.is_empty() {
        let first = with(|s| s.db.as_deref().and_then(|db| open(db).ok()).and_then(|conn| conn.query_row("SELECT MIN(at) FROM songs_heard", [], |row| row.get::<_, Option<i64>>(0)).ok().flatten()));
        let since = first.and_then(|at| Local.timestamp_opt(at, 0).single()).unwrap_or(now);
        let told = if since.date_naive() == now.date_naive() { "today".to_string() } else if since.year() == now.year() { since.format("since %-d %B").to_string() } else { since.format("since %B %Y").to_string() };
        return Some((since - Span::seconds(1), now + Span::seconds(1), told));
    }
    // ("In the last hour", "in den letzten drei Stunden".)
    static HOURS: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:in|over|during) )?(?:the |den |der )?(?:last|past|letzten?) (?:(?P<n>\S+) )?(?:hours?|stunden?)$"));
    if let Some(c) = HOURS.captures(words) {
        let n = c.name("n").map_or(Some(1.), |n| crate::reminders::number(n.as_str())).filter(|n| (0.5..=48.).contains(n))?;
        let told = if n == 1. { "in the last hour".to_string() } else { format!("in the last {n} hours") };
        return Some((now - Span::minutes((n * 60.) as i64), now + Span::seconds(1), told));
    }
    let monday = today - Span::days(today.weekday().num_days_from_monday() as i64);
    let has = |any: &[&str]| any.iter().any(|w| words.contains(w));
    // ("Yesterday evening", "this morning": a part of the day.)
    let day = if has(&["yesterday", "gestern", "last night", "letzte nacht"]) { today - Span::days(1) } else { today };
    let part = [
        (&["morning", "früh", "heute morgen", "gestern morgen", "vormittag"][..], 5, 12, "morning"),
        (&["afternoon", "nachmittag"], 12, 18, "afternoon"),
        (&["evening", "tonight", "last night", "yesterday night", "abend", "letzte nacht"], 18, 29, "evening"),
    ];
    if let Some((_, from, to, name)) = part.iter().find(|(said, ..)| has(said)) {
        let from = at(day, *from)?;
        let to = if *to > 24 { at(day + Span::days(1), *to - 24)? } else { at(day, *to)? };
        let told = match (day == today, *name) {
            (true, name) => format!("this {name}"),
            (false, "evening") => "last night".to_string(),
            (false, name) => format!("yesterday {name}"),
        };
        return Some((from, to, told));
    }
    if has(&["this week", "diese woche", "dieser woche"]) {
        return whole(monday, today, "this week");
    }
    if has(&["this month", "diesen monat", "diesem monat"]) {
        return whole(today.with_day(1)?, today, "this month");
    }
    if has(&["this year", "dieses jahr", "diesem jahr"]) {
        return whole(today.with_ordinal(1)?, today, "this year");
    }
    if let Some((from, to, told)) = by_name(words, today) {
        return whole(from, to, &told);
    }
    // (A month alone, "August", stands behind "in" there.)
    match crate::weather_history::parse_when(&format!("was {words}"), today).or_else(|| crate::weather_history::parse_when(&format!("was in {words}"), today))? {
        crate::weather_history::When::Range { from, to, label } => whole(from, to, &if label.starts_with("last") || label.starts_with("this") { label } else { format!("in {label}") }),
        crate::weather_history::When::Day(day) if day > today => None,
        crate::weather_history::When::Day(day) if day == today => whole(day, day, "today"),
        crate::weather_history::When::Day(day) if day == today - Span::days(1) => whole(day, day, "yesterday"),
        crate::weather_history::When::Day(day) => whole(day, day, &day.format("on %A, %-d %B").to_string()),
    }
}

/// A time that has a name of its own: "last summer", "winter 2025", "Christmas", "the last ten days", "last weekend",
/// "2025".
pub(crate) fn by_name(words: &str, today: NaiveDate) -> Option<(NaiveDate, NaiveDate, String)> {
    static NAMED: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:(?:in|from|of|over|during|at|on|im|vom|aus|von|an|zu) )?(?:(?:the|this|der|dem|den|diese[nrms]?) )?(?:(?P<last>last|letzte[nrms]?|vergangene[nrms]?) )?",
            r"(?:(?P<spring>spring|frühling|frühjahr)|(?P<summer>summer|sommer)|(?P<autumn>autumn|fall|herbst)|(?P<winter>winter)|(?P<xmas>christmas|xmas|weihnachten)|(?P<eve>new years eve|silvester)|(?P<easter>halloween))(?: (?:of )?(?P<year>20\d\d))?$"
        ))
    });
    static YEAR: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:in|from|of|aus|von|im jahr) )?(20\d\d)$"));
    static LAST: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:in|from|of|over|aus|von) )?(?:the |den )?(?:last|past|letzten) (?P<n>\S+) (?:(?P<days>days|tagen?)|(?P<weeks>weeks|wochen)|months|monaten?)$"));
    static WEEKEND: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:from|on|at|over|during|vom|am) )?(?:(?:the|this|das) )?(?:(?P<last>last|letzte[ns]?) )?(?:weekend|wochenende)$"));
    let day = NaiveDate::from_ymd_opt;
    if let Some(c) = YEAR.captures(words) {
        let year = c[1].parse().ok()?;
        return Some((day(year, 1, 1)?, day(year, 12, 31)?, format!("in {year}")));
    }
    if let Some(c) = LAST.captures(words) {
        let n = crate::reminders::number(&c["n"]).filter(|n| (1.0..=400.0).contains(n))? as i64;
        let (days, unit) = if c.name("days").is_some() { (n, "days") } else if c.name("weeks").is_some() { (7 * n, "weeks") } else { (30 * n, "months") };
        return Some((today - Span::days(days - 1), today, format!("in the last {n} {unit}")));
    }
    if let Some(c) = WEEKEND.captures(words) {
        let since = i64::from((today.weekday().num_days_from_monday() + 2) % 7);
        let saturday = today - Span::days(if c.name("last").is_some() && since < 2 { since + 7 } else { since });
        return Some((saturday, saturday + Span::days(1), if since < 2 && c.name("last").is_none() { "this weekend" } else { "last weekend" }.into()));
    }
    let c = NAMED.captures(words)?;
    let seasons = [("spring", 3), ("summer", 6), ("autumn", 9), ("winter", 12)];
    let season = seasons.into_iter().find(|(name, _)| c.name(name).is_some());
    let begins = |year: i32| match season {
        Some((_, month)) => day(year, month, 1),
        None if c.name("xmas").is_some() => day(year, 12, 24),
        None if c.name("eve").is_some() => day(year, 12, 31),
        None => day(year, 10, 31),
    };
    let ends = |from: NaiveDate| match season {
        Some(_) => Some(from.checked_add_months(chrono::Months::new(3))? - Span::days(1)),
        None => Some(from + Span::days(if c.name("xmas").is_some() { 2 } else if c.name("eve").is_some() { 1 } else { 0 })),
    };
    let year = match c.name("year") {
        Some(year) => year.as_str().parse().ok()?,
        None => {
            // (The newest that has begun; "last summer", said in summer, and "last Christmas", said at Christmas, the one before.)
            let newest = if begins(today.year())? <= today { today.year() } else { today.year() - 1 };
            let still = c.name("last").is_some() && today <= ends(begins(newest)?)? + Span::days(if season.is_some() { 0 } else { 14 });
            newest - i32::from(still)
        }
    };
    let from = begins(year)?;
    let told = match season {
        Some(("winter", _)) => format!("in the winter of {year}/{:02}", (year + 1) % 100),
        Some((name, _)) => format!("in the {name} of {year}"),
        None => format!("at {} {year}", if c.name("xmas").is_some() { "Christmas" } else if c.name("eve").is_some() { "New Year's Eve" } else { "Halloween" }),
    };
    Some((from, ends(from)?, told))
}

/// The days he means, for what is kept by the day ("yesterday", "last month"), and how they are told.
/// None for a part of one ("yesterday evening").
pub(crate) fn days(words: &str, now: DateTime<Local>) -> Option<(NaiveDate, NaiveDate, String)> {
    let (from, to, told) = stretch(words, now)?;
    // (His day ends at five in the morning.)
    (to - from > Span::hours(22)).then(|| (from.date_naive(), (to - Span::hours(6)).date_naive(), told))
}

/// How often each was heard, the most first: its name, whose it is, how often, how long (s).
fn most(rows: &[Heard], of: &str) -> Vec<(String, String, usize, i64)> {
    let mut all: std::collections::HashMap<String, (String, String, usize, i64)> = Default::default();
    for row in rows {
        let first = row.artist.split([',', ';']).next().unwrap_or_default().trim().to_string();
        let (key, name, by) = match of {
            "artist" => (crate::music::compact(&first), first, String::new()),
            "album" => (crate::music::compact(&row.album), row.album.clone(), first),
            _ => (key(&row.title, &row.artist), crate::music_lyrics::clean_title(&row.title), row.artist.clone()),
        };
        if name.is_empty() {
            continue;
        }
        let entry = all.entry(key).or_insert((name, by, 0, 0));
        (entry.2, entry.3) = (entry.2 + 1, entry.3 + row.secs);
    }
    let mut all: Vec<_> = all.into_values().collect();
    all.sort_by(|a, b| (b.2, b.3).cmp(&(a.2, a.3)).then_with(|| a.0.cmp(&b.0)));
    all
}

/// The songs heard last, the latest first: (its name, whose it is).
pub fn last_heard(count: usize) -> Vec<(String, String)> {
    let now = Local::now();
    let mut all: Vec<(String, String)> = Vec::new();
    for song in heard(now - chrono::Duration::days(14), now).into_iter().rev() {
        let one = (crate::music_lyrics::clean_title(&song.title), song.artist);
        if !all.contains(&one) {
            all.push(one);
        }
        if all.len() >= count {
            break;
        }
    }
    all
}

/// The songs of the last month by how often they were heard: (its name, "12 times").
pub fn most_heard(count: usize) -> Vec<(String, String)> {
    let now = Local::now();
    most(&heard(now - chrono::Duration::days(30), now), "song").into_iter().take(count).map(|(name, _, often, _)| (name, times(often))).collect()
}

fn times(n: usize) -> String {
    match n {
        1 => "once".into(),
        2 => "twice".into(),
        n => format!("{n} times"),
    }
}

/// Songs to play from what he remembers, each once: in which order, `run` says.
fn from_memory(rows: &[Heard]) -> Vec<IndexedTrack> {
    let mut seen = std::collections::HashSet::new();
    let mut songs = Vec::new();
    for row in rows {
        if seen.insert(key(&row.title, &row.artist)) && !never(&row.title, &row.artist) {
            songs.push((row.title.clone(), row.artist.clone()));
        }
    }
    crate::music::in_library(&songs)
}

/// Songs of his he has not heard for a month, mixed: what he heard often enough before that; until he remembers so far
/// back, any of his songs.
fn not_lately(now: DateTime<Local>) -> Vec<IndexedTrack> {
    let lately: std::collections::HashSet<String> = heard(now - Span::days(30), now).iter().map(|row| key(&row.title, &row.artist)).collect();
    let long_ago = most(&heard(now - Span::days(3650), now - Span::days(30)), "song");
    let mut songs: Vec<IndexedTrack> = crate::music::in_library(&long_ago.iter().take(200).map(|(title, artist, ..)| (title.clone(), artist.clone())).collect::<Vec<_>>());
    if songs.len() < 10 {
        songs = crate::music::indexed_tracks();
    }
    songs.retain(|song| !lately.contains(&key(&song.title, &song.artist)) && !never(&song.title, &song.artist));
    mixed(songs)
}

/// Whether a phrase is a time and nothing besides ("the earthquake today" is a subject, "Friday the 13th" a film).
pub(crate) fn only_a_time(s: &str) -> bool {
    static WORDS: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(
            concat!(
                r"^(?:(?:the|of|on|in|at|from|this|last|past|before|day|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|few|couple|days|weeks?|months?|years?|hours?|minutes?|weekend|morning|afternoon|evening|night|noon|today|yesterday",
                r"|spring|summer|autumn|fall|winter|christmas|xmas|eve|new|easter|halloween|\d{{1,4}}(?:st|nd|rd|th|\.)?|{}|(?:mon|tues|wednes|thurs|fri|satur|sun)day|der|den|die|das|dem|vom|am|im|an|letzte[nrms]?|diese[nrms]?|vorige[nr]?",
                r"|woche|monat|jahr|jahres|tag|tagen?|wochen|monaten?|wochenende|heute|gestern|vorgestern|früh|morgen|vormittag|nachmittag|abend|nacht|frühling|frühjahr|sommer|herbst|weihnachten|ostern|silvester",
                r"|montag|dienstag|mittwoch|donnerstag|freitag|samstag|sonntag)(?: |$))+$"
            ),
            crate::weather_history::MONTHS
        ))
    });
    WORDS.is_match(s) && !s.contains("friday the 13th") && !s.contains("freitag der 13")
}

/// A time behind what is said ("… yesterday", "… last Friday", "… this week"): the words before it, and it.
pub(crate) fn with_time(s: &str) -> Option<(String, String)> {
    const DAY: &str = r"(?:mon|tues|wednes|thurs|fri|satur|sun)day|montag|dienstag|mittwoch|donnerstag|freitag|samstag|sonntag";
    static WHEN: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(
            r"^(?P<rest>.+?)(?: (?:so far|bisher))?(?: (?:on|in|over|during|from|am|an|im|in der|von))? (?P<when>(?:today|yesterday|heute|gestern)(?: (?:morning|afternoon|evening|night|früh|morgen|vormittag|nachmittag|abend|nacht))?|tonight|the day before yesterday|vorgestern|last (?:night|week|month|year|{DAY})|this (?:morning|afternoon|evening|week|month|year)|(?:{DAY})|\w+ days ago|vor \w+ tagen|(?:diese[rnms]?|letzte[rnms]?) (?:woche|monat|jahr|nacht))(?: so far| bisher)?$"
        ))
    });
    // ("Last summer", "in the last ten days", "at Christmas", "in 2025": `by_name`. A bare "Christmas" may be a song's.)
    static NAMED: LazyLock<Regex> = LazyLock::new(|| {
        const ONE: &str = "(?:spring|summer|autumn|fall|winter|christmas|xmas|halloween|new years eve|weekend|frühling|sommer|herbst|weihnachten|silvester|wochenende)";
        re(&format!(
            r"^(?P<rest>.+?) (?P<when>(?:(?:on|in|over|during|from|at|an|am|im|von) )?(?:(?:last|this|letzte[nrms]?|diese[nrms]?) {ONE}|(?:the |den )?(?:last|past|letzten) \w+ (?:days|weeks|months|tagen?|wochen|monaten?)|(?:the |den |der )?(?:last|past|letzten?) (?:\w+ )?(?:hours?|stunden?)|{ONE} 20\d\d)|(?:over|during|at|on|in|an|zu|im|am) (?:(?:the )?{ONE}|20\d\d))$"
        ))
    });
    // ("The song Last Christmas": its title.)
    let titled = |c: &regex::Captures| [" the song", " the track", " das lied", " the movie", " the film", " den film"].iter().any(|thing| c["rest"].ends_with(thing));
    let c = WHEN.captures(s).or_else(|| NAMED.captures(s).filter(|c| !titled(c)))?;
    Some((c["rest"].to_string(), c["when"].to_string()))
}

/// `s`: the fast path's normalised phrase ("whats the last song").
pub fn command(s: &str) -> Option<Value> {
    // ("My song of the year", "my favourite band this month": the one he heard the most. Without a time it is a matter of taste.)
    static OF_THE_YEAR: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?P<ask>(?:whats|whos|what (?:is|are|was|were)|who (?:is|are|was|were)|which (?:is|are|was|were)|play|play me|was (?:ist|sind|war|waren)|wer (?:ist|sind|war|waren)|spiele?) (?:my|meine?n?)) (?:(?:(?P<top>top(?: \w+)?)|number one|favou?rite|best|liebste[nrs]?|bestes?|besten)[ -])?(?:lieblings)?(?P<of>songs?|tracks?|music|artists?|bands?|singers?|albums?|alben|lied(?:er)?|künstler|sänger)(?: (?:of the year|des jahres)|(?P<when> (?:so far |of )?(?:this|last|dieses|diesen|letztes|letzten) (?:year|month|week|jahr|monat)))$")
    });
    let plain = OF_THE_YEAR.captures(s).map(|c| {
        let when = c.name("when").map_or(crate::look_back::of_the_year(Local::now().date_naive()), |when| when.as_str().trim_start().trim_start_matches("of "));
        format!("{} {} {} {when}", &c["ask"], c.name("top").map_or("top", |top| top.as_str()), c["of"].replace("alben", "albums"))
    });
    known(plain.as_deref().unwrap_or(s))
}

/// … in the words he reads it by.
fn known(s: &str) -> Option<Value> {
    // (THIS: the song that plays.)
    const THIS: &str = r"(?:(?:this|that|the|diese[ns]?|das|den) (?:song|track|tune|one|lied|titel|stück)|this|that|it|es|das)";
    static LAST: LazyLock<[Regex; 3]> = LazyLock::new(|| {
        [
            r"^(?:whats|what|which|what is|what was|which was)(?: was| is)? (?:the|that) (?:last|previous) (?:song|track|one|tune)(?: (?:i|you|we) (?:heard|listened to|played)| that (?:played|was playing)| called)?$|^(?:what|which)(?: song| track| tune)? (?:was|did you play|did i hear|did we hear|came|played|ran)(?: (?:that|it|playing|on|the song))? (?:just(?: now)?|just before|before(?: (?:this|that|it)(?: (?:one|song|track))?)?)$|^what was (?:the (?:song|track|one) before(?: (?:this|that|it)(?: (?:one|song|track))?)?|that (?:song|track) (?:just(?: now)?|just before|before))$".to_string(),
            r"^(?:was|wie|welches)(?: war| hieß| heißt)? (?:das|der) (?:letzte|vorige|vorherige) (?:lied|song|titel)(?: (?:nochmal|noch))?$|^(?:was|welches lied|welcher song) (?:lief|war|kam)(?: das)? (?:davor|vorher|vorhin|zuletzt|gerade eben|eben)$|^(?:was|wie hieß) (?:war )?das (?:lied|der song) (?:davor|vorher|vorhin|eben)$".to_string(),
            // ("What was that song an hour ago?")
            r"^(?:what|which)(?: song| track)? (?:was|played|did i (?:hear|listen to)|did you play)(?: (?:that song|that track|that|it|the song))?(?: playing| on)? (?:about |around )?(?P<n>an?|half an|\w+)(?P<more> and a half)? (?P<unit>hours?|minutes?) ago$|^(?:was|welches lied) lief vor (?:etwa |ungefähr )?(?P<n2>\w+(?: halben)?) (?P<unit2>stunden?|minuten?)$".to_string(),
        ]
        .map(|way| re(&way))
    });
    static COUNT: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^how (?:often|many times) (?:have|did|do) i (?:already )?(?:listen(?:ed)? to|hear[d]?|play(?:ed)?) (?P<en>.+?)(?: already)?$|^wie oft (?:habe|hab|höre) ich (?P<de>.+?)(?: schon)?(?: (?:gehört|angehört|gespielt))?$")
    });
    static SINCE: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^when did i (?:(?P<l>last|first) )?(?:hear|listen to|play) (?P<en>.+?)(?: for the (?P<l2>first|last) time)?$|^since when do i know (?P<en2>.+)$|^wann (?:habe|hab) ich (?P<de>.+?) (?:zum (?P<l3>ersten|letzten)(?: mal)?|(?P<l4>zuletzt|zuerst)) (?:gehört|angehört)$")
    });
    static TOP: LazyLock<[Regex; 2]> = LazyLock::new(|| {
        const OF: &str = "(?P<of>songs?|tracks?|music|artists?|bands?|singers?|musicians?|albums?|lied(?:er)?|künstler|interpreten?|musiker)";
        [
            re(&format!(r"^(?:(?:whats|whos|what is|what are|what was|what were|who is|who are|who was|who were|which is|which are|which was|which were|was ist|was sind|was war|was waren|wer ist|wer sind|wer war|wer waren|welches ist|welches war) (?:my|mein[e]?)|(?:show|tell|give|list|zeig|nenn)(?: me| mir)? (?:my|meine?)) (?:most (?:played|heard|listened(?: to)?)|top(?: \w+)?|meist(?:gehörte|gespielte)[nrs]?) {OF}$")),
            re(&format!(r"^(?:(?:which|what) {OF}|who|what) (?:do|did|have) i (?:play(?:ed)?|listen(?:ed)?(?: to)?|hear[d]?) (?:the )?most(?: often)?$|^(?:welche[nrs]? (?P<of2>lied|lieder|song|songs|band|bands|künstler|album|alben|musik)|wen|was) (?:höre|spiele|habe) ich am (?:meisten|häufigsten|öftesten)(?: gehört| gespielt)?$")),
        ]
    });
    static HEARD: LazyLock<[Regex; 3]> = LazyLock::new(|| {
        [
            re(r"^(?:what|which)(?: songs?| music| tracks?| kind of music)? (?:did|have|was) i (?:listen(?:ed|ing)?(?: to)?|hear[d]?)$|^(?:what|which) (?:songs?|music|tracks?) (?:did|have) i play(?:ed)?$|^(?:what|which) (?:songs?|music|tracks?) (?:was|were) (?:playing|on|that)$|^what was playing$|^(?:show|list)(?: me)? (?:the|my|all the) (?:songs?|music|tracks)(?: that)? i (?:heard|listened to|played)$"),
            re(r"^(?:show|open|list|give|whats|what is)(?: me)? (?:(?:my|the) )?(?:listening|music|song|playback) history$|^(?:zeig|öffne)(?: mir)? (?:meinen? |den )?(?:musik|hör|lieder)verlauf$"),
            // ("Was lief heute gut?" asks about his day.)
            re(r"^(?:was|welche (?:lieder|songs|musik)) (?:habe|hab) ich(?P<when>(?: .+)?) (?:gehört|angehört)$|^was lief(?P<when2> (?:(?:vor)?gestern|heute)(?: (?:morgen|früh|vormittag|mittag|nachmittag|abend|nacht))?| (?:letzte|diese)[nrs]? \w+)$"),
        ]
    });
    static TIME: LazyLock<[Regex; 2]> = LazyLock::new(|| {
        [
            re(r"^how (?:long|much)(?: music| time)? (?:did|have) i (?:listen(?:ed)?(?: to)?|hear[d]?|play(?:ed)?|spen[dt])(?: (?:listening )?(?:to )?(?P<what>music|songs))?$"),
            re(r"^wie (?:lange|viel)(?: musik)? (?:habe|hab) ich(?P<when>(?: .+?)?)(?: musik)? gehört$"),
        ]
    });
    static PLAY: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:play|put on|spiele?)(?: me| mir)? (?:(?P<top>(?:my |the |some of my |meine? )?(?:most (?:played|heard|listened(?: to)?)(?: (?:songs?|tracks?|music))?|top (?:\w+ )?(?:songs?|tracks?|lied(?:er)?)|favou?rites?(?: (?:songs?|tracks?|music))?|(?:meistgehörten|meistgespielten|liebsten) (?:lieder|songs)|lieblings(?:lieder|songs|musik)))",
            r"|(?P<heard>(?:the (?:songs?|music) (?:from|of)|what|the (?:songs|music)(?: that)?|was|die (?:lieder|musik|songs) von)(?: i| ich)?(?: (?:listened to|heard|played|gehört habe))?)",
            r"|(?P<old>(?:something|songs?|music|a song|some songs)(?: that)? i (?:havent|have not) (?:heard|listened to|played) (?:in|for) (?:a (?:long )?while|ages|a long time|months|weeks|some time)|an? old (?:favou?rite|song i like)|something old i (?:like|love)|(?:etwas|was|lieder)(?: das| die)? ich (?:schon )?(?:lange|ewig) nicht (?:mehr )?gehört habe))$"
        ))
    });
    static AGAIN: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(r"^(?:play|repeat|spiele?) {THIS} (?P<n>two|three|four|five|six|ten|\d+|zwei|drei|vier|fünf|zehn)(?: more)? ?(?:times|mal)(?: in a row| hintereinander)?$|^(?:play|repeat|spiele?) {THIS} (?P<twice>(?:again|once more|noch ?mal)(?: when (?:its|it is) (?:over|done|finished)| after(?: (?:this|that))?| danach)|twice|(?:one more|noch ein) (?:time|mal))$"))
    });
    static LIKE: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(r"^(?:play|put on|spiele?|give me)(?: me| mir)? (?:something|some|more|songs?|music|anything|etwas|was|mehr|lieder)(?: (?:songs?|music|tracks?|lieder))?(?: (?:else|more))? (?:(?:like|similar to|wie) {THIS}|similar|ähnliches|von der art)$|^(?:more like this|something similar|similar (?:songs|music)(?: please)?|(?:etwas|was) ähnliches)$"))
    });
    static MORE: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:play|put on|spiele?)(?: me| mir)? (?:(?:some |a bit )?(?:more|something else|another (?:song|one)|mehr|noch (?:etwas|was|ein lied)) (?:from|by|of|von) (?:this|that|the same|these|diese[rnm]?|der gleichen|dem gleichen) (?P<by>artist|band|singer|guys?|musician|künstler|sänger(?:in)?)|(?:more|something else|another (?:song|one)|mehr|noch (?:etwas|was)) (?:by|from|of|von) (?:them|him|her|ihnen|ihm|denen)|(?P<album>(?:the (?:whole|entire|full|rest of the|rest of this)|this|the|that|das ganze|dieses|das) album(?: (?:this (?:song )?is (?:from|on)|this (?:song )?comes from))?))$")
    });
    // ("That stupid song": he points at one.)
    static THAT_ONE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?P<this>this|that|dies\w*)|the|das|den) (?P<how>.+ )?(?:song|track|tune|one|lied|titel|stück|music|musik)$"));
    static NEVER_AGAIN: LazyLock<[Regex; 3]> = LazyLock::new(|| {
        [
            re(&format!(r"^(?:(?:please )?(?:never|dont|do not)(?: ever)? play|i (?:never|dont|do not)(?: ever)? (?:want|wanna)(?: to)? hear|i (?:cant|can not|cannot) (?:hear|stand)|stop playing|always skip|(?:ban|block|blacklist)) (?:(?P<this>{THIS})|(?P<by>(?:anything|something|songs|music|any songs|any music) (?:by|from|of) .+?)|(?P<name>.+?))(?P<ever> (?:ever again|again|any ?more|any longer|for good|ever))?$")),
            re(&format!(r"^skip {THIS} (?:every ?time|whenever|each time|always)(?: (?:it|that) (?:comes(?: (?:on|up))?|plays|is on))?$|^i (?:hate|cant stand) {THIS} (?:so |and )?(?:never|dont)(?: ever)? play it(?: ever)?(?: again| any ?more)?$")),
            re(&format!(r"^(?:spiele?|ich (?:will|möchte)) (?:(?P<this>{THIS})|(?P<name>.+?)) (?:nie(?:mals)? (?:wieder|mehr)|nicht (?:mehr|wieder))(?: hören| spielen| abspielen)?$|^{THIS} nie (?:wieder|mehr)(?: spielen| hören)?$")),
        ]
    });
    static ALLOW: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(r"^(?:you (?:may|can) play|allow|unban|unblock|dont skip|do not skip|stop skipping|du darfst|erlaube) (?:(?P<this>{THIS})|(?P<name>.+?))(?P<again> (?:again|any ?more|wieder(?: spielen)?))?$"))
    });
    static BANNED: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:which|what) (?:songs?|music|artists?)(?: (?:do|did|are|have))? (?:you|i)(?: (?:always|never|not))? (?:skip|play|ban|banned|block|blocked|skipping|banned)$|^(?:show|list)(?: me)? (?:the |my )?(?:banned|blocked|skipped) (?:songs|music|artists)$|^welche (?:lieder|songs) (?:spielst|überspringst) du (?:nie|nicht)(?: mehr)?$")
    });
    static HAVE: LazyLock<[Regex; 2]> = LazyLock::new(|| {
        [
            re(r"^how (?:many|much) (?:songs|tracks|music)(?: (?:do i|i)? ?have| are there(?: in my library)?)?(?: (?:by|from|of) (?P<who>.+?))?(?: do i have| have i(?: got)?| in my library)?$|^wie viele (?:lieder|songs) (?:habe ich(?: von (?P<who2>.+))?|von (?P<who3>.+) habe ich)$"),
            re(r"^(?:which|what) (?:songs|tracks|albums) (?:(?:by|from|of) (?P<who>.+?) (?:do i have|have i got)|do i have (?:by|from|of) (?P<who2>.+))$|^(?:do i|have i|habe ich)(?: have| got)? (?:any|anything|something|any songs|any music|songs|music|was|etwas|lieder|songs|musik)(?: (?:by|from|of|von))? (?P<who3>.+)$|^(?:show|list)(?: me)? (?:all )?(?:the |my )?(?:songs|tracks|music) (?:by|from|of) (?P<who4>.+)$|^welche (?:lieder|songs) (?:habe ich )?von (?P<who5>.+?)(?: habe ich)?$"),
        ]
    });
    static FORGET: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:forget|clear|delete|erase|wipe) (?:what i (?:listened to|heard|have listened to)|(?:my |the )?(?:listening|music|song|playback) history|all (?:the )?songs i (?:heard|listened to))$|^(?:vergiss|lösche?) (?:was ich gehört habe|(?:meinen? |den )?(?:musik|hör)verlauf)$")
    });
    static KEEPS: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?P<off>(?:stop|dont|do not|no longer) (?:remember(?:ing)?|track(?:ing)?|record(?:ing)?|log(?:ging)?|writ(?:e|ing) down))? ?(?:remember |track |keep track of )?(?:what i (?:listen to|hear|play)|(?:my|the) (?:music|songs)(?: i (?:listen to|hear|play))?)(?: again)?$")
    });
    let args = |action: &str| json!({ "action": action });
    let known = |name: &str| crate::music::called(name).is_some();
    // ("Never play Thunderstruck again" of a song he doesn't have: what "play Thunderstruck" would look for.)
    let asked = |name: &str| {
        static SO: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:please )?(?:never|dont|do not)(?: ever)? play .+ (?:again|any ?more)|spiele? .+ (?:nie(?:mals)? (?:wieder|mehr)|nicht (?:mehr|wieder)))$"));
        // ("Never play the radio again": "play radio" is no song's name either.)
        let bare = ["the ", "my ", "this ", "that ", "these ", "those ", "das ", "den ", "die ", "dieses ", "diesen ", "diese ", "mein ", "meine "].iter().find_map(|the| name.strip_prefix(the)).unwrap_or(name);
        let song = bare.contains(' ') || crate::intents::lone_song(&format!("play {bare}")).is_some();
        SO.is_match(s) && song && !THAT_ONE.is_match(name) && crate::brain::asked_of(&format!("play {name}")).is_some_and(|asked| asked.call.contains("\"song_name\""))
    };
    // ("Shape of You", "anything by Queen": the song or the artist named; None: nothing he knows.)
    let whom = |what: &str| -> Option<Value> {
        static BY: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:anything|something|songs|music|any songs|any music|lieder|musik|etwas) (?:by|from|of|von) |the (?:band|artist|singer) )(?P<by>.+)$"));
        if let Some(c) = BY.captures(what) {
            return Some(json!({ "artist": &c["by"] }));
        }
        let what = ["the song ", "the track ", "das lied ", "den song "].iter().find_map(|lead| what.strip_prefix(lead)).map(|name| (name, true)).unwrap_or((what, false));
        let (song, by) = what.0.rsplit_once(" by ").or_else(|| what.0.rsplit_once(" von ")).filter(|(song, _)| what.1 || known(song)).map_or((what.0, None), |(song, by)| (song, Some(by)));
        (what.1 || by.is_some() || known(song) || asked(song) || never(song, "")).then(|| json!({ "song": song, "artist": by }))
    };
    let with = |mut told: Value, more: Value| {
        for (key, value) in more.as_object().into_iter().flatten().filter(|(_, value)| !value.is_null()) {
            told[key] = value.clone();
        }
        told
    };
    if let Some(c) = NEVER_AGAIN.iter().find_map(|way| way.captures(s)) {
        let group = |name: &str| c.name(name).map(|m| m.as_str());
        // (Without the song's own name: "stop playing Never Gonna Give You Up" is for now.)
        // ("The song On The Road Again" is one he has, or may be one: "again" is then its name's.)
        let has = |name: &str| known(["the song ", "the track ", "das lied ", "den song "].iter().find_map(|lead| name.strip_prefix(lead)).unwrap_or(name));
        let whole = group("name").zip(group("ever")).map(|(name, ever)| format!("{name}{ever}")).filter(|whole| has(whole));
        let name = whole.as_deref().or(group("name"));
        let ever = whole.is_none() && group("ever").is_some() && name.is_none_or(has);
        let told = name.or(group("by")).map_or(s.to_string(), |name| s.replacen(name, "", 1));
        let for_good = ever
            || told.split_whitespace().any(|w| matches!(w, "never" | "always" | "every" | "everytime" | "whenever" | "each" | "ban" | "block" | "blacklist" | "stand" | "nie" | "niemals" | "nicht"));
        let what = match (group("by"), name) {
            (Some(by), _) => whom(by)?,
            // (The one that plays, not "that last song".)
            (_, Some(name)) if THAT_ONE.captures(name).is_some_and(|c| c.name("this").is_some() && !["last", "previous", "other", "first", "letzte", "vorige", "andere", "erste"].iter().any(|word| c.name("how").is_some_and(|how| how.as_str().contains(word)))) => json!({}),
            (_, Some(name)) => whom(name)?,
            _ => json!({}),
        };
        return for_good.then(|| with(args("never"), what));
    }
    // ("Don't skip this song", "allow it": nothing in them speaks of a song he skips each time.)
    if let Some(c) = ALLOW.captures(s).filter(|c| c.name("name").is_some() || c.name("again").is_some() || ["stop ", "unban ", "unblock "].iter().any(|lead| s.starts_with(lead))) {
        let what = c.name("name").map_or(Some(json!({})), |name| whom(name.as_str()))?;
        return Some(with(args("allow"), what));
    }
    if BANNED.is_match(s) {
        return Some(args("never_list"));
    }
    if LIKE.is_match(s) {
        return Some(args("similar"));
    }
    static SUGGEST: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:suggest|recommend)(?: me)? (?:a|an|another|some|one)(?: (?:good|nice|old|other))? (?:songs?|tracks?|music|tunes?)(?: (?:for me|for now|to (?:listen to|hear)))?$|^(?:what|which song|which music|what song|what music) (?:should|could|shall|can) i (?:listen to|hear|put on)(?: (?:now|next|today|tonight))?$|^what (?:song|music) (?:do|would|can) you (?:suggest|recommend)$|^give me a (?:song|music) (?:suggestion|recommendation|tip)$|^(?:empfiehl|empfehle) mir (?:ein(?:en|e)? )?(?:gute[ns]? )?(?:lied|song|musik)$|^schlage? (?:mir )?(?:ein(?:en|e)? )?(?:lied|song|musik) vor$|^(?:was|welche[ns]? (?:lied|song|musik)) (?:soll|könnte|kann) ich (?:mir )?(?:jetzt )?(?:an)?hören$"));
    if SUGGEST.is_match(s) {
        return Some(args("recommend"));
    }
    if let Some(c) = MORE.captures(s) {
        return Some(json!({ "action": "more", "of": if c.name("album").is_some() { "album" } else { "artist" } }));
    }
    if let Some(c) = AGAIN.captures(s) {
        let n = c.name("n").map_or(Some(2.), |n| crate::reminders::number(n.as_str()))?;
        return (2. ..=50.).contains(&n).then(|| json!({ "action": "again", "times": n as i64 }));
    }
    if FORGET.is_match(s) {
        return Some(args("forget"));
    }
    if let Some(c) = KEEPS.captures(s).filter(|_| s.contains("remember") || s.contains("track") || s.contains("log") || s.contains("record") || s.contains("writ")) {
        return Some(json!({ "action": "keep", "on": c.name("off").is_none() }));
    }
    if let Some(c) = LAST.iter().find_map(|way| way.captures(s)) {
        let group = |names: [&str; 2]| names.iter().find_map(|name| c.name(name)).map(|m| m.as_str());
        let Some((n, unit)) = group(["n", "n2"]).zip(group(["unit", "unit2"])) else { return Some(args("last")) };
        let n = if n.starts_with("half") || n.ends_with("halben") { 0.5 } else { crate::reminders::number(n)? } + if c.name("more").is_some() { 0.5 } else { 0. };
        let minutes = (n * crate::reminders::unit_secs(unit)? as f64 / 60.).round() as i64;
        return Some(json!({ "action": "last", "minutes_ago": minutes }));
    }
    let of = |word: &str| match word {
        w if w.starts_with("album") || w.starts_with("alben") => "album",
        w if ["song", "track", "music", "lied", "musik"].iter().any(|song| w.starts_with(song)) && !w.starts_with("musician") && !w.starts_with("musiker") => "song",
        _ => "artist",
    };
    let cut = with_time(s);
    for (s, when) in cut.into_iter().chain([(s.to_string(), String::new())]) {
        let s = s.as_str();
        let at = |mut told: Value, more: Option<&str>| {
            let when = more.map(str::trim).filter(|more| !more.is_empty()).unwrap_or(&when);
            if !when.is_empty() {
                told["when"] = when.into();
            }
            told
        };
        if let Some(c) = SINCE.captures(s) {
            let which = ["l", "l2", "l3", "l4"].iter().find_map(|name| c.name(name)).map(|m| m.as_str());
            let what = ["en", "en2", "de"].iter().find_map(|name| c.name(name))?.as_str();
            if which.is_some() || c.name("en2").is_some() {
                let what = if re(&format!("^{THIS}$")).is_match(what) { Some(json!({})) } else { whom(what) };
                let ask = if which.is_some_and(|which| which.contains("last") || which.contains("letzt")) { "last_heard" } else { "first_heard" };
                return what.map(|what| with(args(ask), what));
            }
        }
        if let Some(c) = COUNT.captures(s) {
            let what = c.name("en").or_else(|| c.name("de"))?.as_str();
            static THAT: LazyLock<Regex> = LazyLock::new(|| re(&format!("^{THIS}$")));
            // ("How often did I hear …": what follows is music. What he "played" may be a game, and "from Max" is none.)
            let heard = if c.name("de").is_some() { s.contains("gehört") } else { !s.contains(" play") };
            let music = heard && !["from ", "about ", "of ", "that ", "von ", "davon"].iter().any(|word| what.starts_with(word)) && !matches!(what, "you" | "me" | "him" | "her" | "them" | "us" | "it" | "that" | "dich" | "mich" | "ihn" | "sie");
            let what = if THAT.is_match(what) { Some(json!({})) } else { whom(what).or_else(|| music.then(|| json!({ "song": what }))) };
            if let Some(what) = what {
                return Some(at(with(args("count"), what), None));
            }
        }
        if let Some(c) = TOP.iter().find_map(|way| way.captures(s)) {
            let word = c.name("of").or_else(|| c.name("of2")).map(|m| m.as_str());
            // ("What do I play the most?": his games as well.)
            if word.is_some() || !s.contains(" play") && !s.contains("spiele") {
                return Some(at(json!({ "action": "top", "of": word.map_or("artist", of) }), None));
            }
        }
        if let Some(c) = HEARD.iter().find_map(|way| way.captures(s)) {
            return Some(at(args("heard"), c.name("when").or_else(|| c.name("when2")).map(|m| m.as_str())));
        }
        if let Some(c) = TIME.iter().find_map(|way| way.captures(s)).filter(|_| s.contains("music") || s.contains("musik") || s.contains("songs")) {
            return Some(at(args("time"), c.name("when").map(|m| m.as_str())));
        }
        if let Some(c) = PLAY.captures(s) {
            let which = ["top", "heard", "old"].into_iter().find(|name| c.name(name).is_some())?;
            if which != "heard" || !when.is_empty() {
                return Some(at(json!({ "action": "play", "which": which }), None));
            }
        }
    }
    let (list, c) = HAVE.iter().enumerate().find_map(|(at, way)| Some((at == 1, way.captures(s)?)))?;
    let who = ["who", "who2", "who3", "who4", "who5"].iter().find_map(|name| c.name(name)).map(|who| who.as_str());
    match who {
        // ("Do I have any mail?")
        Some(who) if crate::music::songs_of(who).is_empty() => None,
        who => Some(json!({ "action": "have", "artist": who, "list": list })),
    }
}

pub fn definition() -> Value {
    json!({"type":"function","function":{"name":TOOL,
    "description":"What Sir listened to: the last song, how often he heard one, his most played songs and artists, what he listened to yesterday; plays those again or something similar; songs he never wants to hear again; how many songs of an artist he has.",
    "parameters":{"type":"object","properties":{
        "action":{"type":"string","enum":["last","count","first_heard","last_heard","top","heard","time","play","similar","recommend","more","again","never","allow","never_list","have","keep","forget"]},
        "song":{"type":"string","description":"none: the one that plays"},
        "artist":{"type":"string"},
        "when":{"type":"string","description":"yesterday, this week, last month"},
        "of":{"type":"string","enum":["song","artist","album"]},
        "which":{"type":"string","enum":["top","heard","old"]}
    },"required":["action"]}}})
}

const TOO_LITTLE: &str = "I have not heard enough of your music for that yet, Sir.";

/// Whether `who` (`music::compact`) is one of these artists: "Queen" is not "Queens of the Stone Age".
fn sings(artists: &str, who: &str) -> bool {
    let own = |name: &str| {
        let name = crate::music::compact(name);
        name == who || name.strip_prefix("the") == Some(who) || who.strip_prefix("the") == Some(name.as_str())
    };
    own(artists) || artists.split([',', ';', '&', '/']).chain(artists.split(" feat")).chain(artists.split(" and ")).any(own)
}

/// The song in the player now, as he remembers it, else as the player tells.
async fn current() -> Option<Heard> {
    if let Some(song) = with(|s| s.on.as_ref().map(|on| on.song.clone())) {
        return Some(song);
    }
    let now = crate::music::lyric_player(String::new()).await.filter(|now| !now.title.trim().is_empty())?;
    Some(Heard { title: now.title, artist: now.artist, album: now.album, at: Local::now(), secs: 0 })
}

pub async fn run(ctx: &ToolContext, args: &Value) -> Result<String, String> {
    // (What he will hear needs no narration.)
    let heard_soon = |done: String| say(done, "Very good, Sir.");
    let now = Local::now();
    let text = |name: &str| args[name].as_str().map(str::trim).filter(|s| !s.is_empty()).map(String::from);
    // ("How often have I listened to Queen?": an artist, though he does not say so.)
    let (song, artist) = match (text("song"), text("artist")) {
        (Some(name), None) if crate::music::called(&name) == Some(crate::music::ItemKind::Artist) => (None, Some(name)),
        named => named,
    };
    let of = text("of").unwrap_or_else(|| "song".into());
    let (from, to, told) = stretch(text("when").as_deref().unwrap_or(""), now).ok_or("I did not catch which time you mean, Sir.")?;
    let rows = || heard(from, to);
    let nothing = || if text("when").is_some() { "I remember no music from then, Sir.".to_string() } else { TOO_LITTLE.to_string() };
    match args["action"].as_str().unwrap_or("") {
        "last" => {
            let ago = args["minutes_ago"].as_i64().filter(|minutes| *minutes > 0);
            let playing = with(|s| s.on.as_ref().map(|on| on.song.clone()));
            let last = match ago {
                Some(minutes) => {
                    let then = now - Span::minutes(minutes);
                    heard(then - Span::hours(2), now).into_iter().chain(playing).filter(|song| song.at <= then).next_back()
                }
                None => with(|s| s.lately.last().cloned()).or_else(|| heard(now - Span::days(60), now).into_iter().rfind(|song| playing.as_ref().is_none_or(|on| on.at != song.at))),
            };
            let Some(last) = last else { return Err(if ago.is_some() { "I remember no song from then, Sir." } else { "I remember no song before this one, Sir." }.into()) };
            let line = format!("{}, Sir.", named(&last.title, &last.artist));
            Ok(say(format!("{}  \u{00B7}  {line}", last.at.format("%H:%M")), if ago.is_some() { format!("That was {line}") } else { line }))
        }
        "count" | "first_heard" | "last_heard" => {
            let rows = rows();
            let (what, found): (String, Vec<Heard>) = match (&song, &artist) {
                (None, Some(artist)) => {
                    let who = crate::music::compact(artist);
                    let (whole, part): (Vec<Heard>, Vec<Heard>) = rows.into_iter().filter(|row| crate::music::compact(&row.artist).contains(&who)).partition(|row| sings(&row.artist, &who));
                    (artist.clone(), if whole.is_empty() { part } else { whole })
                }
                _ => {
                    let this = match &song {
                        Some(song) => Heard { title: song.clone(), artist: artist.clone().unwrap_or_default(), album: String::new(), at: now, secs: 0 },
                        None => current().await.ok_or("Nothing is playing, Sir.")?,
                    };
                    let (title, one) = (key(&this.title, ""), key(&this.title, &this.artist));
                    let same = |row: &Heard| if this.artist.is_empty() { key(&row.title, "") == title } else { key(&row.title, &row.artist) == one };
                    // (Somebody he heard who is not in Sir's library.)
                    let who = crate::music::compact(&this.title);
                    let by = |row: &Heard| song.is_some() && this.artist.is_empty() && !who.is_empty() && sings(&row.artist, &who);
                    let (titled, sung): (Vec<Heard>, Vec<Heard>) = rows.into_iter().filter(|row| same(row) || by(row)).partition(same);
                    match (titled.first(), sung.first()) {
                        (None, Some(row)) => (row.artist.clone(), sung),
                        (first, _) => (first.map_or(this.title.clone(), |row| crate::music_lyrics::clean_title(&row.title)), titled),
                    }
                }
            };
            if args["action"] != "count" {
                let (last, on) = (args["action"] == "last_heard", with(|s| s.on.as_ref().map(|on| on.song.at)));
                let times = found.iter().map(|row| row.at).filter(|at| Some(*at) != on);
                let Some(at) = (if last { times.max() } else { times.min() }) else {
                    let now = song.is_none() && artist.is_none() && on.is_some();
                    return Ok(if now { "This is the first time, as far as I remember, Sir.".into() } else { format!("I remember no time you heard {what}, Sir.") });
                };
                let day = match crate::pim::spoken_day(at.date_naive(), now.date_naive()) {
                    day if day == "today" || day == "yesterday" => day,
                    day => format!("on {day}"),
                };
                let line = format!("{day} at {}", at.format("%H:%M"));
                return Ok(say(format!("{what}: {line}."), if last { format!("{}, Sir.", crate::pim::capitalise(&line)) } else { format!("The first time I noted was {line}, Sir.") }));
            }
            let spoken = match found.len() {
                0 => format!("Not once {told}, Sir."),
                n => format!("{} {told}, Sir.", crate::pim::capitalise(&times(n))),
            };
            Ok(say(format!("{what}: {} {told}.", if found.is_empty() { "not heard".into() } else { times(found.len()) }), spoken))
        }
        "top" => {
            let all = most(&rows(), &of);
            let Some((name, by, n, _)) = all.first() else { return Err(nothing()) };
            let list = all.iter().take(25).enumerate().map(|(at, (name, by, n, secs))| format!("{:>2}  {}  \u{00B7}  {n}\u{00D7}  \u{00B7}  {}", at + 1, named(name, by), crate::reminders::spoken_duration(*secs))).collect::<Vec<_>>().join("\n");
            crate::kit::show_text("music_memory", &format!("Most played {told}"), &list, [460., 420.]);
            let runner_up = all.get(1).map_or(String::new(), |(name, by, ..)| format!(" {} comes second.", named(name, by)));
            Ok(say(format!("Most played {told}: {}, {}.", named(name, by), times(*n)), format!("{}, {} {told}, Sir.{runner_up}", named(name, by), times(*n))))
        }
        "heard" => {
            let rows = rows();
            if rows.is_empty() {
                return Err(nothing());
            }
            let several = rows.first().map(|row| row.at.date_naive()) != rows.last().map(|row| row.at.date_naive());
            let line = |row: &Heard| format!("{}  {}", row.at.format(if several { "%a %H:%M" } else { "%H:%M" }), named(&row.title, &row.artist));
            crate::kit::show_text("music_memory", &format!("Your music {told}"), &rows.iter().rev().take(300).map(line).collect::<Vec<_>>().join("\n"), [460., 460.]);
            let most = most(&rows, "artist");
            let by = most.first().filter(|(_, _, n, _)| *n > 1).map_or(String::new(), |(who, ..)| format!(", most of all {who}"));
            let songs = if rows.len() == 1 { "One song".into() } else { format!("{} songs", rows.len()) };
            Ok(say(format!("{songs} {told}{by}."), format!("{songs} {told}, Sir{by}.")))
        }
        "time" => {
            let rows = rows();
            let secs: i64 = rows.iter().map(|row| row.secs).sum();
            if secs < 60 {
                return Err(nothing());
            }
            let songs = if rows.len() == 1 { "One song".to_string() } else { format!("{} songs", rows.len()) };
            let line = format!("{songs}, {} of music {told}", crate::reminders::spoken_duration(secs));
            Ok(say(format!("{}.", crate::pim::capitalise(&line)), format!("{}, Sir.", crate::pim::capitalise(&line))))
        }
        "play" => {
            let which = text("which").unwrap_or_else(|| "top".into());
            let songs = match which.as_str() {
                "heard" => from_memory(&rows()),
                "old" => not_lately(now),
                _ => {
                    let all = most(&rows(), "song");
                    mixed(from_memory(&all.iter().take(60).filter(|(_, _, n, _)| *n > 1).map(|(title, artist, ..)| Heard { title: title.clone(), artist: artist.clone(), album: String::new(), at: now, secs: 0 }).collect::<Vec<_>>()))
                }
            };
            let what = match which.as_str() {
                "heard" => format!("what you heard {told}"),
                "old" => "songs you have not heard for a while".to_string(),
                _ => "your most played songs".to_string(),
            };
            if songs.len() < 3 {
                return Err(if which == "heard" { nothing() } else { TOO_LITTLE.into() });
            }
            crate::music::play_songs(&songs[..songs.len().min(LIST)], &what).await.map(heard_soon)
        }
        "similar" => {
            let this = current().await.ok_or("Nothing is playing, Sir.")?;
            let mut songs = crate::music::like(&this.title, &this.artist);
            songs.retain(|song| !never(&song.title, &song.artist));
            if songs.is_empty() {
                return Err(format!("I know nothing in your library that is like {}, Sir.", this.title));
            }
            crate::music::play_songs(&songs[..songs.len().min(LIST)], &format!("songs like {}", this.title)).await.map(heard_soon)
        }
        "recommend" => {
            let song = not_lately(now).into_iter().next().ok_or(TOO_LITTLE)?;
            let one = key(&song.title, &song.artist);
            let last = heard(now - Span::days(3650), now).into_iter().rev().find(|row| key(&row.title, &row.artist) == one);
            let ago = last.map_or(String::new(), |row| format!(" You last heard it {}.", crate::earth::spoken_ago((now - row.at).num_seconds())));
            let name = named(&song.title, &song.artist);
            ctx.focus.note_offer(crate::focus::PendingOffer { tool: "control_music".into(), args: json!({ "action": "play", "song_name": song.title, "artist_name": song.artist }), terminate: None });
            Ok(say(format!("{name}.{ago} Shall I play it?"), format!("How about {name}, Sir?{ago} Shall I play it?")))
        }
        "more" => {
            let this = current().await.ok_or("Nothing is playing, Sir.")?;
            let order = if of == "album" && !this.album.trim().is_empty() {
                json!({ "action": "play", "album_name": this.album, "artist_name": this.artist })
            } else if of != "album" && !this.artist.is_empty() {
                json!({ "action": "play", "artist_name": this.artist.split([',', ';']).next().unwrap_or_default().trim() })
            } else {
                return Err("The player doesn't say, Sir.".into());
            };
            let done = Box::pin(ctx.execute("control_music", &order)).await;
            if done.success { Ok(heard_soon(done.output)) } else { Err(done.output) }
        }
        "again" => {
            let times = args["times"].as_i64().unwrap_or(2).clamp(2, 50);
            let now = crate::music::lyric_player(String::new()).await.filter(|now| now.playing).ok_or("Nothing is playing, Sir.")?;
            let (length, at) = now.length.zip(now.position).ok_or("The player doesn't say how long it is, Sir.")?;
            // (On repeat until its last time has begun.)
            let secs = (length - at + length * (times - 2) as f32 + 5.).round() as i64;
            let done = Box::pin(ctx.execute(crate::later::TOOL, &json!({ "action": "for", "order": "repeat this song", "for_s": secs }))).await;
            if !done.success {
                return Err(done.output);
            }
            Ok(say(format!("{} plays {} in all.", now.title, self::times(times as usize)), if times == 2 { "Once more, Sir.".to_string() } else { format!("{} in all, Sir.", crate::pim::capitalise(&self::times(times as usize))) }))
        }
        "never" => {
            let (name, what) = match (&song, &artist) {
                (None, Some(artist)) => (format!("anything by {artist}"), key("", artist)),

                (Some(song), artist) => (named(song, artist.as_deref().unwrap_or("")), key(song, artist.as_deref().unwrap_or(""))),
                _ => {
                    let this = current().await.ok_or("Nothing is playing, Sir.")?;
                    (named(&this.title, &this.artist), key(&this.title, &this.artist))
                }
            };
            crate::kit::put(NEVER, &what, &json!({ "name": name }))?;
            crate::undo::keep(crate::undo::Step { done: "he may play it again", interface: None, made: None, windows: Vec::new(), widgets: Vec::new(), calls: vec![(TOOL, json!({ "action": "allow", "key": what }))] });
            if let Some(app) = with(|s| s.on.as_ref().filter(|on| on.since.is_some() && never(&on.song.title, &on.song.artist)).map(|on| on.app.clone())) {
                crate::music::next_in(&app).await;
            }
            Ok(say(format!("Never again: {name}."), "Never again, Sir."))
        }
        "allow" => {
            let gone = match (text("key"), &song, &artist) {
                (Some(key), ..) => crate::kit::remove(NEVER, &key),
                (_, Some(song), _) => banned().into_iter().filter(|(kept, name)| kept.starts_with(&key(song, "")) || crate::music::name_score(song, name.split(" by ").last().unwrap_or(name)) > 0.85).any(|(kept, _)| crate::kit::remove(NEVER, &kept)),
                (_, _, Some(artist)) => crate::kit::remove(NEVER, &key("", artist)),
                // ("You may play it again": the one he named last.)
                _ => crate::kit::list(NEVER).into_iter().max_by(|a, b| a.2.cmp(&b.2)).is_some_and(|(kept, ..)| crate::kit::remove(NEVER, &kept)),
            };
            if gone { Ok(say("It may be played again.", "As you wish, Sir.")) } else { Err("That one is not on the list, Sir.".into()) }
        }
        "never_list" => {
            let names: Vec<String> = banned().into_iter().map(|(_, name)| name).collect();
            match names.len() {
                0 => Ok(say("No song is skipped.", "None, Sir.")),
                n => {
                    crate::kit::show_text("music_memory", "Never again", &names.join("\n"), [420., 300.]);
                    Ok(say(format!("Skipped whenever they begin: {}.", names.join(", ")), if n <= 3 { format!("{}, Sir.", crate::briefing::join_and(&names)) } else { format!("{n} of them, Sir.") }))
                }
            }
        }
        "have" => {
            let songs = artist.as_deref().map_or_else(crate::music::all_songs, crate::music::songs_of);
            let whose = artist.as_ref().map_or(String::new(), |_| format!(" by {}", songs.first().map_or("", |song| song.artist.split([',', ';']).next().unwrap_or("").trim())));
            if args["list"] == true && !songs.is_empty() {
                let lines: Vec<String> = songs.iter().take(400).map(|song| if song.album.is_empty() { song.title.clone() } else { format!("{}  \u{00B7}  {}", song.title, song.album) }).collect();
                crate::kit::show_text("music_memory", &format!("Songs{whose}"), &lines.join("\n"), [460., 460.]);
            }
            let line = match songs.len() {
                0 => "None, Sir.".to_string(),
                1 => format!("One song{whose}, Sir: {}.", songs[0].title),
                n => format!("{n} songs{whose}, Sir."),
            };
            Ok(say(line.clone(), line))
        }
        "keep" => {
            let on = args["on"] != false;
            ctx.config.update(|c| c.music_memory = on);
            Ok(say(if on { "I keep in mind what you listen to." } else { "I no longer keep in mind what you listen to." }, "As you wish, Sir."))
        }
        "forget" => {
            if args["confirmed"] != true {
                let count = |conn: rusqlite::Connection| conn.query_row("SELECT count(*) FROM songs_heard", [], |row| row.get::<_, i64>(0)).ok();
                let n = with(|s| s.db.as_deref().and_then(|db| open(db).ok()).and_then(count)).unwrap_or(0);
                if n == 0 {
                    return Ok(say("There is nothing to forget.", "There is nothing to forget, Sir."));
                }
                ctx.focus.note_offer(crate::focus::PendingOffer { tool: TOOL.into(), args: json!({"action": "forget", "confirmed": true}), terminate: None });
                let asks = format!("I kept {n} {} you listened to, Sir. Shall I forget {}?", if n == 1 { "song" } else { "songs" }, if n == 1 { "it" } else { "them all" });
                return Ok(say(asks.clone(), asks));
            }
            let gone = with(|s| {
                s.lately.clear();
                s.db.as_deref().and_then(|db| open(db).ok()).and_then(|conn| conn.execute("DELETE FROM songs_heard", []).ok())
            });
            gone.map(|n| say(format!("Forgotten: {n} entries."), "Forgotten, Sir.")).ok_or_else(|| "I could not delete it, Sir.".into())
        }
        other => Err(format!("Unknown action '{other}'.")),
    }
}

/// `songs` in an order nobody foresees, no two of an artist in a row where that can be helped.
fn mixed(mut songs: Vec<IndexedTrack>) -> Vec<IndexedTrack> {
    let seed = crate::kit::stamp();
    songs.sort_by_cached_key(|song| crate::config::fingerprint(&format!("{seed}{}{}", song.title, song.path)));
    for at in 1..songs.len() {
        if songs[at].artist == songs[at - 1].artist {
            if let Some(other) = (at + 1..songs.len().min(at + 40)).find(|other| songs[*other].artist != songs[at].artist) {
                songs.swap(at, other);
            }
        }
    }
    songs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_song_he_knows_is_found_however_it_was_written_down() {
        let known = |said: &str, artist: Option<&str>| known_song(said, artist).map(|(title, _)| title);
        assert_eq!(known("hellband for ladder", None).as_deref(), Some("Hell Bent for Leather"));
        assert_eq!(known("night rider", Some("avenatar")).as_deref(), Some("Nightrider"));
        assert_eq!(known("knight rider", None).as_deref(), Some("Nightrider"));
        assert_eq!(known("madhouse", Some("antrax")).as_deref(), Some("Madhouse"));
        for (said, artist) in [("hellbound", None), ("madhouse", Some("somebody else")), ("play", None), ("football today", None)] {
            assert_eq!(known(said, artist), None, "{said}");
        }
    }

    fn at(day: u32, h: u32, m: u32) -> DateTime<Local> {
        Local.with_ymd_and_hms(2026, 12, day, h, m, 0).unwrap()
    }

    fn plays(title: &str, artist: &str) -> NowPlaying {
        NowPlaying { app: "sonora".into(), title: title.into(), artist: artist.into(), playing: true, length: Some(200.), ..Default::default() }
    }

    #[test]
    fn what_he_asks_about_his_music_is_understood() {
        // (Water is drunk, not heard, and "from Max" is nobody's music.)
        for said in ["wie oft habe ich heute wasser getrunken", "wie oft habe ich max angerufen", "how often did i hear from max", "how often did i listen to you"] {
            assert_eq!(command(said), None, "{said}");
        }
        assert!(sings("Queen, David Bowie", "queen") && sings("The Beatles", "beatles") && !sings("Queens of the Stone Age", "queen"));
        let asks = |said: &str| command(&crate::intents::normalize_phrase(said));
        let year = crate::look_back::of_the_year(Local::now().date_naive());
        for (said, args) in [
            ("What was the last song?", json!({"action": "last"})),
            ("What song was playing before this?", json!({"action": "last"})),
            ("What was that song just now?", json!({"action": "last"})),
            ("Was war das letzte Lied?", json!({"action": "last"})),
            ("What was that song an hour ago?", json!({"action": "last", "minutes_ago": 60})),
            ("What was playing half an hour ago?", json!({"action": "last", "minutes_ago": 30})),
            ("How often have I listened to this song?", json!({"action": "count"})),
            ("How many times did I play this song today?", json!({"action": "count", "when": "today"})),
            ("Wie oft habe ich das Lied gehört?", json!({"action": "count"})),
            ("When did I first hear this song?", json!({"action": "first_heard"})),
            ("When did I last listen to anything by Judas Priest?", json!({"action": "last_heard", "artist": "judas priest"})),
            ("Wann habe ich das Lied zum ersten Mal gehört?", json!({"action": "first_heard"})),
            ("How often have I listened to anything by Judas Priest this month?", json!({"action": "count", "artist": "judas priest", "when": "this month"})),
            ("Which song do I play the most?", json!({"action": "top", "of": "song"})),
            ("What was my song of the year?", json!({"action": "top", "of": "song", "when": year})),
            ("Who was my artist of the year?", json!({"action": "top", "of": "artist", "when": year})),
            ("What are my top songs of the year?", json!({"action": "top", "of": "song", "when": year})),
            ("What were my top ten songs of the year?", json!({"action": "top", "of": "song", "when": year})),
            ("Was waren meine Top-Songs des Jahres?", json!({"action": "top", "of": "song", "when": year})),
            ("What was my song of this year?", json!({"action": "top", "of": "song", "when": "this year"})),
            ("What was my favourite band last month?", json!({"action": "top", "of": "artist", "when": "last month"})),
            ("Play my songs of the year", json!({"action": "play", "when": year, "which": "top"})),
            ("Play my song of the year", json!({"action": "play", "when": year, "which": "top"})),
            ("Spiele mein Lied des Jahres", json!({"action": "play", "when": year, "which": "top"})),
            ("Was war mein Lied des Jahres?", json!({"action": "top", "of": "song", "when": year})),
            ("Was war mein Lieblingslied dieses Jahr?", json!({"action": "top", "of": "song", "when": "dieses jahr"})),
            ("What are my most played songs this week?", json!({"action": "top", "of": "song", "when": "this week"})),
            ("Who do I listen to the most?", json!({"action": "top", "of": "artist"})),
            ("What band did I listen to most last month?", json!({"action": "top", "of": "artist", "when": "last month"})),
            ("What did I listen to yesterday?", json!({"action": "heard", "when": "yesterday"})),
            ("What music did I listen to last summer?", json!({"action": "heard", "when": "last summer"})),
            ("What did I listen to at Christmas?", json!({"action": "heard", "when": "at christmas"})),
            ("What was playing in the last hour?", json!({"action": "heard", "when": "in the last hour"})),
            ("What did I listen to in the last ten days?", json!({"action": "heard", "when": "in the last ten days"})),
            ("What was my most played song in 2025?", json!({"action": "top", "of": "song", "when": "in 2025"})),
            ("Was habe ich letzten Sommer gehört?", json!({"action": "heard", "when": "letzten sommer"})),
            ("What did I listen to last night?", json!({"action": "heard", "when": "last night"})),
            ("Was habe ich gestern gehört?", json!({"action": "heard", "when": "gestern"})),
            ("Was lief gestern Abend?", json!({"action": "heard", "when": "gestern abend"})),
            ("Was lief letzte Woche?", json!({"action": "heard", "when": "letzte woche"})),
            ("Show me my listening history", json!({"action": "heard"})),
            ("How long did I listen to music today?", json!({"action": "time", "when": "today"})),
            ("Play my most played songs", json!({"action": "play", "which": "top"})),
            ("Play my favourites", json!({"action": "play", "which": "top"})),
            ("Spiel meine Lieblingslieder", json!({"action": "play", "which": "top"})),
            ("Play what I listened to yesterday", json!({"action": "play", "which": "heard", "when": "yesterday"})),
            ("Play the songs from last night", json!({"action": "play", "which": "heard", "when": "last night"})),
            ("Play something I haven't heard in a while", json!({"action": "play", "which": "old"})),
            ("Play an old favourite", json!({"action": "play", "which": "old"})),
            ("Play something like this", json!({"action": "similar"})),
            ("Suggest a song", json!({"action": "recommend"})),
            ("What should I listen to?", json!({"action": "recommend"})),
            ("Empfiehl mir ein Lied", json!({"action": "recommend"})),
            ("Play more songs like this one", json!({"action": "similar"})),
            ("Spiel etwas Ähnliches", json!({"action": "similar"})),
            ("Play more from this artist", json!({"action": "more", "of": "artist"})),
            ("Play something else by them", json!({"action": "more", "of": "artist"})),
            ("Play the whole album", json!({"action": "more", "of": "album"})),
            ("Play the album this song is from", json!({"action": "more", "of": "album"})),
            ("Play this song three times", json!({"action": "again", "times": 3})),
            ("Play this song again when it's over", json!({"action": "again", "times": 2})),
            ("Never play this song again", json!({"action": "never"})),
            ("I don't want to hear this song anymore", json!({"action": "never"})),
            ("I hate this song, never play it again", json!({"action": "never"})),
            ("Always skip this song", json!({"action": "never"})),
            ("Skip this song whenever it comes", json!({"action": "never"})),
            ("Ban this song", json!({"action": "never"})),
            ("Never play anything by Max Mustermann again", json!({"action": "never", "artist": "max mustermann"})),
            ("Never play Thunderstruck again", json!({"action": "never", "song": "thunderstruck"})),
            ("Never play that stupid song again", json!({"action": "never"})),
            ("Spiel dieses blöde Lied nie wieder", json!({"action": "never"})),
            ("Never play Never Gonna Give You Up again", json!({"action": "never", "song": "never gonna give you up"})),
            ("Spiel Thunderstruck nie wieder", json!({"action": "never", "song": "thunderstruck"})),
            ("Spiel dieses Lied nie wieder", json!({"action": "never"})),
            ("Ich will das Lied nicht mehr hören", json!({"action": "never"})),
            ("You may play it again", json!({"action": "allow"})),
            ("Which songs do you skip?", json!({"action": "never_list"})),
            ("How many songs do I have?", json!({"action": "have", "artist": null, "list": false})),
            ("Forget what I listened to", json!({"action": "forget"})),
            ("Stop remembering what I listen to", json!({"action": "keep", "on": false})),
        ] {
            assert_eq!(asks(said), Some(args), "{said}");
        }
        for said in [
            "Stop playing the song Never Gonna Give You Up", "Stop playing the song On The Road Again", "Don't skip this song", "Allow it",
            "Don't play this song", "Stop playing this song", "Never play music at night", "Don't play anything", "Never play the radio again", "Never play chess again", "Never play that game again", "Never play that last song again", "Never play the wedding song again", "Was lief heute gut?", "Was lief letzte Woche schief?", "Do I have any mail?", "How often did I play chess?",
            "What did I play yesterday?", "What did I do yesterday?", "Play Yesterday", "Play the last song again", "Play it again", "Which songs are on my gym playlist?", "How long did I play today?",
            "What was the last thing I said?", "What do I play the most?", "Play more music", "Remember the milk", "How many files do I have?", "Play something", "Play some music", "Forget it", "Stop playing",
        ] {
            assert_eq!(asks(said), None, "{said}");
        }
    }

    #[test]
    fn what_is_like_a_song_stands_beside_it_in_his_own_lists() {
        let _kit = crate::kit::test_lock();
        let track = |title: &str, artist: &str, playlist: &str| IndexedTrack { title: title.into(), artist: artist.into(), album: String::new(), path: format!("spotify:track:{title}"), playlist: playlist.into(), source: "Sonora".into() };
        let mut tracks = vec![track("One", "Max Mustermann", "Evening"), track("Two", "Erika Musterfrau", "Evening"), track("One (Live)", "Max Mustermann", "All of it"), track("Three", "Max Mustermann", "All of it"), track("Loose", "Max Mustermann", "")];
        tracks.extend((0..30).map(|n| track(&format!("Other {n}"), "Somebody Else", "All of it")));
        crate::music::set_tracks(tracks);
        let titles = |songs: Vec<IndexedTrack>| songs.into_iter().map(|song| song.title).collect::<Vec<_>>();
        let like = titles(crate::music::like("One", "Max Mustermann"));
        assert_eq!((like[0].as_str(), like[1].as_str()), ("Two", "Three"), "a short list says more than a long one");
        assert!(like.iter().filter(|title| title.starts_with("Other")).count() == 5 && !like.iter().any(|title| title.starts_with("One")), "{like:?}");
        assert_eq!(titles(crate::music::songs_of("max mustermann")), ["Loose", "One", "Three"]);
        assert_eq!(titles(crate::music::in_library(&[("Two".into(), "Erika Musterfrau".into()), ("Unknown".into(), String::new()), ("One".into(), "Max Mustermann".into())])), ["Two", "One"]);
        assert_eq!(command("how many songs do i have by max mustermann"), Some(json!({"action": "have", "artist": "max mustermann", "list": false})));
        crate::music::set_tracks(Vec::new());
    }

    #[test]
    fn a_song_is_heard_after_half_a_minute_and_each_time_on_repeat() {
        let _kit = crate::kit::test_lock();
        let home = tempfile::tempdir().unwrap();
        with(|s| *s = State { db: Some(home.path().join("songs.db")), ..Default::default() });
        let start = Instant::now();
        let hears = |now: Option<&NowPlaying>, secs: u64| note(now, start + Duration::from_secs(secs), at(27, 20, 0) + Span::seconds(secs as i64), true);
        let (one, two, three) = (plays("One (Remastered 2018)", "Max Mustermann"), plays("Two", "Max Mustermann, Erika Musterfrau"), plays("Three", ""));
        hears(Some(&one), 0);
        // (Paused for ten minutes: that is no music.)
        hears(Some(&NowPlaying { playing: false, ..one.clone() }), 20);
        hears(Some(&one), 620);
        hears(Some(&two), 640);
        hears(Some(&three), 650);
        // Three times in a row, on repeat.
        hears(Some(&three), 900);
        hears(None, 1250);
        let all = heard(at(27, 0, 0), at(28, 0, 0));
        assert_eq!(all.iter().map(|h| (h.title.as_str(), h.secs)).collect::<Vec<_>>(), [("One (Remastered 2018)", 40), ("Three", 200), ("Three", 200), ("Three", 200)], "ten seconds of a song are none");
        // The skipped one is still "the last song".
        assert_eq!(with(|s| s.lately.iter().map(|h| h.title.clone()).collect::<Vec<_>>()), ["One (Remastered 2018)", "Two", "Three"]);
        let most_played = most(&all, "song");
        assert_eq!((most_played[0].0.as_str(), most_played[0].2, most_played[1].0.as_str()), ("Three", 3, "One"));
        assert_eq!(most(&all, "artist")[0].0, "Max Mustermann");
        // Switched off, nothing is written down.
        note(Some(&two), start, at(27, 21, 0), false);
        note(None, start + Duration::from_secs(100), at(27, 21, 2), false);
        assert_eq!(heard(at(27, 0, 0), at(28, 0, 0)).len(), 4);
        with(|s| *s = State::default());
    }

    #[test]
    fn what_he_never_wants_to_hear_is_skipped_but_not_without_an_end() {
        let _kit = crate::kit::test_lock();
        with(|s| *s = State::default());
        crate::kit::put(NEVER, &key("One", "Max Mustermann"), &json!({"name": "One by Max Mustermann"})).unwrap();
        crate::kit::put(NEVER, &key("", "Erika Musterfrau"), &json!({"name": "anything by Erika Musterfrau"})).unwrap();
        assert!(never("One (Live)", "Max Mustermann") && never("Anything", "Erika Musterfrau, Max Mustermann") && !never("One", "Somebody Else") && !never("Two", "Max Mustermann"));
        let start = Instant::now();
        let begins = |title: &str, artist: &str| note(Some(&plays(title, artist)), start, at(27, 20, 0), true);
        assert!(begins("One", "Max Mustermann") && !begins("One", "Max Mustermann"), "once for each time it begins");
        assert!(!begins("Two", "Max Mustermann"));
        // Named without its artist, and first seen while it is paused.
        crate::kit::put(NEVER, &key("Three", ""), &json!({"name": "Three"})).unwrap();
        assert!(!note(Some(&NowPlaying { playing: false, ..plays("Three", "Somebody Else") }), start, at(27, 20, 0), true) && begins("Three", "Somebody Else"));
        assert!(!begins("Two", "Max Mustermann"));
        let skipped = (0..20).filter(|n| begins(&format!("Song {n}"), "Erika Musterfrau")).count();
        assert_eq!(skipped, 18, "after six in a row one is left to play");
        with(|s| *s = State::default());
    }

    #[test]
    fn a_time_with_a_name_of_its_own_is_known() {
        let day = |y: i32, m: u32, d: u32| NaiveDate::from_ymd_opt(y, m, d).unwrap();
        let on = |words: &str, today: NaiveDate| by_name(words, today).map(|(from, to, told)| (from.to_string(), to.to_string(), told));
        let is = |from: &str, to: &str, told: &str| Some((from.to_string(), to.to_string(), told.to_string()));
        let now = day(2026, 12, 30);
        for (words, want) in [
            ("last summer", is("2026-06-01", "2026-08-31", "in the summer of 2026")), ("summer 2025", is("2025-06-01", "2025-08-31", "in the summer of 2025")), ("vom letzten sommer", is("2026-06-01", "2026-08-31", "in the summer of 2026")),
            ("last winter", is("2025-12-01", "2026-02-28", "in the winter of 2025/26")), ("this winter", is("2026-12-01", "2027-02-28", "in the winter of 2026/27")),
            ("christmas", is("2026-12-24", "2026-12-26", "at Christmas 2026")), ("last christmas", is("2025-12-24", "2025-12-26", "at Christmas 2025")), ("silvester", is("2025-12-31", "2026-01-01", "at New Year's Eve 2025")),
            ("2025", is("2025-01-01", "2025-12-31", "in 2025")), ("the last ten days", is("2026-12-21", "2026-12-30", "in the last 10 days")), ("the last 2 weeks", is("2026-12-17", "2026-12-30", "in the last 2 weeks")),
            ("last weekend", is("2026-12-26", "2026-12-27", "last weekend")), ("the weekend", is("2026-12-26", "2026-12-27", "last weekend")),
            ("paris", None), ("the last song", None), ("summer in paris", None),
        ] {
            assert_eq!(on(words, now), want, "{words}");
        }
        assert_eq!(on("last summer", day(2026, 7, 4)), is("2025-06-01", "2025-08-31", "in the summer of 2025"), "this one is not over");
        assert_eq!(on("last christmas", day(2026, 5, 1)), is("2025-12-24", "2025-12-26", "at Christmas 2025"));
        assert_eq!((on("the weekend", day(2026, 12, 27)), on("last weekend", day(2026, 12, 27))), (is("2026-12-26", "2026-12-27", "this weekend"), is("2026-12-19", "2026-12-20", "last weekend")));
    }

    #[test]
    fn a_stretch_of_time_is_read_and_his_day_ends_at_five() {
        let span = |words: &str, now| stretch(words, now).map(|(from, to, told)| (from.format("%d %H").to_string(), to.format("%d %H").to_string(), told));
        let is = |from: &str, to: &str, told: &str| Some((from.to_string(), to.to_string(), told.to_string()));
        let evening = at(23, 20, 0);
        assert_eq!(span("today", evening), is("23 05", "24 05", "today"));
        assert_eq!(span("today", at(24, 2, 0)), is("23 05", "24 05", "today"), "at two in the morning his day is not over");
        assert_eq!(span("yesterday", evening), is("22 05", "23 05", "yesterday"));
        assert_eq!(span("gestern abend", evening), is("22 18", "23 05", "last night"));
        assert_eq!(span("this morning", evening), is("23 05", "23 12", "this morning"));
        assert_eq!(span("this week", evening), is("21 05", "24 05", "this week"));
        assert_eq!(span("last week", evening), is("14 05", "21 05", "last week"));
        assert_eq!(span("monday", evening), is("21 05", "22 05", "on Monday, 21 December"));
        assert_eq!(span("sometime", evening), None);
    }
}
