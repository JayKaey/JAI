//! "Give my browser more processing power", "prioritise Minecraft", "Firefox soll Vorrang haben":
//! whose turn comes first where the processor is short. On Linux that is the weight of the
//! program's own unit in systemd, on Windows the priority of its processes: both go with the
//! program, and "back to normal" makes all equal again.
use crate::kit::say;
use crate::pattern::{re, Regex};
use crate::tools::ToolContext;
use serde_json::{json, Value};
use std::sync::{LazyLock, Mutex};

pub const TOOL: &str = "processor_share";

/// The programs that have another share by Sir's word, each with the processes it had then.
static CHANGED: Mutex<Vec<(String, Vec<u32>)>> = Mutex::new(Vec::new());

fn changed() -> std::sync::MutexGuard<'static, Vec<(String, Vec<u32>)>> {
    CHANGED.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn definition() -> Value {
    json!({"type":"function","function":{"name":TOOL,
    "description":"Gives a program of Sir's (his browser, his game, the one in front) more or less processing power than the others, or its normal share again.",
    "parameters":{"type":"object","properties":{
        "program":{"type":"string","description":"none with 'normal': all of them"},
        "share":{"type":"string","enum":["more","less","normal"]}
    },"required":["share"]}}})
}

/// `s`: the fast path's normalised phrase.
pub fn command(s: &str) -> Option<Value> {
    // ("P": the program. "POWER": "processing power", "CPU time", "Rechenleistung".)
    const POWER: &str = r"(?:(?:processing|processor|computing|cpu|rechen|prozessor)(?:[\s-]*(?:power|performance|time|resources|leistung|zeit|ressourcen|kraft))?|power|performance|resources|leistung|ressourcen)";
    static ASKS: LazyLock<[(&str, Regex); 3]> = LazyLock::new(|| {
        const MORE: &str = concat!(
            r"(?:give|allocate|assign|grant) P (?:(?:some|a bit|a little|much|way|even|a lot) )?more (?:of the )?POWER|(?:(?:add|put|allocate|assign|give|use|send) )?(?:some )?more POWER (?:to|into|on|for|behind) P",
            r"|(?:divert|they work|redirect|reroute|route|shift|transfer|channel|move|put|send) (?:(?:some|all|the|my|spare|free|available|extra|additional|more) )*(?:(?:processing|processor|computing|cpu) )?(?:power|performance|resources) (?:to|into|towards|on|behind) P",
            r"|(?:give|assign) P (?:the )?(?:(?:high|higher|highest|top|more|first) )?priority|prioriti[sz]e P|(?:make|set) P (?:to )?(?:an? |the |my )?(?:(?:high|higher|highest|top|first) )?priority|boost P",
            r"|gib P (?:(?:etwas|viel|noch|ein bisschen|ein wenig) )?mehr POWER|mehr POWER für P|gib P (?:(?:mehr|hohe|höhere|höchste|die höchste) )?(?:vorrang|priorität)|P soll vorrang haben|priorisiere? P",
        );
        const LESS: &str = concat!(
            r"(?:give|allocate|assign) P (?:(?:a bit|a little|much|way) )?less (?:of the )?POWER|(?:(?:give|use) )?less POWER (?:to|for) P|(?:give|set) P (?:to )?(?:a |the )?low(?:er|est)? priority|(?:lower|reduce) the priority of P",
            r"|gib P weniger (?:POWER|priorität)|weniger POWER für P|gib P (?:eine )?niedrige(?:re)? priorität",
        );
        const NORMAL: &str = concat!(
            r"(?:give|set|put|bring) P (?:back )?(?:to )?(?:(?:its|the|a) )?(?:normal|usual|default)(?: (?:priority|share|POWER))?(?: (?:back|again))?|take (?:the |that )?(?:(?:extra|more) )?POWER (?:(?:back|away) )*(?:from|off) P(?: again)?",
            r"|stop (?:prioriti[sz]ing|boosting) P|(?:normal priority for|reset the priority of) P|gib P (?:wieder )?normale (?:POWER|priorität)|P wieder (?:auf )?normal",
        );
        let program = re(r"\bP\b");
        [("more", MORE), ("less", LESS), ("normal", NORMAL)].map(|(share, ways)| (share, re(&format!("^(?:{})$", program.replace_all(&ways.replace("POWER", POWER), "(.+?)")))))
    });
    static ALL: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:you can have|take|i give you|give me|divert|redirect|reroute|shift|transfer|put|send) (?:the |that )?(?:(?:extra|processing|processor|computing|cpu) )*(?:power|performance|resources) back(?: to normal)?$|^(?:reset|remove|clear) (?:all )?(?:the |my )?(?:program )?priorities$|^setze? (?:die|alle) prioritäten zurück$")
    });
    // ("Divert" is often heard as "they work".)
    static EQUALLY: LazyLock<Regex> = LazyLock::new(|| {
        const EVEN: &str = concat!(
            r"^(?:(?:divert|they work|distribute|divide|split|share|spread|balance|level|allocate|give|verteile?)(?: out)? )?(?:(?:all|the|my|die|alle) )*POWER (?:out )?(?:equally|evenly|fairly|gleichmäßig|gleich|fair)(?: .+)?$",
            r"|^(?:balance|equali[sz]e|level|even)(?: out)? (?:(?:all|the|my) )*(?:processing|processor|computing|cpu) (?:power|performance|time|resources)(?: .+)?$",
            r"|^(?:give|let) (?:everything|them all|every program|all (?:(?:of )?(?:the|my) )?(?:programs|apps)) (?:have |get )?(?:the same|equal|an equal|a fair)(?: share(?: of)?)? (?:the )?(?:POWER|priority)(?: again)?$",
            r"|^gib (?:allem|allen(?: programmen)?) (?:wieder )?(?:gleich viel|die gleiche|dieselbe) (?:POWER|priorität)$",
        );
        re(&EVEN.replace("POWER", POWER))
    });
    static NORMAL_AGAIN: LazyLock<Regex> = LazyLock::new(|| re(r"^back to normal(?: (?:again|now))?$|^(?:wieder|zurück auf) normal$"));
    if ALL.is_match(s) || EQUALLY.is_match(s) || NORMAL_AGAIN.is_match(s) && !changed().is_empty() {
        return Some(json!({"share": "normal"}));
    }
    let (share, said) = ASKS.iter().find_map(|(share, asks)| Some((*share, asks.captures(s)?.iter().skip(1).flatten().next()?.as_str())))?;
    // ("Give the lamp more power", "prioritise my homework": no program.)
    let plainly = ["processing", "processor", "computing", "cpu", "rechen", "prozessor"].iter().any(|word| s.contains(word));
    let program = named(said, plainly)?;
    let first = plainly || s.contains("priorit") || s.contains("vorrang");
    // ("Give it more power", "boost it": it may be the lamp or the sound.)
    if !first && (share == "normal" && !changed().iter().any(|(name, _)| *name == program) || program == "this window" && !said.contains(' ')) {
        return None;
    }
    Some(json!({"program": program, "share": share}))
}

