//! "Let's play guess the place" (2027-01-02): a well-known spot of the Earth from above, without its name. Sir names a town, a land or the
//! thing itself, and hears how far off he is; five of them make a game.

use crate::pattern::{re, Regex};
use crate::tools::ToolContext;
use eframe::egui::ColorImage;
use serde_json::{json, Value};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

pub const TOOL: &str = "place_game";
const ROUNDS: usize = 5;
/// So long without a guess, and the game is over.
const WAITS: Duration = Duration::from_secs(15 * 60);

/// What it is, its town, its land, the part of the world, where it lies, and how near one looks (a map's zoom).
type Place = (&'static str, &'static str, &'static str, &'static str, f64, f64, u8);
const PLACES: [Place; 42] = [
    ("the Eiffel Tower", "Paris", "France", "Europe", 48.8584, 2.2945, 16), ("the Colosseum", "Rome", "Italy", "Europe", 41.8902, 12.4922, 17),
    ("the Pyramids", "Giza", "Egypt", "Africa", 29.9780, 31.1330, 15), ("the Opera House", "Sydney", "Australia", "Oceania", -33.8568, 151.2153, 16),
    ("the Golden Gate Bridge", "San Francisco", "United States", "North America", 37.8199, -122.4783, 14), ("Central Park", "New York", "United States", "North America", 40.7829, -73.9654, 13),
    ("the Palm Jumeirah", "Dubai", "United Arab Emirates", "Asia", 25.1180, 55.1350, 13), ("the canals", "Venice", "Italy", "Europe", 45.4343, 12.3350, 14),
    ("the Statue of Liberty", "New York", "United States", "North America", 40.6892, -74.0445, 17), ("the Taj Mahal", "Agra", "India", "Asia", 27.1751, 78.0421, 17),
    ("Christ the Redeemer", "Rio de Janeiro", "Brazil", "South America", -22.9519, -43.2105, 15), ("Uluru", "Alice Springs", "Australia", "Oceania", -25.3444, 131.0369, 14),
    ("the Grand Canyon", "Flagstaff", "United States", "North America", 36.1069, -112.1129, 13), ("Niagara Falls", "Niagara Falls", "Canada", "North America", 43.0799, -79.0747, 15),
    ("Mount Fuji", "Fujinomiya", "Japan", "Asia", 35.3606, 138.7274, 13), ("Santorini", "Thira", "Greece", "Europe", 36.4060, 25.4010, 12),
    ("Machu Picchu", "Cusco", "Peru", "South America", -13.1631, -72.5450, 17), ("Big Ben and the Parliament", "London", "United Kingdom", "Europe", 51.5007, -0.1236, 16),
    ("the Brandenburg Gate", "Berlin", "Germany", "Europe", 52.5163, 13.3777, 16), ("Neuschwanstein Castle", "Füssen", "Germany", "Europe", 47.5576, 10.7498, 17),
    ("the Kremlin", "Moscow", "Russia", "Europe", 55.7520, 37.6175, 15), ("Marina Bay", "Singapore", "Singapore", "Asia", 1.2838, 103.8591, 15),
    ("Victoria Harbour", "Hong Kong", "China", "Asia", 22.2900, 114.1690, 14), ("the Hagia Sophia", "Istanbul", "Turkey", "Europe", 41.0070, 28.9780, 16),
    ("the Sagrada Família", "Barcelona", "Spain", "Europe", 41.4036, 2.1744, 16), ("the ring of canals", "Amsterdam", "Netherlands", "Europe", 52.3700, 4.8930, 14),
    ("Table Mountain", "Cape Town", "South Africa", "Africa", -33.9628, 18.4098, 13), ("Victoria Falls", "Livingstone", "Zambia", "Africa", -17.9243, 25.8572, 15),
    ("Angkor Wat", "Siem Reap", "Cambodia", "Asia", 13.4125, 103.8670, 15), ("the Strip", "Las Vegas", "United States", "North America", 36.1147, -115.1728, 15),
    ("the National Mall", "Washington", "United States", "North America", 38.8895, -77.0300, 15), ("Mont Saint-Michel", "Avranches", "France", "Europe", 48.6361, -1.5115, 16),
    ("the Leaning Tower", "Pisa", "Italy", "Europe", 43.7230, 10.3966, 17), ("the Acropolis", "Athens", "Greece", "Europe", 37.9715, 23.7257, 17),
    ("the castle", "Edinburgh", "United Kingdom", "Europe", 55.9486, -3.1999, 16), ("Stonehenge", "Salisbury", "United Kingdom", "Europe", 51.1789, -1.8262, 18),
    ("the Forbidden City", "Beijing", "China", "Asia", 39.9163, 116.3972, 15), ("the Burj Khalifa", "Dubai", "United Arab Emirates", "Asia", 25.1972, 55.2744, 16),
    ("the Panama Canal", "Panama City", "Panama", "North America", 8.9970, -79.5910, 13), ("the Matterhorn", "Zermatt", "Switzerland", "Europe", 45.9766, 7.6585, 14),
    ("the harbour", "Hamburg", "Germany", "Europe", 53.5400, 9.9700, 14), ("the Louvre", "Paris", "France", "Europe", 48.8611, 2.3358, 17),
];

