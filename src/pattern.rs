//! The patterns J.A.I. reads words with: `regex::Regex`, made small, and only once a text may match.

use regex_syntax::hir::{Class, Hir, HirKind};
use std::borrow::Cow;
use std::cell::RefCell;
use std::sync::OnceLock;

/// What the crate's own iterators give, or nothing at all. (Named, so that a borrow ends where theirs would.)
type All<T> = std::iter::Flatten<std::option::IntoIter<T>>;

/// A pattern whose `\w`, `\W`, `\d` and `\p{L}` are a few wide ranges. The regex crate writes
/// them as the exact letters of every script there is: 55 KB of program for one `\w` and 30 KB
/// more for each thread that searches with it, and thirty times that for a `[\w ]{1,30}`. His
/// patterns held 345 MB that way (2026-12-24).
///
/// A sentence is what hardly one of his thousands of patterns looks for, yet a pattern costs 12 KB, and 10 KB
/// more for each thread that searches with it (2026-12-28). So it is made for the first text that holds the
/// words it needs, and a text without them is none of its own at a glance.
#[derive(Debug, Clone)]
pub struct Regex {
    written: Box<str>,
    /// Of each of these a text that matches holds one; nothing here: nothing is known.
    needs: Box<[Box<[Word]>]>,
    made: OnceLock<regex::Regex>,
}

impl Regex {
    pub fn new(pattern: &str) -> Result<Self, regex::Error> {
        let small = compact(pattern);
        let read = |p: &str| regex_syntax::parse(p).map_err(|e| regex::Error::Syntax(e.to_string()));
        let (written, hir) = match read(&small) {
            Ok(hir) => (small, hir),
            Err(_) => (pattern.to_string(), read(pattern)?),
        };
        let needs = needs(&hir).into_iter().map(|any| any.iter().map(|word| marks(word)).collect()).collect();
        Ok(Self { written: written.into(), needs, made: OnceLock::new() })
    }

    fn made(&self) -> &regex::Regex {
        // (What a search learns of a pattern may grow to a quarter of the crate's 2 MB.)
        let build = || regex::RegexBuilder::new(&self.written).dfa_size_limit(1 << 19).size_limit(1 << 26).build();
        self.made.get_or_init(|| build().expect("a pattern of a sensible size"))
    }

    /// Whether `text` holds what a match needs. (In a long text nearly every word would seem to stand.)
    fn may_match(&self, text: &str) -> bool {
        self.needs.is_empty() || text.len() > 512 || Held::with(text, |held| self.needs.iter().all(|any| any.iter().any(|word| held.has(word))))
    }

    pub fn is_match(&self, text: &str) -> bool {
        self.may_match(text) && self.made().is_match(text)
    }

    pub fn find<'h>(&self, text: &'h str) -> Option<regex::Match<'h>> {
        self.may_match(text).then(|| self.made().find(text)).flatten()
    }

    /// (Asked first whether it matches: only the groups of a text that does cost memory.)
    pub fn captures<'h>(&self, text: &'h str) -> Option<regex::Captures<'h>> {
        self.is_match(text).then(|| self.made().captures(text)).flatten()
    }

    pub fn find_iter<'r, 'h>(&'r self, text: &'h str) -> All<regex::Matches<'r, 'h>> {
        self.may_match(text).then(|| self.made().find_iter(text)).into_iter().flatten()
    }

    pub fn captures_iter<'r, 'h>(&'r self, text: &'h str) -> All<regex::CaptureMatches<'r, 'h>> {
        self.is_match(text).then(|| self.made().captures_iter(text)).into_iter().flatten()
    }

    pub fn replace<'h, R: regex::Replacer>(&self, text: &'h str, with: R) -> Cow<'h, str> {
        self.replacen(text, 1, with)
    }

    pub fn replace_all<'h, R: regex::Replacer>(&self, text: &'h str, with: R) -> Cow<'h, str> {
        self.replacen(text, 0, with)
    }

    pub fn replacen<'h, R: regex::Replacer>(&self, text: &'h str, most: usize, with: R) -> Cow<'h, str> {
        if self.is_match(text) {
            self.made().replacen(text, most, with)
        } else {
            Cow::Borrowed(text)
        }
    }
}

