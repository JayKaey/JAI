//! The alarm that goes by his day: it rings so long before the first lesson that is held, before the first appointment, or before
//! whichever comes first, every day anew. What the days ahead begin with comes out of the timetable as it was read last
//! (`phone_self::keep`, `reads`) and out of his calendar. Each such alarm carries its own copy of that (`Alarm::plan`), so a phone rings rightly
//! also while the PC is off.

use crate::calendar_client::CalendarStore;
use crate::features::{spoken, str_arg};
use crate::reminders::{days_mask, repeat_label, spoken_duration};
use crate::smart_alarm::{day_word, Alarm, AlarmClock};
use crate::stark::StarkEvent;
use crate::tools::ToolContext;
use crate::webuntis_client::{Lesson, LessonStatus};
use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, NaiveDateTime, NaiveTime, Timelike};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::Instant;
use tracing::info;

/// So many days ahead are worked out: so long a phone rings rightly without having heard of the PC.
const AHEAD: usize = 21;
/// Where such an alarm stands while nothing is known that it could ring before.
pub const NEVER: NaiveDate = NaiveDate::from_ymd_opt(9999, 12, 31).unwrap();

/// So early on a day of school whose lessons nobody knows he may have to get up.
const DAWN: NaiveTime = NaiveTime::from_hms_opt(6, 0, 0).unwrap();
/// … and what he is told at this hour of the evening before.
const EVENING: NaiveTime = NaiveTime::from_hms_opt(19, 0, 0).unwrap();
const UNKNOWN: &str = "I can't see yet when your lessons begin tomorrow. As it stands, no alarm rings for them.";

/// So often in a row the timetable could not be read.
static FAILED: AtomicU32 = AtomicU32::new(0);

/// What a day begins with: when, what it is, and whether that is a lesson.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct First {
    pub at: NaiveDateTime,
    pub what: String,
    #[serde(default)]
    pub lesson: bool,
}

/// The days of which the timetable says what they begin with (None: no lesson is held).
type Timetable = BTreeMap<NaiveDate, Option<First>>;

/// … out of what was read of it last: each day, when that was, and its lessons. A day without any counts as free only where the same
/// reading had lessons on other days: an empty answer may be no answer, and he would sleep through school.
fn by_timetable(read: &[(NaiveDate, DateTime<Local>, Vec<Lesson>)], from: NaiveDate, holiday: impl Fn(NaiveDate) -> bool) -> Timetable {
    let of = |day: NaiveDate| {
        if holiday(day) {
            return Some((day, None));
        }
        let (_, when, lessons) = read.iter().find(|(one, ..)| *one == day)?;
        let known = !lessons.is_empty() || read.iter().any(|(_, at, others)| at == when && !others.is_empty());
        let first = lessons.iter().filter(|lesson| lesson.status != LessonStatus::Cancelled).min_by_key(|lesson| lesson.start);
        known.then(|| (day, first.map(|lesson| First { at: day.and_time(lesson.start), what: lesson.display_subject(), lesson: true })))
    };
    from.iter_days().take(AHEAD).filter_map(of).collect()
}

fn timetable(from: NaiveDate) -> Timetable {
    let holidays = crate::webuntis_client::known_holidays();
    by_timetable(&read(), from, |day| crate::webuntis_client::holiday_on(&holidays, day).is_some())
}

/// The timetable as it was read last, and when that was.
fn read() -> Vec<(NaiveDate, DateTime<Local>, Vec<Lesson>)> {
    let fresh = Local::now() - Duration::days(14);
    let days = crate::phone_self::all_kept("lessons").into_iter().filter(|(_, at, _)| *at > fresh);
    days.filter_map(|(day, at, lessons)| Some((day.parse().ok()?, at, serde_json::from_value(lessons).ok()?))).collect()
}

/// The first appointment of each day that has one. (One for the whole day has no hour to get up for.)
fn by_calendar(calendar: &CalendarStore, from: NaiveDate) -> Vec<First> {
    let to = from + Duration::days(AHEAD as i64);
    let entries = calendar.events_between(from.and_time(NaiveTime::MIN), to.and_time(NaiveTime::MIN)).into_iter();
    // (To the minute, as an alarm is kept.)
    let minute = |at: NaiveDateTime| at - Duration::seconds(i64::from(at.second()));
    let mut all: Vec<First> = entries.filter(|entry| !entry.all_day && entry.start.date() >= from).map(|entry| First { at: minute(entry.start), what: entry.title, lesson: false }).collect();
    all.sort_by_key(|first| first.at);
    all.dedup_by_key(|first| first.at.date());
    all
}

/// What counts for an alarm of that kind ("lesson", "date", "any"), day by day. `had`: what it went by up to now, whose lessons go on to count
/// on the days of which the timetable says nothing.
fn plan(kind: &str, lessons: &Timetable, dates: &[First], had: &[First], from: NaiveDate) -> Vec<First> {
    let on = |day: NaiveDate| {
        let of = |all: &[First]| all.iter().find(|first| first.at.date() == day).cloned();
        let lesson = if kind == "date" { None } else { lessons.get(&day).cloned().unwrap_or_else(|| of(had).filter(|first| first.lesson)) };
        let date = if kind == "lesson" { None } else { of(dates) };
        lesson.into_iter().chain(date).min_by_key(|first| first.at)
    };
    from.iter_days().take(AHEAD).filter_map(on).collect()
}

/// "your first lesson", as he says what such an alarm rings before.
pub fn named(kind: &str) -> &'static str {
    match kind {
        "date" => "your first appointment",
        "any" => "your first lesson or appointment",
        _ => "your first lesson",
    }
}

impl Alarm {
    /// Whether it rings before the first thing of a day, and not at an hour of its own.
    pub fn goes_by_his_day(&self) -> bool {
        self.before > 0
    }

    /// When it rings on the days ahead that count, and before what. (Not twice on one day, whatever becomes of that day's lessons after it
    /// rang; and never, where it was given an hour of its own again.)
    pub fn ahead(&self) -> impl Iterator<Item = (NaiveDateTime, &First)> {
        let days = days_mask(&self.repeat).unwrap_or(127);
        let rings = |first: &First| {
            let at = first.at - Duration::minutes(self.before);
            self.shifted.filter(|_| at.date() == self.date).map_or(at, |at| self.date.and_time(at))
        };
        let counts = move |(at, first): &(NaiveDateTime, &First)| {
            let day = first.at.date();
            self.goes_by_his_day() && days >> day.weekday().num_days_from_monday() & 1 == 1 && !self.skips.contains(&at.date()) && self.fired.is_none_or(|rang| day > rang)
        };
        self.plan.iter().map(move |first| (rings(first), first)).filter(counts)
    }

    /// The days of school ahead on which one that goes by his lessons stays silent, whatever is held: nothing is known of them, or its plan
    /// has not heard of it yet. (Many a school shows its timetable only a week or two ahead. `known`: that timetable.)
    fn blind(&self, known: &Timetable, now: NaiveDateTime) -> Vec<NaiveDate> {
        let days = if self.goes_by_his_day() && self.first != "date" { days_mask(&self.repeat).unwrap_or(127) & 31 } else { 0 };
        let open = |day: &NaiveDate| {
            days >> day.weekday().num_days_from_monday() & 1 == 1
                && day.and_time(DAWN) > now
                && !matches!(known.get(day), Some(None))
                && !self.skips.contains(day)
                && !self.plan.iter().any(|first| first.at.date() == *day && (first.lesson || known.contains_key(day)))
        };
        now.date().iter_days().take(AHEAD).filter(open).collect()
    }

