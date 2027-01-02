//! "Plan me a ride of two hours" (2027-01-02): a round from home on small roads, without motorways. A few of them are asked for, each
//! towards another side, and the one is taken that has the most bends, is about as long as asked and rides little of it twice. The roads
//! come from OpenStreetMap by the public Valhalla router of FOSSGIS (one question a second is what it asks of its guests).

use crate::kit::say;
use crate::pattern::{re, Regex};
use crate::tools::ToolContext;
use serde_json::{json, Value};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

pub const TOOL: &str = "ride_planner";

/// A place on the map: latitude, longitude.
pub type At = (f64, f64);

/// So many kilometres from `from` towards `bearing` (degrees, north is 0).
fn away(from: At, bearing: f64, km: f64) -> At {
    let (b, lat) = (bearing.to_radians(), from.0.to_radians());
    (from.0 + km * b.cos() / 111.2, from.1 + km * b.sin() / (111.3 * lat.cos()))
}

/// Metres between two places that are near each other.
fn metres(a: At, b: At) -> f64 {
    let (y, x) = ((b.0 - a.0) * 111_200.0, (b.1 - a.1) * 111_300.0 * a.0.to_radians().cos());
    x.hypot(y)
}

/// The way in steps of `step` metres.
fn even(shape: &[At], step: f64) -> Vec<At> {
    let mut out: Vec<At> = shape.first().copied().into_iter().collect();
    let mut left = step;
    for pair in shape.windows(2) {
        let (mut a, b) = (pair[0], pair[1]);
        let mut far = metres(a, b);
        while far >= left && far > 0.0 {
            let t = left / far;
            a = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            out.push(a);
            far -= left;
            left = step;
        }
        left -= far;
    }
    out
}

/// How much it turns: degrees a kilometre, of bends one rides (a corner in a town is one bend, a hairpin is many of them).
fn bends(shape: &[At]) -> f64 {
    let way = even(shape, 60.0);
    let heading = |a: At, b: At| ((b.1 - a.1) * a.0.to_radians().cos()).atan2(b.0 - a.0).to_degrees();
    let turns = way.windows(3).map(|w| {
        let turn = (heading(w[1], w[2]) - heading(w[0], w[1]) + 540.0).rem_euclid(360.0) - 180.0;
        // (A right angle within sixty metres is a junction.)
        if turn.abs() < 4.0 || turn.abs() > 75.0 { 0.0 } else { turn.abs() }
    });
    turns.sum::<f64>() / (way.len().max(2) as f64 * 0.06)
}

/// What share of it is ridden a second time (there and back on the same road).
fn twice(shape: &[At]) -> f64 {
    let way = even(shape, 60.0);
    let cell = |at: At| ((at.0 * 1300.0) as i64, (at.1 * 1300.0 * at.0.to_radians().cos()) as i64);
    let mut seen: std::collections::HashMap<(i64, i64), usize> = std::collections::HashMap::new();
    let mut again = 0;
    for (k, at) in way.iter().enumerate() {
        let (y, x) = cell(*at);
        let before = (-1..=1).flat_map(|dy| (-1..=1).map(move |dx| (y + dy, x + dx))).filter_map(|c| seen.get(&c)).min();
        // (Near the start and the end everybody rides the same street.)
        if before.is_some_and(|b| k - b > 15) && k > 25 && k + 25 < way.len() {
            again += 1;
        }
        seen.entry((y, x)).or_insert(k);
    }
    again as f64 / way.len().max(1) as f64
}

/// A planned round.
#[derive(Clone)]
pub struct Ride {
    pub way: Vec<At>,
    pub km: f64,
    pub minutes: f64,
    /// Degrees of bends a kilometre.
    pub bends: f64,
    /// Towns on the way, each with where it lies on it (0 to 1).
    pub towns: Vec<(f64, String)>,
    /// What was asked for, for another one like it.
    asked: Value,
}

