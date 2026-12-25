//! "Tell me a joke", "a riddle", "a fun fact": told at once from a hand-picked list, none twice
//! before all were told. (The small language model invents jokes without a point and facts that
//! are none.) One about something of Sir's ("a joke about cats") is still the model's.

use crate::pattern::{re, Regex};
use serde_json::{json, Value};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

pub const TOOL: &str = "light_talk";

const JOKES: &[&str] = &[
    "I asked a librarian for a book about paranoia, Sir. She whispered: it's right behind you.",
    "A photon checks into a hotel. The porter asks where its luggage is. It says: I'm travelling light.",
    "There are two hard things in computing, Sir: naming things, clearing caches, and off-by-one errors.",
    "I would tell you a joke about lost packets, Sir, but you might not get it.",
    "A skeleton walks into a bar and orders a beer and a mop.",
    "Parallel lines have so much in common. It's a shame they'll never meet.",
    "A man told his suitcase there would be no holiday this year. Now he has emotional baggage.",
    "What do you call a fish without an eye? Fsh.",
    "Why did the scarecrow get promoted? He was outstanding in his field.",
    "Time flies like an arrow, Sir. Fruit flies like a banana.",
    "Why can't you trust atoms? They make up everything.",
    "What is brown and sticky? A stick.",
    "I have a joke about construction, Sir, but I'm still working on it.",
    "Two goldfish sit in a tank. One says to the other: do you know how to drive this thing?",
    "Why did the bicycle fall over? It was two tired.",
    "A database query walks into a bar, goes up to two tables and asks: may I join you?",
    "How do you comfort a JavaScript bug? You console it.",
    "Why don't eggs tell jokes? They would crack each other up.",
    "A wallet is like an onion, Sir. Opening it makes people cry.",
    "What did the ocean say to the beach? Nothing. It just waved.",
    "Why was the maths book so sad? It had too many problems.",
    "The past, the present and the future walk into a bar. It was tense.",
    "What position does a ghost play in football? Ghoulkeeper.",
    "Why did the golfer bring two pairs of trousers? In case he got a hole in one.",
    "Why was the computer cold? It had left its Windows open.",
    "What do you call a factory that makes fairly good things? A satisfactory.",
    "Never trust stairs, Sir. They are always up to something.",
    "What is orange and sounds like a parrot? A carrot.",
    "How does a penguin build its house? Igloos it together.",
    "Why do bees have sticky hair? Because of the honeycombs.",
    "I read a book about anti-gravity, Sir. It is impossible to put down.",
    "What do you get when you cross a snowman with a vampire? Frostbite.",
    "Why did the coffee go to the police? It had been mugged.",
    "How many tickles does it take to make an octopus laugh? Ten tickles.",
    "Schrödinger's cat walks into a bar. And doesn't.",
    "I asked the refrigerator for a joke, Sir. It gave me the cold shoulder.",
];

const FACTS: &[&str] = &[
    "Honey hardly ever spoils: pots of it from ancient Egyptian tombs could still be eaten.",
    "An octopus has three hearts, and its blood is blue.",
    "A day on Venus is longer than its year.",
    "Botanically speaking, a banana is a berry, and a strawberry is not.",
    "There are more possible games of chess than atoms in the observable universe.",
    "The Eiffel Tower is up to fifteen centimetres taller in summer, because the iron expands.",
    "Sharks are older than trees, by some fifty million years.",
    "Wombats leave droppings in the shape of cubes.",
    "The national animal of Scotland is the unicorn.",
    "The shortest war in history, between Britain and Zanzibar in 1896, lasted about forty minutes.",
    "The light you see from the Sun left it a little more than eight minutes ago.",
    "A bolt of lightning is about five times as hot as the surface of the Sun.",
    "In 1947 engineers at Harvard taped a moth into their logbook as the first actual case of a computer bug.",
    "Cleopatra lived closer in time to the Moon landing than to the building of the Great Pyramid.",
    "The University of Oxford is older than the Aztec empire.",
    "Sea otters hold paws while they sleep, so that they don't drift apart.",
    "Your brain is about two percent of your weight, and uses about twenty percent of your energy.",
    "At its triple point, water boils and freezes at the same time.",
    "A teaspoon of a neutron star would weigh as much as a mountain.",
    "A hill in New Zealand has the longest place name in the world, with eighty-five letters.",
    "Nintendo was founded in 1889, and began with playing cards.",
    "The dot over the letter i has a name: it is called a tittle.",
    "Crows remember the faces of people who treated them badly, for years.",
    "The creeper in Minecraft began as a pig whose model had gone wrong.",
    "Butterflies taste with their feet.",
    "The Moon moves away from us by nearly four centimetres every year.",
    "A group of flamingos is called a flamboyance.",
    "The oldest written joke we know is almost four thousand years old, Sumerian, and about breaking wind.",
    "A penguin at Edinburgh Zoo, Sir Nils Olav, was knighted by Norway.",
    "In the 1830s ketchup was sold as medicine.",
    "There are more trees on Earth than stars in the Milky Way.",
    "The first call from a mobile phone, in 1973, went to a rival engineer, to tell him about it.",
    "The computer that steered Apollo 11 to the Moon had about four kilobytes of working memory.",
    "Germany has more than three thousand registered kinds of bread.",
    "The man who designed the Pringles tin had some of his ashes buried in one.",
    "The eye of an ostrich is bigger than its brain.",
];

