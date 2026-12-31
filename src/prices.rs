//! What something stands at on the markets: "What's the bitcoin price?", "How's the DAX doing?", "Wie steht die VW
//! Aktie?". Read from Yahoo Finance, never the language model's guess; a widget of that name shows it as well (`tiles`).

use crate::calc::format_number;
use crate::pattern::{re, Regex};
use chrono::{DateTime, Local, NaiveDate};
use serde_json::{json, Value};
use std::sync::LazyLock;
use std::time::Duration;

pub const TOOL: &str = "market_price";

/// (What he says, the name said back, its sign there.)
const KNOWN: [(&str, &str, &str); 24] = [
    ("bitcoins?|btc", "Bitcoin", "BTC-EUR"),
    ("ethereum|ether|eth", "Ethereum", "ETH-EUR"),
    ("solana", "Solana", "SOL-EUR"),
    ("doge ?coins?|doge", "Dogecoin", "DOGE-EUR"),
    ("cardano", "Cardano", "ADA-EUR"),
    ("ripple|xrp", "XRP", "XRP-EUR"),
    ("lite ?coins?", "Litecoin", "LTC-EUR"),
    ("monero", "Monero", "XMR-EUR"),
    ("gold", "Gold", "GC=F"),
    ("silver|silber", "Silver", "SI=F"),
    ("platinum|platin", "Platinum", "PL=F"),
    ("(?:crude |brent )?oil|(?:roh)?öl", "Oil", "BZ=F"),
    ("dax", "The DAX", "^GDAXI"),
    ("m ?dax", "The MDAX", "^MDAXI"),
    ("dow(?: jones)?", "The Dow Jones", "^DJI"),
    ("s ?(?:&|and|und|n)? ?p ?500", "The S&P 500", "^GSPC"),
    ("nasdaq", "The Nasdaq", "^IXIC"),
    ("euro ?stoxx(?: 50)?", "The Euro Stoxx 50", "^STOXX50E"),
    ("nikkei(?: 225)?", "The Nikkei", "^N225"),
    ("msci world", "The MSCI World", "^990100-USD-STRD"),
    ("euro", "The euro", "EURUSD=X"),
    ("(?:us )?dollar", "The dollar", "USDEUR=X"),
    ("(?:british )?pound|pfund", "The pound", "GBPEUR=X"),
    ("swiss franc|(?:schweizer )?franken", "The Swiss franc", "CHFEUR=X"),
];

pub fn known(of: &str) -> Option<(&'static str, &'static str)> {
    static NAMES: LazyLock<Vec<Regex>> = LazyLock::new(|| KNOWN.iter().map(|(said, ..)| re(&format!("^(?:{said})$"))).collect());
    NAMES.iter().zip(&KNOWN).find(|(name, _)| name.is_match(of)).map(|(_, (_, name, sign))| (*name, *sign))
}

