//! Stark Air-Drop: content between the PC and Sir's phone through the mobile satellite. "Send this
//! to my phone" beams the clipboard, the highlighted text, a screenshot or a file (the phone gets a
//! download card); from the phone, text and links open on the PC, files land in
//! Downloads\JAI_AirDrop, and a photo can be read (OCR) straight into the clipboard.

use crate::features::{show_window, spoken, str_arg, user_folder};
use crate::pattern::{re, Regex};
use crate::tools::ToolContext;
use base64::Engine;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use tracing::info;

/// A file offered to the phone.
#[derive(Debug, Clone)]
pub struct Shared {
    pub id: u64,
    pub path: PathBuf,
    pub name: String,
}

#[derive(Default)]
struct State {
    next: u64,
    shared: Vec<Shared>,
    /// What arrived from the phone (newest last).
    received: Vec<String>,
}

#[derive(Clone, Default)]
pub struct AirDrop {
    state: Arc<Mutex<State>>,
}

/// The satellite page turns `AIRDROP|<id>|<name>` into a download card.
pub fn file_card(id: u64, name: &str) -> String {
    format!("AIRDROP|{id}|{name}")
}

pub fn mime_of(name: &str) -> &'static str {
    match Path::new(name).extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "heic" => "image/heic",
        "pdf" => "application/pdf",
        "txt" | "md" | "log" => "text/plain; charset=utf-8",
        "mp3" => "audio/mpeg",
        "mp4" => "video/mp4",
        "zip" => "application/zip",
        _ => "application/octet-stream",
    }
}

impl AirDrop {
    fn share(&self, path: PathBuf) -> Shared {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        s.next += 1;
        let item = Shared { id: s.next, name: path.file_name().and_then(|n| n.to_str()).unwrap_or("file").to_string(), path };
        s.shared.push(item.clone());
        if s.shared.len() > 30 {
            s.shared.remove(0);
        }
        item
    }

    /// A file the phone may download (only ones JAI offered).
    pub fn shared(&self, id: u64) -> Option<Shared> {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).shared.iter().find(|s| s.id == id).cloned()
    }

    fn note_received(&self, what: String) {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        s.received.push(what);
        if s.received.len() > 20 {
            s.received.remove(0);
        }
    }
}

/// The monitor he is using as PNG (for "beam my screen to my phone").
async fn screenshot() -> Result<PathBuf, String> {
    let path = std::env::temp_dir().join(format!("jai_beam_{}.png", crate::features::stamp()));
    let file = path.clone();
    let taken = tokio::task::spawn_blocking(move || crate::screenshot::shoot("")?.save(&file).map_err(|e| e.to_string()));
    taken.await.map_err(|e| e.to_string())??;
    Ok(path)
}

/// "Send the folder Projects from my desktop to my phone", "send my last screenshot to my phone", "schick die
/// Datei Rechnung.pdf aufs Handy": the file or folder he names, as `beam_to_device` takes it.
pub fn command(text: &str) -> Option<Value> {
    static SEND: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:send|beam|push|transfer|copy|move|put|share|get|bring|schicke?|sende|übertrage?|kopiere?) (?:me |mir )?(?P<what>.+?) (?:over )?(?:to|on|onto|auf|aufs|an) (?:(?:my|the|mein|meine|das) )?(?:phone|iphone|handy|smartphone|tablet|ipad|mobile)$")
    });
    static NEWEST: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:my |the |meinen? |den |das )?(?:last|latest|newest|most recent|letzte[ns]?|neueste[ns]?) (?:(?P<shot>screenshot|bildschirmfoto)(?: i took| i made)?|(?P<clip>clip)|download(?:ed file)?)$|^(?:that|this|the|diesen|den) (?:(?P<that>screenshot|bildschirmfoto)|(?P<clip2>clip))$"));
    // ("The last clip": what the instant replay saved last.)
    static HIS: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:this|that|these|the|diese[ns]?|die) (?:selected |marked |markierten? )?(?:files?|folders?|datei|dateien|ordner)$"));
    static NAMED: LazyLock<Regex> = LazyLock::new(|| {
        const AT: &str = "(?: (?:from|on|in|von|vom|aus|auf) (?:(?:my|the|meinem|meinen|dem|den) )?(?P<at>desktop|downloads?|documents|pictures|videos|music|schreibtisch|dokumenten?|bildern?|musik)(?: folder|ordner)?)?";
        re(&format!(r"^(?:(?:my|the|meinen?|den|die|das) )?(?:(?:folder|directory|ordner|file|document|picture|photo|image|video|song|pdf|datei|bild|foto|dokument) (?:(?:called|named|namens) )?(?P<a>.+?)|(?P<b>.+?) (?:folder|ordner)){AT}$"))
    });
    let s = crate::intents::normalize_phrase(text);
    let what = SEND.captures(&s)?["what"].to_string();
    let content = if let Some(c) = NEWEST.captures(&what) {
        if c.name("shot").or(c.name("that")).is_some() { "the last screenshot" } else if c.name("clip").or(c.name("clip2")).is_some() { "the last clip" } else { "the last download" }.to_string()
    } else if HIS.is_match(&what) {
        "the selected files".to_string()
    } else {
        let c = NAMED.captures(&what)?;
        let name = crate::ways::as_said(text, c.name("a").or(c.name("b"))?.as_str());
        c.name("at").and_then(|at| place(at.as_str())).map_or(name.clone(), |at| format!("{at}/{name}"))
    };
    Some(json!({"content": content, "file": true, "target": crate::phone_sound::meant(s.rsplit(' ').next().unwrap_or(""))}))
}

