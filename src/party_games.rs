//! Games for an evening with friends: truth or dare, never have I ever, would you rather, who is most likely to …, and
//! "pick one of us". Every line is one of these, in English and in German (the small language model's own were dull or not
//! for everybody), none twice before all were told. Whose turn it is he picks from the names he knows: the guests' on
//! their page (`party_guests`), or those Sir names. Told by `light_talk`, so that "another one" goes on with them.

use crate::pattern::{re, Regex};
use serde_json::{json, Value};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

type Lines = &'static [(&'static str, &'static str)];

const TRUTHS: Lines = &[
    ("What is the most embarrassing song on your phone?", "Welches ist das peinlichste Lied auf deinem Handy?"),
    ("What did you last look up on the internet?", "Was hast du zuletzt im Internet gesucht?"),
    ("Which present did you pretend to like?", "Über welches Geschenk hast du dich nur zum Schein gefreut?"),
    ("What was your worst haircut?", "Was war deine schlimmste Frisur?"),
    ("When did you last cry, and why?", "Wann hast du zuletzt geweint, und warum?"),
    ("What are you secretly really good at?", "Was kannst du heimlich richtig gut?"),
    ("Which rule at home did you break and never got caught?", "Welche Regel zu Hause hast du gebrochen, ohne erwischt zu werden?"),
    ("What is the longest you have gone without a shower?", "Wie lange hast du schon einmal nicht geduscht?"),
    ("Which film do you love that everybody else finds terrible?", "Welchen Film liebst du, den alle anderen schrecklich finden?"),
    ("What was your last lie?", "Was war deine letzte Lüge?"),
    ("Who in this room would you call at three in the morning?", "Wen hier im Raum würdest du um drei Uhr nachts anrufen?"),
    ("What did you believe for far too long as a child?", "Was hast du als Kind viel zu lange geglaubt?"),
    ("Which chat would you never show anybody here?", "Welchen Chat würdest du hier niemandem zeigen?"),
    ("What is the silliest thing you are afraid of?", "Was ist das Albernste, wovor du Angst hast?"),
    ("What was your most embarrassing moment this year?", "Was war dein peinlichster Moment in diesem Jahr?"),
    ("Whose life in this room would you take for one day?", "Mit wem hier würdest du für einen Tag tauschen?"),
    ("What have you broken without telling anybody?", "Was hast du kaputt gemacht, ohne es jemandem zu sagen?"),
    ("Which food do you eat only when nobody is watching?", "Was isst du nur, wenn niemand zusieht?"),
    ("What do you regret not having done this year?", "Was bereust du, dieses Jahr nicht getan zu haben?"),
    ("Which nickname did you hate?", "Welchen Spitznamen hast du gehasst?"),
    ("What would you do first if you were invisible for a day?", "Was tätest du zuerst, wenn du einen Tag unsichtbar wärst?"),
    ("What do you talk to yourself about?", "Worüber redest du mit dir selbst?"),
];

const DARES: Lines = &[
    ("Sing the chorus of the song you heard last.", "Sing den Refrain des Liedes, das du zuletzt gehört hast."),
    ("Dance for thirty seconds without any music.", "Tanze dreißig Sekunden lang ohne Musik."),
    ("Talk like a robot until it is your turn again.", "Rede wie ein Roboter, bis du wieder dran bist."),
    ("Do ten squats and count them in a foreign language.", "Mach zehn Kniebeugen und zähle dabei in einer fremden Sprache."),
    ("Let the others choose your profile picture for one hour.", "Lass die anderen für eine Stunde dein Profilbild aussuchen."),
    ("Imitate somebody here until they are recognised.", "Mach jemanden von hier nach, bis man ihn erkennt."),
    ("Say the alphabet backwards, as far as you get.", "Sag das Alphabet rückwärts auf, so weit du kommst."),
    ("Pay everybody in this room a compliment.", "Mach jedem hier im Raum ein Kompliment."),
    ("Balance a book on your head once around the room.", "Balanciere ein Buch auf dem Kopf einmal durchs Zimmer."),
    ("Hold a one-minute speech about a spoon.", "Halte eine Minute lang eine Rede über einen Löffel."),
    ("Whisper everything you say for the next two rounds.", "Flüstere in den nächsten zwei Runden alles, was du sagst."),
    ("Put on as many pieces of clothing as you can in one minute.", "Zieh in einer Minute so viele Kleidungsstücke an, wie du kannst."),
    ("Play the news reader: what happened here today?", "Spiel den Nachrichtensprecher: Was ist heute hier passiert?"),
    ("Draw somebody here with your eyes closed.", "Zeichne jemanden von hier mit geschlossenen Augen."),
    ("Stand on one leg until the next one has finished.", "Steh auf einem Bein, bis der Nächste fertig ist."),
    ("Tell a joke. If nobody laughs, tell another one.", "Erzähl einen Witz. Lacht niemand, erzähl noch einen."),
    ("Act out a film without a word until somebody guesses it.", "Spiel einen Film ohne Worte vor, bis ihn jemand errät."),
    ("Let the person on your left write one sentence to a friend of yours. You read it before it goes.", "Lass die Person links von dir einen Satz an einen Freund von dir schreiben. Du liest ihn, bevor er rausgeht."),
    ("Walk through the room as if you were on the Moon.", "Geh durch den Raum, als wärst du auf dem Mond."),
    ("Give everybody here a new name for the rest of the evening.", "Gib allen hier einen neuen Namen für den Rest des Abends."),
    ("Say a tongue twister three times without a mistake.", "Sag einen Zungenbrecher dreimal ohne Fehler auf."),
    ("Swap seats and one piece of clothing with somebody.", "Tausche mit jemandem den Platz und ein Kleidungsstück."),
];

