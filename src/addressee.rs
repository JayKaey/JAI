//! Who a sentence without his name was meant for: J.A.I., or somebody else in the room.
//!
//! No single sign decides. The studies on it (Shriberg and Stolcke's "Learning when to listen",
//! Amazon's and Apple's work on device-directed speech) agree that a sum of weak signs beats any
//! one of them, and that the words alone mix up a question to a friend with a question to the
//! machine. So every sign here is worth a little evidence for or against him, in the units of a
//! logistic score (0: even odds; +2 and −2: about nine in ten):
//!
//! - what the words are: an order he knows, a question about the world or Sir's day, against a
//!   friend's name, "bro", talk about him ("JAI said"), about others, about "us", a reaction,
//!   something only a person can do ("are you hungry?", "pass me the charger"), talk to oneself;
//! - what was said before: an answer to his own question, the same subject as his last words, or
//!   the same subject as the friend's;
//! - how things stand: how long ago he spoke, whether somebody else is talking, his window, a game;
//! - how it was said: as loud, as fast and in the language Sir speaks to him, or as he speaks to
//!   others (`Manner`, learnt from Sir's own sentences).

use crate::pattern::Regex;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

/// How things stand when a sentence arrives.
#[derive(Debug, Clone, Copy, Default)]
pub struct Scene<'a> {
    /// An order or a question his fast path reads.
    pub order: bool,
    /// None he reads, but it may be one (`ears::order_or_guess`): worth less.
    pub guess: bool,
    /// Without the wake word he is meant to answer (free-hand mode), not only when surely meant.
    pub hands_free: bool,
    /// He was called a moment ago (his name alone, a clap): the next sentence is the order.
    pub called: bool,
    /// Seconds since he finished speaking, if he did lately, and his words.
    pub since_him: Option<f32>,
    pub his_last: &'a str,
    /// Seconds since somebody else spoke (or Sir to somebody else), if lately, and the words.
    pub since_others: Option<f32>,
    pub others_last: &'a str,
    /// He was speaking when it was said, and nobody else is around to be spoken to.
    pub over_him: bool,
    /// One of his windows is in front.
    pub focused: bool,
    /// A game or a voice chat is in front.
    pub gaming: bool,
    /// How it was said (`Manner::says`), and how sure the recogniser was of the words.
    pub manner: f32,
    pub logprob: f32,
}

/// The evidence and the signs it came from, strongest first.
#[derive(Debug, Clone, Default)]
pub struct Verdict {
    pub score: f32,
    pub why: Vec<(&'static str, f32)>,
}

impl Verdict {
    pub fn for_him(&self) -> bool {
        self.score > 0.0
    }

    /// "+1.8: a question about the world +1.4, his words were the last +1.3, …".
    pub fn told(&self) -> String {
        let signs: Vec<String> = self.why.iter().take(4).map(|(what, w)| format!("{what} {w:+.1}")).collect();
        format!("{:+.1}: {}", self.score, signs.join(", "))
    }