const PLACES: [&str; 6] = ["Desktop", "Downloads", "Documents", "Pictures", "Videos", "Music"];

/// One of his folders by the name he gives it.
fn place(said: &str) -> Option<&'static str> {
    Some(match said {
        "schreibtisch" => "Desktop",
        "download" => "Downloads",
        "dokumente" | "dokumenten" => "Documents",
        "bilder" | "bildern" => "Pictures",
        "musik" => "Music",
        other => PLACES.iter().find(|place| place.eq_ignore_ascii_case(other))?,
    })
}

/// What lies in `folders` under that name, however it is written there; else what has it with an ending.
fn lies_in(folders: &[PathBuf], name: &str) -> Option<PathBuf> {
    let plain = |name: &str| name.to_lowercase().replace([' ', '_', '-'], "");
    let wanted = plain(name);
    [false, true].iter().find_map(|stem| {
        folders.iter().find_map(|folder| {
            let named = |path: &PathBuf| if *stem { path.file_stem() } else { path.file_name() }.is_some_and(|name| plain(&name.to_string_lossy()) == wanted);
            std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path()).find(named)
        })
    })
}

/// The file or folder of Sir's that is called so ("school", "documents/essay").
pub(crate) async fn by_name(named: &str) -> Result<PathBuf, String> {
    let (at, name) = named.split_once('/').and_then(|(at, name)| Some((place(&at.to_lowercase())?, name))).map_or((None, named), |(at, name)| (Some(at), name));
    let folders: Vec<PathBuf> = match at {
        Some(at) => vec![user_folder(at)],
        None => PLACES.iter().map(|place| user_folder(place)).chain(crate::apps::home_dir()).collect(),
    };
    match place(&name.to_lowercase()).filter(|_| at.is_none()).map(user_folder).or_else(|| lies_in(&folders, name)) {
        Some(path) => Ok(path),
        None if at.is_some() => Err(format!("I find no {name} there, Sir.")),
        None => crate::file_ops::resolve_existing(name, None).await.map_err(|_| format!("I find no file or folder called {name}, Sir.")),
    }
}

/// The file or folder `command` names: several, or a folder, go as one zip.
async fn named_file(tools: &ToolContext, content: &str) -> Result<PathBuf, String> {
    let path = match content {
        "the last screenshot" => tokio::task::spawn_blocking(crate::image_viewer::latest_screenshot).await.map_err(|e| e.to_string())?.ok_or("I found no screenshot of yours, Sir.")?,
        "the last download" => crate::kit_files::newest_download(None, "")?.1,
        "the last clip" => crate::instant_replay::last_clip().ok_or("There is no clip yet, Sir.")?,
        "the selected files" => match crate::kit_files::selected(tools, "what to send").await?.1 {
            one if one.len() == 1 => one.into_iter().next().unwrap_or_default(),
            several => return crate::kit_files::packed(several).await,
        },
        named => by_name(named).await?,
    };
    if path.is_dir() { crate::kit_files::packed(vec![path]).await } else { Ok(path) }
}