/// (each goes on behind "Never have I ever")
const NEVERS: Lines = &[
    ("sent a message to the wrong person.", "eine Nachricht an die falsche Person geschickt."),
    ("fallen asleep in class or at work.", "im Unterricht oder bei der Arbeit geschlafen."),
    ("pretended to be ill to stay at home.", "so getan, als wäre ich krank, um zu Hause zu bleiben."),
    ("walked into a glass door.", "eine Glastür übersehen."),
    ("eaten something that had fallen on the floor.", "etwas gegessen, das auf dem Boden lag."),
    ("been locked out of my own home.", "vor der eigenen verschlossenen Tür gestanden."),
    ("laughed at a joke I did not understand.", "über einen Witz gelacht, den ich nicht verstanden habe."),
    ("waved back at somebody who meant somebody else.", "jemandem zurückgewinkt, der gar nicht mich meinte."),
    ("blamed somebody else for something I did.", "einem anderen die Schuld für etwas gegeben, das ich war."),
    ("watched a whole series in one weekend.", "eine ganze Serie an einem Wochenende gesehen."),
    ("missed a train or a plane.", "einen Zug oder ein Flugzeug verpasst."),
    ("forgotten the birthday of a good friend.", "den Geburtstag eines guten Freundes vergessen."),
    ("sung in front of strangers.", "vor Fremden gesungen."),
    ("dropped my phone into water.", "mein Handy ins Wasser fallen lassen."),
    ("re-gifted a present.", "ein Geschenk weiterverschenkt."),
    ("said I was on my way while still in bed.", "gesagt, ich sei unterwegs, und lag noch im Bett."),
    ("got lost in my own town.", "mich in der eigenen Stadt verlaufen."),
    ("clapped at the wrong moment.", "im falschen Moment geklatscht."),
    ("talked to an animal as if it understood me.", "mit einem Tier geredet, als würde es mich verstehen."),
    ("read somebody else's message over their shoulder.", "jemandem über die Schulter in eine Nachricht geschaut."),
];

