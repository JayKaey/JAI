//! How the running game runs (tool `game_frames`, 2026-12-23): "how are my frames?", "why is my
//! game lagging?", "how did my game run?".
//!
//! The X server says when each picture of a window was shown (`x11::pictures`): nothing is put
//! into the game and nothing drawn over it. He listens two seconds for a question, and three
//! seconds a minute while a game is in front: "how did my game run?" is told from those looks,
//! and the last ten sessions of each game are kept (kit store `game_frames`) to say what is usual.
//! Windows tells a game's frames to administrators only: there he says what holds the game back,
//! without the number, and not how it ran.

use crate::diagnostics::ProcessUsage;
use crate::kit::say;
use crate::telemetry::SystemTelemetry;
use crate::tools::ToolContext;
use regex::Regex;
use serde_json::{json, Value};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

pub const TOOL: &str = "game_frames";
/// The sessions kept of each game.
const KEPT: usize = 10;
/// The share of the processor (%) another program must take to be named.
const HEAVY: f32 = 20.0;

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("frames regex")
}

static NOW: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"^(?:(?:(?:how(?:'?s| is| are)|check|show me|tell me)\s+(?:my |the )?|what(?:'?s| is| are)\s+(?:my|the) )(?:game'?s? )?(?:frames?|fps|frame ?rates?|frames per second)(?: (?:doing|looking|like))?",
        r"|how many (?:frames|fps)(?: (?:per|a) second)? (?:do i (?:have|get)|have i got|am i getting|does (?:my|the|this) game (?:have|get|run at))",
        r"|how(?:'?s| is| well is| does| well does) (?:my|the|this) game (?:running|run)",
        r"|(?:my )?(?:fps|frame ?rate)",
        r"|wie viele? (?:frames|fps|bilder)(?: (?:pro|in der) sekunde)? (?:habe? ich|bekomme ich|hat (?:mein|das) spiel)",
        r"|wie (?:sind meine (?:frames|fps)|läuft (?:mein|das) spiel|ist meine (?:framerate|bildrate)))(?: (?:right )?now| gerade)?$",
    ))
});
static WHY: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"^(?:why (?:is|does|are|do|am) (?:my |the |this )?(?:game|fps|frames|frame ?rate|i)(?: keep| have)?(?: is| are)?(?: so| running so| running| this| that)? ?(?:lagging|laggy|lag|stuttering|stuttery|stutter|choppy|slow|slowly|badly|bad|poorly|low|dropping|drop|few frames|low frames|low fps)(?: frames| so much| so badly)?",
        r"|what(?:'?s| is) (?:(?:holding|slowing) (?:my|the|this) game (?:back|down)|(?:holding back|slowing down) (?:my|the|this) game)",
        r"|my game (?:lags|is lagging|stutters|is stuttering)",
        r"|(?:warum|wieso|weshalb) (?:laggt|ruckelt|hängt|stottert) (?:mein |das )?(?:spiel|es)(?: so)?",
        r"|(?:warum|wieso|weshalb) habe? ich so wenig (?:frames|fps)",
        r"|was bremst (?:mein|das) spiel)(?: (?:right )?now| gerade| today| heute)?$",
    ))
});
static RAN: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:how (?:did|has) (?:my|the|that|this) (?:last )?game (?:run|been running)|how (?:were|have) my (?:frames|fps)(?: been)?|wie (?:lief|ist) (?:mein|das) (?:letzte )?spiel(?: gelaufen)?|wie waren meine (?:frames|fps))(?: today| heute| so far)?$")
});

/// An order for this in Sir's words (`s`: the fast path's normalised phrase).
pub fn command(s: &str) -> Option<Value> {
    let s = s.trim().trim_end_matches(['?', '.', '!']);
    let ask = [(&NOW, "now"), (&WHY, "why"), (&RAN, "ran")].into_iter().find(|(words, _)| words.is_match(s))?.1;
    // ("Why am I lagging" is the game's where one runs, the line's otherwise.)
    if s.starts_with("why am i") && crate::vram_guard::game_now().is_none() {
        return None;
    }
    Some(json!({ "ask": ask }))
}

