//! Screen time and the break coach: which programs Sir was in today and for how long ("what
//! did I use today", "how long have I been at the screen"), and where he asked for it a quiet
//! card after fifty minutes without a break.
//!
//! Every fifteen seconds the foreground program is noted, unless keyboard and mouse have been
//! still for two minutes (then nobody is at the screen). Five minutes away count as a break and
//! start the stretch over. The coach puts up one card, at most every fifty minutes, and never
//! over a game, a call or a full-screen film or presentation; after "remind me to take breaks"
//! he also says it (`speaks`), until "stop the break reminders". Totals are kept per day in
//! SQLite next to the memory database; nothing leaves the PC.
//!
//! Limits (2026-12-03): "warn me after two hours of Fortnite", "limit YouTube to an hour a day":
//! the time a program (or a window whose title holds the name) is in front is counted per day,
//! and he says it once when today's time passes the limit (`count_limits`), in a game too.

use crate::features::{bar, spoken, str_arg};
use crate::pattern::{re, Regex};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;
use tracing::info;

/// Seconds between two samples.
pub const SAMPLE_SECS: u64 = 15;
/// A stretch this long without a break earns the coach's card.
pub const BREAK_AFTER_SECS: u64 = 50 * 60;
/// This long away from keyboard and mouse is a break.
pub const BREAK_IS_SECS: u64 = 5 * 60;
/// Idle this long: nobody is at the screen, the time is not counted.
pub const AWAY_AFTER_SECS: u64 = 120;

#[derive(Default)]
struct State {
    /// The day the totals belong to ("2026-11-06").
    day: String,
    /// Seconds per program today.
    apps: HashMap<String, u64>,
    /// The stretch at the screen since the last break.
    stretch_secs: u64,
    /// How long Sir has been away within this stretch.
    away_secs: u64,
    /// The stretch length at which the coach last spoke up.
    nudged_at: u64,
    /// Samples since the totals were last written.
    unsaved: u32,
}

#[derive(Clone)]
pub struct Tracker {
    state: Arc<Mutex<State>>,
    conn: Arc<Mutex<Connection>>,
    coach: Arc<std::sync::atomic::AtomicBool>,
    /// The coach says it too ("remind me to take breaks").
    speaks: Arc<std::sync::atomic::AtomicBool>,
}

/// The coach's switches in the kit's store (kept across a restart), and the limits.
const COACH: &str = "break_coach";
const LIMITS: &str = "app_limit";

/// A limit on a program: its name as Sir said it, how long a day, and today's count.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Limit {
    name: String,
    secs: u64,
    day: String,
    used: u64,
    told: bool,
}

impl Limit {
    /// One sample of `day` (`in_front`: the program is in front): the line to say when today's
    /// time has just passed the limit.
    fn tick(&mut self, day: &str, in_front: bool) -> Option<String> {
        if self.day != day {
            (self.day, self.used, self.told) = (day.to_string(), 0, false);
        }
        if in_front {
            self.used += SAMPLE_SECS;
        }
        (self.used >= self.secs && !self.told).then(|| {
            self.told = true;
            format!("Sir, that is {} of {} today: the limit you set.", spoken_span(self.secs), self.name)
        })
    }
}

/// One sample of his limits: `process` and the `title` of its window are in front and Sir is
/// there. The lines to say, one for each limit today's time has just passed.
pub fn count_limits(day: &str, process: &str, title: &str) -> Vec<String> {
    let (process, title) = (process.to_lowercase(), title.to_lowercase());
    let mut lines = Vec::new();
    for (key, value, _) in crate::kit::list(LIMITS) {
        let Ok(mut limit) = serde_json::from_value::<Limit>(value) else { continue };
        let was = limit.clone();
        // ("Rocket League" is RocketLeague.exe, or a window of that title.)
        let in_front = process.contains(&key.replace(' ', "")) || title.contains(&key);
        lines.extend(limit.tick(day, in_front));
        if limit != was {
            let _ = crate::kit::put(LIMITS, &key, &json!(limit));
        }
    }
    lines
}

// --------------------------------------------------------------------------- what is blocked ----

const BLOCKS: &str = "app_block";

/// Sites he may shut by name; a program is known by itself.
const SITES: &[&str] = &["YouTube", "TikTok", "Instagram", "Twitch", "Netflix", "Reddit", "Facebook", "Twitter", "Snapchat", "Pinterest", "Amazon", "Disney+", "Prime Video", "Crunchyroll", "Discord", "WhatsApp", "Roblox", "Steam", "chess.com", "Minecraft", "Fortnite", "Valorant", "League of Legends", "Rocket League", "Overwatch", "Counter-Strike"];

