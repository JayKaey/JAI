//! The Guardian: JAI watches over the machine on his own, like in the films. Every 10 s he
//! checks the latest telemetry (no extra sampling) for
//!
//! * the GPU above 83 °C or its VRAM above 95 % (Sir's 8 GB RTX 3060 Ti),
//! * the processor above 90 °C (where the board reports a sensor),
//! * system RAM above 90 %,
//! * the CPU pegged above 95 % for over a minute,
//! * a fixed drive below 5 GB free, or below a tenth and 20 GB (said once a day per drive:
//!   `told_today`),
//!
//! and, once a condition has lasted long enough, speaks up (through `raise_alert`, which honours
//! Sir's reply mode) naming the process responsible: "Pardon the interruption, Sir, but your GPU
//! VRAM is at 96 % capacity due to Chrome. Shall I open a live telemetry window or terminate
//! background tasks?". The offer is remembered, so "yes" opens the window and "terminate it"
//! closes the culprit — and both are buttons on the card the butler shows with the alert
//! (`proactive_butler::hardware`). Each kind of warning has a cooldown, so it never nags, and
//! Sir switches each off by itself ("stop warning me about memory", the settings' NOTICES).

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

/// A drive worth telling Sir about: under 5 GB, or under a tenth and 20 GB (a 2 TB drive is full
/// long before 5 GB, and one with 150 GB left is not full at all). Small and boot partitions
/// (`/boot`, `/efi`, a recovery partition) are always this full, so they never count.
pub fn disk_low(d: &crate::telemetry::DiskInfo) -> bool {
    let boot = d.mount.starts_with("/boot") || d.mount.starts_with("/efi");
    !d.removable && !boot && d.total_gb > 16.0 && (d.free_gb < DISK_FREE_LIMIT_GB || (d.free_gb < d.total_gb * DISK_FREE_SHARE && d.free_gb < DISK_FREE_CAP_GB))
}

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
    crate::announcements::brings_up(kind.warning(), "");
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

    /// The warning it is, by the word Sir switches it with (`WARNINGS`).
    pub fn warning(&self) -> &'static str {
        match self {
            Self::VramFull => "graphics memory",
            Self::RamFull => "memory",
            Self::GpuHot | Self::CpuHot => "heat",
            Self::CpuPegged => "processor",
            Self::DiskLow(_) => "drive",
        }
    }
}

/// The warnings Sir can switch off one by one (`config.quiet_warnings` holds the first word of
/// each), and what he may call each (the longer name first: "graphics memory" is no "memory").
pub const WARNINGS: [(&str, &str); 6] = [
    ("graphics memory", r"graphics (?:card )?memory|video memory|gpu memory|v ?ram|grafikspeicher"),
    ("memory", r"memory|ram|arbeitsspeicher"),
    ("heat", r"heat|hot|temperatures?|overheat(?:s|ing)?|hitze|temperatur|heiß"),
    ("processor", r"processor|cpu|prozessor"),
    ("drive", r"drives?|disks?|storage|speicherplatz|festplatte"),
    ("failed builds", r"(?:failed |failing |broken )?builds?|gradle"),
];

/// Those that wait until Sir asks for them: a busy PC is no fault, and he works on what fails to
/// build. (2026-12-11: "really annoying"; on 2026-12-27 ten such cards in an hour, and he closed him.)
pub const QUIET: [&str; 4] = ["graphics memory", "memory", "processor", "failed builds"];

/// Whether Sir has this warning on (`word`: one of `WARNINGS`).
pub fn warns(c: &crate::config::JaiConfig, word: &str) -> bool {
    !c.quiet_warnings.iter().any(|q| q == word)
}

pub fn set_warning(c: &mut crate::config::JaiConfig, word: &str, on: bool) {
    c.quiet_warnings.retain(|q| q != word);
    if !on {
        c.quiet_warnings.push(word.to_string());
    }
}

/// Which warning Sir's words mean: one of `WARNINGS`, or "all" (none named, or the PC's).
fn warning_of(what: &str) -> Option<&'static str> {
    if matches!(what.trim_start_matches("my ").trim_start_matches("the "), "" | "pc" | "computer" | "system" | "hardware" | "everything" | "anything") {
        return Some("all");
    }
    WARNINGS.iter().find(|(_, words)| crate::pattern::Regex::new(&format!(r"\b(?:{words})\b")).is_ok_and(|re| re.is_match(what))).map(|(word, _)| *word)
}

