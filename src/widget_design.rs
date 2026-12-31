//! What a widget of Sir's is made of (he, 2026-12-31: "create me any widget no matter how complex", and "improve widgets'
//! designs"): a `Design`, rows of parts, each a source (`widget_data`) in a form, as a ring, a graph, a list, a clock with
//! hands … A wish becomes one by rules (`of_wish`), his words change it (`changes`, `Op`), and "prettier" is the next of its
//! `variants`. Nothing here looks anything up or draws.

use crate::pattern::{re, Regex};
use crate::widget_data::{self, Kind};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::LazyLock;

/// How a part is drawn. Where its source has nothing for that form it stands as `Best`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Form {
    /// As its source looks best.
    #[default]
    Best,
    Figure,
    Text,
    List,
    Bar,
    Ring,
    Columns,
    Chart,
    Clock,
    Dial,
    Countdown,
}

/// What Sir calls a form.
const FORMS: [(Form, &str); 10] = [
    (Form::Dial, r"analog(?:ue)?(?: clocks?)?|clock face|(?:clock )?with hands|zifferblatt|(?:mit )?zeigern?|analoge uhr"),
    (Form::Columns, r"bar (?:charts?|graphs?)|columns?|histograms?|balkendiagramme?|säulen(?:diagramme?)?"),
    (Form::Chart, r"(?:line )?(?:graphs?|charts?)|curves?|sparklines?|trend(?: line)?|history|kurven?|verlauf|graphen|diagramme?"),
    (Form::Ring, r"rings?|gauges?|circles?|donuts?|speedometers?|meters?|ringe|kreise?|tachos?"),
    (Form::Bar, r"(?:progress )?bars?|(?:fortschritts)?balken"),
    (Form::List, r"lists?|tables?|rows|listen?|tabellen?"),
    (Form::Countdown, r"count ?downs?"),
    (Form::Figure, r"(?:(?:big|large|plain|just|only) )?(?:numbers?|figures?|digits)|(?:große )?zahl(?:en)?"),
    (Form::Text, r"(?:plain )?(?:texts?|sentences?|words)|sätze|satz"),
    (Form::Clock, r"digital(?: clocks?| numbers)?|digitale uhr"),
];

/// The forms by name, for a list to choose from.
pub const DRAWN: [(Form, &str); 11] = [
    (Form::Best, "As it looks best"),
    (Form::Figure, "Number"),
    (Form::Text, "Words"),
    (Form::List, "List"),
    (Form::Bar, "Bar"),
    (Form::Ring, "Ring"),
    (Form::Chart, "Graph"),
    (Form::Columns, "Columns"),
    (Form::Clock, "In figures"),
    (Form::Dial, "With hands"),
    (Form::Countdown, "Countdown"),
];

fn forms() -> String {
    FORMS.map(|(_, said)| said).join("|")
}

