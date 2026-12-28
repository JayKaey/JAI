//! Sir's documents by what they say (he chose both on 2026-12-04):
//! - "Where did I write about the tax return?": a private index of the text inside his
//!   documents (PDF, Word, text) in Documents, Desktop and Downloads, kept up to date in the
//!   background (`start`) in two tables of the memory database, and found by their words
//!   (`find`, the kit tool `find_in_my_files`).
//! - "What does this PDF say about the deadline?": the document selected in the file manager,
//!   open in front, or named, read page by page; the parts that hold the question's words go to
//!   the language model, which answers from them and names the page (`asked`, `answer`).
//!
//! Nothing of it leaves the PC. A scripted session and the tests have no index (no database).

use crate::kit::say;
use crate::pattern::{re, Regex};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, UNIX_EPOCH};

pub const TOOL: &str = "find_in_my_files";
/// The kinds of document read.
const KINDS: &[&str] = &["pdf", "docx", "txt", "md"];
/// Larger files are passed over (a scanned book, a log).
const LARGEST: u64 = 30 * 1024 * 1024;

static DB: Mutex<Option<String>> = Mutex::new(None);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Where the index is kept. Not called in a scripted session.
pub fn set_db(path: &str) {
    *lock(&DB) = Some(path.to_string());
}

fn open() -> Option<Connection> {
    let db = lock(&DB).clone()?;
    let conn = Connection::open(db).ok()?;
    conn.busy_timeout(Duration::from_secs(5)).ok()?;
    tables(&conn).ok()?;
    Some(conn)
}

fn tables(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE VIRTUAL TABLE IF NOT EXISTS doc_text USING fts5(path UNINDEXED, name, body, tokenize = 'unicode61 remove_diacritics 2');
         CREATE TABLE IF NOT EXISTS doc_seen (path TEXT PRIMARY KEY, mtime INTEGER NOT NULL);",
    )
}

// ------------------------------------------------------------------- a document's text ----

/// A document's text page by page (one page for a kind that has none).
pub fn pages(path: &Path) -> Result<Vec<String>, String> {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let size = std::fs::metadata(path).map_err(|e| format!("{name} could not be read: {e}"))?.len();
    if size > LARGEST {
        return Err(format!("{name} is too large to read ({} MB).", size / (1024 * 1024)));
    }
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    let bytes = std::fs::read(path).map_err(|e| format!("{name} could not be read: {e}"))?;
    match ext.as_str() {
        // (A PDF the reader cannot take apart is a PDF without text, not a crash.)
        "pdf" => std::panic::catch_unwind(|| pdf_extract::extract_text_from_mem_by_pages(&bytes))
            .map_err(|_| format!("{name} could not be read."))?
            .map_err(|e| format!("{name} could not be read: {e}")),
        "docx" => zip_entry(&bytes, "word/document.xml").map(|xml| vec![word_text(&String::from_utf8_lossy(&xml))]).ok_or_else(|| format!("{name} holds no Word text.")),
        _ if bytes.iter().take(4096).filter(|b| **b == 0).count() > 4 => Err(format!("{name} is not a text file.")),
        _ => Ok(vec![String::from_utf8_lossy(&bytes).to_string()]),
    }
}

/// One file of a zip archive (a Word document is one): stored or deflated.
pub(crate) fn zip_entry(zip: &[u8], name: &str) -> Option<Vec<u8>> {
    let u16_at = |i: usize| Some(u16::from_le_bytes(zip.get(i..i + 2)?.try_into().ok()?) as usize);
    let u32_at = |i: usize| Some(u32::from_le_bytes(zip.get(i..i + 4)?.try_into().ok()?) as usize);
    // The end of the central directory: its signature within the last 64 KiB.
    let last = zip.len().checked_sub(22)?;
    let end = (last.saturating_sub(65_535)..=last).rev().find(|&i| zip[i..i + 4] == [0x50, 0x4b, 0x05, 0x06])?;
    let (count, mut at) = (u16_at(end + 10)?, u32_at(end + 16)?);
    for _ in 0..count {
        if zip.get(at..at + 4)? != [0x50, 0x4b, 0x01, 0x02] {
            return None;
        }
        let (method, size, name_len, extra, comment, local) = (u16_at(at + 10)?, u32_at(at + 20)?, u16_at(at + 28)?, u16_at(at + 30)?, u16_at(at + 32)?, u32_at(at + 42)?);
        if zip.get(at + 46..at + 46 + name_len)? == name.as_bytes() {
            let data = local + 30 + u16_at(local + 26)? + u16_at(local + 28)?;
            let raw = zip.get(data..data + size)?;
            return match method {
                0 => Some(raw.to_vec()),
                8 => miniz_oxide::inflate::decompress_to_vec(raw).ok(),
                _ => None,
            };
        }
        at += 46 + name_len + extra + comment;
    }
    None
}

