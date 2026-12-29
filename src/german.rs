//! A German order in the English his rules read. Most of them were written for English: of 9,800 everyday orders
//! said in both languages they read a third fewer in German, and the rest waited for the language model. Nothing is
//! guessed here. A sentence has a thing he knows, a deed, perhaps a day, a time, a place or a name where one can
//! stand, and every other word of it must be one that says nothing. What comes out is a wording like any other
//! (`ways::candidates`): it counts only where a rule reads it, and only when nothing has read the sentence itself.

use crate::listening_lock::number_word;
use std::collections::HashSet;
use std::ops::Range;
use std::sync::LazyLock;

/// Words that may stand anywhere and say nothing. (No "nicht", "kein", "wenn", "bis": they say much.)
const IDLE: &str = "bitte|mal|doch|eben|einfach|kurz|schnell|jetzt|gerade|sofort|nun|dann|also|auch|schon|noch|momentan|aktuell|mir|mich|uns|du|ich|wir|sie|es|er|der|die|das|den|dem|des|ein|eine|einen|einem|einer|eines|mein*|dein*|unser*|dies*|am|an|auf|aus|bei|für|im|in|ins|vom|von|zu|zum|zur|um|mit|kannst|könntest|könnten|kann|können|würdest|würden|würde|möchte|will|hätte|gern|gerne|hallo|hey|okay|ok|danke|ja|hier|so|dass|sir|jai|jay|irgendwelche|irgendwas|irgendein|irgendeinen|nochmal|wieder|dafür|davon|sein|ist|sind|war|wird|werden|soll|sollte|lass|sag|sage|sagen|gib|geben|wissen|weißt|verrate|verraten|erzähl*|nenn*|mitteilen|teile|drin|drinnen|darin|muss|müssen|müsste|sollen|bräuchte|fürs|ans|aufs|beim|da|denn";
/// Words no name has in it: with them it is a sentence of its own.
const NO_NAME: &str = "bis|dass|ich|mich|mir|es|sie|uhr|und|oder|zu|auf|nicht|kein|keine|keinen|zwischen|jeden|brauche|brauchen|habe|hat|ist|sind|war|warst|wird|werden|leer|rechtzeitig|eingeladen|etwas|alles|damit|weil|wenn|nächsten|nächste|nächster|paar|tagen|hatte|hatten|aktuellen|aktuelle|haben|was|wie|wann|wer|wo|welche|welcher|geplanten|frei|ändere|ändern|verschiebe|verschieben|öffne|öffnen|zeige|sage|kalander|kalender|termin";
const TAKES_OUT: &str = "lösch*|entfern*|streich*|deaktivier*|stornier*|cancel*|beseitig*|abbrechen|aufheben|abschaffen|vernichten|rausschmeißen|rausnehmen|weg|tilge*|brich|breche";
const SHOWS: &str = "zeig*|anzeigen|welche|welcher|welches|welchen|was|liste|auflisten|prüf*|überprüf*|check*|lies|lese|les|vorlesen|gibt es|gibt|habe|hab|haben|wie lauten|wie lautet|wie|öffne*|sehen|hören|schau*";
const MAKES: &str = "erstell*|mach|mache|machen|leg|lege|anlegen|erzeug*|richte*|einrichten|programmier*|stell|stelle|stellen|setz|setze|setzen|aktivier*|füg|füge|hinzufügen|hinzu|trag|trage|eintragen|plan|plane|planen|vereinbar*|beginn*|start*|brauche|brauch|neu|neue|neuen|neuer|neues|einfügen|ein|an";

/// What says that a sentence is German: without one of these (or an umlaut) it costs a look and nothing more.
static MARKS: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    const MORE: &str = "diese|dieser|dieses|diesen|spielt|wecker|weckruf|alarme|licht|lichter|lichts|lampe|lampen|beleuchtung|lauter|leiser|leise|laut|stumm|stummschalten|lautsprecher|liste|listen|einkaufsliste|einkaufszettel|termin|termine|kalender|treffen|besprechung|besprechungen|veranstaltung|veranstaltungen|wetter|wetterbericht|wettervorhersage|regen|regnet|schneit|schnee|temperatur|nachrichten|schlagzeilen|neuigkeiten|lied|lieder|uhrzeit|uhr|zeit|datum|musik|wiederholen|wiederhole|mische|heute|erinnerungen|erinnerung|ausschalten|einschalten|ausmachen|anmachen|entferne|entfernen|streiche|zeige|zeig|aktiviere|deaktiviere|ruhe|stille|aufdrehen|dimme";
    const ENGLISH: &str = "an|am|in|hey|okay|ok|so|er|war|was|will|die|also|des|du|es|sir|jai|jay|neu|start|plan";
    [IDLE, TAKES_OUT, SHOWS, MAKES, MORE].iter().flat_map(|list| list.split('|')).filter(|word| !word.contains(['*', ' ']) && !ENGLISH.split('|').any(|english| english == *word)).collect()
});

const WEEK: [(&str, &str); 7] = [("montag*", "monday"), ("dienstag*", "tuesday"), ("mittwoch*", "wednesday"), ("donnerstag*", "thursday"), ("freitag*", "friday"), ("samstag*|sonnabend*", "saturday"), ("sonntag*", "sunday")];
const MONTHS: [&str; 12] = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];
const MONATE: [&str; 12] = ["januar", "februar", "märz", "april", "mai", "juni", "juli", "august", "september", "oktober", "november", "dezember"];
const DAYS: [(&str, &str); 20] = [
    ("heute abend|heute nacht|heutigen abend|diesen abend|diese nacht", "tonight"),
    ("heute nachmittag|diesen nachmittag", "this afternoon"),
    ("heute morgen|heute früh|heute vormittag|diesen morgen", "this morning"),
    ("morgen früh|morgen vormittag|morgen in der früh", "tomorrow morning"),
    ("morgen abend|morgen nacht", "tomorrow evening"),
    ("morgen nachmittag", "tomorrow afternoon"),
    ("übermorgen", "the day after tomorrow"),
    ("jeden tag|täglich", "every day"),
    ("jeden morgen", "every morning"),
    ("an den wochenenden|am wochenende|dieses wochenende|das wochenende|kommende wochenende|kommendes wochenende|wochenende", "this weekend"),
    ("nächstes wochenende|nächsten wochenende", "next weekend"),
    ("dieswöchige*|diese woche|dieser woche|der woche|die woche", "this week"),
    ("nächste woche|nächsten woche|nächster woche|kommende woche|kommenden woche", "next week"),
    ("diesen monat|diesem monat|dieses monats", "this month"),
    ("nächsten monat|nächsten monats|kommenden monat", "next month"),
    ("dieses jahr|diesem jahr", "this year"),
    ("heute|heutige*", "today"),
    ("morgen|morgige*", "tomorrow"),
    ("gestern|gestrige*", "yesterday"),
    ("unter der woche|werktags|an werktagen|jeden wochentag|an wochentagen|wochentags", "on weekdays"),
];
const ROOMS: [(&str, &str); 16] = [
    ("wohnzimmer*|wohnraum*", "living room"),
    ("schlafzimmer*", "bedroom"),
    ("küche|küchen", "kitchen"),
    ("badezimmer*|bad", "bathroom"),
    ("flur*|gang", "hallway"),
    ("esszimmer*", "dining room"),
    ("kinderzimmer*", "kids room"),
    ("büro*|arbeitszimmer*", "office"),
    ("keller*", "basement"),
    ("garage", "garage"),
    ("garten*", "garden"),
    ("balkon*", "balcony"),
    ("veranda*", "porch"),
    ("dachboden*", "attic"),
    ("haus|hauses|zuhause|zu hause|wohnung|ganzen haus|im haus", "house"),
    ("zimmer|zimmers|raum|raumes|raums", "room"),
];
const COLOURS: [(&str, &str); 11] = [
    ("rot|rote|rotes|roten", "red"),
    ("blau|blaue|blaues|blauen", "blue"),
    ("grün|grüne|grünes|grünen", "green"),
    ("gelb|gelbe|gelbes|gelben", "yellow"),
    ("orange|orangen", "orange"),
    ("lila|violett|purpur", "purple"),
    ("rosa|pink", "pink"),
    ("weiß|weiss|weißes", "white"),
    ("warmweiß|warmes weiß", "warm white"),
    ("türkis", "turquoise"),
    ("gold|goldene", "gold"),
];

