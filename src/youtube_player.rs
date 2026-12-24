//! Selection and playback happen in the user's normal browser. Stop at document
//! boundaries when reading tabs. Only descend into verified YouTube documents.
use super::desktop::{active, bring_forward, key, Desktop, Node, Role, Window};
use super::{video_title, Interests, LAST};
use crate::kit::say;
use serde_json::Value;
use std::thread::sleep;
use std::time::{Duration, Instant};

const LOST: &str = "The video is no longer in front, Sir.";
const UNAVAILABLE: &str = "I couldn't reach the YouTube player, Sir.";
const NOT_PLAYING: &str = "I opened the video, Sir, but couldn't confirm playback.";
const ATTENTION: &str = "YouTube needs you to answer a prompt in the browser, Sir.";
const AD: &str = "There's an ad on, Sir. Try that when the video starts.";

fn youtube(url: &str) -> Option<reqwest::Url> {
    let url = reqwest::Url::parse(url).ok()?;
    (url.scheme() == "https"
        && matches!(url.host_str()?, "www.youtube.com" | "youtube.com" | "m.youtube.com")
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none())
    .then_some(url)
}

fn watch(url: &str) -> Option<String> {
    let url = youtube(url)?;
    if url.path() != "/watch" {
        return None;
    }
    let mut ids = url.query_pairs().filter(|(k, _)| k == "v");
    let (_, id) = ids.next()?;
    if id.len() != 11 || ids.next().is_some() {
        return None;
    }
    crate::hud_board::youtube_id(&format!("watch?v={id}"))
}

/// One tree, in reading order. Neither a hung page nor an infinite feed gets an unbounded walk.
fn walk(root: &Node, limit: usize) -> impl Iterator<Item = (Role, Node)> {
    let mut stack = root.children();
    stack.reverse();
    let start = Instant::now();
    std::iter::from_fn(move || {
        if start.elapsed() > Duration::from_secs(3) {
            return None;
        }
        let node = stack.pop()?;
        let role = node.role();
        if role == Role::Other {
            stack.extend(node.children().into_iter().rev());
        }
        Some((role, node))
    })
    .take(limit)
}

fn until<T>(millis: u64, mut find: impl FnMut() -> Option<T>) -> Option<T> {
    let started = Instant::now();
    loop {
        if let Some(value) = find() {
            return Some(value);
        }
        if started.elapsed() >= Duration::from_millis(millis) {
            return None;
        }
        sleep(Duration::from_millis(125));
    }
}

struct Tab {
    window: Window,
    node: Node,
    title: String,
    current: bool,
}

struct Page {
    window: Window,
    document: Node,
    url: String,
}

fn pages(desktop: &Desktop) -> Vec<Page> {
    desktop
        .windows()
        .into_iter()
        .filter_map(|(window, frame)| {
            if !window.title.contains("YouTube") {
                return None;
            }
            let document = walk(&frame, 900).find(|(role, node)| *role == Role::Document && node.showing())?.1;
            let url = document.url(false);
            youtube(&url)?;
            Some(Page { window, document, url })
        })
        .collect()
}

fn tabs(desktop: &Desktop) -> Vec<Tab> {
    let mut tabs = Vec::new();
    for (window, frame) in desktop.windows() {
        // Firefox also exposes loaded background documents. Discard known search
        // and channel tabs before ranking, without descending into their contents.
        let mut candidates = Vec::new();
        let mut non_video = Vec::new();
        for (role, node) in walk(&frame, 900).filter(|(role, _)| matches!(role, Role::Tab | Role::Document)) {
            let name = node.name();
            let Some(title) = video_title(&name) else { continue };
            if role == Role::Document {
                let url = node.url(false);
                if !url.is_empty() && watch(&url).is_none() {
                    non_video.push(title.to_string());
                }
            } else {
                candidates.push((title.to_string(), node));
            }
        }
        for (title, node) in candidates {
            if non_video.contains(&title) {
                continue;
            }
            let current = node.selected() && active(&window);
            tabs.push(Tab { window: window.clone(), node, title, current });
        }
    }
    tabs
}

