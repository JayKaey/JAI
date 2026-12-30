//! The Earth's weather and clocks: the wind as streaks of light drifting with it, the
//! temperatures as figures, the local time over the world's big cities, and a place's forecast
//! ("what's the weather there tomorrow?") said and shown on a card beside it.
//!
//! `earth.rs` and `gui_earth.rs` call in through small hooks (each marked `// readings`): the
//! actions (`parse_action`, `act`), the schedule and the painting. What an Earth shows is its own
//! (`Earth::readings`); what was fetched lives here behind a lock of its own, always taken after
//! the Earth's (never call `earth::state()` while holding it).
//!
//! What leaves the PC: the points of a lattice over the view (never finer than half a degree, two
//! degrees around Sir), all in one request to Open-Meteo at most every ten seconds while the view
//! rests, each point at most every half hour; the cities' time zones once a day; a place's
//! forecast to a tenth of a degree when he asks for one. Offline (the tests, the verifier) all of
//! it is made up.

use crate::crash_guard::lock;
use crate::earth::{self, Earth, GeoHit, PlaceKind};
use crate::earth_layers::{LiveLabel, MapView, Painted};
use crate::holo::{self, Face};
use crate::pim::{capitalise, spoken_day, DateRange};
use chrono::{Duration as Days, Local, NaiveDate, Utc};
use eframe::egui::{pos2, vec2, Align2, Color32, Painter, Pos2, Rect, Vec2};
use serde_json::Value;
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tokio::runtime::Handle;
use tracing::debug;

const OPEN_METEO: &str = "https://api.open-meteo.com/v1/forecast";
const TIMEOUT: Duration = Duration::from_secs(12);
/// A point's reading counts as fresh this long.
const FRESH: Duration = Duration::from_secs(30 * 60);
/// Between two requests for the lattice (Open-Meteo counts every point as a call), and after one
/// that failed.
const GAP: Duration = Duration::from_secs(10);
const RETRY: Duration = Duration::from_secs(60);
/// Points in one request at most, and readings kept (the stale go first past it).
const MAX_POINTS: usize = 64;
const KEPT: usize = 4_000;
/// The lattice's steps in degrees (each divides 360), and how far apart its points stand.
const STEPS: [f64; 10] = [0.5, 1.0, 2.0, 2.5, 5.0, 7.5, 10.0, 15.0, 20.0, 30.0];
const SPACING_PX: f64 = 120.0;
/// Around Sir's own position the lattice is no finer than this: nothing singles out his streets.
const NEAR_ME_STEP: f64 = 2.0;

/// The world clocks' cities: name, where, and the UTC offset in minutes the demo shows (their
/// standard time; the real ones are Open-Meteo's, summer time included).
const CITIES: [(&str, f64, f64, i32); 16] = [
    ("New York", 40.7128, -74.006, -300),
    ("Los Angeles", 34.0522, -118.2437, -480),
    ("Mexico City", 19.4326, -99.1332, -360),
    ("Sao Paulo", -23.5505, -46.6333, -180),
    ("London", 51.5072, -0.1276, 0),
    ("Berlin", 52.52, 13.405, 60),
    ("Cairo", 30.0444, 31.2357, 120),
    ("Moscow", 55.7558, 37.6173, 180),
    ("Dubai", 25.2048, 55.2708, 240),
    ("Mumbai", 19.076, 72.8777, 330),
    ("Bangkok", 13.7563, 100.5018, 420),
    ("Beijing", 39.9042, 116.4074, 480),
    ("Tokyo", 35.6895, 139.6917, 540),
    ("Sydney", -33.8688, 151.2093, 600),
    ("Auckland", -36.8485, 174.7633, 720),
    ("Honolulu", 21.3069, -157.8583, -600),
];

// ------------------------------------------------------------------------------ orders ----

/// The Earth's layers here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layer {
    Wind,
    Temps,
    Clocks,
}

impl Layer {
    /// By any of its names ("wind", "temperatures", "world clocks", "Weltuhren").
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name.trim().to_lowercase().as_str() {
            "wind" | "winds" | "the wind" | "wind map" | "windkarte" => Self::Wind,
            "temperatures" | "temperature" | "temps" | "temperature map" | "temperaturen" | "temperatur" | "temperaturkarte" => Self::Temps,
            "clocks" | "world clocks" | "world clock" | "time zones" | "timezones" | "weltuhren" | "weltuhr" | "uhren" | "zeitzonen" => Self::Clocks,
            _ => return None,
        })
    }

    fn noun(self) -> &'static str {
        match self {
            Self::Wind => "wind",
            Self::Temps => "temperatures",
            Self::Clocks => "world clocks",
        }
    }
}

/// What the Earth is asked to do here.
#[derive(Debug, Clone, PartialEq)]
pub enum Order {
    Show(Layer),
    Hide(Layer),
    /// "What's the weather there tomorrow?": the place ("here": the one on the map) and the
    /// day or days said.
    Forecast { place: String, day: Option<String> },
    /// A spot marked by name: where a photo was taken.
    Pin { lat: f64, lon: f64, name: String },
}

impl Order {
    /// It shows another place (following a flight ends).
    pub fn flies(&self) -> bool {
        matches!(self, Self::Forecast { .. } | Self::Pin { .. })
    }
}

/// What an Earth shows of them (each its own: the tests draw several at once).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shown {
    pub wind: bool,
    pub temps: bool,
    pub clocks: bool,
    /// The forecast asked for last: its card stands beside its place while that is marked.
    pub forecast: Option<Forecast>,
}

impl Shown {
    fn set(&mut self, layer: Layer, on: bool) {
        match layer {
            Layer::Wind => self.wind = on,
            Layer::Temps => self.temps = on,
            Layer::Clocks => self.clocks = on,
        }
    }

    /// Whether a layer of theirs is on, by any of its names; None for a name that is none.
    pub fn shown(&self, name: &str) -> Option<bool> {
        Layer::parse(name).map(|l| match l {
            Layer::Wind => self.wind,
            Layer::Temps => self.temps,
            Layer::Clocks => self.clocks,
        })
    }

    /// "Hide everything": the layers go (a forecast's card stays with its place).
    pub fn hide_layers(&mut self) {
        (self.wind, self.temps, self.clocks) = (false, false, false);
    }
}

/// One day of a forecast.
#[derive(Debug, Clone, PartialEq)]
pub struct Day {
    pub date: NaiveDate,
    pub code: Option<i64>,
    pub max: f64,
    pub min: f64,
    /// The chance of rain, percent.
    pub rain: Option<f64>,
}

/// A place's days ahead, for its card.
#[derive(Debug, Clone, PartialEq)]
pub struct Forecast {
    pub place: String,
    pub lat: f64,
    pub lon: f64,
    pub days: Vec<Day>,
}

