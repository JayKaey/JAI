//! Seven small everyday helpers (2026-12-10), phrase-only behind the kit's door (`kit::command`,
//! tool `quick_helper`), offline and with no model: a coin, dice and random picks; date maths
//! ("what day is 100 days from now"); the programmer's calculator (hex, binary, subnets); text
//! tools on the clipboard (Base64, SHA-256, UUID, JSON, case, sort, word count); a strong
//! password (to the clipboard, never spoken or logged); splitting a bill with a tip; the golden
//! hour and the moon's phase. What `calc` and the sun's own order already answer (days until,
//! the weekday of a date, GiB to MB, sunrise and sunset) stays theirs.

use crate::kit::say;
use chrono::{Duration, Local, Months, NaiveDate, NaiveTime, Utc};
use regex::Regex;
use serde_json::{json, Value};
use std::sync::LazyLock;

pub const TOOL: &str = "quick_helper";

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("quick helper pattern")
}

/// A number in digits or in words, English and German.
const N: &str = r"\d+|[a-zäöüß]+";

fn num(word: &str) -> Option<u32> {
    if let Ok(n) = word.parse() {
        return Some(n);
    }
    Some(match word {
        "a" | "an" | "one" | "ein" | "eine" | "einen" | "einem" | "eins" => 1,
        "two" | "zwei" => 2,
        "three" | "drei" => 3,
        "four" | "vier" => 4,
        "five" | "fünf" | "fuenf" => 5,
        "six" | "sechs" => 6,
        "seven" | "sieben" => 7,
        "eight" | "acht" => 8,
        "nine" | "neun" => 9,
        "ten" | "zehn" => 10,
        "eleven" | "elf" => 11,
        "twelve" | "zwölf" | "zwoelf" => 12,
        "fifteen" | "fünfzehn" => 15,
        "twenty" | "zwanzig" => 20,
        "thirty" | "dreißig" => 30,
        "forty" | "vierzig" => 40,
        "fifty" | "fünfzig" => 50,
        "sixty" | "sechzig" => 60,
        "hundred" | "hundert" => 100,
        _ => return None,
    })
}

/// A uniform number below `n` (n > 0) from the operating system's randomness.
fn below(n: u64) -> Result<u64, String> {
    use ring::rand::{SecureRandom, SystemRandom};
    let limit = u64::MAX - u64::MAX % n;
    loop {
        let mut bytes = [0u8; 8];
        SystemRandom::new().fill(&mut bytes).map_err(|_| "The system's randomness did not answer, Sir.".to_string())?;
        let x = u64::from_le_bytes(bytes);
        if x < limit {
            return Ok(x % n);
        }
    }
}

fn reply(line: String) -> Result<String, String> {
    Ok(say(&line, &line))
}

// ------------------------------------------------------------ coin, dice, random picks ----

static COIN: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:(?:flip|toss)\s+(?:me\s+)?a\s+coin(?:\s+for\s+me)?|heads\s+or\s+tails|coin\s+(?:flip|toss)|kopf\s+oder\s+zahl|m[üu]e?nzwurf|(?:wirf|werf)\s+(?:mir\s+|für\s+mich\s+)?eine\s+m(?:ü|ue)nze)$")
});
static DICE_EN: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(r"^(?:roll|throw)\s+(?:me\s+)?(?:(?:a|an|the)\s+)?(?:(?P<n>{N})\s+)?(?:(?P<k>\d*)d(?P<sides>\d+)|dice|dies?)(?:\s+for\s+me)?$"))
});
static DICE_DE: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(r"^(?P<v>würfle|wuerfle|würfel|wirf|werf)(?P<rest>\s+(?:mit\s+)?(?:(?P<n>{N})\s+)?(?:(?:würfel|wuerfel)n?|w(?P<sides>\d+)))?$"))
});
static PICK: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(r"^(?:(?:pick|choose|give\s+me|gimme|name|gib\s+mir|nenn\s+mir|nimm)\s+(?:me\s+)?(?:a\s+|eine\s+)?)?(?:random\s+|zufällige\s+|zufalls)?(?:number|zahl)\s+(?:between|from|zwischen|von)\s+(?P<a>{N})\s+(?:and|to|und|bis)\s+(?P<b>{N})$|^(?:zufallszahl|random\s+number)\s+(?:between|from|zwischen|von)\s+(?P<c>{N})\s+(?:and|to|und|bis)\s+(?P<d>{N})$"))
});
static CHOOSE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:choose|pick|decide|select|wähle|waehle|entscheide(?:\s+dich)?)\s+(?:one\s+|eins\s+)?(?:between|from|of|zwischen|aus)\s+"));
static OPTIONS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:between|from|of|zwischen|aus)\s+(.+?)[.!?]*$"));
static SPLIT_OPTIONS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\s*,\s*(?:(?:and|or|und|oder)\s+)?|\s+(?:and|or|und|oder)\s+"));

fn dice_command(s: &str) -> Option<Value> {
    let (count, sides) = if let Some(c) = DICE_EN.captures(s) {
        let k = c.name("k").and_then(|k| k.as_str().parse::<u32>().ok());
        let n = c.name("n").and_then(|n| num(n.as_str()));
        if c.name("n").is_some() && n.is_none() && k.is_none() {
            return None;
        }
        (k.or(n).unwrap_or(1), c.name("sides").and_then(|m| m.as_str().parse().ok()).unwrap_or(6))
    } else if let Some(c) = DICE_DE.captures(s) {
        if c.name("rest").is_none() && matches!(&c["v"], "wirf" | "werf") {
            return None;
        }
        let n = c.name("n").map_or(Some(1), |n| num(n.as_str()))?;
        (n, c.name("sides").and_then(|m| m.as_str().parse().ok()).unwrap_or(6))
    } else {
        return None;
    };
    ((1..=20).contains(&count) && (2..=1000).contains(&sides)).then(|| json!({ "action": "dice", "count": count, "sides": sides }))
}

fn pick_command(s: &str) -> Option<Value> {
    let c = PICK.captures(s)?;
    let (a, b) = (c.name("a").or(c.name("c"))?, c.name("b").or(c.name("d"))?);
    let (a, b) = (num(a.as_str())?, num(b.as_str())?);
    Some(json!({ "action": "pick", "lo": a.min(b), "hi": a.max(b) }))
}

fn choose_command(s: &str, original: &str) -> Option<Value> {
    if !CHOOSE.is_match(s) {
        return None;
    }
    let list = OPTIONS.captures(original.trim())?.get(1)?.as_str().to_string();
    let options: Vec<&str> = SPLIT_OPTIONS.split(&list).map(str::trim).filter(|o| !o.is_empty()).collect();
    ((2..=20).contains(&options.len())).then(|| json!({ "action": "choose", "options": options }))
}

fn coin() -> Result<String, String> {
    reply(if below(2)? == 0 { "Heads, Sir." } else { "Tails, Sir." }.to_string())
}

