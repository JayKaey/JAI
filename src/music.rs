//! Music: "play my playlist JaysRock", "play Back in Black in JaysRock", "pause the music",
//! "what's playing?".
//!
//! * Names are matched fuzzily and phonetically against Sir's library, so Whisper's "Jays Rock",
//!   "Jay's Rock", "jayrock" or "chase rock" all find the playlist "Jays Rock".
//! * The library is what Sir already has: the Spotify library Sonora (his Spotify client) keeps in
//!   `%LOCALAPPDATA%\sonora\cache.sqlite`, aliases Sir taught JAI (`music_library` table in
//!   `jai_memory.db`), and local playlists / audio files from the file index.
//! * Sonora receives local paths and provider links directly through its supported single-
//!   instance command-line handoff. Spotify uses its own URI handler. The selected player's
//!   Windows media session verifies playback; opening a search never counts as playing.

use crate::tools::str_arg;
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};
use strsim::jaro_winkler;
use tracing::{info, warn};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
    Playlist,
    Track,
    Album,
    Artist,
    LocalPlaylist,
    LocalFile,
}

impl ItemKind {
    fn label(self) -> &'static str {
        match self {
            Self::Playlist | Self::LocalPlaylist => "playlist",
            Self::Track | Self::LocalFile => "song",
            Self::Album => "album",
            Self::Artist => "artist",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LibraryItem {
    pub kind: ItemKind,
    pub name: String,
    /// `spotify:playlist:…`, `spotify:track:…` or a file path.
    pub uri: String,
    pub artist: String,
    pub source: &'static str,
}

/// What the active media session is playing.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct NowPlaying {
    pub app: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playing: bool,
    /// Where in the track it is now (seconds), when the player says (its timeline).
    pub position: Option<f32>,
    /// When `position` was true. (Asking every player takes a while: the lyrics ran late by
    /// it while the moment the answer came was taken for this one, Sir's PC 2026-12-15.)
    #[serde(skip)]
    pub position_at: Option<std::time::Instant>,
    /// How long the track is (s), and how fast it plays (1 unless the player says).
    pub length: Option<f32>,
    pub rate: Option<f32>,
}

impl NowPlaying {
    /// Where in the track it is at this moment (s).
    fn here(&self) -> f32 {
        self.position.unwrap_or_default() + self.position_at.filter(|_| self.playing).map_or(0.0, |at| at.elapsed().as_secs_f32())
    }

    pub fn describe(&self) -> String {
        let who = if self.artist.is_empty() { String::new() } else { format!(" by {}", self.artist) };
        format!("{}{who} ({}, {})", self.title, player_name(&self.app), if self.playing { "playing" } else { "paused" })
    }

    /// One thing about what plays, as he says it: its "album", its "artist", how "long" it is or
    /// how much is "left".
    fn told(&self, ask: &str) -> String {
        let span = |secs: f32| crate::reminders::spoken_duration(secs.round() as i64);
        let length = self.length.filter(|secs| *secs >= 1.0);
        match ask {
            "album" if self.album.trim().is_empty() => format!("The player names no album for {}, Sir.", self.title),
            "album" => format!("{} is on {}, Sir.", self.title, self.album.trim()),
            "artist" if !self.artist.is_empty() => format!("That's {}, Sir.", self.artist),
            "left" => match (length, self.position) {
                (Some(length), Some(at)) => format!("{} to go, Sir.", span((length - at - self.position_at.map_or(0.0, |then| if self.playing { then.elapsed().as_secs_f32() } else { 0.0 })).max(0.0))),
                _ => "The player doesn't say how far it is, Sir.".into(),
            },
            "long" => length.map_or_else(|| "The player doesn't say how long it is, Sir.".into(), |length| format!("{} is {} long, Sir.", self.title, span(length))),
            _ => format!("This is {}, Sir.", self.title),
        }
    }
}

fn player_name(app: &str) -> String {
    let a = app.to_lowercase();
    if a.contains("spotify") {
        "Spotify".into()
    } else if a.contains("sonora") {
        "Sonora".into()
    } else if a.contains("chrome") {
        "Chrome".into()
    } else if a.contains("edge") {
        "Edge".into()
    } else if a.contains("firefox") {
        "Firefox".into()
    } else {
        app.trim_end_matches(".exe").to_string()
    }
}

// ------------------------------------------------------------------------ name matching ----

/// Lower-case letters and digits only ("Jay's Rock!" → "jaysrock").
/// What is meant by a description: "the newest album of Powerwolf", "this song live". (Song, artist, album.)
async fn described(said: &str, artist: Option<&str>) -> Result<Option<(Option<String>, String, Option<String>)>, String> {
    use std::sync::LazyLock;
    static NEWEST: LazyLock<crate::pattern::Regex> = LazyLock::new(|| {
        const NEW: &str = "(?:newest|latest|most recent|new|neueste[ns]?|neue[ns]?)";
        const WHAT: &str = "(album|record|song|single|track|lied)";
        crate::pattern::re(&format!(r"(?i)^(?:(?:the |his |her |their |das |den |die )?{NEW} {WHAT}(?: (?:of|by|from|von) (.+))?|(.+?)(?:['’]s|s['’]?) {NEW} {WHAT})$"))
    });
    static THIS: LazyLock<crate::pattern::Regex> = LazyLock::new(|| crate::pattern::re(r"(?i)^(?:this (?:song|one|track)|it|diese[sm] lied) (live|acoustic|instrumental|studio|extended|unplugged)$"));
    if let Some(c) = NEWEST.captures(said) {
        let group = |n: usize| c.get(n).map(|m| m.as_str());
        let Some(artist) = group(2).or(group(3)).or(artist) else { return Ok(None) };
        let album = group(1).or(group(4)).is_some_and(|what| matches!(what.to_lowercase().as_str(), "album" | "record"));
        let (name, _) = crate::song_words::newest(artist, album).await?;
        info!("[MUSIC] '{said}' is {name}");
        return Ok(Some(if album { (None, artist.to_string(), Some(name)) } else { (Some(name), artist.to_string(), None) }));
    }
    if let Some(c) = THIS.captures(said) {
        let now = now_playing().await.filter(|now| !now.title.trim().is_empty()).ok_or("Nothing is playing, Sir.")?;
        let title = crate::music_lyrics::clean_title(&now.title);
        return Ok(Some((Some(format!("{title} {}", c[1].to_lowercase())), crate::lyric_source::lead(&now.artist).to_string(), None)));
    }
    Ok(None)
}

pub(crate) fn compact(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// A rough sound-alike key, so misheard names still match: "chase rock", "jays rock" and
/// "jaysrock" all become "jsrk".
fn phonetic(s: &str) -> String {
    let mut t = compact(s);
    for (from, to) in [("sch", "s"), ("ch", "j"), ("sh", "s"), ("ph", "f"), ("ck", "k"), ("qu", "kw"), ("c", "k"), ("z", "s"), ("x", "ks"), ("y", "i"), ("w", "v")] {
        t = t.replace(from, to);
    }
    let mut out = String::new();
    for (i, ch) in t.chars().enumerate() {
        let vowel = matches!(ch, 'a' | 'e' | 'i' | 'o' | 'u' | 'ä' | 'ö' | 'ü');
        if (i == 0 || !vowel) && !out.ends_with(ch) {
            out.push(ch);
        }
    }
    out
}

/// Whether two titles are one by their sound: "Hellband for ladder" is "Hell Bent for Leather" and
/// "Knight Rider" "Nightrider". Long ones only: short ones sound alike by accident.
pub(crate) fn sounds_same(said: &str, title: &str) -> bool {
    let hard = |s: &str| {
        let s = compact(s).replace("igh", "i").replace("th", "t");
        let s = s.strip_prefix("kn").map_or(s.clone(), |rest| format!("n{rest}"));
        let mut out = String::new();
        for c in phonetic(&s).chars() {
            let c = match c { 'd' => 't', 'b' => 'p', 'g' => 'k', 'v' => 'f', c => c };
            if !out.ends_with(c) {
                out.push(c);
            }
        }
        out
    };
    let (a, b) = (hard(said), hard(title));
    compact(said) == compact(title) || (a.len() >= 5 && a == b)
}

/// How well a spoken name matches a library name (0-1).
pub fn name_score(query: &str, name: &str) -> f64 {
    let (q, n) = (compact(query), compact(name));
    if q.is_empty() || n.is_empty() {
        return 0.0;
    }
    if q == n {
        return 1.0;
    }
    let mut best = jaro_winkler(&q, &n);
    let (pq, pn) = (phonetic(query), phonetic(name));
    if pq.len() >= 3 && pn.len() >= 3 {
        best = best.max(if pq == pn { 0.95 } else { jaro_winkler(&pq, &pn) - 0.03 });
    }
    // "rock" inside "jays rock" is not enough, but "jays rock" inside "jays rock playlist" is.
    if q.len() >= 5 && (n.contains(&q) || q.contains(&n)) {
        best = best.max(0.9);
    }
    best
}

/// Whether a name is only a small part of what he said: "You" of "Shape of You". ("Jays Rock" is
/// all that tells in "jays rock playlist".)
fn only_a_part(said: &str, name: &str) -> bool {
    let (q, n) = (compact(said), compact(name));
    n.len() * 10 < q.len() * 7 && q.contains(&n) && compact(&telling(said).concat()) != n
}

/// The best match above the bar, preferring `prefer` kinds on ties.
fn best_match<'a>(items: &'a [LibraryItem], query: &str, kinds: &[ItemKind], artist: Option<&str>) -> Option<(&'a LibraryItem, f64)> {
    items
        .iter()
        .filter(|i| kinds.contains(&i.kind))
        .map(|i| {
            let mut s = name_score(query, &i.name);
            // A copy filed under its own title as its artist ("Back in Black" by "Back In
            // Black") gives way to the song of that name (Sir heard it on 2026-11-21).
            if compact(&i.artist) == compact(&i.name) {
                s -= 0.01;
            }
            if let Some(a) = artist.filter(|a| !a.is_empty()) {
                // The artist confirms (or contradicts) a song of that title. Somebody else's is
                // not the one he asked for, unless the name was only misheard.
                s += match name_score(a, &i.artist) {
                    same if same >= 0.85 || compact(&i.artist).contains(&compact(a)) => 0.05,
                    same if same >= 0.78 || i.artist.is_empty() => -0.05,
                    _ => -0.2,
                };
            }
            (i, s)
        })
        .filter(|(i, s)| *s >= 0.86 && !only_a_part(query, &i.name))
        .max_by(|a, b| a.1.total_cmp(&b.1))
}

/// The words of a name that tell it apart ("my rock playlist" → "rock").
fn telling(name: &str) -> Vec<String> {
    const FILLER: &[&str] = &["my", "the", "a", "an", "one", "ones", "playlist", "play", "list", "music", "songs", "song", "mix", "meine", "meinen", "die", "der", "das", "musik", "lieder", "liste"];
    crate::ear::words(name).into_iter().filter(|w| !FILLER.contains(&w.as_str())).collect()
}

/// Whether a word he said is that word of a name: the same, sounding alike, its start ("hit"
/// for "hits") or a close spelling.
fn word_like(said: &str, own: &str) -> bool {
    said == own || (said.len() >= 3 && (own.starts_with(said) || phonetic(said) == phonetic(own))) || (said.len() >= 4 && jaro_winkler(said, own) >= 0.9)
}

/// His playlist by a loose name (Sir, 2026-11-21: "JAI should be able to gues what playlist i
/// mean even when i dont tell him the exact playlist"; "play my rock playlist" had played the
/// song "Rock That Body"): the close match, else the playlist whose name holds the most of the
/// words he said; then his own before others', the one he played last (`last`) and the tightest
/// fit. None when two still fit alike.
fn find_playlist<'a>(items: &'a [LibraryItem], name: &str, last: Option<&str>) -> Option<(&'a LibraryItem, f64)> {
    let kinds = [ItemKind::Playlist, ItemKind::LocalPlaylist];
    if let Some(hit) = best_match(items, name, &kinds, None) {
        // (A close match two lists share, "lofi" for "Lofi Beats" and "Lofi Study", is none:
        // the words below decide between them.)
        if items.iter().filter(|i| kinds.contains(&i.kind) && name_score(name, &i.name) >= hit.1).count() == 1 {
            return Some(hit);
        }
    }
    let said = telling(name);
    let lists: Vec<&LibraryItem> = items.iter().filter(|i| kinds.contains(&i.kind)).collect();
    // (His own: the owner of most of them, Spotify's own lists aside.)
    let mut owners: HashMap<&str, usize> = HashMap::new();
    for list in &lists {
        *owners.entry(list.artist.as_str()).or_default() += 1;
    }
    let mine = owners.into_iter().filter(|(owner, _)| !owner.is_empty() && !owner.eq_ignore_ascii_case("spotify")).max_by_key(|(_, n)| *n).map(|(owner, _)| owner);
    let mut ranked: Vec<_> = lists
        .into_iter()
        .map(|list| {
            let own = telling(&list.name);
            let found = said.iter().filter(|w| own.iter().any(|o| word_like(w, o))).count();
            let fit = own.iter().filter(|o| said.iter().any(|w| word_like(w, o))).count() * 100 / own.len().max(1);
            ((found, mine == Some(list.artist.as_str()), last.is_some_and(|l| compact(l) == compact(&list.name)), fit), list)
        })
        .filter(|((found, ..), _)| *found > 0 && found * 2 >= said.len())
        .collect();
    ranked.sort_by(|a, b| b.0.cmp(&a.0));
    match ranked.as_slice() {
        [(best, list), rest @ ..] if rest.first().is_none_or(|(next, _)| next < best) => Some((*list, 0.86)),
        _ => None,
    }
}

// ----------------------------------------------------------------------------- library ----

/// Where Sonora keeps its library cache.
fn sonora_binary() -> Option<PathBuf> {
    let mut candidates = vec![PathBuf::from(r"D:\Program Files\Sonora\Sonora.exe")];
    for variable in ["LOCALAPPDATA", "ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(root) = std::env::var_os(variable) {
            let root = PathBuf::from(root);
            candidates.extend([root.join("Sonora/Sonora.exe"), root.join("Programs/Sonora/Sonora.exe")]);
        }
    }
    if let Some(paths) = std::env::var_os("PATH") {
        candidates.extend(std::env::split_paths(&paths).map(|p| p.join(if cfg!(windows) { "sonora.exe" } else { "sonora" })));
    }
    // (On Linux also the Flatpak, from Flathub: its exported launcher, system-wide or the user's.)
    #[cfg(not(windows))]
    {
        const FLATPAK: &str = "io.github.nolight132.sonora";
        candidates.push(PathBuf::from("/var/lib/flatpak/exports/bin").join(FLATPAK));
        if let Some(home) = std::env::var_os("HOME") {
            candidates.push(PathBuf::from(home).join(".local/share/flatpak/exports/bin").join(FLATPAK));
        }
    }
    candidates.into_iter().find(|p| p.is_file())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Player { Sonora, Spotify, Local }

impl Player {
    fn id(self) -> &'static str { match self { Self::Sonora => "sonora", Self::Spotify => "spotify", Self::Local => "local" } }
}

fn choose_player(preference: &str, sonora_running: bool, spotify_running: bool, sonora_installed: bool) -> Player {
    match preference {
        "spotify" => Player::Spotify,
        "sonora" => Player::Sonora,
        "local" | "file" => Player::Local,
        _ if sonora_running => Player::Sonora,
        _ if spotify_running => Player::Spotify,
        _ if sonora_installed => Player::Sonora,
        _ => Player::Spotify,
    }
}

async fn detect_player(preference: &str) -> Player {
    #[cfg_attr(not(windows), allow(unused_mut))]
    let (mut sonora, mut spotify) = tokio::task::spawn_blocking(|| {
        let mut system = sysinfo::System::new();
        system.refresh_processes_specifics(sysinfo::ProcessesToUpdate::All, sysinfo::ProcessRefreshKind::new());
        let mut sonora = false;
        let mut spotify = false;
        for (_, process) in crate::diagnostics::programs(&system) {
            let name = process.name().to_string_lossy().to_lowercase();
            sonora |= matches!(name.as_str(), "sonora" | "sonora.exe");
            spotify |= matches!(name.as_str(), "spotify" | "spotify.exe");
        }
        (sonora, spotify)
    }).await.unwrap_or_default();
    #[cfg(windows)]
    if let Ok(windows) = crate::win32::call(crate::win32::app_windows).await {
        sonora |= windows.iter().any(|w| w.process.eq_ignore_ascii_case("sonora") || w.title.eq_ignore_ascii_case("Sonora"));
        spotify |= windows.iter().any(|w| w.process.eq_ignore_ascii_case("spotify") || w.title.eq_ignore_ascii_case("Spotify"));
    }
    choose_player(preference, sonora, spotify, sonora_binary().is_some())
}

fn artists_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Array(a) => a
            .iter()
            .filter_map(|x| x.as_str().map(String::from).or_else(|| x["name"].as_str().map(String::from)))
            .collect::<Vec<_>>()
            .join(", "),
        Value::Object(o) => o.get("name").and_then(Value::as_str).unwrap_or("").to_string(),
        _ => String::new(),
    }
}

/// Where a saved Spotify song sits on its album (track URI → album URI, disc, track number):
/// Sonora starts an album handed to it, so a song can be reached by skipping to its number.
type AlbumPosition = (String, u32, u32);

static TRACK_ALBUMS: std::sync::LazyLock<std::sync::RwLock<HashMap<String, AlbumPosition>>> =
    std::sync::LazyLock::new(|| std::sync::RwLock::new(HashMap::new()));

fn album_position(track_uri: &str) -> Option<AlbumPosition> {
    TRACK_ALBUMS.read().ok()?.get(track_uri).cloned()
}

/// Playlists, saved songs, albums and artists from Sonora's library snapshots, of every provider
/// it keeps one of (`spotify/playlists`, `youtube/playlists` …): a Spotify item keeps its
/// `spotify:` URI, any other its provider's link (Sir, 2026-11-27: "regardless of what you have
/// connected to Sonora").
fn read_sonora(path: &Path) -> Vec<LibraryItem> {
    let uri = format!("file:{}?mode=ro", path.display().to_string().replace('\\', "/"));
    let conn = match Connection::open_with_flags(&uri, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_URI) {
        Ok(c) => c,
        Err(e) => {
            warn!("[MUSIC] Sonora's library is not readable: {e}");
            return Vec::new();
        }
    };
    let _ = conn.busy_timeout(Duration::from_millis(500));
    let mut items = Vec::new();
    let keys: Vec<String> = conn
        .prepare("SELECT key FROM snapshots WHERE key GLOB '*/playlists' OR key GLOB '*/songs' OR key GLOB '*/albums' OR key GLOB '*/artists' ORDER BY key")
        .and_then(|mut stmt| stmt.query_map([], |r| r.get::<_, String>(0))?.collect())
        .unwrap_or_default();
    for key in keys {
        let Some((provider, part)) = key.split_once('/') else { continue };
        let kind = match part {
            "playlists" => ItemKind::Playlist,
            "songs" => ItemKind::Track,
            "albums" => ItemKind::Album,
            _ => ItemKind::Artist,
        };
        let raw: Option<String> = conn.query_row("SELECT value FROM snapshots WHERE key = ?1", params![key], |r| r.get(0)).ok();
        let Some(v) = raw.and_then(|r| serde_json::from_str::<Value>(&r).ok()) else { continue };
        for row in v["rows"].as_array().into_iter().flatten() {
            let (Some(id), Some(name)) = (row["id"].as_str(), row["name"].as_str()) else { continue };
            if name.trim().is_empty() || name == "Unknown" {
                continue;
            }
            let prefix = match kind {
                ItemKind::Playlist => "playlist",
                ItemKind::Track => "track",
                ItemKind::Album => "album",
                _ => "artist",
            };
            let artist = match kind {
                ItemKind::Playlist => row["owner"].as_str().unwrap_or("").to_string(),
                _ => artists_text(&row["artists"]),
            };
            let Some(uri) = crate::sonora::item_uri(provider, prefix, id) else { continue };
            if kind == ItemKind::Track && provider == "spotify" {
                if let (Some(album), Some(number)) = (row["album_id"].as_str().filter(|a| !a.is_empty()), row["track_number"].as_u64()) {
                    let disc = row["disc_number"].as_u64().unwrap_or(1) as u32;
                    if let Ok(mut albums) = TRACK_ALBUMS.write() {
                        albums.insert(uri.clone(), (format!("spotify:album:{album}"), disc, number as u32));
                    }
                }
            }
            items.push(LibraryItem { kind, name: name.trim().to_string(), uri, artist, source: "Sonora library" });
        }
    }
    items
}

#[derive(Default)]
struct Cache {
    stamp: Option<SystemTime>,
    items: Vec<LibraryItem>,
    members: HashMap<String, Vec<LibraryItem>>,
    /// The files and folders the last scan read, each with its size and time just after it.
    sources: Vec<(PathBuf, Option<FileStamp>)>,
}

/// A file's (or folder's) size and last write.
type FileStamp = (u64, SystemTime);

fn file_stamp(path: &Path) -> Option<FileStamp> {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.len(), meta.modified().ok()?))
}

/// Within this of a scan the library is used as read, without a look at its files.
const LIBRARY_FRESH: Duration = Duration::from_secs(30);
/// At the latest after this it is read again (a song added deep inside a folder changes none of
/// the files a scan read).
const LIBRARY_RESCAN: Duration = Duration::from_secs(10 * 60);

/// Whether the library read `age` ago is still Sonora's. Between half a minute and ten minutes it
/// is, while none of the files and folders it was read from changed: a dozen stats instead of a
/// scan of Sonora's cache (70 MB here, 60 ms a time and twice that beside a game, 2026-11-08,
/// for every music command more than half a minute after the last one).
fn library_current(age: Option<Duration>, sources: &[(PathBuf, Option<FileStamp>)]) -> bool {
    match age {
        None => false,
        Some(age) if age <= LIBRARY_FRESH => true,
        Some(age) if age > LIBRARY_RESCAN => false,
        Some(_) => sources.iter().all(|(path, then)| file_stamp(path) == *then),
    }
}

/// Bounded, read-only roots; the walker never follows links out into unrelated user folders.
pub fn library_roots() -> Vec<PathBuf> {
    let mut roots = vec![PathBuf::from(r"D:\Program Files\Sonora")];
    for variable in ["APPDATA", "LOCALAPPDATA"] {
        if let Some(root) = std::env::var_os(variable) { roots.push(PathBuf::from(root).join("Sonora")); }
    }
    if let Some(home) = crate::apps::home_dir() {
        roots.extend([home.join("Music"), home.join("OneDrive/Music"), home.join(".local/share/sonora"), home.join(".cache/sonora")]);
    }
    roots.retain(|p| p.is_dir());
    roots.sort();
    roots.dedup();
    roots
}

fn local_item(path: &Path, name: Option<&str>) -> Option<LibraryItem> {
    let ext = path.extension()?.to_string_lossy().to_lowercase();
    let kind = match ext.as_str() {
        "m3u" | "m3u8" | "pls" => ItemKind::LocalPlaylist,
        "mp3" | "flac" | "wav" | "ogg" | "m4a" | "opus" | "aac" => ItemKind::LocalFile,
        _ => return None,
    };
    Some(LibraryItem { kind, name: name.map(str::to_string).unwrap_or_else(|| path.file_stem().unwrap_or_default().to_string_lossy().into_owned()),
        uri: path.to_string_lossy().into_owned(), artist: String::new(), source: "local library" })
}

fn playlist_tracks(path: &Path) -> Vec<LibraryItem> {
    let Ok(meta) = std::fs::metadata(path) else { return Vec::new() };
    if meta.len() > 4 * 1024 * 1024 { return Vec::new(); }
    let Ok(raw) = std::fs::read(path) else { return Vec::new() };
    let text = String::from_utf8_lossy(&raw);
    let mut title = None;
    let mut tracks = Vec::new();
    for line in text.trim_start_matches('\u{feff}').lines() {
        let line = line.trim();
        if let Some((_, name)) = line.strip_prefix("#EXTINF:").and_then(|s| s.split_once(',')) {
            title = Some(name.trim().to_string()); continue;
        }
        if line.is_empty() || line.starts_with('#') || line.starts_with('[') { continue; }
        let line = if line.starts_with("File") { line.split_once('=').map(|(_, path)| path).unwrap_or(line) } else { line };
        if line.contains("://") { continue; }
        let candidate = PathBuf::from(line);
        let candidate = if candidate.is_absolute() { candidate } else { path.parent().unwrap_or(Path::new(".")).join(candidate) };
        if candidate.is_file() {
            if let Some(mut item) = local_item(&candidate, title.as_deref()) {
                if let Some((artist, name)) = item.name.split_once(" - ") { item.artist = artist.to_string(); item.name = name.to_string(); }
                tracks.push(item);
            }
        }
        title = None;
    }
    tracks
}

fn json_library(value: &Value, base: &Path, items: &mut Vec<LibraryItem>, members: &mut HashMap<String, Vec<LibraryItem>>, depth: usize) {
    if depth > 16 || items.len() > 50_000 { return; }
    match value {
        Value::String(raw) => {
            let path = PathBuf::from(raw);
            let path = if path.is_absolute() { path } else { base.join(path) };
            if path.is_file() { if let Some(item) = local_item(&path, None) { items.push(item); } }
        }
        Value::Array(rows) => for row in rows.iter().take(50_000) { json_library(row, base, items, members, depth + 1); },
        Value::Object(row) => {
            let name = row.get("name").or_else(|| row.get("title")).and_then(Value::as_str);
            let raw = row.get("uri").or_else(|| row.get("path")).or_else(|| row.get("file")).or_else(|| row.get("url")).and_then(Value::as_str);
            let inferred_uri = row.get("id").and_then(Value::as_str).filter(|id| id.len() == 22 && id.chars().all(|c| c.is_ascii_alphanumeric())).map(|id| format!("spotify:track:{id}"));
            if let (Some(name), Some(raw)) = (name, raw.or(inferred_uri.as_deref())) {
                let item = if let Some(uri) = spotify_uri(raw) {
                    let kind = if uri.contains(":playlist:") { ItemKind::Playlist } else if uri.contains(":album:") { ItemKind::Album } else { ItemKind::Track };
                    Some(LibraryItem { kind, name: name.into(), uri, artist: artists_text(&value["artists"]), source: "Sonora JSON" })
                } else {
                    let path = PathBuf::from(raw);
                    let path = if path.is_absolute() { path } else { base.join(path) };
                    path.is_file().then(|| local_item(&path, Some(name))).flatten()
                };
                if let Some(item) = item { items.push(item); }
            }
            if let Some(tracks) = row.get("tracks").or_else(|| row.get("songs")) {
                let mut children = Vec::new();
                json_library(tracks, base, &mut children, members, depth + 1);
                if let Some(name) = name { members.entry(compact(name)).or_default().extend(children.iter().cloned()); }
                items.extend(children);
            }
            for (key, child) in row {
                if !matches!(key.as_str(), "tracks" | "songs" | "token" | "password" | "credentials" | "access_token" | "refresh_token")
                    && (child.is_array() || child.is_object()) { json_library(child, base, items, members, depth + 1); }
            }
        }
        _ => {}
    }
}

fn read_playlist_cache(path: &Path, items: &mut Vec<LibraryItem>, members: &mut HashMap<String, Vec<LibraryItem>>) {
    let Ok(conn) = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY) else { return };
    let _ = conn.busy_timeout(Duration::from_millis(300));
    if let Ok(mut stmt) = conn.prepare("SELECT key,value FROM snapshots WHERE key LIKE '%playlist%' LIMIT 5000") {
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)));
        if let Ok(rows) = rows {
            for (key, raw) in rows.flatten().filter(|(_, raw)| raw.len() <= 8 * 1024 * 1024) {
                if key.ends_with("/playlists") { continue; }
                let Ok(value) = serde_json::from_str::<Value>(&raw) else { continue };
                let mut children = Vec::new();
                json_library(&value, path.parent().unwrap_or(Path::new(".")), &mut children, members, 0);
                if let Some(playlist) = items.iter().find(|i| i.kind == ItemKind::Playlist && i.uri.rsplit(':').next().is_some_and(|id| key.contains(id))) {
                    members.insert(compact(&playlist.name), children.clone());
                }
                items.extend(children);
            }
        }
    }
    // Sonora's local state database stores ordered playlist memberships as actual local IDs.
    // Only IDs resolving to an existing supported audio file are included.
    if let Ok(mut stmt) = conn.prepare("SELECT p.name,t.track_id FROM playlists p JOIN playlist_tracks t ON t.playlist_id=p.id ORDER BY p.id,t.position LIMIT 50000") {
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)));
        if let Ok(rows) = rows {
            for (name, id) in rows.flatten() {
                let decoded = urlencoding::decode(id.trim_start_matches("file://")).map(|s| s.into_owned()).unwrap_or(id);
                let candidate = PathBuf::from(decoded.trim_start_matches("local:"));
                if candidate.is_file() {
                    if let Some(item) = local_item(&candidate, None) {
                        members.entry(compact(&name)).or_default().push(item.clone());
                        items.push(item);
                        let uri = format!("sonora-local:{}:{name}", path.display());
                        if !items.iter().any(|i| i.uri == uri) { items.push(LibraryItem { kind: ItemKind::LocalPlaylist, name, uri, artist: String::new(), source: "Sonora local playlists" }); }
                    }
                }
            }
        }
    };
    // Playlists Sonora downloaded keep their whole ordered track list in `downloaded_sets`
    // (state.sqlite): "Jays Rock" with all 125 songs, in playlist order.
    if let Ok(mut stmt) = conn.prepare("SELECT value FROM downloaded_sets WHERE kind='playlist' LIMIT 500") {
        let rows = stmt.query_map([], |r| r.get::<_, String>(0));
        if let Ok(rows) = rows {
            for raw in rows.flatten().filter(|raw| raw.len() <= 16 * 1024 * 1024) {
                if let Some((name, tracks)) = downloaded_playlist(&raw) {
                    members.insert(compact(&name), tracks.clone());
                    items.extend(tracks);
                }
            }
        }
    };
}

