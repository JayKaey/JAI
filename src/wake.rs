//! His name in what the recogniser wrote: "Jay", "J.A.I.", "JAI", said or spelt a little
//! wrong ("Jai", "Jae", "Dschey", "J A I", "Jay A.I."), at the start of a sentence (after a
//! greeting), as a vocative at its end ("Mach Spotify auf, Jay") or set off in the middle.
//!
//! A name of one syllable sits close to ordinary words and to other people's names, so three
//! things keep him from answering to them:
//! * Sir's own handle is not his name: "JayKaey", "Jay Kay", "JK" never wake him (nor "Jay-Z");
//! * without a pause after it ("Jay said he'd come") the name counts only when what follows
//!   is plainly for him: an order, a question to him, something the fast path knows;
//! * near misses ("Jake", "Jade", "Chay", a lone "J") count only in front of one of his
//!   commands.

use strsim::jaro_winkler;

#[derive(Debug, Clone, PartialEq)]
pub struct WakeMatch {
    pub matched: bool,
    pub score: f64,
    /// The transcript text that matched (e.g. "Jay").
    pub word: String,
    /// The command with the wake word (and leading greeting) removed.
    pub command: String,
}

/// His name as it is written wherever text is his to read (prompts, lists, the fast path).
pub const NAME: &str = "JAI";

const GREETINGS: &[&str] = &[
    "hey", "hi", "hallo", "hello", "ok", "okay", "yo", "na", "also", "äh", "ähm", "hm", "oh", "so", "and",
    "und", "guten", "morgen", "abend", "tag", "good", "morning", "evening", "bitte", "please", "ey", "he",
];
/// What the name sounds like once spellings are collapsed (`phonetic`).
const SOUNDS: &[&str] = &["jai", "jay", "jae", "jaye", "jaey", "jey", "jei"];
/// Other names and a lone letter the recogniser writes for it: his only in front of a command.
const NEAR: &[&str] = &["j", "jake", "jade", "jane", "jace", "jayce", "jase", "jayne", "jaya"];
/// The second half of Sir's handle (JayKaey): with it, "Jay" is Sir, not him.
const HANDLE_TAIL: &[&str] = &["kay", "k", "kaey", "key", "kai", "kei", "kae", "kaye", "que", "cay", "ke"];
/// Sir's handle and other names in one word.
const NOT_HIM: &[&str] = &["jaykaey", "jaykay", "jaykey", "jaykai", "jaykae", "jaykei", "jaykaye", "jayk", "jk", "jakey", "jkay", "jayz", "jayzee"];
/// Words the name is the object of ("play something for Jay", "call Jay"): no vocative.
const OBJECT_BEFORE: &[&str] = &[
    "for", "with", "by", "from", "of", "about", "call", "text", "message", "tell", "ask", "email", "mail", "named", "called", "like", "is", "am", "was", "and", "or", "friend", "brother",
    "the", "my", "a", "mr", "dj", "uncle", "cousin", "meet", "meeting", "invite", "für", "mit", "von", "über", "und", "oder", "heißt", "freund", "bruder", "mein", "der", "dem", "den",
    "without", "using", "against", "than", "via", "bei", "beim", "ohne", "gegen", "wegen", "vom", "statt", "wie", "ist", "sind", "war", "namens",
];
/// Such a word may as well end an order ("turn the light on Jay", "mach das Licht an Jay").
const PARTICLES: &[&str] = &["on", "in", "at", "through", "around", "near", "an", "auf", "durch", "hinter", "neben"];
/// Verbs he is the object of where somebody is told something ("I built Jay", "ich nutze Jay"), and who tells it.
const DONE_TO: &[&str] = &[
    "use", "used", "using", "love", "loves", "loved", "like", "hate", "hates", "made", "built", "build", "building", "have", "has", "had", "got", "know", "knows", "need", "needs", "want", "wants", "trust", "told", "show", "showed", "watch",
    "installed", "improve", "improved", "programmed", "programming", "fix", "fixed", "fixing", "test", "tested", "testing", "updated", "updating", "ask", "asked", "asks", "nutze", "nutzen", "nutzt", "benutze", "benutzen", "benutzt", "habe", "hab", "haben", "hat", "hatte", "frag", "frage", "fragen", "kenne", "kennt", "kennen", "liebe", "mag", "hasse",
    "brauche", "brauch", "will", "zeige", "baue", "bauen", "programmiere", "verbessere", "teste", "testen", "repariere", "nenne", "nennt",
];
/// And what he does himself where somebody is told of him: "I told you, Jay can even work the TV".
const DOES: &[&str] = &[
    "can", "could", "does", "did", "is", "was", "has", "had", "will", "would", "might", "should", "must", "knows", "hears", "gets", "kann", "konnte", "macht", "hört", "ist", "war", "hat", "hatte", "wird", "würde", "soll", "muss",
    "weiß", "versteht",
];
/// What may stand before whoever tells something, or to whom it is told.
const FILLERS: &[&str] = &["so", "well", "and", "but", "yeah", "actually", "honestly", "dude", "bro", "man", "und", "aber", "also", "ja", "naja", "ehrlich", "digga", "alter", "nee", "nein", "no"];
/// Told of a day that is over, a report is no order ("Jay skipped my song yesterday").
const OVER: &[&str] = &["yesterday", "earlier", "recently", "gestern", "vorgestern", "vorhin", "letztens", "neulich"];
const TELLERS: &[&str] = &[
    "i", "im", "ive", "id", "ill", "we", "were", "weve", "he", "hes", "she", "shes", "they", "theyre", "theyve", "everybody", "everyone", "people", "my", "our", "ich", "wir", "er", "sie", "man", "alle", "jeder", "mein", "meine", "unser",
    "unsere",
];
/// "Switch back to JAI", "zurück zu JAI", "close JAI", "restart JAI": the name is the order's
/// object and stays in it.
const NAMED_IN_ORDER: &[&str] = &[
    "to", "zu", "as", "into", "als", "close", "quit", "exit", "terminate", "end", "kill", "restart", "reboot", "reload", "shutdown", "beende", "beend", "schließ", "schließe", "schliess", "schliesse",
    "starte",
];

/// Words behind an order with which other talk begins ("Jay, pause and then he said …"): one
/// word alone is an order only in front of these, a stop or nothing ("next week", "stop it").
const TALK: &[&str] = &[
    "and", "then", "so", "but", "because", "cause", "cuz", "or", "i", "im", "ive", "ill", "id", "he", "hes", "she", "shes", "we", "were", "weve", "they", "theyre", "theyve", "it", "its", "thats", "you", "youre",
    "there", "theres", "what", "who", "why", "how", "no", "yes", "yeah", "nah", "oh", "ok", "okay", "well", "anyway", "like", "hey", "sorry", "wait", "hang", "please", "now",
    "und", "dann", "aber", "weil", "denn", "oder", "also", "ich", "er", "sie", "wir", "ihr", "es", "du", "das", "dass", "da", "ja", "nein", "nee", "ne", "was", "warum", "wer", "wo", "warte", "naja", "genau", "achso",
    "jedenfalls", "bitte", "jetzt", "mal", "alter", "digga",
];
/// Whose somebody is, and what is with them, behind a comma: "…, my mum is calling". ("Celine Dion,
/// My Heart Will Go On" is a song.)
const WHOSE: &[&str] = &["my", "our", "your", "his", "her", "their", "mein", "meine", "unser", "unsere", "dein", "deine", "sein", "seine", "ihre"];
const FARES: &[&str] = &[
    "is", "are", "was", "were", "has", "have", "just", "wants", "needs", "says", "said", "calls", "called", "comes", "came", "ist", "sind", "war", "hat", "haben", "braucht", "sagt", "sagte", "ruft", "kommt", "steht",
];
/// Words with which an order may go on ("pause … in ten minutes"): whether it does is known once
/// the sentence is over.
const GOES_ON: &[&str] = &[
    "if", "when", "until", "till", "for", "in", "at", "after", "once", "while", "before", "on", "from", "with", "by", "to", "of", "except", "a", "the", "wenn", "bis", "für", "um", "nach", "ab", "sobald", "während", "falls",
    "am", "auf", "von", "mit", "aus", "außer", "ein", "eine",
];
/// Who other talk is about, behind an order and an "and", a "but" ("… and he said", "aber ich …").
pub(crate) const TOLD: &[&str] = &[
    "i", "im", "ive", "ill", "id", "he", "hes", "she", "shes", "we", "weve", "they", "theyre", "theyve", "it", "its", "you", "youre", "there", "theres", "ich", "er", "sie", "wir", "ihr", "es", "du", "man",
];
/// What stands before them there: a day ("… and today I am …") and, in German, the verb ("… und
/// dann hab ich …").
const SOME_DAY: &[&str] = &["today", "yesterday", "tomorrow", "tonight", "now", "later", "maybe", "heute", "gestern", "morgen", "jetzt", "gleich", "später", "vielleicht"];
const DID: &[&str] = &[
    "bin", "ist", "sind", "war", "waren", "hab", "habe", "hat", "haben", "hatte", "hatten", "sagt", "sagte", "meint", "meinte", "geht", "ging", "kommt", "kam", "muss", "musste", "will", "wollte", "kann", "konnte", "soll", "sollte",
];
/// What is left of an order's first word where the recogniser ran his name into it ("Jaynex
/// song", "JNX song").
const RUN_INTO: &[(&str, &str)] = &[("nex", "next"), ("nx", "next"), ("nexts", "next"), ("necks", "next"), ("paws", "pause"), ("pos", "pause")];
/// With these no order begins ("Jay to pause the game", "Jay said …"), and with these two only
/// one to him ("Jay, can you …", not "Jay can pause it").
const NO_ORDER: &[&str] = &["to", "and", "or", "but", "will", "said", "says", "zu", "und", "oder", "aber", "kann", "soll", "will", "muss", "sagt", "sagte"];
const ASKS_FIRST: &[&str] = &["can", "could", "would"];
/// Words in front of his name that speak of him ("I told Jay to pause", "if Jay mutes it").
const SPOKEN_OF: &[&str] = &[
    "for", "with", "by", "from", "of", "about", "to", "call", "text", "message", "tell", "told", "ask", "asked", "email", "mail", "named", "called", "like", "is", "am", "was", "are", "has", "had", "friend", "brother", "the", "my", "a",
    "mr", "dj", "uncle", "cousin", "meet", "met", "meeting", "invite", "invited", "saw", "see", "know", "if", "when", "whenever", "because", "why", "how", "where", "whether", "since", "while", "before", "after", "until", "unless",
    "für", "mit", "von", "über", "zu", "heißt", "freund", "bruder", "mein", "der", "dem", "den", "hat", "hatte", "ist", "war", "wenn", "falls", "weil", "ob", "als", "während", "bevor", "nachdem", "bis", "sobald",
    "without", "using", "against", "than", "via", "bei", "beim", "ohne", "gegen", "wegen", "vom", "statt", "wie", "sind",
];
/// And those that do where what follows is told, not ordered ("she said Jay stopped the music").
const TOLD_OF: &[&str] = &["that", "said", "says", "think", "thought", "dass", "sagt", "sagte", "meint", "meinte", "glaube", "denke"];
/// An order cut out of talk has this many words at most.
const ORDER_MOST: usize = 14;

/// An order to him in the middle of what was said to others.
#[derive(Clone, Debug, PartialEq)]
pub struct Called {
    pub order: String,
    /// What was said before his name, in the same sentence, and after the order.
    pub before: String,
    pub rest: String,
    /// That is a further order ("… and open Discord").
    pub more: bool,
    /// It shows that the order is over ("Jay, pause. He said …").
    pub settled: bool,
    /// His name came first: it was said to him.
    pub front: bool,
    /// Every word of the order is the tool's own: nothing of Sir's stands in it that may go on.
    pub plain: bool,
    /// It stood right in front of his name ("Next song, Jay.").
    pub behind: bool,
}

/// What the words are in which an order to him is looked for.
#[derive(Clone, Copy, PartialEq)]
pub enum Heard {
    /// A finished sentence.
    Whole,
    /// The moment his name was heard in, cut out of the talk. `first`: nothing was said before it.
    Moment { first: bool },
}

impl Called {
    /// What was said after it is talk to somebody else, and enough of it.
    pub fn leaves_him(&self) -> bool {
        self.settled && self.rest.split_whitespace().count() >= 5 && !asks_him(&self.rest)
    }

    /// Its time stands in front of his name, with nothing said behind it.
    pub fn timed(&self) -> bool {
        !self.front && self.rest.is_empty() && crate::later::times(&self.before, &self.order)
    }
}

pub struct WakeWordMatcher {
    /// Further names from the settings (cleaned, with their sound).
    extra: Vec<(String, String)>,
    /// Soft names (written "~they" in the settings): everyday words the recogniser writes for
    /// his name in Sir's voice. His name only as the first word of a short order he knows.
    soft: Vec<String>,
    threshold: f64,
}

/// A soft name counts in an utterance of this many words at most.
const SOFT_WORDS: usize = 10;

/// How surely a word is his name.
#[derive(Clone, Copy, PartialEq, PartialOrd)]
enum Form {
    None,
    /// Only in front of one of his commands.
    Near,
    Sure,
}

impl WakeWordMatcher {
    pub fn new(variants: &[String], threshold: f64) -> Self {
        let soft: Vec<String> = variants.iter().filter_map(|v| v.trim().strip_prefix('~')).map(clean).filter(|v| !v.is_empty()).collect();
        let extra = variants.iter().filter(|v| !v.trim().starts_with('~')).map(|v| clean(v)).filter(|v| !v.is_empty() && !SOUNDS.contains(&v.as_str())).map(|v| { let p = phonetic(&v); (v, p) }).collect();
        Self { extra, soft, threshold }
    }

