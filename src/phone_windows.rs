//! His windows on Sir's phone, asked for by word ("show me the Earth on my phone"): his page there opens the view, which
//! `gui_far` draws for it. (An order given on that page needs no "on my phone": what it opens comes up there, `satellite`.)

use crate::gui::far::{self, Errand, Seat};
use crate::pattern::{re, Regex};
use crate::tools::ToolContext;
use serde_json::{json, Value};
use std::sync::LazyLock;
use std::time::Duration;

pub const TOOL: &str = "show_on_phone";

/// "Show me the Earth on my phone", "put it on my phone", "zeig mir den Mixer auf dem Handy": only what is a view of his that
/// is open, or one an order of his opens. (An app of that name is the phone's own, `phone_link`.)
pub fn command(text: &str) -> Option<Value> {
    static SHOW: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:(?:show|open|bring up|pull up|display|give)(?: me)?|put|move|bring|send|get|throw|swipe|(?:(?:can|could|may) i|let me|i (?:want to|wanna)|id like to) (?:see|look at)|see) (?P<a>.+?) (?:(?:up|over) )?(?:on|to|onto|over to) (?:my|the|this) (?:phone|iphone|mobile|smartphone|ipad(?: pro| mini| air)?|tablet)(?:s screen| screen)?(?: please| instead)?$",
            r"|^(?:whats|what is|what are|hows|how is|tell me|read me|wie (?:ist|wird)|was (?:gibt es|sind)|sag mir) (?P<c>(?:the |das |die |an )?(?:weather|forecast|news|wetter|nachrichten)\b.*?) (?:on|auf) (?:my|the|this|dem|meinem|diesem) (?:phone|iphone|mobile|smartphone|handy|telefon|ipad(?: pro| mini| air)?|tablet)$",
            r"|^(?:(?:zeige?|öffne|bring|schiebe?|leg|schicke?|hole?|mach|gib)(?: mir)?|(?:(?:ich )?(?:will|möchte)|kann ich|lass mich)) (?P<b>.+?) (?:aufs|ans|am|(?:auf|an) (?:dem|das|mein|meinem|diesem|dieses)) (?:handy|telefon|iphone|smartphone|ipad(?: pro| mini| air)?|tablet)(?: (?:bitte|auf|an|sehen|anschauen|ansehen|zeigen|öffnen))*$"
        ))
    });
    let said = crate::intents::normalize_phrase(text);
    let Some(caught) = SHOW.captures(&said) else { return back(&said) };
    let whole = caught.name("a").or(caught.name("b")).or(caught.name("c"))?;
    let (whole, there) = (whole.as_str(), &said[whole.end()..]);
    let what = named(whole);
    // ("Send it to my phone" may be a clip or a link: there only his window in front is "it".)
    let sent = said.starts_with("send") || said.starts_with("schick");
    // (And a file goes there as a file: `airdrop_bridge`.)
    if crate::airdrop_bridge::command(text).is_some() || sent && whole.starts_with("a ") {
        return None;
    }
    let open = if sent { far::meant(&what).is_some() } else { stands(&what).is_some() };
    (open || what != "it" && opens(&what).is_some()).then(|| {
        let mut args = match crate::phone_sound::meant(there) {
            "phone" => json!({ "what": what }),
            on => json!({ "what": what, "on": on }),
        };
        // (Asked, not asked to show it: with no page of his open there he says it here.)
        if caught.name("c").is_some() {
            args["say"] = json!(true);
        }
        args
    })
}

/// What he calls it. ("It": the window in front, if that is one of his. Else it is something else he sends there.)
fn named(whole: &str) -> String {
    static ARTICLE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:the|my|your|a|that|this|die|den|das|der|dein|deine|deinen|mein|meine|meinen) "));
    let what = ARTICLE.replace(whole, "").trim().to_string();
    if matches!(what.as_str(), "window" | "fenster") || matches!(whole, "it" | "that" | "this" | "es" | "das") { "it".into() } else { what }
}

