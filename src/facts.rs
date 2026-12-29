//! What Sir has him remember ("remember that the garage key is under the flower pot") and asks
//! after ("where is the garage key?"): kept and answered at once, without the language model. It
//! still has what is said in German or in a longer way (`Brain::memory_command`), and every
//! question that no kept fact answers for certain.

use crate::intents::Intent;
use crate::memory::{is_identity_key, MemoryEntry, MemoryManager};
use crate::pattern::{re, Regex};
use serde_json::json;
use std::sync::LazyLock;

/// What stands before an order or a question and says nothing of it.
const LEAD: &str = r"(?:(?:please|hey|ok|okay|and|also|so|just|now|can you|could you|will you|i want you to|i need you to|you should|jai|jay)[,\s]+)*";

/// What people do now and then ("I like tea"): with an "s" of Sir, without of "you".
const DOES: &str = "like love hate prefer live work need want drink eat play speak use drive study take wear sleep wake start finish owe own weigh know keep sit collect enjoy watch listen read train run swim walk pay stay support miss dislike get go sing cook ride come leave call spend share";

fn with_s(verb: &str) -> String {
    match verb {
        "go" => "goes".into(),
        _ if verb.ends_with("ch") || verb.ends_with("sh") || verb.ends_with("ss") => format!("{verb}es"),
        _ if verb.ends_with('y') && !verb.ends_with("ay") && !verb.ends_with("oy") => format!("{}ies", &verb[..verb.len() - 1]),
        _ => format!("{verb}s"),
    }
}

/// The words that change between "I" and "Sir", there and back. (What is the same for both, "can"
/// or "lost", is in `SAME`.)
const TURNS: &[(&str, &str)] = &[("am", "is"), ("have", "has"), ("haven't", "hasn't"), ("do", "does"), ("don't", "doesn't"), ("were", "was")];
const SAME: &str = "can can't cannot could couldn't will won't would wouldn't must should shouldn't may might was wasn't had did didn't never always usually often really also still once put left lent gave got bought sold met hid wrote told took saw made paid kept lost found went came ate drank slept won grew was built set hung laid stored locked";

fn plain(text: &str) -> String {
    text.replace(['’', '`'], "'").trim().trim_end_matches(['.', '!', '?', ',']).trim().to_string()
}

/// A sentence of his in the words his memory keeps: "my bike lock code is 4711" is "Sir's bike lock
/// code is 4711". None where it is about J.A.I., about several people, or a word is not known.
fn of_sir(said: &str) -> Option<String> {
    let words: Vec<&str> = said.split_whitespace().collect();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    let about_him = words.first().is_some_and(|w| matches!(w.to_lowercase().as_str(), "i" | "i'm" | "i've" | "i'll" | "i'd"));
    while i < words.len() {
        let bare = words[i].trim_matches(|c: char| !c.is_alphanumeric() && c != '\'').to_lowercase();
        let end = &words[i][words[i].trim_end_matches(|c: char| matches!(c, ',' | ';' | ':')).len()..];
        match bare.as_str() {
            "you" | "your" | "yours" | "yourself" | "we" | "us" | "we're" | "we've" | "you're" => return None,
            "my" | "our" => out.push(if about_him && i > 0 { "his".into() } else { "Sir's".into() }),
            "mine" => out.push(format!("Sir's{end}")),
            "me" => out.push(format!("Sir{end}")),
            "myself" => out.push(format!("himself{end}")),
            "i'm" => out.push("Sir is".into()),
            "i've" => out.push("Sir has".into()),
            "i'll" => out.push("Sir will".into()),
            "i'd" => out.push("Sir would".into()),
            "i" => {
                out.push("Sir".into());
                // The verb, behind a "never" or an "always".
                let mut next = i + 1;
                loop {
                    let verb = words.get(next)?.to_lowercase();
                    if let Some((_, his)) = TURNS.iter().find(|(mine, _)| *mine == verb) {
                        out.push(his.to_string());
                    } else if DOES.split(' ').any(|w| w == verb) {
                        out.push(with_s(&verb));
                    } else if matches!(verb.as_str(), "never" | "always" | "usually" | "often" | "really" | "also" | "still") {
                        out.push(verb);
                        next += 1;
                        continue;
                    } else if SAME.split(' ').any(|w| w == verb) || verb.len() > 4 && verb.ends_with("ed") {
                        out.push(verb);
                    } else {
                        return None;
                    }
                    break;
                }
                i = next;
            }
            _ => out.push(words[i].to_string()),
        }
        i += 1;
    }
    let mut line = out.join(" ");
    let first = line.chars().next()?;
    line.replace_range(..first.len_utf8(), &first.to_uppercase().to_string());
    Some(format!("{line}."))
}

/// The same back, as it is said to him: "Your bike lock code is 4711". None for what is no
/// sentence, or none about him.
pub(crate) fn to_him(kept: &str) -> Option<String> {
    let kept = plain(kept);
    let words: Vec<&str> = kept.split_whitespace().collect();
    if words.len() < 3 {
        return None;
    }
    let mut out: Vec<String> = Vec::new();
    let of_himself = words[0] == "Sir";
    let mut i = 0;
    while i < words.len() {
        let bare = words[i].trim_end_matches([',', ';', ':']);
        let end = &words[i][bare.len()..];
        match bare {
            "Sir's" => out.push("your".into()),
            "his" | "his own" if of_himself => out.push("your".into()),
            "himself" if of_himself => out.push(format!("yourself{end}")),
            "him" if of_himself => out.push(format!("you{end}")),
            "Sir" => {
                out.push(format!("you{end}"));
                while let Some(verb) = words.get(i + 1).filter(|_| end.is_empty()) {
                    let yours = TURNS.iter().find(|(_, his)| his == verb).map(|(mine, _)| if *mine == "am" { "are" } else { mine }.to_string());
                    let yours = yours.or_else(|| DOES.split(' ').find(|does| with_s(does) == *verb).map(str::to_string));
                    out.push(yours.unwrap_or_else(|| verb.to_string()));
                    i += 1;
                    if !matches!(*verb, "never" | "always" | "usually" | "often" | "really" | "also" | "still") {
                        break;
                    }
                }
            }
            _ => out.push(words[i].to_string()),
        }
        i += 1;
    }
    let mut line = out.join(" ");
    let first = line.chars().next()?;
    line.replace_range(..first.len_utf8(), &first.to_uppercase().to_string());
    Some(line)
}

