//! ESP32 orders. Requests can select hardware, change the design or prepare a
//! build. No tool call or voice phrase is a flash confirmation.
use crate::circuits::{self, Recipe, MODULES};
use crate::pattern::Regex;
use serde_json::{json, Value};
use std::sync::LazyLock;

pub const TOOL: &str = "esp32_project";

pub fn definition() -> Value {
    json!({"type":"function","function":{"name":TOOL,
    "description":"Detect an ESP32, show wiring, write and build sketches, review an upload or open the serial monitor for sensor readings.",
    "parameters":{"type":"object","required":["action"],"properties":{
        "action":{"type":"string","enum":["open","scan","select","port","wire","code","add","omit","pin","save","load","build","upload","custom","monitor","disconnect"]},
        "board":{"type":"string","enum":["classic","doit","s3","c3","c6","nano","auto"]},
        "modules":{"type":"array","items":{"type":"string","enum":MODULES}},
        "interval_ms":{"type":"integer"},"pixels":{"type":"integer"},
        "signal":{"type":"string"},"pin":{"type":"string"},
        "port_index":{"type":"integer","minimum":1},"path":{"type":"string"},"task":{"type":"string"}
    }}}})
}

pub fn only_looks(action: &str) -> bool {
    matches!(action, "open" | "scan" | "wire" | "code" | "monitor")
}

fn board_name(s: &str, compact: &str) -> Option<&'static str> {
    [
        ("nano", "nano"),
        ("doit", "doit"),
        ("devkitv1", "doit"),
        ("s3", "s3"),
        ("sthree", "s3"),
        ("sdrei", "s3"),
        ("c3", "c3"),
        ("cthree", "c3"),
        ("cdrei", "c3"),
        ("c6", "c6"),
        ("csix", "c6"),
        ("csechs", "c6"),
        ("classic", "classic"),
        ("wroom32", "classic"),
        ("devkitc", "classic"),
    ]
    .into_iter()
    .find_map(|(part, key)| {
        let variant = matches!(key, "c3" | "s3" | "c6");
        let found = if variant {
            s.split([' ', '-']).any(|w| w == part) || compact.split("32").nth(1).is_some_and(|tail| tail.trim_start_matches("board").starts_with(part))
        } else {
            compact.contains(part)
        };
        found.then_some(key)
    })
}

fn components(s: &str, compact: &str) -> Vec<&'static str> {
    let word = |options: &[&str]| s.split_whitespace().any(|w| options.contains(&w));
    let mut list = vec![];
    for &m in MODULES {
        let found = match m {
            "LED" => word(&["led", "blink", "blinks", "blinken", "blinking", "blinkt"]) || (s.contains("l e d") && !s.contains("o l e d")),
            "Button" => word(&["button", "pushbutton", "switch", "knopf", "taster", "druckknopf"]),
            "Piezo" => word(&["piezo", "buzzer", "summer", "piezoelectric"]),
            "Photoresistor" => word(&["photoresistor", "ldr", "fotowiderstand"]),
            "Potentiometer" => word(&["potentiometer", "poti", "pot"]),
            "WS2812B" => compact.contains("ws2812") || compact.contains("neopixel"),
            "SG90" => compact.contains("sg90") || word(&["servo", "servomotor"]),
            "DHT11" => compact.contains("dht11") || compact.contains("dhteleven") || compact.contains("dhtelf"),
            "DHT22" => compact.contains("dht22") || compact.contains("dhttwentytwo") || compact.contains("dhtzweiundzwanzig"),
            "HC-SR04" => compact.contains("hcsr04") || word(&["ultrasonic", "ultraschallsensor"]),
            "SSD1306" => compact.contains("ssd1306") || ((compact.contains("oled") || compact.contains("ohled")) && !compact.contains("sh1106")),
            "I2C scanner" => ["i2cscanner", "isquaredcscanner", "scanmyi2c", "scanthei2c", "i2cscan", "itwocscanner"].iter().any(|w| compact.contains(w)),
            _ => compact.contains(&m.to_ascii_lowercase()),
        };
        if found {
            list.push(m)
        }
    }
    if list.contains(&"WS2812B") && !s.contains("separate led") {
        list.retain(|&m| m != "LED");
    }
    if list.is_empty() && (s.contains("weather station") || s.contains("wetterstation")) {
        list.extend(["BME280", "SSD1306"]);
    }
    list
}

