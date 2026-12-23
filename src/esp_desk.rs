//! One short-lived electronics desk. Scans are on demand. A saved sketch
//! outlives the desk, a COM port or a pending upload never does.
use crate::{
    circuits::{self, Board, Recipe, Sketch},
    esp_cli::{self, Build, Port},
    esp_monitor::Monitor,
    kit,
};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const ID: &str = "esp32_desk";
static VIEW: Mutex<Option<Arc<Desk>>> = Mutex::new(None);
static JOB: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Clone)]
pub struct Desk {
    pub manual: Option<Board>,
    pub ports: Vec<Port>,
    pub target: Option<Port>,
    pub recipe: Recipe,
    pub sketch: Option<Arc<Sketch>>,
    pub file: Option<PathBuf>,
    pub imported: bool,
    pub show_code: bool,
    pub review: Option<Arc<Build>>,
    pub monitor: Option<Arc<Monitor>>,
    pub busy: bool,
    pub status: String,
    pub last: Instant,
}

impl Desk {
    fn new(manual: Option<Board>) -> Self {
        Self {
            manual,
            ports: vec![],
            target: None,
            recipe: Recipe::default(),
            sketch: None,
            file: None,
            imported: false,
            show_code: false,
            review: None,
            monitor: None,
            busy: false,
            status: String::new(),
            last: Instant::now(),
        }
    }

    pub fn board(&self) -> Option<Board> {
        self.manual.or_else(|| self.target.as_ref()?.board)
    }
    pub fn pin_map(&self) -> Board {
        self.board().unwrap_or(circuits::BOARDS[0])
    }

    fn generate(&mut self, mut r: Recipe) -> Result<(), String> {
        let mut sketch = circuits::generate(self.pin_map(), &r)?;
        // Keep even automatically chosen pins when the next part is added.
        r.pins = std::mem::take(&mut sketch.pins);
        self.recipe = r;
        self.sketch = Some(Arc::new(sketch));
        self.file = None;
        self.imported = false;
        Ok(())
    }

    fn set_ports(&mut self, ports: Vec<Port>) {
        self.target = self.target.take().filter(|t| ports.contains(t)).or_else(|| match ports.as_slice() {
            [p] if p.board.is_some() && self.manual.is_none_or(|b| p.board == Some(b)) => Some(p.clone()),
            _ => None,
        });
        self.ports = ports;
    }

    async fn scan(&mut self) -> String {
        let results = esp_cli::discover().await;
        match results {
            Ok(v) => self.set_ports(v),
            Err(e) => {
                self.set_ports(vec![]);
                return e;
            }
        }
        if self.ports.is_empty() {
            return "No ESP32 serial port found. Use a USB data cable, then scan again. You can choose a board offline.".into();
        }
        if let Some(p) = &self.target {
            return format!("Selected {} on {}.", self.board().map_or("the serial adapter", |b| b.name), p.address);
        }
        "Choose the adapter in the list. A USB bridge alone doesn't identify the board.".into()
    }

    fn save(&mut self) -> Result<(), String> {
        let b = self.board().ok_or("Select a board before saving.")?;
        let sketch = self.sketch.as_ref().ok_or("Choose at least one module first.")?;
        if self.file.is_some() {
            return Ok(());
        }
        if !esp_cli::permitted() {
            return Err("Sketch export is disabled in scripted sessions.".into());
        }
        let stem = format!("JAI_{}_{}", b.key, kit::stamp());
        let root = crate::features::user_folder("Documents").join("JAI ESP32");
        let project = root.join(&stem);
        let file = project.join(format!("{stem}.ino"));
        let write = || -> std::io::Result<()> {
            std::fs::create_dir_all(&root)?;
            std::fs::create_dir(&project)?;
            std::fs::write(project.join("Wiring.txt"), sketch.instructions(b))?;
            std::fs::write(&file, &sketch.code)
        };
        write().map_err(|e| format!("I couldn't save the sketch. {e}"))?;
        kit::put("esp32", "last", &json!(file))?;
        self.file = Some(file);
        Ok(())
    }

