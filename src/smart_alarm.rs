//! The Smart Alarm: "wake me at 6:30 with JaysRock." Ninety minutes before the alarm JAI checks
//! WebUntis: when the first lessons are cancelled he lets Sir sleep until the first real lesson
//! needs him (the same commute buffer). At wake time the playlist starts quietly and fades in, then
//! the music dips and JAI reads the morning briefing.

use crate::features::{spoken, str_arg};
use crate::stark::StarkEvent;
use crate::tools::ToolContext;
use crate::webuntis_client::{Lesson, LessonStatus};
use chrono::{Datelike, Duration as ChronoDuration, Local, NaiveDate, NaiveDateTime, NaiveTime, Timelike};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tracing::{info, warn};

/// How long before the alarm WebUntis is checked.
const DAWN_CHECK_MIN: i64 = 90;
/// The latest a fully free morning is slept in.
const LATEST_WAKE: (u32, u32) = (10, 0);

#[derive(Debug, Clone, PartialEq)]
pub struct Alarm {
    pub id: i64,
    pub wake: NaiveTime,
    pub repeat: String,
    pub adjust: bool,
    pub playlist: Option<String>,
    pub date: NaiveDate,
    pub shifted: Option<NaiveTime>,
    pub reason: String,
    pub fired: Option<NaiveDate>,
    /// What it is for ("call mum"): an alarm with one is no wake-up.
    pub label: String,
}

/// An alarm is ringing: "stop", "I'm up" or "snooze" end it (`hush`).
static RINGING: AtomicBool = AtomicBool::new(false);
/// The one that rang last was stopped or put off by Sir, not only over.
static STOPPED: AtomicBool = AtomicBool::new(false);
/// The ringing one was snoozed: it says nothing now, it rings again soon.
static SNOOZED: AtomicBool = AtomicBool::new(false);
/// What the one that rang last is for, and its music: a snoozed one keeps them.
static RANG: Mutex<(String, Option<String>)> = Mutex::new((String::new(), None));
/// How long an alarm rings when nobody stops it.
const RINGS_FOR: Duration = Duration::from_secs(150);
/// The days on which one that repeats does not ring, in the kit's store: "<id> <date>".
const SKIPPED: &str = "alarm_skipped";

/// The alarm his last order set or moved, by its number, and the days left out as they were before it.
static LAST: AtomicI64 = AtomicI64::new(0);
static BEFORE: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// "Snooze": how long until it rings again.
const SNOOZE_MIN: i64 = 9;

/// Whether an alarm is ringing now.
pub fn ringing() -> bool {
    RINGING.load(Ordering::Acquire)
}

/// Stops the alarm that rings; whether one did.
pub fn hush() -> bool {
    let rang = RINGING.swap(false, Ordering::AcqRel);
    if rang {
        STOPPED.store(true, Ordering::Release);
    }
    rang
}

/// Whether Sir has stopped the one that rang last, or put it off.
pub fn was_stopped() -> bool {
    STOPPED.load(Ordering::Acquire)
}

/// The minute `minutes` from now ("in 20 minutes", a snooze), rounded up: never today's minute
/// that `next_date` would take for tomorrow's.
fn minutes_from_now(minutes: f64) -> NaiveTime {
    let at = (Local::now() + ChronoDuration::seconds((minutes * 60.0) as i64)).time();
    let whole = NaiveTime::from_hms_opt(at.hour(), at.minute(), 0).unwrap_or(at);
    if at == whole { whole } else { whole + ChronoDuration::minutes(1) }
}

/// A wake-up: before eleven, for nothing in particular (the greeting and the morning briefing).
fn wakes_him(a: &Alarm) -> bool {
    a.label.is_empty() && a.effective().time() < NaiveTime::from_hms_opt(11, 0, 0).unwrap_or_default()
}

impl Alarm {
    pub fn effective(&self) -> NaiveDateTime {
        self.date.and_time(self.shifted.unwrap_or(self.wake))
    }
}

#[derive(Clone)]
pub struct AlarmClock {
    conn: Arc<Mutex<Connection>>,
}

/// The next day the alarm applies to (today when the time is still ahead): one of the days
/// `repeat` names ("weekdays", "every Saturday"), any day where it names none ("once").
pub fn next_date(wake: NaiveTime, repeat: &str, now: NaiveDateTime) -> NaiveDate {
    let mut d = now.date();
    if d.and_time(wake) <= now + ChronoDuration::seconds(30) {
        d += ChronoDuration::days(1);
    }
    let days = crate::reminders::days_mask(repeat).unwrap_or(127);
    while days >> d.weekday().num_days_from_monday() & 1 == 0 {
        d += ChronoDuration::days(1);
    }
    d
}

/// The first day of an alarm set `now` for `day` ("tomorrow", "saturday", "2026-12-26"; empty:
/// the next time the clock shows it).
fn first_date(wake: NaiveTime, day: &str, repeat: &str, now: NaiveDateTime) -> NaiveDate {
    // (From the last minute before that day; for today, from now.)
    let from = crate::pim::day_meant(day, now).filter(|day| *day > now.date()).map_or(now, |day| day.and_time(NaiveTime::MIN) - ChronoDuration::minutes(1));
    next_date(wake, if repeat == "once" { day } else { repeat }, from)
}

/// The shifted wake time when the morning's first lessons are cancelled (None = keep it).
/// The commute buffer — planned first lesson minus the alarm — stays the same.
pub fn shifted_wake(wake: NaiveTime, lessons: &[Lesson]) -> Option<(NaiveTime, String)> {
    let mut day: Vec<&Lesson> = lessons.iter().collect();
    if day.is_empty() {
        return None;
    }
    day.sort_by_key(|l| l.start);
    let planned = day[0].start;
    let real: Vec<&&Lesson> = day.iter().filter(|l| l.status != LessonStatus::Cancelled).collect();
    let latest = NaiveTime::from_hms_opt(LATEST_WAKE.0, LATEST_WAKE.1, 0)?;
    match real.first() {
        None => {
            let to = latest.max(wake);
            (to > wake).then(|| (to, "every lesson is cancelled".to_string()))
        }
        Some(first) if first.start > planned => {
            let buffer = planned.signed_duration_since(wake);
            let to = (first.start - buffer).min(latest.max(wake));
            let dropped: Vec<String> = day.iter().take_while(|l| l.start < first.start).map(|l| l.display_subject()).collect();
            (to > wake).then(|| (to, format!("{} cancelled; first real lesson {} at {}", dropped.join(", "), first.display_subject(), first.start.format("%H:%M"))))
        }
        _ => None,
    }
}

