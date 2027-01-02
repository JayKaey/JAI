//! What stands on the app's own pages, and what a touch on it does: plain data, made from what the PC said, which `screens.rs`
//! draws with Apple's own lists. Nothing here knows of a phone, so all of it is tried without one.

use crate::alarms::{spoken, Timer, ALARMS};
use serde_json::{json, Value};
use std::collections::HashMap;

/// A page of the app's own.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Id {
    More,
    /// His day: school, what is due, the calendar.
    Today,
    /// A photo and a question about it.
    Show,
    /// Between which two languages he interprets.
    Interpret,
    /// The dish that is being cooked, step by step.
    Cook,
    Settings,
    /// One group of his settings ("LOOK").
    His(String),
    Colours,
    Lists,
    Where,
    Devices,
    Password,
    Send,
    /// The Control key's page: one of its parts at a time.
    Control,
    /// What runs on the PC, and its notices.
    Runs,
    Notices,
    /// A channel of the TV's gets its number.
    Channel,
    /// Logged out: a name and a password, or an account asked for with the key on Sir's screen.
    Gate,
    Join,
    Scan,
    Workout,
    /// His alarms, and the timers of this device; one of the alarms, or a new one; and what they ring with.
    Alarms,
    Alarm,
    Tones,
}

/// The parts of the Control page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Part {
    #[default]
    Music,
    Windows,
    Tv,
    Pc,
    Widgets,
}