    fn open_file(&mut self, path: &Path) -> Result<(), String> {
        let path = path.canonicalize().map_err(|e| e.to_string())?;
        if !path.is_file() || path.extension().and_then(|x| x.to_str()) != Some("ino") || path.parent().and_then(|p| p.file_name()) != path.file_stem() {
            return Err("Choose the main Arduino file, for example Weather/Weather.ino.".into());
        }
        if path.metadata().map_err(|e| e.to_string())?.len() > 512 * 1024 {
            return Err("The main sketch is larger than 512 KiB.".into());
        }
        let code = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        if self.file.as_ref().and_then(|p| p.canonicalize().ok()).as_ref() != Some(&path) || self.sketch.as_ref().is_none_or(|s| s.code != code) {
            self.recipe = Recipe::default();
            self.imported = true;
            self.sketch = Some(Arc::new(Sketch {
                code,
                notes: vec![
                    "Local sketch. Check its pin definitions and wiring before connecting equipment. A previous generated diagram may be out of date.".into()
                ],
                ..Sketch::default()
            }));
        }
        self.file = Some(path);
        Ok(())
    }

    fn describe(&self) -> String {
        let mut s = self.status.clone();
        if let Some(sketch) = &self.sketch {
            if self.board().is_none() && !self.imported {
                s.push_str("\nExample only. Choose your actual board before wiring.")
            }
            s.push_str("\n\n");
            if self.imported {
                s.push_str(&sketch.notes.join("\n"))
            } else {
                s.push_str(&sketch.instructions(self.pin_map()))
            }
        }
        if let Some(file) = &self.file {
            s.push_str(&format!("\n{}", file.display()));
        }
        s
    }
}

pub fn view() -> Option<Arc<Desk>> {
    VIEW.lock().unwrap_or_else(|e| e.into_inner()).clone()
}
pub fn recent() -> bool {
    !cfg!(test) && view().is_some_and(|d| d.last.elapsed() < Duration::from_secs(600))
}
pub fn close() {
    *VIEW.lock().unwrap_or_else(|e| e.into_inner()) = None;
    crate::hud_dock::forget(ID);
}

fn present(mut desk: Desk) -> Arc<Desk> {
    desk.last = Instant::now();
    let next = Arc::new(desk);
    if !cfg!(test) && !crate::live_self_tester::dry() {
        *VIEW.lock().unwrap_or_else(|e| e.into_inner()) = Some(next.clone());
        crate::hud_dock::cancel_close(ID);
        crate::gui::sync_windows();
    }
    next
}

// Don't resurrect a window closed while Arduino CLI was busy.
fn finish(old: &Arc<Desk>, status: String, review: Option<Arc<Build>>) {
    let mut slot = VIEW.lock().unwrap_or_else(|e| e.into_inner());
    if slot.as_ref().is_some_and(|live| Arc::ptr_eq(live, old)) {
        *slot = Some(Arc::new(Desk { busy: false, status, review, ..(**old).clone() }));
        drop(slot);
        crate::gui::refresh();
    }
}

pub async fn flash(review: Arc<Build>) {
    if !esp_cli::permitted() {
        return;
    }
    let Ok(_guard) = JOB.try_lock() else { return };
    let Some(desk) = view().filter(|d| d.review.as_ref().is_some_and(|r| Arc::ptr_eq(r, &review))) else { return };
    let Some(target) = &review.target else { return };
    let status = format!("Uploading on {}. Leave the USB cable connected.", target.address);
    let uploading = present(Desk { busy: true, review: None, status, ..(*desk).clone() });
    let result = review.upload().await.unwrap_or_else(|e| format!("Upload failed. {e}"));
    finish(&uploading, result, None);
}

