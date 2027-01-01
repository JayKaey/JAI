//! The music through the TV's own player for the home network (DLNA), as a radio station's: without his page in the TV's
//! browser, which some TVs open for nobody. He names the player an address (`satellite`: `/tv/sound`), and it fetches
//! from there what the PC plays, until it is taken off the TV or Sir leaves it with the TV's remote.

use crate::screen_recorder as recorder;
use crate::tools::ToolContext;
use crate::tv::{upnp, Tv};
use serde_json::json;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use tracing::{info, warn};

/// A form the sound may go there in. No two makes of TV take the same.
struct Way {
    name: &'static str,
    kind: &'static str,
    /// What DLNA calls it, where it has a name for it.
    profile: &'static str,
    /// How ffmpeg makes it.
    made: &'static str,
    /// Whether it is given a length, as some players want of everything (a hundred gigabytes: it never gets there).
    length: bool,
}

const MP3: &str = "-c:a libmp3lame -b:a 320k -write_xing 0 -id3v2_version 0 -flush_packets 1 -f mp3 pipe:1";
/// The likeliest first, before them those a TV names itself; what it took is tried first the next time.
const WAYS: [Way; 5] = [
    Way { name: "sound.mp3", kind: "audio/mpeg", profile: "DLNA.ORG_PN=MP3;", made: MP3, length: false },
    Way { name: "radio.mp3", kind: "audio/mpeg", profile: "DLNA.ORG_PN=MP3;", made: MP3, length: true },
    Way { name: "sound.wav", kind: "audio/wav", profile: "", made: "-c:a pcm_s16le -ar 44100 -flush_packets 1 -f wav pipe:1", length: true },
    Way { name: "sound.lpcm", kind: "audio/L16;rate=44100;channels=2", profile: "DLNA.ORG_PN=LPCM;", made: "-c:a pcm_s16be -ar 44100 -flush_packets 1 -f s16be pipe:1", length: true },
    Way { name: "sound.mp4", kind: "video/mp4", profile: "", made: recorder::LIVE, length: false },
];

struct Radio {
    key: String,
    way: usize,
    stop: Arc<AtomicBool>,
    /// How many lines the player has open to it, and since when it has none.
    lines: usize,
    left: Instant,
}

static RADIO: Mutex<Option<Radio>> = Mutex::new(None);
/// Goes up with every stop: a start that still tries its ways tries no more.
static STOPS: AtomicU64 = AtomicU64::new(0);
/// One start at a time: a second order waits for what the first one finds.
static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn lock() -> MutexGuard<'static, Option<Radio>> {
    RADIO.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether the TV's player has the music.
pub fn on() -> bool {
    lock().is_some()
}

/// Whether it was told to stop since `stops` was read.
fn called_off(stops: u64) -> bool {
    STOPS.load(Ordering::Acquire) != stops
}

/// Whether `key` opens the sound.
pub fn holds(key: &str) -> bool {
    !key.is_empty() && lock().as_ref().is_some_and(|radio| radio.key == key)
}

/// After a restart (`goes_on`) the TV has the music again. (Switched off meanwhile, it stays off.)
pub fn take_up(ctx: &ToolContext) {
    let ctx = ctx.clone();
    tokio::spawn(async move {
        if crate::tv::is_on().await {
            let taken = start(&ctx).await;
            info!("[TV] The music goes on there: {taken:?}");
        }
    });
}

