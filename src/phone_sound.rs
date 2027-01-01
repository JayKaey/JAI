//! What the PC plays, on Sir's phone (he, 2026-12-30: "I also want to be able to listen to the music and all trough my
//! phone"). His page there takes it as a radio station's sound (`satellite`: `/api/sound.mp3`), which a phone goes on
//! playing with its screen off; by word he tells the page to start or to stop.

use crate::crash_guard::lock;
use crate::pattern::{re, Regex};
use crate::tools::ToolContext;
use serde_json::{json, Value};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tracing::{info, warn};

pub const TOOL: &str = "phone_sound";
/// (Less than the TV gets: it may come over the mobile network, where an hour of it is 86 MB.)
const MP3: &str = "-c:a libmp3lame -b:a 192k -write_xing 0 -id3v2_version 0 -flush_packets 1 -f mp3 pipe:1";

/// When Sir's page last asked how things are: on his phone, and on his iPad.
static SEEN: Mutex<[Option<Instant>; 2]> = Mutex::new([None; 2]);

/// An iPad and any other tablet are one to him.
pub(crate) fn is_pad(at: &str) -> bool {
    matches!(at, "iPad" | "tablet")
}

/// `at`: what it stands on, as the page says it.
pub fn page_seen(at: &str) {
    if at != "computer" {
        lock(&SEEN)[usize::from(is_pad(at))] = Some(Instant::now());
    }
}

/// Whether it is open right now on his "phone", or on his "iPad".
pub fn page_open(on: &str) -> bool {
    lock(&SEEN)[usize::from(is_pad(on))].is_some_and(|at| at.elapsed() < Duration::from_secs(12))
}

/// Which of the two he means.
pub(crate) fn meant(text: &str) -> &'static str {
    static PAD: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:(?P<pad>ipad)|tablet)s?\b"));
    PAD.captures(text).map_or("phone", |c| if c.name("pad").is_some() { "iPad" } else { "tablet" })
}

/// "Let me listen on my phone", "put the music on my phone", "stop the sound on my phone". ("Play my music on my phone"
/// is the phone app's, `phone_link`; without the app it comes here all the same.)
pub fn command(text: &str) -> Option<Value> {
    fn rule(pattern: &str) -> Regex {
        const PHONE: &str = r"(?:on|to|onto|through|trough|over|via|from|auf|über) (?:my|the|this|mein|meinem|meinen|das|dem|diesem) (?:phone|iphone|mobile|smartphone|handy|telefon|ipad(?: pro| mini| air)?|tablet)(?:s? (?:speakers?|lautsprecher))?(?: please| too| as well| bitte)?";
        const SOUND: &str = concat!(
            r"(?:(?:(?:all )?(?:the|my|your|die|meine|den) )?(?:pcs? |computers? )?(?:music|musik|sounds?|audio|ton)(?: and (?:all|everything))?(?: (?:from|of|on|von|vom) (?:(?:the|my|meinem) )?(?:pc|computer))?",
            r"|(?:the|my|this|meinen|den) (?:pc|computer)|everything(?: (?:from|on) (?:the|my) (?:pc|computer))?|(?:whats|what is) (?:playing|on)(?: here| there)?)"
        );
        re(&format!("^(?:{pattern})$").replace("PHONE", PHONE).replace("SOUND", SOUND))
    }
    static ON: LazyLock<Regex> = LazyLock::new(|| {
        rule(concat!(
            r"(?:i (?:also )?(?:want|need|like|d like|would like) (?:to be able )?to |id like to |let me |(?:can|could|may) i )?(?:listen|hear|play)(?: in)?(?: to)? (?:SOUND )?PHONE",
            r"|(?:put|send|stream|route|move|bring|give me|transfer|switch|schicke?|lege?|leite|spiele?) SOUND (?:over )?PHONE|SOUND PHONE",
            r"|(?:lass mich|ich will|ich möchte|kann ich) (?:SOUND )?PHONE (?:an)?hören"
        ))
    });
    static OFF: LazyLock<Regex> = LazyLock::new(|| {
        rule(r"(?:stop|end|quit|turn off|switch off|mute|stopp|beende)(?: (?:listening|playing))?(?: to)?(?: SOUND)? PHONE")
    });
    // ("Stop listening on my phone", whoever does it: neither his ear nor the sound goes on there.)
    static DEAF: LazyLock<Regex> = LazyLock::new(|| {
        rule(r"(?:stop|quit|dont|do not|no longer) (?:listen(?:ing)?|hear(?:ing)?)(?: to)?(?: me| us)? PHONE(?: any ?more| any longer)?|(?:turn|switch) off (?:hands free|your ears?|listening) PHONE|hör(?:e)?(?: mir| uns)?(?: nicht| nicht mehr) PHONE(?: mehr)? zu")
    });
    // ("Listen through my phone": he is to hear Sir there. "Let me listen on my phone" is the other way round.)
    static EAR: LazyLock<Regex> = LazyLock::new(|| {
        rule(concat!(
            r"(?:(?:can|could|will|would) you |(?:i|we) (?:want|need|like|would like|d like) you to |you (?:can|should|may) )?(?:(?:please|also|always|just|start|begin|keep) )*(?:listen(?:ing)?|hear(?:ing)?)(?: to)?(?: me| us)?(?: (?:in the background|all the time|always|hands free))? PHONE(?: (?:in the background|all the time|always|hands free|from now on))*",
            r"|(?:turn|switch) on (?:hands free|your ears?|listening) PHONE|(?:hands free|your ears?) (?:on )?PHONE|(?:hör(?:e)?|kannst du) (?:(?:mir|uns|mich|auch|immer) )*PHONE (?:zu|mit|zuhören|mithören|hören)"
        ))
    });
    static AS_EAR: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:use|take|make|nimm|nutze?|benutze?) (?:my|the|this|mein|das|dieses) (?:phone|iphone|mobile|smartphone|handy|telefon|ipad|tablet) (?:as|als) (?:(?:a|an|your|the|dein|ein) )?(?:microphone|mic|mike|ears?|mikrofon|mikro|ohr)$"));
    let s = crate::intents::normalize_phrase(text).replace("hands-free", "hands free").replace("handsfree", "hands free");
    let mut call = if DEAF.is_match(&s) {
        json!({ "on": false, "ear": true })
    } else if OFF.is_match(&s) {
        json!({ "on": false })
    } else if EAR.is_match(&s) || AS_EAR.is_match(&s) {
        json!({ "on": true, "ear": true })
    } else if !ON.is_match(&s) {
        return None;
    } else if s.contains("musi") {
        // (Music asked for by its name starts, if none plays.)
        json!({ "on": true, "play": "the music" })
    } else {
        json!({ "on": true })
    };
    if is_pad(meant(&s)) {
        call["where"] = json!(meant(&s));
    }
    Some(call)
}

