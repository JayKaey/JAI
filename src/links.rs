//! Orders with a link in them: "play this on my TV https://…", "open …", "send … to my phone", a link
//! all by itself. (2026-12-31: "Play this video on my tv https://youtu.be/…" went to the music player
//! twice, as a song of that name: the readers of plain words take a link apart.)

use crate::integration_router::{Mode, Route};
use crate::pattern::{re, Regex};
use serde_json::json;
use std::sync::LazyLock;

static LINK: LazyLock<Regex> = LazyLock::new(|| re(r#"(?i)\b(?:https?://|www\.|(?:m\.)?youtube\.com/|youtu\.be/)[^\s"'<>]+"#));

/// The link of a sentence, as an address, and the words around it in small letters.
pub fn split(text: &str) -> Option<(String, String)> {
    let found = LINK.find(text)?;
    let link = found.as_str().trim_end_matches(['.', ',', ';', ':', '!', '?', ')', ']']);
    let address = if link.to_lowercase().starts_with("http") { link.to_string() } else { format!("https://{link}") };
    let words = format!("{} {}", &text[..found.start()], &text[found.end()..]).to_lowercase();
    let words = words.split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|w| !w.is_empty() && !matches!(*w, "jai" | "jay" | "please" | "bitte" | "mal")).collect::<Vec<_>>().join(" ");
    Some((address, words))
}

/// What the page or the video behind a link says: "what is this about …", "summarise …", "fass … zusammen".
pub fn asked(text: &str) -> Option<String> {
    static ABOUT: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:(?:can|could) you |kannst du )?(?:summari[sz]e|sum up|explain|read|tl dr|tldr|what(?:'?s| is| does| do)\b|who\b|tell me (?:what|about|more)|fass\w*\b|erklär\w*|lies|wor(?:um|über)\b|was (?:ist|steht|sagt|passiert)\b)")
    });
    let (link, words) = split(text)?;
    ABOUT.is_match(&words).then_some(link)
}

/// An order about a link: to the TV, to the phone, onto the reading list, else opened here. What asks for
/// more than that (a download, a question) is another reader's.
pub fn route(text: &str) -> Option<Route> {
    static ORDER: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:(?:can|could|would) you |i (?:want|would like) to |i wanna |let'?s |let me |kannst du |ich (?:will|möchte) )?(?:play|watch|see|open|show|put|start|cast|stream|throw|send|share|beam|push|view|load|go to|spiele?|schau|guck|zeige?|öffne|mach|starte|schick|sende|wirf|geh auf|this|das|dieses?|on|auf)\b")
    });
    static TV: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:tv|telly|television|fernseher|fernsehen)\b"));
    static PHONE: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:phone|iphone|ipad|handy|tablet|smartphone)\b"));
    static LATER: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:for later|later|reading list|für später|später|leseliste)\b"));
    // ("Play only its sound", "add it to my playlist", "send it to Max": not by opening it.)
    static ELSE: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:download|herunter\w*|runter\w*|audio|mp3|playlist|queue|sonora|spotify|whatsapp|discord|mail|to (?:mom|mum|dad|everyone|them|him|her)|an (?:mama|papa|alle)|price|preis|cheaper|when|whenever|every|wenn|jeden)\b"));
    static TO_SOMEBODY: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:send|share|schick|sende)\b"));
    let (link, words) = split(text)?;
    let act = |tool, args| Some(Route { tool, args, mode: Mode::Act });
    if ELSE.is_match(&words) || words.split(' ').count() > 14 {
        return None;
    }
    if LATER.is_match(&words) {
        return act(crate::read_later::TOOL, json!({ "action": "save", "url": link }));
    }
    if !words.is_empty() && !ORDER.is_match(&words) {
        return None;
    }
    if TV.is_match(&words) {
        return act(crate::tv::TOOL, json!({ "action": "watch", "link": link }));
    }
    if PHONE.is_match(&words) {
        return act("beam_to_device", json!({ "content": link, "target": crate::phone_sound::meant(&words) }));
    }
    // ("Send it to Max": his reader's.)
    (!TO_SOMEBODY.is_match(&words)).then(|| Route { tool: "open_website", args: json!({ "platform_or_url": link }), mode: Mode::Act })
}

