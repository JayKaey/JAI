//! "Are there northern lights tonight?" (2027-01-02): the strongest hours that the American space weather service foretells for the
//! night, against what it takes where Sir lives.

use crate::kit::say;
use crate::pattern::{re, Regex};
use chrono::{DateTime, Duration, Local, NaiveDateTime, NaiveTime, TimeZone, Utc};
use serde_json::{json, Value};
use std::sync::LazyLock;

pub const TOOL: &str = "northern_lights";

pub fn command(s: &str) -> Option<Value> {
    static ASKED: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:(?:(?:are there|will there be|can i see|could i see|can we see|will i see|is there a chance (?:of|for)|whats the chance (?:of|for)|any|when can i see|do we get)(?: any| some| the)? (?:northern|polar) lights|(?:are|will) the northern lights (?:be )?(?:visible|out|there)|(?:(?:northern|polar) lights|aurora(?: borealis)?) forecast|(?:northern|polar) lights)",
            r"(?: here| from here)?(?: tonight| today| tomorrow| now| this week)?|(?:gibt es|sieht man|kann (?:ich|man)|sehe ich)(?: heute| heute nacht| morgen)?(?: die)? (?:polar|nord)lichter?(?: heute| heute nacht| morgen| hier)*(?: sehen)?)$"
        ))
    });
    ASKED.is_match(s).then(|| json!({}))
}

/// How strong a storm (the Kp index, 0 to 9) has to be for them: for a camera low in the north, and for the eye.
/// (The ring of light lies over 66.5 degrees from the magnetic pole's equator on a quiet night and comes some two degrees nearer with each step.)
fn needed(lat: f64, lon: f64) -> (f64, f64) {
    let (pole, at, turn) = (80.8f64.to_radians(), lat.to_radians(), (lon + 72.7).to_radians());
    let magnetic = (at.sin() * pole.sin() + at.cos() * pole.cos() * turn.cos()).asin().to_degrees();
    let step = |below: f64| ((66.5 - below - magnetic) / 2.05).clamp(0.0, 12.0);
    (step(3.5), step(0.0))
}

/// The strongest three hours of each of the nights ahead: when they begin, and how strong.
fn nights(list: &Value, now: DateTime<Local>) -> Vec<(DateTime<Local>, f64)> {
    let all: Vec<(DateTime<Local>, f64)> = (list.as_array().into_iter().flatten())
        .filter_map(|one| {
            let at = NaiveDateTime::parse_from_str(one["time_tag"].as_str()?, "%Y-%m-%dT%H:%M:%S").ok()?;
            Some((Utc.from_utc_datetime(&at).with_timezone(&Local), one["kp"].as_f64().or_else(|| one["kp"].as_str()?.parse().ok())?))
        })
        .collect();
    // (After midnight the night is still the one that began yesterday.)
    let first = if now.time() < NaiveTime::from_hms_opt(6, 0, 0).unwrap_or_default() { now.date_naive() - Duration::days(1) } else { now.date_naive() };
    (0..3)
        .filter_map(|k| {
            let evening = (first + Duration::days(k)).and_hms_opt(17, 0, 0)?;
            let (from, to) = (evening, evening + Duration::hours(13));
            let of_it = all.iter().filter(|(at, _)| (from..to).contains(&at.naive_local()) && *at + Duration::hours(3) > now);
            of_it.max_by(|a, b| a.1.total_cmp(&b.1)).copied()
        })
        .collect()
}

