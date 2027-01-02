//! "Count my squats" (2027-01-02): the camera sees the body go down and up again, and he counts it aloud. How far is measured by how
//! broad he stands in the picture, so neither how far away Sir is nor how tall makes a difference.

use super::vision::Person;
use super::{lock, Session};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

/// An exercise: its name, other words for it, what moves, and how far it has to (as often as he is broad).
struct Kind {
    name: &'static str,
    said: &'static [&'static str],
    moves: Moves,
    least: f32,
}

#[derive(Clone, Copy, PartialEq)]
enum Moves {
    /// All of him, in the picture.
    Body,
    /// Both wrists, against the shoulders.
    Arms,
    /// The wrist that moves more, against its elbow.
    Forearm,
}

const KINDS: [Kind; 9] = [
    Kind { name: "squats", said: &["squat", "kniebeugen", "kniebeuge"], moves: Moves::Body, least: 0.4 },
    Kind { name: "push-ups", said: &["push ups", "pushups", "push up", "pushup", "press ups", "liegestütze", "liegestützen"], moves: Moves::Body, least: 0.25 },
    Kind { name: "sit-ups", said: &["sit ups", "situps", "sit up", "crunches"], moves: Moves::Body, least: 0.35 },
    Kind { name: "pull-ups", said: &["pull ups", "pullups", "chin ups", "klimmzüge"], moves: Moves::Body, least: 0.35 },
    Kind { name: "lunges", said: &["lunge", "ausfallschritte"], moves: Moves::Body, least: 0.3 },
    Kind { name: "burpees", said: &["burpee"], moves: Moves::Body, least: 0.8 },
    Kind { name: "jumping jacks", said: &["star jumps", "hampelmänner", "hampelmann"], moves: Moves::Arms, least: 0.9 },
    Kind { name: "shoulder presses", said: &["shoulder press", "overhead presses", "schulterdrücken"], moves: Moves::Arms, least: 0.4 },
    Kind { name: "curls", said: &["bicep curls", "biceps curls", "hammer curls", "bizepscurls"], moves: Moves::Forearm, least: 0.45 },
];

fn kind(said: &str) -> Option<&'static Kind> {
    KINDS.iter().find(|kind| kind.name == said || kind.name.replace('-', " ") == said || kind.said.contains(&said))
}

/// "Count my push-ups", "zähl meine Liegestütze", "stop counting", "how many squats did I do today?" (`s`: normalized).
pub(super) fn command(s: &str) -> Option<Value> {
    let s = ["can you ", "please ", "now ", "ok ", "okay "].iter().fold(s, |s, lead| s.strip_prefix(lead).unwrap_or(s));
    if ["stop counting", "stop counting my reps", "hör auf zu zählen", "im done counting", "thats my set"].contains(&s) || s == "done" && running() {
        return running().then(|| json!({ "action": "reps", "target": "stop" }));
    }
    let of = |lead: &[&str]| lead.iter().find_map(|lead| s.strip_prefix(lead)).map(|rest| ["the ", "my ", "some "].iter().fold(rest, |rest, small| rest.strip_prefix(small).unwrap_or(rest)));
    if let Some(what) = of(&["count my ", "count the ", "zähl meine ", "zähle meine ", "zähl die ", "watch my ", "count with me "]) {
        let what = [" for me", " please", " now", " mit", " aloud", " out loud"].iter().fold(what, |what, tail| what.strip_suffix(tail).unwrap_or(what));
        return kind(what).map(|kind| json!({ "action": "reps", "target": kind.name }));
    }
    let asked = of(&["how many ", "wie viele "])?;
    KINDS.iter().find_map(|kind| {
        let rest = std::iter::once(kind.name.replace('-', " ")).chain(kind.said.iter().map(|said| said.to_string())).find_map(|name| asked.strip_prefix(&name).map(str::to_string))?;
        let done = ["did i do", "have i done", "did i manage", "do i have", "habe ich gemacht", "habe ich geschafft"].iter().find_map(|did| rest.trim().strip_prefix(did))?;
        matches!(done.trim(), "" | "today" | "this week" | "in all" | "so far" | "heute" | "diese woche" | "insgesamt").then(|| json!({ "action": "reps", "target": kind.name, "question": done.trim() }))
    })
}

