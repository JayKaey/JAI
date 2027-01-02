//! Location awareness: where Sir is, what the weather is doing exactly there, and what is around.
//!
//! * Position, best first: the live GPS fix his phone streams from the mobile satellite
//!   (`navigator.geolocation.watchPosition`, fresh for 15 minutes), the saved home coordinates,
//!   then IP geolocation (ip-api.com) — so a location question always has an answer.
//! * Hyper-local weather from Open-Meteo (no API key) for those exact coordinates: current
//!   conditions plus an hourly forecast (rain probability, precipitation, wind and gusts).
//! * Reverse geocoding (Nominatim), nearby places (Overpass API) and distance / driving time to a
//!   destination (Nominatim + the OSRM router).
//! * The home geofence: when the phone moves from more than 500 m away to within 150 m of home,
//!   the arrival protocol runs on the PC (wake the HUD, a playlist, a greeting).

use crate::config::LocationSettings;
use crate::context_graph::{ContextGraph, GeoFix};
use crate::stark::StarkEvent;
use crate::tools::{str_arg, ToolContext};
use chrono::{Datelike, Duration as ChronoDuration, Local, NaiveDate, NaiveDateTime, Timelike};
use crate::pattern::Regex;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, RwLock};
use std::time::{Duration, Instant};
use tokio::sync::broadcast;
use tracing::info;

/// A phone fix older than this no longer counts as "where Sir is".
const PHONE_FIX_TTL: Duration = Duration::from_secs(15 * 60);
const IP_CACHE_TTL: Duration = Duration::from_secs(30 * 60);
const USER_AGENT: &str = concat!("JAI-desktop/", env!("CARGO_PKG_VERSION"), " (personal assistant; local use)");

/// One sample from the phone's browser.
#[derive(Debug, Clone, Copy, PartialEq, serde::Deserialize)]
pub struct PhoneSample {
    pub latitude: f64,
    pub longitude: f64,
    #[serde(default)]
    pub accuracy: Option<f64>,
    #[serde(default)]
    pub altitude: Option<f64>,
    /// Metres per second, as the Geolocation API reports it.
    #[serde(default)]
    pub speed: Option<f64>,
    #[serde(default)]
    pub heading: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fence {
    Unknown,
    Home,
    Away,
}

/// Where Sir lives, as JAI worked it out.
#[derive(Debug, Clone, PartialEq)]
pub struct Home {
    pub lat: f64,
    pub lon: f64,
    pub accuracy_m: f64,
    /// The town ("Berlin"), not a district or village of it.
    pub town: Option<String>,
    /// "home (no phone GPS)", "Windows location", "IP geolocation" …
    pub source: &'static str,
    /// Sir set or said it himself: never asked about.
    pub confirmed: bool,
}

static KNOWN_HOME: RwLock<Option<Home>> = RwLock::new(None);

/// The home last worked out (the desk clock's sunrise and sunset).
pub fn known_home() -> Option<Home> {
    KNOWN_HOME.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The town a Nominatim address lies in, without its region ("Musterstadt/Schwarzwald" →
/// "Musterstadt"): a district or village of it only where no town is named. (2026-11-16: the
/// briefing named the district wttr.in found nearest, not Sir's town.)
fn town_of(address: &Value) -> Option<String> {
    ["city", "town", "village", "municipality"]
        .iter()
        .find_map(|k| address[*k].as_str())
        .map(|t| t.split('/').next().unwrap_or(t).trim().to_string())
        .filter(|t| !t.is_empty())
}

struct Inner {
    phone: RwLock<Option<GeoFix>>,
    /// Where each other account's phone is (Sir, 2026-11-20: a friend across the country asking
    /// "where am I" gets his own answer).
    others: RwLock<HashMap<String, GeoFix>>,
    ip: Mutex<Option<(GeoFix, Instant)>>,
    addresses: Mutex<HashMap<(i64, i64), String>>,
    towns: Mutex<HashMap<(i64, i64), String>>,
    fence: Mutex<Fence>,
    http: reqwest::Client,
}

#[derive(Clone)]
pub struct LocationEngine {
    inner: Arc<Inner>,
}

impl Default for LocationEngine {
    fn default() -> Self {
        Self::new()
    }
}

/// Great-circle distance in metres.
pub fn haversine_m(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let r = 6_371_000.0;
    let (p1, p2) = (lat1.to_radians(), lat2.to_radians());
    let dp = (lat2 - lat1).to_radians();
    let dl = (lon2 - lon1).to_radians();
    let a = (dp / 2.0).sin().powi(2) + p1.cos() * p2.cos() * (dl / 2.0).sin().powi(2);
    2.0 * r * a.sqrt().asin()
}

pub(crate) fn bearing(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> &'static str {
    let (p1, p2) = (lat1.to_radians(), lat2.to_radians());
    let dl = (lon2 - lon1).to_radians();
    let y = dl.sin() * p2.cos();
    let x = p1.cos() * p2.sin() - p1.sin() * p2.cos() * dl.cos();
    let deg = (y.atan2(x).to_degrees() + 360.0) % 360.0;
    ["north", "north-east", "east", "south-east", "south", "south-west", "west", "north-west"][((deg + 22.5) / 45.0) as usize % 8]
}

pub fn spoken_distance(m: f64) -> String {
    if m < 950.0 {
        format!("{} m", ((m / 10.0).round() * 10.0) as i64)
    } else {
        format!("{:.1} km", m / 1000.0)
    }
}

/// WMO weather interpretation codes (Open-Meteo `weather_code`).
pub fn weather_code_text(code: i64) -> &'static str {
    match code {
        0 => "clear sky",
        1 => "mainly clear",
        2 => "partly cloudy",
        3 => "overcast",
        45 | 48 => "fog",
        51 | 53 | 55 => "drizzle",
        56 | 57 => "freezing drizzle",
        61 => "light rain",
        63 => "rain",
        65 => "heavy rain",
        66 | 67 => "freezing rain",
        71 | 73 | 75 | 77 => "snow",
        80 => "light showers",
        81 => "showers",
        82 => "violent showers",
        85 | 86 => "snow showers",
        95 => "thunderstorms",
        96 | 99 => "thunderstorms with hail",
        _ => "unsettled weather",
    }
}

#[derive(Debug, Clone, Default)]
pub struct CurrentWeather {
    pub temperature: f64,
    pub apparent: f64,
    pub precipitation: f64,
    pub rain: f64,
    pub code: i64,
    pub wind_kmh: f64,
    pub gusts_kmh: f64,
    /// The sun is down.
    pub dark: bool,
    pub humidity: f64,
    /// The time there.
    pub time: NaiveDateTime,
    /// "in Berlin": where it is not Sir's own place.
    pub place: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct HourWeather {
    pub time: NaiveDateTime,
    pub temperature: f64,
    pub precip_probability: f64,
    pub precipitation: f64,
    pub wind_kmh: f64,
    pub gusts_kmh: f64,
    pub code: i64,
    /// How strong the sun burns: the UV index.
    pub uv: f64,
}

/// What `get_precise_location_weather` and the commute advisor work from.
#[derive(Debug, Clone)]
pub struct WeatherReport {
    pub fix: GeoFix,
    pub current: CurrentWeather,
    /// The whole report for the LLM.
    pub text: String,
    /// One or two sentences (briefings, teleports, the satellite).
    pub short: String,
}

impl LocationEngine {
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .timeout(Duration::from_secs(15))
            .connect_timeout(Duration::from_secs(6))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            inner: Arc::new(Inner { phone: RwLock::new(None), others: RwLock::new(HashMap::new()), ip: Mutex::new(None), addresses: Mutex::new(HashMap::new()), towns: Mutex::new(HashMap::new()), fence: Mutex::new(Fence::Unknown), http }),
        }
    }

    pub fn http(&self) -> &reqwest::Client {
        &self.inner.http
    }

    /// The phone's latest fix (while fresh).
    pub fn phone_fix(&self) -> Option<GeoFix> {
        self.inner.phone.read().unwrap_or_else(|e| e.into_inner()).clone().filter(|f| f.at.elapsed() < PHONE_FIX_TTL)
    }

    /// Where another account's phone is (while fresh).
    pub fn guest_fix(&self, name: &str) -> Option<GeoFix> {
        self.inner.others.read().unwrap_or_else(|e| e.into_inner()).get(&name.to_lowercase()).cloned().filter(|f| f.at.elapsed() < PHONE_FIX_TTL)
    }

    /// A GPS sample from another account's phone: kept for that account alone (Sir's working
    /// memory and his home geofence never see it).
    pub fn update_guest(&self, name: &str, s: PhoneSample) {
        let Some(fix) = self.fix_of(&s) else { return };
        let key = name.to_lowercase();
        self.inner.others.write().unwrap_or_else(|e| e.into_inner()).insert(key.clone(), fix.clone());
        if fix.address.is_none() {
            let me = self.clone();
            tokio::spawn(async move {
                if let Some(a) = me.reverse_geocode(fix.lat, fix.lon).await {
                    if let Some(f) = me.inner.others.write().unwrap_or_else(|e| e.into_inner()).get_mut(&key) {
                        f.address = Some(a);
                    }
                }
            });
        }
    }

    fn fix_of(&self, s: &PhoneSample) -> Option<GeoFix> {
        if !(-90.0..=90.0).contains(&s.latitude) || !(-180.0..=180.0).contains(&s.longitude) {
            return None;
        }
        Some(GeoFix {
            lat: s.latitude,
            lon: s.longitude,
            accuracy_m: s.accuracy.unwrap_or(50.0),
            speed_kmh: s.speed.filter(|v| v.is_finite() && *v >= 0.0).map(|v| v * 3.6),
            altitude_m: s.altitude.filter(|v| v.is_finite()),
            heading: s.heading.filter(|v| v.is_finite()),
            address: self.cached_address(s.latitude, s.longitude),
            source: "phone GPS".into(),
            at: Instant::now(),
        })
    }

    /// A GPS sample from the satellite: updates the working memory and the home geofence.
    pub fn update_from_phone(&self, s: PhoneSample, cfg: &LocationSettings, graph: &ContextGraph, events: &broadcast::Sender<StarkEvent>) {
        let Some(fix) = self.fix_of(&s) else { return };
        let first = self.inner.phone.read().unwrap_or_else(|e| e.into_inner()).is_none();
        *self.inner.phone.write().unwrap_or_else(|e| e.into_inner()) = Some(fix.clone());
        graph.set_location(fix.clone());
        if first {
            info!("[GPS] Phone GPS lock: {:.5}, {:.5} ±{:.0} m", fix.lat, fix.lon, fix.accuracy_m);
            let _ = events.send(StarkEvent::Pulse { path: vec!["hivemind".into(), "gps".into(), "context".into()], alert: false });
        }
        // Resolve the street in the background (cached per ~100 m cell).
        if fix.address.is_none() {
            let (me, lat, lon) = (self.clone(), fix.lat, fix.lon);
            let graph = graph.clone();
            tokio::spawn(async move {
                if let Some(a) = me.reverse_geocode(lat, lon).await {
                    let updated = me.inner.phone.write().unwrap_or_else(|e| e.into_inner()).as_mut().map(|f| {
                        f.address = Some(a.clone());
                        f.clone()
                    });
                    if let Some(f) = updated {
                        graph.set_location(f);
                    }
                }
            });
        }
        // The home geofence (hysteresis: leave beyond `geofence_leave_m`, arrive within `geofence_arrive_m`).
        if let (Some(hl), Some(ho), true) = (cfg.home_lat, cfg.home_lon, cfg.geofence_enabled) {
            let d = haversine_m(fix.lat, fix.lon, hl, ho);
            let mut fence = self.inner.fence.lock().unwrap_or_else(|e| e.into_inner());
            let next = match *fence {
                Fence::Away if d < cfg.geofence_arrive_m => {
                    info!("[GEOFENCE] Arrived home ({d:.0} m)");
                    let _ = events.send(StarkEvent::Arrived { distance_m: d });
                    Fence::Home
                }
                Fence::Unknown if d < cfg.geofence_arrive_m => Fence::Home,
                _ if d > cfg.geofence_leave_m => Fence::Away,
                same => same,
            };
            if next != *fence && next == Fence::Away {
                info!("[GEOFENCE] Left home ({d:.0} m away)");
            }
            *fence = next;
        }
    }

    fn cached_address(&self, lat: f64, lon: f64) -> Option<String> {
        let key = ((lat * 1000.0).round() as i64, (lon * 1000.0).round() as i64);
        self.inner.addresses.lock().unwrap_or_else(|e| e.into_inner()).get(&key).cloned()
    }

    /// "Schillerstraße 12, Musterstadt" for a coordinate (Nominatim, cached).
    pub async fn reverse_geocode(&self, lat: f64, lon: f64) -> Option<String> {
        if let Some(a) = self.cached_address(lat, lon) {
            return Some(a);
        }
        let url = format!("https://nominatim.openstreetmap.org/reverse?format=jsonv2&lat={lat:.6}&lon={lon:.6}&zoom=18&addressdetails=1");
        let v: Value = self.inner.http.get(url).send().await.ok()?.json().await.ok()?;
        let a = &v["address"];
        let road = a["road"].as_str().or(a["pedestrian"].as_str()).or(a["footway"].as_str()).unwrap_or("");
        let number = a["house_number"].as_str().unwrap_or("");
        let town = town_of(a).or_else(|| a["suburb"].as_str().map(str::to_string)).unwrap_or_default();
        let street = format!("{road} {number}").trim().to_string();
        let text = match (street.is_empty(), town.is_empty()) {
            (false, false) => format!("{street}, {town}"),
            (false, true) => street,
            (true, false) => town.to_string(),
            _ => v["display_name"].as_str()?.split(',').take(3).collect::<Vec<_>>().join(","),
        };
        let key = ((lat * 1000.0).round() as i64, (lon * 1000.0).round() as i64);
        self.inner.addresses.lock().unwrap_or_else(|e| e.into_inner()).insert(key, text.clone());
        Some(text)
    }

    /// The town a coordinate lies in ("Musterstadt"), never a district of it (Nominatim at
    /// town level, cached to the kilometre).
    pub async fn town(&self, lat: f64, lon: f64) -> Option<String> {
        let key = ((lat * 100.0).round() as i64, (lon * 100.0).round() as i64);
        if let Some(t) = self.inner.towns.lock().unwrap_or_else(|e| e.into_inner()).get(&key).cloned() {
            return Some(t);
        }
        let url = format!("https://nominatim.openstreetmap.org/reverse?format=jsonv2&lat={lat:.5}&lon={lon:.5}&zoom=10&addressdetails=1");
        let v: Value = self.inner.http.get(url).send().await.ok()?.json().await.ok()?;
        let town = town_of(&v["address"])?;
        self.inner.towns.lock().unwrap_or_else(|e| e.into_inner()).insert(key, town.clone());
        Some(town)
    }

    /// Where Sir lives: the home in the settings, the town he told me ("I live in …"), else
    /// where this PC stands — the Windows location service, then the connection's address
    /// (a desktop PC stands at home) — named by its town.
    pub async fn home(&self, tools: &ToolContext) -> Result<Home, String> {
        let cfg = tools.config.read(|c| c.location.clone());
        let label = |l: &str| l.split(',').next().map(str::trim).filter(|t| !t.is_empty() && *t != "home").map(str::to_string);
        // (`named`: his own word for it; `known`: what the source called it, when no town is found.)
        let (lat, lon, accuracy_m, named, known, source, confirmed) = if let (Some(lat), Some(lon)) = (cfg.home_lat, cfg.home_lon) {
            (lat, lon, 30.0, None, label(&cfg.home_label), "home (no phone GPS)", true)
        } else if let Some(place) = crate::websearch::home_location().filter(|p| !p.trim().is_empty()) {
            let (lat, lon, _) = self.geocode(&place, None).await?;
            (lat, lon, 3000.0, label(&place), None, "the town you told me", true)
        } else if let Some(fix) = crate::earth_locate::device_fix().await {
            (fix.lat, fix.lon, fix.accuracy_m, None, None, "Windows location", false)
        } else if cfg.ip_fallback {
            let fix = self.ip_location().await?;
            tools.stark.graph.set_location(fix.clone());
            (fix.lat, fix.lon, fix.accuracy_m, None, fix.address.as_deref().and_then(label), "IP geolocation", false)
        } else {
            return Err("I don't know where you are, Sir. I have neither your phone's position nor your home address.".into());
        };
        let town = match named {
            Some(t) => Some(t),
            None => self.town(lat, lon).await.or(known),
        };
        let home = Home { lat, lon, accuracy_m, town, source, confirmed };
        *KNOWN_HOME.write().unwrap_or_else(|e| e.into_inner()) = Some(home.clone());
        Ok(home)
    }

    /// A place name or address → coordinates (biased towards Sir's position).
    pub async fn geocode(&self, query: &str, near: Option<(f64, f64)>) -> Result<(f64, f64, String), String> {
        let mut url = reqwest::Url::parse("https://nominatim.openstreetmap.org/search").map_err(|e| e.to_string())?;
        {
            let mut q = url.query_pairs_mut();
            // English names (he speaks English), and Sir's words without their article.
            q.append_pair("format", "jsonv2").append_pair("limit", "1").append_pair("accept-language", "en").append_pair("q", without_article(query));
            if let Some((lat, lon)) = near {
                q.append_pair("viewbox", &format!("{},{},{},{}", lon - 0.6, lat + 0.4, lon + 0.6, lat - 0.4));
            }
        }
        let v: Value = self.inner.http.get(url).send().await.map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
        let hit = v.as_array().and_then(|a| a.first()).ok_or_else(|| format!("I couldn't find '{query}' on the map."))?;
        let lat: f64 = hit["lat"].as_str().and_then(|s| s.parse().ok()).ok_or("Nominatim returned no latitude")?;
        let lon: f64 = hit["lon"].as_str().and_then(|s| s.parse().ok()).ok_or("Nominatim returned no longitude")?;
        let name = hit["display_name"].as_str().unwrap_or(query).split(',').take(3).collect::<Vec<_>>().join(",");
        Ok((lat, lon, name))
    }

    /// The PC's approximate position from its public IP (cached for 30 minutes).
    pub async fn ip_location(&self) -> Result<GeoFix, String> {
        if let Some((fix, at)) = self.inner.ip.lock().unwrap_or_else(|e| e.into_inner()).clone() {
            if at.elapsed() < IP_CACHE_TTL {
                return Ok(fix);
            }
        }
        let v: Value = self
            .inner
            .http
            .get("http://ip-api.com/json/?fields=status,message,lat,lon,city,regionName,country,query")
            .send()
            .await
            .map_err(|e| format!("IP geolocation failed: {e}"))?
            .json()
            .await
            .map_err(|e| e.to_string())?;
        if v["status"] != "success" {
            return Err(format!("IP geolocation failed: {}", v["message"].as_str().unwrap_or("unknown error")));
        }
        let fix = GeoFix {
            lat: v["lat"].as_f64().ok_or("no latitude")?,
            lon: v["lon"].as_f64().ok_or("no longitude")?,
            accuracy_m: 5000.0,
            speed_kmh: None,
            altitude_m: None,
            heading: None,
            address: Some(format!("{}, {}", v["city"].as_str().unwrap_or("?"), v["country"].as_str().unwrap_or("?"))),
            source: "IP geolocation".into(),
            at: Instant::now(),
        };
        *self.inner.ip.lock().unwrap_or_else(|e| e.into_inner()) = Some((fix.clone(), Instant::now()));
        Ok(fix)
    }

    /// Where Sir is right now: phone GPS, else his home (`home`). For someone else: where that
    /// account's phone is, and nothing of Sir's.
    pub async fn current(&self, tools: &ToolContext) -> Result<GeoFix, String> {
        if let Some(guest) = tools.caller.guest() {
            return self.guest_fix(guest).ok_or_else(|| "I do not know where you are: open J.A.I. on your phone and allow it your location.".to_string());
        }
        if let Some(f) = self.phone_fix() {
            return Ok(f);
        }
        let home = self.home(tools).await?;
        Ok(GeoFix {
            lat: home.lat,
            lon: home.lon,
            accuracy_m: home.accuracy_m,
            speed_kmh: None,
            altitude_m: None,
            heading: None,
            address: home.town,
            source: home.source.into(),
            at: Instant::now(),
        })
    }
}

/// "the Eiffel Tower" → "Eiffel Tower": with the article, OpenStreetMap's first hit is the
/// replica in Nikko, Japan. A one-word rest keeps it ("the Hague", "the Netherlands").
fn without_article(query: &str) -> &str {
    let q = query.trim();
    match q.get(..4) {
        Some(head) if head.eq_ignore_ascii_case("the ") && q[4..].trim().split_whitespace().count() >= 2 => q[4..].trim(),
        _ => q,
    }
}

// ------------------------------------------------------------------------- weather ----

fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or(0.0)
}

