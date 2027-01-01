//! Pictures and documents on WhatsApp (Sir chose it on 2026-12-04). What people send him is
//! fetched by the link and kept in a folder of its own beside the memory (`keep`), and:
//! - "show me the picture mom sent", "show my WhatsApp pictures": in the picture viewer, with
//!   the others kept beside it;
//! - "read me the document Max sent": its text on a card and read out; "what does the document
//!   Max sent say about the party?" is a question to that document (`docs::asked`);
//! - "send mom the last screenshot", "send Max my last clip": his newest screenshot or clip, asked first like any message (the
//!   card's text is `PICTURE` or `FILM` and the file's path; `WhatsApp::send_now` sends the file).

use crate::kit::say;
use crate::tools::ToolContext;
use crate::pattern::Regex;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

pub const TOOL: &str = "whatsapp_media";
const KIND: &str = "whatsapp_media";
/// A message that is a picture from this PC: this, then the file's path.
pub const PICTURE: &str = "Picture: ";
/// And one that is a film.
pub const FILM: &str = "Video: ";
/// How many megabytes WhatsApp takes as a film.
const MOST_MB: f64 = 16.0;

/// The file a message stands for, and whether it is a film.
pub fn attached(text: &str) -> Option<(&Path, bool)> {
    let file = |kind: &str| text.strip_prefix(kind).map(Path::new);
    file(PICTURE).map(|path| (path, false)).or_else(|| file(FILM).map(|path| (path, true)))
}

/// Something sent to Sir, fetched by the link: kept in the list. (`from`: his name for the
/// sender; `chat`: the chat's address.)
pub fn keep(from: &str, chat: &str, path: &Path, kind: &str, caption: &str) {
    if let Err(why) = crate::kit::put(KIND, &crate::kit::stamp(), &json!({"from": from, "chat": chat, "path": path, "kind": kind, "caption": caption})) {
        tracing::warn!("[WHATSAPP] A {kind} from {from} was fetched but not listed: {why}");
    }
}

/// What was kept, newest first: (from, chat, path, kind).
fn kept() -> Vec<(String, String, PathBuf, String)> {
    let mut all: Vec<(String, Value)> = crate::kit::list(KIND).into_iter().map(|(key, v, _)| (key, v)).collect();
    all.sort_by(|a, b| b.0.cmp(&a.0));
    all.into_iter()
        .map(|(_, v)| (v["from"].as_str().unwrap_or("").to_string(), v["chat"].as_str().unwrap_or("").to_string(), PathBuf::from(v["path"].as_str().unwrap_or("")), v["kind"].as_str().unwrap_or("").to_string()))
        .filter(|(_, _, path, _)| path.is_file())
        .collect()
}

/// The newest kept of a kind, from the person Sir names (his name for them, or their chat).
fn newest(kind: &str, from: Option<(&str, &str)>) -> Option<(String, PathBuf)> {
    kept()
        .into_iter()
        .find(|(name, chat, _, k)| k == kind && from.is_none_or(|(person, to)| name.eq_ignore_ascii_case(person) || (!to.is_empty() && chat == to)))
        .map(|(name, _, path, _)| (name, path))
}

/// The person Sir names, as WhatsApp knows them: (name, chat or number).
fn person(tools: &ToolContext, who: &str) -> Result<(String, String), String> {
    let cc = tools.config.read(|c| c.whatsapp.default_country_code.clone());
    tools.stark.whatsapp.who(&tools.stark.contacts, who, &cc).map(|p| (p.name, p.to))
}

/// The document someone sent (for a question to it: `docs::document`).
pub fn document_from(tools: &ToolContext, who: &str) -> Result<PathBuf, String> {
    let (name, to) = person(tools, who)?;
    newest("document", Some((&name, &to))).map(|(_, path)| path).ok_or_else(|| format!("{name} hasn't sent you a document since I was linked, Sir."))
}

fn re(pattern: &str) -> Regex {
    Regex::new(&pattern.replace("{WA}", "what ?s ?app")).expect("a WhatsApp media phrase")
}

