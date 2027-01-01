//! The look-and-feel features Sir chose one by one on 2026-11-12, as he asks for them: the
//! phrases that switch them (`command`, part of the fast path's `configure_interface`
//! arguments), the ones that are not settings but requests of the moment (`apply`: subtitles,
//! lyrics, tonight's night mode, "what did I miss?", the voice set-up) and what he says to each
//! (`spoken`). The settings themselves live in `InterfaceSettings`; what each feature draws and
//! does lives in its own module.

use chrono::{NaiveDateTime, Timelike};
use crate::pattern::Regex;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{LazyLock, Mutex};

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn flag(args: &Value, key: &str) -> Option<bool> {
    args.get(key).and_then(Value::as_bool)
}

// ------------------------------------------------------------------------------ phrases ----

/// A switch of the interface as Sir names it: its `configure_interface` key, the words that
/// name it, and the words that mean "off" for it on top of the general ones.
struct Switch {
    key: &'static str,
    names: &'static str,
}

/// (Names are alternations inside one group; the longest first where one contains another.)
const SWITCHES: [Switch; 11] = [
    Switch { key: "calm_hud", names: r"calm\s+mode|calm\s+hud|quiet\s+hud|ruhiger\s+modus|ruhemodus" },
    Switch { key: "live_words", names: r"live\s+words|live\s+captions?|live\s+transcript|my\s+words\s+(?:while|as)\s+i\s+(?:speak|talk)|live\s+mitschrift" },
    Switch { key: "startup_sequence", names: r"start\s*-?\s*up\s+sequence|boot\s+sequence|power\s*-?\s*up\s+sequence|startsequenz" },
    Switch { key: "idle_screen", names: r"idle\s+screen|calm\s+screen|screen\s*saver|ruhebildschirm" },
    Switch { key: "night_mode", names: r"automatic\s+night\s+mode|night\s+mode\s+by\s+the\s+clock|automatischer\s+nachtmodus" },
    Switch { key: "night_now", names: r"night\s+mode|quiet\s+mode|nachtmodus|leisemodus" },
    Switch { key: "edge_light", names: r"edge\s+lights?|edge\s+glow|screen\s+edge\s+lights?|randlicht" },
    Switch { key: "music_visuals", names: r"music\s+visuals?|music\s+visuali[sz]er|visuali[sz]er|musikvisualisierung" },
    Switch { key: "mini_strip", names: r"mini\s+mode|mini\s+strip|mini\s+bar|minimodus" },
    Switch { key: "desktop_background", names: r"live\s+desktop(?:\s+background)?|desktop\s+background|live\s+wallpaper|live\s+hintergrund" },
    Switch { key: "subtitles", names: r"live\s+subtitles|subtitles|untertitel" },
];

/// "turn on night mode", "night mode off", "mini mode", "schalte den nachtmodus aus".
static SWITCH: LazyLock<Regex> = LazyLock::new(|| {
    let names: Vec<String> = SWITCHES.iter().map(|s| format!("(?P<{}>{})", s.key, s.names)).collect();
    Regex::new(&format!(
        r"^(?:(?:please\s+)?(?:turn|switch|put|go\s+(?:in)?to|enter|start|begin|open|show|use|give\s+me|schalte?|mach|starte?|aktiviere?)\s+)?(?P<pre>on|off|an|aus|enable|disable|deaktiviere?|stop|leave|end|exit|close|hide|no|without|skip)?\s*(?:the\s+|your\s+|my\s+|a\s+|den\s+|die\s+|das\s+|deinen?\s+)?(?:{})(?:\s+(?P<post>on|off|an|aus|ein|again|please|now))?$",
        names.join("|")
    ))
    .expect("valid switch regex")
});

