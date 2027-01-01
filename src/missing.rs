//! An order that lacks one thing ("set a timer", "wake me up tomorrow", "remind me to call Max",
//! "send Max a message"): he asks for it, and Sir's next words complete the order, with his name
//! or without. (The language model guessed instead: a timer without a length became one of ten
//! minutes.) Read last of all, so only what no other rule understood whole comes here.

use crate::pattern::{re, Regex};
use serde_json::{json, Value};
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub const TOOL: &str = "ask_for_detail";
/// The tools of the games he plays with Sir.
pub const GAMES: &str = "chess|song_quiz|drill|light_talk";
/// How long he waits for the answer once he has asked.
const WAITS: Duration = Duration::from_secs(20);

#[derive(Clone)]
struct Open {
    /// The orders the answer completes at its "{}"; the first he understands is the one.
    orders: Vec<String>,
    tool: String,
    until: Instant,
}

static OPEN: Mutex<Option<Open>> = Mutex::new(None);

fn open() -> MutexGuard<'static, Option<Open>> {
    OPEN.lock().unwrap_or_else(|e| e.into_inner())
}

const A: &str = "(?:(?:a|an|another|the|my|ein|eine|einen|den|meinen|noch einen)\\s+)?";
const SET: &str = "(?:(?:set|start|create|make|give|stell|stelle|starte|mach|mache)\\s+(?:me\\s+|mir\\s+)?)";
/// The order an answer to "Of what, and when?" completes: it may still lack its time.
const TO_REMIND: &str = "remind me to {}";
const DAY: &str = "(?P<day>today|tomorrow|heute|morgen|(?:on\\s+|am\\s+)?(?:mon|tues|wednes|thurs|fri|satur|sun)day|(?:am\\s+)?(?:mon|diens|donners|frei|sams|sonn)tag|(?:am\\s+)?mittwoch)";

/// Asked where a "before" is all he said of the time.
const BEFORE_WHAT: &str = "Before what, Sir?";
/// (Its moment is said: "remind me every hour.")
pub(crate) const OF_WHAT: &str = "Of what, Sir?";