/// The words of a Word document's XML: a paragraph a line.
fn word_text(xml: &str) -> String {
    static TAG: LazyLock<Regex> = LazyLock::new(|| re(r"<[^>]*>"));
    let xml = xml.replace("</w:p>", "\n").replace("<w:tab/>", "\t").replace("<w:br/>", "\n");
    TAG.replace_all(&xml, "").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

/// A file read on a thread of its own, given up on after a minute (a PDF can take the reader
/// round in circles).
fn pages_within(path: &Path, time: Duration) -> Result<Vec<String>, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    let p = path.to_path_buf();
    std::thread::Builder::new().name("jai-doc-read".into()).stack_size(16 * 1024 * 1024).spawn(move || drop(tx.send(pages(&p)))).map_err(|e| e.to_string())?;
    rx.recv_timeout(time).map_err(|_| "it took too long to read".to_string())?
}

// --------------------------------------------------------------------------- the index ----

/// The folders read: Documents, Desktop and Downloads.
fn folders() -> Vec<PathBuf> {
    ["Documents", "Desktop", "Downloads"].iter().map(|f| crate::features::user_folder(f)).filter(|f| f.is_dir()).collect()
}

fn skipped(entry: &walkdir::DirEntry) -> bool {
    let name = entry.file_name().to_string_lossy();
    entry.depth() > 0 && entry.file_type().is_dir() && (name.starts_with('.') || name.starts_with('$') || matches!(name.as_ref(), "node_modules" | "target" | "AppData" | "My Games"))
}

fn mtime(meta: &std::fs::Metadata) -> i64 {
    meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64)
}

/// One pass over the folders: new and changed documents read, gone ones dropped. (`go`: false
/// stops it; `rest` is called between two files read.) How many were read.
fn pass(conn: &Connection, folders: &[PathBuf], go: &dyn Fn() -> bool, rest: &dyn Fn()) -> rusqlite::Result<usize> {
    let seen: HashMap<String, i64> = conn.prepare("SELECT path, mtime FROM doc_seen")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.flatten().collect();
    let mut found = HashSet::new();
    let mut read = 0;
    for folder in folders {
        for entry in walkdir::WalkDir::new(folder).max_depth(8).into_iter().filter_entry(|e| !skipped(e)).flatten() {
            if !go() {
                return Ok(read);
            }
            let path = entry.path();
            let kind = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
            if !entry.file_type().is_file() || !KINDS.contains(&kind.as_str()) {
                continue;
            }
            let (Ok(meta), key) = (entry.metadata(), path.to_string_lossy().to_string()) else { continue };
            found.insert(key.clone());
            let when = mtime(&meta);
            if seen.get(&key) == Some(&when) {
                continue;
            }
            // (What cannot be read is kept as read, without words: it is not tried again until
            // it changes.)
            let body = pages_within(path, Duration::from_secs(60)).map(|p| p.join("\n")).unwrap_or_default();
            let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            conn.execute("DELETE FROM doc_text WHERE path = ?1", [&key])?;
            conn.execute("INSERT INTO doc_text (path, name, body) VALUES (?1, ?2, ?3)", params![key, name, body])?;
            conn.execute("INSERT OR REPLACE INTO doc_seen (path, mtime) VALUES (?1, ?2)", params![key, when])?;
            read += 1;
            rest();
        }
    }
    for gone in seen.keys().filter(|p| !found.contains(*p) && folders.iter().any(|f| Path::new(p).starts_with(f))) {
        conn.execute("DELETE FROM doc_text WHERE path = ?1", [gone])?;
        conn.execute("DELETE FROM doc_seen WHERE path = ?1", [gone])?;
    }
    Ok(read)
}

