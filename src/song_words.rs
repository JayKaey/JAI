//! What the song that plays says: "what did he just sing?", "what does this line mean?", "translate that line
//! into German", "what is this song about?". The words are those the Party Lyrics show; what they mean is told
//! by the language model, from these words alone.

use crate::lyric_source::{Line, Lyrics};
use crate::pattern::Regex;
use crate::runtime::LlmRuntime;
use std::sync::LazyLock;

/// What he wants to know of the words.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ask {
    /// The line just sung.
    Sung,
    /// What that line means.
    Means,
    /// That line, or the whole song, in another language (`None`: in the one it is not in).
    Into(Option<&'static str>, bool),
    /// What the song is about.
    About,
}

/// How long ago what he asks about was sung: asking takes a moment.
const ASKED: f32 = 3.0;

pub fn asked(text: &str) -> Option<Ask> {

    static SUNG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:wait )?what(?:s| did| does| do| is| was| are| were) (?:he|she|they|it|the singer|this guy|that guy) (?:just |even )?(?:sing|singing)(?: there| just now| right now| here)?$|^(?:what was|say|repeat|read)(?: me)? (?:that|the last) (?:line|lyric)(?: of the song| again)?$|^was sing(?:t|en) (?:er|sie|die|der sänger|die sängerin)(?: da| gerade| hier)*$|^was ha(?:t|ben) (?:er|sie|die|der sänger|die sängerin)(?: da| gerade| eben)* gesungen$|^(?:was|wie) war die letzte (?:zeile|textzeile)$").expect("a question about a song's words"));
    static MEANS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^what (?:does|did) (?:this|that|the|the last) (?:line|lyric|verse) (?:even )?mean$|^whats? (?:is )?the meaning of (?:this|that|the last) (?:line|lyric|verse)$|^explain (?:this|that|the last) (?:line|lyric|verse)(?: to me)?$|^what do(?:es)? (?:he|she|they) mean (?:by|with) (?:this|that) (?:line|lyric|verse)$|^was (?:bedeutet|heißt|heisst) (?:diese|die|die letzte) (?:zeile|textzeile)$|^erkläre? (?:mir )?(?:diese|die|die letzte) (?:zeile|textzeile)$").expect("a question about a song's words"));
    static INTO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^translate (?:(?:this|that|the last|the) (?:line|lyric|verse)|(?P<all>(?:the|these|this|that) (?:lyrics|song(?: lyrics)?|songs lyrics|words of (?:the|this) song)))(?: for me)?(?: (?:in)?to (?P<to>\w+))?$|^what(?:s| is| does) (?:this|that|the last) line (?:mean )?in (?P<in>\w+)$|^(?:übersetze?|übersetz) (?:mir )?(?:(?:diese|die|die letzte) (?:zeile|textzeile)|(?P<alles>das lied|dieses lied|den song|diesen song|den (?:lied|song)?text|die lyrics))(?: ins (?P<ins>\w+))?$").expect("a question about a song's words"));
    static ABOUT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^what(?:s| is) (?:this|that|the) (?:song|track) (?:really |actually |even )?about$|^what(?:s| is| are| was| were) (?:he|she|they|the singer) (?:even |actually )?singing about$|^what(?:s| is) the (?:meaning|message|story) (?:of|behind) (?:this|that|the) (?:song|track)$|^(?:explain|summari[sz]e) (?:this song|that song|the song|the lyrics|these lyrics)(?: to me| for me)?$|^what does (?:this|that|the) song mean$|^what do (?:the|these) lyrics mean$|^(?:worum|um was) gehts?(?: es)?(?: eigentlich)? in (?:dem|diesem) (?:lied|song|text)(?: eigentlich)?$|^wovon handelt (?:das|dieses|der|dieser) (?:lied|song)(?: eigentlich)?$|^was bedeutet (?:das|dieses|der|dieser) (?:lied|song)$|^worüber sing(?:t|en) (?:er|sie|die)(?: da| hier| eigentlich)*$").expect("a question about a song's words"));

    let s = crate::intents::normalize(text);
    if s.split(' ').count() > 12 {
        return None;
    }
    if SUNG.is_match(&s) {
        Some(Ask::Sung)
    } else if MEANS.is_match(&s) {
        Some(Ask::Means)
    } else if let Some(c) = INTO.captures(&s) {
        let into = ["to", "in", "ins"].iter().find_map(|name| c.name(name)).map(|word| word.as_str());
        // ("Translate this line into code": no language.)
        let language = into.map(crate::translate::language);
        (language != Some(None)).then(|| Ask::Into(language.flatten(), c.name("all").or(c.name("alles")).is_some()))
    } else {
        ABOUT.is_match(&s).then_some(Ask::About)
    }
}