/// `beam_to_device`.
pub async fn run_tool(tools: &ToolContext, args: &Value) -> Result<String, String> {
    let target = str_arg(args, &["target", "device"]).unwrap_or("phone").to_lowercase();
    if target.contains("pc") || target.contains("computer") {
        return Ok(spoken(
            "Open the satellite on the phone → Stark Air-Drop: type or paste text, pick a file, or take a photo (tick \"Photo → text\" to read it into the PC's clipboard).",
            "Open the satellite on your phone, Sir, and use the Air-Drop panel. Text and links open here, photos can be read straight into my clipboard.",
        ));
    }
    let device = crate::phone_sound::meant(&target);
    let content = str_arg(args, &["content", "text", "file"]).unwrap_or("clipboard").to_string();
    let stark = &tools.stark;
    let drop = &stark.features.airdrop;
    let content = if args["file"] == true { named_file(tools, &content).await?.to_string_lossy().into_owned() } else { content };
    // ("Take a screenshot and send it to my phone": that picture. It sent the text on the clipboard.)
    let content = match tools.focus.file_just_made().filter(|file| content == "it" && file.is_file()) {
        Some(file) => file.to_string_lossy().into_owned(),
        None => content,
    };
    let lower = content.to_lowercase();
    let (shown, said) = if matches!(lower.as_str(), "screenshot" | "screen" | "my screen") {
        let shot = screenshot().await?;
        let s = drop.share(shot);
        stark.push_to_satellite(&file_card(s.id, &s.name));
        (format!("Screenshot beamed to the satellite ({}).", s.name), format!("Screenshot sent to your {device}, Sir."))
    } else if let Some(path) = crate::features::resolve_path(&content).filter(|p| p.is_file()) {
        let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let s = drop.share(path);
        stark.push_to_satellite(&file_card(s.id, &s.name));
        (format!("File beamed to the satellite: {} ({:.1} MB). The {device} shows a download card.", s.name, size as f64 / 1_048_576.0), format!("{} is on its way to your {device}, Sir.", s.name))
    } else {
        let text = match lower.as_str() {
            "clipboard" | "this" | "that" | "it" => crate::clipboard::read().await.map_err(|e| format!("I couldn't read the clipboard: {e}"))?,
            "selection" | "selected" | "highlighted" => {
                let foreground = tools.focus.foreground().map(|f| f.handle);
                let raw = crate::screen::inspect(&json!({ "mode": "selection" }), foreground).await?;
                raw.split_once(":\n").map(|(_, t)| t.to_string()).unwrap_or(raw)
            }
            _ => content.clone(),
        };
        let text = text.trim().to_string();
        if text.is_empty() {
            return Err("There's nothing to send, Sir — the clipboard is empty.".into());
        }
        // A file path on the clipboard (Explorer's "copy as path") sends the file itself.
        if let Some(path) = crate::features::resolve_path(text.trim_matches('"')).filter(|p| p.is_file()) {
            let s = drop.share(path);
            stark.push_to_satellite(&file_card(s.id, &s.name));
            (format!("File beamed: {}", s.name), format!("{} is on its way to your {device}, Sir.", s.name))
        } else {
            stark.push_to_satellite(&text);
            let kind = if text.starts_with("http") { "link" } else { "text" };
            (format!("Beamed {} characters of {kind} to the satellite:\n{}", text.chars().count(), text.chars().take(400).collect::<String>()), format!("The {kind} is on your {device}, Sir."))
        }
    };
    stark.pulse(&["brain", "airdrop", "hivemind"], false);
    info!("[AIRDROP] {shown}");
    Ok(spoken(shown, said))
}

/// `POST /api/airdrop` from the satellite: {text} or {name, data (base64), ocr}.
pub async fn receive(tools: &ToolContext, body: &Value) -> Value {
    let stark = &tools.stark;
    stark.pulse(&["hivemind", "airdrop", "brain"], false);
    if let Some(text) = body["text"].as_str().map(str::trim).filter(|t| !t.is_empty()) {
        let summary = if text.starts_with("http://") || text.starts_with("https://") {
            let _ = crate::apps::open_default_browser(text).await;
            format!("Opened the link from your phone: {text}")
        } else {
            let _ = crate::clipboard::write(text).await;
            show_window(tools, "airdrop_inbox", "Stark Air-Drop", &format!("## From your phone\n\n{text}\n\n*(also on the clipboard)*"), 520.0, 420.0);
            format!("Text from your phone is on the clipboard ({} characters).", text.chars().count())
        };
        stark.features.airdrop.note_received(summary.clone());
        let _ = stark.events.send(crate::stark::StarkEvent::Notice(summary.clone()));
        return json!({ "ok": true, "message": summary });
    }
    let Some(data) = body["data"].as_str() else {
        return json!({ "ok": false, "error": "text or data required" });
    };
    let data = data.split_once(',').filter(|(head, _)| head.starts_with("data:")).map(|(_, d)| d).unwrap_or(data);
    let bytes = match base64::engine::general_purpose::STANDARD.decode(data.trim()) {
        Ok(b) => b,
        Err(e) => return json!({ "ok": false, "error": format!("bad base64: {e}") }),
    };
    let name = crate::features::safe_name(body["name"].as_str().unwrap_or("from_phone.jpg"));
    let dir = user_folder("Downloads").join("JAI_AirDrop");
    if let Err(e) = std::fs::create_dir_all(&dir) {
        return json!({ "ok": false, "error": e.to_string() });
    }
    let mut path = dir.join(&name);
    if path.exists() {
        path = dir.join(format!("{}_{name}", crate::features::stamp()));
    }
    if let Err(e) = std::fs::write(&path, &bytes) {
        return json!({ "ok": false, "error": e.to_string() });
    }
    let image = mime_of(&name).starts_with("image/");
    let summary = if body["ocr"].as_bool().unwrap_or(false) && image {
        match crate::screen::ocr_file(&path).await {
            Ok(text) if !text.trim().is_empty() => {
                let _ = crate::clipboard::write(&text).await;
                show_window(tools, "airdrop_inbox", "Stark Air-Drop — Photo text", &format!("## Text from the photo\n\n{text}\n\n*(on the clipboard · {})*", path.display()), 560.0, 520.0);
                format!("I read {} characters from your photo; they're on the clipboard.", text.chars().count())
            }
            Ok(_) => "The photo arrived, but I found no text on it.".to_string(),
            Err(e) => format!("The photo arrived, but reading it failed: {e}"),
        }
    } else {
        let _ = crate::platform::open(&path.display().to_string());
        format!("{name} arrived from your phone ({:.1} MB) and is open.", bytes.len() as f64 / 1_048_576.0)
    };
    info!("[AIRDROP] {summary} ({})", path.display());
    stark.features.airdrop.note_received(summary.clone());
    let _ = stark.events.send(crate::stark::StarkEvent::Notice(summary.clone()));
    json!({ "ok": true, "message": summary, "saved": path.display().to_string() })
}

