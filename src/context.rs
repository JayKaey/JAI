//! The live-system-context block that rides on Sir's message in every turn of the language
//! model: the time, the reply language, and of everything else only what his words touch
//! (his window and running apps, the music, JAI's own windows and widgets, reminders,
//! protocols) plus the memories relevant to them. The model answers on the processor, which
//! reads every token of this anew each turn: a line he did not ask about is time he waits.

use crate::tools::ToolContext;
use std::collections::BTreeSet;

#[derive(Default)]
pub struct Desktop {
    /// Title and process of the window Sir is working in (never JAI's own).
    pub foreground: Option<(String, String)>,
    /// Distinct processes with visible windows.
    pub apps: Vec<String>,
}

#[cfg(windows)]
pub async fn desktop() -> Desktop {
    crate::win32::call(|| {
        let foreground = crate::win32::user_window().map(|w| (w.title, w.process));
        let apps: BTreeSet<String> = crate::win32::app_windows()
            .into_iter()
            .map(|w| w.process)
            .filter(|p| !p.is_empty() && !matches!(p.as_str(), "jai" | "applicationframehost" | "textinputhost" | "explorer"))
            .collect();
        Desktop { foreground, apps: apps.into_iter().take(16).collect() }
    })
    .await
    .unwrap_or_default()
}

#[cfg(not(windows))]
pub async fn desktop() -> Desktop {
    tokio::task::spawn_blocking(|| {
        // KDE: Plasma's own window list (the window Sir works in: the active one of the others,
        // else the topmost).
        if crate::plasma::available() {
            let foreground = crate::winctl::kde_front().map(|w| (w.title.clone(), w.program()));
            let me = std::process::id();
            let apps: BTreeSet<String> = crate::plasma::windows().iter().filter(|w| w.pid != me && !w.is(crate::plasma::state::SKIP_TASKBAR)).map(|w| w.program().to_lowercase()).filter(|p| !p.is_empty()).collect();
            return Desktop { foreground, apps: apps.into_iter().take(16).collect() };
        }
        let run = |p: &str, a: &[&str]| {
            std::process::Command::new(p).args(a).output().ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).to_string())
        };
        if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
            let active = run("hyprctl", &["activewindow", "-j"]).and_then(|j| serde_json::from_str::<serde_json::Value>(&j).ok());
            let clients = run("hyprctl", &["clients", "-j"]).and_then(|j| serde_json::from_str::<serde_json::Value>(&j).ok());
            let apps: BTreeSet<String> = clients
                .as_ref()
                .and_then(|c| c.as_array())
                .map(|a| a.iter().filter_map(|c| c["class"].as_str().map(|s| s.to_lowercase())).collect())
                .unwrap_or_default();
            return Desktop {
                foreground: active.map(|a| (a["title"].as_str().unwrap_or("").to_string(), a["class"].as_str().unwrap_or("").to_string())),
                apps: apps.into_iter().take(16).collect(),
            };
        }
        let title = run("xdotool", &["getactivewindow", "getwindowname"]).map(|t| t.trim().to_string());
        let apps: BTreeSet<String> = run("wmctrl", &["-lx"])
            .map(|l| l.lines().filter_map(|line| line.split_whitespace().nth(2).map(|c| c.split('.').next().unwrap_or(c).to_lowercase())).collect())
            .unwrap_or_default();
        Desktop { foreground: title.map(|t| (t, String::new())), apps: apps.into_iter().take(16).collect() }
    })
    .await
    .unwrap_or_default()
}

