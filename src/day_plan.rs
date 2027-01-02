//! "Plan my day": today's calendar events and lessons are the fixed parts, the free gaps until
//! the evening get proposed blocks (flashcards that are due, a focus or homework block), and
//! the plan stands on the board with one spoken sentence. "Accept the plan" turns the blocks
//! into reminders. All of it is plain arithmetic; the model is not asked.

use crate::kit::say;
use chrono::{Duration, Local, NaiveDate, NaiveDateTime, NaiveTime, Timelike};
use crate::pattern::Regex;
use serde_json::{json, Value};
use std::sync::{LazyLock, Mutex};

pub const TOOL: &str = "day_plan";
const CARD: &str = "day_plan";
/// The plan ends here: after nine, the evening is Sir's own.
const EVENING: (u32, u32) = (21, 0);
/// The earliest a plan starts, even when asked at dawn.
const MORNING: (u32, u32) = (8, 0);
/// A gap shorter than this is no gap.
const MIN_GAP: i64 = 30;
/// Room left between a block and what follows it.
const BUFFER: i64 = 10;

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    /// An event, a lesson or a reminder that is already there.
    Fixed,
    /// A block proposed for a gap.
    Block,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub start: NaiveDateTime,
    pub end: NaiveDateTime,
    pub label: String,
    pub kind: Kind,
}

/// What the day holds, gathered.
#[derive(Debug, Default)]
pub struct Inputs {
    /// Events and lessons with a time: (start, end, what).
    pub busy: Vec<(NaiveDateTime, NaiveDateTime, String)>,
    /// Reminders that fall due later today.
    pub reminders: Vec<(NaiveDateTime, String)>,
    pub cards_due: usize,
    /// The day has lessons: the long block is homework, not "focus".
    pub school: bool,
}

fn evening(day: NaiveDate) -> NaiveDateTime {
    day.and_time(NaiveTime::from_hms_opt(EVENING.0, EVENING.1, 0).unwrap_or_default())
}

/// The next quarter hour at or after `now`, and not before the morning's start.
fn starts_at(now: NaiveDateTime) -> NaiveDateTime {
    let day = now.date();
    let early = day.and_time(NaiveTime::from_hms_opt(MORNING.0, MORNING.1, 0).unwrap_or_default());
    let mins = now.hour() * 60 + now.minute() + u32::from(now.second() > 0);
    (day.and_time(NaiveTime::MIN) + Duration::minutes((mins + 14) as i64 / 15 * 15)).max(early)
}

/// The free stretches of at least `MIN_GAP` minutes between `from` and the evening, what is busy
/// taken out (overlaps merged).
pub fn gaps(busy: &[(NaiveDateTime, NaiveDateTime, String)], from: NaiveDateTime) -> Vec<(NaiveDateTime, NaiveDateTime)> {
    let end = evening(from.date());
    let mut spans: Vec<(NaiveDateTime, NaiveDateTime)> = busy.iter().map(|(s, e, _)| (*s, *e)).filter(|(_, e)| *e > from).collect();
    spans.sort();
    let mut out = Vec::new();
    let mut at = from;
    for (s, e) in spans {
        if s > at && s.min(end) - at >= Duration::minutes(MIN_GAP) {
            out.push((at, s.min(end)));
        }
        at = at.max(e);
    }
    if end - at >= Duration::minutes(MIN_GAP) {
        out.push((at, end));
    }
    out
}