/// ", in 6 hours and 15 minutes", where that is within a day.
fn ahead(rings: NaiveDateTime, now: NaiveDateTime) -> String {
    let minutes = ((rings - now).num_seconds() + 30) / 60;
    if (1..1440).contains(&minutes) { format!(", in {}", crate::reminders::spoken_duration(minutes * 60)) } else { String::new() }
}

/// "today", "tomorrow", "on Friday", "on 3 January".
fn day_word(date: NaiveDate, today: NaiveDate) -> String {
    match (date - today).num_days() {
        0 => "today".into(),
        1 if crate::pim::is_tomorrow(date, crate::pim::clock_on(today)) => "tomorrow".into(),
        1..=6 => date.format("on %A").to_string(),
        _ => date.format("on %-d %B").to_string(),
    }
}

fn parse_time(raw: &str) -> Option<NaiveTime> {
    let r = raw.trim().to_lowercase().replace('.', ":");
    let pm = r.contains("pm");
    let digits: String = r.chars().filter(|c| c.is_ascii_digit() || *c == ':').collect();
    let (h, m) = match digits.split_once(':') {
        Some((h, m)) => (h.parse::<u32>().ok()?, m.parse::<u32>().ok()?),
        None if digits.len() >= 3 => (digits[..digits.len() - 2].parse().ok()?, digits[digits.len() - 2..].parse().ok()?),
        None => (digits.parse().ok()?, 0),
    };
    NaiveTime::from_hms_opt(if pm && h < 12 { h + 12 } else { h }, m, 0)
}

impl AlarmClock {
    pub fn open(path: &Path) -> Result<Self, String> {
        let conn = Connection::open(path).map_err(|e| e.to_string())?;
        conn.busy_timeout(Duration::from_secs(3)).map_err(|e| e.to_string())?;
        Self::init(conn)
    }

    pub fn in_memory() -> Self {
        Self::init(Connection::open_in_memory().expect("in-memory SQLite")).expect("alarm schema")
    }