impl Part {
    const ALL: [(Part, &'static str); 5] = [(Part::Music, "Music"), (Part::Windows, "Windows"), (Part::Tv, "TV"), (Part::Pc, "PC"), (Part::Widgets, "Widgets")];
}

/// The parts of the TV's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Side {
    #[default]
    Remote,
    Apps,
    Show,
}

/// What a touch does.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Opens(Id),
    /// Logs in, asks for an account, or takes its key: by the page it stands on (`enters`).
    Enters,
    /// The camera reads a code, or a page of text.
    Code,
    Paper,
    /// The sets that stand in the page's fields are kept (with the workout of the calendar they belong to), or the rest begins.
    Lifts(Option<String>),
    Rests,
    /// Says that to him, on the Talk page.
    Asks(&'static str),
    /// Begins a sentence there, for Sir to go on with.
    Fills(&'static str),
    /// Tells the PC something; what it holds under `anew` is read again then.
    Posts { path: &'static str, body: Value, anew: &'static str },
    Theme(String),
    /// An order of his, carried out where it is touched: what he says of it stands there for a moment.
    Orders(String),
    /// … made of what stands in a field of the page.
    OrdersWith { before: &'static str, field: &'static str, behind: &'static str },
    /// The PC itself: "lock", "sleep", "wake", or a protocol by its name.
    Pc(&'static str, String),
    /// What plays on this device itself, without asking him: a key of its player ("pause"), or something of Sir's by its name and link.
    Music { cmd: &'static str, name: String, uri: String },
    /// A window of his, here.
    Window(String, String),
    /// Over the line that stands to the PC (`/api/touch`): a key of the TV's remote, and the like.
    Tv(Value),
    /// … with what stands in a field of the page.
    TvWrites,
    TvNames,
    Shows(Part),
    Turns(Side),
    /// The TV's figures in place of its arrows, or back.
    Figures,
    /// What the PC plays, on this device.
    Listens(bool),
    /// He is to get his app onto the TV (with what Samsung's page showed, where that is wanted).
    TvApp,
    /// A page of somebody else's, in the phone's browser.
    Link(String),
    /// Asked first: what of, and what the key that does it is called.
    Sure { of: String, key: &'static str, then: Box<Act> },
    Photo,
    /// A photo of which the PC gets the text alone.
    Words,
    /// The camera, for a photo he is asked this about ("": what stands in the page's own line).
    Looks(&'static str),
    /// He interprets between these two, hands-free; or ("", "") no longer.
    Interprets(&'static str, &'static str),
    File,
    LogsOut,
    /// The timers in place of the alarms, or back.
    Clocks(bool),
    /// That alarm is looked at ("": a new one), kept as its page shows it, or gone.
    Alarm(String),
    /// It rings so long before the first thing of a day, or at an hour of its own again.
    Adapts(bool),
    KeepsAlarm,
    NoAlarm,
    /// What becomes of a timer, by its name on the clock; and a new one of so many seconds (0: as the wheels stand).
    Timer(&'static str, String),
    Starts(u32),
    /// They ring with that from now on (and it is heard at once); or with a file of Sir's.
    Tone(String),
    OwnTone,
    /// The phone rings with it in ten seconds, as it will in the morning.
    Tries,
    /// The one that rings just now is stopped, or sleeps on (true).
    Quiet(bool),
}

/// What a switch, a slider, a choice or a field sets.
#[derive(Clone, Debug, PartialEq)]
pub enum Sets {
    /// A row of his settings, by its name.
    His(String),
    Aloud,
    /// What the PC plays, on this device.
    Listens,
    /// A field of the page itself: what stands in it is used once its key is touched.
    Here(&'static str),
    /// An alarm on the list is switched on or off; something of the one that is looked at; and whether they ring on this device.
    Alarm(String),
    Of(&'static str),
    RingsHere,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    /// `icon`: one of Apple's drawings; `colour`: its own, where it shows one; `on`: it leads on (an arrow), is the chosen one (a tick).
    Key { icon: &'static str, colour: Option<String>, name: String, more: String, on: Mark, act: Act },
    /// The one thing a page is for: across its whole width.
    Main { name: String, act: Act },
    Fact { name: String, is: String },
    Switch { icon: &'static str, name: String, more: String, on: bool, sets: Sets },
    Size { name: String, more: String, at: f64, least: f64, most: f64, sets: Sets },
    /// (What it is kept as, what it is called.)
    Choice { name: String, more: String, at: String, all: Vec<(String, String)>, sets: Sets },
    Field { name: String, more: String, text: String, hidden: bool, sets: Sets },
    /// A line to be read from where one stands, a large one from across the kitchen.
    Reads { line: String, large: bool },
    /// A line that only says something.
    Says(String),
    /// What plays: its cover (by its title), how far it is, and how long it is (s).
    Song { title: String, artist: String, at: f64, long: f64, plays: bool },
    /// Keys beside one another.
    Keys(Vec<Key>),
    /// One of a few parts of the page.
    Parts { all: Vec<(String, Act)>, at: usize },
    /// The TV's arrows about its OK.
    Pad,
    Figures(Vec<(String, String)>),
    /// How something went: its name, how it is now, every step of it, and when it began and was last seen.
    Went { name: String, is: String, all: Vec<f64>, from: String, to: String },
    /// A widget: its name (a touch: the studio), and where it stands.
    Tile { name: String, act: Option<Act>, tv: (bool, Act), pc: (bool, Act) },
    /// An alarm on the list: its hour, what it is and when, and whether it is on.
    Alarm { key: String, time: String, more: String, on: bool },
    /// The wheels for an hour of the day ("06:45"), those for a span of time (s), and those for how long before something (min).
    Hour(String),
    Span(u32),
    Before(u32),
    /// The days of the week it comes back on, the Monday first.
    Days([bool; 7]),
    /// A timer that runs.
    Timer(Timer),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Key {
    /// One of Apple's drawings, or nothing: then its name stands there.
    pub icon: &'static str,
    pub name: String,
    pub act: Act,
    /// The one that matters most in its row.
    pub large: bool,
    /// Held, it goes on by itself.
    pub again: bool,
}

/// A word between two keys.
pub const WORD: Act = Act::Opens(Id::More);

#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    None,
    Leads,
    Chosen,
    /// Not done yet, or done.
    Tick(bool),
    /// It can be closed, by a key of its own.
    Closes(String),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Group {
    pub title: String,
    pub rows: Vec<Row>,
    pub note: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    pub title: String,
    pub groups: Vec<Group>,
}

/// What the app knows: what each address of the PC answered last, and what the app knows itself.
#[derive(Default)]
pub struct Know {
    pub said: HashMap<String, Value>,
    /// "iPhone" or "iPad", and as the PC's routes call it.
    pub device: String,
    pub at: String,
    /// The app's own version, and until when its signature holds (s since 1970).
    pub version: String,
    pub until: i64,
    pub aloud: bool,
    /// The theme picked on this device ("": as on the PC).
    pub theme: String,
    /// Where the device is, as the PC is told.
    pub place: Value,
    /// How much of him is on the device: this many bytes of that many.
    pub along: (u64, u64),
    /// Which part of the Control page is looked at, and of the TV's; its figures in place of its arrows.
    pub part: Part,
    pub side: Side,
    pub figures: bool,
    /// What the TV said of itself, over the line; whether that line stands.
    pub tv: Value,
    pub wired: bool,
    /// It was told to go on, or off, and takes its time.
    pub turns: Option<bool>,
    /// What the PC plays sounds on this device.
    pub listens: bool,
    /// The phone itself plays something.
    pub own: bool,
    /// What a page says after something was done.
    pub note: String,
    /// An account was asked for: its key is awaited.
    pub asked: bool,
    /// The moment it is (ms since 1970), and the day where the device is ("2027-01-01").
    pub now: i64,
    pub today: String,
    /// How a moment is written where the device is ("Fri 8 Jan, 11:41").
    pub day: Option<fn(i64) -> String>,
    /// The timers are looked at, not the alarms; those that run, the wheels for a new one (s), and the file it rings with.
    pub timing: bool,
    pub timers: Vec<Timer>,
    /// One of them, or an alarm, rings just now.
    pub ringing: bool,
    pub span: u32,
    pub timer_sound: String,
    /// The alarm that is looked at, as it stands on its page.
    pub alarm: Value,
    /// Whether the device lets him ring ("yes", "no", "ask", "never"; "": not known yet), and whether Sir wants it to.
    pub rings: String,
    pub here: bool,
    /// What they can ring with: whose it is, its name, its file.
    pub tones: Vec<(String, String, String)>,
}

const STATE: &str = "/api/state";
const SETTINGS: &str = "/api/settings";
const TODAY: &str = "/api/today";
const COOKING: &str = "/api/cooking";
const THEMES: &str = "/api/themes";
const PHONES: &str = "/api/phones";
const TV_APP: &str = "/api/tv/app";

impl Know {
    fn of(&self, path: &str) -> &Value {
        self.said.get(path).unwrap_or(&Value::Null)
    }
    fn state(&self) -> &Value {
        self.of(STATE)
    }
    fn app(&self) -> &Value {
        self.of(&self.app_path())
    }
    fn app_path(&self) -> String {
        format!("/api/phone/app?at={}", self.at)
    }
    /// He runs in the app itself: nothing here reaches the PC.
    pub fn alone(&self) -> bool {
        self.state()["inside"] == true
    }
    pub fn guest(&self) -> bool {
        self.state()["role"] == "guest"
    }
    fn when(&self, at: i64) -> String {
        self.day.map(|day| day(at)).unwrap_or_default()
    }
    /// What Sir changed here shows before the PC says it again.
    pub fn sets(&mut self, name: &str, to: &Value) {
        let Some(rows) = self.said.get_mut(SETTINGS).and_then(|all| all["rows"].as_array_mut()) else { return };
        let Some(row) = rows.iter_mut().find(|row| row["name"] == name) else { return };
        match row["kind"].as_str().unwrap_or("") {
            "size" => row["value"][0] = to.clone(),
            "pick" => row["value"]["at"] = to.clone(),
            "keys" => row["value"].as_array_mut().into_iter().flatten().for_each(|key| key[1] = json!(key[0] == *to)),
            _ => row["value"] = to.clone(),
        }
    }

    /// An item of a list is ticked, or no longer: it stands there at once, and the PC is told.
    pub fn ticks(&mut self, of: &Value) {
        let Some(lists) = self.said.get_mut(STATE).and_then(|all| all["lists"].as_array_mut()) else { return };
        let item = lists.iter_mut().find(|list| list["id"] == of["id"]).and_then(|list| list["items"].get_mut(of["index"].as_u64()? as usize));
        item.into_iter().for_each(|item| item["done"] = json!(item["done"] != true));
    }
}

/// What a page is made from, each with how often it is asked again while the page is looked at (s; 0: once).
pub fn sources(id: &Id, know: &Know) -> Vec<(String, u64)> {
    let pc = !know.alone();
    let mut all = vec![(STATE.to_string(), 3)];
    match id {
        // (The pages below it open full: what they show is there before they are touched.)
        Id::More if pc && !know.guest() => all.extend([SETTINGS.into(), THEMES.into(), PHONES.into(), know.app_path()].into_iter().filter(|path| know.of(path).is_null()).map(|path: String| (path, 0))),
        // (The page of one, too: what the next days begin with may only just be read.)
        Id::Alarms | Id::Alarm => all.push((ALARMS.into(), 5)),
        Id::Today => all.push((TODAY.into(), 60)),
        // (He may be told "next step" aloud as well.)
        Id::Cook => all.push((COOKING.into(), 3)),
        Id::Settings if pc && !know.guest() => {
            // (While the PC puts a new version here it says how far it is.)
            all.push((know.app_path(), if know.app()["doing"].is_string() { 2 } else { 0 }));
            all.push((SETTINGS.into(), 0));
        }
        Id::His(_) => all.push((SETTINGS.into(), 0)),
        Id::Colours => all.push((THEMES.into(), 0)),
        Id::Devices => all.push((PHONES.into(), 0)),
        // (While he is put onto the TV it says how far that is.)
        Id::Control if pc && know.part == Part::Tv && know.side == Side::Show => all.push((TV_APP.into(), if know.of(TV_APP)["doing"].is_string() { 2 } else { 6 })),
        _ => {}
    }
    all
}

fn leads(icon: &'static str, name: &str, act: Act) -> Row {
    Row::Key { icon, colour: None, name: name.into(), more: String::new(), on: Mark::Leads, act }
}

fn key(icon: &'static str, name: &str, act: Act) -> Key {
    Key { icon, name: name.into(), act, large: false, again: false }
}

fn orders(icon: &'static str, name: &str, what: &str) -> Row {
    does(icon, name, Act::Orders(what.into()))
}

fn does(icon: &'static str, name: &str, act: Act) -> Row {
    Row::Key { icon, colour: None, name: name.into(), more: String::new(), on: Mark::None, act }
}

fn leaves() -> Act {
    Act::Sure { of: "Log out here?".into(), key: "Log out", then: Box::new(Act::LogsOut) }
}

fn group(title: &str, rows: Vec<Row>, note: &str) -> Group {
    Group { title: title.into(), rows, note: note.into() }
}

/// "STARK GOLD" → "Stark gold"; what is no shouting stays.
fn plainly(name: &str) -> String {
    if name.chars().any(char::is_lowercase) {
        return name.into();
    }
    let mut letters = name.chars();
    letters.next().map(|first| first.to_string() + &letters.as_str().to_lowercase()).unwrap_or_default()
}

/// The keys of the bar, and what stands on them: without the PC nothing of it can be touched, and a guest has only himself.
pub fn keys(know: &Know) -> Vec<(&'static str, &'static str)> {
    let (pc, sir) = (!know.alone(), !know.guest());
    [("talk", "Talk"), ("touch", "Touch"), ("control", "Control"), ("alarm", "Alarm"), ("more", "More")].into_iter().filter(|(key, _)| match *key {
        "touch" => sir && pc,
        "control" | "alarm" => sir,
        _ => true,
    }).collect()
}

/// What goes to the PC for whoever logs in, asks for an account or brings its key: where to, and what (or what is wrong with it).
pub fn enters(id: &Id, know: &Know, typed: impl Fn(&str) -> String) -> Result<(&'static str, Value), String> {
    let (joins, name) = (*id == Id::Join, typed("name").trim().to_string());
    let long = |what: &str, is: &str| if (3..=20).contains(&is.chars().count()) { Ok(()) } else { Err(format!("{what} has 3 to 20 characters.")) };
    long("A name", &name)?;
    if joins && know.asked {
        let key: String = typed("key").chars().filter(char::is_ascii_digit).collect();
        return Ok(("/api/signup/finish", json!({ "name": name, "key": key, "page": true })));
    }
    let password = typed(if joins { "new" } else { "password" });
    long("A password", &password)?;
    Ok(if joins { ("/api/signup", json!({ "name": name, "password": password })) } else { ("/api/login", json!({ "name": name, "password": password, "page": true })) })
}

/// The sets as they were typed, for the PC (or what is wrong with them). A comma is a point here.
pub fn lifted(typed: impl Fn(&str) -> String, uid: Option<&str>) -> Result<Value, String> {
    let number = |name: &str| typed(name).trim().replace(',', ".").parse::<f64>().ok().filter(|n| n.is_finite() && *n >= 0.0);
    let exercise = typed("exercise").trim().to_string();
    if exercise.is_empty() {
        return Err("Which exercise was it?".into());
    }
    let (Some(sets), Some(reps), Some(weight)) = (number("sets").filter(|n| *n >= 1.0), number("reps").filter(|n| *n >= 1.0), number("weight")) else { return Err("Sets, reps and weight are numbers.".into()) };
    Ok(json!({ "action": "log", "exercise": exercise, "sets": sets as u64, "reps": reps as u64, "weight_kg": weight, "calendar_uid": uid }))
}

impl Know {
    /// When the rest is over (ms since 1970; None: there is none).
    pub fn state_of_rest(&self) -> Option<i64> {
        self.state()["workout"]["rest"]["deadline_unix_ms"].as_i64().filter(|until| *until > 0)
    }
}

/// How long the rest goes on yet (s; None: there is none).
pub fn rests(know: &Know) -> Option<i64> {
    know.state_of_rest().map(|until| (until - know.now + 999).div_euclid(1000).max(0))
}

/// A field of the page itself: used once its key is touched.
fn field(name: &str, here: &'static str, is: &str, hidden: bool) -> Row {
    Row::Field { name: name.into(), more: String::new(), text: is.into(), hidden, sets: Sets::Here(here) }
}

fn workout(know: &Know) -> Vec<Group> {
    let all = &know.state()["workout"];
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    let each = |name: &str| all[name].as_array().into_iter().flatten();
    let uid = each("scheduled").find(|one| one["date"] == know.today.as_str()).and_then(|one| one["uid"].as_str()).map(str::to_string);
    let rest = match rests(know) {
        Some(left) => vec![Row::Fact { name: "Rest".into(), is: if left > 0 { format!("{}:{:02}", left / 60, left % 60) } else { "Over".into() } }, does("stop.circle", "Stop it", Act::Posts { path: "/api/workout", body: json!({ "action": "cancel_rest" }), anew: STATE })],
        None => vec![field("Seconds", "secs", "90", false), does("timer", "Start the rest", Act::Rests)],
    };
    let mut best: Vec<Row> = (each("records"))
        .map(|record| {
            let name = text(&record["exercise"]);
            let steps: Vec<&Value> = each("progression").filter(|step| step["exercise"] == name.as_str()).collect();
            let day = |step: Option<&&Value>| step.map(|step| text(&step["date"]).chars().take(10).collect()).unwrap_or_default();
            Row::Went { is: format!("{:.1} kg", record["estimated_1rm"].as_f64().unwrap_or(0.0)), all: steps.iter().filter_map(|step| step["estimated_1rm"].as_f64()).collect(), from: day(steps.first()), to: day(steps.last()), name }
        })
        .collect();
    let under = if best.is_empty() { "" } else { "The most he reckons you lift once." };
    if best.is_empty() {
        best.push(Row::Says("Your strength stands here from your first sets on.".into()));
    }
    let mut coming: Vec<Row> = each("scheduled").map(|one| Row::Fact { name: text(&one["title"]), is: text(&one["date"]) }).collect();
    if coming.is_empty() {
        coming.push(Row::Says("None in the calendar.".into()));
    }
    vec![
        group("Your sets", vec![field("Exercise", "exercise", "", false), field("Sets", "sets", "3", false), field("Reps", "reps", "10", false), field("Weight, kg", "weight", "20", false)], ""),
        group("", vec![Row::Main { name: "Save the sets".into(), act: Act::Lifts(uid) }], &know.note),
        group("Rest", rest, ""),
        group("Your best", best, under),
        group("Coming up", coming, ""),
        group("He counts along", vec![does("figure.strengthtraining.functional", "Squats", Act::Asks("Count my squats")), does("figure.core.training", "Push-ups", Act::Asks("Count my push-ups")), does("figure.jumprope", "Jumping jacks", Act::Asks("Count my jumping jacks"))], "In front of the PC's webcam."),
    ]
}

/// His day, as the PC tells it: a group for each part that holds something.
fn today(day: &Value) -> Vec<Group> {
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    let each = |of: &Value| of.as_array().cloned().unwrap_or_default();
    if day.is_null() {
        return vec![group("", vec![Row::Says("One moment.".into())], "")];
    }
    let mut groups = vec![group("", vec![Row::Fact { name: text(&day["day"]), is: text(&day["weather"]) }], "")];
    let lessons = each(&day["school"]["lessons"]);
    if !lessons.is_empty() {
        let free = lessons.iter().all(|l| l["off"] == true);
        let rows = lessons.iter().map(|l| {
            let is = match (l["off"] == true, l["changed"] == true, text(&l["room"])) {
                (true, ..) => "cancelled".to_string(),
                (_, true, room) => format!("{room}{}changed", if room.is_empty() { "" } else { ", " }),
                (.., room) => room,
            };
            let now = if l["now"] == true { " (now)" } else { "" };
            Row::Fact { name: format!("{}–{}  {}{now}", text(&l["from"]), text(&l["to"]), text(&l["what"])), is }
        });
        groups.push(group(&format!("School {}", text(&day["school"]["day"])), rows.collect(), if free { "All of it is cancelled." } else { "" }));
    }
    let (exams, work): (Vec<Value>, Vec<Value>) = each(&day["due"]).into_iter().partition(|d| d["exam"] == true);
    if !exams.is_empty() {
        groups.push(group("Exams", exams.iter().map(|d| Row::Fact { name: text(&d["subject"]), is: text(&d["when"]) }).collect(), ""));
    }
    if !work.is_empty() {
        let rows = work.iter().map(|d| Row::Key {
            icon: "", colour: None, name: format!("{}: {}", text(&d["subject"]), text(&d["text"])), more: text(&d["when"]), on: Mark::Tick(false),
            act: Act::Posts { path: TODAY, body: json!({ "id": d["id"], "done": true }), anew: TODAY },
        });
        groups.push(group("Homework", rows.collect(), "Touch what you have done."));
    }
    for (title, of) in [("Calendar", &day["events"]), ("Reminders", &day["reminders"])] {
        let rows: Vec<Row> = each(of).iter().map(|e| Row::Fact { name: text(&e["what"]), is: text(&e["when"]) }).collect();
        if !rows.is_empty() {
            groups.push(group(title, rows, ""));
        }
    }
    if groups.len() == 1 {
        groups.push(group("", vec![Row::Says("Nothing stands for today.".into())], ""));
    }
    groups
}

/// The dish that is being cooked: the step he is at, the keys to go on, and what it needs; or which it shall be.
fn cook(know: &Know) -> Vec<Group> {
    let now = know.of(COOKING);
    let list = |name: &str| now[name].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect::<Vec<_>>();
    let Some(dish) = now["dish"].as_str() else {
        let under = if know.note.is_empty() { "He finds a recipe, says what it needs and goes through it with you, as fast as you do." } else { &know.note };
        return vec![group("What shall it be?", vec![field("Dish", "dish", "", false), does("fork.knife", "Find a recipe", Act::OrdersWith { before: "Let's cook ", field: "dish", behind: "" })], under)];
    };
    let (steps, at) = (list("steps"), now["at"].as_u64().unwrap_or(0) as usize);
    let goes = |action: &str| Act::Posts { path: COOKING, body: json!({ "action": action }), anew: COOKING };
    let on = if at == 0 { "First step" } else if at >= steps.len() { "Done" } else { "Next step" };
    let step = at.checked_sub(1).and_then(|k| steps.get(k)).cloned().unwrap_or_else(|| format!("{} steps. Have ready what stands below.", steps.len()));
    let mut here = vec![Row::Reads { line: step, large: true }];
    if let Some(time) = now["timer"].as_str() {
        here.push(does("timer", &format!("Set a timer for {time}"), Act::Orders(format!("Set a timer for {time}"))));
    }
    let title = if at == 0 { dish.to_string() } else { format!("{dish}: step {at} of {}", steps.len()) };
    let mut groups = vec![
        group(&title, here, ""),
        group("", vec![Row::Main { name: on.into(), act: goes("next") }], ""),
        group("What it needs", list("needs").into_iter().map(|line| Row::Reads { line, large: false }).collect(), &format!("From {}.", now["from"].as_str().unwrap_or("the web"))),
        group("", vec![does("stop.circle", "Put the recipe away", goes("stop"))], ""),
    ];
    if at > 1 {
        groups.insert(2, group("", vec![does("arrow.backward", "Back a step", goes("back"))], ""));
    }
    groups
}

pub fn page(id: &Id, know: &Know) -> Page {
    let (pc, sir) = (!know.alone(), !know.guest());
    let s = know.state();
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    let (title, groups) = match id {
        Id::More => {
            let mut ask = vec![does("cloud.sun", "Weather here", Act::Asks("How's the weather where I am?"))];
            if sir {
                ask.push(does("motorcycle", "Good weather to ride?", Act::Asks("How is the weather for riding my motorcycle right now and later today?")));
                if pc {
                    ask.push(does("road.lanes.curved.right", "Plan a ride of two hours", Act::Asks("Plan me a ride of two hours")));
                }
                ask.push(does("graduationcap", "When to leave for school", Act::Asks("When do I need to leave for school tomorrow?")));
                ask.push(does("parkingsign.circle", "Remember where I parked", Act::Asks("Remember where I parked")));
                ask.push(does("figure.walk", "Where did I park?", Act::Asks("Where did I park?")));
                ask.push(does("eurosign.circle", "Who owes me money?", Act::Asks("Who owes me money?")));
            }
            if sir && pc {
                let unread = s["whatsapp_unread"].as_u64().filter(|n| *n > 0).map(|n| format!("{n} on WhatsApp")).unwrap_or_default();
                ask.push(Row::Key { icon: "envelope", colour: None, name: "New messages".into(), more: unread, on: Mark::None, act: Act::Asks("Check all my messages") });
                ask.push(does("clock", "What I missed", Act::Asks("What did I miss?")));
            }
            if sir {
                ask.push(does("checklist", "What to do next", Act::Asks("What should I do next?")));
                ask.push(does("square.and.pencil", "Write a note", Act::Fills("Note: ")));
            }
            let answers = s["auto_responder"].as_str().filter(|_| sir).map(|who| format!("He is answering your messages: {who}.")).unwrap_or_default();
            let mut his = Vec::new();
            if sir && pc {
                his.push(leads("square.and.arrow.up", "Send something to it", Act::Opens(Id::Send)));
            }
            if sir {
                his.push(leads("checklist", "Lists", Act::Opens(Id::Lists)));
            }
            let mut here = Vec::new();
            if sir {
                if pc {
                    here.push(leads("camera", "Show him something", Act::Opens(Id::Show)));
                    here.push(leads("character.bubble", "Interpreter", Act::Opens(Id::Interpret)));
                    here.push(leads("fork.knife", "Cook along", Act::Opens(Id::Cook)));
                    here.push(leads("rectangle.on.rectangle.angled", "Make flashcards", Act::Fills("Make flashcards about ")));
                    here.push(does("questionmark.bubble", "Quiz me on my flashcards", Act::Asks("Quiz me on my flashcards")));
                    here.push(does("globe.europe.africa", "Guess the place", Act::Asks("Let's play guess the place")));
                }
                here.push(leads("viewfinder", "Scan a code or a page", Act::Opens(Id::Scan)));
                here.push(leads("dumbbell", "Workout", Act::Opens(Id::Workout)));
            }
            here.push(leads("location", "Where I am", Act::Opens(Id::Where)));
            let note = match (sir, s["paused"].as_str()) {
                (true, _) => String::new(),
                (false, Some(until)) => format!("Sir has paused your access until {until}."),
                (false, None) => format!("Signed in as {}. J.A.I. answers what Sir allows you.", text(&s["name"])),
            };
            ("More", vec![
                group("", if sir { vec![leads("calendar", "Today", Act::Opens(Id::Today)), leads("gearshape", "Settings", Act::Opens(Id::Settings))] } else { vec![leads("gearshape", "Settings", Act::Opens(Id::Settings))] }, ""),
                group("Ask him", ask, &answers),
                group(if pc { "Your PC" } else { "" }, his, ""),
                group(&format!("This {}", know.device), here, &note),
            ])
        }
        Id::Settings => {
            let app = know.app();
            let is = if know.version.is_empty() { text(&app["app"]) } else { know.version.clone() };
            let mut versions = vec![Row::Fact { name: if pc { "J.A.I. on the PC".into() } else { format!("J.A.I. on this {}", know.device) }, is: text(&s["version"]) }];
            versions.push(Row::Fact { name: "This app".into(), is: is.clone() });
            let until = know.until.max(app["until"].as_i64().unwrap_or(0));
            if sir && until > 0 {
                versions.push(Row::Fact { name: "Signed until".into(), is: know.when(until) });
            }
            let (doing, newest) = (app["doing"].as_str().filter(|doing| !doing.is_empty()), text(&app["newest"]));
            let (mut note, mut renews) = (String::new(), Vec::new());
            if sir {
                note = match doing {
                    Some(doing) => format!("{doing}. The app closes by itself at the end: open it again then."),
                    None if !text(&app["why"]).is_empty() => text(&app["why"]),
                    None if !pc => "Your PC renews it as soon as it is there again.".into(),
                    None if app["app"].is_string() => "Your PC renews and updates it by itself, at home, while it is closed.".into(),
                    None => String::new(),
                };
                if app["app"].is_string() && doing.is_none() {
                    let name = if !newest.is_empty() && newest != is { format!("Update to {newest} now") } else { "Renew it now".into() };
                    renews.push(Row::Main { name, act: Act::Posts { path: "/api/phone/app", body: json!({ "at": know.at }), anew: "/api/phone/app" } });
                }
            }
            let mut here = vec![Row::Switch { icon: "speaker.wave.2", name: "Read answers aloud".into(), more: String::new(), on: know.aloud, sets: Sets::Aloud }];
            here.push(leads("paintpalette", "Colours", Act::Opens(Id::Colours)));
            if sir && pc {
                here.push(leads("lock", "Logged-in devices", Act::Opens(Id::Devices)));
            }
            if !sir {
                here.push(does("rectangle.portrait.and.arrow.right", "Log out", leaves()));
            }
            let along = match know.along {
                (_, 0) => String::new(),
                (have, all) if have >= all => format!("He answers on this {} without the PC too.", know.device),
                (have, all) => format!("Without the PC: {} % of him is here. The rest comes over the Wi-Fi at home.", 100 * have / all),
            };
            // (What the PC says of the app stands under its key, where there is one.)
            let (above, below) = if renews.is_empty() { (note.as_str(), "") } else { ("", note.as_str()) };
            let mut groups = vec![group("Versions", versions, above), group("", renews, below), group(&format!("This {}", know.device), here, if sir { &along } else { "" })];
            if sir && pc {
                let mut of: Vec<&str> = Vec::new();
                for row in know.of(SETTINGS)["rows"].as_array().into_iter().flatten() {
                    let name = row["group"].as_str().unwrap_or("");
                    if !of.contains(&name) {
                        of.push(name);
                    }
                }
                let icon = |of: &str| match of {
                    "LOOK" => "sparkles",
                    "SCREENS" => "display",
                    "VOICE" => "waveform",
                    "PRESENCE" => "person.wave.2",
                    "NOTICES" => "bell",
                    _ => "wrench.and.screwdriver",
                };
                groups.push(group("J.A.I.", of.iter().map(|name| leads(icon(name), &plainly(name), Act::Opens(Id::His(name.to_string())))).collect(), ""));
            }
            ("Settings", groups)
        }
        Id::His(of) => {
            let rows = know.of(SETTINGS)["rows"].as_array().into_iter().flatten().filter(|row| row["group"] == of.as_str()).filter_map(his_row).collect();
            return Page { title: plainly(of), groups: vec![group("", rows, "")] };
        }
        Id::Colours => {
            // (Its light, and the deep one behind it: two themes may share the first.)
            let both = |of: &Value| Some(format!("{} {}", of["accent"].as_str()?, of["deep"].as_str().or(of["accent"].as_str())?));
            let key = |id: &str, name: &str, colour: Option<String>| Row::Key { icon: "largecircle.fill.circle", colour, name: name.into(), more: String::new(), on: if know.theme == id { Mark::Chosen } else { Mark::None }, act: Act::Theme(id.into()) };
            let mut rows = vec![key("", "As on the PC", both(&s["core"]["colours"]))];
            rows.extend(know.of(THEMES)["themes"].as_array().into_iter().flatten().map(|t| key(t["id"].as_str().unwrap_or(""), &plainly(t["label"].as_str().unwrap_or("")), both(&t["colours"]))));
            ("Colours", vec![group("", rows, "")])
        }
        Id::Lists => {
            let groups: Vec<Group> = (s["lists"].as_array().into_iter().flatten())
                .map(|list| {
                    let rows = list["items"].as_array().into_iter().flatten().enumerate();
                    let rows = rows.map(|(index, item)| Row::Key { icon: "", colour: None, name: text(&item["text"]), more: String::new(), on: Mark::Tick(item["done"] == true), act: Act::Posts { path: "/api/list", body: json!({ "id": list["id"], "index": index }), anew: STATE } });
                    group(list["title"].as_str().unwrap_or("List"), rows.collect(), "")
                })
                .collect();
            ("Lists", if groups.is_empty() { vec![group("", vec![Row::Says("No lists yet.".into())], "")] } else { groups })
        }
        Id::Where => {
            let p = &know.place;
            let fact = |name: &str, is: Option<String>| Row::Fact { name: name.into(), is: is.unwrap_or_else(|| "–".into()) };
            let rows = vec![
                fact("Address", s["gps"]["address"].as_str().map(str::to_string)),
                fact("Position", p["latitude"].as_f64().zip(p["longitude"].as_f64()).map(|(a, b)| format!("{a:.5}, {b:.5}"))),
                fact("Accuracy", p["accuracy"].as_f64().map(|a| format!("±{a:.0} m"))),
                fact("Speed", p["speed"].as_f64().filter(|v| *v >= 0.0).map(|v| format!("{:.0} km/h", v * 3.6))),
                fact("Altitude", p["altitude"].as_f64().map(|a| format!("{a:.0} m"))),
            ];
            ("Where I am", vec![group("", rows, if p.is_null() { "Your position goes to your PC alone." } else { "" })])
        }
        Id::Devices => {
            let all = know.of(PHONES);
            let phones: Vec<&Value> = all["phones"].as_array().into_iter().flatten().collect();
            let rows = phones.iter().map(|p| {
                let here = p["here"] == true;
                let more = if here { format!("This {}", know.device) } else { format!("Last here on {}", know.when(p["seen"].as_i64().unwrap_or(0))) };
                let name = text(&p["label"]);
                let icon = if name.contains("iPad") || name.contains("tablet") { "ipad" } else if name.contains("Windows") || name.contains("Linux") || name.contains("Mac") { "desktopcomputer" } else { "iphone" };
                let out = || Act::Sure { of: format!("Log out {name}?"), key: "Log out", then: Box::new(Act::Posts { path: PHONES, body: json!({ "id": p["id"] }), anew: PHONES }) };
                Row::Key { icon, colour: None, more, on: Mark::None, act: if here { Act::Opens(Id::Devices) } else { out() }, name }
            });
            let mut groups = vec![group("", rows.collect(), if phones.len() > 1 { "Touch another device to log it out." } else { "" })];
            if phones.len() > 1 {
                let all = Act::Posts { path: PHONES, body: json!({ "id": "others" }), anew: PHONES };
                groups.push(group("", vec![Row::Main { name: "Log out all the others".into(), act: Act::Sure { of: "Log out every other device?".into(), key: "Log them out", then: Box::new(all) } }], ""));
            }
            let short = if all["short"] == true { "Your password is short. A longer one keeps strangers out better." } else { "" };
            groups.push(group("", vec![leads("key", "Change your password", Act::Opens(Id::Password)), does("rectangle.portrait.and.arrow.right", &format!("Log out on this {}", know.device), leaves())], short));
            ("Logged-in devices", groups)
        }
        Id::Password => {
            let field = |name: &str, here| Row::Field { name: name.into(), more: String::new(), text: String::new(), hidden: true, sets: Sets::Here(here) };
            let note = if know.note.is_empty() { "8 to 20 characters. All your other devices have to log in again." } else { &know.note };
            let rows = vec![field("Password now", "old"), field("New password", "new")];
            let change = Row::Main { name: "Change it".into(), act: Act::Posts { path: "/api/password", body: Value::Null, anew: PHONES } };
            ("Password", vec![group("", rows, note), group("", vec![change], "")])
        }
        Id::Control => return Page { title: "Control".into(), groups: control(know).into_iter().filter(|g| !g.rows.is_empty() || !g.note.is_empty()).collect() },
        Id::Runs => {
            let rows: Vec<Row> = (s["guardian"]["processes"].as_array().into_iter().flatten())
                .map(|p| Row::Fact { name: text(&p["name"]), is: format!("{:.1} %  ·  {} MB", p["cpu_percent"].as_f64().unwrap_or(0.0), p["memory_mb"].as_u64().unwrap_or(0)) })
                .collect();
            ("What runs on it", vec![group("", if rows.is_empty() { vec![Row::Says("Nothing stands out.".into())] } else { rows }, "")])
        }
        Id::Notices => {
            let all = s["guardian"]["notifications"].as_array().into_iter().flatten().rev().take(20);
            let rows: Vec<Row> = all.map(|n| Row::Key { icon: "", colour: None, name: text(&n["message"]), more: n["timestamp"].as_str().and_then(|t| t.get(11..16)).unwrap_or("").into(), on: Mark::None, act: WORD }).collect();
            ("Its notices", vec![group("", if rows.is_empty() { vec![Row::Says("No notices.".into())] } else { rows }, "")])
        }
        Id::Channel => {
            let field = |name: &str, here| Row::Field { name: name.into(), more: String::new(), text: String::new(), hidden: false, sets: Sets::Here(here) };
            ("A channel", vec![group("Its name, as ZDF or RTL", vec![field("ZDF, RTL, …", "name")], ""), group("Its number on your TV", vec![field("No.", "number")], "Without a number a channel that stands there is taken away."), group("", vec![Row::Main { name: "Keep it".into(), act: Act::TvNames }], "")])
        }
        Id::Gate | Id::Join => {
            let joins = *id == Id::Join;
            let second = if joins && know.asked { field("The key on Sir's screen", "key", "", false) } else { field("Password", if joins { "new" } else { "password" }, "", true) };
            let does = if !joins { "Log in" } else if know.asked { "Confirm" } else { "Ask Sir" };
            let mut groups = vec![group("", vec![field("Name", "name", "", false), second], &know.note), group("", vec![Row::Main { name: does.into(), act: Act::Enters }], &format!("This {} stays logged in.", know.device))];
            if !joins {
                groups.push(group("", vec![leads("person.badge.plus", "No account yet", Act::Opens(Id::Join))], ""));
            }
            (if joins { "New account" } else { "Log in" }, groups)
        }
        Id::Scan => {
            let mut rows = vec![does("qrcode.viewfinder", "A code", Act::Code)];
            if pc {
                rows.push(does("doc.viewfinder", "A page of text", Act::Paper));
            }
            ("Scan", vec![group("", rows, &know.note)])
        }
        Id::Today => ("Today", today(know.of(TODAY))),
        Id::Cook => ("Cook along", cook(know)),
        Id::Interpret => {
            let of = |mine: &'static str, theirs: &[&'static str]| theirs.iter().map(|one| does("character.bubble", one, Act::Interprets(mine, one))).collect();
            ("Interpreter", vec![
                group("", vec![does("stop.circle", "Stop interpreting", Act::Interprets("", ""))], &format!("Lay the {} between you and talk, both of you. He says everything in the other language.", know.device)),
                group("You speak German", of("German", &["English", "French", "Spanish", "Italian", "Dutch", "Portuguese"]), ""),
                group("You speak English", of("English", &["French", "Spanish", "Italian", "Dutch", "Portuguese"]), ""),
            ])
        }
        Id::Show => {
            let ask = [("questionmark.circle", "What is this?"), ("text.viewfinder", "What does it say?"), ("character.book.closed", "Translate it"), ("lightbulb", "Explain it"), ("function", "Solve it"), ("rectangle.on.rectangle.angled", "Make flashcards of it")];
            ("Show him something", vec![
                group("Point the camera at it", ask.map(|(icon, what)| does(icon, what, Act::Looks(what))).into(), "He answers on the Talk page. Ask on there: “and what colour is it?”"),
                group("Your own question", vec![field("About it", "ask", "", false), does("camera", "Take a photo", Act::Looks("")), does("photo", "Choose a photo", Act::Words)], ""),
            ])
        }
        Id::Workout => ("Workout", workout(know)),
        Id::Alarms => ("Alarm", alarms(know)),
        Id::Alarm => (if know.alarm["new"] == true { "New alarm" } else { "Alarm" }, alarm(know)),
        Id::Tones => ("Sound", tones(know)),
        Id::Send => {
            let rows = vec![field("Text or a link", "text", "", false)];
            let send = Row::Main { name: "Send it".into(), act: Act::Posts { path: "/api/airdrop", body: Value::Null, anew: "" } };
            ("Send to the PC", vec![group("Text or a link", rows, &know.note), group("", vec![send], ""), group("", vec![does("photo", "A photo", Act::Photo), does("text.viewfinder", "The text in a photo", Act::Words), does("folder", "A file", Act::File)], "")])
        }
    };
    Page { title: title.into(), groups: groups.into_iter().filter(|g| !g.rows.is_empty() || !g.note.is_empty()).collect() }
}

/// His alarms, or the timers of this device.
fn alarms(know: &Know) -> Vec<Group> {
    let parts = Row::Parts { all: vec![("Alarms".into(), Act::Clocks(false)), ("Timers".into(), Act::Clocks(true))], at: usize::from(know.timing) };
    let mut groups = vec![group("", vec![parts], "")];
    if know.ringing {
        let on = Row::Key { icon: "zzz", colour: None, name: "Snooze".into(), more: String::new(), on: Mark::None, act: Act::Quiet(true) };
        groups.splice(0..0, [group("", vec![Row::Main { name: "Stop".into(), act: Act::Quiet(false) }], ""), group("", vec![on], "")]);
    }
    match know.rings.as_str() {
        "no" => groups.push(group("", vec![Row::Says(format!("This {} doesn't let him ring yet.", know.device)), leads("bell.badge", "Allow alarms in Settings", Act::Link("app-settings:".into()))], "")),
        "never" => groups.push(group("", vec![Row::Says("He rings from iOS 26 on.".into())], "")),
        _ => {}
    }
    if know.timing {
        groups.extend(timers(know));
        return groups;
    }
    let all = know.of(ALARMS)["alarms"].as_array();
    // (One that goes by his day has an hour only where something is known that it rings before.)
    let hour = |a: &Value| Some(if before(a) > 0 && a["next"].is_null() { "--:--".into() } else { a["time"].as_str()?.to_string() });
    let mut rows: Vec<Row> = (all.into_iter().flatten()).filter_map(|a| Some(Row::Alarm { key: a["key"].as_str()?.into(), time: hour(a)?, more: about(a), on: a["on"] == true })).collect();
    let next = all.into_iter().flatten().filter(|a| a["on"] == true).filter_map(|a| a["at"].as_i64()).filter(|at| *at > know.now).min();
    // (To the minute: what is less is not worth a word.)
    let left = next.map(|at| spoken((at - know.now + 59_999) as u64 / 60_000 * 60_000));
    if rows.is_empty() {
        rows.push(Row::Says(if all.is_some() { "No alarm is set." } else { "One moment." }.into()));
    }
    groups.push(group("", rows, &left.map(|left| format!("The next one in {left}.")).unwrap_or_default()));
    groups.push(group("", vec![Row::Main { name: "New alarm".into(), act: Act::Alarm(String::new()) }], ""));
    let here = Row::Switch { icon: "", name: format!("They ring on this {}", know.device), more: "In silent mode and every Focus too, and while the app is closed.".into(), on: know.here, sets: Sets::RingsHere };
    groups.push(group("", vec![here], ""));
    groups
}

/// What stands under an alarm's hour: "School · Every weekday", or why it rings at another one the next time.
fn about(a: &Value) -> String {
    let text = |name: &str| a[name].as_str().unwrap_or("");
    if before(a) > 0 {
        let what = a["first"]["what"].as_str().map_or_else(|| counts(a).1.to_string(), |what| format!("{what}\u{a0}at\u{a0}{}", a["first"]["at"].as_str().unwrap_or("")));
        let (day, rule) = (if a["on"] == true { large(text("day")) } else { String::new() }, format!("{} before {what}", span(before(a))));
        return [text("label"), &day, &rule].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" · ");
    }
    if !text("why").is_empty() {
        return format!("{} at {}: {}", large(text("day")), text("next").get(11..16).unwrap_or(""), text("why"));
    }
    let when = if a["days"].as_array().is_some_and(|days| !days.is_empty()) { large(text("repeat")) } else if a["on"] == true { large(text("day")) } else { "Once".into() };
    let music = a["music"].as_str().map(|music| format!("with {music}, on the PC")).unwrap_or_default();
    [text("label"), &when, &music].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" · ")
}

fn large(words: &str) -> String {
    words.chars().next().map(|first| first.to_uppercase().to_string() + &words[first.len_utf8()..]).unwrap_or_default()
}

/// So many minutes before the first thing of a day it rings (0: at an hour of its own).
fn before(a: &Value) -> u32 {
    a["before"].as_u64().unwrap_or(0) as u32
}

/// "1 h 15 min".
fn span(minutes: u32) -> String {
    let (h, m) = (minutes / 60, minutes % 60);
    [(h, "h"), (m, "min")].iter().filter(|(n, _)| *n > 0).map(|(n, of)| format!("{n} {of}")).collect::<Vec<_>>().join(" ")
}

/// What an alarm can ring before: as it is kept, as it is called, and one of it.
const COUNTS: [(&str, &str, &str); 3] = [("lesson", "your first lesson", "a lesson"), ("date", "your first appointment", "an appointment"), ("any", "your first lesson or appointment", "a lesson or an appointment")];

fn counts(a: &Value) -> (&'static str, &'static str, &'static str) {
    COUNTS.into_iter().find(|(kind, ..)| a["counts"] == *kind).unwrap_or(COUNTS[0])
}

/// The days of school.
const WEEK: [u8; 5] = [0, 1, 2, 3, 4];

/// The alarm that is looked at rings so long before the first thing of a day from now on, or at an hour again. (What he had set of the
/// other way stands there when he goes back to it.)
pub fn adapts(a: &mut Value, on: bool) {
    if on == (before(a) > 0) {
        return;
    }
    if on {
        a["before"] = json!(a["was_before"].as_u64().unwrap_or(60));
        if a["days"].as_array().is_none_or(Vec::is_empty) {
            (a["days"], a["was_once"]) = (json!(WEEK), json!(true));
        }
    } else {
        (a["was_before"], a["before"]) = (a["before"].take(), json!(0));
        // (The days that were put there for him go again: one that was to ring once does.)
        if a["was_once"].take() == true && a["days"] == json!(WEEK) {
            a["days"] = json!([]);
        }
    }
}

/// When it rings on the next days as it stands now, by what the PC says they begin with.
fn ahead(know: &Know) -> Vec<Row> {
    let (a, days) = (&know.alarm, know.alarm["days"].as_array().filter(|days| !days.is_empty()));
    let all = know.of(ALARMS)["ahead"][counts(a).0].as_array();
    let row = |first: &Value| {
        let at = first["at"].as_str()?.get(11..16)?;
        let (h, m) = at.split_once(':')?;
        let (starts, lead) = (h.parse::<u32>().ok()? * 60 + m.parse::<u32>().ok()?, before(a));
        // (Before something just after midnight it rings the evening before.)
        let (rings, eve) = ((starts + 24 * 60 - lead) % (24 * 60), if lead > starts { ", the evening before" } else { "" });
        Some(Row::Fact { name: large(first["day"].as_str()?.trim_start_matches("on ")), is: format!("{:02}:{:02}{eve} · {} at {at}", rings / 60, rings % 60, first["what"].as_str()?) })
    };
    let rows: Vec<Row> = all.into_iter().flatten().filter(|first| days.is_none_or(|days| days.contains(&first["weekday"]))).filter_map(row).take(3).collect();
    let (none, till) = (counts(a).2.split_once(' ').map_or("", |(_, what)| what), know.of(ALARMS)["ahead"]["till"].as_str().filter(|_| counts(a).0 != "date"));
    match till {
        _ if !rows.is_empty() => rows,
        Some(till) => vec![Row::Says(format!("It has no {none} to ring before until {till}. He can't see your timetable after that yet, and looks again every few hours."))],
        None => vec![Row::Says(format!("He knows of no {none} in the next three weeks."))],
    }
}

/// One alarm, as Apple's own is set; or one that goes by his day.
fn alarm(know: &Know) -> Vec<Group> {
    let a = &know.alarm;
    let adaptive = before(a) > 0;
    let text = |name: &str| a[name].as_str().unwrap_or("").to_string();
    let days: [bool; 7] = std::array::from_fn(|day| a["days"].as_array().is_some_and(|days| days.iter().any(|one| one.as_u64() == Some(day as u64))));
    const NAMES: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
    let named: Vec<&str> = (0..7).filter(|day| days[*day]).map(|day| NAMES[day]).collect();
    let when = match (named.len(), named.split_last()) {
        (0 | 7, _) if adaptive => format!("It rings on every day that has {}.", counts(a).2),
        _ if adaptive => format!("It rings on each of these days that has {}.", counts(a).2),
        (0, _) => "It rings once.".into(),
        (7, _) => "It rings every day.".into(),
        (5, _) if !days[5] && !days[6] => "It rings every weekday.".into(),
        (1, _) => format!("It rings every {}.", named[0]),
        (_, Some((last, first))) => format!("It rings every {} and {last}.", first.join(", ")),
        _ => String::new(),
    };
    let snoozes = [0, 1, 2, 3, 5, 7, 9, 10, 12, 15].map(|n: u32| (n.to_string(), match n { 0 => "Off".to_string(), 1 => "1 minute".into(), n => format!("{n} minutes") }));
    let mut of = vec![
        Row::Field { name: "Label".into(), more: String::new(), text: text("label"), hidden: false, sets: Sets::Of("label") },
        Row::Key { icon: "", colour: None, name: "Sound".into(), more: sound(know, &text("sound")), on: Mark::Leads, act: Act::Opens(Id::Tones) },
        Row::Choice { name: "Snooze".into(), more: String::new(), at: a["snooze"].as_u64().unwrap_or(9).to_string(), all: snoozes.into(), sets: Sets::Of("snooze") },
    ];
    if adaptive {
        of.push(Row::Choice { name: "Rings before".into(), more: String::new(), at: counts(a).0.into(), all: COUNTS.map(|(kind, name, _)| (kind.into(), large(name.trim_start_matches("your ")))).into(), sets: Sets::Of("counts") });
    } else if (know.of(ALARMS)["school"] == true || a["adjust"] == true) && is_for_school(a) {
        of.push(Row::Switch { icon: "", name: "Sleep in when lessons are cancelled".into(), more: "He watches your timetable and moves it.".into(), on: sleeps_in(know), sets: Sets::Of("adjust") });
    }
    let mut groups = vec![group("", vec![Row::Days(days)], &when), group("", of, ""), group("", vec![Row::Main { name: "Save".into(), act: Act::KeepsAlarm }], &know.note)];
    let wheels = if adaptive { vec![group(&format!("How long before {}", counts(a).1), vec![Row::Before(before(a))], ""), group("It rings", ahead(know), "")] } else { vec![group("", vec![Row::Hour(text("time"))], "")] };
    groups.splice(0..0, wheels);
    // (A PC of before this version knows only hours.)
    if adaptive || know.of(ALARMS)["ahead"].is_object() {
        groups.insert(0, group("", vec![Row::Parts { all: vec![("Fixed time".into(), Act::Adapts(false)), ("Adaptive".into(), Act::Adapts(true))], at: usize::from(adaptive) }], ""));
    }
    if a["new"] != true {
        groups.push(group("", vec![does("trash", "Delete this alarm", Act::NoAlarm)], ""));
    }
    groups
}

/// Whether the timetable may have a say in it: one for a morning, and none that rings at the weekend too.
fn is_for_school(a: &Value) -> bool {
    a["time"].as_str().is_some_and(|time| time < "11:00") && !a["days"].as_array().is_some_and(|days| days.iter().any(|day| day.as_u64() >= Some(5)))
}

/// Whether the alarm that is looked at waits for the timetable: as Sir set it, else one for school days does by itself.
pub fn sleeps_in(know: &Know) -> bool {
    let a = &know.alarm;
    is_for_school(a) && a["adjust"].as_bool().unwrap_or_else(|| know.of(ALARMS)["school"] == true && a["days"].as_array().is_some_and(|days| !days.is_empty()))
}

/// A sound by its file, as it is called.
fn sound(know: &Know, file: &str) -> String {
    know.tones.iter().find(|(.., its)| its == file).map_or_else(|| if file.is_empty() { "Apple's alarm".to_string() } else { file.trim_end_matches(".caf").into() }, |(_, name, _)| name.clone())
}

fn timers(know: &Know) -> Vec<Group> {
    let quick = [3, 5, 10, 15, 30].map(|n| key("", &format!("{n} min"), Act::Starts(n * 60)));
    vec![
        group("", know.timers.iter().cloned().map(Row::Timer).collect(), ""),
        group("New timer", vec![Row::Span(know.span), Row::Keys(quick.into()), field("What for", "timer", "", false), Row::Key { icon: "", colour: None, name: "Sound".into(), more: sound(know, &know.timer_sound), on: Mark::Leads, act: Act::Opens(Id::Tones) }], ""),
        group("", vec![Row::Main { name: "Start".into(), act: Act::Starts(0) }], ""),
    ]
}

/// What they can ring with: his own sounds, Apple's as far as the device lets an app have them, and files of Sir's.
fn tones(know: &Know) -> Vec<Group> {
    let at = if know.timing { know.timer_sound.as_str() } else { know.alarm["sound"].as_str().unwrap_or("") };
    let row = |name: &str, file: &str, own: bool| Row::Key { icon: "", colour: None, name: name.into(), more: String::new(), on: if file == at { Mark::Chosen } else if own { Mark::Closes(file.into()) } else { Mark::None }, act: Act::Tone(file.into()) };
    let of = |whose: &str| know.tones.iter().filter(|(of, ..)| of == whose).map(|(_, name, file)| row(name, file, whose == "Yours")).collect::<Vec<_>>();
    let mut apples = vec![row("Apple's alarm", "", false)];
    apples.extend(of("Apple"));
    let mut yours = of("Yours");
    yours.push(does("plus", "Add a sound of yours", Act::OwnTone));
    vec![group("J.A.I.", of("J.A.I."), ""), group("Apple", apples, ""), group("Yours", yours, "An audio file from your Files. The first 28 seconds of it ring."),
        group("", vec![does("bell.and.waves.left.and.right", "Ring with it in ten seconds", Act::Tries)], "Lock the screen and switch silent mode on meanwhile: it rings all the same.")]
}

const SAMSUNG: &str = "https://account.samsung.com/accounts/TDC/signInGate?clientId=v285zxnl3h&tokenType=TOKEN";

/// The Control page: its parts, and the one that is looked at.
fn control(know: &Know) -> Vec<Group> {
    let (s, pc) = (know.state(), !know.alone());
    let parts: Vec<(Part, &str)> = Part::ALL.into_iter().filter(|(part, _)| pc || matches!(part, Part::Music | Part::Windows)).collect();
    let at = parts.iter().position(|(part, _)| *part == know.part).unwrap_or(0);
    let mut groups = vec![group("", vec![Row::Parts { all: parts.iter().map(|(part, name)| (name.to_string(), Act::Shows(*part))).collect(), at }], "")];
    groups.extend(match parts[at].0 {
        Part::Music => music(know),
        Part::Windows => windows(s, know),
        Part::Tv => tv(know),
        Part::Pc => pcs(s),
        Part::Widgets => widgets(s),
    });
    groups
}

/// Without the PC: what plays on this device, and what of Sir's playlists may.
fn music_here(know: &Know) -> Vec<Group> {
    let does_it = |cmd: &'static str, name: &str, uri: &str| Act::Music { cmd, name: name.into(), uri: uri.into() };
    let press = |icon, name: &str, cmd: &'static str| key(icon, name, does_it(cmd, "", ""));
    let order = |icon, name: &str, what: &str| key(icon, name, Act::Orders(what.into()));
    // (No song and no cover: the device tells no app what another one plays.)
    let says = Row::Key { icon: "music.note", colour: None, name: format!("{} on this {}", if know.own { "Music plays" } else { "Nothing plays" }, know.device), more: String::new(), on: Mark::None, act: WORD };
    let middle = if know.own { press("pause.fill", "Pause", "pause") } else { press("play.fill", "Play", "play") };
    let ways = vec![press("backward.end.fill", "Previous song", "previous"), Key { large: true, ..middle }, press("forward.end.fill", "Next song", "next")];
    let loud = vec![order("minus", "Quieter", "Volume down"), key("", "Volume", WORD), order("plus", "Louder", "Volume up")];
    let rows = vec![does("shuffle", "Shuffle anew", does_it("reshuffle", "", "")), orders("moon", "Stop in 30 minutes", "Sleep timer 30 minutes")];
    let lists: Vec<Row> = (know.state()["playlists"].as_array().into_iter().flatten()).filter_map(|list| Some((list["name"].as_str()?, list["uri"].as_str()?))).map(|(name, uri)| does("music.note.list", name, does_it("play", name, uri))).collect();
    let mut all = vec![group("", vec![says, Row::Keys(ways), Row::Keys(loud)], ""), group("", rows, "")];
    if !lists.is_empty() {
        all.push(group("Your playlists on Spotify", lists, "Without internet only what is downloaded in Spotify plays."));
    }
    all
}

fn music(know: &Know) -> Vec<Group> {
    if know.alone() {
        return music_here(know);
    }
    let m = &know.state()["music"];
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    let plays = m["playing"] == true;
    let song = match () {
        () if plays || m["title"].is_string() && !know.own => Row::Song { title: text(&m["title"]), artist: text(&m["artist"]), at: m["position"].as_f64().unwrap_or(0.0), long: m["length"].as_f64().unwrap_or(0.0), plays },
        () if know.own => Row::Song { title: format!("Music on this {}", know.device), artist: String::new(), at: 0.0, long: 0.0, plays: true },
        () => Row::Song { title: "Nothing plays".into(), artist: String::new(), at: 0.0, long: 0.0, plays: false },
    };
    let order = |icon, name: &str, what: &str| key(icon, name, Act::Orders(what.into()));
    let goes = plays || know.own;
    let middle = if goes { order("pause.fill", "Pause", "Pause the music") } else { order("play.fill", "Play", "Resume the music") };
    let ways = vec![order("backward.end.fill", "Previous song", "Previous song"), Key { large: true, ..middle }, order("forward.end.fill", "Next song", "Next song")];
    let loud = vec![order("minus", "Quieter", "Volume down"), key("", "Volume", WORD), order("plus", "Louder", "Volume up")];
    let rows = vec![
        Row::Switch { icon: "headphones", name: format!("Listen on this {}", know.device), more: String::new(), on: know.listens, sets: Sets::Listens },
        orders("tv", "Play it on the TV", "Play the music through my TV"),
        orders("moon", "Stop in 30 minutes", "Sleep timer 30 minutes"),
    ];
    vec![group("", vec![song], ""), group("", vec![Row::Keys(ways), Row::Keys(loud)], ""), group("", rows, "")]
}

fn windows(s: &Value, know: &Know) -> Vec<Group> {
    let of = |v: &Value, name: &str| v[name].as_str().unwrap_or("").to_string();
    let open = s["board"].as_array().into_iter().flatten().map(|w| {
        let on = of(w, "on");
        let more = match on.as_str() {
            "" | "pc" => "On the PC".into(),
            "tv" => "On the TV".into(),
            on if on == know.at => format!("On this {on}"),
            on => format!("On your {on}"),
        };
        let (id, title) = (of(w, "id"), of(w, "title"));
        let act = if w["goes"] == true { Act::Window(id.clone(), title.clone()) } else { WORD };
        Row::Key { icon: "macwindow", colour: None, name: title, more, on: Mark::Closes(id), act }
    });
    let more = s["views"].as_array().into_iter().flatten().map(|v| leads("macwindow.badge.plus", &of(v, "title"), Act::Window(of(v, "id"), of(v, "title"))));
    vec![group("Open now", open.collect(), ""), group("Open one here", more.collect(), "")]
}

/// "Disney Plus" → "Disney+".
fn plus(name: &str) -> String {
    match name {
        "Disney Plus" | "RTL Plus" | "Paramount Plus" => name.replace(" Plus", "+"),
        "The browser" => "Browser".into(),
        _ => name.into(),
    }
}

fn tv(know: &Know) -> Vec<Group> {
    let (s, tv) = (know.state(), &know.tv);
    let on = tv["on"] == true;
    let says = match () {
        () if !know.wired => "No connection to the PC",
        () if know.turns == Some(true) => "Turning it on",
        () if know.turns == Some(false) => "Turning it off",
        () if tv.is_null() => "Asking the TV",
        () if tv["known"] != true => "No TV is connected yet",
        () if on => "Your TV is on",
        () => "Your TV is off",
    };
    let stands = match s["tv"]["shows"].as_str().unwrap_or("") {
        "film" => "A film stands there",
        "music" => "The music sounds there",
        "cover" => "The song stands there",
        "pictures" => "Pictures stand there",
        "sign" => "A sign stands there",
        "count" => "The seconds run there",
        "clock" => "The clock stands there",
        "fireworks" => "Fireworks",
        _ if s["tv"]["there"] == true => "He speaks from it",
        _ => "",
    };
    let front = tv["apps"].as_array().into_iter().flatten().find(|a| a["front"] == true).and_then(|a| a["name"].as_str());
    let more = if stands.is_empty() { front.map(|name| format!("{} is open", plus(name))).unwrap_or_default() } else { stands.into() };
    let mut head = vec![Row::Key { icon: "tv", colour: None, name: says.into(), more, on: Mark::None, act: WORD }];
    if tv["known"] == true && know.turns.is_none() {
        head.push(does("power", if on { "Turn it off" } else { "Turn it on" }, Act::Tv(json!({ "power": !on }))));
    }
    let sides = [(Side::Remote, "Remote"), (Side::Apps, "Apps"), (Side::Show, "Show")];
    let at = sides.iter().position(|(side, _)| *side == know.side).unwrap_or(0);
    let mut groups = vec![group("", head, ""), group("", vec![Row::Parts { all: sides.iter().map(|(side, name)| (name.to_string(), Act::Turns(*side))).collect(), at }], "")];
    let press = |icon, name: &str, what: &str, again| Key { again, ..key(icon, name, Act::Tv(json!({ "key": what }))) };
    match know.side {
        Side::Remote => {
            let mut pad = Vec::new();
            if know.figures {
                for three in [["1", "2", "3"], ["4", "5", "6"], ["7", "8", "9"]] {
                    pad.push(Row::Keys(three.iter().map(|n| press("", n, n, false)).collect()));
                }
                pad.push(Row::Keys(vec![press("", "Live TV", "live", false), press("", "0", "0", false), press("", "OK", "ok", false)]));
            } else {
                groups.push(group("", vec![Row::Pad], ""));
            }
            pad.push(Row::Keys(vec![press("arrow.uturn.backward", "Back", "back", false), press("house", "Home", "home", false), press("speaker.slash", "Mute", "mute", false), press("rectangle.on.rectangle", "Source", "source", false), key(if know.figures { "dpad" } else { "number" }, if know.figures { "Arrows" } else { "Figures" }, Act::Figures)]));
            let volume = tv["volume"].as_u64().map_or("Volume".to_string(), |v| format!("Volume {v}"));
            pad.push(Row::Keys(vec![press("minus", "TV quieter", "quieter", true), key("", &volume, WORD), press("plus", "TV louder", "louder", true)]));
            pad.push(Row::Keys(vec![press("chevron.down", "Previous channel", "last channel", true), key("", "Channel", WORD), press("chevron.up", "Next channel", "next channel", true)]));
            groups.push(group("", pad, ""));
            let mut channels: Vec<Row> = (tv["channels"].as_array().into_iter().flatten()).map(|c| does("number", c["name"].as_str().unwrap_or(""), Act::Tv(json!({ "channel": c["number"] })))).collect();
            channels.push(leads("plus", "Add a channel", Act::Opens(Id::Channel)));
            groups.push(group("Channels", channels, ""));
            groups.push(group("Write on the TV", vec![Row::Field { name: "A name, a search, …".into(), more: String::new(), text: String::new(), hidden: false, sets: Sets::Here("tv") }], ""));
            groups.push(group("", vec![Row::Main { name: "Send it".into(), act: Act::TvWrites }], ""));
        }
        Side::Apps => {
            let apps: Vec<Row> = (tv["apps"].as_array().into_iter().flatten())
                .map(|a| Row::Key { icon: "play.tv", colour: None, name: plus(a["name"].as_str().unwrap_or("")), more: String::new(), on: if a["front"] == true { Mark::Chosen } else { Mark::None }, act: Act::Tv(json!({ "app": a["name"] })) })
                .collect();
            let none = if tv["apps"].is_array() { "None of the apps he knows is on it." } else { "The TV has to be on for it." };
            groups.push(if apps.is_empty() { group("", vec![Row::Says(none.into())], "") } else { group("", apps, "") });
        }
        Side::Show => {
            let there = s["tv"]["there"] == true;
            let (name, what) = if there { ("Back to the PC", "Come back to the PC") } else { ("Bring him to the TV", "Talk from the TV") };
            groups.push(group("", vec![Row::Main { name: name.into(), act: Act::Orders(what.into()) }], ""));
            let large = s["tv"]["shows"] == "cover";
            groups.push(group("Put on the TV", vec![
                orders("music.note", "My music", "Play the music through my TV"),
                orders("photo", if large { "Without the cover" } else { "The song's cover" }, if large { "Hide the cover on the TV" } else { "Show the cover on the TV" }),
                orders("text.quote", "Party lyrics", "Open the party lyrics on the TV"),
                orders("desktopcomputer", "My screen", "Show my screen on the TV"),
                orders("qrcode", "The guests' code", "Show the party code on the TV"),
                orders("xmark.circle", "Clear the TV", "Take that off the TV"),
            ], ""));
            groups.extend(his_app(know.of(TV_APP)));
        }
    }
    groups
}

/// His app on the TV: what is still missing for it, one thing after the other.
fn his_app(j: &Value) -> Option<Group> {
    j["tv"].as_str()?;
    let is = |name: &str| j[name] == true;
    let of = |name: &str| j[name].as_str().filter(|text| !text.is_empty());
    let mode = is("on") && !is("open");
    let says = match () {
        () if of("doing").is_some() => format!("{} …", of("doing").unwrap_or("")),
        () if of("ended").is_some() => of("ended").unwrap_or("").to_string(),
        () if is("app") => format!("He is among the apps of {}: one press and he is there.", of("tv").unwrap_or("the TV")),
        () if !is("on") => "The TV has to be on for it.".into(),
        () if is("other") => "The TV lets in another PC than this one.".into(),
        () if mode => format!("The TV takes him in its developer mode: Apps, App Settings at the very bottom, then 1 2 3 4 5. Developer mode: On. Host PC IP: {}. Then turn the TV off and on again.", of("me").unwrap_or("")),
        () => "One press on the TV, and he is there.".into(),
    };
    let mut rows = Vec::new();
    if is("on") && is("open") && of("doing").is_none() {
        if !is("papers") {
            rows.push(leads("person.badge.key", "Sign in at Samsung", Act::Link(SAMSUNG.into())));
            rows.push(field("What Samsung shows", "shown", "", true));
        }
        rows.push(Row::Main { name: if is("app") { "Put it there anew".into() } else { "Put him on the TV".into() }, act: Act::TvApp });
    }
    let wants = "Samsung wants to know whose TV this is, once a year. After the sign-in its page shows a few lines of text: select all of it, copy it, and paste it here.";
    // (Why it came to nothing the last time stands above it.)
    let says = match of("ended") {
        _ if !is("on") || !is("open") || is("papers") || of("doing").is_some() => says,
        Some(ended) => format!("{ended}\n\n{wants}"),
        None => wants.into(),
    };
    Some(group("His app on the TV", rows, &says))
}

fn pcs(s: &Value) -> Vec<Group> {
    let t = &s["telemetry"];
    let part = |v: &Value| v.as_f64().map_or("–".to_string(), |v| format!("{v:.0} %"));
    let figures = vec![("Processor".into(), part(&t["cpu_usage_pct"])), ("Graphics".into(), part(&t["gpu"]["utilization_pct"])), ("Memory, GB".into(), t["ram_used_gb"].as_f64().map_or("–".into(), |v| format!("{v:.1}")))];
    let sleep = Act::Sure { of: "Send the PC to sleep?".into(), key: "Sleep", then: Box::new(Act::Pc("sleep", String::new())) };
    let does_it = vec![does("lock", "Lock", Act::Pc("lock", String::new())), does("moon.zzz", "Sleep", sleep), does("power", "Wake", Act::Pc("wake", String::new())), orders("moon", "Night mode", "Night mode")];
    let protocols = s["protocols"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|name| does("play", name, Act::Pc("protocol", name.into())));
    let world = if s["tunnel"]["state"] == "active" { "You can reach him from anywhere." } else { "" };
    let mut more = vec![leads("list.bullet.rectangle", "What runs on it", Act::Opens(Id::Runs)), leads("bell", "Its notices", Act::Opens(Id::Notices))];
    more.extend(s["wake_relay_url"].as_str().filter(|url| url.starts_with("https://")).map(|url| leads("link", "Open the wake relay", Act::Link(url.into()))));
    vec![
        group("", vec![Row::Figures(figures)], ""),
        group("", does_it, ""),
        group("Protocols", protocols.collect(), ""),
        group("", more, world),
    ]
}

fn widgets(s: &Value) -> Vec<Group> {
    let tiles = s["widgets"].as_array().into_iter().flatten().map(|w| {
        let (name, called) = (w["name"].as_str().unwrap_or(""), w["called"].as_str().unwrap_or(""));
        let put = |there: bool, place: &str| (there, Act::Orders(if there { format!("Take the {name} widget off {place}") } else { format!("Put the {name} widget on {place}") }));
        Row::Tile { name: called.into(), act: (w["stands"] == true).then(|| Act::Orders(format!("Edit the {name} widget"))), tv: put(w["tv"] == true, "the TV"), pc: put(w["screen"] == true, "my screen") }
    });
    let wish = |behind| Act::OrdersWith { before: "Make a widget that shows ", field: "wish", behind };
    vec![
        group("", tiles.collect(), ""),
        group("Something else", vec![Row::Field { name: "The bitcoin price and my next lesson".into(), more: String::new(), text: String::new(), hidden: false, sets: Sets::Here("wish") }, Row::Keys(vec![key("", "On the TV", wish(" on the TV")), key("", "On the PC", wish(" on my screen"))])], ""),
        group("", vec![orders("slider.horizontal.3", "Widget studio", "Open the widget studio")], ""),
    ]
}

/// One row of his settings, as `gui_settings::for_page` of the PC says it.
fn his_row(row: &Value) -> Option<Row> {
    let of = |what: &str| row[what].as_str().unwrap_or("").to_string();
    let (name, more, value) = (of("name"), of("explain"), &row["value"]);
    let sets = Sets::His(name.clone());
    Some(match row["kind"].as_str()? {
        "switch" => Row::Switch { icon: "", name, more, on: value == true, sets },
        "size" => Row::Size { name, more, at: value[0].as_f64()?, least: value[1].as_f64()?, most: value[2].as_f64()?, sets },
        "keys" => {
            let all: Vec<(String, String)> = value.as_array()?.iter().filter_map(|key| key[0].as_str().map(|label| (label.to_string(), plainly(label)))).collect();
            let at = value.as_array()?.iter().find(|key| key[1] == true).and_then(|key| key[0].as_str()).unwrap_or("").to_string();
            Row::Choice { name, more, at, all, sets }
        }
        "pick" => {
            let at = value["at"].as_str()?.to_string();
            let mut all: Vec<(String, String)> = value["all"].as_array()?.iter().filter_map(|one| Some((one[0].as_str()?.to_string(), plainly(one[1].as_str()?)))).collect();
            if !all.iter().any(|(id, _)| *id == at) {
                all.insert(0, (at.clone(), at.replace("custom:", "Your own colour ")));
            }
            Row::Choice { name, more, at, all, sets }
        }
        _ => Row::Field { name, more, text: value.as_str()?.to_string(), hidden: false, sets },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn know(said: &[(&str, Value)]) -> Know {
        Know { said: said.iter().map(|(path, value)| (path.to_string(), value.clone())).collect(), device: "phone".into(), at: "phone".into(), version: "3.140.0".into(), aloud: true, day: Some(|at| format!("day {at}")), ..Default::default() }
    }

    fn names(page: &Page) -> Vec<String> {
        (page.groups.iter().flat_map(|g| &g.rows))
            .map(|row| match row {
                Row::Key { name, .. } | Row::Main { name, .. } | Row::Fact { name, .. } | Row::Switch { name, .. } | Row::Size { name, .. } | Row::Choice { name, .. } | Row::Field { name, .. } => name.clone(),
                Row::Says(text) => text.clone(),
                Row::Reads { line, .. } => line.clone(),
                Row::Song { title, .. } => title.clone(),
                Row::Keys(keys) => keys.iter().map(|k| k.name.clone()).collect::<Vec<_>>().join(" | "),
                Row::Parts { all, at } => format!("{}: {}", all.iter().map(|(name, _)| name.clone()).collect::<Vec<_>>().join(" | "), all[*at].0),
                Row::Pad => "pad".into(),
                Row::Figures(all) => all.iter().map(|(name, is)| format!("{name} {is}")).collect::<Vec<_>>().join(" | "),
                Row::Tile { name, .. } | Row::Went { name, .. } => name.clone(),
                Row::Alarm { time, more, on, .. } => format!("{time} {more}{}", if *on { "" } else { " (off)" }),
                Row::Hour(at) => at.clone(),
                Row::Span(secs) => format!("{secs} s"),
                Row::Before(minutes) => format!("{minutes} min"),
                Row::Days(days) => days.map(|on| if on { "x" } else { "-" }).concat(),
                Row::Timer(timer) => timer.name.clone(),
            })
            .collect()
    }

    /// The bar has what each can use; and a name or a password the PC would refuse stays here.
    #[test]
    fn whoever_logs_in_is_asked_for_the_right_things() {
        let of = |state: Value| keys(&know(&[(STATE, state)])).iter().map(|(key, _)| *key).collect::<Vec<_>>();
        assert_eq!(of(json!({ "role": "sir" })), ["talk", "touch", "control", "alarm", "more"]);
        assert_eq!(of(json!({ "role": "sir", "inside": true })), ["talk", "control", "alarm", "more"]);
        assert_eq!(of(json!({ "role": "guest" })), ["talk", "more"]);
        let typed = |all: &'static [(&str, &str)]| move |name: &str| all.iter().find(|(of, _)| *of == name).map(|(_, is)| is.to_string()).unwrap_or_default();
        let mut know = know(&[]);
        assert_eq!(enters(&Id::Gate, &know, typed(&[("name", " Max "), ("password", "a password")])), Ok(("/api/login", json!({ "name": "Max", "password": "a password", "page": true }))));
        assert_eq!(enters(&Id::Gate, &know, typed(&[("name", "M"), ("password", "a password")])), Err("A name has 3 to 20 characters.".into()));
        assert_eq!(enters(&Id::Gate, &know, typed(&[("name", "Max"), ("password", "")])), Err("A password has 3 to 20 characters.".into()));
        assert_eq!(enters(&Id::Join, &know, typed(&[("name", "Max"), ("new", "a password")])).unwrap().0, "/api/signup");
        know.asked = true;
        assert_eq!(enters(&Id::Join, &know, typed(&[("name", "Max"), ("key", "123 456")])), Ok(("/api/signup/finish", json!({ "name": "Max", "key": "123456", "page": true }))));
        assert!(page(&Id::Join, &know).groups[0].rows.iter().any(|row| matches!(row, Row::Field { sets: Sets::Here("key"), .. })));
    }

    /// The sets go as numbers, to the workout of today; the rest runs down; and every exercise shows how it went.
    #[test]
    fn a_workout_is_kept_and_shown() {
        let typed = |weight: &'static str| move |name: &str| match name { "exercise" => "Squat", "sets" => "3", "reps" => "10", "weight" => weight, _ => "" }.to_string();
        assert_eq!(lifted(typed("82,5"), Some("u1")), Ok(json!({ "action": "log", "exercise": "Squat", "sets": 3, "reps": 10, "weight_kg": 82.5, "calendar_uid": "u1" })));
        assert!(lifted(typed("much"), None).is_err() && lifted(|_| String::new(), None).is_err());
        let state = json!({ "workout": {
            "scheduled": [{ "date": "2027-01-01", "title": "Legs", "uid": "u1" }], "rest": { "deadline_unix_ms": 95_000 },
            "records": [{ "exercise": "Squat", "estimated_1rm": 110.04 }],
            "progression": [{ "exercise": "Squat", "date": "2026-12-01T10:00:00", "estimated_1rm": 100.0 }, { "exercise": "Row", "date": "2026-12-02", "estimated_1rm": 60.0 }, { "exercise": "Squat", "date": "2026-12-30", "estimated_1rm": 110.0 }],
        } });
        let mut know = know(&[(STATE, state)]);
        (know.now, know.today) = (30_500, "2027-01-01".into());
        let all = page(&Id::Workout, &know);
        let rows: Vec<&Row> = all.groups.iter().flat_map(|group| &group.rows).collect();
        assert!(rows.contains(&&Row::Main { name: "Save the sets".into(), act: Act::Lifts(Some("u1".into())) }));
        assert!(rows.contains(&&Row::Fact { name: "Rest".into(), is: "1:05".into() }), "{rows:?}");
        assert!(rows.contains(&&Row::Went { name: "Squat".into(), is: "110.0 kg".into(), all: vec![100.0, 110.0], from: "2026-12-01".into(), to: "2026-12-30".into() }), "{rows:?}");
        know.now = 99_000;
        assert_eq!(rests(&know), Some(0));
    }

    /// Sir sees everything; without the PC what needs it is away; a guest sees what is theirs.
    #[test]
    fn each_sees_what_is_of_use_to_them() {
        let sir = names(&page(&Id::More, &know(&[(STATE, json!({ "role": "sir", "whatsapp_unread": 2 }))])));
        assert!(["Settings", "New messages", "Send something to it", "Lists", "Workout", "Where I am"].iter().all(|name| sir.contains(&name.to_string())), "{sir:?}");
        let alone = names(&page(&Id::More, &know(&[(STATE, json!({ "role": "sir", "inside": true }))])));
        assert!(!alone.contains(&"New messages".to_string()) && !alone.contains(&"Send something to it".to_string()) && alone.contains(&"Lists".to_string()), "{alone:?}");
        let guest = page(&Id::More, &know(&[(STATE, json!({ "role": "guest", "name": "max" }))]));
        assert_eq!(names(&guest), ["Settings", "Weather here", "Where I am"]);
        assert!(guest.groups.last().unwrap().note.contains("Signed in as max"));
        let settings = names(&page(&Id::Settings, &know(&[(STATE, json!({ "role": "guest", "version": "3.139.0" }))])));
        assert_eq!(settings, ["J.A.I. on the PC", "This app", "Read answers aloud", "Colours", "Log out"]);
    }

    /// The list of his alarms says when each rings, and why one rings at another hour; the page of one shows all that Apple's own does.
    #[test]
    fn his_alarms_stand_as_apples_own() {
        let all = json!({ "school": true, "alarms": [
            { "key": "a", "time": "06:45", "days": [0, 1, 2, 3, 4], "repeat": "every weekday", "label": "School", "on": true, "next": "2027-01-04T08:25:00", "day": "on Monday", "at": 1_000_000, "why": "M, D cancelled; first real lesson PH at 09:45", "sound": "JAI Dawn.caf", "snooze": 9, "adjust": true },
            { "key": "b", "time": "09:30", "days": [], "repeat": "once", "label": "", "on": true, "next": "2027-01-02T09:30:00", "day": "tomorrow", "at": 700_000, "why": "", "sound": "", "snooze": 0 },
            { "key": "c", "time": "22:00", "days": [], "repeat": "once", "label": "Bed", "on": false, "next": null, "day": "", "at": null, "why": "" },
            { "key": "d", "time": "07:00", "days": [5, 6], "repeat": "on weekends", "label": "", "on": true, "next": "2027-01-02T07:00:00", "day": "tomorrow", "at": 90_000, "why": "", "music": "JaysRock" }] });
        let mut k = know(&[(ALARMS, all)]);
        (k.now, k.here, k.tones) = (100_000, true, vec![("J.A.I.".into(), "Dawn".into(), "JAI Dawn.caf".into()), ("Yours".into(), "Rooster".into(), "own Rooster.caf".into())]);
        let is = page(&Id::Alarms, &k);
        let rows = names(&is);
        for row in ["Alarms | Timers: Alarms", "06:45 On Monday at 08:25: M, D cancelled; first real lesson PH at 09:45", "09:30 Tomorrow", "22:00 Bed · Once (off)", "07:00 On weekends · with JaysRock, on the PC", "New alarm", "They ring on this phone"] {
            assert!(rows.contains(&row.to_string()), "{row} in {rows:?}");
        }
        assert_eq!(is.groups[1].note, "The next one in 10 minutes.");
        assert!(names(&page(&Id::Alarms, &know(&[]))).contains(&"One moment.".to_string()));
        // While one rings, the way to stop it comes first.
        k.ringing = true;
        assert_eq!(names(&page(&Id::Alarms, &k))[..3], ["Stop", "Snooze", "Alarms | Timers: Alarms"]);
        k.ringing = false;
        k.rings = "no".into();
        assert!(names(&page(&Id::Alarms, &k)).contains(&"Allow alarms in Settings".to_string()));
        // One of them.
        k.alarm = json!({ "key": "a", "time": "06:45", "days": [0, 1, 2, 3, 4], "label": "School", "sound": "JAI Dawn.caf", "snooze": 9, "adjust": true });
        let one = page(&Id::Alarm, &k);
        assert_eq!((one.title.as_str(), one.groups[1].note.as_str()), ("Alarm", "It rings every weekday."));
        assert_eq!(names(&one), ["06:45", "xxxxx--", "Label", "Sound", "Snooze", "Sleep in when lessons are cancelled", "Save", "Delete this alarm"]);
        assert!(one.groups[2].rows.iter().any(|row| matches!(row, Row::Key { name, more, .. } if name == "Sound" && more == "Dawn")));
        // (One for school days waits for the timetable by itself; one for the evening, or for the weekend too, has nothing of it.)
        let waits = |a: Value, k: &mut Know| {
            k.alarm = a;
            (sleeps_in(k), names(&page(&Id::Alarm, k)).contains(&"Sleep in when lessons are cancelled".to_string()))
        };
        assert_eq!(waits(json!({ "time": "06:45", "days": [0, 1] }), &mut k), (true, true));
        assert_eq!(waits(json!({ "time": "06:45", "days": [0, 1], "adjust": false }), &mut k), (false, true));
        assert_eq!(waits(json!({ "time": "06:45", "days": [] }), &mut k), (false, true));
        assert_eq!(waits(json!({ "time": "20:00", "days": [0, 1], "adjust": true }), &mut k), (false, false));
        assert_eq!(waits(json!({ "time": "08:00", "days": [0, 1, 2, 3, 4, 5, 6] }), &mut k), (false, false));
        k.alarm = json!({ "new": true, "key": "x", "time": "07:00", "days": [1, 4, 5], "snooze": 0, "sound": "" });
        let new = page(&Id::Alarm, &k);
        assert_eq!((new.title.as_str(), new.groups[1].note.as_str(), names(&new).contains(&"Delete this alarm".to_string())), ("New alarm", "It rings every Tuesday, Friday and Saturday.", false));
        // One that goes by his day: how long before, when that is on the next days, on which of them, and what counts.
        let first = |at: &str, day: &str, weekday: u8, what: &str| json!({ "at": at, "day": day, "weekday": weekday, "what": what });
        k.said.get_mut(ALARMS).unwrap()["ahead"] = json!({ "lesson": [first("2027-01-04T07:50:00", "on Monday", 0, "Maths"), first("2027-01-05T09:45:00", "on Tuesday", 1, "Physics"), first("2027-01-06T07:50:00", "on Wednesday", 2, "German"), first("2027-01-07T00:30:00", "on Thursday", 3, "Party")], "date": [], "any": [] });
        k.alarm = json!({ "new": true, "key": "x", "time": "07:00", "days": [], "snooze": 0, "sound": "" });
        assert_eq!(names(&page(&Id::Alarm, &k))[..2], ["Fixed time | Adaptive: Fixed time", "07:00"]);
        // (Looked at only, and back: it still rings once.)
        adapts(&mut k.alarm, true);
        adapts(&mut k.alarm, false);
        assert_eq!((k.alarm["before"].clone(), k.alarm["days"].clone()), (json!(0), json!([])));
        assert!(sources(&Id::Alarm, &k).contains(&(ALARMS.into(), 5)));
        adapts(&mut k.alarm, true);
        k.alarm["before"] = json!(75);
        let one = page(&Id::Alarm, &k);
        assert_eq!(names(&one), ["Fixed time | Adaptive: Adaptive", "75 min", "Monday", "Tuesday", "Wednesday", "xxxxx--", "Label", "Sound", "Snooze", "Rings before", "Save"]);
        assert_eq!((one.groups[1].title.as_str(), one.groups[3].note.as_str()), ("How long before your first lesson", "It rings on each of these days that has a lesson."));
        assert_eq!(one.groups[2].rows[1], Row::Fact { name: "Tuesday".into(), is: "08:30 · Physics at 09:45".into() });
        k.alarm["days"] = json!([3]);
        assert_eq!(page(&Id::Alarm, &k).groups[2].rows, [Row::Fact { name: "Thursday".into(), is: "23:15, the evening before · Party at 00:30".into() }]);
        k.alarm["counts"] = json!("date");
        assert_eq!(page(&Id::Alarm, &k).groups[2].rows, [Row::Says("He knows of no appointment in the next three weeks.".into())]);
        // (A school that shows its timetable only so far: that is said, but not of his calendar, nor where a lesson is known.)
        k.said.get_mut(ALARMS).unwrap()["ahead"]["till"] = json!("Saturday 9 January");
        assert_eq!(page(&Id::Alarm, &k).groups[2].rows, [Row::Says("He knows of no appointment in the next three weeks.".into())]);
        (k.alarm["counts"], k.alarm["days"]) = (json!("lesson"), json!([4]));
        assert_eq!(page(&Id::Alarm, &k).groups[2].rows, [Row::Says("It has no lesson to ring before until Saturday 9 January. He can't see your timetable after that yet, and looks again every few hours.".into())]);
        k.alarm["days"] = json!([3]);
        assert!(matches!(page(&Id::Alarm, &k).groups[2].rows[..], [Row::Fact { .. }]));
        // (At an hour again, and back: the span stands there still.)
        adapts(&mut k.alarm, false);
        assert!(names(&page(&Id::Alarm, &k)).contains(&"07:00".to_string()));
        adapts(&mut k.alarm, true);
        assert_eq!((k.alarm["before"].clone(), k.alarm["days"].clone()), (json!(75), json!([3])));
        // … and on the list, with an hour where one is known.
        let listed = |more: Value| {
            let mut a = json!({ "key": "e", "time": "06:35", "days": [0, 1, 2, 3, 4], "repeat": "every weekday", "label": "", "on": true, "before": 75, "counts": "lesson", "next": "2027-01-04T06:35:00", "day": "on Monday", "first": { "what": "Maths", "at": "07:50" } });
            more.as_object().unwrap().iter().for_each(|(name, is)| a[name] = is.clone());
            names(&page(&Id::Alarms, &know(&[(ALARMS, json!({ "alarms": [a] }))])))[1].clone()
        };
        assert_eq!(listed(json!({})).replace('\u{a0}', " "), "06:35 On Monday · 1 h 15 min before Maths at 07:50");
        assert_eq!(listed(json!({ "next": null, "day": null, "first": null, "before": 60, "label": "School" })), "--:-- School · 1 h before your first lesson");
        // What it rings with: the chosen one has the tick, and only Sir's own can go.
        let sounds = page(&Id::Tones, &k);
        let marks: Vec<(String, Mark)> = sounds.groups.iter().flat_map(|g| &g.rows).filter_map(|row| if let Row::Key { name, on, .. } = row { Some((name.clone(), on.clone())) } else { None }).collect();
        assert_eq!(marks, [("Dawn".to_string(), Mark::None), ("Apple's alarm".into(), Mark::Chosen), ("Rooster".into(), Mark::Closes("own Rooster.caf".into())), ("Add a sound of yours".into(), Mark::None), ("Ring with it in ten seconds".into(), Mark::None)]);
        // The timers, and the wheels for a new one.
        (k.timing, k.span, k.timers) = (true, 300, vec![Timer { id: "t".into(), name: "Tea".into(), long: 180, ends: 200_000, rests: None }]);
        let timing = names(&page(&Id::Alarms, &k));
        assert!(["Alarms | Timers: Timers", "Tea", "300 s", "3 min | 5 min | 10 min | 15 min | 30 min", "What for", "Start"].iter().all(|row| timing.contains(&row.to_string())), "{timing:?}");
    }

    /// The settings page says what is newer, and while the PC is at it, how far it is, asked again and again.
    #[test]
    fn the_app_tells_of_its_own_update() {
        let state = (STATE, json!({ "role": "sir", "version": "3.141.0" }));
        let mut k = know(&[state, ("/api/phone/app?at=phone", json!({ "app": "3.140.0", "until": 900, "newest": "3.141.0", "doing": null, "why": "" }))]);
        let of = |k: &Know| page(&Id::Settings, k);
        assert!(names(&of(&k)).contains(&"Update to 3.141.0 now".to_string()));
        assert!(of(&k).groups[0].rows.contains(&Row::Fact { name: "Signed until".into(), is: "day 900".into() }));
        k.said.insert("/api/phone/app?at=phone".into(), json!({ "app": "3.140.0", "newest": "3.140.0", "doing": "Signing the app" }));
        assert!(of(&k).groups[0].note.starts_with("Signing the app.") && !names(&of(&k)).iter().any(|n| n.contains("now")));
        // (Once: the key it stood under is gone, and its words with it.)
        assert_eq!(of(&k).groups.iter().filter(|g| g.note.starts_with("Signing the app.")).count(), 1);
        assert!(sources(&Id::Settings, &k).contains(&("/api/phone/app?at=phone".into(), 2)));
        // (What the pages below More show is asked for there already, as long as it is not known.)
        let ahead = |k: &Know| sources(&Id::More, k).into_iter().map(|(path, _)| path).collect::<Vec<_>>();
        assert!(!ahead(&k).contains(&"/api/phone/app?at=phone".to_string()));
        k.said.remove(SETTINGS);
        assert!(ahead(&k).contains(&SETTINGS.to_string()));
        k.said.insert("/api/phone/app?at=phone".into(), json!({ "app": "3.140.0", "newest": "3.140.0", "doing": null, "why": "" }));
        assert!(names(&of(&k)).contains(&"Renew it now".to_string()));
    }

    /// Every kind of row of his settings becomes one of Apple's controls, and what is changed shows at once.
    #[test]
    fn his_settings_are_switches_here() {
        let rows = json!({ "rows": [
            { "group": "LOOK", "name": "Theme", "explain": "Colours.", "kind": "pick", "value": { "at": "custom:#112233", "all": [["stark_gold", "STARK GOLD"], ["mono", "MONO"]] } },
            { "group": "LOOK", "name": "Core", "explain": "Which.", "kind": "keys", "value": [["SIMPLE", false], ["COMPLEX", true]] },
            { "group": "LOOK", "name": "Opacity", "explain": "How.", "kind": "size", "value": [1.0, 0.15, 1.0] },
            { "group": "VOICE", "name": "Only obey me", "explain": "Yours.", "kind": "switch", "value": true },
            { "group": "LOOK", "name": "Name", "explain": "His.", "kind": "text", "value": "J.A.I." } ] });
        let mut k = know(&[(STATE, json!({ "role": "sir" })), (SETTINGS, rows)]);
        assert!(names(&page(&Id::Settings, &k)).ends_with(&["Look".to_string(), "Voice".to_string()]));
        let look = page(&Id::His("LOOK".into()), &k);
        assert_eq!((look.title.as_str(), names(&look)), ("Look", vec!["Theme".to_string(), "Core".into(), "Opacity".into(), "Name".into()]));
        assert!(matches!(&look.groups[0].rows[0], Row::Choice { at, all, .. } if at == "custom:#112233" && all[0].1 == "Your own colour #112233" && all[1].1 == "Stark gold"));
        for (name, to) in [("Theme", json!("mono")), ("Core", json!("SIMPLE")), ("Opacity", json!(0.5)), ("Name", json!("Hall"))] {
            k.sets(name, &to);
        }
        let look = page(&Id::His("LOOK".into()), &k);
        assert!(matches!(&look.groups[0].rows[0], Row::Choice { at, all, .. } if at == "mono" && all.len() == 2));
        assert!(matches!(&look.groups[0].rows[1], Row::Choice { at, .. } if at == "SIMPLE"));
        assert!(matches!(&look.groups[0].rows[2], Row::Size { at, .. } if *at == 0.5));
        assert!(matches!(&look.groups[0].rows[3], Row::Field { text, .. } if text == "Hall"));
    }

    #[test]
    fn lists_devices_and_colours_say_what_a_touch_does() {
        let mut k = know(&[
            (STATE, json!({ "role": "sir", "lists": [{ "id": "l", "title": "Shopping", "items": [{ "text": "Milk", "done": false }, { "text": "Bread", "done": true }] }], "core": { "colours": { "accent": "#ffffff" } } })),
            (PHONES, json!({ "phones": [{ "id": "a", "label": "iPhone", "here": true, "seen": 5 }, { "id": "b", "label": "iPad", "here": false, "seen": 7 }], "short": true })),
            (THEMES, json!({ "themes": [{ "id": "mono", "label": "MONO", "colours": { "accent": "#ffffff" } }] })),
        ]);
        let lists = page(&Id::Lists, &k);
        assert!(matches!(&lists.groups[0].rows[1], Row::Key { on: Mark::Tick(true), act: Act::Posts { path: "/api/list", body, .. }, .. } if *body == json!({ "id": "l", "index": 1 })));
        // (A touch is seen at once.)
        for (index, is) in [(1, false), (99, false), (1, true)] {
            k.ticks(&json!({ "id": "l", "index": index }));
            assert!(matches!(&page(&Id::Lists, &k).groups[0].rows[1], Row::Key { on: Mark::Tick(on), .. } if *on == is));
        }
        let devices = page(&Id::Devices, &k);
        assert!(matches!(&devices.groups[0].rows[1], Row::Key { more, icon: "ipad", act: Act::Sure { then, .. }, .. } if more == "Last here on day 7" && matches!(&**then, Act::Posts { body, .. } if *body == json!({ "id": "b" }))));
        assert!(names(&devices).contains(&"Log out all the others".to_string()) && devices.groups.last().unwrap().note.contains("short"));
        k.theme = "mono".into();
        let colours = page(&Id::Colours, &k);
        assert!(matches!(&colours.groups[0].rows[..], [Row::Key { on: Mark::None, .. }, Row::Key { on: Mark::Chosen, name, .. }] if name == "Mono"));
        assert_eq!(names(&page(&Id::Lists, &know(&[]))), ["No lists yet."]);
    }

    #[test]
    fn a_dish_is_gone_through() {
        let shown = |now: Value| page(&Id::Cook, &know(&[(COOKING, now)])).groups;
        let none = shown(json!({ "dish": null }));
        assert!(matches!(&none[0].rows[1], Row::Key { act: Act::OrdersWith { before: "Let's cook ", field: "dish", .. }, .. }));
        let dish = |at: u64, timer: Value| json!({ "dish": "Soup", "from": "example.com", "needs": ["200 g carrots", "1 onion"], "steps": ["Cut them.", "Cook for 20 minutes."], "at": at, "timer": timer });
        let key = |groups: &[Group]| groups[1].rows.iter().find_map(|row| match row { Row::Main { name, act: Act::Posts { path: COOKING, body, .. } } => Some((name.clone(), body["action"].as_str().unwrap().to_string())), _ => None }).unwrap();
        let first = shown(dish(0, Value::Null));
        assert_eq!((first[0].title.as_str(), key(&first), first[2].rows.len()), ("Soup", ("First step".into(), "next".into()), 2));
        assert_eq!(first.len(), 4, "nothing to go back to");
        let last = shown(dish(2, json!("20 minutes")));
        assert_eq!((last[0].title.as_str(), key(&last).0.as_str()), ("Soup: step 2 of 2", "Done"));
        assert!(matches!(&last[0].rows[0], Row::Reads { line, large: true } if line == "Cook for 20 minutes."));
        assert!(matches!(&last[2].rows[0], Row::Key { name, .. } if name == "Back a step"));
        assert!(last[0].rows.iter().any(|row| matches!(row, Row::Key { act: Act::Orders(order), .. } if order == "Set a timer for 20 minutes")));
    }

    #[test]
    fn he_interprets_between_two_languages() {
        let page = page(&Id::Interpret, &know(&[]));
        assert_eq!(page.groups.iter().map(|g| g.rows.len()).collect::<Vec<_>>(), [1, 6, 5]);
        assert!(matches!(&page.groups[1].rows[2], Row::Key { name, act: Act::Interprets("German", "Spanish"), .. } if name == "Spanish"));
        assert!(page.groups[0].note.contains("phone"));
    }

    #[test]
    fn a_photo_is_shown_to_him_with_a_question() {
        let know = know(&[]);
        let page = page(&Id::Show, &know);
        assert_eq!(names(&page), ["What is this?", "What does it say?", "Translate it", "Explain it", "Solve it", "Make flashcards of it", "About it", "Take a photo", "Choose a photo"]);
        assert!(matches!(&page.groups[0].rows[2], Row::Key { act: Act::Looks("Translate it"), .. }));
        assert!(names(&super::page(&Id::More, &know)).contains(&"Show him something".to_string()));
    }

    #[test]
    fn his_day_stands_on_one_page() {
        assert_eq!(names(&page(&Id::Today, &know(&[]))), ["One moment."]);
        let day = json!({
            "day": "Monday, 4 January", "weather": "3 °, cloudy",
            "school": { "day": "today", "lessons": [{ "from": "8:00", "to": "9:35", "what": "Physics", "room": "R104", "now": true }, { "from": "9:55", "to": "10:40", "what": "English", "room": "R012", "off": true }, { "from": "10:45", "to": "11:30", "what": "Maths", "room": "R210", "changed": true }] },
            "due": [{ "id": "a", "exam": true, "subject": "Biology", "text": "", "when": "Thu 7 Jan" }, { "id": "b", "exam": false, "subject": "English", "text": "page 12", "when": "tomorrow" }],
            "events": [{ "what": "Dentist", "when": "15:30" }], "reminders": [],
        });
        let shown = page(&Id::Today, &know(&[(TODAY, day)]));
        assert_eq!(names(&shown), ["Monday, 4 January", "8:00–9:35  Physics (now)", "9:55–10:40  English", "10:45–11:30  Maths", "Biology", "English: page 12", "Dentist"]);
        assert_eq!(shown.groups.iter().map(|g| g.title.as_str()).collect::<Vec<_>>(), ["", "School today", "Exams", "Homework", "Calendar"]);
        let is = |row: &Row| if let Row::Fact { is, .. } = row { is.clone() } else { String::new() };
        assert_eq!(shown.groups[1].rows.iter().map(is).collect::<Vec<_>>(), ["R104", "cancelled", "R210, changed"]);
        assert!(matches!(&shown.groups[3].rows[0], Row::Key { on: Mark::Tick(false), act: Act::Posts { path: TODAY, body, .. }, .. } if *body == json!({ "id": "b", "done": true })));
        let empty = page(&Id::Today, &know(&[(TODAY, json!({ "day": "Sunday, 3 January", "weather": null, "school": null, "due": [], "events": [], "reminders": [] }))]));
        assert_eq!(names(&empty), ["Sunday, 3 January", "Nothing stands for today."]);
        // (A guest has no day of Sir's.)
        assert!(names(&page(&Id::More, &know(&[]))).contains(&"Today".to_string()));
        assert!(!names(&page(&Id::More, &know(&[(STATE, json!({ "role": "guest", "name": "Max" }))]))).contains(&"Today".to_string()));
    }

    /// Each part of the Control page, as the PC and the TV say it is.
    #[test]
    fn the_control_page_has_its_parts() {
        let state = json!({ "role": "sir", "music": { "title": "A Song", "artist": "A Band", "playing": true, "position": 61.0, "length": 214.0 }, "board": [{ "id": "weather", "title": "Weather", "on": "iPad", "goes": true }],
            "views": [{ "id": "chess", "title": "Chess" }], "tv": { "there": false, "shows": "cover" }, "telemetry": { "cpu_usage_pct": 12.4, "ram_used_gb": 9.44, "gpu": { "utilization_pct": 3 } }, "protocols": ["Good night"],
            "widgets": [{ "name": "battery", "called": "Battery", "stands": true, "tv": true, "screen": false }], "guardian": { "processes": [{ "name": "a", "cpu_percent": 1.26, "memory_mb": 7 }], "notifications": [{ "timestamp": "2027-01-01T12:34:56Z", "message": "Full" }] } });
        let mut k = know(&[(STATE, state)]);
        let of = |k: &Know| names(&page(&Id::Control, k));
        assert_eq!(of(&k)[..4], ["Music | Windows | TV | PC | Widgets: Music", "A Song", "Previous song | Pause | Next song", "Quieter | Volume | Louder"]);
        k.part = Part::Windows;
        let windows = page(&Id::Control, &k);
        assert!(matches!(&windows.groups[1].rows[0], Row::Key { more, on: Mark::Closes(id), act: Act::Window(..), .. } if more == "On your iPad" && id == "weather"));
        assert!(of(&k).contains(&"Chess".to_string()));
        (k.part, k.wired) = (Part::Tv, true);
        assert!(of(&k).contains(&"Asking the TV".to_string()));
        k.tv = json!({ "known": true, "on": true, "volume": 12, "channels": [{ "name": "ZDF", "number": 2 }], "apps": [{ "name": "Disney Plus", "front": true }] });
        k.turns = Some(false);
        assert!(of(&k).contains(&"Turning it off".to_string()) && !of(&k).contains(&"Turn it off".to_string()));
        k.turns = None;
        assert!(["Your TV is on", "Turn it off", "pad", "TV quieter | Volume 12 | TV louder", "ZDF", "Add a channel"].iter().all(|name| of(&k).contains(&name.to_string())), "{:?}", of(&k));
        k.figures = true;
        assert!(of(&k).contains(&"Live TV | 0 | OK".to_string()) && !of(&k).contains(&"pad".to_string()));
        k.side = Side::Apps;
        assert!(of(&k).contains(&"Disney+".to_string()));
        k.side = Side::Show;
        assert!(of(&k).contains(&"Without the cover".to_string()) && sources(&Id::Control, &k).iter().any(|(path, _)| path == TV_APP));
        k.said.insert(TV_APP.into(), json!({ "tv": "the TV", "on": true, "open": true, "papers": true, "app": false }));
        assert!(of(&k).contains(&"Put him on the TV".to_string()) && !of(&k).contains(&"Sign in at Samsung".to_string()));
        k.said.insert(TV_APP.into(), json!({ "tv": "the TV", "on": true, "open": true, "papers": false, "app": false }));
        assert!(of(&k).contains(&"Sign in at Samsung".to_string()) && of(&k).contains(&"What Samsung shows".to_string()));
        // (Samsung refused it: why stands there, and what it wants once more.)
        k.said.insert(TV_APP.into(), json!({ "tv": "the TV", "on": true, "open": true, "papers": false, "app": false, "ended": "Samsung says no." }));
        let note = page(&Id::Control, &k).groups.last().unwrap().note.clone();
        assert!(note.starts_with("Samsung says no.\n\nSamsung wants"), "{note}");
        k.part = Part::Pc;
        assert!(!of(&k).contains(&"Open the wake relay".to_string()));
        k.said.get_mut(STATE).unwrap()["wake_relay_url"] = json!("https://relay.example/wake");
        assert!(of(&k).contains(&"Open the wake relay".to_string()));
        assert!(of(&k).contains(&"Processor 12 % | Graphics 3 % | Memory, GB 9.4".to_string()) && of(&k).contains(&"Good night".to_string()));
        k.part = Part::Widgets;
        assert!(matches!(&page(&Id::Control, &k).groups[1].rows[0], Row::Tile { tv: (true, Act::Orders(off)), pc: (false, Act::Orders(on)), .. } if off == "Take the battery widget off the TV" && on == "Put the battery widget on my screen"));
        assert_eq!((names(&page(&Id::Runs, &k)), names(&page(&Id::Notices, &k))), (vec!["a".to_string()], vec!["Full".to_string()]));
        // Without the PC: music and his windows, as the phone has them itself.
        let mut alone = know(&[(STATE, json!({ "role": "sir", "inside": true, "views": [{ "id": "chess", "title": "Chess" }] }))]);
        (alone.part, alone.own) = (Part::Tv, true);
        assert_eq!(of(&alone)[..2], ["Music | Windows: Music", "Music plays on this phone"]);
        // … its keys and his playlists go to the player itself, so they need neither the PC nor him.
        alone.said.get_mut(STATE).unwrap()["playlists"] = json!([{ "name": "Gym", "uri": "spotify:playlist:ExamplePlaylistId00000" }]);
        alone.part = Part::Music;
        let groups = page(&Id::Control, &alone).groups;
        assert!(groups.iter().flat_map(|g| &g.rows).any(|row| matches!(row, Row::Key { name, act: Act::Music { cmd: "play", uri, .. }, .. } if name == "Gym" && uri.ends_with("ExamplePlaylistId00000"))));
        assert!(groups.iter().flat_map(|g| &g.rows).any(|row| matches!(row, Row::Keys(keys) if keys.iter().any(|key| matches!(key.act, Act::Music { cmd: "pause", .. })))));
    }
}
