//! What the parts of a widget can show: every source by the names Sir may call it, what kind of thing it is, and what it
//! says at the moment (`read`). A new one is a row in `SOURCES` and an arm in `read`; it can then be a ring, a graph, a list
//! or a figure in any widget. A source with a colon takes a word of Sir's: "price:bitcoin", "until:christmas".

use crate::crash_guard::{clip, lock};
use crate::pattern::{re, Regex};
use crate::tiles::{row, Tile};
use crate::tools::ToolContext;
use crate::widget_design::Form;
use chrono::{Datelike, Duration as Span, Local, NaiveDate, NaiveDateTime, TimeZone, Timelike};
use eframe::egui::ColorImage;
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

/// What kind of thing a source gives, and so how it can be drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A part of a whole: a ring, a bar, a graph of how it went.
    Share,
    /// Several of them.
    Shares,
    Number,
    /// A number with its course over hours or days: a line.
    Course,
    /// The same, better as columns.
    Steps,
    Rows,
    Words,
    Clock,
    /// A moment that is waited for.
    Until,
    /// Has a drawing of its own.
    Own,
}

impl Kind {
    /// How it looks best.
    pub fn best(self) -> Form {
        match self {
            Kind::Share => Form::Ring,
            Kind::Shares => Form::Bar,
            Kind::Number => Form::Figure,
            Kind::Course => Form::Chart,
            Kind::Steps => Form::Columns,
            Kind::Rows => Form::List,
            Kind::Words => Form::Text,
            Kind::Clock => Form::Clock,
            Kind::Until => Form::Countdown,
            Kind::Own => Form::Best,
        }
    }

    pub fn takes(self, form: Form) -> bool {
        match form {
            Form::Best => true,
            Form::Ring | Form::Bar => matches!(self, Kind::Share | Kind::Shares),
            Form::Chart => matches!(self, Kind::Share | Kind::Number | Kind::Course | Kind::Steps),
            Form::Columns => matches!(self, Kind::Share | Kind::Shares | Kind::Course | Kind::Steps | Kind::Number),
            Form::Figure => !matches!(self, Kind::Shares | Kind::Rows | Kind::Words | Kind::Clock | Kind::Own),
            Form::Text => matches!(self, Kind::Words | Kind::Share | Kind::Number | Kind::Until),
            Form::List => matches!(self, Kind::Rows | Kind::Shares),
            Form::Clock | Form::Dial => self == Kind::Clock,
            Form::Countdown => self == Kind::Until,
        }
    }

    /// Whether there is one number in it that may be too high.
    pub fn counts(self) -> bool {
        matches!(self, Kind::Share | Kind::Shares | Kind::Number | Kind::Course)
    }
}

pub struct Source {
    pub id: &'static str,
    /// Under what it stands in the workshop's catalogue.
    pub group: &'static str,
    pub kind: Kind,
    /// Seconds from one look to the next.
    every: u64,
    /// The first is what stands above it.
    names: &'static [&'static str],
}

impl Source {
    pub fn name(&self) -> &'static str {
        self.names[0]
    }
}

const fn s(id: &'static str, group: &'static str, kind: Kind, every: u64, names: &'static [&'static str]) -> Source {
    Source { id, group, kind, every, names }
}