/// Whether a forecast kept for "48.78,9.18" is one for this place too: within some forty kilometres.
fn near(kept: &str, lat: f64, lon: f64) -> bool {
    let at: Vec<f64> = kept.split(',').filter_map(|n| n.parse().ok()).collect();
    at.len() == 2 && (at[0] - lat).hypot((at[1] - lon) * lat.to_radians().cos()) < 0.35
}

/// A forecast read earlier, as if it were read now: what it says of this hour is how it is.
fn this_hour(mut v: Value) -> Option<Value> {
    let now = Local::now();
    let time = now.format("%Y-%m-%dT%H:00").to_string();
    let i = v["hourly"]["time"].as_array()?.iter().position(|at| *at == time.as_str())?;
    let of = |key: &str| v["hourly"][key][i].clone();
    let current = json!({
        "time": time, "temperature_2m": of("temperature_2m"), "apparent_temperature": of("temperature_2m"), "precipitation": of("precipitation"), "rain": of("precipitation"),
        "weather_code": of("weather_code"), "wind_speed_10m": of("wind_speed_10m"), "wind_gusts_10m": of("wind_gusts_10m"), "is_day": i32::from((7..20).contains(&now.hour())),
    });
    v["current"] = current;
    Some(v)
}

/// Open-Meteo for exact coordinates: current conditions and the hourly forecast, `ahead` days on (two at least).
pub async fn fetch_weather(http: &reqwest::Client, lat: f64, lon: f64, ahead: i64) -> Result<(CurrentWeather, Vec<HourWeather>), String> {
    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={lat:.5}&longitude={lon:.5}&current=is_day,temperature_2m,relative_humidity_2m,apparent_temperature,precipitation,rain,weather_code,wind_speed_10m,wind_gusts_10m&hourly=temperature_2m,precipitation_probability,precipitation,wind_speed_10m,wind_gusts_10m,weather_code,uv_index&timezone=auto&forecast_days={}",
        (ahead + 1).clamp(3, 16)
    );
    let read = async {
        let resp = http.get(url).send().await.map_err(|e| format!("Open-Meteo is not reachable ({e})"))?;
        if !resp.status().is_success() {
            return Err(format!("Open-Meteo answered HTTP {}", resp.status()));
        }
        resp.json::<Value>().await.map_err(|e| e.to_string())
    };
    let v = match read.await {
        Ok(v) => {
            crate::phone_self::keep("weather", std::iter::once((format!("{lat:.2},{lon:.2}"), json!({ "hourly": v["hourly"] }))), 8);
            v
        }
        Err(why) => crate::phone_self::kept("weather", 24 * 3, |key| near(key, lat, lon)).and_then(this_hour).ok_or(why)?,
    };
    let c = &v["current"];
    let current = CurrentWeather {
        temperature: f(&c["temperature_2m"]),
        apparent: f(&c["apparent_temperature"]),
        precipitation: f(&c["precipitation"]),
        rain: f(&c["rain"]),
        code: c["weather_code"].as_i64().unwrap_or(-1),
        wind_kmh: f(&c["wind_speed_10m"]),
        gusts_kmh: f(&c["wind_gusts_10m"]),
        humidity: f(&c["relative_humidity_2m"]),
        dark: c["is_day"] == 0,
        time: c["time"].as_str().and_then(|t| NaiveDateTime::parse_from_str(t, "%Y-%m-%dT%H:%M").ok()).unwrap_or_else(|| Local::now().naive_local()),
        place: None,
    };
    let h = &v["hourly"];
    let times = h["time"].as_array().cloned().unwrap_or_default();
    let at = |key: &str, i: usize| h[key].get(i).map(f).unwrap_or(0.0);
    let hourly = times
        .iter()
        .enumerate()
        .filter_map(|(i, t)| {
            let time = NaiveDateTime::parse_from_str(t.as_str()?, "%Y-%m-%dT%H:%M").ok()?;
            Some(HourWeather {
                time,
                temperature: at("temperature_2m", i),
                precip_probability: at("precipitation_probability", i),
                precipitation: at("precipitation", i),
                wind_kmh: at("wind_speed_10m", i),
                gusts_kmh: at("wind_gusts_10m", i),
                code: h["weather_code"].get(i).and_then(Value::as_i64).unwrap_or(-1),
                uv: at("uv_index", i),
            })
        })
        .collect();
    Ok((current, hourly))
}

/// The weather at Sir's position: the next `hours` hours, or a whole `day`.
pub async fn weather_report(tools: &ToolContext, hours: usize, day: Option<NaiveDate>) -> Result<WeatherReport, String> {
    let engine = &tools.stark.location;
    let fix = engine.current(tools).await?;
    tools.stark.pulse(&["brain", "gps"], false);
    let now = Local::now().naive_local();
    let today = now.date();
    let (current, hourly) = fetch_weather(engine.http(), fix.lat, fix.lon, day.map_or(0, |d| (d - today).num_days())).await?;
    let window: Vec<&HourWeather> = match day.filter(|d| *d != today) {
        Some(d) => hourly.iter().filter(|h| h.time.date() == d && (6..=22).contains(&h.time.hour())).collect(),
        None => hourly.iter().filter(|h| h.time + ChronoDuration::minutes(59) >= now).take(hours.clamp(1, 48)).collect(),
    };
    if window.is_empty() {
        return Err("The forecast doesn't reach that day, Sir.".into());
    }
    let place = fix.address.clone().unwrap_or_else(|| format!("{:.4}, {:.4}", fix.lat, fix.lon));
    let mut text = format!(
        "Weather at Sir's exact position ({place}; {} ±{:.0} m) from Open-Meteo.\nNow: {:.0}°C (feels like {:.0}°C), {}, wind {:.0} km/h, gusts {:.0} km/h, precipitation {:.1} mm (rain {:.1} mm).",
        fix.source, fix.accuracy_m, current.temperature, current.apparent, weather_code_text(current.code), current.wind_kmh, current.gusts_kmh, current.precipitation, current.rain
    );
    if let Some(d) = day.filter(|d| *d != today) {
        text.push_str(&format!("\nForecast for {}:", d.format("%A %-d %B")));
    } else {
        text.push_str(&format!("\nNext {} hours:", window.len()));
    }
    for h in window.iter().step_by(if window.len() > 12 { 2 } else { 1 }) {
        text.push_str(&format!(
            "\n{}: {:.0}°C, {}, rain {:.0}% ({:.1} mm), wind {:.0} km/h, gusts {:.0}",
            h.time.format("%H:%M"),
            h.temperature,
            weather_code_text(h.code),
            h.precip_probability,
            h.precipitation,
            h.wind_kmh,
            h.gusts_kmh
        ));
    }
    let max_rain = window.iter().map(|h| h.precip_probability).fold(0.0, f64::max);
    let first_rain = window.iter().find(|h| h.precip_probability >= 50.0);
    let (lo, hi) = window.iter().fold((f64::MAX, f64::MIN), |(lo, hi), h| (lo.min(h.temperature), hi.max(h.temperature)));
    let short = match day.filter(|d| *d != today) {
        Some(d) => format!(
            "{}: {:.0} to {:.0} degrees, up to {:.0} percent chance of rain{}.",
            d.format("%A"),
            lo,
            hi,
            max_rain,
            first_rain.map(|h| format!(" (likely from about {})", h.time.format("%H:%M"))).unwrap_or_default()
        ),
        None => format!(
            "It's {:.0} degrees and {} {}{}{}.",
            current.temperature,
            weather_code_text(current.code),
            fix.address.as_deref().filter(|_| fix.source != "phone GPS").map(|t| format!("in {t}")).unwrap_or_else(|| "where you are".into()),
            if max_rain >= 30.0 { format!("; up to {:.0} percent chance of rain in the next hours", max_rain) } else { "; it should stay dry".into() },
            first_rain.map(|h| format!(", most likely from about {}", h.time.format("%H:%M"))).unwrap_or_default()
        ),
    };
    text.push_str(&format!("\nSummary: {short}"));
    Ok(WeatherReport { fix, current, text, short })
}

/// The weather at Sir's home: where that is, now, and the next three days by the hour.
pub async fn home_weather(tools: &ToolContext) -> Result<(Home, CurrentWeather, Vec<HourWeather>), String> {
    let engine = &tools.stark.location;
    let home = engine.home(tools).await?;
    let (current, hourly) = fetch_weather(engine.http(), home.lat, home.lon, 0).await?;
    Ok((home, current, hourly))
}

/// Sunrise and sunset at a place on a day, in its local time (`utc_offset_min` east of UTC):
/// the sun's upper edge on the horizon, refraction included (NOAA's equations, worked out here
/// and offline). None in the polar day or night.
#[cfg(test)]
pub fn sun_times(lat: f64, lon: f64, date: NaiveDate, utc_offset_min: i32) -> Option<(chrono::NaiveTime, chrono::NaiveTime)> {
    sun_times_at(lat, lon, date, utc_offset_min, 90.833)
}

/// The same for the sun at a zenith angle (90.833: the horizon; 84: six degrees up, where the golden hour begins).
pub fn sun_times_at(lat: f64, lon: f64, date: NaiveDate, utc_offset_min: i32, zenith: f64) -> Option<(chrono::NaiveTime, chrono::NaiveTime)> {
    use std::f64::consts::PI;
    let g = 2.0 * PI / 365.0 * (date.ordinal() as f64 - 0.5);
    let eqtime = 229.18 * (0.000075 + 0.001868 * g.cos() - 0.032077 * g.sin() - 0.014615 * (2.0 * g).cos() - 0.040849 * (2.0 * g).sin());
    let decl = 0.006918 - 0.399912 * g.cos() + 0.070257 * g.sin() - 0.006758 * (2.0 * g).cos() + 0.000907 * (2.0 * g).sin() - 0.002697 * (3.0 * g).cos() + 0.00148 * (3.0 * g).sin();
    let phi = lat.to_radians();
    let cos_ha = zenith.to_radians().cos() / (phi.cos() * decl.cos()) - phi.tan() * decl.tan();
    if !(-1.0..=1.0).contains(&cos_ha) {
        return None;
    }
    let ha = cos_ha.acos().to_degrees();
    let local = |utc_min: f64| {
        let m = (utc_min.round() as i64 + utc_offset_min as i64).rem_euclid(24 * 60) as u32;
        chrono::NaiveTime::from_hms_opt(m / 60, m % 60, 0)
    };
    Some((local(720.0 - 4.0 * (lon + ha) - eqtime)?, local(720.0 - 4.0 * (lon - ha) - eqtime)?))
}

/// "sunset 16:52" or "sunrise 07:48", whichever comes next at his home (the desk clock).
pub fn next_sun(now: NaiveDateTime) -> Option<String> {
    let (rise, set) = home_sun(now.date())?;
    Some(match now.time() {
        t if t < rise => format!("sunrise {}", rise.format("%H:%M")),
        t if t < set => format!("sunset {}", set.format("%H:%M")),
        _ => format!("sunrise {}", home_sun(now.date() + ChronoDuration::days(1))?.0.format("%H:%M")),
    })
}

/// "When does the sun set?": at his home by his clock, worked out offline (the desk clock's
/// sun): today's while it is still to come, else tomorrow's. Never the model's guess.
pub fn sun_line(now: NaiveDateTime, rise: bool, tomorrow: bool) -> String {
    // The home in the settings (2026-12-03: the one worked out came too late for a fresh
    // start), else the one worked out; a test reads no settings file.
    let Some((lat, lon)) = home_coords() else {
        return "I don't know your home address yet, Sir.".to_string();
    };
    sun_said(now, rise, tomorrow, |day| sun_by_my_clock(lat, lon, day))
}

/// Where Sir's home is, if known: the one in the settings, else the one worked out.
pub fn home_coords() -> Option<(f64, f64)> {
    (!cfg!(test)).then(crate::earth_locate::home).flatten().map(|f| (f.lat, f.lon)).or_else(|| known_home().map(|h| (h.lat, h.lon)))
}

fn sun_said(now: NaiveDateTime, rise: bool, tomorrow: bool, sun: impl Fn(NaiveDate) -> Option<(chrono::NaiveTime, chrono::NaiveTime)>) -> String {
    let (verb, past) = if rise { ("rises", "rose") } else { ("sets", "set") };
    let at = |day: NaiveDate| sun(day).map(|(r, s)| if rise { r } else { s });
    let clock = crate::briefing::spoken_clock;
    // (By night tomorrow is the day that comes.)
    let tomorrow = tomorrow && now.hour() >= 5;
    match (at(now.date()), at(now.date() + ChronoDuration::days(1))) {
        (Some(t), _) if !tomorrow && now.time() < t => {
            format!("The sun {verb} at {}, Sir: in {}.", clock(t), crate::reminders::spoken_duration((t - now.time()).num_seconds()))
        }
        (Some(t), Some(next)) if !tomorrow => format!("The sun {past} at {} today, Sir; tomorrow it {verb} at {}.", clock(t), clock(next)),
        (_, Some(next)) => format!("The sun {verb} tomorrow at {}, Sir.", clock(next)),
        _ => format!("The sun doesn't {} at your home these days, Sir.", if rise { "rise" } else { "set" }),
    }
}

