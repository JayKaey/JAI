//! Orders about the windows and monitors together, each carried out by a tool there is: "swap my
//! monitors", "swap Discord and the browser", "put the browser and Discord side by side", "back to
//! the game", "which programs are open?", "restart it".

use crate::pattern::{re, Regex};
use serde_json::{json, Value};
use std::sync::LazyLock;

/// "Everything", "all my windows": every window of Sir's programs.
pub fn means_everything(name: &str) -> bool {
    static ALL: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:everything|(?:all|every)(?: of)?(?: the| my)?(?: open)?(?: windows?| programs?| apps?| of them| of it)?|(?:my |the )?(?:open )?windows|alles|alle(?: meine| die)?(?: offenen)?(?: fenster| programme)?)$")
    });
    ALL.is_match(name.trim().to_lowercase().as_str())
}

/// A program Sir can name: one he has, "the browser", or the game that runs.
fn program(name: &str) -> Option<String> {
    let name = ["the ", "my ", "das ", "den ", "dem ", "der ", "die ", "meinen ", "meinem ", "mein "].iter().fold(name.trim(), |name, article| name.strip_prefix(article).unwrap_or(name));
    (crate::intents::known_app(name) || crate::winctl::the_game(name)).then(|| name.to_string())
}

const SWAP: &str = r"(?:swap|exchange|switch around|switch|trade|tausche?|vertausche?)";
/// What may stand behind the things that change places.
const PLACES: &str = r"(?: around| over| places?| positions?| with each other| (?:die )?plätze| (?:die )?positionen| miteinander| um)?";

/// The two monitors in "the left and the right monitor", "monitors 1 and 3", "monitor one with monitor two".
fn two_monitors(said: &str) -> Option<(Value, Value)> {
    static WORD: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:monitors?|screens?|displays?|monitore?s?|bildschirme?)\b"));
    static BOTH: LazyLock<Regex> = LazyLock::new(|| re(r"^(.+?) (?:and|with|for|und|mit|gegen) (.+)$"));
    static ONE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:the|my|den|dem|die|meinen|monitors?|screens?|displays?|bildschirme?) )*([a-zäöü]+|\d)(?: one)?(?: (?:monitors?|screens?|displays?|bildschirme?))?$"));
    let c = BOTH.captures(said).filter(|_| WORD.is_match(said))?;
    let one = |said: &str| crate::intents::monitor_value(&match &ONE.captures(said)?[1] {
        n if n.parse::<u8>().is_ok() || matches!(n, "one" | "two" | "three" | "four" | "eins" | "zwei" | "drei" | "vier") => format!("monitor {n}"),
        side => format!("{side} monitor"),
    });
    Some((one(&c[1])?, one(&c[2])?))
}

/// "Minimise everything except Discord", "hide all other windows".
fn all_but(s: &str) -> Option<(&'static str, Value)> {
    const AWAY: &str = r"^(?:minimi[sz]e|hide|put away|clear away|minimiere|versteck|verstecke) ";
    static BUT: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(r"{AWAY}(.+?) (?:except|but|apart from|other than|besides|außer|bis auf)(?: for)? (.+)$|{AWAY}(?:everything else|all (?:the |my )?other (?:windows|programs|apps)|(?:the|my) other windows|all else|alles andere|alle anderen fenster|die anderen fenster)$"))
    });
    let c = BUT.captures(s)?;
    let kept = match c.get(1) {
        None => "it".to_string(),
        // ("… except Discord and Spotify": both.)
        Some(all) if means_everything(all.as_str()) => program(&c[2])
            .or_else(|| crate::focus::is_pronoun(&c[2]).then(|| "it".to_string()))
            .or_else(|| c[2].replace(" und ", " and ").replace(',', " and ").split(" and ").filter(|name| !name.trim().is_empty()).map(|name| program(name.trim())).collect::<Option<Vec<_>>>().map(|names| names.join(", ")))?,
        Some(_) => return None,
    };
    Some(("window_management", json!({ "action": "minimize_all", "except": kept })))
}

/// The tool call in `s` (as `normalize_phrase` leaves it).
pub fn command(s: &str) -> Option<(&'static str, Value)> {
    all_but(s).or_else(|| swap(s)).or_else(|| together(s)).or_else(|| the_game(s)).or_else(|| whats_open(s)).or_else(|| again(s))
}