/// What stands in the window.
pub struct Shown {
    pub picture: ColorImage,
    pub round: usize,
    pub points: u32,
    /// Its name, once it is told.
    pub told: Option<String>,
    pub at: Instant,
}

struct Game {
    places: Vec<usize>,
    round: usize,
    points: u32,
    told: bool,
    hints: usize,
    shown: Arc<Shown>,
    last: Instant,
}

static GAME: Mutex<Option<Game>> = Mutex::new(None);

fn held() -> std::sync::MutexGuard<'static, Option<Game>> {
    GAME.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn shown() -> Option<Arc<Shown>> {
    held().as_ref().map(|game| Arc::clone(&game.shown))
}

pub fn close() {
    *held() = None;
}

fn waits() -> bool {
    held().as_ref().is_some_and(|game| !game.told && game.last.elapsed() < WAITS)
}

/// "Let's play guess the place" (`s`: small letters).
pub fn command(s: &str) -> Option<Value> {
    static START: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:lets|let us|can we|i want to) )?(?:play |start )?(?:a (?:game|round) of )?(?:guess the (?:place|city|country|location)|guess where (?:this|that|it) is|geoguess(?:e?r)?|where on earth(?: is (?:this|that))?|(?:spiel(?:e|en wir)? )?(?:orte raten|rate den ort))(?: game)?$"));
    START.is_match(s).then(|| json!({ "action": "start" }))
}

/// A guess, a hint or the next one, while a picture waits for its name. (Only what names a place, or says that it does: "pause" stays an order.)
pub fn under_way(text: &str) -> Option<Value> {
    if waits() { reads(text) } else { None }
}

fn reads(text: &str) -> Option<Value> {
    static LEADS: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:i (?:think|guess|say|would say)|my guess is|maybe|perhaps|ich (?:glaube|denke)|vielleicht) )?(?:(?:is (?:it|this|that)|ist das|das ist|(?:that |this |it )?(?:is|s)|thats|its) )?(?:in |near |bei )?(?P<of>[\p{L}][\p{L} .'-]{2,38}?)(?: (?:i think|right|maybe))?$"));
    static HINT: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:give me |can i have )?(?:a |another )?(?:hint|clue|tip)(?: please)?|(?:gib mir )?(?:einen )?(?:tipp|hinweis))$"));
    static GIVES_UP: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:i (?:dont|do not) know|no idea|i give up|tell me|where is it|keine ahnung|ich weiß (?:es )?nicht|ich gebe auf|sag es mir)$"));
    let s = crate::intents::normalize_phrase(text);
    if HINT.is_match(&s) {
        return Some(json!({ "action": "hint" }));
    }
    if GIVES_UP.is_match(&s) {
        return Some(json!({ "action": "tell" }));
    }
    let of = LEADS.captures(&s)?["of"].trim().to_string();
    let known = crate::countries::is_land(&of) || crate::countries::has_capital(&of) || crate::earth::gazetteer(&of).is_some() || PLACES.iter().any(|place| is_it(place, &of) || place.2.to_lowercase() == of || place.1.to_lowercase() == of);
    (known || of.len() < s.len() && of.split(' ').count() <= 4).then(|| json!({ "action": "guess", "of": of }))
}

/// Whether he has named the thing itself.
fn is_it(place: &Place, said: &str) -> bool {
    let bare = |name: &str| name.to_lowercase().trim_start_matches("the ").to_string();
    bare(said) == bare(place.0)
}

fn points(km: f64) -> u32 {
    (1000.0 * (-km / 1500.0).exp()).round() as u32
}

/// The tile of a map a place lies in, and where in it (0 to 1).
fn tile(lat: f64, lon: f64, zoom: u8) -> (f64, f64) {
    let n = f64::from(1u32 << zoom);
    let lat = lat.to_radians();
    ((lon + 180.0) / 360.0 * n, (1.0 - (lat.tan() + 1.0 / lat.cos()).ln() / std::f64::consts::PI) / 2.0 * n)
}