/// What the pictures of a few seconds say: how many a second, and how many in the slowest
/// hundredth of them.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Frames {
    fps: f32,
    low: f32,
}

/// `shown`: when each picture was shown, in µs. None for a handful (a menu that stands still).
#[cfg_attr(windows, allow(dead_code))]
fn frames(shown: &[u64]) -> Option<Frames> {
    let mut gaps: Vec<u64> = shown.windows(2).map(|p| p[1].saturating_sub(p[0])).collect();
    if gaps.len() < 20 {
        return None;
    }
    let rate = |gaps: &[u64]| gaps.len() as f32 * 1e6 / gaps.iter().sum::<u64>().max(1) as f32;
    let fps = rate(&gaps);
    gaps.sort_unstable_by(|a, b| b.cmp(a));
    Some(Frames { fps, low: rate(&gaps[..gaps.len().div_ceil(100)]) })
}

/// Listens to the game's window for `length`.
fn look(length: Duration) -> Option<Frames> {
    #[cfg(unix)]
    {
        let front = crate::hud_feel::game_in_front().then(crate::plasma::active).flatten().map(|w| w.title).filter(|t| !t.is_empty());
        frames(&crate::x11::pictures(|pid, title| front.as_deref() == Some(title) || crate::vram_guard::is_game_process(pid), length)?)
    }
    #[cfg(windows)]
    {
        let _ = length;
        None
    }
}

/// What holds the game back, and what Sir can do about it (None: nothing that can be seen).
/// `others`, `on_card`: the other programs' use of the PC and of the card's memory, where they
/// were looked up.
fn limit(t: &SystemTelemetry, seen: Option<Frames>, others: &[ProcessUsage], on_card: &[(String, u64)]) -> Option<(String, String)> {
    let gb = |mb: f64| format!("{:.1} gigabytes", mb / 1024.0);
    let card = t.gpu.clone().unwrap_or_default();
    let busy = card.utilization_pct.unwrap_or(0.0);
    if let (Some(used), Some(total)) = (card.vram_used_mb, card.vram_total_mb.filter(|t| *t > 0)) {
        if used as f32 / total as f32 * 100.0 >= crate::guardian::VRAM_LIMIT_PCT {
            let help = match on_card.first().filter(|(_, mb)| *mb >= 500) {
                Some((name, mb)) => format!("{} holds {} of it; close it and the game has room.", crate::apps::display_name(name), gb(*mb as f64)),
                None => "Its textures one step lower give it room.".into(),
            };
            return Some(("The graphics card's memory is full.".into(), help));
        }
    }
    if let Some(hot) = card.temperature_c.filter(|c| *c > crate::guardian::GPU_TEMP_LIMIT) {
        return Some((format!("The graphics card slows itself down: it's at {hot:.0} degrees."), "It needs air: dust and a closed case are the usual reasons.".into()));
    }
    let (own, others): (Vec<&ProcessUsage>, Vec<&ProcessUsage>) = others.iter().partition(|p| crate::guardian::untouchable(&p.name));
    if t.ram_usage_pct >= crate::guardian::RAM_LIMIT_PCT {
        let most = others.iter().max_by(|a, b| a.memory_mb.total_cmp(&b.memory_mb));
        return Some(("The PC's memory is nearly full.".into(), most.map(|p| format!("{} holds the most beside it, {}.", crate::apps::display_name(&p.name), gb(p.memory_mb))).unwrap_or_default()));
    }
    if let Some(p) = others.iter().max_by(|a, b| a.cpu_pct.total_cmp(&b.cpu_pct)).filter(|p| p.cpu_pct >= HEAVY) {
        return Some((format!("{} takes {:.0} percent of the processor beside it.", crate::apps::display_name(&p.name), p.cpu_pct), "Close it, and the game gets that back.".into()));
    }
    let mine: f32 = own.iter().filter(|p| p.name == "jai" || crate::guardian::is_engine(&p.name)).map(|p| p.cpu_pct).sum();
    if mine >= HEAVY {
        return Some((format!("I take {mine:.0} percent of the processor myself."), "Close me while you play, if it bothers you.".into()));
    }
    if busy >= 94.0 {
        return Some((format!("The graphics card is the limit, at {busy:.0} percent."), "Lower shadows or a lower resolution help, and so do DLSS and FSR.".into()));
    }
    // (Held evenly at a rate, with the card and the processor at ease.)
    let core = t.cpu_per_core.iter().copied().fold(0.0, f32::max);
    if let Some(f) = seen.filter(|f| f.low >= f.fps * 0.8 && core < 92.0) {
        if let Some(cap) = [30.0f32, 60.0, 72.0, 75.0, 90.0, 100.0, 120.0, 144.0, 165.0, 180.0, 240.0].into_iter().find(|cap| (f.fps / cap - 1.0).abs() < 0.015) {
            return Some((format!("It's held at {cap:.0} by V-Sync or a limit of its own."), "Both are in the game's video settings.".into()));
        }
    }
    (core >= 92.0 || t.cpu_usage_pct >= 85.0).then(|| ("The processor is the limit.".into(), "A shorter view distance and fewer things on the screen help; a lower resolution doesn't.".into()))
}