pub fn form_called(said: &str) -> Option<Form> {
    static CALLED: LazyLock<Vec<Regex>> = LazyLock::new(|| FORMS.iter().map(|(_, said)| re(&format!("^(?:{said})$"))).collect());
    CALLED.iter().zip(&FORMS).find(|(name, _)| name.is_match(said.trim())).map(|(_, (form, _))| *form)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Part {
    /// Its source: "cpu", "price:bitcoin", "ask:when is my next exam".
    pub of: String,
    pub form: Form,
    /// What stands above it, where Sir named it himself.
    pub label: String,
    /// 1: as large as the others.
    pub large: f32,
    /// In the colour of a warning from here on (`under`: down from there).
    pub warn: Option<f32>,
    pub under: bool,
}

impl Default for Part {
    fn default() -> Self {
        Part { of: String::new(), form: Form::Best, label: String::new(), large: 1.0, warn: None, under: false }
    }
}

pub fn part(of: &str, form: Form) -> Part {
    Part { of: of.into(), form, ..Part::default() }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Design {
    /// Its heading. None: what it shows, or its name.
    pub title: Option<String>,
    /// One below the other; those of one row stand beside each other.
    pub rows: Vec<Vec<Part>>,
    /// 1: as wide as every widget.
    pub wide: f32,
    /// A theme of its own ("hot_rod", "custom:#FF0000"); empty: his.
    pub look: String,
    /// Only what it shows, without its frame.
    pub bare: bool,
    /// Looked at again after so many seconds, where Sir said how often.
    pub every: Option<u64>,
    /// "Prettier": which of its `variants` this is, and what it was before the first of them.
    pub turn: usize,
    pub first: Option<Box<Design>>,
}

impl Default for Design {
    fn default() -> Self {
        Design { title: None, rows: Vec::new(), wide: 1.0, look: String::new(), bare: false, every: None, turn: 0, first: None }
    }
}

pub const NARROWEST: f32 = 0.7;
pub const WIDEST: f32 = 3.2;
/// As many parts as one widget holds.
pub const MOST: usize = 16;

impl Design {
    pub fn of(parts: Vec<Part>) -> Design {
        Design { rows: parts.into_iter().map(|part| vec![part]).collect(), ..Design::default() }
    }

    pub fn parts(&self) -> impl Iterator<Item = &Part> {
        self.rows.iter().flatten()
    }

    /// One part moved by hand: "up" or "down" into a row of its own, "beside" the one above it. And where it is then.
    /// None: it cannot go there.
    pub fn shifted(&self, (r, c): (usize, usize), to: &str) -> Option<(Design, (usize, usize))> {
        let mut new = Design { first: None, turn: 0, ..self.clone() };
        let alone = new.rows.get(r)?.len() == 1;
        (c < new.rows[r].len()).then_some(())?;
        let part = new.rows[r].remove(c);
        let at = match to {
            "up" if !alone => r,
            "up" => r.checked_sub(1)?,
            "down" if !alone => r + 1,
            "down" => Some(r + 2).filter(|at| *at <= new.rows.len())?,
            _ => {
                let above = r.checked_sub(1).filter(|above| alone && new.rows[*above].len() < 4)?;
                new.rows[above].push(part);
                let there = (above, new.rows[above].len() - 1);
                new.rows.remove(r);
                return Some((new, there));
            }
        };
        new.rows.insert(at, vec![part]);
        let there = (at - usize::from(alone && at > r), 0);
        new.rows.retain(|row| !row.is_empty());
        Some((new, there))
    }

    /// What may come from anywhere (kept, or written by a model) as it can be drawn.
    pub fn tidy(mut self) -> Design {
        let finite = |v: f32, or: f32| if v.is_finite() { v } else { or };
        self.wide = finite(self.wide, 1.0).clamp(NARROWEST, WIDEST);
        self.rows.iter_mut().flatten().for_each(|part| part.large = finite(part.large, 1.0).clamp(0.6, 2.5));
        self.rows.iter_mut().for_each(|row| row.retain(|part| !part.of.is_empty()));
        self.rows.retain(|row| !row.is_empty());
        let mut left = MOST;
        for row in &mut self.rows {
            row.truncate(left.min(4));
            left -= row.len();
        }
        self.rows.retain(|row| !row.is_empty());
        self
    }

    /// The part he means by `said`: by its label, its source's names, its form.
    fn find(&self, said: &str) -> Option<(usize, usize)> {
        let said = bare(said);
        let every: Vec<(usize, usize, &Part)> = self.rows.iter().enumerate().flat_map(|(r, row)| row.iter().enumerate().map(move |(c, part)| (r, c, part))).collect();
        let wanted = item(&said);
        let last = |of: &str| of.split_once(':').map_or(of, |(_, what)| what).to_string();
        every
            .iter()
            .find(|(.., part)| wanted.as_ref().is_some_and(|w| w.of == part.of && (w.form == Form::Best || w.form == part.form)))
            .or_else(|| every.iter().find(|(.., part)| wanted.as_ref().is_some_and(|w| w.of == part.of)))
            .or_else(|| every.iter().find(|(.., part)| !part.label.is_empty() && part.label.to_lowercase() == said))
            .or_else(|| every.iter().find(|(.., part)| form_called(&said).is_some_and(|form| form == part.form || part.form == Form::Best && widget_data::kind(&part.of).best() == form)))
            .or_else(|| every.iter().find(|(.., part)| said.len() > 2 && (last(&part.of).contains(&said) || widget_data::label(&part.of).to_lowercase().contains(&said))))
            .map(|(r, c, _)| (*r, *c))
    }

    /// Numbers that belong together stand beside each other: rings in threes, small figures in twos; more than fits below
    /// each other makes it wide.
    pub fn laid(self) -> Design {
        let parts: Vec<Part> = self.rows.into_iter().flatten().collect();
        let many = parts.len() > 6;
        let wide = if many { 2.0f32.max(self.wide) } else { self.wide };
        let size = |part: &Part| match (part.form, widget_data::kind(&part.of)) {
            (Form::Ring, Kind::Shares) => 6,
            (Form::Ring | Form::Dial, _) => 2,
            (Form::Figure, _) => 3,
            (Form::Best, Kind::Share | Kind::Number) => 3,
            _ => 6,
        };
        // (In sixths of the usual width.)
        let room = if wide >= 1.8 { 12 } else { 6 };
        let mut rows: Vec<(Vec<Part>, usize)> = Vec::new();
        for part in parts {
            let needs = size(&part);
            match rows.last_mut().filter(|(row, taken)| taken + needs <= room && row.len() < 4 && (many || row.iter().all(|other| size(other) == needs) && needs < 6)) {
                Some((row, taken)) => {
                    row.push(part);
                    *taken += needs;
                }
                None => rows.push((vec![part], needs)),
            }
        }
        Design { rows: rows.into_iter().map(|(row, _)| row).collect(), wide, ..self }
    }
}

// ----------------------------------------------------------------------------------------- a wish becomes a design ----

/// Without the small words around a thing: "my cpu right now" → "cpu".
pub fn bare(said: &str) -> String {
    const BEFORE: [&str; 40] = [
        "a ", "an ", "the ", "your ", "my ", "our ", "some ", "another ", "one ", "also ", "even ", "me ", "of ", "with ", "how ", "current ", "live ", "actual ", "ein ", "eine ", "einen ", "einem ", "das ", "die ", "der ", "den ", "dem ", "mein ", "meine ", "meinen ", "meiner ", "aktuelle ", "aktuellen ", "aktuelles ", "todays ", "small ", "little ", "nice ", "new ", "own ",
    ];
    const AFTER: [&str; 14] = [" right now", " now", " at the moment", " as well", " too", " please", " on it", " in it", " inside", " below", " jetzt", " gerade", " dazu", " drin"];
    let mut part = format!("{} ", said.trim().trim_end_matches(['.', '!', '?', ',']));
    while let Some(rest) = BEFORE.iter().find_map(|small| part.strip_prefix(small)).filter(|rest| !rest.trim().is_empty()) {
        part = rest.trim_start().to_string();
    }
    let mut part = part.trim_end().to_string();
    while let Some(rest) = AFTER.iter().find_map(|small| part.strip_suffix(small)) {
        part = rest.trim_end().to_string();
    }
    part
}

/// What is drawn in its place where the thing itself cannot be drawn so: the weather as a graph is its temperature.
fn stands_in(of: &str, form: Form) -> Option<String> {
    match (of, form) {
        ("weather", Form::Chart | Form::Columns) => Some("temperature".into()),
        ("pc", Form::Chart) => Some("cpu".into()),
        _ => None,
    }
}

/// "Big clock" → ("clock", 1.4).
fn sized(said: &str) -> (&str, f32) {
    [("big ", 1.35), ("large ", 1.35), ("huge ", 1.8), ("giant ", 1.8), ("große ", 1.35), ("großes ", 1.35), ("großer ", 1.35), ("tiny ", 0.75), ("kleine ", 0.85), ("kleines ", 0.85), ("kleiner ", 0.85)]
        .iter()
        .find_map(|(word, large)| Some((said.strip_prefix(word)?, *large)))
        .unwrap_or((said, 1.0))
}

/// One thing he names, by what he has a source for: "my cpu as a ring", "a graph of the temperature", "days until christmas".
/// None: nothing he knows by that name.
pub fn item(said: &str) -> Option<Part> {
    static AS: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^(?P<what>.+?) (?:as|like|in|als|with)(?: an?| the| ein| eine| einen| my| its)?(?: (?:big|small|little|nice|round|große[rsn]?|kleine[rsn]?))? (?P<form>{})$", forms())));
    static OF: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^(?P<form>{})(?: that shows?| which shows?| showing)?(?: of| for| with| from| von| für| mit)?(?: the| my| how busy the| how busy my| der| des| die| das| dem| den| meine[rmns]?| meins?)? (?P<what>.+)$", forms())));
    static END: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^(?P<what>.+?)[ -](?P<form>{})$", forms())));
    // (Whole first: "how much of the year is over".)
    if let Some(of) = widget_data::called(said).filter(|_| said.len() < 160) {
        return Some(part(&of, Form::Best));
    }
    let said = bare(said);
    if said.is_empty() || said.len() > 160 {
        return None;
    }
    let (plain, large) = sized(&said);
    let found = |of: String| Part { large, ..part(&of, Form::Best) };
    // (What bears a form's word in its own name is that: "year progress", "to do list", "days until christmas".)
    if let Some(of) = widget_data::called(plain).or_else(|| widget_data::called(&said)) {
        return Some(found(of));
    }
    let formed = [&*AS, &*OF, &*END].iter().find_map(|shape| {
        let c = shape.captures(plain)?;
        let (what, form) = (bare(&c["what"]), form_called(&c["form"])?);
        let of = widget_data::called(&what)?;
        Some(Part { form, ..found(stands_in(&of, form).unwrap_or(of)) })
    });
    // ("An analogue clock", "a clock with hands".)
    formed.or_else(|| (form_called(plain) == Some(Form::Dial)).then(|| Part { form: Form::Dial, ..found("clock".into()) }))
}

/// "The weather, my next lesson and a graph of my cpu" → its things. A thing whose own name holds the word stays whole.
pub fn things(said: &str) -> Vec<String> {
    static BETWEEN: LazyLock<Regex> = LazyLock::new(|| re(r"\s*,\s*(?:and\s+|und\s+|plus\s+|then\s+|also\s+)?|\s+(?:and(?: also)?|und(?: auch)?|plus|as well as|sowie|along with|together with|zusammen mit)\s+"));
    static BELOW: LazyLock<Regex> = LazyLock::new(|| re(r"\s+(?:with|above|below|next to|beside|mit|über|unter|neben)\s+"));
    // "A world clock with Tokyo, New York and London", "a timer for ten minutes": several things by one word.
    static CLOCKS: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:an? |my |the |eine? )?(?:world |welt)(?:clocks?|times?|uhr|zeit)(?: widget)? (?:with|for|of|showing|in|mit|für) (?P<x>.+)$"));
    static TIMER: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:an? |my |the |einen? )?(?P<all>(?P<n>[a-z0-9äöüß ]+?)[ -](?:minutes?|minuten)[ -]timer|timer (?:for|of|with|von|für|mit) (?P<x>.+? (?:minutes?|hours?|seconds?|minuten?|stunden?|sekunden?)))$"));
    if let Some(c) = CLOCKS.captures(said) {
        return BETWEEN.split(&c["x"]).map(|place| format!("time in {}", place.trim())).collect();
    }
    if let Some(c) = TIMER.captures(said) {
        let long = c.name("x").map_or_else(|| format!("{} minutes", &c["n"]), |x| x.as_str().to_string());
        return vec!["timers".into(), format!("button to set a timer for {long}")];
    }
    if item(said).is_some() {
        return vec![said.trim().to_string()];
    }
    // ("The time in Tokyo and London": in both.)
    static PLACED: LazyLock<Regex> = LazyLock::new(|| re(r"^(?P<lead>(?:the |current |local |my )*(?:time|clock|weather|forecast|temperature|uhrzeit|uhr|zeit|wetter) (?:in|for|für) )[a-zäöüß .-]+$"));
    static OTHER: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:in )?(?P<place>[a-zäöüß.-]+(?: [a-zäöüß.-]+){0,2})$"));
    const NO_PLACE: [&str; 14] = ["a", "an", "my", "some", "one", "ein", "eine", "einen", "einem", "der", "die", "das", "mein", "meine"];
    let pieces: Vec<&str> = BETWEEN.split(said).map(str::trim).filter(|p| !p.is_empty()).collect();
    let mut all: Vec<String> = Vec::new();
    let mut at = 0;
    while at < pieces.len() {
        // (The longest run that is one thing: "clock and date".)
        let whole = (at + 2..=pieces.len().min(at + 3)).rev().find_map(|end| [" and ", " und "].iter().map(|word| pieces[at..end].join(word)).find(|joined| item(joined).is_some()).map(|joined| (joined, end)));
        match whole {
            Some((joined, end)) => {
                all.push(joined);
                at = end;
            }
            None => {
                let piece = pieces[at];
                let split: Vec<&str> = BELOW.split(piece).map(str::trim).collect();
                let place = OTHER.captures(piece).map(|c| c["place"].to_string()).filter(|place| !NO_PLACE.contains(&place.split(' ').next().unwrap_or("")));
                let there = all.last().and_then(|last| PLACED.captures(last)).zip(place).map(|(c, place)| format!("{}{place}", &c["lead"]));
                if item(piece).is_none() && split.len() > 1 && split.iter().all(|p| item(p).is_some()) {
                    all.extend(split.iter().map(|p| p.to_string()));
                } else if let Some(there) = there.filter(|there| item(piece).is_none() && item(there).is_some()) {
                    all.push(there);
                } else {
                    all.push(piece.to_string());
                }
                at += 1;
            }
        }
    }
    // ("The cpu, the gpu and the ram as rings": the form is meant for all of them.)
    static ALL: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^(?P<what>.+?) (?:as|in|als) (?:an? |ein(?:e|en)? )?(?P<form>{})$", forms())));
    if let Some((what, form)) = all.last().and_then(|last| ALL.captures(last)).map(|c| (c["what"].to_string(), c["form"].to_string())).filter(|(_, form)| all.len() > 1 && (form.ends_with('s') || form.ends_with('e') || form.ends_with('n'))) {
        let count = all.len();
        for (n, thing) in all.iter_mut().enumerate() {
            if n + 1 == count {
                *thing = format!("{what} as {form}");
            } else if item(thing).is_some_and(|p| p.form == Form::Best) {
                *thing = format!("{thing} as {form}");
            }
        }
    }
    all
}

