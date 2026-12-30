//! Instant arithmetic and unit conversion, the way the real J.A.I. does sums: no language
//! model round-trip (small LLMs are unreliable at maths anyway). English and German phrasing:
//! "what's 15 percent of 240", "wie viel ist 12 mal 17", "square root of 2", "convert 5 miles to
//! km", "100 Fahrenheit in Celsius", "how many grams in 3 pounds".

use crate::pattern::{re, Regex};
use std::sync::LazyLock;

// ------------------------------------------------------------------------- evaluator ----

struct Parser<'a> {
    chars: Vec<char>,
    pos: usize,
    _src: &'a str,
}

impl<'a> Parser<'a> {
    fn new(src: &'a str) -> Self {
        Self { chars: src.chars().filter(|c| !c.is_whitespace()).collect(), pos: 0, _src: src }
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn eat(&mut self, c: char) -> bool {
        if self.peek() == Some(c) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn expr(&mut self) -> Result<f64, String> {
        let mut v = self.term()?;
        loop {
            let sign = if self.eat('+') {
                1.0
            } else if self.eat('-') {
                -1.0
            } else {
                return Ok(v);
            };
            let start = self.pos;
            let by = self.term()?;
            // ("200 plus 15 percent" is 230: a bare percentage is one of what stands before it.)
            let share = self.chars[start..self.pos].split_last().is_some_and(|(last, number)| *last == '%' && number.iter().all(|c| c.is_ascii_digit() || *c == '.'));
            v += sign * if share { v * by } else { by };
        }
    }

    fn term(&mut self) -> Result<f64, String> {
        let mut v = self.unary()?;
        loop {
            if self.eat('*') {
                v *= self.unary()?;
            } else if self.eat('/') {
                let d = self.unary()?;
                if d == 0.0 {
                    return Err("division by zero".into());
                }
                v /= d;
            } else if self.eat('%') {
                // "15%" as a postfix percentage, otherwise modulo.
                if matches!(self.peek(), None | Some(')' | '+' | '-' | '*' | '/')) {
                    v /= 100.0;
                } else {
                    let d = self.unary()?;
                    v %= d;
                }
            } else {
                return Ok(v);
            }
        }
    }

    /// Sign binds looser than powers: -3^2 = -(3^2).
    fn unary(&mut self) -> Result<f64, String> {
        if self.eat('-') {
            return Ok(-self.unary()?);
        }
        if self.eat('+') {
            return self.unary();
        }
        self.power()
    }

    fn power(&mut self) -> Result<f64, String> {
        let base = self.primary()?;
        if self.eat('^') {
            let exp = self.unary()?; // right-associative, allows 2^-1
            return Ok(base.powf(exp));
        }
        Ok(base)
    }

    fn primary(&mut self) -> Result<f64, String> {
        if self.eat('(') {
            let v = self.expr()?;
            if !self.eat(')') {
                return Err("missing ')'".into());
            }
            return Ok(v);
        }
        let start = self.pos;
        if self.peek().is_some_and(|c| c.is_ascii_digit() || c == '.') {
            while self.peek().is_some_and(|c| c.is_ascii_digit() || c == '.') {
                self.pos += 1;
            }
            let s: String = self.chars[start..self.pos].iter().collect();
            return s.parse::<f64>().map_err(|_| format!("bad number '{s}'"));
        }
        while self.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
            self.pos += 1;
        }
        let name: String = self.chars[start..self.pos].iter().collect();
        match name.as_str() {
            "pi" => Ok(std::f64::consts::PI),
            "e" => Ok(std::f64::consts::E),
            "" => Err("expected a number".into()),
            f => {
                let arg = if self.peek() == Some('(') { self.primary()? } else { self.unary()? };
                Ok(match f {
                    "sqrt" => {
                        if arg < 0.0 {
                            return Err("square root of a negative number".into());
                        }
                        arg.sqrt()
                    }
                    "cbrt" => arg.cbrt(),
                    "abs" => arg.abs(),
                    "ln" => arg.ln(),
                    "log" => arg.log10(),
                    "sin" => arg.to_radians().sin(),
                    "cos" => arg.to_radians().cos(),
                    "tan" => arg.to_radians().tan(),
                    "round" => arg.round(),
                    "floor" => arg.floor(),
                    "ceil" => arg.ceil(),
                    other => return Err(format!("unknown function '{other}'")),
                })
            }
        }
    }
}

/// Evaluates `+ - * / ^ %`, parentheses, `pi`, `e` and sqrt/cbrt/abs/ln/log/sin/cos/tan/round.
pub fn evaluate(expr: &str) -> Result<f64, String> {
    // ("10 000" is one number. Any other two with nothing between them were misheard.)
    static GROUPS: LazyLock<Regex> = LazyLock::new(|| re(r"\b\d{1,3}(?:\s\d{3})+\b"));
    static APART: LazyLock<Regex> = LazyLock::new(|| re(r"\d\s+[\d.]"));
    if APART.is_match(&GROUPS.replace_all(expr, "1")) {
        return Err("two numbers with nothing between them".into());
    }
    let mut p = Parser::new(expr);
    let v = p.expr()?;
    if p.pos != p.chars.len() {
        return Err(format!("unexpected '{}'", p.chars[p.pos..].iter().collect::<String>()));
    }
    if !v.is_finite() {
        return Err("the result is not a finite number".into());
    }
    Ok(v)
}

/// 36, 0.333333, 1.5e-7 → speakable, without float noise.
pub fn format_number(v: f64) -> String {
    if v != 0.0 && (v.abs() >= 1e15 || v.abs() < 1e-6) {
        return format!("{v:.4e}");
    }
    let rounded = (v * 1e6).round() / 1e6;
    let s = format!("{rounded:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.to_string() }
}

// --------------------------------------------------------------------- natural text ----

/// Whisper may write the same quantity as "23", "twenty three" or "twenty-three", a large one as
/// "5 million" or "two hundred and fifty".
pub(crate) fn as_digits(s: &str) -> String {
    fn number(word: &str) -> Option<f64> {
        Some(match word {
            "zero" | "null" => 0.,
            "thirteen" | "dreizehn" => 13.,
            "fourteen" | "vierzehn" => 14.,
            "sixteen" | "sechzehn" => 16.,
            "seventeen" | "siebzehn" => 17.,
            "eighteen" | "achtzehn" => 18.,
            "nineteen" | "neunzehn" => 19.,
            "seventy" | "siebzig" => 70.,
            "eighty" | "achtzig" => 80.,
            "ninety" | "neunzig" => 90.,
            // Articles belong to the unit grammar.
            "a" | "an" | "ein" | "eine" | "einen" | "einem" => return None,
            _ if word.starts_with(|c: char| c.is_ascii_digit()) => word.parse().ok()?,
            _ => f64::from(crate::kit_quick::num(word)?),
        })
    }
    fn scale(word: &str) -> Option<f64> {
        Some(match word {
            "hundred" | "hundert" => 1e2,
            "thousand" | "tausend" => 1e3,
            "million" | "millionen" => 1e6,
            "billion" | "milliarde" | "milliarden" => 1e9,
            _ => return None,
        })
    }
    let spelled = |word: &str| word.starts_with(char::is_alphabetic);
    // ("I have five and eat two. How many …": the stop is no part of the number, and ends it.)
    fn bare(word: &str) -> (&str, &str) {
        let bare = word.trim_end_matches([',', '.', ';', ':', '!', '?']);
        if bare.starts_with(char::is_alphabetic) { (bare, &word[bare.len()..]) } else { (word, "") }
    }
    // What a unit may still follow: "twenty", "fifty".
    let tens = |word: &str, n: f64| if spelled(word) && (20.0..100.0).contains(&n) && n % 10. == 0. { 10. } else { 0. };
    let mut words = s
        .split_whitespace()
        .flat_map(|word| match word.split_once('-') {
            Some((a, b)) if spelled(a) && spelled(b) && number(a).is_some() && (number(bare(b).0).is_some() || scale(bare(b).0).is_some()) => vec![a, b],
            _ => vec![word],
        })
        .peekable();
    let mut out: Vec<String> = Vec::new();
    while let Some(word) = words.next() {
        let (word, mut stop) = bare(word);
        let one = matches!(word, "a" | "an" | "ein" | "eine") && words.peek().is_some_and(|next| scale(bare(next).0).is_some());
        // What its thousands and millions make, what came after them, and the most that may
        // still follow (`last` is the smallest thousand or million so far).
        let (mut whole, mut rest, mut room, mut last) = match (scale(word), number(word)) {
            (Some(by), _) if by > 1e2 => (by, 0., by, by),
            (Some(by), _) => (0., by, by, f64::MAX),
            _ if one => (0., 1., 0., f64::MAX),
            (_, Some(n)) => (0., n, tens(word, n), f64::MAX),
            _ => {
                out.push(format!("{word}{stop}"));
                continue;
            }
        };
        let mut parts = 1;
        while let Some((next, mut after)) = words.peek().copied().filter(|_| stop.is_empty()).map(bare) {
            if let Some(by) = scale(next) {
                if rest <= 0. || rest >= if by == 1e2 { 1e2 } else { 1e3 } || (by > 1e2 && by >= last) {
                    break;
                }
                (whole, rest, last) = if by == 1e2 { (whole, rest * by, last) } else { (whole + rest * by, 0., by) };
                room = by;
            } else {
                let and = room >= 1e2 && matches!(next, "and" | "und");
                let Some((next, n)) = (if and { words.clone().nth(1).map(bare) } else { Some((next, after)) }).and_then(|(w, stop)| {
                    after = stop;
                    Some((w, number(w)?))
                }) else {
                    break;
                };
                if n < 1. || n >= room || (room == 10. && !spelled(next)) {
                    break;
                }
                if and {
                    words.next();
                }
                rest += n;
                room = tens(next, n);
            }
            words.next();
            parts += 1;
            stop = after;
        }
        out.push(if parts == 1 && !spelled(word) { word.to_string() } else { format!("{}{stop}", format_number(whole + rest)) });
    }
    out.join(" ")
}

/// Whether a sum is asked in German, where "1.250" is a thousand and "3,125" a little over three.
pub(crate) fn in_german(text: &str) -> bool {
    crate::phonemizer::sentence_is_german(text)
        || text.to_lowercase().split_whitespace().any(|w| matches!(w, "prozent" | "mal" | "geteilt" | "durch" | "weniger" | "hoch" | "wurzel" | "wieviel"))
}

/// Thousands without their separators, fractions with a point.
pub(crate) fn fix_commas(s: &str, german: bool) -> String {
    static COMMAS: LazyLock<Regex> = LazyLock::new(|| re(r"\b[1-9]\d{0,2}(?:,\d{3})+\b"));
    static POINTS: LazyLock<Regex> = LazyLock::new(|| re(r"\b[1-9]\d{0,2}(?:\.\d{3})+\b"));
    static DECIMAL: LazyLock<Regex> = LazyLock::new(|| re(r"(\d),(\d)"));
    let s = if german { &POINTS } else { &COMMAS }.replace_all(s, |c: &regex::Captures| c[0].replace(['.', ','], ""));
    DECIMAL.replace_all(&s, "$1.$2").into_owned()
}

/// Spoken maths → an expression for [`evaluate`].
fn to_expression(text: &str, german: bool) -> String {
    let mut s = format!(" {} ", fix_commas(&text.to_lowercase(), german));
    for (from, to) in [
        ("multiplied by", "*"), ("times", "*"), ("mal", "*"), (" x ", " * "), ("×", "*"), ("divided by", "/"), ("geteilt durch", "/"),
        ("durch", "/"), ("over", "/"), ("÷", "/"), ("plus", "+"), (" und ", " + "), ("minus", "-"), ("weniger", "-"),
        ("to the power of", "^"), ("hoch", "^"), ("squared", "^2"), ("cubed", "^3"), ("quadrat", "^2"),
        ("the square root of", "sqrt "), ("square root of", "sqrt "), ("die wurzel aus", "sqrt "), ("wurzel aus", "sqrt "),
        ("wurzel von", "sqrt "),
        ("the cube root of", "cbrt "), ("cube root of", "cbrt "), ("the root of", "sqrt "), ("root of", "sqrt "), ("percent", "%"), ("prozent", "%"), ("modulo", "%"), ("mod", "%"),
    ] {
        s = s.replace(from, to);
    }
    // ("2 to the 10th".)
    static NTH: LazyLock<Regex> = LazyLock::new(|| re(r"\bto the (\d+)(?:st|nd|rd|th)(?: power)?\b"));
    as_digits(&NTH.replace_all(&s, "^ $1").replace(['?', '!', ','], " "))
}

static ASK_MATH: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:jai\s*,?\s*)?(?:what(?:'s| is)|whats|calculate|compute|how much is|work out|tell me|wie ?viel (?:ist|sind|macht|ergibt)|was (?:ist|ergibt|macht)|rechne|berechne|was sind)\s+(.+?)[?.!]*$")
});
static PERCENT_OF: LazyLock<Regex> =
    LazyLock::new(|| re(r"^([\d.]+)\s*(?:%|percent|prozent)\s*(of|off(?:\s+of)?|von)\s+([$€£]?)([\d.]+)\s*(dollars?|bucks|euros?|pounds?|[$€£])?$"));
static ALLOWED: LazyLock<Regex> = LazyLock::new(|| re(r"^[\d\s.+\-*/^%()a-z]+$"));
static FUNCS: LazyLock<Regex> = LazyLock::new(|| re(r"\b(sqrt|cbrt|abs|ln|log|sin|cos|tan|round|floor|ceil|pi)\b"));

/// The value of a spoken calculation, with how to say it ("15 percent of 240").
pub fn answer_math(text: &str) -> Option<(String, f64)> {
    let lower = text.trim().to_lowercase();
    let body = ASK_MATH.captures(&lower).and_then(|c| c.get(1)).map(|m| m.as_str().to_string()).unwrap_or_else(|| lower.clone());
    // ("One plus two equals?")
    static ENDS: LazyLock<Regex> = LazyLock::new(|| re(r"\s+(?:equals?|is|makes|ist|macht|ergibt|gleich)[\s?.!]*$"));
    let body = ENDS.replace(&body, "");
    let expr = to_expression(&body, in_german(&lower)).trim().trim_end_matches(['?', '.', '!', '=']).trim().to_string();
    if let Some(c) = PERCENT_OF.captures(&expr) {
        let (p, of): (f64, f64) = (c[1].parse().ok()?, c[4].parse().ok()?);
        let off = c[2].starts_with("off");
        let money = match c.get(5).map_or(&c[3], |m| m.as_str()).chars().next() {
            Some('$' | 'd' | 'b') => " dollars",
            Some('€' | 'e') => " euros",
            Some('£' | 'p') => " pounds",
            _ => "",
        };
        return Some((format!("{} percent {} {}{money}", format_number(p), if off { "off" } else { "of" }, format_number(of)), if off { 1.0 - p / 100.0 } else { p / 100.0 } * of));
    }
    // Only real calculations: digits, at least one operator or function, nothing else left over.
    let letters_ok = FUNCS.replace_all(&expr, "").chars().all(|c| !c.is_ascii_alphabetic());
    let has_op = expr.contains(['+', '*', '/', '^', '%']) || expr.trim_start_matches('-').contains('-') || FUNCS.is_match(&expr);
    if !ALLOWED.is_match(&expr) || !letters_ok || !has_op || !expr.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    let value = evaluate(&expr).ok()?;
    Some((in_words(&expr), value))
}

/// A sum the way it is said: "20 minus 2 times 2.50".
pub(crate) fn in_words(expr: &str) -> String {
    let spoken = expr
        .replace('*', " times ")
        .replace('/', " divided by ")
        .replace('^', " to the power of ")
        .replace('+', " plus ")
        .replace(" - ", " minus ")
        .replace("sqrt", "the square root of")
        .replace("cbrt", "the cube root of");
    spoken.split_whitespace().collect::<Vec<_>>().join(" ")
}

// ---------------------------------------------------------------------------- units ----

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Dim {
    Length,
    Mass,
    Volume,
    Time,
    Speed,
    Data,
    Area,
    Energy,
    Temperature,
}

struct Unit {
    names: &'static [&'static str],
    display: &'static str,
    dim: Dim,
    /// Size in the dimension's base unit (metre, kilogram, litre, second, m/s, byte, m², joule).
    factor: f64,
}