    /// "1 hour and 15 minutes before your first lesson".
    pub fn rule(&self) -> String {
        format!("{} before {}", spoken_duration(self.before * 60), named(&self.first))
    }
}

/// The alarm as it stands once it goes by its plan: at the next moment it rings at, or at none.
pub(crate) fn placed(a: Alarm, now: NaiveDateTime) -> Alarm {
    let next = a.ahead().filter(|(at, _)| *at > now).min_by_key(|(at, _)| *at).map(|(at, first)| (at, format!("{} at {}", first.what, first.at.format("%H:%M"))));
    match next {
        // (Put off to another minute of that day, it keeps that.)
        Some((at, reason)) if a.shifted.is_some() && at == a.effective() => Alarm { reason, ..a },
        Some((at, reason)) => Alarm { date: at.date(), wake: at.time(), shifted: None, reason, ..a },
        None => Alarm { date: NEVER, shifted: None, reason: String::new(), ..a },
    }
}

/// The next full minute but one: what rings at once rings then.
fn soon(now: NaiveDateTime) -> NaiveTime {
    let at = now + Duration::seconds(149);
    (at - Duration::seconds(i64::from(at.second()))).time()
}

/// It rang, or its hour went by: it stands at the next day that has something.
fn gone_on(a: &Alarm, now: NaiveDateTime) -> Alarm {
    let due = a.effective();
    let rang = a.ahead().find(|(at, _)| *at == due).map_or(a.date, |(_, first)| first.at.date());
    placed(Alarm { fired: Some(rang), shifted: None, ..a.clone() }, now)
}

/// The same, by another plan. One whose hour has come stays where it is: it rings first. The lesson today begins with may have come forward, or
/// be held after all, and the hour for it is over by now: then it rings at once. (`by_him`: he changed this alarm himself, and nothing rings at
/// once for that; nor for an appointment he writes down, which leaves the ring of today where it stood, nor where that hour was over already
/// when the alarm was set.)
fn moved(was: &Alarm, plan: Vec<First>, by_him: bool, now: NaiveDateTime) -> Alarm {
    let due = was.effective();
    if due <= now {
        return was.clone();
    }
    let mut a = Alarm { plan, shifted: None, ..was.clone() };
    let today = |due: NaiveDateTime| due.date() == now.date();
    let over = a.ahead().find(|(at, first)| today(*at) && *at <= now && first.at > now).map(|(_, first)| first);
    let passed = a.ahead().any(|(at, first)| today(first.at) && at <= now);
    let at_once = match over {
        // (It is about to, already.)
        Some(_) if was.shifted.is_some() && today(due) => Some(due.time()),
        Some(first) if first.lesson && !by_him && !was.plan.iter().any(|known| known.at == first.at) => Some(soon(now)),
        _ if passed && today(due) && !by_him => Some(due.time()),
        _ => None,
    };
    if at_once.is_some() {
        (a.date, a.shifted) = (now.date(), at_once);
    }
    placed(a, now)
}

/// What he tells of an alarm that rings at another time than he knew, or not at all: of the next one alone.
fn told(was: &Alarm, is: &Alarm, now: NaiveDateTime) -> Option<String> {
    let (old, new) = (was.effective(), is.effective());
    if was.plan.is_empty() || old == new || old <= now || old.min(new) - now > Duration::hours(36) {
        return None;
    }
    let (day, at) = (|at: NaiveDateTime| day_word(at.date(), now.date()), |at: NaiveDateTime| at.format("%H:%M").to_string());
    Some(if old.date() == new.date() {
        format!("Your alarm rings at {} {} instead of {}: the first thing is {}.", at(new), day(new), at(old), is.reason)
    } else if new < old {
        format!("Your alarm rings at {} {}: the first thing is {}.", at(new), day(new), is.reason)
    } else {
        let none = match is.first.as_str() {
            "date" => "there is no appointment then",
            "any" => "there is neither a lesson nor an appointment then",
            _ => "no lesson is held then",
        };
        format!("Your {} alarm doesn't ring {}: {none}.", at(old), day(old))
    })
}

/// Inside the phone, without the PC: what the PC knew last goes on to count, for the copies of the timetable and the calendar there are older;
/// and so does what he has written down there himself since (`dates`), where it comes earlier. None: nothing of that is ahead any more.
fn on_the_way(was: &Alarm, dates: &[First], now: NaiveDateTime) -> Option<Vec<First>> {
    was.plan.iter().any(|first| first.at > now).then(|| {
        let mut all: Vec<First> = was.plan.iter().filter(|first| !first.lesson).chain(dates).cloned().collect();
        all.sort_by_key(|first| first.at);
        all.dedup_by_key(|first| first.at.date());
        plan(&was.first, &Timetable::new(), &all, &was.plan, now.date())
    })
}

impl AlarmClock {
    /// Keeps where such an alarm stands now. (What the timetable moves is bookkeeping, `changed + 1`, as in `AlarmClock::advance`.)
    fn stands_at(&self, a: &Alarm) {
        let (time, plan) = (|at: NaiveTime| at.format("%H:%M").to_string(), serde_json::to_string(&a.plan).unwrap_or_default());
        let skips: Vec<String> = a.skips.iter().filter(|day| **day >= Local::now().date_naive()).map(|day| day.to_string()).collect();
        let values = rusqlite::params![plan, a.date.to_string(), time(a.wake), a.shifted.map(time), a.reason, a.fired.map(|day| day.to_string()), a.id, skips.join(" ")];
        if let Err(e) = self.db().execute("UPDATE smart_alarms SET plan = ?1, date = ?2, wake = ?3, shifted = ?4, reason = ?5, fired = ?6, skips = ?8, quiet = NULL, changed = changed + 1 WHERE id = ?7", values) {
            tracing::warn!("[ALARM] {e}");
        }
    }

    /// It rang, or its hour went by: on to the next day that has something.
    pub(crate) fn goes_on_ahead(&self, a: &Alarm) {
        self.stands_at(&gone_on(a, Local::now().naive_local()));
    }

    /// Every alarm that goes by his day is put where it belongs by what is known now: those that stand elsewhere since, before and after.
    /// `since`: the ones that were changed after that (`AlarmClock::stamp`) he has just changed himself.
    pub(crate) fn by_his_day(&self, calendar: &CalendarStore, since: i64) -> Vec<(Alarm, Alarm)> {
        let all: Vec<Alarm> = self.list().into_iter().filter(Alarm::goes_by_his_day).collect();
        if all.is_empty() {
            return Vec::new();
        }
        let his: Vec<i64> = {
            let db = self.db();
            let read = db.prepare("SELECT id FROM smart_alarms WHERE changed > ?1").and_then(|mut all| all.query_map([since], |row| row.get(0)).map(|rows| rows.flatten().collect()));
            read.unwrap_or_default()
        };
        let now = Local::now().naive_local();
        let (lessons, dates) = (timetable(now.date()), by_calendar(calendar, now.date()));
        let mut changed = Vec::new();
        for was in all {
            let kept = if crate::platform::inside() { on_the_way(&was, &dates, now) } else { None };
            let plan = kept.unwrap_or_else(|| plan(&was.first, &lessons, &dates, &was.plan, now.date()));
            let is = moved(&was, plan, his.contains(&was.id), now);
            if is != was {
                self.stands_at(&is);
                changed.push((was, is));
            }
        }
        changed
    }

