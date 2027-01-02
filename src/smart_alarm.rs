//! The Smart Alarm: "wake me at 6:30 with JaysRock." From the evening before on JAI looks at
//! WebUntis: when the first lessons are cancelled he lets Sir sleep until the first real lesson
//! needs him (the same commute buffer). At wake time the playlist starts quietly and fades in, then
//! the music dips and JAI reads the morning briefing. What his phone rings with by itself
//! (`phone_alarms`) does not ring here.

use crate::features::{spoken, str_arg};
use crate::smart_alarm_ahead::NEVER;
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

/// The latest a fully free morning is slept in.
const LATEST_WAKE: (u32, u32) = (10, 0);

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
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
    /// Its name in every copy of the list (`phone_alarms`).
    #[serde(default)]
    pub key: String,
    /// On his phone: the file of its sound ("": Apple's own), and how many minutes it sleeps on (0: it does not).
    #[serde(default)]
    pub sound: String,
    #[serde(default)]
    pub snooze: i64,
    /// Days on which one that repeats does not ring.
    #[serde(default)]
    pub skips: Vec<NaiveDate>,
    /// … and the day on which it doesn't because there is no school, as far as WebUntis knows by now.
    #[serde(default)]
    pub quiet: Option<NaiveDate>,
    /// Switched off it still stands on the list of his phone.
    #[serde(default)]
    pub on: bool,
    /// He set it at the PC: it rings there too, where he sits at it then.
    #[serde(default)]
    pub pc: bool,
    /// So many minutes before the first thing of a day it rings (0: at its hour), what counts ("lesson", "date", "any"), and what the days
    /// ahead begin with (`smart_alarm_ahead`): `date` and `wake` are the next of them then.
    #[serde(default)]
    pub before: i64,
    #[serde(default)]
    pub first: String,
    #[serde(default)]
    pub plan: Vec<crate::smart_alarm_ahead::First>,
}

/// An alarm is ringing: "stop", "I'm up" or "snooze" end it (`hush`).
static RINGING: AtomicBool = AtomicBool::new(false);
/// Since when it is his phone that rings (s since 1970; 0: it does not), and that it is to stop.
static THERE: AtomicI64 = AtomicI64::new(0);
static STOPS_THERE: tokio::sync::Notify = tokio::sync::Notify::const_new();
/// When that was said last (ms since 1970).
static STOP_SAID: AtomicI64 = AtomicI64::new(0);
/// The one that rang last was stopped or put off by Sir, not only over.
static STOPPED: AtomicBool = AtomicBool::new(false);
/// The ringing one was snoozed: it says nothing now, it rings again soon.
static SNOOZED: AtomicBool = AtomicBool::new(false);
/// The one that rang last, here or on his phone: snoozed, it keeps what it is for and its music.
static RANG: Mutex<Option<Alarm>> = Mutex::new(None);

fn rang() -> Option<Alarm> {
    RANG.lock().unwrap_or_else(|e| e.into_inner()).clone()
}
/// How long an alarm rings when nobody stops it.
const RINGS_FOR: Duration = Duration::from_secs(150);
/// What an alarm is, without its number, its name and when it was changed.
const WHAT: &str = "wake, repeat, adjust, playlist, active, shown, date, shifted, reason, fired, label, sound, snooze, skips, quiet, pc, before, first, plan";

/// The alarm his last order set or moved, by its number.
static LAST: AtomicI64 = AtomicI64::new(0);
/// "Snooze": how long until it rings again.
const SNOOZE_MIN: i64 = 9;

/// The one that rings.
static RINGS: Mutex<Option<Alarm>> = Mutex::new(None);

/// For his next start (`goes_on`): nobody sleeps on because a new version came.
pub fn stands() -> Option<Value> {
    ringing().then(|| crate::goes_on::of(&RINGS)).flatten()
}

pub fn take_up(tools: &ToolContext, was: Value) {
    if let Ok(alarm) = serde_json::from_value::<Alarm>(was) {
        tokio::spawn(rings(tools.clone(), alarm));
    }
}

