//! Widgets on Sir's TV and on his desktop (he, 2026-12-30: "I also want widgets on the TV and my screen … weather
//! information or a clock or so", and "I also want JAI to be able to build its own widgets if the widget I request isn't
//! there yet"). A `Widget` is what he asked for once; its `Tile` is what it shows at the moment, in figures, lines and
//! rows, drawn beside J.A.I. on the TV (`assets/tv.html`) and on the desktop (`gui_tiles`). One he has not got he builds:
//! he looks for what answers it among his own abilities, else on the web, and asks that again and again.

use crate::crash_guard::{clip, lock};
use crate::kit::say;
use crate::location_engine::{weather_code_text, CurrentWeather, HourWeather};
use crate::pattern::{re, Regex};
use crate::tools::ToolContext;
use chrono::{Local, NaiveDateTime};
use eframe::egui::ColorImage;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};
use tracing::{info, warn};

pub const TOOL: &str = "screen_widgets";
const KIND: &str = "screen_widget";
/// What else is kept of them: that the first ones were put up, and those Sir put away all at once.
const MARKS: &str = "screen_widgets";
/// As many as stand on one screen.
const MOST: usize = 12;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum What {
    Clock,
    Weather,
    Day,
    Music,
    Timers,
    Pc,
    /// Built by himself: what `question` is answered with.
    #[default]
    Asks,
}

/// What he has ready, and what Sir may call it.
const KNOWN: [(&str, What, &[&str]); 6] = [
    ("clock", What::Clock, &["time", "date", "clock and date", "clock with date", "clock with the date", "digital clock", "watch", "uhr", "uhrzeit", "zeit", "datum"]),
    ("weather", What::Weather, &["weather forecast", "forecast", "weather information", "weather info", "weather report", "temperature", "temperature outside", "wetter", "wettervorhersage", "vorhersage"]),
    ("day", What::Day, &["calendar", "agenda", "appointments", "next appointment", "next appointments", "schedule", "plan for today", "today", "kalender", "termine", "nächste termine", "tagesplan"]),
    ("music", What::Music, &["song", "current song", "now playing", "whats playing", "what is playing", "playing song", "musik", "lied", "aktuelles lied"]),
    ("timers", What::Timers, &["timer", "running timers", "running timer"]),
    ("pc", What::Pc, &["pc stats", "pc status", "pc load", "pc performance", "computer", "computer stats", "system", "system stats", "system status", "system load", "performance", "stats", "cpu", "gpu", "ram", "cpu and gpu", "processor", "graphics card", "hardware", "pc auslastung", "auslastung"]),
];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Widget {
    /// As Sir calls it: "clock", "bitcoin price".
    pub name: String,
    pub what: What,
    /// What is asked for it again and again, and how often (`What::Asks`; seconds): on the web, or of himself alone.
    pub question: String,
    pub every: u64,
    pub web: bool,
    pub tv: bool,
    pub screen: bool,
    /// Where Sir put it on his screens (its top left corner in pixels over all of them).
    pub at: Option<[i32; 2]>,
    /// 1: as large as he makes them. On the TV its own, once the two were told apart.
    pub size: f32,
    pub tv_size: Option<f32>,
    /// The monitor of his it is to stand on, as he counts them, until it has its place there.
    pub monitor: Option<usize>,
    /// In front of every other window, not on the desktop behind them.
    pub front: bool,
    /// On the TV: right of J.A.I., not left.
    pub right: bool,
    /// The older one stands first.
    pub turn: u64,
}

impl Widget {
    fn size_there(&self) -> f32 {
        self.tv_size.unwrap_or(self.size).clamp(LEAST, 1.3)
    }
}

/// How small and how large one may be on the PC.
const LEAST: f32 = 0.7;
const LARGEST: f32 = 3.0;

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Row {
    pub left: String,
    pub right: String,
    /// A bar under it: how full (0 … 1).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub share: Option<f32>,
    /// The time left until then stands at its right (ms since 1970).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub until: Option<i64>,
}

fn row(left: impl Into<String>, right: impl Into<String>) -> Row {
    Row { left: left.into(), right: right.into(), share: None, until: None }
}

/// What a widget shows at the moment.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Tile {
    pub label: String,
    /// A clock, which whoever draws it keeps running: how far its time is ahead of UTC (s).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clock: Option<i32>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub twelve: bool,
    /// The figure, and what stands small beside it.
    pub big: String,
    pub after: String,
    pub line: String,
    pub rows: Vec<Row>,
    /// A drawing beside the figure: lines on a field of 24 by 24.
    pub icon: Vec<Vec<[f32; 2]>>,
    /// The song whose picture stands above its name (`cover`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub cover: String,
    /// The last look failed: this is what was true before.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub old: bool,
    /// Nothing to show now (no music plays, no timer runs).
    #[serde(skip)]
    pub empty: bool,
}

// ------------------------------------------------------------------------------------------ what stands there ----

struct Held {
    tile: Tile,
    next: Instant,
    /// Looks that failed one after another.
    failed: u32,
    looking: bool,
    /// Still being built: nothing was found for it yet.
    new: bool,
}

#[derive(Default)]
struct State {
    widgets: Option<Vec<Widget>>,
    held: Option<HashMap<String, Held>>,
}

static STATE: Mutex<State> = Mutex::new(State { widgets: None, held: None });
/// One more with every change of what stands there or of what it shows.
static CHANGES: AtomicU64 = AtomicU64::new(1);

pub fn changes() -> u64 {
    CHANGES.load(Ordering::Acquire)
}

/// `window`: a new one is to come up. (What merely changes waits for the board's next frame: beside a game it is not called up.)
fn changed(window: bool) {
    CHANGES.fetch_add(1, Ordering::AcqRel);
    if window { crate::gui::sync_windows() } else { crate::gui::refresh() }
}

/// Sir's widgets, the oldest first.
pub fn all() -> Vec<Widget> {
    lock(&STATE)
        .widgets
        .get_or_insert_with(|| {
            let mut kept: Vec<Widget> = crate::kit::list(KIND).into_iter().filter_map(|(_, v, _)| serde_json::from_value(v).ok()).collect();
            kept.sort_by_key(|w| w.turn);
            kept
        })
        .clone()
}

fn named(name: &str) -> Option<Widget> {
    all().into_iter().find(|w| w.name == name)
}

/// One change of them at a time, from the reading to the writing.
static KEEPING: Mutex<()> = Mutex::new(());

/// Changes the widget of that name, if it still stands somewhere.
fn change(name: &str, with: impl FnOnce(&mut Widget)) {
    let _one = lock(&KEEPING);
    if let Some(mut widget) = named(name) {
        with(&mut widget);
        store(widget);
    }
}

/// Keeps `widget` as it is now, or lets it go where it stands nowhere any more.
fn keep(widget: Widget) {
    let _one = lock(&KEEPING);
    store(widget);
}

fn store(mut widget: Widget) {
    let mut all = all();
    widget.size = if widget.size.is_finite() { widget.size.clamp(LEAST, LARGEST) } else { 1.0 };
    let gone = !widget.tv && !widget.screen;
    let at = all.iter().position(|w| w.name == widget.name);
    let comes = widget.screen && !at.is_some_and(|at| all[at].screen);
    match at {
        Some(at) if gone => drop(all.remove(at)),
        Some(at) => all[at] = widget.clone(),
        None if gone => {}
        None => {
            widget.turn = all.iter().map(|w| w.turn).max().unwrap_or(0) + 1;
            all.push(widget.clone());
        }
    }
    if gone {
        crate::kit::remove(KIND, &widget.name);
    } else if let Err(e) = crate::kit::put(KIND, &widget.name, &json!(widget)) {
        warn!("[WIDGETS] '{}' could not be kept: {e}", widget.name);
    }
    let mut state = lock(&STATE);
    if gone {
        state.held.get_or_insert_with(HashMap::new).remove(&widget.name);
    }
    state.widgets = Some(all);
    drop(state);
    changed(comes);
}

/// Sir put it somewhere else on his screens by hand.
pub fn moved(name: &str, at: [i32; 2]) {
    if named(name).is_some_and(|w| w.at != Some(at)) {
        change(name, |w| w.at = Some(at));
    }
}

/// Sir draws it larger or smaller by its corner, on the PC alone. Kept once he lets go (`done`).
pub fn sized(name: &str, size: f32, done: bool) {
    let with = |w: &mut Widget| (w.tv_size, w.size) = (Some(w.size_there()), size.clamp(LEAST, LARGEST));
    if done {
        return change(name, |w| {
            with(w);
            w.at = crate::gui_tiles::kept_whole(w).or(w.at);
        });
    }
    if let Some(w) = lock(&STATE).widgets.as_mut().and_then(|all| all.iter_mut().find(|w| w.name == name)) {
        with(w);
    }
    changed(true);
}

/// Its cross was clicked: it leaves the desktop.
pub fn put_away(name: &str) {
    change(name, |w| w.screen = false);
}

fn shown(on: impl Fn(&Widget) -> bool) -> Vec<(Widget, Tile)> {
    let widgets = all();
    let state = lock(&STATE);
    let Some(held) = &state.held else { return Vec::new() };
    widgets.into_iter().filter(|w| on(w)).filter_map(|w| held.get(&w.name).filter(|h| !h.tile.empty).map(|h| (w, h.tile.clone()))).collect()
}

/// Whether his own clock stands on the desktop.
static OWN_CLOCK: AtomicBool = AtomicBool::new(false);

/// No second clock beside his own: the widget rests meanwhile, and stands there again without it. (One that Sir wanted on a
/// monitor of its own or in front of his windows stays.)
fn rests(w: &Widget) -> bool {
    w.what == What::Clock && w.monitor.is_none() && !w.front && OWN_CLOCK.load(Ordering::Acquire)
}

/// What stands on his desktop.
pub fn on_screen() -> Vec<(Widget, Tile)> {
    shown(|w| w.screen && !rests(w))
}

/// What stands on the TV, as its page is told.
pub fn on_tv() -> Value {
    let tile = |(w, tile): (Widget, Tile)| {
        let mut told = json!(tile);
        told["name"] = json!(w.name);
        told["size"] = json!(w.size_there());
        told["right"] = json!(w.right);
        told
    };
    Value::Array(shown(|w| w.tv).into_iter().map(tile).collect())
}

/// For the phone's page: which there are, which he has ready, and where each stands.
pub fn told(ctx: &ToolContext) -> Value {
    let (have, clock) = (all(), own_clock(ctx) == Some(true));
    let ready = KNOWN.iter().filter(|(name, ..)| !have.iter().any(|w| w.name == *name)).map(|(name, what, _)| json!({ "name": name, "tv": false, "screen": clock && *what == What::Clock }));
    Value::Array(have.iter().map(|w| json!({ "name": w.name, "tv": w.tv, "screen": w.screen || clock && w.what == What::Clock })).chain(ready).collect())
}

