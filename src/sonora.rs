//! Sonora's own remote control: one JSON line per connection over its instance socket, the
//! protocol its `sonora <command>` line speaks (wire version 2, Sonora 0.50): the named pipe
//! `\\.\pipe\sonora.sock` on Windows, `sonora.sock` in the runtime folder on Linux. Every order
//! Sonora can carry out goes this way, in a few milliseconds, with no window touched and nothing
//! typed into its search: play and pause, next and previous, seeking, shuffle, repeat, like, and
//! the queue (read it, add at the end, play next, play now: a song,
//! an album, a playlist by its link, private or not downloaded, or its best search hit). What the
//! protocol has no request for (clearing the queue, removing or moving an entry, editing a
//! playlist) only Sonora's own window can do.

use serde_json::{json, Value};
use std::io::{BufRead as _, BufReader, Write as _};
use std::time::Duration;

/// The wire version this client speaks first (a Sonora that speaks another one names it).
const VERSION: u64 = 2;
/// A playback order is answered at once; a queue order after its tracks are fetched.
pub const QUICK: Duration = Duration::from_secs(4);
pub const FETCH: Duration = Duration::from_secs(45);
/// `press_play`'s answer where Sonora is not on the accessibility bus at all (on KDE it is not
/// while the desktop's accessibility is off): no page of it can be read in this run.
pub const UNDESCRIBED: &str = "Sonora does not describe its window to the desktop";

/// Why Sonora did not do it, in words Sir can be told.
#[derive(Debug, Clone, PartialEq)]
pub enum Failure {
    /// No Sonora answers on its socket (it is not running).
    Away,
    /// Sonora took too long to answer.
    Slow,
    /// No provider is signed in yet (a Sonora started a moment ago signs in after it opens).
    SignedOut,
    /// Sonora answered with a failure (said as a sentence).
    Refused(String),
    /// The provider of a link is not the one Sonora is on (`link`'s, `current`).
    OtherProvider { link: String, current: String },
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Failure::Away => write!(f, "Sonora isn't running"),
            Failure::Slow => write!(f, "Sonora didn't answer in time"),
            Failure::SignedOut => write!(f, "Sonora isn't signed in to its music provider"),
            Failure::Refused(why) => write!(f, "{why}"),
            Failure::OtherProvider { link, current } => write!(f, "that is {link}'s and Sonora is on {current}"),
        }
    }
}

/// One request (`body` without its envelope) and Sonora's answer: `Value::String("done")`, or
/// what `{"value": …}` held. Blocking (call it from a blocking thread); never waits longer than
/// `wait`. Nothing reaches the real Sonora from a test or a scripted session.
pub fn ask(body: &Value, wait: Duration) -> Result<Value, Failure> {
    if crate::platform::hands_off() {
        return Err(Failure::Away);
    }
    let mut version = VERSION;
    for _ in 0..2 {
        let reply = exchange(&json!({ "v": version, "body": body }), wait)?;
        match answer(&reply) {
            // A Sonora that speaks another version says which: once more in that one.
            Err(Answer::Version(theirs)) if theirs != version => version = theirs,
            Err(Answer::Version(_)) => return Err(Failure::Refused("Sonora speaks another version of its remote control".into())),
            Err(Answer::Failed(f)) => return Err(f),
            Ok(value) => return Ok(value),
        }
    }
    Err(Failure::Refused("Sonora speaks another version of its remote control".into()))
}

enum Answer {
    Version(u64),
    Failed(Failure),
}

/// The reply line's body read: done, a value, or a failure in words.
fn answer(reply: &Value) -> Result<Value, Answer> {
    let body = &reply["body"];
    if body.as_str() == Some("done") {
        return Ok(Value::String("done".into()));
    }
    if let Some(value) = body.get("value") {
        return Ok(value.clone());
    }
    let Some(failed) = body.get("failed") else {
        return Err(Answer::Failed(Failure::Refused("Sonora gave an answer I don't understand".into())));
    };
    if let Some(v) = failed.get("version").and_then(Value::as_u64) {
        return Err(Answer::Version(v));
    }
    if failed.as_str() == Some("signed-out") {
        return Err(Answer::Failed(Failure::SignedOut));
    }
    if let Some(o) = failed.get("other-provider") {
        let text = |k: &str| o[k].as_str().unwrap_or("another provider").to_string();
        return Err(Answer::Failed(Failure::OtherProvider { link: text("link"), current: text("current") }));
    }
    Err(Answer::Failed(Failure::Refused(failure_words(failed))))
}