static SHOWN: Mutex<Option<Arc<Ride>>> = Mutex::new(None);
/// Which of the sides came first last time: another ride begins elsewhere.
static TURN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn held() -> std::sync::MutexGuard<'static, Option<Arc<Ride>>> {
    SHOWN.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn shown() -> Option<Arc<Ride>> {
    held().clone()
}

pub fn close() {
    *held() = None;
}

/// An order about a ride (`s`: the fast path's phrase).
pub fn command(s: &str) -> Option<Value> {
    static PLAN: LazyLock<Regex> = LazyLock::new(|| {
        const N: &str = r"(?P<n>\d{1,3}(?:[.,]5)?|an?|one|two|three|four|five|half an|half a|eine[rn]?|zwei|drei|vier|fünf|eine halbe)";
        const UNIT: &str = r"(?P<unit>hours?|hrs?|h|minutes?|min|kilomet(?:er|re)s?|km|stunden?|minuten?)";
        const SIDE: &str = r"(?:to the |towards (?:the )?|into the |richtung |nach )(?P<side>north|east|south|west|north ?east|south ?east|south ?west|north ?west|norden|osten|süden|westen|nordosten|südosten|südwesten|nordwesten)";
        const RIDE: &str = r"(?:(?:nice |good |little |small |short |long |schöne |kleine |kurze |lange )?(?:motorcycle |motorbike |bike |motorrad ?)?(?:ride|tour|round|trip|loop|route|runde|ausfahrt|fahrt))";
        re(&format!(r"^(?:plan|make|suggest|find|give|show|plane|mach|zeig|such)(?: me| mir)? (?:a |an |another |some |eine |noch eine )?{RIDE}(?: (?:of|for|von|über|für))?(?: (?:about|around|some|etwa|ungefähr|rund))?(?: {N} ?(?P<and>and a half )?{UNIT}(?P<half> and a half)?)?(?: {SIDE})?(?: (?:with|on) (?:my|the) (?:motorcycle|motorbike|bike))?(?: for me| today| now| heute| jetzt)?$"))
    });
    static MORE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:plan |show |give )?(?:me )?another (?:ride|round|loop|tour)|a different (?:ride|round|loop|tour)|(?:noch )?eine andere (?:tour|runde|ausfahrt))$"));
    static SENDS: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:send|beam|push) (?:the|that|this|my) (?:ride|round|tour|loop|route) to (?:my |the |your )?(?:i?phone|handy)$|^schick(?:e)? (?:die|mir die) (?:tour|runde|ausfahrt) (?:auf|an) (?:mein |das )?(?:handy|telefon|iphone)$"));
    static SAVES: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:save|export) (?:the|that|this|my) (?:ride|round|tour|loop)(?: as (?:a )?gpx(?: file)?)?$|^speicher(?:e)? (?:die|diese) (?:tour|runde|ausfahrt)$"));
    if MORE.is_match(s) {
        return Some(json!({ "action": "another" }));
    }
    if SENDS.is_match(s) {
        return Some(json!({ "action": "send" }));
    }
    if SAVES.is_match(s) {
        return Some(json!({ "action": "save" }));
    }
    let c = PLAN.captures(s)?;
    // ("Give me a ride", "make a trip", "find a route": only where the words say what on, or how long.)
    let told = ["motorcycle", "motorbike", "motorrad", "bike", "ausfahrt"].iter().any(|word| s.contains(word));
    let long = c.name("n").zip(c.name("unit")).map(|(n, unit)| {
        let n = match n.as_str() {
            "a" | "an" | "one" | "eine" | "einer" | "einen" => 1.0,
            "two" | "zwei" => 2.0,
            "three" | "drei" => 3.0,
            "four" | "vier" => 4.0,
            "five" | "fünf" => 5.0,
            "half an" | "half a" | "eine halbe" => 0.5,
            figures => figures.replace(',', ".").parse().unwrap_or(2.0),
        } + if c.name("half").is_some() || c.name("and").is_some() { 0.5 } else { 0.0 };
        let unit = unit.as_str();
        if unit.starts_with('k') { ("km", n) } else if unit.starts_with("min") { ("minutes", n) } else { ("minutes", n * 60.0) }
    });
    if !told && long.is_none() && c.name("side").is_none() {
        return None;
    }
    let mut args = json!({ "action": "plan" });
    if let Some((unit, n)) = long {
        args[unit] = json!(n);
    }
    if let Some(side) = c.name("side") {
        args["towards"] = json!(degrees(side.as_str()));
    }
    Some(args)
}