/// "How long is the day today?": how long the sun is up at his home, and what a day makes of it.
pub fn daylight_line(day: NaiveDate) -> String {
    if home_coords().is_none() {
        return "I don't know your home address yet, Sir.".to_string();
    }
    let long = |day: NaiveDate| home_sun(day).map(|(rise, set)| (rise, set, (set - rise).num_seconds()));
    let (Some((rise, set, today)), Some((_, _, next))) = (long(day), long(day + ChronoDuration::days(1))) else {
        return "The sun doesn't rise and set at your home these days, Sir.".to_string();
    };
    let clock = crate::briefing::spoken_clock;
    let more = match (next - today + (next - today).signum() * 30) / 60 {
        0 => String::new(),
        n => format!(" Tomorrow is {} {}.", crate::reminders::spoken_duration(n.abs() * 60), if n > 0 { "longer" } else { "shorter" }),
    };
    format!("The sun is up for {} today, Sir, from {} to {}.{more}", crate::reminders::spoken_duration(today), clock(rise), clock(set))
}

/// "When does it get dark (light)?" (`tomorrow`: that day's), "is it dark outside?" (None): dusk
/// has gone, or dawn has come, with the sun six degrees down.
pub fn dusk_line(now: NaiveDateTime, light: bool, tomorrow: Option<bool>) -> String {
    let Some((lat, lon)) = home_coords() else {
        return "I don't know your home address yet, Sir.".to_string();
    };
    dusk_said(now, light, tomorrow, |day, zenith| sun_by_my_clock_at(lat, lon, day, zenith))
}

fn dusk_said(now: NaiveDateTime, light: bool, tomorrow: Option<bool>, sun: impl Fn(NaiveDate, f64) -> Option<(chrono::NaiveTime, chrono::NaiveTime)>) -> String {
    const DUSK: f64 = 96.;
    let (day, next, time) = (now.date(), now.date() + ChronoDuration::days(1), now.time());
    let tomorrow = tomorrow.map(|tomorrow| tomorrow && now.hour() >= 5);
    let clock = crate::briefing::spoken_clock;
    let of = |light: bool| move |(rise, set): (chrono::NaiveTime, chrono::NaiveTime)| if light { rise } else { set };
    let gets = |light: bool| {
        let word = if light { "light" } else { "dark" };
        let at = |day: NaiveDate, zenith: f64| sun(day, zenith).map(of(light));
        match (at(day, DUSK), at(next, DUSK)) {
            (Some(t), _) if tomorrow != Some(true) && time < t => {
                let horizon = at(day, 90.833).filter(|horizon| time < *horizon).map_or(String::new(), |t| format!(" The sun {} at {}.", if light { "rises" } else { "sets" }, clock(t)));
                format!("It gets {word} at about {}, Sir.{horizon}", clock(t))
            }
            (Some(t), Some(_)) if tomorrow == Some(false) && !light => format!("It is dark already, Sir, since about {}.", clock(t)),
            (_, Some(t)) => format!("It gets {word} tomorrow at about {}, Sir.", clock(t)),
            _ => format!("It doesn't get {word} at your home these days, Sir."),
        }
    };
    let Some((dawn, dusk)) = sun(day, DUSK).filter(|_| tomorrow.is_none()) else { return gets(light) };
    let is_light = (dawn..dusk).contains(&time);
    match (light, is_light) {
        (false, false) if time >= dusk => format!("It is, Sir, since about {}.", clock(dusk)),
        (true, true) | (false, false) => format!("It is, Sir. {}", gets(!is_light).replace(", Sir.", ".")),
        _ => format!("{}, Sir. {}", if light { "No" } else { "Not yet" }, gets(!is_light).replace(", Sir.", ".")),
    }
}

/// Sunrise and sunset at Sir's home on a day, by his clock (None until his home is known).
pub fn home_sun(day: NaiveDate) -> Option<(chrono::NaiveTime, chrono::NaiveTime)> {
    let (lat, lon) = home_coords()?;
    sun_by_my_clock(lat, lon, day)
}

/// Sunrise and sunset at a place on a day, by Sir's clock.
fn sun_by_my_clock(lat: f64, lon: f64, day: NaiveDate) -> Option<(chrono::NaiveTime, chrono::NaiveTime)> {
    sun_by_my_clock_at(lat, lon, day, 90.833)
}

/// `sun_by_my_clock` for a zenith angle (see `sun_times_at`).
pub fn sun_by_my_clock_at(lat: f64, lon: f64, day: NaiveDate, zenith: f64) -> Option<(chrono::NaiveTime, chrono::NaiveTime)> {
    use chrono::{Offset, TimeZone};
    let offset = Local.from_local_datetime(&day.and_hms_opt(12, 0, 0)?).single()?.offset().fix().local_minus_utc() / 60;
    sun_times_at(lat, lon, day, offset, zenith)
}

// --------------------------------------------------------------- nearby & routes ----

/// Spoken words → OpenStreetMap tags.
fn poi_filter(query: &str) -> Option<(&'static str, &'static str, &'static str)> {
    let q = query.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| q.contains(w));
    Some(if has(&["gas station", "petrol", "fuel", "tankstelle", "tanken"]) {
        ("amenity", "fuel", "petrol stations")
    } else if has(&["charging", "ladesäule", "ladestation", "e-charging"]) {
        ("amenity", "charging_station", "charging stations")
    } else if has(&["restaurant", "essen gehen", "dinner"]) {
        ("amenity", "restaurant", "restaurants")
    } else if has(&["fast food", "burger", "pizza", "döner", "doener", "kebab", "imbiss"]) {
        ("amenity", "fast_food", "fast-food places")
    } else if has(&["cafe", "café", "coffee", "kaffee"]) {
        ("amenity", "cafe", "cafés")
    } else if has(&["supermarket", "supermarkt", "groceries", "lebensmittel", "einkaufen"]) {
        ("shop", "supermarket", "supermarkets")
    } else if has(&["bakery", "bäckerei", "baeckerei", "bäcker"]) {
        ("shop", "bakery", "bakeries")
    } else if has(&["pharmacy", "apotheke", "chemist"]) {
        ("amenity", "pharmacy", "pharmacies")
    } else if has(&["atm", "cash machine", "geldautomat", "bank"]) {
        ("amenity", "atm", "cash machines")
    } else if has(&["hospital", "krankenhaus", "klinik"]) {
        ("amenity", "hospital", "hospitals")
    } else if has(&["parking", "parkplatz", "parkhaus"]) {
        ("amenity", "parking", "car parks")
    } else if has(&["motorcycle", "motorrad"]) {
        ("shop", "motorcycle", "motorcycle shops")
    } else if has(&["bus stop", "bushaltestelle", "haltestelle"]) {
        ("highway", "bus_stop", "bus stops")
    } else if has(&["train station", "bahnhof", "railway"]) {
        ("railway", "station", "stations")
    } else if has(&["kiosk", "späti"]) {
        ("shop", "kiosk", "kiosks")
    } else if has(&["toilet", "toilette", "wc"]) {
        ("amenity", "toilets", "toilets")
    } else {
        return None;
    })
}

static ROUTE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:route|directions|the way|a route|navigate|how far is it|how far|how long|distance|travel time|wie weit ist es|wie weit|wie lange|entfernung|route)\s*(?:to|zu|zum|zur|nach|is it to|bis|from here to|von hier zu|von hier nach)?\s+(.+)$")
        .expect("valid route regex")
});

/// Driving time and distance (OSRM public router).
pub async fn driving(http: &reqwest::Client, from: (f64, f64), to: (f64, f64)) -> Option<(f64, f64)> {
    let url = format!("https://router.project-osrm.org/route/v1/driving/{:.6},{:.6};{:.6},{:.6}?overview=false", from.1, from.0, to.1, to.0);
    let v: Value = http.get(url).send().await.ok()?.json().await.ok()?;
    let r = v["routes"].get(0)?;
    Some((r["duration"].as_f64()?, r["distance"].as_f64()?))
}

pub fn minutes_text(secs: f64) -> String {
    let m = (secs / 60.0).round() as i64;
    match m {
        0..=1 => "about a minute".into(),
        2..=59 => format!("{m} minutes"),
        _ => format!("{} h {:02} min", m / 60, m % 60),
    }
}

/// A place he names: his school, his home, or what the map finds (the one near `near` first).
async fn named_place(tools: &ToolContext, said: &str, near: (f64, f64)) -> Result<(f64, f64, String), String> {
    let cfg = tools.config.read(|c| c.location.clone());
    let named = said.to_lowercase();
    if (crate::earth::is_school(said) || matches!(named.as_str(), "school" | "schule")) && cfg.school_lat.is_some() {
        Ok((cfg.school_lat.unwrap_or(0.0), cfg.school_lon.unwrap_or(0.0), if cfg.school_label.is_empty() { "school".into() } else { cfg.school_label }))
    } else if named == "work" {
        Err("Nobody has told me where you work yet, Sir.".into())
    } else if crate::earth::is_home(said) || matches!(named.as_str(), "nach hause" | "hause") {
        cfg.home_lat.zip(cfg.home_lon).map(|(lat, lon)| (lat, lon, "home".into())).ok_or_else(|| "I don't know your home address yet, Sir.".into())
    } else {
        tools.stark.location.geocode(said, Some(near)).await
    }
}

/// "How long does it take to drive from Berlin to Munich?", as the route tool's arguments.
/// (Without the word "drive" it is the globe's: the way through the air.)
pub fn drive_asked(text: &str) -> Option<Value> {
    static ASKED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"^(?:(?:and|so|und) )?(?:how (?:long|far) (?:is (?:the|a) (?:drive|car ride|car trip)|(?:does|would|will) it take (?:(?:me|us|you|one) )?to (?:drive|get by car)|do (?:i|we|you) (?:(?:need|have) to )?drive)",
            r"|(?:whats|what is) the driving (?:time|distance)|wie (?:lange|weit) (?:fährt man|fahre ich|fahren wir|dauert (?:die|eine) (?:auto)?fahrt|ist die fahrt|braucht man mit dem auto)(?: mit dem auto)?)",
            r" (?:(?:from|von|between) (.+?) )?(?:to|nach|bis|zur|and|und) (.+?)(?: (?:from|von) (.+?))?(?: (?:by car|with the car|mit dem auto|today|tonight|tomorrow|now|heute|morgen|jetzt))*$"
        ))
        .expect("a question about a drive")
    });
    let s = crate::intents::normalize_phrase(text);
    let c = ASKED.captures(&s)?;
    let from = c.get(1).or(c.get(3)).map(|m| m.as_str()).filter(|from| !crate::earth::means_me(from) && *from != "my place");
    // (Where he works nobody has told him, and that is what he says.)
    let to = match &c[2] {
        "hause" => "home",
        "work" | "my work" | "the office" | "my office" | "arbeit" | "die arbeit" => return Some(json!({ "drive_to": "work" })),
        to => to,
    };
    // (The way to school is the commute's.)
    if crate::earth::is_school(to) || matches!(to, "school" | "schule") || crate::intents::not_a_place(to) || from.is_some_and(crate::intents::not_a_place) {
        return None;
    }
    let mut args = json!({ "drive_to": crate::intents::spoken_place(text, to) });
    if let Some(from) = from {
        args["from"] = json!(crate::intents::spoken_place(text, from));
    }
    Some(args)
}

/// How long the drive takes and how far it is, in one sentence.
async fn drive(tools: &ToolContext, from: Option<&str>, to: &str) -> Result<String, String> {
    let engine = &tools.stark.location;
    // (Two towns he names need no place of his own.)
    let here = match from {
        Some(from) if crate::earth::is_home(from) || crate::earth::is_school(from) => named_place(tools, from, (0., 0.)).await.map(|at| (at.0, at.1))?,
        Some(from) => engine.geocode(from, None).await.map(|at| (at.0, at.1))?,
        None => engine.current(tools).await.map(|fix| (fix.lat, fix.lon))?,
    };
    let target = named_place(tools, to, here).await?;
    let (secs, metres) = driving(engine.http(), here, (target.0, target.1)).await.ok_or("I can't reach the route planner just now, Sir.")?;
    Ok(drive_told(from, to, secs, metres))
}

fn drive_told(from: Option<&str>, to: &str, secs: f64, metres: f64) -> String {
    let step = if secs > 5400. { 300. } else { 60. };
    let time = crate::reminders::spoken_duration(((secs / step).round().max(1.) * step) as i64);
    let far = if metres < 10_000. { format!("{:.1}", metres / 1000.) } else { format!("{:.0}", metres / 1000.) };
    format!("About {time} without traffic, Sir: {far} kilometres{} to {to}.", from.map(|from| format!(" from {from}")).unwrap_or_default())
}

async fn nearby(tools: &ToolContext, query: &str, radius: f64) -> Result<String, String> {
    let engine = &tools.stark.location;
    let fix = engine.current(tools).await?;
    tools.stark.pulse(&["brain", "gps", "context"], false);
    let q = query.trim();
    let q = q.strip_prefix("JAI").or_else(|| q.strip_prefix("jai")).unwrap_or(q).trim_start_matches([',', ' ']).trim();
    let lower = q.to_lowercase();
    if lower.is_empty() || ["where am i", "wo bin ich", "my location", "mein standort", "current location"].iter().any(|w| lower.contains(w)) {
        let address = match &fix.address {
            Some(a) => a.clone(),
            None => engine.reverse_geocode(fix.lat, fix.lon).await.unwrap_or_else(|| format!("{:.5}, {:.5}", fix.lat, fix.lon)),
        };
        return Ok(format!(
            "{} at {address} ({:.5}, {:.5}, ±{:.0} m, source: {}){}{}.",
            if tools.caller.is_sir() { "Sir is" } else { "You are" },
            fix.lat,
            fix.lon,
            fix.accuracy_m,
            fix.source,
            fix.speed_kmh.filter(|s| *s > 3.0).map(|s| format!(", moving at {s:.0} km/h")).unwrap_or_default(),
            fix.altitude_m.map(|a| format!(", altitude {a:.0} m")).unwrap_or_default()
        ));
    }
    // "How far is it to Freiburg?", "route to school".
    if let Some(c) = ROUTE.captures(q) {
        let target = named_place(tools, c[1].trim().trim_end_matches('?'), (fix.lat, fix.lon)).await?;
        let crow = haversine_m(fix.lat, fix.lon, target.0, target.1);
        let drive = driving(engine.http(), (fix.lat, fix.lon), (target.0, target.1)).await;
        let mut text = format!("{} is {} away as the crow flies, to the {}.", target.2, spoken_distance(crow), bearing(fix.lat, fix.lon, target.0, target.1));
        match drive {
            Some((secs, metres)) => text.push_str(&format!(" By road: {} ({}), about {} by car or motorcycle.", spoken_distance(metres), metres.round(), minutes_text(secs))),
            None => text.push_str(" (The router was not reachable for a driving time.)"),
        }
        text.push_str(&format!(" Cycling about {}, walking about {}.", minutes_text(crow * 1.3 / (16.0 / 3.6)), minutes_text(crow * 1.25 / (4.8 / 3.6))));
        return Ok(text);
    }
    let radius = radius.clamp(100.0, 25_000.0);
    let selector = match poi_filter(q) {
        Some((k, v, _)) => format!("nwr[\"{k}\"=\"{v}\"](around:{radius:.0},{:.6},{:.6});", fix.lat, fix.lon),
        None => {
            let safe: String = q.chars().filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '-').collect();
            format!("nwr[\"name\"~\"{}\",i](around:{radius:.0},{:.6},{:.6});", safe.trim(), fix.lat, fix.lon)
        }
    };
    let label = poi_filter(q).map(|(_, _, l)| l.to_string()).unwrap_or_else(|| format!("places matching \"{q}\""));
    let ql = format!("[out:json][timeout:20];({selector});out center 40;");
    let resp = engine
        .http()
        .post("https://overpass-api.de/api/interpreter")
        .form(&[("data", ql)])
        .timeout(Duration::from_secs(25))
        .send()
        .await
        .map_err(|e| format!("The Overpass API is not reachable ({e})"))?;
    if !resp.status().is_success() {
        return Err(format!("The Overpass API answered HTTP {}", resp.status()));
    }
    let v: Value = resp.json().await.map_err(|e| e.to_string())?;
    let mut found: Vec<(f64, String)> = v["elements"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|e| {
                    let lat = e["lat"].as_f64().or(e["center"]["lat"].as_f64())?;
                    let lon = e["lon"].as_f64().or(e["center"]["lon"].as_f64())?;
                    let t = &e["tags"];
                    let name = t["name"].as_str().or(t["brand"].as_str()).or(t["operator"].as_str()).unwrap_or("(unnamed)");
                    let street = format!("{} {}", t["addr:street"].as_str().unwrap_or(""), t["addr:housenumber"].as_str().unwrap_or("")).trim().to_string();
                    let d = haversine_m(fix.lat, fix.lon, lat, lon);
                    let mut line = format!("{name} — {} {}", spoken_distance(d), bearing(fix.lat, fix.lon, lat, lon));
                    if !street.is_empty() {
                        line.push_str(&format!(", {street}"));
                    }
                    if let Some(h) = t["opening_hours"].as_str() {
                        line.push_str(&format!(" (hours: {h})"));
                    }
                    Some((d, line))
                })
                .collect()
        })
        .unwrap_or_default();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.dedup_by(|a, b| a.1 == b.1);
    if found.is_empty() {
        return Ok(format!("No {label} within {} of Sir's position ({}).", spoken_distance(radius), fix.source));
    }
    Ok(format!(
        "{} {label} within {} of Sir ({}), nearest first:\n{}",
        found.len().min(8),
        spoken_distance(radius),
        fix.source,
        found.iter().take(8).map(|(_, l)| format!("- {l}")).collect::<Vec<_>>().join("\n")
    ))
}