/// Where he is the desktop he has a clock there already: that one is the PC's, and whether it stands. None: he is no
/// desktop, and the widget is the only one.
fn own_clock(ctx: &ToolContext) -> Option<bool> {
    crate::wallpaper::in_use().then(|| ctx.config.read(|c| c.interface.desk_clock))
}

async fn set_own_clock(ctx: &ToolContext, on: bool) -> String {
    Box::pin(ctx.execute("configure_interface", &json!({ "desk_clock": on }))).await.output
}

// ------------------------------------------------------------------------------------------- what they show ----

/// Looks again at everything that somebody can see and that is due.
pub fn start(ctx: ToolContext, shutdown: tokio_util::sync::CancellationToken) {
    tokio::spawn(async move {
        first_ones(&ctx);
        loop {
            tokio::select! {
                _ = shutdown.cancelled() => return,
                _ = tokio::time::sleep(Duration::from_millis(700)) => {}
            }
            let widgets = all();
            if widgets.is_empty() {
                continue;
            }
            let own = own_clock(&ctx) == Some(true);
            if OWN_CLOCK.swap(own, Ordering::AcqRel) != own {
                changed(true);
            }
            let (tv, game) = (crate::tv::page_there(), crate::hud_feel::game_in_front());
            // (Beside a game none that may ask the language model.)
            for widget in widgets.into_iter().filter(|w| w.what != What::Asks || !game) {
                let mut state = lock(&STATE);
                let held = state.held.get_or_insert_with(HashMap::new).entry(widget.name.clone()).or_insert_with(|| Held { tile: Tile { empty: true, ..Tile::default() }, next: Instant::now(), failed: 0, looking: false, new: false });
                if held.looking || held.next > Instant::now() || !(widget.tv && tv || widget.screen || held.new) {
                    continue;
                }
                held.looking = true;
                drop(state);
                let ctx = ctx.clone();
                tokio::spawn(async move {
                    let seen = tokio::time::timeout(Duration::from_secs(90), look(&ctx, &widget)).await.unwrap_or_else(|_| Err("it took too long".into()));
                    looked(&widget.name, seen);
                });
            }
        }
    });
}

/// Once: the time and the weather for the TV, and the weather for the desktop where he is the desktop.
fn first_ones(ctx: &ToolContext) {
    if crate::platform::in_test_session() || crate::kit::get(MARKS, "begun").is_some() || crate::kit::put(MARKS, "begun", &json!(true)).is_err() || !all().is_empty() {
        return;
    }
    let desktop = ctx.config.read(|c| c.interface.bg_mode == "whole");
    for (name, what, screen) in [("clock", What::Clock, false), ("weather", What::Weather, desktop)] {
        keep(Widget { name: name.into(), what, tv: true, screen, right: what == What::Weather, size: 1.0, ..Widget::default() });
    }
}

/// What a look brought. (One that failed leaves the tile as it is, faint after the third time.)
fn looked(name: &str, seen: Result<(Tile, Duration), String>) {
    let mut state = lock(&STATE);
    let Some(held) = state.held.as_mut().and_then(|held| held.get_mut(name)) else { return };
    held.looking = false;
    let (before, mut none) = (held.tile.clone(), false);
    match seen {
        Ok((tile, again)) => (held.tile, held.next, held.failed, held.new) = (tile, Instant::now() + again, 0, false),
        Err(why) => {
            held.failed += 1;
            if held.failed == 1 {
                info!("[WIDGETS] '{name}': {why}");
            }
            held.next = Instant::now() + Duration::from_secs(20 * u64::from(held.failed.min(30)));
            held.tile.old = held.failed >= 3;
            // (One that is being built is looked for twice, and then it is not to be had.)
            none = held.new && held.failed >= 2;
        }
    }
    let new = held.tile != before;
    drop(state);
    if none {
        change(name, |w| (w.tv, w.screen) = (false, false));
        crate::announcements::say(format!("I found nothing reliable to show for {}, Sir.", listed(&[name.to_string()])));
    } else if new {
        changed(false);
    }
}

async fn look(ctx: &ToolContext, w: &Widget) -> Result<(Tile, Duration), String> {
    let now = Local::now().naive_local();
    let secs = Duration::from_secs;
    Ok(match w.what {
        What::Clock => (Tile { clock: Some(Local::now().offset().local_minus_utc()), twelve: ctx.config.read(|c| c.interface.desk_clock_12h), ..Tile::default() }, secs(300)),
        What::Weather => {
            let engine = &ctx.stark.location;
            let fix = engine.current(ctx).await?;
            let (current, hours) = crate::location_engine::fetch_weather(engine.http(), fix.lat, fix.lon, 2).await?;
            (weather_tile(&current, &hours, now), secs(600))
        }
        What::Day => {
            let mut next: Vec<(NaiveDateTime, String)> = ctx.pim.calendar().events_between(now, now + chrono::Duration::hours(40)).into_iter().filter(|e| !e.all_day && e.start > now).map(|e| (e.start, crate::english::in_english(&e.title))).collect();
            if let Some((subject, start, room)) = crate::briefing::next_lesson(ctx).await {
                next.push((start, if room.is_empty() { subject } else { format!("{subject} · {room}") }));
            }
            (day_tile(next, now), secs(150))
        }
        What::Music => {
            let Some(p) = crate::music::now_playing().await.filter(|p| p.playing && !p.title.is_empty()) else { return Ok((Tile { empty: true, ..Tile::default() }, secs(3))) };
            let cover = cover_of(&p).await;
            (Tile { label: "Now playing".into(), cover, line: p.title, rows: if p.artist.is_empty() { Vec::new() } else { vec![row(p.artist, "")] }, ..Tile::default() }, secs(3))
        }
        What::Timers => {
            let now = crate::widgets::now_ms();
            let mut running: Vec<Row> = ctx.widgets.widgets().iter().filter_map(|w| Some(Row { until: Some(now + crate::widgets::timer_state(&w.kind, now)?.1.filter(|left| *left > 0)?), ..row(w.title.clone(), "") })).collect();
            running.sort_by_key(|r| r.until);
            running.truncate(4);
            // (The same moment to the second: a timer that runs is no change.)
            running.iter_mut().for_each(|r| r.until = r.until.map(|at| (at + 500) / 1000 * 1000));
            (Tile { label: "Timers".into(), empty: running.is_empty(), rows: running, ..Tile::default() }, secs(1))
        }
        What::Pc => (pc_tile(&ctx.monitor.latest()), secs(3)),
        What::Asks => (ask(ctx, w).await?, secs(w.every.clamp(60, 86_400))),
    })
}

/// The picture of the song that plays: whose it is, how often it was asked for, and what came.
static COVER: Mutex<(String, u32, Option<Arc<ColorImage>>)> = Mutex::new((String::new(), 0, None));

pub fn cover(of: &str) -> Option<Arc<ColorImage>> {
    let kept = lock(&COVER);
    kept.2.clone().filter(|_| kept.0 == of)
}

/// The song, if its picture is there. (A player names a new song at once and its cover once it has loaded it: asked for a
/// few times.)
async fn cover_of(p: &crate::music::NowPlaying) -> String {
    let of = format!("{} · {}", p.title, p.artist);
    {
        let mut kept = lock(&COVER);
        if kept.0 != of {
            *kept = (of.clone(), 0, None);
        }
        kept.1 += 1;
        if kept.2.is_some() || kept.1 > 10 {
            return if kept.2.is_some() { of } else { String::new() };
        }
    }
    let Some(bytes) = crate::music::cover(&p.app, &p.title).await else { return String::new() };
    let Some(picture) = tokio::task::spawn_blocking(move || crate::image_viewer::decode(&bytes, 640)).await.ok().flatten() else { return String::new() };
    let mut kept = lock(&COVER);
    if kept.0 != of {
        return String::new();
    }
    kept.2 = Some(Arc::new(picture));
    of
}

fn weather_tile(now: &CurrentWeather, hours: &[HourWeather], at: NaiveDateTime) -> Tile {
    use chrono::Timelike;
    let of_day = |ahead: i64| {
        let day = at.date() + chrono::Duration::days(ahead);
        let there: Vec<&HourWeather> = hours.iter().filter(|h| h.time.date() == day).collect();
        let (low, high) = there.iter().fold((f64::MAX, f64::MIN), |(low, high), h| (low.min(h.temperature), high.max(h.temperature)));
        // (Rain at night is no reason for an umbrella.)
        let rain = there.iter().filter(|h| (6..=22).contains(&h.time.hour())).map(|h| h.precip_probability).fold(0.0, f64::max);
        (!there.is_empty()).then_some((day, low, high, rain))
    };
    let rain = |chance: f64| if chance >= 20.0 { format!(" · rain {chance:.0} %") } else { String::new() };
    let mut sky = weather_code_text(now.code).to_string();
    if let Some(first) = sky.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    let line = of_day(0).map_or(sky.clone(), |(_, low, high, _)| format!("{sky} · {low:.0}° to {high:.0}°"));
    let later = hours.iter().filter(|h| h.time > at && h.time <= at + chrono::Duration::hours(10)).skip(2).step_by(3).take(3);
    let mut rows: Vec<Row> = later.map(|h| row(h.time.format("%H:%M").to_string(), format!("{:.0}°{}", h.temperature, rain(h.precip_probability)))).collect();
    rows.extend((1..3).filter_map(of_day).map(|(day, low, high, chance)| row(day.format("%A").to_string(), format!("{low:.0}° / {high:.0}°{}", rain(chance)))));
    let feels = if (now.apparent - now.temperature).abs() >= 1.5 { format!("feels like {:.0}°", now.apparent) } else { String::new() };
    Tile { label: "Weather".into(), big: format!("{:.0}°", now.temperature), after: feels, line, rows, icon: sky_drawn(now.code, now.dark), ..Tile::default() }
}

fn day_tile(mut next: Vec<(NaiveDateTime, String)>, now: NaiveDateTime) -> Tile {
    next.sort();
    let when = |at: NaiveDateTime| if at.date() == now.date() { at.format("%H:%M").to_string() } else { at.format("%a %H:%M").to_string() };
    let rows: Vec<Row> = next.into_iter().take(4).map(|(at, title)| row(when(at), clip(&title, 30))).collect();
    Tile { label: "Next".into(), line: if rows.is_empty() { "Nothing planned".into() } else { String::new() }, rows, ..Tile::default() }
}