/// "YouTube" and "you tube" are one.
fn plain(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// "Block YouTube until eight", "keep me off TikTok for two hours", "sperr YouTube bis acht",
/// "unblock YouTube", "what's blocked?": this tool's arguments. (`Err`: until when is missing.)
pub fn block_order(s: &str) -> Option<Result<Value, Value>> {
    static BLOCK: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:please )?(?:block|keep me (?:off|away from|out of)|(?:don'?t let me|stop me (?:from )?) ?(?:open(?:ing)?|us(?:e|ing)|play(?:ing)?|watch(?:ing)?|on|onto|go(?:ing)? on(?:to)?)|sperre?|blockiere?) (?P<what>.+?)(?: for me)?(?: (?P<when>(?:until|till|til|for|bis|für|while|during|solange|während) .+))?$")
    });
    static FREE: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:(?:unblock|unlock|stop blocking|(?:lift|remove|end|delete) the block (?:on|from|of)|entsperre?|(?:gib|gebe?)) (?P<what>.+?)(?: again| wieder frei)?|(?:allow|let me (?:open|use|play|watch|on|onto)) (?P<what2>.+?) again)$")
    });
    static LIST: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:what'?s|what is|what are|which (?:apps?|programs?|sites?|websites?|games?) are) (?:still |currently )?blocked(?: right now| at the moment)?|was ist (?:gerade |noch )?(?:gesperrt|blockiert))$"));
    static IS_IT: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:is (?P<what>.+?) (?:still )?blocked|ist (?P<what2>.+?) (?:noch )?(?:gesperrt|blockiert))$"));
    if LIST.is_match(s) || IS_IT.captures(s).and_then(|c| known(c.name("what").or(c.name("what2"))?.as_str())).is_some() {
        return Some(Ok(json!({ "action": "blocks" })));
    }
    if let Some(c) = FREE.captures(s) {
        let name = c.name("what").or(c.name("what2"))?.as_str();
        return each(name).map(|apps| Ok(json!({ "action": "unblock", "app": apps.join(" and ") })));
    }
    let c = BLOCK.captures(s)?;
    let app = each(&c["what"])?.join(" and ");
    let Some(when) = c.name("when").map(|when| when.as_str()) else {
        return Some(Err(json!({ "question": "Until when, Sir?", "orders": [format!("block {app} until {{}}"), format!("block {app} for {{}}")], "tool": "screen_time_report" })));
    };
    // ("While I do my homework", "until I say so": until he frees it.)
    static OPEN: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:while|during|solange|während|(?:until|till|til) i|bis ich|for (?:good|now)|für immer|until further notice)\b"));
    if OPEN.is_match(when) {
        return Some(Ok(json!({ "action": "block", "app": app, "until": NO_END })));
    }
    let now = chrono::Local::now();
    let span = ["for ", "für "].iter().find_map(|lead| when.strip_prefix(lead)).and_then(crate::later::span_secs);
    let until = span.map(|secs| now + chrono::Duration::seconds(secs)).or_else(|| crate::later::until(when, now))?;
    Some(Ok(json!({ "action": "block", "app": app, "until": until.timestamp() })))
}

/// The site or program he means, by the name it bears.
fn known(name: &str) -> Option<String> {
    let site = SITES.iter().find(|site| plain(site) == plain(name)).map(|site| site.to_string());
    site.or_else(|| crate::appindex::is_known(name).then(|| crate::apps::display_name(name)))
}

/// "YouTube and TikTok": each of them (`None`: one is no site or program of his).
fn each(names: &str) -> Option<Vec<String>> {
    if let Some(one) = known(names) {
        return Some(vec![one]);
    }
    names.replace(" und ", " and ").replace(", ", " and ").split(" and ").map(|name| known(name.trim())).collect()
}

/// A block without an end: until he frees it.
const NO_END: i64 = 4_102_444_800;

/// What is shut, and until when.
fn blocks() -> Vec<(String, i64)> {
    crate::kit::list(BLOCKS).into_iter().filter_map(|(_, v, _)| Some((v["name"].as_str()?.to_string(), v["until"].as_i64()?))).collect()
}

/// Which of them stands in front, and whether as a page: a program by its process, a site by a
/// part of its tab's title ("A film - YouTube — Mozilla Firefox"; a page about YouTube is none).
fn shut(blocks: &[(String, i64)], process: &str, title: &str) -> Option<(String, i64, bool)> {
    let (browser, process) = (crate::read_later::is_browser(process), plain(process));
    let parts: Vec<String> = title.replace(['—', '–', '|', '·', '/'], "-").split(" - ").map(plain).collect();
    let pages: Vec<&str> = parts.iter().map(|part| part.trim_start_matches(|c: char| c.is_ascii_digit())).collect();
    blocks.iter().find_map(|(name, until)| {
        let key = plain(name);
        // ("Minecraft 1.21.4" of a program named "java". A tab is closed in a browser only.)
        let named = |part: &String| part.strip_prefix(key.as_str()).is_some_and(|more| process.starts_with("java") || more.chars().all(|c| c.is_ascii_digit()));
        let program = key.len() > 2 && (process.contains(&key) || !browser && parts.iter().any(named));
        (program || browser && pages.contains(&key.as_str())).then(|| (name.clone(), *until, !program))
    })
}

/// "20:00", or with its day.
fn until_told(until: i64) -> String {
    if until >= NO_END {
        return "you free it".into();
    }
    let at = chrono::DateTime::from_timestamp(until, 0).unwrap_or_default().with_timezone(&chrono::Local);
    at.format(if at.date_naive() == chrono::Local::now().date_naive() { "%H:%M" } else { "%A, %H:%M" }).to_string()
}

/// What he answers when a blocked one is to be opened ("open YouTube", an address of it).
pub fn refused(args: &Value) -> Option<String> {
    let asked = plain(str_arg(args, &["app_name", "name", "app", "application", "platform_or_url"])?);
    let now = chrono::Local::now().timestamp();
    let (name, until) = blocks().into_iter().find(|(name, until)| *until > now && is_of(&plain(name), &asked))?;
    Some(format!("{name} is blocked until {}, Sir.", until_told(until)))
}

/// Whether what is to be opened is the blocked one, or a page of it.
fn is_of(key: &str, asked: &str) -> bool {
    asked == key || asked.contains(&format!("{key}com"))
}

/// Whose block he has told of lately, and when: once a minute is enough.
static TOLD: std::sync::Mutex<Vec<(String, std::time::Instant)>> = std::sync::Mutex::new(Vec::new());

/// Whether it is time to tell of this block (again); notes it.
fn to_tell(name: &str) -> bool {
    let mut told = TOLD.lock().unwrap_or_else(|e| e.into_inner());
    told.retain(|(_, at)| at.elapsed() < Duration::from_secs(60));
    let new = !told.iter().any(|(known, _)| known == name);
    if new {
        told.push((name.to_string(), std::time::Instant::now()));
    }
    new
}