/// (what lacks something, what he asks, the orders the answer completes, their tool)
static LACKS: LazyLock<Vec<(Regex, &str, &[&str], &str)>> = LazyLock::new(|| {
    vec![
        (re(r"^close (?:everything|all(?: the)?(?: windows| programs| apps)?) (?:that )?i (?:dont|do not) (?:need|use)(?: anymore| any more| right now)?$"), "What may stay open, Sir?", &["close everything except {}"], "close_applications"),
        (
            re(&format!(r"^{SET}{A}(?:sleep\s?timer|einschlaftimer|schlaftimer)$")),
            "For how long, Sir?",
            &["set a sleep timer for {}", "set a sleep timer for {} minutes"],
            "sleep_timer",
        ),
        (
            re(&format!(r"^{SET}{A}(?:(?P<a>[a-zäöüß]+?)[\s-]?)?(?:timer|countdown)(?:\s+(?:for|für)\s+(?:the|my|some|die|den|das|meine|meinen|mein)\s+(?P<b>[a-zäöüß]+))?$|^put\s+(?:the|my|some)\s+(?P<c>[a-z]+)\s+on\s+a\s+timer$")),
            "For how long, Sir?",
            &["set a <> timer for {}", "set a <> timer for {} minutes"],
            "create_or_update_widget",
        ),
        (
            re(&format!(r"^(?:{SET}{A}(?:new\s+|neuen\s+)?(?:alarm|alarm\s+clock|wecker)|(?:turn|switch)\s+(?:on\s+(?:my|the|an)\s+(?:morning\s+)?alarm|(?:my|the)\s+(?:morning\s+)?alarm\s+on)|wake\s+me(?:\s+up)?|weck(?:e)?\s+mich)(?:\s+(?:for\s+|für\s+)?{DAY})?$")),
            "At what time, Sir?",
            &["wake me up <> {}", "wake me up <> at {}"],
            "set_smart_morning_alarm",
        ),
        (re(r"^(?:remind\s+me|set\s+(?:me\s+)?a\s+reminder|erinnere?\s+mich)$"), "Of what, and when, Sir?", &[TO_REMIND, "remind me {}", "remind me about {}"], "reminders"),
        // "Remind me again in an hour", and nothing has rung.
        (
            re(r"^(?:remind\s+me|erinnere?\s+mich)\s+(?:again|once\s+more|nochmal|noch\s+mal|noch\s+einmal|wieder)\s+(?P<a>(?:in|after|at|um|nach)\s+\S+(?:\s+\S+){0,2}|tomorrow|tonight|morgen)$"),
            OF_WHAT,
            &["remind me <> to {}", "remind me <> about {}"],
            "reminders",
        ),
        // "Remind me every hour."
        (
            re(concat!(
                r"^(?P<a>(?:remind\s+me|erinnere?\s+mich)\s+(?:(?:tomorrow|morgen|heute)\s+)?(?:hourly|daily|weekly|monthly|stündlich|täglich|wöchentlich|monatlich|(?:every|each|alle|jede[nrs]?)\s+(?:\S+\s+){0,2}",
                r"(?:minutes?|hours?|days?|weeks?|months?|years?|morning|evening|night|tomorrow|\w+day|minuten?|stunden?|tage?|wochen?|monate?|jahre?|morgen|abend|\w+(?:tag|woch)))",
                r"(?:\s+(?:at|um)\s+\S+(?:\s+(?:am|pm|uhr|o'?clock))?)?)$"
            )),
            OF_WHAT,
            &["<> to {}", "<> {}", "<> of {}"],
            "reminders",
        ),
        // "Remind me when I'm back."
        (
            re(r"^(?P<a>remind\s+me\s+(?:when|once|as\s+soon\s+as)\s+i(?:'?m|\s+am|\s+come|\s+get)\s+(?:back|home)(?:\s+(?:home|again))?|erinnere?\s+mich\s+(?:wenn|sobald)\s+ich\s+(?:wieder\s+)?(?:da|zurück|zuhause|zu\s+hause)\s+bin)$"),
            OF_WHAT,
            &["<> to {}", "<> {}", "<> of {}"],
            "reminders",
        ),
        (
            re(r"^(?P<a>(?:remind\s+me|erinnere?\s+mich|(?:set|create|add|make|give|i\s+need|i\s+want)\s+(?:me\s+)?(?:a|another)\s+reminder)\s+(?:to|about|of|that|for|an|ans|daran)\s+.+)$|^(?P<b>(?:don'?t|do\s+not|never)\s+let\s+me\s+forget\s+.+)$"),
            "When, Sir?",
            &["<> {}", "<> at {}", "<> in {}"],
            "reminders",
        ),
        (
            re(r"^(?P<a>(?:remind|notify|alert|warn)\s+me\s+(?:(?:an?|one|two|three|five|ten|fifteen|twenty|thirty|\d+|half\s+an)\s+(?:hours?|minutes?|days?|weeks?)|the\s+(?:day|evening|night))\s+before)(?:\s+(?:it|that|then))?$"),
            BEFORE_WHAT,
            &["<> {}", "<> my {}"],
            "reminders",
        ),
        // ("Remind me later to call Max.")
        (re(r"^(?:remind\s+me|erinnere?\s+mich)\s+(?:later|soon|some\s?time|später|bald|irgendwann)(?:\s+(?P<a>(?:to|that|about|of|an|ans|daran)\s+.+))?$"), "When, Sir?", &["remind me {} <>", "remind me at {} <>", "remind me in {} <>"], "reminders"),
        // ("Before Christmas" is no time to ring at.)
        (re(r"^(?:remind\s+me|erinnere?\s+mich)\s+(?:before|after|vor|nach)\s+.+?\s+(?P<a>(?:to|about|an|ans|daran)\s+.+)$"), "When, Sir?", &["remind me {} <>", "remind me at {} <>", "remind me in {} <>"], "reminders"),
        (
            re(r"^(?:take|make|write|add|start)\s+(?:a|another|me\s+a)\s+(?:quick\s+|new\s+)?note$|^(?:mach|mache|schreib|schreibe)\s+(?:dir\s+|mir\s+)?(?:eine|ne|noch\s+eine)\s+notiz$"),
            "What shall it say, Sir?",
            &["note: {}"],
            "notebook",
        ),
        (
            re(r"^(?:send|write)\s+(?:a\s+)?(?:whatsapp\s+)?(?:message|text)\s+to\s+(?P<a>[^\s:]+)$|^(?:send|write)\s+(?P<b>[^\s:]+)\s+a\s+(?:whatsapp\s+)?(?:message|text)$|^(?:message|text)\s+(?P<c>[^\s:]+)$|^(?:schick|schicke|schreib|schreibe)\s+(?P<d>[^\s:]+)\s+eine\s+(?:whatsapp[\s-]?)?nachricht$"),
            "What shall it say, Sir?",
            &["send <> a message: {}"],
            "send_whatsapp_message",
        ),
        (
            re(r"^(?:add|note(?:\s+down)?|write\s+down|put\s+down|save)\s+(?:(?:my|some|the|a|new)\s+)*homework$|^(?:schreibe?\s+(?:meine\s+|die\s+)?hausaufgaben\s+auf|notiere?\s+(?:meine\s+|die\s+)?hausaufgaben)$"),
            "Which subject, and what is it, Sir?",
            &["note my homework {}", "note my homework in {}"],
            "school_day",
        ),
        (re(r"^(?:set|change|put|adjust|stell|stelle)\s+(?:the|my|die)\s+(?:volume|lautstärke)$"), "To how much, Sir?", &["set the volume to {}"], "control_audio_mixer"),
        (re(r"^(?:set|change|adjust|stell|stelle)\s+(?:the|my|die)\s+(?:screen\s+|monitor\s+)?(?:brightness|helligkeit)$"), "To how much, Sir?", &["set the brightness to {}"], "monitor_brightness"),
        (re(r"^(?:change|switch|set)\s+(?:the|my|your)\s+(?:theme|colou?r\s+theme)$"), "To which one, Sir?", &["change the theme to {}", "{} theme"], "configure_interface"),
        (
            re(r"^(?:add|put)\s+(?:(?:something|an?\s+(?:new\s+)?(?:item|entry|thing)|one\s+more\s+thing|things|items)\s+)?(?:to|on)\s+(?:(?:my|the)\s+)?(?P<a>(?:shopping\s+|grocery\s+|packing\s+|to\s?do\s+|to-do\s+)?list)$|^(?:setz|setze|schreib|schreibe|pack)\s+(?:etwas|was)\s+auf\s+(?:meine|die)\s+(?P<b>liste|einkaufsliste|to-do-liste)$"),
            "What shall I add, Sir?",
            &["add {} to my <>"],
            "create_or_update_widget",
        ),
        (
            re(r"^(?:(?:i\s+(?:want|need|have|would\s+like)\s+to|id\s+like\s+to|lets)\s+)?(?:make|create|start|begin|write|add|open|set\s+up)\s+(?:me\s+)?(?:a|an|another)\s+(?:new\s+|empty\s+)?list$|^(?:a\s+)?new\s+list$|^(?:mach|mache|erstell|erstelle|schreib|schreibe)\s+(?:mir\s+)?(?:eine|ne)\s+(?:neue\s+)?liste$|^neue\s+liste$"),
            "What shall it be called, Sir?",
            &["make a list called {}"],
            "create_or_update_widget",
        ),
        (
            re(r"^(?:add|create|make|set|new|put|schedule|plan)\s+(?:an?\s+|the\s+)?(?:new\s+)?(?:calendar\s+)?(?:event|appointment|entry|meeting)(?:\s+(?:to|in|on|for)\s+(?:my|the)\s+(?:calendar|schedule|agenda))?$|^(?:erstell|erstelle|mach|mache|leg|lege|trag|trage)\s+(?:mir\s+)?(?:einen|ein|den)\s+(?:neuen\s+|neues\s+)?(?:termin|ereignis|treffen)(?:\s+(?:an|ein))?$"),
            "What is it, and when, Sir?",
            &["create an event called {}"],
            "create_calendar_event",
        ),
        (
            re(r"^(?:add|create|make|set\s+up|put|schedule|plan)\s+(?:an?\s+|the\s+)?(?:new\s+)?(?:event|appointment)\s+(?:called|named)\s+(?P<a>.+)$|^(?:add|put)\s+(?P<b>.+)\s+(?:to|on|in)\s+(?:my|the)\s+(?:calendar|schedule|agenda)$"),
            "When, Sir?",
            &["create an event called <> {}", "create an event called <> on {}", "create an event called <> at {}"],
            "create_calendar_event",
        ),
        (
            re(r"^(?:clear|empty|wipe|erase|reset|delete|cancel|clean\s+up)\s+(?:everything\s+(?:on|in|from)\s+|(?:out\s+)?)?(?:my\s+|the\s+)?(?:whole\s+|entire\s+)?(?:calendar|schedule|agenda)(?:\s+(?:clean|empty|completely|entirely))?$|^(?:clear|cancel|delete|remove)\s+(?:all\s+)?(?:of\s+)?my\s+(?:appointments|meetings|events)$"),
            "For which day, Sir?",
            &["clear my calendar for {}", "delete the {} appointment", "delete {}"],
            "modify_or_delete_calendar_event",
        ),
        (
            re(r"^(?:cancel|delete|remove|erase|clear|wipe|call\s+off|get\s+rid\s+of)\s+(?:(?:an?|my|the|one|of|some)\s+)*(?:(?:appointments?|events?|meetings?|calendar\s+(?:entry|entries|events?|items?|appointments?|meetings?))(?:\s+(?:from|off|on|in|of)\s+(?:(?:my|the)\s+)?(?:calendar|schedule|agenda))?|(?:something|an\s+entry|entry|entries)\s+(?:from|off|on|in|of)\s+(?:(?:my|the)\s+)?(?:calendar|schedule|agenda))$|^(?:lösche|lösch)\s+(?:meinen|den|einen)\s+termin$"),
            "Which appointment, Sir?",
            &["delete the {} appointment", "delete {}"],
            "modify_or_delete_calendar_event",
        ),
        // ("Move my meeting to nine tomorrow", with several of them.)
        (
            re(r"^(?:move|reschedule|shift|postpone|push|verschieb|verschiebe|verleg|verlege)\s+(?:my|the|an|meinen|den)\s+(?:appointment|meeting|event|termin)\s+(?:to|until|till|for|on|auf)\s+(?P<a>.+)$"),
            "Which appointment, Sir?",
            &["move the {} appointment to <>"],
            "modify_or_delete_calendar_event",
        ),
        (
            re(r"^(?:turn|switch|shut)\s+(?:off\s+(?:everything|it\s+all|all)|(?:everything|it\s+all)\s+off)(?:\s+(?:except|but|apart\s+from|besides|other\s+than)\s+(?:for\s+)?(?:the\s+|my\s+)?(?:lights?|lamps?|music|tv|pc|computer|screens?|monitors?|radio|heating)\b.*)?$|^(?:(?:mach|mache|schalt|schalte)\s+)?alles\s+(?:aus|ab)(?:\s+(?:außer|bis\s+auf)\s+(?:de[mnr]\s+|die\s+|das\s+)?(?:licht(?:er)?|lampen?|musik|fernseher|pc|rechner|computer|bildschirm\w*|radio|heizung)\b.*)?$"),
            "The music, the screens or the PC, Sir?",
            &["turn off {}", "turn off the {}"],
            "control_music|monitor_brightness|smart_home|(power)",
        ),
        (re(r"^(?:play|start|put\s+on)\s+(?:a|my|the|one\s+of\s+my)\s+playlists?$|^(?:spiel|spiele|starte?)\s+(?:eine|meine|die)\s+playlist$"), "Which one, Sir?", &["play the playlist {}"], "control_music"),
        (re(r"^(?:play|start)\s+(?:a|my|the|one\s+of\s+my)\s+playlists?\s+(?:on\s+shuffle|shuffled|in\s+shuffle(?:\s+mode)?)$|^(?:spiel|spiele|starte?)\s+(?:eine|meine|die)\s+playlist\s+(?:auf|im|mit)\s+shuffle$"), "Which one, Sir?", &["shuffle my {} playlist"], "control_music"),
        (re(r"^(?:open|start|launch)\s+(?:an|a|some)\s+(?:app|application|program|website)$"), "Which one, Sir?", &["open {}"], "open_application"),
        (
            re(r"^(?:(?:lets|let s|let's|can we|shall we|do you want to|you want to|wanna|i want to|i d like to|id like to|i'd like to)\s+)?play\s+(?:a|some|another)\s+games?(?:\s+(?:with|against)\s+(?:me|you|us(?:\s+all)?|all\s+of\s+us|my\s+(?:friends|guests)|every(?:one|body)|each\s+other)|\s+together)?$|^(?:spiel|spiele)\s+(?:ein|noch\s+ein)\s+spiel\s+mit\s+(?:mir|uns(?:\s+allen)?|meinen\s+freunden)$|^(?:lass|lasst)\s+uns\s+(?:ein\s+spiel|was|etwas)\s+(?:zusammen\s+)?spielen$|^(?:spielen|spiel)\s+wir\s+(?:ein\s+spiel|was|etwas)$"),
            "Chess, guess the song, the capitals or a riddle, Sir?",
            &["play {}", "{}", "quiz me on {}", "tell me {}", "tell me a {}"],
            GAMES,
        ),
    ]
});

