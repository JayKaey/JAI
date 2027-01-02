//! "Guess my animal": Sir thinks of one and J.A.I. finds it by yes and no, each time with the question that
//! splits what is left most evenly. "Think of an animal": the other way round, Sir asks and he answers. Both
//! live from one small table, so nothing is asked of the language model and nothing is made up.

use crate::crash_guard::lock;
use crate::kit::say;
use crate::pattern::{re, Regex};
use serde_json::{json, Value};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

pub const TOOL: &str = "animal_game";
/// So long he waits for the next word of the game.
const WAITS: Duration = Duration::from_secs(240);

/// What an animal is or does: the letter that stands for it in the table, his question, and the words Sir may ask it with.
const TRAITS: [(char, &str, &str); 21] = [
    ('m', "Is it a mammal?", r"mammal|säugetier"),
    ('b', "Is it a bird?", r"bird|vogel"),
    ('r', "Is it a reptile or an amphibian?", r"reptile|amphibian|reptil"),
    ('i', "Is it an insect or a spider?", r"insect|spider|bug\b|insekt"),
    ('w', "Does it live in the water?", r"(?:live|lives|swim|swims|lebt|schwimmt)\b.*(?:water|sea|ocean|wasser|meer)|\bswim|\bschwimm|fish\b|fisch"),
    ('f', "Can it fly?", r"\bfly|\bflies|fliegen|fliegt|wings|flügel"),
    ('4', "Does it have four legs?", r"(?:four|4|vier) (?:legs|feet|paws|beine)"),
    ('L', "Is it bigger than a person?", r"(?:bigger|larger|taller|heavier|größer) (?:than|als) (?:a |an |me|i |ein)|\b(?:big|large|huge|groß)\b"),
    ('s', "Is it smaller than a cat?", r"smaller than|\b(?:small|tiny|little|klein)\b|kleiner als"),
    ('h', "Does it live with people, in a house or on a farm?", r"\b(?:pet|farm|house|home|domestic|tame|haustier|bauernhof)\b"),
    ('c', "Does it eat meat?", r"meat|carnivore|hunt|predator|dangerous|fleisch|raubtier|gefährlich"),
    ('u', "Does it have fur?", r"\bfur\b|furry|fluffy|hair|\bfell\b"),
    ('e', "Does it lay eggs?", r"\beggs?\b|\beier\b"),
    ('H', "Does it have horns or antlers?", r"horns?|antlers|hörner|geweih"),
    ('A', "Would you meet it in the wild in Africa?", r"africa|savanna|afrika"),
    ('E', "Would you meet it outdoors in Europe?", r"europe|germany|forest|europa|deutschland|wald"),
    ('k', "Does it live where there is ice and snow?", r"ice|snow|cold|arctic|antarctic|pole\b|eis|schnee|kalt"),
    ('t', "Does it have stripes or spots?", r"stripes?|striped|spots|spotted|pattern|streifen|flecken|gepunktet"),
    ('q', "Is it known for being fast?", r"\bfast\b|quick|speed|run|schnell|rennt"),
    ('g', "Is it awake mostly at night?", r"night|nocturnal|nacht"),
    ('x', "Is it grey, or black and white?", r"gr[ea]y|black and white|black|white|grau|schwarz|weiß"),
];