/// A failure of Sonora's as a sentence.
fn failure_words(failed: &Value) -> String {
    let named = |key: &str| failed.get(key).and_then(Value::as_str).map(str::to_string);
    if let Some(s) = failed.as_str() {
        return match s {
            "malformed" => "Sonora didn't understand the request".into(),
            "unsupported" => "Sonora can't do that for this track".into(),
            "no-current-track" => "nothing is playing in Sonora".into(),
            "missing-track-id" => "Sonora has no id for this track".into(),
            "busy" => "Sonora is busy with that already".into(),
            "favorite-update-failed" => "Sonora couldn't save the like".into(),
            other => format!("Sonora refused it ({other})"),
        };
    }
    if let Some(link) = named("unqueueable") {
        return format!("Sonora can't queue {link}");
    }
    if let Some(path) = named("unreadable") {
        return format!("Sonora can't read {path}");
    }
    if let Some(what) = named("unfetched") {
        return format!("Sonora couldn't fetch {what}");
    }
    if let Some(what) = named("nothing-found") {
        return format!("Sonora found nothing for \"{what}\"");
    }
    if let Some(provider) = named("unknown-provider") {
        return format!("Sonora doesn't know the provider {provider}");
    }
    if let Some(provider) = named("no-account").or_else(|| named("sign-in-failed")) {
        return format!("Sonora isn't signed in to {provider}");
    }
    format!("Sonora refused it ({failed})")
}

/// The request line out, the reply line in.
fn exchange(envelope: &Value, wait: Duration) -> Result<Value, Failure> {
    let line = format!("{envelope}\n");
    let (tx, rx) = std::sync::mpsc::channel();
    // (A pipe read cannot time out on its own: the exchange runs on a thread of its own, which
    // ends when Sonora answers or hangs up, whatever happened to the wait.)
    std::thread::Builder::new()
        .name("jai-sonora".into())
        .spawn(move || {
            let result = (|| {
                let mut stream = socket_open().map_err(|_| Failure::Away)?;
                stream.write_all(line.as_bytes()).map_err(|_| Failure::Away)?;
                stream.flush().map_err(|_| Failure::Away)?;
                let mut reply = String::new();
                BufReader::new(stream).read_line(&mut reply).map_err(|_| Failure::Away)?;
                serde_json::from_str::<Value>(reply.trim()).map_err(|_| Failure::Refused("Sonora's answer was cut off".into()))
            })();
            let _ = tx.send(result);
        })
        .map_err(|_| Failure::Away)?;
    rx.recv_timeout(wait).unwrap_or(Err(Failure::Slow))
}

#[cfg(windows)]
fn socket_open() -> std::io::Result<std::fs::File> {
    const PIPE: &str = r"\\.\pipe\sonora.sock";
    const PIPE_BUSY: i32 = 231;
    let mut tries = 0;
    loop {
        match std::fs::OpenOptions::new().read(true).write(true).open(PIPE) {
            // (Every instance of the pipe is serving another client this moment.)
            Err(e) if e.raw_os_error() == Some(PIPE_BUSY) && tries < 25 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(20));
            }
            other => return other,
        }
    }
}