pub fn command(s: &str) -> Option<Value> {
    // ("Remind me to call Max when I get home": that is a when.)
    static UNTIL: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:when|once|if|whenever|before|after|while|until|every|wenn|sobald|bevor|nachdem|falls|jeden|jede)\b"));
    const NOBODY: &[&str] = &["him", "her", "them", "me", "you", "it", "us", "someone", "somebody", "everyone", "ihm", "ihr", "ihnen", "mir", "jemandem"];
    LACKS.iter().find_map(|(lacks, question, orders, tool)| {
        let c = lacks.captures(s)?;
        let named = ["a", "b", "c", "d", "day"].iter().find_map(|n| c.name(n)).map_or("", |m| m.as_str());
        // (What has just rung rings again.)
        if *question == OF_WHAT && crate::reminders::again(s).is_some() {
            return None;
        }
        // ("Add it to my calendar": what "it" is, the conversation knows.)
        // (A pomodoro says its length by its name.)
        if ["it", "that", "this", "them", "these", "those", "pomodoro"].contains(&named) {
            return None;
        }
        // ("Remind me to call Max at five" says when.)
        if *tool == "reminders" && ![BEFORE_WHAT, OF_WHAT].contains(question) && (UNTIL.is_match(named) || crate::reminders::says_when(s)) || *tool == "send_whatsapp_message" && NOBODY.contains(&named) {
            return None;
        }
        let orders: Vec<String> = orders.iter().map(|order| order.replace("<>", named).split_whitespace().collect::<Vec<_>>().join(" ")).collect();
        Some(json!({"question": question, "orders": orders, "tool": tool}))
    })
}