/// Words that name nothing of a fact or a question.
const IDLE: &str = "the a an is are was were am be been being s my me i mine our your you his her hers their its it that this these those what whats which who whos whom whose where wheres when whens why how hows does do did has have had of to in on at for and or about with from by as so there here again now please jai jay sir exactly actually called named name names long far tell know remember remind say said told give kind sort thing get got can could would should will may might again ever still just any some";

/// What is written in two ways or has another word for it.
const TWINS: &[(&str, &str)] = &[
    ("color", "colour"), ("favorite", "favourite"), ("bicycle", "bike"), ("mother", "mum"), ("mom", "mum"), ("father", "dad"), ("passcode", "password"), ("pin", "code"), ("combination", "code"),
    ("television", "tv"), ("telephone", "phone"), ("mobile", "phone"), ("grey", "gray"), ("wlan", "wifi"), ("cellar", "basement"), ("vacation", "holiday"), ("apartment", "flat"), ("goes", "go"),
    ("garbage", "bin"), ("rubbish", "bin"), ("trash", "bin"),
];

/// A word as it is compared: "keys" is "key", "parked" is "park", "lives" is "live".
fn stem(w: &str) -> String {
    let twin = |w: &str| TWINS.iter().find(|(other, _)| *other == w).map_or(w.to_string(), |(_, word)| word.to_string());
    let mut w = twin(w);
    if let Some(short) = w.strip_suffix("ies").filter(|short| short.chars().count() > 2) {
        return format!("{short}y");
    }
    if w.chars().count() > 3 && w.ends_with('s') && !w.ends_with("ss") && !w.ends_with("us") && !w.ends_with("is") {
        w.pop();
    }
    let mut w = twin(&w);
    for end in ["ing", "ed"] {
        if let Some(short) = w.strip_suffix(end).filter(|short| short.chars().count() > 2 && short.contains(['a', 'e', 'i', 'o', 'u', 'y'])) {
            w = short.to_string();
            break;
        }
    }
    if w.chars().count() > 3 && w.ends_with('e') {
        w.pop();
    }
    w
}

/// The words of a text that say what it is about.
fn telling(text: &str) -> Vec<String> {
    let text = text.to_lowercase().replace('’', "'").replace("wi-fi", "wifi");
    let words = text.split(|c: char| !c.is_alphanumeric() && c != '\'').map(|w| w.trim_matches('\'')).filter(|w| !w.is_empty());
    let named = words.map(|w| w.strip_suffix("'s").unwrap_or(w)).filter(|w| !IDLE.split(' ').any(|idle| idle == *w) && !matches!(*w, "i'm" | "don't" | "doesn't"));
    let mut told: Vec<String> = named.map(|w| TWINS.iter().find(|(other, _)| *other == w).map_or(w, |(_, word)| word).to_string()).collect();
    told.dedup();
    told
}

/// What a fact says something of: its words before the verb.
fn subject(fact: &str) -> Vec<String> {
    static VERB: LazyLock<Regex> = LazyLock::new(|| re(r"(?i) (?:is|are|was|were|has|have|had|can|can't|cannot|will|won't|must|should|never|always|usually|doesn't|didn't|lent|gave|left|put|bought|sold|kept|got|\p{Ll}+(?:s|ed)) "));
    let fact = plain(fact);
    telling(VERB.find(&fact).map_or(fact.as_str(), |verb| &fact[..verb.start()]))
}

/// Whether a fact is told of somebody ("Max", "Sir's sister"), and of no thing that lies somewhere.
fn somebody(who: &str) -> bool {
    static KIN: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:mum|mom|mother|dad|father|parents?|brother|sister|son|daughter|wife|husband|girlfriend|boyfriend|friend|grandma|grandpa|grandmother|grandfather|uncle|aunt|cousin|nephew|niece|teacher|boss|neighbou?r|doctor|dentist|colleague|class|team)s?$"));
    let first = who.split(' ').next().unwrap_or("");
    who == "Sir" || KIN.is_match(who) || !matches!(first, "The" | "A" | "An") && !who.contains("'s ") && who.split(' ').all(|w| w.starts_with(char::is_uppercase))
}

