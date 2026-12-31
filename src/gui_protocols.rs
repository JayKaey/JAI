//! The protocol window ("open the protocol window", the admin window's tile): everything that
//! starts by itself, in one place (Sir, 2026-11-21: "the protocol menu should be way more clearly
//! laid out … all existing protocols should get shown there too"). On top a new one in a sentence
//! (`conditions::protocol_of`) and what he heard last. On the left his protocols and the built-in
//! ones, the rules he said aloud ("whenever I clap twice, …") and J.A.I.'s own reactions to two
//! claps and a knock. A protocol reads as 01 STARTS WHEN (a phrase he says, a sound, a program, a
//! time, a friend's PC: any one of them) → 02 ONLY IF (words right after it, music, a game: all
//! of them) → 03 THEN I DO (its steps, all at once unless one says "wait", "tell me" among them)
//! → 04 THE NEXT TIME (a toggle's other steps).
//! `protocols` keeps and runs them, `kit_notes` watches the starts, `conditions` reads what else
//! they ask for, `sound_sense` names sounds.

use super::{strip_ink, strip_muted};
use crate::conditions;
use crate::config::AcousticSettings;
use crate::holo::{self, Face};
use crate::holo_ui;
use crate::kit_notes::{self, When};
use crate::protocols::{self, Protocol, ProtocolStore, Step};
use crate::sound_sense::Sound;
use eframe::egui::{self, vec2, Align, Color32, Frame, Label, Layout, Margin, RichText, Ui, ViewportBuilder, ViewportClass, ViewportCommand, ViewportId};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard};

/// The window's id among his views.
pub(super) const ID: &str = "protocols";
const TITLE: &str = "Protocols // when it happens, I do";
static OPEN: AtomicBool = AtomicBool::new(false);
/// The list's width.
const LIST_W: f32 = 230.0;

/// What is chosen on the left.
#[derive(Clone, Default, PartialEq, Debug)]
enum Chosen {
    /// A new protocol on the form.
    #[default]
    New,
    Protocol(String),
    /// A rule he said aloud, by its key.
    Rule(String),
    /// J.A.I.'s own reactions.
    Claps,
    Knock,
}

/// The kind of start or condition being added.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
enum Adding {
    #[default]
    Nothing,
    Say,
    Sound,
    Camera,
    Program,
    Time,
    Pc,
    Message,
    /// The condition of this number among `IFS`.
    If(usize),
}

/// What a protocol can ask for besides its start: its key, what is typed for it (nothing when
/// empty), and the keys that add it with the condition each makes ("{}" is what is typed).
type Asked = (&'static str, &'static str, &'static [(&'static str, &'static str)]);
const IFS: [Asked; 9] = [
    ("I SAY", "party time", &[("RIGHT AFTER IT", "I say {}")]),
    ("MUSIC", "", &[("PLAYS", "music is playing"), ("DOES NOT PLAY", "no music is playing")]),
    ("A GAME", "", &[("RUNS", "a game is running"), ("DOES NOT RUN", "no game is running")]),
    ("A PROGRAM", "Discord", &[("IS OPEN", "{} is open"), ("IS CLOSED", "{} is closed")]),
    ("A CALL", "", &[("RUNS", "I am in a call"), ("DOES NOT RUN", "I am not in a call")]),
    ("A SWITCH", "party lyrics", &[("IS ON", "{} is on"), ("IS OFF", "{} is off")]),
    ("A TIME", "18:00 to 23:00", &[("BETWEEN THESE", "{}")]),
    ("A DAY", "", &[("ON WEEKDAYS", "on weekdays"), ("AT THE WEEKEND", "at the weekend")]),
    ("CAMERA", "", &[("HEADSET ON", "my headset is on"), ("HEADSET OFF", "my headset is off"), ("STANDING", "I am standing"), ("SITTING", "I am sitting")]),
];

/// A list of steps on the form.
#[derive(Default)]
struct Steps {
    list: Vec<Step>,
    /// What is typed for the next one.
    typed: String,
    /// The step being changed (EDIT): what is typed takes its place.
    editing: Option<usize>,
}

/// The protocol on the form, as it is put together.
#[derive(Default)]
struct Form {
    chosen: Chosen,
    /// On the phone: what was chosen has the screen (else the list has it).
    open: bool,
    /// The protocol as it was put on the form.
    was: Option<Protocol>,
    name: String,
    /// What starts it: phrases he says, and the rest in the rules' words (`kit_notes::when_of`).
    say: Vec<String>,
    when: Vec<String>,
    /// What else must be so (`conditions::if_of`).
    only_if: Vec<String>,
    steps: Steps,
    /// A toggle: what it does every second time.
    toggles: bool,
    next: Steps,
    /// It starts without its line ("Activating the …").
    quiet: bool,
    /// The rule this protocol is made from: dropped once it is saved.
    from_rule: Option<String>,
    adding: Adding,
    /// What is typed for the start or the condition being added.
    typed: String,
    /// A new protocol, as he types it in a sentence.
    sentence: String,
    /// What the last key came to, and whether that is a fault.
    said: (String, bool),
}

static FORM: LazyLock<Mutex<Form>> = LazyLock::new(Mutex::default);

fn form() -> MutexGuard<'static, Form> {
    FORM.lock().unwrap_or_else(|e| e.into_inner())
}

/// What the window works on: the app's own in a session, stand-ins in a test.
struct Desk<'a> {
    store: &'a ProtocolStore,
    /// Engages a protocol by its name.
    run: &'a dyn Fn(String),
    /// J.A.I.'s own sound reactions: read (None) or changed (Some).
    acoustic: &'a dyn Fn(Option<AcousticSettings>) -> AcousticSettings,
}

/// The protocol he asked to see, put on the form as the window next draws.
static WANTED: Mutex<Option<String>> = Mutex::new(None);

pub(super) fn open(at: Option<&str>) {
    if let Some(name) = at {
        *WANTED.lock().unwrap_or_else(|e| e.into_inner()) = Some(name.to_string());
    }
    OPEN.store(true, Ordering::Release);
}

pub(super) fn close() {
    OPEN.store(false, Ordering::Release);
}

pub(super) fn is_open() -> bool {
    OPEN.load(Ordering::Acquire)
}

impl Steps {
    /// A step after the others, in his words, or in place of the one being changed (left as it
    /// was when its words are).
    fn add(&mut self, words: &str) {
        match (self.editing.take(), Step::of_line(words)) {
            (Some(i), Some(step)) if i < self.list.len() => {
                if self.list[i].words() != words.trim() {
                    self.list[i] = step;
                }
            }
            (_, step) => self.list.extend(step),
        }
        self.typed.clear();
    }
}

impl Form {
    /// The form for `p` (None: an empty one for a new protocol).
    fn load(&mut self, p: Option<&Protocol>) {
        let steps = |list: &[Step]| Steps { list: list.to_vec(), ..Steps::default() };
        *self = p.map_or_else(Form::default, |p| Form {
            chosen: Chosen::Protocol(p.name.clone()),
            was: Some(p.clone()),
            name: p.name.clone(),
            say: p.trigger_phrases.clone(),
            when: p.when.clone(),
            only_if: p.only_if.clone(),
            steps: steps(&p.steps),
            toggles: !p.next.is_empty(),
            next: steps(&p.next),
            quiet: p.quiet,
            ..Form::default()
        });
    }