// A cold browser can expose its active document first, then the tab strip
// one title at a time. Don't rank an incomplete first sample.
fn loaded_tabs(desktop: &Desktop, which: Option<&str>) -> Vec<Tab> {
    let minimum = which.and_then(|n| n.parse().ok()).unwrap_or(1);
    let mut found = Vec::new();
    until(if minimum > 1 { 3500 } else { 1100 }, || {
        let current = tabs(desktop);
        let ready = current.len() >= minimum && current.len() == found.len();
        found = current;
        ready.then_some(())
    });
    found
}

impl Page {
    fn ready(&self) -> Result<(), String> {
        self.check()?;
        if walk(&self.document, 900).any(|(role, node)| role == Role::Dialog && node.showing()) {
            return Err(ATTENTION.into());
        }
        Ok(())
    }

    fn check(&self) -> Result<(), String> {
        (active(&self.window) && self.document.showing() && self.document.url(false) == self.url).then_some(()).ok_or_else(|| LOST.into())
    }

    fn named(&self, kind: Role, mut matches: impl FnMut(&str) -> bool) -> Option<(Node, String)> {
        walk(&self.document, 480).find_map(|(role, node)| {
            if role != kind {
                return None;
            }
            let name = node.name().to_lowercase();
            matches(&name).then_some((node, name))
        })
    }

    fn button(&self, key: char) -> Option<(Node, String)> {
        self.named(Role::Button, |label| shortcut_label(label, key))
    }

    fn click(&self, node: &Node) -> Result<(), String> {
        self.check()?;
        node.press().then_some(()).ok_or_else(|| UNAVAILABLE.into())
    }

    fn transport(&self) -> Option<(Node, bool)> {
        let (button, label) = self.button('k')?;
        playing(&label).map(|p| (button, p))
    }

    /// Check the *new* state too. A successful OS request does not mean the browser
    /// accepted autoplay, or that a video is available in this region.
    fn playback(&self, play: bool) -> Result<(), String> {
        let (_, running) = until(5500, || self.transport()).ok_or(UNAVAILABLE)?;
        self.check()?;
        if running != play {
            // A just-selected tab may start by itself. Don't toggle that back to pause.
            if play {
                sleep(Duration::from_millis(350));
            }
            let (button, now) = self.transport().ok_or(UNAVAILABLE)?;
            self.check()?;
            if now != play && !button.press() {
                return Err(UNAVAILABLE.into());
            }
            if until(1800, || self.transport().filter(|(_, now)| *now == play)).is_none() {
                // Autoplay restrictions can discard the first request while loading.
                // Retry only on the same watch page, and only from a known paused state.
                if play && self.transport().is_some_and(|(_, now)| !now) {
                    self.shortcut("k", 1)?;
                }
                until(2400, || self.transport().filter(|(_, now)| *now == play)).ok_or(if play { NOT_PLAYING } else { "YouTube didn't pause, Sir." })?;
            }
        }
        self.check()
    }

    fn links(&self, pick: &Interests) -> Vec<(i32, (Node, String, String))> {
        let mut choices = Vec::new();
        let here = watch(&self.url);
        for (role, link) in walk(&self.document, 1800) {
            if role != Role::Link {
                continue;
            }
            let Some(id) = watch(&link.url(true)) else { continue };
            if here.as_ref() == Some(&id) || choices.iter().any(|(_, (_, v, _))| v == &id) {
                continue;
            }
            let name = link.name();
            if name.trim().is_empty() {
                continue;
            }
            if let Some(score) = pick.rank(&name, false) {
                choices.push((score, (link, id, name)));
                if choices.len() == 16 {
                    break;
                }
            }
        }
        choices
    }

