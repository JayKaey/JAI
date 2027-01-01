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
/// A remark that asks for nothing and stands right behind the order, pause or not: "shut up you are annoying", "stop the timer the pizza is
/// ready", "stopp die Musik meine Mutter ruft an".
static REMARK: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"(?i)^(?P<order>.+?)(?P<mark>\s*[,;.!–—])?\s+(?P<why>(?:(?:you are|you['’]?re|du bist) (?:(?:so|too|really|very|such an?|an?|zu|echt|voll|ganz schön|total) )*(?:annoying|loud|noisy|stupid|dumb|useless|creepy|slow|idiot|pain|moron|nervig|laut|dumm|blöd|doof|anstrengend)",
        r"|you (?:idiot|moron|dummy|clown|talk too much|never shut up)|(?:the|das|die|der) \S+ (?:is|are|ist|sind) (?:(?:already|almost|way|so|too|schon|gleich|fast|viel|zu) )*(?:ready|done|over|finished|here|loud|bright|dark|boring|fertig|vorbei|da|laut|hell|dunkel|langweilig)",
        r"|(?:nobody|no one|someone|somebody|everybody|everyone|mom|mum|dad|my \S+) (?:is|are) (?:watching|listening|calling|sleeping|asleep|coming|home|here|there|talking|trying|at the door|on the phone|waiting)|(?:the )?(?:phone|doorbell) is ringing",
        r"|it['’]?s (?:(?:way|so|too|really|very|just|already|getting|far|much) )*(?:loud|bright|dark|late|annoying|boring|cold|hot|noisy|quiet|freezing)|i (?:don['’]?t|do not) (?:need|want|like) (?:it|that|this)|i can['’]?t (?:see|hear|read|sleep|think|concentrate)",
        r"|this one is (?:boring|terrible|awful|bad|annoying|sad|old)|du (?:nervst|störst|laberst|quatschst|redest zu viel)|(?:das|es|die musik|das lied) (?:nervt|stört|reicht)|(?:das|es|die|der) ist (?:(?:mir|viel|so|zu|echt|voll|schon|ganz schön|total) )*(?:laut|leise|hell|dunkel|spät|früh|kalt|warm|heiß|nervig|langweilig|schlecht|genug|blöd|doof|traurig)",
        r"|(?:niemand|keiner|jemand|mama|papa|meine? \S+) (?:schaut|guckt|hört|schläft|ruft|kommt|nervt|schimpft|meckert)|mir (?:platzt|tut|ist|dröhnt|brummt)|ich (?:hab|habe) (?:hunger|durst|besuch|kopfweh|kopfschmerzen|genug)|ich (?:hasse|mag) (?:es|das|den|die|dich)|ich (?:kann|hör|höre|versteh|verstehe) (?:nichts|dich nicht|so nicht|mich nicht))\b.*)$"
    ))
});
/// Behind a pause he may tell anything: what goes on, who wants what, how it feels.
static TELLS: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"(?i)^(?P<order>[^,;.!?]+?)(?P<mark>\s*[,;.!–—])\s+(?:(?:man|bro|well|sorry|denn) )?(?P<why>(?:",
        r"(?:i|we|he|she|they|it|you|there|this|that)(?:['’](?:m|ve|ll|d|re|s)\b| (?:am|is|are|was|were|have|has|had|can|can['’]?t|could|couldn['’]?t|will|would|want|wanna|need|keep|keeps|feel|feels|think|hate|love|like|lost|forgot|found|just|really|always|don['’]?t|didn['’]?t|already|never|gotta|got|look|looks|sound|sounds|seems?|sucks?|doesn['’]?t|won['’]?t|isn['’]?t|aren['’]?t|said|says|talk|barely|literally|totally|still|only)\b)",
        r"|(?:i|we|he|she|they) \p{L}{2,}\b",
        r"|(?:this|that|these|those|the|my|your|our|his|her|some) [\p{L}'’-]+(?: [\p{L}'’-]+){0,3}?(?:['’]s| (?:is|are|was|were|has|have|keeps?|looks?|sounds?|sucks?|wants?|needs?|hurts?|starts?|begins?|says?|said|just|can|can['’]?t|won['’]?t|doesn['’]?t|don['’]?t|went|came|walked|got|crashed|froze|bothers?|always|never|already|finally|really)\b)",
        r"|(?:everyone|everybody|nobody|no one|someone|somebody|mom|mum|dad|grandma|grandpa|people)(?:['’]s|['’]re)? \S+",
        r"|(?-i:\p{Lu})[\p{L}-]*(?:['’]s \p{L}+(?: \p{L}+)? (?:is|are|was|has)\b|['’]s (?:\p{L}+ing|here|home|asleep|there)\b| (?:is|was|has|wants|says|said|needs|keeps|can|can['’]?t|just|always|never|hates|loves|likes|thinks|told|meinte?|hat|ist|will|sagte?|nervt|kommt|schläft|ruft|braucht|hasst|macht|möchte|wartet|wollte|zeigt|spinnt|hängt)\b)",
        r"|(?:ich|wir|er|sie|es|du|man|mir|uns) \S+|(?:das|die|der|den) (?:(?-i:\p{Lu})|(?:ist|sind|war|waren|hat|haben|nervt|nerven|stört|läuft|laufen|muss|müssen|kann|will|kommt|kommen|gehört|glaubt|sieht|klingt|macht|geht|reicht|braucht|schläft|hört|wird|finde?|mag)\b)",
        r"|(?:da|hier|heute|gleich|jetzt|draußen) (?:ist|hat|sind|war|läuft|kommt|gibts?|haben|geht)\b|(?:mein|meine|unser|unsere) (?-i:\p{Lu})\S* \S+|(?:niemand|keiner|jemand|alle|mama|papa|oma|opa) \S+|sonst \S+|otherwise \S+|or else \S+|in case \S+",
        r").*)$"
    ))
});
/// What he tells changes the order, and is no mere remark: it is taken back, or waits for something; what is to stay as it is, or to go as
/// well; which one he means, and how he wants it. The sentence is read as it stands then.
static CHANGES: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"(?i)\b(?:jok(?:e|es|ing)|kidding|sarcas\w+|not serious|just saying|(?:was|wasn['’]?t) talking|didn['’]?t (?:mean|say)|never said|changed my mind|on second thought|never ?mind|said|says|told|witze?|scherze?|(?:nur|bloß) spaß|you should|du sollst|(?:i|we)(?:['’]ll| will) (?:do|finish|handle|need) (?:it|that|this)|gesagt|sagte?|nee|nein|doch (?:nicht|lieber)|überlegt)\b",
        r"|\b(?:first|later|until|till|after (?:this|that|the|it|i|we|he|she)|when|if|once|unless|as soon as|not (?:yet|done|finished|ready|now)|erst|später|nachher|sobald|wenn|falls|danach|noch nicht|in (?:\S+ ){1,3}(?:seconds?|minutes?|hours?|sekunden?|minuten?|stunden?))\b",
        r"|\b(?:i|we)(?:(?: (?:just|only|really|still))* (?:want|need|prefer)|(?:['’]d| would) (?:like|rather|prefer)) (?:(?:just|only) )?(?:it|them|you|him|her|that|this|another|something|hdmi|\d|a (?:new|second|different)|the (?:other|one))\b",
        r"|\b(?:only|just) (?:want|need|mean|meant) (?:the|my|this|that|one)\b|\bi meant\b|\bi mean (?:the|my|in|at|on|only|just|not)\b|\bich mein(?:e|te)?\b|\b(?:just|only) the\b|\b(?:what|all) (?:i|we) (?:want|need|mean)\b",
        r"|\b(?:ich|wir) (?:will|wollen|möchten?|brauche?n?|hätten?),? (?:(?:nur|lieber|doch) )*(?:es|sie|ihn|noch|lieber|was|etwas|nur|dass)\b|\b(?:brauche?|will|gucke?|schaue?|höre?|spiele?|nutze?) ich (?:ja |doch )?noch\b|\bich (?:gucke?|schaue?|höre?|spiele?|brauche?) (?:(?:das|den|die|es) )?noch\b",
        r"|\bstill (?:want|need\w*|watching|using|playing|listening|reading|working|cooking|eating|recording|streaming|downloading|running|wanted|in (?:the|a) (?:call|game|match|meeting))\b|\bstays (?:on|off|open|as)\b",
        r"|\b(?:leave (?:the|it|them|my)|except|besides|apart from|instead|anbleiben|anlassen|lass|lassen|stattdessen|außer|weiter(?:laufen|spielen)|as well|(?:the|my|that|other) (?:\S+ ){0,2}ones?|auch (?:aus|an|weg|zu|noch))\b",
        r"|^(?:das|die|der|den|the|my|meine?n?) .+ (?:reicht|reichen|genügt|is enough|are enough)\b",
        r"|^(?:das|die|der|den|the|my|meine?n?) \S+ (?:in|im|auf|am|an|von|vom|mit|bei|unter|über|neben|on|at|by|with|of)\b|^(?:das|die|der|den) (?-i:\p{Lu})\S*(?: nicht)?$|\b(?:only|too|also|not|nur|auch)$"
    ))
});
/// "The kitchen can stay on", "it should be blue", "das soll an bleiben": what is to become of a thing. (What he himself has to do is a
/// remark.)
static IS_TO: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"(?i)\b(?:can|could|must|may|will|needs? to|has to|have to) (?:stay|remain|keep|go (?:on|off|out|too)|ring|finish|stop|be)\b|\b(?:should|supposed|soll\w*|darf|dürfen|bleib\w*)\b",
        r"|\b(?:kann|können|muss|müssen) .*\b(?:an|aus|auf|zu|weg|offen|weiter)$"
    ))
});
static HE_HIMSELF: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:i|we|you|ich|wir|du|man)\b"));
/// "Remind me to feed the cat at eight, I always forget": that is no part of what he is reminded of. ("…, I forgot to call Max" is what
/// it is for.)
static FORGETS: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"(?i)^(?P<order>(?:remind me|erinner\w* mich)\b.*? (?:to|about|that|of|ans?|dass|zu) .+?)[,.!] (?:(?:because|cause|or|else|otherwise|sonst|ich|i) )+(?:[\p{L}'’]+ ){0,4}?(?:forget\w*|forgot|vergess\w*)",
        r"(?: (?:it|that|them|this|again|otherwise|always|anyway|everything|things|ich|es|das|den|die|ihn|sie|wieder|immer|alles|sowas|eh))*$"
    ))
});
/// Behind these the clause belongs to the order: "… the moment it's midnight", "… so it's quiet".
static TIED: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i)\b(?:the (?:moment|minute|second|day|night)|time|in case|though|that|which|who|what|whatever|where|how|so|than|like|and|or|but|sure|dass|was|wer|wie|wo|und|oder|aber|damit|sodass)$")
});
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
    re(r"(?i)\b(?:lag\w*|slow|frozen|freez\w*|stuck|crash\w*|annoy\w*|broken|boring|loud|quiet|bright|dark|full|tired|hot|hurts?|nerv\w*|ruckelt|hängt|laut|leise|hell|dunkel|langsam|müde|voll|langweilig|can['’]?t (?:hear|see|read|sleep|think|concentrate)|(?:hör|seh|versteh|schlaf)\w* (?:\S+ ){0,3}?nichts?)\b|^i (?:need|want|would like|['’]?d like|feel like) (?:to (?:hear|listen to) )?(?:some )?music$")
});
/// Not a mere reason: it asks for something itself, or gives something to keep.
static ASKS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\?|\b(?:please|bitte|can you|could you|kannst du|remember|remind|forget|tell|write|note|ask|erinner\w*|merk|schreib\w*|sag)\b"));
/// "When the download is done, pause the music", "skip it if it's boring": a condition, no reason.
static CONDITION: LazyLock<Regex> = LazyLock::new(|| {
    const WHEN: &str = "when(?:ever)?|once|after|before|until|till|while|if|unless|as (?:soon|long) as|(?:every|each) time|wenn|sobald|solange|nachdem|falls|bevor|ehe|bis|während|jedes mal";
    re(&format!(r"(?i)^(?:{WHEN})\b|\b(?:{WHEN})$"))
});
/// An order may end like this and its reason follow without a pause.
static ENDS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)(?:\b(?:it|up|down|off|on|(?:this|that) one|now|please|(?:a|one) (?:bit|little)|percent|quieter|louder|bitte|leiser|lauter|aus|an)|\d)$"));
/// What a sentence of an order begins with, or the call that led there would be a guess.
static NAMELESS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:the|this|that|every\w*|all|any\w*|what|which|whatever|some\w*|app|program|window|game|file|tab|der|die|das|den|alle\w*|was)\b"));

