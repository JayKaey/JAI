//! The only bridge from the ESP32 desk to Arduino CLI. The user picks a
//! discovered serial port. A build may be flashed from the review window once.
use crate::circuits::{self, Board};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tokio::process::Command;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Port {
    pub address: String,
    pub board: Option<Board>,
    pub ambiguous: bool,
    identity: [String; 3],
}

fn serial(s: &str) -> bool {
    ["COM", "/dev/ttyUSB", "/dev/ttyACM"]
        .iter()
        .any(|prefix| s.strip_prefix(prefix).is_some_and(|n| !n.is_empty() && n.len() <= 5 && n.bytes().all(|c| c.is_ascii_digit())))
}

pub fn parse(list: &Value) -> Vec<Port> {
    let Some(found) = list["detected_ports"].as_array() else { return vec![] };
    found
        .iter()
        .filter_map(|row| {
            let p = &row["port"];
            if p["protocol"] != "serial" {
                return None;
            }
            let address = p["address"].as_str().filter(|s| serial(s))?.to_owned();
            let properties = &p["properties"];
            let identity = ["vid", "pid", "serialNumber"].map(|k| properties[k].as_str().unwrap_or_default().to_owned());
            let names = row["matching_boards"].as_array().map(Vec::as_slice).unwrap_or_default();
            let targets = names.iter().filter_map(|m| circuits::board(m["fqbn"].as_str()?)).collect::<Vec<_>>();
            // A known different board (e.g. an AVR Uno) is never an ESP32 target.
            if !names.is_empty() && targets.is_empty() {
                return None;
            }
            let ambiguous = targets.len() != names.len() || targets.windows(2).any(|p| p[0] != p[1]);
            let board = targets.first().copied().filter(|_| !ambiguous);
            Some(Port { address, board, ambiguous, identity })
        })
        .collect()
}

pub fn permitted() -> bool {
    !crate::platform::hands_off() && !crate::live_self_tester::dry()
}

fn cli(operation: &str) -> Result<Command, String> {
    if !permitted() {
        return Err("Arduino CLI stays off in a scripted session.".into());
    }
    let mut cmd = Command::new("arduino-cli");
    crate::shell::hide_console(&mut cmd);
    cmd.arg(operation).arg("--no-color").kill_on_drop(true).stdin(std::process::Stdio::null());
    Ok(cmd)
}

async fn execute(cmd: &mut Command, seconds: u64, limit: usize) -> Result<String, String> {
    let out = tokio::time::timeout(Duration::from_secs(seconds), cmd.output())
        .await
        .map_err(|_| "Arduino CLI timed out. Check the board, cable and serial port.")?
        .map_err(|e| format!("I couldn't start Arduino CLI. Install arduino-cli and the Espressif esp32 board package. {e}"))?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).trim().to_string());
    }
    if let Ok(value) = serde_json::from_slice::<Value>(&out.stdout) {
        if let Some(msg) = ["compiler_err", "error"].iter().find_map(|k| value[*k].as_str().filter(|v| !v.trim().is_empty())) {
            return Err(crate::crash_guard::clip(msg.trim(), limit).to_string());
        }
    }
    Err(crate::shell::combine_output(&out.stdout, &out.stderr, limit))
}

pub async fn discover() -> Result<Vec<Port>, String> {
    let text = execute(cli("board")?.args(["list", "--json"]), 12, 1200).await?;
    let list = serde_json::from_str(&text).map_err(|_| "I couldn't read the Arduino board list.")?;
    Ok(parse(&list))
}

// A reader can still be releasing the port as an upload is requested.
pub static USB: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub fn same_port(expected: &Port, board: Board, current: &[Port]) -> Result<(), String> {
    if expected.board.is_some_and(|b| b != board) {
        return Err("The detected board doesn't match your selection.".into());
    }
    if current.iter().filter(|p| p.address == expected.address).count() != 1 || !current.contains(expected) {
        return Err("The USB device or port changed. Scan again and review the new target.".into());
    }
    Ok(())
}

fn confirm(expected: &Port, board: Board, current: &[Port]) -> Result<(), String> {
    same_port(expected, board, current)?;
    // The Nano's DFU recipe selects by USB product ID, not serial port. A
    // manual choice of an unrelated adapter must never flash another Nano.
    if board.key == "nano" && (expected.board != Some(board) || current.iter().filter(|p| p.board == Some(board)).count() != 1) {
        return Err("Connect one Arduino Nano ESP32 by USB and select its detected port before flashing.".into());
    }
    Ok(())
}

pub struct Build {
    path: PathBuf,
    board: Board,
    pub target: Option<Port>,
    pub report: String,
    completed: Instant,
}

impl Drop for Build {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

impl Build {
    pub fn fresh(&self) -> bool {
        self.completed.elapsed() < Duration::from_secs(300)
    }