    fn select(&self, desktop: &Desktop, pick: &Interests, wait: u64) -> Result<Option<Page>, String> {
        self.ready()?;
        let Some(mut links) = until(wait, || {
            let links = self.links(pick);
            (!links.is_empty()).then_some(links)
        }) else {
            return Ok(None);
        };
        pick.prefer(&mut links, |(_, _, name)| name.clone());
        let (_, (link, id, _)) = &links[0];
        self.ready()?;
        if watch(&link.url(true)).as_ref() != Some(id) {
            return Err(LOST.into());
        }
        if !link.press() {
            return Err(UNAVAILABLE.into());
        }
        let video = until(6500, || pages(desktop).into_iter().find(|p| active(&p.window) && watch(&p.url).as_ref() == Some(id)));
        video.map(Some).ok_or_else(|| "YouTube didn't open the chosen video, Sir.".into())
    }

    fn slider(&self, volume: bool) -> Result<Node, String> {
        walk(&self.document, 450)
            .find(|(role, node)| {
                if *role != Role::Slider {
                    return false;
                }
                let label = node.name().to_lowercase();
                let words =
                    if volume { &["volume", "lautstärke"][..] } else { &["seek", "fortschritt", "suchleiste", "wiedergabe", "zeitleiste", "zeitachse"][..] };
                words.iter().any(|w| label.contains(w))
            })
            .map(|(_, node)| node)
            .ok_or_else(|| UNAVAILABLE.to_string())
    }

    fn shortcut(&self, name: &str, count: usize) -> Result<(), String> {
        let slider = self.slider(matches!(name, "up" | "down"))?;
        self.check()?;
        if !slider.focus() || until(500, || slider.focused().then_some(())).is_none() {
            return Err("I couldn't focus the video player, Sir.".into());
        }
        for _ in 0..count {
            self.check()?;
            if !slider.focused() {
                return Err(LOST.into());
            }
            key(name)?;
        }
        Ok(())
    }

    // The timeline consumes Up/Down as seeks. Target the actual volume slider
    // for volume, and read the changed value before saying the command worked.
    fn adjust(&self, action: &str, amount: i64) -> Result<(), String> {
        let volume = matches!(action, "volume" | "set_volume");
        // (The player's arrow keys go five seconds at a time: "back two seconds" is one of them,
        // not nothing.)
        let amount = if action == "seek" && amount != 0 { amount.signum() * amount.abs().max(5) } else { amount };
        let slider = self.slider(volume)?;
        let range = slider.range().filter(|(at, max)| max.is_finite() && *max > 0.0 && at.is_finite());
        let Some((mut at, max)) = range else {
            if !matches!(action, "volume" | "seek") {
                return Err(UNAVAILABLE.into());
            }
            let by = amount.clamp(-600, 600) as f64;
            let (key, count) = arrows(volume, by);
            return self.shortcut(key, count);
        };
        let target = match action {
            "set_volume" | "progress" => max * amount.clamp(0, 100) as f64 / 100.0,
            "volume" => (at + max * amount.clamp(-100, 100) as f64 / 100.0).clamp(0.0, max),
            "seek_to" => amount.clamp(0, 86400) as f64,
            _ => (at + amount.clamp(-600, 600) as f64).clamp(0.0, max),
        };
        if target > max {
            return Err("That point is past the end of the video, Sir.".into());
        }
        let tolerance = if volume { max * 0.025 } else { 2.6 };
        if !volume && (target - at).abs() > 45.0 {
            let digit = (10.0 * target / max).round().min(9.0);
            if (max * digit / 10.0 - target).abs() < (at - target).abs() {
                self.shortcut(&digit.to_string(), 1)?;
                sleep(Duration::from_millis(300));
                at = slider.range().ok_or(LOST)?.0;
            }
        }
        if (at - target).abs() <= tolerance {
            return Ok(());
        }
        let by = if volume { (target - at) * 100.0 / max } else { target - at };
        let (key, count) = arrows(volume, by);
        if count > 120 {
            return Err("I can't reach that point precisely with the player keys, Sir.".into());
        }
        self.shortcut(key, count)?;
        until(1800, || slider.range().filter(|(now, _)| (target - now).abs() <= tolerance))
            .ok_or("I couldn't confirm that change in the YouTube player, Sir.")?;
        self.check()
    }

