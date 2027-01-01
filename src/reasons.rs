//! An order with its reason beside it: "close Discord, it's lagging", "my eyes are tired, stop
//! watching me", "skip this one because it's annoying", "it's too loud, turn it down". The
//! reason is no order of its own and no part of a name: what Sir wants done is read as if he
//! had said nothing else.
use crate::brain::Fast;
use crate::intents::Intent;
use crate::pattern::{re, Regex};
use serde_json::Value;
use std::sync::LazyLock;

/// How a reason begins that needs no joining word.
const SAYS: &str = r"it'?s|it (?:is|keeps|won'?t|does|doesn'?t|just|has|covers|looks|sounds|hurts)|(?:(?:way|far|much) )?too \w+|that'?s|this is|he'?s|she'?s|they'?re|we'?re|i'?m|i (?:am|need|want|wanna|have|had|can'?t|cannot|don'?t|do not|gotta|got|hate|like|love)|my \w+ (?:is|are|hurts?|needs?)|es (?:ist|nervt|hängt|ruckelt|stört)|(?:viel )?zu (?:laut|leise|hell|dunkel)|das (?:ist|nervt)|ich (?:bin|muss|brauche|kann|will|habe|hasse|mag|telefoniere)|mir ist|mein\w* \w+ (?:ist|sind|tut|tun|wird|werden)";

/// The reason after a word that joins it to the order.
static BECAUSE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i)^(?P<order>.+?)\s*[,;]?\s+(?P<why>(?:because|'cause|cause|cuz|coz|weil|damit (?:ich|wir|es|er|sie)|since (?:i|it|we|my|there)|so (?:that )?(?:i|we|it|he|she|they) (?:can|could|don'?t|do not|won'?t|have|get))\b.*)$")
});
/// The reason after a comma or a full stop, or right behind the order.
static AFTER: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"(?i)^(?P<order>.+?)(?P<mark>\s*[,;.!–—]|\s+-)?\s+(?P<why>(?:{SAYS})\b.*)$")));
/// The reason first.
static BEFORE: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(r"(?i)^(?:(?:okay|ok|so|man|ugh|oh|alright|hey|jai|jay)[, ]+)*(?P<why>(?:{SAYS}|(?:the|this|that|someone|somebody|there|der|die|das|jemand|[\w.+-]+)(?: \w+){{0,2}} (?:is|are|keeps|won'?t|has|have|doesn'?t|don'?t|ist|sind|hat|hängt|nervt|ruckelt))\b[^,;.!]*)\s*[,;.!–—]\s*(?:so |and |also )?(?P<order>.+)$"))
});
/// "Mute for a sec", "mute me on Discord real quick": said by the way, no time to keep.
static BRIEFLY: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?P<order>.+?),? (?:(?:just )?for a (?:sec|second|moment)|real (?:quick|fast)|quickly|für (?:eine sekunde|einen (?:moment|augenblick)))$"));
/// Of what a reason speaks when it stands first: "Discord is lagging, close it".
static SUBJECT: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?P<what>[\w.+-]+(?: [\w.+-]+)?) (?:is|keeps|won'?t|has|doesn'?t|ist|hat|hängt|nervt|ruckelt)\b"));
static IT: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:it|that|es)\b"));
/// Words of a complaint: with one of them it is a reason, whatever a router makes of it.
static COMPLAINT: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i)\b(?:lag\w*|slow|frozen|freez\w*|stuck|crash\w*|annoy\w*|broken|boring|loud|quiet|bright|dark|full|tired|hot|hurts?|nerv\w*|ruckelt|hängt|laut|leise|hell|dunkel|langsam|müde|voll|langweilig)\b|^i (?:need|want|would like|['’]?d like|feel like) (?:to (?:hear|listen to) )?(?:some )?music$")
});
/// Not a mere reason: it asks for something itself, or gives something to keep.
static ASKS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\?|\b(?:please|bitte|can you|could you|kannst du|remember|remind|forget|tell|write|note|ask|erinner\w*|merk|schreib\w*|sag)\b"));
/// "When the download is done, pause the music", "skip it if it's boring": a condition, no reason.
static CONDITION: LazyLock<Regex> = LazyLock::new(|| {
    const WHEN: &str = "when(?:ever)?|once|after|before|until|till|while|if|unless|as (?:soon|long) as|(?:every|each) time|wenn|sobald|solange|nachdem|falls|bevor|ehe|bis|während|jedes mal";
    re(&format!(r"(?i)^(?:{WHEN})\b|\b(?:{WHEN})$"))
});
/// An order may end like this and its reason follow without a pause.
static ENDS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)(?:\b(?:it|up|down|off|on|(?:this|that) one|now|please|(?:a|one) (?:bit|little)|percent|bitte|leiser|lauter|aus|an)|\d)$"));
/// What a sentence of an order begins with, or the call that led there would be a guess.
static NAMELESS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:the|this|that|every\w*|all|any\w*|what|which|whatever|some\w*|app|program|window|game|file|tab|der|die|das|den|alle\w*|was)\b"));