fn dice(args: &Value) -> Result<String, String> {
    let (count, sides) = (args["count"].as_u64().unwrap_or(1).clamp(1, 20), args["sides"].as_u64().unwrap_or(6).clamp(2, 1000));
    let rolls = (0..count).map(|_| below(sides).map(|r| r + 1)).collect::<Result<Vec<_>, _>>()?;
    reply(match rolls[..] {
        [one] => format!("A {one}, Sir."),
        _ => {
            let words: Vec<String> = rolls.iter().map(u64::to_string).collect();
            let (last, head) = words.split_last().expect("at least one roll");
            format!("{} and {last}: {} in all, Sir.", head.join(", "), rolls.iter().sum::<u64>())
        }
    })
}

fn pick(args: &Value) -> Result<String, String> {
    let (lo, hi) = (args["lo"].as_i64().unwrap_or(1), args["hi"].as_i64().unwrap_or(100));
    let width = u64::try_from(hi.checked_sub(lo).ok_or("That range is too wide, Sir.")?).map_err(|_| "That range is the wrong way round, Sir.")? + 1;
    reply(format!("{}, Sir.", lo + below(width)? as i64))
}

fn choose(args: &Value) -> Result<String, String> {
    let options: Vec<&str> = args["options"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    if options.len() < 2 {
        return Err("Give me at least two things to choose between, Sir.".into());
    }
    reply(format!("{}, Sir.", options[below(options.len() as u64)? as usize]))
}

// ----------------------------------------------------------------------------- date maths ----

const UNIT: &str = r"(?:days?|weeks?|months?|years?|tage?n?|wochen?|monate?n?|jahre?n?)";
static DATE_Q: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:(?:what|which)\s+(?:day|date|weekday)(?:\s+of\s+the\s+week)?|(?:whats|what\s+is)\s+the\s+date|(?:welcher|welches)\s+(?:tag|datum|wochentag))(?:\s+(?:is\s+it|was\s+it|will\s+it\s+be|ist\s+es|war\s+es|wird\s+es|is|was|will|ist|war|wird))?\s+(.+)$")
});
static DATE_OFFSET: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^(?:(?P<pre>in|vor)\s+)?(?P<n>{N})\s+(?P<u>{UNIT})(?:\s+(?P<tail>.+))?$")));
static DATE_ADD: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(r"^(?P<op>add|plus|subtract|minus|addiere|zähle|zaehle|subtrahiere|ziehe?)\s+(?P<n>{N})\s+(?P<u>{UNIT})\s+(?P<prep>to|onto|from|zu|zum|auf|von|vom)\s+(?P<base>.+)$"))
});

fn unit_of(word: &str) -> &'static str {
    if word.starts_with("day") || word.starts_with("tag") {
        "day"
    } else if word.starts_with("week") || word.starts_with("woche") {
        "week"
    } else if word.starts_with("month") || word.starts_with("monat") {
        "month"
    } else {
        "year"
    }
}

/// The base of a date sum as arguments: "today" or the date it names (None: it names none).
fn base_of(phrase: &str, today: NaiveDate) -> Option<String> {
    if matches!(phrase.trim(), "now" | "today" | "heute" | "jetzt") {
        return Some("today".into());
    }
    crate::calc::parse_date(phrase, today, None).map(|(d, _)| d.to_string())
}

fn date_command(s: &str, today: NaiveDate) -> Option<Value> {
    let (n, unit, base, back) = if let Some(c) = DATE_ADD.captures(s) {
        let subtract = c["op"].starts_with("sub") || matches!(&c["op"], "minus" | "ziehe" | "ziehen");
        if subtract != matches!(&c["prep"], "from" | "von" | "vom") {
            return None;
        }
        (num(&c["n"])?, unit_of(&c["u"]), base_of(&c["base"], today)?, subtract)
    } else {
        let c = DATE_OFFSET.captures(DATE_Q.captures(s)?.get(1)?.as_str())?;
        let (n, unit) = (num(&c["n"])?, unit_of(&c["u"]));
        let (pre, tail) = (c.name("pre").map(|m| m.as_str()), c.name("tail").map(|m| m.as_str()));
        match (pre, tail) {
            (Some("in"), None) => (n, unit, "today".into(), false),
            (Some("vor"), None) => (n, unit, "today".into(), true),
            (_, Some("from" | "from now" | "from today" | "ab" | "ab heute" | "ab jetzt")) => (n, unit, "today".into(), false),
            (_, Some("ago")) => (n, unit, "today".into(), true),
            (None, Some(t)) => {
                let (rest, back) = match t.split_once(' ')? {
                    ("from" | "after" | "nach" | "ab", rest) => (rest, false),
                    ("before" | "vor", rest) => (rest, true),
                    _ => return None,
                };
                (n, unit, base_of(rest, today)?, back)
            }
            _ => return None,
        }
    };
    (n <= 100_000).then(|| json!({ "action": "date", "n": if back { -(n as i64) } else { n as i64 }, "unit": unit, "base": base }))
}

fn shift(base: NaiveDate, n: i64, unit: &str) -> Option<NaiveDate> {
    let months = |m: i64| if m >= 0 { base.checked_add_months(Months::new(m as u32)) } else { base.checked_sub_months(Months::new(m.unsigned_abs() as u32)) };
    match unit {
        "day" => base.checked_add_signed(Duration::try_days(n)?),
        "week" => base.checked_add_signed(Duration::try_weeks(n)?),
        "month" => months(n),
        _ => months(n.checked_mul(12)?),
    }
}

fn date(args: &Value) -> Result<String, String> {
    let today = Local::now().date_naive();
    let base = match args["base"].as_str().unwrap_or("today") {
        "today" => today,
        iso => iso.parse::<NaiveDate>().map_err(|_| "I can't read that date, Sir.")?,
    };
    let (n, unit) = (args["n"].as_i64().unwrap_or(0), args["unit"].as_str().unwrap_or("day"));
    let found = shift(base, n, unit).ok_or("That lies beyond the calendar, Sir.")?;
    let amount = format!("{} {unit}{}", n.abs(), if n.abs() == 1 { "" } else { "s" });
    let when = found.format("%A, %-d %B %Y");
    reply(match (base == today, n >= 0) {
        (true, true) => format!("{amount} from now is {when}, Sir."),
        (true, false) => format!("{amount} ago was {when}, Sir."),
        (false, forward) => format!("{amount} {} {} is {when}, Sir.", if forward { "after" } else { "before" }, base.format("%-d %B %Y")),
    })
}

// -------------------------------------------------------------- the programmer's calculator ----

static BASE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:(?:what|whats|what\s+is|convert|show\s+me|wie\s+viel\s+ist|was\s+ist|rechne|wandle)\s+)*(?P<v>0x[0-9a-f]+|0b[01]+|0o[0-7]+|\d+)\s+(?:in|to|as|into|nach|zu|ins)\s+(?P<b>hexadecimal|hexadezimal|hex|binary|binär|binaer|bin|octal|oktal|oct|decimal|dezimal|dec)(?:\s+um)?$|^(?P<w>\d+)\s+(?P<b2>binär|binaer|hexadezimal)$")
});
static SUBNET: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:(?:what|whats|what\s+is|calculate|show|give\s+me|berechne|zeig)\s+(?:me\s+)?(?:the\s+)?)?(?:subnet|subnetz|netmask|cidr|network)(?:\s+(?:info|details|calculation|for|of|von|für|fuer|zu|rechner))*\s+(?P<ip>\d{1,3}(?:\.\d{1,3}){3})\s*(?:slash\s+|\s)\s*(?P<p>\d{1,2})$")
});

