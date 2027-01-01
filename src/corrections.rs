//! What he puts right, goes on with or wants once more, after any order: "no, Firefox", "I meant
//! Hamburg", "make it 80", "and Discord too", "a bit darker", "wrong one", "do that again". His last
//! sentence is kept for two minutes, and anything else he says ends it. What comes of it is that
//! sentence with the one thing changed, and only where the fast path reads it as the same order (what
//! an order has set, an alarm or an appointment, is `amends`'s to change).

use crate::brain::Fast;
use crate::intents::Intent;
use crate::pattern::{re, Regex};
use serde_json::{json, Value};
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// For how long his last order can be put right.
const STILL: Duration = Duration::from_secs(120);

/// What he said last, and the call it came to ("": it needed none).
#[derive(Debug, Clone, Default)]
struct Last {
    order: String,
    tool: String,
    args: Value,
    done: bool,
    /// Something of it went to someone else.
    sent: bool,
}

static LAST: Mutex<Option<(Last, Instant)>> = Mutex::new(None);

fn slot() -> MutexGuard<'static, Option<(Last, Instant)>> {
    LAST.lock().unwrap_or_else(|e| e.into_inner())
}

/// His words as they are carried out now (a corrected order can be corrected again).
pub fn began(order: &str) {
    *slot() = Some((Last { order: order.trim().to_string(), ..Last::default() }, Instant::now()));
}

/// What they came to.
pub fn note(tool: &str, args: &Value, done: bool) {
    if let Some((last, _)) = slot().as_mut() {
        last.sent |= matches!(tool, "send_whatsapp_message" | "reply_to_last_whatsapp" | "discord_bot" | "teleport_content" | "beam_to_device");
        (last.tool, last.args, last.done) = (tool.to_string(), args.clone(), done);
    }
}