    /// The alarm of that kind for those days from now on (`days`: those he named). One there is already becomes it, whatever it is called (where
    /// he names none), also one that goes by lessons and appointments alike, or he would be woken twice; one that rings on other days too keeps those: "every Monday 90 minutes
    /// before" leaves the rest of the week as it is.
    fn for_days(&self, kind: &str, label: &str, days: Option<u8>, playlist: Option<&str>) -> Result<i64, String> {
        let same: Vec<Alarm> = self.list().into_iter().filter(|a| a.goes_by_his_day() && (label.is_empty() || a.label == label) && (a.first == kind || a.first == "any" || kind == "any")).collect();
        let on = |a: &Alarm| days_mask(&a.repeat).unwrap_or(127);
        let days = days.or(if let [one] = &same[..] { Some(on(one)) } else { None }).unwrap_or(if kind == "lesson" { 31 } else { 127 });
        let set = |id: i64, days: u8, active: bool| self.db().execute("UPDATE smart_alarms SET repeat = ?1, active = ?2 WHERE id = ?3", rusqlite::params![repeat_label(days), active, id]).map_err(|e| e.to_string());
        let mut id = None;
        for a in &same {
            let rest = on(a) & !days;
            if rest == on(a) {
                continue;
            }
            if rest != 0 {
                set(a.id, rest, true)?;
            } else if id.is_none() {
                set(a.id, days, true)?;
                id = Some(a.id);
            } else {
                set(a.id, on(a), false)?;
            }
        }
        match id {
            Some(id) => Ok(id),
            None => Ok(self.add(NaiveTime::from_hms_opt(7, 0, 0).unwrap_or_default(), "", &repeat_label(days), false, playlist, label)?.id),
        }
    }

    /// "Always wake me an hour before my first lesson."
    pub(crate) fn rings_before(&self, tools: &ToolContext, args: &Value) -> Result<String, String> {
        let since = self.stamp().0;
        let before = args["minutes_before_first_lesson"].as_f64().map_or(60, |minutes| minutes.round() as i64).clamp(1, 720);
        let counts = str_arg(args, &["counts"]).unwrap_or("lessons").to_lowercase();
        let kind = if counts.contains("any") || counts.contains("both") || counts.contains("lesson") && counts.contains("appointment") { "any" } else if counts.contains("appointment") { "date" } else { "lesson" };
        if let Some(why) = tools.pim.config().missing(crate::pim_config::WEBUNTIS).filter(|_| kind == "lesson" && read().is_empty()) {
            return Err(why);
        }
        let days = str_arg(args, &["repeat"]).filter(|said| *said != "once").and_then(days_mask);
        let id = self.for_days(kind, str_arg(args, &["label"]).unwrap_or("").trim(), days, str_arg(args, &["playlist_name", "playlist"]))?;
        self.db().execute("UPDATE smart_alarms SET before = ?1, first = ?2, adjust = 0, fired = NULL WHERE id = ?3", rusqlite::params![before, kind, id]).map_err(|e| e.to_string())?;
        self.was_set(id);
        self.by_his_day(tools.pim.calendar(), since);
        let a = self.list().into_iter().find(|a| a.id == id).ok_or("The alarm could not be kept.")?;
        tools.stark.pulse(&["brain", "alarm", "webuntis"], false);
        Ok(said(&a))
    }

    /// So many minutes before, from now on.
    pub(crate) fn spans(&self, a: &Alarm, before: i64, calendar: &CalendarStore) -> Option<String> {
        let since = self.stamp().0;
        self.db().execute("UPDATE smart_alarms SET before = ?1 WHERE id = ?2", rusqlite::params![before.clamp(1, 720), a.id]).ok()?;
        self.was_set(a.id);
        self.by_his_day(calendar, since);
        Some(said(&self.list().into_iter().find(|one| one.id == a.id)?))
    }
}

/// Those days for all his alarms (`Alarm::blind`); none where there is no timetable to go by.
fn blind(clock: &AlarmClock, tools: &ToolContext, now: NaiveDateTime) -> BTreeSet<NaiveDate> {
    let school = crate::platform::inside() || tools.pim.config().missing(crate::pim_config::WEBUNTIS).is_none();
    if !school || crate::phone_self::all_kept("lessons").is_empty() {
        return BTreeSet::new();
    }
    let known = timetable(now.date());
    clock.list().iter().flat_map(|a| a.blind(&known, now)).collect()
}

/// … for the phone: what it says by itself on the evening before each, should no news of it come. (The PC may be off by then.)
pub fn blind_for_the_phone(clock: &AlarmClock, tools: &ToolContext) -> Value {
    let told = |day: &NaiveDate| (*day - Duration::days(1)).and_time(EVENING).format("%Y-%m-%dT%H:%M:%S").to_string();
    json!({ "told": blind(clock, tools, Local::now().naive_local()).iter().map(told).collect::<Vec<_>>(), "says": UNKNOWN })
}

/// The first moment one of his alarms may ring at, whatever is known now: a lesson that was cancelled may be held after all, and a day nobody
/// knows yet may begin early. Before it a phone listens for news, as it does before a ring.
pub fn may_ring(clock: &AlarmClock, tools: &ToolContext) -> Option<NaiveDateTime> {
    let now = Local::now().naive_local();
    earliest(&clock.list(), blind(clock, tools, now).first().copied(), &begins(), now)
}

fn earliest(alarms: &[Alarm], unknown: Option<NaiveDate>, lessons: &[NaiveDateTime], now: NaiveDateTime) -> Option<NaiveDateTime> {
    let of = |a: &Alarm| if a.goes_by_his_day() { Some(looked_at(a, lessons, now)) } else { a.quiet.map(|day| day.and_time(a.wake)) };
    alarms.iter().filter_map(of).chain(unknown.map(|day| day.and_time(DAWN))).filter(|at| *at > now && at.date() != NEVER).min()
}

/// Up to which day his timetable is known, where a weekday comes then that nobody knows yet. (Holidays are known long before.)
fn known_till(lessons: &Timetable, today: NaiveDate) -> Option<String> {
    let unknown = today.iter_days().take(AHEAD).find(|day| day.weekday().num_days_from_monday() < 5 && !lessons.contains_key(day))?;
    lessons.range(..unknown).next_back().map(|(till, _)| till.format("%A %-d %B").to_string())
}

/// What he says where nothing is known that such an alarm rings before.
pub(crate) fn none_ahead(kind: &str) -> String {
    let today = Local::now().date_naive();
    let what = named(kind).trim_start_matches("your first ");
    match known_till(&timetable(today), today).filter(|_| kind != "date") {
        Some(till) => format!("It has no {what} to ring before until {till}, and I can't see your timetable after that yet."),
        None => format!("I know of no {what} in the next three weeks."),
    }
}