    /// Whether nothing of the protocol on the form has been changed yet.
    fn untouched(&self) -> bool {
        self.was.as_ref().is_some_and(|p| {
            self.name == p.name
                && (&self.say, &self.when, &self.only_if, self.quiet) == (&p.trigger_phrases, &p.when, &p.only_if, p.quiet)
                && self.steps.list == p.steps
                && if self.toggles { self.next.list == p.next } else { p.next.is_empty() }
                && [&self.typed, &self.steps.typed, &self.next.typed].iter().all(|typed| typed.is_empty())
        })
    }

    /// Something else is chosen on the left: what was on the form is let go.
    fn choose(&mut self, chosen: Chosen) {
        *self = Form { chosen, open: true, ..Form::default() };
    }

    /// A start of the kind being added: kept, or why not.
    fn add_start(&mut self, line: &str) -> Result<(), String> {
        let line = line.trim().to_string();
        if line.is_empty() {
            return Err("Type it first.".into());
        }
        if self.adding == Adding::Say {
            if !self.say.contains(&line) {
                self.say.push(line);
            }
        } else {
            if kit_notes::when_of(&line).is_none() {
                return Err(format!("\"{line}\" is no start I know."));
            }
            if !self.when.contains(&line) {
                self.when.push(line);
            }
        }
        self.typed.clear();
        Ok(())
    }

    /// A condition, kept as it is understood, or why not.
    fn add_if(&mut self, line: &str) -> Result<(), String> {
        let line = conditions::if_of(line).ok_or_else(|| format!("\"{line}\" is nothing I can check."))?.line();
        if !self.only_if.contains(&line) {
            self.only_if.push(line);
        }
        self.typed.clear();
        Ok(())
    }
}

/// Keeps the form as a protocol (one named anew replaces the one it was, one without a name gets
/// its own; a rule it was made of is dropped).
fn save(f: &mut Form, store: &ProtocolStore) -> Result<Protocol, String> {
    // (What is typed and not yet added counts, as Enter would have added it.)
    for steps in [&mut f.steps, &mut f.next] {
        let typed = std::mem::take(&mut steps.typed);
        steps.add(&typed);
    }
    let typed = f.typed.trim().to_string();
    match f.adding {
        _ if typed.is_empty() => {}
        Adding::Say => f.add_start(&typed)?,
        Adding::Time => f.add_start(&format!("every day at {typed}"))?,
        Adding::If(i) => f.add_if(&IFS[i].2[0].1.replace("{}", &typed))?,
        _ => return Err(format!("\"{typed}\" is typed, but not added yet: press the key beside it.")),
    }
    if let Some(bad) = f.when.iter().find(|line| kit_notes::when_of(line).is_none()) {
        return Err(format!("\"{bad}\" is no start I know."));
    }
    let next = if f.toggles { f.next.list.clone() } else { Vec::new() };
    let mut p = Protocol { name: f.name.clone(), description: String::new(), trigger_phrases: f.say.clone(), steps: f.steps.list.clone(), next, when: f.when.clone(), only_if: f.only_if.clone(), quiet: f.quiet };
    if p.name.trim().is_empty() && !p.steps.is_empty() {
        p.name = conditions::name_for(&p, store);
    }
    let chosen = match &f.chosen {
        Chosen::Protocol(name) => name.clone(),
        _ => String::new(),
    };
    if f.was.is_some() && store.get(&chosen) != f.was {
        return Err(format!("The {} was changed meanwhile: choose it on the left to see it as it is.", protocols::display_name(&chosen)));
    }
    if let Some(other) = store.get(&p.name).filter(|p| p.name != chosen) {
        return Err(format!("There is a {} already: choose it on the left to change it.", protocols::display_name(&other.name)));
    }
    p.description = store.get(&chosen).map(|p| p.description).unwrap_or_default();
    let saved = store.save(p)?;
    if !chosen.is_empty() && chosen != saved.name {
        store.delete(&chosen);
    }
    if let Some(key) = f.from_rule.take() {
        kit_notes::drop_rule(&key);
    }
    f.chosen = Chosen::Protocol(saved.name.clone());
    f.name = saved.name.clone();
    f.was = Some(saved.clone());
    Ok(saved)
}

/// The sentence he typed as a protocol: kept, and on the form to be changed.
fn make(f: &mut Form, store: &ProtocolStore) {
    let made = conditions::protocol_of(&f.sentence)
        .ok_or_else(|| "First what sets it off, then what I do: \"when I clap twice, open Spotify\".".to_string())
        .and_then(|p| store.save(Protocol { name: conditions::name_for(&p, store), ..p }));
    match made {
        Ok(p) => {
            f.load(Some(&p));
            f.open = true;
            f.said = (format!("The {} is saved. Change what you like below.", protocols::display_name(&p.name)), false);
        }
        Err(e) => f.said = (e, true),
    }
}

pub(super) fn text(ui: &mut Ui, words: impl Into<String>, face: Face, size: f32, colour: Color32) {
    ui.label(RichText::new(words.into()).font(holo::font(face, size)).color(colour));
}

/// Words that are cut to the room left, from the left.
fn cut(ui: &mut Ui, words: &str, face: Face, size: f32, colour: Color32) {
    ui.allocate_ui_with_layout(vec2(ui.available_width(), 20.0), Layout::left_to_right(Align::Center), |ui| {
        ui.add(Label::new(RichText::new(words).font(holo::font(face, size)).color(colour)).truncate());
    });
}

/// Faint words that run over as many lines as they need.
fn note(ui: &mut Ui, words: &str) {
    ui.add(Label::new(RichText::new(words).font(holo::font(Face::Body, 11.5)).color(holo::theme().faint())).wrap());
}

/// Whether Enter was pressed in a line he types into.
fn entered(ui: &Ui, line: &egui::Response) -> bool {
    line.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
}

/// A new protocol in one sentence, and under it what the last key came to, else how a sentence
/// can go.
fn in_a_sentence(ui: &mut Ui, f: &mut Form, desk: &Desk) {
    let t = holo::theme();
    // (A phone held upright has room for the line only under its name.)
    let narrow = crate::gui::far::phone() && ui.available_width() < 500.0;
    if narrow {
        text(ui, "NEW, IN A SENTENCE", Face::Label, 8.5, t.accent());
    }
    holo_ui::keys(ui, |ui| {
        if !narrow {
            text(ui, "NEW, IN A SENTENCE", Face::Label, 8.5, t.accent());
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let made = holo_ui::key(ui, "MAKE IT").clicked();
            let example = if narrow { "when I clap twice, pause the music" } else { "when I clap twice and say party time, play my party playlist" };
            let typed = holo_ui::slot(ui, egui::TextEdit::singleline(&mut f.sentence).hint_text(example).desired_width(f32::INFINITY));
            if (made || entered(ui, &typed)) && !f.sentence.trim().is_empty() {
                make(f, desk.store);
            }
        });
    });
    match &f.said {
        (said, _) if said.is_empty() => note(ui, "Typed here or said aloud: \"when I snap my fingers, play or pause the music\" · \"when Discord starts and no music is playing, open Spotify\" · \"when I clap twice, pause the music, the next time play music\""),
        (said, fault) => drop(ui.add(Label::new(RichText::new(said).font(holo::font(Face::Body, 13.0)).color(if *fault { t.alert() } else { strip_ink() })).wrap())),
    }
}

