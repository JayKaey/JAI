//! JAI's voice on every line he says: himself in the first person, Sir in the second. Small
//! models drift into narrating ("Sir's request seems unclear", "Sir wants the music louder"),
//! log fragments ("Set background opacity lower.", "Opened Spotify.") and slang ("Welp"). The
//! stream filter rewrites whole sentences before they reach the chat or the voice.

use crate::pattern::{re, Regex};
use regex::Captures;
use std::sync::LazyLock;

/// "Sir is" → "you are" … (verb forms after a third-person "Sir").
const THIRD_TO_SECOND: &[(&str, &str)] = &[
    ("is", "are"), ("was", "were"), ("has", "have"), ("does", "do"), ("wants", "want"), ("seems", "seem"), ("needs", "need"),
    ("likes", "like"), ("asked", "asked"), ("asks", "ask"), ("said", "said"), ("says", "say"), ("requested", "requested"),
    ("requests", "request"), ("prefers", "prefer"), ("means", "mean"), ("meant", "meant"), ("would", "would"), ("will", "will"),
    ("can", "can"), ("should", "should"), ("might", "might"), ("may", "may"), ("must", "must"), ("had", "had"), ("did", "did"),
    ("appears", "appear"), ("intends", "intend"), ("thinks", "think"), ("knows", "know"), ("expects", "expect"), ("hopes", "hope"),
];

/// Past-tense log fragments → the participle after "I have" ("Set" → "set", "Opened" → "opened").
const FRAGMENT_VERBS: &[(&str, &str)] = &[
    ("set", "set"), ("opened", "opened"), ("closed", "closed"), ("moved", "moved"), ("changed", "changed"), ("updated", "updated"),
    ("lowered", "lowered"), ("raised", "raised"), ("increased", "increased"), ("decreased", "decreased"), ("reduced", "reduced"),
    ("turned", "turned"), ("switched", "switched"), ("enabled", "enabled"), ("disabled", "disabled"), ("hid", "hidden"),
    ("hidden", "hidden"), ("showed", "shown"), ("removed", "removed"), ("added", "added"), ("created", "created"), ("saved", "saved"),
    ("deleted", "deleted"), ("started", "started"), ("stopped", "stopped"), ("paused", "paused"), ("resumed", "resumed"),
    ("muted", "muted"), ("unmuted", "unmuted"), ("adjusted", "adjusted"), ("applied", "applied"), ("reset", "reset"),
    ("restored", "restored"), ("launched", "launched"), ("played", "played"), ("queued", "queued"), ("sent", "sent"),
    ("scheduled", "scheduled"), ("made", "made"), ("put", "put"), ("placed", "placed"), ("resized", "resized"),
    ("collapsed", "collapsed"), ("darkened", "darkened"), ("brightened", "brightened"), ("toggled", "toggled"), ("activated", "activated"),
    ("deactivated", "deactivated"), ("found", "found"), ("checked", "checked"), ("took", "taken"), ("gave", "given"),
];

/// Interjections a butler never uses → what he would say (empty = dropped).
const SLANG: &[(&str, &str)] = &[
    ("welp", "Well"), ("yikes", ""), ("whoops", ""), ("oopsie", ""), ("okey-dokey", "Very good"), ("okey dokey", "Very good"),
    ("gonna", "going to"), ("wanna", "want to"), ("gotta", "have to"), ("kinda", "rather"), ("sorta", "rather"), ("yep", "Yes"),
    ("yup", "Yes"), ("nope", "No"), ("nah", "No"), ("dude", ""), ("bro", ""), ("lol", ""), ("haha", ""), ("ya know", ""),
    ("no worries", "Not at all"), ("no prob", "Not at all"), ("cool beans", "Very good"), ("awesome", "splendid"),
];

