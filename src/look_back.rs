//! "How was my year?": what J.A.I. kept of a stretch of time, in one window (`gui_look_back`): round a clock
//! the hours in which Sir spoke to him, on a strip every single day, and beside them the figures. It reads what
//! others keep anyway (orders, games, songs, chess, the time at the screen) and keeps nothing of its own.

use crate::earth::group_digits;
use crate::kit::say;
use crate::pattern::{re, Regex};
use crate::tools::ToolContext;
use chrono::{DateTime, Datelike, Days, Local, Months, NaiveDate, Timelike};
use serde_json::{json, Value};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Instant;

pub struct Review {
    pub title: String,
    /// Orders by the hour of the day.
    pub hours: [u32; 24],
    /// Orders on each day, from the first there is.
    pub days: Vec<(NaiveDate, u32)>,
    /// The figures beside them.
    pub rows: Vec<(&'static str, String)>,
    pub opened: Instant,
}

static OPEN: Mutex<Option<Arc<Review>>> = Mutex::new(None);

pub fn shown() -> Option<Arc<Review>> {
    OPEN.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

pub fn close() {
    *OPEN.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// "How was my year?", "recap of the month", "mein Jahresrückblick"; "how many orders did I give you this year?"
/// (`ask`: the answer alone, without the window).
pub fn command(s: &str) -> Option<Value> {
    static BACK: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:please )?(?:how (?:was|has) (?:(?:my|our|the|this) )?(?P<last>last )?(?P<a>year|month|week)(?: been)?(?: (?:with you|together|so far|for me))*",
            r"|(?:(?:show|give) me |open )?(?:(?:a|the|my|our) )?(?:recap|review|look back) (?:of|at|on) (?:(?:my|our|the|this) )?(?P<last2>last )?(?P<b>year|month|week)",
            r"|(?:recap|sum up) (?:my|our|the|this) (?P<last3>last )?(?P<c>year|month|week)",
            r"|(?:(?:show|give) me |open )?(?:my|our|the) (?P<d>year|month|week) (?:in review|in numbers|recap|with you|together)",
            r"|(?:show me|open) (?:my|our) (?P<e>year)|what did (?:i|we) do this (?P<f>year)",
            r"|wie war (?:(?:mein|unser|meine|unsere|das|die|der|dieses|diese|dieser) )?(?P<last4>letzte[rs]? )?(?P<g>jahr|monat|woche)(?: (?:mit dir|bisher|bis jetzt))*",
            r"|(?:zeige? mir |öffne )?(?:(?:mein|meinen|unser|unseren|den|einen) )?(?P<h>jahr|monat|woche)e?n?s?rückblick",
            r"|zeige? mir (?:mein|unser) (?P<i>jahr)|(?:ein(?:en)? )?rückblick auf (?:mein|meine|meinen|unser|das|die|den) (?P<j>jahr|monat|woche))$",
        ))
    });
    static MANY: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:how many (?:orders|commands) (?:did|have) i (?:give|given) you|how often (?:did|have) i (?:talk|talked|speak|spoken) to you)(?: (?:in )?this (?P<a>year|month|week))?(?: so far)?$",
            r"|^wie (?:oft habe ich(?: diese[ns]? (?P<b>jahr|monat|woche))? mit dir (?:geredet|gesprochen)|viele befehle habe ich dir(?: diese[ns]? (?P<c>jahr|monat|woche))? gegeben)$",
        ))
    });
    let (c, ask) = BACK.captures(s).map(|c| (c, false)).or_else(|| MANY.captures(s).map(|c| (c, true)))?;
    let named = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"].iter().find_map(|name| c.name(name)).map_or("year", |m| m.as_str());
    let span = match named {
        "month" | "monat" => "month",
        "week" | "woche" => "week",
        _ => "year",
    };
    let last = ["last", "last2", "last3", "last4"].iter().any(|name| c.name(name).is_some());
    let mut args = json!({ "span": span });
    if last {
        args["last"] = true.into();
    }
    if ask {
        args["ask"] = "orders".into();
    }
    Some(args)
}

