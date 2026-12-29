//! Openings learnt at the board (2026-12-28): "teach me the Italian game", "practise the Sicilian".
//! The book (`assets/chess_openings.txt`) holds the lines; of the opening Sir names he takes the
//! most travelled one and plays the other side of it. The first time through an arrow shows each
//! of Sir's moves, the second time he finds them alone. "Another line" is the next variation.
//! `chess` plays the lesson, `chess_board` shows it.

use crate::chess_engine::{square_of, Move};
use crate::pattern::{re, Regex};
use serde_json::{json, Value};
use std::cmp::Reverse;
use std::collections::HashMap;
use std::sync::LazyLock;

/// The most half-moves a lesson has.
const LONGEST: usize = 13;
/// "Teach me an opening": one of these, in turn.
const WELL_KNOWN: &[&str] = &["italian game", "london system", "sicilian defense", "queens gambit", "caro kann", "ruy lopez", "scotch game", "french defense", "vienna game", "kings indian defense"];

#[derive(Clone)]
pub struct Lesson {
    /// "Italian Game: Giuoco Piano".
    pub name: &'static str,
    /// Both sides' moves, from the start on; the last is Sir's.
    pub moves: Vec<Move>,
    /// Sir plays White.
    pub white: bool,
    /// The first time through: an arrow shows each move.
    pub shown: bool,
    /// Where his last move went, and whether it was the line's.
    pub sign: Option<(u8, bool)>,
    /// The words he asked with, the side he chose, and which of the variations this is.
    pub asked: String,
    pub side: Option<bool>,
    pub nth: usize,
}

struct Line {
    name: &'static str,
    /// "e2e4e7e5…"
    moves: &'static str,
    /// The name as it is heard; how much of it is the opening's, before the variation.
    plain: String,
    family: usize,
}

static LINES: LazyLock<Vec<Line>> = LazyLock::new(|| {
    crate::chess_review::BOOK_LINES
        .lines()
        .filter_map(|line| {
            let mut fields = line.split('\t');
            let (moves, name) = (fields.next()?, fields.nth(1)?);
            let family = plain(name.split(':').next()?).len();
            Some(Line { name, moves, plain: plain(name), family })
        })
        .collect()
});