/// "Swap my monitors", "swap Discord and the browser", "bring everything over here".
fn swap(s: &str) -> Option<(&'static str, Value)> {
    static WHAT: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^{SWAP} (.+?){PLACES}$")));
    static MONITORS: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:(?:the |my |both |all |die |meine |beiden? )*(?:contents?|windows|inhalte?|fenster) (?:of|on|between|von|auf|zwischen) )?(?:the |my |both |all |two |2 |die |den |meine[nr]? |beiden? |zwei )*(?:monitors|screens|displays|monitore|bildschirme)$")
    });
    static WINDOWS: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:the|these|those|both|my|die|diese|beiden?) )*(?:two |2 |zwei )?(?:windows|programs|apps|fenster|programme)$|^(?:these|those|the|diese|die) (?:two|2|zwei|beiden)$"));
    static HERE: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:move|put|bring|get|send|gather|collect|pull|fetch|hole?|bringe?|schiebe?|verschiebe?|packe?) (?:me )?(.+?)(?: over| back| rüber)? (?:here|hier ?her|hierhin|hier ?rüber|(?:to|onto|on|auf|in front of) (?:this|the|diesen|den) (?:monitor|screen|display|bildschirm))$")
    });
    if let Some(c) = HERE.captures(s).filter(|c| means_everything(&c[1])) {
        let _ = c;
        return Some(("move_window_to_monitor", json!({ "app_or_window_name": "everything", "target_monitor": "here" })));
    }
    let c = WHAT.captures(s)?;
    let what = &c[1];
    if MONITORS.is_match(what) {
        return Some(("move_window_to_monitor", json!({ "app_or_window_name": "everything", "swap_with": "any" })));
    }
    if let Some((one, other)) = two_monitors(what) {
        return Some(("move_window_to_monitor", json!({ "app_or_window_name": "everything", "target_monitor": one, "swap_with": other })));
    }
    if WINDOWS.is_match(what) {
        return Some(("window_management", json!({ "action": "swap" })));
    }
    let (one, other) = what.split_once(" and ").or_else(|| what.split_once(" with ")).or_else(|| what.split_once(" und ")).or_else(|| what.split_once(" mit "))?;
    Some(("window_management", json!({ "action": "swap", "target_window": program(one)?, "with": program(other)? })))
}

/// "Put the browser and Discord side by side", "split the screen between Discord and the browser".
fn together(s: &str) -> Option<(&'static str, Value)> {
    static SIDE_BY_SIDE: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:(?:put|place|show|arrange|move|set|tile|stelle?|lege?|zeige?|ordne)(?: me| mir)? (?P<a>.+?) (?:and|und|(?P<by>next to|beside|neben)) (?P<b>.+?)(?: (?:side by side|next to each other|beside each other|nebeneinander))?(?: an)?",
            r"|(?:split (?:the |my )?screen|teile? den bildschirm)(?: between| with| for| zwischen| mit)? (?P<c>.+?) (?:and|und) (?P<d>.+?)(?: auf)?)$"
        ))
    });
    static SAYS_SO: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:side by side|each other|next to|beside|neben|nebeneinander|split|teile?)\b"));
    let c = SIDE_BY_SIDE.captures(s).filter(|_| SAYS_SO.is_match(s))?;
    // (The first of them stays on its monitor: "next to the browser" is where the browser is.)
    let (mut first, mut other) = (c.name("a").or(c.name("c"))?, c.name("b").or(c.name("d"))?);
    if c.name("by").is_some() {
        std::mem::swap(&mut first, &mut other);
    }
    Some(("tile_windows", json!({ "layout": "side_by_side", "apps": [program(first.as_str())?, program(other.as_str())?] })))
}

/// "Back to the game", "hide the game", "make the game full screen": whichever runs. (Beside a
/// game of chess with him it is that one's word.)
fn the_game(s: &str) -> Option<(&'static str, Value)> {
    static WAYS: LazyLock<[(&str, Regex); 4]> = LazyLock::new(|| {
        [
            ("focus", r"^(?:(?:(?:go|switch|get|take me|bring me|let me|let me go|lets go|jump|geh|gehe|wechsle|spring|bring mich) )?(?:back )(?:in ?to|to) (?:the |my )?game|(?:bring|get|put) (?:the |my )?game (?:back|up|back up|to the front|in front)|bring back (?:the |my )?game|show(?: me)? (?:the |my )?game|(?:(?:geh|gehe|wechsle|spring|bring mich) )?zurück (?:zum|ins|in das) spiel|zeige?(?: mir)? (?:das|mein) spiel|hole? (?:das|mein) spiel(?: zurück| nach vorne)?)$"),
            ("minimize", r"^(?:(?:hide|minimi[sz]e|put away|tab out of|get out of) (?:the |my )?game|(?:the |my )?game out of the way|(?:minimiere|versteck|verstecke) (?:das|mein) spiel)$"),
            ("fullscreen", r"^(?:(?:make|put|set|open) (?:the |my )?game (?:in |to |into )?full ?screen|full ?screen (?:the |my )?game|(?:mach|mache|stell|stelle) (?:das|mein) spiel (?:in den |auf |in )?vollbild)$"),
            ("maximize", r"^(?:maximi[sz]e (?:the |my )?game|maximiere (?:das|mein) spiel)$"),
        ]
        .map(|(action, pattern)| (action, re(pattern)))
    });
    let (action, _) = WAYS.iter().find(|(_, pattern)| pattern.is_match(s)).filter(|_| !crate::jai_views::panel_is_open("chess"))?;
    Some(("window_management", json!({ "action": action, "target_window": "game" })))
}

