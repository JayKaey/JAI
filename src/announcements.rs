//! What JAI says unprompted once a job of his own is done (the network radar's sweep, the
//! disk map's scan): any module queues a line here, and the app speaks it as an alert as soon
//! as he is free (`JAI::raise_alert`, which waits while he is talking or thinking). What Sir
//! wants to hear no more of ("don't notify me about that any more") is not said again.

use std::sync::Mutex;
use std::time::{Duration, Instant};

static QUEUE: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// What Sir wants to hear no more of ("don't notify me about that any more"), by its kind, in
/// J.A.I.'s kit store, each with the line he said it of.
pub const UNWANTED: &str = "unwanted_remark";
/// What he last brought up himself: its kind, the line, and when.
static LAST: Mutex<Option<(String, String, Instant)>> = Mutex::new(None);
/// So long it is what Sir calls "that".
const THAT: Duration = Duration::from_secs(300);

/// What a remark has in common with the next of its kind: its first three words without figures.
fn kind(line: &str) -> String {
    let words = line.split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|w| !w.is_empty() && !w.eq_ignore_ascii_case("sir") && !w.contains(char::is_numeric));
    words.take(3).collect::<Vec<_>>().join(" ").to_lowercase()
}

/// He is about to bring this up himself: whether Sir still wants to hear of its `kind`.
pub fn brings_up(kind: &str, line: &str) -> bool {
    if crate::kit::get(UNWANTED, kind).is_some() {
        tracing::info!("[SAY] Kept to himself, as Sir asked: '{kind}'");
        return false;
    }
    *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some((kind.into(), line.into(), Instant::now()));
    true
}

/// The same for a line whose kind only its words tell.
pub fn wanted(line: &str) -> bool {
    brings_up(&kind(line), line)
}

/// What comes now was asked for (a reminder, a timer) or is somebody's message: no remark of his.
pub fn asked_for() {
    *LAST.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// The kind and the line of what he brought up in the last minutes.
pub fn last() -> Option<(String, String)> {
    LAST.lock().unwrap_or_else(|e| e.into_inner()).clone().filter(|(_, _, at)| at.elapsed() < THAT).map(|(kind, line, _)| (kind, line))
}

/// Queues one line for JAI to say (blank lines are dropped, and what Sir wants to hear no more of).
pub fn say(line: impl Into<String>) {
    let line = line.into();
    if line.trim().is_empty() || !wanted(&line) {
        return;
    }
    QUEUE.lock().unwrap_or_else(|e| e.into_inner()).push(line);
}

/// Everything queued since the last call, oldest first.
pub fn take() -> Vec<String> {
    std::mem::take(&mut *QUEUE.lock().unwrap_or_else(|e| e.into_inner()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sir, 2026-12-28, when he had told him of a pending restart: "don't notify me about that
    /// anymore". He was asked whether a reminder should go.
    #[test]
    fn what_he_brought_up_himself_can_be_switched_off() {
        assert_eq!(kind("News for Minecraft, Sir: 1.21.5 is here."), "news for minecraft");
        assert_eq!(kind("2 things came in while you played."), kind("5 things came in while you played."));
        assert_eq!(kind("Sir, we're back online."), "we're back online");
        assert!(brings_up("a test remark", "The kettle boils, Sir.") && last().is_some());
        crate::kit::put(UNWANTED, "a test remark", &serde_json::json!("The kettle boils, Sir.")).unwrap();
        assert!(!brings_up("a test remark", "The kettle boils again, Sir."));
        assert!(crate::kit::remove(UNWANTED, "a test remark") && brings_up("a test remark", "The kettle boils, Sir."));
    }

    #[test]
    fn lines_come_out_once_and_in_order() {
        let _ = take();
        say("The sweep is done, Sir.");
        say("   ");
        say("Six devices are online.");
        assert_eq!(take(), vec!["The sweep is done, Sir.".to_string(), "Six devices are online.".to_string()]);
        assert!(take().is_empty());
    }
}