fn base_command(s: &str) -> Option<Value> {
    let c = BASE.captures(s)?;
    let word = c.name("b").or(c.name("b2"))?.as_str();
    let to = match word {
        "hex" | "hexadecimal" | "hexadezimal" => 16,
        "binary" | "binär" | "binaer" | "bin" => 2,
        "octal" | "oktal" | "oct" => 8,
        _ => 10,
    };
    let v = c.name("v").or(c.name("w"))?.as_str();
    let (digits, from) = match v.get(..2) {
        Some("0x") => (&v[2..], 16),
        Some("0b") => (&v[2..], 2),
        Some("0o") => (&v[2..], 8),
        _ => (v, 10),
    };
    let value = u64::from_str_radix(digits, from).ok()?;
    Some(json!({ "action": "base", "value": value, "from": from, "to": to }))
}

fn base(args: &Value) -> Result<String, String> {
    let (value, from, to) = (args["value"].as_u64().ok_or("No number, Sir.")?, args["from"].as_u64().unwrap_or(10), args["to"].as_u64().unwrap_or(10));
    let show = |v: u64, base: u64| match base {
        16 => format!("0x{v:x}"),
        2 => format!("0b{v:b}"),
        8 => format!("0o{v:o}"),
        _ => v.to_string(),
    };
    let name = match to {
        16 => "hexadecimal",
        2 => "binary",
        8 => "octal",
        _ => "decimal",
    };
    reply(format!("{} is {} in {name}, Sir.", show(value, from), show(value, to)))
}

fn subnet_command(s: &str) -> Option<Value> {
    let c = SUBNET.captures(s)?;
    let ip: Vec<u8> = c["ip"].split('.').map(|o| o.parse().ok()).collect::<Option<_>>()?;
    let prefix: u8 = c["p"].parse().ok().filter(|p| *p <= 32)?;
    Some(json!({ "action": "subnet", "ip": format!("{}.{}.{}.{}", ip[0], ip[1], ip[2], ip[3]), "prefix": prefix }))
}

fn dotted(v: u32) -> String {
    let b = v.to_be_bytes();
    format!("{}.{}.{}.{}", b[0], b[1], b[2], b[3])
}

/// Network, broadcast, host range and count of an IPv4 network (a /31 holds two hosts, a /32 one).
fn subnet_line(ip: u32, prefix: u8) -> String {
    let mask = if prefix == 0 { 0 } else { u32::MAX << (32 - prefix) };
    let (net, bcast) = (ip & mask, ip | !mask);
    let (first, last, hosts) = match prefix {
        32 => (net, net, 1u64),
        31 => (net, bcast, 2),
        _ => (net + 1, bcast - 1, (1u64 << (32 - prefix)) - 2),
    };
    format!(
        "{}/{prefix}: network {}, broadcast {}, hosts {} to {}, {hosts} usable, mask {}, Sir.",
        dotted(net),
        dotted(net),
        dotted(bcast),
        dotted(first),
        dotted(last),
        dotted(mask)
    )
}

fn subnet(args: &Value) -> Result<String, String> {
    let ip: std::net::Ipv4Addr = args["ip"].as_str().unwrap_or("").parse().map_err(|_| "That is no IPv4 address, Sir.")?;
    reply(subnet_line(u32::from(ip), args["prefix"].as_u64().unwrap_or(24).min(32) as u8))
}

// ----------------------------------------------------------------------- clipboard text tools ----

const CLIP: &str = r"(?:(?:the|my|your|meine[rn]?|die|der|dem)\s+)?(?:clipboard|zwischenablage)";
const B64: &str = r"base\s?64";
const HASH: &str = r"(?:sha[\s-]?256|hash|sha)";

/// (op, pattern): each order on the clipboard's text.
static CLIP_ORDERS: LazyLock<Vec<(&'static str, Regex)>> = LazyLock::new(|| {
    let build = |p: &str| re(&p.replace("CLIP", CLIP).replace("B64", B64).replace("HASH", HASH));
    vec![
        ("base64_encode", build(r"^(?:B64\s+(?:encode|kodiere)\s+CLIP|(?:encode|convert|kodiere|wandle)\s+CLIP\s+(?:as|to|in|into|als|nach)\s+B64(?:\s+um)?)$")),
        ("base64_decode", build(r"^(?:B64\s+(?:decode|dekodiere)\s+CLIP|(?:decode|dekodiere)\s+CLIP(?:\s+(?:from|as|von|aus)\s+B64)?|convert\s+CLIP\s+from\s+B64)$")),
        ("sha256", build(r"^(?:(?:make|get|compute|calculate|give\s+me|berechne|erzeuge)\s+)?(?:(?:a|the|den)\s+)?HASH(?:\s+hash)?(?:\s+(?:of|from|for|von))?\s+CLIP$")),
        ("uuid", build(r"^(?:(?:make|generate|create|give|get|gib|erzeuge|erstelle|generiere)(?:\s+me|\s+mir)?\s+(?:a\s+|an\s+|ein\s+|eine\s+)?(?:new\s+|random\s+|neue\s+)?|(?:new|neue)\s+)(?:uuid|guid)$")),
        ("json", build(r"^(?:pretty[\s-]?print|prettify|format|beautify|indent|verschönere|formatiere)\s+(?:the\s+|die\s+)?(?:json\s+(?:in|on|from|aus|in)\s+)?CLIP(?:\s+(?:as\s+)?json)?$")),
        ("sort", build(r"^(?:sort|sortiere)\s+(?:the\s+)?(?:(?:lines|zeilen)\s+(?:in|of|von|in)\s+|die\s+zeilen\s+(?:in|von)\s+)?CLIP(?:\s+lines)?(?:\s+(?:alphabetically|alphabetisch))?$")),
        ("count", build(r"^(?:(?:count|zähle)\s+(?:the\s+|die\s+)?(?:words|wörter|woerter)\s+(?:in|of|von)|how\s+many\s+words\s+(?:are\s+)?(?:in|on)|word\s+count\s+(?:of|for|in)|wie\s+viele\s+(?:wörter|woerter)\s+(?:sind\s+|stehen\s+)?(?:in|auf))\s+CLIP$|^(?:count\s+)?CLIP\s+(?:word\s+count|words)$")),
    ]
});
static CASE_A: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(r"^(?:make|convert|change|set|turn|mach|mache|wandle|setze)\s+{CLIP}\s+(?:to\s+|into\s+|in\s+|zu\s+)?(?P<c>upper\s?case|lower\s?case|title\s?case|all\s+caps|capital\s+letters|großbuchstaben|grossbuchstaben|kleinbuchstaben)$"))
});
static CASE_B: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^(?P<c>uppercase|lowercase|title\s?case|capitalize)\s+{CLIP}$")));

