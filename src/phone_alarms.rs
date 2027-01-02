//! Sir's alarms on his phone. The list is J.A.I.'s own (`smart_alarm`), on the PC and inside the phone's app: each keeps a copy, and of
//! every alarm the state that was changed last counts in both (`rows`, `merge`). What is to ring when is worked out here too (`rings`);
//! the app hands that to the iPhone, which rings by itself from then on, through silent mode and with the app closed. What a phone holds
//! does not ring here as well (`rings_there`).

use crate::crash_guard::lock;
use crate::smart_alarm::{first_date, Alarm, AlarmClock};
use crate::tools::ToolContext;
use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, NaiveDateTime, NaiveTime};
use rusqlite::types::{Value as Sql, ValueRef};
use rusqlite::OptionalExtension;
use serde_json::{json, Value};
use std::hash::{Hash, Hasher};
use tokio::io::{AsyncWrite, AsyncWriteExt};
use tracing::info;

/// What makes up an alarm in every copy of the list: first its name there, and when it was changed last (ms).
const ROW: [&str; 21] = ["key", "changed", "wake", "repeat", "adjust", "playlist", "active", "shown", "date", "shifted", "reason", "fired", "label", "sound", "snooze", "skips", "quiet", "pc", "before", "first", "plan"];
/// So many days ahead are named one by one where a repeating alarm rings at another time on one of them, or not at all. (Ten weeks: so
/// long the app may stay closed.)
const AHEAD: usize = 70;
/// So many of them, one by one, are told to what stands on his lock screen.
const COMING: usize = 40;
/// What each of his phones holds (`Ring::json`) and since when it says so, in the kit's store; and the last thing that became of an alarm
/// without his doing.
const HELD: &str = "alarm_held";
/// So long a phone's word holds: where it was not heard of for two days, the PC rings too.
const WORD: Duration = Duration::hours(48);
const NEWS: &str = "alarm_news";
/// What the app says once it has handed them on.
const HOLDS: &str = "It rings there.";
/// Inside the phone: the PC's rows as the app got them last. (Inside the phone he may not run while the PC answers.)
const OF_THE_PC: &str = "alarms_of_the_pc.json";

#[derive(Debug, Clone, Copy, PartialEq, Hash)]
pub enum When {
    Once(NaiveDateTime),
    /// At that time on these days (Monday: the first bit).
    Weekly(NaiveTime, u8),
}

/// Something the phone rings with by itself.
#[derive(Debug, Clone, PartialEq, Hash)]
pub struct Ring {
    /// The alarm it belongs to.
    pub alarm: String,
    pub title: String,
    pub when: When,
    /// The file of its sound on the phone ("": Apple's own), and the minutes it sleeps on (0: it does not).
    pub sound: String,
    pub snooze: i64,
}

impl Ring {
    /// Its name on the phone, made of all that it is: what is as it was stays there untouched.
    fn id(&self) -> String {
        let half = |salt: u8| {
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            (salt, self).hash(&mut hasher);
            hasher.finish()
        };
        uuid::Uuid::from_u64_pair(half(0), half(1)).to_string()
    }

    fn json(&self) -> Value {
        let mut of = json!({ "id": self.id(), "alarm": self.alarm, "title": self.title, "sound": self.sound, "snooze": self.snooze });
        match self.when {
            // (The hour of the place where the phone is.)
            When::Once(at) => of["at"] = json!(at.format("%Y-%m-%dT%H:%M:%S").to_string()),
            When::Weekly(time, days) => (of["time"], of["days"]) = (json!(time.format("%H:%M").to_string()), json!((0..7).filter(|day| days >> day & 1 == 1).collect::<Vec<u8>>())),
        }
        of
    }

}

/// Whether one that a phone holds (`Ring::json`) rings at that moment.
fn rings_at(ring: &Value, moment: NaiveDateTime) -> bool {
    match ring["at"].as_str() {
        Some(at) => at == moment.format("%Y-%m-%dT%H:%M:%S").to_string(),
        None => ring["time"] == moment.format("%H:%M").to_string() && ring["days"].as_array().is_some_and(|days| days.contains(&json!(weekday(moment.date())))),
    }
}

fn weekday(day: NaiveDate) -> u32 {
    day.weekday().num_days_from_monday()
}

/// What the iPhone is to ring with for these alarms. (One with music too: the music is on the PC, and the PC may be off.)
fn rings(alarms: &[Alarm], now: NaiveDateTime) -> Vec<Ring> {
    let mut all = Vec::new();
    for a in alarms {
        let title = |at: NaiveTime, other: &str| if !a.label.is_empty() { a.label.clone() } else if at < NaiveTime::from_hms_opt(11, 0, 0).unwrap_or_default() { "Good morning, Sir".into() } else { other.into() };
        let ring = |when, title| Ring { alarm: a.key.clone(), title, when, sound: a.sound.clone(), snooze: a.snooze };
        // (One that goes by his day rings at another hour on each.)
        if a.goes_by_his_day() {
            all.extend(a.ahead().filter(|(at, _)| *at > now).map(|(at, first)| ring(When::Once(at), title(at.time(), &format!("{} at {}", first.what, first.at.format("%H:%M"))))));
            continue;
        }
        let mut add = |when| all.push(ring(when, title(a.wake, "Alarm")));
        if a.repeat == "once" {
            if a.effective() > now {
                add(When::Once(a.effective()));
            }
            continue;
        }
        let days = crate::reminders::days_mask(&a.repeat).unwrap_or(127);
        let moved = |day: NaiveDate| a.shifted.filter(|to| day == a.date && *to != a.wake);
        // (He left that day out, there is no school, or the alarm stands at a later one already.)
        let quiet = |day: NaiveDate| day < a.date || a.skips.contains(&day) || a.quiet == Some(day);
        let ahead = || now.date().iter_days().take(AHEAD).filter(|day| days >> weekday(*day) & 1 == 1);
        // A day of the week with such a day among the next ones is named day by day; the others come back by the week.
        let apart = ahead().filter(|day| moved(*day).is_some() || quiet(*day) && day.and_time(a.wake) > now).fold(0, |apart, day| apart | 1u8 << weekday(day));
        if days & !apart != 0 {
            add(When::Weekly(a.wake, days & !apart));
        }
        for day in ahead().filter(|day| apart >> weekday(*day) & 1 == 1) {
            let at = day.and_time(moved(day).unwrap_or(a.wake));
            if at > now && (moved(day).is_some() || !quiet(day)) {
                add(When::Once(at));
            }
        }
    }
    all
}

