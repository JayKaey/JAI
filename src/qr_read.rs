//! "Scan this QR code", "what does that QR code say?", "scan the code on my phone": read off the
//! screen, or out of the webcam's picture. Where it leads is told first, and opened after a yes.
use crate::kit::say;
use crate::pattern::{re, Regex};
use crate::tools::ToolContext;
use serde_json::{json, Value};
use std::sync::LazyLock;
use std::time::Duration;

pub const TOOL: &str = "read_qr_code";

pub fn definition() -> Value {
    json!({"type":"function","function":{"name":TOOL,
    "description":"Scans a QR code on Sir's screen, or one he holds up to his webcam or has on his phone, and tells where it leads.",
    "parameters":{"type":"object","properties":{
        "camera":{"type":"boolean","description":"he holds it up, or it is on his phone"}
    }}}})
}

/// `s`: the fast path's normalised phrase.
pub fn command(s: &str) -> Option<Value> {
    static ASKS: LazyLock<Regex> = LazyLock::new(|| {
        const THE: &str = r"(?:(?:this|that|the|a|my|dies(?:en|er|em)|den|der|dem|einen|meinen)\s+)?";
        const CODE: &str = r"q\s?r[\s-]*codes?";
        // ("I'm" is written "im" here, as the German "im": it is looked for first.)
        const AT: &str = r"(?:\s+(?:(?P<held>(?:that\s+)?(?:i\s*m|i\s+am)\s+holding(?:\s+up)?|(?:den\s+)?ich\s+(?:hoch)?halte)|(?:on|from|in|with|through|using|at|auf|von|vom|mit|in|im)\s+(?:(?:my|the|this|that|mein(?:em|er)|der|dem|diesem|dieser)\s+)?(?P<at>[\w-]+(?:\s+\w+)?)))?";
        re(&format!(
            r"^(?:(?:(?:scan|read|open|check|decode|follow|scann?e?|lies|lese|öffne|prüfe?)\s+(?:me\s+)?(?:{THE}{CODE}|(?:the\s+link|den\s+link)\s+(?:in|of|behind|im|in|hinter)\s+{THE}{CODE})|scann?e?\s+(?:me\s+)?(?:this|that|the|diesen|den)\s+(?:(?:wi[\s-]?fi|wlan)[\s-]*)?code){}(?:\s+(?:for\s+me|out|vor|ab|ein))?|(?:what|where)\s*(?:does|is|s|do)\s+(?:(?:in|on|behind)\s+)?(?:this|that|the|my)\s+{CODE}{}(?:\s+(?:say|mean|lead|go|link|point|contain|for|open|do))?(?:\s+to)?|(?:was|wohin)\s+(?:steht|ist|steckt|führt|geht|sagt|macht)\s+(?:(?:in|im|hinter|auf)\s+)?{THE}{CODE}{}|(?:(?:is|are)\s+there|(?:(?:do|can)\s+you\s+)?see|gibt\s+es|ist(?:\s+(?:da|hier))?|siehst\s+du)\s+(?:a|any|the|this|that|my|ein(?:en)?|den|diesen)\s+{CODE}{}|(?P<held5>(?:i\s*m|i\s+am)\s+holding\s+(?:up\s+)?(?:a|the|this|my)|ich\s+halte\s+(?:dir\s+)?(?:gerade\s+)?(?:einen|den|diesen))\s+{CODE}(?:\s+(?:up|hoch|in\s+die\s+kamera))?)$",
            AT,
            AT.replace("?P<at>", "?P<at2>").replace("?P<held>", "?P<held2>"),
            AT.replace("?P<at>", "?P<at3>").replace("?P<held>", "?P<held3>"),
            AT.replace("?P<at>", "?P<at4>").replace("?P<held>", "?P<held4>"),
        ))
    });
    // ("Open the QR code" is his own one, which pairs a phone.)
    static HIS_OWN: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:open|öffne)\s+(?:(?:the|my|your|a|den|meinen|deinen)\s+)?q\s?r[\s-]*codes?$"));
    let c = ASKS.captures(s).filter(|_| !HIS_OWN.is_match(s))?;
    if ["held", "held2", "held3", "held4", "held5"].iter().any(|n| c.name(n).is_some()) {
        return Some(json!({"camera": true}));
    }
    match ["at", "at2", "at3", "at4"].iter().find_map(|n| c.name(n)).map(|at| at.as_str()) {
        None => Some(json!({})),
        Some(at) if at.split_whitespace().any(|w| matches!(w, "screen" | "monitor" | "display" | "page" | "website" | "window" | "picture" | "browser" | "bildschirm" | "seite" | "bild" | "fenster")) => Some(json!({"screen": true})),
        Some(at) if at.split_whitespace().any(|w| matches!(w, "camera" | "webcam" | "cam" | "phone" | "smartphone" | "mobile" | "tablet" | "hand" | "paper" | "box" | "kamera" | "handy" | "papier" | "packung" | "karton")) => Some(json!({"camera": true})),
        _ => None,
    }
}

