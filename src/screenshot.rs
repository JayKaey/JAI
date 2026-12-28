//! "Take a screenshot": the monitor Sir is using, another one, all of them or the window in
//! front, as it looks (on KDE J.A.I.'s own windows too: Windows leaves them out), kept with his
//! other screenshots, where "show my latest screenshot" finds it.

use crate::kit::say;
use crate::pattern::Regex;
use serde_json::{json, Value};
use std::sync::LazyLock;

pub const TOOL: &str = "screenshot";

static ASK: LazyLock<Regex> = LazyLock::new(|| {
    const SHOT: &str = r"(?:screen ?shot|screen ?grab|screen capture|bildschirmfoto)";
    Regex::new(&format!(
        r"^(?:(?:(?:take|make|grab|get|snap|do)(?: me)?(?: an?| another| one more)? )?{SHOT}(?: (?:of|from) (?P<en>.+))?|capture (?P<cap>(?:my|the|this) (?:whole |entire )?(?:screens?|monitors?|desktop|window))|(?:(?:mache?|nimm|erstelle?)(?: mir)?(?: mal)?(?: noch)? (?:ein|einen|nen) )?{SHOT}(?: (?:von|vom) (?P<de>.+?))?(?: machen| aufnehmen| auf)?)$"
    ))
    .expect("the screenshot orders")
});
/// One monitor by its number or its place ("my second monitor", "the left screen").
static MONITOR: LazyLock<Regex> = LazyLock::new(|| {
    const NOUN: &str = "(?:monitor|screen|display|bildschirm)";
    const WHICH: &str = "(?:[1-4]|one|two|three|four|first|second|third|fourth|left|right|other|main|primary|eins|zwei|drei|vier|ersten|zweiten|dritten|vierten|linken|rechten|anderen)";
    Regex::new(&format!(r"^(?:{NOUN} (?:number )?{WHICH}|{WHICH} {NOUN}|hauptbildschirm)$")).expect("a monitor's names")
});

/// "Take a screenshot (of this window, of my second monitor, of everything)", "mach einen
/// Screenshot (vom linken Bildschirm)".
pub fn command(s: &str) -> Option<Value> {
    let s = s.trim().trim_end_matches(['?', '.', '!']).trim();
    let s = s.strip_prefix("please ").or_else(|| s.strip_prefix("bitte ")).unwrap_or(s);
    let s = s.strip_suffix(" please").or_else(|| s.strip_suffix(" bitte")).unwrap_or(s);
    // "Screenshot my second monitor", "a quick screenshot for me", "a picture of this window".
    static LOOSE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:(?:(?:take|make|grab|get|snap)(?: me)? (?:an? )?)?(?:quick )?screen ?shot (?P<of>(?:my|the|this|that|both|all) .+|this|that|it)|(?:take|make|grab|get|snap) (?:an? )?(?:quick )?(?:picture|photo|pic) of (?P<pic>(?:my|the|this) .+))$").expect("the loose screenshot orders"));
    let s = s.strip_suffix(" for me").unwrap_or(s).replacen("a quick screenshot", "a screenshot", 1);
    let said = LOOSE.captures(&s).and_then(|c| c.name("of").or(c.name("pic"))).map(|m| m.as_str()).filter(|_| ASK.captures(&s).is_none());
    let s = match said {
        Some("this" | "that" | "it") => "screenshot".to_string(),
        Some(of) => format!("screenshot of {of}"),
        None => s,
    };
    let c = ASK.captures(&s)?;
    let of = ["en", "cap", "de"].iter().find_map(|n| c.name(n)).map_or("", |m| m.as_str());
    let words: Vec<&str> = of.split_whitespace().filter(|w| !matches!(*w, "the" | "my" | "this" | "that" | "current" | "active" | "whole" | "entire" | "dem" | "der" | "den" | "meinem" | "meinen" | "diesem" | "ganzen" | "aktuellen" | "aktiven")).collect();
    let said = words.join(" ");
    match said.as_str() {
        "" | "screen" | "monitor" | "display" | "bildschirm" => Some(json!({})),
        "window" | "fenster" => Some(json!({"of": "window"})),
        "everything" | "desktop" | "alles" | "allem" => Some(json!({"of": "everything"})),
        _ if matches!(words[0], "all" | "both" | "allen" | "alle" | "beiden") && matches!(words[words.len() - 1], "screens" | "monitors" | "displays" | "bildschirmen" | "bildschirme" | "monitoren" | "monitore") => Some(json!({"of": "everything"})),
        // (Anything else is no part of the screen: "a screenshot of the earth".)
        _ => MONITOR.is_match(&said).then(|| json!({"of": said})),
    }
}