/// (each goes on behind "Would you rather")
const RATHERS: Lines = &[
    ("fly or be invisible?", "fliegen können oder unsichtbar sein?"),
    ("never hear music again or never watch films again?", "nie wieder Musik hören oder nie wieder Filme sehen?"),
    ("live a hundred years in the past or a hundred years in the future?", "hundert Jahre in der Vergangenheit oder hundert Jahre in der Zukunft leben?"),
    ("always be ten minutes late or always be an hour early?", "immer zehn Minuten zu spät oder immer eine Stunde zu früh kommen?"),
    ("speak every language or play every instrument?", "jede Sprache sprechen oder jedes Instrument spielen?"),
    ("live without a phone for a month or without sweets for a year?", "einen Monat ohne Handy oder ein Jahr ohne Süßes leben?"),
    ("only whisper or only shout?", "nur noch flüstern oder nur noch schreien?"),
    ("know when a lie is told or never be caught lying?", "jede Lüge erkennen oder nie beim Lügen erwischt werden?"),
    ("have a dinosaur the size of a cat or a cat the size of a dinosaur?", "einen Dinosaurier so groß wie eine Katze oder eine Katze so groß wie ein Dinosaurier haben?"),
    ("explore the deep sea or space?", "die Tiefsee oder das Weltall erforschen?"),
    ("read minds or stop time?", "Gedanken lesen oder die Zeit anhalten?"),
    ("eat only pizza for a year or never pizza again?", "ein Jahr lang nur Pizza oder nie wieder Pizza essen?"),
    ("be the funniest or the cleverest one in every room?", "in jedem Raum der Lustigste oder der Klügste sein?"),
    ("give up warm showers or a warm bed?", "auf warmes Duschen oder auf ein warmes Bett verzichten?"),
    ("relive one day or change one day?", "einen Tag noch einmal erleben oder einen Tag ändern?"),
    ("fight one bear-sized duck or a hundred duck-sized bears?", "gegen eine bärengroße Ente oder hundert entengroße Bären kämpfen?"),
    ("have summer all year or snow all year?", "das ganze Jahr Sommer oder das ganze Jahr Schnee haben?"),
    ("be famous and poor or rich and unknown?", "berühmt und arm oder reich und unbekannt sein?"),
];

/// (each goes on behind "Who of you is most likely to")
const LIKELY: Lines = &[
    ("become famous?", "berühmt?"),
    ("sleep through New Year?", "Silvester verschlafen?"),
    ("survive on a desert island?", "auf einer einsamen Insel überleben?"),
    ("lose their phone tonight?", "heute noch das Handy verlieren?"),
    ("laugh at the wrong moment?", "im falschen Moment lachen?"),
    ("become a millionaire and lose it all again?", "Millionär werden und alles wieder verlieren?"),
    ("forget why they came into the room?", "vergessen, warum man ins Zimmer gekommen ist?"),
    ("adopt ten cats?", "zehn Katzen aufnehmen?"),
    ("talk their way out of anything?", "sich aus allem herausreden?"),
    ("be friends with a robot?", "mit einem Roboter befreundet sein?"),
    ("eat the last piece without asking?", "das letzte Stück essen, ohne zu fragen?"),
    ("cry at a film for children?", "bei einem Kinderfilm weinen?"),
    ("get lost with a map in their hand?", "sich mit der Karte in der Hand verlaufen?"),
    ("keep all their resolutions?", "alle guten Vorsätze einhalten?"),
    ("still be dancing at five in the morning?", "um fünf Uhr morgens noch tanzen?"),
    ("win a quiz without knowing anything?", "ein Quiz gewinnen, ohne etwas zu wissen?"),
];

pub const KINDS: [&str; 7] = ["turn", "truth", "dare", "never", "rather", "likely", "pick"];

/// How long the names of an evening are kept, and how long he waits for "truth" or "dare".
const EVENING: Duration = Duration::from_secs(14 * 3600);
const WAITS: Duration = Duration::from_secs(120);

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Round {
    /// Those Sir named himself, and since when.
    named: Vec<String>,
    #[serde(skip)]
    since: Option<Instant>,
    /// How often each was picked.
    picked: Vec<(String, u32)>,
    /// Asked "truth or dare?", and whom.
    #[serde(skip)]
    asked: Option<(Instant, Option<String>)>,
    german: bool,
}

static ROUND: LazyLock<Mutex<Round>> = LazyLock::new(Mutex::default);

fn round() -> std::sync::MutexGuard<'static, Round> {
    let mut round = ROUND.lock().unwrap_or_else(|e| e.into_inner());
    if round.since.is_some_and(|since| since.elapsed() > EVENING) {
        *round = Round::default();
    }
    round
}

/// For his next start (`goes_on`): who plays this evening, and how often each was picked.
pub fn stands() -> Option<Value> {
    let round = round();
    let since = round.since.filter(|_| !round.named.is_empty())?;
    Some(json!({ "round": *round, "since": crate::goes_on::clock::of(since) }))
}

pub fn take_up(was: Value) {
    if let Some((kept, since)) = serde_json::from_value::<Round>(was["round"].clone()).ok().zip(was["since"].as_i64()) {
        *round() = Round { since: Some(crate::goes_on::clock::at(since)), ..kept };
    }
}

// ------------------------------------------------------------------------------------ the orders ----