/// When it rings next, as his phone shows it. (Inside the phone nobody moves the list on: its days may be over.)
fn next_of(a: &Alarm, now: NaiveDateTime) -> Option<NaiveDateTime> {
    if a.goes_by_his_day() {
        return a.ahead().map(|(at, _)| at).filter(|at| *at > now).min();
    }
    if a.repeat == "once" || a.effective() > now && a.quiet != Some(a.date) && !a.skips.contains(&a.date) {
        return Some(a.effective()).filter(|next| *next > now);
    }
    rings(std::slice::from_ref(a), now).iter().filter_map(|ring| match ring.when {
        When::Once(at) => Some(at),
        When::Weekly(time, days) => now.date().iter_days().take(8).filter(|day| days >> weekday(*day) & 1 == 1).map(|day| day.and_time(time)).find(|at| *at > now),
    }).min()
}

/// The next ones, one by one: what stands on his lock screen goes on by itself from one to the next, while the app sleeps.
fn coming(alarms: &[Alarm], now: NaiveDateTime) -> Vec<Value> {
    let mut all: Vec<(NaiveDateTime, &str, String)> = Vec::new();
    for a in alarms {
        for ring in rings(std::slice::from_ref(a), now) {
            let days = |time: NaiveTime, days: u8| now.date().iter_days().take(AHEAD).filter(move |day| days >> weekday(*day) & 1 == 1).map(move |day| day.and_time(time)).filter(|at| *at > now).collect();
            let at: Vec<NaiveDateTime> = match ring.when { When::Once(at) => vec![at], When::Weekly(time, on) => days(time, on) };
            let what = |at: NaiveDateTime| a.ahead().find(|(rings, _)| *rings == at).map_or_else(String::new, |(_, first)| format!("{} at {}", first.what, first.at.format("%H:%M")));
            all.extend(at.into_iter().map(|at| (at, a.label.as_str(), what(at))));
        }
    }
    all.sort_unstable();
    all.truncate(COMING);
    all.into_iter().map(|(at, name, what)| json!({ "at": at.format("%Y-%m-%dT%H:%M:%S").to_string(), "name": name, "what": what })).collect()
}

impl AlarmClock {
    /// The list as the other copy gets it: also what was switched off or went in the last two months.
    pub fn rows(&self) -> Vec<Value> {
        let db = self.db();
        let Ok(mut all) = db.prepare(&format!("SELECT {} FROM smart_alarms WHERE active = 1 OR changed > ?1", ROW.join(", "))) else { return Vec::new() };
        let read = |row: &rusqlite::Row| -> rusqlite::Result<Value> {
            let cell = |i| Ok::<Value, rusqlite::Error>(match row.get_ref(i)? {
                ValueRef::Integer(n) => json!(n),
                ValueRef::Text(text) => json!(String::from_utf8_lossy(text)),
                _ => Value::Null,
            });
            Ok(Value::Object(ROW.iter().enumerate().map(|(i, name)| Ok((name.to_string(), cell(i)?))).collect::<rusqlite::Result<_>>()?))
        };
        let since = Local::now().timestamp_millis() - Duration::days(60).num_milliseconds();
        all.query_map([since], read).map(|rows| rows.flatten().collect()).unwrap_or_default()
    }

    /// What the other copy has: of each alarm the newer state stands here then. Whether anything is new here.
    pub fn merge(&self, rows: &[Value]) -> bool {
        let db = self.db();
        let mut new = false;
        for row in rows.iter().take(500) {
            let text = |name: &str| row[name].as_str().unwrap_or("");
            let sound = NaiveTime::parse_from_str(text("wake"), "%H:%M").is_ok() && NaiveDate::parse_from_str(text("date"), "%Y-%m-%d").is_ok();
            let (key, Some(changed)) = (text("key"), row["changed"].as_i64()) else { continue };
            let here: Option<i64> = db.query_row("SELECT changed FROM smart_alarms WHERE key = ?1", [key], |r| r.get(0)).optional().ok().flatten();
            if !sound || key.is_empty() || here.is_some_and(|here| here >= changed) {
                continue;
            }
            // (An app of before this one knows nothing of the newest columns: what stands here stays then.)
            let names: Vec<&str> = ROW.into_iter().filter(|name| row.get(name).is_some()).collect();
            let cells = names.iter().map(|name| match &row[*name] {
                Value::String(text) => Sql::Text(text.chars().take(if *name == "plan" { 8000 } else { 400 }).collect()),
                Value::Number(n) => Sql::Integer(n.as_i64().unwrap_or(0)),
                _ => Sql::Null,
            });
            let marks = (1..=names.len()).map(|n| format!("?{n}")).collect::<Vec<_>>().join(", ");
            let order = if here.is_some() { format!("UPDATE smart_alarms SET ({}) = ({marks}) WHERE key = ?1", names.join(", ")) } else { format!("INSERT INTO smart_alarms ({}) VALUES ({marks})", names.join(", ")) };
            match db.execute(&order, rusqlite::params_from_iter(cells)) {
                Ok(_) => new = true,
                Err(e) => tracing::warn!("[ALARM] One from his phone could not be taken over: {e}"),
            }
        }
        new
    }