pub fn tool_definition() -> Value {
    json!({"type": "function", "function": {
        "name": "beam_to_device",
        "description": "Stark Air-Drop: send content to Sir's phone or iPad (mobile satellite) — content \"clipboard\", \"selection\", \"screenshot\", a file path, or literal text/link. target \"pc\" explains how to send from the phone to the PC (photos can be read into the clipboard).",
        "parameters": {"type": "object", "properties": {
            "content": {"type": "string"},
            "file": {"type": "boolean", "description": "content names a file or a folder of his, \"the last screenshot\", \"the last download\" or \"the selected files\""},
            "target": {"type": "string", "enum": ["phone", "iPad", "pc"]}
        }, "required": ["content"]}
    }})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_named_file_or_folder_goes_to_the_phone() {
        assert_eq!(command("Send my newest download to my iPad").unwrap()["target"], "iPad");
        assert_eq!(command("Send my newest download to my iPhone").unwrap()["target"], "phone");
        let content = |said: &str| command(said).map(|args| args["content"].as_str().unwrap_or("").to_string());
        for (said, what) in [
            ("Send the folder Projects from my desktop to my phone", "Desktop/Projects"),
            ("Send my Holiday Plans folder to my phone", "Holiday Plans"),
            ("Send the file report.pdf to my phone", "report.pdf"),
            ("Send my last screenshot to my phone", "the last screenshot"),
            ("Send my newest download to my iPhone", "the last download"),
            ("Send these files to my phone", "the selected files"),
            ("Send my last screenshot to my iPad", "the last screenshot"),
            ("Schick den Ordner Projekte vom Schreibtisch auf mein Handy", "Desktop/Projekte"),
            ("Schick den Ordner Projekte auf mein Handy", "Projekte"),
        ] {
            assert_eq!(content(said).as_deref(), Some(what), "{said}");
        }
        for said in ["Send this to my phone", "Send Max a message", "Send a message to my phone", "Put the timer on my phone", "Send the link to my phone"] {
            assert_eq!(content(said), None, "{said}");
        }
        let root = std::env::temp_dir().join(format!("jai_named_{}", std::process::id()));
        std::fs::create_dir_all(root.join("Holiday_Plans")).unwrap();
        std::fs::write(root.join("Report 2026.pdf"), "x").unwrap();
        let found = |name: &str| lies_in(std::slice::from_ref(&root), name).map(|path| path.file_name().unwrap().to_string_lossy().into_owned());
        let seen = (found("holiday plans"), found("report 2026"), found("report 2026.pdf"), found("nothing"));
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(seen, (Some("Holiday_Plans".into()), Some("Report 2026.pdf".into()), Some("Report 2026.pdf".into()), None));
    }

    #[test]
    fn shares_and_cards() {
        let d = AirDrop::default();
        let s = d.share(PathBuf::from("C:/x/report.pdf"));
        assert_eq!(file_card(s.id, &s.name), "AIRDROP|1|report.pdf");
        assert!(d.shared(1).is_some() && d.shared(2).is_none());
        assert_eq!(mime_of("a.JPG"), "image/jpeg");
    }
}
