//! Compare packages by what one kilogram, litre, metre or piece actually costs.
use crate::kit_quick::{num, NUMBER};
use crate::pattern::Regex;
use serde_json::{json, Value};
use std::sync::LazyLock;

pub const TOOL: &str = "compare_unit_prices";

pub fn definition() -> Value {
    json!({"type":"function","function":{"name":TOOL,
    "description":"Compare package prices and multipacks by unit, e.g. 750 g for 2.49 or 1 kg for 3.10.",
    "parameters":{"type":"object","required":["offers"],"properties":{
        "offers":{"type":"array","items":{"type":"string"},"minItems":2,"maxItems":6}
    }}}})
}

pub fn command(original: &str) -> Option<Value> {
    static ASK: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i)^(?:(?:hey )?(?:jai|jay)[, ]+)?(?:please |bitte )?(?:which(?: one)? is cheaper|which costs less|what['’]?s cheaper|which is (?:the )?better (?:deal|value)|compare (?:unit )?prices?(?: for)?|was ist (?:billiger|günstiger)|vergleiche (?:die )?(?:grund)?preise)[,:?\s]+(.+)$"
    ).unwrap()
    });
    static OR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i),?\s+(?:or|oder|versus|vs\.?|compared to|against|and|und)\s+").unwrap());
    // Keep "two euros and fifty cents" in one offer when "and" also separates packages.
    static CENTS: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"(?i)\b(euros?|dollars?)\s+(?:and|und)\s+({NUMBER})\s+cents?\b")).unwrap());
    let captures = ASK.captures(original.trim().trim_end_matches(['?', '!', '.']))?;
    let terms = CENTS.replace_all(&captures[1], "$1 $2 cents");
    let compare = |s: &str| {
        let offers: Vec<_> = OR.split(s).map(str::trim).collect();
        ((2..=6).contains(&offers.len()) && offers.iter().all(|o| price(o).is_some())).then(|| json!({"offers":offers}))
    };
    compare(&terms).or_else(|| compare(&crate::drill::measurements(&terms)))
}

struct Price {
    basis: &'static str,
    currency: &'static str,
    per: f64,
}

fn price(s: &str) -> Option<Price> {
    static OFFER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(&format!(
        r"(?x)^
        (?:(?P<count>{NUMBER})\s*(?:x|×|times|mal|bottles?\s+of|cans?\s+of|packs?\s+of)\s*)?
        (?P<size>\d+[.,]\d{{1,3}}|{NUMBER})\s*(?P<unit>[a-zäöüß]*)\s+
        (?:for|at|für|fuer|costs?|kostet|kosten)\s*(?P<symbol>[€£$]?)\s*
        (?P<price>\d+[.,]\d{{1,2}}|{NUMBER})\s*(?P<cur>€|£|\$|eur|euros?|dollars?|usd|pounds?|gbp|cents?)?
        (?:\s+(?P<cents>{NUMBER})(?:\s*cents?)?)?$"
    )).unwrap()
    });
    let s = s.trim().to_lowercase();
    let c = OFFER.captures(&s)?;
    let count = num(c.name("count").map_or("1", |m| m.as_str()))?;
    let value = |s: &str| s.replace(',', ".").parse::<f64>().ok().or_else(|| num(s).map(f64::from));
    let (basis, factor) = match &c["unit"] {
        "g" | "gram" | "grams" | "gramm" => ("kg", 0.001),
        "kg" | "kilo" | "kilos" | "kilogram" | "kilograms" | "kilogramm" => ("kg", 1.0),
        "ml" | "milliliters" | "millilitres" | "milliliter" => ("litre", 0.001),
        "cl" => ("litre", 0.01),
        "l" | "liter" | "liters" | "litre" | "litres" => ("litre", 1.0),
        "cm" => ("metre", 0.01),
        "m" | "meter" | "meters" | "metres" => ("metre", 1.0),
        "" | "pcs" | "pieces" | "items" | "rolls" | "sheets" | "stück" => ("piece", 1.0),
        _ => return None,
    };
    // ("1,000 ml" and "1.000 g" are a thousand, 1.500 kg is one and a half.)
    static THOUSAND: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[1-9]\d{0,2}[.,]\d{3}$").unwrap());
    let small = (factor < 1.0 || basis == "piece") && THOUSAND.is_match(&c["size"]);
    let size = if small { c["size"].replace(['.', ','], "").parse().ok()? } else { value(&c["size"])? };
    let mut total = value(&c["price"])?;
    let cur = c.name("cur").map_or("", |m| m.as_str());
    if !cur.is_empty() && !c["symbol"].is_empty() {
        return None;
    }
    let currency = match if cur.is_empty() { &c["symbol"] } else { cur } {
        "€" | "euro" | "euros" | "eur" => "€",
        "£" | "pound" | "pounds" | "gbp" => "£",
        "$" | "dollar" | "dollars" | "usd" => "$",
        "cent" | "cents" => {
            total /= 100.0;
            ""
        }
        _ => "",
    };
    if let Some(part) = c.name("cents") {
        let cents = num(part.as_str())?;
        if !matches!(cur, "euro" | "euros" | "dollar" | "dollars") || c["price"].contains(['.', ',']) || cents > 99 {
            return None;
        }
        total += f64::from(cents) / 100.0;
    }
    if count == 0 || !(0.001..=1e9).contains(&size) || !(0.0..=1e9).contains(&total) || basis == "piece" && size.fract() != 0.0 {
        return None;
    }
    Some(Price { basis, currency, per: total / (size * count as f64 * factor) })
}