#[cfg(not(windows))]
fn socket_open() -> std::io::Result<std::os::unix::net::UnixStream> {
    let mut last = std::io::Error::new(std::io::ErrorKind::NotFound, "no Sonora socket");
    for path in socket_paths() {
        match std::os::unix::net::UnixStream::connect(&path) {
            Ok(stream) => return Ok(stream),
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// Where a Sonora on Linux keeps its socket: the runtime folder, a Flatpak's own folder in it,
/// else its cache folder (upstream `crates/sonora/src/single.rs`, `private_dir`).
#[cfg(not(windows))]
fn socket_paths() -> Vec<std::path::PathBuf> {
    use std::path::PathBuf;
    let mut out = Vec::new();
    if let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR").filter(|d| !d.is_empty()).map(PathBuf::from) {
        out.push(runtime.join("sonora.sock"));
        if let Ok(apps) = std::fs::read_dir(runtime.join("app")) {
            out.extend(apps.flatten().map(|app| app.path().join("sonora.sock")).filter(|p| p.exists()));
        }
    }
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        out.push(home.join(".cache/sonora/sonora.sock"));
    }
    out
}

// ------------------------------------------------------------------------- requests ----

/// `{"playback": …}`: play, pause, toggle, next, previous, current-track.
pub fn playback(op: &str) -> Value {
    json!({ "playback": op })
}

/// Seeking: to a second, by seconds (negative is back), or to a percentage of the track.
pub enum Seek {
    To(u64),
    By(i64),
    Percent(u8),
}

pub fn seek(how: Seek) -> Value {
    match how {
        Seek::To(s) => json!({ "playback": { "seek-time": { "to": s } } }),
        Seek::By(s) => json!({ "playback": { "seek-time": { "by": s } } }),
        Seek::Percent(p) => json!({ "playback": { "seek": p.min(100) } }),
    }
}

/// A switch of Sonora's (`mute`, `shuffle`: on, off, toggle; `repeat`: off, all, one; `like`:
/// on, off, toggle); `None` reads it.
pub fn switch(name: &str, to: Option<&str>) -> Value {
    if name == "like" {
        return json!({ "like": to });
    }
    let mut op = serde_json::Map::new();
    op.insert(name.to_string(), to.map_or(Value::Null, |t| Value::String(t.into())));
    json!({ "playback": op })
}

/// What a queue order carries: a provider link, a file, or the best hit of a search on Sonora's
/// provider (`kind`: song, album, artist, playlist).
pub enum Item {
    Link(String),
    Path(String),
    Search { text: String, kind: &'static str },
}

impl Item {
    fn wire(&self) -> Value {
        match self {
            Item::Link(link) => json!({ "link": link }),
            Item::Path(path) => json!({ "path": path }),
            Item::Search { text, kind } => json!({ "search": { "text": text, "kind": kind } }),
        }
    }
}

/// Where queued items go: `play` (right now, the queue kept after them), `play-next` (after
/// the song that is playing), `add` (after what was queued by hand).
pub fn queue(place: &str, items: &[Item]) -> Value {
    let items: Vec<Value> = items.iter().map(Item::wire).collect();
    let mut order = serde_json::Map::new();
    order.insert(place.to_string(), Value::Array(items));
    json!({ "queue": order })
}

pub fn queue_snapshot() -> Value {
    json!({ "queue": "snapshot" })
}

/// Switches Sonora to a provider (its slug: "spotify", "youtube" …).
pub fn provider(slug: &str) -> Value {
    json!({ "provider": { "current": slug } })
}

/// The share link of a `spotify:` URI the library keeps ("spotify:playlist:ID" →
/// "https://open.spotify.com/playlist/ID"); a link is kept as it is.
pub fn link_of(uri: &str) -> Option<String> {
    if uri.starts_with("https://") {
        return Some(uri.to_string());
    }
    let mut parts = uri.split(':');
    match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some("spotify"), Some(kind @ ("track" | "album" | "playlist" | "artist")), Some(id), None) if !id.is_empty() && id.chars().all(char::is_alphanumeric) => {
            Some(format!("https://open.spotify.com/{kind}/{id}"))
        }
        _ => None,
    }
}

/// What JAI keeps for an item of Sonora's library of `provider` (`kind`: track, album, playlist,
/// artist): a Spotify URI, else that provider's link as Sonora reads it (upstream
/// `crates/music/src/<provider>/links.rs`). None for a provider without links (a server of
/// Sir's own, local files) or an id no link can carry.
pub fn item_uri(provider: &str, kind: &str, id: &str) -> Option<String> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)) {
        return None;
    }
    Some(match (provider, kind) {
        ("spotify", _) => format!("spotify:{kind}:{id}"),
        ("youtube", "playlist") => format!("https://music.youtube.com/playlist?list={id}"),
        ("youtube", "track") => format!("https://music.youtube.com/watch?v={id}"),
        ("youtube", "album") => format!("https://music.youtube.com/browse/{id}"),
        ("youtube", _) => format!("https://music.youtube.com/channel/{id}"),
        ("deezer", _) => format!("https://www.deezer.com/{kind}/{id}"),
        ("tidal", _) => format!("https://tidal.com/browse/{kind}/{id}"),
        ("apple", "track") => format!("https://music.apple.com/song/{id}"),
        ("apple", _) => format!("https://music.apple.com/{kind}/{id}"),
        _ => return None,
    })
}

/// A search on Sonora's current provider: its best `limit` hits of `kind` (song, album, artist,
/// playlist), each with the link a queue order or a hand-off takes.
pub fn search(text: &str, kind: &str, limit: u16) -> Value {
    json!({ "search": { "text": text, "kind": kind, "limit": limit } })
}

// ------------------------------------------------------------------------- answers ----