    pub async fn upload(&self) -> Result<String, String> {
        let port = self.target.as_ref().filter(|_| self.fresh()).ok_or("Upload review expired. Prepare the upload again.")?;
        let _usb = USB.try_lock().map_err(|_| "The serial monitor is still using the port. Disconnect and prepare the upload again.")?;
        confirm(port, self.board, &discover().await?)?;
        let mut cmd = cli("upload")?;
        cmd.args(["--fqbn", self.board.fqbn, "--protocol", "serial", "--port", &port.address, "--verify", "--input-dir"]).arg(&self.path);
        let output = execute(&mut cmd, 240, 2500).await?;
        Ok(format!("Uploaded to {} on {} with Arduino CLI verification requested.\n{}", self.board.name, port.address, crate::crash_guard::clip(&output, 1400)))
    }
}

// Arduino CLI's --output-dir also exports an entire build under the user's
// sketch. Leave the cache in place and freeze only this project's images.
fn images(cache: &Path, sketch: &Path, save: Option<&Path>) -> Result<(), String> {
    let name = sketch.file_name().and_then(|n| n.to_str()).ok_or("Invalid sketch name.")?;
    for suffix in [".bin", ".bootloader.bin", ".partitions.bin"] {
        let file = format!("{name}{suffix}");
        let from = cache.join(&file);
        if !from.symlink_metadata().is_ok_and(|m| m.is_file() && m.len() > 0) {
            return Err(format!("Missing or invalid firmware image {file}."));
        }
        if let Some(dir) = save {
            std::fs::copy(from, dir.join(&file)).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

pub async fn compile(sketch: &Path, board: Board, upload: Option<Port>) -> Result<Build, String> {
    let mut cmd = cli("compile")?;
    if let Some(port) = &upload {
        confirm(port, board, &discover().await?)?;
    }
    cmd.args(["--fqbn", board.fqbn, "--jobs", "2", "--export-binaries=false", "--json"]).arg(sketch);
    let text = execute(&mut cmd, 600, 3000).await?;
    let result: Value = serde_json::from_str(&text).map_err(|_| "I couldn't read the Arduino build result.")?;
    let cache = result["builder_result"]["build_path"].as_str().map(Path::new).filter(|p| p.is_absolute())
        .ok_or("Arduino CLI didn't return its build folder.")?;
    let report = crate::crash_guard::clip(result["compiler_out"].as_str().unwrap_or("").trim(), 1200).to_string();
    let path = std::env::temp_dir().join(format!("jai-board-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir(&path).map_err(|e| e.to_string())?;
    let built = Build { path, board, target: upload, report, completed: Instant::now() };
    images(cache, sketch, built.target.as_ref().map(|_| built.path.as_path()))?;
    Ok(built)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_review_keeps_only_the_requested_firmware_even_after_a_rebuild() {
        let cache = std::env::temp_dir().join(format!("test-images-{}", uuid::Uuid::new_v4()));
        let review = cache.join("review");
        std::fs::create_dir_all(&review).unwrap();
        let sketch = Path::new("Clock/Clock.ino");
        for file in ["Other.ino.bin", "Clock.ino.elf", "Clock.ino.partitions.bin", "Clock.ino.bootloader.bin", "Clock.ino.merged.bin"] {
            std::fs::write(cache.join(file), b"first").unwrap();
        }
        assert!(images(&cache, sketch, None).is_err());
        let app = cache.join("Clock.ino.bin");
        std::fs::write(&app, b"").unwrap();
        assert!(images(&cache, sketch, None).is_err());
        std::fs::write(&app, b"first").unwrap();
        images(&cache, sketch, Some(&review)).unwrap();
        std::fs::write(&app, b"second").unwrap();
        assert_eq!(std::fs::read(review.join("Clock.ino.bin")).unwrap(), b"first");
        assert!(review.join("Clock.ino.partitions.bin").is_file() && review.join("Clock.ino.bootloader.bin").is_file());
        assert_eq!(std::fs::read_dir(&review).unwrap().count(), 3);
        std::fs::remove_dir_all(cache).unwrap();
    }

    #[test]
    fn nano_dfu_needs_one_detected_board_even_with_manual_selection() {
        let nano = circuits::board("nano").unwrap();
        let mut devices = parse(&json!({"detected_ports":[
            {"port":{"protocol":"serial","address":"COM2"}},
            {"port":{"protocol":"serial","address":"COM3","properties":{"vid":"0x2341","pid":"0x0070"}},
             "matching_boards":[{"fqbn":"arduino:esp32:nano_nora"},{"fqbn":"esp32:esp32:nano_nora"}]}
        ]}));
        assert!(confirm(&devices[0], nano, &devices).is_err());
        assert!(confirm(&devices[1], nano, &devices).is_ok());
        devices.push(Port { address: "COM4".into(), ..devices[1].clone() });
        assert!(confirm(&devices[1], nano, &devices).is_err());
    }

    #[test]
    fn discovery_ignores_network_and_legacy_ports_and_never_guesses_a_usb_bridge() {
        let port = |name: &str, proto: &str, boards: &[&str]| {
            json!({
                "port":{"protocol":proto,"address":name,"properties":{"serialNumber":"test-only"}},
                "matching_boards":boards.iter().map(|b|json!({"fqbn":b})).collect::<Vec<_>>()
            })
        };
        let ports = parse(&json!({"detected_ports":[
            port("/dev/ttyS0","serial",&[]),port("COM1","network",&[]),port("COM9","serial",&["arduino:avr:uno"]),
            port("COM12 --help","serial",&[]),port("COM7","serial",&["esp32:esp32:esp32s3"]),
            port("/dev/ttyACM0","serial",&["esp32:esp32:esp32","esp32:esp32:esp32c3"]),
            port("/dev/ttyUSB1","serial",&[]),
        ]}));
        assert_eq!(ports.len(), 3);
        assert_eq!(ports[0].board, circuits::board("s3"));
        assert!(ports[1].ambiguous && ports[1].board.is_none());
        assert!(ports[2].board.is_none());
        let b = circuits::board("s3").unwrap();
        assert!(confirm(&ports[0], b, &ports).is_ok());
        assert!(confirm(&ports[0], circuits::board("c3").unwrap(), &ports).is_err());
        let mut changed = ports.clone();
        changed[0].identity[2] = "different".into();
        assert!(confirm(&ports[0], b, &changed).is_err());
        assert!(confirm(&ports[0], b, &[]).is_err());
        assert!(cli("upload").is_err());
    }
}