/// One look of a session: when, what was seen, what held the game back.
type Look = (i64, Frames, String);
/// The looks at the game that runs.
static LOOKS: Mutex<Vec<Look>> = Mutex::new(Vec::new());

fn looks() -> std::sync::MutexGuard<'static, Vec<Look>> {
    LOOKS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Three seconds of every minute a game is in front.
pub fn start(telemetry: crate::telemetry::SystemMonitor) {
    if cfg!(windows) || crate::platform::hands_off() {
        return;
    }
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(60)).await;
            if crate::vram_guard::game_now().is_none() {
                continue;
            }
            let seen = tokio::task::spawn_blocking(|| crate::hud_feel::game_in_front().then(|| look(Duration::from_secs(3))).flatten()).await.ok().flatten();
            if let Some(f) = seen {
                let why = limit(&telemetry.latest(), Some(f), &[], &[]).map(|(what, _)| what).unwrap_or_default();
                looks().push((chrono::Local::now().timestamp(), f, why));
            }
        }
    });
}

/// A session of a game in a few figures.
fn summed(looks: &[Look]) -> Option<Value> {
    let (at, worst, why) = looks.iter().min_by(|a, b| a.1.fps.total_cmp(&b.1.fps))?;
    let mean = |of: fn(&Frames) -> f32| (looks.iter().map(|(_, f, _)| of(f)).sum::<f32>() / looks.len() as f32).round();
    Some(json!({ "at": looks[0].0, "looks": looks.len(), "fps": mean(|f| f.fps), "low": mean(|f| f.low), "worst_at": at, "worst": worst.fps.round(), "why": why }))
}

/// The game was closed: its session is kept.
pub fn over(game: &str) {
    let seen = std::mem::take(&mut *looks());
    let Some(session) = summed(&seen).filter(|_| seen.len() >= 3) else { return };
    tracing::info!("[FRAMES] {game}: {session}");
    let mut before: Vec<Value> = crate::kit::get(TOOL, game).and_then(|v| v.as_array().cloned()).unwrap_or_default();
    before.push(session);
    before.drain(..before.len().saturating_sub(KEPT));
    let _ = crate::kit::put(TOOL, game, &json!(before));
}

