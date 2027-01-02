//! The reading list: "save this page for later" keeps the address and title of the page Sir is
//! on; "what did I save", "open the first one", "remove that one", "clear my reading list".
//!
//! No browser tells J.A.I. its address, so the title comes from the window in front and the
//! address from what Sir copied last (a link in the clipboard history), else from the last site
//! J.A.I. opened for him. Kept in the kit's store (`jai_memory.db`), oldest first: "the first
//! one" is the next to read.

use crate::kit::say;
use crate::pattern::{re, Regex};
use serde_json::{json, Value};
use std::sync::{LazyLock, Mutex};

pub const TOOL: &str = "read_later";
const KIND: &str = "read_later";
const CARD: &str = "read_later";
const BROWSERS: &[&str] = &["firefox", "chrome", "chromium", "brave", "edge", "vivaldi", "opera", "zen", "librewolf", "safari", "waterfox", "floorp"];

/// The entry "that one" means: the one opened or saved last.
static LATEST: Mutex<Option<String>> = Mutex::new(None);

fn latest() -> std::sync::MutexGuard<'static, Option<String>> {
    LATEST.lock().unwrap_or_else(|e| e.into_inner())
}

// -------------------------------------------------------------------------- orders ----

const WHICH: &str = r"(?P<n>first|second|third|fourth|fifth|last|latest|newest|oldest|erste|erster|ersten|zweite|zweiten|dritte|dritten|letzte|letzten|neueste|neuesten|\d+(?:st|nd|rd|th)?)";
const THING: &str = r"(?:one|page|link|article|entry|saved page|saved link|seite|link|artikel|eintrag)";

static SAVE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:(?:save|bookmark|keep|store)\s+(?:this|the current|that)\s+(?:page|site|website|tab|link|article|url)(?:\s+(?:for later|to read later|to my reading list|to the reading list))?|(?:add|put)\s+(?:this|this page|it)\s+(?:to|on)\s+(?:my|the)\s+reading\s+list|read\s+(?:this|that)\s+later|(?:speichere|speicher|merke|merk)\s+(?:mir\s+)?(?:diese|die)\s+(?:seite|webseite|website)(?:\s+(?:für|fuer)\s+später)?(?:\s+(?:vor|ab))?|(?:diese\s+seite\s+)?später\s+lesen)$")
});
static LIST: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:(?:what|which)\s+(?:did|have)\s+i\s+(?:save|saved)(?:\s+(?:for later|to read|to read later))?|(?:show|read|list|open)\s+(?:me\s+)?(?:my\s+)?(?:reading|read later)\s+list|what\s+(?:is|s)\s+on\s+my\s+reading\s+list|was\s+habe\s+ich\s+(?:mir\s+)?gespeichert|(?:zeig|zeige)\s+(?:mir\s+)?(?:meine\s+)?leseliste)$")
});
static OPEN: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^(?:open|öffne|oeffne)\s+(?:the\s+|die\s+|den\s+|das\s+)?(?:{WHICH}\s+{THING}|(?:number|no|nummer)\s+(?P<m>\d+)(?:\s+(?:from|of|on)\s+(?:my\s+)?(?:reading\s+)?list)?)$")));
static REMOVE: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(r"^(?:(?:remove|delete|forget|drop)|(?:entferne|lösche|loesche))\s+(?:(?:that|this|diesen|den|dies)\s+(?:one|eintrag)|(?:the\s+|die\s+|den\s+)?(?:{WHICH}\s+{THING}|(?:number|no|nummer)\s+(?P<m>\d+)))(?:\s+(?:from|off)\s+(?:my\s+|the\s+)?(?:reading\s+)?list)?$"))
});
static CLEAR: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:clear|empty|wipe|reset|delete)\s+(?:my\s+|the\s+)?(?:reading|read later)\s+list|(?:leere|lösche|loesche)\s+(?:meine\s+)?leseliste)$"));

/// "first" → "1", "last" → "last", "3rd" → "3", "zweite" → "2".
pub(crate) fn which(word: &str) -> String {
    match word {
        "first" | "erste" | "erster" | "ersten" | "oldest" => "1".into(),
        "second" | "zweite" | "zweiten" => "2".into(),
        "third" | "dritte" | "dritten" => "3".into(),
        "fourth" => "4".into(),
        "fifth" => "5".into(),
        "last" | "latest" | "newest" | "letzte" | "letzten" | "neueste" | "neuesten" => "last".into(),
        n => n.trim_end_matches(|c: char| c.is_alphabetic()).to_string(),
    }
}

