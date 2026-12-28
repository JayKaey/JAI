//! Where a song's timed words come from: Apple's own times, as Sonora keeps them of every song it
//! plays or as Better Lyrics hands them on, else NetEase's (word by word), else LRCLIB's lines; and
//! only ever those of the very version that plays: the lyrics of a remix or a live take run off by
//! seconds (Sir, 2026-12-16).

use crate::music_lyrics::clean_title;
use crate::pattern::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::LazyLock;
use std::time::Duration;

/// How far two versions' lengths may be apart (s) and still be one recording.
const SAME_LENGTH: f32 = 2.0;
/// What found lyrics are kept under (`kit::put`).
const KEPT: &str = "lyrics";
/// Whose times Sonora's own are, and who hands the same ones on: nobody has better ones.
pub const EXACT: &str = "Apple Music";
const BETTER: &str = "Better Lyrics";
/// Whose words nobody timed: each line stands where it may be sung until it was heard (`lyric_ear`).
pub(crate) const UNTIMED: &str = "LRCLIB, untimed";

/// A line, when it begins (s), and from when to when each of its words is sung (one for each
/// word between blanks; empty when only the line is timed).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub at: f32,
    pub text: String,
    pub words: Vec<(f32, f32)>,
}

/// A song's timed lines and who timed them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lyrics {
    pub lines: Vec<Line>,
    pub source: String,
    /// Whisper has heard whether the lines are off as a whole (`lyric_ear`). (What was kept before
    /// 3.26.1 does not have this: Whisper's own error was worked into it, so it is looked up anew.)
    pub placed: bool,
}

impl Lyrics {
    /// The words themselves are timed (a line or two without may be among them).
    pub fn by_word(&self) -> bool {
        self.lines.iter().filter(|l| !l.words.is_empty()).count() * 10 >= self.lines.len() * 9
    }

    /// Nobody timed them, and he has not heard them all yet, or not the song to its end.
    pub fn guessed(&self) -> bool {
        self.source == UNTIMED && !(self.placed && self.by_word())
    }

    /// Nobody timed them, and he has not heard the song to its end, or less than half of its lines:
    /// good enough for the party lyrics, where he hears them right, and for nothing else.
    pub fn rough(&self) -> bool {
        self.source == UNTIMED && !(self.placed && self.lines.iter().filter(|l| !l.words.is_empty()).count() * 2 >= self.lines.len())
    }

    /// Apple's own times.
    pub fn exact(&self) -> bool {
        [EXACT, BETTER].contains(&self.source.as_str())
    }

    /// Mostly Chinese or Japanese: Whisper writes those without blanks, so what it hears cannot be
    /// told apart into these words.
    pub fn in_signs(&self) -> bool {
        self.lines.iter().filter(|l| l.text.chars().any(|c| script(c) > 0)).count() * 2 > self.lines.len()
    }
}

/// The song that plays, as its lyrics are looked up.
#[derive(Clone, Debug, PartialEq)]
pub struct Song {
    pub title: String,
    pub artist: String,
    pub length: Option<f32>,
}

impl Song {
    /// What its lyrics, and Sir's own shift for it, are kept under.
    pub fn key(&self) -> String {
        format!("{}|{}|{}", plain(&self.title), plain(&self.artist), self.length.map_or(0.0, f32::round))
    }
}

/// Whether Sonora's current track is `song`: another player may be on somebody else's of the same name.
fn is_the_track(track: &Value, song: &Song) -> bool {
    let (by, ours) = (track["artists"].as_array().into_iter().flatten().filter_map(Value::as_str).map(plain).collect::<Vec<_>>(), plain(&song.artist));
    track["title"] == song.title.as_str() && (ours.is_empty() || by.is_empty() || by.iter().any(|a| !a.is_empty() && (ours.contains(a.as_str()) || a.contains(&ours))))
}