    /// One word (cleaned) as his name, and how close it is.
    fn form(&self, token: &str) -> (Form, f64) {
        if token.is_empty() || NOT_HIM.contains(&token) {
            return (Form::None, 0.0);
        }
        // (A soft name: like the near ones, only in front of an order he knows; `locate` asks
        // more of it.)
        if self.soft.iter().any(|s| s == token) {
            return (Form::Near, 0.8);
        }
        let p = phonetic(token);
        let j_spelt = token.starts_with('j') || token.starts_with("dsch") || token.starts_with("dj");
        if SOUNDS.contains(&p.as_str()) {
            // "Chay", "Shay", "Tschey" sound alike but are written as other words.
            return if j_spelt { (Form::Sure, 1.0) } else if token.starts_with('y') { (Form::None, 0.0) } else { (Form::Near, 0.8) };
        }
        if NEAR.contains(&token) {
            return (Form::Near, 0.8);
        }
        // Names added in the settings: exactly, or (longer ones) mumbled.
        let best = self
            .extra
            .iter()
            .map(|(raw, ph)| {
                if token == raw {
                    1.0
                } else if raw.chars().count() < 5 || (p.chars().count() as i64 - ph.chars().count() as i64).abs() > 2 {
                    0.0
                } else {
                    jaro_winkler(&p, ph)
                }
            })
            .fold(0.0, f64::max);
        if best >= self.threshold { (Form::Sure, best) } else { (Form::None, best) }
    }

    /// The name starting at word `i`: how many words it takes ("J A I", "Jay A.I."), its form
    /// and score. Sir's handle ("Jay Kay") and "Jay Z" are no name of his.
    fn name_at(&self, cleaned: &[String], i: usize) -> Option<(usize, Form, f64)> {
        let at = |k: usize| cleaned.get(i + k).map(String::as_str).unwrap_or("");
        let first = at(0);
        // Spelt out: "J A I", "Jay A I", "J AI", "Jay ay eye".
        let spelt = if matches!(first, "j" | "jay") {
            if matches!(at(1), "a" | "ay") && matches!(at(2), "i" | "eye") {
                3
            } else if at(1) == "ai" {
                2
            } else {
                0
            }
        } else {
            0
        };
        if spelt > 0 {
            return Some((spelt, Form::Sure, 0.95));
        }
        let (form, score) = self.form(first);
        if form == Form::None {
            return None;
        }
        let next = at(1);
        if HANDLE_TAIL.contains(&next) || matches!(next, "z" | "zee" | "zed") {
            return None;
        }
        Some((1, form, score))
    }

    pub fn evaluate(&self, transcript: &str) -> WakeMatch {
        self.locate(transcript).0
    }

    /// Whether his name may be in what a quick, rough ear wrote down (`stt::scout`): all that is
    /// taken for it here, any other word in j, and at the start what the small model makes of it
    /// in Sir's voice ("Dre, pause.", "And drag the music", "Drain, close yourself."; 186 of 187
    /// kept orders by name, 2026-12-23). Wrong costs little, for the good ear hears the clip
    /// again; a miss is an order lost.
    pub fn may_be_named(&self, heard: &str) -> bool {
        // Words in j that people say all day.
        const PLAIN: &[&str] = &[
            "ja", "jaja", "jawohl", "je", "jede", "jeden", "jedem", "jeder", "jedes", "jedenfalls", "jederzeit", "jedoch", "jemals", "jemand", "jemanden", "jemandem", "jetzt", "jeweils",
            "jahr", "jahre", "jahren", "jahres", "januar", "juni", "juli", "jacke", "jagd", "jagen", "jo", "joa", "jup", "jucken", "juckt", "jugend", "jung", "junge", "jungen", "jungs", "jünger", "joinen",
            "just", "job", "jobs", "join", "joined", "joining", "joke", "jokes", "joker", "joking", "journey", "joy", "judge", "juice", "jukebox", "jump", "jumped", "jumping", "jumps", "jungle",
            "january", "june", "july", "jacket", "jail", "jam", "java", "jeans", "jeez", "jesus", "jet",
        ];
        let words: Vec<String> = heard.split(|c: char| c.is_whitespace() || matches!(c, '-' | '\'' | '’')).map(clean).filter(|w| !w.is_empty()).collect();
        let start = greetings(&words);
        words.iter().enumerate().any(|(i, w)| {
            let j = w.starts_with('j') || w.starts_with("dj") || w.starts_with("dsch");
            let first = i <= start && (accent_form(w) || w.starts_with("dra") || w.starts_with("dre") || w == "ray");
            (j && !PLAIN.contains(&w.as_str())) || first || self.form(w).0 != Form::None
        })
    }

    /// `evaluate` for a sentence in Sir's own voice (the voice print says so): the word his
    /// name arrives as in an accented voice ("They open the mixer.") is his name too, where a
    /// soft name would be: the first word of a short order he knows. The match, and that word
    /// when it was one he does not answer to yet (it is counted: `ear::name_heard`).
    pub fn evaluate_in_his_voice(&self, transcript: &str) -> (WakeMatch, Option<String>) {
        let plain = self.evaluate(transcript);
        if plain.matched {
            return (plain, None);
        }
        let cleaned: Vec<String> = transcript.split_whitespace().map(clean).collect();
        let start = greetings(&cleaned);
        let Some(first) = cleaned.get(start).filter(|w| accent_form(w) && !self.soft.contains(w)) else { return (plain, None) };
        // What follows must be an order as it was said: "They stopped the music" is a report
        // about others, which his name's own rule would turn into an order.
        let rest = transcript.split_whitespace().skip(start + 1).collect::<Vec<_>>().join(" ");
        if rest.trim().is_empty() || crate::typos::imperative_after_name(&rest) != rest {
            return (plain, None);
        }
        let with = WakeWordMatcher { extra: self.extra.clone(), soft: self.soft.iter().cloned().chain(std::iter::once(first.clone())).collect(), threshold: self.threshold };
        let again = with.evaluate(transcript);
        if again.matched { (again, Some(first.clone())) } else { (plain, None) }
    }

    /// The match, and whether the name is the order's own object ("switch back to JAI").
    fn locate(&self, transcript: &str) -> (WakeMatch, bool) {
        // "Jaymute,", "JaySystem status.": his name and the order written as one word.
        let unglued = unglue(transcript, false);
        let transcript = unglued.as_deref().unwrap_or(transcript);
        let words: Vec<&str> = transcript.split_whitespace().collect();
        let cleaned: Vec<String> = words.iter().map(|w| clean(w)).collect();
        let none = |score: f64| WakeMatch { matched: false, score, word: String::new(), command: transcript.trim().to_string() };
        if words.is_empty() {
            return (none(0.0), false);
        }
        let set_off_after = |i: usize| words[i].ends_with([',', '.', '!', '?', ':', ';']);
        let possessive = |i: usize| possessive(words[i]);
        let found = |i: usize, n: usize, score: f64, command: String| WakeMatch { matched: true, score, word: named(&words[i..i + n]), command };

        // Several sentences: talk before one that begins with his name was somebody else's ("He
        // gets it wrong. Jay, close yourself."), but for an order said without it. The same order
        // said twice, with talk between, is one.
        let ends = |i: usize| words[i].ends_with(['.', '!', '?', '…']);
        let own = (1..words.len()).rev().filter(|&i| ends(i - 1)).find_map(|i| self.in_front(&words[i..]).1.filter(|own| !own.command.is_empty()).map(|own| (i, own)));
        if let Some((i, own)) = own {
            let from = (0..i - 1).rev().find(|&k| ends(k)).map_or(0, |k| k + 1);
            let before = self.locate(&words[..i].join(" ")).0;
            let again = clean(&before.command).starts_with(&clean(&own.command));
            let ordered = (before.matched && !before.command.is_empty()) || his_order(words[from..i].join(" ").trim_end_matches(is_punct));
            if again || !ordered {
                return (own, false);
            }
        }

        // In front: "Jay, open Spotify", "Hey JAI what time is it".
        let (mut best, front) = self.in_front(&words);
        if let Some(front) = front {
            return (front, false);
        }
        let start = greetings(&cleaned);

        // At the end: "What time is it, Jay?", "turn the music down Jay".
        let last = words.len() - 1;
        let question = transcript.trim_end().ends_with('?');
        if last >= start + 1 {
            for n in [3usize, 2, 1] {
                if n > last - start {
                    continue;
                }
                let i = last + 1 - n;
                let Some((len, form, score)) = self.name_at(&cleaned, i) else { continue };
                if len != n || form != Form::Sure || possessive(i) {
                    continue;
                }
                best = best.max(score);
                let before = cleaned[i - 1].as_str();
                let comma = words[i - 1].ends_with([',', ';', ':']);
                let switched_off = i >= 2 && matches!(before, "down" | "off") && matches!(cleaned[i - 2].as_str(), "shut" | "turn" | "switch" | "power");
                if (NAMED_IN_ORDER.contains(&before) || switched_off) && !comma {
                    // "Switch back to JAI": the order names him and keeps its last word.
                    let whole = words[start..].join(" ");
                    return (found(i, n, score, whole.trim_end_matches(|c: char| c.is_whitespace() || c == '.' || c == '!').to_string()), true);
                }
                let head = words[start..i].join(" ");
                let head = head.trim_end_matches(is_punct).to_string();
                if head.is_empty() || (!comma && (about_him(before, &head, question) || !for_him(&head))) {
                    continue;
                }
                // "What time is it, Jay?" → "What time is it?"
                let command = if question { format!("{head}?") } else { head };
                return (found(i, n, score, command), false);
            }
        }

        // An order that ends in his name with talk going on after it ("Shut up, Jay. Almost, he
        // even knows the phone.") is all that was for him.
        for i in (start + 1..words.len().saturating_sub(6)).filter(|&i| ends(i)) {
            let from = (0..i).rev().find(|&k| ends(k)).map_or(start, |k| k + 1);
            let before = cleaned[i - 1].as_str();
            if from == i || !matches!(self.name_at(&cleaned, i), Some((1, Form::Sure, _))) || possessive(i) || OBJECT_BEFORE.contains(&before) || NAMED_IN_ORDER.contains(&before) {
                continue;
            }
            let order = words[from..i].join(" ").trim_end_matches(is_punct).to_string();
            let goes_on = words[i + 1..=(i + 1..last).find(|&k| ends(k)).unwrap_or(last)].join(" ");
            if his_order(&order) && !his_order(&goes_on) && !crate::ears::direct_intent(&goes_on) {
                return (found(i, 1, 1.0, order), false);
            }
        }

        // In the middle, set off: "Thank you Jay, that's all for now".
        let addresses = cleaned.iter().any(|w| matches!(w.as_str(), "you" | "your" | "yourself" | "please" | "du" | "dich" | "dir" | "bitte" | "thanks" | "danke"));
        let vocative = (start..words.len()).find(|&i| {
            let set_off = set_off_after(i) || (i > 0 && words[i - 1].ends_with([',', '.', '!', '?', ':']));
            let before = if i > 0 { cleaned[i - 1].as_str() } else { "" };
            if !matches!(self.name_at(&cleaned, i), Some((1, Form::Sure, _))) || possessive(i) || !set_off || !(addresses || set_off_after(i)) {
                return false;
            }
            let next = |k: usize| cleaned.get(i + k).map_or("", String::as_str);
            let does = !set_off_after(i) && !question && DOES.contains(&next(1)) && !matches!(next(2), "you" | "du");
            let about = if i == last && i > start { about_him(before, words[start..i].join(" ").trim_end_matches(is_punct), question) } else { OBJECT_BEFORE.contains(&before) };
            !does && !about
        });
        let Some(i) = vocative else { return (none(best), false) };
        let head = words[..i].join(" ");
        let tail = words[i + 1..].join(" ");
        let head = head.trim_end_matches(is_punct);
        let tail = tail.trim_start_matches(is_punct);
        let command = match (head.is_empty(), tail.is_empty()) {
            (true, _) => tail.to_string(),
            // ("Weißt du wie spät es ist Jay?")
            (false, true) => format!("{head}{}", if question { "?" } else { "" }),
            (false, false) => format!("{head}, {tail}"),
        };
        (found(i, 1, 1.0, command.trim_end_matches(|c: char| c.is_whitespace() || c == '.' || c == '!').to_string()), false)
    }

    /// An order to him in the middle of talk: the one that follows his name, without the talk
    /// around it ("We could meet at eight and then, Jay, pause, he said he'd rather go tomorrow").
    /// In the words of a moment a near miss of his name counts, and an order the recogniser wrote
    /// as a report ("Jay paused the music") where a nod would do for it.
    pub fn called_in(&self, text: &str, heard: Heard) -> Option<Called> {
        let alone = heard != Heard::Whole;
        // ("J-Pause, dass wir …": his name and the order written as one word.)
        let parted = |word: &str| match word.split_once('-') {
            Some((name, order)) if alone && order.chars().count() > 2 && matches!(clean(name).as_str(), "j" | "jay" | "jai") => format!("Jay {order}"),
            _ => word.to_string(),
        };
        let text = text.split_whitespace().map(parted).collect::<Vec<_>>().join(" ");
        let unglued = unglue(&text, true);
        let words: Vec<&str> = unglued.as_deref().unwrap_or(&text).split_whitespace().collect();
        let cleaned: Vec<String> = words.iter().map(|w| clean(w)).collect();
        // (Cut out of the talk, the first word may have run into his name: "Fajay pause", "GameJay turned".)
        let clipped = |w: &str| alone && (4..=10).contains(&w.chars().count()) && ["jay", "jai", "jey"].iter().any(|n| w.ends_with(n));
        (0..words.len()).find_map(|i| {
            let (n, form) = match self.name_at(&cleaned, i) {
                Some((n, form, _)) => (n, form),
                None if i < 2 && clipped(&cleaned[i]) => (1, Form::Near),
                None => return None,
            };
            if possessive(words[i + n - 1]) || (form != Form::Sure && !alone) {
                return None;
            }
            let before = i.checked_sub(1).filter(|k| !words[*k].ends_with(is_punct)).map_or("", |k| cleaned[k].as_str());
            if SPOKEN_OF.contains(&before) {
                return None;
            }
            let front = if let Heard::Moment { first } = heard { first } else { i <= greetings(&cleaned) };
            // (An order of its own right before his name: the sentence is his as it stands.)
            let said = words[..i].join(" ");
            let said = said.trim_end_matches(is_punct).rsplit(['.', '!', '?', '…']).next().unwrap_or("");
            if !alone && !front && his_order(said) && !asks_back(said) {
                return None;
            }
            let rest = words[i + n..].join(" ");
            // ("Open Chrome, no, Firefox": as it was finally meant.)
            let rest = crate::speech_repair::repaired(&rest).unwrap_or(rest);
            let order = if alone { as_ordered(&rest) } else { rest.clone() };
            let (mut found, asked) = order_in(&order, !front, !alone)?;
            found.before = said.to_string();
            // ("Why is the sky blue, Jay? Thanks.")
            if crate::compound_planner::is_courtesy(&found.order) {
                return None;
            }
            // ("Tell Max I'm late. The bus is slow.": all of it is one order, for all he knows.)
            if alone && front && found.settled {
                let call = |said: &str| asked_of(said).map(|asked| asked.call);
                found.settled = call(&order).is_none_or(|all| all == asked.call || Some(&all) == call(&found.rest).as_ref());
            }
            (order == rest || !asked.weighty && !TOLD_OF.contains(&before)).then_some(found)
        })
    }