/// What he heard last and what he took it for (the radar listens for every sound while this
/// shows).
fn hearing(ui: &mut Ui) {
    let t = holo::theme();
    let heard = crate::sound_sense::recent();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        text(ui, "I HEAR", Face::Label, 8.5, t.accent());
        if heard.is_empty() {
            text(ui, "nothing yet. Clap twice, knock or snap your fingers to see what I make of it.", Face::Body, 12.5, strip_muted());
        }
        for h in heard.iter().take(2) {
            text(ui, &h.at, Face::Mono, 11.0, t.faint());
            text(ui, &h.what, Face::Body, 12.5, if h.sound { strip_ink() } else { strip_muted() });
            if !h.detail.is_empty() {
                text(ui, format!("({})", h.detail), Face::Body, 11.5, t.faint());
            }
        }
        if !crate::sound_sense::available() {
            text(ui, "· without the sound model I know claps and knocks by their shape alone", Face::Body, 11.5, t.faint());
        }
    });
}

/// How a protocol starts, in a line of the list.
fn starts(p: &Protocol) -> String {
    let mut parts: Vec<String> = p.trigger_phrases.iter().take(1).map(|s| format!("\"{s}\"")).collect();
    parts.extend(p.when.iter().take(2).cloned());
    if parts.is_empty() {
        parts.push("by its name".into());
    }
    if !p.only_if.is_empty() {
        parts.push(format!("if {}", p.only_if.join(", ")));
    }
    if !p.next.is_empty() {
        parts.push("a toggle".into());
    }
    if protocols::built_in(&p.name) {
        parts.insert(0, "built in".into());
    }
    parts.join(" · ")
}

/// What of his own waits on a sound (a rule's order, a protocol's name): it takes the place of
/// J.A.I.'s own reaction to it.
fn his_own(sound: Sound, rules: &[(String, When, String)], all: &[Protocol]) -> Option<String> {
    let when = When::Hears(sound);
    rules
        .iter()
        .find(|(_, w, _)| *w == when)
        .map(|(_, _, then)| then.clone())
        .or_else(|| all.iter().find(|p| p.when.iter().any(|line| kit_notes::when_of(line).as_ref() == Some(&when))).map(|p| protocols::display_name(&p.name)))
}

fn list(ui: &mut Ui, f: &mut Form, desk: &Desk, rules: &[(String, When, String)], all: &[Protocol]) {
    let t = holo::theme();
    if holo_ui::key(ui, "NEW PROTOCOL").clicked() {
        f.load(None);
        f.open = true;
    }
    ui.add_space(4.0);
    let entry = |ui: &mut Ui, name: &str, under: &str, on: bool| -> bool {
        let clicked = holo_ui::item(ui, name, on).clicked();
        ui.horizontal(|ui| {
            ui.add_space(10.0);
            cut(ui, under, Face::Body, 11.5, t.faint());
        });
        clicked
    };
    crate::holo_block::faded(ui, egui::ScrollArea::vertical().id_salt("protocol_list").auto_shrink([false; 2]), |ui| {
        holo_ui::head(ui, "PROTOCOLS");
        for p in all {
            if entry(ui, &protocols::display_name(&p.name), &starts(p), f.chosen == Chosen::Protocol(p.name.clone())) {
                f.load(Some(p));
                f.open = true;
            }
        }
        ui.add_space(6.0);
        holo_ui::head(ui, "SAID ALOUD");
        if rules.is_empty() {
            ui.horizontal(|ui| {
                ui.add_space(10.0);
                ui.add(Label::new(RichText::new("None yet. Say \"whenever I clap twice, open Spotify\".").font(holo::font(Face::Body, 11.5)).color(t.faint())).wrap());
            });
        }
        for (key, when, then) in rules {
            if entry(ui, &when.line(), &format!("→ {then}"), f.chosen == Chosen::Rule(key.clone())) {
                f.choose(Chosen::Rule(key.clone()));
            }
        }
        ui.add_space(6.0);
        holo_ui::head(ui, "MY OWN");
        let a = (desk.acoustic)(None);
        let claps = match his_own(Sound::Claps(2), rules, all) {
            Some(yours) => format!("yours instead: {yours}"),
            None if !a.double_clap => "off".into(),
            None if a.clap_action == "toggle_music" => "→ music on or off".into(),
            None => "→ I listen".into(),
        };
        if entry(ui, "Two claps", &claps, f.chosen == Chosen::Claps) {
            f.choose(Chosen::Claps);
        }
        let knock = match his_own(Sound::Knock, rules, all) {
            Some(yours) => format!("yours instead: {yours}"),
            None if !a.knock_alert => "off".into(),
            None if a.knock_only_with_music => "→ I tell you, while music plays".into(),
            None => "→ I tell you".into(),
        };
        if entry(ui, "Knocking", &knock, f.chosen == Chosen::Knock) {
            f.choose(Chosen::Knock);
        }
    });
}

/// A start or a step on the form: its tag, its words, and X to take it away (true).
pub(super) fn row(ui: &mut Ui, tag: &str, words: &str) -> bool {
    let t = holo::theme();
    ui.horizontal(|ui| {
        ui.add_sized([70.0, 22.0], Label::new(RichText::new(tag).font(holo::font(Face::Label, 8.0)).color(t.accent())));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let gone = holo_ui::key(ui, "X").clicked();
            cut(ui, words, Face::Body, 13.0, strip_ink());
            gone
        })
        .inner
    })
    .inner
}

/// The kind of a start, for its tag.
fn kind(line: &str) -> &'static str {
    match kit_notes::when_of(line) {
        Some(When::Hears(_)) => "SOUND",
        Some(When::Sees(_)) => "CAMERA",
        Some(When::Starts(_) | When::Closes(_)) => "PROGRAM",
        Some(When::At(..) | When::On(..) | When::Every(_)) => "TIME",
        Some(When::Pc(..)) => "PC",
        Some(When::Writes(_)) => "MESSAGE",
        None => "?",
    }
}

