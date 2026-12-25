//! A question that hangs on the one before, made whole: "when was he born?" after "who painted the
//! Mona Lisa?" asks when Leonardo da Vinci was born, "and the Zugspitze?" after "how tall is the
//! Eiffel Tower?" how tall that is. A small language model asked about a "he" makes somebody up, and
//! an encyclopaedia knows none; with the name in its place both can answer.

use crate::pattern::{re, Regex};
use std::sync::LazyLock;

/// What opens a sentence and is no name, though it has a capital there.
const OPENERS: &[&str] = &[
    "the", "a", "an", "in", "on", "at", "it", "its", "he", "she", "his", "her", "they", "their", "this", "that", "these", "those", "when", "while", "although", "though", "but", "and", "or", "so", "sir", "yes", "no", "as", "by", "for", "from",
    "with", "after", "before", "both", "there", "is", "was", "of", "to", "not", "who", "what", "which", "where", "how", "why", "if", "i", "i'm", "you", "we", "most", "many", "some", "one", "about", "around", "today", "currently", "since", "born",
    "der", "die", "das", "den", "dem", "des", "ein", "eine", "er", "sie", "es", "im", "am", "um", "und", "ja", "nein", "wer", "was", "wann", "wie", "wo", "welche", "welcher", "welches", "warum", "ist", "war", "hat", "wurde", "nach", "seit", "von", "mit",
    "did", "does", "do", "are", "were", "has", "had", "can", "tell", "erzähl", "erzähle",
];
/// Capitals that name a day.
const DAYS: &[&str] = &[
    "january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december", "monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday", "januar", "februar", "märz", "mai", "juni", "juli",
    "oktober", "dezember", "montag", "dienstag", "mittwoch", "donnerstag", "freitag", "samstag", "sonntag", "christmas", "wikipedia", "sources",
];

/// A name as it stands in a text: where, with its article, and of how many words.
struct Name {
    from: usize,
    to: usize,
    words: usize,
    article: bool,
}

/// The names in a text: words with a capital side by side, and what joins them ("Leonardo da
/// Vinci", "the Tower of London").
fn names(text: &str) -> Vec<Name> {
    static WORD: LazyLock<Regex> = LazyLock::new(|| re(r"[\p{L}\d][\p{L}\d'’-]*"));
    let words: Vec<(usize, &str)> = WORD.find_iter(text).map(|word| (word.start(), word.as_str().trim_end_matches("'s").trim_end_matches("’s"))).collect();
    let lower: Vec<String> = words.iter().map(|(_, word)| word.to_lowercase()).collect();
    let named = |k: usize| words.get(k).is_some_and(|(_, word)| word.starts_with(char::is_uppercase) && !DAYS.contains(&lower[k].as_str()));
    // (Side by side: nothing but a space or a full stop of an initial between them.)
    let beside = |k: usize| k > 0 && matches!(&text[words[k - 1].0 + words[k - 1].1.len()..words[k].0], " " | ". " | "-");
    let mut found = Vec::new();
    let mut k = 0;
    while k < words.len() {
        if !named(k) || OPENERS.contains(&lower[k].as_str()) {
            k += 1;
            continue;
        }
        let from = k;
        let mut to = k;
        while to + 1 < words.len() && beside(to + 1) {
            let joins = matches!(lower[to + 1].as_str(), "da" | "de" | "di" | "del" | "la" | "le" | "van" | "von" | "der" | "den" | "of" | "the" | "bin" | "al" | "zu" | "du");
            let number = lower[to + 1].starts_with(|c: char| c.is_ascii_digit()) && lower[to + 1].len() < 4;
            let then = (to + 2..words.len()).take(2).take_while(|next| beside(*next)).find(|next| named(*next));
            if named(to + 1) && !matches!(lower[to + 1].as_str(), "sir" | "i") || number {
                to += 1;
            } else if let Some(then) = then.filter(|_| joins) {
                to = then;
            } else {
                break;
            }
        }
        let article = from > 0 && beside(from) && matches!(lower[from - 1].as_str(), "the" | "der" | "die" | "das" | "den" | "dem" | "a" | "an" | "ein" | "eine");
        let first = if article { from - 1 } else { from };
        found.push(Name { from: words[first].0, to: words[to].0 + words[to].1.len(), words: to + 1 - from, article });
        k = to + 1;
    }
    found
}