const UNITS: &[Unit] = &[
    Unit { names: &["mm", "millimeter", "millimeters", "millimetre", "millimetres", "millimeter"], display: "millimetres", dim: Dim::Length, factor: 0.001 },
    Unit { names: &["cm", "centimeter", "centimeters", "centimetre", "centimetres", "zentimeter"], display: "centimetres", dim: Dim::Length, factor: 0.01 },
    Unit { names: &["m", "meter", "meters", "metre", "metres"], display: "metres", dim: Dim::Length, factor: 1.0 },
    Unit { names: &["km", "kilometer", "kilometers", "kilometre", "kilometres", "kilometern"], display: "kilometres", dim: Dim::Length, factor: 1000.0 },
    Unit { names: &["in", "inch", "inches", "zoll"], display: "inches", dim: Dim::Length, factor: 0.0254 },
    Unit { names: &["ft", "foot", "feet", "fuß", "fuss"], display: "feet", dim: Dim::Length, factor: 0.3048 },
    Unit { names: &["yd", "yard", "yards"], display: "yards", dim: Dim::Length, factor: 0.9144 },
    Unit { names: &["mi", "mile", "miles", "meile", "meilen"], display: "miles", dim: Dim::Length, factor: 1609.344 },
    Unit { names: &["nmi", "nautical mile", "nautical miles", "seemeile", "seemeilen"], display: "nautical miles", dim: Dim::Length, factor: 1852.0 },
    Unit { names: &["mg", "milligram", "milligrams", "milligramm"], display: "milligrams", dim: Dim::Mass, factor: 1e-6 },
    Unit { names: &["g", "gram", "grams", "gramm", "gramme"], display: "grams", dim: Dim::Mass, factor: 0.001 },
    Unit { names: &["kg", "kilo", "kilos", "kilogram", "kilograms", "kilogramm"], display: "kilograms", dim: Dim::Mass, factor: 1.0 },
    Unit { names: &["t", "tonne", "tonnes", "ton", "tons", "tonnen"], display: "tonnes", dim: Dim::Mass, factor: 1000.0 },
    Unit { names: &["oz", "ounce", "ounces", "unze", "unzen"], display: "ounces", dim: Dim::Mass, factor: 0.028_349_523_125 },
    Unit { names: &["lb", "lbs", "pound", "pounds", "pfund"], display: "pounds", dim: Dim::Mass, factor: 0.453_592_37 },
    Unit { names: &["st", "stone", "stones"], display: "stone", dim: Dim::Mass, factor: 6.350_293_18 },
    Unit { names: &["ml", "milliliter", "milliliters", "millilitre", "millilitres"], display: "millilitres", dim: Dim::Volume, factor: 0.001 },
    Unit { names: &["l", "liter", "liters", "litre", "litres"], display: "litres", dim: Dim::Volume, factor: 1.0 },
    Unit { names: &["gal", "gallon", "gallons", "us gallon", "us gallons"], display: "US gallons", dim: Dim::Volume, factor: 3.785_411_784 },
    Unit { names: &["pint", "pints", "uk pint", "uk pints"], display: "pints", dim: Dim::Volume, factor: 0.568_261_25 },
    Unit { names: &["cup", "cups", "tasse", "tassen"], display: "cups", dim: Dim::Volume, factor: 0.236_588 },
    Unit { names: &["tsp", "teaspoon", "teaspoons", "teelöffel"], display: "teaspoons", dim: Dim::Volume, factor: 0.005 },
    Unit { names: &["tbsp", "tablespoon", "tablespoons", "esslöffel"], display: "tablespoons", dim: Dim::Volume, factor: 0.015 },
    Unit { names: &["fl oz", "fluid ounce", "fluid ounces"], display: "fluid ounces", dim: Dim::Volume, factor: 0.029_573_53 },
    Unit { names: &["s", "sec", "second", "seconds", "sekunde", "sekunden"], display: "seconds", dim: Dim::Time, factor: 1.0 },
    Unit { names: &["min", "minute", "minutes", "minuten"], display: "minutes", dim: Dim::Time, factor: 60.0 },
    Unit { names: &["h", "hr", "hour", "hours", "stunde", "stunden"], display: "hours", dim: Dim::Time, factor: 3600.0 },
    Unit { names: &["day", "days", "tag", "tage", "tagen"], display: "days", dim: Dim::Time, factor: 86_400.0 },
    Unit { names: &["week", "weeks", "woche", "wochen"], display: "weeks", dim: Dim::Time, factor: 604_800.0 },
    Unit { names: &["year", "years", "jahr", "jahre", "jahren"], display: "years", dim: Dim::Time, factor: 31_557_600.0 },
    Unit { names: &["km/h", "kmh", "kph", "kilometers per hour", "kilometres per hour", "stundenkilometer"], display: "kilometres per hour", dim: Dim::Speed, factor: 1.0 / 3.6 },
    Unit { names: &["mph", "miles per hour"], display: "miles per hour", dim: Dim::Speed, factor: 0.447_04 },
    Unit { names: &["m/s", "meters per second", "metres per second"], display: "metres per second", dim: Dim::Speed, factor: 1.0 },
    Unit { names: &["knot", "knots", "knoten", "kn"], display: "knots", dim: Dim::Speed, factor: 0.514_444 },
    Unit { names: &["b", "byte", "bytes"], display: "bytes", dim: Dim::Data, factor: 1.0 },
    Unit { names: &["kb", "kilobyte", "kilobytes"], display: "kilobytes", dim: Dim::Data, factor: 1e3 },
    Unit { names: &["mb", "megabyte", "megabytes"], display: "megabytes", dim: Dim::Data, factor: 1e6 },
    Unit { names: &["gb", "gigabyte", "gigabytes"], display: "gigabytes", dim: Dim::Data, factor: 1e9 },
    Unit { names: &["tb", "terabyte", "terabytes"], display: "terabytes", dim: Dim::Data, factor: 1e12 },
    Unit { names: &["kib", "kibibyte", "kibibytes"], display: "kibibytes", dim: Dim::Data, factor: 1024.0 },
    Unit { names: &["mib", "mebibyte", "mebibytes"], display: "mebibytes", dim: Dim::Data, factor: 1_048_576.0 },
    Unit { names: &["gib", "gibibyte", "gibibytes"], display: "gibibytes", dim: Dim::Data, factor: 1_073_741_824.0 },
    Unit { names: &["m2", "m²", "square meter", "square meters", "square metre", "square metres", "quadratmeter"], display: "square metres", dim: Dim::Area, factor: 1.0 },
    Unit { names: &["km2", "km²", "square kilometer", "square kilometers", "square kilometre", "square kilometres", "quadratkilometer"], display: "square kilometres", dim: Dim::Area, factor: 1e6 },
    Unit { names: &["sq ft", "ft2", "square foot", "square feet"], display: "square feet", dim: Dim::Area, factor: 0.092_903_04 },
    Unit { names: &["acre", "acres"], display: "acres", dim: Dim::Area, factor: 4_046.856_422_4 },
    Unit { names: &["ha", "hectare", "hectares", "hektar"], display: "hectares", dim: Dim::Area, factor: 10_000.0 },
    Unit { names: &["j", "joule", "joules"], display: "joules", dim: Dim::Energy, factor: 1.0 },
    Unit { names: &["kj", "kilojoule", "kilojoules"], display: "kilojoules", dim: Dim::Energy, factor: 1000.0 },
    Unit { names: &["cal", "calorie", "calories", "kalorie", "kalorien"], display: "calories", dim: Dim::Energy, factor: 4.184 },
    Unit { names: &["kcal", "kilocalorie", "kilocalories", "kilokalorien"], display: "kilocalories", dim: Dim::Energy, factor: 4184.0 },
    Unit { names: &["kwh", "kilowatt hour", "kilowatt hours", "kilowattstunde", "kilowattstunden"], display: "kilowatt hours", dim: Dim::Energy, factor: 3.6e6 },
    Unit { names: &["c", "°c", "celsius", "degrees celsius", "grad celsius", "grad"], display: "degrees Celsius", dim: Dim::Temperature, factor: 1.0 },
    Unit { names: &["f", "°f", "fahrenheit", "degrees fahrenheit", "grad fahrenheit"], display: "degrees Fahrenheit", dim: Dim::Temperature, factor: 1.0 },
    Unit { names: &["k", "kelvin"], display: "kelvin", dim: Dim::Temperature, factor: 1.0 },
];

/// Whether it is a unit he converts ("kg", "minutes").
pub(crate) fn is_unit(name: &str) -> bool {
    unit(name).is_some()
}

