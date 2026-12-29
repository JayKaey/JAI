//! What the well-known openings are about, in two or three sentences: "what's the idea of the Italian game?",
//! "what should I play against e4?", "which opening suits an attacking player?". Whoever wants to play one then
//! is asked whether to learn it at the board (`chess_openings`).

use crate::chess_openings::telling;
use crate::pattern::{re, Regex};
use serde_json::{json, Value};
use std::sync::LazyLock;

/// An opening by the words that tell it from the others, its name, its idea, and what the other side does.
const IDEAS: &[(&str, &str, &str, &str)] = &[
    ("italian", "Italian Game", "White's bishop goes to c4 at once and looks at f7, the weakest square beside the black king. Castle early, then build the centre with c3 and d4.", "Bring your bishop to c5 and castle, or your knight to f6, which hits the pawn on e4 at once."),
    ("ruy lopez", "Ruy Lopez", "White's bishop goes to b5 and leans on the knight that guards e5. It is slow pressure: castle, c3 and d4, and a small edge that lasts.", "Ask the bishop at once with a6, then knight to f6 and castle."),
    ("scotch", "Scotch Game", "White opens the centre at once with d4. The pieces get free lines on both sides, so quick development counts more than long plans.", "Take on d4 and bring the knight to f6 or the bishop to c5, both hit White's centre."),
    ("vienna", "Vienna Game", "White brings the queen's knight out first and keeps the way free for the f-pawn: a King's Gambit with more behind it.", "Knight to f6, and answer f4 with d5."),
    ("kings gambit", "King's Gambit", "White gives the f-pawn to pull Black's pawn off e5, then takes the centre and attacks along the f-file. It is sharp, and White's own king stands open too.", "Take the pawn and hold on to it with g5, or strike back at once with d5."),
    ("queens gambit", "Queen's Gambit", "White offers the c-pawn to draw Black's d-pawn out of the centre. It is no real gift: if Black takes it, White gets it back and owns the centre.", "Decline it with e6 or c6 and hold the centre, or take the pawn and give it back in time."),
    ("london", "London System", "White sets up the same way against nearly everything: bishop to f4, pawns on d4, e3 and c3, then the knight to e5. Little to learn, and solid.", "Play c5 early and bring the queen to b6, where she looks at b2."),
    ("english", "English Opening", "White begins at the side with c4 and fights for d5 without showing the centre pawns yet. The bishop often goes to g2.", "e5 takes the centre at once, c5 mirrors it and stays quiet."),
    ("sicilian", "Sicilian Defense", "Black answers e4 with c5 and fights for d4 from the side. The game is not symmetrical: White attacks on the king's side, Black along the c-file.", "Knight to f3 and d4 opens the game. With c3 on move two there is less to learn."),
    ("french", "French Defense", "Black builds a wall with e6 and d5 and strikes at White's centre with c5. It is solid, and the price is the bishop on c8, which stays shut in for long.", "Push on with e5 and hold the centre with c3, or guard e4 with the knight on c3."),
    ("caro kann", "Caro-Kann Defense", "Black backs d5 with the c-pawn, so the light-squared bishop can come out before e6. Few weak spots and good endgames, with a little less room.", "Push on with e5 and take room, or trade on d5 for a simple game."),
    ("scandinavian", "Scandinavian Defense", "Black hits the pawn on e4 at once with d5. The queen comes out early and loses a move, and Black gets a simple, solid set-up for it.", "Take on d5 and chase the queen with the knight on c3."),
    ("pirc", "Pirc Defense", "Black lets White take the centre and aims at it from afar with the bishop on g7, then strikes back with e5 or c5.", "Take the centre with d4 and f4, or develop calmly and castle."),
    ("kings indian", "King's Indian Defense", "Black lets White have the centre, castles quickly behind the bishop on g7, then strikes with e5 and storms the white king with the f-pawn.", "Take the centre, castle, and open the queen's side with c5 before Black's attack arrives."),
    ("nimzo indian", "Nimzo-Indian Defense", "Black's bishop pins the knight on c3, so White can't push e4. Black often gives the bishop for the knight and leaves White with doubled pawns.", "Queen to c2 keeps the pawns whole, e3 develops calmly."),
    ("slav", "Slav Defense", "Black holds d5 with the c-pawn and keeps the light-squared bishop's way free. It is one of the most solid answers to the Queen's Gambit.", "Develop both knights and take the pawn back with a4 and e3 if Black grabs it."),
    ("dutch", "Dutch Defense", "Black takes hold of e4 with the f-pawn and plays for an attack on the king's side. It is bold: Black's own king stands a little open.", "Put the bishop on g2, castle, and open the centre when Black's king is still loose."),
    ("petrovs", "Petrov's Defense", "Black attacks White's e-pawn instead of guarding the own one. It leads to even, quiet games.", "Take on e5 and go back with the knight after d6, or open the centre with d4."),
];