/// One `downloaded_sets` row → the playlist's name and its tracks in order.
pub fn downloaded_playlist(raw: &str) -> Option<(String, Vec<LibraryItem>)> {
    let v: Value = serde_json::from_str(raw).ok()?;
    let head = v["head"].as_object()?.values().next()?;
    let name = head["name"].as_str()?.trim().to_string();
    let tracks: Vec<LibraryItem> = v["tracks"]
        .as_array()?
        .iter()
        .filter_map(|t| {
            let (id, title) = (t["id"].as_str()?, t["name"].as_str()?);
            let uri = format!("spotify:track:{id}");
            if let (Some(album), Some(number)) = (t["album_id"].as_str().filter(|a| !a.is_empty()), t["track_number"].as_u64()) {
                if let Ok(mut albums) = TRACK_ALBUMS.write() {
                    albums.insert(uri.clone(), (format!("spotify:album:{album}"), t["disc_number"].as_u64().unwrap_or(1) as u32, number as u32));
                }
            }
            Some(LibraryItem { kind: ItemKind::Track, name: title.trim().to_string(), uri, artist: artists_text(&t["artists"]), source: "Sonora downloaded playlist" })
        })
        .collect();
    (!name.is_empty() && !tracks.is_empty()).then_some((name, tracks))
}

/// The best entry for `song` inside a playlist's ordered members: (index, track).
pub fn playlist_position<'a>(members: &'a [LibraryItem], song: &str, artist: Option<&str>) -> Option<(usize, &'a LibraryItem)> {
    members
        .iter()
        .enumerate()
        .filter(|(_, m)| matches!(m.kind, ItemKind::Track | ItemKind::LocalFile))
        .map(|(i, m)| {
            let by = artist.filter(|a| !a.is_empty() && !m.artist.is_empty()).map_or(0.0, |a| name_score(a, &m.artist) * 0.05);
            (i, m, name_score(song, &m.name) + by)
        })
        .filter(|(_, m, score)| *score >= 0.8 && !only_a_part(song, &m.name))
        .max_by(|a, b| a.2.total_cmp(&b.2))
        .map(|(i, m, _)| (i, m))
}

/// The library: its items, each playlist's members, and the files and folders it was read from
/// (`library_current` looks at them before the next scan).
fn scan_library() -> (Vec<LibraryItem>, HashMap<String, Vec<LibraryItem>>, Vec<PathBuf>) {
    let mut items = Vec::new();
    let mut members = HashMap::new();
    let mut seen = HashSet::new();
    let mut sources: Vec<PathBuf> = Vec::new();
    for root in library_roots() {
        sources.push(root.clone());
        for entry in walkdir::WalkDir::new(root).follow_links(false).max_depth(12).into_iter().filter_entry(|e| {
            !matches!(e.file_name().to_str().unwrap_or(""), "node_modules" | ".git" | "GPUCache" | "Code Cache")
        }).filter_map(Result::ok).filter(|e| e.file_type().is_file()).take(50_000) {
            let path = entry.path();
            if !seen.insert(path.to_path_buf()) { continue; }
            let ext = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
            if let Some(item) = local_item(path, None) {
                if item.kind == ItemKind::LocalPlaylist {
                    sources.push(path.to_path_buf());
                    let tracks = playlist_tracks(path);
                    members.insert(compact(&item.name), tracks.clone());
                    items.extend(tracks);
                }
                items.push(item);
            } else if matches!(ext.as_str(), "sqlite" | "sqlite3" | "db") {
                // (A database in WAL mode takes its writes in the "-wal" file first.)
                sources.push(path.to_path_buf());
                sources.push(PathBuf::from(format!("{}-wal", path.display())));
                items.extend(read_sonora(path));
                read_playlist_cache(path, &mut items, &mut members);
            } else if ext == "json" && entry.metadata().is_ok_and(|m| m.len() <= 8 * 1024 * 1024) {
                sources.push(path.to_path_buf());
                if let Some(value) = std::fs::read(path).ok().and_then(|s| serde_json::from_slice::<Value>(&s).ok()) {
                    json_library(&value, path.parent().unwrap_or(Path::new(".")), &mut items, &mut members, 0);
                    if value.get("tracks").or_else(|| value.get("songs")).is_some() {
                        if let Some(name) = value["name"].as_str().or_else(|| value["title"].as_str()) {
                            if members.get(&compact(name)).is_some_and(|tracks| !tracks.is_empty()) {
                                items.push(LibraryItem { kind: ItemKind::LocalPlaylist, name: name.into(), uri: path.to_string_lossy().into_owned(), artist: String::new(), source: "JSON playlist" });
                            }
                        }
                    }
                }
            }
        }
    }
    let mut unique = HashSet::new();
    items.retain(|i| unique.insert((i.uri.clone(), i.name.clone())));
    // And the folders they lie in: a playlist saved next to them changes its folder.
    let folders: Vec<PathBuf> = sources.iter().filter_map(|p| p.parent().map(Path::to_path_buf)).collect();
    sources.extend(folders);
    sources.sort();
    sources.dedup();
    (items, members, sources)
}

// ------------------------------------------------------------------------- track index ----
// Every individual song Sir owns, so "play Highway to Hell" finds the exact file or Spotify
// track: audio files on his drives (with their tags), the members of every local, JSON and Sonora
// playlist, and his saved Spotify songs. Kept in memory and in SQLite (`sonora_tracks`).

/// One song of the track index.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct IndexedTrack {
    pub title: String,
    pub artist: String,
    pub album: String,
    /// A file path or a `spotify:track:` URI.
    pub path: String,
    /// The playlist it belongs to ("" for a loose file).
    pub playlist: String,
    pub source: String,
}

static TRACKS: std::sync::RwLock<Vec<IndexedTrack>> = std::sync::RwLock::new(Vec::new());
static INDEXER: std::sync::Once = std::sync::Once::new();
/// Audio files smaller than this are sound effects or ringtones, not songs.
const MIN_SONG_BYTES: u64 = 600 * 1024;
const AUDIO_EXTENSIONS: &[&str] = &["mp3", "flac", "wav", "m4a", "ogg", "opus", "aac"];

/// The tracks indexed so far.
pub fn indexed_tracks() -> Vec<IndexedTrack> {
    TRACKS.read().map(|t| t.clone()).unwrap_or_default()
}

/// Whose a song of his library is ("Hotel California is by the Eagles, Sir"). None: it is not in it.
pub fn sung_by(title: &str) -> Option<String> {
    let of = TRACKS.read().ok().and_then(|tracks| artists_of(&tracks, title))?;
    let named: Vec<String> = of.iter().map(|(artist, _)| artist.clone()).collect();
    Some(match named.as_slice() {
        [one] => format!("{} is by {one}, Sir.", of[0].1),
        many => format!("In your library {} is by {}, Sir.", of[0].1, crate::briefing::join_and(many)),
    })
}

/// The artists of the songs with that very title, the one with most of them first (three at most), each
/// with the title as it is written. (A version's mark is no part of it: "One - Remastered 2011".)
fn artists_of(tracks: &[IndexedTrack], title: &str) -> Option<Vec<(String, String)>> {
    let bare = |title: &str| title.split(" - ").next().and_then(|t| t.split(" (").next()).unwrap_or(title).trim().to_string();
    let want = compact(title);
    let mut of: Vec<(String, String, usize)> = Vec::new();
    for t in tracks.iter().filter(|t| !t.artist.is_empty() && !want.is_empty() && (compact(&t.title) == want || compact(&bare(&t.title)) == want)) {
        match of.iter_mut().find(|(artist, ..)| compact(artist) == compact(&t.artist)) {
            Some(known) => known.2 += 1,
            None => of.push((t.artist.clone(), bare(&t.title), 1)),
        }
    }
    of.sort_by_key(|(.., times)| std::cmp::Reverse(*times));
    of.truncate(3);
    (!of.is_empty()).then(|| of.into_iter().map(|(artist, title, _)| (artist, title)).collect())
}

// ------------------------------------------------ what he remembers of it (`music_memory`) ----

/// The song itself, whatever version of it: its bare title and its first artist.
fn itself(title: &str, artist: &str) -> (String, String) {
    (compact(&crate::music_lyrics::clean_title(title)), compact(artist.split([',', ';', '&']).next().unwrap_or_default()))
}

/// Whether `t` is a version of `this` (`itself`). (Its artist first: his thousands of titles take a phone a moment to clean.)
fn is_it(t: &IndexedTrack, this: &(String, String)) -> bool {
    compact(t.artist.split([',', ';', '&']).next().unwrap_or_default()) == this.1 && compact(&crate::music_lyrics::clean_title(&t.title)) == this.0
}

/// Each song once, by its title.
fn once_each(tracks: impl Iterator<Item = IndexedTrack>) -> Vec<IndexedTrack> {
    let mut seen = std::collections::HashSet::new();
    let mut all: Vec<IndexedTrack> = tracks.filter(|t| seen.insert(itself(&t.title, &t.artist))).collect();
    all.sort_by_cached_key(|t| t.title.to_lowercase());
    all
}

pub(crate) fn all_songs() -> Vec<IndexedTrack> {
    once_each(indexed_tracks().into_iter())
}

/// The songs of an artist in his library.
pub(crate) fn songs_of(who: &str) -> Vec<IndexedTrack> {
    let want = compact(who);
    if want.is_empty() {
        return Vec::new();
    }
    once_each(indexed_tracks().into_iter().filter(|t| t.artist.split([',', ';', '&']).any(|a| compact(a) == want)))
}

/// Those of `songs` (title, artist) his library has, in their order.
pub(crate) fn in_library(songs: &[(String, String)]) -> Vec<IndexedTrack> {
    let mut known: HashMap<(String, String), IndexedTrack> = HashMap::new();
    for t in indexed_tracks() {
        known.entry(itself(&t.title, &t.artist)).or_insert(t);
    }
    songs.iter().filter_map(|(title, artist)| known.remove(&itself(title, artist))).collect()
}

/// Songs like this one, the likest first: those that stand beside it in his own playlists (a short
/// list says more than a long one), and its artist's others. An artist's songs, where the song itself is in no list.
pub(crate) fn like(title: &str, artist: &str) -> Vec<IndexedTrack> {
    like_among(&indexed_tracks(), title, artist)
}

fn like_among(tracks: &[IndexedTrack], title: &str, artist: &str) -> Vec<IndexedTrack> {
    let this = itself(title, artist);
    let of: Vec<(String, String)> = tracks.iter().map(|t| itself(&t.title, &t.artist)).collect();
    let mut sizes: HashMap<&str, usize> = HashMap::new();
    for t in tracks.iter().filter(|t| !t.playlist.is_empty()) {
        *sizes.entry(&t.playlist).or_default() += 1;
    }
    let holds = |is_it: &dyn Fn(&(String, String)) -> bool| -> std::collections::HashSet<&str> {
        tracks.iter().zip(&of).filter(|(t, one)| !t.playlist.is_empty() && is_it(one)).map(|(t, _)| t.playlist.as_str()).collect()
    };
    let mut lists = holds(&|one| *one == this);
    if lists.is_empty() {
        lists = holds(&|one| one.1 == this.1 && !this.1.is_empty());
    }
    let mut found: HashMap<&(String, String), (f64, &IndexedTrack)> = HashMap::new();
    for (t, one) in tracks.iter().zip(&of).filter(|(_, one)| **one != this) {
        let beside = if lists.contains(t.playlist.as_str()) { 1. / (sizes[t.playlist.as_str()] as f64).sqrt() } else { 0. };
        let his = if one.1 == this.1 && !this.1.is_empty() { 0.03 } else { 0. };
        if beside + his > 0. {
            found.entry(one).or_insert((0., t)).0 += beside + his;
        }
    }
    let mut all: Vec<(f64, &IndexedTrack)> = found.into_values().collect();
    all.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.title.cmp(&b.1.title)));
    // (Five of one artist at most: else it is that artist's list.)
    let mut by: HashMap<String, usize> = HashMap::new();
    all.into_iter().map(|(_, t)| t.clone()).filter(|t| {
        let n = by.entry(itself("", &t.artist).1).or_default();
        *n += 1;
        *n <= 5
    }).take(60).collect()
}

// --------------------------------------- the songs somebody may mean while they type (`party_guests`) ----

/// A song as it is offered to somebody who types.
#[derive(Debug, Clone, PartialEq)]
pub struct Offered {
    pub title: String,
    pub artist: String,
    /// How long it is (0: not known).
    pub seconds: u64,
    /// Its link, or its file.
    pub link: String,
}

impl Offered {
    /// "Thunderstruck – AC/DC".
    pub fn name(&self) -> String {
        if self.artist.is_empty() { self.title.clone() } else { format!("{} – {}", self.title, self.artist) }
    }
}

/// The songs `text` may mean as far as it is typed, the likeliest first: what Sonora finds, and Sir's own.
pub async fn offered(text: &str, most: usize) -> Vec<Offered> {
    // (Several guests type at once: Sonora is asked twice at a time and no more.)
    static ASKING: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
    let typed = text.to_string();
    let own = tokio::task::spawn_blocking(move || TRACKS.read().map(|tracks| own_songs(&tracks, &typed)).unwrap_or_default());
    let found = async {
        let _turn = tokio::time::timeout(Duration::from_secs(1), ASKING.acquire()).await.ok()?.ok()?;
        pipe(crate::sonora::search(text, "song", 12), Duration::from_secs(3)).await.ok()
    };
    let found = found.await.as_ref().map(songs_found).unwrap_or_default();
    likeliest(text, own.await.unwrap_or_default(), found, most)
}

/// What Sonora found (`{"hits": […]}`). A remaster is the song itself.
fn songs_found(found: &Value) -> Vec<Offered> {
    static REMASTER: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| {
        let r = r"(?:\d{4} )?(?:digital )?remaster(?:ed)?(?: \d{4})?(?: version)?";
        crate::pattern::re(&format!(r"(?i)\s+-\s+{r}$|\s*[(\[]{r}[)\]]"))
    });
    let hit = |hit: &Value| {
        Some(Offered {
            title: REMASTER.replace_all(hit["title"].as_str()?, "").trim().to_string(),
            artist: hit["by"].as_str().unwrap_or("").to_string(),
            seconds: hit["duration"].as_f64().unwrap_or(0.) as u64,
            link: hit["link"].as_str().filter(|link| link.starts_with("https://"))?.to_string(),
        })
    };
    found["hits"].as_array().into_iter().flatten().filter_map(hit).collect()
}

/// The words of a title, a name or what is typed, without accents and apostrophes ("Don’t", "Motörhead").
fn letters_of(text: &str) -> Vec<String> {
    let plain = |c: char| match c {
        'à'..='å' => 'a',
        'ç' => 'c',
        'è'..='ë' => 'e',
        'ì'..='ï' => 'i',
        'ñ' => 'n',
        'ò'..='ö' | 'ø' => 'o',
        'ù'..='ü' => 'u',
        _ => c,
    };
    let text: String = text.to_lowercase().chars().filter(|c| !matches!(c, '\'' | '’' | '‘' | '`' | '´')).map(plain).collect();
    text.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).map(String::from).collect()
}

/// Sir's own songs that hold every word as far as it is typed, those in most of his lists first. A sound file that lies
/// loose on his drives, or names no artist, is none: that may be anything of his ("Anna - our talk.m4a"), and a guest is
/// reading.
fn own_songs(tracks: &[IndexedTrack], text: &str) -> Vec<Offered> {
    let typed = letters_of(text);
    let mut found: HashMap<(String, String), (usize, &IndexedTrack)> = HashMap::new();
    let a_song = |t: &&IndexedTrack| !t.artist.is_empty() && (!t.playlist.is_empty() || crate::sonora::link_of(&t.path).is_some());
    for t in tracks.iter().filter(|_| !typed.is_empty()).filter(a_song) {
        let (title, artist) = (letters_of(&t.title), letters_of(&t.artist));
        // ("acdc", "blink182": as one word.)
        let whole = [title.concat(), artist.concat()];
        if typed.iter().all(|word| title.iter().chain(&artist).chain(&whole).any(|known| known.starts_with(word.as_str()))) {
            found.entry(itself(&t.title, &t.artist)).or_insert((0, t)).0 += 1;
        }
    }
    let mut found: Vec<(usize, &IndexedTrack)> = found.into_values().collect();
    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.title.cmp(&b.1.title)));
    let song = |t: &IndexedTrack| Offered { title: t.title.clone(), artist: t.artist.clone(), seconds: 0, link: crate::sonora::link_of(&t.path).unwrap_or_else(|| t.path.clone()) };
    found.into_iter().map(|(_, t)| song(t)).collect()
}

/// Which other take of a song a title names: "live", "remix". (A remaster is the song itself.)
fn take_of(title: &str) -> Option<String> {
    static VERSION: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| {
        crate::pattern::re(r"(?i)(?: - |[(\[]).*?\b(remix|live|acoustic|instrumental|karaoke|sped up|slowed|nightcore|demo|cover|hardstyle|techno|edit|mix|tribute|reprise)\b")
    });
    VERSION.captures(title).map(|c| c[1].to_lowercase())
}

/// The likeliest first, each song once: the one that is called just so, then those that begin so (Sir's own before
/// others), then the rest as Sonora ranks them; and a remix or a live take nobody typed for behind them all.
fn likeliest(text: &str, own: Vec<Offered>, found: Vec<Offered>, most: usize) -> Vec<Offered> {
    let typed = letters_of(text).concat();
    let place = |song: &Offered, his: bool| {
        let version = take_of(&song.title).or_else(|| ["karaoke", "tribute"].into_iter().find(|w| song.artist.to_lowercase().contains(w)).map(String::from));
        let unasked = version.is_some_and(|version| !typed.contains(&letters_of(&version).concat()));
        let (title, artist) = (letters_of(&crate::music_lyrics::clean_title(&song.title)).concat(), letters_of(crate::lyric_source::lead(&song.artist)).concat());
        // (The last: "Thunderstruck live", where that was typed.)
        let ways = [title.clone(), format!("{title}{artist}"), format!("{artist}{title}"), letters_of(&song.title).concat()];
        let how = if ways.contains(&typed) { 0 } else if ways.iter().any(|way| way.starts_with(&typed)) { 1 } else { 2 };
        (unasked, how, his == (how == 2))
    };
    let his = if found.is_empty() { most } else { most / 2 };
    let mut all: Vec<((bool, u8, bool), Offered)> = own.into_iter().map(|song| (place(&song, true), song)).collect();
    all.sort_by_key(|(place, _)| *place);
    all.truncate(his);
    all.extend(found.into_iter().map(|song| (place(&song, false), song)));
    all.sort_by_key(|(place, _)| *place);
    let mut seen = std::collections::HashSet::new();
    all.into_iter().map(|(_, song)| song).filter(|song| seen.insert(itself(&song.title, &song.artist))).take(most).collect()
}

/// Plays these songs one after the other: on Sonora, else his own files in the default player,
/// else the first of them.
pub(crate) async fn play_songs(songs: &[IndexedTrack], what: &str) -> Result<String, String> {
    if crate::platform::hands_off() {
        return Err(HANDS_OFF.into());
    }
    use crate::sonora::{link_of, Item};
    let first = songs.first().ok_or("I know no such song, Sir.")?;
    let items: Vec<Item> = songs.iter().filter_map(|t| if t.path.starts_with("spotify:") || t.path.starts_with("http") { link_of(&t.path).map(Item::Link) } else { Some(Item::Path(t.path.clone())) }).collect();
    if let Some(done) = play_on_sonora(&items, what, None, None).await {
        return done;
    }
    let files: Vec<&str> = songs.iter().map(|t| t.path.as_str()).filter(|path| Path::new(path).is_file()).collect();
    if files.is_empty() {
        let uri = first.path.clone();
        return open_uri(&uri).await.map(|()| format!("Playing '{}' by {}.", first.title, first.artist));
    }
    let list = std::env::temp_dir().join("jai-songs.m3u8");
    tokio::fs::write(&list, files.join("\n")).await.map_err(|e| e.to_string())?;
    crate::file_ops::open_with(&list, None).await.map(|_| format!("Playing {what}: {} songs.", files.len()))
}

/// Skips what `app` plays.
pub(crate) async fn next_in(app: &str) -> bool {
    session_control(SessionOp::Next, &app.to_lowercase()).await.is_ok()
}

/// The song Sir asked for by its name last, and when.
static ASKED: Mutex<Option<(String, std::time::Instant)>> = Mutex::new(None);

/// Whether he has just asked for this very song.
pub(crate) fn asked_for(title: &str) -> bool {
    let asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
    asked.as_ref().is_some_and(|(said, at)| at.elapsed() < Duration::from_secs(60) && name_score(said, &crate::music_lyrics::clean_title(title)) >= 0.85)
}

/// Folders that never hold Sir's music (system, games, developer trees, caches).
fn skip_dir(name: &str) -> bool {
    let n = name.to_lowercase();
    (n.starts_with('.') && n != ".music")
        || n.starts_with('$')
        || matches!(
            n.as_str(),
            "windows" | "system volume information" | "program files" | "program files (x86)" | "programdata" | "steamlibrary" | "steamapps" | "steam"
                | "epic games" | "xboxgames" | "riot games" | "battle.net" | "games" | "node_modules" | "target" | "appdata" | "site-packages"
                | "venv" | "__pycache__" | "models" | "runtime" | "cache" | "gpucache" | "code cache" | "windowsapps" | "msocache" | "recovery"
                | "temp" | "tmp" | "minecraft" | "resourcepacks" | "shaderpacks" | "mods" | "assets" | "sounds" | "sfx" | "jai_replay"
        )
}

