//! How much charge is left in what works without a cable: his mouse, his keyboard, a headset, a
//! controller ("how much battery does my mouse have?", "does anything need charging?"). On Linux
//! the kernel knows it of each whose driver asks, BlueZ of Bluetooth's; on Windows only what
//! Bluetooth's devices tell is there to be read. A wireless Logitech headset is asked itself on
//! both, and its receiver also tells whether it is switched on (`headset`).
use crate::pattern::{re, Regex};
use serde_json::{json, Value};
use std::sync::LazyLock;

pub const TOOL: &str = "device_batteries";

/// From here down a thing wants its cable.
const LOW: u8 = 20;
const KINDS: [(&str, &str); 4] = [("mouse", "mouse|maus"), ("keyboard", "keyboard|tastatur"), ("headset", "headset|head ?phones?|kopfhörer|ear ?(?:buds|phones|pods)|airpods|buds"), ("controller", "controller|game ?pad|joypad")];

#[derive(Debug, Clone, PartialEq)]
struct Battery {
    /// One of `KINDS`, or nothing known.
    kind: &'static str,
    name: String,
    percent: u8,
    charging: bool,
}

pub fn definition() -> Value {
    json!({"type":"function","function":{"name":TOOL,
    "description":"How much battery Sir's wireless mouse, keyboard, headset or controller has left, and whether one needs charging. (Not his phone's.)",
    "parameters":{"type":"object","properties":{
        "device":{"type":"string","enum":["mouse","keyboard","headset","controller","all"]}
    }}}})
}

fn kind_in(text: &str) -> Option<&'static str> {
    static WORDS: LazyLock<Vec<Regex>> = LazyLock::new(|| KINDS.iter().map(|(_, words)| re(&format!(r"\b(?:{words})s?\b"))).collect());
    KINDS.iter().zip(WORDS.iter()).find(|(_, words)| words.is_match(text)).map(|((kind, _), _)| *kind)
}

/// `s`: the fast path's normalised phrase.
pub fn command(s: &str) -> Option<Value> {
    static ALL: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:(?:does|do|is there) (?:i |we )?(?:anything |something |any(?: of my)? (?:devices?|things?) )?(?:that |which )?(?:needs? |has |have |want |wants )(?:to )?(?:be )?(?:charging|charged|charge|recharging)(?: (?:anything|something))?",
            r"|what (?:needs|has to|do i need to|should i|do i have to) (?:to )?(?:be )?(?:charging|charged|charge)|(?:which|what)(?: of my)? (?:devices?|things?) (?:needs?|has to|have to) (?:to )?(?:be )?(?:charging|charged)",
            r"|(?:(?:how are|show me|check|what are|whats|tell me) )?(?:all )?(?:of )?(?:(?:my |the )(?:(?:devices?|wireless) )?|(?:devices?|wireless) )(?:batteries|battery levels|charge levels)(?: doing)?|(?:battery|charge) levels",
            r"|muss ich (?:was|etwas|irgendwas|irgendetwas) (?:auf)?laden|was muss (?:ich )?(?:auf)?(?:laden|geladen werden)|wie (?:voll )?(?:sind|stehen) (?:meine |die )?(?:akkus|batterien))$",
        ))
    });
    static ASKS: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:how (?:much|full|charged|empty|low|high|many percent|is|are)|hows|whats|what is|is|are|does|do|has|check|show me|tell me|wie (?:viel|voll|leer|ist|sind|steht)|ist|sind|hat|muss ich|zeig mir|(?:my |the |mein |meine |der )?\S+ (?:battery|akku|charge)$|(?:battery|akku|akkustand|charge)(?: level)? (?:of|von|vom|in|der|meiner|meines)\b)")
    });
    static CHARGE: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:batter(?:y|ies)|charged?|charging|recharging|akkus?|akkustand|batterien?|ladestand|geladen|aufgeladen|aufladen|laden|percent|prozent|full|voll|empty|leer)\b"));
    // ("How do I charge my mouse?", "how long does the battery last?", "is my mouse battery replaceable?")
    static ELSE: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:how do|how to|how long|last|lasts|best|good|replace\w*|buy|kind|type|size|kaufen|wechseln|hält|while|when|if|with|phone|laptop|screen|sound|volume|broken|kaputt)\b"));
    if ALL.is_match(s) {
        return Some(json!({"device": "all"}));
    }
    let asked = s.split_whitespace().count() <= 11 && ASKS.is_match(s) && CHARGE.is_match(s) && !ELSE.is_match(s);
    kind_in(s).filter(|_| asked).map(|kind| json!({"device": kind}))
}