    fn add(&mut self, what: &'static str, weight: f32) {
        if weight != 0.0 {
            self.score += weight;
            self.why.push((what, weight));
        }
    }
}

/// Openers that say nothing about who is meant.
const OPEN: &str = r"^(?:(?:ok|okay|hey|hi|so|also|and|und|well|alright|now|then|dann|ja|yes|yeah|no|nein|oh|ah|um|uh|äh|ähm|please|bitte|sag mal|jetzt|just|actually|wait|warte|warte mal|moment|moment mal|hmm|hm|mh|komm|quick question|kurze frage|do you know|any idea|can you tell me|weißt du|kannst du mir sagen) )*";
const ASKED: &str = r"(?:(?:can|could|would|will) you (?:please |maybe |just |quickly )?|(?:kannst|könntest|würdest) du (?:mir |mal |bitte |mir mal |mal eben |kurz )*)?";
/// What he looks after: a sentence that names one of these is seldom meant for a friend.
const DOMAIN: &str = r"\b(?:music|songs?|playlists?|tracks?|volume|louder|quieter|lauter|leiser|lautstärke|musik|lied|lieder|timers?|alarms?|wecker|weck|stoppuhr|stopwatch|reminders?|remind|erinner\w*|calendar|kalender|termine?|appointments?|events?|weather|wetter|temperature|temperatur|rain|raining|regen|regnet|forecast|vorhersage|e?mails?|inbox|posteingang|notifications?|benachrichtigung\w*|windows?|fenster|tabs?|browser|desktop|screen|bildschirm|monitors?|brightness|helligkeit|taskbar|taskleiste|wallpaper|hintergrund(?:bild)?|theme|dark mode|fullscreen|vollbild|lights?|licht|lampe|spotify|sonora|discord|youtube|chrome|firefox|netflix|steam|terminal|files?|dateie?n?|ordner|folders?|downloads?|computer|rechner|laptop|mixer|microphone|mikro|mikrofon|screenshot|translate|übersetz\w*|shopping list|einkaufsliste|notes?|notizen?|notiere|to ?do|news|schedule|stundenplan|settings|einstellungen|wifi|wlan|bluetooth|battery|akku|protocols?|protokoll)\b";
const WORLD: &str = r"(?:whats|what is|what are|what was|what does|whats the|who is|whos|who was|who invented|who wrote|how many|how much|how far|how tall|how old is|how big|how long (?:is|does|until|till)|how do (?:i|you (?:say|spell|make|write))|when is|when does|when was|when did|where is|which|is it going to|is there|are there|will it|does it|was ist|was sind|was war|was heißt|was bedeutet|wer ist|wer war|wer hat|wie viele?|wie weit|wie hoch|wie groß|wie alt ist|wie lange?|wie heißt|wie schreibt man|wie sagt man|wie spät|wie wird|wann ist|wann war|wann kommt|wann beginnt|wo ist|wo liegt|gibt es|wird es)\b";

struct Sign {
    what: &'static str,
    weight: f32,
    says: Regex,
}

fn sign(what: &'static str, weight: f32, pattern: &str) -> Sign {
    Sign { what, weight, says: Regex::new(pattern).expect("a sign's pattern") }
}

/// The signs in the words, read on `plain` (lower case, single spaces, no punctuation).
static SIGNS: LazyLock<Vec<Sign>> = LazyLock::new(|| {
    vec![
        // For him.
        sign("asks to be shown or told", 1.5, &format!(r"{OPEN}{ASKED}(?:(?:tell|show|remind|wake|find|play|read|explain|teach) (?:me|us)|(?:zeig|sag|erzähl|erinner|erinnere|weck|spiel|such|erklär|lies|stell) (?:mir|mich|uns))\b")),
        sign("opens as an order", 1.3, &format!(r"{OPEN}{ASKED}(?:open|close|play|pause|stop|resume|skip|show|hide|remove|set|turn|start|launch|search|find|look up|read|create|add|delete|remind|schedule|send|mute|unmute|maximi[sz]e|minimi[sz]e|switch|translate|explain|summari[sz]e|write|copy|save|run|restart|lock|increase|decrease|raise|lower|enable|disable|zoom|display|list|repeat|cancel|calculate|convert|book|check|make|put|change|record|take a|go (?:to|back)|move|spin|rotate|plot|draw|sketch|bring up|clean|tidy|shut|update|install|uninstall|build|code|fix|scroll|connect|disconnect|shuffle|queue|rename|sort|arrange|count|measure|empty|dim|type|click|select|enlarge|shrink|expand|collapse|describe|compare|öffne|schließe?|spiel|spiele|zeige?|starte?|stopp?e?|suche?|finde|erkläre?|setze?|stelle?|schalte?|trage?|erinnere?|lies|schreibe?|schicke?|wechs(?:le|el)|pausiere|entferne|verstecke?|lösche?|mache?|übersetze?|speichere?|rechne|notiere?|füge?|ändere?|wiederhole?|bewege?|drehe?|zeichne?|räume?|installiere?|aktualisiere?|baue?|programmiere?|repariere?|scrolle?|verbinde?|trenne?|sortiere?|benenne?|beschreibe?|zähle?|drücke?|tippe?|klicke?|wähle?|vergrößere?|verkleinere?|lade|vergleiche?)\b")),
        sign("a question about the world", 1.4, &format!("{OPEN}{WORLD}")),
        sign("asks for Sir's own day or things", 1.2, r"\b(?:do i (?:have|need)|have i got|did i get|when do i|am i free|whats on my|my next|hab(?:e)? ich (?:morgen|heute|noch|am|nächste|eine?n?|neue)|muss ich (?:morgen|heute)|wann (?:hab|habe|muss) ich|was (?:hab|habe|steht) (?:ich )?(?:morgen|heute)|mein\w* nächste\w*)\b"),
        sign("a word to him himself", 1.5, r"\b(?:what (?:can|else can) you do|was kannst du|who (?:are you|made you|built you)|wer bist du|are you (?:there|awake|listening|online|alive|real|an? (?:ai|robot|machine))|bist du (?:da|wach|bereit|online|echt|eine? (?:ki|roboter|maschine))|how are you|how do you feel|wie geht(?:s| es) dir|good (?:morning|evening|night|afternoon)|gute[nr]? (?:morgen|abend|nacht|tag)|your (?:voice|brain|core|mind|settings|name|memory)|deine? (?:stimme|gehirn|kern|einstellungen|name|gedächtnis)\w*)\b"),
        sign("wants something done for him", 1.2, r"\b(?:help|entertain|surprise|motivate|quiz|test|ask|cheer|distract|inform|update|notify|warn|connect) (?:me|us)\b|\b(?:hilf|empfiehl|empfehl|nenn|rechne) mir\b|\b(?:unterhalte?|überrasche?|motiviere?|frage?|informiere?) mich\b"),
        sign("a polite request", 0.7, r"^(?:\w+ )?(?:can|could|would|will) you\b|^(?:\w+ )?(?:kannst|könntest|würdest) du\b|\bplease\b|\bbitte\b"),
        sign("a wish", 0.4, r"^(?:i (?:need|want)|id like|ich (?:brauche|will|möchte|hätte gern))\b"),
        // For somebody else.
        sign("calls somebody bro", -2.6, r"^(?:(?:ey|yo|hey|na|ja|oh|also|no|nah|yeah|ok|okay|was|what|wtf) )*(?:bro|bruder|brudi|dude|mate|mann|alter|digga|diggah|digger|junge|leute|guys|mum|mom|mama|papa|dad|schatz|babe|baby|buddy)\b|\b(?:bro|bruder|dude|alter|digga|diggah|junge|mate|leute|guys|mama|papa|mom|mum|dad|schatz)$"),
        sign("talks about an assistant", -2.2, r"\b(?:the|der|die|das|den|dem|my|mein|meine|this|dieser|diese|that|an|eine?) (?:ai|ki|bot|assistant|assistent|voice assistant|sprachassistent)\b|\b(?:ask|tell|frag|sag) (?:him|it|ihn|ihm|es)\b|\b(?:he|it) (?:cant|can|doesnt|didnt|never|always) (?:hear|understand|listen|answer)\w*|\ber (?:hört|versteht|antwortet|kann) "),
        sign("talks about others", -1.6, r"\b(?:he|she|they|hes|shes|theyre|er|sie|die alle|der typ|the guy|my (?:mom|mum|dad|brother|sister|teacher|boss)|mein (?:bruder|vater|lehrer|chef)|meine (?:mutter|schwester|lehrerin|mama)) (?:just |really |actually |even |gerade |einfach |auch |immer |echt )?(?:said|says|told|was|were|is|are|had|has|have|went|did|didnt|does|doesnt|got|can|cant|will|wont|wants|thinks|looks|posted|left|hat|hatte|haben|war|waren|ist|sind|meinte|meint|sagt|sagte|wollte|will|kommt|kann|geht|macht|muss|schreibt|denkt)\b"),
        sign("somebody else is in it", -0.7, r"\b(?:him|her|them|ihn|ihm|ihr|denen)\b"),
        sign("tells what happened", -1.5, r"\b(?:i|we|ich|wir) (?:just |also |already |nur |auch |halt |dann |gestern )?(?:was|were|went|said|told|thought|had|got|saw|did|didnt|made|forgot|lost|failed|slept|ate|war|waren|hatte|hatten|dachte|meinte|sagte|ging|hab|habe|haben|bin) \w+|\b(?:yesterday|last (?:night|week|year|weekend)|gestern|vorhin|letzte[ns]? (?:woche|nacht|jahr|wochenende))\b|\b(?:und dann|and then|and i was like|hab ich (?:ihm|ihr|ihnen|denen|gesagt|gedacht))\b"),
        sign("says we", -1.2, r"\b(?:we|us|our|lets|wir|uns|unsere?\w?|lass uns|lass mal|lasst uns)\b"),
        sign("only a person can", -1.9, r"\b(?:are|r|were) (?:you|u) (?:\w+ )?(?:hungry|tired|coming|home|ready|done|free|okay|ok|mad|serious|kidding|still|going|sick|in|at|dumb|crazy)\b|\b(?:do|did|have|are|were|will|would|dont|didnt) (?:you|u|ya) (?:\w+ )?(?:want|wanna|come|eat|sleep|go|see|saw|seen|watch|bring|meet|finish|do|like|remember|study|drink|pay|forget|done|even|guys|got|get|know (?:him|her|what i mean|that guy))\b|\bwhat (?:do|are|did) (?:you|u|ya) (?:want|doing|eating|up to|do|get|got|say)\b|\bhow (?:was|were|did) (?:you|your|it)\b|\bwhere (?:are|were) (?:you|u)\b|\bsee you\b|\b(?:willst|magst|kommst|gehst|isst|schläfst|machst|bleibst|fährst|holst|bringst|zockst|siehst|findest|glaubst|meinst|wohnst|warst|hattest|trinkst|lernst|nimmst|brauchst|musst|darfst|checkst|kennst) (?:du|ihr)\b|\bbist du (?:schon|noch|gerade|gleich|müde|krank|sauer|sicher|dumm|fertig|zu ?hause|hungrig|dabei|morgen|heute|eigentlich|verrückt|irre|am|in|bei|mit)\b|\bhast du (?:\w+ ){0,3}(?:schon|noch|hunger|bock|lust|zeit|gesehen|gemacht|gehört|gelernt|gegessen|geschlafen|geld|dabei|kurz)\b|\b(?:was machst|was geht|wo bist|wann kommst|wo bleibst)\b"),
        sign("asks for a thing by hand", -2.2, r"\b(?:pass|hand|hold|grab|bring|throw|lend|fetch|get) (?:me |us |that |this |the |my )(?:\w+ )?|\bgive me (?:the|that|a|your|my|back)\b|\b(?:gib|reich|hol|bring|halt|wirf|leih) (?:mir |mal |mir mal |das |den |die |dir )|\b(?:nimm|halt) (?:mal|das|den|die)\b|\b(?:geben|reichen|holen|leihen|mitbringen|halten)$"),
        sign("asks to be agreed with", -1.3, r"^.+ .+ .+ (?:right|you know|you know what i mean|isnt it|innit|dont you think|huh|oder|ne|gell|ja|weißt du|weißt du was ich meine|verstehst du|oder so|oder nicht|findest du nicht)$"),
        sign("shows something", -1.4, r"^(?:ey |hey |yo |oh |ok |okay )*(?:look at (?:this|that|him|her|you)|look(?: here)?$|check this|guck|guck mal|schau|schau mal|watch (?:this|out)|listen to (?:this|me)|hör mal|pass auf|stell dir vor|imagine)\b"),
        sign("talks to himself", -1.6, r"\bwhere (?:did|have) i (?:put|leave|left)\b|\bwhere(?:s| is| are) my (?:keys?|charger|phone|shoes|glasses|pen|headphones)\b|\bwo (?:hab|habe) ich\b|\bwo (?:ist|sind) mein\w* (?:schlüssel|handy|ladekabel|schuhe|brille|stift|kopfhörer)\b|\blet me (?:think|see)\b|\b(?:mal sehen|mal überlegen|mal gucken|mal schauen)\b|\bwhat was i\b|\bi (?:hate|love) (?:this|my|that)\b|\bich hasse\b|\boh (?:man|no|god|shit|nein|gott)\b|\bomg\b|\b(?:verdammt|scheiße|scheisse|shit|fuck\w*|damn|ugh|argh|mist)\b|\bcome on\b|\bkomm schon\b|\bwhy (?:is|does|wont|doesnt) (?:this|it|that)\b|\bwarum (?:geht|funktioniert|ist) (?:das|der|die|es)\b|\bi (?:should|gotta|have to|need to) (?:really |probably )?(?:go|sleep|eat|study|finish|start|do|clean)\b|\bich (?:muss|sollte) (?:jetzt |noch |mal |echt |langsam )*(?:los|schlafen|lernen|essen|weg|aufräumen|gehen|duschen)\b"),
        sign("thinks aloud", -0.9, r"^(?:also |ok |okay |so |hm+ |und |and )*(?:wenn ich (?:jetzt|das|hier|nun|dann|mal)|was wenn ich|if i (?:now|just|then|put|press|click|move)|what if i)\b"),
        sign("wonders aloud", -0.9, r"^(?:hm+|mhm|mm+) (?:where|what|who|how|when|which|wo|was|wer|wie|wann|welche\w?)\b|\b(?:wo|was|wie|wer|wann|warum) (?:\w+ ){1,3}(?:nur|blo(?:ß|ss))\b"),
        sign("on the phone or leaving", -1.9, r"\bcan you hear me\b|\bbist du noch dran\b|\b(?:hörst|hört) (?:du|ihr) mich\b|\b(?:im|ich bin|bin) (?:\w+ )?(?:almost there|on my way|outside|gleich da|unterwegs|unten|vor der tür|zu ?hause)\b|\b(?:see you|bis (?:gleich|später|morgen|dann|nachher)|tschüss|tschau|ciao|bye|call you back|talk to you later|ruf dich|ruf (?:mich )?(?:mal )?(?:später|zurück)|love you|hab dich lieb)\b"),
        sign("a callout in a game", -1.9, r"\b(?:behind (?:you|us|me)|on (?:me|you)|push(?:ing)? (?:him|them|b|a|mid|left|right|now)|rush\w*|flank\w*|reload\w*|respawn\w*|loot\w*|enem(?:y|ies)|one ?shot|gg|ggs|afk|lobby|hinter dir|heal me|revive|rez|cover me|gegner|low hp|im low|hes low|ult|clutch|camper|rotate|ranked|nachladen|drauf da|wiederbeleb\w*|heil mich|deck mich)\b"),
        sign("read out or broadcast", -1.4, r"\b(?:breaking news|according to|laut einer|chapter|kapitel|aufgabe \d+|exercise \d+|page \d+|seite \d+|defined as|bezeichnet man|is known as|im jahre|in the year|ladies and gentlemen|meine damen und herren|welcome back to|willkommen zurück|und (?:jetzt|nun) zum|coming up|after the break|werbung|subscribe)\b"),
        sign("an opinion between people", -0.9, r"\b(?:honestly|ehrlich gesagt|ngl|lowkey|literally|basically|im prinzip|irgendwie|voll|mega|safe|fr|ich schwör|i swear|i mean|i think|i guess|ich glaub|ich glaube|ich find|ich finde|ich denk|ich denke|keine ahnung|no idea|dunno|idk)\b"),
    ]
});

static REACTION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:(?:yeah|yea|yep|yup|nah|nope|mhm|hm+|aha|oh|ah|ok|okay|lol|lmao|ha(?:ha)+h?|no way|right|true|same|nice|cool|wow|damn|crazy|insane|really|exactly|sure|fr|for real|bet|facts|ja|jo|joa|jaja|nee|ne|nein|echt|krass|stimmt|genau|klar|safe|achso|ach so|ach|wirklich|geil|hä|what|huh|oder|eben|digga|alter|bro|dude|boah|man|mann|wild|heftig|oh mann|no shit|i know|ich weiß|voll|gut|good|das|is|ist)\s?)+$").expect("reactions")
});
static YES_NO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:yes|yeah|yep|yup|sure|no|nope|nah|not now|please do|go ahead|do it|dont|exactly|correct|of course|maybe|later|both|neither|ja|jo|jap|jep|klar|gerne?|nein|nee|ne|mach|mach das|lass|lass es|passt|genau|bitte|okay|ok|beides|keins|später|vielleicht|auf jeden fall)\b").expect("answers")
});
static GOES_ON: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:ok |okay |hm+ |oh |ah |ach )*(?:and|und|what about|how about|was ist mit|wie (?:ist|sieht|wäre) es mit|again|nochmal|noch ?mal|noch|once more|more|mehr|less|weniger|louder|quieter|lauter|leiser|faster|slower|schneller|langsamer|bigger|smaller|größer|kleiner|the (?:first|second|third|last|other|next)|(?:der|die|das|den) (?:erste|zweite|dritte|letzte|andere|nächste)\w*|why|warum|wieso|how so|how come|no i (?:meant|mean)|(?:nein|nee|ne) ich mein\w*|i meant|ich meinte|not that|nicht das|actually|never ?mind|egal|forget it|vergiss es|thats (?:wrong|not|right|correct|too)|das (?:ist|war|stimmt) (?:falsch|nicht|richtig|zu)|say that|repeat|sag das|wie bitte|was hast du gesagt|what did you say|go on|weiter|mach weiter|continue|(?:in|for|on|für|am|im|um|at|bis) \w+|instead|stattdessen|make it|mach (?:es|das|ihn|sie)|and how|and when|und wie|und wann|wann genau|wie genau|when exactly|which one|welche[rs]?)\b").expect("follow-ups")
});
static THANKS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(?:thanks|thank you|thx|danke|dankeschön|perfect|perfekt|great|super|good job|gut gemacht|well done|awesome)\b").expect("thanks"));
static DOMAIN_WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(DOMAIN).expect("his things"));
static HIS_NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(?:jai|jais|jay|jays)\b").expect("his name"));
/// "Max, kommst du mit?", "…, Max?": a name set off by a comma.
static CALLED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:(?:[Hh]ey|[Ee]y|[Yy]o|[Nn]a|[Hh]i|[Hh]allo|[Oo]kay|[Oo]k|[Ss]ag mal)[, ]+)?([A-ZÄÖÜ][a-zäöüß]{2,11}),? |[a-zäöüß0-9], ([A-ZÄÖÜ][a-zäöüß]{2,11})[.!?]*$").expect("a name called"));
/// Capitalised words that open a sentence and are nobody's name.
static NO_NAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?i:and|but|or|so|well|okay|yeah|yes|yep|nope|sure|right|now|then|also|actually|honestly|anyway|sorry|thanks|please|wait|stop|listen|look|alright|hello|hey|maybe|today|tomorrow|tonight|no|oh|ah|wow|damn|bro|dude|sir|jai|jay|und|aber|oder|also|ja|nein|nee|doch|gut|okay|danke|bitte|warte|moment|heute|morgen|gestern|jetzt|dann|stopp|komm|leute|alter|digga|junge|mama|papa|achso|naja|genau|klar|super|perfekt|vielleicht|eigentlich|spotify|discord|chrome|firefox|steam|youtube|monday|tuesday|wednesday|thursday|friday|saturday|sunday|montag|dienstag|mittwoch|donnerstag|freitag|samstag|sonntag)$").expect("no names")
});