/// Where Sir's songs may live: his Music/Downloads folders, Sonora's folders, and the data
/// drive D:\ (walked with the folders above skipped).
fn audio_roots() -> Vec<PathBuf> {
    let mut roots = library_roots();
    if let Some(home) = crate::apps::home_dir() {
        roots.extend([home.join("Music"), home.join("Downloads"), home.join("OneDrive/Music"), home.join("Desktop")]);
    }
    #[cfg(windows)]
    roots.push(PathBuf::from(r"D:\"));
    roots.retain(|p| p.is_dir());
    roots.sort();
    roots.dedup();
    roots
}

/// Audio files under `roots` with their tags (bounded in files visited and time).
fn scan_audio_files(roots: &[PathBuf]) -> Vec<IndexedTrack> {
    let started = std::time::Instant::now();
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    let mut visited = 0usize;
    for root in roots {
        let walker = walkdir::WalkDir::new(root).follow_links(false).max_depth(10).into_iter().filter_entry(|e| {
            e.depth() == 0 || !e.file_type().is_dir() || !skip_dir(&e.file_name().to_string_lossy())
        });
        for entry in walker.filter_map(Result::ok) {
            visited += 1;
            if visited > 400_000 || out.len() >= 60_000 || started.elapsed() > Duration::from_secs(240) {
                warn!("[MUSIC] Track index scan stopped early ({visited} entries, {} songs, {:?})", out.len(), started.elapsed());
                return out;
            }
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            if !AUDIO_EXTENSIONS.contains(&ext.as_str()) || entry.metadata().map(|m| m.len()).unwrap_or(0) < MIN_SONG_BYTES {
                continue;
            }
            if !seen.insert(path.to_path_buf()) {
                continue;
            }
            let tags = crate::audio_tags::read(path);
            out.push(IndexedTrack {
                title: tags.title,
                artist: tags.artist,
                album: tags.album,
                path: path.to_string_lossy().into_owned(),
                playlist: String::new(),
                source: "local file".into(),
            });
        }
    }
    out
}

/// The whole index: local files, playlist members (local and Sonora) and saved Spotify songs.
fn build_track_index() -> Vec<IndexedTrack> {
    let (items, members, _) = scan_library();
    let mut tracks = scan_audio_files(&audio_roots());
    let tagged: HashMap<String, (String, String, String)> =
        tracks.iter().map(|t| (t.path.clone(), (t.title.clone(), t.artist.clone(), t.album.clone()))).collect();
    let playlists: HashMap<String, String> = items
        .iter()
        .filter(|i| matches!(i.kind, ItemKind::Playlist | ItemKind::LocalPlaylist))
        .map(|i| (compact(&i.name), i.name.clone()))
        .collect();
    for (key, list) in &members {
        let playlist = playlists.get(key).cloned().unwrap_or_else(|| key.clone());
        for item in list.iter().filter(|i| matches!(i.kind, ItemKind::Track | ItemKind::LocalFile)) {
            let (title, artist, album) = tagged.get(&item.uri).cloned().unwrap_or_else(|| (item.name.clone(), item.artist.clone(), String::new()));
            tracks.push(IndexedTrack { title, artist, album, path: item.uri.clone(), playlist: playlist.clone(), source: item.source.to_string() });
        }
    }
    for item in items.iter().filter(|i| i.kind == ItemKind::Track) {
        tracks.push(IndexedTrack {
            title: item.name.clone(),
            artist: item.artist.clone(),
            album: String::new(),
            path: item.uri.clone(),
            playlist: "Liked Songs".into(),
            source: item.source.to_string(),
        });
    }
    let mut unique = HashSet::new();
    tracks.retain(|t| !t.title.trim().is_empty() && unique.insert((t.path.clone(), t.playlist.clone())));
    tracks
}

/// The same songs, in whatever order the playlists were read.
fn same_tracks(had: &[IndexedTrack], now: &[IndexedTrack]) -> bool {
    had.len() == now.len() && had.iter().collect::<HashSet<_>>() == now.iter().collect()
}

fn store_tracks(conn: &mut Connection, tracks: &[IndexedTrack]) -> rusqlite::Result<()> {
    let tx = conn.transaction()?;
    tx.execute("DELETE FROM sonora_tracks", [])?;
    {
        let mut insert = tx.prepare(
            "INSERT OR REPLACE INTO sonora_tracks (path, playlist, title, artist, album, source, indexed_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, datetime('now'))",
        )?;
        for t in tracks {
            insert.execute(params![t.path, t.playlist, t.title, t.artist, t.album, t.source])?;
        }
    }
    tx.commit()
}

fn load_tracks(conn: &Connection) -> Vec<IndexedTrack> {
    let Ok(mut stmt) = conn.prepare("SELECT title, artist, album, path, playlist, source FROM sonora_tracks") else { return Vec::new() };
    stmt.query_map([], |r| {
        Ok(IndexedTrack { title: r.get(0)?, artist: r.get(1)?, album: r.get(2)?, path: r.get(3)?, playlist: r.get(4)?, source: r.get(5)? })
    })
    .map(|rows| rows.flatten().collect())
    .unwrap_or_default()
}

/// Loads the stored index and refreshes it (shortly after start-up, then every 30 minutes), off
/// every critical path: right after the PC is switched on the disk takes six seconds for it, and
/// his window waited (2026-12-26).
fn spawn_track_indexer(db_path: PathBuf) {
    INDEXER.call_once(move || {
        let spawned = std::thread::Builder::new().name("jai-track-index".into()).spawn(move || {
            if let Ok(conn) = Connection::open(&db_path) {
                let stored = load_tracks(&conn);
                if !stored.is_empty() {
                    info!("[MUSIC] Track index: {} song(s) from the last scan", stored.len());
                    if let Ok(mut t) = TRACKS.write() {
                        *t = stored;
                    }
                }
            }
            // (Inside the phone there are no files of his to look for: what the PC knows came along.)
            if crate::platform::inside() {
                return;
            }
            crate::platform::lower_thread_priority();
            std::thread::sleep(Duration::from_secs(20));
            crate::startup_sequence::wait_for_brain(Duration::from_secs(150));
            loop {
                let started = std::time::Instant::now();
                let tracks = build_track_index();
                let local = tracks.iter().filter(|t| !t.path.starts_with("spotify:")).count();
                info!(
                    "[MUSIC] Track index: {} song(s) ({local} local files / playlist entries, {} Spotify) in {:.1} s",
                    tracks.len(),
                    tracks.len() - local,
                    started.elapsed().as_secs_f32()
                );
                // (Thirty thousand rows are not written anew every half hour for nothing.)
                if TRACKS.read().is_ok_and(|had| same_tracks(&had, &tracks)) {
                    std::thread::sleep(Duration::from_secs(30 * 60));
                    continue;
                }
                match Connection::open(&db_path) {
                    Ok(mut conn) => {
                        let _ = conn.busy_timeout(Duration::from_secs(5));
                        if let Err(e) = store_tracks(&mut conn, &tracks) {
                            warn!("[MUSIC] The track index could not be stored: {e}");
                        }
                    }
                    Err(e) => warn!("[MUSIC] The track index database is unavailable: {e}"),
                }
                if let Ok(mut t) = TRACKS.write() {
                    *t = tracks;
                }
                std::thread::sleep(Duration::from_secs(30 * 60));
            }
        });
        if let Err(e) = spawned {
            warn!("[MUSIC] The track indexer could not start: {e}");
        }
    });
}

/// What of his library goes along to his phone besides the songs (`phone_self::pack`): the playlists, albums and artists of Spotify's.
pub(crate) fn along() -> Value {
    let read = last_read();
    let lists = read.items.iter().filter(|i| i.uri.starts_with("spotify:") && matches!(i.kind, ItemKind::Playlist | ItemKind::Album | ItemKind::Artist));
    Value::Array(lists.map(|i| json!([i.kind.label(), i.name, i.uri, i.artist])).collect())
}

/// … as it came there.
fn came_along(kept: &Value) -> Vec<LibraryItem> {
    let item = |row: &Value| {
        let of = |n: usize| row[n].as_str().map(str::to_string);
        let kind = match row[0].as_str()? {
            "playlist" => ItemKind::Playlist,
            "album" => ItemKind::Album,
            _ => ItemKind::Artist,
        };
        Some(LibraryItem { kind, name: of(1)?, uri: of(2)?, artist: of(3)?, source: "his PC" })
    };
    kept.as_array().into_iter().flatten().filter_map(item).collect()
}

/// His library came anew to the phone.
pub(crate) fn takes_over(db: &Path) {
    if let Some(tracks) = Connection::open(db).ok().map(|conn| load_tracks(&conn)).filter(|tracks| !tracks.is_empty()) {
        *TRACKS.write().unwrap_or_else(|e| e.into_inner()) = tracks;
    }
    last_read().stamp = None;
}

/// Indexed songs as library items (local files only: Spotify songs are already in the library).
fn index_items() -> Vec<LibraryItem> {
    TRACKS
        .read()
        .map(|tracks| {
            tracks
                .iter()
                .filter(|t| !t.path.starts_with("spotify:") && !t.path.starts_with("sonora-local:"))
                .map(|t| LibraryItem { kind: ItemKind::LocalFile, name: t.title.clone(), uri: t.path.clone(), artist: t.artist.clone(), source: "track index" })
                .collect()
        })
        .unwrap_or_default()
}

/// Sonora's library as last read, and what it was read from: for the instant command parser too
/// ("play JaysRock" without saying "playlist"), which must answer in microseconds.
static LIBRARY: std::sync::LazyLock<Mutex<Cache>> = std::sync::LazyLock::new(Default::default);

fn last_read() -> std::sync::MutexGuard<'static, Cache> {
    LIBRARY.lock().unwrap_or_else(|e| e.into_inner())
}

/// Reads Sonora's library again where it may have changed. (Under a lock of its own: meanwhile
/// an order uses the library as it was.)
fn renew() {
    static READS: Mutex<()> = Mutex::new(());
    let _one = READS.lock().unwrap_or_else(|e| e.into_inner());
    let (stamp, sources) = {
        let read = last_read();
        (read.stamp, read.sources.clone())
    };
    if library_current(stamp.map(|stamp| stamp.elapsed().unwrap_or_default()), &sources) {
        return;
    }
    if crate::platform::inside() {
        let items = came_along(&crate::kit::get("library", "spotify").unwrap_or_default());
        *last_read() = Cache { stamp: Some(SystemTime::now()), items, ..Cache::default() };
        return;
    }
    let (items, members, sources) = scan_library();
    // Stamped after the scan: whatever reading them touched belongs to the baseline.
    let sources = sources.into_iter().map(|path| {
        let stamp = file_stamp(&path);
        (path, stamp)
    }).collect();
    info!("[MUSIC] Library: {} item(s) from Sonora", items.len());
    *last_read() = Cache { stamp: Some(SystemTime::now()), items, members, sources };
}

/// Reads the library (start-up, off the critical path).
pub fn warm_up() {
    if last_read().items.is_empty() {
        renew();
    }
    // The media session manager is asked for once, up front: "stop" then acts in milliseconds.
    #[cfg(windows)]
    smtc::warm();
}

/// A fixed library for the parser's tests.
#[cfg(test)]
pub fn set_snapshot(items: Vec<LibraryItem>) {
    last_read().items = items;
}

/// A fixed index of songs for a test.
#[cfg(test)]
pub fn set_tracks(tracks: Vec<IndexedTrack>) {
    *TRACKS.write().unwrap_or_else(|e| e.into_inner()) = tracks;
}

/// What a spoken name is in Sir's library, when it clearly is something (a stricter bar than
/// the music tool's, since a false hit would hijack "play Minecraft").
pub fn quick_lookup(name: &str) -> Option<ItemKind> {
    let read = last_read();
    let kinds = [ItemKind::Playlist, ItemKind::Track, ItemKind::Artist, ItemKind::Album, ItemKind::LocalPlaylist, ItemKind::LocalFile];
    read.items
        .iter()
        .filter(|i| kinds.contains(&i.kind))
        .map(|i| (i.kind, name_score(name, &i.name)))
        .filter(|(_, s)| *s >= 0.92)
        // Playlists win ties: "play JaysRock" is the playlist.
        .max_by(|a, b| a.1.total_cmp(&b.1).then((b.0 as u8).cmp(&(a.0 as u8))))
        .map(|(k, _)| k)
}

/// What in Sir's library is called exactly that ("Stand by Me" is no song by a Me).
pub fn called(name: &str) -> Option<ItemKind> {
    let name = compact(name);
    let exact = |title: &str| {
        let own = compact(title);
        own == name || own.starts_with(&name) && compact(&crate::music_lyrics::clean_title(title)) == name
    };
    last_read().items.iter().find(|i| i.name.len() >= name.len() && exact(&i.name)).map(|i| i.kind)
}

/// Whether a loose name ("rock" of "my rock playlist") finds one of Sir's playlists.
pub fn is_playlist(name: &str) -> bool {
    find_playlist(&last_read().items, name, None).is_some()
}

/// A thing of his library, as Spotify on Sir's phone is handed it.
#[derive(Debug, Clone, PartialEq)]
pub struct There {
    /// "your playlist Gym", "Back in Black by AC/DC".
    pub name: String,
    pub uri: String,
    /// The playlist of his a song stands in. (Spotify keeps playlists and albums on a phone, and no song alone: in its playlist one
    /// plays there without internet too.)
    pub list: Option<String>,
}

/// "Random", "any": no title, but whichever song.
fn any_song(said: &str) -> bool {
    said.split_whitespace().any(|w| matches!(w, "random" | "any" | "zufälliges" | "irgendein" | "irgendeinen"))
}

/// The song `one` with the playlist it is to play in: of those it stands in, the first of `liked` (by their links), else the longest.
fn in_its_list(one: &IndexedTrack, tracks: &[IndexedTrack], lists: &[LibraryItem], liked: &[String]) -> There {
    let this = itself(&one.title, &one.artist);
    let uri_of = |name: &str| lists.iter().find(|l| l.kind == ItemKind::Playlist && compact(&l.name) == compact(name)).map(|l| l.uri.clone()).filter(|uri| uri.starts_with("spotify:playlist:"));
    let stands = tracks.iter().filter(|t| t.path.starts_with("spotify:track:") && is_it(t, &this)).filter_map(|t| Some((t, uri_of(&t.playlist)?)));
    let long = |name: &str| tracks.iter().filter(|t| t.playlist == name).count();
    // (Its live version is not it, wherever that lies.)
    let best = stands.min_by_key(|(t, uri)| (take_of(&t.title) != take_of(&one.title), liked.iter().position(|l| l == uri).unwrap_or(usize::MAX), compact(&t.title) != compact(&one.title), std::cmp::Reverse(long(&t.playlist))));
    let title = crate::music_lyrics::clean_title(&one.title);
    let name = if one.artist.is_empty() { title } else { format!("{title} by {}", one.artist) };
    match best {
        Some((t, list)) => There { name, uri: t.path.clone(), list: Some(list) },
        None => There { name, uri: one.path.clone(), list: None },
    }
}

/// What Sir named of Spotify's ("song", "playlist", "artist", "album", or all of it as "query"), out of his own library: `items` its lists,
/// albums and artists, `tracks` its songs, `liked` the playlists that have played on the phone without internet (their links, the newest
/// first), `last` the one he heard last. `"shuffled"`: of a playlist, one of its songs, whichever. `"pick"`: whatever suits the hour.
fn there_among(named: &Value, items: &[LibraryItem], tracks: &[IndexedTrack], liked: &[String], last: Option<&str>) -> Option<There> {
    let of = |key: &str| named[key].as_str().map(str::trim).filter(|v| !v.is_empty());
    let (song, mut playlist, artist, album) = (of("song"), of("playlist"), of("artist"), of("album"));
    let picked = (named["pick"] == true).then(|| choose_playlist(items, last, chrono::Local::now())).flatten();
    playlist = playlist.or(picked.as_deref());
    let listed = |name: &str| find_playlist(items, name, last).map(|(list, _)| list);
    let whole = |item: &LibraryItem| There { name: if item.kind == ItemKind::Playlist { format!("your playlist {}", item.name) } else if item.artist.is_empty() { item.name.clone() } else { format!("{} by {}", item.name, item.artist) }, uri: item.uri.clone(), list: None };
    let any_of = |all: Vec<&IndexedTrack>| (!all.is_empty()).then(|| all[(uuid::Uuid::new_v4().as_u128() % all.len() as u128) as usize].clone());
    let song_called = |said: &str, by: Option<&str>, list: Option<&LibraryItem>| {
        let mine: Vec<&IndexedTrack> = tracks.iter().filter(|t| list.is_none_or(|list| compact(&t.playlist) == compact(&list.name))).collect();
        let best = |among: &[&IndexedTrack], called: &dyn Fn(&str) -> String| {
            let as_items: Vec<LibraryItem> = among.iter().map(|t| LibraryItem { kind: ItemKind::Track, name: called(&t.title), uri: t.path.clone(), artist: t.artist.clone(), source: "track index" }).collect();
            best_match(&as_items, said, &[ItemKind::Track], by).map(|(found, _)| found.uri.clone())
        };
        // (First those of that very title: how all twenty-five thousand of them sound takes a phone a moment.)
        let want = compact(said);
        let called_so: Vec<&IndexedTrack> = (mine.iter().copied())
            .filter(|t| {
                let own = compact(&t.title);
                own == want || own.starts_with(&want) && compact(&crate::music_lyrics::clean_title(&t.title)) == want
            })
            .collect();
        // (The song itself before its live version; and "Help - Remastered 2009" is "Help", before one that only sounds like it.)
        let itself: Vec<&IndexedTrack> = called_so.iter().copied().filter(|t| compact(&t.title) == want).collect();
        let uri = best(&itself, &str::to_string).or_else(|| best(&called_so, &crate::music_lyrics::clean_title)).or_else(|| best(&mine, &str::to_string))?;
        let one = mine.into_iter().find(|t| t.path == uri)?;
        let liked: Vec<String> = list.map(|list| list.uri.clone()).into_iter().chain(liked.iter().cloned()).collect();
        Some(in_its_list(one, tracks, items, &liked))
    };
    // ("A random song from my Focus playlist": any of it.)
    let any = song.is_some_and(any_song);
    if let Some(said) = song.filter(|_| !any || playlist.is_none()) {
        return song_called(said, artist, playlist.and_then(listed));
    }
    // ("Something calm", "some jazz": a playlist of his that is called so, or none.)
    if let Some(style) = of("style") {
        return playlist_of_style(items, style_of(style).unwrap_or(style)).and_then(|name| items.iter().find(|i| i.name == name)).map(whole);
    }
    if let Some(name) = playlist {
        if let Some(list) = listed(name) {
            let one = (any || named["shuffled"] == true).then(|| any_of(tracks.iter().filter(|t| compact(&t.playlist) == compact(&list.name)).collect())).flatten();
            return Some(one.map_or_else(|| whole(list), |one| There { uri: one.path, list: Some(list.uri.clone()), ..whole(list) }));
        }
        // (A name that is no playlist's may still be an album's, a song's or an artist's.)
        return best_match(items, name, &[ItemKind::Album], None).map(|(album, _)| whole(album)).or_else(|| song_called(name, artist, None)).or_else(|| best_match(items, name, &[ItemKind::Artist], None).map(|(who, _)| whole(who)));
    }
    if let Some(name) = album {
        return best_match(items, name, &[ItemKind::Album], artist).map(|(album, _)| whole(album));
    }
    if let Some(who) = artist {
        // (One of that artist's songs out of his own playlists: an artist's page needs the internet.)
        let own = any_of(tracks.iter().filter(|t| t.artist.split([',', ';', '&']).any(|a| compact(a) == compact(who))).collect());
        return own.map(|one| There { name: format!("{who}: {}", one.title), ..in_its_list(&one, tracks, items, liked) }).or_else(|| best_match(items, who, &[ItemKind::Artist], None).map(|(who, _)| whole(who)));
    }
    let said = of("query")?;
    if let Some(list) = items.iter().find(|i| i.kind == ItemKind::Playlist && compact(&i.name) == compact(said)).or_else(|| said.to_lowercase().contains("playlist").then(|| listed(said)).flatten()) {
        return Some(whole(list));
    }
    let first = own_songs(tracks, said).into_iter().next()?;
    let this = itself(&first.title, &first.artist);
    // (The song itself before its live version, unless he said "live".)
    let place = |take: Option<String>| take.map_or(1, |take| if compact(said).contains(&compact(&take)) { 0 } else { 2 });
    let one = tracks.iter().filter(|t| is_it(t, &this)).min_by_key(|t| place(take_of(&t.title)))?;
    Some(in_its_list(one, tracks, items, liked))
}

struct Inner {
    conn: Option<Mutex<Connection>>,
    /// The playlist (or song) JAI started last (protocols capture it).
    last_played: Mutex<Option<LibraryItem>>,
}

#[derive(Clone)]
pub struct MusicEngine {
    inner: Arc<Inner>,
}

impl MusicEngine {
    pub fn open<P: AsRef<Path>>(db_path: P) -> Result<Self, rusqlite::Error> {
        let conn = Connection::open(db_path.as_ref())?;
        conn.busy_timeout(Duration::from_secs(3))?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS music_library (
                 alias TEXT PRIMARY KEY,
                 name TEXT NOT NULL,
                 uri TEXT NOT NULL,
                 kind TEXT NOT NULL DEFAULT 'playlist',
                 updated_at TEXT NOT NULL DEFAULT (datetime('now'))
             );
             CREATE TABLE IF NOT EXISTS music_preferences (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS sonora_tracks (
                 path TEXT NOT NULL,
                 playlist TEXT NOT NULL DEFAULT '',
                 title TEXT NOT NULL,
                 artist TEXT NOT NULL DEFAULT '',
                 album TEXT NOT NULL DEFAULT '',
                 source TEXT NOT NULL DEFAULT '',
                 indexed_at TEXT NOT NULL DEFAULT (datetime('now')),
                 PRIMARY KEY (path, playlist)
             );",
        )?;
        spawn_track_indexer(db_path.as_ref().to_path_buf());
        Ok(Self::with(Some(conn)))
    }

    pub fn in_memory() -> Self {
        Self::with(None)
    }

    fn with(conn: Option<Connection>) -> Self {
        Self {
            inner: Arc::new(Inner {
                conn: conn.map(Mutex::new),

                last_played: Mutex::new(None),
            }),
        }
    }

    pub fn last_played(&self) -> Option<LibraryItem> {
        self.inner.last_played.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// The library as it is now (re-read when it changed).
    pub fn library(&self) -> Vec<LibraryItem> {
        renew();
        self.known()
    }

    /// The library for an order that names `said`, one of `kinds`: as last read where it has just
    /// that (what changed since is read beside the order: it took up to 0.7 s of each, 2026-12),
    /// else as it is now.
    fn library_for(&self, said: &str, kinds: &[ItemKind], artist: Option<&str>) -> Vec<LibraryItem> {
        let (said, by, items) = (compact(said), compact(artist.unwrap_or("")), self.known());
        if said.is_empty() || !items.iter().any(|i| kinds.contains(&i.kind) && compact(&i.name) == said && compact(&i.artist).contains(&by)) {
            return self.library();
        }
        std::thread::spawn(renew);
        items
    }

    /// The library as last read: saved aliases first (Sir's own names win), then Sonora's.
    fn known(&self) -> Vec<LibraryItem> {
        let mut items = self.saved();
        items.extend(last_read().items.iter().cloned());
        // Individual songs on Sir's drives, with their tags (the background track index).
        let known: HashSet<String> = items.iter().map(|i| i.uri.clone()).collect();
        items.extend(index_items().into_iter().filter(|i| !known.contains(&i.uri)));
        items
    }

    /// What Sir named of Spotify's, for his phone and out of his own library alone: no line is needed for it (`there_among`).
    pub fn there(&self, named: &Value) -> Option<There> {
        let items: Vec<LibraryItem> = self.library().into_iter().filter(|i| i.uri.starts_with("spotify:")).collect();
        let tracks: Vec<IndexedTrack> = indexed_tracks().into_iter().filter(|t| t.path.starts_with("spotify:track:")).collect();
        there_among(named, &items, &tracks, &crate::phone_self::playlists_here(), self.preference("last_playlist").as_deref())
    }

    /// His playlists on Spotify, for the phone to show: his own first. (Their name and link.)
    pub fn lists_there(&self) -> Vec<(String, String)> {
        let items = self.library();
        let (mut own, others): (Vec<&LibraryItem>, Vec<&LibraryItem>) = items.iter().filter(|i| i.kind == ItemKind::Playlist && i.uri.starts_with("spotify:playlist:")).partition(|i| !i.artist.eq_ignore_ascii_case("spotify"));
        own.extend(others);
        own.into_iter().map(|i| (i.name.clone(), i.uri.clone())).collect()
    }

    /// Spotify on the phone plays that now. (`alone`: without internet, so it lies on the phone itself.)
    pub fn plays_there(&self, what: &Value, alone: bool) {
        let Some(list) = [&what["list"], &what["uri"]].into_iter().filter_map(Value::as_str).find(|uri| uri.starts_with("spotify:playlist:")) else { return };
        if let Some((name, _)) = self.lists_there().into_iter().find(|(_, uri)| uri == list) {
            self.set_preference("last_playlist", &name);
        }
        if alone {
            crate::phone_self::lies_here(list);
        }
    }

    fn saved(&self) -> Vec<LibraryItem> {
        let Some(conn) = &self.inner.conn else { return Vec::new() };
        let conn = conn.lock().unwrap_or_else(|e| e.into_inner());
        let Ok(mut stmt) = conn.prepare("SELECT alias, name, uri, kind FROM music_library") else { return Vec::new() };
        stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?)))
            .map(|rows| {
                rows.flatten()
                    .map(|(alias, _name, uri, kind)| LibraryItem {
                        kind: if kind == "track" { ItemKind::Track } else if uri.contains(":album:") { ItemKind::Album } else { ItemKind::Playlist },
                        name: alias,
                        uri,
                        artist: String::new(),
                        source: "saved",
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn save_alias(&self, alias: &str, target: &str) -> Result<String, String> {
        let conn = self.inner.conn.as_ref().ok_or("Music aliases are not persisted in this session.")?;
        // A URI / link, or the name of something already in the library.
        let (name, uri, kind) = if let Some(uri) = spotify_uri(target) {
            (alias.to_string(), uri.clone(), if uri.contains(":track:") { "track" } else { "playlist" })
        } else {
            let items = self.library();
            let (item, _) = best_match(&items, target, &[ItemKind::Playlist, ItemKind::Album, ItemKind::Track], None).ok_or_else(|| format!("Nothing in the library matches '{target}'."))?;
            (item.name.clone(), item.uri.clone(), if item.kind == ItemKind::Track { "track" } else { "playlist" })
        };
        conn.lock()
            .unwrap_or_else(|e| e.into_inner())
            .execute(
                "INSERT INTO music_library (alias, name, uri, kind, updated_at) VALUES (?1, ?2, ?3, ?4, datetime('now'))
                 ON CONFLICT(alias) DO UPDATE SET name = excluded.name, uri = excluded.uri, kind = excluded.kind, updated_at = excluded.updated_at",
                params![alias.trim(), name, uri, kind],
            )
            .map_err(|e| e.to_string())?;
        Ok(format!("Saved '{alias}' → {name} ({uri})."))
    }

    // --------------------------------------------------------------------- the tool ----

    /// `control_music(action, song_name, playlist_name, artist_name, player_preference, level)`.
    pub async fn control(&self, args: &Value) -> Result<String, String> {
        let action = str_arg(args, &["action", "command"]).unwrap_or("play").to_lowercase().replace([' ', '-'], "_");
        // (What the phone's Spotify can't be asked for, and no word of a player that is not there.)
        if crate::platform::inside() && !matches!(action.as_str(), "list_playlists" | "playlists" | "list") {
            return Err(if matches!(action.as_str(), "what_is_playing" | "now_playing" | "current" | "status") { "Your phone tells no app what another one plays, Sir." } else { "Spotify on your phone takes play, pause, skip and shuffle from me, Sir, and no more." }.into());
        }
        let song = str_arg(args, &["song_name", "song", "track", "title"]);
        let playlist = str_arg(args, &["playlist_name", "playlist"]);
        let artist = str_arg(args, &["artist_name", "artist"]);
        let album = str_arg(args, &["album_name", "album"]);
        let requested = str_arg(args, &["player_preference", "player", "app"]).unwrap_or("auto").to_lowercase();
        let preferred = self.inner.conn.as_ref().and_then(|conn| {
            let conn = conn.lock().unwrap_or_else(|e| e.into_inner());
            conn.query_row("SELECT value FROM music_preferences WHERE key='player'", [], |r| r.get::<_, String>(0)).ok()
        });
        let preference = if requested == "auto" { preferred.as_deref().unwrap_or("auto") } else { &requested };
        // (With no player named, what he pauses or skips is what plays, whatever else is open.)
        let what_plays = requested == "auto" && matches!(action.as_str(), "pause" | "stop" | "toggle" | "play_pause" | "next" | "next_track" | "skip" | "next_song" | "previous" | "previous_track" | "prev_track" | "back" | "previous_song");
        let goes_on = requested == "auto" && matches!(action.as_str(), "resume" | "continue" | "unpause");
        let playing = if what_plays { now_playing().await.filter(|now| now.playing) } else if goes_on { stopped_last().await } else { None };
        let player = match playing {
            Some(now) => now.app.to_lowercase(),
            None => detect_player(preference).await.id().to_string(),
        };
        let meant = if matches!(action.as_str(), "play" | "start" | "play_song" | "play_track" | "play_album") { described(song.or(album).unwrap_or(""), artist).await? } else { None };
        let (song, artist, album) = meant.as_ref().map_or((song, artist, album), |(song, artist, album)| (song.as_deref(), Some(artist.as_str()), album.as_deref()));
        let named = song.or(playlist).or(artist).or(album).is_some();
        let style = str_arg(args, &["style", "mood", "genre"]).filter(|_| !named).map(|said| style_of(said).unwrap_or(said));
        match action.as_str() {
            "play" | "pick_music" | "play_something" if style.is_some() => self.play_style(style.unwrap_or_default(), &player).await,
            "set_preferred_player" => {
                if !matches!(requested.as_str(), "auto" | "sonora" | "spotify" | "local") { return Err("Choose auto, sonora, spotify or local.".into()); }
                let conn = self.inner.conn.as_ref().ok_or("Music preference storage is unavailable.")?;
                conn.lock().unwrap_or_else(|e| e.into_inner()).execute("INSERT INTO music_preferences(key,value) VALUES('player',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value", [&requested]).map_err(|e| e.to_string())?;
                Ok(format!("Preferred music player set to {requested}."))
            }
            "welcome_home" => {
                match self.play(Some("Highway to Hell"), Some("JaysRock"), Some("AC/DC"), None, &player).await {
                    Ok(result) => Ok(result),
                    Err(first) => {
                        warn!("[MUSIC] Welcome playback failed: {first}");
                        if let Ok(result) = self.play(Some("Highway to Hell"), None, Some("AC/DC"), None, &player).await { return Ok(result); }
                        if player != "spotify" {
                            if let Ok(result) = self.play(Some("Highway to Hell"), None, Some("AC/DC"), None, "spotify").await { return Ok(result); }
                        }
                        let url = "https://music.youtube.com/search?q=AC%2FDC%20Highway%20to%20Hell";
                        match open_uri(url).await {
                            Ok(()) => Err(format!("Playback could not be verified. I opened the AC/DC Highway to Hell search in YouTube Music; select Play there. {first}")),
                            Err(error) => Err(format!("Playback could not be started: {first}. The YouTube Music fallback also failed: {error}")),
                        }
                    }
                }
            }
            "pick_music" | "play_something" | "surprise_me" | "choose_music" => self.pick_music(&player).await,
            "play_from_playlist" | "play_track_from_playlist" | "play_in_playlist" => {
                let song = song.ok_or("play_from_playlist needs song_name.")?;
                let list = playlist.ok_or("play_from_playlist needs playlist_name.")?;
                self.play_track_directly_from_playlist(song, list, artist, &player).await
            }
            "play" | "start" | "play_playlist" | "play_song" | "play_track" | "shuffle" | "play_artist" | "play_album" => {
                // (The song he repeats at Sir's word is over with the next one he asks for.)
                if named && ONE_REPEATS.swap(false, std::sync::atomic::Ordering::AcqRel) && player == "sonora" && sonora_up().await.is_some() {
                    let _ = pipe(crate::sonora::switch("repeat", Some("off")), crate::sonora::QUICK).await;
                }
                // "Shuffle my JaysRock playlist": Sonora's shuffle on, then the playlist.
                if action == "shuffle" && player == "sonora" && sonora_up().await.is_some() {
                    let _ = pipe(crate::sonora::switch("shuffle", Some("on")), crate::sonora::QUICK).await;
                }
                if song.is_none() && playlist.is_none() && artist.is_none() && album.is_none() {
                    // ("Play some music" with nothing to go on with: one of his playlists.)
                    return match go_on(&player).await {
                        Err(why) if why.contains(NOTHING_LOADED) && player != "local" => self.pick_music(&player).await,
                        told => told,
                    };
                }
                self.play(song, playlist, artist, album, &player).await
            }
            "pause" | "stop" => session_control(SessionOp::Pause, &player).await,
            "stop_all" | "stop_everything" | "pause_all" | "pause_everything" => Ok(stop_all_active_media().await.describe()),
            "resume" | "continue" | "unpause" => match go_on(&player).await {
                // (Nothing in the music player: what else stands paused goes on, a video in the browser.)
                Err(why) if goes_on && why.contains(NOTHING_LOADED) => match now_playing().await.filter(|now| !now.app.to_lowercase().contains(&player)) {
                    Some(now) => go_on(&now.app.to_lowercase()).await,
                    None => Err(why),
                },
                told => told,
            },
            "toggle" | "play_pause" => session_control(SessionOp::Toggle, &player).await,
            "next" | "next_track" | "skip" | "next_song" | "previous" | "previous_track" | "prev_track" | "back" | "previous_song" => {
                let way = || if action.starts_with('p') || action == "back" { SessionOp::Previous } else { SessionOp::Next };
                // (More than three seconds into a song Sonora's first "previous" only starts it over.)
                let far = || async { pipe(crate::sonora::playback("current-track"), crate::sonora::QUICK).await.is_ok_and(|v| v["current"]["position"].as_f64().is_some_and(|at| at > 3.)) };
                let over = player.contains("sonora") && matches!(way(), SessionOp::Previous) && far().await;
                // ("Skip two songs": one after the other.)
                for _ in 1..args["count"].as_u64().unwrap_or(1).clamp(1, 20) + u64::from(over) {
                    session_control(way(), &player).await?;
                    tokio::time::sleep(Duration::from_millis(350)).await;
                }
                let gone = session_control(way(), &player).await;
                *crate::crash_guard::lock(&SKIPPED) = Some(std::time::Instant::now());
                gone
            }
            // Sonora's queue and switches, through its remote control (started when it isn't).
            "queue_show" | "show_queue" | "queue" | "what_is_next" | "up_next" => {
                sonora_up().await.ok_or(NO_SONORA)?;
                let queue = pipe(crate::sonora::queue_snapshot(), crate::sonora::QUICK).await.map_err(|e| said(&e))?;
                Ok(crate::sonora::describe_queue(&queue, 5))
            }
            "queue_add" | "add_to_queue" | "play_next" => {
                let fresh = sonora_up().await.ok_or(NO_SONORA)?;
                // (One picked from a list that was shown is that very song: it is not looked for once more.)
                let (items, what) = match str_arg(args, &["link"]) {
                    Some(link) if link.starts_with("https://") => (vec![crate::sonora::Item::Link(link.into())], format!("the song '{}'", song.unwrap_or(link))),
                    Some(file) => (vec![crate::sonora::Item::Path(file.into())], format!("the song '{}'", song.unwrap_or(file))),
                    None => self.sonora_items_named(song, playlist, artist, album).await?,
                };
                let next = action == "play_next" || str_arg(args, &["position"]).is_some_and(|p| p.eq_ignore_ascii_case("next"));
                queue_on_sonora(if next { "play-next" } else { "add" }, &items, fresh).await.map_err(|e| said(&e))?;
                Ok(format!("Queued {what} {}.", if next { "to play next" } else { "at the end of Sonora's queue" }))
            }
            "loop" => loop_part(args).await,
            // (Whatever is to repeat now, a part of the song no longer does.)
            "set_repeat" if LOOP.swap(0, std::sync::atomic::Ordering::AcqRel) != 0 && str_arg(args, &["state"]) == Some("off") => Ok("On it goes, Sir.".into()),
            "set_shuffle" | "set_repeat" | "like" | "unlike" | "seek" => {
                let state = str_arg(args, &["state", "mode", "position"]).unwrap_or("").to_lowercase();
                // ("Shuffle it again": off and on, and the whole list comes in a new order.)
                if action == "set_shuffle" && state == "again" && sonora_up().await.is_some() {
                    pipe(crate::sonora::switch("shuffle", Some("off")), crate::sonora::QUICK).await.map_err(|e| said(&e))?;
                }
                let order = match action.as_str() {
                    "set_shuffle" => crate::sonora::switch("shuffle", Some(on_off(&state).unwrap_or("on"))),
                    "set_repeat" => crate::sonora::switch("repeat", Some(repeat_mode(&state))),
                    "like" => crate::sonora::switch("like", Some("on")),
                    "unlike" => crate::sonora::switch("like", Some("off")),
                    _ if matches!(state.as_str(), "chorus" | "last_chorus" | "solo" | "singing") => crate::sonora::seek(part_of_song(&state).await?),
                    _ => crate::sonora::seek(seek_of(args.get("position").unwrap_or(&Value::Null)).ok_or("seek needs 'position': seconds (90 or \"1:30\"), a step (\"+30\", \"-10\") or a share (\"50%\").")?),
                };
                sonora_up().await.ok_or(NO_SONORA)?;
                // ("Next song, and like it": the old one is still named for a moment.)
                let since = crate::crash_guard::lock(&SKIPPED).map(|at| at.elapsed());
                if let Some(left) = since.and_then(|since| Duration::from_millis(1200).checked_sub(since)).filter(|_| action.ends_with("like")) {
                    tokio::time::sleep(left).await;
                }
                pipe(order, crate::sonora::QUICK).await.map_err(|e| said(&e))?;
                if action == "set_repeat" {
                    ONE_REPEATS.store(repeat_mode(&state) == "one", std::sync::atomic::Ordering::Release);
                }
                let current = pipe(crate::sonora::playback("current-track"), crate::sonora::QUICK).await.ok();
                let playing = current.as_ref().and_then(crate::sonora::describe_current);
                if action == "seek" && current.is_some() && playing.is_none() {
                    return Err(NOTHING_LOADED.into());
                }
                let done = match action.as_str() {
                    "set_shuffle" if state == "again" => "Shuffled anew".to_string(),
                    "set_shuffle" => format!("Shuffle is {} on Sonora", on_off(&state).unwrap_or("on")),
                    "set_repeat" => format!("Repeat is {} on Sonora", match repeat_mode(&state) { "one" => "on for this song", "all" => "on", _ => "off" }),
                    "like" => "Saved to your liked songs".to_string(),
                    "unlike" => "Removed from your liked songs".to_string(),
                    _ => "Moved".to_string(),
                };
                Ok(match playing {
                    Some(now) => format!("{done}: {now}."),
                    None => format!("{done}."),
                })
            }
            // (Sonora's remote control has no request for these: said plainly, never pretended.)
            "clear_queue" | "remove_from_queue" => Err("Sonora's remote control can't take anything out of its queue, Sir: that is done in Sonora's queue panel. I can add to it, play something next or skip.".into()),
            "edit_playlist" | "add_to_playlist" | "remove_from_playlist" | "create_playlist" => {
                Err("Sonora's remote control can't change playlists, Sir: that is done in Sonora itself. I can save the song to your liked songs or queue it.".into())
            }
            // The player's own volume: its mixer channel (the master volume when it has none). A
            // level with a sign is a step: "-50" was once clamped to the level 0 and muted the PC.
            "set_volume" | "volume" => {
                let level = args.get("level").or_else(|| args.get("volume")).ok_or("set_volume needs 'level' (0-100, or a step such as \"+10\").")?;
                crate::audio_mixer::player_volume(level).await
            }
            "newest" => {
                let (name, year) = crate::song_words::newest(args["artist_name"].as_str().ok_or("Of which band, Sir?")?, args["of"] == "album").await?;
                let line = format!("{name}, Sir, from {year}.");
                Ok(format!("{line}\nSpoken: {line}"))
            }
            // ("How long is this song?", "which album is this?")
            "what_is_playing" if matches!(args["ask"].as_str(), Some("tempo" | "key" | "both")) => crate::song_sound::told(args["ask"].as_str().unwrap_or("")).await.map(|line| format!("{line}\nSpoken: {line}")),
            "what_is_playing" if args["ask"].is_string() => Ok(match now_playing().await {
                Some(np) if args["ask"] == "genre" => format!("Now playing: {}.\nSpoken: {}", np.describe(), crate::song_words::genre(&np.title, &np.artist).await),
                Some(np) if args["ask"] == "year" => format!("Now playing: {}.\nSpoken: {}", np.describe(), crate::song_words::came_out(&np.title, &np.artist).await),
                Some(np) => format!("Now playing: {}.\nSpoken: {}", np.describe(), np.told(args["ask"].as_str().unwrap_or(""))),
                None => "Nothing is playing right now (no active media session).".into(),
            }),
            "what_is_playing" | "now_playing" | "current" | "status" => {
                // Sonora says more of what it plays (where in the song, liked, from which playlist).
                let sonora = match player.as_str() {
                    "sonora" => pipe(crate::sonora::playback("current-track"), crate::sonora::QUICK).await.ok().filter(|v| v["current"]["state"] == "playing"),
                    _ => None,
                };
                if let Some(now) = sonora.and_then(|v| crate::sonora::describe_current(&v)) {
                    return Ok(format!("Now playing on Sonora: {now}."));
                }
                match now_playing().await {
                    Some(np) => Ok(format!("Now playing: {}.", np.describe())),
                    None => Ok("Nothing is playing right now (no active media session).".into()),
                }
            }
            "list_playlists" | "playlists" | "list" => {
                let names: Vec<String> = self.library().into_iter().filter(|i| matches!(i.kind, ItemKind::Playlist | ItemKind::LocalPlaylist)).map(|i| i.name).take(40).collect();
                if names.is_empty() {
                    Err("I can't see any playlists (Sonora's library cache is empty or missing).".into())
                } else {
                    let songs = indexed_tracks();
                    let local = songs.iter().filter(|t| !t.path.starts_with("spotify:")).count();
                    Ok(format!("Sir's playlists: {}. Track index: {} individual songs ({local} local files and playlist entries).", names.join(", "), songs.len()))
                }
            }
            "save_alias" | "remember_playlist" | "save_playlist" => {
                let alias = playlist.or(song).ok_or("save_alias needs 'playlist_name' (the alias).")?;
                let target = str_arg(args, &["uri", "link", "target"]).ok_or("save_alias needs 'uri' (a spotify: URI, open.spotify.com link or library name).")?;
                self.save_alias(alias, target)
            }
            other => Err(format!("Unknown music action '{other}' (play, pause, stop_all, resume, next_track, previous_track, set_volume, what_is_playing, list_playlists, save_alias, queue_show, queue_add, play_next, set_shuffle, set_repeat, seek, like, unlike).")),
        }
    }

    /// Resolves what Sir named and starts it.
    async fn play(&self, song: Option<&str>, playlist: Option<&str>, artist: Option<&str>, album: Option<&str>, player: &str) -> Result<String, String> {
        if let Some(song) = song {
            *ASKED.lock().unwrap_or_else(|e| e.into_inner()) = Some((song.to_string(), std::time::Instant::now()));
        }
        if let (Some(s), Some(p)) = (song, playlist) {
            // A song inside a named playlist: that playlist's own entry, never a search.
            if self.playlist_members(p).await.is_some_and(|(_, m)| !m.is_empty()) {
                return Box::pin(self.play_track_directly_from_playlist(s, p, artist, player)).await;
            }
        }
        let local_only = player.contains("local") || player.contains("file");
        let engine = self.clone();
        // (A playlist of his own drives plays by its entries: those are read anew.)
        let (said, kinds, by): (_, &'static [ItemKind], _) = match (song, playlist, album) {
            (Some(song), ..) => (song, &[ItemKind::Track, ItemKind::LocalFile], artist),
            (_, Some(playlist), _) => (playlist, &[ItemKind::Playlist], None),
            (.., Some(album)) => (album, &[ItemKind::Album], artist),
            _ => (artist.unwrap_or(""), &[ItemKind::Artist], None),
        };
        let (said, by) = (said.to_string(), by.map(String::from));
        let items = tokio::task::spawn_blocking(move || engine.library_for(&said, kinds, by.as_deref())).await.map_err(|e| e.to_string())?;
        let items: Vec<_> = items.into_iter().filter(|item| !local_only || matches!(item.kind, ItemKind::LocalFile | ItemKind::LocalPlaylist)).collect();
        let last = self.preference("last_playlist");
        let context = playlist.and_then(|name| find_playlist(&items, name, last.as_deref()).map(|(i, _)| i.clone()));
        let members = context.as_ref().and_then(|item| last_read().members.get(&compact(&item.name)).cloned()).unwrap_or_default();
        // A known playlist's members are authoritative; never label a global match as belonging
        // to that playlist. Missing remote membership is reported explicitly below.
        let wanted = if let Some(s) = song {
            best_match(if members.is_empty() { &items } else { &members }, s, &[ItemKind::Track, ItemKind::LocalFile], artist).map(|(i, _)| i.clone())
        } else if let Some(p) = playlist {
            // A name that is no playlist may still be an album, a saved song or an artist.
            find_playlist(&items, p, last.as_deref())
                .or_else(|| best_match(&items, p, &[ItemKind::Album], None))
                .or_else(|| best_match(&items, p, &[ItemKind::Track, ItemKind::LocalFile], artist))
                .or_else(|| best_match(&items, p, &[ItemKind::Artist], None))
                .map(|(i, _)| i.clone())
        } else if let Some(a) = album {
            best_match(&items, a, &[ItemKind::Album], artist).map(|(i, _)| i.clone())
        } else {
            artist.and_then(|a| best_match(&items, a, &[ItemKind::Artist], None)).map(|(i, _)| i.clone())
        };
        // Not one of that very title: a song he knows by its sound comes before what only looks
        // like it, and before whatever a search for the misheard words finds.
        let near = song.filter(|s| playlist.is_none() && !local_only && wanted.as_ref().is_none_or(|i| compact(&i.name) != compact(s)));
        let wanted = match near.and_then(|s| crate::music_memory::known_song(s, artist)) {
            Some((title, by)) => match best_match(&items, &title, &[ItemKind::Track], Some(&by)).filter(|(i, _)| compact(&i.name) == compact(&title)) {
                Some((own, _)) => Some(own.clone()),
                None => {
                    *ASKED.lock().unwrap_or_else(|e| e.into_inner()) = Some((title.clone(), std::time::Instant::now()));
                    return search_and_play(&format!("{title} {}", crate::lyric_source::lead(&by)), &title, "song", player).await;
                }
            },
            None => wanted,
        };
        if song.is_some() && !members.is_empty() && wanted.is_none() {
            return Err(format!("I couldn't find '{}' inside playlist '{}'.", song.unwrap_or_default(), playlist.unwrap_or_default()));
        }
        let item = match wanted {
            Some(i) => i,
            None => {
                let name = song.or(playlist).or(album).or(artist).unwrap_or("");
                match find_local(name, song.is_some()).await {
                    Some(local) => local,
                    // Not in the library: a Spotify search for it.
                    None if !local_only && !name.is_empty() => {
                        let query = [song, artist].into_iter().flatten().collect::<Vec<_>>().join(" ");
                        let query = if query.is_empty() { name.to_string() } else { query };
                        let kind = if song.is_some() { "song" } else if playlist.is_some() { "playlist" } else if album.is_some() { "album" } else { "artist" };
                        return search_and_play(&query, name, kind, player).await;
                    }
                    None => return Err(format!("I couldn't find '{name}' in the library or the local music files.")),
                }
            }
        };
        let result = match (player, item.kind) {
            ("sonora", _) => play_sonora(&item, &members).await,
            (_, ItemKind::LocalFile | ItemKind::LocalPlaylist) => {
                crate::file_ops::open_with(Path::new(&item.uri), None).await.map(|_| format!("Opened the local {} '{}' in the default player; playback is not verified ({}).", item.kind.label(), item.name, item.uri))
            }
            _ => self.play_spotify(&item).await,
        }?;
        info!("[MUSIC] {result}");
        if matches!(item.kind, ItemKind::Playlist | ItemKind::LocalPlaylist) {
            self.set_preference("last_playlist", &item.name);
        }
        *self.inner.last_played.lock().unwrap_or_else(|e| e.into_inner()) = Some(context.clone().filter(|_| item.kind == ItemKind::Track).unwrap_or_else(|| item.clone()));
        Ok(match context {
            Some(c) if matches!(item.kind, ItemKind::Track | ItemKind::LocalFile) && !members.is_empty() => format!("{result} From the indexed playlist '{}'.", c.name),
            Some(c) if matches!(item.kind, ItemKind::Track | ItemKind::LocalFile) => format!("{result} Playlist '{}' was found, but its track membership is not cached; I matched the song globally.", c.name),
            _ => result,
        })
    }

    fn preference(&self, key: &str) -> Option<String> {
        let conn = self.inner.conn.as_ref()?.lock().unwrap_or_else(|e| e.into_inner());
        conn.query_row("SELECT value FROM music_preferences WHERE key=?1", [key], |r| r.get::<_, String>(0)).ok()
    }

    fn set_preference(&self, key: &str, value: &str) {
        if let Some(conn) = &self.inner.conn {
            let _ = conn.lock().unwrap_or_else(|e| e.into_inner()).execute(
                "INSERT INTO music_preferences(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
                params![key, value],
            );
        }
    }

    /// "Play something calm", "some jazz": a playlist of his that is called so, else the best one
    /// his player finds.
    async fn play_style(&self, style: &str, player: &str) -> Result<String, String> {
        let engine = self.clone();
        let items = tokio::task::spawn_blocking(move || engine.library()).await.map_err(|e| e.to_string())?;
        match playlist_of_style(&items, style) {
            Some(own) => self.play(None, Some(&own), None, None, player).await,
            None => search_and_play(&format!("{style} music"), &format!("{style} music"), "playlist", player).await,
        }
    }

    /// "Pick some good music": JAI decides — one of Sir's own playlists, the one he played
    /// last or whichever suits the time of day — and starts it.
    async fn pick_music(&self, player: &str) -> Result<String, String> {
        let engine = self.clone();
        let items = tokio::task::spawn_blocking(move || engine.library()).await.map_err(|e| e.to_string())?;
        let last = self.preference("last_playlist");
        let choice = choose_playlist(&items, last.as_deref(), chrono::Local::now())
            .ok_or("I can't see any of your playlists (Sonora's library cache is empty or missing).")?;
        info!("[MUSIC] Picking '{choice}' for Sir");
        let result = self.play(None, Some(&choice), None, None, player).await?;
        Ok(format!("I picked your playlist '{choice}'. {result}"))
    }

    /// What Sir named, as Sonora is handed it, and its name: from his library (its link or its
    /// files), else the best hit of Sonora's own search.
    async fn sonora_items_named(&self, song: Option<&str>, playlist: Option<&str>, artist: Option<&str>, album: Option<&str>) -> Result<(Vec<crate::sonora::Item>, String), String> {
        let engine = self.clone();
        let items = tokio::task::spawn_blocking(move || engine.library()).await.map_err(|e| e.to_string())?;
        let found = match (song, playlist, album, artist) {
            (Some(s), ..) => best_match(&items, s, &[ItemKind::Track, ItemKind::LocalFile], artist),
            (None, Some(p), ..) => find_playlist(&items, p, self.preference("last_playlist").as_deref()),
            (None, None, Some(a), _) => best_match(&items, a, &[ItemKind::Album], artist),
            (None, None, None, Some(a)) => best_match(&items, a, &[ItemKind::Artist], None),
            _ => return Err("Name a song, an album, a playlist or an artist to queue.".into()),
        };
        if let Some((item, _)) = found {
            let members = last_read().members.get(&compact(&item.name)).cloned().unwrap_or_default();
            let handed = sonora_items(item, &members);
            if !handed.is_empty() {
                return Ok((handed, format!("the {} '{}'", item.kind.label(), item.name)));
            }
        }
        let known = song.and_then(|s| crate::music_memory::known_song(s, artist)).map(|(title, by)| format!("{title} {}", crate::lyric_source::lead(&by)));
        let (text, kind) = match (song, playlist, album, artist) {
            (Some(s), ..) => (known.unwrap_or_else(|| [Some(s), artist].into_iter().flatten().collect::<Vec<_>>().join(" ")), "song"),
            (None, Some(p), ..) => (p.to_string(), "playlist"),
            (None, None, Some(a), _) => ([Some(a), artist].into_iter().flatten().collect::<Vec<_>>().join(" "), "album"),
            (None, None, None, a) => (a.unwrap_or_default().to_string(), "artist"),
        };
        Ok((vec![crate::sonora::Item::Search { text: text.clone(), kind }], format!("Sonora's best hit for '{text}'")))
    }

    /// The playlist Sir named and its ordered tracks (empty when only its name is known).
    async fn playlist_members(&self, playlist: &str) -> Option<(LibraryItem, Vec<LibraryItem>)> {
        let engine = self.clone();
        let items = tokio::task::spawn_blocking(move || engine.library()).await.ok()?;
        let list = find_playlist(&items, playlist, self.preference("last_playlist").as_deref()).map(|(i, _)| i.clone())?;
        let members = last_read().members.get(&compact(&list.name)).cloned().unwrap_or_default();
        Some((list, members))
    }

    /// "Play Highway to Hell from my playlist JaysRock (without search)": the exact entry of
    /// that playlist. Sonora gets the track link through its hand-off, else the playlist itself
    /// skipped forward to the entry; a local playlist becomes a queue starting at the entry.
    /// Sonora's search bar is never touched.
    pub async fn play_track_directly_from_playlist(&self, song: &str, playlist: &str, artist: Option<&str>, player: &str) -> Result<String, String> {
        let (list, members) = self.playlist_members(playlist).await.ok_or_else(|| format!("I can't find a playlist called '{playlist}'."))?;
        if members.is_empty() {
            return Err(format!("I know the playlist '{}', but its track list isn't on this PC — download it in Sonora and I can play straight from it.", list.name));
        }
        // ("A random song from my Focus playlist": any of its songs, not its first.)
        let found = if any_song(song) {
            let i = (uuid::Uuid::new_v4().as_u128() % members.len() as u128) as usize;
            Some((i, &members[i]))
        } else {
            playlist_position(&members, song, artist)
        };
        let (index, track) = found.map(|(i, t)| (i, t.clone())).ok_or_else(|| format!("I couldn't find '{song}' inside playlist '{}'.", list.name))?;
        info!("[MUSIC] '{song}' is #{} of {} in '{}' → {}", index + 1, members.len(), list.name, track.uri);
        let result = if player == "sonora" {
            play_sonora_in_playlist(&track, &list).await?
        } else if track.kind == ItemKind::LocalFile {
            crate::file_ops::open_with(Path::new(&track.uri), None).await.map(|_| format!("Opened '{}' in the default player.", track.name))?
        } else {
            self.play_spotify(&track).await?
        };
        *self.inner.last_played.lock().unwrap_or_else(|e| e.into_inner()) = Some(list.clone());
        self.set_preference("last_playlist", &list.name);
        Ok(format!("{result} Track {} of {} in your playlist '{}', played directly (no search).", index + 1, members.len(), list.name))
    }

    /// Opens a `spotify:` URI in the Spotify app and makes sure it actually plays.
    async fn play_spotify(&self, item: &LibraryItem) -> Result<String, String> {
        ensure_spotify_ready().await?;
        let before = session_of("spotify").await;
        let what = if item.artist.is_empty() || item.kind == ItemKind::Playlist {
            format!("the {} '{}'", item.kind.label(), item.name)
        } else {
            format!("'{}' by {}", item.name, item.artist)
        };
        // Tracks and albums start on their own with ":play"; playlists only navigate.
        let uri = match item.kind {
            ItemKind::Track | ItemKind::Album => format!("{}:play", item.uri),
            _ => item.uri.clone(),
        };
        open_uri(&uri).await?;
        // Playing *this*: the song itself, or (a list) a different song than before — resuming
        // whatever Spotify held last is not success.
        let started = |np: &Option<NowPlaying>| -> bool {
            let Some(np) = np else { return false };
            if !np.playing {
                return false;
            }
            match item.kind {
                ItemKind::Track => name_score(&item.name, &np.title) >= 0.8,
                _ => before.as_ref().is_none_or(|b| b.title != np.title),
            }
        };
        // Spotify may have to start first.
        let mut nudged = false;
        for step in 0..24 {
            tokio::time::sleep(Duration::from_millis(500)).await;
            let now = session_of("spotify").await;
            if started(&now) {
                let np = now.unwrap_or_default();
                return Ok(format!("Playing {what} on Spotify — now: {}.", np.describe()));
            }
            // Navigated but not playing: press play in Spotify once the page had time to load.
            if step == 7 && !nudged {
                nudged = true;
                nudge_spotify_play(item.kind == ItemKind::Playlist).await;
            }
        }
        let now = session_of("spotify").await;
        match now {
            Some(np) if started(&Some(np.clone())) => Ok(format!("Playing {what} on Spotify — now: {}.", np.describe())),
            _ => Err(format!("I opened {what} in Spotify, but it did not start playing; Spotify may need a click on Play.")),
        }
    }
}

/// The playlist JAI picks when Sir leaves the choice to him: his own playlists first (not
/// Spotify's mixes), the last one he played, a name that suits the hour, and his taste for rock;
/// the day of the year varies the pick among equals.
fn choose_playlist(items: &[LibraryItem], last: Option<&str>, now: chrono::DateTime<chrono::Local>) -> Option<String> {
    use chrono::{Datelike, Timelike};
    let lists: Vec<&LibraryItem> = items.iter().filter(|i| matches!(i.kind, ItemKind::Playlist | ItemKind::LocalPlaylist)).collect();
    let own: Vec<&LibraryItem> = lists.iter().copied().filter(|i| !i.artist.eq_ignore_ascii_case("spotify")).collect();
    let pool = if own.is_empty() { lists } else { own };
    let weekday = now.weekday().num_days_from_monday() < 5;
    let mood: &[&str] = match now.hour() {
        5..=11 => &["morning", "chill", "focus", "acoustic"],
        12..=17 if weekday => &["focus", "study", "lofi", "concentration"],
        12..=17 => &["rock", "hits", "mix", "party"],
        18..=23 => &["rock", "rap", "gaming", "party", "hits"],
        _ => &["chill", "sleep", "lofi", "calm"],
    };
    pool.into_iter()
        .map(|item| {
            let name = item.name.to_lowercase();
            let mut score = 0.0;
            if last.is_some_and(|l| name_score(l, &item.name) >= 0.95) {
                score += 2.5;
            }
            if mood.iter().any(|m| name.contains(m)) {
                score += 1.5;
            }
            if name.contains("rock") {
                score += 0.5;
            }
            score += f64::from((compact(&item.name).bytes().map(u32::from).sum::<u32>() + now.ordinal()) % 7) * 0.01;
            (item, score)
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(item, _)| item.name.clone())
}

/// Launch arguments are passed as discrete OS arguments, never through a command shell.
/// Sonora's single-instance handler accepts provider links and local files (upstream
/// crates/sonora/src/main.rs, `follow` / `single::claim`).
async fn launch_sonora(arguments: Vec<String>) -> Result<(), String> {
    if crate::platform::hands_off() {
        return Err(HANDS_OFF.into());
    }
    let executable = sonora_binary().ok_or(if cfg!(windows) { "Sonora.exe was not found in D:\\Program Files\\Sonora or the user installation paths." } else { "Sonora is not installed here (no sonora on the PATH, no Flatpak): install it from the AUR or Flathub, or use Spotify or the local library." })?;
    tokio::task::spawn_blocking(move || {
        let mut command = std::process::Command::new(executable);
        command.args(arguments).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        #[cfg(windows)]
        { use std::os::windows::process::CommandExt; command.creation_flags(0x08000000); }
        let mut child = command.spawn().map_err(|e| format!("Could not launch Sonora: {e}"))?;
        // A new process may be the long-lived player or a short hand-off. Reap either safely.
        let _ = std::thread::Builder::new().name("sonora-child".into()).spawn(move || { let _ = child.wait(); });
        Ok(())
    }).await.map_err(|e| e.to_string())?
}

// ------------------------------------------------------- Sonora's remote control ----

/// One order to Sonora's remote control (`sonora.rs`), off the async threads.
async fn pipe(body: Value, wait: Duration) -> Result<Value, crate::sonora::Failure> {
    tokio::task::spawn_blocking(move || crate::sonora::ask(&body, wait)).await.unwrap_or(Err(crate::sonora::Failure::Away))
}

/// Sonora answering on its remote control, started first when it isn't running. Some(true):
/// started just now (its provider may still be signing in); None: no Sonora answers.
pub(crate) async fn sonora_up() -> Option<bool> {
    let asked = || pipe(crate::sonora::playback("current-track"), crate::sonora::QUICK);
    if asked().await.is_ok() {
        return Some(false);
    }
    launch_sonora(Vec::new()).await.ok()?;
    for _ in 0..40 {
        tokio::time::sleep(Duration::from_millis(300)).await;
        if asked().await.is_ok() {
            return Some(true);
        }
    }
    None
}

/// A queue order to Sonora (`place`: play, play-next, add). A Spotify link while Sonora is on
/// another provider switches it to Spotify first; a Sonora started just now is given the
/// moments its provider needs to sign in.
async fn queue_on_sonora(place: &str, items: &[crate::sonora::Item], fresh: bool) -> Result<(), crate::sonora::Failure> {
    use crate::sonora::{Failure, Item};
    let order = crate::sonora::queue(place, items);
    let spotify = items.iter().any(|i| matches!(i, Item::Link(l) if l.contains("open.spotify.com")));
    let (mut switched, mut waited) = (false, 0);
    loop {
        match pipe(order.clone(), crate::sonora::FETCH).await {
            Err(Failure::OtherProvider { .. }) if spotify && !switched => {
                switched = true;
                pipe(crate::sonora::provider("spotify"), crate::sonora::FETCH).await?;
            }
            Err(Failure::SignedOut) if fresh && waited < 20 => {
                waited += 1;
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
            other => return other.map(|_| ()),
        }
    }
}

/// One song on Sonora, begun at `from` (`song_quiz`). It may refuse to be sought into while it
/// still loads.
pub(crate) async fn play_from(path: &str, from: crate::sonora::Seek) -> Result<(), String> {
    use crate::sonora::{link_of, seek, Item, QUICK};
    let fresh = sonora_up().await.ok_or("Sonora does not answer")?;
    let item = link_of(path).map_or_else(|| Item::Path(path.to_string()), Item::Link);
    queue_on_sonora("play", &[item], fresh).await.map_err(|e| said(&e))?;
    let to = seek(from);
    let mut answer = pipe(to.clone(), QUICK).await;
    for _ in 0..10 {
        if answer.is_ok() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
        answer = pipe(to.clone(), QUICK).await;
    }
    answer.map(|_| ()).map_err(|e| said(&e))
}

/// Pauses Sonora (`song_quiz`: the excerpt is over).
pub(crate) async fn rest() {
    if let Err(e) = pipe(crate::sonora::playback("pause"), crate::sonora::QUICK).await {
        tracing::debug!("[MUSIC] Sonora was not paused: {e}");
    }
}

/// The same, if this song is what it plays.
pub(crate) async fn rest_of(title: &str) {
    if sonora_now(Some(title)).await.is_some() {
        rest().await;
    }
}

/// What Sonora plays once it has started (`want`: the song's title, when one was asked for),
/// asked for up to two seconds.
async fn sonora_now(want: Option<&str>) -> Option<String> {
    for _ in 0..8 {
        if let Ok(value) = pipe(crate::sonora::playback("current-track"), crate::sonora::QUICK).await {
            let current = &value["current"];
            let title = current["track"]["title"].as_str().unwrap_or("");
            // ("One" is "One (Remastered 2011)" there.)
            let named = |w: &str| name_score(w, title).max(name_score(w, &crate::music_lyrics::clean_title(title))) >= 0.85;
            if current["state"] == "playing" && want.is_none_or(named) {
                return crate::sonora::describe_current(&value);
            }
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    None
}

/// What Sonora is handed for a library item: its link (a song, an album, a playlist, private or
/// not downloaded) or its file; a local playlist's files in order.
fn sonora_items(item: &LibraryItem, members: &[LibraryItem]) -> Vec<crate::sonora::Item> {
    use crate::sonora::Item;
    let one = |i: &LibraryItem| match i.kind {
        ItemKind::LocalFile => Some(Item::Path(i.uri.clone())),
        _ => crate::sonora::link_of(&i.uri).map(Item::Link),
    };
    match item.kind {
        ItemKind::LocalPlaylist => members.iter().filter(|m| m.kind == ItemKind::LocalFile).take(1000).filter_map(one).collect(),
        _ => one(item).into_iter().collect(),
    }
}

/// Plays `items` at once on Sonora through its remote control, the queue kept after them; a
/// playlist or album in `list` is started as that list, the way Sonora's Play starts it, or not
/// at all (Sir, 2026-12-07: "JAI should never put a plylist in the queue"). None: no Sonora
/// answers there (an older one is handed the item instead).
async fn play_on_sonora(items: &[crate::sonora::Item], what: &str, want: Option<&str>, list: Option<&LibraryItem>) -> Option<Result<String, String>> {
    if items.is_empty() {
        return None;
    }
    let fresh = sonora_up().await?;
    if let Some(list) = list {
        return Some(match start_list(list, fresh).await {
            Some(Some(now)) => Ok(format!("Playing {what} on Sonora. Now playing: {now}.")),
            Some(None) => Ok(format!("Sonora took {what}; it is starting.")),
            None => Err(format!("Sonora's page for {what} did not start it, Sir, and a list never goes into the queue.")),
        });
    }
    Some(match queue_on_sonora("play", items, fresh).await {
        Ok(()) => Ok(match sonora_now(want).await {
            Some(now) => format!("Playing {what} on Sonora. Now playing: {now}."),
            None => format!("Sonora took {what}; it is starting."),
        }),
        Err(e) => Err(said(&e)),
    })
}

/// Sonora's pages cannot be read in this run (`sonora::UNDESCRIBED`).
static UNREADABLE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// A playlist or album started the way Sonora's own Play starts it: the queue replaced by the
/// list, which stays its context, so shuffle mixes that list and nothing else (Sir, 2026-11-27:
/// "it shouldn't put playlists in the queue but actually play them"). Sonora's remote control
/// has no such order (what it is told to play it queues by hand, an empty queue or not: tried
/// live on 2026-12-01 with Sonora 0.51, and read in its `control.rs`), and its arrow keys are
/// the volume. So Sonora is handed the list's link, which opens the list's page, and that
/// page's own Play button is pressed through the accessibility interface
/// (`sonora::press_play`): no key, no mouse. On KDE that interface shows Sonora only while the
/// desktop's accessibility is on: it is switched on for the press and off again at once. Some:
/// the list plays as itself (with what plays, once Sonora's queue shows it); None: it did not
/// start that way.
async fn start_list(list: &LibraryItem, fresh: bool) -> Option<Option<String>> {
    use crate::sonora::{playback, QUICK};
    let link = crate::sonora::link_of(&list.uri)?;
    let current = pipe(playback("current-track"), QUICK).await.ok()?;
    if playing_as_list(list).await.is_some() {
        if current["current"]["state"] != "playing" {
            pipe(playback("play"), QUICK).await.ok()?;
        }
        return Some(crate::sonora::describe_current(&current));
    }
    // (Not where Sonora's pages cannot be read this run: each protocol waited 9 s for a button,
    // 2026-12-06.)
    if UNREADABLE.load(std::sync::atomic::Ordering::Relaxed) {
        return None;
    }
    let front = window_in_front().await;
    launch_sonora(vec![link]).await.ok()?;
    let was_on = accessibility(true).await;
    let mut lit = was_on == Some(false);
    // The page loads its list from the provider first: its button stands within seconds. It is
    // pressed once, and the queue then shows the list as what plays.
    let mut started = None;
    let (mut pressed, mut tries) = (false, if fresh { 72 } else { 44 });
    while started.is_none() && tries > 0 {
        tries -= 1;
        tokio::time::sleep(Duration::from_millis(200)).await;
        if !pressed {
            let name = list.name.clone();
            match tokio::task::spawn_blocking(move || crate::sonora::press_play(&name)).await {
                Ok(Ok(())) => {
                    pressed = true;
                    if std::mem::take(&mut lit) {
                        accessibility(false).await;
                    }
                    // Sonora came to the front with its page: the window Sir was in (his game)
                    // is his again at once, not only when the queue has shown the list.
                    bring_back(front.clone()).await;
                }
                // (Where the switch did not take, a Sonora that was running and is not on the
                // bus will not be: no list starts as itself, now and for the rest of the run.)
                Ok(Err(why)) if why == crate::sonora::UNDESCRIBED && !fresh && was_on.is_none() => {
                    warn!("[MUSIC] {why}: no list starts as itself this run");
                    UNREADABLE.store(true, std::sync::atomic::Ordering::Relaxed);
                    break;
                }
                Ok(Err(why)) => tracing::debug!("[MUSIC] {why}"),
                Err(_) => {}
            }
        } else if let Some(now) = playing_as_list(list).await {
            started = Some(crate::sonora::describe_current(&now));
        }
    }
    if lit {
        accessibility(false).await;
    }
    // (Also where its button never came: the page stands in front of what Sir was doing.)
    bring_back(front).await;
    started
}

/// `sonora::accessibility` off the async threads: whether it was on; None where it could not
/// be switched.
async fn accessibility(on: bool) -> Option<bool> {
    let switched = tokio::task::spawn_blocking(move || crate::sonora::accessibility(on)).await.ok()?;
    switched.map_err(|e| warn!("[MUSIC] {e}")).ok()
}

/// The window in front now, to give it back after another program came forward with a page.
#[cfg(windows)]
async fn window_in_front() -> Option<isize> {
    // SAFETY: a plain query of the foreground window.
    crate::win32::call(|| unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() }.0).await.ok().filter(|hwnd| *hwnd != 0)
}

#[cfg(windows)]
async fn bring_back(front: Option<isize>) {
    if let Some(hwnd) = front.filter(|_| !crate::platform::hands_off()) {
        let _ = crate::win32::call(move || {
            if !crate::win32::is_foreground(hwnd) {
                crate::win32::focus(hwnd);
            }
        })
        .await;
    }
}

#[cfg(not(windows))]
async fn window_in_front() -> Option<String> {
    crate::kde::blocking(|| crate::plasma::available().then(crate::plasma::active).flatten().map(|window| window.uuid)).await.ok().flatten()
}

#[cfg(not(windows))]
async fn bring_back(front: Option<String>) {
    if let Some(uuid) = front.filter(|_| !crate::platform::hands_off()) {
        let _ = crate::kde::blocking(move || {
            if !crate::plasma::active().is_some_and(|now| now.uuid == uuid) {
                let _ = crate::plasma::set_state(&uuid, crate::plasma::state::ACTIVE, true);
            }
        })
        .await;
    }
}

/// Sonora's `current-track` when it plays `list` as that list (its context, not songs of it
/// queued by hand).
async fn playing_as_list(list: &LibraryItem) -> Option<Value> {
    let now = pipe(crate::sonora::playback("current-track"), crate::sonora::QUICK).await.ok()?;
    if !plays_as_list(&now, list) {
        return None;
    }
    let queue = pipe(crate::sonora::queue_snapshot(), crate::sonora::QUICK).await.ok()?;
    (queue["queue"]["current"]["kind"] == "context").then_some(now)
}

/// Whether a `current-track` answer plays from `list` (a playlist or album: its kind, and its id
/// or its name).
fn plays_as_list(now: &Value, list: &LibraryItem) -> bool {
    let origin = &now["current"]["origin"];
    let kind = if list.kind == ItemKind::Album { "album" } else { "playlist" };
    // By its name only where Sonora gives no id (liked songs), and then by that very name:
    // his lists are called alike.
    let its_own = match origin["id"].as_str().filter(|o| !o.is_empty()) {
        Some(o) => same_id(&list.uri, o),
        None => origin["name"].as_str().is_some_and(|n| compact(n) == compact(&list.name)),
    };
    origin["kind"] == kind && its_own
}

/// Whether Sonora's id `id` is the one in the link `uri`, either way round (YouTube Music calls
/// a playlist "VL" and its list's id).
fn same_id(uri: &str, id: &str) -> bool {
    let ours = uri.rsplit([':', '/', '=']).next().unwrap_or_default();
    ours.len().min(id.len()) >= 6 && (ours.contains(id) || id.contains(ours))
}

/// The best hit of a Sonora search answer (`{"hits": […]}`) as a list of `kind` (playlist or
/// album) with its link.
fn found_list(found: &Value, kind: &str) -> Option<LibraryItem> {
    let hit = found["hits"].get(0)?;
    Some(LibraryItem {
        kind: if kind == "album" { ItemKind::Album } else { ItemKind::Playlist },
        name: hit["title"].as_str()?.to_string(),
        uri: hit["link"].as_str().filter(|l| l.starts_with("https://"))?.to_string(),
        artist: hit["by"].as_str().unwrap_or("").to_string(),
        source: "Sonora search",
    })
}

/// A failure of Sonora's as Sir is told it.
fn said(e: &crate::sonora::Failure) -> String {
    format!("{}, Sir.", crate::pim::capitalise(&e.to_string()))
}

const NO_SONORA: &str = "Sonora isn't running, Sir, and it didn't start.";

/// A switch's state as Sir says it: on, off or toggle (None: not said).
fn on_off(said: &str) -> Option<&'static str> {
    match said.trim() {
        "on" | "true" | "yes" | "an" | "ein" | "enable" | "enabled" => Some("on"),
        "off" | "false" | "no" | "aus" | "disable" | "disabled" | "none" => Some("off"),
        "toggle" => Some("toggle"),
        _ => None,
    }
}

/// Whether one song is on repeat at Sir's word.
static ONE_REPEATS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Repeat as Sir says it: one (this song), off, or all (the queue, also when unsaid).
fn repeat_mode(said: &str) -> &'static str {
    match said.trim() {
        "one" | "song" | "track" | "this song" | "this track" | "single" | "lied" => "one",
        s if on_off(s) == Some("off") => "off",
        _ => "all",
    }
}

/// The song that plays, where it is (s) and its words.
pub(crate) async fn song_and_words() -> Result<(crate::lyric_source::Song, f32, crate::lyric_source::Lyrics), String> {
    let now = now_playing().await.ok_or("Nothing is playing right now, Sir.")?;
    let here = now.here();
    let song = crate::lyric_source::Song { title: now.title, artist: now.artist, length: now.length };
    let lyrics = match crate::lyric_source::from_sonora(&song).or_else(|| crate::lyric_source::kept(&song)) {
        Some(lyrics) => Some(lyrics),
        None => crate::lyric_source::find(&song, |_| ()).await,
    };
    let lyrics = lyrics.ok_or("I don't know this song's words, Sir.")?;
    Ok((song, here, lyrics))
}

/// Where a part of the song that plays begins (`place_of`), a moment before it.
async fn part_of_song(part: &str) -> Result<crate::sonora::Seek, String> {
    Ok(crate::sonora::Seek::To((place_of(part).await?.0 - 1.0).max(0.0) as u64))
}

/// Where a part of the song that plays lies (from, until, in s), by its words: its next chorus, the one last sung, the one
/// sung now ("this_chorus", else the next), its solo.
async fn place_of(part: &str) -> Result<(f32, f32), String> {
    let (_, here, lyrics) = song_and_words().await?;
    let (choruses, solo) = crate::party_shows::places(&lyrics);
    let at = match part {
        // ("Skip the intro": never back to it.)
        "singing" => Some((crate::party_shows::first_line(&lyrics).filter(|at| *at > here + 2.0).ok_or("It's over already, Sir.")?, f32::MAX)),
        "chorus" => choruses.iter().find(|at| at.0 > here + 3.0).or(choruses.first()).copied(),
        "this_chorus" => choruses.iter().find(|at| at.1 > here + 1.0).or(choruses.first()).copied(),
        "last_chorus" => choruses.iter().rev().find(|at| at.0 < here - 3.0).or(choruses.first()).copied(),
        _ => solo,
    };
    at.ok_or_else(|| format!("I find no {} in this song, Sir.", if part == "solo" { "solo" } else { "chorus" }))
}

/// Which part is played over and over: the number of its order (0: none).
static LOOP: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// "Loop the chorus", "loop from 1:20 to 1:45", "loop the last 20 seconds": what is to be played over and over (from, until,
/// in s) while `here` of `length` plays, and how he says it. (Chorus and solo: `place`.)
fn span_to_loop(args: &Value, here: f32, length: Option<f32>, place: Option<(f32, f32)>) -> Result<((f32, f32), String), String> {
    let clock = |key: &str| seek_of(args.get(key)?).and_then(|seek| if let crate::sonora::Seek::To(secs) = seek { Some(secs as f32) } else { None });
    let (span, said) = match (place, clock("from"), clock("until")) {
        (Some((from, until)), ..) => (((from - 0.7).max(0.0), until), format!("The {}", str_arg(args, &["part"]).unwrap_or("part"))),
        (_, Some(from), Some(until)) => ((from, until), "That part".to_string()),
        (_, Some(from), None) => ((from, here), "That part".to_string()),
        _ => {
            let secs = args["seconds"].as_f64().unwrap_or(15.0).clamp(3.0, 600.0) as f32;
            (((here - secs).max(0.0), here), format!("The last {}", crate::reminders::spoken_duration(secs as i64)))
        }
    };
    let until = length.map_or(span.1, |length| span.1.min(length - 0.5));
    if until - span.0 < 2.0 {
        return Err("There is too little between the two, Sir.".into());
    }
    Ok(((span.0, until), format!("{said}, over and over, Sir.")))
}

/// Plays a part over and over, until he ends it, jumps elsewhere or another song comes.
async fn loop_part(args: &Value) -> Result<String, String> {
    use std::sync::atomic::Ordering::{AcqRel, Acquire};
    let now = now_playing().await.filter(|now| now.playing).ok_or("Nothing is playing right now, Sir.")?;
    let place = match str_arg(args, &["part"]) {
        Some("chorus") => Some(place_of("this_chorus").await?),
        Some("solo") => Some(place_of("solo").await?),
        _ => None,
    };
    let ((from, until), said) = span_to_loop(args, now.here(), now.length, place)?;
    sonora_up().await.ok_or(NO_SONORA)?;
    let back = move || pipe(crate::sonora::seek(crate::sonora::Seek::To(from as u64)), crate::sonora::QUICK);
    if !(from..until - 1.0).contains(&now.here()) {
        back().await.map_err(|e| self::said(&e))?;
    }
    static ORDERS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let order = ORDERS.fetch_add(1, AcqRel) + 1;
    LOOP.store(order, std::sync::atomic::Ordering::Release);
    crate::undo::keep(crate::undo::Step { done: "it plays on", interface: None, made: None, windows: Vec::new(), widgets: Vec::new(), calls: vec![("control_music", json!({ "action": "set_repeat", "state": "off" }))] });
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(900)).await;
        while LOOP.load(Acquire) == order {
            let Some(at) = now_playing().await.filter(|playing| playing.title == now.title) else { break };
            let here = at.here();
            // (He jumped elsewhere himself.)
            if here < from - 3.0 || here > until + 4.0 {
                break;
            }
            let wait = if !at.playing {
                2.0
            } else if here < until - 0.15 {
                (until - here).clamp(0.05, 2.0)
            } else if LOOP.load(Acquire) == order && back().await.is_ok() {
                0.7
            } else {
                break;
            };
            tokio::time::sleep(Duration::from_secs_f32(wait)).await;
        }
        let _ = LOOP.compare_exchange(order, 0, AcqRel, Acquire);
    });
    Ok(said)
}

/// A place in the track: seconds (90, "90", "1:30"), a step ("+30", "-10") or a share ("50%").
fn seek_of(position: &Value) -> Option<crate::sonora::Seek> {
    use crate::sonora::Seek;
    if let Some(seconds) = position.as_u64() {
        return Some(Seek::To(seconds));
    }
    let p = position.as_str()?.trim();
    if let Some(share) = p.strip_suffix('%') {
        return share.trim().parse::<u8>().ok().map(Seek::Percent);
    }
    if p.starts_with(['+', '-']) {
        return p.parse::<i64>().ok().map(Seek::By);
    }
    if matches!(p, "start" | "beginning" | "the start" | "the beginning" | "anfang") {
        return Some(Seek::To(0));
    }
    match p.split_once(':') {
        Some((m, s)) => Some(Seek::To(m.trim().parse::<u64>().ok()? * 60 + s.trim().parse::<u64>().ok()?)),
        None => p.parse::<u64>().ok().map(Seek::To),
    }
}

/// Waits up to `polls` × 350 ms for Sonora's media session to report `item`.
async fn sonora_confirms(item: &LibraryItem, members: &[LibraryItem], before: Option<&NowPlaying>, polls: usize) -> Option<NowPlaying> {
    for _ in 0..polls {
        tokio::time::sleep(Duration::from_millis(350)).await;
        if let Some(now) = session_of("sonora").await.filter(|now| playback_matches(item, members, before, now)) {
            return Some(now);
        }
    }
    None
}

fn sonora_played(item: &LibraryItem, how: &str, now: &NowPlaying) -> String {
    format!("Requested {} '{}' on Sonora{how}. Now playing: {}.", item.kind.label(), item.name, now.describe())
}

/// Plays `item` in Sonora and verifies it through Sonora's media session. A specific song is
/// tried three ways, each verified before the next:
/// 1. the exact file path or track link through Sonora's single-instance hand-off;
/// 2. its album (which Sonora starts playing), skipped forward to the song's track number;
/// 3. Sonora's own search: focus its window, open the search, type title and artist, start the
///    first result.
async fn play_sonora(item: &LibraryItem, members: &[LibraryItem]) -> Result<String, String> {
    // Sonora's remote control first: at once, with no window touched and nothing typed. (What
    // follows is for a Sonora too old to have one.)
    let song = matches!(item.kind, ItemKind::Track | ItemKind::LocalFile);
    let list = matches!(item.kind, ItemKind::Playlist | ItemKind::Album).then_some(item);
    if let Some(done) = play_on_sonora(&sonora_items(item, members), &format!("the {} '{}'", item.kind.label(), item.name), song.then_some(item.name.as_str()), list).await {
        return done;
    }
    let before = session_of("sonora").await;
    let arguments = if item.kind == ItemKind::LocalPlaylist && !members.is_empty() {
        members.iter().filter(|i| i.kind == ItemKind::LocalFile).take(1000).map(|i| i.uri.clone()).collect()
    } else { vec![item.uri.clone()] };
    launch_sonora(arguments).await?;
    let song = matches!(item.kind, ItemKind::Track);
    if !song {
        for attempt in 0..24 {
            tokio::time::sleep(Duration::from_millis(400)).await;
            if let Some(now) = session_of("sonora").await.filter(|now| playback_matches(item, members, before.as_ref(), now)) {
                return Ok(sonora_played(item, "", &now));
            }
            // The link opened the list's page: its own Play button starts it (`sonora::press_play`).
            if attempt == 7 && !matches!(item.kind, ItemKind::LocalFile | ItemKind::LocalPlaylist) {
                let name = item.name.clone();
                tokio::task::spawn_blocking(move || crate::sonora::press_play(&name)).await.map_err(|e| e.to_string())??;
            }
        }
        return Err(format!("Sonora opened '{}' but did not report matching playback. Sign in to its music provider or select the matching result in Sonora.", item.name));
    }
    // 1. The track link itself.
    if let Some(now) = sonora_confirms(item, members, before.as_ref(), 7).await {
        return Ok(sonora_played(item, "", &now));
    }
    // 2. Its album, skipped to its number (Sonora plays albums handed to it).
    if let Some((album, 1, number @ 1..=30)) = album_position(&item.uri) {
        info!("[MUSIC] '{}' via its album, track {number}", item.name);
        let previous = session_of("sonora").await;
        launch_sonora(vec![album]).await?;
        let album_started = async {
            for _ in 0..20 {
                tokio::time::sleep(Duration::from_millis(350)).await;
                if let Some(now) = session_of("sonora").await.filter(|n| n.playing && previous.as_ref().is_none_or(|p| p.title != n.title || !p.playing)) {
                    return Some(now);
                }
            }
            None
        };
        if let Some(now) = album_started.await {
            if playback_matches(item, members, None, &now) {
                return Ok(sonora_played(item, " (from its album)", &now));
            }
            for _ in 1..number {
                let _ = control_session(Some("sonora".into()), SessionOp::Next).await;
                tokio::time::sleep(Duration::from_millis(450)).await;
            }
            if let Some(now) = sonora_confirms(item, members, None, 8).await {
                return Ok(sonora_played(item, " (from its album)", &now));
            }
        }
    }
    // 3. Sonora's search, typed into its own window.
    let query = if item.artist.is_empty() { item.name.clone() } else { format!("{} {}", item.name, item.artist.split(',').next().unwrap_or("").trim()) };
    for downs in [1, 0] {
        activate_player_selection("sonora", Some(&query), downs).await?;
        if let Some(now) = sonora_confirms(item, members, None, 10).await {
            return Ok(sonora_played(item, " (through its search)", &now));
        }
    }
    Err(format!("Sonora opened '{}' but did not report matching playback. Sign in to its music provider or select the matching result in Sonora.", item.name))
}

/// A song of a playlist on Sonora as a click on its row there plays it: the playlist is what
/// plays, from that song on, and nothing else follows (Sir, 2026-12-06: "it should work how it
/// does when i manually switch over to that playlist and click that song in there"; "i dont
/// want the playlist in the queue"). Where that cannot be done, the song alone, and Sir is told
/// (Sir, 2026-12-07: "Play only the song").
async fn play_sonora_in_playlist(track: &LibraryItem, list: &LibraryItem) -> Result<String, String> {
    let what = format!("'{}'", track.name);
    if let Some(fresh) = sonora_up().await {
        match click_in_list(track, list, fresh).await {
            Ok(now) => return Ok(format!("Playing {what} in your playlist '{}' on Sonora, the playlist going on after it. Now playing: {now}.", list.name)),
            Err(why) => warn!("[MUSIC] {what} in '{}' could not start as a click in it ({why}): the song alone", list.name),
        }
    }
    if let Some(done) = play_on_sonora(&sonora_items(track, &[]), &what, Some(&track.name), None).await {
        return done.map(|said| format!("{said} Your playlist '{}' did not start, so only the song plays.", list.name));
    }
    let before = session_of("sonora").await;
    launch_sonora(vec![track.uri.clone()]).await?;
    if let Some(now) = sonora_confirms(track, &[], before.as_ref(), 8).await {
        return Ok(sonora_played(track, "", &now));
    }
    Err(format!("Sonora didn't confirm '{}' from '{}', Sir. I did not fall back to its search, as you asked.", track.name, list.name))
}

/// Sonora's remote control has no "play this list from that row", so the playlist is started and
/// Sonora skips to the song in it, muted, so nothing of the list's first song is heard (Sir,
/// 2026-12-07: "He plays the playlist i want him to play. Than he puts the song i want him to
/// play on ... so fast that i dont even notice that he started the platylist first"). Its
/// page's Play makes the list the queue's collection (Sonora 0.52 `start`); what its remote
/// control plays only goes before what played, the list played before staying that collection,
/// which shuffle then mixed in. So a list is never handed to the remote control (Sir,
/// 2026-12-07: "JAI should never put a plylist in the queue"). Repeat is off while Sonora
/// skips; shuffle off and on again shuffles the whole list around the song, as a click with
/// shuffle on does (Sir, 2026-12-07: "Whole playlist shuffled"). Sir's switches are put back
/// whatever happened. What plays then, said; Err where the list did not start or an order
/// failed.
async fn click_in_list(track: &LibraryItem, list: &LibraryItem, fresh: bool) -> Result<String, String> {
    use crate::sonora::{playback, switch, QUICK};
    let ask = |body: Value| async move { pipe(body, QUICK).await.map_err(|e| said(&e)) };
    let took = std::time::Instant::now();
    let current = ask(playback("current-track")).await?["current"].clone();
    let muted = ask(switch("mute", None)).await?["muted"] == true;
    let shuffled = current["shuffle"] == true;
    let repeat = current["repeat"].as_str().unwrap_or("off").to_string();
    if !muted { ask(switch("mute", Some("on"))).await?; }
    if repeat != "off" { ask(switch("repeat", Some("off"))).await.ok(); }
    let started = match start_list(list, fresh).await {
        Some(_) => {
            let at = start_list_at(track, &ask).await;
            if shuffled {
                for on in ["off", "on"] { ask(switch("shuffle", Some(on))).await.ok(); }
            }
            at
        }
        None => Err("its page did not start the playlist".into()),
    };
    if repeat != "off" { ask(switch("repeat", Some(&repeat))).await.ok(); }
    if !muted { ask(switch("mute", Some("off"))).await.ok(); }
    info!("[MUSIC] '{}' in '{}' on Sonora: {} ms", track.name, list.name, took.elapsed().as_millis());
    started
}

/// Sonora skips to the song in the list that plays: forward, or back where the list played
/// already; a run of skips loads only the last (`SKIP_DEBOUNCE`).
async fn start_list_at<F, A>(track: &LibraryItem, ask: &F) -> Result<String, String>
where F: Fn(Value) -> A, A: std::future::Future<Output = Result<Value, String>> {
    use crate::sonora::{playback, queue_snapshot};
    let is_it = |entry: &Value| is_song(track, entry);
    let pause = || tokio::time::sleep(Duration::from_millis(100));
    // (Its snapshot shows a hundred songs each way: a song further down a long playlist takes a
    // few rounds.)
    for round in 0..30 {
        let queue = ask(queue_snapshot()).await?["queue"].clone();
        if queue["current"].is_object() && is_it(&queue["current"]) {
            return sonora_now(Some(&track.name)).await.ok_or_else(|| "Sonora does not play it".to_string());
        }
        let Some((order, times)) = skips_to(&queue, is_it) else {
            // (The rows may land a moment after the list.)
            if round < 8 { pause().await; continue; }
            return Err("the song is not among the playlist's".into());
        };
        for _ in 0..times { ask(playback(order)).await?; }
    }
    Err("the song lies too far down the playlist".into())
}

/// Whether a queue entry (or `current-track`'s `current`) is the song `track`: by its id, else
/// by its very title. (`name_score` takes a title that only sounds alike: live on 2026-12-07 the
/// playlist's first song was taken for the one asked for.)
fn is_song(track: &LibraryItem, entry: &Value) -> bool {
    let theirs = &entry["track"];
    theirs["id"].as_str().is_some_and(|id| same_id(&track.uri, id)) || compact(theirs["title"].as_str().unwrap_or("")) == compact(&track.name)
}

/// The skips (Sonora's `next` or `previous`, and how many) that bring the song `is_it` knows to
/// the front of a queue snapshot. None: the snapshot does not show it.
fn skips_to(queue: &Value, is_it: impl Fn(&Value) -> bool) -> Option<(&'static str, usize)> {
    let side = |name: &str| queue[name].as_array().cloned().unwrap_or_default();
    let (upcoming, previous) = (side("upcoming"), side("previous"));
    match (upcoming.iter().position(&is_it), previous.iter().rposition(&is_it)) {
        (Some(at), _) => Some(("next", at + 1)),
        // (Its first press starts the song that plays over: Sonora's three seconds.)
        (None, Some(at)) => Some(("previous", previous.len() - at + 1)),
        // (A hundred songs each way at most: further down, the next round sees it.)
        (None, _) if queue["truncated"] == true && upcoming.len() >= 100 => Some(("next", upcoming.len())),
        _ => None,
    }
}

fn playback_matches(item: &LibraryItem, members: &[LibraryItem], before: Option<&NowPlaying>, now: &NowPlaying) -> bool {
    if !now.playing || now.title.is_empty() { return false; }
    match item.kind {
        ItemKind::Track | ItemKind::LocalFile => name_score(&item.name, &now.title) >= 0.85
            && (item.artist.is_empty() || now.artist.is_empty() || name_score(&item.artist, &now.artist) >= 0.8),
        ItemKind::Album => name_score(&item.name, &now.album) >= 0.85,
        ItemKind::Artist => name_score(&item.name, &now.artist) >= 0.85,
        _ if !members.is_empty() => members.iter().any(|i| name_score(&i.name, &now.title) >= 0.85),
        _ => before.is_some_and(|previous| previous.title != now.title),
    }
}

/// The styles he asks for by a mood: what he may say, what his player is asked for, and what a
/// playlist of his is called by then.
const MOODS: &[(&[&str], &str, &[&str])] = &[
    (
        &["calm", "calmer", "relaxing", "relaxed", "chill", "chilled", "chilling", "quiet", "quieter", "soft", "softer", "slow", "slower", "mellow", "peaceful", "soothing", "gentle", "ruhiges", "ruhige", "ruhigeres", "entspanntes", "entspannte", "entspannende", "entspannendes", "langsames", "relax", "relaxation", "unwind", "meditate", "meditation", "dinner", "cooking", "bath", "entspannen", "kochen", "abendessen"],
        "chill",
        &["calm", "chill", "relax", "quiet", "sleep", "soft", "slow", "acoustic", "ballad", "ruhig", "entspann"],
    ),
    (&["sad", "sadder", "melancholic", "trauriges", "traurige"], "sad", &["sad", "melanch", "traurig"]),
    (&["happy", "happier", "cheerful", "upbeat", "uplifting", "fröhliches", "fröhliche"], "happy", &["happy", "upbeat", "cheer", "laune", "fröhlich"]),
    (&["energetic", "fast", "faster", "aggressive", "workout", "gym", "training", "exercise", "exercising", "running", "jogging", "sport", "sports", "trainieren", "joggen", "schnelles", "schnelleres"], "workout", &["workout", "gym", "training", "energy", "power", "fast"]),
    (&["sleep", "sleeping", "asleep", "bedtime", "nap", "schlafen", "einschlafen"], "sleep", &["sleep", "schlaf", "lullab", "calm", "chill", "ambient", "relax", "quiet", "ruhig"]),
    (
        &["focus", "study", "studying", "concentration", "concentrate", "concentrating", "homework", "work", "working", "reading", "learning", "coding", "lernen", "arbeiten", "hausaufgaben", "konzentrieren", "lesen"],
        "focus",
        &["focus", "study", "concentrat", "lofi", "lo fi", "learn", "lern", "instrumental", "fokus", "konzentr"],
    ),
    (&["heavy", "heavier", "hard", "harder", "hartes", "härteres", "heftiges"], "heavy metal", &["heavy", "metal", "hard"]),
    (&["party", "dance", "dancing", "tanzen", "feiern", "hits", "popular", "famous", "everybody knows", "everyone knows", "we all know", "everybody can sing along to", "everyone can sing along to", "we can sing along to", "we can all sing along to", "to sing along to"], "party", &["party", "dance"]),
    (&["romantic", "love", "romantisches", "romantische"], "romantic", &["love", "romantic"]),
    (&["epic", "cinematic", "episches"], "epic", &["epic", "cinematic", "soundtrack"]),
    (&["christmas", "christmassy", "xmas", "weihnachts", "weihnachtliches"], "christmas", &["christmas", "xmas", "weihnacht"]),
];
/// The styles that are called what they are.
const GENRES: &[&str] = &[
    "jazz", "classical", "rock", "hard rock", "classic rock", "metal", "heavy metal", "thrash metal", "power metal", "death metal", "punk", "pop", "hip hop", "rap", "techno", "house", "electronic", "edm", "dubstep",
    "drum and bass", "country", "blues", "folk", "reggae", "soul", "funk", "disco", "lofi", "ambient", "instrumental", "acoustic", "piano", "guitar", "latin", "salsa", "swing", "gaming", "60s", "70s", "80s", "90s", "2000s",
    "indie", "indie rock", "indie pop", "alternative", "alternative rock", "punk rock", "progressive rock", "progressive metal", "glam metal", "glam rock", "speed metal", "black metal", "folk metal", "nu metal", "symphonic metal",
    "metalcore", "hardcore", "hardstyle", "grunge", "new wave", "synthwave", "synthpop", "k-pop", "kpop", "r&b", "rnb", "gospel", "christian", "opera", "trap", "drill", "trance", "deep house", "phonk", "smooth jazz", "bossa nova",
    "bluegrass", "schlager", "tango", "samba", "flamenco", "afrobeats",
];

/// Whether these words name a genre and nothing else.
pub(crate) fn is_genre(said: &str) -> bool {
    GENRES.contains(&said) || decade(said).is_some()
}

/// The years a list is of: "the eighties", "80er", "den Achtzigern".
pub(crate) fn decade(said: &str) -> Option<&'static str> {
    const YEARS: [(&str, &str, &str, &str); 5] =
        [("60s", "60", "sixties", "sechziger"), ("70s", "70", "seventies", "siebziger"), ("80s", "80", "eighties", "achtziger"), ("90s", "90", "nineties", "neunziger"), ("2000s", "2000", "two thousands", "zweitausender")];
    let said = ["the ", "den ", "der ", "die "].iter().find_map(|word| said.strip_prefix(word)).unwrap_or(said);
    let said = said.strip_prefix("19").filter(|years| years.starts_with(|c: char| c.is_ascii_digit())).unwrap_or(said);
    let word = said.strip_suffix('n').unwrap_or(said);
    YEARS.iter().find(|(years, figure, english, german)| said == *years || said == *english || word == *german || word.strip_suffix("er") == Some(*figure)).map(|years| years.0)
}

/// The style a word of his means: "relaxing" is "chill", "jazz" is "jazz". None: no style.
pub(crate) fn style_of(said: &str) -> Option<&'static str> {
    let said = said.trim().to_lowercase().replace("lo-fi", "lofi").replace("lo fi", "lofi").replace("hip-hop", "hip hop");
    let genre = decade(&said).or_else(|| GENRES.iter().find(|genre| **genre == said || said == format!("{genre}s")).copied());
    genre.or_else(|| MOODS.iter().find(|(words, style, _)| words.contains(&said.as_str()) || *style == said).map(|(_, style, _)| *style))
}