pub async fn run(args: &Value) -> Result<String, String> {
    // ("Is my headset on?" is asked so, too: one that is off tells no charge.)
    if args["device"] == "headset" && !crate::platform::in_test_session() && tokio::task::spawn_blocking(headset).await.ok().flatten().is_some_and(|(_, on)| !on) {
        let line = if crate::headset::aside() { "Your headset is switched off, Sir. You hear me from the speakers until it is on again." } else { "Your headset is switched off, Sir." };
        return Ok(crate::kit::say(line, line));
    }
    let all = if crate::platform::in_test_session() { Vec::new() } else { tokio::task::spawn_blocking(read).await.map_err(|e| e.to_string())? };
    let line = told(&all, args["device"].as_str().filter(|device| *device != "all"));
    Ok(crate::kit::say(&line, &line))
}

/// Everything that tells its battery: (its name, percent, whether it is charging).
pub fn levels() -> Vec<(String, u8, bool)> {
    read().into_iter().map(|b| (if b.name.is_empty() { b.kind.to_string() } else { b.name }, b.percent, b.charging)).collect()
}

fn told(all: &[Battery], asked: Option<&str>) -> String {
    let of: Vec<&Battery> = all.iter().filter(|b| asked.is_none_or(|kind| b.kind == kind)).collect();
    if of.is_empty() {
        return asked.map_or("Nothing here tells me its charge, Sir.".into(), |kind| format!("Your {kind} doesn't tell this PC its charge, Sir."));
    }
    // ("Your mouse", but of two mice each by its name.)
    let called = |b: &Battery| if b.kind.is_empty() || of.iter().filter(|other| other.kind == b.kind).count() > 1 { b.name.clone() } else { b.kind.to_string() };
    let at: Vec<String> = of.iter().map(|b| format!("your {} is at {} percent{}", called(b), b.percent, if b.charging { " and charging" } else { "" })).collect();
    let low: Vec<String> = of.iter().filter(|b| b.percent <= LOW && !b.charging).map(|b| called(b)).collect();
    let and = crate::briefing::join_and;
    let ends = match (low.len(), of.len()) {
        (0, 1) => String::new(),
        (0, _) => " Nothing needs charging yet.".into(),
        (_, 1) => " It wants its cable soon.".into(),
        (1, _) => format!(" Your {} wants its cable soon.", low[0]),
        _ => format!(" Your {} want their cables soon.", and(&low)),
    };
    format!("{}, Sir.{ends}", crate::pim::capitalise(&and(&at)))
}

/// What a device is by the keys it has (`capabilities/key`: words of 64 keys, the last ones first),
/// one text for each of its parts.
#[cfg(any(target_os = "linux", test))]
fn kind_by(keys: &[String], name: &str) -> &'static str {
    let has = |key: usize| {
        keys.iter().any(|part| part.split_whitespace().rev().nth(key / 64).and_then(|word| u64::from_str_radix(word, 16).ok()).is_some_and(|word| word >> (key % 64) & 1 == 1))
    };
    const SOUTH: usize = 0x130;
    const LEFT: usize = 0x110;
    const LETTERS: [usize; 2] = [30, 44];
    match kind_in(&name.to_lowercase()) {
        Some(kind) => kind,
        // (A controller's touchpad clicks as a mouse does, and a mouse may type its macros.)
        None if has(SOUTH) => "controller",
        None if has(LEFT) => "mouse",
        None if LETTERS.into_iter().all(has) => "keyboard",
        None => "",
    }
}