fn pc_tile(t: &crate::telemetry::SystemTelemetry) -> Tile {
    let bar = |left: &str, right: String, percent: f32| Row { share: Some((percent / 100.0).clamp(0.0, 1.0)), ..row(left, right) };
    let mut rows = vec![bar("Processor", format!("{:.0} %", t.cpu_usage_pct), t.cpu_usage_pct)];
    if let Some((gpu, load)) = t.gpu.as_ref().and_then(|g| Some((g, g.utilization_pct?))) {
        rows.push(bar("Graphics card", gpu.temperature_c.map_or(format!("{load:.0} %"), |c| format!("{load:.0} % · {c:.0}°")), load));
    }
    rows.push(bar("Memory", format!("{:.0} of {:.0} GB", t.ram_used_gb, t.ram_total_gb), t.ram_usage_pct));
    Tile { label: "This PC".into(), rows, ..Tile::default() }
}

/// The sky as lines on a field of 24 by 24.
fn sky_drawn(code: i64, dark: bool) -> Vec<Vec<[f32; 2]>> {
    // (Round a middle, in degrees, clockwise from the right.)
    let arc = |x: f32, y: f32, r: f32, from: f32, to: f32| -> Vec<[f32; 2]> {
        let steps = ((to - from).abs() / 15.0).ceil().max(2.0) as i32;
        (0..=steps).map(|k| (from + (to - from) * k as f32 / steps as f32).to_radians()).map(|a| [((x + r * a.cos()) * 10.0).round() / 10.0, ((y + r * a.sin()) * 10.0).round() / 10.0]).collect()
    };
    let light = |x: f32, y: f32, r: f32| -> Vec<Vec<[f32; 2]>> {
        if dark {
            let mut moon = arc(x, y, r, -60.0, 200.0);
            moon.extend(arc(x + r * 0.42, y - r * 0.34, r * 0.92, 155.0, -5.0).into_iter().skip(1));
            return vec![moon];
        }
        let ray = |k: i32| arc(x, y, r * 1.55, k as f32 * 45.0, k as f32 * 45.0).into_iter().take(1).chain(arc(x, y, r * 2.1, k as f32 * 45.0, k as f32 * 45.0).into_iter().take(1)).collect();
        std::iter::once(arc(x, y, r, 0.0, 360.0)).chain((0..8).map(ray)).collect()
    };
    let cloud = |down: f32| -> Vec<[f32; 2]> {
        let mut line = arc(7.0, 13.4 + down, 3.6, 90.0, 262.0);
        line.extend(arc(12.2, 10.0 + down, 4.8, 190.0, 335.0));
        line.extend(arc(17.6, 13.8 + down, 3.2, 285.0, 450.0));
        line.push([7.0, 17.0 + down]);
        line
    };
    let falls = |y: f32, long: f32| (0..3).map(move |k| { let x = 8.6 + k as f32 * 3.8; vec![[x, y], [x - long * 0.45, y + long]] });
    match code {
        0 => light(12.0, 12.0, if dark { 7.0 } else { 4.4 }),
        1 | 2 => light(16.8, 7.4, if dark { 4.4 } else { 2.9 }).into_iter().chain([cloud(2.4)]).collect(),
        45 | 48 => (0..4).map(|k| { let y = 6.5 + k as f32 * 3.6; vec![[if k % 2 == 0 { 3.5 } else { 6.0 }, y], [if k % 2 == 0 { 18.0 } else { 20.5 }, y]] }).collect(),
        51..=67 | 80..=82 => std::iter::once(cloud(-3.0)).chain(falls(16.6, 4.4)).collect(),
        71..=77 | 85 | 86 => std::iter::once(cloud(-3.0)).chain((0..3).flat_map(|k| { let x = 8.0 + k as f32 * 4.0; let y = if k == 1 { 20.6 } else { 18.0 }; [vec![[x - 1.2, y], [x + 1.2, y]], vec![[x, y - 1.2], [x, y + 1.2]]] })).collect(),
        95..=99 => vec![cloud(-3.0), vec![[13.4, 14.8], [10.2, 18.6], [13.0, 18.6], [10.8, 22.4]]],
        _ => vec![cloud(0.0)],
    }
}

// ------------------------------------------------------------------------------------ the ones he builds himself ----

/// An answer of his as a tile: a list as rows, one sentence with its figure large.
fn of_answer(label: &str, display: &str, spoken: &str) -> Tile {
    static FIGURE: LazyLock<Regex> = LazyLock::new(|| {
        re(r"(?i)(?:[$€£] ?\d[\d.,]*\d|[$€£] ?\d|\d{1,2}:\d\d(?: ?[ap]m\b)?|-?\d(?:[\d.,]*\d)?)(?: ?(?:%|°c?|€|\$|£|percent|degrees|euros?|dollars?|pounds?|million|billion|km/h|km|kg|ms|milliseconds|[kmgt]b(?:it)?(?:/s)?|days?|hours?|minutes?|seconds?|points?|people|messages?|emails?)(?:$|[^\p{L}]))?")
    });
    let label = label.to_string();
    let lines: Vec<&str> = display.lines().map(|l| l.trim().trim_start_matches(['•', '-', '*', '#', '\u{25AA}']).trim()).filter(|l| !l.is_empty()).collect();
    // (A table is no list: what he says of it stands there.)
    if lines.len() >= 3 && !display.contains("|--") {
        // ("14:30  Dentist": the part before a wide gap or a colon with a space stands left.)
        let two = |line: &str| match line.split_once("  ").or_else(|| line.split_once(": ")) {
            Some((left, right)) if left.chars().count() <= 26 && !right.trim().is_empty() => row(left.trim(), clip(right.trim(), 34)),
            _ => row(clip(line, 58), ""),
        };
        return Tile { label, rows: lines.into_iter().take(6).map(two).collect(), ..Tile::default() };
    }
    let said = spoken.replace(", Sir", "").trim_start_matches("Sir, ").trim().to_string();
    // ("Gold is at 3,529 dollars an ounce, up 1 percent today": the figure, and beside it what follows it.)
    if let Some((_, at)) = said.split_once(" is at ") {
        if let Some(m) = FIGURE.find(at).filter(|m| m.start() == 0) {
            return Tile { label, big: short_unit(m.as_str().trim().trim_end_matches(['.', ','])), line: clip(at[m.end()..].trim_matches([',', '.', ' ']), 150).into(), ..Tile::default() };
        }
    }
    let figure = FIGURE.find(&said).map(|m| short_unit(m.as_str().trim().trim_end_matches(['.', ',', '!', '?', ';', ')'])));
    let alone = said.split_whitespace().count() <= 3;
    Tile { label, big: if alone { said.trim_end_matches('.').to_string() } else { figure.unwrap_or_default() }, line: if alone { String::new() } else { clip(&said, 150).into() }, ..Tile::default() }
}

/// "82,300 euros" → "82,300 €".
fn short_unit(figure: &str) -> String {
    const SHORT: [(&str, &str); 10] = [(" points", ""), (" percent", " %"), (" degrees", "°"), (" euros", " €"), (" euro", " €"), (" dollars", " $"), (" dollar", " $"), (" pounds", " £"), (" milliseconds", " ms"), (" minutes", " min")];
    SHORT.iter().find_map(|(long, short)| figure.strip_suffix(long).map(|n| format!("{n}{short}"))).unwrap_or_else(|| figure.to_string())
}

/// The questions that may stand behind what Sir calls a widget, the likeliest first.
fn questions(wish: &str) -> Vec<String> {
    static ASKED: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:how|what|whats|when|whens|where|wheres|who|whos|which|is|are|do|does|did|will|wie|was|wann|wo|wer|welche[rs]?|ist|sind|tell|give|show)\b"));
    static UNTIL: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:the )?(?:number of )?(?:days?|time|countdown)(?: left)? (?:until|till|to|before) (?P<what>.+)$|^countdown (?:for|until|till|to) (?P<b>.+)$"));
    if ASKED.is_match(wish) {
        return vec![wish.to_string()];
    }
    if let Some(what) = UNTIL.captures(wish).and_then(|c| c.name("what").or(c.name("b")).map(|m| m.as_str().to_string())) {
        return vec![format!("how many days until {what}")];
    }
    let bare = unowned(wish).trim_start_matches("the ");
    let next = bare.starts_with("next ");
    let mut asked = vec![format!("whats my {bare}"), format!("whats the {bare}"), format!("whats the {bare} price"), format!("tell me a {bare}"), format!("how much {bare} is used"), format!("do i have {bare}"), wish.to_string()];
    if next {
        asked.insert(0, format!("when is the {bare}"));
        asked.insert(0, format!("when is my {bare}"));
    }
    asked
}

/// The order of his own that answers a question and changes nothing, nor opens a window.
fn answers(question: &str) -> Option<(String, Value)> {
    const SHOWS: [&str; 9] = ["open_", "spawn_", "show_", "pop_up_", "configure_", "inspect_", "control_jai", "hud_", "web_search"];
    let (tool, args) = crate::examples::call_of(question).or_else(|| {
        let (said, _) = crate::brain::another_way(question)?;
        crate::examples::call_of(&said)
    })?;
    let fit = crate::tools::only_looks(&tool, &args) && !SHOWS.iter().any(|shows| tool.starts_with(shows)) && tool != TOOL && args["window"] != true;
    fit.then_some((tool, args))
}

/// What a question is answered with now, by himself: (what stands there, what he says). While he looks for what may answer it
/// (`trying`), "there is no such thing" is no answer; later it is ("There is no lesson tomorrow").
async fn own_answer(ctx: &ToolContext, question: &str, trying: bool) -> Option<(String, String)> {
    if let Some(crate::brain::Fast::Intent(crate::intents::Intent::Answer(line))) = crate::brain::fast_as_said(question) {
        return Some((line.clone(), line));
    }
    let (tool, args) = answers(question)?;
    // (Nothing it finds is what Sir's next "it" means.)
    let aside = ToolContext { focus: crate::focus::FocusTracker::new(), ..ctx.clone() };
    let outcome = aside.execute(&tool, &args).await;
    if !outcome.success {
        return None;
    }
    // (Without words of his own it is material for the model: nothing for a tile.)
    let (display, spoken) = outcome.output.rsplit_once("\nSpoken: ")?;
    let refused: &[&str] = if trying { &["i don't know", "i can't", "i couldn't", "i have no", "there is no", "i found no"] } else { &["i don't know", "i can't", "i couldn't"] };
    let nothing = refused.iter().any(|no| spoken.to_lowercase().starts_with(no));
    // (Nor is a question of his an answer.)
    (!nothing && !spoken.trim().ends_with('?')).then(|| (display.trim().to_string(), spoken.trim().to_string()))
}

/// A line he writes himself ("a quote of the day"): only what claims no fact.
fn written(wish: &str) -> bool {
    static WRITES: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:quotes?|motto|mantra|affirmations?|motivation(?:al)?|compliments?|poem|haiku|riddle|encouragement|zitat|spruch|gedicht)\b"));
    WRITES.is_match(wish)
}