static SIR_POSSESSIVE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:the\s+)?sir['’]s\b"));
static SIR_VERB: LazyLock<Regex> = LazyLock::new(|| {
    let verbs: Vec<&str> = THIRD_TO_SECOND.iter().map(|(v, _)| *v).collect();
    re(&format!(r"(?i)\b(?:the\s+)?sir\s+({})\b", verbs.join("|")))
});
/// "for Sir", "to Sir", "help Sir": Sir as an object inside a sentence (not the vocative ", Sir").
static SIR_OBJECT: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(for|to|with|help|tell|show|give|remind|let|inform|ask|asking|telling|showing|giving)\s+sir\b(\s*[.!?]|\s+\w)"));
static SLANG_RE: LazyLock<Regex> = LazyLock::new(|| {
    let words: Vec<String> = SLANG.iter().map(|(w, _)| regex::escape(w)).collect();
    re(&format!(r"(?i)\b({})\b[,!.]?\s*", words.join("|")))
});

fn capitalise_first(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// "Consider it done, Sir." and its kin: an action's confirmation, alone in its sentence.
pub fn is_action_courtesy(sentence: &str) -> bool {
    let s: String = sentence.trim().to_lowercase().chars().filter(|c| c.is_alphabetic() || *c == ' ' || *c == '\'').collect();
    let s = s.trim_end_matches(" sir").trim();
    matches!(s, "consider it done" | "done" | "all done" | "it is done" | "its done" | "it's done" | "right away" | "on it" | "at once" | "very good" | "as you wish")
}

/// A character the model's tokens split in half (U+FFFD): an apostrophe between letters
/// ("It\u{fffd}s" → "It's"), dropped anywhere else.
pub fn repair_split_characters(text: &str) -> String {
    if !text.contains('\u{fffd}') {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    for (i, c) in chars.iter().enumerate() {
        if *c != '\u{fffd}' {
            out.push(*c);
            continue;
        }
        let before = i > 0 && chars[i - 1].is_alphabetic();
        let after = chars.get(i + 1).is_some_and(|n| n.is_alphabetic());
        if before && after {
            out.push('\'');
        }
    }
    out
}

/// LaTeX a model writes into a spoken answer ("\(v = \sqrt{2gh}\)") as plain notation: "v = √(2gh)".
pub fn plain_maths(text: &str) -> String {
    if !text.contains('\\') {
        return text.to_string();
    }
    static FRAC: LazyLock<Regex> = LazyLock::new(|| re(r"\\[dt]?frac\{([^{}]*)\}\{([^{}]*)\}"));
    static SQRT: LazyLock<Regex> = LazyLock::new(|| re(r"\\sqrt\{([^{}]*)\}"));
    static WRAPPED: LazyLock<Regex> = LazyLock::new(|| re(r"\\(?:text|mathrm|mathbf|mathit|operatorname)\{([^{}]*)\}"));
    static COMMAND: LazyLock<Regex> = LazyLock::new(|| re(r"\\([A-Za-z]+)"));
    let mut s = text.replace("\\(", "").replace("\\)", "").replace("\\[", "").replace("\\]", "").replace("\\,", " ").replace("\\;", " ").replace("\\!", "");
    for _ in 0..3 {
        s = FRAC.replace_all(&s, "($1)/($2)").into_owned();
        s = SQRT.replace_all(&s, "√($1)").into_owned();
        s = WRAPPED.replace_all(&s, "$1").into_owned();
    }
    s = COMMAND
        .replace_all(&s, |c: &Captures| {
            match &c[1] {
                "cdot" | "times" => "×",
                "approx" => "≈",
                "pm" => "±",
                "le" | "leq" => "≤",
                "ge" | "geq" => "≥",
                "Delta" => "Δ",
                "pi" => "π",
                "theta" => "θ",
                "alpha" => "α",
                "omega" => "ω",
                "circ" => "°",
                "left" | "right" | "quad" | "qquad" | "displaystyle" => "",
                other => return other.to_string(),
            }
            .to_string()
        })
        .into_owned();
    s.replace(['{', '}'], "").replace("  ", " ")
}

static SERVICE_CLOSER: LazyLock<Regex> = LazyLock::new(|| {
    // (Only an offer of help: "if you have any leftover rice, fry it" is the answer.)
    re(r"(?i)^(?:and\s+|so\s+)?(?:if (?:there(?:'s|’s| is) anything else|you (?:need|have|want|require|would like) (?:anything else|any (?:further |more |other |additional )?(?:questions?|help|assistance|information|advice|support)|(?:anything|any)\b[^.!?]*\b(?:let me know|just (?:ask|say|tell me)|feel free|hesitate|happy to help|at your service|i(?:['’]m| am) here)))\b|(?:please\s+)?(?:let me know(?:\s+if\b|\s*[.!]?$)|feel free to\b|don['’]?t hesitate to\b|do not hesitate to\b)|is there anything else\b|(?:i )?hope (?:this|that) helps\b|happy to help\b|how (?:else )?(?:can|may) i (?:assist|help) you\b|i(?:'m| am) here (?:to help|if you need)\b)")
});

/// A service offer tacked onto a sentence ("I'm sorry to hear it; please let me know if you need
/// any advice."): the offer goes, the sentence stays (Qwen3.5 2B, 2026-12-10 silent session).
static TRAILING_OFFER: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i)\s*[;,:—–-]\s*(?:and\s+|so\s+)?(?:please\s+)?(?:(?:let me know if\b|feel free to\b|don['’]?t hesitate to\b|do not hesitate to\b|if you need any (?:further |more |other |additional )?(?:questions?|help|assistance|information|advice|support)\b|i(?:'m| am) here (?:to help|if you need)\b|happy to help\b)[^.!?]*|if you need anything(?: else| more| further)?(?:\s*,[^.!?]*)?)([.!?]?)\s*$")
});

