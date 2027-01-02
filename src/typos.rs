//! Typo-tolerant input: the misspellings Sir types and Whisper writes for JAI's own domain
//! words ("calender", "tommorw", "volum", "shudown", "systm stats") become the real word before
//! any routing, so the deterministic fast paths see what he meant.
//!
//! Known misspellings come from a table. Any other word is only corrected when it is a close,
//! same-start variant of a domain keyword: Jaro-Winkler ≥ 0.84 **and** at most one edit (two for
//! words of eight letters or more). Inflections ("restarted", "Mondays") and ordinary look-alikes
//! ("restore", "sundae", "showdown") stay as they are.
//!
//! Omitted nouns are repaired too: "add a new in my calendar" reads as "add a new event in my
//! calendar".

use crate::pattern::Regex;
use std::sync::LazyLock;

/// Misspelling → word, anywhere in a sentence (lower case).
const KNOWN: &[(&str, &str)] = &[
    // Calendar.
    ("calender", "calendar"), ("calandar", "calendar"), ("calander", "calendar"), ("calendr", "calendar"), ("calandr", "calendar"),
    ("kalendar", "calendar"), ("callendar", "calendar"), ("calenda", "calendar"), ("calnedar", "calendar"), ("clendar", "calendar"),
    ("kalnder", "kalender"), ("kallender", "kalender"), ("kalener", "kalender"),
    ("appointmnt", "appointment"), ("apointment", "appointment"), ("appoitment", "appointment"), ("appointement", "appointment"),
    ("evnt", "event"), ("evetn", "event"), ("eveent", "event"),
    ("shedule", "schedule"), ("schedual", "schedule"), ("scedule", "schedule"), ("schdule", "schedule"), ("schedulle", "schedule"),
    ("remidner", "reminder"), ("reminer", "reminder"), ("remider", "reminder"),
    // Days.
    ("tommorw", "tomorrow"), ("tomorow", "tomorrow"), ("tommorow", "tomorrow"), ("tmrw", "tomorrow"), ("tmrrw", "tomorrow"),
    ("tomrrow", "tomorrow"), ("tomorrw", "tomorrow"), ("tommorrow", "tomorrow"), ("tomoro", "tomorrow"), ("tomorro", "tomorrow"),
    ("2morrow", "tomorrow"), ("2moro", "tomorrow"), ("tomrow", "tomorrow"), ("tommrow", "tomorrow"), ("tomorrrow", "tomorrow"),
    ("morgn", "morgen"), ("moregn", "morgen"), ("übermorgn", "übermorgen"), ("ubermorgen", "übermorgen"),
    ("yestaday", "yesterday"), ("yesterdy", "yesterday"), ("yesturday", "yesterday"), ("yday", "yesterday"), ("yesteday", "yesterday"),
    ("wednsday", "wednesday"), ("wensday", "wednesday"), ("wedensday", "wednesday"), ("wendsday", "wednesday"), ("wednessday", "wednesday"),
    ("tuesdy", "tuesday"), ("tusday", "tuesday"), ("teusday", "tuesday"), ("thursdy", "thursday"), ("thurday", "thursday"),
    ("thrusday", "thursday"), ("firday", "friday"), ("fridy", "friday"), ("saterday", "saturday"), ("saturdy", "saturday"),
    ("sundy", "sunday"), ("mondy", "monday"), ("monady", "monday"),
    ("mitwoch", "mittwoch"), ("donnerstg", "donnerstag"), ("freitg", "freitag"), ("samtag", "samstag"), ("sonntg", "sonntag"),
    // Volume and media.
    ("volum", "volume"), ("voume", "volume"), ("volme", "volume"), ("vollume", "volume"), ("valume", "volume"), ("volune", "volume"),
    ("lautstarke", "lautstärke"), ("lautsärke", "lautstärke"),
    ("paus", "pause"), ("puase", "pause"), ("pasue", "pause"),
    ("continoue", "continue"), ("contine", "continue"), ("continu", "continue"), ("contiune", "continue"), ("coninue", "continue"),
    ("continnue", "continue"),
    ("unmut", "unmute"), ("umute", "unmute"),
    // Power.
    ("shutdwn", "shutdown"), ("shudown", "shutdown"), ("shutdon", "shutdown"), ("shutdonw", "shutdown"), ("shtdown", "shutdown"),
    ("shutdowm", "shutdown"), ("restar", "restart"), ("restat", "restart"), ("rstart", "restart"), ("resart", "restart"),
    ("comupter", "computer"), ("compter", "computer"), ("computr", "computer"), ("copmuter", "computer"),
    // JAI's own views.
    ("systm", "system"), ("sytem", "system"), ("sistem", "system"), ("sysem", "system"), ("systen", "system"), ("sysytem", "system"),
    ("stast", "stats"), ("statts", "stats"), ("satts", "stats"),
    ("telemtry", "telemetry"), ("telemetery", "telemetry"),
    // ("Open the admin pannel", Sir's own typing, 2026-11-21.)
    ("pannel", "panel"), ("pannels", "panels"), ("panle", "panel"),
    // Apps Sir names every day.
    ("spotfy", "spotify"), ("spotifiy", "spotify"), ("spotfiy", "spotify"), ("discrod", "discord"), ("dicord", "discord"), ("disocrd", "discord"),
    // The verbs and words of every other command.
    ("opn", "open"), ("oepn", "open"), ("opne", "open"), ("clse", "close"), ("cloes", "close"), ("colse", "close"), ("clsoe", "close"),
    ("shwo", "show"), ("hsow", "show"), ("teh", "the"), ("hte", "the"), ("yur", "your"), ("yuor", "your"), ("trun", "turn"), ("tunr", "turn"),
    ("lowr", "lower"), ("lwoer", "lower"), ("loewr", "lower"), ("mvoe", "move"), ("moev", "move"),
    ("swich", "switch"), ("swtich", "switch"), ("switsh", "switch"),
    ("evrything", "everything"), ("everthing", "everything"), ("everyhting", "everything"), ("evreything", "everything"),
    ("feture", "feature"), ("featur", "feature"), ("fature", "feature"), ("feautre", "feature"), ("feautres", "features"), ("fetures", "features"),
    ("stauts", "status"), ("sttus", "status"), ("satus", "status"), ("whta", "what"), ("waht", "what"), ("hwat", "what"),
    ("thme", "theme"), ("tehme", "theme"), ("theem", "theme"), ("windwo", "window"), ("widnow", "window"), ("wnidow", "window"),
    ("widgte", "widget"), ("mixr", "mixer"), ("quiter", "quieter"), ("quiteer", "quieter"),
    ("musci", "music"), ("muisc", "music"), ("msuic", "music"), ("plya", "play"), ("timre", "timer"), ("tiemr", "timer"),
    // "Stop listeting" (2026-11-07, Sir's own typing).
    ("listeting", "listening"), ("listning", "listening"), ("lisening", "listening"), ("listenning", "listening"), ("listenig", "listening"),
    ("lisetning", "listening"), ("litening", "listening"), ("wathcing", "watching"), ("watchign", "watching"), ("wacthing", "watching"), ("wacth", "watch"),
];

/// Misspellings that are real words elsewhere ("Mut" is German for courage, "Staus" are traffic
/// jams): corrected only when they are the whole utterance.
const SHORT_ONLY: &[(&str, &str)] =
    &[("mut", "mute"), ("pos", "pause"), ("paws", "pause"), ("stp", "stop"), ("nxt", "next"), ("skp", "skip"), ("staus", "status")];

/// Domain keywords a fuzzy match may correct to (six letters or more, so short words are safe).
const FUZZY_TARGETS: &[&str] = &[
    "calendar", "kalender", "appointment", "schedule", "tomorrow", "yesterday", "monday", "tuesday", "wednesday", "thursday", "friday",
    "saturday", "sunday", "montag", "dienstag", "mittwoch", "donnerstag", "freitag", "samstag", "sonntag", "übermorgen", "volume",
    "lautstärke", "shutdown", "restart", "continue", "telemetry", "statistics", "spotify", "discord", "computer", "everything", "feature",
    "features", "widget", "widgets", "status", "switch",
];

/// Real words that look like a domain keyword and must never be "corrected".
const PROTECTED: &[&str] = &[
    "sundae", "showdown", "restore", "restored", "restores", "continent", "continental", "computed", "computes", "frida",
    "fridge", "monkey", "money", "mondo", "volumen", "voluntary", "shutout", "discard", "discards", "discarded", "discords", "spotty",
    "commuter", "commuters", "continuum", "dienste", "diensten",
    "telemetrie", "kalendarium", "statistic", "statistik", "montage", "freitagabend", "samstagabend", "sonntagabend",
    "stats", "statue", "statues", "statur", "statut", "stratus", "staus", "states", "stated", "swatch", "feathers", "fetuses",
    // (2026-12-24: "How's my commute?" asked about the computer, "Habe ich morgen Schule?" about a schedule.)
    "commute", "compete", "competed", "competes", "compute", "compiler", "composer", "confine", "continual", "convince",
    "dienst", "featured", "schule", "startups", "statistical", "statutes", "winget",
];

/// "add a new in my calendar", "create a new in my kalender": the noun Sir left out.
static MISSING_NOUN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(add|create|make|put|schedule|set up)\s+(an?\s+)?(new)\s+(in|into|to|on|onto)\s+(my|the)\s+(calendar|kalender)\b")
        .expect("valid missing-noun regex")
});

/// Whether `word` is one fuzzy step away from `target` (see the module docs).
fn fuzzy_fix(word: &str) -> Option<&'static str> {
    let len = word.chars().count();
    if len < 5 || !word.chars().all(char::is_alphabetic) || PROTECTED.contains(&word) || FUZZY_TARGETS.contains(&word) {
        return None;
    }
    let mut best: Option<(&'static str, f64)> = None;
    for target in FUZZY_TARGETS {
        let tlen = target.chars().count();
        // Inflections and compounds of a keyword ("restarted", "Mondays", "Kalendereintrag").
        if word.starts_with(target) || len.abs_diff(tlen) > 2 {
            continue;
        }
        if !word.chars().take(2).eq(target.chars().take(2)) {
            continue;
        }
        let jw = strsim::jaro_winkler(word, target);
        let edits = strsim::damerau_levenshtein(word, target);
        let allowed = if len.max(tlen) >= 8 { 2 } else { 1 };
        if jw >= 0.84 && edits <= allowed && best.is_none_or(|(_, b)| jw > b) {
            best = Some((target, jw));
        }
    }
    best.map(|(t, _)| t)
}

/// Words of his orders in which a slip of the finger is put right: two neighbours that changed places ("paly", "sogn"), a letter left
/// out of a longer one ("timr", "screnshot") or struck twice ("timmer").
const SLIPS: &[&str] = &[
    "play", "start", "stop", "open", "close", "take", "turn", "show", "search", "create", "remind", "alarm", "timer", "minutes", "hours", "screenshot", "lights", "light", "song",
    "music", "volume", "time", "what", "weather", "lyrics", "window", "shopping", "lesson", "note", "print", "pause", "party", "browser", "message", "messages", "restart", "louder",
    "quieter", "brighter", "delete", "remove", "mute", "unmute", "download", "downloads", "picture", "youtube", "google", "minecraft", "camera", "printer", "headset", "desktop",
    "switch", "please", "calendar", "reminder", "notes", "songs",
];

/// Words that are right as they stand, though one of those is only a slip away.
const NO_SLIP: &[&str] = &[
    "snog", "horus", "stat", "star", "clos", "cloe", "tier", "minute", "hour", "crate", "lyric", "widow", "part", "pint", "pinter", "bowser", "toke", "plea", "stopp", "noten", "notes",
    "starts", "stops", "plays", "opens", "times", "tome", "pate", "stil", "wether", "pleas", "sear", "timers", "noes", "ligh", "musik", "browse", "muse", "mutes", "pauses", "takes", "shows", "whats",
];

fn slip(word: &str) -> Option<&'static str> {
    if !word.is_ascii() || word.len() < 4 || SLIPS.contains(&word) || NO_SLIP.contains(&word) {
        return None;
    }
    let typed = word.as_bytes();
    let mut found = SLIPS.iter().filter(|target| {
        let meant = target.as_bytes();
        // Where they first differ, and whether the rest is the same again.
        let at = typed.iter().zip(meant).take_while(|(a, b)| a == b).count();
        if typed.len() == meant.len() {
            at + 1 < typed.len() && typed[at] == meant[at + 1] && typed[at + 1] == meant[at] && typed[at + 2..] == meant[at + 2..]
        } else if typed.len() + 1 == meant.len() {
            at > 0 && meant.len() >= 5 && typed[at..] == meant[at + 1..]
        } else {
            typed.len() == meant.len() + 1 && at > 0 && typed[at] == typed[at - 1] && typed[at + 1..] == meant[at..]
        }
    });
    // (Two that are as near: nobody knows which.)
    let one = found.next()?;
    found.next().is_none().then_some(*one)
}

/// `replacement` in the case shape of `original` ("Tommorw" → "Tomorrow", "CALENDER" → "CALENDAR").
fn same_case(original: &str, replacement: &str) -> String {
    if original.chars().all(|c| !c.is_alphabetic() || c.is_uppercase()) && original.chars().filter(|c| c.is_alphabetic()).count() > 1 {
        return replacement.to_uppercase();
    }
    if original.chars().next().is_some_and(char::is_uppercase) {
        let mut c = replacement.chars();
        return c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default();
    }
    replacement.to_string()
}

/// One word, its punctuation kept ("tommorw." → "tomorrow.").
fn fix_token(token: &str, whole_utterance: bool) -> Option<String> {
    let start = token.find(|c: char| c.is_alphanumeric())?;
    let end = token.rfind(|c: char| c.is_alphanumeric()).map(|i| i + token[i..].chars().next().map_or(1, char::len_utf8))?;
    let (lead, core, trail) = (&token[..start], &token[start..end], &token[end..]);
    // Paths, links, e-mail addresses, times and file names stay untouched.
    if core.contains(['/', '\\', '@', ':', '.', '_']) {
        return None;
    }
    let lower = core.to_lowercase();
    let fixed = KNOWN
        .iter()
        .find(|(typo, _)| *typo == lower)
        .map(|(_, word)| *word)
        .or_else(|| whole_utterance.then(|| SHORT_ONLY.iter().find(|(typo, _)| *typo == lower).map(|(_, word)| *word)).flatten())
        .or_else(|| fuzzy_fix(&lower))
        .or_else(|| slip(&lower))?;
    Some(format!("{lead}{}{trail}", same_case(core, fixed)))
}