/// (the riddle, its answer, the word a right guess holds)
const RIDDLES: &[(&str, &str, &str)] = &[
    ("What has keys but opens no lock?", "a piano", "piano"),
    ("What gets wetter the more it dries?", "a towel", "towel"),
    ("What has a neck but no head?", "a bottle", "bottle"),
    ("The more of them you take, the more you leave behind. What are they?", "footsteps", "step"),
    ("What has hands but cannot clap?", "a clock", "clock"),
    ("What travels around the world and stays in its corner?", "a stamp", "stamp"),
    ("What has one eye but cannot see?", "a needle", "needle"),
    ("What goes up and never comes down?", "your age", "age"),
    ("What has cities but no houses, forests but no trees, and rivers but no water?", "a map", "map"),
    ("What can you catch but never throw?", "a cold", "cold"),
    ("What belongs to you, but is used more by others?", "your name", "name"),
    ("What has many teeth but never bites?", "a comb", "comb"),
    ("What answers you in any language, without ever having learnt one?", "an echo", "echo"),
    ("What gets bigger the more you take away from it?", "a hole", "hole"),
    ("What do you break by saying its name?", "silence", "silence"),
    ("What has a mouth but never speaks, and a bed but never sleeps?", "a river", "river"),
    ("What must be broken before you can use it?", "an egg", "egg"),
    ("What fills a whole room and takes up no space?", "light", "light"),
    ("What is full of holes and still holds water?", "a sponge", "sponge"),
    ("What comes once in a minute, twice in a moment, and never in a thousand years?", "the letter M", "m"),
];

static ASKS: LazyLock<Regex> = LazyLock::new(|| {
    const A: &str = r"(?:a|an|another|one\s+more|some|einen|ein|noch\s+einen|noch\s+ein|noch\s+eins)";
    const KIND: &str = r"(?:(?:good|funny|short|quick|new|better|bad|dad|clean|fun|interesting|random|cool|weird|hard|easy|guten|kurzen|interessanten)\s+)*";
    re(&format!(
        r"^(?:(?:can|could|will)\s+you\s+)?(?:tell|give|ask|erzähl|erzähle|sag|stell|gib)\s+(?:me\s+|us\s+|mir\s+|uns\s+)?{A}\s+{KIND}(?P<what>jokes?|facts?|riddles?|witz|fakt|rätsel)$|^(?:another|one\s+more)\s+(?P<what2>joke|fact|riddle)$|^(?:do\s+you\s+know|have\s+you\s+got|got|kennst\s+du)\s+(?:a|any|einen|ein)\s+{KIND}(?P<what3>jokes?|riddles?|fun\s+facts?|facts?|witz|rätsel)$|^(?P<laugh>make\s+me\s+laugh|bring\s+mich\s+zum\s+lachen)$|^(?P<fact>(?:tell|teach)\s+me\s+something\s+(?:interesting|new|cool|surprising|i\s+dont\s+know)|(?:fun|random)\s+fact|erzähl(?:e)?\s+mir\s+(?:was|etwas)\s+(?:interessantes|spannendes|neues))$"
    ))
});

pub fn command(s: &str) -> Option<Value> {
    if let Some(kind) = again(s) {
        return Some(json!({ "kind": kind }));
    }
    if let Some(c) = ASKS.captures(s) {
        let what = ["what", "what2", "what3"].iter().find_map(|n| c.name(n)).map_or(if c.name("fact").is_some() { "fact" } else { "joke" }, |m| m.as_str());
        let kind = if what.contains("fa") { "fact" } else if what.starts_with('r') { "riddle" } else { "joke" };
        return Some(json!({ "kind": kind }));
    }
    guess(s).map(|guess| json!({"kind": "answer", "guess": guess}))
}