pub fn command(s: &str) -> Option<Value> {
    static GAMES: LazyLock<[(Regex, &'static str); 5]> = LazyLock::new(|| {
        const PLAY: &str = r"(?:(?:ok |okay |come on |so )?(?:(?:lets|let us|can we|could we|shall we|we want to|we wanna|do you want to|wanna|komm |los |wir wollen|wollen wir|können wir|lass uns|lasst uns) )?(?:play |start |do |ask us |ask me |give us |give me |spielen wir |spiel |spiele |starte |stell uns |frag uns )?(?:mal |jetzt )?(?:a |an |the |another |some |one more |eine |ein |einen |noch eine |noch ein )?(?:game of |round of |games of |rounds of |runde |partie )?)";
        const END: &str = r"(?: (?:game|games|question|questions|one|spielen|spiel|frage|fragen|with us|with me|mit uns|please|now))*";
        [
            (format!("^{PLAY}(?:truth or dare|wahrheit oder pflicht){END}$"), "turn"),
            (format!("^{PLAY}(?:never (?:have|did) i ever|(?:ich hab|ich habe) noch nie(?:mals)?){END}$"), "never"),
            (format!("^{PLAY}(?:(?:would you )?rather|würdest du (?:lieber|eher)){END}$"), "rather"),
            (format!("^{PLAY}(?:most likely to|whos most likely(?: to)?|who is most likely(?: to)?|who of us is most likely(?: to)?|wer würde (?:am ehesten|eher)){END}$"), "likely"),
            (r"^(?:give|ask|tell|gib|stell|stelle|sag) (?:us|me|him|her|uns|mir) (?:a |an |another |the next |eine |noch eine )?(?:(?P<truth>truth(?: question)?|wahrheits ?frage|wahrheit)|(?:dare|pflicht ?aufgabe|pflicht))$".to_string(), "dare"),
        ]
        .map(|(words, kind)| (re(&words), kind))
    });
    for (words, kind) in GAMES.iter() {
        if let Some(c) = words.captures(s) {
            let kind = if c.name("truth").is_some() { "truth" } else { kind };
            return Some(json!({ "kind": kind, "german": german(s) }));
        }
    }
    chosen(s).or_else(|| pick(s))
}

/// The answer to his "truth or dare?".
fn chosen(s: &str) -> Option<Value> {
    static ANSWER: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:i|ill|i will|id|we|er|sie|he|she|ich|dann|then|okay|ok|well|na gut|hm|also) )*(?:(?:take|takes|pick|picks|choose|chooses|want|wants|say|says|nehm|nehme|nimmt|will|wähle|wählt) )?(?:(?P<truth>truth|the truth|wahrheit|die wahrheit)|dare|the dare|a dare|pflicht|die pflicht)(?: please| bitte)?$"));
    round().asked.as_ref().filter(|(at, _)| at.elapsed() < WAITS)?;
    ANSWER.captures(s).map(|c| json!({ "kind": if c.name("truth").is_some() { "truth" } else { "dare" } }))
}

/// "Pick Max, Anna or Tom" as he said it: normalised words have no commas, and "Max Anna" would be one of two.
pub fn picked(said: &str) -> Option<Value> {
    let parts: Vec<String> = said.split(',').map(crate::intents::normalize_phrase).filter(|part| !part.is_empty()).collect();
    (parts.len() > 1).then(|| pick(&parts.join(", ")))?
}

/// "Pick one of us", "pick Max, Anna or Tom", "who has to sing?".
fn pick(s: &str) -> Option<Value> {
    static PICK: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:(?:can|could) you )?(?:pick|choose|select|draw|such|wähl|wähle|nimm|zieh|bestimm|bestimme) (?:mal |zufällig )?(?:one|someone|somebody|a (?:person|player|guest|winner|name|victim)|einen|eine|jemanden|jemand|einen (?:spieler|gast|namen|gewinner))(?: at random| randomly| zufällig)?(?: (?:of|from|among|von|aus) (?:us|them|you all|my (?:guests|friends)|the guests|uns|ihnen|allen|den gästen))?(?: aus)?(?:,? (?:from |between |out of |of |among |von |aus |zwischen )?(?P<names>.+(?:,| and | or | und | oder ).+))?$")
    });
    // (Who has to do what: his to say only where he knows who is there.)
    static WHO: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:who (?:of us )?(?:starts|begins|goes first|goes next|is first|is next|has to|must|gets to|should start|should begin|should go first|should sing|should dance|pays)|whos (?:first|next|turn is it)|whose turn is it|wer (?:von uns )?(?:fängt an|beginnt|ist (?:als nächstes |jetzt )?dran|muss|darf|zahlt))(?: [\wäöüß ]{2,40})?$")
    });
    if let Some(c) = PICK.captures(s) {
        let names: Vec<String> = c.name("names").map(|m| crate::pattern::re(r",| and | or | und | oder ").split(m.as_str()).map(|n| crate::pim::capitalise(n.trim())).filter(|n| !n.is_empty() && n.split(' ').count() < 4).collect()).unwrap_or_default();
        if names.is_empty() && players().is_empty() {
            return None;
        }
        return Some(json!({ "kind": "pick", "names": names, "german": german(s) }));
    }
    (WHO.is_match(s) && !players().is_empty()).then(|| json!({ "kind": "pick", "german": german(s) }))
}