/// The animals, each with the letters of what is true of it.
const ANIMALS: [(&str, &str); 62] = [
    ("dog", "m4hcuE"), ("cat", "m4hcuEgq"), ("horse", "m4LhuEq"), ("cow", "m4LhuHtEx"), ("pig", "m4hE"), ("sheep", "m4huHE"), ("goat", "m4huHE"), ("donkey", "m4huEx"),
    ("rabbit", "m4shuEq"), ("hamster", "m4shug"), ("guinea pig", "m4shu"), ("mouse", "m4shuEgx"), ("rat", "m4shuEgx"), ("hedgehog", "m4sEg"), ("squirrel", "m4suEq"), ("fox", "m4cuEgq"),
    ("wolf", "m4cuEgxk"), ("bear", "m4LcuE"), ("polar bear", "m4Lcukxw"), ("deer", "m4LuHEq"), ("wild boar", "m4LuEg"), ("badger", "m4cuEgtx"), ("bat", "mfsuEg"), ("lion", "m4LcuAq"),
    ("tiger", "m4Lcutg"), ("leopard", "m4cuAtqg"), ("cheetah", "m4cuAtq"), ("elephant", "m4LAx"), ("giraffe", "m4LuAtH"), ("zebra", "m4LuAtqx"), ("rhinoceros", "m4LAHx"), ("hippopotamus", "m4LAwgx"),
    ("monkey", "muA"), ("gorilla", "mLuAx"), ("camel", "m4LuhA"), ("kangaroo", "mLuq"), ("koala", "m4uxg"), ("panda", "m4Lux"), ("dolphin", "mwLcqx"), ("whale", "mwLxk"),
    ("seal", "mwLcukx"), ("penguin", "bwekcx"), ("chicken", "behsE"), ("duck", "befhwE"), ("goose", "befhwEx"), ("owl", "befcEg"), ("eagle", "befcEq"), ("parrot", "befh"),
    ("pigeon", "befsEx"), ("ostrich", "beLAq"), ("swan", "befwEx"), ("crocodile", "r4LcewA"), ("snake", "rceEt"), ("turtle", "r4ewh"), ("lizard", "r4secEq"), ("frog", "r4sewE"),
    ("shark", "wLcqx"), ("goldfish", "wshe"), ("octopus", "wce"), ("bee", "ifsetEh"), ("butterfly", "ifsetE"), ("spider", "iscegE"),
];

enum Game {
    /// He guesses: what Sir has answered, and what he has just asked (a trait, or an animal by its place).
    Asks { answers: Vec<(usize, bool)>, asked: Asked, count: usize, no: Vec<usize> },
    /// Sir guesses: the animal he thinks of, and how many questions there were.
    Thinks { animal: usize, count: usize },
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Asked {
    Trait(usize),
    Animal(usize),
}

static GAME: Mutex<Option<(Instant, Game)>> = Mutex::new(None);

fn is(animal: usize, of: usize) -> bool {
    ANIMALS[animal].1.contains(TRAITS[of].0)
}

pub fn running() -> bool {
    let mut game = lock(&GAME);
    if game.as_ref().is_some_and(|(at, _)| at.elapsed() > WAITS) {
        *game = None;
    }
    game.is_some()
}

/// Who is left, the likeliest first: one answer may be a slip, two are not.
fn left(answers: &[(usize, bool)], no: &[usize]) -> Vec<usize> {
    let wrong = |a: usize| answers.iter().filter(|(of, yes)| is(a, *of) != *yes).count();
    let fits = |slips: usize| (0..ANIMALS.len()).filter(|a| !no.contains(a) && wrong(*a) == slips).collect::<Vec<_>>();
    let sure = fits(0);
    if sure.is_empty() { fits(1) } else { sure }
}

/// What he asks next: the trait nearest to half of them, or the animal where one is left.
fn next(answers: &[(usize, bool)], no: &[usize]) -> Option<Asked> {
    let left = left(answers, no);
    let split = |of: usize| (2 * left.iter().filter(|a| is(**a, of)).count()).abs_diff(left.len());
    let best = (0..TRAITS.len()).filter(|of| !answers.iter().any(|(was, _)| was == of) && split(*of) < left.len()).min_by_key(|of| split(*of));
    match (left.len(), best) {
        (0, _) => None,
        (1, _) | (_, None) => left.first().map(|a| Asked::Animal(*a)),
        (_, Some(of)) => Some(Asked::Trait(of)),
    }
}

fn a(name: &str) -> String {
    format!("{} {name}", if name.starts_with(['a', 'e', 'i', 'o', 'u']) { "an" } else { "a" })
}

fn question(asked: Asked) -> String {
    match asked {
        Asked::Trait(of) => TRAITS[of].1.to_string(),
        Asked::Animal(animal) => format!("Is it {}?", a(ANIMALS[animal].0)),
    }
}

/// An order to play (`s`: the fast path's phrase).
pub fn command(s: &str) -> Option<Value> {
    static HE: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:(?:can you |could you |try to |lets play )?guess (?:my animal|what animal i(?:m| am)? (?:think(?:ing)?(?: of)?)|the animal i(?:m| am)? think(?:ing)?(?: of)?|what i(?:m| am) thinking(?: of)?)|i(?:m| am)? think(?:ing)? of an animal(?: guess (?:it|which(?: one)?))?|(?:rate|errate) (?:mein tier|an welches tier ich denke)|ich denke an ein tier)$")
    });
    static SIR: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:(?:can you |could you |please )?think of an animal(?: (?:and (?:let me|ill|i will|i) guess(?: it)?|i guess))?|(?:lets |can we |i want to )?play (?:(?:20|twenty) questions|(?:the )?(?:animal (?:game|guessing(?: game)?)|guess the animal))(?: with me)?|(?:20|twenty) questions|denk(?:e)? (?:dir |an )(?:ein|einem) tier(?: aus)?(?: und ich rate)?|(?:lass uns )?tiere raten)$")
    });
    if HE.is_match(s) { Some(json!({ "action": "guess" })) } else if SIR.is_match(s) { Some(json!({ "action": "think" })) } else { None }
}

