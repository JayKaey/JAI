//! A sum told as a little story: "I have 50 euros and buy two games for 12.50 each, what's left?" His
//! language model only writes the sum down, with the story's own numbers and no others (a grammar
//! holds it to them); the calculator works it out. A sum that leaves a number of the story out, or
//! that comes to something else than the model thought, is not told: the conversation answers then.
//! (185 such stories, 2026-12-27: worked out three in four; the model by itself had 57 % right.)

use crate::pattern::{re, Regex};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::LazyLock;
use std::time::Duration;

/// How the sums are written, by example: every kind of story there is a plain way for, and what
/// is no sum at all.
pub(crate) const EXAMPLES: &str = "Write the sum that answers the question, with the numbers of the question and + - * / ( ), then its result and unit. If it needs knowledge that the question does not tell, write none.

Q: I had 20 euros and bought 2 drinks for 2.50 each. What's left?
20 - 2 * 2.50 = 15 euros
Q: 5 coins, I lose 2 and find 1. How many have I got?
5 - 2 + 1 = 4 coins
Q: How many calories are in 2 bananas and 100 grams of rice?
none
Q: If 3 tickets cost 45 euros, what do 5 cost?
45 / 3 * 5 = 75 euros
Q: How many boxes of 12 do I need for 30 eggs?
ceil(30 / 12) = 3 boxes
Q: There are 6 shelves with 15 books each. How many books?
6 * 15 = 90 books
Q: I train 3 hours a day. How much is that in 2 weeks?
3 * 7 * 2 = 42 hours
Q: How old was Mozart in 1780?
none
Q: My phone loses 5 percent an hour. How long does it last from 80 percent?
80 / 5 = 16 hours
Q: How many pieces of 50 centimetres are in 4 metres?
4 * 100 / 50 = 8 pieces
Q: The scooter needs 3 litres for 60 km. How much is that per 100 km?
3 / 60 * 100 = 5 litres
Q: How far do I get with 6 litres at 5 litres per 100 km?
6 / 5 * 100 = 120 km
Q: The jacket was 90 euros and is 10 percent cheaper now. What does it cost?
90 - 90 * 10 / 100 = 81 euros
Q: I got 30 of 40 points. How many percent is that?
30 / 40 * 100 = 75 percent
Q: Ein Buch hat 300 Seiten und ich habe 120 gelesen. Wie viele fehlen noch?
300 - 120 = 180 pages
Q: I got a 1, a 3 and a 2. What's the average?
(1 + 3 + 2) / 3 = 2
Q: It was 5 degrees and got 8 degrees colder. What is it now?
5 - 8 = -3 degrees
Q: How long do 3 people need to build 2 houses?
none";

/// What a story may leave unsaid: the days of a week, the minutes of an hour, a hundred per cent.
/// (And the one piece a price is for: where it may not write "19.99 / 1 * 3" a small model takes
/// another number for the one.)
const KNOWN: [&str; 11] = ["1", "2", "3", "4", "7", "12", "24", "52", "60", "100", "1000"];

/// A question for a number with the numbers to make it from.
pub struct Asked {
    question: String,
    numbers: Vec<String>,
    /// "I eat one": a one that counts (not that of "what does one cost?" or "the old one").
    one: bool,
    /// No times of day in it, which are no numbers to reckon with.
    plain: bool,
}

/// The figures that stand by themselves (not those of "9800X3D", "9:40", "RTX5070"), and where.
fn numbers(said: &str) -> Vec<(usize, &str)> {
    static FIGURE: LazyLock<Regex> = LazyLock::new(|| re(r"\d+(?:\.\d+)?"));
    let apart = |c: Option<char>| !c.is_some_and(|c| c.is_alphanumeric() || matches!(c, ':' | '/'));
    FIGURE.find_iter(said).filter(|m| apart(said[..m.start()].chars().next_back()) && apart(said[m.end()..].chars().next())).map(|m| (m.start(), m.as_str())).collect()
}

/// The words that ask for a number.
static ASKS: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"\b(?:how (?:many|much|long|far|old|often|big|tall|fast|high|heavy|wide|deep|cold|warm|hot)|wie ?(?:viele?|lange|weit|alt|oft|hoch|groß|gross|schnell|schwer|breit|tief|kalt|warm|heiß)|",
        // ("My PC has 31 GB and 16 cores, what's using it?" asks for no number.)
        r"what (?:percentage|percent|average)|what(?:'s| is| are| was| were| does| do| did| will| would)\b[^.?!]{0,60}\b(?:left|remains?|costs?|pay|paid|total|altogether|",
        r"average|profit|loss|change|sum|balance|price|percentage|percent|make|earn|save|owe|each|per|now|share|speed|area|volume|difference|bmi)|",
        r"what(?:'s| is) (?:that|this|it) (?:in|over|after|for|per) (?:\d+|an?) [a-z]+|",
        r"was (?:kostet|kosten|zahl\w*|bezahl\w*|bleibt|verdien\w*|macht das|muss ich (?:be)?zahlen))\b|\bwhat (?:do|did|will|would) .{1,40}\bget\??$"
    ))
});

/// Whether `text` asks for a number and holds the numbers to work it out with: two of them, or one
/// for a day and a question about a week.
pub fn asked(text: &str) -> Option<Asked> {
    static YEAR: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:in|since|from|until|till|to|between|year|of|seit|von|bis|zwischen|jahr) (?:1\d{3}|20\d{2})\b|\b\d{1,2}:\d{2}\b"));
    static PART: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:half|quarter|third|thirds|double|twice|dozen|halbe\w*|hälfte|viertel|drittel|doppelt\w*|zweimal|dreimal)\b"));
    static SPAN: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:(seconds?|sekunden?)|(minutes?|minuten?)|(hours?|stunden?)|(days?|tage?n?)|(weeks?|wochen?)|(months?|monate?n?)|(years?|jahre?n?))\b"));
    // ("I spent 12 on lunch and 30 on petrol, how much have I spent this month?": his books know.)
    static KEPT: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:today|yesterday|so far|my budget|mein(?:em|es)? budget|(?:this|last) (?:week|month|year)|heute|gestern|bisher|(?:diese|letzte)[nmrs]? (?:woche|monat|jahr)|timers?|alarms?|reminders?|wecker|erinnerung(?:en)?)\b"));
    // (A figure below zero, and money that must first be changed, are not in the numbers he names.)
    static OTHER: LazyLock<Regex> = LazyLock::new(|| re(r"(?:\bminus |(?:^|\s)-)\d|\b(?:below|under) (?:zero|freezing)\b|\bunter null\b|\b(?:bitcoins?|btc|ethereum|ether|eth|crypto|dogecoin)\b"));
    static MONEY: LazyLock<Regex> = LazyLock::new(|| re(r"(\beuros?\b|€)|(\bdollars?\b|\bbucks\b|\$)|(\bfranc?s?\b|\bfranken\b)|(\byen\b)|(\bzloty\b)|(\bkrone[nr]?\b|\bcrowns?\b)|(\blira\b)|(£|\bsterling\b|\bpounds?(?:[,.;?]| (?:and|in|left|for|note)\b))"));
    static ONE: LazyLock<Regex> = LazyLock::new(|| {
        re(r"\b(?:eat|ate|lose|lost|find|found|buy|bought|sell|sold|give|gave|get|got|take|took|break|broke|use|used|drink|drank|add|esse|verliere|finde|kaufe|verkaufe|gebe|nehme) 1(?: more)?(?:[,;.]| and\b| of\b)")
    });
    // "4 hours and 30 minutes" is one length of time, "19 euros and 99 cents" one price.
    static JOINED: LazyLock<[Regex; 3]> = LazyLock::new(|| {
        [
            re(r"\b(\d+) (?:hours?|stunden?)(?:,| and| und)? (\d+) (?:minutes?|minuten?)\b( of\b)?"),
            re(r"\b(\d+) (?:minutes?|minuten?)(?:,| and| und)? (\d+) (?:seconds?|sekunden?)\b( of\b)?"),
            re(r"\b(\d+) euros?(?: and| und)? (\d{1,2}) cents?\b( of\b)?"),
        ]
    });
    // (With 12 euros an hour, 7 hours and 30 minutes are 7.5 hours.)
    static HOURLY: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:an|per|each|every|pro|die|je|in der) (?:hour|stunde)\b|\bhourly\b|\bstundenlohn\b"));
    let hourly = HOURLY.is_match(&text.to_lowercase());
    let said = JOINED.iter().zip(["minutes", "seconds", ""]).fold(crate::calc::figures(text), |said, (pattern, unit)| {
        pattern
            .replace_all(&said, |c: &regex::Captures| match (c[1].parse::<u64>(), c[2].parse::<u64>()) {
                (Ok(big), Ok(small)) if c.get(3).is_none() => match unit {
                    "" => format!("{big}.{small:02} euros"),
                    "minutes" if hourly && small % 3 == 0 => format!("{} hours", big as f64 + small as f64 / 60.),
                    "minutes" if hourly => c[0].to_string(),
                    _ => format!("{} {unit}", big * 60 + small),
                },
                _ => c[0].to_string(),
            })
            .into_owned()
    });
    static TOGETHER: LazyLock<Regex> = LazyLock::new(|| re(r"\bzu (zweit|dritt|viert|fünft|sechst|siebt|acht)\b"));
    let said = TOGETHER.replace(&said, |c: &regex::Captures| format!("zu {}", 2 + ["zweit", "dritt", "viert", "fünft", "sechst", "siebt", "acht"].iter().position(|n| *n == &c[1]).unwrap_or(0))).into_owned();
    // ("I sleep from 23 to 7": times of day, not numbers of anything. Five eggs in the same pot
    // take no longer than one.)
    static CLOCK: LazyLock<Regex> = LazyLock::new(|| {
        re(r"\b(?:sle(?:ep|pt)|work|open|school|shift|stay|schlaf|schlief|arbeit|offen|geöffnet|schule|schicht)\w*\b.*\b(?:from|von) \d{1,2} (?:to|until|till|bis) \d{1,2}\b|\b(?:(?:half past|quarter (?:past|to)|viertel (?:vor|nach)) (?:\d{1,2}|noon|midnight|mitternacht)|o'?clock|halb \d|\d{1,2} uhr)\b|\bsame (?:pot|pan|oven|time)\b|\bgleichzeitig\b|\b(?:selben|gleichen) (?:topf|ofen|zeit)\b")
    });
    let one = ONE.is_match(&said);
    // ("What's open on the left one?")
    if said.split_whitespace().count() > 60 || !ASKS.is_match(&said.replace("the left", "there")) || YEAR.is_match(&said) || KEPT.is_match(&said) || OTHER.is_match(&said) {
        return None;
    }
    let kinds = |pattern: &Regex, of: usize| pattern.captures_iter(&said).filter_map(|c| (1..=of).find(|k| c.get(*k).is_some())).collect::<std::collections::HashSet<_>>().len();
    if kinds(&MONEY, 8) >= 2 {
        return None;
    }
    let plain = !CLOCK.is_match(&said);
    let numbers: Vec<String> = numbers(&said).into_iter().map(|(_, n)| n.to_string()).collect();

    let given = numbers.iter().filter(|n| *n != "1").count();
    (given >= 2 || (given == 1 && (kinds(&SPAN, 7) >= 2 || PART.is_match(&said)))).then(|| Asked { question: format!("{said}?"), numbers, one, plain })
}

/// Whether it is told as a story: what is given stands before the question ("I bought 3 shirts at
/// 12 euros, what did it cost?" adds no expense and opens nothing).
pub fn told(text: &str) -> bool {
    static BEGINS: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:i|i'm|we|my|our|an?|the|there|if|each|every|he|she|they|two|three|four|five|\d+|ich|wir|meine?r?|unsere?r?|eine?r?|der|die|das|es|wenn|jede[rs]?|in der|in my|in our)\b")
    });
    let Some(asked) = asked(text) else { return false };
    let asks = ASKS.find_iter(&asked.question).last().map_or(0, |m| m.start());
    BEGINS.is_match(&asked.question) && numbers(&asked.question).first().is_some_and(|(at, _)| *at < asks)
}