/// A word a text must hold: the places of up to four of its letter threes (of two letters, their own) in `Held`.
type Word = [u16; 4];

/// Letters as both sides of a comparison write them, whatever their case.
fn fold(text: &str) -> String {
    text.chars().flat_map(char::to_lowercase).map(|c| if c == 'ſ' { 's' } else { c }).collect()
}

/// (0xFF is in no text: two letters are never taken for three.)
fn mark(a: u8, b: u8, c: u8) -> u16 {
    (u32::from_le_bytes([a, b, c, 0]).wrapping_mul(0x9E37_79B1) >> 20) as u16
}

fn marks(word: &str) -> Word {
    let w = word.as_bytes();
    let last = w.len().saturating_sub(3);
    [0, last / 3, 2 * last / 3, last].map(|i| mark(w[i], w[i + 1], w.get(i + 2).copied().unwrap_or(0xFF)))
}

/// The letter twos and threes of the texts a thread looked at last: a sentence is asked about by one pattern
/// after the other.
struct Held {
    text: String,
    marks: [u64; 64],
}

impl Held {
    fn with(text: &str, ask: impl Fn(&Held) -> bool) -> bool {
        thread_local!(static LAST: RefCell<(usize, Vec<Held>)> = const { RefCell::new((0, Vec::new())) });
        // (A thread that is ending has none any more: then the pattern itself is asked.)
        LAST.try_with(|last| {
            let (next, last) = &mut *last.borrow_mut();
            if let Some(held) = last.iter().find(|held| held.text == text) {
                return ask(held);
            }
            if last.len() < 8 {
                last.push(Held { text: String::new(), marks: [0; 64] });
            }
            let held = &mut last[*next];
            *next = (*next + 1) % 8;
            held.read(text);
            ask(held)
        })
        .unwrap_or(true)
    }

    fn read(&mut self, text: &str) {
        self.text.clear();
        self.text.push_str(text);
        self.marks = [0; 64];
        let folded = fold(text);
        let w = folded.as_bytes();
        for (i, pair) in w.windows(2).enumerate() {
            for third in [Some(0xFF), w.get(i + 2).copied()].into_iter().flatten() {
                let at = mark(pair[0], pair[1], third);
                self.marks[usize::from(at >> 6)] |= 1 << (at & 63);
            }
        }
    }

    fn has(&self, word: &Word) -> bool {
        word.iter().all(|at| self.marks[usize::from(at >> 6)] >> (at & 63) & 1 == 1)
    }
}

/// What a pattern matches word for word, but for the case.
fn exactly(hir: &Hir) -> Option<String> {
    match hir.kind() {
        HirKind::Empty | HirKind::Look(_) => Some(String::new()),
        HirKind::Literal(text) => std::str::from_utf8(&text.0).ok().map(fold),
        HirKind::Class(Class::Unicode(class)) => {
            let mut letters = class.iter().take(5).flat_map(|r| (r.start()..=r.end()).take(5)).map(|c| fold(c.encode_utf8(&mut [0; 4])));
            let one = letters.next()?;
            letters.all(|other| other == one).then_some(one)
        }
        HirKind::Capture(group) => exactly(&group.sub),
        HirKind::Concat(parts) => parts.iter().map(exactly).collect(),
        _ => None,
    }
}

