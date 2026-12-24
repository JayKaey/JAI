//! Releases and feeds he watches for Sir (2026-12-10): "tell me when ripgrep ships a new
//! release" (GitHub's releases Atom feed, the repository found once through GitHub's search, or
//! named as "BurntSushi/ripgrep"), "watch this feed <address>" (any RSS or Atom feed),
//! "what are you watching", "stop watching ripgrep".
//!
//! The feeds are kept in the kit's store (`feed`, in `jai_memory.db`) with the items already
//! told. Every hour `start` reads them; what is new is said once (`announcements`) and shown on
//! a card. Nothing is fetched while offline, in a test or in a dry run.

use crate::kit::say;
use crate::pattern::{re, Regex};
use serde_json::{json, Value};
use std::sync::LazyLock;
use std::time::Duration;

pub const TOOL: &str = "feed_watch";
const KIND: &str = "feed";
const EVERY: Duration = Duration::from_secs(60 * 60);
/// The ids kept per feed, so the store does not grow without end.
const KEPT_IDS: usize = 200;

static RELEASE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:tell me|let me know|notify me|ping me|alert me) (?:when|if) (?P<n>.+?) (?:ships|releases|publishes|puts out|gets|has|comes out with) (?:a |another )?(?:new |next )?(?:release|version|update)s?$|^(?:watch|follow) (?:the )?releases (?:of|for) (?P<m>.+)$|^sag mir (?:bescheid )?(?:wenn|falls) (?P<g>.+?) (?:ein )?(?:neues )?(?:release|version) (?:hat|veröffentlicht|rausbringt)$")
});
static FEED: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:watch|follow|subscribe to) (?:this |the |that )?(?:rss |atom )?feed\b"));
static LIST: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:what|which (?:feeds|releases)) (?:are|do) you watch(?:ing)?$|^what (?:feeds|releases) (?:are you|am i) watching$|^(?:list|show) (?:me )?(?:my |the )?(?:watched )?(?:feeds|releases)$|^was beobachtest du$|^welche feeds beobachtest du$")
});
static STOP: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:stop watching|unwatch|stop following|forget the feed|hör auf (?P<g>.+?) zu beobachten)(?: (?P<n>.+?))?(?: feed| releases)?$"));
static URL: LazyLock<Regex> = LazyLock::new(|| re(r#"https?://[^\s"'<>]+"#));

/// An order about a feed: the tool's arguments. `original` keeps the address and the capitals.
pub fn command(s: &str, original: &str) -> Option<Value> {
    let s = s.trim().trim_end_matches(['?', '.', '!']).trim();
    if let Some(c) = RELEASE.captures(s) {
        let spoken = c.name("n").or(c.name("m")).or(c.name("g"))?.as_str().trim_start_matches("the ");
        return Some(json!({"action": "release", "target": as_written(spoken, original)}));
    }
    if FEED.is_match(s) {
        return Some(json!({"action": "feed", "url": URL.find(original).map(|m| m.as_str().trim_end_matches(['.', ',', ')'])).unwrap_or("")}));
    }
    if LIST.is_match(s) {
        return Some(json!({"action": "list"}));
    }
    // ("Stop watching the download" is another helper's unless a feed is named so.)
    let c = STOP.captures(s)?;
    let what = c.name("n").or(c.name("g"))?.as_str().trim_start_matches("the ");
    let known = crate::kit::list(KIND).into_iter().any(|(_, v, _)| matches(&v, what));
    known.then(|| json!({"action": "stop", "target": what}))
}

/// The words of a target as they were written ("BurntSushi/ripgrep", not "burntsushi ripgrep").
fn as_written(spoken: &str, original: &str) -> String {
    let words: Vec<String> = spoken.split_whitespace().map(regex::escape).collect();
    Regex::new(&format!("(?i){}", words.join(r"[\s/]+"))).ok().and_then(|r| r.find(original)).map_or_else(|| spoken.to_string(), |m| m.as_str().to_string())
}

pub fn only_looks(args: &Value) -> bool {
    args["action"].as_str() == Some("list")
}

// --------------------------------------------------------------------------- parsing ----

#[derive(Debug, Clone, PartialEq)]
struct Item {
    id: String,
    title: String,
    link: String,
}

/// The items of an Atom (`entry`) or RSS (`item`) feed, newest first as the feed gives them.
fn parse(xml: &str) -> Vec<Item> {
    static ENTRY: LazyLock<Regex> = LazyLock::new(|| re(r"(?s)<(entry|item)\b.*?</(?:entry|item)>"));
    static TITLE: LazyLock<Regex> = LazyLock::new(|| re(r"(?s)<title(?:\s[^>]*)?>(.*?)</title>"));
    static ID: LazyLock<Regex> = LazyLock::new(|| re(r"(?s)<(?:id|guid)(?:\s[^>]*)?>(.*?)</(?:id|guid)>"));
    static HREF: LazyLock<Regex> = LazyLock::new(|| re(r#"<link\b[^>]*?href\s*=\s*["']([^"']+)["']"#));
    static LINK: LazyLock<Regex> = LazyLock::new(|| re(r"(?s)<link(?:\s[^>]*)?>(.*?)</link>"));
    ENTRY
        .find_iter(xml)
        .filter_map(|m| {
            let e = m.as_str();
            let text = |r: &Regex| r.captures(e).map(|c| crate::news::plain(&c[1])).unwrap_or_default();
            let title = text(&TITLE);
            let link = HREF.captures(e).map(|c| crate::news::plain(&c[1])).unwrap_or_else(|| text(&LINK));
            let id = Some(text(&ID)).filter(|i| !i.is_empty()).unwrap_or_else(|| if link.is_empty() { title.clone() } else { link.clone() });
            (!title.is_empty()).then_some(Item { id, title, link })
        })
        .collect()
}

/// The feed's own title: the first one before its first item.
fn feed_title(xml: &str) -> String {
    static HEAD: LazyLock<Regex> = LazyLock::new(|| re(r"(?s)^(.*?)<(?:entry|item)\b"));
    static TITLE: LazyLock<Regex> = LazyLock::new(|| re(r"(?s)<title(?:\s[^>]*)?>(.*?)</title>"));
    let head = HEAD.captures(xml).map_or(xml, |c| c.get(1).map_or(xml, |m| m.as_str()));
    TITLE.captures(head).map(|c| crate::news::plain(&c[1])).unwrap_or_default()
}

/// "Release notes from ripgrep" → "ripgrep"; "BurntSushi/ripgrep" → "ripgrep".
fn short_name(name: &str) -> String {
    let name = name.strip_prefix("Release notes from ").unwrap_or(name);
    name.rsplit('/').next().unwrap_or(name).trim().to_string()
}

/// Whether a stored feed is the one a word names (its name or its address holds the word).
fn matches(feed: &Value, word: &str) -> bool {
    let word = word.trim().to_lowercase();
    !word.is_empty() && (feed["name"].as_str().unwrap_or("").to_lowercase().contains(&word) || feed["url"].as_str().unwrap_or("").to_lowercase().contains(&word))
}

/// The card's text for the new items of one feed.
fn news_text(name: &str, items: &[Item]) -> (String, String) {
    let card = items.iter().map(|i| if i.link.is_empty() { i.title.clone() } else { format!("{}\n  {}", i.title, i.link) }).collect::<Vec<_>>().join("\n");
    let line = match items {
        [one] => format!("{name} has something new, Sir: {}.", one.title),
        many => format!("{name} has {} new entries, Sir. The latest is {}.", many.len(), many[0].title),
    };
    (card, line)
}

// ----------------------------------------------------------------------------- fetch ----

static HTTP: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder().user_agent("JAI/3 desktop assistant").timeout(Duration::from_secs(15)).connect_timeout(Duration::from_secs(5)).build().unwrap_or_else(|_| reqwest::Client::new())
});

fn offline() -> bool {
    crate::live_layers::offline() || crate::diagnostics::is_offline()
}

async fn get(url: &str) -> Result<String, String> {
    if offline() {
        return Err("I cannot reach the internet right now, Sir.".into());
    }
    let answer = HTTP.get(url).send().await.map_err(|e| format!("The feed did not answer: {e}"))?;
    if !answer.status().is_success() {
        return Err(format!("The feed answered {}, Sir.", answer.status()));
    }
    answer.text().await.map_err(|e| format!("The feed did not read: {e}"))
}

/// "owner/repo" for a project's name: as written, or the best match of GitHub's search.
async fn repository(target: &str) -> Result<String, String> {
    let target = target.trim().trim_start_matches("https://github.com/").trim_matches('/');
    if target.split('/').count() == 2 && !target.contains(char::is_whitespace) {
        return Ok(target.to_string());
    }
    let url = reqwest::Url::parse_with_params("https://api.github.com/search/repositories", [("q", target), ("per_page", "1")]).map_err(|e| e.to_string())?;
    let found: Value = serde_json::from_str(&get(url.as_str()).await?).map_err(|e| e.to_string())?;
    found["items"][0]["full_name"].as_str().map(str::to_string).ok_or_else(|| format!("GitHub knows no project called {target}, Sir."))
}

// ------------------------------------------------------------------------- the orders ----

fn stored() -> Vec<(String, Value)> {
    crate::kit::list(KIND).into_iter().map(|(k, v, _)| (k, v)).collect()
}

pub async fn run(args: &Value) -> Result<String, String> {
    match args["action"].as_str().unwrap_or("") {
        "release" => {
            let repo = repository(args["target"].as_str().unwrap_or("")).await?;
            add(&format!("https://github.com/{repo}/releases.atom"), &short_name(&repo)).await
        }
        "feed" => {
            let mut url = args["url"].as_str().unwrap_or("").to_string();
            if url.is_empty() {
                // ("Watch this feed": the address he has copied.)
                url = crate::clipboard::read().await.ok().and_then(|c| URL.find(&c).map(|m| m.as_str().to_string())).unwrap_or_default();
            }
            if url.is_empty() {
                return Err("Which feed, Sir? Say it with its address, or copy the address first.".into());
            }
            add(&url, "").await
        }
        "list" => {
            let feeds = stored();
            if feeds.is_empty() {
                return Ok(say("I am watching no feed, Sir.", "I am watching nothing, Sir."));
            }
            let card: Vec<String> = feeds.iter().map(|(url, f)| format!("{}  {url}", f["name"].as_str().unwrap_or(""))).collect();
            crate::kit::show_text("feeds", "WATCHING", &card.join("\n"), [560.0, 70.0 + 17.0 * card.len().min(16) as f32]);
            let names: Vec<String> = feeds.iter().map(|(_, f)| f["name"].as_str().unwrap_or("").to_string()).collect();
            let line = format!("I am watching {}, Sir: {}.", if names.len() == 1 { "one feed".to_string() } else { format!("{} feeds", names.len()) }, crate::briefing::join_and(&names));
            Ok(say(&line, &line))
        }
        "stop" => {
            let word = args["target"].as_str().unwrap_or("");
            let gone: Vec<(String, Value)> = stored().into_iter().filter(|(_, f)| matches(f, word)).collect();
            if gone.is_empty() {
                return Err(format!("I am not watching anything called {word}, Sir."));
            }
            if crate::live_self_tester::dry() {
                return Ok(say("Noted, not carried out.", "Noted, Sir."));
            }
            for (url, _) in &gone {
                crate::kit::remove(KIND, url);
            }
            let line = format!("I stopped watching {}, Sir.", crate::briefing::join_and(&gone.iter().map(|(_, f)| f["name"].as_str().unwrap_or("").to_string()).collect::<Vec<_>>()));
            Ok(say(&line, &line))
        }
        other => Err(format!("The feed watcher has no order '{other}'.")),
    }
}

/// Starts watching a feed: what it holds now counts as told.
async fn add(url: &str, name: &str) -> Result<String, String> {
    if crate::live_self_tester::dry() {
        return Ok(say("Noted, not carried out.", "Noted, Sir."));
    }
    let xml = get(url).await?;
    let items = parse(&xml);
    if items.is_empty() {
        return Err("That address is no feed I can read, Sir.".into());
    }
    let name = if name.is_empty() { Some(feed_title(&xml)).filter(|t| !t.is_empty()).unwrap_or_else(|| url.to_string()) } else { name.to_string() };
    let seen: Vec<&str> = items.iter().map(|i| i.id.as_str()).collect();
    crate::kit::put(KIND, url, &json!({"url": url, "name": name, "seen": seen}))?;
    let line = format!("I am watching {name}, Sir. The latest is {}.", items[0].title);
    Ok(say(&line, &line))
}

/// The ids that count as told: every one the feed holds `now` (it may hold more than `KEPT_IDS`:
/// one left out would be news again), then those it held before.
fn kept_ids(now: Vec<String>, seen: Vec<String>) -> Vec<String> {
    let most = KEPT_IDS.max(now.len());
    let before: Vec<String> = seen.into_iter().filter(|id| !now.contains(id)).collect();
    now.into_iter().chain(before).take(most).collect()
}

/// Reads every watched feed once: (name, new items) for those that have something new.
async fn check() -> Vec<(String, Vec<Item>)> {
    let mut news = Vec::new();
    for (url, mut feed) in stored() {
        let Ok(xml) = get(&url).await else { continue };
        let items = parse(&xml);
        let seen: Vec<String> = feed["seen"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_string)).collect();
        let now: Vec<String> = items.iter().map(|i| i.id.clone()).collect();
        let fresh: Vec<Item> = items.into_iter().filter(|i| !seen.contains(&i.id)).collect();
        if fresh.is_empty() {
            continue;
        }
        feed["seen"] = json!(kept_ids(now, seen));
        let _ = crate::kit::put(KIND, &url, &feed);
        news.push((feed["name"].as_str().unwrap_or("a feed").to_string(), fresh));
    }
    news
}

/// Reads the feeds every hour (the first time two minutes after the start).
pub fn start(tools: crate::tools::ToolContext, stop: tokio_util::sync::CancellationToken) {
    if cfg!(test) {
        return;
    }
    tokio::spawn(async move {
        let mut wait = Duration::from_secs(120);
        loop {
            tokio::select! {
                _ = stop.cancelled() => return,
                _ = tokio::time::sleep(wait) => {}
            }
            wait = EVERY;
            if offline() || stored().is_empty() {
                continue;
            }
            for (name, items) in check().await {
                let (card, line) = news_text(&name, &items);
                crate::kit::show_text("feed_news", &format!("NEW // {}", name.to_uppercase()), &card, [520.0, 90.0 + 17.0 * card.lines().count().min(16) as f32]);
                if tools.config.read(|c| c.proactive_alerts) {
                    crate::announcements::say(line);
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_feed_tells_each_entry_once() {
        let ids = |of: std::ops::Range<usize>| -> Vec<String> { of.map(|n| n.to_string()).collect() };
        let kept = kept_ids(ids(0..500), ids(1..500));
        assert!(kept.len() == 500 && ids(0..500).iter().all(|id| kept.contains(id)));
        let kept = kept_ids(ids(100..110), ids(0..300));
        assert!(kept.len() == KEPT_IDS && kept[..10] == ids(100..110)[..] && kept[10] == "0");
    }

    const ATOM: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns="http://www.w3.org/2005/Atom"><id>tag:github.com,2008:https://github.com/Musterfirma/tool/releases</id>
<title>Release notes from tool</title>
<entry><id>tag:github.com,2008:Repository/1/14.1.0</id><updated>2026-12-01T10:00:00Z</updated>
<link rel="alternate" type="text/html" href="https://github.com/Musterfirma/tool/releases/tag/14.1.0"/>
<title>14.1.0 &amp; more</title></entry>
<entry><id>tag:github.com,2008:Repository/1/14.0.0</id>
<link rel="alternate" type="text/html" href="https://github.com/Musterfirma/tool/releases/tag/14.0.0"/>
<title>14.0.0</title></entry></feed>"#;

    const RSS: &str = r#"<rss><channel><title>Musterstadt Blog</title>
<item><title><![CDATA[Second post]]></title><link>https://example.org/2</link><guid>post-2</guid></item>
<item><title>First post</title><link>https://example.org/1</link></item></channel></rss>"#;

    #[test]
    fn atom_and_rss_items_are_read() {
        let atom = parse(ATOM);
        assert_eq!(atom.len(), 2);
        assert_eq!((atom[0].title.as_str(), atom[0].link.as_str()), ("14.1.0 & more", "https://github.com/Musterfirma/tool/releases/tag/14.1.0"));
        assert_eq!(atom[1].id, "tag:github.com,2008:Repository/1/14.0.0");
        assert_eq!(feed_title(ATOM), "Release notes from tool");
        let rss = parse(RSS);
        assert_eq!((rss[0].title.as_str(), rss[0].id.as_str(), rss[1].id.as_str()), ("Second post", "post-2", "https://example.org/1"));
        assert_eq!(feed_title(RSS), "Musterstadt Blog");
        assert!(parse("<html>no feed</html>").is_empty());
        assert_eq!(short_name("Release notes from tool"), "tool");
        assert_eq!(short_name("BurntSushi/ripgrep"), "ripgrep");
    }

    #[test]
    fn new_items_are_told_in_one_line() {
        let items = parse(ATOM);
        assert_eq!(news_text("tool", &items[..1]).1, "tool has something new, Sir: 14.1.0 & more.");
        assert_eq!(news_text("tool", &items).1, "tool has 2 new entries, Sir. The latest is 14.1.0 & more.");
        assert!(news_text("tool", &items).0.contains("releases/tag/14.0.0"));
    }

    #[test]
    fn the_orders_find_their_feeds() {
        let said = |text: &str| command(&crate::intents::normalize_phrase(text), text);
        assert_eq!(said("Tell me when ripgrep ships a new release").unwrap(), json!({"action": "release", "target": "ripgrep"}));
        assert_eq!(said("Tell me when BurntSushi/ripgrep ships a new release").unwrap()["target"], "BurntSushi/ripgrep");
        assert_eq!(said("let me know when the Musterfirma tool has a new version").unwrap()["target"], "Musterfirma tool");
        assert_eq!(said("watch this feed https://example.org/feed.xml").unwrap(), json!({"action": "feed", "url": "https://example.org/feed.xml"}));
        assert_eq!(said("watch this feed").unwrap()["url"], "");
        assert_eq!(said("what are you watching").unwrap()["action"], "list");
        assert_eq!(said("list my feeds").unwrap()["action"], "list");
        for not in ["tell me when it rains", "watch this video", "what are you doing", "stop watching the download"] {
            assert!(said(not).is_none(), "{not}");
        }
    }

    #[test]
    fn a_named_feed_is_stopped_only_when_it_is_watched() {
        let _one = crate::kit::test_lock();
        assert!(command("stop watching ripgrep", "Stop watching ripgrep").is_none());
        crate::kit::put(KIND, "https://github.com/BurntSushi/ripgrep/releases.atom", &json!({"name": "ripgrep", "url": "https://github.com/BurntSushi/ripgrep/releases.atom", "seen": []})).unwrap();
        assert_eq!(command("stop watching ripgrep", "Stop watching ripgrep").unwrap(), json!({"action": "stop", "target": "ripgrep"}));
        assert!(command("stop watching the download", "").is_none());
        assert!(matches(&stored()[0].1, "RipGrep") && !matches(&stored()[0].1, "fd"));
        assert_eq!(crate::kit::clear(KIND), 1);
    }

    #[test]
    fn a_repository_written_out_needs_no_search_and_only_listing_looks() {
        assert!(only_looks(&json!({"action": "list"})) && !only_looks(&json!({"action": "release"})));
        let owner = futures_executor::block_on(repository("https://github.com/BurntSushi/ripgrep/"));
        assert_eq!(owner.as_deref(), Ok("BurntSushi/ripgrep"));
        assert!(futures_executor::block_on(repository("ripgrep")).is_err(), "a test never reaches the internet");
    }
}