fn degrees(side: &str) -> u32 {
    let has = |words: [&str; 2]| words.iter().any(|word| side.contains(word));
    let (north, east, south, west) = (has(["north", "nord"]), has(["east", "ost"]), has(["south", "süd"]), has(["west", "west"]));
    match (north, east, south, west) {
        (true, true, ..) => 45,
        (_, true, true, _) => 135,
        (_, _, true, true) => 225,
        (true, _, _, true) => 315,
        (_, true, ..) => 90,
        (_, _, true, _) => 180,
        (_, _, _, true) => 270,
        _ => 0,
    }
}

/// What the router makes of a round by these corners: its way, kilometres and minutes; None where it has none, or a motorway on it.
async fn by(home: At, corners: [At; 2]) -> Option<(Vec<At>, f64, f64)> {
    let at = |at: At| json!({ "lat": (at.0 * 1e5).round() / 1e5, "lon": (at.1 * 1e5).round() / 1e5 });
    // (Its corners lie on country roads near by. Taken as they fall, they led over farm tracks: 90 km in four hours.)
    let corner = |place: At| {
        let mut corner = at(place);
        (corner["type"], corner["radius"]) = (json!("through"), json!(1500));
        corner["search_filter"] = json!({ "min_road_class": "tertiary", "max_road_class": "primary" });
        corner
    };
    let body = json!({
        "locations": [at(home), corner(corners[0]), corner(corners[1]), at(home)],
        "costing": "motorcycle", "costing_options": { "motorcycle": { "use_highways": 0.1, "use_tolls": 0.0, "use_trails": 0.0 } }, "units": "kilometers"
    });
    let answer = crate::websearch::HTTP.post("https://valhalla1.openstreetmap.de/route").json(&body).timeout(Duration::from_secs(20)).send().await.ok()?;
    let trip = &answer.error_for_status().ok()?.json::<Value>().await.ok()?["trip"];
    let way: Vec<At> = trip["legs"].as_array()?.iter().filter_map(|leg| leg["shape"].as_str()).flat_map(|shape| crate::transit::decode_polyline(shape, 6)).collect();
    let (km, minutes) = (trip["summary"]["length"].as_f64()?, trip["summary"]["time"].as_f64()? / 60.0);
    (way.len() > 20 && trip["summary"]["has_highway"] != true).then_some((way, km, minutes))
}

/// How good a round is: its bends, less what is ridden twice and what it is too long or too short.
fn worth(bends: f64, twice: f64, is: f64, wanted: f64) -> f64 {
    bends - 300.0 * twice - 120.0 * ((is - wanted) / wanted).abs()
}

/// The corners of a round of so many kilometres towards `side`.
fn corners(home: At, side: f64, km: f64) -> [At; 2] {
    // (Roads are no lines: measured on eight rounds, a round is 4.6 times as long as its corners are away.)
    let far = km / 4.6;
    [away(home, side - 35.0, far), away(home, side + 35.0, far)]
}