/// A view verb, an optional "me", then "your" (any near-miss of "core" after it) …
static CORE_AFTER_YOUR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(show|open|hide|close|bring up|bring back|pull up|display|rotate|spin|resize|expand|shrink|enlarge|collapse|minimi[sz]e|maximi[sz]e|zeig|zeige|öffne|oeffne|schließ|schließe|schliess|schliesse|versteck|verstecke)(\s+(?:me|mir)\b)?\s+(your|ur|yo|dein|deinen)\s+(?:(?:for|four|the)\s+)?(c[\s.\-]*o[\s.\-]*r[\s.\-]*e|cars?|calls?|cords?|corps?|chores?|kor|chor|kohr|kore|coar|cor|kern|orb|reactor)\b(\s+mode\b)?")
        .expect("valid core-homophone regex")
});
/// … or "the" / "my" / "den" before the unmistakable near-misses only ("close the call" may be a
/// real call, "close the c-o-r-e" is not).
static CORE_AFTER_THE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(show|open|hide|close|bring up|bring back|pull up|display|rotate|spin|resize|zeig|zeige|öffne|schließ|schließe|versteck|verstecke)(\s+(?:me|mir)\b)?\s+(the|my|den)\s+(?:for\s+)?(c[\s.\-]+o[\s.\-]+r[\s.\-]+e|corps|kor|chor|kohr|kore|coar)\b")
        .expect("valid core-homophone regex")
});
/// "C-O-R-E" / "c o r e" / "C.O.R.E." spelt out anywhere, with Whisper's "for" in front.
static CORE_SPELT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:for\s+)?c[\s.\-]+o[\s.\-]+r[\s.\-]+e\b\.?").expect("valid spelt-core regex")
});

