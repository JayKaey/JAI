//! "Eject my USB stick", "wirf den USB-Stick aus", "can I pull out the stick?": what is still to be
//! written goes out, its folders are let go, and it may be pulled out. Only what hangs on a USB
//! port, and never by force: what a program still uses stays.
use crate::kit::say;
use crate::pattern::{re, Regex};
use serde_json::{json, Value};
use std::sync::LazyLock;
use std::time::Duration;

pub const TOOL: &str = "eject_drive";

/// A stick, a card or a disk on a USB port that holds a medium.
#[derive(Debug, Clone, PartialEq)]
struct Drive {
    name: String,
    /// What the system knows it by, and its parts whose folders are open.
    id: String,
    mounts: Vec<String>,
    /// Its port can be switched off as well.
    off: bool,
}

pub fn definition() -> Value {
    json!({"type":"function","function":{"name":TOOL,
    "description":"Ejects Sir's USB stick, memory card or external disk, so that it can be pulled out safely.",
    "parameters":{"type":"object","properties":{
        "name":{"type":"string","description":"which stick, if he names one"},
        "all":{"type":"boolean"}
    }}}})
}

/// `s`: the fast path's normalised phrase.
pub fn command(s: &str) -> Option<Value> {
    static ASKS: LazyLock<[Regex; 2]> = LazyLock::new(|| {
        const WHAT: &str = r"(?:(?:usb|external|externe|externen)(?:[\s-]*(?:sticks?|drives?|keys?|disks?|laufwerke?|platten?|festplatten?|hard\s+(?:drives?|disks?)))|(?:flash|thumb|pen|memory)[\s-]*(?:drives?|sticks?)|sd[\s-]*(?:cards?|karten?)|memory\s+cards?|speicherkarten?|(?:usb\s+)?sticks?)";
        const MY: &str = r"(?:(?:all|my|the|that|this|of|alle|meine|meinen|den|die|das)\s+)*";
        [
            format!(r"^(?:safely\s+)?(?:eject|remove|unmount|disconnect|unplug)\s+(?P<my>{MY})(?:(?P<n>[\w.-]+(?:\s+[\w.-]+){{0,3}}?)\s+)??(?P<what>{WHAT})(?:\s+safely)?$|^(?:can|may)\s+i\s+(?:(?:now|safely)\s+)*(?:pull\s+out|take\s+out|unplug|remove|pull)\s+(?P<my2>{MY})(?P<what2>{WHAT})(?:\s+(?:now|out))*$"),
            format!(r"^(?:wirf|werfe?)\s+(?P<my>{MY})(?P<what>{WHAT})\s+(?:sicher\s+)?aus$|^(?P<my2>{MY})(?P<what2>{WHAT})\s+(?:sicher\s+)?(?:auswerfen|entfernen|trennen)$|^(?:entferne?|trenne?)\s+(?P<my3>{MY})(?P<what3>{WHAT})(?:\s+sicher)?$|^(?:kann|darf)\s+ich\s+(?:(?:jetzt|schon)\s+)*(?P<my4>{MY})(?P<what4>{WHAT})\s+(?:(?:jetzt|schon|sicher)\s+)*(?:abziehen|rausziehen|herausziehen|entfernen|ziehen)$"),
        ]
        .map(|pattern| re(&pattern))
    });
    let c = ASKS.iter().find_map(|asks| asks.captures(s))?;
    let all = ["my", "my2", "my3", "my4"].iter().filter_map(|n| c.name(n)).any(|my| my.as_str().split_whitespace().any(|word| matches!(word, "all" | "alle")));
    let name = c.name("n").map(|n| n.as_str());
    let both = name.is_some_and(|name| matches!(name, "both" | "both of them" | "all of them" | "beide" | "alle beide"));
    // ("Remove the photos from the USB stick": what is on it.)
    if !both && name.is_some_and(|name| name.split_whitespace().any(|word| matches!(word, "from" | "off" | "on" | "of" | "in" | "and" | "to"))) {
        return None;
    }
    Some(json!({"name": name.filter(|_| !both), "all": all || both}))
}