    /// An order right in front of his name, with which its sentence ends: "Next song, Jay." (`text` must reach back well before it:
    /// "don't play the next song, Jay" is none.)
    pub fn called_behind(&self, text: &str) -> Option<Called> {
        /// Said in some three seconds: more than that a moment does not hold for sure.
        const MOST: usize = 40;
        let words: Vec<&str> = text.split_whitespace().collect();
        let cleaned: Vec<String> = words.iter().map(|w| clean(w)).collect();
        (1..words.len()).find_map(|i| {
            let Some((n, Form::Sure, _)) = self.name_at(&cleaned, i) else { return None };
            let (last, set_off) = (words[i + n - 1], words[i - 1].ends_with(is_punct));
            if i + n < words.len() && !last.ends_with(['.', '!', '?', '…']) || possessive(last) || !set_off && SPOKEN_OF.contains(&cleaned[i - 1].as_str()) {
                return None;
            }
            let talk = words[..i].join(" ");
            let talk = talk.trim_end_matches(is_punct);
            let from = talk.rfind(['.', '!', '?', '…']).map_or(0, |at| at + talk[at..].chars().next().map_or(1, char::len_utf8));
            let (before, order) = (talk[..from].trim(), talk[from..].trim());
            // ("What time is it, Jay?")
            let order = if last.ends_with('?') { format!("{order}?") } else { order.to_string() };
            let asked = asked_of(&order).filter(|asked| !asked.weighty && (asked.plain || asked.named))?;
            (order.chars().count() <= MOST && !asks_back(&order)).then(|| {
                let rest = words[i + n..].join(" ");
                Called { settled: !rest.is_empty(), rest, order, before: before.to_string(), more: false, front: false, plain: asked.plain, behind: true }
            })
        })
    }

    /// Whether the sentence is his from beginning to end, for all its words tell: his name stands
    /// in front or at the end of it, or all of it is an order he knows. ("So I told him and then,
    /// Jay, paused, he said …" is talk.)
    pub fn is_his(&self, text: &str) -> bool {
        let plain = |t: &str| t.split_whitespace().map(clean).collect::<Vec<_>>().join(" ");
        let whole = self.evaluate(text);
        whole.matched && (plain(text).contains(&plain(&whole.command)) || his_order(&whole.command) || whole.command.rsplit_once(',').is_some_and(|(before, order)| waits_for_a_moment(before, order) || crate::later::times(before, order)))
    }

    /// What a sentence of Sir's asks of him that was heard by itself among other people's talk: all of it, or an order in the middle.
    /// (A bare name is nothing to go by there: the next words may be anybody's.)
    pub fn among_others(&self, text: &str) -> Option<String> {
        // (Whoever spoke right behind him may stand in it: "Jay, what day is it? We went to the other side once.")
        let order = self.out_of_talk(text).map(|order| format!("{NAME}, {order}"));
        // ("There is a small path. You can park right there. Jay,": he has only begun, and all in front of it is somebody else's, as
        // long as none of that asks him for anything.)
        const ENDS: [char; 4] = ['.', '!', '?', '…'];
        let said = text.trim_end_matches(is_punct);
        let begun = said.char_indices().rfind(|(_, c)| ENDS.contains(c)).is_some_and(|(at, end)| {
            let (before, last) = said.split_at(at + end.len_utf8());
            let name = self.evaluate(last.trim());
            let front = || before.split_inclusive(ENDS).map(str::trim);
            name.matched && name.command.trim().is_empty() && (text.trim_end().ends_with(',') || front().count() > 1) && !front().any(|one| asks_him(one) || asked_of(one).is_some())
        });
        order.or_else(|| (!begun && self.is_his(text) && self.may_be_named(text) && !self.evaluate(text).command.trim().is_empty()).then(|| text.to_string()))
    }

    /// What a finished sentence asks of him where other talk stands around it: "Jay, pause. What
    /// did you say?" pauses and asks nothing. None: the sentence is taken as it stands.
    pub fn out_of_talk(&self, text: &str) -> Option<String> {
        /// Verbs of orders with which everyday talk begins as well.
        const EVERYDAY: &[&str] = &["look", "take", "give", "get", "go", "just", "keep", "leave", "check", "bring", "put", "make", "mach", "zeig", "sag"];
        let Some(called) = self.called_in(text, Heard::Whole) else {
            // ("He said so. Next song, Jay. Might do that, but …": with nothing around it the sentence is his as it stands, and with
            // a word or two behind it as well that make an order with it: "Play some music, Jay. Something calm.")
            let called = self.called_behind(text)?;
            let words: Vec<String> = called.rest.split_whitespace().map(clean).collect();
            if called.before.is_empty() && (words.is_empty() || words.len() <= 3 && his_order(&self.evaluate(text).command)) {
                return None;
            }
            let goes_on = words.first().is_some_and(|more| GOES_ON.contains(&more.as_str()));
            // ("Open Discord. Turn the music down, Jay.": all of it is for him.)
            let his = called.before.split_inclusive(['.', '!', '?', '…']).map(str::trim).any(|one| asks_him(one) || asked_of(one).is_some());
            // ("So what did he say?" is asked of whoever was there.)
            let tells = words.iter().any(|w| matches!(w.as_str(), "he" | "she" | "they" | "er" | "sie"));
            return (!goes_on && !his && (tells || !asks_him(&called.rest))).then_some(called.order);
        };
        // ("Jay, pause. Look at this", "… Take your time, …": a few words that are no order he knows
        // are talk, but only behind what they could not change. "Turn the light on. Make it blue" is whole.)
        let talk = !called.more && asked_of(&called.rest).is_none();
        let clause: Vec<String> = called.rest.split(|c: char| is_punct(c) && !c.is_whitespace()).next().unwrap_or("").split_whitespace().map(clean).collect();
        let aside = talk && clause.len() <= 4 && clause.first().is_some_and(|verb| EVERYDAY.contains(&verb.as_str())) && crate::brain::stands_alone(&called.order);
        if called.front && (called.rest.is_empty() || asks_him(&called.rest) && !aside) {
            return None;
        }
        let whole = self.evaluate(text);
        let call = |order: &str| asked_of(order).map(|asked| asked.call);
        // (All of it is one order he knows, or the same one: "text Max I'm late. The bus is slow.")
        // ("Remind me to call Max at eight. Sorry, what were you saying?": its text takes any words.)
        let to_others = asks_back(&called.rest) || called.rest.trim_end().ends_with('?') && call(&called.order).is_some_and(|call| call.starts_with("reminders "));
        if whole.matched && !to_others && call(&whole.command).is_some_and(|all| !(talk && all.is_empty()) && Some(&all) != call(&called.rest).as_ref() && (called.front || Some(&all) != call(&called.order).as_ref())) {
            return None;
        }
        // ("When the ad comes Jay pause the music": heard without a comma, it is his with its moment.)
        if !called.front && called.rest.is_empty() {
            const MOMENTS: &[&str] = &["when", "whenever", "once", "after", "if", "as", "every", "each", "next", "at", "in", "tomorrow", "tonight", "wenn", "sobald", "nachdem", "falls", "immer", "jedes", "um", "morgen", "heute"];
            let all = format!("{}, {}", called.before, called.order);
            let tied = || MOMENTS.contains(&clean(called.before.split(' ').next().unwrap_or("")).as_str()) && call(&all).is_some_and(|all| Some(&all) != call(&called.order).as_ref());
            // ("At eight. Jay, pause the music": an answer to somebody, and an order.)
            let answered = || ['.', '!', '?', '…'].iter().any(|end| text.contains(&format!("{}{end}", called.before)));
            if waits_for_a_moment(&called.before, &called.order) || called.timed() && !answered() || !whole.matched && tied() {
                return (!whole.matched).then_some(all);
            }
        }
        // ("Set a timer for ten minutes. For the pizza.", "Open Discord. On the left monitor.")
        if called.front && called.rest.split_whitespace().next().is_some_and(|more| GOES_ON.contains(&clean(more).as_str())) {
            let joined = format!("{} {}", called.order, called.rest.trim_end_matches(is_punct));
            if call(&joined).is_some_and(|all| Some(&all) != call(&called.order).as_ref()) {
                return Some(joined);
            }
        }
        if called.more {
            // ("…, Jay, pause and open Discord, my mum is calling": each order, not the talk behind them.)
            let (mut orders, mut rest, mut more) = (called.order.clone(), called.rest.clone(), true);
            while more {
                let next = rest.split_whitespace().skip_while(|word| matches!(clean(word).as_str(), "" | "and" | "then" | "und" | "dann" | "also")).collect::<Vec<_>>().join(" ");
                let Some((found, _)) = order_in(&next, !called.front, true) else {
                    return if called.front { crate::brain::stands_alone(&called.order).then_some(orders) } else { Some(format!("{orders} {rest}")) };
                };
                (orders, rest, more) = (format!("{orders} and {}", found.order), found.rest, found.more);
            }
            return Some(orders);
        }
        // ("The first level is easy, Jay, pause, but the second …, and then, Jay, next song, you have to …")
        let further = self.called_in(&called.rest, Heard::Whole).filter(|next| call(&next.order) != call(&called.order));
        Some(further.map_or(called.order.clone(), |next| format!("{} and {}", called.order, next.order)))
    }

    /// His name in front of what was said, after a greeting or two ("Jay, open Spotify", "Hey
    /// JAI what time is it"), or after one stray word where it is set off ("In Jay, can you show
    /// me my storage?"); and how near anything there came to it.
    fn in_front(&self, words: &[&str]) -> (f64, Option<WakeMatch>) {
        let cleaned: Vec<String> = words.iter().map(|w| clean(w)).collect();
        let start = greetings(&cleaned);
        let mut best = 0.0f64;
        for i in start..(start + 2).min(words.len()) {
            let Some((n, form, score)) = self.name_at(&cleaned, i).filter(|_| !possessive(words[i])) else { continue };
            // (A soft name is the very first word of something short, or it is the word it is.)
            if self.soft.contains(&cleaned[i]) && (i != start || words.len() - start > SOFT_WORDS) {
                continue;
            }
            best = best.max(score);
            let last = i + n - 1;
            let paused = words[last].ends_with([',', '.', '!', '?', ':', ';']);
            // Keep a trailing '?' (questions read differently), drop '.'/'!'. With his name as
            // the subject the recogniser writes an order as a report ("Jay opened the mixer").
            let rest = words[last + 1..].join(" ");
            let rest = rest.trim_start_matches(is_punct).trim_end_matches(|c: char| c.is_whitespace() || matches!(c, '.' | '!' | ',' | ';' | ':'));
            // (A stray word counts only before a name that is set off and followed by the order:
            // "close JAI." names him as its object.)
            if i > start && !(paused && form == Form::Sure && !rest.is_empty()) {
                continue;
            }
            let mut command = crate::typos::imperative_after_name(rest);
            // ("Good morning, Jay": the greeting is what was said.)
            if form == Form::Sure && command.is_empty() && cleaned[..i].iter().any(|w| matches!(w.as_str(), "morning" | "morgen" | "evening" | "abend" | "tag")) {
                command = words[..i].join(" ").trim_end_matches(is_punct).to_string();
            }
            let told = !paused && command != rest && rest.split(' ').next().is_some_and(|did| did.ends_with("ed")) && command.split_whitespace().any(|w| OVER.contains(&clean(w).as_str()));
            let his = match form {
                Form::Sure => command.is_empty() || paused || !told && for_him(&command),
                _ => !command.is_empty() && his_order(&command),
            };
            if his {
                return (best, Some(WakeMatch { matched: true, score, word: named(&words[i..i + n]), command }));
            }
        }
        (best, None)
    }
}

/// Up to three leading greetings and fillers ("Hey", "Okay so", "Guten Morgen").
fn greetings(cleaned: &[String]) -> usize {
    // ("Good night, Jay", "good job, Jay": that "good" begins what is said.)
    let greets = |i: usize| GREETINGS.contains(&cleaned[i].as_str()) && (!matches!(cleaned[i].as_str(), "good" | "guten") || cleaned.get(i + 1).is_some_and(|next| GREETINGS.contains(&next.as_str())));
    (0..cleaned.len().min(3)).take_while(|&i| greets(i)).count()
}

fn is_punct(c: char) -> bool {
    c.is_whitespace() || matches!(c, ',' | '.' | ':' | ';' | '-' | '!' | '?')
}

/// A possessive is a mention ("Jay's playlist").
fn possessive(word: &str) -> bool {
    word.trim_end_matches(|c: char| !c.is_alphanumeric()).to_lowercase().ends_with("'s") || word.to_lowercase().contains("’s")
}