/// What he says of one he has just set.
fn said(a: &Alarm) -> String {
    let a = placed(a.clone(), Local::now().naive_local());
    let (rule, rings, today) = (a.rule(), a.effective(), Local::now().date_naive());
    // ("Every Monday": what is not every day of school is worth a word.)
    let on = if matches!(days_mask(&a.repeat), Some(31 | 127)) { String::new() } else { format!("{} ", a.repeat) };
    if a.date == NEVER {
        let none = none_ahead(&a.first);
        return spoken(format!("Alarm: {rule}, {}. {none}", a.repeat), format!("It rings {on}{rule} from now on, Sir. {none}"));
    }
    let day = day_word(rings.date(), today);
    spoken(
        format!("Alarm: {day} ({}) at {}, {}, {rule} ({}).", rings.format("%d.%m."), rings.format("%H:%M"), a.repeat, a.reason),
        format!("It rings {on}{rule} from now on, Sir. Next {day} at {}: {}.", rings.format("%-H:%M"), a.reason),
    )
}

/// What the next days begin with, for the page where such an alarm is set: of each kind the day, the hour and what it is.
pub fn days_ahead(calendar: &CalendarStore) -> Value {
    let today = Local::now().date_naive();
    let (lessons, dates) = (timetable(today), by_calendar(calendar, today));
    let of = |kind: &str| -> Vec<Value> {
        let all = plan(kind, &lessons, &dates, &[], today);
        all.iter().map(|first| json!({ "at": first.at.format("%Y-%m-%dT%H:%M:%S").to_string(), "day": day_word(first.at.date(), today), "weekday": first.at.weekday().num_days_from_monday(), "what": first.what })).collect()
    };
    json!({ "lesson": of("lesson"), "date": of("date"), "any": of("any"), "till": known_till(&lessons, today) })
}

/// The week of the timetable with that day in it is read anew: whole, for the sake of `by_timetable`.
async fn reads_week(tools: &ToolContext, of: NaiveDate) -> Result<(), String> {
    let monday = of - Duration::days(i64::from(of.weekday().num_days_from_monday()));
    tools.pim.lessons(monday, monday + Duration::days(6)).await.map(|_| ())
}

/// All the days ahead are read anew, where that was not done for some hours: for those alarms, and for the page where one is set. Whether it
/// was time for it.
pub async fn reads_ahead(tools: &ToolContext) -> bool {
    static AGAIN: Mutex<Option<Instant>> = Mutex::new(None);
    let again = |minutes: u64| *AGAIN.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now() + std::time::Duration::from_secs(60 * minutes));
    if AGAIN.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|at| at > Instant::now()) {
        return false;
    }
    again(20);
    let today = Local::now().date_naive();
    let mut fine = tools.pim.config().missing(crate::pim_config::WEBUNTIS).is_none();
    if fine {
        let _ = tools.pim.holidays().await;
        // (Week by week: a server that gives no more at once still answers in time.)
        for weeks in 0..=AHEAD as i64 / 7 {
            // (Days the school doesn't show yet are no failure.)
            fine &= !reads_week(tools, today + Duration::days(7 * weeks)).await.is_err_and(|why| why != crate::webuntis_client::TOO_FAR);
        }
    }
    FAILED.store(if fine { 0 } else { FAILED.load(Ordering::Acquire) + 1 }, Ordering::Release);
    fine &= tools.pim.schedule(today, today + Duration::days(AHEAD as i64)).await.1.is_none();
    if fine {
        again(6 * 60);
    }
    true
}

/// Every minute, on the PC: the timetable and the calendar are read anew where it is time to. (Apart from the clock itself: a server that takes
/// its time holds up no alarm.)
pub async fn reads(clock: &AlarmClock, tools: &ToolContext) {
    let all: Vec<Alarm> = clock.list().into_iter().filter(Alarm::goes_by_his_day).collect();
    let now = Local::now().naive_local();
    if !all.is_empty() && !reads_ahead(tools).await {
        let (known, lessons) = (timetable(now.date()), begins());
        for a in &all {
            // (A day of which nothing is known yet is looked at as well.)
            let next = a.blind(&known, now).first().map_or(NEVER, |day| *day).and_time(DAWN).min(looked_at(a, &lessons, now));
            if !crate::phone_alarms::looks_again((a.id, next), next - now) {
                continue;
            }
            if a.first != "date" {
                let _ = reads_week(tools, next.date()).await;
            }
            if a.first != "lesson" {
                let _ = tools.pim.schedule(next.date(), next.date()).await;
            }
        }
    }
}

/// When every lesson begins that was read last, also of those that are cancelled.
fn begins() -> Vec<NaiveDateTime> {
    read().iter().flat_map(|(.., lessons)| lessons).map(|lesson| lesson.date.and_time(lesson.start)).collect()
}

/// The next moment it may ring at, for which the timetable is looked at again and again: a lesson that was cancelled may be held after all, so
/// every one of them counts here (`lessons`: when they begin), but for those of a day it rang on.
fn looked_at(a: &Alarm, lessons: &[NaiveDateTime], now: NaiveDateTime) -> NaiveDateTime {
    let days = if a.first == "date" { 0 } else { days_mask(&a.repeat).unwrap_or(127) };
    let counts = |at: &&NaiveDateTime| days >> at.weekday().num_days_from_monday() & 1 == 1 && a.fired.is_none_or(|rang| at.date() > rang);
    let could = lessons.iter().filter(counts).map(|at| *at - Duration::minutes(a.before)).filter(|at| *at > now);
    could.chain([a.effective()]).min().unwrap_or(now)
}