/// Those he means: the one there is, the one he names, or all.
fn meant(drives: Vec<Drive>, name: &str, all: bool) -> Result<Vec<Drive>, String> {
    let names = |some: &[Drive]| crate::briefing::join_and(&some.iter().map(|drive| drive.name.clone()).collect::<Vec<_>>());
    let words = plain(name).to_lowercase();
    // ("The second one": as he told them.)
    const NTH: [&[&str]; 3] = [&["first", "erste", "ersten"], &["second", "zweite", "zweiten"], &["third", "dritte", "dritten"]];
    if let Some(one) = NTH.iter().position(|nth| nth.iter().any(|nth| words.split(' ').next() == Some(nth))).and_then(|i| drives.get(i)) {
        return Ok(vec![one.clone()]);
    }
    let some: Vec<Drive> = drives.iter().filter(|drive| words.split(' ').all(|word| drive.name.to_lowercase().contains(word))).cloned().collect();
    match (some.len(), drives.len()) {
        (_, 0) => Err("There is no stick in this PC, Sir.".into()),
        (0, 1) => Err(format!("There is only {}, Sir. {INSTEAD}", names(&drives))),
        (0, _) => Err(format!("There is none of that name, Sir, but {}. {WHICH}", names(&drives))),
        (n, _) if n > 1 && !all => Err(format!("There are {n}, Sir: {}. {WHICH}", names(&some))),
        _ => Ok(some),
    }
}

/// How a drive calls itself, fit to be said: letters, digits and little else.
fn plain(name: &str) -> String {
    let name: String = name.chars().map(|c| if c.is_alphanumeric() || "-.".contains(c) { c } else { ' ' }).collect();
    name.split_whitespace().take(4).collect::<Vec<_>>().join(" ").chars().take(30).collect()
}

pub async fn run(ctx: &crate::tools::ToolContext, args: &Value) -> Result<String, String> {
    if crate::platform::hands_off() || crate::live_self_tester::dry() {
        return Ok(say("Would eject the stick (not from a test).", "Done, Sir."));
    }
    let (name, all) = (args["name"].as_str().unwrap_or("").to_string(), args["all"] == true);
    let mut job = tokio::task::spawn_blocking(move || {
        let gone = meant(system::drives()?, &name, all)?;
        gone.iter().try_for_each(system::eject)?;
        Ok(if gone.len() == 1 { format!("{} can be pulled out now, Sir.", gone[0].name) } else { "They can all be pulled out now, Sir.".to_string() })
    });
    // (A slow stick takes its time to be written full.)
    if let Ok(done) = tokio::time::timeout(Duration::from_secs(6), &mut job).await {
        let line = done.map_err(|e| e.to_string())?.unwrap_or_else(|why: String| why);
        if line.ends_with(WHICH) {
            crate::missing::run(&json!({"question": line, "orders": ["eject the {} stick"], "tool": TOOL}))?;
        } else if line.ends_with(INSTEAD) {
            ctx.focus.note_offer(crate::focus::PendingOffer { tool: TOOL.into(), args: json!({}), terminate: None });
        }
        return Ok(say(&line, &line));
    }
    let events = ctx.stark.events.clone();
    tokio::spawn(async move {
        if let Ok(done) = job.await {
            let _ = events.send(crate::stark::StarkEvent::Say(done.unwrap_or_else(|why| why)));
        }
    });
    let line = "It is still being written to, Sir. I'll tell you when it can go.";
    Ok(say(line, line))
}

const IN_USE: &str = "Something still uses it, Sir, so I left it in.";
const WHICH: &str = "Which one?";
const INSTEAD: &str = "Shall I eject that one?";

/// By udisks, as Dolphin does it.
#[cfg(target_os = "linux")]
mod system {
    use super::{plain, Drive, IN_USE};
    use std::collections::HashMap;
    use zbus::blocking::{Connection, Proxy};
    use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

    const SERVICE: &str = "org.freedesktop.UDisks2";
    const DRIVE: &str = "org.freedesktop.UDisks2.Drive";
    type Parts = HashMap<String, HashMap<String, OwnedValue>>;

