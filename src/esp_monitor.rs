//! The workbench's local serial display. Only the Connect key starts a reader.
//! USB text stays here, never in the conversation, commands, files or logs.
use crate::{
    circuits::Board,
    esp_cli::{self, Port},
};
use std::{
    collections::VecDeque,
    io::{self, ErrorKind},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const LINE: usize = 180;
const HISTORY: usize = 60;

#[derive(Default, Clone, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Idle,
    Checking,
    Live,
    Stopping,
    Failed(String),
}

#[derive(Clone)]
pub struct Series {
    pub label: &'static str,
    pub points: VecDeque<f32>,
}

#[derive(Default, Clone)]
pub struct Screen {
    pub phase: Phase,
    pub lines: VecDeque<String>,
    pub series: Vec<Series>,
    axes: Option<[&'static str; 3]>,
    partial: Vec<u8>,
}

impl Screen {
    // Match complete lines from the generated sketches. Keep different units
    // separate and leave addresses, dates and unknown formats as plain text.
    fn sample(&mut self, label: &'static str, number: &str) {
        let Ok(value) = number.parse::<f32>() else {
            return;
        };
        if !value.is_finite() || value.abs() > 1e9 {
            return;
        }
        let row = self
            .series
            .iter()
            .position(|s| s.label == label)
            .unwrap_or_else(|| {
                self.series.push(Series {
                    label,
                    points: VecDeque::with_capacity(HISTORY),
                });
                self.series.len() - 1
            });
        let points = &mut self.series[row].points;
        if points.len() == HISTORY {
            points.pop_front();
        }
        points.push_back(value);
    }

    fn feed(&mut self, bytes: &[u8]) {
        for &c in bytes {
            if !matches!(c, b'\r' | b'\n') {
                if self.partial.len() <= LINE && (c == b'\t' || !c.is_ascii_control()) {
                    self.partial.push(if c == b'\t' { b' ' } else { c });
                }
                continue;
            }
            if self.partial.is_empty() {
                continue;
            }
            let mut line = String::from_utf8_lossy(&self.partial[..self.partial.len().min(LINE)])
                .trim()
                .to_owned();
            if self.partial.len() > LINE {
                line.push('…');
            }
            self.partial.clear();
            if line.is_empty() {
                continue;
            }
            let axes = self.axes.take();
            match line
                .split_whitespace()
                .take(5)
                .collect::<Vec<_>>()
                .as_slice()
            {
                ["Accel", "XYZ", "(m/s2)"] => self.axes = Some(["ACCEL X", "ACCEL Y", "ACCEL Z"]),
                ["Gyro", "XYZ", "(rad/s)"] => self.axes = Some(["GYRO X", "GYRO Y", "GYRO Z"]),
                [t, "C", h, "%"] => {
                    self.sample("TEMP C", t);
                    self.sample("RH %", h);
                }
                [v, "C"] => self.sample("TEMP C", v),
                [v, "%", "RH"] => self.sample("RH %", v),
                [v, "hPa"] => self.sample("PRESSURE HPA", v),
                [v, "lux"] => self.sample("LIGHT LUX", v),
                [v, "cm"] => self.sample("RANGE CM", v),
                [v, "mm"] => self.sample("RANGE MM", v),
                ["Light", "raw", v] => self.sample("LIGHT RAW", v),
                [x, y, z] => {
                    if let Some(labels) = axes {
                        for (label, v) in labels.into_iter().zip([*x, *y, *z]) {
                            self.sample(label, v);
                        }
                    }
                }
                ["Pot", v] => self.sample("POT", v),
                ["Pressed"] => self.sample("BUTTON", "1"),
                ["Released"] => self.sample("BUTTON", "0"),
                [v] => self.sample("VALUE", v),
                _ => {}
            }
            if self.lines.len() == 8 {
                self.lines.pop_front();
            }
            self.lines.push_back(line);
        }
    }

    pub fn pending(&self) -> std::borrow::Cow<'_, str> {
        String::from_utf8_lossy(&self.partial)
    }

    pub fn clear(&mut self) {
        self.lines.clear();
        self.series.clear();
        self.axes = None;
        self.partial.clear();
    }
}

type Shared = Arc<Mutex<Screen>>;

#[derive(Default)]
pub struct Monitor(Shared);

fn lock(s: &Shared) -> std::sync::MutexGuard<'_, Screen> {
    s.lock().unwrap_or_else(|e| e.into_inner())
}

impl Monitor {
    pub fn snapshot(&self) -> Screen {
        lock(&self.0).clone()
    }

    pub fn clear(&self) {
        lock(&self.0).clear();
    }

    pub fn stop(&self) {
        let mut s = lock(&self.0);
        if matches!(s.phase, Phase::Checking | Phase::Live) {
            s.phase = Phase::Stopping;
        }
    }

    pub fn connect(&self, rt: &tokio::runtime::Handle, port: Port, board: Board) {
        if !esp_cli::permitted() {
            return;
        }
        {
            let mut s = lock(&self.0);
            if !matches!(s.phase, Phase::Idle | Phase::Failed(_)) {
                return;
            }
            s.clear();
            s.phase = Phase::Checking;
        }
        let screen = self.0.clone();
        rt.spawn(async move {
            if let Err(e) = start(&screen, port, board).await {
                finish(&screen, Some(e));
            }
        });
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        self.stop();
    }
}

fn finish(screen: &Shared, error: Option<String>) {
    let mut s = lock(screen);
    s.phase = match error {
        Some(e) if s.phase != Phase::Stopping => Phase::Failed(e),
        _ => Phase::Idle,
    };
    drop(s);
    crate::gui::refresh();
}