/// "Stop warning me about memory", "turn off the RAM notifications", "warn me about memory
/// again", "tell me when a build fails"; none named is all of them ("turn off your
/// notifications"); "which warnings are on". "Don't notify me about that any more" is what he last
/// brought up himself, whatever it was.
pub fn command(s: &str) -> Option<Value> {
    use std::sync::LazyLock;
    const NOTICES: &str = r"(?:warnings?|notifications?|alerts?|notices?|warnungen|benachrichtigungen|meldungen)";
    const THE: &str = r"(?:(?:all\s+)?(?:the|your|those|these|deine|die)\s+|all\s+|alle\s+)?";
    static OFF: LazyLock<crate::pattern::Regex> = LazyLock::new(|| {
        crate::pattern::Regex::new(&format!(
            r"^(?:please\s+)?(?:(?:stop|quit)\s+(?:warning|notifying|alerting|telling)\s+me|(?:don t|dont|do not|never)\s+(?:warn|notify|alert|tell)\s+me)(?:\s+(?:about|when|if|of|that)\s+(?P<a>.+?))?(?:\s+(?:anymore|any more))?$|^(?:please\s+)?(?:turn off|switch off|disable|mute|silence|stop|no more)\s+{THE}(?:(?P<b>.+?)\s+)?{NOTICES}$|^(?:please\s+)?(?:turn|switch)\s+{THE}(?:(?P<c>.+?)\s+)?{NOTICES}\s+off$"
        ))
        .expect("warnings off")
    });
    static ON: LazyLock<crate::pattern::Regex> = LazyLock::new(|| {
        let names = WARNINGS.map(|(_, words)| words).join("|");
        crate::pattern::Regex::new(&format!(
            r"^(?:please\s+)?(?:warn|notify|alert)\s+me\s+(?:about|when|if|of)\s+(?P<a>.+?)\s+again$|^(?:please\s+)?(?:turn on|switch on|enable|unmute)\s+{THE}(?:(?P<b>.+?)\s+)?{NOTICES}(?:\s+again)?$|^(?:please\s+)?(?:turn|switch)\s+{THE}(?:(?P<c>.+?)\s+)?{NOTICES}\s+(?:back\s+)?on(?:\s+again)?$|^(?:please\s+)?(?:warn|notify|alert)\s+me\s+(?:about|of)\s+(?:(?:my|the|a|an|high|low|full|busy|hot)\s+)*(?P<d>{names})(?:\s+(?:use|usage|load))?$|^(?:(?:please\s+)?(?:warn|notify|alert|tell)\s+me\s+(?:when|whenever|if)\s+(?:an?|the|my|any)|(?:sag|sage|melde)\s+(?:mir\s+)?(?:bescheid\s+)?wenn\s+(?:ein|der|mein))\s+(?P<e>build)\s+(?:fails|failed|breaks|is\s+broken|fehlschlägt|scheitert|kaputt\s+(?:geht|ist))$"
        ))
        .expect("warnings on")
    });
    static STATUS: LazyLock<crate::pattern::Regex> =
        LazyLock::new(|| crate::pattern::Regex::new(r"^(?:which|what)\s+(?:warnings|notifications|alerts)\s+(?:are|do you have)\s+(?:on|off|switched on|switched off|active|muted)$|^what\s+do\s+you\s+warn\s+me\s+about$").expect("warnings status"));
    static THAT: LazyLock<crate::pattern::Regex> = LazyLock::new(|| {
        const IT: &str = r"(?:that|this|it|these|those|(?:such|those|these)\s+things|(?:things|stuff|something)\s+like\s+(?:that|this))";
        const NO_MORE: &str = r"(?:\s+(?:anymore|any more|again|ever again|ever|in (?:the )?future|please))";
        crate::pattern::Regex::new(&format!(
            r"^(?:please\s+)?(?:(?:stop|quit)\s+(?:warning|notifying|alerting|bothering|informing|telling)\s+me(?:\s+(?:about|of|with))?\s+{IT}{NO_MORE}*|(?:don t|dont|don't|do not|never)\s+(?:warn|notify|alert|bother|inform)\s+me\s+(?:about|of|with)\s+{IT}{NO_MORE}*|(?:don t|dont|don't|do not|never)\s+tell\s+me(?:\s+(?:about|of))?\s+{IT}{NO_MORE}+|i\s+(?:don t|dont|don't|do not)\s+(?:want|need)\s+to\s+(?:hear|know|be\s+(?:told|notified|warned|informed))(?:\s+(?:about|of))?\s+{IT}{NO_MORE}+|(?:sag|sage|erzähl|erzähle|melde)\s+mir\s+(?:das|so ?was|so\s+etwas|davon)\s+(?:bitte\s+)?(?:nicht mehr|nie wieder|nie mehr)|(?:benachrichtige|informiere|warne)\s+mich\s+(?:bitte\s+)?(?:darüber|davon|davor|über\s+so ?was|über\s+das)\s+(?:bitte\s+)?(?:nicht mehr|nie wieder|nie mehr)|(?:das|so ?was|davon)\s+will\s+ich\s+(?:nicht mehr|nie wieder|nie mehr)\s+(?:hören|wissen))$"
        ))
        .expect("no more of that")
    });
    static THAT_AGAIN: LazyLock<crate::pattern::Regex> =
        LazyLock::new(|| crate::pattern::Regex::new(r"^(?:please\s+)?(?:(?:warn|notify|alert|tell)\s+me\s+(?:about|of)\s+(?:that|this|it)\s+again|(?:sag|sage|melde)\s+mir\s+das\s+wieder|(?:benachrichtige|informiere|warne)\s+mich\s+(?:darüber|davon|davor)\s+wieder)$").expect("that again"));
    let s = s.trim().trim_end_matches(['?', '.', '!']);
    if STATUS.is_match(s) {
        return Some(json!({"action": "status"}));
    }
    if THAT.is_match(s) {
        // (Nothing of his own just now: "that" is something else, a reminder perhaps.)
        let (kind, _) = crate::announcements::last()?;
        return Some(json!({"action": "off", "what": WARNINGS.iter().find(|(word, _)| *word == kind).map_or("that", |(word, _)| *word)}));
    }
    if THAT_AGAIN.is_match(s) && !crate::kit::list(crate::announcements::UNWANTED).is_empty() {
        return Some(json!({"action": "on", "what": "that"}));
    }
    let (c, on) = OFF.captures(s).map(|c| (c, false)).or_else(|| ON.captures(s).map(|c| (c, true)))?;
    let what = ["a", "b", "c", "d", "e"].iter().find_map(|name| c.name(name)).map_or("", |m| m.as_str());
    // ("Stop telling me" alone is about what he just said, not about his warnings.)
    (!(what.is_empty() && s.contains("tell"))).then_some(())?;
    Some(json!({"action": if on { "on" } else { "off" }, "what": warning_of(what)?}))
}