/// Phrases that are not "<switch> on/off": each (pattern, arguments).
static PHRASES: LazyLock<Vec<(Regex, Value)>> = LazyLock::new(|| {
    let p = |pattern: &str, args: Value| (Regex::new(pattern).expect("valid phrase regex"), args);
    vec![
        // Calm or dense.
        // ("Show everything" brought every panel back while panels could be hidden: what steps
        // back today is the readouts.)
        p(r"^(?:show\s+(?:me\s+)?(?:all\s+(?:the\s+)?readouts|the\s+readouts|everything|all\s+(?:the\s+)?panels)(?:\s+again)?|dense\s+(?:mode|hud)|busy\s+(?:mode|hud)|zeig\s+(?:mir\s+)?(?:alle\s+)?anzeigen)$", json!({"calm_hud": false})),
        p(r"^(?:hide\s+the\s+readouts|calm\s+(?:the\s+hud|down\s+the\s+hud|it\s+down)|less\s+on\s+(?:the\s+)?screen|blende?\s+die\s+anzeigen\s+aus|anzeigen\s+ausblenden|weniger\s+auf\s+dem\s+bildschirm)$", json!({"calm_hud": true})),
        p(r"^(?:stop\s+showing\s+my\s+words|don'?t\s+show\s+my\s+words|zeig\s+meine\s+worte\s+nicht(?:\s+mehr)?(?:\s+an)?|meine\s+worte\s+nicht\s+(?:mehr\s+)?(?:an)?zeigen)$", json!({"live_words": false})),
        p(r"^(?:show\s+(?:me\s+)?my\s+words(?:\s+(?:while|as)\s+i\s+(?:speak|talk))?|zeig\s+(?:mir\s+)?meine\s+worte(?:\s+(?:beim\s+sprechen|während\s+ich\s+(?:spreche|rede)))?)$", json!({"live_words": true})),
        // Night.
        p(r"^(?:day\s+mode|it'?s\s+(?:day|morning)|tagmodus)$", json!({"night_now": false})),
        p(r"^(?:never\s+(?:use|go\s+(?:in)?to)\s+night\s+mode|no\s+night\s+mode\s+by\s+(?:yourself|itself)|nie(?:mals)?\s+(?:von\s+(?:selbst|allein)\s+)?(?:in\s+den\s+)?nachtmodus|kein(?:en)?\s+nachtmodus\s+von\s+(?:selbst|allein))$", json!({"night_mode": false})),
        // Music.
        p(r"^(?:(?:move|dance|pulse)\s+(?:with|to)\s+the\s+music|(?:beweg|bewege|tanz|tanze|pulsiere?)\s+(?:dich\s+)?(?:mit|zu)\s+der\s+musik)$", json!({"music_visuals": true})),
        p(r"^(?:(?:stop|don'?t)\s+(?:moving|dancing|pulsing|move|dance|pulse)\s+(?:with|to)\s+the\s+music|(?:beweg|bewege|tanz|tanze)\s+(?:dich\s+)?nicht\s+(?:mehr\s+)?(?:mit|zu)\s+der\s+musik|h(?:ö|oe)r\s+auf\s+(?:dich\s+)?(?:mit|zu)\s+der\s+musik\s+zu\s+(?:bewegen|tanzen))$", json!({"music_visuals": false})),
        // Mini mode and the desktop.
        p(r"^(?:go\s+mini|shrink\s+to\s+(?:a|the)\s+strip|(?:werde?|mach\s+dich)\s+(?:klein|mini)|schrumpfe?\s+zur\s+leiste)$", json!({"mini_strip": true})),
        // (The background on every monitor or on one comes first: "background on all monitors"
        // is more than "background on".)
        p(
            r"^(?:(?:(?:put|show|throw|have|use|be)\s+)?(?:the\s+|your\s+|my\s+|your\s+live\s+|the\s+live\s+)?(?:desktop\s+)?(?:background|wallpaper)\s+(?:on|across|over|onto)\s+(?:all|every|each|all\s+(?:of\s+)?(?:the|my)|all\s+(?:two|three|four))\s+(?:monitors?|screens?|displays?)|(?:be\s+my\s+)?background\s+everywhere|(?:den\s+)?hintergrund\s+auf\s+(?:allen|alle|jedem)\s+(?:monitoren?|bildschirmen?|monitor|bildschirm))$",
            json!({"desktop_background": true, "background_all_monitors": true}),
        ),
        p(
            r"^(?:(?:(?:put|show|have|use|be)\s+)?(?:the\s+|your\s+|my\s+)?(?:desktop\s+)?(?:background|wallpaper)\s+(?:only\s+)?on\s+(?:one|the\s+main|my\s+main|the\s+first|my\s+first|the\s+primary|just\s+one|only\s+one)\s+(?:monitor|screen|display)(?:\s+only)?|(?:den\s+)?hintergrund\s+nur\s+auf\s+(?:einem|dem\s+ersten|meinem\s+ersten|dem\s+haupt)\s*(?:monitor|bildschirm))$",
            json!({"background_all_monitors": false}),
        ),
        p(
            r"^(?:(?:be|become)\s+(?:only\s+|just\s+)?my\s+(?:desktop\s+|pc\s+)?(?:background|wallpaper)|background\s+mode(?:\s+on)?|(?:go|get|move)\s+(?:back\s+)?(?:in)?to\s+the\s+background|live\s+in\s+the\s+background|(?:sei|werde?)\s+(?:nur\s+)?mein\s+(?:desktop\s*)?hintergrund(?:bild)?|hintergrundmodus(?:\s+an)?|geh\s+(?:wieder\s+)?in\s+den\s+hintergrund)$",
            json!({"desktop_background": true}),
        ),
        p(
            r"^(?:(?:stop\s+being|leave)\s+(?:my\s+|the\s+)(?:desktop\s+)?(?:background|wallpaper)|background\s+mode\s+off|board\s+mode|window\s+mode|be\s+a\s+window\s+again|(?:come\s+)?back\s+(?:to|as)\s+(?:the|a)\s+(?:board\s+)?window|come\s+out\s+of\s+the\s+background|sei\s+nicht\s+mehr\s+mein\s+(?:desktop\s*)?hintergrund(?:bild)?|verlass\s+(?:meinen|den)\s+(?:desktop\s*)?hintergrund|hintergrundmodus\s+aus|komm\s+aus\s+dem\s+hintergrund|sei\s+wieder\s+ein\s+fenster)$",
            json!({"desktop_background": false}),
        ),
        // His windows on call: all of them in front of the other programs' windows.
        p(
            r"^(?:(?:show|bring|get|give)\s+(?:me\s+)?(?:all\s+)?(?:of\s+)?your\s+windows(?:\s+(?:to\s+the\s+front|forward|up|back|here))?|your\s+windows\s+to\s+the\s+front|windows\s+to\s+the\s+front|(?:zeig|hol|bring)\s+(?:mir\s+)?(?:alle\s+)?deine\s+fenster(?:\s+(?:nach\s+vorne?|her|hervor))?|deine\s+fenster\s+nach\s+vorne?)$",
            json!({"windows_on_call": true}),
        ),
        // Subtitles.
        p(r"^(?:(?:caption|subtitle)\s+(?:this|that|it|the\s+video|the\s+stream|the\s+call)|untertitel\s+(?:für\s+)?(?:das|dieses\s+video|das\s+video|den\s+stream|den\s+anruf)|untertitle\s+das)$", json!({"subtitles": true})),
        p(r"^(?:translate\s+(?:the\s+)?subtitles|(?:english\s+subtitles|subtitles\s+in\s+english)|translated\s+subtitles|(?:caption|subtitle)\s+(?:this|that|it)\s+in\s+english|untertitel\s+auf\s+englisch)$", json!({"subtitles": true, "subtitles_translate": true})),
        p(r"^(?:stop\s+translating(?:\s+the\s+subtitles)?|subtitles\s+in\s+the\s+original|original\s+subtitles|h(?:ö|oe)r\s+auf\s+zu\s+(?:ü|ue)bersetzen|nicht\s+mehr\s+(?:ü|ue)bersetzen|untertitel\s+im\s+original|originale?\s+untertitel)$", json!({"subtitles": true, "subtitles_translate": false})),
        // Lyrics.
        p(r"^(?:(?:show|display|give)\s+(?:me\s+)?(?:the\s+)?lyrics|lyrics(?:\s+on|\s+please)?|(?:turn|switch|put)\s+(?:the\s+)?lyrics\s+on|(?:turn|switch|put)\s+on\s+(?:the\s+)?lyrics|what\s+are\s+the\s+(?:lyrics|words)(?:\s+(?:of|to|for)\s+(?:this|the|that)\s+song)?|sing\s+along|zeig\s+(?:mir\s+)?(?:den\s+)?(?:songtext|liedtext))$", json!({"lyrics": true})),
        p(r"^(?:(?:hide|stop|close|remove)\s+(?:the\s+)?lyrics|lyrics\s+off|(?:turn|switch)\s+(?:the\s+)?lyrics\s+off|(?:turn|switch)\s+off\s+(?:the\s+)?lyrics|no\s+(?:more\s+)?lyrics|(?:songtext|liedtext)\s+(?:aus|weg|ausblenden)|kein(?:en)?\s+(?:songtext|liedtext)(?:\s+mehr)?)$", json!({"lyrics": false})),
        // What he showed while Sir was not looking.
        p(r"^(?:what\s+did\s+i\s+miss|did\s+i\s+miss\s+(?:anything|something)|(?:show|open)\s+(?:me\s+)?(?:my\s+|the\s+)?(?:notifications|notification\s+history|missed\s+notifications)|was\s+habe\s+ich\s+verpasst)$", json!({"missed": true})),
        // His voice.
        p(r"^(?:l(?:ea|e|a)r?n(?:e)?\s+(?:to\s+know\s+)?my\s+voice|(?:start\s+|run\s+|open\s+)?(?:the\s+)?voice\s+set\s*-?\s*up|calibrate\s+(?:to\s+)?my\s+voice|tune\s+(?:in\s+)?to\s+my\s+voice|lerne?\s+meine\s+stimme(?:\s+kennen)?)$", json!({"voice_setup": true})),
        p(r"^(?:only\s+(?:obey|listen\s+to|answer(?:\s+to)?)\s+me|(?:obey|listen\s+to)\s+(?:only\s+)?(?:me|my\s+voice)\s+(?:only|alone)|listen\s+only\s+to\s+(?:me|my\s+voice)|voice\s+lock(?:\s+on)?|h(?:ö|oe)r\s+nur\s+auf\s+mich)$", json!({"voice_lock": true})),
        p(r"^(?:obey\s+(?:everyone|everybody|anyone)|listen\s+to\s+(?:everyone|everybody|anyone)(?:\s+again)?|voice\s+lock\s+off|h(?:ö|oe)r\s+auf\s+alle)$", json!({"voice_lock": false})),
        // Everything in one place.
        p(r"^(?:(?:open|show)\s+(?:me\s+)?(?:the\s+|your\s+|all\s+)?settings(?:\s+panel)?|settings|einstellungen(?:\s+(?:öffnen|zeigen))?)$", json!({"settings_panel": true})),
        // His pictures and videos behind the board, chosen by hand: the background window, and
        // the media gone again. (Sir, 2026-11-21: "a window where i can set my background".)
        p(
            r"^(?:(?:open|show)\s+(?:me\s+)?(?:the\s+|my\s+|your\s+)?backgrounds?\s+(?:window|settings|menu)|backgrounds?\s+(?:window|settings)|(?:how\s+(?:can|do)\s+i\s+|i\s+(?:want|would\s+like)\s+to\s+|let\s+me\s+|can\s+i\s+)?(?:set|change|pick|choose)\s+(?:a\s+(?:new\s+)?|the\s+|my\s+|your\s+)?(?:desktop\s+)?(?:background|wallpaper)|(?:ändere?|wechsle?)\s+(?:den\s+|meinen\s+|deinen\s+)?hintergrund|hintergrund\s*-?\s*(?:fenster|einstellungen)|hintergrund\s+ändern)$",
            json!({"background_window": true}),
        ),
        // His protocols, each changed by hand: the protocol window. (Sir, 2026-11-21.)
        p(
            r"^(?:(?:open|show)\s+(?:me\s+)?(?:the\s+|my\s+|your\s+)?protocols?\s+(?:window|editor|settings|menu)|protocols?\s+(?:window|editor)|(?:open|edit|change|set\s+up|manage)\s+(?:my\s+|the\s+|your\s+)?protocols|öffne\s+(?:die\s+|deine\s+|meine\s+)?protokolle|(?:make|create|set\s+up)\s+(?:a\s+)?(?:new\s+)?protocol|(?:öffne|zeig)\s+(?:mir\s+)?(?:das\s+)?protokoll\s*-?\s*fenster|protokoll\s*-?\s*fenster)$",
            json!({"protocol_window": true}),
        ),
        // His keys in every program: the Hotkeys window.
        p(
            r"^(?:(?:open|show)\s+(?:me\s+)?(?:(?:your|my)\s+(?:hot\s*-?\s*keys?|global\s+keys|key\s*-?\s*bind(?:ing)?s|keys)(?:\s+(?:window|settings|menu))?|(?:the\s+)?(?:hot\s*-?\s*keys?|global\s+keys|key\s*-?\s*bind(?:ing)?s|keys)\s+(?:window|settings|menu)|(?:the\s+|all\s+)?global\s+keys)|(?:hot\s*-?\s*keys?|key\s*-?\s*bind(?:ing)?s)\s+(?:window|settings)|(?:change|set|pick|choose|give\s+me|make)\s+(?:a\s+|the\s+|my\s+)?(?:new\s+)?(?:mute|microphone|mic)\s+(?:hot\s*)?key|(?:change|edit)\s+(?:the\s+|your\s+|my\s+)?(?:hot\s*-?\s*keys?|global\s+keys|key\s*-?\s*bind(?:ing)?s|keys)|(?:öffne|zeig)\s+(?:mir\s+)?(?:(?:deine|meine)\s+(?:hotkeys?|tastenkürzel)|(?:das\s+)?hotkey\s*-?\s*fenster)|hotkey\s*-?\s*fenster|(?:ändere?|leg)\s+(?:die\s+|meine\s+)?(?:stumm|mikro(?:fon)?)\s*-?\s*taste(?:\s+fest)?)$",
            json!({"hotkeys_window": true}),
        ),
        // What is being said, beside the corner orb or not. (Sir, 2026-11-14.)
        p(
            r"^(?:show\s+(?:me\s+)?(?:the\s+)?(?:words|text|info(?:rmation)?(?:\s+window)?)\s+(?:beside|next\s+to|by|at)\s+(?:the\s+|your\s+)?orb|(?:corner\s+)?orb\s+(?:words|text|info(?:rmation)?)\s+on|(?:the\s+)?info(?:rmation)?\s+window\s+on|zeig\s+(?:mir\s+)?(?:den\s+)?text\s+neben\s+(?:der\s+kugel|dem\s+orb))$",
            json!({"orb_words": true}),
        ),
        p(
            r"^(?:hide\s+(?:the\s+)?(?:words|text|info(?:rmation)?(?:\s+window)?)\s+(?:beside|next\s+to|by|at)\s+(?:the\s+|your\s+)?orb|(?:corner\s+)?orb\s+(?:words|text|info(?:rmation)?)\s+off|(?:the\s+)?info(?:rmation)?\s+window\s+off|(?:the\s+)?(?:corner\s+)?orb\s+without\s+(?:the\s+|its\s+)?(?:words|text)|kein(?:en)?\s+text\s+neben\s+(?:der\s+kugel|dem\s+orb))$",
            json!({"orb_words": false}),
        ),
        // The song beside the core, there or not (Sir, 2026-11-21; Whisper heard "the null
        // playing" and "the now playing tab").
        p(
            r"^(?:(?:dont|do\s+not|never)\s+(?:show|display)|hide|remove|disable|close|get\s+rid\s+of|take\s+away|turn\s+off|switch\s+off|i\s+dont\s+(?:want|need)(?:\s+to\s+see)?)\s+(?:me\s+)?(?:the\s+|your\s+|that\s+|this\s+)?(?:(?:now|null|know)\s+playing(?:\s+(?:widget|window|tab|panel|section|box|card|display|thing|time|info))?|(?:music|song)\s+(?:widget|panel|section|box|card))(?:\s+(?:anymore|any\s+more|(?:beside|next\s+to)\s+(?:the\s+|your\s+)?(?:orb|core)))?$|^(?:the\s+)?(?:now|null|know)\s+playing(?:\s+(?:widget|window|tab|panel))?\s+(?:off|aus)$|^no\s+(?:more\s+)?(?:now|null)\s+playing(?:\s+(?:widget|window|tab|panel))?$",
            json!({"now_playing": false}),
        ),
        p(
            r"^(?:show|display|bring\s+back|turn\s+on|switch\s+on|enable)\s+(?:me\s+)?(?:the\s+|your\s+)?(?:(?:now|null|know)\s+playing(?:\s+(?:widget|window|tab|panel|section|box|card|display))?|(?:music|song)\s+(?:widget|panel|section|box|card))(?:\s+again)?(?:\s+(?:beside|next\s+to)\s+(?:the\s+|your\s+)?(?:orb|core))?$|^(?:the\s+)?(?:now|null|know)\s+playing(?:\s+(?:widget|window|tab|panel))?\s+(?:back\s+)?(?:on|an)$",
            json!({"now_playing": true}),
        ),
        // The clock on the desktop: there or not, its seconds, twelve hours or twenty-four, its date.
        p(r"^(?:(?:show|give)\s+(?:me\s+)?(?:a|the|your)\s+clock|(?:show|put)\s+(?:a|the)\s+clock\s+on\s+(?:the|my)\s+(?:desktop|screen|background)|(?:desktop\s+)?clock\s+on|zeig\s+(?:mir\s+)?(?:eine|die)\s+uhr|uhr\s+an)$", json!({"desk_clock": true})),
        p(r"^(?:(?:hide|remove)\s+the\s+clock|(?:desktop\s+)?clock\s+off|no\s+clock|blende?\s+die\s+uhr\s+aus|uhr\s+aus|keine\s+uhr)$", json!({"desk_clock": false})),
        p(r"^(?:(?:(?:show|give)\s+(?:me\s+)?)?(?:(?:a|the|your)\s+)?(?:desktop\s+)?clock\s+with\s+(?:the\s+)?seconds|show\s+(?:me\s+)?the\s+seconds|show\s+(?:me\s+)?(?:the\s+)?seconds\s+on\s+(?:your(?:\s+desktop)?|the\s+desktop)\s+clock|(?:(?:desktop\s+)?clock\s+)?seconds\s+on|(?:zeig\s+(?:mir\s+)?(?:eine|die)\s+)?uhr\s+mit\s+sekunden|sekunden\s+an)$", json!({"desk_clock_seconds": true})),
        p(r"^(?:(?:(?:show|give)\s+(?:me\s+)?)?(?:(?:a|the|your)\s+)?(?:desktop\s+)?clock\s+without\s+(?:the\s+)?seconds|hide\s+the\s+seconds(?:\s+on\s+(?:your(?:\s+desktop)?|the\s+desktop)\s+clock)?|no\s+seconds|(?:(?:desktop\s+)?clock\s+)?seconds\s+off|(?:zeig\s+(?:mir\s+)?(?:eine|die)\s+)?uhr\s+ohne\s+sekunden|sekunden\s+aus)$", json!({"desk_clock_seconds": false})),
        p(r"^(?:(?:a\s+|the\s+)?(?:12|twelve)\s*-?\s*hour\s+clock|(?:the\s+)?clock\s+in\s+(?:12|twelve)\s+hours|am\s*pm\s+clock|(?:12|zw(?:ö|oe)lf)\s*-?\s*stunden\s*-?\s*uhr)$", json!({"desk_clock_12h": true})),
        p(r"^(?:(?:a\s+|the\s+)?(?:24|twenty\s*-?\s*four)\s*-?\s*hour\s+clock|(?:the\s+)?clock\s+in\s+(?:24|twenty\s*-?\s*four)\s+hours|24\s*-?\s*stunden\s*-?\s*uhr)$", json!({"desk_clock_12h": false})),
        p(r"^(?:(?:show\s+(?:me\s+)?)?the\s+date\s+(?:under|with|on|by)\s+the\s+clock|(?:the\s+)?clock\s+with\s+(?:the\s+)?date|(?:clock\s+)?date\s+on|uhr\s+mit\s+datum|datum\s+an)$", json!({"desk_clock_date": true})),
        p(r"^(?:hide\s+the\s+date|(?:the\s+)?clock\s+without\s+(?:the\s+)?date|no\s+date|(?:clock\s+)?date\s+off|uhr\s+ohne\s+datum|datum\s+aus)$", json!({"desk_clock_date": false})),
        // What comes next stands beside the emblem only when he is asked.
        p(
            r"^(?:what(?:'?s|\s+s|\s+is|\s+comes)\s+(?:up\s+)?next(?:\s+(?:today|for\s+me|on\s+my\s+(?:day|schedule)))?|what\s+do\s+i\s+have\s+next|show\s+(?:me\s+)?what(?:'?s|\s+s|\s+is|\s+comes)\s+next|was\s+(?:kommt|steht)\s+als\s+n(?:ä|ae)chstes(?:\s+an)?|was\s+steht\s+an)$",
            json!({"next_now": true}),
        ),
        // The corner orb's size.
        p(r"^(?:(?:make\s+)?(?:the\s+|your\s+)?corner\s+orb\s+(?:bigger|larger)|(?:a\s+)?(?:bigger|larger)\s+corner\s+orb)$", json!({"corner_orb_size": "bigger"})),
        p(r"^(?:(?:make\s+)?(?:the\s+|your\s+)?corner\s+orb\s+smaller|(?:a\s+)?smaller\s+corner\s+orb)$", json!({"corner_orb_size": "smaller"})),
        p(r"^(?:(?:the\s+|your\s+)?corner\s+orb\s+(?:size\s+)?(?:normal|back\s+to\s+normal)|reset\s+(?:the\s+|your\s+)?corner\s+orb(?:\s+size)?)$", json!({"corner_orb_size": "normal"})),
        // The corner orb there or not, and only while he speaks (Sir, 2026-11-26: "make the
        // corner orb only show when JAI is actually talking and not for the short commands").
        p(
            r"^(?:(?:make|let)\s+(?:the\s+|your\s+)?corner\s+orb\s+only\s+(?:show(?:\s+up)?|come\s+out|appear)|only\s+(?:show|bring\s+out)\s+(?:the\s+|your\s+)?corner\s+orb|(?:show\s+)?(?:the\s+|your\s+)?corner\s+orb\s+only)\s+(?:when|while|if)\s+(?:you(?:'?re|\s+are)?|jai\s+is|he(?:'?s|\s+is)?)\s+(?:actually\s+|really\s+)?(?:talking|speaking|talk|speak|talks|speaks)\b.*$|^zeig\s+(?:die\s+)?(?:eck\s*kugel|kugel\s+in\s+der\s+ecke)\s+nur,?\s+(?:wenn|während)\s+du\s+(?:sprichst|redest).*$",
            json!({"corner_orb": true, "corner_orb_speaking_only": true}),
        ),
        p(
            r"^(?:show\s+(?:the\s+|your\s+)?corner\s+orb\s+(?:for\s+everything|always|every\s+time|whenever\s+you\s+(?:work|do\s+something))(?:\s+again)?|(?:the\s+)?corner\s+orb\s+for\s+everything(?:\s+again)?)$",
            json!({"corner_orb": true, "corner_orb_speaking_only": false}),
        ),
        p(
            r"^(?:(?:(?:turn|switch)\s+off|disable|hide|remove|get\s+rid\s+of|no(?:\s+more)?|i\s+dont\s+(?:want|need))\s+(?:the\s+|your\s+|that\s+)?corner\s+orb(?:\s+(?:anymore|any\s+more))?|(?:the\s+)?corner\s+orb\s+(?:off|aus)|(?:keine|schalte?\s+die)\s+(?:eck\s*kugel|kugel\s+in\s+der\s+ecke)(?:\s+aus)?(?:\s+mehr)?)$",
            json!({"corner_orb": false}),
        ),
        p(r"^(?:(?:(?:turn|switch)\s+on|enable|bring\s+back)\s+(?:the\s+|your\s+)?corner\s+orb(?:\s+again)?|(?:the\s+)?corner\s+orb\s+(?:back\s+)?(?:on|an))$", json!({"corner_orb": true})),
        // The desktop's colours follow his theme, or are Sir's own again (Sir, 2026-12-12).
        p(
            r"^(?:(?:make|let|have)\s+(?:plasma|kde|(?:the\s+|my\s+)?(?:whole\s+)?(?:desktop|system))\s+(?:follow|match|wear|take|use)\s+your\s+(?:theme|colou?rs?|look)|(?:colou?r|theme|paint)\s+(?:plasma|kde|(?:the\s+|my\s+)?(?:whole\s+)?(?:desktop|system))\s+(?:like\s+you|in\s+your\s+colou?rs?|with\s+your\s+(?:theme|colou?rs?))|(?:f(?:ä|ae)rbe?|tauche?)\s+(?:plasma|kde|(?:den\s+|meinen\s+)?(?:ganzen\s+)?desktop)\s+in\s+deine(?:n)?\s+farben|passe?\s+(?:plasma|kde|(?:den\s+|meinen\s+)?(?:ganzen\s+)?desktop)\s+an\s+dein(?:e|en)?\s+(?:theme|farben|design)\s+an)$",
            json!({"plasma_colours": true}),
        ),
        p(
            r"^(?:give\s+(?:plasma|kde|(?:the\s+|my\s+)?desktop)\s+(?:its|their)\s+(?:own\s+)?colou?rs?\s+back|(?:stop|quit)\s+(?:theming|colou?ring|painting)\s+(?:plasma|kde|(?:the\s+|my\s+)?desktop)|(?:leave|keep)\s+(?:plasma|kde|(?:the\s+|my\s+)?desktop)(?:'?s)?\s+colou?rs?\s+(?:alone|as\s+they\s+(?:are|were))|(?:don'?t|do\s+not)\s+(?:theme|colou?r|paint)\s+(?:plasma|kde|(?:the\s+|my\s+)?desktop)(?:\s+(?:anymore|any\s+more))?|gib\s+(?:plasma|kde|(?:dem\s+|meinem\s+)?desktop)\s+(?:seine|die)\s+(?:eigenen\s+|alten\s+)?farben\s+zur(?:ü|ue)ck|lass\s+(?:die\s+farben\s+(?:von\s+plasma|von\s+kde|(?:des|meines)\s+desktops)|(?:plasmas|kdes)\s+farben)\s+in\s+ruhe)$",
            json!({"plasma_colours": false}),
        ),
        // Starting with the microphone off, or listening (Sir, 2026-11-26).
        p(
            r"^(?:(?:always\s+)?start\s+(?:up\s+)?(?:muted|with\s+(?:the\s+|your\s+)?(?:microphone|mic)\s+(?:off|muted))(?:\s+from\s+now\s+on)?|starte?\s+(?:immer\s+)?(?:stumm|mit\s+(?:dem\s+)?mikro(?:fon)?\s+aus))$",
            json!({"start_muted": true}),
        ),
        p(
            r"^(?:(?:dont|do\s+not|never)\s+start\s+(?:up\s+)?muted|start\s+(?:up\s+)?(?:unmuted|listening|with\s+(?:the\s+|your\s+)?(?:microphone|mic)\s+on)|starte?\s+(?:nicht\s+(?:mehr\s+)?stumm|mit\s+(?:dem\s+)?mikro(?:fon)?\s+an))$",
            json!({"start_muted": false}),
        ),
        // Reading the window Sir works in, always (Sir, 2026-12-06), or not.
        p(
            r"^(?:(?:stop|dont|do\s+not|never)\s+(?:watching|reading|looking\s+at)\s+my\s+screen|(?:hör\s+auf|aufhören)\s+(?:meinen\s+)?bildschirm\s+(?:zu\s+)?(?:lesen|beobachten|anzuschauen)|schau\s+nicht\s+(?:mehr\s+)?auf\s+meinen\s+bildschirm)$",
            json!({"screen_sense": false}),
        ),
        p(
            // ("Read my screen" and "look at my screen" are a look now: `intents`.)
            r"^(?:(?:always\s+(?:watch|read)|watch|keep\s+an\s+eye\s+on)\s+my\s+screen(?:\s+again)?|(?:start|keep)\s+(?:watching|reading)\s+my\s+screen|beobachte\s+(?:immer\s+)?meinen\s+bildschirm|(?:lies\s+immer\s+meinen|schau\s+immer\s+auf\s+meinen)\s+bildschirm)$",
            json!({"screen_sense": true}),
        ),
    ]
});

