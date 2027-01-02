//! His day on one page, for his phone (`/api/today`, the app's page "Today"): school, what is due, what
//! stands in the calendar, what he is to be reminded of, and the weather. Once the last lesson is over the
//! page shows the next school day.

use crate::kit_school::Task;
use crate::tools::ToolContext;
use crate::webuntis_client::{Lesson, LessonStatus};
use chrono::{Duration, Local, NaiveDate, NaiveDateTime, NaiveTime};
use serde_json::{json, Value};

/// How far ahead the page looks for a school day, and for what is due.
const SCHOOL_DAYS: i64 = 5;
const DUE_DAYS: i64 = 14;

/// The school day that still has lessons: today's while one is left, else the next one's.
fn school_day(lessons: &[Lesson], now: NaiveDateTime) -> Option<NaiveDate> {
    lessons.iter().filter(|l| l.date.and_time(l.end) > now).map(|l| l.date).min()
}

/// A day's lessons in their order, a double one as one.
fn lessons_of(lessons: &[Lesson], day: NaiveDate, now: NaiveDateTime) -> Vec<Value> {
    let mut all: Vec<&Lesson> = lessons.iter().filter(|l| l.date == day).collect();
    all.sort_by_key(|l| (l.start, l.status == LessonStatus::Cancelled));
    let room = |l: &Lesson| l.rooms.iter().map(|r| r.trim()).filter(|r| !r.is_empty()).collect::<Vec<_>>().join(", ");
    let mut rows: Vec<(NaiveTime, NaiveTime, String, String, LessonStatus)> = Vec::new();
    for l in all {
        match rows.last_mut() {
            Some(last) if last.2 == l.display_subject() && last.3 == room(l) && last.4 == l.status && l.start - last.1 <= Duration::minutes(25) => last.1 = l.end,
            _ => rows.push((l.start, l.end, l.display_subject(), room(l), l.status.clone())),
        }
    }
    (rows.into_iter())
        .map(|(from, to, what, room, status)| {
            json!({
                "from": from.format("%-H:%M").to_string(), "to": to.format("%-H:%M").to_string(), "what": what, "room": room,
                "off": status == LessonStatus::Cancelled, "changed": status == LessonStatus::Irregular,
                "now": day.and_time(from) <= now && now < day.and_time(to),
            })
        })
        .collect()
}

/// What is due, the soonest first: exams, and the homework he has not ticked off.
fn due(tasks: &[Task], done: &[String], today: NaiveDate) -> Vec<Value> {
    let mut all: Vec<&Task> = tasks.iter().filter(|t| t.exam).chain(crate::kit_school::open_homework(tasks, done)).filter(|t| t.date >= today).collect();
    all.sort_by_key(|t| (t.date, !t.exam));
    (all.into_iter().take(12))
        .map(|t| json!({ "id": t.id, "exam": t.exam, "subject": crate::pim::english_subject(&t.subject).unwrap_or_else(|| t.subject.clone()), "text": t.text, "when": day_named(t.date, today) }))
        .collect()
}

/// "today", "tomorrow", "Thu 14 Jan".
fn day_named(day: NaiveDate, today: NaiveDate) -> String {
    match (day - today).num_days() {
        0 => "today".into(),
        1 => "tomorrow".into(),
        _ => day.format("%a %-d %b").to_string(),
    }
}