/// The name as it was written, without what stands around it.
fn named(words: &[&str]) -> String {
    words.join(" ").trim_matches(|c: char| !c.is_alphanumeric()).to_string()
}

/// Whether the word right in front of his name at the end of `head` makes the sentence one about him: "… a feature I'll never use
/// with Jay", "das ist Jay", "the thing is called Jay". (He answered Sir's talk with a friend, 2027-01-01.)
fn about_him(before: &str, head: &str, question: bool) -> bool {
    if OBJECT_BEFORE.contains(&before) {
        return !asks_where_it_is(head);
    }
    // ("Es ist so dunkel, mach das Licht an Jay": the last clause tells it.)
    let last = head.rsplit(['.', '!', '?', '…']).next().unwrap_or(head);
    let last = last.rsplit(',').next().filter(|clause| clause.split_whitespace().nth(1).is_some()).unwrap_or(last).trim();
    let words: Vec<String> = last.split_whitespace().map(clean).collect();
    let says = |said: &[&str]| words.iter().any(|w| said.contains(&w.as_str()));
    let says_you = says(&["you", "your", "du", "dich", "dir", "dein", "deine"]);
    let opens = words.iter().map(String::as_str).find(|w| !FILLERS.contains(w)).unwrap_or("");
    // (Who tells it comes first. "I have what I need Jay" is told to him.)
    let tells = || TELLERS.contains(&opens) && !says(&["what", "was", "that", "which", "dass", "wenn", "if", "when", "because", "weil", "where", "wo", "how", "wie"]);
    // ("I rely on Jay", "das liegt an Jay": what is told. "Come on Jay", "what's going on Jay?": to him.)
    let of = || tells() || matches!(opens, "it" | "that" | "this" | "das" | "es" | "alles" | "everything");
    // ("Ich habe ja Jay." "Frag doch einfach mal Jay": whoever is told to ask him is somebody else.)
    let at = words.iter().rposition(|w| !matches!(w.as_str(), "ja" | "doch" | "halt" | "auch" | "jetzt" | "schon" | "mal" | "einfach" | "now" | "already" | "just")).unwrap_or(0);
    // ("Ich habe eine Frage Jay", "I passed my test Jay": a thing, and no verb.)
    const ITS: &[&str] = &["a", "an", "the", "my", "our", "this", "another", "no", "one", "some", "in", "of", "ein", "eine", "einen", "mein", "meine", "meinen", "die", "der", "den", "das", "keine", "kein", "noch"];
    let verb = words.get(at).map(String::as_str).filter(|_| at == 0 || !ITS.contains(&words[at - 1].as_str())).unwrap_or("");
    let names = || says(&["heißt", "heißen", "hieß", "named", "called", "genannt", "nenne", "nennen", "nennt", "nannte"]);
    !question && !says_you && (DONE_TO.contains(&verb) && tells() || matches!(verb, "frag" | "ask") || (PARTICLES.contains(&before) && of() || names()) && !his_order(last))
}

/// "Show me where my keyboard is Jay", "tell me what the time is Jay": the question ends in
/// "is", and he is who is asked, not what it is ("My best friend is Jay").
fn asks_where_it_is(head: &str) -> bool {
    static ASKED: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| {
        crate::pattern::Regex::new(concat!(
            r"(?i)\b(?:(?:where|when|how)|(?:show|tell|say|check|remember|know|find|look|explain|describe|see|wonder)\b.*\b(?:what|who|which|whether|if|why))\s+\S.*\s(?:is|was)$",
            // (In German the verb ends its clause: "… was ein Quasar ist Jay". "Wie cool ist Jay" is about him.)
            r"|\b(?:wo|wann|was|wer|wen|wem|ob|wenn|weil|dass|warum|wieso|welche[mnrs]?|solange|bis|bevor|nachdem|sobald|falls|wie\s+\S+)\s+\S.*\s(?:ist|war|sind)$",
            r"|\bwie\s+(?:das|es|dies)\s(?:ist|war)$"
        ))
        .expect("an indirect question")
    });
    ASKED.is_match(head)
}

/// "Jay the new one is louder" → "Jay, the new one is louder": his name in front with the pause
/// the recogniser heard after it a moment before, while the sentence was still being said.
pub fn set_off(text: &str) -> Option<String> {
    let (name, rest) = text.trim().split_once(char::is_whitespace)?;
    real_name_word(name).then(|| format!("{}, {rest}", name.trim_end_matches(|c: char| !c.is_alphanumeric())))
}

/// A word the recogniser writes for his name in an accented voice: a "th", "d", "t", "ch", "sh"
/// or "z" where the "J" was, and the same vowel ("They", "Day", "Tay", "Chay", "Shay"). Seen in
/// Sir's voice on 2026-11-12: "They" eleven times, "Day" once.
pub fn accent_form(word: &str) -> bool {
    static FORM: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| crate::pattern::Regex::new(r"^(?:th|d|t|ch|sh|tsch|dsch|z|dz)(?:ay|ey|ai|ei|ae|aye)$").expect("the accent forms"));
    FORM.is_match(word)
}

/// Whether a word is his name as it is written, or a near miss of it (not a word that merely
/// stands for it in an accented voice: "They", "Day").
pub fn real_name_word(word: &str) -> bool {
    static BUILT_IN: std::sync::LazyLock<WakeWordMatcher> = std::sync::LazyLock::new(|| WakeWordMatcher::new(&[], 0.8));
    let w = clean(word);
    !w.is_empty() && BUILT_IN.form(&w).0 != Form::None
}

/// Whether a word sounds as his name does, however it is spelt ("JAI", "Jaye", "Dschey").
pub fn sounds_like_jay(word: &str) -> bool {
    SOUNDS.contains(&phonetic(word).as_str())
}

/// Whether a word can stand where his name stands: his name, a near miss of it, or how it
/// arrives in an accented voice.
pub fn name_word(word: &str) -> bool {
    static BUILT_IN: std::sync::LazyLock<WakeWordMatcher> = std::sync::LazyLock::new(|| WakeWordMatcher::new(&[], 0.8));
    let w = clean(word);
    !w.is_empty() && (BUILT_IN.form(&w).0 != Form::None || accent_form(&w))
}

/// What follows the name without a pause is plainly for him: an order, a question to him, a
/// polite request, or anything the fast path knows. ("Jay said he'd come", "Jay is late" are
/// about someone.)
fn for_him(rest: &str) -> bool {
    let plain: Vec<String> = rest.split_whitespace().map(clean).filter(|w| !w.is_empty()).collect();
    let polite = plain.first().is_some_and(|w| matches!(w.as_str(), "please" | "bitte"));
    let from = plain.iter().position(|w| !matches!(w.as_str(), "please" | "bitte" | "hey" | "ok" | "okay" | "now" | "so")).unwrap_or(plain.len());
    let Some(first) = plain.get(from).map(String::as_str) else { return polite };
    let second = plain.get(from + 1).map(String::as_str).unwrap_or("");
    const ASKS: &[&str] = &["what", "whats", "when", "where", "wheres", "who", "whos", "why", "which", "how", "hows", "wie", "wann", "wo", "was", "wer", "warum", "welche", "welcher", "welches", "wieviel"];
    // Another subject right after his name: he is who it is told ("Jay I'm going to eat").
    const TELLS: &[&str] = &[
        "i", "im", "ive", "ill", "id", "we", "were", "weve", "you", "youre", "it", "its", "this", "that", "thats", "there", "theres", "these", "those", "my", "the", "our", "your", "lets",
        "ich", "wir", "du", "es", "das", "mein", "meine", "meinen", "dein", "deine", "dieser", "diese", "dieses", "hier", "lass", "lasst",
    ];
    polite
        || (first != "just" && crate::ears::COMMAND_VERBS.contains(&first))
        || ASKS.contains(&first)
        || (TELLS.contains(&first) && !second.is_empty())
        || matches!((first, second), ("can" | "could" | "would" | "will" | "do" | "are" | "have" | "did" | "should" | "may", "you" | "i" | "we") | ("kannst" | "könntest" | "würdest" | "hast" | "bist" | "machst", "du"))
        || his_order(rest)
}

/// "Jaymute," → "Jay mute,": his name written together with the first word of an order, among
/// the first words of what was heard (the recogniser does that with a one-syllable name said
/// without a pause: "JaySystem status.", "J-Pause,", "Jmute"). Only in front of an order he
/// knows: "JayKaey" (Sir's handle), "Jaywalking", "Jaipur", "JList" and "Just open …" stay as
/// they are. `within` talk it may be any word, and talk may follow the order.
fn unglue(transcript: &str, within: bool) -> Option<String> {
    // His name as the word begins, longest first; a bare "J" needs more behind it (below).
    const WRITTEN: &[&str] = &["jaey", "jay", "jai", "j"];
    let words: Vec<&str> = transcript.split_whitespace().collect();
    for (i, word) in words.iter().enumerate().take(if within { words.len() } else { 3 }) {
        let lead = word.len() - word.trim_start_matches(|c: char| !c.is_alphanumeric()).len();
        let core = word[lead..].trim_end_matches(|c: char| !c.is_alphanumeric());
        let (lower, whole) = (core.to_lowercase(), clean(word));
        // A word that is a name by itself ("Jay", "Jake", Sir's handle) is not two words.
        if NOT_HIM.contains(&whole.as_str()) || NEAR.contains(&whole.as_str()) || SOUNDS.contains(&phonetic(&whole).as_str()) {
            continue;
        }
        // (ASCII on both sides: the cut is at the same byte in the word as it was written.)
        let Some(name) = WRITTEN.iter().find(|n| lower.starts_with(**n) && core.is_char_boundary(n.len())) else { continue };
        let hyphen = core[name.len()..].starts_with('-');
        let cut = lead + name.len() + usize::from(hyphen);
        let tail = clean(&word[cut..]);
        let run_into = RUN_INTO.iter().find(|(heard, _)| tail == *heard);
        if run_into.is_none() && (tail.chars().count() < 3 || HANDLE_TAIL.contains(&tail.as_str()) || !tail.starts_with(|c: char| c.is_alphabetic())) {
            continue;
        }
        let verb = tail != "just" && crate::ears::COMMAND_VERBS.contains(&tail.as_str());
        // The order as it goes on after his name (the word keeps its own punctuation).
        let first = run_into.map_or(word[cut..].to_string(), |(_, meant)| format!("{meant}{}", word[cut..].trim_start_matches(char::is_alphanumeric)));
        let order: Vec<&str> = std::iter::once(first.as_str()).chain(words[i + 1..].iter().copied()).collect();
        let known = || (if within { 1..=order.len().min(4) } else { order.len()..=order.len() }).any(|n| his_order(order[..n].join(" ").trim_end_matches([',', ';', ':', '.', '!'])));
        let his = match (*name, hyphen) {
            _ if run_into.is_some() => known(),
            // "Jmute": one of his verbs, and the whole of it an order ("JList is a Swing class").
            ("j", false) => verb && known(),
            // "J-System status.": the recogniser set the name off itself.
            ("j", true) => known(),
            _ => verb || (tail.chars().count() >= 4 && known()),
        };
        if his {
            let before = words[..i].join(" ");
            return Some(format!("{before} {}Jay {}", &word[..lead], order.join(" ")).trim().to_string());
        }
    }
    None
}

/// What follows his name, as an order, where the words were heard on their own: a report ("Jay
/// paused. He said …", "Jay macht die Musik leise") is one, and so is what the recogniser makes
/// of the German "Pause" when it takes it for English.
fn as_ordered(rest: &str) -> String {
    const TOLD: &[(&str, &str)] = &[
        ("macht", "mach"), ("machte", "mach"), ("pausiert", "pausiere"), ("pausierte", "pausiere"), ("schaltet", "schalte"), ("dreht", "dreh"), ("spielt", "spiel"), ("stellt", "stell"), ("setzt", "setz"), ("skippt", "skip"),
        ("überspringt", "überspring"), ("wechselt", "wechsle"), ("paws", "pause"), ("pauso", "pause"), ("pausa", "pause"), ("pauser", "pause"),
    ];
    let (first, tail) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
    let bare = first.trim_end_matches(is_punct);
    let said = bare.to_lowercase();
    let order = match TOLD.iter().find(|(told, _)| *told == said) {
        Some((_, order)) => order.to_string(),
        None => crate::typos::imperative_after_name(&format!("{said} x")).trim_end_matches(" x").to_string(),
    };
    if order == said { rest.to_string() } else { format!("{order}{} {tail}", &first[bare.len()..]).trim_end().to_string() }
}

/// Whether what follows an order to him is for him as well: a further order, or a question that
/// is not put to somebody ("why is the sky blue?", not "what did you say?").
fn asks_him(rest: &str) -> bool {
    const YOU: &[&str] = &["you", "your", "youre", "yours", "du", "dich", "dir", "dein", "deine", "ihr", "euch"];
    let words: Vec<String> = rest.split_whitespace().map(clean).filter(|w| !w.is_empty()).collect();
    let led = words.iter().take_while(|w| matches!(w.as_str(), "and" | "then" | "also" | "so" | "please" | "und" | "dann" | "bitte")).count();
    let words = &words[led..];
    let Some(first) = words.first().map(String::as_str) else { return false };
    let second = words.get(1).map_or("", String::as_str);
    // ("Und dann hab ich ihm gesagt" is no question, and "sorry, what?" one to somebody else.)
    let asks = words.len() > 2 && (rest.contains('?') || led == 0 && (first.starts_with('w') || first == "how"));
    crate::ears::COMMAND_VERBS.contains(&first)
        || sounds_like_jay(first)
        || matches!((first, second), ("can" | "could" | "would" | "will", "you") | ("kannst" | "könntest" | "würdest", "du"))
        || asks && crate::ears::QUESTION_WORDS.contains(&first) && !words.iter().any(|w| YOU.contains(&w.as_str()))
}