async fn ask(ctx: &ToolContext, w: &Widget) -> Result<Tile, String> {
    let writes = written(&w.question);
    if !w.web && !writes {
        // (Never on the web instead: what he asks himself may be private.)
        let (display, spoken) = own_answer(ctx, &w.question, false).await.ok_or("he has no answer to it now")?;
        return Ok(of_answer(&w.name, &display, &spoken));
    }
    let llm = crate::llm_reboot::engine().ok_or("the language engine is not there")?;
    if writes {
        let day = Local::now().format("%A %-d %B, %H o'clock");
        let wish = format!("Write one line for a small widget: {}. It is {day}. At most 14 words, no name of anybody, no quotation marks, nothing else.", w.question);
        let line = llm.ask(json!([{ "role": "user", "content": wish }]), false, 60, 0.9, Duration::from_secs(60)).await?;
        let line = line.lines().next().unwrap_or("").trim_matches(['"', '“', '”', ' ']).to_string();
        return if line.is_empty() { Err("nothing was written".into()) } else { Ok(Tile { label: w.name.clone(), line: clip(&line, 140).into(), ..Tile::default() }) };
    }
    let found = crate::websearch::search(&w.question).await?;
    let text: String = found.chars().take(5200).collect();
    let system = "You fill a small widget. Answer the question from the text alone, as of today. Reply with JSON only: {\"figure\": the answer itself in at most 14 characters with its unit, \"line\": one plain sentence of at most 12 words}. Copy every number exactly as it stands in the text. If the text does not answer the question, reply {\"figure\": \"\", \"line\": \"\"}.";
    let user = format!("Today is {}.\nQUESTION: {}\n\nTEXT:\n{text}", Local::now().format("%A, %-d %B %Y"), w.question);
    let reply = llm.ask(json!([{ "role": "system", "content": system }, { "role": "user", "content": user }]), true, 120, 0.0, Duration::from_secs(90)).await?;
    from_the_web(&w.name, &reply, &text).ok_or_else(|| "the web told nothing sure".into())
}

/// The model's reading of a text as a tile, if every number in it stands in that text.
fn from_the_web(label: &str, reply: &str, text: &str) -> Option<Tile> {
    let reply: Value = serde_json::from_str(reply).ok()?;
    let digits = |s: &str| -> Vec<String> {
        s.split(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | ','))).map(|n| n.chars().filter(char::is_ascii_digit).collect::<String>()).filter(|n| !n.is_empty()).collect()
    };
    let there = digits(text);
    let stands = |s: &str| digits(s).iter().all(|n| there.contains(n));
    let part = |key: &str| reply[key].as_str().map(str::trim).filter(|s| !s.is_empty() && stands(s)).unwrap_or("").to_string();
    let (figure, line) = (part("figure"), part("line"));
    // (A figure of words is one only when it is short and the text has it too.)
    let figure = if figure.chars().count() <= 16 && (figure.chars().any(|c| c.is_ascii_digit()) || text.to_lowercase().contains(&figure.to_lowercase())) { figure } else { String::new() };
    (!figure.is_empty() || !line.is_empty()).then(|| Tile { label: label.to_string(), big: figure, line: clip(&line, 120).into(), ..Tile::default() })
}

/// Builds a widget he has not got: from the first question behind it that he can answer himself; else what the web or his
/// own pen has to it is on its way (no tile yet).
async fn build(ctx: &ToolContext, wish: &str) -> (Widget, Option<Tile>) {
    let base = Widget { name: unowned(wish).to_string(), size: 1.0, ..Widget::default() };
    for question in questions(wish) {
        if let Some((display, spoken)) = own_answer(ctx, &question, true).await {
            info!("[WIDGETS] Built '{wish}' from his own '{question}'");
            let tile = of_answer(&base.name, &display, &spoken);
            return (Widget { question, every: 300, ..base }, Some(tile));
        }
    }
    // (Sir's own exam is not on the web: "There is none" is the answer then, or nothing.)
    if !written(wish) && his_own(wish) {
        let question = questions(wish).into_iter().find(|q| answers(q).is_some()).unwrap_or_else(|| wish.to_string());
        return (Widget { question, every: 300, ..base }, None);
    }
    let web = !written(wish);
    let question = if web { of_the_web(wish) } else { wish.to_string() };
    info!("[WIDGETS] '{wish}' is to be {} '{question}'", if web { "looked up as" } else { "written:" });
    (Widget { every: if web { 2700 } else { 6 * 3600 }, question, web, ..base }, None)
}

fn of_the_web(wish: &str) -> String {
    let bare = wish.trim_start_matches("the ");
    if questions(wish).len() == 1 {
        questions(wish).remove(0)
    } else if bare.starts_with("next ") {
        format!("when is the {bare}")
    } else {
        format!("what is the current {bare}")
    }
}

// -------------------------------------------------------------------------------------------- what Sir says ----

/// A sentence's rule: `TV` and `PC` are the two places, `ON` a place with its word before it, `PUT` the verbs that bring one.
fn rule(pattern: &str) -> Regex {
    const TV: &str = r"(?:(?:the|my|our|den|dem|meinen|meinem|unseren|unserem) )?(?:(?:living room|samsung|wohnzimmer) ?)?(?:tv|t v|television|telly|fernseher)(?: screen)?";
    const PC: &str = r"(?:(?:the|my|our|den|dem|meinen|meinem|meine|mein) )?(?:(?:pc|computer|main|first|second|third|1st|2nd|3rd|other|left|right|ersten?|zweiten?|dritten?|anderen?|linken?|rechten?) )?(?:screens?|desktops?|pc|computer|monitors?|displays?|wallpaper|background|bildschirm|hintergrund)(?: (?:\d|one|two|three|eins|zwei|drei))?";
    let on = r"(?:on|onto|to|for|in|at|off|from|of|auf|an|von|vom)(?: of)? (?P<on>(?:TV(?: (?:and|und) (?:(?:on|onto|auf) )?PC)?|PC(?: (?:and|und) (?:(?:on|onto|auf) )?TV)?|both))";
    let put = r"(?:put up|put|show|add|place|pin|stick|hang|keep|leave|give|get|i want|i need|i would like|id like|i d like|i also want|open|make|build|create|code|design|display|have|start|set up|zeige?|mache?|baue?|erstelle?|lege?|füge|ich will|ich möchte|ich brauche)";
    re(&format!("^(?:{pattern})$").replace("ON", on).replace("PUT", put).replace("TV", TV).replace("PC", PC))
}

/// Whether what he names is something of these places: (the TV, the desktop).
fn places(on: &str) -> (bool, bool) {
    let tv = ["tv", "t v", "television", "telly", "fernseher"].iter().any(|w| on.contains(w));
    let screen = ["screen", "desktop", "pc", "computer", "monitor", "display", "wallpaper", "background", "bildschirm", "hintergrund"].iter().any(|w| on.replace("tv screen", "").contains(w));
    if on == "both" { (true, true) } else { (tv, screen) }
}

fn where_named(on: &str) -> &'static str {
    match places(on) {
        (true, true) => "both",
        (true, false) => "tv",
        (false, true) => "screen",
        _ => "",
    }
}

/// The words that say a thing is Sir's own: such a one is never asked of the web.
const OWN: [&str; 6] = ["my ", "our ", "mein ", "meine ", "meinen ", "unser "];

/// "the clock and the bitcoin price" → ["clock", "bitcoin price"].
fn parts(what: &str) -> Vec<String> {
    const SMALL: [&str; 21] = ["a ", "an ", "the ", "your ", "some ", "another ", "one ", "small ", "little ", "big ", "new ", "live ", "ein ", "eine ", "einen ", "das ", "die ", "der ", "den ", "own ", "nice "];
    let bare = |part: &str| {
        let part = part.trim().trim_end_matches("widgets").trim_end_matches("widget").trim_end_matches([' ', '-']);
        // (What is left of "a new widget" is no name.)
        let mut part = format!("{part} ");
        while let Some(rest) = SMALL.iter().find_map(|small| part.strip_prefix(small)) {
            part = rest.trim_start().to_string();
        }
        part.trim_end().to_string()
    };
    // ("Rock and roll quotes" is one; "the clock and the weather" are two, for he has both.)
    let split: Vec<String> = what.split(", ").flat_map(|p| p.split(" and ")).flat_map(|p| p.split(" und ")).map(bare).filter(|p| !p.is_empty()).collect();
    if split.len() > 1 && split.iter().filter(|p| known(p).is_some()).count() + 1 >= split.len() { split } else { vec![bare(what)].into_iter().filter(|p| !p.is_empty()).collect() }
}

/// What he has ready by that name.
fn known(name: &str) -> Option<(&'static str, What)> {
    let name = unowned(name.trim_start_matches("the "));
    KNOWN.iter().find(|(own, _, others)| *own == name || others.contains(&name)).map(|(own, what, _)| (*own, *what))
}

/// The widget of Sir's he means by that name. `loosely`: it is surely about a widget, so a part of its name will do. ("Close the
/// weather map" is no order for the weather.)
fn meant(name: &str, loosely: bool) -> Option<Widget> {
    let name = known(name).map_or(name, |(own, _)| own);
    let name = unowned(name);
    let all = all();
    let within = |long: &str, short: &str| format!(" {long} ").contains(&format!(" {short} "));
    all.iter().find(|w| w.name == name).or_else(|| all.iter().find(|w| loosely && !name.is_empty() && (within(&w.name, name) || within(name, &w.name)))).cloned()
}

/// Whether a wish is about something of Sir's: "my next exam", "days until my birthday".
fn his_own(wish: &str) -> bool {
    OWN.iter().any(|own| format!(" {wish}").contains(&format!(" {own}")))
}

/// "my next exam", "my own clock" → "next exam", "clock".
fn unowned(name: &str) -> &str {
    OWN.iter().find_map(|own| name.strip_prefix(own)).map_or(name, |rest| rest.trim_start_matches("own "))
}

/// Whether the HUD's own widgets are meant: they are made and closed by the rules that know them.
fn of_the_hud(what: &[String]) -> bool {
    static OLD: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:.* )?(?:notes?|checklist|to ?do list|shopping list|list|timers?|stopwatch|countdown|gauge|chart|graph|counter|table|buttons?|that|this|it|last|same)$"));
    // (How busy the PC is, said without a place, is its gauge.)
    what.is_empty() || what.len() == 1 && (OLD.is_match(&what[0]) || crate::intents::live_gauge(unowned(&what[0])).is_some())
}

