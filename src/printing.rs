//! Centauri 2 print desk. Model checks and slicing estimates are separate.
//! There is no printer connection or path for running G-code.
use crate::{features::user_folder, mesh_io, print_check, print_job};
use regex::Regex;
use serde_json::{json, Value};
use std::fs::File;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::LazyLock;

pub const TOOL: &str = "print_desk";

pub fn definition() -> Value {
    json!({"type":"function","function":{"name":TOOL,
    "description":"ELEGOO Centauri 2 3D printing. Check a part's dimensions, the current 3D model, latest STL or G-code estimates, make a printable parts tray, track filament or troubleshoot a print.",
    "parameters":{"type":"object","required":["action"],"properties":{
        "action":{"type":"string","enum":["guide","adhesion","warping","stringing","fit","model","stl","gcode","tray","spools","set_spool","quote","used"]},
        "mm":{"type":"array","description":"Outside width, depth and height in mm","items":{"type":"number"},"minItems":3,"maxItems":3},
        "path":{"type":"string","description":"Named local file. Omit for latest."},
        "material":{"type":"string","enum":print_job::TYPES},
        "grams":{"type":"number"},"eur_kg":{"type":"number"}
    }}}})
}

pub fn only_looks(action: &str) -> bool {
    !matches!(action, "set_spool" | "used" | "tray")
}

pub struct Sheet {
    pub item: String,
    pub answer: String,
    pub body: String,
    pub placement: Option<print_check::Placement>,
    pub estimate: Option<print_job::Estimate>,
}

impl Sheet {
    pub fn new(item: impl Into<String>, answer: impl Into<String>, body: impl Into<String>) -> Self {
        Self { item: item.into(), answer: answer.into(), body: body.into(), placement: None, estimate: None }
    }

    pub fn measured(item: impl Into<String>, fit: print_check::Fit) -> Self {
        let [w, d, h] = fit.placement.original;
        let mut sheet = Self::new(
            item,
            fit.summary,
            format!("{w:.2} × {d:.2} × {h:.2} mm    (width × depth × height)\n{}\nConfirm the orientation, clearances and supports in the slicer.", fit.detail),
        );
        sheet.placement = Some(fit.placement);
        sheet
    }
}

fn dimensions(raw: &str) -> Option<[f32; 3]> {
    static SIZE: LazyLock<Regex> = LazyLock::new(|| {
        let n = r"(\d+(?:[.,]\d+)?)\s*(mm|cm|inches|inch|in\b|millimet(?:ers?|res?)|centimet(?:ers?|res?)|zoll)?";
        let by = r"\s*(?:x|×|by|times|mal)\s*";
        Regex::new(&format!(r"(?i)(?:^|[\s(]){n}{by}{n}{by}{n}\b")).unwrap()
    });
    let text = crate::drill::measurements(raw);
    let c = SIZE.captures(&text)?;
    let before = text[..c.get(1)?.start()].trim_end();
    if before.ends_with("minus") || before.ends_with('-') || before.ends_with(char::is_numeric) {
        return None;
    }
    let unit = [6, 4, 2].into_iter().find_map(|i| c.get(i)).map_or("mm", |u| u.as_str());
    let read = |i| {
        let unit = c.get(i + 1).map_or(unit, |u| u.as_str()).to_lowercase();
        let k = if unit.starts_with('c') {
            10.
        } else if unit.starts_with(['i', 'z']) {
            25.4
        } else {
            1.
        };
        Some(c.get(i)?.as_str().replace(',', ".").parse::<f32>().ok()? * k)
    };
    Some([read(1)?, read(3)?, read(5)?])
}

