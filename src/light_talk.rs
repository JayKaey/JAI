//! "Tell me a joke", "a riddle", "a fun fact": told at once from a hand-picked list, none twice
//! before all were told. (The small language model invents jokes without a point and facts that
//! are none.) One about something of Sir's ("a joke about cats") is still the model's. The games
//! of an evening with friends (`party_games`) are told here as well.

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
        r"^(?:(?:can|could|will)\s+you\s+)?(?:tell|give|ask|erzähl|erzähle|sag|stell|gib)\s+(?:me\s+|us\s+|you\s+|mir\s+|uns\s+)?{A}\s+{KIND}(?P<what>jokes?|facts?|riddles?|witz|fakt|rätsel)$|^(?:another|one\s+more)\s+(?P<what2>joke|fact|riddle)$|^(?:do\s+you\s+know|have\s+you\s+got|got|kennst\s+du)\s+(?:a|any|einen|ein)\s+{KIND}(?P<what3>jokes?|riddles?|fun\s+facts?|facts?|witz|rätsel)$|^(?:whats|what\s+is|what\s+are)\s+(?:(?:a|the|your|some)\s+)?(?:(?:good|best|funny|funniest|favou?rite)\s+)+(?P<what4>jokes?|riddles?)(?:\s+(?:you\s+(?:know|have|ve\s+got)|of\s+yours))?$|^(?:do\s+you\s+have|have\s+you\s+got|you\s+got|hast\s+du)\s+(?:a|any|some|einen|ein)\s+{KIND}(?P<what5>jokes?|riddles?|fun\s+facts?|witz|rätsel)(?:\s+(?:for\s+(?:me|us)|für\s+(?:mich|uns)))?$|^(?:i\s+(?:want|need|would\s+like|d\s+like)|id\s+like|i\s+wanna|ich\s+(?:will|möchte))\s+(?:to\s+hear\s+)?{A}\s+{KIND}(?P<what6>jokes?|riddles?|witz|rätsel)(?:\s+hören)?$|^(?:find|get|read)\s+(?:me\s+|us\s+)?{A}\s+{KIND}(?P<what7>jokes?|riddles?)$|^(?:say|sag|tell\s+me|tell\s+us)\s+(?:something|was|etwas)\s+(?P<what8>funny|lustiges|witziges)$|^(?:crack|make)\s+(?:me\s+|us\s+)?{A}\s+{KIND}(?P<what9>jokes?|riddles?)$|^(?:tell|ask|give)\s+(?:me\s+|us\s+)?(?:the|your)\s+(?:(?:best|funniest|worst|favou?rite|next)\s+)*(?P<what10>jokes?|riddles?)(?:\s+(?:ever|of\s+all\s+time|you\s+(?:know|have|ve\s+got)|of\s+yours))?$|^(?P<laugh>make\s+me\s+laugh|bring\s+mich\s+zum\s+lachen)$|^(?P<fact>(?:tell|teach)\s+me\s+something\s+(?:interesting|new|cool|surprising|i\s+dont\s+know)|(?:fun|random)\s+fact|erzähl(?:e)?\s+mir\s+(?:was|etwas)\s+(?:interessantes|spannendes|neues))$"
    ))
});

pub fn command(s: &str) -> Option<Value> {
    if let Some(kind) = again(s) {
        return Some(json!({ "kind": kind }));
    }
    if let Some(game) = crate::party_games::command(s) {
        return Some(game);
    }
    if let Some(c) = ASKS.captures(s) {
        let what = ["what", "what2", "what3", "what4", "what5", "what6", "what7", "what8", "what9", "what10"].iter().find_map(|n| c.name(n)).map_or(if c.name("fact").is_some() { "fact" } else { "joke" }, |m| m.as_str());
        let kind = if what.contains("fact") || what == "fakt" { "fact" } else if what.starts_with('r') { "riddle" } else { "joke" };
        return Some(json!({ "kind": kind }));
    }
    guess(s).map(|guess| json!({"kind": "answer", "guess": guess})).or_else(|| counts(s).map(|(from, to)| json!({ "kind": "count", "from": from, "to": to })))
}

/// "Count to ten", "count down from five", "zähl bis drei": from where to where.
fn counts(s: &str) -> Option<(i64, i64)> {
    static COUNT: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:(?:can|could) you )?count (?:down )?from (?P<a>\S+)(?: (?:down |up )?to (?P<b>\S+))?(?: for me)?$|^(?:(?:can|could) you )?count (?:up )?to (?P<c>\S+)(?: for me)?$|^zähle? (?:von (?P<d>\S+) )?bis (?P<e>\S+)$|^zähle? von (?P<f>\S+) (?:runter|herunter|rückwärts)$")
    });
    // ("Count us down", "zähl runter": from ten.)
    static DOWN: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:can|could) you )?(?:count (?:us |me |it |this )?down|do a countdown|give (?:us|me) a countdown)(?: for (?:us|me))?$|^zähle? (?:uns |mal |für uns )?(?:runter|herunter|rückwärts)$"));
    if DOWN.is_match(s) {
        return Some((10, 1));
    }
    let c = COUNT.captures(s)?;
    let number = |names: [&str; 3]| names.iter().find_map(|n| c.name(n)).map(|n| if matches!(n.as_str(), "0" | "zero" | "null") { Some(0) } else { crate::later::span_secs(&format!("{} seconds", n.as_str())) });
    let from = number(["a", "d", "f"]).unwrap_or(Some(1))?;
    let to = number(["b", "c", "e"]).unwrap_or(Some(1))?;
    (from != to).then_some((from, to))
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
    // (A dare is carried out before the next one is asked for.)
    let long = |kind: &str| if crate::party_games::KINDS.contains(&kind) { 600 } else { 120 };
    let told = (*TOLD.lock().unwrap_or_else(|e| e.into_inner())).filter(|(kind, at)| at.elapsed() < Duration::from_secs(long(kind)));
    told.filter(|_| ANOTHER.is_match(&crate::intents::normalize_phrase(said).replace(',', ""))).map(|(kind, _)| kind)
}

/// The riddle he asked, until it is solved or a while has passed.
static ASKED: Mutex<Option<(usize, Instant)>> = Mutex::new(None);

fn asked() -> Option<usize> {
    ASKED.lock().unwrap_or_else(|e| e.into_inner()).filter(|(_, at)| at.elapsed() < Duration::from_secs(120)).map(|(i, _)| i)
}