/// The height of what moves (up is more), and how broad he stands in the picture, where the look shows both. (The outline's upper edge
/// follows a body that goes up and down in nearly every look; the points of the shoulders are missing in every third one: measured on
/// pictures, 2027-01-02.)
fn height(person: &Person, moves: Moves) -> Option<(f32, f32)> {
    let up = match moves {
        Moves::Body => -person.rect.top(),
        Moves::Arms | Moves::Forearm => {
            let body = person.body.as_ref()?;
            let above = |n: usize, of: f32| body.point(n).map(|at| of - at.y);
            if moves == Moves::Arms {
                let (shoulders, _) = body.shoulders()?;
                (above(15, shoulders.y)? + above(16, shoulders.y)?) / 2.0
            } else {
                let arm = |elbow: usize| body.point(elbow).and_then(|at| above(elbow + 2, at.y));
                match (arm(13), arm(14)) {
                    (Some(a), Some(b)) => a.max(b),
                    (a, b) => a.or(b)?,
                }
            }
        }
    };
    (person.rect.width() > 10.0).then_some((up, person.rect.width()))
}

/// Counts how often something went down and came up again (or up and down: what comes first is the way there).
struct Counter {
    least: f32,
    /// The reading before this one.
    before: Option<f32>,
    /// How broad he stands there.
    width: Option<f32>,
    /// He stands ready: nothing moved for a moment. What he did to get there does not count.
    ready: Option<(u64, f32, f32)>,
    began: bool,
    /// The last turning point and the furthest since, and which way it goes.
    turned: f32,
    furthest: f32,
    up: Option<bool>,
    /// How far each one went, from the second on a measure for the next.
    spans: Vec<f32>,
    count: usize,
    last: u64,
}

impl Counter {
    fn new(least: f32) -> Self {
        Self { least, before: None, width: None, ready: None, began: false, turned: 0.0, furthest: 0.0, up: None, spans: Vec::new(), count: 0, last: 0 }
    }

    /// A reading at `now` (milliseconds); the new count, where one more is done.
    fn reads(&mut self, up: f32, width: f32, now: u64) -> Option<usize> {
        let w = *self.width.get_or_insert(width);
        // (Settled slowly, and not at all once it goes.)
        let w = if self.began { w } else { w + (width - w) * 0.2 };
        self.width = Some(w);
        let at = up / w;
        // (A body read somewhere else for one look is no movement: what goes this far comes back, or stays there for a second look.)
        if self.before.replace(at).is_some_and(|before| (at - before).abs() > 2.5) {
            return None;
        }
        if !self.began {
            let (since, low, high) = *self.ready.get_or_insert((now, at, at));
            let (low, high) = (low.min(at), high.max(at));
            if high - low > self.least * 0.35 {
                self.ready = Some((now, at, at));
            } else if now.saturating_sub(since) >= 800 {
                (self.began, self.turned, self.furthest, self.last) = (true, at, at, now);
            } else {
                self.ready = Some((since, low, high));
            }
            return None;
        }
        let back = self.least * 0.5;
        match self.up {
            None if (at - self.turned).abs() > back => (self.up, self.furthest) = (Some(at > self.turned), at),
            Some(up) if (at > self.furthest) == up => self.furthest = at,
            Some(up) if (self.furthest - at).abs() > back => {
                // It has turned: this half went from the last turning point to the furthest.
                let span = (self.furthest - self.turned).abs();
                (self.turned, self.furthest, self.up) = (self.furthest, at, Some(!up));
                if span >= self.least {
                    return self.half(span, now);
                }
            }
            _ => {}
        }
        None
    }

    /// Half of one is done; with the first half of the way back it counts.
    fn half(&mut self, span: f32, now: u64) -> Option<usize> {
        // (Every second turning point: there, and back is under way. One that goes twice as far as all before it is Sir getting up.)
        let usual = { let mut all = self.spans.clone(); all.sort_by(f32::total_cmp); all.get(all.len() / 2).copied() };
        if self.spans.len() > 2 && usual.is_some_and(|usual| span > usual * 1.9) {
            return None;
        }
        self.spans.push(span);
        if self.spans.len() % 2 == 1 {
            (self.count, self.last) = (self.count + 1, now);
            return Some(self.count);
        }
        None
    }
}

static COUNTING: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);
type Speaks = Box<dyn Fn(&str) + Send + Sync>;
static SPEAKS: OnceLock<Speaks> = OnceLock::new();

/// How a number reaches his voice at once (from `lib.rs`).
pub(super) fn install(speaks: Speaks) {
    let _ = SPEAKS.set(speaks);
}

pub(super) fn running() -> bool {
    lock(&COUNTING).as_ref().is_some_and(|on| on.load(Ordering::Acquire))
}

fn of_them(n: usize, name: &str) -> String {
    let name = if n == 1 { name.strip_suffix("es").filter(|one| one.ends_with("ss")).or(name.strip_suffix('s')).unwrap_or(name) } else { name };
    format!("{} {name}", crate::kit_notes::capitalised(&crate::hud_board::number_words(n)))
}

/// What is kept of one exercise: [day, how many] for each set.
fn kept(name: &str) -> Vec<(chrono::NaiveDate, usize)> {
    crate::kit::get("reps", name).and_then(|kept| serde_json::from_value(kept).ok()).unwrap_or_default()
}