pub fn command(s: &str, raw: &str) -> Option<Value> {
    let s = s.strip_prefix("jay ").unwrap_or(s);
    if s.starts_with("what if ") || s.starts_with("what about ") || s.starts_with("and at ") || s.starts_with("und bei ") {
        if let Some(size) = crate::gui::maker::printer_size() {
            if let Some(mm) = adjust(s, size) {
                return Some(json!({"action":"fit","mm":mm}));
            }
        }
    }
    let has = |words: &[&str]| words.iter().any(|w| s.contains(w));
    if has(&["kilo", "kg", "gram"]) || s.strip_suffix('g').is_some_and(|p| p.ends_with(' ') || p.ends_with(char::is_numeric)) {
        if let Some(args) = crate::gui::maker::printer_estimate().and_then(|e| e.follow_up(raw)) {
            return Some(args);
        }
    }
    if has(&["pla-", "placf", "petg", "tpu", "spool", "spule", "filament", " gram", "g of "])
        || s.split_whitespace().any(|word| matches!(word, "pla" | "g"))
    {
        if let Some(args) = print_job::command(raw) {
            return Some(args);
        }
        if has(&[
            "spools",
            "spulen",
            "filament left",
            "much filament do i have",
            "filament stock",
            "filament habe ich",
            "filament inventory",
            "filamentbestand",
        ]) {
            return Some(json!({"action":"spools"}));
        }
    }
    let about = has(&[
        "centauri 2",
        "centauri two",
        "centauri zwei",
        "3d print",
        "3 d print",
        "3d druck",
        "3 d druck",
        "print desk",
        "print bed",
        "print plate",
        "druckbett",
        "druckplatte",
        "printable",
    ]);
    let tray = has(&["parts tray", "printable tray", "kleinteileschale", "sortierschale", "tray stl"]);
    if tray && (s.starts_with("make ") || s.starts_with("create ") || s.starts_with("design ") || s.starts_with("erstelle ")) {
        return Some(json!({"action":"tray","mm":dimensions(raw)}));
    }
    let desk = || crate::gui::maker::printer_open();
    if about || has(&["print", "druck"]) || (s.ends_with(" fit") && desk()) {
        if let Some(mm) = dimensions(raw) {
            return Some(json!({"action":"fit","mm":mm}));
        }
    }
    let asks = has(&[
        "check ",
        "inspect ",
        "how long",
        "estimate",
        "how much",
        "fit",
        "analyse ",
        "analyze ",
        "prüf",
        "passt",
        "wie lange",
        "wie viel",
        "can i print",
    ]);
    let stl = s.split([' ', '.', '-']).any(|w| w == "stl") || has(&["s t l"]);
    let code = has(&["gcode", "g code", "g-code"]);
    if asks && (stl || code) {
        static FILE: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(
                r#"(?i)(?:^|[\s"“])((?:[a-z]:[\\/]|~?[\\/]|(?:documents|downloads|desktop)[\\/])[^"”\n\r<>|?*]+?\.(?:stl|gcode)|[\w.-]+\.(?:stl|gcode))\b"#,
            )
            .unwrap()
        });
        let path = FILE.captures(raw).map(|c| c[1].to_owned());
        if path.is_none() && raw.to_ascii_lowercase().contains(if code { ".gcode" } else { ".stl" }) {
            return None;
        }
        return Some(json!({"action":if code {"gcode"} else {"stl"},"path":path}));
    }
    if asks && has(&["this model", "current model", "the open model", "this part", "dieses modell", "das modell"]) && has(&["print", "druck", "fit", "passt"]) {
        return Some(json!({"action":"model"}));
    }
    // A broad phrase such as "it's lifting" refers to a print only at the print desk.
    let action = if has(&["first layer", "erste schicht", "ersten schicht", "bed adhesion"])
        || ((about || has(&["my print", "filament"]) || desk()) && has(&["not sticking", "isn t sticking", "won t stick", "haftet nicht", "hält nicht"]))
    {
        "adhesion"
    } else if has(&["my print", "my 3d", "mein druck", "filament", "warping on", "stringing on"]) || about || desk() {
        if has(&["stringing", "strings between", "zieht fäden", "fäden beim", "fäden ziehen"]) {
            "stringing"
        } else if has(&["warping", "lifting", "curling", "warped", "löst sich", "ecken heben", "verzieht"]) {
            "warping"
        } else if about
            && has(&[
                "open ",
                "show ",
                "help",
                "first print",
                "get started",
                "set up",
                "setup",
                "profile",
                "settings",
                "what can",
                "how big",
                "how do",
                "guide",
                "hilfe",
                "zeig",
                "ersten druck",
                "wie groß",
                "öffne",
                "beginner",
                "start with",
                "build volume",
                "printable area",
            ])
        {
            "guide"
        } else {
            return None;
        }
    } else {
        return None;
    };
    Some(json!({"action":action}))
}