/// What such an order may do. A reminder, a message, a note, a search and a task for the
/// workshop take words as they come: there the reason belongs to them.
const DOES: &[&str] = &[
    "call_mute", "close_all_secondary_windows", "close_application", "configure_interface", "control_audio_mixer", "control_jai_interface", "control_music", "control_orb_mode",
    "control_popups", "focus_sounds", "hud_board", "listening_lock", "open_application", "open_jai_view", "party_lyrics", "pc_setting", "room_camera", "screenshot",
    "set_listening_mode", "set_smart_morning_alarm", "sleep_timer", "smart_home", "stop_activity", "tones", "window_management",
];

/// Where a sentence leads without the language model.
fn reads(said: &str) -> Option<(String, Value)> {
    if let Some(args) = crate::later::order(said) {
        return Some((crate::later::TOOL.to_string(), args));
    }
    let found = crate::brain::another_way(said).map(|(_, found)| found).or_else(|| crate::brain::fast_as_said(said))?;
    Some(match found {
        Fast::Intent(Intent::Tool { name, args }) => (name.to_string(), args),
        Fast::Intent(Intent::Silent(action)) => (action.tool.to_string(), action.args),
        Fast::Route(route) => (route.tool.to_string(), route.args),
        // (The PC's power has a dialogue of its own.)
        Fast::Other if crate::system_power::request(said).is_some() => ("(power)".to_string(), Value::Null),
        _ => return None,
    })
}

/// The order, if it is one that may have a reason beside it. `apart`: something stands between
/// the two, a comma or a joining word.
fn carried_out(order: &str, apart: bool) -> Option<(String, Value)> {
    let (tool, args) = reads(order)?;
    let does = match tool.as_str() {
        "(power)" => apart,
        // (Put off: what is put off counts.)
        crate::later::TOOL => return args["order"].as_str().and_then(|order| carried_out(order, apart)).map(|_| (tool, args)),
        // (A song's title may hold such words: "Because I Got High", "Baby, I Love Your Way".)
        "control_music" => args["song_name"].is_null() && !matches!(args["action"].as_str(), Some("play" | "resume") if args["playlist_name"].is_null()) && (apart || args["playlist_name"].is_null()),
        // ("Close the app I'm using" names it by those words.)
        "close_application" | "open_application" if !apart => args["app_name"].as_str().is_some_and(|name| !NAMELESS.is_match(name) && !NAMELESS.is_match(order) && crate::intents::known_app(name)),
        tool => DOES.contains(&tool) && (apart || ENDS.is_match(order)),
    };
    does.then_some((tool, args))
}