/// The wind and the temperature at a point now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reading {
    pub temp: f64,
    pub kmh: f64,
    /// Where the wind comes from, degrees.
    pub from: f64,
}

impl Reading {
    /// The wind as it blows: (east, north), km/h.
    fn flow(&self) -> (f64, f64) {
        let r = self.from.to_radians();
        (-self.kmh * r.sin(), -self.kmh * r.cos())
    }
}

/// The Earth's `parse_action` hook: None when the action is not one of ours.
pub fn parse_action(action: &str, args: &Value) -> Option<Result<Order, String>> {
    let text = |key: &str| args.get(key).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    let number = |key: &str| args.get(key).and_then(|v| v.as_f64().or_else(|| v.as_str()?.trim().parse().ok()));
    Some(Ok(match action {
        "show_wind" | "wind" => Order::Show(Layer::Wind),
        "show_temperatures" | "show_temperature" | "temperatures" => Order::Show(Layer::Temps),
        "show_world_clocks" | "show_clocks" | "world_clocks" | "show_time_zones" => Order::Show(Layer::Clocks),
        "hide_wind" => Order::Hide(Layer::Wind),
        "hide_temperatures" => Order::Hide(Layer::Temps),
        "hide_world_clocks" | "hide_clocks" => Order::Hide(Layer::Clocks),
        "hide_layer" => Order::Hide(text("layer").as_deref().and_then(Layer::parse)?),
        "show_forecast" | "forecast" | "weather_forecast" => Order::Forecast { place: text("place").unwrap_or_else(|| "here".into()), day: text("day").or_else(|| text("date")) },
        "show_pin" | "pin" => match (number("lat"), number("lon")) {
            (Some(lat), Some(lon)) if lat.abs() <= 90.0 && lon.abs() <= 180.0 => Order::Pin { lat, lon, name: text("name").unwrap_or_else(|| "Here".into()) },
            _ => return Some(Err("show_pin needs lat and lon".into())),
        },
        _ => return None,
    }))
}

/// The Earth's `act` hook: (the block, the line JAI says).
pub async fn act(order: Order, offline: bool) -> (String, String) {
    match order {
        Order::Show(layer) => {
            earth::state().readings.set(layer, true);
            match layer {
                Layer::Wind => ("Wind: Open-Meteo, now, drawn as it blows.".into(), "Here's the wind, Sir.".into()),
                Layer::Temps => ("Temperatures: Open-Meteo, now.".into(), "Here are the temperatures, Sir.".into()),
                Layer::Clocks => ("World clocks: the local time in sixteen cities.".into(), "Here are the world clocks, Sir.".into()),
            }
        }
        Order::Hide(layer) => {
            earth::state().readings.set(layer, false);
            let verb = if layer == Layer::Wind { "is" } else { "are" };
            (format!("Layer off: {}.", layer.noun()), format!("The {} {verb} off, Sir.", layer.noun()))
        }
        Order::Forecast { place, day } => forecast(&place, day.as_deref(), offline).await,
        Order::Pin { lat, lon, name } => {
            earth::mark(&GeoHit { name: name.clone(), lat, lon, kind: PlaceKind::Landmark { metres: 4_000, high: 0 }, people: None });
            (format!("{name}: {}.", earth::coords_label(lat, lon)), "Here, Sir.".into())
        }
    }
}

// ---------------------------------------------------------------------------- forecast ----

/// "What's the weather there tomorrow?": the place on the map (or one named), its days asked
/// said, and three days from the first of them on a card beside it.
async fn forecast(name: &str, day: Option<&str>, offline: bool) -> (String, String) {
    let hit = match earth::place_asked(name, offline).await {
        Ok(hit) => hit,
        Err(said) => return said,
    };
    if !earth::pointing(name) {
        earth::mark(&hit);
    }
    let place = earth::his_own(name).map_or_else(|| hit.spoken(), String::from);
    let days = if offline { Some(demo_forecast(Local::now().date_naive())) } else { fetch_forecast(hit.lat, hit.lon).await };
    let Some(days) = days else {
        return ("The forecast could not be read.".into(), format!("I can't reach the forecast right now, Sir; {place} is on the map."));
    };
    let today = Local::now().date_naive();
    let range = asked_days(day, today);
    let card: Vec<Day> = days.iter().filter(|d| d.date >= range.from.max(today)).take(3).cloned().collect();
    let display = format!(
        "{}: {} (Open-Meteo).",
        hit.name,
        card.iter().map(|d| format!("{} {}/{} °C {}{}", d.date.format("%a %-d %b"), deg(d.max), deg(d.min), sky_word(d.code), d.rain.map(|r| format!(", rain {}%", deg(r))).unwrap_or_default())).collect::<Vec<_>>().join("; ")
    );
    if !card.is_empty() {
        earth::state().readings.forecast = Some(Forecast { place: hit.name.clone(), lat: hit.lat, lon: hit.lon, days: card });
    }
    (display, forecast_said(&days, &range, &place, today))
}

/// The days said ("tomorrow", "this weekend", "am Wochenende", "on Saturday"); none said: the
/// next three. (The time of day is no part of it: "tomorrow morning", "morgen früh".)
fn asked_days(day: Option<&str>, today: NaiveDate) -> DateRange {
    const TIME_OF_DAY: [&str; 9] = ["morning", "afternoon", "evening", "night", "früh", "frueh", "vormittag", "nachmittag", "abend"];
    let day = day.unwrap_or("").to_lowercase();
    let words: Vec<&str> = day.split_whitespace().filter(|w| !TIME_OF_DAY.contains(w)).collect();
    // ("The next few days", "die nächsten Tage": no number, the next three.)
    let few = words.iter().any(|w| matches!(*w, "days" | "tage")) && !words.iter().any(|w| w.chars().all(|c| c.is_ascii_digit()));
    if words.is_empty() || few {
        return DateRange { from: today, to: today + Days::days(2), label: "the next three days".into() };
    }
    crate::pim::parse_range(Some(&words.join(" ")), today)
}

/// "18", "-3": a temperature as said and shown.
fn deg(t: f64) -> String {
    format!("{:.0}", t.round() + 0.0)
}