/// The first moves by themselves, and the kinds of players.
const AGAINST: &[(&str, &str)] = &[
    ("e4", "Against e4: e5 if you like open games, the Caro-Kann or the French if you like it solid, the Sicilian if you like it sharp, Sir."),
    ("d4", "Against d4: d5 with e6 or c6 behind it if you like it solid, the King's Indian if you like it sharp, Sir."),
    ("c4", "Against c4: e5 takes the centre at once, c5 or e6 keeps it quiet, Sir."),
    ("nf3", "Against knight f3: d5 and then develop as against d4, Sir."),
];
const ATTACK: &str = "For attack: the King's Gambit or the Vienna as White, the Sicilian or the King's Indian as Black, Sir.";
const SOLID: &str = "For a solid game: the London System as White, the Caro-Kann or the Slav as Black, Sir.";
const BEGINNER: &str = "To begin with: the Italian Game as White, and as Black e5 against e4 and d5 against d4, Sir. Simple aims and few traps.";

static IDEA: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"^(?:(?:whats|what is|what are|explain|tell me|explain to me|erkläre?|erkläre? mir|was ist) (?:the |die |der )?(?:main |whole |haupt)?(?:ideas?|point|plan|plans|aim|goal|idee|ideen|sinn) (?:of|behind|in|with|hinter|von|bei|der|des) (?P<a>.+)",
        r"|(?:explain|describe) (?:to me |me )?(?P<b>.+?)(?: to me)?|whats (?P<c>.+) about|what is (?P<d>.+) about|how does (?P<e>.+) work|why (?:do people|would i|should i|does anyone) play (?P<f>.+)",
        r"|tell me (?:something |more )?about (?P<g>.+)|erkläre? mir (?P<h>.+)|worum geht es (?:bei|in|beim) (?P<i>.+))$"
    ))
});
static ANSWER: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"^(?:(?:what|which opening) (?:should|do|can|could|would) (?:i|you) (?:play|do) (?:against|versus|vs) |how (?:do|should|can) i (?:answer|play against|beat|meet|counter) |(?:whats |what is )?(?:the |a )?(?:best|good) (?:answer|reply|response|opening|defen[cs]e) (?:to|against) ",
        r"|was (?:spiele?|soll|kann) ich gegen |wie (?:spiele?|antworte) ich (?:gegen|auf) )(?P<it>.+?)(?: (?:spielen|as black|as white|in chess|im schach))*$"
    ))
});
static SUITS: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"^(?:(?:what|which) (?:chess )?openings? (?:fits?|suits?|is good for|are good for|should|would|do you recommend for)|(?:whats |what is |recommend |give me )?(?:a|the best|some) (?:good |solid |sharp )?(?:chess )?openings? for|welche eröffnung (?:passt zu|ist gut für|empfiehlst du))\b.*?",
        r"\b(?:(?P<attack>attack\w*|aggressive|sharp|angreif\w*|angriff\w*|aggressive[nr]?)|(?P<solid>solid|patient|quiet|calm|positional|defensive|ruhige[nr]?|solide[nr]?)|(?P<new>beginners?|a new player|starters?|anfänger\w*))\b"
    ))
});