/// Whether the engine has read the examples: until then the conversation answers (reading them
/// takes seven seconds here, and no question waits for that).
static READ: AtomicBool = AtomicBool::new(false);

/// The engine reads the examples, once. (A larger one that fails at it takes nothing from his own.)
pub async fn learn(llm: &crate::runtime::LlmRuntime) -> bool {
    let read = llm.answer(&request("good day?"), Duration::from_secs(120)).await.is_ok();
    READ.fetch_or(read, Ordering::AcqRel);
    read
}

/// The engine was started afresh.
pub fn forget() {
    READ.store(false, Ordering::Release);
}

fn request(question: &str) -> Value {
    json!({
        "messages": [{ "role": "system", "content": EXAMPLES }, { "role": "user", "content": format!("Q: {question}") }],
        "max_tokens": 48,
        "temperature": 0,
        "stop": ["\n"],
        "stream": false,
        "cache_prompt": true,
        "id_slot": crate::runtime::SLOT_SIDE,
    })
}

/// What came of a story.
pub enum Sum {
    /// Worked out, as he says it.
    Told(String),
    /// It holds a sum, but none to be trusted: what the conversation makes of it is right less
    /// than every second time (measured), and he says that he is not certain.
    Doubted,
    /// The model finds nothing to reckon.
    Nothing,
}

impl Asked {
    /// The sum of a story, worked out.
    pub async fn work_out(&self, llm: &crate::runtime::LlmRuntime) -> Sum {
        if !self.plain {
            return if told(&self.question) { Sum::Doubted } else { Sum::Nothing };
        }
        // (Right after a start the examples are still being read, which takes the processor seven
        // seconds; should nobody read them, this request does. The conversation would be there
        // sooner, and wrong.)
        let started = std::time::Instant::now();
        // (Inside the phone that waits for him, and not he for it: this request reads what is missing.)
        while !crate::platform::inside() && !READ.load(Ordering::Acquire) && started.elapsed() < Duration::from_secs(12) {
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        let mut body = request(&self.question);
        body["grammar"] = json!(self.grammar());
        let patience = Duration::from_secs(if READ.load(Ordering::Acquire) { 8 } else { 20 });
        let Ok(mut reply) = llm.answer(&body, patience).await else { return Sum::Doubted };
        let mut line = self.read(&reply);
        if let Some(again) = self.again(body, &reply).filter(|_| line.is_none()) {
            tracing::debug!("[SUM] '{reply}': he looks again");
            reply = llm.answer(&again, Duration::from_secs(8)).await.unwrap_or(reply);
            line = self.read_again(&reply);
        }
        tracing::info!("[SUM] '{reply}' in {} ms: {}", started.elapsed().as_millis(), if line.is_some() { "worked out" } else { "not told" });
        match line {
            Some(line) => Sum::Told(line),
            None if reply.trim() == "none" => Sum::Nothing,
            None => Sum::Doubted,
        }
    }

    /// The same question once more, with what is missing in the sum it wrote: a small model puts
    /// every fourth of its slips right that way.
    fn again(&self, mut body: Value, reply: &str) -> Option<Value> {
        let sum = reply.split_once('=')?.0;
        let used: Vec<&str> = sum.split(|c: char| !c.is_ascii_digit() && c != '.').collect();
        let missing: Vec<&str> = self.numbers.iter().map(String::as_str).filter(|n| (*n != "1" || self.one) && !used.contains(n)).collect();
        let what = if missing.is_empty() { "Wrong.".into() } else { format!("Wrong: the {} is missing.", missing.join(" and the ")) };
        let messages = body["messages"].as_array_mut()?;
        messages.push(json!({ "role": "assistant", "content": reply }));
        messages.push(json!({ "role": "user", "content": format!("{what} Read it again.") }));
        Some(body)
    }

    /// What is told of the second look. (Told that a number is missing, it likes to multiply by it: a
    /// product it did not see at once is a guess; four of four were wrong.)
    fn read_again(&self, reply: &str) -> Option<String> {
        let sum = reply.split_once('=')?.0.trim().trim_end_matches(" / 1");
        sum.contains(['+', '-', '/']).then(|| self.read(reply)).flatten()
    }

    /// "none", or a sum of the story's own numbers and the well-known ones, its result behind it.
    fn grammar(&self) -> String {
        let mut numbers: Vec<&str> = self.numbers.iter().map(String::as_str).chain(KNOWN).collect();
        numbers.sort_unstable();
        numbers.dedup();
        let numbers: Vec<String> = numbers.iter().map(|n| format!("\"{n}\"")).collect();
        format!(
            "root ::= \"none\" | (sum | \"ceil(\" sum \")\") \" = \" \"-\"? [0-9]+ (\".\" [0-9]+)? (\" \" [a-zA-ZäöüÄÖÜß ]+)?\nsum ::= part (sign part)+\npart ::= number | \"(\" number (sign number)+ \")\"\nsign ::= \" + \" | \" - \" | \" * \" | \" / \"\nnumber ::= {}\n",
            numbers.join(" | ")
        )
    }

    /// Whether the question itself speaks of what `unit` measures: a number of it has it, or it
    /// asks for it.
    fn speaks_of(&self, unit: &str) -> bool {
        static WORD: LazyLock<Regex> = LazyLock::new(|| re(r"\d ?([a-zäöüß²°]{1,2})\b|/ ?(h|min|s)\b|([a-zäöüß]{3,})"));
        static AGE: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:old|older|young|younger|age|alt|älter|jünger)\b"));
        // (A room of 4 by 5 metres has square metres.)
        let unit = unit.strip_prefix("square ").or(unit.strip_prefix("cubic ")).unwrap_or(unit);
        let same = |word: &str| crate::calc::convert(1., word, unit).is_ok();
        match unit {
            _ if unit.len() > 3 && self.question.contains(unit) => true,
            "percent" | "prozent" => ["percent", "prozent", "%"].iter().any(|word| self.question.contains(word)),
            _ if crate::calc::is_unit(unit) => (AGE.is_match(&self.question) && same("years")) || WORD.captures_iter(&self.question).filter_map(|c| c.get(1).or(c.get(2)).or(c.get(3))).any(|word| same(word.as_str())),
            _ => true,
        }
    }

    /// What a number of the story counts: the word behind it.
    fn noun(&self, n: &str) -> &str {
        static NOUN: LazyLock<Regex> = LazyLock::new(|| re(r"(\d+(?:\.\d+)?) ?(?:square |cubic |more |whole )?([a-zäöüß]+)"));
        NOUN.captures_iter(&self.question).find(|c| &c[1] == n).map_or("", |c| c.get(2).map_or("", |m| m.as_str()))
    }

    /// "210 * 6 = 1260 minutes" of seconds: a sum of the story's own numbers has their unit.
    fn own_unit(&self, sum: &str, unit: &str) -> Option<&str> {
        let steps: Vec<&str> = sum.split([' ', '(', ')']).filter(|step| step.starts_with(|c: char| c.is_ascii_digit()) && *step != "1").collect();
        let mut units = steps.iter().map(|n| self.noun(n)).filter(|noun| crate::calc::is_unit(noun) && crate::calc::convert(1., noun, unit).is_ok());
        let own = units.next()?;
        (steps.iter().all(|n| self.numbers.iter().any(|m| m == n)) && units.all(|other| alike(other, own))).then_some(own)
    }

    /// Whether `n` counts those who share: "4 friends", "we are 6", "a team of 3", "zu 4".
    fn share(&self, n: &str) -> bool {
        static WE: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:we are|we're|zu|wir sind|sind wir|(?:team|group|crew|family|gruppe|mannschaft|familie) (?:of|von|aus|mit)) (\d+)\b"));
        BEINGS.is_match(self.noun(n)) || WE.captures_iter(&self.question).any(|c| &c[1] == n)
    }

    /// The numbers beside these two (and beside every one).
    fn numbers_but(&self, told: [&str; 2]) -> Vec<&str> {
        let mut others: Vec<&str> = self.numbers.iter().map(String::as_str).filter(|n| *n != "1").collect();
        for told in told {
            if let Some(at) = others.iter().position(|n| *n == told) {
                others.remove(at);
            }
        }
        others
    }

    /// "25 pages a day, how long for 400?", "15 km in 40 minutes, how far in 2 hours?": so much in
    /// so much time, and one number more, which is a time itself or what takes it. With the unit.
    fn by_the_rate(&self, sum: &str, at: usize, wanted: &str) -> Option<(String, String)> {
        static RATE: LazyLock<Regex> = LazyLock::new(|| {
            re(&format!(r"(\d+(?:\.\d+)?)((?: [a-zäöüß]+| ?%){{0,3}}?) (?:(?:an?|per|each|every|pro|am|im|die|in der|jeden?|jedes) ({TIME})|in (?:about |just |only )?(\d+(?:\.\d+)?) ({TIME}))\b"))
        });
        let mut rates = RATE.captures_iter(&self.question);
        let (rate, None) = (rates.next()?, rates.next()) else { return None };
        let (much, per) = rate.get(3).map_or_else(|| (&rate[4], rate.get(5).map_or("", |m| m.as_str())), |per| ("1", per.as_str()));
        let n = &rate[1];
        // ("I'm 14 and in 3 years …"; 3 people in 6 hours are no rate; "40 a month, what's that a year?")
        if rate[2].split(' ').any(|word| matches!(word, "and" | "but" | "or" | "und" | "aber" | "oder")) || BEINGS.is_match(self.noun(n)) || PERIODS.find_iter(&self.question).count() > usize::from(much == "1") || sum.contains(" + ") || sum.contains(" - ") {
            return None;
        }
        let others = self.numbers_but([n, much]);
        let ([other], per_secs, kind) = (&others[..], seconds(per)?, self.noun(n)) else { return None };
        let whole = |n: f64| ((n - n.round()).abs() < 1e-6 && n >= 1.).then(|| n.round());
        let times = |parts: &[String]| parts.iter().filter(|part| *part != "1").cloned().collect::<Vec<_>>().join(" * ");
        let question = &self.question[at..];
        let how_long = question.starts_with("how long") || question.starts_with("wie lange") || (seconds(wanted).is_some() && seconds(kind).is_none());
        match (how_long, seconds(self.noun(other))) {
            (true, None) => {
                // (A bag of 12 kilos and 300 grams a day.)
                let by = match (self.noun(other), kind) {
                    ("euro" | "euros", "cent" | "cents") => 100.,
                    (a, b) if a.is_empty() || alike(a, b) => 1.,
                    (a, b) => match crate::calc::convert(1., a, b) {
                        Ok((by, ..)) => whole(by)?,
                        Err(_) if [a, b].iter().any(|noun| crate::calc::is_unit(noun) || is_money(noun)) => return None,
                        Err(_) => 1.,
                    },
                };
                let unit = match per {
                    "month" | "monat" => "months",
                    "night" | "nights" => "nights",
                    _ => per,
                };
                Some((format!("{} / {n}", times(&[much.to_string(), other.to_string(), by.to_string()])), unit.to_string()))
            }
            (false, Some(secs)) => {
                let (by, over) = whole(secs / per_secs).map(|by| (by, 1.)).or(whole(per_secs / secs).map(|over| (1., over)))?;
                let rest: String = [over.to_string(), much.to_string()].iter().filter(|part| *part != "1").map(|part| format!(" / {part}")).collect();
                let unit = if crate::calc::is_unit(kind) || is_money(kind) || kind == "percent" { kind } else { "" };
                Some((format!("{}{rest}", times(&[n.to_string(), other.to_string(), by.to_string()])), unit.to_string()))
            }
            _ => None,
        }
    }