/// Praise for the question ("Great question!", "What a good question, Sir."): a chatbot's opener.
static PRAISED_QUESTION: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i)^(?:(?:what|that(?:'s|’s| is))\s+an?\s+|an?\s+)?(?:really\s+|very\s+)?(?:great|good|excellent|fantastic|wonderful|interesting|fair)\s+question(?:,\s*sir)?\s*(?:[.!]+\s*|$)")
});

static MISADDRESSED: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i)^((?:done|of course|certainly|right away|straight away|at your service|very well|understood|yes|as you wish|consider it done|indeed|good (?:morning|afternoon|evening)|hello|welcome back)[^.!?]{0,40}?),\s+(?:dear\s+)?(?:earth|globe|world|planet|erde|globus)\s*([.!?])")
});

/// Rewrites one sentence (or a chunk of sentences) into JAI's voice.
pub fn rewrite(text: &str) -> String {
    if text.trim().is_empty() {
        return text.to_string();
    }
    let text = plain_maths(&repair_split_characters(text));
    let text = text.as_str();
    let lead = &text[..text.len() - text.trim_start().len()];
    let tail = &text[text.trim_end().len()..];
    let mut s = text.trim().to_string();

    // Customer-service closers ("If there's anything else you'd like assistance with, please let
    // me know!"): the film butler never says them, so the whole sentence goes.
    if SERVICE_CLOSER.is_match(&s) {
        return String::new();
    }
    s = TRAILING_OFFER.replace(&PRAISED_QUESTION.replace(&s, ""), "$1").into_owned();
    if s.is_empty() {
        return String::new();
    }

    // Sir addressed by what is on screen (2026-11-09, the globe up: "Done, Earth.", "At your
    // service, Earth.").
    s = MISADDRESSED.replace(&s, "$1, Sir$2").into_owned();

    // Slang interjections.
    s = SLANG_RE
        .replace_all(&s, |c: &Captures| {
            let word = c[1].to_lowercase();
            let rep = SLANG.iter().find(|(w, _)| *w == word).map(|(_, r)| *r).unwrap_or("");
            if rep.is_empty() {
                String::new()
            } else if c.get(0).is_some_and(|m| m.as_str().contains(',') || m.as_str().ends_with(' ')) && rep.chars().next().is_some_and(char::is_uppercase) {
                format!("{rep}, ")
            } else {
                format!("{rep} ")
            }
        })
        .trim()
        .to_string();

    // Third person → second person.
    s = SIR_VERB
        .replace_all(&s, |c: &Captures| {
            let verb = c[1].to_lowercase();
            let second = THIRD_TO_SECOND.iter().find(|(v, _)| *v == verb).map(|(_, r)| *r).unwrap_or("are");
            format!("you {second}")
        })
        .into_owned();
    s = SIR_POSSESSIVE.replace_all(&s, "your").into_owned();
    s = SIR_OBJECT
        .replace_all(&s, |c: &Captures| format!("{} you{}", &c[1], &c[2]))
        .into_owned();

    // A log fragment as the opening: "Set background opacity lower." → "I have set …".
    let first_word: String = s.chars().take_while(|c| c.is_alphabetic()).collect();
    let lower_first = first_word.to_lowercase();
    if let Some((_, participle)) = FRAGMENT_VERBS.iter().find(|(v, _)| *v == lower_first) {
        let rest = &s[first_word.len()..];
        // Only a clause, not "Set to 50 %, the volume …" spoken as an adjective phrase.
        let next: String = rest.trim_start().chars().take_while(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
        let short = s.split_whitespace().count() <= 6;
        if next == "to" && short {
            // "Set to 50 percent." → "I have set it to 50 percent."
            s = format!("I have {participle} it{rest}");
        } else {
            let object_follows = !next.is_empty() && !matches!(next.as_str(), "by" | "as" | "in" | "at" | "for" | "to");
            if object_follows || rest.trim_start().starts_with(['.', '!']) || rest.trim().is_empty() {
                s = format!("I have {participle}{rest}");
            }
        }
    }

    // Tidy what the rewrites left: a lower-case or doubled start, stray spaces.
    let s = s.replace("  ", " ").replace(" ,", ",").replace(" .", ".");
    let s = s.trim_start_matches([',', ' ']).to_string();
    let s = if s.starts_with("you ") || s.starts_with("your ") { capitalise_first(&s) } else { s };
    // "Done. you are …" → "Done. You are …" where a rewrite started a sentence.
    static SENTENCE_YOU: LazyLock<Regex> = LazyLock::new(|| re(r"([.!?]\s+)(you|your)\b"));
    let s = SENTENCE_YOU.replace_all(&s, |c: &Captures| format!("{}{}", &c[1], capitalise_first(&c[2]))).into_owned();
    format!("{lead}{s}{tail}")
}

/// "Sir" closing a sentence ("…is playing, Sir.").
static TRAILING_SIR: LazyLock<Regex> = LazyLock::new(|| re(r"(?i),\s*sir\b([.!?])"));
/// A line for someone who is not Sir: without the "Sir" it speaks to ("It's five past eight, Sir.").
pub fn without_sir(line: &str) -> String {
    static SPOKEN_TO: LazyLock<Regex> = LazyLock::new(|| re(r"(?i),\s*sir\b"));
    let line = SPOKEN_TO.replace_all(line.trim(), "");
    line.strip_prefix("Sir, ").map_or_else(|| line.to_string(), capitalise_first)
}

/// Lines that keep their "Sir": a warning, an offer, a greeting.
static KEEPS_SIR: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\bshall i\b|\bwould you like\b|\bpardon\b|\bi'?m afraid\b|\badvise\b|\bwarning\b|\bgood (?:morning|afternoon|evening|night)\b|\bwelcome back\b|\bsir, "));

/// Whether the last two replies had a "Sir" (the film's J.A.R.V.I.S. does not close every line
/// with one).
static SIR_RECENT: std::sync::Mutex<[bool; 2]> = std::sync::Mutex::new([false; 2]);

/// Drops the closing ", Sir" of the sentences of `line` when `recently` a reply had one already
/// (the first closing one of this line goes too then); a warning, an offer or a greeting keeps
/// its "Sir". Returns the line and whether it still holds a closing "Sir".
pub fn thin_sir(line: &str, recently: bool) -> (String, bool) {
    if KEEPS_SIR.is_match(line) {
        return (line.to_string(), TRAILING_SIR.is_match(line));
    }
    let mut kept = !recently;
    let mut had = false;
    let out = TRAILING_SIR.replace_all(line, |c: &Captures| {
        if kept {
            kept = false;
            had = true;
            c[0].to_string()
        } else {
            c[1].to_string()
        }
    });
    (out.into_owned(), had)
}

/// `thin_sir` against the last two replies, noted as one more reply. (Not in tests: the lines
/// other tests expect are Sir's.)
pub fn thin_reply(line: &str) -> String {
    if cfg!(test) {
        return line.to_string();
    }
    let mut recent = SIR_RECENT.lock().unwrap_or_else(|e| e.into_inner());
    let (out, had) = thin_sir(line, recent[0] || recent[1]);
    *recent = [recent[1], had];
    out
}

/// Streaming form: holds text until a sentence ends (or a long clause is complete), so a
/// third-person "Sir is …" is rewritten before any of it is heard.
#[derive(Default)]
pub struct PersonaStream {
    held: String,
    /// The reply informs (after a screen, web or calendar read): action courtesies such as
    /// "Consider it done, Sir." are dropped.
    pub info_only: bool,
    /// This reply has a closing "Sir" already.
    sir_used: bool,
    said_any: bool,
}

impl PersonaStream {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, token: &str) -> String {
        let mut out = String::new();
        self.held.push_str(token);
        while let Some(at) = crate::anti_repeat::speech_break(&self.held) {
            let ready: String = self.held.drain(..at).collect();
            out.push_str(&self.finish(&ready));
        }
        out
    }

    pub fn flush(&mut self) -> String {
        let held = std::mem::take(&mut self.held);
        let out = self.finish(&held);
        if cfg!(test) || !std::mem::take(&mut self.said_any) {
            return out;
        }
        // The reply is over: it counts for the next two.
        let mut recent = SIR_RECENT.lock().unwrap_or_else(|e| e.into_inner());
        *recent = [recent[1], std::mem::take(&mut self.sir_used)];
        out
    }

    fn finish(&mut self, text: &str) -> String {
        let mut out = rewrite(text);
        if self.info_only && is_action_courtesy(&out) {
            return String::new();
        }
        if !cfg!(test) {
            self.said_any |= !out.trim().is_empty();
            let recently = self.sir_used || SIR_RECENT.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|b| *b);
            let (thinned, had) = thin_sir(&out, recently);
            out = thinned;
            self.sir_used |= had;
        }
        out
    }
}

