//! "A bit to the left", "half as big", "wider", "keep it on top": what is said of a window beside its place on a side of
//! the screen. (`window_management` carries it out: `winctl`, `aside::reshape`.)

use crate::pattern::{re, Regex};
use crate::winctl::WindowAction;
use serde_json::{json, Value};
use std::sync::LazyLock;

/// What is asked of which window: `action` for `window_management`, and `target_window` unless it is the one in front.
pub(crate) fn asked(s: &str) -> Option<Value> {
    static WORDS: LazyLock<[(&str, Regex); 9]> = LazyLock::new(|| {
        const BIT: &str = r"(?:just )?(?:a (?:little bit|little|bit|tad|touch|few pixels)|slightly|ein (?:kleines )?(?:bisschen|wenig|stückchen|stück)|etwas|leicht)";
        const WAY: &str = r"(?P<way>left|right|up|down|higher|lower|links|rechts|oben|unten|hoch|höher|runter|tiefer)";
        const TOP: &str = r"(?:on top|in front|in the foreground|above (?:everything|the game|(?:all )?(?:the )?other windows))(?: of (?:everything|the game|it all|all windows|(?:all )?(?:the )?other windows|the others))?";
        const OBEN: &str = r"(?:im vordergrund|ganz oben|oben|vorne|über dem spiel)";
        [
            ("nudge", format!(r"^(?:move|push|shift|nudge|scoot|slide|pull|schiebe?|verschiebe?|rücke?|bewege?|zieh) (?P<t>.+?) {BIT} (?:further |more |weiter )?(?:over )?(?:to the |to |nach )?{WAY}$")),
            ("nudge", format!(r"^(?:move|push|shift|nudge|scoot|slide|pull) (?P<t>.+?) (?:over )?(?:to the )?{WAY} {BIT}$")),
            ("size", r"^(?:make|resize|mache?) (?P<t>.+?) (?:a bit |a little |much |etwas |viel )?(?:to )?(?P<how>half as (?:big|large)|half (?:the|its) size|twice as (?:big|large)|twice (?:the|its) size|double (?:the|its) size|wider|broader|narrower|slimmer|taller|flatter|less (?:wide|tall|high)|halb so groß|doppelt so groß|breiter|schmaler|schmäler|höher|flacher|niedriger)$".to_string()),
            ("top", format!(r"^(?:always )?(?:keep|leave|pin|hold) (?P<t>.+?) (?:always )?{TOP}(?: always| all the time| at all times)?$")),
            ("top", format!(r"^(?:make|let|have) (?P<t>.+?) (?:always )?(?:stay|remain) (?:always )?{TOP}$")),
            ("back", r"^(?:put|send|move|push) (?P<t>.+?) (?:(?:in|into|to) the (?:background|back)|behind(?: (?:everything|the (?:other windows|others|game)))?)$|^(?:lege?|stelle?|schieb|schick|setz) (?P<t2>.+?) (?:in den hintergrund|nach hinten)$".to_string()),
            ("free", format!(r"^(?:halte?|lass|lasse) (?P<t>.+?) nicht (?:mehr|länger) (?:immer )?{OBEN}$|^(?P<t2>.+?) (?:muss|braucht) nicht (?:mehr|länger) {OBEN} (?:bleiben|sein)$")),
            ("top", format!(r"^(?:halte?|lass|lasse|behalte?) (?P<t>.+?) (?:immer )?{OBEN}$")),
            ("free", format!(r"^(?:stop keeping|dont keep|do not keep|no longer keep) (?P<t>.+?) (?:always )?{TOP}(?: any ?more| any longer)?$|^unpin (?P<t2>.+)$|^(?P<t3>.+?) (?:does ?nt|does not|need ?nt|do ?nt) (?:have to |need to )?(?:stay|be) {TOP}(?: any ?more| any longer)?$")),
        ]
        .map(|(what, words)| (what, re(&words)))
    });
    let (what, c) = WORDS.iter().find_map(|(what, words)| Some((*what, words.captures(s)?)))?;
    let action = match what {
        "nudge" => match &c["way"] {
            "left" | "links" => "nudge_left",
            "right" | "rechts" => "nudge_right",
            "up" | "higher" | "oben" | "hoch" | "höher" => "nudge_up",
            _ => "nudge_down",
        },
        "size" => match &c["how"] {
            how if how.starts_with("half") || how.starts_with("halb") => "half",
            how if how.starts_with("twice") || how.starts_with("double") || how.starts_with("doppelt") => "double",
            "wider" | "broader" | "breiter" => "wider",
            "taller" | "höher" => "taller",
            "less tall" | "less high" | "flatter" | "flacher" | "niedriger" => "shorter",
            _ => "narrower",
        },
        "top" => "on_top",
        "back" => "minimize",
        _ => "not_on_top",
    };
    let named = ["t", "t2", "t3"].iter().find_map(|name| c.name(name))?.as_str();
    match window(named)? {
        name if name.is_empty() => Some(json!({ "action": action })),
        // (What an "it" is stands to reason with a way to go or a place on top, not with "make it shorter".)
        "it" => (what != "size").then(|| json!({ "action": action })),
        name => Some(json!({ "action": action, "target_window": name })),
    }
}