/// The index kept up to date: a first pass two minutes after the start, then every half hour,
/// one file at a time and never while a game is in front. Not in a scripted session or a test.
pub fn start(stop: tokio_util::sync::CancellationToken) {
    if cfg!(test) || crate::platform::in_test_session() || lock(&DB).is_none() {
        return;
    }
    let _ = std::thread::Builder::new().name("jai-docs".into()).spawn(move || {
        let wait = |secs: u64| (0..secs).all(|_| !stop.is_cancelled() && { std::thread::sleep(Duration::from_secs(1)); true });
        if !wait(120) {
            return;
        }
        loop {
            if let Some(conn) = open() {
                let rest = || {
                    std::thread::sleep(Duration::from_millis(40));
                    while crate::hud_feel::game_on_screen() && !stop.is_cancelled() {
                        std::thread::sleep(Duration::from_secs(20));
                    }
                };
                match pass(&conn, &folders(), &|| !stop.is_cancelled(), &rest) {
                    Ok(0) => {}
                    Ok(n) => tracing::info!("[DOCS] {n} document(s) read into the index"),
                    Err(e) => tracing::warn!("[DOCS] The index pass failed: {e}"),
                }
            }
            if !wait(30 * 60) {
                return;
            }
        }
    });
}

/// The words of a question worth searching for (no "the", "about", "where").
pub(crate) fn content_words(text: &str) -> Vec<String> {
    const SMALL: &[&str] = &[
        "the", "a", "an", "of", "for", "about", "on", "in", "to", "and", "or", "my", "i", "is", "it", "that", "this", "what", "where", "did", "do", "does", "say", "says", "with", "was", "when", "how", "which", "der", "die", "das",
        "den", "dem", "ein", "eine", "über", "zu", "zum", "zur", "und", "oder", "mein", "meine", "ich", "ist", "was", "wo", "wann", "wie", "steht", "von", "im", "am",
    ];
    let mut words: Vec<String> = crate::ear::words(text).into_iter().filter(|w| !SMALL.contains(&w.as_str())).collect();
    words.dedup();
    words
}

/// The documents that hold the words: (path, name, the place where they stand), best first.
fn search(conn: &Connection, words: &[String]) -> Vec<(String, String, String)> {
    let query = |join: &str| words.iter().map(|w| format!("\"{w}\"*")).collect::<Vec<_>>().join(join);
    let run = |q: String| -> Vec<(String, String, String)> {
        conn.prepare("SELECT path, name, snippet(doc_text, 2, '', '', '…', 14) FROM doc_text WHERE doc_text MATCH ?1 ORDER BY bm25(doc_text, 0.0, 4.0, 1.0) LIMIT 5")
            .and_then(|mut s| s.query_map([q], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map(|rows| rows.flatten().collect()))
            .unwrap_or_default()
    };
    // (All the words first; then any of them.)
    let all = run(query(" AND "));
    if all.is_empty() && words.len() > 1 { run(query(" OR ")) } else { all }
}

// ------------------------------------------------------------------- finding by words ----

static FIND: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:where\s+did\s+i\s+(?:write|put|save|keep|note)\s+(?:something\s+|anything\s+|down\s+)?(?:about|on)|(?:find|search\s+for|look\s+for)\s+(?:the\s+|my\s+)?(?:word\s+|text\s+)?(?:files?|docs?|documents?|pdfs?)\s+(?:(?:that\s+)?i\s+(?:wrote|made|saved)\s+)?(?:about|on|with|mentioning|that\s+(?:mentions?|says?|talks?\s+about))|(?:find|search\s+for|look\s+for)\s+(?:the\s+|my\s+)?(?:essay|paper|report|presentation|homework)\s+(?:(?:that\s+)?i\s+wrote\s+)?about|which\s+(?:file|document|pdf)\s+(?:mentions|says|talks\s+about|is\s+about|has)|in\s+which\s+(?:file|document)\s+did\s+i\s+write\s+about)\s+(?P<q>.+)$|^(?:wo\s+habe\s+ich\s+(?:etwas\s+|was\s+)?(?:über|zu|zum|zur)\s+(?P<q2>.+?)\s+(?:geschrieben|gespeichert)|(?:in\s+)?welche(?:r|m)?\s+(?:datei|dokument)\s+(?:steht|stand)\s+(?:etwas\s+|was\s+)?(?:über|zu|zum|zur|von)\s+(?P<q3>.+?)|finde\s+(?:die\s+)?(?:dateien?|dokumente?)\s+(?:über|zu|zum|zur|mit)\s+(?P<q4>.+?))$")
});
static STATUS: LazyLock<Regex> = LazyLock::new(|| re(r"^how\s+many\s+(?:files|documents)\s+(?:have\s+you|did\s+you)\s+(?:read|learnt|learned|indexed)$|^wie\s+viele\s+(?:dateien|dokumente)\s+(?:hast\s+du|kennst\s+du)(?:\s+gelesen)?$"));