// Explicit what-ifs only change the dimensions on the desk. They never resize
// a studio model or replace the STL on disk.
fn adjust(s: &str, [x, d, h]: [f32; 3]) -> Option<[f32; 3]> {
    match s {
        "what if i put it on its side" | "what if i turn it on its side" => return Some([h, d, x]),
        "what if i lay it on its back" => return Some([x, h, d]),
        "what if i lay it flat" => {
            return Some(if h <= x.min(d) {
                [x, d, h]
            } else if d <= x {
                [x, h, d]
            } else {
                [h, d, x]
            })
        }
        _ => {}
    }
    static SCALE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(?:what if i scale it to|what about(?: at)?|and at|und bei) (\d+(?:\.\d+)?)\s*(?:%|percent|per cent|prozent)(?: scale)?$").unwrap()
    });
    let percentage = SCALE.captures(&crate::drill::measurements(s))?[1].parse::<f32>().ok()?;
    (0.0 < percentage && percentage <= 1000.0).then(|| [x, d, h].map(|n| n * percentage / 100.))
}

fn models() -> PathBuf {
    user_folder("Documents").join("JAI Models")
}

fn read_file(a: &Value, ext: &str) -> Result<Sheet, String> {
    let matches = |p: &std::path::Path| p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case(ext)) && p.is_file();
    let path = if let Some(path) = a["path"].as_str().filter(|s| !s.trim().is_empty()) {
        crate::features::resolve_path(path).filter(|p| matches(p)).ok_or_else(|| format!("I couldn't find that .{ext} file. Give me the full local path."))?
    } else {
        [user_folder("Downloads"), models()]
            .into_iter()
            .filter_map(|dir| std::fs::read_dir(dir).ok())
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|p| matches(p) && !p.is_symlink())
            .max_by_key(|p| p.metadata().and_then(|m| m.modified()).ok())
            .ok_or_else(|| format!("I couldn't find a .{ext} file in Downloads or Documents/JAI Models. Give me the full path."))?
    };
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let file = File::open(&path).map_err(|e| e.to_string())?;
    if ext == "gcode" {
        return print_job::read(file, &name).map_err(|e| e.to_string());
    }
    const MAX: u64 = 64 * 1024 * 1024;
    let mut bytes = Vec::new();
    file.take(MAX + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX {
        return Err("This STL is larger than 64 MiB. Check the original in your slicer.".into());
    }
    let mut sheet = Sheet::measured(name, print_check::inspect(&mesh_io::load_stl(&bytes)?)?);
    sheet.body.push_str("\nSTL units assumed to be millimetres.");
    Ok(sheet)
}

fn make_tray(size: [f32; 3], save: bool) -> Result<Sheet, String> {
    let model = print_check::tray(size)?;
    let mut sheet = Sheet::measured("Parts tray", print_check::inspect(&model)?);
    let [x, d, h] = size;
    sheet.body.push_str(&format!("\nInside {:.1} × {:.1} × {:.1} mm. Floor and walls 2 mm.", x - 4., d - 4., h - 2.));
    if save {
        let dir = models();
        let path = dir.join(format!("Tray {x}x{d}x{h} mm {}.stl", crate::kit::stamp()));
        let write = || -> std::io::Result<()> {
            std::fs::create_dir_all(dir)?;
            File::create_new(&path)?.write_all(&mesh_io::stl_bytes(&model, 1.0).0)
        };
        write().map_err(|e| format!("I couldn't save the tray. {e}"))?;
        sheet.answer = "I saved the tray as an STL for your slicer.".into();
        sheet.body.push_str(&format!("\n{}", path.display()));
    }
    Ok(sheet)
}