/// A name as it is heard: "Queen's Gambit Declined" and "queens gambit declined" are one.
fn plain(name: &str) -> String {
    let letters: String = name
        .to_lowercase()
        .chars()
        .filter(|c| !matches!(c, '\'' | '’'))
        .map(|c| match c {
            'é' | 'è' | 'ê' => 'e',
            'ö' | 'ó' | 'ø' | 'ô' => 'o',
            'ä' | 'á' | 'à' | 'å' | 'ã' => 'a',
            'ü' | 'ú' => 'u',
            'ć' | 'č' | 'ç' => 'c',
            'š' | 'ś' => 's',
            'í' => 'i',
            'ñ' => 'n',
            c if c.is_alphanumeric() => c,
            _ => ' ',
        })
        .collect();
    letters.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The words of a name that tell it from the others, German ones as the book has them.
pub(crate) fn telling(asked: &str) -> Vec<String> {
    const LITTLE: &[&str] = &[
        "the", "a", "an", "of", "in", "my", "some", "called", "chess", "opening", "openings", "defense", "defence", "game", "variation", "line", "system", "die", "der", "das", "den", "eine", "einen", "eroffnung", "verteidigung", "variante",
        "partie", "schach", "schacheroffnung",
    ];
    const GERMAN: &[(&str, &str)] = &[
        ("italienisch", "italian"), ("sizilianisch", "sicilian"), ("spanisch", "ruy lopez"), ("spanish", "ruy lopez"), ("franzosisch", "french"), ("damengambit", "queens gambit"), ("konigsgambit", "kings gambit"),
        ("konigsindisch", "kings indian"), ("damenindisch", "queens indian"), ("nimzoindisch", "nimzo indian"), ("skandinavisch", "scandinavian"), ("englisch", "english"), ("wiener", "vienna"), ("hollandisch", "dutch"),
        ("londoner", "london"), ("schottisch", "scotch"), ("russisch", "petrovs"), ("russian", "petrovs"), ("petrov", "petrovs"), ("petroff", "petrovs"), ("slawisch", "slav"), ("katalanisch", "catalan"), ("aljechin", "alekhine"),
        ("vierspringer", "four knights"), ("zweispringer", "two knights"), ("angenommen", "accepted"), ("abgelehnt", "declined"),
    ];
    plain(asked)
        .split(' ')
        .flat_map(|word| GERMAN.iter().find(|(german, _)| word.starts_with(german)).map_or(word.to_string(), |(_, book)| book.to_string()).split(' ').map(str::to_string).collect::<Vec<_>>())
        .filter(|word| !word.is_empty() && !LITTLE.contains(&word.as_str()))
        .collect()
}

/// The lines an opening's name means: those of the opening itself before a variation elsewhere
/// that is called after it.
fn meant(asked: &str) -> Vec<&'static Line> {
    let words = telling(asked);
    if words.is_empty() {
        return Vec::new();
    }
    let holds = |text: &str| words.iter().all(|word| text.split(' ').any(|one| one == word));
    let own: Vec<&Line> = LINES.iter().filter(|line| holds(&line.plain[..line.family])).collect();
    // ("Queen's Gambit" alone is neither the accepted one nor the declined.)
    let bare: Vec<&Line> = own.iter().copied().filter(|line| telling(&line.plain[..line.family]).len() == words.len()).collect();
    if bare.len() > 5 {
        bare
    } else if own.is_empty() {
        LINES.iter().filter(|line| holds(&line.plain)).collect()
    } else {
        own
    }
}

/// The lesson for the opening he names: its variation with the most lines, or the `nth` after it.
pub fn lesson(asked: &str, side: Option<bool>, nth: usize) -> Option<Lesson> {
    let lines = meant(asked);
    let mut variations: Vec<(&str, Vec<&Line>)> = Vec::new();
    for line in lines {
        let name = line.name.split(',').next().unwrap_or(line.name);
        match variations.iter_mut().find(|(known, _)| *known == name) {
            Some((_, its)) => its.push(line),
            None => variations.push((name, vec![line])),
        }
    }
    // (The opening itself comes before its variations: the Declined begins 1.d4 d5 2.c4 e6, not with a detour.)
    let words = telling(asked).len();
    variations.sort_by_key(|(name, its)| (telling(name).len() != words, Reverse(its.len())));
    let (_, its) = variations.get(nth % variations.len().max(1))?;
    let root = its.iter().min_by_key(|line| line.moves.len())?;
    // From there on what most lines of the book play.
    let mut way = root.moves[..root.moves.len().min(LONGEST * 4)].to_string();
    while way.len() < LONGEST * 4 {
        let mut next: HashMap<&str, usize> = HashMap::new();
        for line in LINES.iter().filter(|line| line.moves.len() > way.len() && line.moves.starts_with(&way)) {
            *next.entry(&line.moves[way.len()..way.len() + 4]).or_default() += 1;
        }
        let Some((step, _)) = next.into_iter().max_by_key(|(step, many)| (*many, Reverse(*step))) else { break };
        way.push_str(step);
    }
    let family = &root.plain[..root.family];
    let white = side.unwrap_or(!(family.contains("defense") || family.contains("declined") || family.contains("countergambit")));
    let mut moves: Vec<Move> = (0..way.len()).step_by(4).map_while(|at| Some(Move { from: square_of(&way[at..at + 2])?, to: square_of(&way[at + 2..at + 4])?, becomes: None })).collect();
    if (moves.len() % 2 == 1) != white {
        moves.pop();
    }
    (moves.len() > 2).then(|| Lesson { name: root.name, moves, white, shown: true, sign: None, asked: asked.to_string(), side, nth })
}