/// The day's items in order, blocks proposed into the gaps.
pub fn plan(inputs: &Inputs, now: NaiveDateTime) -> Vec<Item> {
    let mut items: Vec<Item> = inputs.busy.iter().map(|(s, e, l)| Item { start: *s, end: *e, label: l.clone(), kind: Kind::Fixed }).collect();
    items.extend(inputs.reminders.iter().map(|(at, l)| Item { start: *at, end: *at, label: format!("Reminder: {l}"), kind: Kind::Fixed }));
    let from = starts_at(now);
    // (Past midnight, the day is over.)
    let mut free = if from.date() == now.date() { gaps(&inputs.busy, from) } else { Vec::new() };
    let mut wanted: Vec<(String, i64, bool)> = Vec::new();
    if inputs.cards_due > 0 {
        wanted.push((format!("Review flashcards ({} due)", inputs.cards_due), (inputs.cards_due as i64 / 2).clamp(10, 30), false));
    }
    wanted.push((if inputs.school { "Homework and study" } else { "Focus block" }.into(), 60, true));
    wanted.push(("Walk or stretch".into(), 15, false));
    for (label, minutes, longest) in wanted {
        let pick = if longest {
            free.iter().enumerate().filter(|(_, (s, e))| *e - *s >= Duration::minutes(minutes.min(30))).max_by_key(|(_, (s, e))| *e - *s).map(|(i, _)| i)
        } else {
            free.iter().position(|(s, e)| *e - *s >= Duration::minutes(minutes))
        };
        let Some(i) = pick else { continue };
        let (s, e) = free[i];
        // (A long block takes what the gap has, up to its length.)
        let len = Duration::minutes(minutes).min(e - s);
        items.push(Item { start: s, end: s + len, label, kind: Kind::Block });
        free[i].0 = s + len + Duration::minutes(BUFFER);
        if free[i].1 - free[i].0 < Duration::minutes(MIN_GAP) {
            free.remove(i);
        }
    }
    items.sort_by_key(|i| (i.start, i.end));
    items
}

fn clock(t: NaiveDateTime) -> String {
    t.format("%H:%M").to_string()
}

