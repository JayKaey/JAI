//! A page for Sir's guests ("let my guests in"): a code on the TV or on this PC, and whoever scans it with a phone wishes
//! for a song, writes a line for the TV or sends a picture (`assets/party.html`, served by `satellite.rs`), and plays the
//! evening's quiz (`party_quiz`). No account, no app and no word with J.A.I. himself: these things and no more, until Sir
//! closes the page or the morning comes. A new start of his in the middle of the evening ends nothing (`keep`, `take_up`).
//! What a guest writes is shown, never obeyed.

use crate::kit::say;
use crate::music::Offered;
use crate::pattern::{re, Regex};
use crate::tools::ToolContext;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tracing::{info, warn};

pub const TOOL: &str = "party_guests";

/// How long the page stays open by itself, in seconds.
const EVENING: i64 = 14 * 3600;
/// Between two things of one phone.
const BREATH: Duration = Duration::from_secs(4);
/// So long is a wish at most.
const WORDS: usize = 80;
/// More than this of each kind comes in from nobody's evening.
const MOST: usize = 300;

struct Wish {
    by: String,
    /// What was queued for it, as J.A.I. names it.
    song: String,
}

struct Party {
    key: String,
    address: String,
    /// When it was opened (Unix time).
    since: i64,
    /// When Sir last asked for its code.
    shown: Option<Instant>,
    folder: PathBuf,
    wishes: Vec<Wish>,
    lines: Vec<(String, String)>,
    pictures: Vec<(String, PathBuf)>,
    /// The songs the guests were shown while they typed: a page names the one that was chosen by its place here.
    offered: Vec<Offered>,
    /// When each phone last did something.
    last: HashMap<String, Instant>,
}

static PARTY: Mutex<Option<Party>> = Mutex::new(None);

fn lock() -> MutexGuard<'static, Option<Party>> {
    let mut party = PARTY.lock().unwrap_or_else(|e| e.into_inner());
    if party.as_ref().is_some_and(|p| chrono::Local::now().timestamp() - p.since > EVENING) {
        *party = None;
    }
    party
}

/// The evening as it stands is kept: he may be started anew in the middle of it.
fn keep() {
    let kept = lock().as_ref().map(|p| {
        let wishes: Vec<_> = p.wishes.iter().map(|w| (&w.by, &w.song)).collect();
        json!({ "key": p.key, "address": p.address, "since": p.since, "folder": p.folder, "wishes": wishes, "lines": p.lines, "pictures": p.pictures })
    });
    match kept {
        Some(kept) => crate::kit::put(TOOL, "open", &kept).unwrap_or_else(|e| warn!("[PARTY] The evening could not be kept: {e}")),
        None => _ = crate::kit::remove(TOOL, "open"),
    }
}

/// The page he had open a moment ago goes on: with its key, so that no guest has to scan the code again.
pub fn take_up() {
    let Some(kept) = crate::kit::get(TOOL, "open") else { return };
    let text = |name: &str| kept[name].as_str().unwrap_or_default().to_string();
    let pairs = |name: &str| kept[name].as_array().into_iter().flatten().filter_map(|pair| Some((pair[0].as_str()?.to_string(), pair[1].as_str()?.to_string()))).collect::<Vec<_>>();
    if !text("key").is_empty() {
        *lock() = Some(Party {
            key: text("key"),
            address: text("address"),
            since: kept["since"].as_i64().unwrap_or(0),
            shown: None,
            folder: text("folder").into(),
            wishes: pairs("wishes").into_iter().map(|(by, song)| Wish { by, song }).collect(),
            lines: pairs("lines"),
            pictures: pairs("pictures").into_iter().map(|(by, path)| (by, path.into())).collect(),
            offered: Vec::new(),
            last: HashMap::new(),
        });
    }
    if is_open() {
        info!("[PARTY] The guests' page goes on");
    } else {
        keep();
    }
}

// ------------------------------------------------------------------------------------ the orders ----