/// Lower case, words alone, single spaces, apostrophes dropped ("what's" → "whats").
fn plain(text: &str) -> String {
    let kept: String = text.to_lowercase().chars().filter(|c| !matches!(c, '\'' | '’')).map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    kept.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A word's stem, near enough to see that two sentences are about the same thing: its first
/// five letters. None for the small words every sentence has.
fn stem(word: &str) -> Option<String> {
    const SMALL: &[&str] = &[
        "that", "this", "with", "have", "what", "when", "where", "your", "you're", "from", "will", "would", "could", "should", "there", "their", "about", "just", "like", "want", "know", "then", "than", "them", "they", "were",
        "been", "some", "please", "okay", "yeah", "shall", "does", "dont", "here", "very", "more", "also", "dass", "eine", "einen", "einer", "nicht", "auch", "noch", "schon", "haben", "habe", "hast", "sind", "wird", "kann",
        "kannst", "dich", "dein", "mein", "meine", "oder", "aber", "dann", "wenn", "wann", "mach", "sich", "jetzt", "heute", "morgen", "bitte", "soll", "today", "tomorrow", "done", "sir",
    ];
    (word.chars().count() >= 4 && !SMALL.contains(&word)).then(|| word.chars().take(5).collect())
}

/// How many of the words are about what `other` was about.
fn shared(plain_text: &str, other: &str) -> usize {
    let theirs: Vec<String> = plain(other).split(' ').filter_map(stem).collect();
    plain_text.split(' ').filter_map(stem).filter(|s| theirs.contains(s)).count()
}

/// The same sentence again, give or take a word: three words or more.
fn repeats(plain_text: &str, other: &str) -> bool {
    let (a, b) = (plain_text.split(' ').collect::<Vec<_>>(), plain(other));
    let b: Vec<&str> = b.split(' ').collect();
    a.len() >= 3 && a.len().abs_diff(b.len()) <= 2 && a.iter().filter(|w| b.contains(w)).count() * 5 >= a.len().max(b.len()) * 4
}

fn asks(text: &str) -> bool {
    static OPENS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:\w+ )?(?:what|who|when|where|why|which|how|do|does|did|are|is|can|could|would|will|shall|should|want|was|wer|wann|wo|warum|welche\w?|wie|hast|bist|kannst|willst|soll|möchtest|kommst|gehst|machst)\b").expect("a question's opening"));
    text.trim_end().ends_with('?') || OPENS.is_match(&plain(text))
}