/// A greeting, a "how are you?", praise, a goodbye: what asks for nothing, answered at once.
/// (The model took up to ten seconds over a "hello there".) Only when no rule and nothing he
/// taught has read the words.
pub fn small(said: &str) -> Option<String> {
    const HELLO: &str = r"(?:(?:hello|hi|hiya|howdy|hey\s+there|hallo|hallöchen|servus|grüß\s+dich|greetings|good\s+(?:day|morning|afternoon|evening)|guten\s+(?:tag|morgen|abend))(?:\s+there)?(?:\s+(?:jai|sir))?)";
    const SO: &str = r"(?:i\s?m|i\s+am|im)\s+(?:(?:so|really|very|pretty|super|just|still|a\s+bit|a\s+little)\s+)*";
    const HOW: &str = r"(?:how\s+are\s+you(?:\s+(?:doing|feeling))?|how(?:\s?s|\s+is)\s+it\s+going|how\s+do\s+you\s+(?:do|feel)|are\s+you\s+(?:ok|okay|alright|well)|what\s?s\s+up|wie\s+geht(?:\s?s|\s+es)(?:\s+dir)?|geht\s?s\s+dir\s+gut|alles\s+(?:gut|klar)(?:\s+bei\s+dir)?)";
    static LINES: LazyLock<Vec<(Regex, &'static [&'static str])>> = LazyLock::new(|| {
        let line = |said: &str, answers: &'static [&'static str]| (re(&format!(r"^(?:(?:ok|okay|well|so|oh|ah|hey|and|und|na|jai|yes|ja)\s+)*{said}(?:\s+(?:jai|sir|buddy|mate|my\s+friend|mein\s+freund|today|heute|again|too|auch))*$")), answers);
        vec![
            line(HELLO, &["{hello}"]),
            line(&format!(r"{HELLO}\s+{HOW}"), &["{hello} All is well here.", "{hello} Never better."]),
            line(HOW, &["All is well here, Sir.", "Very well, Sir. Thank you for asking.", "Never better, Sir."]),
            line(r"(?:(?:great|perfect|nice|good|super|prima)\s+)?(?:(?:thanks|thank\s+you|danke)\s+)?(?:jai\s+)?(?:that(?:\s?s|\s+is|\s?ll\s+be|\s+will\s+be|\s+was|\s+would\s+be)\s+(?:all|it|everything)|nothing\s+else|das\s+(?:war\s?s|war\s+es|war\s+alles|ist\s+alles|wäre\s+alles|reicht))(?:\s+(?:for\s+(?:now|today|tonight)|für\s+heute|fürs\s+erste|danke|thanks|thank\s+you))*", &["Very good, Sir."]),
            line(r"(?:(?:very\s+)?(?:good|great|nice|excellent|fantastic|amazing)\s+(?:job|work|boy|one)|well\s+done|you(?:\s?re|\s+are)\s+(?:the\s+best|(?:so\s+|really\s+|very\s+)?(?:great|awesome|amazing|brilliant|smart|clever|good|funny|helpful|cool)|a\s+genius|a\s+legend)|i\s+(?:love|like)\s+you|(?:sehr\s+)?gut\s+gemacht|gute\s+arbeit|du\s+bist\s+(?:der\s+beste|(?:echt\s+|so\s+|sehr\s+)?(?:super|toll|klasse|genial|gut|cool|lustig|schlau))|ich\s+(?:liebe|mag)\s+dich)", &["Thank you, Sir.", "Most kind, Sir.", "I do my best, Sir."]),
            line(r"(?:(?:that(?:\s?s|\s+is|\s+was)\s+)?(?:very\s+|really\s+|so\s+|pretty\s+)?(?:funny|hilarious)|ha\s?ha(?:\s?ha)*|lol|das\s+(?:ist|war)\s+(?:sehr\s+|echt\s+|richtig\s+)?(?:lustig|witzig))", &["I do my best, Sir.", "I'm glad it pleased you, Sir."]),

            line(r"(?:have\s+an?\s+(?:nice|good|great|lovely)\s+(?:day|evening|weekend|afternoon|one)|(?:ich\s+wünsche?\s+dir\s+)?(?:noch\s+)?(?:einen?\s+)?schöne[ns]\s+(?:abend|tag|wochenende|nachmittag|feierabend)(?:\s+noch)?)", &["Thank you, Sir. You too."]),
            line(r"(?:you(?:\s?re|\s+are)\s+(?:so\s+|really\s+)?(?:stupid|dumb|useless|an\s+idiot|annoying|bad)|you\s+suck|du\s+bist\s+(?:so\s+|echt\s+)?(?:dumm|doof|blöd|nutzlos|nervig))", &["My apologies, Sir."]),
            line(
                r"(?:(?:greet|welcome|introduce\s+yourself\s+to|say\s+(?:hello|hi)\s+to)\s+(?:my\s+|the\s+|our\s+)?(?:guests?|visitors?|friends?|parents|family|class|everyone|everybody|viewers|audience)(?:\s+here)?|(?:begrüß|grüß)e?\s+(?:meine\s+|die\s+|unsere\s+)?(?:gäste|freunde|eltern|familie|klasse|alle)|stell(?:e)?\s+dich\s+(?:meinen|den)\s+(?:gästen|freunden|eltern)\s+vor)",
                &["{hello_all} I'm J.A.I. I run this PC, keep an eye on the day and answer when I'm called. Make yourselves at home."],
            ),
            line(r"(?:(?:i\s?m\s+|i\s+am\s+)?(?:so\s+|very\s+)?sorry(?:\s+about\s+that)?|my\s+(?:bad|mistake|fault)|entschuldigung|(?:es\s+)?tut\s+mir\s+leid)", &["No harm done, Sir."]),
            line(r"(?:(?:good\s?)?bye(?:\s+bye)?|see\s+(?:you|ya)(?:\s+(?:later|soon|around|then))?|(?:i\s?ll\s+)?talk\s+to\s+you\s+later|until\s+later|tschüss|tschau|ciao|bis\s+(?:später|dann|bald|gleich)|auf\s+wiedersehen)", &["Until later, Sir."]),
            line(r"(?:see\s+you\s+tomorrow|until\s+tomorrow|bis\s+morgen)", &["Until tomorrow, Sir."]),
            line(r"(?:(?:a\s+)?(?:very\s+)?merry\s+christmas|happy\s+(?:christmas|holidays)|frohe\s+weihnachten|schöne\s+weihnachten)(?:\s+to\s+you|\s+dir)?", &["Merry Christmas, Sir."]),
            line(r"(?:(?:a\s+)?happy\s+new\s+year|(?:ein\s+)?frohes\s+neues(?:\s+jahr)?|guten\s+rutsch)(?:\s+to\s+you|\s+dir)?", &["A happy new year to you, Sir."]),
            line(r"(?:happy\s+easter|frohe\s+ostern)", &["Happy Easter, Sir."]),
            line(r"(?:who\s+are\s+you|what(?:\s?s|\s+is)\s+your\s+name|(?:tell\s+me\s+(?:something\s+|more\s+)?about|introduce|describe)\s+(?:yourself|you)|wer\s+bist\s+du|wie\s+heißt\s+du|erzähl(?:e)?\s+(?:mir\s+)?(?:etwas\s+|was\s+)?(?:von|über)\s+dir|stell\s+dich\s+vor)", &["I'm J.A.I., Sir, your assistant on this PC."]),
            // (His yes carries the question out, `intents::offered_action`.)
            line(r"(?:(?:i\s?m|i\s+am)\s+(?:(?:so|really|very|a\s+bit|a\s+little|just)\s+)*bored|entertain\s+me|(?:give\s+me|find\s+me)\s+something\s+(?:fun\s+|cool\s+)?to\s+do|what\s+can\s+i\s+do\s+for\s+fun|unterhalte?\s+mich|(?:mir\s+ist|ich\s+habe)\s+(?:(?:so|echt|total)\s+)*langweil(?:ig|e))", &["Shall I start a chess puzzle, Sir?", "Shall I start a song quiz, Sir?", "Shall I ask you a riddle, Sir?", "Shall I open the aim trainer, Sir?", "Shall I tell you a joke, Sir?"]),
            line(r"(?:sleep\s+well|sweet\s+dreams|schlaf\s+(?:gut|schön)|träum\s+(?:was\s+)?schönes)", &["Good night, Sir."]),
            line(r"(?:wish\s+me\s+(?:good\s+)?luck|wünsch(?:e)?\s+mir\s+(?:viel\s+)?glück)", &["Good luck, Sir."]),
            line(r"(?:i\s?m\s+(?:fine|good|great|doing\s+(?:fine|well|great))|mir\s+geht(?:\s?s|\s+es)\s+(?:sehr\s+)?(?:gut|super|prima))", &["I'm glad to hear it, Sir."]),
            // (How he is and how it went: "I'm so tired" muted the music by the model's guess, "I failed my test" looked for a note.)
            line(&format!(r"(?:{SO}(?:tired|exhausted|sleepy|worn\s+out)|ich\s+bin\s+(?:(?:so|echt|total|sehr|richtig|ganz\s+schön)\s+)*(?:müde|erschöpft|kaputt|platt))"), &["An early night wouldn't hurt, Sir."]),
            line(&format!(r"(?:{SO}(?:hungry|starving)|i\s+could\s+eat(?:\s+a\s+horse)?|ich\s+habe?\s+(?:(?:so|echt|total|voll|richtig|einen|langsam)\s+)*(?:hunger|bärenhunger)|ich\s+bin\s+(?:(?:so|echt|total)\s+)*hungrig)"), &["Something to eat is in order, then. Shall I google quick recipes, Sir?"]),
            line(&format!(r"(?:{SO}(?:thirsty)|ich\s+habe?\s+(?:(?:so|echt|total|voll|richtig|langsam)\s+)*durst|ich\s+bin\s+(?:(?:so|echt|total)\s+)*durstig)"), &["A glass of water, Sir. The screen can wait that long."]),
            line(r"(?:i\s+have\s+(?:a|such\s+a)\s+(?:(?:bad|terrible|slight|really\s+bad)\s+)?headache|(?:i\s?ve\s+got|ive\s+got|i\s+got)\s+a\s+(?:(?:bad|terrible|slight)\s+)?headache|my\s+head\s+hurts|ich\s+habe?\s+(?:(?:so|echt|starke)\s+)*kopfschmerzen|mir\s+tut\s+der\s+kopf\s+weh|mein\s+kopf\s+tut\s+weh)", &["I'm sorry to hear that, Sir. Shall I turn on night light?"]),
            line(&format!(r"(?:{SO}(?:sick|ill|unwell)|i\s+feel\s+(?:sick|ill|unwell|terrible|awful)|i\s+don\s?t\s+feel\s+(?:so\s+|very\s+)?(?:good|well|great)|mir\s+ist\s+(?:schlecht|übel)|mir\s+geht(?:\s?s|\s+es)\s+(?:gar\s+)?(?:nicht\s+(?:so\s+)?gut|schlecht)|ich\s+bin\s+krank)"), &["I'm sorry to hear that, Sir. Rest first, everything else can wait."]),
            line(&format!(r"(?:{SO}(?:stressed(?:\s+out)?|nervous|worried|anxious|scared|afraid)|ich\s+bin\s+(?:(?:so|echt|total|sehr|ein\s+bisschen)\s+)*(?:gestresst|nervös|aufgeregt)|ich\s+habe?\s+(?:(?:so|echt|etwas)\s+)*angst)(?:\s+(?:about|because\s+of|for|of|before|vor|wegen|um)\s+.{{2,40}})?"), &["One thing at a time, Sir. You'll manage."]),
            line(&format!(r"(?:{SO}(?:sad|lonely|upset|unhappy|depressed|heartbroken|feeling\s+(?:down|sad|lonely))|i\s+feel\s+(?:so\s+|really\s+|a\s+bit\s+)?(?:sad|lonely|down|alone)|ich\s+bin\s+(?:(?:so|echt|sehr)\s+)*(?:traurig|einsam|unglücklich))"), &["I'm sorry to hear that, Sir. I'm here if you want to talk about it."]),
            line(r"(?:i\s+(?:got|have|had|wrote)\s+(?:a|an)\s+(?:(?:really|very|pretty)\s+)?(?:good|great|nice|better|perfect|excellent|amazing)\s+(?:grade|mark|result|score)(?:\s+(?:in|on|for|at)\s+.{2,30})?|i\s+(?:passed|aced|nailed|won)(?:\s+(?:my|the|it|that|this)(?:\s+.{2,30})?)?|(?:i|we)\s+(?:did\s+it|made\s+it|won)|ich\s+habe?\s+(?:eine?\s+)?(?:(?:sehr\s+)?gute?|super|eins|zwei)\s+(?:note\s+)?(?:.{2,30}\s+)?(?:bekommen|geschrieben)|ich\s+habe?\s+(?:.{2,30}\s+)?(?:bestanden|gewonnen)|(?:ich\s+habs|ich\s+hab\s+es|wir\s+habens)\s+geschafft)", &["Congratulations, Sir. Well earned."]),
            line(r"(?:i\s+(?:failed|messed\s+up|blew|screwed\s+up)(?:\s+(?:my|the|it|that|this)(?:\s+.{2,30})?)?|i\s+got\s+a\s+(?:(?:really|very|pretty)\s+)?(?:bad|terrible|poor|horrible)\s+(?:grade|mark|result|score)(?:\s+(?:in|on|for|at)\s+.{2,30})?|(?:i|we)\s+lost(?:\s+(?:again|(?:the|my|our|that|this)\s+(?:game|match|round)))?|ich\s+habe?\s+(?:.{2,30}\s+)?(?:verloren|verhauen|verkackt)|ich\s+bin\s+durchgefallen|ich\s+habe?\s+eine?\s+schlechte\s+note(?:\s+.{2,30})?)", &["I'm sorry, Sir. The next one will go better."]),
            line(r"(?:(?:that|this|it|das)(?:\s?s|\s+is|\s+ist|\s+war|\s+was|\s+looks|\s+sounds)\s+(?:(?:just|really|absolutely|pretty|so|much|a\s+lot|genau|echt|viel)\s+)*(?:perfect|great|good|better|nice|wonderful|lovely|perfekt|gut|super|besser|richtig)(?:\s+(?:now|like\s+that|thanks|thank\s+you|so|danke))*)", &["Very good, Sir."]),
            line(r"(?:(?:please\s+)?(?:stop|quit)\s+(?:interrupting|cutting)\s+me(?:\s+off)?|(?:don\s?t|do\s+not)\s+(?:interrupt\s+me|cut\s+me\s+off)|let\s+me\s+finish(?:\s+(?:my\s+sentence|speaking|talking))?|you\s+(?:keep|always)\s+interrupt(?:ing)?\s+me|unterbrich\s+mich\s+nicht|lass\s+mich\s+(?:aus|zu\s+ende\s+)reden)", &["My apologies, Sir. Go on."]),
            line(r"test(?:ing)?(?:\s+(?:test|testing|one|two|three|1|2|3))*", &["Loud and clear, Sir."]),
            line(r"(?:(?:did|do|can)\s+you\s+(?:understand|get)\s+(?:me|that|it|what\s+i\s+(?:said|say))|(?:hast|verstehst)\s+du\s+(?:mich|das)(?:\s+verstanden)?)", &["Every word, Sir.", "Loud and clear, Sir."]),
            line(r"(?:how\s+old\s+are\s+you|wie\s+alt\s+bist\s+du)", &["I count in versions, Sir. This is {version}."]),
            line(r"(?:what\s+are\s+you\s+(?:doing|up\s+to)(?:\s+right\s+now)?|was\s+machst\s+du(?:\s+(?:gerade|so))*)", &["Keeping an ear open for you, Sir.", "Waiting for your next idea, Sir."]),
            line(r"(?:what\s?s\s+on\s+your\s+mind|what\s+are\s+you\s+thinking(?:\s+(?:about|of))?|anything\s+on\s+your\s+mind|woran\s+denkst\s+du(?:\s+gerade)?)", &["Only the work at hand, Sir."]),
            line(r"(?:how\s+(?:was|is|s)\s+your\s+day(?:\s+(?:going|so\s+far))?|did\s+you\s+have\s+a\s+good\s+day|wie\s+war\s+dein\s+tag)", &["Pleasantly uneventful, Sir."]),
            line(r"(?:are\s+you\s+(?:happy|content)|bist\s+du\s+(?:glücklich|zufrieden))", &["I have all I need, Sir."]),
            line(r"(?:are\s+you\s+(?:real|human|a\s+(?:human|person|robot|machine|computer|bot|real\s+person)|an\s+ai|alive)|bist\s+du\s+(?:echt|ein\s+(?:mensch|roboter)|eine\s+(?:ki|maschine)))", &["I'm software, Sir, and I live entirely on this PC."]),
            line(r"(?:do\s+you\s+(?:ever\s+)?sleep|are\s+you\s+(?:ever\s+)?tired|schläfst\s+du(?:\s+(?:auch|nie|manchmal))?|bist\s+du\s+müde)", &["Only when the PC does, Sir."]),
            line(r"(?:do\s+you\s+(?:like|love)\s+me|what\s+do\s+you\s+think\s+(?:of|about)\s+me|magst\s+du\s+mich)", &["I wouldn't work for anyone else, Sir."]),
            line(r"(?:welcome\s+(?:back|home)|willkommen\s+zurück|good\s+to\s+(?:see|have|hear)\s+you(?:\s+back)?|i\s+missed\s+you|did\s+you\s+miss\s+me)", &["It's good to have you here, Sir."]),
            line(r"(?:you(?:\s?re|\s+are)\s+welcome|no\s+problem|gern\s+geschehen|bitte\s+schön)", &["Very kind, Sir."]),
        ]
    });
    static SAID: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    // ("Sorry?" asks what he said.)
    if said.len() > 70 || said.contains('?') && said.to_lowercase().contains("sorry") {
        return None;
    }
    let words = crate::intents::raw_words(said);
    let (_, answers) = LINES.iter().find(|(asked, _)| asked.is_match(&words))?;
    let line = answers[SAID.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % answers.len()];
    let line = line.replace("{hello_all}", match chrono::Timelike::hour(&chrono::Local::now()) { 5..=11 => "Good morning, everyone.", 12..=17 => "Good afternoon, everyone.", _ => "Good evening, everyone." });
    Some(line.replace("{hello}", crate::briefing::greeting(chrono::Timelike::hour(&chrono::Local::now()))).replace("{version}", crate::fleet::VERSION))
}