    /// What the app's page shows of his alarms, what the phone is to ring with, and what became of one without his doing.
    pub fn for_the_phone(&self) -> Value {
        let now = Local::now().naive_local();
        let all: Vec<Value> = (self.shown().iter())
            .map(|a| {
                let days = if a.repeat == "once" { 0 } else { crate::reminders::days_mask(&a.repeat).unwrap_or(127) };
                let next = if a.on { next_of(a, now) } else { None };
                // (One of a single day that is over is off, whoever has noticed. One that goes by his day waits for the next one in the holidays.)
                let on = a.on && (next.is_some() || a.goes_by_his_day());
                let moved = a.shifted.is_some_and(|to| to != a.wake) && next == Some(a.effective());
                let free = a.quiet.filter(|day| *day >= now.date());
                let first = a.ahead().find(|(at, _)| Some(*at) == next).map(|(_, first)| json!({ "what": first.what, "at": first.at.format("%H:%M").to_string() }));
                // (One that goes by his day shows the hour of its next ring.)
                let hour = next.filter(|_| a.goes_by_his_day()).map_or(a.wake, |next| next.time());
                json!({
                    "before": a.before, "counts": a.first, "first": first,
                    "key": a.key, "time": hour.format("%H:%M").to_string(), "days": (0..7).filter(|day| days >> day & 1 == 1).collect::<Vec<u8>>(), "repeat": if days == 0 { "once".into() } else { crate::reminders::repeat_label(days) },
                    "label": a.label, "on": on, "adjust": a.adjust, "sound": a.sound, "snooze": a.snooze, "music": a.playlist,
                    "next": next.map(|next| next.format("%Y-%m-%dT%H:%M:%S").to_string()), "day": next.map(|next| crate::smart_alarm::day_word(next.date(), now.date())),
                    "at": next.and_then(|next| next.and_local_timezone(Local).earliest()).map(|at| at.timestamp_millis()), "why": if moved { a.reason.clone() } else { free.map(|day| format!("no school {}", crate::smart_alarm::day_word(day, now.date()))).unwrap_or_default() },
                })
            })
            .collect();
        // (Switched off or cancelled by him, and not only over: one of them that sleeps on, on the phone, is not to ring again.)
        let gone: Vec<String> = {
            let db = self.db();
            let read = db.prepare("SELECT key FROM smart_alarms WHERE active = 0 AND (fired IS NULL OR fired < date) ORDER BY changed DESC LIMIT 40").and_then(|mut all| all.query_map([], |row| row.get(0)).map(|rows| rows.flatten().collect()));
            read.unwrap_or_default()
        };
        let set = self.list();
        json!({ "gone": gone, "alarms": all, "rings": rings(&set, now).iter().map(Ring::json).collect::<Vec<_>>(), "coming": coming(&set, now), "news": told() })
    }

    /// What Sir does on that page: "save" (a new one, or one he changed), "on", "off", "gone".
    pub fn by_hand(&self, what: &Value) -> Result<(), String> {
        let key = what["key"].as_str().unwrap_or("");
        let order = what["do"].as_str().unwrap_or("");
        let here = self.shown().into_iter().find(|a| a.key == key && !key.is_empty());
        let now = Local::now().naive_local();
        if order == "save" {
            // (So many minutes before the first thing of his day, and then it comes back on every day, or those he names. A page that knows
            // nothing of it leaves that as it is.)
            let before = what["before"].as_i64().map_or_else(|| here.as_ref().map_or(0, |a| a.before), |before| before.clamp(0, 720));
            let first = what["counts"].as_str().filter(|kind| matches!(*kind, "lesson" | "date" | "any")).or(here.as_ref().map(|a| a.first.as_str())).filter(|kind| !kind.is_empty()).unwrap_or("lesson").to_string();
            let wake = what["time"].as_str().and_then(|time| NaiveTime::parse_from_str(time, "%H:%M").ok()).or_else(|| (before > 0).then(|| NaiveTime::from_hms_opt(7, 0, 0)).flatten()).ok_or("That is no time of day.")?;
            let days = what["days"].as_array().into_iter().flatten().filter_map(Value::as_u64).filter(|day| *day < 7).fold(0, |days, day| days | 1u8 << day);
            let days = if days == 0 && before > 0 { 127 } else { days };
            let repeat = if days == 0 { "once".into() } else { crate::reminders::repeat_label(days) };
            let text = |name: &str| what[name].as_str().unwrap_or("").trim().chars().filter(|c| !c.is_control()).take(80).collect::<String>();
            // (The page names a new one itself: told twice, it is still one.)
            let id = match &here {
                Some(a) => a.id,
                None => {
                    let id = self.add(wake, "", &repeat, false, None, "")?.id;
                    if (8..=40).contains(&key.len()) && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
                        self.db().execute("UPDATE smart_alarms SET key = ?1 WHERE id = ?2", rusqlite::params![key, id]).map_err(|e| e.to_string())?;
                    }
                    id
                }
            };
            let values = rusqlite::params![wake.format("%H:%M").to_string(), repeat, text("label"), text("sound"), what["snooze"].as_i64().unwrap_or(9).clamp(0, 15), what["adjust"] == true && before == 0, first_date(wake, "", &repeat, now).to_string(), id, before, first];
            let done = self.db().execute("UPDATE smart_alarms SET wake = ?1, repeat = ?2, label = ?3, sound = ?4, snooze = ?5, adjust = ?6, date = ?7, shifted = NULL, reason = '', skips = '', quiet = NULL, active = 1, shown = 1, pc = 0, before = ?9, plan = CASE WHEN first = ?10 THEN plan ELSE '' END, first = ?10, fired = NULL WHERE id = ?8", values);
            return done.map(|_| ()).map_err(|e| e.to_string());
        }
        let a = here.ok_or("There is no such alarm any more.")?;
        let (on, shown) = match order {
            "on" => (1, 1),
            "off" => (0, 1),
            "gone" => (0, 0),
            _ => return Err("That is no order for an alarm.".into()),
        };
        // (Switched on again it rings the next time its hour comes.)
        let done = self.db().execute("UPDATE smart_alarms SET active = ?1, shown = ?2, date = ?3, shifted = NULL, reason = '', quiet = NULL WHERE id = ?4", rusqlite::params![on, shown, first_date(a.wake, "", &a.repeat, now).to_string(), a.id]);
        done.map(|_| ()).map_err(|e| e.to_string())
    }

    /// Whether one of his phones rings at its hour for it by itself, as far as it was heard of lately.
    pub fn rings_there(&self, a: &Alarm) -> bool {
        held().iter().any(|held| held["rings"].as_array().into_iter().flatten().any(|ring| ring["alarm"] == a.key.as_str() && rings_at(ring, a.effective())))
    }
}