fn german(s: &str) -> bool {
    s.split(' ').any(|w| matches!(w, "wahrheit" | "pflicht" | "ich" | "noch" | "nie" | "würdest" | "wer" | "wähle" | "wähl" | "such" | "nimm" | "zieh" | "einen" | "jemanden" | "uns" | "runde" | "bestimm" | "bestimme"))
}

/// Whether his "truth or dare?" waits for its answer.
pub fn waits() -> bool {
    round().asked.as_ref().is_some_and(|(at, _)| at.elapsed() < WAITS)
}

/// Whether these words answer it.
pub fn would_answer(s: &str) -> bool {
    chosen(s).is_some()
}

// ------------------------------------------------------------------------------------- the game ----

/// Who plays: those Sir named, else the guests on their page.
fn players() -> Vec<String> {
    let named = round().named.clone();
    if named.is_empty() { crate::party_guests::names() } else { named }
}

/// Whose turn it is: one of those who had the fewest, and nobody twice running.
fn whose(players: &[String]) -> Option<String> {
    let mut round = round();
    round.since.get_or_insert_with(Instant::now);
    let count = |round: &Round, name: &str| round.picked.iter().find(|(n, _)| n == name).map_or(0, |(_, n)| *n);
    let last = round.picked.last().map(|(name, _)| name.clone());
    let free: Vec<&String> = players.iter().filter(|name| players.len() == 1 || Some(*name) != last.as_ref()).collect();
    let fewest = free.iter().map(|name| count(&round, name)).min()?;
    let free: Vec<&String> = free.into_iter().filter(|name| count(&round, name) == fewest).collect();
    let name = free[crate::kit_quick::below(free.len() as u64).ok()? as usize].clone();
    // (The last one picked stands last.)
    round.picked.retain(|(n, _)| *n != name);
    round.picked.push((name.clone(), fewest + 1));
    Some(name)
}

