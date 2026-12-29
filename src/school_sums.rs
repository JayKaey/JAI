//! School maths in one sentence, beside the everyday sums (`sums`): areas, volumes and sides ("the area of a
//! circle with radius 5"), the greatest common divisor, fractions that stay fractions ("3/4 plus 1/6 is 11/12")
//! and the derivative of a polynomial. Equations are `calc::equation_command`.

use crate::calc::format_number;
use crate::pattern::{re, Regex};
use std::sync::LazyLock;

/// `said`: small letters, figures for the numbers, no mark at its end.
pub fn answer(said: &str) -> Option<String> {
    static LEAD: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:(?:please |can you |could you )*(?:what(?:'s| is|s)|how (?:big|large|much|long) is|calculate|compute|work out|find|give me|tell me|was ist|wie (?:groß|gross|lang) ist|berechne|bestimme) )?(?:the |die |der |das |den )?")
    });
    let said = LEAD.replace(said, "").into_owned();
    common(&said).or_else(|| fraction(&said)).or_else(|| shape(&said)).or_else(|| derivative(&said))
}

fn gcd(a: u64, b: u64) -> u64 {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// "Greatest common divisor of 12 and 18", "lcm of 4, 6 and 10", "ggT von 12 und 18".
fn common(said: &str) -> Option<String> {
    static ASKED: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:(?P<gcd>(?:greatest|highest|largest) common (?:divisor|factor)|gcd|gcf|hcf|größte[rn]? gemeinsame[rn]? teiler|ggt)|(?:least|lowest|smallest) common (?:multiple|denominator)|lcm|kleinste[sn]? gemeinsame[sn]? vielfache[sn]?|kgv) (?:of|for|von) (?P<list>[\d, ]+(?:(?:and|und) \d+)?)$")
    });
    let c = ASKED.captures(said)?;
    let numbers: Vec<u64> = c["list"].split(|ch: char| !ch.is_ascii_digit()).filter(|n| !n.is_empty()).map(|n| n.parse().ok().filter(|n| (1..=1_000_000_000).contains(n))).collect::<Option<_>>()?;
    let (last, first) = numbers.split_last().filter(|(_, first)| !first.is_empty())?;
    let greatest = c.name("gcd").is_some();
    let found = first.iter().try_fold(*last, |so_far, n| if greatest { Some(gcd(so_far, *n)) } else { (so_far / gcd(so_far, *n)).checked_mul(*n) })?;
    let list = first.iter().map(u64::to_string).collect::<Vec<_>>().join(", ");
    Some(format!("The {} of {list} and {last} is {found}, Sir.", if greatest { "greatest common divisor" } else { "least common multiple" }))
}

/// "Simplify 12 over 18", "0.75 as a fraction", "3/4 plus 1/6".
fn fraction(said: &str) -> Option<String> {
    static SHORT: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:simplify|reduce|cancel|shorten|kürze?)(?: the fraction| den bruch)? (\d{1,9})(?: ?/ ?| over | durch | divided by )(\d{1,9})$"));
    static AS_ONE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:convert |turn |write |wandle |schreib )?(\d{0,6})\.(\d{1,6}) (?:as|to|into|in|als)(?: an?| einen?)?(?: simplified| common)? (?:fraction|bruch)(?: um)?$"));
    static TWO: LazyLock<Regex> = LazyLock::new(|| re(r"^(\d{1,6})/(\d{1,6}) ?(\+|-|\*|×|÷|plus|minus|times|mal|divided by|over|geteilt durch) ?(\d{1,6})/(\d{1,6})$"));
    // (As it is written: "11/12", "2", "3/2".)
    let written = |top: u64, under: u64| {
        let by = gcd(top, under).max(1);
        if under / by == 1 { (top / by).to_string() } else { format!("{}/{}", top / by, under / by) }
    };
    let n = |c: &regex::Captures, k: usize| c[k].parse::<u64>().ok();
    if let Some(c) = SHORT.captures(said) {
        let (top, under) = (n(&c, 1)?, n(&c, 2).filter(|under| *under > 0)?);
        let short = written(top, under);
        return Some(if short == format!("{top}/{under}") { format!("{top}/{under} is as short as it gets, Sir.") } else { format!("{top}/{under} is {short}, Sir: both divide by {}.", gcd(top, under)) });
    }
    if let Some(c) = AS_ONE.captures(said) {
        let under = 10u64.pow(c[2].len() as u32);
        let top = c[1].parse::<u64>().unwrap_or(0) * under + n(&c, 2)?;
        return Some(format!("{}.{} is {}, Sir.", if c[1].is_empty() { "0" } else { &c[1] }, &c[2], written(top, under)));
    }
    let c = TWO.captures(said)?;
    let [a, b, d, e] = [n(&c, 1)?, n(&c, 2)?, n(&c, 4)?, n(&c, 5)?];
    if b == 0 || e == 0 {
        return None;
    }
    let (word, top, under) = match &c[3] {
        "+" | "plus" => ("plus", a * e + d * b, b * e),
        "-" | "minus" => ("minus", (a * e).abs_diff(d * b), b * e),
        "*" | "×" | "times" | "mal" => ("times", a * d, b * e),
        _ if d == 0 => return None,
        _ => ("divided by", a * e, b * d),
    };
    let less = if word == "minus" && a * e < d * b { "-" } else { "" };
    let (exact, about) = (format!("{less}{}", written(top, under)), top as f64 / under as f64);
    let about = if exact.contains('/') { format!(", about {less}{}", format_number((about * 1e3).round() / 1e3)) } else { String::new() };
    Some(format!("{a}/{b} {word} {d}/{e} is {exact}, Sir{about}."))
}