/// Keeps shut what he blocked, for as long as something is: a site's tab is closed, a program is
/// put down each time it comes up (never ended: what he has open in it stays).
pub fn keep_shut() {
    use crate::winctl::{manage, WindowAction, WindowTarget};
    use std::sync::atomic::{AtomicBool, Ordering};
    static ON: AtomicBool = AtomicBool::new(false);
    if cfg!(test) || blocks().is_empty() || ON.swap(true, Ordering::AcqRel) {
        return;
    }
    tokio::spawn(async {
        loop {
            let now = chrono::Local::now().timestamp();
            let (over, on): (Vec<_>, Vec<_>) = blocks().into_iter().partition(|(_, until)| *until <= now);
            for (name, _) in over {
                crate::kit::remove(BLOCKS, &plain(&name));
            }
            if on.is_empty() {
                break;
            }
            let (process, title) = (crate::platform::foreground_process().unwrap_or_default(), crate::platform::foreground_title().unwrap_or_default());
            if let Some((name, until, page)) = shut(&on, &process, &title) {
                info!("[BLOCK] {name} is blocked: its {} goes", if page { "tab" } else { "window" });
                if !page || manage(WindowAction::CloseTab, WindowTarget::Active).await.is_err() {
                    let _ = manage(WindowAction::Minimize, WindowTarget::Active).await;
                }
                if to_tell(&name) {
                    crate::announcements::say(format!("{name} is blocked until {}, Sir.", until_told(until)));
                }
            }
            tokio::time::sleep(Duration::from_secs(3)).await;
        }
        ON.store(false, Ordering::Release);
    });
}

/// What the coach says after a stretch without a break.
pub fn break_line(stretch_secs: u64) -> String {
    format!("Sir, that is {} at the screen without a break. Time to stand up and stretch for five minutes.", spoken_span(stretch_secs))
}

fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

/// The programs that stood in front lately, the newest last.
static RECENT: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

pub(crate) fn note_recent(app: &str) {
    let mut recent = RECENT.lock().unwrap_or_else(|e| e.into_inner());
    recent.retain(|known| known != app);
    recent.push(app.to_string());
    let old = recent.len().saturating_sub(12);
    recent.drain(..old);
}

/// "Reopen the last program I closed": the one he used last that no longer runs.
pub async fn last_closed() -> Option<String> {
    let recent = RECENT.lock().unwrap_or_else(|e| e.into_inner()).clone();
    for app in recent.into_iter().rev().filter(|app| !crate::tools::names_jai(app) && crate::intents::known_app(app)) {
        if !crate::apps::is_running(&app).await {
            return Some(app);
        }
    }
    None
}

/// A program's name as Sir knows it ("chrome.exe" → "Chrome", "Code.exe" → "VS Code").
pub fn app_name(process: &str) -> String {
    let stem = process.trim().trim_end_matches(".exe").trim_end_matches(".EXE");
    match stem.to_lowercase().as_str() {
        "" => "Desktop".to_string(),
        "code" => "VS Code".to_string(),
        "msedge" => "Edge".to_string(),
        "javaw" | "java" => "Minecraft / Java".to_string(),
        "winword" => "Word".to_string(),
        "powerpnt" => "PowerPoint".to_string(),
        "explorer" => "File Explorer".to_string(),
        "applicationframehost" => "Windows app".to_string(),
        "jai" => "J.A.I.".to_string(),
        "windowsterminal" => "Terminal".to_string(),
        lower => crate::appindex::spelt(lower).unwrap_or_else(|| {
            let mut c = lower.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        }),
    }
}

/// "1 h 05 min", "12 min", "under a minute".
pub fn span(secs: u64) -> String {
    match (secs / 3600, (secs % 3600) / 60) {
        (0, 0) => "under a minute".to_string(),
        (0, m) => format!("{m} min"),
        (h, m) => format!("{h} h {m:02} min"),
    }
}

/// The same for speech: "an hour and five minutes", "twelve minutes".
fn spoken_span(secs: u64) -> String {
    let (h, m) = (secs / 3600, (secs % 3600) / 60);
    let hours = match h {
        0 => String::new(),
        1 => "an hour".to_string(),
        n => format!("{n} hours"),
    };
    let minutes = match m {
        0 => String::new(),
        1 => "one minute".to_string(),
        n => format!("{n} minutes"),
    };
    match (hours.is_empty(), minutes.is_empty()) {
        (true, true) => "less than a minute".to_string(),
        (false, true) => hours,
        (true, false) => minutes,
        (false, false) => format!("{hours} and {minutes}"),
    }
}

impl Tracker {
    pub fn open(path: &Path) -> Result<Self, String> {
        let conn = Connection::open(path).map_err(|e| e.to_string())?;
        conn.busy_timeout(Duration::from_secs(3)).map_err(|e| e.to_string())?;
        Self::init(conn)
    }

    pub fn in_memory() -> Self {
        Self::init(Connection::open_in_memory().expect("in-memory SQLite")).expect("screen-time schema")
    }