#[cfg(target_os = "linux")]
fn read() -> Vec<Battery> {
    let told = |file: std::path::PathBuf| std::fs::read_to_string(file).ok().map(|text| text.trim().to_string());
    let supplies = std::fs::read_dir("/sys/class/power_supply").into_iter().flatten().flatten().map(|entry| entry.path());
    let mut all: Vec<Battery> = supplies
        // (A laptop's own battery is no device's.)
        .filter(|at| told(at.join("scope")).as_deref() == Some("Device"))
        .filter_map(|at| {
            let level = |word: String| ["Critical", "Low", "Normal", "High", "Full"].iter().position(|known| *known == word).map(|n| [5, 15, 50, 80, 100][n]);
            let percent = told(at.join("capacity")).and_then(|percent| percent.parse().ok()).or_else(|| level(told(at.join("capacity_level"))?))?;
            let name = told(at.join("model_name")).filter(|name| !name.is_empty()).unwrap_or_else(|| "wireless device".into());
            let parts = std::fs::read_dir(at.join("device/input")).into_iter().flatten().flatten();
            let keys: Vec<String> = parts.filter_map(|part| told(part.path().join("capabilities/key"))).collect();
            Some(Battery { kind: kind_by(&keys, &name), percent, charging: told(at.join("status")).as_deref() == Some("Charging"), name })
        })
        .collect();
    for heard in bluetooth().unwrap_or_default().into_iter().chain(headsets()) {
        if !all.iter().any(|b| b.name == heard.name) {
            all.push(heard);
        }
    }
    all.sort_by(|a, b| (a.kind, &a.name).cmp(&(b.kind, &b.name)));
    all
}

/// The charge of Logitech's wireless headsets: the kernel asks only the maker's mice and keyboards. (On Linux where Solaar's
/// or Steam's rules let programs talk to them.)
#[cfg(any(target_os = "linux", windows))]
fn headsets() -> Vec<Battery> {
    receivers()
        .into_iter()
        .filter_map(|(name, mut device)| {
            let (percent, charging) = cell(|asks| exchange(&mut device, asks).ok())?;
            Some(Battery { kind: "headset", name, percent, charging })
        })
        .collect()
}

/// The receivers of Logitech's wireless headsets by the headset's name. (They stay plugged in when it is switched off.)
#[cfg(target_os = "linux")]
fn receivers() -> Vec<(String, std::fs::File)> {
    let nodes = std::fs::read_dir("/sys/class/hidraw").into_iter().flatten().flatten();
    nodes
        .filter_map(|node| {
            let about = std::fs::read_to_string(node.path().join("device/uevent")).ok()?;
            let of = |key: &str| about.lines().find_map(|line| line.strip_prefix(key));
            let name = of("HID_NAME=").filter(|name| of("HID_ID=").is_some_and(|id| id.contains(":0000046D:")) && kind_in(&name.to_lowercase()) == Some("headset"))?;
            let device = std::fs::OpenOptions::new().read(true).write(true).open(std::path::Path::new("/dev").join(node.file_name())).ok()?;
            Some((name.to_string(), device))
        })
        .collect()
}