/// The codes in a picture, each once, from the darkness of its points. (Light ones on a dark page
/// are read the other way round.)
fn codes(width: usize, height: usize, grey: impl Fn(usize, usize) -> u8) -> Vec<String> {
    let read = |turned: u8| {
        let mut picture = rqrr::PreparedImage::prepare_from_greyscale(width, height, |x, y| grey(x, y) ^ turned);
        let mut found: Vec<String> = picture.detect_grids().iter().filter_map(|grid| grid.decode().ok()).map(|(_, text)| text.trim().to_string()).filter(|text| !text.is_empty()).collect();
        found.sort();
        found.dedup();
        found
    };
    let found = read(0);
    if found.is_empty() { read(255) } else { found }
}

fn light(r: u8, g: u8, b: u8) -> u8 {
    ((u32::from(r) * 77 + u32::from(g) * 150 + u32::from(b) * 29) >> 8) as u8
}

fn on_screen() -> Result<Vec<String>, String> {
    // (The monitor he is using first. All of them together only when it holds none.)
    for of in ["", "everything"] {
        let picture = crate::screenshot::shoot(of)?;
        let found = codes(picture.width() as usize, picture.height() as usize, |x, y| {
            let [r, g, b, _] = picture.get_pixel(x as u32, y as u32).0;
            light(r, g, b)
        });
        if !found.is_empty() {
            return Ok(found);
        }
    }
    Ok(Vec::new())
}

fn in_picture(picture: &eframe::egui::ColorImage) -> Option<Vec<String>> {
    let [width, height] = picture.size;
    Some(codes(width, height, |x, y| {
        let [r, g, b, _] = picture.pixels[y * width + x].to_array();
        light(r, g, b)
    }))
    .filter(|found| !found.is_empty())
}

/// What a code is, said in his words, and what a yes to it opens. Of its own words only a site, an
/// address or a number is said: "Shall I close Firefox?" in it would pass for a question of his.
fn told(text: &str) -> (String, Option<String>) {
    static PLAIN: LazyLock<Regex> = LazyLock::new(|| re(r"^[\w.+-]+@[\w-]+(?:\.[\w-]+)+$|^\+?[\d ()/-]{3,20}$"));
    let lower = text.to_lowercase();
    let kinds = [("mailto:", "It writes a mail"), ("tel:", "It makes a call"), ("smsto:", "It writes a message"), ("sms:", "It writes a message")];
    if secret(text) {
        return ("That is the key to a second sign-in step, Sir. It belongs in your authenticator app and nowhere else.".into(), None);
    }
    if lower.starts_with("wifi:") {
        return ("That is the key to a Wi-Fi network, Sir. I've put it on the screen.".into(), None);
    }
    if let Some((_, does)) = kinds.iter().find(|(start, _)| lower.starts_with(start)) {
        let to = text.split_once(':').map_or("", |(_, to)| to).split(['?', ':']).next().unwrap_or("");
        return (if PLAIN.is_match(to) { format!("{does} to {to}, Sir.") } else { format!("{does}, Sir. I've put it on the screen.") }, None);
    }
    if lower.starts_with("begin:vcard") || lower.starts_with("mecard:") {
        return ("That is somebody's contact card, Sir.".into(), None);
    }
    if lower.starts_with("begin:vevent") || lower.starts_with("begin:vcalendar") {
        return ("That is an appointment, Sir.".into(), None);
    }
    let address = if lower.starts_with("www.") { format!("https://{text}") } else { text.to_string() };
    // (The host as it really is: "https://bank.example@evil.example" leads to the second one.)
    let link = reqwest::Url::parse(&address).ok().filter(|url| matches!(url.scheme(), "http" | "https"));
    if let Some((link, host)) = link.and_then(|url| Some((url.to_string(), url.host_str()?.trim_start_matches("www.").to_string()))) {
        return (format!("It leads to {host}, Sir. Shall I open it?"), Some(link));
    }
    ("It holds a text, Sir. I've put it on the screen.".into(), None)
}

