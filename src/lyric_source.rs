//! Where a song's timed words come from: those kept from before, else NetEase (word by word) and
//! LRCLIB (mostly line by line), and only ever those of the very version that plays: the lyrics
//! of a remix or a live take run off by seconds (Sir, 2026-12-16).

use crate::music_lyrics::clean_title;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::LazyLock;
use std::time::Duration;

/// How far two versions' lengths may be apart (s) and still be one recording.
const SAME_LENGTH: f32 = 2.0;
/// What found lyrics are kept under (`kit::put`).
const KEPT: &str = "lyrics";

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
    /// Whisper has heard whether the whole of it is off (`lyric_ear`).
    #[serde(default)]
    pub checked: bool,
}

impl Lyrics {
    pub fn by_word(&self) -> bool {
        self.lines.iter().any(|l| !l.words.is_empty())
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

/// The timed words of `song`: the kept ones, else the best of what is found now. LRCLIB answers at
/// once and NetEase takes seconds: `early` gets the first one's lines meanwhile.
pub async fn find(song: &Song, early: impl Fn(Lyrics) + Send + Sync) -> Option<Lyrics> {
    let key = song.key();
    if let Some(kept) = crate::kit::get(KEPT, &key).and_then(|v| serde_json::from_value::<Lyrics>(v).ok()) {
        return Some(Lyrics { lines: only_sung(song, kept.lines), ..kept });
    }
    let http = reqwest::Client::builder().timeout(Duration::from_secs(8)).user_agent("hud-lyrics/1.0").build().ok()?;
    let (netease, lrclib) = tokio::join!(netease(&http, song), async {
        let lines = lrclib(&http, song).await;
        lines.iter().cloned().for_each(&early);
        lines
    });
    let answered = netease.is_some();
    let best = match netease.flatten() {
        Some(words) if words.by_word() => words,
        lines => lrclib.or(lines)?,
    };
    // (Where NetEase gave no answer, the next time may bring the words' own times.)
    if answered {
        keep(song, &best);
    }
    Some(best)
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
        let timed = |key: &str, read: fn(&str) -> Vec<Line>| got[key]["lyric"].as_str().map(|l| only_sung(song, read(l))).filter(|l| !l.is_empty()).map(|lines| Lyrics { lines, source: "NetEase".into(), checked: false });
        if let Some(by_word) = timed("yrc", parse_yrc) {
            return Some(Some(by_word));
        }
        lines = lines.or_else(|| timed("lrc", parse_lrc));
    }
    answered.then_some(lines)
}

async fn lrclib(http: &reqwest::Client, song: &Song) -> Option<Lyrics> {
    let title = clean_title(&song.title);
    let both = format!("{title} {}", song.artist);
    for query in [&[("track_name", title.as_str()), ("artist_name", song.artist.trim())][..], &[("q", both.as_str())][..]] {
        let Some(found) = ask(http, "https://lrclib.net/api/search", query).await else { continue };
        // (With no length to go by, the service's own first.)
        let off = |hit: &Value| song.length.map_or(0.0, |ours| (hit["duration"].as_f64().unwrap_or(0.0) - f64::from(ours)).abs());
        let best = found.as_array().into_iter().flatten().filter(|hit| {
            hit["syncedLyrics"].as_str().is_some_and(|s| !s.trim().is_empty()) && fits(song, hit["trackName"].as_str().unwrap_or(""), &[hit["artistName"].as_str().unwrap_or("")], hit["duration"].as_f64())
        });
        let lines = best.min_by(|a, b| off(a).total_cmp(&off(b))).and_then(|hit| hit["syncedLyrics"].as_str()).map(|l| only_sung(song, parse_lrc(l))).unwrap_or_default();
        if !lines.is_empty() {
            return Some(Lyrics { lines, source: "LRCLIB".into(), checked: false });
        }
    }
    None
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

/// Those of the lines that are sung: without the song's own name at the top, without who wrote
/// and mixed it, and with the wide signs of Chinese type as plain ones.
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
    let heading = |text: &str| [" - ", "\u{2013}", "\u{2014}"].iter().any(|dash| text.contains(dash)) && names.iter().all(|n| !n.is_empty() && letters(text).contains(n));
    let plain_sign = |c: char| if ('\u{FF01}'..='\u{FF5E}').contains(&c) { char::from_u32(c as u32 - 0xFEE0).unwrap_or(c) } else { c };
    // (Chinese has blanks between its signs by now: `set`.)
    let credit = |text: &str| CREDIT.is_match(text) || CREDIT.is_match(&text.replace(' ', ""));
    let lines = lines.into_iter().map(|l| Line { text: l.text.chars().map(plain_sign).collect(), ..l });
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
        assert!((line.words[1].0 - 1.3).abs() < 0.01 && Lyrics { lines: vec![line.clone()], source: String::new(), checked: false }.in_signs());
    }

    /// What stands in the lines and is not sung, as NetEase has it, is not shown; a sung line that
    /// only looks like it is.
    #[test]
    fn only_what_is_sung_is_shown() {
        let plays = song("Night Lamps - Remastered 1996", "Max Mustermann, Erika Muster", 200.0);
        let shown = |text: &str| only_sung(&plays, parse_lrc(text)).into_iter().map(|l| l.text).collect::<Vec<_>>();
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