/// What he told last, a joke, a fact or a riddle, and when.
static TOLD: Mutex<Option<(&'static str, Instant)>> = Mutex::new(None);

/// "Another one", "noch einer" right after a joke: one more of its kind. (Else it is the next song.)
pub fn again(said: &str) -> Option<&'static str> {
    static ANOTHER: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:(?:ok|okay|haha|ha|yes|good|nice|great|ja|gut|and|und)\s+)*(?:(?:(?:can|could)\s+you\s+)?(?:tell|give)\s+(?:me|us)\s+|erzähle?\s+(?:mir|uns)\s+)?",
            r"(?:another(?:\s+one)?|one\s+more|(?:a\s+)?(?:new|better|different)\s+one|noch\s+(?:einen|einer|eins|eine|ein))$"
        ))
    });
    let told = (*TOLD.lock().unwrap_or_else(|e| e.into_inner())).filter(|(_, at)| at.elapsed() < Duration::from_secs(120));
    told.filter(|_| ANOTHER.is_match(&crate::intents::normalize_phrase(said).replace(',', ""))).map(|(kind, _)| kind)
}

/// The riddle he asked, until it is solved or a while has passed.
static ASKED: Mutex<Option<(usize, Instant)>> = Mutex::new(None);

fn asked() -> Option<usize> {
    ASKED.lock().unwrap_or_else(|e| e.into_inner()).filter(|(_, at)| at.elapsed() < Duration::from_secs(120)).map(|(i, _)| i)
}

/// A guess at the riddle he asked, or "" for "I give up".
fn guess(s: &str) -> Option<String> {
    // ("I give up, what is it?", "no idea, tell me".)
    static GIVES_UP: LazyLock<Regex> = LazyLock::new(|| {
        const SO: &str = r"(?:what(?:s|\s+is)\s+(?:the\s+(?:answer|solution)|it)|(?:i\s+)?give\s+up|tell\s+me(?:\s+the\s+answer|\s+what\s+it\s+is)?|(?:(?:i\s+have\s+|ive\s+got\s+)?no\s+)?(?:idea|clue)|(?:i\s+)?dont\s+know|idk|keine\s+ahnung|ich\s+gebe\s+auf|(?:ich\s+)?weiß\s+(?:ich\s+|es\s+)?nicht|sags?\s+(?:es\s+)?mir|was\s+ist\s+(?:es|die\s+(?:antwort|lösung)))";
        re(&format!(r"^(?:(?:ok|okay|no|hmm|well|nein|na\s+gut)[\s,.!]+)*{SO}(?:[\s,.!?]+(?:(?:so|and|but|then|sir|also|und)[\s,.!]+)*{SO})*[.!?]*$"))
    });
    static GUESSES: LazyLock<Regex> = LazyLock::new(|| re(r"^(?P<lead>(?:is\s+it|its|it\s+is|maybe|perhaps|i\s+think\s+its|i\s+say|ist\s+es)\s+)?(?P<g>(?:(?P<one>a|an|ein|eine)|the|my|your|der|die|das)\s+\S+(?P<more>\s+\S+)?|\S+)$"));
    let (.., word) = RIDDLES[asked()?];
    if GIVES_UP.is_match(s) {
        return Some(String::new());
    }
    let c = GUESSES.captures(s)?;
    let guess = c["g"].to_string();
    // (What is wrong counts as a guess only where it is said as one: "a candle", "is it the
    // moon". "Next", "my playlist" and "the lights off" are orders.)
    let right = s.split_whitespace().any(|w| w == word || word.len() > 3 && w.contains(word));
    let said_as_one = c.name("lead").is_some() || c.name("one").is_some() && c.name("more").is_none();
    (right || said_as_one && guess.contains(' ')).then_some(guess)
}

/// Whether these words answer the riddle he has just asked.
pub fn would_answer(text: &str) -> bool {
    asked().is_some() && guess(&crate::intents::normalize_phrase(text)).is_some()
}

/// Whether his riddle waits for its answer.
pub fn waits() -> bool {
    asked().is_some()
}

pub fn run(args: &Value) -> Result<String, String> {
    let kind = args["kind"].as_str().unwrap_or("joke");
    if let Some(told) = ["joke", "fact", "riddle"].into_iter().find(|told| *told == kind) {
        *TOLD.lock().unwrap_or_else(|e| e.into_inner()) = Some((told, Instant::now()));
    }
    let line = match kind {
        "fact" => FACTS[next(kind, FACTS.len())].to_string(),
        "riddle" => {
            let i = next(kind, RIDDLES.len());
            *ASKED.lock().unwrap_or_else(|e| e.into_inner()) = Some((i, Instant::now()));
            RIDDLES[i].0.to_string()
        }
        "answer" => {
            let (_, answer, word) = RIDDLES[asked().ok_or("I haven't asked you a riddle, Sir.")?];
            let guess = args["guess"].as_str().unwrap_or("");
            let right = guess.split_whitespace().any(|w| w == word || word.len() > 3 && w.contains(word));
            if guess.is_empty() || right {
                *ASKED.lock().unwrap_or_else(|e| e.into_inner()) = None;
            }
            match (guess.is_empty(), right) {
                (true, _) => format!("It is {answer}, Sir."),
                (_, true) => format!("Quite right, Sir: {answer}."),
                _ => "I'm afraid not, Sir.".to_string(),
            }
        }
        _ => JOKES[next("joke", JOKES.len())].to_string(),
    };
    Ok(crate::kit::say(&line, &line))
}