/// The mood a word means, never a genre ("a house party" is a party).
pub(crate) fn mood_of(said: &str) -> Option<&'static str> {
    MOODS.iter().find(|(words, ..)| words.contains(&said)).map(|(_, style, _)| *style)
}

/// A playlist of his that is called by a style: "Chill evening" for "chill".
fn playlist_of_style(items: &[LibraryItem], style: &str) -> Option<String> {
    let called: &[&str] = MOODS.iter().find(|(_, name, _)| *name == style).map_or(std::slice::from_ref(&style), |(_, _, called)| called);
    let lists = || items.iter().filter(|item| matches!(item.kind, ItemKind::Playlist | ItemKind::LocalPlaylist));
    // (A short word is a word of its own: "pop" is not "Popcorn"; a long one may go on: "Entspannung".)
    let holds = |name: &str, word: &str| {
        let name = format!(" {} ", crate::ear::words(name).join(" "));
        name.contains(&format!(" {word} ")) || name.contains(&format!(" {word}s ")) || (word.len() >= 5 && name.contains(&format!(" {word}")))
    };
    called.iter().find_map(|word| lists().find(|list| holds(&list.name, word))).map(|list| list.name.clone())
}

async fn search_and_play(query: &str, expected_title: &str, kind: &'static str, player: &str) -> Result<String, String> {
    // Sonora's own search through its remote control: its best hit of that kind plays.
    if player == "sonora" {
        // A playlist or album found is started as that list, like one of the library.
        let hit = match kind {
            "playlist" | "album" => pipe(crate::sonora::search(query, kind, 1), crate::sonora::FETCH).await.ok().and_then(|found| found_list(&found, kind)),
            _ => None,
        };
        let items = match &hit {
            Some(list) => vec![crate::sonora::Item::Link(list.uri.clone())],
            None => vec![crate::sonora::Item::Search { text: query.to_string(), kind }],
        };
        if let Some(done) = play_on_sonora(&items, &format!("'{expected_title}'"), (kind == "song").then_some(expected_title), hit.as_ref()).await {
            return done;
        }
    }
    // (A list, an album or an artist is confirmed by another song than the one that played before.)
    let before = session_of(player).await.filter(|s| s.playing).map(|s| s.title);
    let before = &before;
    let confirmed = move || async move {
        for _ in 0..12 {
            tokio::time::sleep(Duration::from_millis(400)).await;
            let right = |s: &NowPlaying| if kind == "song" { name_score(expected_title, &s.title) >= 0.85 } else { before.as_ref() != Some(&s.title) };
            if let Some(now) = session_of(player).await.filter(|s| s.playing && right(s)) {
                return Some(now);
            }
        }
        None
    };
    if player == "sonora" {
        launch_sonora(Vec::new()).await?;
        // The first result row, then (some result lists need it) Enter on the search itself.
        for downs in [1, 0] {
            activate_player_selection("sonora", Some(query), downs).await?;
            if let Some(now) = confirmed().await {
                return Ok(format!("Playing '{}' on {} — {}.", now.title, player_name(player), now.describe()));
            }
        }
    } else {
        ensure_spotify_ready().await?;
        open_uri(&format!("spotify:search:{}", urlencoding::encode(query))).await?;
        tokio::time::sleep(Duration::from_millis(1200)).await;
        activate_player_selection("spotify", None, 0).await?;
        if let Some(now) = confirmed().await {
            return Ok(format!("Playing '{}' on {} — {}.", now.title, player_name(player), now.describe()));
        }
    }
    Err(format!("I searched {} for '{query}', but matching playback was not confirmed. The player may need sign-in or a selection from the search results.", player_name(player)))
}