/// Whisper's near-misses of "core" next to a view verb become "core": "close your car", "hide
/// your call", "hide your for C-O-R-E", "show your cord", "schließ deinen Chor". JAI is a
/// desktop AI: with "show / hide / close / open your …" Sir never means a vehicle or a phone
/// call. "Only show the orb" and "orb mode" stay the pure orb mode.
pub fn core_homophones(text: &str) -> String {
    let lower = text.to_lowercase();
    let orb_mode = lower.contains("mode") || lower.contains("only") || lower.contains("just");
    let out = CORE_AFTER_YOUR.replace_all(text, |c: &regex::Captures| {
        let word = c[4].to_lowercase();
        if (word == "orb" && orb_mode) || c.get(5).is_some() {
            return c[0].to_string();
        }
        let core = if c[3].eq_ignore_ascii_case("dein") || c[3].eq_ignore_ascii_case("deinen") { "Kern" } else { "core" };
        format!("{}{} {} {core}", &c[1], c.get(2).map_or("", |m| m.as_str()), &c[3])
    });
    let out = CORE_AFTER_THE.replace_all(&out, |c: &regex::Captures| format!("{}{} {} core", &c[1], c.get(2).map_or("", |m| m.as_str()), &c[3]));
    let out = CORE_SPELT.replace_all(&out, "core");
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// "Would you mind opening the feature lab?" is "open the feature lab" (2026-11-07: the model
/// took it for a protocol). Only verbs JAI acts on; anything else is left as said.
fn polite_gerund(text: &str) -> Option<String> {
    static POLITE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(?:(?:hey\s+)?jai[,.]?\s+)?(?:would|do)\s+you\s+mind\s+([a-z]+ing)\b(.*)$").expect("polite gerund"));
    const VERBS: &[(&str, &str)] = &[
        ("opening", "open"), ("closing", "close"), ("turning", "turn"), ("muting", "mute"), ("unmuting", "unmute"), ("playing", "play"),
        ("pausing", "pause"), ("stopping", "stop"), ("starting", "start"), ("showing", "show"), ("hiding", "hide"), ("putting", "put"),
        ("making", "make"), ("setting", "set"), ("switching", "switch"), ("taking", "take"), ("moving", "move"), ("lowering", "lower"),
        ("raising", "raise"), ("skipping", "skip"), ("saving", "save"), ("loading", "load"), ("deleting", "delete"), ("removing", "remove"),
        ("adding", "add"), ("checking", "check"), ("reading", "read"), ("telling", "tell"), ("giving", "give"), ("bringing", "bring"),
        ("launching", "launch"), ("running", "run"), ("restarting", "restart"), ("changing", "change"), ("getting", "get"), ("keeping", "keep"),
        ("fading", "fade"), ("toggling", "toggle"), ("minimizing", "minimize"), ("maximizing", "maximize"), ("dimming", "dim"), ("resetting", "reset"),
        ("sending", "send"), ("writing", "write"), ("creating", "create"), ("finding", "find"), ("searching", "search"), ("looking", "look"),
        ("quitting", "quit"), ("leaving", "leave"), ("entering", "enter"), ("going", "go"), ("coming", "come"), ("listening", "listen"),
    ];
    let c = POLITE.captures(text.trim())?;
    let gerund = c[1].to_lowercase();
    let verb = VERBS.iter().find(|(ing, _)| *ing == gerund)?.1;
    let rest = c[2].trim_end().trim_end_matches(['?', '.', '!']).trim_end();
    Some(format!("{verb}{rest}"))
}

/// "Can you turn on the light for me?", "I want you to skip this song", "… please": the order alone, for rules that
/// know it only as an order. Whatever is none stays as it was said: "can you keep a secret?".
fn asked_politely(text: &str) -> Option<String> {
    static LEAD: LazyLock<Regex> = LazyLock::new(|| {
        crate::pattern::re(concat!(
            r"(?i)^(?:(?:hey|ok|okay),? )?(?P<name>(?:jai|jay)[,.!]? )?(?P<more>(?:(?:so|and|now|then|also|well),? |(?:(?:hey|yo|ey) )?(?:dude|bro|bruh|man|buddy|mate|alter|digga|bruder), |(?:hello|hi|hallo|good (?:evening|afternoon)|guten (?:abend|tag)), )+)?",
            r"(?P<asks>(?:(?:can|could|would|will) you|(?:can|could) we|(?P<lets>let['’]?s|let us)|why don['’]?t (?:you|we)|i (?:want|need|would like|would love) you to|i['’]?d (?:like|love) you to|(?:would you )?be so kind (?:and|to|as to)|do me a favou?r(?:,| and)|go ahead and|please|just|quickly|real quick,?|okay,?|ok,?|alright,?|all right,?)",
            r"(?:,? (?:please|just|quickly|maybe|kindly|possibly|also|now|then|go ahead and))* )?"
        ))
    });
    static TAILS: LazyLock<[Regex; 4]> = LazyLock::new(|| {
        const ASKS: &str = "please|for me|if you can|if you could|if possible|would you|will you|could you|thanks|thank you|bitte|real quick|really quick";
        const PALS: &str = "|, (?:dude|bro|bruh|man|buddy|mate|pal|my friend|my man|boss|alter|digga|bruder|mein freund)";
        [(ASKS, PALS), ("please|thanks|thank you|bitte", ""), (&format!("{ASKS}|right now|now|right away|quickly|immediately|already|too|as well|also|jetzt|sofort|schnell|auch"), PALS), (&format!("{ASKS}|too|as well|also|auch"), PALS)].map(|(words, pals)| crate::pattern::re(&format!("(?i)(?:,? (?:{words}){pals})+$")))
    });
    // (What he wants written, sent or kept may end like that itself: "tell Max to wait for me".)
    const OWN_WORDS: [&str; 9] = ["tell", "write", "send", "text", "remind", "schreib", "schreibe", "sag", "erinnere"];
    // ("Better Now" is a song, and what he looks for or notes may end like that.)
    const TITLES: [&str; 17] = ["play", "queue", "add", "search", "google", "find", "look", "translate", "define", "spell", "note", "log", "remember", "put", "spiel", "spiele", "suche"];
    // ("Can you sleep?", "can you read?" ask about him.)
    const ALONE: [&str; 12] = ["stop", "pause", "resume", "continue", "skip", "mute", "unmute", "repeat", "listen", "shuffle", "hurry", "leave"];
    let said = text.trim().trim_end_matches(['?', '.', '!', ' ']);
    // (And what the model puts into words: "translate this line", "explain this song".)
    let is_order = |order: &str| {
        crate::brain::fast_as_said(order).is_some() || crate::later::route(order).is_some() || crate::ear::is_order(order) || crate::later::its_time_plain(order).is_some()
            || crate::song_words::asked(order).is_some() || crate::translate::parse(order).is_some() || crate::system_power::calls_off_plan(order) || crate::system_power::request(order).is_some()
    };
    if let Some(order) = as_a_german_order(TAILS[1].find(said).map_or(said, |tail| &said[..tail.start()])) {
        let order = normalize_user_input_typos(&order);
        return is_order(&order).then_some(order);
    }
    // (His name alone in front stays: "JAI, wake up".)
    let lead = LEAD.captures(said).filter(|c| c.name("more").or(c.name("asks")).is_some() || c.name("name").is_none()).and_then(|c| c.get(0));
    let order = lead.map_or(said, |lead| &said[lead.end()..]);
    let verb = order.split([' ', ',']).next().unwrap_or("").to_lowercase();
    // ("Tell me a riddle real quick", "add milk to the list already": no words of his at their end.)
    let small = order.to_lowercase();
    let tails = if small.starts_with("tell me ") || verb == "add" && small.contains(" to ") || verb == "play" && small.contains(" clip") { 2 } else if OWN_WORDS.contains(&verb.as_str()) { 1 } else if crate::system_power::power_request(said).is_some() { 3 } else if TITLES.contains(&verb.as_str()) { 0 } else { 2 };
    // ("Fifteen minutes from now", "bis jetzt" are times.)
    let time = |before: &str| before.rsplit(' ').next().is_some_and(|word| ["from", "until", "till", "by", "for", "since", "up", "ab", "bis", "von"].contains(&word.to_lowercase().as_str()));
    let tail = TAILS[tails].find(order).filter(|tail| !time(&order[..tail.start()])).or_else(|| TAILS[1].find(order));
    let order = tail.map_or(order, |tail| &order[..tail.start()]);
    // ("Let's play hangman" is a game of his, "let's continue" only talk, "let's go to bed" good night.)
    let together = LEAD.captures(said).is_some_and(|c| c.name("lets").is_some());
    if together && (!order.contains(' ') || verb == "go" || verb == "play" && !small.contains(" some ")) {
        return None;
    }
    let known = begins_an_order(order);
    let asks = !order.contains(' ') && !ALONE.contains(&verb.as_str()) || verb == "like" && lead.is_some_and(|lead| ["would you", "don't you", "don’t you", "dont you"].iter().any(|asks| lead.as_str().to_lowercase().contains(asks)));
    if order.len() == said.len() || order.contains(['?', '!']) || !known || asks {
        return None;
    }
    let mut letters = order.chars();
    let order: String = letters.next()?.to_uppercase().chain(letters).collect();
    let order = normalize_user_input_typos(&order);
    is_order(&order).then_some(order)
}

/// "Kannst du mir bitte das Wetter zeigen?", "könntest du das Licht ausmachen und Discord öffnen?": each verb
/// stands at its end there, and is said as an order again: "zeige mir das Wetter", "mache das Licht aus und …".
fn as_a_german_order(said: &str) -> Option<String> {
    static ASKS: LazyLock<Regex> = LazyLock::new(|| crate::pattern::re(r"(?i)^(?:(?:hey|ok|okay|so|also),? )?(?:(?:jai|jay)[,.!]? )?(?:(?:kannst|könntest|würdest|magst|willst) du|(?:können|könnten) wir|lass(?:t)? uns) (.+)$"));
    const VERBS: &str = "machen stellen drehen schalten spielen öffnen schließen starten stoppen zeigen setzen löschen sagen erinnern suchen schreiben schicken wecken erstellen fügen tragen verschieben beenden \
        wechseln minimieren maximieren pausieren halten gehen bringen übersetzen fahren sperren speichern merken wiederholen blenden räumen leeren rechnen berechnen planen finden holen überspringen legen notieren \
        ordnen erklären erzählen würfeln prüfen aktualisieren installieren deinstallieren ziehen schieben kopieren verbinden trennen aktivieren deaktivieren verringern erhöhen reduzieren senken benennen entfernen \
        streichen rufen antworten hören";
    const TURNED: [(&str, &str); 11] = [("aufmachen", "öffne"), ("zumachen", "schließe"), ("holen", "hol"), ("lesen", "lies"), ("geben", "gib"), ("nehmen", "nimm"), ("vergessen", "vergiss"), ("brechen", "brich"), ("werfen", "wirf"), ("lassen", "lass"), ("sprechen", "sprich")];
    const PARTS: [&str; 20] = ["herunter", "zurück", "zusammen", "weiter", "hinzu", "hoch", "runter", "stumm", "vor", "neu", "fort", "aus", "auf", "ein", "weg", "los", "an", "zu", "ab", "um"];
    let bid = |verb: &str| {
        let turned = TURNED.iter().find(|(whole, _)| *whole == verb).map(|(_, bid)| bid.to_string());
        turned.or_else(|| VERBS.split_whitespace().any(|known| known == verb).then(|| match verb.strip_suffix("eln") {
            Some(stem) => format!("{stem}le"),
            None => format!("{}e", verb.trim_end_matches('n').trim_end_matches('e')),
        }))
    };
    let turned = |piece: &str| {
        let mut words: Vec<&str> = piece.split_whitespace().filter(|word| !matches!(word.to_lowercase().as_str(), "bitte" | "mal" | "doch" | "eben")).collect();
        let verb = words.pop()?.to_lowercase();
        let (bid, part) = bid(&verb).map(|bid| (bid, "")).or_else(|| PARTS.iter().find_map(|part| Some((bid(verb.strip_prefix(part)?)?, *part))))?;
        // ("Kannst du rechnen?" asks about him, "kannst du weitermachen?" does not.)
        (!words.is_empty() || !part.is_empty() || verb == "pausieren").then(|| [&[bid.as_str()], words.as_slice(), &[part]].concat().join(" ").trim_end().to_string())
    };
    let c = ASKS.captures(said)?;
    let pieces: Vec<Option<String>> = c[1].split(" und ").map(turned).collect();
    let (last, before) = pieces.split_last()?;
    let order = if before.iter().all(Option::is_some) { pieces.into_iter().collect::<Option<Vec<_>>>()?.join(" und ") } else if before.iter().all(Option::is_none) && last.is_some() { turned(&c[1])? } else { return None };
    let mut letters = order.chars();
    Some(letters.next()?.to_uppercase().chain(letters).collect())
}

/// Whether these words begin with a verb of his orders.
pub(crate) fn begins_an_order(words: &str) -> bool {
    let first = words.split([' ', ',']).next().unwrap_or("").to_lowercase();
    crate::ears::COMMAND_VERBS.contains(&first.as_str()) || MORE_ORDERS.split_whitespace().any(|more| more == first)
}

/// "Let Max know I'm late", "gib Max Bescheid, dass ich komme", "write a message to Max that …": a message, in the words it is read by.
fn told_on(text: &str) -> Option<String> {
    const ASKS: &str = r"(?i)^(?P<asks>(?:(?:please|just|can you|could you|would you|bitte|kannst du),? )*)";
    const WHO: &str = r"(?P<who>(?:(?:my|meine[rmn]?) )?[^\s,:]+(?:(?:, | and | und )(?:(?:my|meine[rmn]?) )?[^\s,:]+)*)";
    static LET_KNOW: LazyLock<Regex> = LazyLock::new(|| crate::pattern::re(&format!(r"{ASKS}let {WHO} know,?(?P<told> that)?,? (?P<what>.+)$")));
    static BESCHEID: LazyLock<Regex> = LazyLock::new(|| crate::pattern::re(&format!(r"{ASKS}(?:sage?|gib|gebe?) {WHO} bescheid,?(?P<told> dass?)?,? (?P<what>.+)$")));
    static WRITE: LazyLock<Regex> = LazyLock::new(|| crate::pattern::re(&format!(r"{ASKS}(?:write (?:a )?(?:whats ?app )?(?:message|text) (?P<to>to (?:my |(?-i:\p{{Lu}})).+)|schreibe? (?:eine )?(?:whats ?app[ -]?)?nachricht (?P<an>an (?:meine[rmn]? |(?-i:\p{{Lu}})).+))$")));
    // ("Kannst du Max Bescheid geben, dass ich komme?")
    static GIVE: LazyLock<Regex> = LazyLock::new(|| crate::pattern::re(&format!(r"{ASKS}{WHO} bescheid (?:sagen|geben),?(?P<told> dass?)?,? (?P<what>.+)$")));
    // ("Let Max know at eight that dinner is ready": he hears it then.)
    static THEN: LazyLock<Regex> = LazyLock::new(|| crate::pattern::re(r"(?i)^(?P<when>(?:at|in|on|um|am) \S.*?|(?:tomorrow|tonight|today|morgen|heute)(?: .+?)?),? (?:that|dass) (?P<what>.+)$"));
    static NIGHT: LazyLock<Regex> = LazyLock::new(|| crate::pattern::re(&format!(r"{ASKS}(?P<to>(?:tell|text|message|wish|send|write) .+) goodnight(?P<more>\b.*)$")));
    if let Some(c) = NIGHT.captures(text) {
        return Some(format!("{}{} good night{}", &c["asks"], &c["to"], &c["more"]));
    }
    // ("Let Max know I'm late and let Lisa know too", "… and text Lisa too": the same for both.)
    static ALSO: LazyLock<Regex> = LazyLock::new(|| crate::pattern::re(&format!(
        r"{ASKS}(?P<verb>let|tell|text|message|sage?|schreibe?) (?P<one>(?:my |meine[rmn]? )?[^\s,:]+)(?P<know> know)? (?P<what>.+?),? (?P<and>and|und) (?:let (?P<a>(?:my )?[^\s,:]+) know|(?:tell|text|message|sage?|schreibe?) (?P<b>(?:my |meine[rmn]? )?[^\s,:]+))(?: (?:that |das |es )?(?:too|also|as well|the same|auch|dasselbe)| bescheid)+[.!?]?$"
    )));
    if let Some(c) = ALSO.captures(text).filter(|c| c["verb"].eq_ignore_ascii_case("let") == c.name("know").is_some()) {
        let other = c.name("a").or(c.name("b"))?.as_str();
        crate::whatsapp_client::person(other)?;
        let both = format!("{}{} {} {} {other}{} {}", &c["asks"], &c["verb"], &c["one"], &c["and"], c.name("know").map_or("", |_| " know"), &c["what"]);
        return Some(told_on(&both).unwrap_or(both));
    }
    if let Some(c) = WRITE.captures(text) {
        return c.name("to").map(|to| format!("Send a message {}", to.as_str())).or_else(|| c.name("an").map(|an| format!("Schick eine Nachricht {}", an.as_str())));
    }
    let (c, write, that) = LET_KNOW.captures(text).map(|c| (c, "Text", "that")).or_else(|| BESCHEID.captures(text).or_else(|| GIVE.captures(text)).map(|c| (c, "Schreib", "dass")))?;
    let what = if c["asks"].is_empty() { &c["what"] } else { c["what"].trim_end_matches(['?', ' ']) };
    // ("Let Max know when I'm home" waits for something, "let people know" names nobody.)
    const NO_WORDS: [&str; 24] = ["when", "if", "once", "whether", "as", "what", "how", "where", "why", "who", "about", "before", "after", "until", "wenn", "sobald", "falls", "ob", "wann", "wo", "wie", "was", "wegen", "über"];
    const MANY: [&str; 8] = ["people", "folks", "guys", "friends", "others", "chat", "leute", "freunden"];
    let first = c["who"].split(',').next()?.split(" and ").next()?.split(" und ").next()?;
    let one = crate::whatsapp_client::person(first).filter(|name| !MANY.contains(&name.as_str())).is_some();
    (one && !NO_WORDS.contains(&what.split([' ', ',']).next()?.to_lowercase().as_str())).then(|| match THEN.captures(what).filter(|_| c.name("told").is_none()) {
        Some(then) => format!("{} {} {} {that} {}", &then["when"], write.to_lowercase(), &c["who"], &then["what"]),
        None => format!("{write} {} {that} {what}", &c["who"]),
    })
}

/// Verbs his orders begin with, beside `ears::COMMAND_VERBS`.
const MORE_ORDERS: &str = "blur replace erase paint block unblock teach practise practice track forget clear record learn log install clip change wake rename wipe empty fix background undo toggle say remember print plot fly \
    export eject edit dim call unzip zip tilt tidy stash split snooze sleep sign shrink shorten share scroll scan rotate roll quit jump join merge freeze flip fill cut connect \
    compile hang follow deafen draw free like limit drop accept compare black finish overlap prepare push let continue code dictate pair watch count wait warn always never deal \
    use keep skip shuffle type sort upload download answer accept reject postpone reschedule invite subtract multiply divide measure roast beatbox sing dance encode decode capture screenshot reset reboot reload refresh calibrate recap test trim crop chop browse \
    installiere aktualisiere erstelle erstell plane nimm weck wecke";

/// "Turn off. The TV.", "Close the. Weather.", "Set a timer. For ten minutes.": one order, cut where Sir paused.
fn cut_in_two(text: &str) -> Option<String> {
    const NEEDS: [&str; 20] = [
        "open", "close", "start", "launch", "show", "show me", "delete", "remove", "hide", "read", "call", "put on", "turn on", "turn off", "turn up", "turn down", "switch on", "switch off", "öffne", "starte",
    ];
    const NO_NAME: [&str; 14] = ["thanks", "thank", "please", "now", "jai", "jay", "sir", "yes", "no", "okay", "ok", "stop", "danke", "bitte"];
    let (first, rest) = text.trim().trim_end_matches(['.', '!']).split_once(". ")?;
    let (first, rest) = (first.trim(), rest.trim());
    if first.contains(['.', '?', '!', ',']) || rest.contains(['.', '?', '!', ',']) {
        return None;
    }
    let (head, tail) = (first.to_lowercase(), rest.to_lowercase());
    let words: Vec<&str> = tail.split_whitespace().collect();
    let begun = head.rsplit(' ').next().is_some_and(|last| matches!(last, "the" | "my" | "a" | "an" | "some" | "der" | "die" | "das" | "den" | "mein" | "meine" | "meinen")) && head.contains(' ');
    let named = NEEDS.contains(&head.trim_start_matches("please "))
        && (matches!(words.as_slice(), ["the" | "my" | "a" | "an" | "all" | "der" | "die" | "das" | "den", _]) || matches!(words.as_slice(), [name] if !NO_NAME.contains(name)));
    let how = begins_an_order(&head)
        && head.contains(' ')
        && words.len() <= 6
        && matches!(words[..], ["for" | "to" | "at" | "on" | "in" | "für" | "auf" | "um", _, ..])
        // (The last word is no verb: "my shopping list".)
        && !words[..words.len() - 1].iter().any(|word| begins_an_order(word));
    if !(begun && words.len() <= 3 || named || how) {
        return None;
    }
    // (A name keeps its capital.)
    let rest = if named && words.len() == 1 || begun { rest.to_string() } else { format!("{}{}", rest.chars().next()?.to_lowercase(), rest.chars().skip(1).collect::<String>()) };
    Some(format!("{first} {rest}"))
}

/// What is said behind the first clause, each part without the words that only lead it in.
fn further(text: &str) -> Vec<String> {
    static LINK: LazyLock<Regex> = LazyLock::new(|| crate::pattern::re(r"(?i)[,;.!] *|\b(?:and|or|nor|then|just|und|oder|dann)\b"));
    static LEAD: LazyLock<Regex> = LazyLock::new(|| crate::pattern::re(r"(?i)^(?:(?:please|also|just|you|can|bitte|auch|mal|then|dann|and|und) )+"));
    LINK.split(text).skip(1).map(|part| LEAD.replace(part.trim(), "").into_owned()).filter(|part| !part.is_empty()).collect()
}

/// Whether a second clause is an order of its own: "don't turn off the TV, turn off the lights". ("Don't stop, keep going" says it twice.)
pub(crate) fn goes_on(text: &str) -> bool {
    const SAME: [&str; 8] = ["keep", "leave", "let", "continue", "stay", "wait", "lass", "bleib"];
    further(text).iter().any(|part| begins_an_order(part) && !SAME.contains(&part.split(' ').next().unwrap_or("").to_lowercase().as_str()))
}

/// "Open Discord and Steam, because we're playing tonight": what is to be done, without why. (Not where the reason holds the time of an
/// alarm, or a further order stands behind it.)
fn without_its_reason(text: &str) -> Option<String> {
    static WHY: LazyLock<Regex> = LazyLock::new(|| {
        crate::pattern::re(concat!(
            r"(?i)^(?P<order>(?:(?:could|can|would) you |please |kannst du |bitte )*(?:(?P<play>play|spiele?)|open|close|start|turn|switch|set|put|mute|unmute|pause|stop|lower|raise|öffne|schlie(?:ß|ss)e?|mache?|stelle?|schalte?|pausiere?) .+?)(?P<comma>,)? ",
            r"(?:because|since|['’]?cause|weil) (?P<why>(?:i|we|he|she|they|it|you|my|our|the|there|this|that|someone|mom|dad|ich|wir|er|sie|es|du|mein\w*|unser\w*|der|die|das|da|gleich|hier|mama|papa|\p{L}+ (?:is|ist|has|hat|wants|will)|(?:i|we|it|he|she|they)['’]\w+)\b.*)$"
        ))
    });
    static RINGS: LazyLock<Regex> = LazyLock::new(|| crate::pattern::re(r"(?i)\b(?:alarm|wecker|timer|reminder|erinnerung)\b"));
    static FIGURE: LazyLock<Regex> = LazyLock::new(|| crate::pattern::re(r"(?i)\d|\b(?:one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|fifteen|twenty|thirty|forty|half|quarter|eine?[rnm]?|zwei|drei|vier|fünf|sechs|sieben|acht|neun|zehn|elf|zwölf|fünfzehn|zwanzig|dreißig|halb\w*)\b"));
    static ALSO: LazyLock<Regex> = LazyLock::new(|| crate::pattern::re(r"(?i)(?:,| and| then| und| dann) (?:(?:then|and|also|und|dann) )*(\p{L}+)"));
    let c = WHY.captures(text)?;
    let order = c["order"].to_string();
    let further = ALSO.captures_iter(&c["why"]).any(|c| begins_an_order(&c[1]));
    (!further && (c.name("play").is_none() || c.name("comma").is_some()) && (!RINGS.is_match(&order) || FIGURE.is_match(&order.replace("einen", "")))).then_some(order)
}

/// What is swallowed in speech, or written down by its sound: "mach ma lauter", "in ner Stunde", "on mute Discord", "shut the music of",
/// "turn it up too eighty". (Each row once; the sentence comes back here until none fits.)
fn as_he_would_write_it(text: &str) -> Option<String> {
    const ROWS: &[(&str, &str)] = &[
        // By its sound.
        (r"^on mute\b", "unmute"),
        (r"\bshut (?:town|dawn)\b", "shut down"),
        (r"^shut ((?:the |my )?(?:pc|computer)) (?:town|dawn)\b", "shut down $1"),
        (r"^shut of (.+)$", "turn off $1"),
        (r"^shut ((?:the |my )?\S+(?: \S+)?) of([.!]*)$", "turn off $1$2"),
        (r"\b(up|down|volume|brightness) too (\d+|ten|twenty|thirty|forty|fifty|sixty|seventy|eighty|ninety)\b", "$1 to $2"),
        (r"\bput some music on there\b", "play some music on it"),
        (r"^stop the (?:stream|clip)([.!]*)$", "stop recording$1"),
        (r"^.*\blagging\b.*\b(?:eating|using|hogging)\b.*\b(?:memory|ram|cpu)\b.*$", "what is using my memory"),
        (r"^close the tap([.!]*)$", "close the tab$1"),
        (r"^((?:just |please )?(?:shut up|be quiet|stop it|stop talking|go away|halt die klappe|halt['’]?s maul|sei leise|sei still|ruhe)),? (?:man|bro|dude|mate|buddy|alter|digga|junge|mann)([.!]*)$", "$1$2"),
        (r"^(?:just |please )?shut it,? (?:man|bro|dude|mate|buddy|alter|digga)([.!]*)$", "shut up$1"),
        // "Close the window I'm looking at", "minimize the app I have open": the one in front. "Mach das Lied weg."
        (r"^(close|minimi[sz]e|maximi[sz]e|hide) the (?:window|app|program) (?:that )?(?:i['’]?m|i am|i) (?:(?:currently|just) )?(?:looking at|in|on|using|working (?:in|on)|have open|am in)(?: right now| at the moment)?([.!]*)$", "$1 this window$2"),
        (r"^close the tab (?:that )?(?:i['’]?m|i am|i) (?:looking at|in|on|have open)(?: right now| at the moment)?([.!]*)$", "close this tab$1"),
        (r"^(?:mache?|nimm|tu) (?:das|dieses|den|diesen) (?:lied|song|titel) (?:weg|raus)([.!]*)$", "nächstes Lied$1"),
        // Said as the young do: "knips das Licht aus", "hau Discord weg", "hol nen Screenshot vom ganzen Bildschirm", "kill den Wecker".
        (r"^(?:knips|zünd)e? ((?:\S+ )?\S*(?:licht|lampe|leuchte|fernseher)\S*(?: .+)? (?:an|aus))([.!]*)$", "mach $1$2"),
        (r"^(?:hol|hole|nimm|schieß|zieh)(?: mir| mal)* (?:nen|einen|ein|n) (screenshot|screen|bildschirmfoto)\b", "mach einen $1"),
        (r"^kill (?:den|meinen) (wecker|timer)([.!]*)$", "lösch den $1$2"),
        (r"^((?:wie \S+ )?(?:wird|regnet|schneit))['’]s\b(.*)$", "$1 es$2"),
        (r"^(.*)\bwochenendwetter\b(.*)$", "$1Wetter am Wochenende$2"),
        (r"^(?:mein )?(?:mikro|mikrofon|mic) (?:bei|in|auf) discord (?:stumm(?:schalten| schalten)?|muten|aus(?:schalten)?)([.!]*)$", "mute me in Discord$1"),
        // "How long is the drive to Hamburg and what's the weather there?"
        (r"^(.+ (?:to|in|from|is|nach|bis) ((?-i:\p{Lu})[\p{L}'’-]*(?: (?-i:\p{Lu})[\p{L}'’-]*)?),? (?:and|und) (?:what(?:['’]?s| is) the weather(?: like)?|how(?:['’]?s| is) the weather(?: like)?|what time is it|is it (?:raining|snowing|cold|warm|sunny)|wie ist das wetter|wie spät ist es|regnet es))(?: right now| now| gerade)? (?:over there|there|dort|da)([?.]*)$", "$1 in $2$3"),
        (r"^(.+ in ((?-i:\p{Lu})[\p{L}'’-]*(?: (?-i:\p{Lu})[\p{L}'’-]*)?),? (?:and|und) (?:how (?:long|far) is (?:the drive|the way|it)|how long does it take to (?:get|drive))) there([?.]*)$", "$1 to $2$3"),
        (r"^(.+ in ((?-i:\p{Lu})[\p{L}'’-]*(?: (?-i:\p{Lu})[\p{L}'’-]*)?),? und (?:wie weit ist es|wie lange fahre ich|wie lange dauert die fahrt)) (?:dorthin|dahin)([?.]*)$", "$1 nach $2$3"),
        // "Setz am Freitag Brot auf die Einkaufsliste": Friday is the bread's.
        (r"^(setze?|schreibe?|packe?|trage?|tu) (?:am|für) ((?:mon|diens|donners|frei|sams|sonn)tag|mittwoch) ([^\s,]+(?: [^\s,]+)?) ((?:auf|in) (?:die|den|meinen?) .+)$", "$1 $3 für $2 $4"),
        // Little words that ended up in a name.
        (r"^(?:close|exit|quit) out(?: of)? (.+)$", "close $1"),
        (r"^(close|quit|schlie(?:ß|ss)e?) (.+?) (?:completely|entirely|komplett|ganz)([.!]*)$", "$1 $2$3"),
        (r"^kill (.+?)['’]s (?:sound|volume)([.!]*)$", "mute $1$2"),
        (r"^kill the (?:tv|television)(?:['’]s)? sound([.!]*)$", "mute the TV$1"),
        (r"^kill my (?:mic|microphone|mike)([.!]*)$", "mute me$1"),
        (r"^kill (the |my )?(alarm|tv|television|music|timer)\b", "turn off $1$2"),
        // Swallowed.
        (r"\b(mache?|spiele?|drehe?|gib|ruf|setz|google|such|stell|schalt|zeig|sag|kannste|mir|uns|schmei(?:ß|ss)|hol|schreib|pack|leg|öffne|erinnere?|weck|lies|nimm|guck|schau) ma\b", "$1 mal"),
        (r"\b(in|nach|vor|seit|für|auf|mit|von) ner\b", "$1 einer"),
        (r"\b(in|für|mir|mache?|stelle?|noch|so) ne\b", "$1 eine"),
        (r"\bkannste\b", "kannst du"),
        (r"\bhaste\b", "hast du"),
        (r"\bisses\b", "ist es"),
        (r"\bwirds\b", "wird es"),
        (r"\bmu(?:ck|kk)e\b", "Musik"),
        (r"^(mache?|spiele?) (?:mal )?beats\b", "$1 Musik"),
        (r"^(erinnere? mich|weck mich|sag mir) (?:doch|mal|bitte|eben|kurz|nochmal|noch mal)\b,? ", "$1 "),
        (r"^(google|googel|googl|such) (?:mal|kurz|schnell|eben|bitte|doch)\b ", "$1 "),
        (r"^(setz|pack|schreib|ruf) (?:mal|eben|kurz|schnell|doch)\b ", "$1 "),
        (r"^pack (.+) auf (die|den) ((?:einkaufs)?(?:liste|zettel))\b", "setz $1 auf $2 $3"),
        // A mode whose name holds a "not", and things named before what is done with them.
        (r"^(?:mache?|schalte?|stelle?) (?:den |das )?(?:bitte nicht|nicht)[ -]stören(?:[ -]modus)? (?:wieder )?(?:an|ein)([.!]*)$|^nicht[ -]stören (?:an|ein) ?(?:schalten|machen)([.!]*)$", "turn on do not disturb"),
        (r"^(?:mache?|schalte?|stelle?) (?:den |das )?(?:bitte nicht|nicht)[ -]stören(?:[ -]modus)? (?:wieder )?aus([.!]*)$|^nicht[ -]stören aus ?(?:schalten|machen)([.!]*)$", "turn off do not disturb"),
        (r"^(?:die )?(?:benachrichtigungen|mitteilungen) (?:aus|ab) ?(?:schalten|machen|stellen)([.!]*)$", "turn off notifications"),
        (r"^(?:die )?(?:benachrichtigungen|mitteilungen) (?:an|ein) ?(?:schalten|machen|stellen)([.!]*)$", "turn off do not disturb"),
        (r"^(?:den |die |das )?(ton|wlan|wi-?fi|bluetooth|vpn|fernseher|flugmodus) (?:wieder )?aus ?(?:schalten|machen|stellen)([.!]*)$", "$1 aus$2"),
        (r"^(?:den |die |das )?(ton|wlan|wi-?fi|bluetooth|vpn|fernseher|flugmodus) (?:wieder )?(?:an|ein) ?(?:schalten|machen|stellen)([.!]*)$", "$1 an$2"),
        (r"^(discord|spotify|steam|firefox|chrome|chromium|browser|sonora|minecraft|obs|teams|whatsapp|telegram|terminal|konsole) wieder (?:öffnen|auf ?machen)([.!]*)$", "öffne $1$2"),
        (r"^(discord|spotify|steam|firefox|chrome|chromium|browser|sonora|minecraft|obs|teams|whatsapp|telegram|terminal|konsole) wieder (?:schlie(?:ß|ss)en|zu ?machen)([.!]*)$", "schließ $1$2"),
        (r"^(licht|musik|ton) (?:wieder|schon|ganz|komplett) (an|aus)([.!]*)$", "$1 $2$3"),
        // What a second of it means, and whose birthday it is.
        (r"^((?:\S+ ){0,3}?mute me(?: in discord)?) for a (?:second|sec|moment)\b", "$1"),
        (r"^(?:(?:remember|note|also)(?: that)? )((?:my )?\p{L}+) (?:has|have) (?:(?:his|her|their) )?birthday (?:is )?on (.+)$", "$1's birthday is on $2"),
        (r"^note to (?:self|myself)[:,]? (.+)$", "note: $1"),
        (r"^remind me again ((?:at|in|on|tomorrow|tonight)\b.*?) (to|that|about) (.+)$", "remind me $1 $2 $3"),
        (r"^remind me to (.+?) until (tomorrow|(?:mon|tues|wednes|thurs|fri|satur|sun)day)([.!]*)$", "remind me $2 to $1$3"),
        // Why he wants it, and the remark in front of an exact order.
        (r"^((?:turn|stop|pause|open|close|mute|skip|shut|put|set|make|go|mach|stell|schalt|öffne|schließ|stopp|halt|sei|geh|dreh)\b.+), (?:man|bro|bruh|dude|mate|buddy|digga|diggi|alter|junge|ey)([.!?]*)$", "$1$2"),
        (r"^(?:it['’]?s|it is|es ist|hier ist es) [^,]{3,60}, (?:(?:so|and|also|und) )?(?:(?:could you|can you|please|maybe|kannst du|bitte) )*((?:turn|set|put|stelle?|mache?|drehe?) .+ (?:to|auf) .+)$", "$1"),
        // As one talks at the keyboard.
        (r"^(?:yo|ey|ayo),? (turn|play|open|close|put|pause|stop|mute|skip|set|mach|spiel|dreh)\b", "$1"),
        (r"^(?:throw|toss) on (?:some )?(?:music|tunes|songs|beats)([.!]*)$|^(?:throw|toss) some (?:music|tunes|songs|beats) on([.!]*)$", "play some music$1$2"),
        (r"^shoot (\S+) a (?:text|message) (?:saying|that) (.+)$", "text $1 that $2"),
        (r"^hit up (\S+) and tell (?:him|her|them) (.+)$", "text $1 that $2"),
        (r"^(?:drop|throw) (?:me )?a timer(?: on)? for (\d{1,3}|five|ten|fifteen|twenty|thirty)([.!]*)$", "set a timer for $1 minutes$2"),
        (r"^(?:turn|bump|crank) (?:it|that|this) (up|down) a notch([.!]*)$", "turn it $1 a bit$2"),
        (r"^crank (?:it|this|that) (?:all the way )?up(?: to eleven)?([.!]*)$", "turn it way up$1"),
        (r"\bmy (?:pc|computer) lagging\b|^the (?:pc|computer)['’]s lagging\b", "my PC is lagging"),
    ];
    static READ: LazyLock<(regex::RegexSet, Vec<Regex>)> = LazyLock::new(|| {
        let all: Vec<String> = ROWS.iter().map(|(said, _)| format!("(?i){said}")).collect();
        (crate::pattern::all_of(&all), all.iter().map(|said| crate::pattern::re(said)).collect())
    });
    if let Some(order) = without_its_reason(text.trim()) {
        return Some(order);
    }
    // ("Hau Discord weg", "kick Steam raus": only what can be closed. "Schmeiß den Müll raus" is none of his.)
    static THROWN_OUT: LazyLock<Regex> = LazyLock::new(|| crate::pattern::re(r"(?i)^(?:hau|kick|schmeiß)(?: mal)? (?P<it>(?:(?:den|das|die) )?(?P<name>\S+(?: \S+)?)) (?:weg|raus|zu)(?P<end>[.!]*)$"));
    if let Some(c) = THROWN_OUT.captures(text.trim()).filter(|c| matches!(c["name"].to_lowercase().as_str(), "fenster" | "tab" | "timer") || crate::intents::known_app(&c["name"])) {
        return Some(format!("schließ {}{}", &c["it"], &c["end"]));
    }
    let row = READ.0.matches(text.trim()).iter().next()?;
    let plain = READ.1[row].replace(text.trim(), ROWS[row].1).into_owned();
    (plain != text.trim()).then_some(plain)
}

/// "Am 15. um 10 Uhr": of this month, or of the next once that day is over. (The day was read as the hour.)
fn in_which_month(text: &str) -> Option<String> {
    use chrono::Datelike;
    static DAY: LazyLock<Regex> = LazyLock::new(|| crate::pattern::re(r"(?i)\b((?:bis )?(?:am|zum|vom)) (\d{1,2})\.( (?:um|ab|gegen|an|ans|den|die|das|ein|eine|einen|einem|mit|nach|vor|zu|daran|dass)\b|$)"));
    const MONTHS: [&str; 12] = ["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"];
    let (c, today) = (DAY.captures(text)?, chrono::Local::now().date_naive());
    let day: u32 = c[2].parse().ok().filter(|day| (1..=31).contains(day))?;
    let on = (0..12).filter_map(|ahead| today.with_day(1)?.checked_add_months(chrono::Months::new(ahead))?.with_day(day)).find(|on| *on >= today)?;
    Some(DAY.replace(text, format!("$1 $2. {}$3", MONTHS[on.month0() as usize])).into_owned())
}

/// What is not to happen, however it is said: "don't clean up my desktop", "don't open Discord and Spotify", "lösch den
/// Wecker nicht", "Musik nicht ausmachen", "starte keinen Timer". (The rules that knew the order behind it carried it out.)
pub(crate) fn held_off(text: &str) -> bool {
    static ENGLISH: LazyLock<Regex> = LazyLock::new(|| {
        crate::pattern::re(concat!(
            r"(?i)^(?:(?:please|jai|jay|hey|no|nope|wait|ok(?:ay)?)[,. ]+)*(?:don['’]?t|do not|never) (?:ever |you dare )?(?:(?P<sure>(?:clean|tidy|scan|sweep|clear|cancel|delete|remove|erase|empty|uninstall|reset|disable|enable|disconnect|turn|switch|take|skip|leave)\b",
            r"|mute (?:my|the) (?:mic|microphone)\b|(?:add|put) .+ (?:timer|queue|list)\b|lock .+ after\b|show(?: me)? my (?:screen|desktop)$|read(?: me)?(?: out)? (?:my|the)\b|(?:stop|move|make|change|shift) .*\balarms?\b|set .*\balarms?\b.*\b(?:later|earlier|forward|back)\b)",
            r"|(?:close|quit|open|start|launch|run|mute|unmute|stop|pause|play|move|lower|raise|set|put|make|read|minimi[sz]e|maximi[sz]e)\b)"
        ))
    });
    // (Said of another time, of always or beside what is wanted instead, it is a wish that the rules know.)
    static OTHERWISE: LazyLock<Regex> = LazyLock::new(|| {
        crate::pattern::re(r"(?i)\b(?:when|whenever|while|if|until|till|unless|again|any ?more|next time|(?:at|on) start\w*|automatically|messages for|but|instead|make me|wenn|sobald|solange|bis|falls|mehr|aber|sondern|stattdessen|so|zu)\b")
    });
    const GERMAN: &str = r"(?i)^(?:(?:bitte|nein|jai|jay|halt)[,. ]+)*";
    // "Discord nicht schließen", "nicht den Wecker löschen".
    static BEHIND: LazyLock<Regex> = LazyLock::new(|| {
        crate::pattern::re(&format!(
            "{GERMAN}{}",
            r"(?:\S+ ){0,6}?nicht (?:\S+ ){0,4}?(?:schlie(?:ß|ss)en|(?:zu|aus|an|auf)machen|(?:aus|ab|ein|an)schalten|stumm ?schalten|löschen|entfernen|stoppen|anhalten|pausieren|beenden|abbrechen|(?:neu ?)?starten|öffnen|ändern|anrufen|(?:ab)?spielen|sperren|(?:he)?runterfahren|verschieben|minimieren|(?:ab)?(?:senden|schicken)|vorlesen|überspringen)[.!]*$"
        ))
    });
    // "Lösch den Wecker nicht", "mach nicht die Musik aus", "ruf Mama nicht an", "starte keinen Timer".
    static FRONT: LazyLock<Regex> = LazyLock::new(|| {
        crate::pattern::re(&format!(
            "{GERMAN}{}",
            r"(?:(?:schlie(?:ß|ss)|mach|stell|dreh|lösch|schalt|stopp|spiel|start|ruf|pausier|sperr|fahr|schick|brich|brech|lies|les|überspring)e?|öffne|entferne?|beende|sende) (?:(?:\S+ ){0,5}?nicht(?: \S+){0,4}|kein(?:e[nmrs]?)? (?:timer|wecker|alarm|anruf|nachricht|programm|spiel|video|lied|song)\S*(?: \S+){0,2})[.!]*$"
        ))
    });
    // ("Ich kann Discord nicht schließen", "ruf mich nicht an", "vergiss nicht …".)
    static TOLD: LazyLock<Regex> = LazyLock::new(|| {
        crate::pattern::re(r"(?i)\b(?:kann|kannst|könnte|könntest|konnte|will|willst|wollte|möchte|soll|sollte|sollst|muss|musst|darf|darfst|warum|wieso|weshalb|ich|mich|du|dich|wir|man|er|hat|habe|hast|ist|war|wird|wurde|lässt|lassen|sich|geht|dass|damit|vergiss|vergesse|denke?|erinnere?)\b")
    });
    // ("Mach die Musik aus, nicht den Fernseher" is an order, and "Spiel Nicht von dieser Welt" a song's name.)
    static LEADS: LazyLock<Regex> = LazyLock::new(|| crate::pattern::re(GERMAN));
    static ASIDE: LazyLock<Regex> = LazyLock::new(|| crate::pattern::re(r"(?i)^[^,]+, *(?:(?:aber|und|nur|bitte) )*nicht "));
    static TITLE: LazyLock<Regex> = LazyLock::new(|| crate::pattern::re(r"(?i)^spiele? nicht (\p{L}+) \S"));
    // ("Du musst das Licht nicht ausmachen", "you don't have to close Discord".)
    static NO_NEED: LazyLock<Regex> = LazyLock::new(|| {
        crate::pattern::re(concat!(
            r"(?i)^(?:(?:please|bitte|jai|jay|no|nein)[,. ]+)*(?:(?:du (?:musst|brauchst)|(?:\S+ ){1,3}(?:musst|brauchst) du) (?:\S+ ){0,6}?nicht (?:\S+ ){0,3}?",
            r"(?:schlie(?:ß|ss)en|(?:zu|aus|an|auf)machen|(?:aus|ab|ein|an)schalten|stumm ?schalten|löschen|stoppen|anhalten|pausieren|beenden|starten|öffnen|anrufen|spielen|sperren|(?:he)?runterfahren)",
            r"|you (?:(?:don['’]?t|do not) (?:have|need) to|needn['’]?t) (?P<order>[^,;.]+))[.!]*$"
        ))
    });
    const DONE: [&str; 20] = ["turn", "switch", "close", "open", "mute", "unmute", "stop", "pause", "play", "lock", "shut", "cancel", "delete", "set", "start", "move", "minimize", "maximize", "restart", "quit"];
    if NO_NEED.captures(text).is_some_and(|c| c.name("order").is_none_or(|order| DONE.contains(&order.as_str().split(' ').next().unwrap_or_default().to_lowercase().as_str()))) {
        return true;
    }
    let lower = text.to_lowercase();
    if text.len() > 110 || !["don", "do not", "never", "nicht", "kein"].iter().any(|no| lower.contains(no)) || text.trim_end().ends_with('?') || OTHERWISE.is_match(text) {
        return false;
    }
    let bare = LEADS.replace(&lower, "");
    let title = TITLE.captures(&bare).is_some_and(|c| !["das", "den", "die", "dieses", "diesen", "diese", "mein", "meine", "meinen", "weiter", "ab", "jetzt", "immer", "noch", "musik", "gleich", "sofort"].contains(&&c[1]));
    if title && !BEHIND.is_match(text) || ASIDE.is_match(&bare) {
        return false;
    }
    let denied = match ENGLISH.captures(text) {
        Some(c) => {
            let more = further(&text[c.get(0).map_or(0, |all| all.end())..]);
            !goes_on(text) && (c.name("sure").is_some() || !more.is_empty())
        }
        None => (BEHIND.is_match(text) || FRONT.is_match(text)) && !TOLD.is_match(text) && !goes_on(text),
    };
    denied && !crate::system_power::calls_off_plan(text) && !crate::workshop::would_answer(text) && !crate::ask_first::would_answer(text)
}

/// "Close Discord, not Spotify", "cancel the timer but not the alarm", "open Spotify instead of Discord", "delete the alarm
/// but keep the timer": what is to stay as it is falls away. ("Close all apps but keep Discord open": all of them except that.)
fn but_not(text: &str) -> Option<String> {
    static BUT: LazyLock<Regex> = LazyLock::new(|| {
        crate::pattern::re(concat!(
            r"(?i)^(?P<order>(?:(?:please|jai|jay|hey|bitte)[, ]+)*(?:close|quit|hide|cancel|delete|remove|stop|pause|mute|unmute|open|start|launch|play|show|(?:turn|switch|power) (?:on|off|up|down)|shut (?:off|down)|schlie(?:ß|ss)e?|öffne|starte?|lösche?|entferne?|stoppe?|pausiere?|spiele?|zeige?) .+?|(?:(?:please|jai|jay|hey|bitte)[, ]+)*(?:(?:turn|switch) (?:everything|it all|all of it) (?:on|off)|(?:mache?|schalte?|stelle?|drehe?) .+? (?:aus|an|ein|ab|zu|auf|leiser|lauter|heller|dunkler)))",
            r"(?:, *(?:(?:and|but|und|aber|nur) )?(?:not|nicht) |(?P<run> (?:and|but|und|aber) (?:not|nicht) )| (?:instead of|rather than|anstatt|anstelle von|statt) |(?:, *| )but (?P<stays>keep|leave) )(?P<rest>.+?)[.!]*$"
        ))
    });
    static BARE: LazyLock<Regex> = LazyLock::new(|| crate::pattern::re(r"(?i)^(?P<order>(?:close|quit|hide|mute|unmute|open|start|launch) (?:\S+ ){0,2}?\S+) not (?P<rest>(?:the |my )?\S+(?: \S+)?)[.!]*$"));
    static ALL: LazyLock<Regex> = LazyLock::new(|| crate::pattern::re(r"(?i)\b(?:all|every|everything|both|alle[ns]?|beide)\b"));
    static LEFT: LazyLock<Regex> = LazyLock::new(|| crate::pattern::re(r"(?i)^(?P<what>.+?) (?:open|on|running|playing|up|alone|there|unmuted)$"));
    // ("Not yet", "not too loud", "not on Mondays", "not before ten": how or when, and nothing beside it.)
    static HOW: LazyLock<Regex> = LazyLock::new(|| {
        crate::pattern::re(r"(?i)^(?:yet|now|today|tonight|tomorrow|until|till|before|after|when|while|if|for|at|by|too|so|that|as|very|on \w+days?|in|just|only|jetzt|heute|morgen|bis|vor|nach|wenn|um|zu|so|sehr|nur|ganz|loud\w*|laut)\b")
    });
    static ALARM: LazyLock<Regex> = LazyLock::new(|| crate::pattern::re(r"(?i)\b(?:alarms?|wecker)\b"));
    static OTHER: LazyLock<Regex> = LazyLock::new(|| crate::pattern::re(r"(?i)\b(?:timers?|reminders?|countdown|stopwatch|music|erinnerung(?:en)?|stoppuhr|musik)\b"));
    let c = BUT.captures(text.trim()).or_else(|| BARE.captures(text.trim()))?;
    let (order, rest) = (c["order"].trim_end_matches(',').to_string(), &c["rest"]);
    // ("Close Discord instead of Spotify and play music": the order behind it counts.)
    static ON: LazyLock<Regex> = LazyLock::new(|| crate::pattern::re(r"(?i),? (?:and|then|und|dann) (?:then |dann )?"));
    let (rest, then) = ON.find_iter(rest).find(|on| begins_an_order(&rest[on.end()..])).map_or((rest, String::new()), |on| (&rest[..on.start()], format!(" and {}", &rest[on.end()..])));
    // ("Cancel the timer, not the pizza one": which one goes is not said. "Play Gone but Not Forgotten" is one title.)
    static KIND: LazyLock<Regex> = LazyLock::new(|| crate::pattern::re(r"(?i)^(?:(?:please|jai|jay|hey|bitte)[, ]+)*(?:(?:turn|switch|power|shut) (?:on|off|down) |\S+ )(?:the|my|a|den|die|das|meinen|meine) (\S+)$"));
    let same = KIND.captures(&order).is_some_and(|kind| rest.to_lowercase().split(' ').next_back().is_some_and(|last| matches!(last, "one" | "ones") || last == kind[1].to_lowercase()));
    static SOME: LazyLock<Regex> = LazyLock::new(|| crate::pattern::re(r"(?i)^(?:play|spiele?) (?:(?:some|any|me|a bit of|etwas|ein bisschen) )*(?:music|songs?|something|anything|musik|lieder|was|etwas)$"));
    // ("Delete the reminder, not the one about milk", "open Discord, no, not Discord, Spotify": what goes is not said either.)
    static ONE: LazyLock<Regex> = LazyLock::new(|| crate::pattern::re(r"(?i)^(?:the|that|this) ones?\b|^(?:den|die|das) (?:einen?|mit|vom|von|über|um|für)\b"));
    let open = !ALL.is_match(&order) && ONE.is_match(rest) || [", no", ", nein"].iter().any(|no| order.to_lowercase().ends_with(no));
    if same || open || c.name("run").is_some() && ["play ", "spiel"].iter().any(|play| order.to_lowercase().starts_with(play)) && !rest.starts_with("on ") && !SOME.is_match(&order) {
        return None;
    }
    let stays = c.name("stays").is_some();
    let left = LEFT.captures(rest).map(|left| left["what"].to_string());
    // (Which of his alarms stays is read with them: `smart_alarm`.)
    // ("Play Gone but Not Forgotten": a song he has.)
    let song = ["play ", "spiel ", "spiele "].iter().find_map(|lead| crate::intents::normalize_phrase(text).strip_prefix(lead).map(str::to_string)).is_some_and(|name| crate::music::called(&name).is_some());
    if text.len() > 140 || HOW.is_match(rest) || ALARM.is_match(&order) && !OTHER.is_match(rest) || begins_an_order(rest) || song {
        return None;
    }
    if ALL.is_match(&order) {
        return Some(format!("{order} except {}{then}", if stays { left? } else { rest.to_string() }));
    }
    (!stays || left.is_some() || OTHER.is_match(rest)).then(|| order + &then)
}

/// Commands as the recogniser mishears them (2026-11-07 verifier, matrix F: stock voices said
/// them, Whisper wrote "JAI Mude", "Java's Pulse", "monitor too", "start stop watch", "is
/// anything mutant", "Tugglespan mode", "was playing"). Whole commands and fixed pairs only,
/// none of them a sentence anyone means as it is written.
fn misheard(text: &str) -> Option<String> {
    let said = text.trim().trim_start_matches('\u{feff}').trim_end_matches(['.', '!', '?']).trim_end();
    let whole = match said.to_lowercase().as_str() {
        "mude" | "mewed" | "mewt" | "moot" => Some("mute"),
        "pulse" | "poles" | "paws" => Some("pause"),
        "was playing" => Some("what's playing"),
        "was open" | "watts open" | "what's opened" => Some("what's open"),
        "watts playing" => Some("what's playing"),
        _ => None,
    };
    if let Some(command) = whole {
        return Some(command.to_string());
    }
    static PAIRS: LazyLock<Vec<(Regex, &'static str)>> = LazyLock::new(|| {
        [
            (r"(?i)\b(monitor|screen|display)\s+(?:too|to)$", "$1 two"),
            // ("Text Max, happy new year": one message, and no "happy new year" to him.)
            (
                r"(?i)^((?:please\s+|bitte\s+)?(?:text|message|whatsapp|tell|schreibe?|sage?)\s+(?:(?:my|meine[rmn]?)\s+)?\p{L}+),\s+((?:happy|merry|good\s+(?:morning|night|luck|evening)|see\s+you|sorry|i['’]?(?:m|ll|ve|d)|i|we['’]?(?:re|ll|ve)|we|it['’]?s|he['’]?s|she['’]?s|dinner|lunch|frohes|guten?|alles\s+gute|viel|ich|wir|das\s+essen)\s.+)$",
                "$1 $2",
            ),
            (r"(?i)^((?:text|message|send|write)\s+\S.*?\S),?\s+(?:on|at)\s+the\s+stroke\s+of\s+(midnight|noon)$", "$1 at $2"),
            (r"(?i)^(rufe?)\s+(.+?)\s+(morgen(?:\s+(?:früh|abend|nachmittag|mittag|vormittag))?|heute\s+(?:abend|nachmittag|mittag|nacht)|am\s+\w+tag|später|nachher)\s+an$", "$1 $3 $2 an"),
            // "Füge einen Termin hinzu" heard as "Flüge einen …" (only before an article: "Flüge
            // nach Berlin" stays the flights).
            (r"(?i)^flüge\s+(einen|ein|eine)\s+", "füge $1 "),
            (r"(?i)\bstop\s+watch\b", "stopwatch"),
            (r"(?i)\bparty\s+(?:diricks|derricks|leerics|lyrix|larrics)\b", "party lyrics"),
            (r"(?i)\bsystems\s+status\b", "system status"),
            (r"(?i)^(is|are)\s+(.{1,30}?)\s+mutant$", "$1 $2 muted"),
            (r"(?i)\b(?:tuggle|tugle)[\s-]?span\b|\btoggle-span\b", "toggle span"),
            // A verb cut off by a full stop from what it stops ("Jay. Stop. Spanning.", a British
            // voice, 2026-12-12): one order, not two sentences. (Only where it ends there, and with
            // a vowel before the -ing: "Stop. Something is wrong." and "Stop. Sing me a song." are two.)
            (r"(?i)^(stop|start|end|quit)\.\s+(\w*[aeiouy]\w*ing)$", "$1 $2"),
            (r"(?i)^(stop|start|end|quit)\s+panning\b", "$1 spanning"),
            (r"(?i)^(save|load)\s+(this|the|my)\s+mix(?:'s|er's|\s+his|\s+is)\s+", "$1 $2 mix as "),
            (r"(?i)\bmonitons?\b", "monitors"),
            // "JAI, close the Earth, you." in an American voice (2026-11-26): "closely earth you".
            (r"(?i)^closely\s+(earth|world|planet|board|radar|mixer|core)\b", "close the $1"),
            (r"(?i)\b(?:five\s+ocks|fire\s+fox)\b", "Firefox"),
            // "Set Discord to eighty percent" heard as "said Discord the 80%" and "said this
            // called the 80%" (only there: "what's this called?" stays a question).
            (r"(?i)^(?:set|said)\s+this\s+(?:called|cord|chord)\s+(?:the|to|at)\s+(\d{1,3})\s*(?:%|percent|prozent)$", "set discord to $1 %"),
            (r"(?i)^said\s+(.+?)\s+(?:the|to|at)\s+(\d{1,3})\s*(?:%|percent|prozent)$", "set $1 to $2 %"),
            // "What's 5 plus 5" (nine times that week, 2026-12-15).
            (r"(?i)^was(?:\s+at)?\s+(\d+(?:[.,]\d+)?\s*(?:plus|minus|times|divided by|[-+*/x])\s*\d)", "what's $1"),
            (r"(?i)\bwake\s+world\b", "wake word"),
            // "Set a timer" (New Year's Eve 2026: "Jay said a timer.").
            (r"(?i)^(?:said|sat)\s+((?:the\s+)?volume\b|(?:an?|the|my)\s+(?:[\w-]+\s+){0,3}(?:timer|alarm|reminder|countdown)\b)", "set $1"),
            // "No subtitles" is no "No, …" before an order: it switched them on.
            (
                concat!(
                    r"(?i)^(?:no|keine?n?)(?:\s+more)?\s+(shuffle|repeat|subtitles?|captions?|(?:party\s+)?lyrics|voice\s+lock|guest\s+mode|(?:hand\s+)?gestures|hand\s+control",
                    r"|dark\s+mode|night\s+light|dictation|visuali[sz]er|screen\s?saver|full\s?screen|fireworks|stand\s?by|sleep\s+mode|sleep|untertitel",
                    r"|(?:quiet|night|focus)\s+mode|do\s+not\s+disturb)(?:,?\s+(?:please|now|any\s?more|mehr|bitte))*$"
                ),
                "turn off $1",
            ),
            (r"(?i)^(?:no|keine)(?:\s+more)?\s+(?:music|musik)(?:,?\s+(?:please|now|any\s?more|mehr|bitte))*$", "stop the music"),
            (r"(?i)^(?:no|keine)(?:\s+more)?\s+(?:music|musik)\s+(?:on|auf)\s+(?:the|dem)\s+(?:tv|fernseher)(?:,?\s+(?:please|now|mehr|bitte))*$", "stop the music on the TV"),
            (r"(?i)^(?:no|kein(?:en)?)(?:\s+more)?\s+(?:sound|volume|audio|ton)\s+(?:on|from|auf)\s+(?:the|dem)\s+(?:tv|television|fernseher)(?:,?\s+(?:please|now|mehr|bitte))*$", "mute the TV"),
            (r"(?i)^(?:no|kein(?:en)?)(?:\s+more)?\s+countdown(?:,?\s+(?:please|now|mehr|bitte))*$", "close the countdown"),
            (r"(?i)^(?:no|kein(?:en)?)(?:\s+more)?\s+countdown\s+(?:on|auf)\s+(?:the|dem)\s+(?:tv|television|fernseher)(?:,?\s+(?:please|now|mehr|bitte))*$", "take the countdown off the TV"),
            (r"(?i)^(?:no|kein(?:en)?)(?:\s+more)?\s+timer(?:,?\s+(?:please|now|mehr|bitte))*$", "delete the timer"),
            (r"(?i)^(?:no|keine)(?:\s+more)?\s+widgets(?:,?\s+(?:please|now|any\s?more|mehr|bitte))*$", "hide the widgets"),
            (r"(?i)^(?:no|keine)(?:\s+more)?\s+(?:clock|uhr)(?:,?\s+(?:please|now|any\s?more|mehr|bitte))*$", "hide the clock"),
            (r"(?i)^(?:no|kein)(?:\s+more)?\s+(?:[\w-]+\s+){1,3}theme(?:,?\s+(?:please|now|any\s?more|mehr|bitte))*$", "default theme"),
            (r"(?i)^no\s+mute(?:,?\s+(?:please|now))*$", "unmute"),
            (r"(?i)^keine\s+gesten(?:\s+(?:mehr|bitte))*$", "turn off the gestures"),
            (r"(?i)^(?:no(?:\s+more)?|stop\s+the)\s+shuffling$", "turn off shuffle"),
            (r"(?i)^no(?:\s+more)?\s+(news|headlines|weather)(?:,?\s+(?:please|now|today))*$", "stop reading the $1"),
            // "Remind me at five, no, at six", "wake me at seven actually eight", "in an hour, make that two".
            (r"(?i)^(?:no|don['’]?t\s+set\s+an?)\s+alarm\s+(?:at|for)\s+\S+(?:\s+(?:am|pm|o['’]?clock))?,?\s+(?:but\s+)?make\s+(?:it|that)\s+(.+)$", "set an alarm for $1"),
            (
                concat!(
                    r"(?i)\b(at|for|um|auf)\s+(?:(?:half|quarter)\s+(?:past|to)\s+)?(?:\d{1,2}(?::\d\d)?|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|fifteen|twenty|thirty|eins|zwei|drei|vier|fünf|sechs|sieben|acht|neun|zehn|elf|zwölf)(?:\s*(?:am|pm|o['’]?clock|uhr))?",
                    r",?\s+(?:(?:oh|ach|sorry|wait),?\s+)?(?:no|nope|nein|nee|actually|i\s+mean|or\s+rather|make\s+(?:that|it)|sorry|besser|lieber)(?:,?\s+(?:sorry|wait|make\s+(?:that|it)|at|for|um|auf))*,?\s+",
                    r"((?:(?:half|quarter)\s+(?:past|to)\s+)?(?:\d{1,2}(?::\d\d)?|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|fifteen|twenty|thirty|eins|zwei|drei|vier|fünf|sechs|sieben|acht|neun|zehn|elf|zwölf)\b)"
                ),
                "$1 $2",
            ),
            (r"(?i)\bin\s+(?:an?|one)\s+(hour|minute|day|week),?\s+(?:(?:no|actually|sorry),?\s+)?(?:make\s+(?:that|it)|i\s+mean|no|actually)\s+(two|three|four|five|six|ten|\d+)(?:\s+(?:hours|minutes|days|weeks))?\b", "in $2 ${1}s"),
            // "Öffne nicht nur Discord, sondern auch Spotify": both.
            (r"(?i)^(\S+)\s+nicht\s+nur\s+(.+?),?\s+sondern\s+auch\s+(.+)$", "$1 $2 und $3"),
            (r"(?i)^(\S+)\s+not\s+(?:only|just)\s+(.+?),?\s+but\s+also\s+(.+)$", "$1 $2 and $3"),
            // "Nicht Discord, sondern Spotify öffnen", "don't open Discord but open Spotify".
            (r"(?i)^nicht\s+.+?,?\s+sondern\s+(.+)$", "$1"),
            (r"(?i)^((?:(?:schlie(?:ß|ss)|mach|stell|dreh|lösch|schalt|start|ruf|spiel|pausier|sperr|schick|zeig|setz|stopp|such|weck)e?|öffne|entferne?|beende)\s+(?:.+?\s+)?)nicht\s+.+?,?\s+sondern\s+(.+)$", "$1$2"),
            (r"(?i)^(?:don['’]?t|do\s+not)\s+\w+\s+.+?,?\s+but\s+(?:rather\s+|instead\s+)?((?:open|close|play|start|stop|pause|mute|unmute|show|hide|turn|switch|set|put)\s+.+)$", "$1"),
            // "Don't close Discord, just minimize it", "don't shut down, just turn off the TV".
            (r"(?i)^(?:don['’]?t|do\s+not)\s+(?:close|quit|stop|mute|kill|(?:turn|switch|shut)\s+(?:off|down))\s+([^,]+?),?\s+(?:just|only)\s+(minimi[sz]e|hide|pause|mute|lower|lock)\s+(?:it|them)$", "$2 $1"),
            (r"(?i)^(?:don['’]?t|do\s+not)\s+[^,.]{3,40},?\s+just\s+((?:turn|switch|close|open|pause|mute|lock|minimi[sz]e|put|play|hide|stop)\s+.+)$", "$1"),
            // "Don't make it so loud." And two sentences of which the first says what not to do: "don't close Discord. Close Spotify."
            (r"(?i)^(?:don['’]?t|do\s+not)\s+(?:make|play|turn|put)\s+(?:(?:it|that|the\s+music|music)\s+)?(?:up\s+)?so\s+loud$", "turn the music down"),
            (r"(?i)^((?:don['’]?t|do\s+not)\s+[^.!?]{3,50})[.!]\s+([^.!?]{3,60})$", "$1, $2"),
            // ("No, don't turn off the TV, turn off the lights": two clauses, and the first word is none.)
            (r"(?i)^(?:no|nope|wait|nein)\s*[,.]\s*((?:don['’]?t|do\s+not)\s.+)$", "$1"),
            (r"(?i)^(?:spiele?|mache?)(?:\s+(?:die\s+musik|es|das|sie))?\s+(?:doch\s+|bitte\s+)?nicht\s+so\s+laut$", "mach die Musik leiser"),
            (r"(?i)^(?:spiele?|mache?)(?:\s+(?:die\s+musik|es|das|sie))?\s+(?:doch\s+|bitte\s+)?nicht\s+so\s+leise$", "mach die Musik lauter"),
            // His own orders of 2026-12-23: "learn my face", "open your camera", "close yourself".
            (r"(?i)^(learn|remember|memori[sz]e|save|forget)\s+my\s+(?:faith|phase|fate|faze)$", "$1 my face"),
            (r"(?i)^(open|close|show|show\s+me|hide|start|stop|use|turn\s+on|turn\s+off)\s+(your|the|my)\s+(?:cancer|cameron|camry|camaro)$", "$1 $2 camera"),
            (r"(?i)^((?:.*\b(?:please|you|now|and|okay)\s+)?)(?:cross|crawls?|clothes?|claws|clause)\s+your\s?self$", "${1}close yourself"),
        ]
        .into_iter()
        .map(|(pattern, with)| (Regex::new(pattern).expect("misheard pair"), with))
        .collect()
    });
    let mut fixed = said.to_string();
    for (pattern, with) in PAIRS.iter() {
        fixed = pattern.replace_all(&fixed, *with).into_owned();
    }
    (fixed != said).then_some(fixed)
}