pub fn command(text: &str) -> Option<Value> {
    static OPEN: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:(?:(?:open|start|show|bring up|put up|put|make|create|give me)(?: me| us| my guests| the guests)? )?(?:the |a |my |our )?(?:(?:party|guests?) (?:page|code|qr code|site|website)|(?:qr )?(?:code|page|site) for (?:the |my |our )?(?:guests|friends|party))(?: up)?(?: (?:on|for|to) (?:the |my |our )?(?:tv|tele|television|guests|friends|party))*(?: again)?|let (?:my |the |our )?(?:guests|friends) (?:in|join|join in|wish for songs|request songs|choose the music|pick the music|send pictures)|(?:öffne|starte|zeig|zeige|mach) (?:mir |uns )?(?:die |den |eine |einen |meine |meinen )?(?:party|gäste) ?(?:seite|code|qr code)(?: (?:auf|am) (?:dem |den |meinem )?(?:tv|fernseher))?(?: auf)?|lass (?:meine |die |unsere )?(?:gäste|freunde) (?:rein|mitmachen|lieder wünschen|songs wünschen|musik wünschen))$")
    });
    static CLOSE: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:(?:close|end|stop|shut|take down) (?:the |my |our )?(?:party|guests?) (?:page|code|qr code|site|website)|no more (?:guests|wishes|song wishes|requests)|(?:schließ|schließe|beende|mach) (?:die |den )?(?:party|gäste) ?(?:seite|code)(?: zu)?|keine (?:gäste|wünsche) mehr)$")
    });
    static WHOSE: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:who (?:wished for|wanted|asked for|requested|chose|picked) (?:this|that|it)(?: song| one)?|who(?:se| s) (?:wish|request) (?:is|was) (?:this|that)(?: song)?|wer hat sich (?:das|dieses lied|den song|diesen song|das lied) gewünscht|wessen wunsch ist das)$")
    });
    static LIST: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:what (?:did|have) (?:my |the |our )?guests (?:wish(?:ed)? for|want(?:ed)?|write|written|send|sent)(?: so far| me| us)?|(?:show|read)(?: me)? (?:the |my )?guests'? (?:wishes|messages|lines|requests)|was haben (?:sich )?(?:meine |die )?gäste (?:gewünscht|geschrieben|geschickt))$")
    });
    static PICTURES: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:(?:show|open|play|put)(?: me| us)? (?:all )?(?:the |my |our )?(?:party ?(?:pictures|photos|pics)|guests (?:pictures|photos|pics)|(?:pictures|photos|pics) (?:from|of) (?:the |my |our |this |tonights )?(?:guests|party)|(?:pictures|photos|pics) (?:that )?(?:my |the |our )?guests (?:have )?(?:sent|took|made))|(?:zeig|zeige)(?: mir| uns)? (?:alle )?(?:die |meine |unsere )?(?:party ?(?:bilder|fotos)|(?:bilder|fotos) (?:von der party|meiner gäste|der gäste|von meinen gästen)|(?:bilder|fotos),? die meine gäste geschickt haben))(?: (?:on|auf) (?:the |my |dem |meinem )?(?:tv|television|fernseher))?$")
    });
    let s = crate::intents::normalize_phrase(text);
    if let Some(quiz) = crate::party_quiz::command(&s) {
        return Some(if on_tv(&s) && quiz["action"] == "quiz" { json!({ "action": "quiz", "german": quiz["german"], "on": "tv" }) } else { quiz });
    }
    let action = if PICTURES.is_match(&s) {
        "pictures"
    } else if OPEN.is_match(&s) {
        "open"
    } else if CLOSE.is_match(&s) || CLOSE.is_match(&text.trim().trim_end_matches(['.', '!']).to_lowercase()) { // ("no" is a filler to `s`)
        "close"
    } else if WHOSE.is_match(&s) {
        "whose"
    } else if LIST.is_match(&s) {
        "list"
    } else {
        return None;
    };
    // (The TV's own name in it: he goes there with it, if he isn't there yet.)
    let there = matches!(action, "open" | "pictures") && on_tv(&s);
    Some(if there { json!({ "action": action, "on": "tv" }) } else { json!({ "action": action }) })
}