/// One line of the game `args["kind"]`. `next`: which of so many of a kind comes now (`light_talk`).
pub fn play(args: &Value, next: impl Fn(&str, usize) -> usize) -> String {
    let kind = args["kind"].as_str().unwrap_or("turn");
    let named: Vec<String> = args["names"].as_array().into_iter().flatten().filter_map(|n| n.as_str().map(String::from)).collect();
    let german = {
        let mut round = round();
        if named.len() > 1 {
            (round.named, round.since) = (named, Some(Instant::now()));
        }
        // ("Another one" goes on in the game's language.)
        round.german = args["german"].as_bool().unwrap_or(round.german);
        round.german
    };
    let line = |of: Lines, key: &str| { let (english, german_) = of[next(key, of.len())]; if german { german_ } else { english } };
    match kind {
        "never" => format!("{} {}", if german { "Ich habe noch nie" } else { "Never have I ever" }, line(NEVERS, "never")),
        "rather" => format!("{} {}", if german { "Würdest du lieber" } else { "Would you rather" }, line(RATHERS, "rather")),
        "likely" => format!("{} {}", if german { "Wer von euch würde am ehesten" } else { "Who of you is most likely to" }, line(LIKELY, "likely")),
        "pick" => whose(&players()).map(|name| format!("{name}.")).unwrap_or_else(|| "I don't know who is here, Sir.".into()),
        "truth" | "dare" => {
            // (To whom he put the question; else to the next one.)
            let asked = round().asked.take();
            let whom = asked.filter(|(at, _)| at.elapsed() < WAITS).map_or_else(|| whose(&players()), |(_, name)| name);
            let line = if kind == "truth" { line(TRUTHS, "truth") } else { line(DARES, "dare") };
            whom.map_or_else(|| line.to_string(), |name| format!("{name}: {line}"))
        }
        _ => {
            let whom = whose(&players());
            let asks = if german { "Wahrheit oder Pflicht?" } else { "Truth or dare?" };
            let line = whom.as_ref().map_or_else(|| asks.to_string(), |name| format!("{name}: {asks}"));
            round().asked = Some((Instant::now(), whom));
            line
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(said: &str) -> Option<String> {
        command(&crate::intents::normalize_phrase(said)).and_then(|args| args["kind"].as_str().map(String::from))
    }

    #[test]
    fn games_for_an_evening_are_known_by_their_words() {
        let _one = crate::kit::test_lock();
        *round() = Round::default();
        for (said, wanted) in [
            ("Truth or dare", "turn"),
            ("Let's play truth or dare", "turn"),
            ("Lass uns Wahrheit oder Pflicht spielen", "turn"),
            ("Never have I ever", "never"),
            ("Let's play never have I ever", "never"),
            ("Ich hab noch nie", "never"),
            ("Would you rather", "rather"),
            ("Ask us a would you rather question", "rather"),
            ("Who's most likely to", "likely"),
            ("Give us a dare", "dare"),
            ("Give me a truth question", "truth"),
            ("Pick someone: Max, Anna or Tom", "pick"),
            ("Pick one of us: Max, Anna and Tom", "pick"),
            ("Wähle jemanden aus: Max, Anna oder Tom", "pick"),
        ] {
            assert_eq!(kind(said).as_deref(), Some(wanted), "{said}");
        }
        // (Without a name known these belong to whoever else understands them, and a bare "truth" to nobody.)
        for other in ["Pick one of us", "Who has to pay?", "Who's next?", "Truth", "Dare", "Would you rather have tea or coffee?", "I have never ever seen snow", "Tell me the truth", "Pick a number between one and ten", "Pick a song", "Choose between tea and coffee"] {
            assert_eq!(kind(other), None, "{other}");
        }
    }

    #[test]
    fn everybody_has_a_turn_before_anybody_has_two() {
        let _one = crate::kit::test_lock();
        *round() = Round::default();
        let count = std::cell::Cell::new(0);
        let next = |_: &str, of: usize| { count.set(count.get() + 1); count.get() % of };
        let args = command("pick one of us max, anna and tom").unwrap();
        assert_eq!(args["names"], json!(["Max", "Anna", "Tom"]));
        assert_eq!(picked("Pick someone at random from Max, Anna and Tom").unwrap()["names"], args["names"]);
        assert_eq!(picked("Wähle jemanden aus Max, Anna, Tom und Lisa.").unwrap()["names"].as_array().map(Vec::len), Some(4));
        assert!(picked("Pick someone").is_none() && picked("Well, play some music").is_none());
        let mut seen: Vec<String> = vec![play(&args, next)];
        seen.extend((0..5).map(|_| play(&json!({ "kind": "pick" }), next)));
        for three in seen.chunks(3) {
            let mut three = three.to_vec();
            three.sort();
            assert_eq!(three, ["Anna.", "Max.", "Tom."]);
        }
        assert!(seen.windows(2).all(|two| two[0] != two[1]), "{seen:?}");
        // The question goes to one of them, and the line to the same.
        let asked = play(&json!({ "kind": "turn", "german": false }), next);
        let name = asked.strip_suffix(": Truth or dare?").expect(&asked).to_string();
        assert!(waits() && would_answer("dare") && !would_answer("dare devil"));
        let told = play(&command("i take dare").unwrap(), next);
        assert!(told.starts_with(&format!("{name}: ")) && !waits(), "{told}");
        // In German from there on, once asked in German.
        assert!(play(&command("wahrheit oder pflicht").unwrap(), next).ends_with(": Wahrheit oder Pflicht?"));
        assert!(play(&json!({ "kind": "never" }), next).starts_with("Ich habe noch nie "));
        *round() = Round::default();
    }

    #[test]
    fn every_line_stands_in_both_languages_once() {
        for (name, lines) in [("truths", TRUTHS), ("dares", DARES), ("nevers", NEVERS), ("rathers", RATHERS), ("likely", LIKELY)] {
            let mut seen = std::collections::HashSet::new();
            assert!(lines.iter().all(|(en, de)| !en.is_empty() && !de.is_empty() && seen.insert(en) && en.ends_with(['.', '?']) == de.ends_with(['.', '?'])), "{name}");
        }
    }
}