/// What such an order may do. A reminder, a message, a note, a search and a task for the
/// workshop take words as they come: there the reason belongs to them. (And what he tells beside a question
/// about the weather may be its place or its day.)
const DOES: &[&str] = &[
    "(time)", "(date)", "call_mute", "check_all_communications", "close_all_secondary_windows", "close_application", "close_native_window", "configure_interface", "control_audio_mixer",
    "control_jai_interface", "control_music", "control_orb_mode", "control_popups", "focus_sounds", "hud_board", "light_talk", "listening_lock", "media_and_volume_control", "open_application",
    "open_jai_view", "party_lyrics", "pc_setting", "remove_widget", "room_camera", "screenshot", "set_listening_mode", "set_smart_morning_alarm", "sleep_timer", "smart_home", "stop_activity",
    "telephone", "timer_left", "tones", "tv", "window_management",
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
        Fast::Intent(Intent::Time) => ("(time)".to_string(), Value::Null),
        Fast::Intent(Intent::Date) => ("(date)".to_string(), Value::Null),
        // (The PC's power has a dialogue of its own.)
        Fast::Other if crate::system_power::request(said).is_some() => ("(power)".to_string(), Value::Null),
        _ => return None,
    })
}

/// The order, if it is one that may have a reason beside it. `apart`: something stands between
/// the two, a comma or a joining word.
fn carried_out(order: &str, apart: bool) -> Option<(String, Value)> {
    static OFF: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:mach|schalt|stell)\w* .*\baus$"));
    static HIM: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:jay|jai|yourself|dich)\b"));
    let (tool, args) = reads(order)?;
    let does = match tool.as_str() {
        "(power)" => apart,
        // (Put off: what is put off counts.)
        crate::later::TOOL => return args["order"].as_str().and_then(|order| carried_out(order, apart)).map(|_| (tool, args)),
        // (A song's title may hold such words: "Because I Got High", "Baby, I Love Your Way".)
        "control_music" => args["song_name"].is_null() && !matches!(args["action"].as_str(), Some("play" | "resume") if args["playlist_name"].is_null()) && (apart || args["playlist_name"].is_null()),
        // ("Mach das aus" may be anything that runs, and no program.)
        "close_application" if args["app_name"] == "it" && OFF.is_match(order) => false,
        // (A bare "turn off" or "quit" beside a remark may mean something else than him.)
        "shutdown_jai" => apart && HIM.is_match(order),
        "control_jai_lifecycle" => apart && args["action"] != "restart_jai",
        // (A list takes words as they come; a timer doesn't.)
        "create_or_update_widget" => apart && args["add_items"].is_null() && args["type"] != "Checklist",
        "reminders" => apart && args["action"] == "cancel",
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
    if let Some(c) = FORGETS.captures(said) {
        return Some(c["order"].to_string());
    }
    // (Whether the two count as apart with no pause between them, and whether a word joins them.)
    for (shape, apart, joined) in [(&*BECAUSE, true, true), (&*AFTER, false, false), (&*REMARK, true, false), (&*TELLS, true, false)] {
        let Some(c) = shape.captures(said) else { continue };
        let (order, why, paused) = (c["order"].trim_end_matches([',', ';']), &c["why"], c.name("mark").is_some());
        // ("Pause the music and tell Max I'm late": no reason, but what he is told.)
        static TOLD: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)(?:^|\b(?:and|und|then|dann) )(?:tell|text|write|message|whatsapp|ask|let|sag\w*|schreib\w*|frag\w*) \S+(?: \S+)?$"));
        // ("Close the app my brother is talking in" names it by that; and "close that" ends in no such word.)
        static WHICH: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:app|program|programm|window|fenster|game|spiel|tab)$"));
        static OF_IT: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:it['’]?s|i (?:don['’]?t|do not) (?:need|want|like) (?:it|that|this))\b"));
        let tied = TIED.is_match(order) && order.split_whitespace().nth(2).is_some() || apart && !joined && !paused && WHICH.is_match(order) && !OF_IT.is_match(why);
        // ("I wanna know if it's worth it" is no condition.)
        static WHETHER: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(know|see|wonder|sure|check|care)s? if\b"));
        let changes = || CHANGES.is_match(&WHETHER.replace_all(why, "$1")) || IS_TO.is_match(why) && !HE_HIMSELF.is_match(why) || crate::typos::goes_on(why);
        if CONDITION.is_match(order) || tied || TOLD.is_match(order) || !joined && changes() {
            continue;
        }
        // ("Mach das Lied weg": written out without the remark behind it.)
        let found = carried_out(order, apart || paused).map(|found| (order.to_string(), found)).or_else(|| {
            let plain = crate::typos::normalize_user_input_typos(order);
            (plain != order).then(|| carried_out(&plain, apart || paused)).flatten().map(|found| (plain, found))
        });
        let Some((order, (tool, args))) = found else { continue };
        // ("Turn on the TV, I want to watch the news": what is to be on.)
        static WATCHES: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:want|wanna|need|like|möchten?|will|wollen) .*\b(?:watch|see|sehen|schauen|gucken)\b|\b(?:hdmi|channel|kanal|sender)\b"));
        if only_says_why(why, &tool) && !(tool == "tv" && WATCHES.is_match(why)) {
            return Some(if !joined && says_more(&order, why, &args) { why.to_string() } else { order });
        }
    }
    let c = BEFORE.captures(said).filter(|c| !CONDITION.is_match(&c["why"]))?;
    let (order, why) = (&c["order"], &c["why"]);
    let named = SUBJECT.captures(why).filter(|c| crate::intents::known_app(&c["what"])).map(|c| IT.replace(order, regex::NoExpand(&c["what"])).into_owned());
    let named = named.as_deref().unwrap_or(order);
    let (tool, args) = carried_out(named, true)?;
    (only_says_why(why, &tool) && crate::compound_planner::clauses(order).len() == 1).then(|| if says_more(order, why, &args) { why } else { named }.to_string())
}