/// What can be added: the kind he chooses is asked for under it.
fn kinds(ui: &mut Ui, f: &mut Form, all: impl Iterator<Item = (Adding, &'static str)>) {
    holo_ui::keys(ui, |ui| {
        text(ui, "ADD", Face::Label, 8.0, strip_muted());
        for (adding, label) in all {
            if holo_ui::key_on(ui, label, f.adding == adding).clicked() {
                f.adding = if f.adding == adding { Adding::Nothing } else { adding };
                f.typed.clear();
            }
        }
    });
}

/// The line to type a start or a condition into: whether Enter was pressed in it.
fn slot(ui: &mut Ui, typed: &mut String, hint: &str) -> bool {
    let line = holo_ui::slot(ui, egui::TextEdit::singleline(typed).hint_text(hint).desired_width(180.0));
    entered(ui, &line)
}

/// What else must be so for it to start by itself.
fn only_if(ui: &mut Ui, f: &mut Form) {
    let mut gone = None;
    for (i, line) in f.only_if.iter().enumerate() {
        if row(ui, "IF", line) {
            gone = Some(i);
        }
    }
    if let Some(i) = gone {
        f.only_if.remove(i);
    }
    kinds(ui, f, IFS.iter().enumerate().map(|(i, (label, ..))| (Adding::If(i), *label)));
    let Adding::If(i) = f.adding else { return };
    let (_, hint, keys) = IFS[i];
    let mut line = None;
    ui.horizontal_wrapped(|ui| {
        let mut entered = !hint.is_empty() && slot(ui, &mut f.typed, hint);
        for (key, made) in keys {
            // (Enter is the first key.)
            if holo_ui::key(ui, *key).clicked() || std::mem::take(&mut entered) {
                line = Some(made.replace("{}", f.typed.trim()));
            }
        }
    });
    if let Some(line) = line {
        let untyped = !hint.is_empty() && f.typed.trim().is_empty();
        f.said = match if untyped { Err("Type it in the line first.".to_string()) } else { f.add_if(&line) } {
            Ok(()) => Default::default(),
            Err(e) => (e, true),
        };
    }
}

fn starts_when(ui: &mut Ui, f: &mut Form) {
    let t = holo::theme();
    let mut gone = None;
    for (i, phrase) in f.say.iter().enumerate() {
        if row(ui, "YOU SAY", &format!("\"{phrase}\"")) {
            gone = Some((true, i));
        }
    }
    for (i, line) in f.when.iter().enumerate() {
        if row(ui, kind(line), line) {
            gone = Some((false, i));
        }
    }
    match gone {
        Some((true, i)) => drop(f.say.remove(i)),
        Some((false, i)) => drop(f.when.remove(i)),
        None => {}
    }
    if !f.name.trim().is_empty() {
        ui.horizontal(|ui| {
            ui.add_space(76.0);
            text(ui, format!("and always: \"engage the {} protocol\"", f.name.trim().trim_end_matches(" protocol")), Face::Body, 11.5, t.faint());
        });
    }
    ui.add_space(2.0);
    kinds(ui, f, [(Adding::Say, "A PHRASE"), (Adding::Sound, "A SOUND"), (Adding::Camera, "CAMERA"), (Adding::Program, "A PROGRAM"), (Adding::Time, "A TIME"), (Adding::Pc, "A FRIEND'S PC"), (Adding::Message, "A MESSAGE")].into_iter());
    let mut line: Option<String> = None;
    match f.adding {
        Adding::Nothing | Adding::If(_) => {}
        Adding::Say => {
            ui.horizontal(|ui| {
                let entered = slot(ui, &mut f.typed, "wake up, daddy's home");
                if holo_ui::key(ui, "ADD").clicked() || entered {
                    line = Some(f.typed.clone());
                }
            });
        }
        Adding::Camera => {
            ui.horizontal_wrapped(|ui| {
                for event in crate::room_camera::Event::ALL {
                    if holo_ui::key(ui, event.words().to_uppercase()).clicked() {
                        line = Some(event.words().to_owned());
                    }
                }
            });
        }
        Adding::Sound => {
            ui.horizontal_wrapped(|ui| {
                for sound in Sound::ALL {
                    if holo_ui::key(ui, sound.words().to_uppercase()).clicked() {
                        line = Some(kit_notes::capitalised(sound.words()));
                    }
                }
            });
        }
        Adding::Program => {
            ui.horizontal(|ui| {
                slot(ui, &mut f.typed, "Minecraft");
                for (key, verb) in [("STARTS", "starts"), ("CLOSES", "closes")] {
                    if holo_ui::key(ui, key).clicked() {
                        line = Some(format!("{} {verb}", f.typed.trim()));
                    }
                }
            });
        }
        Adding::Time => {
            ui.horizontal(|ui| {
                let entered = slot(ui, &mut f.typed, "7:30");
                if holo_ui::key(ui, "EVERY DAY AT THIS TIME").clicked() || entered {
                    line = Some(format!("every day at {}", f.typed.trim()));
                }
            });
        }
        Adding::Pc => {
            ui.horizontal_wrapped(|ui| {
                slot(ui, &mut f.typed, "Max");
                for (key, verb) in [("COMES ONLINE", "comes online"), ("GOES OFFLINE", "goes offline"), ("STARTS A GAME", "starts a game"), ("STOPS PLAYING", "stops playing")] {
                    if holo_ui::key(ui, key).clicked() {
                        line = Some(format!("{} {verb}", f.typed.trim()));
                    }
                }
            });
        }
        // A WhatsApp message (he is linked in the WhatsApp settings): from someone, as Sir calls
        // them or as they are saved, or from anyone.
        Adding::Message => {
            ui.horizontal_wrapped(|ui| {
                slot(ui, &mut f.typed, "Mom");
                if holo_ui::key(ui, "MESSAGES ME").clicked() {
                    line = Some(format!("{} messages me", f.typed.trim()));
                }
                if holo_ui::key(ui, "ANYONE DOES").clicked() {
                    f.typed = "Someone".into();
                    line = Some("Someone messages me".into());
                }
            });
        }
    }
    if let Some(line) = line {
        let unnamed = matches!(f.adding, Adding::Program | Adding::Time | Adding::Pc | Adding::Message) && f.typed.trim().is_empty();
        f.said = match if unnamed { Err("Type it in the line first.".to_string()) } else { f.add_start(&line) } {
            Ok(()) => (String::new(), false),
            Err(e) => (e, true),
        };
    }
}

fn then_i_do(ui: &mut Ui, steps: &mut Steps, on_a_message: bool) {
    let t = holo::theme();
    let last = steps.list.len();
    let mut moved: Option<(usize, i32)> = None;
    let mut edit: Option<usize> = None;
    for (i, step) in steps.list.iter().enumerate() {
        let said = step.words();
        let words = match (kit_notes::is_tell_me(&said), kit_notes::is_read_out(&said) && on_a_message) {
            (true, _) => "Tell me what happened",
            (_, true) => "Read the message out",
            _ => "",
        };
        let words = match words {
            "" => said,
            says if kit_notes::insists(&said) => format!("{says}, whatever mode I am in"),
            says => says.to_string(),
        };
        ui.horizontal(|ui| {
            ui.add_sized([26.0, 22.0], Label::new(RichText::new(format!("{:02}", i + 1)).font(holo::font(Face::Figure, 13.0)).color(t.accent())));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if holo_ui::key(ui, "X").clicked() {
                    moved = Some((i, 0));
                }
                if holo_ui::key_on(ui, "EDIT", steps.editing == Some(i)).clicked() {
                    edit = Some(i);
                }
                // (A key a step has no use for leaves its room, so the keys stand in columns.)
                for (shown, label, by) in [(i + 1 < last, "DOWN", 1), (i > 0, "UP", -1)] {
                    if !shown {
                        ui.add_space(crate::holo_kit::key_width(ui.painter(), label) + ui.spacing().item_spacing.x);
                    } else if holo_ui::key(ui, label).clicked() {
                        moved = Some((i, by));
                    }
                }
                cut(ui, &words, Face::Body, 13.0, strip_ink());
            });
        });
    }
    // (Its words go into the line below, to be changed there; a step moved or taken out ends it.)
    if let Some(i) = edit {
        steps.typed = steps.list[i].words();
        steps.editing = Some(i);
    }
    match moved {
        Some((i, 0)) => drop(steps.list.remove(i)),
        Some((i, by)) => steps.list.swap(i, (i as i32 + by) as usize),
        None => {}
    }
    // (Left in the line, its words were added once more when the protocol was saved.)
    if moved.is_some() && steps.editing.take().is_some() {
        steps.typed.clear();
    }
    ui.horizontal_wrapped(|ui| {
        let typed = holo_ui::slot(ui, egui::TextEdit::singleline(&mut steps.typed).hint_text("open Spotify").desired_width(240.0));
        if (holo_ui::key(ui, if steps.editing.is_some() { "CHANGE" } else { "ADD STEP" }).clicked() || entered(ui, &typed)) && !steps.typed.trim().is_empty() {
            let typed = std::mem::take(&mut steps.typed);
            steps.add(&typed);
        }
        if holo_ui::key(ui, "TELL ME").clicked() {
            steps.add("tell me");
        }
        if holo_ui::key(ui, "MUSIC ON / OFF").clicked() {
            steps.add("play or pause the music");
        }
        if on_a_message && holo_ui::key(ui, "READ IT OUT").clicked() {
            steps.add("read it out");
        }
    });
    // What he says of a message, said whatever mode he is in ("always tell me").
    let says = |step: &Step| kit_notes::is_tell_me(&step.words()) || kit_notes::is_read_out(&step.words());
    if on_a_message && steps.list.iter().any(says) {
        let mut always = steps.list.iter().any(|step| says(step) && kit_notes::insists(&step.words()));
        if holo_ui::toggle(ui, &mut always, "I say it even while I am silent or not listening").changed() {
            for step in steps.list.iter_mut().filter(|step| says(step)) {
                let order = kit_notes::bare(&step.words()).0;
                *step = Step { tool: protocols::ORDER.to_string(), args: serde_json::json!({ "order": if always { format!("always {order}") } else { order } }) };
            }
        }
    }
}