// --------------------------------------------------------------------------- tools ----

static EXPLICIT_PLACE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:in|for|at|bei|für|fuer|near|around)\s+(\p{Lu}[\p{L}\-]{2,})").expect("valid explicit place regex")
});
static RIDE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(motorcycle|motorbike|motorrad|ride|riding|bike ride|commute|pendeln|leave for (?:school|work)|need to leave|have to leave|should i leave|when (?:do|should) i (?:leave|go)|wann muss ich (?:los|losfahren|aufbrechen)|losfahren|aufbrechen|mit dem roller|scooter)\b")
        .expect("valid ride regex")
});
static WEATHER_HERE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(weather|wetter|forecast|vorhersage|rain|raining|regen|regnet|temperature|temperatur|degrees outside|wind|windy|umbrella|regenschirm|jacket|jacke|cold outside|kalt draußen|warm outside)\b").expect("valid weather regex")
});
static NEARBY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(nearest|nearby|closest|near me|around here|in der nähe|where am i|wo bin ich|how far (?:is it )?(?:to|from here)|wie weit (?:ist es )?(?:nach|bis|zu)|route to|directions to)\b").expect("valid nearby regex")
});

/// Whether it is about a place near him ("die nächste Tankstelle"; "die nächste Veranstaltung" is
/// one of time).
fn near_him(text: &str) -> bool {
    // ("When does Queen play near me?" is about a concert.)
    static ON_STAGE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(?:when|wann|does|do|is|are|spielt|tritt)\b.*\b(?:plays?|playing|perform\w*|tour(?:ing)?|concerts?|gigs?|spielt|spielen|konzerte?|auf|auftritt)\b").expect("valid concert regex"));
    if ON_STAGE.is_match(text) {
        return false;
    }
    static NEXT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(?:nächste|naechste)\s+(\p{L}+)").expect("valid next regex"));
    const IN_TIME: &[&str] = &[
        "veranstaltung", "termin", "ereignis", "event", "aktivit", "erinnerung", "folge", "episode", "aufnahme", "woche", "feiertag", "montag", "dienstag", "mittwoch", "donnerstag", "freitag", "samstag", "sonnabend", "sonntag",
        "monat", "jahr", "stunde", "minute", "song", "titel", "track", "stück", "prüfung", "klausur", "klassenarbeit", "arbeit", "arbeitstag", "schultag", "aufgabe", "hausaufgabe", "unterricht", "nachricht", "mail", "alarm", "wecker", "schritt", "frage", "level", "meeting",
        "besprechung", "geburtstag", "ferien", "urlaub", "ausgabe", "staffel", "version", "generation", "kapitel", "sitzung", "seite", "party", "konzert", "sendung", "zug", "abfahrt", "verbindung", "reise", "update", "schaltjahr", "vollmond", "neumond",
        "sonnenfinsternis", "mondfinsternis", "wahl", "bundestagswahl", "landtagswahl", "runde", "pause", "vorstellung", "lesung",
    ];
    // ("Aktivitäten", "Prüfungen"; the "Wochenmarkt", the "Arbeitsamt" are places.)
    let timely = |thing: &str| IN_TIME.iter().any(|word| thing.strip_prefix(word).is_some_and(|end| matches!(end, "" | "e" | "s" | "n" | "en" | "es" | "er" | "ität" | "itäten"))) || matches!(thing, "mal" | "tag" | "tage" | "lied" | "spiel" | "bus" | "bahn" | "wm" | "em");
    NEARBY.is_match(text) || NEXT.captures(text).is_some_and(|c| !timely(&c[1].to_lowercase()))
}

/// The day a question about the weather names, as the weather tool takes it.
fn day_asked(lower: &str) -> Option<String> {
    let today = Local::now().date_naive();
    match crate::weather_history::parse_when(lower, today) {
        Some(crate::weather_history::When::Day(d)) if d == today => Some("today".into()),
        Some(crate::weather_history::When::Day(d)) if d > today => Some(if crate::pim::is_tomorrow(d, Local::now().naive_local()) { "tomorrow".into() } else { d.to_string() }),
        _ => ["tonight", "later", "heute", "today"].iter().any(|w| lower.contains(w)).then(|| "today".to_string()),
    }
}

/// What may stand round a question about the weather that asks for nothing else.
const WHEN_ASKED: [&str; 73] = [
    "two", "three", "four", "five", "3", "5", "7", "week", "days", "coming", "few", "couple", "of", "rest", "whole", "all", "out", "woche", "tage", "nächste", "nächsten", "diese", "kommende", "kommenden",
    "like", "outside", "here", "right", "now", "currently", "at", "the", "moment", "later", "on", "for", "this", "next", "morning", "afternoon", "evening", "today", "tonight", "tomorrow", "weekend",
    "monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday", "draußen", "hier", "gerade", "jetzt", "später", "heute", "morgen", "früh", "am", "für", "vormittag", "nachmittag",
    "abend", "wochenende", "montag", "dienstag", "mittwoch", "donnerstag", "freitag", "samstag", "sonntag",
];

/// Words that make it no place there is a forecast for: a time ("in two hours", "Rome soon"),
/// something he does ("for riding"), a unit.
const NO_PLACE: &str = " hour hours minute minutes day days week weeks night noon midnight winter summer spring autumn half two three four five six seven eight nine ten twenty thirty couple few soon shortly yesterday riding driving cycling running hiking swimming walking work school bed space celsius fahrenheit general degrees grad room rooms kitchen garage cellar fridge oven zimmer raum küche keller stunde stunden minuten tagen woche nacht mittag früh sommer frühling herbst bald gleich gestern vorgestern übermorgen nächste nächsten arbeit ";

/// The same question without the place it names, and that place ("… in Berlin tomorrow").
fn elsewhere(text: &str, s: &str) -> Option<(String, String)> {
    let words: Vec<&str> = s.split_whitespace().collect();
    // (What he wears "for dinner" or "at Max's" is for no place.)
    let his = words.contains(&"i") || words.contains(&"ich");
    (1..words.len()).rev().filter(|at| matches!(words[*at], "in" | "near" | "bei") || !his && matches!(words[*at], "for" | "at" | "für")).find_map(|at| {
        let after = &words[at + 1..];
        // (Up to where only a time follows: "Frankfurt am Main" is one name, "Rome tomorrow" is not.
        // German goes on behind it: "wird es in Berlin regnen", "brauche ich in Berlin eine Jacke".)
        const GOES_ON: [&str; 21] = [
            "ein", "eine", "einen", "meine", "meinen", "regnen", "schneien", "anziehen", "kalt", "warm", "heiß", "windig", "stürmisch", "haben", "sehen", "wissen", "hören", "werden", "sein", "geben", "anzeigen",
        ];
        let goes_on = (1..after.len()).find(|i| GOES_ON.contains(&after[*i])).unwrap_or(after.len());
        let long = (0..goes_on).find(|from| after[*from..goes_on].iter().all(|w| WHEN_ASKED.contains(w) || *w == "in")).unwrap_or(goes_on);
        let place = after[..long].join(" ");
        // ("In my room", "in der Küche", "in 20 minutes".)
        let no_place = matches!(after.first(), Some(&("my" | "your" | "our" | "his" | "her" | "their" | "that" | "a" | "an" | "der" | "dem" | "den" | "die" | "das" | "ein" | "einem" | "einer" | "meinem" | "meiner" | "unserem")))
            // ("At the beach", "for the party"; "in the Netherlands" is one.)
            || after.first() == Some(&"the") && !matches!(after.get(1), Some(&("netherlands" | "hague" | "bahamas" | "maldives" | "philippines" | "alps" | "highlands" | "uk" | "us" | "usa")))
            || after[..long].iter().any(|w| NO_PLACE.contains(&format!(" {w} ")));
        if long == 0 || long > 4 || no_place || place.chars().any(|c| c.is_ascii_digit()) || crate::intents::not_a_place(&place) {
            return None;
        }
        Some(([&words[..at], &after[long..]].concat().join(" "), crate::intents::spoken_place(text, &place)))
    })
}

/// The coming weekend, or what is left of this one.
fn weekend(today: NaiveDate) -> Vec<NaiveDate> {
    let saturday = today + ChronoDuration::days(5 - i64::from(today.weekday().num_days_from_monday()));
    [saturday, saturday + ChronoDuration::days(1)].into_iter().filter(|day| *day >= today).collect()
}

/// "Will it rain at one pm?": the question without its hour, asked for that hour. None: it names none.
fn at_an_hour(text: &str) -> Option<Value> {
    use crate::later::When;
    let clause = crate::later::clause(text).filter(|clause| !matches!(clause.when, When::In(_)))?;
    // ("Will it rain tomorrow in Köln at 3 pm": the day may stand apart from its hour.)
    let mut args = plain_question(&clause.rest).filter(|args| args["part"].is_null() && (args["day"].is_null() || matches!(clause.when, When::At { .. })))?;
    let (now, mut due) = (Local::now(), clause.when.due(Local::now())?);
    // (At "three" nobody means the night.)
    if matches!(clause.when, When::At { either: true, .. }) && due.hour() < 6 {
        due += ChronoDuration::hours(12);
    }
    // ("At one pm today" stays today, though that hour is past.)
    let today = text.to_lowercase().split(|c: char| !c.is_alphabetic()).any(|word| matches!(word, "today" | "heute"));
    if args["day"].is_null() {
        args["day"] = json!(match (due.date_naive() - now.date_naive()).num_days() {
            days if today || days == 0 => "today".to_string(),
            1 if crate::pim::is_tomorrow(due.date_naive(), now.naive_local()) => "tomorrow".into(),
            _ => due.date_naive().to_string(),
        });
    }
    args["part"] = json!(due.hour().to_string());
    args.as_object_mut()?.remove("tense");
    Some(args)
}