/// The program he means: one that is known here, or any where he speaks of the processor
/// (`plainly`).
fn named(said: &str, plainly: bool) -> Option<String> {
    if crate::focus::is_pronoun(said) {
        return Some("this window".into());
    }
    let name = ["my ", "the ", "mein ", "meinem ", "meinen ", "meiner ", "dem ", "den ", "der ", "das ", "die "].iter().find_map(|article| said.strip_prefix(article)).unwrap_or(said).trim();
    match name {
        "browser" | "web browser" | "internet browser" => Some("browser".into()),
        "game" | "games" | "spiel" => Some("game".into()),
        "me" | "you" | "yourself" | "jai" | "him" | "her" | "us" | "them" | "mir" | "dir" | "uns" | "pc" | "computer" | "laptop" | "rechner" | "everything" | "alles" => None,
        // (Minecraft runs as "java": the game that runs is known by its title.)
        _ if name.len() > 3 && crate::vram_guard::game_now().is_some_and(|(title, _)| crate::apps::normalize(&title).contains(name)) => Some("game".into()),
        _ => (crate::intents::known_app(name) || plainly && name.split(' ').count() <= 3).then(|| name.into()),
    }
}

pub async fn run(ctx: &ToolContext, args: &Value) -> Result<String, String> {
    if crate::platform::hands_off() || crate::live_self_tester::dry() {
        return Ok(say("Would change its share of the processor (not from a test).", "Done, Sir."));
    }
    // ("All of them": the same for each, whatever share the language model puts beside it.)
    let said = args["program"].as_str().map(str::trim).filter(|name| !name.is_empty());
    let named = said.filter(|name| !["all", "everything", "all programs", "every program", "equally"].contains(&name.to_lowercase().as_str()));
    let share = if said == named { args["share"].as_str().unwrap_or("more") } else { "normal" }.to_string();
    let programs = match named {
        // ("This window" goes back to what it was: the one that was in front then.)
        Some(name) => {
            let then = changed().iter().rev().find(|(other, _)| share == "normal" && other == name).map(|(_, pids)| pids.clone());
            vec![(name.to_string(), then.unwrap_or_default())]
        }
        None if share == "normal" => changed().clone(),
        None => return Err("Which program, Sir?".into()),
    };
    if programs.is_empty() {
        let any = tokio::task::spawn_blocking(level_all).await.unwrap_or(false);
        let line = if any { "They all have the same share again, Sir." } else { "They all have the same share already, Sir." };
        return Ok(say(line, line));
    }
    for (name, then) in &programs {
        let pids = match name.as_str() {
            "this window" if !then.is_empty() => then.clone(),
            "this window" => in_front().await,
            "game" => crate::apps::pids_of(|pid| crate::vram_guard::is_game_process(pid)).await,
            name => crate::apps::processes_of(name, false).await.into_iter().map(|(pid, ..)| pid).collect(),
        };
        let (to, given) = (pids.clone(), share.clone());
        if let Err(why) = tokio::task::spawn_blocking(move || give(&to, &given)).await.map_err(|e| e.to_string())? {
            // (One of all that has been closed since needs nothing back.)
            if named.is_none() {
                continue;
            }
            return Ok(say(&why, &why));
        }
        changed().retain(|(other, had)| other != name || name == "this window" && *had != pids);
        if share != "normal" {
            changed().push((name.clone(), pids));
        }
    }
    let whole = named.is_none();
    if whole {
        changed().clear();
    }
    let its = match programs[0].0.as_str() {
        "this window" => "That program".to_string(),
        name @ ("browser" | "game") => format!("Your {name}"),
        name => crate::apps::display_name(name),
    };
    let busy = ctx.monitor.latest().cpu_usage_pct;
    let line = match share.as_str() {
        _ if whole => "They all have the same share again, Sir.".to_string(),
        "normal" => format!("{its} has its normal share again, Sir."),
        "less" => format!("{its} takes what the others leave now, Sir."),
        // (More of what is not short makes nothing quicker, and he should know it.)
        _ if busy < 60. => format!("{its} comes first on the processor now, Sir. It isn't short of it, though: the processor is only {busy:.0} percent busy."),
        _ => format!("{its} comes first on the processor now, Sir."),
    };
    Ok(say(&line, &line))
}