/// What a widget "for the morning", "for school" or "a gaming widget" shows where Sir says no more than that.
const THEMES: [(&str, &[&str]); 31] = [
    (r"(?:internet |web )?radio(?: stations?| player| buttons?)?", &["music", "buttons to play some rock and play some pop and play some jazz and pause the music"]),
    (r"score ?boards?(?: for (?:two|2) (?:teams|players))?|punktestand|anzeigetafel", &["counter for team a", "counter for team b"]),
    (r"(?:white noise|sleep sounds?|ambient sounds?|nature sounds?|relaxing sounds?|sound)(?: machine| maker| player| buttons)|sleep sounds?|ambient sounds?", &["buttons to play rain sounds and play ocean waves and play white noise and stop the white noise"]),
    (r"(?:switch(?:es)?|buttons?|keys?|controls?) for (?:the |my )?lights?|lights?(?: switch(?:es)?| controls?| buttons?)?|smart home|licht(?:schalter)?", &["buttons to turn on the lights and turn off the lights"]),
    (r"music|musik", &["music", "music controls", "lyrics", "last songs"]),
    (r"(?:good )?mornings?(?: briefing| routine)?|breakfast|wake up|waking up|(?:guten )?morgen|frühstück", &["clock", "weather", "first lesson", "agenda"]),
    (r"(?:good )?(?:evening|night|bedtime|bed)|(?:guten )?abend|(?:gute )?nacht", &["clock", "moon", "next alarm", "forecast"]),
    (r"school(?: day)?|schule|schul", &["next lesson", "timetable", "homework", "exams"]),
    (r"gaming|gamer|games?|playing|zocken|spiele", &["cpu as a ring", "gpu as a ring", "ram as a ring", "played today", "discord call"]),
    (r"work|office|productivity|working|arbeit|büro", &["clock", "agenda", "to do list", "unread mail"]),
    (r"travel(?:l?ing)?|trips?|reise", &["next holidays", "forecast"]),
    (r"space|astronomy|universe|cosmos|weltraum|weltall", &["solar system", "moon", "next rocket launch"]),
    (r"crypto(?:s|currency|currencies| prices?| coins?)?|krypto(?:währungen)?", &["bitcoin price as a graph", "ethereum price as a graph", "solana price"]),
    (r"stocks?(?: market)?|markets?|finances?|trading|börse|aktien", &["dax price as a graph", "nasdaq price as a graph", "gold price"]),
    (r"fitness|workouts?|health|sports?|training|gym", &["habits", "stopwatch", "timers"]),
    (r"(?:hardware|system|performance|resource|pc|computer)(?: monitor(?:ing)?| dashboard| stats)|hardware|monitoring|task manager|pc|computer", &["cpu as a graph", "gpu as a graph", "ram as a bar", "cpu temperature", "gpu temperature", "network speed"]),
    (r"weather (?:station|dashboard|cent(?:er|re)|overview|details)|wetterstation|weather|wetter", &["weather", "temperature as a graph", "chance of rain", "wind", "humidity", "forecast"]),
    (r"(?:personal |main |my |big )?dashboard|everything|overview|home|mission control|control cent(?:er|re)|command cent(?:er|re)|jarvis|jai|iron man|tony stark|stark|all in one|übersicht", &["clock", "weather", "agenda", "pc stats as rings", "music", "news"]),
    (r"pomodoro(?: timer| clock)?|focus|study(?:ing)?|learning|concentration|lernen|konzentration", &["timers", "buttons to set a timer for 25 minutes and set a timer for 5 minutes", "to do list"]),
    (r"stream(?:ing|er)?", &["clock", "cpu as a ring", "gpu as a ring", "upload speed", "discord call"]),
    (r"football|soccer|fußball", &["bundesliga table"]),
    (r"christmas|xmas|weihnachten|weihnachts", &["days until christmas", "falling snow"]),
    (r"new years?(?: eve)?|silvester|neujahr", &["days until new year", "fireworks"]),
    (r"calm(?:ing)?|relax(?:ing|ation)?|co[sz]y|chill|sleep|entspannung|gemütlich", &["fireplace", "clock"]),
    (r"nature|outdoors?|outside|hiking|garden|natur|draußen|garten", &["weather", "sunrise and sunset", "uv index", "air quality", "pollen"]),
    (r"cool|awesome|fun|surprise(?: me)?|random|futuristic|crazy|sci fi|science fiction|hologram", &["solar system", "clock", "pc stats as rings"]),
    (r"minecraft", &["played today", "playtime this week"]),
    (r"kitchen|cooking|baking|küche|kochen", &["timers", "shopping list", "clock"]),
    (r"world (?:clocks?|times?)|time ?zones?|weltzeit|weltuhr", &["time in new york", "time in london", "time in tokyo"]),
    (r"my day|useful|(?:the )?(?:most )?important(?: things?| stuff)?(?: of (?:the|my) day| today)?|daily|day planner|planner|tagesplaner", &["clock", "agenda", "reminders", "to do list"]),
    (r"family|living room|familie|wohnzimmer", &["clock", "weather", "agenda", "birthdays"]),
];

/// The parts of a widget for that.
pub fn theme(said: &str) -> Option<Vec<Part>> {
    static NAMED: LazyLock<Vec<Regex>> = LazyLock::new(|| THEMES.iter().map(|(said, _)| re(&format!("^(?:{said})$"))).collect());
    // ("A dashboard for school", "everything about the weather", "something cool".)
    static ABOUT: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:dashboard|overview|everything|all|stuff|things|info|information|übersicht|alles)(?: there is| i need(?: to know)?| you know)? (?:for|about|on|of|over|für|über|zu[mr]?)|something|anything|everything|etwas) (?:the |my |our |das |die |der |den |mein(?:en)? )?(?P<x>.+)$|^(?P<y>.+?) (?:dashboard|overview|stuff|things|übersicht)$"));
    let said = bare(said);
    let of = |said: &str| NAMED.iter().zip(&THEMES).find(|(name, _)| name.is_match(said)).map(|(_, (_, parts))| parts.iter().filter_map(|thing| item(thing)).collect());
    of(&said).or_else(|| ABOUT.captures(&said).and_then(|c| of(c.name("x").or(c.name("y"))?.as_str())))
}

/// "A blue weather widget", "a clock widget in red" → the wish without the colour, and the colour.
pub fn tinted(s: &str) -> Option<(String, String)> {
    static LAST: LazyLock<Regex> = LazyLock::new(|| re(r"^(?P<all>.*widgets?\b.*?),? (?:in|and make it|and colou?r it|und mach (?:es|ihn))(?: an?| the| einem?)? (?P<look>[a-zäöüß]+(?: (?:(?:and|und) )?[a-zäöüß]+){0,2}?)(?: colou?rs?| theme| farben?)?(?P<on> (?:on|to|auf) (?:the |my |den |dem |meinem |meinen )?(?:tv|screen|desktop|pc|fernseher|bildschirm|monitor))?$"));
    if !s.contains("widget") {
        return None;
    }
    let found = |c: regex::Captures<'_>, rest: String| look_called(&c["look"]).map(|_| (rest, c["look"].to_string()));
    if let Some(last) = LAST.captures(s).and_then(|c| { let rest = format!("{}{}", &c["all"], c.name("on").map_or("", |on| on.as_str())); found(c, rest) }) {
        return Some(last);
    }
    // (Right behind "a" or "my", one to three words of it: "a dark blue weather widget". "A gold and silver widget" is about both.)
    const BEFORE: [&str; 13] = ["a", "an", "my", "the", "another", "ein", "eine", "einen", "einem", "das", "mein", "dem", "meinem"];
    const NOT: [&str; 8] = ["and", "und", "or", "oder", "price", "prices", "preis", "kurs"];
    let words: Vec<&str> = s.split(' ').collect();
    (1..words.len()).filter(|n| BEFORE.contains(&words[n - 1])).find_map(|n| {
        (n + 1..=(n + 3).min(words.len() - 1)).rev().find_map(|end| {
            let look = words[n..end].join(" ");
            let fits = !look.contains("widget") && !NOT.contains(&words[end]) && words[end..].iter().any(|w| w.contains("widget")) && look_called(&look).is_some();
            fits.then(|| ([&words[..n], &words[end..]].concat().join(" "), look))
        })
    })
}