pub fn command(original: &str) -> Option<Value> {
    static ALL: LazyLock<Regex> = LazyLock::new(|| rule(r"(?P<verb>remove|delete|clear|take(?: down| away| off)?|hide|close|show|bring back|get rid of|lösche?|entferne?|zeige?)(?: me)?(?: again)?(?: all| alle)?(?: of)?(?: the| my| die| meine)? widgets(?: down| away| again| wieder)?(?: ON)?(?: again| wieder)?"));
    static LIST: LazyLock<Regex> = LazyLock::new(|| rule(r"(?:what|which)(?: kind of| sort of)? widgets(?: (?:are|do|can|have|stand|could).*)?|(?:list|name)(?: me)?(?: all)?(?: my| the| your)? widgets|welche widgets .*|(?:can|could) you (?:make|build|create)(?: your own| own| new| more)? widgets"));
    // "Make me a widget that shows the bitcoin price on the TV", "put a widget on the TV with the next F1 race".
    const AFTER: &str = r"(?:PUT )?(?:me |us |mir |uns )?(?:a |an |another |one |ein |eine |einen |noch ein |my |the )?(?:own |new |small |little |big |custom |neues |kleines )*widgets?HERE ?(?:(?:that|which|to|das|die|der)(?: only| just| always)? (?:shows?|tells?|says?|displays?|counts?|has|have|gives?|tracks?|reads?)(?: me| us)?|(?:das|die|der)(?: mir)?|showing|displaying|counting|tracking|with|for|of|about|mit|für|über|von) (?P<what>.+?)(?: (?:anzeigt|zeigt|anzeigen|sagt))?";
    static PLACED: LazyLock<Regex> = LazyLock::new(|| rule(&AFTER.replace("HERE", "(?P<between> .+?)")));
    static BARE: LazyLock<Regex> = LazyLock::new(|| rule(&AFTER.replace("HERE", "")));
    static BEFORE: LazyLock<Regex> = LazyLock::new(|| rule(r"(?:(?P<verb>PUT) )?(?:me |us |mir |uns )?(?P<what>.+?)[ -]?widgets?(?: ON)?(?: hinzu| please| too| as well| an)?"));
    // "Put a clock on the TV": without the word only what he has ready.
    static PLAIN: LazyLock<Regex> = LazyLock::new(|| rule(r"(?P<verb>put up|put|show|display|zeige?|add|place|pin|stick|hang|keep|leave|i want|i need|i would like|id like|i d like|i also want|have|lege?|mache?|ich will|ich möchte)(?: me| us| mir)? (?P<what>.+?) ON(?: (?:all the time|always|permanently|too|as well|as a widget|as widgets|please|dauerhaft|immer))?"));
    static OFF: LazyLock<Regex> = LazyLock::new(|| rule(r"(?:remove|delete|clear|take(?: down| away| off)?|hide|close|drop|get rid of|turn off|entferne?|lösche?|nimm)(?: me)? (?P<what>.+?)(?P<word>[ -]?widgets?)?(?: (?:down|away|weg))?(?: ON)?(?: weg)?"));
    static PLACE: LazyLock<Regex> = LazyLock::new(|| rule(r"(?:move|put|shift|place|bring|schiebe?|setze?) (?P<what>.+?)(?:[ -]?widgets?)? (?:to|in|into|on|at|nach|in die|auf die) (?:the |my )?(?P<spot>(?:top|upper|bottom|lower)[ -](?:left|right)|left|right|links|rechts|(?:oben|unten) (?:links|rechts))(?:[ -]?(?:hand)?[ -]?(?:corner|side|ecke|seite))?(?: ON)?"));
    static SIZE: LazyLock<Regex> = LazyLock::new(|| rule(r"(?:make|mache?) (?P<what>.+?)(?:[ -]?widgets?)?(?: (?:(?P<bit>a (?:tiny |little )?bit|a little|slightly|etwas|ein bisschen)|(?P<much>a lot|much|way|far|viel|deutlich)|even|noch))? (?P<how>bigger|larger|smaller|größer|kleiner|huge|tiny|riesig|winzig|twice as (?:big|large)|double(?: the| its)? size|doppelt so groß|half as (?:big|large)|half(?: the| its)? size|halb so groß|normal(?: size)?)(?: (?:again|wieder))?(?: ON)?"));
    static FRONT: LazyLock<Regex> = LazyLock::new(|| rule(r"(?:keep|put|bring|pin|leave|have|lass|halte) (?P<what>.+?)(?:[ -]?widgets?)? (?P<how>(?:always )?(?:in front|on top)(?: of (?:everything|all|(?:all )?(?:my |the )?(?:other )?windows))?|(?:back )?behind (?:everything|(?:all )?(?:my |the )?(?:other )?windows)|(?:back )?on the desktop again|im vordergrund|hinter (?:den|die|meine|meinen) fenstern?)"));
    let s = crate::intents::normalize_phrase(original);
    if !s.contains("widget") && !KNOWN.iter().any(|(own, _, others)| s.contains(own) || others.iter().any(|o| s.contains(o))) && all().iter().all(|w| !s.contains(&w.name)) {
        return None;
    }
    let on = |c: &regex::Captures<'_>| c.name("on").map_or("", |on| where_named(on.as_str()));
    // ("On my second monitor", "on the left screen".)
    static WHICH: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:on|onto|to|auf|an|nach) (?P<which>(?:the |my |our |den |dem |meinen |meinem )?(?:\S+ )?(?:monitor|screen|display|bildschirm)(?: \S+)?)"));
    let monitor = WHICH.captures(&s).and_then(|c| {
        let said = c["which"].to_string();
        crate::intents::monitor_value(&said).or_else(|| crate::intents::monitor_value(said.rsplit_once(' ')?.0))
    });
    let put = |what: Vec<String>, on: &str| {
        let mut order = json!({ "action": "put", "what": what, "on": on });
        if let Some(monitor) = monitor.clone().filter(|_| matches!(on, "screen" | "both")) {
            order["monitor"] = monitor;
        }
        Some(order)
    };
    if LIST.is_match(&s) {
        return Some(json!({ "action": "list" }));
    }
    if let Some(c) = ALL.captures(&s) {
        let (from, verb) = (on(&c), &c["verb"]);
        let (none, gone) = (all().is_empty(), !put_away_last().is_empty());
        // (The HUD's own widgets and windows have such orders too: theirs, while none of these stands or was put away.)
        if verb.starts_with("bring") || verb.starts_with("show") || verb.starts_with("zeig") {
            return (gone || !none && !verb.starts_with("bring")).then(|| json!({ "action": "back", "what": "all", "on": from }));
        }
        return (!none || !from.is_empty()).then(|| json!({ "action": "remove", "what": "all", "on": from }));
    }
    let word = s.contains("widget");
    // (Moved, sized and put in front by their name alone only where such a one stands.)
    let there = |what: &str| {
        let what = what.split(" on ").next().unwrap_or(what).trim_end_matches("widgets").trim();
        if s.contains("widgets") && matches!(what, "the" | "my" | "all" | "all the" | "all my" | "die" | "alle" | "meine") {
            return (!all().is_empty()).then(|| "all".to_string());
        }
        parts(what).first().and_then(|name| meant(name, word)).map(|w| w.name)
    };
    if let Some((c, name)) = FRONT.captures(&s).and_then(|c| there(&c["what"]).map(|name| (c, name))) {
        return Some(json!({ "action": "front", "what": name, "front": !["behind", "desktop", "hinter"].iter().any(|w| c["how"].contains(w)) }));
    }
    if let Some((c, name)) = SIZE.captures(&s).and_then(|c| there(&c["what"]).map(|name| (c, name))) {
        let far = if c.name("bit").is_some() { 0.5 } else if c.name("much").is_some() { 2.2 } else { 1.0 };
        let by = match &c["how"] {
            "smaller" | "kleiner" => 0.8f64.powf(far),
            "bigger" | "larger" | "größer" => 1.25f64.powf(far),
            "huge" | "riesig" => 9.0,
            "tiny" | "winzig" => 0.1,
            how if how.starts_with("half") || how.starts_with("halb") => 0.5,
            how if how.starts_with("normal") => 0.0,
            _ => 2.0,
        };
        let mut order = json!({ "action": "size", "what": name, "by": (by * 100.0).round() / 100.0 });
        // ("The widgets on the TV": its place may stand beside its name.)
        let place = if on(&c).is_empty() { c["what"].split_once(" on ").map_or("", |(_, place)| where_named(place)) } else { on(&c) };
        if !place.is_empty() {
            order["on"] = json!(place);
        }
        return Some(order);
    }
    if let Some((c, name)) = PLACE.captures(&s).and_then(|c| there(&c["what"]).map(|name| (c, name))) {
        let spot = c["spot"].replace('-', " ").replace("upper", "top").replace("oben", "top").replace("lower", "bottom").replace("unten", "bottom").replace("links", "left").replace("rechts", "right");
        return Some(json!({ "action": "move", "what": name, "spot": spot, "on": on(&c) }));
    }
    static OVER: LazyLock<Regex> = LazyLock::new(|| rule(r"(?:move|shift|bring|send|verschiebe?|schiebe?) (?P<what>.+?)(?:[ -]?widgets?)?(?: over)? ON"));
    if let Some(c) = OVER.captures(&s) {
        // (Said to be a widget and standing nowhere yet: it is put up there.)
        let new = || Some(parts(&c["what"])).filter(|names| word && !of_the_hud(names));
        if let Some(names) = there(&c["what"]).map(|name| vec![name]).or_else(new).filter(|names| names[0] != "all") {
            return put(names, on(&c)).filter(|_| monitor.is_some() || on(&c) != "screen");
        }
    }
    if let Some(c) = OFF.captures(&s) {
        let (from, word, names) = (on(&c), c.name("word").is_some(), parts(&c["what"]));
        let mine: Vec<Widget> = names.iter().filter_map(|name| meant(name, word)).collect();
        // ("Take the clock off the TV" with the large clock there means that one: `tv`.)
        if from == "tv" && !word && !mine.iter().any(|w| w.tv) || !word && from.is_empty() {
            return None;
        }
        return match mine.as_slice() {
            // (Its word and its place were said: one of these, though none of that name stands there.)
            [] => (word && !from.is_empty()).then(|| json!({ "action": "remove", "what": names.first().map_or("", String::as_str), "on": from })),
            [one] => Some(json!({ "action": "remove", "what": one.name, "on": from })),
            some => Some(json!({ "action": "remove", "what": some.iter().map(|w| &w.name).collect::<Vec<_>>(), "on": from })),
        };
    }
    // "Put some widgets on the TV": those he has ready that everybody likes to see.
    static SOME: LazyLock<Regex> = LazyLock::new(|| rule(r"PUT (?:me |us |mir |uns )?(?:up )?(?:some |a few |all |all the |all my |the |my |your |any |ein paar |einige |alle |die |meine )?widgets ON"));
    if let Some(c) = SOME.captures(&s) {
        // (His appointments stand where guests may sit only if he asks for them.)
        let some: &[&str] = if on(&c) == "screen" { &["clock", "weather", "day"] } else { &["clock", "weather"] };
        let every: Vec<String> = all().into_iter().filter(|_| s.contains(" all ")).map(|w| w.name).collect();
        return put(if every.is_empty() { some.iter().map(|s| s.to_string()).collect() } else { every }, on(&c));
    }
    // (Its place may stand before what it shows: "a widget on the TV with …".)
    static HERE: LazyLock<Regex> = LazyLock::new(|| rule(r" ?ON"));
    static LAST: LazyLock<Regex> = LazyLock::new(|| rule(r"(?P<what>.+?) ON"));
    let placed = PLACED.captures(&s).and_then(|c| Some((on(&HERE.captures(&c["between"])?), c["what"].to_string())));
    if let Some((first, what)) = placed.or_else(|| BARE.captures(&s).map(|c| ("", c["what"].to_string()))) {
        let (what, last) = LAST.captures(&what).map_or((what.clone(), ""), |l| (l["what"].to_string(), on(&l)));
        let (what, to) = (parts(&what), if first.is_empty() { last } else { first });
        return if to.is_empty() && of_the_hud(&what) { None } else { put(what, to) };
    }
    if let Some(c) = BEFORE.captures(&s) {
        // "Put that information into a widget" is no name; nor is all that ends in the word one ("I like the clock widget").
        static INTO: LazyLock<Regex> = LazyLock::new(|| re(r" (?:into|in|to|as|als)(?: an?| the| my| your| ein| eine| einen)?$"));
        let (what, to) = (parts(&c["what"]), on(&c));
        let named = c.name("verb").is_some() || ["a ", "an ", "another ", "ein ", "eine ", "einen "].iter().any(|a| s.starts_with(a)) || !what.is_empty() && what.iter().all(|w| known(w).is_some());
        // ("Make a widget": he asks what it is to show.)
        return if !named || INTO.is_match(&c["what"]) || to.is_empty() && !what.is_empty() && of_the_hud(&what) { None } else { put(what, to) };
    }
    let c = PLAIN.captures(&s)?;
    let what = parts(&c["what"]);
    // ("Show the weather on my screen" is a look at it; on the desktop it stays. The clock there is the board's own.)
    let shows = ["show", "display", "zeig"].iter().any(|v| c["verb"].starts_with(v));
    if shows && (what == ["clock"] || !["desktop", "wallpaper", "background", "hintergrund"].iter().any(|w| c["on"].contains(w))) {
        return None;
    }
    let ready = !what.is_empty() && what.iter().all(|w| known(w).is_some_and(|(own, _)| own != "music") || s.ends_with("widget") || s.ends_with("widgets"));
    if ready { put(what, on(&c)) } else { None }
}