    fn init(conn: Connection) -> Result<Self, String> {
        conn.execute_batch("CREATE TABLE IF NOT EXISTS screen_time (day TEXT NOT NULL, app TEXT NOT NULL, seconds INTEGER NOT NULL, PRIMARY KEY (day, app));").map_err(|e| e.to_string())?;
        Ok(Self { state: Arc::new(Mutex::new(State::default())), conn: Arc::new(Mutex::new(conn)), coach: Arc::new(std::sync::atomic::AtomicBool::new(false)), speaks: Arc::new(std::sync::atomic::AtomicBool::new(false)) })
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn conn(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The coach on or off, and whether he says it too; kept across a restart (`restore_coach`).
    pub fn set_coach(&self, on: bool, speaks: bool) {
        self.coach.store(on, std::sync::atomic::Ordering::Release);
        self.speaks.store(on && speaks, std::sync::atomic::Ordering::Release);
        let _ = crate::kit::put(COACH, "coach", &json!({"on": on, "speaks": on && speaks}));
    }

    /// The coach as Sir last set it (called once the kit knows its database).
    pub fn restore_coach(&self) {
        if let Some(kept) = crate::kit::get(COACH, "coach") {
            self.coach.store(kept["on"] == true, std::sync::atomic::Ordering::Release);
            self.speaks.store(kept["speaks"] == true, std::sync::atomic::Ordering::Release);
        }
    }

    pub fn coach(&self) -> bool {
        self.coach.load(std::sync::atomic::Ordering::Acquire)
    }

    pub fn speaks(&self) -> bool {
        self.speaks.load(std::sync::atomic::Ordering::Acquire)
    }

    /// Today's totals as they are in the database (a restart continues the day).
    fn load(&self, day: &str) -> HashMap<String, u64> {
        let conn = self.conn();
        let Ok(mut stmt) = conn.prepare("SELECT app, seconds FROM screen_time WHERE day = ?1") else { return HashMap::new() };
        stmt.query_map(params![day], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?.max(0) as u64))).map(|rows| rows.flatten().collect()).unwrap_or_default()
    }

    fn save(&self, day: &str, apps: &HashMap<String, u64>) {
        let conn = self.conn();
        for (app, secs) in apps {
            let _ = conn.execute("INSERT INTO screen_time (day, app, seconds) VALUES (?1, ?2, ?3) ON CONFLICT(day, app) DO UPDATE SET seconds = excluded.seconds", params![day, app, *secs as i64]);
        }
    }

    /// One sample: `process` is in front, keyboard and mouse have been still for `idle_secs`,
    /// `fullscreen` says a game or a film covers the screen. The length of the stretch in
    /// seconds when it is time for the coach's card.
    pub fn sample(&self, day: &str, process: &str, idle_secs: u64, fullscreen: bool) -> Option<u64> {
        note_recent(&app_name(process));
        let mut s = self.state();
        if s.day != day {
            // A new day (or the first sample): yesterday is written, today starts from what
            // the database already has.
            if !s.day.is_empty() {
                let (old_day, old) = (s.day.clone(), std::mem::take(&mut s.apps));
                drop(s);
                self.save(&old_day, &old);
                s = self.state();
            }
            drop(s);
            let known = self.load(day);
            s = self.state();
            s.day = day.to_string();
            s.apps = known;
            s.unsaved = 0;
        }
        if idle_secs >= AWAY_AFTER_SECS {
            // Away: the time is nobody's. Long enough away is a break.
            s.away_secs += SAMPLE_SECS;
            if s.away_secs.max(idle_secs) >= BREAK_IS_SECS {
                s.stretch_secs = 0;
                s.nudged_at = 0;
            }
            return None;
        }
        s.away_secs = 0;
        *s.apps.entry(app_name(process)).or_default() += SAMPLE_SECS;
        s.stretch_secs += SAMPLE_SECS;
        s.unsaved += 1;
        if s.unsaved >= 4 {
            s.unsaved = 0;
            let (day, apps) = (s.day.clone(), s.apps.clone());
            drop(s);
            self.save(&day, &apps);
            s = self.state();
        }
        let due = self.coach() && !fullscreen && s.stretch_secs >= BREAK_AFTER_SECS && s.stretch_secs - s.nudged_at >= BREAK_AFTER_SECS;
        if due {
            s.nudged_at = s.stretch_secs;
            return Some(s.stretch_secs);
        }
        None
    }

    /// Today's programs, longest first, and the current stretch.
    pub fn today(&self) -> (Vec<(String, u64)>, u64) {
        let s = self.state();
        let mut apps: Vec<(String, u64)> = s.apps.iter().map(|(a, secs)| (a.clone(), *secs)).collect();
        apps.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        (apps, s.stretch_secs)
    }