    /// "It was 300 euros and I got it for 240, how many percent did I save?"
    fn percent_between(&self, at: usize, main: &str) -> Option<String> {
        static LESS: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:sav(?:e|ed|ing)|cheaper|off|less|discount|reduced|gespart|spare|billiger|günstiger|weniger|reduziert|rabatt|fall|fell|dropp?(?:ed)?|lose|lost)\b"));
        static MORE: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:more|dearer|rise|rose|increase|go up|went up|gone up|grow|grew|teurer|mehr|gestiegen)\b"));
        static PERCENT: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:percent|percentage|prozent)\b"));
        // ("… and I got it for 240"; of 200 followers "30 of them left" is what is lost itself.)
        static STATE: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:for|now|pay|paid|costs?|is|are|only|für|jetzt|nur|noch|bezahlt?|zahle|kostet)(?: [a-zäöüß']+)? (\d+(?:\.\d+)?)"));
        let [a, b] = &self.numbers[..] else { return None };
        if !STATE.captures_iter(&self.question[..at]).any(|c| &c[1] == b) {
            return None;
        }
        let (low, high) = if a.parse::<f64>().ok()? < b.parse::<f64>().ok()? { (a, b) } else { (b, a) };
        let (less, more) = (LESS.is_match(main), MORE.is_match(main));
        // ("I saved 30 euros on a jacket of 120": there the 30 are what he saved.)
        let told = LESS.is_match(&self.question[..at]) || MORE.is_match(&self.question[..at]);
        (PERCENT.is_match(main) && !told && less != more).then(|| format!("({high} - {low}) / {} * 100", if less { high } else { low }))
    }

    /// "Of 30 questions I had 24 right. How many percent is that?"
    fn percent_of(&self, at: usize, main: &str) -> Option<String> {
        static ASKED: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:how many percent|what percentage|how much percent|wie ?viele? prozent) (?:is|are|was|were|ist|sind|war|waren) (?:that|it|this|das|es)\??$"));
        static WHOLE: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:of|von) (?:the |my |our |den |meinen |unseren )?(\d+(?:\.\d+)?)\b"));
        let [a, b] = &self.numbers[..] else { return None };
        let whole = &WHOLE.captures(&self.question[..at]).filter(|_| ASKED.is_match(main))?[1];
        let part = if a == whole { b } else { a };
        (part.parse::<f64>().ok()? <= whole.parse::<f64>().ok()?).then(|| format!("{part} / {whole} * 100"))
    }

    /// How many folders of 8 centimetres fit on a shelf of 180: the long one by the short one.
    /// ("How many kilos still fit?" asks for the rest.)
    fn fits(&self, main: &str) -> Option<String> {
        static FITS: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:how many|wie ?viele?) (?:(?:whole |full |ganze |volle )?([a-zäöüß]+)\b.*)?\b(?:fit|fits|passen|passt)\b"));
        static REST: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:more|still|left|noch|mehr)\b"));
        let ([a, b], Some(c)) = (&self.numbers[..], FITS.captures(main).filter(|_| !REST.is_match(main))) else { return None };
        if c.get(1).is_some_and(|counted| crate::calc::convert(1., counted.as_str(), self.noun(a)).is_ok()) {
            return None;
        }
        let by = crate::calc::convert(1., self.noun(a), self.noun(b)).ok()?.0;
        let (long, short) = (a.parse::<f64>().ok()?, b.parse::<f64>().ok()?);
        let times = |by: f64| if by == 1. { String::new() } else { format!(" * {by}") };
        if by >= 1. && long * by >= short {
            Some(format!("{a}{} / {b}", times(by)))
        } else {
            let back = crate::calc::convert(1., self.noun(b), self.noun(a)).ok()?.0;
            (back >= 1. && short * back >= long).then(|| format!("{b}{} / {a}", times(back)))
        }
    }

    /// "A bus comes every 20 minutes, how many come in 3 hours?"
    fn how_often(&self, at: usize) -> Option<String> {
        static EVERY: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:every|alle) (\d+(?:\.\d+)?) ([a-zäöüß]+)\b"));
        static WITHIN: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:how many|how often|wie ?viele?|wie oft) .*\b(?:in|within|during|per|pro) (?:(\d+(?:\.\d+)?)|an?|einer|einem) ([a-zäöüß]+)\??$"));
        let (story, question) = self.question.split_at(at);
        let (every, within) = (EVERY.captures(story)?, WITHIN.captures(question)?);
        let (n, m) = (&every[1], within.get(1).map_or("1", |m| m.as_str()));
        let times = crate::calc::convert(1., &within[2], &every[2]).ok()?.0;
        let whole = m.parse::<f64>().ok()? * times / n.parse::<f64>().ok()?;
        (self.numbers_but([n, m]).is_empty() && times >= 1. && (whole - whole.round()).abs() < 1e-6).then(|| if times == 1. { format!("{m} / {n}") } else { format!("{m} * {times} / {n}") })
    }

    /// "3 eggs for 12 waffles, how many for 20?": small models mix up what is divided by what. The
    /// two numbers of one kind tell it: the third times the asked, by the told. With more people a
    /// job takes less time and a share gets smaller: there it is the other way round.
    fn in_proportion(&self, sum: &str, at: usize) -> Option<String> {
        static HALF: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:half|thirds?|quarters?|pairs?|couple|trio|double|twins?|halb\w*|hälfte|drittel|viertel|paar|doppel\w*)\b"));
        // (Four squares wide and six long are pieces, not stacks.)
        static WIDE: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:wide|long|high|tall|deep|by|x|rows?|columns?|breit|lang|hoch|tief|mal|reihen?|spalten?)\b"));
        static HOLDS: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:is|are|has|have|holds?|fits?|takes?|carr(?:y|ies)|makes?|of|hat|hält|fasst|trägt|ist|sind) (\d+(?:\.\d+)?)"));

        static WANTED: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:how many|wie ?viele?) ([a-zäöüß]+)"));
        static PER: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:how many|wie ?viele?) ([a-zäöüß]+)\b.*\b(?:per|an?|pro|je|for each|for (?:1|one)|für (?:1|einen?|jeden?)) ([a-zäöüß]+)"));
        // "20 pages in 30 minutes", "30 minutes for 20 pages".
        static TAKES: LazyLock<Regex> = LazyLock::new(|| re(r"(\d+(?:\.\d+)?) (?:[a-zäöüß]+ )?in (?:about |just |only )?(\d+(?:\.\d+)?) |(\d+(?:\.\d+)?) [a-zäöüß]+ (?:for|für) (?:the first )?(\d+(?:\.\d+)?) "));
        let (story, question) = self.question.split_at(at);
        let noun = |n: &str| self.noun(n);
        let shares = [story, question].map(shares);
        let steps: Vec<&str> = sum.split(' ').collect();
        // ("6 people order 4 pizzas for 9 euros, what does each pay?")
        let (persons, others): (Vec<&str>, Vec<&str>) = steps.iter().copied().step_by(2).partition(|n| self.share(n));
        if let ([n], true, [false, true]) = (&persons[..], !others.is_empty() && steps.iter().skip(1).step_by(2).all(|sign| *sign == "*"), shares) {
            return Some(format!("{} / {n}", others.join(" * ")));
        }
        // ("A stack is 64 blocks and I need 500": blocks times blocks are nothing.)
        let wanted = WANTED.captures(question).map_or("", |c| c.get(1).map_or("", |m| m.as_str()));
        if let [x, "*", y] = steps[..] {
            let (n, m) = (x.parse::<f64>().ok()?, y.parse::<f64>().ok()?);
            let of_one_kind = alike(noun(x), noun(y)) && !crate::calc::is_unit(noun(x)) && !wanted.is_empty() && !alike(wanted, noun(x));
            let (large, small) = if n > m { (x, y) } else { (y, x) };
            let holds = HOLDS.captures_iter(story).any(|c| &c[1] == small) && !WIDE.is_match(story);
            return (of_one_kind && holds).then(|| format!("{large} / {small}"));
        }
        if let [x, "/", y] = steps[..] {
            let c = PER.captures(question)?;
            let by = |kind: &str| [x, y].into_iter().find(|n| alike(noun(n), kind));
            let (a, b) = (by(&c[1])?, by(&c[2])?);
            return (a != b).then(|| format!("{a} / {b}"));
        }
        // ("A part takes 200 minutes, how long do 4 take?" is 200 / 1 * 4, not 200 / 4 * 4.)
        if let [x, "/", n, "*", m] = steps[..] {
            if (n == m && n != "1") || matches!(n, "2" | "3" | "4") && !self.numbers.iter().any(|own| own == n) {
                let told = |part: &str, n: &str| numbers(part).iter().any(|(_, m)| *m == n);
                let one_by_one = self.numbers.len() == 2 && told(story, x) && told(question, m) && !told(story, m) && !shares.contains(&true) && !HALF.is_match(&self.question);
                return one_by_one.then(|| format!("{x} * {m}"));
            }
        }
        let [x, one, y, two, z] = steps[..] else { return None };
        // ("20 pages a day for 6 days": in fewer days it is more a day.)
        if !matches!((one, two), ("*", "/") | ("/", "*")) || PERIODS.is_match(&self.question) {
            return None;
        }
        let (told, asked): (Vec<&str>, Vec<&str>) = [x, y, z].into_iter().partition(|n| numbers(story).iter().any(|(_, m)| m == n));
        let ([p, q], [c]) = (&told[..], &asked[..]) else { return None };
        if !numbers(question).iter().any(|(_, m)| m == c) {
            return None;
        }
        let like = |n: &str| if noun(c).is_empty() { !alike(noun(n), wanted) } else { alike(noun(n), noun(c)) || (self.share(n) && self.share(c)) };
        let (a, b) = match (like(p), like(q)) {
            (true, false) => (*q, *p),
            (false, true) => (*p, *q),
            _ => return None,
        };
        // ("How many 1.5 litre bottles is that?" names a size, not an amount.)
        if (question.starts_with("how many") || question.starts_with("wie viele")) && !alike(wanted, noun(a)) {
            return None;
        }
        let time = crate::calc::convert(1., noun(a), "minutes").is_ok();
        let takes = || TAKES.captures_iter(story).any(|t| t.get(1).map_or_else(|| (&t[3], &t[4]) == (a, b), |n| (n.as_str(), &t[2]) == (b, a)));
        match (noun(a).is_empty(), time && !takes(), shares) {
            (false, false, [false, false]) => Some(format!("{a} * {c} / {b}")),
            (false, true, [false, false]) | (false, false, [true, true]) if self.share(b) => Some(format!("{a} * {b} / {c}")),
            _ => None,
        }
    }

    /// "I'm at 35 percent of 420 pages, how many are left?", "the rent of 800 euros goes up by 5
    /// percent, what do I pay then?": a small model works out the 35 percent and stops. Asked for is
    /// the rest of the whole, or the whole with that on top. `at` is where he asks.
    fn of_a_whole(&self, sum: &str, at: usize, main: &str) -> Option<String> {
        // (Half an hour and a quarter past are no parts of anything.)
        static PART: LazyLock<Regex> = LazyLock::new(|| {
            re(r"(?:(\d+(?:\.\d+)?) ?)?(%|\b(?:percent|prozent|half|halves|hälfte|thirds?|quarters?|fifths?|tenths?|drittel|viertel|fünftel|zehntel)\b)( (?:past|to|an?|of an) )?")
        });
        static REST: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:left|missing|remain\w*|to go|übrig|bleib\w*|fehl\w*)\b"));
        // (A battery or a tank at 30 percent has just these 30 left.)
        static FILLED: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:batter(?:y|ies)|charged?|akkus?|tanks?|fuel)\b"));
        const PAIRS: [(&str, &str); 9] = [
            (r"\bgirls?\b", r"\bboys?\b"), (r"\b(?:women|woman|female)\b", r"\b(?:men|man|male)\b"), (r"\b(?:taken|occupied|used|sold)\b", r"\b(?:free|unsold)\b"),
            (r"\b(?:won|win)\b", r"\b(?:lost|lose)\b"), (r"\b(?:right|correct)\b", r"\bwrong\b"), (r"\bmädchen\b", r"\bjungen?s?\b"), (r"\bfrauen\b", r"\bmänner\b"),
            (r"\b(?:besetzt|belegt|verkauft)\b", r"\bfrei\b"), (r"\bgewonnen\b", r"\bverloren\b"),
        ];
        static OTHERS: LazyLock<Vec<(Regex, Regex)>> = LazyLock::new(|| PAIRS.iter().map(|(one, other)| (re(one), re(other))).collect());
        static CHANGES: LazyLock<[Regex; 2]> = LazyLock::new(|| {
            [
                (r"more|faster|higher|bigger|larger|longer|heavier|taller|stronger|dearer|mehr|schneller|höher|größer|länger|schwerer|teurer", r"up|rises?|rose|raised?|increase[sd]?|grows?|grew|steigt|gestiegen|erhöht"),
                (r"less|fewer|slower|lower|smaller|shorter|lighter|cheaper|off|weniger|langsamer|niedriger|kleiner|kürzer|leichter|billiger|günstiger", r"down|falls?|fell|drops?|dropped|reduced|decrease[sd]?|sinkt|gesunken|fällt|gefallen|reduziert"),
            ]
            .map(|(behind, before)| re(&format!(r"\d ?(?:%|percent|prozent) (?:{behind})\b|\b(?:{before}) (?:by |um )?(?:about )?\d+(?:\.\d+)? ?(?:%|percent|prozent)")))
        });
        static NEW: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:now|then|new|costs?|pay|price|makes?|jetzt|dann|neue[rns]?|kostet|zahle)\b"));
        static OLD: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:save|more|less|old|before|original\w*|previous\w*|used to|did|difference|extra|on top|spare|mehr|weniger|alte[rns]?|vorher|früher|unterschied|normal\w*|regular\w*|reguläre\w*|usual\w*|full|list|without|ohne|eigentlich\w*)\b"));
        // ("20 percent off and now costs 40": the 40 are what is left of it.)
        static NOW: LazyLock<Regex> = LazyLock::new(|| re(r"(?:%|percent|prozent).*\b(?:now|jetzt|only|nur noch)\b(?: [a-zäöüß]+){0,3} (\d+(?:\.\d+)?)"));
        // 25 percent that are still free are what is left.
        static STILL: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:free|still|available|unused|frei|noch|verfügbar)\b"));
        let story = &self.question[..at];
        let mut parts = PART.captures_iter(story);
        let (part, None) = (parts.next()?, parts.next()) else { return None };
        let n = part.get(1).map(|n| n.as_str());
        let by = match &part[2] {
            "%" | "percent" | "prozent" => "100",
            "half" | "halves" | "hälfte" => "2",
            "third" | "thirds" | "drittel" => "3",
            "quarter" | "quarters" | "viertel" => "4",
            "fifth" | "fifths" | "fünftel" => "5",
            _ => "10",
        };
        let mut wholes = self.numbers.iter().map(String::as_str).filter(|m| Some(*m) != n && (*m != "1" || self.one));
        let (whole, None) = (wholes.next()?, wholes.next()) else { return None };
        let share = match n {
            Some(n) => format!("{whole} * {n} / {by}"),
            None => format!("{whole} / {by}"),
        };
        let used = |n: &str| sum.split([' ', '(', ')']).any(|step| step == n);
        if part.get(3).is_some() || (n.is_none() && by == "100") || !used(whole) || !n.is_none_or(used) || crate::calc::evaluate(&share).ok()? >= whole.parse().ok()? {
            return None;
        }
        let left = REST.is_match(main) && !REST.is_match(story) && !STILL.is_match(story) && !(FILLED.is_match(story) && main.contains("left"));
        let others = || OTHERS.iter().any(|(a, b)| [(a, b), (b, a)].iter().any(|(told, asked)| told.is_match(story) && asked.is_match(main) && !asked.is_match(story)));
        if left || others() {
            return Some(format!("{whole} - {share}"));
        }
        let [up, down] = CHANGES.each_ref().map(|change| change.is_match(story));
        (up != down && NEW.is_match(main) && !OLD.is_match(main) && NOW.captures(story).is_none_or(|c| &c[1] != whole)).then(|| format!("{whole} {} {share}", if up { '+' } else { '-' }))
    }

    fn read(&self, reply: &str) -> Option<String> {
        static RESULT: LazyLock<Regex> = LazyLock::new(|| re(r"^\s*(-?\d+(?:\.\d+)?)\s*([a-zA-ZäöüÄÖÜß ]*)"));
        static WANTED: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:how many|wie ?viele?) (?:whole |full |more |ganze |volle )?([a-zäöüß]+)\b|\bin ([a-zäöüß]+)\?$"));
        // ("… if I have to keep 10 euros?" asks nothing.)
        static SIDE: LazyLock<Regex> = LazyLock::new(|| re(r" (?:if|when|because|wenn|falls|weil)\b"));
        static NEEDS: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:need\w*|requir\w*|necessary|have to|has to|must|should|(?:it|that|this) take|brauch\w*|benötig\w*|nötig|notwendig|muss|müssen|dauer\w*)\b"));
        // ("How long until …?", "how many weeks until …?": what it still takes.)
        static UNTIL: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(how long|wie lange)|(?:how many|wie ?viele?) (?:days|nights|weeks|months|times|rides|tage|nächte|wochen|monate|mal|fahrten))\b.*\b(?:until|before|bis)\b"));
        static BUYS: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:buy|order|kauf\w*|bestell\w*)\b"));
        static CAN: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:can|could|whole|full|fits?|afford|get (?:for|with|me)|kann|können|ganze|volle|passen|passt|(?:bekomm|krieg)\w* (?:ich|wir|man) (?:für|mit))\b"));
        static BELOW: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:degrees?|temperature|account|balance|score|grad|temperatur|konto|kontostand|punktestand)\b"));
        static LEFT: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:left|have|got|over|remains?|bleib\w*|übrig|habe)\b"));
        static MISSING: LazyLock<Regex> = LazyLock::new(|| {
            re(concat!(
                r"\b(?:missing|short|difference|between|apart|ahead|behind|needs?|to go|save|borrow|lack|owe|still to pay|leih\w*|more|delete|remove|free up|clear|too (?:much|many|little|few)|(?:old|young|long|short|fast|slow|bigg|small|tall|heavi|light|cheap|warm|cold|hott|high|low|deep|wid)er|",
                r"fehl\w*|brauch\w*|differenz|unterschied|zwischen|sparen|mehr|löschen|(?:ält|jüng|läng|kürz|schnell|langsam|größ|klein|schwer|leicht|billig|teur|wärm|kält|höh|tief)er)\b"
            ))
        });
        static PROFIT: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:profit|gain|earn|make|made|gewinn|verdien\w*)\b"));
        static SOLD: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:sold|sells?|verkaufte?)\b([^.?!]*?)(\d+(?:\.\d+)?)|(\d+(?:\.\d+)?)[^\d.?!]{0,16}\bverkauft\b"));
        static BOUGHT: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:bought|paid|costs?|gekauft|bezahlt|gekostet|kostete)\b"));
        let said = self.question.as_str();
        // What he asks for: "how many buses", "in euros?".
        let at = ASKS.find_iter(said).last().map_or(0, |m| m.start());
        let asks = &said[at..];
        let wanted = WANTED.captures(asks).and_then(|c| c.get(1).or(c.get(2))).map_or("", |m| m.as_str());
        let main = &asks[..SIDE.find(asks).map_or(asks.len(), |m| m.start())];
        // ("How many boxes do I need?" is one more for the rest, "how many can I buy?" is not.)
        let until = UNTIL.captures(main);
        // ("How many rides can I take before the money is gone?", but "how many weeks until I can afford it?")
        let can = CAN.is_match(until.as_ref().map_or(main, |c| &main[..c.get(0).map_or(0, |m| m.end())]));
        let needs = until.is_some() && !can || NEEDS.is_match(main);
        let up = needs || !can;
        let (sum, result) = reply.split_once('=')?;
        let (sum, result) = (sum.trim(), RESULT.captures(result)?);
        let (sum, raised) = sum.strip_prefix("ceil(").and_then(|rest| rest.strip_suffix(')')).map_or((sum, false), |inner| (inner, up));
        // (To a computer 1.2 / 0.4 is a hair under three.)
        let reckon = |sum: &str| crate::calc::evaluate(sum).ok().map(|n| if (n - n.round()).abs() < 1e-6 { n.round() } else { n });
        // ("8.50 / 1 * 7": the one ticket is no step of the sum.)
        static BY_ONE: LazyLock<Regex> = LazyLock::new(|| re(r" [*/] 1( |\)|$)"));
        let sum = &*BY_ONE.replace_all(sum, "$1");
        let turned = (self.by_the_rate(sum, at, wanted))
            .or_else(|| self.percent_between(at, main).or_else(|| self.percent_of(at, main)).map(|sum| (sum, "percent".into())))
            .or_else(|| self.how_often(at).or_else(|| self.fits(main)).or_else(|| self.in_proportion(sum, at)).or_else(|| self.of_a_whole(sum, at, main)).map(|sum| (sum, String::new())))
            .filter(|(turned, _)| reckon(turned) != reckon(sum));
        let (sum, own_unit) = turned.as_ref().map_or((sum, ""), |(sum, unit)| (sum.as_str(), unit.as_str()));
        let used: Vec<f64> = sum.split(|c: char| !c.is_ascii_digit() && c != '.').filter_map(|n| n.parse().ok()).collect();
        // ("Two friends and I" are three.)
        static AND_I: LazyLock<Regex> = LazyLock::new(|| re(r"\b(\d+)(?: [a-zäöüß]+)?? ([a-zäöüß]+) (?:and i|und ich|and me)\b"));
        let with_him: Option<f64> = AND_I.captures(&self.question).filter(|c| BEINGS.is_match(&c[2])).and_then(|c| c[1].parse().ok());
        // (A hundred where nothing is told in per cent or centimetres is a guess.)
        static WHY: LazyLock<[(f64, Regex); 7]> = LazyLock::new(|| {
            [
                (100., r"%|percent|prozent|\bcents?\b|\bcm\b|centi|zenti"),
                (1000., r"kilo|\bk[mgw]|gram|\bg\b|\bml\b|milli|\b[kmgt]b\b|byte|tonn|watt"),
                (60., r"minut|hour|second|stunde|sekunde|\bmin\b|\b[hs]\b"),
                (24., r"day|tag|night|nacht|daily|täglich"),
                (52., r"year|jahr|annual"),
                (7., r"week|woche"),
                (12., r"year|jahr|annual|dozen|dutzend|foot|feet|inch"),
            ]
            .map(|(n, why)| (n, re(why)))
        });
        // ("1000 / 80" for a rope of 10 metres and pieces of 80 centimetres.)
        let changed = |n: f64| WHY.iter().filter(|(_, why)| why.is_match(said)).map(move |(by, _)| n * by);
        // ("Three friends have 7, 12 and 5 cards": the three are counted by the numbers.)
        let counted = sum.matches(" + ").count() as f64 + 1.;
        let missing = |said: &&String| said.parse::<f64>().is_ok_and(|n| (n != 1. || self.one) && !used.contains(&n) && !(with_him == Some(n) && used.contains(&(n + 1.))) && !changed(n).any(|n| used.contains(&n)) && !(n > 2. && n == counted && self.share(said)));
        let exact = reckon(sum)?;
        let worked = if raised { exact.ceil() } else { exact };
        let value = worked.abs();
        // (In its head it is off by a little where the sum is right, and by far where it is not.)
        let own: f64 = if turned.is_some() { worked } else { result[1].parse().ok()? };
        // ("1.80 / 1.80 * 5", "210 / 6 * 6": what cancels itself is no step of any sum.)
        let steps: Vec<&str> = sum.split(' ').collect();
        let by_itself = steps.windows(3).any(|step| step[1] == "/" && step[0] == step[2]) || steps.windows(4).any(|step| step[0] == "/" && step[2] == "*" && step[1] == step[3] && step[1] != "1");
        // ("What does each of us pay?" is shared by so many, never times so many.)
        let times_so_many = shares(main) && steps.iter().enumerate().any(|(i, n)| self.share(n) && steps.get(if i == 0 { 1 } else { i - 1 }) == Some(&"*"));
        // (But "50 - 4 * 2.50 = 30", with every number of the story in it once, is a sum well
        // understood and badly worked out.)
        let in_order = |mut n: Vec<f64>| { n.sort_by(f64::total_cmp); n };
        let understood = sum.contains(" * ") && (sum.contains(" - ") || sum.contains(" + ")) && !sum.contains(['/', '(']) && in_order(used.clone()) == in_order(self.numbers.iter().filter_map(|n| n.parse().ok()).collect());
        // ("26 / 9 = 2": it told how many he can buy.)
        let slip = (value - own.abs()).abs() > 0.15 * value + 0.02 && (own < 1. || own != value.floor());
        let doubted = !understood && (slip || (own < 0. && worked > 0.));
        let unasked = |(n, why): &(f64, Regex)| used.contains(n) && !why.is_match(said) && !self.numbers.iter().filter_map(|m| m.parse::<f64>().ok()).any(|m| m == *n || changed(m).any(|m| m == *n));
        // (Of "10 hours" and "40 percent" it is not the 40 that a part is taken from.)
        static PERCENT: LazyLock<Regex> = LazyLock::new(|| re(r"(\d+(?:\.\d+)?) ?(?:%|percent\b|prozent\b)"));
        let of_the_percent = sum.contains("/ 100") && matches!(steps.get(1), Some(&"-" | &"+")) && PERCENT.captures_iter(said).any(|c| &c[1] == steps[0]) && self.numbers.iter().filter(|n| *n == steps[0]).count() < 2;
        // ("8 / 20 * 2 = 0.8 packs": a pack of 8 was divided by the people, not what is needed.)
        let less_than_one = needs && worked < 1. && !wanted.is_empty() && !crate::calc::is_unit(wanted) && !is_money(wanted) && steps.len() > 3 && steps.windows(2).any(|step| step[0] == "/" && self.share(step[1]));
        if by_itself || times_so_many || doubted || of_the_percent || less_than_one || WHY.iter().any(unasked) || self.numbers.iter().any(|n| missing(&n)) {
            return None;
        }
        let unit = if own_unit.is_empty() { result[2].trim().to_lowercase() } else { own_unit.to_string() };
        // ("How many percent did I save?" is no "60 euros".)
        if matches!(wanted, "percent" | "prozent") && !matches!(unit.as_str(), "" | "percent" | "prozent") {
            return None;
        }
        // ("1665 steps and 3 floors, how tall is it?" is not 555 metres.)
        if !self.speaks_of(&unit) {
            return None;
        }
        let unit = self.own_unit(sum, &unit).map_or(unit.clone(), str::to_string);
        let mut words = crate::calc::in_words(sum);
        if worked != exact {
            words += ", rounded up";
        }
        // ("How many days do I need?": when it takes a part of the fifth, it is five.)
        let days = needs && matches!(if until.is_some_and(|c| c.get(1).is_some()) { unit.as_str() } else { wanted }, "day" | "week" | "month" | "tag" | "woche" | "monat" | "days" | "nights" | "weeks" | "months" | "tage" | "nächte" | "wochen" | "monate");
        let measured = |unit: &str| (crate::calc::is_unit(unit) && !days) || matches!(unit, "percent" | "prozent") || is_money(unit);
        let (value, unit) = match crate::calc::convert(value, &unit, wanted) {
            // (Hours were asked for and it reckoned in minutes; euros, and it reckoned in cents.)
            Ok((as_asked, from, to)) if from != to => {
                words = format!("{words} {from}");
                (as_asked, to.to_string())
            }
            _ if matches!(unit.as_str(), "cent" | "cents") && value >= 100. => {
                words += " cents";
                (value / 100., "euros".into())
            }
            // (No one buys 3.6 boxes, and what is left of a rope is no whole piece.)
            _ if value.fract() > 1e-6 && (up || value > 1.) && !shares(main) && (days || !wanted.is_empty()) && !measured(wanted) && !measured(&unit) && (needs || BUYS.is_match(main) || CAN.is_match(main)) => {
                words += if up { ", rounded up" } else { ", rounded down" };
                (if up { value.ceil() } else { value.floor() }, unit)
            }
            _ => (value, unit),
        };
        let unit = match crate::calc::convert(1., &unit, &unit) {
            Ok((_, name, _)) => format!(" {name}"),
            Err(_) if unit == "euro" => " euros".into(),
            // (A German story's "Seiten" is no word of an English answer.)
            Err(_) if unit.is_empty() || (crate::calc::in_german(said) && !matches!(unit.as_str(), "euros" | "cent" | "cents" | "percent" | "pages" | "pieces" | "months" | "nights")) => String::new(),
            Err(_) => format!(" {unit}"),
        };
        let near = (value * 100.).round() / 100.;
        let long = if crate::calc::is_unit(wanted) { None } else { long(value, unit.trim()) };
        let about = if long.is_none() && (near - value).abs() > 1e-9 { "About " } else { "" };
        let told = match long {
            Some(long) => long,
            None if unit == " euros" && near < 1. => format!("{:.0} cents", near * 100.),
            None => crate::sums::amount(near, &unit),
        };
        // ("Bought for 50, sold for 30": what it was sold for comes first, however the model took it.)
        let sold = SOLD.captures(said).filter(|c| c.get(1).is_none_or(|between| !BOUGHT.is_match(between.as_str()))).and_then(|c| c.get(2).or(c.get(3))?.as_str().parse::<f64>().ok());
        let profit = PROFIT.is_match(main);
        let loss = profit
            && sold.map_or(worked < 0. && own < 0., |sold| {
                let has = |part: &str| part.split(|c: char| !c.is_ascii_digit() && c != '.').any(|n| n.parse() == Ok(sold));
                worked != 0. && (worked < 0.) != sum.rsplit_once(" - ").is_some_and(|(before, after)| has(after) && !has(before))
            });
        Some(match worked < 0. {
            _ if loss => format!("A loss of {told}, Sir."),
            false => format!("{about}{told}, Sir: {words}."),
            // ("It was 4 degrees and dropped by 9": there is a below, and what is left may be less
            // than nothing, if the model thinks so too. Else it was taken away the wrong way round,
            // 23 - 60: still the 37 he asks for.)
            true if BELOW.is_match(said) && own < 0. && !main.starts_with("how m") && !main.starts_with("wie vie") => format!("Minus {told}, Sir: {words}."),
            true if MISSING.is_match(main) => format!("{about}{told}, Sir."),
            true if BELOW.is_match(said) || (LEFT.is_match(main) && own < 0.) => format!("Minus {told}, Sir: {words}."),
            true if LEFT.is_match(main) => return None,
            // (An age taken the wrong way round is still that age.)
            true if own < 0. && !profit && !main.starts_with("how old") && !main.starts_with("wie alt") => return None,
            true => format!("{about}{told}, Sir."),
        })
    }
}