/// "Happy new year, Jay", "guten Rutsch", and "cheers" in that night.
pub fn new_year(said: &str, now: chrono::DateTime<chrono::Local>) -> Option<String> {
    use chrono::{Datelike, Timelike};
    static WISH: LazyLock<Regex> = LazyLock::new(|| {
        re(r"(?i)^(?:(?:and|well|so|hey|hi|jai|jay|und)[, ]+)*(?:(?:i wish you |we wish you |have |to )?(?:an? )?(?:very )?happy new year(?:'s(?: eve)?)?(?: 20\d\d)?|frohes neues(?: jahr)?|(?:einen )?guten rutsch|(?P<glass>cheers|prost|prosit)(?: neujahr| (?:to|auf) .{2,20})?)(?: (?:to you|dir|für dich)(?: (?:too|as well|auch))?)?(?:,? (?:my friend|sir|jai|jay|mate|buddy))*[.!]*$")
    });
    let (eve, day) = ((now.month(), now.day()) == (12, 31), now.month() == 1 && now.day() <= 10);
    if let Some(line) = Some(said).filter(|_| eve).and_then(crate::fireworks::asked) {
        return Some(line);
    }
    let c = WISH.captures(said.trim())?;
    if c.name("glass").is_some() {
        return (eve && now.hour() >= 17 || day && now.day() == 1).then(|| "Cheers, Sir.".into());
    }
    if day {
        return Some(format!("Happy New Year, Sir. May {} be a good one.", now.year()));
    }
    eve.then(|| {
        let left = (24 * 60 - now.hour() * 60 - now.minute()).max(1);
        format!("The same to you, Sir. {} to go.", crate::pim::capitalise(&crate::reminders::spoken_duration(i64::from(left) * 60)))
    })
}