/// A question about the weather that asks for nothing else, as the weather tool's arguments: he
/// answers it himself, at once ("what's the weather tomorrow?", "will it rain in Rome this evening?").
pub fn plain_question(text: &str) -> Option<Value> {
    if let Some(args) = at_an_hour(text) {
        return Some(args);
    }
    static ASKED: LazyLock<Vec<(Regex, &str)>> = LazyLock::new(|| {
        let when = WHEN_ASKED.join("|");
        // (<wann>: German puts the time in the middle.)
        const SOON: &str = r"(?: (?:heute|morgen|jetzt|gerade)(?: (?:früh|abend|vormittag|nachmittag))?| am (?:wochenende|abend|nachmittag|\w+tag)| (?:diese|nächste|kommende) woche)?";
        let asks = |said: &str| Regex::new(&format!("^(?:(?:and|so|hey|okay|ok|und) )?(?:{})(?: (?:in the|{when}))*$", said.replace("<wann>", SOON))).expect("a question about the weather");
        vec![
            (asks(r"(?:whats|what is|hows|how is|tell me|give me|check) (?:the |my |todays |tomorrows )?(?:weather(?: forecast| report)?|forecast)|(?:how|what) will the weather be|(?:how|what)(?: is|s) the weather (?:going to|gonna) be|(?:the )?weather(?: forecast)?|(?:wie ist|wie wird|wies) (?:denn )?(?:das )?wetter|wetter"), "weather"),
            // ("Will it be nice tomorrow?", "what's it like outside?": the whole of it.)
            (asks(r"(?:whats|what is|hows|how is|how does) it (?:look(?:ing)? )?(?:like )?(?:outside|out)|(?:will it be|is it going to be|is it gonna be) (?:a )?(?:nice|good|bad|decent|lovely|pleasant)(?: day| weather)?|is it (?:nice|good|bad|pleasant)(?: weather)? (?:outside|out)|(?:is|will) the weather (?:be )?(?:good|nice|bad|okay|fine|alright)|(?:whats |what is |show me |give me |tell me )?(?:the )?(?:weekly|(?:\w+|\d+) day) (?:weather )?forecast|wie ist es draußen|wie siehts? (?:es )?draußen aus|wird es<wann> schön"), "weather"),
            (asks(r"(?:is it|will it be|is it going to be) (?:very |really |a )?(?:sunny|clear)(?: day)?|is the sun (?:shining|out)|will the sun (?:shine|come out|be out|be shining)|scheint<wann> die sonne|(?:ist|wird) es<wann> sonnig"), "sunny"),
            (asks(r"(?:is it|will it be|is it going to be) (?:very |really |a )?(?:cloudy|overcast)(?: day)?|(?:ist|wird) es<wann> (?:bewölkt|wolkig)"), "cloudy"),
            (asks(r"(?:is it|will it be|is it going to be) (?:very |really )?(?:foggy|misty)|(?:is there|will there be) (?:any )?fog|(?:ist|wird) es<wann> neblig|gibt es<wann> nebel"), "foggy"),
            (asks(r"(?:will there be|is there going to be|is there|are there|are there going to be) (?:a |an |any )?(?:thunder ?storms?|storms?|thunder|lightning)(?: coming)?|(?:is|are) (?:a |any |the )?(?:thunder ?storms?|storms?) (?:coming|likely|expected|forecast)|(?:is it going to|will it) (?:storm|thunder)|(?:gibt es|kommt|kommen|gibts)<wann> (?:ein |eine |einen )?(?:gewitter|sturm|unwetter)"), "storm"),
            (asks(r"(?:whats|what is|how high is|hows) the uv(?: index| level)?|(?:do|should|will|must) i (?:need|wear|use|put on|take|bring)(?: to (?:wear|use|put on|take|bring))? (?:some |my |any )?(?:sun ?screen|sun ?cream|sun ?glasses|sun ?block|sun ?lotion)(?: on)?|how strong is the sun|brauche ich<wann> (?:eine |meine )?(?:sonnencreme|sonnenbrille)|wie (?:hoch|stark) ist (?:der uv index|die sonne)"), "uv"),
            (asks(r"(?:will it|is it going to|is it gonna) rain|will it be (?:a )?rainy(?: day)?|is it raining|will it be raining|(?:is|will) there (?:be |going to be )?(?:any |some )?rain(?: coming)?(?: in the forecast)?|(?:will|do) we (?:get|have) (?:any |some )?rain|(?:wird|soll) es<wann> regnen|regnet es|gibt es<wann> regen|ist<wann> regen (?:in der vorhersage|vorhergesagt|angesagt|gemeldet)"), "rain"),
            (asks(r"(?:will it|is it going to|is it gonna) snow|(?:will there be|is there going to be|will we (?:get|have)|are we getting|do we get) (?:any )?snow|is it snowing|wird es<wann> schneien|schneit es"), "snow"),
            (asks(r"will it (?:be|get) (?:(?:over|under|above|below|more than|less than|(?:hotter|warmer|colder|cooler) than) )?(?:minus )?\d+ degrees|(?:whats|what is|what will) the temperature(?: be)?|(?:whats|what is|what will) (?:the |todays |tomorrows )?(?:high|low|highest temperature|lowest temperature|high temperature|low temperature)(?: be)?|(?:what|how many) degrees? (?:is it|will it be)|wie ?viel grad (?:ist|hat|wird|sind) es|how (?:cold|warm|hot|chilly) (?:is it|will it be|is it going to be|does it get|will it get)|(?:is it|will it be|is it going to be) (?:very |really |that )?(?:cold|warm|hot|chilly|freezing)|wie (?:kalt|warm|heiß) (?:ist|wird) es|(?:ist|wird) es<wann> (?:kalt|warm|heiß)"), "temperature"),
            (asks(r"(?:how strong |what |whats |how )is the wind(?: speed)?|(?:is it|will it be|is it going to be|how) (?:very |really |that )?(?:windy|stormy)(?: is it| will it be| is it going to be)?|(?:ist|wird) es<wann> (?:windig|stürmisch)|wie windig (?:ist|wird) es"), "wind"),
            (asks(r"(?:whats|what is|how high is) the humidity|how humid is it|wie hoch ist die luftfeuchtigkeit"), "humidity"),
            (asks(r"(?:do|should|will|must) i (?:need|take|bring|pack)(?: to (?:take|bring|pack))? (?:an |a |my )?(?:umbrella|raincoat|rain jacket)|brauche ich<wann> (?:einen |eine |meinen |meine )?(?:regenschirm|schirm|regenjacke)"), "umbrella"),
            (asks(r"(?:do|should|will|must) i (?:need|take|bring|pack|wear)(?: to (?:take|bring|pack|wear))? (?:a |my )?(?:warm |thick |winter )?(?:jacket|coat|scarf|gloves|jumper|sweater|hoodie)|what (?:should|do|shall) i (?:need to )?wear|brauche ich<wann> (?:eine |meine |einen |meinen )?(?:warme |warmen |dicke |dicken )?(?:jacke|mantel|schal|handschuhe)|was (?:soll|sollte) ich<wann> anziehen"), "clothes"),
        ]
    });
    // (Whole words: "todays" holds "days".)
    static WEEK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(?:week|days|day forecast|woche|tage)\b").expect("a week"));
    // ("In my area", "near me": here.)
    static HERE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r" (?:(?:in|for|around|near|at) (?:my|this|our) (?:area|town|city|region|neighbou?rhood|place|location|home)|around here|near me|nearby|where i (?:live|am)|at home|over here)\b").expect("here"));
    // (An hour in words is no place: "will it rain at one pm?".)
    let s = HERE.replace_all(&crate::intents::normalize_phrase(&crate::listening_lock::hours_in_figures(text)).replace("out there", "outside"), "").into_owned();
    // ("Tell me if it rains tomorrow" asks what "will it rain tomorrow?" does.)
    static TELLS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:(?:can|could|will) you )?(?:tell me|let me know|do you know|check|see|find out) (?:if|whether) ").expect("tells"));
    const TURNED: [(&str, &str); 14] = [
        ("it rains ", "will it rain "), ("it snows ", "will it snow "), ("it will be ", "will it be "), ("it will ", "will it "), ("itll ", "will it "), ("it is ", "is it "), ("its ", "is it "),
        ("there will be ", "will there be "), ("there is ", "is there "), ("theres ", "is there "), ("i need ", "do i need "), ("i should ", "should i "), ("the sun will ", "will the sun "), ("we will ", "will we "),
    ];
    let s = match TELLS.find(&s).map(|m| &s[m.end()..]) {
        Some(what) => TURNED.iter().find_map(|(told, asked)| what.strip_prefix(told).map(|rest| format!("{asked}{rest}")))?,
        None => s,
    };
    // (Without a word more it is the PC's.)
    if matches!(s.as_str(), "whats the temperature" | "what is the temperature") {
        return None;
    }
    // ("Should I take an umbrella to Berlin?")
    let s = if s.contains(" i take ") || s.contains(" i bring ") || s.contains(" i pack ") { s.replacen(" to ", " in ", 1) } else { s };
    // ("Will it snow on New Year's Eve?", "will there be snow for Christmas?": a day, and no place.)
    static FEAST: LazyLock<Regex> = LazyLock::new(|| Regex::new(r" (?:(?:on|for|at|over|an|zu) )?((?:new years?|christmas)(?: eve| day)?|silvester|neujahr|heiligabend|weihnachten)$").expect("a feast"));
    let today = Local::now().date_naive();
    let feast = FEAST.captures(&s).and_then(|c| [today.year(), today.year() + 1].iter().find_map(|year| crate::sums::feast(&c[1], *year).map(|(_, day)| day).filter(|day| (0..=14).contains(&(*day - today).num_days()))));
    let s = if feast.is_some() { FEAST.replace(&s, "").into_owned() } else { s };
    let (s, place) = elsewhere(text, &s).map_or((s.clone(), None), |(rest, place)| (rest, Some(place)));
    let ask = match ASKED.iter().find(|(asked, _)| asked.is_match(&s))?.1 {
        // (Of where he is, today or tomorrow, it is his own day's: `commute_advisor::wear_command`.)
        "umbrella" | "clothes" if place.is_none() && !s.contains(" week") && matches!(day_asked(&s).as_deref(), None | Some("today" | "tomorrow")) => return None,
        "umbrella" => "rain",
        "clothes" => "weather",
        ask => ask,
    };
    // (With the Earth open a place's weather is shown on it.)
    if place.is_some() && crate::earth::is_open() {
        return None;
    }
    let mut args = json!({ "ask": ask });
    if let Some(place) = place.filter(|p| !matches!(p.as_str(), "here" | "home" | "my school" | "my location")) {
        args["place"] = json!(place);
    }
    // ("On Tuesday next week": that day, not the week.)
    let weekday = s.split(' ').filter(|word| word.len() >= 6).find_map(crate::pim::weekday_named);
    if s.contains("weekend") || s.contains("wochenende") {
        args["day"] = json!("weekend");
    } else if s.contains("next week") || ["nächste woche", "nächsten woche", "kommende woche", "kommenden woche"].iter().any(|week| s.contains(week)) {
        let today = Local::now().date_naive();
        let monday = today + ChronoDuration::days(7 - i64::from(today.weekday().num_days_from_monday()));
        args["day"] = json!(weekday.map_or("next week".to_string(), |day| (monday + ChronoDuration::days(i64::from(day.num_days_from_monday()))).to_string()));
    } else if WEEK.is_match(&s) && weekday.is_none() {
        args["day"] = json!("week");
    } else if let Some(day) = day_asked(&s) {
        args["day"] = json!(day);
    }
    if let Some(day) = feast {
        args["day"] = json!(day.to_string());
    }
    // (How humid it will be the forecast does not say.)
    if ask == "humidity" && args["day"].as_str().is_some_and(|day| day != "today") {
        return None;
    }
    let part = [("tonight", "tonight"), ("afternoon", "afternoon"), ("nachmittag", "afternoon"), ("evening", "evening"), ("abend", "evening"), ("vormittag", "morning"), ("morgen früh", "morning"), ("morning", "morning")];
    if let Some((_, part)) = part.iter().find(|(said, _)| s.contains(said)) {
        args["part"] = json!(part);
    }
    // ("Is it raining?" is about now, "how warm will it be today?" about the hours to come.)
    let says = |said: &[&str]| said.iter().any(|w| s.contains(w));
    if args.get("day").is_none() && args.get("part").is_none() && says(&["is it raining", "is it snowing", "regnet es", "schneit es"]) {
        args["tense"] = json!("now");
    } else if says(&["will it be", "going to be", "it get", "wird es", "later", "temperature be", " the high", " the low", "s high", "s low", " high", " low"]) {
        args["tense"] = json!("later");
    }
    Some(args)
}

/// The answer to such a question about the days of a week, in one sentence. None: the forecast
/// does not reach that far.
fn over_days(ask: &str, week: &str, place: Option<&str>, now: NaiveDateTime, days: &[NaiveDate], hourly: &[HourWeather]) -> Option<String> {
    struct Day {
        name: String,
        lo: f64,
        hi: f64,
        wet: bool,
        snow: bool,
        /// Whether the sky, or a storm, is as he asked.
        fits: bool,
        /// The strongest gust, or the UV index.
        most: f64,
    }
    let days: Vec<Day> = days
        .iter()
        .filter_map(|day| {
            let hours: Vec<&HourWeather> = hourly.iter().filter(|h| h.time.date() == *day && (7..=22).contains(&h.time.hour()) && h.time + ChronoDuration::minutes(59) >= now).collect();
            let falls: Vec<_> = hours.iter().filter(|h| h.precip_probability >= 50.).collect();
            let (lo, hi) = hours.iter().fold((f64::MAX, f64::MIN), |(lo, hi), h| (lo.min(h.temperature), hi.max(h.temperature)));
            let name = match (*day - now.date()).num_days() {
                0 => "today".to_string(),
                1 if crate::pim::is_tomorrow(*day, now) => "tomorrow".into(),
                _ => day.format("%A").to_string(),
            };
            // (The sky by day.)
            let light: Vec<i64> = hours.iter().filter(|h| (9..=17).contains(&h.time.hour())).map(|h| h.code).collect();
            let mostly = |is: fn(&i64) -> bool| !light.is_empty() && light.iter().filter(|code| is(code)).count() * 2 >= light.len();
            let fits = match ask {
                "sunny" => mostly(|code| matches!(code, 0..=1)),
                "cloudy" => mostly(|code| matches!(code, 2..=3)),
                "foggy" => hours.iter().any(|h| matches!(h.code, 45 | 48)),
                _ => hours.iter().any(|h| matches!(h.code, 95..=99) || h.gusts_kmh >= 75.),
            };
            let most = hours.iter().map(|h| if ask == "uv" { h.uv } else { h.gusts_kmh }).fold(0., f64::max);
            (!hours.is_empty()).then(|| Day { name, lo, hi, wet: !falls.is_empty(), snow: falls.iter().any(|h| matches!(h.code, 71..=77 | 85 | 86)), fits, most })
        })
        .collect();
    let (coldest, warmest) = (days.iter().min_by(|a, b| a.lo.total_cmp(&b.lo))?, days.iter().max_by(|a, b| a.hi.total_cmp(&b.hi))?);
    let peak = days.iter().max_by(|a, b| a.most.total_cmp(&b.most))?;
    let degrees = |t: f64| if t.round() < 0. { format!("minus {:.0}", -t.round()) } else { format!("{:.0}", t.round() + 0.) };
    let range = format!("{} to {} degrees", degrees(coldest.lo), degrees(warmest.hi));
    let place = place.map_or(String::new(), |place| format!(" {place}"));
    // ("Today, tomorrow and on Friday".)
    let on = |named: &dyn Fn(&&Day) -> bool| {
        let names: Vec<&str> = days.iter().filter(named).map(|day| day.name.as_str()).collect();
        let said: Vec<String> = names.iter().enumerate().map(|(i, name)| if matches!(*name, "today" | "tomorrow") || i > 0 && !matches!(names[i - 1], "today" | "tomorrow") { name.to_string() } else { format!("on {name}") }).collect();
        crate::briefing::join_and(&said)
    };
    let (wet, snow) = (days.iter().filter(|day| day.wet).count(), days.iter().filter(|day| day.snow).count());
    let falls = if snow > 0 && snow * 2 >= wet { "snow" } else { "rain" };
    Some(match ask {
        "snow" if snow == 0 => format!("No, Sir, no snow{place} {week}."),
        "snow" => format!("Yes, Sir: {}{place}.", on(&|day| day.snow)),
        "rain" if wet == 0 => format!("No, Sir, it should stay dry{place} {week}."),
        "rain" if wet == days.len() => format!("Yes, Sir, every day{place}."),
        "rain" => format!("Yes, Sir: {}{place}.", on(&|day| day.wet)),
        "temperature" => format!("{range}{place} {week}, Sir: coldest {}, warmest {}.", on(&|day| day.name == coldest.name), on(&|day| day.name == warmest.name)),
        "sunny" | "cloudy" | "foggy" | "storm" => {
            let what = match ask {
                "sunny" => "sunny day",
                "cloudy" => "overcast day",
                "foggy" => "fog",
                _ => "storm",
            };
            match days.iter().filter(|day| day.fits).count() {
                0 => format!("No, Sir, no {what}{place} {week}."),
                all if all == days.len() => format!("Yes, Sir, every day{place}."),
                _ => format!("Yes, Sir: {}{place}.", on(&|day| day.fits)),
            }
        }
        "wind" => format!("Windiest {}{place}, Sir: gusts of up to {:.0} kilometres an hour.", on(&|day| day.name == peak.name), peak.most),
        "uv" if peak.most < 0.5 => format!("Next to no sun{place} {week}, Sir: no sun cream needed."),
        "uv" => format!("The UV index gets up to {:.0}{place} {week}, Sir, {}.", peak.most, on(&|day| day.name == peak.name)),
        _ => {
            let rest = match wet {
                0 => "and it should stay dry".to_string(),
                all if all == days.len() => format!("with {falls} every day"),
                most if days.len() - most <= 2 => format!("with {falls} on most days; dry only {}", on(&|day| !day.wet)),
                _ => format!("with {falls} {}", on(&|day| day.wet)),
            };
            format!("{range}{place} {week}, Sir, {rest}.")
        }
    })
    .map(|line| line[..1].to_uppercase() + &line[1..])
}