/// The `pc_warnings` tool: one warning, or all he brings up on his own, on or off; which are on.
pub fn run(ctx: &crate::tools::ToolContext, args: &Value) -> Result<String, String> {
    use crate::kit::say;
    let what = args["what"].as_str().unwrap_or("all");
    match args["action"].as_str().unwrap_or("status") {
        "status" => {
            let on: Vec<String> = ctx.config.read(|c| WARNINGS.iter().filter(|(word, _)| c.proactive_alerts && warns(c, word)).map(|(word, _)| word.to_string()).collect());
            let quiet: String = crate::kit::list(crate::announcements::UNWANTED).iter().filter_map(|(_, line, _)| Some(format!("\nNot said any more: {}", line.as_str()?))).collect();
            Ok(if on.is_empty() {
                say(format!("PC warnings: all off.{quiet}"), "I bring nothing up on my own at the moment, Sir.")
            } else {
                say(format!("PC warnings on: {}.{quiet}", on.join(", ")), format!("I warn you about {}, Sir.", crate::briefing::join_and(&on)))
            })
        }
        "off" if what == "that" => Ok(match crate::announcements::last() {
            Some((kind, line)) => {
                crate::kit::put(crate::announcements::UNWANTED, &kind, &json!(line))?;
                say(format!("Not said any more: {line}"), "Very good, Sir. I won't bring that up again.")
            }
            None => say("Nothing brought up.", "I haven't brought anything up just now, Sir."),
        }),
        "on" if what == "that" => Ok(match crate::kit::list(crate::announcements::UNWANTED).pop() {
            Some((kind, line, _)) => {
                crate::kit::remove(crate::announcements::UNWANTED, &kind);
                say(format!("Said again: {}", line.as_str().unwrap_or_default()), "I'll tell you about that again, Sir.")
            }
            None => say("Nothing was switched off.", "I still tell you about that, Sir."),
        }),
        action @ ("on" | "off") if what == "all" => {
            let on = action == "on";
            for (kind, ..) in crate::kit::list(crate::announcements::UNWANTED).iter().filter(|_| on) {
                crate::kit::remove(crate::announcements::UNWANTED, kind);
            }
            ctx.config.update(|c| {
                // (On again as they were; with nothing switched off, he means every one.)
                if on && c.proactive_alerts {
                    c.quiet_warnings.clear();
                }
                c.proactive_alerts = on;
            });
            Ok(if on { say("Notifications: on.", "I'll speak up again when something needs you, Sir.") } else { say("Notifications: off.", "Very good, Sir. I'll bring nothing up on my own.") })
        }
        action @ ("on" | "off") => {
            let word = WARNINGS.iter().map(|(word, _)| *word).find(|word| *word == what).ok_or_else(|| format!("I have no warning called '{what}', Sir."))?;
            ctx.config.update(|c| {
                set_warning(c, word, action == "on");
                // (Asked for by name, it is said: the switch for all of them goes on with it.)
                c.proactive_alerts |= action == "on";
            });
            Ok(if action == "on" { say(format!("Warnings about {word}: on."), format!("I'll warn you about {word} from now on, Sir.")) } else { say(format!("Warnings about {word}: off."), format!("No more warnings about {word}, Sir.")) })
        }
        other => Err(format!("The warnings know no '{other}'.")),
    }
}