pub async fn page(ctx: &ToolContext) -> Value {
    let now = Local::now().naive_local();
    let (today, midnight) = (now.date(), now.date().and_time(NaiveTime::MIN));
    let school = ctx.pim.config().missing(crate::pim_config::WEBUNTIS).is_none() && !crate::platform::in_test_session();
    let lessons = async { if school { ctx.pim.lessons(today, today + Duration::days(SCHOOL_DAYS)).await.unwrap_or_default() } else { Vec::new() } };
    let tasks = async { if crate::platform::in_test_session() { Vec::new() } else { crate::kit_school::tasks_there(&ctx.pim, today, today + Duration::days(DUE_DAYS)).await.0 } };
    let (lessons, tasks) = tokio::join!(lessons, tasks);
    let done: Vec<String> = crate::kit::list(crate::kit_school::HOMEWORK_DONE).into_iter().map(|(key, ..)| key).collect();
    let events: Vec<Value> = (ctx.pim.calendar().events_between(midnight, midnight + Duration::days(2)).into_iter())
        .filter(|e| e.end > now)
        .take(10)
        .map(|e| json!({ "what": crate::english::in_english(&e.title), "when": if e.all_day { day_named(e.start.date(), today) } else if e.start.date() == today { e.start.format("%-H:%M").to_string() } else { format!("{} {}", day_named(e.start.date(), today), e.start.format("%-H:%M")) }, "where": e.location }))
        .collect();
    let reminders: Vec<Value> = ctx.reminders.list().into_iter().take(6).map(|r| {
        let at = r.due().naive_local();
        json!({ "what": r.text, "when": if at.date() == today { at.format("%-H:%M").to_string() } else { format!("{} {}", day_named(at.date(), today), at.format("%-H:%M")) } })
    }).collect();
    let day = school_day(&lessons, now);
    json!({
        "day": now.format("%A, %-d %B").to_string(),
        "weather": crate::idle_screen::glance().weather.map(|(degrees, sky)| format!("{degrees:.0}\u{b0}, {sky}")),
        "school": day.map(|day| json!({ "day": match (day - today).num_days() { 0 => "today".to_string(), 1 => "tomorrow".to_string(), _ => format!("on {}", day.format("%A")) }, "lessons": lessons_of(&lessons, day, now) })),
        "due": due(&tasks, &done, today), "events": events, "reminders": reminders,
    })
}

/// Homework ticked off on the page, or no longer.
pub fn ticks(id: &str, done: bool) -> Result<(), String> {
    if id.is_empty() || id.len() > 200 {
        return Err("Which one?".into());
    }
    if done { crate::kit::put(crate::kit_school::HOMEWORK_DONE, id, &json!(true)) } else { crate::kit::remove(crate::kit_school::HOMEWORK_DONE, id); Ok(()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 3, d).unwrap()
    }

    fn lesson(d: u32, from: (u32, u32), to: (u32, u32), subject: &str, status: LessonStatus) -> Lesson {
        let at = |(h, m)| NaiveTime::from_hms_opt(h, m, 0).unwrap();
        Lesson { date: day(d), start: at(from), end: at(to), subject: subject.into(), subject_long: subject.into(), teachers: vec![], rooms: vec!["R104".into()], original_rooms: vec![], original_teachers: vec![], status, note: String::new() }
    }

    #[test]
    fn the_page_shows_the_school_day_that_is_still_to_come() {
        let all = [
            lesson(10, (8, 0), (8, 45), "Physics", LessonStatus::Regular),
            lesson(10, (8, 50), (9, 35), "Physics", LessonStatus::Regular),
            lesson(10, (9, 55), (10, 40), "English", LessonStatus::Cancelled),
            lesson(12, (8, 0), (8, 45), "Art", LessonStatus::Irregular),
        ];
        let at = |d: u32, h, m| day(d).and_hms_opt(h, m, 0).unwrap();
        assert_eq!(school_day(&all, at(10, 7, 0)), Some(day(10)));
        assert_eq!(school_day(&all, at(10, 11, 0)), Some(day(12)), "the last one is over");
        assert_eq!(school_day(&all, at(12, 9, 0)), None);
        let rows = lessons_of(&all, day(10), at(10, 8, 47));
        assert_eq!(rows.len(), 2, "a double lesson is one: {rows:?}");
        assert_eq!((&rows[0]["from"], &rows[0]["to"], &rows[0]["now"]), (&json!("8:00"), &json!("9:35"), &json!(true)));
        assert_eq!((&rows[1]["off"], &rows[1]["now"]), (&json!(true), &json!(false)));
        assert_eq!(lessons_of(&all, day(12), at(12, 7, 0))[0]["changed"], json!(true));
    }

    #[test]
    fn what_is_due_comes_by_its_day_and_what_is_done_is_gone() {
        let task = |id: &str, exam, d| Task { id: id.into(), exam, date: day(d), start: None, subject: "Physics".into(), text: id.into() };
        let all = [task("late", false, 14), task("exam", true, 12), task("done", false, 11), task("soon", false, 11), task("over", true, 9)];
        let due = due(&all, &["done".into()], day(10));
        assert_eq!(due.iter().map(|d| d["id"].as_str().unwrap()).collect::<Vec<_>>(), ["soon", "exam", "late"]);
        assert_eq!((&due[0]["when"], &due[1]["when"]), (&json!("tomorrow"), &json!("Thu 12 Mar")));
    }
}