async fn plan(ctx: &ToolContext, asked: &Value) -> Result<Ride, String> {
    /// So fast one is on small roads, by the router's own reckoning.
    const KMH: f64 = 42.0;
    let engine = &ctx.stark.location;
    let home = engine.home(ctx).await?;
    let home = (home.lat, home.lon);
    let (wanted, by_km) = match (asked["km"].as_f64(), asked["minutes"].as_f64()) {
        (Some(km), _) => (km.clamp(15.0, 400.0), true),
        (_, minutes) => (minutes.unwrap_or(120.0).clamp(20.0, 600.0), false),
    };
    let km = if by_km { wanted } else { wanted / 60.0 * KMH };
    let turn = TURN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let sides: Vec<f64> = match asked["towards"].as_f64() {
        Some(side) => [0.0, -28.0, 28.0].map(|off| side + off + f64::from(turn % 3) * 9.0).to_vec(),
        None => (0..4).map(|k| f64::from(k) * 90.0 + f64::from(turn) * 37.0).collect(),
    };
    let (mut best, mut reached): (Option<(f64, f64, (Vec<At>, f64, f64))>, bool) = (None, false);
    for (k, side) in sides.into_iter().enumerate() {
        if k > 0 {
            tokio::time::sleep(Duration::from_millis(1100)).await;
        }
        let Some(round) = by(home, corners(home, side, km)).await else { continue };
        reached = true;
        let good = worth(bends(&round.0), twice(&round.0), if by_km { round.1 } else { round.2 }, wanted);
        if best.as_ref().is_none_or(|(most, ..)| good > *most) {
            best = Some((good, side, round));
        }
    }
    let (good, side, mut round) = best.ok_or(if reached { "I find no good round from here, Sir." } else { "I can't get through to the route service just now, Sir." })?;
    // (Much too long or too short: once more, towards the same side.)
    let share = wanted / if by_km { round.1 } else { round.2 };
    if !(0.87..1.15).contains(&share) {
        tokio::time::sleep(Duration::from_millis(1100)).await;
        if let Some(other) = by(home, corners(home, side, km * share)).await {
            if worth(bends(&other.0), twice(&other.0), if by_km { other.1 } else { other.2 }, wanted) > good {
                round = other;
            }
        }
    }
    let (way, km, minutes) = round;
    let mut towns: Vec<(f64, String)> = Vec::new();
    for share in [0.2, 0.4, 0.6, 0.8] {
        let at = way[(way.len() as f64 * share) as usize];
        if let Some(town) = engine.town(at.0, at.1).await.filter(|town| !towns.iter().any(|(_, known)| known == town)) {
            towns.push((share, town));
        }
        tokio::time::sleep(Duration::from_millis(1000)).await;
    }
    Ok(Ride { bends: bends(&way), way, km, minutes, towns, asked: asked.clone() })
}

/// "two hours and twenty minutes".
fn lasts(minutes: f64) -> String {
    let all = (minutes / 5.0).round() as u64 * 5;
    let of = |n: u64, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
    match (all / 60, all % 60) {
        (0, m) => of(m, "minute"),
        (h, 0) => of(h, "hour"),
        (h, m) => format!("{} and {}", of(h, "hour"), of(m, "minute")),
    }
}

fn told(ride: &Ride, rain: Option<String>) -> String {
    let names: Vec<String> = ride.towns.iter().map(|(_, town)| town.clone()).collect();
    let by = if names.is_empty() { String::new() } else { format!(", by way of {}", crate::briefing::join_and(&names)) };
    let bends = match ride.bends {
        b if b > 110.0 => " It hardly ever goes straight.",
        b if b > 80.0 => " It has plenty of bends.",
        _ => "",
    };
    let rain = rain.map(|rain| format!(" {rain}")).unwrap_or_default();
    format!("A round of {:.0} kilometres, Sir, about {}{by}.{bends}{rain} Shall I send the ride to your phone?", ride.km, lasts(ride.minutes))
}

/// Whether it rains on him, where he sets out now.
async fn rain(ctx: &ToolContext, minutes: f64) -> Option<String> {
    let (_, _, hours) = crate::location_engine::home_weather(ctx).await.ok()?;
    let now = chrono::Local::now().naive_local();
    let wet = hours.iter().find(|hour| hour.time + chrono::Duration::hours(1) > now && hour.time < now + chrono::Duration::minutes(minutes as i64) && (hour.precip_probability >= 50.0 || hour.precipitation >= 0.3))?;
    Some(if wet.time <= now { "It is wet out there right now.".into() } else { format!("Rain is likely from about {}.", wet.time.format("%-H:%M")) })
}