/// "What's the idea of the Italian game?" (`s`: the fast path's normalised phrase): the chess tool's arguments.
pub fn command(s: &str) -> Option<Value> {
    let known = |said: &str| {
        let words = telling(said).join(" ");
        IDEAS.iter().find(|(key, ..)| *key == words).map(|(key, ..)| *key)
    };
    if let Some(c) = IDEA.captures(s) {
        let said = ["a", "b", "c", "d", "e", "f", "g", "h", "i"].iter().find_map(|name| c.name(name))?.as_str();
        // ("Explain the French", "tell me about London", "the Dutch": of chess only with its word for it.)
        let of_chess = ["opening", "defen", "gambit", "game", "system", "chess", "eröffnung", "verteidigung", "partie", "schach"].iter().any(|word| said.contains(word));
        let by_name = ["sicilian", "caro kann", "ruy lopez", "kings indian", "nimzo indian", "scandinavian"];
        return known(said).filter(|key| of_chess || by_name.contains(key)).map(|key| json!({ "action": "idea", "name": key }));
    }
    if let Some(c) = ANSWER.captures(s) {
        let it = c["it"].trim_start_matches("the ").trim_start_matches("move ").replace(' ', "");
        if let Some((first, _)) = AGAINST.iter().find(|(first, _)| *first == it || *first == "nf3" && it == "knightf3") {
            return Some(json!({ "action": "idea", "against": first }));
        }
        return known(&c["it"]).map(|key| json!({ "action": "idea", "against": key }));
    }
    let c = SUITS.captures(s)?;
    let kind = if c.name("attack").is_some() { "attack" } else if c.name("solid").is_some() { "solid" } else { "beginner" };
    Some(json!({ "action": "idea", "against": kind }))
}

/// What he says to it.
pub fn told(args: &Value) -> Result<String, String> {
    let opening = |key: &Value| IDEAS.iter().find(|(name, ..)| key == *name);
    if let Some((_, name, idea, _)) = opening(&args["name"]) {
        return Ok(format!("{idea} Shall I teach you the {name}?"));
    }
    match args["against"].as_str().unwrap_or("") {
        "attack" => Ok(ATTACK.into()),
        "solid" => Ok(SOLID.into()),
        "beginner" => Ok(BEGINNER.into()),
        first if AGAINST.iter().any(|(it, _)| *it == first) => Ok(AGAINST.iter().find(|(it, _)| *it == first).map_or("", |(_, line)| line).into()),
        _ => opening(&args["against"]).map(|(_, name, _, against)| format!("Against the {name}: {}{}", against[..1].to_lowercase(), &against[1..])).ok_or_else(|| "I know no opening of that name, Sir.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_openings_idea_is_told_and_nothing_else_is_taken_for_one() {
        let asked = |said: &str| command(&crate::intents::normalize_phrase(said));
        for (said, key, value) in [
            ("What's the idea of the Italian game?", "name", "italian"),
            ("Explain the Sicilian Defence", "name", "sicilian"),
            ("Explain the Caro-Kann to me", "name", "caro kann"),
            ("What's the point of the London system?", "name", "london"),
            ("Tell me about the Queen's Gambit opening", "name", "queens gambit"),
            ("Why do people play the King's Indian?", "name", "kings indian"),
            ("Was ist die Idee hinter der sizilianischen Verteidigung?", "name", "sicilian"),
            ("Erklär mir die italienische Partie", "name", "italian"),
            ("What should I play against e4?", "against", "e4"),
            ("How do I answer d4?", "against", "d4"),
            ("What do I play against the London system?", "against", "london"),
            ("Was spiele ich gegen e4?", "against", "e4"),
            ("Which opening fits an attacking player?", "against", "attack"),
            ("What's a good opening for beginners?", "against", "beginner"),
            ("Which opening suits a solid player?", "against", "solid"),
        ] {
            let args = asked(said).unwrap_or_else(|| panic!("{said}"));
            assert_eq!((&args["action"], &args[key]), (&json!("idea"), &json!(value)), "{said}");
            assert!(told(&args).is_ok_and(|line| line.len() > 40), "{said}");
        }
        for said in ["Explain the French revolution", "Tell me about London", "Explain Dutch grammar", "What's the idea of this song?", "What should I play against boredom?", "What should I play?", "Explain this error", "How does a computer work?", "Tell me about the solar system"] {
            assert_eq!(asked(said), None, "{said}");
        }
        for (key, name, ..) in IDEAS {
            assert_eq!(telling(name).join(" "), *key, "{name}: the lesson finds it");
            assert!(crate::chess_openings::lesson(name, None, 0).is_some(), "{name}");
        }
        let offered = crate::intents::offered_action(&told(&json!({"name": "italian"})).unwrap()).unwrap();
        assert_eq!((offered.0, offered.1["action"].as_str()), (crate::chess::TOOL, Some("learn")), "his yes begins the lesson");
    }
}