/// What he means with a sentence that hangs on the order before it.
#[derive(Debug, Clone, PartialEq)]
pub enum Meant {
    /// This order, and what is taken back before it.
    Order(String, Option<(&'static str, Value)>),
    /// The last one was wrong, and he has not said yet what is right: asked for (`missing`), and
    /// what is taken back before it.
    Ask(Value, Option<(&'static str, Value)>),
    /// This very call: its sentence hung on the one before it ("put socks on it").
    Call(&'static str, Value),
    /// There is nothing it could hang on, and no other order in it either.
    Say(&'static str),
}

/// The order he means after the last one. (Any sentence uses the last one up.)
pub fn taken_up(text: &str) -> Option<Meant> {
    let kept = slot().take().filter(|(_, at)| at.elapsed() < STILL);
    let (last, since) = kept.map_or_else(Default::default, |(last, at)| (last, at.elapsed()));
    // ("Pause the music if it's not Queen": a whole order with its condition. "Make it blue" after a widget: that widget.)
    if crate::toggles::choice(text).is_some() || crate::conditions::command(text).is_some() || crate::tiles::command(text).is_some() {
        return None;
    }
    let mut meant = meant(&last, text)?;
    if let Meant::Order(_, Some(("undo_last_action", args))) | Meant::Ask(_, Some(("undo_last_action", args))) = &mut meant {
        // (Nothing older than that order is taken back.)
        *args = json!({ "within_s": since.as_secs() + 1 });
    }
    Some(meant)
}

/// What a sentence is to the fast path: the tool, and what it is given.
fn call_of(order: &str) -> Option<(String, Value)> {
    if let Some((words, into)) = crate::translate::parse(order) {
        return Some((TRANSLATED.into(), json!({ "words": words, "into": into })));
    }
    Some(match crate::brain::fast_as_said(order)? {
        Fast::Intent(Intent::Tool { name, args }) => (name.into(), args),
        Fast::Intent(Intent::Silent(action)) => (action.tool.into(), action.args),
        Fast::Route(route) => (route.tool.into(), route.args),
        _ => return None,
    })
}

/// Whether what is left of a "no, …" is an order of its own that `said` as it stands is not taken for, or two of them
/// ("no, turn off the PC and the lights").
fn whole(words: &str, said: &str) -> bool {
    words.contains(' ')
        && match call_of(words) {
            Some(own) => call_of(said) != Some(own),
            None => crate::typos::begins_an_order(words) && crate::compound_planner::several(words),
        }
}

/// A translation, which is no tool's.
pub const TRANSLATED: &str = "translate";

impl Last {
    /// The sentence that holds the call: as he said it, in the wording it was read by, or the last
    /// of several orders in it.
    fn base(&self) -> Option<(String, Value)> {
        let fits = |order: &str| call_of(order).filter(|(tool, _)| *tool == self.tool).map(|(_, args)| (order.trim().trim_end_matches(['.', '!', '?']).to_string(), args));
        fits(&self.order).or_else(|| fits(&crate::brain::another_way(&self.order)?.0)).or_else(|| crate::compound_planner::clauses(&self.order).iter().rev().find_map(|(clause, _)| fits(clause)))
    }

    /// The same once more: his sentence, or the call it came to where the sentence alone is none.
    fn anew(&self) -> Meant {
        let hung = !self.tool.is_empty() && self.base().is_none() && crate::compound_planner::clauses(&self.order).len() < 2;
        let tool = || crate::tools::JAI_CAPABILITY_MANIFEST.iter().flat_map(|kind| kind.tools).find(|tool| **tool == self.tool);
        hung.then(tool).flatten().map_or_else(|| Meant::Order(self.order.clone(), None), |tool| Meant::Call(tool, self.args.clone()))
    }

    /// What would stand beside the right one: a view, a note, a lamp that was not meant.
    fn back(&self) -> Option<(&'static str, Value)> {
        if !self.done {
            return None;
        }
        let view = || self.args.as_object().is_some_and(|args| args.iter().any(|(key, on)| key.ends_with("_view") && *on == json!(true)));
        match self.tool.as_str() {
            "smart_home" => {
                let mut args = self.args.clone();
                args["action"] = json!(match args["action"].as_str()? {
                    "on" => "off",
                    "off" => "on",
                    _ => return None,
                });
                Some(("smart_home", args))
            }
            "open_jai_view" | "notebook" | "spawn_native_window" => Some(("undo_last_action", Value::Null)),
            "configure_interface" if view() => Some(("undo_last_action", Value::Null)),
            _ => None,
        }
    }
}

fn meant(last: &Last, text: &str) -> Option<Meant> {
    static AGAIN: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"(?i)^(?:(?:and|now|please|ok|okay|jai|jay|und|bitte|jetzt)[,\s]+)*(?:(?:do|try)\s+(?:that|it|this|the\s+same(?:\s+thing)?)\s+(?:once\s+|one\s+)?(?:again|more(?:\s+time)?)|(?:the\s+)?same\s+(?:thing\s+)?again|once\s+(?:more|again)|again|",
            r"(?:mach|tu)\s+(?:das|es|dasselbe|das\s+gleiche)\s+(?:noch\s*(?:ein\s*)?mal|wieder)|(?:noch\s*(?:ein\s*)?mal\s+)?(?:das\s+gleiche|dasselbe)|(?:das\s+gleiche|dasselbe)\s+noch\s*(?:ein\s*)?mal)(?:[,\s]+(?:please|jai|jay|sir|bitte))*$"
        ))
    });
    static WRONG: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"(?i)^(?:(?:no|nope|sorry|oh|nein|jai|jay)[,\s]+)*(?:(?:(?:that|this|it|das)(?:['’]?s|\s+is|\s+was|\s+ist|\s+war)\s+)?(?:(?:the|der|die|das)\s+)?(?:wrong|falsche?[rsn]?)\s+(?P<what>one|song|track|app|program|window|monitor|screen|city|town|place|lamp|light|",
            r"playlist|artist|band|page|video|language|word|lied|programm|fenster|bildschirm|stadt|ort|lampe|licht|sprache|wort)|not\s+(?:that|this)\s+one)(?:[,\s]+(?:jai|jay|sir))*$"
        ))
    });
    // "Look it up": his question, on the web.
    static LOOK_UP: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"(?i)^(?:(?:no|nope|please|just|then|and|ok|okay|jai|jay|nein|dann|und|bitte)[,\s]+)*(?:(?:can|could)\s+you\s+)?(?:look\s+(?:it|that|this)\s+up|google\s+(?:it|that|this)|(?:search|check|look)\s+(?:the\s+(?:web|internet)|online|google)(?:\s+for\s+(?:it|that|this))?|",
            r"search\s+for\s+(?:it|that|this)|google\s+(?:das|es)(?:\s+mal)?|(?:such|suche|schau|guck)\s+(?:das\s+|es\s+)?(?:mal\s+)?(?:im\s+(?:internet|netz|web)|online)(?:\s+nach)?|(?:schlag|schau)e?\s+(?:das|es)\s+(?:mal\s+)?nach)(?:\s+(?:online|on\s+(?:the\s+(?:web|internet)|google)))?(?:[,\s]+(?:please|for\s+me|jai|jay|sir|bitte))*$"
        ))
    });
    if crate::light_talk::again(text).is_some() {
        return None;
    }
    let said = text.trim().trim_end_matches(['.', '!', '?', ',']).trim();
    let order = |order: String| Some(Meant::Order(order, None));
    let going = matches!(last.tool.as_str(), "undo_last_action" | "ask_for_detail" | "stop_activity");
    // (What went to someone else is neither sent twice nor sent anew by a guess.)
    if AGAIN.is_match(said) {
        let nothing = going || last.order.is_empty() || last.tool.is_empty() && !last.order.ends_with('?');
        return match (last.sent, nothing) {
            (true, _) => Some(Meant::Say("That went out already, Sir. I won't send it twice.")),
            // (Unless a rule of his own reads it.)
            (_, true) => call_of(said).is_none().then_some(Meant::Say("There is nothing to do again, Sir.")),
            _ => Some(last.anew()),
        };
    }
    if LOOK_UP.is_match(said) {
        static HIS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:my|mine|me|our|ours|us|mein\w*|mir|mich|unser\w*|uns)\b"));
        let asked = last.args["query"].as_str().filter(|_| last.tool == "web_search").unwrap_or(&last.order).trim_end_matches(['?', '.', '!']);
        let question = last.tool == "web_search" || last.order.ends_with('?') || crate::intents::only_asks(&last.order);
        return if question && !HIS.is_match(asked) {
            order(format!("search the web for {asked}"))
        } else {
            Some(Meant::Ask(json!({ "question": "Look up what, Sir?", "orders": ["search the web for {}"], "tool": "web_search" }), None))
        };
    }
    if last.order.is_empty() || last.sent || going {
        // ("No, call Max", with nothing before it to put right.)
        let (words, wrong, _) = crate::amends::righted(said);
        return (wrong && whole(&words, said)).then(|| Meant::Order(words, None));
    }
    if let Some(step) = stepped(last, said) {
        return order(step);
    }
    if let Some(c) = WRONG.captures(said) {
        let what = c.name("what").map_or(String::new(), |what| what.as_str().to_lowercase());
        let asked = || Some(Meant::Ask(left_open(last, &what)?, last.back()));
        // (With no order before it, or one for music, it is the song that plays.)
        let of_music = last.tool.is_empty() || last.tool == "control_music" || !matches!(what.as_str(), "" | "one");
        return asked().or((!of_music).then_some(Meant::Say("Which one do you mean, Sir?")));
    }

    let (rest, wrong, instead_of) = crate::amends::righted(said);
    let (words, also) = also(said).filter(|_| !wrong).map_or((rest, false), |also| (also, true));
    // ("Do it for the other one too": which that is, he has to say.)
    if also && matches!(words.to_lowercase().as_str(), "the other" | "the other one" | "the others" | "den anderen" | "die andere" | "das andere") {
        return left_open(last, "").map(|asked| Meant::Ask(asked, None));
    }
    static MAKE_IT: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:make|set|change|switch|turn|put|mach|stelle?|ändere?|setze?)\s+(?:it|that|this|das|es)\s+(?:(?:to|into|at|on|auf|zu|in|ins)\s+)?(.+)$"));
    // ("Make this one fullscreen" is about that window, whatever the last order named.)
    let (words, made) = MAKE_IT.captures(&words).filter(|c| !c[1].starts_with("one ")).map_or((words.clone(), false), |c| (c[1].to_string(), true));
    if !(wrong || also || made) || words.is_empty() {
        return None;
    }
    // ("No alarm on Monday": an order as it stands, and nothing put right.)
    static NONE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:no|kein\w*)\s"));
    if wrong && NONE.is_match(said) && call_of(said).is_some_and(|own| call_of(&words) != Some(own)) {
        return None;
    }
    // ("I meant open Firefox", "open Firefox instead": a whole order. "No, open Firefox" is read as it is.)
    if words.contains(' ') && !made && level(&words).is_none() {
        if let Some(own) = call_of(&words) {
            return (wrong && call_of(said) != Some(own)).then(|| Meant::Order(words, None));
        }
        if wrong && whole(&words, said) {
            return order(words);
        }
    }
    let remark = if last.tool == "control_music" { talk(&words) } else { remark(&words) };
    if remark || words.split_whitespace().count() > 6 {
        return None;
    }
    // (A question that he answered of himself or that the model did: "I meant Italy".)
    if last.tool.is_empty() {
        return wrong.then(|| crate::follow_up::named_again(&last.order, "", &format!("and {words}?"))).flatten().and_then(order);
    }
    let found = changed(last, &words, instead_of.as_deref())?;
    Some(Meant::Order(found, if wrong { last.back() } else { None }))
}