fn unit(name: &str) -> Option<&'static Unit> {
    let n = name.trim().trim_end_matches(['.', '?', '!']).to_lowercase();
    let n = n.strip_prefix("the ").unwrap_or(&n).trim().to_string();
    UNITS.iter().find(|u| u.names.contains(&n.as_str()))
}

fn to_celsius(v: f64, display: &str) -> f64 {
    match display {
        "degrees Fahrenheit" => (v - 32.0) * 5.0 / 9.0,
        "kelvin" => v - 273.15,
        _ => v,
    }
}

fn from_celsius(c: f64, display: &str) -> f64 {
    match display {
        "degrees Fahrenheit" => c * 9.0 / 5.0 + 32.0,
        "kelvin" => c + 273.15,
        _ => c,
    }
}

/// Converts `value` between two named units of the same dimension.
pub fn convert(value: f64, from: &str, to: &str) -> Result<(f64, &'static str, &'static str), String> {
    let f = unit(from).ok_or_else(|| format!("I don't know the unit '{from}'"))?;
    let t = unit(to).ok_or_else(|| format!("I don't know the unit '{to}'"))?;
    if f.dim != t.dim {
        return Err(format!("{} and {} measure different things", f.display, t.display));
    }
    let out = if f.dim == Dim::Temperature {
        from_celsius(to_celsius(value, f.display), t.display)
    } else {
        value * f.factor / t.factor
    };
    Ok((out, f.display, t.display))
}

static CONVERT: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:jai\s*,?\s*)?(?:(?:please\s+)?(?:convert|change|turn|rechne|umrechnen|wandle)\s+|what(?:'s| is)\s+|whats\s+|how (?:much|long|far|heavy|big) (?:is|are)\s+|wie ?(?:viel|lang|schwer|weit) (?:sind|ist)\s+|was (?:sind|ist)\s+)?(-?[\d.,]+|an?\b|eine?\b)\s*([a-zäöüß°²/ €£$]{1,24}?)\s+(?:to|in|into|as|nach|zu)\s+([a-zäöüß°²/ €£$]{1,24}?)(?:\s+(?:um|umrechnen|please|bitte))?[?.!]*$")
});
static HOW_MANY: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:jai\s*,?\s*)?(?:how many|wie ?viele?)\s+([a-zäöüß°²/ €£$]{1,24}?)\s+(?:are (?:there )?in|is in|are|is|in|sind in|sind|ist|hat|haben)\s+(?:an?\s+|ein(?:e[rm]?)?\s+)?(-?[\d.,]*)\s*([a-zäöüß°²/ €£$]{1,24}?)[?.!]*$")
});

/// Figures for what he said, "3 and a half hours" and "an hour and a half" as 3.5 and 1.5 hours.
pub(crate) fn figures(text: &str) -> String {
    static HALVES: LazyLock<[Regex; 3]> = LazyLock::new(|| {
        [re(r"\b(\d+) and a half\b"), re(r"\ban? ([a-z]+[a-rt-z]) and a half\b"), re(r"\b(\d+) (hours?|minutes?|days?|weeks?|months?|years?|miles?|met(?:er|re)s?|kilos?|lit(?:er|re)s?) and a half\b")]
    });
    let lower = text.trim().trim_end_matches(['?', '!', '.']).to_lowercase();
    let said = as_digits(&fix_commas(&lower, in_german(&lower)));
    let said = HALVES[2].replace_all(&said, "${1}.5 ${2}");
    HALVES[1].replace_all(&HALVES[0].replace_all(&said, "${1}.5"), "1.5 ${1}s").into_owned()
}

/// Two of a way, a speed and a time make the third, a download's size and its speed how long it
/// takes: "how long does it take to drive 120 km at 80 km/h?", "how fast is 90 km in 45 minutes?",
/// "how long does a 50 GB download take at 100 megabits?"
fn answer_motion(text: &str) -> Option<String> {
    static ASKED: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:(how long|how many (?:hours|minutes)|how much time|wie lange)|(how fast|(?:what|which|average) speed|wie schnell)|(how far|how many (?:km|kilomet\w+|miles)|wie weit|wie viele? (?:km|kilometer))\b)"));
    static AN_HOUR: LazyLock<Regex> = LazyLock::new(|| re(r"\b(km|kilomet(?:er|re)s?|kilometern?|miles?|meilen?) (?:per|an|a|pro|die|in der) (?:hour|stunde)\b"));
    static MEASURE: LazyLock<Regex> = LazyLock::new(|| re(r"\b(\d+(?:\.\d+)?)[ -]?(?:(k|m|g)(?:ilo|ega|iga)?(?:bits?|bps)|(km/h|[a-zäöü]+))((?: ?/ ?s| per second| a second| pro sekunde)\b)?"));
    let said = AN_HOUR.replace_all(&figures(text), |c: &regex::Captures| if c[1].starts_with('k') { "km/h" } else { "mph" }.to_string()).into_owned();
    // ("100 km at 50 km/h and then 100 km at 100", "with a break of half an hour", "there and back":
    // more than one leg. "6 minutes per km" is no time of the whole way.)
    static PAUSE: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"\b(?:breaks?|pauses?|stops?|rests?|pausen?|rast|there and back|back and forth|each way|both ways|(?:round|return) trip|twice|(?:2|two) times|hin und (?:her|zurück)|zweimal|",
            r"(?:hours?|minutes?|mins?|seconds?|stunden?|minuten?|sekunden?) (?:per|an?|each|pro|je|for each|für jeden) (?:km|kilomet\w+|miles?|meilen?|laps?|runden?))\b"
        ))
    });
    let asked = ASKED.captures(&said).filter(|_| !PAUSE.is_match(&said))?;
    let (mut way, mut speed, mut time, mut size, mut rate) = (None, None, 0., None, None);
    let mut miles = false;
    for c in MEASURE.captures_iter(&said) {
        let n: f64 = c[1].parse().ok()?;
        if let Some(bits) = c.get(2) {
            if rate.replace(n / 8. * match bits.as_str() { "k" => 1e3, "m" => 1e6, _ => 1e9 }).is_some() {
                return None;
            }
            continue;
        }
        let name = match &c[3] {
            "gig" | "gigs" => "gb",
            "megs" | "meg" => "mb",
            "std" => "h",
            name => name,
        };
        let Some(unit) = unit(name) else { continue };
        let value = n * unit.factor;
        let one = match unit.dim {
            Dim::Length => &mut way,
            Dim::Speed => &mut speed,
            Dim::Time => {
                time += value;
                continue;
            }
            Dim::Data if c.get(4).is_some() => &mut rate,
            Dim::Data => &mut size,
            _ => continue,
        };
        if one.replace(value).is_some() {
            return None;
        }
        miles |= unit.display.starts_with("miles");
    }
    let (unit, each) = if miles { (1609.344, "mile") } else { (1000., "kilometre") };
    let shown = |value: f64| format_number((value * 10.).round() / 10.);
    let long = |secs: f64| crate::reminders::spoken_duration(if secs < 120. { secs.round() as i64 } else { (secs / 60.).round() as i64 * 60 });
    Some(match (asked.get(1), asked.get(2), way, speed.filter(|speed| *speed > 0.), size, rate.filter(|rate| *rate > 0.)) {
        (Some(_), _, Some(way), Some(speed), _, _) => format!("{}, Sir.", capitalise(&long(way / speed))),
        (Some(_), _, _, _, Some(size), Some(rate)) => format!("{} at full speed, Sir.", capitalise(&long(size / rate))),
        (_, Some(_), Some(way), ..) if time > 0. => format!("That is {} {each}s per hour, Sir.", shown(way / unit / (time / 3600.))),
        (_, Some(_), _, _, Some(size), _) if time > 0. => format!("That is {} megabits per second, Sir.", shown(size * 8. / 1e6 / time)),
        (None, None, _, Some(speed), ..) if time > 0. => format!("{} {each}s, Sir.", shown(speed * time / unit)),
        _ => return None,
    })
}

/// "convert 5 miles to km", "100 F in C", "how many grams in 3 pounds".
pub fn answer_conversion(text: &str) -> Option<String> {
    let lower = figures(text);
    let (value, from, to) = if let Some(c) = CONVERT.captures(&lower) {
        (if c[1].starts_with(char::is_alphabetic) { 1.0 } else { c[1].parse::<f64>().ok()? }, c[2].trim().to_string(), c[3].trim().to_string())
    } else {
        let c = HOW_MANY.captures(&lower)?;
        let v = if c[2].is_empty() { 1.0 } else { c[2].parse::<f64>().ok()? };
        (v, c[3].trim().to_string(), c[1].trim().to_string())
    };
    if let Some(line) = money(value, &from, &to, chrono::Local::now().date_naive()) {
        return Some(line);
    }
    let (out, from_name, to_name) = convert(value, &from, &to).ok()?;
    // ("1 inch", "1 foot", "1 mile per hour".)
    let plural = |n: f64, name: &str| {
        let (unit, rest) = name.split_at(name.find(" per ").unwrap_or(name.len()));
        match unit {
            _ if (n - 1.0).abs() > 1e-9 => name.to_string(),
            "inches" => "inch".to_string(),
            _ => unit.replace("feet", "foot").trim_end_matches('s').to_string() + rest,
        }
    };
    // (A temperature to a tenth of a degree: "22.222 degrees" is nothing anyone says.)
    let digits = if to_name.starts_with("degrees") || to_name == "kelvin" { 10.0 } else { 1000.0 };
    Some(format!(
        "{} {} is {} {}, Sir.",
        format_number(value),
        if from_name.starts_with("degrees") || from_name == "kelvin" { from_name.to_string() } else { plural(value, from_name) },
        format_number((out * digits).round() / digits),
        if to_name.starts_with("degrees") || to_name == "kelvin" { to_name.to_string() } else { plural(out, to_name) },
    ))
}

// ----------------------------------------------------------------------- currencies ----

/// (ECB code, the names he says, the name said back.) "Pounds" is money only beside another currency.
const CURRENCIES: &[(&str, &[&str], &str)] = &[
    ("EUR", &["eur", "euro", "euros", "€"], "euros"),
    ("USD", &["usd", "dollar", "dollars", "us dollar", "us dollars", "$", "us-dollar"], "US dollars"),
    ("GBP", &["gbp", "pound", "pounds", "british pounds", "pound sterling", "pfund", "britische pfund", "£"], "pounds"),
    ("CHF", &["chf", "swiss franc", "swiss francs", "franken", "schweizer franken"], "Swiss francs"),
    ("JPY", &["jpy", "yen"], "yen"),
    ("CNY", &["cny", "yuan", "renminbi"], "yuan"),
    ("PLN", &["pln", "zloty", "złoty"], "zloty"),
    ("CZK", &["czk", "czech koruna", "czech crowns", "tschechische kronen"], "Czech crowns"),
    ("SEK", &["sek", "swedish krona", "swedish kronor", "schwedische kronen"], "Swedish kronor"),
    ("NOK", &["nok", "norwegian krone", "norwegian kroner", "norwegische kronen"], "Norwegian kroner"),
    ("DKK", &["dkk", "danish krone", "danish kroner", "dänische kronen"], "Danish kroner"),
    ("CAD", &["cad", "canadian dollar", "canadian dollars", "kanadische dollar"], "Canadian dollars"),
    ("AUD", &["aud", "australian dollar", "australian dollars", "australische dollar"], "Australian dollars"),
    ("TRY", &["lira", "turkish lira", "türkische lira"], "Turkish lira"),
    ("HUF", &["huf", "forint"], "forint"),
    ("INR", &["inr", "rupee", "rupees", "rupien"], "rupees"),
    ("KRW", &["krw", "won"], "won"),
];

/// The European Central Bank's reference rates: the day they are for, and units per euro.
static RATES: std::sync::RwLock<Option<(chrono::NaiveDate, Vec<(String, f64)>)>> = std::sync::RwLock::new(None);

fn currency(name: &str) -> Option<(&'static str, &'static str)> {
    let n = name.trim().trim_end_matches(['.', '?', '!']).to_lowercase();
    let n = n.strip_prefix("the ").unwrap_or(&n).trim();
    CURRENCIES.iter().find(|(_, names, _)| names.contains(&n)).map(|(code, _, said)| (*code, *said))
}

/// "EUR" → "euros".
pub(crate) fn money_said(code: &str) -> Option<&'static str> {
    CURRENCIES.iter().find(|(known, ..)| *known == code).map(|(.., said)| *said)
}

