//! For the pictures GitHub's simulator takes (`--features demo`, never in the app itself): the app with made-up answers in place of
//! a PC.

use crate::door::Answer;
use serde_json::json;

/// The part of the page the picture is of: `--demo <part>`. ("inside": no made-up answers, but J.A.I. himself in the app;
/// "inside-earth": with that window of his.)
pub fn part() -> String {
    std::env::args().skip_while(|a| a != "--demo").nth(1).unwrap_or_else(|| "talk".into())
}

pub fn answer(path: &str) -> Option<Answer> {
    if part().starts_with("inside") {
        return None;
    }
    Some(Answer::json(&match path {
        // (Without the PC: what plays on the device itself, and Sir's playlists.)
        "/api/state" if part() == "music" => json!({ "role": "sir", "inside": true, "name": "Max Mustermann", "state": "idle", "playlists": (["Rock Classics", "Gym", "Focus", "Road Trip"].map(|name| json!({ "name": name, "uri": "spotify:playlist:ExamplePlaylistId00000" }))) }),
        "/api/state" if part() == "lost" => return Some(Answer { status: 503, form: "application/json", body: b"{}".to_vec() }),
        "/api/state" if part() != "gate" => json!({
            "role": "sir", "version": env!("CARGO_PKG_VERSION"), "name": "Max Mustermann", "touch": ["Earth"], "sounds": 0, "state": "idle", "detail": "", "outbox": [], "whatsapp_unread": 2,
            "telemetry": { "cpu_usage_pct": 12, "ram_used_gb": 9.4, "gpu": { "utilization_pct": 3 } }, "guardian": { "processes": [], "notifications": [] },
            "tunnel": { "state": "active" }, "widgets": [{ "name": "battery", "called": "Battery", "stands": true, "tv": true, "screen": false }], "protocols": ["Good night", "Focus"],
            "board": [{ "id": "weather", "title": "Weather", "text": "", "on": "pc", "goes": true }], "views": [{ "id": "earth", "title": "Earth" }, { "id": "chess", "title": "Chess" }],
            "lists": [{ "id": "l", "title": "Shopping", "items": [{ "text": "Milk", "done": false }, { "text": "Bread", "done": true }] }],
            "core": { "colours": { "accent": "#ffd400", "deep": "#ff8a00", "ink": "#eef3f7", "void": "#000000", "alert": "#ff3b30" }, "complex": false, "state": "idle", "mind": [2, 1, 0, 3] },
            "tv": { "known": true, "there": false, "shows": null }, "workout": { "scheduled": [{ "date": "2027-01-02", "title": "Legs", "uid": "u" }], "records": [{ "exercise": "Squat", "estimated_1rm": 112.5 }, { "exercise": "Bench press", "estimated_1rm": 84.0 }], "progression": [{ "exercise": "Squat", "date": "2026-10-04", "estimated_1rm": 92.0 }, { "exercise": "Squat", "date": "2026-11-01", "estimated_1rm": 99.0 }, { "exercise": "Squat", "date": "2026-11-22", "estimated_1rm": 97.5 }, { "exercise": "Squat", "date": "2026-12-28", "estimated_1rm": 112.5 }, { "exercise": "Bench press", "date": "2026-12-20", "estimated_1rm": 84.0 }] },
            "music": { "app": "Spotify", "title": "A Song", "artist": "A Band", "playing": true, "position": 61.0, "length": 214.0 },
        }),
        "/api/state" => return Some(Answer { status: 403, form: "application/json", body: b"{\"error\":\"log in\"}".to_vec() }),
        "/api/themes" => json!({ "current": "stark_gold", "themes": [{ "id": "stark_gold", "label": "STARK GOLD", "colours": { "accent": "#ffd400", "deep": "#ff8a00", "ink": "#eef3f7", "void": "#000000", "alert": "#ff3b30" } }] }),
        "/api/phone/app" => json!({ "app": env!("CARGO_PKG_VERSION"), "until": 1_799_404_860, "newest": "3.999.0", "doing": null, "why": "" }),
        "/api/phones" => json!({ "short": false, "phones": [{ "id": "a", "label": "iPhone", "here": true, "seen": 1_798_800_000 }, { "id": "b", "label": "iPad", "here": false, "seen": 1_798_790_000 }, { "id": "c", "label": "Chrome on Windows", "here": false, "seen": 1_798_000_000 }] }),
        "/api/settings" => json!({ "rows": [
            { "group": "LOOK", "name": "Theme", "explain": "The colours of everything he shows.", "kind": "pick", "value": { "at": "stark_gold", "all": [["stark_gold", "STARK GOLD"], ["mono", "MONO"]] } },
            { "group": "LOOK", "name": "Core", "explain": "The instrument of rings, or his mind as a globe cut open.", "kind": "keys", "value": [["SIMPLE", false], ["COMPLEX", true]] },
            { "group": "LOOK", "name": "Opacity", "explain": "How solid the black behind his light is. Lower lets your wallpaper through, Wallpaper Engine's too.", "kind": "size", "value": [0.8, 0.15, 1.0] },
            { "group": "LOOK", "name": "How he addresses you", "explain": "Sir, your name or anything else; empty, and he leaves the title out.", "kind": "text", "value": "Sir" },
            { "group": "LOOK", "name": "Display finish", "explain": "Scan lines, a fine grain and darker edges: the HUD reads as light on glass.", "kind": "switch", "value": true },
            { "group": "SCREENS", "name": "Corner orb", "explain": "The orb comes out to a corner while your windows cover the core.", "kind": "switch", "value": false },
            { "group": "VOICE", "name": "Only obey me", "explain": "He answers to your voice alone, and learns it as you speak.", "kind": "switch", "value": true },
            { "group": "PRESENCE", "name": "Idle screen", "explain": "Unused for five minutes, the HUD dims to the clock.", "kind": "switch", "value": true },
            { "group": "NOTICES", "name": "Call mode", "explain": "While you are in a call he says nothing unprompted.", "kind": "switch", "value": true },
            { "group": "TOOLS", "name": "Remember my music", "explain": "The songs you listen to, kept on this PC alone.", "kind": "switch", "value": true } ] }),
        "/api/cooking" => json!({ "dish": "Pancakes", "from": "example.com", "at": 2, "timer": "20 minutes", "needs": ["100 g flour", "2 eggs", "300 ml milk"],
            "steps": ["Whisk the flour, the eggs and the milk.", "Let the batter rest for 20 minutes.", "Fry them one after the other."] }),
        "/api/today" => json!({ "day": "Monday, 4 January", "weather": "3 \u{b0}, cloudy",
            "school": { "day": "today", "lessons": [
                { "from": "8:00", "to": "9:35", "what": "Physics", "room": "R104", "off": false, "changed": false, "now": true },
                { "from": "9:55", "to": "10:40", "what": "English", "room": "R012", "off": true, "changed": false, "now": false },
                { "from": "10:45", "to": "11:30", "what": "Maths", "room": "R210", "off": false, "changed": true, "now": false }] },
            "due": [{ "id": "a", "exam": true, "subject": "Biology", "text": "", "when": "Thu 7 Jan" }, { "id": "b", "exam": false, "subject": "English", "text": "page 12, exercise 3", "when": "tomorrow" }],
            "events": [{ "what": "Dentist", "when": "15:30", "where": "" }], "reminders": [{ "what": "water the plants", "when": "18:00" }] }),
        "/api/alarms" => alarms(),
        path if path.starts_with("/api/") => json!({ "ok": true }),
        _ => return None,
    }))
}