async fn start(screen: &Shared, port: Port, board: Board) -> Result<(), String> {
    let lease = esp_cli::USB
        .try_lock()
        .map_err(|_| "USB is busy. Wait for the previous job to finish.")?;
    esp_cli::same_port(&port, board, &esp_cli::discover().await?)?;
    let screen = screen.clone();
    std::thread::Builder::new()
        .name("jai-serial".into())
        .spawn(move || {
            let result = read(&screen, &port.address);
            drop(lease);
            finish(
                &screen,
                result.err().map(|e| {
                    format!(
                        "{} · {e}. Check the cable and close other serial monitors.",
                        port.address
                    )
                }),
            );
        })
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn read(screen: &Shared, address: &str) -> io::Result<()> {
    if lock(screen).phase != Phase::Checking {
        return Ok(());
    }
    let mut port = serial2::SerialPort::open(address, 115200)?;
    port.set_read_timeout(Duration::from_millis(200))?;
    {
        let mut s = lock(screen);
        if s.phase != Phase::Checking {
            return Ok(());
        }
        s.phase = Phase::Live;
    }
    crate::gui::refresh();
    let mut bytes = [0; 1024];
    let mut last = Instant::now();
    let mut changed = false;
    loop {
        let n = match port.read(&mut bytes) {
            Ok(0) => return Err(ErrorKind::UnexpectedEof.into()),
            Ok(n) => n,
            Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::Interrupted) => 0,
            Err(e) => return Err(e),
        };
        let mut s = lock(screen);
        if s.phase != Phase::Live {
            return Ok(());
        }
        if n != 0 {
            s.feed(&bytes[..n]);
            changed = true;
        }
        drop(s);
        if changed && last.elapsed() >= Duration::from_millis(100) {
            last = Instant::now();
            changed = false;
            crate::gui::refresh();
        }
    }
}

#[cfg(test)]
pub fn example() -> Monitor {
    let m = Monitor::default();
    {
        let mut s = lock(&m.0);
        s.phase = Phase::Live;
        for i in 0..55 {
            let wave = (i as f32 * 0.21).sin();
            s.feed(
                format!(
                    "{:.1} % RH\n{:.1} C\n1013.2 hPa\n",
                    50. + wave * 2. - i as f32 * 0.22,
                    21. + wave * 0.4
                )
                .as_bytes(),
            );
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serial_monitor_handles_fragmented_lines_and_preserves_partial_utf8() {
        let mut s = Screen::default();
        for part in [
            b"Ready \xc2".as_slice(),
            b"\xb0C\r\n-0.",
            b"25 C\t46.3 ",
            b"%\r\n\n",
        ] {
            s.feed(part);
        }
        assert_eq!(s.lines, ["Ready °C", "-0.25 C 46.3 %"]);
        assert_eq!(s.series[0].points, [-0.25]);
        assert_eq!(s.series[1].points, [46.3]);
        s.feed(b"Pressed\nReleased\n12");
        assert_eq!(s.pending(), "12");
        assert_eq!(s.series[2].points, [1., 0.]);
        s.clear();
        assert!(s.pending().is_empty() && s.series.is_empty() && s.lines.is_empty());
    }

    #[test]
    fn serial_monitor_separates_units_and_axes_and_skips_diagnostics() {
        let mut s = Screen::default();
        s.feed(b"Accel XYZ (m/s2)\n1 2 3\nGyro XYZ (rad/s)\n4 5 6\n7 8 9\n");
        assert_eq!(s.series.len(), 6);
        assert_eq!(s.series[2].points, [3.]);
        assert_eq!(s.series[3].points, [4.]);
        s.feed(b"120 mm\n9 cm\n0.7 C\n44.4 % RH\n1001 hPa\n3 lux\nPot 51\nLight raw 99\n3.5\n");
        assert_eq!(s.series.len(), 15);
        s.feed(b"NaN\ninf\n1e35\nI2C 0x48\n1970-01-01T10:20:30\nDHT read failed\nCheck wiring and address for OLED\n");
        assert_eq!(s.series.len(), 15);
        assert_eq!(s.series[14].points, [3.5]);
        assert_eq!(s.lines.back().unwrap(), "Check wiring and address for OLED");
    }

    #[test]
    fn serial_monitor_bounds_broken_streams_and_history() {
        let mut s = Screen::default();
        s.feed(&[b'x'; 200_000]);
        assert!(s.partial.len() <= LINE + 1);
        s.feed(b"\n");
        assert!(s.lines[0].ends_with('…'));
        for i in 0..100 {
            s.feed(format!("Pot {i}\n").as_bytes());
        }
        assert_eq!(s.lines.len(), 8);
        assert_eq!(s.lines[0], "Pot 92");
        assert_eq!(s.series[0].points.len(), HISTORY);
        assert_eq!(s.series[0].points[0], 40.);
        s.feed(b"\0\xffunknown\n");
        assert!(s.lines.back().unwrap().ends_with("unknown"));
    }

    #[test]
    fn serial_monitor_stops_on_close_even_while_detection_is_pending() {
        for phase in [Phase::Checking, Phase::Live] {
            let m = Monitor::default();
            let state = m.0.clone();
            lock(&state).phase = phase;
            drop(m);
            assert!(lock(&state).phase == Phase::Stopping);
        }
    }

    #[test]
    fn serial_monitor_cannot_open_from_a_scripted_session() {
        assert!(!esp_cli::permitted());
        let target = esp_cli::parse(&serde_json::json!({"detected_ports":[{"port":{"protocol":"serial","address":"COM22"}}]})).remove(0);
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let m = Monitor::default();
        m.connect(rt.handle(), target, crate::circuits::BOARDS[0]);
        assert!(m.snapshot().phase == Phase::Idle);
    }
}