/// What a fact is kept under. Another value for the same thing takes the old one's place; two
/// things told of one person stand side by side.
fn key_of(fact: &str) -> String {
    static LIES: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?P<who>.+?) (?:is|are|lies?|hangs?|lives?|stays?|sits?|stands?|goes|belongs) (?:(?:kept|hidden|stored|parked|right|always|usually) )?(?:in|on|under|behind|at|next to|beside|inside|above|near|over|with|between|outside|upstairs|downstairs) (?P<what>.+)$"));
    static CALLED: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?P<who>.+?)(?:'s name is| is called| is named|'s called) (?P<what>.+)$"));
    static IS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?P<who>.+?) (?:is|are|was|=) (?P<what>.+)$"));
    static ONE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:code|number|password|passcode|pin|birthday|address|size|name|favou?rite|combination|plate|email|e-mail|iban|username|login|height|weight|anniversary|allowance|deadline|locker|seat|room|colou?r|limit|price|model|version|brand|average|grade)s?\b"));
    static DOES_AT: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?P<who>.+?) (?:always |usually |often )?(?P<does>starts?|begins?|ends?|finish(?:es)?|opens?|closes?|goes out|goes to bed|comes|leaves|arrives|wakes up|gets up|costs?|weighs?) (?P<what>.+)$"));
    static DAY: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:mon|tues|wednes|thurs|fri|satur|sun)days?\b|\b(?:january|february|march|april|may|june|july|august|september|october|november|december)\b|\d"));
    // ("Sir's dentist is Doctor Mustermann".)
    static WHO: LazyLock<Regex> = LazyLock::new(|| re(r"^(?P<who>(?:Sir's|The) .+?) is (?P<what>(?:\p{Lu}[\w'.-]*)(?: \p{Lu}[\w'.-]*)*)$"));
    let fact = plain(fact);
    let words = |text: &str| telling(text).join(" ");
    let whole = || telling(&fact).into_iter().take(6).collect::<Vec<_>>().join(" ");
    let key = if let Some(c) = CALLED.captures(&fact) {
        format!("{} name", words(&c["who"]))
    } else if let Some(c) = IS.captures(&fact).filter(|c| ONE.is_match(&c["who"])) {
        // ("The code of my bike lock" is the bike lock's code.)
        c["who"].split_once(" of ").map_or_else(|| words(&c["who"]), |(what, of)| format!("{} {}", words(of), words(what)))
    } else if let Some(c) = WHO.captures(&fact) {
        format!("{} name", words(&c["who"]))
    } else if let Some((c, what)) = LIES.captures(&fact).filter(|c| telling(&c["who"]).len() <= 4).and_then(|c| {
        // ("Max is in my class" and "Max lives in Hamburg" stand side by side: only a thing has one place.)
        let what = if DAY.is_match(&c["what"]) { "day" } else if c[0].contains(" live") { "lives" } else if somebody(&c["who"]) { return None } else { "place" };
        Some((c, what))
    }) {
        format!("{} {what}", words(&c["who"]))
    } else if let Some(c) = DOES_AT.captures(&fact) {
        // ("Sir's class starts at nine" from now on, and no longer at eight.)
        format!("{} {}", words(&c["who"]), c["does"].to_lowercase())
    } else if let Some(c) = IS.captures(&fact).filter(|c| telling(&c["what"]).iter().all(|w| w.chars().all(|c| c.is_ascii_digit()) || matches!(w.as_str(), "years" | "old"))) {
        format!("{} age", words(&c["who"]))
    } else {
        whole()
    };
    MemoryManager::normalize_key(if key.trim().is_empty() { &fact } else { &key })
}

/// "Remember that …": the fact, as his memory keeps it. (What has no verb, "remember the milk", what
/// is to be done, "don't forget to call Max", and what only points, "remember this", are not one.)
fn told(text: &str) -> Option<Intent> {
    static TOLD: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(r"(?i)^{LEAD}(?:(?:remember|memori[sz]e|keep in mind|bear in mind|don'?t forget|do not forget|never forget)(?: that)?|(?:note|make a note|take a note|make a mental note) that)[,:]? (?P<fact>.+?)(?:,? (?:please|for me|for later|okay|ok))?$"))
    });
    // (His own likes need no "remember".)
    static SAID: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:my (?:\w+ )?favou?rite (?:[\w-]+ ){1,4}(?:is|are) .+|i'?m allergic to .+|i am allergic to .+|(?:my |our |the )?[\p{L}'-]+(?: [\p{L}'-]+)?(?:'s| is) allergic to .+)$"));
    static CLAUSE: LazyLock<Regex> = LazyLock::new(|| {
        re(r"(?i)^(?:(?:i|(?:my|our|the|a|an|his|her|their|all|every|\p{L}[\w'-]*)(?: [\w'.-]+){0,7}?) (?:is|are|was|were|am|has|have|had|can|can't|cannot|will|won't|must|should|never|always|usually|doesn't|don't|didn't|lives?|works?|likes?|loves?|hates?|prefers?|needs?|wants?|owes?|plays?|drinks?|eats?|speaks?|starts?|begins?|ends?|opens?|closes?|costs?|goes|go|takes?|gets?|got|lent|gave|left|put|bought|sold|keeps?|kept|belongs?|studies|study|drives?|uses?|wears?|weighs?|comes?|leaves?|owns?|knows?|parked|moved|married|met|told|collects?|sleeps?|wakes?|sits?|hangs?|lies|stays?|supports?)|i'(?:m|ve|ll|d)|[\p{L} ]+'s (?:called|named|allergic|at|in|on|under)) .+$")
    });
    let text = plain(text);
    // ("My favourite song is on, turn it up" tells him nothing to keep.)
    static PASSING: LazyLock<Regex> = LazyLock::new(|| re(r"(?i),|(?: is| are)(?: (?:just|now|still|currently|back|not|finally))* (?:on|off|over|out|up|down|here|there|gone|back|coming|starting|playing|ringing|showing|streaming|sold out|broken|empty)\b"));
    let fact = TOLD.captures(&text).map(|c| c["fact"].to_string()).or_else(|| (SAID.is_match(&text) && !PASSING.is_match(&text)).then(|| text.clone()))?;
    let first = fact.split(' ').next()?.to_lowercase();
    if matches!(first.as_str(), "to" | "when" | "how" | "what" | "where" | "who" | "why" | "if" | "me" | "this" | "that" | "it" | "it's" | "these" | "those" | "there" | "there's" | "not" | "he" | "she" | "they" | "tomorrow" | "today" | "tonight")
        || !CLAUSE.is_match(&fact)
        || crate::memory::is_identity_change(&fact)
    {
        return None;
    }
    // (A place he put something, a birthday, a thing he lent: each has a list of its own.)
    if let Some(kept @ Intent::Tool { name: "put_away" | "birthdays" | "item_loans", .. }) = crate::intents::parse(&fact) {
        return Some(kept);
    }
    // ("My sister's called Anna".)
    static HE_IS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^([\p{L} ]+)'s (called|named|allergic|at|in|on|under)\b"));
    // ("Tomorrow" is another day tomorrow: that is a reminder or an appointment.)
    static PASSES: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:today|tonight|tomorrow|yesterday|later|soon|(?:next|this|last) (?:week|month|year|weekend|time|morning|afternoon|evening|\w+day)|in (?:\w+ ){1,2}(?:minutes?|hours?|days?|weeks?|months?))\b"));
    if PASSES.is_match(&fact) {
        return None;
    }
    let kept = of_sir(&HE_IS.replace(&fact, "$1 is $2"))?;
    let key = key_of(&kept);
    let sound = !is_identity_key(&key) && telling(&kept).len() >= 2;
    sound.then(|| Intent::Tool { name: "remember_fact", args: json!({ "key": key, "value": kept, "category": "personal", "importance": 7 }) })
}