/// Focuses the player's window and starts a selection there. With `search`: Sonora's global
/// search (Ctrl+Shift+F), the query typed as Unicode, then the first result (`downs` 1: Down +
/// Enter) or the search's own default action (0: Enter, then Down + Enter). Without, on Sonora:
/// row `downs` of the page in view (Escape twice leaves a search or a selection, then Down
/// `downs` times, Enter). Every key is sent only while the player is still the foreground
/// window; the window in front before gets the focus back.
#[cfg(windows)]
async fn activate_player_selection(player: &str, search: Option<&str>, downs: usize) -> Result<(), String> {
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    if crate::platform::hands_off() {
        return Err(HANDS_OFF.into());
    }
    let player = player.to_string();
    let search = search.map(str::to_string);
    let deadline = std::time::Instant::now() + Duration::from_secs(12);
    let hwnd = loop {
        let name = player.clone();
        let window = crate::win32::call(move || crate::win32::app_windows().into_iter().find(|w| w.process.eq_ignore_ascii_case(&name) && !w.title.trim().is_empty())).await?;
        if let Some(window) = window { break window.hwnd; }
        if std::time::Instant::now() >= deadline { return Err(format!("{} has no controllable window.", player_name(&player))); }
        tokio::time::sleep(Duration::from_millis(300)).await;
    };
    crate::win32::call(move || -> Result<(), String> {
        // SAFETY: a plain query of the foreground window.
        let before = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() }.0;
        crate::win32::focus(hwnd);
        std::thread::sleep(Duration::from_millis(200));
        let focused = || if crate::win32::is_foreground(hwnd) { Ok(()) } else { Err("Music automation stopped because another window took focus.".to_string()) };
        focused()?;
        if let Some(query) = search {
            // Sonora upstream input::bindings: Ctrl+Shift+F opens global search; Down selects
            // the first result and Enter activates it. Unicode input preserves the clipboard.
            crate::win32::send_chord(&[VK_CONTROL, VK_SHIFT], VK_F)?;
            std::thread::sleep(Duration::from_millis(200));
            focused()?;
            crate::win32::send_chord(&[VK_CONTROL], VK_A)?;
            for unit in query.encode_utf16().take(240) {
                focused()?;
                let inputs = [KEYEVENTF_UNICODE, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP].map(|flags| INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0), wScan: unit, dwFlags: flags, ..Default::default() } },
                });
                // SAFETY: initialized keyboard INPUT records remain valid for this call.
                if unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) } != inputs.len() as u32 { return Err("Windows blocked music search input.".into()); }
            }
            std::thread::sleep(Duration::from_millis(1500));
            focused()?;
            if downs == 0 {
                crate::win32::send_chord(&[], VK_RETURN)?;
                std::thread::sleep(Duration::from_millis(900));
                focused()?;
            }
            crate::win32::send_chord(&[], VK_DOWN)?;
        }
        focused()?;
        crate::win32::send_chord(&[], VK_RETURN)?;
        if before != 0 && before != hwnd {
            std::thread::sleep(Duration::from_millis(300));
            crate::win32::focus(before);
        }
        Ok(())
    }).await?
}