/// The block for one turn (built once per turn; it is not stored in the history). `carry` =
/// a follow-up: the conversation focus and the working memory of earlier turns are included; a
/// new, self-contained request gets the live state only.
pub async fn build(tools: &ToolContext, request: &str, earlier: Option<String>, carry: bool) -> String {
    let now = chrono::Local::now();
    // Someone other than Sir: the time, who is asking and where they are — nothing of Sir's own
    // (his desktop, memories, calendar, where he is).
    if let Some(guest) = tools.caller.guest() {
        if guest == crate::discord_bridge::FRIEND {
            return format!(
                "LIVE SYSTEM CONTEXT (private notes for you; never read, quote or mention them):\n\
                 You are in Sir's Discord voice call and speak with one of his friends, not with Sir: never call them Sir. Answer in one or two short sentences.\n\
                 Never tell them anything about Sir: where he is, his schedule, messages, contacts, files or what he asked you.\n\
                 Time: {}\nReply language: {}\nEND OF LIVE SYSTEM CONTEXT",
                now.format("%A %-d %B %Y, %H:%M"),
                language_rule(request)
            );
        }
        let db = tools.config.read(|c| c.memory_db_path.clone());
        let closed: Vec<String> = crate::accounts::get(&db, guest)
            .map(|a| a.topics.iter().map(|t| crate::accounts::TOPICS.iter().find(|(id, _)| id == t).map_or(t.clone(), |(_, label)| label.to_string())).collect())
            .unwrap_or_default();
        let place = tools.stark.location.guest_fix(guest).map_or("not shared (their phone sends it while J.A.I. is open on it)".to_string(), |f| f.address.clone().unwrap_or_else(|| format!("{:.5}, {:.5}", f.lat, f.lon)));
        let mut out = String::from("LIVE SYSTEM CONTEXT (private notes for you; never read, quote or mention them):\n");
        out.push_str(&format!("You are speaking with {guest}, someone Sir lets use you: not Sir. Call them {guest}, never Sir.\n"));
        out.push_str("Never tell them anything about Sir: where he is, his schedule, messages, contacts, files, memories or what he asked you. What you may do for them is limited; a refused tool means Sir has not allowed it.\n");
        out.push_str(&format!("Time: {}\nReply language: {}\n{guest}'s location: {place}\n", now.format("%A %-d %B %Y, %H:%M"), language_rule(request)));
        if !closed.is_empty() {
            out.push_str(&format!("Sir does not allow you to talk with {guest} about: {}. Decline those kindly.\n", closed.join(", ")));
        }
        out.push_str("END OF LIVE SYSTEM CONTEXT");
        return out;
    }
    // What his words touch: a section stands in the notes only when they do.
    let words = crate::ear::words(request);
    let personal = about_sir(&words);
    let said: BTreeSet<String> = words.into_iter().collect();
    let about = |words: &[&str]| words.iter().any(|w| said.contains(*w));
    let desktop_asked = about(&["window", "windows", "fenster", "screen", "bildschirm", "monitor", "monitors", "desktop", "app", "apps", "program", "programs", "programm", "programme", "tab", "browser", "running", "open", "offen"]);
    let media_scene = crate::party_lyrics::is_on() || crate::music_lyrics::playing();
    let music_asked = about(&["music", "musik", "song", "songs", "lied", "track", "playing", "playlist", "album", "artist", "band", "singer", "listening", "läuft", "lyrics", "youtube", "video"])
        || media_scene && (carry || crate::situations::indirect(request));
    // The desktop and the media session: read ahead while Sir was still speaking
    // (`hyper_cortex::prefetch_context`), else side by side now (the media session answers in
    // milliseconds, but is never allowed to hold the turn up).
    let fusing = std::time::Instant::now();
    let (desk, playing, ahead) = match crate::hyper_cortex::take_prefetched() {
        Some(p) => (p.desktop, p.music, true),
        None => {
            let (desk, playing) = tokio::join!(
                async { if desktop_asked || carry { desktop().await } else { Desktop::default() } },
                async {
                    if !music_asked { return None; }
                    tokio::time::timeout(std::time::Duration::from_millis(300), crate::music::now_playing())
                        .await.ok().flatten().map(|np| np.describe())
                }
            );
            (desk, playing, false)
        }
    };
    // The few core facts about Sir (per turn here, so the cached system prompt never changes)
    // plus the ones relevant to this request: when his words are about himself. A question
    // about the world is answered better without them, and sooner.
    let mut memories = Vec::new();
    if personal {
        memories = tools.memory.core_for_prompt(tools.config.read(|c| c.core_memories_in_prompt));
        for m in tools.memory.recall(Some(request), None, 5).unwrap_or_default() {
            if !memories.iter().any(|k| k.key == m.key) {
                memories.push(m);
            }
        }
    }
    // The lines beside the time and the language (`notes`).
    // (How the reply is delivered is no note: a typed, muted or night-time question then got the
    // whole block, and the 2B model answered "wie viele Tage hat ein Schaltjahr" in German,
    // 2026-12-02. Text or speech, the answer is the same one sentence.)
    let mut out = String::new();
    // What he does himself: what "stop that" and "what are you doing" are about.
    let doing = crate::stop_activity::his_doings();
    if !doing.is_empty() {
        out.push_str(&format!("Running on your side now: {}.\n", doing.join(", ")));
    }
    if desktop_asked || carry {
        // The raw foreground is JAI's own HUD whenever Sir typed into it.
        match tools.focus.foreground().map(|w| (w.title, w.process)).or(desk.foreground) {
            Some((title, process)) if !title.is_empty() => out.push_str(&format!(
                "Sir's window (before this request): \"{}\"{}\n",
                title.chars().take(90).collect::<String>(),
                if process.is_empty() { String::new() } else { format!(" ({process})") }
            )),
            _ => out.push_str("Sir's window (before this request): desktop\n"),
        }
    }
    // What the window he works in shows, when his words point at it ("this hook", "this error").
    out.push_str(&crate::screen_sense::context(request, &said));
    if desktop_asked {
        if !desk.apps.is_empty() {
            out.push_str(&format!("Open apps: {}\n", desk.apps.join(", ")));
        }
        out.push_str(&crate::monitors::context_line(&crate::monitors::list()));
        out.push('\n');
        let (windows, widgets) = tools.widgets.describe();
        out.push_str(&format!("JAI windows: {windows}\nWidgets: {widgets}\n"));
    }
    if let Some(music) = playing.filter(|_| music_asked) {
        out.push_str(&format!("Music: {music}\n"));
    }
    if (music_asked || desktop_asked) && crate::party_lyrics::is_on() {
        out.push_str("Party Lyrics is on screen.\n");
    }
    if carry {
        out.push_str(&tools.focus.describe());
        out.push('\n');
    }
    // The HUD board: what is on screen, block by block (Sir's questions about it are answered from
    // these figures), with the blocks the question is about pulsing.
    if crate::hud_board::is_active() {
        crate::hud_board::focus_for_question(request);
    }
    out.push_str(&crate::hud_board::live_context());
    // Sir's Discord call while the bridge listens (what the others said, never Sir).
    out.push_str(&crate::discord_bridge::live_context());
    // JAI's own Discord account: the call he is in, unread messages; Away Mode; watches.
    out.push_str(&crate::discord_bot::live_context());
    out.push_str(&crate::away_mode::live_context());
    out.push_str(&crate::watch_and_tell::live_context());
    out.push_str(&crate::hud_feel::live_context());
    let reminders = if about(&["remind", "reminder", "reminders", "timer", "timers", "alarm", "erinnerung", "erinnerungen", "erinnere", "wecker"]) { tools.reminders.list() } else { Vec::new() };
    if !reminders.is_empty() {
        let list: Vec<String> = reminders
            .iter()
            .take(6)
            .map(|r| format!("#{} {} \"{}\"", r.id, crate::reminders::spoken_when(r.due(), now), r.text))
            .collect();
        out.push_str(&format!("Pending reminders: {}\n", list.join("; ")));
    }
    if let Some(ms) = tools.protocols.focus_remaining_ms() {
        out.push_str(&format!("Focus mode: active, {} min left\n", ms / 60_000 + 1));
    }
    if about(&["protocol", "protocols", "protokoll", "protokolle", "routine", "routines", "mode", "modus"]) {
        out.push_str(&format!("Protocols: {}\n", tools.protocols.list().iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(", ")));
    }
    // Working memory (people, artifacts, location), WhatsApp, simulations, macros, nodes.
    if carry {
        out.push_str(&tools.stark.live_context());
    }
    if let Some(summary) = earlier.filter(|s| !s.trim().is_empty()) {
        out.push_str(&format!("Earlier in this conversation: {summary}\n"));
    }
    // What the model knows of the world stops years back: said only where the words ask for
    // news or prices (in the persona, the line came back as a remark in every other answer).
    if about(&["news", "price", "prices", "cost", "costs", "stock", "stocks", "bitcoin", "crypto", "latest", "nachrichten", "neuigkeiten", "preis", "preise", "kurs", "aktie", "aktien"]) {
        out.push_str("What you know of news and prices is years old: say so rather than guess.\n");
    }
    if !memories.is_empty() {
        out.push_str("What you know about Sir:\n");
        for m in memories {
            out.push_str(&format!("- {}: {}\n", m.key, m.value));
        }
    }
    tracing::debug!("[CORTEX] Live context fused in {} ms ({})", fusing.elapsed().as_millis(), if ahead { "desktop and media read ahead" } else { "read now" });
    notes(&now.format("%A %-d %B %Y, %H:%M").to_string(), request, &out, crate::vram_guard::game_now())
}