pub fn run(args: &Value) -> Result<String, String> {
    if args["action"] == "think" {
        let animal = (crate::ears::now_ms() as usize / 7) % ANIMALS.len();
        *lock(&GAME) = Some((Instant::now(), Game::Thinks { animal, count: 0 }));
        return Ok(say("I have one. Ask me yes or no.", "I have one, Sir. Ask me anything with a yes or a no."));
    }
    let asked = next(&[], &[]).ok_or("I have run out of animals, Sir.")?;
    *lock(&GAME) = Some((Instant::now(), Game::Asks { answers: Vec::new(), asked, count: 1, no: Vec::new() }));
    let first = question(asked);
    Ok(say(format!("Think of an animal. {first}"), format!("Very well, Sir: think of one, and answer yes or no. {first}")))
}

/// Yes, no, or neither.
fn yes_or_no(s: &str) -> Option<bool> {
    static YES: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:oh |well |äh |um )?(?:yes|yeah|yep|yup|sure|correct|right|exactly|it is|it does|it can|i think so|mostly|usually|sometimes|ja|jep|genau|richtig|stimmt|meistens|manchmal)\b"));
    static NO: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:oh |well |äh |um )?(?:no|nope|nah|not|wrong|never|it isnt|it is not|it doesnt|it does not|it cant|i dont think so|nein|nee|nö|falsch|nicht|nie)\b"));
    if NO.is_match(s) { Some(false) } else { YES.is_match(s).then_some(true) }
}

