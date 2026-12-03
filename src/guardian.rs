//! The Guardian: JAI watches over the machine on his own, like in the films. Every 10 s he
//! checks the latest telemetry (no extra sampling) for
//!
//! * the GPU above 83 °C or its VRAM above 95 % (Sir's 8 GB RTX 3060 Ti),
//! * the processor above 90 °C (where the board reports a sensor),
//! * system RAM above 90 %,
//! * the CPU pegged above 95 % for over a minute,
//! * a fixed drive below 5 GB free, or below a tenth and 20 GB (said once a day per drive, and
//!   after a game rather than in it: `told_today`, the app's guardian loop),
//!
//! and, once a condition has lasted long enough, speaks up (through `raise_alert`, which honours
//! Sir's reply mode) naming the process responsible: "Pardon the interruption, Sir, but your GPU
//! VRAM is at 96 % capacity due to Chrome. Shall I open a live telemetry window or terminate
//! background tasks?". The offer is remembered, so "yes" opens the window and "terminate it"
//! closes the culprit — and both are buttons on the card the butler shows with the alert
//! (`proactive_butler::hardware`). Each kind of warning has a cooldown, so it never nags.

use crate::diagnostics::ProcessUsage;
use crate::telemetry::SystemTelemetry;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub const CHECK_INTERVAL: Duration = Duration::from_secs(10);
const COOLDOWN: Duration = Duration::from_secs(20 * 60);

pub const GPU_TEMP_LIMIT: f32 = 83.0;
pub const CPU_TEMP_LIMIT: f32 = 90.0;
pub const VRAM_LIMIT_PCT: f32 = 95.0;
pub const RAM_LIMIT_PCT: f32 = 90.0;
pub const CPU_LIMIT_PCT: f32 = 95.0;
pub const DISK_FREE_LIMIT_GB: f32 = 5.0;
pub const DISK_FREE_SHARE: f32 = 0.10;
/// Under a tenth free is low only below this (a 2 TB drive with 150 GB left is not full).
pub const DISK_FREE_CAP_GB: f32 = 20.0;

/// The drives said today, in the kit's store (drive → day), so a restart does not say it again.
const TOLD: &str = "disk_low";

fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

/// Whether this drive was said today already.
pub fn told_today(kind: &Kind) -> bool {
    let Kind::DiskLow(drive) = kind else { return false };
    crate::kit::get(TOLD, drive).is_some_and(|day| day == today())
}