/// "Again", "from the start", "nochmal".
pub fn again(s: &str) -> bool {
    static AGAIN: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:(?:and |now )?(?:once )?again|once more|one more time|(?:show|play|repeat|do)(?: me)? (?:it|that|this|the line|that line|this line)(?: again| once more)?|(?:again )?from the (?:start|beginning|top)|(?:und )?noch ?mal|noch einmal|von vorne?)$")
    });
    AGAIN.is_match(s)
}

/// "Teach me the Italian game", "practise the Sicilian with me", "bring mir das Damengambit bei"
/// (`at_the_board`: a lesson is on it, for "another line").
pub fn command(s: &str, at_the_board: bool) -> Option<Value> {
    static TEACH: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:(?:can|could|will|would) you |(?:lets|let us|i want to|id like to|help me(?: to)?|lass uns|ich will|ich möchte) )?",
            r"(?:(?P<show>show me|zeig mir|zeige mir)|teach (?:me|you)|learn|practi[cs]e|train|drill|go through|bring mir|übe|üben|lern|lerne|trainiere?) ",
            r"(?P<name>.+?)(?: (?:with me|mit mir|bei|beibringen|üben|lernen))*(?: (?:as|with|als|mit) (?P<side>white|black|weiß|schwarz))?(?: (?:with me|mit mir|bei))?$"
        ))
    });
    static AN_OPENING: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:an?|a new|another|some|eine?|eine neue|noch eine) (?:chess ?|schach ?)?(?:openings?|eröffnung)$"));
    static NAMED: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:openings?|defen[cs]e|gambit|variation|attack|chess|eröffnung|verteidigung|variante|\S*gambit|schach\S*)\b"));
    static ANOTHER: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:show me |teach me |give me |zeig mir )?(?:another|the next|a different|next|noch eine|eine andere|die nächste|nächste) (?:line|variation|one|variante|linie))$"));
    if at_the_board && ANOTHER.is_match(s) {
        return Some(json!({ "action": "learn", "next": true }));
    }
    let c = TEACH.captures(s)?;
    let name = &c["name"];
    let mut args = json!({ "action": "learn" });
    if let Some(side) = c.name("side") {
        args["white"] = matches!(side.as_str(), "white" | "weiß").into();
    }
    if AN_OPENING.is_match(name) {
        return Some(args);
    }
    // ("Show me the French" is no opening, "teach me French" no chess; "teach me the piano" is in no book.)
    const BY_ITSELF: &[&str] = &["sicilian", "caro kann", "ruy lopez", "queens gambit", "kings gambit", "kings indian", "queens indian", "nimzo indian", "najdorf", "grunfeld", "damengambit", "konigsgambit", "fried liver"];
    let said = plain(name);
    let bare = ["the ", "die ", "das ", "den "].iter().find_map(|article| said.strip_prefix(article)).unwrap_or(&said);
    // ("Show me the London system" is one; the solar system is in no book, `meant`.)
    let of_chess = NAMED.is_match(name) || bare.ends_with(" system") || c.name("show").is_none() && (BY_ITSELF.contains(&bare) || bare.split(' ').any(|word| ["game", "system", "line", "partie"].contains(&word)));
    if !of_chess {
        return None;
    }
    if meant(name).is_empty() {
        return None;
    }
    args["name"] = name.into();
    Some(args)
}