const NOT_THERE: &str = "That program isn't running, Sir.";

#[cfg(not(windows))]
async fn in_front() -> Vec<u32> {
    tokio::task::spawn_blocking(|| crate::winctl::kde_front().map(|w| w.pid)).await.ok().flatten().into_iter().collect()
}

#[cfg(windows)]
async fn in_front() -> Vec<u32> {
    crate::win32::foreground_pid().into_iter().collect()
}

/// The unit of its own a program runs in ("app-firefox@1234.service"), out of what
/// `/proc/<pid>/cgroup` holds.
#[cfg(not(windows))]
fn unit(cgroup: &str) -> Option<String> {
    let (_, its) = cgroup.lines().find_map(|line| line.strip_prefix("0::"))?.split_once("/app.slice/")?;
    its.split('/').next().filter(|unit| !unit.is_empty()).map(str::to_string)
}

/// Takes back every share he gave before he was started anew: the system keeps them, he does not.
#[cfg(not(windows))]
fn level_all() -> bool {
    let place = std::fs::read_to_string("/proc/self/cgroup").unwrap_or_default();
    let Some((above, _)) = place.lines().find_map(|line| line.strip_prefix("0::")).and_then(|its| its.split_once("/app.slice/")) else { return false };
    let units = std::fs::read_dir(format!("/sys/fs/cgroup{above}/app.slice")).into_iter().flatten().flatten();
    let given = |unit: &std::fs::DirEntry| std::fs::read_to_string(unit.path().join("cpu.weight")).is_ok_and(|weight| [MORE, LESS].iter().any(|its| weight.trim() == its.to_string()));
    let units: Vec<String> = units.filter(given).map(|unit| unit.file_name().to_string_lossy().into_owned()).collect();
    !units.is_empty() && weigh(units, u64::MAX).is_ok()
}

