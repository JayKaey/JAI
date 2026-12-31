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
            r"^(?:(?:show|open|bring up|pull up|display|give)(?: me)?|put|move|bring|send|get|throw|swipe|(?:(?:can|could|may) i|let me|i (?:want to|wanna)|id like to) (?:see|look at)|see) (?P<a>.+?) (?:(?:up|over) )?(?:on|to|onto|over to) (?:my|the) (?:phone|iphone|mobile|smartphone)(?:s screen| screen)?(?: please| instead)?$",
            r"|^(?:(?:zeige?|öffne|bring|schiebe?|leg|schicke?|hole?|mach|gib)(?: mir)?|(?:(?:ich )?(?:will|möchte)|kann ich|lass mich)) (?P<b>.+?) (?:aufs|ans|am|(?:auf|an) (?:dem|das|mein|meinem)) (?:handy|telefon|iphone|smartphone)(?: (?:bitte|auf|an|sehen|anschauen|ansehen|zeigen|öffnen))*$"
        ))
    });
    static ARTICLE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:the|my|your|a|that|this|die|den|das|der|dein|deine|deinen|mein|meine|meinen) "));
    let said = crate::intents::normalize_phrase(text);
    let caught = SHOW.captures(&said)?;
    let whole = caught.name("a").or(caught.name("b"))?.as_str();
    let what = ARTICLE.replace(whole, "").trim().to_string();
    // ("It": the window in front, if that is one of his. Else it is something else he sends there.)
    let what = if what == "window" || matches!(whole, "it" | "that" | "this" | "es") { "it".to_string() } else { what };
    // ("Send it to my phone" may be a clip or a link: there only his window in front is "it".)
    let sent = said.starts_with("send") || said.starts_with("schick");
    // (And a file goes there as a file: `airdrop_bridge`.)
    if crate::airdrop_bridge::command(text).is_some() || sent && whole.starts_with("a ") {
        return None;
    }
    let open = if sent { far::meant(&what).is_some() } else { stands(&what).is_some() };
    (open || what != "it" && opens(&what).is_some()).then(|| json!({ "what": what }))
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
    ["show", "open", "show me the", "zeig"].iter().find_map(|verb| far::call_of(&format!("{verb} {what}")).filter(|(tool, _)| !NONE_OF_HIS.contains(&tool.as_str())))
}

pub fn definition() -> Value {
    json!({"type": "function", "function": {
        "name": TOOL,
        "description": "Shows one of J.A.I.'s own windows on Sir's phone, large on its screen: the Earth, the mixer, his clips, the weather. It leaves the PC's screen and comes back afterwards.",
        "parameters": {"type": "object", "properties": {
            "what": {"type": "string", "description": "the window: earth, disk map, chess, settings … or 'it' for the one in front"}
        }, "required": ["what"]}
    }})
}

pub async fn run(ctx: &ToolContext, args: &Value) -> Result<String, String> {
    if !crate::phone_sound::page_open() {
        return Err("My page is not open on your phone, Sir.".into());
    }
    let what = args["what"].as_str().unwrap_or("it").trim().to_lowercase();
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
    ctx.stark.push_to_satellite(&format!("VIEW|{id}|{title}"));
    Ok("It's on your phone, Sir.".into())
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
            assert_eq!(command(said).map(|v| v["what"].as_str().unwrap_or("").to_string()).as_deref(), Some(what), "{said}");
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