pub fn definition() -> Value {
    json!({"type": "function", "function": {
        "name": TOOL,
        "description": "Lets Sir listen on his phone to what the PC plays: the music, a video, all its sound come out of the phone through J.A.I.'s page there. Or has J.A.I. listen there, by the phone's microphone. Or ends both.",
        "parameters": {"type": "object", "properties": {
            "on": {"type": "boolean", "description": "false: no more"},
            "ear": {"type": "boolean", "description": "true: it is J.A.I. who listens there, to Sir"},
            "where": {"type": "string", "enum": ["phone", "iPad"]},
            "play": {"type": "string", "description": "what is to be played first, if not what plays already"}
        }, "required": ["on"]}
    }})
}

pub async fn run(ctx: &ToolContext, args: &Value) -> Result<String, String> {
    let on = meant(args["where"].as_str().unwrap_or(""));
    let ear = args["ear"] == true;
    if args["on"] == false {
        ctx.stark.push_to_satellite(&format!("LISTEN|{on}|{}", if ear { "deaf" } else { "off" }));
        return Ok(if ear { format!("I no longer listen on your {on}, Sir.") } else { format!("The sound on your {on} is off, Sir.") });
    }
    if !page_open(on) {
        return Err(format!("My page is not open on your {on}, Sir."));
    }
    if ear {
        ctx.stark.push_to_satellite(&format!("LISTEN|{on}|ear"));
        return Ok(format!("Your {on} opens its microphone for me, Sir."));
    }
    // ("My music" is what plays, if some does.)
    static ANY: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:the|my|some|any|die|meine|etwas) )?(?:music|musik|sound|audio|songs?)$"));
    let plays = crate::music::now_playing().await.is_some_and(|song| song.playing);
    if let Some(wish) = args["play"].as_str().map(|w| w.trim().to_lowercase()).filter(|w| !w.is_empty() && !(plays && ANY.is_match(w))) {
        let order = if ANY.is_match(&wish) { "resume the music".to_string() } else { format!("play {wish}") };
        let (tool, args) = crate::examples::call_of(&order).ok_or_else(|| format!("I don't know how to play {wish}, Sir."))?;
        let outcome = Box::pin(ctx.execute(&tool, &args)).await;
        if !outcome.success {
            return Err(outcome.output);
        }
    }
    ctx.stark.push_to_satellite(&format!("LISTEN|{on}|on"));
    Ok(format!("Your {on} has the sound in a moment, Sir."))
}

/// A line of this PC's own, for the recorder to write to: the page's is sealed.
fn line() -> std::io::Result<(TcpStream, tokio::net::TcpStream)> {
    let door = TcpListener::bind(("127.0.0.1", 0))?;
    let to = TcpStream::connect(door.local_addr()?)?;
    let (from, who) = door.accept()?;
    if who != to.local_addr()? {
        return Err(std::io::Error::other("somebody else took the line"));
    }
    to.set_write_timeout(Some(Duration::from_secs(30)))?;
    from.set_nonblocking(true)?;
    Ok((to, tokio::net::TcpStream::from_std(from)?))
}