/// A "find in my files" order: the tool's arguments.
pub fn command(s: &str) -> Option<Value> {
    let s = s.trim().trim_end_matches(['?', '.', '!']).trim();
    if STATUS.is_match(s) {
        return Some(json!({"action": "status"}));
    }
    let c = FIND.captures(s)?;
    let q = ["q", "q2", "q3", "q4"].iter().find_map(|g| c.name(g))?.as_str();
    (!content_words(q).is_empty()).then(|| json!({"action": "find", "words": q}))
}

fn folder_name(path: &str) -> String {
    let parent = Path::new(path).parent().unwrap_or(Path::new(""));
    folders().into_iter().find(|f| parent.starts_with(f)).map_or_else(|| parent.display().to_string(), |f| format!("your {}", f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()))
}

pub fn run(args: &Value) -> Result<String, String> {
    let conn = open().ok_or("My index of your documents isn't kept in this session, Sir.")?;
    if args["action"] == "status" {
        let n: i64 = conn.query_row("SELECT count(*) FROM doc_text WHERE body <> ''", [], |r| r.get(0)).unwrap_or(0);
        return Ok(say(format!("{n} documents of your Documents, Desktop and Downloads are read into my index."), format!("I've read {n} of your documents, Sir.")));
    }
    let asked = args["words"].as_str().unwrap_or("");
    let found = search(&conn, &content_words(asked));
    let Some((first, name, _)) = found.first() else {
        let asked = crate::kit_notes::to_him(asked);
        return Ok(say(format!("None of your documents mentions {asked}."), format!("None of your documents mentions {asked}, Sir.")));
    };
    let text = found.iter().map(|(path, name, place)| format!("{}\n{}\n{}", name.to_uppercase(), Path::new(path).parent().map(|p| p.display().to_string()).unwrap_or_default(), place.replace('\n', " "))).collect::<Vec<_>>().join("\n\n");
    crate::kit::show_text("docs_found", "FOUND IN YOUR FILES", &text, [520.0, 80.0 + 70.0 * found.len() as f32]);
    let more = match found.len() {
        1 => String::new(),
        n => format!(" and {} more", n - 1),
    };
    Ok(say(format!("{name} in {}{more}.", folder_name(first)), format!("It's in {name}, in {}, Sir{}.", folder_name(first), if more.is_empty() { "" } else { ". The others are on the board" })))
}

// ------------------------------------------------------------------ asking a document ----

/// A question to a document: what is asked, and the document's name when Sir said one.
#[derive(Debug, PartialEq)]
pub struct Asked {
    pub question: String,
    pub named: Option<String>,
    /// Who sent it on WhatsApp ("the document Max sent").
    pub from: Option<String>,
}