/// "the picture", "the photo", "das Bild".
const PIC: &str = r"(?:picture|photo|image|pic|foto|bild)";
static SHOW: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(r"^(?:show|open)\s+(?:me\s+)?(?:the\s+)?(?:last\s+|latest\s+|newest\s+)?{PIC}\s+(?:that\s+)?(?P<who>.+?)\s+(?:sent|send)(?:\s+me)?(?:\s+on\s+{{WA}})?$|^zeig\s+(?:mir\s+)?(?:das\s+)?(?:letzte\s+)?{PIC}\s+(?:von|das)\s+(?P<wer>.+?)(?:\s+geschickt\s+hat)?$"))
});
static SHOW_ALL: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^(?:show|open)\s+(?:me\s+)?(?:my|the)\s+(?:last\s+|latest\s+|newest\s+)?{{WA}}\s+{PIC}s?$|^zeig\s+(?:mir\s+)?(?:meine|die)\s+(?:letzten\s+)?{{WA}}\s+(?:bilder|fotos)$")));
static READ: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^read\s+(?:me\s+)?(?:out\s+)?(?:the\s+)?(?:last\s+|latest\s+)?(?:document|pdf|file|letter)\s+(?:that\s+)?(?P<who>.+?)\s+(?:sent|send)(?:\s+me)?(?:\s+(?:out|aloud))?(?:\s+on\s+{WA})?$|^lies\s+(?:mir\s+)?(?:das\s+)?(?:dokument|pdf)\s+(?:von|das)\s+(?P<wer>.+?)(?:\s+geschickt\s+hat)?\s+vor$")
});
static SEND: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^send\s+(?P<who>.+?)\s+(?:the|my)\s+(?:last|latest|newest)\s+screenshot(?:\s+on\s+{WA})?$|^send\s+(?:the|my)\s+(?:last|latest|newest)\s+screenshot\s+to\s+(?P<who2>.+?)(?:\s+on\s+{WA})?$|^schick\s+(?P<wer>.+?)\s+(?:den|meinen)\s+letzten\s+screenshot$")
});

/// Whether a file goes to somebody: none of his own devices, and no place that is no person's.
fn somebody(to: &str) -> bool {
    // (And "send Max a message about the clip" sends words.)
    const NOBODY: &str = " phone handy pc laptop tablet ipad iphone computer tv fernseher discord telegram chat server clipboard trash me mir everyone everybody all alle message text note mail link about über nachricht a an eine ";
    to.split_whitespace().count() <= 3 && !to.split_whitespace().any(|word| NOBODY.contains(&format!(" {word} ")))
}

/// "Send it to Max" behind what has just made a clip (`film`) or a screenshot: the order for that file.
pub fn sends_it(clause: &str, film: bool) -> Option<Value> {
    static IT: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:(?:then|also|please|dann|bitte)\s+)*(?:(?:send|forward|share)\s+(?:it|that|this|the\s+(?:clip|screenshot|picture|video))\s+(?:to|with)\s+(?P<who>.+?)|(?:send|forward)\s+(?P<who2>.+?)\s+(?:it|that|the\s+(?:clip|screenshot|picture|video))",
            r"|schicke?\s+(?:es|das|ihn|den\s+clip|das\s+bild)\s+(?:an\s+)?(?P<wer>.+?)|schicke?\s+(?P<wer2>.+?)\s+(?:es|das|den\s+clip|das\s+bild))(?:\s+(?:on|auf|über)\s+{WA})?$"
        ))
    });
    let s = crate::intents::normalize_phrase(clause);
    let c = IT.captures(&s)?;
    let to = ["who", "who2", "wer", "wer2"].iter().find_map(|g| c.name(g))?.as_str().trim();
    somebody(to).then(|| json!({"action": if film { "send_clip" } else { "send_screenshot" }, "to": to}))
}

/// A WhatsApp picture or document order: the tool's arguments.
pub fn command(s: &str) -> Option<Value> {
    let s = s.trim().trim_end_matches(['?', '.', '!']).trim();
    let who = |c: &regex::Captures| ["who", "who2", "wer", "wer2"].iter().find_map(|g| c.name(g)).map(|m| m.as_str().trim().to_string());
    if SHOW_ALL.is_match(s) {
        return Some(json!({"action": "show"}));
    }
    if let Some(c) = SHOW.captures(s) {
        // ("Das Bild von Neuschwanstein" may be a picture of something: `or_web`.)
        let web = c.name("wer").is_some() && !s.ends_with("geschickt hat");
        return Some(if web { json!({"action": "show", "from": who(&c)?, "or_web": true}) } else { json!({"action": "show", "from": who(&c)?}) });
    }
    if let Some(c) = READ.captures(s) {
        return Some(json!({"action": "read", "from": who(&c)?}));
    }
    static CLIP: LazyLock<Regex> = LazyLock::new(|| {
        const LAST: &str = r"(?:(?:last|latest|newest|letzten|neuesten)\s+)?(?:clip|replay)";
        re(&format!(
            r"^(?:send|forward)\s+(?P<who>.+?)\s+(?:the|my)\s+{LAST}(?:\s+on\s+{{WA}})?$|^(?:send|forward|share)\s+(?:the|my)\s+{LAST}\s+(?:to|with)\s+(?P<who2>.+?)(?:\s+on\s+{{WA}})?$|^schicke?\s+(?P<wer>.+?)\s+(?:den|meinen)\s+{LAST}(?:\s+(?:auf|über)\s+{{WA}})?$|^schicke?\s+(?:den|meinen)\s+{LAST}\s+an\s+(?P<wer2>.+?)(?:\s+(?:auf|über)\s+{{WA}})?$"
        ))
    });
    let (c, action) = CLIP.captures(s).map(|c| (c, "send_clip")).or_else(|| SEND.captures(s).map(|c| (c, "send_screenshot")))?;
    // ("Send the last screenshot to my phone" is the phone's.)
    who(&c).filter(|to| somebody(to)).map(|to| json!({"action": action, "to": to}))
}