/// The plan as lines for the board: "09:00-10:00  Maths", blocks marked with ">".
pub fn lines(items: &[Item]) -> String {
    items
        .iter()
        .map(|i| {
            let when = if i.start == i.end { format!("{}      ", clock(i.start)) } else { format!("{}-{}", clock(i.start), clock(i.end)) };
            format!("{when}  {}{}", if i.kind == Kind::Block { "> " } else { "" }, i.label)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The one sentence he says.
pub fn sentence(items: &[Item]) -> String {
    let fixed = items.iter().filter(|i| i.kind == Kind::Fixed).count();
    let blocks: Vec<String> = items.iter().filter(|i| i.kind == Kind::Block).map(|i| format!("{} at {}", i.label.split(" (").next().unwrap_or("").to_lowercase(), clock(i.start))).collect();
    let held = if fixed == 0 { "Nothing is fixed today".to_string() } else { format!("{fixed} thing{} fixed today", if fixed == 1 { " is" } else { "s are" }) };
    if blocks.is_empty() {
        format!("{held}, Sir, and I find no free gap to fill.")
    } else {
        format!("{held}, Sir; I propose {}. Shall I set the reminders?", blocks.join(", "))
    }
}

/// The blocks of the plan waiting for Sir's yes.
static PENDING: Mutex<Vec<Item>> = Mutex::new(Vec::new());

fn pending() -> std::sync::MutexGuard<'static, Vec<Item>> {
    PENDING.lock().unwrap_or_else(|e| e.into_inner())
}

/// Reminders for the blocks still ahead at `now`; how many there are.
pub fn accept(items: &[Item], store: &crate::reminders::ReminderStore, now: NaiveDateTime) -> usize {
    let mut n = 0;
    for b in items.iter().filter(|i| i.kind == Kind::Block && i.start > now) {
        if let Some(due) = chrono::TimeZone::from_local_datetime(&Local, &b.start).earliest() {
            store.add(&format!("{} now, until {}", b.label.split(" (").next().unwrap_or(&b.label).to_lowercase(), clock(b.end)), due);
            n += 1;
        }
    }
    n
}

async fn gather(ctx: &crate::tools::ToolContext, now: NaiveDateTime) -> Inputs {
    let day = now.date();
    let mut inputs = Inputs::default();
    let midnight = day.and_time(NaiveTime::MIN);
    for e in ctx.pim.calendar().events_between(midnight, midnight + Duration::days(1)).into_iter().filter(|e| !e.all_day) {
        inputs.busy.push((e.start.max(midnight), e.end.min(midnight + Duration::days(1)), crate::english::in_english(&e.title)));
    }
    if ctx.pim.config().missing(crate::pim_config::WEBUNTIS).is_none() && !crate::platform::in_test_session() {
        if let Ok(lessons) = ctx.pim.lessons(day, day).await {
            for l in lessons.iter().filter(|l| l.status != crate::webuntis_client::LessonStatus::Cancelled) {
                inputs.busy.push((day.and_time(l.start), day.and_time(l.end), format!("{} (lesson)", l.display_subject())));
                inputs.school = true;
            }
        }
    }
    inputs.reminders = ctx.reminders.list().into_iter().map(|r| (r.due().naive_local(), r.text)).filter(|(at, _)| at.date() == day && *at > now).collect();
    inputs.cards_due = ctx.stark.features.bench.cards.counts(None, chrono::Utc::now().timestamp()).0;
    inputs
}

/// What is still to come today: his calendar and school, his reminders, and what is open on his
/// to-do list.
async fn today(ctx: &crate::tools::ToolContext, now: NaiveDateTime) -> Vec<String> {
    let day = now.date();
    let (events, _) = ctx.pim.schedule(day, day).await;
    let lessons = if ctx.pim.config().missing(crate::pim_config::WEBUNTIS).is_none() && !crate::platform::in_test_session() { ctx.pim.lessons(day, day).await.unwrap_or_default() } else { Vec::new() };
    let mut things = crate::pim::still_today(&events, &lessons, now);
    things.extend(ctx.reminders.list().into_iter().filter(|r| r.due().date_naive() == day && r.due().naive_local() > now).map(|r| format!("{} at {}", r.text.trim_end_matches('.'), r.due().format("%-H:%M"))));
    let open = open_items(ctx);
    if !open.is_empty() {
        things.push(format!("on your to-do list {}", crate::briefing::join_and(&open)));
    }
    things
}

/// One thing that waits for him: how much it presses (the lower, the sooner), how he is told of it, and
/// what a yes does.
struct Waits {
    press: i64,
    told: String,
    offer: Option<(&'static str, &'static str, Value)>,
}

/// What presses, the most urgent first: what begins or falls due within three hours, an exam or homework
/// of the next days, messages nobody has read, cards to go over, the to-do list.
fn pressing(inputs: &Inputs, tasks: &[crate::kit_school::Task], done: &[String], unread: usize, todo: &[String], now: NaiveDateTime) -> Vec<Waits> {
    let soon = |at: NaiveDateTime| (at - now).num_minutes();
    let many = |n: usize, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
    let plain = |press, told| Waits { press, told, offer: None };
    let mut all: Vec<Waits> = Vec::new();
    all.extend(inputs.busy.iter().filter(|(from, ..)| (0..180).contains(&soon(*from))).map(|(from, _, what)| plain(soon(*from), format!("{} begins at {}", what.trim_end_matches(" (lesson)"), clock(*from)))));
    all.extend(inputs.reminders.iter().filter(|(at, _)| (0..180).contains(&soon(*at))).map(|(at, what)| plain(soon(*at), format!("{} at {}", what.trim_end_matches('.'), clock(*at)))));
    let day = |date: NaiveDate| match (date - now.date()).num_days() {
        0 => "today".to_string(),
        1 => "tomorrow".to_string(),
        _ => format!("on {}", date.format("%A")),
    };
    for exam in tasks.iter().filter(|t| t.exam && (now.date()..now.date() + Duration::days(6)).contains(&t.date)) {
        let days = (exam.date - now.date()).num_days();
        let subject = crate::kit_school::subject(&exam.subject).unwrap_or_else(|| exam.subject.clone());
        all.push(Waits {
            press: 200 + days * 200,
            told: format!("your {subject} exam is {}", day(exam.date)),
            offer: Some(("Shall I quiz you for the exam?", "start_oral_exam_session", json!({ "source_file_or_topic": subject, "subject": subject }))),
        });
    }
    for work in crate::kit_school::open_homework(tasks, done).into_iter().filter(|t| (now.date()..now.date() + Duration::days(3)).contains(&t.date)) {
        let what: String = work.text.split_whitespace().take(9).collect::<Vec<_>>().join(" ");
        all.push(plain(250 + (work.date - now.date()).num_days() * 200, format!("{} homework for {}{}", work.subject, day(work.date).trim_start_matches("on "), if what.is_empty() { String::new() } else { format!(" ({what})") })));
    }
    if unread > 0 {
        all.push(Waits { press: 420, told: format!("{} nobody has read", many(unread, "message")), offer: Some(("Shall I read them out?", "check_all_communications", json!({}))) });
    }
    if inputs.cards_due > 0 {
        all.push(Waits { press: 900, told: format!("{} to go over", many(inputs.cards_due, "flashcard")), offer: Some(("Shall I quiz you?", "manage_flashcards", json!({ "action": "quiz" }))) });
    }
    if let Some(first) = todo.first() {
        let more = todo.len() - 1;
        all.push(plain(1000, format!("{first} on your to-do list{}", if more == 0 { String::new() } else { format!(", and {more} more") })));
    }
    all.sort_by_key(|w| w.press);
    all
}

/// "What should I do next?", "anything important?": the thing that presses most, what follows it, and a hand with it.
async fn next(ctx: &crate::tools::ToolContext, now: NaiveDateTime) -> Result<String, String> {
    let inputs = gather(ctx, now).await;
    let school = ctx.pim.config().missing(crate::pim_config::WEBUNTIS).is_none() && !crate::platform::in_test_session();
    let tasks = if school { crate::kit_school::tasks_there(&ctx.pim, now.date(), now.date() + Duration::days(7)).await.0 } else { Vec::new() };
    let done: Vec<String> = crate::kit::list(crate::kit_school::HOMEWORK_DONE).into_iter().map(|(key, ..)| key).collect();
    let unread = if crate::platform::in_test_session() { 0 } else { ctx.stark.whatsapp.unread_count() };
    let waits = pressing(&inputs, &tasks, &done, unread, &open_items(ctx), now);
    let Some(first) = waits.first() else {
        return Ok(say("Nothing presses.", "Nothing presses, Sir. The time is yours."));
    };
    let rest: Vec<String> = waits.iter().skip(1).take(2).map(|w| w.told.clone()).collect();
    let after = if rest.is_empty() { String::new() } else { format!(" Then {}.", crate::briefing::join_and(&rest)) };
    let asks = waits.iter().take(3).find_map(|w| w.offer.clone());
    if let Some((_, tool, args)) = &asks {
        ctx.focus.note_offer(crate::focus::PendingOffer { tool: (*tool).into(), args: args.clone(), terminate: None });
    }
    let asks = asks.map_or(String::new(), |(question, ..)| format!(" {question}"));
    let list = waits.iter().map(|w| w.told.clone()).collect::<Vec<_>>().join("\n");
    Ok(say(format!("{list}{}{asks}", if asks.is_empty() { "" } else { "\n" }), format!("First, Sir: {}.{after}{asks}", first.told)))
}

/// What is open on his to-do list.
fn open_items(ctx: &crate::tools::ToolContext) -> Vec<String> {
    ctx.widgets.widgets().into_iter().filter(|w| w.title.eq_ignore_ascii_case("To-do list")).find_map(|w| match w.kind {
        crate::widgets::WidgetKind::Checklist { items } => Some(items.into_iter().filter(|item| !item.done).map(|item| item.text).collect()),
        _ => None,
    }).unwrap_or_default()
}

pub async fn run(ctx: &crate::tools::ToolContext, args: &Value) -> Result<String, String> {
    let now = Local::now().naive_local();
    if args["action"].as_str() == Some("accept") {
        let items = std::mem::take(&mut *pending());
        if items.is_empty() {
            return Err("There is no plan to accept, Sir.".into());
        }
        return match accept(&items, &ctx.reminders, now) {
            0 => Ok(say("The plan's blocks are all past.", "Those blocks have all begun already, Sir; nothing left to remind you of.")),
            n => Ok(say(format!("{n} reminder(s) set."), format!("Done, Sir. I have set {n} reminder{} for the plan.", if n == 1 { "" } else { "s" }))),
        };
    }
    if args["action"].as_str() == Some("next") {
        return next(ctx, now).await;
    }
    if args["action"].as_str() == Some("today") {
        let things = today(ctx, now).await;
        // (The day is as good as over: nothing to plan any more.)
        let room = !gaps(&[], starts_at(now)).is_empty() && starts_at(now).date() == now.date();
        if things.is_empty() && room {
            ctx.focus.note_offer(crate::focus::PendingOffer { tool: TOOL.into(), args: json!({"action": "plan"}), terminate: None });
        }
        return Ok(match things.as_slice() {
            [] if room => say("Nothing stands for today. Shall I plan it?", "Nothing stands for today, Sir. Shall I plan your day?"),
            [] => say("Nothing stands for today.", "Nothing more for today, Sir."),
            things => say(things.join("\n"), format!("Today, Sir: {}.", things.join("; "))),
        });
    }
    let items = plan(&gather(ctx, now).await, now);
    crate::kit::show_text(CARD, "PLAN // TODAY", &lines(&items), [460.0, 90.0 + 22.0 * items.len().max(2) as f32]);
    let text = if items.is_empty() { "Nothing is planned and nothing is free before the evening.".to_string() } else { lines(&items) };
    let spoken = if items.is_empty() { "Your day holds nothing, Sir, and the evening is near.".to_string() } else { sentence(&items) };
    if items.iter().any(|i| i.kind == Kind::Block) {
        // "Yes" sets them.
        ctx.focus.note_offer(crate::focus::PendingOffer { tool: TOOL.into(), args: json!({"action": "accept"}), terminate: None });
    }
    *pending() = items;
    Ok(say(text, spoken))
}

static PLAN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:(?:please\s+)?(?:plan|organi[sz]e|structure|schedule)\s+(?:out\s+)?(?:my|the)\s+(?:day|today)|(?:plan|plane|plan\s+mir)\s+(?:meinen|den|mir\s+den)\s+tag|plane\s+meinen\s+tag|tagesplan|mach\s+(?:mir\s+)?(?:einen\s+)?tagesplan|(?:make|give|create)\s+(?:me\s+)?(?:a\s+)?(?:plan|schedule)\s+for\s+(?:my\s+)?today|plan\s+my\s+day\s+for\s+me)$").expect("a day-plan phrase")
});
/// "What do I have to do today?": what really stands there, not a plan of his.
static STANDS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:what\s+(?:else\s+)?(?:should\s+i|do\s+i\s+(?:still\s+)?(?:have|need)\s+to)\s+(?:do|get\s+done)\s+today|what\s+(?:still\s+)?needs\s+(?:doing|to\s+(?:be\s+done|get\s+done))\s+today|what(?:'?s|\s+is)\s+(?:still\s+)?left\s+(?:to\s+do\s+)?(?:for\s+)?today|do\s+i\s+(?:still\s+)?(?:have|need)\s+to\s+(?:do|get\s+done)\s+(?:anything|something)(?:\s+else)?\s+today|do\s+i\s+(?:still\s+)?have\s+(?:anything|something|things|much|a\s+lot)\s+(?:else\s+|left\s+)?to\s+do\s+today|what\s+do\s+i\s+still\s+(?:have|need)\s+to\s+(?:do|get\s+done)|what(?:'?s|\s+is)\s+(?:still\s+)?on\s+my\s+plate(?:\s+(?:for\s+)?today)?|is\s+there\s+(?:still\s+)?(?:anything|something)\s+(?:else\s+)?(?:i\s+(?:have|need)\s+to\s+do|(?:left\s+)?to\s+do)\s+today|was\s+(?:muss|soll)\s+ich\s+heute\s+(?:noch\s+)?(?:alles\s+)?(?:machen|tun|erledigen))$").expect("a question for his day")
});
/// "What should I do next?", "anything important?": not the whole day, the one thing that presses.
static NEXT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"^(?:(?:so\s+|ok(?:ay)?\s+|and\s+)?what\s+(?:should|shall|do|can)\s+i\s+(?:do|start\s+with|work\s+on|tackle)\s+(?:next|now|first|right\s+now)|what\s+now|what(?:s|\s+is)\s+(?:the\s+)?(?:most\s+(?:important|urgent)(?:\s+thing)?|next\s+(?:thing\s+)?to\s+do|next\s+on\s+my\s+list)(?:\s+(?:today|now|right\s+now|for\s+me))*",
        r"|(?:is\s+there\s+|(?:is\s+)?there\s+)?any\s?thing\s+(?:important|urgent|pressing)(?:\s+(?:today|now|right\s+now|for\s+me|going\s+on|i\s+should\s+know(?:\s+about)?))*|(?:is\s+there\s+)?any\s?thing\s+i\s+(?:should|need\s+to|have\s+to)\s+(?:know|do|take\s+care\s+of)(?:\s+(?:about|today|now|right\s+now))*|what\s+needs\s+my\s+attention(?:\s+(?:today|now|right\s+now))?",
        r"|was\s+(?:soll|sollte|kann|muss)\s+ich\s+(?:jetzt|als\s+nächstes|als\s+erstes|zuerst)(?:\s+(?:machen|tun|anfangen))?|was\s+(?:jetzt|nun)|(?:gibt\s+es\s+|gibts\s+)?(?:irgend)?(?:et)?was\s+(?:wichtiges|dringendes)(?:\s+(?:heute|jetzt|für\s+mich))*|was\s+ist\s+(?:jetzt\s+|heute\s+|gerade\s+)?(?:am\s+)?(?:wichtig(?:sten)?|dringend(?:sten)?)(?:\s+(?:heute|jetzt))?)$"
    ))
    .expect("a what-next phrase")
});
static ACCEPT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:accept|confirm|approve|take)\s+(?:the|my|that)\s+(?:day\s+)?plan$|^(?:accept|confirm)\s+(?:it|that)$|^(?:plan\s+)?(?:annehmen|übernehmen)$|^(?:nimm|übernimm|akzeptiere)\s+(?:den|diesen)\s+(?:tages)?plan$|^(?:den\s+)?plan\s+(?:annehmen|übernehmen|akzeptieren)$").expect("an accept phrase")
});