/// The next one of its kind: they go round in an order that jumps about, begun anywhere, and
/// how far he is stays in his store.
fn next(kind: &str, of: usize) -> usize {
    let told = crate::kit::get(TOOL, kind).and_then(|v| v.as_u64()).unwrap_or_else(|| crate::widgets::now_ms() as u64 % of as u64);
    let _ = crate::kit::put(TOOL, kind, &json!(told + 1));
    place(told as usize, of)
}

fn place(told: usize, of: usize) -> usize {
    // (A step that shares no factor with the length meets every one before it meets one twice.)
    let step = [7, 11, 13, 17].into_iter().find(|step| of % step != 0).unwrap_or(1);
    told * step % of
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn order(said: &str) -> Option<Value> {
        command(&crate::intents::normalize_phrase(said))
    }

    #[test]
    fn a_joke_a_fact_or_a_riddle_is_told_at_once_and_none_twice() {
        for (said, kind) in [
            ("Tell me a joke", "joke"),
            ("Can you tell me another good joke?", "joke"),
            ("Do you know any jokes?", "joke"),
            ("Make me laugh", "joke"),
            ("Erzähl mir einen Witz", "joke"),
            ("Tell me a fun fact", "fact"),
            ("Tell me something interesting", "fact"),
            ("Give me a riddle", "riddle"),
            ("Stell mir ein Rätsel", "riddle"),
        ] {
            assert_eq!(order(said), Some(json!({ "kind": kind })), "{said}");
        }
        for other in ["Tell me a joke about cats", "What is a joke", "Tell me a fact about Berlin", "That was a joke", "Tell me something about Rome"] {
            assert_eq!(order(other), None, "{other}");
        }
        for of in [JOKES.len(), FACTS.len(), RIDDLES.len()] {
            assert_eq!((0..of).map(|told| place(told, of)).collect::<HashSet<_>>().len(), of, "every one once");
        }
        for line in JOKES.iter().chain(FACTS).chain(RIDDLES.iter().map(|(riddle, ..)| riddle)) {
            assert!(line.len() <= 130 && line.ends_with(['.', '?']), "{line}");
        }
    }

    #[test]
    fn a_riddle_waits_for_its_answer() {
        let _alone = crate::kit::test_lock();
        assert!(!would_answer("a piano"), "nothing asked");
        // One more of what he told last, and of nothing where he told nothing.
        *TOLD.lock().unwrap() = None;
        assert_eq!(order("Another one"), None);
        for (first, more, kind) in [("Tell me a joke", "Another one.", "joke"), ("Tell me a fun fact", "Haha, tell me another one!", "fact"), ("Give me a riddle", "Noch eins, bitte", "riddle")] {
            run(&order(first).unwrap()).unwrap();
            assert_eq!(order(more), Some(json!({ "kind": kind })), "{more}");
            assert!(again("next song").is_none() && again("another coffee").is_none());
        }
        (*TOLD.lock().unwrap(), *ASKED.lock().unwrap()) = (None, None);
        let ask = |i: usize| *ASKED.lock().unwrap() = Some((i, Instant::now()));
        let said = |text: &str| run(&order(text).unwrap_or_else(|| panic!("{text}: {}", crate::intents::normalize_phrase(text)))).unwrap();
        ask(0);
        assert!(would_answer("Is it a door?") && !would_answer("What time is it?") && !would_answer("stop") && !would_answer("open Discord please"));
        // What he orders or tells someone else is no guess.
        for other in ["my playlist", "the calendar", "the lights off", "a little louder please", "the kids are", "next"] {
            assert!(!would_answer(other), "{other}");
        }
        assert!(said("A door").contains("afraid not") && waits());
        assert!(said("A piano!").contains("Quite right") && !waits());
        ask(3);
        assert!(said("Footsteps").contains("Quite right"));
        for given in ["I give up", "I give up, what is it?", "No idea. Tell me the answer.", "Keine Ahnung, sag es mir"] {
            ask(1);
            assert!(crate::compound_planner::plan(given, &crate::intent_engine::ReflexContext::live()).is_none(), "{given}");
            assert!(said(given).contains("It is a towel") && !waits(), "{given}");
        }
    }
}