    fn text<'a>(part: &'a HashMap<String, OwnedValue>, key: &str) -> &'a str {
        part.get(key).and_then(|word| <&str>::try_from(word).ok()).unwrap_or("")
    }

    fn yes(part: &HashMap<String, OwnedValue>, key: &str) -> bool {
        part.get(key).and_then(|word| bool::try_from(word).ok()) == Some(true)
    }

    pub fn drives() -> Result<Vec<Drive>, String> {
        let nobody = |e: zbus::Error| format!("The system doesn't tell me its drives, Sir: {e}");
        let bus = Connection::system().map_err(nobody)?;
        let manager = Proxy::new(&bus, SERVICE, "/org/freedesktop/UDisks2", "org.freedesktop.DBus.ObjectManager").map_err(nobody)?;
        let known: HashMap<OwnedObjectPath, Parts> = manager.call("GetManagedObjects", &()).map_err(nobody)?;
        Ok(found(&known.into_iter().map(|(path, parts)| (path.to_string(), parts)).collect()))
    }

    pub(super) fn found(known: &HashMap<String, Parts>) -> Vec<Drive> {
        let mut drives: Vec<Drive> = known
            .iter()
            .filter_map(|(path, parts)| Some((path, parts.get(DRIVE)?)))
            .filter(|(_, drive)| text(drive, "ConnectionBus") == "usb" && yes(drive, "MediaAvailable") && !yes(drive, "Optical"))
            .filter_map(|(path, drive)| {
                let blocks: Vec<(&String, &Parts)> = known
                    .iter()
                    .filter(|(_, parts)| parts.get("org.freedesktop.UDisks2.Block").and_then(|block| block.get("Drive")).is_some_and(|of| matches!(&**of, Value::ObjectPath(of) if of.as_str() == path)))
                    .collect();
                let open = |parts: &Parts| parts.get("org.freedesktop.UDisks2.Filesystem").and_then(|fs| fs.get("MountPoints")).is_some_and(|at| matches!(&**at, Value::Array(at) if !at.is_empty()));
                // (The disk the system itself runs from is none to pull out.)
                if blocks.iter().any(|(_, parts)| parts.get("org.freedesktop.UDisks2.Block").is_some_and(|block| yes(block, "HintSystem")) && open(parts)) {
                    return None;
                }
                let label = blocks.iter().filter_map(|(_, parts)| parts.get("org.freedesktop.UDisks2.Block")).map(|block| plain(text(block, "IdLabel"))).find(|label| !label.is_empty());
                let name = label.or_else(|| Some(plain(&format!("{} {}", text(drive, "Vendor"), text(drive, "Model")))).filter(|name| !name.is_empty())).unwrap_or_else(|| "The stick".into());
                let mounts = blocks.iter().filter(|(_, parts)| open(parts)).map(|(path, _)| path.to_string()).collect();
                Some(Drive { name, id: path.clone(), mounts, off: yes(drive, "CanPowerOff") })
            })
            .collect();
        drives.sort_by(|a, b| a.name.cmp(&b.name));
        drives
    }

    pub fn eject(drive: &Drive) -> Result<(), String> {
        let bus = Connection::system().map_err(|e| e.to_string())?;
        let ask = |path: &str, interface: &str, method: &str| -> Result<(), String> {
            let options: HashMap<&str, Value> = HashMap::from([("auth.no_user_interaction", Value::from(true))]);
            let proxy = Proxy::new(&bus, SERVICE, path, interface).map_err(|e| e.to_string())?;
            proxy.call::<_, _, ()>(method, &(options,)).map_err(|e| {
                tracing::warn!("[EJECT] {method}: {e}");
                if e.to_string().contains("busy") { IN_USE.to_string() } else { "The system didn't let go of it, Sir, so it has to stay in for now.".to_string() }
            })
        };
        for part in &drive.mounts {
            ask(part, "org.freedesktop.UDisks2.Filesystem", "Unmount")?;
        }
        ask(&drive.id, DRIVE, if drive.off { "PowerOff" } else { "Eject" })
    }
}

