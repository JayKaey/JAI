//! "Remember where I parked" (2027-01-02): the spot his phone stands at just then, and what Sir says of it ("on level 3"). Asked
//! later he says how far it is and which way, and the phone's own map leads there.

use crate::context_graph::GeoFix;
use crate::location_engine::{bearing, haversine_m, spoken_distance};
use crate::pattern::{re, Regex};
use crate::tools::ToolContext;
use chrono::{DateTime, Local};
use serde_json::{json, Value};
use std::sync::LazyLock;
use std::time::Duration;

pub const TOOL: &str = "parked";
/// An older position may be from the way there.
const FRESH: Duration = Duration::from_secs(150);
const THINGS: &str = r"(?P<what>car|bike|bicycle|motorcycle|motorbike|scooter|moped|van|auto|wagen|fahrrad|rad|motorrad|roller)";

/// What stands there, by one name for each.
fn thing(said: Option<&str>) -> &'static str {
    match said.unwrap_or("") {
        "car" | "van" | "auto" | "wagen" => "car",
        "bike" | "bicycle" | "fahrrad" | "rad" => "bike",
        "motorcycle" | "motorbike" | "motorrad" => "motorcycle",
        "scooter" | "moped" | "roller" => "scooter",
        _ => "",
    }
}

/// The one that is meant: that thing, or what was parked last.
fn kept(what: &str) -> Option<(String, Value)> {
    // (The newest first: `kit::list` has them by their last change.)
    crate::kit::list(TOOL).into_iter().map(|(key, spot, _)| (key, spot)).filter(|(key, _)| what.is_empty() || key == what).max_by_key(|(_, spot)| spot["at"].as_str().unwrap_or("").to_string())
}

/// Sir's words about a place to park (`s`: small letters, no marks).
pub fn command(s: &str) -> Option<Value> {
    if !["park", "car", "bike", "motorcycle", "motorbike", "scooter", "moped", "van", "auto", "wagen", "rad", "roller"].iter().any(|word| s.contains(word)) {
        return None;
    }
    static KEEP: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^(?:please )?(?:remember|note|save|mark|memori[sz]e) (?:where|that) i(?: have|ve)? (?:just )?(?:parked|left)(?: (?:my|the) {THINGS})?(?: (?:here|now|(?P<note>(?:on|in|at|near|by|next to|behind|under|in front of) .+)))?$")));
    static HERE: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^i(?: have|ve| am| m)? (?:just )?(?:parked|parking)(?: (?:my|the) {THINGS})? (?:here|(?P<note>(?:on|in|at|near|by|next to|behind|under|in front of) .+))$")));
    static GERMAN: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^(?:bitte )?(?:merk(?:e)? dir|speicher(?:e)?) wo (?:ich (?:(?:mein(?:e|en)?|das|den) {THINGS} )?(?:geparkt|abgestellt) habe|mein {THINGS_2} steht)$", THINGS_2 = THINGS.replace("what", "stands"))));
    static WHERE: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^(?:where (?:did i park|have i parked|i parked)(?: (?:my|the) {THINGS})?|where(?: is|s) (?:my|the) {} parked|wo (?:habe ich|hab ich) (?:(?:mein(?:e|en)?|das|den) {} )?(?:geparkt|abgestellt))$", THINGS.replace("what", "two"), THINGS.replace("what", "three"))));
    // (Without a word of parking it is his only where such a thing stands kept: else the camera may have seen it.)
    static BARE: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^(?:where(?: is|s| did i leave| have i left) (?:my|the) |wo (?:ist|steht) (?:mein|das|der) ){THINGS}$")));
    static WAY: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^(?:(?:take|bring|guide|lead|navigate) me (?:back )?to|(?:show me )?the way (?:back )?to|(?:give me )?directions (?:back )?to|bring mich (?:zurück )?zu(?:m|r)?) (?:(?:my|the|meinem|meiner) )?{THINGS}$")));
    static FORGET: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^(?:forget where i parked(?: (?:my|the) {THINGS})?|vergiss wo ich geparkt habe)$")));
    let said = |c: &regex::Captures| ["what", "two", "three", "stands"].iter().find_map(|name| c.name(name)).map(|m| m.as_str().to_string());
    let of = |action: &str, c: &regex::Captures| json!({ "action": action, "what": thing(said(c).as_deref()) });
    if let Some(c) = KEEP.captures(s).or_else(|| HERE.captures(s)).or_else(|| GERMAN.captures(s)) {
        let mut args = of("keep", &c);
        if let Some(note) = c.name("note").map(|note| note.as_str()) {
            // (Told of another day, it is a story and no order.)
            if ["yesterday", "last ", "this morning", "earlier", " ago", "always", "usually", "once"].iter().any(|word| note.contains(word)) {
                return None;
            }
            args["note"] = json!(note);
        }
        return Some(args);
    }
    if let Some(c) = WHERE.captures(s) {
        return Some(of("where", &c));
    }
    if let Some(c) = FORGET.captures(s) {
        return Some(of("forget", &c));
    }
    let (c, action) = BARE.captures(s).map(|c| (c, "where")).or_else(|| WAY.captures(s).map(|c| (c, "way")))?;
    kept(thing(said(&c).as_deref())).map(|_| of(action, &c))
}