/// … and those alarms go by what is known then. He hears of it where the next one rings at another time.
pub fn goes(clock: &AlarmClock, tools: &ToolContext) {
    let all: Vec<Alarm> = clock.list().into_iter().filter(Alarm::goes_by_his_day).collect();
    if all.is_empty() {
        return;
    }
    let now = Local::now().naive_local();
    for (was, is) in clock.by_his_day(tools.pim.calendar(), i64::MAX) {
        info!("[ALARM] The one {} stands at {} now (it was {})", is.rule(), is.effective().format("%d.%m. %H:%M"), was.effective().format("%d.%m. %H:%M"));
        match told(&was, &is, now) {
            Some(news) => {
                crate::phone_alarms::news(tools, &news);
                tools.stark.pulse(&["alarm", "webuntis"], false);
                let _ = tools.stark.events.send(StarkEvent::Notice(news));
            }
            None => crate::phone_alarms::tell(tools),
        }
    }
    // (A timetable nobody can read any more, and he would oversleep three weeks later without a word. Not after a few days of sleep alone: it
    // was tried again and again since.)
    static WARNED: Mutex<Option<NaiveDate>> = Mutex::new(None);
    let newest = crate::phone_self::all_kept("lessons").into_iter().map(|(_, at, _)| at).max();
    let by_lessons = all.iter().any(|a| a.first != "date");
    if let Some(days) = newest.map(|at| (Local::now() - at).num_days()).filter(|days| by_lessons && *days >= 3 && FAILED.load(Ordering::Acquire) >= 3) {
        let today = Some(now.date());
        if std::mem::replace(&mut *WARNED.lock().unwrap_or_else(|e| e.into_inner()), today) != today {
            crate::phone_alarms::news(tools, &format!("I couldn't read your timetable for {days} days. Your alarm goes by what I knew then."));
        }
    }
    // (Tomorrow is a day of school of which nothing is known, and that by a fresh look: his phone tells him by itself.)
    let looked = newest.is_some_and(|at| Local::now() - at < Duration::hours(7)) || FAILED.load(Ordering::Acquire) >= 3;
    let tomorrow = now.date() + Duration::days(1);
    if now.time() >= EVENING && looked && blind(clock, tools, now).contains(&tomorrow) && crate::kit::get("alarm_news", "unknown") != Some(json!(tomorrow)) {
        let _ = crate::kit::put("alarm_news", "unknown", &json!(tomorrow));
        let _ = tools.stark.events.send(StarkEvent::Notice(UNKNOWN.into()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(h: u32, m: u32) -> NaiveTime {
        NaiveTime::from_hms_opt(h, m, 0).unwrap()
    }

    /// Monday 4 January 2027, and the days after it.
    fn day(n: i64) -> NaiveDate {
        NaiveDate::from_ymd_opt(2027, 1, 4).unwrap() + Duration::days(n)
    }

    fn lesson(date: NaiveDate, h: u32, m: u32, subject: &str, held: bool) -> Lesson {
        serde_json::from_value(json!({
            "date": date, "start": at(h, m), "end": at(h + 1, m), "subject": subject, "subject_long": "", "teachers": [], "rooms": [], "original_rooms": [], "original_teachers": [],
            "status": if held { "Regular" } else { "Cancelled" }, "note": ""
        }))
        .unwrap()
    }

    fn first(n: i64, h: u32, m: u32, what: &str) -> First {
        First { at: day(n).and_time(at(h, m)), what: what.into(), lesson: true }
    }

    fn entry(n: i64, h: u32, m: u32, what: &str) -> First {
        First { lesson: false, ..first(n, h, m, what) }
    }

    fn alarm(before: i64, plan: Vec<First>) -> Alarm {
        serde_json::from_value(json!({
            "id": 1, "wake": at(7, 0), "repeat": "weekdays", "adjust": false, "playlist": null, "date": day(0), "shifted": null, "reason": "", "fired": null, "label": "", "on": true, "before": before, "first": "lesson", "plan": plan
        }))
        .unwrap()
    }

    /// The first lesson that is held counts; a day whose lessons are all cancelled is free, and so is a holiday; an empty answer is none.
    #[test]
    fn each_day_begins_with_its_first_lesson() {
        let (one, other) = (Local::now(), Local::now() - Duration::hours(3));
        let read = vec![
            (day(0), one, vec![lesson(day(0), 8, 40, "D", true), lesson(day(0), 7, 50, "M", false), lesson(day(0), 9, 45, "PH", true)]),
            (day(1), one, vec![lesson(day(1), 7, 50, "M", false)]),
            (day(2), one, vec![]),
            (day(3), one, vec![lesson(day(3), 7, 50, "M", true)]),
            (day(4), one, vec![lesson(day(4), 7, 50, "M", true)]),
            (day(5), one, vec![]),
            // (Read by itself, and nothing came: that says nothing.)
            (day(7), other, vec![]),
        ];
        let known = by_timetable(&read, day(0), |on| on == day(4));
        let (german, maths) = (lesson(day(0), 8, 40, "D", true).display_subject(), lesson(day(0), 7, 50, "M", true).display_subject());
        assert_eq!(known.get(&day(0)), Some(&Some(first(0, 8, 40, &german))));
        assert_eq!([1, 2, 4, 5].map(|n| known.get(&day(n)).cloned()), [Some(None), Some(None), Some(None), Some(None)]);
        assert_eq!(known.get(&day(3)), Some(&Some(first(3, 7, 50, &maths))));
        assert!([6, 7, 8, 20].iter().all(|n| !known.contains_key(&day(*n))));
        // Where nothing is known what it had goes on to count; where it is known to be free, no longer.
        let had = [first(2, 7, 50, "old"), first(7, 7, 50, "old"), first(8, 9, 45, "old")];
        assert_eq!(plan("lesson", &known, &[], &had, day(0)), [first(0, 8, 40, &german), first(3, 7, 50, &maths), first(7, 7, 50, "old"), first(8, 9, 45, "old")]);
        // Appointments count by themselves, or beside the lessons: what comes first.
        let dates = [entry(0, 8, 0, "Dentist"), entry(3, 16, 0, "Gym"), entry(5, 10, 0, "Match")];
        assert_eq!(plan("date", &known, &dates, &had, day(0)), dates);
        assert_eq!(plan("any", &known, &dates, &[], day(0)), [entry(0, 8, 0, "Dentist"), first(3, 7, 50, &maths), entry(5, 10, 0, "Match")]);
        // (One that is no longer in the calendar doesn't stay because nothing is known of that day's lessons.)
        assert_eq!(plan("any", &known, &[], &[entry(7, 8, 0, "Dentist"), first(8, 9, 45, "old")], day(6)), [first(8, 9, 45, "old")]);
    }

    /// It stands at the next day that has something, leaves out what he left out, and rings once a day.
    #[test]
    fn it_stands_at_the_next_thing() {
        let plan = vec![first(0, 7, 50, "Maths"), first(1, 9, 45, "Physics"), first(5, 10, 0, "Match"), first(7, 7, 50, "Maths")];
        let a = alarm(75, plan.clone());
        let stands = |a: &Alarm, now| placed(a.clone(), now).effective();
        assert_eq!(stands(&a, day(-1).and_time(at(20, 0))), day(0).and_time(at(6, 35)));
        assert_eq!(placed(a.clone(), day(-1).and_time(at(20, 0))).reason, "Maths at 07:50");
        // (On the Saturday it has no say; on a day he left out neither, nor on one it has rung on.)
        assert_eq!(stands(&a, day(1).and_time(at(8, 30))), day(7).and_time(at(6, 35)));
        assert_eq!(stands(&Alarm { repeat: "daily".into(), ..a.clone() }, day(1).and_time(at(8, 30))), day(5).and_time(at(8, 45)));
        assert_eq!(stands(&Alarm { skips: vec![day(0)], ..a.clone() }, day(-1).and_time(at(20, 0))), day(1).and_time(at(8, 30)));
        assert_eq!(stands(&Alarm { fired: Some(day(0)), ..a.clone() }, day(0).and_time(at(6, 0))), day(1).and_time(at(8, 30)));
        // Nothing ahead: nowhere, and that is no day that comes.
        let none = placed(alarm(75, vec![]), day(0).and_time(at(6, 0)));
        assert!(none.date == NEVER && none.ahead().next().is_none());
        // An hour before something just after midnight is the evening before.
        assert_eq!(stands(&alarm(60, vec![first(1, 0, 30, "Party")]), day(0).and_time(at(12, 0))), day(0).and_time(at(23, 30)));
    }

    /// Cancelled or moved lessons move it, and he hears of the next one alone; one whose hour went by meanwhile rings at once.
    #[test]
    fn he_hears_when_the_next_one_moves() {
        let evening = day(-1).and_time(at(21, 0));
        let was = placed(alarm(60, vec![first(0, 7, 50, "Maths"), first(3, 7, 50, "Maths")]), evening);
        let by = |plan: Vec<First>, now| {
            let is = moved(&was, plan, false, now);
            (is.effective(), told(&was, &is, now))
        };
        assert_eq!(by(was.plan.clone(), evening), (day(0).and_time(at(6, 50)), None));
        assert_eq!(by(vec![first(0, 9, 45, "Physics"), first(3, 7, 50, "Maths")], evening), (day(0).and_time(at(8, 45)), Some("Your alarm rings at 08:45 tomorrow instead of 06:50: the first thing is Physics at 09:45.".into())));
        assert_eq!(by(vec![first(3, 7, 50, "Maths")], evening), (day(3).and_time(at(6, 50)), Some("Your 06:50 alarm doesn't ring tomorrow: no lesson is held then.".into())));
        // (Another day than the next: nobody has to know that now.)
        assert_eq!(by(vec![first(0, 7, 50, "Maths"), first(3, 9, 45, "Physics")], evening).1, None);
        // A day that was free has a lesson after all.
        let free = placed(alarm(60, vec![first(3, 7, 50, "Maths")]), evening);
        let is = moved(&free, vec![first(0, 7, 50, "Maths"), first(3, 7, 50, "Maths")], false, evening);
        assert_eq!(told(&free, &is, evening), Some("Your alarm rings at 06:50 tomorrow: the first thing is Maths at 07:50.".into()));
        // (Found out for the first time: no news.)
        assert_eq!(told(&alarm(60, vec![]), &is, evening), None);
        // Its hour has come: whatever is known now, it rings first. Before that, where the lesson came forward and its hour is over, it rings
        // at once, and stays at that minute until then.
        let due = was.effective();
        assert_eq!(moved(&was, vec![first(0, 9, 45, "Physics")], false, due + Duration::seconds(5)), was);
        let late = placed(alarm(60, vec![first(0, 9, 45, "Physics")]), evening);
        if (1..23).contains(&Local::now().hour()) {
            let now = Local::now().naive_local();
            let soon = First { at: now.date().and_time(at((now + Duration::minutes(50)).hour(), (now + Duration::minutes(50)).minute())), what: "Maths".into(), lesson: true };
            let next = First { at: soon.at + Duration::days(1), ..soon.clone() };
            // (It stood at tomorrow, for everything today was cancelled; and that is held after all.)
            let was = placed(Alarm { plan: vec![next.clone()], repeat: "daily".into(), fired: None, ..late }, now);
            let both = vec![soon.clone(), next.clone()];
            let is = moved(&was, both.clone(), false, now);
            assert!(is.effective() > now && is.effective() - now < Duration::minutes(4), "{is:?}");
            assert_eq!(moved(&is, both.clone(), false, now + Duration::seconds(20)).effective(), is.effective());
            // … and not where he did something himself, where that hour was over when he set it, or where it rang today.
            let tomorrow = was.effective();
            assert_eq!(moved(&was, both.clone(), true, now).effective(), tomorrow);
            assert_eq!(moved(&Alarm { plan: both.clone(), ..was.clone() }, both.clone(), false, now).effective(), tomorrow);
            // (Nothing was ahead at all, as on the last day before the holidays: it rings all the same.)
            assert!(moved(&Alarm { plan: vec![], date: NEVER, ..was.clone() }, both.clone(), false, now).effective() - now < Duration::minutes(4));
            assert_eq!(moved(&Alarm { fired: Some(now.date()), ..was.clone() }, both.clone(), false, now).effective(), tomorrow);
            // (An appointment whose hour is over takes nothing away from the ring that stands for today still.)
            let later = First { at: now.date().and_time(at(23, 58)), ..soon.clone() };
            let stands = placed(Alarm { before: 1, plan: vec![later.clone()], repeat: "daily".into(), fired: None, ..was.clone() }, now);
            let long = Alarm { before: 60, ..stands.clone() };
            let meeting = First { lesson: false, ..soon.clone() };
            assert_eq!((stands.effective(), moved(&long, vec![meeting], false, now).effective()), (later.at - Duration::minutes(1), stands.effective()));
            // … nor for an appointment he writes down just then.
            let meeting = First { lesson: false, ..soon.clone() };
            assert_eq!(moved(&Alarm { first: "any".into(), ..was.clone() }, vec![meeting, next.clone()], false, now).effective(), tomorrow);
            // What is cancelled is looked at as if it were held.
            assert_eq!(looked_at(&Alarm { before: 10, ..was.clone() }, &[soon.at, next.at], now), soon.at - Duration::minutes(10));
            assert_eq!(looked_at(&Alarm { first: "date".into(), ..was.clone() }, &[soon.at], now), tomorrow);
        }
    }

    /// Weeks of made-up school, minute by minute, with lessons that are cancelled and held after all at any hour of the day and the night: it
    /// rings once on every day that begins with a lesson, so long before it, or at once where that hour is over by then, and never on another.
    #[test]
    fn weeks_of_school_go_by() {
        let mut seed = 0x2545_F491_4F6C_DD1Du64;
        let mut dice = move |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % n
        };
        let (mut at_once, mut free) = (0, 0);
        for week in 0..60 {
            let before = [30, 60, 75, 120][week % 4];
            // (When each lesson begins, and whether it is held.)
            let mut school: Vec<(NaiveDateTime, bool)> = Vec::new();
            for n in 0..6 {
                for (h, m) in [(7, 50), (8, 40), (9, 45), (11, 30)] {
                    if dice(4) > 0 {
                        school.push((day(n).and_time(at(h, m)), dice(4) > 0));
                    }
                }
            }
            let begins = |school: &[(NaiveDateTime, bool)], on: NaiveDate| school.iter().filter(|(at, held)| *held && at.date() == on).map(|(at, _)| *at).min();
            let known = |school: &[(NaiveDateTime, bool)]| -> Timetable { (0..6).map(|n| (day(n), begins(school, day(n)).map(|at| First { at, what: "Maths".into(), lesson: true }))).collect() };
            let mut now = day(-1).and_time(at(20, 0));
            let mut a = placed(Alarm { repeat: "daily".into(), ..alarm(before, plan("lesson", &known(&school), &[], &[], now.date())) }, now);
            let (mut rang, mut wanted): (BTreeMap<NaiveDate, Vec<NaiveDateTime>>, BTreeMap<NaiveDate, NaiveDateTime>) = Default::default();
            while now < day(6).and_time(at(0, 0)) {
                // (Not in the very minute it is about to ring in: then it does.)
                if dice(40) == 0 && a.effective() > now && a.shifted.is_none() {
                    let (one, left) = (dice(24) as usize, school.len());
                    if let Some(lesson) = school.get_mut(one % left).filter(|(at, _)| *at > now) {
                        lesson.1 = !lesson.1;
                    }
                }
                a = moved(&a, plan("lesson", &known(&school), &[], &a.plan, now.date()), false, now);
                // (What is right, said as plainly as can be.)
                if begins(&school, now.date()).is_some_and(|first| first - Duration::minutes(before) <= now && now < first) {
                    wanted.entry(now.date()).or_insert(now);
                }
                if a.effective() <= now {
                    rang.entry(now.date()).or_default().push(now);
                    a = gone_on(&a, now);
                }
                now += Duration::minutes(if (4..13).contains(&now.hour()) { 1 } else { 20 });
            }
            for n in 0..6 {
                let (rings, due) = (rang.get(&day(n)).cloned().unwrap_or_default(), wanted.get(&day(n)).copied());
                let fits = match (&rings[..], due) {
                    ([], None) => true,
                    ([one], Some(due)) => (0..=3).contains(&(*one - due).num_minutes()),
                    _ => false,
                };
                assert!(fits, "week {week}, day {n}, {before} minutes before: it rang {rings:?}, and {due:?} is right; {:?}", school.iter().filter(|(at, _)| at.date() == day(n)).collect::<Vec<_>>());
                at_once += usize::from(due.is_some_and(|due| !school.iter().any(|(at, _)| *at - Duration::minutes(before) == due)));
                free += usize::from(due.is_none());
            }
        }
        assert!(at_once > 5 && free > 5, "too little happened: {at_once} at once, {free} free days");
    }

    /// On the way, without the PC: the PC's word goes on to count, and an earlier appointment he writes down there; once nothing of it is ahead
    /// any more, the phone's own copies do.
    #[test]
    fn on_the_way_the_pcs_word_counts() {
        let now = day(0).and_time(at(20, 0));
        let was = Alarm { first: "any".into(), ..alarm(60, vec![first(0, 7, 50, "Maths"), first(1, 7, 50, "Maths"), entry(4, 8, 0, "Dentist")]) };
        let own = [entry(1, 7, 0, "Run"), entry(2, 9, 0, "Shop"), entry(4, 15, 0, "Dentist")];
        assert_eq!(on_the_way(&was, &own, now), Some(vec![first(0, 7, 50, "Maths"), entry(1, 7, 0, "Run"), entry(2, 9, 0, "Shop"), entry(4, 8, 0, "Dentist")]));
        assert_eq!(on_the_way(&Alarm { first: "lesson".into(), ..was.clone() }, &own, now), Some(vec![first(0, 7, 50, "Maths"), first(1, 7, 50, "Maths")]));
        assert_eq!(on_the_way(&was, &own, day(9).and_time(at(20, 0))), None);
    }

    /// The next morning nobody knows yet: a day of school the school doesn't show, and no holiday, no weekend, no day he left out, none the
    /// alarm doesn't ring on, and none its plan has a lesson for.
    #[test]
    fn a_morning_nobody_knows_is_found() {
        let now = day(-2).and_time(at(15, 0));
        // (Holidays until Saturday, and then nothing: as on 2 January 2027.)
        let holidays: Timetable = (-2..=5).map(|n| (day(n), None)).collect();
        let a = alarm(60, vec![]);
        let blind = |a: &Alarm, now: NaiveDateTime| a.blind(&holidays, now).into_iter().take(2).map(|on| (on - day(0)).num_days()).collect::<Vec<_>>();
        assert_eq!((blind(&a, now), a.blind(&holidays, now).len()), (vec![7, 8], 10), "two weeks of school");
        let further: Timetable = holidays.iter().map(|(on, _)| (*on, None)).chain([(day(10), None)]).collect();
        assert_eq!([&holidays, &further].map(|known| known_till(known, day(-2))), [Some("Saturday 9 January".to_string()), Some("Saturday 9 January".to_string())], "a holiday further on is no end");
        assert_eq!(blind(&Alarm { repeat: "daily".into(), ..a.clone() }, now), [7, 8], "no Sunday");
        assert_eq!(blind(&Alarm { skips: vec![day(7)], ..a.clone() }, now), [8, 9]);
        assert_eq!(blind(&Alarm { plan: vec![first(7, 7, 50, "Maths"), entry(8, 9, 0, "Dentist")], ..a.clone() }, now), [8, 9], "an appointment is no lesson");
        assert!([Alarm { first: "date".into(), ..a.clone() }, Alarm { before: 0, ..a.clone() }].iter().all(|a| blind(a, now).is_empty()));
        assert_eq!((blind(&a, day(7).and_time(at(5, 59))), blind(&a, day(7).and_time(at(6, 0)))), (vec![7, 8], vec![8, 9]), "that morning is over");
        // All of it known: none as soon as the alarm has heard of it, and nothing is said of an end.
        let all: Timetable = (-2..=18).map(|n| (day(n), (n % 7 < 5 && n != 9).then(|| first(n, 7, 50, "Maths")))).collect();
        let told = Alarm { plan: plan("lesson", &all, &[], &[], day(-2)), ..a.clone() };
        assert_eq!((told.blind(&all, now), a.blind(&all, now).first(), a.blind(&all, now).contains(&day(9))), (vec![], Some(&day(0)), false));
        // (Before the first lesson he has an appointment, and the alarm goes by that.)
        let dates = [entry(1, 7, 0, "Dentist"), entry(9, 7, 0, "Dentist")];
        let any = Alarm { first: "any".into(), plan: plan("any", &all, &dates, &[], day(-2)), ..a.clone() };
        assert_eq!((any.blind(&all, now), any.plan.iter().filter(|first| !first.lesson).count()), (vec![], 2));
        assert_eq!((known_till(&all, day(-2)), known_till(&Timetable::new(), day(0))), (None, None));
    }

    /// A phone listens before a ring that may come after all: a lesson that is cancelled, a school alarm that keeps quiet, a morning nobody
    /// knows yet. And for nothing else.
    #[test]
    fn what_may_ring_after_all_is_listened_for() {
        let now = day(0).and_time(at(20, 0));
        let is = |a: Alarm, unknown: Option<NaiveDate>, lessons: &[NaiveDateTime]| earliest(&[a], unknown, lessons, now);
        // (Tuesday's lessons are all cancelled, and the plan stands at Wednesday.)
        let (cancelled, held) = (day(1).and_time(at(7, 50)), day(2).and_time(at(9, 45)));
        let a = placed(alarm(60, vec![first(2, 9, 45, "Physics")]), now);
        assert_eq!(is(a.clone(), None, &[cancelled, held]), Some(day(1).and_time(at(6, 50))));
        assert_eq!(is(Alarm { repeat: "every Wednesday".into(), ..a.clone() }, None, &[cancelled, held]), Some(day(2).and_time(at(8, 45))), "not on a day it doesn't ring on");
        assert_eq!(is(Alarm { fired: Some(day(1)), ..a.clone() }, None, &[cancelled, held]), Some(day(2).and_time(at(8, 45))), "nor twice on one day");
        let none = Alarm { date: NEVER, ..alarm(60, vec![]) };
        assert_eq!([is(none.clone(), None, &[]), is(none, Some(day(7)), &[])], [None, Some(day(7).and_time(at(6, 0)))]);
        let fixed = Alarm { before: 0, wake: at(6, 45), date: day(1), ..alarm(0, vec![]) };
        assert_eq!([is(Alarm { quiet: Some(day(1)), ..fixed.clone() }, None, &[cancelled]), is(fixed, None, &[cancelled])], [Some(day(1).and_time(at(6, 45))), None]);
    }

    /// Said as one says it, the whole sentence finds its way; one for a single morning stays one.
    #[test]
    fn his_sentences_find_it() {
        let way = |said: &str| crate::phrasings::route(said).map(|(tool, args)| (tool, args["action"].clone(), args["always"].clone(), args["before"].clone())).unwrap_or_default();
        for (said, before) in [
            ("Always wake me an hour before my first lesson", 60),
            ("Always wake me 20 minutes before my first lesson", 20),
            ("Wake me every school day 75 minutes before school", 75),
            ("JAI, wake me up every day one hour and 15 minutes before my first lesson", 75),
            ("Set an adaptive alarm an hour before my first lesson", 60),
            ("Create an alarm that always rings 90 minutes before my first lesson starts", 90),
            ("Can you always wake me an hour before school starts?", 60),
            ("Always wake me 45 minutes before my first appointment", 45),
            ("Weck mich immer eine Stunde vor der ersten Stunde", 60),
            ("Weck mich jeden Schultag 75 Minuten vor der Schule", 75),
        ] {
            assert_eq!(way(said), ("school_day".to_string(), json!("wake"), json!(true), json!(before)), "{said}");
        }
        for (said, before) in [("Wake me an hour before school", 60), ("Wake me 20 minutes before my first lesson tomorrow", 20)] {
            assert_eq!(way(said), ("school_day".to_string(), json!("wake"), Value::Null, json!(before)), "{said}");
        }
        for (said, which) in [("Turn off the adaptive alarm", "adaptive"), ("Cancel my adaptive alarm", "adaptive")] {
            assert_eq!(crate::phrasings::route(said).map(|(_, args)| args["which"].clone()), Some(json!(which)), "{said}");
        }
    }

    /// "Every Monday 90 minutes before" takes the Mondays alone out of the alarm there is; for all of its days it is that one.
    #[test]
    fn days_he_names_leave_the_others_as_they_are() {
        let clock = AlarmClock::in_memory();
        let sets = |days: Option<u8>, before: i64| {
            let id = clock.for_days("lesson", "", days, None).unwrap();
            clock.db().execute("UPDATE smart_alarms SET before = ?1, first = 'lesson' WHERE id = ?2", [before, id]).unwrap();
            let mut all: Vec<(String, i64)> = clock.list().into_iter().map(|a| (a.repeat, a.before)).collect();
            all.sort();
            all
        };
        let is = |all: &[(&str, i64)]| all.iter().map(|(days, before)| (days.to_string(), *before)).collect::<Vec<_>>();
        assert_eq!(sets(None, 60), is(&[("every weekday", 60)]));
        assert_eq!(sets(None, 75), is(&[("every weekday", 75)]));
        assert_eq!(sets(Some(1), 90), is(&[("every Monday", 90), ("every Tuesday, Wednesday, Thursday, Friday", 75)]));
        assert_eq!(sets(Some(1), 80), is(&[("every Monday", 80), ("every Tuesday, Wednesday, Thursday, Friday", 75)]));
        // (Without a word about the days: all of them, and one alarm again. And one for appointments too takes its place.)
        assert_eq!(sets(None, 50), is(&[("every weekday", 50)]));
        assert_eq!(clock.for_days("date", "", None, None).map(|_| clock.list().len()), Ok(2));
        clock.cancel_at(at(7, 0));
        assert_eq!(sets(None, 45), is(&[("every weekday", 45)]));
        assert_eq!(clock.for_days("any", "", None, None), Ok(clock.list()[0].id));
        // (Whatever it is called, where he names none; by its name only that one.)
        clock.db().execute("UPDATE smart_alarms SET label = 'School'", []).unwrap();
        assert_eq!(clock.for_days("lesson", "", None, None), Ok(clock.list()[0].id));
        assert_ne!(clock.for_days("lesson", "Gym", None, None), Ok(clock.list()[0].id));
    }

    /// The whole way through the list itself: set by hand, by word, left out for a day, rung, and as both copies know it.
    #[test]
    fn the_list_keeps_it() {
        let _kit = crate::kit::test_lock();
        let (clock, calendar) = (AlarmClock::in_memory(), CalendarStore::in_memory());
        let today = Local::now().date_naive();
        // (From tomorrow on, every day, so that it is no matter what day it is.)
        let school = |hours: [u32; 3]| {
            let days = (0..3).map(|n| today + Duration::days(n as i64 + 1)).zip(hours);
            crate::phone_self::keep("lessons", days.map(|(on, h)| (on.to_string(), json!([lesson(on, h, 0, "M", true)]))), 35);
        };
        school([8, 10, 9]);
        clock.by_hand(&json!({ "do": "save", "key": "a1b2c3d4-0000-4000-8000-000000000001", "before": 60, "first": "lesson", "days": [] })).unwrap();
        clock.by_his_day(&calendar, 0);
        let is = || clock.list().remove(0);
        let (a, on) = (is(), |n: i64| today + Duration::days(n));
        assert_eq!((a.repeat.as_str(), a.effective(), a.plan.len()), ("every day", on(1).and_time(at(7, 0)), 3));
        // Another span, and a page of before this version, which knows nothing of it: the span stays.
        clock.by_hand(&json!({ "do": "save", "key": a.key, "before": 90, "first": "lesson", "days": [] })).unwrap();
        clock.by_hand(&json!({ "do": "save", "key": a.key, "time": "06:00", "days": [0, 1, 2, 3, 4, 5, 6] })).unwrap();
        clock.by_his_day(&calendar, 0);
        assert_eq!((is().before, is().effective()), (90, on(1).and_time(at(6, 30))));
        // The first lesson is cancelled and another is the first: it follows, and the other copy gets it with the plan.
        school([11, 10, 9]);
        assert_eq!(clock.by_his_day(&calendar, i64::MAX).len(), 1);
        assert!(clock.by_his_day(&calendar, i64::MAX).is_empty(), "nothing is new any more");
        let phone = AlarmClock::in_memory();
        phone.merge(&clock.rows());
        assert_eq!((phone.list()[0].effective(), phone.list()[0].plan.len(), phone.list()[0].before), (on(1).and_time(at(9, 30)), 3, 90));
        // It rang: on to the day after, and not again on that day whatever comes.
        clock.advance(&is());
        assert_eq!((is().fired, is().effective()), (Some(on(1)), on(2).and_time(at(8, 30))));
        school([12, 10, 9]);
        clock.by_his_day(&calendar, i64::MAX);
        assert_eq!(is().effective(), on(2).and_time(at(8, 30)));
        // "Move tomorrow's alarm to 7:15", "no alarm on that day": that one alone, and it goes on with the next.
        let moved = clock.change(None, Some(on(2)), at(7, 15), None, None).unwrap();
        clock.by_his_day(&calendar, 0);
        let all = clock.list();
        assert_eq!((moved.wake, all.len()), (at(8, 30), 2));
        assert!(all.iter().any(|a| !a.goes_by_his_day() && a.effective() == on(2).and_time(at(7, 15))) && all.iter().any(|a| a.goes_by_his_day() && a.effective() == on(3).and_time(at(7, 30))));
        assert_eq!(clock.skip(on(3), None).len(), 1);
        clock.by_his_day(&calendar, 0);
        assert!(clock.list().iter().any(|a| a.goes_by_his_day() && a.date == NEVER) && clock.describe().is_some_and(|next| next.contains("07:15")));
        // It is set all the same, and the page says so. A day of which nothing is known can be left out too.
        let page = clock.for_the_phone();
        let its = page["alarms"].as_array().unwrap().iter().find(|a| a["before"] == 90).unwrap();
        assert_eq!((its["on"].clone(), its["next"].clone()), (json!(true), Value::Null));
        assert!(clock.skip(on(5), None).is_empty() && clock.list().iter().any(|a| a.goes_by_his_day() && a.skips.contains(&on(5))));
        // At an hour of its own again it is an alarm like any other: what it went by before has no say any more.
        clock.by_hand(&json!({ "do": "save", "key": a.key, "before": 0, "time": "07:00", "days": [0, 1, 2, 3, 4, 5, 6] })).unwrap();
        clock.by_his_day(&calendar, 0);
        assert_eq!(clock.skip(on(2), Some(at(7, 0))).len(), 1);
        crate::kit::clear("last_read");
    }
}