    fn init(conn: Connection) -> Result<Self, String> {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS smart_alarms (id INTEGER PRIMARY KEY, wake TEXT NOT NULL, repeat TEXT NOT NULL DEFAULT 'once', adjust INTEGER NOT NULL DEFAULT 1, playlist TEXT, active INTEGER NOT NULL DEFAULT 1, date TEXT NOT NULL, shifted TEXT, reason TEXT NOT NULL DEFAULT '', fired TEXT);",
        )
        .map_err(|e| e.to_string())?;
        // (Older tables have no label yet; the error of one that has is the answer.)
        let _ = conn.execute("ALTER TABLE smart_alarms ADD COLUMN label TEXT NOT NULL DEFAULT ''", []);
        Ok(Self { conn: Arc::new(Mutex::new(conn)) })
    }

    fn db(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn list(&self) -> Vec<Alarm> {
        let db = self.db();
        let Ok(mut st) = db.prepare("SELECT id, wake, repeat, adjust, playlist, date, shifted, reason, fired, label FROM smart_alarms WHERE active = 1 ORDER BY date, wake") else { return Vec::new() };
        let time = |s: String| NaiveTime::parse_from_str(&s, "%H:%M").ok();
        let date = |s: String| NaiveDate::parse_from_str(&s, "%Y-%m-%d").ok();
        st.query_map([], |r| {
            Ok((
                (r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, bool>(3)?, r.get::<_, Option<String>>(4)?),
                (r.get::<_, String>(5)?, r.get::<_, Option<String>>(6)?, r.get::<_, String>(7)?, r.get::<_, Option<String>>(8)?, r.get::<_, String>(9)?),
            ))
        })
        .map(|rows| {
            rows.flatten()
                .filter_map(|((id, wake, repeat, adjust, playlist), (d, shifted, reason, fired, label))| {
                    Some(Alarm { id, wake: time(wake)?, repeat, adjust, playlist, date: date(d)?, shifted: shifted.and_then(time), reason, fired: fired.and_then(date), label })
                })
                .collect()
        })
        .unwrap_or_default()
    }

    pub fn describe(&self) -> Option<String> {
        let a = self.list().into_iter().next()?;
        Some(format!(
            "Smart alarm: {} {}{}",
            a.date.format("%a %d.%m."),
            a.shifted.unwrap_or(a.wake).format("%H:%M"),
            if a.shifted.is_some_and(|s| s != a.wake) { format!(" (moved from {}: {})", a.wake.format("%H:%M"), a.reason) } else { String::new() }
        ))
    }

    fn add(&self, wake: NaiveTime, day: &str, repeat: &str, adjust: bool, playlist: Option<&str>, label: &str) -> Result<Alarm, String> {
        let date = first_date(wake, day, repeat, Local::now().naive_local());
        let db = self.db();
        db.execute(
            "INSERT INTO smart_alarms (wake, repeat, adjust, playlist, date, label) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![wake.format("%H:%M").to_string(), repeat, adjust, playlist, date.format("%Y-%m-%d").to_string(), label],
        )
        .map_err(|e| e.to_string())?;
        LAST.store(db.last_insert_rowid(), Ordering::Release);
        Ok(Alarm { id: db.last_insert_rowid(), wake, repeat: repeat.into(), adjust, playlist: playlist.map(String::from), date, shifted: None, reason: String::new(), fired: None, label: label.into() })
    }

    fn cancel_all(&self) -> usize {
        self.db().execute("UPDATE smart_alarms SET active = 0 WHERE active = 1", []).unwrap_or(0)
    }

    /// "Cancel the 7 pm alarm": only the alarms set for that time.
    fn cancel_at(&self, wake: NaiveTime) -> usize {
        self.db().execute("UPDATE smart_alarms SET active = 0 WHERE active = 1 AND wake = ?1", params![wake.format("%H:%M").to_string()]).unwrap_or(0)
    }

    /// The alarm his last order set or moved, while it is set.
    fn last(&self) -> Option<Alarm> {
        let id = LAST.load(Ordering::Acquire);
        self.list().into_iter().find(|a| a.id == id)
    }

    /// Keeps the alarms as they stand, for "undo that".
    fn keep(&self) {
        *BEFORE.lock().unwrap_or_else(|e| e.into_inner()) = crate::kit::list(SKIPPED).into_iter().map(|(key, ..)| key).collect();
        if let Err(e) = self.db().execute_batch("DROP TABLE IF EXISTS temp.alarms_before; CREATE TEMP TABLE alarms_before AS SELECT * FROM main.smart_alarms;") {
            warn!("[ALARM] {e}");
        }
    }

    /// "My next alarm", "the last one I set": that one, not all.
    fn the_one(&self, which: &str) -> Option<Alarm> {
        match which {
            "next" => self.list().into_iter().next(),
            "last" => self.list().into_iter().max_by_key(|a| a.id),
            _ => None,
        }
    }

    /// The alarms as they stood before his last order about them.
    fn bring_back(&self) -> Result<(), String> {
        let db = self.db();
        let all = || -> rusqlite::Result<()> {
            let change = db.unchecked_transaction()?;
            change.execute_batch("DELETE FROM main.smart_alarms; INSERT INTO main.smart_alarms SELECT * FROM temp.alarms_before; DROP TABLE temp.alarms_before;")?;
            change.commit()
        };
        all().map_err(|_| "There is no earlier alarm to bring back.".to_string())?;
        crate::kit::clear(SKIPPED);
        for key in BEFORE.lock().unwrap_or_else(|e| e.into_inner()).drain(..) {
            crate::kit::put(SKIPPED, &key, &json!(true))?;
        }
        Ok(())
    }

    /// "Cancel my alarm for tomorrow": the ones of that day (at `at`, if he said a time). One that
    /// repeats rings again the next time.
    fn skip(&self, date: NaiveDate, at: Option<NaiveTime>) -> Vec<Alarm> {
        let skipped = self.on(date, at);
        for a in &skipped {
            if a.date == date {
                self.advance(a);
            } else if let Err(e) = crate::kit::put(SKIPPED, &format!("{} {date}", a.id), &json!(true)) {
                warn!("[ALARM] {e}");
            }
        }
        skipped
    }

    /// The alarms that ring on `date` (at `at`, if he said a time).
    /// The day he names for an alarm that is set. (At one at night "tomorrow" is this morning, unless none rings then.)
    fn day_of(&self, day: &str, now: NaiveDateTime) -> Option<NaiveDate> {
        let date = crate::pim::day_meant(day, now)?;
        let next = date + ChronoDuration::days(1);
        let by_night = now.hour() < 5 && date == now.date() && ["tomorrow", "morgen"].iter().any(|word| day.to_lowercase().contains(word));
        Some(if by_night && self.on(date, None).is_empty() && !self.on(next, None).is_empty() { next } else { date })
    }

    fn on(&self, date: NaiveDate, at: Option<NaiveTime>) -> Vec<Alarm> {
        let day = date.weekday().num_days_from_monday();
        let mine = |a: &Alarm| at.is_none_or(|at| a.wake == at) && (a.date == date || a.repeat != "once" && a.date < date && crate::reminders::days_mask(&a.repeat).unwrap_or(127) >> day & 1 == 1);
        self.list().into_iter().filter(mine).collect()
    }

    /// "Move my alarm to 8": the next one (the one at `from`, if he said it), to its next day.
    /// "Move tomorrow's alarm to 8": the first of that day, that day alone. "Make it Friday" right
    /// after: `last`, the one he has just set, on another day.
    fn change(&self, from: Option<NaiveTime>, on: Option<NaiveDate>, to: NaiveTime, last: Option<Alarm>, to_day: Option<NaiveDate>) -> Option<Alarm> {
        if let Some(date) = on {
            let a = self.on(date, from).into_iter().min_by_key(|a| a.wake)?;
            self.skip(date, Some(a.wake));
            let new = self.add(to, &date.to_string(), "once", false, a.playlist.as_deref(), &a.label).ok()?;
            return Some(Alarm { date: new.date, ..a });
        }
        let a = last.or_else(|| self.list().into_iter().find(|a| from.is_none_or(|from| a.wake == from)))?;
        let now = Local::now().naive_local();
        // (One that repeats rings on that day of the week from now on.)
        let repeat = to_day.filter(|_| a.repeat != "once").map_or(a.repeat.clone(), |day| crate::reminders::repeat_label(1 << day.weekday().num_days_from_monday()));
        let date = to_day.unwrap_or(if a.repeat == "once" && a.date > now.date() { a.date } else { next_date(to, &repeat, now) });
        self.db()
            .execute(
                "UPDATE smart_alarms SET wake = ?1, date = ?2, repeat = ?3, shifted = NULL, reason = '' WHERE id = ?4",
                params![to.format("%H:%M").to_string(), date.format("%Y-%m-%d").to_string(), repeat, a.id],
            )
            .ok()?;
        LAST.store(a.id, Ordering::Release);
        Some(Alarm { date, repeat, ..a })
    }

    fn set_shift(&self, id: i64, to: NaiveTime, reason: &str) {
        let _ = self.db().execute("UPDATE smart_alarms SET shifted = ?1, reason = ?2 WHERE id = ?3", params![to.format("%H:%M").to_string(), reason, id]);
    }

    /// After ringing (or a missed alarm): the next occurrence, or off for a one-off.
    fn advance(&self, a: &Alarm) {
        let db = self.db();
        if a.repeat == "once" {
            let _ = db.execute("UPDATE smart_alarms SET active = 0, fired = ?1 WHERE id = ?2", params![a.date.format("%Y-%m-%d").to_string(), a.id]);
        } else {
            let after = a.date.and_time(a.wake) + ChronoDuration::minutes(1);
            let next = next_date(a.wake, &a.repeat, after.max(Local::now().naive_local()));
            let _ = db.execute(
                "UPDATE smart_alarms SET date = ?1, shifted = NULL, reason = '', fired = ?2 WHERE id = ?3",
                params![next.format("%Y-%m-%d").to_string(), a.date.format("%Y-%m-%d").to_string(), a.id],
            );
        }
    }

    pub fn start(&self, tools: ToolContext) {
        // (A scripted session reads Sir's alarms but never rings them: his music, his volume.)
        if crate::platform::in_test_session() {
            return;
        }
        let me = self.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(20));
            loop {
                tick.tick().await;
                let now = Local::now().naive_local();
                for a in me.list() {
                    let planned = a.date.and_time(a.wake);
                    // (He wants none on this day.)
                    if now >= planned - ChronoDuration::minutes(DAWN_CHECK_MIN) && crate::kit::remove(SKIPPED, &format!("{} {}", a.id, a.date)) {
                        info!("[ALARM] Not ringing on {}: cancelled for that day", a.date);
                        me.advance(&a);
                        continue;
                    }
                    // Dawn check: are the first lessons cancelled?
                    if a.adjust && a.shifted.is_none() && now >= planned - ChronoDuration::minutes(DAWN_CHECK_MIN) && now < planned {
                        // No school at all that day (holidays, every lesson cancelled): a repeating
                        // school alarm keeps quiet. (One set for that very day still rings.)
                        let free = if a.repeat == "once" { None } else { tools.pim.no_school(a.date).await };
                        if let Some(why) = free {
                            info!("[ALARM] Not ringing on {}: {why}", a.date);
                            me.advance(&a);
                            let _ = tools.stark.events.send(StarkEvent::Notice(format!("School alarm off today: {why}")));
                            continue;
                        }
                        match tools.pim.lessons(a.date, a.date).await {
                            Ok(lessons) => match shifted_wake(a.wake, &lessons) {
                                Some((to, reason)) => {
                                    info!("[ALARM] Moved to {to} ({reason})");
                                    me.set_shift(a.id, to, &reason);
                                    tools.stark.pulse(&["alarm", "webuntis"], false);
                                    let _ = tools.stark.events.send(StarkEvent::Notice(format!("Alarm moved to {}: {reason}", to.format("%H:%M"))));
                                }
                                None => me.set_shift(a.id, a.wake, "timetable unchanged"),
                            },
                            Err(e) => {
                                warn!("[ALARM] WebUntis check failed: {e}");
                                me.set_shift(a.id, a.wake, "WebUntis unreachable");
                            }
                        }
                        continue;
                    }
                    let due = a.effective();
                    if now >= due {
                        if now - due < ChronoDuration::minutes(30) {
                            me.advance(&a);
                            ring(tools.clone(), a.clone()).await;
                        } else {
                            info!("[ALARM] Missed the {} alarm (JAI was not running)", due.format("%d.%m. %H:%M"));
                            me.advance(&a);
                        }
                    }
                }
            }
        });
    }

    /// `set_smart_morning_alarm`.
    pub fn tool(&self, tools: &ToolContext, args: &Value) -> Result<String, String> {
        let action = str_arg(args, &["action"]).unwrap_or(if str_arg(args, &["wake_time", "time"]).is_some() || args.get("in_minutes").is_some() { "set" } else { "list" }).to_lowercase();
        // ("Make it eight", "cancel it" right after one was set: that one, whatever else rings at its hour.)
        let last = crate::tools::bool_arg(args, "last").unwrap_or(false).then(|| self.last()).flatten();
        if !matches!(action.as_str(), "list" | "stop" | "snooze" | "bring_back") {
            self.keep();
        }
        match action.as_str() {
            "bring_back" => self.bring_back().map(|_| "The alarms are as they were.".to_string()),
            // (While one rings, "turn the alarm off" is that one, today: the rest stay set.)
            "cancel" | "delete" | "off" | "remove" | "stop" if hush() => Ok(spoken("Stopped the ringing alarm.", "Alarm off, Sir.")),
            "stop" => Ok(spoken("No alarm was ringing.", "No alarm is ringing, Sir.")),
            "cancel" | "delete" | "off" | "remove" => {
                let at = str_arg(args, &["wake_time", "time"]).and_then(parse_time);
                let today = Local::now().date_naive();
                let one = str_arg(args, &["which"]).and_then(|which| self.the_one(which));
                let day = || str_arg(args, &["day", "date"]).and_then(|day| self.day_of(day, Local::now().naive_local()));
                if let Some((date, at)) = one.map(|a| (a.date, Some(a.wake))).or_else(|| Some((day()?, at))) {
                    let skipped = self.skip(date, at);
                    let day = day_word(date, today);
                    let Some(first) = skipped.first() else { return Ok(spoken(format!("No alarm is set {day}."), format!("There is no alarm set {day}, Sir."))) };
                    let again = if skipped.iter().any(|a| a.repeat != "once") { " After that it rings as before." } else { "" };
                    return Ok(spoken(format!("Cancelled {} alarm(s) {day}.{again}", skipped.len()), format!("The {} alarm is off {day}, Sir.{again}", first.wake.format("%H:%M"))));
                }
                let n = match (&last, at) {
                    (Some(a), _) => self.db().execute("UPDATE smart_alarms SET active = 0 WHERE id = ?1", params![a.id]).unwrap_or(0),
                    (None, Some(at)) => self.cancel_at(at),
                    (None, None) => self.cancel_all(),
                };
                let which = at.map_or_else(|| "Alarm cancelled".to_string(), |at| format!("The {} alarm is cancelled", at.format("%H:%M")));
                Ok(spoken(format!("Cancelled {n} alarm(s)."), if n == 0 { "There was no such alarm set, Sir.".to_string() } else { format!("{which}, Sir.") }))
            }
            "move" | "change" => {
                let from = str_arg(args, &["from"]).and_then(parse_time);
                let today = Local::now().date_naive();
                // (`once`: "let me sleep ten more minutes" is no new time for every day.)
                let next = || self.list().into_iter().next().filter(|a| args["once"] == true && a.repeat != "once").map(|a| a.date);
                let on = str_arg(args, &["day", "date"]).and_then(|day| self.day_of(day, Local::now().naive_local())).or_else(next);
                let mut to_day = str_arg(args, &["to_day"]).and_then(|day| crate::pim::day_meant(day, Local::now().naive_local()));
                let to = match (str_arg(args, &["wake_time", "time"]).and_then(parse_time), args["by_minutes"].as_i64()) {
                    (Some(to), _) => to,
                    // (So much later than the next one, or than that day's first.)
                    (None, Some(by)) => {
                        let meant = on.map_or_else(|| self.list().into_iter().next(), |date| self.on(date, from).into_iter().min_by_key(|a| a.wake));
                        let Some(a) = meant else { return Ok(spoken("There is no such alarm.", "There is no such alarm set, Sir.")) };
                        // (Over midnight it is another day's.)
                        let rings = a.date.and_time(a.wake) + ChronoDuration::minutes(by);
                        to_day = to_day.or(Some(rings.date()).filter(|day| on.is_none() && a.repeat == "once" && *day != a.date));
                        rings.time()
                    }
                    _ => return Err("I didn't catch the time, Sir.".into()),
                };
                if to_day.is_some_and(|day| day.and_time(to) <= Local::now().naive_local()) {
                    return Ok(spoken("That time is over.", "That time is already over, Sir."));
                }
                let Some(a) = self.change(from, on, to, last, to_day) else { return Ok(spoken("There is no such alarm.", "There is no such alarm set, Sir.")) };
                let day = day_word(a.date, today);
                let again = if on.is_some() && a.repeat != "once" { format!(" After that at {} as before.", a.wake.format("%H:%M")) } else { String::new() };
                Ok(spoken(
                    format!("Alarm moved from {} to {} ({}).{again}", a.wake.format("%H:%M"), to.format("%H:%M"), a.date.format("%d.%m.")),
                    format!("The alarm rings at {} {day}, Sir.{again}", to.format("%H:%M")),
                ))
            }
            "snooze" => {
                let rang = hush();
                SNOOZED.store(rang, Ordering::Release);
                let (label, playlist) = if rang { RANG.lock().unwrap_or_else(|e| e.into_inner()).clone() } else { Default::default() };
                let minutes = args["minutes"].as_i64().unwrap_or(SNOOZE_MIN);
                let wake = minutes_from_now(minutes as f64);
                self.add(wake, "", "once", false, playlist.as_deref(), &label)?;
                Ok(spoken(format!("Snoozed until {}.", wake.format("%H:%M")), format!("{minutes} more minute{}, Sir.", if minutes == 1 { "" } else { "s" })))
            }
            "set" | "add" | "create" => {
                // "In 20 minutes": from now, to the minute.
                let wake = match args.get("in_minutes").and_then(Value::as_f64).filter(|m| *m >= 1.0) {
                    Some(minutes) => minutes_from_now(minutes),
                    None => parse_time(str_arg(args, &["wake_time", "time"]).ok_or("For what time, Sir?")?).ok_or("I didn't catch the time, Sir.")?,
                };
                let label = str_arg(args, &["label", "reason", "for"]).unwrap_or("").trim();
                let said = str_arg(args, &["repeat"]).unwrap_or("once").to_lowercase();
                let days = crate::reminders::days_mask(&said).or((said.contains("week") || said.contains("school")).then_some(31));
                let repeat = match days {
                    Some(127) => "daily".to_string(),
                    Some(31) => "weekdays".to_string(),
                    Some(days) => crate::reminders::repeat_label(days),
                    None => "once".to_string(),
                };
                // (Only a wake-up waits for the timetable: an alarm at 7 pm or for something is
                // kept, and so is one for the weekend too.)
                let morning = label.is_empty() && wake < NaiveTime::from_hms_opt(11, 0, 0).unwrap_or_default() && args.get("in_minutes").is_none() && days.is_none_or(|days| days & 96 == 0);
                let adjust = crate::tools::bool_arg(args, "adjust_for_cancelled_classes").unwrap_or(true) && morning;
                let playlist = str_arg(args, &["playlist_name", "playlist"]);
                // ("With a call": no music of that name, his phone rings too.)
                let called = if playlist.is_some_and(crate::telephone::means_a_call) { crate::telephone::alarms_too(tools) } else { "" };
                let playlist = playlist.filter(|_| called.is_empty());
                let a = self.add(wake, &str_arg(args, &["day", "date"]).unwrap_or("").to_lowercase(), &repeat, adjust, playlist, label)?;
                let now = Local::now().naive_local();
                let when = day_word(a.date, now.date());
                // (After midnight he hears how long he can sleep: "today" and "tomorrow" are easily mixed up then.)
                let sleeps = if now.hour() < 5 { ahead(a.date.and_time(wake), now) } else { String::new() };
                tools.stark.pulse(&["brain", "alarm", "webuntis"], false);
                Ok(spoken(
                    format!(
                        "Alarm: {when} ({}) at {}{}{}{}{}",
                        a.date.format("%d.%m."),
                        wake.format("%H:%M"),
                        if repeat == "once" { String::new() } else { format!(", {repeat}") },
                        if label.is_empty() { String::new() } else { format!(", for \"{label}\"") },
                        playlist.map(|p| format!(", fading in \"{p}\"")).unwrap_or_default(),
                        if adjust { format!(", WebUntis checked {DAWN_CHECK_MIN} min before — cancelled first lessons move it later") } else { String::new() }
                    ),
                    format!(
                        "Alarm set for {} {}, Sir{}{}{}.{called}",
                        wake.format("%H:%M"),
                        days.map_or_else(|| format!("{when}{sleeps}"), crate::reminders::repeat_label),
                        if label.is_empty() { String::new() } else { format!(": {label}") },
                        playlist.map(|p| format!(", with {p}")).unwrap_or_default(),
                        if adjust { ". If your first lessons are cancelled, I'll let you sleep in" } else { "" }
                    ),
                ))
            }
            _ => {
                let all = self.list();
                if all.is_empty() {
                    return Ok(spoken("No alarms are set.", "No alarm is set, Sir."));
                }
                let lines: Vec<String> = all
                    .iter()
                    .map(|a| {
                        let label = if a.label.is_empty() { String::new() } else { format!(" \"{}\"", a.label) };
                        format!("{} {}{label} ({}{}){}", a.date.format("%a %d.%m."), a.shifted.unwrap_or(a.wake).format("%H:%M"), a.repeat, a.playlist.as_ref().map(|p| format!(", {p}")).unwrap_or_default(), if a.reason.is_empty() { String::new() } else { format!(" — {}", a.reason) })
                    })
                    .collect();
                let first = &all[0];
                let rings = first.shifted.unwrap_or(first.wake);
                Ok(spoken(lines.join("\n"), format!("Your next alarm is {} at {}, Sir{}.", first.date.format("%A"), rings.format("%H:%M"), ahead(first.date.and_time(rings), Local::now().naive_local()))))
            }
        }
    }
}