/// "What did you say?", "was hast du gesagt?": asked of whoever was talking, not of him.
fn asks_back(text: &str) -> bool {
    let words: Vec<String> = text.split_whitespace().map(clean).collect();
    let has = |w: &str| words.iter().any(|x| x == w);
    has("what") && has("you") && ["say", "said", "saying", "mean", "meant"].iter().any(|w| has(w)) || has("was") && has("du") && ["gesagt", "sagst", "sagtest", "meinst", "meintest", "gemeint"].iter().any(|w| has(w))
}


/// "When the ad comes, Jay, pause the music.": what stands before his name says when, and he asks if he
/// cannot tell that moment. (Of the past, or as a manner of speaking, it is talk he was called in: "When
/// the teacher walked in, Jay, pause", "if you ask me, Jay, pause".)
fn waits_for_a_moment(before: &str, order: &str) -> bool {
    const PAST: &[&str] = &[
        "was", "were", "had", "got", "came", "went", "did", "didnt", "said", "saw", "told", "left", "took", "made", "found", "heard", "met", "ran", "sat", "stood", "began", "broke", "brought", "bought", "caught", "drove",
        "ate", "fell", "felt", "forgot", "gave", "grew", "kept", "knew", "lost", "rode", "rang", "slept", "spoke", "spent", "thought", "threw", "woke", "won", "wore", "wrote", "couldnt", "wasnt", "war", "waren", "hatte",
        "hatten", "kam", "kamen", "ging", "gingen", "sagte", "wollte", "konnte", "musste",
    ];
    // ("When the game is lost", "once I have finished": that lies ahead.)
    const IS: &[&str] = &["is", "are", "am", "im", "its", "hes", "shes", "youre", "were", "theyre", "be", "been", "get", "gets", "has", "have", "ive", "youve", "weve", "theyve", "nobody", "the", "a"];
    const NO_VERB: &[&str] = &["need", "feed", "speed", "seed", "breed", "indeed", "hundred", "exceed", "succeed", "proceed"];
    const MANNER: &[&str] = &[
        "you ask me", "you know", "you will", "you think about", "you want to know", "you want my", "i remember", "i recall", "im honest", "im being honest", "im not mistaken", "im right", "i may", "i can say", "you like it or not", "du mich fragst",
        "du weißt", "du verstehst", "ich ehrlich bin", "ich mich recht", "ich mich richtig", "ich mich nicht", "ich mir das", "ich mir nicht", "man bedenkt", "du mir nicht glaubst",
    ];

    let words: Vec<String> = before.split_whitespace().map(clean).filter(|w| !w.is_empty()).collect();
    let past = |at: usize| {
        let word = words[at].as_str();
        !IS.contains(&words[at - 1].as_str()) && (PAST.contains(&word) || word.len() > 4 && word.ends_with("ed") && !NO_VERB.contains(&word))
    };
    let said = words.get(1..).unwrap_or_default().join(" ");
    let talk = (2..words.len()).any(past) || MANNER.iter().any(|manner| said.starts_with(manner));
    !talk && crate::later::unheard_moment(&format!("{before}, {}", order.trim())).is_some()
}

/// The song an order wants by its name.
fn song_in(asked: &crate::brain::Asked) -> Option<String> {
    let args = asked.call.strip_prefix("control_music ").filter(|_| !asked.plain)?;
    Some(serde_json::from_str::<serde_json::Value>(args).ok()?["song_name"].as_str()?.to_string())
}

/// Whether "my mum is calling" or its like begins at `n`, behind a comma.
fn tells(words: &[&str], n: usize) -> bool {
    let word = |k: usize| words.get(k).map(|w| clean(w)).unwrap_or_default();
    words[n - 1].ends_with(is_punct) && WHOSE.contains(&word(n).as_str()) && (n + 2..n + 5).any(|k| FARES.contains(&word(k).as_str()))
}

/// What `order` asks of him. (A song may be called anything, but "play the next song and today I
/// am tired" is an order and talk, unless a song of his has that name.)
fn asked_of(order: &str) -> Option<crate::brain::Asked> {
    let asked = crate::brain::asked_of(order)?;
    let song = song_in(&asked);
    let words: Vec<&str> = order.split_whitespace().collect();
    let talk = |at: usize| {
        let word = |at: usize| words.get(at).map(|w| clean(w)).unwrap_or_default();
        words[at - 1].ends_with(['.', '!', '?', '…']) || TALK.contains(&word(at).as_str()) || word(at) == "that" && (at + 1 == words.len() || TOLD.contains(&word(at + 1).as_str()))
    };
    let over = |at: usize| {
        let tells = tells(&words, at);
        (tells || talk(at)) && crate::brain::asked_of(words[..at].join(" ").trim_end_matches(is_punct)).is_some_and(|short| short.plain || tells && song_in(&short).is_some())
    };
    // ("Play" alone is one, but "play Hey Jude" no talk behind it.)
    let title = |song: &str| (1..words.len()).filter(|at| *at > 1 || words[0].ends_with(['.', '!', '?', '…'])).any(over) && crate::music::called(song).is_none();
    (!song.as_deref().is_some_and(title)).then_some(asked)
}

/// The order `rest` begins with, without the talk behind it, and what it asks. `within`: talk
/// stood in front of it too, so that a plain order needs no border behind it. (What is said to him
/// from the first word on goes on for him unless it plainly does not: "close it", "unzip the file I
/// just got", "what did I ask you?" are whole.) `all`: nothing more is on its way.
fn order_in(rest: &str, within: bool, all: bool) -> Option<(Called, crate::brain::Asked)> {
    let words: Vec<&str> = rest.split_whitespace().collect();
    let sentence = words.iter().position(|w| w.ends_with(['.', '!', '?', '…'])).map_or(words.len(), |i| i + 1);
    let plain = |n: usize| {
        let question = words[n - 1].ends_with('?');
        let said: Vec<&str> = words[..n].iter().map(|w| w.trim_end_matches([',', ';', ':', '.', '!', '?', '…', '-'])).collect();
        format!("{}{}", said.join(" "), if question { "?" } else { "" })
    };
    let next = |n: usize| words.get(n).map(|w| clean(w)).unwrap_or_default();
    let links = |n: usize| matches!(next(n).as_str(), "and" | "then" | "but" | "so" | "und" | "dann" | "aber" | "also");
    if NO_ORDER.contains(&next(0).as_str()) || ASKS_FIRST.contains(&next(0).as_str()) && next(1) != "you" {
        return None;
    }
    // ("…, Jay, turn the volume down, it crashes …": with a new clause a plain order is over, and
    // so is a song's name, unless one of his goes on like that: "Baby, It's Cold Outside".)
    let most = sentence.min(ORDER_MOST);
    let his_song = |n: usize| (n + 1..=most).any(|m| crate::brain::asked_of(&plain(m)).and_then(|all| song_in(&all)).is_some_and(|song| crate::music::called(&song).is_some()));
    let talks = |n: usize| TALK.contains(&next(n).as_str()) || tells(&words, n);
    let over = |n: &usize| words[n - 1].ends_with(is_punct) && talks(*n) && crate::brain::asked_of(&plain(*n)).is_some_and(|asked| asked.plain || asked.named || song_in(&asked).is_some() && !his_song(*n));
    let most = (1..most).find(|n| (within || tells(&words, *n)) && over(n)).unwrap_or(most);
    // ("Open Discord and" is no order: what links two of them belongs to the second.)
    (1..=most).rev().filter(|n| !links(n - 1)).find_map(|n| {
        let asked = asked_of(&plain(n))?;
        let stops = n == words.len() || words[n - 1].ends_with(is_punct);
        let more = next(n);
        let ended = words[n - 1].ends_with(['.', '!', '?', '…']);
        let link = (n..words.len()).take_while(|k| links(*k)).count();
        let border = if within {
            // ("Stop it", "next week", "pause menu": one word is his only where the talk plainly goes on.)
            let halts = matches!(plain(n).to_lowercase().as_str(), "pause" | "stop" | "stopp" | "mute" | "unmute" | "halt") && GOES_ON.contains(&more.as_str()) && !matches!(more.as_str(), "a" | "the" | "ein" | "eine" | "of" | "with" | "mit" | "von");
            stops || talks(n) || halts || n > 1 && (asked.plain || asked.named)
        } else {
            let day = usize::from(asked.plain && SOME_DAY.contains(&next(n + link).as_str()));
            let did = usize::from(DID.contains(&next(n + link + day).as_str()));
            let told = link > 0 && TOLD.contains(&next(n + link + day + did).as_str());
            // ("Pause because I want to hear him": a reason changes nothing.)
            let reason = asked.plain && matches!(more.as_str(), "because" | "cause" | "cuz" | "weil" | "denn");
            n == words.len() || ended || stops && talks(n) || reason || told || asks_back(&words[n..].join(" "))
        };
        if !border {
            return None;
        }
        // The shortest beginning that says the same: what is behind it is talk. ("It" is not.)
        let same = |m: usize| crate::brain::asked_of(&plain(m)).is_some_and(|a| a.call == asked.call);
        let ends = |m: usize| (words[m - 1].ends_with(is_punct) || talks(m)) && !(m == 1 && matches!(next(m).as_str(), "it" | "its" | "that" | "thats" | "das" | "es" | "sie"));
        let least = (1..n).find(|m| !asked.call.is_empty() && ends(*m) && same(*m)).unwrap_or(n);
        // ("Pause. Just a second, my mum is calling": an order has to follow, or may be on its way.)
        let more_of = words.get(n + link..).unwrap_or_default();
        let further = crate::ears::COMMAND_VERBS.contains(&next(n + link).as_str())
            && (!all && more_of.len() < 4 || (1..=more_of.len().min(8)).any(|k| asked_of(more_of[..k].join(" ").trim_end_matches(is_punct)).is_some_and(|asked| !asked.call.is_empty())));
        let behind = words.len() - n;
        let open = link == behind || !ended && GOES_ON.contains(&more.as_str());
        let settled = !open && !further && (behind >= 2 && (ended || talks(n)) || behind >= 4);
        Some((Called { order: plain(least), before: String::new(), rest: words[n..].join(" "), more: further, settled, front: !within, plain: asked.plain, behind: false }, asked))
    })
}

/// An order he knows, as it was heard or as the dispatcher will read it: one the recogniser
/// misheard ("Tugglespan Mode", "said this called the 80%", "Watts Open") is still an order.
pub(crate) fn his_order(text: &str) -> bool {
    crate::ears::known_command(text) || crate::ears::known_command(&crate::typos::normalize_user_input_typos(text))
        // (His own orders read before the parser, and a protocol's phrase: "Jay party lyrics mode"
        // said without a pause was dropped as no order of his, jai.log 2026-12-15.)
        || crate::brain::own_sound_order(text).is_some()
        || crate::protocols::his_phrase(text).is_some()
}

/// "Jay use all Monitons. Jay use all Mon": the recogniser said the order twice, the second time
/// cut off. The cut-off repeat (it starts with the first word again and is a prefix of the
/// first) is dropped, so the order is read once. One word alone is a repeat only behind the end
/// of a sentence ("Jay pause. Jay"): "On Friday at six turn the music on" ends as it began, and
/// what a joining word leads to is meant ("close Discord, open Steam and then close Discord").
fn drop_echo(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    let first = words.first().map(|w| clean(w)).unwrap_or_default();
    let joins = |word: &str| matches!(clean(word).as_str(), "and" | "then" | "or" | "if" | "when" | "und" | "dann" | "oder" | "ob" | "wenn");
    for j in 2..words.len() {
        if first.is_empty() || clean(words[j]) != first || words.len() - j > j || joins(words[j - 1]) || words.len() - j == 1 && !words[j - 1].ends_with(['.', '!', '?', '…']) {
            continue;
        }
        if words[j..].iter().zip(&words[..j]).all(|(t, h)| clean(h).starts_with(&clean(t))) {
            return words[..j].join(" ");
        }
    }
    text.to_string()
}

/// What was heard with his name as it is written for the parsers: "Jay, wake up" and "wake up,
/// J.A.I." become "JAI, wake up" (lists of fixed phrases know that one spelling). Anything not
/// said to him by name stays as it is.
pub fn canon(text: &str) -> String {
    let text = &drop_echo(text);
    static BUILT_IN: std::sync::LazyLock<WakeWordMatcher> = std::sync::LazyLock::new(|| WakeWordMatcher::new(&[], 0.8));
    // Spelt with its stops it is one word wherever it stands ("close J.A.I." → "close JAI").
    static SPELT: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| crate::pattern::Regex::new(r"(?i)\bJ\.\s?A\.\s?I\b\.?").expect("the spelt name"));
    let text = SPELT.replace_all(text, |c: &regex::Captures| if c[0].ends_with('.') && text[c.get(0).map_or(0, |m| m.end())..].trim().is_empty() { format!("{NAME}.") } else { NAME.to_string() });
    let text = text.as_ref();
    let (m, named_in_order) = BUILT_IN.locate(text);
    if !m.matched {
        return text.to_string();
    }
    // An order that names him keeps its words ("switch back to Jay"): only the spelling changes.
    if named_in_order {
        let mut words: Vec<&str> = m.command.split_whitespace().collect();
        words.truncate(words.len().saturating_sub(m.word.split_whitespace().count().max(1)));
        return format!("{} {NAME}", words.join(" ")).trim().to_string();
    }
    if m.command.is_empty() { NAME.to_string() } else { format!("{NAME}, {}", m.command) }
}

/// An order without his name in front, as a spoken one reaches the brain.
pub(crate) fn unnamed(text: &str) -> &str {
    text.strip_prefix(NAME).and_then(|order| order.strip_prefix(", ")).filter(|order| !order.is_empty()).unwrap_or(text)
}