/// Windows' removable drives, by their letters.
#[cfg(windows)]
mod system {
    use super::{plain, Drive, IN_USE};
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use windows::core::HSTRING;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW};

    pub fn drives() -> Result<Vec<Drive>, String> {
        const DRIVE_REMOVABLE: u32 = 2;
        // SAFETY: a call without arguments.
        let there = unsafe { GetLogicalDrives() };
        let letters = (0..26u8).filter(|n| there >> n & 1 == 1).map(|n| (b'A' + n) as char);
        Ok(letters
            .filter_map(|letter| {
                let root = HSTRING::from(format!(r"{letter}:\"));
                let mut label = [0u16; 64];
                // SAFETY: `root` ends with a zero, `label` says how long it is. (It fails where no medium is in.)
                let holds = unsafe { GetDriveTypeW(&root) } == DRIVE_REMOVABLE && unsafe { GetVolumeInformationW(&root, Some(&mut label), None, None, None, None) }.is_ok();
                let label = plain(&String::from_utf16_lossy(&label).replace('\0', " "));
                holds.then(|| Drive { name: if label.is_empty() { format!("Drive {letter}") } else { label }, id: letter.to_string(), mounts: Vec::new(), off: false })
            })
            .collect())
    }

    pub fn eject(drive: &Drive) -> Result<(), String> {
        const FSCTL_LOCK_VOLUME: u32 = 0x0009_0018;
        const FSCTL_DISMOUNT_VOLUME: u32 = 0x0009_0020;
        const IOCTL_STORAGE_EJECT_MEDIA: u32 = 0x002D_4808;
        let volume = std::fs::OpenOptions::new().read(true).write(true).share_mode(3).open(format!(r"\\.\{}:", drive.id)).map_err(|_| IN_USE.to_string())?;
        volume.sync_all().ok();
        let control = |code: u32| {
            let mut got = 0u32;
            // SAFETY: a control code without buffers on an open volume.
            unsafe { windows::Win32::System::IO::DeviceIoControl(HANDLE(volume.as_raw_handle() as isize), code, None, 0, None, 0, Some(&mut got), None) }
        };
        // (Locked only when nothing holds a file on it.)
        control(FSCTL_LOCK_VOLUME).map_err(|_| IN_USE.to_string())?;
        control(FSCTL_DISMOUNT_VOLUME).and_then(|_| control(IOCTL_STORAGE_EJECT_MEDIA)).map_err(|e| {
            tracing::warn!("[EJECT] {e}");
            "The system didn't let go of it, Sir, so it has to stay in for now.".to_string()
        })
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod system {
    use super::Drive;

    pub fn drives() -> Result<Vec<Drive>, String> {
        Ok(Vec::new())
    }

    pub fn eject(_: &Drive) -> Result<(), String> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stick_is_ejected_by_word() {
        let order = |said: &str| command(&crate::intents::normalize_phrase(said));
        let one = json!({"name": null, "all": false});
        for said in [
            "Eject my USB stick", "eject the usb drive", "Safely remove the USB stick", "unmount the sd card", "Eject the stick, please", "remove the external drive", "Can I pull out the USB stick now?", "can I unplug the external hard drive",
            "Wirf den USB-Stick aus", "USB Stick auswerfen", "Entferne den USB-Stick sicher", "Kann ich den USB-Stick abziehen?", "Darf ich die SD-Karte jetzt rausziehen?",
        ] {
            assert_eq!(order(said), Some(one.clone()), "{said}");
            assert_eq!(crate::phrasings::route(said).map(|(tool, _)| tool).as_deref(), Some(TOOL), "{said}");
        }
        assert_eq!(order("Eject all my USB sticks"), Some(json!({"name": null, "all": true})));
        assert_eq!(order("eject the Kingston stick"), Some(json!({"name": "kingston", "all": false})));
        // (What he answers to "Which one?" is put into such an order.)
        assert_eq!(order("eject the SanDisk Ultra-Fit stick"), Some(json!({"name": "sandisk ultra-fit", "all": false})));
        assert_eq!(order("eject the both of them stick"), Some(json!({"name": null, "all": true})));
        for not in ["remove the photos from my usb stick", "remove the last song", "stick to the plan", "unplug the printer", "open the usb stick", "what is on my usb stick", "eject the crew", "remove the stick figure"] {
            assert_eq!(order(not), None, "{not}");
        }
    }

    #[test]
    fn he_ejects_the_one_he_is_told() {
        let drive = |name: &str| Drive { name: name.into(), id: name.into(), mounts: Vec::new(), off: true };
        let both = vec![drive("KINGSTON"), drive("Photos 2026")];
        assert_eq!(meant(Vec::new(), "", false), Err("There is no stick in this PC, Sir.".into()));
        assert_eq!(meant(vec![drive("KINGSTON")], "", false).map(|some| some.len()), Ok(1));
        assert_eq!(meant(both.clone(), "photos", false), Ok(vec![drive("Photos 2026")]));
        assert_eq!(meant(both.clone(), "", true).map(|some| some.len()), Ok(2));
        assert_eq!(meant(both.clone(), "", false), Err("There are 2, Sir: KINGSTON and Photos 2026. Which one?".into()));
        assert_eq!(meant(both.clone(), "second one", false), Ok(vec![drive("Photos 2026")]));
        // One that is not there never lets another one go.
        assert_eq!(meant(both, "sandisk", false), Err("There is none of that name, Sir, but KINGSTON and Photos 2026. Which one?".into()));
        assert_eq!(meant(vec![drive("Photos 2026")], "sandisk", false), Err("There is only Photos 2026, Sir. Shall I eject that one?".into()));
        assert_eq!(meant(vec![drive("SanDisk Ultra Fit"), drive("KINGSTON")], "sandisk fit", false).map(|some| some.len()), Ok(1));
        assert_eq!(plain("Max's\nstick: \"open\" me now, Sir"), "Max s stick open");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn only_what_hangs_on_a_usb_port_is_a_stick() {
        use std::collections::HashMap;
        use zbus::zvariant::{ObjectPath, OwnedValue, Value};
        let owned = |value: Value<'_>| OwnedValue::try_from(value).unwrap();
        let drive = |bus: &str, medium: bool| {
            let part = HashMap::from([("ConnectionBus".to_string(), owned(bus.into())), ("MediaAvailable".to_string(), owned(medium.into())), ("Model".to_string(), owned("Ultra Fit".into())), ("CanPowerOff".to_string(), owned(true.into()))]);
            HashMap::from([("org.freedesktop.UDisks2.Drive".to_string(), part)])
        };
        let block = |of: &str, system: bool, at: Vec<Vec<u8>>| {
            let part = HashMap::from([("Drive".to_string(), owned(Value::ObjectPath(ObjectPath::try_from(of.to_string()).unwrap()))), ("HintSystem".to_string(), owned(system.into())), ("IdLabel".to_string(), owned("".into()))]);
            HashMap::from([("org.freedesktop.UDisks2.Block".to_string(), part), ("org.freedesktop.UDisks2.Filesystem".to_string(), HashMap::from([("MountPoints".to_string(), owned(at.into()))]))])
        };
        let known = HashMap::from([
            ("/d/disk".to_string(), drive("", true)),
            ("/b/sda1".to_string(), block("/d/disk", true, vec![b"/".to_vec()])),
            ("/d/stick".to_string(), drive("usb", true)),
            ("/b/sdb1".to_string(), block("/d/stick", false, vec![b"/run/media/max/stick".to_vec()])),
            ("/b/sdb2".to_string(), block("/d/stick", false, Vec::new())),
            ("/d/reader".to_string(), drive("usb", false)),
            ("/d/live".to_string(), drive("usb", true)),
            ("/b/sdc1".to_string(), block("/d/live", true, vec![b"/".to_vec()])),
        ]);
        assert_eq!(system::found(&known), [Drive { name: "Ultra Fit".into(), id: "/d/stick".into(), mounts: vec!["/b/sdb1".into()], off: true }]);
    }
}