static ASK: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:what\s+does\s+the\s+(?:pdf|document|file|letter)\s+(?:that\s+)?(?P<w>.+?)\s+sent(?:\s+me)?(?:\s+on\s+whats\s?app)?\s+(?:say|tell\s+me|state|mention)\s+(?:about|on|regarding)\s+(?P<q0>.+)|what\s+does\s+(?:this|that|the)\s+(?:pdf|document|file|letter|contract|paper|text)(?:\s+(?:say|tell\s+me|state|mention|write))?\s+(?:about|on|regarding)\s+(?P<q>.+)|what\s+does\s+(?:my|the)\s+(?P<n2>.+?)\s+(?:pdf|document|file|letter|contract)(?:\s+(?:say|tell\s+me|state|mention))?\s+(?:about|on|regarding)\s+(?P<q2>.+)|(?:in|according\s+to)\s+(?:this|that)\s+(?:pdf|document|file|letter|contract)\s+(?P<q3>.+)|(?:in|according\s+to)\s+(?:my|the)\s+(?P<n4>.+?)\s+(?:pdf|document|letter|contract)\s+(?P<q4>.+)|(?:ask|search)\s+(?:this|the)\s+(?:pdf|document|file)\s+(?:about|for)\s+(?P<q5>.+)|was\s+steht\s+in\s+(?:diesem|dieser|dem|der)\s+(?:pdf|dokument|datei|brief|vertrag)\s+(?:über|zu|zum|zur|von)\s+(?P<q6>.+)|was\s+steht\s+in\s+(?:meinem|meiner)\s+(?P<n7>.+?)\s*(?:pdf|dokument|datei|brief|vertrag)\s+(?:über|zu|zum|zur|von)\s+(?P<q7>.+))$")
});

/// "What does this PDF say about the deadline?" (None: no question to a document).
pub fn asked(text: &str) -> Option<Asked> {
    let words = crate::ear::words(text).join(" ");
    let s = words.trim_start_matches("jai ").trim_start_matches("jay ");
    let c = ASK.captures(s)?;
    let question = ["q0", "q", "q2", "q3", "q4", "q5", "q6", "q7"].iter().find_map(|g| c.name(g))?.as_str().to_string();
    let named = ["n2", "n4", "n7"].iter().find_map(|g| c.name(g)).map(|n| n.as_str().to_string());
    let from = c.name("w").map(|w| w.as_str().to_string());
    Some(Asked { question, named, from })
}

/// A document read into the index whose name holds these words (the newest of equals).
fn by_name(name: &str) -> Option<PathBuf> {
    let conn = open()?;
    let words = content_words(name);
    if words.is_empty() {
        return None;
    }
    let q = format!("name : ({})", words.iter().map(|w| format!("\"{w}\"*")).collect::<Vec<_>>().join(" AND "));
    let paths: Vec<String> = conn.prepare("SELECT path FROM doc_text WHERE doc_text MATCH ?1").ok()?.query_map([q], |r| r.get(0)).ok()?.flatten().collect();
    paths.into_iter().map(PathBuf::from).filter(|p| p.is_file()).max_by_key(|p| std::fs::metadata(p).map(|m| mtime(&m)).unwrap_or(0))
}

/// The document a window shows by its title ("Steuer 2025.pdf - Adobe Acrobat Reader").
fn from_title(title: &str) -> Option<PathBuf> {
    static FILE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)([^\\/:*?<>|]+?\.(?:pdf|docx|txt|md))\b"));
    let file = FILE.captures(title)?.get(1)?.as_str().trim().to_string();
    let conn = open()?;
    let paths: Vec<String> = conn.prepare("SELECT path FROM doc_seen").ok()?.query_map([], |r| r.get(0)).ok()?.flatten().collect();
    paths.into_iter().map(PathBuf::from).find(|p| p.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(&file)))
}