/// The sound for the page that asks for it, as long as it takes it and is `allowed` to (that phone may be logged out).
pub async fn serve<S: AsyncWrite + Unpin>(page: &mut S, allowed: impl Fn() -> bool) {
    let (to, mut from) = match line() {
        Ok(both) => both,
        Err(e) => return warn!("[PHONE] No line for its sound: {e}"),
    };
    let stop = Arc::new(AtomicBool::new(false));
    let until = Arc::clone(&stop);
    #[cfg(any(windows, target_os = "linux"))]
    let made = tokio::task::spawn_blocking(move || crate::gui::party_tv::plain_as(MP3, &to, &until));
    #[cfg(not(any(windows, target_os = "linux")))]
    let made = tokio::task::spawn_blocking(move || crate::screen_recorder::live(crate::screen_recorder::Target::Sound, MP3, &to, &until));
    let mut some = vec![0u8; 8192];
    // (Answered once there is something to hear.)
    let mut got = tokio::time::timeout(Duration::from_secs(20), from.read(&mut some)).await.ok().and_then(Result::ok).unwrap_or(0);
    let head: &[u8] = if got == 0 {
        b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    } else {
        info!("[PHONE] It listens to what the PC plays");
        b"HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nAccept-Ranges: none\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n"
    };
    let mut takes = page.write_all(head).await.is_ok();
    let mut looked = Instant::now();
    while takes && got > 0 {
        if looked.elapsed() > Duration::from_secs(5) {
            if !allowed() {
                break;
            }
            looked = Instant::now();
        }
        let sent = async {
            page.write_all(&some[..got]).await?;
            page.flush().await
        };
        takes = matches!(tokio::time::timeout(Duration::from_secs(30), sent).await, Ok(Ok(())));
        got = from.read(&mut some).await.unwrap_or(0);
    }
    stop.store(true, Ordering::Release);
    drop(from);
    match made.await {
        Ok(Err(e)) if takes => warn!("[PHONE] Its sound broke off: {e}"),
        _ => info!("[PHONE] It listens no more"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sound_goes_to_the_phone_by_word() {
        for said in [
            "Let me listen on my phone", "Let me listen to the music on my phone", "I want to listen to the music through my phone", "I also want to be able to listen to the music and all trough my phone",
            "Put the music on my phone", "Send the sound to my phone", "Play the PC's sound on my phone", "Play the sound of the PC on my phone", "Play music through my iPhone", "Lass mich die Musik auf meinem Handy hören", "Can I hear my PC on my phone?", "Listen to everything on my phone", "Let me hear what's playing on my phone",
        ] {
            assert_eq!(command(said).map(|a| a["on"].clone()), Some(json!(true)), "{said}");
        }
        assert_eq!(command("Let me listen to the music on my phone").unwrap()["play"], "the music", "it starts if none plays");
        // (The phone's own orders are read before: no song is called "the PC's sound" there.)
        assert!(crate::phone_link::command("Play the PC's sound on my phone", false).is_none());
        assert_eq!(crate::phone_link::command("Play jazz through my iPhone", false).unwrap().1["args"]["query"], "jazz");
        for said in ["Stop the sound on my phone", "Stop the music on my phone", "Stop listening to the music on my phone", "Turn off the sound on my phone", "Mute the sound on my phone"] {
            assert_eq!(command(said), Some(json!({ "on": false })), "{said}");
        }
        for said in [
            "Listen through my phone", "Listen on my phone", "Can you listen through my phone", "Listen to me through my phone", "Hear me through my iPhone", "Can you hear me through my phone in the background", "Start listening on my phone",
            "I want you to listen through my phone", "Listen through my phone all the time", "Keep listening through my phone in the background", "Turn on hands-free on my phone", "Use my phone as your ear", "Use my phone as a microphone", "Hör mir über mein Handy zu",
        ] {
            assert_eq!(command(said), Some(json!({ "on": true, "ear": true })), "{said}");
            assert!(crate::phone_link::command(said, false).is_none(), "{said}");
            assert_eq!(crate::listening_lock::parse(said), None, "{said}");
        }
        assert_eq!(command("Listen through my iPad").unwrap()["where"], "iPad");
        for said in ["Stop listening on my phone", "Stop listening through my phone", "Don't listen through my phone", "Stop listening to me on my phone", "Turn off hands-free on my phone", "Don't listen on my phone anymore"] {
            assert_eq!(command(said), Some(json!({ "on": false, "ear": true })), "{said}");
            assert_eq!(crate::listening_lock::parse(said), None, "{said}");
        }
        for said in ["Call my phone", "Find my phone", "Ring my phone", "Send this to my phone", "What's playing", "Turn off my phone", "Mute my phone", "Listen to me", "Set a timer on my phone", "Put the songs on my phone"] {
            assert_eq!(command(said), None, "{said}");
        }
    }

    /// The recorder's line carries what is written to it, and ends with it.
    #[tokio::test]
    async fn a_line_of_his_own_carries_the_sound() {
        let (mut to, mut from) = line().unwrap();
        std::io::Write::write_all(&mut to, b"sound").unwrap();
        drop(to);
        let mut heard = Vec::new();
        from.read_to_end(&mut heard).await.unwrap();
        assert_eq!(heard, b"sound");
    }
}