/// The evidence that `text`, said without his name, was meant for him.
pub fn judge(text: &str, scene: &Scene) -> Verdict {
    let said = plain(text);
    let words = said.split(' ').filter(|w| !w.is_empty()).count();
    let mut v = Verdict::default();
    if words == 0 {
        v.add("no words", -5.0);
        return v;
    }
    v.add("his name was not said", if scene.hands_free { -0.9 } else { -1.5 });
    if scene.called {
        v.add("he was just called", 4.0);
    }

    // The words.
    let reaction = REACTION.is_match(&said);
    let thanks = THANKS.is_match(&said) && words <= 6;
    if scene.order {
        // (His parser answers a thank-you too, whoever it was for.)
        v.add("an order he knows", if reaction || thanks { 0.8 } else { 3.0 });
    } else if scene.guess && !reaction && !thanks {
        v.add("perhaps an order", 1.2);
    }
    let things = DOMAIN_WORD.find_iter(&said).count();
    for s in SIGNS.iter() {
        // ("Give me the weather", "bring the browser to the front": his things, not a person's.)
        let by_hand = s.what == "asks for a thing by hand" && (things > 0 || scene.order);
        if !by_hand && s.says.is_match(&said) {
            // An order he knows keeps most of its weight however it is dressed.
            v.add(s.what, if scene.order && s.weight < 0.0 && !matches!(s.what, "talks to himself" | "wonders aloud") { s.weight * 0.6 } else { s.weight });
        }
    }
    if things > 0 {
        // (Named in passing, "the music was great", they are only a subject.)
        let asked = scene.order || scene.guess || asks(text) || v.why.iter().any(|(_, weight)| *weight > 0.5);
        v.add("names what he looks after", if !asked { 0.5 } else if things > 1 { 1.3 } else { 1.0 });
    }
    if HIS_NAME.is_match(&said) {
        v.add("names him without calling him", -2.4);
    }
    if let Some(name) = CALLED.captures(text.trim()).and_then(|c| c.get(1).or(c.get(2)).map(|m| m.as_str().to_string())) {
        let first = text.trim().starts_with(&name) || text.trim().contains(&format!(" {name}, "));
        // (German writes every noun with a capital: at the end of a sentence it says less.)
        if !NO_NAME.is_match(&name) && (!first || text.contains(&format!("{name},"))) && !DOMAIN_WORD.is_match(&name.to_lowercase()) {
            v.add("calls somebody by name", if first { -2.6 } else { -1.6 });
        }
    }
    let question = text.trim_end().ends_with('?');
    if question {
        v.add("a question", 0.4);
    }

    // What was said before.
    let open = scene.since_him.map_or(0.0, |s| (1.0 - (s - 8.0).max(0.0) / 17.0).clamp(0.0, 1.0));
    let talk = scene.since_others.map_or(0.0, |s| (1.0 - (s - 15.0).max(0.0) / 45.0).clamp(0.0, 1.0));
    // (Whoever spoke last is the likelier one to be answered.)
    let friend_last = match (scene.since_others, scene.since_him) {
        (Some(others), Some(him)) => others < him,
        (others, _) => others.is_some(),
    };
    if open > 0.0 {
        v.add("his words were the last", (if friend_last { 0.5 } else { 1.4 }) * open);
        let waits = asks(scene.his_last) && scene.his_last.trim_end().ends_with('?');
        if waits && YES_NO.is_match(&said) {
            v.add("answers his question", if friend_last { 2.2 } else { 3.4 } * open);
        } else if waits && words <= 7 {
            v.add("a short answer while he waits for one", 1.8 * open);
        } else if reaction {
            v.add("a reaction", if friend_last { -2.2 } else { -1.0 });
        }
        // ("Im Juli" goes on, "I'm off" does not.)
        if !waits && GOES_ON.is_match(&said) && !matches!(text.trim_start().chars().nth(1), Some('\'' | '’')) {
            v.add("goes on from his words", if friend_last { 0.9 } else { 1.7 } * open);
        }
        if thanks {
            v.add("thanks him", if friend_last { 0.3 } else { 1.8 } * open);
        }
        let same = shared(&said, scene.his_last);
        if same > 0 {
            v.add("his subject", (0.9 * same as f32).min(1.8) * open);
        }
    } else if reaction {
        v.add("a reaction", -2.2);
    }
    // (What he let pass and Sir says once more, word for word, was for him the first time.)
    if scene.since_others.is_some_and(|s| s < 20.0) && repeats(&said, scene.others_last) {
        v.add("said once more", 1.8);
    } else if talk > 0.0 {
        v.add("somebody else is talking", -0.9 * talk * if friend_last { 1.0 } else { 0.4 });
        let same = shared(&said, scene.others_last);
        if same > 0 {
            v.add("the others' subject", (-0.9 * same as f32).max(-1.8) * talk);
        }
        if friend_last && scene.since_others.is_some_and(|s| s < 5.0) && asks(scene.others_last) && !question && !scene.order {
            v.add("answers somebody else", -1.4);
        }
    }

    // How things stand, and how it was said.
    if !scene.order && !scene.guess && words <= 2 && open == 0.0 && !reaction {
        v.add("a fragment", -1.3);
    }
    let addresses = said.split(' ').any(|w| matches!(w, "you" | "your" | "du" | "dir" | "dich" | "dein" | "deine"));
    if addresses && talk == 0.0 {
        v.add("nobody else is there to be meant", 0.9);
    } else if addresses && friend_last && scene.since_others.is_some_and(|s| s < 6.0) {
        v.add("says you to whoever just spoke", -1.3);
    }
    if !scene.order && !question && words > 13 && !addresses && !v.why.iter().any(|(what, _)| *what == "a polite request") {
        v.add("a long statement", -1.0);
    }
    if scene.over_him {
        v.add("said over him", 0.8);
    }
    if scene.focused {
        v.add("his window is in front", 0.7);
    }
    if scene.gaming {
        v.add("a game or a voice chat", -1.4);
    }
    if scene.logprob < -0.7 {
        v.add("hardly understood", -0.8);
    }
    v.add("how it was said", scene.manner);
    v.why.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
    v
}

