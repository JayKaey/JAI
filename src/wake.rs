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
];
/// "Switch back to JAI", "zurück zu JAI", "close JAI", "restart JAI": the name is the order's
/// object and stays in it.
const NAMED_IN_ORDER: &[&str] = &[
    "to", "zu", "as", "into", "als", "close", "quit", "exit", "terminate", "end", "kill", "restart", "reboot", "reload", "shutdown", "beende", "beend", "schließ", "schließe", "schliess", "schliesse",
    "starte",
];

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
        let start = words.iter().take(3).take_while(|w| GREETINGS.contains(&w.as_str())).count();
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
        let start = cleaned.iter().take(3).take_while(|w| GREETINGS.contains(&w.as_str())).count();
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
        let unglued = unglue(transcript);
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
                let object = OBJECT_BEFORE.contains(&before) && !asks_where_it_is(&head);
                if head.is_empty() || (!comma && (object || !for_him(&head))) {
                    continue;
                }
                // "What time is it, Jay?" → "What time is it?"
                let command = if transcript.trim_end().ends_with('?') { format!("{head}?") } else { head };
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
            matches!(self.name_at(&cleaned, i), Some((1, Form::Sure, _))) && !possessive(i) && set_off && (addresses || set_off_after(i)) && !OBJECT_BEFORE.contains(&before)
        });
        let Some(i) = vocative else { return (none(best), false) };
        let head = words[..i].join(" ");
        let tail = words[i + 1..].join(" ");
        let head = head.trim_end_matches(is_punct);
        let tail = tail.trim_start_matches(is_punct);
        let command = match (head.is_empty(), tail.is_empty()) {
            (true, _) => tail.to_string(),
            (false, true) => head.to_string(),
            (false, false) => format!("{head}, {tail}"),
        };
        (found(i, 1, 1.0, command.trim_end_matches(|c: char| c.is_whitespace() || c == '.' || c == '!').to_string()), false)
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
            let command = crate::typos::imperative_after_name(rest);
            let his = match form {
                Form::Sure => command.is_empty() || paused || for_him(&command),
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
    cleaned.iter().take(3).take_while(|w| GREETINGS.contains(&w.as_str())).count()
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

/// "Show me where my keyboard is Jay", "tell me what the time is Jay": the question ends in
/// "is", and he is who is asked, not what it is ("My best friend is Jay").
fn asks_where_it_is(head: &str) -> bool {
    static ASKED: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| {
        crate::pattern::Regex::new(r"(?i)\b(?:(?:where|when|how)|(?:show|tell|say|check|remember|know|find|look)\b.*\b(?:what|who|which|whether|if))\s+\S.*\s(?:is|was)$").expect("an indirect question")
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
/// they are.
fn unglue(transcript: &str) -> Option<String> {
    // His name as the word begins, longest first; a bare "J" needs more behind it (below).
    const WRITTEN: &[&str] = &["jaey", "jay", "jai", "j"];
    let words: Vec<&str> = transcript.split_whitespace().collect();
    for (i, word) in words.iter().enumerate().take(3) {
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
        if tail.chars().count() < 3 || HANDLE_TAIL.contains(&tail.as_str()) || !tail.starts_with(|c: char| c.is_alphabetic()) {
            continue;
        }
        let verb = tail != "just" && crate::ears::COMMAND_VERBS.contains(&tail.as_str());
        // The order as it goes on after his name (the word keeps its own punctuation).
        let order = std::iter::once(&word[cut..]).chain(words[i + 1..].iter().copied()).collect::<Vec<_>>().join(" ");
        let known = || his_order(order.trim_end_matches([',', ';', ':', '.', '!']));
        let his = match (*name, hyphen) {
            // "Jmute": one of his verbs, and the whole of it an order ("JList is a Swing class").
            ("j", false) => verb && known(),
            // "J-System status.": the recogniser set the name off itself.
            ("j", true) => known(),
            _ => verb || (tail.chars().count() >= 4 && known()),
        };
        if his {
            let before = words[..i].join(" ");
            return Some(format!("{before} {}Jay {order}", &word[..lead]).trim().to_string());
        }
    }
    None
}

/// An order he knows, as it was heard or as the dispatcher will read it: one the recogniser
/// misheard ("Tugglespan Mode", "said this called the 80%", "Watts Open") is still an order.
fn his_order(text: &str) -> bool {
    crate::ears::known_command(text) || crate::ears::known_command(&crate::typos::normalize_user_input_typos(text))
        // (His own orders read before the parser, and a protocol's phrase: "Jay party lyrics mode"
        // said without a pause was dropped as no order of his, jai.log 2026-12-15.)
        || crate::brain::own_sound_order(text).is_some()
        || crate::protocols::his_phrase(text).is_some()
}

/// "Jay use all Monitons. Jay use all Mon": the recogniser said the order twice, the second time
/// cut off. The cut-off repeat (it starts with the first word again and is a prefix of the
/// first) is dropped, so the order is read once.
fn drop_echo(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    let first = words.first().map(|w| clean(w)).unwrap_or_default();
    for j in 2..words.len() {
        if first.is_empty() || clean(words[j]) != first || words.len() - j > j {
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