/// "Highway to Hell by AC/DC (playing, 1:12 of 3:28, liked)" from `current-track`'s value.
pub fn describe_current(value: &Value) -> Option<String> {
    let current = value.get("current")?;
    if current.is_null() {
        return None;
    }
    let track = &current["track"];
    let title = track["title"].as_str().unwrap_or("").trim();
    if title.is_empty() {
        return None;
    }
    let artists: Vec<&str> = track["artists"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
    let mut said = if artists.is_empty() { title.to_string() } else { format!("{title} by {}", artists.join(", ")) };
    let mut notes = vec![current["state"].as_str().unwrap_or("playing").to_string()];
    if let (Some(at), Some(length)) = (current["position"].as_f64(), track["duration"].as_f64()) {
        notes.push(format!("{} of {}", clock(at), clock(length)));
    }
    if current["liked"].as_bool() == Some(true) {
        notes.push("liked".into());
    }
    if let Some(name) = current["origin"]["name"].as_str().filter(|n| !n.is_empty()) {
        notes.push(format!("from {name}"));
    }
    said.push_str(&format!(" ({})", notes.join(", ")));
    Some(said)
}

/// The queue in a sentence: what plays now and the next few.
pub fn describe_queue(value: &Value, shown: usize) -> String {
    let q = &value["queue"];
    let name = |entry: &Value| {
        let t = &entry["track"];
        let title = t["title"].as_str().unwrap_or("?");
        match t["artists"].as_array().and_then(|a| a.first()).and_then(Value::as_str) {
            Some(by) => format!("{title} by {by}"),
            None => title.to_string(),
        }
    };
    let upcoming: Vec<&Value> = q["upcoming"].as_array().map(|a| a.iter().collect()).unwrap_or_default();
    let now = q.get("current").filter(|c| !c.is_null()).map(|c| format!("Now: {}.", name(c))).unwrap_or_else(|| "Nothing is playing.".into());
    if upcoming.is_empty() {
        return format!("{now} Nothing is queued after it.");
    }
    let next: Vec<String> = upcoming.iter().take(shown).map(|e| name(e)).collect();
    let more = upcoming.len().saturating_sub(shown);
    let more = match (more, q["truncated"].as_bool() == Some(true)) {
        (0, false) => String::new(),
        (n, false) => format!(", and {n} more"),
        (_, true) => ", and more after them".to_string(),
    };
    format!("{now} Next: {}{more}.", next.join("; "))
}

fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0).round() as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

// ------------------------------------------------------------------ the page's own Play ----

/// What Sonora's Play button reads in each of its languages (upstream `assets/i18n/*/common.ftl`,
/// `common-play`).
const PLAY: &[&str] = &["Play", "Spielen", "Přehrát", "Reproducir", "Lire", "Putar", "Riproduci", "再生", "재생", "Odtwórz", "Tocar", "Играть", "Luaj", "Çal", "Відтворити", "Phát", "播放"];

/// One piece of Sonora's window as it describes itself to the system's accessibility interface
/// (a button with what it reads and whether it is a good deal wider than high).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Piece {
    Text(String),
    Button(String, bool),
    Other,
}

/// A button's shape from its size on screen: the page's Play button is a word in a frame; the
/// player's own and the ones beside the lists in the sidebar are round.
fn wide(width: i32, height: i32) -> bool {
    height > 0 && width * 10 >= height * 16
}

/// The Play button of a list's page among the window's pieces, in their order: the first wide
/// button that reads "Play" after the page's title, a text that is the list's name. (The
/// list's name under the player is followed by round buttons, and in the sidebar it is a
/// button itself.)
pub(crate) fn play_button(pieces: &[Piece], list: &str) -> Option<usize> {
    let titles = pieces.iter().enumerate().filter(|(_, p)| matches!(p, Piece::Text(text) if text.trim() == list.trim())).map(|(at, _)| at);
    titles.into_iter().find_map(|at| {
        // (Between the title and its button stand a few lines: who made it, how many songs.)
        pieces[at + 1..].iter().take(12).position(|p| matches!(p, Piece::Button(name, true) if PLAY.contains(&name.trim()))).map(|after| at + 1 + after)
    })
}