/// How he addresses Sir (`interface.address`): None until asked, which reads as "Sir".
static ADDRESS: std::sync::RwLock<Option<String>> = std::sync::RwLock::new(None);

pub fn set_address(address: Option<String>) {
    // (Tests keep "Sir": a test that stores a title must not change every other test's lines.)
    if !cfg!(test) {
        *ADDRESS.write().unwrap_or_else(|e| e.into_inner()) = address;
    }
}

/// When the first-use question "How would you like me to address you?" was asked.
static ASKED: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);

pub const ADDRESS_QUESTION: &str = "How would you like me to address you? Is Sir all right?";

pub fn mark_asked() {
    *ASKED.lock().unwrap_or_else(|e| e.into_inner()) = Some(std::time::Instant::now());
}

/// Sir's answer to the first-use question (asked in the last five minutes and not yet answered):
/// the address to keep, if the answer gave one, and his reply.
pub fn address_reply(text: &str) -> Option<(Option<String>, String)> {
    let asked = ASKED.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|t| t.elapsed().as_secs() < 300);
    if !asked || ADDRESS.read().unwrap_or_else(|e| e.into_inner()).is_some() {
        return None;
    }
    let reply = answer_to_question(text)?;
    if reply.0.is_some() {
        *ASKED.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
    Some(reply)
}