/// "Which programs are open?", "what do I have open?", "which windows are on the right screen?".
fn whats_open(s: &str) -> Option<(&'static str, Value)> {
    static OPEN: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:(?:tell|show) me )?(?:(?:what|which|how many) (?:of my )?(?:programs|apps|applications|windows|things) (?:(?:are|is)(?: there)?|do i have|have i got|i have)(?: currently| still)? ?(?:running|open|up|on)?(?: on (?:my |the |this )?(?:pc|computer))?",
            r"|(?:what|whats)(?: all)? (?:do i have|have i got|i have)(?: currently| still)? (?:open|running)(?: on (?:my |the |this )?(?:pc|computer))?|(?:whats|what is)(?: currently)? (?:running|open) on (?:my |the |this )?(?:pc|computer)|(?:is|do i have) anything (?:still )?(?:open|running)(?: on (?:my |the |this )?(?:pc|computer))?",
            r"|list (?:all )?(?:the |my )?(?:open |running )?(?:programs|apps)|(?:welche|wie viele|was für) (?:programme|apps|fenster) (?:sind|habe ich|hab ich|laufen)(?: gerade| noch)?(?: (?:offen|auf|an|geöffnet))?|was (?:habe|hab) ich (?:alles )?(?:offen|geöffnet))(?: (?:right )?now| at the moment| gerade| jetzt)?$"
        ))
    });
    static ON_ONE: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:(?:what|which|how many|welche|wie viele) (?:programs|apps|windows|programme|fenster) (?:are|do i have|have i got|sind|habe ich)(?: open| running)? (?:on|auf) (?P<a>.+?)(?: open| offen)?",
            r"|(?:(?:whats|what is)(?: currently)?|what (?:do i have|have i got)) (?:open|running) on (?P<b>.+?)|was (?:ist|läuft|habe? ich)(?: gerade)?(?: alles)? auf (?P<c>.+?) (?:offen|auf|geöffnet))(?: (?:right )?now| at the moment)?$"
        ))
    });
    let place = |c: regex::Captures| crate::intents::monitor_value(c.name("a").or(c.name("b")).or(c.name("c"))?.as_str());
    if let Some(monitor) = ON_ONE.captures(s).and_then(place) {
        return Some(("whats_open", json!({ "programs": true, "monitor": monitor })));
    }
    // ("Which windows are open?" may mean his own as well: `intents::WHATS_OPEN` tells both.)
    OPEN.is_match(s).then(|| ("whats_open", json!({ "programs": true })))
}