/// What he says once a fact is kept: "Noted, Sir: your bike lock code is 4711."
pub fn noted(args: &serde_json::Value, result: &str) -> Option<String> {
    let mut fact = to_him(args["value"].as_str().filter(|_| !is_identity_key(args["key"].as_str().unwrap_or("")))?)?;
    if ["Your ", "You ", "The ", "A ", "An "].iter().any(|first| fact.starts_with(first)) {
        fact.replace_range(..1, &fact[..1].to_lowercase());
    }
    let how = if result.starts_with("Updated") { "Corrected, Sir" } else if result.starts_with("Kept") { "I know, Sir" } else { "Noted, Sir" };
    Some(format!("{how}: {fact}."))
}

/// All he was told: the facts, and where Sir put things.
fn all(memory: &MemoryManager) -> Vec<MemoryEntry> {
    let mut all = memory.list(1000).unwrap_or_default();
    all.extend(crate::kit_notes::kept_places().into_iter().filter_map(|(thing, said)| {
        let value = said.strip_prefix("your ").map(|rest| format!("Sir's {rest}."))?;
        Some(MemoryEntry { id: 0, key: MemoryManager::normalize_key(&thing), value, category: "place".into(), importance: 5, created_at: String::new(), updated_at: String::new() })
    }));
    all
}

/// The facts of `all` that hold every word `asked` names.
fn holding<'a>(asked: &[String], all: &'a [MemoryEntry]) -> Vec<&'a MemoryEntry> {
    all.iter()
        .filter(|m| !is_identity_key(&m.key) && !matches!(m.category.as_str(), "workshop_recipe" | "system" | "persona"))
        .filter(|m| {
            let there: Vec<String> = telling(&format!("{} {}", m.key.replace('_', " "), m.value)).iter().map(|w| stem(w)).collect();
            asked.iter().all(|word| there.contains(&stem(word)))
        })
        .collect()
}

fn said_of(facts: &[&MemoryEntry]) -> Option<String> {
    let lines: Vec<String> = facts.iter().filter_map(|m| to_him(&m.value)).collect();
    (!lines.is_empty() && lines.len() == facts.len()).then(|| format!("{}, Sir.", lines.join(". ")))
}