/// What he says of the days asked: one day whole ("Tomorrow in Rome it'll be 18 degrees and
/// partly cloudy, falling to 9 at night, with a 40 percent chance of rain, Sir."), up to three
/// day by day, a longer stretch by its highs and its wet days.
pub fn forecast_said(days: &[Day], range: &DateRange, place: &str, today: NaiveDate) -> String {
    let asked: Vec<&Day> = days.iter().filter(|d| d.date >= range.from.max(today) && d.date <= range.to).collect();
    if asked.is_empty() {
        return if range.to < today { "The forecast only looks ahead, Sir.".into() } else { format!("I can only see {} days ahead, Sir.", days.len()) };
    }
    let degrees = |t: f64| {
        let d = deg(t);
        let unit = if d == "1" || d == "-1" { "degree" } else { "degrees" };
        format!("{d} {unit}")
    };
    let sky = |d: &Day| d.code.map_or("unsettled weather", crate::location_engine::weather_code_text);
    let rain = |d: &Day| d.rain.filter(|p| *p >= 30.0).map(|p| format!(", with a {} percent chance of rain", deg(p))).unwrap_or_default();
    match asked.as_slice() {
        [d] => {
            let when = match (d.date - today).num_days() {
                0 => "Today".to_string(),
                1 => "Tomorrow".to_string(),
                _ => format!("On {}", spoken_day(d.date, today)),
            };
            format!("{when} in {place} it'll be {} and {}, falling to {} at night{}, Sir.", degrees(d.max), sky(d), deg(d.min), rain(d))
        }
        few if few.len() <= 3 => {
            let each: Vec<String> = few.iter().map(|d| format!("{} {} and {}{}", capitalise(&spoken_day(d.date, today)), degrees(d.max), sky(d), rain(d))).collect();
            format!("{} in {place}, Sir: {}.", capitalise(&range.label), each.join("; "))
        }
        many => {
            let (lo, hi) = many.iter().fold((f64::MAX, f64::MIN), |(lo, hi), d| (lo.min(d.max), hi.max(d.max)));
            let wet: Vec<String> = many.iter().filter(|d| d.rain.is_some_and(|p| p >= 50.0)).map(|d| d.date.format("%A").to_string()).collect();
            let wet = match wet.as_slice() {
                [] => String::new(),
                [one] => format!(", with rain likely on {one}"),
                [rest @ .., last] => format!(", with rain likely on {} and {last}", rest.join(", ")),
            };
            format!("{} in {place}, Sir: highs from {} to {}{wet}.", capitalise(&range.label), deg(lo), degrees(hi))
        }
    }
}

/// The sky in a word, for the card.
fn sky_word(code: Option<i64>) -> &'static str {
    match code.unwrap_or(-1) {
        0 | 1 => "clear",
        2 => "partly",
        3 => "cloudy",
        45 | 48 => "fog",
        51..=57 => "drizzle",
        61..=67 | 80..=82 => "rain",
        71..=77 | 85 | 86 => "snow",
        95..=99 => "storms",
        _ => "",
    }
}

fn forecast_url(lat: f64, lon: f64) -> String {
    // (To a tenth of a degree: a forecast needs no finer, and no finer leaves the PC.)
    format!(
        "{OPEN_METEO}?latitude={lat:.1}&longitude={:.1}&daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max&timezone=auto&forecast_days=14",
        earth::wrap_lon(lon)
    )
}

async fn fetch_forecast(lat: f64, lon: f64) -> Option<Vec<Day>> {
    parse_forecast(&earth::get_json(&forecast_url(lat, lon), TIMEOUT).await.ok()?)
}

/// Open-Meteo's daily forecast: a day for each date it gives.
pub fn parse_forecast(v: &Value) -> Option<Vec<Day>> {
    let d = &v["daily"];
    let at = |key: &str, i: usize| d[key].get(i).and_then(Value::as_f64);
    let days: Vec<Day> = d["time"]
        .as_array()?
        .iter()
        .enumerate()
        .filter_map(|(i, t)| {
            let date = NaiveDate::parse_from_str(t.as_str()?, "%Y-%m-%d").ok()?;
            Some(Day { date, code: d["weather_code"].get(i).and_then(Value::as_i64), max: at("temperature_2m_max", i)?, min: at("temperature_2m_min", i)?, rain: at("precipitation_probability_max", i) })
        })
        .collect();
    (!days.is_empty()).then_some(days)
}

/// The demo's two weeks (offline and in the tests): made up, the same every time.
pub(crate) fn demo_forecast(today: NaiveDate) -> Vec<Day> {
    const CODES: [i64; 7] = [2, 61, 3, 0, 80, 1, 95];
    const RAIN: [f64; 7] = [20.0, 70.0, 40.0, 5.0, 60.0, 10.0, 80.0];
    (0..14)
        .map(|k: usize| {
            let max = 17.0 + 4.0 * (k as f64 * 0.9).sin();
            Day { date: today + Days::days(k as i64), code: Some(CODES[k % 7]), max, min: max - 8.0, rain: Some(RAIN[k % 7]) }
        })
        .collect()
}

// --------------------------------------------------------------------------- the store ----

/// A streak of the wind: where it has been (oldest first, its head last), how old it is and how
/// long it lives, the time since its last point, and the wind it rides.
#[derive(Default)]
struct Particle {
    trail: Vec<(f64, f64)>,
    age: f32,
    life: f32,
    since: f32,
    kmh: f64,
}

#[derive(Default)]
struct Store {
    /// Readings by lattice point (hundredths of a degree) and when they came.
    readings: HashMap<(i32, i32), (Reading, Instant)>,
    /// The lattice the last frame drew: its step and its points.
    step: f64,
    wanted: Vec<(i32, i32)>,
    busy: bool,
    /// When the lattice was last asked for, and how long until the next.
    asked: Option<(Instant, Duration)>,
    /// The cities' UTC offsets (seconds) and the UTC day they were read on.
    offsets: Option<(NaiveDate, Vec<Option<i32>>)>,
    clocks_busy: bool,
    clocks_asked: Option<(Instant, Duration)>,
    particles: Vec<Particle>,
    /// The egui time the streaks last moved, and the dice they are born by.
    moved: f64,
    dice: u64,
}

static STORE: LazyLock<Mutex<Store>> = LazyLock::new(Default::default);

fn store() -> MutexGuard<'static, Store> {
    lock(&STORE)
}

/// A lattice point's key: hundredths of a degree, the longitude in [-180, 180).
fn key(lat: f64, lon: f64) -> (i32, i32) {
    ((lat * 100.0).round() as i32, (((lon + 180.0).rem_euclid(360.0) - 180.0) * 100.0).round() as i32)
}

fn unkey(k: (i32, i32)) -> (f64, f64) {
    (k.0 as f64 / 100.0, k.1 as f64 / 100.0)
}