/// The document Sir means: named, selected in the file manager, or open in front.
async fn document(tools: &crate::tools::ToolContext, named: Option<&str>, from: Option<&str>) -> Result<PathBuf, String> {
    if let Some(who) = from {
        return crate::whatsapp_media::document_from(tools, who);
    }
    if let Some(name) = named {
        return by_name(name).ok_or_else(|| format!("I know no document called {name}, Sir."));
    }
    if let Ok((_, items)) = crate::kit_files::selection(tools).await {
        if let Some(file) = items.into_iter().find(|p| p.extension().and_then(|e| e.to_str()).is_some_and(|e| KINDS.contains(&e.to_lowercase().as_str()))) {
            return Ok(file);
        }
    }
    crate::platform::foreground_title().and_then(|t| from_title(&t)).ok_or_else(|| "Which document, Sir? Select it in the file manager or open it, or say its name.".to_string())
}

/// The parts of a document that hold most of the question's words, with their pages (from 1),
/// in the order they stand: what the model reads, within `room` characters.
pub fn excerpts(pages: &[String], question: &str, room: usize) -> Vec<(usize, String)> {
    // (Words compared by their first five letters: "deadline" finds "deadlines".)
    let stem = |w: &str| w.chars().take(5).collect::<String>();
    let asked: HashSet<String> = content_words(question).iter().map(|w| stem(w)).collect();
    let mut parts: Vec<(usize, usize, usize, String)> = Vec::new();
    for (page, text) in pages.iter().enumerate() {
        let mut part = String::new();
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            if part.len() + line.len() > 700 && !part.is_empty() {
                parts.push((page + 1, parts.len(), 0, std::mem::take(&mut part)));
            }
            part.push_str(line);
            part.push(' ');
        }
        if !part.trim().is_empty() {
            parts.push((page + 1, parts.len(), 0, part));
        }
    }
    for part in &mut parts {
        let words: HashSet<String> = crate::ear::words(&part.3).iter().map(|w| stem(w)).collect();
        part.2 = asked.intersection(&words).count();
    }
    // The best first (a part with none of the words only when none has any: the beginning).
    parts.sort_by(|a, b| b.2.cmp(&a.2).then(a.1.cmp(&b.1)));
    let mut taken: Vec<(usize, usize, String)> = Vec::new();
    let mut used = 0;
    for (page, at, _, text) in parts {
        let text = text.trim().chars().take(room).collect::<String>();
        if used + text.len() > room && !taken.is_empty() {
            break;
        }
        used += text.len();
        taken.push((at, page, text));
    }
    taken.sort_by_key(|(at, _, _)| *at);
    taken.into_iter().map(|(_, page, text)| (page, text)).collect()
}

fn prompt(question: &str, parts: &[(usize, String)], paged: bool) -> String {
    let parts = parts.iter().map(|(page, text)| if paged { format!("[Page {page}] {text}") } else { text.clone() }).collect::<Vec<_>>().join("\n\n");
    format!("Question: {question}\n\nExcerpts:\n{parts}")
}