fn clip_command(s: &str) -> Option<Value> {
    let op = CLIP_ORDERS.iter().find(|(_, r)| r.is_match(s)).map(|(op, _)| *op).or_else(|| {
        let word = CASE_A.captures(s).or_else(|| CASE_B.captures(s))?.name("c")?.as_str().to_string();
        Some(if word.contains("upper") || word.contains("caps") || word.contains("capital") || word.contains("groß") || word.contains("gross") {
            "upper"
        } else if word.contains("lower") || word.contains("klein") {
            "lower"
        } else {
            "title"
        })
    })?;
    Some(json!({ "action": "clip", "op": op }))
}

fn title_case(text: &str) -> String {
    let mut start = true;
    text.chars()
        .map(|c| {
            let out = if start { c.to_uppercase().collect::<String>() } else { c.to_lowercase().collect() };
            start = c.is_whitespace();
            out
        })
        .collect()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// An op on the clipboard's text: what goes back on the clipboard (None: nothing) and the one
/// line he says, which never holds the text itself.
fn transform(op: &str, text: &str) -> Result<(Option<String>, String), String> {
    use base64::Engine;
    use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD};
    if text.trim().is_empty() {
        return Err("The clipboard is empty, Sir.".into());
    }
    let done = |text: String, line: &str| Ok((Some(text), line.to_string()));
    match op {
        "base64_encode" => done(STANDARD.encode(text), "Encoded as Base64, Sir. It's on the clipboard."),
        "base64_decode" => {
            let raw = text.trim();
            let bytes = STANDARD.decode(raw).or_else(|_| STANDARD_NO_PAD.decode(raw)).map_err(|_| "That isn't valid Base64, Sir.")?;
            done(String::from_utf8(bytes).map_err(|_| "It decodes to something that isn't text, Sir.")?, "Decoded, Sir. It's on the clipboard.")
        }
        "sha256" => done(hex(ring::digest::digest(&ring::digest::SHA256, text.as_bytes()).as_ref()), "The SHA-256 is on the clipboard, Sir."),
        "json" => {
            let value: Value = serde_json::from_str(text).map_err(|e| format!("That isn't valid JSON, Sir: {e}."))?;
            done(serde_json::to_string_pretty(&value).map_err(|e| e.to_string())?, "JSON tidied, Sir. It's on the clipboard.")
        }
        "upper" => done(text.to_uppercase(), "Upper case, Sir. It's on the clipboard."),
        "lower" => done(text.to_lowercase(), "Lower case, Sir. It's on the clipboard."),
        "title" => done(title_case(text), "Title case, Sir. It's on the clipboard."),
        "sort" => {
            let mut lines: Vec<&str> = text.lines().collect();
            lines.sort_by_key(|l| l.to_lowercase());
            done(lines.join("\n"), &format!("Sorted {} lines, Sir. They're on the clipboard.", lines.len()))
        }
        "count" => {
            let (words, lines, chars) = (text.split_whitespace().count(), text.lines().count(), text.chars().count());
            Ok((None, format!("{words} word{}, {lines} line{} and {chars} characters, Sir.", if words == 1 { "" } else { "s" }, if lines == 1 { "" } else { "s" })))
        }
        other => Err(format!("I have no clipboard tool called {other}, Sir.")),
    }
}

async fn clip(args: &Value) -> Result<String, String> {
    let op = args["op"].as_str().unwrap_or("");
    let text = if op == "uuid" { String::new() } else { crate::clipboard::read().await? };
    let (back, line) = if op == "uuid" { (Some(uuid::Uuid::new_v4().to_string()), "A new UUID is on the clipboard, Sir.".to_string()) } else { transform(op, &text)? };
    if let Some(back) = back {
        if crate::platform::hands_off() {
            return Err("The clipboard is left alone in a test session.".into());
        }
        crate::clipboard::write(&back).await?;
    }
    reply(line)
}

// ------------------------------------------------------------------------------ password ----

static PASSWORD: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:(?:make|generate|create|give|get|gib|erstelle|erzeuge|generiere|mach|mache|i\s+need|ich\s+brauche)(?:\s+me|\s+mir)?\s+)?(?:a\s+|an\s+|ein\s+|eine\s+|einen\s+)?(?:(?:new|strong|secure|random|long|neues|sicheres|starkes|zufälliges|langes)\s+)*(?:(?P<a>\d+)[\s-]*(?:characters?|chars?|zeichen)\s+)?(?:password|passwort|kennwort)(?:\s+(?:with|of|mit)\s+(?P<b>\d+)\s*(?:characters?|chars?|zeichen|stellen))?$")
});

fn password_command(s: &str) -> Option<Value> {
    let c = PASSWORD.captures(s)?;
    // (A bare "password" is no order.)
    (s.split_whitespace().count() > 1).then(|| json!({ "action": "password", "length": c.name("a").or(c.name("b")).and_then(|m| m.as_str().parse::<u32>().ok()).unwrap_or(20).clamp(8, 128) }))
}

/// A password with at least one letter of each case, a digit and a symbol.
fn make_password(length: usize) -> Result<String, String> {
    const SETS: [&str; 4] = ["abcdefghijklmnopqrstuvwxyz", "ABCDEFGHIJKLMNOPQRSTUVWXYZ", "0123456789", "!@#$%^&*-_=+?"];
    let all: Vec<char> = SETS.concat().chars().collect();
    loop {
        let candidate = (0..length).map(|_| below(all.len() as u64).map(|i| all[i as usize])).collect::<Result<String, _>>()?;
        if SETS.iter().all(|set| candidate.chars().any(|c| set.contains(c))) {
            return Ok(candidate);
        }
    }
}

async fn password(args: &Value) -> Result<String, String> {
    let length = args["length"].as_u64().unwrap_or(20).clamp(8, 128) as usize;
    let secret = make_password(length)?;
    if crate::platform::hands_off() {
        return Err("The clipboard is left alone in a test session.".into());
    }
    // (To the clipboard only: neither said nor shown nor logged.)
    crate::clipboard::write(&secret).await?;
    reply(format!("A new {length}-character password is on the clipboard, Sir. I haven't shown it or kept it."))
}

// ------------------------------------------------------------------------------ bill split ----

static SPLIT: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        r"^(?:(?:hey\s+)?(?:jai|jay)\s*,?\s*)?(?:please\s+|bitte\s+)?(?:split|share|teile|teil|verteile)\s+(?:the\s+bill\s+(?:of\s+|for\s+)?|die\s+rechnung\s+(?:von\s+|über\s+)?)?(?P<sym>[€$£])?(?P<amt>\d+(?:[.,]\d{{1,2}})?)\s*(?P<cur>[€$£]|[a-zäöü]+)?\s+(?:(?:between|among|by|durch|auf|zwischen)\s+(?P<n>{N})(?:\s+(?:people|persons|ways|leute|personen))?|(?P<n2>{N})\s+(?:ways|mal))(?:\s+(?:with|plus|and|including|mit|und|inklusive)\s+(?:a\s+|ein\s+)?(?P<tip>\d+(?:[.,]\d+)?)\s*(?:%|percent|prozent)(?:\s+(?:tip|trinkgeld))?)?[.!?]*$"
    ))
});