/// "Restart it", "close it and open it again", "open it again".
fn again(s: &str) -> Option<(&'static str, Value)> {
    static RESTART: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:(?:restart|relaunch) (it|that|(?:the|this|that) (?:program|app|application|window))|(?:close|quit) (it|that|(?:the|this) (?:program|app|application)) and (?:then )?(?:open|start|reopen|launch|restart)(?: it)?(?: again)?|starte? (es|das|das programm|dieses programm) neu)$")
    });
    static OPEN: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:re)?open (?:it|that|that one)(?:(?: up)? again)?|open (?:it|that) back up|(?:open|bring back|reopen) (?:what|whatever|the one|that one) i (?:just |last )?closed|(?:öffne|mach|mache) (?:es|das) wieder(?: auf)?)$"));
    if let Some(c) = RESTART.captures(s) {
        let what = c.iter().skip(1).flatten().next()?.as_str();
        return Some(("close_application", json!({ "app_name": if what.starts_with("this") || what.starts_with("dieses") { "this program" } else { "it" }, "force": true, "reopen": true })));
    }
    // ("Open it" alone opens what was found or spoken of.)
    (OPEN.is_match(s) && s != "open it" && s != "open that" && s != "open that one").then(|| ("open_application", json!({ "app_name": crate::apps::LAST_CLOSED })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_and_monitors_are_ordered_by_word() {
        let all = "everything";
        for (said, tool, args) in [
            ("swap my monitors", "move_window_to_monitor", json!({ "app_or_window_name": all, "swap_with": "any" })),
            ("swap the windows on my two monitors", "move_window_to_monitor", json!({ "app_or_window_name": all, "swap_with": "any" })),
            ("vertausche die monitore", "move_window_to_monitor", json!({ "app_or_window_name": all, "swap_with": "any" })),
            ("swap the left and the right monitor", "move_window_to_monitor", json!({ "app_or_window_name": all, "target_monitor": "left", "swap_with": "right" })),
            ("swap monitors 1 and 3", "move_window_to_monitor", json!({ "app_or_window_name": all, "target_monitor": 1, "swap_with": 3 })),
            ("switch monitor one with monitor two around", "move_window_to_monitor", json!({ "app_or_window_name": all, "target_monitor": 1, "swap_with": 2 })),
            ("tausche den linken und den rechten bildschirm", "move_window_to_monitor", json!({ "app_or_window_name": all, "target_monitor": "left", "swap_with": "right" })),
            ("swap monitors the left and the middle one", "move_window_to_monitor", json!({ "app_or_window_name": all, "target_monitor": "left", "swap_with": "middle" })),
            ("bring all my windows over here", "move_window_to_monitor", json!({ "app_or_window_name": all, "target_monitor": "here" })),
            ("bring all windows to this monitor", "move_window_to_monitor", json!({ "app_or_window_name": all, "target_monitor": "here" })),
            ("swap discord and the browser", "window_management", json!({ "action": "swap", "target_window": "discord", "with": "browser" })),
            ("swap the two windows", "window_management", json!({ "action": "swap" })),
            ("put the browser and discord side by side", "tile_windows", json!({ "layout": "side_by_side", "apps": ["browser", "discord"] })),
            ("put discord next to the browser", "tile_windows", json!({ "layout": "side_by_side", "apps": ["browser", "discord"] })),
            ("zeige discord neben dem browser an", "tile_windows", json!({ "layout": "side_by_side", "apps": ["browser", "discord"] })),
            ("split the screen between discord and steam", "tile_windows", json!({ "layout": "side_by_side", "apps": ["discord", "steam"] })),
            ("minimize everything except discord", "window_management", json!({ "action": "minimize_all", "except": "discord" })),
            ("hide all my windows but the game", "window_management", json!({ "action": "minimize_all", "except": "game" })),
            ("minimize all other windows", "window_management", json!({ "action": "minimize_all", "except": "it" })),
            ("minimize everything except discord and spotify", "window_management", json!({ "action": "minimize_all", "except": "discord, spotify" })),
            ("minimiere alles außer discord", "window_management", json!({ "action": "minimize_all", "except": "discord" })),
            ("back to the game", "window_management", json!({ "action": "focus", "target_window": "game" })),
            ("take me back to the game", "window_management", json!({ "action": "focus", "target_window": "game" })),
            ("zurück zum spiel", "window_management", json!({ "action": "focus", "target_window": "game" })),
            ("hide the game", "window_management", json!({ "action": "minimize", "target_window": "game" })),
            ("make the game full screen", "window_management", json!({ "action": "fullscreen", "target_window": "game" })),
            ("which programs are running", "whats_open", json!({ "programs": true })),
            ("how many windows do i have open", "whats_open", json!({ "programs": true })),
            ("what do i have open", "whats_open", json!({ "programs": true })),
            ("welche programme sind offen", "whats_open", json!({ "programs": true })),
            ("which windows are on the right screen", "whats_open", json!({ "programs": true, "monitor": "right" })),
            ("whats open on monitor 2", "whats_open", json!({ "programs": true, "monitor": 2 })),
            ("what do i have open on the left monitor right now", "whats_open", json!({ "programs": true, "monitor": "left" })),
            ("what is running on the left monitor", "whats_open", json!({ "programs": true, "monitor": "left" })),
            ("was ist auf dem linken monitor offen", "whats_open", json!({ "programs": true, "monitor": "left" })),
            ("restart it", "close_application", json!({ "app_name": "it", "force": true, "reopen": true })),
            ("close it and open it again", "close_application", json!({ "app_name": "it", "force": true, "reopen": true })),
            ("restart this program", "close_application", json!({ "app_name": "this program", "force": true, "reopen": true })),
            ("open it again", "open_application", json!({ "app_name": crate::apps::LAST_CLOSED })),
        ] {
            assert_eq!(command(said), Some((tool, args)), "{said}");
        }
        for other in [
            "swap the first and the last word", "swap euros and dollars", "switch to discord", "switch to the left monitor", "swap left and right", "switch the lights and the music", "put milk and eggs on the list",
            "show me the game of thrones", "back to the chess game", "back to the music", "show me the games", "open it", "what is running through your head", "what is open source", "restart the pc",
            "which programs are on tv", "whats on the left monitor", "what is open on sundays", "whats running on tv tonight", "how many windows does the house have", "put the kettle next to the stove", "split the bill between max and me", "start it again", "which windows update do i have", "open that up", "open that one up",
        ] {
            assert_eq!(command(other), None, "{other}");
        }
        assert!(means_everything("all my open windows") && means_everything("Alles") && !means_everything("all the way") && !means_everything("discord"));
    }
}
