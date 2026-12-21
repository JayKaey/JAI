//! Slicer estimates and a local stock card per filament. Read comments only.
//! A quote never consumes filament. Only an explicit measurement updates a spool.
use crate::{kit, printing::Sheet};
use regex::Regex;
use serde_json::{json, Value};
use std::io::{Read, Seek, SeekFrom};
use std::sync::LazyLock;
use std::time::Instant;

const STOCK: &str = "print_spool";
pub const TYPES: &[&str] = &["PLA", "PETG", "TPU", "PLA-CF"];
const LABEL: &str = r"(?:p[. -]*l[. -]*a(?:[. -]*c[. -]*f)?|p[. -]*e[. -]*t[. -]*g|t[. -]*p[. -]*u)\.?";
const PER_KG: &str = r"€?\s*(\d+(?:[.,]\d+)?)\s*(?:€|eur|euros?)?\s*(?:per |pro |/|a )(?:kilo(?:gramm?)?|kg)";

pub fn material(s: &str) -> Option<&'static str> {
    let name = s.trim().to_ascii_uppercase().replace([' ', '.', '-'], "");
    TYPES.iter().copied().find(|t| t.chars().filter(|&c| c != '-').eq(name.chars()))
}

// A nearby example can supply a different spool. Check both new and learnt
// model calls against what was actually said before changing any balance.
pub fn names_spool(text: &str, args: &Value) -> bool {
    if !matches!(args["action"].as_str(), Some("set_spool" | "used")) {
        return true;
    }
    static NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"(?i)\b{LABEL}\b")).unwrap());
    let mut found = false;
    for label in NAME.find_iter(text) {
        let tail = text[label.end()..].to_ascii_lowercase();
        if tail.starts_with('+')
            || (tail.starts_with('-') && !["-spule", "-spool", "-roll"].iter().any(|s| tail.starts_with(s)))
            || material(label.as_str()) != args["material"].as_str()
        {
            return false;
        }
        found = true;
    }
    found
}

// A model may copy a price from its nearest example even when only the
// remaining weight was given. Leave the existing price alone in that case.
pub fn gave_price(text: &str, value: &Value) -> bool {
    static PRICE: LazyLock<Regex> = LazyLock::new(|| Regex::new(
        r"€\s*(\d+(?:[.,]\d+)?)|(\d+(?:[.,]\d+)?)\s*(?:€|eur(?:os?)?\b|(?:per |pro |/)(?:kilo(?:gramm?)?|kg)\b)"
    ).unwrap());
    let Some(price) = value.as_f64() else { return false };
    PRICE.captures_iter(&crate::drill::measurements(text))
        .any(|c| c.get(1).or_else(|| c.get(2)).and_then(|v| number(v.as_str())) == Some(price))
}

fn number(s: &str) -> Option<f64> {
    s.trim().replace(',', ".").parse::<f64>().ok().filter(|x| (0.0..=1_000_000.0).contains(x))
}

fn request(text: &str) -> &str {
    text.trim_start_matches("hey ").trim_start_matches("jai").trim_start_matches("jay").trim_start_matches([',', ' ']).trim_start_matches("please ")
}

pub fn command(raw: &str) -> Option<Value> {
    static SPOOL: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(
        r"^(?:my |meine )?({LABEL})[ -](?:spool|roll|rolle|spule) (?:has |weighs |wiegt |hat |noch |hat noch )?(\d+(?:[.,]\d+)?)\s*(?:grams?|gramm|g)(?: left| remaining| übrig)?(?:,? (?:empty spool|tare|leerspule)(?: weighs| wiegt)? (\d+(?:[.,]\d+)?)\s*(?:grams?|gramm|g))?(?: (?:at|kosten?|für|zu) {PER_KG})?$"
    )).unwrap());
    static USE: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(
        r"^(i used|log|ich habe|how much (?:will|does|would|is)|do i have enough for|can i print|was kosten|reichen) (\d+(?:[.,]\d+)?)\s*(?:grams?|gramm|g)(?: of)? ({LABEL})(?: cost| verbraucht)?$"
    )).unwrap());
    let text = crate::drill::measurements(raw);
    let s = request(&text);
    if let Some(c) = SPOOL.captures(s) {
        let gross = number(&c[2])?;
        if (s.contains("weighs ") || s.contains("wiegt ")) && c.get(3).is_none() {
            return Some(json!({"action":"spools"}));
        }
        let tare = if let Some(v) = c.get(3) { number(v.as_str())? } else { 0.0 };
        let rate = c.get(4).and_then(|n| number(n.as_str()));
        return Some(json!({"action":"set_spool","material":material(&c[1])?,"grams":gross-tare,"eur_kg":rate}));
    }
    let c = USE.captures(s)?;
    let used = matches!(&c[1], "i used" | "log") || (&c[1] == "ich habe" && s.ends_with("verbraucht"));
    Some(json!({"action":if used {"used"} else {"quote"}, "material":material(&c[3])?,"grams":number(&c[2])?}))
}