/// Guests are welcome for this many minutes when Sir names no time.
pub const GUEST_MINUTES: u64 = 10;

/// People he may be told to answer to for a while.
const GUEST: &str = r"friends?|guests?|brother|sister|mother|father|mum|mom|dad|parents|family|girlfriend|boyfriend|wife|husband|mates?|buddy|buddies|kumpels?|freund(?:e|en|in)?|g(?:ä|ae)sten?|bruder|schwester|mama|papa";

/// For so long: till the morning.
const NIGHT: &str = r"(?:for\s+)?(?:tonight|this\s+evening|(?:the\s+(?:whole\s+|rest\s+of\s+the\s+)?|all\s+)(?:night|evening)|heute\s+(?:abend|nacht)|den\s+ganzen\s+abend|die\s+ganze\s+nacht)";
/// "Listen to everyone tonight": for so long. (Without an end his lock goes, as with "obey everyone".)
static EVERYONE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"^(?:(?:(?:(?:listen|answer|react)\s+to|obey)\s+(?:every(?:one|body)|any(?:one|body)|my\s+(?:{GUEST}))|answer\s+(?:every(?:one|body)|any(?:one|body)|my\s+(?:friends|guests|mates|buddies)))(?:\s+too|\s+as\s+well)?|h(?:ö|oe)re?\s+(?:auch\s+)?auf\s+alle|antworte\s+(?:allen|meinen\s+(?:freunden|g(?:ä|ae)sten)))\s+(?:(?P<night>{NIGHT})|(?P<until>(?:until|till|til|bis)\s+.+)|(?:for|für)\s+(?P<span>.+))$"
    ))
    .expect("valid guest regex")
});
/// "Guest mode", "let my friend speak", "let Tom talk to you for half an hour": with the voice
/// lock on, he answers to anyone for a while.
static GUESTS: LazyLock<Regex> = LazyLock::new(|| {
    const DOES: &str = r"(?:to\s+)?(?:(?:speak|talk)(?:\s+(?:to|with)\s+you)?|(?:give|tell)\s+you\s+(?:orders|commands|what\s+to\s+do)|command\s+you|use\s+you)(?:\s+too|\s+as\s+well)?";
    Regex::new(&format!(
        r"^(?:guest\s+mode(?:\s+on)?|(?:gast|g(?:ä|ae)ste)\s*modus(?:\s+an)?|(?:mein(?:e|en)?\s+(?:{GUEST})|alle)\s+(?:d(?:ü|ue)rfen|darf|k(?:ö|oe)nnen|kann)\s+(?:auch\s+)?(?:mit\s+dir\s+(?:reden|sprechen)|dir\s+(?:befehle|anweisungen)\s+geben)|h(?:ö|oe)re?\s+(?:auch\s+)?auf\s+meine?n?\s+(?:{GUEST})(?:\s+auch)?|(?:let|allow)\s+(?P<who>my\s+(?:{GUEST})|[a-zäöüß]+)\s+{DOES}|(?:my\s+(?:{GUEST})|every(?:one|body))\s+(?:can|may|(?:is|are)\s+allowed\s+to)\s+{DOES}|(?:you\s+(?:can|may)\s+)?(?:listen|answer)\s+to\s+(?:him|her|them|my\s+(?:{GUEST}))(?:\s+too|\s+as\s+well)?|(?:you\s+(?:can|may)\s+)?answer\s+my\s+(?:friends|guests|mates|buddies)\s+(?:too|as\s+well)|antworte\s+auch\s+(?:allen|meinen\s+(?:freunden|g(?:ä|ae)sten)))(?:\s+(?:(?P<night>{NIGHT})|(?P<until>(?:until|till|til|bis)\s+.+)|(?:for|für)\s+(?P<span>.+)))?$"
    ))
    .expect("valid guest regex")
});

/// Till five in the morning, in whole hours, twelve at the most.
fn till_morning(hour: u64) -> u64 {
    let left = (29 - hour) % 24;
    if left == 0 { 12 * 60 } else { left.min(12) * 60 }
}
static GUESTS_OFF: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:guest\s+mode\s+off|end\s+guest\s+mode|no\s+more\s+guests|(?:stop\s+answering|(?:dont|do\s+not)\s+answer)\s+my\s+(?:friends|guests|mates|buddies)(?:\s+any\s?more)?|(?:only|just)\s+me\s+again|gastmodus\s+aus|keine\s+g(?:ä|ae)ste\s+mehr|nur\s+(?:noch\s+)?ich\s+wieder|wieder\s+nur\s+ich)$").expect("valid guest regex"));
/// The same in German: "lass meinen Bruder sprechen", "du darfst auch auf sie hören".
static GUESTS_DE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"^(?:(?:lass|lasse)\s+(?P<who>mein(?:e|en)?\s+(?:{GUEST})|[a-zäöüß]+)\s+(?:auch\s+)?(?:mit\s+dir\s+)?(?:sprechen|reden)|(?:du\s+(?:kannst|darfst)\s+)?(?:auch\s+)?auf\s+(?:ihn|sie|mein(?:e|en)?\s+(?:{GUEST}))\s+h(?:ö|oe)ren)$"
    ))
    .expect("valid guest regex")
});