pub async fn run(ctx: &crate::tools::ToolContext, a: &Value) -> Result<String, String> {
    let guard = JOB.try_lock().map_err(|_| "The ESP32 desk is busy. Its result will appear in the window.")?;
    let previous = view();
    let mut d = previous.as_deref().cloned().unwrap_or_else(|| Desk::new(kit::get("esp32", "board").and_then(|v| circuits::board(v.as_str()?))));
    d.review = None;
    let action = a["action"].as_str().unwrap_or("open");
    if action == "disconnect" && d.monitor.is_none() {
        return Ok("The ESP32 serial monitor is already closed.".into());
    }
    // Never carry a live port over to a different target, project or review.
    d.monitor = match action {
        "monitor" if a.get("board").is_none() => Some(d.monitor.unwrap_or_default()),
        "monitor" => Some(Arc::default()),
        "scan" | "select" | "port" if d.monitor.is_some() => Some(Arc::default()),
        _ => None,
    };
    let before = d.pin_map();
    let mut scan = String::new();
    if a["board"] == "auto" {
        d.manual = None;
        d.target = None;
    }
    if (previous.is_none() || action == "scan" || a["board"] == "auto") && esp_cli::permitted() {
        scan = d.scan().await;
    }
    if let Some(key) = a["board"].as_str() {
        d.manual = if key == "auto" { None } else { Some(circuits::board(key).ok_or("Choose a supported ESP32 board.")?) };
        if d.target.as_ref().and_then(|t| t.board).is_some_and(|b| d.manual.is_some_and(|m| m != b)) {
            d.target = None;
        }
    }
    if action == "port" {
        let index = a["port_index"].as_u64().and_then(|i| i.checked_sub(1)).and_then(|i| usize::try_from(i).ok()).ok_or("Choose a listed USB port.")?;
        let p = d.ports.get(index).ok_or("Scan and choose a listed USB port.")?;
        if p.board.is_some() && d.manual.is_some() && d.manual != p.board {
            return Err("The detected board doesn't match your selection.".into());
        }
        d.target = Some(p.clone());
    }
    if before != d.pin_map() && !d.recipe.parts.is_empty() {
        let mut r = d.recipe.clone();
        r.pins.clear();
        d.generate(r)?;
    }
    match action {
        "monitor" => d.status = "Serial monitor open. Check the board and USB port before connecting.".into(),
        "disconnect" => d.status = "Serial monitor closed.".into(),
        "open" | "scan" => {
            d.status = if !scan.is_empty() { scan } else { "Choose modules, or ask for a project by name. Try an ESP32 weather station.".into() };
        }
        "select" | "port" => {
            if action == "select" {
                kit::put("esp32", "board", &json!(d.manual.map(|b| b.key)))?;
            }
            d.status = match d.board() {
                Some(b) => format!("{} selected. Check the wiring for this header layout.", b.name),
                None => {
                    if scan.is_empty() {
                        "Port selected. Choose the board printed on the module.".into()
                    } else {
                        scan
                    }
                }
            };
        }
        "wire" | "code" | "add" | "omit" | "save" | "pin" => {
            d.show_code = action == "code";
            if d.imported && matches!(action, "add" | "omit" | "pin") {
                return Err("This sketch was edited, Sir, so its modules can no longer be swapped here. I can only extend it.".into());
            }
            if a["modules"].as_array().is_some_and(|m| !m.is_empty()) || matches!(action, "add" | "omit" | "pin") {
                let revised = crate::esp32::revise(&d.recipe, a)?;
                if revised.parts.is_empty() && action == "omit" {
                    d.recipe = Recipe::default();
                    d.sketch = None;
                    d.file = None;
                } else {
                    d.generate(revised)?;
                }
            }
            d.status = if d.sketch.is_none() {
                "Choose the part numbers on your modules, or ask for an ESP32 weather station.".into()
            } else if d.board().is_none() && !d.imported {
                "I prepared a DevKitC example. Select your actual board before wiring or saving.".into()
            } else if action == "save" && esp_cli::permitted() {
                d.save()?;
                if d.imported {
                    "Your existing sketch is open. I left the file unchanged.".into()
                } else {
                    "Your sketch and wiring list are saved together.".into()
                }
            } else if d.imported {
                "Here is your sketch. Check the pin definitions in its source.".into()
            } else {
                format!("Here are the connections and code for {}.", d.recipe.parts.join(" and "))
            }
        }
        "load" => {
            let path = if a.get("path").is_some() {
                a["path"].as_str().and_then(crate::features::resolve_path)
            } else {
                kit::get("esp32", "last").and_then(|v| v.as_str().map(PathBuf::from))
            }
            .ok_or("Give me the full path to the project's main .ino file.")?;
            d.open_file(&path)?;
            d.status = "Opened the local sketch. Review the board and source before building.".into();
        }
        "custom" => {
            let task = a["task"].as_str().filter(|t| !t.trim().is_empty()).ok_or("What should the ESP32 program do?")?;
            let board = d
                .board()
                .map_or("Board unspecified. Ask for the exact board before assigning GPIO.".to_owned(), |b| format!("Target {} ({}).", b.name, b.fqbn));
            let folder = d.file.as_deref().and_then(Path::parent);
            let task=format!("ESP32 Arduino sketch. {board} {task}\nUse the local Arduino toolchain. Include Wiring.txt with labelled power, signal pins, levels, external supply requirements and the libraries. Ask for missing module details. Leave uploading to the ESP32 desk. Return the main .ino path.");
            return crate::workshop::run(ctx, &json!({"action":"start","task":task,"folder":folder})).await;
        }
        "build" | "upload" => {
            if !esp_cli::permitted() {
                return Err("No build or upload in a scripted session.".into());
            }
            let Some(board) = d.board() else {
                d.status = "Select your ESP32 board before building.".into();
                present(d);
                return Err("Select your ESP32 board before building.".into());
            };
            let target = if action == "upload" {
                let Some(t) = d.target.clone() else {
                    d.status = "Scan and select the connected USB port before preparing an upload.".into();
                    present(d);
                    return Err("Scan and select the connected USB port before preparing an upload.".into());
                };
                Some(t)
            } else {
                None
            };
            d.save()?;
            let path = d.file.clone().ok_or("Choose a sketch first.")?;
            d.open_file(&path)?;
            d.busy = true;
            d.status = format!("Compiling for {}. You can keep talking while it builds.", board.name);
            let answer = d.status.clone();
            let pending = present(d);
            tokio::spawn(async move {
                let _guard = guard;
                let (status, review) = match esp_cli::compile(&path, board, target).await {
                    Err(e) => (format!("Build stopped. {e}"), None),
                    Ok(build) => {
                        if let Some(port) = &build.target {
                            (
                                format!(
                                    "Ready for {} on {}. Flash replaces the current firmware. Verify the USB device and disconnect motor power.",
                                    board.name, port.address
                                ),
                                Some(Arc::new(build)),
                            )
                        } else {
                            (format!("Compiled for {}.\n{}", board.name, build.report), None)
                        }
                    }
                };
                finish(&pending, status, review);
            });
            return Ok(answer);
        }
        _ => return Err("My ESP32 workbench does not know that order, Sir.".into()),
    }
    let reply = kit::say(d.describe(), &d.status);
    present(d);
    Ok(reply)
}