/// A list of alarms of the made-up Sir's. ("rings": the last of them in a moment, for the phone to ring with.)
fn alarms() -> serde_json::Value {
    let alarm = |key: &str, time: &str, days: &[u8], repeat: &str, label: &str, on: bool, day: &str, why: &str| json!({ "key": key, "time": time, "days": days, "repeat": repeat, "label": label, "on": on, "adjust": key == "a", "sound": "", "snooze": 9, "music": null, "next": format!("2027-01-04T{}:00", if why.is_empty() { time } else { "08:25" }), "day": day, "at": if part() == "night" { crate::alarms::now() as i64 + 3_600_000 } else { 1_799_047_500_000 }, "why": why });
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs() as i64 + 30;
    // (One that goes by his day, and what the next days begin with.)
    let mut by_day = alarm("e", "06:35", &[0, 1, 2, 3, 4], "every weekday", "", true, "on Monday", "");
    (by_day["before"], by_day["counts"], by_day["first"]) = (json!(75), json!("lesson"), json!({ "what": "Maths", "at": "07:50" }));
    let begins = |day: u8, hour: &str, name: &str, what: &str| json!({ "at": format!("2027-01-0{}T{hour}:00", day + 4), "day": name, "weekday": day, "what": what });
    let days = [begins(0, "07:50", "on Monday", "Maths"), begins(1, "09:45", "on Tuesday", "Physics"), begins(2, "07:50", "on Wednesday", "German"), begins(3, "08:40", "on Thursday", "English")];
    json!({
        "ahead": { "lesson": days, "date": [], "any": days }, "coming": [{ "at": "2037-01-05T06:35:00", "name": "", "what": "Maths at 07:50" }, { "at": "2037-01-06T08:30:00", "name": "", "what": "Physics at 09:45" }],
        "inside": false, "school": true, "rows": [], "news": null, "error": null, "stamp": "1.1",
        "alarms": [by_day, alarm("a", "06:45", &[0, 1, 2, 3, 4], "every weekday", "School", true, "on Monday", "Maths and German cancelled; first real lesson Physics at 09:45"), alarm("b", "09:30", &[5, 6], "on weekends", "", true, "tomorrow", ""), alarm("c", "18:15", &[], "once", "Gym", false, "", "")],
        "rings": if part() == "rings" { json!([{ "id": "11111111-1111-4111-8111-111111111111", "title": "Good morning, Sir", "at": crate::alarms::written_hour(at as f64), "sound": "Daybreak.caf", "snooze": 1 }, { "id": "22222222-2222-4222-8222-222222222222", "title": "School", "time": "06:45", "days": [0, 1, 2, 3, 4], "sound": "", "snooze": 9 }]) } else { json!([]) },
    })
}