/// Whether Sir's words are about himself ("what's my name", "I'm hungry", "what do you know
/// about me", "recommend a film"): what JAI knows of him then rides along. A bare "me" is only
/// whom something is for ("tell me a joke").
fn about_sir(words: &[String]) -> bool {
    const SIR: &[&str] = &[
        "i", "im", "ive", "id", "my", "mine", "myself", "we", "us", "our", "ich", "mein", "meine", "meinen", "meinem", "meiner", "wir", "uns", "unser", "unsere", "recommend", "suggest",
        "empfiehl", "empfehle",
    ];
    words.iter().any(|w| SIR.contains(&w.as_str()))
        || words.windows(2).any(|p| matches!(p[0].as_str(), "about" | "of" | "for" | "über" | "von" | "für") && matches!(p[1].as_str(), "me" | "mich" | "mir"))
}

/// The notes on Sir's message: with nothing beside the time to say, one short line (the model
/// reads every token of them anew each turn: a 150-token block cost a second before each answer);
/// else the block under plain headings (a bracketed block invites the model to write bracketed
/// notes of its own). German beside it: `brain` ends his message with the reply language.
fn notes(time: &str, request: &str, lines: &str, game: Option<(String, std::time::Duration)>) -> String {
    if lines.is_empty() && game.is_none() {
        if crate::brain::german_requested(request) {
            return format!("(It is {time}. Sir asked for German: answer in German.)");
        }
        // (A question about the world has no use for the time, and at 8:26 "Wer hat Faust
        // geschrieben?" was answered with the date; 124 of 150 right without it, 123 with it.)
        return if crate::intents::asks_of_the_world(request) { String::new() } else { format!("(It is {time}.)") };
    }
    let mut playing = String::new();
    if let Some((game, played)) = game {
        let minutes = played.as_secs() / 60;
        // A game by itself needn't cost a full block on every request.
        // Keep the explicit language rule for German and all private notes.
        if lines.is_empty() && !crate::brain::german_requested(request) && !crate::brain::looks_german(request) {
            return format!("(It is {time}. Sir is playing {game} (for {minutes} min). Assume this game for levels and items.)");
        }
        playing = format!("Sir is playing {game} (for {minutes} min); a question about a game, level or item means this one.\n");
    }
    format!("LIVE SYSTEM CONTEXT (private notes for you; never read, quote or mention them):\nTime: {time}\nReply language: {}\n{playing}{lines}END OF LIVE SYSTEM CONTEXT", language_rule(request))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_question_carries_one_short_line() {
        let time = "Wednesday 2 December 2026, 00:40";
        assert_eq!(notes(time, "what do you think of whales", "", None), "(It is Wednesday 2 December 2026, 00:40.)");
        assert!(notes(time, "What is the capital of Australia?", "", None).is_empty() && notes(time, "Wer hat Faust geschrieben?", "", None).is_empty());
        assert!(notes(time, "antworte auf Deutsch: wie spät ist es", "", None).ends_with("answer in German.)"));
        let block = notes(time, "what's my name", "What you know about Sir:\n- name: Max Mustermann\n", None);
        assert!(block.starts_with("LIVE SYSTEM CONTEXT") && block.contains("\nTime: Wednesday 2 December 2026, 00:40\nReply language: British English only\n"), "{block}");
        assert!(block.ends_with("- name: Max Mustermann\nEND OF LIVE SYSTEM CONTEXT"), "{block}");
        let about = |s: &str| about_sir(&crate::ear::words(s));
        for s in ["what's my name?", "I'm hungry, what should I eat", "what do you know about me", "recommend a film", "wie heiße ich", "was weißt du über mich"] {
            assert!(about(s), "{s}");
        }
        for s in ["what is the capital of Australia", "who wrote Faust", "tell me a joke", "erzähl mir einen Witz", "how far away is the moon"] {
            assert!(!about(s), "{s}");
        }
    }

    #[test]
    fn a_game_alone_keeps_the_title_without_a_full_block() {
        let now = "Wednesday 2 December 2026, 00:40";
        let game = || Some(("Example Game".into(), std::time::Duration::from_secs(2221)));
        let line = notes(now, "Where do I find this item?", "", game());
        assert_eq!(line.lines().count(), 1);
        assert!(line.contains("Example Game (for 37 min)") && line.contains("levels and items"));
        for (request, extra, language) in [
            ("Wie spät ist es?", "", "British English only"),
            ("Please answer in German", "", "German, because"),
            ("What am I doing?", "Focus mode active.\n", "British English only"),
        ] {
            let block = notes(now, request, extra, game());
            assert!(block.starts_with("LIVE SYSTEM CONTEXT") && block.contains(language) && block.contains(extra), "{block}");
            assert_eq!(block.matches("Example Game").count(), 1);
        }
    }
}

/// The language rule of this turn: British English, whatever language Sir used, unless he asked
/// for German himself.
pub fn language_rule(request: &str) -> &'static str {
    if crate::brain::german_requested(request) {
        "German, because Sir explicitly asked for it in this message"
    } else if crate::brain::looks_german(request) {
        "British English only. Sir spoke German or Denglisch: understand it, but answer in English"
    } else {
        "British English only"
    }
}