/// Presses the Play button of the page Sonora shows for the list `name` (the page it opens
/// when it is handed that list's link). It is the one thing Sonora's remote control has no
/// request for: a list it is told to play is queued by hand (upstream `control.rs`:
/// `Place::Now` inserts), so shuffle cannot mix it; the page's button plays it as the list it
/// is. Sonora describes its window to the accessibility interface, and the button is invoked
/// there: no key is pressed (its arrow keys are the volume), the mouse stays where it is and
/// the window need not be in front. Err: the page does not show the list (yet).
#[cfg(windows)]
pub fn press_play(name: &str) -> Result<(), String> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
    use windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationInvokePattern, TreeScope_Descendants, UIA_ButtonControlTypeId, UIA_InvokePatternId, UIA_TextControlTypeId};
    if crate::platform::hands_off() {
        return Err("Sonora is left alone in a test".into());
    }
    let window = crate::win32::app_windows().into_iter().find(|w| w.process.eq_ignore_ascii_case("sonora") && !w.title.trim().is_empty()).ok_or("Sonora has no window")?;
    let said = |e: windows::core::Error| format!("Sonora's window could not be read: {e}");
    // SAFETY: COM calls on this thread, every result checked; the interfaces free themselves.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let automation: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).map_err(said)?;
        let all = automation.ElementFromHandle(HWND(window.hwnd)).map_err(said)?.FindAll(TreeScope_Descendants, &automation.CreateTrueCondition().map_err(said)?).map_err(said)?;
        let elements: Vec<IUIAutomationElement> = (0..all.Length().map_err(said)?).filter_map(|i| all.GetElement(i).ok()).collect();
        let pieces: Vec<Piece> = elements
            .iter()
            .map(|element| {
                let text = element.CurrentName().map(|name| name.to_string()).unwrap_or_default();
                match element.CurrentControlType() {
                    Ok(kind) if kind == UIA_TextControlTypeId => Piece::Text(text),
                    Ok(kind) if kind == UIA_ButtonControlTypeId => Piece::Button(text, element.CurrentBoundingRectangle().is_ok_and(|r| wide(r.right - r.left, r.bottom - r.top))),
                    _ => Piece::Other,
                }
            })
            .collect();
        let at = play_button(&pieces, name).ok_or_else(|| format!("Sonora's page does not show \"{name}\" with its Play button"))?;
        elements[at].GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId).and_then(|button| button.Invoke()).map_err(said)
    }
}

/// The same on Linux, over the desktop's accessibility bus (AT-SPI): Sonora's pieces are read
/// from its tree there, and the button's first action is its press.
#[cfg(not(windows))]
pub fn press_play(name: &str) -> Result<(), String> {
    use zbus::blocking::{connection::Builder, Connection, Proxy};
    use zbus::zvariant::OwnedObjectPath;
    /// A piece on the bus: the program's name there, and the piece's path.
    type Ref = (String, OwnedObjectPath);
    // AT-SPI's roles: a push button; a label, static text, a heading, text, a paragraph.
    const BUTTON: u32 = 43;
    const TEXTS: [u32; 5] = [29, 116, 83, 61, 73];
    if crate::platform::hands_off() {
        return Err("Sonora is left alone in a test".into());
    }
    let said = |e: zbus::Error| format!("Sonora's window could not be read: {e}");
    // The accessibility bus is one of its own; the session bus tells where it is.
    let session = Connection::session().map_err(said)?;
    let address: String = Proxy::new(&session, "org.a11y.Bus", "/org/a11y/bus", "org.a11y.Bus").and_then(|bus| bus.call("GetAddress", &())).map_err(said)?;
    let bus = Builder::address(address.as_str()).and_then(|builder| builder.build()).map_err(said)?;
    let piece = |of: &Ref| Proxy::new(&bus, of.0.clone(), of.1.clone(), "org.a11y.atspi.Accessible");
    let children = |of: &Ref| -> Vec<Ref> { piece(of).and_then(|p| p.call("GetChildren", &())).unwrap_or_default() };
    let named = |of: &Ref| -> String { piece(of).and_then(|p| p.get_property("Name")).unwrap_or_default() };
    let root: Ref = ("org.a11y.atspi.Registry".to_string(), OwnedObjectPath::try_from("/org/a11y/atspi/accessible/root").map_err(|e| e.to_string())?);
    // (Sonora among the programs there by its process, none of them asked a thing: a program
    // asked wakes its accessibility.)
    let dbus = Proxy::new(&bus, "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus").map_err(said)?;
    let is_sonora = |program: &Ref| {
        let pid = dbus.call::<_, _, u32>("GetConnectionUnixProcessID", &(program.0.as_str(),));
        pid.ok().and_then(|pid| std::fs::read_to_string(format!("/proc/{pid}/comm")).ok()).is_some_and(|name| name.trim() == "sonora")
    };
    let sonora = children(&root).into_iter().find(is_sonora).ok_or(UNDESCRIBED)?;
    // Its pieces in their order (depth first, as the window reads from top to bottom).
    let (mut refs, mut pieces, mut open) = (Vec::new(), Vec::new(), vec![sonora]);
    while let Some(at) = open.pop().filter(|_| refs.len() < 5_000) {
        let role: u32 = piece(&at).and_then(|p| p.call("GetRole", &())).unwrap_or(0);
        let piece = match role {
            BUTTON => {
                // (Its place and size on the screen: x, y, width, height.)
                let size: (i32, i32, i32, i32) = Proxy::new(&bus, at.0.clone(), at.1.clone(), "org.a11y.atspi.Component").and_then(|c| c.call("GetExtents", &(0u32,))).unwrap_or_default();
                Piece::Button(named(&at), wide(size.2, size.3))
            }
            role if TEXTS.contains(&role) => Piece::Text(named(&at)),
            _ => Piece::Other,
        };
        let play = matches!(&piece, Piece::Button(label, true) if PLAY.contains(&label.trim()));
        pieces.push(piece);
        open.extend(children(&at).into_iter().rev());
        refs.push(at);
        // (The page's button stands above its rows, each a few pieces: the walk ends at it.)
        if play && play_button(&pieces, name).is_some() {
            break;
        }
    }
    let at = play_button(&pieces, name).ok_or_else(|| format!("Sonora's page does not show \"{name}\" with its Play button"))?;
    let pressed: bool = Proxy::new(&bus, refs[at].0.clone(), refs[at].1.clone(), "org.a11y.atspi.Action").and_then(|button| button.call("DoAction", &(0i32,))).map_err(said)?;
    pressed.then_some(()).ok_or_else(|| "Sonora did not take the press of its Play button".to_string())
}