fn answer_to_question(text: &str) -> Option<(Option<String>, String)> {
    static NO_TITLE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:no\s+title|nothing|just\s+talk|gar\s+nicht|nichts|ohne\s+titel|keinen?\s+titel)\b"));
    static OK: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:sir\s+is\s+|sir'?s\s+|that'?s\s+|it'?s\s+|das\s+ist\s+|sir\s+ist\s+)?(?:fine|ok(?:ay)?|good|great|perfect|all\s+right|alright|passt|gut|in\s+ordnung)\b"));
    let t = text.trim().trim_end_matches(['.', '!', '?']).trim();
    if NO_TITLE.is_match(t) {
        return Some((Some(String::new()), "Very well. No titles, then.".into()));
    }
    if crate::intents::is_affirmation(t) || OK.is_match(t) || t.eq_ignore_ascii_case("sir") {
        return Some((Some("Sir".into()), "Sir it is.".into()));
    }
    if crate::intents::is_negation(t) {
        return Some((None, "What shall I call you instead?".into()));
    }
    let name = crate::memory::identity_name(t).or_else(|| {
        let words: Vec<&str> = t.split_whitespace().collect();
        // (A short order, "open Spotify", is an order, not a name.)
        ((1..=3).contains(&words.len()) && crate::brain::fast_as_said(t).is_none()).then(|| words.join(" "))
    })?;
    Some((Some(name.clone()), format!("Very well, {name}. You can change it in the settings or by telling me.")))
}