/// "What does each pay?", "per person": it is shared. ("Every week" shares nothing.)
fn shares(text: &str) -> bool {
    static EACH: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:(?:each|every|jede[rsnm]?|everyone|everybody)\b(?: ([a-zäöüß]+))?|per (?:person|head)\b|pro (?:person|kopf)\b)"));
    EACH.captures_iter(text).any(|c| c.get(1).is_none_or(|next| seconds(next.as_str()).is_none()))
}

const TIME: &str = "seconds?|minutes?|hours?|days?|nights?|weeks?|months?|years?|sekunden?|minuten?|stunden?|tag|tagen?|wochen?|monat|monaten?|jahr|jahren?";

/// "a day", "per hour", "im Monat".
static PERIODS: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"\b(?:an?|per|each|every|pro|am|im|die|in der|jeden?|jedes) (?:{TIME})\b")));

fn is_money(word: &str) -> bool {
    ["euro", "cent", "dollar", "buck", "pound", "franc", "franken", "yen", "zloty", "krone", "crown", "lira"].iter().any(|money| word.strip_prefix(money).is_some_and(|rest| matches!(rest, "" | "s" | "n")))
}

/// How many seconds a word for a stretch of time stands for.
fn seconds(word: &str) -> Option<f64> {
    match word {
        "month" | "months" | "monat" | "monate" | "monaten" => Some(31_557_600. / 12.),
        "night" | "nights" => Some(86_400.),
        _ => crate::calc::convert(1., word, "seconds").ok().map(|(n, ..)| n),
    }
}