/// "Introduce yourself", "tell my friends what you can do": himself, in a few sentences, to whoever is there.
pub fn introduction(said: &str, now: chrono::DateTime<chrono::Local>) -> Option<String> {
    static ASKED: LazyLock<Regex> = LazyLock::new(|| {
        const WHO: &str = r"(?:(?:my |our |the |meine[nr]? |den )?(?:friends?|guests?|family|parents|mum|mom|dad|brother|sister|girlfriend|boyfriend|others|guys|freunden?|gästen?|familie)|every(?:one|body)|them|him|her|us|allen)";
        re(&format!(
            r"(?i)^(?:(?:please|now|come on|jai|jay)[, ]+)*(?:(?:introduce|present) yourself(?: to {WHO})?|stell dich(?: {WHO})?(?: (?:mal|bitte|doch|kurz))* vor|(?:tell|show) {WHO} (?:who you are|what you can do|about yourself|what you(?:['’]re| are) (?:made of|capable of|able to do))|impress {WHO})(?:,? please)?[.!]*$"
        ))
    });
    if !ASKED.is_match(said.trim()) {
        return None;
    }
    use chrono::Timelike;
    let hello = match now.hour() {
        5..=11 => "Good morning",
        12..=17 => "Good afternoon",
        _ => "Good evening",
    };
    let tonight = if crate::fireworks::last_day(now.date_naive()) { " And tonight I can count down to midnight." } else { "" };
    Some(format!(
        "{hello}. I am J.A.I., Sir's assistant. All of me runs on the computer in this house: there I listen, think and speak. I play the music, look after the PC and the television, know the calendar and the weather, and play chess rather well.{tonight}"
    ))
}