/// The request for guests in `s`, as arguments: on with its minutes, or off.
fn guest_command(s: &str) -> Option<Value> {
    // ("Hör heute Abend auf alle", "alle dürfen heute Abend mit dir reden".)
    static SPAN_FIRST: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(h(?:ö|oe)re?|antworte|.{4,40}\s(?:d(?:ü|ue)rfen|darf|k(?:ö|oe)nnen|kann))\s+(heute\s+(?:abend|nacht)|bis\s+\S+|den\s+ganzen\s+abend)\s+(.+)$").expect("valid guest regex"));
    let s = &*SPAN_FIRST.replace(s, "$1 $3 $2");
    if GUESTS_OFF.is_match(s) {
        return Some(json!({"voice_guest": false}));
    }
    if let Some(c) = GUESTS_DE.captures(s) {
        // ("Lass mich sprechen", "lass es reden": no guest.)
        if c.name("who").is_some_and(|who| matches!(who.as_str(), "mich" | "uns" | "es" | "das" | "dich" | "ihn" | "sie")) {
            return None;
        }
        return Some(json!({"voice_guest": true, "voice_guest_minutes": GUEST_MINUTES}));
    }
    let c = EVERYONE.captures(s).or_else(|| GUESTS.captures(s))?;
    // ("Let me speak", "let it talk": no guest.)
    if c.name("who").is_some_and(|who| matches!(who.as_str(), "me" | "us" | "it" | "that" | "this" | "you" | "the" | "a")) {
        return None;
    }
    let now = chrono::Local::now();
    let minutes = if c.name("night").is_some() {
        till_morning(u64::from(chrono::Timelike::hour(&now)))
    } else if let Some(end) = c.name("until") {
        // (Until midnight, not ten minutes with an end at midnight. "Until tomorrow": till seven in the morning.)
        let day = || end.as_str().split_once(' ').and_then(|(_, day)| crate::later::day_ahead(day, 7, now));
        (((crate::later::until(end.as_str(), now).or_else(day)? - now).num_seconds() + 1).max(1) as u64).div_ceil(60).clamp(1, 1440)
    } else {
        match c.name("span") {
            Some(span) => (crate::listening_lock::duration_in(span.as_str())?.as_secs() / 60).clamp(1, 720),
            None => GUEST_MINUTES,
        }
    };
    Some(json!({"voice_guest": true, "voice_guest_minutes": minutes}))
}

/// When he starts by himself: with Windows, at login, when the PC starts.
const START_WHEN: &str = r"(?:with\s+(?:the\s+|my\s+|your\s+)?(?:windows|linux|system|pc|computer)|(?:at|on|upon)\s+(?:the\s+|my\s+|each\s+|every\s+)?(?:system\s+|windows\s+)?(?:start\s*-?\s*up|boot(?:\s*-?\s*up)?|log\s*-?\s*in|sign\s*-?\s*in)|(?:when(?:ever)?|as\s+soon\s+as)\s+(?:(?:the\s+|my\s+)?(?:windows|linux|pc|computer|system)\s+(?:starts?|boots?)(?:\s+up)?|i\s+(?:log|sign)\s+(?:in|on)|i\s+(?:start|boot|turn\s+on)\s+(?:up\s+)?(?:the|my)\s+(?:pc|computer)))";
const START_WHEN_DE: &str = r"(?:mit\s+(?:windows|linux|dem\s+(?:system|pc|computer|rechner))|beim\s+(?:hochfahren|systemstart|booten|anmelden|einloggen|start(?:\s+(?:von\s+windows|des\s+(?:pcs?|computers|rechners|systems)))?))";

/// "Start with Windows", "start automatically", "autostart an".
static START_ON: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"^(?:(?:always|from\s+now\s+on)\s+)?(?:start|launch|run|load)(?:\s+up)?(?:\s+(?:yourself|jai))?(?:\s+automatically(?:\s+{START_WHEN})?|\s+{START_WHEN})(?:\s+(?:from\s+now\s+on|again))?$|^(?:(?:turn|switch)\s+on|enable|activate)\s+(?:the\s+|your\s+)?autostart$|^autostart\s+on$|^(?:starte?|lade?)\s+(?:dich\s+)?(?:(?:immer|ab\s+jetzt|wieder)\s+)?(?:automatisch(?:\s+{START_WHEN_DE})?|{START_WHEN_DE})$|^(?:autostart\s+(?:an|ein)|(?:schalte?|mach)\s+(?:den\s+|deinen\s+)?autostart\s+(?:an|ein)|aktiviere?\s+(?:den\s+|deinen\s+)?autostart)$"
    ))
    .expect("valid start regex")
});
/// "Don't start with Windows any more", "stop yourself from starting at login", "autostart aus".
static START_OFF: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"^(?:(?:don'?t|do\s+not|never)\s+(?:start|launch|run|load)|stop\s+(?:starting|launching|running|loading)|(?:stop|keep)\s+(?:yourself|jai|you)\s+from\s+(?:starting|launching|running|loading))(?:\s+up)?(?:\s+(?:yourself|jai))?(?:\s+automatically(?:\s+{START_WHEN})?|\s+{START_WHEN})(?:\s+(?:any\s*more|again|from\s+now\s+on))?$|^(?:(?:turn|switch)\s+off|disable|deactivate|remove)\s+(?:the\s+|your\s+)?autostart$|^autostart\s+off$|^(?:take|remove)\s+(?:yourself|jai)\s+(?:out\s+of|from)\s+(?:the\s+)?(?:autostart|start\s*-?\s*up)$|^(?:starte?|lade?)\s+(?:dich\s+)?nicht\s+(?:mehr\s+)?(?:automatisch(?:\s+{START_WHEN_DE})?|{START_WHEN_DE})$|^(?:du\s+sollst|jai\s+soll)\s+nicht\s+mehr\s+(?:automatisch|{START_WHEN_DE})\s+starten$|^(?:autostart\s+aus|(?:schalte?|mach)\s+(?:den\s+|deinen\s+)?autostart\s+aus|deaktiviere?\s+(?:den\s+|deinen\s+)?autostart|kein(?:en)?\s+autostart(?:\s+mehr)?|nimm\s+dich\s+aus\s+dem\s+autostart)$"
    ))
    .expect("valid start regex")
});

/// "Start with Windows" (true) or "don't start with Windows any more" (false), in the fast path's
/// normalised words.
pub fn start_order(s: &str) -> Option<bool> {
    if START_OFF.is_match(s) {
        Some(false)
    } else {
        START_ON.is_match(s).then_some(true)
    }
}

/// A request for one of these features as `configure_interface` arguments (`s`: the fast
/// path's normalised phrase).
pub fn command(s: &str) -> Option<Value> {
    let s = s.trim();
    if let Some(args) = guest_command(s) {
        return Some(args);
    }
    if let Some(on) = start_order(s) {
        return Some(json!({"start_with_system": on}));
    }
    if let Some((_, args)) = PHRASES.iter().find(|(pattern, _)| pattern.is_match(s)) {
        // (What comes next is his to say only from a glance at Sir's day that tells it.)
        if args["next_now"] == true && next_now().is_none() {
            return None;
        }
        return Some(args.clone());
    }
    let c = SWITCH.captures(s)?;
    let key = SWITCHES.iter().map(|sw| sw.key).find(|key| c.name(key).is_some())?;
    let word = |name: &str| c.name(name).map(|m| m.as_str());
    let off = |w: &str| matches!(w, "off" | "aus" | "disable" | "deaktivier" | "deaktiviere" | "stop" | "leave" | "end" | "exit" | "close" | "hide" | "no" | "without" | "skip");
    let on = !(word("pre").is_some_and(off) || word("post").is_some_and(off));
    Some(json!({ key: on }))
}

// ---------------------------------------------------------------------- a game in front ----

/// Whether a game (or another program that fills its screen) is in front: the live words and
/// the subtitles pause then, so they cost the game nothing. Looked up at most every 3 s.
pub fn game_in_front() -> bool {
    games_seen().0
}

/// Whether a game is on one of his screens, in front or not (he writes to a friend on the other
/// monitor, the match goes on beside it): what J.A.I. draws and works out on the graphics card
/// gives way to it. (2026-12-23: with the game out of the focus he drew the board 138 times a
/// second, and the game lost a quarter of its frames.)
pub fn game_on_screen() -> bool {
    games_seen().1
}

/// Whether the game he has open is itself in front: not a film, slides or an editor that fill
/// another screen meanwhile.
pub fn plays_in_front() -> bool {
    games_seen().2
}

/// A game (or a full screen) in front, a game on a screen, the open game itself in front.
fn games_seen() -> (bool, bool, bool) {
    // (A scripted session can ask to be looked at as it is with no game in front, while Sir
    // plays on his other monitor: `JAI_DEMO=no-game`.)
    if crate::platform::demo("no-game") {
        return (false, false, false);
    }
    static SEEN: Mutex<Option<(std::time::Instant, (bool, bool, bool))>> = Mutex::new(None);
    let mut seen = lock(&SEEN);
    if let Some((_, games)) = seen.filter(|(at, _)| at.elapsed() < std::time::Duration::from_secs(3)) {
        return games;
    }
    let games = games_now();
    *seen = Some((std::time::Instant::now(), games));
    games
}

// (Without a game among the processes no other window is asked whose it is.)
#[cfg(windows)]
fn games_now() -> (bool, bool, bool) {
    let its = crate::vram_guard::is_game_process;
    let (process, own) = crate::win32::foreground_info().unwrap_or_default();
    let itself = !own && (is_game(&process) || crate::win32::foreground_pid().is_some_and(its));
    let front = itself || (!own && crate::win32::foreground_is_fullscreen() && !is_player(&process));
    let shown = crate::vram_guard::game_now().is_some() && crate::win32_desktop::any_window_of(its);
    // (A full screen of no known program is the game's own where no other window is.)
    (front, front || shown, itself || (front && !shown))
}

/// KDE: a Steam game's window says so in its program id; Minecraft's process is only "java".
#[cfg(not(windows))]
fn games_now() -> (bool, bool, bool) {
    use crate::plasma::{state, Window};
    let game = |w: &Window| [&w.app_id, &w.resource_name].iter().any(|id| id.starts_with("steam_app_")) || is_game(&w.program()) || crate::vram_guard::is_game_process(w.pid);
    let others = |w: &Window| w.pid != std::process::id();
    let active = crate::plasma::active().filter(others);
    let itself = active.as_ref().is_some_and(game);
    let front = itself || active.is_some_and(|w| w.is(state::FULLSCREEN) && !is_player(&w.program()));
    let its: Vec<Window> = if crate::vram_guard::game_now().is_some() { crate::plasma::windows().into_iter().filter(|w| others(w) && game(w)).collect() } else { Vec::new() };
    // (A full screen of no known program is the game's own where no other window is.)
    (front, front || its.iter().any(|w| !w.is(state::MINIMIZED)), itself || (front && its.is_empty()))
}

/// A browser or a media player: full screen, it shows a film, not a game.
pub fn is_player(process: &str) -> bool {
    let p = process.to_lowercase();
    let p = p.trim_end_matches(".exe");
    ["firefox", "chrome", "msedge", "opera", "brave", "vivaldi", "vlc", "mpv", "mpc-hc64", "mpc-hc", "mpc-be64", "wmplayer", "spotify", "sonora", "netflix", "video.ui", "microsoft.media.player", "potplayermini64", "twitch"].contains(&p)
}

/// A game's process (the listed games; a voice chat in front is no game).
pub fn is_game(process: &str) -> bool {
    let p = process.to_lowercase();
    let p = p.trim_end_matches(".exe");
    crate::ears::is_game_or_voice_chat(p) && !["discord", "discordptb", "discordcanary", "teamspeak", "ts3client_win64", "ts3client", "mumble", "guilded"].contains(&p)
}