/// One of the app's own pages, as its part is called: "own-settings".
#[cfg(target_os = "ios")]
pub fn own() -> Option<crate::pages::Id> {
    use crate::pages::Id;
    Some(match part().strip_prefix("own-")? {
        "settings" => Id::Settings,
        "look" => Id::His("LOOK".into()),
        "colours" => Id::Colours,
        "lists" => Id::Lists,
        "today" => Id::Today,
        "show" => Id::Show,
        "interpret" => Id::Interpret,
        "cook" => Id::Cook,
        "where" => Id::Where,
        "devices" => Id::Devices,
        "password" => Id::Password,
        "workout" => Id::Workout,
        "scan" => Id::Scan,
        _ => Id::Send,
    })
}

/// What the PC would send for a window of his: all of it, and then a piece at the lower right.
#[cfg(target_os = "ios")]
#[allow(deprecated)]
pub fn drawing(w: f64, h: f64) -> Vec<Vec<u8>> {
    use objc2_core_foundation::{CGPoint, CGRect, CGSize};
    use objc2_foundation::NSString;
    use objc2_ui_kit::*;
    let piece = |x: f64, y: f64, size: CGSize, icon: &str, colour: &UIColor| {
        UIGraphicsBeginImageContext(size);
        UIColor::blackColor().setFill();
        UIRectFill(CGRect::new(CGPoint::new(0.0, 0.0), size));
        colour.setFill();
        UIRectFill(CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(size.width, 9.0)));
        let sign = UIImage::systemImageNamed(&NSString::from_str(icon)).map(|i| i.imageWithTintColor(colour));
        // (At the upper left: the right way up, and not mirrored.)
        sign.inspect(|i| i.drawInRect(CGRect::new(CGPoint::new(40.0, 40.0), CGSize::new(size.width / 3.0, size.width / 4.0))));
        let picture = UIGraphicsGetImageFromCurrentImageContext();
        UIGraphicsEndImageContext();
        let mut all: Vec<u8> = [x, y, size.width, size.height, w, h].iter().flat_map(|n| (*n as u16).to_le_bytes()).collect();
        all.extend(picture.and_then(|p| p.jpeg_representation(0.8)).map(|d| d.to_vec()).unwrap_or_default());
        all
    };
    vec![
        piece(0.0, 0.0, CGSize::new(w, h), "textformat.abc", &UIColor::systemYellowColor()),
        piece(w / 2.0, h * 0.75, CGSize::new(w / 2.0, h / 4.0), "1.square", &UIColor::systemOrangeColor()),
    ]
}