/// A condition that just became worth an alert.
#[derive(Debug, Clone, PartialEq)]
pub struct Anomaly {
    pub kind: Kind,
    /// The measured value (°C, %, GB free).
    pub value: f32,
}

impl Anomaly {
    /// How loudly it asks: a hot part past its danger point, a nearly empty drive or memory at
    /// the limit is critical (said now); the rest is major (said when Sir is idle) except a full
    /// graphics memory short of the brim and a busy processor, which only get a card.
    pub fn severity(&self) -> crate::speech_gate::Tier {
        use crate::speech_gate::Tier;
        let v = self.value;
        match &self.kind {
            Kind::GpuHot if v >= GPU_TEMP_LIMIT + 9.0 => Tier::Critical,
            Kind::CpuHot if v >= CPU_TEMP_LIMIT + 7.0 => Tier::Critical,
            Kind::RamFull if v >= 97.0 => Tier::Critical,
            Kind::DiskLow(_) if v < 1.0 => Tier::Critical,
            Kind::DiskLow(_) if v >= DISK_FREE_LIMIT_GB => Tier::Minor,
            Kind::VramFull if v < 99.0 => Tier::Minor,
            Kind::CpuPegged => Tier::Minor,
            _ => Tier::Major,
        }
    }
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
        for d in t.disks.iter().filter(|d| disk_low(d)) {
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

/// Processes JAI never offers to terminate: the system's own (without KWin or Plasma's shell
/// Sir's desktop is gone), and his.
pub(crate) fn untouchable(name: &str) -> bool {
    let n = name.to_lowercase();
    matches!(
        n.as_str(),
        "system" | "registry" | "memory compression" | "dwm" | "csrss" | "svchost" | "explorer" | "jai"
            | "msmpeng" | "wininit" | "services" | "lsass" | "searchindexer" | "audiodg"
    ) || ["kwin_", "xwayland", "plasma", "systemd", "pipewire", "wireplumber", "dbus-", "ksmserver", "kded", "sddm", "xdg-", "wineserver"].iter().any(|system| n.starts_with(system))
        || is_engine(&n)
}

/// His language engine's process (llama.cpp's server).
pub(crate) fn is_engine(name: &str) -> bool {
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
        sys.refresh_processes_specifics(sysinfo::ProcessesToUpdate::All, sysinfo::ProcessRefreshKind::new());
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

    #[test]
    fn what_asks_loudly_is_by_how_bad_it_is() {
        use crate::speech_gate::Tier;
        let tier = |kind: Kind, value: f32| Anomaly { kind, value }.severity();
        assert_eq!(tier(Kind::GpuHot, 84.0), Tier::Major);
        assert_eq!(tier(Kind::GpuHot, 93.0), Tier::Critical);
        assert_eq!(tier(Kind::CpuHot, 91.0), Tier::Major);
        assert_eq!(tier(Kind::RamFull, 98.0), Tier::Critical);
        assert_eq!(tier(Kind::VramFull, 96.0), Tier::Minor, "a card only");
        assert_eq!(tier(Kind::VramFull, 99.5), Tier::Major);
        assert_eq!(tier(Kind::CpuPegged, 99.0), Tier::Minor);
        assert_eq!(tier(Kind::DiskLow("C:".into()), 12.0), Tier::Minor);
        assert_eq!(tier(Kind::DiskLow("C:".into()), 3.0), Tier::Major);
        assert_eq!(tier(Kind::DiskLow("C:".into()), 0.4), Tier::Critical);
    }

    /// Sir, 2026-12-04: "I also want to be able to disable the notifications JAI gives me, like
    /// when something is using a lot of RAM". Each warning by its name, all of them with none.
    #[test]
    fn sir_switches_each_warning_off_by_its_name() {
        let order = |action: &str, what: &str| Some(json!({"action": action, "what": what}));
        for (said, what) in [
            ("stop warning me about memory", "memory"),
            ("stop telling me when something is using a lot of ram", "memory"),
            ("don t warn me about ram anymore", "memory"),
            ("turn off the ram notifications", "memory"),
            ("turn the memory warnings off", "memory"),
            ("no more vram warnings", "graphics memory"),
            ("disable the graphics memory warnings", "graphics memory"),
            ("stop warning me when my pc gets hot", "heat"),
            ("mute the cpu alerts", "processor"),
            ("stop warning me about disk space", "drive"),
            ("turn off your notifications", "all"),
            ("disable all notifications", "all"),
            ("turn off the pc warnings", "all"),
            ("stop notifying me", "all"),
        ] {
            assert_eq!(command(said), order("off", what), "{said}");
        }
        for (said, what) in [
            ("warn me about memory again", "memory"),
            ("turn the ram warnings back on", "memory"),
            ("turn on your notifications", "all"),
            ("enable the heat warnings again", "heat"),
            ("warn me about high memory usage", "memory"),
            ("warn me about failed builds", "failed builds"),
            ("tell me when a build fails", "failed builds"),
            ("sag mir bescheid wenn ein build fehlschlägt", "failed builds"),
        ] {
            assert_eq!(command(said), order("on", what), "{said}");
        }
        assert_eq!(command("stop telling me about failed builds"), order("off", "failed builds"));
        assert_eq!(command("which warnings are on?"), Some(json!({"action": "status"})));
        for said in ["stop telling me", "turn off the weather warnings", "mute discord notifications", "stop the music", "warn me before it rains", "turn off the lights", "stop notifying me when mom messages me", "warn me about the weather", "tell me when the build is done"] {
            assert_eq!(command(said), None, "{said}");
        }
        // "That" is what he brought up last, a PC warning by its name.
        crate::announcements::brings_up("a guardian's test", "The kettle boils, Sir.");
        for said in ["don t notify me about that anymore", "don't tell me that again", "stop telling me that", "I don't want to hear about that anymore".to_lowercase().as_str(), "stop bothering me with that", "sag mir das nicht mehr", "benachrichtige mich darüber nicht mehr"] {
            assert_eq!(command(said).map(|a| a["action"].clone()), Some(json!("off")), "{said}");
        }
        for said in ["don't tell me that", "tell me about that", "i don't want to hear that song", "don't tell me about the end of the film"] {
            assert_eq!(command(said), None, "{said}");
        }
        // As he says them, they reach the tool.
        for (said, action, what) in [("Stop warning me about RAM.", "off", "memory"), ("Turn off your notifications.", "off", "all"), ("Warn me about memory again.", "on", "memory"), ("Tell me when a build fails.", "on", "failed builds")] {
            let route = crate::phrasings::route(said);
            assert!(route.as_ref().is_some_and(|(tool, args)| tool.to_string() == "pc_warnings" && args["action"] == action && args["what"] == what), "{said}: {route:?}");
        }
        // Each kind has its switch, and one switched off twice is off once. What is no fault waits
        // until he asks for it.
        let mut c = crate::config::JaiConfig::default();
        assert!(c.proactive_alerts && WARNINGS.iter().all(|(word, _)| warns(&c, word) != QUIET.contains(word)));
        c.quiet_warnings.clear();
        set_warning(&mut c, "memory", false);
        set_warning(&mut c, "memory", false);
        assert_eq!(c.quiet_warnings, ["memory"]);
        assert!(!warns(&c, Kind::RamFull.warning()) && warns(&c, Kind::VramFull.warning()) && warns(&c, Kind::DiskLow("C:".into()).warning()));
        set_warning(&mut c, "memory", true);
        assert!(c.quiet_warnings.is_empty());
        for kind in [Kind::GpuHot, Kind::CpuHot, Kind::VramFull, Kind::RamFull, Kind::CpuPegged, Kind::DiskLow("D:".into())] {
            assert!(WARNINGS.iter().any(|(word, _)| *word == kind.warning()), "{kind:?}");
        }
    }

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