// ------------------------------------------------------------------- requests of the moment ----

/// The arguments that are requests of the moment, not settings (`interface::configure` names
/// them in its summary; `apply` carries them out).
pub const RUNTIME_KEYS: [(&str, &str); 14] = [
    ("show_board", "the board"),
    ("start_with_system", if cfg!(windows) { "starting with Windows" } else { "starting at login" }),
    ("next_now", "what comes next"),
    ("night_now", "night mode"),
    ("subtitles", "subtitles"),
    ("subtitles_translate", "subtitle translation"),
    ("lyrics", "lyrics"),
    ("missed", "notification history"),
    ("voice_setup", "voice set-up"),
    ("settings_panel", "settings panel"),
    ("windows_on_call", "his windows in front"),
    ("hotkeys_window", "hotkeys window"),
    ("protocol_window", "protocol window"),
    ("background_window", "background window"),
];

/// Arguments that have a phrase and no line in the tool's schema: the model's prompt is full
/// (`brain::tests::the_whole_prompt_fits_the_context_window`), and these are said in words the
/// fast path knows.
#[cfg(test)]
pub const UNLISTED: [&str; 26] = ["start_muted", "screen_sense", "corner_orb", "corner_orb_speaking_only", "plasma_colours","background_media", "background_monitor", "background_mode", "background_interval", "background_sound", "background_dim", "show_board", "background_all_monitors", "windows_on_call", "hotkeys_window", "orb_words", "desk_clock", "desk_clock_seconds", "desk_clock_12h", "desk_clock_date", "next_now", "corner_orb_size", "start_with_system", "now_playing", "protocol_window", "background_window"];

/// How long what comes next stands beside the emblem once Sir asked for it.
const NEXT_SHOWN: std::time::Duration = std::time::Duration::from_secs(10);
/// Until when it stands there. (Sir, 2026-11-14: "I don't want the next thing on my screen".)
static NEXT_UNTIL: Mutex<Option<std::time::Instant>> = Mutex::new(None);

/// Whether what comes next is on show right now ("what's next?").
pub fn next_shown() -> bool {
    lock(&NEXT_UNTIL).is_some_and(|until| std::time::Instant::now() < until)
}

/// What comes next as he says it: the lesson and the appointment of a glance at Sir's day, all
/// still ahead at `now`. None where the glance cannot tell: nothing in it, or a lesson or an
/// appointment in it has begun since and hides the one after it (the model asks the calendar
/// and the timetable).
pub fn next_spoken(glance: &crate::idle_screen::Glance, now: NaiveDateTime) -> Option<String> {
    let known: Vec<_> = [&glance.lesson, &glance.next].into_iter().flatten().collect();
    if known.is_empty() || known.iter().any(|(_, start, _)| *start <= now) {
        return None;
    }
    let ahead: Vec<String> = known.iter().map(|(title, start, place)| crate::idle_screen::next_line(title, *start, place, now).replace("  ·  ", ", ")).collect();
    Some(format!("Next, Sir: {}.", ahead.join("; then ")))
}

/// What comes next, from the last glance at Sir's day while it is fresh.
fn next_now() -> Option<String> {
    next_spoken(&crate::idle_screen::fresh_glance()?, chrono::Local::now().naive_local())
}

/// Tonight's night mode as Sir set it by hand: (on, the morning it lapses).
pub(crate) static NIGHT_OVERRIDE: Mutex<Option<(bool, NaiveDateTime)>> = Mutex::new(None);
/// Live subtitles: wanted, and whether translated into English.
static SUBTITLES: AtomicBool = AtomicBool::new(false);
static SUBTITLES_TRANSLATE: AtomicBool = AtomicBool::new(false);
static LYRICS: AtomicBool = AtomicBool::new(false);
static MISSED: AtomicBool = AtomicBool::new(false);
static VOICE_SETUP: AtomicBool = AtomicBool::new(false);
static SETTINGS_PANEL: AtomicBool = AtomicBool::new(false);

/// Night (quiet hours) runs from this hour to that one; Sir sets them (`interface.quiet_from`).
static NIGHT_FROM: AtomicU32 = AtomicU32::new(22);
static NIGHT_UNTIL: AtomicU32 = AtomicU32::new(7);

pub fn set_quiet_hours(from: u8, until: u8) {
    NIGHT_FROM.store(from as u32, Ordering::Release);
    NIGHT_UNTIL.store(until as u32, Ordering::Release);
}

/// Whether `hour` lies in the quiet hours from `from` to `until` (a span over midnight wraps).
pub fn in_quiet_hours(hour: u32, from: u32, until: u32) -> bool {
    if from <= until { (from..until).contains(&hour) } else { hour >= from || hour < until }
}

/// The next time the clock shows `NIGHT_UNTIL` after `now`.
fn next_morning(now: NaiveDateTime) -> NaiveDateTime {
    let morning = now.date().and_hms_opt(NIGHT_UNTIL.load(Ordering::Acquire), 0, 0).unwrap_or(now);
    if now < morning { morning } else { morning + chrono::Duration::days(1) }
}

/// Whether it is night for him at `now`: by the clock (the quiet hours, 22:00 to 7:00 unless Sir set others) when `by_clock` is on,
/// unless Sir said otherwise for tonight ("night mode off" holds until the morning, "night mode"
/// at noon holds until the next one).
pub fn night_at(now: NaiveDateTime, by_clock: bool) -> bool {
    let mut held = lock(&NIGHT_OVERRIDE);
    if held.is_some_and(|(_, until)| now >= until) {
        *held = None;
    }
    match *held {
        Some((on, _)) => on,
        None => by_clock && in_quiet_hours(now.hour(), NIGHT_FROM.load(Ordering::Acquire), NIGHT_UNTIL.load(Ordering::Acquire)),
    }
}

/// Whether it is night for him now.
pub fn night(by_clock: bool) -> bool {
    night_at(chrono::Local::now().naive_local(), by_clock)
}

/// Whether night mode goes by the clock (the setting, as the HUD last saw it), and whether it
/// is night right now as of the last look (`night_active`): the sound thread reads the latter.
static NIGHT_BY_CLOCK: AtomicBool = AtomicBool::new(true);
static NIGHT_NOW: AtomicBool = AtomicBool::new(false);

pub fn set_night_by_clock(on: bool) {
    NIGHT_BY_CLOCK.store(on, Ordering::Release);
}

/// Whether it is night for him right now (looked up, and noted for `night_gain`). Never in a
/// test session: what a scripted session checks does not depend on the hour it runs at.
pub fn night_active() -> bool {
    let night = !crate::platform::in_test_session() && night(NIGHT_BY_CLOCK.load(Ordering::Acquire));
    NIGHT_NOW.store(night, Ordering::Release);
    night
}

/// How loud he is at night against the day (his voice and nothing else: the cues are off).
pub const NIGHT_GAIN: f32 = 0.6;

/// The share of his voice's volume right now (as of the last `night_active`).
pub fn night_gain() -> f32 {
    if NIGHT_NOW.load(Ordering::Relaxed) { NIGHT_GAIN } else { 1.0 }
}

/// What the language model is told at night.
pub fn live_context() -> String {
    if night_active() { "NIGHT MODE: it is late and Sir wants quiet. Answer in one short sentence.\n".to_string() } else { String::new() }
}

pub fn set_night(on: bool, now: NaiveDateTime) {
    *lock(&NIGHT_OVERRIDE) = Some((on, next_morning(now)));
}

/// Live subtitles wanted: Some(translate into English).
pub fn subtitles() -> Option<bool> {
    SUBTITLES.load(Ordering::Acquire).then(|| SUBTITLES_TRANSLATE.load(Ordering::Acquire))
}

pub fn set_subtitles(on: bool) {
    SUBTITLES.store(on, Ordering::Release);
}

pub fn lyrics() -> bool {
    LYRICS.load(Ordering::Acquire)
}

/// The lyrics and the subtitles as they are saved (`InterfaceSettings`), what every change of
/// them keeps: so they come back at the next start (Sir, 2026-11-26).
pub fn keep_saved(iface: &crate::interface::InterfaceSettings) {
    LYRICS.store(iface.lyrics, Ordering::Release);
    SUBTITLES.store(iface.subtitles, Ordering::Release);
    SUBTITLES_TRANSLATE.store(iface.subtitles_translate, Ordering::Release);
}

pub fn set_lyrics(on: bool) {
    LYRICS.store(on, Ordering::Release);
}

/// The playing song's current line, while the lyrics are on (published by the lyrics module).
static LYRIC_LINE: Mutex<Option<String>> = Mutex::new(None);

pub fn lyric_line() -> Option<String> {
    lyrics().then(|| lock(&LYRIC_LINE).clone()).flatten()
}

pub fn publish_lyric_line(line: Option<String>) {
    *lock(&LYRIC_LINE) = line;
}

/// "What did I miss?" was asked (once).
pub fn take_missed() -> bool {
    MISSED.swap(false, Ordering::AcqRel)
}

/// "Learn my voice" was asked (once).
pub fn take_voice_setup() -> bool {
    VOICE_SETUP.swap(false, Ordering::AcqRel)
}

/// The settings panel was asked for (once).
pub fn take_settings_panel() -> bool {
    SETTINGS_PANEL.swap(false, Ordering::AcqRel)
}

/// What the panel's search shows when it opens ("voice settings": voice).
static SETTINGS_ABOUT: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

pub fn settings_about() -> String {
    std::mem::take(&mut SETTINGS_ABOUT.lock().unwrap_or_else(|e| e.into_inner()))
}

pub fn open_settings_panel() {
    SETTINGS_PANEL.store(true, Ordering::Release);
}

/// Whether Sir's voice print exists (the voice set-up has been done): without it the voice
/// lock cannot be switched on.
static VOICE_KNOWN: AtomicBool = AtomicBool::new(false);

pub fn voice_known() -> bool {
    VOICE_KNOWN.load(Ordering::Acquire)
}

pub fn set_voice_known(known: bool) {
    VOICE_KNOWN.store(known, Ordering::Release);
}

/// Carries out the requests of the moment in `configure_interface`'s arguments.
pub fn apply(args: &Value) {
    if let Some(on) = flag(args, "start_with_system") {
        if let Err(e) = crate::kit_pc::start_with_system(on) {
            tracing::warn!("[STARTUP] J.A.I.'s own start entry was not changed: {e}");
            if !crate::platform::hands_off() {
                crate::hud_notify::record(&format!("I could not change whether I start by myself: {e}"), true);
            }
        }
    }
    if let Some(on) = flag(args, "night_now") {
        set_night(on, chrono::Local::now().naive_local());
    }
    if let Some(on) = flag(args, "subtitles") {
        set_subtitles(on);
    }
    if let Some(on) = flag(args, "subtitles_translate") {
        SUBTITLES_TRANSLATE.store(on, Ordering::Release);
    }
    if let Some(on) = flag(args, "lyrics") {
        set_lyrics(on);
    }
    if flag(args, "missed") == Some(true) {
        MISSED.store(true, Ordering::Release);
    }
    if flag(args, "voice_setup") == Some(true) {
        VOICE_SETUP.store(true, Ordering::Release);
    }
    if flag(args, "settings_panel") == Some(true) {
        *SETTINGS_ABOUT.lock().unwrap_or_else(|e| e.into_inner()) = args["find"].as_str().unwrap_or_default().to_string();
        open_settings_panel();
    }
    if flag(args, "windows_on_call") == Some(true) {
        crate::gui::windows_on_call();
    }
    if flag(args, "background_window") == Some(true) {
        crate::gui::show_background_window();
    }
    if flag(args, "protocol_window") == Some(true) {
        crate::gui::show_protocols(None);
    }
    if flag(args, "hotkeys_window") == Some(true) {
        crate::gui::show_hotkeys();
    }
    if flag(args, "show_board") == Some(true) {
        crate::bg_media::call_board();
    }
    if flag(args, "next_now") == Some(true) {
        *lock(&NEXT_UNTIL) = Some(std::time::Instant::now() + NEXT_SHOWN);
        crate::gui::refresh();
    }
    if let Some(on) = flag(args, "voice_guest") {
        if on {
            let minutes = args.get("voice_guest_minutes").and_then(Value::as_u64).unwrap_or(GUEST_MINUTES);
            crate::speaker_id::welcome_guests(std::time::Duration::from_secs(minutes * 60));
        } else {
            crate::speaker_id::end_guests();
        }
    }
    // ("Only obey me" ends a guest's welcome with it.)
    if flag(args, "voice_lock") == Some(true) {
        crate::speaker_id::end_guests();
    }
}