/// What his phones hold, by their word of the last two days.
fn held() -> Vec<Value> {
    let since = (Local::now() - WORD).timestamp_millis();
    crate::kit::list(HELD).into_iter().map(|(_, held, _)| held).filter(|held| held["at"].as_i64().is_some_and(|at| at > since)).collect()
}

/// Whether that device holds any of them: it says by itself when it no longer rings.
pub fn rings_on(device: &str) -> bool {
    crate::kit::get(HELD, device).is_some_and(|held| held["rings"].as_array().is_some_and(|rings| !rings.is_empty()))
}

/// When one of his alarms rings next.
pub fn next_ring(clock: &AlarmClock) -> Option<NaiveDateTime> {
    let now = Local::now().naive_local();
    clock.list().iter().filter_map(|a| next_of(a, now)).min()
}

/// Inside the phone: what the PC said of them last counts here too, before anything is asked or changed.
pub fn joined(clock: &AlarmClock) {
    if crate::platform::inside() {
        let rows: Option<Vec<Value>> = std::fs::read(OF_THE_PC).ok().and_then(|rows| serde_json::from_slice(&rows).ok());
        if rows.is_some_and(|rows| clock.merge(&rows)) {
            info!("[ALARM] The PC's alarms are here too now");
        }
    }
}

/// Inside the phone: what has changed since `before` (`stamp`) goes to the PC as soon as it answers again.
fn noted(clock: &AlarmClock, before: (i64, i64)) {
    if crate::platform::inside() {
        let new: Vec<Value> = clock.rows().into_iter().filter(|row| row["changed"].as_i64().unwrap_or(0) > before.0).collect();
        crate::phone_self::note_alarms(&new);
    }
}

/// `/api/alarms`: the page asks (nothing in `what`), sets and changes, hands over the other copy's rows, or tells what the phone holds.
pub fn answers(tools: &ToolContext, what: &Value) -> Value {
    let clock = &tools.stark.features.alarm;
    joined(clock);
    let before = clock.stamp();
    let wrong = match what["do"].as_str().unwrap_or("") {
        "" => None,
        "rows" => {
            clock.merge(what["rows"].as_array().map_or(&[], Vec::as_slice));
            None
        }
        "holds" => {
            let device: String = what["device"].as_str().unwrap_or("").chars().filter(|c| c.is_alphanumeric()).take(40).collect();
            let rings: Vec<&Value> = what["rings"].as_array().into_iter().flatten().take(400).collect();
            crate::kit::put(HELD, &device, &json!({ "at": Local::now().timestamp_millis(), "rings": rings })).err()
        }
        _ => clock.by_hand(what).err(),
    };
    // (His other phone, and the one this came from where somebody else changed it.)
    if clock.stamp() != before {
        clock.by_his_day(tools.pim.calendar(), before.0);
        noted(clock, before);
        tell(tools);
    }
    // (The stamp first: what changes meanwhile then wakes the phone once more, and is not missed.)
    let stamp = stamp(clock);
    let mut answer = clock.for_the_phone();
    answer["rows"] = json!(clock.rows());
    answer["stamp"] = json!(stamp);
    answer["stop"] = json!(crate::smart_alarm::stop_said() > Local::now().timestamp_millis() - 60_000);
    answer["inside"] = json!(crate::platform::inside());
    answer["school"] = json!(tools.pim.config().missing(crate::pim_config::WEBUNTIS).is_none());
    answer["ahead"] = crate::smart_alarm_ahead::days_ahead(tools.pim.calendar());
    answer["blind"] = crate::smart_alarm_ahead::blind_for_the_phone(clock, tools);
    answer["listens"] = json!(crate::smart_alarm_ahead::may_ring(clock, tools).map(|at| at.format("%Y-%m-%dT%H:%M:%S").to_string()));
    // (What stands there is some hours old at most: in the holidays nobody else looks as far as to the first day of school.)
    if !crate::platform::inside() && !crate::platform::hands_off() {
        let tools = tools.clone();
        tokio::spawn(async move { crate::smart_alarm_ahead::reads_ahead(&tools).await });
    }
    answer["error"] = json!(wrong);
    answer
}