/// Title and description of a video of YouTube's, out of its page (whose readable text is only its menus).
pub fn video_told(page: &str) -> Option<String> {
    let said = |key: &str| {
        let from = page.split_once(&format!("\"{key}\":"))?.1;
        serde_json::Deserializer::from_str(from).into_iter::<String>().next()?.ok().filter(|t| !t.trim().is_empty())
    };
    let about = page.split_once("\"videoDetails\":").map_or(page, |(_, rest)| rest);
    let title = about.split_once("\"title\":").and_then(|(_, rest)| serde_json::Deserializer::from_str(rest).into_iter::<String>().next()?.ok())?;
    let description: String = said("shortDescription").unwrap_or_default().chars().take(3000).collect();
    Some(format!("A YouTube video. Title: {title}\nBy: {}\nDescription: {description}", said("author").unwrap_or_default()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIDEO: &str = "https://youtu.be/dQw4w9WgXcQ?is=AbCdEf";

    fn goes(said: &str) -> Option<(&'static str, serde_json::Value)> {
        crate::brain::before_the_sound(said).or_else(|| crate::features::route_text(said).map(|r| (r.tool, r.args)))
    }

    #[test]
    fn a_link_goes_where_he_says() {
        let tv = Some((crate::tv::TOOL, json!({ "action": "watch", "link": VIDEO })));
        for said in ["Play this video on my tv", "Play this on my TV", "play", "Show me this on the television,", "Can you put this on the TV", "Spiel das auf dem Fernseher", "On the TV:"] {
            let said = if said == "play" { format!("play {VIDEO} on the tv") } else { format!("{said} {VIDEO}") };
            assert_eq!(goes(&said), tv, "{said}");
            assert!(crate::brain::precision_music_intent(&said).is_none(), "{said}: no song");
        }
        let here = Some(("open_website", json!({ "platform_or_url": VIDEO })));
        for said in [format!("open {VIDEO}"), VIDEO.to_string(), format!("Jay, play {VIDEO}."), format!("Can you open {VIDEO} please?"), format!("öffne {VIDEO}")] {
            assert_eq!(goes(&said), here, "{said}");
        }
        assert_eq!(goes(&format!("send {VIDEO} to my phone")).unwrap().0, "beam_to_device");
        assert_eq!(goes(&format!("save {VIDEO} for later")), Some((crate::read_later::TOOL, json!({ "action": "save", "url": VIDEO }))));
        assert_eq!(goes("open www.example.org/Page").unwrap().1["platform_or_url"], "https://www.example.org/Page");
    }

    #[test]
    fn what_asks_for_more_is_left_to_others() {
        assert_eq!(goes(&format!("download {VIDEO}")).unwrap().0, "download_or_extract_media");
        for said in ["send {} to Max", "add {} to my playlist", "tell me when {} gets cheaper", "what is this video about {}", "I saw {} yesterday and it was quite funny I think"] {
            assert!(route(&said.replace("{}", VIDEO)).is_none(), "{said}");
        }
        for said in ["what is this video about {}", "summarize {}", "Worum geht es in {}?", "can you explain {}"] {
            assert_eq!(asked(&said.replace("{}", VIDEO)).as_deref(), Some(VIDEO), "{said}");
        }
        assert!(asked(&format!("open {VIDEO}")).is_none() && split("play something on my tv").is_none());
    }

    #[test]
    fn a_video_is_told_from_its_page() {
        let page = r#"<script>var x={"videoDetails":{"videoId":"abc","title":"How \"glass\" is made","shortDescription":"Sand.\nHeat.","author":"Max Mustermann"}}</script>"#;
        assert_eq!(video_told(page).unwrap(), "A YouTube video. Title: How \"glass\" is made\nBy: Max Mustermann\nDescription: Sand.\nHeat.");
        assert!(video_told("<html></html>").is_none());
    }
}