/// The question which one he means, with his last order left open where it named one: "open {}". `what`: what he
/// calls it.
fn left_open(last: &Last, what: &str) -> Option<Value> {
    let (sentence, args) = last.base()?;
    let words = words_of(&sentence);
    let places = given(&words, &args);
    let called = |part: &str| places.iter().find(|(key, _)| key.contains(part));
    // (Of a song and its band the song, of a program and its monitor the program.)
    let named = match what {
        "artist" | "band" => called("artist"),
        "monitor" | "screen" | "bildschirm" => called("monitor"),
        _ => called("song").or(called("app")),
    };
    let (from, to) = named.or(places.first())?.1;
    let blank = format!("{}{{}}{}", &sentence[..words[from].0], &sentence[words[to - 1].1..]);
    Some(json!({ "question": "Which one, Sir?", "orders": [blank], "tool": last.tool }))
}

/// "And Discord too", "Discord as well", "the same for Discord": what it goes on with.
fn also(said: &str) -> Option<String> {
    static ALSO: LazyLock<[Regex; 3]> = LazyLock::new(|| {
        [
            re(r"(?i)^(?:(?:and|now|then|und|jetzt|dann|auch|also)[,\s]+)*(?:do\s+|mach\s+)?(?:the\s+same|it|that|das(?:\s+gleiche)?|dasselbe)\s+(?:for|with|to|on|in|für|mit|bei|auf)\s+(.+?)(?:[,\s]+(?:too|as\s+well|also|auch))?$"),
            re(r"(?i)^(?:(?:and|also|plus|und|auch)[,\s]+)+(.+?)(?:[,\s]+(?:too|as\s+well|also|auch))?$"),
            re(r"(?i)^(.+?)[,\s]+(?:too|as\s+well|also|auch)$"),
        ]
    });
    ALSO.iter().find_map(|also| Some(also.captures(said)?[1].trim().to_string()))
}

/// Whether these words say something of their own, and name nothing: "no, I don't think so", "no,
/// that's fine".
fn remark(words: &str) -> bool {
    static REMARK: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"(?i)\b(?:i|im|you|youre|he|she|we|they|me|my|your|that|thats|this|it|its|is|are|was|were|be|do|dont|does|did|didnt|can|cant|could|will|wont|would|should|not|no|yes|yeah|thanks|thank|sorry|please|",
            r"what|why|who|when|where|how|which|stop|wait|wrong|idiot|stupid|never|mind|nothing|none|neither|enough|other|others|else|different|another|something|anything|everything|ok|okay|fine|good|great|",
            r"ich|du|er|sie|wir|ihr|mir|mich|dir|dich|es|ist|sind|war|nicht|kein\w*|doch|ja|nein|danke|bitte|warum|wer|wann|wo|wie|falsch\w*|stopp|halt|warte|nichts|gut|andere\w*|anders)\b"
        ))
    });
    REMARK.is_match(&words.replace(['\'', '’'], "")) || filler(words)
}

/// Whether there is nothing in it but words that name nothing: "no worries", "no, perfect", "and
/// then?".
fn filler(words: &str) -> bool {
    static FILLER: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"(?i)^(?:(?:worry|worries|problems?|way|doubt|chance|idea|clue|need|matter|hurry|rush|deal|reason|kidding|joking|checking|testing|trying|asking|looking|wondering|perfect|nice|cool|awesome|amazing|brilliant|excellent|wonderful|",
            r"lovely|beautiful|fantastic|superb|impressive|interesting|funny|strange|weird|crazy|sweet|alright|done|finished|ready|really|seriously|honestly|actually|obviously|course|definitely|absolutely|exactly|correct|true|sure|maybe|perhaps|",
            r"probably|possibly|later|soon|now|then|so|again|already|still|yet|more|less|longer|further|all|just|only|very|quite|pretty|too|much|well|bit|little|lot|moment|second|minute|nobody|anybody|somebody|someone|anyone|everyone|everybody|",
            r"on|of|for|at|a|the|and|or|but|to|oh|ah|uh|um|hm+|haha|lol|wow|god|hell|damn|shit|fuck\w*|man|bro|dude|mate|guys|sir|jay|jai|hey|hi|hello|bye|goodbye|goodnight|cheers|",
            r"sorge|problem|quatsch|scherz|spaß|witz|perfekt|super|toll|klasse|prima|geil|krass|echt|wirklich|ehrlich|natürlich|klar|genau|stimmt|sicher|vielleicht|wahrscheinlich|später|gleich|jetzt|dann|mal|nur|noch|schon|wieder|immer|nie|",
            r"niemand|jemand|alles|passt|egal|schade|leider|bisschen|sekunde|mann|alter|digga|bruder|gott|scheiße|verdammt|eben|ach|achso|naja|tja|äh+m*|mehr|weniger|ganz|sehr)\b[\s,.!?]*)+$"
        ))
    });
    FILLER.is_match(&words.replace(['\'', '’'], ""))
}