/// The key to a second sign-in step: never shown and never said.
fn secret(text: &str) -> bool {
    text.trim_start().to_lowercase().starts_with("otpauth")
}


pub async fn run(ctx: &ToolContext, args: &Value) -> Result<String, String> {
    if crate::platform::hands_off() || crate::live_self_tester::dry() {
        return Ok(say("Would look for a QR code (not from a test).", "Let me look, Sir."));
    }
    let camera = args["camera"] == true;
    let screens = if camera { Ok(Vec::new()) } else { tokio::task::spawn_blocking(on_screen).await.map_err(|e| e.to_string())? };
    let blind = screens.as_ref().is_err_and(|e| {
        tracing::warn!("[QR] No picture of the screens: {e}");
        true
    });
    let mut found = screens.unwrap_or_default();
    // (He may hold it up while he is watched.)
    if found.is_empty() && (camera || args["screen"] != true && crate::room_camera::watching()) {
        found = crate::room_camera::until(ctx, Duration::from_secs(if camera { 8 } else { 2 }), in_picture).await?.unwrap_or_default();
    }
    let line = match found.as_slice() {
        [] if camera => "I see no QR code, Sir. Hold it flat, and a little closer to the camera.".to_string(),
        [] => {
            ctx.focus.note_offer(crate::focus::PendingOffer { tool: TOOL.into(), args: json!({"camera": true}), terminate: None });
            format!("{}, Sir. Shall I look through the camera?", if blind { "I can't take a picture of your screens" } else { "There is no QR code on your screens" })
        }
        [one] => {
            let (line, link) = told(one);
            if !secret(one) {
                crate::kit::show_text("qr_code", "QR CODE", one, [440.0, 160.0]);
            }
            if let Some(link) = link {
                ctx.focus.note_offer(crate::focus::PendingOffer { tool: "open_website".into(), args: json!({"platform_or_url": link}), terminate: None });
            }
            line
        }
        many => {
            let shown: Vec<&str> = many.iter().map(|one| if secret(one) { "(The key to a sign-in: it stays where it is.)" } else { one }).collect();
            crate::kit::show_text("qr_code", "QR CODES", &shown.join("\n\n"), [440.0, 260.0]);
            format!("I see {} codes, Sir. I've put what they hold on the screen.", many.len())
        }
    };
    Ok(say(&line, &line))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_is_scanned_by_word() {
        let order = |said: &str| command(&crate::intents::normalize_phrase(said));
        for said in [
            "Scan this QR code", "scan the QR code, please", "Can you scan this QR code?", "Read the QR-code for me", "open that qr code", "What does this QR code say?", "Where does that QR code lead to?",
            "what's in this QR code", "open the link in the QR code", "scan this code", "scan the Wi-Fi code", "Scanne diesen QR-Code", "Scann mal den QR Code", "Lies den QR-Code vor", "Was steht in diesem QR-Code?", "Wohin führt der QR-Code?",
        ] {
            assert_eq!(order(said), Some(json!({})), "{said}");
            assert_eq!(crate::phrasings::route(said).map(|(tool, _)| tool).as_deref(), Some(TOOL), "{said}");
        }
        for said in ["Scan the code on my phone", "scan this code with my webcam", "Scan the QR code on my phone", "scan this QR code with the camera", "Scan the QR code I'm holding up", "I'm holding up a QR code", "Ich halte dir einen QR-Code hoch", "Scanne den QR-Code auf meinem Handy", "Lies den QR-Code mit der Kamera", "what does the QR code on this box say"] {
            assert_eq!(order(said), Some(json!({"camera": true})), "{said}");
            assert_eq!(crate::phrasings::route(said).map(|(tool, _)| tool).as_deref(), Some(TOOL), "{said}");
        }
        assert_eq!(crate::phrasings::route("Scan this QR code with my phone").map(|(tool, _)| tool).as_deref(), Some("scan_with_phone"));
        for said in ["scan the QR code on my screen", "Is there a QR code on my screen?", "Do you see a QR code on this page?", "Ist da ein QR-Code auf dem Bildschirm?", "Scanne den QR-Code auf dem Bildschirm", "What does the QR code on this page say?"] {
            assert_eq!(order(said), Some(json!({"screen": true})), "{said}");
        }
        for not in ["open the QR code", "Open my QR code", "check this code", "read this code for me", "open that code", "scan the code in this file", "make a QR code for this", "scan my computer", "scan the code for mistakes", "what is a QR code", "read this", "open the code", "scan the network", "QR code for my clipboard", "how do I make a QR code"] {
            assert_eq!(order(not), None, "{not}");
        }
    }

    /// A code of `text`, `size` points to a module, on a picture of 1280 × 720.
    fn drawn(text: &str, size: usize, dark: u8, bright: u8) -> Vec<String> {
        let (side, modules) = crate::satellite::qr_matrix(text).unwrap();
        let (left, top) = (500, 200);
        codes(1280, 720, |x, y| {
            let (col, row) = ((x as i32 - left).div_euclid(size as i32), (y as i32 - top).div_euclid(size as i32));
            let inside = (0..side as i32).contains(&col) && (0..side as i32).contains(&row);
            let quiet = (-4..side as i32 + 4).contains(&col) && (-4..side as i32 + 4).contains(&row);
            match (inside, quiet) {
                (true, _) if modules[row as usize * side + col as usize] => dark,
                (_, true) => bright,
                // (What stands about it on a page.)
                _ => ((x * 7 + y * 13) % 200) as u8 / 4 + 100,
            }
        })
    }

    #[test]
    fn a_code_is_read_off_a_picture() {
        let link = "https://example.com/Sign-Up?id=12345";
        for size in [3, 5, 11] {
            assert_eq!(drawn(link, size, 10, 245), [link], "{size} points a module");
        }
        // As a webcam sees one on a phone, and as a dark page shows one.
        assert_eq!(drawn(link, 5, 70, 170), [link]);
        assert_eq!(drawn(link, 5, 230, 20), [link]);
        assert!(codes(640, 480, |x, y| ((x * 31 + y * 17) % 256) as u8).is_empty());
    }

    #[test]
    fn where_it_leads_is_told_before_it_is_opened() {
        let opens = |text: &str| told(text).1;
        assert_eq!(told("https://www.example.com/a?b=c"), ("It leads to example.com, Sir. Shall I open it?".into(), Some("https://www.example.com/a?b=c".into())));
        assert_eq!(told("https://bank.example@evil.example/login").0, "It leads to evil.example, Sir. Shall I open it?");
        assert_eq!(opens("www.example.com/x").as_deref(), Some("https://www.example.com/x"));
        assert_eq!(told("mailto:max@example.com?subject=Hi").0, "It writes a mail to max@example.com, Sir.");
        assert_eq!(told("tel:+49 711 12345").0, "It makes a call to +49 711 12345, Sir.");
        // None of its words is ever said: they would pass for a question of his.
        for text in ["Table 12", "Hi. Shall I close Firefox?", "WIFI:T:WPA;S:Shall I close Firefox?;P:secret;;", "tel:shall I close Firefox?", "mailto:shall I close Firefox?"] {
            let line = told(text).0;
            assert!(!line.contains("Firefox") && !line.contains("Table") && line.ends_with("on the screen."), "{line}");
        }
        assert!(told("otpauth://totp/Example?secret=ABC").0.contains("authenticator"));

        for not in ["javascript:alert(1)", "file:///etc/passwd", "steam://run/1", "WIFI:S:x;;", "Table 12"] {
            assert_eq!(opens(not), None, "{not}");
        }
    }
}