/// "Area of a circle with radius 5 cm", "hypotenuse of a triangle with sides 3 and 4", "volume of a box 2 by 3 by 4".
fn shape(said: &str) -> Option<String> {
    static ASKED: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(area|surface(?: area)?|volume|circumference|perimeter|hypotenuse|diagonal|fläche(?:ninhalt)?|oberfläche|volumen|umfang|diagonale) (?:of |for |with |von |mit |einer |eines |if ).*\d")
    });
    static NUMBER: LazyLock<Regex> = LazyLock::new(|| re(r"(\d+(?:\.\d+)?)(?: ?(cm|mm|km|m|centimet\w+|millimet\w+|kilomet\w+|met\w+|inch(?:es)?|feet|foot|zentimeter\w*)\b)?"));
    let c = ASKED.captures(said)?;
    let numbers: Vec<regex::Captures> = NUMBER.captures_iter(said).collect();
    let n: Vec<f64> = numbers.iter().filter_map(|c| c[1].parse().ok()).filter(|n| *n > 0.0).collect();
    if n.len() != numbers.len() || n.len() > 3 {
        return None;
    }
    let has = |words: &[&str]| words.iter().any(|word| said.contains(word));
    let show = |v: f64| format_number((v * 1e3).round() / 1e3);
    let pi = std::f64::consts::PI;
    let across = has(&["diameter", "durchmesser"]);
    let r = n[0] / if across { 2.0 } else { 1.0 };
    let s = show(r);
    let round = across || has(&["radius"]);
    #[derive(PartialEq)]
    enum What { Area, Surface, Volume, Around, Across }
    let what = match &c[1] {
        "area" | "fläche" | "flächeninhalt" => What::Area,
        "volume" | "volumen" => What::Volume,
        "circumference" | "perimeter" | "umfang" => What::Around,
        "hypotenuse" | "diagonal" | "diagonale" => What::Across,
        _ => What::Surface,
    };
    let (value, how, power) = match (what, &n[..]) {
        (What::Area, [_]) if has(&["circle", "kreis"]) && round => (pi * r * r, format!("pi times {s} squared"), 2),
        (What::Around, [_]) if has(&["circle", "kreis"]) && round => (2.0 * pi * r, format!("2 times pi times {s}"), 1),
        (What::Volume, [_]) if has(&["sphere", "ball", "kugel"]) && round => (4.0 / 3.0 * pi * r.powi(3), format!("4/3 times pi times {s} cubed"), 3),
        (What::Surface | What::Area, [_]) if has(&["sphere", "ball", "kugel"]) && round => (4.0 * pi * r * r, format!("4 times pi times {s} squared"), 2),
        (What::Volume, [_, h]) if has(&["cylinder", "zylinder"]) => (pi * r * r * h, format!("pi times {s} squared times {}", show(*h)), 3),
        (What::Surface | What::Area, [_, h]) if has(&["cylinder", "zylinder"]) => (2.0 * pi * r * (r + h), format!("2 times pi times {s} times {}", show(r + h)), 2),
        (What::Volume, [_, h]) if has(&["cone", "kegel"]) => (pi * r * r * h / 3.0, format!("a third of pi times {s} squared times {}", show(*h)), 3),
        (What::Volume, [a]) if has(&["cube", "würfel"]) => (a.powi(3), format!("{} cubed", show(*a)), 3),
        (What::Surface | What::Area, [a]) if has(&["cube", "würfel"]) => (6.0 * a * a, format!("6 times {} squared", show(*a)), 2),
        (What::Volume, [a, b, h]) if !has(&["triang", "dreieck"]) => (a * b * h, format!("{} times {} times {}", show(*a), show(*b), show(*h)), 3),
        (What::Surface, [a, b, h]) => (2.0 * (a * b + a * h + b * h), format!("twice {} plus {} plus {}", show(a * b), show(a * h), show(b * h)), 2),
        (What::Area, [a, h]) if has(&["triang", "dreieck"]) => (a * h / 2.0, format!("half of {} times {}", show(*a), show(*h)), 2),
        (What::Area, [a, b, h]) if has(&["triang", "dreieck"]) && a + b > *h && a + h > *b && b + h > *a => {
            let half = (a + b + h) / 2.0;
            ((half * (half - a) * (half - b) * (half - h)).sqrt(), "by Heron's formula".to_string(), 2)
        }
        (What::Around, [a, b, h]) if has(&["triang", "dreieck"]) => (a + b + h, format!("{} plus {} plus {}", show(*a), show(*b), show(*h)), 1),
        (What::Across, [a, b]) => ((a * a + b * b).sqrt(), format!("the root of {}", show(a * a + b * b)), 1),
        (What::Area, [a]) if has(&["square", "quadrat"]) => (a * a, format!("{} squared", show(*a)), 2),
        (What::Around, [a]) if has(&["square", "quadrat"]) => (4.0 * a, format!("4 times {}", show(*a)), 1),
        (What::Across, [a]) if has(&["square", "quadrat"]) => (a * 2f64.sqrt(), format!("{} times the root of 2", show(*a)), 1),
        (What::Area, [a, b]) if has(&["rectang", "rechteck"]) => (a * b, format!("{} times {}", show(*a), show(*b)), 2),
        (What::Around, [a, b]) if has(&["rectang", "rechteck"]) => (2.0 * (a + b), format!("2 times {}", show(a + b)), 1),
        _ => return None,
    };
    let unit = numbers.iter().find_map(|c| c.get(2)).map_or("", |unit| match unit.as_str() {
        "cm" => " centimetres",
        "mm" => " millimetres",
        "km" => " kilometres",
        "m" => " metres",
        unit if unit.starts_with("inch") => " inches",
        "feet" | "foot" => " feet",
        unit if unit.starts_with("cent") || unit.starts_with("zent") => " centimetres",
        unit if unit.starts_with("mill") => " millimetres",
        unit if unit.starts_with("kilo") => " kilometres",
        _ => " metres",
    });
    let unit = if unit.is_empty() { String::new() } else { format!("{}{unit}", ["", " square", " cubic"][power - 1]) };
    Some(format!("That is {}{unit}, Sir: {how}.", show(value)))
}

