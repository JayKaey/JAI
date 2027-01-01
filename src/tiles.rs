//! Widgets on Sir's TV and on his desktop (he, 2026-12-30: "I also want widgets on the TV and my screen … weather
//! information or a clock or so", and "I also want JAI to be able to build its own widgets if the widget I request isn't
//! there yet"). A `Widget` is what he asked for once; its `Tile` is what it shows at the moment, in figures, lines and
//! rows, drawn beside J.A.I. on the TV (`assets/tv.html`) and on the desktop (`gui_tiles`). One he has not got he builds:
//! he looks for what answers it among his own abilities, else on the web, and asks that again and again. What a widget is
//! made of is its `Design` (`widget_design`), what its parts can show stands in `widget_data`, and `widget_face` draws it.

use crate::crash_guard::{clip, lock};
use crate::kit::say;
use crate::location_engine::{weather_code_text, CurrentWeather, HourWeather};
use crate::pattern::{re, Regex};
use crate::tools::ToolContext;
use crate::widget_data::{self, capital};
use crate::widget_design::{self, item, part, Design, Form, Op, Part};
use crate::widget_face::Shown;
use chrono::{Local, NaiveDate, NaiveDateTime};
use eframe::egui::ColorImage;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};
use tracing::{info, warn};

pub const TOOL: &str = "screen_widgets";
const KIND: &str = "screen_widget";
/// What else is kept of them: that the first ones were put up, and those Sir put away all at once.
const MARKS: &str = "screen_widgets";
/// As many as stand on one screen.
const MOST: usize = 24;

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
    /// J.A.I. found it that place: it makes room when it or its neighbour grows.
    pub placed: bool,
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
    /// What it is made of, and what it was made of before Sir changed that, the last one last.
    pub design: Design,
    pub before: Vec<Design>,
}

impl Widget {
    pub(crate) fn size_there(&self) -> f32 {
        self.tv_size.unwrap_or(self.size).clamp(LEAST, MOST_THERE)
    }

    /// With a design, which one kept from before 3.115 has not got yet.
    fn made(mut self) -> Widget {
        if self.design.rows.is_empty() {
            let of = match KNOWN.iter().find(|(_, what, _)| *what == self.what) {
                Some((own, ..)) => own.to_string(),
                None => format!("{}:{}", if written(&self.question) { "pen" } else if self.web { "web" } else { "ask" }, self.question),
            };
            let label = if self.what == What::Asks { self.name.clone() } else { String::new() };
            self.design = Design::of(vec![Part { label, ..part(&of, Form::Best) }]);
        }
        self
    }

    /// Whether it shows that and nothing else.
    fn only(&self, of: &str) -> bool {
        self.design.parts().count() == 1 && self.holds(of)
    }

    pub(crate) fn holds(&self, of: &str) -> bool {
        self.design.parts().any(|part| part.of == of)
    }

    /// The time in figures, which his own clock on the desktop shows too.
    fn a_clock(&self) -> bool {
        self.only("clock") && self.design.parts().all(|part| matches!(part.form, Form::Best | Form::Clock))
    }
}

/// How small and how large one may be on the PC.
pub(crate) const LEAST: f32 = 0.7;
pub(crate) const LARGEST: f32 = 3.0;
/// On the TV, where they stand in two columns.
pub(crate) const MOST_THERE: f32 = 1.3;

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
    /// The one that counts now, a box that is ticked or not, and what a click on it does (`widget_data::pressed`).
    #[serde(skip)]
    pub lit: bool,
    #[serde(skip)]
    pub done: Option<bool>,
    #[serde(skip)]
    pub does: String,
}

pub(crate) fn row(left: impl Into<String>, right: impl Into<String>) -> Row {
    Row { left: left.into(), right: right.into(), ..Row::default() }
}

/// A key in a widget: what stands on it (or a sign: "play", "pause", "next", "previous", "more", "less"), and what it does.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Key {
    pub face: String,
    pub does: String,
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
    /// The song or the source whose picture stands in it (`cover`, `widget_data::picture`), and whose that picture is.
    #[serde(rename = "cover", skip_serializing_if = "String::is_empty")]
    pub picture: String,
    #[serde(skip)]
    pub credit: String,
    /// The last look failed: this is what was true before.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub old: bool,
    /// Nothing to show now (no music plays, no timer runs).
    #[serde(skip)]
    pub empty: bool,
    /// How full (0 … 1), the bare number, the least and the most it was, and how it went, for a ring, a bar or a graph.
    #[serde(skip)]
    pub share: Option<f32>,
    #[serde(skip)]
    pub value: Option<f32>,
    #[serde(skip)]
    pub within: Option<[f32; 2]>,
    #[serde(skip)]
    pub course: Vec<f32>,
    /// What stands under a graph, from its beginning to its end.
    #[serde(skip)]
    pub under: Vec<String>,
    /// The moment it counts to, and the one it counts from (ms since 1970).
    #[serde(skip)]
    pub until: Option<i64>,
    #[serde(skip)]
    pub since: Option<i64>,
    /// A leaf of the calendar: its first day, and the days on which something is.
    #[serde(skip)]
    pub month: Option<(NaiveDate, Vec<u32>)>,
    /// Sunrise and sunset (hours of the day), and the moon's age (0 … 1).
    #[serde(skip)]
    pub sun: Option<[f32; 2]>,
    #[serde(skip)]
    pub moon: Option<f64>,
    #[serde(skip)]
    pub keys: Vec<Key>,
    /// Words that are all there is: written large.
    #[serde(skip)]
    pub large: bool,
    /// The sound that plays, as bars.
    #[serde(skip)]
    pub sound: bool,
    /// Beyond what Sir wants to be warned of.
    #[serde(skip)]
    pub alert: bool,
    /// A small drawing that moves (`widget_scene`).
    #[serde(skip)]
    pub scene: String,
}

impl Tile {
    /// Whether a key or a row of it does that.
    fn does(&self, deed: &str) -> bool {
        self.keys.iter().any(|key| key.does == deed) || self.rows.iter().any(|row| row.does == deed)
    }

    /// Whether figures, lines and rows are all there is to it: such a one the TV's page draws by itself.
    fn simple(&self) -> bool {
        let rest = Tile { label: String::new(), clock: None, twelve: false, big: String::new(), after: String::new(), line: String::new(), rows: Vec::new(), icon: Vec::new(), picture: String::new(), old: false, ..self.clone() };
        // (Its page knows the cover of the song that plays, no other picture.)
        rest == Tile::default() && !self.picture.starts_with("picture:") && self.rows.iter().all(|row| !row.lit && row.done.is_none())
    }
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
    /// Something came of it once.
    came: bool,
}