fn on_tv(s: &str) -> bool {
    s.split(' ').any(|word| matches!(word, "tv" | "tele" | "television" | "fernseher"))
}

pub fn definition() -> Value {
    json!({"type": "function", "function": {
        "name": TOOL,
        "description": "A page for Sir's guests at a party: a QR code on the TV or the screen; whoever scans it with a phone wishes for songs, writes a line for the TV or sends pictures (\"let my guests in\", \"close the party page\", \"who wished for this song?\", \"what did my guests write?\").",
        "parameters": {"type": "object", "properties": {
            "action": {"type": "string", "enum": ["open", "close", "whose", "list", "pictures", "quiz", "quiz_on", "quiz_end", "quiz_score"]},
            "on": {"type": "string", "enum": ["tv"], "description": "Its code is to stand on the TV."}
        }, "required": ["action"]}
    }})
}

pub async fn run(ctx: &ToolContext, args: &Value) -> Result<String, String> {
    if ctx.caller.guest().is_some() {
        return Err("The party's page is Sir's to open.".into());
    }
    let line = match args["action"].as_str().unwrap_or("") {
        action if action.starts_with("quiz") => {
            // (The phones need their page first, and the TV his.)
            if action == "quiz" && (lock().is_none() || args["on"] == "tv" && !crate::tv::page_there()) {
                let opened = Box::pin(run(ctx, &json!({ "action": "open", "on": args["on"] }))).await?;
                if lock().is_none() {
                    return Ok(opened);
                }
            }
            return crate::party_quiz::run(args);
        }
        "pictures" => {
            let sent = lock().as_ref().filter(|party| !party.pictures.is_empty()).map(|party| party.folder.clone());
            let folder = sent.or_else(last_evening).ok_or("No guest has sent a picture yet, Sir.")?;
            let (tool, args) = if args["on"] == "tv" || crate::tv::page_there() {
                (crate::tv::TOOL, json!({ "action": "show", "what": "pictures", "of": "", "query": folder.file_name().map(|name| name.to_string_lossy().to_lowercase()) }))
            } else {
                ("show_image", json!({ "path": folder }))
            };
            let did = Box::pin(ctx.execute(tool, &args)).await;
            return if did.success { Ok(did.output) } else { Err(did.output) };
        }
        "open" => {
            if args["let_in"] == true {
                crate::worldwide_tunnel::let_in(ctx.config.read(|c| c.satellite.port)).await?;
            }
            let Some(address) = open(ctx)? else {
                ctx.focus.note_offer(crate::focus::PendingOffer { tool: TOOL.into(), args: json!({ "action": "open", "let_in": true }), terminate: None });
                return Ok("This PC's firewall keeps your guests' phones out, Sir. Shall I let your home network in?".into());
            };
            // (With its page's first words the TV gets the code, whenever it comes.)
            if args["on"] == "tv" && !crate::tv::page_there() {
                if let Some(instead) = crate::tv::come(ctx, &json!({ "action": "talk", "on": true })).await? {
                    return Ok(instead);
                }
            }
            if let Some(party) = lock().as_mut() {
                party.shown = Some(Instant::now());
            }
            crate::tv::tell(&code());
            if crate::tv::page_there() {
                "The code for your guests is on the TV, Sir.".to_string()
            } else {
                crate::kit_desk::show_code(ctx, &address).await?;
                "The code for your guests is on your screen, Sir.".to_string()
            }
        }
        "close" => {
            let Some(was) = lock().take() else { return Ok("No party page is open, Sir.".into()) };
            keep();
            crate::tv::tell(&code());
            info!("[PARTY] Closed: {} wishes, {} lines, {} pictures", was.wishes.len(), was.lines.len(), was.pictures.len());
            format!("The party's page is closed, Sir.{}", came_in(&was).map(|what| format!(" Your guests sent {what}.")).unwrap_or_default())
        }
        "whose" => {
            let Some(now) = crate::music::now_playing().await else { return Ok("Nothing plays right now, Sir.".into()) };
            match lock().as_ref().and_then(|party| of_guest(party, &now)) {
                Some(by) => format!("{by} wished for it, Sir."),
                None => "None of your guests wished for it, Sir.".to_string(),
            }
        }
        "list" => {
            let party = lock();
            let Some(party) = party.as_ref() else { return Ok("No party page is open, Sir.".into()) };
            let Some(what) = came_in(party) else { return Ok("Nothing has come in yet, Sir.".into()) };
            let wishes = party.wishes.iter().map(|w| format!("{} wished for {}.", w.by, w.song));
            let lines = party.lines.iter().map(|(by, line)| format!("{by} wrote: {line}"));
            let all: Vec<String> = wishes.chain(lines).collect();
            let aloud = all.iter().rev().take(5).rev().cloned().collect::<Vec<_>>().join(" ");
            say(all.join("\n"), format!("They sent {what}, Sir. {aloud}").trim_end())
        }
        other => return Err(format!("Unknown action '{other}' (open, close, whose, list, pictures, quiz).")),
    };
    Ok(line)
}