pub fn command(s: &str) -> Option<Value> {
    static ASKED: LazyLock<Vec<Regex>> = LazyLock::new(|| {
        let what = format!("(?P<of>{})", KNOWN.map(|(said, ..)| said).join("|"));
        // (A share is named by its firm, and by the word for a share.)
        const FIRM: &str = r"(?P<of>[\p{L}\d][\p{L}\d&.'-]*(?: [\p{L}\d&.'-]+){0,3}?)";
        const ASK: &str = r"(?:(?:whats|what is|what are|tell me|show me|give me|get me|check|look up|how high is|do you know|was ist|wie ist|wie hoch ist|sag mir|zeige? mir|gib mir) )?(?:(?:the|der|die|das|den) )?(?:(?:current|latest|live|aktuellen?|aktueller) )?";
        const A: &str = r"(?:(?:a|an|one|the|ein|eine|einen|der|die|das) )?";
        const DOES: &str = r"(?:doing|going|performing|looking|standing|trading|at|worth|trading at|going for|standing at)";
        [
            format!("{ASK}{what} ?(?:price|rate|exchange rate|value|quote|kurs|preis|wert|wechselkurs)"),
            format!("{ASK}(?:price|value|worth|rate|preis|kurs|wert) (?:of|for|von|vom) {A}{what}"),
            format!("(?:how much|what|wie ?viel|was) (?:is|are|does|do|ist|kostet|kosten|sind) {A}{what} (?:worth|cost|going for|trading at|at|wert)"),
            format!("(?:how much (?:is|are|does)|was kostet|wie ?viel kostet) {A}{what}"),
            format!("(?:whats|hows|how is|how are|where is|wheres) {A}{what} {DOES}"),
            format!("(?:wie steht|wie läuft|wo steht) {A}{what}"),
            // (The shares.)
            format!("{ASK}{FIRM} (?:stock|share|shares|stocks|aktien) ?(?:price|prices|value|rate|quote|kurs|preis|wert)"),
            format!("{ASK}{FIRM} aktien(?:kurs|preis|wert)"),
            format!("{ASK}(?:stock|share|stocks|shares) ?(?:price|value) (?:of|for) {FIRM}"),
            format!("{ASK}(?:price|value|worth) (?:of|for) {A}{FIRM} (?:stocks?|shares?)"),
            format!("{ASK}(?:aktien)?kurs (?:von|der) {FIRM}(?: aktie)?"),
            format!("(?:how much (?:is|are)|what (?:is|are)|whats) {A}(?:share|stock) (?:of|in) {FIRM}(?: {DOES})?"),
            format!("(?:how much (?:is|are|does)|hows|how is|how are|whats|what is|what are|wheres|where is) {A}{FIRM} (?:stocks?|shares?)(?: (?:{DOES}|cost))?"),
            format!("(?:wie steht|wie stehen|wie läuft|was kostet|wie ?viel kostet|was ist|wo steht) {A}{FIRM} ?-?aktien?(?: wert)?"),
        ]
        .map(|said| re(&format!("^{said}(?: (?:in|in the) (?P<coin>euros?|dollars?))?(?: (?:right now|now|today|currently|at the moment|gerade|jetzt|heute|aktuell|momentan|im moment))?$")))
        .into()
    });
    // (A share of his screen is none, nor "my shares": which they are nobody told.)
    const NOBODY: [&str; 22] = ["my", "our", "your", "his", "her", "their", "the", "a", "an", "this", "that", "it", "screen", "of", "in", "meine", "mein", "meiner", "unsere", "die", "der", "das"];
    let c = ASKED.iter().find_map(|said| said.captures(s.trim().trim_end_matches(['?', '.', '!'])))?;
    let of = c["of"].trim().to_string();
    let coin = c.name("coin").map(|m| if m.as_str().starts_with("euro") { "EUR" } else { "USD" });
    let sign = known(&of).map(|(_, sign)| sign);
    // ("In dollars": the coins stand there in both, the rest in its own money.)
    if coin.is_some() && !sign.is_some_and(|sign| sign.ends_with("-EUR")) || sign.is_none() && of.split(' ').any(|word| NOBODY.contains(&word)) {
        return None;
    }
    Some(match coin {
        Some("USD") => json!({ "of": of, "money": "USD" }),
        _ => json!({ "of": of }),
    })
}

pub fn definition() -> Value {
    json!({"type": "function", "function": {
        "name": TOOL,
        "description": "The price now of a coin (bitcoin), of gold, silver or oil, of a firm's share or stock, or where an index stands (DAX, Dow Jones), and how far it went up or down today.",
        "parameters": {"type": "object", "properties": {
            "of": {"type": "string", "description": "bitcoin, gold, the DAX, or the firm's name"},
            "money": {"type": "string", "enum": ["EUR", "USD"], "description": "for a coin, if not euros"}
        }, "required": ["of"]}
    }})
}

const AWAY: &str = "The markets don't answer me right now, Sir.";

async fn asked(path: &str) -> Result<Value, String> {
    crate::earth::get_json(&format!("https://query1.finance.yahoo.com/{path}"), Duration::from_secs(8)).await.map_err(|why| {
        tracing::warn!("[PRICES] {why}");
        AWAY.to_string()
    })
}

/// How it is called and its sign there. (A firm's name comes with its price.)
async fn sign_of(of: &str) -> Result<(&'static str, String), String> {
    let of = match of.trim_start_matches("the ") {
        "vw" => "volkswagen",
        of => of,
    };
    if let Some((name, sign)) = known(of) {
        return Ok((name, sign.to_string()));
    }
    let found = asked(&format!("v1/finance/search?q={}&quotesCount=8&newsCount=0", urlencoding::encode(of))).await?;
    Ok(("", firm(&found, of).ok_or_else(|| format!("I find no share called {of}, Sir."))?))
}

/// What something stands at, and how it got there.
pub struct Course {
    pub name: String,
    pub price: f64,
    /// "82,300 €".
    pub said: String,
    /// Since yesterday (%).
    pub today: Option<f64>,
    /// Day by day over a month, the oldest first.
    pub course: Vec<f32>,
}

pub async fn course(of: &str) -> Result<Course, String> {
    let (name, sign) = sign_of(&of.trim().to_lowercase()).await?;
    let told = asked(&format!("v8/finance/chart/{}?range=1mo&interval=1d", urlencoding::encode(&sign))).await?;
    course_in(name, &told["chart"]["result"][0]).ok_or_else(|| AWAY.to_string())
}