/// The same of a song's name, which may hold any word.
fn talk(words: &str) -> bool {
    static TALK: LazyLock<Regex> = LazyLock::new(|| {
        re(r"(?i)^(?:i\s+(?:do|dont|mean|meant|said|want|am|think|like)|im|thats?|its|this|it|you|never\s*mind|not|no|yes|thanks?|thank\s+you|stop|wait|what|why|ok|okay|fine|good|enough|wrong|ich|du|das|es|danke|nicht|warte|gut|genug|nein|ja)\b(?:\s+(?:is|are|was|do|dont|think|so|it|that|right|wrong|ist|war|gut)\b)*")
    });
    let bare = words.replace(['\'', '’'], "");
    filler(words) || TALK.find(&bare).is_some_and(|talk| talk.end() == bare.len() || bare.split_whitespace().count() > 3 && bare.to_lowercase().starts_with("i dont think"))
}

/// The last order with something else in it.
fn changed(last: &Last, new: &str, instead_of: Option<&str>) -> Option<String> {
    let (sentence, args) = last.base()?;
    let words = words_of(&sentence);
    // (Any name at all is an order to open it: only a program he knows is what was meant.)
    let known = |tool: &str, now: &Value| tool != "open_application" || now["app_name"].as_str().is_some_and(crate::intents::known_app);
    let same = |order: String, key: &str| call_of(&order).filter(|(tool, now)| known(tool, now) && same_but(&last.tool, &args, key, tool, now, new)).map(|_| order);
    if let Some(level) = level(new) {
        // (In the sentence there may be none: "brighter" – "no, eighty percent".)
        let n = words.iter().position(|(.., word)| crate::amends::number(word).is_some());
        let put = n.map(|n| format!("{}{level}{}", &sentence[..words[n].0], &sentence[words[n].1..]));
        return put.into_iter().chain(at_level(last, level)).find(|order| call_of(order).is_some_and(|(tool, now)| tool == last.tool && now != args));
    }
    if last.tool == "smart_home" {
        // ("Turn on the desk lamp" – "make it red".)
        let red = last.args["target"].as_str().map(|lamp| format!("turn the {lamp} {new}"));
        if let Some(red) = red.filter(|red| call_of(red).is_some_and(|(tool, now)| tool == last.tool && now["color"].is_string())) {
            return Some(red);
        }
    }
    if let Some(run) = instead_of.and_then(|old| run(&words, old)) {
        if let Some(order) = swapped(&sentence, &words, run, new).into_iter().find_map(|order| same(order, "")) {
            return Some(order);
        }
    }
    let mut places = given(&words, &args);
    // ("Play Thunderstruck by AC/DC" – "no, Highway to Hell" is the song, "by Metallica" the band.)
    if last.tool == "control_music" && !new.to_lowercase().starts_with("by ") && !new.to_lowercase().starts_with("von ") {
        places.reverse();
    }
    // (What the call names another way than he did: "change your theme to blue" is a theme's name.)
    let ends = (1..=3).filter(|n| *n < words.len()).map(|n| (String::new(), (words.len() - n, words.len())));
    let swap = |(key, run): (String, (usize, usize))| swapped(&sentence, &words, run, new).into_iter().find_map(|order| same(order, &key));
    places.into_iter().find_map(swap).or_else(|| another_day(&sentence, new).and_then(|order| same(order, "day"))).or_else(|| {
        // ("What's the weather tomorrow?" – "in Hamburg".)
        static PLACE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:in|on|at|for|to|from|by|with|auf|für|bei|von|nach|am|um|im)\s"));
        PLACE.is_match(new).then(|| format!("{sentence} {new}")).and_then(|order| same(order, "+"))
    }).or_else(|| ends.into_iter().find_map(swap))
}

fn another_day(sentence: &str, new: &str) -> Option<String> {
    crate::follow_up::named_again(sentence, "", &format!("and {new}?"))
}

/// Whether another call is the same order with one thing changed: what stood under `key` ("": one
/// thing, whichever; "+": none, something came on top).
fn same_but(was_tool: &str, was: &Value, key: &str, tool: &str, now: &Value, new: &str) -> bool {
    // ("Open Chrome" – "no, the mixer": a program, a page, a view of his.)
    const OPENS: [&str; 5] = ["open_application", "open_website", "open_jai_view", "configure_interface", "hud_board"];
    let new = words_of(new);
    let named = |key: &str, value: &str| new.iter().any(|(.., word)| word.chars().count() > 1 && !LEADS.contains(&word.as_str()) && (value.to_lowercase().contains(word.as_str()) || key.contains(word.as_str())));
    let (was, now) = (leaves(was), leaves(now));
    if tool != was_tool {
        return OPENS.contains(&tool) && OPENS.contains(&was_tool) && now.iter().any(|(key, value)| named(key, value));
    }
    let gone = was.iter().filter(|(key, _)| key != "lang").filter(|leaf| !now.contains(leaf)).collect::<Vec<_>>();
    let came = now.iter().filter(|(key, _)| key != "lang").filter(|leaf| !was.contains(leaf)).collect::<Vec<_>>();
    match key {
        "" => gone.len() == 1 && came.len() == 1 && gone[0].0 == came[0].0 && gone[0].0 != "action",
        "+" => gone.is_empty() && came.iter().any(|(key, value)| named(key, value)),
        key => gone.iter().all(|(old, _)| old == key) && came.iter().any(|(now, value)| now == key || named(now, value)) && came.iter().all(|(now, _)| now != "action"),
    }
}