/// What he was told answers this question: that, said to him.
fn asked(text: &str, all: &[MemoryEntry]) -> Option<String> {
    static ASKED: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(r"(?i)^{LEAD}(?:do you (?:know|remember)[, ]+|tell me[, ]+|remind me[, ]+|what was it again[, ]+)?(?P<how>what(?:'s| is| are| was| were)?|which|wheres?(?:'s)?|when(?:'s)?|who(?:'s)?|how old|how many|how much|how tall|how long|how|is|are|does|do|did|has|have|can|was)\b(?P<rest>.*)$"))
    });

    static PLACE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:in|on|under|behind|at|beside|inside|above|near|next to|over|between|outside|upstairs|downstairs|with|from)\b"));
    static TIME: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\d|\b(?:mon|tues|wednes|thurs|fri|satur|sun)days?\b|\b(?:january|february|march|april|may|june|july|august|september|october|november|december|every|noon|midnight|morning|evening|afternoon|christmas|easter|summer|winter|spring|autumn|half past|quarter (?:past|to)|o'clock|at (?:one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve))\b"));
    static MANY: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\d|\b(?:one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen|twenty|thirty|forty|fifty|hundred|thousand|half)\b"));
    let text = plain(text);
    let c = ASKED.captures(&text)?;
    let (how, rest) = match (c["how"].to_lowercase(), c["rest"].trim()) {
        (how, rest) if how == "what" && rest.to_lowercase().starts_with("time ") => ("when".to_string(), rest[5..].to_string()),
        (how, rest) => (how, rest.to_string()),
    };
    let words = telling(&format!("{} {rest}", if how == "how old" { "" } else { &how }));
    // ("Old", "tall", "much" are asked for, and seldom stand in the fact.)
    // ("Where did I put it" is asked of what he keeps there as well.)
    let laid = |w: &str| how.starts_with("where") && matches!(w, "put" | "leave" | "left" | "hide" | "hid" | "keep" | "kept" | "lay" | "place" | "store" | "find" | "live" | "lie");
    let words: Vec<String> = words.into_iter().filter(|w| !matches!(w.as_str(), "old" | "tall" | "many" | "much" | "today") && !laid(w)).collect();
    let said = format!(" {} ", rest.to_lowercase());
    // ("Do I work today?", "is my sister here?", "has she called?" ask of now, no fact does.)
    static NOW: LazyLock<Regex> = LazyLock::new(|| re(r" (?:today|tonight|here|there|now|yet|already|still|home|back|around|awake|ready|online|called|call|coming|busy) "));
    if matches!(how.as_str(), "is" | "are" | "was" | "were" | "am" | "do" | "does" | "did" | "has" | "have" | "had" | "can" | "will") && NOW.is_match(&said) {
        return None;
    }
    // ("Can you play the violin?" asks J.A.I.)
    if said.contains(" you ") || said.contains(" your ") {
        return None;
    }
    let his = said.contains(" my ");
    let right = |m: &&MemoryEntry| {
        let value = plain(&m.value);
        let what = value.split_once(' ').map_or("", |(_, rest)| rest);
        // (Asked is what the fact says something of: "when is January?" is not the exam's day.)
        let of: Vec<String> = subject(&value).iter().map(|w| stem(w)).collect();
        (!his || value.contains("Sir"))
            && (how.starts_with("who") || of.is_empty() || words.iter().any(|w| of.contains(&stem(w))))
            && match how.as_str() {
                h if h.starts_with("where") => PLACE.is_match(what),
                h if h.starts_with("when") => TIME.is_match(what),
                "how old" => what.contains(" is ") && MANY.is_match(what) || what.starts_with("is ") && MANY.is_match(what) || what.contains("born"),
                "how many" | "how much" | "how tall" | "how long" => MANY.is_match(what),
                _ => true,
            }
    };
    // ("How old am I?" names nothing but him.)
    let mine = words.is_empty() && how == "how old" && said.contains(" i ");
    let mut found: Vec<&MemoryEntry> = holding(&words, all).into_iter().filter(right).filter(|m| !mine || m.key == "age").collect();
    // (In the order he told them.)
    found.sort_by_key(|m| m.id);
    // (One word alone, "who is Max?", is answered by what says who he is.)
    let found: Vec<&MemoryEntry> = if how.starts_with("who") && words.len() == 1 && !his {
        static SOMEBODY: LazyLock<Regex> = LazyLock::new(|| re(r"(?i) is (?:Sir's|a|an|the|\p{L}+'s) "));
        let last = |m: &MemoryEntry| telling(&m.value).last() == Some(&words[0]) && m.value.contains(" is ");
        found.into_iter().filter(|m| subject(&m.value) == words && SOMEBODY.is_match(&m.value) || last(m)).collect()
    } else if words.len() == 1 && !how.starts_with("where") && !how.starts_with("when") && how != "how old" && !(said.contains(" i ") && found.iter().all(|m| m.value.starts_with("Sir "))) {
        found.into_iter().filter(|m| telling(&m.key.replace('_', " ")).len() == 1).collect()
    } else {
        found
    };
    // Several that hold as much more than was asked are said together; the one that holds less more is meant.
    let more = |m: &MemoryEntry| telling(&m.value).len().saturating_sub(words.len());
    let least = found.iter().map(|m| more(m)).min()?;
    let found: Vec<&MemoryEntry> = found.into_iter().filter(|m| more(m) <= least + 1).collect();
    ((mine || !words.is_empty()) && found.len() <= 3).then(|| said_of(&found)).flatten()
}