/// Whether `why` only says why: no order, or a complaint about the very thing.
fn only_says_why(why: &str, tool: &str) -> bool {
    let (mut clauses, about) = (crate::compound_planner::clauses(why).into_iter(), |found: Option<(String, Value)>| found.map(|(tool, _)| tool));
    let first = clauses.next().map_or(why.to_string(), |(clause, _)| clause);
    let of_first = about(reads(&first));
    static LEST: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:so (?:that )?(?:i|we) (?:don'?t|won'?t|do not) forget|damit (?:ich|wir) (?:es |das )?nicht verg\w+)\b"));
    // (An appointment he tells of is offered for the calendar, and as a reason it is none.)
    (LEST.is_match(&first) || !ASKS.is_match(&first)) && (of_first.as_deref().is_none_or(|other| other == tool || other == crate::missing::TOOL) || COMPLAINT.is_match(&first)) && clauses.all(|(clause, _)| about(reads(&clause)).is_none() && !ASKS.is_match(&clause))
}

/// The order in a sentence that holds its reason as well, or a pause beside its time. None: it is no such
/// sentence.
pub fn order_alone(text: &str) -> Option<String> {
    let whole = crate::later::its_time_plain(text);
    let said = whole.as_deref().unwrap_or(text);
    alone(said).or_else(|| of_its_day(said)).or(whole)
}

/// "What's the weather in three days?", "add the dentist to my calendar in two weeks at eight": whoever is
/// asked about a day knows it by its name or its date. (It was today's weather, and today's appointment.)
fn of_its_day(text: &str) -> Option<String> {
    let of_a_day = |tool: &str| ["get_precise_location_weather", "check_school_schedule", "school_day", "get_calendar_schedule", "create_calendar_event"].contains(&tool);
    let asks = |said: &String| match crate::brain::fast_as_said(said) {
        Some(Fast::Intent(Intent::Tool { name, args })) => of_a_day(name) || args["offer"]["tool"].as_str().is_some_and(of_a_day),
        Some(Fast::Route(route)) => of_a_day(route.tool),
        _ => false,
    };
    let dated = crate::later::by_its_date(text);
    let text = dated.as_deref().unwrap_or(text);
    // ("On Friday at three, add dentist to my calendar": the calendar reads its day behind the order.)
    dated.clone().filter(asks).or_else(|| {
        let (time, order) = text.split_at(crate::later::time_in_front(text)?);
        let (time, order) = (time.trim().to_lowercase(), order.trim_matches([' ', ',', '.', '!']));
        let behind = order.strip_suffix(" ein").map_or_else(|| format!("{order} {time}"), |entered| format!("{entered} {time} ein"));
        Some(behind).filter(|behind| crate::brain::fast_as_said(text).is_none() && asks(behind))
    })
}

/// "Okay, that's enough. What day is it today?": he has fallen silent as Sir spoke, and what is
/// wanted is the rest.
fn after_enough(text: &str) -> Option<&str> {
    static LEAD: LazyLock<Regex> = LazyLock::new(|| re(concat!(
        r"(?i)^(?:(?:ok(?:ay)?|al+ ?right|right|good|great|well|yes|yeah|jay|gut|ja|na gut)[,.!]* +)*",
        r"(?:(?:stop+(?: it| that)?|halt|enough|wait|hold on|that(?:'?s| is) (?:enough|it|fine)(?: (?:for now|for today|news|information|info|details))?|that(?:'?ll| will) do|(?:i )?got it|thanks|thank you|never ?mind(?: that)?|forget it",
        r"|shut up|be quiet|warte|genug|(?:das )?reicht(?: mir)?|danke|verstanden|alles klar|schon gut|vergiss es|ruhe)(?:,? (?:thanks|thank you|danke|jay|sir|please|bitte|now|jetzt))*[,.!;]* *)+[.!;] *(?P<rest>[^\s.!?]+ .+)$")));
    let rest = LEAD.captures(text)?.name("rest")?.as_str();
    (rest.ends_with('?') || crate::brain::fast_as_said(rest).is_some()).then_some(rest)
}