fn called(what: &str) -> String {
    if what.is_empty() { "the spot".into() } else { format!("your {what}") }
}

/// "since 14:05", "since Friday, 14:05".
fn since(spot: &Value, now: DateTime<Local>) -> String {
    let Some(at) = spot["at"].as_str().and_then(|at| DateTime::parse_from_rfc3339(at).ok()).map(|at| at.with_timezone(&Local)) else { return String::new() };
    match (now.date_naive() - at.date_naive()).num_days() {
        0 => format!(", since {}", at.format("%H:%M")),
        1 => format!(", since yesterday, {}", at.format("%H:%M")),
        2..=6 => format!(", since {}", at.format("%A, %H:%M")),
        _ => format!(", since {}", at.format("%-d %B")),
    }
}

/// Where it stands, seen from `here`.
fn told(what: &str, spot: &Value, here: Option<&GeoFix>, address: Option<&str>, now: DateTime<Local>) -> String {
    let note = spot["note"].as_str().filter(|note| !note.is_empty());
    let place = match (spot["lat"].as_f64().zip(spot["lon"].as_f64()), here) {
        (Some((lat, lon)), Some(here)) => {
            let m = haversine_m(here.lat, here.lon, lat, lon);
            Some(if m < 25.0 { "right beside you".to_string() } else { format!("{} {} of you", spoken_distance(m), bearing(here.lat, here.lon, lat, lon)) })
        }
        (Some(_), None) => address.map(|address| format!("near {address}")),
        (None, _) => None,
    };
    let place = match (note, place) {
        (Some(note), Some(place)) => format!("{note}, {place}"),
        (Some(one), None) => one.to_string(),
        (None, Some(one)) => one,
        (None, None) => return format!("I know the spot of {} on the map alone, Sir.", if what.is_empty() { "it".into() } else { called(what) }),
    };
    let subject = if what.is_empty() { "You parked".to_string() } else { format!("Your {what} is") };
    format!("{subject} {place}{}, Sir.", since(spot, now))
}

/// The phone's own map, on foot to that spot.
fn leads(spot: &Value) -> Option<Value> {
    let (lat, lon) = spot["lat"].as_f64().zip(spot["lon"].as_f64())?;
    Some(json!({ "kind": "maps", "args": { "destination": format!("{lat:.6},{lon:.6}"), "mode": "walking" } }))
}