#[cfg(test)]
pub fn example() -> Desk {
    let mut d = Desk::new(circuits::board("s3"));
    d.generate(Recipe { parts: vec!["BME280", "SSD1306"], ..Recipe::default() }).unwrap();
    d.status = "Here are the connections and code for BME280 and SSD1306.".into();
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_single_identified_board_can_be_selected_automatically_or_overridden() {
        let board = |port: &str| json!({"port":{"protocol":"serial","address":port},"matching_boards":[{"fqbn":"arduino:esp32:nano_nora"}]});
        let one = esp_cli::parse(&json!({"detected_ports":[board("COM5")]}));
        let mut d = Desk::new(None);
        d.set_ports(esp_cli::parse(&json!({"detected_ports":[board("COM5"),board("COM6")]})));
        assert!(d.board().is_none() && d.target.is_none());
        d.set_ports(one.clone());
        assert_eq!(d.board().unwrap().key, "nano");
        d.set_ports(vec![]);
        assert!(d.board().is_none() && d.target.is_none());
        d.manual = circuits::board("c3");
        d.set_ports(one);
        assert!(d.target.is_none());
        assert_eq!(d.board().unwrap().key, "c3");
    }

    #[test]
    fn adding_parts_keeps_the_existing_wires_and_blink_speed() {
        for b in circuits::BOARDS {
            let mut d = Desk::new(Some(*b));
            let apply = |d: &mut Desk, a: Value| {
                let r = crate::esp32::revise(&d.recipe, &a)?;
                d.generate(r)
            };
            apply(&mut d, json!({"action":"wire","modules":["LED"],"interval_ms":250})).unwrap();
            let first = d.recipe.pins[0].clone();
            apply(&mut d, json!({"action":"add","modules":["Button"]})).unwrap();
            let code = &d.sketch.as_ref().unwrap().code;
            assert!(code.contains("(now / 250UL)") && code.contains(&format!("PIN_LED = {};", first.1)));
            assert!(apply(&mut d, json!({"action":"pin","signal":"BUTTON","pin":first.1})).is_err());
            assert!(d.recipe.pins.contains(&first));
            apply(&mut d, json!({"action":"omit","modules":["Button"]})).unwrap();
            assert_eq!(d.recipe.pins, [first]);
            apply(&mut d, json!({"action":"wire","modules":["Button","LED"]})).unwrap();
            assert!(d.sketch.as_ref().unwrap().code.contains("digitalWrite(PIN_LED, pressed)"));
        }
    }

    #[test]
    fn opening_an_edited_sketch_invalidates_the_old_wiring() {
        let project = std::env::temp_dir().join(format!("Test_{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir(&project).unwrap();
        let path = project.join(project.file_name().unwrap()).with_extension("ino");
        let mut d = example();
        assert!(d.save().is_err());
        std::fs::write(&path, &d.sketch.as_ref().unwrap().code).unwrap();
        d.file = Some(path.clone());
        d.open_file(&path).unwrap();
        assert!(!d.imported && !d.recipe.parts.is_empty());
        std::fs::write(&path, "void setup() {}\nvoid loop() {}\n").unwrap();
        d.open_file(&path).unwrap();
        std::fs::remove_dir_all(&project).unwrap();
        assert!(d.imported && d.recipe.parts.is_empty());
    }
}