async fn rings(tools: ToolContext, a: Alarm) {
    *RINGS.lock().unwrap_or_else(|e| e.into_inner()) = Some(a.clone());
    ring(tools, a).await;
    *RINGS.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Whether an alarm is ringing now. (The app on his phone may have ended while that rang: no alarm rings for more than a quarter of an hour.)
pub fn ringing() -> bool {
    let there = THERE.load(Ordering::Acquire);
    RINGING.load(Ordering::Acquire) && (there == 0 || Local::now().timestamp() - there < 1000)
}

/// Whether the one that rings does so on his phone.
pub fn on_his_phone() -> bool {
    THERE.load(Ordering::Acquire) != 0
}

/// Whether an order to switch an alarm off can mean this one, the one that rings: it stays set then. ("Turn the alarm off", "… the school
/// alarm", "… the 6:45 one"; none for another day, for several, or for the next.)
fn means_it(args: &Value, rings: Option<&Alarm>) -> bool {
    let today = str_arg(args, &["day", "date"]).is_none_or(|day| matches!(day, "today" | "heute"));
    let at = str_arg(args, &["wake_time", "time"]).and_then(parse_time);
    let which = str_arg(args, &["which"]).filter(|which| *which != "one");
    let fits = |which: &str| !matches!(which, "next" | "last" | "first" | "second" | "third" | "fourth" | "other") && rings.is_none_or(|a| a.is_called(which) || which == "school" && a.goes_by_school());
    today
        && ["wake_times", "days", "week", "except", "except_day", "except_which"].iter().all(|name| args[*name].is_null())
        && at.is_none_or(|at| rings.is_none_or(|a| a.wake == at || a.shifted == Some(at)))
        && which.is_none_or(fits)
}

/// When he last told the one that rings on his phone to stop (ms since 1970).
pub fn stop_said() -> i64 {
    STOP_SAID.load(Ordering::Acquire)
}

/// His phone rings with one, or no longer (its app says so): "stop" and "turn the alarm off" mean that one then, and delete none.
pub fn rings_on_his_phone(is: bool) {
    let was = THERE.swap(if is { Local::now().timestamp() } else { 0 }, Ordering::AcqRel);
    if is != (was != 0) {
        RINGING.store(is, Ordering::Release);
    }
}

/// Stops the alarm that rings; whether one did.
pub fn hush() -> bool {
    let rang = RINGING.swap(false, Ordering::AcqRel);
    if rang {
        STOPPED.store(true, Ordering::Release);
    }
    if THERE.swap(0, Ordering::AcqRel) != 0 {
        STOP_SAID.store(Local::now().timestamp_millis(), Ordering::Release);
        STOPS_THERE.notify_one();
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

    /// Whether the timetable has a say in it: one that goes by his day, or one for a morning that does not ring at the weekend too.
    fn goes_by_school(&self) -> bool {
        self.goes_by_his_day() || self.adjust && self.wake < NaiveTime::from_hms_opt(11, 0, 0).unwrap_or_default() && (self.repeat == "once" || crate::reminders::days_mask(&self.repeat).is_some_and(|days| days & 96 == 0))
    }

    /// Whether his word for an alarm fits this one by itself: "the morning one", "the weekend alarm", "the gym alarm".
    fn is_called(&self, which: &str) -> bool {
        let days = crate::reminders::days_mask(&self.repeat);
        match which {
            "morning" => (4..12).contains(&self.wake.hour()),
            "afternoon" => (12..18).contains(&self.wake.hour()),
            "evening" | "night" => (17..24).contains(&self.wake.hour()),
            "weekend" => days == Some(96),
            "weekday" | "weekdays" => days == Some(31),
            "adaptive" => self.goes_by_his_day(),
            label => self.label.to_lowercase().contains(label),
        }
    }
}

#[derive(Clone)]
pub struct AlarmClock {
    conn: Arc<Mutex<Connection>>,
    /// When his last order about them began and when it ended (the latest `changed` then), for "undo that": what came later is none of it.
    order: Arc<Mutex<(i64, i64)>>,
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
pub(crate) fn first_date(wake: NaiveTime, day: &str, repeat: &str, now: NaiveDateTime) -> NaiveDate {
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
pub(crate) fn day_word(date: NaiveDate, today: NaiveDate) -> String {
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

    pub(crate) fn init(conn: Connection) -> Result<Self, String> {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS smart_alarms (id INTEGER PRIMARY KEY, wake TEXT NOT NULL, repeat TEXT NOT NULL DEFAULT 'once', adjust INTEGER NOT NULL DEFAULT 1, playlist TEXT, active INTEGER NOT NULL DEFAULT 1, date TEXT NOT NULL, shifted TEXT, reason TEXT NOT NULL DEFAULT '', fired TEXT);",
        )
        .map_err(|e| e.to_string())?;
        // (Older tables lack some of these; the error of one that has it is the answer.)
        for column in ["label TEXT NOT NULL DEFAULT ''", "key TEXT NOT NULL DEFAULT ''", "changed INTEGER NOT NULL DEFAULT 0", "shown INTEGER NOT NULL DEFAULT 0", "sound TEXT NOT NULL DEFAULT ''", "snooze INTEGER NOT NULL DEFAULT 9", "skips TEXT NOT NULL DEFAULT ''", "pc INTEGER NOT NULL DEFAULT 1", "quiet TEXT", "before INTEGER NOT NULL DEFAULT 0", "first TEXT NOT NULL DEFAULT ''", "plan TEXT NOT NULL DEFAULT ''"] {
            let _ = conn.execute(&format!("ALTER TABLE smart_alarms ADD COLUMN {column}"), []);
        }
        // (Those of before 3.134 have the same name in every copy; and where their days left out stood up to then.)
        let _ = conn.execute("UPDATE smart_alarms SET key = 'old' || id WHERE key = ''", []);
        let _ = conn.execute_batch(
            "UPDATE smart_alarms SET skips = trim(skips || ' ' || (SELECT group_concat(substr(key, instr(key, ' ') + 1), ' ') FROM kit_store AS k WHERE k.kind = 'alarm_skipped' AND k.key LIKE smart_alarms.id || ' %'))
                 WHERE id IN (SELECT CAST(k.key AS INTEGER) FROM kit_store AS k WHERE k.kind = 'alarm_skipped');
             DELETE FROM kit_store WHERE kind = 'alarm_skipped';",
        );
        // Each has a name that holds in every copy of the list, and notes when it was changed last, whoever changes it.
        conn.execute_batch(
            "CREATE TRIGGER IF NOT EXISTS smart_alarms_new AFTER INSERT ON smart_alarms WHEN NEW.key = '' BEGIN
                 UPDATE smart_alarms SET key = lower(hex(randomblob(8))), changed = CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER) WHERE id = NEW.id;
             END;
             CREATE TRIGGER IF NOT EXISTS smart_alarms_changed AFTER UPDATE ON smart_alarms WHEN NEW.changed = OLD.changed BEGIN
                 UPDATE smart_alarms SET changed = max(OLD.changed + 1, CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)) WHERE id = NEW.id;
             END;",
        )
        .map_err(|e| e.to_string())?;
        Ok(Self { conn: Arc::new(Mutex::new(conn)), order: Arc::default() })
    }

    pub(crate) fn db(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Those that are set, the next one first.
    pub fn list(&self) -> Vec<Alarm> {
        self.read("active = 1 ORDER BY date, wake")
    }

    /// Those on his phone's list, by the hour: also what is switched off there.
    pub fn shown(&self) -> Vec<Alarm> {
        self.read("active = 1 OR shown = 1 ORDER BY wake, id")
    }

    /// Another one than before: the list has changed.
    pub fn stamp(&self) -> (i64, i64) {
        self.db().query_row("SELECT coalesce(max(changed), 0), count(*) FROM smart_alarms", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap_or_default()
    }

    fn read(&self, which: &str) -> Vec<Alarm> {
        let db = self.db();
        let Ok(mut st) = db.prepare(&format!("SELECT id, wake, repeat, adjust, playlist, date, shifted, reason, fired, label, key, sound, snooze, skips, active, pc, quiet, before, first, plan FROM smart_alarms WHERE {which}")) else { return Vec::new() };
        let time = |s: String| NaiveTime::parse_from_str(&s, "%H:%M").ok();
        let date = |s: String| NaiveDate::parse_from_str(&s, "%Y-%m-%d").ok();
        st.query_map([], |r| {
            Ok((
                (r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, bool>(3)?, r.get::<_, Option<String>>(4)?),
                (r.get::<_, String>(5)?, r.get::<_, Option<String>>(6)?, r.get::<_, String>(7)?, r.get::<_, Option<String>>(8)?, r.get::<_, String>(9)?),
                (r.get::<_, String>(10)?, r.get::<_, String>(11)?, r.get::<_, i64>(12)?, r.get::<_, String>(13)?, r.get::<_, bool>(14)?, r.get::<_, bool>(15)?, r.get::<_, Option<String>>(16)?),
                (r.get::<_, i64>(17)?, r.get::<_, String>(18)?, r.get::<_, String>(19)?),
            ))
        })
        .map(|rows| {
            rows.flatten()
                .filter_map(|((id, wake, repeat, adjust, playlist), (d, shifted, reason, fired, label), (key, sound, snooze, skips, on, pc, quiet), (before, first, plan))| {
                    let skips = skips.split_whitespace().filter_map(|day| date(day.into())).collect();
                    Some(Alarm { id, wake: time(wake)?, repeat, adjust, playlist, date: date(d)?, shifted: shifted.and_then(time), reason, fired: fired.and_then(date), label, key, sound, snooze, skips, quiet: quiet.and_then(date), on, pc, before, first, plan: serde_json::from_str(&plan).unwrap_or_default() })
                })
                .collect()
        })
        .unwrap_or_default()
    }

    pub fn describe(&self) -> Option<String> {
        let a = self.list().into_iter().next().filter(|a| a.date != NEVER)?;
        Some(format!(
            "Smart alarm: {} {}{}",
            a.date.format("%a %d.%m."),
            a.shifted.unwrap_or(a.wake).format("%H:%M"),
            if a.shifted.is_some_and(|s| s != a.wake) { format!(" (moved from {}: {})", a.wake.format("%H:%M"), a.reason) } else { String::new() }
        ))
    }

    pub(crate) fn add(&self, wake: NaiveTime, day: &str, repeat: &str, adjust: bool, playlist: Option<&str>, label: &str) -> Result<Alarm, String> {
        let date = first_date(wake, day, repeat, Local::now().naive_local());
        let id = {
            let db = self.db();
            db.execute(
                "INSERT INTO smart_alarms (wake, repeat, adjust, playlist, date, label, pc) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![wake.format("%H:%M").to_string(), repeat, adjust, playlist, date.format("%Y-%m-%d").to_string(), label, !crate::phone_link::said_there()],
            )
            .map_err(|e| e.to_string())?;
            db.last_insert_rowid()
        };
        self.was_set(id);
        self.read(&format!("id = {id}")).pop().ok_or_else(|| "The alarm could not be kept.".into())
    }

    /// That one is what "make it eight" means next.
    pub(crate) fn was_set(&self, id: i64) {
        LAST.store(id, Ordering::Release);
    }

    fn cancel_all(&self) -> usize {
        self.db().execute("UPDATE smart_alarms SET active = 0 WHERE active = 1", []).unwrap_or(0)
    }

    fn off(&self, alarm: &Alarm) -> usize {
        self.db().execute("UPDATE smart_alarms SET active = 0 WHERE id = ?1", params![alarm.id]).unwrap_or(0)
    }

    /// Those he can mean by "the second", "the evening one", "the gym alarm", and whether his word fits them. (None fits:
    /// all that are set, to ask by.)
    fn meant(&self, which: &str) -> (Vec<Alarm>, bool) {
        let all = self.list();
        let nth = |n: usize| all.get(n).cloned().into_iter().collect::<Vec<_>>();
        let found = match which {
            "one" => all.clone(),
            "next" | "first" | "ersten" | "nächsten" => nth(0),
            "second" | "zweiten" => nth(1),
            "third" | "dritten" => nth(2),
            "fourth" | "vierten" => nth(3),
            "early" | "earlier" | "earliest" | "früheren" | "frühen" => all.iter().min_by_key(|a| a.wake).cloned().into_iter().collect(),
            "late" | "later" | "späteren" | "späten" => all.iter().max_by_key(|a| a.wake).cloned().into_iter().collect(),
            // (Beside the one he has just set or moved.)
            "other" | "anderen" => self.last().map(|last| all.iter().filter(|a| a.id != last.id).cloned().collect()).unwrap_or_default(),
            which => {
                let called: Vec<Alarm> = all.iter().filter(|a| a.is_called(which)).cloned().collect();
                // ("The school alarm" needs no such name: it is the one that goes by his lessons.)
                if called.is_empty() && which == "school" { all.iter().filter(|a| a.goes_by_school()).cloned().collect() } else { called }
            }
        };
        let fits = !found.is_empty();
        (if fits { found } else { all }, fits)
    }

    /// "No alarm on weekends": those that repeat ring on their other days alone, one for such a day goes.
    fn not_on(&self, days: u8, at: Option<NaiveTime>) -> usize {
        let mut changed = 0;
        for a in self.list().iter().filter(|a| at.is_none_or(|at| a.wake == at)) {
            let rings = if a.repeat == "once" { 1 << a.date.weekday().num_days_from_monday() } else { crate::reminders::days_mask(&a.repeat).unwrap_or(127) };
            let left = rings & !days;
            if left == rings {
                continue;
            }
            changed += 1;
            if left == 0 {
                self.off(a);
                continue;
            }
            let repeat = crate::reminders::repeat_label(left);
            let date = next_date(a.wake, &repeat, Local::now().naive_local());
            let _ = self.db().execute("UPDATE smart_alarms SET repeat = ?1, date = ?2, shifted = NULL, reason = '' WHERE id = ?3", params![repeat, date.format("%Y-%m-%d").to_string(), a.id]);
        }
        changed
    }

    /// Switches off what `what_goes` read. `last`: "cancel it", right after one was set.
    fn cancel(&self, args: &Value, last: Option<Alarm>) -> Result<String, String> {
        let hm = |at: &NaiveTime| at.format("%H:%M").to_string();
        let times = |key: &str| args[key].as_array().into_iter().flatten().filter_map(|at| parse_time(at.as_str()?)).collect::<Vec<_>>();
        let day_of = |key: &str| str_arg(args, &[key]).and_then(|day| self.day_of(day, Local::now().naive_local()));
        let none = || Ok(spoken("Cancelled 0 alarms.", "There was no such alarm set, Sir."));
        let today = Local::now().date_naive();
        let at = str_arg(args, &["wake_time", "time"]).and_then(parse_time);
        // ("All alarms except the one at seven.")
        if args["except"].is_array() || args["except_day"].is_string() || args["except_which"].is_string() {
            let (at, day) = (times("except"), day_of("except_day"));
            let named = str_arg(args, &["except_which"]).map(|which| self.meant(which)).filter(|(_, fits)| *fits).map(|(alarms, _)| alarms).unwrap_or_default();
            let (stay, go): (Vec<Alarm>, Vec<Alarm>) = self.list().into_iter().partition(|a| at.contains(&a.wake) || day.is_some_and(|day| self.on(day, None).iter().any(|b| b.id == a.id)) || named.iter().any(|b| b.id == a.id));
            let Some(first) = stay.first() else { return Ok(spoken("Cancelled 0 alarms.", "There is no such alarm set, Sir. I left them all as they are.")) };
            let n: usize = go.iter().map(|a| self.off(a)).sum();
            let left = if stay.len() == 1 { format!("Only the {} alarm is left, Sir.", hm(&first.wake)) } else { format!("{} alarms are left, Sir.", stay.len()) };
            return Ok(spoken(format!("Cancelled {}.", so_many(n)), left));
        }
        if let Some(days) = str_arg(args, &["days"]).and_then(crate::reminders::days_mask) {
            let on = crate::reminders::repeat_label(days).replace("every weekday", "on weekdays").replace("every ", "on ");
            let n = self.not_on(days, at);
            return Ok(spoken(format!("Cancelled {} {on}.", so_many(n)), if n == 0 { format!("There is no alarm set {on}, Sir.") } else { format!("No alarm {on} any more, Sir.") }));
        }
        if let Some(week) = str_arg(args, &["week"]) {
            // ("This weekend": those two days alone.)
            let (first, week) = if week.ends_with("weekend") { (5, week.to_string()) } else { (0, format!("{week} week")) };
            let monday = today - ChronoDuration::days(i64::from(today.weekday().num_days_from_monday())) + ChronoDuration::days(if week.starts_with("next") { 7 } else { 0 });
            let n: usize = (first..7).map(|day| monday + ChronoDuration::days(day)).filter(|day| *day >= today).map(|day| self.skip(day, at).len()).sum();
            return Ok(spoken(format!("Cancelled {} {week}.", so_many(n)), if n == 0 { format!("There is no alarm set {week}, Sir.") } else { format!("No alarm {week}, Sir. After that they ring as before.") }));
        }
        let one = str_arg(args, &["which"]).and_then(|which| self.the_one(which));
        if let Some((date, at)) = one.map(|a| (a.date, Some(a.wake))).or_else(|| Some((day_of("day").or_else(|| day_of("date"))?, at))) {
            let many = times("wake_times");
            let skipped = if many.is_empty() { self.skip(date, at) } else { many.into_iter().flat_map(|at| self.skip(date, Some(at))).collect() };
            let day = day_word(date, today);
            let Some(first) = skipped.first() else { return Ok(spoken(format!("Cancelled 0 alarms {day}."), format!("There is no alarm set {day}, Sir."))) };
            let again = if skipped.iter().any(|a| a.repeat != "once") { " After that it rings as before." } else { "" };
            return Ok(spoken(format!("Cancelled {} {day}.{again}", so_many(skipped.len())), format!("The {} alarm is off {day}, Sir.{again}", hm(&first.wake))));
        }
        let many = times("wake_times");
        if !many.is_empty() {
            let gone: Vec<String> = many.iter().filter(|at| self.cancel_at(**at) > 0).map(hm).collect();
            return if gone.is_empty() { none() } else { Ok(spoken(format!("Cancelled {}.", so_many(gone.len())), format!("Cancelled, Sir: {}.", gone.join(" and ")))) };
        }
        if let Some(a) = &last {
            self.off(a);
        } else if let Some(at) = at {
            if self.cancel_at(at) == 0 {
                return none();
            }
        } else if let Some(which) = str_arg(args, &["which"]).filter(|which| !matches!(*which, "next" | "last")) {
            let (alarms, fits) = self.meant(which);
            let Some(first) = alarms.first() else { return Ok(spoken("Cancelled 0 alarms.", "No alarm is set, Sir.")) };
            if alarms.len() > 1 && !(fits && args["each"] == true) {
                // (Which of them he means is his to say: all of them went.)
                let mut set: Vec<String> = alarms.iter().map(|a| hm(&a.wake)).collect();
                set.dedup();
                let question = if set.len() > 4 { format!("Which one, Sir? {} are set.", alarms.len()) } else { format!("Which one, Sir: {}, or all of them?", set.join(", ")) };
                return crate::missing::run(&json!({ "question": question, "orders": ["cancel the alarm at {}", "cancel the alarm {}"], "tool": "set_smart_morning_alarm" }));
            }
            let n: usize = alarms.iter().map(|a| self.off(a)).sum();
            return Ok(spoken(format!("Cancelled {}.", so_many(n)), if n == 1 { format!("The {} alarm is cancelled, Sir.", hm(&first.wake)) } else { format!("{n} alarms are cancelled, Sir.") }));
        } else {
            let n = self.cancel_all();
            return Ok(spoken(format!("Cancelled {}.", so_many(n)), match n {
                0 => "No alarm is set, Sir.".to_string(),
                1 => "Alarm cancelled, Sir.".to_string(),
                n => format!("All {n} alarms are cancelled, Sir."),
            }));
        }
        let which = last.map(|a| a.wake).or(at).map(|at| hm(&at)).unwrap_or_default();
        Ok(spoken("Cancelled 1 alarm.", format!("The {which} alarm is cancelled, Sir.")))
    }

    /// "Cancel the 7 pm alarm": only the alarms set for that time.
    pub(crate) fn cancel_at(&self, wake: NaiveTime) -> usize {
        self.db().execute("UPDATE smart_alarms SET active = 0 WHERE active = 1 AND wake = ?1", params![wake.format("%H:%M").to_string()]).unwrap_or(0)
    }

    /// The alarm his last order set or moved, while it is set.
    fn last(&self) -> Option<Alarm> {
        let id = LAST.load(Ordering::Acquire);
        self.list().into_iter().find(|a| a.id == id)
    }

    /// Keeps the alarms as they stand, for "undo that".
    pub(crate) fn keep(&self) {
        *self.order.lock().unwrap_or_else(|e| e.into_inner()) = (self.stamp().0, i64::MAX);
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

    /// The alarms as they stood before his last order about them: what that order changed, and nothing that came since, from his phone
    /// perhaps. (Each is changed back, and none is taken out of the table: his phone is to hear of it, `phone_alarms`.)
    pub(crate) fn bring_back(&self) -> Result<(), String> {
        let (_, to) = *self.order.lock().unwrap_or_else(|e| e.into_inner());
        let db = self.db();
        let all = || -> rusqlite::Result<()> {
            let change = db.unchecked_transaction()?;
            change.execute_batch(&format!(
                "CREATE TEMP TABLE alarms_changed AS SELECT a.id FROM main.smart_alarms AS a LEFT JOIN temp.alarms_before AS was ON was.id = a.id WHERE (was.id IS NULL OR was.changed <> a.changed) AND a.changed <= {to};
                 UPDATE main.smart_alarms SET active = 0, shown = 0 WHERE id IN (SELECT id FROM temp.alarms_changed) AND id NOT IN (SELECT id FROM temp.alarms_before);
                 UPDATE main.smart_alarms SET ({WHAT}) = (SELECT {WHAT} FROM temp.alarms_before AS was WHERE was.id = smart_alarms.id) WHERE id IN (SELECT id FROM temp.alarms_changed) AND id IN (SELECT id FROM temp.alarms_before);
                 DROP TABLE temp.alarms_changed; DROP TABLE temp.alarms_before;"
            ))?;
            change.commit()
        };
        all().map_err(|_| "There is no earlier alarm to bring back.".to_string())
    }

    /// "Cancel my alarm for tomorrow": the ones of that day (at `at`, if he said a time). One that
    /// repeats rings again the next time.
    pub(crate) fn skip(&self, date: NaiveDate, at: Option<NaiveTime>) -> Vec<Alarm> {
        let skipped = self.on(date, at);
        // (One that goes by his day and has nothing to ring before on that one may have by then: it keeps quiet all the same.)
        if at.is_none() {
            let day = date.weekday().num_days_from_monday();
            let quiet = |a: &Alarm| a.goes_by_his_day() && crate::reminders::days_mask(&a.repeat).unwrap_or(127) >> day & 1 == 1 && !a.skips.contains(&date) && !skipped.iter().any(|one| one.id == a.id);
            for a in self.list().into_iter().filter(quiet) {
                let _ = self.db().execute("UPDATE smart_alarms SET skips = trim(skips || ' ' || ?1) WHERE id = ?2", params![date.to_string(), a.id]);
            }
        }
        for a in &skipped {
            if a.date == date && !a.goes_by_his_day() {
                self.advance(a);
                // (His own doing, and no mere bookkeeping.)
                let _ = self.db().execute("UPDATE smart_alarms SET id = id WHERE id = ?1", [a.id]);
            } else if let Err(e) = self.db().execute("UPDATE smart_alarms SET skips = trim(skips || ' ' || ?1) WHERE id = ?2", params![date.format("%Y-%m-%d").to_string(), a.id]) {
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
        // (One that goes by his day rings at another hour on each: that day's.)
        let on_that_day = |a: Alarm| {
            let rings = a.ahead().map(|(rings, _)| rings).find(|rings| rings.date() == date);
            match rings {
                Some(rings) => Some(Alarm { wake: rings.time(), ..a }).filter(|a| at.is_none_or(|at| a.wake == at)),
                None => Some(a).filter(|a| !a.goes_by_his_day() && mine(a)),
            }
        };
        self.list().into_iter().filter_map(on_that_day).collect()
    }

    /// "Move my alarm to 8": the next one (the one at `from`, if he said it), to its next day.
    /// "Move tomorrow's alarm to 8": the first of that day, that day alone. "Make it Friday" right
    /// after: `last`, the one he has just set, on another day.
    pub(crate) fn change(&self, from: Option<NaiveTime>, on: Option<NaiveDate>, to: NaiveTime, last: Option<Alarm>, to_day: Option<NaiveDate>) -> Option<Alarm> {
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

    pub(crate) fn set_shift(&self, id: i64, to: Option<NaiveTime>, reason: &str) {
        let _ = self.db().execute("UPDATE smart_alarms SET shifted = ?1, reason = ?2, changed = changed + 1 WHERE id = ?3", params![to.map(|to| to.format("%H:%M").to_string()), reason, id]);
    }

    /// No school on that day, or there is after all: it keeps quiet then, or rings.
    fn set_quiet(&self, id: i64, day: Option<NaiveDate>) {
        let _ = self.db().execute("UPDATE smart_alarms SET quiet = ?1, shifted = NULL, reason = '', changed = changed + 1 WHERE id = ?2", params![day.map(|day| day.format("%Y-%m-%d").to_string()), id]);
    }

    /// After ringing (or a missed alarm): the next occurrence, or off for a one-off. (This and what the timetable moves is bookkeeping,
    /// `changed + 1`: it never counts more than what he changed himself on the other copy of the list, however early that was.)
    pub(crate) fn advance(&self, a: &Alarm) {
        if a.goes_by_his_day() {
            return self.goes_on_ahead(a);
        }
        let db = self.db();
        if a.repeat == "once" {
            let _ = db.execute("UPDATE smart_alarms SET active = 0, fired = ?1, changed = changed + 1 WHERE id = ?2", params![a.date.format("%Y-%m-%d").to_string(), a.id]);
        } else {
            let after = a.date.and_time(a.wake) + ChronoDuration::minutes(1);
            let next = next_date(a.wake, &a.repeat, after.max(Local::now().naive_local()));
            let skips: Vec<String> = a.skips.iter().filter(|day| **day > a.date).map(|day| day.format("%Y-%m-%d").to_string()).collect();
            let _ = db.execute(
                "UPDATE smart_alarms SET date = ?1, shifted = NULL, reason = '', quiet = NULL, fired = ?2, skips = ?3, changed = changed + 1 WHERE id = ?4",
                params![next.format("%Y-%m-%d").to_string(), a.date.format("%Y-%m-%d").to_string(), skips.join(" "), a.id],
            );
        }
    }

    pub fn start(&self, tools: ToolContext) {
        // (A scripted session reads Sir's alarms but never rings them: his music, his volume.)
        if crate::platform::in_test_session() {
            return;
        }
        // ("Stop", while his phone rings.)
        let stark = tools.stark.clone();
        tokio::spawn(async move {
            loop {
                STOPS_THERE.notified().await;
                stark.push_phone_action("alarms", &json!({ "stop": true }));
            }
        });
        // (Inside the phone the iPhone itself rings, and nobody can ask the school: the list is only kept there.)
        if crate::platform::inside() {
            return;
        }
        let (clock, asks) = (self.clone(), tools.clone());
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(60));
            loop {
                tick.tick().await;
                crate::smart_alarm_ahead::reads(&clock, &asks).await;
            }
        });
        let me = self.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(20));
            for round in 0u64.. {
                tick.tick().await;
                if round % 3 == 0 {
                    crate::smart_alarm_ahead::goes(&me, &tools);
                }
                let now = Local::now().naive_local();
                for a in me.list() {
                    // (He wants none on this day.)
                    if a.skips.contains(&a.date) {
                        info!("[ALARM] Not ringing on {}: cancelled for that day", a.date);
                        me.advance(&a);
                        continue;
                    }
                    // Are the first lessons cancelled? (What is made known in the evening or at night counts, and what is taken back.)
                    let due = a.effective();
                    if !a.goes_by_his_day() && a.goes_by_school() && now < due && crate::phone_alarms::looks_again((a.id, a.date.and_time(a.wake)), due - now) {
                        // No school at all that day (holidays, every lesson cancelled): a repeating
                        // school alarm keeps quiet. (One set for that very day still rings.)
                        let free = if a.repeat == "once" { None } else { tools.pim.no_school(a.date).await };
                        let day = day_word(a.date, now.date());
                        let was_quiet = a.quiet == Some(a.date);
                        if let Some(why) = free {
                            if !was_quiet {
                                info!("[ALARM] Not ringing on {}: {why}", a.date);
                                me.set_quiet(a.id, Some(a.date));
                                crate::phone_alarms::news(&tools, &format!("Your {} alarm doesn't ring {day}: {why}", a.wake.format("%H:%M")));
                                let _ = tools.stark.events.send(StarkEvent::Notice(format!("School alarm off {day}: {why}")));
                            }
                            continue;
                        }
                        match tools.pim.lessons(a.date, a.date).await {
                            // (None is held, or none is known: nothing new.)
                            Ok(lessons) if lessons.iter().all(|lesson| lesson.status == LessonStatus::Cancelled) && a.repeat != "once" => {}
                            Ok(lessons) => {
                                if was_quiet {
                                    me.set_quiet(a.id, None);
                                }
                                let to = shifted_wake(a.wake, &lessons);
                                let (wants, reason) = to.as_ref().map_or((a.wake, "the lessons are held after all"), |(at, reason)| (*at, reason.as_str()));
                                // (That hour is over already: he is to get up now.)
                                let at = if a.date.and_time(wants) <= now + ChronoDuration::minutes(1) { minutes_from_now(1.5) } else { wants };
                                if was_quiet || at != a.shifted.unwrap_or(a.wake) {
                                    info!("[ALARM] Moved to {at} ({reason})");
                                    me.set_shift(a.id, Some(at).filter(|at| *at != a.wake), if at == a.wake { "" } else { reason });
                                    tools.stark.pulse(&["alarm", "webuntis"], false);
                                    let before = if was_quiet { String::new() } else { format!(" instead of {}", a.shifted.unwrap_or(a.wake).format("%H:%M")) };
                                    crate::phone_alarms::news(&tools, &format!("Your alarm rings at {} {day}{before}: {reason}.", at.format("%H:%M")));
                                    let _ = tools.stark.events.send(StarkEvent::Notice(format!("Alarm moved to {}: {reason}", at.format("%H:%M"))));
                                }
                            }
                            Err(e) => warn!("[ALARM] WebUntis check failed: {e}"),
                        }
                        continue;
                    }
                    if now >= due {
                        // (One he set at the PC rings here as well, where he sits at it; and one with music, for the music is here.)
                        let here = a.playlist.is_some() || a.pc && crate::platform::idle_seconds().is_some_and(|idle| idle < 300);
                        if a.quiet == Some(a.date) {
                            me.advance(&a);
                        } else if !here && me.rings_there(&a) {
                            info!("[ALARM] The {} one rings on his phone", due.format("%H:%M"));
                            *RANG.lock().unwrap_or_else(|e| e.into_inner()) = Some(a.clone());
                            // (Its app may be asleep meanwhile, and say nothing of it.)
                            rings_on_his_phone(now - due < ChronoDuration::minutes(5));
                            me.advance(&a);
                        } else if now - due < ChronoDuration::minutes(30) {
                            me.advance(&a);
                            rings(tools.clone(), a.clone()).await;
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
        let before = self.stamp().0;
        let said = self.does(tools, args);
        if self.stamp().0 != before {
            self.by_his_day(tools.pim.calendar(), before);
        }
        if self.order.lock().unwrap_or_else(|e| e.into_inner()).0 >= before {
            self.order_ends();
        }
        said
    }

    /// What is changed from now on is none of his last order's.
    pub(crate) fn order_ends(&self) {
        let now = self.stamp().0;
        self.order.lock().unwrap_or_else(|e| e.into_inner()).1 = now;
    }

    fn does(&self, tools: &ToolContext, args: &Value) -> Result<String, String> {
        let sets = str_arg(args, &["wake_time", "time"]).is_some() || ["in_minutes", "minutes_before_first_lesson"].iter().any(|name| args[*name].is_number());
        let action = str_arg(args, &["action"]).unwrap_or(if sets { "set" } else { "list" }).to_lowercase();
        // ("Make it eight", "cancel it" right after one was set: that one, whatever else rings at its hour.)
        let last = crate::tools::bool_arg(args, "last").unwrap_or(false).then(|| self.last()).flatten();
        if !matches!(action.as_str(), "list" | "stop" | "snooze" | "bring_back") && args["of_many"] != true {
            self.keep();
        }
        match action.as_str() {
            "bring_back" => self.bring_back().map(|_| "The alarms are as they were.".to_string()),
            // (While one rings, "turn the alarm off" is that one, today: it stays set, and so do the rest.)
            "cancel" | "delete" | "off" | "remove" | "stop" if (action == "stop" || means_it(args, rang().as_ref())) && hush() => Ok(spoken("Stopped the ringing alarm.", "Alarm off, Sir.")),
            "stop" => Ok(spoken("No alarm was ringing.", "No alarm is ringing, Sir.")),
            "cancel" | "delete" | "off" | "remove" => self.cancel(args, last),
            "move" | "change" => {
                let (mut from, mut last) = (str_arg(args, &["from"]).and_then(parse_time), last);
                let today = Local::now().date_naive();
                // ("Move the school alarm to seven": that one, and not the next.)
                if let Some(which) = str_arg(args, &["which"]).filter(|which| !matches!(*which, "next" | "last" | "one")) {
                    match self.meant(which) {
                        (alarms, true) => (from, last) = (from.or(alarms.first().map(|a| a.wake)), alarms.into_iter().next()),
                        (alarms, false) if alarms.len() > 1 => return Ok(spoken(format!("There is no {which} alarm."), format!("There is no {which} alarm set, Sir."))),
                        _ => {}
                    }
                }
                let meant = last.clone().or_else(|| self.list().into_iter().find(|a| from.is_none_or(|from| a.wake == from)));
                let on = str_arg(args, &["day", "date"]).and_then(|day| self.day_of(day, Local::now().naive_local()));
                // (One that goes by his day has no hour of its own: "ten minutes earlier" and "make it 90 minutes" are how long before, and
                // any hour is that day's.)
                let his_day = |a: &&Alarm| a.goes_by_his_day() && args["once"] != true && on.is_none();
                if let Some(a) = meant.as_ref().filter(his_day) {
                    if let Some(before) = args["by_minutes"].as_i64().map(|later| a.before - later).or(args["span_minutes"].as_i64()) {
                        return self.spans(a, before, tools.pim.calendar()).ok_or_else(|| "I couldn't change it, Sir.".into());
                    }
                }
                // (`once`: "let me sleep ten more minutes" is no new time for every day.)
                let on = on.or_else(|| meant.filter(|a| (args["once"] == true || a.goes_by_his_day()) && a.repeat != "once").map(|a| a.date));
                let mut to_day = str_arg(args, &["to_day"]).and_then(|day| crate::pim::day_meant(day, Local::now().naive_local()));
                let to = match (str_arg(args, &["wake_time", "time"]).and_then(parse_time), args["by_minutes"].as_i64()) {
                    (Some(to), _) => to,
                    // (So much later than the next one, or than that day's first.)
                    (None, Some(by)) => {
                        let meant = on.map_or_else(|| last.clone().or_else(|| self.list().into_iter().next()), |date| self.on(date, from).into_iter().min_by_key(|a| a.wake));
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
                let again = match on {
                    Some(_) if a.goes_by_his_day() => " After that as before.".to_string(),
                    Some(_) if a.repeat != "once" => format!(" After that at {} as before.", a.wake.format("%H:%M")),
                    _ => String::new(),
                };
                Ok(spoken(
                    format!("Alarm moved from {} to {} ({}).{again}", a.wake.format("%H:%M"), to.format("%H:%M"), a.date.format("%d.%m.")),
                    format!("The alarm rings at {} {day}, Sir.{again}", to.format("%H:%M")),
                ))
            }
            "snooze" => {
                let there = THERE.load(Ordering::Acquire) != 0;
                let rings = hush();
                SNOOZED.store(rings && !there, Ordering::Release);
                let (label, playlist) = rang().filter(|_| rings).map(|a| (a.label, a.playlist)).unwrap_or_default();
                let minutes = args["minutes"].as_i64().unwrap_or(SNOOZE_MIN);
                let wake = minutes_from_now(minutes as f64);
                self.add(wake, "", "once", false, playlist.as_deref(), &label)?;
                Ok(spoken(format!("Snoozed until {}.", wake.format("%H:%M")), format!("{minutes} more minute{}, Sir.", if minutes == 1 { "" } else { "s" })))
            }
            "set" | "add" | "create" if args["minutes_before_first_lesson"].as_f64().is_some_and(|minutes| minutes >= 1.0) => self.rings_before(tools, args),
            // ("Set alarms for 7, 8 and 9": the first alone was set.)
            "set" | "add" | "create" if args["wake_times"].as_array().is_some_and(|times| times.len() > 1) => {
                let times: Vec<&str> = args["wake_times"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
                let mut lines = Vec::new();
                for at in &times {
                    let mut one = args.clone();
                    if let Some(one) = one.as_object_mut() {
                        one.remove("wake_times");
                        one.insert("wake_time".into(), json!(at));
                        one.insert("of_many".into(), json!(true));
                    }
                    lines.push(self.does(tools, &one)?.lines().next().unwrap_or_default().to_string());
                }
                Ok(spoken(lines.join("\n"), format!("{} alarms are set, Sir: {}.", times.len(), times.join(", "))))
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
                // (Of his timetable he speaks only where there is one, and school that day.)
                let adjust = adjust && (repeat != "once" || a.date.weekday().num_days_from_monday() < 5) && tools.pim.config().missing(crate::pim_config::WEBUNTIS).is_none();
                Ok(spoken(
                    format!(
                        "Alarm: {when} ({}) at {}{}{}{}{}",
                        a.date.format("%d.%m."),
                        wake.format("%H:%M"),
                        if repeat == "once" { String::new() } else { format!(", {repeat}") },
                        if label.is_empty() { String::new() } else { format!(", for \"{label}\"") },
                        playlist.map(|p| format!(", fading in \"{p}\"")).unwrap_or_default(),
                        if adjust { ", WebUntis is watched: cancelled first lessons move it later" } else { "" }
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
                let mut all = self.list();
                // (One that goes by his day is where it rings next, also inside the phone, where nobody moves it on.)
                all.iter_mut().filter(|a| a.goes_by_his_day()).for_each(|a| *a = crate::smart_alarm_ahead::placed(a.clone(), Local::now().naive_local()));
                all.sort_by_key(Alarm::effective);
                if all.is_empty() {
                    return Ok(spoken("No alarms are set.", "No alarm is set, Sir."));
                }
                let lines: Vec<String> = all
                    .iter()
                    .map(|a| {
                        let label = if a.label.is_empty() { String::new() } else { format!(" \"{}\"", a.label) };
                        if a.goes_by_his_day() {
                            let next = if a.date == NEVER { "no day known yet".to_string() } else { a.effective().format("%a %d.%m. %H:%M").to_string() };
                            return format!("{next}{label} ({}, {}) {}", a.repeat, a.rule(), a.reason);
                        }
                        format!("{} {}{label} ({}{}){}", a.date.format("%a %d.%m."), a.shifted.unwrap_or(a.wake).format("%H:%M"), a.repeat, a.playlist.as_ref().map(|p| format!(", {p}")).unwrap_or_default(), if a.reason.is_empty() { String::new() } else { format!(" — {}", a.reason) })
                    })
                    .collect();
                let first = &all[0];
                if first.date == NEVER {
                    return Ok(spoken(lines.join("\n"), format!("It rings {}, Sir. {}", first.rule(), crate::smart_alarm_ahead::none_ahead(&first.first))));
                }
                let rings = first.shifted.unwrap_or(first.wake);
                Ok(spoken(lines.join("\n"), format!("Your next alarm is {} at {}, Sir{}.", first.date.format("%A"), rings.format("%H:%M"), ahead(first.date.and_time(rings), Local::now().naive_local()))))
            }
        }
    }
}

/// What says nothing about which alarm it is.
const NOTHING: &[&str] = &[
    "the", "my", "that", "this", "one", "ones", "alarm", "alarms", "clock", "wake-up", "wakeup", "wake", "up", "stupid", "annoying", "damn", "damned", "bloody", "fucking", "silly", "dumb", "old", "current", "active", "loud", "set",
    "smart", "new", "whole", "entire", "single", "existing", "recurring", "repeating", "daily", "only", "now", "good", "me", "us", "you", "ever", "all", "both", "please", "today", "tomorrow", "off", "of", "is", "nervigen", "blöden", "dummen",
    "alten", "aktuellen", "ganzen", "bitte", "jetzt", "immer", "wecker", "to", "for", "from", "at", "phone", "phones", "ringing", "usual", "normal", "regular", "main", "klingelnden", "normalen", "üblichen", "o'clock", "o’clock", "uhr",
];

/// What he calls one of his alarms: "the school alarm", "my morning alarm", "the alarm for the gym".
pub(crate) fn name_in(part: &str) -> Option<String> {
    use crate::pattern::Regex;
    use std::sync::LazyLock;
    static NAMED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"\b(?:the|my|that|this|your|den|meinen|diesen|dem|die|meine)\s+(?P<name>(?:[\p{L}'’-]+\s+){1,3}?)(?:alarms?|wecker|ones?)\b",
            r"|\b(?:alarms?|wecker|ones?)\s+(?:called|named|labell?ed|for|about|namens|für|zum|zur)\s+(?:the |my |a |das |die |den )?(?P<for>[\p{L}'’-]+)"
        ))
        .unwrap()
    });
    let c = NAMED.captures(part)?;
    let words: Vec<&str> = c.name("name").or(c.name("for"))?.as_str().split_whitespace().map(|word| word.trim_end_matches("'s")).filter(|word| !NOTHING.contains(word) && crate::reminders::number(word).is_none()).collect();
    (!words.is_empty()).then(|| words.join(" "))
}

/// "1 alarm", "3 alarms".
fn so_many(n: usize) -> String {
    format!("{n} alarm{}", if n == 1 { "" } else { "s" })
}

/// What an order to switch alarms off asks for, its times (each with its place in `said`) and its day read already: one
/// of them, some, those of some days, all but some, or all. `None`: another order goes on behind it. ("The seven o'clock
/// alarm", "all but the one at seven" and "no alarm on weekends" switched every one off, for good.)
pub(crate) fn what_goes(said: &str, times: &[(usize, String)], day_in: &dyn Fn(&str) -> Option<String>) -> Option<Value> {
    use crate::pattern::Regex;
    use std::sync::LazyLock;
    static BUT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[, ]+(?:except(?: for)?|but(?: not| keep| leave)?|apart from|other than|besides|außer|bis auf|aber(?: nicht)?|nur nicht|(?:and )?(?:keep|leave)|not)\b").unwrap());
    static MORE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\W*(?:wake me|set |weck mich|stell|make it|move it)").unwrap());
    static OTHERS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(?:timers?|reminders?|stopwatch|countdowns?|erinnerung\w*|stoppuhr|music|musik|lights?|licht|calls?|calendar|kalender)\b").unwrap());
    static ALL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(?:all|every|both|everything|any|alarms|wake-ups|alle[rns]?|beiden?|sämtliche|(?:meine|die|keine) wecker)\b").unwrap());
    // ("All alarms, not just the one at seven": all of them.)
    static NOT_JUST: LazyLock<Regex> = LazyLock::new(|| Regex::new(r",? *(?:(?:and|but|und) )?(?:not (?:just|only)|nicht nur)\b").unwrap());
    let said = NOT_JUST.find(said).map_or(said, |more| &said[..more.start()]);
    // ("But not the timer", "but keep the timer": nothing of an alarm's.)
    let cut = BUT.find(said).map_or((said.len(), said.len()), |but| (but.start(), but.end()));
    let (goes, stays) = (&said[..cut.0], &said[cut.1..]);
    // ("Cancel the seven o'clock alarm and set one for eight": the second hour is none to be cancelled.)
    static AND_SET: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(?:and|then|und|dann) (?:then |dann )?(?:set|make|add|create|wake|move|stelle?|mache?|setze?|weck)\b").unwrap());
    if MORE.is_match(stays) || AND_SET.is_match(goes) {
        return None;
    }
    let stays = if OTHERS.is_match(stays) { "" } else { stays };
    let all = ALL.is_match(goes);
    let listed = |behind: bool| times.iter().filter(|(at, _)| (*at >= cut.1) == behind).map(|(_, time)| time.clone()).collect::<Vec<_>>();
    if all && !stays.trim().is_empty() {
        let (kept, day) = (listed(true), day_in(stays));
        return Some(if !kept.is_empty() {
            json!({ "action": "cancel", "except": kept })
        } else if let Some(day) = day {
            json!({ "action": "cancel", "except_day": day })
        } else {
            json!({ "action": "cancel", "except_which": name_in(&format!("the {}", stays.trim())).or_else(|| Some(stays.split_whitespace().find(|word| !NOTHING.contains(word))?.to_string()))? })
        });
    }
    let mut args = json!({ "action": "cancel" });
    match listed(false).as_slice() {
        [] => {}
        [at] => args["wake_time"] = json!(at),
        many => args["wake_times"] = json!(many),
    }
    let timed = args.as_object().is_some_and(|args| args.len() > 1);
    let has = |any: &[&str]| goes.split(|c: char| !c.is_alphanumeric()).any(|word| any.contains(&word));
    if let Some(day) = day_in(goes) {
        args["day"] = json!(day);
    } else if let Some(end) = [("this weekend", "this weekend"), ("coming weekend", "this weekend"), ("dieses wochenende", "this weekend"), ("kommendes wochenende", "this weekend"), ("next weekend", "next weekend"), ("nächstes wochenende", "next weekend")].iter().find(|(said, _)| goes.contains(said)) {
        args["week"] = json!(end.1);
    } else if let Some(days) = crate::reminders::days_said(goes).filter(|days| *days != 127).or_else(|| (has(&["weekend", "wochenende"])).then_some(96)) {
        args["days"] = json!(crate::reminders::repeat_label(days));
    } else if let Some(week) = [("this week", "this"), ("the week", "this"), ("diese woche", "this"), ("next week", "next"), ("nächste woche", "next")].iter().find(|(said, _)| goes.contains(said)) {
        args["week"] = json!(week.1);
    } else if timed {
    } else if has(&["next", "first", "nächsten", "ersten"]) {
        args["which"] = json!("next");
    } else if has(&["last", "latest", "letzten"]) {
        args["which"] = json!("last");
    } else if let Some(name) = name_in(goes) {
        args["which"] = json!(name);
        if all {
            args["each"] = json!(true);
        }
    } else if !all {
        args["which"] = json!("one");
    }
    Some(args)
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
    *RANG.lock().unwrap_or_else(|e| e.into_inner()) = Some(a.clone());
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
        "description": "Alarms: ring at wake_time (\"06:30\") or in_minutes from now, with a label for what it is for. A morning wake-up watches WebUntis (adjust_for_cancelled_classes, default true) and moves later when the first lessons are cancelled; playlist_name fades in (e.g. JaysRock), then the morning briefing is read. Without music the alarm tone rings until Sir says stop. day (\"tomorrow\", \"saturday\") for one time, repeat for weekdays/daily/every saturday. minutes_before_first_lesson: always, every day anew, so long before the first lesson (counts: lessons, appointments, any). action list, cancel (wake_time: only that one; while ringing: stops it), snooze.",
        "parameters": {"type": "object", "properties": {
            "wake_time": {"type": "string"},
            "in_minutes": {"type": "number"},
            "label": {"type": "string"},
            "adjust_for_cancelled_classes": {"type": "boolean"},
            "minutes_before_first_lesson": {"type": "number"},
            "counts": {"type": "string", "enum": ["lessons", "appointments", "any"]},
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

    /// "The school alarm" is the one of that name, else the one that goes by his lessons; "the weekend alarm" rings on those days.
    #[test]
    fn an_alarm_is_found_by_what_he_calls_it() {
        let clock = AlarmClock::in_memory();
        let at = |h, m| NaiveTime::from_hms_opt(h, m, 0).unwrap();
        let ids = |which: &str| { let (alarms, fits) = clock.meant(which); if fits { alarms.iter().map(|a| a.id).collect::<Vec<_>>() } else { Vec::new() } };
        let weekend = clock.add(at(7, 15), "", "on weekends", false, None, "").unwrap().id;
        let week = clock.add(at(6, 45), "", "weekdays", true, None, "").unwrap().id;
        let gym = clock.add(at(18, 15), "", "every Monday", false, None, "Gym").unwrap().id;
        assert_eq!([ids("school"), ids("weekend"), ids("weekday"), ids("gym"), ids("evening"), ids("dentist")], [vec![week], vec![weekend], vec![week], vec![gym], vec![gym], vec![]]);
        let named = clock.add(at(8, 0), "", "every Friday", false, None, "School").unwrap().id;
        assert_eq!(ids("school"), [named]);
        assert_eq!([name_in("move the school alarm to 7"), name_in("move my damn alarm to 7"), name_in("move my alarm to 7"), name_in("push back my gym class alarm")], [Some("school".into()), None, None, Some("gym class".into())]);
        assert_eq!([name_in("change the seven o'clock alarm to eight"), name_in("move my usual alarm to 7"), name_in("turn off the ringing alarm")], [None, None, None]);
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
        assert_eq!(clock.list()[0].skips, [later]);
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
        assert!(clock.list().iter().any(|a| a.id == daily.id && a.skips.contains(&day(4))));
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
        // His phone rings: "stop" means that one, and it hears of it. Nothing of his list goes by that, whatever he says of "the alarm".
        rings_on_his_phone(true);
        assert!(ringing() && on_his_phone() && hush() && !ringing() && !on_his_phone());
        rings_on_his_phone(true);
        rings_on_his_phone(false);
        assert!(!ringing() && !hush());
        // ("Turn off the school alarm" while it rings took it off the list, and it rang on.)
        for (said, it) in [
            (json!({ "which": "one" }), true),
            (json!({}), true),
            (json!({ "day": "today" }), true),
            (json!({ "wake_time": "06:30" }), true),
            (json!({ "which": "school" }), true),
            (json!({ "which": "morning" }), true),
            (json!({ "day": "tomorrow" }), false),
            (json!({ "wake_time": "19:00" }), false),
            (json!({ "which": "gym" }), false),
            (json!({ "which": "next" }), false),
            (json!({ "days": "on weekends" }), false),
        ] {
            assert_eq!(means_it(&said, Some(&morning)), it, "{said}");
        }
        // An older table without labels gets the column, and what it held stays.
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE smart_alarms (id INTEGER PRIMARY KEY, wake TEXT NOT NULL, repeat TEXT NOT NULL DEFAULT 'once', adjust INTEGER NOT NULL DEFAULT 1, playlist TEXT, active INTEGER NOT NULL DEFAULT 1, date TEXT NOT NULL, shifted TEXT, reason TEXT NOT NULL DEFAULT '', fired TEXT); INSERT INTO smart_alarms (wake, date) VALUES ('06:30', '2030-01-07');").unwrap();
        let old = AlarmClock::init(conn).unwrap();
        assert_eq!(old.list().iter().map(|a| (a.wake, a.label.as_str())).collect::<Vec<_>>(), [(at(6, 30), "")]);
    }
}