pub async fn run(ctx: &ToolContext, args: &Value) -> Result<String, String> {
    if ctx.caller.guest().is_some() {
        return Err("I keep that for Sir alone.".into());
    }
    let (action, what) = (args["action"].as_str().unwrap_or("where"), args["what"].as_str().unwrap_or(""));
    if action == "keep" {
        if crate::live_self_tester::dry() {
            return Ok("Parking preview.".into());
        }
        // (Written down on the phone without the PC, the PC is told the spot itself: `phone_self`.)
        let now = || ctx.stark.location.phone_fix().filter(|fix| fix.at.elapsed() < FRESH).map(|fix| (fix.lat, fix.lon));
        let note = args["note"].as_str().unwrap_or("");
        let mut here = args["lat"].as_f64().zip(args["lon"].as_f64()).or_else(now);
        // (The app was opened just now: its first position is a moment away.)
        for _ in 0..8 {
            if here.is_some() || !args["at"].is_null() || !note.is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
            here = now();
        }
        if here.is_none() && note.is_empty() {
            return Err("I don't know where you are just now, Sir: your phone tells me no position.".into());
        }
        let at = args["at"].as_str().map_or_else(|| Local::now().to_rfc3339(), String::from);
        let spot = json!({ "lat": here.map(|h| h.0), "lon": here.map(|h| h.1), "note": note, "at": at });
        crate::kit::put(TOOL, what, &spot)?;
        if crate::platform::inside() && args["at"].is_null() {
            let mut whole = spot;
            (whole["action"], whole["what"]) = (json!("keep"), json!(what));
            crate::phone_self::note(TOOL, &whole);
        }
        let spot = if here.is_some() { "I have the spot" } else { "Noted" };
        return Ok(if note.is_empty() { format!("{spot}, Sir.") } else { format!("{spot}, Sir: {note}.") });
    }
    let (key, spot) = kept(what).ok_or_else(|| format!("You haven't told me where {} is, Sir.", if what.is_empty() { "it".into() } else { called(what) }))?;
    match action {
        "forget" => {
            crate::kit::remove(TOOL, &key);
            Ok("Forgotten, Sir.".into())
        }
        "way" => match leads(&spot) {
            Some(way) => {
                let done = Box::pin(ctx.execute("phone_do", &way)).await;
                if done.success { Ok(done.output) } else { Err(done.output) }
            }
            None => Ok(told(&key, &spot, None, None, Local::now())),
        },
        _ => {
            let here = ctx.stark.location.phone_fix().filter(|fix| fix.at.elapsed() < FRESH);
            let address = match (&here, spot["lat"].as_f64().zip(spot["lon"].as_f64())) {
                (None, Some((lat, lon))) => ctx.stark.location.reverse_geocode(lat, lon).await,
                _ => None,
            };
            let line = told(&key, &spot, here.as_ref(), address.as_deref(), Local::now());
            match leads(&spot).filter(|_| here.is_some() && !line.contains("right beside")) {
                Some(_) => {
                    ctx.focus.note_offer(crate::focus::PendingOffer { tool: TOOL.into(), args: json!({ "action": "way", "what": key }), terminate: None });
                    Ok(format!("{line} Shall I show you the way?"))
                }
                None => Ok(line),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn what_he_says_of_parking_is_read() {
        for (said, action, what, note) in [
            ("remember where i parked", "keep", "", ""),
            ("remember where i parked my bike", "keep", "bike", ""),
            ("remember that i parked on level 3", "keep", "", "on level 3"),
            ("i parked my car on deck b", "keep", "car", "on deck b"),
            ("i parked here", "keep", "", ""),
            ("merk dir wo ich geparkt habe", "keep", "", ""),
            ("merk dir wo ich mein fahrrad abgestellt habe", "keep", "bike", ""),
            ("where did i park", "where", "", ""),
            ("where did i park my motorcycle", "where", "motorcycle", ""),
            ("where is my car parked", "where", "car", ""),
            ("wo habe ich mein auto geparkt", "where", "car", ""),
            ("forget where i parked", "forget", "", ""),
        ] {
            let got = command(said).unwrap_or_else(|| panic!("{said}"));
            assert_eq!((got["action"].as_str(), got["what"].as_str(), got["note"].as_str().unwrap_or("")), (Some(action), Some(what), note), "{said}");
        }
        for other in ["where can i park", "find a parking spot", "i parked the car in the garage yesterday", "the car is parked", "where is the national park", "play car radio", "is there a car park near here", "parking in kassel"] {
            assert_eq!(command(other), None, "{other}");
        }
    }

    #[test]
    fn he_says_how_far_and_which_way() {
        let now = Local.with_ymd_and_hms(2027, 1, 2, 16, 0, 0).unwrap();
        let spot = |note: &str, day: u32| json!({ "lat": 51.3127, "lon": 9.4797, "note": note, "at": Local.with_ymd_and_hms(2027, 1, day, 14, 5, 0).unwrap().to_rfc3339() });
        let here = |lat: f64| GeoFix { lat, lon: 9.4797, accuracy_m: 8.0, speed_kmh: None, altitude_m: None, heading: None, address: None, source: "phone GPS".into(), at: std::time::Instant::now() };
        assert_eq!(told("bike", &spot("", 2), Some(&here(51.3100)), None, now), "Your bike is 300 m north of you, since 14:05, Sir.");
        assert_eq!(told("", &spot("on level 3", 1), Some(&here(51.3127)), None, now), "You parked on level 3, right beside you, since yesterday, 14:05, Sir.");
        assert_eq!(told("car", &spot("", 2), None, Some("Friedrichsplatz"), now), "Your car is near Friedrichsplatz, since 14:05, Sir.");
        let noted = json!({ "lat": null, "lon": null, "note": "on deck b", "at": "2027-01-02T14:05:00+01:00" });
        assert!(told("car", &noted, None, None, now).starts_with("Your car is on deck b, since "));
        assert!(leads(&noted).is_none());
        assert_eq!(leads(&spot("", 2)).unwrap()["args"]["destination"], "51.312700,9.479700");
    }
}