pub fn guide(action: &str) -> Sheet {
    match action {
        "adhesion"=>Sheet::new("First layer","If the lines peel up or leave gaps, check the plate and calibration first.",
            "01    Let the plate cool. Clean it as specified for that surface. Keep fingerprints off it.\n02    Confirm the plate side and filament profile, then run automatic levelling. Check for debris under the plate.\n03    Print one small first-layer patch. Lines should touch without ridges or bare gaps. Stop if the nozzle scrapes. Change one thing at a time."),
        "warping"=>Sheet::new("Lifting corners","Check first-layer adhesion, then reduce drafts around the part.",
            "01    Verify the material and plate presets. Clean the cool plate and run levelling.\n02    Try a brim and check its clearance in the slicer. Keep the broad stable face down.\n03    Keep the room ventilated. Avoid direct cold airflow onto the print. Try a small test before repeating the entire job."),
        "stringing"=>Sheet::new("Fine strings","Start with dry filament and the matching slicer preset.",
            "01    Check the spool maker's drying guidance. Use a suitable filament dryer.\n02    Print a small two-post test. Try one small temperature step within the filament maker's range.\n03    If threads remain, restore the preset and try the slicer's retraction calibration. Compare one change at a time."),
        _=>Sheet::new("First print","Start with a small PLA part and the Centauri 2 profile in ELEGOO Slicer.",
            "01    Follow the printer's unpacking and setup guide. Check all transport restraints are removed, the build plate is seated and the room is ventilated.\n02    Run automatic calibration. Load 1.75 mm PLA following the screen prompts.\n03    Select Centauri 2, the installed nozzle (stock 0.4 mm), plate side and filament. Try the 0.2 mm layer preset.\n04    Slice and preview the first layer, supports and clearances. Use a job sliced for this printer. Watch the first layer, keep clear of hot and moving parts, and let the plate cool before removal."),
    }
}