fn editor(ui: &mut Ui, f: &mut Form, desk: &Desk) {
    let t = holo::theme();
    holo_ui::head(ui, "NAME");
    ui.horizontal(|ui| {
        holo_ui::slot(ui, egui::TextEdit::singleline(&mut f.name).hint_text("or I find one for it").desired_width(240.0));
        if matches!(&f.chosen, Chosen::Protocol(name) if protocols::built_in(name)) {
            text(ui, "BUILT IN · yours to change", Face::Label, 8.0, t.faint());
        }
    });
    ui.add_space(8.0);
    holo_ui::head(ui, "01  STARTS WHEN  ·  ANY ONE OF THESE");
    starts_when(ui, f);
    ui.add_space(8.0);
    holo_ui::head(ui, "02  ONLY IF  ·  ALL OF THESE");
    only_if(ui, f);
    note(ui, "So one start can do different things: two claps play music, two claps and \"party time\" do something else. The one that asks for most runs. Nothing is asked when you name the protocol yourself.");
    ui.add_space(8.0);
    holo_ui::head(ui, "03  THEN I DO  ·  ALL AT ONCE");
    let on_a_message = f.when.iter().any(|line| kind(line) == "MESSAGE");
    then_i_do(ui, &mut f.steps, on_a_message);
    note(ui, "Anything you would say to me: \"play my rock playlist\", \"tell Max's PC to open Minecraft\". \"Wait 10 seconds\" holds back the steps after it.");
    ui.add_space(6.0);
    holo_ui::toggle(ui, &mut f.toggles, "A toggle: the next time I do something else");
    if f.toggles {
        ui.add_space(4.0);
        holo_ui::head(ui, "04  THE NEXT TIME  ·  INSTEAD OF 03");
        then_i_do(ui, &mut f.next, on_a_message);
    }
    let mut speaks = !f.quiet;
    let line = protocols::activating(if f.name.trim().is_empty() { "new" } else { &f.name });
    if holo_ui::toggle(ui, &mut speaks, format!("I say \"{line}\" as it starts")).changed() {
        f.quiet = !speaks;
    }
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        if holo_ui::key(ui, "SAVE").clicked() {
            f.said = match save(f, desk.store) {
                Ok(_) => ("Saved.".into(), false),
                Err(e) => (e, true),
            };
        }
        if holo_ui::key(ui, "RUN NOW").clicked() {
            f.said = match save(f, desk.store) {
                Ok(p) => {
                    (desk.run)(p.name.clone());
                    (format!("The {} is engaged.", protocols::display_name(&p.name)), false)
                }
                Err(e) => (e, true),
            };
        }
        if let Chosen::Protocol(name) = f.chosen.clone() {
            if holo_ui::key_alert(ui, "DELETE").clicked() {
                desk.store.delete(&name);
                f.load(None);
                f.said = (format!("The {} is gone.", protocols::display_name(&name)), false);
            }
        }
    });
}

/// A rule he said aloud: when, then, and making it a protocol (more steps, other starts).
fn rule_view(ui: &mut Ui, f: &mut Form, rules: &[(String, When, String)], key: &str) {
    let Some((_, when, then)) = rules.iter().find(|(k, ..)| k == key) else {
        f.choose(Chosen::New);
        return;
    };
    holo_ui::head(ui, "A RULE YOU SAID ALOUD");
    let what = if kit_notes::is_tell_me(then) { format!("Tell you: \"{}\"", when.news()) } else { then.clone() };
    for (tag, words) in [("WHEN", when.line()), ("THEN I", what)] {
        ui.horizontal(|ui| {
            ui.add_sized([70.0, 22.0], Label::new(RichText::new(tag).font(holo::font(Face::Label, 8.0)).color(holo::theme().accent())));
            cut(ui, &words, Face::Body, 13.0, strip_ink());
        });
    }
    ui.add_space(4.0);
    ui.add(Label::new(RichText::new("Made by voice: \"whenever …, …\". As a protocol it can do more than one thing and start in more ways.").font(holo::font(Face::Body, 12.0)).color(strip_muted())).wrap());
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if holo_ui::key(ui, "MAKE IT A PROTOCOL").clicked() {
            f.load(None);
            f.open = true;
            f.when = vec![when.line()];
            f.steps.add(then);
            f.from_rule = Some(key.to_string());
            f.said = ("SAVE, and the rule becomes this protocol.".into(), false);
        }
        if holo_ui::key_alert(ui, "DELETE").clicked() {
            kit_notes::drop_rule(key);
            f.choose(Chosen::New);
            f.said = ("The rule is gone.".into(), false);
        }
    });
}