#[cfg(windows)]
fn level_all() -> bool {
    false
}

/// A program's weight beside the others' 100 where it comes first, and where it takes what they leave.
#[cfg(not(windows))]
const MORE: u64 = 1000;
#[cfg(not(windows))]
const LESS: u64 = 20;

#[cfg(not(windows))]
fn give(pids: &[u32], share: &str) -> Result<(), String> {
    if pids.is_empty() {
        return Err(NOT_THERE.into());
    }
    let of = |pid: &str| unit(&std::fs::read_to_string(format!("/proc/{pid}/cgroup")).ok()?);
    let own = of("self");
    let units: std::collections::BTreeSet<String> = pids.iter().filter_map(|pid| of(&pid.to_string())).filter(|unit| Some(unit) != own.as_ref()).collect();
    if units.is_empty() {
        return Err("The system doesn't keep that program apart from the others, Sir, so I can't give it a share of its own.".into());
    }
    // (The largest number means "none of its own".)
    let weight = match share {
        "more" => MORE,
        "less" => LESS,
        _ => u64::MAX,
    };
    weigh(units, weight)
}

#[cfg(not(windows))]
fn weigh(units: impl IntoIterator<Item = String>, weight: u64) -> Result<(), String> {
    use zbus::zvariant::Value as Bus;
    for unit in units {
        crate::kde::call::<_, ()>("org.freedesktop.systemd1", "/org/freedesktop/systemd1", "org.freedesktop.systemd1.Manager", "SetUnitProperties", &(unit.as_str(), true, vec![("CPUWeight", Bus::from(weight))]))?;
        tracing::info!("[SHARE] {unit}: {weight}");
    }
    Ok(())
}