/// The day and rates of `eurofxref-daily.xml`.
pub fn parse_ecb(xml: &str) -> Option<(chrono::NaiveDate, Vec<(String, f64)>)> {
    static DAY: LazyLock<Regex> = LazyLock::new(|| re(r"time='(\d{4}-\d{2}-\d{2})'"));
    static RATE: LazyLock<Regex> = LazyLock::new(|| re(r"currency='([A-Z]{3})'\s+rate='([\d.]+)'"));
    let day = chrono::NaiveDate::parse_from_str(&DAY.captures(xml)?[1], "%Y-%m-%d").ok()?;
    let rates: Vec<(String, f64)> = RATE.captures_iter(xml).filter_map(|c| Some((c[1].to_string(), c[2].parse().ok().filter(|r: &f64| *r > 0.0)?))).collect();
    (!rates.is_empty()).then_some((day, rates))
}

/// Keeps the rates for the conversions (and in the kit store, for the next start offline).
pub fn set_rates(day: chrono::NaiveDate, rates: Vec<(String, f64)>, keep: bool) {
    if keep {
        let _ = crate::kit::put("fx_rates", "ecb", &serde_json::json!({ "day": day.to_string(), "rates": rates }));
    }
    *RATES.write().unwrap_or_else(|e| e.into_inner()) = Some((day, rates));
}

/// The day of the rates at hand (loaded from the kit store the first time).
pub fn rates_day() -> Option<chrono::NaiveDate> {
    if RATES.read().unwrap_or_else(|e| e.into_inner()).is_none() {
        let kept = crate::kit::get("fx_rates", "ecb")?;
        let day = chrono::NaiveDate::parse_from_str(kept["day"].as_str()?, "%Y-%m-%d").ok()?;
        let rates = serde_json::from_value(kept["rates"].clone()).ok()?;
        set_rates(day, rates, false);
    }
    RATES.read().unwrap_or_else(|e| e.into_inner()).as_ref().map(|(day, _)| *day)
}

/// "50 dollars in euros" at the ECB's rate; the rate's day is said once it is days old.
fn money(value: f64, from: &str, to: &str, today: chrono::NaiveDate) -> Option<String> {
    let ((from_code, from_said), (to_code, to_said)) = (currency(from)?, currency(to)?);
    // (Money it is: without a rate the model made one up.)
    let Some(day) = rates_day() else { return Some("I have no exchange rates yet, Sir.".into()) };
    let per_euro = |code: &str| -> Option<f64> { if code == "EUR" { Some(1.0) } else { RATES.read().ok()?.as_ref()?.1.iter().find(|(c, _)| c == code).map(|(_, r)| *r) } };
    let out = value / per_euro(from_code)? * per_euro(to_code)?;
    // (Fridays' rates serve the weekend; older than that is worth saying.)
    let when = if (today - day).num_days() > 3 { format!(", at the rate of {}", day.format("%-d %B")) } else { String::new() };
    let one = if (value - 1.0).abs() < 1e-9 { from_said.trim_end_matches('s') } else { from_said };
    Some(format!("{} {one} is {out:.2} {to_said}{when}, Sir.", format_number(value)))
}

// ---------------------------------------------------------------------------- dates ----

pub(crate) const MONTHS: [(&str, u32); 27] = [
    ("january", 1), ("february", 2), ("march", 3), ("april", 4), ("may", 5), ("june", 6), ("july", 7), ("august", 8), ("september", 9), ("october", 10),
    ("november", 11), ("december", 12), ("januar", 1), ("februar", 2), ("märz", 3), ("maerz", 3), ("mai", 5), ("juni", 6), ("juli", 7), ("oktober", 10),
    ("dezember", 12), ("jänner", 1), ("jan", 1), ("feb", 2), ("aug", 8), ("sept", 9), ("dec", 12),
];
/// Days everybody calls by name: (name, month, day).

/// "the 3rd of March", "the 10th of April 2027".
pub(crate) fn spoken_date(date: chrono::NaiveDate, today: chrono::NaiveDate) -> String {
    use chrono::Datelike;
    const NAMES: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    let day = date.day();
    let suffix = match (day % 10, day % 100) {
        (1, n) if n != 11 => "st",
        (2, n) if n != 12 => "nd",
        (3, n) if n != 13 => "rd",
        _ => "th",
    };
    let year = if date.year() == today.year() { String::new() } else { format!(" {}", date.year()) };
    format!("the {day}{suffix} of {}{year}", NAMES[date.month0() as usize])
}

/// A date as Sir says it: "March 3rd", "the 10th of April 2027", "3. März", "10.04.",
/// "2026-12-24", "tomorrow", "Christmas". Without a year: this year's (`after`: the next one on
/// or after that day). (the date, whether a year was given)
pub(crate) fn parse_date(phrase: &str, today: chrono::NaiveDate, after: Option<chrono::NaiveDate>) -> Option<(chrono::NaiveDate, bool)> {
    use chrono::{Datelike, NaiveDate};
    let s: String = phrase.to_lowercase().replace(['’', '\''], "").chars().map(|c| if c.is_alphanumeric() || c == '.' || c == '-' { c } else { ' ' }).collect();
    let s = s.split_whitespace().filter(|w| !matches!(*w, "the" | "of" | "dem" | "den" | "der" | "am" | "on" | "zum")).collect::<Vec<_>>().join(" ");
    // ("Christmas this year", "my birthday on the 12th of May".)
    static MINE: LazyLock<Regex> = LazyLock::new(|| re(r"^my (?:\w+ )?(?:birthday|anniversary) (?:its |it is |is )?"));
    let s = MINE.replace(s.trim_end_matches('.').trim(), "");
    let s = s.strip_suffix(" this year").or(s.strip_suffix(" dieses jahr")).unwrap_or(&s);
    match s {
        "today" | "heute" | "now" => return Some((today, true)),
        "tomorrow" | "morgen" => return today.succ_opt().map(|d| (d, true)),
        "yesterday" | "gestern" => return today.pred_opt().map(|d| (d, true)),
        _ => {}
    }
    // The year to take when none is said: this one, or the first that puts the day on or
    // after `after`.
    let place = |month: u32, day: u32, year: Option<i32>| -> Option<(NaiveDate, bool)> {
        match year {
            Some(y) => NaiveDate::from_ymd_opt(y, month, day).map(|d| (d, true)),
            None => {
                let this = NaiveDate::from_ymd_opt(today.year(), month, day)?;
                let date = match after {
                    Some(floor) if this < floor => (floor.year()..=floor.year() + 1).filter_map(|y| NaiveDate::from_ymd_opt(y, month, day)).find(|d| *d >= floor)?,
                    _ => this,
                };
                Some((date, false))
            }
        }
    };
    if crate::sums::feast(s, today.year()).is_some() {
        let floor = after.unwrap_or(NaiveDate::MIN);
        return (today.year()..=today.year().max(floor.year()) + 1).filter_map(|year| crate::sums::feast(s, year)).map(|(_, date)| date).find(|date| *date >= floor).map(|date| (date, false));
    }
    static ISO: LazyLock<Regex> = LazyLock::new(|| re(r"^(\d{4})-(\d{1,2})-(\d{1,2})$"));
    static DOTTED: LazyLock<Regex> = LazyLock::new(|| re(r"^(\d{1,2})\.\s?(\d{1,2})\.?\s?(\d{4})?$"));
    static WORDED: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(\d{1,2})(?:st|nd|rd|th|\.)?\s+([a-zä]+)|([a-zä]+)\s+(\d{1,2})(?:st|nd|rd|th|\.)?)(?:\s+(\d{4}))?$"));
    if let Some(c) = ISO.captures(s) {
        return place(c[2].parse().ok()?, c[3].parse().ok()?, c[1].parse().ok());
    }
    if let Some(c) = DOTTED.captures(s) {
        return place(c[2].parse().ok()?, c[1].parse().ok()?, c.get(3).and_then(|y| y.as_str().parse().ok()));
    }
    let spelled = ordinal_digits(s);
    // ("The 23rd of this month".)
    static OF_MONTH: LazyLock<Regex> = LazyLock::new(|| re(r"^(\d{1,2})(?:st|nd|rd|th|\.)?\s+(?:in\s+)?(this|next|last|diese[sn]|nächsten|letzten)\s+(?:month|monate?s?)$"));
    if let Some(c) = OF_MONTH.captures(&spelled) {
        let (first, one) = (today.with_day(1)?, chrono::Months::new(1));
        let month = match &c[2] {
            "next" | "nächsten" => first.checked_add_months(one)?,
            "last" | "letzten" => first.checked_sub_months(one)?,
            _ => first,
        };
        return month.with_day(c[1].parse().ok()?).map(|date| (date, true));
    }
    let c = WORDED.captures(&spelled)?;
    let (day, month) = match (c.get(1), c.get(2), c.get(3), c.get(4)) {
        (Some(d), Some(m), _, _) => (d.as_str(), m.as_str()),
        (_, _, Some(m), Some(d)) => (d.as_str(), m.as_str()),
        _ => return None,
    };
    let month = MONTHS.iter().find(|(name, _)| *name == month)?.1;
    place(month, day.parse().ok()?, c.get(5).and_then(|y| y.as_str().parse().ok()))
}

/// "The first of January", "der zwölfte Mai": a day said in words, as its number ("1th").
pub(crate) fn ordinal_digits(phrase: &str) -> String {
    const ENGLISH: [&str; 31] = [
        "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth", "tenth", "eleventh", "twelfth", "thirteenth", "fourteenth", "fifteenth", "sixteenth", "seventeenth",
        "eighteenth", "nineteenth", "twentieth", "twenty first", "twenty second", "twenty third", "twenty fourth", "twenty fifth", "twenty sixth", "twenty seventh", "twenty eighth", "twenty ninth",
        "thirtieth", "thirty first",
    ];
    const GERMAN: [&str; 31] = [
        "erste", "zweite", "dritte", "vierte", "fünfte", "sechste", "siebte", "achte", "neunte", "zehnte", "elfte", "zwölfte", "dreizehnte", "vierzehnte", "fünfzehnte", "sechzehnte", "siebzehnte", "achtzehnte",
        "neunzehnte", "zwanzigste", "einundzwanzigste", "zweiundzwanzigste", "dreiundzwanzigste", "vierundzwanzigste", "fünfundzwanzigste", "sechsundzwanzigste", "siebenundzwanzigste", "achtundzwanzigste",
        "neunundzwanzigste", "dreißigste", "einunddreißigste",
    ];
    let mut spoken = format!(" {} ", phrase.to_lowercase().replace('-', " "));
    // (The compounds first: "twenty first" is no "first".)
    for (at, word) in ENGLISH.iter().enumerate().rev() {
        spoken = spoken.replace(&format!(" {word} "), &format!(" {}th ", at + 1));
    }
    for (at, word) in GERMAN.iter().enumerate() {
        for ending in ["", "n", "r"] {
            spoken = spoken.replace(&format!(" {word}{ending} "), &format!(" {}th ", at + 1));
        }
    }
    spoken.trim().to_string()
}

/// The next Saturday from `today` on, today itself among them ("the weekend" is its Saturday).
fn next_day(phrase: &str, today: chrono::NaiveDate) -> Option<chrono::NaiveDate> {
    let name = phrase.trim_start_matches("the ").trim_start_matches("next ");
    let day = if matches!(name, "weekend" | "wochenende") { chrono::Weekday::Sat } else { crate::pim::weekday_named(name)? };
    Some(today + chrono::Duration::days(i64::from((day.num_days_from_monday() + 7 - chrono::Datelike::weekday(&today).num_days_from_monday()) % 7)))
}