/// A reading-list order: the tool's arguments. The orders that name no page ("remove that one",
/// "open the first one") only count while the list holds something, so they stay free for others.
pub fn command(s: &str) -> Option<Value> {
    let s = s.trim();
    if SAVE.is_match(s) {
        return Some(json!({"action": "save"}));
    }
    if LIST.is_match(s) {
        return Some(json!({"action": "list"}));
    }
    if CLEAR.is_match(s) {
        return Some(json!({"action": "clear"}));
    }
    let kept = !items().is_empty();
    if let Some(c) = OPEN.captures(s).filter(|_| kept) {
        return Some(json!({"action": "open", "which": which(c.name("n").or(c.name("m"))?.as_str())}));
    }
    if let Some(c) = REMOVE.captures(s).filter(|_| kept) {
        let n = c.name("n").or(c.name("m")).map(|m| which(m.as_str()));
        return Some(json!({"action": "remove", "which": n.unwrap_or_else(|| "that".into())}));
    }
    None
}

// ------------------------------------------------------------------------ the store ----

/// (key, url, title), oldest first.
fn items() -> Vec<(String, String, String)> {
    crate::kit::list(KIND).into_iter().map(|(k, v, _)| (k, v["url"].as_str().unwrap_or("").to_string(), v["title"].as_str().unwrap_or("").to_string())).collect()
}

/// The page title in a browser's window title: "Rust Book — Mozilla Firefox" is "Rust Book".
pub(crate) fn page_title(window: &str) -> String {
    let cut = [" — ", " – ", " - "].iter().filter_map(|sep| window.rfind(sep).map(|i| (i, sep.len()))).max_by_key(|(i, _)| *i);
    match cut {
        Some((i, _)) if BROWSERS.iter().any(|b| window[i..].to_lowercase().contains(b)) => window[..i].trim().to_string(),
        _ => window.trim().to_string(),
    }
}

/// Whether a program (its process, its window's class) is a browser.
pub(crate) fn is_browser(program: &str) -> bool {
    let program = program.to_lowercase();
    BROWSERS.iter().any(|b| program.contains(b))
}

pub(crate) fn private_window(title: &str) -> bool {
    let title = title.to_lowercase();
    ["private browsing", "incognito", "inprivate", "privates fenster", "privater modus", "inkognito"].iter().any(|p| title.contains(p))
}

/// "This tab" in a reminder is the page in front, by its title. (`front`: the window's title and program.)
pub fn meant(text: &str, front: Option<(&str, &str)>) -> Option<String> {
    static THIS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:(?:look at|read|watch|about)\s+)?(?:this|that|diese[nrs]?)\s+(?:tab|page|site|website|web page|article|video|seite|artikel)$"));
    let (title, _) = front.filter(|(title, program)| THIS.is_match(text.trim()) && is_browser(program) && !private_window(title))?;
    Some(format!("look at “{}”", page_title(title))).filter(|text| text.len() > 16)
}

fn is_url(text: &str) -> bool {
    let t = text.trim();
    (t.starts_with("http://") || t.starts_with("https://")) && !t.contains(char::is_whitespace) && t.len() > 10
}

/// The page Sir is on: (address, title). `front`: the window in front (title, process); `clips`:
/// what he copied, newest first; `opened`: the last site J.A.I. opened for him.
pub fn page(front: Option<(&str, &str)>, clips: &[String], opened: Option<&str>) -> Result<(String, String), String> {
    let browser = front.filter(|(_, process)| is_browser(process));
    if browser.is_some_and(|(title, _)| private_window(title)) {
        return Err("That is a private window, Sir; I leave it out of the list.".into());
    }
    let url = clips.iter().find(|c| is_url(c)).map(|c| c.trim().to_string()).or_else(|| opened.filter(|o| is_url(o)).map(str::to_string));
    let url = url.ok_or("I cannot read the page's address, Sir. Press Ctrl+L, then Ctrl+C, and ask me again.")?;
    let title = browser.map(|(t, _)| page_title(t)).filter(|t| !t.is_empty()).unwrap_or_else(|| crate::web_connector::host_of(&url));
    Ok((url, title))
}

/// Keeps a page (the same address twice is one entry); true when it was new.
fn keep(url: &str, title: &str) -> Result<bool, String> {
    let old = items().into_iter().find(|(_, u, _)| u == url);
    let key = old.as_ref().map(|(k, _, _)| k.clone()).unwrap_or_else(crate::kit::stamp);
    crate::kit::put(KIND, &key, &json!({"url": url, "title": title}))?;
    *latest() = Some(key);
    Ok(old.is_none())
}