/// "Minecraft ran at 143 frames a second, Sir, and at 61 at its worst, at 18:32. …": the last of
/// `sessions`, and how far it was from what is usual.
fn told(game: &str, sessions: &[Value], running: bool) -> Option<String> {
    let (last, before) = sessions.split_last()?;
    let of = |v: &Value, key: &str| v[key].as_f64().unwrap_or(0.0);
    let at = chrono::DateTime::from_timestamp(last["worst_at"].as_i64()?, 0)?.with_timezone(&chrono::Local).format("%H:%M");
    let (fps, worst) = (of(last, "fps"), of(last, "worst"));
    let mut said = format!("{game} {} at {fps:.0} frames a second, Sir, {:.0} in the slowest moments.", if running { "has run" } else { "ran" }, of(last, "low"));
    if worst < fps * 0.8 {
        said += &format!(" Its worst minute was at {at}, at {worst:.0}.");
        if let Some(why) = last["why"].as_str().filter(|why| !why.is_empty()) {
            said += &format!(" {why}");
        }
    }
    let usual = before.iter().map(|v| of(v, "fps")).sum::<f64>() / before.len().max(1) as f64;
    if usual > 0.0 && (fps / usual - 1.0).abs() >= 0.1 {
        said += &format!(" That's {:.0} {} than usual.", (fps - usual).abs(), if fps > usual { "more" } else { "fewer" });
    }
    Some(said)
}