#[cfg(not(windows))]
async fn activate_player_selection(player: &str, search: Option<&str>, downs: usize) -> Result<(), String> {
    if crate::platform::hands_off() {
        return Err(HANDS_OFF.into());
    }
    if !crate::plasma::available() {
        return Err(format!("Picking a result in {} needs Windows or KDE Plasma; select the requested music in the player.", player_name(player)));
    }
    let target = crate::winctl::WindowTarget::Named(player.to_string());
    let deadline = std::time::Instant::now() + Duration::from_secs(12);
    let window = loop {
        let t = target.clone();
        let found = crate::kde::blocking(move || crate::winctl::kde_windows(&t).ok().and_then(|w| w.into_iter().find(|w| !w.title.trim().is_empty()))).await?;
        if let Some(window) = found { break window; }
        if std::time::Instant::now() >= deadline { return Err(format!("{} has no controllable window.", player_name(player))); }
        tokio::time::sleep(Duration::from_millis(300)).await;
    };
    let before = crate::kde::blocking(crate::plasma::active).await?;
    let w = window.clone();
    crate::kde::blocking(move || crate::winctl::to_front(&w)).await??;
    // The same keys as on Windows, each sent only while the player still has the focus.
    let press = |keys: &'static str, wait: u64| {
        let uuid = window.uuid.clone();
        crate::kde::blocking(move || -> Result<(), String> {
            if !crate::plasma::active().is_some_and(|a| a.uuid == uuid) { return Err("Music automation stopped because another window took focus.".into()); }
            crate::plasma::press(keys)?;
            std::thread::sleep(Duration::from_millis(wait));
            Ok(())
        })
    };
    if let Some(query) = search {
        press("Ctrl+Shift+F", 200).await??;
        press("Ctrl+A", 0).await??;
        crate::kit_typing::type_out(query.chars().take(240).collect()).await?;
        tokio::time::sleep(Duration::from_millis(1500)).await;
        if downs == 0 { press("Enter", 900).await??; }
        press("Down", 0).await??;
    }
    press("Enter", 300).await??;
    if let Some(b) = before.filter(|b| b.uuid != window.uuid) {
        let _ = crate::kde::blocking(move || crate::plasma::set_state(&b.uuid, crate::plasma::state::ACTIVE, true)).await;
    }
    Ok(())
}

/// Spotify running with its main window up ("Spotify Premium" / "Spotify Free" or a song):
/// launched from its executable and waited for when it is not, since a link handed over while it
/// is still starting makes it quit.
#[cfg(windows)]
async fn ensure_spotify_ready() -> Result<(), String> {
    let ready = || crate::win32::call(|| crate::win32::app_windows().into_iter().any(|w| w.process == "spotify" && !w.title.trim().is_empty()));
    if ready().await? {
        return Ok(());
    }
    info!("[MUSIC] Starting Spotify");
    crate::apps::open("spotify", &[]).await.map_err(|e| format!("Spotify could not be started ({e}). Is the Spotify app installed?"))?;
    let deadline = std::time::Instant::now() + Duration::from_secs(40);
    while std::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(700)).await;
        if ready().await? {
            // Its player is not ready the moment the window is.
            tokio::time::sleep(Duration::from_secs(3)).await;
            return Ok(());
        }
    }
    Err("Spotify did not finish starting in time.".into())
}

/// Spotify's MPRIS name on the bus: it is up when it answers there. Started as `spotify` or as
/// the flatpak, then waited for (a link handed over during its start makes it quit).
#[cfg(not(windows))]
async fn ensure_spotify_ready() -> Result<(), String> {
    async fn up() -> Result<bool, String> {
        tokio::task::spawn_blocking(|| !crate::media::mpris::named(&crate::media::mpris::names().unwrap_or_default(), "spotify").is_empty()).await.map_err(|e| e.to_string())
    }
    if crate::platform::hands_off() || up().await? {
        return Ok(());
    }
    info!("[MUSIC] Starting Spotify");
    let launched = if crate::apps::which("spotify").is_some() {
        crate::apps::spawn_detached("spotify", &[])
    } else if crate::apps::which("flatpak").is_some() {
        crate::apps::spawn_detached("flatpak", &["run".into(), "com.spotify.Client".into()])
    } else {
        Err("neither `spotify` nor flatpak is installed".into())
    };
    launched.map_err(|e| format!("Spotify could not be started ({e}). Install it with: yay -S spotify, or flatpak install flathub com.spotify.Client"))?;
    let deadline = std::time::Instant::now() + Duration::from_secs(40);
    while std::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(700)).await;
        if up().await? {
            tokio::time::sleep(Duration::from_secs(3)).await;
            return Ok(());
        }
    }
    Err("Spotify did not finish starting in time.".into())
}

/// `spotify:playlist:…` from a URI or an open.spotify.com link.
pub(crate) fn spotify_uri(s: &str) -> Option<String> {
    let s = s.trim();
    if s.starts_with("spotify:") {
        return Some(s.to_string());
    }
    let rest = s.split("open.spotify.com/").nth(1)?;
    let mut parts = rest.split(['/', '?']).filter(|p| !p.is_empty() && !p.starts_with("intl-"));
    let kind = parts.next()?;
    let id = parts.next()?;
    matches!(kind, "playlist" | "track" | "album" | "artist").then(|| format!("spotify:{kind}:{id}"))
}

/// Local playlists (.m3u/.m3u8) or audio files from the file index.
async fn find_local(name: &str, song: bool) -> Option<LibraryItem> {
    if name.trim().len() < 2 {
        return None;
    }
    let name = name.to_string();
    tokio::task::spawn_blocking(move || {
        let exts: &[&str] = if song { &["mp3", "flac", "wav", "m4a", "ogg", "opus", "m3u", "m3u8"] } else { &["m3u", "m3u8", "pls", "mp3", "flac", "wav", "m4a"] };
        for ext in exts {
            let hits = crate::file_ops::find(&name, Some(ext), None, 3);
            if let Some(hit) = hits.into_iter().find(|h| !h.is_dir && name_score(&name, &h.path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()) >= 0.8) {
                let kind = if matches!(*ext, "m3u" | "m3u8" | "pls") { ItemKind::LocalPlaylist } else { ItemKind::LocalFile };
                let stem = hit.path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                return Some(LibraryItem { kind, name: stem, uri: hit.path.display().to_string(), artist: String::new(), source: "local files" });
            }
        }
        None
    })
    .await
    .ok()
    .flatten()
}

/// What a test gets instead of touching Sir's players.
const HANDS_OFF: &str = "left alone: a test never touches Sir's players";

#[cfg(windows)]
async fn open_uri(uri: &str) -> Result<(), String> {
    if crate::platform::hands_off() {
        return Err(HANDS_OFF.into());
    }
    let uri = uri.to_string();
    crate::win32::call(move || crate::win32::shell_execute(&uri, None, None)).await?.map_err(|e| format!("The music link could not be opened ({e})."))
}

#[cfg(not(windows))]
async fn open_uri(uri: &str) -> Result<(), String> {
    if crate::platform::hands_off() {
        return Err(HANDS_OFF.into());
    }
    let uri = uri.to_string();
    tokio::task::spawn_blocking(move || {
        // A running Spotify takes its own links over MPRIS; any other handler through xdg-open.
        let mpris = crate::media::mpris::names().unwrap_or_default();
        if let Some(player) = uri.starts_with("spotify:").then(|| crate::media::mpris::named(&mpris, "spotify").into_iter().next()).flatten() {
            return crate::media::mpris::open_uri(&player, &uri);
        }
        std::process::Command::new("xdg-open").arg(&uri).spawn().map(|_| ()).map_err(|e| format!("xdg-open: {e} (install it with: sudo pacman -S xdg-utils)"))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Spotify opened the page but is not playing it: focus it and press Enter on the page. (Never
/// Space or the play key: those resume whatever Spotify held before, not what Sir asked for.)
#[cfg(windows)]
async fn nudge_spotify_play(_playlist: bool) {
    if crate::platform::hands_off() {
        return;
    }
    let _ = crate::win32::call(move || {
        let Some(w) = crate::win32::app_windows().into_iter().find(|w| w.process == "spotify" && !w.title.trim().is_empty()) else { return };
        crate::win32::focus(w.hwnd);
        std::thread::sleep(Duration::from_millis(250));
        if crate::win32::is_foreground(w.hwnd) {
            let _ = crate::win32::send_chord(&[], windows::Win32::UI::Input::KeyboardAndMouse::VK_RETURN);
        }
    })
    .await;
}

#[cfg(not(windows))]
async fn nudge_spotify_play(_playlist: bool) {}

// ------------------------------------------------------------------ stop everything ----

/// What "stop" stopped.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MediaStop {
    /// Players paused through their Windows media session (Sonora, Spotify, YouTube in a
    /// browser, VLC …).
    pub sessions: Vec<String>,
    /// Players that were making sound and got a direct pause command to their window.
    pub windows: Vec<String>,
}

impl MediaStop {
    pub fn describe(&self) -> String {
        let mut names: Vec<String> = Vec::new();
        for name in self.sessions.iter().chain(&self.windows) {
            if !names.iter().any(|n| n.eq_ignore_ascii_case(name)) {
                names.push(name.clone());
            }
        }
        match names.len() {
            0 => "Nothing else was playing; JAI is quiet.".into(),
            1 => format!("Stopped {}.", names[0]),
            _ => format!("Stopped {} and {}.", names[..names.len() - 1].join(", "), names[names.len() - 1]),
        }
    }
}

/// How long one stop result is shared: the dispatcher's instant stop and the brain's silent
/// command for the same "stop" arrive milliseconds apart; a new "stop" a second later acts again.
const STOP_BURST: Duration = Duration::from_millis(700);

/// The last stop (when it finished) and what it stopped.
static LAST_STOP: tokio::sync::Mutex<Option<(std::time::Instant, MediaStop)>> = tokio::sync::Mutex::const_new(None);

/// "Stop" / "pause": everything that is playing stops at once, silently.
/// 1. Every Windows media session that is playing gets an explicit Pause — never play/pause, so
///    a paused player is never started again: Sonora, Spotify, any browser video, VLC, Apple
///    Music … (one cached session manager, all sessions paused in parallel).
/// 2. Media players that are still making sound (Sonora, Spotify, browsers, players without a
///    media session) get `WM_APPCOMMAND` / `APPCOMMAND_MEDIA_PAUSE`, a pause-only command, on
///    their windows.
///
/// JAI's own voice is stopped by the dispatcher (`TtsController::stop`).
pub async fn stop_all_active_media() -> MediaStop {
    if crate::platform::hands_off() {
        info!("[MUSIC] Stop everything: Sir's players left alone (a test never pauses them)");
        return MediaStop::default();
    }
    // His own rain and noise, his beeps and a memo he plays end with everything else.
    crate::focus_sounds::stop();
    crate::tones::stop();
    crate::fireworks::stop();
    crate::voice_memos::stop_playback();
    let mut last = LAST_STOP.lock().await;
    if let Some((_, report)) = last.as_ref().filter(|(at, _)| at.elapsed() < STOP_BURST) {
        return report.clone();
    }
    let started = std::time::Instant::now();
    let report = stop_everything().await;
    crate::stop_activity::paused();
    info!("[MUSIC] Stop everything in {} ms: {}", started.elapsed().as_millis(), report.describe());
    *last = Some((std::time::Instant::now(), report.clone()));
    report
}

/// Processes whose sound "stop" should end: music and video players and browsers (never games,
/// voice chats or system sounds).
#[cfg(windows)]
fn is_media_player(process: &str) -> bool {
    let p = process.to_lowercase();
    let p = p.trim_end_matches(".exe");
    [
        "sonora", "spotify", "vlc", "wmplayer", "foobar2000", "aimp", "musicbee", "winamp", "itunes", "applemusic", "amazon music", "tidal", "deezer",
        "potplayermini64", "potplayermini", "potplayer", "mpc-hc64", "mpc-hc", "mpc-be64", "mpc-be", "mpv", "music.ui", "video.ui", "microsoft.media.player",
        "chrome", "msedge", "firefox", "brave", "opera", "vivaldi", "arc",
    ].contains(&p)
}

/// Sonora paused through its own remote control (the very pause of its button): true when it
/// was playing and took the pause. Its media session alone was not enough: on 2026-12-01 five
/// stops in a row were taken for "Stopped Sonora" while it played on. A second look a moment
/// later pauses it once more should it still play.
async fn pause_sonora() -> bool {
    let playing = |v: &Value| v["current"]["state"] == "playing";
    let Ok(now) = pipe(crate::sonora::playback("current-track"), crate::sonora::QUICK).await else { return false };
    if !playing(&now) || pipe(crate::sonora::playback("pause"), crate::sonora::QUICK).await.is_err() {
        return false;
    }
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(900)).await;
        if pipe(crate::sonora::playback("current-track"), crate::sonora::QUICK).await.is_ok_and(|v| playing(&v)) {
            warn!("[MUSIC] Sonora still played after the pause: paused once more");
            let _ = pipe(crate::sonora::playback("pause"), crate::sonora::QUICK).await;
        }
    });
    true
}

/// The players still making sound that get a pause on their windows: never JAI, never a player
/// already paused another way (its own remote control or its media session), and only media players.
#[cfg(windows)]
fn pause_by_window(audible: Vec<(String, u32)>, paused: &[String], own: u32) -> Vec<(String, u32)> {
    audible.into_iter().filter(|(name, pid)| *pid != own && is_media_player(name) && !paused.contains(&player_name(name))).collect()
}

#[cfg(windows)]
pub(crate) async fn stop_everything() -> MediaStop {
    const APPCOMMAND_MEDIA_PAUSE: u32 = 47;
    let (sonora, paused, audible) = tokio::join!(pause_sonora(), tokio::task::spawn_blocking(smtc::pause_all), crate::audio_mixer::audible_apps());
    let mut sessions: Vec<String> = paused.unwrap_or_default().iter().map(|app| player_name(app)).collect();
    if sonora {
        sessions.push("Sonora".into());
    }
    let targets = pause_by_window(audible, &sessions, std::process::id());
    let windows = if targets.is_empty() {
        Vec::new()
    } else {
        crate::win32::call(move || {
            targets.into_iter().filter(|(_, pid)| crate::win32::post_app_command(*pid, APPCOMMAND_MEDIA_PAUSE) > 0).map(|(name, _)| player_name(&name)).collect::<Vec<_>>()
        })
        .await
        .unwrap_or_default()
    };
    MediaStop { sessions, windows }
}

#[cfg(not(windows))]
pub(crate) async fn stop_everything() -> MediaStop {
    if crate::platform::hands_off() {
        return MediaStop::default();
    }
    let (sonora, sessions) = tokio::join!(
        pause_sonora(),
        tokio::task::spawn_blocking(|| {
            let names = crate::media::mpris::names().unwrap_or_default();
            names.iter().filter(|n| crate::media::mpris::info(n).is_some_and(|i| i.playing) && crate::media::mpris::control(n, "Pause").is_ok()).map(|n| player_name(crate::media::mpris::short(n))).collect::<Vec<_>>()
        })
    );
    let mut sessions = sessions.unwrap_or_default();
    if sonora && !sessions.iter().any(|s| s == "Sonora") {
        sessions.push("Sonora".into());
    }
    MediaStop { sessions, windows: Vec::new() }
}

// ----------------------------------------------------------------- the media session ----

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionOp {
    Play,
    Pause,
    Toggle,
    Next,
    Previous,
}

/// Pause / resume / skip on the player Sir means (or the active one), media keys as fallback.
/// What an error says where a player holds no song (or none is open).
pub(crate) const NOTHING_LOADED: &str = "has no controllable media session";

/// What he paused last ("pause" stops everything), where it still stands: "resume" means that, not Sonora beside it. Of
/// several the music player.
async fn stopped_last() -> Option<NowPlaying> {
    let stopped = LAST_STOP.lock().await.as_ref().map(|(_, stop)| stop.sessions.clone()).filter(|names| !names.is_empty())?;
    of_the_stopped(&stopped, sessions().await)
}

/// Among the players that are there now: one of those he stopped, and of several the music's own.
fn of_the_stopped(stopped: &[String], there: Vec<NowPlaying>) -> Option<NowPlaying> {
    let music = |s: &NowPlaying| ["sonora", "spotify"].iter().any(|app| s.app.to_lowercase().contains(app));
    there.into_iter().filter(|s| !s.playing && stopped.contains(&player_name(&s.app))).max_by_key(music)
}

/// On with what the player holds.
async fn go_on(player: &str) -> Result<String, String> {
    let told = session_control(SessionOp::Play, player).await?;
    let empty = || async { pipe(crate::sonora::playback("current-track"), crate::sonora::QUICK).await.is_ok_and(|v| v["current"].is_null()) };
    if player.contains("sonora") && !told.contains("laying") && empty().await {
        return Err(format!("{} {NOTHING_LOADED}.", player_name(player)));
    }
    Ok(told)
}

/// When he last went to another song.
static SKIPPED: Mutex<Option<std::time::Instant>> = Mutex::new(None);

async fn session_control(op: SessionOp, player: &str) -> Result<String, String> {
    // Sonora's own remote control: at once, whatever its media session says.
    if player.contains("sonora") {
        let (word, done) = match op {
            SessionOp::Play => ("play", "Resumed Sonora"),
            SessionOp::Pause => ("pause", "Paused Sonora"),
            SessionOp::Toggle => ("toggle", "Toggled Sonora's playback"),
            SessionOp::Next => ("next", "Skipped to the next track on Sonora"),
            SessionOp::Previous => ("previous", "Went back a track on Sonora"),
        };
        if pipe(crate::sonora::playback(word), crate::sonora::QUICK).await.is_ok() {
            let now = if matches!(op, SessionOp::Pause | SessionOp::Toggle) { None } else { sonora_now(None).await };
            return Ok(match now {
                Some(now) => format!("{done}. Now playing: {now}."),
                None => format!("{done}."),
            });
        }
    }
    let hint = match player {
        "local" => None,
        p if p.contains("spotify") => Some("spotify".to_string()),
        p if p.contains("sonora") => Some("sonora".to_string()),
        p => Some(p.to_string()),
    };
    match control_session(hint, op).await {
        Ok(Some(np)) => Ok(match op {
            SessionOp::Pause => format!("Paused {} on {}.", np.title, player_name(&np.app)),
            SessionOp::Play => format!("Resumed {} on {}.", np.title, player_name(&np.app)),
            SessionOp::Toggle => format!("Toggled playback of {} on {}.", np.title, player_name(&np.app)),
            SessionOp::Next => format!("Skipped to the next track on {}.", player_name(&np.app)),
            SessionOp::Previous => format!("Went back a track on {}.", player_name(&np.app)),
        }),
        Ok(None) => Err(format!("{} {NOTHING_LOADED}. Start a track in that player first.", player_name(player))),
        Err(error) => Err(format!("{} media control failed: {error}", player_name(player))),
    }
}

/// The cover of the song `title` as its player `app` hands it out: the picture's bytes.
pub async fn cover(app: &str, title: &str) -> Option<Vec<u8>> {
    let (app, title) = (app.to_string(), title.to_string());
    #[cfg(windows)]
    return tokio::task::spawn_blocking(move || smtc::cover(&app, &title)).await.ok().flatten();
    #[cfg(not(windows))]
    {
        use crate::media::mpris;
        let place = tokio::task::spawn_blocking(move || {
            mpris::names().ok()?.iter().filter(|n| mpris::short(n) == app).filter_map(|n| mpris::info(n))
                .find(|i| i.title == title).map(|i| i.cover).filter(|c| !c.is_empty())
        }).await.ok()??;
        if let Some(file) = place.strip_prefix("file://") {
            return tokio::fs::read(crate::websearch::percent_decode(&file.replace('+', "%2B"))).await.ok();
        }
        Some(crate::image_viewer::http().get(&place).send().await.ok()?.error_for_status().ok()?.bytes().await.ok()?.to_vec())
    }
}

/// The cover of what plays now.
pub async fn cover_now() -> Option<Vec<u8>> {
    let now = now_playing().await?;
    cover(&now.app, &now.title).await
}