/// The words of a sentence, and which of them are used up.
#[derive(Clone)]
pub(crate) struct Said<'a> {
    pub w: Vec<&'a str>,
    pub used: Vec<bool>,
    /// Which of them say nothing.
    pub idle: Vec<bool>,
    /// What may stand before a name in this language, and what no name has in it.
    pub articles: &'static str,
    pub no_name: &'static str,
}

/// "lösch*" begins so, "*liste" ends so.
fn fits(pattern: &str, word: &str) -> bool {
    match (pattern.strip_suffix('*'), pattern.strip_prefix('*')) {
        (Some(begins), _) => word.starts_with(begins),
        (_, Some(ends)) => word.ends_with(ends) && word.len() > ends.len(),
        _ => pattern == word,
    }
}

impl<'a> Said<'a> {
    /// Where one of these stands ("a|b c": words and phrases), the longest first, among what is not used yet.
    pub fn find(&self, any: &str) -> Option<Range<usize>> {
        let found = |i: usize| {
            if self.used[i] {
                return None;
            }
            let long = |phrase: &str| phrase.split(' ').zip(i..).try_fold(0, |n, (p, k)| (k < self.w.len() && !self.used[k] && fits(p, self.w[k])).then_some(n + 1));
            any.split('|').filter_map(long).max().map(|n| i..i + n)
        };
        (0..self.w.len()).find_map(found)
    }

    pub fn has(&self, any: &str) -> bool {
        self.find(any).is_some()
    }

    /// All of these are used up; whether there was one.
    pub fn take(&mut self, any: &str) -> bool {
        let mut taken = false;
        while let Some(at) = self.find(any) {
            self.used[at].fill(true);
            taken = true;
        }
        taken
    }