/// Puts a file up as a message that waits for Sir's yes, and says what it is (never its path).
async fn ask(tools: &ToolContext, to: &str, kind: &str, file: &Path, named: &str) -> Result<String, String> {
    const PUT_UP: &str = "Prepared a WhatsApp message to ";
    let told = crate::whatsapp_client::run_tool(tools, "send_whatsapp_message", &json!({"recipient_name_or_phone": to, "message_text": format!("{kind}{}", file.display())})).await?;
    let Some(who) = told.split(PUT_UP).nth(1).and_then(|rest| rest.split([':', '(']).next()).map(|who| who.trim().to_string()) else { return Ok(told) };
    Ok(say(told, format!("Ready to send to {who}: {named}. Shall I send it, Sir?")))
}

pub async fn run(tools: &ToolContext, args: &Value) -> Result<String, String> {
    let from = args["from"].as_str().filter(|f| !f.is_empty());
    match args["action"].as_str().unwrap_or("") {
        "show" => {
            let person = match from.map(|who| person(tools, who)).transpose() {
                // (No one who writes to him: a picture of it, from the web.)
                Err(_) if args["or_web"] == true => return crate::image_viewer::run_tool(tools, &json!({"query": from})).await,
                found => found?,
            };
            let (name, path) = newest("picture", person.as_ref().map(|(n, t)| (n.as_str(), t.as_str()))).ok_or_else(|| match &person {
                Some((name, _)) => format!("{name} hasn't sent you a picture since I was linked, Sir."),
                None => "Nobody has sent you a picture on WhatsApp since I was linked, Sir.".to_string(),
            })?;
            crate::image_viewer::run_tool(tools, &json!({"path": path})).await?;
            Ok(say(format!("The picture from {name}."), format!("Here's the picture from {name}, Sir.")))
        }
        "read" => {
            let who = from.ok_or("Whose document, Sir?")?;
            let path = document_from(tools, who)?;
            let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let p = path.clone();
            let pages = tokio::task::spawn_blocking(move || crate::docs::pages(&p)).await.map_err(|e| e.to_string())??;
            let text = pages.join("\n").trim().to_string();
            if text.is_empty() {
                return Err(format!("{name} holds no text I can read, Sir."));
            }
            crate::kit::show_text("whatsapp_document", &format!("WHATSAPP // {}", name.to_uppercase()), &text.chars().take(6000).collect::<String>(), [520.0, 420.0]);
            // (Read out: its beginning; all of it is on the card.)
            let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
            let mut spoken: String = flat.chars().take(700).collect();
            if spoken.len() < flat.len() {
                if let Some(end) = spoken.rfind(['.', '!', '?']) {
                    spoken.truncate(end + 1);
                }
            }
            Ok(say(format!("{name} is on the board."), spoken))
        }
        "send_screenshot" => {
            let to = args["to"].as_str().ok_or("To whom, Sir?")?;
            let shot = tokio::task::spawn_blocking(crate::image_viewer::latest_screenshot).await.map_err(|e| e.to_string())?.ok_or("I found no screenshot on this PC, Sir.")?;
            ask(tools, to, PICTURE, &shot, "your last screenshot").await
        }
        "send_clip" => {
            let to = args["to"].as_str().ok_or("To whom, Sir?")?;
            let clip = tokio::task::spawn_blocking(crate::instant_replay::last_clip).await.map_err(|e| e.to_string())?.ok_or("There is no clip yet, Sir.")?;
            let film = crate::film_share::fit(&clip, MOST_MB).await?;
            ask(tools, to, FILM, &film, "your last clip").await
        }
        other => Err(format!("WhatsApp media can't '{other}'.")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sir chose it on 2026-12-04: "show me the picture mom sent", "read me the document Max
    /// sent", "send mom the last screenshot".
    #[test]
    fn whatsapp_pictures_and_documents_are_asked_for() {
        assert_eq!(command("show me the picture mom sent"), Some(json!({"action": "show", "from": "mom"})));
        assert_eq!(command("open the photo that max sent me on whatsapp"), Some(json!({"action": "show", "from": "max"})));
        assert_eq!(command("show my whatsapp pictures"), Some(json!({"action": "show"})));
        assert_eq!(command("zeig mir das bild von mama"), Some(json!({"action": "show", "from": "mama", "or_web": true})));
        assert_eq!(command("zeig mir das bild das mama geschickt hat"), Some(json!({"action": "show", "from": "mama"})));
        assert_eq!(command("zeig mir ein bild von neuschwanstein"), None, "a picture of something: the web's");
        assert_eq!(command("read me the document max sent"), Some(json!({"action": "read", "from": "max"})));
        assert_eq!(command("lies mir das dokument von max vor"), Some(json!({"action": "read", "from": "max"})));
        assert_eq!(command("send mom the last screenshot"), Some(json!({"action": "send_screenshot", "to": "mom"})));
        assert_eq!(command("send the latest screenshot to max on whatsapp"), Some(json!({"action": "send_screenshot", "to": "max"})));
        for said in ["send max my last clip", "send my last clip to max", "send the clip to max on whatsapp", "schick max meinen letzten clip", "schick den clip an max"] {
            assert_eq!(command(said), Some(json!({"action": "send_clip", "to": "max"})), "{said}");
        }
        for other in ["send the clip to my phone", "send my last clip to discord", "send the last clip to the tv", "send max a message about the clip"] {
            assert_eq!(command(other), None, "{other}");
        }
        assert_eq!(sends_it("send it to Max", true), Some(json!({"action": "send_clip", "to": "max"})));
        assert_eq!(sends_it("schick es an Mama", false), Some(json!({"action": "send_screenshot", "to": "mama"})));
        assert!(["send it to my phone", "send it to Discord", "send it to everyone", "send Max a message"].iter().all(|other| sends_it(other, true).is_none()));
        assert_eq!(attached("Video: /a/clip.mp4"), Some((Path::new("/a/clip.mp4"), true)));
        assert_eq!((attached("Picture: /a/b.png").map(|(_, film)| film), attached("Videos are fun")), (Some(false), None));
        for not in ["send the last screenshot to my phone", "show me the picture", "show my pictures", "send mom a picture of a cat", "read me the news"] {
            assert_eq!(command(not), None, "{not}");
        }
    }

    #[test]
    fn its_examples_take_their_road() {
        let _dock = crate::hud_dock::test_lock();
        let feature = crate::changes::EXPLANATIONS.iter().find(|e| e.id == "whatsapp_media").expect("explained");
        for said in feature.say {
            assert_eq!(crate::phrasings::route(&crate::wake::canon(said)).map(|(tool, _)| tool.to_string()).as_deref(), Some(TOOL), "{said}");
        }
    }

    #[test]
    fn what_was_kept_is_found_by_kind_and_sender() {
        let _kit = crate::kit::test_lock();
        let dir = std::env::temp_dir().join(format!("jai-wa-media-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (a, b, c) = (dir.join("1.jpg"), dir.join("2.jpg"), dir.join("plan.pdf"));
        for f in [&a, &b, &c] {
            std::fs::write(f, b"x").unwrap();
        }
        keep("Mama", "111@lid", &a, "picture", "");
        keep("Max Mustermann", "222@lid", &b, "picture", "Look!");
        keep("Mama", "111@lid", &c, "document", "");
        keep("Mama", "111@lid", &dir.join("gone.jpg"), "picture", "");
        assert_eq!(newest("picture", None), Some(("Max Mustermann".to_string(), b.clone())), "the newest that is still there");
        assert_eq!(newest("picture", Some(("mama", ""))), Some(("Mama".to_string(), a.clone())));
        assert_eq!(newest("picture", Some(("Mum", "111@lid"))).map(|(_, p)| p), Some(a.clone()), "by the chat when the name differs");
        assert_eq!(newest("document", Some(("Max Mustermann", "222@lid"))), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