/// What is playing now (the system's current media session).
pub async fn now_playing() -> Option<NowPlaying> {
    let now = sessions().await.into_iter().max_by_key(|s| (s.playing, s.app.to_lowercase().contains("spotify") || s.app.to_lowercase().contains("sonora")));
    crate::stop_activity::saw(now.as_ref().filter(|n| n.playing).map(|n| n.app.as_str()));
    now
}

/// Pauses the player that plays `what`, and no other.
pub(crate) async fn pause_one(what: &NowPlaying) -> bool {
    let app = what.app.to_lowercase();
    // (Sonora by its own remote control, as in `stop_everything`.)
    app.contains("sonora") && pause_sonora().await || control_session(Some(app), SessionOp::Pause).await.is_ok_and(|done| done.is_some_and(|s| !s.playing))
}

/// "I'm back" may resume only the same item we paused, never the default player.
pub(crate) async fn resume_unchanged(before: &NowPlaying) -> bool {
    let app = before.app.to_lowercase();
    if crate::platform::hands_off() || !crate::situations::same_pause(before, &sessions().await) {
        return false;
    }
    control_session(Some(app), SessionOp::Play).await.is_ok_and(|done| done.is_some_and(|s| s.playing && s.title == before.title))
}

/// Keep following the same music player when two report the song. Ask it first,
/// so a lyric clock tick normally needs just one player's timeline and no browser metadata.
pub(crate) async fn lyric_player(previous: String) -> Option<NowPlaying> {
    #[cfg(windows)]
    return tokio::task::spawn_blocking(move || smtc::lyric_player(previous)).await.ok().flatten();
    #[cfg(not(windows))]
    {
        use crate::media::mpris;
        tokio::task::spawn_blocking(move || {
            pick_lyrics(mpris::names().ok()?, &previous, |n| mpris::short(n), |n| mpris::info(&n).map(NowPlaying::from))
        }).await.ok().flatten()
    }
}

fn pick_lyrics<T>(mut sessions: Vec<T>, previous: &str, app: impl Fn(&T) -> &str, read: impl Fn(T) -> Option<NowPlaying>) -> Option<NowPlaying> {
    sessions.retain(|s| crate::music_lyrics::is_music_player(app(s)));
    sessions.sort_by_key(|s| {
        let name = app(s);
        let lower = name.to_ascii_lowercase();
        (name != previous, !lower.starts_with("sonora"), !lower.starts_with("spotify"))
    });
    let mut paused = None;
    for session in sessions.into_iter().filter_map(read).filter(|s| !s.title.trim().is_empty()) {
        if session.playing {
            return Some(session);
        }
        paused.get_or_insert(session);
    }
    paused
}

/// Whether music plays: what a music player plays where there is one, else anything (a tab).
pub async fn is_playing() -> bool {
    let all = sessions().await;
    let player = |s: &NowPlaying| crate::music_lyrics::is_music_player(&s.app);
    all.iter().any(|s| s.playing && (player(s) || !all.iter().any(player)))
}

/// How a switch of Sonora's stands ("shuffle", "repeat").
pub async fn switched(name: &str) -> Result<bool, String> {
    let now = pipe(crate::sonora::playback("current-track"), crate::sonora::QUICK).await.map_err(|_| "Sonora isn't running, Sir.")?;
    let value = &now["current"][name];
    Ok(value == true || value.as_str().is_some_and(|mode| mode != "off"))
}

/// What plays now: for a song the music player's, for a film whatever else plays; else the other.
pub(crate) async fn playing_now(song: bool) -> Option<NowPlaying> {
    let all: Vec<NowPlaying> = sessions().await.into_iter().filter(|s| s.playing && !s.title.trim().is_empty()).collect();
    all.iter().find(|s| crate::music_lyrics::is_music_player(&s.app) == song).or(all.first()).cloned()
}

/// The media session of one player.
pub(crate) async fn session_of(app: &str) -> Option<NowPlaying> {
    let app = app.to_lowercase();
    sessions().await.into_iter().find(|s| s.app.to_lowercase().contains(&app))
}

#[cfg(windows)]
pub(crate) use smtc::export_track;

/// The system media sessions, served by one thread that owns the session manager: asking
/// Windows for the manager costs tens of milliseconds, so it is done once and kept (and asked
/// again only if it stops answering).
#[cfg(windows)]
mod smtc {
    use super::{NowPlaying, SessionOp};
    use std::sync::{mpsc, OnceLock};
    use std::time::Duration;
    use windows::Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    };

    type Job = Box<dyn FnOnce(&mut Option<Manager>) + Send>;

    fn worker() -> Option<&'static mpsc::Sender<Job>> {
        static TX: OnceLock<Option<mpsc::Sender<Job>>> = OnceLock::new();
        TX.get_or_init(|| {
            let (tx, rx) = mpsc::channel::<Job>();
            std::thread::Builder::new()
                .name("jai-smtc".into())
                .spawn(move || {
                    // SAFETY: called once at the start of this thread, before any WinRT use.
                    let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
                    let mut manager: Option<Manager> = None;
                    for job in rx {
                        if manager.is_none() {
                            manager = Manager::RequestAsync().and_then(|op| op.get()).ok();
                        }
                        job(&mut manager);
                    }
                })
                .ok()
                .map(|_| tx)
        })
        .as_ref()
    }

    /// Runs `f` on the session thread and waits for its answer.
    fn run<R: Send + 'static>(f: impl FnOnce(&mut Option<Manager>) -> R + Send + 'static) -> Option<R> {
        let (tx, rx) = mpsc::channel();
        worker()?
            .send(Box::new(move |manager: &mut Option<Manager>| {
                let _ = tx.send(f(manager));
            }))
            .ok()?;
        rx.recv_timeout(Duration::from_secs(8)).ok()
    }

    /// The current sessions; a manager that fails is dropped and asked for again next time.
    fn list(manager: &mut Option<Manager>) -> Vec<Session> {
        let Some(m) = manager.as_ref() else { return Vec::new() };
        match m.GetSessions() {
            Ok(list) => list.into_iter().collect(),
            Err(_) => {
                *manager = None;
                Vec::new()
            }
        }
    }

    /// Asks for the manager now (in the background), so the first "stop" is instant.
    pub fn warm() {
        let _ = std::thread::Builder::new().name("jai-smtc-warm".into()).spawn(|| {
            let _ = run(|manager| manager.is_some());
        });
    }

    /// Pauses every session that is playing — all requests first, then the answers — and
    /// returns their app ids.
    pub fn pause_all() -> Vec<String> {
        run(|manager| {
            let playing: Vec<(String, Session)> = list(manager)
                .into_iter()
                .filter(|s| s.GetPlaybackInfo().ok().and_then(|i| i.PlaybackStatus().ok()) == Some(Status::Playing))
                .map(|s| (s.SourceAppUserModelId().map(|id| id.to_string()).unwrap_or_default(), s))
                .collect();
            let requests: Vec<_> = playing.iter().map(|(app, s)| (app.clone(), s.TryPauseAsync())).collect();
            requests.into_iter().filter_map(|(app, op)| op.and_then(|o| o.get()).ok().filter(|done| *done).map(|_| app)).collect()
        })
        .unwrap_or_default()
    }

    fn describe(s: &Session) -> Option<NowPlaying> {
        let app = s.SourceAppUserModelId().ok()?.to_string();
        let props = s.TryGetMediaPropertiesAsync().ok()?.get().ok();
        let playing = s.GetPlaybackInfo().ok().and_then(|i| i.PlaybackStatus().ok()) == Some(Status::Playing);
        // The timeline: where it was when the player last said, plus the time since (while it
        // plays). Players that keep no timeline report an empty one.
        let position = s.GetTimelineProperties().ok().and_then(|t| {
            let (at, end, updated) = (t.Position().ok()?.Duration, t.EndTime().ok()?.Duration, t.LastUpdatedTime().ok()?.UniversalTime);
            if end <= 0 {
                return None;
            }
            // (Windows counts 100 ns ticks since 1601.)
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos() as i64 / 100 + 116_444_736_000_000_000;
            let since = if playing { ((now - updated) as f64 / 1e7).clamp(0.0, 3600.0) } else { 0.0 };
            Some((at as f64 / 1e7 + since) as f32)
        });
        Some(NowPlaying {
            app,
            title: props.as_ref().and_then(|p| p.Title().ok()).map(|t| t.to_string()).unwrap_or_default(),
            artist: props.as_ref().and_then(|p| p.Artist().ok()).map(|t| t.to_string()).unwrap_or_default(),
            album: props.as_ref().and_then(|p| p.AlbumTitle().ok()).map(|t| t.to_string()).unwrap_or_default(),
            playing,
            position,
            position_at: Some(std::time::Instant::now()),
            length: s.GetTimelineProperties().ok().and_then(|t| t.EndTime().ok()).map(|end| (end.Duration as f64 / 1e7) as f32).filter(|l| *l > 0.0),
            rate: None,
        })
    }

    fn all(manager: &mut Option<Manager>) -> Vec<(Session, NowPlaying)> {
        list(manager).into_iter().filter_map(|s| describe(&s).map(|d| (s, d))).collect()
    }

    pub fn sessions() -> Vec<NowPlaying> {
        run(|manager| all(manager).into_iter().map(|(_, d)| d).collect()).unwrap_or_default()
    }

    pub fn lyric_player(previous: String) -> Option<NowPlaying> {
        run(move |manager| {
            let players: Vec<_> = list(manager).into_iter().filter_map(|s| Some((s.SourceAppUserModelId().ok()?.to_string(), s))).collect();
            super::pick_lyrics(players, &previous, |(app, _)| app.as_str(), |(_, s)| describe(&s))
        }).flatten()
    }

    /// Only the one session that still plays the requested recording may be rewound.
    pub fn export_track(want: NowPlaying, restart: bool) -> Option<NowPlaying> {
        run(move |manager| {
            let mut matching = all(manager).into_iter().filter(|(_, n)| n.playing && n.app == want.app);
            let (session, info) = matching.next()?;
            if matching.next().is_some() || info.title != want.title || info.artist != want.artist || info.album != want.album || info.length != want.length {
                return None;
            }
            if restart && (!session.GetPlaybackInfo().ok()?.Controls().ok()?.IsPlaybackPositionEnabled().ok()?
                || !session.TryChangePlaybackPositionAsync(0).ok()?.get().ok()?) {
                return None;
            }
            Some(info)
        }).flatten()
    }

    /// The cover of the song `title` in the session of `app`.
    pub fn cover(app: &str, title: &str) -> Option<Vec<u8>> {
        let (app, title) = (app.to_string(), title.to_string());
        run(move |manager| {
            let session = list(manager).into_iter().find(|s| s.SourceAppUserModelId().is_ok_and(|id| id.to_string() == app) && describe(s).is_some_and(|d| d.title == title))?;
            let stream = session.TryGetMediaPropertiesAsync().ok()?.get().ok()?.Thumbnail().ok()?.OpenReadAsync().ok()?.get().ok()?;
            let size = u32::try_from(stream.Size().ok()?).ok().filter(|s| (1..=16 << 20).contains(s))?;
            let reader = windows::Storage::Streams::DataReader::CreateDataReader(&stream.GetInputStreamAt(0).ok()?).ok()?;
            reader.LoadAsync(size).ok()?.get().ok()?;
            let mut bytes = vec![0; size as usize];
            reader.ReadBytes(&mut bytes).ok()?;
            Some(bytes)
        })
        .flatten()
    }

    /// Runs `op` on the session of `app` (or the playing / current one). None = no session.
    pub fn control(app: Option<String>, op: SessionOp) -> Option<NowPlaying> {
        run(move |manager| {
            let list = all(manager);
            let pick = match &app {
                Some(a) => list.iter().find(|(_, d)| d.app.to_lowercase().contains(a)),
                None => list.iter().find(|(_, d)| d.playing).or_else(|| list.first()),
            }?;
            let (session, info) = pick;
            let done = match op {
                SessionOp::Play => session.TryPlayAsync(),
                SessionOp::Pause => session.TryPauseAsync(),
                SessionOp::Toggle => session.TryTogglePlayPauseAsync(),
                SessionOp::Next => session.TrySkipNextAsync(),
                SessionOp::Previous => session.TrySkipPreviousAsync(),
            }
            .and_then(|op| op.get())
            .unwrap_or(false);
            done.then(|| info.clone())
        })
        .flatten()
    }
}

#[cfg(windows)]
pub(crate) async fn sessions() -> Vec<NowPlaying> {
    tokio::task::spawn_blocking(smtc::sessions).await.unwrap_or_default()
}

#[cfg(windows)]
async fn control_session(app: Option<String>, op: SessionOp) -> Result<Option<NowPlaying>, String> {
    if crate::platform::hands_off() {
        return Err(HANDS_OFF.into());
    }
    tokio::task::spawn_blocking(move || smtc::control(app, op)).await.map_err(|e| e.to_string())
}

#[cfg(not(windows))]
impl From<crate::media::mpris::Info> for NowPlaying {
    fn from(i: crate::media::mpris::Info) -> Self {
        Self { app: i.app, playing: i.playing, title: i.title, artist: i.artist, album: i.album, position: i.position, position_at: Some(i.read), length: i.length, rate: i.rate }
    }
}

#[cfg(not(windows))]
pub(crate) async fn sessions() -> Vec<NowPlaying> {
    let all = tokio::task::spawn_blocking(crate::media::mpris::all).await.unwrap_or_default();
    all.into_iter().map(NowPlaying::from).collect()
}

#[cfg(not(windows))]
async fn control_session(app: Option<String>, op: SessionOp) -> Result<Option<NowPlaying>, String> {
    if crate::platform::hands_off() {
        return Err(HANDS_OFF.into());
    }
    let method = match op {
        SessionOp::Play => "Play",
        SessionOp::Pause => "Pause",
        SessionOp::Toggle => "PlayPause",
        SessionOp::Next => "Next",
        SessionOp::Previous => "Previous",
    };
    let target = app;
    let done = tokio::task::spawn_blocking(move || {
        let names = crate::media::mpris::names().unwrap_or_default();
        let name = match &target {
            Some(a) => crate::media::mpris::named(&names, a).into_iter().next(),
            None => crate::media::mpris::preferred(&names),
        }?;
        crate::media::mpris::control(&name, method).ok().map(|_| name)
    })
    .await
    .unwrap_or_default();
    // (A player answers its own state a moment after the call.)
    tokio::time::sleep(Duration::from_millis(150)).await;
    let shown = sessions().await;
    Ok(done.and_then(|n| {
        let short = crate::media::mpris::short(&n).to_string();
        shown.into_iter().find(|s| s.app == short)
    }))
}