// --------------------------------------------------------------------- how it was said ----

/// What Sir's own sentences sound like when they are for him and when they are not: how loud (dB),
/// how fast (words a second) and whether in English. People speak up and slow down for a machine,
/// and many speak one language to it and another to their friends, each in his own measure, so
/// nothing is assumed: running averages, and as long as they do not differ the evidence is nothing.
#[derive(Debug, Clone, Copy, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Manner {
    to_him: [Usual; 2],
    to_others: [Usual; 2],
    /// Sentences in another language and in English: to him, and to others.
    tongue: [[f32; 2]; 2],
}

/// A running average and its spread (the newest sixty count most, so a new microphone is learnt).
#[derive(Debug, Clone, Copy, Default, PartialEq, serde::Serialize, serde::Deserialize)]
struct Usual {
    n: u32,
    mean: f32,
    var: f32,
}

impl Usual {
    fn learn(&mut self, x: f32) {
        self.n += 1;
        let share = 1.0 / self.n.min(60) as f32;
        let off = x - self.mean;
        self.mean += share * off;
        self.var = (1.0 - share) * (self.var + share * off * off);
    }

    fn log_likelihood(&self, x: f32, least: f32) -> f32 {
        let var = self.var.max(least * least);
        -0.5 * (var.ln() + (x - self.mean).powi(2) / var)
    }
}