/// The folder of the last evening with pictures of guests.
fn last_evening() -> Option<PathBuf> {
    let all = std::fs::read_dir(pictures()).ok()?.flatten().map(|entry| entry.path());
    all.filter(|path| path.is_dir() && path.file_name().and_then(|name| name.to_str()).is_some_and(|name| name.starts_with("Party 2"))).max()
}

fn pictures() -> PathBuf {
    crate::disk_map::known_folder("Pictures").unwrap_or_else(std::env::temp_dir)
}

/// The guests who gave a name on their page, each once.
pub fn names() -> Vec<String> {
    let quiz = crate::party_quiz::names();
    let party = lock();
    let mut names: Vec<String> = Vec::new();
    let sent = party.iter().flat_map(|p| p.wishes.iter().map(|w| &w.by).chain(p.lines.iter().map(|(by, _)| by)).chain(p.pictures.iter().map(|(by, _)| by)));
    for name in quiz.iter().chain(sent) {
        if !matches!(name.as_str(), "A guest" | "Ein Gast") && !names.iter().any(|known| known.to_lowercase() == name.to_lowercase()) {
            names.push(name.clone());
        }
    }
    names
}

/// "3 songs, 2 lines and a picture".
fn came_in(party: &Party) -> Option<String> {
    let counted = |n: usize, one: &str, many: &str| (n > 0).then(|| if n == 1 { format!("one {one}") } else { format!("{n} {many}") });
    let parts: Vec<String> =
        [counted(party.wishes.len(), "song", "songs"), counted(party.lines.len(), "line", "lines"), counted(party.pictures.len(), "picture", "pictures")].into_iter().flatten().collect();
    match parts.as_slice() {
        [] => None,
        [one] => Some(one.clone()),
        [first @ .., last] => Some(format!("{} and {last}", first.join(", "))),
    }
}

// -------------------------------------------------------------------------------------- the page ----

/// Opens the page, or names the open one's address. None: this PC's firewall would keep every guest out.
fn open(ctx: &ToolContext) -> Result<Option<String>, String> {
    if let Some(party) = lock().as_ref() {
        return Ok(Some(party.address.clone()));
    }
    let (served, port) = ctx.config.read(|c| (c.satellite.enabled, c.satellite.port));
    if !served {
        return Err("Your guests get their page from the same place as your phone, Sir, and that is switched off in the connections.".into());
    }
    let key = crate::streamdeck_bridge::new_token();
    // (The address from outside needs no Wi-Fi and has a real certificate; at home it goes in the clear, for a guest's
    // phone would warn of this PC's own.)
    let tunnel = crate::worldwide_tunnel::snapshot();
    let base = match tunnel.public_url.filter(|_| !tunnel.tailnet_only) {
        Some(url) => url,
        None if crate::worldwide_tunnel::shut_out(port) => return Ok(None),
        None => format!("http://{}:{port}", crate::satellite::lan_ip()),
    };
    let address = format!("{}/party?k={key}", base.trim_end_matches('/'));
    let folder = pictures().join(format!("Party {}", chrono::Local::now().format("%Y-%m-%d")));
    *lock() = Some(Party { key, address: address.clone(), since: chrono::Local::now().timestamp(), shown: Some(Instant::now()), folder, wishes: Vec::new(), lines: Vec::new(), pictures: Vec::new(), offered: Vec::new(), last: HashMap::new() });
    keep();
    info!("[PARTY] The guests' page is open");
    Ok(Some(address))
}