pub const SOURCES: &[Source] = &[
    // ---- time ----
    s("clock", "Time", Kind::Clock, 300, &["Time", "clock", "clock and date", "clock with date", "clock with the date", "digital clock", "current time", "time and date", "date and time", "watch", "uhr", "uhrzeit", "zeit", "uhr und datum"]),
    s("date", "Time", Kind::Own, 60, &["Date", "today's date", "todays date", "day of the week", "week number", "datum", "heutiges datum", "wochentag", "kalenderwoche"]),
    s("month", "Time", Kind::Own, 300, &["Calendar", "month", "month calendar", "monthly calendar", "calendar month", "calendar of the month", "kalender", "monatskalender", "monat"]),
    s("year", "Time", Kind::Share, 60, &["Year", "year progress", "progress of the year", "how much of the year is over", "how much of the year is left", "how much is left of the year", "jahr", "jahresfortschritt"]),
    s("daypart", "Time", Kind::Share, 60, &["Day so far", "day progress", "progress of the day", "how much of the day is over", "how much of the day is left", "tagesfortschritt"]),
    s("sun", "Time", Kind::Own, 300, &["Sun", "sunrise", "sunset", "sunrise and sunset", "sunset and sunrise", "sunrise and sunset times", "daylight", "day length", "when the sun goes down", "when the sun sets", "when the sun rises", "when the sun comes up", "when it gets dark", "sonne", "sonnenaufgang", "sonnenuntergang", "sonnenaufgang und sonnenuntergang"]),
    s("moon", "Time", Kind::Own, 1800, &["Moon", "moon phase", "phase of the moon", "moon phases", "mond", "mondphase"]),
    s("timers", "Time", Kind::Rows, 1, &["Timers", "timer", "running timers", "running timer"]),
    s("stopwatch", "Time", Kind::Own, 3600, &["Stopwatch", "stop watch", "stoppuhr"]),
    s("alarm", "Time", Kind::Own, 30, &["Alarm", "alarms", "next alarm", "next alarms", "alarm clock", "wecker", "nächster wecker", "nächsten wecker"]),
    // ---- weather ----
    s("weather", "Weather", Kind::Own, 600, &["Weather", "weather information", "weather info", "weather report", "weather now", "wetter"]),
    s("temperature", "Weather", Kind::Course, 600, &["Temperature", "temperature outside", "outside temperature", "outdoor temperature", "temperature today", "temperature of the day", "how warm it is", "how cold it is", "temperatur", "außentemperatur", "temperaturverlauf"]),
    s("rain", "Weather", Kind::Steps, 600, &["Rain", "chance of rain", "rain chance", "rain chances", "rain probability", "rain forecast", "precipitation", "rain today", "regen", "regenwahrscheinlichkeit", "niederschlag"]),
    s("days", "Weather", Kind::Rows, 1800, &["Next days", "forecast", "weather forecast", "weekly forecast", "week forecast", "weather for the week", "weather this week", "weather of the week", "five day forecast", "5 day forecast", "seven day forecast", "7 day forecast", "weather for the next days", "vorhersage", "wettervorhersage", "wochenwetter"]),
    s("wind", "Weather", Kind::Number, 600, &["Wind", "wind speed", "windgeschwindigkeit"]),
    s("humidity", "Weather", Kind::Share, 600, &["Humidity", "air humidity", "humidity outside", "luftfeuchtigkeit", "luftfeuchte"]),
    s("uv", "Weather", Kind::Number, 1800, &["UV index", "uv", "uv radiation", "uv strahlung"]),
    s("air", "Weather", Kind::Number, 1800, &["Air quality", "air quality index", "aqi", "air pollution", "luftqualität"]),
    s("pollen", "Weather", Kind::Rows, 3600, &["Pollen", "pollen count", "pollen forecast", "pollenflug"]),
    // ---- his day ----
    s("day", "Your day", Kind::Rows, 150, &["Next", "day", "agenda", "appointments", "next appointment", "next appointments", "schedule", "plan for today", "today", "events", "next events", "upcoming events", "termine", "nächste termine", "nächsten termine", "tagesplan"]),
    s("lesson", "Your day", Kind::Until, 150, &["Next lesson", "next class", "lesson", "first lesson", "first class", "erste stunde", "nächste stunde", "nächste unterrichtsstunde", "nächsten stunde"]),
    s("timetable", "Your day", Kind::Rows, 300, &["Timetable", "school timetable", "lessons", "lessons today", "todays lessons", "lessons of today", "classes", "classes today", "school day", "stundenplan"]),
    s("schoolout", "Your day", Kind::Until, 300, &["School's out", "end of school", "schools out", "when school is out", "when school ends", "school end", "schulschluss"]),
    s("trains", "Your day", Kind::Rows, 120, &["Next trains", "next train", "trains", "train departures", "train times", "departures", "next departures", "departure board", "nächster zug", "nächste züge", "züge", "abfahrten"]),
    s("buses", "Your day", Kind::Rows, 120, &["Next buses", "next bus", "buses", "bus departures", "bus times", "nächster bus", "nächste busse", "busse"]),
    s("homework", "Your day", Kind::Rows, 900, &["Homework", "homework due", "hausaufgaben"]),
    s("exams", "Your day", Kind::Rows, 900, &["Exams", "next exams", "next exam", "exam", "upcoming exams", "tests", "next test", "next tests", "klassenarbeiten", "prüfungen", "klausuren", "nächste prüfung"]),
    s("holidays", "Your day", Kind::Until, 3600, &["Holidays", "next holidays", "school holidays", "next school holidays", "vacation", "next vacation", "holiday", "next holiday", "ferien", "nächsten ferien", "nächste ferien"]),
    s("reminders", "Your day", Kind::Rows, 30, &["Reminders", "reminder", "next reminders", "erinnerungen"]),
    s("birthdays", "Your day", Kind::Rows, 3600, &["Birthdays", "birthday", "next birthday", "next birthdays", "upcoming birthdays", "geburtstage", "nächste geburtstage"]),
    s("todo", "Your day", Kind::Own, 3, &["To do", "to do list", "todo", "todo list", "to dos", "todos", "tasks", "task list", "checklist", "aufgaben", "aufgabenliste", "to do liste"]),
    s("shopping", "Your day", Kind::Own, 3, &["Shopping list", "groceries", "grocery list", "einkaufsliste", "einkaufszettel"]),
    s("notes", "Your day", Kind::Words, 10, &["Notes", "sticky note", "sticky notes", "latest note", "last note", "newest note", "note", "notizen", "notiz", "letzte notiz"]),
    s("habits", "Your day", Kind::Rows, 60, &["Habits", "habit tracker", "habit streaks", "streaks", "gewohnheiten"]),
    s("picture:my last screenshot", "Your day", Kind::Own, 30, &["Last screenshot", "latest screenshot", "newest screenshot", "screenshot", "letzter screenshot", "letzten screenshot", "neuester screenshot"]),
    s("picture:my pictures", "Your day", Kind::Own, 60, &["My pictures", "pictures", "photos", "pictures of mine", "photo slideshow", "picture slideshow", "slideshow", "photo frame", "picture frame", "digital photo frame", "photo album", "meine bilder", "meine fotos", "bilder", "fotos", "diashow", "bilderrahmen"]),
    s("mail", "Your day", Kind::Rows, 300, &["Mail", "unread mail", "unread mails", "mails", "emails", "e mails", "unread emails", "unread e mails", "inbox", "new mail", "ungelesene mails", "posteingang"]),
    s("whatsapp", "Your day", Kind::Number, 20, &["WhatsApp", "unread whatsapp messages", "whatsapp messages", "whatsapps", "whatsapp nachrichten"]),
    // ---- music ----
    s("music", "Music", Kind::Own, 3, &["Now playing", "music", "song", "current song", "whats playing", "what is playing", "playing song", "song thats playing", "song that is playing", "music thats playing", "music that is playing", "what im listening to", "album cover", "cover", "musik", "lied", "aktuelles lied", "aktuelle lied"]),
    s("lyrics", "Music", Kind::Own, 1, &["Lyrics", "song lyrics", "lyrics of the song", "lyrics of the current song", "songtext", "songtexte", "liedtext"]),
    s("player", "Music", Kind::Own, 3, &["Player", "music player", "media player", "music with buttons", "music with controls", "music with keys", "music controls", "music control", "music buttons", "music keys", "player controls", "player buttons", "playback controls", "play and skip buttons", "media controls", "media keys", "musiksteuerung"]),
    s("songs", "Music", Kind::Rows, 60, &["Heard last", "last songs", "recent songs", "recently played", "recently played songs", "songs today", "songs i heard today", "songs i heard last", "zuletzt gehört", "letzte lieder"]),
    s("topsongs", "Music", Kind::Rows, 600, &["Heard most", "top songs", "most played songs", "favourite songs", "favorite songs", "songs i hear most", "most heard songs", "meistgehörte lieder", "lieblingslieder"]),
    s("sound", "Music", Kind::Own, 3, &["Sound", "visualizer", "visualiser", "music visualizer", "music visualiser", "audio visualizer", "sound visualizer", "equalizer", "equaliser", "spectrum", "sound waves", "sound bars", "visualisierer", "visualisierung"]),
    s("volume", "Music", Kind::Share, 3, &["Volume", "volume slider", "volume control", "volume controls", "volume knob", "volume keys", "volume buttons", "volume button", "master volume", "pc volume", "loudness", "lautstärke", "lautstärkeregler"]),
    // ---- this PC ----
    s("pc", "This PC", Kind::Shares, 3, &["This PC", "pc", "pc stats", "pc status", "pc load", "pc performance", "computer", "computer stats", "system", "system stats", "system status", "system load", "performance", "stats", "cpu gpu and ram", "cpu and gpu and ram", "cpu ram and gpu", "rechner", "systemauslastung", "auslastung"]),
    s("cpu", "This PC", Kind::Share, 2, &["Processor", "cpu", "cpu load", "cpu usage", "processor load", "processor usage", "cpu percentage", "prozessor", "prozessorlast", "cpu auslastung"]),
    s("gpu", "This PC", Kind::Share, 2, &["Graphics card", "gpu", "gpu load", "gpu usage", "graphics", "video card", "graphics card load", "graphics card usage", "grafikkarte", "gpu auslastung"]),
    s("ram", "This PC", Kind::Share, 3, &["Memory", "ram", "ram usage", "memory usage", "ram load", "used memory", "arbeitsspeicher", "ram auslastung"]),
    s("vram", "This PC", Kind::Share, 3, &["Video memory", "vram", "vram usage", "gpu memory", "graphics memory", "grafikspeicher"]),
    s("cores", "This PC", Kind::Steps, 2, &["Processor cores", "cpu cores", "cores", "all cores", "every core", "each core", "cpu per core", "cpu load per core", "cpu usage per core", "load per core", "load of every core", "kerne", "prozessorkerne"]),
    s("cputemp", "This PC", Kind::Number, 3, &["Processor temperature", "cpu temperature", "cpu temp", "processor temp", "temperature of my cpu", "temperature of my processor", "prozessortemperatur", "cpu temperatur"]),
    s("gputemp", "This PC", Kind::Number, 3, &["Graphics temperature", "gpu temperature", "gpu temp", "graphics card temperature", "graphics card temp", "temperature of my gpu", "temperature of my graphics card", "grafikkartentemperatur", "gpu temperatur"]),
    s("disk", "This PC", Kind::Shares, 30, &["Disks", "disk", "disk space", "storage", "storage space", "free space", "free disk space", "hard drive", "hard drives", "drives", "disk usage", "how full my disks are", "how full my disk is", "how full my drives are", "how much space i have left", "how much space is left", "how much disk space is left", "how much storage is left", "ssd", "speicherplatz", "festplatte", "festplatten"]),
    s("net", "This PC", Kind::Number, 2, &["Network", "download speed", "upload speed", "internet speed", "network speed", "network usage", "network traffic", "internet", "bandwidth", "download and upload speed", "netzwerk", "downloadgeschwindigkeit"]),
    s("uptime", "This PC", Kind::Number, 60, &["PC on for", "uptime", "pc uptime", "how long my pc is on", "how long the pc is on", "how long my pc has been on", "how long the pc has been on", "how long my computer has been on", "how long my pc has been running", "laufzeit"]),
    s("processes", "This PC", Kind::Rows, 15, &["Busiest programs", "top processes", "processes", "programs", "busiest processes", "heaviest programs", "running programs", "prozesse", "programme"]),
    s("batteries", "This PC", Kind::Shares, 120, &["Batteries", "battery", "battery level", "battery levels", "headset battery", "mouse battery", "headphone battery", "battery of my headset", "battery of my mouse", "battery of my keyboard", "battery of my headphones", "battery of my controller", "keyboard battery", "controller battery", "akku", "akkus", "akkustand"]),
    s("screentime", "This PC", Kind::Rows, 60, &["At the screen", "screen time", "time at the screen", "time at the pc", "time spent at the pc", "bildschirmzeit"]),
    // ---- games ----
    s("played", "Games", Kind::Rows, 60, &["Played today", "playtime", "game time", "play time", "time played", "hours played", "playtime today", "game time today", "how long i played", "how long i played today", "how long ive played today", "spielzeit", "spielzeit heute"]),
    s("playweek", "Games", Kind::Steps, 300, &["Played this week", "playtime this week", "game time this week", "weekly playtime", "weekly game time", "how long i played this week", "hours played this week", "spielzeit diese woche"]),
    s("chess", "Games", Kind::Rows, 30, &["Chess", "chess results", "chess games", "last chess games", "chess stats", "chess statistics", "schach", "schachpartien"]),
    s("freegames", "Games", Kind::Rows, 21600, &["Free games", "epic free games", "free epic games", "free games on epic", "free game of the week", "kostenlose spiele", "gratis spiele"]),
    s("dice", "Games", Kind::Own, 3600, &["Dice", "dice roll", "dice roller", "rolling dice", "würfel"]),
    s("coin", "Games", Kind::Own, 3600, &["Coin", "coin flip", "coin toss", "münzwurf"]),
    s("calculator", "Games", Kind::Own, 3600, &["Calculator", "pocket calculator", "taschenrechner"]),
    // ---- people and the world ----
    s("call", "World", Kind::Rows, 5, &["In the call", "discord call", "discord", "discord channel", "voice channel", "voice chat", "who is in the call", "whos in the call", "people in the call", "people in my call", "who is in my discord call", "who is in the discord call", "whos in the discord call", "whos in my call", "who is in my call", "discord anruf", "wer im call ist"]),
    s("news", "World", Kind::Rows, 900, &["News", "headlines", "latest news", "top news", "news headlines", "latest headlines", "nachrichten", "schlagzeilen", "neueste nachrichten"]),
    s("bundesliga", "World", Kind::Rows, 3600, &["Bundesliga", "bundesliga table", "football table", "bundesliga standings", "league table", "tabelle der bundesliga", "bundesliga tabelle", "bundesligatabelle"]),
    s("launch", "World", Kind::Until, 3600, &["Rocket launch", "next rocket launch", "next launch", "rocket launches", "next spacex launch", "raketenstart", "nächster raketenstart"]),
    s("quakes", "World", Kind::Rows, 900, &["Earthquakes", "latest earthquakes", "last earthquakes", "earthquake", "erdbeben", "letzte erdbeben"]),
    s("print", "World", Kind::Share, 20, &["3D print", "3d printer", "printer", "print progress", "3d print progress", "print", "progress of my print", "progress of my 3d print", "3d drucker", "3d druck", "druckfortschritt"]),
    // ---- what moves by itself (`widget_scene`) ----
    s("solar", MOVES, Kind::Own, 3600, &["Solar system", "planets", "sonnensystem", "planeten"]),
    s("galaxy", MOVES, Kind::Own, 3600, &["Galaxy", "milky way", "spiral galaxy", "galaxie", "milchstraße"]),
    s("stars", MOVES, Kind::Own, 3600, &["Stars", "starfield", "star field", "flying stars", "hyperspace", "sterne", "sternenhimmel"]),
    s("aquarium", MOVES, Kind::Own, 3600, &["Aquarium", "fish tank", "fish", "fishes", "fische"]),
    s("fire", MOVES, Kind::Own, 3600, &["Fireplace", "fire place", "campfire", "fire", "kamin", "kaminfeuer", "lagerfeuer", "feuer"]),
    s("rainfall", MOVES, Kind::Own, 3600, &["Falling rain", "raindrops", "rain drops", "rainy window", "rain on a window", "regentropfen"]),
    s("snowfall", MOVES, Kind::Own, 3600, &["Snow", "falling snow", "snowfall", "snowflakes", "schnee", "schneefall", "schneeflocken"]),
    s("waves", MOVES, Kind::Own, 3600, &["Waves", "ocean", "sea", "ocean waves", "wellen", "meer"]),
    s("matrix", MOVES, Kind::Own, 3600, &["Matrix", "matrix rain", "matrix code", "falling code"]),
    s("hourglass", MOVES, Kind::Own, 3600, &["Hourglass", "sand clock", "sandglass", "sanduhr"]),
    s("fireworks", MOVES, Kind::Own, 3600, &["Fireworks", "feuerwerk"]),
    s("globe", MOVES, Kind::Own, 3600, &["Globe", "earth", "spinning earth", "spinning globe", "rotating earth", "rotating globe", "planet earth", "world globe", "erde", "weltkugel", "globus", "erdkugel"]),
    s("lava", MOVES, Kind::Own, 3600, &["Lava lamp", "lava", "lavalampe"]),
    s("dna", MOVES, Kind::Own, 3600, &["DNA", "dna helix", "dna strand", "double helix", "helix"]),
];
const MOVES: &str = "Moving pictures";

/// The sources that take a word of Sir's, and what they are.
const OPEN: [(&str, Kind, u64); 15] = [
    ("dice", Kind::Own, 3600),
    ("price", Kind::Course, 300),
    ("world", Kind::Clock, 21_600),
    ("until", Kind::Until, 3600),
    ("since", Kind::Number, 900),
    ("weather", Kind::Own, 900),
    ("picture", Kind::Own, 3600),
    ("text", Kind::Words, 3600),
    ("counter", Kind::Own, 3600),
    ("keys", Kind::Own, 3600),
    ("list", Kind::Own, 3),
    ("minecraft", Kind::Rows, 60),
    ("ask", Kind::Own, 300),
    ("web", Kind::Own, 2700),
    ("pen", Kind::Words, 21_600),
];