/// As `asked`, but "this line" is a line of a song only while one plays (else what he selected).
pub async fn wanted(text: &str) -> Option<Ask> {
    let ask = asked(text)?;
    let line = matches!(ask, Ask::Means | Ask::Into(_, false));
    (!line || crate::music::now_playing().await.is_some_and(|now| now.playing)).then_some(ask)
}

/// The earliest day of a song's recordings in MusicBrainz' answer ("1972-03-25", "1972").
fn earliest(found: &serde_json::Value, title: &str) -> Option<String> {
    let same = crate::music::compact(title);
    let dates = found["recordings"].as_array()?.iter().filter(|one| one["score"].as_i64() >= Some(85) && one["title"].as_str().is_some_and(|t| crate::music::compact(t) == same));
    // (A year alone counts as its end: "1972" is no earlier than "1972-03-25".)
    dates.filter_map(|one| one["first-release-date"].as_str()).filter(|day| day.len() >= 4).min_by_key(|day| format!("{day:~<10}")).map(String::from)
}

/// Songs of these names in Apple's catalogue.
async fn catalogue(title: &str, artist: &str) -> Result<serde_json::Value, String> {
    let what = [("term", format!("{artist} {title}")), ("entity", "song".into()), ("limit", "50".into())];
    let url = reqwest::Url::parse_with_params("https://itunes.apple.com/search", what).map_err(|e| e.to_string())?;
    crate::image_viewer::get_json(url.as_str(), std::time::Duration::from_secs(8)).await
}

/// The same song by the same artist among them.
fn same<'a>(found: &'a serde_json::Value, title: &str, artist: &str) -> Vec<&'a serde_json::Value> {
    let (title, artist) = (crate::music::compact(title), crate::music::compact(artist));
    let is = |one: &serde_json::Value, key: &str| one[key].as_str().map(crate::music::compact).unwrap_or_default();
    found["results"].as_array().into_iter().flatten().filter(|one| is(one, "trackName") == title && is(one, "artistName").contains(&artist)).collect()
}

fn first_year(found: &serde_json::Value, title: &str, artist: &str) -> Option<String> {
    same(found, title, artist).into_iter().filter_map(|one| one["releaseDate"].as_str()?.get(..4)).min().map(String::from)
}

/// An artist's newest album or song that is out, and its year: Apple's catalogue knows it.
pub async fn newest(artist: &str, album: bool) -> Result<(String, String), String> {
    let ask = |what: &'static str, with: Vec<(&'static str, String)>| async move {
        let url = reqwest::Url::parse_with_params(&format!("https://itunes.apple.com/{what}"), with).map_err(|e| e.to_string())?;
        crate::image_viewer::get_json(url.as_str(), std::time::Duration::from_secs(8)).await
    };
    let sorry = |e: String| {
        tracing::info!("[MUSIC] Nobody says what is newest: {e}");
        "I can't look that up just now, Sir.".to_string()
    };
    let none = || format!("I can't find a new {} of {artist}, Sir.", if album { "album" } else { "song" });
    let who = ask("search", vec![("term", artist.into()), ("entity", "musicArtist".into()), ("limit", "5".into())]).await.map_err(sorry)?;
    let all = who["results"].as_array().cloned().unwrap_or_default();
    let named = |one: &&serde_json::Value| one["artistName"].as_str().is_some_and(|name| crate::music::compact(name) == crate::music::compact(artist));
    let id = all.iter().find(named).or(all.first()).and_then(|one| one["artistId"].as_i64()).ok_or_else(none)?;
    let entity = if album { "album" } else { "song" };
    let found = ask("lookup", vec![("id", id.to_string()), ("entity", entity.into()), ("limit", "100".into()), ("sort", "recent".into())]).await.map_err(sorry)?;
    newest_of(&found, album, &chrono::Utc::now().format("%Y-%m-%d").to_string()).ok_or_else(none)
}