/// One of the well-known ones, the next each time.
pub fn some_opening() -> &'static str {
    let at = crate::kit::get("chess", "lessons").and_then(|kept| kept["n"].as_u64()).unwrap_or(0);
    let _ = crate::kit::put("chess", "lessons", &json!({ "n": at + 1 }));
    WELL_KNOWN[at as usize % WELL_KNOWN.len()]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chess_engine::Position;

    fn written(lesson: &Lesson) -> Vec<String> {
        let mut now = Position::start();
        lesson
            .moves
            .iter()
            .map(|m| {
                assert!(now.legal().contains(m), "{}: {m:?}", lesson.name);
                let said = now.written(*m);
                now = now.after(*m);
                said
            })
            .collect()
    }

    #[test]
    fn an_opening_is_found_by_its_name() {
        for (said, name, white, begins) in [
            ("the Italian game", "Italian Game", true, "e4 e5 Nf3 Nc6 Bc4"),
            ("Sicilian defence", "Sicilian Defense", false, "e4 c5"),
            ("sizilianische Verteidigung", "Sicilian Defense", false, "e4 c5"),
            ("queen's gambit declined", "Queen's Gambit Declined", false, "d4 d5 c4 e6"),
            ("Damengambit", "Queen's Gambit", true, "d4 d5 c4"),
            ("the London system", "London System", true, "d4"),
            ("Caro-Kann", "Caro-Kann Defense", false, "e4 c6"),
            ("the Najdorf variation", "Sicilian Defense: Najdorf", false, "e4 c5 Nf3 d6 d4 cxd4 Nxd4 Nf6 Nc3 a6"),
            ("Evans Gambit", "Italian Game: Evans Gambit", true, "e4 e5 Nf3 Nc6 Bc4 Bc5 b4"),
            ("Wiener Partie", "Vienna Game", true, "e4 e5 Nc3"),
            ("Spanische Partie", "Ruy Lopez", true, "e4 e5 Nf3 Nc6 Bb5"),
        ] {
            let lesson = lesson(said, None, 0).unwrap_or_else(|| panic!("{said}"));
            let line = written(&lesson).join(" ");
            assert!(lesson.name.contains(name) || name == "Queen's Gambit" && lesson.name.starts_with(name), "{said}: {}", lesson.name);
            assert!(line.starts_with(begins), "{said}: {line}");
            assert_eq!((lesson.white, lesson.moves.len() % 2 == 1), (white, white), "{said}: the last move is Sir's");
            assert!((3..=LONGEST).contains(&lesson.moves.len()), "{said}: {line}");
        }
        let two: Vec<&str> = (0..2).map(|nth| lesson("italian", None, nth).unwrap().name).collect();
        assert_ne!(two[0], two[1], "another line is another variation");
        assert!(lesson("the violin", None, 0).is_none() && lesson("the game", None, 0).is_none());
        assert!(!lesson("italian", Some(false), 0).unwrap().white, "the side he chose");
        assert!(again("again") && again("once more") && again("noch einmal") && !again("again and again") && !again("play it on the tv"));
        for known in WELL_KNOWN {
            assert!(lesson(known, None, 0).is_some_and(|lesson| lesson.moves.len() >= 7), "{known}");
        }
    }

    #[test]
    fn he_is_asked_for_an_opening() {
        for (said, name) in [
            ("teach me the italian game", "the italian game"),
            ("practice the sicilian defense with me", "the sicilian defense"),
            ("lets practise the london system", "the london system"),
            ("show me the vienna opening", "the vienna opening"),
            ("bring mir die sizilianische verteidigung bei", "die sizilianische verteidigung"),
            ("teach me the caro kann", "the caro kann"),
        ] {
            assert_eq!(command(s_of(said), false), Some(json!({ "action": "learn", "name": name })), "{said}");
        }
        assert_eq!(command("teach me the sicilian defense as black", false).unwrap()["white"], false);
        assert_eq!(command("teach me a chess opening", false), Some(json!({ "action": "learn" })));
        assert_eq!((command("another line", true), command("another line", false)), (Some(json!({ "action": "learn", "next": true })), None));
        for other in ["teach me the piano", "teach me french", "learn english", "show me the italian", "show me the game", "practice my presentation", "teach me a new word", "show me rome", "train my model", "teach me spanish"] {
            assert_eq!(command(other, false), None, "{other}");
        }
    }

    fn s_of(said: &str) -> &str {
        said
    }
}