/// What a call is given, each thing by where it stands.
fn leaves(args: &Value) -> Vec<(String, String)> {
    fn walk(at: &str, value: &Value, all: &mut Vec<(String, String)>) {
        match value {
            Value::Object(map) => map.iter().for_each(|(key, value)| walk(&if at.is_empty() { key.clone() } else { format!("{at}.{key}") }, value, all)),
            Value::Array(items) => items.iter().enumerate().for_each(|(n, value)| walk(&format!("{at}.{n}"), value, all)),
            Value::Null => {}
            Value::String(text) => all.push((at.to_string(), text.clone())),
            other => all.push((at.to_string(), other.to_string())),
        }
    }
    let mut all = Vec::new();
    walk("", args, &mut all);
    all
}

/// The words of a sentence: from where to where each stands, and how it is written small.
fn words_of(sentence: &str) -> Vec<(usize, usize, String)> {
    static WORD: LazyLock<Regex> = LazyLock::new(|| re(r"[\p{L}\p{N}]+(?:['’.-][\p{L}\p{N}]+)*"));
    WORD.find_iter(sentence).map(|word| (word.start(), word.end(), word.as_str().to_lowercase().replace('’', "'"))).collect()
}

/// Where these words stand in the sentence, the last time they do.
fn run(words: &[(usize, usize, String)], what: &str) -> Option<(usize, usize)> {
    let what: Vec<String> = words_of(what).into_iter().map(|(.., word)| word).collect();
    let n = what.len();
    (n > 0 && n <= words.len()).then(|| (0..=words.len() - n).rev().find(|from| words[*from..from + n].iter().map(|(.., word)| word).eq(&what))).flatten().map(|from| (from, from + n))
}

/// What the call was given that he named himself, the last first: under which name, and where.
fn given(words: &[(usize, usize, String)], args: &Value) -> Vec<(String, (usize, usize))> {
    const NOTHING_NAMED: [&str; 6] = ["it", "this", "that", "all", "en", "de"];
    let named = |(key, value): (String, String)| (key != "action" && key != "lang" && !NOTHING_NAMED.contains(&value.as_str())).then(|| run(words, &value)).flatten().map(|run| (key, run));
    let mut all: Vec<_> = leaves(args).into_iter().filter_map(named).collect();
    all.sort_by_key(|(_, (from, _))| std::cmp::Reverse(*from));
    all
}

/// Words that lead a thing in, and name none.
const LEADS: [&str; 33] = [
    "the", "a", "an", "my", "some", "in", "on", "at", "to", "into", "for", "from", "by", "with", "of", "der", "die", "das", "den", "dem", "ein", "eine", "einen", "im", "am", "auf", "bei", "von", "für", "nach", "zu", "ins", "um",
];

/// The sentence with other words in that place, as he would say it whole: "the living room light"
/// for "the kitchen light" – "no, the living room"; "the right monitor" for "the right one".
fn swapped(sentence: &str, words: &[(usize, usize, String)], (from, to): (usize, usize), new: &str) -> Vec<String> {
    const KINDS: [&str; 16] = ["light", "lights", "lamp", "lamps", "licht", "lampe", "lampen", "monitor", "screen", "bildschirm", "window", "fenster", "list", "liste", "playlist", "folder"];
    let small = |word: &&str| word.to_lowercase();
    let put = |new: &[&str], then: &str| format!("{}{}{then}{}", &sentence[..words[from].0], new.join(" "), &sentence[words[to - 1].1..]);
    let mut new: Vec<&str> = new.split_whitespace().collect();
    if new.len() > 1 && new.last().map(small).is_some_and(|last| last == "one" || words.get(to).is_some_and(|(.., next)| *next == last)) {
        new.pop();
    }
    let bare: Vec<&str> = new.iter().copied().skip_while(|word| LEADS.contains(&small(word).as_str())).collect();
    if bare.is_empty() {
        return Vec::new();
    }
    let kind = &words[to - 1];
    let kept = (to - from > 1 && KINDS.contains(&kind.2.as_str()) && !bare.iter().any(|word| KINDS.contains(&small(word).as_str()))).then(|| put(&bare, &sentence[kind.0 - 1..kind.1]));
    // (Behind an article or a "to" of the sentence his own is one too many.)
    let led = from > 0 && LEADS.contains(&words[from - 1].2.as_str());
    let (first, second) = if led { (put(&bare, ""), put(&new, "")) } else { (put(&new, ""), put(&bare, "")) };
    kept.into_iter().chain([first, second]).collect()
}

/// "Forty", "to 80 percent".
fn level(words: &str) -> Option<i64> {
    static LEVEL: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:(?:to|at|auf|bei)\s+)?(.+?)(?:\s*(?:%|percent|prozent))?$"));
    crate::amends::number(&LEVEL.captures(words)?[1].to_lowercase())
}

/// The order that sets what the last one moved to a level.
fn at_level(last: &Last, level: i64) -> Option<String> {
    let app = || last.args["app"].as_str().or(last.args["apps"][0]["app"].as_str()).filter(|app| *app != "it");
    Some(match last.tool.as_str() {
        "monitor_brightness" if last.args["monitors"].as_str().is_none_or(|which| which == "all") => format!("set the brightness to {level} percent"),
        "control_audio_mixer" => app().map_or(format!("set the volume to {level} percent"), |app| format!("set {app} to {level} percent")),
        "smart_home" => format!("set the {} to {level} percent", last.args["target"].as_str()?),
        _ => return None,
    })
}