#[cfg(windows)]
fn give(pids: &[u32], share: &str) -> Result<(), String> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenProcess, SetPriorityClass, ABOVE_NORMAL_PRIORITY_CLASS, BELOW_NORMAL_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS, PROCESS_SET_INFORMATION};
    if pids.is_empty() {
        return Err(NOT_THERE.into());
    }
    let class = match share {
        "more" => ABOVE_NORMAL_PRIORITY_CLASS,
        "less" => BELOW_NORMAL_PRIORITY_CLASS,
        _ => NORMAL_PRIORITY_CLASS,
    };
    let given = pids.iter().filter(|pid| {
        // SAFETY: a handle only to this process, closed right after its priority is set.
        unsafe {
            OpenProcess(PROCESS_SET_INFORMATION, false, **pid).is_ok_and(|handle| {
                let set = SetPriorityClass(handle, class).is_ok();
                let _ = CloseHandle(handle);
                set
            })
        }
    });
    if given.count() == 0 {
        return Err("Windows doesn't let me change that program's share, Sir.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_gets_more_of_the_processor_by_word() {
        let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        let asks = |said: &str| command(&crate::intents::normalize_phrase(said));
        for (said, program, share) in [
            ("Add more processing power to my browser", "browser", "more"),
            ("Divert processing power to my browser", "browser", "more"),
            ("Put all the processing power to Firefox", "firefox", "more"),
            ("Give my browser more processing power", "browser", "more"),
            ("Give Firefox more power", "firefox", "more"),
            ("Prioritise Firefox", "firefox", "more"),
            ("Give my game priority", "game", "more"),
            ("Make Firefox the top priority", "firefox", "more"),
            ("give this window more CPU time", "this window", "more"),
            ("Allocate more CPU to Blender", "blender", "more"),
            ("Gib meinem Browser mehr Rechenleistung", "browser", "more"),
            ("Mehr Leistung für Firefox", "firefox", "more"),
            ("Give Firefox less power", "firefox", "less"),
            ("Lower the priority of Firefox", "firefox", "less"),
            ("Gib Firefox weniger Prozessorleistung", "firefox", "less"),
            ("Give Firefox its normal priority back", "firefox", "normal"),
            ("Take the processing power away from my browser again", "browser", "normal"),
            ("Stop prioritizing Firefox", "firefox", "normal"),
        ] {
            assert_eq!(asks(said), Some(json!({"program": program, "share": share})), "{said}");
        }
        assert_eq!(asks("You can have the processing power back"), Some(json!({"share": "normal"})));
        for said in ["Divert the processing power back", "Divert processing power equally", "They work processing power equally", "Share the CPU time evenly between all programs", "Balance the processing power",
            "Give all my programs the same priority", "Verteile die Rechenleistung gleichmäßig", "Put the processing power back to normal"] {
            assert_eq!(asks(said), Some(json!({"share": "normal"})), "{said}");
        }
        for said in ["Divert all power to the shields", "Move the CPU to the left", "Put the processor on the second monitor", "Send my resources to Max", "Put the power settings to the left", "Balance the power", "They work well"] {
            assert_eq!(asks(said), None, "{said}");
        }
        for said in ["Give me more power", "Give the lamp more power", "Prioritise my homework", "Boost the bass", "Give my PC more power", "Make school my priority", "Back to normal", "Give me more time", "Give Firefox more time", "Gib Firefox mehr Zeit", "Give it more power", "Boost it", "Set Firefox back to normal"] {
            assert_eq!(asks(said), None, "{said}");
        }
        changed().push(("firefox".into(), Vec::new()));
        assert_eq!((asks("Back to normal"), asks("Set Firefox back to normal")), (Some(json!({"share": "normal"})), Some(json!({"program": "firefox", "share": "normal"}))));
        changed().clear();
    }

    /// The tests that touch `CHANGED` one after the other.
    static ALONE: Mutex<()> = Mutex::new(());

    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "changes the share of a program it starts, by the real systemd: JAI_REAL_SHARE=1"]
    fn a_real_program_gets_its_share_and_gives_it_back() {
        assert!(std::env::var_os("JAI_REAL_SHARE").is_some(), "JAI_REAL_SHARE=1");
        let run = |program: &str, args: &[&str]| String::from_utf8_lossy(&std::process::Command::new(program).args(args).output().unwrap().stdout).trim().to_string();
        let name = format!("app-jaishare@{}.service", std::process::id());
        run("systemd-run", &["--user", "--collect", "--slice=app.slice", &format!("--unit={name}"), "sleep", "60"]);
        let pid: u32 = run("systemctl", &["--user", "show", "-p", "MainPID", "--value", &name]).parse().unwrap();
        let place = std::fs::read_to_string(format!("/proc/{pid}/cgroup")).unwrap().trim().trim_start_matches("0::").to_string();
        let weight = || std::fs::read_to_string(format!("/sys/fs/cgroup{place}/cpu.weight")).map(|weight| weight.trim().to_string()).unwrap_or_default();
        let mut seen = Vec::new();
        for share in ["more", "normal", "less"] {
            give(&[pid], share).unwrap();
            seen.push(weight());
        }
        let levelled = (level_all(), weight(), level_all());
        run("systemctl", &["--user", "stop", &name]);
        assert_eq!(seen, ["1000", "100", "20"]);
        assert_eq!(levelled, (true, "100".into(), false));
    }

    #[cfg(not(windows))]
    #[test]
    fn a_programs_unit_is_read_off_its_cgroup() {
        let of = |place: &str| unit(&format!("0::/user.slice/user-1000.slice/user@1000.service/{place}\n"));
        assert_eq!(of("app.slice/app-firefox@0123.service").as_deref(), Some("app-firefox@0123.service"));
        assert_eq!(of("app.slice/app-org.kde.konsole@01.service/tab(77).scope").as_deref(), Some("app-org.kde.konsole@01.service"));
        assert_eq!(of("session.slice/plasma-plasmashell.service"), None, "the desktop itself");
        assert_eq!(unit("0::/user.slice/user-1000.slice/session-2.scope\n"), None);
    }
}