/// The answer to such a question from the numbers. None: the forecast does not reach that day.
fn answer((ask, tense): (&str, Option<&str>), now: NaiveDateTime, day: NaiveDate, part: Option<&str>, current: &CurrentWeather, hourly: &[HourWeather]) -> Option<String> {
    let today = now.date();
    // (One hour's alone: "13".)
    let hour = part.and_then(|part| part.parse::<u32>().ok());
    let hours = match part {
        Some("morning") => 6..=11,
        Some("afternoon") => 12..=17,
        Some("evening") => 18..=22,
        Some("tonight") => 19..=23,
        _ => hour.map_or(7..=22, |hour| hour..=hour),
    };
    let left = || hourly.iter().filter(|h| h.time + ChronoDuration::minutes(59) >= now);
    let mut window: Vec<&HourWeather> = left().filter(|h| h.time.date() == day && hours.contains(&h.time.hour())).collect();
    // (Late in the evening "today" is the night that follows.)
    if hour.is_none() && day == today && window.len() < 2 {
        window = left().take(6).collect();
    }
    let which = day.format("%A").to_string();
    let when = match (day == today, crate::pim::is_tomorrow(day, now), part) {
        (true, ..) if hour.is_some() => format!("at {}:00", hour?),
        (_, true, _) if hour.is_some() => format!("tomorrow at {}:00", hour?),
        _ if hour.is_some() => format!("on {which} at {}:00", hour?),
        (true, _, None) => "today".to_string(),
        (true, _, Some("tonight")) => "tonight".into(),
        (true, _, Some(part)) => format!("this {part}"),
        (_, true, None) => "tomorrow".into(),
        (_, true, Some("tonight")) => "tomorrow night".into(),
        (_, true, Some(part)) => format!("tomorrow {part}"),
        (.., None) => format!("on {which}"),
        (.., Some("tonight")) => format!("on {which} night"),
        (.., Some(part)) => format!("on {which} {part}"),
    };
    let degrees = |t: f64| if t.round() < 0. { format!("minus {:.0}", -t.round()) } else { format!("{:.0}", t.round() + 0.) };
    let clock = |h: &HourWeather| match crate::briefing::spoken_clock(h.time.time()) {
        at if at.contains(':') || at == "midnight" => at,
        at => format!("{at} o'clock"),
    };
    // (Of one hour he knows no beginning.)
    let from = |h: &HourWeather| if hour.is_some() { String::new() } else { format!(" from about {}", clock(h)) };
    let snows = |code: i64| matches!(code, 71..=77 | 85 | 86);
    let rains = |code: i64| matches!(code, 51..=67 | 80..=82 | 95..=99);
    let likeliest = window.iter().max_by(|a, b| a.precip_probability.total_cmp(&b.precip_probability))?;
    let first = window.iter().find(|h| h.precip_probability >= 50.);
    let (lo, hi) = window.iter().fold((f64::MAX, f64::MIN), |(lo, hi), h| (lo.min(h.temperature), hi.max(h.temperature)));
    let range = if lo.round() == hi.round() { format!("about {}", degrees(lo)) } else { format!("{} to {}", degrees(lo), degrees(hi)) };
    let is_now = day == today && part.is_none();
    let only_now = tense == Some("now");
    let there = current.place.as_deref().unwrap_or("outside");
    let when = current.place.as_ref().map_or(when.clone(), |place| format!("{when} {place}"));
    Some(match ask {
        "temperature" if is_now && tense != Some("later") => match (current.apparent - current.temperature).abs() >= 3. {
            true => format!("It's {} degrees {there} and feels like {}, Sir.", degrees(current.temperature), degrees(current.apparent)),
            false => format!("It's {} degrees {there}, Sir.", degrees(current.temperature)),
        },
        "humidity" => format!("The air {there} is at {:.0} percent humidity, Sir.", current.humidity),
        "wind" => {
            let now_only = is_now && tense != Some("later");
            let most = |of: fn(&HourWeather) -> f64| window.iter().map(|h| of(h)).fold(0., f64::max);
            let (blows, gusts) = if now_only { (current.wind_kmh, current.gusts_kmh) } else { (most(|h| h.wind_kmh), most(|h| h.gusts_kmh)) };
            let how = match gusts {
                g if g >= 75. => "Stormy",
                g if g >= 50. => "Windy",
                g if g >= 30. => "A bit of wind",
                _ => "Hardly any wind",
            };
            let (at, up_to) = if now_only { (there, "") } else { (when.as_str(), "up to ") };
            format!("{how} {at}, Sir: {up_to}{blows:.0} kilometres an hour, with gusts of {up_to}{gusts:.0}.")
        }
        "temperature" => format!("{range} degrees {when}, Sir."),
        "sunny" | "cloudy" | "foggy" => {
            let is = |code: i64| match ask {
                "sunny" => matches!(code, 0..=1),
                "cloudy" => matches!(code, 2..=3),
                _ => matches!(code, 45 | 48),
            };
            let sky = |code: i64| if code == 0 { "a clear sky" } else { weather_code_text(code) };
            if is_now && tense != Some("later") {
                match current.dark && ask == "sunny" {
                    true => format!("The sun is down, Sir: {} {there}.", sky(current.code)),
                    false => format!("{}, Sir: {} {there}.", if is(current.code) { "Yes" } else { "No" }, sky(current.code)),
                }
            } else {
                // (By day, where the day is asked about.)
                let light: Vec<i64> = window.iter().filter(|h| part.is_some() || (9..=17).contains(&h.time.hour())).map(|h| h.code).collect();
                let light = if light.is_empty() { window.iter().map(|h| h.code).collect() } else { light };
                let mut skies = light.clone();
                skies.sort_unstable();
                let most = skies.chunk_by(|a, b| a == b).max_by_key(|same| same.len()).map_or(-1, |same| same[0]);
                match light.iter().filter(|code| is(**code)).count() {
                    0 => format!("No, Sir: mostly {} {when}.", sky(most)),
                    some if some * 2 >= light.len() => format!("Yes, Sir, {when}: mostly {}.", sky(most)),
                    _ => format!("For a while, Sir, but mostly {} {when}.", sky(most)),
                }
            }
        }
        "storm" => {
            let gusts = window.iter().map(|h| h.gusts_kmh).fold(0., f64::max);
            match window.iter().find(|h| matches!(h.code, 95..=99)) {
                Some(h) => format!("Yes, Sir, a thunderstorm {when}{}.", from(h)),
                None if gusts >= 75. => format!("Yes, Sir, it gets stormy {when}, with gusts of up to {gusts:.0} kilometres an hour."),
                None if gusts >= 50. => format!("No storm {when}, Sir, but it gets windy: gusts of up to {gusts:.0} kilometres an hour."),
                None => format!("No, Sir, no storm {when}."),
            }
        }
        "uv" => match window.iter().max_by(|a, b| a.uv.total_cmp(&b.uv)) {
            Some(h) if h.uv >= 0.5 => {
                let does = match h.uv {
                    uv if uv < 2.5 => "no sun cream needed",
                    uv if uv < 5.5 => "sun cream only for a longer time out",
                    uv if uv < 7.5 => "sun cream is a good idea",
                    _ => "sun cream it is, and shade around noon",
                };
                let around = if hour.is_some() { String::new() } else { format!(", around {}", clock(h)) };
                format!("The UV index gets up to {:.0} {when}{around}, Sir: {does}.", h.uv)
            }
            _ => format!("Next to no sun {when}, Sir: no sun cream needed."),
        },
        "snow" if is_now && snows(current.code) => "It's snowing right now, Sir.".into(),
        "snow" => match window.iter().find(|h| snows(h.code) && h.precip_probability >= 30. && !(only_now && h.time <= now)) {
            Some(h) if only_now => format!("Not right now, Sir, but from about {}.", clock(h)),
            Some(h) => format!("Yes, Sir, {when}{}.", from(h)),
            None => format!("No, Sir, no snow {when}."),
        },
        "rain" if is_now && rains(current.code) => match window.iter().find(|h| h.time > now && h.precip_probability < 40.) {
            Some(h) => format!("It's raining right now, Sir, until about {}.", clock(h)),
            None => "It's raining right now, Sir, and it goes on for a while.".into(),
        },
        "rain" if hour.is_some() => match likeliest.precip_probability {
            chance if chance >= 50. => format!("Most likely, Sir: {chance:.0} percent {when}."),
            chance if chance >= 30. => format!("It might, Sir: {chance:.0} percent {when}."),
            _ => format!("No, Sir, it should stay dry {when}."),
        },
        // (No "yes" when it is dry and only this evening's is wet.)
        "rain" => match first {
            Some(h) if only_now && h.time > now => format!("Not right now, Sir, but from about {}, at {:.0} percent.", clock(h), likeliest.precip_probability),
            _ if only_now && likeliest.precip_probability >= 30. => format!("Not right now, Sir, but it might: {:.0} percent, around {}.", likeliest.precip_probability, clock(likeliest)),
            Some(h) => format!("Yes, Sir, {when} from about {}, at {:.0} percent.", clock(h), likeliest.precip_probability),
            None if likeliest.precip_probability >= 30. => format!("It might, Sir: {:.0} percent {when}, around {}.", likeliest.precip_probability, clock(likeliest)),
            None => format!("No, Sir, it should stay dry {when}."),
        },
        _ => {
            let falls = |h: &HourWeather| if snows(h.code) { "snow" } else { "rain" };
            let rest = match first {
                Some(h) => format!("with {} most likely{}", falls(h), from(h)),
                None if likeliest.precip_probability >= 30. => format!("with a {:.0} percent chance of {}", likeliest.precip_probability, falls(likeliest)),
                None => "and it should stay dry".into(),
            };
            let sky = |code: i64| match weather_code_text(code) {
                sky @ ("mainly clear" | "partly cloudy" | "overcast") => format!("and {sky}"),
                "clear sky" => "with a clear sky".into(),
                other => format!("with {other}"),
            };
            if is_now {
                format!("It's {} degrees {} {there}, Sir. Up to {} today, {rest}.", degrees(current.temperature), sky(current.code), degrees(hi.max(current.temperature)))
            } else {
                let mut skies: Vec<i64> = window.iter().map(|h| h.code).collect();
                skies.sort_unstable();
                let most = skies.chunk_by(|a, b| a == b).max_by_key(|same| same.len()).map_or(-1, |same| same[0]);
                format!("{range} degrees {when} {}, Sir, {rest}.", sky(most))
            }
        }
    })
    .map(|line| line[..1].to_uppercase() + &line[1..])
}

/// Location questions answered from Sir's live position up front (before the generic web search).
pub fn upfront(text: &str) -> Option<(&'static str, Value)> {
    let lower = text.to_lowercase();
    // ("Weather settings": his panel's.)
    if crate::intents::only_tells(text) || lower.trim_end_matches(['.', '!', '?', ' ']).ends_with("settings") {
        return None;
    }
    let day = day_asked(&lower);
    // ("Plan me a motorcycle ride of two hours" is for the planner of rides.)
    if RIDE.is_match(text) && crate::ride_planner::command(&crate::intents::normalize_phrase(text)).is_none() {
        let mode = if ["motorcycle", "motorbike", "motorrad", "ride", "riding"].iter().any(|w| lower.contains(w)) {
            "motorcycle"
        } else if lower.contains("bike") || lower.contains("fahrrad") || lower.contains("cycle") {
            "bike"
        } else if lower.contains("walk") || lower.contains("zu fuß") {
            "walk"
        } else if lower.contains("bus") || lower.contains("train") || lower.contains("bahn") {
            "transit"
        } else if lower.contains("car") || lower.contains("auto") {
            "car"
        } else {
            ""
        };
        let leaving = ["leave", "los", "aufbrechen", "commute", "pendeln"].iter().any(|w| lower.contains(w));
        let destination = if lower.contains("school") || lower.contains("schule") {
            "school"
        } else if leaving {
            "next"
        } else {
            ""
        };
        let mut args = json!({ "travel_mode": mode, "destination": destination });
        if let Some(d) = day {
            args["day"] = json!(d);
        }
        return Some(("check_ride_and_commute_status", args));
    }
    if near_him(text) {
        return Some(("find_nearby_places_or_route", json!({ "query": text.trim().trim_end_matches(['?', '.', '!']) })));
    }
    // "CPU temperature" is the Guardian's, not the weather.
    let about_pc = ["cpu", "gpu", "graphics", "processor", "grafikkarte", "prozessor", "pc ", "computer", "system", "drive", "ssd"].iter().any(|w| lower.contains(w));
    if WEATHER_HERE.is_match(text) && !EXPLICIT_PLACE.is_match(text) && !about_pc {
        let mut args = json!({ "forecast_hours": 12 });
        if let Some(d) = day {
            args["day"] = json!(d);
        }
        return Some(("get_precise_location_weather", args));
    }
    None
}

pub fn is_tool(name: &str) -> bool {
    matches!(name, "get_precise_location_weather" | "find_nearby_places_or_route" | "manage_location_settings")
}

pub fn tool_definitions() -> Vec<Value> {
    vec![
        json!({"type": "function", "function": {
            "name": "get_precise_location_weather",
            "description": "Hyper-local weather at Sir's exact position (live phone GPS, else home, else IP) from Open-Meteo: now plus the hourly forecast (rain probability, precipitation, wind, gusts). With place and ask: one sentence about the weather in a named town.",
            "parameters": {"type": "object", "properties": {
                "forecast_hours": {"type": "integer", "description": "Hours ahead (default 12)"},
                "day": {"type": "string", "description": "today, tomorrow, weekend, week, next week, a weekday or YYYY-MM-DD for a whole day"},
                "place": {"type": "string", "description": "A town elsewhere"},
                "ask": {"type": "string", "enum": ["weather", "rain", "snow", "temperature", "wind", "humidity", "sunny", "cloudy", "foggy", "storm", "uv"]}
            }, "required": []}
        }}),
        json!({"type": "function", "function": {
            "name": "find_nearby_places_or_route",
            "description": "Around Sir's live position: 'where am I' (street address), nearby places (petrol stations, restaurants, supermarkets, pharmacies, cafés … or any name) within radius_meters, or distance and driving time to a destination ('how far is it to Freiburg', 'route to school').",
            "parameters": {"type": "object", "properties": {
                "query": {"type": "string"},
                "radius_meters": {"type": "integer"},
                "drive_to": {"type": "string", "description": "How long the drive to this place takes, instead of a query"},
                "from": {"type": "string", "description": "With drive_to: the place the drive starts (default: where he is)"}
            }, "required": []}
        }}),
        json!({"type": "function", "function": {
            "name": "manage_location_settings",
            "description": "Location settings: status; set_home_here / set_school_here (from the phone's GPS); set_home / set_school with an address; geofence_on / geofence_off (home-arrival protocol); set_arrival_playlist / set_arrival_protocol; satellite (the phone link and its QR code).",
            "parameters": {"type": "object", "properties": {
                "action": {"type": "string", "enum": ["status", "set_home_here", "set_home", "set_school_here", "set_school", "geofence_on", "geofence_off", "set_arrival_playlist", "set_arrival_protocol", "satellite"]},
                "address": {"type": "string"},
                "value": {"type": "string", "description": "Playlist or protocol name"}
            }, "required": ["action"]}
        }}),
    ]
}

pub async fn run_tool(tools: &ToolContext, name: &str, args: &Value) -> Result<String, String> {
    match name {
        "get_precise_location_weather" => {
            let hours = args.get("forecast_hours").and_then(|v| v.as_u64().or_else(|| v.as_str()?.parse().ok())).unwrap_or(12) as usize;
            let today = Local::now().date_naive();
            let day = str_arg(args, &["day", "date"]).and_then(|d| crate::pim::parse_day(d, today));
            let place = str_arg(args, &["place"]);
            if let Some(past) = day.filter(|d| *d < today) {
                return crate::live_layers::run_view(tools, &json!({ "action": "weather_on", "date": past.to_string(), "place": place })).await;
            }
            // (A town alone is asked after too: the report below is of where Sir is.)
            if let Some(ask) = str_arg(args, &["ask"]).or(place.map(|_| "weather")) {
                let engine = &tools.stark.location;
                let (lat, lon, place) = match place {
                    Some(_) => crate::live_layers::spot(args).await.map(|at| (at.lat, at.lon, Some(format!("in {}", at.name))))?,
                    None => engine.current(tools).await.map(|fix| (fix.lat, fix.lon, None))?,
                };
                // (A place far away has a day of its own: "tomorrow" in Tokyo is Tokyo's.)
                let said = str_arg(args, &["day"]);
                let days = |at: NaiveDate| match said {
                    Some("weekend") => weekend(at),
                    Some("week") => (0..7).map(|ahead| at + ChronoDuration::days(ahead)).collect(),
                    Some("next week") => (0..7).map(|ahead| at + ChronoDuration::days(7 - i64::from(at.weekday().num_days_from_monday()) + ahead)).collect(),
                    Some("today" | "tomorrow") => day.map(|day| day + (at - today)).into_iter().collect(),
                    _ => day.into_iter().collect::<Vec<_>>(),
                };
                let ahead = days(today).last().map_or(0, |last| (*last - today).num_days()) + i64::from(place.is_some());
                let (current, hourly) = fetch_weather(engine.http(), lat, lon, ahead).await.map(|(current, hourly)| (CurrentWeather { place, ..current }, hourly))?;
                let now = if current.place.is_some() { current.time } else { Local::now().naive_local() };
                let days = Some(days(now.date())).filter(|days| !days.is_empty()).unwrap_or_else(|| vec![now.date()]);
                if let Some(week @ ("week" | "next week")) = said {
                    return over_days(ask, if week == "week" { "over the next seven days" } else { week }, current.place.as_deref(), now, &days, &hourly).ok_or_else(|| "The forecast doesn't reach that far, Sir.".into());
                }
                let lines: Option<Vec<String>> = days.iter().map(|day| answer((ask, str_arg(args, &["tense"])), now, *day, str_arg(args, &["part"]), &current, &hourly)).collect();
                // (Both days of a weekend: he says "Sir" once.)
                let told = |lines: Vec<String>| lines.iter().enumerate().map(|(i, line)| if i == 0 { line.clone() } else { line.replace(", Sir", "") }).collect::<Vec<_>>().join(" ");
                let over = days == [now.date()] && str_arg(args, &["part"]).and_then(|part| part.parse::<u32>().ok()).is_some_and(|hour| hour < now.hour());
                return lines.map(told).ok_or_else(|| if over { "That hour is over, Sir." } else { "The forecast doesn't reach that day, Sir." }.into());
            }
            let report = weather_report(tools, hours, day).await?;
            Ok(report.text)
        }
        "find_nearby_places_or_route" => {
            if let Some(to) = str_arg(args, &["drive_to"]) {
                return drive(tools, str_arg(args, &["from"]), to).await;
            }
            let query = str_arg(args, &["query", "place", "destination"]).unwrap_or("where am i");
            let radius = args.get("radius_meters").and_then(|v| v.as_f64().or_else(|| v.as_str()?.parse().ok())).unwrap_or(3000.0);
            nearby(tools, query, radius).await
        }
        "manage_location_settings" => settings_tool(tools, args).await,
        other => Err(format!("Unknown location tool '{other}'.")),
    }
}