/// "OpenKitty" (2026-12-22, it opened ChatGPT): the verb and an app here, written as one word.
fn glued_to_an_app(text: &str) -> Option<String> {
    static GLUED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(Open|Start|Launch|Close)([A-Z][a-z]\w+)\b(.*)$").expect("a verb glued to a name"));
    let c = GLUED.captures(text.trim())?;
    let known = |name: &str| crate::apps::find_spec(name).is_some() || crate::appindex::is_known(name);
    (known(&c[2]) && !known(&format!("{}{}", &c[1], &c[2]))).then(|| format!("{} {}{}", &c[1], &c[2], &c[3]))
}

/// What follows his name, as an order: with "JAI" heard as the subject the recogniser writes
/// the order as a report ("JAI opened the mixer", "JAI stops spanning", "JAI saved
/// this mix as gaming"). Only verbs he takes orders with, only the first word, and only when
/// something follows it. (The wake word calls this for what comes after his name.)
pub fn imperative_after_name(command: &str) -> String {
    const VERBS: &[(&str, &str)] = &[
        ("opened", "open"), ("opens", "open"), ("closed", "close"), ("closes", "close"), ("saved", "save"), ("saves", "save"),
        ("loaded", "load"), ("loads", "load"), ("stopped", "stop"), ("stops", "stop"), ("started", "start"), ("starts", "start"),
        ("muted", "mute"), ("mutes", "mute"), ("unmuted", "unmute"), ("unmutes", "unmute"), ("showed", "show"), ("shows", "show"),
        ("hid", "hide"), ("hides", "hide"), ("moved", "move"), ("moves", "move"), ("turned", "turn"), ("turns", "turn"),
        ("switched", "switch"), ("switches", "switch"), ("toggled", "toggle"), ("toggles", "toggle"), ("paused", "pause"),
        ("pauses", "pause"), ("lowered", "lower"), ("lowers", "lower"), ("raised", "raise"), ("raises", "raise"), ("removed", "remove"),
        ("removes", "remove"), ("added", "add"), ("adds", "add"), ("sets", "set"), ("minimized", "minimize"), ("minimizes", "minimize"),
        ("maximized", "maximize"), ("maximizes", "maximize"), ("cleared", "clear"), ("clears", "clear"), ("faded", "fade"), ("fades", "fade"),
        ("skipped", "skip"), ("skips", "skip"), ("resumed", "resume"), ("resumes", "resume"), ("spans", "span"), ("spanned", "span"),
        // (Not "played", "made", "woke", "copied" or "locked": "Jay, I played football today" and
        // the like are told, not ordered.)
        ("liked", "like"), ("likes", "like"), ("plays", "play"), ("activated", "activate"), ("activates", "activate"),
        ("enabled", "enable"), ("enables", "enable"), ("disabled", "disable"), ("disables", "disable"), ("makes", "make"),
        ("deleted", "delete"), ("deletes", "delete"), ("renamed", "rename"), ("renames", "rename"), ("printed", "print"), ("prints", "print"),
        ("zipped", "zip"), ("zips", "zip"), ("copies", "copy"), ("locks", "lock"), ("fixed", "fix"), ("fixes", "fix"),
        ("translated", "translate"), ("translates", "translate"), ("plotted", "plot"), ("plots", "plot"), ("wakes", "wake"),
        ("öffnet", "öffne"), ("schließt", "schließe"), ("schliesst", "schliesse"), ("zeigt", "zeig"), ("startet", "starte"),
        ("connects", "connect"), ("connected", "connect"), ("finds", "find"), ("creates", "create"),
        ("stoppt", "stopp"), ("beendet", "beende"),
    ];
    let trimmed = command.trim_start();
    let Some((first, rest)) = trimmed.split_once(char::is_whitespace) else {
        return command.to_string();
    };
    let bare = first.trim_end_matches([',', '.', '!', '?', ';', ':']);
    let lower = bare.to_lowercase();
    // ("Played Dr. Stein" got no answer on 2026-12-27: before a song he knows it is an order too.)
    let song = (lower == "played" && crate::music_memory::known_song(rest, None).is_some()).then_some(&("played", "play"));
    match song.or_else(|| VERBS.iter().find(|(said, _)| *said == lower)) {
        Some((_, verb)) if !rest.trim().is_empty() => {
            let mut letters = verb.chars();
            let verb: String = if bare.chars().next().is_some_and(char::is_uppercase) {
                letters.next().map_or(String::new(), |c| c.to_uppercase().chain(letters).collect())
            } else {
                verb.to_string()
            };
            format!("{verb} {}", rest.trim_start())
        }
        _ => command.to_string(),
    }
}