/// The Earth's schedule hook (every frame, the Earth's lock held): the lattice's readings and
/// the cities' time zones, when they are due.
pub fn schedule(rt: &Handle, demo: bool, shown: &Shown, resting: bool) {
    if demo {
        return;
    }
    let mut s = store();
    let due = |asked: Option<(Instant, Duration)>| asked.is_none_or(|(at, wait)| at.elapsed() >= wait);
    if (shown.wind || shown.temps) && resting && !s.busy && due(s.asked) {
        let points: Vec<(i32, i32)> = s.wanted.iter().filter(|k| s.readings.get(*k).is_none_or(|(_, at)| at.elapsed() >= FRESH)).take(MAX_POINTS).copied().collect();
        if !points.is_empty() {
            s.busy = true;
            s.asked = Some((Instant::now(), GAP));
            rt.spawn(async move {
                let got = earth::get_json(&current_url(&points), TIMEOUT).await;
                let mut s = store();
                s.busy = false;
                match got {
                    Ok(v) => {
                        let now = Instant::now();
                        for (k, r) in points.iter().zip(parse_current(&v)) {
                            if let Some(r) = r {
                                s.readings.insert(*k, (r, now));
                            }
                        }
                        if s.readings.len() > KEPT {
                            s.readings.retain(|_, (_, at)| at.elapsed() < FRESH);
                        }
                    }
                    Err(e) => {
                        debug!("[EARTH] Wind and temperatures: {e}");
                        s.asked = Some((Instant::now(), RETRY));
                    }
                }
                drop(s);
                earth::wake();
            });
        }
    }
    let today = Utc::now().date_naive();
    if shown.clocks && !s.clocks_busy && s.offsets.as_ref().is_none_or(|(day, _)| *day != today) && due(s.clocks_asked) {
        s.clocks_busy = true;
        s.clocks_asked = Some((Instant::now(), RETRY));
        rt.spawn(async move {
            let got = earth::get_json(&clocks_url(), TIMEOUT).await.map(|v| parse_offsets(&v));
            let mut s = store();
            s.clocks_busy = false;
            match got {
                Ok(offsets) if offsets.len() == CITIES.len() => s.offsets = Some((today, offsets)),
                other => debug!("[EARTH] World clocks: {:?}", other.err()),
            }
            drop(s);
            earth::wake();
        });
    }
}

/// Latitudes and longitudes as Open-Meteo takes several: two lists.
fn listed(points: impl Iterator<Item = (f64, f64)>) -> (String, String) {
    let (lats, lons): (Vec<String>, Vec<String>) = points.map(|(lat, lon)| (format!("{lat:.2}"), format!("{lon:.2}"))).unzip();
    (lats.join(","), lons.join(","))
}

fn current_url(points: &[(i32, i32)]) -> String {
    let (lats, lons) = listed(points.iter().map(|k| unkey(*k)));
    format!("{OPEN_METEO}?latitude={lats}&longitude={lons}&current=temperature_2m,wind_speed_10m,wind_direction_10m")
}

fn clocks_url() -> String {
    let (lats, lons) = listed(CITIES.iter().map(|c| (c.1, c.2)));
    format!("{OPEN_METEO}?latitude={lats}&longitude={lons}&current=temperature_2m&timezone=auto&forecast_days=1")
}

/// Open-Meteo's answer for several places (a list) or for one (an object).
fn each(v: &Value) -> Vec<&Value> {
    match v {
        Value::Array(list) => list.iter().collect(),
        one => vec![one],
    }
}

/// The wind and temperature now at each place asked, in its order.
pub fn parse_current(v: &Value) -> Vec<Option<Reading>> {
    each(v)
        .into_iter()
        .map(|p| {
            let c = &p["current"];
            Some(Reading { temp: c["temperature_2m"].as_f64()?, kmh: c["wind_speed_10m"].as_f64()?, from: c["wind_direction_10m"].as_f64()? })
        })
        .collect()
}

/// Each place's UTC offset (seconds), in its order.
pub fn parse_offsets(v: &Value) -> Vec<Option<i32>> {
    each(v).into_iter().map(|p| p["utc_offset_seconds"].as_i64().map(|s| s as i32)).collect()
}

/// The demo's wind and temperatures: trade winds, westerlies and polar easterlies with a wave
/// in them; warm at the equator, cold at the poles.
fn demo_reading(lat: f64, lon: f64) -> Reading {
    let (la, lo) = (lat.to_radians(), lon.to_radians());
    let east = -18.0 * (3.0 * la).cos() + 7.0 * (2.0 * lo + 3.0 * la).sin();
    let north = 9.0 * (3.0 * lo - la).sin() * la.cos();
    let temp = 34.0 * la.cos().powf(1.5) - 10.0 + 4.0 * (2.0 * lo + 3.0 * la).sin();
    Reading { temp, kmh: east.hypot(north), from: (-east).atan2(-north).to_degrees().rem_euclid(360.0) }
}

/// The wind (east, north) and the temperature at a point: the lattice's four corners round it,
/// weighed by nearness (those not read yet left out); the demo's field offline.
fn sample(s: &Store, demo: bool, lat: f64, lon: f64) -> Option<(f64, f64, f64)> {
    if demo {
        let r = demo_reading(lat, lon);
        let (east, north) = r.flow();
        return Some((east, north, r.temp));
    }
    if s.step <= 0.0 {
        return None;
    }
    let (fa, fb) = (lat / s.step, lon / s.step);
    let (a0, b0) = (fa.floor(), fb.floor());
    let (ta, tb) = (fa - a0, fb - b0);
    let mut sum = [0.0; 4];
    for (da, db) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
        let w = (if da == 0.0 { 1.0 - ta } else { ta }) * (if db == 0.0 { 1.0 - tb } else { tb });
        if let Some((r, _)) = s.readings.get(&key((a0 + da) * s.step, (b0 + db) * s.step)) {
            let (east, north) = r.flow();
            sum = [sum[0] + w * east, sum[1] + w * north, sum[2] + w * r.temp, sum[3] + w];
        }
    }
    (sum[3] > 1e-6).then(|| (sum[0] / sum[3], sum[1] / sum[3], sum[2] / sum[3]))
}

// ---------------------------------------------------------------------------- painting ----

/// How far from the middle the view reaches, in degrees: to its corners, short of the horizon.
fn reach_deg(v: &MapView) -> f64 {
    let horizon = (earth::R_KM / (earth::R_KM + v.alt_km.max(0.0))).acos().to_degrees();
    let corners = v.map.width().hypot(v.map.height()) as f64 / 2.0 / (v.px_per_km * 111.2).max(1e-9);
    corners.min(horizon).min(90.0)
}