    // The ad has its own timeline. Identify its overlay before the player's
    // Play button, never from a link to an advertiser elsewhere on the page.
    fn ad_button(&self, skip_only: bool) -> Option<Node> {
        for (role, node) in walk(&self.document, 480) {
            if role != Role::Button {
                continue;
            }
            let label = node.name().to_lowercase();
            if shortcut_label(&label, 'k') {
                break;
            }
            if ad_control(&label, skip_only) && node.showing() {
                return Some(node);
            }
        }
        None
    }

    fn skip_ad(&self) -> Result<(), String> {
        // The countdown may still be running when the request arrives.
        let wait = if self.ad_button(false).is_some() { 5000 } else { 0 };
        let button = until(wait, || self.check().ok().and_then(|_| self.ad_button(true)))
            .ok_or("There isn't a Skip button available, Sir.")?;
        self.click(&button)
    }

    // The Settings menu exposes the actual options for this video. Never choose a
    // Premium offer, a nearby resolution, or a button by its position on screen.
    fn setting(&self, quality: bool, target: i64) -> Result<(), String> {
        // The site's top bar has a second Settings button before the player.
        let mut player = false;
        let (settings, _) = self
            .named(Role::Button, |s| {
                player |= shortcut_label(s, 'k');
                player && matches!(s, "settings" | "einstellungen")
            })
            .ok_or(UNAVAILABLE)?;
        let names = if quality { ["quality", "qualität"] } else { ["playback speed", "wiedergabegeschwindigkeit"] };
        let row = || self.named(Role::MenuItem, |label| names.iter().any(|name| label.starts_with(name)));
        let open = || {
            if let Some(item) = row() {
                return Ok(item);
            }
            for attempt in 0..2 {
                if attempt > 0 && settings.expanded() != Some(false) {
                    break;
                }
                self.click(&settings)?;
                if let Some(item) = until(850, row) {
                    return Ok(item);
                }
            }
            if settings.expanded() == Some(true) {
                self.click(&settings)?;
            }
            Err("YouTube doesn't offer that setting right now, Sir.".to_string())
        };
        let (item, value) = open()?;
        let selected = |label: &str| names.iter().any(|name| label.strip_prefix(name).is_some_and(|s| resolution(s, target)));
        let result = if quality && selected(&value) {
            Ok(())
        } else {
            self.click(&item)?;
            if quality {
                let choice = until(1200, || self.named(Role::MenuItem, |s| resolution(s, target)));
                if let Some((button, _)) = choice {
                    self.click(&button)?;
                    // A resolution closes the menu. Reopen it to check the result.
                    sleep(Duration::from_millis(350));
                    let (_, label) = open()?;
                    selected(&label).then_some(()).ok_or("I couldn't confirm that quality, Sir.")
                } else {
                    Err("That quality isn't offered for this video, Sir.")
                }
            } else {
                self.set_speed(target).map_err(|_| "I couldn't set that playback speed, Sir.")
            }
        };
        if settings.expanded() != Some(false) {
            self.click(&settings)?;
        }
        result.map_err(String::from)
    }