pub fn definition() -> Value {
    json!({"type": "function", "function": {
        "name": TOOL,
        "description": "Widgets that stand on Sir's TV beside J.A.I. or on his PC's screen all the time: a clock, the weather, his next appointments, the music that plays, timers, how busy the PC is; and any other he names, which is built from what answers it (\"a widget with the bitcoin price on the TV\").",
        "parameters": {"type": "object", "properties": {
            "action": {"type": "string", "enum": ["put", "remove", "back", "list", "move", "size", "front"]},
            "what": {"description": "What it shows (\"weather\", \"bitcoin price\"), a list of them, or \"all\"."},
            "on": {"type": "string", "enum": ["tv", "screen", "both"]},
            "monitor": {"description": "for put: which of his monitors (2, \"left\")"},
            "spot": {"type": "string", "description": "for move: \"top left\", \"right\""},
            "by": {"type": "number", "description": "for size: 1.25 larger, 0.8 smaller, 0 as it was"},
            "front": {"type": "boolean", "description": "for front: in front of the other windows, or behind them"}
        }, "required": ["action"]}
    }})
}

/// "the clock, the weather and the bitcoin price".
fn listed(names: &[String]) -> String {
    let the: Vec<String> = names.iter().map(|name| match name.as_str() { "day" => "your day".into(), "timers" => "your timers".into(), "pc" => "the PC's load".into(), name if name.starts_with("my ") => format!("your {}", &name[3..]), name if questions(name).len() == 1 => format!("\"{name}\""), name => format!("the {name}") }).collect();
    crate::briefing::join_and(&the)
}

/// Those Sir put away last that do not stand there again, as they stood.
fn put_away_last() -> Vec<Widget> {
    let gone: Vec<Widget> = crate::kit::get(MARKS, "gone").and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
    gone.into_iter().filter(|w| !named(&w.name).is_some_and(|now| (now.tv || !w.tv) && (now.screen || !w.screen))).collect()
}

/// Which stand where.
fn standing() -> String {
    let all = all();
    if all.is_empty() {
        return "None stands anywhere yet, Sir. I have a clock, the weather, your day, the music, your timers and the PC's load ready, and I can build others from what I can look up.".into();
    }
    let there = |on: fn(&Widget) -> bool| all.iter().filter(|w| on(w)).map(|w| w.name.clone()).collect::<Vec<_>>();
    let lines: Vec<String> = [(there(|w| w.tv), "the TV"), (there(|w| w.screen), "your screen")].iter().filter(|(names, _)| !names.is_empty()).map(|(names, place)| format!("On {place}: {}.", listed(names))).collect();
    say(lines.join("\n"), lines.join(" "))
}

pub async fn run(ctx: &ToolContext, args: &Value) -> Result<String, String> {
    let names: Vec<String> = match &args["what"] {
        Value::String(one) => parts(&one.to_lowercase()),
        Value::Array(some) => some.iter().filter_map(Value::as_str).flat_map(|one| parts(&one.to_lowercase())).collect(),
        _ => Vec::new(),
    };
    let to = args["on"].as_str().unwrap_or("");
    let (tv, screen) = match to {
        "both" => (true, true),
        "tv" => (true, false),
        "screen" => (false, true),
        // (Where he is: with his page on the TV, there.)
        _ => (crate::tv::page_there(), !crate::tv::page_there()),
    };
    let stands = |w: &Widget| to.is_empty() || w.tv && tv || w.screen && screen;
    let every = args["what"].is_null() || names.first().is_some_and(|name| name == "all");
    let meant = || {
        let some: Vec<Widget> = match every {
            true => all(),
            // ("The widget": the only one.)
            false if names.is_empty() => all().into_iter().filter(stands).collect(),
            false => names.iter().filter_map(|name| meant(name, true)).collect(),
        };
        if !every && names.is_empty() && some.len() > 1 {
            return Err(format!("Which one, Sir? There are {}.", listed(&some.iter().map(|w| w.name.clone()).collect::<Vec<_>>())));
        }
        if some.is_empty() { Err("No such widget stands anywhere, Sir.".to_string()) } else { Ok(some) }
    };
    match args["action"].as_str().unwrap_or("list") {
        "put" => {
            let monitors = crate::monitors::recent();
            let monitor = crate::monitors::resolve(&args["monitor"], crate::wallpaper::monitor_in_use(&monitors).map(|m| m.index), &monitors);
            if !args["monitor"].is_null() && monitor.is_none() {
                return Err(crate::monitors::only(monitors.len()));
            }
            put(ctx, &names, tv, screen, monitor).await
        }
        "remove" => {
            let gone: Vec<Widget> = match meant() {
                Err(which) if which.starts_with("Which") => return Ok(which),
                some => some.unwrap_or_default().into_iter().filter(stands).collect(),
            };
            // (The clock on the PC may be his own. The widget that rests beside it goes with it.)
            let clock = !every && names.iter().any(|name| known(name).is_some_and(|(_, what)| what == What::Clock));
            if clock && screen && own_clock(ctx) == Some(true) && gone.iter().all(|w| rests(w) && (to == "screen" || !w.tv)) {
                gone.into_iter().for_each(|w| keep(Widget { screen: false, ..w }));
                return Ok(set_own_clock(ctx, false).await);
            }
            // (All of them: the HUD's own as well, where his screen is meant.)
            let huds = if every && (to.is_empty() || screen) { ctx.widgets.widgets() } else { Vec::new() };
            if gone.is_empty() && huds.is_empty() {
                return Ok(if every { "No widget stands there, Sir.".into() } else { "No such widget stands there, Sir.".into() });
            }
            for w in &gone {
                keep(Widget { tv: w.tv && !(to.is_empty() || tv), screen: w.screen && !(to.is_empty() || screen), ..w.clone() });
            }
            if !huds.is_empty() {
                ctx.widgets.remove_tool(&json!({ "id": "all" }))?;
            }
            let _ = crate::kit::put(MARKS, "gone", &json!(gone));
            let (one, count) = (gone.first().filter(|_| huds.is_empty() && gone.len() == 1), gone.len() + huds.len());
            let calls = if gone.is_empty() { Vec::new() } else { vec![(TOOL, json!({ "action": "back" }))] };
            crate::undo::keep(crate::undo::Step { done: if count == 1 { "the widget is back" } else { "the widgets are back" }, interface: None, made: None, windows: Vec::new(), widgets: huds, calls });
            Ok(match one.map(|w| listed(std::slice::from_ref(&w.name))) {
                Some(it) => format!("{} {} gone, Sir.", capital(&it), if it == "your timers" { "are" } else { "is" }),
                None if count == 1 => "It is gone, Sir.".into(),
                None => format!("{count} widgets are gone, Sir."),
            })
        }
        // Those put away last, as they stood.
        "back" => {
            let gone: Vec<Widget> = put_away_last().into_iter().filter(stands).collect();
            for w in &gone {
                let now = named(&w.name).unwrap_or_else(|| Widget { tv: false, screen: false, ..w.clone() });
                keep(Widget { tv: now.tv || w.tv && (to.is_empty() || tv), screen: now.screen || w.screen && (to.is_empty() || screen), ..now });
            }
            Ok(match gone.len() {
                0 => standing(),
                1 => "It is back, Sir.".into(),
                _ => "They are back, Sir.".into(),
            })
        }
        "list" => Ok(standing()),
        "move" => {
            let widget = meant()?.remove(0);
            let spot = args["spot"].as_str().unwrap_or("").to_string();
            let right = spot.contains("right");
            let on_the_tv = widget.tv && (to == "tv" || !widget.screen);
            let at = if on_the_tv || !widget.screen { widget.at } else { crate::gui_tiles::corner(&widget.name, &spot).or(widget.at) };
            let line = format!("{} stands {} now, Sir.", capital(&listed(std::slice::from_ref(&widget.name))), if spot.contains(' ') { format!("at the {spot}") } else { format!("on the {spot}") });
            keep(Widget { right: if widget.tv { right } else { widget.right }, at, ..widget });
            Ok(line)
        }
        "size" => {
            let by = args["by"].as_f64().unwrap_or(1.25) as f32;
            let mut end = false;
            for widget in meant()? {
                // (Without a word of where: on both.)
                let next = |here: bool, now: f32| if !here { now } else if by <= 0.0 { 1.0 } else { now * by };
                let (size, there) = (next(to != "tv", widget.size), next(to != "screen", widget.size_there()));
                end |= widget.screen && to != "tv" && !(LEAST..=LARGEST).contains(&size) || widget.tv && to != "screen" && !(LEAST..=1.3).contains(&there);
                let mut widget = Widget { size: size.clamp(LEAST, LARGEST), tv_size: Some(there), ..widget };
                widget.at = crate::gui_tiles::kept_whole(&widget).or(widget.at);
                keep(widget);
            }
            Ok(if end { "That is as far as it goes, Sir." } else { "Done, Sir." }.into())
        }
        "front" => {
            let front = args["front"] != false;
            let some: Vec<Widget> = meant()?.into_iter().filter(|w| !every || w.screen).collect();
            let line = match (some.len() > 1, front) {
                (false, true) => "It stays in front of your windows, Sir.",
                (false, false) => "It is back on the desktop, Sir.",
                (true, true) => "They stay in front of your windows, Sir.",
                (true, false) => "They are back on the desktop, Sir.",
            };
            for widget in some {
                keep(Widget { front, screen: true, ..widget });
            }
            Ok(line.into())
        }
        other => Err(format!("Unknown action '{other}' (put, remove, back, list, move, size, front).")),
    }
}