/// The round as a link that a phone's map opens. (A phone takes three places between: enough to keep it on its way.)
fn link(ride: &Ride) -> String {
    let at = |share: f64| ride.way[((ride.way.len() - 1) as f64 * share) as usize];
    let place = |at: At| format!("{:.5},{:.5}", at.0, at.1);
    let between: Vec<String> = [0.25, 0.5, 0.75].iter().map(|share| place(at(*share))).collect();
    format!("https://www.google.com/maps/dir/?api=1&origin={o}&destination={o}&waypoints={}&travelmode=driving", between.join("%7C"), o = place(at(0.0)))
}

/// The round as a file that maps and navigators for motorcycles read.
fn gpx(ride: &Ride) -> String {
    let points: String = even(&ride.way, 40.0).iter().map(|at| format!("<trkpt lat=\"{:.6}\" lon=\"{:.6}\"/>", at.0, at.1)).collect();
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<gpx version=\"1.1\" creator=\"J.A.I.\" xmlns=\"http://www.topografix.com/GPX/1/1\"><trk><name>{:.0} km</name><trkseg>{points}</trkseg></trk></gpx>\n", ride.km)
}

pub async fn run(ctx: &ToolContext, args: &Value) -> Result<String, String> {
    let action = args["action"].as_str().unwrap_or("plan");
    let none = "No ride is planned, Sir. Shall I plan a motorcycle ride of two hours?";
    match action {
        "send" => {
            let ride = shown().ok_or(none)?;
            crate::airdrop_bridge::run_tool(ctx, &json!({ "content": link(&ride), "target": "phone" })).await
        }
        "save" => {
            let ride = shown().ok_or(none)?;
            let folder = crate::features::user_folder("Documents").join("Rides");
            std::fs::create_dir_all(&folder).map_err(|e| format!("The folder for rides could not be made: {e}"))?;
            let file = folder.join(format!("{} {:.0} km.gpx", chrono::Local::now().format("%Y-%m-%d %H-%M"), ride.km));
            std::fs::write(&file, gpx(&ride)).map_err(|e| format!("The ride could not be saved: {e}"))?;
            Ok(say(format!("Saved as {}", file.display()), "Saved among your documents, Sir, in the folder Rides."))
        }
        _ => {
            if crate::platform::hands_off() {
                return Ok(say("A test rides nowhere.", "A test rides nowhere, Sir."));
            }
            let asked = if action == "another" { shown().ok_or(none)?.asked.clone() } else { args.clone() };
            let ride = plan(ctx, &asked).await?;
            let line = told(&ride, rain(ctx, ride.minutes).await);
            *held() = Some(Arc::new(ride));
            Ok(line)
        }
    }
}