    /// The last seven days' totals as (day, seconds), oldest first.
    pub fn week(&self) -> Vec<(String, u64)> {
        let (day, apps) = {
            let s = self.state();
            (s.day.clone(), s.apps.clone())
        };
        if !day.is_empty() {
            self.save(&day, &apps);
        }
        let conn = self.conn();
        let Ok(mut stmt) = conn.prepare("SELECT day, SUM(seconds) FROM screen_time GROUP BY day ORDER BY day DESC LIMIT 7") else { return Vec::new() };
        let mut days: Vec<(String, u64)> = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?.max(0) as u64))).map(|rows| rows.flatten().collect()).unwrap_or_default();
        days.reverse();
        days
    }

    /// The programs of the days from `from` to `to`, longest first, and how many of those days count.
    fn between(&self, from: chrono::NaiveDate, to: chrono::NaiveDate) -> (Vec<(String, u64)>, u64) {
        let (day, apps) = {
            let s = self.state();
            (s.day.clone(), s.apps.clone())
        };
        if !day.is_empty() {
            self.save(&day, &apps);
        }
        let (conn, span) = (self.conn(), [from.to_string(), to.to_string()]);
        let days = conn.query_row("SELECT count(DISTINCT day) FROM screen_time WHERE day BETWEEN ?1 AND ?2", span.clone(), |r| r.get::<_, i64>(0)).unwrap_or(0).max(0) as u64;
        let Ok(mut stmt) = conn.prepare("SELECT app, SUM(seconds) FROM screen_time WHERE day BETWEEN ?1 AND ?2 GROUP BY app ORDER BY 2 DESC, 1") else { return (Vec::new(), 0) };
        let apps = stmt.query_map(span, |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?.max(0) as u64))).map(|rows| rows.flatten().collect()).unwrap_or_default();
        (apps, days)
    }

    /// The `screen_time_report` tool.
    pub fn tool(&self, args: &Value) -> Result<String, String> {
        let action = str_arg(args, &["action"]).unwrap_or("today").to_lowercase();
        match action.as_str() {
            "coach_on" | "coach_off" => {
                let on = action == "coach_on";
                self.set_coach(on, self.speaks());
                Ok(spoken(format!("Break coach {}.", if on { "on" } else { "off" }), if on { "The break coach is on, Sir. A card after fifty minutes, never over a game." } else { "The break coach is off, Sir." }))
            }
            "remind" => {
                self.set_coach(true, true);
                Ok(spoken("Break reminders on: after fifty minutes at the screen without a break, never over a game, a call or a presentation.", "I'll remind you, Sir: after fifty minutes without a break, never over a game, a call or a presentation."))
            }
            "limit" => {
                let name = str_arg(args, &["app", "name"]).map(str::trim).filter(|n| !n.is_empty()).ok_or("Which program, Sir?")?;
                let secs = args["secs"].as_u64().filter(|s| (60..=86_400).contains(s)).ok_or("For how long a day, Sir?")?;
                let limit = Limit { name: name.to_string(), secs, day: today(), used: 0, told: false };
                crate::kit::put(LIMITS, &name.to_lowercase(), &json!(limit))?;
                Ok(spoken(format!("Limit: {name}, {} a day.", span(secs)), format!("I'll tell you after {} of {name} a day, Sir.", spoken_span(secs))))
            }
            "unlimit" => {
                let name = str_arg(args, &["app", "name"]).map(str::trim).filter(|n| !n.is_empty()).ok_or("Which limit, Sir?")?;
                if !crate::kit::remove(LIMITS, &name.to_lowercase()) {
                    return Err(format!("There is no limit on {name}, Sir."));
                }
                Ok(spoken(format!("No limit on {name} any more."), format!("The {name} limit is gone, Sir.")))
            }
            "block" => {
                let name = str_arg(args, &["app", "name"]).map(str::trim).filter(|n| !plain(n).is_empty()).ok_or("Which program or site, Sir?")?;
                let until = args["until"].as_i64().filter(|until| *until > chrono::Local::now().timestamp()).ok_or("Until when, Sir?")?;
                let names = each(name).unwrap_or_else(|| vec![name.to_string()]);
                for name in &names {
                    crate::kit::put(BLOCKS, &plain(name), &json!({ "name": name, "until": until }))?;
                    // (The answer tells it: not again as its window goes.)
                    to_tell(name);
                }
                keep_shut();
                let line = format!("{} {} blocked until {}, Sir.", crate::briefing::join_and(&names), if names.len() == 1 { "is" } else { "are" }, if names.len() == 1 { until_told(until) } else { until_told(until).replace("free it", "free them") });
                Ok(spoken(&line, &line))
            }
            "unblock" => {
                let name = str_arg(args, &["app", "name"]).map(str::trim).filter(|n| !n.is_empty()).ok_or("Which one, Sir?")?;
                let freed: Vec<String> = each(name).unwrap_or_else(|| vec![name.to_string()]).into_iter().filter(|name| crate::kit::remove(BLOCKS, &plain(name))).collect();
                let line = match freed.len() {
                    0 => format!("{name} isn't blocked, Sir."),
                    1 => format!("{} is free again, Sir.", freed[0]),
                    _ => format!("{} are free again, Sir.", crate::briefing::join_and(&freed)),
                };
                Ok(spoken(&line, &line))
            }
            "blocks" => {
                let now = chrono::Local::now().timestamp();
                let told: Vec<String> = blocks().into_iter().filter(|(_, until)| *until > now).map(|(name, until)| format!("{name} until {}", until_told(until))).collect();
                let line = if told.is_empty() { "Nothing is blocked, Sir.".to_string() } else { format!("Blocked, Sir: {}.", crate::briefing::join_and(&told)) };
                Ok(spoken(&line, &line))
            }
            "limits" => {
                let day = today();
                let limits: Vec<Limit> = crate::kit::list(LIMITS).into_iter().filter_map(|(_, value, _)| serde_json::from_value(value).ok()).collect();
                if limits.is_empty() {
                    return Ok(spoken("No limits.", "You have no limits set, Sir."));
                }
                let used = |l: &Limit| if l.day == day { l.used } else { 0 };
                let lines: Vec<String> = limits.iter().map(|l| format!("{}  {} a day  ({} today)", l.name, span(l.secs), span(used(l)))).collect();
                let told: Vec<String> = limits.iter().map(|l| format!("{} for {} a day", l.name, spoken_span(l.secs))).collect();
                Ok(spoken(format!("Limits\n{}", lines.join("\n")), format!("{}, Sir: {}.", if told.len() == 1 { "One limit".to_string() } else { format!("{} limits", told.len()) }, told.join(", "))))
            }
            "week" => {
                let days = self.week();
                if days.is_empty() {
                    return Ok(spoken("No screen time recorded yet.", "I have no screen time on record yet, Sir."));
                }
                let most = days.iter().map(|d| d.1).max().unwrap_or(1).max(1);
                let lines: Vec<String> = days.iter().map(|(day, secs)| format!("{day}  {}  {}", bar(*secs as f64 / most as f64, 20), span(*secs))).collect();
                let total: u64 = days.iter().map(|d| d.1).sum();
                Ok(spoken(format!("Screen time, last {} days\n{}", days.len(), lines.join("\n")), format!("{} at the screen over the last {} days, Sir. That is {} a day.", spoken_span(total), days.len(), spoken_span(total / days.len() as u64))))
            }
            // "How long was I at the PC yesterday?", "which program did I use most this month?", "how long
            // did I use Discord last week?"
            "past" => {
                let (from, to, told) = crate::music_memory::days(str_arg(args, &["when"]).unwrap_or("today"), chrono::Local::now()).ok_or("I keep your screen time by the day, Sir, not by the hour.")?;
                let (apps, days) = self.between(from, to);
                let total: u64 = apps.iter().map(|a| a.1).sum();
                let Some(top) = apps.first() else {
                    return Ok(spoken(format!("No screen time {told}."), format!("I have nothing on record {told}, Sir.")));
                };
                if let Some(name) = str_arg(args, &["app", "name"]).map(str::trim).filter(|n| !n.is_empty()) {
                    let wanted = crate::apps::normalize(name);
                    let secs: u64 = apps.iter().filter(|(app, _)| crate::apps::normalize(app).contains(&wanted)).map(|a| a.1).sum();
                    return Ok(if secs == 0 { spoken(format!("{name}: not used {told}."), format!("Not at all {told}, Sir.")) } else { spoken(format!("{name}, {told}: {}", span(secs)), format!("{} {told}, Sir.", crate::pim::capitalise(&spoken_span(secs)))) });
                }
                let lines: Vec<String> = apps.iter().take(10).map(|(app, secs)| format!("{}  {}  {app}", bar(*secs as f64 / total as f64, 20), span(*secs))).collect();
                let line = if args["most"] == true {
                    let second = apps.get(1).map_or(String::new(), |(app, secs)| format!(" {app} comes second, with {}.", spoken_span(*secs)));
                    format!("{}, Sir: {} {told}.{second}", top.0, spoken_span(top.1))
                } else {
                    let a_day = if days > 1 { format!(" That is {} a day.", spoken_span(total / days)) } else { String::new() };
                    format!("{} at the screen {told}, Sir, most of it in {}: {}.{a_day}", crate::pim::capitalise(&spoken_span(total)), top.0, spoken_span(top.1))
                };
                Ok(spoken(format!("Screen time {told}: {}\n{}", span(total), lines.join("\n")), line))
            }
            "break" | "stretch" | "session" => {
                let (_, stretch) = self.today();
                let left = BREAK_AFTER_SECS.saturating_sub(stretch);
                Ok(spoken(
                    format!("At the screen without a break: {}", span(stretch)),
                    if stretch < 60 { "You have only just sat down, Sir.".to_string() } else if left == 0 { format!("{} without a break, Sir. Five minutes away would do you good.", spoken_span(stretch)) } else { format!("{} without a break, Sir.", spoken_span(stretch)) },
                ))
            }
            _ => {
                let (apps, stretch) = self.today();
                let total: u64 = apps.iter().map(|a| a.1).sum();
                if total == 0 {
                    return Ok(spoken("No screen time recorded today yet.", "Nothing on record for today yet, Sir."));
                }
                let lines: Vec<String> = apps.iter().take(10).map(|(app, secs)| format!("{}  {}  {app}", bar(*secs as f64 / total as f64, 20), span(*secs))).collect();
                let top = &apps[0];
                Ok(spoken(
                    format!("Screen time today: {} (current stretch {})\n{}", span(total), span(stretch), lines.join("\n")),
                    format!("{} at the screen today, Sir, most of it in {}: {}.", spoken_span(total), top.0, spoken_span(top.1)),
                ))
            }
        }
    }
}