/// Whether `key` opens the page.
pub fn holds(key: &str) -> bool {
    !key.is_empty() && lock().as_ref().is_some_and(|party| party.key == key)
}

pub fn is_open() -> bool {
    lock().is_some()
}

/// The code for the TV's page: its cells row by row, or nothing; and the quiz that runs. It stands there only when Sir has
/// just asked for it (he, 2026-12-30, of the code: "always visible on the tv. Please fix that"), or players gather.
pub fn code() -> Value {
    let shown = lock().as_ref().is_some_and(|party| party.shown.is_some_and(|at| at.elapsed() < Duration::from_secs(120)));
    let cells = lock().as_ref().and_then(|party| crate::satellite::qr_matrix(&party.address));
    json!({ "code": cells.map(|(side, cells)| json!({ "now": shown, "side": side, "cells": cells.iter().map(|dark| if *dark { '1' } else { '0' }).collect::<String>() })), "quiz": crate::party_quiz::view() })
}

/// What a guest's page shows: the song that plays, and the last wishes.
pub async fn now() -> Value {
    let playing = crate::music::now_playing().await;
    let party = lock();
    let wishes: Vec<Value> = party.iter().flat_map(|p| p.wishes.iter().rev().take(6)).map(|w| json!({ "by": w.by, "song": w.song })).collect();
    let by = playing.as_ref().and_then(|m| party.as_ref().and_then(|p| of_guest(p, m)));
    json!({ "playing": playing.map(|m| json!({ "title": m.title, "artist": m.artist, "by": by })), "wishes": wishes, "tv": crate::tv::page_there(), "quiz": crate::party_quiz::on() })
}

/// Who wished for the song that plays: its title stands in the wish, and nothing else but its band. ("Someone Like You"
/// is no wish for "One".)
fn of_guest(party: &Party, playing: &crate::music::NowPlaying) -> Option<String> {
    let words = |s: &str| s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect::<Vec<_>>();
    let title = words(&crate::music_lyrics::clean_title(&playing.title));
    let known: Vec<String> = [title.clone(), words(&playing.title), words(&playing.artist), words("by von from the and und feat")].concat();
    let is_it = |wish: &Vec<String>| wish.windows(title.len()).any(|run| run == title) && wish.iter().all(|word| known.contains(word));
    party.wishes.iter().rev().find(|w| !title.is_empty() && is_it(&words(&w.song))).map(|w| w.by.clone())
}

/// A guest's words on one line, no longer than `most`.
fn tidy(text: &str, most: usize) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").chars().filter(|c| !c.is_control()).take(most).collect::<String>().trim().to_string()
}

pub fn named(name: &str) -> String {
    Some(tidy(name, 24)).filter(|name| !name.is_empty()).unwrap_or_else(|| "A guest".into())
}

/// One thing of the phone at `from`: not two at once, and not without end.
fn turn(from: &str) -> Result<(), &'static str> {
    let mut party = lock();
    let party = party.as_mut().ok_or("closed")?;
    if party.last.get(from).is_some_and(|at| at.elapsed() < BREATH) {
        return Err("slow");
    }
    if party.wishes.len().max(party.lines.len()).max(party.pictures.len()) >= MOST {
        return Err("full");
    }
    party.last.retain(|_, at| at.elapsed() < BREATH);
    party.last.insert(from.to_string(), Instant::now());
    Ok(())
}

/// The songs a guest may mean while they type.
pub async fn songs(text: &str) -> Result<Value, &'static str> {
    let text = tidy(text, WORDS);
    let found = if text.chars().count() < 2 { Vec::new() } else { crate::music::offered(&text, 6).await };
    Ok(shown(lock().as_mut().ok_or("closed")?, found))
}