/// "Move it to the PC", "put the chess window back on my computer", "take it off my phone": what stands on a far screen
/// comes back. "Show me the Earth on my PC": what does not stand yet opens there. "Close it on my phone."
fn back(said: &str) -> Option<Value> {
    static HOME: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:(?P<shows>show|open|bring up|pull up|display|give me)(?: me)?|put|move|bring|send|get|throw|swipe|take) (?P<a>.+?) (?:back )?(?:(?:up|over) )?(?:on|to|onto|over to) (?:my|the|this) (?:pc|computer|laptop|(?P<screen>desktop|monitor|screen))(?:s? screen)?(?: again)?$",
            r"|^(?:take|get) (?P<b>.+?) off (?:my|the|this) (?:phone|iphone|mobile|ipad|tablet)$",
            r"|^(?:(?P<zeigt>zeige?|öffne)|bring|schiebe?|leg|schicke?|hole?|mach)(?: mir)? (?P<c>.+?) (?:wieder |zurück )?(?:aufs?|ans?|(?:auf|an) (?:de[nmr]|das|meine[nmr]?|mein)) (?:pc|computer|rechner|laptop|(?P<schirm>bildschirm|monitor))(?: (?:auf|zurück|an))?$",
        ))
    });
    static SHUT: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:close|shut|exit|hide|dismiss|get rid of) (?P<a>.+?) on (?:my|the|this) (?:phone|iphone|mobile|ipad|tablet)$",
            r"|^(?:mach|schließe?) (?P<b>.+?) (?:auf|an) (?:dem|meinem|diesem) (?:handy|telefon|iphone|ipad|tablet)(?: zu)?$"
        ))
    });
    if let Some(caught) = SHUT.captures(said).filter(|_| !said.starts_with("mach ") || said.ends_with(" zu")) {
        let what = named(caught.name("a").or(caught.name("b"))?.as_str());
        let sure = ["close ", "shut ", "exit ", "mach ", "schließ"].iter().any(|verb| said.starts_with(verb)) || far::far_one(&what).is_some();
        return sure.then(|| json!({ "what": what, "close": true }));
    }
    let caught = HOME.captures(said)?;
    let what = named(caught.name("a").or(caught.name("b")).or(caught.name("c"))?.as_str());
    // (His settings and the PC's have one name; and what stands on "my screen" may be a widget, or a program's window.)
    let opens_there = || caught.name("shows").or(caught.name("zeigt")).is_some() && caught.name("screen").or(caught.name("schirm")).is_none() && !what.contains("setting") && what != "it" && opens(&what).is_some();
    (far::far_one(&what).is_some() || opens_there()).then(|| json!({ "what": what, "on": "PC" }))
}

/// The view that is open and called so. ("It" is the one in front, else the one that came up just now, else the TV's.)
pub(crate) fn stands(what: &str) -> Option<String> {
    let last = || far::latest(Duration::from_secs(120)).map(|(id, _)| id).or_else(|| far::out_there(Seat::Phone)).filter(|id| far::goes(id));
    far::meant(what).map(|(id, _)| id).or_else(|| crate::focus::is_pronoun(what).then(last).flatten())
}

/// The order that opens a view of his called so.
fn opens(what: &str) -> Option<(String, Value)> {
    if let Some(order) = far::order_for(what) {
        return crate::examples::call_of(order);
    }
    // (The first way to ask that opens something of his: "open wetter" would be an app.)
    const NONE_OF_HIS: &[&str] = &[crate::tv::TOOL, TOOL, crate::phone_sound::TOOL, "open_website", "open_application", "window_management", "phone_action", "show_mobile_satellite_instructions", "smart_home", "check_all_communications"];
    let verbs = if crate::brain::looks_german(what) { ["zeig", "show", "open", "show me the"] } else { ["show", "open", "show me the", "zeig"] };
    verbs.iter().find_map(|verb| far::call_of(&format!("{verb} {what}")).filter(|(tool, _)| !NONE_OF_HIS.contains(&tool.as_str())))
}