fn split_command(original: &str) -> Option<Value> {
    let lower = original.trim().to_lowercase();
    let c = SPLIT.captures(&lower)?;
    let money = |t: &str| t.replace(',', ".").parse::<f64>().ok();
    let people = num(c.name("n").or(c.name("n2"))?.as_str()).filter(|p| (1..=1000).contains(p))?;
    let cur = c.name("sym").or(c.name("cur")).map_or("", |m| m.as_str());
    // ("between" or "by" is never a currency.)
    let cur = if matches!(cur, "between" | "among" | "by" | "durch" | "auf" | "zwischen") { "" } else { cur };
    Some(json!({
        "action": "split",
        "amount_cents": (money(&c["amt"])? * 100.0).round() as i64,
        "people": people,
        "tip": c.name("tip").and_then(|t| money(t.as_str())).unwrap_or(0.0),
        "currency": cur,
    }))
}

fn money_text(cents: i64, cur: &str) -> String {
    let n = format!("{}.{:02}", cents / 100, cents % 100);
    match cur {
        "" => n,
        "€" | "$" | "£" => format!("{cur}{n}"),
        word => format!("{n} {word}"),
    }
}

fn split(args: &Value) -> Result<String, String> {
    let (cents, people, tip, cur) = (args["amount_cents"].as_i64().unwrap_or(0), args["people"].as_i64().unwrap_or(1).max(1), args["tip"].as_f64().unwrap_or(0.0), args["currency"].as_str().unwrap_or(""));
    let total = (cents as f64 * (1.0 + tip / 100.0)).round() as i64;
    // shortcut: each share is rounded to the cent, so the shares can differ from the total by a cent or two; settle that at the table.
    let each = (total as f64 / people as f64).round() as i64;
    reply(if tip > 0.0 {
        format!("{} each, Sir: {} in all with the {tip}% tip.", money_text(each, cur), money_text(total, cur))
    } else {
        format!("{} each, Sir.", money_text(each, cur))
    })
}

// ------------------------------------------------------------------------ sun and the moon ----

static GOLDEN: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:(?:when|what\s+time)\s+(?:is|does|will|s)\s+(?:the\s+)?golden\s+hour(?:\s+(?:start|begin))?|(?:whats|what\s+is)\s+(?:the\s+)?golden\s+hour|golden\s+hour|wann\s+ist\s+(?:die\s+)?goldene\s+stunde|goldene\s+stunde)(?:\s+(?P<d>today|tonight|tomorrow|heute|morgen))?$")
});
static MOON: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:(?:what\s+is|whats|show\s+me|tell\s+me)\s+(?:the\s+)?moon\s?phase|moon\s?phase|what\s+phase\s+is\s+the\s+moon|how\s+full\s+is\s+the\s+moon|(?:wie\s+ist|zeig\s+mir|nenn\s+mir)\s+die\s+mondphase|welche\s+mondphase\s+(?:haben\s+wir|ist\s+es)|mondphase)(?:\s+(?:tonight|today|now|right\s+now|heute(?:\s+nacht|\s+abend)?|jetzt))?$")
});

fn sun_command(s: &str) -> Option<Value> {
    if let Some(c) = GOLDEN.captures(s) {
        let tomorrow = matches!(c.name("d").map(|m| m.as_str()), Some("tomorrow" | "morgen"));
        return Some(json!({ "action": "golden", "day": if tomorrow { "tomorrow" } else { "today" } }));
    }
    MOON.is_match(s).then(|| json!({ "action": "moon" }))
}

type Span = (NaiveTime, NaiveTime);

/// The morning's and the evening's golden hour (the sun between the horizon and six degrees
/// up) on a day at a place, in local time at `offset_min` east of UTC.
#[cfg(test)]
fn golden_hours(lat: f64, lon: f64, day: NaiveDate, offset_min: i32) -> Option<(Span, Span)> {
    use crate::location_engine::sun_times_at;
    let (rise, set) = sun_times_at(lat, lon, day, offset_min, 90.833)?;
    let (up, down) = sun_times_at(lat, lon, day, offset_min, 84.0)?;
    Some(((rise, up), (down, set)))
}

fn golden(args: &Value) -> Result<String, String> {
    use crate::location_engine::sun_by_my_clock_at;
    let Some((lat, lon)) = crate::location_engine::home_coords() else {
        return reply("I don't know where your home is yet, Sir: tell me your address (\"set my home to …\").".into());
    };
    let now = Local::now().naive_local();
    let day_hours = |day: NaiveDate| -> Option<[(Span, bool); 2]> {
        let (rise, set) = sun_by_my_clock_at(lat, lon, day, 90.833)?;
        let (up, down) = sun_by_my_clock_at(lat, lon, day, 84.0)?;
        Some([((rise, up), true), ((down, set), false)])
    };
    let tomorrow = now.date() + Duration::days(1);
    let clock = |t: NaiveTime| t.format("%H:%M").to_string();
    if args["day"] == "tomorrow" {
        return reply(match day_hours(tomorrow) {
            Some([(m, _), (e, _)]) => format!("Tomorrow's golden hours, Sir: {} to {} in the morning, {} to {} in the evening.", clock(m.0), clock(m.1), clock(e.0), clock(e.1)),
            None => "There is no golden hour at your home tomorrow, Sir.".into(),
        });
    }
    let today = day_hours(now.date()).into_iter().flatten().filter(|(span, _)| now.time() < span.1).map(|(span, morning)| (span, if morning { "this morning" } else { "this evening" }));
    let later = day_hours(tomorrow).into_iter().flatten().map(|(span, morning)| (span, if morning { "tomorrow morning" } else { "tomorrow evening" }));
    reply(match today.chain(later).next() {
        Some((span, when)) => format!("The next golden hour is {when}, Sir: {} to {}.", clock(span.0), clock(span.1)),
        None => "There is no golden hour at your home these days, Sir.".into(),
    })
}

/// Days since the last new moon (the mean synodic month from the new moon of 2000-01-06).
fn moon_age(at: chrono::DateTime<Utc>) -> f64 {
    const MONTH: f64 = 29.530_588_853;
    ((at.timestamp() as f64 / 86_400.0 + 2_440_587.5) - 2_451_550.1).rem_euclid(MONTH)
}

fn moon_phase(age: f64) -> (&'static str, u32) {
    const MONTH: f64 = 29.530_588_853;
    let lit = (1.0 - (std::f64::consts::TAU * age / MONTH).cos()) / 2.0;
    let name = match age {
        a if a < 1.85 => "new moon",
        a if a < 5.54 => "waxing crescent",
        a if a < 9.23 => "first quarter",
        a if a < 12.92 => "waxing gibbous",
        a if a < 16.61 => "full moon",
        a if a < 20.30 => "waning gibbous",
        a if a < 23.99 => "last quarter",
        a if a < 27.68 => "waning crescent",
        _ => "new moon",
    };
    (name, (lit * 100.0).round() as u32)
}

fn moon() -> Result<String, String> {
    let age = moon_age(Utc::now());
    let (name, lit) = moon_phase(age);
    let days = age.round() as u32;
    reply(format!("The moon is a {name} tonight, Sir: {lit} percent lit, about {days} day{} into its cycle.", if days == 1 { "" } else { "s" }))
}