/// These songs as a guest's page shows them, each with its place (`n`) among all that were shown.
fn shown(party: &mut Party, songs: Vec<Offered>) -> Value {
    // (Nobody's evening is that long. A place that is forgotten is a wish by its name.)
    if party.offered.len() > 20_000 {
        party.offered.clear();
    }
    let mut rows = Vec::new();
    for song in songs {
        let n = party.offered.iter().position(|known| *known == song).unwrap_or(party.offered.len());
        let time = if song.seconds > 0 { format!("{}:{:02}", song.seconds / 60, song.seconds % 60) } else { String::new() };
        rows.push(json!({ "n": n, "title": song.title, "artist": song.artist, "time": time }));
        if n == party.offered.len() {
            party.offered.push(song);
        }
    }
    json!({ "songs": rows })
}

/// The song at place `n`, if it is called what the page says it chose: nothing but what he offered himself can be chosen.
fn chosen(n: Option<u64>, text: &str) -> Option<Offered> {
    lock().as_ref()?.offered.get(n? as usize).filter(|song| tidy(&song.name(), WORDS) == text).cloned()
}

/// A guest wishes for a song (`n`: chosen from those they were shown): it goes to the end of the queue. What was found for it.
pub async fn wish(ctx: &ToolContext, from: &str, by: &str, text: &str, n: Option<u64>) -> Result<String, &'static str> {
    let (by, text) = (named(by), tidy(text, WORDS));
    if text.is_empty() {
        return Err("empty");
    }
    turn(from)?;
    // (Their words are the name of a song and nothing else: no model reads them.)
    let args = match chosen(n, &text) {
        Some(song) => json!({ "action": "queue_add", "song_name": song.name(), "link": song.link }),
        None => json!({ "action": "queue_add", "song_name": text }),
    };
    let queued = ctx.execute("control_music", &args).await;
    if !queued.success {
        info!("[PARTY] A wish that could not be queued: {}", queued.output.chars().take(120).collect::<String>());
        return Err("music");
    }
    let song = queued_name(&queued.output, &text);
    if let Some(party) = lock().as_mut() {
        party.wishes.push(Wish { by: by.clone(), song: song.clone() });
    }
    keep();
    crate::tv::tell(&json!({ "guest": { "by": by, "song": song } }));
    Ok(song)
}

/// The song in "Queued the song 'Thunderstruck' at the end of Sonora's queue".
fn queued_name(told: &str, asked: &str) -> String {
    told.rsplit_once("' at the end").and_then(|(song, _)| song.split_once(" '")).map(|(_, song)| song.trim().to_string()).filter(|song| !song.is_empty()).unwrap_or_else(|| asked.to_string())
}

/// A guest writes a line for the TV.
pub fn line(from: &str, by: &str, text: &str) -> Result<(), &'static str> {
    let (by, text) = (named(by), tidy(text, 140));
    if text.is_empty() {
        return Err("empty");
    }
    turn(from)?;
    if let Some(party) = lock().as_mut() {
        party.lines.push((by.clone(), text.clone()));
    }
    keep();
    crate::tv::tell(&json!({ "guest": { "by": by, "line": text } }));
    Ok(())
}