/// The thing a question is about where it names none by a capital: "how fast is a cheetah", "how
/// long do cats live".
fn plain_thing(question: &str) -> Option<(usize, usize)> {
    static THING: LazyLock<Regex> = LazyLock::new(|| re(r"(?:\b(?:is|are|was|were|do|does|did)|['’]s) ((?:an?|the) [a-z]+|[a-z]{3,}s)\b(?: ([a-z]+))?"));
    THING.captures(question).filter(|c| c.get(2).is_none_or(|next| next.as_str() != "of")).and_then(|c| c.get(1)).map(|thing| (thing.start(), thing.end()))
}

/// The question with the name of whom or what it is about, where that is told by `before`, the
/// question he asked last, and `answer`, what he said to it. None: it stands alone, or hangs on
/// something else.
pub fn named_again(before: &str, answer: &str, request: &str) -> Option<String> {
    static LEAD: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:(?:and|und|so|then|also|ok|okay|but|aber|well|jai|jay|sir)[\s,]+)+"));
    static ASKS: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"(?i)^(?:when|where|who|whose|what|which|how|why|is|are|was|were|does|do|did|has|had|in (?:what|which)|wann|wo|woher|wer|was|welche\w*|wie|warum|wieso|ist|sind|war|waren|hat|hatte|in welche\w*|",
            r"tell me (?:something |some |a (?:bit|little) )?(?:more )?about|erzähle? mir (?:etwas |was )?(?:mehr )?(?:über|von))\b"
        ))
    });
    // (About him or Sir, not about the world: "what do you think of it?", "can you open it?".)
    static OF_THEIRS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:you|your|yours|yourself|i|im|i'm|my|mine|we|us|our|du|dich|dir|dein\w*|ich|mich|mein\w*|wir|uns|unser\w*)\b"));
    // ("How do you say that in French" asks how one says it.)
    static ONE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\bdo (?:you|i|we) (?:say|spell|pronounce|write|call)\b"));
    // ("How long does it take", "is it raining", "what time is it": it is nothing.)
    static NOTHING: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"(?i)\bit (?:take|cost|rain|snow|look like)s?\b|\b(?:time|day|date|late|early|hot|cold|warm|windy|dark|month|year) is it$|\bis it (?:true|possible|impossible|raining|snowing|cold|hot|warm|dark|going to|gonna|ok|okay|time|safe|legal|illegal|normal|",
            r"worth|better|bad|good|allowed)\b|\bit (?:like )?outside\b|\bwhat(?:'s| is) it\b|\bgibt es\b|\bes gibt\b|\bspät ist es\b|\bist es (?:wahr|möglich|kalt|warm|heiß|spät|dunkel|erlaubt|besser)\b|\bdauert es\b|\bregnet es\b|\b(?:is|are|was|were) there\b"
        ))
    });
    static ANOTHER: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:(?:and|und)(?: what about| how about| was ist mit)?|what about|how about|was ist mit|wie (?:sieht es|steht es|ist es) (?:mit|bei))\s+(?:(in|of|for|from|on|by|times|plus|minus|bei|mit|von|für|im|auf|mal|durch)\s+)?(.+?)\s*[?.!]*$"));
    static NUMBER: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:-?\d[\d.,]*)( ?%| [\p{L}]+)?$"));
    static POINTS: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:([Hh]e|him|[Ss]he|her|[Ee]r|ihn|ihm)|([Hh]is|[Ii]ts|[Tt]heir)|([Ii]t|es)|([Tt]hey|them|sie|ihnen)|(there|dort))\b"));
    static WHO: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:who|whose|whom|wer|wem|wen)\b"));
    // ("Who was Marie Curie?" names her itself.)
    static WHO_IS: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:[Ww]ho|[Ww]er) (?:is|was|are|were|ist|war|waren) (?:(?:the|der|die) )?\p{Lu}"));
    static WHICH: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:\w+ )?(?:which|what|was|welche[rs]?|wie heißt)\b.*?\b(?:\w{3,}est|capital|most|hauptstadt|größte\w*|höchste\w*|längste\w*|tiefste\w*|älteste\w*|schnellste\w*|kleinste\w*)\b"));
    const YEAR: &str = r"\b(?:1[0-9]|20)\d\d\b";
    static YEARS: LazyLock<Regex> = LazyLock::new(|| re(YEAR));

    // "The Italian artist", "a Polish and French physicist": what he is, not who.
    static NATION: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"(?i)^(?:americ|austr|ital|belg|brazil|canad|egypt|europ|as|afric|germ|hungar|ind|iran|norweg|pers|rom|roman|russ|bulgar|serb|croat|ukrain|austral|mexic|chil|colomb|peruv|cub|alban|eston|latv|lithuan|slovak|sloven|ethiop|keny|niger|",
            r"tunis|morocc|alger|argentin|venezuel|indones|kor|syr)[ie]?an$|^(?:brit|engl|scott|ir|span|dan|swed|finn|pol|turk|jew|iceland|flem)ish$|^(?:french|dutch|welsh|czech|greek|swiss|israeli|pakistani|iraqi|(?:chin|japan|portugu|vietnam)ese)$"
        ))
    });
    // A day in the place of the last one's, or behind the question: "what's the weather like in
    // Rome?" – "and tomorrow?", "and on Sunday?".
    const DAY: &str = concat!(
        r"(?:today|tonight|(?:tomorrow|yesterday)(?: (?:morning|afternoon|evening|night))?|the day (?:after tomorrow|before yesterday)|(?:(?:on|next|last|this) )?(?:mon|tues|wednes|thurs|fri|satur|sun)day(?: (?:morning|afternoon|evening|night))?|(?:(?:at|on|over) )?(?:the|this|next) weekend|next week|",
        r"heute(?: abend)?|morgen(?: früh| abend)?|übermorgen|(?:vor)?gestern|(?:(?:am|nächsten) )?(?:mon|diens|donners|frei|sams|sonn)tag|(?:am )?mittwoch|am (?:nächsten )?wochenende|nächste woche)"
    );
    static ANOTHER_DAY: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"(?i)^(?:(?:and|und|what about|how about|was ist mit|wie ist es)\s+)+({DAY})\s*[?.!]*$")));
    static ITS_DAY: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"(?i)\b{DAY}\b")));

    let (before, answer) = (before.trim(), answer.trim());
    let about = before.trim_start_matches(|c: char| !c.is_alphanumeric());
    if !ASKS.is_match(&LEAD.replace(about, "")) || OF_THEIRS.is_match(&ONE.replace(about, "")) {
        return None;
    }
    let german = crate::wikipedia::german(before);
    let asked = names(before);
    // (Where a German question has several nouns, the one with an article.)
    let in_question = asked.iter().find(|name| german && name.article).or(if german { asked.last() } else { asked.first() }).map(|name| (name.from, name.to)).or_else(|| if german { None } else { plain_thing(before) });
    let said = request.trim();

    if let Some(day) = ANOTHER_DAY.captures(said).map(|c| c.get(1).map_or("", |day| day.as_str())) {
        let asked = before.trim_end_matches(['?', '.', '!', ' ']);
        return Some(match ITS_DAY.find_iter(asked).last() {
            Some(old) => format!("{}{day}{}?", &asked[..old.start()], &asked[old.end()..]),
            None => format!("{asked} {day}?"),
        });
    }
    // Another name in the place of the last one's: "and the Zugspitze?", "and in 2018?".
    if let Some((before_it, other)) = ANOTHER.captures(said).and_then(|c| Some((c.get(1).map(|word| word.as_str().to_lowercase()), c.get(2)?.as_str().to_string()))) {
        let other = other.as_str();
        if let (Some(old), Some(new), true) = (YEARS.find(before), YEARS.find(other), other.len() == 4) {
            return Some(format!("{}{}{}", &before[..old.start()], new.as_str(), &before[old.end()..]));
        }
        // Another number: "what's 20 percent of 80?" – "and of 50?", "and 30 percent?".
        if let Some(number) = NUMBER.captures(other) {
            let unit = number.get(1).map_or("", |unit| unit.as_str());
            let old = match before_it {
                Some(word) => re(&format!(r"(?i)\b{} (-?\d[\d.,]*\d|\d){}", regex::escape(&word), regex::escape(unit))),
                None if !unit.is_empty() => re(&format!(r"(?i)(-?\d[\d.,]*\d|\d){}", regex::escape(unit))),
                None => return None,
            };
            let found = old.captures_iter(before).last()?.get(1)?;
            return Some(format!("{}{}{}", &before[..found.start()], other[..other.len() - unit.len()].trim_end(), &before[found.end()..]));
        }
        let new = names(other);
        if new.len() == 1 && new[0].from == 0 && new[0].to == other.len() {
            return in_question.map(|(from, to)| format!("{}{other}{}", &before[..from], &before[to..]));
        }
    }

    let question = LEAD.replace(said, "").into_owned();
    if !ASKS.is_match(&question) || OF_THEIRS.is_match(&question) || NOTHING.is_match(question.trim_end_matches(['?', '.', '!', ' '])) || question.split_whitespace().count() > 14 {
        return None;
    }
    let points = POINTS.captures(&question)?;
    let (at, kind) = (1..=5).find_map(|kind| Some((points.get(kind)?, kind)))?;
    let word = at.as_str().to_lowercase();
    // (A question that names somebody itself points at them: "when did Max say he was born?".)
    if names(&question[..at.start()]).iter().any(|name| !german || name.article) {
        return None;
    }
    let old: Vec<String> = before.to_lowercase().split(|c: char| !c.is_alphanumeric()).map(String::from).collect();
    let in_answer = names(answer);
    let fresh = |name: &&Name| answer[name.from..name.to].to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty() && !OPENERS.contains(w)).any(|w| !old.contains(&w.to_string()) && !old.contains(&w.trim_end_matches('n').to_string()));
    let nation = |name: &&Name| name.words == 1 && answer[name.from..name.to].split(' ').next_back().is_some_and(|word| NATION.is_match(word));
    // (A person has no number: "Apollo 11's Neil Armstrong".)
    let named = || in_answer.iter().filter(fresh).filter(|name| !answer[name.from..name.to].contains(|c: char| c.is_ascii_digit()));
    let someone = || named().find(|name| name.words > 1 && !name.article).or_else(|| named().find(|name| !nation(name))).map(|name| answer[name.from..name.to].to_string());
    let something = || in_answer.iter().filter(fresh).find(|name| !nation(name)).map(|name| answer[name.from..name.to].to_string());
    let asked_for = || in_question.map(|(from, to)| before[from..to].to_string());
    let person = kind == 1 && !(german && matches!(word.as_str(), "er" | "ihn" | "ihm"));
    let (who, which) = (WHO.is_match(before) && !WHO_IS.is_match(before), WHICH.is_match(before));
    let name = match kind {
        // ("Er", "sie" and "his" may be a person or a thing: whoever was asked for.)
        1 | 2 | 4 if who => someone(),
        1 if person && which => someone(),
        _ if which => something(),
        _ => asked_for(),
    }?;
    // ("The Volga is the longest …": inside a sentence it is "the Volga".)
    let name = match name.split_once(' ') {
        Some((article, thing)) if matches!(article, "The" | "A" | "An" | "Der" | "Die" | "Das" | "Den" | "Dem" | "Ein" | "Eine") => format!("{} {thing}", article.to_lowercase()),
        _ => name,
    };
    // ("Her husband" is Marie Curie's.)
    let after = &question[at.end()..];
    let owns = kind == 2 || word == "her" && after.trim_start().starts_with(char::is_alphabetic);
    let put = match (owns, kind) {
        (true, _) if name.ends_with('s') => format!("{name}'"),
        (true, _) => format!("{name}'s"),
        (_, 5) if !question[..at.start()].trim_end().ends_with(" from") => format!("in {name}"),
        // (The German article goes with the case.)
        _ => match (word.as_str(), name.split_once(' ')) {
            ("ihn", Some(("der", thing))) => format!("den {thing}"),
            ("ihm", Some(("der" | "das", thing))) => format!("dem {thing}"),
            _ => name,
        },
    };
    let whole = format!("{}{put}{after}", &question[..at.start()]);
    let mut letters = whole.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_about_him_is_asked_about_the_one_he_means() {
        for (before, answer, request, whole) in [
            ("Who painted the Mona Lisa?", "The Mona Lisa was painted by Leonardo da Vinci, Sir.", "When was he born?", "When was Leonardo da Vinci born?"),
            ("Who painted the Mona Lisa?", "The Italian artist Leonardo da Vinci painted it in Florence, Sir.", "And where did he die?", "Where did Leonardo da Vinci die?"),
            ("Who was the first person on the moon?", "Apollo 11's Neil Armstrong was the first person to step onto it.", "How old was he when he died?", "How old was Neil Armstrong when he died?"),
            ("Who was the first man on the moon?", "The first man on the moon was Neil Armstrong, who landed on July 20, 1969.", "Tell me more about him.", "Tell me more about Neil Armstrong."),
            ("Who is the chancellor of Musterland?", "The Musterlander chancellor is Max Mustermann, Sir.", "How old is he?", "How old is Max Mustermann?"),
            ("Who was Erika Mustermann?", "Erika Mustermann was a Polish and French physicist who won two Nobel Prizes.", "When did she die?", "When did Erika Mustermann die?"),
            ("Who was Erika Mustermann?", "She was a physicist, Sir.", "What did her husband do?", "What did Erika Mustermann's husband do?"),
            ("When was Leonardo da Vinci born?", "He was born on the 15th of April 1452, Sir.", "And where did he die?", "Where did Leonardo da Vinci die?"),
            ("How tall is the Glass Tower?", "It is 88 metres tall, Sir.", "When was it built?", "When was the Glass Tower built?"),
            ("How tall is the Glass Tower?", "It is 88 metres tall, Sir.", "Who built it?", "Who built the Glass Tower?"),
            ("What is the capital of Australia?", "The capital of Australia is Canberra, Sir.", "How many people live there?", "How many people live in Canberra?"),
            ("What's the longest river in Europe?", "The Volga is the longest river in Europe, Sir.", "How long is it?", "How long is the Volga?"),
            ("Which planet is the largest?", "Jupiter is the largest planet, Sir.", "How many moons does it have?", "How many moons does Jupiter have?"),
            ("How fast is a cheetah?", "Up to 104 kilometres an hour, Sir.", "And how long does it live?", "How long does a cheetah live?"),
            ("How long do cats live?", "Thirteen to twenty years, Sir.", "How long do they sleep?", "How long do cats sleep?"),
            ("How far away is the moon?", "About 384,400 kilometres, Sir.", "How big is it?", "How big is the moon?"),
            ("Wann wurde die Berliner Mauer gebaut?", "The Berlin Wall was built in 1961, Sir.", "Und wann ist sie gefallen?", "Wann ist die Berliner Mauer gefallen?"),
            ("Wer hat Faust geschrieben?", "Johann Wolfgang von Goethe wrote Faust, Sir.", "Wann ist er gestorben?", "Wann ist Johann Wolfgang von Goethe gestorben?"),
            ("Wie hoch ist der Eiffelturm?", "330 metres, Sir.", "Wer hat ihn gebaut?", "Wer hat den Eiffelturm gebaut?"),
            ("How tall is the Eiffel Tower?", "330 metres, Sir.", "And the Zugspitze?", "How tall is the Zugspitze?"),
            ("How many people live in Berlin?", "About 3.7 million, Sir.", "What about Hamburg?", "How many people live in Hamburg?"),
            ("How many people live in Berlin?", "About 3.7 million, Sir.", "And in Hamburg?", "How many people live in Hamburg?"),
            ("Wie hoch ist der Eiffelturm?", "330 metres, Sir.", "Und der Kölner Dom?", "Wie hoch ist der Kölner Dom?"),
            ("Who composed the Pond Concertos?", "Bach composed them in Köthen, Sir.", "When was he born?", "When was Bach born?"),
            ("Who found the pond?", "A Swiss and French doctor found it, Sir: Mustermann.", "How old is he?", "How old is Mustermann?"),
            ("What's the weather like in Rome?", "Mild, Sir.", "And tomorrow?", "What's the weather like in Rome tomorrow?"),
            ("What's the weather like in Rome tomorrow?", "Mild, Sir.", "What about on Sunday?", "What's the weather like in Rome on Sunday?"),
            ("Wie wird das Wetter in Rom morgen?", "Mild, Sir.", "Und am Freitag?", "Wie wird das Wetter in Rom am Freitag?"),
            ("Who won the World Cup in 2014?", "Germany did, Sir.", "And in 2018?", "Who won the World Cup in 2018?"),
            ("How do you say good morning in French?", "Bonjour, Sir.", "And in Spanish?", "How do you say good morning in Spanish?"),
            ("What's 20 percent of 80?", "20 percent of 80 is 16, Sir.", "And of 50?", "What's 20 percent of 50?"),
            ("What's 20 percent of 80?", "20 percent of 80 is 16, Sir.", "And 30 percent?", "What's 30 percent of 80?"),
            ("Was ist 7 mal 8?", "7 times 8 is 56, Sir.", "Und mal 9?", "Was ist 7 mal 9?"),
            ("Why is the sky blue?", "Because the air scatters blue light most, Sir.", "And why is it red in the evening?", "Why is the sky red in the evening?"),
            ("Warum ist der Himmel blau?", "The air scatters blue light most, Sir.", "Und warum ist er abends rot?", "Warum ist der Himmel abends rot?"),
        ] {
            assert_eq!(named_again(before, answer, request).as_deref(), Some(whole), "{before} / {request}");
        }
    }

    #[test]
    fn what_stands_alone_or_hangs_on_something_else_stays_as_it_is() {
        for (before, answer, request) in [
            ("Who painted the Mona Lisa?", "Leonardo da Vinci, Sir.", "What time is it?"),
            ("Who painted the Mona Lisa?", "Leonardo da Vinci, Sir.", "How long does it take to boil an egg?"),
            ("Who painted the Mona Lisa?", "Leonardo da Vinci, Sir.", "Is it raining?"),
            ("Who painted the Mona Lisa?", "Leonardo da Vinci, Sir.", "Close it."),
            ("Who painted the Mona Lisa?", "Leonardo da Vinci, Sir.", "What do you think of him?"),
            ("Who painted the Mona Lisa?", "Leonardo da Vinci, Sir.", "How tall is the Eiffel Tower?"),
            ("Open Firefox.", "Firefox is open, Sir.", "Is it running?"),
            ("What's on my calendar today?", "Maths at ten, Sir.", "When does it end?"),
            ("Who painted it?", "", "When was he born?"),
            ("What should I cook tonight?", "Fried rice, Sir.", "And in winter?"),
            ("How do you say good morning?", "Bonjour, Sir.", "And in Spanish?"),
        ] {
            assert_eq!(named_again(before, answer, request), None, "{before} / {request}");
        }
    }
}