#[derive(Default)]
struct State {
    widgets: Option<Vec<Widget>>,
    /// What every source of theirs says, by the source: two widgets that show the same look once.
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
            let mut kept: Vec<Widget> = crate::kit::list(KIND).into_iter().filter_map(|(_, v, _)| serde_json::from_value(v).ok()).map(Widget::made).collect();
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

fn store(widget: Widget) {
    let mut all = all();
    let mut widget = widget.made();
    widget.design = std::mem::take(&mut widget.design).tidy();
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
    // (What is still being built belongs to a widget that comes in a moment.)
    state.held.get_or_insert_with(HashMap::new).retain(|of, held| held.new || all.iter().any(|w| w.holds(of)));
    state.widgets = Some(all);
    drop(state);
    changed(comes);
}

/// The widget he had to do with last, which "it" means until something else is done.
static LATEST: Mutex<Option<(String, Instant, std::thread::ThreadId)>> = Mutex::new(None);

fn had(name: &str) {
    *lock(&LATEST) = Some((name.to_string(), Instant::now(), std::thread::current().id()));
}

/// He did something else than with a widget.
pub fn other_deed() {
    *lock(&LATEST) = None;
}

/// That one, no longer ago than `secs`, unless a window came up since. (In a test: only its own.)
fn latest(secs: u64) -> Option<Widget> {
    let (name, at, by) = lock(&LATEST).clone()?;
    let newer = crate::hud_dock::newest_window().is_some_and(|(_, opened)| opened > at);
    (at.elapsed() < Duration::from_secs(secs) && !newer && (!cfg!(test) || by == std::thread::current().id())).then(|| named(&name))?
}

/// Sir put it somewhere else on his screens by hand.
pub fn moved(name: &str, at: [i32; 2]) {
    if named(name).is_some_and(|w| w.at != Some(at)) {
        change(name, |w| (w.at, w.placed) = (Some(at), false));
        had(name);
    }
}

/// J.A.I. finds it a place: its first one, or another since it or its neighbour has grown.
pub fn placed(name: &str, at: [i32; 2]) {
    change(name, |w| (w.at, w.placed) = (Some(at), true));
}

/// When Sir's hand last drew at one, while it does.
static DRAWN: Mutex<Option<Instant>> = Mutex::new(None);

pub fn in_hand() -> bool {
    lock(&DRAWN).is_some_and(|at| at.elapsed() < Duration::from_millis(700))
}

/// A hand draws at it: that is seen at once, and kept when it lets go (`done`).
fn drawn_at(name: &str, done: bool, with: impl FnOnce(&mut Widget)) {
    *lock(&DRAWN) = (!done).then(Instant::now);
    if done {
        had(name);
        return change(name, with);
    }
    if let Some(w) = lock(&STATE).widgets.as_mut().and_then(|all| all.iter_mut().find(|w| w.name == name)) {
        with(w);
    }
    changed(true);
}

/// Sir draws it larger or smaller by its corner, on the PC alone.
pub fn sized(name: &str, size: f32, done: bool) {
    drawn_at(name, done, |w| {
        (w.tv_size, w.size) = (Some(w.size_there()), size.clamp(LEAST, LARGEST));
        if done {
            w.at = crate::gui_tiles::kept_whole(w).or(w.at);
        }
    });
}

/// The same on the TV.
pub fn sized_there(name: &str, size: f32, done: bool) {
    drawn_at(name, done, |w| w.tv_size = Some(size.clamp(LEAST, MOST_THERE)));
}

/// Its right edge was drawn: so many times as wide as every widget.
pub fn widened(name: &str, wide: f32, done: bool) {
    // (Its design before the hand took it: "undo that" brings that one.)
    static FROM: Mutex<Option<(String, Design)>> = Mutex::new(None);
    let wide = wide.clamp(widget_design::NARROWEST, widget_design::WIDEST);
    let mut from = lock(&FROM);
    if !from.as_ref().is_some_and(|(of, _)| of == name) {
        *from = named(name).map(|w| (name.to_string(), w.design));
    }
    let before = if done { from.take() } else { None };
    drop(from);
    drawn_at(name, done, |w| match before {
        Some((_, before)) if before.wide != wide => {
            let new = Design { wide, ..std::mem::replace(&mut w.design, before) };
            replaced(w, new);
        }
        _ => w.design.wide = wide,
    });
}

// ------------------------------------------------------------------------------------------------- the studio ----

/// The window in which Sir builds and changes them by hand (`gui_widget_studio`).
#[derive(Clone)]
pub struct Studio {
    pub open: bool,
    /// The one in work. Empty: a new one.
    pub of: String,
    /// What became of the last thing done there, where that is not to be seen.
    pub said: String,
    pub busy: bool,
}

static STUDIO: Mutex<Studio> = Mutex::new(Studio { open: false, of: String::new(), said: String::new(), busy: false });

pub fn studio() -> Studio {
    lock(&STUDIO).clone()
}

pub fn work_on(with: impl FnOnce(&mut Studio)) {
    with(&mut lock(&STUDIO));
    changed(false);
}

/// A key there gives an order (`run`).
pub fn in_studio(order: Value) {
    work_on(|s| s.busy = true);
    press(&format!("studio:{order}"));
}

async fn worked(ctx: &ToolContext, order: &str) {
    let order: Value = serde_json::from_str(order).unwrap_or_default();
    let (action, before) = (order["action"].as_str().unwrap_or(""), studio().of);
    let did = Box::pin(run(ctx, &order)).await;
    let of = match action {
        "studio" => studio().of,
        "put" if did.is_ok() && before.is_empty() => lock(&LATEST).as_ref().map(|(name, ..)| name.clone()).filter(|name| named(name).is_some()).unwrap_or_default(),
        _ if named(&before).is_none() => String::new(),
        _ => before.clone(),
    };
    // (What it did stands before his eyes: else it is said there.)
    let there = named(&of).is_some_and(|w| if order["on"] == "tv" { w.tv } else { w.screen && !rests(&w) });
    let said = match did {
        Ok(line) if action == "remove" || action == "put" && (!there || line.contains("building") || line.contains("Shall I")) => line,
        Ok(_) => String::new(),
        Err(why) => why,
    };
    work_on(|s| {
        // (He may have chosen another one meanwhile.)
        if s.of == before {
            s.of = of;
        }
        (s.said, s.busy) = (said, false);
    });
}

/// How a list names it.
pub fn called(w: &Widget) -> String {
    match (&w.design.title, w.name.as_str()) {
        (Some(title), _) => title.clone(),
        (_, "day") => "Your day".into(),
        (_, "pc") => "The PC's load".into(),
        (_, name) => capital(name),
    }
}

/// Whether something of it has not come even once.
pub fn waits(w: &Widget) -> bool {
    let state = lock(&STATE);
    w.design.parts().any(|part| state.held.as_ref().and_then(|held| held.get(&part.of)).is_none_or(|one| !one.came))
}

/// Whether it stands on the PC: as a window, or as the desktop's own clock.
pub fn on_pc(w: &Widget) -> bool {
    w.screen || OWN_CLOCK.load(Ordering::Acquire) && (w.a_clock() || w.what == What::Clock && w.design.rows.is_empty())
}

/// What it shows just now. None: nothing has come yet.
pub fn seen(name: &str) -> Option<Shown> {
    shown(|w| w.name == name).pop().map(|(_, shown)| shown)
}

/// Its design, changed by hand. (What a slider or a word being typed does in one go is one change.)
pub fn designed(name: &str, design: Design) {
    static LAST: Mutex<Option<(String, Instant)>> = Mutex::new(None);
    let _one = lock(&KEEPING);
    let Some(mut widget) = named(name) else { return };
    let new = Design { first: None, turn: 0, ..design.tidy() };
    if new != widget.design && !new.rows.is_empty() {
        let last = lock(&LAST).replace((name.to_string(), Instant::now()));
        if last.is_some_and(|(of, at)| of == name && at.elapsed() < Duration::from_millis(700)) {
            widget.design = new;
        } else {
            replaced(&mut widget, new);
        }
        widget.at = crate::gui_tiles::kept_whole(&widget).or(widget.at);
        had(name);
        store(widget);
    }
}

/// The design before stays with it: "undo that" and "change it back" bring it.
fn replaced(widget: &mut Widget, new: Design) {
    let old = std::mem::replace(&mut widget.design, new);
    widget.before.push(old);
    let over = widget.before.len().saturating_sub(12);
    widget.before.drain(..over);
    crate::undo::keep(crate::undo::Step { done: "the widget is as it was", interface: None, made: None, windows: Vec::new(), widgets: Vec::new(), calls: vec![(TOOL, json!({ "action": "change", "what": widget.name, "do": Op::Back }))] });
}

/// Its cross was clicked: it leaves the desktop.
pub fn put_away(name: &str) {
    change(name, |w| w.screen = false);
}

/// Something in it was clicked (`widget_data::pressed`).
pub fn press(does: &str) {
    let _ = PRESSED.0.send(does.to_string());
}

type Presses = (tokio::sync::mpsc::UnboundedSender<String>, Mutex<Option<tokio::sync::mpsc::UnboundedReceiver<String>>>);
static PRESSED: LazyLock<Presses> = LazyLock::new(|| {
    let (to, from) = tokio::sync::mpsc::unbounded_channel();
    (to, Mutex::new(Some(from)))
});

fn shown(on: impl Fn(&Widget) -> bool) -> Vec<(Widget, Shown)> {
    let widgets = all();
    let state = lock(&STATE);
    let Some(held) = &state.held else { return Vec::new() };
    widgets.into_iter().filter(|w| on(w)).filter_map(|w| Shown::of(&w.design, |of| held.get(of).map(|h| h.tile.clone())).map(|shown| (w, shown))).collect()
}

/// Whether his own clock stands on the desktop.
static OWN_CLOCK: AtomicBool = AtomicBool::new(false);

/// No second clock beside his own: the widget rests meanwhile, and stands there again without it. (One that Sir wanted on a
/// monitor of its own or in front of his windows stays.)
fn rests(w: &Widget) -> bool {
    w.a_clock() && w.monitor.is_none() && !w.front && OWN_CLOCK.load(Ordering::Acquire)
}

/// What stands on his desktop.
pub fn on_screen() -> Vec<(Widget, Shown)> {
    shown(|w| w.screen && !rests(w))
}

/// Whether one that can be seen shows the sound that plays ("sound") or the words of the song ("lyrics"): only then he
/// listens for them.
pub fn wants(of: &str) -> bool {
    WANTS.load(Ordering::Relaxed) & if of == "sound" { 1 } else { 2 } != 0
}

static WANTS: AtomicU8 = AtomicU8::new(0);

/// What stands on the TV: without keys, which nobody can press there.
fn on_the_tv() -> Vec<(Widget, Shown)> {
    let seen = |(w, mut shown): (Widget, Shown)| {
        for row in &mut shown.rows {
            row.iter_mut().for_each(|(_, tile)| tile.keys.clear());
            row.retain(|(_, tile)| *tile != Tile { label: tile.label.clone(), ..Tile::default() });
        }
        shown.rows.retain(|row| !row.is_empty());
        (!shown.rows.is_empty()).then_some((w, shown))
    };
    shown(|w| w.tv).into_iter().filter_map(seen).collect()
}

/// The one thing in it, where it stands as its source looks best and the TV's page can draw it by itself.
fn plain(shown: &Shown) -> Option<&(Part, Tile)> {
    let [row] = shown.rows.as_slice() else { return None };
    let [one] = row.as_slice() else { return None };
    let as_ever = Shown { rows: Vec::new(), ..shown.clone() } == Shown { wide: 1.0, ..Shown::default() } && Part { label: String::new(), ..one.0.clone() } == part(&one.0.of, Form::Best);
    (as_ever && one.1.simple()).then_some(one)
}

/// What stands on the TV, as its page is told. (`drawn`: he sends a picture of it, `drawn_on_tv`.)
pub fn on_tv() -> Value {
    static TOLD: Mutex<(u64, Value)> = Mutex::new((0, Value::Null));
    let (turn, mut kept) = (changes(), lock(&TOLD));
    if kept.0 != turn {
        let tile = |(w, shown): (Widget, Shown)| {
            let mut told = match plain(&shown) {
                Some((part, tile)) => json!(Tile { label: if part.label.is_empty() { tile.label.clone() } else { part.label.clone() }, ..tile.clone() }),
                None => json!({ "drawn": true, "wide": shown.wide }),
            };
            told["name"] = json!(w.name);
            told["size"] = json!(w.size_there());
            told["right"] = json!(w.right);
            told
        };
        *kept = (turn, Value::Array(on_the_tv().into_iter().map(tile).collect()));
    }
    kept.1.clone()
}

/// Those of them the TV's page cannot draw: their names, how large they stand there, and what they show.
pub fn drawn_on_tv() -> Vec<(String, f32, Shown)> {
    on_the_tv().into_iter().filter(|(_, shown)| plain(shown).is_none()).map(|(w, shown)| (w.name.clone(), w.size_there(), shown)).collect()
}

/// For the phone's page: which there are, which he has ready, and where each stands.
pub fn told(ctx: &ToolContext) -> Value {
    OWN_CLOCK.store(own_clock(ctx) == Some(true), Ordering::Release);
    let have = all();
    let ready = KNOWN.iter().filter(|(name, ..)| !have.iter().any(|w| w.name == *name)).map(|(name, what, _)| Widget { name: name.to_string(), what: *what, ..Widget::default() });
    let told = |w: Widget| json!({ "name": w.name, "called": called(&w), "tv": w.tv, "screen": on_pc(&w), "stands": w.tv || w.screen });
    Value::Array(have.iter().cloned().chain(ready).map(told).collect())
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
    let (hands, stop) = (ctx.clone(), shutdown.clone());
    tokio::spawn(async move {
        let Some(mut presses) = lock(&PRESSED.1).take() else { return };
        while let Some(does) = tokio::select! { _ = stop.cancelled() => None, does = presses.recv() => does } {
            match does.strip_prefix("studio:") {
                Some(order) => worked(&hands, order).await,
                None => widget_data::pressed(&hands, &does).await,
            }
            // (What it changed is seen at once: a player needs a moment.)
            tokio::time::sleep(Duration::from_millis(250)).await;
            let music = does.starts_with("music:");
            for (of, held) in lock(&STATE).held.iter_mut().flatten() {
                if held.tile.does(&does) || music && matches!(of.as_str(), "music" | "player") {
                    held.next = Instant::now();
                }
            }
        }
    });
    tokio::spawn(async move {
        first_ones(&ctx);
        loop {
            tokio::select! {
                _ = shutdown.cancelled() => return,
                _ = tokio::time::sleep(Duration::from_millis(700)) => {}
            }
            let widgets = all();
            if widgets.is_empty() {
                WANTS.store(0, Ordering::Relaxed);
                continue;
            }
            let own = own_clock(&ctx) == Some(true);
            if OWN_CLOCK.swap(own, Ordering::AcqRel) != own {
                changed(true);
            }
            let (tv, game) = (crate::tv::page_there(), crate::hud_feel::game_in_front());
            let seen = |w: &Widget| w.tv && tv || w.screen && !rests(w);
            let wanted = |of: &str| widgets.iter().any(|w| w.holds(of) && seen(w));
            WANTS.store(u8::from(wanted("sound")) | u8::from(wanted("lyrics")) << 1, Ordering::Relaxed);
            for of in due(&widgets, seen, tv, game) {
                let ctx = ctx.clone();
                tokio::spawn(async move {
                    let seen = tokio::time::timeout(Duration::from_secs(90), widget_data::read(&ctx, &of)).await.unwrap_or_else(|_| Err("it took too long".into()));
                    looked(&of, seen);
                });
            }
        }
    });
}

/// Whether a look at it may ask the language model.
fn asks_him(of: &str) -> bool {
    ["ask:", "web:", "pen:"].iter().any(|kind| of.starts_with(kind))
}

/// The sources to look at now, marked as being looked at.
fn due(widgets: &[Widget], seen: impl Fn(&Widget) -> bool, tv: bool, game: bool) -> Vec<String> {
    let (now, mut due) = (Instant::now(), Vec::new());
    let studio = Some(lock(&STUDIO)).filter(|s| s.open).map(|s| s.of.clone());
    let mut state = lock(&STATE);
    let held = state.held.get_or_insert_with(HashMap::new);
    for w in widgets {
        // (Beside a game what lies on the desktop behind it can wait a while longer.)
        let rest = if game && !(w.tv && tv) && !w.front { Duration::from_secs(20) } else { Duration::ZERO };
        for part in w.design.parts() {
            let one = held.entry(part.of.clone()).or_insert_with(|| Held { tile: Tile { empty: true, ..Tile::default() }, next: now, failed: 0, looking: false, new: false, came: false });
            // (And none that may ask the language model.)
            if !one.looking && one.next + rest <= now && (seen(w) || one.new || studio.as_ref() == Some(&w.name)) && !(asks_him(&part.of) && game) {
                one.looking = true;
                due.push(part.of.clone());
            }
        }
    }
    due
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
fn looked(of: &str, seen: Result<(Tile, Duration), String>) {
    let holders: Vec<Widget> = all().into_iter().filter(|w| w.holds(of)).collect();
    let mut state = lock(&STATE);
    let Some(all_held) = state.held.as_mut() else { return };
    if holders.is_empty() {
        all_held.remove(of);
        return;
    }
    let Some(held) = all_held.get_mut(of) else { return };
    held.looking = false;
    let (before, mut none) = (held.tile.clone(), false);
    match seen {
        Ok((mut tile, again)) => {
            if let Some(value) = tile.value.filter(|_| tile.course.is_empty()) {
                tile.course = widget_data::course(of, value);
            }
            // (As often as Sir likes, but no service every second, and his language model no more than every ten minutes.)
            let least = again.min(Duration::from_secs(if of.starts_with("web:") || of.starts_with("pen:") { 600 } else { 60 }));
            let again = holders.iter().filter_map(|w| w.design.every).min().map_or(again, |secs| Duration::from_secs(secs).max(least));
            // (What counts down goes on to the next one when that moment comes.)
            let left = tile.until.map(|at| at - chrono::Utc::now().timestamp_millis()).filter(|left| *left > 0);
            let again = left.map_or(again, |left| again.min(Duration::from_millis(left as u64 + 500)));
            (held.tile, held.next, held.failed, held.new, held.came) = (tile, Instant::now() + again, 0, false, true);
        }
        Err(why) => {
            held.failed += 1;
            if held.failed == 1 {
                info!("[WIDGETS] '{of}': {why}");
            }
            held.next = Instant::now() + Duration::from_secs(20 * u64::from(held.failed.min(30)));
            held.tile.old = held.failed >= 3;
            // (Else a widget of this alone would not be seen at all.)
            if held.failed >= 2 && !held.new && !held.came {
                (held.tile, held.came) = (Tile { label: widget_data::label(of), line: "Nothing came yet".into(), ..Tile::default() }, true);
            }
            // (One that is being built is looked for twice, and then it is not to be had.)
            none = held.new && held.failed >= 2;
        }
    }
    // (What moves on without being seen in any of them is no reason to draw them again.)
    let of_it = |w: &Widget, tile: &Tile| Shown::of(&Design::of(w.design.parts().filter(|part| part.of == of).cloned().collect()), |_| Some(tile.clone()));
    let new = held.tile != before && holders.iter().any(|w| of_it(w, &before) != of_it(w, &held.tile));
    drop(state);
    if none {
        for w in &holders {
            change(&w.name, |w| {
                w.design.rows.iter_mut().for_each(|row| row.retain(|part| part.of != of));
                w.design.rows.retain(|row| !row.is_empty());
                if w.design.rows.is_empty() {
                    // (Nothing is left of it: it goes as it was.)
                    (w.tv, w.screen, w.design) = (false, false, Design::of(vec![part(of, Form::Best)]));
                }
            });
        }
        let wish = holders[0].design.parts().find(|part| part.of == of).map(|part| part.label.clone()).filter(|label| !label.is_empty()).unwrap_or_else(|| widget_data::label(of).to_lowercase());
        crate::announcements::say(format!("I found nothing reliable to show for {}, Sir.", listed(&[wish])));
    } else if new {
        changed(false);
    }
}

/// The picture of the song that plays: whose it is, how often it was asked for, and what came.
static COVER: Mutex<(String, u32, Option<Arc<ColorImage>>)> = Mutex::new((String::new(), 0, None));

pub fn cover(of: &str) -> Option<Arc<ColorImage>> {
    let kept = lock(&COVER);
    kept.2.clone().filter(|_| kept.0 == of)
}

/// The song, if its picture is there. (A player names a new song at once and its cover once it has loaded it: asked for a
/// few times.)
pub(crate) async fn cover_of(p: &crate::music::NowPlaying) -> String {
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

pub(crate) fn weather_tile(now: &CurrentWeather, hours: &[HourWeather], at: NaiveDateTime) -> Tile {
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

pub(crate) fn day_tile(mut next: Vec<(NaiveDateTime, String)>, now: NaiveDateTime) -> Tile {
    next.sort();
    let when = |at: NaiveDateTime| if at.date() == now.date() { at.format("%H:%M").to_string() } else { at.format("%a %H:%M").to_string() };
    let rows: Vec<Row> = next.into_iter().take(4).map(|(at, title)| row(when(at), clip(&title, 30))).collect();
    Tile { label: "Next".into(), line: if rows.is_empty() { "Nothing planned".into() } else { String::new() }, rows, ..Tile::default() }
}

pub(crate) fn pc_tile(t: &crate::telemetry::SystemTelemetry) -> Tile {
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
    // ("Where the ISS is", "when I have to leave for school": as one asks it.)
    static TURNED: LazyLock<Regex> = LazyLock::new(|| re(r"^(?P<w>where|when|who|what|how [a-z]+) (?P<x>.+) (?P<is>is|are|was)(?P<r> .+)?$"));
    static HAVE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?P<w>where|when|what|how [a-z]+) i (?P<r>(?:have|need) .+)$"));
    if ASKED.is_match(wish) {
        let turned = HAVE.captures(wish).map(|c| format!("{} do i {}", &c["w"], &c["r"])).or_else(|| TURNED.captures(wish).map(|c| format!("{} {} {}{}", &c["w"], &c["is"], &c["x"], c.name("r").map_or("", |r| r.as_str()))));
        return turned.into_iter().chain([wish.to_string()]).collect();
    }
    if let Some(what) = UNTIL.captures(wish).and_then(|c| c.name("what").or(c.name("b")).map(|m| m.as_str().to_string())) {
        return vec![format!("how many days until {what}")];
    }
    let bare = unowned(wish).trim_start_matches("the ");
    let next = bare.starts_with("next ");
    // ("Tech news", "the headlines about space".)
    static NEWS: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:latest |newest )?(?P<a>.+?) (?:news|headlines|nachrichten)$|^(?:latest |newest )?(?:news|headlines|nachrichten) (?:about|on|from|of|über|zu) (?P<b>.+)$"));
    if let Some(about) = NEWS.captures(bare).and_then(|c| c.name("a").or(c.name("b")).map(|m| m.as_str().to_string())) {
        return vec![format!("whats the news about {about}")];
    }
    let mut asked = vec![format!("whats my {bare}"), format!("whats the {bare}"), format!("whats the {bare} price"), format!("tell me a {bare}"), format!("how much {bare} is used"), format!("do i have {bare}"), format!("give me a {bare}"), wish.to_string()];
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
    let fit = crate::tools::only_looks(&tool, &args) && !SHOWS.iter().any(|shows| tool.starts_with(shows)) && tool != TOOL && args["window"] != true && args["open"] != true && args["action"] != "folder";
    fit.then_some((tool, args))
}

/// The question of these that he answers himself.
#[cfg(test)]
pub fn answered(wish: &str) -> Option<String> {
    let wish = stripped(wish);
    questions(&wish).into_iter().find(|question| answers(question).is_some()).or_else(|| beyond(&wish).map(|_| "never".into())).or_else(|| written(&wish).then(|| "written".into())).or_else(|| his_own(&wish).then(|| "nothing of the web".into()))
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

/// What `question` is answered with now: by himself ("ask"), from the web ("web") or with a line of his own ("pen").
pub(crate) async fn asked(ctx: &ToolContext, by: &str, question: &str) -> Result<Tile, String> {
    let label = widget_data::label(&format!("{by}:{question}"));
    if by == "ask" {
        // (Never on the web instead: what he asks himself may be private.)
        let (display, spoken) = own_answer(ctx, question, false).await.ok_or("he has no answer to it now")?;
        return Ok(of_answer(&label, &display, &spoken));
    }
    let llm = crate::llm_reboot::engine().ok_or("the language engine is not there")?;
    if by == "pen" {
        let day = Local::now().format("%A %-d %B, %H o'clock");
        let wish = format!("Write one line for a small widget: {question}. It is {day}. At most 14 words, no name of anybody, no quotation marks, nothing else.");
        let line = llm.ask(json!([{ "role": "user", "content": wish }]), false, 60, 0.9, Duration::from_secs(60)).await?;
        let line = line.lines().next().unwrap_or("").trim_matches(['"', '“', '”', ' ']).to_string();
        return if line.is_empty() { Err("nothing was written".into()) } else { Ok(Tile { label, line: clip(&line, 140).into(), ..Tile::default() }) };
    }
    let found = crate::websearch::search(question).await?;
    let text: String = found.chars().take(5200).collect();
    let system = "You fill a small widget. Answer the question from the text alone, as of today. Reply with JSON only: {\"figure\": the answer itself in at most 14 characters with its unit, \"line\": one plain sentence of at most 12 words}. Copy every number exactly as it stands in the text. If the text does not answer the question, reply {\"figure\": \"\", \"line\": \"\"}.";
    let user = format!("Today is {}.\nQUESTION: {question}\n\nTEXT:\n{text}", Local::now().format("%A, %-d %B %Y"));
    let reply = llm.ask(json!([{ "role": "system", "content": system }, { "role": "user", "content": user }]), true, 120, 0.0, Duration::from_secs(90)).await?;
    from_the_web(&label, &reply, &text).ok_or_else(|| "the web told nothing sure".into())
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

/// Why that is nothing a widget can be. (The web's answer to "a colour picker" would only be nonsense.)
fn beyond(wish: &str) -> Option<&'static str> {
    static CAMERA: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:live )?(?:web ?cam|camera|kamera|room camera|cam)(?: (?:picture|feed|view|image|stream|bild))?$"));
    static MORE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:colou?r picker|(?:unit |currency |file )?converter|draw(?:ing)?(?: board| pad)?|white ?board|paint|web ?(?:browser|site|page)|browser|terminal|keyboard|text (?:field|box|editor)|search bar|video(?: player)?|movie|youtube(?: video)?|tv|3d model|mini ?game|snake|tetris|pong|einheitenrechner|zeichenbrett)$"));
    let wish = widget_design::bare(wish);
    if CAMERA.is_match(&wish) {
        return Some("What the camera sees stays in its own window, Sir.");
    }
    MORE.is_match(&wish).then_some("That is more than a widget can do, Sir. It can hold figures, lists, graphs, pictures, clocks and buttons.")
}

/// Builds a part he has no source for: from the first question behind it that he can answer himself; else what the web or his
/// own pen has to it is on its way (no tile yet).
async fn build(ctx: &ToolContext, wish: &str) -> (Part, Option<Tile>) {
    let shows = |of: String| Part { label: unowned(wish).to_string(), ..part(&of, Form::Best) };
    for question in questions(wish) {
        if let Some((display, spoken)) = own_answer(ctx, &question, true).await {
            info!("[WIDGETS] Built '{wish}' from his own '{question}'");
            let tile = of_answer(unowned(wish), &display, &spoken);
            return (shows(format!("ask:{question}")), Some(tile));
        }
    }
    // (Sir's own exam is not on the web: "There is none" is the answer then, or nothing.)
    if !written(wish) && his_own(wish) {
        let question = questions(wish).into_iter().find(|q| answers(q).is_some()).unwrap_or_else(|| wish.to_string());
        return (shows(format!("ask:{question}")), None);
    }
    let web = !written(wish);
    let question = if web { of_the_web(wish) } else { wish.to_string() };
    info!("[WIDGETS] '{wish}' is to be {} '{question}'", if web { "looked up as" } else { "written:" });
    (shows(format!("{}:{question}", if web { "web" } else { "pen" })), None)
}

/// The parts that show these things, those he has to build with them. (What he found for one, and whether he still looks.)
async fn gathered(ctx: &ToolContext, things: &[String]) -> (Vec<Part>, Option<Tile>, bool) {
    let (mut parts, mut built, mut looks) = (Vec::new(), None, false);
    for thing in things {
        if let Some(part) = item(thing) {
            parts.push(part);
        } else if let Some(some) = widget_design::theme(thing) {
            parts.extend(some);
        } else {
            let (part, tile) = build(ctx, thing).await;
            // (What it shows is there with the widget; what is still looked for is looked for at once.)
            let next = Instant::now() + Duration::from_secs(if tile.is_some() { widget_data::every(&part.of) } else { 0 });
            let now = tile.clone().unwrap_or_else(|| Tile { label: part.label.clone(), line: "Looking it up …".into(), ..Tile::default() });
            let mut state = lock(&STATE);
            let held = state.held.get_or_insert_with(HashMap::new);
            // (One that another widget shows already stays as it is.)
            if tile.is_some() || !held.contains_key(&part.of) {
                held.insert(part.of.clone(), Held { tile: now, next, failed: 0, looking: false, new: tile.is_none(), came: tile.is_some() });
            }
            looks |= held[&part.of].new;
            drop(state);
            built = tile.or(built);
            parts.push(part);
        }
    }
    (parts, built, looks)
}

fn of_the_web(wish: &str) -> String {
    let bare = wish.trim_start_matches("the ");
    if questions(wish).len() < 3 {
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
const OWN: [&str; 13] = ["my ", "our ", "mein ", "meine ", "meinen ", "meinem ", "meiner ", "meines ", "unser ", "unsere ", "unseren ", "unserem ", "unserer "];

/// "a clock widget" → "clock". (What is left of "a new widget" is no name.)
fn stripped(part: &str) -> String {
    const SMALL: [&str; 21] = ["a ", "an ", "the ", "your ", "some ", "another ", "one ", "small ", "little ", "big ", "new ", "live ", "ein ", "eine ", "einen ", "das ", "die ", "der ", "den ", "own ", "nice "];
    let part = part.trim().trim_end_matches("widgets").trim_end_matches("widget").trim_end_matches([' ', '-']);
    let mut part = format!("{part} ");
    while let Some(rest) = SMALL.iter().find_map(|small| part.strip_prefix(small)) {
        part = rest.trim_start().to_string();
    }
    part.trim_end().to_string()
}

/// "the clock and the bitcoin price" → ["clock", "bitcoin price"]: a widget each.
fn parts(what: &str) -> Vec<String> {
    if let Some(w) = bearing(what) {
        return vec![w.name];
    }
    // ("Rock and roll quotes" is one; "the clock and the weather" are two, for he has both.)
    let split: Vec<String> = what.split(", ").flat_map(|p| p.split(" and ")).flat_map(|p| p.split(" und ")).map(stripped).filter(|p| !p.is_empty()).collect();
    let has = |p: &String| known(p).is_some() || item(p).is_some();
    let had = split.iter().filter(|p| has(p)).count();
    if split.len() > 1 && (had == split.len() || item(what).is_none() && had + 1 >= split.len()) { split } else { vec![stripped(what)].into_iter().filter(|p| !p.is_empty()).collect() }
}

/// What one widget is to show, where that is several things: "the weather, my next lesson and a graph of my cpu".
fn several(what: &str) -> Option<Vec<String>> {
    let things: Vec<String> = widget_design::things(what);
    let has = things.iter().filter(|thing| item(thing).is_some()).count();
    let each = things.iter().all(|thing| ["the ", "my ", "a ", "an ", "das ", "die ", "der ", "den ", "mein", "ein"].iter().any(|word| thing.starts_with(word)));
    (things.len() > 1 && (has > 0 || each || things.len() > 2)).then(|| things.iter().map(|thing| stripped(thing)).filter(|thing| !thing.is_empty()).collect())
}

/// What he has ready by that name.
fn known(name: &str) -> Option<(&'static str, What)> {
    let name = unowned(name.trim_start_matches("the "));
    KNOWN.iter().find(|(own, _, others)| *own == name || others.contains(&name)).map(|(own, what, _)| (*own, *what))
}

/// The one whose whole name this is, though it names several things ("the clock, weather and moon widget").
fn bearing(what: &str) -> Option<Widget> {
    let bare = |name: &str| crate::intents::normalize_phrase(name);
    let what = bare(&stripped(what));
    all().into_iter().find(|w| bare(&w.name) == what)
}

/// The widget of Sir's he means by that name. `loosely`: it is surely about a widget, so a part of its name will do. ("Close the
/// weather map" is no order for the weather.)
fn meant(name: &str, loosely: bool) -> Option<Widget> {
    if IT.contains(&name) {
        return latest(180);
    }
    let name = unowned(name);
    let all = all();
    if ["last", "last one", "newest", "newest one", "latest", "latest one", "letzte", "neueste"].contains(&name) {
        return all.into_iter().max_by_key(|w| w.turn);
    }
    let titled = |w: &Widget| w.design.title.as_ref().is_some_and(|title| title.eq_ignore_ascii_case(name));
    let own = known(name).map(|(own, _)| own);
    let of = item(name).map(|part| part.of);
    let within = |long: &str, short: &str| format!(" {} ", long.replace(',', "")).contains(&format!(" {short} "));
    let part_of = |name: &str| all.iter().find(|w| !name.is_empty() && (within(&w.name, name) || within(name, &w.name)));
    all.iter()
        .find(|w| w.name == name)
        .or_else(|| all.iter().find(|w| titled(w)))
        .or_else(|| all.iter().find(|w| own.is_some_and(|own| w.name == own)))
        .or_else(|| all.iter().find(|w| of.as_ref().is_some_and(|of| w.only(of))))
        .or_else(|| if loosely { part_of(own.unwrap_or(name)) } else { None })
        // ("The cpu" in a widget that shows it with other things.)
        .or_else(|| all.iter().find(|w| loosely && of.as_ref().is_some_and(|of| w.holds(of))))
        .cloned()
}

/// Which mean the one he had to do with last.
const IT: [&str; 9] = ["it", "that", "this", "them", "that one", "this one", "es", "das", "ihn"];

/// Whether a wish is about something of Sir's: "my next exam", "days until my birthday".
fn his_own(wish: &str) -> bool {
    // ("How much money I have left".)
    let wish = format!(" {wish} ");
    OWN.iter().any(|own| wish.contains(&format!(" {own}"))) || [" i ", " ive ", " im ", " ich "].iter().any(|he| wish.contains(he))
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

/// What Sir wants changed about how a widget is made ("make the weather widget blue", "add the wind to it"), or the new one
/// that is to show what he puts "into a widget". (`last`: the one he had to do with a moment ago.)
fn redesigned(s: &str, last: Option<&Widget>) -> Option<Value> {
    const NEW: [&str; 11] = ["a", "an", "one", "another", "new", "ein", "eine", "einen", "einem", "neues", "neuen"];
    let (name, op) = widget_design::changes(s)?;
    let of = match &op {
        Op::Add(of) | Op::Drop(of) | Op::Title(of) | Op::Form { of, .. } | Op::Move { of, .. } | Op::Large { of, .. } | Op::Warn { of, .. } => of.as_str(),
        _ => "",
    };
    // ("Add a clock widget", "put the weather widget on top": the widget itself.)
    if of.contains("widget") {
        return None;
    }
    let order = |name: &str| Some(json!({ "action": "change", "what": name, "do": op }));
    if !s.contains("widget") {
        // Without the word only what can be done with that one. (A timer, an alarm and a note have orders of their own.)
        let last = last?;
        let fits = match &op {
            Op::Add(of) => {
                let (parts, unknown) = widget_design::of_wish(of);
                let theirs = ["timers", "alarm", "reminders", "notes", "todo", "shopping", "music", "player", "homework", "exams", "birthdays", "habits"];
                !parts.is_empty() && unknown.is_empty() && (s.ends_with(" it") || !parts.iter().any(|part| theirs.contains(&part.of.as_str())))
            }
            // ("Show me that again" is about what he said, "name that song" about the music.)
            Op::Back => !last.before.is_empty() && !(s.ends_with("again") && ["show", "give me"].iter().any(|verb| s.starts_with(verb))),
            Op::Title(_) if !["call it ", "name it ", "title it ", "rename it ", "rename that ", "nenn es ", "nenne es "].iter().any(|said| s.starts_with(said)) => false,
            op => last.design.with(op).is_ok_and(|new| new != last.design),
        };
        return if fits { order(&last.name) } else { None };
    }
    if NEW.contains(&name.as_str()) {
        let what = match &op {
            Op::Add(of) => of.clone(),
            Op::Form { form, of, .. } if !of.is_empty() => format!("{of} as a {}", if *form == Form::Dial { json!("analog") } else { json!(form) }.as_str()?),
            _ => return None,
        };
        let (parts, unknown) = widget_design::of_wish(&what);
        let things = several(&what).unwrap_or_else(|| vec![stripped(&what)]);
        let mut new = json!({ "action": "put", "what": things, "on": "" });
        if things.len() > 1 {
            new["one"] = json!(true);
        }
        return (!parts.is_empty() && unknown.is_empty()).then_some(new);
    }
    if ["all", "all my", "all the", "every", "alle", "alle meine"].contains(&name.as_str()) || s.contains("widgets") && name.is_empty() {
        return if all().is_empty() { None } else { order("all") };
    }
    let one = if name.is_empty() { last.cloned().or_else(|| Some(all()).filter(|all| all.len() == 1).map(|mut all| all.remove(0))) } else { meant(&name, true) };
    match one {
        Some(w) => order(&w.name),
        None if name.is_empty() && all().is_empty() || !name.is_empty() && of_the_hud(&[name.clone()]) => None,
        None => order(&name),
    }
}

/// The sentence as the rules read it, but with the commas that stand between the things of a wish. (None: it has none.)
fn with_commas(original: &str, s: &str) -> Option<String> {
    let bare = |s: &str| crate::intents::normalize_phrase(s);
    let (mut s, mut from) = (s.to_string(), 0);
    for (at, _) in original.match_indices(", ") {
        let (before, after) = (bare(&original[..at]), bare(&original[at + 2..]));
        let (left, right) = (before.rsplit(' ').next().unwrap_or(""), after.split(' ').next().unwrap_or(""));
        if left.is_empty() || left.starts_with("widget") || ["", "with", "that", "which", "on", "for", "showing", "displaying", "please", "mit", "auf", "bitte"].contains(&right) || crate::countries::is_land(right) {
            continue;
        }
        if let Some(found) = s[from..].find(&format!("{left} {right}")) {
            from += found + left.len();
            s.insert(from, ',');
        }
    }
    (from > 0).then_some(s)
}

/// Whether all of it is one wish, "and" and all: "a widget with a checklist of buy milk and call grandma", "… the time in Tokyo and
/// the bitcoin price". (Its second half would pass for an order of its own.)
pub fn whole(said: &str) -> bool {
    let lower = said.to_lowercase();
    let several = [" and ", " und ", ","].iter().any(|word| lower.contains(word)) && ![" and then ", " und dann "].iter().any(|word| lower.contains(word));
    several && command(said).is_some_and(|order| order["action"] == "put" && order["what"].as_array().is_some_and(|what| !what.is_empty() && what.iter().filter_map(Value::as_str).all(had_by_him)))
}

/// Whether he has a source for it, by that name.
fn had_by_him(thing: &str) -> bool {
    known(thing).is_some() || item(thing).is_some()
}

pub fn command(original: &str) -> Option<Value> {
    let s = crate::intents::normalize_phrase(original);
    with_commas(original, &s).and_then(|s| read(&s)).or_else(|| read(&s))
}

fn read(s: &str) -> Option<Value> {
    // ("Show the now playing widget again": the HUD's own line, `hud_feel`.)
    if s.contains("now playing") && s.ends_with(" again") {
        return None;
    }
    let s = s.replace(" or something", "").replace(" oder sowas", "");
    // "Open the widget studio", "edit the weather widget", "let me build a widget myself".
    static STUDIO: LazyLock<Regex> = LazyLock::new(|| {
        rule(concat!(
            r"(?:(?:open|show|start|launch|bring up|pull up|go to|öffne|zeige?|starte?)(?: me| up| mir)? )?(?:the |my |your |das |die |den |dein |deine )?widgets?[ -]?(?:studio|editor|builder|designer|maker|workshop|creator|catalogue?|werkstatt|baukasten)",
            r"|(?:edit|customi[sz]e|configure|modify|adjust|change|bearbeite|ändere) (?:the |my |your |das |mein |die |meine )?(?:(?P<of>.+?)[ -])??widgets?(?: (?:by hand|myself|in the (?:studio|editor)))?",
            r"|(?:let me|(?:i|we) (?:want|wanna|would like|d like)(?: to)?|id like to|can i|lass mich|ich (?:will|möchte)) (?:build|edit|design|make|create|customi[sz]e|change)?(?: ?(?:a|an|my|the|my own|a new|ein|mein|mein eigenes|ein eigenes))* ?widgets? (?:myself|by hand|on my own|by myself|selbst (?:bauen|machen|gestalten)|(?:bauen|bearbeiten))",
            r"|(?:meine |die )?widgets bearbeiten"
        ))
    });
    if let Some(c) = STUDIO.captures(&s) {
        let mut order = json!({ "action": "studio" });
        if let Some(of) = c.name("of").map(|of| of.as_str().trim()).filter(|of| !matches!(*of, "this" | "that" | "all" | "alle" | "die" | "meine")) {
            order["what"] = json!(unowned(of));
        }
        return Some(order);
    }
    // "A blue weather widget", "a clock widget in red": that one, in that colour.
    if let Some((rest, look)) = widget_design::tinted(&s) {
        // ("A solar system widget": all of it is what it shows.)
        let whole = ordered(&s).filter(|order| order["action"] == "put" && order["what"].as_array().is_some_and(|what| !what.is_empty() && what.iter().filter_map(Value::as_str).all(had_by_him)));
        if whole.is_some() {
            return whole;
        }
        // ("A sunset widget", "a matrix widget": the word is what it shows.)
        let itself = item(&look).is_some() || widget_design::theme(&look).is_some();
        let sure = |order: &Value| order["what"].as_array().is_some_and(|what| !(what.is_empty() && itself) && what.iter().filter_map(Value::as_str).all(|thing| had_by_him(thing) || widget_design::theme(thing).is_some()));
        if let Some(mut order) = ordered(&rest).filter(|order| order["action"] == "put" && sure(order)) {
            order["look"] = json!(look);
            return Some(order);
        }
    }
    ordered(&s)
}

fn ordered(s: &str) -> Option<Value> {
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
    static FRONT: LazyLock<Regex> = LazyLock::new(|| rule(r"(?:keep|put|bring|pin|leave|have|let|send|move|push|place|lass|halte|schick|schieb|stell|leg|setz|hol) (?P<what>.+?)(?:[ -]?widgets?)?(?: go| stay| stand| be)? (?P<how>(?:always )?(?:in front|on top)(?: of (?:everything|all|(?:all )?(?:my |the )?(?:other )?windows))?|(?:back )?behind (?:everything|(?:all )?(?:my |the )?(?:other )?windows)|(?:back )?on the desktop again|(?:back )?(?:to|in|into) the (?:front|foreground|back|background)|im vordergrund|in den (?:vorder|hinter)grund|nach (?:vorne?|hinten)|hinter (?:den|die|meine|meinen) fenstern?)"));
    let last = latest(180);
    if !s.contains("widget") && last.is_none() && !KNOWN.iter().any(|(own, _, others)| s.contains(own) || others.iter().any(|o| s.contains(o))) && all().iter().all(|w| !s.contains(&w.name)) {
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
    if let Some(order) = redesigned(s, last.as_ref()) {
        return Some(order);
    }
    // "Close it", "put it on the TV too" right after it came up.
    static GONE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:remove|delete|close|hide|clear|get rid of|entferne?|lösche?) (?:it|that|this|es|das)(?: again| wieder)?|(?:take|put) (?:it|that|this) (?:away|down|off)(?: again)?|(?:nimm|mach|mache) (?:es|das) (?:wieder )?(?:weg|zu))$"));
    static THERE: LazyLock<Regex> = LazyLock::new(|| rule(r"(?:put|show|move|bring|send|have|i want|zeige?|pack|lege?|schiebe?|mach) (?:it|that|this|es|das) (?:also |too |auch )?ON(?: too| as well| also| auch)?"));
    if let Some(w) = &last {
        if GONE.is_match(s) && latest(60).is_some() {
            return Some(json!({ "action": "remove", "what": w.name, "on": "" }));
        }
        if let Some(c) = THERE.captures(s) {
            return put(vec![w.name.clone()], on(&c));
        }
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
    // ("Put the music in the background" is no word about the widget, unless he says so.)
    let plain = |how: &str| ["in front", "on top", "behind", "desktop", "im vordergrund", "hinter "].iter().any(|w| how.contains(w));
    if let Some((c, name)) = FRONT.captures(s).filter(|c| s.contains("widget") || last.is_some() || plain(&c["how"])).and_then(|c| there(&c["what"]).map(|name| (c, name))) {
        return Some(json!({ "action": "front", "what": name, "front": !["behind", "desktop", "back", "hinte"].iter().any(|w| c["how"].contains(w)) }));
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
    // (One widget, whatever it shows; "widgets" are one for each.)
    let single = !s.contains("widgets");
    let whole = |things: Vec<String>, title: Option<&str>, on: &str| {
        let mut order = put(things, on)?;
        order["one"] = json!(true);
        if let Some(title) = title {
            order["title"] = json!(title);
        }
        Some(order)
    };
    if let Some((first, what)) = placed.or_else(|| BARE.captures(&s).map(|c| ("", c["what"].to_string()))) {
        let (what, last) = LAST.captures(&what).map_or((what.clone(), ""), |l| (l["what"].to_string(), on(&l)));
        let to = if first.is_empty() { last } else { first };
        if let Some(things) = several(&what).filter(|_| single) {
            return whole(things, None, to);
        }
        let what = if single && item(&what).is_some() { vec![stripped(&what)] } else { parts(&what) };
        return if to.is_empty() && of_the_hud(&what) { None } else { put(what, to) };
    }
    // "A gaming widget with my cpu, my gpu and what I played", "a weather widget for Berlin", "a countdown widget for Christmas".
    static NAMED: LazyLock<Regex> = LazyLock::new(|| rule(r"(?P<verb>PUT )?(?:me |us |mir |uns )?(?P<article>a |an |another |one |ein |eine |einen |noch ein )?(?:own |new |small |little |big |custom |nice |cool |neues |kleines |schönes )*(?P<name>.+?)[ -]?widget(?: ON)? (?P<join>(?:that|which|das|die|der)(?: only| just| always)? (?:shows?|tells?|says?|displays?|counts?|has|have|gives?|tracks?|reads?|includes?|contains?)(?: me| us)?|(?:das|die|der)(?: mir)?|showing|displaying|with|for|of|about|in|mit|für|von|über) (?P<what>.+?)(?: anzeigt| zeigt| hat)?"));
    if let Some(c) = NAMED.captures(&s).filter(|c| single && (c.name("verb").is_some() || c.name("article").is_some())) {
        let (what, last) = LAST.captures(&c["what"]).map_or((c["what"].to_string(), ""), |l| (l["what"].to_string(), on(&l)));
        let (name, to) = (unowned(&c["name"]).to_string(), if last.is_empty() { on(&c) } else { last });
        // ("Weather for Berlin" is one thing.)
        let together = format!("{name} {} {what}", &c["join"]);
        if item(&together).is_some() {
            return put(vec![stripped(&together)], to);
        }
        let own = item(&name);
        let mut things = several(&what).unwrap_or_else(|| vec![stripped(&what)]);
        let known_to_him = things.iter().all(|thing| item(thing).is_some() || widget_design::theme(thing).is_some());
        if own.is_none() && !known_to_him && widget_design::theme(&name).is_none() && things.len() < 2 {
            return None;
        }
        // ("A weather widget with the wind": the weather too. "A PC widget with my cpu and my gpu": those.)
        if own.as_ref().is_some_and(|own| own.of != "pc" && things.iter().all(|thing| item(thing).is_none_or(|part| part.of != own.of))) {
            things.insert(0, name.clone());
        }
        return whole(things, Some(name.as_str()).filter(|_| own.is_none()), to);
    }
    if let Some(c) = BEFORE.captures(&s) {
        // "Put that information into a widget" is no name; nor is all that ends in the word one ("I like the clock widget").
        static INTO: LazyLock<Regex> = LazyLock::new(|| re(r" (?:into|in|to|as|als)(?: an?| the| my| your| ein| eine| einen)?$"));
        let (what, to) = (parts(&c["what"]), on(&c));
        let named = c.name("verb").is_some() || ["a ", "an ", "another ", "ein ", "eine ", "einen "].iter().any(|a| s.starts_with(a)) || !what.is_empty() && what.iter().all(|w| known(w).is_some());
        // ("A clock and moon widget" is one; "a clock and a moon widget" are two.)
        let again = [" and a ", " and an ", ", a ", ", an ", " und ein", ", ein"].iter().any(|a| c["what"].contains(a));
        if let Some(w) = bearing(&c["what"]) {
            return put(vec![w.name], to);
        }
        if let Some(things) = several(&c["what"]).filter(|things| named && single && !again && things.iter().all(|thing| item(thing).is_some())) {
            return whole(things, None, to);
        }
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
    // (One of them makes the others widgets as well: "the weather, the clock and the news".)
    let own = |w: &String| known(w).is_some_and(|(own, _)| own != "music");
    let ready = !what.is_empty() && (what.iter().all(|w| own(w) || s.ends_with("widget") || s.ends_with("widgets")) || what.iter().any(own) && what.iter().all(|w| known(w).is_some() || item(w).is_some()));
    if ready { put(what, on(&c)) } else { None }
}


pub fn definition() -> Value {
    json!({"type": "function", "function": {
        "name": TOOL,
        "description": "Widgets that stand on Sir's TV beside J.A.I. or on his PC's screen all the time: a clock, the weather, his next appointments, the music that plays, timers, how busy the PC is; and any other he names, of as many parts as he likes, which is built from what answers it (\"a widget with the bitcoin price, my next lesson and a graph of the temperature\"). Their design is changed by word too (\"make the weather widget blue\", \"add the wind to it\", \"make it prettier\"), or by hand in the widget studio.",
        "parameters": {"type": "object", "properties": {
            "action": {"type": "string", "enum": ["put", "change", "remove", "back", "list", "move", "size", "front", "studio"]},
            "what": {"description": "What it shows (\"weather\", \"bitcoin price\"), a list of them, or \"all\". For the others: the widget's name, or \"it\"."},
            "one": {"type": "boolean", "description": "for put: all of the list in one widget"},
            "how": {"type": "string", "description": "for change, in his words: \"make it red\", \"add the humidity\", \"show the cpu as a ring\""},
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
    let one = |name: &String| {
        let made = named(name).map(|w| w.design).unwrap_or_default();
        match name.as_str() {
            "day" => "your day".into(),
            "timers" => "your timers".into(),
            "pc" => "the PC's load".into(),
            _ if made.title.as_ref().is_some_and(|title| title.eq_ignore_ascii_case(name)) => format!("the {name} widget"),
            _ if made.parts().count() > 1 => format!("the widget with {name}"),
            name if name.starts_with("my ") => format!("your {}", &name[3..]),
            name if item(name).is_none() && questions(name).len() == 1 => format!("\"{name}\""),
            name => format!("the {name}"),
        }
    };
    crate::briefing::join_and(&names.iter().map(one).collect::<Vec<String>>())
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
        return "None stands anywhere yet, Sir. I have a clock, the weather, your day, the music and the PC's load ready, and about sixty more things to build one from.".into();
    }
    let there = |on: fn(&Widget) -> bool| all.iter().filter(|w| on(w)).map(|w| w.name.clone()).collect::<Vec<_>>();
    let lines: Vec<String> = [(there(|w| w.tv), "the TV"), (there(|w| w.screen), "your screen")].iter().filter(|(names, _)| !names.is_empty()).map(|(names, place)| format!("On {place}: {}.", listed(names))).collect();
    say(lines.join("\n"), lines.join(" "))
}

pub async fn run(ctx: &ToolContext, args: &Value) -> Result<String, String> {
    let whole = args["one"] == true;
    let look = args["look"].as_str().and_then(|look| widget_design::look_called(look).or_else(|| look.contains(':').then(|| look.to_string())));
    // (A widget's own name may hold a comma; what stands in one is named one by one already.)
    let split = |one: &str| {
        let one = one.trim().to_lowercase();
        if named(&one).is_some() || item(&one).is_some() { vec![one] } else if whole { several(&one).unwrap_or_else(|| vec![stripped(&one)]) } else { parts(&one) }
    };
    let names: Vec<String> = match &args["what"] {
        Value::String(one) => split(one),
        Value::Array(some) => some.iter().filter_map(Value::as_str).flat_map(split).filter(|name| !name.is_empty()).collect(),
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
            if let Some(no) = names.iter().find_map(|name| beyond(name)) {
                return Err(no.into());
            }
            let monitors = crate::monitors::recent();
            let monitor = crate::monitors::resolve(&args["monitor"], crate::wallpaper::monitor_in_use(&monitors).map(|m| m.index), &monitors);
            if !args["monitor"].is_null() && monitor.is_none() {
                return Err(crate::monitors::only(monitors.len()));
            }
            put(ctx, &names, Made { whole, title: args["title"].as_str(), look }, tv, screen, monitor).await
        }
        "change" => {
            let how = args["how"].as_str().map(crate::intents::normalize_phrase).unwrap_or_default();
            let op = serde_json::from_value::<Op>(args["do"].clone()).ok().or_else(|| widget_design::changes(&how).map(|(_, op)| op)).or_else(|| widget_design::look_called(&how).map(Op::Look)).ok_or("What shall I change on it, Sir?")?;
            let (mut done, mut looks, mut why) = (Vec::new(), false, String::new());
            for widget in meant()? {
                match change_design(ctx, &widget.name, &op).await {
                    Ok(building) => {
                        looks |= building;
                        done.push((TOOL, json!({ "action": "change", "what": widget.name, "do": Op::Back })));
                    }
                    Err(not) => why = not,
                }
            }
            let changed = done.len();
            // ("Undo that" after "make all my widgets red" is about all of them.)
            if changed > 1 && op != Op::Back {
                crate::undo::keep(crate::undo::Step { done: "the widgets are as they were", interface: None, made: None, windows: Vec::new(), widgets: Vec::new(), calls: done });
            }
            match changed {
                0 => Err(why),
                _ if looks => Ok("I am looking it up, Sir. It comes up in a moment.".into()),
                _ => Ok("Done, Sir.".into()),
            }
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
            let mut huds = if every && (to.is_empty() || screen) { ctx.widgets.widgets() } else { Vec::new() };
            huds.retain(|w| w.dock != crate::widgets::Dock::Away);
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
        // The window for his own hands, with that one in it.
        "studio" => {
            let of = match names.first() {
                Some(name) if !every => self::meant(name, true).ok_or("No such widget stands anywhere, Sir.")?.name,
                _ => latest(180).or_else(|| all().into_iter().next()).map(|w| w.name).unwrap_or_default(),
            };
            work_on(|s| (s.open, s.of, s.said) = (true, of, String::new()));
            crate::gui::sync_windows();
            Ok("The widget studio is open, Sir.".into())
        }
        "move" => {
            let widget = meant()?.remove(0);
            let spot = args["spot"].as_str().unwrap_or("").to_string();
            let right = spot.contains("right");
            let on_the_tv = widget.tv && (to == "tv" || !widget.screen);
            let at = if on_the_tv || !widget.screen { widget.at } else { crate::gui_tiles::corner(&widget.name, &spot).or(widget.at) };
            let line = format!("{} stands {} now, Sir.", capital(&listed(std::slice::from_ref(&widget.name))), if spot.contains(' ') { format!("at the {spot}") } else { format!("on the {spot}") });
            had(&widget.name);
            keep(Widget { right: if widget.tv { right } else { widget.right }, placed: widget.placed && at == widget.at, at, ..widget });
            Ok(line)
        }
        "size" => {
            let by = args["by"].as_f64().unwrap_or(1.25) as f32;
            let mut end = false;
            for widget in meant()? {
                // (Without a word of where: on both.)
                let next = |here: bool, now: f32| if !here { now } else if by <= 0.0 { 1.0 } else { now * by };
                let (size, there) = (next(to != "tv", widget.size), next(to != "screen", widget.size_there()));
                end |= widget.screen && to != "tv" && !(LEAST..=LARGEST).contains(&size) || widget.tv && to != "screen" && !(LEAST..=MOST_THERE).contains(&there);
                let mut widget = Widget { size: size.clamp(LEAST, LARGEST), tv_size: Some(there), ..widget };
                widget.at = crate::gui_tiles::kept_whole(&widget).or(widget.at);
                had(&widget.name);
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
                had(&widget.name);
                keep(Widget { front, screen: true, ..widget });
            }
            Ok(line.into())
        }
        other => Err(format!("Unknown action '{other}' (put, change, remove, back, list, move, size, front, studio).")),
    }
}

/// Changes how a widget is made; whether something new in it is still looked for. ("Undo that" and "change it back" bring
/// the design before.)
async fn change_design(ctx: &ToolContext, name: &str, op: &Op) -> Result<bool, String> {
    let (more, looks) = match op {
        Op::Add(what) => {
            let things = several(what).unwrap_or_else(|| vec![stripped(what)]);
            let (parts, _, building) = gathered(ctx, &things).await;
            (parts, building)
        }
        _ => (Vec::new(), false),
    };
    let _one = lock(&KEEPING);
    // (As it is now: he may have moved it meanwhile, or taken it away.)
    let mut widget = named(name).ok_or("It stands nowhere any more, Sir.")?;
    let new = match op {
        Op::Back => widget.before.pop().ok_or("Nothing was changed on it, Sir.")?,
        Op::Add(_) => widget.design.joined(more)?,
        op => widget.design.with(op)?,
    };
    if *op == Op::Back { widget.design = new } else { replaced(&mut widget, new) }
    widget.at = crate::gui_tiles::kept_whole(&widget).or(widget.at);
    had(&widget.name);
    store(widget);
    Ok(looks)
}

/// How Sir wants what he orders: one widget for all of it, called so, in that colour.
struct Made<'a> {
    whole: bool,
    title: Option<&'a str>,
    look: Option<String>,
}

async fn put(ctx: &ToolContext, names: &[String], made: Made<'_>, tv: bool, screen: bool, monitor: Option<usize>) -> Result<String, String> {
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
    let there = |name: &str| if made.whole { None } else { meant(name, false) };
    let each: Vec<&[String]> = if made.whole { vec![names] } else { names.chunks(1).collect() };
    if all().len() + each.iter().filter(|things| there(&things[0]).is_none()).count() > MOST {
        return Err(format!("{MOST} widgets are as many as I keep, Sir."));
    }
    let (mut done, mut built, mut building, mut new) = (Vec::new(), None, false, false);
    // (His own clock is the PC's: it is shown, no second one beside it.)
    let (own, mut desk) = (if screen && monitor.is_none() { own_clock(ctx) } else { None }, false);
    for things in each {
        let mut widget = match there(&things[0]) {
            Some(widget) => widget,
            None => {
                let (parts, tile, looks) = gathered(ctx, things).await;
                (building, built) = (building | looks, tile.or(built));
                made_of(parts, &things[0], made.title)
            }
        };
        if let Some(look) = made.look.clone().filter(|look| *look != widget.design.look) {
            widget.before.push(widget.design.clone());
            widget.design.look = look;
        }
        let his = own.filter(|_| widget.a_clock());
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
    if let ([one], true) = (done.as_slice(), new && !desk) {
        crate::undo::keep(crate::undo::Step { done: "the widget is gone again", interface: None, made: None, windows: Vec::new(), widgets: Vec::new(), calls: vec![(TOOL, json!({ "action": "remove", "what": one }))] });
    }
    done.last().into_iter().for_each(|name| had(name));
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

/// The widget of these parts, by the name Sir gave it, else by what it shows; `said` is his word for a single one. (Where one
/// of that name stands already, that one is made anew.)
fn made_of(parts: Vec<Part>, said: &str, title: Option<&str>) -> Widget {
    // (One of those he has ready bears its own name.)
    let own = KNOWN.iter().find(|(own, ..)| parts.len() == 1 && parts[0] == part(own, Form::Best));
    let theme = Some(unowned(said)).filter(|said| parts.len() > 1 && widget_design::theme(said).is_some());
    let title = title.or(theme);
    let name = match (title, own) {
        (Some(title), _) => title.to_string(),
        (_, Some((own, ..))) => own.to_string(),
        _ if parts.len() > 1 => widget_design::name_of(&parts),
        // ("The cpu as a ring" is called the cpu.)
        _ => item(said).filter(|part| part.form != Form::Best).map_or_else(|| unowned(said).to_string(), |part| widget_data::label(&part.of).to_lowercase()),
    };
    let design = Design { title: title.map(capital), ..Design::of(parts).laid() };
    match named(&name) {
        Some(mut widget) => {
            if widget.design.rows != design.rows {
                let old = std::mem::replace(&mut widget.design, design);
                widget.before.push(old);
            }
            widget
        }
        None => Widget { name, what: own.map_or(What::Asks, |(_, what, _)| *what), size: 1.0, design, ..Widget::default() },
    }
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

    /// These alone are his, on the PC, and show what made-up sources say.
    pub(crate) fn pretended(designs: &[(&str, Design)]) -> std::sync::MutexGuard<'static, ()> {
        let turn = fresh();
        for (name, design) in designs {
            keep(Widget { name: name.to_string(), screen: true, size: 1.0, design: design.clone(), ..Widget::default() });
        }
        let mut state = lock(&STATE);
        let held = state.held.get_or_insert_with(HashMap::new);
        for part in designs.iter().flat_map(|(_, design)| design.parts()) {
            let tile = crate::widget_face::tests::made_up(&part.of).unwrap_or_default();
            held.insert(part.of.clone(), Held { tile, next: Instant::now(), failed: 0, looking: false, new: false, came: true });
        }
        drop(state);
        turn
    }

    pub(crate) fn that(name: &str) -> Widget {
        named(name).unwrap()
    }

    #[test]
    fn the_studio_is_opened_by_word() {
        let _turn = fresh();
        for said in ["Open the widget studio", "Widget studio", "Show me the widget editor", "Edit my widgets", "Let me build a widget myself", "I want to make my own widget myself", "Öffne das Widget-Studio", "Ich will ein Widget selbst bauen", "Open the widget catalogue"] {
            assert_eq!(command(said), Some(json!({ "action": "studio" })), "{said}");
        }
        for (said, of) in [("Edit the weather widget", "weather"), ("Customize my clock widget", "clock"), ("Change the music widget by hand", "music"), ("Bearbeite das Wetter-Widget", "wetter")] {
            assert_eq!(command(said), Some(json!({ "action": "studio", "what": of })), "{said}");
        }
        for said in ["Make a widget", "Create a clock widget", "Change the weather widget to blue", "Open the workshop", "Edit the video"] {
            assert_ne!(command(said).map(|order| order["action"].clone()), Some(json!("studio")), "{said}");
        }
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

    /// What the review of 31 December 2026 found: each was heard or kept wrongly before.
    #[test]
    fn a_wish_is_heard_to_its_end() {
        let _turn = fresh();
        let what = |said: &str| command(said).map(|order| order["what"].clone()).unwrap_or_default();
        for (said, things) in [
            ("Make a widget with my next lesson, the weather and a graph of my CPU", 3),
            ("Make a widget with the weather in Paris, France and the clock", 2),
            ("Make a widget with the time in Tokyo and the bitcoin price", 2),
            ("Make a widget with the time in Tokyo, London and New York", 3),
            ("Make a widget with the weather in Paris and London and my next lesson", 3),
            ("Make a widget with the weather in Bosnia and Herzegovina", 1),
            ("Make a widget, with the clock, the weather, the moon and my next lesson, please", 4),
            ("Put the weather, the clock and the news on the TV", 3),
            ("Mach ein Widget mit der Uhr, dem Wetter und meinem Stundenplan", 3),
        ] {
            assert_eq!(what(said).as_array().map(Vec::len), Some(things), "{said}: {}", what(said));
        }
        // One wish to its last word, and two orders.
        for one in ["Make a widget with a checklist of buy milk and call grandma", "Make a widget with the time in Tokyo and the bitcoin price", "Put the weather and the clock on my screen"] {
            assert!(whole(one) && crate::compound_planner::plan(one, &Default::default()).is_none(), "{one}");
        }
        for two in ["Make a weather widget and call grandma", "Make a widget with the weather and play some music", "Put the weather on my screen and turn the volume down", "Make a weather widget and then open Spotify"] {
            assert!(!whole(two), "{two}");
        }
        assert_eq!((what("Make a solar system widget"), what("Make a blue weather widget")), (json!(["solar system"]), json!(["weather"])));
        // The word before "widget" is what it shows, where it names something.
        for said in ["Make a sunset widget", "Create a matrix widget", "Make an iron man widget"] {
            assert!(what(said).as_array().is_some_and(|what| !what.is_empty()), "{said}");
        }
        assert!(his_own("days until meinem geburtstag") && his_own("unserer katze"));
        let of = |sources: &[&str]| Design::of(sources.iter().map(|of| widget_design::part(of, Form::Best)).collect());
        keep(Widget { name: "clock".into(), design: of(&["clock"]), screen: true, size: 1.0, turn: 1, ..Widget::default() });
        keep(Widget { name: "weather and next lesson".into(), design: of(&["weather", "lesson"]), screen: true, size: 1.0, turn: 2, ..Widget::default() });
        // A name with an "and" in it is one widget, and the last one is the one made last.
        assert_eq!(command("Put the weather and next lesson widget on the TV"), Some(json!({ "action": "put", "what": ["weather and next lesson"], "on": "tv" })));
        assert_eq!(command("Edit the weather and next lesson widget").map(|order| order["what"].clone()), Some(json!("weather and next lesson")));
        assert_eq!(command("Remove the last widget").map(|order| order["what"].clone()), Some(json!("weather and next lesson")));
        assert_eq!(meant("clock", true).map(|w| w.name), Some("clock".to_string()));
        // What is about the music, a contact or his last answer is no change of the widget he made a moment ago.
        had("clock");
        for said in ["Name that song", "Call them back", "Show me that again", "Give me that again", "Add homework for tomorrow"] {
            assert_eq!(command(said), None, "{said}");
        }
        assert_eq!(command("Call it Morning").map(|order| order["do"].clone()), Some(json!({ "title": "morning" })));
        assert_eq!(command("Make the clock widget red when the temperature is above 80").map(|order| order["do"]["warn"]["of"].clone()), Some(json!("temperature")));
        assert_eq!(command("Make the clock widget red when the value is above 80").map(|order| order["do"]["warn"]["of"].clone()), Some(json!("")));
        // Drawn wider with the mouse, one step back is the width it had before.
        for (wide, done) in [(1.5, false), (2.0, false), (2.2, true)] {
            widened("clock", wide, done);
        }
        let clock = that("clock");
        assert_eq!((clock.design.wide, clock.before.last().map(|design| design.wide)), (2.2, Some(1.0)));
        other_deed();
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
        assert_eq!(questions("when i have to leave for school")[0], "when do i have to leave for school");
        assert_eq!(questions("where the iss is")[0], "where is the iss");
        assert_eq!(questions("tech news"), ["whats the news about tech"]);
        assert!(answers("where are my recordings").is_none() && his_own("how much money i have left") && !his_own("tech news in india"));
        assert!(beyond("game").is_none() && beyond("minigame").is_some());
        assert!(beyond("a colour picker").is_some() && beyond("my webcam").is_some() && beyond("the weather").is_none() && beyond("a picture of a cat").is_none());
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
        let clock = Widget { name: "clock".into(), what: What::Clock, screen: true, ..Widget::default() }.made();
        assert!(!rests(&clock));
        OWN_CLOCK.store(true, Ordering::Release);
        assert!(rests(&clock) && !rests(&Widget { front: true, ..clock.clone() }) && !rests(&Widget { monitor: Some(2), ..clock.clone() }) && !rests(&Widget { what: What::Weather, screen: true, ..Widget::default() }.made()));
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

    /// Right after he had to do with a widget: what is about it, and what only sounds so.
    #[test]
    fn it_is_the_last_widget_only_where_that_makes_sense() {
        let _turn = fresh();
        keep(Widget { name: "weather".into(), what: What::Weather, screen: true, size: 1.0, ..Widget::default() });
        had("weather");
        // (And no other way to put the last order.)
        crate::corrections::began("Make a weather widget");
        assert_eq!(crate::corrections::taken_up("Make it wider"), None);
        for said in ["Make it blue", "Add humidity too", "Add the wind to it", "Make it wider", "Make it prettier", "Call it Outside", "Show it as a graph"] {
            assert_eq!(command(said).map(|order| (order["action"].clone(), order["what"].clone())), Some((json!("change"), json!("weather"))), "{said}");
        }
        for said in ["Add milk to my shopping list", "Add milk", "Make it louder", "Turn it off", "Make it stop", "Add a timer for five minutes", "Set a timer for ten minutes", "Show me the weather", "Take it easy", "Play it again", "Make it quieter", "Call it a day", "Turn it up"] {
            assert_eq!(command(said), None, "{said}");
        }
        other_deed();
        assert_eq!(command("Make it blue"), None);
        put_away("weather");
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