/// What Sir asked of a document, answered from it (the model reads the parts that hold the
/// question's words; without the model, the best part is quoted).
pub async fn answer(tools: &crate::tools::ToolContext, llm: &crate::runtime::LlmRuntime, asked: Asked) -> String {
    let path = match document(tools, asked.named.as_deref(), asked.from.as_deref()).await {
        Ok(path) => path,
        Err(why) => return why,
    };
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let read = { let p = path.clone(); tokio::task::spawn_blocking(move || pages_within(&p, Duration::from_secs(60))).await };
    let pages = match read {
        Ok(Ok(pages)) => pages,
        Ok(Err(why)) => return format!("I couldn't read {name}, Sir: {why}"),
        Err(e) => return format!("I couldn't read {name}, Sir: {e}"),
    };
    let paged = pages.len() > 1;
    let parts = excerpts(&pages, &asked.question, 2400);
    let Some((page, first)) = parts.first() else {
        return format!("{name} holds no text I can read, Sir. A scanned page is only a picture.");
    };
    let instruction = format!(
        "You answer Sir's question from excerpts of his document \"{name}\". Use only what the excerpts say, nothing else. {} If the excerpts do not answer it, say the document does not seem to say. One or two short sentences, in the language of the question.",
        if paged { "Begin with the page your answer comes from, like \"On page 3, …\"." } else { "" }
    );
    match crate::brain::one_shot(llm, &instruction, &prompt(&asked.question, &parts, paged), 300).await {
        Some(said) => said,
        None => {
            let quote: String = first.chars().take(240).collect();
            if paged { format!("On page {page} of {name} it says: {quote}…") } else { format!("{name} says: {quote}…") }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sir chose it on 2026-12-04: "where did I write about the tax return?" finds the
    /// document by what it says, read from a PDF, a Word file and a text file; a changed file
    /// is read again, a gone one dropped.
    #[test]
    fn documents_are_found_by_what_they_say() {
        let dir = std::env::temp_dir().join(format!("jai-docs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".hidden")).unwrap();
        std::fs::write(dir.join("notes.txt"), "Shopping list: milk, bread.\nCall Max Mustermann about the tax return on Monday.").unwrap();
        std::fs::write(dir.join("plan.md"), "# Holiday\nMusterstadt in June.").unwrap();
        std::fs::write(dir.join(".hidden").join("secret.txt"), "tax return").unwrap();
        std::fs::write(dir.join("letter.docx"), docx("<w:p><w:r><w:t>The deadline for the application is 12 March.</w:t></w:r></w:p>")).unwrap();
        let conn = Connection::open_in_memory().unwrap();
        tables(&conn).unwrap();
        let folders = [dir.clone()];
        assert_eq!(pass(&conn, &folders, &|| true, &|| ()).unwrap(), 3, "hidden folders are passed over");
        assert_eq!(pass(&conn, &folders, &|| true, &|| ()).unwrap(), 0, "what has not changed is not read again");
        let names = |q: &str| search(&conn, &content_words(q)).into_iter().map(|(_, name, _)| name).collect::<Vec<_>>();
        assert_eq!(names("the tax return"), ["notes.txt"]);
        assert_eq!(names("application deadline"), ["letter.docx"]);
        assert_eq!(names("holidays musterstadt"), ["plan.md"], "any of the words, when not all stand together");
        assert!(names("rocket").is_empty());
        std::fs::remove_file(dir.join("plan.md")).unwrap();
        pass(&conn, &folders, &|| true, &|| ()).unwrap();
        assert!(names("musterstadt").is_empty(), "a gone file is dropped");
        let _ = std::fs::remove_dir_all(&dir);

        assert_eq!(command("where did i write about the tax return"), Some(json!({"action": "find", "words": "the tax return"})));
        assert_eq!(command("find the files about my exam").map(|a| a["words"].clone()), Some(json!("my exam")));
        assert_eq!(command("find the word doc i wrote about volcanoes").map(|a| a["words"].clone()), Some(json!("volcanoes")));
        assert_eq!(command("find my essay about volcanoes").map(|a| a["words"].clone()), Some(json!("volcanoes")));
        assert_eq!(command("wo habe ich etwas über die steuererklärung geschrieben").map(|a| a["words"].clone()), Some(json!("die steuererklärung")));
        assert_eq!(command("how many documents have you read"), Some(json!({"action": "status"})));
        for not in ["where did i put my keys", "find my phone", "find files", "where did i write it"] {
            assert_eq!(command(not), None, "{not}");
        }
    }

    /// What the changes page tells him to say reaches the index without the model, and a
    /// question to a document reaches the document; "find my phone" stays where it was.
    #[test]
    fn document_orders_take_their_road() {
        let _dock = crate::hud_dock::test_lock();
        let road = |said: &str| crate::phrasings::route(&crate::wake::canon(said)).map(|(tool, _)| tool.to_string());
        let said = |id: &str| crate::changes::EXPLANATIONS.iter().find(|e| e.id == id).expect("explained").say;
        for line in said("find_in_my_files") {
            assert_eq!(road(line).as_deref(), Some(TOOL), "{line}");
        }
        for line in said("ask_a_document") {
            assert!(asked(line).is_some(), "{line}");
        }
        for other in ["Jay, find my phone.", "Jay, find the file report.pdf.", "Jay, where did I park?"] {
            assert_ne!(road(other).as_deref(), Some(TOOL), "{other}");
        }
    }

    /// A Word document: a zip holding word/document.xml, stored and deflated.
    fn docx(body: &str) -> Vec<u8> {
        let xml = format!("<?xml version=\"1.0\"?><w:document><w:body>{body}</w:body></w:document>");
        let data = miniz_oxide::deflate::compress_to_vec(xml.as_bytes(), 6);
        let name = b"word/document.xml";
        let mut zip = Vec::new();
        let local = |zip: &mut Vec<u8>| {
            zip.extend([0x50, 0x4b, 0x03, 0x04, 20, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            zip.extend((data.len() as u32).to_le_bytes());
            zip.extend((xml.len() as u32).to_le_bytes());
            zip.extend((name.len() as u16).to_le_bytes());
            zip.extend([0, 0]);
            zip.extend(name);
            zip.extend(&data);
        };
        local(&mut zip);
        let central = zip.len();
        zip.extend([0x50, 0x4b, 0x01, 0x02, 20, 0, 20, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        zip.extend((data.len() as u32).to_le_bytes());
        zip.extend((xml.len() as u32).to_le_bytes());
        zip.extend((name.len() as u16).to_le_bytes());
        zip.extend([0u8; 12]);
        zip.extend(0u32.to_le_bytes());
        zip.extend(name);
        let size = zip.len() - central;
        zip.extend([0x50, 0x4b, 0x05, 0x06, 0, 0, 0, 0, 1, 0, 1, 0]);
        zip.extend((size as u32).to_le_bytes());
        zip.extend((central as u32).to_le_bytes());
        zip.extend([0, 0]);
        zip
    }

    #[test]
    fn a_word_document_is_read_and_a_question_finds_its_page() {
        assert_eq!(zip_entry(&docx("<w:p><w:r><w:t>A &amp; B &lt;3</w:t></w:r></w:p><w:p><w:r><w:t>two</w:t></w:r></w:p>"), "word/document.xml").map(|x| word_text(&String::from_utf8_lossy(&x)).trim().to_string()), Some("A & B <3\ntwo".to_string()));
        assert_eq!(zip_entry(b"not a zip at all", "word/document.xml"), None);

        let pages = vec!["Welcome to the course.\nRooms and times.".to_string(), "Grading: two exams.".to_string(), "The deadline for the essay is 12 March.\nLate essays lose a grade.".to_string()];
        let parts = excerpts(&pages, "When is the deadline for the essays?", 2400);
        assert_eq!(parts.first().map(|(page, _)| *page), Some(1), "in the order they stand");
        assert!(parts.iter().any(|(page, text)| *page == 3 && text.contains("12 March")));
        let tight = excerpts(&pages, "When is the deadline for the essays?", 60);
        assert_eq!(tight.iter().map(|(page, _)| *page).collect::<Vec<_>>(), [3], "the best part first when there is room for one");
        assert!(prompt("When?", &tight, true).contains("[Page 3] The deadline"));

        assert_eq!(asked("What does this PDF say about the deadline?"), Some(Asked { question: "the deadline".into(), named: None, from: None }));
        assert_eq!(asked("Jay, what does my tax return PDF say about the refund?"), Some(Asked { question: "the refund".into(), named: Some("tax return".into()), from: None }));
        assert_eq!(asked("According to this contract, can I cancel early?"), Some(Asked { question: "can i cancel early".into(), named: None, from: None }));
        assert_eq!(asked("What does the document Max sent say about the party?"), Some(Asked { question: "the party".into(), named: None, from: Some("max".into()) }));
        assert_eq!(asked("Was steht in diesem Dokument über die Kündigung?").map(|a| a.question), Some("die kündigung".into()));
        for not in ["what does this mean", "open this pdf", "what does the weather say about tomorrow", "print this document"] {
            assert_eq!(asked(not), None, "{not}");
        }
        assert_eq!(from_title("no document here"), None);
    }
}