pub fn source(of: &str) -> Option<&'static Source> {
    SOURCES.iter().find(|source| source.id == of)
}

fn open(of: &str) -> Option<(&'static str, Kind, u64)> {
    let (what, _) = of.split_once(':')?;
    OPEN.iter().find(|(id, ..)| *id == what).copied()
}

pub fn kind(of: &str) -> Kind {
    source(of).map(|source| source.kind).or_else(|| open(of).map(|(_, kind, _)| kind)).unwrap_or(Kind::Own)
}

pub fn every(of: &str) -> u64 {
    source(of).map(|source| source.every).or_else(|| of.starts_with("picture:my ").then_some(60)).or_else(|| open(of).map(|(.., every)| every)).unwrap_or(300)
}

/// What stands above it.
pub fn label(of: &str) -> String {
    if let Some(source) = source(of) {
        return source.names[0].to_string();
    }
    let (what, of) = of.split_once(':').unwrap_or(("", of));
    match what {
        "price" | "world" | "picture" => capital(of),
        "counter" => capital(of.split('|').next().unwrap_or("")),
        "since" => format!("Since {}", of.split('|').nth(1).unwrap_or(of)),
        "weather" => format!("Weather in {}", capital(of)),
        "minecraft" => "Minecraft server".into(),
        "text" | "keys" => String::new(),
        "list" => capital(of.split('|').next().unwrap_or("")).to_string(),
        "until" => format!("Until {of}"),
        _ => {
            static ASKS: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:whats?|when|where|who|how)(?: is| are)?(?: the| my)?(?: current)? |^(?:tell|give) me (?:an? |the )?"));
            capital(ASKS.replace(of, "").trim())
        }
    }
}

pub fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |first| first.to_uppercase().chain(c).collect())
}

/// The source he means by that name: exactly by one of its names, or by the shape of what he says ("price of gold", "time in
/// Tokyo", "days until christmas").
pub fn called(said: &str) -> Option<String> {
    // ("How much of 2026 is left".)
    let year = Local::now().format("how much of %Y").to_string();
    let said = said.trim().to_lowercase().replace(['\'', '’'], "").replace(&year, "how much of the year");
    let said = said.trim_end_matches(" widget").trim();
    if said.is_empty() {
        return None;
    }
    static NAMED: LazyLock<HashMap<String, &'static str>> = LazyLock::new(|| SOURCES.iter().flat_map(|source| source.names.iter().map(|name| (name.to_lowercase().replace('\'', ""), source.id))).collect());
    let plain = said.trim_start_matches("the ").trim_start_matches("my ");
    let still = plain.trim_start_matches("animated ").trim_start_matches("moving ").trim_end_matches(" animation").trim_end_matches(" simulation");
    if let Some(id) = NAMED.get(plain).or_else(|| NAMED.get(still)) {
        return Some(id.to_string());
    }
    // (A coin or an index by its bare name; "gold" alone is a colour as well.)
    if crate::prices::known(plain).is_some_and(|(_, sign)| sign.starts_with('^') || sign.ends_with("-EUR") || sign.ends_with("-USD")) {
        return Some(format!("price:{plain}"));
    }
    // ("My holiday photos", "pictures of my dog": his own, those whose names or folders say so. None of that is looked for on the web.)
    static HIS: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:my|our|meine?|unsere?) (?P<x>.+?) (?:pictures?|photos?|images?|pics?|bilder|fotos)$|^(?:pictures?|photos?|images?|pics?|bild(?:er)?|fotos?) (?:of|from|with|von|mit|aus) (?:my|our|meine[mnr]?|unsere[mnr]?) (?P<y>.+)$"));
    if let Some(c) = HIS.captures(said) {
        return Some(format!("picture:my {} pictures", c.name("x").or(c.name("y")).map_or("", |of| of.as_str())));
    }
    type Shape = (&'static str, Regex);
    static SHAPES: LazyLock<Vec<Shape>> = LazyLock::new(|| {
        vec![
            ("list", re(r"^(?:check ?list|to ?do list|shopping list|list|liste|checkliste)(?: called [a-zäöüß0-9 ]+?)? (?:with|of|for|mit|für) (?P<x>.+)$")),
            ("keys", re(r"^(?:buttons?|keys?|switch(?:es)?|knöpfen?|knopf|tasten?|schaltern?) (?:to|for|that|which|um|für|zum|with|labell?ed|mit)(?: i can)? (?P<x>.+)$")),
            ("key", re(r"^(?:an? |the |my |one |eine?n? |de[rn] )?(?P<x>[a-zäöüß ]+?) (?:buttons?|keys?|knopf|taste)$")),
            ("dice", re(r"^(?:a pair of |my |the )?(?P<x>two|three|four|five|six|[2-6]|zwei|drei|vier|fünf|sechs) (?:dices?|die|würfel)$")),
            ("text", re(r#"^(?:the )?(?:text|words?|line|sentence|sign|message|note|saying|spruch|satz|schild)(?: that| which)?(?: says?| saying| reads?| reading| mit| with)?:? [“"'„](?P<x>[^“”"„]+)[”"'“]$|^(?:the )?(?:text|words|sign|message|note|satz)(?: that| which)? (?:says?|saying|reads?|reading) (?P<y>.+)$"#)),
            ("goal", re(r"^(?:counter|tally|tracker|goal|ziel|zähler)(?: for| of| that counts| für)? (?:my |the |how many )?(?P<x>.+?) (?:up to|to|out of|with a goal of|with a target of|goal|bis) (?P<n>\d{1,6})(?: [a-zäöüß]+)?$|^(?P<y>.+?) (?:counter|tally|tracker|goal|zähler) (?:up to|to|out of|of|with a goal of|with a target of|bis) (?P<m>\d{1,6})(?: [a-zäöüß]+)?$")),
            ("counter", re(r"^(?:counter|tally|click counter|zähler)(?: for| of| called| named| that counts| für)? (?:my |the |how many )?(?P<x>.+)$|^(?P<y>.+?) (?:counter|tally|zähler)$|^(?P<z>water|drinks?|coffees?|teas?|glasses(?: of water)?|cups(?: of (?:tea|coffee))?|(?:push|sit|pull) ?ups?|squats?|calories?|books?|pages?|chapters?|kills?|deaths?|wins?|loss(?:es)?|points?|laps?|sets?|reps?|goals?) tracker$")),
            ("picture", re(r"^(?:random |nice |beautiful |cute |schönes |schöne |süßes )?(?:pictures?|photos?|images?|pics?|bild(?:er)?|fotos?)(?: of| from| with| von| mit) (?:an? |the |some |einer? |einem )?(?P<x>.+)$|^(?P<y>[a-zäöüß ]+) (?:pictures?|photos?|images?|pics?|bild|bilder|foto|fotos)$|^(?:random |cute |walking |sleeping |little |süße[rs]? )*(?P<z>cats?|kittens?|dogs?|pupp(?:y|ies)|horses?|birds?|owls?|foxe?s?|penguins?|pandas?|tigers?|lions?|dolphins?|sharks?|flowers?|mountains?|beach(?:es)?|forests?|waterfalls?|sports? cars?|race cars?|katzen?|hunde?|pferde?|blumen?|berge?)$")),
            // (A share is named by its firm, and by the word for a share.)
            ("share", re(r"^(?P<x>[a-zäöüß0-9&. -]{2,40}?) (?:stock price|share price|stocks?|shares?|aktie|aktienkurs)$|^(?:price of )?(?:stocks?|shares?|aktien?)(?: price)? (?:of|for|from|von) (?P<y>[a-zäöüß0-9&. -]{2,40})$")),
            ("price", re(r"^(?:price|value|worth|cost|rate|course|kurs|preis|wert)(?: of| from| for| von| vom| für)? (?:an? |the |one )?(?P<x>.+?)(?: stocks?| shares?)?$|^(?P<y>.+?) (?:price|exchange rate|rate|course|kurs|preis)$")),
            // ("The time in …" is any place's; "Tokyo time" and "a clock for France" only where he knows it.)
            ("world", re(r"^(?:(?:current |local )?(?:time|clock)|uhrzeit|uhr|zeit) in (?P<x>[a-zäöüß .-]{2,40})$")),
            ("place", re(r"^(?:(?:current |local )?(?:time|clock)|uhrzeit|uhr|zeit) (?:for|of|at|für|von) (?P<x>.+)$|^(?P<y>.+?) (?:time|clock|zeit|uhrzeit)$")),
            ("weather", re(r"^(?:weather|forecast|temperature|wetter) (?:in|for|of|at) (?P<x>[a-zäöüß .-]+)$")),
            ("minecraft", re(r"^(?:minecraft server|server)(?: status| players)?(?: of| for| at| on)? (?P<x>[a-z0-9-]+(?:\.[a-z0-9-]+)+(?::\d+)?)$")),
            ("since", re(r"^(?:days?|time|how many days|how long|count(?:er|ing)?(?: up)?|tage)(?: it is| it s been| its been| ago)? (?:since|seit) (?:the |my |der |die |dem |i )?(?P<x>.+)$")),
            ("until", re(r"^(?:count ?down|days?|time|hours|how many days|how long|tage)(?: left| remaining| it is| are left)?(?: until| till| to| before| for| bis| bis zu[mr]?| zu[mr]?) (?:the |my |der |die |zu[mr] )?(?P<x>.+)$|^(?P<y>.+?) count ?down$")),
        ]
    });
    SHAPES.iter().find_map(|(what, shape)| {
        let c = shape.captures(said)?;
        let of = ["x", "y", "z"].iter().find_map(|group| c.name(group))?.as_str().trim();
        match *what {
            "goal" => c.name("n").or(c.name("m")).map(|goal| format!("counter:{of}|{}", goal.as_str())),
            what => fits(what, of),
        }
    })
}

/// Whether that names one place, not two. ("Bosnia and Herzegovina" is one.)
fn one_place(of: &str) -> bool {
    ![" and ", " und "].iter().any(|word| of.contains(word)) || crate::countries::is_land(of)
}

/// Whether that word means something to that source, and the source with it.
fn fits(what: &str, of: &str) -> Option<String> {
    let some = |of: &str| Some(format!("{what}:{of}")).filter(|_| !of.is_empty());
    match what {
        "price" => {
            // ("The dollar to euro rate".)
            let of = of.trim_start_matches("the ").trim_start_matches("a ").trim_end_matches(" euros").trim_end_matches(" euro").trim_end_matches(" to").trim_end_matches(" in").trim_end_matches(" zu").trim_end_matches(" zum");
            crate::prices::known(of).is_some().then(|| some(of)).flatten()
        }
        "share" => Some(format!("price:{}", of.trim_start_matches("the ").trim_start_matches("a "))).filter(|_| !["my", "the", "my favourite", "my favorite", "some", "all", "all my", "these", "in", "out of"].contains(&of)),
        // ("The time in Tokyo and the bitcoin price": that is no place.)
        "world" => some(of.trim_start_matches("the ")).filter(|_| one_place(of) && !["the corner", "corner", "words", "red", "seconds", "numbers", "figures", "minutes", "hours"].contains(&of)),
        // ("Play time", "the best time": no place.)
        "place" => (crate::countries::is_land(of) || crate::countries::has_capital(of)).then(|| format!("world:{of}")),
        "since" => {
            let today = Local::now().date_naive();
            let (day, _) = crate::calc::parse_date(of, today, None)?;
            // ("Since christmas": the last one.)
            let day = if day > today { day - chrono::Months::new(12) } else { day };
            (day <= today).then(|| format!("since:{day}|{of}"))
        }
        "until" => {
            // (What he has a source of his own for, or a day he can count to.)
            if let Some(id) = SOURCES.iter().find(|source| source.kind == Kind::Until && source.names.iter().any(|name| name.eq_ignore_ascii_case(of) || name.eq_ignore_ascii_case(&format!("next {of}")))) {
                return Some(id.id.to_string());
            }
            moment(of, Local::now().naive_local()).is_some().then(|| some(of)).flatten()
        }
        "weather" => Some(of).filter(|of| one_place(of) && !["the week", "today", "tomorrow", "the next days", "the day", "the weekend", "my town", "here"].contains(of)).and_then(some),
        "list" => some(&of.split([',']).flat_map(|p| p.split(" and ")).flat_map(|p| p.split(" und ")).map(str::trim).filter(|p| !p.is_empty()).collect::<Vec<_>>().join("|")),
        "keys" => {
            // ("One that opens Spotify".)
            static ONE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:an(?:other)? |the )?(?:one|button|key) )?(?:(?:to|that|which|for) )?"));
            let orders = of.split(',').flat_map(|p| p.split(" and ")).flat_map(|p| p.split(" und ")).map(|p| ONE.replace(p.trim(), "").trim().to_string()).filter(|p| !p.is_empty());
            // (Only what he can do: a key is an order of Sir's own.)
            let orders: Vec<String> = orders.map(|order| ordered(&order)).collect::<Option<_>>()?;
            some(&orders.join("|"))
        }
        "key" => {
            const SHORT: [(&str, &str); 12] = [("mute", "toggle mute"), ("mic", "toggle mute"), ("microphone", "toggle mute"), ("pause", "toggle the music"), ("play", "toggle the music"), ("play pause", "toggle the music"), ("skip", "next song"), ("next", "next song"), ("screenshot", "take a screenshot"), ("clip", "clip that"), ("record", "start recording"), ("lock", "lock my pc")];
            let order = SHORT.iter().find(|(short, _)| *short == of).map_or(of, |(_, order)| order);
            ordered(order).map(|order| format!("keys:{order}"))
        }
        "dice" => crate::reminders::number(of).or_else(|| of.parse().ok()).map(|many| format!("dice:{many}")),
        // (What the camera sees stays in its own window; "our pictures" are none of the web's.)
        "picture" => some(of).filter(|_| !["camera", "webcam", "cam", "live camera", "security camera", "room"].contains(&of) && !of.split(' ').any(|word| ["my", "our", "me", "myself", "us"].contains(&word) || word.starts_with("mein") || word.starts_with("unser"))),
        _ => some(of),
    }
}