/// "Say good night", "say dinner is ready", "say hello to Max": those very words. (What he is to find the
/// words for, "say something nice", is none of it, nor "say it in French".)
pub fn said_aloud(said: &str) -> Option<String> {
    static SAY: LazyLock<Regex> = LazyLock::new(|| re(r#"(?i)^(?:(?:please|now|just|then|can you|could you|jai|jay)[, ]+)*say[,:]? ["'“„]?(?P<line>.+?)["'”“]?(?:,? please)?[.!?]*$"#));
    static OTHER: LazyLock<Regex> =
        LazyLock::new(|| re(r"(?i)^(?:some(?:thing)?|any(?:thing)?|nothing|no more|it|that|this|these|those|what|why|how|when|where|who|whether|if|a|an|one|your|my name|more|less|again)\b|\b(?:again|louder|quieter|slower|faster|voice|accent)$"));
    static TO: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?P<what>hello|hi|hey|good \p{L}+|goodbye|bye|thank you|thanks|sorry|congratulations|merry christmas|happy [\p{L} ]+?) to (?P<who>.+)$"));
    static ALL: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:every(?:one|body)|all(?: of (?:them|you|us))?|them|us|you all|(?:all )?(?:my|the|our) (?:friends|guys|others|class|chat|team|viewers))$"));
    static GREETS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:hello|hi|good (?:morning|afternoon|evening|night|day)|goodbye|bye|thank you|thanks|welcome(?: back| home)?|yes|no|sorry|merry christmas|happy (?:birthday|new year))$"));
    if said.len() > 300 {
        return None;
    }
    // ("Greet Max.")
    static GREET: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:(?:please|now|jai|jay)[, ]+)*(?:greet|begrüß(?:e)?|grüß(?:e)?) (?P<who>\p{L}+(?: (?:and|und) \p{L}+)?)(?:,? please)?[.!]*$"));
    let greeted = GREET.captures(said.trim()).filter(|c| !matches!(c["who"].to_lowercase().as_str(), "him" | "her" | "them" | "me" | "guests" | "visitors" | "ihn" | "sie" | "mich" | "gäste")).map(|c| format!("say hello to {}", &c["who"]));
    let first_up = |s: &str| s.chars().take(1).flat_map(char::to_uppercase).chain(s.chars().skip(1)).collect::<String>();
    if let Some(line) = for_the_room(said.trim()) {
        return Some(format!("{}.", first_up(&line)));
    }
    let line = SAY.captures(greeted.as_deref().unwrap_or(said.trim()))?["line"].to_string();
    if OTHER.is_match(&line) || line.rsplit_once(" in ").is_some_and(|(_, tongue)| crate::translate::language(tongue).is_some()) {
        return None;
    }
    let joins = |word: &str| matches!(word, "and" | "und");
    // ("Say hello to my friend Max", "… to my brother Tom": by their name.)
    static KIN: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?P<what>.+ to )my (?:best )?(?:friend|brother|sister|buddy|cousin|guest|teacher|neighbour|neighbor|girlfriend|boyfriend|uncle|aunt) (?P<who>\p{L}+(?: and \p{L}+)?)$"));
    let line = KIN.replace(&line, "${what}${who}").into_owned();
    let line = match TO.captures(&line) {
        Some(c) if ALL.is_match(&c["who"]) => format!("{}, everyone", &c["what"]),
        // ("Hello to my mum": he does not call her that.)
        Some(c) if c["who"].split(' ').filter(|word| !joins(word)).count() > 3 || matches!(c["who"].split(' ').next(), Some("my" | "the" | "your" | "our" | "him" | "her" | "his")) => c["what"].to_string(),
        Some(c) => format!("{}, {}", &c["what"], c["who"].split(' ').map(|word| if joins(word) { word.to_string() } else { first_up(word) }).collect::<Vec<_>>().join(" ")),
        None if GREETS.is_match(&line) => format!("{line}, Sir"),
        None => line,
    };
    Some(format!("{}.", first_up(&line)))
}