/// The address he uses now ("Sir" until told otherwise).
pub fn address() -> String {
    ADDRESS.read().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_else(|| "Sir".into())
}

/// Every line he shows or says, with "Sir" as Sir wants to be addressed.
pub fn addressed(text: &str) -> std::borrow::Cow<'_, str> {
    address_as(text, &address())
}

fn address_as<'a>(text: &'a str, address: &str) -> std::borrow::Cow<'a, str> {
    static SIR: LazyLock<Regex> = LazyLock::new(|| re(r"\bSir\b"));
    // With no title: "Done, Sir." → "Done.", "Sir, it is late." → "It is late.", "Yes Sir" → "Yes".
    static NO_TITLE: LazyLock<Regex> = LazyLock::new(|| re(r"(?:,\s*|\s+)\bSir\b|^\s*\bSir\b[,!.]?\s*"));
    let address = address.trim();
    if address == "Sir" || !SIR.is_match(text) {
        return std::borrow::Cow::Borrowed(text);
    }
    if address.is_empty() {
        let out = NO_TITLE.replace_all(text, "");
        let starts_cut = text.trim_start().starts_with("Sir");
        return std::borrow::Cow::Owned(if starts_cut { capitalise_first(&out) } else { out.into_owned() });
    }
    SIR.replace_all(text, regex::NoExpand(address))
}

#[cfg(test)]
mod tests {
    #[test]
    fn sir_does_not_close_every_line_but_warnings_offers_and_greetings_keep_him() {
        use super::thin_sir;
        assert_eq!(thin_sir("Paused, Sir.", false), ("Paused, Sir.".to_string(), true), "nothing recent: kept");
        assert_eq!(thin_sir("Paused, Sir.", true), ("Paused.".to_string(), false), "a recent reply had him: dropped");
        assert_eq!(thin_sir("The volume is at forty percent, Sir. The music is paused, Sir.", false).0, "The volume is at forty percent, Sir. The music is paused.", "once a reply");
        assert_eq!(thin_sir("Shall I close it, Sir?", true).0, "Shall I close it, Sir?", "an offer");
        assert_eq!(thin_sir("I would advise against it, Sir.", true).0, "I would advise against it, Sir.", "a warning");
        assert_eq!(thin_sir("Good evening, Sir.", true).0, "Good evening, Sir.", "a greeting");
        assert_eq!(thin_sir("Sir, the build failed.", true).0, "Sir, the build failed.", "leading Sir is a report");
        for (line, to_a_friend) in [("It's five past eight, Sir.", "It's five past eight."), ("Sir, that is 168.", "That is 168."), ("Canberra, sir, since 1913.", "Canberra, since 1913."), ("That stays between Sir and me.", "That stays between Sir and me.")] {
            assert_eq!(super::without_sir(line), to_a_friend);
        }
    }

    use super::*;