/// How the list stands, for the app to say what it knows (`waits`): another word for it after any change, also of one that was not the last
/// to be changed, and after any news.
fn stamp(clock: &AlarmClock) -> String {
    let news = told().last().and_then(|of| of["at"].as_i64()).unwrap_or(0);
    clock.db().query_row("SELECT coalesce(sum(changed), 0), count(*) FROM smart_alarms", [], |row| Ok(format!("{}.{}.{news}", row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))).unwrap_or_default()
}

/// The phone carries such a download right now (a count: he may have two).
static WAITS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Whether a phone waits for news of his alarms just now.
pub fn awaited() -> bool {
    WAITS.load(std::sync::atomic::Ordering::Acquire) > 0
}

/// An iPhone carries a download on while its app sleeps, and wakes the app once that is done. This one ends as soon as his alarms are others
/// than the app knows (`known`), or the one that rings there is to stop: so a lesson cancelled at night moves the alarm on a phone whose app
/// is closed, and "stop", said to the PC, reaches it. (Apple's own way to wake an app is for those who pay by the year.)
pub async fn waits<S: AsyncWrite + Unpin>(phone: &mut S, tools: &ToolContext, known: &str, allowed: impl Fn() -> bool) {
    // (Of this kind, for whoever stands between hands each byte on at once.)
    const HEAD: &[u8] = b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n";
    let clock = &tools.stark.features.alarm;
    let (begun, since) = (std::time::Instant::now(), Local::now().timestamp_millis());
    let mut stands = phone.write_all(HEAD).await.is_ok();
    WAITS.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
    info!("[ALARM] The phone waits for news of his alarms while its app sleeps");
    for look in 0u32.. {
        if !stands || stamp(clock) != known || crate::smart_alarm::stop_said() > since || begun.elapsed().as_secs() > 14 * 3600 {
            break;
        }
        // (A byte now and then, more often would cost the phone: whoever carries it takes a silent line for a dead one.)
        if look % 40 == 0 {
            stands = allowed() && phone.write_all(b":\n\n").await.is_ok() && phone.flush().await.is_ok();
        }
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    }
    WAITS.fetch_sub(1, std::sync::atomic::Ordering::AcqRel);
    info!("[ALARM] {}", if stands { "… and is woken" } else { "The phone waits no more" });
    let _ = phone.flush().await;
}

/// The alarms are others than before: the app is to look.
pub fn tell(tools: &ToolContext) {
    if tools.stark.phone.connected() {
        tools.stark.push_phone_action("alarms", &json!({}));
    }
}

/// What his phone is to tell him: an alarm became another one without his doing, a lesson was cancelled. The newest few, for its app may
/// sleep just then (`waits` wakes it).
pub fn news(tools: &ToolContext, text: &str) {
    let mut all = told();
    all.push(json!({ "at": Local::now().timestamp_millis(), "text": text }));
    let _ = crate::kit::put(NEWS, "last", &json!(all[all.len().saturating_sub(6)..]));
    tell(tools);
}

fn told() -> Vec<Value> {
    crate::kit::get(NEWS, "last").and_then(|all| all.as_array().cloned()).unwrap_or_default()
}

/// After an order about his alarms (`said`: the answer): the app gets them at once, where it runs. Where it does not, and his phone is to
/// ring, he hears that. `stopped`: the one that rings there is to fall silent.
pub async fn handed_on(tools: &ToolContext, before: (i64, i64), stopped: bool, said: Result<String, String>) -> Result<String, String> {
    let clock = &tools.stark.features.alarm;
    // (Asleep, its app is woken where the phone waits for that.)
    let wakes = awaited();
    let deaf = stopped && !tools.stark.phone.connected() && !wakes;
    if deaf && clock.stamp() == before {
        return Ok(crate::features::spoken("The app on the phone is asleep.", "It rings on your phone by itself, Sir, and I can't reach it just now."));
    }
    if clock.stamp() == before || crate::platform::in_test_session() {
        return said;
    }
    if crate::phone_link::said_there() || wakes {
        noted(clock, before);
        tell(tools);
        return said;
    }
    if deaf {
        return said.map(|said| format!("{said} It still rings on your phone, which I can't reach just now."));
    }
    let holds = held().iter().any(|held| held["rings"].as_array().is_some_and(|rings| !rings.is_empty()));
    let heard = crate::phone_link::send(&tools.stark, &json!({ "kind": "alarms" }), std::time::Duration::from_millis(2500)).await.is_ok_and(|said| said == HOLDS);
    if heard || !holds {
        return said;
    }
    said.map(|said| format!("{said} Your phone hears of it once the app there is open again."))
}