/// "More", "a bit darker", "too far", "back" after what goes by steps: the light of the screens and
/// of a lamp, a page, the place in a song, the size of his interface. (The volume has its own:
/// `intents`.)
fn stepped(last: &Last, said: &str) -> Option<String> {
    // ("No more" is enough of it.)
    if ["no more", "no further"].iter().any(|enough| said.to_lowercase().contains(enough)) {
        return None;
    }
    static STEP: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"(?i)^(?:(?:and|no|still|even|a|bit|little|much|lot|some|way|noch|etwas|ein|bisschen|viel|und|nein|make\s+it|mach\s+es|(?:that|it)['’]?s|das\s+ist)[,\s]+)*(?:(?P<more>more|further|mehr|weiter)|(?P<less>less|too\s+(?:much|far)|weniger|zu\s+(?:viel|weit)|back|zurück)|",
            r"(?P<up>brighter|lighter|heller|(?:too|zu)\s+(?:dark|dunkel)|bigger|larger|größer|(?:too|zu)\s+(?:small|klein))|(?P<down>darker|dimmer|dunkler|(?:too|zu)\s+(?:bright|hell)|smaller|kleiner|(?:too|zu)\s+(?:big|large|groß)))(?:\s+(?:a\s+bit|a\s+little|please|bitte|sir))*$"
        ))
    });
    let c = STEP.captures(said)?;
    let of_size = ["big", "large", "small", "größ", "groß", "klein"].iter().any(|word| said.to_lowercase().contains(word));
    let action = last.args["action"].as_str().unwrap_or("");
    let to = |up: bool| if c.name("up").is_some() { true } else if c.name("down").is_some() { false } else { up == c.name("more").is_some() };
    let brighter = last.args["by"].as_i64().is_none_or(|by| by > 0);
    if (last.tool.as_str(), action) == ("smart_home", "brightness") && !of_size {
        return Some(format!("make the {} {}", last.args["target"].as_str()?, if to(brighter) { "brighter" } else { "darker" }));
    }
    // (Up or down, and the words for each: what more of the last one is.)
    let (up, orders) = match (last.tool.as_str(), action) {
        ("monitor_brightness", "set" | "step") if !of_size && last.args["monitors"].as_str().is_none_or(|which| which == "all") => (brighter, ["make the screen darker", "make the screen brighter"]),
        ("press_keys", _) if last.args["keys"].as_str().is_some_and(|keys| keys.starts_with("scroll_")) && c.name("up").is_none() && c.name("down").is_none() => (last.args["keys"].as_str()?.starts_with("scroll_down"), ["scroll up", "scroll down"]),
        ("control_music", "seek") if last.args["position"].as_str().is_some_and(|to| to.starts_with(['+', '-'])) && c.name("up").is_none() && c.name("down").is_none() => (last.args["position"].as_str()?.starts_with('+'), ["go back 10 seconds", "go forward 10 seconds"]),
        ("configure_interface", _) if !of_size && (last.args["theme"].is_string() || last.args["hud_palette"].is_string()) && (c.name("up").is_some() || c.name("down").is_some()) => (true, ["make the interface darker", "make the interface brighter"]),
        ("configure_interface", _) if last.args["scale"].is_string() && (of_size || c.name("up").is_none() && c.name("down").is_none()) => (last.args["scale"] == "bigger", ["zoom out", "zoom in"]),
        _ => return None,
    };
    Some(orders[to(up) as usize].to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_order_behind_a_no_is_an_order() {
        for (said, order) in [
            ("No, call Max", "call Max"), ("No, call Max at 8", "call Max at 8"), ("Nope, remind me at five to eat", "remind me at five to eat"),
            ("No, turn off the PC and the lights", "turn off the PC and the lights"), ("No, cancel the timer and the alarm", "cancel the timer and the alarm"),
        ] {
            for last in [Last::default(), after("open Firefox")] {
                assert_eq!(meant(&last, said), Some(Meant::Order(order.into(), None)), "{said}");
            }
        }
        for whole in ["Cancel all alarms but not the one at seven", "Cancel all alarms, not the one at seven", "Play Gone but Not Forgotten", "Play rock but not metal", "Delete the reminder, not the one about milk", "Open Discord, no, not Discord, Spotify"] {
            assert_eq!(meant(&after("open Firefox"), whole), None, "{whole}");
        }
        // ("No alarm on Monday" moved the last one to that day.)
        for last in [Last::default(), after("Move the gym alarm to 8"), after("Open Firefox")] {
            assert_eq!(meant(&last, "No alarm on Monday"), None);
        }
        for talk in ["No, I think that's wrong", "No, not really", "No, that's fine", "No", "No, thanks", "No, the red one"] {
            assert_eq!(meant(&Last::default(), talk), None, "{talk}");
        }
    }

    fn after(order: &str) -> Last {
        let (tool, args) = call_of(order).unwrap_or_else(|| panic!("{order} is no order"));
        Last { order: order.into(), tool, args, done: true, sent: false }
    }

    #[test]
    fn the_last_order_is_put_right_or_gone_on_with() {
        let mut wrong = Vec::new();
        for (order, said, now) in [
            ("Open Chrome", "no, Firefox", "Open Firefox"),
            ("Open Chrome.", "I meant Firefox.", "Open Firefox"),
            ("Open Chrome", "Firefox instead", "Open Firefox"),
            ("Open Chrome", "Open Firefox instead", "Open Firefox"),
            ("Open Chrome", "I said open Firefox", "open Firefox"),
            ("Open Chrome", "Not Chrome, Firefox", "Open Firefox"),
            ("Open Chrome", "Nein, Firefox", "Open Firefox"),
            ("Open Chrome", "Ich meinte Firefox", "Open Firefox"),
            ("Open Chrome", "no, YouTube", "Open YouTube"),
            ("Open Chrome", "no, the mixer", "Open the mixer"),
            ("Open Chrome", "And Discord too", "Open Discord"),
            ("Open Chrome", "Discord as well", "Open Discord"),
            ("Open Chrome", "the same with Discord", "Open Discord"),
            ("Öffne Chrome", "Discord auch", "Öffne Discord"),
            ("Open Firefox on the left monitor", "no, the right one", "Open Firefox on the right monitor"),
            ("Open Firefox on the left monitor", "no, Chrome", "Open Chrome on the left monitor"),
            ("Move this window to the left monitor", "no, the right monitor", "Move this window to the right monitor"),
            ("Move this window to the left monitor", "no, to the right one", "Move this window to the right monitor"),
            ("What's the weather in Stuttgart?", "no, in Hamburg", "What's the weather in Hamburg"),
            ("What's the weather in Stuttgart?", "I meant Hamburg", "What's the weather in Hamburg"),
            ("What's the weather in Stuttgart?", "and in Hamburg?", "What's the weather in Hamburg"),
            ("What's the weather in Stuttgart tomorrow?", "no, Hamburg", "What's the weather in Hamburg tomorrow"),
            ("Play Thunderstruck by ACDC", "no, Highway to Hell", "Play Highway to Hell by ACDC"),
            ("Play Thunderstruck by ACDC", "no, by Metallica", "Play Thunderstruck by Metallica"),
            ("Play some jazz", "no, rock", "Play some rock"),
            ("Play rain sounds", "no, ocean", "Play ocean sounds"),
            ("Translate good morning to French", "no, Spanish", "Translate good morning to Spanish"),
            ("Translate good morning to French", "no, into Spanish", "Translate good morning to Spanish"),
            ("Translate good morning to French", "and Italian", "Translate good morning to Italian"),
            ("Search YouTube for cats", "no, dogs", "Search YouTube for dogs"),
            ("Set the brightness to 50", "no, eighty", "Set the brightness to 80"),
            ("Set the brightness to 50", "make it 80", "Set the brightness to 80"),
            ("Put YouTube on my other screen", "make it Spotify", "Put Spotify on my other screen"),
            ("Set the brightness to 50 percent", "not fifty, eighty", "Set the brightness to 80 percent"),
            ("Set the brightness to 50", "brighter", "make the screen brighter"),
            ("Set the brightness to 50", "too bright", "make the screen darker"),
            ("Make the screen brighter", "a bit more", "make the screen brighter"),
            ("Make the screen brighter", "too much", "make the screen darker"),
            ("Make the interface darker", "make it brighter", "make the interface brighter"),
            ("Dim the desk lamp", "a bit more", "make the desk lamp darker"),
            ("Dim the desk lamp", "too dark", "make the desk lamp brighter"),
            ("Make the screen brighter", "no, 80 percent", "set the brightness to 80 percent"),
            ("Set Discord to 40 percent", "no, Spotify", "Set Spotify to 40 percent"),
            ("Set Discord to 40 percent", "make it 60", "Set Discord to 60 percent"),
            ("Mute Discord", "make it 60", "set discord to 60 percent"),
            ("Volume up", "make it 40", "set the volume to 40 percent"),
            ("Set the volume to 40", "no, fifty percent", "Set the volume to 50"),
            ("Turn on the kitchen light", "and the living room too", "Turn on the living room light"),
            ("Turn on the kitchen light", "make it red", "turn the kitchen light red"),
            ("Turn the lights red", "no, blue", "turn the lights blue"),
            ("Change your theme to blue", "no, red", "Change your theme to red"),
            ("Show me Berlin on the map", "no, Hamburg", "Show me Hamburg on the map"),
            ("Spell necessary", "no, accessory", "Spell accessory"),
            ("Scroll down", "more", "scroll down"),
            ("Scroll down", "too far", "scroll up"),
            ("Skip ahead 30 seconds", "no, 60", "Skip ahead 60 seconds"),
            ("Skip ahead 30 seconds", "further", "go forward 10 seconds"),
            ("Close Chrome", "no, Firefox", "Close Firefox"),
            ("Take a screenshot", "Do that again", "Take a screenshot"),
            ("Take a screenshot", "Once more, please", "Take a screenshot"),
            ("Take a screenshot", "Mach das noch mal", "Take a screenshot"),
        ] {
            match meant(&after(order), said) {
                Some(Meant::Order(meant, _)) if meant == now => {}
                other => wrong.push(format!("{order} – {said}: {other:?}")),
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn a_question_he_answered_of_himself_is_put_right_too() {
        let asked = |order: &str| Last { order: order.into(), ..Last::default() };
        for (order, said, now) in [("What's the capital of France?", "I meant Italy", "What's the capital of Italy?"), ("What's the capital of France?", "no, Italy", "What's the capital of Italy?")] {
            assert_eq!(meant(&asked(order), said), Some(Meant::Order(now.into(), None)), "{order} – {said}");
        }
        for (order, said) in [("I am bored", "no, Italy"), ("What's the capital of France?", "No, I don't think so"), ("What's the capital of France?", "Not that one")] {
            assert_eq!(meant(&asked(order), said), None, "{order} – {said}");
        }
        // "Look it up": that question, on the web; nothing of his own.
        for (order, now) in [("What's the capital of France?", "search the web for What's the capital of France"), ("How tall is the Eiffel Tower", "search the web for How tall is the Eiffel Tower")] {
            for said in ["Look it up", "No, look it up, please.", "Google it", "Search the web for it", "Can you look that up?", "Schau das mal im Internet nach"] {
                assert_eq!(meant(&asked(order), said), Some(Meant::Order(now.into(), None)), "{order} – {said}");
            }
            assert!(crate::intents::live_info_query(now).is_some(), "{now}");
        }
        assert_eq!(meant(&Last { order: "Look up the height of the Eiffel Tower".into(), tool: "web_search".into(), args: json!({ "query": "the height of the eiffel tower" }), done: true, sent: false }, "look it up"), Some(Meant::Order("search the web for the height of the eiffel tower".into(), None)));
        for order in ["What's my name?", "Tell me something", ""] {
            assert!(matches!(meant(&asked(order), "look it up"), Some(Meant::Ask(..))), "{order}");
        }
    }

    #[test]
    fn what_hung_on_the_order_before_it_is_done_again_as_a_call() {
        // ("Put socks on it" is no order alone: the list was the one before it.)
        let socks = json!({ "title": "Packing list", "type": "Checklist", "add_items": [{ "text": "socks" }] });
        let last = Last { order: "Put socks on it".into(), tool: "create_or_update_widget".into(), args: socks.clone(), done: true, sent: false };
        assert_eq!(meant(&last, "Do that again"), Some(Meant::Call("create_or_update_widget", socks)));
        // Nothing to do again is said, and never guessed at: the model took back a list for it.
        for last in [Last::default(), Last { order: "I am bored".into(), ..Last::default() }, after("Undo that")] {
            assert!(matches!(meant(&last, "Do that again"), Some(Meant::Say(_))), "{last:?}");
        }
        assert_eq!(meant(&Last { order: "Volume up".into(), tool: "media_and_volume_control".into(), args: json!({ "action": "volume_up" }), done: true, sent: false }, "Not that one"), Some(Meant::Say("Which one do you mean, Sir?")));
    }

    #[test]
    fn what_has_nothing_to_do_with_it_stays_as_it_is() {
        // (2026-12-29: "Open Discord if it's not open" was "Open Discord if it's", and what followed "not" was the wrong one.)
        for said in ["Open Discord if it's not open", "Tell Max I'm not coming", "Tell Max that the game is not working", "Schreib Max, dass ich nicht komme", "The song is not loud enough"] {
            assert_eq!(meant(&after("Open Chrome"), said), None, "{said}");
        }
        assert_eq!(crate::kit::say("", "Five stacks, Sir."), "Five stacks, Sir.\nSpoken: Five stacks, Sir.");
        for (order, said) in [
            ("Open Chrome", "no"), ("Open Chrome", "no, thanks"), ("Open Chrome", "No, I don't think so"), ("Open Chrome", "Never mind"), ("Open Chrome", "Actually, never mind"), ("Open Chrome", "Wait, what?"),
            ("Open Chrome", "no, you idiot"), ("Open Chrome", "Firefox"), ("Open Chrome", "No, open Firefox"), ("Open Chrome", "and open Discord"), ("Open Chrome", "What time is it?"), ("Open Chrome", "no, that's fine"),
            ("Open Chrome", "more"), ("Open Chrome", "make it 40"), ("Play Thunderstruck by ACDC", "no, that's not it"), ("Play Thunderstruck by ACDC", "I don't think so"), ("What's the weather in Stuttgart?", "that's nice"),
            ("Set the volume to 40", "no, it's fine"),
            ("Open Chrome", "no worries"), ("Open Chrome", "no, perfect"), ("Open Chrome", "No problem."), ("Open Chrome", "no, all done"), ("Open Chrome", "no, just kidding"), ("Open Chrome", "and then?"), ("Open Chrome", "and so?"),
            ("Open Chrome", "no, blubber"), ("Open Chrome", "Nein, alles gut"), ("Play some jazz", "no, perfect"), ("Play some jazz", "no worries"), ("What's the weather in Stuttgart?", "no, really?"), ("Translate good morning to French", "no, perfect"),
            ("Scroll down", "no more"), ("Make the screen brighter", "No more, please"), ("Skip ahead 30 seconds", "no further"),
        ] {
            assert_eq!(meant(&after(order), said), None, "{order} – {said}");
        }
    }

    #[test]
    fn the_wrong_one_goes_before_the_right_one_comes() {
        let back = |order: &str, said: &str| match meant(&after(order), said) {
            Some(Meant::Order(_, back)) => back,
            other => panic!("{order} – {said}: {other:?}"),
        };
        assert_eq!(back("Turn on the kitchen light", "no, the living room"), Some(("smart_home", json!({ "action": "off", "target": "kitchen light" }))));
        assert_eq!(back("Turn on the kitchen light", "and the living room too"), None);
        assert_eq!(back("Open the mixer", "no, Discord").map(|(tool, _)| tool), Some("undo_last_action"));
        assert_eq!(back("Open Chrome", "no, Firefox"), None, "it may have been open before");
        // Not said what is right: asked for, and the answer completes that very order.
        for (order, said, blank, answer, whole) in [
            ("Open Chrome", "Wrong one", "Open {}", "Firefox", "Open Firefox"),
            ("Turn on the kitchen light", "That's the wrong lamp", "Turn on the {}", "the living room light", "Turn on the living room light"),
            ("Play Thunderstruck by ACDC", "not that one", "Play {} by ACDC", "Highway to Hell", "Play Highway to Hell by ACDC"),
            ("Play Thunderstruck by ACDC", "wrong band", "Play Thunderstruck by {}", "Metallica", "Play Thunderstruck by Metallica"),
            ("Open Firefox on the left monitor", "wrong app", "Open {} on the left monitor", "Chrome", "Open Chrome on the left monitor"),
            ("Open Firefox on the left monitor", "the wrong monitor", "Open Firefox on the {} monitor", "", ""),
            ("Search YouTube for cats", "wrong one", "Search YouTube for {}", "dogs", "Search YouTube for dogs"),
        ] {
            let Some(Meant::Ask(args, back)) = meant(&after(order), said) else { panic!("{order} – {said}") };
            assert_eq!(back.is_some(), order.contains("light"), "{order}: a lamp goes off again");
            assert_eq!((&args["orders"][0], &args["question"]), (&json!(blank), &json!("Which one, Sir?")), "{order}");
            if !answer.is_empty() {
                assert_eq!(crate::missing::completed(&args, answer).as_deref(), Some(whole), "{order} – {answer}");
            }
        }
    }

    #[test]
    fn what_went_to_someone_else_is_not_sent_again() {
        let _kept = crate::kit::test_lock();
        began("Tell Max I'm late and open Chrome");
        note("send_whatsapp_message", &json!({}), true);
        note("open_application", &json!({ "app_name": "chrome" }), true);
        assert!(matches!(taken_up("do that again"), Some(Meant::Say(_))));
    }

    #[test]
    fn anything_else_he_says_uses_the_last_order_up() {
        let _kept = crate::kit::test_lock();
        let (tool, args) = call_of("Open the mixer").unwrap();
        let ordered = || {
            began("Open the mixer");
            note(&tool, &args, true);
        };
        ordered();
        assert_eq!(taken_up("no, the radar"), Some(Meant::Order("Open the radar".into(), Some(("undo_last_action", json!({ "within_s": 1 }))))));
        assert_eq!(taken_up("no, the radar"), None, "taken up once");
        ordered();
        assert_eq!(taken_up("What time is it?"), None);
        assert_eq!(taken_up("no, the radar"), None, "that was about the time");
    }
}