/// The place from above, with itself in the middle.
async fn picture(place: &Place) -> Option<ColorImage> {
    const SIDE: usize = 640;
    let (x, y) = tile(place.4, place.5, place.6);
    let (left, top) = (x * 256.0 - SIDE as f64 / 2.0, y * 256.0 - SIDE as f64 / 2.0);
    let (first, last) = (((left / 256.0).floor() as i64, (top / 256.0).floor() as i64), (((left + SIDE as f64) / 256.0).floor() as i64, ((top + SIDE as f64) / 256.0).floor() as i64));
    let tiles = (first.1..=last.1).flat_map(|ty| (first.0..=last.0).map(move |tx| (tx, ty)));
    let all = futures_util::future::join_all(tiles.map(|(tx, ty)| async move {
        let bytes = crate::image_viewer::http().get(crate::earth_sources::Imagery::Esri.url(place.6, tx as u32, ty as u32)).send().await.ok()?.error_for_status().ok()?.bytes().await.ok()?;
        Some((tx, ty, crate::image_viewer::decode(&bytes, 256)?))
    }));
    let mut out = ColorImage::new([SIDE, SIDE], eframe::egui::Color32::BLACK);
    for (tx, ty, tile) in all.await.into_iter().collect::<Option<Vec<_>>>()? {
        let (at_x, at_y) = ((tx as f64 * 256.0 - left) as i64, (ty as f64 * 256.0 - top) as i64);
        for (row, line) in tile.pixels.chunks(tile.size[0]).enumerate() {
            for (column, pixel) in line.iter().enumerate() {
                let (px, py) = (at_x + column as i64, at_y + row as i64);
                if (0..SIDE as i64).contains(&px) && (0..SIDE as i64).contains(&py) {
                    out.pixels[py as usize * SIDE + px as usize] = *pixel;
                }
            }
        }
    }
    Some(out)
}

fn called(place: &Place) -> String {
    if place.1 == place.2 { format!("{} in {}", place.0, place.1) } else { format!("{} in {}, {}", place.0, place.1, place.2) }
}

/// The next picture, or the end of the game.
async fn next(ctx: &ToolContext, before: String) -> Result<String, String> {
    let (place, round, points) = {
        let game = held();
        let game = game.as_ref().ok_or("No game is on, Sir.")?;
        (PLACES[game.places[game.round]], game.round, game.points)
    };
    let picture = picture(&place).await.ok_or("I can't get a picture from above just now, Sir.")?;
    if let Some(game) = held().as_mut() {
        (game.told, game.hints, game.last) = (false, 0, Instant::now());
        game.shown = Arc::new(Shown { picture, round: round + 1, points, told: None, at: Instant::now() });
    }
    let _ = ctx;
    Ok(format!("{before}Where is this, Sir?"))
}

/// The name is told, with what the guess was worth.
fn tells(ctx: &ToolContext, worth: u32, line: String) -> String {
    let mut held = held();
    let Some(game) = held.as_mut() else { return line };
    let place = PLACES[game.places[game.round]];
    (game.told, game.points, game.last) = (true, game.points + worth, Instant::now());
    game.shown = Arc::new(Shown { picture: game.shown.picture.clone(), round: game.round + 1, points: game.points, told: Some(called(&place)), at: Instant::now() });
    game.round += 1;
    if game.round < ROUNDS {
        ctx.focus.note_offer(crate::focus::PendingOffer { tool: TOOL.into(), args: json!({ "action": "next" }), terminate: None });
        return format!("{line} Shall I show the next one?");
    }
    let (all, best) = (game.points, crate::kit::get(TOOL, "best").and_then(|best| best.as_u64()).unwrap_or(0));
    if u64::from(all) > best {
        let _ = crate::kit::put(TOOL, "best", &json!(all));
    }
    let record = if u64::from(all) > best && best > 0 { ", your best so far" } else { "" };
    format!("{line} That makes {all} of {} points{record}.", ROUNDS * 1000)
}