/// Apple's own times of `song`, if Sonora plays it and has them by now (it looks a song up as it
/// begins). Blocking.
pub fn from_sonora(song: &Song) -> Option<Lyrics> {
    let now = crate::sonora::ask(&crate::sonora::playback("current-track"), crate::sonora::QUICK).ok()?;
    let track = &now["current"]["track"];
    let id = track["id"].as_str().filter(|_| is_the_track(track, song))?;
    let store = crate::music::library_roots().into_iter().map(|root| root.join("cache.sqlite")).find(|file| file.is_file())?;
    let store = rusqlite::Connection::open_with_flags(store, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    store.busy_timeout(Duration::from_millis(300)).ok()?;
    let found: String = store.query_row("SELECT value FROM lyrics WHERE key = ?1", [format!("spotify:{id}:lyrics")], |row| row.get(0)).ok()?;
    let lyrics = Lyrics { lines: only_sung(song, parse_sonora(&serde_json::from_str(&found).ok()?)), source: EXACT.into(), placed: true };
    (!lyrics.lines.is_empty() && lyrics.by_word()).then_some(lyrics)
}

/// What was kept of `song`'s words.
pub fn kept(song: &Song) -> Option<Lyrics> {
    let kept: Lyrics = serde_json::from_value(crate::kit::get(KEPT, &song.key())?).ok()?;
    Some(Lyrics { lines: only_sung(song, kept.lines), ..kept })
}

/// The timed words of `song`: the kept ones, else the best of what is found now. LRCLIB answers at
/// once and NetEase takes seconds: `early` gets the first one's lines meanwhile. Words that nobody
/// timed come last, with the times he has heard by now.
pub async fn find(song: &Song, early: impl Fn(Lyrics) + Send + Sync) -> Option<Lyrics> {
    let heard = kept(song);
    if heard.as_ref().is_some_and(|l| !l.guessed()) {
        return heard;
    }
    let http = reqwest::Client::builder().timeout(Duration::from_secs(8)).user_agent("hud-lyrics/1.0").build().ok()?;
    if let Some(exact) = better_lyrics(&http, song).await {
        keep(song, &exact);
        return Some(exact);
    }
    let (netease, lrclib) = tokio::join!(netease(&http, song), async {
        let lines = lrclib(&http, song).await;
        lines.iter().filter(|l| !l.guessed()).cloned().for_each(&early);
        lines
    });
    let (timed, untimed) = if lrclib.as_ref().is_some_and(Lyrics::guessed) { (None, lrclib) } else { (lrclib, None) };
    let answered = netease.is_some();
    let best = match netease.flatten() {
        Some(words) if words.by_word() => words,
        lines => timed.or(lines).or(heard).or(untimed)?,
    };
    // (Where NetEase gave no answer, the next time may bring the words' own times.)
    if answered && !best.guessed() {
        keep(song, &best);
    }
    Some(best)
}

/// The songs whose words are kept: each one's `Song::key` and they (`song_quiz`).
pub fn all_kept() -> Vec<(String, Lyrics)> {
    crate::kit::list(KEPT).into_iter().filter_map(|(key, value, _)| Some((key, serde_json::from_value(value).ok().filter(|l: &Lyrics| !l.rough())?))).collect()
}

/// Keeps a song's lyrics, as they are now (not where the player told no length: they may be
/// another version's).
pub fn keep(song: &Song, lyrics: &Lyrics) {
    if song.length.is_none() {
        return;
    }
    if let Err(e) = serde_json::to_value(lyrics).map_err(|e| e.to_string()).and_then(|v| crate::kit::put(KEPT, &song.key(), &v)) {
        tracing::warn!("[MUSIC] The lyrics were not kept: {e}");
    }
}

async fn ask(http: &reqwest::Client, url: &str, query: &[(&str, &str)]) -> Option<Value> {
    http.get(url).query(query).send().await.ok()?.json().await.ok()
}

/// Apple's times from Better Lyrics' public service (it hands on what it has already; a song it
/// would have to look up itself it refuses).
async fn better_lyrics(http: &reqwest::Client, song: &Song) -> Option<Lyrics> {
    let length = song.length?;
    let query = [("s", clean_title(&song.title)), ("a", song.artist.clone()), ("d", length.round().to_string())];
    let found: Value = http.get("https://lyrics-api.boidu.dev/getLyrics").query(&query).timeout(Duration::from_secs(3)).send().await.ok()?.json().await.ok()?;
    let (lines, theirs) = parse_ttml(found["ttml"].as_str()?)?;
    let lyrics = Lyrics { lines: only_sung(song, lines), source: BETTER.into(), placed: true };
    ((theirs - length).abs() <= SAME_LENGTH && !lyrics.lines.is_empty() && lyrics.by_word()).then_some(lyrics)
}

/// What NetEase has of the song; None when it did not answer.
async fn netease(http: &reqwest::Client, song: &Song) -> Option<Option<Lyrics>> {
    let words = format!("{} {}", clean_title(&song.title), song.artist);
    let found = ask(http, "https://music.163.com/api/search/get", &[("s", &words), ("type", "1"), ("limit", "10")]).await?;
    let (mut lines, mut answered) = (None, found["result"].is_object());
    let hits = found["result"]["songs"].as_array().into_iter().flatten().filter(|hit| {
        let artists: Vec<&str> = hit["artists"].as_array().into_iter().flatten().filter_map(|a| a["name"].as_str()).collect();
        fits(song, hit["name"].as_str().unwrap_or(""), &artists, hit["duration"].as_f64().map(|ms| ms / 1000.0))
    });
    for hit in hits.take(3) {
        let id = hit["id"].to_string();
        let Some(got) = ask(http, "https://music.163.com/api/song/lyric/v1", &[("id", &id), ("lv", "0"), ("yv", "0")]).await else {
            answered = false;
            continue;
        };
        let timed = |key: &str, read: fn(&str) -> Vec<Line>| got[key]["lyric"].as_str().map(|l| only_sung(song, read(l))).filter(|l| !l.is_empty()).map(|lines| Lyrics { lines, source: "NetEase".into(), placed: false });
        if let Some(by_word) = timed("yrc", parse_yrc) {
            return Some(Some(by_word));
        }
        lines = lines.or_else(|| timed("lrc", parse_lrc));
    }
    answered.then_some(lines)
}

/// The first of the artists a player names: "Max Mustermann, Erika Musterfrau", "Max feat. Erika".
pub(crate) fn lead(artist: &str) -> &str {
    static GUEST: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\s*[,&/;]\s*|\s+(?:feat|ft|featuring)\b").expect("valid guest regex"));
    GUEST.split(artist.trim()).next().unwrap_or("")
}

async fn lrclib(http: &reqwest::Client, song: &Song) -> Option<Lyrics> {
    let title = clean_title(&song.title);
    let both = format!("{title} {}", song.artist);
    let (artist, lead) = (song.artist.trim(), lead(&song.artist));
    let mut without_times = None;
    // (It knows a song by its artist alone: with a guest's name behind it, it finds nothing.)
    let by_lead = [("track_name", title.as_str()), ("artist_name", lead)];
    for query in [&[("track_name", title.as_str()), ("artist_name", artist)][..], if lead == artist { &[] } else { &by_lead[..] }, &[("q", both.as_str())][..]] {
        if query.is_empty() {
            continue;
        }
        let Some(found) = ask(http, "https://lrclib.net/api/search", query).await else { continue };
        // (With no length to go by, the service's own first.)
        let off = |hit: &Value| song.length.map_or(0.0, |ours| (hit["duration"].as_f64().unwrap_or(0.0) - f64::from(ours)).abs());
        let best = found.as_array().into_iter().flatten().filter(|hit| {
            hit["syncedLyrics"].as_str().is_some_and(|s| !s.trim().is_empty()) && fits(song, hit["trackName"].as_str().unwrap_or(""), &[hit["artistName"].as_str().unwrap_or("")], hit["duration"].as_f64())
        });
        let lines = best.min_by(|a, b| off(a).total_cmp(&off(b))).and_then(|hit| hit["syncedLyrics"].as_str()).map(|l| only_sung(song, parse_lrc(l))).unwrap_or_default();
        if !lines.is_empty() {
            return Some(Lyrics { lines, source: "LRCLIB".into(), placed: false });
        }
        without_times = without_times.or_else(|| untimed(song, &found));
    }
    without_times
}

/// The words of a song that LRCLIB has without times.
fn untimed(song: &Song, found: &Value) -> Option<Lyrics> {
    // (Another pressing has the same words: the names tell, and the length only which is nearest.)
    let named = Song { length: None, ..song.clone() };
    let off = |hit: &&Value| song.length.map_or(0.0, |ours| (hit["duration"].as_f64().unwrap_or(0.0) - f64::from(ours)).abs());
    let text = |hit: &Value| hit["plainLyrics"].as_str().filter(|t| !t.trim().is_empty()).map(str::to_owned);
    // ("Angel of Death" fits "Angel", too.)
    let other = |hit: &&Value| plain(hit["trackName"].as_str().unwrap_or("")) != plain(&song.title);
    let hits = found.as_array()?.iter().filter(|hit| text(hit).is_some() && fits(&named, hit["trackName"].as_str().unwrap_or(""), &[hit["artistName"].as_str().unwrap_or("")], None));
    let hit = hits.min_by(|a, b| other(a).cmp(&other(b)).then(off(a).total_cmp(&off(b))))?;
    let length = song.length.or(hit["duration"].as_f64().map(|s| s as f32)).filter(|s| *s > 0.0)?;
    let lyrics = Lyrics { lines: only_sung(song, by_guess(&text(hit)?, length)), source: UNTIMED.into(), placed: false };
    // (Chinese and Japanese he could not tell apart by ear.)
    (!lyrics.lines.is_empty() && !lyrics.in_signs()).then_some(lyrics)
}

/// Words without times: the song's length shared out among the lines by their letters. A blank line
/// is a rest, and before the first one the band plays. ("[Chorus]" nobody sings.)
pub(crate) fn by_guess(text: &str, length: f32) -> Vec<Line> {
    let share = |line: &str| if line.trim().is_empty() { 40.0 } else { 14.0 + line.trim().chars().count() as f32 };
    let sung: Vec<&str> = text.trim().lines().filter(|line| !(line.trim().starts_with('[') && line.trim().ends_with(']'))).collect();
    let all: f32 = sung.iter().map(|line| share(line)).sum();
    let mut at = 0.07 * length;
    let mut lines = Vec::new();
    for line in sung {
        if !line.trim().is_empty() {
            lines.push(Line { at, text: line.trim().into(), words: Vec::new() });
        }
        at += 0.85 * length * share(line) / all;
    }
    lines
}

/// A name's letters and digits alone, without what players add to it.
fn plain(name: &str) -> String {
    clean_title(name).to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// Whether a hit is the song that plays, in the version that plays.
fn fits(song: &Song, title: &str, artists: &[&str], length: Option<f64>) -> bool {
    static VERSION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(remix|live|acoustic|instrumental|karaoke|sped up|slowed|nightcore|demo|cover)\b").expect("valid version regex"));
    let version = |title: &str| VERSION.find(title).map(|m| m.as_str().to_lowercase());
    let within = |a: &str, b: &str| !a.is_empty() && !b.is_empty() && (a.contains(b) || b.contains(a));
    let (ours, artist) = (plain(&song.title), plain(&song.artist));
    let same_length = match (song.length, length) {
        (Some(ours), Some(theirs)) => (f64::from(ours) - theirs).abs() <= f64::from(SAME_LENGTH),
        // (A player that tells no length leaves the names alone to go by.)
        (ours, _) => ours.is_none(),
    };
    // (A video's title often holds the artist: "Artist - Song (Clip)".)
    same_length && version(&song.title) == version(title) && within(&ours, &plain(title)) && artists.iter().any(|a| within(&artist, &plain(a)) || (!plain(a).is_empty() && ours.contains(&plain(a))))
}

// ------------------------------------------------------------------------------ reading ----

/// Synced lyrics (LRC: "[01:23.45] the line", several times before one line, word times as
/// "<01:23.45>word"), in order. Lines without a time, tags like "[ar: …]" and empty lines are
/// left out; "[offset: 250]" brings all of it that many milliseconds forward.
pub fn parse_lrc(text: &str) -> Vec<Line> {
    static LINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*\[(\d+):(\d+(?:\.\d+)?)\]").expect("valid line time"));
    static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<(\d+):(\d+(?:\.\d+)?)>").expect("valid word time"));
    static OFFSET: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?im)^\s*\[offset:\s*([+-]?\d+)\s*\]").expect("valid offset"));
    let text = &crate::image_viewer::html_unescape(text);
    let early = OFFSET.captures(text).and_then(|c| c[1].parse::<f32>().ok()).unwrap_or(0.0) / 1000.0;
    let seconds = |c: &regex::Captures| (c[1].parse::<f32>().unwrap_or(0.0) * 60.0 + c[2].parse::<f32>().unwrap_or(0.0) - early).max(0.0);
    let mut lines = Vec::new();
    for mut rest in text.lines() {
        let mut times = Vec::new();
        while let Some((at, length)) = LINE.captures(rest).map(|c| (seconds(&c), c[0].len())) {
            times.push(at);
            rest = &rest[length..];
        }
        let Some(&first) = times.first() else { continue };
        let stamps: Vec<(std::ops::Range<usize>, f32)> = WORD.captures_iter(rest).filter_map(|c| Some((c.get(0)?.range(), seconds(&c)))).collect();
        let line = if let Some((before, begins)) = stamps.first() {
            let mut pieces = vec![(first, *begins, &rest[..before.start])];
            for (i, (stamp, from)) in stamps.iter().enumerate() {
                // (The last word's end is told by a stamp behind it, or not at all.)
                let (end, to) = stamps.get(i + 1).map_or((rest.len(), from + 0.6), |(next, at)| (next.start, *at));
                pieces.push((*from, to, &rest[stamp.end..end]));
            }
            set(first, &pieces)
        } else {
            set(first, &[(first, first, rest)]).map(|line| Line { words: Vec::new(), ..line })
        };
        let Some(line) = line else { continue };
        lines.extend(times.into_iter().map(|at| Line { at, text: line.text.clone(), words: line.words.iter().map(|(from, to)| (from + at - first, to + at - first)).collect() }));
    }
    lines.sort_by(|a, b| a.at.total_cmp(&b.at));
    lines
}

/// NetEase's lyrics by the word: "[line from,for](word from,for,0)word …", in milliseconds.
pub fn parse_yrc(text: &str) -> Vec<Line> {
    static LINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*\[(\d+),\d+\]").expect("valid line time"));
    static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\((\d+),(\d+),\d+\)").expect("valid word time"));
    let seconds = |ms: &str| ms.parse::<f32>().unwrap_or(0.0) / 1000.0;
    let text = &crate::image_viewer::html_unescape(text);
    let mut lines: Vec<Line> = text
        .lines()
        .filter_map(|raw| {
            let begins = LINE.captures(raw)?;
            let stamps: Vec<(std::ops::Range<usize>, f32, f32)> = WORD.captures_iter(raw).filter_map(|c| Some((c.get(0)?.range(), seconds(&c[1]), seconds(&c[2])))).collect();
            let pieces: Vec<(f32, f32, &str)> = (0..stamps.len())
                .map(|i| (stamps[i].1, stamps[i].1 + stamps[i].2, &raw[stamps[i].0.end..stamps.get(i + 1).map_or(raw.len(), |next| next.0.start)]))
                .collect();
            set(seconds(&begins[1]), &pieces)
        })
        .collect();
    lines.sort_by(|a, b| a.at.total_cmp(&b.at));
    lines
}

/// Apple's times by the syllable, as they are handed on (TTML), and how long the recording is (s):
/// a `<p>` is a line, each `<span>` of it a syllable, and syllables with no blank between them are
/// one word.
fn parse_ttml(text: &str) -> Option<(Vec<Line>, f32)> {
    static PIECE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<(/?[\w:]+)([^>]*)>|[^<]+").expect("valid piece"));
    static TIME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"\b(begin|end|dur)="(?:(\d+):)?(?:(\d+):)?([\d.]+)s?""#).expect("valid time"));
    let number = |c: &regex::Captures, i: usize| c.get(i).and_then(|m| m.as_str().parse::<f32>().ok()).unwrap_or(0.0);
    // (Hours only stand before minutes.)
    let seconds = |c: &regex::Captures| if c.get(3).is_some() { number(c, 2) * 3600.0 + number(c, 3) * 60.0 + number(c, 4) } else { number(c, 2) * 60.0 + number(c, 4) };
    let times = |tag: &str| { let mut all = TIME.captures_iter(tag); Some((all.next().map(|c| seconds(&c))?, all.next().map(|c| seconds(&c))?)) };
    // (The line, its pieces, those of the voices behind it, the syllable that is open, whether it is theirs.)
    let (mut lines, mut behind) = (Vec::new(), Vec::new());
    let (mut at, mut pieces, mut theirs) = ((0.0, 0.0), Vec::<(f32, f32, String)>::new(), Vec::<(f32, f32, String)>::new());
    let (mut open, mut back, mut spoken) = (None::<(f32, f32)>, false, String::new());
    let body = text.split_once("<body")?.1;
    let length = TIME.captures(body.split('>').next()?).map(|c| seconds(&c))?;
    for c in PIECE.captures_iter(body) {
        let tag = &c.get(2).map_or("", |m| m.as_str());
        match c.get(1).map(|m| m.as_str()) {
            Some("p") => { (at, open, back) = (times(tag).unwrap_or_default(), None, false); (pieces, theirs, spoken) = Default::default(); }
            Some("span") if tag.contains("x-bg") => back = true,
            Some("span") => open = times(tag),
            Some("/span") => if open.take().is_none() { back = false; },
            Some("/p") => {
                let set = |of: &[(f32, f32, String)]| set(of.first()?.0, &of.iter().map(|(from, to, s)| (*from, *to, s.as_str())).collect::<Vec<_>>());
                // (Timed by the line alone: no syllables in it.)
                let line = if pieces.is_empty() { set(&[(at.0, at.0, std::mem::take(&mut spoken))]).map(|l| Line { words: Vec::new(), ..l }) } else { set(&pieces) };
                lines.extend(line);
                behind.extend(set(&theirs));
            }
            Some(_) => {}
            None => {
                let letters = crate::image_viewer::html_unescape(&c[0]);
                let of = if back { &mut theirs } else { &mut pieces };
                match (open, of.last_mut()) {
                    (Some((from, to)), _) => of.push((from, to, letters)),
                    (None, Some(last)) if letters.trim().is_empty() => last.2.push(' '),
                    _ => spoken.push_str(&letters),
                }
            }
        }
    }
    Some((with_those_behind(lines, behind), length))
}

/// The lines, and between them those of the voices behind them that nobody sings over.
fn with_those_behind(mut lines: Vec<Line>, behind: Vec<Line>) -> Vec<Line> {
    let over = |l: &Line| l.words.last().map_or(l.at, |w| w.1);
    let alone: Vec<Line> = behind.into_iter().filter(|b| lines.iter().all(|l| over(l) <= b.at + 0.1 || l.at >= over(b) - 0.1)).collect();
    lines.extend(alone);
    lines.sort_by(|a, b| a.at.total_cmp(&b.at));
    lines
}

/// Apple's lines among the answers Sonora keeps of a song; a line timed as one piece has no words.
fn parse_sonora(found: &Value) -> Vec<Line> {
    let seconds = |v: &Value| (v["secs"].as_f64().unwrap_or(0.0) + v["nanos"].as_f64().unwrap_or(0.0) / 1e9) as f32;
    let line = |l: &Value| {
        let at = seconds(&l["start"]);
        let pieces: Vec<(f32, f32, &str)> = l["words"].as_array().into_iter().flatten().map(|w| (seconds(&w["start"]), seconds(&w["end"]), w["text"].as_str().unwrap_or(""))).collect();
        if pieces.len() > 1 || l["text"].as_str().is_some_and(|t| pieces.len() == 1 && !t.trim().contains(' ')) {
            set(at, &pieces)
        } else {
            set(at, &[(at, at, l["text"].as_str()?)]).map(|l| Line { words: Vec::new(), ..l })
        }
    };
    let apples = found["hits"].as_array().into_iter().flatten().find(|hit| hit["source"] == EXACT);
    let all = apples.and_then(|hit| hit["lyrics"]["Synced"]["lines"].as_array()).map_or(&[][..], Vec::as_slice);
    let behind = all.iter().flat_map(|l| l["secondary"].as_array().into_iter().flatten()).filter_map(&line).collect();
    with_those_behind(all.iter().filter_map(&line).collect(), behind)
}

/// The line with a blank where its writer left one out behind a comma or a sentence's end: "here,
/// now.then" and "Oh...yes" were shown as one word (Sir, 2026-12-17: "this shouldn't happen").
/// "will.i.am", "U.S.A.", "P!nk", "10:30" and "24/7" are whole as they are.
fn apart(line: Line) -> Line {
    const MARKS: &str = ".,;:!?\u{2026}~\u{2013}\u{2014}";
    const OPENS: &str = "([\u{201C}";
    // (Where a word is cut: the place of each letter that begins a new one.)
    let cuts = |word: &[char]| -> Vec<usize> {
        let between = |c: char| MARKS.contains(c) || "()[]\"\u{201C}\u{201D}".contains(c);
        let mut runs = Vec::<(bool, usize, usize)>::new();
        for (i, c) in word.iter().enumerate() {
            match runs.last_mut() {
                Some(run) if run.0 == between(*c) => run.2 = i + 1,
                _ => runs.push((between(*c), i, i + 1)),
            }
        }
        // (A single letter is a word of its own at the front as "I", and at the end as "a" and "O" too.)
        let whole = |part: &[char], alone: &str| part.iter().filter(|c| c.is_alphabetic()).count() > 1 || part.len() == 1 && alone.contains(part[0]);
        let cut = |(k, run): (usize, &[(bool, usize, usize)])| {
            let [before, marks, after] = [0, 1, 2].map(|r| &word[run[r].1..run[r].2]);
            let both = whole(before, if k == 0 { "I" } else { "" }) && whole(after, if runs[k + 3..].iter().all(|r| r.0) { "IiAaOo" } else { "" });
            let cut = match marks.iter().filter(|c| MARKS.contains(**c)).count() {
                0 => marks.ends_with(&['(']) && both,
                _ if before[before.len() - 1].is_ascii_digit() && after[0].is_ascii_digit() => false,
                1 if marks.contains(&'!') => both && before.iter().any(|c| "aeiouyäöü".contains(c.to_ascii_lowercase())),
                1 if marks.contains(&'.') => both,
                // (A service that lost its umlauts writes "sch?n".)
                1 if marks == ['?'] => after[0].is_uppercase(),
                _ => true,
            };
            (run[1].0 && cut).then(|| run[1].2 - marks.iter().rev().take_while(|c| OPENS.contains(**c)).count())
        };
        runs.windows(3).enumerate().filter_map(cut).collect()
    };
    let (mut text, mut words) = (Vec::new(), Vec::new());
    for (w, word) in line.text.split_whitespace().enumerate() {
        let letters: Vec<char> = word.chars().collect();
        for part in [vec![0], cuts(&letters), vec![letters.len()]].concat().windows(2) {
            text.push(letters[part[0]..part[1]].iter().collect::<String>());
            if let Some((from, to)) = line.words.get(w) {
                let at = |letter: usize| from + (to - from) * letter as f32 / letters.len() as f32;
                words.push((at(part[0]), at(part[1])));
            }
        }
    }
    Line { text: text.join(" "), words, ..line }
}

/// Those of the lines that are sung: without the song's own name at the top, without who wrote
/// and mixed it, with the wide signs of Chinese type as plain ones and each word by itself.
fn only_sung(song: &Song, lines: Vec<Line>) -> Vec<Line> {
    static CREDIT: LazyLock<Regex> = LazyLock::new(|| {
        const ROLES: &str = "producer|composer|lyricist|arranger|(?:bass |acoustic |electric )?guitars?|bass|drums|keyboards?|piano|strings|(?:backing |lead )?vocals?|(?:mixing|mastering|recording)(?: engineer)?|engineer|programming|publisher|label|op|sp";
        const CHINESE: &str = "作词|作曲|编曲|制作|混音|母带|录音|监制|和声|吉他|贝斯|键盘|钢琴|弦乐|鼓|人声|演唱|原唱|统筹|策划|出品|发行|词|曲";
        Regex::new(&format!(r"(?i)^[\s(\[【「]*(?:(?:{CHINESE})[^:]{{0,12}}[:】」]|(?:{ROLES})\s*:|(?:lyrics|music|composed|produced|arranged|mixed|mastered)(?: (?:and|&) \w+)? by\b|written by\s*:|纯音乐)")).expect("valid credit regex")
    });
    // ("Rhodes Piano : Max Mustermann", "Recorded at Musterstadt Studios": only at a song's two ends, as
    // a sung line may look like it.)
    static THANKS: LazyLock<Regex> = LazyLock::new(|| {
        const NAMES: &str = r"(?:(?:[\p{Lu}\d&/(][^\s:]*|and|und|of|by|the|for|at|von|van|der|de|la|le)\s*)+";
        Regex::new(&format!(r"^(?:[\p{{Lu}}\d][^\s:]*\s+(?:{NAMES})?:\s*{NAMES}$|(?:Recorded|Mixed|Mastered|Produced|Published|Engineered|Licensed)\b(?: (?:and|&) \w+)? (?:at|by|in|to) \p{{Lu}}|/|.*(?:\b(?:Inc|Ltd|LLC|GmbH)\b|[©℗]))")).expect("valid thanks regex")
    });
    let letters = |s: &str| s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let names = [letters(&clean_title(&song.title)), letters(song.artist.split([',', '&', '/', ';']).next().unwrap_or(""))];
    let heading = |text: &str| {
        // Some tracks time the artist and song title as two separate lines before the intro.
        text.split_once(':').is_some_and(|(label, _)| matches!(letters(label).as_str(), "artist" | "songtitle" | "songstitle"))
            || [" - ", "\u{2013}", "\u{2014}"].iter().any(|dash| text.contains(dash)) && names.iter().all(|n| !n.is_empty() && letters(text).contains(n))
    };
    let plain_sign = |c: char| if ('\u{FF01}'..='\u{FF5E}').contains(&c) { char::from_u32(c as u32 - 0xFEE0).unwrap_or(c) } else { c };
    // (Chinese has blanks between its signs by now: `set`.)
    let credit = |text: &str| CREDIT.is_match(text) || CREDIT.is_match(&text.replace(' ', ""));
    let lines = lines.into_iter().map(|l| apart(Line { text: l.text.chars().map(plain_sign).collect(), ..l }));
    let lines: Vec<Line> = lines.enumerate().filter(|(i, l)| !credit(&l.text) && !(*i < 4 && heading(&l.text))).map(|(_, l)| l).collect();
    let thanks = |l: &&Line| THANKS.is_match(&l.text);
    let first = lines.iter().take_while(thanks).count();
    let last = lines.len() - lines[first..].iter().rev().take_while(thanks).count();
    lines[first..last].to_vec()
}

/// What a letter is written in: hanzi and kanji 1, katakana 2, hiragana 3, all others 0.
fn script(c: char) -> u8 {
    match c {
        '\u{3005}' | '\u{3400}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}' => 1,
        '\u{30A1}'..='\u{30FF}' => 2,
        '\u{3041}'..='\u{309F}' => 3,
        _ => 0,
    }
}

/// A line of its timed pieces (from, to, letters: syllables, or words with their blanks); None
/// when it is empty. Chinese and Japanese, written without blanks, get them: there every hanzi
/// is a word, and one begins where other signs follow hiragana.
fn set(at: f32, pieces: &[(f32, f32, &str)]) -> Option<Line> {
    let (mut text, mut words) = (String::new(), Vec::<(f32, f32)>::new());
    let (mut between, mut before) = (true, ' ');
    let kana = pieces.iter().any(|p| p.2.chars().any(|c| script(c) > 1));
    for (from, to, piece) in pieces {
        let share = (to - from) / piece.chars().count().max(1) as f32;
        for (i, c) in piece.chars().enumerate() {
            if c.is_whitespace() {
                between = true;
                continue;
            }
            // (The long stroke belongs to the kana it stands behind.)
            if c != '\u{30FC}' {
                between |= c.is_alphanumeric() && !"([\u{FF08}\u{300C}\u{300E}\u{3010}".contains(before) && (script(c) != script(before) && script(c) != 3 || script(c) == 1 && !kana);
                before = c;
            }
            let ends = from + share * (i + 1) as f32;
            match words.last_mut() {
                Some(word) if !between => word.1 = ends,
                first => {
                    if first.is_some() {
                        text.push(' ');
                    }
                    words.push((from + share * i as f32, ends));
                }
            }
            between = false;
            text.push(c);
        }
    }
    (!text.is_empty()).then_some(Line { at, text, words })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(title: &str, artist: &str, length: f32) -> Song {
        Song { title: title.into(), artist: artist.into(), length: Some(length) }
    }

    /// Two songs called "Home": the words of one are nobody's business in the other.
    #[test]
    fn sonoras_words_are_for_its_own_track() {
        let track = serde_json::json!({"id": "x", "title": "Night Lamps", "artists": ["Max Mustermann", "Erika Muster"]});
        assert!(is_the_track(&track, &song("Night Lamps", "Max Mustermann, Erika Muster", 200.0)));
        assert!(is_the_track(&track, &song("Night Lamps", "Erika Muster", 200.0)));
        assert!(is_the_track(&track, &song("Night Lamps", "", 200.0)), "a player that names no artist");
        assert!(!is_the_track(&track, &song("Night Lamps", "Somebody Else", 200.0)));
        assert!(!is_the_track(&track, &song("Day Lamps", "Max Mustermann", 200.0)));
    }

    #[test]
    fn a_guest_is_left_out_of_the_artist_asked_for() {
        for (named, first) in [("Max Mustermann, Erika Musterfrau", "Max Mustermann"), ("Max Mustermann feat. Erika", "Max Mustermann"), ("Max & Erika", "Max"), ("Featherweight", "Featherweight"), (" Max ", "Max"), ("", "")] {
            assert_eq!(lead(named), first, "{named}");
        }
        // (What is found under the first of them is the song of both.)
        let plays = Song { title: "Night Lamps".into(), artist: "Max Mustermann, Erika Musterfrau".into(), length: Some(122.1) };
        assert!(fits(&plays, "Night Lamps", &["Max Mustermann"], Some(122.0)));
    }

    #[test]
    fn only_the_version_that_plays_fits() {
        let plays = song("Night Lamps (feat. Erika Muster)", "Max Mustermann, Erika Muster", 200.4);
        assert!(fits(&plays, "Night Lamps", &["Max Mustermann"], Some(201.0)));
        assert!(fits(&plays, "Night Lamps", &["Somebody", "Erika Muster"], Some(198.5)));
        assert!(!fits(&plays, "Night Lamps", &["Max Mustermann"], Some(203.0)), "another length");
        assert!(!fits(&plays, "Night Lamps", &["Max Mustermann"], None), "a hit that tells no length");
        assert!(!fits(&plays, "Night Lamps (Live)", &["Max Mustermann"], Some(200.0)), "a live take of the same length");
        assert!(!fits(&plays, "Night Lamps", &["Somebody Else"], Some(200.0)), "somebody else's");
        assert!(!fits(&plays, "Morning", &["Max Mustermann"], Some(200.0)), "another song");
        let video = song("MAX MUSTERMANN - Night Lamps (Clip Officiel)", "A Label", 200.0);
        assert!(fits(&video, "Night Lamps", &["Max Mustermann"], Some(200.0)), "a video names its artist in its title");
        assert!(fits(&Song { length: None, ..plays }, "Night Lamps", &["Max Mustermann"], Some(90.0)), "a player that tells no length");
    }

    #[test]
    fn words_without_times_are_better_than_none() {
        let ours = song("The Long Way Home (Remastered 2011)", "Max Mustermann", 200.0);
        let hit = |title: &str, artist: &str, length: f64, words: Value| serde_json::json!({ "trackName": title, "artistName": artist, "duration": length, "plainLyrics": words, "syncedLyrics": null });
        let found = serde_json::json!([
            hit("The Long Way Home (Live)", "Max Mustermann", 200.0, "Another take".into()),
            hit("The Long Way Home", "Somebody Else", 200.0, "Another song".into()),
            hit("The Long Way Home", "Max Mustermann", 200.0, Value::Null),
            hit("The Long Way Home Again", "Max Mustermann", 200.0, "Another one of his".into()),
            hit("The Long Way Home", "Max Mustermann", 231.0, "A longer cut".into()),
            hit("The Long Way Home", "Max Mustermann", 207.0, "Lyrics by: Erika Musterfrau\nThe road is long\nand the lamps are low\n\n[Refrain]\nWalk with me tonight\n".into()),
        ]);
        let lyrics = untimed(&ours, &found).expect("the words without times");
        assert!(lyrics.guessed() && !lyrics.exact() && lyrics.lines[0].text == "The road is long", "{lyrics:?}");
        assert!(lyrics.lines.windows(2).all(|l| l[0].at < l[1].at) && lyrics.lines[0].at > 5.0 && lyrics.lines.last().unwrap().at < 190.0, "{lyrics:?}");
        let rest = |i: usize| lyrics.lines[i + 1].at - lyrics.lines[i].at;
        assert!(rest(1) > 1.5 * rest(0), "a blank line is a rest: {lyrics:?}");
        assert_eq!(untimed(&ours, &serde_json::json!([hit("The Long Way Home", "Max Mustermann", 200.0, "你好 世界\n你好 世界".into())])), None, "nothing he could tell apart");
        assert_eq!(untimed(&ours, &serde_json::json!([])), None);
        // (As soon as he has heard nearly all of them they are as good as any.)
        let timed = Lyrics { lines: lyrics.lines.iter().map(|l| Line { words: vec![(l.at, l.at + 0.3)], ..l.clone() }).collect(), ..lyrics };
        assert!(timed.guessed() && timed.by_word(), "what is sung behind the last line he has not heard");
        assert!(!Lyrics { placed: true, ..timed.clone() }.guessed());
        // (Half of its lines heard, and the others between them: he goes on listening, but they are of use.)
        let mut half = Lyrics { placed: true, ..timed };
        (0..half.lines.len() / 2).for_each(|l| half.lines[l].words.clear());
        assert!(half.guessed() && !half.rough() && Lyrics { placed: false, ..half.clone() }.rough());
        half.lines.iter_mut().for_each(|l| l.words.clear());
        assert!(half.rough());
    }

    #[test]
    fn lines_are_read_with_their_times() {
        let lines = parse_lrc("[ar: Max]\n[00:12.50] First line\n[00:17.00]Second line\r\n[01:02.00][00:30.250]  The chorus \n[00:40.00]\nno time");
        let read: Vec<(f32, &str)> = lines.iter().map(|l| (l.at, l.text.as_str())).collect();
        assert_eq!(read, [(12.5, "First line"), (17.0, "Second line"), (30.25, "The chorus"), (62.0, "The chorus")]);
        assert!(lines.iter().all(|l| l.words.is_empty()));
        assert_eq!(parse_lrc("[offset:+500]\n[00:10.00]Early")[0].at, 9.5);
        assert!(parse_lrc("just words\nno times").is_empty());
    }

    #[test]
    fn words_are_read_with_their_times() {
        let lines = parse_lrc("[00:10.00][01:10.00]<00:10.00>Light <00:10.50>the <00:11.00>ci<00:11.50>ty<00:12.00>");
        assert_eq!(lines[0].text, "Light the city");
        assert_eq!((lines[0].words.len(), lines[1].words.len()), (3, 3));
        let near = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).abs() < 0.1 && (a.1 - b.1).abs() < 0.1;
        assert!(near(lines[0].words[2], (11.0, 12.0)), "a word of two syllables: {:?}", lines[0].words);
        assert!(near(lines[1].words[0], (70.0, 70.5)), "sung again a minute later: {:?}", lines[1].words);
        let yrc = "{\"t\":0,\"c\":[]}\n[18940,3660](18940,270,0)We (19210,180,0)(light (19390,600,0)it)(19990,270,0) up\n[25000,500](25000,500,0)Hey";
        let lines = parse_yrc(yrc);
        assert_eq!(lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["We (light it) up", "Hey"]);
        assert!(near(lines[0].words[2], (19.39, 19.99)) && near(lines[0].words[3], (20.08, 20.26)), "{:?}", lines[0].words);
        assert_eq!(lines[0].at, 18.94);
    }

    /// Chinese and Japanese lines become words as well, each with its time; English ones stay as
    /// they were written.
    #[test]
    fn lines_without_blanks_become_words() {
        let words = |line: &str| parse_lrc(&format!("[00:01.00]{line}")).remove(0).text;
        assert_eq!(words("你好,世界OK吗"), "你 好, 世 界 OK 吗");
        assert_eq!(words("夜の街でラーメンを食べる(人々)"), "夜の 街で ラーメンを 食べる(人々)");
        assert_eq!(words("Rock'n'Roll, 24/7 (so-called) été"), "Rock'n'Roll, 24/7 (so-called) été");
        let line = &parse_yrc("[1000,900](1000,300,0)你(1300,300,0)好(1600,300,0)吗")[0];
        assert_eq!((line.text.as_str(), line.words.len()), ("你 好 吗", 3));
        assert!((line.words[1].0 - 1.3).abs() < 0.01 && Lyrics { lines: vec![line.clone()], source: String::new(), placed: false }.in_signs());
    }

    /// What a writer ran together is shown as the words it is, each with its share of the time.
    #[test]
    fn words_run_together_are_taken_apart() {
        let shown = |text: &str| apart(Line { at: 1.0, text: text.into(), words: Vec::new() }).text;
        for (written, words) in [
            ("the last evening.come in", "the last evening. come in"),
            ("see that.that", "see that. that"),
            ("Ahn,ahn,ahn...", "Ahn, ahn, ahn..."),
            ("Oh...yes", "Oh... yes"),
            ("Stop.I know,I do", "Stop. I know, I do"),
            ("Mr.Muster(oh)sings", "Mr. Muster (oh)sings"),
            ("wait\u{2014}no", "wait\u{2014} no"),
            ("Hey!you", "Hey! you"),
            ("What?No", "What? No"),
        ] {
            assert_eq!(shown(written), words);
        }
        for whole in ["will.i.am", "U.S.A.", "C.I.A", "a.m. P!nk", "sh!t", "10:30 and 1,000", "24/7", "No.1", "J.Lo", "Rock'n'Roll (so-called)", "w(h)ere", "(oh) ...and", "sch?n"] {
            assert_eq!(shown(whole), whole);
        }
        let line = apart(Line { at: 1.0, text: "evening.come in".into(), words: vec![(1.0, 2.2), (2.2, 2.5)] });
        assert_eq!(line.text, "evening. come in");
        assert!(line.words.len() == 3 && (line.words[1].0 - 1.8).abs() < 0.01 && line.words[1].1 == 2.2, "{:?}", line.words);
        assert_eq!(parse_lrc("[00:01.00]It&apos;s you &amp; me")[0].text, "It's you & me");
    }

    /// Apple's own times, from Sonora's store and as Better Lyrics hands them on; the voices behind
    /// a line are a line only where nobody sings over them.
    #[test]
    fn apples_times_are_read() {
        let time = |s: f32| serde_json::json!({"secs": s as u32, "nanos": ((s.fract() * 1000.0).round() as u32) * 1_000_000});
        let word = |from: f32, to: f32, text: &str| serde_json::json!({"start": time(from), "end": time(to), "text": text});
        let found = serde_json::json!({"hits": [
            {"source": "Spotify", "lyrics": {"Synced": {"lines": [{"start": time(9.0), "text": "Light the city", "words": []}]}}},
            {"source": "Apple Music", "lyrics": {"Synced": {"lines": [
                {"start": time(10.0), "text": "Light the city", "words": [word(10.0, 10.5, "Light "), word(10.5, 10.75, "the "), word(11.0, 11.5, "ci"), word(11.5, 12.0, "ty")], "secondary": [
                    {"start": time(11.0), "text": "ooh", "words": [word(11.0, 11.75, "ooh")]}, {"start": time(13.0), "text": "(light it)", "words": [word(13.0, 13.25, "(light "), word(13.25, 14.0, "it)")]}]},
                {"start": time(16.0), "text": "Once more", "words": []}]}}}]});
        let lines = parse_sonora(&found);
        assert_eq!(lines.iter().map(|l| (l.at, l.text.as_str(), l.words.len())).collect::<Vec<_>>(), [(10.0, "Light the city", 3), (13.0, "(light it)", 2), (16.0, "Once more", 0)]);
        assert_eq!(lines[0].words[2], (11.0, 12.0));
        assert!(parse_sonora(&serde_json::json!({"hits": [{"source": "Apple Music", "lyrics": "Plain"}]})).is_empty());
        let ttml = r#"<tt itunes:timing="Word"><head><x begin="1"/></head><body dur="3:15.200"><div begin="10.0" end="20.0"><p begin="10.0" end="12.0"><span begin="10.0" end="10.5">Light</span> <span begin="10.5" end="10.75">the</span> <span begin="11.0" end="11.5">ci</span><span begin="11.5" end="12.0">ty</span><span ttm:role="x-bg"><span begin="13.0" end="13.25">(light</span> <span begin="13.25" end="14.0">it)</span></span></p><p begin="1:02.5" end="1:05.0"><span begin="1:02.5" end="1:03.0">It&apos;s</span> <span begin="1:03.0" end="1:05.0">on</span></p></div></body></tt>"#;
        let (lines, length) = parse_ttml(ttml).unwrap();
        assert_eq!(lines.iter().map(|l| (l.at, l.text.as_str(), l.words.len())).collect::<Vec<_>>(), [(10.0, "Light the city", 3), (13.0, "(light it)", 2), (62.5, "It's on", 2)]);
        assert!((length - 195.2).abs() < 0.01 && parse_ttml("<tt/>").is_none());
        // (Lyrics of before 3.26.1 were moved by Whisper's own error: they are looked up anew.)
        assert!(serde_json::from_str::<Lyrics>(r#"{"lines": [], "source": "NetEase", "checked": true}"#).is_err());
    }

    /// What stands in the lines and is not sung, as NetEase has it, is not shown; a sung line that
    /// only looks like it is.
    #[test]
    fn only_what_is_sung_is_shown() {
        let plays = song("Night Lamps - Remastered 1996", "Max Mustermann, Erika Muster", 200.0);
        let shown = |text: &str| only_sung(&plays, parse_lrc(text)).into_iter().map(|l| l.text).collect::<Vec<_>>();
        let labels = "[00:01.00]Artist: max mustermann\n[00:01.48]Songs Title: night lamps\n[00:14.26]Night lamps\n[00:17.47]An artist: someone who paints";
        assert_eq!(shown(labels), ["Night lamps", "An artist: someone who paints"]);
        let credits = "[00:00.00]Night Lamps (Remastered) - Max Mustermann/Erika Muster\n[00:01.00]作词\u{FF1A}Max\n[00:02.00]\u{FF08}作曲 : Erika\u{FF09}\n[00:02.50]【编曲】Max\n[00:03.00]Lyrics by\u{FF1A}Max\n[00:04.00]Mixing Engineer: Erika\n[00:05.00]Bass Guitar\u{FF1A}Max\n[00:06.00]OP\u{FF1A}Muster Music\n";
        assert_eq!(shown(&format!("{credits}[00:12.00]Max Mustermann\u{FF0C} he sings night lamps\n[00:15.00]Written by the sea \u{FF08}yeah\u{FF09}\n[00:18.00]Bass in my bones\n[00:21.00]Open your eyes: see")), ["Max Mustermann, he sings night lamps", "Written by the sea (yeah)", "Bass in my bones", "Open your eyes: see"]);
        let ends = "[00:00.10]/Muster Music Inc./Muster Mu\n[00:00.20]Performance Arranger:Max Mustermann/Erika Muster\n[00:12.00]Mama: no\n[00:14.00]Night : Day\n[00:16.00]Elle a dit : Au revoir\n[03:00.00]Lead & Backing Vocals : Max Mustermann\n[03:01.00]E-muster CS-80 : Erika van Muster (Low) / Max Mustermann\n[03:02.00]Recorded and mixed at Musterstadt Studios\n";
        assert_eq!(shown(ends), ["Mama: no", "Night : Day", "Elle a dit : Au revoir"], "credits at both ends");
        assert!(shown("[00:00.00]纯音乐\u{FF0C}请欣赏").is_empty(), "nobody sings in it");
        let words = only_sung(&plays, parse_yrc("[0,900](0,900,0)作词: Max\n[1000,900](1000,400,0)Hey\u{FF0C} (1400,500,0)you"));
        assert_eq!((words.len(), words[0].text.as_str(), words[0].words.len()), (1, "Hey, you", 2));
    }

    /// The services for real: what each says about one famous song, in numbers.
    /// `cargo test --release the_lyrics_services -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn the_lyrics_services_answer() {
        let http = reqwest::Client::builder().timeout(Duration::from_secs(8)).user_agent("hud-lyrics/1.0").build().unwrap();
        let famous = song("Never Gonna Give You Up", "Rick Astley", 213.5);
        for found in [netease(&http, &famous).await.flatten(), lrclib(&http, &famous).await] {
            let found = found.expect("an answer");
            println!("{}: {} lines, by the word: {}", found.source, found.lines.len(), found.by_word());
            assert!(found.lines.len() > 20);
        }
    }
}