pub fn definition() -> Value {
    json!({"type": "function", "function": {
        "name": TOOL,
        "description": "Shows one of J.A.I.'s own windows on Sir's phone or iPad, large on its screen, or brings it back to the PC: the Earth, the mixer, his clips, the weather.",
        "parameters": {"type": "object", "properties": {
            "what": {"type": "string", "description": "the window: earth, disk map, chess, settings … or 'it' for the one in front"},
            "on": {"type": "string", "enum": ["phone", "iPad", "PC"]},
            "close": {"type": "boolean", "description": "close it there"},
            "say": {"type": "boolean", "description": "a question: his words are enough"}
        }, "required": ["what"]}
    }})
}

pub async fn run(ctx: &ToolContext, args: &Value) -> Result<String, String> {
    let on = crate::phone_sound::meant(args["on"].as_str().unwrap_or(""));
    let what = args["what"].as_str().unwrap_or("it").trim().to_lowercase();
    let shut = args["close"].as_bool().unwrap_or(false);
    if shut || args["on"].as_str().is_some_and(|on| on.eq_ignore_ascii_case("pc")) {
        if let Some(id) = far::far_one(&what) {
            if !shut {
                far::home(&id);
                return Ok("It's on your PC, Sir.".into());
            }
            let docked = crate::hud_dock::open_views().into_iter().map(|(docked, _)| docked).find(|docked| far::view_of(docked.clone()) == id).unwrap_or(id);
            let did = Box::pin(ctx.execute("hud_board", &json!({ "action": "close", "target": docked }))).await;
            return if did.success { Ok("Closed, Sir.".into()) } else { Err(did.output) };
        }
        if shut {
            return Err(if what == "it" { "Nothing of mine is open there, Sir.".into() } else { format!("I have no window called {what} open there, Sir.") });
        }
        let (tool, call) = opens(&what).ok_or_else(|| format!("I have no window called {what}, Sir."))?;
        let did = Box::pin(ctx.execute(&tool, &call)).await;
        return if did.success { Ok(did.output) } else { Err(did.output) };
    }
    if !crate::phone_sound::page_open(on) {
        if let Some((tool, call)) = args["say"].as_bool().unwrap_or(false).then(|| opens(&what)).flatten() {
            let did = Box::pin(ctx.execute(&tool, &call)).await;
            return if did.success { Ok(did.output) } else { Err(did.output) };
        }
        return Err(format!("My page is not open on your {on}, Sir."));
    }
    let id = match stands(&what) {
        Some(id) => id,
        None => {
            let (tool, call) = opens(&what).ok_or_else(|| format!("I have no window called {what}, Sir."))?;
            let errand = Errand::begin();
            let did = Box::pin(ctx.execute(&tool, &call)).await;
            if !did.success {
                return Err(did.output);
            }
            match errand.opened(Seat::Phone, None).await {
                Some(id) => id,
                // (Words alone, as the weather is: he says them, and they stand in the page's talk.)
                None => {
                    let words = did.output.rsplit_once("\nSpoken: ").map_or(did.output.as_str(), |(_, line)| line).trim();
                    if !far::on_the_page() {
                        ctx.stark.push_to_satellite(words);
                    }
                    return Ok(did.output);
                }
            }
        }
    };
    let title = far::name(&id);
    ctx.stark.push_to_satellite(&format!("VIEW|{id}|{title}|{on}"));
    Ok(format!("It's on your {on}, Sir."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn his_windows_go_to_the_phone_by_word() {
        for (said, what) in [
            ("Show me the Earth on my phone", "earth"),
            ("Put the disk map on my phone", "disk map"),
            ("Open the settings on my phone, please", "settings"),
            ("Zeig mir die Erde auf meinem Handy", "erde"),
            ("Schick den Mixer aufs Handy", "mixer"),
            ("Can I see the Earth on my phone?", "earth"),
            ("Show me the weather on my phone", "weather"),
            ("Zeig mir das Wetter auf meinem Handy", "wetter"),
            ("Give me the mixer on my phone", "mixer"),
            ("Zeig mir die Erde am Handy", "erde"),
            ("Mach die Erde auf meinem Handy auf", "erde"),
            ("Ich will die Erde auf meinem Handy sehen", "erde"),
            ("I want to see the Earth on my phone", "earth"),
            ("I want to see the rain radar on my phone", "rain radar"),
        ] {
            assert_eq!(command(said), Some(json!({ "what": what })), "{said}");
        }
        assert_eq!(command("Put the mixer on my tablet, please"), Some(json!({ "what": "mixer", "on": "tablet" })));
        for (said, what) in [("What's the weather on my phone?", "weather"), ("What is the weather like this week on my phone?", "weather like this week"), ("Wie wird das Wetter morgen auf meinem Handy?", "wetter morgen"), ("Tell me the news on my phone", "news")] {
            assert_eq!(command(said), Some(json!({ "what": what, "say": true })), "{said}");
        }
        for (said, what) in [("Show me the Earth on my iPad", "earth"), ("Show me the Earth on this iPad", "earth"), ("Zeig mir die Erde auf diesem iPad", "erde"), ("Put the mixer on the iPad Pro", "mixer"), ("Zeig mir das Wetter auf meinem iPad", "wetter"), ("Schick die Erde aufs iPad", "erde")] {
            assert_eq!(command(said), Some(json!({ "what": what, "on": "iPad" })), "{said}");
        }
        // … and what opens on the PC, asked for from anywhere. (Bringing one back needs one that is away: `gui_far`'s test.)
        for (said, what) in [("Show me the Earth on my PC", "earth"), ("Open the chess board on the PC", "chess board"), ("Show me my clips on my computer", "clips"), ("Zeig mir die Erde auf dem PC", "erde")] {
            assert_eq!(command(said), Some(json!({ "what": what, "on": "PC" })), "{said}");
        }
        // … and closed there, or he says that nothing of his stands there.
        for (said, what) in [("Close it on my phone", "it"), ("Close the window on my iPad", "it"), ("Close the Earth on my phone", "earth"), ("Mach das Fenster auf dem Handy zu", "it")] {
            assert_eq!(command(said), Some(json!({ "what": what, "close": true })), "{said}");
        }
        for said in ["Hide my number on my phone", "Get rid of the ads on my phone", "Dismiss the call on my phone"] {
            assert_eq!(command(said), None, "{said}");
        }
        for said in ["Open Discord on my PC", "Open the settings on my PC", "Put the clock on my screen", "Show the time on my screen", "Move Discord to my PC", "Mach das Licht am PC an"] {
            assert_eq!(command(said), None, "{said}");
        }
        // Not a view of his: the phone's own matter, or a sentence about something else.
        for said in [
            "Open Spotify on my phone",
            "Show me the Earth",
            "Call Max on my phone",
            "Put the phone on my desk",
            "Send it to my phone",
            "Put this link on my phone",
            // (Files, which go there as files.)
            "Send my last screenshot to my phone",
            "Put my last clip on my phone",
            "Send a message to my phone",
            "Mach das Licht an meinem Handy an",
            "Bring this file to my phone",
            "Can I see my messages on my phone?",
            // (What only sounds like a view of his.)
            "Zeig mir die Pferde am Handy",
            "Open the network settings on my phone",
            "Mach das mobile Netzwerk an meinem Handy an",
            "Give me the network guy on the phone",
            "Wanna see my clips on my phone?",
        ] {
            assert_eq!(command(said), None, "{said}");
        }
    }
}