pub fn command(s: &str, raw: &str) -> Option<Value> {
    parse(s, raw, crate::esp_desk::recent())
}

fn parse(s: &str, raw: &str, active: bool) -> Option<Value> {
    let s = s.strip_prefix("jay ").unwrap_or(s);
    let has = |ws: &[&str]| ws.iter().any(|w| s.contains(w));
    if !active && !has(&["esp", "e s p", "es p", "e sp", "sp 32", "sp32", "e.s.p"]) {
        return None;
    }
    let compact = s.replace([' ', '-', '.'], "");
    let named = ["esp32", "espthirtytwo", "espzweiunddreißig", "espzweiunddreissig"].iter().any(|n| compact.contains(n))
        || s.split_whitespace().any(|w| w == "sp32")
        || s.contains("sp 32");
    if !named && !active {
        return None;
    }
    let text = raw.trim().to_lowercase();
    if has(&["don t ", "do not ", "never ", "nicht ", "keinen ", "without uploading", "without flashing"])
        || text.starts_with("no ")
        || text.contains("don't ")
        || text.contains("don’t ")
    {
        return None;
    }
    let starts = |ws: &[&str]| ws.iter().any(|w| s.starts_with(w));
    let board = board_name(s, &compact);
    let intent = |a| Some(json!({"action":a}));
    let serial = has(&["serial monitor", "serial output", "serial readings", "seriellen monitor", "serieller monitor", "serielle ausgabe"]);
    if serial || (named && has(&["sensor readings", "messwerte"])) {
        if starts(&["close ", "stop ", "disconnect ", "hide ", "schließe ", "schliesse ", "beende ", "trenne "]) {
            return intent("disconnect");
        }
        if starts(&["open ", "start ", "show ", "view ", "read ", "monitor ", "öffne ", "zeige ", "zeig ", "lies "])
            || matches!(compact.as_str(), "esp32serialmonitor" | "espthirtytwoserialmonitor" | "serialmonitor")
        {
            return intent("monitor");
        }
    }
    if named {
        if starts(&["extend ", "customize ", "customise ", "have the workshop ", "ask the workshop ", "erweitere ", "program a custom ", "write a custom "]) {
            return Some(json!({"action":"custom","task":raw}));
        }
        if starts(&["use ", "select ", "choose ", "set ", "nimm ", "wähle ", "benutze ", "i have ", "my board is "]) {
            if let Some((_, n)) = s.rsplit_once("port ") {
                if let Ok(index) = n.trim().parse::<usize>() {
                    return Some(json!({"action":"port","port_index":index}));
                }
            }
            if has(&["automatic", "automatisch", "auto detect", "board auto"]) {
                return Some(json!({"action":"select","board":"auto"}));
            }
            if let Some(b) = board {
                return Some(json!({"action":"select","board":b}));
            }
        }
        if has(&[
            "detect",
            "find my",
            "look for",
            "scan for",
            "rescan",
            "scan esp",
            "which board",
            "is connected",
            "disconnected",
            "is my esp",
            "erkenn",
            "suche",
            "angeschlossen",
        ]) && !compact.contains("i2c")
        {
            return intent("scan");
        }
        if starts(&["open ", "load ", "use ", "import ", "lade ", "öffne "]) && raw.to_ascii_lowercase().contains(".ino") {
            static FILE: LazyLock<Regex> = LazyLock::new(|| {
                Regex::new(r#"(?i)(?:^|[\s"“])((?:[a-z]:[\\/]|~?[\\/]|(?:documents|downloads|desktop)[\\/])[^"”\n\r<>|?*]+?\.ino)\b"#).unwrap()
            });
            return Some(json!({"action":"load","path":FILE.captures(raw).map(|c|c[1].to_owned())}));
        }
        if has(&["last project", "last sketch", "previous project", "letztes projekt"]) {
            return intent("load");
        }
    }
    let follow = matches!(
        s,
        "build it"
            | "compile it"
            | "compile that"
            | "build the sketch"
            | "verify the sketch"
            | "save the sketch"
            | "save this sketch"
            | "save it"
            | "upload it"
            | "flash it"
            | "install it"
            | "show the wiring"
            | "how do i wire it"
            | "show me the code"
            | "show the code"
            | "show me the wiring"
            | "show me the sketch"
            | "zeig mir den code"
            | "zeig mir die verkabelung"
            | "zeige die verkabelung"
            | "kompiliere es"
            | "lade es hoch"
    );
    if named || follow {
        if starts(&["prepare upload", "prepare the upload", "upload ", "install ", "flash ", "spiele ", "lade es hoch", "lade das programm auf "]) {
            return intent("upload");
        }
        if starts(&["compile ", "build the ", "build my ", "build it", "verify ", "kompilier", "prüfe den sketch"]) {
            return intent("build");
        }
        if starts(&["save ", "export ", "speicher"]) {
            return intent("save");
        }
    }
    if (active || named) && starts(&["move ", "switch the ", "put the ", "change the ", "use gpio ", "lege "]) && has(&["gpio", "pin "]) {
        static PIN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:gpio|pin)\s*([ad]?\d+)\b").unwrap());
        let signal = s
            .split_whitespace()
            .find(|w| matches!(*w, "led" | "button" | "servo" | "echo" | "trig" | "pot" | "light" | "pixel" | "dht" | "piezo" | "onewire" | "in1" | "in2"))?;
        return Some(json!({"action":"pin","signal":signal.to_ascii_uppercase(),"pin":PIN.captures(s)?[1].to_ascii_uppercase()}));
    }
    let add = starts(&["add ", "include ", "also add ", "füge ", "ergänze "]);
    let omit = starts(&["remove ", "drop ", "leave out ", "entferne "]);
    if !named && !follow && !(add || omit) {
        return None;
    }
    let modules = components(s, &compact);
    if !named && !follow {
        let part_at_end = modules.iter().any(|m| compact.ends_with(&m.to_ascii_lowercase().replace([' ', '-'], "")))
            || [" oled", " servo", " buzzer", " taster", " knopf", " piezo", " neopixel"].iter().any(|w| s.ends_with(w));
        if modules.is_empty() || !(part_at_end || has(&["to it", "to the sketch", "to the project", "to the circuit", "from it", "hinzu", "from the circuit"])) {
            return None;
        }
    }
    let write = starts(&["write ", "code ", "create ", "make ", "generate ", "program ", "schreib", "erstelle ", "programmiere "]);
    let custom = has(&[" when ", " whenever ", " if ", " unless ", " until ", " sobald ", " wenn ", "wifi", "wi-fi", "bluetooth", "mqtt", "web server"]);
    if write && named && (custom || (modules.is_empty() && !has(&["this sketch", "the sketch", "this project", "my esp32 program"]))) {
        return Some(json!({"action":"custom","task":raw}));
    }
    if named
        && modules.is_empty()
        && !write
        && !follow
        && !has(&[
            "wire",
            "wiring",
            "circuit",
            "program",
            "project",
            "sketch",
            "workbench",
            "desk",
            "board",
            "code",
            "module",
            "anschließ",
            "verbinde",
            "verkabel",
            "werkbank",
        ])
    {
        return None;
    }
    let action = if add {
        "add"
    } else if omit {
        "omit"
    } else if write {
        "save"
    } else if starts(&["show ", "zeig "]) && has(&["code", "sketch"]) {
        "code"
    } else if modules.is_empty() && !follow {
        "open"
    } else {
        "wire"
    };
    let mut args = json!({"action":action,"modules":modules});
    if let Some(b) = board {
        args["board"] = json!(b);
    }
    static BLINK: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)(?:every|alle|each|interval(?: of)?)\s*(\d+(?:[.,]\d+)?|one|half a)\s*(ms|milliseconds?|millisekunden|s|seconds?|sekunden?)\b")
            .unwrap()
    });
    static PIXELS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(\d+)\s*(?:leds|pixels|neopixels|ws2812)").unwrap());
    if let Some(c) = BLINK.captures(raw) {
        let amount = match &c[1].to_lowercase()[..] {
            "one" => 1.,
            "half a" => 0.5,
            v => v.replace(',', ".").parse::<f64>().ok()?,
        };
        let factor = if c[2].to_lowercase().starts_with('m') { 1. } else { 1000. };
        args["interval_ms"] = json!((amount * factor).round() as u64);
    } else if modules.contains(&"LED") && s.split_whitespace().any(|w| w.starts_with("blink")) {
        args["interval_ms"] = json!(500);
    }
    if modules.contains(&"WS2812B") {
        if let Some(c) = PIXELS.captures_iter(s).find(|c| {
            let before = s[..c.get(1).unwrap().start()].trim_end();
            !before.ends_with("esp") && !before.ends_with("e s p")
        }) {
            args["pixels"] = json!(c[1].parse::<u64>().ok()?)
        }
    }
    Some(args)
}