/// A day-plan order: the tool's arguments. "Accept it" only counts while a plan waits.
pub fn command(s: &str) -> Option<Value> {
    let s = s.trim();
    if PLAN.is_match(s) {
        return Some(json!({"action": "plan"}));
    }
    if STANDS.is_match(s) {
        return Some(json!({"action": "today"}));
    }
    if NEXT.is_match(s) {
        return Some(json!({"action": "next"}));
    }
    (ACCEPT.is_match(s) && (!s.ends_with(" it") && !s.ends_with(" that") || !pending().is_empty())).then(|| json!({"action": "accept"}))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(h: u32, m: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 3, 10).unwrap().and_hms_opt(h, m, 0).unwrap()
    }

    fn busy(a: (u32, u32), b: (u32, u32), what: &str) -> (NaiveDateTime, NaiveDateTime, String) {
        (t(a.0, a.1), t(b.0, b.1), what.to_string())
    }

    #[test]
    fn what_presses_comes_first() {
        let day = |d: i64| t(8, 0).date() + Duration::days(d);
        let task = |exam, d, subject: &str, text: &str| crate::kit_school::Task { id: format!("{subject}{d}"), exam, date: day(d), start: None, subject: subject.into(), text: text.into() };
        let inputs = Inputs { busy: vec![busy((16, 0), (17, 0), "Dentist"), busy((21, 0), (22, 0), "Cinema")], reminders: vec![(t(15, 30), "call Max".into())], cards_due: 12, school: true };
        let tasks = [task(true, 2, "Biology", "cells"), task(true, 20, "History", "late"), task(false, 1, "English", "page 12"), task(false, 1, "Maths", "done already")];
        let told = |todo: &[&str]| pressing(&inputs, &tasks, &["Maths1".into()], 3, &todo.iter().map(|s| s.to_string()).collect::<Vec<_>>(), t(15, 0)).into_iter().map(|w| w.told).collect::<Vec<_>>();
        assert_eq!(told(&["buy milk", "tidy up"]), [
            "call Max at 15:30", "Dentist begins at 16:00", "3 messages nobody has read", "English homework for tomorrow (page 12)", "your biology exam is on Thursday", "12 flashcards to go over", "buy milk on your to-do list, and 1 more",
        ]);
        // (The cinema is hours away, the far exam no matter yet, and what is ticked off is done.)
        assert!(pressing(&Inputs::default(), &[], &[], 0, &[], t(15, 0)).is_empty());
        let offers = pressing(&inputs, &tasks, &[], 1, &[], t(15, 0));
        assert!(offers.iter().any(|w| w.told == "1 message nobody has read"));
        assert!(offers.iter().filter_map(|w| w.offer.as_ref()).all(|(asks, ..)| asks.starts_with("Shall I ") && asks.ends_with('?')));
    }

    #[test]
    fn what_to_do_next_is_asked_in_many_ways() {
        for said in ["what should i do next", "what now", "what should i do now", "anything important", "is there anything important today", "whats the most important thing today", "what needs my attention", "is there anything i should know", "was soll ich jetzt machen", "gibt es was wichtiges", "was ist heute wichtig", "was soll ich als nächstes tun"] {
            assert_eq!(command(said), Some(json!({"action": "next"})), "{said}");
        }
        assert_eq!(command("what should i do today"), Some(json!({"action": "today"})), "the whole day");
        for other in ["what should i do next to the window", "what should i eat now", "what now plays", "what is important in chess", "was soll ich anziehen", "tell me something important about rome"] {
            assert_ne!(command(other), Some(json!({"action": "next"})), "{other}");
        }
    }

    #[test]
    fn gaps_are_what_the_day_leaves() {
        let day = [busy((9, 0), (10, 0), "a"), busy((9, 30), (11, 0), "overlaps a"), busy((13, 0), (13, 20), "short"), busy((18, 0), (22, 0), "runs past the evening")];
        assert_eq!(gaps(&day, t(8, 0)), [(t(8, 0), t(9, 0)), (t(11, 0), t(13, 0)), (t(13, 20), t(18, 0))]);
        assert_eq!(gaps(&day, t(12, 40)), [(t(13, 20), t(18, 0))], "a gap cut by now is too short");
        assert_eq!(gaps(&[], t(20, 45)), [], "too little evening left");
        assert_eq!(gaps(&[], t(8, 0)), [(t(8, 0), t(21, 0))]);
    }

    #[test]
    fn the_plan_starts_at_the_next_quarter_hour_and_not_before_eight() {
        assert_eq!(starts_at(t(5, 10)), t(8, 0));
        assert_eq!(starts_at(t(10, 1)), t(10, 15));
        assert_eq!(starts_at(t(10, 15)), t(10, 15));
        assert_eq!(starts_at(t(10, 46)), t(11, 0));
    }

    #[test]
    fn blocks_land_in_gaps_and_never_on_events() {
        let inputs = Inputs { busy: vec![busy((9, 0), (12, 0), "Maths (lesson)"), busy((14, 0), (14, 30), "Dentist")], reminders: vec![(t(16, 0), "call Max".into())], cards_due: 24, school: true };
        let items = plan(&inputs, t(8, 10));
        let blocks: Vec<&Item> = items.iter().filter(|i| i.kind == Kind::Block).collect();
        assert_eq!(blocks.len(), 3, "{}", lines(&items));
        assert!(blocks.iter().any(|b| b.label.starts_with("Review flashcards (24 due)") && b.end - b.start == Duration::minutes(12)));
        assert!(blocks.iter().any(|b| b.label == "Homework and study" && b.end - b.start == Duration::minutes(60)));
        for b in &blocks {
            assert!(inputs.busy.iter().all(|(s, e, _)| b.end <= *s || b.start >= *e), "{b:?} overlaps an event");
            assert!(b.end <= t(21, 0) && b.start >= t(8, 15));
        }
        let mut ends: Vec<_> = blocks.iter().map(|b| (b.start, b.end)).collect();
        ends.sort();
        assert!(ends.windows(2).all(|w| w[0].1 <= w[1].0), "blocks overlap each other");
        assert!(items.windows(2).all(|w| w[0].start <= w[1].start), "in order");
        assert!(lines(&items).contains("16:00        Reminder: call Max") && lines(&items).contains("> Walk or stretch"));
    }

    #[test]
    fn a_full_or_late_day_gets_no_blocks_and_a_plain_sentence() {
        let full = Inputs { busy: vec![busy((8, 0), (21, 0), "Conference")], ..Default::default() };
        let items = plan(&full, t(8, 0));
        assert!(items.iter().all(|i| i.kind == Kind::Fixed));
        assert!(sentence(&items).contains("no free gap"));
        assert!(plan(&Inputs::default(), t(20, 50)).is_empty());
        let free = plan(&Inputs { cards_due: 0, ..Default::default() }, t(9, 0));
        assert_eq!(free.iter().map(|i| i.label.as_str()).collect::<Vec<_>>(), ["Focus block", "Walk or stretch"]);
        assert!(sentence(&free).contains("focus block at 09:00") && sentence(&free).ends_with("Shall I set the reminders?"));
    }

    #[test]
    fn accepting_makes_reminders_for_blocks_still_ahead() {
        let items = plan(&Inputs { cards_due: 10, ..Default::default() }, t(9, 0));
        let store = crate::reminders::ReminderStore::in_memory();
        let n = accept(&items, &store, t(9, 5));
        // (The flashcard block starts 09:00, before "now": left out; the other two stay.)
        assert_eq!(n, 2);
        assert_eq!(store.list().len(), 2);
        assert_eq!(accept(&items, &store, t(23, 0)), 0);
    }

    #[test]
    fn day_plan_orders() {
        let _kit = crate::kit::test_lock();
        for asked in ["what should i do today", "what do i have to do today", "what do i still need to do today", "what needs to be done today", "whats left to do today", "do i have anything to do today", "what do i still have to do", "whats on my plate today", "was muss ich heute noch erledigen"] {
            assert_eq!(command(asked), Some(json!({"action": "today"})), "{asked}");
        }
        for plan in ["plan my day", "plan the day", "please plan my day", "plane meinen tag", "tagesplan"] {
            assert_eq!(command(plan), Some(json!({"action": "plan"})), "{plan}");
        }
        assert_eq!(command("accept the plan"), Some(json!({"action": "accept"})));
        assert_eq!(command("nimm den plan"), Some(json!({"action": "accept"})));
        assert_eq!(command("accept it"), None, "nothing waits");
        for no in ["plan my trip", "plan a party", "accept the invitation", "what should i do about the bug"] {
            assert!(command(no).is_none(), "{no}");
        }
        *pending() = vec![Item { start: t(10, 0), end: t(11, 0), label: "x".into(), kind: Kind::Block }];
        assert_eq!(command("accept it"), Some(json!({"action": "accept"})));
        pending().clear();
    }
}