pub fn tool_definition() -> Value {
    json!({"type": "function", "function": {
        "name": "control_music",
        "description": "Sir's music (Spotify, Sonora, every indexed song on his drives). ALWAYS call it to play, pause or skip — never only say you did. play: playlist_name (\"play my playlist JaysRock\"), song_name (+ playlist_name for \"in <playlist>\", + artist_name), artist_name or album_name; pick_music when he leaves the choice to you; stop_all for a bare \"stop\" / \"pause\" (every app); pause (one player), resume, next_track, previous_track, set_volume (0-100, the music player's own volume only: any other app or the PC is control_audio_mixer), what_is_playing, list_playlists, save_alias (playlist_name = alias, uri). Sonora: queue_show, queue_add / play_next (a name as for play), set_shuffle / set_repeat (state on|off / off|all|one), seek (position 90, \"1:30\", \"+30\", \"-10\", \"50%\"), like / unlike the song playing; clear_queue and edit_playlist only say Sonora can't.",
        "parameters": {"type": "object", "properties": {
            "ask": {"type": "string", "enum": ["album", "artist", "long", "left", "tempo", "key", "both"], "description": "With what_is_playing: the one thing he asks about the song (both: its tempo and its key)"},
            "count": {"type": "integer", "description": "With next_track or previous_track: how many songs"},
            "action": {"type": "string", "enum": ["play", "play_from_playlist", "pick_music", "pause", "stop_all", "resume", "next_track", "previous_track", "set_volume", "what_is_playing", "newest", "list_playlists", "save_alias", "set_preferred_player", "welcome_home", "queue_show", "queue_add", "play_next", "set_shuffle", "set_repeat", "seek", "loop", "like", "unlike", "clear_queue", "edit_playlist"]},
            "state": {"type": "string"},
            "position": {"type": "string"},
            "song_name": {"type": "string"},
            "playlist_name": {"type": "string"},
            "artist_name": {"type": "string"},
            "album_name": {"type": "string"},
            "style": {"type": "string", "description": "A mood or genre with nothing named: calm, happy, jazz, christmas"},
            "player_preference": {"type": "string", "enum": ["auto", "spotify", "sonora", "local"]},
            "level": {"type": "integer"},
            "uri": {"type": "string"}
        }, "required": ["action"]}
    }})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_he_stopped_goes_on_and_nothing_else() {
        let at = |app: &str, playing| NowPlaying { app: app.into(), playing, ..Default::default() };
        let stopped = ["Chrome".to_string(), "Sonora".to_string()];
        let goes_on = |there: Vec<NowPlaying>| of_the_stopped(&stopped, there).map(|s| s.app);
        assert_eq!(goes_on(vec![at("sonora", false), at("chrome", false)]).as_deref(), Some("sonora"), "the music before a page's film");
        assert_eq!(goes_on(vec![at("sonora", true), at("chrome", false)]).as_deref(), Some("chrome"), "what plays already needs nothing");
        assert_eq!(goes_on(vec![at("spotify", false)]), None, "a player he did not stop stays still");
    }

    #[test]
    fn a_part_of_a_song_is_found_to_be_looped() {
        let span = |args: Value, place| span_to_loop(&args, 100.0, Some(200.0), place).map(|(span, _)| span);
        assert_eq!(span(json!({"from": "1:20", "until": "1:45"}), None), Ok((80.0, 105.0)));
        assert_eq!(span(json!({"seconds": 20}), None), Ok((80.0, 100.0)));
        assert_eq!(span(json!({"part": "chorus"}), Some((60.7, 75.0))), Ok((60.0, 75.0)));
        assert_eq!(span(json!({"from": "3:10", "until": "3:40"}), None), Ok((190.0, 199.5)), "no further than the song");
        assert!(span(json!({"from": "1:20", "until": "1:21"}), None).is_err());
    }

    #[test]
    fn a_mood_finds_his_own_playlist_first() {
        for (said, style) in [("calm", "chill"), ("Relaxing", "chill"), ("ruhiges", "chill"), ("jazz", "jazz"), ("ballads", ""), ("lo-fi", "lofi"), ("weihnachts", "christmas"), ("heavier", "heavy metal"), ("nights", "")] {
            assert_eq!(style_of(said).unwrap_or_default(), style, "{said}");
        }
        let list = |name: &str, kind| LibraryItem { kind, name: name.into(), uri: String::new(), artist: String::new(), source: "" };
        let items = [list("Chill", ItemKind::Track), list("JaysRock", ItemKind::Playlist), list("Quiet evening", ItemKind::Playlist), list("80s hits", ItemKind::LocalPlaylist), list("Popcorn", ItemKind::Playlist)];
        assert_eq!(playlist_of_style(&items, "chill").as_deref(), Some("Quiet evening"), "a playlist, by any of the mood's words");
        assert_eq!(playlist_of_style(&items, "80s").as_deref(), Some("80s hits"));
        assert_eq!(playlist_of_style(&items, "jazz"), None, "his player looks for one");
        assert_eq!(playlist_of_style(&items, "pop"), None, "Popcorn is no pop");
    }

    #[test]
    fn songs_are_offered_while_somebody_types() {
        let track = |title: &str, artist: &str, playlist: &str| IndexedTrack { title: title.into(), artist: artist.into(), album: String::new(), path: format!("spotify:track:{}", compact(title)), playlist: playlist.into(), source: "test".into() };
        let his = [
            track("Thunder Road", "Bruce Springsteen", ""),
            track("Thunderstruck", "AC/DC", "Rock"),
            track("Thunderstruck", "AC/DC", "Party"),
            track("Thunder at grandma's", "", ""),
            IndexedTrack { path: "/home/max/Downloads/Anna - Thunder talk.m4a".into(), ..track("Thunder talk", "Anna", "") },
            IndexedTrack { path: "/home/max/Music/kept.flac".into(), ..track("Kept Song", "A Friend", "Party") },
            track("Ace of Spades", "Motörhead", "Rock"),
            track("Don’t Stop Me Now - Remastered 2011", "Queen", "Rock"),
        ];
        let named = |songs: Vec<Offered>| songs.iter().map(Offered::name).collect::<Vec<_>>();
        // His own: every word as far as it is typed, those in most of his lists first, nothing without an artist.
        for (typed, first) in [("thun", "Thunderstruck – AC/DC"), ("acdc th", "Thunderstruck – AC/DC"), ("THUNDER springs", "Thunder Road – Bruce Springsteen"), ("motorhead", "Ace of Spades – Motörhead"), ("dont stop", "Don’t Stop Me Now - Remastered 2011 – Queen"), ("don't stop", "Don’t Stop Me Now - Remastered 2011 – Queen")] {
            assert_eq!(named(own_songs(&his, typed)).first().map(String::as_str), Some(first), "{typed}");
        }
        assert_eq!(named(own_songs(&his, "thun")), ["Thunderstruck – AC/DC", "Thunder Road – Bruce Springsteen"]);
        assert!(own_songs(&his, "grandma").is_empty() && own_songs(&his, "!?").is_empty() && own_songs(&his, "thunderx").is_empty());
        // (A loose sound file of his is nobody's business; one he put into a list is a song.)
        assert!(own_songs(&his, "thunder talk").is_empty() && own_songs(&his, "anna").is_empty());
        assert_eq!(own_songs(&his, "kept")[0].link, "/home/max/Music/kept.flac");
        assert_eq!(own_songs(&his, "acdc")[0].link, "https://open.spotify.com/track/thunderstruck");
        // What Sonora answers, as it does.
        let hit = |title: &str, by: &str| json!({ "kind": "song", "id": "x", "title": title, "by": by, "duration": 262, "link": format!("https://open.spotify.com/track/{}", compact(&format!("{title}{by}"))) });
        let answer = json!({ "hits": [hit("Last Christmas - Hardstyle", "Jimix Vendetta"), hit("Last Christmas - Remastered 2009", "Wham!"), hit("Last Christmas (Karaoke Version)", "Sing Along"), hit("All I Want for Christmas Is You", "Mariah Carey"), hit("Last Christmas", "Ariana Grande"), json!({ "title": "no link" })] });
        let found = songs_found(&answer);
        assert!(found.len() == 5 && found[1].title == "Last Christmas" && found[1].seconds == 262, "{found:?}");
        assert_eq!(named(likeliest("last chris", Vec::new(), found.clone(), 4)), ["Last Christmas – Wham!", "Last Christmas – Ariana Grande", "All I Want for Christmas Is You – Mariah Carey", "Last Christmas - Hardstyle – Jimix Vendetta"]);
        assert_eq!(named(likeliest("last christmas hardstyle", Vec::new(), found, 1)), ["Last Christmas - Hardstyle – Jimix Vendetta"]);
        // Called just so before what only begins so; his own before others that begin so; each song once.
        let found = songs_found(&json!({ "hits": [hit("Thunder", "Imagine Dragons"), hit("Thunderstruck", "AC/DC"), hit("Thunder", "Imagine Dragons"), hit("Thunderstruck - Live", "AC/DC"), hit("Thunderbolt", "Somebody")] }));
        assert_eq!(named(likeliest("thunder", own_songs(&his, "thunder"), found.clone(), 6)), ["Thunder – Imagine Dragons", "Thunderstruck – AC/DC", "Thunder Road – Bruce Springsteen", "Thunderbolt – Somebody"]);
        assert_eq!(named(likeliest("thunderstruck live", own_songs(&his, "thunderstruck live"), found, 1)), ["Thunderstruck - Live – AC/DC"]);
        // Without Sonora his own are all there is.
        assert_eq!(likeliest("thunder", own_songs(&his, "thunder"), Vec::new(), 6).len(), 2);
    }

    #[test]
    fn who_sings_a_song_is_read_from_his_library() {
        let track = |title: &str, artist: &str| IndexedTrack { title: title.into(), artist: artist.into(), album: String::new(), path: String::new(), playlist: String::new(), source: String::new() };
        let tracks = [track("One", "U2"), track("One - Remastered 2018", "Metallica"), track("One (Live)", "Metallica"), track("One More Time", "Daft Punk"), track("One", "")];
        let of = |title: &str| artists_of(&tracks, title).map(|of| of.into_iter().map(|(artist, title)| format!("{artist}: {title}")).collect::<Vec<_>>());
        assert_eq!(of("one"), Some(vec!["Metallica: One".to_string(), "U2: One".to_string()]));
        assert_eq!((of("one more time").map(|of| of.len()), of("nothing else"), of("")), (Some(1), None, None));
    }

    /// His log of 2026-12-01: five stops in a row said "Stopped Sonora" while it played on. The
    /// claim came from a pause posted to its window, which no player confirms. A player paused
    /// another way (Sonora through its remote control) gets no window pause, and the report names
    /// only what was paused.
    #[cfg(windows)]
    #[test]
    fn a_stop_tells_only_what_it_paused() {
        let audible: Vec<(String, u32)> = [("sonora.exe", 10), ("firefox.exe", 11), ("discord.exe", 12), ("jai.exe", 13)].map(|(n, p)| (n.to_string(), p)).to_vec();
        assert_eq!(pause_by_window(audible.clone(), &["Sonora".to_string()], 13), vec![("firefox.exe".to_string(), 11)]);
        assert_eq!(pause_by_window(audible, &[], 13).len(), 2, "Sonora and Firefox; Discord is no player and JAI is himself");
        assert_eq!(MediaStop { sessions: vec!["Sonora".into()], windows: vec!["Firefox".into()] }.describe(), "Stopped Sonora and Firefox.");
    }

    /// A `downloaded_sets` row as Sonora writes it (state.sqlite).
    const JAYS_ROCK: &str = r#"{"head":{"Playlist":{"id":"ExamplePlaylistId00000","name":"Jays Rock","owner":"JayKaey","track_count":3}},
        "tracks":[{"id":"08onVqQ8YicJ98Ycm1qoLf","name":"Urgent","artists":"Foreigner","album_id":"2Pw51hAGvWpTA3AYl2WVuu","track_number":3},
                  {"id":"2zYzyRzz6pRmhPzyfMEC8s","name":"Highway to Hell","artists":"AC/DC","album_id":"10v912xgTZbjAtYfyKWJCS","track_number":1},
                  {"id":"08mG3Y1vljYA6bvDt4Wqkj","name":"Back In Black","artists":"AC/DC"}]}"#;

    #[test]
    fn sonora_downloaded_playlists_keep_their_order() {
        let (name, tracks) = downloaded_playlist(JAYS_ROCK).unwrap();
        assert_eq!(name, "Jays Rock");
        assert_eq!(tracks.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["Urgent", "Highway to Hell", "Back In Black"]);
        assert_eq!(tracks[1].uri, "spotify:track:2zYzyRzz6pRmhPzyfMEC8s");
        assert_eq!(tracks[1].artist, "AC/DC");
        assert_eq!(album_position("spotify:track:2zYzyRzz6pRmhPzyfMEC8s"), Some(("spotify:album:10v912xgTZbjAtYfyKWJCS".into(), 1, 1)));
        assert!(downloaded_playlist(r#"{"head":{},"tracks":[]}"#).is_none());
    }

    #[test]
    fn the_library_is_read_again_only_when_its_files_change() {
        let dir = std::env::temp_dir().join(format!("jai-library-stamps-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("state.sqlite");
        let wal = dir.join("state.sqlite-wal");
        std::fs::write(&db, b"one").unwrap();
        let sources = vec![(db.clone(), file_stamp(&db)), (wal.clone(), None)];
        assert!(!library_current(None, &sources), "never read: a scan");
        assert!(library_current(Some(Duration::from_secs(5)), &sources));
        assert!(library_current(Some(Duration::from_secs(5 * 60)), &sources), "nothing changed: no scan");
        assert!(!library_current(Some(Duration::from_secs(11 * 60)), &sources), "after ten minutes it is read again whatever happened");
        // Sonora writes: its database grows...
        std::fs::write(&db, b"one two").unwrap();
        assert!(!library_current(Some(Duration::from_secs(5 * 60)), &sources));
        assert!(library_current(Some(Duration::from_secs(10)), &sources), "within half a minute its files are not looked at");
        // ...or its write-ahead log appears.
        let sources = vec![(db.clone(), file_stamp(&db)), (wal.clone(), None)];
        assert!(library_current(Some(Duration::from_secs(60)), &sources));
        std::fs::write(&wal, b"w").unwrap();
        assert!(!library_current(Some(Duration::from_secs(60)), &sources));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn play_track_directly_from_playlist_finds_the_entry_without_search() {
        let (_, tracks) = downloaded_playlist(JAYS_ROCK).unwrap();
        // Whisper's spelling, a different case, the artist as a tie-breaker.
        let (index, track) = playlist_position(&tracks, "highway to hell", None).unwrap();
        assert_eq!((index, track.name.as_str()), (1, "Highway to Hell"));
        assert_eq!(playlist_position(&tracks, "Back in Black", Some("AC/DC")).map(|(i, _)| i), Some(2));
        assert!(playlist_position(&tracks, "Bohemian Rhapsody", None).is_none(), "only songs inside that playlist");
        // The state database is read straight from SQLite, in playlist order.
        let dir = std::env::temp_dir().join(format!("jai_sonora_state_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let db = dir.join("state.sqlite");
        let _ = std::fs::remove_file(&db);
        {
            let c = Connection::open(&db).unwrap();
            c.execute_batch("CREATE TABLE downloaded_sets (provider TEXT, kind TEXT, set_id TEXT, value TEXT, added_at INTEGER);").unwrap();
            c.execute("INSERT INTO downloaded_sets VALUES ('spotify','playlist','ExamplePlaylistId00000',?1,0)", [JAYS_ROCK]).unwrap();
        }
        let (mut items, mut members) = (Vec::new(), HashMap::new());
        read_playlist_cache(&db, &mut items, &mut members);
        assert_eq!(members.get("jaysrock").map(Vec::len), Some(3));
        assert_eq!(members["jaysrock"][1].name, "Highway to Hell");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn party_lyrics_follow_the_player_through_a_pause_without_polling_tabs() {
        let player = |app: &str, playing| NowPlaying { app: app.into(), title: "Test track".into(), playing, ..Default::default() };
        let choose = |all, previous: &str| pick_lyrics(all, previous, |s: &NowPlaying| &s.app, |s| {
            assert_ne!(s.app, "firefox");
            Some(s)
        }).map(|s| s.app);
        let browser = player("firefox", true);
        let paused = player("sonora", false);
        let playing = player("spotify", true);
        assert_eq!(choose(vec![browser.clone(), paused.clone()], "sonora").as_deref(), Some("sonora"));
        assert_eq!(choose(vec![paused, playing.clone()], "sonora").as_deref(), Some("spotify"));
        assert_eq!(choose(vec![player("sonora", true), playing], "spotify").as_deref(), Some("spotify"));
        assert_eq!(choose(vec![browser], ""), None);
        let read = |s: NowPlaying| { assert_eq!(s.app, "Sonora.exe"); Some(s) };
        assert!(pick_lyrics(vec![player("Spotify.exe", true), player("Sonora.exe", true)], "", |s| &s.app, read).is_some());
    }

    #[test]
    fn player_preference_is_deterministic() {
        assert_eq!(choose_player("auto", true, true, true), Player::Sonora);
        assert_eq!(choose_player("auto", false, true, true), Player::Spotify);
        assert_eq!(choose_player("auto", false, false, true), Player::Sonora);
        assert_eq!(choose_player("auto", false, false, false), Player::Spotify);
        assert_eq!(choose_player("spotify", true, true, true), Player::Spotify);
        assert_eq!(choose_player("sonora", false, true, true), Player::Sonora);
    }

    #[test]
    fn mismatching_or_paused_media_never_confirms_playback() {
        let track = item(ItemKind::Track, "Highway to Hell", "AC/DC");
        let mut now = NowPlaying { app:"Sonora.exe".into(), title:"Back in Black".into(), artist:"AC/DC".into(), playing:true, ..Default::default() };
        assert!(!playback_matches(&track, &[], None, &now));
        now.title = "Highway to Hell".into();
        assert!(playback_matches(&track, &[], None, &now));
        now.playing = false;
        assert!(!playback_matches(&track, &[], None, &now));
    }

    /// Every provider Sonora keeps a library of is read, each item as the link its provider takes
    /// (Sir, 2026-11-27: "regardless of what you have connected to Sonora"). Before, only
    /// `spotify/…` was read, so a YouTube Music or Deezer library was invisible to JAI.
    #[test]
    fn every_providers_library_is_read_from_sonora() {
        let dir = std::env::temp_dir().join(format!("jai_sonora_library_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let db = dir.join("state.sqlite");
        let _ = std::fs::remove_file(&db);
        {
            let c = Connection::open(&db).unwrap();
            c.execute_batch("CREATE TABLE snapshots (key TEXT PRIMARY KEY, value TEXT);").unwrap();
            for (key, value) in [
                ("spotify/playlists", r#"{"rows":[{"id":"ExamplePlaylistId00000","name":"Jays Rock","owner":"Max Mustermann"}]}"#),
                ("youtube/playlists", r#"{"rows":[{"id":"PLexample_list-1","name":"Focus Mix","owner":"Max Mustermann"}]}"#),
                ("youtube/albums", r#"{"rows":[{"id":"MPREb_example","name":"Example Album","artists":["Example Band"]}]}"#),
                ("deezer/songs", r#"{"rows":[{"id":"12345","name":"Example Song","artists":["Example Band"]}]}"#),
                ("subsonic/playlists", r#"{"rows":[{"id":"abc","name":"Server List"}]}"#),
                ("youtube/settings", r#"{"rows":[{"id":"x","name":"Not Music"}]}"#),
            ] {
                c.execute("INSERT INTO snapshots VALUES (?1, ?2)", params![key, value]).unwrap();
            }
        }
        let items = read_sonora(&db);
        let found = |name: &str| items.iter().find(|i| i.name == name).map(|i| (i.kind, i.uri.clone()));
        assert_eq!(found("Jays Rock"), Some((ItemKind::Playlist, "spotify:playlist:ExamplePlaylistId00000".into())));
        assert_eq!(found("Focus Mix"), Some((ItemKind::Playlist, "https://music.youtube.com/playlist?list=PLexample_list-1".into())));
        assert_eq!(found("Example Album"), Some((ItemKind::Album, "https://music.youtube.com/browse/MPREb_example".into())));
        assert_eq!(found("Example Song"), Some((ItemKind::Track, "https://www.deezer.com/track/12345".into())));
        assert_eq!(items.len(), 4, "a provider without links and a snapshot that is no library stay out");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A list counts as started like Sonora's Play only from its own origin (its id, else its
    /// name).
    #[test]
    fn a_list_plays_as_itself_only_from_its_own_origin() {
        let mut list = item(ItemKind::Playlist, "Jays Focus", "");
        list.uri = "spotify:playlist:ExamplePlaylistId00000".into();
        let now = |kind: &str, id: &str, name: &str, title: &str| json!({ "current": { "state": "playing", "track": { "title": title }, "origin": { "kind": kind, "id": id, "name": name } } });
        assert!(plays_as_list(&now("playlist", "ExamplePlaylistId00000", "", "Highway to Hell"), &list));
        assert!(plays_as_list(&now("playlist", "", "Jays Focus", "Highway to Hell"), &list), "by its name, when Sonora gives no id");
        // His log of 2026-11-27: "play my focus playlist" was answered "Playing the playlist
        // 'Jays Focus'" twice while a song of "Jays Rock" played on: a name much like the
        // list's passed for it, so the list was taken to play already and never started.
        assert!(!plays_as_list(&now("playlist", "AnotherPlaylistId00000", "Jays Rock", "Smoke On The Water"), &list), "another list of a like name");
        assert!(!plays_as_list(&now("playlist", "", "Jays Rock", "Smoke On The Water"), &list), "nor by its name alone");
        assert!(!plays_as_list(&now("playlist", "AnotherPlaylistId00000", "Jays Focus", "Highway to Hell"), &list), "another list of the same name is another list");
        assert!(!plays_as_list(&now("album", "ExamplePlaylistId00000", "", "Highway to Hell"), &list), "an album is no playlist");
        assert!(!plays_as_list(&now("playlist", "Another00000", "Road Trip", "Highway to Hell"), &list));
        assert!(!plays_as_list(&json!({ "current": null }), &list));
        let mut youtube = item(ItemKind::Playlist, "Focus Mix", "");
        youtube.uri = "https://music.youtube.com/playlist?list=PLexample_list-1".into();
        assert!(plays_as_list(&now("playlist", "PLexample_list-1", "", "Anything"), &youtube), "another provider's list by the id in its link");
        assert!(plays_as_list(&now("playlist", "VLPLexample_list-1", "", "Anything"), &youtube), "YouTube Music's own id for it");
        assert!(!plays_as_list(&now("playlist", "PL", "", "Anything"), &youtube), "a scrap of an id is no match");
        // A list found by Sonora's search is started the same way.
        let hits = json!({ "hits": [{ "kind": "playlist", "title": "Lofi Beats", "by": "Max Mustermann", "duration": null, "link": "https://open.spotify.com/playlist/ExamplePlaylistId00000" }] });
        let found = found_list(&hits, "playlist").unwrap();
        assert_eq!((found.kind, found.name.as_str()), (ItemKind::Playlist, "Lofi Beats"));
        assert!(plays_as_list(&now("playlist", "ExamplePlaylistId00000", "", "Anything"), &found));
        assert!(found_list(&json!({ "hits": [] }), "playlist").is_none());
    }

    /// A song of the list that plays is reached forward, or back (one press more: the first
    /// starts the song playing over); it is known by its id or its very title, never by a
    /// title that only sounds alike.
    #[test]
    fn the_song_is_reached_forward_or_back() {
        let songs = |titles: &[&str]| titles.iter().map(|t| json!({ "track": { "title": t } })).collect::<Vec<_>>();
        let queue = |previous: &[&str], upcoming: &[&str], truncated: bool| json!({ "previous": songs(previous), "current": { "track": { "title": "Now" } }, "upcoming": songs(upcoming), "truncated": truncated });
        let is_it = |entry: &Value| entry["track"]["title"] == "Highway to Hell";
        assert_eq!(skips_to(&queue(&[], &["Thunderstruck", "Back in Black", "Highway to Hell"], false), is_it), Some(("next", 3)));
        assert_eq!(skips_to(&queue(&["Highway to Hell", "Thunderstruck", "Back in Black"], &["Hells Bells"], false), is_it), Some(("previous", 4)));
        assert_eq!(skips_to(&queue(&["Highway to Hell"], &["Highway to Hell"], false), is_it), Some(("next", 1)), "ahead first");
        let hundred = vec!["Thunderstruck"; 100];
        assert_eq!(skips_to(&queue(&[], &hundred, true), is_it), Some(("next", 100)), "further down a long list");
        assert_eq!(skips_to(&queue(&hundred, &["Hells Bells"], true), is_it), None, "only what lies behind was cut");
        let mut song = item(ItemKind::Track, "Thunderstruck", "");
        song.uri = "spotify:track:ExampleTrackId00000001".into();
        let entry = |id: &str, title: &str| json!({ "track": { "id": id, "title": title } });
        assert!(is_song(&song, &entry("ExampleTrackId00000001", "Thunderstruck - Live")), "by its id");
        assert!(is_song(&song, &entry("", "thunderstruck")), "by its very title");
        assert!(name_score("Thunderstruck", "Thunderstorm") >= 0.85 && !is_song(&song, &entry("ExampleTrackId00000002", "Thunderstorm")), "a title that only sounds alike");
    }

    #[test]
    fn local_playlist_tracks_and_json_membership_are_indexed() {
        let root = std::env::temp_dir().join(format!("jai-music-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("Back in Black.mp3"), []).unwrap();
        let playlist = root.join("JaysRock.m3u8");
        std::fs::write(&playlist, "#EXTM3U\n#EXTINF:250,AC/DC - Back in Black\nBack in Black.mp3\n").unwrap();
        let tracks = playlist_tracks(&playlist);
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].name, "Back in Black");
        assert_eq!(tracks[0].artist, "AC/DC");
        let mut items = Vec::new();
        let mut members = HashMap::new();
        json_library(&json!({"name":"Jay's Rock", "tracks":[{"name":"Back in Black", "path":"Back in Black.mp3"}]}), &root, &mut items, &mut members, 0);
        assert_eq!(members["jaysrock"].len(), 1);
        std::fs::remove_file(playlist).unwrap();
        std::fs::remove_file(root.join("Back in Black.mp3")).unwrap();
        std::fs::remove_dir(root).unwrap();
    }

    fn item(kind: ItemKind, name: &str, artist: &str) -> LibraryItem {
        LibraryItem { kind, name: name.into(), uri: format!("spotify:x:{}", compact(name)), artist: artist.into(), source: "test" }
    }

    #[test]
    fn a_title_written_down_wrongly_is_known_by_its_sound() {
        for (said, title) in [("hellband for ladder", "Hell Bent for Leather"), ("Knight Rider", "Nightrider"), ("night rider", "Nightrider"), ("dr stein", "Dr. Stein"), ("Emeralds Word", "Emerald Sword")] {
            assert!(sounds_same(said, title), "{said} / {title}");
        }
        for (said, title) in [("hellbound", "Hell Bent for Leather"), ("bad", "Pat"), ("one", "On"), ("Thunder", "Thunderstruck"), ("Black Cat", "Black Dog")] {
            assert!(!sounds_same(said, title), "{said} / {title}");
        }
    }

    #[test]
    fn misheard_playlist_names_find_the_playlist() {
        let lib = vec![
            item(ItemKind::Playlist, "Jays Rock", "JayKaey"),
            item(ItemKind::Playlist, "Jay’s Rap", "JayKaey"),
            item(ItemKind::Playlist, "Jays Auto", "JayKaey"),
            item(ItemKind::Playlist, "Jays Focus", "JayKaey"),
            item(ItemKind::Playlist, "Classic Rock Mix", "Spotify"),
            item(ItemKind::Track, "Back In Black", "AC/DC"),
            item(ItemKind::Track, "Back in Black", "Back In Black"),
            item(ItemKind::Track, "Black Betty", "Ram Jam"),
        ];
        for spoken in ["JaysRock", "Jays Rock", "Jay's Rock", "jaysrock", "jayrock", "chase rock", "jays rock playlist"] {
            let (hit, _) = best_match(&lib, spoken, &[ItemKind::Playlist], None).unwrap_or_else(|| panic!("{spoken}"));
            assert_eq!(hit.name, "Jays Rock", "{spoken}");
        }
        assert_eq!(best_match(&lib, "jays rap", &[ItemKind::Playlist], None).unwrap().0.name, "Jay’s Rap");
        assert!(best_match(&lib, "dinner jazz", &[ItemKind::Playlist], None).is_none());
        let (song, _) = best_match(&lib, "back in black", &[ItemKind::Track], Some("ACDC")).unwrap();
        assert_eq!(song.artist, "AC/DC", "the artist breaks the tie");
        // (Sir, 2026-11-21: "play Back in Black" played the copy by "Back In Black".)
        assert_eq!(best_match(&lib, "back in black", &[ItemKind::Track], None).unwrap().0.artist, "AC/DC", "a copy filed under its own title gives way");
        assert_eq!(phonetic("chase rock"), phonetic("jaysrock"));
        // A short title is not the song whose name holds it.
        let short = [item(ItemKind::Track, "You", "Some Band"), item(ItemKind::Track, "Back", "Some Band"), item(ItemKind::Track, "Thunderstruck (Live)", "AC/DC")];
        for said in ["Shape of You", "Back in Black", "Only You Know"] {
            assert!(best_match(&short, said, &[ItemKind::Track], None).is_none(), "{said}");
        }
        assert!(best_match(&short, "Thunderstruck", &[ItemKind::Track], None).is_some() && best_match(&short, "the song You", &[ItemKind::Track], None).is_some());
        // Somebody else's song of the same title is not the one he asked for; a misheard name is.
        for (title, his, said, plays) in [
            ("Hurt", "Nine Inch Nails", "Johnny Cash", false),
            ("Turn the Page", "Bob Seger", "Metallica", false),
            ("The Sound of Silence", "Simon & Garfunkel", "Disturbed", false),
            ("Knockin' on Heaven's Door", "Bob Dylan", "Guns N' Roses", false),
            ("Painkiller", "Judas Priest", "Judas Breast", true),
            ("Painkiller", "Judas Priest", "Judas Priest", true),
            ("One", "Metallica", "Metalica", true),
            ("Redemption Song", "Bob Marley & The Wailers", "Bob Marley", true),
            ("Demo 3", "", "Max Mustermann", true),
        ] {
            assert_eq!(best_match(&[item(ItemKind::Track, title, his)], title, &[ItemKind::Track], Some(said)).is_some(), plays, "{title} by {said}, his is by {his}: {}", name_score(said, his));
        }
    }

    /// A playlist by a word of its name ("play my rock playlist" played the song "Rock That
    /// Body", 2026-11-21): his own before others', then the one he played last.
    #[test]
    fn a_playlist_is_guessed_from_a_word_of_its_name() {
        let lib = vec![
            item(ItemKind::Playlist, "Max Rock", "Max Mustermann"),
            item(ItemKind::Playlist, "Max Focus", "Max Mustermann"),
            item(ItemKind::Playlist, "Gym Hits 2024", "Max Mustermann"),
            item(ItemKind::Playlist, "Classic Rock Mix", "Spotify"),
            item(ItemKind::Playlist, "Lofi Beats", "Spotify"),
            item(ItemKind::Playlist, "Lofi Study", "Erika Mustermann"),
            item(ItemKind::Track, "Rock That Body", "Black Eyed Peas"),
        ];
        let guess = |said: &str, last: Option<&str>| find_playlist(&lib, said, last).map(|(i, _)| i.name.clone());
        assert_eq!(guess("rock", None).as_deref(), Some("Max Rock"), "his own before Spotify's");
        for said in ["gym", "the gym one", "hit", "gym hits"] {
            assert_eq!(guess(said, None).as_deref(), Some("Gym Hits 2024"), "{said}");
        }
        assert_eq!(guess("classic rock", None).as_deref(), Some("Classic Rock Mix"), "the most of his words");
        assert_eq!(guess("focus", None).as_deref(), Some("Max Focus"));
        assert_eq!(guess("lofi", None), None, "two alike, neither his own");
        assert_eq!(guess("lofi", Some("Lofi Study")).as_deref(), Some("Lofi Study"), "the one he played last");
        assert_eq!(guess("jazz", None), None);
        assert_eq!(guess("my playlist", None), None, "no name at all");
    }

    #[test]
    fn jai_picks_one_of_sirs_own_playlists() {
        use chrono::TimeZone;
        let lib = vec![
            item(ItemKind::Playlist, "Classic Rock Mix", "Spotify"),
            item(ItemKind::Playlist, "Jays Rock", "JayKaey"),
            item(ItemKind::Playlist, "Jays Focus", "JayKaey"),
            item(ItemKind::Track, "Back in Black", "AC/DC"),
        ];
        let evening = chrono::Local.with_ymd_and_hms(2026, 10, 23, 20, 0, 0).unwrap();
        assert_eq!(choose_playlist(&lib, None, evening).as_deref(), Some("Jays Rock"));
        let study = chrono::Local.with_ymd_and_hms(2026, 10, 22, 14, 0, 0).unwrap();
        assert_eq!(choose_playlist(&lib, None, study).as_deref(), Some("Jays Focus"));
        assert_eq!(choose_playlist(&lib, Some("Jays Focus"), evening).as_deref(), Some("Jays Focus"), "the last one played wins");
        assert!(choose_playlist(&[], None, evening).is_none());
    }

    #[test]
    fn the_track_index_finds_tagged_songs_and_skips_system_folders() {
        assert!(skip_dir("Windows") && skip_dir(".git") && skip_dir("SteamLibrary") && skip_dir("$Recycle.Bin"));
        assert!(!skip_dir("Music") && !skip_dir("Downloads") && !skip_dir("AC-DC"));
        let root = std::env::temp_dir().join(format!("jai-index-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(root.join("Rock")).unwrap();
        std::fs::create_dir_all(root.join("node_modules")).unwrap();
        let song = vec![0u8; (MIN_SONG_BYTES + 10) as usize];
        std::fs::write(root.join("Rock/AC_DC - Highway to Hell.mp3"), &song).unwrap();
        std::fs::write(root.join("node_modules/Highway to Hell.mp3"), &song).unwrap();
        std::fs::write(root.join("Rock/click.wav"), [0u8; 100]).unwrap();
        let found = scan_audio_files(std::slice::from_ref(&root));
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!((found[0].title.as_str(), found[0].artist.as_str()), ("Highway to Hell", "AC DC"));
        // The playlists come in another order each time: only another song is a change.
        let named = |title: &str| IndexedTrack { title: title.into(), ..found[0].clone() };
        assert!(same_tracks(&[named("a"), named("b")], &[named("b"), named("a")]));
        assert!(!same_tracks(&[named("a"), named("b")], &[named("a"), named("c")]));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn spotify_links_become_uris() {
        assert_eq!(spotify_uri("https://open.spotify.com/playlist/ExamplePlaylistId00000?si=abc").as_deref(), Some("spotify:playlist:ExamplePlaylistId00000"));
        assert_eq!(spotify_uri("https://open.spotify.com/intl-de/track/08mG3Y1vljYA6bvDt4Wqkj").as_deref(), Some("spotify:track:08mG3Y1vljYA6bvDt4Wqkj"));
        assert_eq!(spotify_uri("spotify:album:1").as_deref(), Some("spotify:album:1"));
        assert_eq!(spotify_uri("my gym list"), None);
    }

    #[test]
    #[ignore = "reads the real Sonora library"]
    fn reads_sonoras_library() {
        let lib = MusicEngine::in_memory().library();
        assert!(lib.iter().any(|i| i.kind == ItemKind::Playlist));
        println!("{} items", lib.len());
    }

    /// Nothing a test runs pauses, skips or starts what Sir is listening to.
    #[tokio::test]
    async fn tests_never_touch_sirs_players() {
        assert!(crate::platform::hands_off());
        assert_eq!(stop_all_active_media().await, MediaStop::default());
        for op in [SessionOp::Pause, SessionOp::Play, SessionOp::Toggle, SessionOp::Next, SessionOp::Previous] {
            assert!(session_control(op, "sonora").await.unwrap_err().contains(HANDS_OFF), "{op:?}");
        }
        assert_eq!(open_uri("spotify:search:example%20rock").await, Err(HANDS_OFF.to_string()));
        assert_eq!(launch_sonora(Vec::new()).await, Err(HANDS_OFF.to_string()));
        // Sonora's queue and switches: no Sonora is reached, none is started.
        let engine = MusicEngine::in_memory();
        for action in ["queue_show", "queue_add", "play_next", "set_shuffle", "set_repeat", "like", "unlike", "seek"] {
            let said = engine.control(&json!({"action": action, "song_name": "Highway to Hell", "position": "+10", "player_preference": "sonora"})).await;
            assert_eq!(said, Err(NO_SONORA.to_string()), "{action}");
        }
        // What Sonora's remote control can't do is said, never pretended.
        for action in ["clear_queue", "edit_playlist"] {
            assert!(engine.control(&json!({"action": action})).await.unwrap_err().contains("can't"), "{action}");
        }
    }

    /// What he names is found for Spotify on his phone in his own library alone: no line is needed for it.
    #[test]
    fn what_sir_names_is_found_for_his_phone_without_a_line() {
        let item = |kind, name: &str, id: &str, by: &str| LibraryItem { kind, name: name.into(), uri: format!("spotify:{}:{id}", if kind == ItemKind::Album { "album" } else if kind == ItemKind::Artist { "artist" } else { "playlist" }), artist: by.into(), source: "his PC" };
        let items = [item(ItemKind::Playlist, "Jays Rock", "RockList", "Max"), item(ItemKind::Playlist, "Gym", "GymList", "Max"), item(ItemKind::Playlist, "Daily Mix 1", "MixList", "Spotify"), item(ItemKind::Album, "Back in Black", "BlackAlbum", "AC/DC"), item(ItemKind::Artist, "Queen", "QueenArtist", ""), item(ItemKind::Playlist, "On Stage", "StageList", "Max")];
        let song = |title: &str, by: &str, list: &str, id: &str| IndexedTrack { title: title.into(), artist: by.into(), album: String::new(), path: format!("spotify:track:{id}"), playlist: list.into(), source: "Sonora library".into() };
        let tracks = [song("Hells Bells - Live", "AC/DC", "Jays Rock", "T9"), song("Help - Remastered 2009", "The Beatles", "Jays Rock", "T7"), song("Hell", "Somebody Else", "Gym", "T8"), song("Thunderstruck", "AC/DC", "Jays Rock", "T1"), song("Hells Bells", "AC/DC", "Jays Rock", "T2"), song("Thunderstruck", "AC/DC", "Gym", "T1gym"), song("Eye of the Tiger", "Survivor", "Gym", "T3"), song("Hotel California - 2013 Remaster", "Eagles", "Liked Songs", "T4"), song("Bohemian Rhapsody", "Queen", "Jays Rock", "T5"), song("Hells Bells - Live", "AC/DC", "On Stage", "T9stage"), song("Thunderstruck - 2003 Remaster", "AC/DC", "On Stage", "T1stage")];
        let of = |named: Value, liked: &[&str]| there_among(&named, &items, &tracks, &liked.iter().map(|id| format!("spotify:playlist:{id}")).collect::<Vec<_>>(), None);
        let is = |there: Option<There>, uri: &str, list: Option<&str>| {
            let there = there.expect(uri);
            assert_eq!((there.uri.as_str(), there.list.as_deref()), (uri, list.map(|id| format!("spotify:playlist:{id}")).as_deref()), "{there:?}");
        };
        // A playlist by its name, loosely said, and misheard.
        is(of(json!({"playlist": "jays rock"}), &[]), "spotify:playlist:RockList", None);
        is(of(json!({"playlist": "jazz rock"}), &[]), "spotify:playlist:RockList", None);
        is(of(json!({"playlist": "my gym playlist"}), &[]), "spotify:playlist:GymList", None);
        // A song plays in a playlist of his: in the one named, in the one that has played there without internet, else in the longest.
        is(of(json!({"song": "Thunderstruck"}), &[]), "spotify:track:T1", Some("RockList"));
        is(of(json!({"song": "Thunderstruck", "artist": "AC/DC"}), &["GymList"]), "spotify:track:T1gym", Some("GymList"));
        is(of(json!({"song": "Thunderstruck", "playlist": "gym"}), &["RockList"]), "spotify:track:T1gym", Some("GymList"));
        is(of(json!({"song": "Help"}), &[]), "spotify:track:T7", Some("RockList"));
        is(of(json!({"song": "Hells Bells", "artist": "AC/DC"}), &[]), "spotify:track:T2", Some("RockList"));
        // What lies on the phone goes first: a remaster is the song, a live take is not.
        is(of(json!({"song": "Thunderstruck"}), &["StageList"]), "spotify:track:T1stage", Some("StageList"));
        is(of(json!({"song": "Hells Bells"}), &["StageList"]), "spotify:track:T2", Some("RockList"));
        // One that stands in none has its own link alone.
        is(of(json!({"song": "Hotel California"}), &[]), "spotify:track:T4", None);
        // "Shuffle my gym playlist": one of its songs, and the list goes on from there.
        let mixed = of(json!({"playlist": "Gym", "shuffled": true}), &[]).unwrap();
        assert!(["spotify:track:T1gym", "spotify:track:T3", "spotify:track:T8"].contains(&mixed.uri.as_str()) && mixed.list.as_deref() == Some("spotify:playlist:GymList") && mixed.name.contains("Gym"), "{mixed:?}");
        // An album, an artist by the songs he has of them, and a name alone.
        is(of(json!({"album": "Back in Black", "artist": "AC/DC"}), &[]), "spotify:album:BlackAlbum", None);
        is(of(json!({"artist": "Queen"}), &[]), "spotify:track:T5", Some("RockList"));
        is(of(json!({"query": "Gym"}), &[]), "spotify:playlist:GymList", None);
        is(of(json!({"query": "hells bells"}), &[]), "spotify:track:T2", Some("RockList"));
        is(of(json!({"query": "hells bells live"}), &[]), "spotify:track:T9", Some("RockList"));
        // "A random song from my gym playlist" is any of it; "something for the gym", "some jazz": a playlist called so, and else none.
        let any = of(json!({"song": "random", "playlist": "Gym"}), &[]).unwrap();
        assert!(["spotify:track:T1gym", "spotify:track:T3", "spotify:track:T8"].contains(&any.uri.as_str()) && any.list.is_some(), "{any:?}");
        is(of(json!({"style": "rock", "query": "rock music"}), &[]), "spotify:playlist:RockList", None);
        assert_eq!(of(json!({"style": "jazz", "query": "jazz music"}), &[]), None);
        assert!(of(json!({"pick": true}), &[]).is_some_and(|there| there.uri.starts_with("spotify:playlist:")));
        for none in [json!({}), json!({"song": "Something nobody ever heard of"}), json!({"playlist": "Xylophone Concertos"}), json!({"query": "zzz"})] {
            assert_eq!(of(none.clone(), &[]), None, "{none}");
        }
        // What goes along to the phone is the same there.
        let along: Value = json!([["playlist", "Jays Rock", "spotify:playlist:RockList", "Max"], ["album", "Back in Black", "spotify:album:BlackAlbum", "AC/DC"]]);
        assert_eq!(came_along(&along), [items[0].clone(), items[3].clone()]);
        assert!(came_along(&Value::Null).is_empty());
    }

    #[test]
    fn places_switches_and_repeats_are_read_as_said() {
        use crate::sonora::Seek;
        let at = |v: Value| match seek_of(&v) {
            Some(Seek::To(s)) => format!("to {s}"),
            Some(Seek::By(s)) => format!("by {s}"),
            Some(Seek::Percent(p)) => format!("{p}%"),
            None => "none".into(),
        };
        for (position, read) in [(json!(90), "to 90"), (json!("90"), "to 90"), (json!("1:30"), "to 90"), (json!("+30"), "by 30"), (json!("-10"), "by -10"), (json!("50%"), "50%"), (json!("start"), "to 0"), (json!("soon"), "none"), (json!("1:xx"), "none")] {
            assert_eq!(at(position.clone()), read, "{position}");
        }
        assert_eq!((on_off("on"), on_off("aus"), on_off("toggle"), on_off("maybe")), (Some("on"), Some("off"), Some("toggle"), None));
        assert_eq!((repeat_mode("one"), repeat_mode("song"), repeat_mode("off"), repeat_mode(""), repeat_mode("all")), ("one", "one", "off", "all", "all"));
    }
}