/// What the PC plays goes to the TV's player. False: this TV's player takes none of it.
pub async fn start(ctx: &ToolContext) -> Result<bool, String> {
    let port = ctx.config.read(|c| c.satellite.port);
    let stops = STOPS.load(Ordering::Acquire);
    let _one = ONE.lock().await;
    if lock().as_ref().is_some_and(|radio| radio.lines > 0) {
        // (Paused with the TV's own remote, it goes on.)
        if let Some(tv) = crate::tv::known() {
            let _ = upnp(&tv, "AVTransport", "Play", "<Speed>1</Speed>").await;
        }
        return Ok(true);
    }
    if !ctx.config.read(|c| c.satellite.enabled) || crate::worldwide_tunnel::shut_out(port) {
        return Ok(false);
    }
    let slept = !crate::tv::is_on().await;
    let tv = crate::tv::awake(ctx.pim.config().vault()).await?;
    // (Its player wakes after the rest of it.)
    for _ in 0..if slept { 15 } else { 0 } {
        if upnp(&tv, "AVTransport", "GetTransportInfo", "").await.is_ok() {
            break;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    let takes = upnp(&tv, "ConnectionManager", "GetProtocolInfo", "").await.unwrap_or_default().to_lowercase();
    let mut sounds: Vec<&str> = takes.split(',').filter_map(|form| form.split(':').nth(2)).filter(|kind| kind.starts_with("audio")).collect();
    sounds.dedup();
    info!("[TV] Its player takes: {}", sounds.join(", "));
    let me = crate::tv::my_address(&tv);
    let known = crate::kit::get("tv", "player").and_then(|way| way.as_u64()).map(|way| way as usize);
    let mut ways: Vec<usize> = (0..WAYS.len()).collect();
    ways.sort_by_key(|way| (Some(*way) != known, !takes.contains(&format!(":{}", WAYS[*way].kind.split(';').next().unwrap_or("").to_lowercase()))));
    for way in ways {
        let key = crate::streamdeck_bridge::new_token();
        *lock() = Some(Radio { key: key.clone(), way, stop: Arc::default(), lines: 0, left: Instant::now() });
        let played = play(&tv, &WAYS[way], &format!("http://{me}:{port}/tv/{}?k={key}", WAYS[way].name), stops).await;
        info!("[TV] Its player and {}: {played:?}", WAYS[way].name);
        if called_off(stops) {
            // (What it was told last may have come after that stop.)
            drop(end());
            let _ = upnp(&tv, "AVTransport", "Stop", "").await;
            return Err("The music stays here, Sir.".into());
        }
        match played {
            Ok(()) => {
                let _ = crate::kit::put("tv", "player", &json!(way));
                tokio::spawn(until_left(key));
                return Ok(true);
            }
            Err(_) => drop(end()),
        }
    }
    Ok(false)
}

fn end() -> Option<Radio> {
    lock().take().inspect(|radio| radio.stop.store(true, Ordering::Release))
}

/// Takes the music off the TV. False: it wasn't there.
pub async fn stop() -> bool {
    STOPS.fetch_add(1, Ordering::AcqRel);
    let was = end().is_some();
    if let Some(tv) = crate::tv::known().filter(|_| was) {
        if let Err(e) = upnp(&tv, "AVTransport", "Stop", "").await {
            info!("[TV] Its player doesn't stop: {e}");
        }
    }
    was
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn features(way: &Way) -> String {
    format!("{}DLNA.ORG_OP=00;DLNA.ORG_CI=1;DLNA.ORG_FLAGS=01700000000000000000000000000000", way.profile)
}

/// Gives the player one of them, and waits until it plays: it fetches the sound, and says so for two seconds. (`stops`: as
/// for `called_off`.)
async fn play(tv: &Tv, way: &Way, url: &str, stops: u64) -> Result<(), String> {
    let class = if way.kind.starts_with("video") { "videoItem" } else { "audioItem.musicTrack" };
    let about = format!(
        "<DIDL-Lite xmlns=\"urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:upnp=\"urn:schemas-upnp-org:metadata-1-0/upnp/\"><item id=\"0\" parentID=\"-1\" restricted=\"1\"><dc:title>Music from your PC</dc:title><dc:creator>J.A.I.</dc:creator><upnp:artist>J.A.I.</upnp:artist><upnp:class>object.item.{class}</upnp:class><res protocolInfo=\"http-get:*:{}:{}\">{}</res></item></DIDL-Lite>",
        way.kind, features(way), escaped(url),
    );
    upnp(tv, "AVTransport", "SetAVTransportURI", &format!("<CurrentURI>{}</CurrentURI><CurrentURIMetaData>{}</CurrentURIMetaData>", escaped(url), escaped(&about))).await?;
    // (Some want a moment to look at it first.)
    let mut plays = Err(String::new());
    for _ in 0..12 {
        plays = upnp(tv, "AVTransport", "Play", "<Speed>1</Speed>").await;
        if plays.is_ok() || called_off(stops) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    plays?;
    let (begun, mut since) = (Instant::now(), None);
    loop {
        tokio::time::sleep(Duration::from_millis(250)).await;
        if called_off(stops) {
            return Err("called off".into());
        }
        let state = upnp(tv, "AVTransport", "GetTransportInfo", "").await.ok().and_then(|answer| Some(answer.split_once("<CurrentTransportState>")?.1.split('<').next()?.to_string())).unwrap_or_default();
        let fetches = lock().as_ref().is_some_and(|radio| radio.lines > 0);
        if fetches && state == "PLAYING" {
            if since.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(2) {
                return Ok(());
            }
            continue;
        }
        since = None;
        // (One that fetches it may fill its store first; one that asks for nothing, or has stopped, plays none.)
        if begun.elapsed() > Duration::from_secs(if fetches && state != "STOPPED" { 25 } else { 8 }) {
            return Err(format!("it is {state}, not playing"));
        }
    }
}

/// Over when the player lets go of it for good: Sir left it with the TV's remote.
async fn until_left(key: String) {
    loop {
        tokio::time::sleep(Duration::from_secs(3)).await;
        let radio = lock();
        match radio.as_ref().filter(|radio| radio.key == key) {
            None => return,
            Some(radio) if radio.lines == 0 && radio.left.elapsed() > Duration::from_secs(20) => {}
            Some(_) => continue,
        }
        drop(radio);
        info!("[TV] Its player has left the music");
        drop(end());
        return;
    }
}

/// The sound for the player that asks for it, as long as it takes it.
pub async fn serve(mut player: tokio::net::TcpStream, method: &str, key: &str, range: Option<&str>) {
    let found = lock().as_ref().filter(|radio| radio.key == key).map(|radio| (radio.way, Arc::clone(&radio.stop)));
    let Some((way, stop)) = found else {
        let _ = player.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
        return;
    };
    let way = &WAYS[way];
    info!("[TV] Its player asks for {} ({method}{})", way.name, range.map(|range| format!(", {range}")).unwrap_or_default());
    // (A look at its end, for a title: there is none.)
    if range.and_then(|range| range.strip_prefix("bytes=")).is_some_and(|from| !from.starts_with("0-")) {
        let _ = player.write_all(b"HTTP/1.1 416 Range Not Satisfiable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
        return;
    }
    let length = if way.length { "Content-Length: 107374182400\r\n" } else { "" };
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {}\r\n{length}Accept-Ranges: none\r\ntransferMode.dlna.org: Streaming\r\ncontentFeatures.dlna.org: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        way.kind, features(way),
    );
    if player.write_all(head.as_bytes()).await.is_err() || method == "HEAD" {
        return;
    }
    let Ok(to) = player.into_std().and_then(|player| player.set_nonblocking(false).map(|()| player)) else { return };
    let line = |more: bool| {
        if let Some(radio) = lock().as_mut().filter(|radio| radio.key == key) {
            radio.lines = if more { radio.lines + 1 } else { radio.lines.saturating_sub(1) };
            radio.left = Instant::now();
        }
    };
    line(true);
    let ended = tokio::task::spawn_blocking(move || {
        let _ = to.set_write_timeout(Some(Duration::from_secs(30)));
        recorder::live(recorder::Target::Sound, way.made, &to, &stop)
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()));
    line(false);
    if let Err(e) = ended {
        warn!("[TV] The sound for its player broke off: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_stands_whole_inside_what_the_player_is_told() {
        assert_eq!(escaped("http://192.168.1.10:8443/tv/sound.mp3?k=a&b=\"<c>\""), "http://192.168.1.10:8443/tv/sound.mp3?k=a&amp;b=&quot;&lt;c&gt;&quot;");
        // (Each form is made to go on for ever, to the pipe.)
        assert!(WAYS.iter().all(|way| way.made.ends_with("pipe:1") && way.name.starts_with(if way.length && way.name.ends_with("mp3") { "radio" } else { "sound" })));
        assert!(!holds("") && !holds("abc") && !on());
        *lock() = Some(Radio { key: "abc".into(), way: 0, stop: Arc::default(), lines: 0, left: Instant::now() });
        assert!(holds("abc") && !holds("") && on());
        assert!(end().is_some_and(|radio| radio.stop.load(Ordering::Acquire)) && !on());
    }

    #[tokio::test]
    async fn a_stop_ends_a_try_at_once() {
        let door = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let tv = Tv { ip: door.local_addr().unwrap().to_string(), ..Tv::default() };
        // (A player that says yes to everything and fetches nothing: it is waited for for eight seconds.)
        tokio::spawn(async move {
            while let Ok((mut line, _)) = door.accept().await {
                let (mut asked, mut part) = (Vec::new(), [0; 4096]);
                while !asked.ends_with(b"Envelope>") {
                    match tokio::io::AsyncReadExt::read(&mut line, &mut part).await {
                        Ok(n) if n > 0 => asked.extend(&part[..n]),
                        _ => break,
                    }
                }
                let says = "<CurrentTransportState>PLAYING</CurrentTransportState>";
                let _ = line.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{says}", says.len()).as_bytes()).await;
            }
        });
        let (begun, stops) = (Instant::now(), STOPS.load(Ordering::Acquire));
        let (played, _) = tokio::join!(play(&tv, &WAYS[0], "http://192.0.2.1/x", stops), async {
            tokio::time::sleep(Duration::from_millis(600)).await;
            STOPS.fetch_add(1, Ordering::AcqRel);
        });
        assert!(played.is_err() && begun.elapsed() < Duration::from_secs(5), "{played:?} after {:?}", begun.elapsed());
    }
}