/// The first and the last day meant, and what the window is called. In the first days of a year or a month the
/// one that has just ended is meant.
fn stretch(span: &str, last: bool, today: NaiveDate) -> (NaiveDate, NaiveDate, String) {
    match span {
        "week" => {
            let to = if last { today - Days::new(7) } else { today };
            (to - Days::new(6), to, if last { "Your last week".into() } else { "Your week".into() })
        }
        "month" => {
            let this = today.with_day(1).unwrap_or(today);
            let from = if last || today.day() <= 3 { this - Months::new(1) } else { this };
            (from, today.min(from + Months::new(1) - Days::new(1)), format!("Your {}", from.format("%B")))
        }
        _ => {
            let year = today.year() - i32::from(last || of_the_year(today) == "last year");
            let day = |month, day| NaiveDate::from_ymd_opt(year, month, day).unwrap_or(today);
            (day(1, 1), today.min(day(12, 31)), format!("Your {year}"))
        }
    }
}

/// "Of the year": in the first week of a year the one that has just ended.
pub(crate) fn of_the_year(today: NaiveDate) -> &'static str {
    if today.ordinal() <= 7 { "last year" } else { "this year" }
}

/// What is kept of a stretch of days.
#[derive(Default)]
struct Kept {
    orders: Vec<DateTime<Local>>,
    screen_secs: u64,
    /// Games with their minutes.
    games: Vec<(String, f64)>,
    /// The artist of each song heard.
    songs: Vec<String>,
    /// Games of chess, and how many of them he won.
    chess: (usize, usize),
}

fn read(db: &str, from: NaiveDate, to: NaiveDate) -> Kept {
    use crate::music_memory::his_day;
    let inside = |at: DateTime<Local>| (from..=to).contains(&his_day(at));
    let mut kept = Kept::default();
    if let Ok(conn) = rusqlite::Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY) {
        let texts = |sql: &str, with: &[&dyn rusqlite::ToSql]| -> Vec<String> {
            conn.prepare(sql).and_then(|mut asked| asked.query_map(with, |row| row.get(0))?.collect()).unwrap_or_default()
        };
        let (a, b) = (from.to_string(), (to + Days::new(2)).to_string());
        kept.orders = texts("SELECT timestamp FROM conversation_logs WHERE role = 'user' AND timestamp >= ?1 AND timestamp < ?2 ORDER BY timestamp", &[&a, &b])
            .iter()
            .filter_map(|at| Some(DateTime::parse_from_rfc3339(at).ok()?.with_timezone(&Local)))
            .filter(|at| inside(*at))
            .collect();
        kept.screen_secs = conn.query_row("SELECT SUM(seconds) FROM screen_time WHERE day BETWEEN ?1 AND ?2", [&a, &to.to_string()], |row| row.get::<_, Option<i64>>(0)).ok().flatten().unwrap_or(0).max(0) as u64;
        let second = |day: NaiveDate| day.and_hms_opt(5, 0, 0).and_then(|at| at.and_local_timezone(Local).earliest()).map_or(0, |at| at.timestamp());
        kept.songs = texts("SELECT artist FROM songs_heard WHERE at >= ?1 AND at < ?2", &[&second(from), &second(to + Days::new(1))]);
    }
    for (key, minutes, _) in crate::kit::list("playtime") {
        let Some((day, title)) = key.split_once('|') else { continue };
        if day.parse().is_ok_and(|day: NaiveDate| (from..=to).contains(&day)) {
            let minutes = minutes.as_f64().unwrap_or(0.0);
            match kept.games.iter_mut().find(|(game, _)| game == title) {
                Some((_, all)) => *all += minutes,
                None => kept.games.push((title.to_string(), minutes)),
            }
        }
    }
    for (_, game, _) in crate::kit::list("chess_result") {
        if game["at"].as_i64().and_then(|at| DateTime::from_timestamp(at, 0)).is_some_and(|at| inside(at.with_timezone(&Local))) {
            kept.chess.0 += 1;
            kept.chess.1 += usize::from(game["how"] == "won");
        }
    }
    kept
}

fn time(minutes: f64) -> String {
    if minutes < 90.0 { format!("{minutes:.0} min") } else { format!("{:.0} h", minutes / 60.0) }
}