pub fn run(args: &Value) -> Result<String, String> {
    let question = args["question"].as_str().unwrap_or("What exactly, Sir?");
    // (Something to offer, not to ask for: his yes carries it out.)
    if let Some(tool) = args["offer"]["tool"].as_str() {
        crate::ask_first::hold(question, tool, &args["offer"]["args"], question);
        return Ok(crate::kit::say(question, question));
    }
    let orders = args["orders"].as_array().map(|all| all.iter().filter_map(|o| o.as_str().map(str::to_string)).collect()).unwrap_or_default();
    let speaking = Duration::from_millis(question.chars().count() as u64 * 66);
    *open() = Some(Open { orders, tool: args["tool"].as_str().unwrap_or("").to_string(), until: Instant::now() + speaking + WAITS });
    Ok(crate::kit::say(question, question))
}

/// Whether he has just asked for a missing word.
pub fn waits() -> bool {
    open().as_ref().is_some_and(|o| o.until > Instant::now())
}

/// Whether these words only let his question go: "never mind", "no", "forget it".
pub fn let_go(text: &str) -> bool {
    waits() && dismissed(text)
}

fn dismissed(text: &str) -> bool {
    static DISMISSED: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:jai[,\s]+)?(?:(?:just\s+|please\s+)?(?:cancel|forget|drop|leave|scrap)(?:\s+(?:it|that|this))?|(?:just\s+|please\s+)?skip\s+(?:it|that|this)|nothing|nobody|no\s+one|nichts|niemand(?:em)?|vergiss\s+(?:es|das)|abbrechen|lass\s+es)(?:\s+(?:please|sir|jai))?$"));
    let said = text.trim().trim_end_matches(['.', '!', '?', ',']);
    crate::intents::is_negation(said) || DISMISSED.is_match(said) || crate::intent_engine::is_cancel(said)
}