/// Switches the desktop's accessibility on or off (`org.a11y.Status.IsEnabled`) and says
/// whether it was on. Sonora shows itself on the accessibility bus only while it is on (within
/// half a second, live on 2026-12-07), and KDE has it off but for a screen reader: it is on only
/// for the press of a page's Play (Sir, 2026-12-07: "Accessibility for 1 s"). KDE's own
/// programs and Firefox, once on the bus, stay listed there until they restart, answering
/// only when asked. Windows' UI Automation needs no switch.
#[cfg(windows)]
pub fn accessibility(_on: bool) -> Result<bool, String> {
    Ok(true)
}

#[cfg(not(windows))]
pub fn accessibility(on: bool) -> Result<bool, String> {
    if crate::platform::hands_off() {
        return Err("the desktop is left alone in a test".into());
    }
    let said = |e: zbus::Error| format!("the desktop's accessibility could not be switched: {e}");
    let session = zbus::blocking::Connection::session().map_err(said)?;
    let status = zbus::blocking::Proxy::new(&session, "org.a11y.Bus", "/org/a11y/bus", "org.a11y.Status").map_err(said)?;
    let was: bool = status.get_property("IsEnabled").map_err(said)?;
    if was != on {
        status.set_property("IsEnabled", on).map_err(|e| said(e.into()))?;
    }
    Ok(was)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sonora's window as it described itself on 2026-12-01 (0.51, the page of a playlist open,
    /// two lists pinned in the sidebar, a song of another list playing): the page's Play button
    /// is found by its title, never the sidebar's small ones, the cover or the player's own.
    #[test]
    fn the_pages_own_play_button_is_found_by_its_title() {
        let text = |s: &str| Piece::Text(s.to_string());
        // (A word in a frame, 93 by 32; a round one, 36 by 36.)
        let (word, round) = (|s: &str| Piece::Button(s.to_string(), wide(93, 32)), |s: &str| Piece::Button(s.to_string(), wide(36, 36)));
        let window = vec![
            round("Toggle sidebar"), round("Back"), word("Playlists"), word("Pinned"),
            word("Road Trip"), round("Play"), word("Evening"), round("Play"),
            round("View cover"), text("Playlist"), text("Road Trip"), text("60 songs"), text("3h 29m"), word("Play"), round("Shuffle"),
            Piece::Other, text("Some Song"), text("Some Band"), text("Evening"), round("Previous"), round("Play"), round("Next"),
        ];
        assert_eq!(play_button(&window, "Road Trip"), Some(13));
        // A list the page does not show: nothing is pressed (its name under the player is the
        // playing song's list, and the round button after it would resume that song).
        assert_eq!(play_button(&window, "Evening"), None);
        assert_eq!(play_button(&window, "Morning"), None);
        // In Sonora's other languages the button reads otherwise; while the list plays it reads
        // "Pause", and is left alone.
        let german: Vec<Piece> = window.iter().map(|p| if *p == word("Play") { word("Spielen") } else { p.clone() }).collect();
        assert_eq!(play_button(&german, "Road Trip"), Some(13));
        let playing: Vec<Piece> = window.iter().enumerate().map(|(at, p)| if at == 13 { word("Pause") } else { p.clone() }).collect();
        assert_eq!(play_button(&playing, "Road Trip"), None);
        assert!(wide(93, 32) && !wide(36, 36) && !wide(170, 0));
    }

    /// Every request as Sonora 0.50's `cli::commands::Request` reads it (serde, kebab-case,
    /// externally tagged; upstream `crates/cli/src/commands.rs`).
    #[test]
    fn requests_are_written_as_sonora_reads_them() {
        let is = |request: Value, wire: &str| assert_eq!(request, serde_json::from_str::<Value>(wire).unwrap(), "{wire}");
        is(playback("next"), r#"{"playback":"next"}"#);
        is(seek(Seek::To(90)), r#"{"playback":{"seek-time":{"to":90}}}"#);
        is(seek(Seek::By(-10)), r#"{"playback":{"seek-time":{"by":-10}}}"#);
        is(seek(Seek::Percent(150)), r#"{"playback":{"seek":100}}"#);
        is(switch("shuffle", Some("toggle")), r#"{"playback":{"shuffle":"toggle"}}"#);
        is(switch("repeat", Some("one")), r#"{"playback":{"repeat":"one"}}"#);
        is(switch("like", Some("on")), r#"{"like":"on"}"#);
        is(switch("mute", None), r#"{"playback":{"mute":null}}"#);
        is(queue("play-next", &[Item::Search { text: "highway to hell".into(), kind: "song" }]), r#"{"queue":{"play-next":[{"search":{"text":"highway to hell","kind":"song"}}]}}"#);
        is(queue("add", &[Item::Link("https://open.spotify.com/track/abc".into())]), r#"{"queue":{"add":[{"link":"https://open.spotify.com/track/abc"}]}}"#);
        is(queue("play", &[Item::Search { text: "Road Trip".into(), kind: "playlist" }]), r#"{"queue":{"play":[{"search":{"text":"Road Trip","kind":"playlist"}}]}}"#);
        is(queue("add", &[Item::Path(r"C:\Music\a.flac".into())]), r#"{"queue":{"add":[{"path":"C:\\Music\\a.flac"}]}}"#);
        is(queue_snapshot(), r#"{"queue":"snapshot"}"#);
        is(switch("shuffle", Some("off")), r#"{"playback":{"shuffle":"off"}}"#);
        is(seek(Seek::Percent(100)), r#"{"playback":{"seek":100}}"#);
        is(provider("spotify"), r#"{"provider":{"current":"spotify"}}"#);
        is(search("Lofi Beats", "playlist", 1), r#"{"search":{"text":"Lofi Beats","kind":"playlist","limit":1}}"#);
        // The envelope: version 2, the body under "body".
        is(json!({ "v": VERSION, "body": playback("toggle") }), r#"{"v":2,"body":{"playback":"toggle"}}"#);
    }

    #[test]
    fn library_uris_become_the_links_sonora_queues() {
        assert_eq!(link_of("spotify:playlist:ExamplePlaylistId00000").as_deref(), Some("https://open.spotify.com/playlist/ExamplePlaylistId00000"));
        assert_eq!(link_of("spotify:track:08onVqQ8YicJ98Ycm1qoLf").as_deref(), Some("https://open.spotify.com/track/08onVqQ8YicJ98Ycm1qoLf"));
        assert_eq!(link_of("https://open.spotify.com/album/x").as_deref(), Some("https://open.spotify.com/album/x"));
        assert_eq!(link_of("spotify:user:max:playlist:x"), None);
        assert_eq!(link_of("sonora-local:C:/x.m3u:Road Trip"), None);
    }

    /// Every provider's library item becomes the link its own `links.rs` reads back as the same
    /// kind and id (Sir, 2026-11-27: "regardless of what you have connected to Sonora").
    #[test]
    fn every_providers_items_become_links_sonora_reads() {
        assert_eq!(item_uri("spotify", "playlist", "ExamplePlaylistId00000").as_deref(), Some("spotify:playlist:ExamplePlaylistId00000"));
        assert_eq!(item_uri("youtube", "playlist", "PLexample_list-1").as_deref(), Some("https://music.youtube.com/playlist?list=PLexample_list-1"));
        assert_eq!(item_uri("youtube", "track", "dQw4w9WgXcQ").as_deref(), Some("https://music.youtube.com/watch?v=dQw4w9WgXcQ"));
        assert_eq!(item_uri("youtube", "album", "MPREb_example").as_deref(), Some("https://music.youtube.com/browse/MPREb_example"));
        assert_eq!(item_uri("youtube", "artist", "UCexample").as_deref(), Some("https://music.youtube.com/channel/UCexample"));
        assert_eq!(item_uri("deezer", "playlist", "12345").as_deref(), Some("https://www.deezer.com/playlist/12345"));
        assert_eq!(item_uri("tidal", "album", "12345").as_deref(), Some("https://tidal.com/browse/album/12345"));
        assert_eq!(item_uri("apple", "track", "12345").as_deref(), Some("https://music.apple.com/song/12345"));
        assert_eq!(item_uri("apple", "playlist", "pl.u-example").as_deref(), Some("https://music.apple.com/playlist/pl.u-example"));
        // Every link but Spotify's is handed over as it is.
        assert_eq!(link_of(&item_uri("deezer", "album", "12345").unwrap()).as_deref(), Some("https://www.deezer.com/album/12345"));
        assert_eq!(item_uri("subsonic", "playlist", "abc"), None, "a server of his own has no link");
        assert_eq!(item_uri("youtube", "playlist", "x&y=1"), None, "an id that would break the link");
        assert_eq!(item_uri("spotify", "track", ""), None);
    }

    /// Sonora's answers (upstream `crates/cli/src/wire.rs`) read back.
    #[test]
    fn answers_and_failures_are_read() {
        let reply = |body: &str| serde_json::from_str::<Value>(&format!(r#"{{"v":2,"body":{body}}}"#)).unwrap();
        assert_eq!(answer(&reply(r#""done""#)).ok(), Some(Value::String("done".into())));
        assert_eq!(answer(&reply(r#"{"value":{"volume":80}}"#)).ok(), Some(json!({"volume": 80})));
        assert!(matches!(answer(&reply(r#"{"failed":{"version":3}}"#)), Err(Answer::Version(3))));
        let refused = |body: &str| match answer(&reply(body)) {
            Err(Answer::Failed(f)) => f.to_string(),
            _ => String::new(),
        };
        assert_eq!(refused(r#"{"failed":"no-current-track"}"#), "nothing is playing in Sonora");
        assert_eq!(refused(r#"{"failed":{"nothing-found":"xyzzy"}}"#), "Sonora found nothing for \"xyzzy\"");
        assert_eq!(refused(r#"{"failed":{"other-provider":{"link":"Spotify","current":"Deezer"}}}"#), "that is Spotify's and Sonora is on Deezer");
        assert_eq!(refused(r#"{"failed":"signed-out"}"#), "Sonora isn't signed in to its music provider");
    }

    #[test]
    fn what_plays_and_what_comes_are_said() {
        let current = json!({"current": {"state": "playing", "track": {"id": "x", "title": "Highway to Hell", "artists": ["AC/DC"], "album": "Highway to Hell", "cover": null, "duration": 208},
            "position": 72, "volume": 80, "shuffle": false, "repeat": "off", "provider": "spotify", "liked": true, "origin": {"kind": "playlist", "id": "p", "name": "Jays Rock"}}});
        assert_eq!(describe_current(&current).as_deref(), Some("Highway to Hell by AC/DC (playing, 1:12 of 3:28, liked, from Jays Rock)"));
        assert_eq!(describe_current(&json!({"current": null})), None);
        let track = |title: &str, by: &str| json!({"track": {"title": title, "artists": [by]}, "kind": "queued"});
        let q = json!({"queue": {"previous": [], "current": track("Urgent", "Foreigner"), "upcoming": [track("Back In Black", "AC/DC"), track("Thunderstruck", "AC/DC"), track("Hells Bells", "AC/DC")], "truncated": false}});
        assert_eq!(describe_queue(&q, 2), "Now: Urgent by Foreigner. Next: Back In Black by AC/DC; Thunderstruck by AC/DC, and 1 more.");
        let empty = json!({"queue": {"previous": [], "current": null, "upcoming": [], "truncated": false}});
        assert_eq!(describe_queue(&empty, 3), "Nothing is playing. Nothing is queued after it.");
    }

    /// Nothing reaches the real Sonora from a test.
    #[test]
    fn a_test_never_reaches_the_real_sonora() {
        assert_eq!(ask(&playback("next"), QUICK), Err(Failure::Away));
    }
}