// ------------------------------------------------------------------------- what he says ----

/// His answer to a request for one of these features (None: not one of them).
pub fn spoken(args: &Value) -> Option<String> {
    let on = |key: &str| flag(args, key);
    let say = |yes: &str, no: &str, state: bool| Some(if state { yes } else { no }.to_string());
    if let Some(v) = on("start_with_system") {
        return Some(start_said(v, crate::kit_pc::starts_with_system()));
    }
    if on("show_board") == Some(true) {
        return Some("The board is open, Sir.".into());
    }
    if let Some(v) = on("start_muted") {
        return say("From now on I start with the microphone off, Sir. Your mute key turns it on.", "From now on I start listening, Sir.", v);
    }
    if let Some(v) = on("screen_sense") {
        return say("I'll keep an eye on the window you work in, Sir. Ask me about anything on it.", "I've stopped watching your screen, Sir. I look only when you ask.", v);
    }
    if let Some(only) = on("corner_orb_speaking_only").filter(|_| on("corner_orb") != Some(false)) {
        return say("My orb comes to the corner only while I speak, Sir.", "My orb comes to the corner whenever I'm at work, Sir.", only);
    }
    if let Some(v) = on("corner_orb") {
        return say("The corner orb is back, Sir.", "No corner orb, Sir. I stay behind your windows.", v);
    }
    if let Some(v) = on("plasma_colours") {
        // (Only Plasma takes a whole scheme from him: said as it is elsewhere, another Linux
        // desktop included.)
        #[cfg(target_os = "linux")]
        let plasma = crate::plasma::available();
        #[cfg(not(target_os = "linux"))]
        let plasma = false;
        if v && !plasma {
            return Some("That is for a KDE desktop, Sir: this system's colours are not mine to set.".into());
        }
        return say("Your desktop wears my colours, Sir.", "Your desktop has its own colours back, Sir.", v);
    }
    if let Some(v) = on("calm_hud") {
        return say("Calm it is, Sir. The readouts step back until you reach for them.", "Everything on screen, Sir.", v);
    }
    if let Some(v) = on("live_words") {
        return say("You'll see your words as you say them, Sir.", "Very well, Sir. Your words appear once you have finished.", v);
    }
    if let Some(v) = on("startup_sequence") {
        return say("The start-up sequence is back, Sir.", "Straight to work from now on, Sir. No start-up sequence.", v);
    }
    if let Some(v) = on("idle_screen") {
        return say("I'll dim down to the clock when you are away, Sir.", "The board stays as it is when you are away, Sir.", v);
    }
    if let Some(v) = on("night_mode") {
        return say("Night mode from ten to six, Sir, by the clock.", "I'll leave night mode to you, Sir.", v);
    }
    if let Some(v) = on("night_now") {
        return say("Night mode, Sir. Dim and quiet until the morning.", "Night mode off for tonight, Sir.", v);
    }
    if let Some(v) = on("edge_light") {
        return say("The edge light is on, Sir.", "Edge light off, Sir.", v);
    }
    if let Some(v) = on("music_visuals") {
        return say("I'll move with the music, Sir.", "I'll hold still, Sir.", v);
    }
    if let Some(v) = on("mini_strip") {
        return say("Mini mode, Sir. I'm the strip at the top of your screen.", "Back to the full board, Sir.", v);
    }
    if let (Some(all), None | Some(true)) = (on("background_all_monitors"), on("desktop_background")) {
        return say("On every monitor, Sir.", "On your first monitor only, Sir.", all);
    }
    // (He always is the desktop's background: Sir, 2026-11-20.)
    if let Some(v) = on("desktop_background") {
        return say("I'm your desktop's background, Sir, always. My windows are yours to move, and I come out when you call.", "I stay your desktop, Sir.", v);
    }
    if on("windows_on_call") == Some(true) {
        return Some("My windows, Sir, in front of the rest.".to_string());
    }
    if on("background_window") == Some(true) {
        return Some("The background window is open, Sir.".to_string());
    }
    // (A window opened is said to be open, nothing more: what it does he sees. Sir, 2026-12-03.)
    if on("protocol_window") == Some(true) {
        return Some("The protocol window is open, Sir.".to_string());
    }
    if on("hotkeys_window") == Some(true) {
        return Some("The key window is open, Sir.".to_string());
    }
    if let Some(v) = on("subtitles_translate").filter(|_| on("subtitles") != Some(false)) {
        return say("Subtitles in English, Sir.", "Subtitles in the language spoken, Sir.", v);
    }
    if let Some(v) = on("subtitles") {
        return say("Subtitles on, Sir.", "Subtitles off, Sir.", v);
    }
    if let Some(v) = on("lyrics") {
        return say("The lyrics, Sir, as the song goes.", "Lyrics off, Sir.", v);
    }
    if on("missed") == Some(true) {
        return Some("Here is what came up, Sir.".to_string());
    }
    if on("voice_setup") == Some(true) {
        return Some("Let us get acquainted, Sir. Read me the lines on the screen.".to_string());
    }
    if let Some(v) = on("voice_guest") {
        let minutes = args.get("voice_guest_minutes").and_then(Value::as_u64).unwrap_or(GUEST_MINUTES);
        let span = match minutes {
            1 => "For the next minute".to_string(),
            60 => "For the next hour".to_string(),
            m if m % 60 == 0 => format!("For the next {} hours", m / 60),
            m if m > 90 => format!("Until {}", (chrono::Local::now() + chrono::Duration::minutes(m as i64)).format("%H:%M")),
            m => format!("For the next {m} minutes"),
        };
        return Some(if v { format!("{span} I'll answer to anyone, Sir. After that to you alone again.") } else { "Only you again, Sir.".to_string() });
    }
    if let Some(v) = on("voice_lock") {
        if v && !voice_known() {
            return Some("I'll answer to your voice alone, Sir, as soon as I know it. A few more orders by name will do.".to_string());
        }
        return say("From now on I answer to your voice alone, Sir.", "I'll answer to anyone again, Sir.", v);
    }
    if on("settings_panel") == Some(true) {
        return Some("The settings are open, Sir.".to_string());
    }
    if let Some(v) = on("orb_words") {
        return say("What is said stands beside the orb again, Sir.", "Just the orb from now on, Sir.", v);
    }
    if let Some(v) = on("now_playing") {
        return say("The song stands beside the core again, Sir.", "No more song beside the core, Sir.", v);
    }
    if let Some(v) = on("desk_clock_seconds") {
        return say("With its seconds, Sir.", "Without the seconds, Sir.", v);
    }
    if let Some(v) = on("desk_clock_12h") {
        return say("Twelve hours it is, Sir.", "Twenty-four hours it is, Sir.", v);
    }
    if let Some(v) = on("desk_clock_date") {
        return say("The date stands under the clock, Sir.", "The clock alone, Sir.", v);
    }
    if let Some(v) = on("desk_clock") {
        return say("The clock is on your desktop, Sir.", "The clock is gone, Sir.", v);
    }
    if on("next_now") == Some(true) {
        return Some(next_now().unwrap_or_else(|| "I can't tell from here what comes next, Sir.".to_string()));
    }
    if let Some(size) = args.get("corner_orb_size").and_then(Value::as_str) {
        return Some(match size {
            "normal" => "The corner orb is its usual size, Sir.",
            "smaller" => "Smaller, Sir.",
            _ => "Larger, Sir.",
        }
        .to_string());
    }
    None
}

/// What he says to "start with Windows" (`asked`), from what the system holds after it (`now`).
fn start_said(asked: bool, now: bool) -> String {
    match (asked, now) {
        (true, true) => format!("I'll start {} from now on, Sir.", if cfg!(windows) { "with Windows" } else { "when you log in" }),
        (false, false) => "From now on I start only when you start me, Sir.".to_string(),
        _ => if cfg!(windows) { "Windows would not let me change that, Sir." } else { "I could not change my autostart entry, Sir." }.to_string(),
    }
}