/// Whether these words are the answer he waits for.
pub fn would_answer(text: &str) -> bool {
    // (Never with the lock held: to read the whole order is to ask every router.)
    let asked = open().clone();
    // (And what is said to someone else in the room is no task of his: "to call Max" is, and what
    // names its time.)
    static TASK: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:to|that|about|of|an|dass|daran)\s"));
    let meant = |o: &Open| whole(o, text).is_some_and(|order| o.orders[0] != TO_REMIND || TASK.is_match(text.trim()) || text.split_whitespace().count() < 4 || command(&crate::intents::normalize_phrase(&order)).is_none());
    asked.filter(|o| o.until > Instant::now()).is_some_and(|o| meant(&o))
}

/// The order his words complete. Any other sentence ends the question and is what it is.
pub fn answer(text: &str) -> Option<String> {
    let asked = open().take().filter(|o| o.until > Instant::now())?;
    whole(&asked, text)
}

/// What the answer makes of a question asked for a missing word (the tests of who asks it).
#[cfg(test)]
pub(crate) fn completed(args: &Value, answer: &str) -> Option<String> {
    let orders = args["orders"].as_array()?.iter().filter_map(|order| order.as_str().map(str::to_string)).collect();
    whole(&Open { orders, tool: args["tool"].as_str()?.to_string(), until: Instant::now() + WAITS }, answer)
}