/// What he says to a word of the game; None where it is no part of it (an order, talk), which then goes its way.
pub fn heard(text: &str) -> Option<String> {
    static GIVES_UP: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:i give up|give up|tell me(?: what it is)?|what is it|whats it|ich gebe auf|sag es mir|stop(?: the game| playing)?|enough|quit|end the game|no more)$"));
    if !running() {
        return None;
    }
    let s = crate::intents::normalize_phrase(text);
    let s = s.trim_start_matches("jai ").trim_start_matches("jay ").to_string();
    let mut held = lock(&GAME);
    let (at, game) = held.as_mut()?;
    let over = GIVES_UP.is_match(&s);
    let line = match game {
        Game::Asks { answers, asked, count, no } => {
            if over {
                *held = None;
                return Some("As you wish, Sir. It stays your secret.".into());
            }
            let yes = yes_or_no(&s)?;
            match (*asked, yes) {
                (Asked::Animal(animal), true) => {
                    let line = format!("{}, in {count} question{}. Elementary, Sir.", a(ANIMALS[animal].0), if *count == 1 { "" } else { "s" });
                    *held = None;
                    return Some(line[..1].to_uppercase() + &line[1..]);
                }
                (Asked::Animal(animal), false) => no.push(animal),
                (Asked::Trait(of), yes) => answers.push((of, yes)),
            }
            let Some(more) = next(answers, no).filter(|_| *count < 24) else {
                *held = None;
                return Some("You have beaten me, Sir. I don't know that one.".into());
            };
            (*asked, *count) = (more, *count + 1);
            question(more)
        }
        Game::Thinks { animal, count } => {
            let name = ANIMALS[*animal].0;
            if over {
                let line = format!("It was {}, Sir.", a(name));
                *held = None;
                return Some(line);
            }
            let words: Vec<&str> = s.split(' ').collect();
            let named = |animal: &str| words.windows(animal.split(' ').count()).any(|w| { let w = w.join(" "); w == animal || w == format!("{animal}s") });
            // (The longest name first: a polar bear is no bear.)
            let guess = ANIMALS.iter().map(|(n, _)| *n).filter(|n| named(n)).max_by_key(|n| n.len());
            if guess == Some(name) {
                let line = format!("Yes, {}! {} question{}, Sir.", a(name), *count + 1, if *count == 0 { "" } else { "s" });
                *held = None;
                return Some(line);
            }
            let asks = s.starts_with("is ") || s.starts_with("does ") || s.starts_with("can ") || s.starts_with("has ") || s.starts_with("do ") || s.starts_with("ist ") || s.starts_with("hat ") || s.starts_with("kann ") || s.starts_with("lebt ") || s.starts_with("would ");
            if guess.is_none() && !asks {
                return None;
            }
            *count += 1;
            if let Some(guess) = guess {
                format!("No, it isn't {}.", a(guess))
            } else {
                static ASKED: LazyLock<Vec<Regex>> = LazyLock::new(|| TRAITS.iter().map(|(_, _, words)| re(words)).collect());
                match ASKED.iter().position(|words| words.is_match(&s)) {
                    Some(of) => if is(*animal, of) { "Yes, Sir.".to_string() } else { "No, Sir.".to_string() },
                    None => { *count -= 1; "That I can't say of it, Sir. Ask me another way.".to_string() }
                }
            }
        }
    };
    *at = Instant::now();
    Some(line)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (One game stands at a time: the tests of it take turns.)
    static TURN: Mutex<()> = Mutex::new(());

    #[test]
    fn he_finds_every_animal_of_the_table() {
        let mut most = 0;
        for animal in 0..ANIMALS.len() {
            let (mut answers, mut no, mut count) = (Vec::new(), Vec::new(), 0);
            loop {
                count += 1;
                assert!(count <= 24, "{} is not found: {answers:?}", ANIMALS[animal].0);
                match next(&answers, &no).unwrap() {
                    Asked::Animal(a) if a == animal => break,
                    Asked::Animal(a) => no.push(a),
                    Asked::Trait(of) => answers.push((of, is(animal, of))),
                }
            }
            most = most.max(count);
        }
        assert!(most <= 14, "{most} questions at most");
        assert!(ANIMALS.iter().all(|(_, of)| of.chars().all(|c| TRAITS.iter().any(|(t, ..)| *t == c))), "a letter nobody knows");
    }

    #[test]
    fn a_game_is_played_to_its_end() {
        let _turn = lock(&TURN);
        assert!(run(&json!({ "action": "guess" })).unwrap().contains('?'));
        assert_eq!(heard("open the calculator"), None, "an order is no answer");
        let mut said = 0;
        while running() && said < 30 {
            let asked = match &lock(&GAME).as_ref().unwrap().1 { Game::Asks { asked, .. } => *asked, _ => unreachable!() };
            let owl = ANIMALS.iter().position(|(n, _)| *n == "owl").unwrap();
            let yes = match asked { Asked::Trait(of) => is(owl, of), Asked::Animal(a) => a == owl };
            let line = heard(if yes { "Yes." } else { "No, it isn't" }).unwrap();
            said += 1;
            assert!(line.ends_with('?') || line.starts_with("An owl, in "), "{line}");
        }
        assert!(!running() && said < 15);
        *lock(&GAME) = Some((Instant::now(), Game::Thinks { animal: ANIMALS.iter().position(|(n, _)| *n == "polar bear").unwrap(), count: 0 }));
        for (asked, answer) in [("Is it a mammal?", "Yes, Sir."), ("Can it fly?", "No, Sir."), ("Does it live where there is snow?", "Yes, Sir."), ("Is it a bear?", "No, it isn't a bear."), ("Is it a polar bear?", "Yes, a polar bear! 5 questions, Sir.")] {
            assert_eq!(heard(asked).as_deref(), Some(answer), "{asked}");
        }
        assert_eq!(heard("Yes"), None, "the game is over");
    }

    #[test]
    fn it_is_asked_for_in_words() {
        for (said, action) in [("guess my animal", "guess"), ("im thinking of an animal", "guess"), ("guess what im thinking of", "guess"), ("think of an animal and let me guess", "think"), ("lets play twenty questions", "think"), ("play 20 questions with me", "think"), ("ich denke an ein tier", "guess"), ("denk dir ein tier aus", "think")] {
            assert_eq!(command(said), Some(json!({ "action": action })), "{said}");
        }
        for other in ["play animal crossing", "i think of you", "what animal is this", "guess the song", "play animals by maroon 5"] {
            assert_eq!(command(other), None, "{other}");
        }
    }
}