    fn set_speed(&self, target: i64) -> Result<(), String> {
        if !(25..=200).contains(&target) || target % 5 != 0 {
            return Err(UNAVAILABLE.into());
        }
        let slider = until(1000, || {
            self.named(Role::Slider, |s| s.is_empty() || s.contains("speed") || s.contains("geschwindigkeit"))
                .filter(|(s, _)| s.range().is_some_and(|(_, max)| (2.0..=4.0).contains(&max)))
        })
        .ok_or(UNAVAILABLE)?
        .0;
        let read = || slider.range().map(|(v, _)| (v * 100.0).round() as i64).filter(|v| (25..=400).contains(v));
        let current = read().ok_or(UNAVAILABLE)?;
        if current == target {
            return Ok(());
        }
        if let Some((button, _)) = self.named(Role::Button, |s| super::rate(s) == Some(target)) {
            self.click(&button)?;
        } else {
            let (step, _) = self
                .named(Role::Button, |s| {
                    let faster = s.starts_with("increase playback speed") || s.contains("geschwindigkeit erhöhen");
                    let slower = s.starts_with("decrease playback speed") || s.contains("geschwindigkeit verringern");
                    (if target > current { faster } else { slower }) && (s.contains("0.05") || s.contains("0,05"))
                })
                .ok_or(UNAVAILABLE)?;
            for _ in 0..(target - current).unsigned_abs().min(175) / 5 {
                self.click(&step)?;
            }
        }
        until(1300, || (read() == Some(target)).then_some(())).ok_or_else(|| UNAVAILABLE.to_string())
    }

    fn press(&self, action: &str, on: Option<bool>) -> Result<(), String> {
        let shortcut = match action {
            "mute" | "unmute" => 'm',
            "fullscreen" => 'f',
            "theatre" => 't',
            "captions" => 'c',
            "autoplay" => 'a',
            _ => return Err(UNAVAILABLE.into()),
        };
        let (button, label) = self.button(shortcut).ok_or_else(|| {
            if self.ad_button(false).is_some() { AD } else { "That control isn't available for this video, Sir." }
        })?;
        let enabled = |button: &Node, label: &str| match action {
            "mute" | "unmute" => label.starts_with("unmute") || label.contains("aufheben") || label.contains("aktivieren") && !label.contains("deaktivieren"),
            "fullscreen" => label.contains("exit") || label.contains("beenden") || label.contains("verlassen"),
            "autoplay" => label.ends_with(" on") || label.ends_with(" aktiviert") || label.ends_with(" an"),
            _ => button.toggled(),
        };
        self.check()?;
        if on == Some(enabled(&button, &label)) {
            return Ok(());
        }
        self.click(&button)?;
        if let Some(on) = on {
            until(1800, || self.button(shortcut).filter(|(b, l)| enabled(b, l) == on)).ok_or("YouTube didn't switch that control, Sir.")?;
        }
        Ok(())
    }
}

fn ad_control(label: &str, skip_only: bool) -> bool {
    matches!(label, "skip ad" | "skip ads" | "skip" | "werbung überspringen" | "überspringen")
        || (!skip_only && matches!(label, "my ad center" | "mein anzeigen-center" | "mein anzeigen-center öffnen"))
}

fn resolution(label: &str, height: i64) -> bool {
    let s = label.trim();
    if height == 0 {
        return s.starts_with("auto");
    }
    let Some((h, suffix)) = s.split_once('p') else { return false };
    h.parse::<i64>() == Ok(height) && matches!(suffix.trim_start_matches(|c: char| c.is_ascii_digit()).trim(), "" | "hd" | "4k" | "8k")
}

fn arrows(volume: bool, by: f64) -> (&'static str, usize) {
    let keys = if volume { ["down", "up"] } else { ["left", "right"] };
    (keys[usize::from(by > 0.0)], (by.abs() / 5.0).round() as usize)
}

// YouTube expands "(k)" into spoken words when a button takes keyboard focus.
fn shortcut_label(label: &str, key: char) -> bool {
    // Firefox can retain "unavailable" until the first press even while captions
    // are on. Read and verify the actual toggle state either way.
    if key == 'c' && (label.starts_with("subtitles/closed captions") || label.starts_with("untertitel")) {
        return true;
    }
    if key == 'a' {
        return matches!(label, "autoplay is on" | "autoplay is off" | "autoplay ist aktiviert" | "autoplay ist deaktiviert" | "autoplay an" | "autoplay aus");
    }
    label.strip_suffix(')').and_then(|s| s.strip_suffix(key)).is_some_and(|s| s.ends_with(" ("))
        || label.strip_suffix(key).is_some_and(|s| s.ends_with(" keyboard shortcut ") || s.ends_with(" tastenkürzel ") || s.ends_with(" tastenkombination "))
}