/// Of each of these lists a text must hold one word to match.
fn needs(hir: &Hir) -> Vec<Vec<String>> {
    let word = |word: String| (word.len() > 1).then(|| vec![word]);
    // Long words, and few of them, are seldom there by chance.
    let letters = |word: &String| word.bytes().filter(|b| *b != b' ').take(8).count() as i64;
    let worth = |any: &Vec<String>| 2 * any.iter().map(letters).min().unwrap_or(0) - i64::from(any.len().max(1).ilog2());
    if let Some(exact) = exactly(hir) {
        return word(exact).into_iter().collect();
    }
    match hir.kind() {
        HirKind::Capture(group) => needs(&group.sub),
        HirKind::Repetition(again) if again.min > 0 => needs(&again.sub),
        HirKind::Concat(parts) => {
            let (mut all, mut run) = (Vec::new(), String::new());
            for part in parts {
                match exactly(part) {
                    Some(more) => run.push_str(&more),
                    None => {
                        all.extend(word(std::mem::take(&mut run)));
                        all.extend(needs(part));
                    }
                }
            }
            all.extend(word(run));
            all.sort_by_key(|any| -worth(any));
            all.truncate(3);
            all
        }
        HirKind::Alternation(parts) => {
            let any: Option<Vec<_>> = parts.iter().map(|part| needs(part).into_iter().max_by_key(worth)).collect();
            any.map(|any| any.concat()).filter(|any| any.len() <= 48).into_iter().collect()
        }
        _ => Vec::new(),
    }
}

impl std::ops::Deref for Regex {
    type Target = regex::Regex;
    fn deref(&self) -> &regex::Regex {
        self.made()
    }
}

/// Patterns written in the source, asked for all at once: which of them a text matches.
pub fn all_of(patterns: &[String]) -> regex::RegexSet {
    let patterns: Vec<String> = patterns.iter().map(|p| compact(p)).collect();
    regex::RegexSetBuilder::new(patterns).dfa_size_limit(1 << 20).build().expect("valid patterns")
}

/// A pattern written in the source.
pub fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a valid pattern")
}

/// Letters: of the Latin script exactly the ones there are, of the others their whole blocks.
const LETTERS: &str = r"A-Za-z\x{AA}\x{B5}\x{BA}\x{C0}-\x{D6}\x{D8}-\x{F6}\x{F8}-\x{2C1}\x{370}-\x{1FFF}\x{2C00}-\x{2DFF}\x{3040}-\x{A4CF}\x{A4D0}-\x{ABFF}\x{AC00}-\x{D7FF}\x{F900}-\x{FDFF}\x{FE70}-\x{FEFE}\x{FF10}-\x{FFDC}\x{1D400}-\x{1D7FF}\x{20000}-\x{3FFFF}";