/// The lattice over the view: its step (degrees) and the points on the map or a step beyond its
/// edge (each its key, where it stands and how much of it shows), at most `MAX_POINTS`.
fn lattice(v: &MapView, near_me: bool) -> (f64, Vec<((i32, i32), Pos2, f32)>) {
    let per_deg = v.px_per_km * 111.2;
    let mut i = STEPS.iter().position(|s| s * per_deg >= SPACING_PX).unwrap_or(STEPS.len() - 1);
    if near_me {
        i = i.max(STEPS.iter().position(|s| *s >= NEAR_ME_STEP).unwrap_or(0));
    }
    let reach = reach_deg(v);
    let (lat0, lon0) = v.centre;
    loop {
        let step = STEPS[i];
        let around = v.map.expand((step * per_deg).min(4_000.0) as f32);
        let mut points = Vec::new();
        let (south, north) = (((lat0 - reach - step).max(-80.0) / step).ceil() as i64, ((lat0 + reach + step).min(80.0) / step).floor() as i64);
        for a in south..=north {
            let lat = a as f64 * step;
            let span = ((reach + step) / lat.to_radians().cos().max(0.05)).min(180.0);
            let west = ((lon0 - span) / step).ceil() as i64;
            let east = ((lon0 + span) / step).floor().min((west as f64) + 360.0 / step - 1.0) as i64;
            for b in west..=east {
                let lon = b as f64 * step;
                if let Some((at, vis)) = (v.at)(lat, lon).filter(|(at, _)| around.contains(*at)) {
                    points.push((key(lat, lon), at, vis));
                }
            }
        }
        if points.len() <= MAX_POINTS || i + 1 == STEPS.len() {
            return (step, points);
        }
        i += 1;
    }
}

/// The splitmix dice: 0 … 1.
fn roll(dice: &mut u64) -> f64 {
    *dice = dice.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *dice;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
}

/// The streaks move on with the wind (a calm one slowly, a gale fast: on the screen as fast at
/// any height) and are born again in view when they die, leave it or ride no wind.
fn drift(s: &mut Store, v: &MapView, demo: bool, now: f64) {
    let dt = (now - s.moved).clamp(0.0, 0.1) as f32;
    s.moved = now;
    let want = ((v.map.area() / 3_000.0) as usize).clamp(80, 450);
    let mut streaks = std::mem::take(&mut s.particles);
    streaks.resize_with(want, Particle::default);
    let reach_km = reach_deg(v) * 111.2;
    let mut dice = s.dice ^ now.to_bits();
    for q in &mut streaks {
        let head = q.trail.last().copied().filter(|_| q.age < q.life);
        match head.and_then(|(lat, lon)| Some((lat, lon, sample(s, demo, lat, lon)?))) {
            Some((lat, lon, (east, north, _))) => {
                let kmh = east.hypot(north);
                let km = 10.0 * kmh.powf(0.6) / v.px_per_km.max(1e-9) * dt as f64;
                let (e, n) = if kmh > 1e-6 { (east / kmh, north / kmh) } else { (0.0, 0.0) };
                let next = ((lat + n * km / 111.2).clamp(-85.0, 85.0), earth::wrap_lon(lon + e * km / (111.2 * lat.to_radians().cos().max(0.05))));
                (q.kmh, q.age, q.since) = (kmh, q.age + dt, q.since + dt);
                if q.since >= 0.05 {
                    q.since = 0.0;
                    q.trail.push(next);
                    if q.trail.len() > 12 {
                        q.trail.remove(0);
                    }
                } else if let Some(last) = q.trail.last_mut() {
                    *last = next;
                }
                if !(v.at)(next.0, next.1).is_some_and(|(at, _)| v.map.expand(24.0).contains(at)) {
                    q.trail.clear();
                }
            }
            None => {
                *q = Particle::default();
                for _ in 0..4 {
                    let at = earth::destination(v.centre, roll(&mut dice) * 360.0, reach_km * roll(&mut dice).sqrt());
                    if (v.at)(at.0, at.1).is_some_and(|(p, _)| v.map.contains(p)) {
                        *q = Particle { trail: vec![at], life: 1.5 + 2.0 * roll(&mut dice) as f32, ..Particle::default() };
                        break;
                    }
                }
            }
        }
    }
    s.dice = dice;
    s.particles = streaks;
}

fn smooth(lo: f32, hi: f32, x: f32) -> f32 {
    earth::smoothstep(lo as f64, hi as f64, x as f64) as f32
}

/// Draws the wind, the temperatures and the world clocks of `st` (under the Earth's other
/// layers; `avoid`: the cards and keys, which no figure may cover). Their labels and glyphs go
/// back to the Earth to place.
pub fn paint(p: &Painter, st: &Earth, v: &MapView, now: f64, avoid: &[Rect]) -> Painted {
    let shown = &st.readings;
    let mut out = Painted::default();
    if !(shown.wind || shown.temps || shown.clocks) {
        return out;
    }
    let t = holo::theme();
    let mut s = store();
    if shown.wind || shown.temps {
        let (step, points) = lattice(v, st.near_me(st.cam.lat, st.cam.lon));
        (s.step, s.wanted) = (step, points.iter().map(|(k, ..)| *k).collect());
        if shown.wind {
            drift(&mut s, v, st.demo, now);
            let mut light = holo::Light::new(p);
            for q in &s.particles {
                let n = q.trail.len();
                let points: Vec<(Pos2, f32)> = q.trail.iter().filter_map(|&(lat, lon)| (v.at)(lat, lon)).collect();
                if n < 2 || points.len() != n {
                    continue;
                }
                // Faster is longer (it went further), brighter and whiter; dim light is the deep tone.
                let fast = smooth(4.0, 60.0, q.kmh as f32);
                let strength = (0.35 + 0.65 * fast) * smooth(0.0, 0.4, q.age) * (1.0 - smooth(q.life - 0.5, q.life, q.age)) * points[n - 1].1;
                let head = holo::mix(t.deep(), t.accent(), 0.35 + 0.65 * fast);
                let k = |i: usize| i as f32 / (n - 1) as f32;
                let colours: Vec<Color32> = (0..n).map(|i| holo::lit(holo::mix(t.deep(), head, k(i)), strength * k(i))).collect();
                let widths: Vec<f32> = (0..n).map(|i| 0.4 + (0.8 + 0.9 * fast) * k(i)).collect();
                light.tapered(&points.iter().map(|(at, _)| *at).collect::<Vec<_>>(), &colours, false, &widths);
            }
            light.paint(p);
            out.moving = true;
        }
        if shown.temps {
            // Warm towards the accent, cold towards the deep tone; never two figures touching.
            let mut placed: Vec<Rect> = Vec::new();
            for (k, at, vis) in points.iter().filter(|(_, at, _)| v.map.shrink(12.0).contains(*at)) {
                let (lat, lon) = unkey(*k);
                let reading = if st.demo { Some(demo_reading(lat, lon)) } else { s.readings.get(k).map(|(r, _)| *r) };
                let Some(r) = reading else { continue };
                let colour = holo::a(holo::mix(t.deep(), t.accent(), smooth(-10.0, 35.0, r.temp as f32)), *vis);
                let g = holo::galley(p, Face::Figure, &format!("{}°", deg(r.temp)), 13.0, colour);
                let rect = Align2::CENTER_CENTER.anchor_size(*at, g.size()).expand(2.0);
                if placed.iter().any(|o| o.expand(8.0).intersects(rect)) || avoid.iter().any(|o| o.intersects(rect)) {
                    continue;
                }
                p.rect_filled(rect, 0.0, holo::a(t.void(), 0.55 * vis));
                let ppp = holo::ppp(p);
                p.galley(pos2(holo::snap(rect.min.x + 2.0, ppp), holo::snap(rect.min.y + 2.0, ppp)), g, colour);
                placed.push(rect);
            }
            out.glyphs.extend(placed);
        }
    }
    if shown.clocks {
        let offsets: Vec<Option<i32>> = if st.demo { CITIES.iter().map(|c| Some(c.3 * 60)).collect() } else { s.offsets.as_ref().map(|(_, o)| o.clone()).unwrap_or_default() };
        let (utc, mine) = (Utc::now(), Local::now().date_naive());
        for (i, (name, lat, lon, _)) in CITIES.iter().enumerate() {
            let Some((at, vis)) = (v.at)(*lat, *lon).filter(|(at, _)| v.map.shrink(6.0).contains(*at)) else { continue };
            let dial = Rect::from_center_size(at, Vec2::splat(14.0));
            if avoid.iter().any(|r| r.intersects(dial)) {
                continue;
            }
            // The dial in ink, its hands (what is read) in the accent; no time is guessed.
            p.circle_stroke(at, 6.0, holo::stroke(1.0, holo::a(t.ink(), 0.8 * vis)));
            let local = offsets.get(i).copied().flatten().map(|o| (utc + chrono::Duration::seconds(o.into())).naive_utc());
            let text = match local {
                Some(time) => {
                    let minutes = (time.and_utc().timestamp().rem_euclid(43_200) / 60) as f32;
                    for (turn, len) in [(minutes / 720.0, 3.4), (minutes % 60.0 / 60.0, 5.0)] {
                        let a = turn * TAU;
                        p.line_segment([at, at + vec2(a.sin(), -a.cos()) * len], holo::stroke(1.3, holo::a(t.accent(), vis)));
                    }
                    let day = if time.date() == mine { String::new() } else { format!(" {}", time.format("%a").to_string().to_uppercase()) };
                    format!("{} {}{day}", name.to_uppercase(), time.format("%H:%M"))
                }
                None => name.to_uppercase(),
            };
            out.glyphs.push(dial);
            out.labels.push(LiveLabel { at, gap: 10.0, text, colour: holo::a(t.ink(), vis), rank: 1.5 });
        }
    }
    out
}