/// This drive was said now: not again today.
pub fn note_told(kind: &Kind) {
    if let Kind::DiskLow(drive) = kind {
        let _ = crate::kit::put(TOLD, drive, &json!(today()));
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Kind {
    GpuHot,
    CpuHot,
    VramFull,
    RamFull,
    CpuPegged,
    DiskLow(String),
}

impl Kind {
    /// How long the condition must hold before JAI speaks up.
    fn sustain(&self) -> Duration {
        match self {
            Self::GpuHot => Duration::from_secs(10),
            Self::CpuHot => Duration::from_secs(20),
            Self::VramFull | Self::RamFull => Duration::from_secs(30),
            Self::CpuPegged => Duration::from_secs(60),
            Self::DiskLow(_) => Duration::ZERO,
        }
    }

    /// Which resource names the culprit process.
    fn needs_culprit(&self) -> bool {
        !matches!(self, Self::DiskLow(_))
    }
}

/// A condition that just became worth an alert.
#[derive(Debug, Clone, PartialEq)]
pub struct Anomaly {
    pub kind: Kind,
    /// The measured value (°C, %, GB free).
    pub value: f32,
}

#[derive(Default)]
pub struct Guardian {
    since: HashMap<Kind, Instant>,
    last_alert: HashMap<Kind, Instant>,
}

/// What a confirmation after the alert does.
#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    /// "Yes" → this tool call (a live window).
    pub primary: (&'static str, Value),
    /// "Terminate it" → close this app.
    pub terminate: Option<String>,
}

impl Guardian {
    pub fn new() -> Self {
        Self::default()
    }

    fn conditions(t: &SystemTelemetry) -> Vec<Anomaly> {
        let mut out = Vec::new();
        if let Some(g) = &t.gpu {
            if let Some(temp) = g.temperature_c.filter(|c| *c > GPU_TEMP_LIMIT) {
                out.push(Anomaly { kind: Kind::GpuHot, value: temp });
            }
            if let (Some(used), Some(total)) = (g.vram_used_mb, g.vram_total_mb.filter(|t| *t > 0)) {
                let pct = used as f32 / total as f32 * 100.0;
                if pct > VRAM_LIMIT_PCT {
                    out.push(Anomaly { kind: Kind::VramFull, value: pct });
                }
            }
        }
        if let Some(temp) = t.cpu_temp_c.filter(|c| *c > CPU_TEMP_LIMIT) {
            out.push(Anomaly { kind: Kind::CpuHot, value: temp });
        }
        if t.ram_usage_pct > RAM_LIMIT_PCT {
            out.push(Anomaly { kind: Kind::RamFull, value: t.ram_usage_pct });
        }
        if t.cpu_usage_pct > CPU_LIMIT_PCT {
            out.push(Anomaly { kind: Kind::CpuPegged, value: t.cpu_usage_pct });
        }
        // (Under 5 GB, or under a tenth and 20 GB: a 2 TB drive is full long before 5 GB, and
        // one with 150 GB left is not full at all.)
        for d in t.disks.iter().filter(|d| !d.removable && d.total_gb > 16.0 && (d.free_gb < DISK_FREE_LIMIT_GB || (d.free_gb < d.total_gb * DISK_FREE_SHARE && d.free_gb < DISK_FREE_CAP_GB))) {
            out.push(Anomaly { kind: Kind::DiskLow(d.letter()), value: d.free_gb });
        }
        out
    }

    /// Conditions that have lasted long enough and are out of their cooldown.
    pub fn check(&mut self, t: &SystemTelemetry, now: Instant) -> Vec<Anomaly> {
        let current = Self::conditions(t);
        self.since.retain(|k, _| current.iter().any(|a| a.kind == *k));
        let mut due = Vec::new();
        for a in current {
            let since = *self.since.entry(a.kind.clone()).or_insert(now);
            // A drive is said once a day (`note_told` when it is said); the rest after a cooldown.
            let cooled = match &a.kind {
                Kind::DiskLow(_) => !told_today(&a.kind),
                kind => self.last_alert.get(kind).is_none_or(|last| now.duration_since(*last) >= COOLDOWN),
            };
            if now.duration_since(since) >= a.kind.sustain() && cooled {
                self.last_alert.insert(a.kind.clone(), now);
                due.push(a);
            }
        }
        due
    }
}

/// Processes JAI never offers to terminate.
fn untouchable(name: &str) -> bool {
    let n = name.to_lowercase();
    matches!(
        n.as_str(),
        "system" | "registry" | "memory compression" | "dwm" | "csrss" | "svchost" | "explorer" | "jai"
            | "msmpeng" | "wininit" | "services" | "lsass" | "searchindexer" | "audiodg"
    ) || is_engine(&n)
}

/// His language engine's process (llama.cpp's server).
fn is_engine(name: &str) -> bool {
    name.to_lowercase().starts_with("llama-server")
}

/// The process behind an anomaly: top CPU for the CPU, top memory for RAM; for the GPU the
/// biggest GPU user Windows reports.
pub fn culprit(kind: &Kind, processes: &[ProcessUsage], gpu_pids: &[String]) -> Option<String> {
    let pick = |by_cpu: bool, only: Option<&[String]>| {
        processes
            .iter()
            .filter(|p| only.is_none_or(|o| o.iter().any(|n| n.eq_ignore_ascii_case(&p.name))))
            .max_by(|a, b| if by_cpu { a.cpu_pct.total_cmp(&b.cpu_pct) } else { a.memory_mb.total_cmp(&b.memory_mb) })
            .map(|p| p.name.clone())
    };
    match kind {
        Kind::CpuPegged | Kind::CpuHot => pick(true, None),
        Kind::RamFull => pick(false, None),
        Kind::VramFull | Kind::GpuHot => {
            let gpu_users: Vec<String> = gpu_pids.iter().filter(|n| !untouchable(n)).cloned().collect();
            if gpu_users.is_empty() {
                return pick(kind == &Kind::GpuHot, None);
            }
            pick(kind == &Kind::GpuHot, Some(&gpu_users)).or_else(|| gpu_users.first().cloned())
        }
        Kind::DiskLow(_) => None,
    }
}

/// The spoken alert and what "yes" / "terminate it" will do.
pub fn compose(a: &Anomaly, culprit: Option<&str>, t: &SystemTelemetry) -> (String, Offer) {
    let who = culprit.map(|c| if is_engine(c) { "my own language model".to_string() } else { crate::apps::display_name(c) });
    let due = who.as_ref().map(|w| format!(" due to {w}")).unwrap_or_default();
    let terminate = culprit.filter(|c| !untouchable(c)).map(String::from);
    let ask_terminate = if terminate.is_some() { " or terminate background tasks" } else { "" };
    let telemetry = ("spawn_native_window", json!({ "live": "pc_stats", "title": "PC Stats" }));
    let opener = "Pardon the interruption, Sir, but";
    match &a.kind {
        Kind::VramFull => (
            format!("{opener} your GPU VRAM is at {:.0}% capacity{due}. Shall I open a live telemetry window{ask_terminate}?", a.value),
            Offer { primary: telemetry, terminate },
        ),
        Kind::GpuHot => (
            format!("{opener} your graphics card is running hot at {:.0} degrees{due}. Shall I open a live telemetry window{ask_terminate}?", a.value),
            Offer { primary: telemetry, terminate },
        ),
        Kind::CpuHot => (
            format!("{opener} the processor is running hot at {:.0} degrees{due}. Shall I open a live telemetry window{ask_terminate}?", a.value),
            Offer { primary: telemetry, terminate },
        ),
        Kind::RamFull => (
            format!("{opener} system memory is at {:.0}% — {:.1} of {:.0} gigabytes{due}. Shall I open a live telemetry window{ask_terminate}?", a.value, t.ram_used_gb, t.ram_total_gb),
            Offer { primary: telemetry, terminate },
        ),
        Kind::CpuPegged => (
            format!("{opener} the processor has been above {CPU_LIMIT_PCT:.0}% for over a minute{due}. Shall I open the process monitor{ask_terminate}?"),
            Offer { primary: ("spawn_native_window", json!({ "live": "processes", "title": "Top Processes" })), terminate },
        ),
        // (What fills it is the disk map's to show: a scan is no work for an alert.)
        Kind::DiskLow(drive) => (
            format!("{opener} drive {drive} is down to {:.1} gigabytes of free space. Shall I open the disk map?", a.value),
            Offer { primary: ("open_jai_view", json!({ "view": "disk_map", "path": if drive.ends_with(':') { format!("{drive}\\") } else { drive.clone() } })), terminate: None },
        ),
    }
}

/// Whether the culprit needs the process list (sampling it costs half a second).
pub fn wants_processes(a: &[Anomaly]) -> bool {
    a.iter().any(|x| x.kind.needs_culprit())
}

#[cfg(feature = "desktop-gpu")]
fn nvml() -> Option<&'static nvml_wrapper::Nvml> {
    static NVML: std::sync::OnceLock<Option<nvml_wrapper::Nvml>> = std::sync::OnceLock::new();
    NVML.get_or_init(|| nvml_wrapper::Nvml::init().ok()).as_ref()
}

/// Names of the processes using the GPU (NVML; empty without it).
pub fn gpu_process_names() -> Vec<String> {
    #[cfg(feature = "desktop-gpu")]
    {
        let Some(nvml) = nvml() else { return Vec::new() };
        let Ok(dev) = nvml.device_by_index(0) else { return Vec::new() };
        let mut procs = dev.running_compute_processes().unwrap_or_default();
        procs.extend(dev.running_graphics_processes().unwrap_or_default());
        // Biggest VRAM users first where the driver reports it (it does not under WDDM).
        procs.sort_by_key(|p| std::cmp::Reverse(match p.used_gpu_memory {
            nvml_wrapper::enums::device::UsedGpuMemory::Used(b) => b,
            _ => 0,
        }));
        let mut sys = sysinfo::System::new();
        sys.refresh_processes(sysinfo::ProcessesToUpdate::All);
        let mut names: Vec<String> = Vec::new();
        for p in procs {
            if let Some(proc_) = sys.process(sysinfo::Pid::from_u32(p.pid)) {
                let name = proc_.name().to_string_lossy().trim_end_matches(".exe").to_string();
                if !names.contains(&name) {
                    names.push(name);
                }
            }
        }
        names
    }
    #[cfg(not(feature = "desktop-gpu"))]
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telemetry::{DiskInfo, GpuInfo};

    fn hot_vram() -> SystemTelemetry {
        SystemTelemetry {
            gpu: Some(GpuInfo { name: "RTX 3060 Ti".into(), temperature_c: Some(70.0), vram_used_mb: Some(7900), vram_total_mb: Some(8192), ..Default::default() }),
            cpu_usage_pct: 10.0,
            ram_usage_pct: 50.0,
            ..Default::default()
        }
    }

    #[test]
    fn alerts_need_persistence_and_respect_cooldown() {
        let mut g = Guardian::new();
        let t0 = Instant::now();
        assert!(g.check(&hot_vram(), t0).is_empty(), "a spike is not an alert");
        assert!(g.check(&hot_vram(), t0 + Duration::from_secs(20)).is_empty());
        let due = g.check(&hot_vram(), t0 + Duration::from_secs(30));
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].kind, Kind::VramFull);
        assert!(g.check(&hot_vram(), t0 + Duration::from_secs(40)).is_empty(), "cooldown");
        assert!(g.check(&SystemTelemetry::default(), t0 + Duration::from_secs(50)).is_empty());
    }

    #[test]
    fn low_drives_alert_at_once_name_the_drive_and_are_said_once_a_day() {
        let _kit = crate::kit::test_lock();
        let mut g = Guardian::new();
        let t = SystemTelemetry {
            disks: vec![
                DiskInfo { mount: "C:\\".into(), total_gb: 930.0, free_gb: 3.2, used_pct: 99.6, ..Default::default() },
                DiskInfo { mount: "D:\\".into(), total_gb: 1800.0, free_gb: 600.0, used_pct: 66.0, ..Default::default() },
            ],
            ..Default::default()
        };
        let due = g.check(&t, Instant::now());
        assert_eq!(due, vec![Anomaly { kind: Kind::DiskLow("C:".into()), value: 3.2 }]);
        let (msg, offer) = compose(&due[0], None, &t);
        assert_eq!(msg, "Pardon the interruption, Sir, but drive C: is down to 3.2 gigabytes of free space. Shall I open the disk map?");
        assert_eq!(offer.primary, ("open_jai_view", json!({"view": "disk_map", "path": "C:\\"})));
        // Not said yet (a game holds it back): it stays due. Once said, not again today, not
        // even after it rose and fell again, nor after a restart (the kit's store keeps it).
        assert_eq!(g.check(&t, Instant::now() + Duration::from_secs(10)).len(), 1);
        note_told(&due[0].kind);
        assert!(g.check(&t, Instant::now() + COOLDOWN * 2).is_empty(), "said today");
        let roomy = SystemTelemetry { disks: vec![DiskInfo { mount: "C:\\".into(), total_gb: 930.0, free_gb: 200.0, ..Default::default() }], ..Default::default() };
        assert!(g.check(&roomy, Instant::now() + COOLDOWN * 3).is_empty());
        assert!(Guardian::new().check(&t, Instant::now()).is_empty(), "nor after a restart");
        // A big drive is low under a tenth and 20 GB free, not with 150 GB left.
        let big = |free_gb: f32| SystemTelemetry { disks: vec![DiskInfo { mount: "D:\\".into(), total_gb: 1800.0, free_gb, ..Default::default() }], ..Default::default() };
        assert!(Guardian::new().check(&big(150.0), Instant::now()).is_empty());
        assert_eq!(Guardian::new().check(&big(15.0), Instant::now()), vec![Anomaly { kind: Kind::DiskLow("D:".into()), value: 15.0 }]);
    }

    #[test]
    fn messages_name_the_culprit_and_offer_help() {
        let procs = vec![
            ProcessUsage { name: "chrome".into(), cpu_pct: 12.0, memory_mb: 5200.0, count: 20 },
            ProcessUsage { name: "Cyberpunk2077".into(), cpu_pct: 40.0, memory_mb: 9000.0, count: 1 },
        ];
        let a = Anomaly { kind: Kind::VramFull, value: 96.0 };
        let who = culprit(&a.kind, &procs, &["Cyberpunk2077".into(), "explorer".into()]);
        assert_eq!(who.as_deref(), Some("Cyberpunk2077"));
        let (msg, offer) = compose(&a, who.as_deref(), &hot_vram());
        assert_eq!(msg, "Pardon the interruption, Sir, but your GPU VRAM is at 96% capacity due to Cyberpunk2077. Shall I open a live telemetry window or terminate background tasks?");
        assert_eq!(offer.terminate.as_deref(), Some("Cyberpunk2077"));
        // His language model, busy on the processor, is never offered for termination.
        let (msg, offer) = compose(&Anomaly { kind: Kind::CpuPegged, value: 99.0 }, Some("llama-server"), &hot_vram());
        assert!(msg.contains("due to my own language model") && !msg.contains("terminate"), "{msg}");
        assert!(offer.terminate.is_none());
        assert_eq!(culprit(&Kind::RamFull, &procs, &[]).as_deref(), Some("Cyberpunk2077"));
    }

    #[test]
    fn a_hot_processor_is_an_alert_once_it_has_lasted() {
        let hot = SystemTelemetry { cpu_temp_c: Some(94.0), cpu_usage_pct: 60.0, ram_usage_pct: 40.0, ..Default::default() };
        let mut g = Guardian::new();
        let t0 = Instant::now();
        assert!(g.check(&hot, t0).is_empty(), "a spike is not an alert");
        let due = g.check(&hot, t0 + Duration::from_secs(20));
        assert_eq!(due, vec![Anomaly { kind: Kind::CpuHot, value: 94.0 }]);
        let procs = vec![ProcessUsage { name: "javaw".into(), cpu_pct: 71.0, memory_mb: 6100.0, count: 1 }, ProcessUsage { name: "chrome".into(), cpu_pct: 9.0, memory_mb: 3000.0, count: 14 }];
        let who = culprit(&due[0].kind, &procs, &[]);
        assert_eq!(who.as_deref(), Some("javaw"), "the process working the processor hardest");
        let (msg, offer) = compose(&due[0], who.as_deref(), &hot);
        assert!(msg.contains("the processor is running hot at 94 degrees"), "{msg}");
        assert_eq!(offer.primary.1["live"], "pc_stats");
        // No sensor, no alert; a warm processor is none either.
        assert!(g.check(&SystemTelemetry { cpu_temp_c: None, ..Default::default() }, t0 + Duration::from_secs(60)).is_empty());
        assert!(Guardian::new().check(&SystemTelemetry { cpu_temp_c: Some(78.0), ..Default::default() }, t0).is_empty());
    }
}