/// The newest of them that is out by `today`, a live, a deluxe or a collected edition only where there is nothing else.
fn newest_of(found: &serde_json::Value, album: bool, today: &str) -> Option<(String, String)> {
    // ("Prelude (Original 1976 Masters)" came out in 2026; "Master of Puppets" is a name.)
    static AGAIN: LazyLock<Regex> = LazyLock::new(|| {
        crate::pattern::re(r"(?i)\b(?:live|deluxe|remaster(?:ed)?|anniversary|greatest|best of|edition|remix(?:ed)?|instrumentals?|karaoke|orchestral)\b|- (?:ep|single)$|[(\[][^)\]]*\b(?:masters?|version|mix|demos?|sessions?|reissue|acoustic|bonus)\b")
    });
    let key = if album { "collectionName" } else { "trackName" };
    let name = |one: &serde_json::Value| one[key].as_str().unwrap_or("").to_string();
    let out = |one: &&serde_json::Value| !name(one).is_empty() && one["releaseDate"].as_str().and_then(|day| day.get(..10)).is_some_and(|day| day <= today) && (!album || one["trackCount"].as_i64() >= Some(5));
    let all: Vec<&serde_json::Value> = found["results"].as_array()?.iter().filter(out).collect();
    let new: Vec<&&serde_json::Value> = all.iter().filter(|one| !AGAIN.is_match(&name(one))).collect();
    let day = |one: &serde_json::Value| one["releaseDate"].as_str().map(String::from);
    let one = new.into_iter().max_by_key(|one| day(one)).or(all.iter().max_by_key(|one| day(one)))?;
    Some((crate::music_lyrics::clean_title(&name(one)), day(one)?.get(..4)?.to_string()))
}

/// "What genre is this song?"
pub async fn genre(title: &str, artist: &str) -> String {
    let (title, artist) = (crate::music_lyrics::clean_title(title), crate::lyric_source::lead(artist));
    match catalogue(&title, &artist).await {
        Ok(songs) => match same(&songs, &title, &artist).into_iter().find_map(|one| one["primaryGenreName"].as_str()) {
            Some(genre) => format!("{title} is filed under {}, Sir.", genre.replace('/', " and ")),
            None => format!("I can't find the genre of {title}, Sir."),
        },
        Err(e) => {
            tracing::info!("[MUSIC] Nobody says a song's genre: {e}");
            "I can't look that up just now, Sir.".into()
        }
    }
}

/// "When did this song come out?"
pub async fn came_out(title: &str, artist: &str) -> String {
    use chrono::Datelike;
    let (title, artist) = (crate::music_lyrics::clean_title(title), crate::lyric_source::lead(artist));
    let query = format!("recording:\"{}\" AND artist:\"{}\"", title.replace('"', ""), artist.replace('"', ""));
    let found = match reqwest::Url::parse_with_params("https://musicbrainz.org/ws/2/recording", [("query", query.as_str()), ("limit", "100"), ("fmt", "json")]) {
        Ok(url) => crate::image_viewer::get_json(url.as_str(), std::time::Duration::from_secs(8)).await,
        Err(e) => Err(e.to_string()),
    };
    let mut day = found.as_ref().ok().and_then(|found| earliest(found, &title));
    if day.is_none() {
        // (MusicBrainz is often too busy to answer.)
        match catalogue(&title, &artist).await {
            Ok(songs) => day = first_year(&songs, &title, &artist),
            Err(e) if found.is_err() => {
                tracing::info!("[MUSIC] Nobody says when a song came out: {e}");
                return "I can't look that up just now, Sir.".into();
            }
            Err(_) => {}
        }
    }
    let Some(day) = day else { return format!("I can't find when {title} came out, Sir.") };
    let whole = |day: &str| chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d").ok();
    let when = whole(&day).map(|d| format!("on {} {}", d.day(), d.format("%B %Y"))).or_else(|| whole(&format!("{day}-01")).map(|d| format!("in {}", d.format("%B %Y")))).unwrap_or_else(|| format!("in {day}"));
    let years = day[..4].parse().map_or(0, |year: i32| chrono::Local::now().year() - year);
    format!("{title} came out {when}{}, Sir.", if years > 1 { format!(", {years} years ago") } else { String::new() })
}

/// The line sung at that moment, with the one before it where that runs on into it.
fn sung(lines: &[Line], at: f32) -> Option<(usize, usize)> {
    let last = lines.iter().rposition(|line| line.at <= at && !line.text.trim().is_empty())?;
    let first = last.checked_sub(1).filter(|before| lines[last].at - lines[*before].at < 9.0 && !lines[*before].text.trim().is_empty()).unwrap_or(last);
    Some((first, last))
}