/// An order as it may stand behind a key: "opens Discord" is "open discord".
fn ordered(order: &str) -> Option<String> {
    let (first, rest) = order.split_once(' ').unwrap_or((order, ""));
    let plain = format!("{} {rest}", first.strip_suffix('s').unwrap_or(first));
    [order.to_string(), plain.trim().to_string()].into_iter().find(|order| does(order))
}

/// Whether an order is one that he carries out by a rule, so that it may stand behind a key.
pub fn does(order: &str) -> bool {
    use crate::{brain::Fast, intents::Intent};
    let deed = |fast: &Fast| matches!(fast, Fast::Route(_) | Fast::Other | Fast::Intent(Intent::Tool { .. } | Intent::Silent(_)));
    crate::brain::fast_as_said(order).is_some_and(|fast| deed(&fast)) || crate::brain::another_way(order).is_some_and(|(_, fast)| deed(&fast))
}

/// The moment he counts to: a day he named, one of his countdowns, the weekend, the turn of the year.
fn moment(of: &str, now: NaiveDateTime) -> Option<NaiveDateTime> {
    let today = now.date();
    let of = of.trim().trim_start_matches("the ").trim_start_matches("my ");
    if matches!(of, "weekend" | "wochenende" | "friday evening") {
        let ahead = (4 - i64::from(today.weekday().num_days_from_monday())).rem_euclid(7);
        let at = (today + Span::days(ahead)).and_hms_opt(16, 0, 0)?;
        // (On the weekend itself: the next one.)
        return Some(if at > now || today.weekday().num_days_from_monday() < 4 { at } else { at + Span::days(7) });
    }
    if matches!(of, "new year" | "new years" | "the new year" | "new year's" | "new years day" | "midnight on new year" | "neujahr" | "neues jahr" | "neuen jahr" | "silvester") {
        return NaiveDate::from_ymd_opt(today.year() + 1, 1, 1)?.and_hms_opt(0, 0, 0);
    }
    if matches!(of, "midnight" | "mitternacht") {
        return (today + Span::days(1)).and_hms_opt(0, 0, 0);
    }
    if let Some((_, day)) = crate::countdowns::kept(of) {
        return day.and_hms_opt(0, 0, 0);
    }
    if let Some((day, _)) = crate::calc::parse_date(of, today, Some(today)) {
        return (day > today).then(|| day.and_hms_opt(0, 0, 0)).flatten();
    }
    // ("Until 6 pm": today's, or tomorrow's once it is over.)
    static HOUR: LazyLock<Regex> = LazyLock::new(|| re(r"\d|\b(?:noon|half|quarter|o clock|oclock|uhr|mittag|halb|viertel)\b"));
    HOUR.is_match(of).then(|| crate::later::until(&format!("until {of}"), Local.from_local_datetime(&now).earliest()?)).flatten().map(|at| at.naive_local()).filter(|at| *at > now && *at - now < Span::days(2))
}

fn ms(at: NaiveDateTime) -> i64 {
    Local.from_local_datetime(&at).earliest().map_or(0, |at| at.timestamp_millis())
}

// ------------------------------------------------------------------------------------------ what was asked before ----

/// What the web told, for every source that asks for the same: (when, what).
static TOLD: LazyLock<Mutex<HashMap<String, (std::time::Instant, Value)>>> = LazyLock::new(Default::default);

async fn fetched(url: &str, fresh: Duration) -> Result<Value, String> {
    if let Some((at, told)) = lock(&TOLD).get(url) {
        if at.elapsed() < fresh {
            return Ok(told.clone());
        }
    }
    let told = crate::earth::get_json(url, Duration::from_secs(12)).await?;
    let mut all = lock(&TOLD);
    all.retain(|_, (at, _)| at.elapsed() < Duration::from_secs(7200));
    all.insert(url.to_string(), (std::time::Instant::now(), told.clone()));
    Ok(told)
}

/// How a number went, since he looks at it.
static COURSES: LazyLock<Mutex<HashMap<String, VecDeque<f32>>>> = LazyLock::new(Default::default);

pub fn course(of: &str, value: f32) -> Vec<f32> {
    let mut all = lock(&COURSES);
    let kept = all.entry(of.to_string()).or_default();
    if kept.len() >= 90 {
        kept.pop_front();
    }
    kept.push_back(value);
    kept.iter().copied().collect()
}

/// The pictures that stand in widgets, by what they are of.
static PICTURES: Mutex<Vec<(String, Arc<ColorImage>)>> = Mutex::new(Vec::new());

pub fn picture(of: &str) -> Option<Arc<ColorImage>> {
    lock(&PICTURES).iter().find(|(name, _)| name == of).map(|(_, picture)| picture.clone())
}

/// The name of a picture with a stamp of which one it is, so that the next one is seen to be another.
fn stamped(of: &str, which: impl std::hash::Hash) -> String {
    use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};
    format!("picture:{of}~{:x}", BuildHasherDefault::<DefaultHasher>::default().hash_one(which))
}

pub fn keep_picture(of: &str, picture: ColorImage) {
    let mut all = lock(&PICTURES);
    let what = |name: &str| name.split('~').next().map(str::to_string);
    all.retain(|(name, _)| what(name) != what(of));
    if all.len() >= 10 {
        all.remove(0);
    }
    all.push((of.to_string(), Arc::new(picture)));
}

// --------------------------------------------------------------------------------------------- what they say now ----

/// The weather where he is, asked for once for all that shows some of it.
type Sky = (crate::location_engine::CurrentWeather, Vec<crate::location_engine::HourWeather>);
static SKY: LazyLock<tokio::sync::Mutex<HashMap<String, (std::time::Instant, Sky)>>> = LazyLock::new(Default::default);

/// The lesson that begins next: its subject, when, and the room. (None: none in the coming days.)
async fn next_lesson(ctx: &ToolContext, now: NaiveDateTime) -> Result<Option<(String, NaiveDateTime, String)>, String> {
    let ahead = ctx.pim.lessons(now.date(), now.date() + Span::days(4)).await?;
    let next = ahead.into_iter().filter(|l| l.status != crate::webuntis_client::LessonStatus::Cancelled && l.date.and_time(l.start) > now).min_by_key(|l| (l.date, l.start));
    Ok(next.map(|l| (l.display_subject(), l.date.and_time(l.start), l.rooms.first().cloned().unwrap_or_default())))
}

async fn sky(ctx: &ToolContext, place: &str) -> Result<Sky, String> {
    let mut kept = SKY.lock().await;
    if let Some((at, sky)) = kept.get(place).filter(|(at, _)| at.elapsed() < Duration::from_secs(570)) {
        let _ = at;
        return Ok(sky.clone());
    }
    let engine = &ctx.stark.location;
    let (lat, lon) = if place.is_empty() { engine.current(ctx).await.map(|fix| (fix.lat, fix.lon))? } else { engine.geocode(place, None).await.map(|(lat, lon, _)| (lat, lon))? };
    let sky = crate::location_engine::fetch_weather(engine.http(), lat, lon, 6).await?;
    kept.retain(|_, (at, _)| at.elapsed() < Duration::from_secs(3600));
    kept.insert(place.to_string(), (std::time::Instant::now(), sky.clone()));
    Ok(sky)
}

fn percent(label: &str, value: f32) -> Tile {
    Tile { label: label.into(), big: format!("{value:.0} %"), share: Some((value / 100.0).clamp(0.0, 1.0)), value: Some(value), within: Some([0.0, 100.0]), ..Tile::default() }
}

fn number(label: &str, value: f32, big: String) -> Tile {
    Tile { label: label.into(), big, value: Some(value), ..Tile::default() }
}

fn listed(label: &str, rows: Vec<crate::tiles::Row>, none: &str) -> Tile {
    Tile { label: label.into(), line: if rows.is_empty() { none.into() } else { String::new() }, rows, ..Tile::default() }
}