pub async fn run(a: &Value) -> Result<String, String> {
    let save = !crate::platform::hands_off() && !crate::live_self_tester::dry();
    let args = a.clone();
    let sheet = tokio::task::spawn_blocking(move || {
        let a = &args;
        match a["action"].as_str().unwrap_or("") {
            how @ ("guide" | "adhesion" | "stringing" | "warping") => Ok(guide(how)),
            act @ ("fit" | "tray") => {
                let size = serde_json::from_value::<[f32; 3]>(a["mm"].clone()).map_err(|_| "Give me outside measurements, like 100 by 60 by 30 mm.")?;
                if act == "tray" {
                    make_tray(size, save)
                } else {
                    Ok(Sheet::measured("Part dimensions", print_check::fit(size)?))
                }
            }
            "model" => {
                let view = crate::model3d::snapshot();
                let scene = view.scene.as_ref().filter(|_| view.open).ok_or("Open a model in the 3D studio first, or ask me to check your latest STL.")?;
                let mut sheet = Sheet::measured(&view.title, print_check::inspect(&scene.model)?);
                sheet.body.push_str("\nMeasured at 1:1. Export can resize a model. Check the final STL too.");
                Ok(sheet)
            }
            ext @ ("gcode" | "stl") => read_file(a, ext),
            "spools" | "set_spool" | "quote" | "used" => print_job::spool(a),
            _ => Err("Try “Open my 3D print desk”.".into()),
        }
    })
    .await
    .map_err(|e| e.to_string())??;
    let display = format!("ELEGOO Centauri 2   •   {}\n{}\n{}", sheet.item, sheet.answer, sheet.body);
    let answer = crate::kit::say(display, &sheet.answer);
    if !cfg!(test) && !crate::live_self_tester::dry() {
        crate::gui::maker::show_print(sheet);
    }
    Ok(answer)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn print_requests_keep_real_units_and_existing_file_behaviour() {
        let ask = |s| command(&crate::intents::normalize_phrase(s), s);
        assert_eq!(ask("Does a 12 by 10 by 5 cm part fit my 3D printer?").unwrap()["mm"], json!([120., 100., 50.]));
        assert_eq!(ask("Passt 8,5 mal 9 mal 10 cm auf mein Druckbett?").unwrap()["mm"], json!([85., 90., 100.]));
        assert_eq!(ask("Make a 100x60x30 mm parts tray").unwrap()["action"], "tray");
        assert_eq!(ask("Check /tmp/My Part.STL").unwrap()["path"], "/tmp/My Part.STL");
        assert_eq!(ask(r"Inspect C:\Downloads\My Part.gcode").unwrap()["path"], r"C:\Downloads\My Part.gcode");
        assert_eq!(ask("My first layer is not sticking").unwrap()["action"], "adhesion");
        assert_eq!(ask("My print is warping").unwrap()["action"], "warping");
        assert_eq!(ask("Check this model for printing").unwrap()["action"], "model");
        for s in ["open the STL I downloaded", "print this document", "will this fit my schedule", "what is a printer",
            "don't make a 10x20x30 parts tray", "Will 60 by 30 by 20 cm fit in my car?", "Passt 10x20x30 cm in meine Tasche?"] {
            assert!(ask(s).is_none(), "{s}");
        }
    }

    #[test]
    fn a_spoken_tray_uses_the_same_three_lengths_as_the_fit_check() {
        let ask = |s| command(&crate::intents::normalize_phrase(s), s).unwrap();
        let size = json!([100., 60., 30.]);
        assert_eq!(ask("Make a hundred by sixty by thirty millimeter parts tray.")["mm"], size);
        assert_eq!(ask("Will a hundred by sixty by thirty millimeters fit on my printer?")["mm"], size);
        assert_eq!(ask("Passt einhundert mal sechzig mal dreißig Millimeter auf mein Druckbett?")["mm"], size);
        assert_eq!(dimensions("two hundred and fifty-six by 20 by twelve mm"), Some([256., 20., 12.]));
        assert_eq!(dimensions("twelve point five by three by 2 cm"), Some([125., 30., 20.]));
        assert_eq!(dimensions("minus five by 10 by 10 mm"), None);
        assert_eq!(adjust("what about eighty percent", [100., 60., 30.]), Some([80., 48., 24.]));
    }

    #[test]
    fn tray_estimates_do_not_write_and_cut_short_stls_fail_closed() {
        let s = make_tray([100., 60., 30.], false).unwrap();
        assert!(s.body.contains("96.0") && !s.answer.contains("saved"));
        let mut bytes = mesh_io::stl_bytes(&print_check::tray([100., 60., 30.]).unwrap(), 1.).0;
        bytes.truncate(bytes.len() - 4);
        assert!(mesh_io::load_stl(&bytes).is_err());
        let size = [300., 100., 70.];
        assert_eq!(adjust("what about 80 percent", size), Some([240., 80., 56.]));
        assert_eq!(adjust("what if i turn it on its side", size), Some([70., 100., 300.]));
        assert_eq!(adjust("what if i lay it flat", size), Some(size));
        assert_eq!(adjust("what if i lay it flat", [70., 100., 300.]), Some(size));
        assert_eq!(adjust("what if i lay it flat", [300., 70., 100.]), Some(size));
        assert_eq!(adjust("what about 50 percent volume", size), None);
    }
}