/// "How many days are there between March 3rd and April 10th?", "how many days until
/// Christmas?", "wie viele Tage bis zum 24.12.?", "what day of the week is the 24th of
/// December?": counted on the calendar (a language model guesses these, and guessed 28 for 38).
pub fn answer_dates(text: &str, today: chrono::NaiveDate) -> Option<String> {
    use chrono::Datelike;
    static BETWEEN: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:jai\s*,?\s*)?(?:how many|wie ?viele?)\s+(days|weeks|tage|wochen)\s+(?:are\s+there\s+|are\s+|is\s+it\s+|sind\s+es\s+|liegen\s+)?(?:between|from|zwischen|von)\s+(.+?)\s+(?:and|to|until|till|und|bis)\s+(.+?)[?.!]*$")
    });
    static UNTIL: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:jai\s*,?\s*)?(?:how many|wie ?viele?)\s+(days|weeks|tage|wochen)\s+(?:are\s+there\s+|are\s+|is\s+it\s+|sind\s+es\s+)?(?:left\s+|noch\s+)?(?:until|till|to|before|bis zum|bis zu|bis)\s+(.+?)[?.!]*$|^(?:jai\s*,?\s*)?how long\s+(?:is it\s+)?(?:until|till)\s+(.+?)[?.!]*$")
    });
    static WEEKDAY: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:jai\s*,?\s*)?(?:what|which)\s+(?:day of the week|weekday|day)\s+(?:is|was|will be|will)\s+(?:it\s+on\s+|on\s+)?(.+?)(?:\s+be)?[?.!]*$|^(?:jai\s*,?\s*)?(?:welcher|was für ein)\s+(?:wochentag|tag)\s+(?:ist|war)\s+(?:der\s+|am\s+)?(.+?)[?.!]*$|^(?:on\s+)?(?:what|which)\s+(?:day(?:\s+of\s+the\s+week)?|weekday)\s+(?:does|did|will|is)\s+(.+?)\s+(?:fall|land|falls|falling|be)(?:\s+on)?(?:\s+this\s+year)?[?.!]*$|^(?:on\s+)?(?:what|which)\s+(?:day(?:\s+of\s+the\s+week)?|weekday)\s+(?:is|was)\s+(.+?)\s+on[?.!]*$|^auf\s+welchen\s+(?:wochen)?tag\s+(?:fällt|fiel)\s+(?:der\s+|dieses\s+jahr\s+)?(.+?)(?:\s+dieses\s+jahr)?[?.!]*$|^(?:the\s+)?(.+?)\s+is\s+(?:what|which)\s+(?:day(?:\s+of\s+the\s+week)?|weekday)[?.!]*$")
    });
    let lower = text.trim().to_lowercase();
    let count = |days: i64, unit: &str| -> String {
        if unit.starts_with('w') {
            let (weeks, rest) = (days / 7, days % 7);
            match (weeks, rest) {
                (w, 0) => format!("{w} week{}", if w == 1 { "" } else { "s" }),
                (0, d) => format!("{d} day{}", if d == 1 { "" } else { "s" }),
                (w, d) => format!("{w} week{} and {d} day{}", if w == 1 { "" } else { "s" }, if d == 1 { "" } else { "s" }),
            }
        } else {
            format!("{days} day{}", if days == 1 { "" } else { "s" })
        }
    };
    if let Some(c) = BETWEEN.captures(&lower) {
        let (from, _) = parse_date(&c[2], today, None)?;
        let (to, _) = parse_date(&c[3], today, Some(from))?;
        let days = (to - from).num_days().abs();
        return Some(format!("There {} {} between {} and {}, Sir.", if days == 1 { "is" } else { "are" }, count(days, &c[1]), spoken_date(from, today), spoken_date(to, today)));
    }
    if let Some(c) = UNTIL.captures(&lower) {
        let unit = c.get(1).map_or("days", |m| m.as_str());
        let phrase = c.get(2).or(c.get(3))?.as_str();
        // ("How many days until my exam?": a countdown of his own.)
        if let Some((name, date)) = crate::countdowns::kept(phrase) {
            let days = (date - today).num_days().max(0);
            return Some(if days == 0 { format!("{} is today, Sir.", capitalise(&name)) } else { format!("{} until {name}, Sir ({}).", capitalise(&count(days, unit)), spoken_date(date, today)) });
        }
        let (date, dated) = parse_date(phrase, today, Some(today)).or_else(|| crate::sums::season_begins(phrase, today).map(|date| (date, false))).or_else(|| next_day(phrase, today).map(|date| (date, false)))?;
        let days = (date - today).num_days();
        return Some(match days {
            0 => "That is today, Sir.".to_string(),
            d if d < 0 && dated => format!("{} was {} ago, Sir.", capitalise(&spoken_date(date, today)), count(-d, unit)),
            d => format!("{} until {}, Sir.", capitalise(&count(d.abs(), unit)), spoken_date(date, today)),
        });
    }
    // "Is the 22nd a Wednesday?", "is Christmas on a Friday?"
    static IS_IT: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:jai\s*,?\s*)?(?:is|ist)\s+(?:der\s+)?(.+?)\s+(?:on\s+a\s+|an?\s+|ein(?:en)?\s+|auf\s+einen\s+)?(monday|tuesday|wednesday|thursday|friday|saturday|sunday|montag|dienstag|mittwoch|donnerstag|freitag|samstag|sonntag)[?.!]*$"));
    let named = |phrase: &str| crate::sums::feast(phrase.trim(), today.year()).is_some();
    let dated = |c: &regex::Captures| ordinal_digits(&c[1]).contains(|ch: char| ch.is_ascii_digit()) || named(&c[1]);
    let floor = |phrase: &str| if named(phrase) { today } else { today - chrono::Duration::days(31) };
    // (Asked on the 5th of January, "the 31st of December" is last week's.)
    let just_gone = |phrase: &str, (date, said): (chrono::NaiveDate, bool)| (date.with_year(date.year() - 1).filter(|last| !said && *last >= floor(phrase)).unwrap_or(date), said);
    if let Some((c, (date, _))) = IS_IT.captures(&lower).filter(dated).and_then(|c| parse_date(&c[1], today, Some(floor(&c[1]))).map(|found| just_gone(&c[1], found)).or_else(|| Some((crate::pim::parse_day(ordinal_digits(&c[1]).trim_start_matches("the "), today)?, false))).map(|date| (c, date))) {
        let yes = crate::pim::weekday_named(&c[2]) == Some(date.weekday());
        // (Asked on Christmas Day, "the 24th of December" is yesterday and not next year's.)
        return Some(format!("{}, Sir: {} {} a {}.", if yes { "Yes" } else { "No" }, spoken_date(date, today), if date < today { "was" } else { "is" }, date.format("%A")));
    }
    let c = WEEKDAY.captures(&lower)?;
    let phrase = c.iter().skip(1).flatten().next()?.as_str();
    let falls = |date: chrono::NaiveDate| {
        let weekday = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"][date.weekday().num_days_from_monday() as usize];
        format!("{} {} a {weekday}, Sir.", capitalise(&spoken_date(date, today)), if date < today { "was" } else { "is" })
    };
    // ("On what day does Christmas fall this year?", the day after it too: that one.)
    let of_a_year = [(" this year", 0), (" dieses jahr", 0), (" next year", 1), (" nächstes jahr", 1), (" last year", -1), (" letztes jahr", -1)].iter().find(|(said, _)| lower.contains(said)).and_then(|(said, years)| crate::sums::feast(phrase.trim().trim_end_matches(said), today.year() + years));
    if let Some((_, date)) = of_a_year {
        return Some(falls(date));
    }
    // ("What day is it today" is the date's own question.)
    if !ordinal_digits(phrase).chars().any(|ch| ch.is_ascii_digit()) && !named(phrase) && !matches!(phrase.trim(), "tomorrow" | "morgen" | "yesterday" | "gestern") {
        return None;
    }
    // ("What day is Halloween?", asked in December: the next one's.)
    let next = named(phrase) && !lower.contains(" was ") && !lower.contains(" war ");
    parse_date(phrase, today, next.then_some(today)).map(|(date, _)| falls(date))
}

fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// "… to five decimal places", "… auf 3 Nachkommastellen": (what is left to calculate, how
/// many places).
fn decimal_places(text: &str) -> Option<(String, usize)> {
    static PLACES: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(.+?)\s*,?\s+(?:rounded\s+)?(?:to|with|auf|mit)\s+(\d{1,2}|one|two|three|four|five|six|seven|eight|nine|ten|eine|zwei|drei|vier|fünf|sechs)\s+(?:decimal places?|decimals|decimal digits|places after the (?:decimal )?point|nachkommastellen|stellen nach dem komma)[?.!]*$")
    });
    let lower = text.trim().to_lowercase();
    let c = PLACES.captures(&lower)?;
    let places = c[2].parse::<usize>().ok().or_else(|| ["one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten"].iter().position(|w| *w == &c[2]).map(|i| i + 1)).or_else(|| ["eine", "zwei", "drei", "vier", "fünf", "sechs"].iter().position(|w| *w == &c[2]).map(|i| i + 1))?;
    Some((c[1].to_string(), places.min(12)))
}

/// The question without its manners: "Hey, can you tell me what 17 times 24 is?" → "what is
/// 17 times 24".
fn plain_question(text: &str) -> String {
    static LEAD: LazyLock<Regex> = LazyLock::new(|| {
        re(r"(?i)^(?:(?:hey|so|ok|okay|and|well|now|jai|sir|quick (?:one|question)|please|(?:can|could|would) you(?: please| quickly)?|kannst du(?: mir)?(?: bitte| mal)*|tell me|sag mir|sagen|und|also|(?:show|give) me the (?:answer|result)(?: to| for| of)?|(?:what(?:'?s| is) )?the answer (?:to|for)|solve)[\s,:]+)+")
    });
    // ("Can you do nine plus two?")
    static DO: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^do\s+((?:\d|(?:one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|twenty|thirty|fifty)\b).*)$"));
    static TAIL: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)(?:[\s,]+(?:again|for me|please|roughly|real quick|quickly|nochmal|bitte))+\s*[?.!]*$"));
    static WHAT_X_IS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:what|was)\s+((?:-?\d|half |double |twice |triple |(?:an?|the) \w+ of -?\d|(?:die |das |ein )?(?:hälfte|doppelte|dreifache|drittel|viertel) ).*?)\s+(?:is|are|equals|ist|sind|ergibt)(\s+in\s+.+?)?\s*[?.!]*$"));
    let plain = DO.replace(&TAIL.replace(&LEAD.replace(text.trim(), ""), ""), "$1").into_owned();
    WHAT_X_IS.replace(&plain, "what is $1$2").into_owned()
}

/// Calculation, conversion or a count of days, answered in character; None when the text is
/// none of them.
pub fn try_answer(text: &str) -> Option<String> {
    let plain = plain_question(text);
    let text = plain.as_str();
    let today = chrono::Local::now().date_naive();
    if let Some(line) = crate::sums::until_the_day(text, chrono::Local::now().naive_local()).or_else(|| answer_dates(text, today)).or_else(|| crate::sums::answer(text, today)).or_else(|| crate::countries::answer(text)) {
        return Some(line);
    }
    if let Some(line) = answer_motion(text).or_else(|| answer_conversion(text)) {
        return Some(line);
    }
    // "… to five decimal places": exactly that many, however the rounding falls.
    if let Some((rest, places)) = decimal_places(text) {
        // ("Round 3.14159 to two decimals": a figure and no sum.)
        let rest = ["round ", "runde "].iter().find_map(|round| rest.strip_prefix(round)).unwrap_or(&rest);
        let (spoken, value) = fix_commas(rest, in_german(text)).parse().ok().map(|value| (format!("{rest} rounded"), value)).or_else(|| answer_math(rest))?;
        return Some(sentence(&spoken, &format!("{value:.places$}")));
    }
    let Some((spoken, value)) = answer_math(text) else { return crate::sums::discounted(text) };
    // ("10 percent off 40 dollars" is money too.)
    let money = [" dollars", " euros", " pounds"].into_iter().find(|money| spoken.ends_with(money)).unwrap_or("");
    Some(sentence(&spoken, &(format_number(value) + money)))
}

/// The answer as a sentence: "The square root of 144 is 12, Sir."
fn sentence(spoken: &str, value: &str) -> String {
    let mut letters = spoken.chars();
    let head: String = letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default();
    format!("{head} is {value}, Sir.")
}

// -------------------------------------------------------------------------- equations ----

static EQUATION: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:jai\s*,?\s*)?(?:(?:is|ist)\s+x\s*=\s*(?P<v>-?[\d.]+)\s+(?:right|correct|a\s+solution|the\s+solution|richtig|korrekt|eine\s+lösung|die\s+lösung)\s+(?:for|of|to|in|für|von|bei)\s+|(?:check|prüfe?|teste?)\s+x\s*=\s*(?P<w>-?[\d.]+)\s+(?:for|in|against|für|bei)\s+|(?:solve|löse|loese|(?:what\s+is|whats)\s+x\s+(?:if|when|in|for)|was\s+ist\s+x\s+(?:wenn|bei|in|für))\s+(?:the\s+equation\s+|die\s+gleichung\s+)?)(?P<eq>[^=]+=[^=]+?)[?.!]*$")
});