fn course_in(name: &str, told: &Value) -> Option<Course> {
    let meta = &told["meta"];
    let mut price = meta["regularMarketPrice"].as_f64()?;
    let mut days: Vec<f64> = told["indicators"]["quote"][0]["close"].as_array()?.iter().filter_map(Value::as_f64).collect();
    // (London quotes its shares in pence.)
    let pence = meta["currency"] == "GBp";
    if pence {
        price /= 100.0;
        days.iter_mut().for_each(|day| *day /= 100.0);
    }
    let money = match meta["currency"].as_str().unwrap_or("") {
        _ if meta["symbol"].as_str().is_some_and(|sign| sign.starts_with('^')) => String::new(),
        "EUR" => " €".into(),
        "USD" => " $".into(),
        "GBP" | "GBp" => " £".into(),
        code => format!(" {code}"),
    };
    let today = days.len().checked_sub(2).map(|at| days[at]).filter(|before| *before > 0.0).map(|before| (price / before - 1.0) * 100.0);
    let name = if name.is_empty() { firms_name(meta["longName"].as_str().or(meta["shortName"].as_str())?) } else { name.trim_start_matches("The ").to_string() };
    Some(Course { name, price, said: format!("{}{money}", figure(price)), today, course: days.into_iter().map(|day| day as f32).collect() })
}

pub async fn run(args: &Value) -> Result<String, String> {
    let of = args["of"].as_str().unwrap_or("").trim().to_lowercase();
    if of.trim_start_matches("the ").is_empty() {
        return Err("The price of what, Sir?".into());
    }
    let (name, mut sign) = sign_of(&of).await?;
    if args["money"] == "USD" {
        sign = sign.replace("-EUR", "-USD");
    }
    let told = asked(&format!("v8/finance/chart/{}?range=1d&interval=1d", urlencoding::encode(&sign))).await?;
    let line = said(name, &told["chart"]["result"][0]["meta"], Local::now().date_naive()).ok_or(AWAY)?;
    Ok(crate::kit::say("", line))
}

/// The sign of what was found: the firm of that very name ("Siemens", and not "Siemens Energy"), else the first.
fn firm(found: &Value, of: &str) -> Option<String> {
    let kind = |quote: &&Value| matches!(quote["quoteType"].as_str(), Some("EQUITY" | "ETF" | "CRYPTOCURRENCY" | "INDEX"));
    let quotes: Vec<&Value> = found["quotes"].as_array()?.iter().filter(kind).collect();
    let named = |quote: &&&Value| ["longname", "shortname"].iter().any(|key| quote[*key].as_str().is_some_and(|name| firms_name(name).eq_ignore_ascii_case(of)));
    quotes.iter().find(named).or(quotes.first())?["symbol"].as_str().map(str::to_string)
}

/// "Bitcoin is at 45,557 euros, up 1.1 percent today, Sir."
fn said(name: &str, meta: &Value, today: NaiveDate) -> Option<String> {
    let sign = meta["symbol"].as_str()?;
    let mut price = meta["regularMarketPrice"].as_f64()?;
    let before = meta["chartPreviousClose"].as_f64().filter(|p| *p > 0.0);
    let change = meta["regularMarketChangePercent"].as_f64().or(before.map(|p| (price / p - 1.0) * 100.0));
    let name = if name.is_empty() { firms_name(meta["longName"].as_str().or(meta["shortName"].as_str())?) } else { name.to_string() };
    let money = match meta["currency"].as_str().unwrap_or("") {
        _ if sign.starts_with('^') => "points".to_string(),
        // (London quotes its shares in pence.)
        "GBp" => { price /= 100.0; "pounds".into() }
        "USD" => "dollars".into(),
        code => crate::calc::money_said(code).unwrap_or(code).to_string(),
    };
    let per = if matches!(sign, "GC=F" | "SI=F" | "PL=F") { " an ounce" } else if sign == "BZ=F" { " a barrel" } else { "" };
    let day = meta["regularMarketTime"].as_i64().and_then(|t| DateTime::from_timestamp(t, 0)).map(|at| at.with_timezone(&Local).date_naive());
    // (On a Sunday the last that moved it was Friday.)
    let when = day.filter(|day| *day != today).map_or("today".into(), |day| day.format("on %A").to_string());
    let moved = change.map_or(String::new(), |c| match (c * 10.0).round() / 10.0 {
        0.0 => format!(", unchanged {when}"),
        c => format!(", {} {} percent {when}", if c > 0.0 { "up" } else { "down" }, format_number(c.abs())),
    });
    Some(format!("{name} is at {} {money}{per}{moved}, Sir.", figure(price)))
}

fn figure(price: f64) -> String {
    match price {
        p if p >= 1000.0 => crate::earth::group_digits(p.round() as i64).replace(' ', ","),
        p if p >= 1.0 => format!("{p:.2}").trim_end_matches(".00").to_string(),
        p => format_number((p * 1e4).round() / 1e4),
    }
}