/// Whether what rings is to fall silent as well: "Stop. What time is it?"
pub fn stops_first(text: &str) -> bool {
    static STOPS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:stop+|halt|enough|shut up|quiet|reicht|genug|ruhe)\b"));
    let text = text.trim();
    after_enough(text).is_some_and(|rest| STOPS.is_match(&text[..text.len() - rest.len()]))
}

fn alone(text: &str) -> Option<String> {
    if let Some(rest) = after_enough(text.trim()) {
        return Some(alone(rest).unwrap_or_else(|| rest.to_string()));
    }
    let said = text.trim().trim_end_matches(['.', '!']);
    if let Some(order) = crate::later::waited(said.trim_end_matches('?')).or_else(|| crate::later::at_leisure(said)) {
        return Some(order);
    }
    if said.len() > 240 || said.ends_with('?') || crate::protocols::his_phrase(said).is_some() {
        return None;
    }
    // ("Mach abends um zehn die Musik aus": every evening. An entry and an alarm read it themselves.)
    static EVENINGS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?P<part>morgens|mittags|abends|nachts) (?P<at>um \S+)"));
    static OF_A_DAY: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:heute|gestern|(?:über)?morgen|\w+tags?|mittwochs?|sonnabends?|am|trage?|termin|kalender|weck\w*)\b"));
    if let Some(c) = EVENINGS.captures(said).filter(|_| !OF_A_DAY.is_match(&said.to_lowercase().replace("mittags", ""))) {
        let day = match c["part"].to_lowercase().as_str() {
            "morgens" => "jeden Morgen",
            "mittags" => "jeden Tag",
            "abends" => "jeden Abend",
            _ => "jede Nacht",
        };
        let turned = said.replacen(&c[0], &format!("{day} {}", &c["at"]), 1);
        // ("Schreib Max, ich komme abends um acht": his words.)
        static TEXTS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:(?:hey|jai|bitte),? )*(?:schreibe?|schicke?|sende?|antworte|sage?|notiere?|diktiere?|googl?e|suche?|übersetze?)\b"));
        if turned.to_lowercase().contains("erinner") || !TEXTS.is_match(said) && !crate::later::ends_in_its_text(said) && crate::kit_notes::comes_again(&turned) {
            return Some(turned);
        }
    }
    // ("I have to call Max, remind me at five": what he told is what the reminder is for.)
    if let Some(order) = crate::reminders::of_remark(said, chrono::Local::now()) {
        return Some(order);
    }
    if let Some(c) = BRIEFLY.captures(said).filter(|c| carried_out(&c["order"], true).is_some()) {
        return Some(c["order"].to_string());
    }
    for (shape, joined) in [(&*BECAUSE, true), (&*AFTER, false)] {
        let Some(c) = shape.captures(said) else { continue };
        let (order, why) = (c["order"].trim_end_matches([',', ';']), &c["why"]);
        // ("Pause the music and tell Max I'm late": no reason, but what he is told.)
        static TOLD: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)(?:^|\b(?:and|und|then|dann) )(?:tell|text|write|message|whatsapp|ask|let|sag\w*|schreib\w*|frag\w*) \S+(?: \S+)?$"));
        if CONDITION.is_match(order) || TOLD.is_match(order) {
            continue;
        }
        let Some((tool, _)) = carried_out(order, joined || c.name("mark").is_some()) else { continue };
        if only_says_why(why, &tool) {
            return Some(better(order, if joined { "" } else { why }, &tool));
        }
    }
    let c = BEFORE.captures(said).filter(|c| !CONDITION.is_match(&c["why"]))?;
    let (order, why) = (&c["order"], &c["why"]);
    let named = SUBJECT.captures(why).filter(|c| crate::intents::known_app(&c["what"])).map(|c| IT.replace(order, regex::NoExpand(&c["what"])).into_owned());
    let order = named.as_deref().unwrap_or(order);
    let (tool, _) = carried_out(order, true)?;
    (only_says_why(why, &tool) && crate::compound_planner::clauses(order).len() == 1).then(|| better(order, why, &tool))
}