impl Manner {
    /// What was learnt in earlier sessions.
    pub fn kept() -> Self {
        crate::kit::get("manner", "sir").and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default()
    }

    pub fn keep(&self) {
        if let Err(e) = crate::kit::put("manner", "sir", &serde_json::json!(self)) {
            tracing::debug!("[ADDRESSEE] {e}");
        }
    }

    /// How many sentences of each kind he wants to have heard before they count.
    const ENOUGH: u32 = 12;
    /// No voice is steadier than this: dB, words a second.
    const LEAST: [f32; 2] = [2.0, 0.5];

    /// A sentence of Sir's that surely was (`to_him`) or surely was not for him; `english`: None
    /// where its language is not certain.
    pub fn learn(&mut self, to_him: bool, sound: [f32; 2], english: Option<bool>) {
        let kind = if to_him { &mut self.to_him } else { &mut self.to_others };
        for (usual, x) in kind.iter_mut().zip(sound) {
            usual.learn(x);
        }
        if let Some(english) = english {
            let count = &mut self.tongue[usize::from(!to_him)];
            count[usize::from(english)] += 1.0;
            // (The newest count most here too.)
            if count[0] + count[1] > 200.0 {
                count.iter_mut().for_each(|n| *n /= 2.0);
            }
        }
    }