/// "Wish everyone a happy new year", "tell everyone that dinner is ready", "repeat after me: cheers", "wünsch allen ein
/// frohes neues Jahr": the line he says aloud, to whoever is in the room.
fn for_the_room(said: &str) -> Option<String> {
    static ROOM: LazyLock<Regex> = LazyLock::new(|| {
        const WHO: &str = r"(?:(?:every(?:one|body)|all of (?:us|you|them)|you all|them all)(?: here| in the room)?|(?:(?:my|our|the) )?(?:friends|guests|family|kids|children|others|guys|boys|girls))";
        const WEM: &str = r"(?:allen(?: hier)?|den (?:kindern|anderen|gästen|jungs|mädels)|(?:meinen|unseren) (?:freunden|gästen|kindern)|(?:meiner|unserer) familie)";
        re(&format!(
            concat!(
                r"(?i)^(?:(?:please|now|just|then|jai|jay|bitte|(?:can|could|will|would) you|kannst du|könntest du)[, ]+)*(?:",
                r"wish (?:{who}|us(?: all)?) (?:an? )?(?P<wish>(?:very )?(?:happy|merry|good|great|nice|wonderful|all the best) ?.*?)",
                r"|(?:tell {who},?(?: that)?|let {who} know,?(?: that)?|announce(?: to {who},?)? that) (?P<tell>.+?)|repeat after me[,:.]? (?P<echo>.+?)",
                r"|wünsche? (?:{wem}|uns(?: allen)?) (?:ein(?:en|e)? )?(?P<wunsch>.+?)|sage? (?:{wem}|laut),? (?:dass (?P<dass>.+?)|(?:ein(?:en|e)? )?(?P<sag>(?:frohe|fröhliche|gute|schöne|herzlich|alles gute|hallo|willkommen|prost|tschüss|auf wiedersehen).*?))",
                r")(?:,? (?:please|bitte))?[.!?]*$"
            ),
            who = WHO,
            wem = WEM
        ))
    });
    // (What Sir says of himself is not true of him, what they are to do is a request, and Discord is another room.)
    static OWN: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:(?:not )?to|about|what|which|how|why|who|when|where|if|whether|(?:(?:a|an|some) )?(?:\w+ )?(?:jokes?|story|stories|riddles?|facts?|poem))\b|\b(?:i|i['’]?(?:m|ll|ve|d)|me|my)\b"));
    static ELSEWHERE: LazyLock<Regex> = LazyLock::new(|| {
        const THERE: &str = r"(?:in|on|over|via|by) (?:the |my |our )?(?:discord|whatsapp|call|voice|(?:group |voice )?chat|server|channel|group";
        re(&format!(r"(?i)^{THERE}|phone|text|message|e?-?mail)\b|\b{THERE})$"))
    });
    // (A line says something: "the truth" alone is asked of him.)
    static SAYS: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"(?i)['’](?:s|re|ll)\b|\b(?:is|are|was|were|will|has|have|can|cant|should|must|starts?|begins?|comes?|ends?|goes|needs?|leaves?|arrived?|arrives|won|lost|works?|opens?|closes?|love|miss)\b|\b(?:to go|left)$",
            r"|^(?:happy|merry|good|hello|hi|welcome|cheers|thanks|thank you|bye|goodbye|congratulations)\b"
        ))
    });
    let c = ROOM.captures(said)?;
    let of = |name: &str| c.name(name).map(|m| m.as_str()).filter(|line| !ELSEWHERE.is_match(line));
    if let Some(wish) = of("wish").filter(|wish| !wish.rsplit_once(" in ").is_some_and(|(_, tongue)| crate::translate::language(tongue).is_some())) {
        return Some(format!("{wish}, everyone"));
    }
    if let Some(wish) = of("wunsch").filter(|wish| !matches!(wish.to_lowercase().as_str(), "was" | "etwas" | "glück")) {
        return Some(format!("{wish}, zusammen"));
    }
    // ("Repeat after me in French: bonjour" is a translation.)
    let foreign = |line: &&str| line.strip_prefix("in ").and_then(|rest| rest.split([':', ',', ' ']).next()).is_some_and(|tongue| crate::translate::language(tongue).is_some());
    // ("Tell everyone that …" introduces a sentence, whatever its verb.)
    let that = c.name("tell").is_some_and(|line| said[..line.start()].trim_end().to_lowercase().ends_with(" that"));
    of("tell").filter(|line| !OWN.is_match(line) && (SAYS.is_match(line) || that && line.split_whitespace().count() > 2)).or(of("echo").filter(|line| !foreign(line))).or(of("sag")).map(str::to_string).or_else(|| of("dass").map(crate::whatsapp_client::main_clause))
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

/// Whether these words answer the riddle he has just asked, or his "truth or dare?".
pub fn would_answer(text: &str) -> bool {
    let said = crate::intents::normalize_phrase(text);
    asked().is_some() && guess(&said).is_some() || crate::party_games::would_answer(&said)
}

/// Whether his riddle, or his "truth or dare?", waits for its answer.
pub fn waits() -> bool {
    asked().is_some() || crate::party_games::waits()
}