/// The picture of what `of` names (none: the monitor he is using), as it looks right now.
/// Blocking.
pub fn shoot(of: &str) -> Result<image::RgbaImage, String> {
    const NONE: &str = "I can't find your monitors, Sir.";
    let monitors = crate::monitors::list();
    let here = crate::wallpaper::in_front(&monitors).or_else(|| crate::monitors::primary(&monitors));
    let monitor = match of {
        "window" | "everything" => None,
        "" => Some(here.ok_or(NONE)?),
        named => {
            let number = crate::monitors::resolve(&json!(named), here.map(|m| m.index), &monitors);
            Some(number.and_then(|n| monitors.get(n - 1)).ok_or_else(|| format!("There is no {named}, Sir. You have {}.", monitors.len()))?)
        }
    };
    #[cfg(not(windows))]
    {
        use crate::kde::Shot;
        crate::kde::as_shown(&match (of, monitor) {
            ("window", _) => Shot::ActiveWindow,
            (_, Some(m)) => Shot::Screen(m.name.clone()),
            _ => Shot::Workspace,
        })
    }
    #[cfg(windows)]
    {
        let corners = |[x, y, w, h]: [i32; 4]| [x, y, x + w, y + h];
        let rect = match (of, monitor) {
            ("window", _) => corners(crate::win32::top_app_window().ok_or("No window is open, Sir.")?.1),
            (_, Some(m)) => m.rect,
            _ => corners(crate::monitors::virtual_bounds(&monitors).ok_or(NONE)?),
        };
        let (mut pixels, w, h) = crate::instant_replay::screen_bgra(rect, (rect[2] - rect[0]) as u32).ok_or("The screen could not be captured, Sir.")?;
        pixels.chunks_exact_mut(4).for_each(|px| {
            px.swap(0, 2);
            px[3] = 255;
        });
        image::RgbaImage::from_raw(w, h, pixels).ok_or_else(|| "The screen could not be captured, Sir.".to_string())
    }
}

/// Puts a picture with his screenshots.
pub fn keep(picture: &image::RgbaImage) -> Result<std::path::PathBuf, String> {
    let folder = crate::image_viewer::known_folder("Screenshots").unwrap_or_else(|| crate::image_viewer::folder("Pictures").join("Screenshots"));
    let file = folder.join(format!("Screenshot_{}.png", crate::features::stamp()));
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    picture.save(&file).map_err(|e| format!("The screenshot could not be saved: {e}"))?;
    Ok(file)
}

pub async fn run(ctx: &crate::tools::ToolContext, args: &Value) -> Result<String, String> {
    if crate::platform::hands_off() || crate::live_self_tester::dry() {
        return Ok(say("(No screenshots in a scripted session.)", "Got it, Sir."));
    }
    let of = args["of"].as_str().unwrap_or("").to_string();
    let file = tokio::task::spawn_blocking(move || keep(&shoot(&of)?)).await.map_err(|e| e.to_string())??;
    ctx.focus.note_file(&file);
    Ok(say(format!("Saved as {}.", file.display()), "Got it, Sir. It is with your screenshots."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_screenshot_is_of_what_he_names() {
        for (said, of) in [
            ("take a screenshot", None),
            ("screenshot", None),
            ("please take another screenshot", None),
            ("take a screen shot of my screen", None),
            ("capture the screen", None),
            ("mach mal einen screenshot", None),
            ("bildschirmfoto machen", None),
            ("take a screenshot of this window", Some("window")),
            ("mach einen screenshot vom fenster", Some("window")),
            ("take a screenshot of everything", Some("everything")),
            ("screenshot my second monitor", Some("second monitor")),
            ("screenshot this window", Some("window")),
            ("take a picture of my left screen", Some("left screen")),
            ("screenshot this", None),
            ("take a quick screenshot for me", None),
            ("take a screenshot of all my monitors", Some("everything")),
            ("mach einen screenshot von allen bildschirmen", Some("everything")),
            ("take a screenshot of my second monitor", Some("second monitor")),
            ("take a screenshot of monitor 2", Some("monitor 2")),
            ("mach einen screenshot vom linken bildschirm", Some("linken bildschirm")),
        ] {
            let args = command(said).unwrap_or_else(|| panic!("{said}"));
            assert_eq!(args["of"].as_str(), of, "{said}");
        }
        for said in ["take a screenshot of the earth", "show my latest screenshot", "send mom the last screenshot", "what is the shortcut for a screenshot", "delete the screenshot", "take a picture", "capture the flag"] {
            assert!(command(said).is_none(), "{said}");
        }
    }
}