/// "It's way too loud, turn it down": the complaint says what is meant and by how much, unless
/// the order says so itself.
fn better(order: &str, why: &str, tool: &str) -> String {
    static HOW_MUCH: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\d|\ba (?:bit|little|tad|lot)\b|\b(?:etwas|bisschen|viel)\b"));
    let same = matches!(tool, "control_audio_mixer") && !HOW_MUCH.is_match(order) && reads(why).is_some_and(|(other, _)| other == tool);
    if same { why } else { order }.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_evening_in_german_is_every_evening() {
        let _one = crate::kit::test_lock();
        for (said, tool) in [
            ("Mach abends um zehn die Musik aus", "whenever_rule"),
            ("Sperr den PC abends um zehn", "whenever_rule"),
            ("Spiel morgens um sieben Musik", "whenever_rule"),
            ("Mach mittags um zwölf die Musik an", "whenever_rule"),
            ("Erinnere mich abends um acht an die Tabletten", "reminders"),
            ("Mach um zehn abends die Musik aus", crate::later::TOOL),
        ] {
            assert_eq!(crate::phrasings::route(said).map(|(found, _)| found).as_deref(), Some(tool), "{said}");
        }
        for no in ["Trag Training abends um acht ein", "Schreib Max, ich komme abends um acht", "Weck mich morgens um sieben", "Mach morgen abends um zehn die Musik aus", "Was mache ich abends um zehn?"] {
            assert_eq!(order_alone(no), None, "{no}");
        }
        for (said, order, silent) in [
            ("Okay, that's enough. What day is it today?", "What day is it today?", true),
            ("Stop. What time is it?", "What time is it?", true),
            ("Stop, stop. Read me the news.", "Read me the news.", true),
            ("That's enough news. What time is it?", "What time is it?", true),
            ("Alright, thanks. What day is it today?", "What day is it today?", false),
            ("Das reicht. Wie spät ist es?", "Wie spät ist es?", true),
            ("Danke, das reicht. Öffne Discord.", "Öffne Discord.", true),
        ] {
            assert_eq!((order_alone(said).as_deref(), stops_first(said)), (Some(order), silent), "{said}");
        }
        for no in ["Stop.", "Stop. Stop. Stop.", "Thanks. Bye.", "That's enough music.", "Stop the music. What time is it?", "Thanks for the flowers. They are lovely."] {
            assert!(after_enough(no).is_none() && !stops_first(no), "{no}");
        }
    }

    #[test]
    fn an_order_is_carried_out_without_its_reason() {
        for (said, order) in [
            ("kill discord, it's annoying me", "kill discord"),
            ("close discord, it's lagging", "close discord"),
            ("close discord because it's annoying", "close discord"),
            ("close chrome it's frozen", "close chrome"),
            ("open spotify I need music", "open spotify"),
            ("Discord is lagging, close it.", "close Discord"),
            ("my eyes are tired, stop watching me", "stop watching me"),
            ("skip this song because it's annoying", "skip this song"),
            ("I hate this song, skip it", "skip it"),
            ("set the volume to 20 because it's late", "set the volume to 20"),
            ("pause the music because I have to take a call", "pause the music"),
            ("play my gym playlist, I'm working out", "play my gym playlist"),
            ("play rain sounds so I can sleep", "play rain sounds"),
            ("move my taskbar to the top because it covers my game", "move my taskbar to the top"),
            ("turn on night light at 10 because I need to sleep", "turn on night light at 10"),
            ("turn it up a bit I can't hear it", "turn it up a bit"),
            ("mach leiser, ich telefoniere", "mach leiser"),
            ("mute for a sec", "mute"),
            ("get out of the way for a sec", "get out of the way"),
            ("pause the music for a second", "pause the music"),
            ("mute me on discord real quick", "mute me on discord"),
            // The complaint names the thing and how much.
            ("it's way too loud, turn it down", "it's way too loud"),
            ("Spotify is too loud, turn it down", "Spotify is too loud"),
            ("turn it down, it's too loud", "it's too loud"),
            ("way too loud, turn that down", "way too loud"),
            ("open discord in 5 minutes so I don't forget", "open discord in 5 minutes"),
            ("do some research on solar panels for my roof, I wanna know if it's worth it", "do some research on solar panels for my roof"),
        ] {
            assert_eq!(order_alone(said).as_deref(), Some(order), "{said}");
        }
    }

    #[test]
    fn what_belongs_to_the_order_stays_with_it() {
        for said in [
            // Names, titles and words to keep.
            "close the app I'm using",
            "close the window I have open",
            "play the song because I got high",
            "play Baby, I love your way",
            "play I want it that way",
            "remind me to call Tom because it's his birthday",
            "tell Tom I'm late because of the train",
            "write down that I'm tired because I slept badly",
            "search for why it's cold in space",
            // It waits for something.
            "When the download is done, pause the music",
            "when the song is over, pause the music",
            "Once my game is closed, open spotify",
            "wenn der Download fertig ist, pausiere die Musik",
            "pause the music when it's over",
            "turn it down if it's too loud",
            // Two orders, or none.
            "close discord because it's annoying and open steam",
            "I need to remember to buy milk, open spotify",
            "I'm tired because I stayed up late",
            "it's cold today, isn't it?",
            "open spotify",
            "mute for one second",
            "mute for ten minutes",
        ] {
            assert_eq!(order_alone(said), None, "{said}");
        }
        // A day counted ahead is known by its date.
        let day = |days: i64| (chrono::Local::now().date_naive() + chrono::Duration::days(days)).to_string();
        for (said, tool, key, days) in [
            ("What's the weather in three days?", "get_precise_location_weather", "day", 3),
            ("Will it rain in two days?", "get_precise_location_weather", "day", 2),
            ("Add dentist to my calendar in two weeks at eight", "create_calendar_event", "start_time", 14),
            ("Trag in zwei Wochen um acht Zahnarzt ein", "create_calendar_event", "start_time", 14),
            ("Schedule a meeting with Max in two days at four", "create_calendar_event", "start_time", 2),
            // The day in front, and rough ones.
            ("In two days at three, add dentist to my calendar", "create_calendar_event", "start_time", 2),
            ("In zwei Tagen um drei trag mir Zahnarzt ein", "create_calendar_event", "start_time", 2),
            ("Add dentist to my calendar two weeks from now at eight", "create_calendar_event", "start_time", 14),
        ] {
            let (name, args) = crate::phrasings::route(said).unwrap_or_else(|| panic!("{said}"));
            assert_eq!((name.as_str(), args[key].as_str().and_then(|at| at.split(' ').next())), (tool, Some(day(days).as_str())), "{said}");
            assert!(args["title"].as_str().is_none_or(|title| ["Dentist", "Zahnarzt", "Meeting with Max"].contains(&title)), "{said}: {args}");
        }
        for said in ["Write Max that I'm coming in two days", "Remind me in two days to call Max", "Note that the test is in two weeks", "In two weeks is Christmas"] {
            assert_eq!(order_alone(said), None, "{said}");
        }
        // Its hour stays with it, without the pause.
        for (said, whole) in [
            ("In ten minutes, turn the music off", "In ten minutes turn the music off"),
            ("OK, in half an hour, turn the music off", "OK in half an hour turn the music off"),
            ("Every evening at eight, turn the music down", "Every evening at eight turn the music down"),
            ("Turn the music off, in ten minutes", "Turn the music off in ten minutes"),
            ("Um acht, mach die Musik aus", "Um acht mach die Musik aus"),
        ] {
            assert_eq!(order_alone(said).as_deref(), Some(whole), "{said}");
        }
    }
}