pub async fn run(ctx: &ToolContext, args: &Value) -> Result<String, String> {
    if crate::platform::hands_off() {
        return Ok("A test plays alone, Sir.".into());
    }
    match args["action"].as_str().unwrap_or("start") {
        "start" => {
            let mut places: Vec<usize> = (0..PLACES.len()).collect();
            let mut seed = chrono::Utc::now().timestamp_nanos_opt().unwrap_or(1) as u64 | 1;
            for k in (1..places.len()).rev() {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                places.swap(k, (seed % (k as u64 + 1)) as usize);
            }
            places.truncate(ROUNDS);
            let empty = Arc::new(Shown { picture: ColorImage::new([1, 1], eframe::egui::Color32::BLACK), round: 1, points: 0, told: None, at: Instant::now() });
            *held() = Some(Game { places, round: 0, points: 0, told: true, hints: 0, shown: empty, last: Instant::now() });
            let first = next(ctx, format!("{} places from above. ", crate::kit_notes::capitalised(&crate::hud_board::number_words(ROUNDS)))).await;
            if first.is_err() {
                close();
            }
            first
        }
        "next" => next(ctx, String::new()).await,
        action => {
            let (place, hints) = {
                let mut game = held();
                let game = game.as_mut().filter(|game| !game.told).ok_or("No place waits for its name, Sir.")?;
                game.last = Instant::now();
                if action == "hint" {
                    game.hints += 1;
                }
                (PLACES[game.places[game.round]], game.hints)
            };
            match action {
                "hint" => Ok(match hints {
                    1 => format!("It lies in {}, Sir.", place.3),
                    2 => format!("In {}, Sir.", place.2),
                    _ => format!("The town begins with {}, Sir.", &place.1[..1]),
                }),
                "tell" => Ok(tells(ctx, 0, format!("It is {}, Sir.", called(&place)))),
                _ => {
                    let of = args["of"].as_str().unwrap_or("").to_string();
                    let less = |worth: u32| worth.saturating_sub(200 * hints as u32);
                    if is_it(&place, &of) || of == place.1.to_lowercase() {
                        return Ok(tells(ctx, less(1000), format!("Right, Sir: {}.", called(&place))));
                    }
                    if of == place.2.to_lowercase() {
                        return Ok(tells(ctx, less(700), format!("The right land, Sir: {}.", called(&place))));
                    }
                    let hit = crate::earth::place_asked(&of, false).await.map_err(|_| format!("I don't know where {of} is, Sir. Another guess?"))?;
                    let km = crate::location_engine::haversine_m(hit.lat, hit.lon, place.4, place.5) / 1000.0;
                    Ok(tells(ctx, less(points(km)), format!("It is {}, Sir. You were {} away.", called(&place), crate::location_engine::spoken_distance(km * 1000.0))))
                }
            }
        }
    }
}

#[cfg(test)]
pub fn sample(told: bool) -> Shown {
    let mut picture = ColorImage::new([640, 640], eframe::egui::Color32::from_rgb(60, 80, 62));
    for (k, pixel) in picture.pixels.iter_mut().enumerate() {
        let (x, y) = (k % 640, k / 640);
        if (x / 40 + y / 40) % 2 == 0 { *pixel = eframe::egui::Color32::from_rgb(92, 104, 84) }
    }
    Shown { picture, round: 2, points: 1480, told: told.then(|| called(&PLACES[9])), at: Instant::now() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_game_is_asked_for() {
        for said in ["lets play guess the place", "guess the place", "play geoguessr", "where on earth is this", "rate den ort"] {
            assert_eq!(command(said), Some(json!({ "action": "start" })), "{said}");
        }
        for other in ["guess my animal", "where is this", "play a game", "what place is this"] {
            assert_eq!(command(other), None, "{other}");
        }
    }

    #[test]
    fn a_guess_is_heard_only_while_a_place_waits() {
        // (Without a game of its own: other tests read their orders meanwhile.)
        assert_eq!(under_way("Paris"), None);
        for (said, of) in [("Paris", "paris"), ("I think it's in India", "india"), ("Is it the Taj Mahal?", "the taj mahal"), ("that's Agra", "agra"), ("Japan!", "japan")] {
            assert_eq!(reads(said), Some(json!({ "action": "guess", "of": of })), "{said}");
        }
        assert_eq!(reads("give me a hint"), Some(json!({ "action": "hint" })));
        assert_eq!(reads("I don't know"), Some(json!({ "action": "tell" })));
        for order in ["pause", "stop the music", "next", "volume 40", "what time is it", "turn off the lights"] {
            assert_eq!(reads(order), None, "{order}");
        }
    }

    #[test]
    fn the_places_are_where_they_should_be() {
        assert!(points(0.0) == 1000 && points(300.0) > 800 && points(8000.0) < 10);
        for (name, town, land, part, lat, lon, zoom) in PLACES {
            assert!((-60.0..70.0).contains(&lat) && (-180.0..180.0).contains(&lon) && (11..19).contains(&zoom), "{name}");
            assert!(!town.is_empty() && !land.is_empty() && ["Europe", "Asia", "Africa", "Oceania", "North America", "South America"].contains(&part), "{name}");
        }
        // The tile of a place, as maps count them.
        let (x, y) = tile(52.5163, 13.3777, 16);
        assert_eq!((x as u32, y as u32), (35203, 21493));
        assert!(is_it(&PLACES[9], "taj mahal") && !is_it(&PLACES[9], "agra"));
    }
}