/// The entry a spoken position means: "2", "last", or "that" (the latest touched).
fn pick(list: &[(String, String, String)], which: &str) -> Result<usize, String> {
    let n = list.len();
    match which {
        "last" => Ok(n - 1),
        "that" | "" => {
            let key = latest().clone();
            key.and_then(|k| list.iter().position(|(key, _, _)| *key == k)).ok_or_else(|| "Which one, Sir?".to_string())
        }
        w => match w.parse::<usize>() {
            Ok(i) if (1..=n).contains(&i) => Ok(i - 1),
            _ => Err(format!("Your reading list has {n} entr{}, Sir; there is no number {w}.", if n == 1 { "y" } else { "ies" })),
        },
    }
}

fn shown(list: &[(String, String, String)]) -> String {
    list.iter().enumerate().map(|(i, (_, url, title))| format!("{:02}  {}\n    {}", i + 1, title, crate::web_connector::host_of(url))).collect::<Vec<_>>().join("\n")
}

pub async fn run(ctx: &crate::tools::ToolContext, args: &Value) -> Result<String, String> {
    let list = items();
    let which = args["which"].as_str().unwrap_or("");
    match args["action"].as_str().unwrap_or("list") {
        "save" => {
            let front = ctx.focus.foreground();
            let (url, title) = match args["url"].as_str() {
                // (A link he gave: `links`.)
                Some(link) => (link.to_string(), crate::web_connector::host_of(link)),
                None => page(front.as_ref().map(|f| (f.title.as_str(), f.process.as_str())), &ctx.stark.features.bench.clips.entries(), ctx.focus.snapshot().last_opened_url_or_site.as_deref())?,
            };
            let new = keep(&url, &title)?;
            let n = items().len();
            Ok(say(format!("{} {title}\n{url}", if new { "Saved:" } else { "Already on the list:" }), format!("{} \"{title}\", Sir. {n} to read.", if new { "Saved" } else { "That is already on your list:" })))
        }
        "list" => {
            if list.is_empty() {
                return Ok(say("Your reading list is empty.", "Your reading list is empty, Sir."));
            }
            crate::kit::show_text(CARD, "READING LIST", &shown(&list), [460.0, 90.0 + 44.0 * list.len().min(8) as f32]);
            let first: Vec<String> = list.iter().take(3).map(|(_, _, t)| t.clone()).collect();
            Ok(say(shown(&list), format!("You saved {} page{}, Sir: {}.", list.len(), if list.len() == 1 { "" } else { "s" }, first.join("; "))))
        }
        "open" => {
            let (key, url, title) = list.get(pick(&list, which)?).cloned().ok_or("Your reading list is empty, Sir.")?;
            *latest() = Some(key);
            if crate::platform::hands_off() {
                return Ok(say(format!("(Would open {url}.)"), format!("Opening \"{title}\", Sir.")));
            }
            let opened = crate::sites::open(&json!({"platform_or_url": url})).await?;
            ctx.focus.note_site(&opened.url);
            Ok(say(format!("Opened: {title}"), format!("Opening \"{title}\", Sir.")))
        }
        "remove" => {
            if list.is_empty() {
                return Err("Your reading list is empty, Sir.".into());
            }
            let (key, _, title) = list[pick(&list, which)?].clone();
            crate::kit::remove(KIND, &key);
            *latest() = None;
            Ok(say(format!("Removed: {title}"), format!("Removed \"{title}\", Sir.")))
        }
        "clear" => {
            *latest() = None;
            match crate::kit::clear(KIND) {
                0 => Ok(say("Your reading list was empty.", "Your reading list was already empty, Sir.")),
                n => Ok(say(format!("Cleared {n} entries."), format!("Your reading list is cleared, Sir; {n} entr{} removed.", if n == 1 { "y" } else { "ies" }))),
            }
        }
        other => Err(format!("Unknown reading-list action '{other}' (save, list, open, remove, clear).")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reminder_about_this_tab_names_the_page() {
        let front = Some(("How to repot a cactus — Mozilla Firefox", "firefox"));
        assert_eq!(meant("this tab", front).as_deref(), Some("look at “How to repot a cactus”"));
        assert_eq!(meant("the dentist", front), None);
        assert_eq!(meant("this tab", Some(("notes.txt", "kate"))), None, "no browser is in front");
    }

    fn arg(s: &str) -> Option<(String, String)> {
        command(s).map(|a| (a["action"].as_str().unwrap().to_string(), a["which"].as_str().unwrap_or("").to_string()))
    }

    #[test]
    fn titles_lose_the_browser_name() {
        assert_eq!(page_title("The Rust Book — Mozilla Firefox"), "The Rust Book");
        assert_eq!(page_title("Dogs - Wikipedia - Google Chrome"), "Dogs - Wikipedia");
        assert_eq!(page_title("Notes - draft"), "Notes - draft", "a dash that is not a browser's");
    }

    #[test]
    fn the_page_is_the_title_in_front_and_the_address_copied() {
        let clips = vec!["some text".to_string(), "https://example.org/a-page?x=1".to_string(), "https://old.example.org/".to_string()];
        let (url, title) = page(Some(("Example page — Mozilla Firefox", "firefox")), &clips, None).unwrap();
        assert_eq!((url.as_str(), title.as_str()), ("https://example.org/a-page?x=1", "Example page"));
        let (url, title) = page(Some(("Terminal", "konsole")), &clips, None).unwrap();
        assert_eq!((url.as_str(), title.as_str()), ("https://example.org/a-page?x=1", "example.org"), "no browser in front: the host names it");
        let (url, _) = page(None, &["no link".to_string()], Some("https://example.org/opened")).unwrap();
        assert_eq!(url, "https://example.org/opened");
        assert!(page(None, &[], None).unwrap_err().contains("Ctrl+L"));
        assert!(page(Some(("Secret — Mozilla Firefox Private Browsing", "firefox")), &clips, None).unwrap_err().contains("private"));
    }

    #[test]
    fn keeping_picking_removing_and_clearing() {
        let _kit = crate::kit::test_lock();
        assert!(keep("https://example.org/one", "One").unwrap());
        assert!(keep("https://example.org/two", "Two").unwrap());
        assert!(!keep("https://example.org/one", "One again").unwrap(), "the same address is one entry");
        let list = items();
        assert_eq!(list.iter().map(|(_, _, t)| t.as_str()).collect::<Vec<_>>(), ["Two", "One again"], "saved again, it moves to the end");
        assert_eq!(pick(&list, "1"), Ok(0));
        assert_eq!(pick(&list, "last"), Ok(1));
        assert!(pick(&list, "3").unwrap_err().contains("2 entries"));
        assert_eq!(pick(&list, "that"), Ok(1), "the one saved last");
        assert!(shown(&list).contains("02  One again") && shown(&list).contains("example.org"));
        let (key, _, _) = list[pick(&list, "1").unwrap()].clone();
        assert!(crate::kit::remove(KIND, &key));
        assert_eq!(items().len(), 1);
        assert_eq!(crate::kit::clear(KIND), 1);
    }

    #[test]
    fn reading_list_orders_in_english_and_german() {
        let _kit = crate::kit::test_lock();
        let pair = |a: &str, b: &str| Some((a.to_string(), b.to_string()));
        for save in ["save this page for later", "save this page", "bookmark this page", "read this later", "add this to my reading list", "speichere diese seite für später", "später lesen"] {
            assert_eq!(arg(save), pair("save", ""), "{save}");
        }
        for list in ["what did i save", "show my reading list", "read me my reading list", "zeig mir meine leseliste", "was habe ich mir gespeichert"] {
            assert_eq!(arg(list), pair("list", ""), "{list}");
        }
        assert_eq!(arg("clear my reading list"), pair("clear", ""));
        assert_eq!(arg("leere meine leseliste"), pair("clear", ""));
        // (Naming no page, these wait for a list that holds something.)
        assert_eq!(arg("open the first one"), None);
        assert_eq!(arg("remove that one"), None);
        keep("https://example.org/one", "One").unwrap();
        assert_eq!(arg("open the first one"), pair("open", "1"));
        assert_eq!(arg("open the second one"), pair("open", "2"));
        assert_eq!(arg("open the last one"), pair("open", "last"));
        assert_eq!(arg("open number 3"), pair("open", "3"));
        assert_eq!(arg("öffne die erste seite"), pair("open", "1"));
        assert_eq!(arg("remove that one"), pair("remove", "that"));
        assert_eq!(arg("remove the second one"), pair("remove", "2"));
        assert_eq!(arg("delete number 1"), pair("remove", "1"));
        assert_eq!(arg("remove that one from my reading list"), pair("remove", "that"));
        for no in ["save this file", "open the first result", "open the door", "clear my history", "remove that", "what did i do", "save my game"] {
            assert!(command(no).is_none(), "{no}");
        }
    }
}