/// A guest sends a picture: drawn anew (nothing but the picture stays of the file), kept in the evening's folder, shown.
pub fn picture(from: &str, by: &str, file: &[u8]) -> Result<(), &'static str> {
    let by = named(by);
    turn(from)?;
    let folder = lock().as_ref().map(|party| party.folder.clone()).ok_or("closed")?;
    // (One after another, and none larger than a camera's: many at once would fill the memory.)
    static DRAWN: Mutex<()> = Mutex::new(());
    let _one = DRAWN.lock().unwrap_or_else(|e| e.into_inner());
    let (w, h) = image::ImageReader::new(std::io::Cursor::new(file)).with_guessed_format().ok().and_then(|r| r.into_dimensions().ok()).ok_or("picture")?;
    if u64::from(w) * u64::from(h) > 60_000_000 {
        return Err("picture");
    }
    let picture = crate::image_viewer::load_upright(file).ok_or("picture")?;
    let picture = if picture.width().max(picture.height()) > 2560 { picture.resize(2560, 2560, image::imageops::FilterType::Triangle) } else { picture };
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 88).encode_image(&picture.to_rgb8()).map_err(|_| "picture")?;
    let safe: String = by.chars().map(|c| if c.is_alphanumeric() || c == ' ' { c } else { '_' }).collect();
    let path = folder.join(format!("{} {}.jpg", chrono::Local::now().format("%H-%M-%S%.3f"), safe.trim()));
    std::fs::create_dir_all(&folder).and_then(|()| std::fs::write(&path, jpeg)).map_err(|_| "disk")?;
    let n = {
        let mut party = lock();
        let party = party.as_mut().ok_or("closed")?;
        party.pictures.push((by.clone(), path));
        party.pictures.len() - 1
    };
    keep();
    crate::tv::tell(&json!({ "guest": { "by": by, "picture": n } }));
    Ok(())
}

