//! What a drill asks besides sums and the capitals of countries: the elements by their symbols, the capitals of
//! the American and the German states, and the irregular English verbs.

use std::sync::LazyLock;

/// Symbol, English name, German name.
const ELEMENTS: &str = "H:Hydrogen:Wasserstoff|He:Helium|Li:Lithium|Be:Beryllium|B:Boron:Bor|C:Carbon:Kohlenstoff|N:Nitrogen:Stickstoff|O:Oxygen:Sauerstoff|F:Fluorine:Fluor|Ne:Neon|\
Na:Sodium:Natrium|Mg:Magnesium|Al:Aluminium|Si:Silicon:Silizium|P:Phosphorus:Phosphor|S:Sulfur:Schwefel|Cl:Chlorine:Chlor|Ar:Argon|K:Potassium:Kalium|Ca:Calcium:Kalzium|Sc:Scandium|\
Ti:Titanium:Titan|V:Vanadium|Cr:Chromium:Chrom|Mn:Manganese:Mangan|Fe:Iron:Eisen|Co:Cobalt:Kobalt|Ni:Nickel|Cu:Copper:Kupfer|Zn:Zinc:Zink|Ga:Gallium|Ge:Germanium|As:Arsenic:Arsen|\
Se:Selenium:Selen|Br:Bromine:Brom|Kr:Krypton|Rb:Rubidium|Sr:Strontium|Y:Yttrium|Zr:Zirconium:Zirkonium|Nb:Niobium:Niob|Mo:Molybdenum:Molybdän|Tc:Technetium|Ru:Ruthenium|Rh:Rhodium|\
Pd:Palladium|Ag:Silver:Silber|Cd:Cadmium|In:Indium|Sn:Tin:Zinn|Sb:Antimony:Antimon|Te:Tellurium:Tellur|I:Iodine:Jod|Xe:Xenon|Cs:Caesium:Cäsium|Ba:Barium|W:Tungsten:Wolfram|Os:Osmium|\
Ir:Iridium|Pt:Platinum:Platin|Au:Gold|Hg:Mercury:Quecksilber|Pb:Lead:Blei|Bi:Bismuth:Bismut|Po:Polonium|Rn:Radon|Ra:Radium|U:Uranium:Uran|Pu:Plutonium";

/// State, capital.
const AMERICA: &str = "Alabama:Montgomery|Alaska:Juneau|Arizona:Phoenix|Arkansas:Little Rock|California:Sacramento|Colorado:Denver|Connecticut:Hartford|Delaware:Dover|Florida:Tallahassee|\
Georgia:Atlanta|Hawaii:Honolulu|Idaho:Boise|Illinois:Springfield|Indiana:Indianapolis|Iowa:Des Moines|Kansas:Topeka|Kentucky:Frankfort|Louisiana:Baton Rouge|Maine:Augusta|\
Maryland:Annapolis|Massachusetts:Boston|Michigan:Lansing|Minnesota:Saint Paul|Mississippi:Jackson|Missouri:Jefferson City|Montana:Helena|Nebraska:Lincoln|Nevada:Carson City|\
New Hampshire:Concord|New Jersey:Trenton|New Mexico:Santa Fe|New York:Albany|North Carolina:Raleigh|North Dakota:Bismarck|Ohio:Columbus|Oklahoma:Oklahoma City|Oregon:Salem|\
Pennsylvania:Harrisburg|Rhode Island:Providence|South Carolina:Columbia|South Dakota:Pierre|Tennessee:Nashville|Texas:Austin|Utah:Salt Lake City|Vermont:Montpelier|Virginia:Richmond|\
Washington:Olympia|West Virginia:Charleston|Wisconsin:Madison|Wyoming:Cheyenne";

/// State, capital, its German name. (Berlin, Hamburg and Bremen are their own capitals.)
const GERMANY: &str = "Baden-Württemberg:Stuttgart|Bavaria:Munich:München|Brandenburg:Potsdam|Hesse:Wiesbaden|Mecklenburg-Western Pomerania:Schwerin|Lower Saxony:Hanover:Hannover|\
North Rhine-Westphalia:Düsseldorf|Rhineland-Palatinate:Mainz|Saarland:Saarbrücken|Saxony:Dresden|Saxony-Anhalt:Magdeburg|Schleswig-Holstein:Kiel|Thuringia:Erfurt";

/// Verb, past, participle.
const VERBS: &str = "become:became:become|begin:began:begun|blow:blew:blown|break:broke:broken|bring:brought:brought|build:built:built|buy:bought:bought|catch:caught:caught|choose:chose:chosen|\
come:came:come|cut:cut:cut|do:did:done|draw:drew:drawn|drink:drank:drunk|drive:drove:driven|eat:ate:eaten|fall:fell:fallen|feel:felt:felt|fight:fought:fought|find:found:found|fly:flew:flown|\
forget:forgot:forgotten|freeze:froze:frozen|get:got:got|give:gave:given|go:went:gone|grow:grew:grown|have:had:had|hear:heard:heard|hide:hid:hidden|hit:hit:hit|hold:held:held|keep:kept:kept|\
know:knew:known|lead:led:led|leave:left:left|lend:lent:lent|let:let:let|lose:lost:lost|make:made:made|mean:meant:meant|meet:met:met|pay:paid:paid|put:put:put|ride:rode:ridden|ring:rang:rung|\
rise:rose:risen|run:ran:run|say:said:said|see:saw:seen|sell:sold:sold|send:sent:sent|shake:shook:shaken|shoot:shot:shot|sing:sang:sung|sink:sank:sunk|sit:sat:sat|sleep:slept:slept|\
speak:spoke:spoken|spend:spent:spent|stand:stood:stood|steal:stole:stolen|swear:swore:sworn|swim:swam:swum|take:took:taken|teach:taught:taught|tear:tore:torn|tell:told:told|\
think:thought:thought|throw:threw:thrown|understand:understood:understood|wake:woke:woken|wear:wore:worn|win:won:won|write:wrote:written";