/// (Windows: every part of every device has a path of its own; the one that answers is the right one.)
#[cfg(windows)]
fn receivers() -> Vec<(String, std::fs::File)> {
    use std::os::windows::{fs::OpenOptionsExt as _, io::AsRawHandle as _};
    use windows::core::{GUID, PCWSTR};
    use windows::Win32::{Devices::DeviceAndDriverInstallation as install, Devices::HumanInterfaceDevice::HidD_GetProductString, Foundation::HANDLE, Storage::FileSystem::FILE_FLAG_OVERLAPPED};
    const PARTS: GUID = GUID::from_u128(0x4d1e55b2_f16f_11cf_88cb_001111000030);
    let mut length = 0u32;
    // SAFETY: the list is as long as Windows said it is.
    let paths = unsafe {
        if install::CM_Get_Device_Interface_List_SizeW(&mut length, &PARTS, PCWSTR::null(), install::CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != install::CR_SUCCESS {
            return Vec::new();
        }
        let mut paths = vec![0u16; length as usize];
        if install::CM_Get_Device_Interface_ListW(&PARTS, PCWSTR::null(), &mut paths, install::CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != install::CR_SUCCESS {
            return Vec::new();
        }
        paths
    };
    let paths = paths.split(|c| *c == 0).map(String::from_utf16_lossy).filter(|path| path.to_lowercase().contains("vid_046d"));
    paths
        .filter_map(|path| {
            let device = std::fs::OpenOptions::new().read(true).write(true).custom_flags(FILE_FLAG_OVERLAPPED.0).open(path).ok()?;
            let mut name = [0u16; 127];
            // SAFETY: an open device, and a buffer with its size in bytes.
            let told = unsafe { HidD_GetProductString(HANDLE(device.as_raw_handle() as isize), name.as_mut_ptr().cast(), std::mem::size_of_val(&name) as u32) };
            let name = String::from_utf16_lossy(&name).trim_end_matches('\0').trim().to_string();
            (told.as_bool() && kind_in(&name.to_lowercase()) == Some("headset")).then_some((name, device))
        })
        .collect()
}

/// Sir's wireless headset and whether it is switched on, as its receiver tells. None: there is none that tells.
pub fn headset() -> Option<(String, bool)> {
    #[cfg(any(target_os = "linux", windows))]
    return receivers().into_iter().find_map(|(name, mut device)| Some((name, is_on(|asks| exchange(&mut device, asks))?)));
    #[cfg(not(any(target_os = "linux", windows)))]
    None
}

/// Whether what a receiver answers comes from a headset that is switched on. (It knows the number of the headset's feature by itself; to the
/// question for the cell it answers with an error while the headset is off.)
#[cfg(any(target_os = "linux", windows, test))]
fn is_on(mut ask: impl FnMut([u8; 3]) -> Result<[u8; 3], Silence>) -> Option<bool> {
    let [feature, ..] = ask([0, 0x1f, 0x20]).ok().filter(|told| told[0] != 0)?;
    match ask([feature, 0, 0]) {
        Ok(_) => Some(true),
        Err(Silence::Off) => Some(false),
        Err(Silence::Unknown) => None,
    }
}

/// Why a question got no answer.
#[cfg(any(target_os = "linux", windows, test))]
#[derive(Clone, Copy, Debug, PartialEq)]
enum Silence {
    /// The receiver says that the headset is not there.
    Off,
    /// Nobody said anything, or that it is busy.
    Unknown,
}

/// What `said` is to `question`: its answer, or the error that names it. None: it is about something else.
#[cfg(any(target_os = "linux", windows, test))]
fn answer(question: &[u8; 20], said: &[u8]) -> Option<Result<[u8; 3], Silence>> {
    const BUSY: u8 = 8;
    if said.len() >= 7 && said[..4] == question[..4] {
        return Some(Ok([said[4], said[5], said[6]]));
    }
    (said.len() >= 6 && said[2] == 0xff && said[3..5] == question[2..4]).then(|| Err(if said[5] == BUSY { Silence::Unknown } else { Silence::Off }))
}

/// A question to a device: its feature, by the number it has there, and two bytes beside it.
#[cfg(any(target_os = "linux", windows, test))]
fn question(asks: [u8; 3]) -> [u8; 20] {
    let mut question = [0u8; 20];
    question[..6].copy_from_slice(&[0x11, 0xff, asks[0], 0x0b, asks[1], asks[2]]);
    question
}

/// What a device that speaks HID++ 2.0 says of its cell: how full it is, and whether it is being charged.
/// (`ask`: its feature, by the number it has there, and two bytes beside it.)
#[cfg(any(target_os = "linux", windows, test))]
fn cell(mut ask: impl FnMut([u8; 3]) -> Option<[u8; 3]>) -> Option<(u8, bool)> {
    // (Its own number for the feature 0x1F20, "ADC measurement"; none is 0.)
    let [feature, ..] = ask([0, 0x1f, 0x20]).filter(|told| told[0] != 0)?;
    let [high, low, state] = ask([feature, 0, 0]).filter(|told| told[2] & 1 == 1)?;
    /// Millivolts of a lithium cell, and how full it is then.
    const FULL: [(u16, u16); 13] =
        [(4186, 100), (4067, 90), (3989, 80), (3922, 70), (3859, 60), (3811, 50), (3778, 40), (3751, 30), (3717, 20), (3671, 10), (3646, 5), (3579, 2), (3500, 0)];
    let volts = u16::from_be_bytes([high, low]).clamp(FULL[12].0, FULL[0].0);
    let step = FULL.windows(2).find(|step| volts >= step[1].0)?;
    let ((above, more), (below, less)) = (step[0], step[1]);
    let percent = less + ((volts - below) * (more - less) + (above - below) / 2) / (above - below);
    Some((percent as u8, state & 2 != 0))
}

/// One question to it and its answer, within half a second. (It is asked by others, too, and tells of its keys.)
#[cfg(target_os = "linux")]
fn exchange(device: &mut std::fs::File, asks: [u8; 3]) -> Result<[u8; 3], Silence> {
    use std::io::{Read as _, Write as _};
    use std::os::fd::AsRawFd as _;
    let question = question(asks);
    device.write_all(&question).map_err(|_| Silence::Unknown)?;
    let until = std::time::Instant::now() + std::time::Duration::from_millis(500);
    loop {
        let left = until.checked_duration_since(std::time::Instant::now()).ok_or(Silence::Unknown)?.as_millis() as i32;
        let mut there = libc::pollfd { fd: device.as_raw_fd(), events: libc::POLLIN, revents: 0 };
        // SAFETY: one descriptor, open as long as `device` is.
        if unsafe { libc::poll(&mut there, 1, left) } < 1 {
            return Err(Silence::Unknown);
        }
        let mut said = [0u8; 64];
        let length = device.read(&mut said).map_err(|_| Silence::Unknown)?;
        if let Some(told) = answer(&question, &said[..length]) {
            return told;
        }
    }
}

/// (Windows: each step is given up when the half second is over.)
#[cfg(windows)]
fn exchange(device: &mut std::fs::File, asks: [u8; 3]) -> Result<[u8; 3], Silence> {
    use std::os::windows::io::AsRawHandle as _;
    use windows::Win32::Foundation::{BOOL, ERROR_IO_PENDING, HANDLE};
    use windows::Win32::Storage::FileSystem::{ReadFile, WriteFile};
    use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, GetOverlappedResultEx, OVERLAPPED};
    let (question, handle) = (question(asks), HANDLE(device.as_raw_handle() as isize));
    let until = std::time::Instant::now() + std::time::Duration::from_millis(500);
    let step = |begin: &mut dyn FnMut(*mut OVERLAPPED) -> windows::core::Result<()>| -> Option<usize> {
        let (mut state, mut moved) = (OVERLAPPED::default(), 0u32);
        if begin(&mut state).is_err_and(|e| e.code() != ERROR_IO_PENDING.to_hresult()) {
            return None;
        }
        let left = until.saturating_duration_since(std::time::Instant::now()).as_millis() as u32;
        // SAFETY: `state` and the buffer live until the step is over: one that is given up is waited for.
        unsafe {
            if GetOverlappedResultEx(handle, &state, &mut moved, left, BOOL::from(false)).is_ok() {
                return Some(moved as usize);
            }
            let _ = CancelIoEx(handle, Some(&state));
            let _ = GetOverlappedResult(handle, &state, &mut moved, BOOL::from(true));
        }
        None
    };
    // SAFETY: an open device, and buffers that outlive their step.
    step(&mut |state| unsafe { WriteFile(handle, Some(&question), None, Some(state)) }).ok_or(Silence::Unknown)?;
    loop {
        let mut said = [0u8; 64];
        let length = step(&mut |state| unsafe { ReadFile(handle, Some(&mut said), None, Some(state)) }).ok_or(Silence::Unknown)?;
        if let Some(told) = answer(&question, &said[..length.min(said.len())]) {
            return told;
        }
    }
}

/// Bluetooth's devices, as BlueZ knows them. (Where it doesn't run, it isn't woken for this.)
#[cfg(target_os = "linux")]
fn bluetooth() -> Option<Vec<Battery>> {
    use std::collections::HashMap;
    use zbus::zvariant::{OwnedObjectPath, OwnedValue};
    const SERVICE: &str = "org.bluez";
    let bus = zbus::blocking::Connection::system().ok()?;
    zbus::blocking::fdo::DBusProxy::new(&bus).ok()?.name_has_owner(SERVICE.try_into().ok()?).ok().filter(|there| *there)?;
    let manager = zbus::blocking::Proxy::new(&bus, SERVICE, "/", "org.freedesktop.DBus.ObjectManager").ok()?;
    let known: HashMap<OwnedObjectPath, HashMap<String, HashMap<String, OwnedValue>>> = manager.call("GetManagedObjects", &()).ok()?;
    let read = |parts: &HashMap<String, HashMap<String, OwnedValue>>| {
        let percent = u8::try_from(parts.get("org.bluez.Battery1")?.get("Percentage")?).ok()?;
        let device = parts.get("org.bluez.Device1")?;
        let word = |key: &str| device.get(key).and_then(|word| <&str>::try_from(word).ok()).unwrap_or_default();
        let kind = match word("Icon") {
            "input-mouse" => "mouse",
            "input-keyboard" => "keyboard",
            "input-gaming" => "controller",
            icon if icon.starts_with("audio-head") => "headset",
            _ => kind_in(&word("Alias").to_lowercase()).unwrap_or(""),
        };
        Some(Battery { kind, name: word("Alias").to_string(), percent, charging: false })
    };
    Some(known.values().filter_map(read).collect())
}

/// What Bluetooth's devices have told Windows (its settings show the same figure).
#[cfg(windows)]
fn read() -> Vec<Battery> {
    use windows::core::{w, GUID, PCWSTR};
    use windows::Win32::Devices::{DeviceAndDriverInstallation as install, Properties::DEVPROPKEY};
    const CHARGE: DEVPROPKEY = DEVPROPKEY { fmtid: GUID::from_u128(0x104ea319_6ee2_4701_bd47_8ddbf425bbe5), pid: 2 };
    const NAME: DEVPROPKEY = DEVPROPKEY { fmtid: GUID::from_u128(0xb725f130_47ef_101a_a5f1_02608c9eebac), pid: 10 };
    let told = |id: &[u16], key: &DEVPROPKEY| -> Option<Vec<u8>> {
        let (mut node, mut kind, mut bytes) = (0u32, Default::default(), vec![0u8; 512]);
        let mut size = bytes.len() as u32;
        // SAFETY: `id` ends with a zero, and `size` is what `bytes` holds.
        let found = unsafe {
            install::CM_Locate_DevNodeW(&mut node, PCWSTR(id.as_ptr()), install::CM_LOCATE_DEVNODE_NORMAL) == install::CR_SUCCESS
                && install::CM_Get_DevNode_PropertyW(node, key, &mut kind, Some(bytes.as_mut_ptr()), &mut size, 0) == install::CR_SUCCESS
        };
        bytes.truncate(size as usize);
        found.then_some(bytes)
    };
    let mut all: Vec<Battery> = Vec::new();
    for bus in [w!("BTHENUM"), w!("BTHLE")] {
        let flags = install::CM_GETIDLIST_FILTER_ENUMERATOR | install::CM_GETIDLIST_FILTER_PRESENT;
        let mut length = 0u32;
        // SAFETY: the list is as long as Windows said it is.
        let ids = unsafe {
            if install::CM_Get_Device_ID_List_SizeW(&mut length, bus, flags) != install::CR_SUCCESS {
                continue;
            }
            let mut ids = vec![0u16; length as usize];
            if install::CM_Get_Device_ID_ListW(bus, &mut ids, flags) != install::CR_SUCCESS {
                continue;
            }
            ids
        };
        for id in ids.split_inclusive(|c| *c == 0).filter(|id| id.len() > 1) {
            let Some(&percent) = told(id, &CHARGE).as_deref().and_then(<[u8]>::first) else { continue };
            let wide: Vec<u16> = told(id, &NAME).unwrap_or_default().chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
            let name = String::from_utf16_lossy(&wide).trim_end_matches(" Hands-Free AG").trim_end_matches(" Hands-Free").to_string();
            if !name.is_empty() && !all.iter().any(|b| b.name == name) {
                all.push(Battery { kind: kind_in(&name.to_lowercase()).unwrap_or(""), name, percent, charging: false });
            }
        }
    }
    all.extend(headsets());
    all
}

#[cfg(not(any(windows, target_os = "linux")))]
fn read() -> Vec<Battery> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_about_a_charge_is_told_from_the_rest() {
        let said = |text: &str| command(&crate::intents::normalize_phrase(text)).map(|args| args["device"].as_str().unwrap_or_default().to_string());
        for (text, device) in [
            ("How much battery does my mouse have?", "mouse"),
            ("How much battery has my keyboard left?", "keyboard"),
            ("Is my mouse charged?", "mouse"),
            ("How full is my headset?", "headset"),
            ("What's the battery of my controller?", "controller"),
            ("mouse battery", "mouse"),
            ("Battery level of my headset", "headset"),
            ("How many percent does my mouse have?", "mouse"),
            ("Muss ich meine Maus laden?", "mouse"),
            ("Does my keyboard need charging?", "keyboard"),
            ("Wie voll ist meine Maus?", "mouse"),
            ("Wie viel Akku hat meine Tastatur noch?", "keyboard"),
            ("Ist mein Headset geladen?", "headset"),
            ("What needs charging?", "all"),
            ("Does anything need charging?", "all"),
            ("Do I need to charge anything?", "all"),
            ("How are my batteries?", "all"),
            ("Muss ich was aufladen?", "all"),
        ] {
            assert_eq!(said(text).as_deref(), Some(device), "{text}");
        }
        for text in [
            "How do I charge my mouse?", "Charge my mouse", "Set my headset to 50 percent", "How long does my mouse battery last?", "Remind me to charge my mouse", "My mouse is broken", "Is my keyboard on?", "How much battery does my phone have?", "Turn on my headset",
            "Is the mouse pointer visible?", "What's the best mouse?", "Which keyboard has the best battery?", "Do I need to go?", "What needs to be done?", "Empty the trash", "Make the mouse faster", "Is the screen full?", "What are batteries?",
        ] {
            assert_eq!(said(text), None, "{text}");
        }
    }

    #[test]
    fn a_device_is_known_by_its_keys() {
        // (A mouse whose macros type, a keyboard, a controller with its touchpad.)
        let keys = |words: &[&str]| words.iter().map(|word| word.to_string()).collect::<Vec<_>>();
        assert_eq!(kind_by(&keys(&["3f 0 0 0 0 ffff0001 0 0 0 fffffffffffffffe"]), "G Something"), "mouse");
        assert_eq!(kind_by(&keys(&["3f 0 0 0 0 1 0 0 0 fffffffffffffffe"]), "G Something"), "keyboard");
        assert_eq!(kind_by(&keys(&["7fdb000000000000 0 0 0 0", "10000 0 0 0 0"]), "Wireless"), "controller");
        assert_eq!(kind_by(&[], "PRO Wireless Headset"), "headset");
        assert_eq!(kind_by(&[], "Something"), "");
    }

    #[test]
    fn charges_are_told_in_one_line() {
        let has = |kind: &'static str, name: &str, percent, charging| Battery { kind, name: name.into(), percent, charging };
        let desk = [has("keyboard", "K1", 91, false), has("mouse", "M1", 42, false)];
        assert_eq!(told(&desk, Some("mouse")), "Your mouse is at 42 percent, Sir.");
        assert_eq!(told(&desk, None), "Your keyboard is at 91 percent and your mouse is at 42 percent, Sir. Nothing needs charging yet.");
        assert_eq!(told(&desk, Some("headset")), "Your headset doesn't tell this PC its charge, Sir.");
        assert_eq!(told(&[], None), "Nothing here tells me its charge, Sir.");
        assert_eq!(told(&[has("mouse", "M1", 9, false)], Some("mouse")), "Your mouse is at 9 percent, Sir. It wants its cable soon.");
        assert_eq!(told(&[has("mouse", "M1", 9, true)], Some("mouse")), "Your mouse is at 9 percent and charging, Sir.");
        assert_eq!(told(&[has("mouse", "M1", 9, false), has("mouse", "M2", 80, false)], None), "Your M1 is at 9 percent and your M2 is at 80 percent, Sir. Your M1 wants its cable soon.");
    }

    #[test]
    fn a_headset_that_is_off_is_told_from_one_that_says_nothing() {
        // What Sir's receiver answered while the headset was off (2027-01-01): the number of the feature, then an error for the cell.
        let (feature, cell) = (question([0, 0x1f, 0x20]), question([8, 0, 0]));
        let told = [0x11, 0xff, 0x00, 0x0b, 0x08, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let error = |code: u8| [0x11, 0xff, 0xff, 0x08, 0x0b, code, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        assert_eq!(answer(&feature, &told), Some(Ok([8, 0, 0])));
        assert_eq!(answer(&cell, &error(5)), Some(Err(Silence::Off)));
        assert_eq!(answer(&cell, &error(8)), Some(Err(Silence::Unknown)), "busy is not gone");
        assert_eq!((answer(&cell, &told), answer(&feature, &error(5)), answer(&cell, &[0x11, 0xff])), (None, None, None), "about something else, or cut short");
        let asked = |of_cell: Result<[u8; 3], Silence>| is_on(|asks| if asks[0] == 0 { Ok([8, 0, 0]) } else { of_cell });
        assert_eq!((asked(Ok([0x0f, 0xa0, 1])), asked(Err(Silence::Off)), asked(Err(Silence::Unknown))), (Some(true), Some(false), None));
        assert_eq!((is_on(|_| Err(Silence::Off)), is_on(|_| Ok([0, 0, 0]))), (None, None), "one that doesn't know of its cell tells nothing");
    }

    #[test]
    fn a_headsets_charge_is_read_from_the_voltage_of_its_cell() {
        let says = |volts: u16, state: u8| {
            cell(move |asks| match asks {
                [0, 0x1f, 0x20] => Some([8, 0, 4]),
                [8, 0, 0] => Some([(volts >> 8) as u8, volts as u8, state]),
                _ => None,
            })
        };
        for (volts, state, wanted) in [(3759, 1, Some((33, false))), (4300, 3, Some((100, true))), (3400, 1, Some((0, false))), (3778, 1, Some((40, false))), (3900, 0, None)] {
            assert_eq!(says(volts, state), wanted, "{volts} mV");
        }
        assert_eq!(cell(|_| Some([0, 0, 0])), None, "it knows no such feature");
        assert_eq!(cell(|_| None), None, "it is switched off");
    }

    /// `JAI_BATTERIES=1 … --ignored --nocapture`: what this PC tells of its devices.
    #[test]
    #[ignore = "reads this PC's devices"]
    fn what_this_pc_tells() {
        println!("{}", told(&read(), None));
    }
}