fn told(nights: &[(DateTime<Local>, f64)], (camera, eye): (f64, f64)) -> String {
    let Some((at, tonight)) = nights.first() else { return say("No forecast for tonight.", "There is no forecast for tonight, Sir.") };
    let round = |kp: f64| format!("{}", kp.round());
    let takes = format!("Strength {} is expected, and here it takes about {}.", round(*tonight), round(camera.min(9.0)));
    let when = at.format("%-H:%M");
    let aloud = if *tonight >= eye {
        format!("Very likely, Sir, if the sky is clear: strongest from about {when}, low in the north and higher. {takes}")
    } else if *tonight >= camera {
        format!("Perhaps, Sir: low in the north from about {when}, and rather for a camera than for the eye. {takes}")
    } else {
        let later = nights.iter().skip(1).find(|(_, kp)| *kp >= camera).map(|(at, _)| format!(" {} looks better.", at.format("%A"))).unwrap_or_default();
        format!("Not tonight, Sir. {takes}{later}")
    };
    let shown: Vec<String> = nights.iter().map(|(at, kp)| format!("{}: Kp {kp:.1}", at.format("%a %-H:%M"))).collect();
    say(format!("{}\nFor a camera here Kp {camera:.1}, for the eye {eye:.1}. Forecast: NOAA.", shown.join("\n")), aloud)
}

pub async fn run() -> Result<String, String> {
    let (lat, lon) = crate::location_engine::home_coords().ok_or("I don't know where you live, Sir.")?;
    if crate::platform::hands_off() {
        return Ok(say("A test asks nobody.", "A test asks nobody, Sir."));
    }
    let asked = crate::websearch::HTTP.get("https://services.swpc.noaa.gov/products/noaa-planetary-k-index-forecast.json").send().await;
    let list: Value = asked.and_then(|r| r.error_for_status()).map_err(|_| "I can't reach the space weather forecast, Sir.")?.json().await.map_err(|_| "I can't read the space weather forecast, Sir.")?;
    Ok(told(&nights(&list, Local::now()), needed(lat.abs(), lon)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn they_are_asked_for() {
        for said in ["are there northern lights tonight", "can i see the northern lights tonight", "will there be northern lights", "northern lights forecast", "gibt es heute polarlichter", "kann man heute nacht polarlichter sehen", "any polar lights here tonight"] {
            assert!(command(said).is_some(), "{said}");
        }
        for other in ["switch to the northern lights theme", "what are northern lights", "show me a picture of northern lights", "turn on the lights tonight"] {
            assert_eq!(command(other), None, "{other}");
        }
    }

    #[test]
    fn the_south_needs_a_stronger_storm() {
        // Tromsø, Hamburg, Munich.
        let of = |lat, lon| needed(lat, lon);
        let (north, middle, south) = (of(69.6, 18.9), of(53.5, 10.0), of(48.1, 11.6));
        assert!(north.1 < 1.0 && (4.0..6.0).contains(&middle.0) && (6.5..8.5).contains(&south.0), "{north:?} {middle:?} {south:?}");
        assert!(middle.1 > middle.0 && south.1 > middle.1);
    }

    #[test]
    fn the_night_is_told_by_its_strongest_hours() {
        let now = Local.with_ymd_and_hms(2027, 1, 2, 19, 0, 0).unwrap();
        let at = |day: u32, hour: u32, kp: f64| json!({ "time_tag": Local.with_ymd_and_hms(2027, 1, day, hour, 0, 0).unwrap().with_timezone(&Utc).format("%Y-%m-%dT%H:%M:%S").to_string(), "kp": kp });
        let list = json!([at(2, 12, 9.0), at(2, 19, 3.0), at(2, 22, 5.67), at(3, 1, 4.0), at(3, 12, 8.0), at(3, 22, 7.33), at(4, 22, 2.0)]);
        let nights = nights(&list, now);
        assert_eq!(nights.iter().map(|(_, kp)| *kp).collect::<Vec<_>>(), [5.67, 7.33, 2.0], "by day nobody sees them");
        assert!(told(&nights, (5.0, 6.7)).contains("rather for a camera"));
        assert!(told(&nights, (3.0, 4.7)).contains("Very likely"));
        let south = told(&nights, (7.0, 8.7));
        assert!(south.contains("Not tonight, Sir. Strength 6 is expected, and here it takes about 7. Sunday looks better."), "{south}");
    }
}