fn whole(asked: &Open, text: &str) -> Option<String> {
    // ("For ten minutes", "at seven", "make it ten": the order holds that word itself.)
    static LEAD: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:(?:make\s+it|let(?:'|’)?s\s+say|say|it\s+should\s+(?:be|say))\s+)?(?:for|at|to|about|in|um|auf|für|in|that)?\s*"));
    static QUESTION: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:what|whats|what's|who|whos|who's|when|where|why|which|how|is|are|do|does|did|can|could|was|wer|wann|wo|warum|welche[rsn]?|wie|kannst)\b"));
    static ORDER: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:open|close|play|pause|stop|start|skip|turn|switch|set|show|hide|tell|read|mute|unmute|remind|wake|send|write|text|message|call|add|remove|delete|check|put|move|schick\w*|schreib\w*|ruf\w*|lösch\w*|öffne|schließ\w*|spiele?|stoppe?|starte|mach|zeige?|stell\w*|schalte?)(?:\s|$)"));
    let said = text.trim().trim_end_matches(['.', '!', '?', ',']);
    if said.is_empty() || dismissed(said) {
        return None;
    }
    // ("Which one, Sir?" – "Open Discord": an order of its own. What a note or a message shall
    // say may read like one. A bare "skip" is the song's.)
    let words_of_his = matches!(asked.tool.as_str(), "notebook" | "send_whatsapp_message" | crate::room_camera::TOOL | crate::telephone::TOOL);
    // (What a gesture shall do is an order too, but never a question: "what time is it?" is his own.)
    let may_ask = words_of_his && asked.tool != crate::room_camera::TOOL;
    // (Asked how someone is saved, he hears a name; none begins with "send" or "call".)
    let a_name = asked.tool == crate::whatsapp_client::LINK_TOOL;
    // ("Of what, Sir?" – "Call Max at five": that is it.)
    static CALLS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:call|phone|ring|rufe?) \S"));
    let to_remind = asked.tool.contains("reminders") && CALLS.is_match(said);
    if !may_ask && QUESTION.is_match(said) || !words_of_his && !to_remind && ORDER.is_match(said) && (a_name || !said.contains(' ') || crate::brain::fast_as_said(said).is_some()) {
        return None;
    }
    // ("Thanks", "hello", "okay", "hmm" answer nothing.)
    static HUMS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:h+m+|u+h+m*|u+m+|e+r+m*|a+h+|o+h+|ä+h+m*|h[uä]+h*|eh)$"));
    if !words_of_his && (HUMS.is_match(said) || crate::amends::only_thanks(said) || crate::intents::is_affirmation(said) || crate::light_talk::small(said).is_some()) {
        return None;
    }
    let bare = LEAD.replace(said, "");
    // (Or it still lacks its time: "Of what, and when?", "Call Max." – "When, Sir?")
    let lacks_time = asked.orders.first().is_some_and(|order| order == TO_REMIND);
    // (Several tools can be meant: "a|b".)
    let is = |tool: &str| asked.tool.split('|').any(|one| one == tool) || lacks_time && tool == TOOL;
    // ("Thanks" is no part of an order: "lock the screen tonight thanks" lacks its hour as before.)
    let asks = |args: &Value| args["action"] == "ask";
    let meant = |order: &str, fast: Option<crate::brain::Fast>| match fast {
        Some(crate::brain::Fast::Intent(crate::intents::Intent::Tool { name, args })) => is(name) && !asks(&args),
        Some(crate::brain::Fast::Intent(crate::intents::Intent::Silent(action))) => is(&action.tool),
        Some(crate::brain::Fast::Route(route)) => is(route.tool) && !asks(&route.args),
        // (The PC's power has a dialogue of its own: "shut down the PC tonight" – "at eleven". What
        // names no hour completes nothing: "skip" locked the PC at once, 2026-12-25.)
        Some(crate::brain::Fast::Other) => crate::system_power::request(order).is_some_and(|(_, ahead)| is("(power)") || asked.tool == crate::later::TOOL && ahead.is_some()),
        _ => false,
    };
    let orders: Vec<String> = asked.orders.iter().flat_map(|order| [order.replace("{}", said).replace(" to to ", " to ").replace(" the the ", " the ").replace(" at at ", " at ").replace(" um um ", " um "), order.replace("{}", &bare)]).collect();
    // (As it stands first, then put another way: "to forty".)
    let as_said = orders.iter().find(|order| meant(order, crate::brain::fast_as_said(order)));
    as_said.or_else(|| orders.iter().find(|order| meant(order, crate::brain::another_way(order).map(|(_, fast)| fast)))).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What he asks for this order, and the order an answer makes of it.
    fn asked(said: &str) -> Option<Open> {
        let args = command(&crate::intents::normalize_phrase(said))?;
        Some(Open {
            orders: args["orders"].as_array().unwrap().iter().map(|o| o.as_str().unwrap().to_string()).collect(),
            tool: args["tool"].as_str().unwrap().to_string(),
            until: Instant::now() + WAITS,
        })
    }

    #[test]
    fn what_an_order_lacks_is_asked_for_and_the_next_words_complete_it() {
        for (said, answer, want) in [
            ("Turn everything off", "The music.", "turn off The music"),
            ("Close everything I don't need", "Discord", "close everything except Discord"),
            ("Remind me again in an hour", "Call Max.", "remind me in an hour to Call Max"),
            ("Mach alles aus", "the screens", "turn off the screens"),
            ("switch off everything", "PC", "turn off PC"),
            ("Set a timer", "ten minutes", "set a timer for ten minutes"),
            ("Play my playlist", "party", "play the playlist party"),
            ("Play my playlist on shuffle", "party", "shuffle my party playlist"),
            ("Play a game with us", "chess", "play chess"),
            ("Spiel ein Spiel mit uns", "Schach", "play Schach"),
            ("Set a timer", "Ten.", "set a timer for Ten minutes"),
            ("Set a timer", "One minute.", "set a timer for One minute"),
            ("Set a timer for the pizza", "for twelve minutes", "set a pizza timer for twelve minutes"),
            ("Put the pizza on a timer", "make it half an hour", "set a pizza timer for half an hour"),
            ("Stell einen Timer", "zehn Minuten", "set a timer for zehn Minuten"),
            ("Set an alarm", "Seven.", "wake me up at Seven"),
            ("Set an alarm", "tomorrow at half past six", "wake me up tomorrow at half past six"),
            ("Wake me up tomorrow", "at seven", "wake me up tomorrow at seven"),
            ("Remind me", "to call Max at five", "remind me to call Max at five"),
            ("Remind me to call Max", "at five", "remind me to call max at five"),
            ("Remind me every hour.", "to drink", "remind me every hour to drink"),
            ("Remind me every two days", "to water the plants", "remind me every two days to water the plants"),
            ("Remind me every day at six", "to stretch", "remind me every day at six to stretch"),
            ("Remind me to buy a present for a friend", "at five", "remind me to buy a present for a friend at five"),
            ("Remind me to book a table for two", "at five", "remind me to book a table for two at five"),
            ("Set a reminder for two eggs", "at five", "set a reminder for two eggs at five"),
            ("Remind me before Christmas to buy presents", "on Sunday", "remind me on Sunday to buy presents"),
            ("Remind me to call Max", "in ten minutes", "remind me to call max in ten minutes"),
            ("And remind me an hour before", "the dentist appointment", "remind me an hour before the dentist appointment"),
            ("remind me the day before it", "my exam", "remind me the day before my exam"),
            ("Don't let me forget the milk", "at six", "dont let me forget the milk at six"),
            ("Clear my calendar", "Friday", "clear my calendar for Friday"),
            ("Cancel the meeting", "the dentist", "delete the dentist appointment"),
            ("Delete the event from my calendar", "the dentist", "delete the dentist appointment"),
            ("Cancel everything on my calendar", "the dentist", "delete the dentist appointment"),
            ("Wipe my calendar clean", "tomorrow", "clear my calendar for tomorrow"),
            ("Add an appointment", "the dentist on Friday at three", "create an event called the dentist on Friday at three"),
            ("Create an event called Summer party", "on Saturday at six", "create an event called summer party on Saturday at six"),
            ("Move my meeting to nine tomorrow", "the dentist", "move the dentist appointment to nine tomorrow"),
            ("Make a new alarm", "seven", "wake me up at seven"),
            ("I need to make a list", "Packing", "make a list called Packing"),
            ("Take a note", "Buy milk.", "note: Buy milk"),
            ("Send Max a message", "I am late", "send max a message: I am late"),
            ("Message Max", "I am late", "send max a message: I am late"),
            ("Write down my homework", "maths, page 45", "note my homework maths, page 45"),
            ("Set the volume", "to forty", "set the volume to forty"),
            ("Set a sleep timer", "half an hour", "set a sleep timer for half an hour"),
            ("Add something to my shopping list", "milk and eggs", "add milk and eggs to my shopping list"),
        ] {
            let open = asked(said).unwrap_or_else(|| panic!("{said}"));
            assert_eq!(whole(&open, answer).as_deref(), Some(want), "{said} – {answer}");
        }
        // "Of what, and when?" – "Call Max." – "When, Sir?"
        let next = whole(&asked("Set a reminder").unwrap(), "call Max").unwrap();
        assert_eq!((next.as_str(), asked(&next).is_some()), ("remind me to call Max", true));
        // What is no answer stays what it is.
        for (said, other) in [
            ("Set a timer", "open Discord"),
            ("Set a timer", "what time is it"),
            ("Set an alarm", "never mind"),
            ("Set the volume", "I am hungry"),
            ("Remind me", "what time is it?"),
            ("Remind me to call Max", "open Discord"),
            ("Remind me to call Max", "I am hungry"),
            ("Take a note", "forget it"),
            ("Send Max a message", "Cancel that."),
            ("Play a playlist", "open Discord"),
        ] {
            assert_eq!(whole(&asked(said).unwrap(), other), None, "{said} – {other}");
        }
        // Nor do a thanks and the like, of whatever kind the question was.
        for said in ["Set a timer", "Set an alarm", "Wake me up tomorrow", "Remind me to call Max", "Remind me an hour before", "Set the volume", "Set a sleep timer", "Change the theme", "Add something to my shopping list", "I need to make a list", "Clear my calendar"] {
            let open = asked(said).unwrap_or_else(|| panic!("{said}"));
            for other in ["thanks", "Thank you.", "okay", "yes", "what?", "skip", "hello", "hmm", "good", "nothing"] {
                assert_eq!(whole(&open, other), None, "{said} – {other}");
            }
        }
        for whole_or_other in ["remind me to call Max at five", "remind me to call Max tomorrow at five", "remind me to call Max in ten minutes", "remind me to take my vitamins daily", "set a timer for ten minutes", "wake me up at seven", "remind me to call Max when I am back", "message her", "take a break", "what is a timer", "start the game"] {
            assert!(asked(whole_or_other).is_none(), "{whole_or_other}");
        }
    }

    #[test]
    fn a_question_let_go_of_is_no_song_skipped() {
        for (said, gone) in [("never mind", true), ("Skip it.", true), ("forget it", true), ("no", true), ("skip", false), ("skip this song", false), ("ten minutes", false)] {
            assert_eq!(dismissed(said), gone, "{said}");
        }
    }

    #[test]
    fn he_waits_a_while_and_asks_once() {
        let _alone = crate::kit::test_lock();
        run(&command("set a timer").unwrap()).unwrap();
        assert!(waits() && would_answer("ten minutes") && !would_answer("what time is it"));
        assert_eq!(answer("ten minutes").as_deref(), Some("set a timer for ten minutes"));
        assert!(!waits() && answer("ten minutes").is_none());
        // Without his name only what can be meant for him: the room talks on.
        run(&command("remind me").unwrap()).unwrap();
        for said in ["to call Max", "call Max at five", "the laundry"] {
            assert!(would_answer(said), "{said}");
        }
        for said in ["yes mom I am coming down now", "what are you doing up there"] {
            assert!(!would_answer(said), "{said}");
        }
        *open() = None;
    }
}