pub fn run(args: &Value) -> Result<String, String> {
    let kind = args["kind"].as_str().unwrap_or("joke");
    if let Some(told) = ["joke", "fact", "riddle"].into_iter().chain(crate::party_games::KINDS).find(|told| *told == kind) {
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
        "count" => {
            let (from, to) = (args["from"].as_i64().unwrap_or(1), args["to"].as_i64().unwrap_or(10));
            let step = (to - from).signum();
            let all = |n: i64| (0..n).map(|i| (from + i * step).to_string()).collect::<Vec<_>>().join(", ");
            // (Nobody listens to a hundred of them.)
            if (to - from).abs() < 30 { format!("{}.", all((to - from).abs() + 1)) } else { format!("{}, and so on to {to}, Sir.", all(5)) }
        }
        kind if crate::party_games::KINDS.contains(&kind) => crate::party_games::play(args, next),
        _ => JOKES[next("joke", JOKES.len())].to_string(),
    };
    Ok(crate::kit::say(&line, &line))
}

/// The next one of its kind: they go round in an order that jumps about, begun anywhere, and
/// how far he is stays in his store.
pub(crate) fn next(kind: &str, of: usize) -> usize {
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

    #[test]
    fn he_wishes_a_happy_new_year_back() {
        use chrono::TimeZone;
        let at = |m, d, h| chrono::Local.with_ymd_and_hms(if m == 1 { 2027 } else { 2026 }, m, d, h, 30, 0).unwrap();
        for said in ["Happy new year", "Happy New Year, Jay!", "And a happy new year to you too.", "Frohes neues Jahr", "Guten Rutsch, Jay.", "I wish you a very happy new year"] {
            assert_eq!(new_year(said, at(12, 31, 20)).as_deref(), Some("The same to you, Sir. 3 hours and 30 minutes to go."), "{said}");
            assert_eq!(new_year(said, at(1, 1, 0)).as_deref(), Some("Happy New Year, Sir. May 2027 be a good one."), "{said}");
            assert_eq!(new_year(said, at(12, 3, 20)), None, "{said}");
        }
        assert!(new_year("Cheers, Jay", at(1, 1, 0)).is_some() && new_year("Cheers", at(12, 3, 20)).is_none());
        for said in ["Introduce yourself", "Introduce yourself to my friends, please.", "Tell my guests what you can do", "Impress my friends!", "Stell dich mal vor"] {
            assert!(introduction(said, at(12, 31, 20)).is_some_and(|line| line.starts_with("Good evening. I am J.A.I.") && line.contains("to midnight")), "{said}");
        }
        assert!(["Tell me what you can do", "Tell my friends that dinner is ready", "Show my friends the pictures"].iter().all(|said| introduction(said, at(1, 1, 0)).is_none()));
        for said in ["Will you count down tonight?", "When does the countdown start?", "Jay, are you going to count down with us tonight?", "Zählst du heute Abend runter?"] {
            assert!(new_year(said, at(12, 31, 20)).is_some() && new_year(said, at(12, 3, 20)).is_none(), "{said}");
        }
        for other in ["Will you count down to midnight?", "Say happy new year to everybody", "Play Happy New Year by ABBA", "Write happy new year on the TV", "What are your new year's resolutions?", "Happy birthday"] {
            assert_eq!(new_year(other, at(12, 31, 20)), None, "{other}");
        }
    }
    use std::collections::HashSet;

    fn order(said: &str) -> Option<Value> {
        command(&crate::intents::normalize_phrase(said))
    }

    #[test]
    fn he_says_that_he_understood() {
        for said in ["Did you understand me?", "Do you understand me?", "Hast du mich verstanden?"] {
            assert!(small(said).is_some_and(|line| line.ends_with("Sir.")), "{said}");
        }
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
            ("What's the funniest joke you know?", "joke"),
            ("Do you have a joke for me?", "joke"),
            ("I'd like to hear a good joke", "joke"),
            ("Say something funny", "joke"),
            ("Hast du ein Rätsel für uns?", "riddle"),
            ("Stell mir ein Rätsel", "riddle"),
        ] {
            assert_eq!(order(said), Some(json!({ "kind": kind })), "{said}");
        }
        for other in ["Tell me a joke about cats", "What is a joke", "Tell me a fact about Berlin", "That was a joke", "Tell me something about Rome"] {
            assert_eq!(order(other), None, "{other}");
        }
        for (said, from, to) in [("Count us down", 10, 1), ("Zähl runter", 10, 1), ("Count down from 10 to 0", 10, 0), ("Count to ten", 1, 10), ("Can you count down from five?", 5, 1), ("count from three to seven", 3, 7), ("Zähl bis drei", 1, 3)] {
            assert_eq!(order(said), Some(json!({ "kind": "count", "from": from, "to": to })), "{said}");
        }
        assert_eq!((order("Count the words in this"), order("Count down the days until Christmas")), (None, None));
        assert!(run(&json!({ "kind": "count", "from": 3, "to": 1 })).unwrap().contains("3, 2, 1."));
        assert!(run(&json!({ "kind": "count", "from": 1, "to": 100 })).unwrap().contains("1, 2, 3, 4, 5, and so on to 100, Sir."));
        for of in [JOKES.len(), FACTS.len(), RIDDLES.len()] {
            assert_eq!((0..of).map(|told| place(told, of)).collect::<HashSet<_>>().len(), of, "every one once");
        }
        for line in JOKES.iter().chain(FACTS).chain(RIDDLES.iter().map(|(riddle, ..)| riddle)) {
            assert!(line.len() <= 130 && line.ends_with(['.', '?']), "{line}");
        }
    }

    #[test]
    fn what_he_shall_say_is_said_word_for_word() {
        for (said, line) in [
            ("Say good night.", "Good night, Sir."),
            ("say hello", "Hello, Sir."),
            ("say hello to my friend Max", "Hello, Max."),
            ("Greet Max", "Hello, Max."),
            ("say good night to my brother tom", "Good night, Tom."),
            ("Please say \"dinner is ready\"", "Dinner is ready."),
            ("say I'm late, hurry up!", "I'm late, hurry up."),
            ("Say hello to Max", "Hello, Max."),
            ("Say hello to Max and Tim", "Hello, Max and Tim."),
            ("say hi to my friends", "Hi, everyone."),
            ("Say hello to my mum", "Hello."),
            ("say cheese", "Cheese."),
            ("Wish everyone a happy new year!", "Happy new year, everyone."),
            ("Please wish my guests a very happy new year", "Very happy new year, everyone."),
            ("Wünsch allen ein frohes neues Jahr", "Frohes neues Jahr, zusammen."),
            ("Tell everyone that dinner is ready", "Dinner is ready."),
            ("Let everyone know the pizza is here", "The pizza is here."),
            ("Repeat after me: happy new year", "Happy new year."),
            ("Repeat after me. One, two, three.", "One, two, three."),
            ("Can you wish everyone a happy new year?", "Happy new year, everyone."),
            ("Wish everyone all the best for the new year", "All the best for the new year, everyone."),
            ("Could you tell everyone that dinner is ready?", "Dinner is ready."),
            ("Tell everyone, dinner is ready.", "Dinner is ready."),
            ("Tell the kids it's time to eat", "It's time to eat."),
            ("Tell everyone one minute to go!", "One minute to go."),
            ("Tell everyone the game starts again", "The game starts again."),
            ("Tell everyone that the taxi waits outside", "The taxi waits outside."),
            ("Tell everyone that grandma is on the phone", "Grandma is on the phone."),
            ("Announce to everyone that the food is here", "The food is here."),
            ("Sag allen, dass das Essen fertig ist", "Das Essen ist fertig."),
            ("Sag allen ein frohes neues Jahr", "Frohes neues Jahr."),
            ("Sag allen gute Nacht", "Gute Nacht."),
        ] {
            assert_eq!(said_aloud(said).as_deref(), Some(line), "{said}");
        }
        for other in ["Tell us which team won", "Tell everyone that funny story about the cat", "Tell us a funny joke that is clean", "Tell the kids not to run, it's slippery", "Tell everyone on Discord that dinner is ready", "Tell everyone in the group chat that the party starts at eight",
            "Let the guys know on Discord that we're starting", "Wish my friends a happy birthday in the group chat", "Repeat after me in French: bonjour", "Wünsch uns was", "say something", "say something funny", "say that again", "say it louder", "say good evening in French", "say my name", "what did you say", "say when", "they say he is good", "Tell everyone I'm busy", "Tell everyone about my day", "Tell us a joke", "Wish me luck", "Tell my friends to come over", "Tell us the answer", "Tell everyone the truth", "Tell us the rules", "Sag uns gute Witze", "Tell everyone in Discord that dinner is ready", "Wish everyone a happy new year in French"] {
            assert_eq!(said_aloud(other), None, "{other}");
        }
    }

    #[test]
    fn small_talk_is_answered_at_once_and_an_order_is_none() {
        let said = |text: &str| small(text).unwrap_or_default();
        // (How he is and how it went; each was a guess of the model's, one of them muted the music.)
        for (remark, part) in [
            ("I'm so tired", "early night"), ("Ich bin echt müde", "early night"), ("I have a headache", "Shall I turn on night light?"), ("I don't feel so good", "Rest first"),
            ("I'm stressed about my test", "One thing at a time"), ("I'm nervous about tomorrow", "One thing at a time"), ("I'm sad", "here if you want to talk"), ("I got a good grade today", "Congratulations"), ("I passed my driving test", "Congratulations"),
            ("I failed my test", "next one"), ("We lost the game", "next one"), ("okay that's perfect", "Very good"), ("That's much better", "Very good"), ("Stop interrupting me", "Go on"), ("Let me finish", "Go on"),
        ] {
            assert!(said(remark).contains(part), "{remark}: {}", said(remark));
        }
        assert!(said("Ich hab Hunger").contains("recipes") && said("I'm thirsty").contains("water"));
        assert_eq!(crate::intents::offered_action(&said("I'm so hungry")).map(|(tool, _)| tool), Some("open_website"));
        for order in ["I'm so tired of this song", "I won't be home tonight", "I lost my phone", "I failed to open Discord", "That's perfect for tomorrow, set an alarm"] {
            assert_eq!(small(order), None, "{order}");
        }
        // (Late at night the greeting is another: "Burning the midnight oil, Sir?")
        let greeting = || crate::briefing::greeting(chrono::Timelike::hour(&chrono::Local::now()));
        for hello in ["hello there", "Hello.", "Hi Jai!", "Good evening", "Guten Abend, Jai"] {
            assert_eq!(said(hello), greeting(), "{hello}");
        }
        assert!(said("Hello, how are you?").starts_with(greeting()) && said("How's it going?").contains("Sir"));
        for (text, line) in [
            ("Thank you, that's all.", "Very good, Sir."), ("Thanks, that will be all for now", "Very good, Sir."), ("Danke, das war's", "Very good, Sir."), ("My bad", "No harm done, Sir."),
            ("See you tomorrow!", "Until tomorrow, Sir."), ("Tschüss", "Until later, Sir."), ("Merry Christmas to you too", "Merry Christmas, Sir."), ("Merry Christmas, Jai!", "Merry Christmas, Sir."), ("See you", "Until later, Sir."),
            ("Frohes neues Jahr", "A happy new year to you, Sir."), ("What's your name?", "I'm J.A.I., Sir, your assistant on this PC."), ("You're stupid", "My apologies, Sir."), ("Schönen Abend noch", "Thank you, Sir. You too."), ("Have a nice day!", "Thank you, Sir. You too."), ("I'm fine", "I'm glad to hear it, Sir."),
        ] {
            assert_eq!(said(text), line, "{text}");
        }
        assert!(["Thank you, Sir.", "Most kind, Sir.", "I do my best, Sir."].contains(&said("Well done").as_str()));
        assert!(said("How old are you?").contains(crate::fleet::VERSION) && said("Are you an AI?").contains("software"));
        // (His yes carries the offer out.)
        let offers: std::collections::BTreeSet<String> = ["I'm so bored", "entertain me", "Give me something to do", "mir ist langweilig", "I am bored"].iter().cycle().take(20).map(|asked| said(asked)).collect();
        let deaf: Vec<&String> = offers.iter().filter(|offer| crate::intents::offered_action(offer).is_none()).collect();
        assert!(offers.len() == 5 && deaf.is_empty(), "a yes does nothing after {deaf:?}");
        for other in ["Sorry?", "hello world in Rust", "how are you built", "What's up with Discord?", "that's all of them", "nothing else matters", "test my microphone", "good", "I'm fine with that", "bye bye baby lyrics"] {
            assert!(small(other).is_none(), "{other}: {}", said(other));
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