/// "3x + 5 = 20" as the parser reads it: words to signs, "3x" → "3*x", "2(x+1)" → "2*(x+1)".
fn equation_signs(text: &str) -> String {
    static TIMES_X: LazyLock<Regex> = LazyLock::new(|| re(r"(\d|\))\s*(x|\()"));
    let mut s = format!(" {} ", fix_commas(&text.to_lowercase(), in_german(text)));
    for (from, to) in [
        (" is equal to ", " = "), (" equal to ", " = "), (" equals ", " = "), (" ist gleich ", " = "), (" gleich ", " = "), (" plus ", " + "), (" minus ", " - "),
        (" zero ", " 0 "), (" null ", " 0 "), (" squared ", "^2 "), (" to the power of ", "^"), (" to the power ", "^"), (" quadrat ", "^2 "), (" zum quadrat ", "^2 "), (" hoch ", "^"), ("²", "^2"), (" times ", " * "), (" mal ", " * "), (" divided by ", " / "), (" geteilt durch ", " / "), (" durch ", " / "), ("×", "*"), ("·", "*"), ("−", "-"), ("÷", "/"),
    ] {
        s = s.replace(from, to);
    }
    TIMES_X.replace_all(s.trim(), "$1*$2").into_owned()
}

/// "Is x = 5 right for 3x + 5 = 20", "solve 2(x + 1) = x + 7", "ist x = 4 richtig für 3x + 5 = 20":
/// the equation, and the value to check. Only equations in x, of numbers and + - * / ^ ( ).
pub fn equation_command(original: &str) -> Option<serde_json::Value> {
    let lower = original.to_lowercase();
    let mut signs = String::new();
    if !lower.contains('=') && !lower.contains("equal") && !lower.contains("gleich") {
        // ("Solve x squared minus 5x plus 6", "what are the roots of x² - 4?": equal to nothing.)
        static ROOTS: LazyLock<Regex> = LazyLock::new(|| {
            re(r"^(?:jai\s*,?\s*)?(?:(?P<solve>solve|löse|loese)|(?:(?:what\s+are|whats|what\s+is|find|give\s+me|calculate|berechne|was\s+sind|bestimme)\s+)?(?:the\s+|die\s+)?(?:roots?|zeros|solutions|nullstellen|lösungen)\s+(?:of|to|von))\s+(?P<side>\S.*?)[?.!]*$")
        });
        let c = ROOTS.captures(&lower)?;
        let side = equation_signs(&c["side"]);
        if !side.contains('x') || c.name("solve").is_some() && !side.contains('^') {
            return None;
        }
        signs = format!("{} {side} = 0", if ["lös", "loes", "nullst", "berech", "bestimm", "was s"].iter().any(|w| lower.contains(w)) { "löse" } else { "solve" });
    }
    if signs.is_empty() {
        signs = equation_signs(original.trim());
    }
    let c = EQUATION.captures(&signs)?;
    let eq = c.name("eq")?.as_str().trim().to_string();
    let fits = eq.contains('x') && eq.chars().all(|ch| ch.is_ascii_digit() || " .+-*/^()x=".contains(ch));
    let check = c.name("v").or(c.name("w")).and_then(|v| v.as_str().parse::<f64>().ok());
    let german = ["ist ", "prüf", "test", "lös", "loes", "was "].iter().any(|w| signs.starts_with(w));
    fits.then(|| serde_json::json!({"equation": eq, "check": check, "german": german}))
}

/// One side `a·x + b` of an equation: (a, b), or None when it is not of the first degree.
fn linear(side: &str) -> Option<(f64, f64)> {
    let at = |x: f64| evaluate(&side.replace('x', &format!("({x})"))).ok();
    let (b, one) = (at(0.0)?, at(1.0)?);
    let a = one - b;
    let near = |p: f64, q: f64| (p - q).abs() <= 1e-9 * (1.0 + p.abs().max(q.abs()));
    (near(at(2.0)?, 2.0 * a + b) && near(at(-3.0)?, b - 3.0 * a)).then_some((a, b))
}

/// The two sides brought together, a·x² + b·x + c = 0: (a, b, c), or None where it is of a higher degree.
fn second_degree(left: &str, right: &str) -> Option<(f64, f64, f64)> {
    let side = |side: &str, x: f64| evaluate(&side.replace('x', &format!("({x})"))).ok();
    let at = |x: f64| Some(side(left, x)? - side(right, x)?);
    let (c, one, minus) = (at(0.0)?, at(1.0)?, at(-1.0)?);
    let (a, b) = ((one + minus) / 2.0 - c, (one - minus) / 2.0);
    let fits = |x: f64| at(x).is_some_and(|v| (v - (a * x * x + b * x + c)).abs() <= 1e-9 * (1.0 + v.abs()));
    [2.0, -3.0, 5.0].into_iter().all(fits).then_some((a, b, c))
}

/// An equation of the second degree by the p-q formula: (the steps, one line to say).
fn solve_square(eq: &str, left: &str, right: &str, check: Option<f64>, german: bool) -> Result<(String, String), String> {
    let (a, b, c) = second_degree(left, right).ok_or("I solve equations of the first and second degree, Sir: nothing may be divided by x or stand to a higher power.")?;
    if a == 0.0 {
        return solve_equation(&format!("({b})*x + ({c}) = 0"), check, german);
    }
    let short = |v: f64| format_number((v * 1e4).round() / 1e4);
    let signed = |v: f64, what: String| if v == 0.0 { String::new() } else { format!(" {} {what}", if v < 0.0 { '-' } else { '+' }) };
    let (p, q) = (b / a, c / a);
    let under = p * p / 4.0 - q;
    let normal = format!("x²{}{} = 0{}", signed(p, times_x(p.abs())), signed(q, short(q.abs())), if a == 1.0 { String::new() } else { format!("   (÷ {})", short(a)) });
    let mut steps = vec![eq.replace("*x", "x").replace("*(", "(").replace("^2", "²").replace('*', "·")];
    if steps[0] != normal {
        steps.push(normal);
    }
    let middle = if p == 0.0 { "x = ±".to_string() } else { format!("x = {} ±", short(-p / 2.0)) };
    steps.push(format!("{middle} √{}", if under < 0.0 { format!("({})", short(under)) } else { short(under) }));
    let or = if german { "oder" } else { "or" };
    let (found, told) = if under < -1e-12 {
        ("no real x".to_string(), if german { "Kein x löst sie, Sir: unter der Wurzel steht etwas Negatives.".to_string() } else { "No x solves it, Sir: the number under the root is negative.".to_string() })
    } else {
        let root = under.max(0.0).sqrt();
        let (one, two) = (short(-p / 2.0 - root), short(-p / 2.0 + root));
        let whole = (root * 1e4).fract().abs() < 1e-6;
        let is = match (german, whole) { (false, true) => "x is", (false, false) => "x is about", (true, true) => "x ist", (true, false) => "x ist etwa" };
        if one == two { (format!("x = {one}"), format!("{is} {one}, Sir.")) } else { (format!("x = {one}   {or}   x = {two}"), format!("{is} {one} {or} {two}, Sir.")) }
    };
    steps.push(found);
    let Some(v) = check else { return Ok((steps.join("\n"), told)) };
    let at = |side: &str| evaluate(&side.replace('x', &format!("({v})"))).unwrap_or(f64::NAN);
    let (l, r) = (at(left), at(right));
    let (lv, rv, vv) = (short(l), short(r), short(v));
    Ok((steps.join("\n"), match ((l - r).abs() <= 1e-4 * (1.0 + l.abs().max(r.abs())), german) {
        (true, false) => format!("Yes, Sir: {vv} is right. Both sides come to {lv}."),
        (true, true) => format!("Ja, Sir: {vv} stimmt. Beide Seiten ergeben {lv}."),
        (false, false) => format!("No, Sir: with {vv} the left side is {lv} and the right {rv}. {}", told.trim_end_matches(", Sir.").to_string() + "."),
        (false, true) => format!("Nein, Sir: mit {vv} ist links {lv} und rechts {rv}. {}", told.trim_end_matches(", Sir.").to_string() + "."),
    }))
}

/// "3x", "-x", "x", "0.5x".
fn times_x(a: f64) -> String {
    match format_number(a).as_str() {
        "1" => "x".to_string(),
        "-1" => "-x".to_string(),
        n => format!("{n}x"),
    }
}

/// Solves or checks an equation in x: (the steps, one line to say).
pub fn solve_equation(eq: &str, check: Option<f64>, german: bool) -> Result<(String, String), String> {
    let (left, right) = eq.split_once('=').ok_or("That is no equation, Sir.")?;
    let Some(((al, bl), (ar, br))) = linear(left).zip(linear(right)) else { return solve_square(eq, left, right, check, german) };
    let (a, rest) = (al - ar, br - bl);
    let mut steps = vec![eq.replace("*x", "x").replace("*(", "(").replace('*', "·")];
    if bl != 0.0 || ar != 0.0 {
        steps.push(format!("{} = {}", times_x(a), format_number(rest)));
    }
    if a == 0.0 {
        let line = match (rest == 0.0, german) {
            (true, false) => "Every x solves it, Sir: both sides are always equal.",
            (true, true) => "Jedes x ist eine Lösung, Sir.",
            (false, false) => "No x solves it, Sir: the x cancels out and the numbers disagree.",
            (false, true) => "Kein x löst sie, Sir.",
        };
        return Ok((steps.join("\n"), line.to_string()));
    }
    let x = rest / a;
    if a != 1.0 {
        steps.push(format!("x = {}   (÷ {})", format_number(x), format_number(a)));
    }
    let Some(v) = check else {
        let line = if german { format!("x ist {}, Sir.", format_number(x)) } else { format!("x is {}, Sir.", format_number(x)) };
        return Ok((steps.join("\n"), line));
    };
    let (l, r) = (al * v + bl, ar * v + br);
    let (lv, rv, xv, vv) = (format_number(l), format_number(r), format_number(x), format_number(v));
    let right_one = (l - r).abs() <= 1e-9 * (1.0 + l.abs().max(r.abs()));
    steps.insert(0, format!("x = {vv}:  left {lv}, right {rv}  ({})", if right_one { "equal" } else { "not equal" }));
    let line = match (right_one, german) {
        (true, false) => format!("Yes, Sir: {vv} is right. Both sides come to {lv}."),
        (true, true) => format!("Ja, Sir: {vv} stimmt. Beide Seiten ergeben {lv}."),
        (false, false) => format!("No, Sir: with {vv} the left side is {lv} and the right {rv}. x is {xv}."),
        (false, true) => format!("Nein, Sir: mit {vv} ist links {lv} und rechts {rv}. x ist {xv}."),
    };
    Ok((steps.join("\n"), line))
}

/// The `equation` kit tool: the steps on the board, one line said.
pub fn equation(args: &serde_json::Value) -> Result<String, String> {
    let eq = args["equation"].as_str().unwrap_or("");
    let (steps, line) = solve_equation(eq, args["check"].as_f64(), args["german"] == true)?;
    crate::kit::show_text("equation", "EQUATION // STEPS", &steps, [380.0, 180.0]);
    Ok(crate::kit::say(format!("{steps}\n{line}"), line))
}