fn clean(word: &str) -> String {
    word.trim().to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// Collapses German/English spellings of the same sounds: dsch/tsch/sch/ch/sh/zh → j,
/// w → v, ph → f, z/ß → s, non-rhotic "ar" → "a", doubled letters → single.
pub fn phonetic(word: &str) -> String {
    let mut s = clean(word);
    for (from, to) in [
        ("dsch", "j"), ("tsch", "j"), ("sch", "j"), ("ch", "j"), ("sh", "j"), ("zh", "j"), ("dj", "j"),
        ("ph", "f"), ("ß", "s"), ("z", "s"), ("w", "v"), ("ä", "e"), ("ö", "o"), ("ü", "u"), ("ie", "i"),
        ("ee", "i"), ("ah", "a"), ("ar", "a"), ("er", "a"), ("ur", "a"),
    ] {
        s = s.replace(from, to);
    }
    if let Some(rest) = s.strip_prefix('y') {
        s = format!("j{rest}");
    }
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if !out.ends_with(c) {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cut_off_repeat_of_the_order_is_dropped() {
        assert_eq!(canon("Jay use all Monitons. Jay use all Mon"), "JAI, use all Monitons");
        assert_eq!(canon("Jay pause. Jay"), "JAI, pause");
        // A real second sentence stays, and so does text with no echo.
        assert_eq!(drop_echo("Jay pause. Jay what time is it"), "Jay pause. Jay what time is it");
        assert_eq!(canon("Jay."), "JAI");
        // A greeting with his name is the greeting, and "good" may begin something else.
        for (said, heard) in [("Good morning, Jay.", "JAI, Good morning"), ("Hey Jay", "JAI"), ("Good night, Jay.", "JAI, Good night"), ("Good job, Jay", "JAI, Good job"), ("Guten Abend, Jay", "JAI, Guten Abend"), ("Good morning Jay, open the mixer", "JAI, open the mixer")] {
            assert_eq!(canon(said), heard, "{said}");
        }
        // An order that ends as it began loses nothing.
        for whole in ["On Friday at six turn the music on", "Open Discord if it's not open", "Öffne den Mixer, wenn ich Discord öffne", "Two plus two", "Close Discord and open Steam and then close Discord"] {
            assert_eq!(canon(whole), whole);
        }
        assert_eq!((unnamed(&canon("Jay, mute Discord")), unnamed("JAI"), unnamed("JAI closed it")), ("mute Discord", "JAI", "JAI closed it"));
    }

    #[test]
    fn a_rough_ear_misses_no_name_and_lets_talk_pass() {
        let m = matcher();
        for his in [
            "Jay, pause.", "And Jay, activate party lyrics.", "What's the time, Jay?", "J.A.I., mute.", "Dschey, mach das Licht an.", "Jake, pause", "Hey Jade open the mixer",
            "Dre close yourself.", "Drey, open, glad.", "Drain, close yourself.", "Draider paddy's over.", "And drag the palace over.", "And Ray, it's time to party.", "They open the mixer.", "JGPT, wie spät ist es?",
        ] {
            assert!(m.may_be_named(his), "{his}");
        }
        for talk in [
            "Ja, ich komme gleich.", "Just push B, they're rotating.", "Jetzt wird das hier auch besser aussehen.", "Was macht ihr denn da drüben?", "The guy over there is one shot.", "Okay, I'm behind you.",
            "Jeder macht das so.", "Wir joinen jetzt.", "", "...",
        ] {
            assert!(!m.may_be_named(talk), "{talk}");
        }
    }

    #[test]
    fn in_sirs_own_voice_his_name_is_known_as_it_arrives() {
        let m = matcher();
        // Without the voice print's word for it: never.
        assert!(!m.evaluate("They open the mixer.").matched);
        // In his voice: the first word of a short order he knows.
        let (hit, word) = m.evaluate_in_his_voice("They open the mixer.");
        assert!(hit.matched && word.as_deref() == Some("they"), "{hit:?}");
        assert_eq!(hit.command.to_lowercase(), "open the mixer");
        let (hit, word) = m.evaluate_in_his_voice("Day what time is it?");
        assert!(hit.matched && word.as_deref() == Some("day"));
        // His voice does not make talk an order, nor a word in the middle his name.
        for text in ["They said the film was better than the book.", "I think they open the mixer.", "Day after day it rains.", "They are late again."] {
            assert!(!m.evaluate_in_his_voice(text).0.matched, "{text}");
        }
        // His real name needs no such help, and a soft name he has is not counted again.
        assert_eq!(m.evaluate_in_his_voice("Jay, open the mixer.").1, None);
        let knows = WakeWordMatcher::new(&["~they".to_string()], 0.8);
        let (hit, word) = knows.evaluate_in_his_voice("They open the mixer.");
        assert!(hit.matched && word.is_none());
        // The forms: the J as another consonant, the same vowel.
        for word in ["they", "day", "dey", "tay", "chay", "shay", "zay"] {
            assert!(accent_form(word) && name_word(word), "{word}");
        }
        for word in ["the", "hey", "play", "say", "today", "okay", "way", "kay", "yay", "tea", "die"] {
            assert!(!accent_form(word), "{word}");
        }
        assert!(name_word("Jay") && name_word("J") && name_word("Jake") && !name_word("open") && !name_word("JayKaey"));
    }

    #[test]
    fn a_soft_name_is_his_only_at_the_start_of_a_short_order_he_knows() {
        let m = WakeWordMatcher::new(&["~they".to_string(), "~day".to_string()], 0.8);
        let hit = m.evaluate("They open the mixer.");
        assert!(hit.matched, "an order he knows after the soft name");
        assert_eq!(hit.command.to_lowercase(), "open the mixer");
        assert!(m.evaluate("Day what time is it?").matched);
        // Not an order; not the first word; a long sentence; and without the set-up, never.
        assert!(!m.evaluate("They said the film was better than the book.").matched);
        assert!(!m.evaluate("I think they open the mixer.").matched);
        assert!(!m.evaluate("They open the mixer and then they all went home because it was late already.").matched);
        assert!(!WakeWordMatcher::new(&[], 0.8).evaluate("They open the mixer.").matched);
        // His real name is as sure as ever.
        assert!(m.evaluate("Jay, open the mixer.").matched);
    }

    /// What is cut out of talk (`JAI_CALLS=<file>`, one sentence a line; "alone " in front of one
    /// heard on its own): for lists of sentences without a new build.
    #[test]
    #[ignore = "reads the file JAI_CALLS names"]
    fn these_calls_in_talk() {
        let m = matcher();
        for line in std::fs::read_to_string(std::env::var("JAI_CALLS").expect("JAI_CALLS")).expect("the list").lines().filter(|l| !l.trim().is_empty()) {
            let (alone, text) = line.strip_prefix("alone ").map_or((false, line), |t| (true, t));
            if alone {
                println!("ALONE {:?} | {text}", m.called_in(text, Heard::Moment { first: false }));
            } else {
                println!("{} | {} | {text}", m.out_of_talk(text).map_or("-".into(), |order| format!("ONLY '{order}'")), if m.is_his(text) { "his" } else { "talk" });
            }
        }
    }

    /// An order in the middle of talk, heard on its own: as the recogniser writes such moments
    /// (made-up voices, the large model), reports among them.
    #[test]
    fn an_order_in_the_middle_of_talk_is_his() {
        let m = matcher();
        // (All that is wrong is told at once.)
        let wrong = std::cell::RefCell::new(String::new());
        let is = |found: Option<String>, wanted: Option<String>, said: &str| if found != wanted { *wrong.borrow_mut() += &format!("\n{said}: {found:?}, not {wanted:?}") };
        let some = |order: &str| Some(order.to_string());
        for (moment, order) in [
            ("then Jay, pause, he said he would rather", "pause"),
            ("so far Jay. Pause, because the others were", "Pause"),
            ("in the pool then Jay paused. He said he would", "pause"),
            ("say that, Jay mute the music. The second level is", "mute the music"),
            ("last summer and Jay next song it was raining", "next song"),
            ("a second Jay. Stop the music. What did you say", "Stop the music"),
            ("and then Jay turned the volume down. He gets", "turn the volume down"),
            ("left door, Jay, what time is it? You get to", "what time is it?"),
            ("not that Hard Jay skipped this song. You just", "skip this song"),
            ("is better, Jay opened Discord and I think he", "open Discord"),
            ("part here. Jay, turn it up because the guitar", "turn it up"),
            ("yesterday, Jay. Unmute my mic. We talked about", "Unmute my mic"),
            ("mean. Jay set the volume to 20. It is always", "set the volume to 20"),
            ("gesagt, Jay Pause, dass wir morgen erst", "Pause"),
            ("J-Pause, dass wir morgen erst fahren", "Pause"),
            ("GameJay turned the volume down, it crashed.", "turn the volume down"),
            ("beste Teil bisher. Jay, mach die Musik leiser, weil die", "mach die Musik leiser"),
            ("links gehst, Jay nächstes Lied, dann kommst du", "nächstes Lied"),
            ("Jay macht die Musik leiser, weil die anderen", "mach die Musik leiser"),
            ("Klausur Jay Musik aus und ich hab noch", "Musik aus"),
            ("ziehen, Jay wie spät ist es und dann geht", "wie spät ist es"),
            ("durch den Wind. Jay. Pause. Bis wir zu Hause", "Pause"),
            ("Jay, stop the music and open Discord, he said it", "stop the music and open Discord"),
        ] {
            is(m.called_in(moment, Heard::Moment { first: false }).map(|c| c.order), some(order), moment);
        }
        // Somebody of that name is spoken of.
        for moment in [
            "I told Jay to pause the game for a minute", "you know Jay can pause the music if you ask", "we asked Jay what time it is and he", "If Jay mutes the music I will be",
            "when Jay pauses the game everybody starts", "that he looks a bit like Jay next to that tall", "She said Jay stopped listening and shut down the PC", "is Jay coming to the party", "Mein Freund Jay öffnet Discord immer",
            "Ich war mit Jay in der Pause draußen", "Wenn Jay Pause macht, gehen wir raus", "Jay's music is so loud", "we went to the cinema last week", "Jay",
        ] {
            is(m.called_in(moment, Heard::Moment { first: false }).map(|c| c.order), None, moment);
        }
        // Whether what follows shows that the order is over.
        for (moment, settled) in [("Jay, pause", false), ("Jay, pause in", false), ("Jay, turn it up a", false), ("Jay, pause. He said", true), ("Jay next song it was raining", true), ("Jay, stop the music and open", false)] {
            is(m.called_in(moment, Heard::Moment { first: false }).map(|c| c.settled.to_string()), some(&settled.to_string()), moment);
        }
        // Nothing stood before his name: it goes on for him while it can.
        for (talk, order) in [
            ("I don't know why, but every time I open this game, Jay, turn the volume down, it crashes after about ten minutes.", "turn the volume down"),
            ("Jay play the next song and today I am totally tired.", "play the next song"),
            ("Jay, play the next song. Today I am totally tired.", "play the next song"),
            ("Well, he told me, Jay, play the next song, that it was raining the whole day.", "play the next song"),
            ("The first level is easy, Jay, play Shape of You, he said to me that it was raining.", "play Shape of You"),
            ("So I told him, Jay, play Hey Jude, he never listens.", "play Hey Jude"),
            ("So anyway, Jay, pause. Just a second, my mum is calling.", "pause"),
            ("Jay, pause. Just a second, my mum is calling.", "pause"),
            ("When the ad comes Jay pause the music.", "When the ad comes, pause the music"),
            ("When Discord closes Jay pause the music.", "When Discord closes, pause the music"),
            ("When I got home Jay pause the music.", "pause the music"),
            ("Jay, remind me to call Max at eight. Sorry, what were you saying?", "remind me to call Max at eight"),
            ("So anyway Jay set a timer for one hour and thirty minutes my mum is calling", "set a timer for one hour and thirty minutes"),
            ("So anyway, Jay, pause the music and open Discord, my mum is calling.", "pause the music and open Discord"),
            ("So anyway, Jay, play Highway to Hell, my mum is calling.", "play Highway to Hell"),
            ("Jay, play some music, my little brother just came in.", "play some music"),
            ("Jay, open Discord, my mum is calling.", "open Discord"),
            ("Und dann, Jay, öffne Discord, meine Mutter ruft an.", "öffne Discord"),
            ("So anyway, Jay, play Celine Dion, My Heart Will Go On.", "play Celine Dion My Heart Will Go On"),
            ("The first level is easy, Jay, pause. And open Discord, my mum is calling.", "pause and open Discord"),
            ("Jay, mach die Musik aus und dann hab ich ihm gesagt, dass es zu spät ist.", "mach die Musik aus"),
            ("One takes hours, and then Jaynex song you have to fight the boss.", "next song"),
            ("Can you pass me the salt? JNX Song.", "next Song"),
            ("The first level is easy, Jay, pause, but the second one takes hours, and then, Jay, next song, you have to fight the boss.", "pause and next song"),
            ("Yeah, Jay, next song, I said, Jay, next song, he never listens.", "next song"),
        ] {
            is(m.out_of_talk(talk), some(order), talk);
        }
        for (moment, settled) in [("Jay, pause. And then my dad tried to start it", true), ("Jay, pause because I want to hear what he says", true), ("Jay, text Max I'm late. The bus is slow today", false)] {
            is(m.called_in(moment, Heard::Moment { first: true }).map(|c| c.settled.to_string()), some(&settled.to_string()), moment);
        }
        for (moment, order) in [("Jay, open the file I just downloaded from the website", None), ("Jay, pause. And then my dad tried to start it", Some("pause")), ("Jay, close it", Some("close it")), ("Jay, mute the tab", None)] {
            is(m.called_in(moment, Heard::Moment { first: true }).map(|c| c.order), order.map(str::to_string), moment);
        }
        assert!(wrong.borrow().is_empty(), "{}", wrong.borrow());
    }

    /// A finished sentence that holds more than what was said to him.
    #[test]
    fn whoever_speaks_right_behind_him_is_not_heard_as_him() {
        let m = matcher();
        for (heard, order) in [
            ("Jay, how many days are there until the first of March? We went to the other side once. There is a small path behind the old mill. You can park right there.", Some("JAI, how many days are there until the first of March?")),
            ("Jay, turn the volume down a bit. And he seems much happier.", Some("JAI, turn the volume down a bit")),
            ("No, he left in spring. He is building kitchens. Jay, turn the volume down a bit. And he seems much happier.", Some("JAI, turn the volume down a bit")),
            ("You should call him. Next song, Jay. He will give you a fair price.", Some("JAI, Next song")),
            ("Turn it up, Jay. I know.", Some("JAI, Turn it up")), ("Pause, Jay. He said so.", Some("JAI, Pause")),
            // All of it is his.
            ("Jay, open Discord. Turn the music down.", Some("Jay, open Discord. Turn the music down.")),
            ("Jay, what time is it in New York?", Some("Jay, what time is it in New York?")),
            ("Next song, Jay.", Some("Next song, Jay.")), ("Set a timer for ten minutes, Jay. For the pizza.", Some("Set a timer for ten minutes, Jay. For the pizza.")),
            // None of it is.
            ("My brother jumped in and came out again after two seconds.", None),
            ("Jay.", None),
            ("We went to the other side once. There is a small path behind the old mill. You can park right there. Jay,", None),
            ("You can park right there. Jay,", None),
            ("How does a rainbow form? Jay?", Some("How does a rainbow form? Jay?")),
            ("We've got guests. What's the best way to chill a bottle of champagne quickly? Jay?", Some("We've got guests. What's the best way to chill a bottle of champagne quickly? Jay?")),
            ("Turn it up. I can't hear it. Jay.", Some("Turn it up. I can't hear it. Jay.")),
            ("He said so. Next song. Jay.", Some("JAI, Next song")),
        ] {
            assert_eq!(m.among_others(heard).map(|order| order.trim_end_matches('?').to_string()).as_deref(), order.map(|order| order.trim_end_matches('?')), "'{heard}'");
        }
    }

    #[test]
    fn talk_after_an_order_to_him_is_not_his() {
        let m = matcher();
        for (said, order) in [
            ("Jay, pause. What did you say?", Some("pause")),
            ("JAI, Pause. Was hast du gesagt?", Some("Pause")),
            ("Jay, pause and then he just laughed and walked away from me.", Some("pause")),
            ("Jay, mute the music. Sorry, what?", Some("mute the music")),
            ("Jay, open Discord, I want to talk to Max.", Some("open Discord")),
            ("Jay, set a timer for ten minutes. For the pizza.", Some("set a timer for ten minutes For the pizza")),
            ("Jay, next song. I really hate this one.", Some("next song")),
            ("Jay set a timer for 10 minutes. Or is it only for the boats and the fishing people?", Some("set a timer for 10 minutes")),
            ("Jay, mach die Musik leiser. Was hast du gesagt?", Some("mach die Musik leiser")),
            ("Jay, stop the music and open Discord. He is online already.", Some("stop the music and open Discord")),
            ("Jay, pause. Look at this.", Some("pause")),
            ("Jay, next song. Take your time, we have all day.", Some("next song")),
            ("Jay, stop. Give me a second, I am on my way.", Some("stop")),
            ("JAI, Pause. Zeig mal her.", Some("Pause")),
            ("We could meet at eight and then, Jay, pause, he said he would rather go tomorrow.", Some("pause")),
            ("Was hast du gesagt? Jay, Pause. Ich hab dich nicht gehört.", Some("Pause")),
            ("In ten minutes Jay pause the music", Some("In ten minutes, pause the music")),
            ("At eight. Jay, pause the music.", Some("pause the music")),
            ("See you at eight, Jay, pause the music.", Some("pause the music")),
            ("At eight, Jay, pause the music, we could go to the cinema.", Some("pause the music")),
            // All of it is his, or none of it.
            ("In ten minutes, Jay, pause the music.", None), ("At eight, Jay, lock the PC.", None), ("Um acht, Jay, mach die Musik aus.", None), ("Every evening at eight, Jay, turn on night light.", None), ("Until six, Jay, mute Discord.", None),
            ("Jay, pause.", None),
            ("Jay, pause the music and tell me a joke about cats", None),
            ("Jay, stop the music. Why is the sky blue?", None),
            ("Jay, pause. Open Discord.", None),
            ("Jay, write Max, my mum is calling.", None), ("Jay, take a note, my mum is calling at eight.", None), ("Jay, translate, my dog is hungry.", None),
            ("Jay, turn on night light. Make it warmer.", None),
            ("Jay, mute the music. Write Max that I am late.", None),
            ("Jay, pause. Give me an idea for what I could make for dinner.", None),
            ("Jay, next song. Make it a bit louder than this one.", None),
            ("Jay, what is the weather like and what should I wear?", None),
            ("Jay, remind me to call Max because he said he is ill", None),
            ("Jay, open Chrome, no, Firefox.", None),
            ("Thank you Jay, that's all for now, can you please close yourself without saying goodbye?", None),
            ("Play some music, Jay. Something calm.", None),
            ("Jay, why is the sky blue? I have always wondered.", None),
            ("Why is the sky blue, Jay? Thanks.", None), ("Jay, close it.", None), ("Jay, close it and open it again.", None), ("Jay, restart it", None), ("Jay, schließ das", None), ("Jay, mute the tab", None), ("Jay, unzip the file I just downloaded", None),
            ("Jay, pause the music for a moment.", None), ("Jay, spiel Jazz, wenn ich Minecraft öffne", None), ("Jay, play music until I fall asleep.", None), ("Jay, stop the music when it's over", None),
            ("Jay, put Discord on the left and the browser on the right.", None), ("Jay, what did I ask you yesterday?", None), ("Jay, what's on it?", None), ("Jay, close Discord. No, wait.", None),
            ("Jay, If 2 eggs make 5 pancakes, how many eggs do I need for 20 pancakes?", None), ("Jay, the volume is at 40, make it 60", None), ("Jay, was soll ich am Samstag anziehen, wenn es regnet?", None),
            ("We went there last summer and it was raining the whole time.", None),
            ("So we were sitting there and then Jay paused the music but nobody noticed it at all.", None),
        ] {
            assert_eq!(m.out_of_talk(said).as_deref(), order, "{said}");
        }
        // An order may stand in front of his name too, as a sentence of its own.
        for said in ["Open Discord. Turn the music down, Jay.", "What's the weather tomorrow? Set a timer for ten minutes, Jay.", "Why is the sky blue? Turn the music down, Jay."] {
            assert!(m.out_of_talk(said).is_none() && m.is_his(said), "{said}");
        }
        for (said, order) in [
            ("He said he might come later. Next song, Jay.", Some("Next song")), ("Next song, Jay. So what did he say?", Some("Next song")), ("I love that one! Turn it up, Jay. We could dance.", Some("Turn it up")),
            ("Have you seen it? What time is it, Jay?", Some("What time is it?")), ("Das war gut. Mach lauter, Jay.", Some("Mach lauter")),
            // It speaks of him, is none, goes on, or could do harm.
            ("He came along. I like Jay.", None), ("We went there. I told you, Jay.", None), ("So what. Don't play the next song, Jay.", None), ("That was it. Next song, Jay's favourite.", None),
            ("Good night all. Shut down the PC, Jay.", None), ("He came. What did you say, Jay?", None), ("What did you say, Jay? I did not hear it.", None),
        ] {
            assert_eq!(m.out_of_talk(said).as_deref(), order, "{said}");
        }
        // The moment before his name belongs to the order, unless it is a tale's.
        for said in ["When the ad comes, Jay, pause the music.", "If Max calls, Jay, pause the music.", "When the red light is turned on, Jay, pause the music."] {
            assert!(m.out_of_talk(said).is_none() && m.is_his(said), "{said}");
        }
        for (said, order) in [("When I got home, Jay, pause.", "pause"), ("When the teacher walked in, Jay, pause the music.", "pause the music"), ("If you ask me, Jay, pause the music.", "pause the music"), ("When the ad comes, Jay, pause, he said he would rather go", "pause")] {
            assert_eq!(m.out_of_talk(said).as_deref(), Some(order), "{said}");
        }
        for (said, his) in [
            ("Jay, why is the sky blue? I have always wondered.", true), ("He gets it wrong. Jay, close yourself.", true), ("Turn the music down, Jay.", true),
            ("So I told him, Jay, paused, he said he would rather go tomorrow.", false), ("Then Jay paused the music and nobody noticed.", false), ("We went there last summer.", false),
        ] {
            assert_eq!(m.is_his(said), his, "{said}");
        }
    }

    fn matcher() -> WakeWordMatcher {
        let variants: Vec<String> = ["jai", "jay"].iter().map(|s| s.to_string()).collect();
        WakeWordMatcher::new(&variants, 0.80)
    }

    #[test]
    fn his_name_said_or_spelt_a_little_wrong_wakes_him() {
        let m = matcher();
        for (input, command) in [
            ("Jay, open Spotify.", "open Spotify"),
            ("JAI, open Spotify.", "open Spotify"),
            ("J.A.I., open Spotify.", "open Spotify"),
            ("Jai open Spotify", "open Spotify"),
            ("Jae, what's the weather?", "what's the weather?"),
            ("Hey Jay, wie spät ist es?", "wie spät ist es?"),
            ("Jay mach Musik an", "mach Musik an"),
            ("Dschey, öffne Discord", "öffne Discord"),
            ("Jey. Lautstärke auf 50", "Lautstärke auf 50"),
            ("Okay Jay starte Steam", "starte Steam"),
            ("J A I, how are you?", "how are you?"),
            ("Jay A.I., mach das Licht aus", "mach das Licht aus"),
            ("Jay ay eye, close the board", "close the board"),
            ("Mach mal Spotify auf, Jay.", "Mach mal Spotify auf"),
            ("What time is it, Jay?", "What time is it?"),
            ("Jay.", ""),
            ("J.A.I.", ""),
            ("Hey Jay", ""),
            // Whisper's stray word before the name (2026-11-09: "In JAI, can you show me …").
            ("In Jay, can you show me my storage?", "can you show me my storage?"),
            ("And Jay, can you clear my recycle bin?", "can you clear my recycle bin?"),
            // His name as the subject: the order written as a report (verifier, 2026-11-07).
            ("Jay opened the mixer.", "open the mixer"),
            ("JAI stops spanning.", "stop spanning"),
            ("Jay saved this mix as gaming.", "save this mix as gaming"),
            ("Jay can you make the Earth spin?", "can you make the Earth spin?"),
            ("Jay please be quiet", "please be quiet"),
        ] {
            let r = m.evaluate(input);
            assert!(r.matched, "should match: {input} (score {:.2})", r.score);
            assert_eq!(r.command, command, "command for {input}");
        }
        assert_eq!(m.evaluate("Jay A.I., mach das Licht aus").word, "Jay A.I");
    }

    /// Which lines of a file are for him (`JAI_CALLS=<file>`, one sentence a line): "+" and what he is asked, or "-".
    #[test]
    #[ignore]
    fn which_of_these_call_him() {
        let m = matcher();
        for line in std::fs::read_to_string(std::env::var("JAI_CALLS").expect("JAI_CALLS names a file")).unwrap().lines() {
            let heard = m.evaluate(line);
            println!("{}\t{line}\t{}", if heard.matched { "+" } else { "-" }, if heard.matched { heard.command.as_str() } else { "" });
        }
    }

    /// Said about him to somebody else, his name at the end calls nobody; said to him, it does without any pause.
    #[test]
    fn whoever_speaks_about_him_does_not_call_him() {
        let m = matcher();
        for about in [
            "The pizza place is quicker. That would never happen with Jay.",
            "Der Wecker ist lauter. Sowas gibt es nur bei Jay.",
            "Das Licht im Flur geht nur bei Jay.",
            "Was kostet der Strom eigentlich bei Jay?",
            "The little box is called Jay.",
            "Der Hund von nebenan heißt auch Jay.",
            "I spent all weekend fixing Jay.",
            "Digga, frag doch einfach mal Jay.",
            "Wie cool ist Jay.",
            "Honestly, I love Jay.",
            "I told you, Jay can even work the TV.",
            "Du musst nicht rufen, Jay hört dich auch so.",
            "Jay skipped my song yesterday.",
            "I talked to my brother about Jay.",
            "Did you hear that from Jay?",
            "Das habe ich von Jay.",
            "Wir reden gerade über Jay.",
            "It is so much better than Jay.",
            "Ich will auch so eine KI wie Jay.",
            "Ich kann nicht mehr ohne Jay.",
            "Und das hier ist Jay.",
            "My assistant is Jay.",
            "I built Jay.",
            "We have Jay.",
            "Ich nutze Jay.",
            "Ich habe ja Jay.",
            "I rely on Jay.",
            "Das liegt nur an Jay.",
        ] {
            let heard = m.evaluate(about);
            assert!(!heard.matched, "{about} → {:?}", heard.command);
        }
        for (to, command) in [
            ("Play some music Jay.", "Play some music"),
            ("Mach das Licht aus Jay.", "Mach das Licht aus"),
            ("Mach das Licht an Jay.", "Mach das Licht an"),
            ("Turn the lights on Jay.", "Turn the lights on"),
            ("What's the time Jay?", "What's the time?"),
            ("Show me where my keyboard is Jay.", "Show me where my keyboard is"),
            ("Weißt du wie spät es ist Jay?", "Weißt du wie spät es ist?"),
            ("Was machst du gerade bei mir Jay?", "Was machst du gerade bei mir?"),
            ("What are you working on Jay?", "What are you working on?"),
            ("What do you need Jay?", "What do you need?"),
            ("I love you Jay.", "I love you"),
            ("Das ist genial Jay.", "Das ist genial"),
            ("That was great Jay.", "That was great"),
            ("Das habe ich von dir, Jay.", "Das habe ich von dir"),
            ("It is louder than before, Jay.", "It is louder than before"),
            ("Play the song called Thunderstruck Jay.", "Play the song called Thunderstruck"),
            ("Thank you, Jay will you play some music?", "Thank you, will you play some music?"),
            ("Jay skipped this song.", "skip this song"),
            ("What's going on Jay?", "What's going on?"),
            ("Ich habe eine Frage Jay.", "Ich habe eine Frage"),
            ("I passed my test Jay.", "I passed my test"),
            ("I have what I need Jay.", "I have what I need"),
            ("Erklär mir was ein Quasar ist Jay.", "Erklär mir was ein Quasar ist"),
            ("Kannst du mir erklären was ein Quasar ist Jay?", "Kannst du mir erklären was ein Quasar ist?"),
            ("Weißt du was das ist Jay?", "Weißt du was das ist?"),
            ("Mach die Musik leiser wenn das Video an ist Jay.", "Mach die Musik leiser wenn das Video an ist"),
            ("I can't see, turn the light on Jay.", "I can't see, turn the light on"),
            ("Es ist so dunkel, mach mal das Licht an Jay.", "Es ist so dunkel, mach mal das Licht an"),
            ("Jay plays Yesterday.", "play Yesterday"),
            ("Come on Jay.", "Come on"),
            ("Hold on Jay.", "Hold on"),
        ] {
            let heard = m.evaluate(to);
            assert!(heard.matched, "{to}");
            assert_eq!(heard.command, command, "{to}");
        }
    }

    /// Sir's handle on many platforms is JayKaey: it is his own name, not the assistant's.
    #[test]
    fn sirs_own_handle_never_wakes_him() {
        let m = matcher();
        for input in [
            "JayKaey",
            "JayKaey, open Spotify",
            "Jay Kay, open Spotify",
            "Jay Kay open Spotify",
            "Jay K, what's the weather?",
            "JK, open Spotify",
            "Hey JayKay",
            "My name is Jay Kay",
            "Add me on Discord, JayKaey",
            "Sign in as Jay Kay.",
            "Jakey, open Spotify",
            "Play Jay-Z",
            "Jay Z, open Spotify",
        ] {
            let r = m.evaluate(input);
            assert!(!r.matched, "should not match: {input} (word '{}', score {:.2})", r.word, r.score);
            assert_eq!(r.command, input.trim(), "nothing is cut out of {input}");
            assert_eq!(canon(input), input, "and nothing rewritten");
        }
    }

    /// 2026-11-11 (the verifier's spoken commands, stock voices): the recogniser wrote his name
    /// and the order as one word, or misheard the order after it, and his name "was not heard".
    #[test]
    fn his_name_run_into_the_order_is_taken_apart() {
        let m = matcher();
        for (heard, order) in [("Jaynex Song.", "next Song"), ("JNX Song.", "next Song"), ("Jaynex song!", "next song"), ("Jaypaws", "pause")] {
            let matched = m.evaluate(heard);
            assert!(matched.matched, "{heard}");
            assert_eq!(matched.command.trim_end_matches(['.', '!']), order, "{heard}");
        }
        for not in ["JNX is a brand.", "The Jaynex company called again.", "Jaynes was a writer."] {
            assert!(!m.evaluate(not).matched && m.out_of_talk(not).is_none(), "{not}");
        }
    }

    #[test]
    fn his_name_glued_to_the_order_or_in_front_of_a_misheard_one_wakes_him() {
        let m = matcher();
        for (input, command) in [
            ("Jaymute,", "mute"),
            ("JaySystem status.", "System status"),
            ("Hey Jayopen the mixer.", "open the mixer"),
            ("Jay Tugglespan Mode.", "Tugglespan Mode"),
            ("Jay said this called the 80%.", "said this called the 80%"),
            ("Jay Watts Open.", "Watts Open"),
            ("Jay use all Monitons.", "use all Monitons"),
            // 2026-11-26, an American voice, in 4 runs of 5: "JAI, close the Earth, you."
            ("Jay closely earth you.", "closely earth you"),
            // What other prompts made of the same clips (stt::bench::spoken_commands_keep_his_name).
            ("J-Pause,", "Pause"),
            ("J-System status.", "System status"),
            ("J-Mute everything except Discord.", "Mute everything except Discord"),
            ("Jmute", "mute"),
            ("Jay-mute.", "mute"),
            ("Jaey, lower my browser's volume by 50%.", "lower my browser's volume by 50%"),
            ("Jaey set discord to 80%.", "set discord to 80%"),
            ("J volume 40.", "volume 40"),
        ] {
            let r = m.evaluate(input);
            assert!(r.matched, "should match: {input}");
            assert_eq!(r.command, command, "{input}");
        }
        // ...and the dispatcher reads it as it was meant (its typos first, as `Brain::run_turn`).
        let heard = crate::typos::normalize_user_input_typos(&m.evaluate("Jay closely earth you.").command);
        assert_eq!(crate::phrasings::route(&heard), Some(("hud_board".to_string(), serde_json::json!({"action": "close", "target": "earth"}))), "{heard}");
        assert_eq!(canon("Jaymute,"), "JAI, mute");
        // One word that only begins like his name, and Sir's handle with an order behind it.
        for input in [
            "Jaywalking is illegal here",
            "Jaipur weather tomorrow",
            "Jailbreak my phone",
            "Jayden open Spotify",
            "JayKaey mute",
            "JayKaeymute",
            "Jaymes said hello",
            "JList is a Swing component",
            "Just open Spotify",
            "Join the Discord call",
            "Jump to the next page",
            "J-Lo is on tour",
            "Jaey Kaey, open Spotify",
            // (Told of, not ordered: "closely" is "close the" only before a view of his.)
            "Jay closely watched the game",
        ] {
            let r = m.evaluate(input);
            assert!(!r.matched, "should not match: {input} (command '{}')", r.command);
            assert_eq!(canon(input), input, "and nothing rewritten");
        }
    }

    /// A developer tool: `JAI_SAYS="Jay is it raining.|J" cargo test what_calls_him -- --ignored --nocapture` tells
    /// what each sentence is to him.
    #[test]
    #[ignore]
    fn what_calls_him() {
        for said in std::env::var("JAI_SAYS").unwrap_or_default().split('|').filter(|said| !said.is_empty()) {
            let found = matcher().evaluate(said);
            println!("{said:45} {} '{}'  canon '{}'  order {}", found.matched, found.command, canon(said), said.split_once(' ').is_some_and(|(_, rest)| his_order(rest)));
        }
    }

    #[test]
    fn other_people_called_jay_and_soundalikes_do_not_wake_him() {
        let m = matcher();
        for input in [
            "Jay said he would come over later",
            "Jay is my friend from school",
            "Jay and I went to the cinema",
            "Jay's playlist is great",
            "Jays rock is my playlist",
            "Play Jays rock",
            "Play something for Jay",
            "Call Jay",
            "I was talking with Jay",
            "My brother watches Jay clips all day",
            "Yay, we won!",
            "Ja, mach das.",
            "Je mehr desto besser",
            "Jake is coming over later",
            "Jade said hello",
            "Chase rock again",
            "Ich gehe jetzt einkaufen.",
            "What are you doing tonight?",
            "Open the JavaScript file please",
            "Charles is coming over later",
            "J",
        ] {
            let r = m.evaluate(input);
            assert!(!r.matched, "should NOT match: {input} (score {:.2}, word {})", r.score, r.word);
        }
        // A near miss in front of one of his commands is him ("Jake, open Spotify" was "Jay, …").
        for (input, command) in [("Jake, open Spotify", "open Spotify"), ("Jade, close all windows", "close all windows"), ("Chay, open Spotify", "open Spotify")] {
            let r = m.evaluate(input);
            assert!(r.matched && r.command == command, "{input}: {r:?}");
        }
    }

    /// His name and an order of his own with no pause between them (jai.log 2026-12-15: "Jay
    /// activate party lyrics mode." was dropped three times as not said to him).
    #[test]
    fn his_name_before_an_order_of_his_own_needs_no_pause() {
        let m = matcher();
        for (input, command) in [
            ("Jay activate party lyrics mode.", "activate party lyrics mode"),
            ("Jay activate party lyrics.", "activate party lyrics"),
            ("Jay party lyrics", "party lyrics"),
            ("Jay deactivate party lyrics mode", "deactivate party lyrics mode"),
            ("Jay engage the house party protocol", "engage the house party protocol"),
            ("Jay aktiviere den Nachtmodus", "aktiviere den Nachtmodus"),
        ] {
            let r = m.evaluate(input);
            assert!(r.matched && r.command == command, "{input}: {r:?}");
        }
    }

    #[test]
    fn the_name_at_the_end_and_in_the_middle() {
        let m = matcher();
        let r = m.evaluate("I want you to turn the music down Jay");
        assert!(r.matched, "the name at the very end");
        assert_eq!(r.command, "I want you to turn the music down");
        // The screenshot bug: "… switch back to JAI." lost its last word ("… back to").
        for (input, command) in [("Change back to JAI.", "Change back to JAI"), ("Wechsel zurück zu JAI", "Wechsel zurück zu JAI")] {
            let r = m.evaluate(input);
            assert!(r.matched, "{input}");
            assert_eq!(r.command, command, "{input}");
        }
        assert_eq!(m.evaluate("Play it again, Jay.").command, "Play it again");
        // He is the order's object: it keeps his name ("close" alone would close a window).
        for (input, command) in [("Close Jay.", "Close Jay"), ("Restart JAI", "Restart JAI"), ("Shut down Jay", "Shut down Jay"), ("Beende Jay", "Beende Jay")] {
            let r = m.evaluate(input);
            assert!(r.matched && r.command == command, "{input}: {r:?}");
        }
        let r = m.evaluate("Thank you Jay, that's all for now, can you please close yourself without saying goodbye?");
        assert!(r.matched);
        assert_eq!(r.command, "Thank you, that's all for now, can you please close yourself without saying goodbye?");
        assert!(m.evaluate("Okay so, Jay, what's next?").matched);
    }

    /// Sir talks with his friends and to him in one breath (his log of 2026-12-23): of several
    /// sentences only the one with his name is for him.
    #[test]
    fn talk_around_a_sentence_with_his_name_is_not_for_him() {
        let m = matcher();
        for (input, command) in [
            ("Look, he found it too. He still gets half of it wrong. Jay, close yourself.", "close yourself"),
            ("I never remember the word for it. Ah, Jay, show me the radar.", "show me the radar"),
            ("Ja, warte kurz. Jay open the mixer.", "open the mixer"),
            ("Jay open the mixer. I think it crashed. Jay open the mixer.", "open the mixer"),
            ("Jay, what time is it? Hello, Jay. Jay, what time is it?", "what time is it?"),
            ("Shut up, Jay. Fast richtig, und er erkennt sogar das Handy, sehr cool.", "Shut up"),
            // Two orders of his, an order he had begun without the name, thanks and a request.
            ("Jay, open the mixer. Jay, close the radar.", "open the mixer. Jay, close the radar"),
            ("Open Discord. Jay, mute everything.", "Open Discord, mute everything"),
            ("Thank you Jay. Can you close that window?", "Thank you, Can you close that window?"),
            ("Play some music, Jay. Something calm.", "Play some music, Something calm"),
        ] {
            let r = m.evaluate(input);
            assert!(r.matched, "{input}");
            assert_eq!(r.command, command, "{input}");
        }
        for input in ["We went to the cinema. Jay said it was great.", "He is late again. Jay is my friend from school."] {
            assert!(!m.evaluate(input).matched, "{input}");
        }
    }

    /// No comma after his name, and none before it (2026-12-22 and 23: both were passed over).
    #[test]
    fn his_name_needs_no_comma_before_another_subject_or_after_a_question() {
        let m = matcher();
        for (input, command) in [
            ("Jay I'm gonna go eat something", "I'm gonna go eat something"),
            ("Jay my headphones are empty", "my headphones are empty"),
            ("Jay ich bin kurz weg", "ich bin kurz weg"),
            ("Jay update.", "update"),
            ("Show me where my keyboard is Jay.", "Show me where my keyboard is"),
            ("Tell me what the weather in Musterstadt is Jay", "Tell me what the weather in Musterstadt is"),
        ] {
            let r = m.evaluate(input);
            assert!(r.matched && r.command == command, "{input}: {r:?}");
        }
        for input in ["My best friend is Jay", "Do you know where is Jay", "What I meant is Jay", "I think this is Jay"] {
            assert!(!m.evaluate(input).matched, "{input}");
        }
        assert_eq!(set_off("Jay der neue ist lauter").as_deref(), Some("Jay, der neue ist lauter"));
        assert!(m.evaluate("Jay, der neue ist lauter").matched && !m.evaluate("Jay der neue ist lauter").matched);
        assert_eq!(set_off("The new one is louder"), None);
    }

    #[test]
    fn a_name_added_in_the_settings_still_wakes_him() {
        let m = WakeWordMatcher::new(&["friday".to_string()], 0.8);
        assert_eq!(m.evaluate("Friday, open Spotify").command, "open Spotify");
        assert_eq!(m.evaluate("Fryday, open Spotify").command, "open Spotify");
        assert!(m.evaluate("Jay, open Spotify").matched, "his own name always does");
        assert!(!m.evaluate("Fried eggs, please").matched);
    }

    #[test]
    fn what_was_said_to_him_reaches_the_parsers_with_one_spelling() {
        assert_eq!(canon("Jay, wake up, daddy's home"), "JAI, wake up, daddy's home");
        assert_eq!(canon("J.A.I."), "JAI");
        assert_eq!(canon("close J.A.I."), "close JAI");
        assert_eq!(canon("Shut down Jay"), "Shut down JAI");
        assert_eq!(canon("What does J.A.I. stand for?"), "What does JAI stand for?");
        assert_eq!(canon("What time is it, Jay?"), "JAI, What time is it?");
        assert_eq!(canon("Switch back to Jay."), "Switch back to JAI");
        assert_eq!(canon("Jay said he would come"), "Jay said he would come");
        assert_eq!(canon("open Spotify"), "open Spotify");
    }

    #[test]
    fn phonetic_normalisation() {
        assert_eq!(phonetic("Dschey"), "jey");
        assert_eq!(phonetic("Jäi"), "jei");
        assert_eq!(phonetic("Chay"), phonetic("jay"));
        assert_eq!(phonetic("Jaii"), "jai");
    }
}