/// The program a window is called by; "" for the one in front. None: no window of his ("the text", "the volume").
fn window(said: &str) -> Option<&str> {
    let bare = ["the ", "my ", "this ", "that ", "das ", "den ", "dieses ", "mein ", "die "].iter().find_map(|word| said.strip_prefix(word)).unwrap_or(said);
    if matches!(bare, "window" | "fenster") {
        return Some("");
    }
    if matches!(bare, "it" | "es" | "this" | "that" | "ihn") {
        return Some("it");
    }
    let name = bare.trim_end_matches(" window").trim_end_matches(" fenster").trim_end_matches("-fenster");
    // (His own pieces have orders of their own.)
    if matches!(name, "a" | "an" | "one" | "some" | "console" | "hud" | "dashboard" | "board" | "orb" | "mixer" | "settings" | "history" | "yourself" | "you" | "jai" | "jay") {
        return None;
    }
    let kind = matches!(name, "browser" | "game" | "spiel" | "music" | "musik" | "video" | "youtube" | "terminal" | "editor" | "calculator" | "taschenrechner");
    (kind || name != bare || crate::apps::find_spec(name).is_some() || crate::appindex::is_known(name)).then_some(name)
}

/// `rect` (left, top, right, bottom) moved a little or given another size about its middle, and kept in `area`.
pub(crate) fn reshaped([l, t, r, b]: [i32; 4], area: [i32; 4], how: WindowAction) -> [i32; 4] {
    let (wide, high) = ((area[2] - area[0]) as f32, (area[3] - area[1]) as f32);
    let (mut w, mut h) = ((r - l) as f32, (b - t) as f32);
    let (mut x, mut y) = ((l + r) as f32 / 2.0, (t + b) as f32 / 2.0);
    match how {
        WindowAction::NudgeLeft => x -= wide * 0.08,
        WindowAction::NudgeRight => x += wide * 0.08,
        WindowAction::NudgeUp => y -= high * 0.1,
        WindowAction::NudgeDown => y += high * 0.1,
        // (Half as big is half the area.)
        WindowAction::Half => (w, h) = (w * 0.707, h * 0.707),
        WindowAction::Double => (w, h) = (w * 1.414, h * 1.414),
        WindowAction::Wider => w *= 1.25,
        WindowAction::Narrower => w *= 0.8,
        WindowAction::Taller => h *= 1.25,
        WindowAction::Shorter => h *= 0.8,
        _ => {}
    }
    let (w, h) = (w.max(320.0).min(wide), h.max(240.0).min(high));
    let left = (x - w / 2.0).clamp(area[0] as f32, area[2] as f32 - w);
    let top = (y - h / 2.0).clamp(area[1] as f32, area[3] as f32 - h);
    [left.round() as i32, top.round() as i32, (left + w).round() as i32, (top + h).round() as i32]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_is_nudged_resized_and_kept_on_top_by_word() {
        let read = |said: &str| asked(said).map(|args| (args["action"].as_str().unwrap().to_string(), args["target_window"].as_str().unwrap_or("").to_string()));
        for (said, action, window) in [
            ("move this window a bit to the left", "nudge_left", ""),
            ("move it a little to the right", "nudge_right", ""),
            ("nudge discord up a bit", "nudge_up", "discord"),
            ("push the browser slightly lower", "nudge_down", "browser"),
            ("schieb das fenster ein bisschen nach links", "nudge_left", ""),
            ("schieb discord etwas weiter nach oben", "nudge_up", "discord"),
            ("make this window half as big", "half", ""),
            ("make discord twice as big", "double", "discord"),
            ("make the window a bit wider", "wider", ""),
            ("make the browser narrower", "narrower", "browser"),
            ("mach das fenster halb so groß", "half", ""),
            ("mach discord breiter", "wider", "discord"),
            ("put discord in the background", "minimize", "discord"),
            ("send this window behind the others", "minimize", ""),
            ("keep discord on top", "on_top", "discord"),
            ("always keep the browser on top of the game", "on_top", "browser"),
            ("keep youtube in front of the game", "on_top", "youtube"),
            ("make discord always stay on top", "on_top", "discord"),
            ("keep this window on top", "on_top", ""),
            ("lass discord immer im vordergrund", "on_top", "discord"),
            ("stop keeping discord on top", "not_on_top", "discord"),
            ("unpin the browser", "not_on_top", "browser"),
            ("halte discord nicht mehr im vordergrund", "not_on_top", "discord"),
        ] {
            assert_eq!(read(said), Some((action.into(), window.into())), "{said}");
        }
        for said in ["make it shorter", "make the text wider", "move it to the left", "move the meeting a bit later", "turn it down a bit", "keep an eye on top scorers", "keep going", "make the story twice as big", "put discord on top", "make your voice higher", "unpin the note", "keep the volume low", "put some music in the background", "put a picture of mars in the background"] {
            assert_eq!(asked(said), None, "{said}");
        }
    }

    #[test]
    fn a_reshaped_window_stays_on_its_monitor() {
        let area = [2560, 0, 5120, 1400];
        let window = [3000, 200, 4000, 900];
        assert_eq!(reshaped(window, area, WindowAction::NudgeLeft), [2795, 200, 3795, 900]);
        assert_eq!(reshaped([2570, 200, 3570, 900], area, WindowAction::NudgeLeft), [2560, 200, 3560, 900]);
        assert_eq!(reshaped(window, area, WindowAction::Half), [3147, 303, 3854, 797]);
        assert_eq!(reshaped(area, area, WindowAction::Double), area);
        assert_eq!(reshaped(window, area, WindowAction::Wider), [2875, 200, 4125, 900]);
        for how in [WindowAction::NudgeRight, WindowAction::NudgeUp, WindowAction::NudgeDown, WindowAction::Double, WindowAction::Narrower, WindowAction::Taller, WindowAction::Shorter] {
            let [l, t, r, b] = reshaped(window, area, how);
            assert!(l >= area[0] && t >= area[1] && r <= area[2] && b <= area[3] && r - l >= 320 && b - t >= 240, "{how:?}");
        }
    }
}