/// The `calculate` tool: an expression, or a conversion "5 miles to km".
pub fn tool(expression: &str) -> Result<String, String> {
    if let Some(line) = answer_conversion(expression) {
        return Ok(line.trim_end_matches(", Sir.").to_string());
    }
    let expr = to_expression(expression, in_german(expression));
    let value = evaluate(expr.trim()).or_else(|e| answer_math(expression).map(|(_, v)| v).ok_or(e))?;
    Ok(format!("{} = {}", expression.trim(), format_number(value)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_linear_equation_is_checked_and_solved_with_its_steps() {
        let asked = |said: &str| equation_command(said);
        let eq = |said: &str| asked(said).and_then(|a| a["equation"].as_str().map(str::to_string)).unwrap_or_else(|| panic!("{said}"));
        assert_eq!(asked("Is x = 5 right for 3x + 5 = 20?"), Some(serde_json::json!({"equation": "3*x + 5 = 20", "check": 5.0, "german": false})));
        assert_eq!(asked("Ist x gleich 4 richtig für 3x plus 5 gleich 20"), Some(serde_json::json!({"equation": "3*x + 5 = 20", "check": 4.0, "german": true})));
        assert_eq!(eq("solve 2(x + 1) = x + 7"), "2*(x + 1) = x + 7");
        assert_eq!(eq("What is x if 4x minus 3 equals 2x plus 9?"), "4*x - 3 = 2*x + 9");
        assert_eq!(eq("Löse 0,5x + 1 = 3"), "0.5*x + 1 = 3");
        for said in ["what is 3 + 5", "solve my problems", "is it right for me", "x = 5", "solve a = 5", "check the weather = good", "is x = 5 right for y + 2 = 7"] {
            assert_eq!(asked(said), None, "{said}");
        }
        let solved = |eq: &str, check: Option<f64>| solve_equation(eq, check, false).unwrap();
        assert_eq!(solved("3*x + 5 = 20", None), ("3x + 5 = 20\n3x = 15\nx = 5   (÷ 3)".to_string(), "x is 5, Sir.".to_string()));
        assert_eq!(solved("2*(x + 1) = x + 7", None).1, "x is 5, Sir.");
        assert_eq!(solved("4*x - 3 = 2*x + 9", None).0, "4x - 3 = 2x + 9\n2x = 12\nx = 6   (÷ 2)");
        assert_eq!(solved("x = 7", None), ("x = 7".to_string(), "x is 7, Sir.".to_string()), "nothing to move, nothing to divide");
        assert_eq!(solved("0.5*x + 1 = 3", None).1, "x is 4, Sir.");
        assert_eq!(solved("-x = 4", None).1, "x is -4, Sir.");
        assert_eq!(solved("3*x + 5 = 20", Some(5.0)).1, "Yes, Sir: 5 is right. Both sides come to 20.");
        assert_eq!(solved("3*x + 5 = 20", Some(4.0)).1, "No, Sir: with 4 the left side is 17 and the right 20. x is 5.");
        assert!(solved("3*x + 5 = 20", Some(4.0)).0.starts_with("x = 4:  left 17, right 20  (not equal)"));
        assert_eq!(solve_equation("3*x + 5 = 20", Some(5.0), true).unwrap().1, "Ja, Sir: 5 stimmt. Beide Seiten ergeben 20.");
        assert!(solved("x + 1 = x + 1", None).1.starts_with("Every x"));
        assert!(solved("x + 1 = x + 2", None).1.starts_with("No x"));
        for too_high in ["1/x = 2", "x^3 = 8"] {
            assert!(solve_equation(too_high, None, false).is_err(), "{too_high}");
        }
        assert_eq!(eq("Solve x squared minus 5x plus 6 equals zero"), "x^2 - 5*x + 6 = 0");
        assert_eq!(eq("Solve x squared minus 5x plus 6"), "x^2 - 5*x + 6 = 0");
        assert_eq!(asked("Löse x Quadrat minus 5x plus 6 gleich 0"), Some(serde_json::json!({"equation": "x^2 - 5*x + 6 = 0", "check": null, "german": true})));
        assert_eq!(eq("What are the roots of x² - 4?"), "x^2 - 4 = 0");
        assert_eq!(solved("x^2 - 5*x + 6 = 0", None), ("x² - 5x + 6 = 0\nx = 2.5 ± √0.25\nx = 2   or   x = 3".to_string(), "x is 2 or 3, Sir.".to_string()));
        assert_eq!(solved("2*x^2 = 8", None).0, "2x² = 8\nx² - 4 = 0   (÷ 2)\nx = ± √4\nx = -2   or   x = 2");
        assert_eq!(solved("x^2 = 2", None).1, "x is about -1.4142 or 1.4142, Sir.");
        assert_eq!(solved("x^2 - 6*x + 9 = 0", None).1, "x is 3, Sir.");
        assert!(solved("x^2 + 1 = 0", None).1.starts_with("No x"));
        assert_eq!(solved("x^2 + x = x^2 + 3", None).1, "x is 3, Sir.");
        assert_eq!(solved("x^2 - 5*x + 6 = 0", Some(2.0)).1, "Yes, Sir: 2 is right. Both sides come to 0.");
        assert_eq!(solved("x^2 - 5*x + 6 = 0", Some(4.0)).1, "No, Sir: with 4 the left side is 2 and the right 0. x is 2 or 3.");
        assert_eq!(solve_equation("x^2 = 9", None, true).unwrap().1, "x ist -3 oder 3, Sir.");
    }

    /// "5 million divided by 2" was 25,500,000 and "two hundred plus fifty" 2,150: the two
    /// numbers of a large one were glued together.
    #[test]
    fn large_numbers_in_words() {
        for (said, comes) in [
            ("what is 5 million divided by 2", 2_500_000.0),
            ("two hundred plus fifty", 250.0),
            ("5 thousand times 2", 10_000.0),
            ("what's two hundred and fifty times 4", 1000.0),
            ("a hundred minus thirty three", 67.0),
            ("2 million 500 thousand minus 1", 2_499_999.0),
            ("3 thousand 5 hundred plus twenty-three", 3523.0),
            ("one hundred thousand divided by 10", 10_000.0),
            ("1.5 million times 2", 3_000_000.0),
            ("was ist zwei tausend geteilt durch 4", 500.0),
        ] {
            let (_, value) = answer_math(said).unwrap_or_else(|| panic!("{said}: {}", to_expression(said, false)));
            assert!((value - comes).abs() < 1e-6, "{said}: {value}");
        }
        assert_eq!(as_digits("five and three or a mile in feet"), "5 and 3 or a mile in feet");
        assert_eq!(as_digits("i have twenty-five, eat two. then a hundred, two more: one hundred and five!"), "i have 25, eat 2. then 100, 2 more: 105!");
        assert!(answer_conversion("5 million meters in kilometers").unwrap().contains("5000 kilometres"));
        assert!(answer_math("5 7 plus 2").is_none());
    }

    #[test]
    fn evaluates_expressions() {
        assert_eq!(evaluate("2+3*4").unwrap(), 14.0);
        assert_eq!(evaluate("(2+3)*4").unwrap(), 20.0);
        assert_eq!(evaluate("2^3^2").unwrap(), 512.0);
        assert_eq!(evaluate("-3^2").unwrap(), -9.0);
        assert_eq!(evaluate("2^-1").unwrap(), 0.5);
        assert_eq!(evaluate("sqrt(16)+abs(-2)").unwrap(), 6.0);
        assert_eq!(evaluate("50%").unwrap(), 0.5);
        assert_eq!(evaluate("200 + 3 * 10%").unwrap(), 200.3);
        assert_eq!(evaluate("200 - 10%3").unwrap(), 199.0);
        assert_eq!(evaluate("10%3").unwrap(), 1.0);
        assert!(evaluate("1/0").is_err());
        assert!(evaluate("2+").is_err());
        assert_eq!(evaluate("10 000 / 2").unwrap(), 5000.0);
        assert!(evaluate("5 1000000 / 2").is_err());
        assert_eq!(format_number(1.0 / 3.0), "0.333333");
        assert_eq!(format_number(36.0), "36");
        assert_eq!(format_number(0.1 + 0.2), "0.3");
    }

    #[test]
    fn answers_spoken_maths_in_english_and_german() {
        assert_eq!(try_answer("What's 15 percent of 240?").unwrap(), "15 percent of 240 is 36, Sir.");
        assert_eq!(try_answer("Wie viel ist 12 mal 17?").unwrap(), "12 times 17 is 204, Sir.");
        assert_eq!(try_answer("calculate 3,5 plus 1,25").unwrap(), "3.5 plus 1.25 is 4.75, Sir.");
        assert_eq!(try_answer("what is the square root of 144").unwrap(), "The square root of 144 is 12, Sir.");
        assert_eq!(try_answer("what is 2 to the power of 10").unwrap(), "2 to the power of 10 is 1024, Sir.");
        assert_eq!(try_answer("1,000 divided by 8").unwrap(), "1000 divided by 8 is 125, Sir.");
        for (said, want) in [
            ("what's 200 plus 15 percent", "200 plus 15 % is 230, Sir."),
            ("what is 80 minus 10 percent", "80 minus 10 % is 72, Sir."),
            ("what's 15 percent off 240?", "15 percent off 240 is 204, Sir."),
            ("10 percent off 40 dollars", "10 percent off 40 dollars is 36 dollars, Sir."),
            ("what is the root of 625", "The square root of 625 is 25, Sir."),
            ("what is the cube root of 27", "The cube root of 27 is 3, Sir."),
            ("one plus two equals", "1 plus 2 is 3, Sir."),
            ("Can you do nine plus two?", "9 plus 2 is 11, Sir."),
            ("Show me the answer to 246 plus 654", "246 plus 654 is 900, Sir."),
            ("What's the difference between 80 and 35?", "The difference between 80 and 35 is 45, Sir."),
            ("1,000,000 divided by 8", "1000000 divided by 8 is 125000, Sir."),
            ("wie viel ist 19 Prozent von 1.250", "19 percent of 1250 is 237.5, Sir."),
            ("Wie viel ist 1.250 plus 3,125?", "1250 plus 3.125 is 1253.125, Sir."),
            ("what is 2.125 times 2", "2.125 times 2 is 4.25, Sir."),
            ("how many cm in an inch", "1 inch is 2.54 centimetres, Sir."),
            ("how many cm in a foot", "1 foot is 30.48 centimetres, Sir."),

            ("Wie viel sind 1.000 Meter in Kilometer?", "1000 metres is 1 kilometre, Sir."),
        ] {
            assert_eq!(try_answer(said).as_deref(), Some(want), "{said}");
        }
        for (said, want) in [
            ("Convert a mile to kilometers.", "1 mile is 1.609 kilometres, Sir."),
            ("How long is 90 minutes in hours?", "90 minutes is 1.5 hours, Sir."),
            ("How many teaspoons are in a tablespoon?", "1 tablespoon is 3 teaspoons, Sir."),
            ("What is 2 to the 10th?", "2 to the power of 10 is 1024, Sir."),
            ("Can you tell me what half of 250 is?", "Half of 250 is 125, Sir."),
            ("Was die Hälfte von 90 ist?", "Half of 90 is 45, Sir."),
        ] {
            assert_eq!(try_answer(said).as_deref(), Some(want), "{said}");
        }
        assert!(try_answer("What is a mile in the sky?").is_none() && try_answer("How long is a film in minutes?").is_none());
        assert!(try_answer("What is the meaning of life?").is_none());
        assert!(try_answer("What's the weather in Berlin").is_none());
        assert!(try_answer("Open Spotify").is_none());
        assert!(try_answer("What time is it").is_none());
    }

    /// The silent session of 2026-11-06: the language model answered "28 days" for the 38
    /// between March 3rd and April 10th, and called the calculator with debris for a square
    /// root "to five decimal places".
    #[test]
    fn days_are_counted_on_the_calendar_and_decimals_are_as_many_as_asked() {
        let today = chrono::NaiveDate::from_ymd_opt(2026, 11, 6).unwrap();
        let ask = |text: &str| answer_dates(text, today);
        assert_eq!(ask("How many days are there between March 3rd and April 10th?").unwrap(), "There are 38 days between the 3rd of March and the 10th of April, Sir.");
        assert_eq!(ask("how many days between the 20th of December and January 5th").unwrap(), "There are 16 days between the 20th of December and the 5th of January 2027, Sir.");
        assert_eq!(ask("How many weeks between 2026-01-01 and 2026-03-01?").unwrap(), "There are 8 weeks and 3 days between the 1st of January and the 1st of March, Sir.");
        assert_eq!(ask("Wie viele Tage zwischen dem 3. März und dem 10.04.?").unwrap(), "There are 38 days between the 3rd of March and the 10th of April, Sir.");
        assert_eq!(ask("How many days until Christmas?").unwrap(), "49 days until the 25th of December, Sir.");
        assert_eq!(ask("how many days until new year's eve").unwrap(), "55 days until the 31st of December, Sir.");
        assert_eq!(ask("How many days until March 1st?").unwrap(), "115 days until the 1st of March 2027, Sir.", "the next one");
        assert_eq!(ask("how many days until tomorrow").unwrap(), "1 day until the 7th of November, Sir.");
        assert_eq!(ask("How many weeks until summer?").unwrap(), "32 weeks and 3 days until the 21st of June 2027, Sir.");
        assert_eq!(ask("How many days until November 6th?").unwrap(), "That is today, Sir.");
        assert_eq!(ask("How many days until the weekend?").unwrap().split(" until").next(), Some(match chrono::Datelike::weekday(&chrono::NaiveDate::from_ymd_opt(2026, 11, 6).unwrap()) { chrono::Weekday::Fri => "1 day", _ => "" }));
        assert!(ask("How many days until Monday?").unwrap().starts_with("3 days until"));
        assert_eq!(ask("how many days until 2026-01-01").unwrap(), "The 1st of January was 309 days ago, Sir.");
        assert_eq!(ask("Wie viele Tage bis zum 24.12.?").unwrap(), "48 days until the 24th of December, Sir.");
        assert_eq!(ask("What day of the week is the 24th of December?").unwrap(), "The 24th of December is a Thursday, Sir.");
        assert_eq!(ask("Which weekday was 2026-01-01?").unwrap(), "The 1st of January was a Thursday, Sir.");
        assert_eq!(ask("What day of the week is Halloween?").unwrap(), "The 31st of October 2027 is a Sunday, Sir.", "the next one");
        // (That year's, also once it is over: on the 26th of December it was 2027's.)
        assert_eq!(answer_dates("On what day does Christmas fall this year?", chrono::NaiveDate::from_ymd_opt(2026, 12, 26).unwrap()).unwrap(), "The 25th of December was a Friday, Sir.");
        assert_eq!(ask("Auf welchen Wochentag fällt Weihnachten nächstes Jahr?").unwrap(), "The 25th of December 2027 is a Saturday, Sir.");
        assert_eq!(ask("Is the 24th of December a Thursday?").unwrap(), "Yes, Sir: the 24th of December is a Thursday.");
        assert_eq!(ask("Is the 22nd a Wednesday?").unwrap(), "No, Sir: the 22nd of November is a Sunday.");
        let christmas = |said: &str| answer_dates(said, chrono::NaiveDate::from_ymd_opt(2026, 12, 25).unwrap()).unwrap();
        assert_eq!(christmas("Is the 24th of December a Thursday?"), "Yes, Sir: the 24th of December was a Thursday.");
        assert_eq!(christmas("Is the 10th of April a Saturday?"), "Yes, Sir: the 10th of April 2027 is a Saturday.");
        let january = |said: &str| answer_dates(said, chrono::NaiveDate::from_ymd_opt(2027, 1, 5).unwrap()).unwrap();
        assert_eq!(january("Is the 31st of December a Thursday?"), "Yes, Sir: the 31st of December 2026 was a Thursday.");
        assert_eq!(january("Is the 31st of January a Sunday?"), "Yes, Sir: the 31st of January is a Sunday.");
        // No dates: none of its business.
        for text in ["how many days are in a week", "how many weeks to learn Rust", "what day is it", "what day is it today", "how many grams in a pound", "how long until dinner"] {
            assert_eq!(ask(text), None, "{text}");
        }
        assert_eq!(try_answer("What is the square root of 2 to five decimal places?").unwrap(), "The square root of 2 is 1.41421, Sir.");
        assert_eq!(try_answer("calculate 10 divided by 3 to 2 decimal places").unwrap(), "10 divided by 3 is 3.33, Sir.");
        assert_eq!(try_answer("Was ist die Wurzel aus 2 auf drei Nachkommastellen?").unwrap(), "The square root of 2 is 1.414, Sir.");
        assert_eq!(try_answer("Round 3.14159 to two decimals.").unwrap(), "3.14159 rounded is 3.14, Sir.");
    }

    #[test]
    fn a_way_a_speed_and_a_time_make_the_third() {
        for (text, answer) in [
            ("How long does it take to drive 120 km at 80 km/h?", "1 hour and 30 minutes, Sir."),
            ("If I drive 120 kilometers at 80 kilometers per hour, how long does it take?", "1 hour and 30 minutes, Sir."),
            ("I drive 90 km in 45 minutes, how fast is that?", "That is 120 kilometres per hour, Sir."),
            ("How fast is 26.2 miles in two and a half hours?", "That is 10.5 miles per hour, Sir."),
            ("How far do I get in two hours at 130 km/h?", "260 kilometres, Sir."),
            ("How far do I get in two hours and a half at 100 km/h?", "250 kilometres, Sir."),
            ("Wie weit komme ich in 30 Minuten mit 50 km/h?", "25 kilometres, Sir."),
            ("Wie lange brauche ich für 300 km bei 100 km/h?", "3 hours, Sir."),
            ("How long does a 50 GB download take at 100 megabits?", "1 hour and 7 minutes at full speed, Sir."),
            ("How long does it take to download 80 gigs at 250 Mbit/s?", "43 minutes at full speed, Sir."),
            ("How long do 2 gigabytes take at 40 megabytes per second?", "50 seconds at full speed, Sir."),
            ("How fast is my connection if 50 GB take one hour?", "That is 111.1 megabits per second, Sir."),
        ] {
            assert_eq!(try_answer(text).as_deref(), Some(answer), "{text}");
        }
        for (text, answer) in [("How many minutes are in three and a half hours?", "3.5 hours is 210 minutes, Sir."), ("How many minutes is an hour and a half?", "1.5 hours is 90 minutes, Sir.")] {
            assert_eq!(try_answer(text).as_deref(), Some(answer), "{text}");
        }
        for other in ["How long does it take to drive 120 km there and back at 80 km/h?", "I run 5 km at 6 minutes per km, how fast is that?", "If I drive 100 km at 50 km/h and then 100 km at 100 km/h, how long does it take?", "How far do I get in 2 hours at 80 km/h with a break of 30 minutes?", "How long does it take to drive 120 km?", "How far is it to Berlin?", "How fast is a cheetah?", "How fast is my internet?", "How long is the film?", "How far did I run in 45 minutes?", "How long will the download take?"] {
            assert_eq!(answer_motion(other), None, "{other}");
        }
    }

    #[test]
    fn spoken_quantities_use_the_calculator_without_a_model() {
        for (text, answer) in [
            ("How many minutes are in two hours?", "2 hours is 120 minutes, Sir."),
            ("Wie viele Minuten sind in zwei Stunden?", "2 hours is 120 minutes, Sir."),
            ("Wie viele Sekunden hat eine Minute?", "1 minute is 60 seconds, Sir."),
            ("How many seconds are there in twenty three minutes?", "23 minutes is 1380 seconds, Sir."),
            ("Convert seventeen hours to minutes.", "17 hours is 1020 minutes, Sir."),
            ("What is seventeen times twenty-three?", "17 times 23 is 391, Sir."),
        ] {
            assert_eq!(try_answer(text).as_deref(), Some(answer), "{text}");
            assert_eq!(crate::phrasings::route(text).map(|p| p.0).as_deref(), Some("(answer)"), "{text}");
        }
        for text in ["How many minutes are left?", "How many minutes are in two games?", "How many minutes are in two hours and ten seconds?", "Wie viele Minuten hat der Film?"] {
            assert!(try_answer(text).is_none(), "{text}");
        }
    }

    #[test]
    fn converts_units() {
        assert_eq!(try_answer("Convert 5 miles to km").unwrap(), "5 miles is 8.047 kilometres, Sir.");
        assert_eq!(try_answer("100 fahrenheit in celsius").unwrap(), "100 degrees Fahrenheit is 37.8 degrees Celsius, Sir.");
        assert_eq!(try_answer("Convert 72 degrees Fahrenheit to Celsius.").unwrap(), "72 degrees Fahrenheit is 22.2 degrees Celsius, Sir.");
        assert_eq!(try_answer("Wie viel sind 3 Pfund in Kilo?").unwrap(), "3 pounds is 1.361 kilograms, Sir.");
        assert_eq!(try_answer("how many grams in a pound").unwrap(), "1 pound is 453.592 grams, Sir.");
        assert_eq!(try_answer("what is 1 gb in mb").unwrap(), "1 gigabyte is 1000 megabytes, Sir.");
        assert!(convert(1.0, "kg", "metres").is_err());
        assert_eq!(tool("2*(3+4)").unwrap(), "2*(3+4) = 14");
    }

    #[test]
    fn days_said_in_words_and_counts_asked_with_are() {
        assert!(try_answer("What day of the week is the first of January 2030?").unwrap().ends_with("a Tuesday, Sir."));
        assert!(try_answer("What day is the twenty first of March 2030?").unwrap().ends_with("a Thursday, Sir."));
        assert!(try_answer("What day is Christmas this year?").unwrap().contains("25th of December"));
        assert!(try_answer("How many days till my birthday, it's on May 12th?").unwrap().contains("12th of May"));
        // In polite words, and with something behind it.
        for (said, want) in [
            ("So what's 9 times 9 again?", "9 times 9 is 81, Sir."),
            ("Hey, can you tell me what 17 times 24 is?", "17 times 24 is 408, Sir."),
            ("Can you work out 15 percent of 80?", "15 percent of 80 is 12, Sir."),
            ("Calculate 45 times 12 for me.", "45 times 12 is 540, Sir."),
            ("Kannst du mir sagen, was 12 mal 12 ist?", "12 times 12 is 144, Sir."),
            ("Could you tell me what 5 miles is in kilometers?", "5 miles is 8.047 kilometres, Sir."),
            ("Can you convert 5 miles to kilometers?", "5 miles is 8.047 kilometres, Sir."),
            ("How many pounds is 80 kilos?", "80 kilograms is 176.37 pounds, Sir."),
        ] {
            assert_eq!(try_answer(said).as_deref(), Some(want), "{said}");
        }
        assert!(try_answer("Welcher Wochentag ist der erste Mai 2030?").unwrap().ends_with("a Wednesday, Sir."));
        assert_eq!(ordinal_digits("the second of May"), "the 2th of may");
        assert_eq!(ordinal_digits("twenty-first March"), "21th march");
        assert_eq!(ordinal_digits("zwölften Juni"), "12th juni");
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 25).unwrap();
        for (said, told) in [
            ("what day is the 23rd of this month", "Wednesday, Sir."),
            ("what day is the first of next month", "Friday, Sir."),
            ("What day does Christmas fall on?", "Friday, Sir."),
            ("on what day of the week does New Year's Eve fall this year", "Thursday, Sir."),
            ("Auf welchen Wochentag fällt der 31.12.?", "Thursday, Sir."),
        ] {
            assert!(answer_dates(said, today).is_some_and(|line| line.ends_with(told)), "{said}: {:?}", answer_dates(said, today));
        }
        assert_eq!(try_answer("How many kilometres are 26 miles?").unwrap(), "26 miles is 41.843 kilometres, Sir.");
        assert!(try_answer("How many days are there until the 10th of April 2099?").unwrap().contains("until"));
        // A count of something else is not arithmetic.
        for question in ["How many people are in the room?", "How many planets are there?", "What is the first thing to do?", "Which day is the best one?"] {
            assert_eq!(try_answer(question), None, "{question}");
        }
    }

    /// Money at the ECB's rate (a copy of its daily file); weight stays weight.
    #[test]
    fn money_is_converted_at_the_central_bank_s_rate() {
        let xml = "<Cube><Cube time='2026-11-13'>\n<Cube currency='USD' rate='1.1000'/>\n<Cube currency='GBP' rate='0.8000'/>\n<Cube currency='JPY' rate='175.00'/></Cube></Cube>";
        let (day, rates) = parse_ecb(xml).unwrap();
        assert_eq!((day.to_string(), rates.len()), ("2026-11-13".to_string(), 3));
        set_rates(day, rates, false);
        let friday = chrono::NaiveDate::from_ymd_opt(2026, 11, 13).unwrap();
        assert_eq!(money(50.0, "dollars", "euros", friday).as_deref(), Some("50 US dollars is 45.45 euros, Sir."));
        assert_eq!(money(1.0, "€", "pounds", friday + chrono::Duration::days(3)).as_deref(), Some("1 euro is 0.80 pounds, Sir."), "Monday: Friday's rate");
        assert_eq!(money(100.0, "pfund", "dollar", friday + chrono::Duration::days(6)).as_deref(), Some("100 pounds is 137.50 US dollars, at the rate of 13 November, Sir."));
        assert!(answer_conversion("how much is 50 dollars in euros").is_some_and(|l| l.starts_with("50 US dollars is ")));
        assert_eq!(crate::phrasings::route("How much is 50 dollars in euros?").map(|r| r.0).as_deref(), Some("(answer)"), "answered at once, not searched");
        assert_eq!(answer_conversion("convert 3 pounds to kilograms").as_deref(), Some("3 pounds is 1.361 kilograms, Sir."));
        assert_eq!(money(5.0, "dollars", "rubles", friday), None, "not on the ECB's list");
        assert_eq!(parse_ecb("<html>down</html>"), None);
    }
}