fn told(lines: &[Line]) -> Vec<&str> {
    lines.iter().map(|line| line.text.trim()).filter(|text| !text.is_empty()).collect()
}

/// The words once each, as far as a small model reads them in a few seconds.
fn once(lyrics: &Lyrics) -> String {
    let (mut said, mut words) = (std::collections::HashSet::new(), String::new());
    for line in told(&lyrics.lines) {
        if words.len() < 3_000 && said.insert(line.to_lowercase()) {
            words.push_str(line);
            words.push('\n');
        }
    }
    words
}

pub async fn answer(llm: &LlmRuntime, ask: Ask) -> String {
    let (song, here, lyrics) = match crate::music::song_and_words().await {
        Ok(found) => found,
        Err(why) => return why,
    };
    let named = if song.artist.is_empty() { song.title.clone() } else { format!("{} by {}", song.title, song.artist) };
    const SILENT: &str = "I can't tell just now, Sir: my language model is not answering.";
    if ask == Ask::About {
        const TELLS: &str = "You are told the words of a song. Say what the song is about in two short, plain sentences: its story or its feeling. Do not quote it, do not judge it, and add nothing that its words do not say.";
        return crate::brain::one_shot(llm, TELLS, &format!("The song: {named}\n\n{}", once(&lyrics)), 100).await.unwrap_or_else(|| SILENT.into());
    }
    if let Ask::Into(into, true) = ask {
        let words = once(&lyrics);
        let into = into.unwrap_or(if crate::brain::looks_german(&words) { "English" } else { "German" });
        let how = format!("{} Keep one line for each line.", crate::translate::instruction(into));
        return match crate::brain::one_shot(llm, &how, &words, 1_200).await {
            Some(words) => format!("{named}, in {into}:\n{words}\nSpoken: Here it is in {into}, Sir."),
            None => SILENT.into(),
        };
    }
    let Some((first, last)) = sung(&lyrics.lines, here - ASKED) else { return "Nothing has been sung yet, Sir.".into() };
    let line = told(&lyrics.lines[first..=last]);
    match ask {
        Ask::Into(into, _) => {
            let line = line.join(" ");
            let into = into.unwrap_or(if crate::brain::looks_german(&line) { "English" } else { "German" });
            match crate::brain::one_shot(llm, &crate::translate::instruction(into), &line, 120).await {
                Some(words) => {
                    let (shown, said) = crate::translate::reply(into, &words);
                    format!("{line}\n{shown}\nSpoken: {said}, Sir.")
                }
                None => SILENT.into(),
            }
        }
        Ask::Means => {
            const TELLS: &str = "You are told a line of a song and the lines around it. Say in one short, plain sentence what that line means there. Do not repeat the line, do not judge it.";
            let around = told(&lyrics.lines[first.saturating_sub(3)..(last + 3).min(lyrics.lines.len())]).join("\n");
            let asks = format!("The song: {named}\n\nAround the line:\n{around}\n\nThe line:\n{}", line.join(" "));
            match crate::brain::one_shot(llm, TELLS, &asks, 70).await {
                Some(means) => format!("{}\n{means}\nSpoken: {means}", line.join(" ")),
                None => SILENT.into(),
            }
        }
        _ => format!("{}\nSpoken: {}.", line.join("\n"), line.join(", ").trim_end_matches(['.', ','])),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_album_is_the_last_one_made_and_not_the_last_one_sold() {
        let one = |name: &str, day: &str, tracks: u32| serde_json::json!({"collectionName": name, "trackName": name, "releaseDate": format!("{day}T08:00:00Z"), "trackCount": tracks});
        let found = serde_json::json!({"results": [
            {"wrapperType": "artist"}, one("Night Drive (Live)", "2026-02-13", 20), one("Tomorrow's Album", "2027-03-01", 11), one("Night Drive (Deluxe Version)", "2025-08-01", 24),
            one("One Song - Single", "2026-05-01", 1), one("Night Drive", "2025-06-01", 11), one("First Steps", "2019-01-01", 10), one("First Steps (Original 1976 Masters)", "2026-10-02", 10),
        ]});
        assert_eq!(newest_of(&found, true, "2026-12-29"), Some(("Night Drive".into(), "2025".into())));
        let only = serde_json::json!({"results": [one("On Stage (Live)", "2026-02-13", 20)]});
        assert!(newest_of(&only, true, "2026-12-29").is_some_and(|(name, _)| name.starts_with("On Stage")));
        assert_eq!(newest_of(&serde_json::json!({"results": []}), true, "2026-12-29"), None);
    }

    #[test]
    fn questions_about_a_songs_words_are_told_apart() {
        for (said, ask) in [
            ("What did he just sing?", Ask::Sung),
            ("What are they singing there?", Ask::Sung),
            ("What was that line?", Ask::Sung),
            ("Was singt er da gerade?", Ask::Sung),
            ("Was hat sie gerade gesungen?", Ask::Sung),
            ("What does this line mean?", Ask::Means),
            ("Explain that lyric to me", Ask::Means),
            ("Was bedeutet diese Zeile?", Ask::Means),
            ("Translate that line", Ask::Into(None, false)),
            ("Translate this line into German", Ask::Into(Some("German"), false)),
            ("What's that line in Spanish?", Ask::Into(Some("Spanish"), false)),
            ("Translate the lyrics into German", Ask::Into(Some("German"), true)),
            ("Translate this song", Ask::Into(None, true)),
            ("Übersetz mir die letzte Zeile ins Englische", Ask::Into(Some("English"), false)),
            ("What is this song about?", Ask::About),
            ("What's he singing about?", Ask::About),
            ("What's the meaning of this song?", Ask::About),
            ("Worum geht es in dem Lied?", Ask::About),
            ("Wovon handelt der Song eigentlich?", Ask::About),
        ] {
            assert_eq!(asked(said), Some(ask), "{said}");
        }
        for said in ["What is this song?", "What's this book about?", "What did he just say?", "Translate good morning into German", "Translate this line into code", "Explain this", "What does this error mean?", "Who sings this?", "Sing a song", "What is the song of the summer about to be"] {
            assert_eq!(asked(said), None, "{said}");
        }
    }

    #[test]
    fn the_line_just_sung_is_the_one_he_asks_about() {
        let lines: Vec<Line> = [(4.0, "one"), (8.0, "two"), (30.0, "three"), (33.0, ""), (40.0, "four")].map(|(at, text)| Line { at, text: text.into(), words: Vec::new() }).into();
        let at = |s: f32| sung(&lines, s).map(|(a, b)| told(&lines[a..=b]).join("/"));
        assert_eq!(at(2.0), None);
        assert_eq!(at(5.0).as_deref(), Some("one"));
        assert_eq!(at(9.0).as_deref(), Some("one/two"));
        assert_eq!(at(31.0).as_deref(), Some("three"), "the one before is long over");
        assert_eq!(at(35.0).as_deref(), Some("three"));
        let song = Lyrics { lines, source: String::new(), placed: true };
        assert_eq!(once(&song), "one\ntwo\nthree\nfour\n");
        let found = serde_json::json!({"recordings": [
            {"score": 100, "title": "First Song", "first-release-date": "1994-07-01"},
            {"score": 100, "title": "First Song", "first-release-date": "1972"},
            {"score": 100, "title": "First Song", "first-release-date": "1972-03-25"},
            {"score": 100, "title": "First Song"},
            {"score": 90, "title": "First Song (Medley)", "first-release-date": "1950"},
            {"score": 40, "title": "First Song", "first-release-date": "1951"},
        ]});
        assert_eq!(earliest(&found, "First Song").as_deref(), Some("1972-03-25"));
        assert_eq!(earliest(&found, "Second Song"), None);
        let found = serde_json::json!({"results": [
            {"trackName": "First Song", "artistName": "The Band & Friends", "releaseDate": "1975-01-01T08:00:00Z"},
            {"trackName": "First Song", "artistName": "The Band", "releaseDate": "1972-01-01T12:00:00Z", "primaryGenreName": "Hard Rock"},
            {"trackName": "First Song (Live)", "artistName": "The Band", "releaseDate": "1970-01-01T12:00:00Z"},
            {"trackName": "First Song", "artistName": "Someone Else", "releaseDate": "1960-01-01T12:00:00Z"},
        ]});
        assert_eq!(first_year(&found, "First Song", "The Band").as_deref(), Some("1972"));
        assert_eq!(first_year(&found, "Second Song", "The Band"), None);
    }
}