/// "in 3 days", "tomorrow", "Fri 14 Mar".
fn day_name(day: NaiveDate, today: NaiveDate) -> String {
    match (day - today).num_days() {
        0 => "today".into(),
        1 => "tomorrow".into(),
        2..=6 => day.format("%A").to_string(),
        _ => day.format("%-d %b").to_string(),
    }
}

fn hours(minutes: f64) -> String {
    let minutes = minutes.round() as i64;
    if minutes < 60 { format!("{minutes} min") } else { format!("{}:{:02} h", minutes / 60, minutes % 60) }
}

/// What a source says now, and in how long it is asked again.
pub async fn read(ctx: &ToolContext, of: &str) -> Result<(Tile, Duration), String> {
    let (now, label) = (Local::now().naive_local(), label(of));
    let today = now.date();
    let again = Duration::from_secs(every(of));
    if let Some((what, arg)) = of.split_once(':') {
        return Ok((opened(ctx, what, arg, now).await?, again));
    }
    let school = |days: i64| ctx.pim.school_tasks(today, today + Span::days(days));
    if source(of).is_some_and(|source| source.group == MOVES) {
        return Ok((Tile { scene: of.into(), ..Tile::default() }, again));
    }
    let pc = || ctx.monitor.latest();
    let none = || Tile { label: label.clone(), empty: true, ..Tile::default() };
    let tile = match of {
        "clock" => Tile { clock: Some(Local::now().offset().local_minus_utc()), twelve: ctx.config.read(|c| c.interface.desk_clock_12h), ..Tile::default() },
        "date" => Tile { label: now.format("%A").to_string(), big: now.format("%-d").to_string(), after: now.format("%B").to_string(), line: format!("Week {}", today.iso_week().week()), ..Tile::default() },
        "month" => {
            let first = today.with_day(1).unwrap_or(today);
            let next = first + chrono::Months::new(1);
            let events = ctx.pim.calendar().events_between(first.and_time(Default::default()), next.and_time(Default::default()));
            let mut marked: Vec<u32> = events.iter().map(|e| e.start.date()).filter(|day| day.month() == first.month()).map(|day| day.day()).collect();
            marked.sort_unstable();
            marked.dedup();
            Tile { label: now.format("%B %Y").to_string(), month: Some((today, marked)), ..Tile::default() }
        }
        "year" => {
            let start = NaiveDate::from_ymd_opt(today.year(), 1, 1).unwrap_or(today);
            let whole = if today.leap_year() { 366.0 } else { 365.0 };
            let over = (now - start.and_time(Default::default())).num_minutes() as f32 / 1440.0 / whole;
            // (No year is over before it is.)
            let shown = (over * 1000.0).floor() / 10.0;
            let left = whole as i64 - i64::from(today.ordinal());
            Tile { big: if shown >= 99.0 { format!("{shown:.1} %") } else { format!("{:.0} %", shown.floor()) }, line: format!("{left} {} left of {}", if left == 1 { "day" } else { "days" }, today.year()), ..percent(&label, over * 100.0) }
        }
        "daypart" => {
            let over = now.num_seconds_from_midnight() as f32 / 864.0;
            Tile { line: format!("{} left", hours(f64::from(1440 - now.hour() * 60 - now.minute()))), ..percent(&label, over) }
        }
        "sun" => {
            let (up, down) = crate::location_engine::home_sun(today).ok_or("no place is known")?;
            let long = (down - up).num_minutes();
            Tile { label, sun: Some([up, down].map(|at| at.num_seconds_from_midnight() as f32 / 86_400.0)), line: format!("{} h {} min of daylight", long / 60, long % 60), ..Tile::default() }
        }
        "moon" => {
            let (name, lit, age, full) = crate::kit_quick::moon_now();
            let ahead = (full - today).num_days();
            Tile { label, big: capital(name), moon: Some(age), line: format!("{lit} % lit · full {}", if ahead <= 0 { "today".into() } else { format!("in {ahead} {}", if ahead == 1 { "day" } else { "days" }) }), ..Tile::default() }
        }
        "timers" => {
            let now = crate::widgets::now_ms();
            let mut running: Vec<_> = ctx.widgets.widgets().iter().filter_map(|w| Some(crate::tiles::Row { until: Some(now + crate::widgets::timer_state(&w.kind, now)?.1.filter(|left| *left > 0)?), ..row(w.title.clone(), "") })).collect();
            running.sort_by_key(|r| r.until);
            running.truncate(4);
            // (The same moment to the second: a timer that runs is no change.)
            running.iter_mut().for_each(|r| r.until = r.until.map(|at| (at + 500) / 1000 * 1000));
            Tile { label, empty: running.is_empty(), rows: running, ..Tile::default() }
        }
        "stopwatch" => {
            let kept = crate::kit::get("widget_watch", "it").unwrap_or_default();
            let (began, ran) = (kept["began"].as_i64(), kept["ran"].as_i64().unwrap_or(0));
            Tile { label, big: crate::widget_face::left_until(ran), since: began.map(|at| at - ran), keys: vec![key(if began.is_some() { "stop" } else { "start" }, "watch:go"), key("reset", "watch:reset")], ..Tile::default() }
        }
        "dice" => {
            let lies = crate::kit::get("widget_dice", "it").and_then(|v| v.as_u64()).unwrap_or(6);
            Tile { icon: die(lies), big: lies.to_string(), keys: vec![key("roll", "dice:roll")], ..Tile::default() }
        }
        "volume" => {
            let (level, muted) = crate::audio_mixer::master_state().await?;
            let line = if muted { "Muted".into() } else { String::new() };
            Tile { line, keys: vec![key("less", "volume:-5"), key("more", "volume:5")], ..percent(&label, level * 100.0) }
        }
        "coin" => Tile { label, big: if crate::kit::get("widget_coin", "it").is_some_and(|v| v == 1) { "Tails" } else { "Heads" }.into(), keys: vec![key("flip", "coin:flip")], ..Tile::default() },
        "calculator" => {
            let sum = crate::kit::get("widget_sum", "it").and_then(|v| v.as_str().map(str::to_string)).filter(|sum| !sum.is_empty());
            let keys = ["C", "(", ")", "÷", "7", "8", "9", "×", "4", "5", "6", "-", "1", "2", "3", "+", "0", ".", "DEL", "="];
            Tile { big: sum.unwrap_or_else(|| "0".into()), keys: keys.map(|face| key(face, format!("sum:{face}"))).to_vec(), ..Tile::default() }
        }
        "alarm" => {
            let mut next: Vec<(NaiveDateTime, String)> = ctx.stark.features.alarm.list().into_iter().filter(|a| a.date != crate::smart_alarm_ahead::NEVER).map(|a| (a.date.and_time(a.shifted.unwrap_or(a.wake)), a.label)).filter(|(at, _)| *at > now).collect();
            next.sort();
            match next.into_iter().next() {
                Some((at, what)) => Tile { label, big: at.format("%H:%M").to_string(), after: day_name(at.date(), today), line: what, ..Tile::default() },
                None => Tile { label, line: "No alarm is set".into(), ..Tile::default() },
            }
        }
        "weather" | "temperature" | "rain" | "days" | "wind" | "humidity" | "uv" => of_the_sky(of, label, sky(ctx, "").await?, now),
        "air" | "pollen" => {
            let fix = ctx.stark.location.current(ctx).await?;
            let url = format!("https://air-quality-api.open-meteo.com/v1/air-quality?latitude={:.2}&longitude={:.2}&current=european_aqi,pm2_5,pm10,ozone,nitrogen_dioxide,alder_pollen,birch_pollen,grass_pollen,mugwort_pollen,ragweed_pollen&timezone=auto", fix.lat, fix.lon);
            of_the_air(of, label, &fetched(&url, Duration::from_secs(1700)).await?["current"])?
        }
        "day" => {
            let mut next: Vec<(NaiveDateTime, String)> = ctx.pim.calendar().events_between(now, now + Span::hours(40)).into_iter().filter(|e| !e.all_day && e.start > now).map(|e| (e.start, crate::english::in_english(&e.title))).collect();
            if let Ok(Some((subject, start, room))) = next_lesson(ctx, now).await {
                next.push((start, if room.is_empty() { subject } else { format!("{subject} · {room}") }));
            }
            crate::tiles::day_tile(next, now)
        }
        "lesson" => match next_lesson(ctx, now).await? {
            Some((subject, start, room)) => Tile { label, until: Some(ms(start)), big: subject, after: room, line: format!("{} at {}", capital(&day_name(start.date(), today)), start.format("%H:%M")), ..Tile::default() },
            None => Tile { label, line: "No lesson ahead".into(), ..Tile::default() },
        },
        "timetable" | "schoolout" => {
            use crate::webuntis_client::LessonStatus;
            let mut all = ctx.pim.lessons(today, today + Span::days(4)).await?;
            all.sort_by_key(|l| (l.date, l.start));
            // (Once today's are over: the next day there is school.)
            let day = all.iter().filter(|l| l.status != LessonStatus::Cancelled && l.date.and_time(l.end) > now).map(|l| l.date).next();
            let Some(day) = day else { return Ok((Tile { label, line: "No school ahead".into(), ..Tile::default() }, again)) };
            if of == "schoolout" {
                let end = all.iter().filter(|l| l.date == day && l.status != LessonStatus::Cancelled).map(|l| l.date.and_time(l.end)).max().unwrap_or(now);
                Tile { label, until: Some(ms(end)), line: format!("{} at {}", capital(&day_name(day, today)), end.format("%H:%M")), ..Tile::default() }
            } else {
                let rows = all.iter().filter(|l| l.date == day).take(10).map(|l| {
                    let (from, to) = (l.date.and_time(l.start), l.date.and_time(l.end));
                    let gone = l.status == LessonStatus::Cancelled;
                    let what = if gone { format!("{} · cancelled", l.subject) } else if l.rooms.is_empty() { l.subject.clone() } else { format!("{} · {}", l.subject, l.rooms.join(", ")) };
                    crate::tiles::Row { lit: !gone && from <= now && now < to, ..row(l.start.format("%H:%M").to_string(), clip(&what, 32)) }
                });
                listed(&if day == today { label } else { format!("{label} · {}", day_name(day, today)) }, rows.collect(), "")
            }
        }
        "homework" | "exams" => {
            let mut all = school(if of == "exams" { 60 } else { 21 }).await?;
            all.retain(|t| (t.kind == "exam") == (of == "exams"));
            all.sort_by_key(|t| t.date);
            let rows = all.iter().take(6).map(|t| crate::tiles::Row { lit: (t.date - today).num_days() <= 1, ..row(day_name(t.date, today), clip(&if t.text.is_empty() { t.subject.clone() } else { format!("{} · {}", t.subject, t.text) }, 40)) }).collect();
            listed(&label, rows, if of == "exams" { "No exam ahead" } else { "Nothing to do" })
        }
        "holidays" => {
            let mut all = ctx.pim.holidays().await;
            all.sort_by_key(|h| h.from);
            match all.into_iter().find(|h| h.to >= today) {
                // (While they last: until school begins again.)
                Some(h) if h.from <= today => Tile { label: h.name, until: Some(ms((h.to + Span::days(1)).and_time(Default::default()))), line: "until school begins again".into(), ..Tile::default() },
                Some(h) => Tile { label: h.name, until: Some(ms(h.from.and_time(Default::default()))), line: format!("{} to {}", h.from.format("%-d %b"), h.to.format("%-d %b")), ..Tile::default() },
                None => return Err("no holidays are known".into()),
            }
        }
        "reminders" => {
            let mut all = ctx.reminders.list();
            all.sort_by_key(|r| r.due_ms);
            let rows = all.iter().filter(|r| r.due().naive_local() > now).take(5).map(|r| { let at = r.due().naive_local(); row(if at.date() == today { at.format("%H:%M").to_string() } else { day_name(at.date(), today) }, clip(&r.text, 36)) }).collect();
            listed(&label, rows, "None is set")
        }
        "birthdays" => {
            let next = |month: u32, day: u32| [today.year(), today.year() + 1].into_iter().filter_map(|y| NaiveDate::from_ymd_opt(y, month, day).or_else(|| NaiveDate::from_ymd_opt(y, 3, 1))).find(|d| *d >= today);
            let mut all: Vec<(NaiveDate, String, Option<i32>)> = crate::kit_notes::birthdays().into_iter().filter_map(|(name, day, month, year)| Some((next(month, day)?, name, year))).collect();
            all.sort();
            let rows = all.into_iter().take(5).map(|(day, name, year)| crate::tiles::Row { lit: day == today, ..row(day_name(day, today), year.map_or(capital(&name), |y| format!("{} · {}", capital(&name), day.year() - y))) }).collect();
            listed(&label, rows, "I know no birthdays yet")
        }
        "todo" | "shopping" => ticked(ctx, &label, if of == "todo" { "To-do list" } else { "Shopping list" }),
        "notes" => match crate::kit_notes::latest() {
            Some(text) => Tile { label, line: clip(&text, 260).into(), ..Tile::default() },
            None => Tile { label, line: "No note yet".into(), ..Tile::default() },
        },
        "habits" => {
            let rows = crate::habits::running(today).into_iter().take(6).map(|(name, streak, done)| crate::tiles::Row { done: Some(done), ..row(capital(&name), if streak > 1 { format!("{streak} days") } else { String::new() }) }).collect();
            listed(&label, rows, "No habit yet")
        }
        "mail" => {
            let (count, first) = ctx.pim.unread_mail(4, None).await?;
            let rows = first.iter().map(|m| row(clip(&m.subject, 44), "")).collect::<Vec<_>>();
            Tile { big: count.to_string(), after: "unread".into(), rows, ..number(&label, count as f32, String::new()) }
        }
        "whatsapp" => {
            let count = ctx.stark.whatsapp.unread_count();
            Tile { after: "unread".into(), ..number(&label, count as f32, count.to_string()) }
        }
        "music" => {
            let Some(p) = crate::music::now_playing().await.filter(|p| p.playing && !p.title.is_empty()) else { return Ok((none(), again)) };
            let cover = crate::tiles::cover_of(&p).await;
            Tile { label, picture: cover, line: p.title, rows: if p.artist.is_empty() { Vec::new() } else { vec![row(p.artist, "")] }, ..Tile::default() }
        }
        "player" => {
            let Some(p) = crate::music::now_playing().await.filter(|p| !p.title.is_empty()) else { return Ok((none(), again)) };
            Tile { keys: vec![key("previous", "music:previous"), key(if p.playing { "pause" } else { "play" }, "music:toggle"), key("next", "music:next")], ..Tile::default() }
        }
        // (He listens for them while one stands there: `gui::HudApp::frame`.)
        "lyrics" => {
            let Some(song) = crate::music_lyrics::timed().filter(|s| s.running) else { return Ok((none(), again)) };
            let line = song.lyrics.as_ref().and_then(|l| crate::music_lyrics::line_at(&l.lines, song.position + 0.4)).unwrap_or("…").to_string();
            Tile { label: clip(&song.title, 40).into(), line, large: true, ..Tile::default() }
        }
        "sound" => Tile { sound: true, empty: !crate::music::is_playing().await, ..Tile::default() },
        "songs" | "topsongs" => {
            let rows: Vec<_> = if of == "songs" { crate::music_memory::last_heard(6) } else { crate::music_memory::most_heard(6) }.into_iter().map(|(left, right)| row(clip(&left, 34), clip(&right, 20))).collect();
            listed(&label, rows, "Nothing heard yet")
        }
        "pc" => crate::tiles::pc_tile(&pc()),
        "cpu" => percent(&label, pc().cpu_usage_pct),
        "gpu" => {
            let gpu = pc().gpu.ok_or("no graphics card tells its load")?;
            Tile { after: gpu.temperature_c.map(|c| format!("{c:.0}°")).unwrap_or_default(), ..percent(&label, gpu.utilization_pct.ok_or("the graphics card does not tell its load")?) }
        }
        "ram" => {
            let t = pc();
            Tile { line: format!("{:.1} of {:.0} GB", t.ram_used_gb, t.ram_total_gb), ..percent(&label, t.ram_usage_pct) }
        }
        "vram" => {
            let gpu = pc().gpu.ok_or("no graphics card tells its memory")?;
            let (used, total) = (gpu.vram_used_mb.ok_or("its memory is not told")? as f32, gpu.vram_total_mb.filter(|t| *t > 0).ok_or("its memory is not told")? as f32);
            Tile { line: format!("{:.1} of {:.0} GB", used / 1024.0, total / 1024.0), ..percent(&label, used / total * 100.0) }
        }
        "cores" => {
            let t = pc();
            Tile { label, big: format!("{:.0} %", t.cpu_usage_pct), course: t.cpu_per_core, within: Some([0.0, 100.0]), ..Tile::default() }
        }
        "cputemp" | "gputemp" => {
            let t = pc();
            crate::telemetry::want_cpu_temperature();
            let c = if of == "cputemp" { t.cpu_temp_c } else { t.gpu.and_then(|g| g.temperature_c) }.ok_or("no sensor tells it")?;
            Tile { within: Some([25.0, 95.0]), ..number(&label, c, format!("{c:.0}°")) }
        }
        "disk" => {
            let rows = pc().disks.iter().take(5).map(|d| crate::tiles::Row { share: Some((d.used_pct / 100.0).clamp(0.0, 1.0)), ..row(clip(if d.label.is_empty() { &d.mount } else { &d.label }, 20), format!("{:.0} GB free", d.free_gb)) }).collect();
            listed(&label, rows, "")
        }
        "net" => {
            let t = pc();
            let fast = |kb: f32| if kb >= 1000.0 { format!("{:.1} MB/s", kb / 1024.0) } else { format!("{kb:.0} KB/s") };
            Tile { after: format!("up {}", fast(t.net_up_kbps)), ..number(&label, t.net_down_kbps, fast(t.net_down_kbps)) }
        }
        "uptime" => {
            let secs = pc().uptime_secs;
            number(&label, secs as f32 / 3600.0, if secs >= 86_400 { format!("{} d {} h", secs / 86_400, secs / 3600 % 24) } else { hours(secs as f64 / 60.0) })
        }
        "processes" => {
            let all = tokio::task::spawn_blocking(crate::diagnostics::top_processes).await.map_err(|e| e.to_string())?;
            listed(&label, all.iter().take(5).map(|p| row(clip(&p.name, 22), format!("{:.0} % · {:.1} GB", p.cpu_pct, p.memory_mb / 1024.0))).collect(), "")
        }
        "batteries" => {
            let rows = tokio::task::spawn_blocking(crate::batteries::levels).await.map_err(|e| e.to_string())?.into_iter().take(5).map(|(name, percent, charging)| crate::tiles::Row { share: Some(f32::from(percent) / 100.0), ..row(clip(&name, 24), format!("{percent} %{}", if charging { " · charging" } else { "" })) }).collect();
            listed(&label, rows, "No battery tells its level")
        }
        "screentime" => {
            let (apps, _) = ctx.stark.features.bench.screen.today();
            let all: u64 = apps.iter().map(|(_, secs)| secs).sum();
            Tile { big: hours(all as f64 / 60.0), ..listed(&label, apps.iter().take(4).filter(|(_, secs)| *secs >= 60).map(|(app, secs)| row(clip(app, 22), hours(*secs as f64 / 60.0))).collect(), "") }
        }
        "played" | "playweek" => {
            // (The hours after midnight belong to the evening before, as he keeps them.)
            let today = crate::music_memory::his_day(Local::now());
            let mut days: Vec<(NaiveDate, String, f64)> = crate::kit::list("playtime").iter().filter_map(|(key, minutes, _)| { let (day, title) = key.split_once('|')?; Some((day.parse().ok()?, title.to_string(), minutes.as_f64()?)) }).collect();
            if let Some((title, long)) = crate::vram_guard::game_now() {
                days.push((today, title, long.as_secs_f64() / 60.0));
            }
            if of == "playweek" {
                let week: Vec<NaiveDate> = (0..7).rev().map(|n| today - Span::days(n)).collect();
                let each: Vec<f32> = week.iter().map(|day| days.iter().filter(|(at, ..)| at == day).map(|(.., m)| *m as f32 / 60.0).sum()).collect();
                Tile { big: hours(each.iter().map(|h| f64::from(*h) * 60.0).sum()), course: each, under: week.iter().map(|d| d.format("%a").to_string()).collect(), ..Tile { label, ..Tile::default() } }
            } else {
                let mut games: Vec<(String, f64)> = Vec::new();
                for (_, title, minutes) in days.into_iter().filter(|(at, ..)| *at == today) {
                    match games.iter_mut().find(|(name, _)| *name == title) {
                        Some((_, all)) => *all += minutes,
                        None => games.push((title, minutes)),
                    }
                }
                games.retain(|(_, minutes)| *minutes >= 1.0);
                games.sort_by(|a, b| b.1.total_cmp(&a.1));
                let all: f64 = games.iter().map(|(_, m)| m).sum();
                Tile { big: if games.is_empty() { String::new() } else { hours(all) }, ..listed(&label, games.iter().take(4).map(|(name, m)| row(clip(name, 22), hours(*m))).collect(), "No game today") }
            }
        }
        "chess" => {
            let mut all: Vec<Value> = crate::kit::list("chess_result").into_iter().map(|(_, v, _)| v).collect();
            all.sort_by_key(|v| -v["at"].as_i64().unwrap_or(0));
            let won = all.iter().filter(|v| v["how"] == "won").count();
            let rows = all.iter().take(4).map(|v| row(clip(v["against"].as_str().or(v["name"].as_str()).unwrap_or("Me"), 18), v["how"].as_str().unwrap_or("").to_string())).collect::<Vec<_>>();
            Tile { big: if all.is_empty() { String::new() } else { won.to_string() }, after: if all.is_empty() { String::new() } else { format!("of {} won", all.len()) }, ..listed(&label, rows, "No game yet") }
        }
        "freegames" => listed(&label, crate::kit_games::epic_free_now().await?.into_iter().take(5).map(|name| row(clip(&name, 44), "")).collect(), "None at the moment"),
        "call" => match crate::discord_rpc::call(&ctx.pim.config().vault().clone()).await? {
            Some((name, people)) => listed(&clip(&name, 30), people.into_iter().take(8).map(|who| row(clip(&who, 30), "")).collect(), "You are alone there"),
            None => Tile { label, line: "You are in no call".into(), ..Tile::default() },
        },
        "news" => listed(&label, crate::news::top(ctx, 5).await?.into_iter().map(|title| row(clip(&title, 90), "")).collect(), "None came"),
        "trains" | "buses" => {
            let (stop, all) = crate::transit::next_here(of == "buses").await?;
            let tz = crate::transit::local_offset();
            let rows = all.into_iter().take(6).map(|d| {
                let late = d.delay_min();
                let at = d.planned.with_timezone(&tz).format("%H:%M");
                row(clip(format!("{}  {}", d.line, d.headsign).trim(), 34), if d.cancelled { "cancelled".into() } else if late > 0 { format!("{at} +{late}") } else { at.to_string() })
            });
            listed(clip(&stop, 40), rows.collect(), "Nothing leaves soon")
        }
        "bundesliga" => {
            let year = if today.month() >= 7 { today.year() } else { today.year() - 1 };
            let table = fetched(&format!("https://api.openligadb.de/getbltable/bl1/{year}"), Duration::from_secs(1500)).await?;
            let rows = table.as_array().into_iter().flatten().take(6).enumerate().map(|(n, team)| row(format!("{}  {}", n + 1, clip(team["shortName"].as_str().filter(|s| !s.is_empty()).or(team["teamName"].as_str()).unwrap_or(""), 22)), team["points"].to_string())).collect();
            listed(&label, rows, "")
        }
        "launch" => {
            let told = fetched("https://ll.thespacedevs.com/2.3.0/launches/upcoming/?limit=3&mode=list", Duration::from_secs(3500)).await?;
            let next = told["results"].as_array().into_iter().flatten().find_map(|l| {
                let at = chrono::DateTime::parse_from_rfc3339(l["net"].as_str()?).ok()?;
                (at > Local::now()).then(|| (at.timestamp_millis(), l["name"].as_str().unwrap_or("").to_string()))
            });
            let (at, name) = next.ok_or("no launch is announced")?;
            Tile { label, until: Some(at), line: clip(&name.replace(" | ", ": "), 70).into(), ..Tile::default() }
        }
        "quakes" => {
            let told = fetched("https://earthquake.usgs.gov/earthquakes/feed/v1.0/summary/4.5_day.geojson", Duration::from_secs(800)).await?;
            let rows = told["features"].as_array().into_iter().flatten().take(5).filter_map(|f| { let p = &f["properties"]; Some(row(clip(p["place"].as_str()?.rsplit(" of ").next()?, 34), format!("{:.1}", p["mag"].as_f64()?))) }).collect();
            listed(&label, rows, "None above 4.5 today")
        }
        "print" => match tokio::task::spawn_blocking(crate::printer_link::progress).await.map_err(|e| e.to_string())? {
            Some((share, line)) => Tile { line, ..percent(&label, share as f32) },
            None => none(),
        },
        other => return Err(format!("there is no source '{other}'")),
    };
    Ok((tile, again))
}