/// Where the forecast's card stands, beside its place while that is the one marked ("what's the
/// weather there tomorrow?"): the place on the map and the card. `take`: whether a spot is free
/// (and takes it). Taken before the readings, so the figures keep clear of it.
pub fn card_spot(st: &Earth, map: Rect, at: &dyn Fn(f64, f64) -> Option<(Pos2, f32)>, take: &mut dyn FnMut(Rect) -> bool) -> Option<(Pos2, Rect)> {
    let f = st.readings.forecast.as_ref()?;
    let marked = st.marker.as_ref().map(|m| (m.lat, m.lon)).or(st.measured.as_ref().map(|m| m.to));
    if marked != Some((f.lat, f.lon)) {
        return None;
    }
    let (place, _) = at(f.lat, f.lon).filter(|(q, _)| map.contains(*q))?;
    let size = vec2(250.0, CARD_PAD * 2.0 + 16.0 + CARD_ROW * f.days.len() as f32);
    let spots = [pos2(place.x + 22.0, place.y - size.y / 2.0), pos2(place.x - 22.0 - size.x, place.y - size.y / 2.0), pos2(place.x - size.x / 2.0, place.y + 22.0), pos2(place.x - size.x / 2.0, place.y - 22.0 - size.y)];
    spots.into_iter().map(|q| Rect::from_min_size(q, size)).find(|r| take(*r)).map(|r| (place, r))
}

const CARD_PAD: f32 = 10.0;
const CARD_ROW: f32 = 20.0;