/// Sir's sentence with JAI's domain words spelt right (unchanged when nothing needed fixing).
pub fn normalize_user_input_typos(text: &str) -> String {
    // ("A timer for for minutes" is four of them, before the second "for" goes as a stutter.)
    static FOUR: LazyLock<Regex> = LazyLock::new(|| crate::pattern::re(r"(?i)\b(timer|alarm|reminder) for for (minutes|hours)\b"));
    if FOUR.is_match(text) {
        return normalize_user_input_typos(&FOUR.replace(text, "$1 for four $2"));
    }
    // "Open Ch-Chrome, uh, I mean Firefox" is "Open Firefox": said once, as finally meant.
    if let Some(meant) = crate::speech_repair::repaired(text) {
        return normalize_user_input_typos(&meant);
    }
    if let Some(plain) = as_he_would_write_it(text) {
        return normalize_user_input_typos(&plain);
    }
    if let Some(dated) = in_which_month(text) {
        return normalize_user_input_typos(&dated);
    }
    // ("Never mind the weather, play music": the order behind it counts.)
    static LET_GO: LazyLock<Regex> = LazyLock::new(|| {
        crate::pattern::re(r"(?i)^(?:(?:oh|ah|no|nein|ach|okay|ok),? )?(?:never ?mind\b[^,.;!?]{0,30}|(?:forget|scrap|vergiss) (?:about )?(?:it|that|this|es|das)|egal|schon gut)[,.;!]\s*(?:(?:and|just|but|und|aber|then|dann)\s+)?(?P<rest>\S+\s.+)$")
    });
    if let Some(rest) = LET_GO.captures(text).and_then(|c| c.name("rest")).filter(|rest| crate::intents::parse(rest.as_str()).is_some()) {
        return normalize_user_input_typos(rest.as_str());
    }
    if let Some(order) = polite_gerund(text) {
        return normalize_user_input_typos(&order);
    }
    if let Some(whole) = cut_in_two(text) {
        return normalize_user_input_typos(&whole);
    }
    // ("Pause the video but not the music": what is not meant goes along here, since "the video" alone is every player.)
    static VIDEO: LazyLock<Regex> = LazyLock::new(|| crate::pattern::re(r"(?i)^(?:pause|stop) (?:only |just )?the video(?:,? (?:(?:but|and) )?(?:not|keep|leave) (?:the )?music(?: on| playing| running)?)[.!]*$"));
    if VIDEO.is_match(text) {
        return "pause YouTube".into();
    }
    // (The "no" in front goes with the little words, and it was light.)
    static NO_LIGHT: LazyLock<Regex> = LazyLock::new(|| crate::pattern::re(r"(?i)^(?:please,? )?no (light|dark) ?mode(?: please)?[.!]*$"));
    if let Some(c) = NO_LIGHT.captures(text) {
        return format!("turn off {} mode", c[1].to_lowercase());
    }
    // ("I returned Lisa's book": whose it is, is heard in the apostrophe alone.)
    static RETURNED: LazyLock<Regex> = LazyLock::new(|| crate::pattern::re(r"(?i)^i (?:returned|gave back|brought back) (?-i:(\p{Lu}\p{L}+))['’]s (.+?)[.!]*$"));
    if let Some(c) = RETURNED.captures(text) {
        return format!("I gave the {} back to {}", &c[2], &c[1]);
    }
    // ("Mach mir nen Timer", "play Don't Stop Me Now": its "now" belongs to the song.)
    static NEN: LazyLock<Regex> = LazyLock::new(|| crate::pattern::re(r"(?i)(\s)['’]?nen\b"));
    if NEN.is_match(text) {
        return normalize_user_input_typos(&NEN.replace_all(text, "${1}einen"));
    }
    static NOW: LazyLock<Regex> = LazyLock::new(|| crate::pattern::re(r"(?i)^((?:play|put on|spiele?|queue) (?:(?P<a>don['’]?t stop me now)|(?P<b>right here,? right now)|(?P<c>how soon is now)|(?P<d>need you now)|(?P<e>what about now)))[.!?]*$"));
    if let Some(c) = NOW.captures(text) {
        let by = [("a", "Queen"), ("b", "Fatboy Slim"), ("c", "The Smiths"), ("d", "Lady A"), ("e", "Daughtry")].iter().find(|(name, _)| c.name(name).is_some()).map_or("", |(_, by)| by);
        return normalize_user_input_typos(&format!("{} by {by}", &c[1]));
    }
    // ("Was bedeutet Empathie eigentlich?")
    static REALLY: LazyLock<Regex> = LazyLock::new(|| crate::pattern::re(r"(?i)^((?:was|wie|wer|wann|wo|warum|wieso|welche[rsnm]?)\b.*?) eigentlich\b(.*)$"));
    if let Some(c) = REALLY.captures(text) {
        return normalize_user_input_typos(&format!("{}{}", &c[1], &c[2]));
    }
    if held_off(text) {
        return "Don't change anything".into();
    }
    if let Some(order) = but_not(text).filter(|order| order != text) {
        return normalize_user_input_typos(&order);
    }
    if let Some(heard) = told_on(text).or_else(|| misheard(text)).or_else(|| glued_to_an_app(text)) {
        return normalize_user_input_typos(&heard);
    }
    if let Some(order) = asked_politely(text) {
        return order;
    }
    // ("Ten to midnight" is 23:50.)
    if let Some(timed) = crate::plain_english::round_twelve(text) {
        return normalize_user_input_typos(&timed);
    }
    // ("At five p. m." is one word; a feast is the date it falls on.)
    static HALF: LazyLock<Regex> = LazyLock::new(|| crate::pattern::re(r"(?i)\b(\d{1,2}(?::\d\d)?|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|fifteen|thirty|forty[ -]five|o['’]?clock)\s*\b([ap])(?:\.\s?|\s+)m\b\.?"));
    if HALF.is_match(text) {
        const OPENS: &str = " also and then but please play set open remind turn what when where who how is are can could i it the we she he they there that this do add create put show tell stop pause close start make let if after before send write call wake jai ";
        return normalize_user_input_typos(&HALF.replace_all(text, |c: &regex::Captures| {
            // (A stop that also ends the sentence stays: "at 3 p.m. Also play some music".)
            let next = text[c.get(0).map_or(0, |m| m.end())..].trim_start().split(|ch: char| !ch.is_alphabetic()).next().unwrap_or("");
            let ends = c[0].ends_with('.') && next.starts_with(char::is_uppercase) && OPENS.contains(&format!(" {} ", next.to_lowercase()));
            format!("{} {}m{}", &c[1], c[2].to_lowercase(), if ends { "." } else { "" })
        }));
    }
    if let Some(dated) = crate::sums::dated(text, chrono::Local::now().date_naive()) {
        return normalize_user_input_typos(&dated);
    }
    let core = core_homophones(text);
    if core != text.split_whitespace().collect::<Vec<_>>().join(" ") {
        return normalize_user_input_typos(&core);
    }
    let trimmed = text.trim();
    let tokens: Vec<&str> = trimmed.split_whitespace().collect();
    // Code, pasted text and long dictation are left exactly as written.
    if tokens.is_empty() || tokens.len() > 40 || trimmed.contains("```") {
        return text.to_string();
    }
    // (A whole sentence his rules know in other words, before any of them takes a part of it.)
    if (2..=20).contains(&tokens.len()) {
        // (Never without end: a wording that its own row took again read itself until the program fell over.)
        if let Some(known) = crate::plain_english::known(text).filter(|known| crate::plain_english::known(known).is_none_or(|again| crate::plain_english::known(&again).is_none())) {
            return normalize_user_input_typos(&known);
        }
    }
    let whole = tokens.len() <= 2;
    let mut changed = false;
    let words: Vec<String> = tokens
        .iter()
        .map(|t| match fix_token(t, whole) {
            Some(fixed) => {
                changed = true;
                fixed
            }
            None => t.to_string(),
        })
        .collect();
    let joined = if changed { words.join(" ") } else { trimmed.to_string() };
    let repaired = MISSING_NOUN.replace(&joined, "$1 $2$3 event $4 $5 $6").to_string();
    let repaired = repaired.split_whitespace().collect::<Vec<_>>().join(" ");
    if !changed && repaired == trimmed.split_whitespace().collect::<Vec<_>>().join(" ") {
        return text.to_string();
    }
    repaired
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swallowed_and_misheard_words_are_written_out() {
        for (said, meant) in [
            ("on mute Discord", "unmute Discord"),
            ("shut the music of", "turn off the music"),
            ("turn it up too eighty", "turn it up to eighty"),
            ("mach ma lauter", "mach mal lauter"),
            ("erinner mich in ner Stunde an den Müll", "erinner mich in einer Stunde an den Müll"),
            ("mach Nicht stören an", "turn on do not disturb"),
            ("Nicht stören ausschalten", "turn off do not disturb"),
            ("could you mute me in Discord for a second, my mum is calling me", "could you mute me in Discord, my mum is calling me"),
            ("set me a timer for twelve minutes, because I've got a pizza in the oven", "set me a timer for twelve minutes"),
            ("it's so loud in here, turn the volume to thirty percent", "turn the volume to thirty percent"),
        ] {
            assert_eq!(as_he_would_write_it(said).as_deref(), Some(meant), "{said}");
        }
        for own in ["Set an alarm because I have to work at 7", "Open the Since 1990 folder", "Close Discord because Max is annoying then shut down the PC", "Mute me for a minute", "Tab wieder öffnen", "Throw on a jacket", "Remind me to swing by tomorrow", "Play Because the Night", "Bitte nicht stören", "Turn off the music", "Close the tab", "Text Max I can't come because I'm sick", "Mach die Musik an"] {
            assert_eq!(as_he_would_write_it(own), None, "{own}");
        }
        assert!(normalize_user_input_typos("Set a timer for for minutes").contains("four"));
    }

    #[test]
    fn what_is_said_loosely_is_written_out() {
        for (said, meant) in [
            ("shut up man", "shut up"),
            ("shut it bro", "shut up"),
            ("hau das Fenster zu", "schließ das Fenster"),
            ("Turn it off, man", "Turn it off"),
            ("close the window I'm looking at", "close this window"),
            ("mach das Lied weg", "nächstes Lied"),
            ("Knips das Licht im Flur aus", "mach das Licht im Flur aus"),
            ("Hol nen Screenshot vom ganzen Bildschirm", "mach einen Screenshot vom ganzen Bildschirm"),
            ("Wie warm wird's heute", "Wie warm wird es heute"),
            ("How long is the drive to Hamburg and what's the weather there?", "How long is the drive to Hamburg and what's the weather in Hamburg?"),
            ("Setz am Freitag Brot auf die Einkaufsliste", "Setz Brot für Freitag auf die Einkaufsliste"),
        ] {
            assert_eq!(as_he_would_write_it(said).as_deref(), Some(meant), "{said}");
        }
        for own in ["turn off the light I'm pointing at", "stop what you are doing", "close the apps I don't need", "what is the time and what's the weather there", "text Max, I'm late", "beende alles", "schmeiß den Müll raus", "kick Max raus", "zünd den Grill an", "Setz am Freitag Brot und Butter auf die Liste", "play Hey, man"] {
            assert_eq!(as_he_would_write_it(own), None, "{own}");
        }
    }

    #[test]
    fn a_day_of_the_month_gets_its_month() {
        let dated = in_which_month("Erinnere mich am 15. um 10 an den Zahnarzt").unwrap();
        assert!(dated.starts_with("Erinnere mich am 15. ") && dated.ends_with(" um 10 an den Zahnarzt") && dated.split(' ').count() == 10, "{dated}");
        for said in ["Am 3. Advent", "Erinnere mich am 15. Januar um 10", "Platz 3. um acht"] {
            assert_eq!(in_which_month(said), None, "{said}");
        }
    }

    #[test]
    fn a_time_is_put_right_and_a_cut_order_is_one() {
        for (said, meant) in [
            ("Remind me at five, no, at six", "Remind me at six"), ("Wake me at seven actually eight", "Wake me at eight"), ("Remind me at six no seven to feed the dog", "Remind me at seven to feed the dog"), ("Remind me in an hour, make that two", "Remind me in two hours"),
            ("Turn off. The TV.", "Turn off the TV"), ("Open. Discord.", "Open Discord"), ("Close the. Weather.", "Close the Weather"), ("Set a timer. For ten minutes.", "Set a timer for ten minutes"), ("Add milk. To my shopping list.", "Add milk to my shopping list"),
        ] {
            assert_eq!(normalize_user_input_typos(said), meant, "{said}");
        }
        for (said, meant) in [
            ("Don't close Discord, just minimize it", "minimize Discord"), ("Don't turn off the TV just pause it", "pause the TV"), ("Don't shut down, just turn off the TV", "turn off the TV"), ("Don't make it so loud", "turn the music down"),
            ("Don't close Discord. Close Spotify.", "Don't close Discord, Close Spotify"),
        ] {
            assert_eq!(normalize_user_input_typos(said), meant, "{said}");
        }
        for two in ["Mute. The music is loud.", "Close. Thanks.", "Open Discord. Close Spotify.", "Play music. In ten minutes stop it.", "Stop. In the name of love.", "What is the time. The party starts."] {
            assert_eq!(cut_in_two(two), None, "{two}");
        }
    }

    #[test]
    fn what_must_not_be_is_left_alone() {
        for no in [
            "Don't clean up my desktop", "Don't scan my network", "Don't mute my mic", "Don't lock the PC after five minutes", "Don't turn off the red theme", "Don't leave the call", "Don't add five minutes to the timer", "Never cancel the sleep timer",
            "Don't open Discord and Spotify", "Don't close the weather and the news", "Don't set alarms for 7 and 8", "Lösch den Wecker nicht", "Nicht den Wecker löschen", "Discord nicht schließen", "Musik nicht ausmachen", "Mach nicht die Musik aus",
            "Spiel nicht beenden", "Spiel nicht Schlager", "Ruf Mama nicht an", "Starte Minecraft nicht", "Öffne nicht Discord", "Starte keinen Timer", "Bitte den Timer nicht abbrechen",
        ] {
            assert_eq!(normalize_user_input_typos(no), "Don't change anything", "{no}");
        }
        // (What is a wish of its own, a question, a complaint or two clauses.)
        for other in [
            "Don't stop the music and close Discord", "Don't turn off the TV, turn off the lights", "Don't turn the music down when I talk", "Don't open it at startup anymore", "Don't play this song again", "Don't wake me at 7", "Don't disturb me",
            "Mach die Musik aus, nicht den Fernseher", "Stopp den Timer, nicht die Musik", "Spiel Nicht von dieser Welt", "Spiel irgendwas, nur nicht Schlager", "Ruf mich nicht an", "Ich kann Discord nicht schließen", "Warum kann ich Discord nicht schließen", "Discord lässt sich nicht öffnen", "Vergiss nicht, den PC zu sperren", "Don't shut down the PC", "Mach es nicht zu laut", "Öffne Discord",
        ] {
            assert!(!held_off(other), "{other}");
        }
    }

    #[test]
    fn what_is_to_stay_falls_away() {
        for (said, meant) in [
            ("Close Discord, not Spotify", "Close Discord"), ("Open Spotify, not Discord.", "Open Spotify"), ("Open Spotify not Discord", "Open Spotify"), ("Open Spotify instead of Discord", "Open Spotify"), ("Cancel the timer but not the alarm", "Cancel the timer"),
            ("Delete the alarm but keep the timer", "Delete the alarm"), ("Hide the clock but not the weather", "Hide the clock"), ("Close all apps but keep Discord open", "Close all apps except Discord"), ("Mute everything but not Discord", "Mute everything except Discord"),
            ("Play music but not on the TV", "Play music"), ("Play some music but not rap", "Play some music"), ("Mach die Musik aus, nicht den Fernseher", "Mach die Musik aus"), ("Schalt den Fernseher aus, nicht den PC", "Schalt den Fernseher aus"), ("Stopp den Timer, nicht die Musik", "Stopp den Timer"),
            ("Close Discord instead of Spotify and play music", "Close Discord and play music"), ("Open Spotify, not Discord, and turn it up", "Open Spotify and turn it up"), ("Cancel the pizza timer, not the egg one", "Cancel the pizza timer"),
        ] {
            assert_eq!(but_not(said).as_deref(), Some(meant), "{said}");
        }
        for whole in [
            "Cancel the timer, not the pizza one", "Delete the reminder, not the one about milk", "Cancel my reminder but not the one about the doctor", "Open Discord, no, not Discord, Spotify", "Cancel the timer but not the pizza timer", "Play Gone but Not Forgotten", "Close Discord, not just Spotify", "Cancel all my alarms but not the one at eight", "Play some music but not too loud", "Open Discord but not yet", "Close Discord but open Spotify", "Is it open or not", "Remind me not to eat", "Stop the music, not before ten", "Show me songs that are not by Max", "Tell Max not to come",
        ] {
            assert_eq!(but_not(whole), None, "{whole}");
        }
        assert_eq!(normalize_user_input_typos("Nicht Discord, sondern Spotify öffnen"), "Spotify öffnen");
        assert_eq!(normalize_user_input_typos("Don't open Discord but open Spotify"), "open Spotify");
        assert_eq!(normalize_user_input_typos("Öffne nicht nur Discord, sondern auch Spotify"), "Öffne Discord und Spotify");
    }

    #[test]
    fn the_order_behind_never_mind_counts() {
        for (said, meant) in [
            ("Never mind the weather, play music", "play music"), ("Forget it, open Discord", "open Discord"), ("Ah, never mind. What time is it?", "What time is it?"), ("Vergiss es, öffne Discord", "öffne Discord"),
        ] {
            assert_eq!(normalize_user_input_typos(said), meant, "{said}");
        }
        for said in ["Never mind, I found it", "Forget my birthday, and open Discord", "never mind", "Forget it"] {
            assert_eq!(normalize_user_input_typos(said), said, "{said}");
        }
        assert!(["Danke, Jay, das war perfekt", "Thanks Jay, that was perfect!"].iter().all(|said| crate::intents::courtesy(said).is_some()));
    }

    #[test]
    fn little_words_around_an_order_go() {
        for (said, meant) in [
            ("Can we cancel the timer?", "cancel the timer"), ("Could we lock the PC in ten minutes", "lock the PC in ten minutes"), ("Why don't we close Discord", "close Discord"), ("Close Discord too", "Close Discord"),
            ("Können wir die Musik ausmachen?", "Mache die Musik aus"), ("Ruf Max morgen früh an", "Ruf morgen früh Max an"), ("Lass uns die Musik ausmachen", "Mache die Musik aus"),
            ("Lock the PC in ten minutes too", "lock the PC in ten minutes"), ("Can we cancel the PC shutdown?", "cancel the PC shutdown"), ("Let's mute Discord", "mute Discord"), ("Let's turn the music down", "turn the music down"),
        ] {
            assert_eq!(normalize_user_input_typos(said).to_lowercase(), meant.to_lowercase(), "{said}");
        }
        for whole in ["Can we win", "Can we be friends?", "Why don't you like it", "Remind me to call Max too", "Tell Max I love him too", "Me too", "Play You Too", "Let's play hangman", "Let's continue", "Let's see", "Let's go to bed"] {
            assert_eq!(normalize_user_input_typos(whole), whole, "{whole}");
        }
        assert_eq!(asked_politely("Set my alarm for 15 minutes from now"), None);
        assert_eq!(asked_politely("Can you set my alarm for 15 minutes from now, please?").as_deref(), Some("Set my alarm for 15 minutes from now"));
        assert_eq!(asked_politely("Kannst du meine Notizen aufmachen?").as_deref(), Some("Öffne meine Notizen"));
        for (said, order) in [
            ("And now turn the volume down slowly", "Turn the volume down slowly"), ("Okay Jay, and then mute Discord", "Mute Discord"), ("Dude, skip this song", "Skip this song"), ("Skip this song, bro", "Skip this song"),
            ("Tell me a riddle real quick", "Tell me a riddle"), ("Translate this page into German, please", "Translate this page into German"), ("I want you to translate this line", "Translate this line"), ("Play my best clip right now", "Play my best clip"), ("Add milk to the shopping list already", "Add milk to the shopping list"), ("Hey man, open Firefox, thanks", "Open Firefox"), ("Good evening, open Firefox", "Open Firefox"), // ("Good morning, …" brings the briefing with it.)
        ] {
            assert_eq!(asked_politely(said).as_deref(), Some(order), "{said}");
        }
        for said in ["Text Max see you later, bro", "Man, that was close", "And now?", "JAI, wake up", "Okay Jay, mute Discord", "Play Better Now"] {
            assert_eq!(asked_politely(said), None, "{said}");
        }
        for (said, order) in [
            ("Just open Discord", "Open Discord"),
            ("Okay, stop the break reminders!", "Stop the break reminders"),
            ("Turn on instant replay real quick", "Turn on instant replay"),
            ("Close Discord right now please.", "Close Discord"),
            ("Kannst du bitte mal Discord schließen?", "Schließe Discord"),
            ("Könntest du mir das Wetter zeigen?", "Zeige mir das Wetter"),
            ("Kannst du die Musik leiser machen, bitte?", "Mache die Musik leiser"),
            ("Kannst du Discord und Spotify schließen?", "Schließe Discord und Spotify"),
            ("Kannst du Discord öffnen und die Musik leiser machen?", "Öffne Discord und mache die Musik leiser"),
            ("Kannst du mich an die Wäsche erinnern?", "Erinnere mich an die Wäsche"),
        ] {
            assert_eq!(normalize_user_input_typos(said).to_lowercase(), order.to_lowercase(), "{said}");
        }
        for as_said in ["Just kidding", "Okay, thanks", "Kannst du tanzen?", "Kannst du mich hören?", "Kannst du rechnen?", "Play Better Now", "Shut down the PC now", "Kannst du Auto fahren?"] {
            assert_eq!(normalize_user_input_typos(as_said), as_said);
        }
    }

    #[test]
    fn a_slip_of_the_finger_is_put_right() {
        for (typed, meant) in [
            ("paly some music", "play some music"), ("set a timr for 5 minuts", "set a timer for 5 minutes"), ("take a screnshot", "take a screenshot"), ("set an alrm for 7", "set an alarm for 7"),
            ("turn on the ligths", "turn on the lights"), ("what tiem is it", "what time is it"), ("next sogn", "next song"), ("serach for cheap headphones", "search for cheap headphones"),
            ("remnid me at 6 to eat", "remind me at 6 to eat"), ("sotp", "stop"), ("Strat the timmer", "Start the timer"),
        ] {
            assert_eq!(normalize_user_input_typos(typed), meant, "{typed}");
        }
        for right in ["the widow in the crate", "star of the part", "ein Pint und eine Minute", "browse the web", "Statt der Noten", "a tier list", "the lyric of the hour"] {
            assert_eq!(normalize_user_input_typos(right), right);
        }
    }

    #[test]
    fn screenshot_sentence_is_repaired() {
        assert_eq!(
            normalize_user_input_typos("add a new in my calender called test for 15h tommorw"),
            "add a new event in my calendar called test for 15h tomorrow"
        );
    }

    /// Repro (verifier matrix F, 2026-11-07): what the recogniser wrote for stock voices.
    #[test]
    fn commands_as_the_recogniser_mishears_them() {
        for (heard, meant) in [
            ("Mude.", "mute"),
            ("Mewed.", "mute"),
            ("Pulse.", "pause"),
            ("Poles.", "pause"),
            ("was playing.", "what's playing"),
            ("was open.", "what's open"),
            ("move yourself to monitor too.", "move yourself to monitor two"),
            ("start stop watch.", "start stopwatch"),
            ("systems status.", "system status"),
            ("is anything mutant.", "is anything muted"),
            ("Tugglespan Mode", "toggle span Mode"),
            ("said discord the 80%.", "set discord to 80 %"),
            ("said this called the 80%.", "set discord to 80 %"),
            ("stop panning.", "stop spanning"),
            ("Stop. Spanning.", "Stop Spanning"),
            ("stop. panning.", "stop spanning"),
            ("save this mix's gaming.", "save this mix as gaming"),
            // 2026-11-11, the same sentences after his name became one syllable.
            ("save this mix his gaming.", "save this mix as gaming"),
            ("save this mixer's gaming.", "save this mix as gaming"),
            ("Watts Open.", "what's open"),
            ("use all Monitons.", "use all monitors"),
            ("turn five ocks off.", "turn Firefox off"),
            // 2026-11-26, an American voice: "close the" run together.
            ("closely earth you.", "close the earth you"),
            ("Closely board.", "close the board"),
            ("Was 5 plus 5?", "what's 5 plus 5"),
            ("was at 12 times 14.", "what's 12 times 14"),
            ("switch to wake world mode", "switch to wake word mode"),
            ("learn my faith.", "learn my face"),
            ("open your cancer", "open your camera"),
            ("Cross yourself.", "close yourself"),
            ("can you please clothes yourself", "can you please close yourself"),
            // New Year's Eve 2026.
            ("Said a timer.", "set a timer"),
            ("said the volume to 30.", "set the volume to 30"),
            ("Sat a five minute timer", "set a five minute timer"),
            ("No subtitles, please.", "turn off subtitles"),
            ("No more party lyrics.", "turn off party lyrics"),
            ("No shuffling", "turn off shuffle"),
            ("Kein Shuffle mehr", "turn off Shuffle"),
        ] {
            assert_eq!(normalize_user_input_typos(heard), normalize_user_input_typos(meant), "{heard}");
        }
        // As it is, where it is a sentence of its own.
        // ("No, subtitles": the thing he meant instead; "no repeat of last year" is no order.)
        for said in ["No, subtitles", "No, Firefox", "No Firefox", "no repeat of last year", "Said a prayer", "He said the volume is fine", "The pulse is fine", "I paused it", "Is the mutant movie good?", "said nothing", "Stop watching me", "What's this called?", "What's this mix's name?", "Watch the earth closely", "closely related topics", "Closely watch my GPU", "Stop. Sing me a song.", "Stop. Bring up the console.", "Stop. Something is wrong.", "End. Meeting over", "was 5 minutes late", "Was ist 5 plus 5", "learn my phases", "show me your cancer research", "They crossed the street themselves", "my clothes"] {
            assert_eq!(misheard(said), None, "{said}");
        }
    }

    #[test]
    fn a_verb_glued_to_an_app_is_two_words() {
        assert_eq!(normalize_user_input_typos("OpenSpotify."), "Open Spotify.");
        assert_eq!(normalize_user_input_typos("OpenDiscord on monitor 2"), "Open Discord on monitor 2");
        for said in ["OpenAI is a company", "Openly speaking", "Open Spotify", "StartUp costs", "opendiscord"] {
            assert_eq!(glued_to_an_app(said), None, "{said}");
        }
    }

    #[test]
    fn the_order_after_his_name_is_an_order() {
        assert_eq!(imperative_after_name("opened the mixer."), "open the mixer.");
        assert_eq!(imperative_after_name("stops spanning."), "stop spanning.");
        assert_eq!(imperative_after_name("saved this mix as gaming."), "save this mix as gaming.");
        assert_eq!(imperative_after_name("Öffnet den Mixer"), "Öffne den Mixer");
        // (Turned away three times: 2026-12-14 and 2026-12-23.)
        assert_eq!(imperative_after_name("fixed my connections."), "fix my connections.");
        assert_eq!(imperative_after_name("played Dr. Stein"), "play Dr. Stein");
        // Nothing after the verb, or not one of his verbs: as heard.
        for heard in ["muted?", "played football today", "was playing", "is anything muted", "open the mixer"] {
            assert_eq!(imperative_after_name(heard), heard, "{heard}");
        }
    }

    #[test]
    fn an_order_in_good_manners_is_the_order() {
        assert_eq!(normalize_user_input_typos("Would you mind opening the feature lab?"), "open the feature lab");
        assert_eq!(normalize_user_input_typos("JAI, do you mind turning it down?"), "turn it down");
        assert_eq!(normalize_user_input_typos("Would you mind closing Firefox"), "close Firefox");
        // Not one of his verbs: as said.
        assert_eq!(normalize_user_input_typos("Would you mind dancing?"), "Would you mind dancing?");
        assert_eq!(normalize_user_input_typos("Would you mind if I left?"), "Would you mind if I left?");
    }

    #[test]
    fn known_misspellings() {
        assert_eq!(normalize_user_input_typos("Whats in my Calender tomorow?"), "Whats in my Calendar tomorrow?");
        assert_eq!(normalize_user_input_typos("set the volum to 40"), "set the volume to 40");
        assert_eq!(normalize_user_input_typos("shudown my pc"), "shutdown my pc");
        assert_eq!(normalize_user_input_typos("open my systm stats"), "open my system stats");
        assert_eq!(normalize_user_input_typos("continoue"), "continue");
        assert_eq!(normalize_user_input_typos("paus"), "pause");
        assert_eq!(normalize_user_input_typos("yestaday on wednsday"), "yesterday on wednesday");
        assert_eq!(normalize_user_input_typos("trag morgn um 15 uhr test in meinen kalender ein"), "trag morgen um 15 uhr test in meinen kalender ein");
        assert_eq!(normalize_user_input_typos("opn the feture lab"), "open the feature lab");
        assert_eq!(normalize_user_input_typos("clse the feature lab"), "close the feature lab");
        assert_eq!(normalize_user_input_typos("shwo me your core"), "show me your core");
        assert_eq!(normalize_user_input_typos("lowr discord by 10 percent"), "lower discord by 10 percent");
        assert_eq!(normalize_user_input_typos("whats teh time"), "whats the time");
        assert_eq!(normalize_user_input_typos("move yur orb to the left"), "move your orb to the left");
        assert_eq!(normalize_user_input_typos("mute evrything except discord"), "mute everything except discord");
        // (It found no program "Admin Pannel", 2026-11-21: corrected, it is his admin window.)
        let admin = normalize_user_input_typos("open the admin pannel");
        assert!(crate::phrasings::route(&admin).is_some_and(|(tool, _)| tool == "admin"), "{admin}");
    }

    #[test]
    fn short_only_words_need_the_whole_utterance() {
        assert_eq!(normalize_user_input_typos("mut"), "mute");
        assert_eq!(normalize_user_input_typos("Mut."), "Mute.");
        assert_eq!(normalize_user_input_typos("ich habe keinen mut mehr"), "ich habe keinen mut mehr");
        assert_eq!(normalize_user_input_typos("system staus"), "system status");
        assert_eq!(normalize_user_input_typos("gibt es heute viele staus auf der autobahn"), "gibt es heute viele staus auf der autobahn");
    }

    #[test]
    fn fuzzy_corrections_stay_narrow() {
        assert_eq!(normalize_user_input_typos("add it to my calendqr"), "add it to my calendar");
        assert_eq!(normalize_user_input_typos("next tuesdya"), "next tuesday");
        for (said, written) in [
            ("wake me at five p. m.", "wake me at five pm"),
            ("remind me at 3 p.m. tomorrow to call Max", "remind me at 3 pm tomorrow to call Max"),
            ("set an alarm for 7 a.m. Also play some music", "set an alarm for 7 am. Also play some music"),
            ("the alarm for 4 P.M. Tuesday", "the alarm for 4 pm Tuesday"),
        ] {
            assert_eq!(normalize_user_input_typos(said), written, "{said}");
        }
        for untouched in [
            "restore the window", "I had a sundae", "the showdown starts", "the continent is big", "restarted it",
            "every Mondays meeting", "money matters", "open C:/Users/calender.txt", "meet me at 15:00",
            "the united states", "a statue of liberty", "system stats", "a swatch watch", "birds of a feather", "white feathers",
            "How's my commute?", "Habe ich morgen Schule?", "Who is the composer?", "install it with winget",
        ] {
            assert_eq!(normalize_user_input_typos(untouched), untouched, "{untouched}");
        }
    }

    #[test]
    fn untouched_text_keeps_its_spacing() {
        assert_eq!(normalize_user_input_typos("  hello   there "), "  hello   there ");
    }

    #[test]
    fn misheard_core_becomes_core_next_to_a_view_verb() {
        // Sir's transcript (image_1ffda8): every near-miss of "core".
        assert_eq!(core_homophones("Close your car."), "Close your core.");
        assert_eq!(core_homophones("No. Close your car."), "No. Close your core.");
        assert_eq!(core_homophones("Right, hide your call."), "Right, hide your core.");
        assert_eq!(core_homophones("Hide your for C-O-R-E."), "Hide your core.");
        assert_eq!(core_homophones("hide your c o r e"), "hide your core");
        for heard in ["show your car", "open your call", "hide your cord", "close your corps", "show your chore", "hide your kor", "close your chor", "show your kohr", "close the kohr", "show me your orb", "hide your reactor"] {
            assert!(core_homophones(heard).ends_with(" core"), "{heard} → {}", core_homophones(heard));
        }
        assert_eq!(core_homophones("Schließ deinen Chor"), "Schließ deinen Kern");
        // Ordinary sentences and the orb mode stay as they are.
        for keep in ["Park the car in the garage", "Call my mom", "close the call", "only show the orb", "switch to orb mode", "show your cards", "the car is red"] {
            assert_eq!(core_homophones(keep), keep);
        }
        // The full normaliser applies it before routing.
        assert_eq!(normalize_user_input_typos("Close your car."), "Close your core.");
        assert_eq!(normalize_user_input_typos("hide your for C-O-R-E"), "hide your core");
    }
}