/// "NVIDIA Corporation" → "NVIDIA".
fn firms_name(name: &str) -> String {
    static KIND: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)[, ]+(?:incorporated|inc|corporation|corp|company|co|limited|ltd|aktiengesellschaft|ag|se|sa|s\.a|n\.v|nv|plc|group|holdings?|kgaa|& co|class [a-c])\.?$"));
    // ("VOLKSWAGEN AG                 V")
    let mut name = name.split("  ").next().unwrap_or(name).trim().to_string();
    while let Some(kind) = KIND.find(&name).filter(|kind| kind.start() > 0) {
        name.truncate(kind.start());
    }
    name
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_price_is_asked_for_in_many_words() {
        let of = |s: &str| command(&crate::intents::normalize_phrase(s)).map(|a| a["of"].as_str().unwrap_or("").to_string());
        for (said, what) in [
            ("What's the bitcoin price?", "bitcoin"), ("How much is a bitcoin worth?", "bitcoin"), ("What's Bitcoin at right now?", "bitcoin"), ("How much is ethereum?", "ethereum"),
            ("Price of gold", "gold"), ("What's the price of gold today?", "gold"), ("How's the DAX doing?", "dax"), ("How is the S&P 500 doing?", "s p 500"), ("What's the Nvidia stock price?", "nvidia"),
            ("How's the Apple stock doing?", "apple"), ("How much is a share of Tesla?", "tesla"), ("What's the share price of Rheinmetall?", "rheinmetall"), ("How is the dollar doing?", "dollar"),
            ("Was kostet ein Bitcoin?", "bitcoin"), ("Wie steht der DAX?", "dax"), ("Wie steht die VW Aktie?", "vw"), ("Wie ist der Goldpreis?", "gold"), ("Bitcoin Kurs", "bitcoin"), ("Aktienkurs von SAP", "sap"),
        ] {
            assert_eq!(of(said).as_deref(), Some(what), "{said}");
        }
        assert_eq!(command("whats the bitcoin price in dollars").unwrap()["money"], "USD");
        for other in [
            "What is bitcoin?", "What is gold?", "Show me gold", "How much is a PlayStation 5?", "What was the bitcoin price in 2020?", "How are my shares doing?", "Stop the screen share", "How is the screen share?",
            "How much is a dollar in euros?", "How much is the Nintendo Switch 2?", "Remind me to buy gold", "How's it going?", "Whats the price?", "What's the stock?", "Was ist ein Dollar?", "How much RAM is used?",
        ] {
            assert_eq!(of(other), None, "{other}");
        }
    }

    #[test]
    fn a_price_is_said_as_it_stands() {
        let friday = NaiveDate::from_ymd_opt(2026, 12, 18).unwrap();
        let at = friday.and_hms_opt(12, 0, 0).unwrap().and_local_timezone(Local).unwrap().timestamp();
        let of = |name: &str, sign: &str, money: &str, price: f64, before: f64, day: NaiveDate| {
            said(name, &json!({ "symbol": sign, "currency": money, "regularMarketPrice": price, "chartPreviousClose": before, "regularMarketTime": at, "longName": "Muster Holding AG" }), day).unwrap()
        };
        assert_eq!(of("Bitcoin", "BTC-EUR", "EUR", 45557.2, 45000.0, friday), "Bitcoin is at 45,557 euros, up 1.2 percent today, Sir.");
        assert_eq!(of("Gold", "GC=F", "USD", 3528.6, 3564.2, friday), "Gold is at 3,529 dollars an ounce, down 1 percent today, Sir.");
        assert_eq!(of("The DAX", "^GDAXI", "EUR", 26585.06, 26585.0, friday), "The DAX is at 26,585 points, unchanged today, Sir.");
        assert_eq!(of("Dogecoin", "DOGE-EUR", "EUR", 0.04314, 0.0431, friday), "Dogecoin is at 0.0431 euros, up 0.1 percent today, Sir.");
        assert_eq!(of("", "MUS.L", "GBp", 1250.0, 1000.0, friday.succ_opt().unwrap()), "Muster is at 12.50 pounds, up 25 percent on Friday, Sir.");
        assert_eq!((firms_name("NVIDIA Corporation"), firms_name("Nintendo Co., Ltd."), firms_name("VOLKSWAGEN AG                 V")), ("NVIDIA".into(), "Nintendo".into(), "VOLKSWAGEN".into()));
        let found = json!({ "quotes": [{ "symbol": "SAAPL=F", "quoteType": "FUTURE" }, { "symbol": "ENR", "quoteType": "EQUITY", "longname": "Muster Energy AG" }, { "symbol": "SIE", "quoteType": "EQUITY", "longname": "Muster Aktiengesellschaft" }] });
        assert_eq!((firm(&found, "muster").as_deref(), firm(&found, "muster power").as_deref(), firm(&json!({ "quotes": [] }), "muster")), (Some("SIE"), Some("ENR"), None));
    }
}