/// "Derivative of 3x^2 + 2x - 5", "differentiate x cubed", "Ableitung von x hoch 3".
fn derivative(said: &str) -> Option<String> {
    static ASKED: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:first )?derivative of |differentiate |(?:erste )?ableitung von )(.+)$"));
    static TERM: LazyLock<Regex> = LazyLock::new(|| re(r"^([+-]?)(\d+(?:\.\d+)?)?\*?(?:(x)(?:\^(\d{1,2}))?)?"));
    let of = ASKED.captures(said)?[1].to_string() + " ";
    let mut left = [
        (" squared ", "^2 "), (" cubed ", "^3 "), ("²", "^2"), ("³", "^3"), (" to the power of ", "^"), (" hoch ", "^"), (" quadrat ", "^2 "), (" plus ", " + "), (" minus ", " - "), (" times ", "*"), (" mal ", "*"),
    ]
    .iter()
    .fold(of, |text, (from, to)| text.replace(from, to))
    .replace(' ', "");
    let mut terms: Vec<(f64, u32)> = Vec::new();
    while !left.is_empty() {
        let c = TERM.captures(&left)?;
        if c.get(2).is_none() && c.get(3).is_none() || !terms.is_empty() && c[1].is_empty() {
            return None;
        }
        let factor = c.get(2).map_or(1.0, |n| n.as_str().parse().unwrap_or(1.0)) * if &c[1] == "-" { -1.0 } else { 1.0 };
        let power = if c.get(3).is_none() { 0 } else { c.get(4).map_or(Some(1), |p| p.as_str().parse().ok())? };
        if power > 0 {
            terms.push((factor * power as f64, power - 1));
        } else if terms.is_empty() {
            terms.push((0.0, 0));
        }
        let taken = c[0].len();
        left.drain(..taken);
    }
    let mut told = String::new();
    for (factor, power) in terms.iter().filter(|(factor, _)| *factor != 0.0) {
        let size = format_number(factor.abs());
        let x = match power {
            0 => String::new(),
            1 => "x".to_string(),
            2 => "x squared".to_string(),
            3 => "x cubed".to_string(),
            p => format!("x to the power of {p}"),
        };
        let one = if x.is_empty() { size } else if size == "1" { x } else { format!("{size} {x}") };
        told += &match (told.is_empty(), *factor < 0.0) {
            (true, false) => one,
            (true, true) => format!("minus {one}"),
            (false, less) => format!(" {} {one}", if less { "minus" } else { "plus" }),
        };
    }
    Some(format!("The derivative is {}, Sir.", if told.is_empty() { "0".to_string() } else { told }))
}