    /// The evidence in how a sentence was said: its sound (at most ±1.2) and its language (which
    /// speaks more against him than for him: an order comes in either).
    pub fn says(&self, sound: [f32; 2], english: Option<bool>) -> f32 {
        if self.to_him[0].n < Self::ENOUGH || self.to_others[0].n < Self::ENOUGH {
            return 0.0;
        }
        let sound = (0..2).map(|i| self.to_him[i].log_likelihood(sound[i], Self::LEAST[i]) - self.to_others[i].log_likelihood(sound[i], Self::LEAST[i])).sum::<f32>().clamp(-1.2, 1.2);
        let known = self.tongue.iter().all(|count| count[0] + count[1] >= Self::ENOUGH as f32);
        let tongue = english.filter(|_| known).map_or(0.0, |english| {
            let share = |count: &[f32; 2]| (count[usize::from(english)] + 1.0) / (count[0] + count[1] + 2.0);
            (share(&self.tongue[0]) / share(&self.tongue[1])).ln().clamp(-1.6, 0.8)
        });
        sound + tongue
    }
}

/// How loud a clip's speech is: dB, its loudest third.
pub fn loudness(pcm: &[f32]) -> f32 {
    let mut level: Vec<f32> = pcm.chunks(320).map(|f| f.iter().map(|s| s * s).sum::<f32>() / f.len() as f32).collect();
    level.sort_by(|a, b| b.total_cmp(a));
    level.truncate((level.len() / 3).max(1));
    let power = level.iter().sum::<f32>() / level.len().max(1) as f32;
    10.0 * power.max(1e-10).log10()
}

/// How fast it was said: words a second of speech.
pub fn pace(text: &str, speech_ms: u32) -> f32 {
    text.split_whitespace().count() as f32 / (speech_ms as f32 / 1000.0).max(0.3)
}

// ---------------------------------------------------------------------- the room's talk ----

/// What was said around him lately: the situation the next sentence is judged in.
#[derive(Debug, Default)]
pub struct Room {
    called: Option<Instant>,
    him: Option<(Instant, String)>,
    others: Option<(Instant, String)>,
    /// How Sir speaks to him and to others (None until it was looked up).
    pub manner: Option<Manner>,
}

impl Room {
    /// How long a call ("JAI.") waits for its order.
    const CALLED: Duration = Duration::from_secs(12);

    /// His name alone, or a clap: what comes next is for him.
    pub fn call(&mut self) {
        self.called = Some(Instant::now());
    }

    /// A sentence was taken for his: the call is answered.
    pub fn answered(&mut self) {
        self.called = None;
    }

    pub fn he_said(&mut self, words: &str) {
        self.him = Some((Instant::now(), words.to_string()));
    }

    /// The sound of his words has ended now.
    pub fn he_stopped(&mut self) {
        if let Some((at, _)) = &mut self.him {
            *at = Instant::now();
        }
    }

    /// Words that were not for him, whoever said them.
    pub fn others_said(&mut self, words: &str) {
        self.others = Some((Instant::now(), words.to_string()));
    }

