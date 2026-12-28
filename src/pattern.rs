//! The patterns J.A.I. reads words with: `regex::Regex`, made small.

/// A pattern whose `\w`, `\W`, `\d` and `\p{L}` are a few wide ranges. The regex crate writes
/// them as the exact letters of every script there is: 55 KB of program for one `\w` and 30 KB
/// more for each thread that searches with it, and thirty times that for a `[\w ]{1,30}`. His
/// patterns held 345 MB that way (2026-12-24).
#[derive(Debug, Clone)]
pub struct Regex(regex::Regex);

impl Regex {
    pub fn new(pattern: &str) -> Result<Self, regex::Error> {
        // (What a search learns of a pattern may grow to a quarter of the crate's 2 MB.)
        let build = |p: &str| regex::RegexBuilder::new(p).dfa_size_limit(1 << 19).build();
        build(&compact(pattern)).or_else(|_| build(pattern)).map(Self)
    }
}

impl std::ops::Deref for Regex {
    type Target = regex::Regex;
    fn deref(&self) -> &regex::Regex {
        &self.0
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
                let found = |r: &regex::Regex| r.captures_iter(text).map(|c| c.iter().map(|g| g.map(|g| g.range())).collect::<Vec<_>>()).collect::<Vec<_>>();
                assert_eq!(found(&small), found(&written), "{pattern} in {text}");
            }
        }
        assert!(Regex::new("(").is_err());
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