pub fn revise(previous: &Recipe, args: &Value) -> Result<Recipe, String> {
    let action = args["action"].as_str().unwrap_or_default();
    let mut r = previous.clone();
    if let Some(items) = args["modules"].as_array().filter(|v| !v.is_empty()) {
        if !matches!(action, "add" | "omit") {
            r = Recipe::default();
        }
        for item in items {
            let name = item.as_str().and_then(circuits::module).ok_or("Unknown module. Use its part number, or ask the Workshop to extend this project.")?;
            if action == "omit" {
                r.parts.retain(|&m| m != name)
            } else if !r.has(name) {
                r.parts.push(name)
            }
        }
        if action == "omit" {
            r.pins.retain(|(signal, _)| uses_signal(&r.parts, signal));
        }
    }
    if action == "pin" {
        let signal = args["signal"].as_str().unwrap_or_default().to_ascii_uppercase();
        let pin = args["pin"].as_str().unwrap_or_default().to_ascii_uppercase();
        if !uses_signal(&r.parts, &signal) {
            return Err("That signal isn't in this circuit.".into());
        }
        r.pins.retain(|(k, _)| k != &signal);
        r.pins.push((signal, pin));
    }
    if !args["interval_ms"].is_null() {
        r.interval = Some(args["interval_ms"].as_u64().and_then(|v| v.try_into().ok()).ok_or("Give the blink interval in milliseconds.")?);
    }
    if !args["pixels"].is_null() {
        r.pixels = args["pixels"].as_u64().and_then(|v| v.try_into().ok()).ok_or("Give the number of pixels.")?;
    }
    Ok(r)
}