    /// What a table has for the first of its entries that is said.
    fn of(&mut self, table: &[(&str, &'static str)]) -> Option<&'static str> {
        table.iter().find(|(german, _)| self.take(german)).map(|(_, english)| *english)
    }

    /// The words that say something and are not used yet: where they stand, if in one piece.
    pub fn open(&self) -> Option<Range<usize>> {
        let open: Vec<usize> = (0..self.w.len()).filter(|i| !self.used[*i] && !self.idle[*i]).collect();
        let at = *open.first()?..open.last()? + 1;
        at.clone().all(|i| !self.used[i]).then_some(at)
    }

    /// The word after what is open.
    pub fn open_end(&self) -> Option<usize> {
        self.open().map(|at| at.end)
    }

    /// Whether every word has been understood.
    pub fn done(&self) -> bool {
        self.used.iter().zip(&self.idle).all(|(used, idle)| *used || *idle)
    }

    /// What is left, as a name: it must be all there is, behind one of these words (none: anywhere). No name has a
    /// figure in it, or words that make a sentence of its own.
    pub fn name(&mut self, behind: &str) -> Option<String> {
        let at = self.open()?;
        let mut before = at.start;
        while before > 0 && self.articles.split('|').any(|article| article == self.w[before - 1]) {
            before -= 1;
        }
        let stands = behind.is_empty() || before > 0 && behind.split('|').any(|word| word == self.w[before - 1]);
        let name = self.w[at.clone()].join(" ");
        let plain = at.len() < 6 && self.w[at.clone()].iter().all(|word| number_word(word).is_none() && !self.no_name.split('|').any(|no| no == *word));
        self.used[at].fill(true);
        (stands && plain && self.done()).then_some(name)
    }

    /// The same as a place on the map ("in meiner Gegend", "in dieser Zeitzone" are none).
    fn place(&mut self) -> Option<String> {
        const NONE: &str = "gegend|nähe|umgebung|stadt|hauptstadt|ort|region|zeit|zeitzone|zeitzonen|standard|welt|norden|süden|osten|westen|land|anderen|da|woche|schulwoche|zuhause|hause|folgenden|monat|tag|tage|jahr";
        self.name("in|für|von|bei|aus").filter(|place| place.split(' ').count() < 4 && !place.contains('.') && place.split(' ').all(|word| word.len() < 25 && !NONE.split('|').any(|no| no == word)))
    }

    fn number(&self, i: usize) -> Option<u64> {
        (!*self.used.get(i)?).then(|| number_word(self.w[i])).flatten()
    }

    /// "Am Dienstag", "morgen früh", "am dritten März": the day in English.
    fn day(&mut self) -> Option<String> {
        for (month, english) in MONATE.iter().zip(MONTHS) {
            if let Some(at) = self.find(month).filter(|at| at.start > 0) {
                let day = ordinal(self.w[at.start - 1]).or_else(|| self.number(at.start - 1)).filter(|n| (1..32).contains(n))?;
                self.used[at.start - 1..at.end].fill(true);
                return Some(format!("on {english} {day}"));
            }
        }
        for (german, english) in WEEK {
            if let Some(at) = self.find(german) {
                let every = at.start > 0 && matches!(self.w[at.start - 1], "jeden" | "jedem") || self.w[at.start].ends_with("tags") || self.w[at.start] == "mittwochs";
                let next = at.start > 0 && matches!(self.w[at.start - 1], "nächsten" | "kommenden" | "nächster");
                self.used[at.start - usize::from(every && at.start > 0 && self.w[at.start - 1].starts_with("jede") || next)..at.end].fill(true);
                let part = [("morgen|früh|vormittag", " morning"), ("nachmittag", " afternoon"), ("abend|nacht", " evening")].iter().find(|(said, _)| self.find(said).is_some_and(|part| part.start == at.end)).copied();
                if let Some((said, _)) = part {
                    self.take(said);
                }
                return Some(format!("{} {english}{}", if every { "every" } else if next { "next" } else { "on" }, part.map_or("", |(_, english)| english)));
            }
        }
        // ("Am zwölften.")
        let nth = |i: &usize| (*i > 0 && !self.used[*i] && matches!(self.w[*i - 1], "am" | "vom" | "zum")).then(|| ordinal(self.w[*i])).flatten().filter(|n| (1..32).contains(n));
        if let Some((i, n)) = (0..self.w.len()).find_map(|i| Some((i, nth(&i)?))) {
            self.used[i] = true;
            return Some(format!("on the {n}{}", match n { 1 | 21 | 31 => "st", 2 | 22 => "nd", 3 | 23 => "rd", _ => "th" }));
        }
        self.of(&DAYS).map(String::from)
    }

    /// "Um halb acht", "achtzehn Uhr dreißig", "sechs Uhr abends": the time as his rules read it.
    fn time(&mut self) -> Option<String> {
        if self.take("mitternacht") {
            return Some("midnight".into());
        }
        let (mut hour, mut minute, at) = (0..self.w.len()).find_map(|i| {
            let word = |k: usize| self.w.get(k).filter(|_| !self.used[k]).copied();
            // ("6:30 Uhr" comes without its colon, "6.30 Uhr" as it is.)
            let figure = |word: Option<&str>| word.filter(|word| word.len() == 2).and_then(|word| word.parse::<u64>().ok()).filter(|m| *m < 60);
            let full = word(i).and_then(|word| word.split_once('.')).and_then(|(h, m)| Some((h.parse::<u64>().ok()?, figure(Some(m))?, 1)));
            let full = full.or_else(|| Some((self.number(i)?, figure(word(i + 1))?, 2))).filter(|(h, ..)| *h < 25);
            if let Some((h, m, n)) = full.filter(|(.., n)| word(i + n) == Some("uhr") || i > 0 && matches!(self.w[i - 1], "um" | "gegen")) {
                return Some((h % 24, m, i..i + n + usize::from(word(i + n) == Some("uhr"))));
            }
            if word(i) == Some("halb") {
                let n = self.number(i + 1)?;
                return Some(((n + 23) % 24, 30, i..i + 2 + usize::from(word(i + 2) == Some("uhr"))));
            }
            if word(i) == Some("viertel") && matches!(word(i + 1), Some("vor" | "nach")) {
                let n = self.number(i + 2)?;
                let to = i + 3 + usize::from(word(i + 3) == Some("uhr"));
                return Some(if word(i + 1) == Some("vor") { ((n + 23) % 24, 45, i..to) } else { (n, 15, i..to) });
            }
            let n = self.number(i).filter(|n| *n < 25)?;
            if word(i + 1) == Some("uhr") {
                // ("Um sechs Uhr einen Wecker" is no 6:01.)
                let minute = self.number(i + 2).filter(|m| *m < 60 && !(*m == 1 && self.w[i + 2].starts_with("ein")) && !matches!(word(i + 3), Some("minuten" | "stunden" | "prozent")));
                return Some((n % 24, minute.unwrap_or(0), i..i + 2 + usize::from(minute.is_some())));
            }
            (i > 0 && matches!(self.w[i - 1], "um" | "gegen") && !matches!(word(i + 1), Some("minuten" | "stunden" | "prozent" | "grad" | "tage"))).then_some((n, 0, i..i + 1))
        }).or_else(|| {
            let at = self.find("mittag|mittags")?;
            Some((12, 0, at))
        })?;
        self.used[at].fill(true);
        let late = self.take("abends|nachmittags|am abend|am nachmittag|nachts|in der nacht");
        let early = !late && self.take("morgens|vormittags|in der früh|am morgen|früh|am vormittag");
        if late && hour < 12 && hour > 0 && !(self.w.contains(&"nachts") && hour < 6) {
            hour += 12;
        }
        minute %= 60;
        Some(match (hour, minute) {
            (12, 0) => "noon".into(),
            (h, 0) if h < 12 && !early => h.to_string(),
            (h, m) => format!("{h}:{m:02}{}", if early && h < 12 { " am" } else { "" }),
        })
    }

    /// "Für fünf Minuten", "eine halbe Stunde": how long.
    fn span(&mut self) -> Option<String> {
        const UNITS: [(&str, &str); 4] = [("sekunde|sekunden", "seconds"), ("minute|minuten", "minutes"), ("stunde|stunden", "hours"), ("tag|tage|tagen", "days")];
        for (german, english) in UNITS {
            let Some(at) = self.find(german).filter(|at| at.start > 0) else { continue };
            let before = self.w[at.start - 1];
            let (from, said) = match (before, number_word(before)) {
                ("halbe" | "halben", _) => (at.start - 1, "30 minutes".to_string()),
                (_, Some(n)) => (at.start - 1, format!("{n} {}", if n == 1 { english.trim_end_matches('s') } else { english })),
                ("nächste" | "nächsten", _) => (at.start - 1, format!("1 {}", english.trim_end_matches('s'))),
                _ => continue,
            };
            self.used[from..at.end].fill(true);
            return Some(said);
        }
        None
    }

    /// "Zeig", "lies … vor", "welche … habe ich".
    fn shows(&mut self) -> bool {
        self.take(SHOWS) && (self.take("vor|an|auf") || true)
    }

    /// "Schalte … aus", "ausschalten", "mach … an": one of `verbs` with one of `ends`, or a word of both.
    fn does(&mut self, whole: &str, ends: &str) -> bool {
        const VERBS: &str = "schalt|schalte|schalten|mach|mache|machen|dreh|drehe|drehen|stell|stelle|stellen|knips|knipse|tu|tue|setz|setze|fahr|fahre|nimm|bring|bringe";
        if self.take(whole) {
            return true;
        }
        // (Its second half stands at the end, or right behind it: "ab jetzt" is none.)
        let Some(verb) = self.find(VERBS) else { return false };
        let end = (0..self.w.len()).rfind(|i| !self.used[*i] && ends.split('|').any(|end| end == self.w[*i]));
        let Some(end) = end.filter(|end| *end == verb.end || self.w[end + 1..].iter().all(|word| matches!(*word, "jetzt" | "sofort" | "danke" | "jai"))) else { return false };
        self.used[end] = true;
        self.take(VERBS)
    }

    /// " a bit", where he said so.
    fn a_bit(&mut self) -> &'static str {
        if self.take("ein bisschen|bisschen|ein wenig|wenig|etwas|ein stück") { " a bit" } else { "" }
    }
}

/// "Dritten", "einundzwanzigste", "3.".
fn ordinal(word: &str) -> Option<u64> {
    let stem = word.trim_end_matches('.');
    if let Some(n) = number_word(stem).filter(|_| stem.len() < word.len()) {
        return Some(n);
    }
    let stem = ["sten", "ster", "ste", "ten", "ter", "te"].iter().find_map(|end| word.strip_suffix(end))?;
    match stem {
        "er" => Some(1),
        "drit" => Some(3),
        "sieb" => Some(7),
        "ach" => Some(8),
        _ => number_word(stem),
    }
}

/// " on tuesday at 6".
fn when(day: &Option<String>, time: &Option<String>) -> String {
    let day = day.as_ref().map_or(String::new(), |day| format!(" {day}"));
    format!("{day}{}", time.as_ref().map_or(String::new(), |at| format!(" at {at}")))
}

fn alarm(s: &mut Said) -> Option<String> {
    let wakes = s.take("weck|wecke|wecken|aufwecken|aufzuwecken|wach|alarmiere|alarmier") && s.has("mich");
    let named = s.take("wecker|weckers|weckern|alarm|alarme|alarmen|alarms|weckruf|weckrufe|weckalarm|weckzeit|weckzeiten|aufwachalarm|aufwach|zeit vom wecker");
    if !named && !wakes || s.has("nicht|kein|keinen|keine|öffne*") {
        return None;
    }
    let span = if s.take("ab jetzt|von jetzt an") || s.has("in|für") { s.span() } else { None };
    let (time, day) = (s.time(), s.day());
    if wakes && !named {
        s.take("auf|um|gegen");
        let when = span.map_or_else(|| when(&day, &time), |span| format!(" in {span}"));
        return (s.done() && !when.is_empty()).then(|| format!("wake me{when}"));
    }
    let all = s.take("alle|allen|aller|sämtliche|alles");
    let which = s.of(&[("nächste*", "next "), ("erste|ersten|erster|erstes", "first "), ("letzte*", "last ")]).unwrap_or("");
    let asks = s.has("geht|gehen|klingelt|klingeln|habe|hab|ist|sind|gibt|weckt|sag|sage|nenn*|erzähl*");
    s.take("gestellt*|eingestellt*|eingerichtet*|aktiv|aktive|aktiven|gesetzt*|gespeichert*|vorhanden*|programmiert*|klingel*|klingeln|los|geht|gehen|losgehen|weckt");
    if s.take(TAKES_OUT) || s.does("ausschalten|ausstellen|ausmachen|abstellen|abschalten", "aus|ab") {
        s.take("ab");
        // (A week of alarms, or one of every day: which are meant is not for a word to say.)
        let day = match day {
            Some(day) if day.contains("every") || day.contains("week") || day.contains("month") || day.contains("year") || time.is_none() && day.contains("ing") => return None,
            Some(day) if day.starts_with("on ") => format!(" {day}"),
            Some(day) => format!(" for {day}"),
            None => String::new(),
        };
        let it = if all { "all my alarms".to_string() } else { format!("my {which}alarm") };
        return s.done().then(|| format!("delete {it}{}{day}", time.map_or(String::new(), |at| format!(" at {at}"))));
    }
    if s.take("wann|zu welcher zeit|zu welcher uhrzeit|um wie viel uhr|um wieviel uhr|auf welche uhrzeit|auf welche zeit|für welche uhrzeit|für welche zeit|welche uhrzeit|welche zeit|zeit|uhrzeit") {
        s.shows();
        return (s.done() && time.is_none()).then(|| format!("when is my {which}alarm{}", when(&day, &None)));
    }
    let sets = s.has("stell|stelle|setz|setze|erstell*|mach|mache|richte*|einrichten|stellen|programmier*|füg|füge|brauche|hinzufügen|neuen|hätte|möchte einen|will einen");
    if !sets && (s.shows() || asks || s.w[0] == "meine") || all || !which.is_empty() {
        s.shows();
        return s.done().then(|| if let Some(at) = time { format!("is there an alarm for {at}{}", when(&day, &None)) } else { format!("what alarms do I have{}", when(&day, &None)) });
    }
    s.take(MAKES);
    let at = span.map(|span| format!(" in {span}")).or_else(|| time.map(|at| format!(" for {at}")));
    (s.done() && (at.is_some() || sets)).then(|| format!("set an alarm{}{}", at.unwrap_or_default(), when(&day, &None)))
}

fn clock(s: &mut Said) -> Option<String> {
    const TIME: &str = "wie spät ist es|wie spät es ist|wie spät ist|wie spät es|wie spät|wie viel uhr ist es|wieviel uhr ist es|wie viel uhr es ist|wieviel uhr es ist|wie viel uhr|wieviel uhr|welche uhrzeit|welche zeit|uhrzeit|ortszeit|aktuelle zeit|genaue zeit|momentane zeit|jetzige zeit|die zeit";
    if s.take(TIME) || s.has("in|von|für") && s.take("zeit") {
        s.take("erfahren|nennen|nenen|gegenwärtig*|augenblicklich*|exakt*|aktuell*|genau*|lokal*|lautet|was|wie|zeig|zeige|zeigen|anzeigen|haben|überprüf*|prüf*|check*|momentan*|jetzige*|bescheid|derzeit|derzeitige*|haben");
        if s.done() {
            return Some("what time is it".into());
        }
        return s.place().map(|place| format!("what time is it in {place}"));
    }
    const DATE: &str = "datum|wievielten|wievielte|wochentag|welcher tag|welchen tag|welcher wochentag";
    if !s.has(DATE) || s.has("diesem") {
        return None;
    }
    let day = s.day().filter(|day| day != "today");
    s.take(DATE);
    s.take("aktuell*|was|wie|lautet|welches|welchen|haben|zeig|zeige|zeigen|tag|des monats|fällt|genau*|ganze*|vollständig*|volle*");
    s.done().then(|| day.map_or("what's the date".into(), |day| if day.starts_with("on ") { format!("what day is {}", &day[3..]) } else { format!("what's the date {day}") }))
}

fn list(s: &mut Said) -> Option<String> {
    const LISTS: [(&str, &str); 4] = [
        ("einkaufsliste|einkaufs liste|einkaufszettel|einkaufs zettel|einkaufsliste|einkaufliste|lebensmittelliste|lebensmittel liste|liste für lebensmittel|liste mit lebensmitteln|liste der lebensmittel", "shopping list"),
        ("to do liste|todo liste|todoliste|aufgabenliste|aufgaben liste|erledigungsliste|erledigungs liste|to do", "to do list"),
        ("listen", "lists"),
        ("liste", "list"),
    ];
    let at = LISTS.iter().find_map(|(german, _)| s.find(german))?;
    let which = s.of(&LISTS)?;
    // ("Meine Schauspieler Liste" is another list of his; "von der Liste": what comes off it.)
    let before = [1, 2].map(|back| at.start.checked_sub(back).map_or("", |i| s.w[i]));
    if which == "list" && !IDLE.split('|').chain(["ganze", "komplette", "aktuelle", "aktuellen", "neue", "neuen", "offene"]).any(|p| fits(p, before[0])) {
        return None;
    }
    let off = before.iter().any(|word| matches!(*word, "von" | "vom" | "aus" | "auf" | "in" | "im"));
    // (For today: a list of his has no day.)
    s.take("für heute|von heute|heute|heutige*");
    if which == "lists" {
        let all = s.take("alle|allen|all|sämtliche");
        if s.take(TAKES_OUT) {
            return None;
        }
        return ((s.shows() | s.take("offene*|gespeichert*|verfügbar*|vorhanden*") || all || s.w[0].starts_with("mein") || s.has("sag|sage|nenn*|gib")) && s.done()).then(|| "what lists do I have".into());
    }
    if s.take("füg|füge|fügen|hinzufügen|hinzuzufügen|hinzu|setz|setze|setzen|schreib|schreibe|schreiben|notier*|ergänz*|trag|trage|eintragen|pack|packe") {
        s.take("ein|drauf|dazu|darauf|zusätzlich");
        // ("Füge der Liste Ketchup hinzu", "füge Ketchup zu meiner Liste hinzu": the thing is what is left.)
        // ("Butter und Eier" are two.)
        for word in &mut s.w {
            if *word == "und" {
                *word = "and";
            }
        }
        const NONE: &str = "neue|neuen|neues|was|dinge|sachen|artikel|eintrag|gegenstand|posten|liste";
        return s.name("").filter(|thing| !thing.split(' ').any(|word| NONE.split('|').any(|no| no == word))).map(|thing| format!("add {thing} to my {which}"));
    }
    if s.take(TAKES_OUT) || s.has("nimm|nehme") && s.take("nimm|nehme|runter|raus|herunter") {
        s.take("ganze|ganzen|komplette|komplett|vorhandene");
        if s.done() {
            return (!off && !before[0].starts_with("eine")).then(|| format!("delete my {which}"));
        }
        return s.name("").filter(|_| off).filter(|thing| !["letzte", "erste", "nächste", "alle", "artikel", "eintrag", "vorherige", "gegenstand", "posten", "zeile", "sachen", "dinge"].iter().any(|word| thing.contains(word))).map(|thing| format!("remove {thing} from my {which}"));
    }
    if s.take("neue|neuen") | s.take("erstell*|beginn*|start*|erzeug*|anlegen") | s.does("anfangen", "an") {
        s.take("mach|mache|fang|leg|lege|an|öffne|namens");
        return s.done().then(|| format!("create a new {which}"));
    }
    s.take("als nächstes|nächstes|inhalt|steht|stehen|punkte|dinge|sachen|artikel|einträge|gegenstände|alles|etwas|aktuelle|aktuellen|offen|offene|noch|muss|nochmal|zeug");
    ((s.shows() || s.has("sag|sage|gib|lass|nenn*")) && s.done()).then(|| format!("what's on my {which}"))
}

fn calendar(s: &mut Said) -> Option<String> {
    const PLANS: &str = "termin|termine|terminen|termins|veranstaltung|veranstaltungen|besprechung|besprechungen|treffen|meeting|meetings|ereignis|ereignisse|ereignissen|verabredung|verabredungen|event|events|sitzung|sitzungen";
    const BOOK: &str = "kalender|kalenders|terminkalender|terminplan|zeitplan|tagesplan|plan|kalendar";
    let plan = s.find(PLANS).map(|at| s.w[at.start]);
    // ("Zahnarzttermin".)
    let about = s.w.iter().zip(&s.used).find_map(|(word, used)| word.strip_suffix("termin").filter(|about| !used && about.len() > 2)).map(String::from);
    if plan.is_none() && about.is_none() && !s.has(BOOK) || s.has("nicht|kein|keine|keinen|wenn|bevor|vor|nach|sobald|falls|lied|song") {
        return None;
    }
    if about.is_some() {
        s.take("*termin");
    }
    let several = plan.is_none() && about.is_none() || s.has("termine|veranstaltungen|besprechungen|meetings|ereignisse|verabredungen|events|terminen|ereignissen|sitzungen|meine treffen|alle treffen|kommenden treffen");
    let (time, day) = (s.time(), s.day());
    // ("Diese Woche", "jeden Montag": no day of one appointment.)
    let loose = day.as_ref().is_some_and(|day| ["every", "week", "month", "year"].iter().any(|word| day.contains(word)));
    let all = s.take("alle|allen|aller|alles|sämtliche|all");
    let next = s.take("nächste|nächsten|nächster|nächstes|kommende|kommenden|bevorstehende|anstehende|anstehenden|bevorstehenden|kommendes|anstehendes");
    let makes = s.has("erstell*|anlegen|füg|füge|hinzufügen|hinzu|trag|trage|eintragen|setz|setze|plane|planen|vereinbar*|einfügen|mach|mache") || s.w[0] == "plan";
    let deletes = s.take(TAKES_OUT) || s.has("absagen|abzusagen|sag|sage") && s.w.last() == Some(&"ab") && s.take("ab") || s.take("absagen|abzusagen|abgesagt");
    if deletes {
        if loose || s.has("liste*|erinnerung*|aufgabe*|wecker*|alarm*") {
            return None;
        }
        s.take(PLANS);
        s.take(BOOK);
        s.take("geplant*|eingetragen*");
        let which = match (all || several && !next, next, &about) {
            (true, ..) => "all my appointments".to_string(),
            (_, true, _) => "my next appointment".into(),
            (.., Some(about)) => format!("my {about} appointment"),
            _ => "my appointment".into(),
        };
        if s.done() {
            return Some(format!("delete {which}{}", when(&day, &time)));
        }
        return s.name("").filter(|name| name.split(' ').count() < 4 && !all).map(|name| format!("delete {name} from my calendar{}", when(&day, &time)));
    }
    if makes {
        if day.is_none() && time.is_none() || loose || all || about.is_some() || s.has("liste*|erinnerung*") {
            return None;
        }
        s.take("erstell*|anlegen|füg|füge|hinzufügen|hinzu|trag|trage|eintragen|setz|setze|plan|plane|vereinbar*|einfügen|mach|mache|ein|an|neue|neuen|neues|namens");
        s.take(BOOK);
        let what = plan.map(|plan| (plan, s.find(PLANS)));
        // ("Treffen mit Paul": what it is called stands behind the word, or is the word.)
        let title = match what {
            Some((plan, Some(at))) => {
                s.used[at.clone()].fill(true);
                match s.open() {
                    None => return s.done().then(|| format!("create an event called {plan}{}", when(&day, &time))),
                    Some(open) => {
                        let with = open.start > at.end && s.w[open.start - 1] == "mit";
                        let name = s.name("")?;
                        if with { format!("{plan} mit {name}") } else { name }
                    }
                }
            }
            _ => s.name("")?,
        };
        let title = ["beim ", "zum ", "zur ", "für ", "meinem ", "meiner ", "einem ", "einer "].iter().find_map(|word| title.strip_prefix(word)).unwrap_or(&title);
        return Some(format!("create an event called {title}{}", when(&day, &time)));
    }
    // (Told, not asked: "ich habe heute eine Besprechung". A time of its own belongs to an order.)
    if s.has("ich habe|ich hab|wir haben") && !s.has("was|welche|welcher|welchen|wann|ob") || time.is_some() || day.as_ref().is_some_and(|day| day.starts_with("every")) {
        return None;
    }
    let asks = s.take("wann|um wie viel uhr|um wieviel uhr|zu welcher zeit|wie viel uhr|an welchem tag");
    let shows = s.shows() | s.has("ist|sind|nenn*|sag|sage|gib|erzähl*");
    if !asks && !shows && !next && !(several && (day.is_some() || s.w[0].starts_with("mein"))) {
        return None;
    }
    // ("Wann ist mein Treffen?" is the next one; "wann ist die Veranstaltung?" is one he has just spoken of.)
    let one = !several && !next && !all && about.is_none() && day.is_none();
    if one && !s.has("eine|einen|ein|irgendein|irgendeinen|irgendwelche") {
        s.take(PLANS);
        return (asks && s.has("mein|meine") && s.done()).then(|| "when is my next appointment".into());
    }
    s.take(PLANS);
    s.take(BOOK);
    s.take("geplant*|steht|stehen|eingetragen*|vereinbart*|ansteht|anstehen|aussehen|sieht|aus|an|als|kommt|kommen|vorgesehen*|vorhanden*|los|beginnt|findet|finden|statt|stattfinden|liste*|offene|offen|etwas|punkte");
    let when = when(&day, &None);
    s.done().then(|| match (&about, next, several || all) {
        (Some(about), ..) => format!("when is my {about} appointment{when}"),
        (_, true, false) if day.is_none() => (if asks { "when is my next appointment" } else { "what's my next appointment" }).into(),
        _ => format!("what's on my calendar{when}"),
    })
}

fn reminder(s: &mut Said) -> Option<String> {
    if !s.take("erinnerung|erinnerungen|mahnungen") || s.has("nicht|kein|keine|wenn|an|zu|für mich") {
        return None;
    }
    let (day, all) = (s.day(), s.take("alle|allen|aller|sämtliche"));
    s.take("aktiv*|gestellt*|eingestellt*|gesetzt*|gespeichert*|anstehende*|offene*|irgendwelche|liste");
    if s.take(TAKES_OUT) {
        // (One of them has a name, which is not said here.)
        let day = day.map_or(String::new(), |day| format!(" for {}", day.trim_start_matches("on ")));
        return (s.done() && (all || !day.is_empty()) && !day.contains("week") && !day.contains("every")).then(|| format!("delete {}my reminders{day}", if day.is_empty() { "all " } else { "" }));
    }
    let shows = s.shows() || s.has("sag|sage|nenn*|gib") || s.w[0].starts_with("mein") || all;
    (shows && s.done()).then(|| day.map_or("what are my reminders".into(), |day| format!("what reminders do I have {day}")))
}

fn music(s: &mut Said) -> Option<String> {
    const SONG: &str = "lied|lieds|liedes|song|songs|titel|titels|track|tracks|stück|stücks|musikstück|musiktitel|song titel|welche musik|was ist das für musik|was für musik|was für eine musik";
    const STYLES: &str = "blues|jazz|pop|rock|metal|klassik|klassische|hip hop|techno|country|reggae|schlager|rap|soul|funk|punk|house|electro|elektro|disco|swing|folk|indie|latin|ambient|lofi|gospel";
    if s.take("was wird gespielt|was spielt|was läuft|was hören wir|was höre ich") {
        s.take("da|denn");
        return s.done().then(|| "what song is this".into());
    }
    // ("Ich würde gern ein bisschen Blues hören.")
    if let Some(style) = s.find(STYLES).map(|at| s.w[at].join(" ")).filter(|_| s.has("hören|spiel|spiele|spielen|abspielen|wiedergabe|lauschen|läuft")) {
        s.take(STYLES);
        s.take("hören|spiel|spiele|spielen|abspielen|ab|wiedergabe|lauschen|starte|starten|beginne|musik|genre|bisschen|etwas|wenig|lieder|songs|paar|anhören|läuft");
        let style = if style == "klassische" || style == "klassik" { "classical".into() } else { style };
        return s.done().then(|| format!("play some {style}"));
    }
    if s.take("lieblingslieder|lieblingssongs|lieblingsmusik|lieblings lieder|lieblings musik|lieblings songs|meistgespielten songs|meistgespielten lieder|meist gespielten songs|meist gespielten lieder") && s.take("spiel|spiele|spielen|abspielen|hören|wiedergeben") {
        s.take("ab|musik");
        return s.done().then(|| "play my favourite songs".into());
    }
    if s.take("zufällig*|zufallswiedergabe|shuffle|mische|mischen|misch|durchmischen|zufall|zufallsmodus") {
        s.take(SONG);
        s.take("musik|playlist|wiedergabeliste|wiedergabe|playliste|spiel|spiele|spielen|abspielen|modus|an|ein|lieder|reihenfolge|aktivier*|schalte|mach|mache|stell|stelle|alles|alle");
        return s.done().then(|| "shuffle the music".into());
    }
    if s.take("wiederhol*") {
        let all = s.take("alles|alle|playlist|wiedergabeliste|playliste|album");
        let last = s.take("letzte*|vorherige*|vorige*");
        let song = s.take(SONG);
        s.take("musik|noch einmal|einmal");
        return ((all || song) && s.done()).then(|| (if last { "play the last song again" } else if all { "repeat the playlist" } else { "repeat this song" }).into());
    }
    if !s.has(SONG) && !s.has("sänger|sängerin|künstler|interpret|band") {
        return None;
    }
    let playing = "gespielt|gerade|läuft|spielt|laufende|laufenden|laufendes|aktuelle|aktuellen|aktuelles|spielende|spielenden|hintergrund|radio|im hintergrund|im radio|welche|welches|das|momentane|derzeitige";
    if s.take("gefällt mir nicht|mag ich nicht|nicht mag|hasse|nicht leiden|nicht mehr hören|schlecht|schreckliche*|schrecklich|furchtbar*") {
        s.take(SONG);
        return s.done().then(|| "I don't like this song".into());
    }
    if !s.has("welche|welches|welchen|was|wer|spiel*") && s.take("favoriten|favorit|lieblingsliste|lieblingsliedern|lieblingslieder|lieblingssongs|lieblings liste|lieblings liedern|lieblings songs|lieblingsmusik|gefällt mir|gefällt|mag|liebe|likes|bibliothek|musiksammlung|playlist lieblinge") {
        s.take(SONG);
        s.take(playing);
        s.take("speicher*|speichern|füg|füge|hinzufügen|hinzu|setz|setze|als|markier*|merk*|liste|playlist|wirklich|sehr|echt|total|lieder|leg|lege");
        return s.done().then(|| "add this song to my favourites".into());
    }
    let who = s.take("wer singt|wer hat|sänger|sängers|sängerin|künstler|künstlers|interpret|interpreten|band|von wem|wer|geschrieben|gesungen|komponiert|komponist");
    let album = s.take("album|albums");
    let what = s.has("welche musik|was für musik|was für eine musik|was ist das für musik") | s.take("wie heißt|wie heisst|wie|heißt|heisst|was|welches|welcher|name|namen|names|titel|kennst|finde|heraus|herausfinden|info|infos|informationen|erkenn*|identifizier*|zeig|zeige|nenn*|lautet|für");
    if !(who || album || what) {
        return None;
    }
    s.take(SONG);
    s.take(playing);
    s.take("genannt|singt|zu|dazu|dabei|aus|finden|welchem|läuft|spielen|hören|höre|gehört|stammt|kommt");
    s.done().then(|| (if album { "what album is this song from" } else if who { "who sings this song" } else { "what song is this" }).into())
}

fn light(s: &mut Said) -> Option<String> {
    let lamp = s.take("licht|lichts|lichtes|lichter|lichtern|lampe|lampen|beleuchtung|helligkeit der lampen|helligkeit des lichts|helligkeit der lichter|helligkeit vom licht|helligkeit der beleuchtung");
    // ("Schlafzimmerlicht" is one word.)
    let whole = s.w.iter().enumerate().filter(|(i, _)| !s.used[*i]).find_map(|(i, word)| {
        let room = ["lichter", "licht", "lampen", "lampe", "beleuchtung"].iter().find_map(|end| word.strip_suffix(end))?;
        Some((i, ROOMS.iter().find(|(german, _)| german.split('|').any(|german| fits(german, room)))?.1))
    });
    if let Some((i, _)) = whole {
        s.used[i] = true;
    }
    if !lamp && whole.is_none() || s.has("nicht|kein|keine|wenn|sobald|falls|bis|jeden|täglich") {
        return None;
    }
    let room = s.of(&ROOMS).or(whole.map(|(_, room)| room));
    s.take("alle|allen|aller|alles|sämtliche|ganzen|ganze|ganz");
    let place = match room {
        Some("room") | None => String::new(),
        Some(room) => format!(" in the {room}"),
    };
    let percent = s.w.iter().position(|w| matches!(*w, "prozent" | "%")).and_then(|i| Some((i, s.number(i.checked_sub(1)?)?)));
    if let Some((i, n)) = percent {
        s.used[i - 1..=i].fill(true);
        s.take("stell|stelle|stellen|dimm*|setz|setze|mach|mache|dreh|drehe|schalte|erhöh*|verringer*|reduzier*|ein|heller|dunkler");
        return s.done().then(|| format!("set the lights{place} to {n} percent"));
    }
    if let Some(colour) = s.of(&COLOURS) {
        s.take("mach|mache|machen|änder*|ändere|stell|stelle|stellen|schalt|schalte|wechsel*|farbe|färb*|zu|leuchten|setz|setze|um|leuchte");
        return s.done().then(|| format!("make the lights{place} {colour}"));
    }
    let bit = s.a_bit();
    let deed = if s.take("heller|hellere|hellerem|aufhellen|erhell*|erhöh*|hochdrehen|aufdrehen|verstärk*|heller machen|mehr") || s.does("hellerstellen", "auf|hoch|höher|heller") {
        s.take("mach|mache|machen|dreh|drehe|drehen|stell|stelle|stellen|schalt|schalte|gib|höher|hoch|auf|bisschen|etwas|wenig|stärker");
        "brighten"
    } else if s.take("dunkler|dimm*|abdunkeln|verdunkel*|runterdrehen|herunterdrehen|verringer*|reduzier*|senk*|schwächer|weniger") || s.does("dunklerstellen", "runter|herunter|niedriger|dunkler") {
        s.take("mach|mache|machen|dreh|drehe|drehen|stell|stelle|stellen|schalt|schalte|bisschen|etwas|wenig|runter|herunter|ab");
        "dim"
    } else if s.does("ausschalten|ausmachen|ausstellen|abschalten|abstellen|ausknipsen|auszuschalten|lösch*|deaktivier*", "aus|ab") {
        "turn off"
    } else if s.does("einschalten|anschalten|anmachen|anstellen|anknipsen|einzuschalten|aktivier*", "an|ein") {
        "turn on"
    } else {
        return None;
    };
    s.take("alle");
    s.done().then(|| format!("{deed} the lights{place}{}", if deed.starts_with("turn") { "" } else { bit }))
}

fn volume(s: &mut Said) -> Option<String> {
    const LOUD: &str = "lautstärke|lautstärken|lautstärkeniveau|lautstärkepegel|gesamtlautstärke|systemlautstärke|ton|tons|sound|sounds|klang|lautsprecher|lautsprechern|lautsprechers|audio|pegel";
    let hush = s.take("nicht sprechen|nicht reden|sprich nicht|spreche nicht|rede nicht|keinen lärm|keinen ton|keine geräusche|kein geräusch|keinen mucks|hör auf zu sprechen|hör auf zu reden|höre auf zu sprechen|höre auf zu reden|sei still|sei ruhig|sei leise|still sein|ruhig sein|leise sein|du still bist|du leise bist|du ruhig bist|schweig|schweige|sei stumm|bleib still|bleib ruhig|stille|ruhe|funkstille")
        || s.has("nicht") && s.take("sprich|spreche|rede") && s.take("nicht")
        || s.w.iter().all(|word| matches!(*word, "leise" | "bitte" | "mal" | "jetzt")) && s.take("leise");
    if s.has("nicht|kein|keinen") && !s.has("nicht mehr stumm|dich nicht") || s.has("sag|sage|sagst|wenn|sobald|falls|licht*|helligkeit|alarm|wecker|benachrichtigung*|discord|mikro*") {
        return None;
    }
    let span = if s.has("für") { s.span() } else { None };
    let long = span.as_ref().map_or(String::new(), |span| format!(" for {span}"));
    if hush {
        s.take("mach|mache|mehr|sei|bist|still|leise|ruhig|heute|bewahre|gib");
        return s.done().then(|| if span.is_some() { format!("don't talk{long}") } else { "be quiet".into() });
    }
    // (Himself.)
    if s.take("ich höre dich nicht|ich höre dich kaum|ich kann dich nicht hören|ich kann dich kaum hören|ich verstehe dich kaum") {
        return s.done().then(|| "speak louder".into());
    }
    let own = s.take("sprechen|sprich|spreche|rede|reden|sprichst|redest") || s.has("deine|deiner") && s.has("stimme|lautstärke") && s.take("stimme|lautstärke|deine|deiner");
    let music = s.take("musik|musiklautstärke|musik lautstärke|lautstärke der musik|lautstärke von der musik");
    let loud = s.take(LOUD);
    if s.take("nicht mehr stumm|stummschaltung aufheben|ton wieder an|laut schalten") {
        return s.done().then(|| "unmute the sound".into());
    }
    if s.take("stumm|stummschalten|stumm schalten|lautlos|stummstellen|mute|muten|stummschaltung") {
        if s.has("mich") {
            return None;
        }
        let himself = s.take("dich");
        s.take("schalt|schalte|schalten|stell|stelle|stellen|mach|mache|setz|setze|modus|aktivier*|alle|alles");
        return s.done().then(|| if himself { "mute yourself".into() } else { format!("mute the {}{long}", if music { "music" } else { "sound" }) });
    }
    // (How far: "auf zehn", "um zehn Prozent", "aufs Maximum".)
    let level = s.w.iter().position(|w| *w == "auf" || *w == "um").and_then(|i| Some((s.w[i], i, s.number(i + 1).filter(|n| *n <= 100)?)));
    let by = level.is_some_and(|(how, ..)| how == "um");
    let percent = if s.take("prozent") { " percent" } else { "" };
    let most = s.take("aufs maximum|auf maximum|auf das maximum|maximum|maximal|maximale|ganz auf|voll auf|auf voll|volle");
    let half = s.take("auf die hälfte|hälfte|halbe");
    if let Some((_, i, _)) = level {
        s.used[i..i + 2].fill(true);
    }
    // ("Zu laut" wants it quieter.)
    let (too_loud, too_quiet) = (s.take("zu laut|viel zu laut"), s.take("zu leise|viel zu leise"));
    let bit = s.a_bit();
    // (What only a sound can be, and what anything can be: "erhöhe es" is no word about the volume.)
    let this = loud || music || own;
    let up = s.take("lauter|laut|laute|aufdrehen|lauterstellen|lauter stellen") | (this && s.take("hoch|höher|hochdrehen|raufdrehen|hochstellen|erhöh*|anheben|steiger*|rauf|mehr|nach oben"));
    let down = !up && (s.take("leiser|leise|leiserstellen|leiser stellen") | (this && s.take("runter|niedriger|reduzier*|verringer*|senk*|runterdrehen|herunterdrehen|herunter|weniger|zurück|runterstellen|nach unten")));
    let up = up && !too_loud || too_quiet || !down && !too_loud && loud && s.does("aufdrehen", "auf");
    let down = down || too_loud;
    s.take("dreh|drehe|drehen|mach|mache|machen|stell|stelle|stellen|setz|setze|setzen|schalt|schalte|schalten|spiel|spiele|bisschen|etwas|wenig|zu|ist|viel|änder*|regel*|wert|stufe|werde");
    if !s.done() || !(this || up || down) {
        return None;
    }
    if own {
        return (up || down).then(|| (if up { "speak louder" } else { "speak more quietly" }).into());
    }
    let it = if music { "music" } else { "volume" };
    let to = if most { Some((100, " percent")) } else if half { Some((50, " percent")) } else { level.filter(|_| !by).map(|(.., n)| (n, percent)) };
    match (to, level, up, down) {
        (Some((n, percent)), ..) => Some(format!("set the {it} to {n}{percent}")),
        (_, Some((.., n)), true, _) => Some(format!("turn the {it} up by {n} percent")),
        (_, Some((.., n)), _, true) => Some(format!("turn the {it} down by {n} percent")),
        (.., true, _) => Some(format!("turn the {it} up{bit}")),
        (.., true) => Some(format!("turn the {it} down{bit}")),
        _ => None,
    }
}

fn weather(s: &mut Said) -> Option<String> {
    const SKY: &str = "wetter|wettervorhersage|wettervorherage|wetterlage|wetterbericht|wetteraussichten|wetterprognose|wetter bericht|wettervorhersagen|vorhersage";
    let sky = s.take(SKY);
    let umbrella = s.take("regenschirm|schirm");
    let coat = s.take("jacke|mantel|pullover|pulli|regenjacke|winterjacke|regenmantel|wintermantel|sweater");
    let snow = s.take("schnee|schneien|schneit|verschneit|schneefall");
    let rain = !umbrella && s.take("regnen|regnet|regen|regnerisch|niederschlag|regenschauer|geregnet");
    let sun = s.take("sonnig|sonne|sonnenschein|scheint|scheinen");
    let wind = s.take("windig|wind|stürmisch|sturm");
    let cloudy = s.take("bewölkt|wolkig|bedeckt");
    let sky = sky || s.has("draußen") && s.has("wie ist es|wie es|wie wird es|wie sieht es");
    let warm = s.take("warm|heiß|heiss|wärme");
    let cold = s.take("kalt|kühl|kälte|frieren|friert");
    let degrees = s.take("temperatur|temperaturen|grad|höchsttemperatur|außentemperatur|aussentemperatur|tagestemperatur");
    // (Told, not asked: "es regnet", "es ist kalt draußen".)
    let told = matches!(s.w[..], ["es", "regnet" | "schneit" | "ist" | "wird" | "war" | "scheint", ..]) && !s.has("wie|was|ob");
    // ("Zeig mir den Wind", "zeig mir die Temperaturen" is the globe, "zeig mir meine Jacke" the camera; "regnet es
    // dort?" asks of a place talked about.)
    if !sky && !s.has("temperatur") && s.has("zeig|zeige|zeigen|zeigst") || s.has("da|dort|dorthin") {
        return None;
    }
    // (What was is another question.)
    if told || s.has("war|waren|gestern*|letzte*|gewesen") || !(sky || umbrella || coat || rain || snow || sun || wind || cloudy || degrees || (warm || cold) && s.has("wie|wird|draußen|heute|morgen")) || s.has("nicht|wenn|falls|sobald|licht*|lied|song|musik|heizung|thermostat|ofen|erinner*") {
        return None;
    }
    let now = !s.has("wird|werden|soll|gibt|geben|kommt") && (s.has("ist|jetzt|momentan|aktuell|aktuelle|aktuellen|draußen") || ["regnet", "schneit", "scheint"].iter().any(|word| s.w.contains(word)));
    let day = s.day();
    let at = s.time().filter(|_| !umbrella && !coat).map_or(String::new(), |at| format!(" at {at}"));
    s.take("wie|was|welche|welches|welcher|wird|werden|geben|gibt|draußen|heute|aktuell|aktuelle|aktuellen|zeig|zeige|zeigen|hoch|viel|viele|brauche|brauchen|benötig*|muss|anziehen|tragen|mitnehmen|nehmen|mit|voraussichtlich*|sein|aussehen|sieht|aus|sieht es|außen|sich|entwickel*|haben|habe|finde|check*|überprüf*|prüf*|erwarte*|erwartet|vielleicht|noch|lautet|informier*|über|gefahr|chance|wahrscheinlichkeit|ob|zu|region|vor|nach");
    let place = if s.done() { String::new() } else { format!(" in {}", s.place()?) };
    let day = day.map_or(String::new(), |day| format!(" {day}"));
    let later = !now || !day.is_empty() && day != " today";
    let today = if later { "" } else { &day };
    let said = match () {
        _ if umbrella => format!("do I need an umbrella{day}{place}"),
        _ if coat => format!("do I need a jacket{day}{place}"),
        _ if snow => if later { format!("will it snow{day}{place}") } else { format!("is it snowing{today}{place}") },
        _ if rain => if later { format!("will it rain{day}{place}") } else { format!("is it raining{today}{place}") },
        _ if cloudy => if later { format!("will it be cloudy{day}{place}") } else { format!("is it cloudy{today}{place}") },
        _ if wind => if later { format!("will it be windy{day}{place}") } else { format!("is it windy{today}{place}") },
        _ if sun => if later { format!("will it be sunny{day}{place}") } else { format!("is it sunny{today}{place}") },
        _ if cold => format!("how cold {}{day}{place}", if later { "will it be" } else { "is it" }),
        _ if warm => format!("how warm {}{day}{place}", if later { "will it be" } else { "is it" }),
        _ if degrees && now && day == " today" => format!("how warm is it today{place}"),
        _ if degrees => if day.is_empty() { format!("what's the temperature{}", if place.is_empty() { " outside" } else { &place }) } else { format!("how warm will it be{day}{place}") },
        _ => format!("what's the weather{day}{place}"),
    };
    Some(said + &at)
}

fn news(s: &mut Said) -> Option<String> {
    if !(s.take("nachrichten|neuigkeiten|schlagzeilen|news|neues|eilmeldung*|eilnachricht*|tagesnachrichten|weltnachrichten|weltgeschehen") || s.has("welt") && s.take("was passiert|was ist passiert|was ist los|was geschieht")) || s.has("nicht|keine|meine|meinen|meiner|gesendet|geschickt|schick*|sende*|ungelesene*|erhalten|bekommen|wenn|sobald") {
        return None;
    }
    s.day();
    s.take("aktuell*|neuest*|letzt*|heutige*|zeig|zeige|zeigen|was|gibt|es|welche|wie|lauten|lies|lese|les|vor|vorlesen|hören|spiel|spiele|wichtigste*|öffne|such|suche|finde|über|erfahren|informier*|bring|bringe|lesen|auf|neue|neuen|abspielen|welt|weltweit*|geben");
    if s.done() {
        return Some("zeig mir die nachrichten".into());
    }
    None
}

/// The sentence in English (lower case, without its marks, as the fast path keeps it), or None: it is no German, or
/// not all of it is understood.
///
/// With it whether it goes before what his own German rules make of the sentence: they lose a time or a day of an
/// alarm, an appointment or the weather now and then ("lösch meinen 8-Uhr-Wecker" was every alarm).
///
/// (`original`: the words as they were said, for the capitals of a name.)
pub fn in_english(s: &str, original: &str) -> Option<(String, bool)> {
    type Read = fn(&mut Said) -> Option<String>;
    const READS: [(Read, bool); 10] = [(list, false), (alarm, true), (reminder, false), (light, false), (music, false), (calendar, true), (clock, true), (volume, false), (weather, true), (news, false)];
    // ("… für zwei Stunden ab jetzt": the last word is cut off as a filler, and what is left is no "stell … ab".)
    let from_now = s.ends_with(" ab") && original.to_lowercase().contains("ab jetzt");
    let w: Vec<&str> = s.split([' ', '-']).filter(|word| !word.is_empty()).chain(from_now.then_some("jetzt")).collect();
    if !(1..=18).contains(&w.len()) || !w.iter().any(|word| MARKS.contains(word) || word.contains(['ä', 'ö', 'ü', 'ß'])) {
        return None;
    }
    // (An "aus" or "an" at the very end is half a verb.)
    let idle = |(i, word): (usize, &&str)| !(i + 1 == w.len() && matches!(*word, "an" | "aus" | "auf" | "zu")) && IDLE.split('|').any(|p| fits(p, word));
    let said = Said { used: vec![false; w.len()], idle: w.iter().enumerate().map(idle).collect(), w, articles: "der|die|das|den|dem|meinem|meiner", no_name: NO_NAME };
    let (wording, sure) = READS.iter().find_map(|(read, sure)| Some((read(&mut said.clone())?, *sure)))?;
    Some((as_said(&wording, original), sure))
}

/// A wording with the capitals its names had in the sentence.
pub(crate) fn as_said(wording: &str, original: &str) -> String {
    let names: Vec<&str> = original.split(|c: char| !c.is_alphanumeric()).skip(1).filter(|word| word.starts_with(char::is_uppercase)).collect();
    // ("Answer Max that I'm late" would have sent "im late".)
    let short: Vec<&str> = original.split_whitespace().map(|word| word.trim_matches(|c: char| !c.is_alphanumeric())).filter(|word| word.contains(['\'', '’'])).collect();
    let whole = |word: &str| short.iter().find(|said| said.to_lowercase().replace(['\'', '’'], "") == word);
    let said = |word: &str| names.iter().find(|name| name.to_lowercase() == word).or_else(|| whole(word)).map_or(word.to_string(), |name| name.to_string());
    wording.split(' ').map(said).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(said: &str) -> Option<String> {
        in_english(&crate::intents::normalize_phrase(said), said).map(|(wording, _)| wording)
    }

    /// Everyday orders in German, each word of them understood.
    #[test]
    fn german_orders_have_their_english_wording() {
        for (said, meant) in [
            ("Lösch meinen 8-Uhr-Wecker.", "delete my alarm at 8"),
            ("Lösch alle Wecker für Sonntag.", "delete all my alarms on sunday"),
            ("Stell einen Wecker für 4 Uhr am Nachmittag.", "set an alarm for 16:00"),
            ("Stell den Wecker auf 6:45 Uhr.", "set an alarm for 6:45"),
            ("Stell einen Wecker für zwei Stunden ab jetzt.", "set an alarm in 2 hours"),
            ("Wecke mich übermorgen um halb sieben.", "wake me the day after tomorrow at 6:30"),
            ("Weck mich am Samstag um Viertel vor neun.", "wake me on saturday at 8:45"),
            ("Welche Wecker sind gestellt?", "what alarms do I have"),
            ("Wann klingelt mein Wecker morgen?", "when is my alarm tomorrow"),
            ("Setz Butter und Eier auf die Einkaufsliste.", "add Butter and Eier to my shopping list"),
            ("Streich die Eier von der Einkaufsliste.", "remove Eier from my shopping list"),
            ("Lies mir die Einkaufsliste vor.", "what's on my shopping list"),
            ("Welche Listen habe ich?", "what lists do I have"),
            ("Zeig mir meine Erinnerungen.", "what are my reminders"),
            ("Mach das Licht im Wohnzimmer etwas heller.", "brighten the lights in the living room a bit"),
            ("Knips die Schlafzimmerlampe aus.", "turn off the lights in the bedroom"),
            ("Mach die Lichter blau.", "make the lights blue"),
            ("Wer singt das Lied gerade?", "who sings this song"),
            ("Welches Lied läuft da?", "what song is this"),
            ("Ich würde gern etwas Jazz hören.", "play some Jazz"),
            ("Das Lied gefällt mir.", "add this song to my favourites"),
            ("Habe ich morgen Nachmittag Termine?", "what's on my calendar tomorrow afternoon"),
            ("Sag den Termin mit Max morgen ab.", "delete Max from my calendar tomorrow"),
            ("Trag am 3. März um 15 Uhr ein Treffen mit Max Mustermann ein.", "create an event called Treffen mit Max Mustermann on march 3 at 15:00"),
            ("Wann ist mein nächster Termin?", "when is my next appointment"),
            ("Wie spät ist es in Tokio?", "what time is it in Tokio"),
            ("Welcher Tag ist der 24. Dezember?", "what day is december 24"),
            ("Dreh die Musik ein bisschen leiser.", "turn the music down a bit"),
            ("Stell die Lautstärke auf 30 Prozent.", "set the volume to 30 percent"),
            ("Das ist zu laut.", "turn the volume down"),
            ("Schalte dich stumm.", "mute yourself"),
            ("Brauche ich morgen einen Regenschirm?", "do I need an umbrella tomorrow"),
            ("Wie kalt wird es heute Nacht in Hamburg?", "how cold will it be tonight in Hamburg"),
            ("Regnet es morgen um 15 Uhr in Köln?", "will it rain tomorrow in Köln at 15:00"),
            ("Schneit es?", "is it snowing"),
        ] {
            assert_eq!(read(said).as_deref(), Some(meant), "{said}");
            // A rule reads each of them.
            assert!(crate::brain::another_way(said).is_some() || crate::brain::fast_as_said(said).is_some(), "{said}");
            assert!(!matches!(crate::brain::fast_as_said(meant), None | Some(crate::brain::Fast::Other)), "{meant}");
        }
    }

    /// One word more than he knows, and it is no order of these.
    #[test]
    fn what_is_not_wholly_understood_is_left_alone() {
        for said in [
            "Lösch meine Wecker für diese Woche.",
            "Weck mich nicht vor 8.",
            "Lösch die Gästeliste.",
            "Lösch alle Termine nächste Woche.",
            "Ich habe heute eine Besprechung.",
            "Mach das Licht aus, wenn ich gehe.",
            "Mach meinen Kalender für Samstag frei.",
            "Es regnet.",
            "Wie war das Wetter gestern?",
            "Welche Lieder gefallen mir?",
            "Erhöhe es.",
            "Erinnere mich an den Termin.",
            "Spiel Musik bis 9.",
            "Weg von der Liste.",
            "What's the weather tomorrow?",
            "Set an alarm for 6.",
        ] {
            assert_eq!(read(said), None, "{said}");
        }
    }

    /// An alarm loses neither its time nor its day, and no other one goes with it.
    #[test]
    fn a_german_alarm_keeps_its_time_and_its_day() {
        for (said, key, value) in [
            ("Lösch meinen 8-Uhr-Wecker.", "wake_time", "08:00"),
            ("Deaktiviere den Wecker um 10 Uhr.", "wake_time", "10:00"),
            ("Lösch alle Wecker für Sonntag.", "day", "sunday"),
            ("Stell einen Wecker für 4 Uhr am Nachmittag.", "wake_time", "16:00"),
            ("Stell einen Wecker für 9 Uhr am Sonntag.", "day", "sunday"),
        ] {
            let (wording, _) = crate::brain::another_way(said).unwrap_or_else(|| panic!("{said}"));
            let (name, args) = crate::examples::call_of(&wording).unwrap_or_else(|| panic!("{said}: {wording}"));
            assert_eq!((name.as_str(), args[key].as_str()), ("set_smart_morning_alarm", Some(value)), "{said}: {args}");
        }
    }
}