/// A made-up round for a picture: a bent ring.
#[cfg(test)]
pub fn sample() -> Ride {
    let way: Vec<At> = (0..=1400)
        .map(|k| {
            let a = k as f64 / 1400.0 * std::f64::consts::TAU;
            let r = 0.13 + 0.03 * (3.0 * a).sin() + 0.008 * (17.0 * a).sin() + 0.003 * (61.0 * a).sin();
            (51.3 + 0.13 - r * a.cos(), 9.5 + 1.6 * r * a.sin())
        })
        .collect();
    Ride { km: 104.0, minutes: 149.0, bends: bends(&way), way, towns: vec![(0.2, "Musterstadt".into()), (0.45, "Neudorf".into()), (0.7, "Altenmuster".into())], asked: json!({ "action": "plan", "minutes": 120.0 }) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ride_is_asked_for() {
        for (said, args) in [
            ("plan me a ride of two hours", json!({ "action": "plan", "minutes": 120.0 })), ("plan a motorcycle tour of 100 km", json!({ "action": "plan", "km": 100.0 })),
            ("plan me a motorcycle ride", json!({ "action": "plan" })), ("plan mir eine motorradtour von zwei stunden", json!({ "action": "plan", "minutes": 120.0 })),
            ("plan me a ride for an hour and a half to the south", json!({ "action": "plan", "minutes": 90.0, "towards": 180 })), ("plan me a 90 minute ride", Value::Null),
            ("another ride", json!({ "action": "another" })), ("send the ride to my phone", json!({ "action": "send" })), ("save the ride as gpx", json!({ "action": "save" })),
            ("mach mir eine kleine motorradtour nach osten", json!({ "action": "plan", "towards": 90 })),
        ] {
            assert_eq!(command(said).unwrap_or_default(), args, "{said}");
        }
        for other in ["give me a ride", "plan a trip", "make a round", "show me the route", "find a route to musterstadt", "plan my day", "show me another song"] {
            assert_eq!(command(other), None, "{other}");
        }
    }

    #[test]
    fn a_round_is_judged_by_its_bends() {
        let home = (51.3, 9.5);
        let there = away(home, 90.0, 10.0);
        assert!((metres(home, there) - 10_000.0).abs() < 60.0 && there.1 > home.1);
        let straight: Vec<At> = (0..=100).map(|k| away(home, 0.0, k as f64 * 0.1)).collect();
        let bent: Vec<At> = (0..=400).map(|k| { let at = away(home, 0.0, k as f64 * 0.025); (at.0, at.1 + 0.002 * (k as f64 * 0.12).sin()) }).collect();
        assert!(bends(&straight) < 1.0 && bends(&bent) > 60.0, "{} {}", bends(&straight), bends(&bent));
        // There and back is ridden twice, a ring is not.
        let back: Vec<At> = straight.iter().chain(straight.iter().rev()).copied().collect();
        assert!(twice(&back) > 0.3 && twice(&sample().way) < 0.02, "{} {}", twice(&back), twice(&sample().way));
        assert!(worth(90.0, 0.0, 100.0, 100.0) > worth(100.0, 0.25, 100.0, 100.0) && worth(90.0, 0.0, 100.0, 100.0) > worth(95.0, 0.0, 140.0, 100.0));
        assert_eq!(["north", "southeast", "westen", "südwesten"].map(degrees), [0, 135, 270, 225]);
    }

    #[test]
    fn a_ride_is_told_and_goes_along() {
        let ride = sample();
        let line = told(&ride, Some("Rain is likely from about 15:00.".into()));
        assert!(line.starts_with("A round of 104 kilometres, Sir, about 2 hours and 30 minutes, by way of Musterstadt, Neudorf and Altenmuster.") && line.ends_with("Rain is likely from about 15:00. Shall I send the ride to your phone?"), "{line}");
        assert_eq!((lasts(58.0), lasts(61.0), lasts(42.0)), ("1 hour".to_string(), "1 hour".to_string(), "40 minutes".to_string()));
        let link = link(&ride);
        assert!(link.matches("%7C").count() == 2 && link.contains("origin=51.3") && !link.contains(' '), "{link}");
        let file = gpx(&ride);
        assert!(file.matches("<trkpt").count() > 500 && file.contains("</trkseg></trk></gpx>"));
    }

    /// `cargo test --release a_real_round -- --ignored --nocapture`: from a town that is nobody's home.
    #[tokio::test]
    #[ignore]
    async fn a_real_round() {
        for side in [0.0, 90.0, 180.0] {
            let Some((way, km, minutes)) = by((51.3127, 9.4797), corners((51.3127, 9.4797), side, 84.0)).await else { println!("{side}: none"); continue };
            println!("{side}: {km:.0} km, {minutes:.0} min, bends {:.0}, twice {:.0} %", bends(&way), twice(&way) * 100.0);
            tokio::time::sleep(Duration::from_millis(1100)).await;
        }
    }
}