/// Those who share a thing or a job.
static BEINGS: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:people|persons?|friends?|workers?|painters?|men|man|women|woman|kids|children|brothers?|sisters?|mates?|classmates?|colleagues?|players?|pupils?|students?|guests?|boys?|girls?|adults?|brüder|schwestern?|geschwistern?|kollegen|gästen?|schülern?|spielern?|erwachsenen?|cats?|dogs?|horses?|cows?|machines?|printers?|pumps?|taps?|leuten?|personen|freunden?|arbeitern?|malern?|kindern?|katzen?|hunden?|pferden?|maschinen?|druckern?|pumpen?)$")
});

/// Whether two nouns are one kind of thing: "page" and "pages", "km" and "kilometre".
fn alike(a: &str, b: &str) -> bool {
    let stem = |word: &str| word.trim_end_matches(['s', 'n', 'e']).to_string();
    !a.is_empty() && (a == b || (stem(a).len() > 1 && stem(a) == stem(b)) || crate::calc::convert(1., a, b).is_ok_and(|(n, ..)| (n - 1.).abs() < 1e-9))
}

/// "13 hours and 30 minutes" for 810 minutes, "3 minutes and 45 seconds"; None where the one number
/// says it as well.
fn long(value: f64, unit: &str) -> Option<String> {
    if !unit.starts_with("hour") && !unit.starts_with("minute") && !unit.starts_with("second") {
        return None;
    }
    let secs = crate::calc::convert(value, unit, "seconds").ok()?.0;
    let whole = secs.round() as i64;
    let (minutes, seconds) = (whole / 60, whole % 60);
    match ((secs - secs.round()).abs() < 0.01, minutes, seconds) {
        (true, 60..=1439, 0) | (true, 1..=59, 0) if minutes >= 60 || unit.starts_with("second") => Some(crate::reminders::spoken_duration(whole)),
        (true, 1..=59, 1..) => Some(format!("{} and {}", crate::sums::amount(minutes as f64, if minutes == 1 { " minute" } else { " minutes" }), crate::sums::amount(seconds as f64, if seconds == 1 { " second" } else { " seconds" }))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_story_with_its_numbers_is_a_sum_and_a_question_about_the_world_is_none() {
        for story in [
            "I have five apples and eat two. How many are left?",
            "I have 50 euros and buy two games for 12.50 each. What's left?",
            "I have three apples, eat one and buy four more. How many have I got?",
            "There are 28 pupils in my class and a quarter of them are ill. How many are ill?",
            "If I save 50 euros a month, how much do I have after a year?",
            "My monitor does 180 frames a second. How many frames is that in a minute?",
            "A bus holds 52 people. How many buses do 180 people need?",
            "Drei Hefte kosten 2,40 Euro. Was kostet ein Heft?",
            "I bought 3 shirts at 12 euros and a cap at 9. What did it cost?",
        ] {
            assert!(asked(story).is_some() && told(story), "{story}");
        }
        for single in ["How much are three pizzas at 8.50 each?", "How much change do I get from 50 euros for 37.20?"] {
            assert!(asked(single).is_some() && !told(single), "{single}");
        }
        for other in ["How old was Einstein in 1905?", "How long was the war from 1939 to 1945?", "How long is it from 9:40 to 13:15?", "How many moons does Jupiter have?", "I have three apples.", "Set a timer for ten minutes and one for five.", "What's on tomorrow?", "How long does a 9800X3D last?", "I spent 12 euros on lunch and 30 on petrol. How much have I spent this month?", "My PC has 31 GB of RAM and 16 cores. What's using it?", "I have 2 eggs and 3 tomatoes. What can I cook?", "I have 3 monitors with 2 windows on each. What's open on the left one?", "I set a 10 minute timer and a 30 minute one. How long is left on each?", "I have 2 bitcoin and 3 ethereum. How much is that in euros?", "I have 50 dollars and 20 pounds. How much is that in euros?", "It was minus 4 degrees and dropped by 9. How cold is it now?"] {
            assert!(asked(other).is_none_or(|asked| !asked.plain) && !told(other), "{other}");
        }
        assert!(!told("What do I have at 3 and at 5?"));
    }

    #[test]
    fn the_calculator_has_the_last_word_and_doubts_are_not_told() {
        let told = |story: &str, reply: &str| asked(story).unwrap_or_else(|| panic!("no story: {story}")).read(reply);
        let games = "I have 50 euros and buy two games for 12.50 each. What's left?";
        assert_eq!(told(games, "50 - 2 * 12.50 = 25 euros").as_deref(), Some("25 euros, Sir: 50 minus 2 times 12.50."));
        assert_eq!(told(games, "50 - 12.50 = 37.50 euros"), None, "a number left out");
        assert_eq!(told("A cup is 200 millilitres and I fill 7 of them. How much tea is that?", "200 * 7 = 50 millilitres"), None, "it thought of something else");
        assert_eq!(told(games, "50 - 2 * 12.50 = 27.50 euros").as_deref(), Some("25 euros, Sir: 50 minus 2 times 12.50."), "a slip in its head");
        assert_eq!(told("Two friends and I share a bill of 84 euros. What does each of us pay?", "84 / 3 = 28 euros").as_deref(), Some("28 euros, Sir: 84 divided by 3."));
        assert_eq!(told(games, "none"), None);
        let apples = "I have three apples, eat one and buy four more. How many have I got?";
        assert_eq!((told(apples, "3 + 4 = 7 apples"), told(apples, "3 - 1 + 4 = 6 apples").as_deref()), (None, Some("6 apples, Sir: 3 minus 1 plus 4.")));
        assert_eq!(told("A new monitor is 320 euros and I get 80 for the old one. What do I pay?", "320 - 80 = 240 euros").as_deref(), Some("240 euros, Sir: 320 minus 80."));
        assert_eq!(told("Electricity costs 32 cents per kWh. What do 250 kWh cost in euros?", "32 * 250 = 8000 cents").as_deref(), Some("80 euros, Sir: 32 times 250 cents."));
        assert_eq!(told("3 cans cost 4.50 euros. What does one cost?", "4.50 / 3 = 1.50 euros").as_deref(), Some("1.50 euros, Sir: 4.50 divided by 3."));
        assert_eq!(told("A game costs 60 euros and I have 23. How much am I missing?", "23 - 60 = 37 euros").as_deref(), Some("37 euros, Sir."));
        assert_eq!(told("A bus holds 52 people. How many buses do 180 people need?", "ceil(180 / 52) = 4 buses").as_deref(), Some("4 buses, Sir: 180 divided by 52, rounded up."));
        assert_eq!(told("The battery drops 12 percent an hour. How long does it last from 100 percent?", "100 / 12 = 8.33 hours").as_deref(), Some("8 hours and 20 minutes, Sir: 100 divided by 12."));
        assert_eq!(told("Drei Hefte kosten 2,40 Euro. Was kostet ein Heft?", "2.40 / 3 = 0.80 Euro").as_deref(), Some("80 cents, Sir: 2.40 divided by 3."));
        assert_eq!(told("Ein Kasten hat 20 Flaschen. Wie viele Flaschen sind in 7 Kästen?", "20 * 7 = 140 Flaschen").as_deref(), Some("140, Sir: 20 times 7."));
        assert_eq!(told("How much is it for 7 people if one ticket costs 8.50?", "8.50 / 1 * 7 = 59.50 euros").as_deref(), Some("59.50 euros, Sir: 8.50 times 7."));
        // Hours asked for, minutes reckoned; boxes bought and pieces cut; and below nothing.
        assert_eq!(told("I have 12 lessons a week, 45 minutes each. How many hours is that?", "12 * 45 = 540 minutes").as_deref(), Some("9 hours, Sir: 12 times 45 minutes."));
        assert_eq!(told("I need 90 screws and a box has 25. How many boxes do I have to buy?", "90 / 25 = 3.6 boxes").as_deref(), Some("4 boxes, Sir: 90 divided by 25, rounded up."));
        assert_eq!(told("A 10 metre rope is cut into pieces of 80 centimetres. How many whole pieces do I get?", "10 * 100 / 80 = 12.5 pieces").as_deref(), Some("12 pieces, Sir: 10 times 100 divided by 80, rounded down."));
        assert_eq!(told("We are 5 friends and order 3 pizzas with 8 slices each. How many slices does each of us get?", "3 * 8 / 5 = 4.8 slices").as_deref(), Some("4.8 slices, Sir: 3 times 8 divided by 5."));
        for reply in ["20 / 3 = 6 tickets", "ceil(20 / 3) = 7 tickets"] {
            assert_eq!(told("I have 20 euros and a ticket is 3 euros. How many tickets can I buy?", reply).as_deref(), Some("6 tickets, Sir: 20 divided by 3, rounded down."));
        }
        assert_eq!(told("I have 30 eggs and 12 fit in a box. How many boxes do I need if every box fits 12?", "30 / 12 = 2.5 boxes").as_deref(), Some("3 boxes, Sir: 30 divided by 12, rounded up."));
        assert_eq!(told("It was 4 degrees and dropped by 9. What is it now?", "4 - 9 = 5 degrees").as_deref(), Some("Minus 5 degrees, Sir: 4 minus 9."));
        assert_eq!(told("I have 20 euros and buy two games for 12.50 each. What's left?", "20 - 2 * 12.50 = -5 euros").as_deref(), Some("Minus 5 euros, Sir: 20 minus 2 times 12.50."));
        assert_eq!(told("My account has 100 euros and the bike costs 150. How much am I missing?", "100 - 150 = 50 euros").as_deref(), Some("50 euros, Sir."));
        assert_eq!(told(games, "50 - 2 * 12.50 = -25 euros").as_deref(), Some("25 euros, Sir: 50 minus 2 times 12.50."));
        assert_eq!(told("I have 30 euros and order 4 pizzas at 9 euros. How much do I have left?", "30 - 4 * 9 = 6 euros"), None);
        assert_eq!(told("One ice cream costs 1.80 euros. What do 5 cost?", "1.80 / 1.80 * 5 = 5 euros"), None);
        assert_eq!(told("We are 5 friends and order 2 pizzas with 10 slices each. How many slices each?", "10 / 2 * 5 = 25 slices"), None);
        assert_eq!(told("I buy 2 burgers at 6 euros and a drink for 3. What do I pay?", "6 + 3 = 9 euros"), None);
        assert_eq!(told("My farm drops 5 eggs every 5 minutes. How many eggs do I get in an hour?", "60 / 5 * 5 = 60 eggs"), None);
        assert_eq!(told("I buy 2 drinks for 3 euros and I pay with 10. What's my change?", "10 - 3 = 7 euros"), None);
        assert_eq!(told("I had 10 cards and gave away 25. What do I own now?", "10 - 25 = -15 cards"), None);
        assert_eq!(told("2 cats eat a bag of food in 15 days. How long does it last for 3 cats?", "2 * 15 = 30 days"), None);
        // No rate: what is taken off, a stretch of another kind, a year beside a month, people.
        for (story, sum) in [
            ("My subscription is 10 euros a month and I get 2 months free. What do I pay in a year?", "10 * 12 - 10 * 2"),
            ("I pay 40 euros a month. How much is that in a year?", "40 * 12"),
            ("I do 3 workouts a week and each takes 45 minutes. How many minutes is that a week?", "3 * 45"),
            ("I'm 14 and in 3 years I can vote. How many days are that?", "3 * 7"),
            ("3 friends paint in 6 hours. How long do 2 need?", "6 / 3 * 2"),
            ("I run 3 times a week for 40 minutes. How many hours is that in 4 weeks?", "3 * 40 * 4 / 60"),
        ] {
            let said = asked(story).map(|asked| (ASKS.find_iter(&asked.question).last().unwrap().start(), asked));
            assert_eq!(said.and_then(|(at, asked)| asked.by_the_rate(sum, at, "")), None, "{story}");
        }
        // (No plain sum, and still no expense and no appointment.)
        for story in [
            "I sleep from 23 to 7 and my brother sleeps 2 hours longer. How long does he sleep?",
            "I paid 12 euros at half past six for two pizzas. How much was one?",
            "I bought 2 tickets at 11 euros for the film at 20 o'clock. What did they cost?",
            "Ich arbeite von 8 bis halb fünf und bekomme 12 Euro die Stunde. Was verdiene ich?",
        ] {
            assert!(super::told(story) && !asked(story).unwrap().plain, "{story}");
        }
        assert_eq!(told("My room is 4.5 metres long and 3 metres wide. How big is it?", "4.5 * 3 = 13.5 square metres").as_deref(), Some("13.5 square metres, Sir: 4.5 times 3."));
        assert!(!asked("An egg takes 7 minutes. How long do 5 eggs take in the same pot?").unwrap().plain);
        // What he left out he is told, and asked again; that there is no sum in it stands.
        let cards = asked("We are 5 friends and order 2 pizzas with 10 slices each. How many slices does each get?").unwrap();
        let again = cards.again(request(&cards.question), "10 / 5 = 2 slices").unwrap();
        assert_eq!((again["messages"][2]["content"].as_str(), again["messages"][3]["content"].as_str()), (Some("10 / 5 = 2 slices"), Some("Wrong: the 2 is missing. Read it again.")));
        assert!(cards.again(request(&cards.question), "none").is_none());
        let fence = asked("How many metres is a fence around a garden of 12 by 8 metres?").unwrap();
        assert!(fence.read("8 * 12 = 96 metres").is_some() && fence.read_again("8 * 12 = 96 metres").is_none());
        assert_eq!(fence.read_again("2 * (12 + 8) = 40 metres"), fence.read("2 * (12 + 8) = 40 metres"));
        // (A unit out of the air is a guess: nothing here is measured in metres, or in percent.)
        assert_eq!(told("The tower has 1665 steps and 3 floors. How tall is it?", "1665 / 3 = 555 metres"), None);
        assert_eq!(told("A cake has 12 pieces and we ate a quarter. How many are left?", "12 / 4 * 100 = 300 percent"), None);
        assert_eq!(told("I ran 10 km in 50 minutes. How long do I need for 1 km?", "50 / 10 = 5 minutes").as_deref(), Some("5 minutes, Sir: 50 divided by 10."));
        assert_eq!(told("It was 5 degrees and got 8 degrees colder. How cold is it now?", "5 - 8 = -3 degrees").as_deref(), Some("Minus 3 degrees, Sir: 5 minus 8."));
        for (story, reply) in [("My brother is 9 and I'm 16. How much younger is he?", "9 - 16 = -7 years"), ("I'm 16 and my brother is 9 years younger. How old is he?", "9 - 16 = -7 years")] {
            assert_eq!(told(story, reply).as_deref(), Some("7 years, Sir."));
        }
        // What is asked ends where its "if" begins, and a loss is no profit.
        let bike = "I bought a bike for 50 euros and sold it for 30. What's my profit?";
        for (story, reply, want) in [
            ("I have 1.2 metres of ribbon and each bow takes 0.4 metres. How many bows can I make?", "1.2 / 0.4 = 3 bows", "3 bows, Sir: 1.2 divided by 0.4."),
            ("How many buses are needed for 180 people if a bus fits 52?", "ceil(180 / 52) = 4 buses", "4 buses, Sir: 180 divided by 52, rounded up."),
            ("How many buses does it take for 180 people if 52 fit in one?", "180 / 52 = 3.46 buses", "4 buses, Sir: 180 divided by 52, rounded up."),
            ("How many boxes do 24 eggs need if 12 fit in one?", "ceil(24 / 12) = 2 boxes", "2 boxes, Sir: 24 divided by 12."),
            ("How many tickets do I get for 20 euros if one costs 3?", "ceil(20 / 3) = 7 tickets", "6 tickets, Sir: 20 divided by 3, rounded down."),
            ("I have 32 euros and a ticket is 6 euros. How many can I buy if I have to keep 10 euros?", "(32 - 10) / 6 = 3.67 tickets", "3 tickets, Sir: (32 minus 10) divided by 6, rounded down."),
            ("How cold is it if it was 5 degrees and then got 8 degrees colder?", "5 - 8 = -3 degrees", "Minus 3 degrees, Sir: 5 minus 8."),
            ("My account has 100 euros. What's my balance if I need to pay 150?", "100 - 150 = -50 euros", "Minus 50 euros, Sir: 100 minus 150."),
            ("My account has 100 euros and the bike costs 150. How much do I have to borrow?", "100 - 150 = -50 euros", "50 euros, Sir."),
            (bike, "30 - 50 = -20 euros", "A loss of 20 euros, Sir."),
            (bike, "50 - 30 = 20 euros", "A loss of 20 euros, Sir."),
            ("I bought it for 25 euros and sold it for 80. What's my profit?", "25 - 80 = -55 euros", "55 euros, Sir."),
            ("I bought it for 25 euros and sold it for 80. What's my profit?", "80 - 25 = 55 euros", "55 euros, Sir: 80 minus 25."),
            ("I sold 7 cards for 3.50 each. How much did I make?", "7 * 3.50 = 24.50 euros", "24.50 euros, Sir: 7 times 3.50."),
            // What is divided by what, told by the two numbers of one kind.
            ("We need 3 eggs for 12 waffles. How many eggs for 20 waffles?", "3 * 12 / 20 = 1.8 eggs", "5 eggs, Sir: 3 times 20 divided by 12."),
            ("We need 3 eggs for 12 waffles. How many eggs for 20?", "12 / 3 * 20 = 80 eggs", "5 eggs, Sir: 3 times 20 divided by 12."),
            ("I read 20 pages in 30 minutes. How long do I need for 120 pages?", "20 / 30 * 120 = 80 minutes", "3 hours, Sir: 30 times 120 divided by 20."),
            ("I ran 10 km in 55 minutes. How many minutes did I need per kilometre?", "10 / 55 = 0.18 minutes", "5.5 minutes, Sir: 55 divided by 10."),
            ("5 shirts cost 60 euros. What do 7 shirts cost?", "60 / 5 * 7 = 84 euros", "84 euros, Sir: 60 divided by 5 times 7."),
            ("We need 2 litres per person and are 9 people. How many 1.5 litre bottles is that?", "9 * 2 / 1.5 = 12 bottles", "12 bottles, Sir: 9 times 2 divided by 1.5."),
            ("One lap takes 1 minute and 20 seconds. How long do 9 laps take?", "80 / 1 * 9 = 720 seconds", "12 minutes, Sir: 80 times 9."),
            ("A game costs 19 euros and 99 cents. What do 3 cost?", "19.99 / 3 * 3 = 19.99 euros", "59.97 euros, Sir: 19.99 times 3."),
            ("The new graphics card is 25 percent faster than my old one, which makes 80 frames. How many frames does it make?", "25 / 100 * 80 = 20 frames", "100 frames, Sir: 80 plus 80 times 25 divided by 100."),
            ("My rent is 800 euros and goes up by 5 percent. What do I pay then?", "800 * 100 * 5 = 4000 euros", "840 euros, Sir: 800 plus 800 times 5 divided by 100."),
            ("My rent is 800 euros and goes up by 5 percent. How much more is that?", "800 * 5 / 100 = 40 euros", "40 euros, Sir: 800 times 5 divided by 100."),
            ("A concert has 800 seats and 85 percent are sold. How many are free?", "800 * 100 * 85 / 100 = 680 seats", "120 seats, Sir: 800 minus 800 times 85 divided by 100."),
            ("The film has 120 minutes and I watched half an hour. How much is left?", "120 - 60 / 2 = 90 minutes", "1 hour and 30 minutes, Sir: 120 minus 60 divided by 2."),
            // The unit of the story's own numbers, and what comes again and again.
            ("A song is 3 minutes and 30 seconds. How long do 6 of them take in minutes?", "210 / 6 * 6 = 210 minutes", "21 minutes, Sir: 210 times 6 seconds."),
            ("I read 20 pages in 30 minutes. How many hours do I need for 120 pages?", "120 / 20 * 30 = 180 hours", "3 hours, Sir: 120 divided by 20 times 30 minutes."),
            ("Ein Lied dauert 3 Minuten und 45 Sekunden. Wie lange dauern 4 Lieder?", "225 / 2 * 4 = 450 seconds", "15 minutes, Sir: 225 times 4."),
            ("I get 12 euros an hour and work 7 hours and 30 minutes. How much do I earn?", "12 * 7.5 = 90 euros", "90 euros, Sir: 12 times 7.5."),
            ("Wir fahren 270 km mit 90 km/h. Wie lange dauert das?", "270 / 90 = 3 hours", "3 hours, Sir: 270 divided by 90."),
            ("I save 15 euros a week. How long until I have 200 euros?", "200 / 15 * 7 = 93.33 weeks", "14 weeks, Sir: 200 divided by 15, rounded up."),
            ("A day ticket is 7 euros and a single ride 1.60. How many rides until the day ticket pays off?", "7 / 1.60 = 4.375 rides", "5 rides, Sir: 7 divided by 1.60, rounded up."),
            ("Von 40 Fragen waren 30 richtig. Wie viel Prozent sind das?", "40 / 30 * 100 = 133 percent", "75 percent, Sir: 30 divided by 40 times 100."),
            ("Ein Regal ist 120 cm breit und ein Ordner 7 cm. Wie viele Ordner passen hinein?", "7 / 120 = 0.0583", "17, Sir: 120 divided by 7, rounded down."),
            ("My bag holds 20 kg and I already packed 5 kg. How many kg still fit?", "20 - 5 = 15 kg", "15 kilograms, Sir: 20 minus 5."),
            ("Ich habe 50 Euro. Wie viele Karten zu 9 Euro kann ich bis Freitag kaufen?", "50 / 9 = 5.56 Karten", "5, Sir: 50 divided by 9, rounded down."),
            ("I have 60 euros and give a quarter to my sister. How much do I have left?", "60 - 60 / 4 = 45 euros", "45 euros, Sir: 60 minus 60 divided by 4."),
            ("A series has episodes of 45 minutes. How many fit into 3 hours?", "45 / 3 = 15 episodes", "4 episodes, Sir: 3 times 60 divided by 45."),
            ("The bus comes every 20 minutes. How many buses come in 3 hours?", "20 * 60 / 20 = 60 buses", "9 buses, Sir: 3 times 60 divided by 20."),
            ("A tram leaves every 12 minutes. How many leave in an hour?", "12 / 60 = 0.2 trams", "5 trams, Sir: 1 times 60 divided by 12."),
            ("A 10 metre rope is cut into pieces of 80 centimetres. How many whole pieces do I get?", "1000 / 80 = 12.5 pieces", "12 pieces, Sir: 1000 divided by 80, rounded down."),
            ("We are 6 people and order 4 pizzas for 9 euros each. How much does everyone pay?", "4 * 9 / 6 = 6 euros", "6 euros, Sir: 4 times 9 divided by 6."),
            ("Wir sind 6 Leute und bestellen 4 Pizzen für je 9 Euro. Was zahlt jeder?", "6 * 4 * 9 = 216 euros", "6 euros, Sir: 4 times 9 divided by 6."),
            ("A chapter has 18 pages and I read 4 pages a day. How many days do I need?", "18 / 4 = 4.5 days", "5 days, Sir: 18 divided by 4, rounded up."),
            // Well understood and badly worked out.
            ("Ich habe 50 Euro und kaufe 4 Hefte für 2,50 Euro. Wie viel bleibt übrig?", "50 - 4 * 2.50 = 30 euros", "40 euros, Sir: 50 minus 4 times 2.50."),
            // So much in so much time.
            ("I get 25 euros pocket money a month and a game costs 70. How many months do I have to save?", "25 / 70 * 12 = 4.28 months", "3 months, Sir: 70 divided by 25, rounded up."),
            ("Ich spare 20 Euro im Monat und will ein Spiel für 70 Euro. Wie viele Monate dauert das?", "20 / 70 * 12 = 3.43 months", "4 months, Sir: 70 divided by 20, rounded up."),
            ("My dog eats 300 grams a day. How long does a 12 kilo bag last?", "12 * 300 = 3600 days", "40 days, Sir: 12 times 1000 divided by 300."),
            ("We drove 45 minutes at 80 km an hour. How far did we get?", "80 / 80 * 45 = 45 km", "60 kilometres, Sir: 80 times 45 divided by 60."),
            ("I mine 3 diamonds in 20 minutes. How many do I get in 2 hours?", "20 * 60 / 20 = 60 diamonds", "18 diamonds, Sir: 3 times 2 times 60 divided by 20."),
            ("Ich fahre 15 km in 40 Minuten. Wie weit komme ich in 2 Stunden?", "15 / 40 * 12 = 4.5 km", "45 kilometres, Sir: 15 times 2 times 60 divided by 40."),
            ("I use 500 MB a day. How many GB is that in 30 days?", "500 * 30 = 15000 GB", "15 gigabytes, Sir: 500 times 30 megabytes."),
            ("A server costs 7 euros a month. What is that in 2 years?", "7 * 2 = 14 euros", "168 euros, Sir: 7 times 2 times 12."),
            // Found by reading: what is a loss, below nothing, the new price, still there, no whole one.
            ("I spent 50 euros on lemons and sugar and made 30 euros selling lemonade. What's my profit?", "30 - 50 = -20 euros", "A loss of 20 euros, Sir."),
            ("I sold my old phone, which I bought for 200 euros, for 250 euros. What's my profit?", "250 - 200 = 50 euros", "50 euros, Sir: 250 minus 200."),
            ("I bought a used phone for 180 euros and sold it for 235. What is my profit?", "180 - 235 = -55 euros", "55 euros, Sir."),
            ("It was 5 degrees. How cold is it after getting 8 degrees colder?", "5 - 8 = -3 degrees", "Minus 3 degrees, Sir: 5 minus 8."),
            ("It is 5 degrees here and 8 degrees below that there. How much colder is it there?", "5 - 8 = -3 degrees", "3 degrees, Sir."),
            ("I had 10 points and lost 25. What's my score now?", "10 - 25 = -15 points", "Minus 15 points, Sir: 10 minus 25."),
            ("A game is 20 percent off and now costs 40 euros. What's the normal price?", "40 / (100 - 20) * 100 = 50 euros", "50 euros, Sir: 40 divided by (100 minus 20) times 100."),
            ("My phone has 128 GB and 25 percent is still free. How many GB are left?", "128 * 25 / 100 = 32 GB", "32 gigabytes, Sir: 128 times 25 divided by 100."),
            ("I buy 3 shirts for 12.50 dollars each. How many dollars do I need?", "3 * 12.50 = 37.50 dollars", "37.50 dollars, Sir: 3 times 12.50."),
            ("We have 3 pizzas and we are 4 people. How many pizzas can each of us eat?", "3 / 4 = 0.75 pizzas", "0.75 pizzas, Sir: 3 divided by 4."),
            ("I save 50 cents a day. How many days until I have 20 euros?", "20 * 100 / 50 = 40 days", "40 days, Sir: 20 times 100 divided by 50."),
            ("My 2 dogs get 3 treats a day. How many treats is that every week?", "2 * 3 * 7 = 42 treats", "42 treats, Sir: 2 times 3 times 7."),

            ("I had 200 followers and 30 of them left. What percentage did I lose?", "30 / 200 * 100 = 15 percent", "15 percent, Sir: 30 divided by 200 times 100."),
            ("I read 20 pages a day for 6 days. How many pages a day do I need to read to finish in 4 days?", "20 * 6 / 4 = 30 pages", "30 pages, Sir: 20 times 6 divided by 4."),
            ("A chocolate bar is 4 squares wide and 6 squares long. How many pieces is that?", "4 * 6 = 24 pieces", "24 pieces, Sir: 4 times 6."),
            ("A pair of socks costs 4 euros. How much for 10 socks?", "4 / 2 * 10 = 20 euros", "20 euros, Sir: 4 divided by 2 times 10."),
            // Per cent between two prices, blocks by blocks, those who share, a slip that isn't one.
            ("A monitor was 300 euros and I got it for 240. How many percent did I save?", "300 - 240 = 60 euros saved", "20 percent, Sir: (300 minus 240) divided by 300 times 100."),
            ("A stack is 64 blocks and I need 500 blocks. How many stacks do I need?", "64 * 500 = 32000 stacks", "8 stacks, Sir: 500 divided by 64, rounded up."),
            ("Eine Stunde Bowling kostet 24 Euro und wir spielen 2 Stunden zu viert. Was zahlt jeder?", "24 / 1 * 2 * 4 = 192 euros", "12 euros, Sir: 24 times 2 divided by 4."),
            ("Three friends have 7, 12 and 5 cards. How many do they have together?", "7 + 12 + 5 = 24 cards", "24 cards, Sir: 7 plus 12 plus 5."),
            ("I have 26 euros and a burger menu costs 9. How many can I buy?", "26 / 9 = 2", "2, Sir: 26 divided by 9, rounded down."),
            ("The heating uses 3 kilowatts for 5 hours. How many kilowatt hours is that?", "3 * 5 = 15 kilowatt hours", "15 kilowatt hours, Sir: 3 times 5."),
            // One length of time, one price, and told as one.
            ("My printer needs 4 hours and 30 minutes for a part and I print 3 of them. How long is that?", "270 * 3 = 810 minutes", "13 hours and 30 minutes, Sir: 270 times 3."),
            ("A song is 3 minutes and 30 seconds. How many minutes do 6 of them take?", "210 * 6 = 1260 seconds", "21 minutes, Sir: 210 times 6 seconds."),
            ("One lap takes 1 minute and 15 seconds. How long do 3 laps take?", "75 * 3 = 225 seconds", "3 minutes and 45 seconds, Sir: 75 times 3."),
            ("A game costs 19 euros and 99 cents. What do 3 cost?", "19.99 * 3 = 59.97 euros", "59.97 euros, Sir: 19.99 times 3."),
            // The rest was asked for, not the part.
            ("My book has 420 pages and I'm at 35 percent. How many pages are left?", "420 * 35 / 100 = 147 pages", "273 pages, Sir: 420 minus 420 times 35 divided by 100."),
            ("The headset costs 129 euros and I pay a third of it now. How much is left?", "129 / 3 = 43 euros", "86 euros, Sir: 129 minus 129 divided by 3."),
            ("The class has 30 pupils and 60 percent are girls. How many boys are there?", "30 * 60 / 100 = 18 boys", "12 boys, Sir: 30 minus 30 times 60 divided by 100."),
            ("I won 60 percent of 50 games. How many did I lose?", "60 / 100 * 50 = 30 games", "20 games, Sir: 50 minus 50 times 60 divided by 100."),
            ("The tank holds 50 litres and is at 20 percent. How much is left?", "50 * 20 / 100 = 10 litres", "10 litres, Sir: 50 times 20 divided by 100."),
            ("Of my 90 songs 30 percent are left. How many are left?", "90 * 30 / 100 = 27 songs", "27 songs, Sir: 90 times 30 divided by 100."),
            ("My book has 420 pages and I'm at 35 percent. How many pages are left?", "420 - 420 * 35 / 100 = 273 pages", "273 pages, Sir: 420 minus 420 times 35 divided by 100."),
            ("A cake has 12 pieces and we ate a quarter. How many did we eat?", "12 / 4 = 3 pieces", "3 pieces, Sir: 12 divided by 4."),
        ] {
            assert_eq!(told(story, reply).as_deref(), Some(want), "{story}");
        }
        assert_eq!(told("One litre of paint covers 8 square metres. How much paint do I need for a room of 60?", "100 / 8 * 60 = 750 litres").as_deref(), None);
        assert_eq!(told("I read 20 pages an evening. How long do I need for 120 pages?", "120 / 20 * 60 = 360"), None, "sixty out of the air");
        assert_eq!(told("My battery lasts 10 hours and is at 40 percent. How many hours do I have left?", "40 - 40 * 10 / 100 = 36 hours"), None, "a part of the percentage");
        for (story, reply, starts) in [
            ("I have 20 euros and spend 20 percent of it. What is left?", "20 - 20 * 20 / 100 = 16 euros", "16 euros, Sir"),
            ("I have 20 euros and a ride costs 3. How many rides can I take before the money is gone?", "20 / 3 = 6 rides", "6 rides, Sir"),
            ("A bike costs 150 euros and I save 20 a week. How many weeks until I can afford it?", "150 / 20 = 7.5 weeks", "8 weeks, Sir"),
            ("A pack has 10 sausages. We are 3 and everyone eats 2. How many packs do we need?", "3 * 2 / 10 = 0.6 packs", "1"),
        ] {
            let line = told(story, reply);
            assert!(line.as_deref().is_some_and(|line| line.starts_with(starts)), "{story}: {line:?}");
        }
        let packs = "Eine Packung hat 8 Würstchen und wir sind 20 Leute. Jeder isst 2. Wie viele Packungen brauchen wir?";
        assert_eq!((told(packs, "8 / 20 * 2 = 0.8 packs"), told(packs, "20 * 2 / 8 = 5 packs").as_deref()), (None, Some("5, Sir: 20 times 2 divided by 8.")));
        // (More people, less time; more people, a smaller share.)
        for (story, sum, by_rule) in [
            ("3 people need 6 hours to paint a flat. How long do 2 people need?", "6 / 3 * 2", Some("6 * 3 / 2")),
            ("A bag of food lasts 3 cats 8 days. How long does it last 4 cats?", "8 / 3 * 4", Some("8 * 3 / 4")),
            ("With 4 people each of us pays 30 euros. What does each of us pay with 6 people?", "30 / 4 * 6", Some("30 * 4 / 6")),
            ("A team of 3 needs 8 hours for a job. How long would 4 people need?", "8 / 3 * 4", Some("8 * 3 / 4")),
            ("My barber needs 90 minutes for 3 people. How long does he need for 5 people?", "90 / 5 * 3", Some("90 * 5 / 3")),
            ("Each of our 4 people pays 30 euros. How much do 6 people pay?", "30 / 4 * 6", None),
            ("The film has 120 minutes and 3 parts. How long are 2 parts?", "120 / 3 * 2", None),
        ] {
            let asked = asked(story).unwrap();
            assert_eq!(asked.in_proportion(sum, ASKS.find_iter(&asked.question).last().unwrap().start()).as_deref(), by_rule, "{story}");
        }
        assert!(asked("I have 50 pounds and 20 euros. How much do I have in total?").is_none());
        let grammar = asked(games).unwrap().grammar();
        assert!(grammar.contains("\"12.50\"") && grammar.contains("\"50\"") && !grammar.contains("\"37\""), "{grammar}");
    }

    /// `JAI_LIVE_LLM=http://127.0.0.1:<port>`: every story of the list against a running engine.
    #[tokio::test]
    #[ignore = "needs a running language engine: JAI_LIVE_LLM"]
    async fn stories_worked_out_live() {
        let url = std::env::var("JAI_LIVE_LLM").expect("JAI_LIVE_LLM");
        let client = reqwest::Client::new();
        let (mut right, mut wrong, mut none, mut false_sums, mut ms) = (0, 0, 0, 0, 0);
        // (`JAI_STORIES`: another list; `JAI_SUMS`: other examples, to try them out.)
        let read = |name: &str| std::env::var(name).ok().map(|path| std::fs::read_to_string(path).expect("a readable file"));
        let (stories, examples) = (read("JAI_STORIES"), read("JAI_SUMS"));
        for line in stories.as_deref().unwrap_or(include_str!("../tests/fixtures/word_sums.tsv")).lines() {
            let (story, want) = line.split_once('\t').expect("a story and its number");
            let Some(asked) = asked(story).filter(|asked| asked.plain) else {
                none += usize::from(want != "none");
                continue;
            };
            let mut body = request(&asked.question);
            body["grammar"] = json!(asked.grammar());
            if let Some(examples) = &examples {
                body["messages"][0]["content"] = json!(examples);
            }
            let started = std::time::Instant::now();
            let ask = |body: Value| {
                let request = client.post(format!("{url}/v1/chat/completions")).json(&body);
                async move { request.send().await.unwrap().json::<Value>().await.unwrap()["choices"][0]["message"]["content"].as_str().unwrap_or_default().to_string() }
            };
            let mut reply = ask(body.clone()).await;
            let mut said = asked.read(&reply);
            if let Some(again) = asked.again(body, &reply).filter(|_| said.is_none()) {
                reply = format!("{reply}, then {}", ask(again).await);
                said = asked.read_again(reply.rsplit(", then ").next().unwrap());
            }
            ms += started.elapsed().as_millis();
            // ("2 hours and 5 minutes" is 125 or 2.08, "80 cents" 80 or 0.80.)
            let got = said.as_ref().map(|line| line.replace("Minus ", "-").replace("A loss of ", "-").split(", Sir").next().unwrap_or_default().replace(',', ""));
            let got = got.map(|line| {
                let n: Vec<f64> = line.split(|c: char| !c.is_ascii_digit() && !matches!(c, '.' | '-')).filter_map(|n| n.parse().ok()).collect();
                let small = n.get(1).copied().unwrap_or(0.);
                match n.first() {
                    Some(big) if line.contains(" hour") || line.contains(" second") => vec![big + small / 60., big * 60. + small, *big],
                    Some(cents) if line.ends_with(" cents") => vec![*cents, cents / 100.],
                    _ => n,
                }
            });
            match (got, want.parse::<f64>()) {
                (Some(got), Ok(want)) if got.iter().any(|got| (got - want).abs() < 0.051 + want.abs() * 0.002) => right += 1,
                (Some(_), Err(_)) => {
                    false_sums += 1;
                    println!("NO SUM  {story} => {reply}");
                }
                (Some(_), Ok(_)) => {
                    wrong += 1;
                    println!("WRONG   {want} | {story} => {reply}");
                }
                (None, Ok(_)) => {
                    none += 1;
                    println!("passed  {want} | {story} => {reply}");
                }
                (None, Err(_)) => {}
            }
        }
        println!("{right} right, {wrong} wrong, {none} left to the conversation, {false_sums} sums where none was asked; {ms} ms in all");
    }
}