/// Who Sir is, asked by himself, and what only he could have told and has not: said so, where the model
/// would make it up. ("What is Max allergic to?" got "latex, which is why he wears the suit".)
pub fn unknown(text: &str, memory: &MemoryManager, account: impl FnOnce() -> Option<String>) -> Option<String> {
    // ("Where is my light bulb battery?", of a thing he never told the place of: no guess of the model's.)
    fn nowhere_told(text: &str, memory: &MemoryManager) -> Option<String> {
        static WHERE: LazyLock<Regex> = LazyLock::new(|| {
            const HIS: &str = "(?:my|our|the (?:spare|extra|other)|meine?n?|unsere?n?)";
            re(&format!(
                concat!(
                    r"(?i)^{L}(?:(?:do you (?:know|remember)|tell me|any idea|weißt du|sag mir)[, ]+)?(?:",
                    r"(?:where(?:'s| is| are|'re)|where did (?:i|we) (?:put|leave)|wo (?:ist|sind|liegt|liegen|habe? ich)) {H} (?P<a>.+?)(?: (?:again|now|right now|hingelegt|gelassen|schon wieder|gerade))?",
                    r"|(?:where|wo) {H} (?P<b>.+?) (?:is|are|ist|sind|liegt|liegen))$",
                ),
                L = LEAD,
                H = HIS
            ))
        });
        // (People, days, the PC and what is on its way: another's to say.)
        static NO_THING: LazyLock<Regex> = LazyLock::new(|| {
            re(r"(?i)\b(?:downloads?|files?|folders?|documents?|pictures?|photos?|videos?|screenshots?|settings?|windows?|tabs?|cursor|pointer|taskbar|apps?|games?|playlists?|songs?|package|parcel|orders?|delivery|flight|train|bus|lesson|class|exam|test|appointment|meeting|event|next|last|mom|mum|mother|dad|father|parents?|brother|sister|friends?|girlfriend|boyfriend|wife|husband|teacher|home|house|school|location|position|mama|papa|mutter|vater|eltern|bruder|schwester|freund\w*|lehrer\w*|paket|zuhause|haus|schule|termin|flug|stunde|dateien|bilder|when|if|while|because)\b")
        });
        let c = WHERE.captures(text)?;
        let thing = c.name("a").or(c.name("b"))?.as_str().trim();
        if NO_THING.is_match(thing) || thing.split_whitespace().count() > 5 || !holding(&telling(thing), &all(memory)).is_empty() {
            return None;
        }
        let many = thing.ends_with('s') && !thing.ends_with("ss") || text.contains(" are ") || text.contains(" sind ");
        Some(format!("You haven't told me where your {thing} {}, Sir.", if many { "are" } else { "is" }))
    }
    static NAME: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(r"(?i)^{LEAD}(?:(?:do you (?:know|remember)|tell me|say)[, ]+)?(?:what(?:'s| is) my (?:first )?name|my name|who i am|wie hei(?:ß|ss)e ich|wie ist mein name)$"))
    });
    static HIS: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(
            concat!(
                r"(?i)^{}(?:(?:do you (?:know|remember)|tell me|remind me)[, ]+)?(?:what (?:was|is) it again[, ]+)?(?:",
                r"(?:what(?:'s| is| are| was| were)?|which(?: one)? (?:is|are|was)) (?P<a>my (?:[\w'-]+ ){{0,4}}?(?:(?:code|number|password|passcode|pin|combination|iban|plate|size|blood type|username|allowance|age|height|weight|name|birthday|address)s?|favou?rite [\w' -]+?)(?: (?:for|of|to|at) .+?)?)",
                r"|how (?:old|tall) (?:is|are|am) (?:i|my .+?)|where (?:does|do) my .+? (?:live|work|go to school)|who(?:'s| is) my .+?",
                r"|what(?:'s| is| are|'re)? (?:my )?[\w'-]+ allergic to|what am i allergic to",
                r")(?: again| called)?$"
            ),
            LEAD
        ))
    });
    // (What this PC, a contact list or his timetable knows is another's to say.)
    static ELSEWHERE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:ip|mac|wi-?fi|network|router|pc|computer|laptop|windows|linux|screen|monitor|discord|steam|minecraft|serial|version|teacher|lesson|class(?:es)?|next|last|current|playlist|song|e-?mail)\b"));
    // (A number half like it, another lock's, is no answer to it.)
    static EXACT: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:code|number|password|passcode|pin|combination|iban|plate|size|age|height|weight|birthday|old|tall|allergic)s?\b"));
    let text = plain(text);
    if let Some(line) = nowhere_told(&text, memory) {
        return Some(line);
    }
    if NAME.is_match(&text) {
        let told = memory.list(1000).unwrap_or_default().into_iter().find(|m| matches!(m.key.as_str(), "user_name" | "name" | "sir_name" | "sirs_name")).map(|m| m.value);
        // (A sentence about his name is the model's to read.)
        let name = told.filter(|name| name.split_whitespace().count() <= 3).or_else(account)?;
        return Some(format!("You're {name}, Sir."));
    }
    let c = HIS.captures(&text).filter(|_| !ELSEWHERE.is_match(&text))?;
    if !EXACT.is_match(&text) {
        let words: Vec<String> = telling(&text).into_iter().filter(|w| !matches!(w.as_str(), "favourite" | "favorite" | "name" | "address")).collect();
        if !words.is_empty() && !holding(&words, &all(memory)).is_empty() {
            return None;
        }
    }
    let what = c.name("a").map_or("that".into(), |what| format!(" {}", what.as_str()).replace(" my ", " your ").trim().to_string());
    Some(format!("You haven't told me {what}, Sir."))
}

/// "Forget the bike lock code": that fact, where it is the only one.
fn forgotten(text: &str, all: &[MemoryEntry]) -> Option<Intent> {
    static FORGET: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"(?i)^{LEAD}(?:forget|delete from your memory|erase from your memory|you can forget)(?: about| that| what i (?:told you|said) about)? (?P<what>.+?)(?: again| please)?$")));
    let text = plain(text);
    let words = telling(&FORGET.captures(&text)?["what"]);
    let found = holding(&words, all);
    match found.as_slice() {
        // (A place he put something is no fact of the memory's: `kit_notes`.)
        [one] if !words.is_empty() && one.category == "place" => Some(Intent::Tool { name: "put_away", args: json!({ "action": "forget", "thing": one.key.replace('_', " ") }) }),
        [one] if !words.is_empty() => Some(Intent::Tool { name: "delete_memory", args: json!({ "id_or_key": one.key }) }),
        _ => None,
    }
}

/// What other rules of his would take with less than he knows: "what do you know about Max?" (they
/// look through old talk), and "where did I put the garage key?" where only a fact tells it.
pub fn first(text: &str, memory: &MemoryManager) -> Option<Intent> {
    static ABOUT: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"(?i)^{LEAD}(?:what (?:do|did) (?:you know|i tell you|you remember|you have)|tell me (?:everything|all|what)(?: that)? you (?:know|remember)|what have i told you)(?: about| of| on) (?P<who>.+)$")));
    let text = plain(text);
    if let Some(c) = ABOUT.captures(&text) {
        let all = all(memory);
        let who = telling(&c["who"]);
        let of_him = matches!(c["who"].to_lowercase().as_str(), "me" | "myself");
        let found: Vec<&MemoryEntry> = holding(&who, &all).into_iter().filter(|m| !of_him || m.value.contains("Sir")).filter(|m| to_him(&m.value).is_some()).collect();
        let line = said_of(&found[..found.len().min(4)]).filter(|_| of_him || !who.is_empty())?;
        let more = found.len().saturating_sub(4);
        return Some(Intent::Answer(if more == 0 { line } else { format!("{line} And {more} more thing{}.", if more == 1 { "" } else { "s" }) }));
    }
    crate::kit_notes::nowhere_kept(&text.to_lowercase()).then(|| asked(&text, &all(memory))).flatten().map(Intent::Answer)
}