fn key(face: &str, does: impl Into<String>) -> crate::tiles::Key {
    crate::tiles::Key { face: face.into(), does: does.into() }
}

/// One of his lists, to be ticked off.
fn ticked(ctx: &ToolContext, label: &str, title: &str) -> Tile {
    let found = ctx.widgets.widgets().into_iter().find_map(|w| match &w.kind {
        crate::widgets::WidgetKind::Checklist { items } if w.title.eq_ignore_ascii_case(title) => Some((w.id.clone(), items.clone())),
        _ => None,
    });
    let Some((id, items)) = found.filter(|(_, items)| !items.is_empty()) else { return Tile { label: label.into(), line: "Nothing on it".into(), ..Tile::default() } };
    // (What is still open stands first.)
    let mut rows: Vec<_> = items.iter().enumerate().map(|(n, item)| crate::tiles::Row { done: Some(item.done), does: format!("tick:{id}:{n}"), ..row(clip(&item.text, 60), "") }).collect();
    rows.sort_by_key(|r| r.done);
    rows.truncate(10);
    Tile { label: label.into(), rows, ..Tile::default() }
}

fn of_the_sky(of: &str, label: String, (current, hours): Sky, now: NaiveDateTime) -> Tile {
    // (The hour he is in stands first.)
    let ahead: Vec<&crate::location_engine::HourWeather> = hours.iter().filter(|h| h.time + Span::hours(1) > now).collect();
    let every = |step: usize, count: usize| ahead.iter().step_by(step).take(count).map(|h| h.time.format("%H").to_string()).collect::<Vec<_>>();
    match of {
        "temperature" => {
            let course: Vec<f32> = ahead.iter().take(24).map(|h| h.temperature as f32).collect();
            let (low, high) = course.iter().fold((f32::MAX, f32::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
            Tile { after: format!("{low:.0}° to {high:.0}°"), course, under: every(6, 4), ..number(&label, current.temperature as f32, format!("{:.0}°", current.temperature)) }
        }
        "rain" => {
            let course: Vec<f32> = ahead.iter().take(12).map(|h| h.precip_probability as f32).collect();
            let first = ahead.iter().take(12).find(|h| h.precip_probability >= 50.0);
            let line = match first {
                Some(h) if h.time <= now => "Rain now or soon".to_string(),
                Some(h) => format!("Rain from {}", h.time.format("%H:%M")),
                None => "Dry for twelve hours".into(),
            };
            Tile { label, line, course, under: every(1, 12), within: Some([0.0, 100.0]), ..Tile::default() }
        }
        "days" => {
            let mut days: Vec<(NaiveDate, f64, f64, f64)> = Vec::new();
            for h in &hours {
                let day = h.time.date();
                match days.iter_mut().find(|(at, ..)| *at == day) {
                    Some((_, low, high, rain)) => (*low, *high, *rain) = (low.min(h.temperature), high.max(h.temperature), rain.max(if (6..=22).contains(&h.time.hour()) { h.precip_probability } else { 0.0 })),
                    None => days.push((day, h.temperature, h.temperature, 0.0)),
                }
            }
            days.retain(|(day, ..)| *day >= now.date());
            let name = |day: NaiveDate| if day == now.date() { "Today".to_string() } else { day.format("%A").to_string() };
            listed(&label, days.into_iter().take(6).map(|(day, low, high, rain)| row(name(day), format!("{}{low:.0}° / {high:.0}°", if rain >= 30.0 { format!("rain {rain:.0} % · ") } else { String::new() }))).collect(), "")
        }
        "wind" => Tile { after: format!("gusts {:.0}", current.gusts_kmh), ..number(&label, current.wind_kmh as f32, format!("{:.0} km/h", current.wind_kmh)) },
        "humidity" => percent(&label, current.humidity as f32),
        "uv" => {
            let most = hours.iter().filter(|h| h.time.date() == now.date()).map(|h| h.uv).fold(0.0, f64::max);
            let at = ahead.first().map_or(0.0, |h| h.uv);
            let says = match most { m if m < 3.0 => "low today", m if m < 6.0 => "moderate today", m if m < 8.0 => "high today", _ => "very high today" };
            Tile { after: format!("up to {most:.0}"), line: says.into(), ..number(&label, at as f32, format!("{at:.0}")) }
        }
        _ => crate::tiles::weather_tile(&current, &hours, now),
    }
}

fn of_the_air(of: &str, label: String, v: &Value) -> Result<Tile, String> {
    if of == "pollen" {
        let level = |grains: f64| match grains { g if g < 1.0 => "none", g if g < 10.0 => "low", g if g < 50.0 => "moderate", g if g < 200.0 => "high", _ => "very high" };
        let rows: Vec<_> = [("Alder", "alder_pollen"), ("Birch", "birch_pollen"), ("Grass", "grass_pollen"), ("Mugwort", "mugwort_pollen"), ("Ragweed", "ragweed_pollen")].iter().filter_map(|(name, key)| Some(row(*name, level(v[*key].as_f64()?)))).collect();
        return if rows.is_empty() { Err("no pollen is measured here".into()) } else { Ok(listed(&label, rows, "")) };
    }
    let index = v["european_aqi"].as_f64().ok_or("the air is not told")?;
    let says = match index { i if i <= 20.0 => "good", i if i <= 40.0 => "fair", i if i <= 60.0 => "moderate", i if i <= 80.0 => "poor", i if i <= 100.0 => "very poor", _ => "extremely poor" };
    let fine = v["pm2_5"].as_f64().map(|pm| format!("fine dust {pm:.0} µg/m³")).unwrap_or_default();
    Ok(Tile { after: says.into(), line: fine, within: Some([0.0, 100.0]), ..number(&label, index as f32, format!("{index:.0}")) })
}

/// A source with a word of Sir's.
async fn opened(ctx: &ToolContext, what: &str, of: &str, now: NaiveDateTime) -> Result<Tile, String> {
    let label = label(&format!("{what}:{of}"));
    Ok(match what {
        "price" => {
            let told = crate::prices::course(of).await?;
            let since = told.course.first().filter(|first| **first > 0.0).map(|first| (told.price / f64::from(*first) - 1.0) * 100.0);
            let way = |by: f64| if by >= 0.0 { format!("+{by:.1} %") } else { format!("\u{2212}{:.1} %", by.abs()) };
            Tile { after: told.today.map(way).unwrap_or_default(), line: since.map(|by| format!("{} in a month", way(by))).unwrap_or_default(), course: told.course, ..number(&told.name, told.price as f32, told.said) }
        }
        "world" => {
            let (name, ahead) = crate::earth::clock_at(of).await?;
            Tile { label: name, clock: Some(ahead), twelve: ctx.config.read(|c| c.interface.desk_clock_12h), ..Tile::default() }
        }
        "since" => {
            let day: NaiveDate = of.split('|').next().and_then(|day| day.parse().ok()).ok_or("no such day is known")?;
            let days = (now.date() - day).num_days();
            Tile { after: if days == 1 { "day" } else { "days" }.into(), line: format!("since {}", day.format("%-d %B %Y")), ..number(&label, days as f32, days.to_string()) }
        }
        "until" => {
            let at = moment(of, now).ok_or("no such day is known")?;
            Tile { label, until: Some(ms(at)), line: if at.time() == Default::default() { at.format("%A, %-d %B").to_string() } else { at.format("%A at %H:%M").to_string() }, ..Tile::default() }
        }
        "weather" => {
            let sky = sky(ctx, of).await?;
            // (By the clock of that place.)
            let there = sky.0.time;
            Tile { label, ..of_the_sky("weather", String::new(), sky, there) }
        }
        "text" => Tile { line: clip(of, 400).into(), large: of.chars().count() < 60, ..Tile::default() },
        "counter" => {
            let count = crate::kit::get("widget_count", of).and_then(|v| v.as_i64()).unwrap_or(0);
            let goal = of.split_once('|').and_then(|(_, goal)| goal.parse::<i64>().ok()).filter(|goal| *goal > 0);
            let keys = vec![key("less", format!("count:-1:{of}")), key("more", format!("count:1:{of}"))];
            Tile { label, big: count.to_string(), after: goal.map(|goal| format!("of {goal}")).unwrap_or_default(), share: goal.map(|goal| (count as f32 / goal as f32).clamp(0.0, 1.0)), value: Some(count as f32), keys, ..Tile::default() }
        }
        "keys" => Tile { keys: of.split('|').map(|order| key(&capital(order), format!("order:{order}"))).collect(), ..Tile::default() },
        "list" => {
            let gone: Vec<usize> = crate::kit::get("widget_list", of).and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
            Tile { rows: of.split('|').take(12).enumerate().map(|(n, item)| crate::tiles::Row { done: Some(gone.contains(&n)), does: format!("own:{n}:{of}"), ..row(capital(item), "") }).collect(), ..Tile::default() }
        }
        "minecraft" => {
            let told = crate::minecraft_doctor::server_status(of).await?;
            let players = &told["players"];
            let names: Vec<_> = players["sample"].as_array().into_iter().flatten().filter_map(|p| p["name"].as_str()).take(6).map(|name| row(clip(name, 24), "")).collect();
            Tile { label, big: format!("{} of {}", players["online"].as_i64().unwrap_or(0), players["max"].as_i64().unwrap_or(0)), after: "online".into(), line: of.into(), rows: names, ..Tile::default() }
        }
        "dice" => {
            let lie: Vec<u64> = crate::kit::get("widget_dice", of).and_then(|v| serde_json::from_value(v).ok()).unwrap_or_else(|| vec![6; of.parse().unwrap_or(2)]);
            Tile { icon: dice(&lie), big: lie.iter().sum::<u64>().to_string(), keys: vec![key("roll", format!("dice:{of}"))], ..Tile::default() }
        }
        "picture" if of.starts_with("my ") => {
            let (of, nth) = (of.to_string(), now.and_utc().timestamp() / 60);
            let found = tokio::task::spawn_blocking(move || {
                let mut all = if of == "my last screenshot" { crate::image_viewer::latest_screenshots(1) } else { crate::image_viewer::his_pictures() };
                let words: Vec<&str> = of["my ".len()..].trim_end_matches("pictures").split_whitespace().filter(|_| of != "my last screenshot").collect();
                all.retain(|file| words.iter().all(|word| file.to_string_lossy().to_lowercase().contains(word.trim_end_matches('s'))));
                let one = all.len().checked_sub(1).map(|_| nth.rem_euclid(all.len() as i64) as usize).map(|n| all.swap_remove(n))?;
                let id = stamped(&of, (&one, std::fs::metadata(&one).ok()?.modified().ok()));
                if picture(&id).is_none() {
                    keep_picture(&id, crate::image_viewer::decode(&std::fs::read(&one).ok()?, 720)?);
                }
                Some(id)
            });
            match found.await.ok().flatten() {
                Some(picture) => Tile { picture, ..Tile::default() },
                None => Tile { label, line: "There is none yet".into(), empty: true, ..Tile::default() },
            }
        }
        "picture" => {
            let hour = now.and_utc().timestamp() / 3600;
            let all = crate::image_viewer::photos(of).await;
            let picked = all.get(hour.rem_euclid(all.len().max(1) as i64) as usize).ok_or("no picture of it was found")?;
            if crate::image_viewer::is_unsafe(&picked.title) || crate::image_viewer::is_unsafe(of) {
                return Err("no fitting picture was found".into());
            }
            let id = stamped(of, &picked.thumb);
            if picture(&id).is_none() {
                let crate::image_viewer::Fetched::Bytes { bytes, .. } = crate::image_viewer::fetch(&picked.thumb, true, None).await? else { return Err("its picture did not come".into()) };
                let picture = tokio::task::spawn_blocking(move || crate::image_viewer::decode(&bytes, 720)).await.ok().flatten().ok_or("its picture could not be read")?;
                keep_picture(&id, picture);
            }
            Tile { picture: id, credit: clip(&picked.creator, 40).into(), ..Tile::default() }
        }
        _ => crate::tiles::asked(ctx, what, of).await?,
    })
}

/// Several dice as they lie, side by side in the box of one.
pub(crate) fn dice(lie: &[u64]) -> Vec<Vec<[f32; 2]>> {
    let row = (lie.len() as f32).sqrt().ceil().max(1.0);
    let place = |n: usize| [n as f32 % row, (n as f32 / row).floor()].map(|at| at * 24.0 / row);
    lie.iter().enumerate().flat_map(|(n, lies)| die(*lies).into_iter().map(move |way| way.into_iter().map(|[x, y]| [place(n)[0] + x / row, place(n)[1] + y / row]).collect())).collect()
}

/// A die as it lies, in the box of 24 by 24 every sign is drawn in.
pub(crate) fn die(lies: u64) -> Vec<Vec<[f32; 2]>> {
    let mut lines = vec![vec![[5.0, 2.0], [19.0, 2.0], [22.0, 5.0], [22.0, 19.0], [19.0, 22.0], [5.0, 22.0], [2.0, 19.0], [2.0, 5.0], [5.0, 2.0]]];
    let spots: &[[f32; 2]] = match lies {
        1 => &[[12.0, 12.0]],
        2 => &[[7.0, 17.0], [17.0, 7.0]],
        3 => &[[7.0, 17.0], [12.0, 12.0], [17.0, 7.0]],
        4 => &[[7.0, 7.0], [17.0, 7.0], [7.0, 17.0], [17.0, 17.0]],
        5 => &[[7.0, 7.0], [17.0, 7.0], [12.0, 12.0], [7.0, 17.0], [17.0, 17.0]],
        _ => &[[7.0, 6.5], [17.0, 6.5], [7.0, 12.0], [17.0, 12.0], [7.0, 17.5], [17.0, 17.5]],
    };
    lines.extend(spots.iter().map(|[x, y]| (0..=8).map(|n| { let turn = n as f32 / 8.0 * std::f32::consts::TAU; [x + 1.2 * turn.cos(), y + 1.2 * turn.sin()] }).collect()));
    lines
}

/// What the calculator shows after a key: a sum is worked out at "=", and a figure after it begins anew.
fn reckoned(sum: &str, face: &str) -> String {
    let (done, wrong) = (sum.starts_with('='), sum == "?");
    let sum = if wrong { "" } else { sum.trim_start_matches('=') };
    match face {
        "C" => String::new(),
        "DEL" => sum.chars().take(sum.chars().count().saturating_sub(1)).collect(),
        "=" => match crate::calc::evaluate(&sum.replace('÷', "/").replace('×', "*")) {
            _ if sum.is_empty() => String::new(),
            Ok(value) if value.is_finite() => format!("={}", crate::calc::format_number(value).replace(',', "")),
            _ => "?".into(),
        },
        face if done && face.chars().all(|c| c.is_ascii_digit() || c == '.' || c == '(') => face.into(),
        face if sum.chars().count() < 40 => format!("{sum}{face}"),
        _ => sum.into(),
    }
}

/// Something behind a key or a box of a widget was pressed. (Only what stands there: the window gives what `read` wrote.)
pub async fn pressed(ctx: &ToolContext, does: &str) {
    let (what, rest) = does.split_once(':').unwrap_or((does, ""));
    match what {
        "music" => {
            let _ = ctx.music.control(&json!({ "action": match rest { "next" => "next", "previous" => "previous", _ => "toggle" } })).await;
        }
        "tick" => {
            if let Some((id, n)) = rest.rsplit_once(':') {
                ctx.widgets.toggle_item(id, n.parse().unwrap_or(usize::MAX));
            }
        }
        "count" => {
            if let Some((by, of)) = rest.split_once(':') {
                let now = crate::kit::get("widget_count", of).and_then(|v| v.as_i64()).unwrap_or(0) + by.parse::<i64>().unwrap_or(0);
                let _ = crate::kit::put("widget_count", of, &json!(now));
            }
        }
        "own" => {
            if let Some((n, of)) = rest.split_once(':').and_then(|(n, of)| Some((n.parse::<usize>().ok()?, of))) {
                let mut gone: Vec<usize> = crate::kit::get("widget_list", of).and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
                match gone.iter().position(|g| *g == n) {
                    Some(at) => drop(gone.remove(at)),
                    None => gone.push(n),
                }
                let _ = crate::kit::put("widget_list", of, &json!(gone));
            }
        }
        "watch" => {
            let (now, kept) = (Local::now().timestamp_millis(), crate::kit::get("widget_watch", "it").unwrap_or_default());
            let (began, ran) = (kept["began"].as_i64(), kept["ran"].as_i64().unwrap_or(0));
            let new = match (rest, began) {
                ("reset", _) => json!({}),
                (_, Some(began)) => json!({ "ran": ran + now - began }),
                _ => json!({ "began": now, "ran": ran }),
            };
            let _ = crate::kit::put("widget_watch", "it", &new);
        }
        "dice" | "coin" => {
            let mut chance = [0u8; 12];
            let _ = ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut chance);
            let lie: Vec<u16> = chance.chunks(2).map(|two| u16::from_le_bytes([two[0], two[1]])).collect();
            let _ = match rest.parse::<usize>() {
                Ok(many) => crate::kit::put("widget_dice", rest, &json!(lie.iter().take(many).map(|n| n % 6 + 1).collect::<Vec<_>>())),
                Err(_) if what == "dice" => crate::kit::put("widget_dice", "it", &json!(lie[0] % 6 + 1)),
                Err(_) => crate::kit::put("widget_coin", "it", &json!(lie[0] % 2)),
            };
        }
        "volume" => {
            if let Err(e) = crate::audio_mixer::change_master_volume(rest.parse().unwrap_or(0.0)).await {
                tracing::warn!("[WIDGETS] The volume stayed as it was: {e}");
            }
        }
        "sum" => {
            let sum = crate::kit::get("widget_sum", "it").and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default();
            let _ = crate::kit::put("widget_sum", "it", &json!(reckoned(&sum, rest)));
        }
        "order" => crate::gui::ask(rest),
        _ => {}
    }
}