/// A price tried on the open estimate belongs to this calculation alone.
#[derive(Clone, Copy)]
pub struct Estimate {
    material: &'static str,
    grams: f64,
    rate: Option<f64>,
    at: Instant,
}

impl Estimate {
    pub fn follow_up(self, raw: &str) -> Option<Value> {
        if self.at.elapsed() >= crate::just_did::MEANT_FOR {
            return None;
        }
        static RATE: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(
            r"^(?:(?:it costs|it['’]s|it is|what about|and at|at|es kostet|das kostet|und bei|bei) )?{PER_KG}$"
        )).unwrap());
        static WEIGHT: LazyLock<Regex> = LazyLock::new(|| Regex::new(
            r"^(?:what about|how about|what if i use|and for|und für|und bei|was kosten) (\d+(?:[.,]\d+)?)\s*(?:grams?|gramm|g)$"
        ).unwrap());
        let text = crate::drill::measurements(raw);
        let s = request(&text);
        let (grams, rate) = if let Some(c) = RATE.captures(s) {
            (self.grams, Some(number(&c[1])?))
        } else {
            (number(&WEIGHT.captures(s)?[1])?, self.rate)
        };
        Some(json!({"action":"quote","material":self.material,"grams":grams,"eur_kg":rate}))
    }
}

fn quote(m: &str, grams: f64, rate: Option<f64>) -> String {
    let stock = kit::get(STOCK, m);
    let mut line = format!("{grams:.2} g of {m}.");
    if let Some(left) = stock.as_ref().and_then(|s| s["grams"].as_f64()) {
        let balance = left - grams;
        if balance < 0. {
            line.push_str(&format!(" Short by {:.2} g.", -balance));
        } else {
            line.push_str(&format!(" About {balance:.2} g would remain."));
        }
    } else {
        line.push_str(&format!(" No {m} weight on record."));
    }
    if let Some(eur) = rate.or_else(|| stock.and_then(|s| s["eur_kg"].as_f64())) {
        line.push_str(&format!(" Material cost about {:.2} EUR at {eur:.2} EUR/kg.", grams * eur / 1000.));
    } else {
        line.push_str(" For the cost, tell me the price in euros per kilo.");
    }
    line
}