    #[test]
    fn sir_is_addressed_as_he_wants() {
        assert_eq!(address_as("Done, Sir.", "Sir"), "Done, Sir.");
        assert_eq!(address_as("Done, Sir. Sirius is up.", "Max"), "Done, Max. Sirius is up.");
        assert_eq!(address_as("Done, Sir.", "Ma'am"), "Done, Ma'am.");
        assert_eq!(address_as("Done, Sir.", "$1 boss"), "Done, $1 boss.");
        assert_eq!(address_as("Done, Sir.", ""), "Done.");
        assert_eq!(address_as("Sir, it is late.", ""), "It is late.");
        assert_eq!(address_as("Very good, Sir, I'll do it.", ""), "Very good, I'll do it.");
        assert_eq!(address_as("Yes Sir", ""), "Yes");
        assert_eq!(address_as("The Sirius pass", ""), "The Sirius pass");
    }

    #[test]
    fn the_first_use_question_is_answered_many_ways() {
        let kept = |t: &str| answer_to_question(t).and_then(|r| r.0);
        for yes in ["Yes.", "Sir is fine", "that's fine", "ja", "passt", "Sir"] {
            assert_eq!(kept(yes).as_deref(), Some("Sir"), "{yes}");
        }
        assert_eq!(kept("Call me Max.").as_deref(), Some("Max"));
        assert_eq!(kept("Nenn mich Max").as_deref(), Some("Max"));
        assert_eq!(kept("Boss").as_deref(), Some("Boss"));
        assert_eq!(kept("Max Mustermann").as_deref(), Some("Max Mustermann"));
        assert_eq!(kept("No title please").as_deref(), Some(""));
        assert_eq!(answer_to_question("No.").map(|r| r.1).as_deref(), Some("What shall I call you instead?"));
        assert_eq!(answer_to_question("Open Spotify."), None);
        assert_eq!(answer_to_question("what time is it"), None);
    }

    #[test]
    fn customer_service_closers_are_dropped() {
        for closer in [
            "If there's anything else you'd like assistance with, please let me know!",
            "Please let me know if you need anything else.",
            "Feel free to ask if you have more questions.",
            "Is there anything else I can help you with?",
            "I hope this helps!",
        ] {
            assert_eq!(rewrite(closer), "", "{closer}");
        }
        for closer in ["If you need anything, just ask.", "If you have any other questions, feel free to ask!", "If you want anything else, Sir, I'm here."] {
            assert_eq!(rewrite(closer), "", "{closer}");
        }
        assert_eq!(rewrite("The build passed, if you need anything else."), "The build passed.");
        // Repro (eighth review): these are the answer itself.
        for answer in ["If you have any leftover rice, fry it with an egg.", "If you need any cable longer than five metres, take an active one.", "Close it first, if you have any other program using the camera."] {
            assert_eq!(rewrite(answer), answer);
        }
        assert_eq!(rewrite("Great question!"), "");
        assert_eq!(rewrite("What a good question, Sir."), "");
        assert_eq!(rewrite("That's an excellent question! It is 42."), "It is 42.");
        assert_eq!(rewrite("Good question: it is 42."), "Good question: it is 42.");
        assert_eq!(rewrite("I am sorry to hear that your cat is ill; please let me know if you need any advice or assistance."), "I am sorry to hear that your cat is ill.");
        assert_eq!(rewrite("The build passed, feel free to run it!"), "The build passed!");
        assert_eq!(rewrite("Tell me if you need the file, Sir."), "Tell me if you need the file, Sir.");
        assert_eq!(rewrite("Let me know which playlist, Sir."), "Let me know which playlist, Sir.");
        assert_eq!(rewrite("Right away, Sir."), "Right away, Sir.");
        assert_eq!(rewrite("Done, Earth. The Iron Man suit is back."), "Done, Sir. The Iron Man suit is back.");
        assert_eq!(rewrite("At your service, Earth."), "At your service, Sir.");
        assert_eq!(rewrite("Mercury, Venus, Earth."), "Mercury, Venus, Earth.");
    }