fn uses_signal(parts: &[&str], signal: &str) -> bool {
    let module = match signal {
        "LED" => "LED",
        "BUTTON" => "Button",
        "POT" => "Potentiometer",
        "LIGHT" => "Photoresistor",
        "PIEZO" => "Piezo",
        "SERVO" => "SG90",
        "PIXEL" => "WS2812B",
        "ONEWIRE" => "DS18B20",
        "IN1" | "IN2" => "DRV8833",
        "ECHO" | "TRIG" => "HC-SR04",
        "DHT" => return parts.contains(&"DHT11") || parts.contains(&"DHT22"),
        _ => return false,
    };
    parts.contains(&module)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ask(text: &str, active: bool) -> Option<Value> {
        parse(&crate::intents::normalize_phrase(text), text, active)
    }

    #[test]
    fn serial_monitor_followups_require_a_desk_and_never_grant_a_connection() {
        for text in ["show the serial output", "open the serial monitor"] {
            assert!(ask(text, false).is_none());
            assert_eq!(ask(text, true), Some(json!({"action":"monitor"})));
        }
        for text in ["Show sensor readings from my ESP 32", "ESP thirty two serial monitor", "Zeig mir die ESP32 Messwerte"] {
            assert_eq!(ask(text, false), Some(json!({"action":"monitor"})), "{text}");
        }
        assert_eq!(ask("Schließe den seriellen Monitor", true), Some(json!({"action":"disconnect"})));
        assert_eq!(ask("Write a custom ESP32 program that prints to the serial monitor", false).unwrap()["action"], "custom");
        for text in ["don't open the ESP32 serial monitor", "show readings from my weather station", "move my second monitor"] {
            assert!(!ask(text, true).is_some_and(|a| a["action"] == "monitor"));
        }
    }

    #[test]
    fn module_followups_need_a_recent_desk_and_keep_board_numbers_out_of_pixel_counts() {
        for (text, part) in [("Add a temperature sensor, a DHT22", "DHT22"), ("Add a button", "Button"), ("Remove the OLED", "SSD1306")] {
            assert_eq!(ask(text, true).unwrap()["modules"], json!([part]));
            assert!(ask(text, false).is_none());
        }
        for text in ["Add a button to my website", "Add a DHT22 to my shopping list", "Remove an LED from my cart"] {
            assert!(ask(text, true).is_none());
        }
        for text in ["Show ESP32 WS2812B wiring", "Show ESP 32 WS2812B wiring", "Show E S P 32 WS2812B wiring"] {
            assert!(ask(text, false).unwrap()["pixels"].is_null());
        }
        assert_eq!(ask("Show ESP32 wiring for 32 WS2812B pixels", false).unwrap()["pixels"], 32);
    }

    #[test]
    fn esp32_understands_board_names_firmware_and_followups() {
        for (text, board) in [
            ("Use the ESP32-S3", "s3"),
            ("Select ESP 32 board C3", "c3"),
            ("Wähle ESP32 C6", "c6"),
            ("Use my Nano ESP32", "nano"),
            ("Use an ESP32 DevKit V1", "doit"),
            ("Choose ESP32 board DevKitC", "classic"),
            ("Select ESP32 board auto", "auto"),
        ] {
            let a = ask(text, false).unwrap();
            assert_eq!(a["action"], "select", "{text}");
            assert_eq!(a["board"], board, "{text}");
        }
        let a = ask("Write a sketch for my ESP thirty-two with a D H T 22 and an OLED.", false).unwrap();
        assert_eq!(a["modules"], json!(["DHT22", "SSD1306"]));
        assert_eq!(a["action"], "save");
        assert!(ask("ESP32 wiring for DS3231", false).unwrap()["board"].is_null());
        assert_eq!(ask("Wire a D H T twenty two and an O L E D to my E S P thirty two", false).unwrap()["modules"], json!(["DHT22", "SSD1306"]));
        assert_eq!(ask("Show me the code", true).unwrap()["action"], "code");
        assert_eq!(ask("Zeig mir die Verkabelung", true).unwrap()["action"], "wire");
        assert_eq!(ask("Write ESP32 code to blink when the button is pressed", false).unwrap()["action"], "custom");
        assert!(ask("Show me the code", false).is_none());
        let a = ask("Make my ESP32 blink every 0.25 seconds", false).unwrap();
        assert_eq!(a["interval_ms"], 250);
        assert_eq!(a["modules"], json!(["LED"]));
        assert_eq!(ask("Show me how to wire an HC-SR04 to an ESP32", false).unwrap()["modules"], json!(["HC-SR04"]));
        assert_eq!(ask("Select ESP32 port 2", false).unwrap()["port_index"], 2);
        for (s, action) in [("Add a button to it", "add"), ("Move the LED to GPIO 27", "pin"), ("Compile it", "build"), ("Upload it", "upload")] {
            assert_eq!(ask(s, true).unwrap()["action"], action);
            assert!(ask(s, false).is_none());
        }
        for s in [
            "Don't upload it",
            "Never flash my ESP32",
            "I bought a board game",
            "install it tomorrow",
            "What is an ESP32?",
            "can i delete an ESP32 file",
            "switch to Minecraft",
        ] {
            assert!(ask(s, true).is_none(), "{s}");
        }
    }

    #[test]
    fn desk_buttons_match_their_voice_orders() {
        for &part in MODULES {
            for (verb, action) in [("Add", "add"), ("Remove", "omit")] {
                let a = ask(&format!("{verb} ESP32 module {part}"), true).unwrap();
                assert_eq!(a["action"], action, "{part}");
                assert_eq!(a["modules"], json!([part]), "{part}");
            }
        }
        for (order, action) in [
            ("Detect my ESP32", "scan"),
            ("Save my ESP32 sketch", "save"),
            ("Compile my ESP32 sketch", "build"),
            ("Prepare the upload to my ESP32", "upload"),
            ("Open the ESP32 workbench", "open"),
        ] {
            assert_eq!(ask(order, true).unwrap()["action"], action, "{order}");
        }
    }

    #[test]
    fn pin_moves_change_the_code_and_the_diagram_together() {
        let board = circuits::board("classic").unwrap();
        let base = Recipe { parts: vec!["LED", "Button"], ..Default::default() };
        let move_pin = |s| revise(&base, &ask(s, true).unwrap()).unwrap();
        let sketch = circuits::generate(board, &move_pin("move the LED to GPIO 27")).unwrap();
        assert!(sketch.code.contains("PIN_LED = 27;") && sketch.wires.iter().any(|w| w[0] == "GPIO 27" && w[2].starts_with("LED")));
        for s in ["move the LED to GPIO 0", "move the LED to GPIO 34", "move the LED to GPIO 21"] {
            assert!(circuits::generate(board, &move_pin(s)).is_err(), "{s}");
        }
        let r = revise(&base, &ask("Add a DHT 22 to the sketch", true).unwrap()).unwrap();
        let modified = revise(&r, &ask("Remove the button from the circuit", true).unwrap()).unwrap();
        assert!(modified.has("LED") && modified.has("DHT22") && !modified.has("Button"));
    }
}