/// The tool schema's lines for these arguments (appended to `configure_interface`'s).
pub fn schema() -> Vec<(&'static str, Value)> {
    // Each has its spoken phrase on the fast path; the model needs the names, and a word only
    // where a name does not say it. (Every character here is in every prompt: with a line of
    // description each, the prompt no longer fitted the fallback's window.)
    let plain = || json!({"type": "boolean"});
    let b = |description: &str| json!({"type": "boolean", "description": description});
    vec![
        ("calm_hud", plain()),
        ("live_words", plain()),
        ("startup_sequence", plain()),
        ("idle_screen", plain()),
        ("night_mode", b("Night mode by the clock.")),
        ("night_now", b("Night mode now.")),
        ("edge_light", plain()),
        ("music_visuals", plain()),
        ("mini_strip", plain()),
        ("desktop_background", plain()),
        ("subtitles", plain()),
        ("subtitles_translate", plain()),
        ("lyrics", plain()),
        ("missed", b("What Sir missed.")),
        ("voice_setup", plain()),
        ("voice_lock", b("Obey only Sir's voice.")),
        ("settings_panel", plain()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn says(text: &str) -> Option<Value> {
        command(&text.to_lowercase())
    }

    #[test]
    fn the_features_answer_to_their_names() {
        // (No widget of another test's stands meanwhile: "remove the now playing widget" would be its order.)
        let _widgets = crate::tiles::tests::pretended(&[]);
        // ("What's next" with a fresh glance at Sir's day that tells it.)
        let _turn = crate::idle_screen::GLANCE_TURN.lock().unwrap_or_else(|e| e.into_inner());
        crate::idle_screen::show_glance(crate::idle_screen::Glance { lesson: Some(("Physics".into(), chrono::Local::now().naive_local() + chrono::Duration::minutes(25), "204".into())), ..Default::default() });
        let mut taken = Vec::new();
        for (text, want) in [
            ("night mode", json!({"night_now": true})),
            ("turn on night mode", json!({"night_now": true})),
            ("night mode off", json!({"night_now": false})),
            ("quiet mode on", json!({"night_now": true})),
            ("quiet mode off", json!({"night_now": false})),
            ("turn off quiet mode", json!({"night_now": false})),
            ("turn off night mode", json!({"night_now": false})),
            ("schalte den nachtmodus aus", json!({"night_now": false})),
            ("day mode", json!({"night_now": false})),
            ("automatic night mode off", json!({"night_mode": false})),
            ("never use night mode", json!({"night_mode": false})),
            ("night mode by the clock", json!({"night_mode": true})),
            ("calm mode", json!({"calm_hud": true})),
            ("calm mode off", json!({"calm_hud": false})),
            ("show the readouts", json!({"calm_hud": false})),
            ("show everything", json!({"calm_hud": false})),
            ("show all panels again", json!({"calm_hud": false})),
            ("hide the readouts", json!({"calm_hud": true})),
            ("live words off", json!({"live_words": false})),
            ("show my words while i speak", json!({"live_words": true})),
            ("skip the start-up sequence", json!({"startup_sequence": false})),
            ("startup sequence on", json!({"startup_sequence": true})),
            ("idle screen off", json!({"idle_screen": false})),
            ("edge light on", json!({"edge_light": true})),
            ("turn off the edge light", json!({"edge_light": false})),
            ("move with the music", json!({"music_visuals": true})),
            ("stop moving with the music", json!({"music_visuals": false})),
            ("music visuals off", json!({"music_visuals": false})),
            ("mini mode", json!({"mini_strip": true})),
            ("go mini", json!({"mini_strip": true})),
            ("leave mini mode", json!({"mini_strip": false})),
            ("mini mode off", json!({"mini_strip": false})),
            ("live desktop on", json!({"desktop_background": true})),
            ("be my desktop background", json!({"desktop_background": true})),
            ("be only my pc background", json!({"desktop_background": true})),
            ("background mode", json!({"desktop_background": true})),
            ("go back to the background", json!({"desktop_background": true})),
            ("geh in den hintergrund", json!({"desktop_background": true})),
            ("desktop background off", json!({"desktop_background": false})),
            ("board mode", json!({"desktop_background": false})),
            ("be a window again", json!({"desktop_background": false})),
            ("komm aus dem hintergrund", json!({"desktop_background": false})),
            // (Sir, 2026-11-13, as Whisper heard him: "… enables the background on all three monitors".)
            ("the background on all three monitors", json!({"desktop_background": true, "background_all_monitors": true})),
            ("put your background on every monitor", json!({"desktop_background": true, "background_all_monitors": true})),
            ("hintergrund auf allen monitoren", json!({"desktop_background": true, "background_all_monitors": true})),
            ("background only on the main monitor", json!({"background_all_monitors": false})),
            ("hintergrund nur auf einem monitor", json!({"background_all_monitors": false})),
            ("show your windows", json!({"windows_on_call": true})),
            ("bring all your windows to the front", json!({"windows_on_call": true})),
            ("zeig mir deine fenster", json!({"windows_on_call": true})),
            ("subtitles on", json!({"subtitles": true})),
            ("turn on subtitles", json!({"subtitles": true})),
            ("subtitles off", json!({"subtitles": false})),
            ("untertitel aus", json!({"subtitles": false})),
            ("caption this", json!({"subtitles": true})),
            ("translate the subtitles", json!({"subtitles": true, "subtitles_translate": true})),
            ("subtitles in english", json!({"subtitles": true, "subtitles_translate": true})),
            ("show the lyrics", json!({"lyrics": true})),
            ("show me the lyrics", json!({"lyrics": true})),
            ("hide the lyrics", json!({"lyrics": false})),
            ("lyrics off", json!({"lyrics": false})),
            ("what did i miss", json!({"missed": true})),
            ("show my notifications", json!({"missed": true})),
            ("learn my voice", json!({"voice_setup": true})),
            // (Typed in a hurry: seen live 2026-11-12, where it went to the model and came back as another tool.)
            ("lern my voice", json!({"voice_setup": true})),
            ("lerne meine stimme", json!({"voice_setup": true})),
            ("voice setup", json!({"voice_setup": true})),
            ("only obey me", json!({"voice_lock": true})),
            ("listen only to my voice", json!({"voice_lock": true})),
            ("obey everyone", json!({"voice_lock": false})),
            ("open settings", json!({"settings_panel": true})),
            ("show me all settings", json!({"settings_panel": true})),
            ("open the hotkeys window", json!({"hotkeys_window": true})),
            ("show me your hot keys", json!({"hotkeys_window": true})),
            // (Sir, 2026-11-21, both went looking for a program of that name.)
            ("open the keybinds window", json!({"hotkeys_window": true})),
            ("open the keys window", json!({"hotkeys_window": true})),
            ("show me your key bindings", json!({"hotkeys_window": true})),
            ("hotkeys window", json!({"hotkeys_window": true})),
            ("open the background window", json!({"background_window": true})),
            // (Sir, 2026-11-21: "open the backgrounds window" found no program "Backgrounds".)
            ("open the backgrounds window", json!({"background_window": true})),
            ("backgrounds window", json!({"background_window": true})),
            ("change my background", json!({"background_window": true})),
            ("set my background", json!({"background_window": true})),
            ("how can i change your background", json!({"background_window": true})),
            ("i want to change the wallpaper", json!({"background_window": true})),
            ("background settings", json!({"background_window": true})),
            ("ändere meinen hintergrund", json!({"background_window": true})),
            ("open the protocol window", json!({"protocol_window": true})),
            ("protocols window", json!({"protocol_window": true})),
            ("edit my protocols", json!({"protocol_window": true})),
            ("open your protocols", json!({"protocol_window": true})),
            ("set up a new protocol", json!({"protocol_window": true})),
            ("öffne das protokoll fenster", json!({"protocol_window": true})),
            ("open my hotkey settings", json!({"hotkeys_window": true})),
            ("change my mute key", json!({"hotkeys_window": true})),
            ("set a new microphone hotkey", json!({"hotkeys_window": true})),
            ("give me a mute key", json!({"hotkeys_window": true})),
            ("zeig mir deine tastenkürzel", json!({"hotkeys_window": true})),
            ("öffne das hotkey fenster", json!({"hotkeys_window": true})),
            ("leg die stummtaste fest", json!({"hotkeys_window": true})),
            // 2026-11-14: the plate beside the corner orb, the desktop clock, what comes next
            // only when asked, the corner orb's size.
            ("hide the words beside the orb", json!({"orb_words": false})),
            ("the orb without its words", json!({"orb_words": false})),
            ("info window off", json!({"orb_words": false})),
            ("show the words next to the orb", json!({"orb_words": true})),
            ("the information window on", json!({"orb_words": true})),
            // 2026-11-21, as Whisper heard Sir (apostrophes are gone by then).
            ("dont show the null playing", json!({"now_playing": false})),
            ("dont show the now playing tab", json!({"now_playing": false})),
            ("disable the now playing window", json!({"now_playing": false})),
            ("remove the now playing widget", json!({"now_playing": false})),
            ("hide the now playing next to the orb", json!({"now_playing": false})),
            ("i dont want to see the music widget anymore", json!({"now_playing": false})),
            ("now playing off", json!({"now_playing": false})),
            ("show the now playing widget again", json!({"now_playing": true})),
            ("now playing back on", json!({"now_playing": true})),
            ("show me a clock", json!({"desk_clock": true})),
            ("clock on", json!({"desk_clock": true})),
            ("hide the clock", json!({"desk_clock": false})),
            ("uhr aus", json!({"desk_clock": false})),
            ("clock with seconds", json!({"desk_clock_seconds": true})),
            ("seconds off", json!({"desk_clock_seconds": false})),
            ("show me a clock with seconds", json!({"desk_clock_seconds": true})),
            ("show seconds on the desktop clock", json!({"desk_clock_seconds": true})),
            ("hide the seconds on your desktop clock", json!({"desk_clock_seconds": false})),
            ("zeig mir die uhr ohne sekunden", json!({"desk_clock_seconds": false})),
            ("12 hour clock", json!({"desk_clock_12h": true})),
            ("twenty four hour clock", json!({"desk_clock_12h": false})),
            ("clock with the date", json!({"desk_clock_date": true})),
            ("clock without the date", json!({"desk_clock_date": false})),
            ("what's next", json!({"next_now": true})),
            ("whats next", json!({"next_now": true})),
            ("what comes next today", json!({"next_now": true})),
            ("was steht an", json!({"next_now": true})),
            ("make the corner orb smaller", json!({"corner_orb_size": "smaller"})),
            ("bigger corner orb", json!({"corner_orb_size": "bigger"})),
            ("corner orb size normal", json!({"corner_orb_size": "normal"})),
            // Sir, 2026-11-26: the corner orb there or not, only while he speaks; starting muted.
            ("only show the corner orb when you're talking", json!({"corner_orb": true, "corner_orb_speaking_only": true})),
            ("make the corner orb only show when jai is actually talking and not for the short commands like play", json!({"corner_orb": true, "corner_orb_speaking_only": true})),
            ("show the corner orb for everything again", json!({"corner_orb": true, "corner_orb_speaking_only": false})),
            ("turn off the corner orb", json!({"corner_orb": false})),
            ("corner orb on", json!({"corner_orb": true})),
            // Sir, 2026-12-12: Plasma's colours follow his theme.
            ("make plasma follow your theme", json!({"plasma_colours": true})),
            ("let my whole desktop wear your colours", json!({"plasma_colours": true})),
            ("colour the desktop like you", json!({"plasma_colours": true})),
            ("theme kde with your colors", json!({"plasma_colours": true})),
            ("färbe meinen desktop in deinen farben", json!({"plasma_colours": true})),
            ("pass plasma an dein theme an", json!({"plasma_colours": true})),
            ("give plasma its own colours back", json!({"plasma_colours": false})),
            ("stop theming my desktop", json!({"plasma_colours": false})),
            ("leave the desktop's colors alone", json!({"plasma_colours": false})),
            ("don't colour kde anymore", json!({"plasma_colours": false})),
            ("gib dem desktop seine farben zurück", json!({"plasma_colours": false})),
            ("always start muted", json!({"start_muted": true})),
            ("start with the microphone off", json!({"start_muted": true})),
            ("starte immer stumm", json!({"start_muted": true})),
            ("never start muted", json!({"start_muted": false})),
            ("stop watching my screen", json!({"screen_sense": false})),
            ("hör auf meinen bildschirm zu lesen", json!({"screen_sense": false})),
            ("watch my screen", json!({"screen_sense": true})),
            ("always read my screen", json!({"screen_sense": true})),
            ("beobachte meinen bildschirm", json!({"screen_sense": true})),
        ] {
            assert_eq!(says(text), Some(want), "{text}");
            if let Some((tool, _)) = crate::kit::command(text, text) {
                taken.push(format!("{text}: {tool}"));
            }
        }
        // (The kit is asked before these: "clock with seconds" went to the taskbar's clock.)
        assert_eq!(taken, Vec::<String>::new(), "taken by the kit");
    }

    /// What comes next is said from the last glance at Sir's day, and only what is still ahead.
    #[test]
    fn what_comes_next_is_what_is_still_ahead() {
        let at = |h: u32, m: u32| chrono::NaiveDate::from_ymd_opt(2026, 11, 12).unwrap().and_hms_opt(h, m, 0).unwrap();
        let glance = crate::idle_screen::Glance { lesson: Some(("Physics".into(), at(8, 35), "204".into())), next: Some(("Dentist".into(), at(14, 30), String::new())), weather: None };
        assert_eq!(next_spoken(&glance, at(8, 10)).as_deref(), Some("Next, Sir: Physics in 25 min, 204; then Dentist at 14:30."));
        let appointment = crate::idle_screen::Glance { lesson: None, ..glance.clone() };
        assert_eq!(next_spoken(&appointment, at(9, 0)).as_deref(), Some("Next, Sir: Dentist at 14:30."));
        // Physics has begun, and the lesson after it is not in the glance: no answer from it.
        assert_eq!(next_spoken(&glance, at(9, 0)), None);
        assert_eq!(next_spoken(&glance, at(15, 0)), None);
        assert_eq!(next_spoken(&crate::idle_screen::Glance::default(), at(8, 0)), None);
        // Asked where the last glance cannot tell (a lesson in it has begun, and the one after
        // it is not in it), it is not his to say: the model asks the calendar and the timetable.
        let _turn = crate::idle_screen::GLANCE_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let now = chrono::Local::now().naive_local();
        crate::idle_screen::show_glance(crate::idle_screen::Glance { lesson: Some(("Physics".into(), now - chrono::Duration::minutes(5), "204".into())), ..Default::default() });
        assert_eq!(says("what's next"), None);
        crate::idle_screen::show_glance(crate::idle_screen::Glance { lesson: Some(("Physics".into(), now + chrono::Duration::minutes(25), "204".into())), ..Default::default() });
        assert_eq!(says("what's next"), Some(json!({"next_now": true})));
        // The next thing on a list is the list's.
        assert_ne!(says("what's next on my list"), Some(json!({"next_now": true})));
        // Asked for, it stands for a few seconds; nobody asked: it is not on the screen.
        let _one = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        *lock(&NEXT_UNTIL) = None;
        assert!(!next_shown());
        apply(&json!({"next_now": true}));
        assert!(next_shown());
        *lock(&NEXT_UNTIL) = Some(std::time::Instant::now());
        assert!(!next_shown(), "its time is up");
    }

    /// Talk about these things is not an order for them.
    #[test]
    fn the_same_orders_in_german() {
        for (said, want) in [
            ("blende die anzeigen aus", json!({"calm_hud": true})),
            ("zeig meine worte nicht mehr", json!({"live_words": false})),
            ("zeig mir meine worte beim sprechen", json!({"live_words": true})),
            ("nie von selbst in den nachtmodus", json!({"night_mode": false})),
            ("beweg dich mit der musik", json!({"music_visuals": true})),
            ("tanz nicht mehr zu der musik", json!({"music_visuals": false})),
            ("mach dich klein", json!({"mini_strip": true})),
            ("sei mein hintergrund", json!({"desktop_background": true})),
            ("werde mein desktophintergrund", json!({"desktop_background": true})),
            ("sei nicht mehr mein hintergrund", json!({"desktop_background": false})),
            ("untertitel für das video", json!({"subtitles": true})),
            ("hör auf zu übersetzen", json!({"subtitles": true, "subtitles_translate": false})),
            ("songtext aus", json!({"lyrics": false})),
            ("gastmodus", json!({"voice_guest": true, "voice_guest_minutes": GUEST_MINUTES})),
            ("lass meinen bruder sprechen", json!({"voice_guest": true, "voice_guest_minutes": GUEST_MINUTES})),
            ("du darfst auch auf sie hören", json!({"voice_guest": true, "voice_guest_minutes": GUEST_MINUTES})),
            ("keine gäste mehr", json!({"voice_guest": false})),
        ] {
            assert_eq!(command(said), Some(want), "{said}");
        }
        // No guests: himself, and things.
        for said in ["lass mich sprechen", "lass es reden", "lass das", "hör auf", "sei still"] {
            assert_eq!(command(said), None, "{said}");
        }
    }

    #[test]
    fn talk_about_them_is_no_order() {
        for text in [
            "is night mode on",
            "what is night mode",
            "i like the night",
            "the subtitles of this film are bad",
            "who wrote the lyrics",
            "what are the lyrics about",
            "open the settings of firefox",
            "the music is too loud",
            "miss you",
            "obey",
            "my voice is hoarse",
            "mini golf",
            "calm down",
            "what time is it",
            "the clock is wrong",
            "what is the next song",
            "next",
            "set an alarm clock",
            "make the orb smaller",
            "what is an orb",
            // ("Just the orb" is the older order for the floating orb: not this one's.)
            "just the orb",
            "orb only",
        ] {
            assert_eq!(says(text), None, "{text}");
        }
    }

    #[test]
    fn every_request_has_an_answer_and_a_schema_line() {
        let keys: Vec<&str> = schema().iter().map(|(key, _)| *key).collect();
        for sw in &SWITCHES {
            assert!(keys.contains(&sw.key), "{} has no schema line", sw.key);
            assert!(spoken(&json!({ sw.key: true })).is_some() && spoken(&json!({ sw.key: false })).is_some(), "{}", sw.key);
        }
        for (_, args) in PHRASES.iter() {
            assert!(spoken(args).is_some(), "{args}");
            assert!(args.as_object().unwrap().keys().all(|k| keys.contains(&k.as_str()) || UNLISTED.contains(&k.as_str())), "{args}");
        }
        for (key, _) in RUNTIME_KEYS {
            assert!(keys.contains(&key) || UNLISTED.contains(&key), "{key}");
        }
        assert_eq!(spoken(&json!({"accent_color": "red"})), None);
    }

    /// What the changes page says for the desktop's colours goes the whole road to the setting.
    #[test]
    fn the_desktops_colours_take_their_road() {
        let _dock = crate::hud_dock::test_lock();
        let feature = crate::changes::EXPLANATIONS.iter().find(|e| e.id == "plasma_colours").expect("explained");
        for (said, on) in feature.say.iter().zip([true, false, true]) {
            let routed = crate::phrasings::route(&crate::wake::canon(said));
            assert!(routed.as_ref().is_some_and(|(tool, args)| tool == "configure_interface" && args["plasma_colours"] == on), "{said}: {routed:?}");
        }
    }

    /// "Start with Windows" in his ways, English and German, on and off, all the way through the
    /// router; other programs' entries, the list, a question and a bare "start" are not it.
    #[test]
    fn starting_with_the_pc_is_said_in_his_words() {
        let routed = |text: &str| crate::phrasings::route(text);
        let ours = |text: &str| routed(text).is_some_and(|(tool, args)| tool == "configure_interface" && args.get("start_with_system").is_some());
        for (text, on) in [
            ("Start with Windows.", true),
            ("JAI, start with Windows from now on", true),
            ("always start with my PC", true),
            ("start automatically", true),
            ("start yourself automatically when I log in", true),
            ("launch at startup", true),
            ("run on system startup", true),
            ("start when the PC starts", true),
            ("start up with windows", true),
            ("turn on autostart", true),
            ("autostart on", true),
            ("Starte mit Windows", true),
            ("starte dich automatisch beim Hochfahren", true),
            ("starte beim Anmelden", true),
            ("Autostart an", true),
            ("Don't start with Windows anymore.", false),
            ("do not start automatically", false),
            ("stop starting with windows", false),
            ("stop yourself from starting with Windows", false),
            ("stop JAI from starting at login", false),
            ("don't start yourself with windows", false),
            ("never launch at startup", false),
            ("turn off autostart", false),
            ("disable autostart", false),
            ("take yourself out of the autostart", false),
            ("starte nicht mehr mit Windows", false),
            ("starte nicht mehr automatisch", false),
            ("du sollst nicht mehr automatisch starten", false),
            ("Autostart aus", false),
            ("nimm dich aus dem Autostart", false),
        ] {
            assert_eq!(routed(text), Some(("configure_interface".to_string(), json!({"start_with_system": on}))), "{text}");
        }
        for (text, tool) in [("stop discord from starting with windows", "pc_helper"), ("what starts with windows", "pc_helper")] {
            assert_eq!(routed(text).map(|(t, _)| t), Some(tool.to_string()), "{text}");
        }
        // ("No autostart" loses its "no" to the normaliser: it must never switch it on.)
        for text in ["do you start with windows", "start the startup sequence", "start spotify", "start", "don't start", "stop", "start with the news", "No autostart.", "autostart"] {
            assert!(!ours(text), "{text}: {:?}", routed(text));
        }
        // What he says comes from what the system holds afterwards, so a refusal is said as one.
        assert!(start_said(true, true).starts_with("I'll start") && start_said(false, false).contains("only when you start me"));
        assert!(start_said(true, false).contains("not") && start_said(false, true).contains("not"));
    }

    /// Night by the clock runs from ten to six; "night mode off" holds until the morning and
    /// "night mode" at noon until the next one; the automatic can be switched off.
    #[test]
    fn night_follows_the_clock_until_sir_says_otherwise() {
        let _one = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        *lock(&NIGHT_OVERRIDE) = None;
        let at = |day: u32, h: u32, m: u32| chrono::NaiveDate::from_ymd_opt(2026, 11, day).unwrap().and_hms_opt(h, m, 0).unwrap();
        assert!(!night_at(at(12, 21, 59), true));
        assert!(night_at(at(12, 22, 0), true));
        assert!(night_at(at(13, 6, 59), true));
        assert!(!night_at(at(13, 7, 0), true));
        assert!(!night_at(at(12, 23, 0), false), "not by himself when the automatic is off");
        // "Night mode off" at eleven: off until seven, then the clock again.
        set_night(false, at(12, 23, 0));
        assert!(!night_at(at(13, 2, 0), true));
        assert!(!night_at(at(13, 7, 1), true));
        assert!(night_at(at(13, 22, 30), true), "the next night is night again");
        // "Night mode" at noon: on until the next morning.
        set_night(true, at(14, 12, 0));
        assert!(night_at(at(14, 15, 0), true) && night_at(at(15, 5, 0), false));
        assert!(!night_at(at(15, 7, 0), true));
        assert!(lock(&NIGHT_OVERRIDE).is_none(), "the morning clears what was said");
    }

    #[test]
    fn quiet_hours_wrap_over_midnight_and_follow_what_sir_sets() {
        assert!(in_quiet_hours(23, 22, 7) && in_quiet_hours(3, 22, 7) && !in_quiet_hours(7, 22, 7) && !in_quiet_hours(12, 22, 7));
        assert!(in_quiet_hours(1, 0, 8) && !in_quiet_hours(8, 0, 8), "a span that stays inside the day");
    }

    static TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn a_voice_chat_in_front_is_no_game() {
        assert!(is_game("javaw.exe") && is_game("cs2") && is_game("Cyberpunk2077.exe") && is_game("savagewind"));
        assert!(!is_game("Discord.exe") && !is_game("firefox.exe") && !is_game("Code.exe"));
        assert!(is_player("Firefox.exe") && is_player("vlc") && !is_player("javaw.exe"));
    }

    #[test]
    fn requests_of_the_moment_are_taken_once() {
        let _one = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        apply(&json!({"subtitles": true, "subtitles_translate": true}));
        assert_eq!(subtitles(), Some(true));
        apply(&json!({"subtitles": false}));
        assert_eq!(subtitles(), None);
        apply(&json!({"subtitles_translate": false, "lyrics": true, "missed": true, "voice_setup": true, "settings_panel": true}));
        assert!(lyrics() && take_missed() && !take_missed() && take_voice_setup() && !take_voice_setup());
        assert!(take_settings_panel() && !take_settings_panel());
        // The lock needs a voice to lock to.
        set_voice_known(false);
        assert!(spoken(&json!({"voice_lock": true})).unwrap().contains("as soon as I know it"));
        // Guests: for a while, with the time Sir names or ten minutes.
        for (text, minutes) in [("guest mode", 10), ("let my friend speak", 10), ("let tom talk to you for half an hour", 30), ("you can listen to my brother too for 2 hours", 120), ("guest mode for 5 minutes", 5)] {
            assert_eq!(command(text), Some(json!({"voice_guest": true, "voice_guest_minutes": minutes})), "{text}");
        }
        for text in ["my friends can talk to you", "my guests may give you orders", "let my friends give you orders", "allow my guests to give you orders", "everyone can talk to you", "answer my friends too", "antworte auch meinen freunden"] {
            assert_eq!(command(text), Some(json!({"voice_guest": true, "voice_guest_minutes": 10})), "{text}");
        }
        assert_eq!(command("answer to anyone for two hours"), Some(json!({"voice_guest": true, "voice_guest_minutes": 120})));
        assert_eq!(command("listen to everyone"), Some(json!({"voice_lock": false})));
        for text in ["hör auf meine freunde", "meine freunde dürfen mit dir reden", "gästemodus an"] {
            assert_eq!(command(text), Some(json!({"voice_guest": true, "voice_guest_minutes": 10})), "{text}");
        }
        assert_eq!(command("gästemodus für eine stunde"), Some(json!({"voice_guest": true, "voice_guest_minutes": 60})));
        assert!(command("gästemodus bis mitternacht").is_some_and(|args| args["voice_guest_minutes"].as_u64().is_some_and(|m| m <= 1440)) && command("hör auf meine freunde zu nerven").is_none());
        for text in ["guest mode tonight", "hör heute abend auf alle", "alle dürfen heute abend mit dir reden", "gästemodus heute abend", "listen to everyone tonight", "obey my guests for the rest of the night", "let everyone talk to you tonight", "my friends can talk to you for the whole evening", "let my friends give you orders tonight", "answer my friends tonight", "answer my friends too tonight", "antworte heute abend allen", "antworte heute abend auch meinen freunden"] {
            assert!(command(text).is_some_and(|args| args["voice_guest_minutes"].as_u64().is_some_and(|m| m >= 60 && m % 60 == 0)), "{text}");
        }
        assert_eq!([0, 4, 5, 18, 23].map(till_morning), [300, 60, 720, 660, 360]);
        let until = |text: &str| command(text).and_then(|args| args["voice_guest_minutes"].as_u64()).unwrap();
        let midnight = until("guest mode until midnight");
        assert!(((chrono::Local::now() + chrono::Duration::minutes(midnight as i64)).time() - chrono::NaiveTime::MIN).num_seconds() < 120, "{midnight}");
        assert!(until("guest mode until tomorrow morning") > 10);
        assert!(spoken(&json!({"voice_guest": true, "voice_guest_minutes": 95})).unwrap().starts_with("Until "));
        assert_eq!(command("guest mode until the party is over"), None);
        for text in ["guest mode off", "only me again", "no more guests", "stop answering my friends"] {
            assert_eq!(command(text), Some(json!({"voice_guest": false})), "{text}");
        }
        for text in ["let me speak", "let it talk", "listen to my music", "let my friend know", "answer to my email", "answer my mum tonight", "answer my wife until eight", "answer my mum as well", "answer them too"] {
            assert_eq!(command(text), None, "{text}");
        }
        assert!(spoken(&json!({"voice_guest": true, "voice_guest_minutes": 30})).unwrap().contains("next 30 minutes"));
        assert!(spoken(&json!({"voice_guest": true, "voice_guest_minutes": 60})).unwrap().contains("next hour"));
        assert!(!crate::speaker_id::guests_welcome());
        apply(&json!({"voice_guest": true, "voice_guest_minutes": 10}));
        assert!(crate::speaker_id::guests_welcome());
        apply(&json!({"voice_lock": true}));
        assert!(!crate::speaker_id::guests_welcome(), "only obey me ends the welcome");
        set_voice_known(true);
        assert!(spoken(&json!({"voice_lock": true})).unwrap().contains("your voice alone"));
        set_voice_known(false);
        apply(&json!({"lyrics": false}));
        assert!(!lyrics());
    }
}