    /// How things stood when a sentence began.
    pub fn scene(&self, began: Instant) -> Scene<'_> {
        let since = |at: &Option<(Instant, String)>| at.as_ref().map(|(at, _)| began.saturating_duration_since(*at).as_secs_f32());
        Scene {
            called: self.called.is_some_and(|at| began.saturating_duration_since(at) < Self::CALLED),
            since_him: since(&self.him),
            his_last: self.him.as_ref().map_or("", |(_, words)| words),
            since_others: since(&self.others),
            others_last: self.others.as_ref().map_or("", |(_, words)| words),
            ..Default::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The test's sentences, as another hand wrote them without seeing the signs above
    /// (`tests/fixtures/addressee.json`): orders, questions, answers and small talk to him, and
    /// the same room's talk between friends, on the phone, over a game and to oneself.
    fn sentences() -> Vec<serde_json::Value> {
        serde_json::from_str(include_str!("../tests/fixtures/addressee.json")).expect("the sentences")
    }

    fn judged(x: &serde_json::Value) -> Verdict {
        let s = |k: &str| x[k].as_str().unwrap_or_default();
        let on = |k: &str| x[k].as_bool().unwrap_or_default();
        let (order, guess) = crate::ears::order_or_guess(s("text"), false);
        let scene = Scene {
            order,
            guess,
            hands_free: true,
            since_him: on("open").then_some(4.0),
            his_last: s("before"),
            since_others: on("company").then_some(3.0),
            others_last: s("friend_said"),
            ..Default::default()
        };
        judge(s("text"), &scene)
    }

    #[test]
    fn he_knows_who_is_meant() {
        let all = sentences();
        let (mut missed, mut butted_in) = (Vec::new(), Vec::new());
        for x in &all {
            let v = judged(x);
            println!("{} {:?}", x["text"], v.why);
            match (x["for_jai"].as_bool().unwrap_or_default(), v.for_him()) {
                (true, false) => missed.push(format!("{} ({})", x["text"], v.told())),
                (false, true) => butted_in.push(format!("{} ({})", x["text"], v.told())),
                _ => {}
            }
        }
        let his = all.iter().filter(|x| x["for_jai"] == true).count();
        let theirs = all.len() - his;
        println!("right {} of {}; missed:\n{}\nanswered, and not for him:\n{}", all.len() - missed.len() - butted_in.len(), all.len(), missed.join("\n"), butted_in.join("\n"));
        assert!(butted_in.len() * 10 <= theirs, "he answered what was not for him {} times in {theirs}", butted_in.len());
        assert!(missed.len() * 100 <= his * 15, "he missed {} of {his}", missed.len());
    }

    #[test]
    fn the_same_words_are_his_or_not_by_what_went_before() {
        let free = Scene { hands_free: true, ..Default::default() };
        let asked = Scene { since_him: Some(2.0), his_last: "Shall I pause the music, Sir?", ..free };
        let chat = Scene { since_others: Some(1.5), others_last: "Kommst du morgen mit ins Kino?", ..free };
        assert!(judge("Yeah, go ahead.", &asked).for_him() && !judge("Yeah, go ahead.", &chat).for_him());
        assert!(judge("Ja, mach das.", &asked).for_him() && !judge("Ja klar, wann denn?", &chat).for_him());
        // The friend spoke last: what he had asked before that is no longer what is answered.
        let both = Scene { since_others: Some(1.0), others_last: "Alter, hast du das gesehen?", since_him: Some(9.0), his_last: "It is four degrees outside.", ..free };
        assert!(!judge("Ja, voll krass.", &both).for_him());
        // A question to a friend by name, and one that can only be his.
        assert!(!judge("Max, kommst du mit?", &free).for_him());
        assert!(judge("How far is the moon from the earth?", &free).for_him());
        assert!(!judge("JAI said it would rain tomorrow", &free).for_him(), "about him, not to him");
        assert!(!judge("", &free).for_him());
    }

    #[test]
    fn the_room_remembers_who_spoke_and_a_sentence_said_again_was_his() {
        let mut room = Room::default();
        let judged = |room: &Room, text: &str| judge(text, &Scene { hands_free: true, ..room.scene(Instant::now()) }).for_him();
        assert!(!judged(&room, "The blue one over there"));
        room.call();
        assert!(judged(&room, "The blue one over there"), "he was called: the order follows");
        room.answered();
        assert!(!judged(&room, "The blue one over there"));
        // His question is open until somebody else speaks.
        room.he_said("Shall I read it to you, Sir?");
        room.he_stopped();
        assert!(judged(&room, "Not now."));
        // Let pass once, said again: meant for him.
        let missed = "The second file from the top";
        let mut later = Room::default();
        assert!(!judged(&later, missed));
        later.others_said(missed);
        assert!(judged(&later, "The second file from the top!"));
        later.others_said("Was machst du heute Abend?");
        assert!(!judged(&later, missed));
    }

    #[test]
    fn how_sir_speaks_to_him_is_learnt_and_says_nothing_until_it_differs() {
        let mut m = Manner::default();
        for k in 0..30 {
            let wobble = (k % 5) as f32 - 2.0;
            m.learn(true, [-20.0 + wobble, 2.6 + 0.1 * wobble], None);
            assert!(k > 5 || m.says([-20.0, 2.6], None) == 0.0, "too few heard");
            m.learn(false, [-32.0 + wobble, 4.2 + 0.1 * wobble], None);
        }
        assert!(m.says([-20.0, 2.6], None) > 1.0 && m.says([-32.0, 4.3], None) < -1.0, "louder and slower: for him");
        assert_eq!(m.says([-20.0, 2.6], Some(true)), m.says([-20.0, 2.6], None), "no language was certain yet");
        // English to him, German to his friends (and now and then the other way round).
        let mut same = Manner::default();
        for k in 0..500 {
            same.learn(k % 2 == 0, [-20.0 + (k % 7) as f32, 3.0], Some(k % 2 == 0 || k % 6 == 1));
        }
        let says = |english| same.says([-18.0, 3.0], english);
        assert!(says(None).abs() < 0.4, "a headset hears both alike: {}", says(None));
        assert!(says(Some(false)) - says(None) < -1.5 && (0.5..0.81).contains(&(says(Some(true)) - says(None))), "{} {}", says(Some(false)), says(Some(true)));
        // What an earlier version learnt is still read.
        let before = serde_json::json!({ "to_him": m.to_him, "to_others": m.to_others });
        assert_eq!(serde_json::from_value::<Manner>(before).expect("an older manner").to_him, m.to_him);
        assert!((loudness(&vec![0.1; 16_000]) + 20.0).abs() < 0.1 && (pace("one two three", 1000) - 3.0).abs() < 0.01);
    }
}
