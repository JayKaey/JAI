//! What the PC asks of the phone (`/api/phone/events`), read into a plan. Pure: the iPhone's
//! frameworks that carry a plan out live in `device.rs`. Every kind of the protocol's table is here.

use crate::pair::percent_encode;
use serde_json::Value;

/// The kinds this app announces in its hello.
pub const KINDS: &[&str] = &[
    "call", "facetime", "sms", "whatsapp", "mail", "open_url", "open_app", "maps", "music", "timer", "alarm", "reminder", "torch",
    "brightness", "shortcut", "clipboard", "speak", "show", "locate", "battery", "ring", "volume",
];

#[derive(Debug, Clone, PartialEq)]
pub struct Action {
    pub id: i64,
    pub kind: String,
    pub args: Value,
}

#[derive(Debug, PartialEq)]
pub struct Events {
    pub next: i64,
    pub state: String,
    pub actions: Vec<Action>,
}

pub fn parse_events(body: &str) -> Result<Events, String> {
    let v: Value = serde_json::from_str(body).map_err(|e| e.to_string())?;
    let actions = v["actions"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| {
                    Some(Action { id: x["id"].as_i64()?, kind: x["kind"].as_str()?.to_string(), args: x["args"].clone() })
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(Events { next: v["next"].as_i64().unwrap_or(0), state: v["state"].as_str().unwrap_or("idle").to_string(), actions })
}

#[derive(Debug, PartialEq)]
pub enum Native {
    /// (`query`: what was asked for; `uri`: the thing itself, where he found it; `list`: the playlist a song is to play in, and the rest
    /// of it after that: `mixed`, or as it stands there.)
    Music { cmd: String, query: String, uri: String, list: String, mixed: bool },
    Timer { seconds: u32, label: String },
    /// A notification at the next HH:MM (no Shortcut made).
    Alarm { hour: u32, minute: u32, label: String },
    Reminder { text: String, due: Option<Due> },
    Torch { on: bool, level: f32 },
    Brightness(f32),
    /// To this (0 to 1), or by so much; or back to what it was before it was muted.
    Volume { to: Option<f32>, by: f32, back: bool },
    Clipboard(String),
    Speak(String),
    Show(String),
    Locate,
    Battery,
    /// Find my phone: it rings, vibrates and flashes until touched (half a minute at most).
    Ring,
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub struct Due {
    pub year: i64,
    pub month: i64,
    pub day: i64,
    pub hour: i64,
    pub minute: i64,
}

#[derive(Debug, PartialEq)]
pub enum Plan {
    Url(String),
    /// A name, not a number: Contacts finds the number, then `url_for` builds the link.
    Contact { name: String, kind: String, args: Value },
    Native(Native),
    Fail(String),
}

/// What the settings sheet holds that changes a plan.
#[derive(Default, Clone)]
pub struct Prefs {
    /// The Shortcut that sets an alarm; empty = the app makes a notification instead.
    pub alarm_shortcut: String,
}

fn text(a: &Value, k: &str) -> String {
    match &a[k] {
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

fn number(a: &Value, k: &str) -> Option<f64> {
    match &a[k] {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().replace(',', ".").parse().ok(),
        _ => None,
    }
}

fn flag(a: &Value, k: &str) -> Option<bool> {
    match &a[k] {
        Value::Bool(b) => Some(*b),
        Value::String(s) => match s.trim().to_lowercase().as_str() {
            "true" | "on" | "an" | "ein" | "yes" | "1" => Some(true),
            "false" | "off" | "aus" | "no" | "0" => Some(false),
            _ => None,
        },
        Value::Number(n) => n.as_f64().map(|x| x != 0.0),
        _ => None,
    }
}

/// "+49 170 1234567", "(030) 123-45" are numbers; "Max" and "Mama" are names.
pub fn is_number(s: &str) -> bool {
    let t = s.trim();
    t.chars().filter(|c| c.is_ascii_digit()).count() >= 3
        && t.chars().all(|c| c.is_ascii_digit() || " +-()./".contains(c) || c == '*' || c == '#')
}

pub fn dial_digits(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_digit() || *c == '+').collect()
}

/// The link for a kind once the recipient is a number (or nothing).
pub fn url_for(kind: &str, to: &str, a: &Value) -> Result<String, String> {
    let body = text(a, "body");
    let to = if to.is_empty() { String::new() } else { dial_digits(to) };
    match kind {
        "call" if to.len() >= 3 => Ok(format!("tel:{to}")),
        "call" => Err("No number to call.".into()),
        "facetime" if !to.is_empty() => Ok(format!("facetime:{to}")),
        "facetime" => Err("No number for FaceTime.".into()),
        "sms" if to.is_empty() && body.is_empty() => Err("No recipient and no text.".into()),
        "sms" => Ok(format!("sms:{to}&body={}", percent_encode(&body))),
        "whatsapp" if body.is_empty() && to.is_empty() => Err("No recipient and no text.".into()),
        "whatsapp" => {
            let phone = to.trim_start_matches('+');
            let phone = if phone.is_empty() { String::new() } else { format!("phone={phone}&") };
            Ok(format!("whatsapp://send?{phone}text={}", percent_encode(&body)))
        }
        _ => Err(format!("{kind} has no link")),
    }
}

pub fn plan(act: &Action, prefs: &Prefs) -> Plan {
    let a = &act.args;
    match act.kind.as_str() {
        "call" | "facetime" | "sms" | "whatsapp" => {
            let to = text(a, "to");
            if to.is_empty() || is_number(&to) {
                return match url_for(&act.kind, &to, a) {
                    Ok(u) => Plan::Url(u),
                    Err(e) => Plan::Fail(e),
                };
            }
            Plan::Contact { name: to, kind: act.kind.clone(), args: a.clone() }
        }
        "mail" => {
            let (to, subject, body) = (text(a, "to"), text(a, "subject"), text(a, "body"));
            let mut q = Vec::new();
            if !subject.is_empty() {
                q.push(format!("subject={}", percent_encode(&subject)));
            }
            if !body.is_empty() {
                q.push(format!("body={}", percent_encode(&body)));
            }
            let q = if q.is_empty() { String::new() } else { format!("?{}", q.join("&")) };
            Plan::Url(format!("mailto:{}{q}", to.replace(' ', "")))
        }
        "open_url" => {
            let u = text(a, "url");
            let scheme = u.split_once(':').map(|s| s.0.to_ascii_lowercase()).unwrap_or_default();
            if scheme.is_empty() || !scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c)) {
                Plan::Fail("That is not a link.".into())
            } else if ["javascript", "file", "data"].contains(&scheme.as_str()) {
                Plan::Fail(format!("{scheme}: links are not opened."))
            } else {
                Plan::Url(u)
            }
        }
        "open_app" => {
            let name = text(a, "app");
            match app_url(&name) {
                Some(u) => Plan::Url(u.to_string()),
                None => Plan::Fail(format!("I do not know how to open {name} on iOS.")),
            }
        }
        "maps" => {
            let dest = text(a, "destination");
            if dest.is_empty() {
                return Plan::Fail("No destination.".into());
            }
            let flag = match text(a, "mode").to_lowercase().as_str() {
                "walking" | "walk" | "zu fuß" => "w",
                "transit" | "public" | "bus" | "train" => "r",
                _ => "d",
            };
            Plan::Url(format!("maps://?daddr={}&dirflg={flag}", percent_encode(&dest)))
        }
        "music" => {
            let cmd = text(a, "cmd").to_lowercase();
            if ["play", "pause", "toggle", "next", "previous", "like", "shuffle", "reshuffle", "in_order"].contains(&cmd.as_str()) {
                // (By its name, where he found it.)
                let query = Some(text(a, "name")).filter(|name| !name.is_empty()).unwrap_or_else(|| text(a, "query"));
                Plan::Native(Native::Music { cmd, query, uri: text(a, "uri"), list: text(a, "list"), mixed: flag(a, "shuffled") == Some(true) })
            } else {
                Plan::Fail(format!("Unknown music command {cmd}."))
            }
        }
        "volume" => Plan::Native(Native::Volume { to: number(a, "level").map(|l| (l / 100.0).clamp(0.0, 1.0) as f32), by: number(a, "by").map_or(0.0, |by| (by / 100.0) as f32), back: flag(a, "back") == Some(true) }),
        "timer" => match number(a, "seconds") {
            Some(s) if s >= 1.0 && s <= 86_400.0 * 7.0 => Plan::Native(Native::Timer { seconds: s as u32, label: text(a, "label") }),
            _ => Plan::Fail("A timer needs between 1 second and 7 days.".into()),
        },
        "alarm" => match parse_hhmm(&text(a, "time")) {
            None => Plan::Fail("An alarm needs a time as HH:MM.".into()),
            Some((h, m)) if prefs.alarm_shortcut.is_empty() => Plan::Native(Native::Alarm { hour: h, minute: m, label: text(a, "label") }),
            Some((h, m)) => Plan::Url(shortcut_url(&prefs.alarm_shortcut, &format!("{h:02}:{m:02}"))),
        },
        "reminder" => {
            let t = text(a, "text");
            if t.is_empty() {
                return Plan::Fail("No reminder text.".into());
            }
            let due = text(a, "due");
            Plan::Native(Native::Reminder { text: t, due: if due.is_empty() { None } else { parse_due(&due) } })
        }
        "torch" => match flag(a, "on") {
            Some(on) => Plan::Native(Native::Torch { on, level: number(a, "level").map(|l| l.clamp(0.01, 1.0) as f32).unwrap_or(1.0) }),
            None => Plan::Fail("Torch on or off?".into()),
        },
        "brightness" => match number(a, "level") {
            Some(l) => Plan::Native(Native::Brightness((if l > 1.0 && l <= 100.0 { l / 100.0 } else { l }).clamp(0.0, 1.0) as f32)),
            None => Plan::Fail("No brightness level.".into()),
        },
        "shortcut" => {
            let name = text(a, "name");
            if name.is_empty() {
                Plan::Fail("No Shortcut name.".into())
            } else {
                Plan::Url(shortcut_url(&name, &text(a, "input")))
            }
        }
        "clipboard" => Plan::Native(Native::Clipboard(text(a, "text"))),
        "speak" | "show" if text(a, "text").is_empty() => Plan::Fail("No text.".into()),
        "speak" => Plan::Native(Native::Speak(text(a, "text"))),
        "show" => Plan::Native(Native::Show(text(a, "text"))),
        "locate" => Plan::Native(Native::Locate),
        "battery" => Plan::Native(Native::Battery),
        "ring" => Plan::Native(Native::Ring),
        other => Plan::Fail(format!("The iPhone app does not know the action {other}.")),
    }
}

pub fn shortcut_url(name: &str, input: &str) -> String {
    let inp = if input.is_empty() { String::new() } else { format!("&input=text&text={}", percent_encode(input)) };
    // (x-error: a Shortcut Sir has not made yet comes back as its error, not as silence.)
    format!("shortcuts://x-callback-url/run-shortcut?name={}{inp}&x-success=jai://done&x-error=jai://failed", percent_encode(name))
}

/// "07:30", "7:30", "7", "19.30", "07:30:00" -> (7, 30).
pub fn parse_hhmm(s: &str) -> Option<(u32, u32)> {
    let mut it = s.trim().split([':', '.']);
    let h: u32 = it.next()?.trim().parse().ok()?;
    let m: u32 = match it.next() {
        Some(m) => m.trim().parse().ok()?,
        None => 0,
    };
    (h < 24 && m < 60).then_some((h, m))
}

/// Seconds from `now` (seconds into the day) to the next HH:MM; a time that has just passed is tomorrow's.
pub fn secs_until(h: u32, m: u32, now: u32) -> u32 {
    let t = h * 3600 + m * 60;
    if t > now { t - now } else { t + 86_400 - now }
}

/// "2026-12-10T18:30", "2026-12-10 18:30:00", "2026-12-10" (-> 09:00), any zone suffix ignored (local time).
pub fn parse_due(s: &str) -> Option<Due> {
    let s = s.trim();
    let (date, time) = match s.split_once(['T', ' ']) {
        Some((d, t)) => (d, Some(t)),
        None => (s, None),
    };
    let mut d = date.split('-');
    let (year, month, day): (i64, i64, i64) = (d.next()?.parse().ok()?, d.next()?.parse().ok()?, d.next()?.parse().ok()?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || year < 2000 {
        return None;
    }
    let (hour, minute) = match time {
        Some(t) => {
            let t = t.trim_end_matches('Z').split(['+', '-']).next()?;
            let mut p = t.split(':');
            (p.next()?.parse().ok()?, p.next().unwrap_or("0").parse().ok()?)
        }
        None => (9, 0),
    };
    ((0..24).contains(&hour) && (0..60).contains(&minute)).then_some(Due { year, month, day, hour, minute })
}

/// Spoken app names (English and German) to the URL that opens them.
pub fn app_url(name: &str) -> Option<&'static str> {
    let mut n = name.trim().to_lowercase();
    for p in ["the ", "die ", "der ", "das ", "den "] {
        if let Some(r) = n.strip_prefix(p) {
            n = r.to_string();
        }
    }
    let n = n.trim_end_matches(" app").trim();
    Some(match n {
        "spotify" => "spotify:",
        "youtube" | "you tube" => "youtube://",
        "instagram" | "insta" => "instagram://",
        "whatsapp" | "whats app" => "whatsapp://",
        "music" | "apple music" | "musik" => "music://",
        "maps" | "apple maps" | "karten" => "maps://",
        "google maps" => "comgooglemaps://",
        "waze" => "waze://",
        "notes" | "notizen" => "mobilenotes://",
        "photos" | "fotos" => "photos-redirect://",
        "shortcuts" | "kurzbefehle" => "shortcuts://",
        "settings" | "einstellungen" => "App-Prefs:",
        "mail" | "e-mail" | "email" => "message://",
        "messages" | "nachrichten" | "imessage" | "sms" => "sms:",
        "phone" | "telefon" => "tel:",
        "facetime" => "facetime://",
        "clock" | "uhr" | "alarm" | "wecker" => "clock-alarm://",
        "calendar" | "kalender" => "calshow://",
        "reminders" | "erinnerungen" => "x-apple-reminderkit://",
        "wallet" | "wallet app" => "shoebox://",
        "files" | "dateien" => "shareddocuments://",
        "health" | "gesundheit" => "x-apple-health://",
        "podcasts" => "podcasts://",
        "books" | "bücher" | "buecher" => "ibooks://",
        "home" | "zuhause" => "x-hm://",
        "safari" => "https://",
        "telegram" => "tg://",
        "signal" => "sgnl://",
        "discord" => "discord://",
        "netflix" => "nflx://",
        "tiktok" | "tik tok" => "tiktok://",
        "twitter" | "x" => "twitter://",
        "snapchat" => "snapchat://",
        "reddit" => "reddit://",
        "uber" => "uber://",
        "chrome" => "googlechromes://",
        "gmail" => "googlegmail://",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn act(kind: &str, args: Value) -> Action {
        Action { id: 1, kind: kind.into(), args }
    }
    fn p(kind: &str, args: Value) -> Plan {
        plan(&act(kind, args), &Prefs::default())
    }

    #[test]
    fn events_body_is_read_and_bad_entries_dropped() {
        let e = parse_events(r#"{"next":18,"state":"thinking","actions":[{"id":17,"kind":"torch","args":{"on":true}},{"kind":"x"},{"id":"z"}]}"#).unwrap();
        assert_eq!((e.next, e.state.as_str(), e.actions.len()), (18, "thinking", 1));
        assert_eq!(e.actions[0].kind, "torch");
        assert_eq!(parse_events(r#"{"next":3}"#).unwrap().actions.len(), 0);
        assert!(parse_events("<html>").is_err());
    }

    #[test]
    fn call_by_number_and_by_name() {
        assert_eq!(p("call", json!({"to":"+49 170 123-4567"})), Plan::Url("tel:+491701234567".into()));
        assert!(matches!(p("call", json!({"to":"Max"})), Plan::Contact { name, .. } if name == "Max"));
        assert!(matches!(p("call", json!({})), Plan::Fail(_)));
        assert_eq!(p("call", json!({"to":112})), Plan::Url("tel:112".into()));
        assert_eq!(p("facetime", json!({"to":"0301234"})), Plan::Url("facetime:0301234".into()));
    }

    #[test]
    fn sms_and_whatsapp_carry_the_encoded_text() {
        assert_eq!(p("sms", json!({"to":"0171 5551","body":"Bin da & komme"})), Plan::Url("sms:01715551&body=Bin%20da%20%26%20komme".into()));
        assert_eq!(p("whatsapp", json!({"to":"+49171","body":"Hi"})), Plan::Url("whatsapp://send?phone=49171&text=Hi".into()));
        assert_eq!(p("whatsapp", json!({"body":"Hi"})), Plan::Url("whatsapp://send?text=Hi".into()));
        assert!(matches!(p("sms", json!({})), Plan::Fail(_)));
        assert_eq!(url_for("sms", "0171", &json!({"body":"ä"})).unwrap(), "sms:0171&body=%C3%A4");
    }

    #[test]
    fn mail_omits_empty_parts() {
        assert_eq!(p("mail", json!({"to":"max@example.org"})), Plan::Url("mailto:max@example.org".into()));
        assert_eq!(
            p("mail", json!({"to":"max@example.org","subject":"Hallo Welt","body":"a b"})),
            Plan::Url("mailto:max@example.org?subject=Hallo%20Welt&body=a%20b".into())
        );
    }

    #[test]
    fn urls_are_checked() {
        assert_eq!(p("open_url", json!({"url":"https://example.org/a?b=1"})), Plan::Url("https://example.org/a?b=1".into()));
        assert!(matches!(p("open_url", json!({"url":"javascript:alert(1)"})), Plan::Fail(_)));
        assert!(matches!(p("open_url", json!({"url":"file:///etc/passwd"})), Plan::Fail(_)));
        assert!(matches!(p("open_url", json!({"url":"no scheme"})), Plan::Fail(_)));
    }

    #[test]
    fn maps_modes() {
        assert_eq!(p("maps", json!({"destination":"Musterstadt Bahnhof"})), Plan::Url("maps://?daddr=Musterstadt%20Bahnhof&dirflg=d".into()));
        assert_eq!(p("maps", json!({"destination":"X","mode":"walking"})), Plan::Url("maps://?daddr=X&dirflg=w".into()));
        assert_eq!(p("maps", json!({"destination":"X","mode":"transit"})), Plan::Url("maps://?daddr=X&dirflg=r".into()));
        assert!(matches!(p("maps", json!({})), Plan::Fail(_)));
    }

    #[test]
    fn apps_by_spoken_name_in_two_languages() {
        assert_eq!(p("open_app", json!({"app":"Spotify"})), Plan::Url("spotify:".into()));
        assert_eq!(p("open_app", json!({"app":"die Kalender App"})), Plan::Url("calshow://".into()));
        assert_eq!(p("open_app", json!({"app":"Einstellungen"})), Plan::Url("App-Prefs:".into()));
        assert!(matches!(p("open_app", json!({"app":"Bundesliga Pokal 3000"})), Plan::Fail(_)));
    }

    #[test]
    fn music_commands() {
        assert!(matches!(p("music", json!({"cmd":"next"})), Plan::Native(Native::Music { .. })));
        assert!(matches!(p("music", json!({"cmd":"dance"})), Plan::Fail(_)));
    }

    #[test]
    fn timers_accept_numbers_and_strings_and_refuse_nonsense() {
        assert_eq!(p("timer", json!({"seconds":600,"label":"Tee"})), Plan::Native(Native::Timer { seconds: 600, label: "Tee".into() }));
        assert_eq!(p("timer", json!({"seconds":"90"})), Plan::Native(Native::Timer { seconds: 90, label: String::new() }));
        assert!(matches!(p("timer", json!({"seconds":0})), Plan::Fail(_)));
        assert!(matches!(p("timer", json!({"seconds":-5})), Plan::Fail(_)));
        assert!(matches!(p("timer", json!({})), Plan::Fail(_)));
    }

    #[test]
    fn alarm_via_shortcut_or_notification() {
        assert_eq!(p("alarm", json!({"time":"7:05"})), Plan::Native(Native::Alarm { hour: 7, minute: 5, label: String::new() }));
        let with = plan(&act("alarm", json!({"time":"06:30"})), &Prefs { alarm_shortcut: "JAI Alarm".into() });
        assert_eq!(with, Plan::Url("shortcuts://x-callback-url/run-shortcut?name=JAI%20Alarm&input=text&text=06%3A30&x-success=jai://done&x-error=jai://failed".into()));
        assert!(matches!(p("alarm", json!({"time":"25:00"})), Plan::Fail(_)));
        assert!(matches!(p("alarm", json!({})), Plan::Fail(_)));
    }

    #[test]
    fn times_and_waiting_seconds() {
        assert_eq!(parse_hhmm("07:30:00"), Some((7, 30)));
        assert_eq!(parse_hhmm("19.45"), Some((19, 45)));
        assert_eq!(parse_hhmm("7"), Some((7, 0)));
        assert_eq!(parse_hhmm("24:00"), None);
        assert_eq!(parse_hhmm("ab"), None);
        assert_eq!(secs_until(7, 0, 6 * 3600), 3600);
        assert_eq!(secs_until(7, 0, 7 * 3600), 86_400);
        assert_eq!(secs_until(0, 0, 23 * 3600 + 3000), 600);
    }

    #[test]
    fn reminder_due_formats() {
        assert_eq!(parse_due("2026-12-10T18:30:00"), Some(Due { year: 2026, month: 12, day: 10, hour: 18, minute: 30 }));
        assert_eq!(parse_due("2026-12-10 08:05"), Some(Due { year: 2026, month: 12, day: 10, hour: 8, minute: 5 }));
        assert_eq!(parse_due("2026-12-10T18:30:00+01:00"), Some(Due { year: 2026, month: 12, day: 10, hour: 18, minute: 30 }));
        assert_eq!(parse_due("2026-12-10"), Some(Due { year: 2026, month: 12, day: 10, hour: 9, minute: 0 }));
        assert_eq!(parse_due("2026-13-10"), None);
        assert_eq!(parse_due("tomorrow"), None);
        assert!(matches!(p("reminder", json!({"text":"Milch","due":"2026-12-10T18:30"})), Plan::Native(Native::Reminder { due: Some(_), .. })));
        assert!(matches!(p("reminder", json!({"text":"Milch"})), Plan::Native(Native::Reminder { due: None, .. })));
        assert!(matches!(p("reminder", json!({})), Plan::Fail(_)));
    }

    #[test]
    fn torch_brightness_and_the_rest() {
        assert_eq!(p("torch", json!({"on":true})), Plan::Native(Native::Torch { on: true, level: 1.0 }));
        assert_eq!(p("torch", json!({"on":"aus"})), Plan::Native(Native::Torch { on: false, level: 1.0 }));
        assert_eq!(p("torch", json!({"on":true,"level":5})), Plan::Native(Native::Torch { on: true, level: 1.0 }));
        assert!(matches!(p("torch", json!({})), Plan::Fail(_)));
        assert_eq!(p("brightness", json!({"level":0.4})), Plan::Native(Native::Brightness(0.4)));
        assert_eq!(p("brightness", json!({"level":50})), Plan::Native(Native::Brightness(0.5)));
        assert_eq!(p("clipboard", json!({"text":"x"})), Plan::Native(Native::Clipboard("x".into())));
        assert_eq!(p("locate", json!({})), Plan::Native(Native::Locate));
        assert_eq!(p("battery", Value::Null), Plan::Native(Native::Battery));
        assert!(matches!(p("speak", json!({})), Plan::Fail(_)));
        assert_eq!(p("show", json!({"text":"hi"})), Plan::Native(Native::Show("hi".into())));
        assert!(matches!(p("selfdestruct", json!({})), Plan::Fail(_)));
    }

    #[test]
    fn shortcut_run() {
        assert_eq!(
            p("shortcut", json!({"name":"Licht","input":"an"})),
            Plan::Url("shortcuts://x-callback-url/run-shortcut?name=Licht&input=text&text=an&x-success=jai://done&x-error=jai://failed".into())
        );
        assert!(matches!(p("shortcut", json!({})), Plan::Fail(_)));
    }

    #[test]
    fn every_announced_kind_has_a_plan() {
        for k in KINDS {
            assert!(!matches!(p(k, json!({})), Plan::Fail(m) if m.contains("does not know")), "{k}");
        }
    }

    #[test]
    fn numbers_versus_names() {
        assert!(is_number("+49 (0) 30 123-45"));
        assert!(!is_number("Max"));
        assert!(!is_number("12"));
        assert!(!is_number("Max 123"));
    }
}