/// None: Sir said nothing to him in that time.
fn review(title: String, to: NaiveDate, mut kept: Kept) -> Option<Review> {
    let mut hours = [0; 24];
    let first = crate::music_memory::his_day(*kept.orders.first()?);
    let mut days: Vec<(NaiveDate, u32)> = first.iter_days().take_while(|day| *day <= to).map(|day| (day, 0)).collect();
    for at in &kept.orders {
        hours[at.hour() as usize] += 1;
        let day = (crate::music_memory::his_day(*at) - first).num_days() as usize;
        if let Some((_, n)) = days.get_mut(day) {
            *n += 1;
        }
    }
    let row = days.iter().fold((0, 0), |(run, most), (_, n)| if *n > 0 { (run + 1, most.max(run + 1)) } else { (0, most) }).1;
    let (busiest, most) = days.iter().copied().max_by_key(|(_, n)| *n)?;
    let mut rows = vec![("DAYS WITH AN ORDER", format!("{} of {}", days.iter().filter(|(_, n)| *n > 0).count(), days.len()))];
    if row > 1 {
        rows.push(("DAYS IN A ROW", row.to_string()));
    }
    rows.push(("BUSIEST DAY", format!("{}, {most}", busiest.format("%-d %b"))));
    if kept.screen_secs >= 3600 {
        rows.push(("AT THE SCREEN", time(kept.screen_secs as f64 / 60.0)));
    }
    kept.games.sort_by(|a, b| b.1.total_cmp(&a.1));
    if let Some((game, minutes)) = kept.games.first().filter(|(_, minutes)| *minutes >= 1.0) {
        rows.push(("IN GAMES", time(kept.games.iter().map(|(_, minutes)| minutes).sum())));
        rows.push(("PLAYED MOST", format!("{}, {}", short(game), time(*minutes))));
    }
    if !kept.songs.is_empty() {
        rows.push(("SONGS HEARD", group_digits(kept.songs.len() as i64)));
        let mut by: Vec<(&str, usize)> = Vec::new();
        for artist in kept.songs.iter().map(|artist| crate::lyric_source::lead(artist)).filter(|artist| !artist.is_empty()) {
            match by.iter_mut().find(|(other, _)| other.eq_ignore_ascii_case(artist)) {
                Some((_, n)) => *n += 1,
                None => by.push((artist, 1)),
            }
        }
        if let Some((artist, n)) = by.iter().max_by_key(|(_, n)| *n).filter(|(_, n)| *n > 1) {
            rows.push(("HEARD MOST", format!("{}, {n}", short(artist))));
        }
    }
    if kept.chess.0 > 0 {
        rows.push(("CHESS GAMES WON", format!("{} of {}", kept.chess.1, kept.chess.0)));
    }
    Some(Review { title, hours, days, rows, opened: Instant::now() })
}

/// A name that fits beside its label.
fn short(name: &str) -> String {
    if name.chars().count() <= 20 { name.to_string() } else { format!("{}…", name.chars().take(18).collect::<String>().trim_end()) }
}

fn told(review: &Review) -> String {
    let (all, active) = (review.hours.iter().sum::<u32>(), review.days.iter().filter(|(_, n)| *n > 0).count());
    let peak = (0..24).max_by_key(|hour| (review.hours[*hour], 24 - hour)).unwrap_or(0);
    let most = if all >= 10 { format!(", most of them between {peak}:00 and {}:00", (peak + 1) % 24) } else { String::new() };
    format!("{} order{} on {active} day{}, Sir{most}.", all, if all == 1 { "" } else { "s" }, if active == 1 { "" } else { "s" })
}

pub async fn run(ctx: &ToolContext, args: &Value) -> Result<String, String> {
    let today = crate::music_memory::his_day(Local::now());
    let (from, to, title) = stretch(args["span"].as_str().unwrap_or("year"), args["last"] == true, today);
    let db = ctx.config.read(|c| c.memory_db_path.clone());
    let kept = tokio::task::spawn_blocking(move || read(&db, from, to)).await.map_err(|e| e.to_string())?;
    let Some(review) = review(title, to, kept) else { return Ok(say("Nothing is kept of that time.", "I have nothing from that time, Sir.")) };
    let line = told(&review);
    let text = review.rows.iter().map(|(what, much)| format!("{what}  \u{00B7}  {much}")).collect::<Vec<_>>().join("\n");
    if args["ask"].is_null() {
        *OPEN.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(review));
        crate::gui::refresh();
    }
    Ok(say(format!("{line}\n{text}"), line))
}