/// The subjects as the drill's calls name them, with what he calls them; the first are the capitals of countries.
pub const KINDS: [(&str, &str); 5] =
    [("capitals", "Capitals"), ("elements", "The elements"), ("us_states", "The capitals of the American states"), ("german_states", "The capitals of the German states"), ("verbs", "Irregular verbs")];

fn table(kind: usize) -> &'static [Vec<&'static str>] {
    static TABLES: LazyLock<[Vec<Vec<&str>>; 4]> = LazyLock::new(|| [ELEMENTS, AMERICA, GERMANY, VERBS].map(|t| t.split('|').map(|row| row.split(':').collect()).collect()));
    &TABLES[kind - 1]
}

pub fn count(kind: usize) -> usize {
    table(kind).len()
}

/// "the element with the symbol Fe", "the capital of Texas", "the past forms of go".
pub fn asked(kind: usize, n: usize) -> String {
    let what = table(kind)[n][0];
    match kind {
        1 => format!("the element with the symbol {what}"),
        4 => format!("the past forms of {what}"),
        _ => format!("the capital of {what}"),
    }
}

/// The answer as he says it: "iron", "Austin", "went, gone".
pub fn told(kind: usize, n: usize) -> String {
    let row = &table(kind)[n];
    match kind {
        1 => row[1].to_lowercase(),
        4 => row[1..].join(", "),
        _ => row[1].to_string(),
    }
}

/// Whether these words are the answer. (Words that sound alike are written one for the other: "through, thrown".)
pub fn is(kind: usize, n: usize, said: &str) -> bool {
    const ALIKE: [(&str, &str); 14] = [
        ("through", "threw"), ("new", "knew"), ("one", "won"), ("blue", "blew"), ("flu", "flew"), ("lead", "led"), ("war", "wore"), ("road", "rode"), ("eight", "ate"), ("maid", "made"),
        ("court", "caught"), ("cent", "sent"), ("rows", "rose"), ("red", "read"),
    ];
    let row = &table(kind)[n];
    if kind != 4 {
        return row[1..].iter().any(|name| crate::song_quiz::is_named(&[said], name, ""));
    }
    let words = said.split(|c: char| !c.is_alphanumeric()).filter(|w| !matches!(*w, "" | "and" | "then" | "has" | "have" | "und"));
    let words: Vec<&str> = words.map(|w| ALIKE.iter().find(|(heard, _)| *heard == w).map_or(w, |(_, meant)| meant)).collect();
    words.windows(2).any(|two| two == &row[1..])
}

/// How the subjects are said, for the drill's own "quiz me on …".
pub const SAID: [(&str, &str); 4] = [
    ("elements", r"(?:the\s+)?(?:periodic\s+table(?:\s+of\s+(?:the\s+)?elements)?|(?:chemical\s+)?elements(?:\s+symbols?)?|(?:chemical|element)\s+symbols)|(?:das\s+)?periodensystem|(?:die\s+)?chemischen\s+(?:elemente|symbole)"),
    (
        "us_states",
        r"(?:the\s+)?(?:(?:us|usa|american)\s+(?:states?(?:\s+(?:and\s+(?:their\s+)?)?capitals)?)|state\s+capitals|capitals\s+of\s+(?:the\s+)?(?:us|usa|american)(?:\s+states)?|states\s+of\s+(?:america|the\s+usa?))|(?:die\s+)?(?:us|amerikanischen)\s+(?:bundes)?staaten",
    ),
    ("german_states", r"(?:the\s+)?(?:german\s+states?(?:\s+(?:and\s+(?:their\s+)?)?capitals)?|states\s+of\s+germany|capitals\s+of\s+(?:the\s+)?german\s+states)|(?:die\s+)?(?:deutschen\s+)?(?:bundesländer|landeshauptstädte)"),
    ("verbs", r"(?:the\s+)?(?:english\s+)?irregular\s+(?:english\s+)?verbs(?:\s+forms)?|(?:die\s+)?unregelmäßigen?\s+(?:englischen\s+)?verben"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_fact_is_whole_and_its_own_answer() {
        for (kind, len, parts) in [(1, 69, 2..=3), (2, 50, 2..=2), (3, 13, 2..=3), (4, 75, 3..=3)] {
            assert_eq!(count(kind), len, "{}", KINDS[kind].0);
            let mut first: Vec<_> = table(kind).iter().map(|row| row[0]).collect();
            first.sort_unstable();
            first.dedup();
            assert_eq!(first.len(), len, "{}: one twice", KINDS[kind].0);
            for (n, row) in table(kind).iter().enumerate() {
                assert!(parts.contains(&row.len()) && row.iter().all(|w| !w.is_empty() && w.trim() == *w), "{row:?}");
                assert!(is(kind, n, &told(kind, n).to_lowercase()), "{row:?}");
            }
        }
        let find = |kind: usize, what: &str| table(kind).iter().position(|row| row[0] == what).unwrap();
        for (kind, what, said, right) in [
            (1, "Fe", "iron", true), (1, "Fe", "eisen", true), (1, "Fe", "gold", false), (1, "Al", "aluminum", true), (1, "S", "sulphur", true), (3, "Bavaria", "münchen", true), (2, "Texas", "houston", false),
            (4, "go", "went gone", true), (4, "go", "go went and gone", true), (4, "go", "goed", false), (4, "throw", "through thrown", true), (4, "go", "gone went", false),
        ] {
            assert_eq!(is(kind, find(kind, what), said), right, "{what}: {said}");
        }
    }
}