// -------------------------------------------------------------------------------- the tool ----

/// An order for one of these helpers: its arguments (`action` says which).
pub fn command(s: &str, original: &str) -> Option<Value> {
    let s = s.trim();
    let today = Local::now().date_naive();
    COIN.is_match(s)
        .then(|| json!({ "action": "coin" }))
        .or_else(|| dice_command(s))
        .or_else(|| pick_command(s))
        .or_else(|| choose_command(s, original))
        .or_else(|| date_command(s, today))
        .or_else(|| base_command(s))
        .or_else(|| subnet_command(s))
        .or_else(|| clip_command(s))
        .or_else(|| password_command(s))
        .or_else(|| split_command(original))
        .or_else(|| sun_command(s))
}

pub async fn run(args: &Value) -> Result<String, String> {
    match args["action"].as_str().unwrap_or("") {
        "coin" => coin(),
        "dice" => dice(args),
        "pick" => pick(args),
        "choose" => choose(args),
        "date" => date(args),
        "base" => base(args),
        "subnet" => subnet(args),
        "clip" => clip(args).await,
        "password" => password(args).await,
        "split" => split(args),
        "golden" => golden(args),
        "moon" => moon(),
        other => Err(format!("I have no quick helper called {other}, Sir.")),
    }
}

/// What only works something out (or reads the clipboard): a question may ask for it, and a
/// silent scripted session may carry it out. The clipboard's writers and the password are not.
pub fn only_looks(args: &Value) -> bool {
    match args["action"].as_str().unwrap_or("") {
        "clip" => args["op"] == "count",
        "password" => false,
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn said(text: &str) -> Option<Value> {
        command(&crate::intents::normalize_phrase(text), text)
    }
    fn action(text: &str) -> String {
        said(text).map_or_else(|| "none".into(), |a| a["action"].as_str().unwrap_or("").to_string())
    }
    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }
    fn first(answer: Result<String, String>) -> String {
        answer.unwrap().lines().next().unwrap().to_string()
    }

    #[test]
    fn number_words_in_two_languages() {
        assert_eq!((num("six"), num("zwölf"), num("42"), num("a"), num("banana")), (Some(6), Some(12), Some(42), Some(1), None));
    }

    #[test]
    fn coin_dice_and_picks_are_understood() {
        for coin in ["flip a coin", "Toss a coin for me", "Heads or tails?", "Wirf eine Münze", "wirf mal eine münze", "Kopf oder Zahl"] {
            assert_eq!(action(coin), "coin", "{coin}");
        }
        let dice = |t: &str| said(t).map(|a| (a["count"].as_u64().unwrap(), a["sides"].as_u64().unwrap()));
        assert_eq!(dice("roll a d20"), Some((1, 20)));
        assert_eq!(dice("Roll two dice"), Some((2, 6)));
        assert_eq!(dice("roll 3d8"), Some((3, 8)));
        assert_eq!(dice("roll a die"), Some((1, 6)));
        assert_eq!(dice("würfle"), Some((1, 6)));
        assert_eq!(dice("würfle zwei Würfel"), Some((2, 6)));
        assert_eq!(dice("wirf einen Würfel"), Some((1, 6)));
        assert_eq!(dice("würfle einen W20"), Some((1, 20)));
        for no in ["wirf", "roll a d1", "roll 99 dice", "roll the credits", "roll up the window"] {
            assert!(said(no).is_none(), "{no}");
        }
        let pick = said("pick a number between 50 and 1").unwrap();
        assert_eq!((pick["lo"].as_i64(), pick["hi"].as_i64()), (Some(1), Some(50)));
        assert_eq!(said("gib mir eine Zahl zwischen 1 und 6").unwrap()["hi"], 6);
        assert_eq!(said("random number between five and ten").unwrap()["lo"], 5);
        assert_eq!(said("Choose between pizza and pasta").unwrap()["options"], json!(["pizza", "pasta"]));
        assert_eq!(said("Pick one of Pizza, Pasta and Sushi.").unwrap()["options"], json!(["Pizza", "Pasta", "Sushi"]));
        assert_eq!(said("wähle zwischen Kino oder Theater").unwrap()["options"], json!(["Kino", "Theater"]));
        assert!(said("pick one of my songs").is_none());
    }

    #[test]
    fn the_dice_stay_inside_their_range() {
        for _ in 0..200 {
            let n: i64 = first(pick(&json!({ "lo": -3, "hi": 3 }))).trim_end_matches(", Sir.").parse().unwrap();
            assert!((-3..=3).contains(&n), "{n}");
        }
        for _ in 0..100 {
            let n: u32 = first(dice(&json!({ "count": 1, "sides": 20 }))).trim_start_matches("A ").trim_end_matches(", Sir.").parse().unwrap();
            assert!((1..=20).contains(&n), "{n}");
        }
        assert!(dice(&json!({ "count": 3, "sides": 6 })).unwrap().contains(" in all, Sir."));
        assert!(matches!(first(coin()).as_str(), "Heads, Sir." | "Tails, Sir."));
        assert!(choose(&json!({ "options": ["a"] })).is_err());
        assert_eq!(first(choose(&json!({ "options": ["x", "x"] }))), "x, Sir.");
        assert!(pick(&json!({ "lo": 9, "hi": 1 })).is_err());
        assert_eq!(first(pick(&json!({ "lo": 7, "hi": 7 }))), "7, Sir.");
    }

    #[test]
    fn date_sums_cross_leap_days_month_ends_and_years() {
        assert_eq!(shift(d(2024, 2, 28), 2, "day"), Some(d(2024, 3, 1)));
        assert_eq!(shift(d(2023, 2, 28), 2, "day"), Some(d(2023, 3, 2)));
        assert_eq!(shift(d(2026, 12, 30), 5, "day"), Some(d(2027, 1, 4)));
        assert_eq!(shift(d(2026, 1, 3), -5, "day"), Some(d(2025, 12, 29)));
        assert_eq!(shift(d(2026, 1, 31), 1, "month"), Some(d(2026, 2, 28)));
        assert_eq!(shift(d(2028, 2, 29), 1, "year"), Some(d(2029, 2, 28)));
        assert_eq!(shift(d(2026, 2, 2), 6, "week"), Some(d(2026, 3, 16)));
        assert_eq!(shift(d(2026, 3, 31), -1, "month"), Some(d(2026, 2, 28)));
        assert_eq!(shift(d(2026, 1, 1), 100_000_000, "year"), None);
    }

    #[test]
    fn date_orders_are_read_in_both_languages() {
        let today = d(2026, 12, 10);
        let got = |t: &str| date_command(&crate::intents::normalize_phrase(t), today).map(|a| (a["n"].as_i64().unwrap(), a["unit"].as_str().unwrap().to_string(), a["base"].as_str().unwrap().to_string()));
        let from_now = |n, u: &str| Some((n, u.to_string(), "today".to_string()));
        assert_eq!(got("what day is 100 days from now"), from_now(100, "day"));
        assert_eq!(got("What day is it in six weeks?"), from_now(6, "week"));
        assert_eq!(got("what date was it 3 days ago"), from_now(-3, "day"));
        assert_eq!(got("what is the date in two months"), from_now(2, "month"));
        assert_eq!(got("welcher Tag ist in 100 Tagen"), from_now(100, "day"));
        assert_eq!(got("welches Datum war vor 2 Wochen"), from_now(-2, "week"));
        assert_eq!(got("add six weeks to 2 February"), Some((6, "week".into(), "2026-02-02".into())));
        assert_eq!(got("subtract 3 days from 1 march 2027"), Some((-3, "day".into(), "2027-03-01".into())));
        assert_eq!(got("addiere 10 Tage zu heute"), from_now(10, "day"));
        assert_eq!(got("what day is 3 weeks after 2026-12-30"), Some((3, "week".into(), "2026-12-30".into())));
        for no in ["add 3 days to my calendar", "add 3 days from 1 march", "what day is 3 march 2027", "how many days until 24 december", "what day is it", "in 100 days"] {
            assert!(got(no).is_none(), "{no}");
        }
    }

    #[test]
    fn what_calc_answers_stays_calcs() {
        let _dock = crate::hud_dock::test_lock();
        for calc in ["what weekday is 3 March 2027", "how many days until 24 December", "what is 1 GiB in MB", "when is sunset", "when is sunrise tomorrow", "wann geht die Sonne unter"] {
            assert!(said(calc).is_none(), "{calc}");
            assert_eq!(crate::phrasings::route(&crate::wake::canon(calc)).map(|(tool, _)| tool).as_deref(), Some("(answer)"), "{calc}");
        }
    }

    #[test]
    fn the_programmers_calculator() {
        let line = |t: &str| first(base(&said(t).unwrap_or_else(|| panic!("{t}"))));
        assert_eq!(line("255 in hex"), "255 is 0xff in hexadecimal, Sir.");
        assert_eq!(line("what is 255 in hex"), "255 is 0xff in hexadecimal, Sir.");
        assert_eq!(line("0xff in decimal"), "0xff is 255 in decimal, Sir.");
        assert_eq!(line("37 in binary"), "37 is 0b100101 in binary, Sir.");
        assert_eq!(line("convert 64 to octal"), "64 is 0o100 in octal, Sir.");
        assert_eq!(line("0b1010 to hex"), "0b1010 is 0xa in hexadecimal, Sir.");
        assert_eq!(line("37 binär"), "37 is 0b100101 in binary, Sir.");
        assert_eq!(line("wie viel ist 255 in hexadezimal"), "255 is 0xff in hexadecimal, Sir.");
        for no in ["0xzz in decimal", "99999999999999999999999 in hex", "5 in 10", "what is 5 in the morning", "10 in euros"] {
            assert!(said(no).is_none(), "{no}");
        }
    }

    #[test]
    fn subnets_including_the_odd_sizes() {
        let line = |t: &str| first(subnet(&said(t).unwrap_or_else(|| panic!("{t}"))));
        assert_eq!(line("subnet for 192.168.1.0/24"), "192.168.1.0/24: network 192.168.1.0, broadcast 192.168.1.255, hosts 192.168.1.1 to 192.168.1.254, 254 usable, mask 255.255.255.0, Sir.");
        assert_eq!(line("what is the subnet for 10.1.2.77 slash 30"), "10.1.2.76/30: network 10.1.2.76, broadcast 10.1.2.79, hosts 10.1.2.77 to 10.1.2.78, 2 usable, mask 255.255.255.252, Sir.");
        assert!(line("subnet 10.0.0.4/31").contains("hosts 10.0.0.4 to 10.0.0.5, 2 usable"));
        assert!(line("subnet 10.0.0.9/32").contains("hosts 10.0.0.9 to 10.0.0.9, 1 usable"));
        assert!(line("subnet 10.0.0.9/0").contains("network 0.0.0.0, broadcast 255.255.255.255, hosts 0.0.0.1 to 255.255.255.254, 4294967294 usable, mask 0.0.0.0"));
        assert!(line("subnetz für 172.16.5.4/12").starts_with("172.16.0.0/12"));
        for no in ["subnet 300.1.1.1/24", "subnet 10.0.0.1/33", "subnet 10.0.0.1"] {
            assert!(said(no).is_none(), "{no}");
        }
    }

    #[test]
    fn clipboard_orders_are_read() {
        let op = |t: &str| said(t).filter(|a| a["action"] == "clip").map(|a| a["op"].as_str().unwrap().to_string());
        for (said, want) in [
            ("base64 encode my clipboard", "base64_encode"),
            ("encode the clipboard as base64", "base64_encode"),
            ("base64 decode my clipboard", "base64_decode"),
            ("decode my clipboard from base64", "base64_decode"),
            ("sha256 of my clipboard", "sha256"),
            ("hash my clipboard", "sha256"),
            ("make a uuid", "uuid"),
            ("give me a new UUID", "uuid"),
            ("pretty print the json in my clipboard", "json"),
            ("format my clipboard as JSON", "json"),
            ("make my clipboard uppercase", "upper"),
            ("convert the clipboard to lower case", "lower"),
            ("title case my clipboard", "title"),
            ("sort the lines in my clipboard", "sort"),
            ("sortiere meine Zwischenablage", "sort"),
            ("count the words in my clipboard", "count"),
            ("how many words are in my clipboard", "count"),
            ("wie viele Wörter sind in meiner Zwischenablage", "count"),
            ("mach meine Zwischenablage zu Großbuchstaben", "upper"),
        ] {
            assert_eq!(op(said).as_deref(), Some(want), "{said}");
        }
        for no in ["copy this to my clipboard", "clear my clipboard", "what is on my clipboard", "make a note", "sort my music"] {
            assert!(op(no).is_none(), "{no}");
        }
    }

    #[test]
    fn clipboard_transforms() {
        let new = |op: &str, text: &str| transform(op, text).map(|(t, _)| t.unwrap());
        assert_eq!(new("base64_encode", "hello"), Ok("aGVsbG8=".into()));
        assert_eq!(new("base64_decode", " aGVsbG8= \n"), Ok("hello".into()));
        assert_eq!(new("base64_decode", "aGVsbG8"), Ok("hello".into()));
        assert!(new("base64_decode", "not base64!!").is_err());
        assert!(new("base64_decode", "/w==").is_err(), "bytes that are no text");
        assert_eq!(new("sha256", "abc"), Ok("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into()));
        assert_eq!(new("json", r#"{"b":[1,2],"a":null}"#).map(|t| t.lines().count()), Ok(7));
        assert!(new("json", "{oops").is_err());
        assert_eq!(new("json", "5"), Ok("5".into()));
        assert_eq!(new("upper", "straße"), Ok("STRASSE".into()));
        assert_eq!(new("lower", "ABC Def"), Ok("abc def".into()));
        assert_eq!(new("title", "hELLO wORLD  and\tmore"), Ok("Hello World  And\tMore".into()));
        assert_eq!(new("sort", "pear\nApple\nbanana"), Ok("Apple\nbanana\npear".into()));
        let (back, line) = transform("count", "one two\nthree").unwrap();
        assert_eq!((back, line.as_str()), (None, "3 words, 2 lines and 13 characters, Sir."));
        assert_eq!(transform("upper", "  \n").unwrap_err(), "The clipboard is empty, Sir.");
        // (What he says never holds the clipboard's text.)
        assert!(!transform("base64_decode", "c2VjcmV0").unwrap().1.contains("secret"));
    }

    #[test]
    fn passwords_hold_every_kind_of_character_and_are_never_in_the_args() {
        assert_eq!(said("make me a strong password").unwrap(), json!({ "action": "password", "length": 20 }));
        assert_eq!(said("make me a strong password with 24 characters").unwrap()["length"], 24);
        assert_eq!(said("generate a 32-character password").unwrap()["length"], 32);
        assert_eq!(said("erzeuge ein sicheres Passwort mit 16 Zeichen").unwrap()["length"], 16);
        assert_eq!(said("give me a password with 3 characters").unwrap()["length"], 8, "never weaker than eight");
        assert_eq!(said("generate a password with 900 characters").unwrap()["length"], 128);
        assert!(said("password").is_none() && said("show me my password for github").is_none());
        for len in [8, 20, 128] {
            let p = make_password(len).unwrap();
            assert_eq!(p.chars().count(), len);
            assert!(p.chars().any(|c| c.is_ascii_lowercase()) && p.chars().any(|c| c.is_ascii_uppercase()) && p.chars().any(|c| c.is_ascii_digit()) && p.chars().any(|c| !c.is_ascii_alphanumeric()));
        }
        assert_ne!(make_password(24).unwrap(), make_password(24).unwrap());
    }

    #[test]
    fn a_bill_is_split_to_the_cent_keeping_the_currency_word() {
        let line = |t: &str| first(split(&said(t).unwrap_or_else(|| panic!("{t}"))));
        assert_eq!(line("split 84 euros between 3 with 10 percent tip"), "30.80 euros each, Sir: 92.40 euros in all with the 10% tip.");
        assert_eq!(line("Split 84 euros between 3"), "28.00 euros each, Sir.");
        assert_eq!(line("split 100 dollars three ways with a 15% tip"), "38.33 dollars each, Sir: 115.00 dollars in all with the 15% tip.");
        assert_eq!(line("split 45,50 euro between 2"), "22.75 euro each, Sir.");
        assert_eq!(line("split the bill of 120 between 4"), "30.00 each, Sir.");
        assert_eq!(line("split €60 between 4 and 20 percent tip"), "€18.00 each, Sir: €72.00 in all with the 20% tip.");
        assert_eq!(line("teile 84 euro durch 3 mit 10 prozent trinkgeld"), "30.80 euro each, Sir: 92.40 euro in all with the 10% tip.");
        assert_eq!(line("split 10 between 3"), "3.33 each, Sir.");
        for no in ["split the screen", "split 84 euros between 0", "split my window between 2 monitors", "split 5 apples"] {
            assert!(said(no).is_none(), "{no}");
        }
    }

    #[test]
    fn golden_hour_lies_before_sunset_and_after_sunrise() {
        // About 52.5 N, 13.4 E: CEST in June, CET in December and March.
        for (day, offset) in [(d(2026, 6, 21), 120), (d(2026, 12, 21), 60), (d(2026, 3, 20), 60)] {
            let ((rise, up), (down, set)) = golden_hours(52.5, 13.4, day, offset).unwrap();
            let minutes = |a: NaiveTime, b: NaiveTime| (b - a).num_minutes();
            assert!((20..=120).contains(&minutes(rise, up)) && (20..=120).contains(&minutes(down, set)), "{day}: {rise} {up} {down} {set}");
        }
        assert!(golden_hours(78.2, 15.6, d(2026, 6, 21), 120).is_none(), "polar day: no golden hour");
        assert_eq!(said("when is golden hour").unwrap(), json!({ "action": "golden", "day": "today" }));
        assert_eq!(said("golden hour tomorrow").unwrap()["day"], "tomorrow");
        assert_eq!(said("wann ist die goldene Stunde").unwrap()["action"], "golden");
        // (No home is known in a test: he says so.)
        assert!(golden(&json!({ "day": "today" })).unwrap().contains("don't know where your home is"));
    }

    #[test]
    fn the_moons_phase_by_the_synodic_month() {
        let at = |y, m, day, h, min| moon_phase(moon_age(Utc.with_ymd_and_hms(y, m, day, h, min, 0).unwrap()));
        let (name, lit) = at(2000, 1, 21, 4, 40);
        assert!(name == "full moon" && lit >= 97, "{name} {lit}");
        let (name, lit) = at(2024, 4, 8, 18, 21);
        assert!(name == "new moon" && lit <= 3, "{name} {lit}");
        let (name, lit) = at(2024, 4, 23, 23, 49);
        assert!(name == "full moon" && lit >= 97, "{name} {lit}");
        let (name, lit) = at(2024, 4, 15, 19, 13);
        assert!(name == "first quarter" && (40..=60).contains(&lit), "{name} {lit}");
        assert!((0.0..29.531).contains(&moon_age(Utc.with_ymd_and_hms(1969, 7, 20, 20, 17, 0).unwrap())), "before the epoch too");
        for said_it in ["moon phase tonight", "what is the moon phase", "what phase is the moon", "how full is the moon", "wie ist die Mondphase heute"] {
            assert_eq!(action(said_it), "moon", "{said_it}");
        }
        assert!(moon().unwrap().starts_with("The moon is a "));
    }

    /// Each sentence takes its road without the model; the neighbours keep theirs.
    #[test]
    fn the_quick_orders_take_their_road() {
        let _dock = crate::hud_dock::test_lock();
        let _kit = crate::kit::test_lock();
        let road = |t: &str| crate::phrasings::route(&crate::wake::canon(t)).map(|(tool, args)| (tool, args["action"].as_str().unwrap_or("").to_string()));
        for (t, want) in [
            ("Flip a coin", "coin"),
            ("Jay, roll a d20", "dice"),
            ("Roll two dice", "dice"),
            ("Würfle", "dice"),
            ("Pick a number between 1 and 50", "pick"),
            ("Choose between pizza and pasta", "choose"),
            ("What day is 100 days from now?", "date"),
            ("Add six weeks to 2 February", "date"),
            ("255 in hex", "base"),
            ("Subnet for 192.168.1.0/24", "subnet"),
            ("Base64 encode my clipboard", "clip"),
            ("Make a UUID", "clip"),
            ("Make me a strong password", "password"),
            ("Split 84 euros between 3 with 10 percent tip", "split"),
            ("When is golden hour?", "golden"),
            ("Moon phase tonight", "moon"),
        ] {
            assert_eq!(road(t), Some((TOOL.to_string(), want.to_string())), "{t}");
        }
        for other in ["Play Back in Black", "What time is it", "Mute", "Stop", "Roll up the blinds", "split the screen", "open the clipboard history"] {
            assert!(!road(other).is_some_and(|(tool, _)| tool == TOOL), "{other}");
        }
    }
}