/// The set is over: what he says of it. (`kept`: the sets before it.)
fn told(name: &str, count: usize, before: &[(chrono::NaiveDate, usize)], today: chrono::NaiveDate) -> String {
    let best = before.iter().map(|(_, n)| *n).max();
    let more = match best {
        _ if count == 0 => return format!("I saw no {name}, Sir."),
        Some(best) if count > best => format!(" {} more than ever before.", crate::kit_notes::capitalised(&crate::hud_board::number_words(count - best))),
        _ => {
            let all = count + before.iter().filter(|(day, _)| *day == today).map(|(_, n)| n).sum::<usize>();
            if all > count { format!(" That makes {} today.", crate::hud_board::number_words(all)) } else { String::new() }
        }
    };
    format!("{}, Sir.{more}", of_them(count, name))
}

/// "How many squats did I do this week?"
fn how_many(name: &str, when: &str, kept: &[(chrono::NaiveDate, usize)], today: chrono::NaiveDate) -> String {
    use chrono::Datelike;
    let (words, from) = match when {
        "this week" | "diese woche" => (" this week", today - chrono::Duration::days(today.weekday().num_days_from_monday().into())),
        "in all" | "insgesamt" => (" in all", chrono::NaiveDate::MIN),
        _ => (" today", today),
    };
    let sets: Vec<usize> = kept.iter().filter(|(day, _)| *day >= from).map(|(_, n)| *n).collect();
    match sets.iter().sum::<usize>() {
        0 => format!("No {name}{words} that I counted, Sir."),
        n if sets.len() > 1 => format!("{}{words}, Sir, in {} sets.", of_them(n, name), crate::hud_board::number_words(sets.len())),
        n => format!("{}{words}, Sir.", of_them(n, name)),
    }
}

/// Ends the count, or says how many there were.
pub(super) fn without_a_look(args: &Value) -> Result<String, String> {
    let target = args["target"].as_str().unwrap_or("");
    if target == "stop" {
        // (The total is told where it is counted.)
        lock(&COUNTING).as_ref().map(|on| on.store(false, Ordering::Release)).ok_or("I'm not counting anything, Sir.")?;
        return Ok(crate::kit::say("The set is over.", ""));
    }
    let kind = kind(target).ok_or("Which exercise, Sir?")?;
    Ok(how_many(kind.name, args["question"].as_str().unwrap_or(""), &kept(kind.name), chrono::Local::now().date_naive()))
}

/// Begins to count. (`camera` holds it open for as long as he does.)
pub(super) fn begin(session: Arc<Session>, args: &Value, camera: super::Glance) -> Result<String, String> {
    let kind = kind(args["target"].as_str().unwrap_or("")).ok_or("Which exercise shall I count, Sir?")?;
    let on = Arc::new(AtomicBool::new(true));
    if let Some(before) = lock(&COUNTING).replace(on.clone()) {
        before.store(false, Ordering::Release);
    }
    tokio::spawn(async move {
        let _camera = camera;
        let count = counts(&session, kind, &on).await;
        // (Another count has begun meanwhile: that one speaks.)
        if lock(&COUNTING).as_ref().is_some_and(|now| !Arc::ptr_eq(now, &on)) {
            return;
        }
        lock(&COUNTING).take();
        let (today, mut before) = (chrono::Local::now().date_naive(), kept(kind.name));
        crate::announcements::say(told(kind.name, count, &before, today));
        if count > 0 {
            before.push((today, count));
            let from = before.len().saturating_sub(400);
            let _ = crate::kit::put("reps", kind.name, &json!(before[from..]));
        }
    });
    Ok("Ready when you are, Sir.".into())
}

