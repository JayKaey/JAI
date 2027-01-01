//! For the pictures GitHub's simulator takes (`--features demo`, never in the app itself): his page with made-up answers in
//! place of a PC.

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
        "/api/state" if part() != "gate" => json!({
            "role": "sir", "version": env!("CARGO_PKG_VERSION"), "name": "Max Mustermann", "touch": [], "sounds": 0, "state": "idle", "detail": "", "outbox": [], "whatsapp_unread": 2,
            "telemetry": { "cpu_usage_pct": 12, "ram_used_gb": 9.4, "gpu": { "utilization_pct": 3 } }, "guardian": { "processes": [], "notifications": [] },
            "tunnel": { "state": "active" }, "widgets": [{ "name": "battery", "called": "Battery", "stands": true, "tv": true, "screen": false }], "protocols": ["Good night", "Focus"],
            "board": [{ "id": "weather", "title": "Weather", "text": "", "on": "pc", "goes": true }], "views": [{ "id": "earth", "title": "Earth" }, { "id": "chess", "title": "Chess" }],
            "lists": [{ "id": "l", "title": "Shopping", "items": [{ "text": "Milk", "done": false }, { "text": "Bread", "done": true }] }],
            "core": { "colours": { "accent": "#ffd400", "deep": "#ff8a00", "ink": "#eef3f7", "void": "#000000", "alert": "#ff3b30" }, "complex": false, "state": "idle", "mind": [2, 1, 0, 3] },
            "tv": { "known": true, "there": false, "shows": null }, "music": { "app": "Spotify", "title": "A Song", "artist": "A Band", "playing": true, "position": 61.0, "length": 214.0 },
        }),
        "/api/state" => return Some(Answer { status: 403, form: "application/json", body: b"{\"error\":\"log in\"}".to_vec() }),
        "/api/themes" => json!({ "current": "stark_gold", "themes": [{ "id": "stark_gold", "label": "STARK GOLD", "colours": { "accent": "#ffd400", "deep": "#ff8a00", "ink": "#eef3f7", "void": "#000000", "alert": "#ff3b30" } }] }),
        path if path.starts_with("/api/") => json!({ "ok": true }),
        _ => return None,
    }))
}

/// The page opens at that part, with some talk in it.
pub fn page(page: String) -> String {
    let does = match part().as_str() {
        "gate" | "inside" | "touched" => String::new(),
        "talk" => "add('What time is it?', 'sir'); add('It is 9:41, Sir.', 'jai');".into(),
        window if window.starts_with("inside-") => format!("const his = setInterval(() => {{ if (inside) {{ clearInterval(his); look('{0}', '{0}'); }} }}, 300);", &window[7..]),
        "hands" => "$('ear').click();".into(),
        other => format!("show('{other}');"),
    };
    page.replace("</body>", &format!("<script>setTimeout(() => {{ {does} }}, 2500);</script></body>"))
}