    #[test]
    fn third_person_becomes_second_person() {
        assert_eq!(rewrite("Sir's request seems unclear."), "Your request seems unclear.");
        assert_eq!(rewrite("Sir wants the music louder, so I raised it."), "You want the music louder, so I raised it.");
        assert_eq!(rewrite("I believe Sir is busy."), "I believe you are busy.");
        assert_eq!(rewrite("Very good, Sir. I've done it for Sir."), "Very good, Sir. I've done it for you.");
        // The vocative stays.
        assert_eq!(rewrite("Right away, Sir."), "Right away, Sir.");
        assert_eq!(rewrite("Of course, Sir, the lights are on."), "Of course, Sir, the lights are on.");
    }

    #[test]
    fn fragments_and_slang_become_full_sentences() {
        assert_eq!(rewrite("Set background opacity lower."), "I have set background opacity lower.");
        assert_eq!(rewrite("Opened Spotify."), "I have opened Spotify.");
        assert_eq!(rewrite("Welp, that didn't work."), "Well, that didn't work.");
        assert_eq!(rewrite("I'm gonna check that."), "I'm going to check that.");
        assert_eq!(rewrite("Set to 50 percent by default, it plays quietly."), "Set to 50 percent by default, it plays quietly.");
        assert_eq!(rewrite("Settings are ready."), "Settings are ready.");
        assert_eq!(rewrite("Set to 50 percent."), "I have set it to 50 percent.");
        assert_eq!(rewrite("It uses 3.5 gigabytes."), "It uses 3.5 gigabytes.");
    }

    #[test]
    fn split_characters_and_misplaced_courtesies() {
        assert_eq!(repair_split_characters("It\u{fffd}s currently 12 degrees."), "It's currently 12 degrees.");
        assert_eq!(repair_split_characters("Done \u{fffd} really."), "Done  really.");
        let mut p = PersonaStream::new();
        p.info_only = true;
        let mut out = p.push("Your screen shows a code editor. ");
        out.push_str(&p.push("Consider it done, Sir. "));
        out.push_str(&p.flush());
        assert_eq!(out.trim_end(), "Your screen shows a code editor.");
        assert!(is_action_courtesy("Consider it done, Sir.") && !is_action_courtesy("Done with the build at nine."));
    }

    #[test]
    fn latex_becomes_plain_notation() {
        assert_eq!(plain_maths(r"So \(v = \sqrt{2 \cdot g \cdot h}\) m/s."), "So v = √(2 × g × h) m/s.");
        assert_eq!(plain_maths(r"\[t = \frac{v}{g}\]"), "t = (v)/(g)");
        assert_eq!(plain_maths(r"about 9.9 \text{m/s}"), "about 9.9 m/s");
        assert_eq!(plain_maths("No maths here."), "No maths here.");
    }

    #[test]
    fn speech_starts_at_a_checked_pause_while_more_words_are_coming() {
        use crate::tts::{ClauseSplitter, MetaStreamFilter};
        for line in [
            "The engine runs at 3.5 GHz.",
            "The little wooden boat reached the other side of the river just before the sun came up;",
        ] {
            let mut meta = MetaStreamFilter::new();
            let mut persona = PersonaStream::new();
            let mut ground = crate::intent_engine::GroundingFilter::new();
            let mut gate = crate::anti_repeat::SentenceGate::new(Vec::new(), false);
            let mut voice = ClauseSplitter::new();
            let mut feed = |token: &str| {
                let part = persona.push(&meta.push(token));
                voice.push(&gate.push(&ground.push(&part)))
            };
            for ch in line.chars() {
                assert!(feed(&ch.to_string()).is_empty());
            }
            assert!(feed(" ").is_empty());
            assert_eq!(feed("Then"), [line]);
            assert_eq!(persona.flush(), "Then");
        }
    }

    #[test]
    fn the_stream_rewrites_before_release() {
        let mut p = PersonaStream::new();
        let mut out = String::new();
        for t in ["Sir", "'s re", "quest seems", " unclear. ", "Shall I ", "try again?"] {
            out.push_str(&p.push(t));
        }
        out.push_str(&p.flush());
        assert_eq!(out, "Your request seems unclear. Shall I try again?");
    }
}