/// J.A.I.'s own reaction to two claps or a knock: on or off, what it does, how keen his ears are.
fn reaction(ui: &mut Ui, f: &Form, desk: &Desk, rules: &[(String, When, String)], all: &[Protocol]) {
    let mut a = (desk.acoustic)(None);
    let before = a.clone();
    let sound = if f.chosen == Chosen::Claps { Sound::Claps(2) } else { Sound::Knock };
    if sound == Sound::Claps(2) {
        holo_ui::head(ui, "TWO CLAPS  ·  MY OWN");
        holo_ui::toggle(ui, &mut a.double_clap, "When you clap twice, with quiet before and after, I react");
        ui.horizontal(|ui| {
            text(ui, "THEN I", Face::Label, 8.0, strip_muted());
            if holo_ui::key_on(ui, "LISTEN", a.clap_action != "toggle_music").clicked() {
                a.clap_action = "wake".into();
            }
            if holo_ui::key_on(ui, "PLAY OR PAUSE THE MUSIC", a.clap_action == "toggle_music").clicked() {
                a.clap_action = "toggle_music".into();
            }
        });
    } else {
        holo_ui::head(ui, "KNOCKING  ·  MY OWN");
        holo_ui::toggle(ui, &mut a.knock_alert, "When someone knocks, I tell you, a little louder over the music");
        holo_ui::toggle(ui, &mut a.knock_only_with_music, "Only while music plays (you might not hear it then)");
    }
    ui.add_space(6.0);
    ui.add(holo_ui::Slider::new(&mut a.sensitivity, 0.5..=2.0).text("how keen my ears are"));
    ui.add_space(6.0);
    let yours = match his_own(sound, rules, all) {
        Some(yours) => format!("Yours takes its place now: {yours}."),
        None => format!("A rule or a protocol of yours for \"{}\" takes its place.", sound.words()),
    };
    let model = if crate::sound_sense::available() { " I tell typing, a tap on the desk and music apart from it." } else { "" };
    ui.add(Label::new(RichText::new(format!("{yours}{model}")).font(holo::font(Face::Body, 12.0)).color(strip_muted())).wrap());
    if a != before {
        (desk.acoustic)(Some(a));
    }
}

/// The window's inside: a new one in a sentence and what he hears on top, everything that starts
/// by itself on the left, the one chosen on the right.
fn body(ui: &mut Ui, desk: &Desk) {
    crate::sound_sense::watch();
    let mut f = form();
    // ("Edit the gaming protocol"; one he has not got yet comes up new, by that name.)
    if let Some(name) = WANTED.lock().unwrap_or_else(|e| e.into_inner()).take() {
        let found = desk.store.get(&name);
        f.load(found.as_ref());
        f.open = true;
        if found.is_none() {
            f.name = name;
        }
    }
    // (Changed by word meanwhile: a form he has not touched shows it as it is now.)
    if f.untouched() {
        let now = desk.store.get(&f.name);
        if now != f.was {
            let (sentence, open) = (std::mem::take(&mut f.sentence), f.open);
            f.load(now.as_ref());
            (f.sentence, f.open) = (sentence, open);
        }
    }
    let (rules, mut all) = (kit_notes::rules(), desk.store.list());
    // (Sir's own stand first.)
    all.sort_by_key(|p| protocols::built_in(&p.name));
    // (A long THEN I DO runs past the window's foot: it has a scroll of its own, top to bottom like the list.)
    let side = |ui: &mut Ui, f: &mut Form| {
        crate::holo_block::faded(ui, egui::ScrollArea::vertical().id_salt("protocol_side").auto_shrink([false; 2]), |ui| match f.chosen.clone() {
            Chosen::Rule(key) => rule_view(ui, f, &rules, &key),
            Chosen::Claps | Chosen::Knock => reaction(ui, f, desk, &rules, &all),
            Chosen::New | Chosen::Protocol(_) => editor(ui, f, desk),
        });
    };
    // On the phone the list and what is chosen take turns.
    if super::far::narrow() {
        if f.open {
            if holo_ui::key(ui, "ALL PROTOCOLS").clicked() {
                f.open = false;
            }
            holo_ui::rule(ui);
            side(ui, &mut f);
        } else {
            in_a_sentence(ui, &mut f, desk);
            holo_ui::rule(ui);
            list(ui, &mut f, desk, &rules, &all);
        }
        return;
    }
    in_a_sentence(ui, &mut f, desk);
    ui.add_space(2.0);
    if super::far::tv() {
        list(ui, &mut f, desk, &rules, &all);
        return;
    }
    hearing(ui);
    holo_ui::rule(ui);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(LIST_W);
            list(ui, &mut f, desk, &rules, &all);
        });
        ui.add_space(14.0);
        ui.vertical(|ui| side(ui, &mut f));
    });
}