pub async fn run(ctx: &ToolContext, args: &Value) -> Result<String, String> {
    let ask = args["ask"].as_str().unwrap_or("now");
    let running = crate::vram_guard::game_now().map(|(name, _)| name);
    if ask == "ran" || running.is_none() {
        let line = match (&running, summed(&looks())) {
            (Some(name), Some(now)) => {
                let mut all = crate::kit::get(TOOL, name).and_then(|v| v.as_array().cloned()).unwrap_or_default();
                all.push(now);
                told(name, &all, true)
            }
            (Some(_), None) => None,
            // (The game that was played last, of all he has seen.)
            (None, _) => {
                let kept = crate::kit::list(TOOL).into_iter().filter_map(|(name, v, _)| Some((name, v.as_array()?.clone())));
                kept.max_by_key(|(_, s)| s.last().and_then(|l| l["at"].as_i64())).and_then(|(name, all)| told(&name, &all, false))
            }
        };
        return match (line, ask) {
            (Some(line), "ran") => Ok(say(&line, &line)),
            (Some(line), _) => Ok(say(format!("No game is running. {line}"), format!("No game is running now. {line}"))),
            (None, "ran") if cfg!(windows) => Err("Windows doesn't tell me a game's frames, Sir. Ask me why your game lags, and I look for what holds it back.".into()),
            (None, "ran") if running.is_some() => Err("I haven't watched this game for long enough yet, Sir. Ask me again in a minute.".into()),
            (None, "ran") => Err("I haven't seen a game run yet, Sir.".into()),
            (None, _) => Err("No game is running now, Sir.".into()),
        };
    }
    let game = running.unwrap_or_default();
    let why = ask == "why";
    let (seen, others, on_card) = tokio::task::spawn_blocking(move || {
        std::thread::scope(|s| {
            let others = s.spawn(move || if why { crate::diagnostics::processes_beside(crate::vram_guard::is_game_process) } else { Vec::new() });
            let seen = look(Duration::from_secs(2));
            let mut on_card = if why { crate::kit_games::vram_by_program(crate::vram_guard::is_game_process) } else { Vec::new() };
            on_card.retain(|(name, _)| !crate::guardian::untouchable(name));
            (seen, others.join().unwrap_or_default(), on_card)
        })
    })
    .await
    .map_err(|e| e.to_string())?;
    let held = limit(&ctx.monitor.latest(), seen, &others, &on_card);
    let rate = match seen {
        Some(f) => format!("{game} runs at {:.0} frames a second, Sir, {:.0} in the slowest moments.", f.fps, f.low),
        None => format!("I can't count {game}'s frames, Sir."),
    };
    let line = match held {
        Some((what, help)) if why => format!("{rate} {what} {help}"),
        Some((what, _)) => format!("{rate} {what}"),
        None if why => format!("{rate} Nothing on this PC holds it back. If the others move in jumps, it's the connection: ask me why your internet is lagging."),
        // (The other programs were not looked at for this one: nothing is said of them.)
        None => rate,
    };
    Ok(say(&line, &line))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telemetry::GpuInfo;

    #[test]
    fn pictures_become_frames_a_second_and_their_slowest_hundredth() {
        let at = |gaps: &[u64]| gaps.iter().scan(0u64, |t, g| { *t += g; Some(*t) }).collect::<Vec<u64>>();
        let even = frames(&at(&[16_667; 121])).unwrap();
        assert!((even.fps - 60.0).abs() < 0.1 && (even.low - 60.0).abs() < 0.1, "{even:?}");
        // (One picture in a hundred and twenty comes 100 ms late.)
        let mut gaps = [16_667; 121];
        gaps[50] = 100_000;
        let hitch = frames(&at(&gaps)).unwrap();
        assert!(hitch.fps > 55.0 && hitch.low < 20.0, "{hitch:?}");
        assert_eq!(frames(&at(&[16_667; 10])), None, "a menu that stands still");
        assert_eq!(frames(&[]), None);
    }

    fn pc(card: f32, vram: u64, temp: f32, cores: [f32; 4], ram: f32) -> SystemTelemetry {
        SystemTelemetry {
            gpu: Some(GpuInfo { utilization_pct: Some(card), vram_used_mb: Some(vram), vram_total_mb: Some(8192), temperature_c: Some(temp), ..Default::default() }),
            cpu_usage_pct: cores.iter().sum::<f32>() / 4.0,
            cpu_per_core: cores.to_vec(),
            ram_usage_pct: ram,
            ..Default::default()
        }
    }

    #[test]
    fn what_holds_a_game_back_is_named_with_what_helps() {
        let calm = [30.0, 20.0, 25.0, 10.0];
        let other = |name: &str, cpu_pct: f32| ProcessUsage { name: name.into(), cpu_pct, memory_mb: 3072.0, count: 1 };
        let at = |fps: f32, low: f32| Some(Frames { fps, low });
        let says = |t: SystemTelemetry, seen, others: &[ProcessUsage], card: &[(String, u64)]| limit(&t, seen, others, card).map(|(what, help)| format!("{what} {help}")).unwrap_or_default();
        for (heard, needle) in [
            (says(pc(99.0, 8000, 70.0, calm, 50.0), at(80.0, 50.0), &[], &[("firefox".into(), 1229)]), "memory is full. Firefox holds 1.2 gigabytes"),
            (says(pc(99.0, 8000, 70.0, calm, 50.0), at(80.0, 50.0), &[], &[]), "textures"),
            (says(pc(99.0, 5000, 88.0, calm, 50.0), at(80.0, 50.0), &[], &[]), "it's at 88 degrees"),
            (says(pc(70.0, 5000, 70.0, calm, 95.0), at(80.0, 50.0), &[other("chrome", 2.0)], &[]), "memory is nearly full. Google Chrome holds the most"),
            (says(pc(99.0, 5000, 70.0, calm, 50.0), at(80.0, 50.0), &[other("blender", 35.0), other("kwin_wayland", 40.0)], &[]), "Blender takes 35 percent"),
            (says(pc(60.0, 5000, 70.0, calm, 50.0), at(80.0, 50.0), &[other("jai", 15.0), other("llama-server", 10.0)], &[]), "I take 25 percent"),
            (says(pc(99.0, 5000, 70.0, calm, 50.0), at(80.0, 50.0), &[], &[]), "graphics card is the limit, at 99 percent"),
            (says(pc(40.0, 5000, 60.0, calm, 50.0), at(60.1, 58.0), &[], &[]), "held at 60"),
            (says(pc(40.0, 5000, 60.0, [99.0, 20.0, 20.0, 20.0], 50.0), at(60.1, 40.0), &[], &[]), "The processor is the limit"),
        ] {
            assert!(heard.contains(needle), "{needle}: {heard}");
        }
        assert_eq!(limit(&pc(40.0, 5000, 60.0, calm, 50.0), at(83.0, 50.0), &[], &[]), None);
    }

    #[test]
    fn a_session_is_told_beside_the_ones_before_it() {
        let look = |at, fps, low, why: &str| (at, Frames { fps, low }, why.to_string());
        let now = summed(&[look(1_000, 150.0, 110.0, "a"), look(1_060, 60.0, 30.0, "The processor is the limit."), look(1_120, 150.0, 100.0, "b")]).unwrap();
        assert_eq!((now["fps"].as_f64(), now["low"].as_f64(), now["worst"].as_f64(), now["worst_at"].as_i64()), (Some(120.0), Some(80.0), Some(60.0), Some(1_060)));
        let alone = told("Minecraft", std::slice::from_ref(&now), false).unwrap();
        assert!(alone.starts_with("Minecraft ran at 120 frames a second, Sir, 80 in the slowest moments. Its worst minute was at ") && alone.ends_with("at 60. The processor is the limit."), "{alone}");
        let before = json!({ "at": 1, "fps": 150.0 });
        let usual = told("Minecraft", &[before.clone(), before, now], true).unwrap();
        assert!(usual.starts_with("Minecraft has run at 120") && usual.ends_with("That's 30 fewer than usual."), "{usual}");
        let unexplained = summed(&[look(1_000, 150.0, 110.0, ""), look(1_060, 60.0, 30.0, "")]).unwrap();
        assert!(told("Minecraft", &[unexplained], false).unwrap().ends_with("at 60."));
        let even = summed(&[look(5, 60.0, 58.0, "a"), look(65, 60.0, 58.0, "a")]).unwrap();
        assert_eq!(told("Doom", &[even], false).unwrap(), "Doom ran at 60 frames a second, Sir, 58 in the slowest moments.");
        assert_eq!((summed(&[]), told("Doom", &[], false)), (None, None));
    }

    #[test]
    fn his_questions_about_the_frames_are_heard() {
        let _one = crate::kit::test_lock();
        for (said, ask) in [
            ("How are my frames?", "now"), ("What's my FPS?", "now"), ("What's my FPS right now?", "now"), ("How many frames do I have?", "now"), ("how is my game running", "now"), ("Wie viele FPS habe ich gerade?", "now"), ("Wie läuft mein Spiel?", "now"),
            ("Why is my game lagging?", "why"), ("Why is my game so laggy?", "why"), ("Why does my game stutter?", "why"), ("why are my frames so low", "why"), ("Why do I have so few frames?", "why"), ("What's holding my game back?", "why"), ("What is slowing down my game?", "why"), ("Warum ruckelt mein Spiel?", "why"), ("Warum laggt es?", "why"), ("Warum habe ich so wenig FPS?", "why"),
            ("How did my game run?", "ran"), ("How were my frames?", "ran"), ("Wie lief mein Spiel?", "ran"),
        ] {
            assert_eq!(crate::phrasings::route(&crate::wake::canon(&format!("JAI, {said}"))), Some((TOOL.into(), json!({ "ask": ask }))), "{said}");
        }
        for said in ["Why is my internet lagging?", "How are my grades?", "how is my download", "start my game", "how many frames does this video have", "why am I so slow", "how did the game end", "what are frames"] {
            assert_ne!(crate::phrasings::route(&crate::wake::canon(&format!("JAI, {said}"))).map(|(tool, _)| tool).as_deref(), Some(TOOL), "{said}");
        }
    }
}