/// Picture `n` of the evening, for the TV.
pub fn picture_file(n: usize) -> Option<Vec<u8>> {
    let path = lock().as_ref()?.pictures.get(n)?.1.clone();
    std::fs::read(path).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orders_about_the_guests_are_known() {
        for (said, action) in [
            ("Let my guests in, please.", "open"),
            ("open the party page", "open"),
            ("show the guest code", "open"),
            ("lass meine gäste rein", "open"),

            ("öffne die gästeseite", "open"),
            ("Close the party page", "close"),
            ("no more guests", "close"),
            ("schließ die partyseite", "close"),
            ("who wished for this song?", "whose"),
            ("who wanted this", "whose"),
            ("wer hat sich das gewünscht", "whose"),
            ("what did my guests write", "list"),
            ("what did my guests wish for", "list"),
            ("was haben sich meine gäste gewünscht", "list"),
        ] {
            assert_eq!(command(said), Some(json!({ "action": action })), "{said}");
        }
        for there in ["show the party code on the tv", "put the party code on my tv", "zeig den partycode auf dem fernseher"] {
            assert_eq!(command(there), Some(json!({ "action": "open", "on": "tv" })), "{there}");
        }
        for other in ["open the party lyrics", "show the party lyrics on the tv", "open the door", "who wrote this song", "who sings this", "close the page", "let me in", "show my friends"] {
            assert_eq!(command(other), None, "{other}");
        }
    }

    #[test]
    fn a_guest_does_three_things_and_nothing_without_the_key() {
        let _one = crate::kit::test_lock();
        let folder = std::env::temp_dir().join(format!("jai-party-{}", std::process::id()));
        *lock() = Some(Party { key: "abc".into(), address: "http://192.0.2.1:8443/party?k=abc".into(), since: chrono::Local::now().timestamp(), shown: Some(Instant::now()), folder: folder.clone(), wishes: Vec::new(), lines: Vec::new(), pictures: Vec::new(), offered: Vec::new(), last: HashMap::new() });
        assert!(holds("abc") && !holds("") && !holds("abd"));
        assert!(code()["code"]["cells"].as_str().is_some_and(|cells| cells.len() == (code()["code"]["side"].as_u64().unwrap() as usize).pow(2)));
        assert_eq!(code()["code"]["now"], true, "he has just asked for it");
        lock().as_mut().unwrap().shown = None;
        assert_eq!(code()["code"]["now"], false, "a page opened later does not show it again");
        // A line: on one line, cut, and not two at once from one phone.
        line("phone", " Max\n Mustermann ", "Happy\nnew   year!").unwrap();
        assert_eq!(line("phone", "Max", "again"), Err("slow"));
        assert_eq!(line("other", "", &"x".repeat(500)), Ok(()));
        assert_eq!(line("third", "Tom", " \n "), Err("empty"));
        {
            let party = lock();
            let lines = &party.as_ref().unwrap().lines;
            assert_eq!(lines[0], ("Max Mustermann".to_string(), "Happy new year!".to_string()));
            assert!(lines[1].0 == "A guest" && lines[1].1.chars().count() == 140);
        }
        // A picture becomes a new file in the evening's folder, whatever the guest calls himself; no picture stays none.
        let mut file = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut file).encode_image(&image::RgbImage::from_pixel(3000, 40, image::Rgb([200, 30, 30]))).unwrap();
        picture("a", "../../Max", &file).unwrap();
        assert_eq!(picture("b", "Max", b"<script>"), Err("picture"));
        let kept = lock().as_ref().unwrap().pictures[0].1.clone();
        assert!(kept.parent() == Some(folder.as_path()) && image::image_dimensions(&kept).unwrap().0 == 2560, "{kept:?}");
        assert!(picture_file(0).is_some() && picture_file(1).is_none());
        // Whose song it is.
        lock().as_mut().unwrap().wishes.push(Wish { by: "Tom".into(), song: queued_name("Queued the song 'Don't Stop Me Now' at the end of Sonora's queue.", "dont stop") });
        assert_eq!(queued_name("Queued Sonora's best hit for 'Painkiller' at the end of Sonora's queue.", "x"), "Painkiller");
        assert_eq!(queued_name("Queued a link at the end of Sonora's queue.", "asked"), "asked");
        lock().as_mut().unwrap().wishes.extend([("Anna", "Someone Like You"), ("Max", "Painkiller by Judas Priest")].map(|(by, song)| Wish { by: by.into(), song: song.into() }));
        let of = |title: &str, artist: &str| of_guest(lock().as_ref().unwrap(), &crate::music::NowPlaying { title: title.into(), artist: artist.into(), ..Default::default() });
        assert_eq!(of("Don’t Stop Me Now - Remastered 2011", "Queen").as_deref(), Some("Tom"));
        assert_eq!(of("Painkiller", "Judas Priest").as_deref(), Some("Max"));
        assert_eq!(of("One", "Metallica"), None);
        assert_eq!(of("Turbo Lover", "Judas Priest"), None);
        lock().as_mut().unwrap().wishes.truncate(1);
        assert_eq!(came_in(lock().as_ref().unwrap()).as_deref(), Some("one song, 2 lines and one picture"));
        // While they type: every song has its place, the same one twice the same, and only what was offered can be chosen.
        let song = |title: &str, link: &str| Offered { title: title.into(), artist: "AC/DC".into(), seconds: 292, link: link.into() };
        let rows = shown(lock().as_mut().unwrap(), vec![song("Thunderstruck", "https://a"), song("Hells Bells", "https://b")]);
        assert_eq!(rows["songs"][0], json!({ "n": 0, "title": "Thunderstruck", "artist": "AC/DC", "time": "4:52" }));
        assert_eq!(shown(lock().as_mut().unwrap(), vec![song("Hells Bells", "https://b"), song("Jailbreak", "https://c")])["songs"][0]["n"], 1);
        assert_eq!(chosen(Some(1), "Hells Bells – AC/DC").map(|song| song.link).as_deref(), Some("https://b"));
        for (n, text) in [(Some(1), "Thunderstruck – AC/DC"), (Some(9), "Hells Bells – AC/DC"), (None, "Hells Bells – AC/DC")] {
            assert_eq!(chosen(n, text), None, "{n:?} {text}");
        }
        // He is started anew: the same key opens the same evening, until it is over or Sir closes it.
        keep();
        *lock() = None;
        take_up();
        assert!(holds("abc") && code()["code"]["now"] == false);
        assert_eq!(came_in(lock().as_ref().unwrap()).as_deref(), Some("one song, 2 lines and one picture"));
        assert!(picture_file(0).is_some());
        lock().as_mut().unwrap().since -= EVENING + 60;
        assert!(!holds("abc"), "the evening is over");
        take_up();
        assert!(holds("abc"), "as it was last kept");
        *lock() = None;
        keep();
        take_up();
        assert!(!holds("abc"), "closed is closed");
        assert!(!holds("abc") && line("x", "Max", "hello") == Err("closed") && code()["code"].is_null());
        let _ = std::fs::remove_dir_all(folder);
    }
}