/// What a sentence of Sir's does with his memory: keep something, answer from it, or forget.
pub fn read(text: &str, memory: &MemoryManager) -> Option<Intent> {
    if let Some(kept) = told(text) {
        return Some(kept);
    }
    static MAY_BE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:\S+[, ]+){0,4}(?:what|which|where|when|who|how|is|are|does|do|did|has|have|can|was|tell|remind|forget|delete|erase)\b"));
    if !MAY_BE.is_match(text.trim()) {
        return None;
    }
    let all = all(memory);
    forgotten(text, &all).or_else(|| asked(text, &all).map(Intent::Answer))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A talk about his things: what is kept, corrected, answered and forgotten, and what is not his.
    #[test]
    fn where_a_thing_is_that_he_never_told_is_said_plainly() {
        let dir = tempfile::tempdir().unwrap();
        let memory = MemoryManager::open(dir.path().join("memory.db")).unwrap();
        let said = |text: &str| unknown(text, &memory, || None);
        assert_eq!(said("Where is my light bulb battery?").as_deref(), Some("You haven't told me where your light bulb battery is, Sir."));
        assert_eq!(said("Where are the spare batteries?").as_deref(), Some("You haven't told me where your batteries are, Sir."));
        assert_eq!(said("Do you know where my passport is?").as_deref(), Some("You haven't told me where your passport is, Sir."));
        assert!(said("Wo ist mein Ladekabel?").is_some_and(|line| line.contains("Ladekabel")));
        for not in ["Where are my downloads?", "Where is my mom?", "Where is the bathroom?", "Where is my next lesson?", "Where is my package?", "Where is Berlin?"] {
            assert_eq!(said(not), None, "{not}");
        }
    }

    #[test]
    fn what_he_was_told_is_answered_in_his_words() {
        let _store = crate::kit::test_lock();
        let path = std::env::temp_dir().join(format!("jai_facts_{}.db", uuid::Uuid::new_v4()));
        let memory = MemoryManager::open(&path).unwrap();
        let talk = [
            ("Remember that my bike lock code is 4711", "bike_lock_code"),
            ("What's the code of my bike lock?", "Your bike lock code is 4711, Sir."),
            ("What was the code for my bicycle lock again?", "Your bike lock code is 4711, Sir."),
            ("Remember that my bike lock code is 4712", "bike_lock_code"),
            ("What's my bike lock code?", "Your bike lock code is 4712, Sir."),
            ("Please remember that the garage key is under the blue flower pot.", "garage_key_place"),
            ("Where is the garage key?", "The garage key is under the blue flower pot, Sir."),
            ("Do you know where the garage key is?", "The garage key is under the blue flower pot, Sir."),
            ("Where did I put the garage key?", "The garage key is under the blue flower pot, Sir."),
            ("Jay, remember that Max is allergic to nuts", "max_allergic_nuts"),
            ("What is Max allergic to?", "Max is allergic to nuts, Sir."),
            ("Is Max allergic to nuts?", "Max is allergic to nuts, Sir."),
            ("Is Max allergic to peanuts?", ""),
            ("Who is Max?", ""),
            ("Remember that Max is my best friend", "max_best_friend"),
            ("Who is Max?", "Max is your best friend, Sir."),
            ("What do you know about Max?", "Max is your best friend. Max is allergic to nuts, Sir."),
            ("remember that my sister is called Anna", "sister_name"),
            ("What's my sister's name?", "Your sister is called Anna, Sir."),
            ("Who is Anna?", "Your sister is called Anna, Sir."),
            ("Keep in mind that I don't like olives", "like_olives"),
            ("Do I like olives?", "You don't like olives, Sir."),
            ("Don't forget that Tom owes me ten euros", "tom_owes_ten_euros"),
            ("Who owes me ten euros?", "Tom owes you ten euros, Sir."),
            ("My favourite colour is yellow", "favourite_colour"),
            ("What's my favorite color?", "Your favourite colour is yellow, Sir."),
            ("I'm allergic to penicillin", "allergic_penicillin"),
            ("What am I allergic to?", "You are allergic to penicillin, Sir."),
            ("Remember that I'm 17 years old", "age"),
            ("How old am I?", "You are 17 years old, Sir."),
            ("Remember that my class starts at 8 o'clock", "class_starts"),
            ("Remember that my class starts at 9 o'clock", "class_starts"),
            ("When does my class start?", "Your class starts at 9 o'clock, Sir."),
            ("Remember that the wifi password at school is Kreide7", "wifi_password_school"),
            ("What's the wifi password at school?", "The wifi password at school is Kreide7, Sir."),
            ("Remember that I usually wake up at half past six", "wakes_up"),
            ("What time do I wake up?", "You usually wake up at half past six, Sir."),
            ("Forget the bike lock code", "-bike_lock_code"),
            ("What's my bike lock code?", ""),
        ];
        for (said, told) in talk {
            match first(said, &memory).or_else(|| read(said, &memory)) {
                Some(Intent::Answer(line)) => assert_eq!(line, told, "{said}"),
                Some(Intent::Tool { name: "remember_fact", args }) => {
                    assert_eq!(args["key"], told, "{said}");
                    memory.remember_fact(told, args["value"].as_str().unwrap(), None, None).unwrap();
                }
                Some(Intent::Tool { name: "delete_memory", args }) => {
                    assert_eq!(format!("-{}", args["id_or_key"].as_str().unwrap()), told, "{said}");
                    memory.delete(args["id_or_key"].as_str().unwrap()).unwrap();
                }
                other => assert!(other.is_none() && told.is_empty(), "{said}: {other:?}"),
            }
        }
        // What is an errand, what passes, what is about J.A.I., and what the world knows.
        for said in [
            "Remember to buy milk", "Don't forget to call Max", "Remember this", "Remember the milk", "Do you remember me?", "Remember when we went to Rome?", "Remember that you are the best", "Remember that I have an exam tomorrow",
            "Remember that my name is Max", "Call me Max", "Can you play the violin?", "What is a code?", "What is a garage?", "Where is Rome?", "When is January?", "Who is Max Frisch?", "How old is the universe?", "What time is it?", "How are you?",
            "What's the capital of France?", "Forget it", "Forget everything", "Never mind",
        ] {
            let read = first(said, &memory).or_else(|| read(said, &memory));
            assert!(read.is_none(), "{said}: {read:?}");
        }
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn what_he_was_never_told_is_not_made_up() {
        let _store = crate::kit::test_lock();
        let dir = tempfile::tempdir().unwrap();
        let memory = MemoryManager::open(dir.path().join("memory.db")).unwrap();
        memory.remember_fact("blue_best", "Sir likes the colour blue best.", Some("preference"), Some(5)).unwrap();
        let said = |text: &str| unknown(text, &memory, || Some("Mustermann".into()));
        for (asked, line) in [
            ("What's my locker code?", "You haven't told me your locker code, Sir."),
            ("what is my shoe size", "You haven't told me your shoe size, Sir."),
            ("Tell me, what's the...", ""),
            ("Do you know what is Max allergic to?", "You haven't told me that, Sir."),
            ("How old is my sister?", "You haven't told me that, Sir."),
            ("What's my sister's name?", "You haven't told me your sister's name, Sir."),
            ("Where does my grandmother live?", "You haven't told me that, Sir."),
            ("What's my favourite food?", "You haven't told me your favourite food, Sir."),
            ("What's my favourite colour?", ""),
            ("What's my name?", "You're Mustermann, Sir."),
            ("Do you know who I am", "You're Mustermann, Sir."),
            ("what's my wifi password", ""),
            ("Who is my maths teacher?", ""),
            ("What is my next lesson?", ""),
            ("what's the capital of Peru", ""),
            ("How old is Tom Hanks?", ""),
        ] {
            assert_eq!(said(asked).unwrap_or_default(), line, "{asked}");
        }
    }

    /// Several things told of somebody, and what only sounds like a fact or a question after one.
    #[test]
    fn what_is_told_of_somebody_stands_side_by_side() {
        let _store = crate::kit::test_lock();
        let key = |said: &str| match told(said) {
            Some(Intent::Tool { name: "remember_fact", args }) => args["key"].as_str().unwrap().to_string(),
            other => format!("{other:?}"),
        };
        for (said, kept) in [
            ("Remember that Max is in my class", "max_class"),
            ("Remember that Max lives in Hamburg", "max_lives"),
            ("Remember that my sister lives in Rome", "sister_lives"),
            ("Remember that Anna is on the football team", "anna_football_team"),
            ("Remember that the garage key is under the blue flower pot", "garage_key_place"),
            ("My favourite hobby is swimming", "favourite_hobby"),
            ("My favourite song is playing", "None"),
            ("My favourite song is on, turn it up", "None"),
            ("I'm allergic to nuts, can I eat this?", "None"),
        ] {
            assert_eq!(key(said), kept, "{said}");
        }
        let fact = |id: i64, key: &str, value: &str, category: &str| MemoryEntry { id, key: key.into(), value: value.into(), category: category.into(), importance: 5, created_at: String::new(), updated_at: String::new() };
        let all = [fact(1, "sister_name", "Sir's sister is called Anna.", "personal"), fact(2, "work_bakery", "Sir works at a bakery.", "personal"), fact(0, "key", "Sir's keys are in the drawer.", "place")];
        assert_eq!(asked("Do I work at a bakery?", &all).as_deref(), Some("You work at a bakery, Sir."));
        for now in ["Do I work today?", "Has my sister called?", "Is my sister here?", "Is my sister home yet?"] {
            assert_eq!(asked(now, &all), None, "{now}");
        }
        assert!(matches!(forgotten("Forget where my keys are", &all), Some(Intent::Tool { name: "put_away", args }) if args["thing"] == "key" && args["action"] == "forget"));
    }

    #[test]
    fn a_kept_fact_is_said_back_to_him() {
        let said = |value: &str, result: &str| noted(&json!({"key": "k", "value": value}), result);
        assert_eq!(said("Sir's bike lock code is 4711.", "Stored memory 'k' [personal]: x").as_deref(), Some("Noted, Sir: your bike lock code is 4711."));
        assert_eq!(said("Max is allergic to nuts.", "Updated memory 'k' (was: \"x\"): y").as_deref(), Some("Corrected, Sir: Max is allergic to nuts."));
        assert_eq!(said("Sir never drinks coffee.", "Kept memory 'k' [personal]: x").as_deref(), Some("I know, Sir: you never drink coffee."));
        assert_eq!(noted(&json!({"key": "user_title", "value": "Sir should be addressed as Earth."}), "Stored"), None);
    }
}