fn playing(label: &str) -> Option<bool> {
    let label = label.to_lowercase();
    if label.starts_with("pause") || label.starts_with("pausieren") || label.starts_with("anhalten") {
        return Some(true);
    }
    ["play", "replay", "wiedergabe", "abspielen", "erneut abspielen", "noch einmal ansehen", "fortsetzen"].iter().any(|s| label.starts_with(s)).then_some(false)
}

fn open(desktop: &Desktop, query: Option<&str>) -> Result<Page, String> {
    let site = crate::sites::find("youtube").ok_or(UNAVAILABLE)?;
    let address = match query {
        Some(q) => site.search_url(q, "en").ok_or(UNAVAILABLE)?,
        None => site.home_url(),
    };
    tokio::runtime::Handle::current().block_on(crate::apps::open_default_browser(&address))?;
    until(9000, || {
        pages(desktop).into_iter().find(|p| {
            active(&p.window)
                && youtube(&p.url).is_some_and(|url| match query {
                    Some(q) => url.path() == "/results" && url.query_pairs().any(|(key, value)| key == "search_query" && value == q),
                    None => url.path() == "/",
                })
        })
    })
    .ok_or_else(|| "I opened YouTube but can't read the page, Sir. It may need your attention.".into())
}

fn choose(desktop: &Desktop, pick: &Interests, args: &Value, selecting: bool) -> Result<Page, String> {
    let topic = args["topic"].as_str();
    let which = args["tab"].as_str();
    let mut tabs = loaded_tabs(desktop, which);
    if let Some(tab) = which {
        let n = if tab == "last" { tabs.len() } else { tab.parse().unwrap_or(0) };
        if n == 0 || n > tabs.len() {
            return Err("I can't find that YouTube tab, Sir.".into());
        }
        tabs = vec![tabs.remove(n - 1)];
    }
    let mut choices: Vec<_> = tabs
        .into_iter()
        .filter_map(|tab| {
            let score = if selecting { pick.rank(&tab.title, tab.current)? } else { i32::from(tab.current) };
            Some((score, tab))
        })
        .collect();
    if !selecting && choices.len() > 1 && !choices.iter().any(|(_, tab)| tab.current) {
        return Err("Which YouTube video, Sir? There are several open.".into());
    }
    if selecting {
        pick.prefer(&mut choices, |t| t.title.clone());
    } else {
        choices.sort_by_key(|(score, _)| -score);
    }
    // Browser titles alone cannot distinguish every video from a channel or a search.
    // Re-check the selected document instead of ever pressing Play on a guess.
    for (_, tab) in choices {
        if selecting && !tab.current {
            // Switching a browser tab does not stop the old video. Pause only the
            // verified foreground YouTube player, never some other app's audio.
            if let Some(old) = pages(desktop).into_iter().find(|p| active(&p.window) && watch(&p.url).is_some()) {
                if old.transport().is_some_and(|(_, playing)| playing) {
                    old.playback(false)?;
                }
            }
        }
        bring_forward(&tab.window)?;
        if !tab.node.selected() && !tab.node.press() {
            continue;
        }
        let page = until(3600, || {
            if !tab.node.selected() {
                return None;
            }
            pages(desktop).into_iter().find(|p| {
                active(&p.window) && (video_title(&p.document.name()) == Some(tab.title.as_str()) || p.document.name().is_empty() && watch(&p.url).is_some())
            })
        });
        if let Some(page) = page.filter(|p| watch(&p.url).is_some()) {
            return Ok(page);
        }
    }
    if !selecting || which.is_some() {
        return Err("I don't see an open YouTube video, Sir.".into());
    }
    if topic.is_none() {
        if let Some(page) = pages(desktop).into_iter().find(|p| active(&p.window)) {
            if let Some(video) = page.select(desktop, pick, 0)? {
                return Ok(video);
            }
        }
    }
    let page = open(desktop, topic)?;
    if let Some(video) = page.select(desktop, pick, 4200)? {
        return Ok(video);
    }
    // A signed-out home page can be empty. No private conversation goes into this search.
    if topic.is_none() {
        let page = open(desktop, Some("popular videos"))?;
        if let Some(video) = page.select(desktop, pick, 4000)? {
            return Ok(video);
        }
    }
    Err("I couldn't find a matching video to play on YouTube, Sir.".into())
}