async fn put(ctx: &ToolContext, names: &[String], tv: bool, screen: bool, monitor: Option<usize>) -> Result<String, String> {
    if names.is_empty() {
        let place = match (tv, screen, monitor.and_then(|n| ["first", "second", "third"].get(n.wrapping_sub(1)))) {
            (true, true, _) => " on the TV and my screen".to_string(),
            (true, false, _) => " on the TV".into(),
            (false, _, Some(which)) => format!(" on my {which} monitor"),
            (false, _, None) => " on my screen".into(),
        };
        return crate::missing::run(&json!({ "question": "What should it show, Sir?", "orders": [format!("put a widget that shows {{}}{place}")], "tool": TOOL }));
    }
    // (One he has ready is that one, whatever else holds its name.)
    let there = |name: &str| meant(name, false);
    if all().len() + names.iter().filter(|name| there(name).is_none()).count() > MOST {
        return Err(format!("{MOST} widgets are as many as I keep, Sir."));
    }
    let (mut done, mut built, mut building, mut new) = (Vec::new(), None, false, false);
    // (His own clock is the PC's: it is shown, no second one beside it.)
    let (own, mut desk) = (if screen && monitor.is_none() { own_clock(ctx) } else { None }, false);
    for name in names {
        let widget = match (there(name), known(name)) {
            (Some(widget), _) => widget,
            (None, Some((own, what))) => Widget { name: own.into(), what, size: 1.0, ..Widget::default() },
            (None, None) => {
                let (widget, tile) = build(ctx, name).await;
                // (What it shows is there with the widget; what is still looked for is looked for at once.)
                let next = Instant::now() + Duration::from_secs(if tile.is_some() { widget.every } else { 0 });
                let looks = Tile { label: widget.name.clone(), line: "Looking it up …".into(), ..Tile::default() };
                lock(&STATE).held.get_or_insert_with(HashMap::new).insert(widget.name.clone(), Held { tile: tile.clone().unwrap_or(looks), next, failed: 0, looking: false, new: tile.is_none() });
                building |= tile.is_none();
                built = tile.or(built);
                widget
            }
        };
        let his = own.filter(|_| widget.what == What::Clock);
        if his == Some(false) {
            set_own_clock(ctx, true).await;
        }
        (desk, new) = (desk || his.is_some(), new || his == Some(false));
        let screen = screen && his.is_none();
        new |= tv && !widget.tv || screen && (!widget.screen || monitor.is_some());
        done.push(widget.name.clone());
        // (A new one goes to the side of the TV where fewer stand.)
        let on_the_right = all().iter().filter(|w| w.tv).map(|w| if w.right { 1 } else { -1 }).sum::<i32>() < 0;
        let (at, monitor) = if screen && monitor.is_some() { (None, monitor) } else { (widget.at, widget.monitor) };
        keep(Widget { right: if widget.tv { widget.right } else { on_the_right }, tv: widget.tv || tv, screen: widget.screen || screen, at, monitor, ..widget });
    }
    let (the, are) = (capital(&listed(&done)), if done.len() > 1 || done[0] == "timers" { "are" } else { "is" });
    let place = match (tv, screen, monitor) {
        (true, true, Some(n)) => format!("on the TV and on monitor {n}"),
        (true, true, None) => "on the TV and on your screen".into(),
        (true, false, _) => "on the TV".into(),
        (false, _, Some(n)) => format!("on monitor {n}"),
        (false, _, None) => "on your screen".into(),
    };
    let mut line = match &built {
        _ if building => format!("I am building it, Sir. {the} {} up {place} in a moment.", if are == "are" { "come" } else { "comes" }),
        _ if !new => format!("{the} {} {place} already, Sir.", if are == "are" { "stand" } else { "stands" }),
        Some(tile) if !tile.big.is_empty() && done.len() == 1 => format!("Built, Sir. {the} {are} {place}: {}.", tile.big),
        Some(_) => format!("Built, Sir. {the} {are} {place}."),
        None => format!("{the} {are} {place}, Sir."),
    };
    if tv && !crate::tv::page_there() {
        line.push_str(" I am not on the TV yet. Shall I go there?");
        ctx.focus.note_offer(crate::focus::PendingOffer { tool: crate::tv::TOOL.into(), args: json!({ "action": "talk", "on": true }), terminate: None });
    } else if screen && new && !desk && monitor.is_none() && done.len() == 1 && crate::gui_tiles::covered(&done[0]) {
        line.push_str(" Your windows cover it. Shall I keep it in front?");
        ctx.focus.note_offer(crate::focus::PendingOffer { tool: TOOL.into(), args: json!({ "action": "front", "what": done[0], "front": true }), terminate: None });
    }
    Ok(line)
}