pub fn tool_definition() -> Value {
    json!({"type": "function", "function": {
        "name": "screen_time_report",
        "description": "Screen time, the break coach and limits on programs. action today (programs used today and for how long), week (the last seven days), break (how long Sir has been at the screen without a break), coach_on / coach_off (the quiet card after fifty minutes), remind (break reminders said aloud), limit (tell Sir after so long a day in app: secs), limits (the limits he set), unlimit (remove the limit on app), block (keep app or a site shut until a time), unblock, blocks (what is blocked).",
        "parameters": {"type": "object", "properties": {
            "action": {"type": "string", "enum": ["today", "week", "past", "break", "coach_on", "coach_off", "remind", "limit", "limits", "unlimit", "block", "unblock", "blocks"]},
            "when": {"type": "string", "description": "past: yesterday, last week, this month, Monday"},
            "app": {"type": "string", "description": "limit / unlimit / past / block / unblock: the program or site, e.g. Fortnite, YouTube"},
            "secs": {"type": "integer", "description": "limit: how long a day, in seconds"},
            "until": {"type": "integer", "description": "block: until when (Unix time)"}
        }, "required": []}
    }})
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: &str = "2026-11-06";

    fn sit(tracker: &Tracker, process: &str, secs: u64) -> Vec<u64> {
        (0..secs / SAMPLE_SECS).filter_map(|_| tracker.sample(DAY, process, 3, false)).collect()
    }

    #[test]
    fn programs_are_counted_only_while_sir_is_at_the_screen() {
        let t = Tracker::in_memory();
        sit(&t, "Code.exe", 600);
        sit(&t, "chrome.exe", 300);
        // Idle for two minutes and more: nobody's time.
        for _ in 0..8 {
            assert_eq!(t.sample(DAY, "chrome.exe", 150, false), None);
        }
        let (apps, stretch) = t.today();
        assert_eq!(apps, vec![("VS Code".to_string(), 600), ("Chrome".to_string(), 300)]);
        assert_eq!(stretch, 900, "two minutes away is not a break yet");
        // The totals survive a restart on the same day and start over on the next.
        let said = t.tool(&json!({})).unwrap();
        assert!(said.contains("Screen time today: 15 min") && said.contains("VS Code") && said.contains("most of it in VS Code: 10 minutes"), "{said}");
        assert_eq!(t.week(), vec![(DAY.to_string(), 900)]);
        t.sample("2026-11-07", "Code.exe", 3, false);
        assert_eq!(t.today().0, vec![("VS Code".to_string(), SAMPLE_SECS)]);
        assert_eq!(t.week(), vec![(DAY.to_string(), 900), ("2026-11-07".to_string(), SAMPLE_SECS)]);
        assert_eq!((app_name("javaw.exe"), app_name("Discord.exe"), app_name("")), ("Minecraft / Java".to_string(), "Discord".to_string(), "Desktop".to_string()));
    }

    #[test]
    fn the_coach_speaks_up_after_fifty_minutes_and_a_break_starts_the_stretch_over() {
        let _kit = crate::kit::test_lock();
        let t = Tracker::in_memory();
        assert!(sit(&t, "Code.exe", BREAK_AFTER_SECS + 300).is_empty(), "nothing he did not ask for");
        let t = Tracker::in_memory();
        t.tool(&json!({"action": "coach_on"})).unwrap();
        assert_eq!(sit(&t, "Code.exe", BREAK_AFTER_SECS - SAMPLE_SECS), Vec::<u64>::new(), "not a second early");
        assert_eq!(t.sample(DAY, "Code.exe", 3, false), Some(BREAK_AFTER_SECS));
        // Not again until another fifty minutes have passed.
        assert_eq!(sit(&t, "Code.exe", BREAK_AFTER_SECS - SAMPLE_SECS), Vec::<u64>::new());
        assert_eq!(t.sample(DAY, "Code.exe", 3, false), Some(2 * BREAK_AFTER_SECS));
        // Five minutes away: the stretch starts over.
        for _ in 0..(BREAK_IS_SECS / SAMPLE_SECS) {
            t.sample(DAY, "Code.exe", AWAY_AFTER_SECS + 5, false);
        }
        assert_eq!(t.today().1, 0);
        // Never over a full-screen game, and never with the coach off.
        assert_eq!((0..BREAK_AFTER_SECS / SAMPLE_SECS + 4).filter_map(|_| t.sample(DAY, "javaw.exe", 3, true)).count(), 0);
        let t = Tracker::in_memory();
        t.tool(&json!({"action": "coach_off"})).unwrap();
        assert!(sit(&t, "Code.exe", BREAK_AFTER_SECS + 300).is_empty());
        let said = t.tool(&json!({"action": "break"})).unwrap();
        assert!(said.contains("55 min") && said.contains("Five minutes away"), "{said}");
        // A long idle reported by Windows is a break even on the first away sample.
        let t = Tracker::in_memory();
        sit(&t, "Code.exe", 1200);
        t.sample(DAY, "Code.exe", BREAK_IS_SECS + 10, false);
        assert_eq!(t.today().1, 0);
    }

    #[test]
    fn break_reminders_are_said_and_kept_across_a_restart() {
        let _kit = crate::kit::test_lock();
        let t = Tracker::in_memory();
        assert!(!t.coach() && !t.speaks(), "only where he asked for it");
        assert!(t.tool(&json!({"action": "remind"})).unwrap().contains("never over a game, a call or a presentation"));
        // A restart finds them as he left them.
        let again = Tracker::in_memory();
        again.restore_coach();
        assert!(again.coach() && again.speaks());
        // After fifty minutes the stretch is said, then again after the next fifty.
        assert_eq!(sit(&again, "Code.exe", 2 * BREAK_AFTER_SECS), vec![BREAK_AFTER_SECS, 2 * BREAK_AFTER_SECS]);
        assert_eq!(break_line(BREAK_AFTER_SECS), "Sir, that is 50 minutes at the screen without a break. Time to stand up and stretch for five minutes.");
        // Off is off, card and voice, and stays off.
        again.tool(&json!({"action": "coach_off"})).unwrap();
        let third = Tracker::in_memory();
        third.restore_coach();
        assert!(!third.coach() && !third.speaks());
        assert!(only_the_order_sets_it(), "a question never switches the coach");
    }

    fn only_the_order_sets_it() -> bool {
        ["remind", "coach_on", "coach_off", "limit", "unlimit", "block", "unblock"].iter().all(|action| !crate::tools::only_looks("screen_time_report", &json!({"action": action})))
            && ["today", "week", "past", "break", "limits", "blocks"].iter().all(|action| crate::tools::only_looks("screen_time_report", &json!({"action": action})))
    }

    #[test]
    fn what_he_blocks_stays_shut_until_then() {
        let _one = crate::kit::test_lock();
        crate::kit::clear(BLOCKS);
        let now = chrono::Local::now();
        for (said, app, secs) in [("block youtube for two hours", "YouTube", 7200), ("keep me off tiktok for an hour", "TikTok", 3600), ("dont let me watch netflix for 30 minutes", "Netflix", 1800), ("sperr youtube für zwei stunden", "YouTube", 7200)] {
            let args = block_order(said).unwrap_or_else(|| panic!("{said}")).unwrap();
            assert_eq!((args["action"].as_str(), args["app"].as_str()), (Some("block"), Some(app)), "{said}");
            assert!((args["until"].as_i64().unwrap() - now.timestamp() - secs).abs() < 5, "{said}: {args}");
        }
        assert!(block_order("block youtube until eight").unwrap().unwrap()["until"].as_i64().unwrap() > now.timestamp());
        assert_eq!(block_order("block youtube").unwrap().unwrap_err()["question"], "Until when, Sir?");
        assert_eq!(block_order("unblock youtube").unwrap().unwrap(), json!({"action": "unblock", "app": "YouTube"}));
        for said in ["whats blocked", "what's blocked", "is youtube still blocked"] {
            assert_eq!(block_order(said).unwrap().unwrap(), json!({"action": "blocks"}), "{said}");
        }
        assert_eq!(block_order("block youtube and tiktok while i do my homework").unwrap().unwrap(), json!({"action": "block", "app": "YouTube and TikTok", "until": NO_END}));
        assert_eq!(block_order("don't let me open youtube until i say so").unwrap().unwrap()["until"], NO_END);
        assert_eq!(until_told(NO_END), "you free it");
        assert!(is_of("youtube", "youtube") && is_of("youtube", &plain("https://www.youtube.com/watch?v=x")) && !is_of("youtube", &plain("YouTube Music")) && !is_of("kate", "krita"));
        for other in ["block max until eight", "block my calendar for two hours", "let me play again", "allow notifications again", "block"] {
            assert!(block_order(other).is_none(), "{other}");
        }
        let all = [("YouTube".to_string(), 9), ("Discord".to_string(), 9), ("Minecraft".to_string(), 9)];
        let seen = |process: &str, title: &str| shut(&all, process, title).map(|(name, _, page)| (name, page));
        assert_eq!(seen("firefox", "Some film - YouTube — Mozilla Firefox"), Some(("YouTube".into(), true)));
        assert_eq!(seen("chrome", "(3) YouTube - Google Chrome"), Some(("YouTube".into(), true)));
        assert_eq!(seen("Discord", "#general | Friends"), Some(("Discord".into(), false)));
        assert_eq!(seen("java", "Minecraft* 1.21.4 - Singleplayer"), Some(("Minecraft".into(), false)), "a game is put down, its keys left alone");
        assert_eq!(seen("java", "Minecraft NeoForge* 1.21.1"), Some(("Minecraft".into(), false)));
        assert_eq!((seen("kwrite", "Minecraft notes.txt - KWrite"), seen("mpv", "YouTube - film")), (None, Some(("YouTube".into(), false))));
        assert_eq!(seen("firefox", "How to embed a YouTube film - Some page — Mozilla Firefox"), None, "a page about it is none of it");
        let db = Tracker::in_memory();
        assert!(db.tool(&json!({"action": "block", "app": "YouTube", "until": now.timestamp() + 60})).unwrap().contains("YouTube is blocked until"));
        assert!(db.tool(&json!({"action": "blocks"})).unwrap().contains("Blocked, Sir: YouTube until"));
        assert!(db.tool(&json!({"action": "unblock", "app": "you tube"})).unwrap().contains("free again"));
        assert!(db.tool(&json!({"action": "blocks"})).unwrap().contains("Nothing is blocked"));
        assert!(db.tool(&json!({"action": "block", "app": "YouTube", "until": 5})).is_err(), "that moment is past");
    }

    #[test]
    fn a_limit_is_counted_per_day_and_said_once() {
        let _kit = crate::kit::test_lock();
        let t = Tracker::in_memory();
        assert!(t.tool(&json!({"action": "limit", "app": "Fortnite", "secs": 3600})).unwrap().contains("I'll tell you after an hour of Fortnite a day"));
        t.tool(&json!({"action": "limit", "app": "YouTube", "secs": 1800})).unwrap();
        let day = today();
        // A program by its process, a site by its window's title; the rest is not counted.
        let samples = |process: &str, title: &str, n: u64| (0..n).flat_map(|_| count_limits(&day, process, title)).collect::<Vec<_>>();
        assert!(samples("FortniteClient-Win64-Shipping.exe", "Fortnite", 3600 / SAMPLE_SECS - 1).is_empty());
        assert!(samples("chrome.exe", "Mail - Google Chrome", 200).is_empty());
        assert_eq!(samples("FortniteClient-Win64-Shipping.exe", "Fortnite", 1), ["Sir, that is an hour of Fortnite today: the limit you set."]);
        assert!(samples("FortniteClient-Win64-Shipping.exe", "Fortnite", 40).is_empty(), "said once a day");
        assert_eq!(samples("chrome.exe", "Lofi beats - YouTube - Google Chrome", 1800 / SAMPLE_SECS).len(), 1);
        // A new day starts the count over.
        assert!(count_limits("2099-01-01", "FortniteClient-Win64-Shipping.exe", "").is_empty());
        let listed = t.tool(&json!({"action": "limits"})).unwrap();
        assert!(listed.contains("Fortnite  1 h 00 min a day") && listed.contains("2 limits, Sir: "), "{listed}");
        assert!(t.tool(&json!({"action": "unlimit", "app": "fortnite"})).unwrap().contains("The fortnite limit is gone"));
        assert!(t.tool(&json!({"action": "unlimit", "app": "Fortnite"})).is_err(), "it is gone");
        assert!(t.tool(&json!({"action": "limit", "app": "Steam", "secs": 5})).is_err(), "a limit is a minute at least");
    }

    #[test]
    fn days_that_are_over_are_told_as_well() {
        let tracker = Tracker::in_memory();
        let day = |back: i64| (chrono::Local::now() - chrono::Duration::hours(5)).date_naive() - chrono::Duration::days(back);
        tracker.save(&day(1).to_string(), &HashMap::from([("Firefox".to_string(), 7200), ("Discord".to_string(), 1800)]));
        tracker.save(&day(2).to_string(), &HashMap::from([("Discord".to_string(), 9000)]));
        assert_eq!(tracker.between(day(2), day(1)), (vec![("Discord".to_string(), 10_800), ("Firefox".to_string(), 7200)], 2));
        let told = |args: Value| tracker.tool(&args).unwrap_or_else(|e| e);
        assert!(told(json!({"action": "past", "when": "yesterday"})).ends_with("at the screen yesterday, Sir, most of it in Firefox: 2 hours."), "{}", told(json!({"action": "past", "when": "yesterday"})));
        assert!(told(json!({"action": "past", "when": "yesterday", "app": "discord"})).ends_with("30 minutes yesterday, Sir."), "{}", told(json!({"action": "past", "when": "yesterday", "app": "discord"})));
        assert!(told(json!({"action": "past", "when": "yesterday", "most": true})).contains("Firefox, Sir: 2 hours yesterday. Discord comes second"));
        assert!(told(json!({"action": "past", "when": "yesterday evening"})).contains("by the day"));
        assert!(told(json!({"action": "past", "when": "today"})).contains("nothing on record"));
    }

    #[test]
    fn spans_read_naturally() {
        assert_eq!((span(40), span(720), span(3900)), ("under a minute".to_string(), "12 min".to_string(), "1 h 05 min".to_string()));
        assert_eq!((spoken_span(30), spoken_span(60), spoken_span(3600), spoken_span(7500)), ("less than a minute".to_string(), "one minute".to_string(), "an hour".to_string(), "2 hours and 5 minutes".to_string()));
    }
}