pub(super) fn run(args: &Value, pick: Interests) -> Result<String, String> {
    if crate::screen_sense::locked() {
        return Err("The screen is locked, Sir.".into());
    }
    let desktop = Desktop::connect()?;
    let action = args["action"].as_str().ok_or(UNAVAILABLE)?;
    if action == "list" {
        let tabs = loaded_tabs(&desktop, None);
        let names: Vec<_> = tabs.iter().map(|t| t.title.as_str()).collect();
        return Ok(match names.as_slice() {
            [] => "I can't see any open YouTube videos, Sir.".into(),
            [title] => say(title, "I can see one YouTube tab, Sir."),
            _ => say(names.join("\n"), format!("I can see {} YouTube tabs, Sir.", names.len())),
        });
    }
    let selecting = matches!(action, "play" | "another");
    // In full screen there is a watch document but the browser hides the tab strip.
    let front = || pages(&desktop).into_iter().find(|p| active(&p.window) && watch(&p.url).is_some());
    if action == "status" {
        let page = until(900, front).ok_or("There isn't a YouTube video in front, Sir.")?;
        page.ready()?;
        let (_, running) = page.transport().ok_or(UNAVAILABLE)?;
        let title = page.document.name();
        let name = video_title(&title).unwrap_or("The video");
        let state = if running { "playing" } else { "paused" };
        let line = if page.ad_button(false).is_some() { format!("An ad is {state} on {name}.") } else { format!("{name} is {state}.") };
        return Ok(say(&line, &line));
    }
    let mut page = if let Some(page) = (!selecting).then(|| until(600, front)).flatten() {
        page
    } else {
        choose(&desktop, &pick, args, selecting)?
    };
    page.ready()?;
    if matches!(action, "seek" | "seek_to" | "progress" | "restart" | "next_chapter" | "previous_chapter" | "quality" | "speed" | "faster" | "slower")
        && page.ad_button(false).is_some()
    {
        return Err(AD.into());
    }
    let amount = args["amount"].as_i64().unwrap_or_default();
    let on = args["on"].as_bool();
    match action {
        "play" | "another" | "resume" => page.playback(true)?,
        "pause" => page.playback(false)?,
        "mute" | "unmute" => page.press(action, Some(action == "mute"))?,
        "fullscreen" | "theatre" | "captions" | "autoplay" => page.press(action, on)?,
        "speed" | "quality" => page.setting(action == "quality", args["amount"].as_i64().ok_or(UNAVAILABLE)?)?,
        "next" | "previous" => {
            page.shortcut(if action == "next" { "shift+n" } else { "shift+p" }, 1)?;
            let changed =
                until(4500, || pages(&desktop).into_iter().find(|p| active(&p.window) && watch(&p.url).is_some_and(|id| Some(id) != watch(&page.url))));
            page = changed.ok_or("YouTube didn't change videos, Sir.")?;
            page.playback(true)?;
        }
        "seek" | "seek_to" | "volume" | "set_volume" | "progress" => page.adjust(action, amount)?,
        "skip_ad" => page.skip_ad()?,
        "next_chapter" => page.shortcut("ctrl+right", 1)?,
        "previous_chapter" => page.shortcut("ctrl+left", 1)?,
        "restart" => page.shortcut("0", 1)?,
        "miniplayer" => page.shortcut("i", 1)?,
        "faster" | "slower" => page.shortcut(action, 1)?,
        _ => return Err("I don't recognise that video control, Sir.".into()),
    }
    let name = until(1200, || video_title(&page.document.name()).map(str::to_string));
    if selecting || matches!(action, "next" | "previous") {
        *LAST.lock().unwrap_or_else(|e| e.into_inner()) = name.clone().map(|title| (Instant::now(), title));
    }
    Ok(say(name.map_or_else(|| "YouTube".to_string(), |s| format!("YouTube · {s}")), "Alright."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_alone_cannot_authorise_playback() {
        let id = "Abc_123-Xyz";
        assert_eq!(watch(&format!("https://www.youtube.com/watch?list=test&v={id}&t=14")).as_deref(), Some(id));
        for url in [
            "https://www.youtube.com/",
            "https://www.youtube.com/results?search_query=film",
            "http://www.youtube.com/watch?v=Abc_123-Xyz",
            "https://www.youtube.com.invalid/watch?v=Abc_123-Xyz",
            "https://www.youtube.com@example.com/watch?v=Abc_123-Xyz",
            "https://example.com@youtube.com/watch?v=Abc_123-Xyz",
            "https://youtube.com/watch?v=Abc_123-Xyz&v=Abc_456-Xyz",
            "https://youtube.com/watch?v=Abc_123-Xyz%26x",
            "https://youtube.com/watch?v=bad",
            "https://youtube.com:8443/watch?v=Abc_123-Xyz",
        ] {
            assert_eq!(watch(url), None, "{url}");
        }
    }

    #[test]
    fn ad_indicators_do_not_double_as_skip_buttons() {
        for label in ["my ad center", "mein anzeigen-center"] {
            assert!(ad_control(label, false));
            assert!(!ad_control(label, true));
        }
        for label in ["skip", "skip ad", "werbung überspringen"] {
            assert!(ad_control(label, true));
        }
        for label in ["visit advertiser", "next (shift+n)", "skip to content", "skip navigation"] {
            assert!(!ad_control(label, false));
        }
    }

    #[test]
    fn only_a_matching_free_resolution_and_a_known_toggle_are_pressed() {
        assert!(resolution("1080p60 hd", 1080));
        assert!(resolution(" 2160p 4k", 2160));
        assert!(resolution("auto (720p)", 0));
        assert!(!resolution("auto (720p)", 720));
        assert!(!resolution("1080p premium", 1080));
        assert!(!resolution("1080p enhanced bitrate", 1080));
        assert!(!resolution("480p", 1080));
        assert!(shortcut_label("subtitles/closed captions unavailable", 'c'));
        assert!(shortcut_label("subtitles/closed captions keyboard shortcut c", 'c'));
        assert!(shortcut_label("autoplay is on", 'a'));
        assert!(!shortcut_label("play next", 'a'));
    }

    #[test]
    fn playback_is_verified_before_and_after_a_button_takes_focus() {
        for (label, state) in [
            ("pause (k)", true),
            ("pause keyboard shortcut k", true),
            ("play (k)", false),
            ("wiedergabe (k)", false),
            ("pausieren tastenkombination k", true),
            ("play keyboard shortcut k", false),
        ] {
            assert!(shortcut_label(label, 'k'));
            assert_eq!(playing(label), Some(state));
        }
        assert!(!shortcut_label("play next (shift+n)", 'k'));
        assert_eq!(playing("settings"), None);
        assert_eq!(arrows(false, -10.0), ("left", 2));
        assert_eq!(arrows(true, -10.0), ("down", 2));
        assert_eq!(arrows(false, 23.0), ("right", 5));
    }
}