/// "It's way too loud, turn it down", "turn it down, the TV is too loud": the complaint says what is meant and by how
/// much, unless the order says so itself. (`args`: the order's.)
fn says_more(order: &str, why: &str, args: &Value) -> bool {
    static HOW_MUCH: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\d|\ba (?:bit|little|tad|lot)\b|\b(?:etwas|bisschen|viel)\b"));
    // ("Turn the music down, it's too loud" names the thing itself.)
    static NAMES_NONE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:it|that|es)\b|^(?:(?:mach|dreh|stell)e? )?(?:(?:das|mal|bitte) )*(?:leiser|lauter)$|^(?:louder|quieter)$"));
    let step = |args: &Value| ["delta", "by"].iter().find_map(|by| args[by].as_f64());
    // (Both the same way: "turn it up, the TV is too loud" is no order to the TV.)
    !HOW_MUCH.is_match(order) && NAMES_NONE.is_match(order) && step(args).is_some_and(|by| reads(why).is_some_and(|(_, told)| step(&told).is_some_and(|told| told * by > 0.0)))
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
            ("turn the music down, it's too loud", "turn the music down"),
            // A remark right behind it, pause or not.
            ("shut up you are annoying", "shut up"),
            ("go to sleep, you're annoying", "go to sleep"),
            ("halt die Klappe, du nervst", "halt die Klappe"),
            ("stop the timer the pizza is ready", "stop the timer"),
            ("mach die Musik leiser die ist zu laut", "mach die Musik leiser"),
            ("stopp die Musik meine Mutter ruft an", "stopp die Musik"),
            // Whatever goes on, behind a pause.
            ("Turn off the lights in my room, Lisa's sleeping", "Turn off the lights in my room"),
            ("Open the calculator, I can't do this maths", "Open the calculator"),
            ("Stop the timer, you're getting on my nerves", "Stop the timer"),
            ("Turn the volume down to zero, Tom's video is doing my head in", "Turn the volume down to zero"),
            ("Setz die Lautstärke auf fünfundzwanzig, Papa schläft schon oben", "Setz die Lautstärke auf fünfundzwanzig"),
            ("Dimm das Licht, sonst krieg ich Kopfschmerzen", "Dimm das Licht"),
            ("Remind me to feed the cat at eight tonight, I always forget", "Remind me to feed the cat at eight tonight"),
            ("Erinner mich heute Abend an den Zahnarzt, sonst vergess ich den wieder", "Erinner mich heute Abend an den Zahnarzt"),
            ("Remind me to call Max, otherwise I'll forget", "Remind me to call Max"),
            ("way too loud, turn that down", "way too loud"),
            // The complaint names what the order doesn't.
            ("turn it down, the TV is too loud", "the TV is too loud"),
            ("leiser, der Fernseher ist zu laut", "der Fernseher ist zu laut"),
            ("turn the music down, I can't hear the game", "turn the music down"),
            ("turn the TV down I can't hear you", "turn the TV down"),
            ("mach das leiser, Spotify ist zu laut", "Spotify ist zu laut"),
            ("turn it up, the TV is too loud", "turn it up"),
            ("Set the volume to thirty percent, that's how I like it", "Set the volume to thirty percent"),
            ("Call Lisa, I miss her", "Call Lisa"),
            // What he himself has to do, and what is told of others.
            ("turn off the TV, I have to be up at six", "turn off the TV"),
            ("turn off the lights it's too bright", "turn off the lights"),
            ("turn off the TV, I have school tomorrow", "turn off the TV"),
            ("close that window I don't need it", "close that window"),
            ("Mach das Lied weg, das nervt", "nächstes Lied"),
            ("Delete the dentist reminder, I already booked it", "Delete the dentist reminder"),
            ("Lösch den Timer, die Pizza ist fertig", "Lösch den Timer"),
            ("shut down Jay you are annoying me", "shut down Jay"),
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
            "lock the PC the moment it's midnight",
            "turn off the lights, when I'm gone",
            "close the app that's too loud",
            // What he tells means something of its own, or is a message, a search, a title.
            "turn off the lights, I'm going to bed",
            "turn the music down, I can't hear you and open discord",
            "mute discord, open spotify",
            "text Max that it's late, I'm tired",
            "google why the sky is blue, I need it for school",
            "play Baby, It's Cold Outside",
            "my brother is home, he's annoying",
            // It is no remark that takes the order back, moves it, or says what is to stay, which one and how (the review of 2027-01-01).
            "turn off the lights, but the kitchen can stay on",
            "turn off all the lights, the bedroom one can stay on",
            "Mach die Lichter aus, aber die Küche nicht",
            "Mach alle Lichter aus, die Küche kann anbleiben",
            "close Discord, that was a joke",
            "turn off the lights, I was talking to my dad",
            "mach das Licht aus, ich mach nur Witze",
            "mach den Fernseher aus, ich will dass er um elf aus ist",
            "close Discord, we'll do that after dinner",
            "turn off the TV, I want it off at eleven",
            "turn off the TV, I'm still watching",
            "turn off the lights, I still need the one on my desk",
            "close Discord, Max is still in the call",
            "close Steam, but I want to finish this match first",
            "shut down, but the download has to finish first",
            "shut down the PC, the download is done in ten minutes",
            "mach das Licht aus, das Licht in der Küche",
            "mach das Licht an, das Rote",
            "Licht auf blau, ich mein natürlich grün",
            "turn off all the lights, Lena is still reading in her room",
            "turn the volume down, my call comes through fine already so just the music",
            "mach das Licht an, es soll rot sein",
            "turn on the lights, we need them red",
            "turn on the TV, I want to watch Netflix",
            "stop the timer, I need a new one for ten minutes",
            "turn off the lights, I'm tired and write me a poem",
            // A bare order that may mean something else than him, and what is no program.
            "mach aus, der Wecker nervt",
            "quit, this game is boring",
            "restart, the TV is frozen",
            "mach das aus, der Wecker nervt",
            "close the app my brother is talking in",
            // What is told belongs to it: a place, a day, a list, what he is reminded of.
            "weather please, I'm in Berlin tomorrow",
            "add milk to the shopping list, we need eggs too",
            "remind me at eight, I forgot to call Max",
            "Erinnere mich an Lisas Geburtstag, ich vergesse ihn jedes Jahr am 3. Mai",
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