#[cfg(test)]
mod tests {
    #[test]
    fn school_maths_is_worked_out() {
        let asked = |said: &str| crate::sums::answer(said, chrono::NaiveDate::from_ymd_opt(2026, 12, 29).unwrap());
        for (said, comes) in [
            ("What's the greatest common divisor of 12 and 18?", "The greatest common divisor of 12 and 18 is 6, Sir."),
            ("lcm of 4, 6 and 10", "The least common multiple of 4, 6 and 10 is 60, Sir."),
            ("Was ist der ggT von 12 und 18?", "The greatest common divisor of 12 and 18 is 6, Sir."),
            ("Simplify 12 over 18", "12/18 is 2/3, Sir: both divide by 6."),
            ("Simplify 7/9", "7/9 is as short as it gets, Sir."),
            ("Convert 0.75 to a fraction", "0.75 is 3/4, Sir."),
            ("What's 3/4 plus 1/6?", "3/4 plus 1/6 is 11/12, Sir, about 0.917."),
            ("What is 1/2 minus 3/4?", "1/2 minus 3/4 is -1/4, Sir, about -0.25."),
            ("What's 1/2 times 4/1?", "1/2 times 4/1 is 2, Sir."),
            ("What's the area of a circle with radius 5?", "That is 78.54, Sir: pi times 5 squared."),
            ("What's the area of a circle with a diameter of 10 cm?", "That is 78.54 square centimetres, Sir: pi times 5 squared."),
            ("What's the circumference of a circle with radius 5?", "That is 31.416, Sir: 2 times pi times 5."),
            ("What's the hypotenuse of a triangle with sides 3 and 4?", "That is 5, Sir: the root of 25."),
            ("Volume of a sphere with radius 3", "That is 113.097, Sir: 4/3 times pi times 3 cubed."),
            ("What's the volume of a box 2 by 3 by 4 metres?", "That is 24 cubic metres, Sir: 2 times 3 times 4."),
            ("Area of a triangle with base 4 and height 3", "That is 6, Sir: half of 4 times 3."),
            ("Volume of a cylinder with radius 2 and height 5", "That is 62.832, Sir: pi times 2 squared times 5."),
            ("Was ist die Fläche von einem Rechteck mit 4 und 5?", "That is 20, Sir: 4 times 5."),
            ("What's the derivative of x squared?", "The derivative is 2 x, Sir."),
            ("Derivative of 3x^2 + 2x - 5", "The derivative is 6 x plus 2, Sir."),
            ("Differentiate x cubed minus 4x", "The derivative is 3 x squared minus 4, Sir."),
            ("Ableitung von 5", "The derivative is 0, Sir."),
        ] {
            assert_eq!(asked(said).as_deref(), Some(comes), "{said}");
        }
        for said in ["What's the area of Germany?", "What's the volume?", "Set the volume of Discord to 50", "Volume of the music to 30", "Area of a circle", "Area 51", "Simplify this text", "Derivative of sin x", "What's the diagonal of my screen?", "What's the area of a triangle with sides 1, 2 and 9?"] {
            assert_eq!(asked(said), None, "{said}");
        }
    }
}