/// The protocol window while it is open (a window of its own; a block on the board in a session
/// without windows).
pub(super) fn show(ctx: &egui::Context, app: &crate::app::Jai, rt: &tokio::runtime::Handle) {
    let viewport = ViewportId::from_hash_of("jai_protocols");
    // (Closed while it was its own window: it plays its exit first.)
    if !super::detached_keep(ctx, ID, viewport, is_open()) {
        crate::hud_dock::forget(ID);
        return;
    }
    let store = app.tools().protocols.clone();
    let (tools, rt) = (app.tools().clone(), rt.clone());
    let run = move |name: String| {
        let tools = tools.clone();
        rt.spawn(async move {
            // (No turn of his says its line: the tool does.)
            let _ = tools.execute("manage_stark_protocol", &serde_json::json!({ "action": "execute_protocol", "protocol_name": name, "announce": true })).await;
        });
    };
    let app = app.clone();
    let acoustic = move |set: Option<AcousticSettings>| {
        if let Some(a) = set {
            app.config().update(|c| c.acoustic = a.clone());
            app.set_acoustic(&a);
        }
        app.config().read(|c| c.acoustic.clone())
    };
    if !crate::hud_dock::adopt(ID) {
        if super::hud_block_window(ctx, ID, TITLE, [860.0, 640.0], |ui| body(ui, &Desk { store: &store, run: &run, acoustic: &acoustic })).close {
            close();
        }
        return;
    }
    let builder = ViewportBuilder::default().with_title("Protocols — J.A.I.").with_app_id("jai").with_inner_size([900.0, 680.0]).with_min_inner_size([720.0, 520.0]).with_decorations(false);
    let builder = super::for_test_session(builder);
    ctx.show_viewport_deferred(viewport, builder, move |ctx, class| {
        crate::crash_guard::guard("protocols", || {
            if ctx.input(|i| i.viewport().close_requested()) || (!is_open() && !super::detached_leaving(ctx)) {
                close();
                ctx.send_viewport_cmd(ViewportCommand::Visible(false));
                ctx.request_repaint_of(ViewportId::ROOT);
                return;
            }
            // (What he hears is shown as it comes.)
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
            let desk = Desk { store: &store, run: &run, acoustic: &acoustic };
            if class == ViewportClass::Embedded {
                egui::Window::new("Protocols").show(ctx, |ui| body(ui, &desk));
            } else {
                egui::CentralPanel::default().frame(Frame::none().fill(super::block_slate()).inner_margin(Margin::same(14.0))).show(ctx, |ui| {
                    if super::detached_title_bar(ui, ctx, ID, TITLE) {
                        close();
                    }
                    body(ui, &desk);
                });
                super::paint_window_border(ctx);
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::visual_ui_verifier::{self as visual, Stage};

    fn desk_with<'a>(store: &'a ProtocolStore, acoustic: &'a dyn Fn(Option<AcousticSettings>) -> AcousticSettings) -> Desk<'a> {
        Desk { store, run: &|_| {}, acoustic }
    }

    /// Changed by word while the window showed the older one: SAVE and RUN NOW put the old one back.
    #[test]
    fn a_form_never_overwrites_what_was_changed_by_word() {
        let store = ProtocolStore::in_memory();
        let say = |words: &str| Step::of_line(words).unwrap();
        let evening = |steps: Vec<Step>| Protocol { name: "evening".into(), steps, ..Protocol::default() };
        let mut f = Form::default();
        f.load(Some(&store.save(evening(vec![say("dim the lights")])).unwrap()));
        assert!(f.untouched() && save(&mut f, &store).is_ok() && f.untouched());
        store.save(evening(vec![say("dim the lights"), say("play JaysRock")])).unwrap();
        assert!(save(&mut f, &store).unwrap_err().contains("changed meanwhile"));
        assert_eq!(store.get("evening").unwrap().steps.len(), 2);
        f.quiet = true;
        assert!(!f.untouched(), "what he changed on the form stays on it");
    }

    /// SAVE keeps what he put together (a start it does not know is refused), a step typed and
    /// not added counts, a new name replaces the old one, another protocol's name is not taken
    /// over, and a sound is a start.
    #[test]
    fn the_form_saves_a_protocol_as_he_put_it_together() {
        let store = ProtocolStore::in_memory();
        let mut f = Form::default();
        f.name = "Wake up".into();
        f.adding = Adding::Say;
        // (A phrase no other test says: the table of phrases is the whole process's.)
        f.add_start("lights up max is here").unwrap();
        f.adding = Adding::Pc;
        f.add_start("Max comes online").unwrap();
        assert!(f.add_start("banana").unwrap_err().contains("\"banana\""));
        f.adding = Adding::Sound;
        f.add_start(&kit_notes::capitalised(Sound::Knock.words())).unwrap();
        f.steps.add("open Spotify");
        f.steps.add("tell me");
        f.steps.typed = "play my rock playlist".into();
        // (His switch: it starts without its line.)
        f.quiet = true;
        let p = save(&mut f, &store).unwrap();
        assert_eq!((p.name.as_str(), p.trigger_phrases.as_slice(), p.when.as_slice(), p.steps.len(), p.quiet), ("wake up", ["lights up max is here".to_string()].as_slice(), ["Max comes online".to_string(), "Someone knocks".to_string()].as_slice(), 3, true));
        assert!(p.steps.iter().all(|s| s.tool == protocols::ORDER));
        assert!(f.steps.typed.is_empty(), "the typed step was added");
        f.name = "welcome".into();
        save(&mut f, &store).unwrap();
        assert!(store.get("wake up").is_none() && store.get("welcome").is_some(), "renamed, not copied");
        f.name = "gaming".into();
        assert!(save(&mut f, &store).unwrap_err().contains("Gaming Protocol already"));
        let mut loaded = Form::default();
        loaded.load(store.get("welcome").as_ref());
        assert_eq!((loaded.say.len(), loaded.when.len(), loaded.steps.list.iter().map(Step::words).collect::<Vec<_>>(), loaded.quiet), (1, 2, vec!["open Spotify".to_string(), "tell me".into(), "play my rock playlist".into()], true));
        assert!(store.delete("welcome"));
    }

    /// Sir, 2026-12-11: a protocol that asks for more than its start, one that toggles, one in a
    /// sentence. Those without a name find their own.
    #[test]
    fn the_form_keeps_conditions_toggles_and_a_sentence() {
        let store = ProtocolStore::in_memory();
        let mut f = Form { when: vec!["I clap twice".into()], toggles: true, ..Form::default() };
        assert!(f.add_if("banana").unwrap_err().contains("\"banana\""));
        f.add_if("I say Party time").unwrap();
        f.add_if("music is playing").unwrap();
        f.steps.add("open Spotify");
        f.next.typed = "close Spotify".into();
        let p = save(&mut f, &store).unwrap();
        assert_eq!((p.name.as_str(), p.only_if.join(" + "), p.steps.len(), p.next.iter().map(Step::words).collect::<Vec<_>>()), ("party time", "I say \"party time\" + music is playing".to_string(), 1, vec!["close Spotify".to_string()]));
        f.load(Some(&p));
        assert!(f.toggles && f.only_if == p.only_if && f.next.list == p.next);
        assert_eq!(starts(&p), "I clap twice · if I say \"party time\", music is playing · a toggle");
        f.toggles = false;
        assert!(save(&mut f, &store).unwrap().next.is_empty(), "his switch is off");
        (f.adding, f.typed) = (Adding::Program, "Minecraft".into());
        assert!(save(&mut f, &store).is_err(), "it starts, or it closes?");
        (f.adding, f.typed) = (Adding::If(0), "hurry".into());
        let p = save(&mut f, &store).unwrap();
        assert!(p.only_if.contains(&"I say \"hurry\"".to_string()), "{:?}", p.only_if);
        f.sentence = "when I snap my fingers, play or pause the music".into();
        make(&mut f, &store);
        assert_eq!((f.name.as_str(), f.when.join(" + "), f.steps.list.len(), f.said.1), ("finger snap", "I snap my fingers".to_string(), 1, false));
        f.sentence = "what a nice day".into();
        make(&mut f, &store);
        assert!(f.said.1 && f.name == "finger snap", "nothing is lost over a sentence that is none");
        for (key, hint, keys) in IFS {
            assert!(keys.iter().all(|(_, made)| conditions::if_of(&made.replace("{}", hint)).is_some()), "{key}");
        }
    }

    /// A built-in step reads as what it does, never as a tool and its arguments.
    #[test]
    fn a_built_in_step_reads_in_plain_words() {
        let store = ProtocolStore::in_memory();
        let gaming = store.get("gaming").expect("the built-in gaming protocol");
        let words: Vec<String> = gaming.steps.iter().map(Step::words).collect();
        assert!(words.iter().all(|w| !w.contains('{') && !w.contains('_')), "{words:?}");
        assert!(words.iter().any(|w| w == "Set the volume to 40 %"), "{words:?}");
        assert!(protocols::built_in("gaming") && !protocols::built_in("door watch"));
    }

    /// The window whole: how it works, what he heard, every protocol, the rules said aloud and
    /// his own reactions on the left, a protocol with a sound among its starts on the right.
    #[test]
    fn the_protocol_window_shows_everything_that_starts_by_itself() {
        let _look = crate::holo_theme::look_for_pictures();
        let _kit = crate::kit::test_lock();
        let _heard = crate::sound_sense::test_lock();
        let store = ProtocolStore::in_memory();
        let settings = Mutex::new(AcousticSettings::default());
        let acoustic = |set: Option<AcousticSettings>| {
            if let Some(a) = set {
                *settings.lock().unwrap() = a;
            }
            settings.lock().unwrap().clone()
        };
        kit_notes::rule(&serde_json::json!({"action": "add", "when": {"kind": "hears", "sound": "clap2"}, "then": "open Spotify"})).unwrap();
        crate::sound_sense::note(crate::acoustic_radar::AcousticEvent::Knock { count: 3 }, Some(Sound::Knock), None);
        form().load(Some(&store.save(Protocol {
            name: "door watch".into(),
            trigger_phrases: vec!["who is at the door".into()],
            when: vec!["Someone knocks".into(), "Max comes online".into()],
            steps: ["tell me", "pause the music", "tell Max's PC to open Minecraft"].iter().filter_map(|l| Step::of_line(l)).collect(),
            ..Protocol::default()
        }).unwrap()));
        form().said = ("Saved.".into(), false);
        let mut stage = Stage::new(egui::vec2(940.0, 740.0));
        let draw = |stage: &mut Stage, name: &str| {
            let frame = stage.frames(4, &mut |ctx| {
                egui::Window::new("protocols").title_bar(false).fixed_pos(egui::pos2(20.0, 20.0)).fixed_size(egui::vec2(900.0, 700.0)).show(ctx, |ui| body(ui, &desk_with(&store, &acoustic)));
            });
            stage.raster(&frame).save(name);
            assert_eq!(visual::clipped_text(&frame), Vec::<String>::new(), "{name}");
            assert_eq!(visual::text_over_text(&frame), Vec::<String>::new(), "{name}");
            frame
        };
        let frame = draw(&mut stage, "panel_protocols");
        for text in [
            "NEW, IN A SENTENCE", "MAKE IT", "STARTS WHEN", "ONLY IF", "THEN I DO", "ALL AT ONCE", "A toggle", "Activating the Door Watch Protocol", "I HEAR", "knocking", "NEW PROTOCOL", "PROTOCOLS", "Gaming Protocol", "SAID ALOUD", "I clap twice", "MY OWN", "Two claps", "Knocking", "YOU SAY", "SOUND", "Someone knocks", "PC", "Tell me what happened", "pause the music", "A SOUND", "SAVE", "RUN NOW", "DELETE",
        ] {
            assert!(!frame.find_text(text).is_empty(), "{text} is not in the protocol window");
        }
        // One that asks for words after its clap, and toggles.
        form().load(Some(&store.save(Protocol {
            name: "party time".into(),
            when: vec!["I clap twice".into()],
            only_if: vec!["I say \"party time\"".into()],
            steps: Step::of_line("open Spotify").into_iter().collect(),
            next: Step::of_line("close Spotify").into_iter().collect(),
            ..Protocol::default()
        }).unwrap()));
        form().adding = Adding::If(1);
        let frame = draw(&mut stage, "panel_protocols_toggle");
        for text in ["IF", "I say \"party time\"", "DOES NOT PLAY", "open Spotify", "THE NEXT TIME", "close Spotify", "SAVE"] {
            assert!(!frame.find_text(text).is_empty(), "{text} is not on the toggle");
        }
        // His own reaction to two claps: his rule for them takes its place.
        form().choose(Chosen::Claps);
        let frame = draw(&mut stage, "panel_protocols_claps");
        for text in ["TWO CLAPS", "LISTEN", "PLAY OR PAUSE THE MUSIC", "Yours takes its place now: open Spotify."] {
            assert!(!frame.find_text(text).is_empty(), "{text} is not on the reaction");
        }
        // A rule said aloud, and the sounds to add as a start.
        let key = kit_notes::rules().into_iter().find(|(_, w, _)| *w == When::Hears(Sound::Claps(2))).map(|(k, ..)| k).unwrap();
        form().choose(Chosen::Rule(key));
        let frame = draw(&mut stage, "panel_protocols_rule");
        for text in ["A RULE YOU SAID ALOUD", "MAKE IT A PROTOCOL", "open Spotify"] {
            assert!(!frame.find_text(text).is_empty(), "{text} is not on the rule");
        }
        form().load(None);
        form().adding = Adding::Sound;
        let frame = draw(&mut stage, "panel_protocols_sounds");
        for text in ["I CLAP TWICE", "SOMEONE KNOCKS", "THE DOORBELL RINGS", "SOMEONE ELSE TALKS"] {
            assert!(!frame.find_text(text).is_empty(), "{text} is not among the sounds");
        }
        form().load(None);
        assert!(kit_notes::rule(&serde_json::json!({"action": "remove", "all": true})).is_ok());
    }

    /// A long protocol's steps scroll into view, down to the last, in the window at its smallest
    /// (Sir, 2026-11-21: "in the protocol window you cant scroll down in the then i do part").
    #[test]
    fn a_long_protocol_scrolls_to_its_last_step() {
        let _look = crate::holo_theme::look_for_pictures();
        let _kit = crate::kit::test_lock();
        let _heard = crate::sound_sense::test_lock();
        let store = ProtocolStore::in_memory();
        let acoustic = |_: Option<AcousticSettings>| AcousticSettings::default();
        let mut lines = vec!["pause the music"; 11];
        lines.push("set the volume to 30");
        form().load(Some(&store.save(Protocol {
            name: "long watch".into(),
            trigger_phrases: vec!["long watch".into()],
            when: vec!["Someone knocks".into()],
            steps: lines.iter().filter_map(|l| Step::of_line(l)).collect(),
            ..Protocol::default()
        }).unwrap()));
        let window = egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(720.0, 520.0));
        let mut stage = Stage::new(egui::vec2(740.0, 540.0));
        let mut draw = |ctx: &egui::Context| {
            egui::Window::new("protocols").title_bar(false).fixed_pos(window.min).fixed_size(window.size()).show(ctx, |ui| body(ui, &desk_with(&store, &acoustic)));
        };
        let seen = |frame: &visual::Frame| frame.find_text("Set the volume to 30").iter().any(|r| window.contains_rect(*r));
        assert!(!seen(&stage.frames(4, &mut draw)), "twelve steps fit the smallest window: this proves nothing");
        for _ in 0..6 {
            stage.scroll(egui::pos2(window.left() + LIST_W + 140.0, window.center().y), egui::vec2(0.0, -300.0));
            stage.frames(20, &mut draw);
        }
        let frame = stage.frames(4, &mut draw);
        form().load(None);
        assert!(seen(&frame), "the last step cannot be scrolled into view");
        assert_eq!(visual::clipped_text(&frame), Vec::<String>::new());
    }
}