/// The forecast's card at its spot (`card_spot`): its name, then a row a day: the day, the high
/// and the low, the sky and the rain.
pub fn paint_card(p: &Painter, st: &Earth, (place, r): (Pos2, Rect)) {
    let Some(f) = &st.readings.forecast else { return };
    let t = holo::theme();
    let (pad, row, size) = (CARD_PAD, CARD_ROW, r.size());
    holo::leader(p, place, r.clamp(place), holo::a(t.ink(), 0.55));
    crate::holo_frame::card(p, r, 0.35, 1.0);
    let title = holo::galley_within(p, Face::Label, &format!("Forecast \u{b7} {}", f.place), 8.0, t.muted(), size.x - 2.0 * pad);
    p.galley(r.min + vec2(pad, pad), title, t.muted());
    for (i, d) in f.days.iter().enumerate() {
        let y = r.top() + pad + 16.0 + row * i as f32 + row / 2.0;
        let x = |dx: f32| pos2(r.left() + dx, y);
        holo::text(p, x(pad), Align2::LEFT_CENTER, Face::Label, &d.date.format("%a %-d").to_string(), 8.0, t.ink());
        holo::text(p, x(98.0), Align2::RIGHT_CENTER, Face::Figure, &format!("{}°", deg(d.max)), 15.0, t.ink());
        holo::text(p, x(102.0), Align2::LEFT_CENTER, Face::Mono, &format!("{}°", deg(d.min)), 11.0, t.muted());
        holo::text(p, x(136.0), Align2::LEFT_CENTER, Face::Label, sky_word(d.code), 8.0, t.muted());
        if let Some(rain) = d.rain {
            holo::text(p, x(size.x - pad), Align2::RIGHT_CENTER, Face::Mono, &format!("{}%", deg(rain)), 11.0, if rain >= 50.0 { t.accent() } else { t.muted() });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn runtime() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread().enable_all().build().expect("a runtime")
    }

    #[test]
    fn the_orders_parse_and_hide_their_own_layers_only() {
        let order = |v: Value| parse_action(v["action"].as_str().unwrap_or_default(), &v);
        assert_eq!(order(json!({"action": "show_wind"})), Some(Ok(Order::Show(Layer::Wind))));
        assert_eq!(order(json!({"action": "show_world_clocks"})), Some(Ok(Order::Show(Layer::Clocks))));
        assert_eq!(order(json!({"action": "hide_layer", "layer": "Temperaturen"})), Some(Ok(Order::Hide(Layer::Temps))));
        assert_eq!(order(json!({"action": "hide_layer", "layer": "satellites"})), None, "the live layers' own");
        assert_eq!(order(json!({"action": "show_forecast", "place": "Rome", "day": "tomorrow"})), Some(Ok(Order::Forecast { place: "Rome".into(), day: Some("tomorrow".into()) })));
        assert_eq!(order(json!({"action": "show_forecast"})), Some(Ok(Order::Forecast { place: "here".into(), day: None })));
        assert_eq!(order(json!({"action": "show_pin", "lat": 48.86, "lon": "2.29", "name": "Beach"})), Some(Ok(Order::Pin { lat: 48.86, lon: 2.29, name: "Beach".into() })));
        assert!(matches!(order(json!({"action": "show_pin", "lat": 95.0, "lon": 2.0})), Some(Err(_))));
        assert_eq!(order(json!({"action": "show_quakes"})), None);
        // Through the Earth's own parser.
        assert_eq!(earth::parse_action(&json!({"view": "earth", "action": "hide_layer", "layer": "wind"})), Ok(earth::Action::Readings(Order::Hide(Layer::Wind))));
        let shown = Shown { clocks: true, ..Shown::default() };
        assert_eq!((shown.shown("world clocks"), shown.shown("wind"), shown.shown("flights")), (Some(true), Some(false), None));
    }

    /// Open-Meteo's answers: several places as a list (in the order asked), one as an object;
    /// the daily forecast; the lattice's key.
    #[test]
    fn open_meteo_answers_parse() {
        let many = json!([
            {"latitude": 50.0, "longitude": 10.0, "utc_offset_seconds": 3600, "current": {"temperature_2m": 4.2, "wind_speed_10m": 18.0, "wind_direction_10m": 270.0}},
            {"latitude": 50.0, "longitude": 12.5, "utc_offset_seconds": 7200, "current": {"temperature_2m": 3.1}}
        ]);
        let read = parse_current(&many);
        assert_eq!(read[0], Some(Reading { temp: 4.2, kmh: 18.0, from: 270.0 }));
        assert_eq!(read[1], None, "no wind, no reading");
        assert_eq!(parse_offsets(&many), [Some(3600), Some(7200)]);
        assert_eq!(parse_offsets(&json!({"utc_offset_seconds": 32400})), [Some(32400)]);
        // A westerly blows east.
        let (east, north) = read[0].unwrap().flow();
        assert!((east - 18.0).abs() < 1e-9 && north.abs() < 1e-9, "{east} {north}");
        let daily = json!({"daily": {"time": ["2026-12-04", "2026-12-05"], "weather_code": [61, 2], "temperature_2m_max": [12.4, 9.0], "temperature_2m_min": [5.1, 1.0], "precipitation_probability_max": [80, null]}});
        let days = parse_forecast(&daily).unwrap();
        assert_eq!(days[0], Day { date: NaiveDate::from_ymd_opt(2026, 12, 4).unwrap(), code: Some(61), max: 12.4, min: 5.1, rain: Some(80.0) });
        assert_eq!(days[1].rain, None);
        assert_eq!(parse_forecast(&json!({"error": true})), None);
        assert_eq!((key(47.5, 180.0), key(-0.5, -7.5)), ((4750, -18000), (-50, -750)));
        assert!(current_url(&[(4750, 750), (5000, 1000)]).contains("latitude=47.50,50.00&longitude=7.50,10.00&current=temperature_2m,wind_speed_10m,wind_direction_10m"));
        assert!(forecast_url(48.8566, 2.3522).contains("latitude=48.9&longitude=2.4&daily="), "a tenth of a degree");
    }

    /// The days said: one day whole, a weekend day by day, a week by its highs, the past and
    /// beyond the fortnight said as such.
    #[test]
    fn the_forecast_is_said_for_the_days_asked() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 3).unwrap(); // a Thursday
        let days = demo_forecast(today);
        let said = |day: Option<&str>| forecast_said(&days, &asked_days(day, today), "Rome", today);
        assert_eq!(said(Some("tomorrow")), "Tomorrow in Rome it'll be 20 degrees and light rain, falling to 12 at night, with a 70 percent chance of rain, Sir.");
        assert_eq!(said(Some("tomorrow morning")), said(Some("morgen früh")));
        assert_eq!(said(Some("this weekend")), "This weekend in Rome, Sir: Saturday 21 degrees and overcast, with a 40 percent chance of rain; Sunday 19 degrees and clear sky.");
        assert!(said(Some("am Wochenende")).starts_with("This weekend in Rome, Sir: Saturday"));
        let sunday = today + Days::days(3); // (only today is left of it)
        assert!(forecast_said(&demo_forecast(sunday), &asked_days(Some("this weekend"), sunday), "Rome", sunday).starts_with("Today in Rome it'll be 17 degrees"));
        assert!(said(None).starts_with("The next three days in Rome, Sir: Today 17 degrees and partly cloudy; Tomorrow"), "{}", said(None));
        assert!(said(Some("next week")).starts_with("Next week in Rome, Sir: highs from "), "{}", said(Some("next week")));
        assert!(said(Some("next week")).contains("with rain likely on"));
        assert_eq!(said(Some("yesterday")), "The forecast only looks ahead, Sir.");
        assert_eq!(forecast_said(&days, &asked_days(Some("2027-01-20"), today), "Rome", today), "I can only see 14 days ahead, Sir.");
    }

    /// The demo's field turns as the planet's winds do (easterlies at the equator, westerlies in
    /// the middle latitudes), the lattice reads between its points, and only the lattice's own
    /// points (half a degree at the finest) ever go into a request.
    #[test]
    fn the_wind_is_read_between_the_lattice_points() {
        let (east, ..) = sample(&Store::default(), true, 0.0, -30.0).unwrap();
        assert!(east < 0.0, "trade winds blow west: {east}");
        let (east, ..) = sample(&Store::default(), true, 48.0, 5.0).unwrap();
        assert!(east > 0.0, "westerlies blow east: {east}");
        let mut s = Store { step: 10.0, ..Store::default() };
        assert_eq!(sample(&s, false, 45.0, 5.0), None, "nothing read yet");
        let now = Instant::now();
        s.readings.insert(key(40.0, 0.0), (Reading { temp: 10.0, kmh: 20.0, from: 270.0 }, now));
        s.readings.insert(key(50.0, 0.0), (Reading { temp: 0.0, kmh: 20.0, from: 270.0 }, now));
        let (east, north, temp) = sample(&s, false, 45.0, 0.0).unwrap();
        assert!((east - 20.0).abs() < 1e-9 && north.abs() < 1e-9 && (temp - 5.0).abs() < 1e-9, "{east} {north} {temp}");
        // Missing corners are left out, not read as calm.
        let (_, _, temp) = sample(&s, false, 41.0, 5.0).unwrap();
        assert!((temp - 9.0).abs() < 1e-9, "{temp}");
        for step in STEPS {
            assert!((360.0 / step).fract() == 0.0 && step >= 0.5, "{step}");
        }
    }

    /// "What's the weather there tomorrow?" on the demo's Earth: Tokyo shown, then its forecast
    /// said and its card kept; "Rome" flies there first; with no place on the map he asks which.
    #[test]
    fn a_forecast_there_is_said_and_carded() {
        let _one = earth::test_lock();
        let rt = runtime();
        earth::close();
        rt.block_on(earth::run(&json!({"view": "earth", "action": "show"}))).unwrap();
        earth::state().marker = None; // (the demo's New York)
        let out = rt.block_on(earth::run(&json!({"view": "earth", "action": "show_forecast", "place": "here", "day": "tomorrow"}))).unwrap();
        assert!(out.ends_with("Spoken: Which place, Sir?"), "{out}");
        rt.block_on(earth::run(&json!({"view": "earth", "action": "show_place", "place": "Tokyo"}))).unwrap();
        let out = rt.block_on(earth::run(&json!({"view": "earth", "action": "show_forecast", "place": "here", "day": "tomorrow"}))).unwrap();
        // (By night the day that comes: "Today in Tokyo …".)
        let tomorrow = crate::pim::parse_day("tomorrow", Local::now().date_naive()).unwrap();
        assert!(out.contains(if tomorrow == Local::now().date_naive() { "\nSpoken: Today in Tokyo it'll be " } else { "\nSpoken: Tomorrow in Tokyo it'll be " }), "{out}");
        {
            let st = earth::state();
            let card = st.readings.forecast.as_ref().expect("the card");
            assert_eq!((card.place.as_str(), card.days.len(), card.days[0].date), ("Tokyo", 3, tomorrow));
        }
        let out = rt.block_on(earth::run(&json!({"view": "earth", "action": "show_forecast", "place": "Rome", "day": "the next few days"}))).unwrap();
        assert!(out.contains("\nSpoken: The next three days in Rome, Sir: "), "{out}");
        assert_eq!(earth::state().marker.as_ref().map(|m| m.name.clone()).as_deref(), Some("Rome"));
        // The layers on and off, by their names.
        rt.block_on(earth::run(&json!({"view": "earth", "action": "show_wind"}))).unwrap();
        assert_eq!(earth::layer_shown("wind"), Some(true));
        let out = rt.block_on(earth::run(&json!({"view": "earth", "action": "hide_layer", "layer": "wind"}))).unwrap();
        assert!(out.ends_with("Spoken: The wind is off, Sir."), "{out}");
        rt.block_on(earth::run(&json!({"view": "earth", "action": "show_temperatures"}))).unwrap();
        rt.block_on(earth::run(&json!({"view": "earth", "action": "hide_layers"}))).unwrap();
        assert_eq!(earth::layer_shown("temperatures"), Some(false));
        earth::close();
    }

    /// Where the sentences go (`phrasings::route`, as the brain routes them before its model):
    /// the new orders, in English, in German and misheard; the sentences near them where they
    /// went before this (read on 2026-12-03 with a probe before the routes were added: "show the
    /// wind" went to the model, with the Earth up to a place called Wind).
    #[test]
    fn the_new_orders_take_their_road() {
        let _one = earth::test_lock();
        let rt = runtime();
        let road = |text: &str| crate::phrasings::route(text).map(|(tool, a)| format!("{tool} {} {}", a["view"].as_str().unwrap_or_default(), a["action"].as_str().unwrap_or_default()));
        let earth_does = |action: &str| Some(format!("open_jai_view earth {action}"));
        earth::close();
        // The Earth closed: "show the wind" opens it for the wind; the PC's temperatures and a
        // day's weather in a named place stay theirs.
        for (text, want) in [
            ("Show the wind", earth_does("show_wind")),
            ("Zeig mir den Wind", earth_does("show_wind")),
            ("Show the temperatures", earth_does("show_temperatures")),
            ("Zeig mir die Temperaturen", earth_does("show_temperatures")),
            ("Show the world clocks", earth_does("show_world_clocks")),
            ("Zeig die Weltuhren", earth_does("show_world_clocks")),
            ("Show me the temperatures", Some("thermal_advisor  status".into())),
            ("Show me the temperature", Some("get_system_status  ".into())),
            ("Wie wird das Wetter morgen in Tokio?", Some("get_precise_location_weather  ".into())),
            ("What's the weather like this weekend in Rome?", Some("get_precise_location_weather  ".into())),
            ("What's the weather tomorrow?", Some("get_precise_location_weather  ".into())),
        ] {
            assert_eq!(road(text), want, "{text}");
        }
        rt.block_on(earth::run(&json!({"view": "earth", "action": "show"}))).unwrap();
        for (text, want) in [
            ("Hide the wind", "hide_layer"),
            ("Turn off the temperatures", "hide_layer"),
            ("Blende die Weltuhren aus", "hide_layer"),
            ("show the clocks", "show_world_clocks"),
            ("Show me the temperatures", "show_temperatures"),
            ("Zeig mir den Wind", "show_wind"),
        ] {
            assert_eq!(road(text), earth_does(want), "{text}");
        }
        for (text, place, day) in [
            ("What's the weather there tomorrow?", "here", Some("tomorrow")),
            ("What's the weather like this weekend in Rome?", "Rome", Some("this weekend")),
            ("Wie wird das Wetter morgen in Tokio?", "Tokio", Some("tomorrow")),
            ("What's the whether there tomorrow?", "here", Some("tomorrow")),
            ("What's the forecast for Tokyo?", "Tokyo", None),
            ("Wie wird das Wetter am Wochenende dort?", "here", Some("wochenende")),
        ] {
            let got = crate::phrasings::route(text).unwrap_or_else(|| panic!("{text}: the model's"));
            assert_eq!((got.1["action"].as_str(), got.1["place"].as_str(), got.1["day"].as_str()), (Some("show_forecast"), Some(place), day), "{text}");
        }
        // No place, today, rain or the PC: where they went before.
        for (text, want) in [
            ("What's the weather tomorrow?", Some("get_precise_location_weather  ".to_string())),
            ("What's the weather today in Rome?", Some("open_jai_view live weather_on".to_string())),
            ("Will it rain in Rome on Saturday?", Some("open_jai_view live weather_on".into())),
            ("What's the weather there?", earth_does("show_weather")),
            ("What's the temperature?", Some("get_system_status  ".into())),
        ] {
            assert_eq!(road(text), want, "{text}");
        }
        assert_ne!(road("Show me my temperatures"), earth_does("show_temperatures"), "the PC's");
        earth::close();
        // "Where was this photo taken?" (with no photo up he says so), however it is asked.
        for text in ["Where was this photo taken?", "Wo wurde dieses Foto aufgenommen?", "Show me where this photo was taken", "Zeig mir, wo dieses Foto aufgenommen wurde", "Where is this picture from?"] {
            let got = crate::phrasings::route(text).unwrap_or_else(|| panic!("{text}: the model's"));
            assert_eq!((got.0.as_str(), got.1["action"].as_str()), ("show_image", Some("where_taken")), "{text}");
        }
    }
}