/// Made-up orders of ten weeks, for the pictures.
#[cfg(test)]
pub(crate) fn sample() -> Review {
    use crate::fireworks::chance;
    let to = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
    let mut orders = Vec::new();
    for day in 0..73u32 {
        let many = if chance(day, 1) < 0.12 { 0 } else { (6.0 + 70.0 * chance(day, 2).powi(2) + if day == 41 { 60.0 } else { 0.0 }) as u32 };
        for n in 0..many {
            let hour = 5.2 + 20.0 * (1.0 - chance(day * 211 + n, 3).powf(2.2));
            let at = (to - Days::new(72 - u64::from(day))).and_hms_opt(0, 0, 0).unwrap() + chrono::Duration::minutes((hour * 60.0) as i64);
            orders.push(at.and_local_timezone(Local).earliest().unwrap());
        }
    }
    orders.sort();
    let songs = (0..412).map(|n| ["Iron Maiden", "Judas Priest, Somebody", "Helloween", "Rainbow"][(chance(n, 4).powi(2) * 4.0) as usize].to_string()).collect();
    review("Your 2026".into(), to, Kept { orders, screen_secs: 1_460_000, games: vec![("Minecraft".into(), 3_720.0), ("Some Other Game".into(), 610.0)], songs, chess: (9, 4) }).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_look_back_is_asked_for_in_many_words() {
        for (said, span) in [
            ("How was my year?", "year"), ("how was my year with you", "year"), ("recap my year", "year"), ("show me my year in review", "year"), ("a look back at the year", "year"), ("show me our year together", "year"),
            ("what did I do this year", "year"), ("how was my month", "month"), ("recap of the week", "week"), ("how has my week been", "week"), ("Wie war mein Jahr?", "year"), ("Zeig mir meinen Jahresrückblick", "year"),
            ("Wochenrückblick", "week"), ("Monatsrückblick", "month"), ("Rückblick auf mein Jahr", "year"), ("wie war meine Woche", "week"),
        ] {
            assert_eq!(command(&crate::intents::normalize_phrase(said)), Some(json!({ "span": span })), "{said}");
        }
        assert_eq!(command("how was my last month"), Some(json!({"span": "month", "last": true})));
        assert_eq!(command("how many orders did i give you this year"), Some(json!({"span": "year", "ask": "orders"})));
        assert_eq!(command("wie oft habe ich diese woche mit dir geredet"), Some(json!({"span": "week", "ask": "orders"})));
        for said in ["how was the film", "show me my week", "how was school", "what did i do today", "how was the year 1989", "recap the match"] {
            assert_eq!(command(said), None, "{said}");
        }
    }

    #[test]
    fn a_year_that_has_just_ended_is_the_one_meant() {
        let day = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
        assert_eq!(stretch("year", false, day(2026, 12, 31)), (day(2026, 1, 1), day(2026, 12, 31), "Your 2026".into()));
        assert_eq!(stretch("year", false, day(2027, 1, 1)), (day(2026, 1, 1), day(2026, 12, 31), "Your 2026".into()));
        assert_eq!(stretch("year", false, day(2027, 1, 20)), (day(2027, 1, 1), day(2027, 1, 20), "Your 2027".into()));
        assert_eq!(stretch("month", false, day(2027, 1, 2)), (day(2026, 12, 1), day(2026, 12, 31), "Your December".into()));
        assert_eq!(stretch("week", true, day(2027, 1, 10)), (day(2026, 12, 28), day(2027, 1, 3), "Your last week".into()));
    }

    #[test]
    fn the_figures_are_counted_from_what_is_kept() {
        let year = sample();
        let row = |name: &str| year.rows.iter().find(|(what, _)| *what == name).map(|(_, much)| much.clone());
        assert_eq!(year.hours.iter().sum::<u32>(), year.days.iter().map(|(_, n)| n).sum::<u32>());
        assert_eq!((row("AT THE SCREEN"), row("IN GAMES"), row("PLAYED MOST"), row("CHESS GAMES WON")), (Some("406 h".into()), Some("72 h".into()), Some("Minecraft, 62 h".into()), Some("4 of 9".into())));
        assert!(row("HEARD MOST").is_some_and(|most| most.starts_with("Iron Maiden, ")), "{:?}", year.rows);
        assert!(told(&year).contains(" orders on ") && told(&year).ends_with(":00."), "{}", told(&year));
        assert!(review("Your 2020".into(), NaiveDate::from_ymd_opt(2020, 12, 31).unwrap(), Kept::default()).is_none());
    }
}