pub fn run(args: &Value) -> Result<String, String> {
    let offers = args["offers"].as_array().filter(|a| (2..=6).contains(&a.len())).ok_or("Give me two to six packages to compare, Sir.")?;
    let mut prices = Vec::new();
    let mut currency = "";
    for (i, offer) in offers.iter().enumerate() {
        let label = offer.as_str().unwrap_or("");
        let p = price(label).ok_or_else(|| format!("I couldn't read offer {}. Try 750 grams for 2.49, Sir.", i + 1))?;
        if !p.currency.is_empty() {
            if !currency.is_empty() && p.currency != currency {
                return Err("Use the same currency for each package, Sir.".into());
            }
            currency = p.currency;
        }
        prices.push((label, p));
    }
    let basis = prices[0].1.basis;
    if prices.iter().any(|(_, p)| p.basis != basis) {
        return Err("Those units measure different things, Sir. I need comparable amounts.".into());
    }
    let rate = |p: &Price| {
        let n = if p.per < 0.1 { format!("{:.5}", p.per) } else { format!("{:.2}", p.per) };
        format!("{currency}{n} per {basis}")
    };
    prices.sort_by(|a, b| a.1.per.total_cmp(&b.1.per));
    let (label, best) = &prices[0];
    let next = prices[1].1.per;
    let answer = if (best.per - next).abs() <= 1e-10 * next {
        if prices.len() == 2 {
            format!("Both cost {}.", rate(best))
        } else {
            format!("At least two tie at {}.", rate(best))
        }
    } else {
        format!("{label} is cheaper. At {}, you save {:.1}% over the next offer.", rate(best), 100.0 * (1.0 - best.per / next))
    };
    let rows = prices.iter().map(|(label, p)| format!("{label}   /   {}", rate(p))).collect::<Vec<_>>().join("\n");
    Ok(crate::kit::say(format!("{answer}\n\n{rows}"), &answer))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_package_sizes_and_rejects_mixed_dimensions() {
        let compare = |s| run(&command(s).unwrap());
        for (s, winner) in [
            ("Which is cheaper, 750 g for €2.59 or 1.2 kg for €3.89?", "1.2 kg"),
            ("Which is cheaper, 1,000 ml for €2 or 750 ml for €1.80?", "1,000 ml"),
            ("JAI, was ist günstiger, 2 x 500 g für 2,40 oder 750 g für 2,20?", "2 x 500"),
            ("Compare prices 6 x 330 ml for $3 vs. 2 l for $3.20", "6 x 330"),
            ("Which costs less 3 for 4 dollars or 10 for 11 dollars", "10 for"),
            ("Which is cheaper 100cm for 50 cents or 2m for 1 euro", "Both cost"),
            ("Which one is cheaper, two for five euros or three for seven euros?", "three for"),
            ("Was ist günstiger, ein Liter für zwei Euro oder zwei Liter für drei Euro?", "zwei Liter"),
            ("Which is cheaper, one kg for two euros and fifty cents or two kg for five euros?", "Both cost"),
            ("Was ist günstiger, ein Liter für zwei Euro fünfzig oder 2 l für 4,90 Euro?", "2 l"),
            ("Which is cheaper, two hundred and fifty grams for one euro or one kilogram for four euros?", "Both cost"),
        ] {
            let answer = compare(s).unwrap();
            assert!(answer.starts_with(winner), "{answer}");
        }
        for pair in [
            ["1 kg for €3", "100 ml for €4"],
            ["1 kg for $3", "1 kg for €3"],
            ["0 g for 1", "2 g for 3"],
            ["1 for -3", "2 for 3"],
            ["1.5 pieces for 2", "1 for 2"],
            ["1 kg for 2.5 euros 20", "2 kg for 3"],
            ["1 l for 1 euro 500 cents", "3 l for 7 euros"],
        ] {
            assert!(run(&json!({"offers":pair})).is_err(), "{pair:?}");
        }
        assert!(command("Compare my grocery lists").is_none());
        assert!(command("Which is cheaper, monitor 1 or monitor 2?").is_none());
    }
}