async fn settings_tool(tools: &ToolContext, args: &Value) -> Result<String, String> {
    let action = str_arg(args, &["action"]).unwrap_or("status").to_lowercase();
    let value = str_arg(args, &["value", "playlist", "protocol", "name"]).unwrap_or("").to_string();
    let engine = &tools.stark.location;
    match action.as_str() {
        "set_home_here" | "set_school_here" => {
            let fix = engine.phone_fix().ok_or("I have no live GPS fix from your phone yet, Sir; open the satellite on it first.")?;
            let label = engine.reverse_geocode(fix.lat, fix.lon).await.unwrap_or_default();
            let home = action == "set_home_here";
            tools.config.update(|c| {
                if home {
                    c.location.home_lat = Some(fix.lat);
                    c.location.home_lon = Some(fix.lon);
                    c.location.home_label = label.clone();
                } else {
                    c.location.school_lat = Some(fix.lat);
                    c.location.school_lon = Some(fix.lon);
                    c.location.school_label = label.clone();
                }
            });
            Ok(format!("{} set to your current position ({:.5}, {:.5}{}).", if home { "Home" } else { "School" }, fix.lat, fix.lon, if label.is_empty() { String::new() } else { format!(", {label}") }))
        }
        "set_home" | "set_school" => {
            let address = str_arg(args, &["address", "value", "place"]).ok_or("Which address?")?;
            // (With its coordinates: the home he found himself and Sir said yes to.)
            let (lat, lon, label) = match (args["lat"].as_f64(), args["lon"].as_f64()) {
                (Some(lat), Some(lon)) => (lat, lon, address.to_string()),
                _ => engine.geocode(address, None).await?,
            };
            let home = action == "set_home";
            tools.config.update(|c| {
                if home {
                    c.location.home_lat = Some(lat);
                    c.location.home_lon = Some(lon);
                    c.location.home_label = label.clone();
                } else {
                    c.location.school_lat = Some(lat);
                    c.location.school_lon = Some(lon);
                    c.location.school_label = label.clone();
                }
            });
            Ok(format!("{} set to {label} ({lat:.5}, {lon:.5}).", if home { "Home" } else { "School" }))
        }
        "geofence_on" | "geofence_off" => {
            let on = action == "geofence_on";
            tools.config.update(|c| c.location.geofence_enabled = on);
            let home = tools.config.read(|c| c.location.home_lat.is_some());
            Ok(format!("Home geofence {}.{}", if on { "on" } else { "off" }, if on && !home { " It starts once I know your home address." } else { "" }))
        }
        "set_arrival_playlist" => {
            tools.config.update(|c| c.location.arrival_playlist = value.clone());
            Ok(if value.is_empty() { "No playlist on arrival any more.".into() } else { format!("When you get home I'll start '{value}'.") })
        }
        "set_arrival_protocol" => {
            tools.config.update(|c| c.location.arrival_protocol = value.clone());
            Ok(if value.is_empty() { "No protocol on arrival any more.".into() } else { format!("When you get home I'll engage the {value} protocol.") })
        }
        "satellite" => {
            if crate::gui::windows_supported() {
                crate::gui::open_integrations(Some(crate::stark::QUICK_CONNECTIONS));
            }
            Ok(format!("The mobile satellite is at {} — the QR code is in Quick Connections.", crate::satellite::pairing_url(&tools.config)))
        }
        _ => {
            let cfg = tools.config.read(|c| c.location.clone());
            let fix = engine.phone_fix();
            Ok(format!(
                "Phone GPS: {}. Home: {}. School: {}. Geofence: {} (arrive < {:.0} m, leave > {:.0} m; on arrival: {}). IP fallback: {}.",
                fix.map(|f| format!("{:.5}, {:.5} ±{:.0} m", f.lat, f.lon, f.accuracy_m)).unwrap_or_else(|| "no live fix".into()),
                match (cfg.home_lat, cfg.home_lon) {
                    (Some(a), Some(b)) => format!("{a:.5}, {b:.5} {}", cfg.home_label),
                    _ => "not set".into(),
                },
                match (cfg.school_lat, cfg.school_lon) {
                    (Some(a), Some(b)) => format!("{a:.5}, {b:.5} {}", cfg.school_label),
                    _ => "not set".into(),
                },
                if cfg.geofence_enabled { "on" } else { "off" },
                cfg.geofence_arrive_m,
                cfg.geofence_leave_m,
                [
                    cfg.arrival_wake_hud.then_some("wake the HUD".to_string()),
                    (!cfg.arrival_playlist.is_empty()).then(|| format!("play {}", cfg.arrival_playlist)),
                    (!cfg.arrival_protocol.is_empty()).then(|| format!("engage {}", cfg.arrival_protocol)),
                    cfg.arrival_greeting.then_some("greet you".to_string()),
                ]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(", "),
                if cfg.ip_fallback { "on" } else { "off" }
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-11-16: the briefing said the district the weather service found nearest. Home is
    /// named by its town, without the region after a slash; a district only where no town is.
    #[test]
    fn home_is_named_by_its_town_not_a_district() {
        let district = json!({"suburb": "Nordviertel", "village": "Kleindorf", "town": "Musterstadt/Schwarzwald", "county": "Musterkreis"});
        assert_eq!(town_of(&district).as_deref(), Some("Musterstadt"));
        assert_eq!(town_of(&json!({"city": "Berlin", "suburb": "Mitte"})).as_deref(), Some("Berlin"));
        assert_eq!(town_of(&json!({"village": "Kleindorf"})).as_deref(), Some("Kleindorf"));
        assert_eq!(town_of(&json!({"suburb": "Mitte"})), None, "a district alone names no town");
    }

    /// Berlin on midsummer's day (CEST) and in midwinter (CET), against the almanac's times
    /// within three minutes; the polar night has none.
    #[test]
    fn sunrise_and_sunset_are_worked_out_offline() {
        let at = |h: u32, m: u32| chrono::NaiveTime::from_hms_opt(h, m, 0).unwrap();
        let near = |a: chrono::NaiveTime, b: chrono::NaiveTime| (a - b).num_minutes().abs() <= 3;
        let (rise, set) = sun_times(52.52, 13.405, NaiveDate::from_ymd_opt(2026, 6, 21).unwrap(), 120).unwrap();
        assert!(near(rise, at(4, 43)) && near(set, at(21, 33)), "{rise} {set}");
        let (rise, set) = sun_times(52.52, 13.405, NaiveDate::from_ymd_opt(2026, 12, 21).unwrap(), 60).unwrap();
        assert!(near(rise, at(8, 15)) && near(set, at(15, 54)), "{rise} {set}");
        assert_eq!(sun_times(78.2, 15.6, NaiveDate::from_ymd_opt(2026, 12, 21).unwrap(), 60), None);
    }

    #[test]
    fn he_tells_when_it_gets_dark() {
        let time = |h, m| chrono::NaiveTime::from_hms_opt(h, m, 0).unwrap();
        let day = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
        let at = |h, m| day.and_time(time(h, m));
        let sun = |_: NaiveDate, zenith: f64| Some(if zenith > 91. { (time(7, 35), time(17, 5)) } else { (time(8, 12), time(16, 28)) });
        for (now, light, tomorrow, said) in [
            (at(12, 0), false, Some(false), "It gets dark at about 5 past 5 PM, Sir. The sun sets at 4:28 PM."),
            (at(16, 40), false, Some(false), "It gets dark at about 5 past 5 PM, Sir."),
            (at(20, 0), false, Some(false), "It is dark already, Sir, since about 5 past 5 PM."),
            (at(20, 0), true, Some(false), "It gets light tomorrow at about 7:35 AM, Sir."),
            (at(6, 0), true, Some(false), "It gets light at about 7:35 AM, Sir. The sun rises at 8:12 AM."),
            (at(12, 0), false, Some(true), "It gets dark tomorrow at about 5 past 5 PM, Sir."),
            (at(12, 0), false, None, "Not yet, Sir. It gets dark at about 5 past 5 PM. The sun sets at 4:28 PM."),
            (at(20, 0), false, None, "It is, Sir, since about 5 past 5 PM."),
            (at(6, 0), false, None, "It is, Sir. It gets light at about 7:35 AM. The sun rises at 8:12 AM."),
            (at(12, 0), true, None, "It is, Sir. It gets dark at about 5 past 5 PM. The sun sets at 4:28 PM."),
            (at(20, 0), true, None, "No, Sir. It gets light tomorrow at about 7:35 AM."),
        ] {
            let said = said.replace("5 past 5 PM", &crate::briefing::spoken_clock(time(17, 5))).replace("4:28 PM", &crate::briefing::spoken_clock(time(16, 28))).replace("7:35 AM", &crate::briefing::spoken_clock(time(7, 35))).replace("8:12 AM", &crate::briefing::spoken_clock(time(8, 12)));
            assert_eq!(dusk_said(now, light, tomorrow, sun), said, "{now} {light} {tomorrow:?}");
        }
        assert_eq!(dusk_said(at(12, 0), false, Some(false), |_, _| None), "It doesn't get dark at your home these days, Sir.");
    }

    /// "When does the sun set?": today's while it is to come (and how long until then), else
    /// tomorrow's; tomorrow's when asked for.
    #[test]
    fn the_sun_is_told_for_today_or_tomorrow() {
        let t = |h: u32, m: u32| chrono::NaiveTime::from_hms_opt(h, m, 0).unwrap();
        let fixed = |_: NaiveDate| Some((t(8, 5), t(15, 56)));
        let now = |h: u32, m: u32| NaiveDate::from_ymd_opt(2026, 12, 3).unwrap().and_time(t(h, m));
        assert_eq!(sun_said(now(13, 46), false, false, fixed), "The sun sets at 15:56, Sir: in 2 hours and 10 minutes.");
        assert_eq!(sun_said(now(7, 0), true, false, fixed), "The sun rises at 8:05, Sir: in 1 hour and 5 minutes.");
        assert_eq!(sun_said(now(18, 0), false, false, fixed), "The sun set at 15:56 today, Sir; tomorrow it sets at 15:56.");
        assert_eq!(sun_said(now(6, 0), true, true, fixed), "The sun rises tomorrow at 8:05, Sir.");
        assert_eq!(sun_said(now(12, 0), true, false, |_| None), "The sun doesn't rise at your home these days, Sir.");
    }

    #[test]
    fn landmarks_lose_their_article_places_keep_it() {
        assert_eq!(without_article("the Eiffel Tower"), "Eiffel Tower");
        assert_eq!(without_article("The white house"), "white house");
        assert_eq!(without_article("the Hague"), "the Hague");
        assert_eq!(without_article("the Netherlands"), "the Netherlands");
        assert_eq!(without_article("Brandenburger Tor"), "Brandenburger Tor");
        assert_eq!(without_article("theatre district"), "theatre district");
    }

    #[test]
    fn geometry_and_wording() {
        let d = haversine_m(48.3400, 7.8700, 48.3490, 7.8700);
        assert!((d - 1000.8).abs() < 5.0, "{d}");
        assert_eq!(bearing(48.0, 7.0, 49.0, 7.0), "north");
        assert_eq!(spoken_distance(432.0), "430 m");
        assert_eq!(spoken_distance(2500.0), "2.5 km");
        assert_eq!(weather_code_text(63), "rain");
        assert_eq!(minutes_text(1500.0), "25 minutes");
    }

    #[test]
    fn the_weather_in_his_own_words() {
        let at = |day: u32, hour: u32| NaiveDate::from_ymd_opt(2026, 1, day).unwrap().and_hms_opt(hour, 0, 0).unwrap();
        let hours = |wet: &[(u32, u32, f64, i64)]| -> Vec<HourWeather> {
            (5..=6).flat_map(|day| (0..24).map(move |hour| (day, hour))).map(|(day, hour)| {
                let (chance, code) = wet.iter().find(|w| (w.0, w.1) == (day, hour)).map_or((10., 3), |w| (w.2, w.3));
                HourWeather { time: at(day, hour), temperature: if day == 5 { hour as f64 / 4. } else { -2. }, precip_probability: chance, code, ..Default::default() }
            }).collect()
        };
        let now = at(5, 12);
        let cold = CurrentWeather { temperature: 3., apparent: -1., code: 3, ..Default::default() };
        let said = |ask: &str, day: u32, part: Option<&str>, hours: &[HourWeather]| answer((ask, None), now, at(day, 0).date(), part, &cold, hours);
        let today = |ask: &str, tense: &str, hours: &[HourWeather]| answer((ask, Some(tense)), now, at(5, 0).date(), None, &cold, hours);
        let (dry, wet) = (hours(&[]), hours(&[(5, 15, 80., 63), (5, 16, 90., 63), (6, 8, 40., 71), (6, 9, 60., 73)]));
        for (line, wanted) in [
            (said("weather", 5, None, &dry), "It's 3 degrees and overcast outside, Sir. Up to 6 today, and it should stay dry."),
            (said("weather", 5, None, &wet), "It's 3 degrees and overcast outside, Sir. Up to 6 today, with rain most likely from about 15 o'clock."),
            (said("weather", 6, None, &wet), "About minus 2 degrees tomorrow and overcast, Sir, with snow most likely from about 9 o'clock."),
            (said("rain", 5, None, &wet), "Yes, Sir, today from about 15 o'clock, at 90 percent."),
            (said("rain", 5, Some("evening"), &wet), "No, Sir, it should stay dry this evening."),
            (said("rain", 5, Some("16"), &wet), "Most likely, Sir: 90 percent at 16:00."),
            (said("rain", 6, Some("16"), &wet), "No, Sir, it should stay dry tomorrow at 16:00."),
            (said("weather", 6, Some("9"), &wet), "About minus 2 degrees tomorrow at 9:00 with snow, Sir, with snow most likely."),
            (said("temperature", 5, Some("20"), &dry), "About 5 degrees at 20:00, Sir."),
            (said("rain", 6, Some("morning"), &hours(&[(6, 8, 40., 61)])), "It might, Sir: 40 percent tomorrow morning, around 8 o'clock."),
            (said("snow", 6, None, &wet), "Yes, Sir, tomorrow from about 8 o'clock."),
            (said("snow", 5, None, &wet), "No, Sir, no snow today."),
            (said("temperature", 5, None, &dry), "It's 3 degrees outside and feels like minus 1, Sir."),
            (said("temperature", 6, None, &dry), "About minus 2 degrees tomorrow, Sir."),
            (today("temperature", "later", &dry), "3 to 6 degrees today, Sir."),
            (today("rain", "now", &wet), "Not right now, Sir, but from about 15 o'clock, at 90 percent."),
            (today("rain", "now", &hours(&[(5, 12, 90., 63)])), "Not right now, Sir, but it might: 90 percent, around 12 o'clock."),
            (today("rain", "now", &dry), "No, Sir, it should stay dry today."),
            (today("snow", "now", &hours(&[(5, 18, 60., 71)])), "Not right now, Sir, but from about 18 o'clock."),
        ] {
            assert_eq!(line.as_deref(), Some(wanted));
        }
        assert_eq!(said("weather", 9, None, &dry), None, "beyond the forecast");
        let raining = CurrentWeather { code: 63, ..cold.clone() };
        for tense in [None, Some("now")] {
            assert_eq!(answer(("rain", tense), at(5, 15), at(5, 0).date(), None, &raining, &wet).as_deref(), Some("It's raining right now, Sir, until about 17 o'clock."));
        }
        assert_eq!(answer(("weather", None), at(5, 23), at(5, 0).date(), None, &cold, &dry).as_deref(), Some("It's 3 degrees and overcast outside, Sir. Up to 6 today, and it should stay dry."), "late in the evening the night counts");
        // Somewhere else, and the wind.
        let rome = CurrentWeather { place: Some("in Rome".into()), wind_kmh: 12., gusts_kmh: 33., humidity: 71., ..cold.clone() };
        let rome = |ask: &str, day: u32| answer((ask, None), now, at(day, 0).date(), None, &rome, &wet).unwrap();
        assert_eq!(rome("weather", 5), "It's 3 degrees and overcast in Rome, Sir. Up to 6 today, with rain most likely from about 15 o'clock.");
        assert_eq!(rome("rain", 6), "Yes, Sir, tomorrow in Rome from about 9 o'clock, at 60 percent.");
        assert_eq!(rome("wind", 5), "A bit of wind in Rome, Sir: 12 kilometres an hour, with gusts of 33.");
        assert_eq!(rome("wind", 6), "Hardly any wind tomorrow in Rome, Sir: up to 0 kilometres an hour, with gusts of up to 0.");
        assert_eq!(rome("humidity", 5), "The air in Rome is at 71 percent humidity, Sir.");
        // The sky, a storm and the sun.
        let sunny = |chances: &[(u32, u32, f64, i64)]| (5..=6).flat_map(|day| (0..24).map(move |hour| (day, hour))).map(|(day, hour)| HourWeather { time: at(day, hour), code: chances.iter().find(|c| (c.0, c.1) == (day, hour)).map_or(0, |c| c.3), gusts_kmh: if day == 6 { 58. } else { 20. }, uv: if (day, hour) == (6, 13) { 6.2 } else { 0.4 }, ..Default::default() }).collect::<Vec<_>>();
        let sun = sunny(&[(5, 17, 0., 95)]);
        for (line, wanted) in [
            (said("sunny", 5, None, &sun), "No, Sir: overcast outside."),
            (said("cloudy", 5, None, &sun), "Yes, Sir: overcast outside."),
            (said("sunny", 6, None, &sun), "Yes, Sir, tomorrow: mostly a clear sky."),
            (said("cloudy", 6, None, &sun), "No, Sir: mostly a clear sky tomorrow."),
            (said("storm", 5, None, &sun), "Yes, Sir, a thunderstorm today from about 17 o'clock."),
            (said("storm", 6, None, &sun), "No storm tomorrow, Sir, but it gets windy: gusts of up to 58 kilometres an hour."),
            (said("storm", 5, None, &dry), "No, Sir, no storm today."),
            (said("uv", 6, None, &sun), "The UV index gets up to 6 tomorrow, around 13 o'clock, Sir: sun cream is a good idea."),
            (said("uv", 5, None, &sun), "Next to no sun today, Sir: no sun cream needed."),
        ] {
            assert_eq!(line.as_deref(), Some(wanted));
        }
        let night = CurrentWeather { dark: true, code: 0, ..Default::default() };
        assert_eq!(answer(("sunny", None), now, at(5, 0).date(), None, &night, &dry).as_deref(), Some("The sun is down, Sir: a clear sky outside."));
        // The days of a week in one sentence.
        let days: Vec<NaiveDate> = (5..=11).map(|day| at(day, 0).date()).collect();
        let week = |wet: &[(u32, i64)]| -> Vec<HourWeather> {
            (5..=11).flat_map(|day| (0..24).map(move |hour| (day, hour))).map(|(day, hour)| {
                let code = wet.iter().find(|w| w.0 == day && hour == 14).map(|w| w.1);
                HourWeather { time: at(day, hour), temperature: f64::from(day) - 6., precip_probability: if code.is_some() { 80. } else { 5. }, code: code.unwrap_or(1), ..Default::default() }
            }).collect()
        };
        let over = |ask: &str, wet: &[(u32, i64)]| over_days(ask, "this week", None, now, &days, &week(wet)).unwrap();
        for (line, wanted) in [
            (over("storm", &[(8, 95)]), "Yes, Sir: on Thursday."),
            (over("storm", &[(8, 63)]), "No, Sir, no storm this week."),
            (over("sunny", &[]), "Yes, Sir, every day."),
            (over("cloudy", &[]), "No, Sir, no overcast day this week."),
            (over("foggy", &[(8, 45)]), "Yes, Sir: on Thursday."),
            (over("uv", &[]), "Next to no sun this week, Sir: no sun cream needed."),
            (over("weather", &[]), "Minus 1 to 5 degrees this week, Sir, and it should stay dry."),
            (over("weather", &[(5, 61), (6, 61), (8, 63)]), "Minus 1 to 5 degrees this week, Sir, with rain today, tomorrow and on Thursday."),
            (over("rain", &[(8, 63), (9, 63)]), "Yes, Sir: on Thursday and Friday."),
            (over("rain", &[]), "No, Sir, it should stay dry this week."),
            (over("snow", &[(8, 63)]), "No, Sir, no snow this week."),
            (over("snow", &[(8, 73)]), "Yes, Sir: on Thursday."),
            (over("temperature", &[]), "Minus 1 to 5 degrees this week, Sir: coldest today, warmest on Sunday."),
        ] {
            assert_eq!(line, wanted);
        }
    }

    #[test]
    fn location_questions_go_to_the_right_tool() {
        assert_eq!(upfront("How is the weather for riding my motorcycle right now and later today?").map(|t| t.0), Some("check_ride_and_commute_status"));
        // ("Nächste" is as often one of time.)
        assert!(["Wo ist die nächste Tankstelle?", "Wie komme ich hier zu einer Apotheke in der Nähe?", "Wo ist der nächste Wochenmarkt?"].iter().all(|said| near_him(said)));
        assert!(["Was ist die nächste Veranstaltung?", "Lösche die nächste Erinnerung", "Wann kommt die nächste Folge?", "nächste", "Bis zum nächste Mal"].iter().all(|said| !near_him(said)));
        // (2026-12-24: every weather question waited for the model, though the numbers say it.)
        let tense = |said: &str| plain_question(said).unwrap()["tense"].as_str().unwrap_or("").to_string();
        assert_eq!(["Is it raining?", "Regnet es?", "Is it raining today?", "How hot will it be today?", "Wie warm wird es?", "How cold is it?", "Will it rain?"].map(tense), ["now", "now", "", "later", "later", "", ""]);
        let plain = |said: &str| plain_question(said).map(|a| ["ask", "day", "part"].map(|key| a[key].as_str().unwrap_or("").to_string()));
        // ("Will it snow on New Year's Eve?" and "… for New Year's?", within reach of the forecast.)
        let (today, eve) = (Local::now().date_naive(), crate::sums::feast("new years eve", Local::now().year()).unwrap().1);
        // (By night tomorrow is the day that comes.)
        let tomorrow = if crate::pim::is_tomorrow(today + ChronoDuration::days(1), Local::now().naive_local()) { "tomorrow" } else { "today" };
        let named = |asked: [&str; 3]| Some(asked.map(|word| if word == "tomorrow" { tomorrow } else { word }.to_string()));
        if (0..=14).contains(&(eve - today).num_days()) {
            for said in ["Will it snow on New Year's Eve?", "Will there be snow for New Year's Eve?", "Will it be cold on Silvester?"] {
                assert_eq!(plain(said).map(|told| told[1].clone()), Some(eve.to_string()), "{said}: {:?}", plain_question(said));
                assert!(crate::brain::fast_as_said(said).is_some(), "{said}");
            }
        }
        for (said, asked) in [
            ("What's the weather?", ["weather", "", ""]),
            ("How's the weather tomorrow?", ["weather", "tomorrow", ""]),
            ("What is the weather going to be like tomorrow?", ["weather", "tomorrow", ""]),
            ("What's the weather like today", ["weather", "today", ""]),
            ("Wie wird das Wetter morgen?", ["weather", "tomorrow", ""]),
            ("Will it rain this evening?", ["rain", "", "evening"]),
            ("Is it going to rain tomorrow afternoon?", ["rain", "tomorrow", "afternoon"]),
            ("Tell me if it rains tomorrow", ["rain", "tomorrow", ""]),
            ("Let me know whether it's going to snow tomorrow.", ["snow", "tomorrow", ""]),
            ("Is it going to snow tonight?", ["snow", "today", "tonight"]),
            ("How cold is it outside right now?", ["temperature", "", ""]),
            ("Wie kalt ist es draußen?", ["temperature", "", ""]),
            ("Is it cold outside?", ["temperature", "", ""]),
            ("How hot does it get today?", ["temperature", "today", ""]),
            ("What will the temperature be tomorrow?", ["temperature", "tomorrow", ""]),
            ("Will it be windy tomorrow?", ["wind", "tomorrow", ""]),
            ("How windy is it?", ["wind", "", ""]),
            ("Wird es morgen windig?", ["wind", "tomorrow", ""]),
            ("What's the humidity right now?", ["humidity", "", ""]),
            ("Is it going to snow this weekend?", ["snow", "weekend", ""]),
            ("Wie wird das Wetter am Wochenende?", ["weather", "weekend", ""]),
            ("What's the weather this week?", ["weather", "week", ""]),
            ("Give me the 7 day forecast", ["weather", "week", ""]),
            ("What's the weather like for the next few days?", ["weather", "week", ""]),
            ("Will it rain next week?", ["rain", "next week", ""]),
            ("Is there rain in the forecast for next week?", ["rain", "next week", ""]),
            ("Will there be any rain tomorrow?", ["rain", "tomorrow", ""]),
            ("Gibt es nächste Woche Regen?", ["rain", "next week", ""]),
            ("Wie wird das Wetter nächste Woche?", ["weather", "next week", ""]),
            ("Wie wird das Wetter diese Woche?", ["weather", "week", ""]),
            ("What's it like outside?", ["weather", "", ""]),
            ("How is it outside today?", ["weather", "today", ""]),
            ("Will it be nice tomorrow?", ["weather", "tomorrow", ""]),
            ("Is it sunny outside?", ["sunny", "", ""]),
            ("Will it be cloudy tomorrow morning?", ["cloudy", "tomorrow", "morning"]),
            ("Scheint morgen die Sonne?", ["sunny", "tomorrow", ""]),
            ("Will there be a thunderstorm tonight?", ["storm", "today", "tonight"]),
            ("Are storms likely today?", ["storm", "today", ""]),
            ("What's the UV index?", ["uv", "", ""]),
            ("Will I need sunscreen this afternoon?", ["uv", "", "afternoon"]),
            ("What's the high today?", ["temperature", "today", ""]),
            ("How many degrees is it outside?", ["temperature", "", ""]),
            ("Will it be rainy tomorrow?", ["rain", "tomorrow", ""]),
            ("What's today's weather?", ["weather", "today", ""]),
            ("What's the forecast for the next three days?", ["weather", "week", ""]),
        ] {
            assert_eq!(plain(said), named(asked), "{said}");
        }
        let tuesday = plain_question("Will it rain on Tuesday next week?").and_then(|args| args["day"].as_str()?.parse::<NaiveDate>().ok()).expect("a day");
        let today = Local::now().date_naive();
        assert_eq!((tuesday - today).num_days(), 8 - i64::from(today.weekday().num_days_from_monday()));
        for (said, hour) in [("Is it going to rain at one pm?", "13"), ("What's the weather at 8 tonight?", "20"), ("How cold will it be tomorrow at three?", "15"), ("Will it rain in Berlin at 5 pm?", "17")] {
            let args = plain_question(said).unwrap_or_else(|| panic!("{said}"));
            assert_eq!((args["part"].as_str(), args["place"].is_null()), (Some(hour), !said.contains("Berlin")), "{said}: {args}");
        }
        // Somewhere else: that place's numbers.
        let there = |said: &str| plain_question(said).map(|a| ["ask", "place", "day"].map(|key| a[key].as_str().unwrap_or("").to_string()));
        for (said, asked) in [
            ("What's the weather in Berlin?", ["weather", "Berlin", ""]),
            ("weather in berlin", ["weather", "Berlin", ""]),
            ("Will it rain in New York tomorrow?", ["rain", "New York", "tomorrow"]),
            ("What's the weather tomorrow in Rome?", ["weather", "Rome", "tomorrow"]),
            ("What's the forecast for tomorrow in Rome?", ["weather", "Rome", "tomorrow"]),
            ("How warm is it in Rome right now?", ["temperature", "Rome", ""]),
            ("Wie ist das Wetter in Hamburg?", ["weather", "Hamburg", ""]),
            ("What's the weather like this weekend in Rome?", ["weather", "Rome", "weekend"]),
            ("What's the weather at home?", ["weather", "", ""]),
            ("What's the weather in Frankfurt am Main tomorrow?", ["weather", "Frankfurt am Main", "tomorrow"]),
            ("Do I need an umbrella in Stuttgart tomorrow?", ["rain", "Stuttgart", "tomorrow"]),
            ("Should I take an umbrella to Berlin?", ["rain", "Berlin", ""]),
            ("What should I wear in Hamburg tomorrow?", ["weather", "Hamburg", "tomorrow"]),
            ("Wird es morgen in Berlin regnen?", ["rain", "Berlin", "tomorrow"]),
            ("Brauche ich morgen in Frankfurt am Main eine Jacke?", ["weather", "Frankfurt am Main", "tomorrow"]),
            ("Wird es in Berlin morgen regnen?", ["rain", "Berlin", "tomorrow"]),
            ("Brauche ich in Berlin am Wochenende eine Jacke?", ["weather", "Berlin", "weekend"]),
            ("What's the weather in the Netherlands?", ["weather", "Netherlands", ""]),
            ("What's today's weather for Berlin?", ["weather", "Berlin", "today"]),
        ] {
            assert_eq!(there(said), named(asked), "{said}");
        }
        for (today, left) in [((2026, 12, 24), 2), ((2026, 12, 26), 2), ((2026, 12, 27), 1), ((2026, 12, 28), 2)] {
            let days = weekend(NaiveDate::from_ymd_opt(today.0, today.1, today.2).unwrap());
            assert!(days.len() == left && days.iter().all(|d| matches!(d.weekday(), chrono::Weekday::Sat | chrono::Weekday::Sun)), "{days:?}");
        }
        for other in ["How hot is it in my room?", "What's the temperature in the server room?", "What's the temperature?", "Do I need an umbrella?", "What's the temperature of my CPU?", "How is the weather for riding my motorcycle?", "Will it rain in the next hour?", "Will it rain in two hours?", "Will it rain in half an hour?", "Will it be cold at night?", "Will it rain in Rome soon?",
            "Wie wird das Wetter in Berlin übermorgen?", "Weather in Berlin yesterday", "What's the weather at work?", "Wie warm ist es in der Küche?", "What was the weather yesterday?", "It rained all day yesterday."] {
            assert_eq!(plain(other), None, "{other}");
        }
        assert_eq!(upfront("When do I need to leave for school tomorrow?").unwrap().1["day"], tomorrow);
        assert_eq!(upfront("Will it rain later?").map(|t| t.0), Some("get_precise_location_weather"));
        // The day he names, not "tomorrow" out of "the day after tomorrow".
        let today = Local::now().date_naive();
        let on = |said: &str| upfront(said).unwrap().1["day"].as_str().map(str::to_string);
        let in_two = Some(crate::pim::parse_day("day after tomorrow", today).unwrap().to_string());
        assert_eq!(on("Will it rain the day after tomorrow?"), in_two);
        assert_eq!(on("Wie wird das Wetter übermorgen?"), in_two);
        assert_eq!(on("Will it rain tomorrow? I want to go out."), Some(tomorrow.into()));
        assert_eq!(on("Wie wird das Wetter heute Morgen?"), Some("today".into()));
        assert_eq!(on("What's the weather like?"), None);
        let saturday = on("Will it rain on Saturday?").unwrap();
        assert!(saturday == "tomorrow" || saturday.parse::<NaiveDate>().is_ok_and(|d| d.weekday() == chrono::Weekday::Sat && d > today && d <= today + ChronoDuration::days(7)), "{saturday}");
        assert_eq!(upfront("What's the weather in Berlin?"), None, "a named city goes to the web search");
        assert_eq!(upfront("Where is the nearest gas station?").map(|t| t.0), Some("find_nearby_places_or_route"));
        for (said, from, to) in [
            ("How long does it take to drive from Berlin to Munich?", Some("Berlin"), "Munich"),
            ("How long is the drive to Hamburg?", None, "Hamburg"),
            ("How long would it take me to drive to Hamburg?", None, "Hamburg"),
            ("What's the driving time between Paris and Rome?", Some("Paris"), "Rome"),
            ("Wie lange fährt man von Hamburg nach Berlin?", Some("Hamburg"), "Berlin"),
            ("Wie lange fährt man mit dem Auto nach Berlin?", None, "Berlin"),
            ("How long does it take to drive to Berlin from Hamburg?", Some("Hamburg"), "Berlin"),
            ("How long does it take to drive to Berlin tomorrow?", None, "Berlin"),
            ("How long does it take to drive to Hamburg from here?", None, "Hamburg"),
            ("How long does it take to drive from home to Munich?", Some("home"), "Munich"),
            ("Wie lange fahre ich nach Hause?", None, "home"),
            ("How long does it take to drive to work?", None, "work"),
            ("Wie lange fahre ich zur Arbeit?", None, "work"),
        ] {
            let args = drive_asked(said).unwrap_or_default();
            assert_eq!((args["from"].as_str(), args["drive_to"].as_str()), (from, Some(to)), "{said}");
        }
        for other in ["How long does it take to boil an egg?", "How far is Paris?", "How long does it take to drive to school?", "Wie lange fahre ich zur Schule?", "How long do I have to drive?", "How long does it take to fly from London to New York?"] {
            assert_eq!(drive_asked(other), None, "{other}");
        }
        assert_eq!(drive_told(Some("Berlin"), "Munich", 20_930., 584_730.), "About 5 hours and 50 minutes without traffic, Sir: 585 kilometres from Berlin to Munich.");
        assert_eq!(drive_told(None, "Hamburg", 1_490., 8_430.), "About 25 minutes without traffic, Sir: 8.4 kilometres to Hamburg.");
        assert_eq!(upfront("Open Spotify"), None);
        assert_eq!(upfront("What's my CPU temperature?"), None);
        assert_eq!(upfront("How far is the moon?"), None);
        assert_eq!(poi_filter("nächste Tankstelle").map(|p| p.1), Some("fuel"));
        assert!(ROUTE.captures("how far is it to Freiburg").is_some());
    }

    #[test]
    fn geofence_fires_once_on_arrival() {
        let engine = LocationEngine::new();
        let graph = ContextGraph::new();
        let (tx, mut rx) = broadcast::channel(8);
        let cfg = LocationSettings { home_lat: Some(48.0), home_lon: Some(7.0), ..LocationSettings::default() };
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let sample = |lat: f64| PhoneSample { latitude: lat, longitude: 7.0, accuracy: Some(10.0), altitude: None, speed: None, heading: None, };
            // Fixes come with an address already cached so no lookup is spawned.
            for lat in [48.02, 48.0005, 48.0004] {
                engine.inner.addresses.lock().unwrap_or_else(|e| e.into_inner()).insert(((lat * 1000.0_f64).round() as i64, 7000), "test".into());
                engine.update_from_phone(sample(lat), &cfg, &graph, &tx);
            }
        });
        let mut arrivals = 0;
        while let Ok(ev) = rx.try_recv() {
            if matches!(ev, StarkEvent::Arrived { .. }) {
                arrivals += 1;
            }
        }
        assert_eq!(arrivals, 1);
        assert!(graph.location().is_some());
    }
}