/// Whether it is time to look at the timetable for an alarm (its number, and when it rings): at once for a new one, then from the evening
/// before on, more often towards the morning.
pub fn looks_again(alarm: (i64, NaiveDateTime), left: Duration) -> bool {
    static LOOKED: std::sync::Mutex<Vec<((i64, NaiveDateTime), DateTime<Local>)>> = std::sync::Mutex::new(Vec::new());
    let (now, mut looked) = (Local::now(), lock(&LOOKED));
    let every = if left > Duration::hours(3) { Duration::minutes(20) } else { Duration::minutes(5) };
    if left > Duration::hours(14) || looked.iter().any(|(id, at)| *id == alarm && now - *at < every) {
        return false;
    }
    looked.retain(|(id, _)| id.0 != alarm.0);
    looked.push((alarm, now));
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(h: u32, m: u32) -> NaiveTime {
        NaiveTime::from_hms_opt(h, m, 0).unwrap()
    }

    /// A Monday in January, six in the evening.
    fn monday() -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2027, 1, 4).unwrap().and_time(at(18, 0))
    }

    fn alarm(wake: NaiveTime, repeat: &str, date: NaiveDate) -> Alarm {
        Alarm { id: 1, key: "k1".into(), wake, repeat: repeat.into(), adjust: true, playlist: None, date, shifted: None, reason: String::new(), fired: None, label: String::new(), sound: String::new(), snooze: 9, skips: Vec::new(), quiet: None, on: true, pc: false, before: 0, first: String::new(), plan: Vec::new() }
    }

    fn whens(a: &Alarm, now: NaiveDateTime) -> Vec<When> {
        rings(std::slice::from_ref(a), now).into_iter().map(|ring| ring.when).collect()
    }

    /// One for every weekday comes back by itself, week after week; on a day that differs the other days stay as they are, and that day of
    /// the week rings as before from the next week on, also while the app is not opened.
    #[test]
    fn a_day_that_differs_changes_that_day_alone() {
        let now = monday();
        let day = |n| now.date() + Duration::days(n);
        let plain = alarm(at(6, 45), "weekdays", day(1));
        assert_eq!(whens(&plain, now), [When::Weekly(at(6, 45), 0b11111)]);
        // Tomorrow's first lessons are cancelled: Tuesday at 8:25, and at 6:45 again in a week.
        let later = Alarm { shifted: Some(at(8, 25)), ..plain.clone() };
        let all = whens(&later, now);
        assert_eq!((all[0], all[1], all[2], all.len()), (When::Weekly(at(6, 45), 0b11101), When::Once(day(1).and_time(at(8, 25))), When::Once(day(8).and_time(at(6, 45))), 11));
        // Left out tomorrow (it stands at Wednesday already), or the Friday after next.
        let all = whens(&Alarm { date: day(2), ..plain.clone() }, now);
        assert!(all[0] == When::Weekly(at(6, 45), 0b11101) && all[1] == When::Once(day(8).and_time(at(6, 45))) && all.len() == 10, "{all:?}");
        // No school tomorrow, as far as is known: the same.
        assert_eq!(whens(&Alarm { quiet: Some(day(1)), ..plain.clone() }, now), all);
        assert_eq!(next_of(&Alarm { quiet: Some(day(1)), ..plain.clone() }, now), Some(day(2).and_time(at(6, 45))));
        let all = whens(&Alarm { skips: vec![day(11)], ..plain.clone() }, now);
        assert!(all[0] == When::Weekly(at(6, 45), 0b01111) && all[1] == When::Once(day(4).and_time(at(6, 45))) && !all.contains(&When::Once(day(11).and_time(at(6, 45)))), "{all:?}");
        // This morning's is over: that is no day left out. Nor is one that nobody has moved on for a week (a phone without the PC).
        assert_eq!(whens(&Alarm { date: day(-7), ..plain.clone() }, now), [When::Weekly(at(6, 45), 0b11111)]);
        assert_eq!(next_of(&Alarm { date: day(-7), ..plain.clone() }, now), Some(day(1).and_time(at(6, 45))));
        // One of a single day rings once, and no more when that is over; one with music too, since the PC may be off.
        assert_eq!(whens(&alarm(at(7, 0), "once", day(1)), now), [When::Once(day(1).and_time(at(7, 0)))]);
        assert!(whens(&alarm(at(7, 0), "once", day(0)), now).is_empty() && next_of(&alarm(at(7, 0), "once", day(0)), now).is_none());
        assert_eq!(whens(&Alarm { playlist: Some("JaysRock".into()), ..plain.clone() }, now), [When::Weekly(at(6, 45), 0b11111)]);
    }

    /// One that goes by his day rings at another hour on each; his lock screen gets all that come in their order.
    #[test]
    fn one_that_goes_by_his_day_is_named_day_by_day() {
        let now = monday();
        let day = |n| now.date() + Duration::days(n);
        let first = |n, h, m, what: &str| crate::smart_alarm_ahead::First { at: day(n).and_time(at(h, m)), what: what.into(), lesson: true };
        let a = Alarm { before: 75, first: "lesson".into(), plan: vec![first(0, 7, 50, "Maths"), first(1, 9, 45, "Physics"), first(2, 13, 30, "Sports"), first(5, 10, 0, "Match")], ..alarm(at(8, 30), "weekdays", day(1)) };
        let all = rings(std::slice::from_ref(&a), now);
        assert_eq!(all.iter().map(|ring| (ring.when, ring.title.as_str())).collect::<Vec<_>>(), [(When::Once(day(1).and_time(at(8, 30))), "Good morning, Sir"), (When::Once(day(2).and_time(at(12, 15))), "Sports at 13:30")]);
        assert_eq!((next_of(&a, now), next_of(&a, now + Duration::days(4))), (Some(day(1).and_time(at(8, 30))), None));
        let gym = Alarm { key: "k2".into(), label: "Gym".into(), ..alarm(at(18, 30), "every Monday", day(0)) };
        let all = coming(&[a, gym], now);
        assert_eq!(all[..3], [json!({ "at": "2027-01-04T18:30:00", "name": "Gym", "what": "" }), json!({ "at": "2027-01-05T08:30:00", "name": "", "what": "Physics at 09:45" }), json!({ "at": "2027-01-06T12:15:00", "name": "", "what": "Sports at 13:30" })]);
        assert_eq!((all.len(), all[3]["at"].as_str()), (12, Some("2027-01-11T18:30:00")));
    }

    /// What is the same has the same name on the phone, and is left alone there; what differs in anything has another.
    #[test]
    fn what_stays_as_it_is_keeps_its_name() {
        let now = monday();
        let plain = alarm(at(6, 45), "weekdays", now.date() + Duration::days(1));
        let id = |a: &Alarm, now| rings(std::slice::from_ref(a), now)[0].id();
        assert_eq!(id(&plain, now), id(&plain, now + Duration::days(20)));
        for other in [Alarm { sound: "Radar.caf".into(), ..plain.clone() }, Alarm { snooze: 5, ..plain.clone() }, Alarm { label: "School".into(), ..plain.clone() }, Alarm { wake: at(6, 46), ..plain.clone() }, Alarm { key: "k2".into(), ..plain.clone() }] {
            assert_ne!(id(&other, now), id(&plain, now), "{other:?}");
        }
        let ring = rings(std::slice::from_ref(&plain), now)[0].json();
        assert!(rings_at(&ring, (now.date() + Duration::days(3)).and_time(at(6, 45))) && !rings_at(&ring, (now.date() + Duration::days(5)).and_time(at(6, 45))) && !rings_at(&ring, now));
        assert_eq!((ring["time"].clone(), ring["days"].clone(), ring["title"].clone()), (json!("06:45"), json!([0, 1, 2, 3, 4]), json!("Good morning, Sir")));
    }

    /// The PC's list and the phone's become one: new ones come along, of each the later change counts, and what went stays gone.
    #[test]
    fn two_lists_become_one() {
        let _kit = crate::kit::test_lock();
        let (pc, phone) = (AlarmClock::in_memory(), AlarmClock::in_memory());
        let set = |clock: &AlarmClock, what: Value| clock.by_hand(&what).unwrap();
        let is = |clock: &AlarmClock| clock.shown().into_iter().map(|a| (a.wake, a.repeat, a.label, a.on)).collect::<Vec<_>>();
        let meet = || {
            pc.merge(&phone.rows());
            phone.merge(&pc.rows());
            assert_eq!(is(&pc), is(&phone));
        };
        set(&pc, json!({ "do": "save", "time": "06:45", "days": [0, 1, 2, 3, 4], "label": "School", "snooze": 5, "adjust": true }));
        set(&phone, json!({ "do": "save", "time": "09:30", "days": [] }));
        meet();
        assert_eq!(is(&pc), [(at(6, 45), "every weekday".into(), "School".into(), true), (at(9, 30), "once".into(), String::new(), true)]);
        assert!(!pc.merge(&phone.rows()), "nothing is new any more");
        // Changed on the phone, then on the PC: the PC's counts. Switched off there: it stays on the list, and does not ring.
        let key = pc.shown()[0].key.clone();
        set(&phone, json!({ "do": "save", "key": key, "time": "07:00", "days": [0, 1, 2, 3, 4], "label": "School" }));
        std::thread::sleep(std::time::Duration::from_millis(20));
        set(&pc, json!({ "do": "save", "key": key, "time": "07:10", "days": [0, 1, 2, 3, 4], "label": "School" }));
        meet();
        assert_eq!(is(&phone)[0].0, at(7, 10));
        set(&phone, json!({ "do": "off", "key": key }));
        meet();
        assert!(!is(&pc)[0].3 && pc.list().len() == 1);
        set(&pc, json!({ "do": "on", "key": key }));
        meet();
        // Gone is gone in both; a page that tells a new one twice makes one.
        set(&pc, json!({ "do": "gone", "key": key }));
        meet();
        assert_eq!(is(&phone).len(), 1);
        for _ in 0..2 {
            set(&phone, json!({ "do": "save", "key": "a1b2c3d4-0000-4000-8000-000000000001", "time": "18:00", "days": [1] }));
        }
        meet();
        assert_eq!(is(&pc).len(), 2);
        // An app of before 3.136 knows nothing of an alarm that goes by his day: what it changes leaves that as it is.
        set(&pc, json!({ "do": "save", "key": "a1b2c3d4-0000-4000-8000-000000000002", "before": 75, "counts": "any", "days": [0, 1] }));
        let old = pc.rows().into_iter().filter(|row| row["before"] == 75).map(|mut row| {
            ["before", "first", "plan"].iter().for_each(|name| _ = row.as_object_mut().unwrap().remove(*name));
            (row["label"], row["changed"]) = (json!("Up"), json!(row["changed"].as_i64().unwrap() + 1));
            row
        });
        assert!(pc.merge(&old.collect::<Vec<_>>()));
        assert!(pc.list().iter().any(|a| a.label == "Up" && a.before == 75 && a.first == "any"));
        // What is no alarm is none.
        assert!(!pc.merge(&[json!({}), json!({ "key": "x", "changed": 1, "wake": "25:00", "date": "2027-01-04" }), json!("x")]));
        for bad in [json!({ "do": "save", "time": "25:00" }), json!({ "do": "on", "key": "x" }), json!({ "do": "on" }), json!({ "do": "dance", "key": key })] {
            assert!(pc.by_hand(&bad).is_err(), "{bad}");
        }
    }

    /// The sleeping phone is woken by any change, also where the alarm that moved is not the one he touched last.
    #[test]
    fn the_list_has_another_word_for_it_after_any_change() {
        let clock = AlarmClock::in_memory();
        let school = clock.add(at(6, 45), "", "weekdays", true, None, "").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        clock.add(at(18, 0), "", "once", false, None, "Gym").unwrap();
        let (word, last) = (stamp(&clock), clock.stamp());
        assert_eq!(stamp(&clock), word);
        clock.set_shift(school.id, Some(at(8, 25)), "Maths cancelled");
        assert!(stamp(&clock) != word && clock.stamp() == last);
    }

    /// What the clock does by itself counts less than what he did, however early that was: the alarm he moved on the phone at night, while the
    /// PC was off, stays moved though the PC lets the old hour pass in the morning. And "undo that" at the PC leaves alone what came from
    /// his phone since.
    #[test]
    fn what_he_did_counts_more_than_bookkeeping() {
        let _kit = crate::kit::test_lock();
        let (pc, phone) = (AlarmClock::in_memory(), AlarmClock::in_memory());
        pc.by_hand(&json!({ "do": "save", "time": "06:45", "days": [0, 1, 2, 3, 4, 5, 6] })).unwrap();
        phone.merge(&pc.rows());
        let key = pc.list()[0].key.clone();
        std::thread::sleep(std::time::Duration::from_millis(20));
        phone.by_hand(&json!({ "do": "save", "key": key, "time": "06:00", "days": [0, 1, 2, 3, 4, 5, 6] })).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        let a = pc.list().remove(0);
        (0..3).for_each(|_| pc.advance(&a));
        assert!(!phone.merge(&pc.rows()), "the PC's bookkeeping is no news for the phone");
        assert!(pc.merge(&phone.rows()) && pc.list()[0].wake == at(6, 0));
        // At the PC one is set by word, then one comes from the phone, then "undo that".
        pc.keep();
        pc.add(at(9, 0), "", "once", false, None, "").unwrap();
        pc.order_ends();
        std::thread::sleep(std::time::Duration::from_millis(20));
        phone.by_hand(&json!({ "do": "save", "time": "05:30", "days": [] })).unwrap();
        pc.merge(&phone.rows());
        pc.bring_back().unwrap();
        assert_eq!(pc.list().iter().map(|a| a.wake).collect::<std::collections::BTreeSet<_>>(), [at(5, 30), at(6, 0)].into());
    }

    /// Lists of before this version have the same alarms under the same names, and a day he had left out stays left out.
    #[test]
    fn an_older_list_is_joined_with_itself() {
        let old = || {
            let conn = rusqlite::Connection::open_in_memory().unwrap();
            conn.execute_batch("CREATE TABLE kit_store (kind TEXT, key TEXT, value TEXT, at TEXT, PRIMARY KEY (kind, key)); INSERT INTO kit_store VALUES ('alarm_skipped', '1 2030-01-11', 'true', ''), ('alarm_skipped', '1 2030-01-14', 'true', ''), ('note', '1', 'x', '');
                CREATE TABLE smart_alarms (id INTEGER PRIMARY KEY, wake TEXT NOT NULL, repeat TEXT NOT NULL DEFAULT 'once', adjust INTEGER NOT NULL DEFAULT 1, playlist TEXT, active INTEGER NOT NULL DEFAULT 1, date TEXT NOT NULL, shifted TEXT, reason TEXT NOT NULL DEFAULT '', fired TEXT);
                INSERT INTO smart_alarms (wake, repeat, date) VALUES ('06:30', 'weekdays', '2030-01-07'), ('10:00', 'once', '2030-01-08');").unwrap();
            AlarmClock::init(conn).unwrap()
        };
        let (pc, phone) = (old(), old());
        assert!(!pc.merge(&phone.rows()) && pc.list().len() == 2);
        let day = |d| NaiveDate::from_ymd_opt(2030, 1, d).unwrap();
        assert_eq!(pc.list()[0].skips, [day(11), day(14)]);
        assert!(!pc.list()[0].pc || pc.list()[0].quiet.is_none());
    }

    /// What his phone rings with does not ring on the PC too; what it has not got does.
    #[test]
    fn what_the_phone_holds_rings_there_alone() {
        let _kit = crate::kit::test_lock();
        let clock = AlarmClock::in_memory();
        clock.by_hand(&json!({ "do": "save", "time": "06:45", "days": [0, 1, 2, 3, 4, 5, 6] })).unwrap();
        let a = clock.list().remove(0);
        assert!(!clock.rings_there(&a));
        let holds = |rings: Value, hours: i64| crate::kit::put(HELD, "iPhone", &json!({ "at": (Local::now() - Duration::hours(hours)).timestamp_millis(), "rings": rings })).unwrap();
        let all = clock.for_the_phone()["rings"].clone();
        holds(all.clone(), 0);
        assert!(clock.rings_there(&a));
        // (Not heard of for two days: the PC rings too, whatever it said then.)
        holds(all, 50);
        assert!(!clock.rings_there(&a));
        // It was named day by day when the phone looked last, and comes back by the week since: it is the same ring.
        holds(json!([{ "id": "x", "alarm": a.key, "at": a.effective().format("%Y-%m-%dT%H:%M:%S").to_string() }]), 1);
        assert!(clock.rings_there(&a));
        // Moved since, and the phone has not heard of it.
        assert!(!clock.rings_there(&Alarm { shifted: Some(at(8, 0)), ..a.clone() }));
        crate::kit::clear(HELD);
    }

    /// The timetable is looked at from the evening before on, not every twenty seconds.
    #[test]
    fn the_timetable_is_looked_at_now_and_then() {
        let (one, other) = ((-7, monday()), (-8, monday()));
        assert!(!looks_again(one, Duration::hours(20)));
        assert!(looks_again(one, Duration::hours(12)));
        assert!(!looks_again(one, Duration::hours(12)));
        assert!(looks_again(other, Duration::minutes(10)));
        // (Set to another hour: that one is new.)
        assert!(looks_again((-7, monday() + Duration::hours(1)), Duration::hours(13)) && !looks_again(other, Duration::minutes(10)));
    }
}