/// Looks on until Sir stops: how many it were.
async fn counts(session: &Session, kind: &Kind, on: &AtomicBool) -> usize {
    /// So long without another one, and the set is over; so long without a first one, and there is none.
    const OVER: u64 = 9_000;
    const NONE: u64 = 45_000;
    let (mut counter, began) = (Counter::new(kind.least), session.now());
    while on.load(Ordering::Acquire) && !session.stop.is_cancelled() {
        for side in session.sides() {
            for sample in session.look(side, super::Want::default(), 4, false, Duration::from_millis(1500)).await {
                let look = &sample.scene.look;
                let who = sample.scene.sir.and_then(|n| look.people.get(n)).or_else(|| look.people.iter().max_by(|a, b| a.rect.area().total_cmp(&b.rect.area())));
                let Some((up, width)) = who.and_then(|who| height(who, kind.moves)) else { continue };
                if let Some(n) = counter.reads(up, width, sample.scene.at.unwrap_or_else(|| session.now())) {
                    if let Some(speaks) = SPEAKS.get() {
                        speaks(&format!("{}.", crate::kit_notes::capitalised(&crate::hud_board::number_words(n))));
                    }
                }
            }
        }
        let quiet = session.now().saturating_sub(if counter.count > 0 { counter.last } else { began });
        if quiet > if counter.count > 0 { OVER } else { NONE } {
            break;
        }
    }
    counter.count
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A body that moves as `way` says (seconds → heights, as often as he is broad), read `fps` times a second with a little noise.
    fn counted(least: f32, fps: f32, seconds: f32, way: impl Fn(f32) -> f32) -> usize {
        let mut counter = Counter::new(least);
        for k in 0..(seconds * fps) as usize {
            let t = k as f32 / fps;
            let noise = ((k * 7919 % 13) as f32 / 13.0 - 0.5) * 0.06;
            counter.reads((way(t) + noise) * 80.0, 80.0 + noise * 60.0, (t * 1000.0) as u64);
        }
        counter.count
    }

    /// `n` times down and up in `each` seconds from second two on, `deep` times as far as he is broad.
    fn reps(n: usize, each: f32, deep: f32) -> impl Fn(f32) -> f32 {
        move |t| if t < 2.0 || t > 2.0 + n as f32 * each { 0.0 } else { -deep * (1.0 - ((t - 2.0) / each * std::f32::consts::TAU).cos()) / 2.0 }
    }

    #[test]
    fn what_goes_down_and_up_is_counted() {
        for (n, each, deep) in [(1, 2.0, 1.2), (10, 2.0, 1.2), (12, 1.3, 0.9), (7, 4.0, 1.4), (30, 1.0, 0.8)] {
            for fps in [6.0, 10.0, 20.0] {
                let end = 4.0 + n as f32 * each;
                assert_eq!(counted(0.45, fps, end, reps(n, each, deep)), n, "{n} of {each} s, {deep} deep, {fps} a second");
            }
        }
        // Up first, as sit-ups go.
        let sits = reps(8, 2.5, 1.0);
        assert_eq!(counted(0.45, 10.0, 24.0, move |t| -sits(t)), 8);
    }

    #[test]
    fn what_is_no_rep_is_not_counted() {
        // He stands there and sways.
        assert_eq!(counted(0.45, 10.0, 30.0, |t| (t * 2.0).sin() * 0.1), 0);
        // He walks into place before it, and only then stands still.
        let five = reps(5, 2.0, 1.0);
        assert_eq!(counted(0.45, 10.0, 24.0, move |t| if t < 4.0 { (t * 3.0).sin() * 1.5 } else { five(t - 4.0) }), 5);
        // After push-ups he gets up: once, and much further than any of them.
        let ten = reps(10, 1.6, 0.6);
        assert_eq!(counted(0.35, 10.0, 24.0, move |t| if t > 19.5 { ((t - 19.5) * 2.0).min(3.5) } else { ten(t) }), 10);
    }

    #[test]
    fn exercises_are_named() {
        let to = |said: &str| command(said).map(|args| (args["target"].as_str().unwrap().to_string(), args["question"].as_str().map(str::to_string)));
        assert_eq!(to("count my squats"), Some(("squats".into(), None)));
        assert_eq!(to("can you count my push ups please"), Some(("push-ups".into(), None)));
        assert_eq!(to("zähl meine liegestütze"), Some(("push-ups".into(), None)));
        assert_eq!(to("how many push ups did i do today"), Some(("push-ups".into(), Some("today".into()))));
        assert_eq!(to("how many squats have i done this week"), Some(("squats".into(), Some("this week".into()))));
        for other in ["count my fingers", "count the days", "stop counting", "how many squats are good", "count my money", "how many fingers am i holding up"] {
            assert_eq!(command(other), None, "{other}");
        }
    }

    #[test]
    fn a_set_is_told() {
        let day = |d: u32| chrono::NaiveDate::from_ymd_opt(2027, 1, d).unwrap();
        assert_eq!(told("squats", 12, &[], day(5)), "Twelve squats, Sir.");
        assert_eq!(told("squats", 1, &[(day(4), 9)], day(5)), "One squat, Sir.");
        assert_eq!(told("squats", 12, &[(day(4), 9)], day(5)), "Twelve squats, Sir. Three more than ever before.");
        assert_eq!(told("squats", 8, &[(day(4), 20), (day(5), 10)], day(5)), "Eight squats, Sir. That makes eighteen today.");
        assert_eq!(told("push-ups", 0, &[], day(5)), "I saw no push-ups, Sir.");
        assert_eq!(how_many("squats", "this week", &[(day(1), 50), (day(4), 10), (day(5), 12)], day(6)), "Twenty-two squats this week, Sir, in two sets.");
        assert_eq!(how_many("squats", "", &[(day(4), 10)], day(6)), "No squats today that I counted, Sir.");
    }
}