/// The parts of a wish, and what of it he knows no source for.
pub fn of_wish(wish: &str) -> (Vec<Part>, Vec<String>) {
    let (mut parts, mut open) = (Vec::new(), Vec::new());
    for thing in things(wish) {
        match item(&thing) {
            Some(part) if parts.len() < MOST => parts.push(part),
            Some(_) => {}
            None => open.push(thing),
        }
    }
    (parts, open)
}

/// A name for what has several parts: "weather, next lesson and moon".
pub fn name_of(parts: &[Part]) -> String {
    let mut names: Vec<String> = Vec::new();
    for part in parts {
        let name = if part.label.is_empty() { widget_data::label(&part.of) } else { part.label.clone() }.to_lowercase();
        if !name.is_empty() && !names.contains(&name) {
            names.push(name);
        }
    }
    names.truncate(3);
    crate::briefing::join_and(&names)
}

// ------------------------------------------------------------------------------------------- and is changed by word ----

/// One change of a design.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Op {
    /// Drawn so (`of` empty: all of it that can be; `was`: only what is drawn so now).
    Form { form: Form, #[serde(default)] of: String, #[serde(default, skip_serializing_if = "Option::is_none")] was: Option<Form> },
    Add(String),
    Drop(String),
    /// A colour or theme; empty: his own again.
    Look(String),
    Title(String),
    /// So many times as wide; 0: as it was made.
    Wide(f32),
    /// "top", "bottom", "up", "down", "beside".
    Move { of: String, to: String },
    Large { #[serde(default)] of: String, by: f32 },
    Every(u64),
    /// Prettier: the next of its variants.
    Next,
    Bare(bool),
    Warn { #[serde(default)] of: String, at: f32, #[serde(default)] under: bool },
    /// The design before this one.
    Back,
}

/// A pattern in which a named group may stand several times (the regex crate wants every name once): `got` reads them.
fn numbered(pattern: &str) -> Regex {
    let mut seen: HashMap<&str, usize> = HashMap::new();
    let mut pieces = pattern.split("(?P<");
    let mut written = pieces.next().unwrap_or("").to_string();
    for piece in pieces {
        let (name, rest) = piece.split_once('>').expect("a named group");
        let n = seen.entry(name).and_modify(|n| *n += 1).or_insert(1);
        written += &format!("(?P<{name}{n}>{rest}");
    }
    re(&written)
}

fn got(c: &regex::Captures<'_>, name: &str) -> Option<String> {
    (1..9).find_map(|n| c.name(&format!("{name}{n}"))).map(|m| m.as_str().trim().to_string()).filter(|said| !said.is_empty())
}

/// What Sir says about a widget's design: (which widget, "" where he only says "it" or "the widget"; what is to change).
/// Whether the last one may be meant is for the caller to know.
pub fn changes(s: &str) -> Option<(String, Op)> {
    // `WID` is the widget by its name, `ITS` also the one he had last, `FORM` and `WAS` how it is drawn, `LOOK` a colour.
    fn rule(pattern: &str) -> Regex {
        const WID: &str = r"(?:(?:the|my|that|this|your|das|mein|dem|meinem|den|der) )?(?:(?P<w>[^,]+?)[ -])?widgets?";
        const LOOK: &str = r"(?P<look>[a-zäöüß ]{3,30}|#[0-9a-f]{6})";
        let its = format!("(?:{WID}|it|that|this|them|es|das)");
        let pattern = pattern.replace("FORM", &format!("(?P<form>{})", forms())).replace("WAS", &format!("(?P<was>{})", forms())).replace("LOOK", LOOK).replace("ITS", &its).replace("WID", WID);
        numbered(&format!("^(?:please |bitte |can you |could you |now |and |kannst du |und )?(?:{pattern})(?: please| bitte| for me)?$"))
    }
    static BACK: LazyLock<Regex> = LazyLock::new(|| rule(r"(?:change|put|make|turn|switch|bring|give me|show(?: me)?|use|take) (?:ITS|the (?:old|last|previous|first) (?:design|look|layout)(?: of WID)?) ?(?:back(?: to (?:how it was|the way it was|the (?:old|last|previous) (?:design|look)|normal|before))?|(?:to )?(?:how|the way|like|as) it (?:was|looked)(?: before)?|(?:look )?(?:like|as) before|again)"));
    static NEXT: LazyLock<Regex> = LazyLock::new(|| rule(r"(?:make|mach|mache) ITS(?: (?:look|a bit|a little|much|way|a lot|even|etwas|viel|noch))* (?:prettier|nicer|better|cooler|more (?:beautiful|futuristic|modern|interesting|stylish|elegant|cool|like jarvis|like iron man)|fancier|less boring|beautiful|pretty|cool|modern|schöner|hübscher|besser|cooler|moderner)(?: looking)?|(?:improve|redesign|restyle|rework|polish|overhaul|verbessere?|überarbeite) (?:ITS|(?:the )?(?:design|look|layout) of WID)(?: ?(?:design|look|layout|aussehen))?|(?:give|gib) ITS (?:an?other|a (?:new|different|better|nicer|cooler)|ein(?:e|en)? (?:neue[sn]?|andere[sn]?|bessere[sn]?)) (?:design|look|layout|style|aussehen)|(?:show me )?(?:an?other|a different|a new|a better|the next|next) (?:design|look|layout|style)(?: (?:for|of) WID)?|i (?:dont|do not) like (?:the |its )?(?:design|look|layout)(?: of WID)?"));
    static FORMED: LazyLock<Regex> = LazyLock::new(|| rule(r"(?:make|turn|change|show|draw|display|put|mach|mache|zeig|zeige) (?P<of>.+?)(?: in| into| as| to| als| zu)?(?: an?| ein(?:e|en)?)? FORM(?: (?:in|on|of|im|in dem) WID)?|(?:use|take|give (?:me|it)|i want|nimm|verwende)(?: an?| ein(?:e|en)?)? FORM(?: (?:for|in|on|für|im) (?:(?P<of>.+?) (?:in|of|on) )?WID| for (?P<of>.+?))?"));
    static INSTEAD: LazyLock<Regex> = LazyLock::new(|| rule(r"(?:(?:use|make|show|give me|i want|draw|mach|nimm) )?(?:ITS )?(?:an? |with )?FORM (?:instead of|rather than|statt|anstatt)(?: an?| the| that| those)? WAS(?: (?:in|for|on|im|für) WID)?|(?:replace|swap|change)(?: the)? WAS(?: (?:in|of|on) WID)? (?:with|by|to|into|for)(?: an?)? FORM(?: (?:in|of|on) WID)?"));
    static ADDED: LazyLock<Regex> = LazyLock::new(|| rule(r"(?:add|put|include|insert|füge?|pack|setze?|nimm)(?: also| auch| noch)? (?P<of>.+?)(?: as well| too)? (?:to|into|in|on|onto|inside|zu|zum|in das|ins|auf das) WID(?: hinzu| dazu| ein| rein| too| as well)?|WID (?:should|shall|must|soll)(?: also| auch) (?:show|have|contain|include|zeigen|haben) (?P<of>.+?)(?: too| as well| zeigen| haben)?|(?:also )?show (?P<of>.+?)(?: too| as well| also) (?:in|on) WID|also show (?P<of>.+?) (?:in|on) WID|(?:add|also add|include|also show|füge?)(?: also| auch| noch)? (?P<of>.+?)(?: to it| in it| there)?(?: too| as well| hinzu| dazu)?"));
    static DROPPED: LazyLock<Regex> = LazyLock::new(|| rule(r"(?:remove|take|delete|drop|hide|lose|get rid of|leave out|entferne?|lösche?|nimm) (?P<of>.+?)(?: out| away| off)? (?:from|out of|off|in|of|aus|von|vom|im) WID(?: raus| weg| heraus)?|(?:show )?WID (?:should|shall|must)(?: not|nt) show (?P<of>.+)|(?:remove|drop|leave out|take out|lose|get rid of) (?P<of>.+?)(?: from it| out of it| again)?"));
    static COLOURED: LazyLock<Regex> = LazyLock::new(|| rule(r"(?:make|turn|colour|color|paint|draw|mach|mache|färbe?) ITS(?: in| to)? LOOK|(?:give|gib) ITS (?:an? |the |ein(?:e|en)? )?LOOK (?:colou?r|theme|look|farbe|thema)|(?:change|set)(?: the)? (?:colou?r|theme) of WID to LOOK|(?:change|set) ITS (?:colou?r|theme) to LOOK"));
    static TITLED: LazyLock<Regex> = LazyLock::new(|| rule(r"(?:call|rename|name|title|nenne?) ITS(?: to| as| in)? (?P<title>.+?)(?: um)?|(?:change|set) the (?:title|name|heading) of WID to (?P<title>.+)|the (?:title|name|heading) of WID (?:should|shall) be (?P<title>.+)"));
    static WIDER: LazyLock<Regex> = LazyLock::new(|| rule(r"(?:make|mach|mache) ITS(?: (?P<much>a bit|a little|much|a lot|way|even|twice as|etwas|viel|doppelt so))? (?P<how>wider|narrower|slimmer|thinner|broader|wide|slim|narrow|breiter|schmaler|breit|schmal)|(?:its|it s|it is|WID is) too (?P<too>wide|narrow|broad|slim|breit|schmal)"));
    static MOVED: LazyLock<Regex> = LazyLock::new(|| rule(r"(?:put|move|place|bring|show|setze?|schieb) (?P<of>.+?) (?:(?P<to>(?:to|at|on|in|nach|an) (?:the )?(?:very )?(?:top|bottom|start|end|beginning|oben|unten)|up|down|first|last|nach oben|nach unten)|(?P<by>above|below|under|over|beside|next to|before|after|über|unter|neben) (?P<other>.+?))(?: (?:in|of|on) WID)?"));
    static LARGER: LazyLock<Regex> = LazyLock::new(|| rule(r"(?:make|mach|mache) (?P<of>.+?)(?: (?P<much>a bit|a little|much|a lot|way|even|etwas|viel))? (?P<how>bigger|larger|smaller|größer|kleiner) (?:in|on|of|im) WID|(?:make|give me|use|i want)? ?(?P<how>bigger|larger|smaller|größere|kleinere) (?P<of>text|letters|numbers|figures|writing|font|schrift|zahlen|.+?) (?:in|on|for|im) WID"));
    static PACED: LazyLock<Regex> = LazyLock::new(|| rule(r"(?:update|refresh|look at|check|renew|aktualisiere?) ITS (?:every|jede[ns]?|alle) (?:(?P<n>\d+|other|second|two|three|five|ten|fifteen|thirty|zwei|drei|fünf|zehn) )?(?P<unit>seconds?|minutes?|hours?|sekunden?|minuten?|stunden?)"));
    static FRAMED: LazyLock<Regex> = LazyLock::new(|| rule(r"(?:show|make|draw|give) ITS (?:(?P<none>without (?:an? |the |its )?(?:frame|border|box|background)|frameless|borderless|transparent)|(?P<some>(?:an?|its|the) (?:frame|border|box)(?: again| back)?|with (?:an? |its |the )?(?:frame|border|box)(?: again)?))|(?P<none>(?:remove|take(?: away| off)?|hide) the (?:frame|border|box|background) (?:of|from|around|off|on) ITS)|(?P<some>(?:show|draw|bring back) the (?:frame|border|box) (?:of|around|on) ITS)"));
    static WARNED: LazyLock<Regex> = LazyLock::new(|| rule(r"(?:make|turn|show|colour|color) (?:ITS|(?P<of>.+?)(?: (?:in|on|of) WID)?) (?:in )?(?:red|orange|the alert colou?r)(?: in WID)?(?: when| if| once| as soon as)?(?: it| its| it s| they| (?P<of>(?:the|my) [a-z0-9 ]+?))?(?: is| are| goes| get| gets| climbs| falls| drops| rises)? (?P<side>over|above|higher than|more than|under|below|less than|lower than) (?P<at>-?\d+(?:[.,]\d+)?)(?: ?(?:percent|%|degrees|°|euros?|dollars?|gb|c))?"));
    let s = s.trim().trim_end_matches(['.', '!', '?']);
    let widget = |c: &regex::Captures<'_>| got(c, "w").map_or(String::new(), |w| bare(&w));
    let far = |c: &regex::Captures<'_>, [little, usual, much]: [f32; 3]| match got(c, "much").as_deref() {
        Some("a bit" | "a little" | "etwas") => little,
        Some("much" | "a lot" | "way" | "viel") => much,
        Some("twice as" | "doppelt so") => 2.0,
        _ => usual,
    };
    if let Some(c) = BACK.captures(s) {
        return Some((widget(&c), Op::Back));
    }
    if let Some(c) = WARNED.captures(s) {
        let under = matches!(got(&c, "side")?.as_str(), "under" | "below" | "less than" | "lower than");
        // ("When the value is above 80": whatever it shows.)
        let of = got(&c, "of").map(|of| bare(&of)).filter(|of| !["it", "value", "values", "number", "numbers", "load", "reading", "figure", "figures", "percentage"].contains(&of.as_str())).unwrap_or_default();
        return Some((widget(&c), Op::Warn { of, at: got(&c, "at")?.replace(',', ".").parse().ok()?, under }));
    }
    if let Some(c) = PACED.captures(s) {
        let n = match got(&c, "n").unwrap_or_else(|| "1".into()).as_str() {
            "other" | "second" | "two" | "zwei" => 2,
            "three" | "drei" => 3,
            "five" | "fünf" => 5,
            "ten" | "zehn" => 10,
            "fifteen" => 15,
            "thirty" => 30,
            n => n.parse().ok()?,
        };
        let unit = got(&c, "unit")?;
        return Some((widget(&c), Op::Every(n * if unit.starts_with("se") { 1 } else if unit.starts_with('m') { 60 } else { 3600 })));
    }
    if let Some(c) = INSTEAD.captures(s) {
        return Some((widget(&c), Op::Form { form: form_called(&got(&c, "form")?)?, of: String::new(), was: form_called(&got(&c, "was")?) }));
    }
    if let Some(c) = NEXT.captures(s) {
        return Some((widget(&c), Op::Next));
    }
    if let Some(c) = WIDER.captures(s) {
        let (how, too) = (got(&c, "how"), got(&c, "too"));
        let wider = matches!(how.as_deref().or(too.as_deref())?, "wider" | "broader" | "wide" | "broad" | "breiter" | "breit") != too.is_some();
        let far = far(&c, [1.2, 1.4, 1.8]);
        return Some((widget(&c), Op::Wide(if wider { far } else { 1.0 / far })));
    }
    if let Some(c) = FRAMED.captures(s) {
        return Some((widget(&c), Op::Bare(got(&c, "some").is_none())));
    }
    if let Some(c) = LARGER.captures(s) {
        let far = far(&c, [1.15, 1.35, 1.7]);
        let smaller = got(&c, "how")?.starts_with(['s', 'k']);
        let of = bare(&got(&c, "of")?);
        let whole = ["text", "letters", "numbers", "figures", "writing", "font", "schrift", "zahlen", "everything"].contains(&of.as_str());
        return Some((widget(&c), Op::Large { of: if whole { String::new() } else { of }, by: if smaller { 1.0 / far } else { far } }));
    }
    // ("Call it a day" names nothing.)
    if let Some(c) = TITLED.captures(s).filter(|_| !matches!(s, "call it a day" | "call it a night" | "call it off" | "call it in" | "call it back" | "call it quits" | "name it")) {
        return Some((widget(&c), Op::Title(got(&c, "title")?)));
    }
    if let Some(c) = COLOURED.captures(s) {
        let said = got(&c, "look")?;
        if ["normal", "normal again", "his", "your", "default", "your own", "like the others"].contains(&said.as_str()) {
            return Some((widget(&c), Op::Look(String::new())));
        }
        if let Some(look) = look_called(&said) {
            return Some((widget(&c), Op::Look(look)));
        }
    }
    if let Some(c) = DROPPED.captures(s) {
        return Some((widget(&c), Op::Drop(bare(&got(&c, "of")?))));
    }
    if let Some(c) = MOVED.captures(s) {
        let of = bare(&got(&c, "of")?);
        if let Some(to) = got(&c, "to") {
            let has = |words: &[&str]| words.iter().any(|w| to.contains(w));
            let to = match () {
                _ if to == "nach oben" || to == "up" => "up",
                _ if to == "nach unten" || to == "down" => "down",
                _ if has(&["top", "first", "start", "beginning", "oben"]) => "top",
                _ => "bottom",
            };
            return Some((widget(&c), Op::Move { of, to: to.into() }));
        }
        let by = match got(&c, "by")?.as_str() {
            "above" | "over" | "before" | "über" => "above",
            "beside" | "next to" | "neben" => "beside",
            _ => "below",
        };
        return Some((widget(&c), Op::Move { of, to: format!("{by} {}", bare(&got(&c, "other")?)) }));
    }
    if let Some(c) = FORMED.captures(s) {
        let of = got(&c, "of").map(|of| bare(&of)).unwrap_or_default();
        let form = form_called(&got(&c, "form")?)?;
        // ("Make the weather widget a ring": all of it, and its name stands in what was taken for the part.)
        let (named, of) = match of.strip_suffix(" widget").or_else(|| of.strip_suffix("-widget")) {
            Some(name) => (bare(name), String::new()),
            None if ["", "it", "that", "this", "them", "everything", "all", "es", "das", "widget"].contains(&of.as_str()) => (widget(&c), String::new()),
            None => (widget(&c), of),
        };
        return Some((named, Op::Form { form, of, was: None }));
    }
    let c = ADDED.captures(s)?;
    Some((widget(&c), Op::Add(got(&c, "of")?)))
}

/// The theme or colour he names, as it is kept.
pub fn look_called(said: &str) -> Option<String> {
    let said = said.trim();
    if let Some(hex) = said.strip_prefix('#').filter(|hex| hex.len() == 6 && u32::from_str_radix(hex, 16).is_ok()) {
        return Some(format!("custom:#{}", hex.to_uppercase()));
    }
    crate::holo_theme::preset_for_word(said).map(str::to_string).or_else(|| crate::interface::parse_color(said).map(|colour| crate::theme_store::name_for(said, colour)))
}

/// Why a change does not go, as he says it.
type Not = String;

impl Design {
    /// The design with this change (`Op::Back` and `Op::Add` of what he has no source for are the caller's).
    pub fn with(&self, op: &Op) -> Result<Design, Not> {
        let mut new = Design { first: None, turn: 0, ..self.clone() };
        let gone = |of: &str| format!("There is no {of} in that widget, Sir.");
        match op {
            Op::Form { form, of, was } => {
                let one = if of.is_empty() { None } else { Some(self.find(of).ok_or_else(|| gone(of))?) };
                for (r, row) in new.rows.iter_mut().enumerate() {
                    for (_, part) in row.iter_mut().enumerate().filter(|(c, _)| was.is_none() && one.is_none_or(|one| one == (r, *c))) {
                        part.of = stands_in(&part.of, *form).unwrap_or_else(|| part.of.clone());
                    }
                }
                let mut done = false;
                for (r, row) in new.rows.iter_mut().enumerate() {
                    for (c, part) in row.iter_mut().enumerate() {
                        let kind = widget_data::kind(&part.of);
                        let now = if part.form == Form::Best { kind.best() } else { part.form };
                        if one.is_some_and(|one| one != (r, c)) || was.is_some_and(|was| was != now) || !kind.takes(*form) {
                            continue;
                        }
                        done = true;
                        part.form = *form;
                    }
                }
                if !done {
                    return Err("That cannot be drawn so, Sir.".into());
                }
                return Ok(new.laid_if_small());
            }
            Op::Add(what) => {
                let (parts, _) = of_wish(what);
                if parts.is_empty() {
                    return Err(gone(what));
                }
                return self.joined(parts);
            }
            Op::Drop(what) => {
                let mut left = false;
                for thing in things(what) {
                    let Some((r, c)) = new.find(&thing) else { continue };
                    new.rows[r].remove(c);
                    new.rows.retain(|row| !row.is_empty());
                    left = true;
                }
                if !left {
                    return Err(gone(what));
                }
                if new.rows.is_empty() {
                    return Err("Nothing would be left of it, Sir.".into());
                }
            }
            Op::Look(look) => new.look = look.clone(),
            Op::Title(title) => new.title = Some(title.clone()),
            Op::Wide(by) => {
                let wide = if *by <= 0.0 { 1.0 } else { (self.wide * by).clamp(NARROWEST, WIDEST) };
                if (wide - self.wide).abs() < 0.01 {
                    return Err("That is as far as it goes, Sir.".into());
                }
                new.wide = wide;
            }
            Op::Move { of, to } => {
                let (r, c) = self.find(of).ok_or_else(|| gone(of))?;
                let part = new.rows[r].remove(c);
                let alone = new.rows[r].is_empty();
                match to.split_once(' ') {
                    Some((by, other)) => {
                        let (at, _) = new.find(other).ok_or_else(|| gone(other))?;
                        if by == "beside" {
                            new.rows[at].push(part);
                        } else {
                            new.rows.insert(at + usize::from(by == "below"), vec![part]);
                        }
                    }
                    None => {
                        let at = match to.as_str() {
                            "top" => 0,
                            "bottom" => new.rows.len(),
                            "up" => r.saturating_sub(1),
                            _ => (r + if alone { 2 } else { 1 }).min(new.rows.len()),
                        };
                        new.rows.insert(at, vec![part]);
                    }
                }
                new.rows.retain(|row| !row.is_empty());
            }
            Op::Large { of, by } => {
                let one = if of.is_empty() { None } else { Some(self.find(of).ok_or_else(|| gone(of))?) };
                for (r, row) in new.rows.iter_mut().enumerate() {
                    for (c, part) in row.iter_mut().enumerate() {
                        if one.is_none_or(|one| one == (r, c)) {
                            part.large = (part.large * by).clamp(0.6, 2.5);
                        }
                    }
                }
            }
            Op::Every(secs) => new.every = Some((*secs).clamp(1, 86_400)),
            Op::Bare(bare) => new.bare = *bare,
            Op::Warn { of, at, under } => {
                let one = if of.is_empty() { None } else { Some(self.find(of).ok_or_else(|| gone(of))?) };
                let mut done = false;
                for (r, row) in new.rows.iter_mut().enumerate() {
                    for (c, part) in row.iter_mut().enumerate() {
                        if one.is_none_or(|one| one == (r, c)) && widget_data::kind(&part.of).counts() {
                            (part.warn, part.under, done) = (Some(*at), *under, true);
                        }
                    }
                }
                if !done {
                    return Err("There is no number in it that could go there, Sir.".into());
                }
            }
            Op::Next => {
                let first = self.first.as_deref().cloned().unwrap_or_else(|| Design { first: None, turn: 0, ..self.clone() });
                let all = first.variants();
                if all.len() < 2 {
                    return Err("I have no other design for that one, Sir.".into());
                }
                let turn = (self.turn + 1) % all.len();
                return Ok(Design { first: Some(Box::new(first)), turn, ..all[turn].clone() });
            }
            Op::Back => return Err("Nothing was changed on it, Sir.".into()),
        }
        Ok(new.tidy())
    }

    /// With these parts below what is there.
    pub fn joined(&self, parts: Vec<Part>) -> Result<Design, Not> {
        let fresh: Vec<Part> = parts.into_iter().filter(|new| !self.parts().any(|part| part.of == new.of && (part.form == new.form || new.form == Form::Best))).collect();
        if fresh.is_empty() {
            return Err("That stands in it already, Sir.".into());
        }
        if self.parts().count() + fresh.len() > MOST {
            return Err(format!("{MOST} things are as many as one widget holds, Sir."));
        }
        let mut new = Design { first: None, turn: 0, ..self.clone() };
        new.rows.extend(Design::of(fresh).laid().rows);
        Ok(new)
    }

    /// Set out anew where every part has a row of its own still.
    fn laid_if_small(self) -> Design {
        if self.rows.iter().all(|row| row.len() == 1) { self.laid() } else { self }
    }

    /// Other designs for the same things, this one first.
    pub fn variants(&self) -> Vec<Design> {
        let now = Design { first: None, turn: 0, ..self.clone() };
        let as_form = |form: Form| {
            let mut new = now.clone();
            new.rows.iter_mut().flatten().filter(|part| widget_data::kind(&part.of).takes(form)).for_each(|part| part.form = form);
            new
        };
        let hero = |mut new: Design| {
            if let Some(part) = new.rows.first_mut().and_then(|row| row.first_mut()) {
                part.large = (part.large * 1.4).min(2.5);
            }
            new
        };
        let flat = |new: Design| Design { rows: new.rows.into_iter().flatten().map(|part| vec![part]).collect(), ..new };
        let mut wide = flat(now.clone());
        wide.wide = 2.0;
        let mut pairs: Vec<Vec<Part>> = Vec::new();
        for part in std::mem::take(&mut wide.rows).into_iter().flatten() {
            match pairs.last_mut().filter(|pair| pair.len() < 2) {
                Some(pair) => pair.push(part),
                None => pairs.push(vec![part]),
            }
        }
        wide.rows = pairs;
        let mut all = vec![
            flat(as_form(Form::Ring)).laid(),
            flat(as_form(Form::Chart)).laid(),
            hero(now.clone()),
            flat(as_form(Form::Columns)).laid(),
            flat(as_form(Form::Dial)).laid(),
            flat(as_form(Form::Bar)).laid(),
            Design { bare: true, ..hero(now.clone()) },
        ];
        if now.parts().count() > 1 {
            all.insert(2, wide);
        }
        let mut different = vec![now];
        for new in all {
            let new = new.tidy();
            if !different.contains(&new) {
                different.push(new);
            }
        }
        different
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `JAI_WISHES=<file>`: what becomes of every wish in it, one a line.
    #[test]
    #[ignore = "reads a file of wishes"]
    fn wishes_of_a_file() {
        let Ok(file) = std::env::var("JAI_WISHES") else { return };
        for wish in std::fs::read_to_string(file).unwrap().lines().filter(|line| !line.is_empty()) {
            println!("WISH {wish:46} {}", read(&crate::intents::normalize_phrase(wish)));
        }
    }

    /// "cpu=ring weather ?nonsense": what he makes of a wish, in short.
    fn read(wish: &str) -> String {
        let (parts, open) = of_wish(wish);
        let form = |part: &Part| serde_json::to_value(part.form).unwrap().as_str().unwrap().to_string();
        let said = |part: &Part| if part.form == Form::Best { part.of.clone() } else { format!("{}={}", part.of, form(part)) };
        let mut all: Vec<String> = parts.iter().map(said).collect();
        // (What stands for a whole theme, and what an order of his own answers.)
        all.extend(open.iter().map(|thing| match (theme(thing), crate::tiles::answered(thing)) {
            (Some(parts), _) => format!("[{}]", parts.iter().map(said).collect::<Vec<_>>().join(" + ")),
            (_, Some(question)) => format!("?{thing} (he: {question})"),
            _ => format!("?{thing}"),
        }));
        all.join(" + ")
    }

    #[test]
    fn a_wish_becomes_its_parts() {
        let _shared = crate::kit::test_lock();
        let year = chrono::Datelike::year(&chrono::Local::now().date_naive());
        let mut wrong = Vec::new();
        for (wish, wanted) in [
            // One thing, by whatever name.
            ("the weather", "weather"),
            ("my next lesson", "lesson"),
            ("the time", "clock"),
            ("bitcoin, ethereum and solana", "price:bitcoin + price:ethereum + price:solana"),
            ("the tesla stock", "price:tesla"),
            ("a button that opens discord and one that opens spotify", "keys:open discord|open spotify"),
            ("a mute button", "keys:toggle mute"),
            ("a world clock with tokyo, new york and london", "world:tokyo + world:new york + world:london"),
            ("a timer for 10 minutes", "timers + keys:set a timer for 10 minutes"),
            ("a countdown to 6 pm", "until:6 pm"),
            ("two dice", "dice:2"),
            ("a water tracker", "counter:water"),
            ("a volume slider", "volume"),
            ("my pictures", "picture:my pictures"),
            ("a cat", "picture:cat"),
            ("a spinning earth", "globe"),
            ("a lava lamp", "lava"),
            ("my holiday photos", "picture:my holiday pictures"),
            ("pictures of my dog", "picture:my dog pictures"),
            ("the next bus", "buses"),
            ("a sticky note", "notes"),
            ("a dashboard for school", "[lesson + timetable + homework + exams]"),
            ("everything about the weather", "[weather + temperature=chart + rain + wind + humidity + days]"),
            ("the time and date", "clock"),
            ("clock and date", "clock"),
            ("an analog clock", "clock=dial"),
            ("a clock with hands", "clock=dial"),
            ("a digital clock", "clock"),
            ("the moon phase", "moon"),
            ("sunrise and sunset", "sun"),
            ("the chance of rain", "rain"),
            ("how much of the year is over", "year"),
            ("my to do list", "todo"),
            ("my shopping list", "shopping"),
            ("the lyrics of the current song", "lyrics"),
            ("a music visualizer", "sound"),
            ("the bundesliga table", "bundesliga"),
            ("my screen time", "screentime"),
            ("how long i played today", "played"),
            ("the next rocket launch", "launch"),
            ("a stopwatch", "stopwatch"),
            ("a calculator", "calculator"),
            // One in the form he wants.
            ("my cpu as a ring", "cpu=ring"),
            ("cpu load as a graph", "cpu=chart"),
            ("a graph of my cpu load", "cpu=chart"),
            ("a line chart of the temperature", "temperature=chart"),
            ("a ring for my ram usage", "ram=ring"),
            ("the gpu temperature as a gauge", "gputemp=ring"),
            ("cpu graph", "cpu=chart"),
            ("ram bar", "ram=bar"),
            ("a bar chart of the chance of rain", "rain=columns"),
            ("the bitcoin price as a graph", "price:bitcoin=chart"),
            ("a graph of the bitcoin price", "price:bitcoin=chart"),
            ("the year progress as a ring", "year=ring"),
            ("a progress bar for the year", "year=bar"),
            // Several.
            ("my next lesson, the weather and a countdown to the weekend", "lesson + weather + until:weekend"),
            ("the time, the weather and my first lesson", "clock + weather + lesson"),
            ("the temperature, humidity and wind", "temperature + humidity + wind"),
            ("cpu, gpu and ram as rings", "pc=ring"),
            ("my cpu and my gpu", "cpu + gpu"),
            ("bitcoin price and ethereum price", "price:bitcoin + price:ethereum"),
            ("the weather with a graph of the temperature and the wind", "weather + temperature=chart + wind"),
            ("a clock above the weather", "clock + weather"),
            ("news plus my unread mail", "news + mail"),
            ("the moon phase as well as sunrise and sunset", "moon + sun"),
            // Days, places, prices, lists, keys, words, pictures.
            ("days until christmas", "until:christmas"),
            ("a countdown to new year", "until:new year"),
            ("how many days until my next holidays", "holidays"),
            ("the time in tokyo", "world:tokyo"),
            ("the time in new york", "world:new york"),
            ("tokyo time", "world:tokyo"),
            ("the weather in paris", "weather:paris"),
            ("tesla stock", "price:tesla"),
            ("the stock price of nvidia", "price:nvidia"),
            ("apple aktie", "price:apple"),
            ("a counter for glasses of water", "counter:glasses of water"),
            ("a counter for water up to 8", "counter:water|8"),
            ("a checklist with milk, eggs and bread", "list:milk|eggs|bread"),
            ("a sign that says do not disturb", "text:do not disturb"),
            ("a picture of the eiffel tower", "picture:eiffel tower"),
            ("cat pictures", "picture:cat"),
            ("a button to mute my microphone", "keys:mute my microphone"),
            ("the status of play.example.org", "?the status of play.example.org (he: status of play.example.org)"),
            ("minecraft server play.example.org", "minecraft:play.example.org"),
            // What moves.
            ("a solar system", "solar"),
            ("an animated solar system", "solar"),
            ("an aquarium", "aquarium"),
            ("a fireplace", "fire"),
            ("the matrix rain", "matrix"),
            ("falling snow", "snowfall"),
            // German.
            ("das wetter", "weather"),
            ("die uhrzeit und das wetter", "clock + weather"),
            ("meine nächste stunde", "lesson"),
            ("die uhrzeit in tokio", "world:tokio"),
            ("cpu auslastung als kurve", "cpu=chart"),
            ("tage bis weihnachten", "until:weihnachten"),
            ("ein kaminfeuer", "fire"),
            // What he has no source for stays open, and is looked for.
            ("the population of norway", "?the population of norway"),
            ("my cpu and the population of norway", "cpu + ?the population of norway"),
        ] {
            let got = read(wish);
            if got != wanted {
                wrong.push(format!("{wish}\n    wanted {wanted}\n    got    {got}"));
            }
        }
        let since = read("days since 1 january");
        if since != format!("since:{year}-01-01|1 january") {
            wrong.push(format!("days since 1 january: {since}"));
        }
        assert!(wrong.is_empty(), "{} wishes are read wrongly:\n{}", wrong.len(), wrong.join("\n"));
    }

    #[test]
    fn a_theme_holds_only_what_he_knows() {
        let _shared = crate::kit::test_lock();
        let mut wrong = Vec::new();
        for (said, things) in &THEMES {
            wrong.extend(things.iter().filter(|thing| item(thing).is_none()).map(|thing| format!("{said}: {thing}")));
        }
        assert!(wrong.is_empty(), "no source for:\n{}", wrong.join("\n"));
        for (said, first) in [("morning", "clock"), ("school", "lesson"), ("gaming", "cpu"), ("a dashboard", "clock"), ("crypto", "price:bitcoin"), ("weather station", "weather"), ("space", "solar"), ("christmas", "until:christmas"), ("guten morgen", "clock")] {
            assert_eq!(theme(said).map(|parts| parts[0].of.clone()).as_deref(), Some(first), "{said}");
        }
        assert!(theme("the population of norway").is_none() && theme("something about norway").is_none());
    }

    #[test]
    fn his_words_change_a_design() {
        let mut wrong = Vec::new();
        let form = |form, of: &str, was| Op::Form { form, of: of.into(), was };
        for (said, wanted) in [
            ("make the weather widget prettier", Some(("weather", Op::Next))),
            ("make it prettier", Some(("", Op::Next))),
            ("make it look cooler", Some(("", Op::Next))),
            ("mach das widget schöner", Some(("", Op::Next))),
            ("make the clock widget blue", Some(("clock", Op::Look(look_called("blue").unwrap())))),
            ("make it red", Some(("", Op::Look(look_called("red").unwrap())))),
            ("mach das wetter-widget blau", Some(("wetter", Op::Look(look_called("blau").unwrap())))),
            ("change the colour of the pc widget to green", Some(("pc", Op::Look(look_called("green").unwrap())))),
            ("make the weather widget wider", Some(("weather", Op::Wide(1.4)))),
            ("make it a bit wider", Some(("", Op::Wide(1.2)))),
            ("its too wide", Some(("", Op::Wide(1.0 / 1.4)))),
            ("make it narrower", Some(("", Op::Wide(1.0 / 1.4)))),
            ("show the cpu as a ring in the pc widget", Some(("pc", form(Form::Ring, "cpu", None)))),
            ("make it a graph", Some(("", form(Form::Chart, "", None)))),
            ("use bars instead of that line", None),
            ("use bars instead of rings", Some(("", form(Form::Bar, "", Some(Form::Ring))))),
            ("use a ring instead of the bar in the pc widget", Some(("pc", form(Form::Ring, "", Some(Form::Bar))))),
            ("add the humidity to the weather widget", Some(("weather", Op::Add("the humidity".into())))),
            ("add humidity to it", Some(("", Op::Add("humidity".into())))),
            ("make it look like before", Some(("", Op::Back))),
            ("füge die luftfeuchtigkeit zum wetter-widget hinzu", Some(("wetter", Op::Add("die luftfeuchtigkeit".into())))),
            ("füg die luftfeuchtigkeit zum wetter-widget hinzu", Some(("wetter", Op::Add("die luftfeuchtigkeit".into())))),
            ("remove the wind from the weather widget", Some(("weather", Op::Drop("wind".into())))),
            ("put the graph below the numbers", Some(("", Op::Move { of: "graph".into(), to: "below numbers".into() }))),
            ("move the clock to the top", Some(("", Op::Move { of: "clock".into(), to: "top".into() }))),
            ("make the text bigger in the weather widget", Some(("weather", Op::Large { of: String::new(), by: 1.35 }))),
            ("call it my morning", Some(("", Op::Title("my morning".into())))),
            ("rename the pc widget to machine room", Some(("pc", Op::Title("machine room".into())))),
            ("update the bitcoin widget every minute", Some(("bitcoin", Op::Every(60)))),
            ("refresh it every 30 seconds", Some(("", Op::Every(30)))),
            ("show it without the frame", Some(("", Op::Bare(true)))),
            ("make it red above 80", Some(("", Op::Warn { of: String::new(), at: 80.0, under: false }))),
            ("make the cpu red when it is over 90 %", Some(("", Op::Warn { of: "cpu".into(), at: 90.0, under: false }))),
            ("make it look like before", Some(("", Op::Back))),
            ("change it back", Some(("", Op::Back))),
            // Nothing of a widget's design.

            ("what even is a widget", None),
            ("how do you make widgets in kde", None),
            ("dont make a widget just tell me the weather", None),
            ("can you build widgets or nah", None),
            ("make me a sandwich", None),
            ("whats the weather", None),
            ("make a widget with my cpu", None),
        ] {
            let got = changes(said);
            if got != wanted.clone().map(|(name, op)| (name.to_string(), op)) {
                wrong.push(format!("{said}\n    wanted {wanted:?}\n    got    {got:?}"));
            }
        }
        assert!(wrong.is_empty(), "{} are read wrongly:\n{}", wrong.len(), wrong.join("\n"));
    }

    #[test]
    fn a_design_takes_changes_and_gives_them_back() {
        let design = Design::of(vec![part("weather", Form::Best), part("cpu", Form::Best), part("ram", Form::Best)]).laid();
        assert_eq!(design.rows.iter().map(Vec::len).collect::<Vec<_>>(), [1, 2], "two numbers stand beside each other");
        let ring = design.with(&Op::Form { form: Form::Ring, of: String::new(), was: None }).unwrap();
        assert_eq!(ring.parts().map(|part| part.form).collect::<Vec<_>>(), [Form::Best, Form::Ring, Form::Ring], "the weather cannot be a ring");
        let moved = ring.with(&Op::Move { of: "ram".into(), to: "above weather".into() }).unwrap();
        assert_eq!(moved.rows.iter().flatten().map(|part| part.of.as_str()).collect::<Vec<_>>(), ["ram", "weather", "cpu"]);
        assert_eq!(moved.with(&Op::Move { of: "cpu".into(), to: "top".into() }).unwrap().rows[0][0].of, "cpu");
        assert_eq!(moved.with(&Op::Move { of: "ram".into(), to: "down".into() }).unwrap().rows.iter().flatten().map(|part| part.of.as_str()).collect::<Vec<_>>(), ["weather", "ram", "cpu"]);
        let more = moved.with(&Op::Add("the humidity and the moon".into())).unwrap();
        assert_eq!(more.parts().count(), 5);
        assert!(more.with(&Op::Add("humidity".into())).is_err(), "it stands there already");
        assert_eq!(more.with(&Op::Drop("the moon and the weather".into())).unwrap().parts().count(), 3);
        assert!(more.with(&Op::Drop("the news".into())).is_err());
        assert!(Design::of(vec![part("moon", Form::Best)]).with(&Op::Drop("moon".into())).is_err(), "an empty one is none");
        assert_eq!(more.with(&Op::Warn { of: "cpu".into(), at: 80.0, under: false }).unwrap().parts().filter(|part| part.warn == Some(80.0)).count(), 1);
        assert!(Design::of(vec![part("news", Form::Best)]).with(&Op::Warn { of: String::new(), at: 80.0, under: false }).is_err());
        let wide = |by: f32| design.with(&Op::Wide(by)).map(|new| new.wide);
        assert_eq!((wide(1.4), wide(0.0).is_err(), wide(100.0)), (Ok(1.4), true, Ok(WIDEST)));
        // Many things: beside each other, and wide.
        let many = Design::of(["cpu", "ram", "gpu", "vram", "cputemp", "gputemp", "net", "uptime"].map(|of| part(of, Form::Best)).to_vec()).laid();
        assert!(many.wide >= 2.0 && many.rows.len() == 2, "{:?}", many.rows);
        // "Prettier" goes through every design it has and comes back to the first; each is another one.
        for of in [vec!["cpu"], vec!["weather"], vec!["clock"], vec!["cpu", "ram", "weather"], vec!["news"]] {
            let first = Design::of(of.iter().map(|of| part(of, Form::Best)).collect()).laid();
            let all = first.variants();
            assert!(all.len() > 1, "{of:?} has one design only");
            let mut now = first.clone();
            for turn in 1..=all.len() {
                now = now.with(&Op::Next).unwrap();
                assert_eq!(now.rows, all[turn % all.len()].rows, "{of:?} at {turn}");
            }
            assert_eq!((now.rows, now.wide, now.bare), (first.rows, first.wide, first.bare), "{of:?} does not come back");
        }
        // What is kept is read again, an old one without a design as well; nonsense is made drawable.
        let kept = serde_json::to_string(&more).unwrap();
        assert_eq!(serde_json::from_str::<Design>(&kept).unwrap(), more);
        assert_eq!(serde_json::from_str::<Design>("{}").unwrap(), Design::default());
        let wild = Design { wide: f32::NAN, rows: vec![vec![Part { large: 900.0, ..part("cpu", Form::Ring) }; 40], vec![part("", Form::Best)]], ..Design::default() }.tidy();
        assert_eq!((wild.wide, wild.rows.len(), wild.rows[0].len(), wild.rows[0][0].large), (1.0, 1, 4, 2.5));
    }

    #[test]
    fn a_part_goes_up_down_and_beside_by_hand() {
        let design = |rows: &[&[&str]]| Design { rows: rows.iter().map(|row| row.iter().map(|of| part(of, Form::Best)).collect()).collect(), ..Design::default() };
        let now = design(&[&["clock"], &["cpu", "gpu"], &["weather"]]);
        for (at, to, rows, there) in [
            ((0, 0), "down", design(&[&["cpu", "gpu"], &["clock"], &["weather"]]), (1, 0)),
            ((2, 0), "up", design(&[&["clock"], &["weather"], &["cpu", "gpu"]]), (1, 0)),
            ((2, 0), "beside", design(&[&["clock"], &["cpu", "gpu", "weather"]]), (1, 2)),
            ((1, 1), "up", design(&[&["clock"], &["gpu"], &["cpu"], &["weather"]]), (1, 0)),
            ((1, 0), "down", design(&[&["clock"], &["gpu"], &["cpu"], &["weather"]]), (2, 0)),
        ] {
            assert_eq!(now.shifted(at, to), Some((rows, there)), "{at:?} {to}");
        }
        for (at, to) in [((0, 0), "up"), ((2, 0), "down"), ((0, 0), "beside"), ((1, 0), "beside"), ((1, 5), "up"), ((7, 0), "up")] {
            assert_eq!(now.shifted(at, to), None, "{at:?} {to}");
        }
    }

    #[test]
    fn a_colour_in_the_wish_is_the_widgets() {
        for (said, rest, look) in [
            ("make me a blue weather widget", "make me a weather widget", "blue"),
            ("a clock widget in red on the tv", "a clock widget on the tv", "red"),
            ("make a dark blue weather widget", "make a weather widget", "dark blue"),
            ("make a gold and silver widget", "", ""),
            ("make a gold price widget", "", ""),
            ("a black and white clock widget", "a clock widget", "black and white"),
            ("a clock widget in red", "a clock widget", "red"),
            ("make a widget with my cpu and make it green", "make a widget with my cpu", "green"),
        ] {
            assert_eq!(tinted(said), (!rest.is_empty()).then(|| (rest.to_string(), look.to_string())), "{said}");
        }
        assert!(tinted("make me a weather widget").is_none() && tinted("make the wall blue").is_none());
    }
}