/// The system volume, set quietly (no volume bar, nothing for "more" to go on from): Core
/// Audio, on Linux wpctl / pactl.
async fn quiet_volume(level: f32) {
    #[cfg(windows)]
    let _ = crate::win32::set_volume(level);
    #[cfg(not(windows))]
    let _ = crate::media::execute(crate::media::MediaAction::SetVolume((level * 100.0).round() as u8)).await;
}

/// Waits so many seconds while it rings; whether it still does.
async fn rings_on(secs: u64) -> bool {
    for _ in 0..secs * 4 {
        if !ringing() {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    ringing()
}

/// The alarm tone again and again, until he stops it (`hush`) or it has rung `RINGS_FOR`;
/// whether he snoozed it.
async fn sound_until_stopped() -> bool {
    SNOOZED.store(false, Ordering::Release);
    RINGING.store(true, Ordering::Release);
    let started = std::time::Instant::now();
    while ringing() && started.elapsed() < RINGS_FOR {
        crate::tts::play_earcon(crate::jai_voice_dsp::Earcon::Alarm);
        // (The ear is shut while the tone plays: the gap is room for his "stop".)
        tokio::time::sleep(Duration::from_millis(2000)).await;
    }
    RINGING.store(false, Ordering::Release);
    SNOOZED.swap(false, Ordering::AcqRel)
}

/// An alarm for something ("call mum", or at 7 pm): the tone until he stops it, then what it is
/// for. A wake-up: music fading in (or the tone), then the greeting and the morning briefing.
async fn ring(tools: ToolContext, a: Alarm) {
    *RANG.lock().unwrap_or_else(|e| e.into_inner()) = (a.label.clone(), a.playlist.clone());
    STOPPED.store(false, Ordering::Release);
    crate::telephone::alarm(&a.label, wakes_him(&a));
    // "Mute" before bed silenced every output: an alarm is heard all the same.
    if crate::audio_mixer::is_muted().await {
        let _ = crate::audio_mixer::set_master_mute(false).await;
    }
    if !wakes_him(&a) {
        info!("[ALARM] Ringing ({}: {})", a.effective().format("%H:%M"), a.label);
        tools.stark.pulse(&["alarm", "voice"], false);
        let _ = tools.stark.events.send(StarkEvent::Notice(format!("Alarm {}{}", a.effective().format("%H:%M"), if a.label.is_empty() { String::new() } else { format!(": {}", a.label) })));
        if sound_until_stopped().await {
            return;
        }
        let at = a.effective().format("%H:%M");
        let line = if a.label.is_empty() { format!("It's {at}, Sir. That was your alarm.") } else { format!("It's {at}, Sir: {}.", a.label) };
        let _ = tools.stark.events.send(StarkEvent::Alert(line));
        return;
    }
    wake_up(tools, a).await;
}

/// Music fading in (or the alarm tone), then the greeting and the morning briefing.
async fn wake_up(tools: ToolContext, a: Alarm) {
    let settings = tools.config.read(|c| c.features.clone());
    info!("[ALARM] Ringing ({})", a.effective().format("%H:%M"));
    tools.stark.pulse(&["alarm", "music", "voice"], false);
    let target = (settings.alarm_volume.clamp(5, 100) as f32) / 100.0;
    let mut music = false;
    if let Some(p) = &a.playlist {
        quiet_volume(0.05).await;
        // ("Wake me with some music": any of his.)
        let order = if p == "music" { json!({ "action": "pick_music" }) } else { json!({ "action": "play", "playlist_name": p }) };
        let out = Box::pin(tools.execute("control_music", &order)).await;
        music = out.success;
        if music {
            // (It rings until the briefing has been read: "stop" and "turn off the alarm" mean it.)
            SNOOZED.store(false, Ordering::Release);
            RINGING.store(true, Ordering::Release);
            let steps = (settings.alarm_fade_secs.clamp(10, 900) / 5).max(1);
            for i in 1..=steps {
                if !rings_on(5).await {
                    break;
                }
                quiet_volume(0.05 + (target - 0.05) * i as f32 / steps as f32).await;
            }
            let _ = Box::pin(tools.execute("control_music", &json!({ "action": "pause" }))).await;
        }
        quiet_volume(target).await;
    }
    // (No music: the tone wakes him. Snoozed, the greeting waits for the next ring.)
    let snoozed = if music { SNOOZED.swap(false, Ordering::AcqRel) } else { sound_until_stopped().await };
    if snoozed {
        return;
    }
    let shift = if a.shifted.is_some_and(|s| s != a.wake) { format!(" I let you sleep in a little: {}.", a.reason) } else { String::new() };
    let briefing = crate::briefing::executive(&tools, Some("morning")).await;
    let briefing = briefing.rsplit("\nSpoken: ").next().unwrap_or(&briefing).chars().take(900).collect::<String>();
    // (The briefing greets him and tells the time itself: up to 3.95 he heard both twice.)
    const HELLO: &str = "Good morning, Sir.";
    let line = match briefing.strip_prefix(HELLO) {
        Some(rest) => format!("{HELLO}{shift}{rest}"),
        None => format!("{HELLO} It's {}.{shift} {briefing}", a.effective().format("%H:%M")),
    };
    let _ = tools.stark.events.send(StarkEvent::Alert(line));
    // Back to the music once the briefing has been read, unless he has stopped it.
    if music && rings_on(40).await && RINGING.swap(false, Ordering::AcqRel) {
        let _ = Box::pin(tools.execute("control_music", &json!({ "action": "resume" }))).await;
    }
}

pub fn tool_definition() -> Value {
    json!({"type": "function", "function": {
        "name": "set_smart_morning_alarm",
        "description": "Alarms: ring at wake_time (\"06:30\") or in_minutes from now, with a label for what it is for. A morning wake-up checks WebUntis 90 min before (adjust_for_cancelled_classes, default true) and moves later when the first lessons are cancelled; playlist_name fades in (e.g. JaysRock), then the morning briefing is read. Without music the alarm tone rings until Sir says stop. day (\"tomorrow\", \"saturday\") for one time, repeat for weekdays/daily/every saturday. action list, cancel (wake_time: only that one; while ringing: stops it), snooze.",
        "parameters": {"type": "object", "properties": {
            "wake_time": {"type": "string"},
            "in_minutes": {"type": "number"},
            "label": {"type": "string"},
            "adjust_for_cancelled_classes": {"type": "boolean"},
            "playlist_name": {"type": "string"},
            "day": {"type": "string"},
            "repeat": {"type": "string"},
            "which": {"type": "string", "enum": ["next", "last"]},
            "action": {"type": "string", "enum": ["set", "list", "cancel", "move", "snooze"]}
        }}
    }})
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lesson(h: u32, m: u32, subject: &str, cancelled: bool) -> Lesson {
        Lesson {
            date: NaiveDate::from_ymd_opt(2026, 10, 23).unwrap(),
            start: NaiveTime::from_hms_opt(h, m, 0).unwrap(),
            end: NaiveTime::from_hms_opt(h, m, 0).unwrap() + ChronoDuration::minutes(45),
            subject: subject.into(),
            subject_long: String::new(),
            teachers: vec![],
            rooms: vec![],
            original_rooms: vec![],
            original_teachers: vec![],
            status: if cancelled { LessonStatus::Cancelled } else { LessonStatus::Regular },
            note: String::new(),
        }
    }

    #[test]
    fn cancelled_first_lessons_move_the_alarm() {
        let wake = NaiveTime::from_hms_opt(6, 30, 0).unwrap();
        let day = [lesson(7, 50, "M", true), lesson(8, 40, "D", true), lesson(9, 45, "PH", false)];
        let (to, why) = shifted_wake(wake, &day).unwrap();
        // Same 80-minute buffer before the first real lesson.
        assert_eq!(to, NaiveTime::from_hms_opt(8, 25, 0).unwrap());
        assert!(why.contains("M, D cancelled"), "{why}");
        assert_eq!(shifted_wake(wake, &[lesson(7, 50, "M", false)]), None);
        assert_eq!(shifted_wake(wake, &[lesson(7, 50, "M", true)]).unwrap().0, NaiveTime::from_hms_opt(10, 0, 0).unwrap());
        assert_eq!(parse_time("6:30"), NaiveTime::from_hms_opt(6, 30, 0));
        assert_eq!(parse_time("7 pm"), NaiveTime::from_hms_opt(19, 0, 0));
        assert_eq!(parse_time("0645"), NaiveTime::from_hms_opt(6, 45, 0));
        let friday_night = NaiveDate::from_ymd_opt(2026, 10, 23).unwrap().and_hms_opt(22, 0, 0).unwrap();
        assert_eq!(next_date(wake, "weekdays", friday_night).weekday(), chrono::Weekday::Mon);
        let clock = AlarmClock::in_memory();
        clock.add(wake, "", "once", true, Some("JaysRock"), "").unwrap();
        assert_eq!(clock.list().len(), 1);
        assert_eq!(clock.cancel_all(), 1);
    }

    #[test]
    fn an_alarm_rings_on_the_day_he_named() {
        let at = |h, m| NaiveTime::from_hms_opt(h, m, 0).unwrap();
        // (A Thursday, half past eight.)
        let now = NaiveDate::from_ymd_opt(2026, 10, 22).unwrap().and_time(at(8, 30));
        let first = |wake, day, repeat| first_date(wake, day, repeat, now).day();
        assert_eq!([first(at(7, 0), "", "once"), first(at(9, 0), "", "once")], [23, 22]);
        assert_eq!([first(at(9, 0), "tomorrow", "once"), first(at(7, 0), "saturday", "once"), first(at(7, 0), "samstag", "once")], [23, 24, 24]);
        // (Said at one at night: this morning's, and tomorrow's where that hour is over.)
        let night = NaiveDate::from_ymd_opt(2026, 10, 22).unwrap().and_time(at(1, 0));
        assert_eq!([(at(7, 0), "tomorrow"), (at(0, 30), "tomorrow"), (at(7, 0), "friday"), (at(7, 0), "")].map(|(wake, day)| first_date(wake, day, "once", night).day()), [22, 23, 23, 22]);
        assert_eq!([ahead(night.date().and_time(at(7, 0)), night), ahead(night + ChronoDuration::days(2), night)], [", in 6 hours".to_string(), String::new()]);
        let clock = AlarmClock::in_memory();
        let night = (Local::now().date_naive() + ChronoDuration::days(2)).and_time(at(1, 0));
        assert_eq!(clock.day_of("tomorrow", night), Some(night.date()));
        clock.add(at(7, 0), &(night.date() + ChronoDuration::days(1)).to_string(), "once", false, None, "").unwrap();
        assert_eq!([clock.day_of("tomorrow", night), clock.day_of("today", night)], [Some(night.date() + ChronoDuration::days(1)), Some(night.date())], "none this morning");
        // ("On Thursday at 7", said on a Thursday after seven: in a week. At 9: today.)
        assert_eq!([first(at(7, 0), "thursday", "once"), first(at(9, 0), "thursday", "once"), first(at(7, 0), "2026-10-30", "once")], [29, 22, 30]);
        assert_eq!([first(at(7, 0), "", "every Saturday"), first(at(7, 0), "", "on weekends"), first(at(7, 0), "", "daily")], [24, 24, 23]);
        let saturday = NaiveDate::from_ymd_opt(2026, 10, 24).unwrap().and_time(at(7, 1));
        assert_eq!([next_date(at(7, 0), "every Saturday", saturday).day(), next_date(at(7, 0), "on weekends", saturday).day(), next_date(at(7, 0), "weekdays", saturday).day()], [31, 25, 26]);
    }

    /// "Cancel my alarm for tomorrow" is that day's alone, "move my alarm to 8" the next one.
    #[test]
    fn one_day_is_cancelled_and_an_alarm_is_moved() {
        let _kit = crate::kit::test_lock();
        let clock = AlarmClock::in_memory();
        let at = |h, m| NaiveTime::from_hms_opt(h, m, 0).unwrap();
        let day = |n| Local::now().date_naive() + ChronoDuration::days(n);
        let daily = clock.add(at(0, 1), "", "daily", false, None, "").unwrap();
        let once = clock.add(at(0, 2), &day(3).to_string(), "once", false, None, "call mum").unwrap();
        assert_eq!(once.date, day(3));
        // Its next day: it goes on to the one after. A later one is kept in mind until then.
        assert_eq!(clock.skip(daily.date, None).len(), 1);
        assert_eq!(clock.list()[0].date, daily.date + ChronoDuration::days(1));
        let later = daily.date + ChronoDuration::days(5);
        assert_eq!(clock.skip(later, None).len(), 1);
        assert!(crate::kit::remove(SKIPPED, &format!("{} {later}", daily.id)));
        // One that rings once is gone, and another time of that day is another alarm.
        assert!(clock.skip(day(3), Some(at(5, 0))).is_empty());
        assert_eq!(clock.skip(day(3), Some(at(0, 2))).len(), 1);
        assert_eq!(clock.list().iter().map(|a| a.id).collect::<Vec<_>>(), [daily.id]);
        assert_eq!(clock.change(None, None, at(23, 59), None, None).map(|a| a.id), Some(daily.id));
        assert_eq!(clock.list()[0].wake, at(23, 59));
        assert!(clock.change(Some(at(5, 0)), None, at(6, 0), None, None).is_none());
        // "Move tomorrow's alarm to 8": the daily one stays at its time, and only that day it is
        // another one's turn.
        assert!(clock.change(None, Some(day(0) - ChronoDuration::days(1)), at(8, 0), None, None).is_none());
        assert_eq!(clock.change(None, Some(day(4)), at(8, 0), None, None).map(|a| (a.id, a.date)), Some((daily.id, day(4))));
        assert!(crate::kit::remove(SKIPPED, &format!("{} {}", daily.id, day(4))));
        assert_eq!(clock.list().iter().map(|a| (a.wake, a.repeat.as_str())).collect::<Vec<_>>(), [(at(23, 59), "daily"), (at(8, 0), "once")]);
        // "Delete my next alarm" is that one alone.
        assert_eq!(["next", "last", "all"].map(|which| clock.the_one(which).map(|a| a.wake)), [Some(at(23, 59)), Some(at(8, 0)), None]);
        let october = |day| NaiveDate::from_ymd_opt(2026, 10, day).unwrap();
        assert_eq!([22, 23, 24].map(|day| day_word(october(day), october(22))), ["today", "tomorrow", "on Saturday"]);
    }

    /// "Make it Friday", "cancel it" right after one was set mean that one, whatever else rings at
    /// its hour, and "undo that" puts them all back.
    #[test]
    fn the_last_one_set_is_changed_alone_and_all_are_brought_back() {
        let _kit = crate::kit::test_lock();
        let clock = AlarmClock::in_memory();
        let at = |h, m| NaiveTime::from_hms_opt(h, m, 0).unwrap();
        let day = |n| Local::now().date_naive() + ChronoDuration::days(n);
        let is = || clock.list().into_iter().map(|a| (a.id, a.wake, a.repeat, a.date)).collect::<Vec<_>>();
        let weekly = clock.add(at(7, 0), "", "every Monday", false, None, "").unwrap();
        let once = clock.add(at(7, 0), &day(2).to_string(), "once", false, None, "").unwrap();
        let before = is();
        clock.keep();
        assert_eq!(clock.change(None, None, at(8, 0), Some(once.clone()), Some(day(5))).map(|a| (a.id, a.date)), Some((once.id, day(5))));
        assert!(is().contains(&(weekly.id, at(7, 0), "every Monday".into(), weekly.date)) && is().contains(&(once.id, at(8, 0), "once".into(), day(5))));
        clock.bring_back().unwrap();
        assert_eq!(is(), before);
        assert!(clock.bring_back().is_err() && is() == before, "once, and nothing is lost");
        clock.keep();
        assert_eq!(clock.cancel_all(), 2);
        clock.bring_back().unwrap();
        assert_eq!(is(), before);
        // One of a single weekday rings on the new one from then on.
        let moved = clock.change(None, None, at(7, 0), Some(weekly), Some(day(3))).unwrap();
        assert_eq!((moved.repeat, moved.date), (crate::reminders::repeat_label(1 << day(3).weekday().num_days_from_monday()), day(3)));
    }

    /// Sir, 2026-11-26: "JAI should be able to set alarms". One for 7 pm is no wake-up (no "good
    /// morning", no timetable); one for something says what for; one time cancels only its own.
    #[test]
    fn alarms_for_any_time_say_what_for_and_cancel_one_by_one() {
        let clock = AlarmClock::in_memory();
        let at = |h, m| NaiveTime::from_hms_opt(h, m, 0).unwrap();
        let morning = clock.add(at(6, 30), "", "weekdays", true, None, "").unwrap();
        let evening = clock.add(at(19, 0), "", "once", false, None, "").unwrap();
        let called = clock.add(at(7, 0), "", "once", false, None, "call mum").unwrap();
        assert!(wakes_him(&morning));
        assert!(!wakes_him(&evening), "7 pm is no wake-up");
        assert!(!wakes_him(&called), "an alarm for something is no wake-up, even at 7");
        assert_eq!(clock.list().iter().find(|a| a.id == called.id).map(|a| a.label.as_str()), Some("call mum"), "the label is kept");
        assert_eq!(clock.cancel_at(at(19, 0)), 1);
        assert_eq!(clock.list().len(), 2, "only the 7 pm one is gone");
        // Ringing: "stop" ends it once; there is nothing to stop after.
        RINGING.store(true, Ordering::Release);
        assert!(ringing() && hush() && !ringing() && !hush());
        // An older table without labels gets the column, and what it held stays.
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE smart_alarms (id INTEGER PRIMARY KEY, wake TEXT NOT NULL, repeat TEXT NOT NULL DEFAULT 'once', adjust INTEGER NOT NULL DEFAULT 1, playlist TEXT, active INTEGER NOT NULL DEFAULT 1, date TEXT NOT NULL, shifted TEXT, reason TEXT NOT NULL DEFAULT '', fired TEXT); INSERT INTO smart_alarms (wake, date) VALUES ('06:30', '2030-01-07');").unwrap();
        let old = AlarmClock::init(conn).unwrap();
        assert_eq!(old.list().iter().map(|a| (a.wake, a.label.as_str())).collect::<Vec<_>>(), [(at(6, 30), "")]);
    }
}