fn capital(s: &str) -> String {
    let mut chars = s.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn at(h: u32, m: u32) -> NaiveDateTime {
        chrono::NaiveDate::from_ymd_opt(2026, 12, 30).unwrap().and_hms_opt(h, m, 0).unwrap()
    }

    /// A made-up song's picture, of that size.
    pub(crate) fn a_cover([w, h]: [usize; 2]) -> String {
        let at = |x: usize, y: usize| eframe::egui::Color32::from_rgb((x * 200 / w) as u8 + 40, (y * 120 / h) as u8 + 30, if (x + y) / 24 % 2 == 0 { 150 } else { 60 });
        *lock(&COVER) = ("A song".into(), 1, Some(Arc::new(ColorImage { size: [w, h], pixels: (0..w * h).map(|n| at(n % w, n / w)).collect() })));
        "A song".into()
    }

    fn fresh() -> std::sync::MutexGuard<'static, ()> {
        let turn = crate::kit::test_lock();
        for w in all() {
            keep(Widget { tv: false, screen: false, ..w });
        }
        turn
    }

    #[test]
    fn widgets_are_put_moved_and_taken_away_by_word() {
        let _turn = fresh();
        let put = |what: &[&str], on: &str| json!({ "action": "put", "what": what, "on": on });
        for (said, wanted) in [
            ("Put a clock on the TV", put(&["clock"], "tv")),
            ("I want a clock and the weather on the TV", put(&["clock", "weather"], "tv")),
            ("Put the weather on my screen", put(&["weather"], "screen")),
            ("Add a clock widget", put(&["clock"], "")),
            ("Add a weather widget to my desktop", put(&["weather"], "screen")),
            ("Show the weather widget on the TV and my screen", put(&["weather"], "both")),
            ("Make me a widget that shows the bitcoin price on the TV", put(&["bitcoin price"], "tv")),
            ("Put a widget on the TV that shows the next Formula 1 race", put(&["next formula 1 race"], "tv")),
            ("Build a widget for my next lesson", put(&["my next lesson"], "")),
            ("Make a widget", put(&[], "")),
            ("Add another widget to my screen", put(&[], "screen")),
            ("Put all widgets on the TV", put(&["clock", "weather"], "tv")),
            ("Add my calendar widget to the TV", put(&["my calendar"], "tv")),
            ("Move the weather widget to my TV", put(&["weather"], "tv")),
            ("I want a bitcoin widget on my screen", put(&["bitcoin"], "screen")),
            ("Make a widget with the air quality", put(&["air quality"], "")),
            ("Make a widget with the population of Hamburg on the TV", put(&["population of hamburg"], "tv")),
            ("Make a widget for the TV with the price of gold", put(&["price of gold"], "tv")),
            ("Put a widget with the number of people on Earth on the TV", put(&["number of people on earth"], "tv")),
            ("Create a rock and roll quotes widget", put(&["rock and roll quotes"], "")),
            ("Mach ein Wetter-Widget auf meinen Bildschirm", put(&["wetter"], "screen")),
            ("What widgets are there?", json!({ "action": "list" })),
            ("Which widgets can you make?", json!({ "action": "list" })),
            ("Remove all widgets from the TV", json!({ "action": "remove", "what": "all", "on": "tv" })),
            ("Remove the weather widget from the TV", json!({ "action": "remove", "what": "weather", "on": "tv" })),
            ("Put some widgets on the TV", put(&["clock", "weather"], "tv")),
            ("I want widgets on my TV and my screen", put(&["clock", "weather"], "both")),
            ("Put a clock on my second monitor", json!({ "action": "put", "what": ["clock"], "on": "screen", "monitor": 2 })),
            ("Add a weather widget to the left screen", json!({ "action": "put", "what": ["weather"], "on": "screen", "monitor": "left" })),
            ("Show the PC stats on my desktop", put(&["pc stats"], "screen")),
            // (As the phone's page puts them.)
            ("Put the weather widget on my screen", put(&["weather"], "screen")),
            ("Make a widget that shows The next rocket launch on the TV", put(&["next rocket launch"], "tv")),
        ] {
            assert_eq!(command(said), Some(wanted), "{said}");
        }
        // Other orders stay what they are: the large clock, the HUD's own widgets, windows and talk.
        for said in ["Show the time on the TV", "Show the weather on the TV", "What's the weather", "Add a note widget", "Remove the note widget", "Remove the clock", "Make the clock bigger", "Move the clock to the top left", "Put the music on the TV", "Open that widget again next time", "Set a timer for ten minutes", "Put Discord on my second monitor", "Create a widget that shows my CPU load", "Put that information into a widget", "I like the clock widget", "How do I make a widget", "Remove all widgets", "Bring back the widgets", "Show the clock on my desktop", "Show the weather on my screen", "What time is it"] {
            assert_eq!(command(said), None, "{said}");
        }
        keep(Widget { name: "clock".into(), what: What::Clock, tv: true, screen: true, size: 1.0, ..Widget::default() });
        for (said, wanted) in [
            ("Take the clock off the TV", json!({ "action": "remove", "what": "clock", "on": "tv" })),
            ("Remove the clock widget", json!({ "action": "remove", "what": "clock", "on": "" })),
            ("Take the clock widget off my screen", json!({ "action": "remove", "what": "clock", "on": "screen" })),
            ("Make the clock bigger", json!({ "action": "size", "what": "clock", "by": 1.25 })),
            ("Make the clock widget twice as big", json!({ "action": "size", "what": "clock", "by": 2.0 })),
            ("Make the clock a lot smaller on the TV", json!({ "action": "size", "what": "clock", "by": 0.61, "on": "tv" })),
            ("Mach die Uhr etwas größer", json!({ "action": "size", "what": "clock", "by": 1.12 })),
            ("Make the clock normal size again", json!({ "action": "size", "what": "clock", "by": 0.0 })),
            ("Make the widgets on the TV smaller", json!({ "action": "size", "what": "all", "by": 0.8, "on": "tv" })),
            ("Keep all widgets in front", json!({ "action": "front", "what": "all", "front": true })),
            ("Move the clock widget to my second monitor", json!({ "action": "put", "what": ["clock"], "on": "screen", "monitor": 2 })),
            ("Hide the widgets", json!({ "action": "remove", "what": "all", "on": "" })),
            ("Remove the clock and the weather from the TV", json!({ "action": "remove", "what": "clock", "on": "tv" })),
            ("Show my widgets", json!({ "action": "back", "what": "all", "on": "" })),
            ("Move the clock to the top left", json!({ "action": "move", "what": "clock", "spot": "top left", "on": "" })),
            ("Put the clock on the right side", json!({ "action": "move", "what": "clock", "spot": "right", "on": "" })),
            ("Keep the clock in front", json!({ "action": "front", "what": "clock", "front": true })),
            ("Put the clock behind my windows", json!({ "action": "front", "what": "clock", "front": false })),
        ] {
            assert_eq!(command(said), Some(wanted), "{said}");
        }
        // Those put away last come back.
        assert_eq!(command("Bring back the widgets"), None);
        crate::kit::put(MARKS, "gone", &json!([Widget { name: "weather".into(), what: What::Weather, tv: true, ..Widget::default() }])).unwrap();
        assert_eq!(command("Bring back the widgets"), Some(json!({ "action": "back", "what": "all", "on": "" })));
        crate::kit::remove(MARKS, "gone");
        // What stands nowhere any more is forgotten; what Sir moved keeps its place.
        moved("clock", [40, 60]);
        assert_eq!(named("clock").unwrap().at, Some([40, 60]));
        // Drawn larger by its corner on the PC, it stays on the TV as it was; no further than it goes.
        sized("clock", 1.8, false);
        assert!(named("clock").is_some_and(|w| w.size == 1.8 && w.size_there() == 1.0));
        sized("clock", 99.0, true);
        assert!(named("clock").is_some_and(|w| w.size == LARGEST && w.size_there() == 1.0));
        put_away("clock");
        assert!(named("clock").is_some_and(|w| w.tv && !w.screen));
        keep(Widget { tv: false, ..named("clock").unwrap() });
        assert!(all().is_empty() && crate::kit::list(KIND).is_empty());
    }

    #[test]
    fn a_missing_widget_asks_what_answers_it() {
        for (wish, tool) in [("next lesson", "next_lesson"), ("next appointment", "get_calendar_schedule"), ("unread emails", "check_unread_emails"), ("ping", "diagnose_network_and_ping"), ("moon phase", "quick_helper"), ("chess record", "chess"), ("bitcoin price", "market_price")] {
            let found = questions(wish).iter().find_map(|q| answers(q)).map(|(tool, _)| tool);
            assert_eq!(found.as_deref(), Some(tool), "{wish}");
        }
        // What only opens a window, changes something or is searched on the web is none of his own answers.
        for asked in ["how much disk space do i have left", "mute discord", "play some music"] {
            assert_eq!(answers(asked), None, "{asked}");
        }
        assert_eq!(questions("days until christmas"), ["how many days until christmas"]);
        assert_eq!(of_the_web("bitcoin price"), "what is the current bitcoin price");
        assert_eq!(of_the_web("next rocket launch"), "when is the next rocket launch");
        assert!(written("quote of the day") && !written("stock quota"));
        assert!(his_own("my next exam") && his_own("days until my birthday") && !his_own("bitcoin price") && !his_own("anatomy quotes"));
    }

    /// The hand and the word at once: neither undoes the other.
    #[test]
    fn changes_at_the_same_moment_are_all_kept() {
        let _turn = fresh();
        keep(Widget { name: "clock".into(), what: What::Clock, screen: true, size: 1.0, ..Widget::default() });
        let hand = std::thread::spawn(|| (0..40).for_each(|n| moved("clock", [n, n])));
        for n in 0..40 {
            keep(Widget { name: format!("one {n}"), tv: true, size: 1.0, ..Widget::default() });
            change(&format!("one {n}"), |w| w.tv = false);
        }
        hand.join().unwrap();
        assert_eq!(all().iter().map(|w| (w.name.as_str(), w.at)).collect::<Vec<_>>(), [("clock", Some([39, 39]))]);
        put_away("clock");
        assert!(all().is_empty());
    }

    #[test]
    fn a_clock_rests_beside_his_own() {
        let clock = Widget { name: "clock".into(), what: What::Clock, screen: true, ..Widget::default() };
        assert!(!rests(&clock));
        OWN_CLOCK.store(true, Ordering::Release);
        assert!(rests(&clock) && !rests(&Widget { front: true, ..clock.clone() }) && !rests(&Widget { monitor: Some(2), ..clock.clone() }) && !rests(&Widget { what: What::Weather, ..clock.clone() }));
        OWN_CLOCK.store(false, Ordering::Release);
        assert!(!rests(&clock));
    }

    #[test]
    fn a_name_that_holds_a_widgets_name_is_not_that_widget() {
        let _turn = fresh();
        for (name, what) in [("weather", What::Weather), ("day", What::Day), ("pc", What::Pc)] {
            keep(Widget { name: name.into(), what, screen: true, size: 1.0, ..Widget::default() });
        }
        for said in ["Close the weather map on my screen", "Remove the holiday card from the screen", "Close the PC stats window on my screen"] {
            assert_eq!(command(said), None, "{said}");
        }
        assert_eq!(command("Take the weather off my screen"), Some(json!({ "action": "remove", "what": "weather", "on": "screen" })));
        assert_eq!(command("Put all widgets on the TV"), Some(json!({ "action": "put", "what": ["weather", "day", "pc"], "on": "tv" })));
        ["weather", "day", "pc"].iter().for_each(|name| put_away(name));
    }

    #[test]
    fn an_answer_becomes_a_tile() {
        let tile = |spoken: &str| of_answer("x", spoken, spoken);
        for (spoken, big) in [
            ("Your ping is 14 milliseconds, Sir.", "14 ms"),
            ("One bitcoin costs 82,300.50 euros at the moment, Sir.", "82,300.50 €"),
            ("There are 360 days until the 25th of December 2027, Sir.", "360 days"),
            ("Physics is at 08:35 in room 204, Sir.", "08:35"),
            ("The processor is 12 percent busy.", "12 %"),
            ("Waning crescent, Sir.", "Waning crescent"),
            ("Nobody has written to you today, Sir.", ""),
        ] {
            assert_eq!(tile(spoken).big, big, "{spoken}");
        }
        assert!(!tile("Your ping is 14 milliseconds, Sir.").line.contains("Sir"));
        let list = of_answer("To-do", "• Milk\n• Call Max: before five\n14:30  Dentist", "Three things, Sir.");
        assert_eq!(list.rows, [row("Milk", ""), row("Call Max", "before five"), row("14:30", "Dentist")]);
        assert_eq!(of_answer("ping", "Latency\n| Host | Avg |\n|---|---|\n| Router | 0 ms |", "Your ping is 16 milliseconds, Sir.").big, "16 ms");
        // From the web only what stands there.
        let text = "Bitcoin trades at 82,300.50 euros, up 1.2 % today.";
        assert_eq!(from_the_web("b", r#"{"figure":"82,300.50 €","line":"Up 1.2 % today."}"#, text).unwrap().big, "82,300.50 €");
        assert_eq!(from_the_web("b", r#"{"figure":"91,000 €","line":"It rose to 91,000."}"#, text), None);
        assert_eq!(from_the_web("b", r#"{"figure":"","line":""}"#, text), None);
        assert_eq!(from_the_web("b", "no JSON", text), None);
    }

    pub(crate) fn rain() -> Tile {
        let hours: Vec<HourWeather> = (0..72).map(|h| HourWeather { time: at(0, 0) + chrono::Duration::hours(h), temperature: 2.0 + (h % 24) as f64 / 4.0, precip_probability: if h % 24 == 12 { 60.0 } else { 0.0 }, code: 3, ..HourWeather::default() }).collect();
        weather_tile(&CurrentWeather { temperature: 4.6, apparent: 1.0, code: 61, ..CurrentWeather::default() }, &hours, at(9, 20))
    }

    #[test]
    fn the_weather_and_the_day_fit_their_tiles() {
        let tile = rain();
        assert_eq!((tile.big.as_str(), tile.after.as_str()), ("5°", "feels like 1°"));
        assert!(tile.line.ends_with("2° to 8°"), "{}", tile.line);
        assert_eq!(tile.rows.iter().map(|r| r.left.as_str()).collect::<Vec<_>>(), ["12:00", "15:00", "18:00", "Thursday", "Friday"]);
        assert_eq!(tile.rows[0].right, "5° · rain 60 %");
        // Every sky is drawn, and stays on its field.
        for code in [0, 1, 3, 45, 61, 75, 95] {
            for dark in [false, true] {
                let drawn = sky_drawn(code, dark);
                assert!(!drawn.is_empty() && drawn.iter().all(|line| line.len() > 1 && line.iter().flatten().all(|v| (-0.5..=24.5).contains(v))), "{code} {dark}");
            }
        }
        let day = day_tile(vec![(at(14, 30), "Dentist".into()), (at(8, 0) + chrono::Duration::days(1), "Physics · 204".into()), (at(11, 0), "Call".into())], at(9, 20));
        assert_eq!(day.rows, [row("11:00", "Call"), row("14:30", "Dentist"), row("Thu 08:00", "Physics · 204")]);
        assert_eq!(day_tile(Vec::new(), at(9, 0)).line, "Nothing planned");
    }
}