pub fn spool(a: &Value) -> Result<Sheet, String> {
    let rows = || {
        kit::list(STOCK)
            .into_iter()
            .map(|(m, s, _)| {
                let rate = s["eur_kg"].as_f64().map(|v| format!("    {v:.2} EUR/kg")).unwrap_or_default();
                format!("{m}    {:.2} g{rate}", s["grams"].as_f64().unwrap_or_default())
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    if a["action"] == "spools" {
        let list = rows();
        return Ok(Sheet::new("Filament",
            if list.is_empty() {"No spool measurements yet."} else {&list},
            "Use the net weight or subtract the empty spool. Try “My PLA spool has 350 g left at 20 euros per kilo”, “My PLA spool weighs 540 g, empty spool 190 g” or “I used 24 grams of PLA”."));
    }
    let m = a["material"].as_str().and_then(material).ok_or("Choose PLA, PETG, TPU or PLA-CF.")?;
    let grams = a["grams"].as_f64().filter(|g| (0.0..=100_000.).contains(g)).ok_or("Give the filament weight in grams.")?;
    let price = || a["eur_kg"].as_f64().filter(|r| (0.0..=100_000.).contains(r)).ok_or("Give the price in euros per kilogram.");
    if a["action"] == "quote" {
        let rate = (!a["eur_kg"].is_null()).then(price).transpose()?;
        let mut sheet = Sheet::new(
            "Filament estimate",
            quote(m, grams, rate),
            "Try a price per kilo or ask “What about 30 grams?” Your saved weight and price stay the same. Allow extra for a purge or a restart.",
        );
        sheet.estimate = Some(Estimate { material: m, grams, rate, at: Instant::now() });
        return Ok(sheet);
    }
    let old = kit::get(STOCK, m);
    let mut rate = old.as_ref().and_then(|s| s["eur_kg"].as_f64());
    let left = match a["action"].as_str() {
        Some("set_spool") => {
            if !a["eur_kg"].is_null() {
                rate = Some(price()?);
            }
            grams
        }
        Some("used") => {
            let left = old.and_then(|s| s["grams"].as_f64()).ok_or("Tell me how much is on that spool first.")?;
            if left < grams {
                return Err(format!("Only {left:.2} g on record. I left the spool unchanged."));
            }
            left - grams
        }
        _ => return Err("Tell me which spool to check.".into()),
    };
    kit::put(STOCK, m, &json!({"grams":left,"eur_kg":rate}))?;
    Ok(Sheet::new("Filament", format!("{left:.2} grams of {m} left."), rows()))
}

#[derive(Default)]
struct Job {
    time: Option<String>,
    total: Option<f64>,
    grams: Option<f64>,
    metres: Option<f64>,
    kind: Option<&'static str>,
    profile: Option<bool>,
}

fn amounts(s: &str) -> Option<f64> {
    s.split(',').map(number).sum::<Option<f64>>().filter(|x| *x > 0.0 && *x <= 1_000_000.)
}

impl Job {
    fn comments(&mut self, data: &[u8]) {
        let text = String::from_utf8_lossy(data);
        for line in text.lines().filter(|l| l.len() <= 320).filter_map(|l| l.trim().strip_prefix(';')) {
            let Some((key, value)) = line.split_once(['=', ':']) else { continue };
            let value = value.trim();
            match key.trim().to_ascii_lowercase().as_str() {
                "total filament used [g]" | "filament total weight [g]" => self.total = amounts(value),
                "filament used [g]" | "filament weight [g]" => self.grams = amounts(value),
                "filament used [mm]" => self.metres = amounts(value).map(|v| v / 1000.),
                "filament used [m]" => self.metres = amounts(value),
                "filament used" => self.metres = value.strip_suffix('m').and_then(number),
                "filament_type" | "filament type" => self.kind = material(value),
                "printer_model" | "printer_settings_id" => {
                    let p = value.to_ascii_lowercase();
                    let matches = p.split("centauri 2").nth(1).is_some_and(|s| !s.starts_with(char::is_numeric)) && !p.contains("carbon");
                    self.profile = Some(matches && self.profile.unwrap_or(true));
                }
                "time" => {
                    if let Some(s) = number(value) {
                        self.time = Some(format!("{} min", (s / 60.).ceil() as u32));
                    }
                }
                "estimated printing time (normal mode)" | "estimated printing time" | "model printing time" | "total estimated time" => {
                    // Orca lists model and total time together. The latter includes preparation.
                    let v = value.rsplit_once("total estimated time:").map_or(value, |(_, v)| v).split(';').next().unwrap_or("").trim();
                    if v.len() <= 45 && v.contains(|ch: char| ch.is_ascii_digit()) && v.chars().all(|ch| ch.is_ascii_digit() || "dhms :. ".contains(ch)) {
                        self.time = Some(v.to_owned());
                    }
                }
                _ => {}
            }
        }
    }

    fn sheet(self, name: &str) -> Sheet {
        let mut lines = Vec::new();
        if let Some(time) = self.time {
            lines.push(format!("Estimated time {time}."));
        }
        if let Some(g) = self.total.or(self.grams) {
            lines.push(match self.kind {
                Some(t) => quote(t, g, None),
                None => format!("{g:.2} g total. Check each spool in the slicer."),
            });
        }
        if let Some(m) = self.metres {
            lines.push(format!("{m:.2} metres of filament."));
        }
        if lines.is_empty() {
            lines.push("No time or weight estimates found. Check the slicer preview.".into());
        }
        let profile = match self.profile {
            Some(false) => "Printer profile mismatch. Re-slice for the ELEGOO Centauri 2 before printing.",
            Some(true) => "The profile names the Centauri 2. Verify nozzle, material and layers in the slicer.",
            None => "Printer profile unknown. Confirm the Centauri 2 profile in the slicer.",
        };
        let mut sheet = Sheet::new(name, lines.join(" "), format!("{profile}\nOnly slicer estimates were read. Toolpaths are unchecked. Stock is unchanged."));
        if self.profile == Some(false) {
            std::mem::swap(&mut sheet.answer, &mut sheet.body);
        } else if let (Some(material), Some(grams)) = (self.kind, self.total.or(self.grams)) {
            sheet.estimate = Some(Estimate { material, grams, rate: None, at: Instant::now() });
        }
        sheet
    }
}

pub fn read(mut file: std::fs::File, name: &str) -> std::io::Result<Sheet> {
    // Metadata can be at either end of a multi-gigabyte file.
    const CAP: u64 = 256 * 1024;
    let length = file.metadata()?.len();
    let mut buf = Vec::new();
    file.by_ref().take(CAP).read_to_end(&mut buf)?;
    let mut job = Job::default();
    job.comments(&buf);
    if length > CAP {
        file.seek(SeekFrom::Start(length.saturating_sub(CAP)))?;
        buf.clear();
        file.take(CAP).read_to_end(&mut buf)?;
        job.comments(&buf);
    }
    Ok(job.sheet(name))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn spoken_materials_keep_their_own_balances() {
        let _lock = kit::test_lock();
        let ask = |s| spool(&command(s).unwrap());
        ask("My PLA spool has 155 grams left at 20 euros per kilo").unwrap();
        ask("My PLACF spool has fifty grams left").unwrap();
        for label in ["PLA-CF", "PLACF", "P L A C F", "P.L.A. C.F.", "PLA CF"] {
            let a = command(&format!("I used 1 g of {label}")).unwrap();
            assert_eq!(a["material"], "PLA-CF");
            spool(&a).unwrap();
        }
        assert!(ask("Reichen 45 Gramm PLA-CF?").unwrap().answer.contains("0.00 g"));
        let plain = ask("How much will 45 grams of PLA cost?").unwrap().answer;
        assert!(plain.contains("110.00 g") && plain.contains("0.90 EUR"));
        assert_eq!(command("Meine P.E.T.G.-Spule hat noch 210 Gramm").unwrap()["material"], "PETG");
        assert_eq!(command("My T P U spool has 325 g left").unwrap()["material"], "TPU");
        assert!(gave_price("My spool has 30 g left at €24,90", &json!(24.9)));
        assert!(!gave_price("My spool has 30 g left at €24,90", &json!(30)));
        for other in ["PLA+", "ABS", "PLA Silk", "PETG-CF", "PLA;PETG"] {
            assert!(material(other).is_none());
            assert!(command(&format!("I used 5 grams of {other}")).is_none());
        }
    }

    #[test]
    fn estimate_follow_ups_never_change_saved_weights_or_prices() {
        let _lock = kit::test_lock();
        let ask = |s| spool(&command(s).unwrap()).unwrap();
        ask("My PLACF spool has 50 g left");
        let q = ask("How much will 8 grams of PLA-CF cost?");
        assert!(q.answer.contains("price in euros") && q.answer.contains("42.00 g"));
        let mut estimate = q.estimate.unwrap();
        for price in ["It costs twenty euros per kilo", "Jay, it's €20/kg.", "Und bei 20 Euro pro Kilo?", "20 EUR/kg"] {
            let trial = spool(&estimate.follow_up(price).unwrap()).unwrap();
            assert!(trial.answer.contains("0.16 EUR"), "{price}: {}", trial.answer);
            let again = trial.estimate.unwrap().follow_up("What about thirty grams?").unwrap();
            let answer = spool(&again).unwrap().answer;
            assert!(answer.contains("20.00 g") && answer.contains("0.60 EUR"), "{answer}");
        }
        for other in ["I paid €12", "What about 30 mm?", "I used 12 g", "40 euros per hour", "It costs -5 euros per kg", "20 dollars per kg", "What about 30 g of PLA?"] {
            assert!(estimate.follow_up(other).is_none(), "{other}");
        }
        let q = ask("How much will 8 grams of PLA-CF cost?");
        assert!(q.answer.contains("price in euros") && q.answer.contains("42.00 g"));
        estimate.at -= crate::just_did::MEANT_FOR;
        assert!(estimate.follow_up("It costs 20 euros per kilo").is_none());
        ask("My PLA spool has 55 grams left at 19 euros per kilo");
        let q = ask("How much will 10 grams of PLA cost?").estimate.unwrap();
        let trial = spool(&q.follow_up("Und bei 24,50 Euro pro kg?").unwrap()).unwrap();
        assert!(trial.answer.contains("24.50 EUR/kg"));
        assert!(ask("How much will 10 grams of PLA cost?").answer.contains("0.19 EUR"));
    }

    #[test]
    fn estimates_from_one_slicer_material_and_scale_measurements_are_separate() {
        let _lock = kit::test_lock();
        let ask = |s| spool(&command(s).unwrap()).unwrap();
        ask("Meine PLA-Spule wiegt 540 Gramm, Leerspule wiegt 190 Gramm");
        assert_eq!(command("Meine PLA-Spule wiegt 400 Gramm").unwrap()["action"], "spools");
        let mut job = Job::default();
        job.comments(b";filament_type = PLA\n;filament used [g] = 50\n");
        let q = job.sheet("one.gcode").estimate.unwrap();
        let result = spool(&q.follow_up("It costs 15 euros per kilo").unwrap()).unwrap();
        assert!(result.answer.contains("300.00 g") && result.answer.contains("0.75 EUR"), "{}", result.answer);
        let q = result.estimate.unwrap();
        assert!(spool(&q.follow_up("Und für 20 Gramm?").unwrap()).unwrap().answer.contains("0.30 EUR"));
        let mut mixed = Job::default();
        mixed.comments(b";filament_type = PLA;PETG\n;filament used [g] = 8,5\n");
        assert!(mixed.sheet("two.gcode").estimate.is_none());
    }

    #[test]
    fn stock_changes_only_for_measurements_and_real_usage() {
        let _lock = kit::test_lock();
        let ask = |s| spool(&command(s).unwrap());
        ask("My PLA spool has 350g left at 20 euros per kilo.").unwrap();
        assert_eq!(command("My PLA spool has three hundred and fifty grams left at twenty euros per kilo."), command("My PLA spool has 350g left at 20 euros per kilo."));
        assert_eq!(command("How much will forty-five grams of PLA cost?"), command("How much will 45 grams of PLA cost?"));
        let quote = ask("How much will 45 grams of PLA cost?").unwrap().answer;
        assert!(quote.contains("305.00 g") && quote.contains("0.90 EUR"), "{quote}");
        assert!(ask("I used 400 g of PLA").is_err());
        assert!(ask("I used 24 grams of PLA").unwrap().answer.contains("326.00"));
        assert!(ask("Reichen 350 Gramm PLA?").unwrap().answer.contains("24.00 g"));
        assert!(ask("My PLA spool weighs 500 g, empty spool 170 g").unwrap().answer.contains("330.00"));
        assert!(ask("My PLA spool weighs 5 g, tare 100 g").is_err());
        assert_eq!(command("My PLA spool weighs 420 g").unwrap()["action"], "spools");
        assert!(ask("Do I have enough for 300 g of PLA?").unwrap().answer.contains("30.00 g"));
        assert!(command("I almost used 20 g of PLA").is_none());
        assert!(command("I used -5 g of PLA").is_none());
    }

    #[test]
    fn slicer_comments_use_totals_detect_wrong_printer_and_ignore_instructions() {
        let _lock = kit::test_lock();
        let mut j = Job::default();
        j.comments(b"G28 ;TIME:3000\n; printer_model = ELEGOO Centauri Carbon 2\n;filament used [g] = 4.3,1.9\n; total filament used [g] = 8.00\n; estimated printing time (normal mode) = 1h 2m 5s\n;filament_type = PLA;PETG\n;M112\n");
        let s = j.sheet("test.gcode");
        assert!(s.answer.contains("mismatch") && s.body.contains("8.00 g") && s.body.contains("1h 2m"));
        assert!(!s.answer.contains("3000") && !s.body.contains("112") && !s.body.contains("PLA"));
        let mut j = Job::default();
        j.comments(b";printer_model=ELEGOO Centauri 2\n;TIME:3640\n;filament used [mm] = 8800,500\n;filament used [g]=NaN\n");
        let s = j.sheet("test.gcode");
        assert!(s.answer.contains("61 min") && s.answer.contains("9.30 metres") && !s.answer.contains("NaN"));
        assert!(s.body.contains("names the Centauri 2"));
        let mut j = Job::default();
        j.comments(b"; model printing time: 12m 4s; total estimated time: 15m 7s\n; filament total weight [g] : 42.6\n");
        let s = j.sheet("test.gcode");
        assert!(s.answer.contains("15m 7s") && s.answer.contains("42.60 g"), "{}", s.answer);
    }
}