/// `pattern` with those classes written out, inside a `[…]` and outside of one.
fn compact(pattern: &str) -> String {
    let mut out = String::with_capacity(4 * pattern.len());
    let (mut rest, mut class) = (pattern, 0u32);
    while let Some(c) = rest.chars().next() {
        let (set, len) = match rest {
            _ if rest.starts_with(r"\w") => (Some(("[", r"0-9_\x{300}-\x{36F}", LETTERS)), 2),
            _ if rest.starts_with(r"\W") && class == 0 => (Some(("[^", r"0-9_\x{300}-\x{36F}", LETTERS)), 2),
            _ if rest.starts_with(r"\d") => (Some(("[", "0-9", "")), 2),
            _ if rest.starts_with(r"\p{L}") => (Some(("[", "", LETTERS)), 5),
            // (An escaped character stands for itself, a bracket too.)
            _ if c == '\\' => (None, 1 + rest[1..].chars().next().map_or(0, char::len_utf8)),
            _ => (None, c.len_utf8()),
        };
        let (here, after) = rest.split_at(len);
        rest = after;
        match set {
            Some((_, some, more)) if class > 0 => out.extend([some, more]),
            Some((open, some, more)) => out.extend([open, some, more, "]"]),
            None => out.push_str(here),
        }
        match c {
            '[' => {
                class += 1;
                // (A "]" right after its opening is one of a class's characters.)
                for first in ["^", "]"] {
                    if let Some(after) = rest.strip_prefix(first) {
                        out.push_str(first);
                        rest = after;
                    }
                }
            }
            ']' => class = class.saturating_sub(1),
            _ => {}
        }
    }
    // (A bracket in a comment of a `(?x)` pattern: nothing is known of the classes after it.)
    if class == 0 {
        out
    } else {
        pattern.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_compact_pattern_finds_what_the_written_one_finds() {
        let texts = [
            "Öffne die Datei über_größe-2.txt um 12:30, bitte!", "naïve café: 100 % \"Zoë\" [x]", "Spiel Молчат Дома", "play 東京 now", "שלום 5",
            "a\\w and a\\d", "", "½ cup, €5", "test \u{1F600} hi", "co\u{308}ne", "it's Max Mustermann's",
        ];
        for pattern in [
            r"\w+", r"\W+", r"\d+", r"\p{L}+", r"[\w .-]{1,8}\.txt", r"[^\w\s]+", r"[]\w]+", r"[^]\w]+", r"\[(\w)\]", r"\\w", r"(?i)\bö\w*", r"(?P<h>\d{1,2}):(\d\d)",
            r"[\p{L}][\p{L} ]{1,30}", r"[\W_]+", r"[[:alpha:]\d]+", "(?x) \\w+ # a [comment\n \\d", r"\w{2,}(?:'s)?\b",
        ] {
            let (written, small) = (regex::Regex::new(pattern).unwrap(), Regex::new(pattern).unwrap());
            for text in texts {
                let groups = |c: regex::Captures| c.iter().map(|g| g.map(|g| g.range())).collect::<Vec<_>>();
                let found: Vec<_> = small.captures_iter(text).map(groups).collect();
                assert_eq!(found, written.captures_iter(text).map(groups).collect::<Vec<_>>(), "{pattern} in {text}");
                assert_eq!(small.captures(text).map(groups), written.captures(text).map(groups), "{pattern} in {text}");
                assert_eq!(small.is_match(text), written.is_match(text), "{pattern} in {text}");
                assert_eq!(small.find(text).map(|m| m.range()), written.find(text).map(|m| m.range()), "{pattern} in {text}");
                assert_eq!(small.find_iter(text).map(|m| m.range()).collect::<Vec<_>>(), written.find_iter(text).map(|m| m.range()).collect::<Vec<_>>(), "{pattern} in {text}");
                assert_eq!(small.replace_all(text, "<$1$h>"), written.replace_all(text, "<$1$h>"), "{pattern} in {text}");
                assert_eq!(small.replace(text, "$0-"), written.replace(text, "$0-"), "{pattern} in {text}");
            }
        }
        assert!(Regex::new("(").is_err());
    }

    #[test]
    fn what_a_pattern_needs_is_what_its_matches_hold() {
        let needs = |pattern: &str| needs(&regex_syntax::parse(pattern).unwrap());
        assert_eq!(needs(r"(?i)^(?:please )?(open|close|show me) the (?:mixer|sound)\b"), [vec!["mixer", "sound"], vec!["open", "close", "show me"], vec![" the "]]);
        assert_eq!(needs(r"(?i)\bkeks\b"), [["keks"]]);
        assert_eq!(needs(r"(?:tv)+ x?"), [["tv"]]);
        for nothing_known in [r"\w+", r"a|b", r"(?:open|\d+) x?", r"(?:open )?", "", "[aä]"] {
            assert_eq!(needs(nothing_known), Vec::<Vec<String>>::new(), "{nothing_known}");
        }
        // Capitals, other scripts' letters and the letters that only fold to one.
        for (pattern, text) in [("(?i)keks", "KE\u{212A}\u{17F}E KEK\u{17F}"), ("(?i)öl über", "ÖL ÜBER"), ("(?i)молчат", "МОЛЧАТ"), ("İx", "aİx"), ("(?i)straße", "STRAẞE"), ("ab|cd", "xcd")] {
            assert!(Regex::new(pattern).unwrap().is_match(text), "{pattern} in {text}");
        }
        let weather = Regex::new(r"(?i)\bweather\b").unwrap();
        assert!(!weather.is_match("play some music") && weather.made.get().is_none());
        assert!(weather.is_match("The Weather, please") && weather.made.get().is_some());
        assert!(weather.is_match(&format!("{} weather", "word ".repeat(200))));
    }

    /// The patterns written in the source beside the sentences of the corpus: a text said to lack what a
    /// pattern needs is none it matches.
    #[test]
    fn no_pattern_misses_a_sentence_for_what_it_needs() {
        fn strings(value: &serde_json::Value, out: &mut Vec<String>) {
            match value {
                serde_json::Value::String(s) => out.push(s.clone()),
                serde_json::Value::Array(all) => all.iter().for_each(|v| strings(v, out)),
                serde_json::Value::Object(all) => all.values().for_each(|v| strings(v, out)),
                _ => {}
            }
        }
        let files = |folder: &str, end: &str| -> Vec<String> {
            let all = std::fs::read_dir(folder).unwrap().flatten().map(|f| f.path());
            all.filter(|f| f.to_string_lossy().ends_with(end)).map(|f| std::fs::read_to_string(f).unwrap()).collect()
        };
        let mut said = Vec::new();
        for text in files("tests/fixtures", ".json") {
            strings(&serde_json::from_str(&text).unwrap(), &mut said);
        }
        said.retain(|s| s.contains(' ') && s.len() <= 512);
        said.sort();
        said.dedup();
        said.extend(said.iter().step_by(9).map(|s| s.to_uppercase()).collect::<Vec<_>>());
        let sources = files("src", ".rs");
        let written = |open: &str, close: &str| sources.iter().flat_map(|s| s.split(open).skip(1)).filter_map(|s| Some(s.split_once(close)?.0.to_string())).collect::<Vec<_>>();
        let mut patterns = [written("r\"", "\""), written("r#\"", "\"#")].concat();
        patterns.sort();
        patterns.dedup();
        let (known, hidden) = (std::sync::atomic::AtomicUsize::new(0), std::sync::atomic::AtomicUsize::new(0));
        std::thread::scope(|scope| {
            for part in patterns.chunks(patterns.len() / 8 + 1) {
                let (said, known, hidden) = (&said, &known, &hidden);
                scope.spawn(move || {
                    for pattern in part {
                        let Ok(re) = Regex::new(pattern) else { continue };
                        known.fetch_add(usize::from(!re.needs.is_empty()), std::sync::atomic::Ordering::Relaxed);
                        for text in said.iter().filter(|text| !re.may_match(text)) {
                            hidden.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            assert!(!re.made().is_match(text), "{pattern} in {text}");
                        }
                    }
                });
            }
        });
        let (known, hidden) = (known.into_inner(), hidden.into_inner());
        println!("{} patterns, {known} of them need something; {} sentences; {hidden} pairs told apart without a search", patterns.len(), said.len());
        assert!(known > 2000 && said.len() > 500, "{known} patterns, {} sentences", said.len());
    }

    /// Every module takes its patterns from here; only what must tell a language model's own
    /// tokens apart needs the crate's exact letters.
    #[test]
    fn nobody_compiles_a_pattern_past_this() {
        for file in std::fs::read_dir("src").unwrap().flatten() {
            let name = file.file_name().into_string().unwrap();
            if name != "pattern.rs" && name != "voice_nano.rs" {
                let text = std::fs::read_to_string(file.path()).unwrap();
                assert!(!text.contains(concat!("regex::", "Regex::new")) && !text.contains(concat!("use regex::", "Regex")), "{name}: crate::pattern::Regex instead");
            }
        }
    }
}
