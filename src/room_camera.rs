//! Room camera: he watches the room through a Tapo, a webcam or both, whether or not its window
//! is open, from "start watching" until Sir tells him to stop. The pictures stay in memory. What
//! is kept are the faces Sir taught him, where things lay last (`objects`) and a line for what
//! happened (`log`).
#[path = "room_aim.rs"]
mod aim;
#[path = "room_events.rs"]
mod events;
#[path = "room_eyes.rs"]
mod eyes;
#[path = "room_foresee.rs"]
mod foresee;
#[path = "room_gestures.rs"]
mod gestures;
#[path = "room_grip.rs"]
mod grip;
#[path = "room_guess.rs"]
mod guess;
#[path = "room_hands.rs"]
mod hands;
#[path = "room_game.rs"]
mod game;
#[path = "room_log.rs"]
mod log;
#[path = "room_nod.rs"]
mod nod;
#[path = "room_objects.rs"]
mod objects;
#[path = "room_photo.rs"]
pub mod photo;
#[path = "room_reads.rs"]
mod reads;
#[path = "room_remote.rs"]
mod remote;
#[path = "room_reps.rs"]
mod reps;
#[path = "room_steer.rs"]
mod steer;
#[path = "room_tapo.rs"]
mod tapo;
#[path = "room_targets.rs"]
mod targets;
#[path = "room_that.rs"]
mod that;
#[path = "room_tracks.rs"]
mod tracks;
#[path = "room_vision.rs"]
mod vision;
#[path = "room_watch.rs"]
mod watch;
#[path = "room_words.rs"]
mod words;
pub(crate) use words::hands_in_games;

use crate::{
    reminders::spoken_duration,
    tools::ToolContext,
    vault::{Vault, TOKEN},
};
use eframe::egui::{vec2, ColorImage, Pos2, Rect};
pub use events::{Event, Reading};
pub use gestures::{points, Deed, Gesture, Moves, Step, Way, MOST};
pub use guess::mark as guessed;
pub use hands::{Hand, Shape, Sign};
#[cfg(test)]
pub use remote::FORESAW;
pub use remote::{foresees, holds_view, is_new_sign, keep as keep_moves, moves, ring, scaled, screens_known, stays, takes_hold, taught, teach, to_edit, unsure, Doing, Edit, Taught};
pub use targets::{controls_wanted, drawn};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::VecDeque,
    net::Ipv4Addr,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use tokio::{runtime::Handle, sync::oneshot};
use tokio_util::sync::CancellationToken;
pub use reads::{copy as copy_words, words as pointed_words};
pub(crate) use tracks::unit;
pub use that::{as_marked, at_his_finger, command as at_his_place, heard, pointer_and_screen, pointing, points_at};
pub use tracks::Mark;
use tracks::{Profiles, Scene, ME};
pub use vision::Look;
#[cfg(test)]
pub use vision::Person;
use vision::{Hands, Thing, Want};
pub use words::{command, is_stop};

pub const TOOL: &str = "room_camera";
pub const ROOM: usize = 0;
pub const FRONT: usize = 1;
const OFF: &str = "I'm not watching. Shall I start watching?";
static OPEN: AtomicBool = AtomicBool::new(false);
static SESSION: Mutex<Option<Arc<Session>>> = Mutex::new(None);
/// The last question about his hands, and when he asked it.
static ASKED: Mutex<Option<(Instant, Value)>> = Mutex::new(None);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn session() -> Option<Arc<Session>> {
    lock(&SESSION).clone()
}

/// How a number he counts reaches his voice.
pub fn speaks(word: Box<dyn Fn(&str) + Send + Sync>) {
    reps::install(word);
}

pub fn is_open() -> bool {
    OPEN.load(Ordering::Acquire)
}

pub fn open() {
    let already_open = OPEN.swap(true, Ordering::AcqRel);
    crate::hud_dock::restore(TOOL);
    crate::gui::show();
    if already_open && !crate::smart_home::guarded() {
        crate::own_windows::to_front("Room camera");
    }
}

/// The window goes. He watches on, unless he only looked for the window's sake.
pub fn close() {
    OPEN.store(false, Ordering::Release);
    if session().is_some_and(|s| !s.always.load(Ordering::Acquire)) {
        end();
    }
    crate::gui::refresh();
}

/// Ends the looking. Whether he watches from his next start on stays as Sir set it.
pub fn end() {
    if let Some(session) = lock(&SESSION).take() {
        session.stop.cancel();
        let places = {
            let mut data = lock(&session.data);
            data.cancel_moves();
            data.objects.unsaved(session.now(), true)
        };
        if places.is_some_and(|places| objects::keep(&session.vault, &places).is_err()) {
            tracing::warn!("[camera] Couldn't save the last object locations");
        }
        tracing::info!("[camera] No longer watching");
    }
    crate::gui::refresh();
}

/// He watches no more, until Sir has him watch again.
pub fn stop() {
    let Some(session) = session() else { return };
    end();
    // (The vault takes its time, and the window may be asking.)
    std::thread::spawn(move || {
        if let Err(e) = set(&session.vault, |setup| setup.always = false) {
            tracing::warn!("[camera] {e}");
        }
    });
}

pub fn watching() -> bool {
    lock(&SESSION).is_some()
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Tapo {
    pub ip: Ipv4Addr,
    pub user: String,
    password: String,
    pub hd: bool,
}

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Setup {
    pub tapo: Option<Tapo>,
    pub usb: Option<String>,
    /// He watches from his start on, until Sir tells him not to.
    pub always: bool,
    /// Sir's hands do not steer the PC, and their signs start nothing.
    pub hands_off: bool,
    /// A video plays on when Sir walks out of the room.
    pub plays_on: bool,
    /// His hands steer while he plays, too.
    pub in_games: bool,
}

/// Whether Sir plays: a game runs, and it is in front. (One that only stands open behind the
/// others leaves his hands to him, 2026-12-27.)
pub(crate) fn he_plays() -> bool {
    static PLAYS: AtomicBool = AtomicBool::new(false);
    let plays = crate::vram_guard::game_now().is_some() && crate::hud_feel::plays_in_front();
    if PLAYS.swap(plays, Ordering::AcqRel) != plays && watching() {
        tracing::info!("[camera] {}", if plays { "A game is in front" } else { "No game is in front any more" });
    }
    plays
}

/// The game that keeps Sir's hands from steering right now.
pub(crate) fn kept_out() -> Option<String> {
    session().filter(|s| !s.hands_off.load(Ordering::Acquire) && !s.hands_steer())?;
    crate::vram_guard::game_now().filter(|_| he_plays()).map(|(game, _)| game)
}

impl Setup {
    pub fn load(vault: &Vault) -> Self {
        vault.token(TOOL).and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default()
    }

    pub fn camera(&self, address: &str, user: &str, password: &str, hd: bool) -> Result<Tapo, String> {
        let ip = address.trim().parse::<Ipv4Addr>().ok().filter(Ipv4Addr::is_private).ok_or("Enter the Tapo's private IPv4 address.")?;
        let user = user.trim();
        let password = if password.is_empty() { self.tapo.as_ref().filter(|c| c.ip == ip && c.user == user).map_or("", |c| c.password.as_str()) } else { password };
        if user.is_empty() || password.is_empty() || user.contains([':', '\n', '\r']) || password.contains(['\n', '\r']) {
            return Err("Enter the local camera account created in the Tapo app.".into());
        }
        Ok(Tapo { ip, user: user.into(), password: password.into(), hd })
    }

    pub fn save(&self, vault: &Vault) -> Result<(), String> {
        // (Without a camera, what he said about his hands and his videos stays.)
        if self.tapo.is_none() && self.usb.is_none() && !self.hands_off && !self.plays_on && !self.in_games {
            vault.clear_secret(TOOL, TOKEN);
            return Ok(());
        }
        vault.set_secret(TOOL, TOKEN, &serde_json::to_string(self).map_err(|_| "Could not save cameras.")?)
    }
}

/// Changes a setting and keeps it. A running session goes by it at once.
pub fn set(vault: &Vault, change: impl FnOnce(&mut Setup)) -> Result<(), String> {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _one = lock(&ONE_AT_A_TIME);
    let mut setup = Setup::load(vault);
    let webcam = setup.usb.clone();
    change(&mut setup);
    if let Some(session) = session() {
        session.hands_off.store(setup.hands_off, Ordering::Release);
        session.plays_on.store(setup.plays_on, Ordering::Release);
        session.in_games.store(setup.in_games, Ordering::Release);
        session.always.store(setup.always, Ordering::Release);
    }
    #[cfg(target_os = "linux")]
    if setup.usb != webcam && !crate::smart_home::guarded() {
        crate::camera_feed::share::start(setup.usb.clone());
    }
    #[cfg(not(target_os = "linux"))]
    drop(webcam);
    setup.save(vault)
}

/// The names of the faces he knows.
pub fn profiles(vault: &Vault) -> Vec<String> {
    Profiles::load(vault).people.into_keys().collect()
}

pub fn forget(vault: &Vault, name: &str) -> Result<(), String> {
    let mut profiles = Profiles::load(vault);
    if profiles.people.remove(name).is_none() {
        return Err(if name == ME { "I haven't learnt your face.".into() } else { format!("I don't know a face called {name}.") });
    }
    profiles.save(vault)?;
    if let Some(session) = session() {
        *lock(&session.profiles) = profiles;
    }
    Ok(())
}

#[derive(Clone)]
struct Frame {
    at: Instant,
    image: Arc<ColorImage>,
}

#[derive(Clone)]
enum Mode {
    Manual,
    Show(String),
    Follow(String),
    Find(String, u8),
}

impl Mode {
    fn label(&self) -> String {
        match self {
            Self::Manual => "Watching".to_string(),
            Self::Follow(t) if t == ME => "Watching you".to_string(),
            Self::Show(t) => format!("Show {t}"),
            Self::Follow(t) => format!("Follow {t}"),
            Self::Find(t, _) => format!("Find {t}"),
        }
    }

    fn object(&self) -> Option<&str> {
        match self {
            Self::Show(t) | Self::Follow(t) | Self::Find(t, _) if objects::known(t) => Some(t),
            _ => None,
        }
    }
}

struct Turn {
    pan: i32,
    tilt: i32,
    issued: Instant,
    cancel: CancellationToken,
}

/// Someone besides Sir: since when they are seen, when last, in how many looks, and whether it
/// was told.
#[derive(Default)]
struct Guests {
    since: u64,
    last: u64,
    looks: u32,
    told: bool,
}

impl Guests {
    /// Whether someone has just come in: seen in three looks over a second and a half, after a
    /// minute with nobody.
    fn update(&mut self, now: u64, there: bool) -> bool {
        if !there {
            if now.saturating_sub(self.last) > if self.told { 60_000 } else { 3000 } {
                *self = Self::default();
            }
            return false;
        }
        if self.looks == 0 {
            self.since = now;
        }
        (self.last, self.looks) = (now, self.looks + 1);
        let news = !self.told && self.looks >= 3 && now.saturating_sub(self.since) >= 1500;
        self.told |= news;
        news
    }
}

/// A line of what happened, for the window.
pub type News = (chrono::DateTime<chrono::Local>, String);

struct Live {
    mode: Mode,
    next_move: u64,
    movement: Option<Turn>,
    motor: CancellationToken,
    blocked: bool,
    moving: bool,
    /// A camera that turned has no fixed heights any more.
    moved: bool,
    scenes: [Scene; 2],
    /// The hands as they are now: while one steers, every picture brings them anew.
    hands: [Vec<Hand>; 2],
    objects: objects::Objects,
    overview: bool,
    motion: [Option<objects::Motion>; 2],
    source: [String; 2],
    info: String,
    edges: events::Edges,
    /// When a hand was at Sir's head last, and whether the finer finder looks for his headset there.
    at_head: u64,
    fine: bool,
    guests: Guests,
    /// How he holds himself (standing: true), and since when.
    posture: Option<(bool, u64)>,
    /// Since when he is here.
    here: Option<u64>,
    doing: Option<Doing>,
    news: VecDeque<News>,
    /// When he takes the photo Sir gets ready for.
    photo: Option<Instant>,
}

impl Live {
    fn new() -> Self {
        Self {
            mode: Mode::Follow(ME.into()),
            next_move: 0,
            movement: None,
            motor: CancellationToken::new(),
            blocked: false,
            moving: false,
            moved: false,
            scenes: Default::default(),
            hands: Default::default(),
            objects: Default::default(),
            overview: false,
            motion: Default::default(),
            source: ["Connecting".into(), "Connecting".into()],
            info: "Preparing local vision".into(),
            edges: Default::default(),
            at_head: 0,
            fine: false,
            guests: Default::default(),
            posture: None,
            here: None,
            doing: None,
            news: VecDeque::new(),
            photo: None,
        }
    }

    fn cancel_moves(&mut self) {
        self.movement = None;
        self.motor.cancel();
        self.motor = CancellationToken::new();
    }

    fn aim(&mut self, pan: i32, tilt: i32, now: u64) {
        self.movement = Some(Turn { pan, tilt, issued: Instant::now(), cancel: self.motor.clone() });
        self.next_move = now + 950;
    }

    fn tell(&mut self, line: &str) {
        self.news.push_front((chrono::Local::now(), line.to_string()));
        self.news.truncate(8);
    }

    fn events(&mut self, side: usize, both: bool, now: u64) -> Vec<Event> {
        let front = &self.scenes[FRONT];
        // (A pan upstairs cannot interrupt a clear front view, or count it a second time. And
        // between two looks at one camera the other may have none yet: that is no break.)
        let clear = both && front.fresh(now) && front.reading.present == Some(true);
        if clear && side == ROOM || both && !clear && !self.scenes.iter().all(|scene| scene.fresh(now)) {
            return vec![];
        }
        let (mut reading, patience) = match both {
            true if !clear => (Scene::combine(&self.scenes[ROOM], front), front.patience.max(self.scenes[ROOM].patience)),
            true => (front.reading, front.patience),
            false => (self.scenes[side].reading, self.scenes[side].patience),
        };
        if !clear && (self.moving || now < self.next_move) {
            // While the camera turns, he is there if he is seen. That he is not says nothing,
            // nor does how high he stands in the picture.
            (reading.present, reading.standing, reading.slouching) = (reading.present.filter(|here| *here), None, None);
        }
        let mut events = self.edges.update(now, reading, patience);
        if self.guests.update(now, self.scenes.iter().any(|scene| scene.fresh(now) && scene.guests > 0)) {
            events.push(Event::Visitor);
        }
        let reading = self.edges.reading(now);
        match reading.present {
            Some(true) => {
                self.here.get_or_insert(now);
                if let Some(standing) = reading.standing.filter(|s| self.posture.is_none_or(|(before, _)| before != *s)) {
                    self.posture = Some((standing, now));
                }
            }
            Some(false) => (self.here, self.posture) = (None, None),
            None => {}
        }
        // (How he sits is told to him alone, when he has asked for it.)
        for event in events.iter().filter(|event| **event != Event::Slouch) {
            self.tell(event.news());
        }
        events
    }

    fn take_move(&mut self) -> Option<Turn> {
        let step = self.movement.take()?;
        if step.cancel.is_cancelled() || step.issued.elapsed() > Duration::from_secs(1) {
            return None;
        }
        self.moving = true;
        Some(step)
    }

    fn moved(&mut self, result: Result<(), String>, now: u64) {
        self.moving = false;
        self.next_move = now + 800;
        self.moved |= result.is_ok();
        if let Err(why) = result {
            self.blocked = true;
            // (He follows Sir unasked: a webcam that cannot turn is no news then.)
            if !matches!(&self.mode, Mode::Follow(t) if t == ME) {
                self.info = why;
                self.mode = self.mode.object().map(|t| Mode::Show(t.into())).unwrap_or(Mode::Manual);
            }
        }
    }

    fn steer(&mut self, primary: usize, now: u64) -> Option<String> {
        if self.blocked || self.moving || now < self.next_move || !self.scenes[primary].fresh(now) {
            return None;
        }
        let target = match &self.mode {
            Mode::Manual | Mode::Show(_) => return None,
            Mode::Follow(t) | Mode::Find(t, _) => t.clone(),
        };
        // A better view from the stationary camera needs no motor movement.
        if objects::known(&target) && self.objects.selected.is_some_and(|side| side != primary) { return None; }
        let mut matches = self.scenes[primary].marks.iter().filter(|m| m.matches(&target));
        let found = matches.next();
        if matches.next().is_some() {
            self.info = format!("More than one {target} in view. Choose a numbered person or a unique target.");
            return None;
        }
        if let Some(mark) = found {
            if objects::known(&target) && !mark.confirmed() { return None; }
            let centre = mark.rect.center();
            let step = |error: f32| if error.abs() < 0.145 { 0 } else { (error * 23.).round() as i32 };
            let (x, y) = (step(centre.x - 0.5), step(0.5 - centre.y));
            let found = matches!(self.mode, Mode::Find(..));
            if found {
                self.info = format!(
                    "I found {target} in the {} of the view.",
                    if centre.x < 0.33 {
                        "left side"
                    } else if centre.x > 0.67 {
                        "right side"
                    } else {
                        "middle"
                    }
                );
                self.mode = Mode::Follow(target);
            }
            if x != 0 || y != 0 {
                self.aim(x, y, now);
            }
            return found.then(|| self.info.clone());
        }
        if let Mode::Find(_, n) = &mut self.mode {
            if *n == 9 {
                self.mode = Mode::Manual;
                self.info = format!("I couldn't find {target} in that sweep.");
                return Some(self.info.clone());
            }
            let x = if *n < 3 { -16 } else { 16 };
            *n += 1;
            self.aim(x, 0, now);
        }
        None
    }
}

/// A question that needs looks of its own.
struct Ask {
    side: usize,
    want: Want,
    looks: usize,
    /// With the last look: the things about his hand, or in the whole picture.
    things: bool,
    until: Instant,
    samples: Vec<Sample>,
    reply: oneshot::Sender<Vec<Sample>>,
}

/// What one of its looks found.
struct Sample {
    image: Arc<ColorImage>,
    scene: Scene,
    things: Vec<Thing>,
}

/// Whether the camera has seen what he asks for ("where is my phone?") after `at`, as `kit::stamp` writes it.
pub fn seen_since(s: &str, at: &str) -> bool {
    let (Some(session), Some(asked)) = (session(), command(s)) else { return false };
    let seen = lock(&session.data).objects.seen(asked["target"].as_str().unwrap_or("")).and_then(|time| chrono::DateTime::from_timestamp(time, 0));
    seen.is_some_and(|seen| seen.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M:%S").to_string().as_str() > at)
}

/// Whether a round of rock, paper, scissors is on: "stop" ends it.
pub fn plays_a_round() -> bool {
    game::playing()
}

struct Session {
    stop: CancellationToken,
    vault: Vault,
    start: Instant,
    frames: [tokio::sync::watch::Receiver<Option<Frame>>; 2],
    enabled: [bool; 2],
    primary: usize,
    always: AtomicBool,
    hands_off: AtomicBool,
    plays_on: AtomicBool,
    in_games: AtomicBool,
    /// Sir says that he sits upright now: the next look goes by that.
    upright: AtomicBool,
    /// The next picture of the webcam is wanted: only then it is decoded.
    wanted: AtomicBool,
    /// One of Sir's hands is followed in every picture (`steer`): the rest of the room can wait.
    follows: AtomicBool,
    /// A question about his hands is under way: they steer nothing meanwhile.
    asked: AtomicBool,
    /// A look at all of it is wanted at once: whose hand is that?
    soon: AtomicBool,
    /// When the window last showed the pictures (milliseconds of this session).
    shown: AtomicU64,
    /// He can look: the models are loaded.
    ready: AtomicBool,
    /// They never came: he has the pictures alone, and "start watching" begins anew.
    blind: AtomicBool,
    profiles: Mutex<Profiles>,
    ask: Mutex<Option<Ask>>,
    data: Mutex<Live>,
    /// The thread that looks, to wake it for a question.
    looker: Mutex<Option<std::thread::Thread>>,
}

impl Session {
    fn now(&self) -> u64 {
        self.start.elapsed().as_millis() as u64
    }

    fn frame(&self, side: usize) -> Option<Frame> {
        self.frames[side].borrow().clone().filter(|f| f.at.elapsed() < Duration::from_millis(2500))
    }

    /// The next picture of a camera, newer than `after`.
    fn next(&self, side: usize, after: Option<Instant>, rt: &Handle) -> Option<Frame> {
        let mut frames = self.frames[side].clone();
        self.wanted.store(true, Ordering::Release);
        rt.block_on(async {
            let new = frames.wait_for(|f| f.as_ref().is_some_and(|f| after.is_none_or(|after| f.at > after) && f.at.elapsed() < Duration::from_millis(250)));
            tokio::time::timeout(Duration::from_millis(500), new).await.ok()?.ok()?.clone()
        })
    }

    /// The camera that sees Sir at his desk: it reads his hands.
    fn desk(&self) -> usize {
        if self.enabled[FRONT] { FRONT } else { ROOM }
    }

    /// Whether his hands have a say: while he plays they have none, unless he wants it. (A hand
    /// that steers goes on, though it brings the game's own window to the front.)
    fn hands_steer(&self) -> bool {
        (self.in_games.load(Ordering::Acquire) || self.follows.load(Ordering::Acquire) || !he_plays()) && !game::playing() && (remote::teaching() || !self.hands_off.load(Ordering::Acquire))
    }

    fn is_shown(&self) -> bool {
        let shown = self.shown.load(Ordering::Acquire);
        shown > 0 && self.now().saturating_sub(shown) < 600
    }

    fn info(&self, line: impl Into<String>) {
        lock(&self.data).info = line.into();
    }

    fn failed(&self, side: usize, error: String) {
        let mut data = lock(&self.data);
        if data.source[side] != error {
            tracing::info!("[camera] {} camera: {error}", if side == ROOM { "Room" } else { "Front" });
        }
        // (One that never came does not take back what the other one sees.)
        if data.source[side] == "Live" {
            data.edges.interrupted(self.enabled == [true, true]);
        }
        data.source[side] = error;
        data.scenes[side] = Scene::default();
        data.hands[side].clear();
        data.motion[side] = None;
        if data.objects.selected == Some(side) {
            data.objects.selected = None;
            if let Some(t) = data.mode.object() {
                data.info = format!("View unavailable. {}", data.objects.recall(t));
            }
        }
        if side == self.primary {
            data.cancel_moves();
        }
    }

    async fn network(self: Arc<Self>, camera: Tapo, frames: tokio::sync::watch::Sender<Option<Frame>>) {
        loop {
            let result = tokio::select! {
                _ = self.stop.cancelled() => break,
                result = tapo::receive(&camera, &frames) => result
            };
            frames.send_replace(None);
            self.failed(ROOM, result.err().unwrap_or_else(|| "Tapo disconnected".into()));
            tokio::select! {
                _ = self.stop.cancelled() => break,
                _ = tokio::time::sleep(Duration::from_secs(6)) => {}
            }
        }
    }

    async fn motors(self: Arc<Self>, camera: Tapo) {
        let mut motor = None;
        loop {
            tokio::select! {
                _ = self.stop.cancelled() => break,
                _ = tokio::time::sleep(Duration::from_millis(100)) => {}
            }
            let step = lock(&self.data).take_move();
            let Some(step) = step else { continue };
            let result = async {
                if motor.is_none() {
                    motor = Some(tapo::Motor::open(&camera, 2020).await?);
                }
                if step.issued.elapsed() > Duration::from_secs(2) {
                    return Err("Camera control took too long.".into());
                }
                motor.as_ref().unwrap().pulse(&camera, step.pan, step.tilt, &step.cancel).await
            }
            .await;
            if result.is_err() {
                motor = None;
            }
            lock(&self.data).moved(result, self.now());
        }
    }

    fn usb(self: Arc<Self>, device: String, frames: tokio::sync::watch::Sender<Option<Frame>>) {
        // (While a hand steers, its pictures go before everything else, as its pointer does. And for
        // half a minute more: where rtkit has to be asked, that takes a while.)
        let first = std::cell::Cell::new(None::<Instant>);
        let goes_first = |steers: bool| {
            if steers {
                if first.replace(Some(Instant::now())).is_none() {
                    crate::platform::raise_thread_priority(false);
                }
            } else if first.get().is_some_and(|at| at.elapsed() > Duration::from_secs(30)) {
                first.set(None);
                crate::platform::normal_thread_priority();
            }
        };
        while !self.stop.is_cancelled() {
            let result = crate::camera_feed::watch(&device, &mut |picture, aim| {
                if self.stop.is_cancelled() {
                    return false;
                }
                goes_first(self.follows.load(Ordering::Acquire));
                if self.primary == FRONT {
                    let step = lock(&self.data).take_move();
                    if let Some(step) = step {
                        let outcome = if step.cancel.is_cancelled() { Ok(()) } else { aim(step.pan, step.tilt) };
                        lock(&self.data).moved(outcome, self.now());
                    }
                }
                if self.wanted.swap(false, Ordering::AcqRel) || self.is_shown() {
                    if let Some(image) = picture() {
                        frames.send_replace(Some(Frame { image: image.into(), at: Instant::now() }));
                    }
                }
                true
            });
            // (The thread goes back to others.)
            if first.take().is_some() {
                crate::platform::normal_thread_priority();
            }
            frames.send_replace(None);
            self.failed(FRONT, result.err().unwrap_or_else(|| "Webcam disconnected".into()));
            for _ in 0..50 {
                if self.stop.is_cancelled() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }

    /// The camera that sees Sir best, for a question: the webcam at his desk, else the room's.
    fn sides(&self) -> Vec<usize> {
        [FRONT, ROOM].into_iter().filter(|side| self.enabled[*side]).collect()
    }

    /// Has the looking thread take `looks` looks at once.
    async fn look(&self, side: usize, want: Want, looks: usize, things: bool, wait: Duration) -> Vec<Sample> {
        let (reply, answer) = oneshot::channel();
        *lock(&self.ask) = Some(Ask { side, want, looks, things, until: Instant::now() + wait, samples: Vec::new(), reply });
        if let Some(looker) = lock(&self.looker).as_ref() {
            looker.unpark();
        }
        tokio::select! {
            _ = self.stop.cancelled() => Vec::new(),
            answer = tokio::time::timeout(wait + Duration::from_secs(3), answer) => answer.ok().and_then(Result::ok).unwrap_or_default(),
        }
    }
}

/// His own start: he watches on where Sir had him watch, and the webcam is there for other
/// programs too.
pub fn begin(tools: &ToolContext) {
    if crate::smart_home::guarded() {
        return;
    }
    let setup = Setup::load(tools.pim.config().vault());
    #[cfg(target_os = "linux")]
    crate::camera_feed::share::start(setup.usb.clone());
    if setup.always {
        if let Err(e) = start(tools, &Handle::current(), true) {
            tracing::warn!("[camera] {e}");
        }
    }
}

fn models(tools: &ToolContext) -> PathBuf {
    tools.config.read(|c| Path::new(&c.silero_vad_model_path).parent().unwrap_or(Path::new("models")).join("vision"))
}

fn start(tools: &ToolContext, rt: &Handle, always: bool) -> Result<Arc<Session>, String> {
    let vault = tools.pim.config().vault();
    let setup = Setup::load(vault);
    let enabled = [setup.tapo.is_some(), setup.usb.is_some()];
    if enabled == [false, false] {
        return Err("Choose your camera in Room camera first.".into());
    }
    let mut slot = lock(&SESSION);
    if let Some(blind) = slot.take_if(|session| session.blind.load(Ordering::Acquire)) {
        blind.stop.cancel();
    }
    if let Some(running) = slot.as_ref() {
        running.always.fetch_or(always, Ordering::AcqRel);
        return Ok(running.clone());
    }
    let (a, room) = tokio::sync::watch::channel(None);
    let (b, front) = tokio::sync::watch::channel(None);
    let mut data = Live { objects: objects::Objects::load(vault), ..Live::new() };
    data.news = log::entries().iter().rev().take(6).map(|e| (e.at, e.line())).collect();
    let session = Arc::new(Session {
        stop: CancellationToken::new(),
        vault: vault.clone(),
        start: Instant::now(),
        frames: [room, front],
        enabled,
        primary: if enabled[0] { ROOM } else { FRONT },
        always: AtomicBool::new(always),
        hands_off: AtomicBool::new(setup.hands_off),
        plays_on: AtomicBool::new(setup.plays_on),
        in_games: AtomicBool::new(setup.in_games),
        upright: AtomicBool::new(false),
        wanted: AtomicBool::new(false),
        follows: AtomicBool::new(false),
        asked: AtomicBool::new(false),
        soon: AtomicBool::new(false),
        shown: AtomicU64::new(0),
        ready: AtomicBool::new(false),
        blind: AtomicBool::new(false),
        profiles: Mutex::new(Profiles::load(vault)),
        ask: Mutex::new(None),
        data: Mutex::new(data),
        looker: Mutex::new(None),
    });
    *slot = Some(session.clone());
    drop(slot);
    tracing::info!("[camera] Watching{}", if always { "" } else { " for a moment" });
    if let Some(camera) = setup.tapo {
        rt.spawn(session.clone().network(camera.clone(), a));
        rt.spawn(session.clone().motors(camera));
    }
    if let Some(device) = setup.usb {
        let session = session.clone();
        rt.spawn_blocking(move || session.usb(device, b));
    }
    let (tools, dir, watched) = (tools.clone(), models(tools), session.clone());
    rt.spawn(async move {
        let session = watched;
        let report = |line| session.info(line);
        let prepared = tokio::select! {
            _ = session.stop.cancelled() => return,
            p = vision::prepare(&dir, &report) => p,
        };
        let events = tools.stark.events.clone();
        let blind = move |session: &Session, why: &str| {
            session.blind.store(true, Ordering::Release);
            session.info(why);
            if always {
                let _ = events.send(crate::stark::StarkEvent::Alert(format!("I can't watch, Sir. {why}")));
            }
        };
        if let Err(e) = prepared {
            return blind(&session, &e);
        }
        let (looking, at, rt) = (session.clone(), dir.clone(), Handle::current());
        // (A thread of its own: it steps behind everything else on the PC for good.)
        let thread = std::thread::Builder::new().name("jai-eyes".into()).spawn(move || match vision::Engine::load(&at) {
            Ok(engine) => watch::run(looking, engine, tools, rt),
            Err(e) => {
                tracing::warn!("[camera] The vision models did not load: {e}");
                blind(&looking, "Couldn't load the vision models. Live preview only.");
            }
        });
        if thread.is_err() {
            session.info("Couldn't start looking. Live preview only.");
        }
        // What he needs to put a picture into words, for whoever has him watch for good.
        if always {
            eyes::fetch(&dir);
        }
    });
    Ok(session)
}

pub struct View {
    pub image: Option<Arc<ColorImage>>,
    pub marks: Vec<Mark>,
    pub hands: Vec<Hand>,
    pub look: Arc<Look>,
    /// Sir among the people of `look`.
    pub sir: Option<usize>,
    pub status: String,
}

pub struct Preview {
    pub overview: bool,
    pub views: [Option<View>; 2],
    pub highlight: Option<(usize, String)>,
    pub info: String,
    pub mode: String,
    pub reading: Reading,
    /// How long he has been here, and how long he has sat or stood, in milliseconds.
    pub here_for: Option<u64>,
    pub posture_for: Option<u64>,
    pub guests: usize,
    pub always: bool,
    pub hands_off: bool,
    pub plays_on: bool,
    pub in_games: bool,
    pub doing: Option<Doing>,
    pub news: Vec<News>,
    /// The photo to come, and the camera that takes it.
    pub photo: Option<(usize, Instant)>,
}

/// What the window shows. Asking keeps the pictures coming.
pub fn preview() -> Option<Preview> {
    let live = session()?;
    let now = live.now();
    live.shown.store(now.max(1), Ordering::Release);
    let data = lock(&live.data);
    let mut views: [Option<View>; 2] = std::array::from_fn(|i| {
        live.enabled[i].then(|| {
            let image = live.frame(i).map(|f| f.image);
            let seen = &data.scenes[i];
            let status = if image.is_some() {
                "Live".into()
            } else if data.source[i] == "Live" {
                "Waiting for video".into()
            } else {
                data.source[i].clone()
            };
            let fresh = image.is_some() && seen.fresh(now);
            View {
                image,
                marks: if fresh { seen.marks.clone() } else { vec![] },
                hands: if fresh { data.hands[i].clone() } else { vec![] },
                look: if fresh { seen.look.clone() } else { Default::default() },
                sir: seen.sir.filter(|_| fresh),
                status,
            }
        })
    });
    let mut info = data.info.clone();
    let highlight = data.mode.object().and_then(|label| {
        let side = data.objects.selected?;
        let view = views[side].as_mut()?;
        if let (Some(image), Some(refine)) = (&view.image, &data.motion[side]) {
            view.marks.retain_mut(|m| m.class != label || refine.follow(image, m));
        }
        if !view.marks.iter().any(|m| m.class == label) {
            info = format!("Out of sight. {}", data.objects.recall(label));
            return None;
        }
        Some((side, label.into()))
    });
    Some(Preview {
        views,
        highlight,
        overview: data.overview,
        info,
        mode: data.mode.label(),
        reading: data.edges.reading(now),
        here_for: data.here.map(|since| now.saturating_sub(since)),
        posture_for: data.posture.map(|(_, since)| now.saturating_sub(since)),
        guests: data.scenes.iter().filter(|s| s.fresh(now)).map(|s| s.guests).max().unwrap_or(0),
        always: live.always.load(Ordering::Acquire),
        hands_off: live.hands_off.load(Ordering::Acquire),
        plays_on: live.plays_on.load(Ordering::Acquire),
        in_games: live.in_games.load(Ordering::Acquire),
        doing: data.doing.clone(),
        news: data.news.iter().cloned().collect(),
        photo: data.photo.map(|at| (live.desk(), at)),
    })
}

/// Several people are there and he cannot tell which one is Sir: nobody's hands steer.
pub(crate) fn cannot_tell() -> bool {
    session().is_some_and(|session| {
        let (data, desk) = (lock(&session.data), session.desk());
        let scene = &data.scenes[desk];
        scene.look.company && scene.sir.is_none() && scene.look.people.len() > 1
    })
}

/// What Sir's hand is doing to the PC right now, for the card at the edge of the screen.
pub fn doing() -> Option<Doing> {
    remote::HELD.load(Ordering::Acquire).then(|| lock(&session()?.data).doing.clone())?
}

/// The hands his desk camera sees right now, and how large its picture is.
pub fn hands_in_view() -> (Vec<Hand>, eframe::egui::Vec2) {
    session().map_or_else(Default::default, |session| {
        let (data, desk) = (lock(&session.data), session.desk());
        (data.hands[desk].clone(), data.scenes[desk].look.size)
    })
}

pub fn reading() -> Reading {
    session().map(|s| lock(&s.data).edges.reading(s.now())).unwrap_or_default()
}

/// What he sees, for one who speaks aloud where Sir has his headset off (`headset`), and whether Sir's hands have just been at his head.
/// None: he is not watching.
pub fn headset() -> Option<(Reading, bool)> {
    let s = session()?;
    let (data, now) = (lock(&s.data), s.now());
    let mut seen = data.edges.reading(now);
    // (The smaller finder misses every second headset.)
    seen.wearing = seen.wearing.filter(|on| *on || data.fine);
    Some((seen, data.at_head > 0 && now.saturating_sub(data.at_head) < 10_000))
}

pub fn definition() -> Value {
    json!({"type":"function","function":{"name":TOOL,
        "description":"His eyes: the webcam and a Tapo camera in the room. watch: observe Sir all the time without a window, until stop. fingers: count the fingers he holds up. holding: say what he has in his hand or holds up. look: answer a question about what the camera shows (what is he doing, wearing). people: is he alone, who is here, is he sitting or standing, is he slouching, how is his posture, is his headset on. upright: he sits up straight now, his good posture. describe: what can you see. history: when did he leave, how long was he away, who was in the room, what did he show. photo: take a photo or selfie of him with the webcam and keep it. game: play rock, paper, scissors with him. gestures: control the PC with his hands, on or off. gesture_list: see and edit all his hand gestures. hand: how well his hand is seen, why hand control or a gesture does not work. teach_gesture: a hand gesture of his own (make a fist, swipe left, draw a shape) gives an order; without gesture he shows it. calibrate: learn where his screens are, so his finger points at the right place (uncalibrate: forget it). videos: pause a video while he is out of the room, on or off. learn / unlearn: remember or forget a face. share: let Discord use the camera at the same time. Locate opens the clearest live view and highlights an object. Recall its last known location. Never request credentials.",
        "parameters":{"type":"object","required":["action"],"additionalProperties":false,"properties":{
            "action":{"type":"string","enum":["setup","remove_camera","watch","preview","hide","status","describe","people","upright","reps","fingers","holding","look","history","photo","game","gestures","gesture_list","forget_gesture","hand","teach_gesture","calibrate","uncalibrate","videos","learn","unlearn","share","aim","follow","find","locate","recall","clear_locations","forget","manual","stop"]},
            "overview":{"type":"boolean","description":"Show both views together in preview."},
            "show":{"type":"boolean","description":"watch: open the camera's window as well."},
            "on":{"type":"boolean","description":"gestures, videos, calibrate: on or off."},
            "question":{"type":"string","description":"look: the question, in English."},
            "seconds":{"type":"integer","description":"photo: how long he has to get ready."},
            "gesture":{"type":"string","description":"teach_gesture: what his hands do, as he said it: I make a fist, I swipe left with two fingers."},
            "order":{"type":"string","description":"teach_gesture: what it does, in his words: open spotify, right click, scroll, nothing."},
            "target":{"type":"string","description":"A direction, me, a learned name, a numbered person or a common object. remove_camera: tapo, webcam or other. history: left, away, sitting, visitors, shown or today."}
        }}
    }})
}

/// How Sir's hands take hold of the PC: "raise your open hand".
pub fn begins() -> String {
    moves().start.words().trim_start_matches("I ").replace("my ", "your ")
}

/// The gesture he was shown last, as an order names it.
const NEW: &str = "i make my new gesture";

/// The gestures `of` means: those that begin with what it shows, else those that do what it says.
fn meant<'a>(moves: &'a gestures::Moves, of: &str) -> Vec<&'a gestures::Gesture> {
    let shown: Vec<_> = words::shown_by(of).map_or_else(Vec::new, |steps| {
        let same = |a: &Step, b: &Step| a.hand == b.hand && a.other == b.other && (a.way == b.way || matches!(a.way, Way::Still));
        moves.all.iter().filter(|gesture| gesture.steps.len() >= steps.len() && steps.iter().zip(&gesture.steps).all(|(a, b)| same(a, b))).collect()
    });
    if !shown.is_empty() {
        return shown;
    }
    let of = of.trim_start_matches("the ").to_lowercase();
    moves.all.iter().filter(|gesture| format!(" {} ", means(&gesture.does).replace('"', " ").to_lowercase()).contains(&format!(" {of} "))).collect()
}

fn about_gesture(tools: &ToolContext, args: &Value, of: &str, gone: bool) -> Result<String, String> {
    let all = moves();
    let found = meant(&all, of);
    let line = |gesture: &gestures::Gesture| format!("{}: {}", gesture.words(), means(&gesture.does));
    let Some(first) = found.first() else {
        return Ok(if gone { format!("I know no gesture for {of}, Sir.") } else { "Nothing yet, Sir.".into() });
    };
    if !gone {
        let told: Vec<String> = found.iter().take(3).map(|gesture| line(gesture)).collect();
        return Ok(crate::kit::say(told.join("\n"), format!("{}, Sir.", told.join(". "))));
    }
    if found.len() > 1 {
        let told: Vec<String> = found.iter().map(|gesture| line(gesture)).collect();
        return Ok(crate::kit::say(told.join("\n"), format!("There are {} of them, Sir: {}.", found.len(), told.join("; "))));
    }
    if args["confirmed"] != true {
        tools.focus.note_offer(crate::focus::PendingOffer { tool: TOOL.into(), args: json!({ "action": "forget_gesture", "gesture": of, "confirmed": true }), terminate: None });
        return Ok(format!("Shall I delete the gesture \"{}\", Sir?", line(first)));
    }
    let gesture = (*first).clone();
    let mut moves = (*all).clone();
    moves.all.retain(|kept| *kept != gesture);
    if !crate::smart_home::guarded() {
        remote::keep(moves)?;
    }
    Ok("It's gone, Sir.".into())
}

/// What a gesture is for, as it is read out.
fn means(does: &Deed) -> String {
    match does {
        Deed::Order(order) => format!("\"{order}\""),
        deed => deed.name().to_lowercase(),
    }
}

/// What the hand is held up for is asked in this wording: the model answers it with a thing.
const HELD: &str = "What is the person holding up or holding in their hand? Answer with the thing alone, in two to six words, for example \"a blue coffee mug\". If the hand is empty, answer \"nothing\".";

const WRITTEN: &str = "Read out the text on the thing the person holds up to the camera, exactly as it stands there. Answer with the text alone. If no text can be read, answer \"nothing\".";

/// "a mug", "an apple", "headphones".
fn a(thing: &str) -> String {
    if thing.ends_with('s') && !thing.ends_with("ss") {
        thing.to_string()
    } else if thing.starts_with(['a', 'e', 'i', 'o', 'u']) && !thing.starts_with("uk") {
        format!("an {thing}")
    } else {
        format!("a {thing}")
    }
}

/// What he sees of Sir and who is with him.
fn people(preview: &Preview) -> String {
    let reading = preview.reading;
    let others: Vec<String> = preview.views.iter().flatten().max_by_key(|v| v.marks.iter().filter(|m| m.class == vision::PERSON).count()).into_iter().flat_map(|v| v.marks.iter()).filter(|m| m.class == vision::PERSON && m.label != ME && m.hits >= 2).map(|m| if m.label.starts_with("person ") { "someone I don't know".to_string() } else { crate::kit_notes::capitalised(&m.label) }).collect();
    let with = match others.as_slice() {
        [] => None,
        [one] => Some(one.clone()),
        many => Some(if many.iter().all(|m| m.starts_with("someone")) { format!("{} other people", many.len()) } else { crate::briefing::join_and(many) }),
    };
    // (He sits so still that the reading is not sure yet: he asks, so he is no photo.)
    let here = reading.present == Some(true) || preview.views.iter().flatten().flat_map(|v| &v.marks).any(|m| m.class == vision::PERSON && m.label == ME);
    if here {
        let mut seen = "I see you".to_string();
        if let Some(standing) = reading.standing {
            seen.push_str(match reading.slouching {
                _ if standing => ", standing",
                Some(true) => ", slouching",
                Some(false) => ", sitting upright",
                None => ", sitting",
            });
        }
        if let Some(on) = reading.wearing {
            seen.push_str(if on { ", with your headset on" } else { ", without your headset" });
        }
        return match with {
            Some(with) => format!("{seen}. You're not alone: I also see {with}."),
            None => format!("{seen}. Nobody else is here."),
        };
    }
    match with {
        Some(with) => format!("I can't see you, but I see {with}."),
        None if preview.views.iter().flatten().any(|v| v.look.dark) => "It's too dark to see anything.".into(),
        None => "I can't see anyone right now.".into(),
    }
}

fn describe(preview: &Preview) -> String {
    let mut things: Vec<(&str, usize)> = Vec::new();
    for view in preview.views.iter().flatten() {
        let mut here: Vec<(&str, usize)> = Vec::new();
        // (What someone wears belongs to them, not to the room.)
        let people: Vec<Rect> = view.look.people.iter().map(|p| unit(p.rect, view.look.size)).collect();
        let worn = |m: &Mark| (objects::WORN.contains(&m.class) || matches!(m.class, "headphones" | "earphones")) && people.iter().any(|p| p.contains(m.rect.center()));
        for mark in view.marks.iter().filter(|m| m.class != vision::PERSON && m.score >= 0.4 && !worn(m)) {
            match here.iter_mut().find(|(name, _)| *name == mark.class) {
                Some((_, n)) => *n += 1,
                None => here.push((mark.class, 1)),
            }
        }
        // (Both cameras may see the same thing: the view that shows more of a kind counts.)
        for (name, n) in here {
            match things.iter_mut().find(|(known, _)| *known == name) {
                Some((_, most)) => *most = (*most).max(n),
                None => things.push((name, n)),
            }
        }
    }
    let things: Vec<String> = things.iter().take(10).map(|(name, n)| if *n == 1 { a(name) } else { format!("{n} {name}{}", if name.ends_with('s') { "" } else { "s" }) }).collect();
    let around = if things.is_empty() { String::new() } else { format!(" Around: {}.", crate::briefing::join_and(&things)) };
    format!("{}{around}", people(preview))
}

/// The number most looks agree on, zero only when all of them say so.
fn agreed(counts: &[usize]) -> Option<usize> {
    let times = |n: usize| counts.iter().filter(|c| **c == n).count();
    counts.iter().copied().max_by_key(|n| (times(*n), *n))
}

/// A hand that is held up to be read: upright enough, above the desk.
fn shown(hand: &Hand, size: eframe::egui::Vec2) -> bool {
    hand.points[9].y < hand.points[0].y + hand.long() * 0.5 && hand.palm().y < size.y * 0.97
}

async fn fingers(session: &Session) -> Result<String, String> {
    for side in session.sides() {
        let until = Instant::now() + Duration::from_millis(if session.enabled == [true, true] { 2000 } else { 3000 });
        while Instant::now() < until {
            let looks = session.look(side, Want { names: false, hands: Hands::All }, 5, false, Duration::from_millis(1800)).await;
            let seen: Vec<Vec<&Hand>> = looks.iter().map(|s| s.scene.look.hands.iter().filter(|h| shown(h, s.scene.look.size)).collect::<Vec<_>>()).filter(|hands| !hands.is_empty()).collect();
            if seen.len() < 2 {
                if looks.is_empty() {
                    break;
                }
                continue;
            }
            let hands = agreed(&seen.iter().map(Vec::len).collect::<Vec<_>>()).unwrap_or(1);
            let counts: Vec<usize> = seen.iter().filter(|h| h.len() == hands).map(|h| h.iter().map(|hand| hand.fingers()).sum()).collect();
            let n = agreed(&counts).unwrap_or(0);
            let word = crate::hud_board::number_words(n);
            return Ok(match n {
                0 => "None. I see a closed hand.".into(),
                1 => "One finger.".into(),
                n if hands > 1 && n > 5 => format!("{} fingers, on both hands.", crate::kit_notes::capitalised(&word)),
                _ => format!("{} fingers.", crate::kit_notes::capitalised(&word)),
            });
        }
    }
    Err("I can't see your hand. Hold it up to the camera.".into())
}

/// "Do you see my hand?", "why do my gestures not work?": what stands in the way of it, or how
/// well he sees it (`games`: he asks about his games).
async fn hand(games: bool) -> String {
    let Some(session) = session() else { return "I'm not watching, Sir. Shall I start watching?".into() };
    if let Some(game) = kept_out() {
        return format!("{game} is in front, Sir, and there your hands have no say. Shall I turn on hand control in games?");
    }
    if games && !session.in_games.load(Ordering::Acquire) {
        return "While a game is in front, your hands have no say, Sir. Shall I turn on hand control in games?".into();
    }
    // (A look for a question would take the PC out of the hand that steers it.)
    if session.follows.load(Ordering::Acquire) {
        return "Your hand steers the PC right now, Sir.".into();
    }
    if session.hands_off.load(Ordering::Acquire) {
        return "Hand control is off, Sir. Shall I turn on hand control?".into();
    }
    let looks = session.look(session.desk(), Want { names: false, hands: Hands::All }, 4, false, Duration::from_millis(2500)).await;
    if looks.is_empty() {
        return "I get no picture from the camera, Sir.".into();
    }
    if looks.last().is_some_and(|last| last.scene.sir.is_none() && last.scene.look.people.len() > 1) {
        let known = lock(&session.profiles).people.contains_key(ME);
        return format!("I see several people, Sir, and can't tell which of them is you. {}", if known { "I need a clear look at your face." } else { "Shall I learn your face?" });
    }
    let seen: Vec<Option<(f32, bool)>> = looks
        .iter()
        .map(|sample| {
            let look = &sample.scene.look;
            let hand = look.hands.iter().max_by(|a, b| a.long().total_cmp(&b.long()))?;
            let middle = Rect::from_min_size(Pos2::ZERO, look.size).shrink(hand.long());
            Some((hand.long() / look.size.x, !middle.contains(hand.palm())))
        })
        .collect();
    let (dark, someone) = (looks.iter().any(|s| s.scene.look.dark), looks.iter().any(|s| !s.scene.look.people.is_empty()));
    let lately = lock(&steer::LATELY).filter(|(at, ..)| at.elapsed() < Duration::from_secs(900));
    let line = sight(&seen, someone, dark, lately.map(|(_, had, rate, look)| (had, rate, look))) + if games { " Your hands steer while you play, too." } else { "" };
    // (The rings: five on the main screen, four on each other one.)
    let all = 1 + 4 * crate::monitors::recent().len();
    match screens_known() {
        _ if seen.iter().all(Option::is_none) => line,
        None => format!("{line} I don't know yet where your screens are. Shall I learn where your screens are?"),
        Some((shown, clicks, _)) if shown * 2 < all && clicks < 10 => format!("{line} I know only {shown} of {all} places on your screens. Shall I learn where your screens are?"),
        _ => line,
    }
}

/// What he says of Sir's hand: in which of these looks he saw it, how large (its palm, as a part
/// of the picture's width) and whether at the edge. And how it went when it last steered: in how
/// many of a hundred pictures he had it, how many of them came a second and how long one took (ms).
fn sight(seen: &[Option<(f32, bool)>], someone: bool, dark: bool, lately: Option<(f32, f32, f32)>) -> String {
    let there: Vec<(f32, bool)> = seen.iter().copied().flatten().collect();
    let mut line = match there.len() {
        0 if dark => "It's too dark to see anything, Sir.",
        0 if !someone => "I see nobody there, Sir.",
        0 => "I see you, Sir, but no hand.",
        n if n < seen.len() => "I see your hand only now and then, Sir.",
        _ => "Yes, Sir, I see your hand.",
    }
    .to_string();
    if there.iter().any(|(size, _)| *size < 0.04) {
        line += " It is far from the camera: very small in the picture.";
    } else if there.iter().any(|(_, edge)| *edge) {
        line += " It is at the edge of the picture.";
    }
    if let Some((had, rate, look)) = lately {
        // (Read in less than half the time between two pictures, and still so few: the camera gave no more.)
        let why = match rate < 20. {
            true if look < 500. / rate => " The light is dim for the camera.",
            true => " The PC was busy.",
            false => "",
        };
        line += &format!(" When it last steered I had it in {had:.0} of 100 pictures, and {rate:.0} came a second.{why}");
    }
    line
}

/// The part of the picture about a hand: what it holds reaches out of it on every side.
fn about(hand: &Hand) -> Rect {
    Rect::from_center_size(hand.palm(), eframe::egui::Vec2::splat(hand.long() * 5.5))
}

/// What he may ask again with an "And now?".
fn asked_just_now() -> Option<Value> {
    lock(&ASKED).as_ref().filter(|(at, _)| at.elapsed() < Duration::from_secs(60)).map(|(_, args)| args.clone())
}

/// Whether he holds a hand up to the camera right now: "What's this?" is then about that.
fn showing() -> bool {
    session().is_some_and(|session| {
        let (data, now) = (lock(&session.data), session.now());
        data.scenes.iter().any(|scene| scene.fresh(now) && scene.look.hands.iter().any(|hand| shown(hand, scene.look.size)))
    })
}

/// His picture model is loaded ahead of a question (a phone's camera is open for one).
pub(crate) async fn opens_eyes(tools: &ToolContext) {
    if let Err(why) = eyes::opens(&tools.config.snapshot(), &models(tools)).await {
        tracing::info!("[EYES] Not loaded ahead: {why}");
    }
}

/// What his picture model says to `question` about a picture; `otherwise`: what he says when it has no answer.
pub(crate) async fn about_picture(tools: &ToolContext, picture: &image::RgbaImage, question: &str, otherwise: &str) -> Result<String, String> {
    let picture = ColorImage::from_rgba_unmultiplied([picture.width() as usize, picture.height() as usize], picture);
    eyes::ask(&tools.config.snapshot(), &models(tools), &picture, Rect::EVERYTHING, question).await.map_err(|e| wordless(tools, &e, otherwise))
}

/// Why his picture model has no answer, for Sir: it is still on its way, or `otherwise`.
fn wordless(tools: &ToolContext, why: &str, otherwise: &str) -> String {
    tracing::info!("[camera] His picture model did not answer: {why}");
    if eyes::there(&models(tools)) { otherwise.into() } else { "I'm getting the model that puts pictures into words, 668 megabytes. That takes a few minutes.".into() }
}

/// What Sir holds up, or with `text` what is written on it.
async fn holding(session: &Session, tools: &ToolContext, text: bool) -> Result<String, String> {
    let mut best: Option<(Sample, Option<Rect>)> = None;
    for side in session.sides() {
        let mut looks = session.look(side, Want { names: false, hands: Hands::All }, 3, true, Duration::from_millis(2500)).await;
        let hand = |s: &Sample| s.scene.look.hands.iter().filter(|h| shown(h, s.scene.look.size)).max_by(|a, b| a.long().total_cmp(&b.long())).map(about);
        let Some(last) = looks.pop() else { continue };
        let part = hand(&last);
        if part.is_some() || best.is_none() {
            best = Some((last, part));
        }
        if part.is_some() {
            break;
        }
    }
    let (sample, hand) = best.ok_or("I have no picture right now.")?;
    let size = sample.scene.look.size;
    let whole = Rect::from_min_size(Pos2::ZERO, size);
    // Something large hides the hand that holds it: then he looks at Sir.
    let part = hand.or_else(|| sample.scene.person().map(|p| p.rect.expand2(p.rect.size() * 0.15))).unwrap_or(whole).intersect(whole);
    let thing = held(&sample.things, part, hand.is_some());
    let cfg = tools.config.snapshot();
    if text {
        let words = eyes::ask(&cfg, &models(tools), &sample.image, part, WRITTEN).await.map_err(|e| wordless(tools, &e, "I can't read it right now."))?;
        return Ok(if words.to_lowercase().starts_with("nothing") { "I can't read anything on it. Hold it closer to the camera.".into() } else { format!("It says: {words}") });
    }
    let said = eyes::ask(&cfg, &models(tools), &sample.image, part, HELD).await.map_err(|e| wordless(tools, &e, "I can't tell what it is."));
    let what = match &said {
        // (Where something large hides the hand, what the detector is sure of counts too.)
        Ok(answer) => plain(answer).or_else(|| thing.filter(|t| hand.is_none() && t.score > 0.6).map(|t| a(t.name))),
        Err(_) => thing.map(|t| a(t.name)),
    };
    match what {
        Some(what) => {
            log::note("shown", &what);
            lock(&session.data).tell(&format!("You showed me {what}."));
            Ok(format!("That's {what}."))
        }
        None if hand.is_some() => said.map(|_| "Your hand is empty.".into()),
        None if said.is_ok() => Ok("I can't see anything in your hands. Hold it up to the camera.".into()),
        None => Err("I can't see your hand. Hold it up to the camera.".into()),
    }
}

/// The thing the detector found in Sir's hand: small enough to be held, nearest to the middle.
fn held(things: &[Thing], part: Rect, hand: bool) -> Option<&Thing> {
    let reach = part.width() * if hand { 0.45 } else { 0.7 };
    let fits = |t: &&Thing| t.name != vision::PERSON && t.score > 0.35 && !objects::WORN.contains(&t.name) && !objects::ABOUT.contains(&t.name) && part.contains(t.rect.center()) && t.rect.area() < part.area() && t.rect.center().distance(part.center()) < reach;
    things.iter().filter(fits).max_by(|a, b| a.score.total_cmp(&b.score))
}

/// The model's answer as a thing: "The person is holding a blue mug." → "a blue mug". None: the
/// hand is empty.
fn plain(answer: &str) -> Option<String> {
    let line = answer.lines().next().unwrap_or("").trim().trim_end_matches('.').trim();
    let lower = line.to_lowercase();
    if lower.is_empty() || ["nothing", "none", "empty", "an empty hand", "no object"].iter().any(|n| lower == *n || lower.starts_with(&format!("{n} "))) || lower.contains("hand is empty") || lower.contains("holding nothing") || lower.contains("not holding") {
        return None;
    }
    let start = ["is holding up ", "is holding ", "are holding ", "holding up ", "holding "].iter().find_map(|h| lower.find(h).map(|i| i + h.len())).unwrap_or(0);
    let thing = line.get(start..).unwrap_or(line).trim();
    let first = thing.split(' ').next().unwrap_or("");
    let article = matches!(&*first.to_lowercase(), "a" | "an" | "the" | "two" | "three" | "some" | "your" | "his" | "their");
    // (The capital that begins his sentence goes, the one of a name stays: "a Nintendo Switch".)
    let thing = if article || !thing.chars().skip(1).any(char::is_uppercase) { format!("{}{}", first.to_lowercase(), &thing[first.len()..]) } else { thing.to_string() };
    Some(if article || thing.split(' ').count() > 3 { thing } else { a(&thing) })
}

/// A question the picture model answers.
async fn answer(session: &Session, tools: &ToolContext, question: &str, room: bool) -> Result<String, String> {
    for side in session.sides() {
        let Some(sample) = session.look(side, Want::default(), 1, false, Duration::from_millis(2500)).await.pop() else { continue };
        let size = sample.scene.look.size;
        let whole = Rect::from_min_size(Pos2::ZERO, size);
        if sample.scene.look.dark {
            return Err("It's too dark to see anything.".into());
        }
        let person = sample.scene.person().or(sample.scene.look.people.first());
        // (Nobody at the desk: he may stand where the room's camera sees him, if it is there.)
        if person.is_none() && !room && side == FRONT && session.enabled[ROOM] && session.frame(ROOM).is_some() {
            continue;
        }
        let part = person.filter(|_| !room).map_or(whole, |p| p.rect.expand2(vec2(p.rect.width() * 0.4, p.rect.height() * 0.15)).intersect(whole));
        let cfg = tools.config.snapshot();
        return eyes::ask(&cfg, &models(tools), &sample.image, part, question).await.map_err(|e| wordless(tools, &e, "I can see you, but I can't put it into words right now."));
    }
    Err("I have no picture right now.".into())
}

/// Keeps a face, from several sides.
async fn learn(session: &Session, name: &str) -> Result<String, String> {
    let name = if name.is_empty() || name == ME { ME.to_string() } else { Profiles::name(name)? };
    let mut profiles = lock(&session.profiles).clone();
    let (mut views, mut trouble) = (0, None);
    let until = Instant::now() + Duration::from_secs(6);
    while Instant::now() < until && views < 6 {
        let mut looked = false;
        for side in session.sides() {
            let Some(sample) = session.look(side, Want { names: true, hands: Hands::None }, 1, false, Duration::from_millis(1500)).await.pop() else { continue };
            looked = true;
            let scene = &sample.scene;
            let clear: Vec<usize> = (0..scene.look.people.len()).filter(|i| !scene.look.people[*i].print.is_empty()).collect();
            let others: Vec<usize> = clear.iter().copied().filter(|i| Some(*i) != scene.sir).collect();
            let who = if name == ME { scene.sir.filter(|i| clear.contains(i)).or(clear.first().copied().filter(|_| clear.len() == 1)) } else { others.first().copied().filter(|_| others.len() == 1).or(clear.first().copied().filter(|_| clear.len() == 1)) };
            let Some(who) = who else {
                if clear.len() > 1 {
                    trouble = Some("I see more than one face. Show me one at a time.".to_string());
                }
                continue;
            };
            match profiles.add(&name, &scene.look.people[who].print) {
                Ok(fresh) => views += usize::from(fresh),
                Err(e) => trouble = Some(e),
            }
        }
        if !looked {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    if views == 0 && !profiles.people.contains_key(&name) {
        return Err(trouble.unwrap_or_else(|| "I can't see a face clearly. Look at the camera in good light.".into()));
    }
    profiles.save(&session.vault)?;
    *lock(&session.profiles) = profiles;
    Ok(if name == ME { "I'll know your face from now on.".into() } else { format!("I'll recognize {} from now on.", crate::kit_notes::capitalised(&name)) })
}

/// Answers from what he remembers, and from how long Sir has been sitting here.
fn history(what: &str) -> String {
    if what != "sitting" {
        return log::answer(what, &log::entries(), chrono::Local::now());
    }
    let Some(session) = session() else { return OFF.into() };
    let (now, data) = (session.now(), lock(&session.data));
    let time = |since: u64| spoken_duration((now.saturating_sub(since) / 1000) as i64);
    match (data.edges.reading(now).present, data.posture, data.here) {
        (Some(false), ..) => "You're not in the room.".into(),
        (_, Some((standing, since)), _) => format!("You've been {} for {}.", if standing { "standing" } else { "sitting" }, time(since)),
        (_, None, Some(since)) => format!("You've been here for {}.", time(since)),
        _ => "I haven't seen you long enough to say.".into(),
    }
}

/// For a question while he is not watching: the cameras for a moment, and off again with the
/// last question that needs them.
struct Glance;

static GLANCES: Mutex<usize> = Mutex::new(0);

impl Glance {
    fn new() -> Self {
        *lock(&GLANCES) += 1;
        Self
    }
}

impl Drop for Glance {
    fn drop(&mut self) {
        let mut glances = lock(&GLANCES);
        *glances -= 1;
        if *glances == 0 && !is_open() && session().is_some_and(|s| !s.always.load(Ordering::Acquire)) {
            end();
        }
    }
}

async fn glance(tools: &ToolContext) -> Result<(Arc<Session>, Glance), String> {
    choose_webcam(tools).await?;
    let after = Glance::new();
    let session = start(tools, &Handle::current(), false)?;
    // (The models load in a second or two; at the very first time they are fetched.)
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        if session.ready.load(Ordering::Acquire) && session.sides().iter().any(|side| session.frame(*side).is_some()) {
            return Ok((session, after));
        }
        let (source, info) = {
            let data = lock(&session.data);
            (session.sides().iter().map(|side| data.source[*side].clone()).find(|s| s != "Connecting" && s != "Live"), data.info.clone())
        };
        session.wanted.store(true, Ordering::Release);
        if let Some(why) = source.filter(|_| Instant::now() + Duration::from_secs(16) > until) {
            return Err(why);
        }
        if Instant::now() > until || session.stop.is_cancelled() {
            return Err(if session.ready.load(Ordering::Acquire) { "I get no picture from the camera.".into() } else { format!("I'm not ready to look yet. {info}") });
        }
        tokio::time::sleep(Duration::from_millis(60)).await;
    }
}

/// Looks through the cameras until `read` finds something in a picture (a code he holds up).
pub async fn until<T: Send + 'static>(tools: &ToolContext, patience: Duration, read: fn(&ColorImage) -> Option<T>) -> Result<Option<T>, String> {
    let (session, _camera) = glance(tools).await?;
    let (ends, mut last) = (Instant::now() + patience, [None; 2]);
    while Instant::now() < ends && !session.stop.is_cancelled() {
        for side in session.sides() {
            session.wanted.store(true, Ordering::Release);
            let Some(frame) = session.frame(side).filter(|frame| last[side] != Some(frame.at)) else { continue };
            last[side] = Some(frame.at);
            let found = tokio::task::spawn_blocking(move || read(&frame.image)).await.map_err(|e| e.to_string())?;
            if found.is_some() {
                return Ok(found);
            }
        }
        tokio::time::sleep(Duration::from_millis(80)).await;
    }
    Ok(None)
}

/// With no camera chosen and one webcam on the PC, it is that one.
async fn choose_webcam(tools: &ToolContext) -> Result<(), String> {
    let vault = tools.pim.config().vault();
    let setup = Setup::load(vault);
    if setup.usb.is_some() || setup.tapo.is_some() {
        return Ok(());
    }
    let found = tokio::task::spawn_blocking(crate::camera_feed::connected).await.unwrap_or_default();
    match found.as_slice() {
        [only] => {
            let only = only.clone();
            set(vault, |setup| setup.usb = Some(only))
        }
        [] => Err("I can't find a webcam on this PC.".into()),
        _ => {
            open();
            Err("I found more than one webcam. Choose yours in Room camera.".into())
        }
    }
}

/// Whether another program can use the webcam while he watches.
fn shared() -> bool {
    #[cfg(target_os = "linux")]
    return crate::camera_feed::share::is_there();
    #[cfg(not(target_os = "linux"))]
    true
}

async fn share() -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        if !shared() {
            crate::camera_feed::share::set_up().await?;
        }
        Ok(format!("Choose \"{}\" as the camera in Discord or any other program. We can both use it from now on.", crate::camera_feed::SHARED))
    }
    #[cfg(not(target_os = "linux"))]
    Ok("Windows lets us both use the webcam. Just open it in the other program.".into())
}

/// Keeps the way back of a switch that changed something ("undo that", "… for an hour").
fn keep_back(done: &'static str, back: Value) {
    crate::undo::keep(crate::undo::Step { done, interface: None, made: None, windows: Vec::new(), widgets: Vec::new(), calls: vec![(TOOL, back)] });
}

/// "Remove the other camera": one of the two goes out of his setup, the Tapo with its login, so that one only after a yes.
async fn one_less(tools: &ToolContext, which: &str, sure: bool) -> Result<String, String> {
    let (vault, setup) = (tools.pim.config().vault(), Setup::load(tools.pim.config().vault()));
    let tapo = match (which, setup.tapo.is_some(), setup.usb.is_some()) {
        (_, false, false) => return Err("I have no camera, Sir.".into()),
        ("webcam", false, true) => false,
        (_, false, true) => return Ok("The webcam is the only camera I have, Sir.".into()),
        ("webcam" | "other", true, false) => return Ok("The Tapo is the only camera I have, Sir.".into()),
        (which, true, _) => which != "webcam",
    };
    if tapo && !sure {
        tools.focus.note_offer(crate::focus::PendingOffer { tool: TOOL.into(), args: json!({ "action": "remove_camera", "target": "tapo", "sure": true }), terminate: None });
        return Ok("Its login goes with it, Sir. Shall I remove the Tapo camera?".into());
    }
    if crate::smart_home::guarded() {
        return Err(crate::tools::NOT_CARRIED_OUT.into());
    }
    set(vault, |setup| if tapo { setup.tapo = None } else { setup.usb = None })?;
    let left = if tapo { setup.usb.is_some() } else { setup.tapo.is_some() };
    // (He watches on through the one that is left.)
    if watching() {
        end();
        if left {
            Box::pin(run(tools, &json!({ "action": if setup.always { "watch" } else { "preview" } }))).await?;
        }
    }
    Ok(match (tapo, left) {
        (true, true) => "The Tapo is gone, Sir. I see through your webcam alone.",
        (true, false) => "The Tapo is gone, Sir. I have no camera now.",
        (false, true) => "The webcam is gone, Sir. I see through the Tapo alone.",
        (false, false) => "The webcam is gone, Sir. I have no camera now.",
    }
    .into())
}

pub async fn run(tools: &ToolContext, args: &Value) -> Result<String, String> {
    let action = args["action"].as_str().unwrap_or("");
    if !tools.caller.is_sir() {
        return Err("Only the owner can use Room camera.".into());
    }
    if action == "remove_camera" {
        return one_less(tools, args["target"].as_str().unwrap_or("other"), args["sure"] == true).await;
    }
    if action == "setup" {
        if !crate::gui::windows_supported() {
            return Err("Use Room camera on the PC.".into());
        }
        open();
        return Ok("Room camera is open.".into());
    }
    if action == "calibrate" && args["on"] == false {
        remote::calibrate(false);
        return Ok("Stopped, Sir.".into());
    }
    // "What does the fist do?", "delete the gesture for mute."
    if let Some(of) = args["gesture"].as_str().filter(|_| matches!(action, "gesture_list" | "forget_gesture")) {
        return about_gesture(tools, args, of, action == "forget_gesture");
    }
    // "Hand control is too fast."
    if let Some(pace) = args["pace"].as_str() {
        let mut moves = (*moves()).clone();
        let was = moves.speed;
        moves.speed = (was * if pace == "faster" { 1.3 } else { 1.0 / 1.3 }).clamp(0.3, 3.0);
        if (moves.speed - was).abs() < 0.01 {
            return Ok(format!("It is as {} as it goes, Sir.", if pace == "faster" { "fast" } else { "slow" }));
        }
        if !crate::smart_home::guarded() {
            remote::keep(moves)?;
        }
        return Ok(format!("Your hand moves the pointer {} now, Sir.", if pace == "faster" { "faster" } else { "more slowly" }));
    }
    if action == "gesture_list" {
        let begin = format!("Your hands steer the PC once you {}.", begins());
        if crate::gui::windows_supported() {
            open();
            remote::edit(Edit::List);
            return Ok(format!("Here are your gestures. {begin}"));
        }
        let all: Vec<String> = moves().all.iter().map(|gesture| format!("- {}: {}", gesture.words(), means(&gesture.does))).collect();
        return Ok(crate::kit::say(format!("{begin}\n\n{}", all.join("\n")), begin));
    }
    if crate::smart_home::guarded() {
        return Ok(crate::tools::NOT_CARRIED_OUT.into());
    }
    if action == "on_screen" {
        return reads::what(tools).await;
    }
    let target = args["target"].as_str().unwrap_or("").trim().to_lowercase();
    let target = words::subject(&target);
    let vault = tools.pim.config().vault();
    let rt = Handle::current();
    match action {
        "stop" => {
            if Setup::load(vault).always {
                keep_back("I'm watching again", json!({ "action": "watch" }));
            }
            end();
            set(vault, |setup| setup.always = false)?;
            return Ok("I've stopped watching.".into());
        }
        "watch" => {
            choose_webcam(tools).await?;
            let already = session().is_some_and(|s| s.always.load(Ordering::Acquire) && !s.blind.load(Ordering::Acquire));
            let was = Setup::load(vault).always;
            set(vault, |setup| setup.always = true)?;
            start(tools, &rt, true)?;
            if !was {
                keep_back("I've stopped watching", json!({ "action": "stop" }));
            }
            if args["show"] == true {
                open();
                return Ok("Here is what I see.".into());
            }
            return Ok(match (kept_out(), already, Setup::load(vault).usb.is_some() && !shared()) {
                (Some(game), ..) => format!("I'm watching. Your hands have no say while {game} is in front."),
                (_, true, _) => "I'm watching already.".into(),
                (.., false) => "I'm watching.".into(),
                _ => "I'm watching. Shall I share your camera with Discord as well?".into(),
            });
        }
        "preview" => {
            choose_webcam(tools).await?;
            open();
            let session = start(tools, &rt, Setup::load(vault).always)?;
            lock(&session.data).overview = args["overview"].as_bool().unwrap_or(false);
            return Ok("Here is what I see.".into());
        }
        "hide" => {
            close();
            return Ok(if watching() { "Hidden. I'm still watching." } else { "Hidden." }.into());
        }
        "status" => {
            let Some(session) = session() else { return Ok(OFF.into()) };
            let data = lock(&session.data);
            let trouble: Vec<&str> = session.sides().into_iter().map(|side| data.source[side].as_str()).filter(|s| *s != "Live").collect();
            return Ok(if trouble.is_empty() { "Yes, I'm watching.".into() } else { format!("I'm trying to. {}.", trouble.join(". ").trim_end_matches('.')) });
        }
        "gestures" => {
            if let Some(on) = args["in_games"].as_bool() {
                set(vault, |setup| (setup.in_games, setup.hands_off) = (on, setup.hands_off && !on))?;
                // (A hand that is at work over the game lets go now.)
                if let Some(session) = session().filter(|_| !on && he_plays()) {
                    session.follows.store(false, Ordering::Release);
                }
                return Ok(if on { "Your hands steer while you play, too." } else { "While a game is in front, your hands have no say." }.into());
            }
            let on = args["on"].as_bool().unwrap_or(true);
            if Setup::load(vault).hands_off == on {
                keep_back(if on { "your hands no longer steer the PC" } else { "your hands steer the PC again" }, json!({ "action": "gestures", "on": !on }));
            }
            set(vault, |setup| setup.hands_off = !on)?;
            return Ok(if !on {
                "Your hands no longer steer the PC.".into()
            } else if let Some(game) = kept_out() {
                format!("Hand control is on. {game} is in front, and there your hands have no say.")
            } else if watching() {
                format!("Your hands steer the PC once you {}.", begins())
            } else {
                "Hand control is on, but I'm not watching. Shall I start watching?".to_string()
            });
        }
        "upright" => {
            let session = session().filter(|_| watching()).ok_or(OFF)?;
            session.upright.store(true, Ordering::Release);
            return Ok("Noted, Sir. I'll go by how you sit now.".into());
        }
        "hand" => return Ok(hand(args["games"] == true).await),
        "photo" => return photo::take(tools, args["seconds"].as_u64().unwrap_or(3)).await,
        "game" if args["score"] == true => return Ok(game::score()),
        "game" => return game::play(tools).await,
        "calibrate" => {
            if !crate::gui::windows_supported() {
                return Err("I learn that at the PC, Sir.".into());
            }
            if he_plays() {
                return Err("I read no hands while a game is in front, Sir.".into());
            }
            choose_webcam(tools).await?;
            start(tools, &rt, Setup::load(vault).always)?;
            remote::calibrate(true);
            return Ok("Hold your fingertip over each ring.".into());
        }
        "uncalibrate" => {
            remote::forget_screens()?;
            return Ok("Forgotten. The pointer just follows your hand now.".into());
        }
        "teach_gesture" => {
            let said = |what: &str| crate::intents::normalize_phrase(args[what].as_str().unwrap_or(""));
            let (shown, order) = (said("gesture"), said("order"));
            // (The one he has just been shown, and asked about.)
            let newest = || moves().all.iter().rev().find(|gesture| gesture.does == Deed::Nothing).map(|gesture| gesture.steps.clone());
            let steps = if shown == NEW { newest() } else { words::gesture(&shown).filter(|(_, rest)| rest.is_empty()).map(|(steps, _)| steps) };
            // (What he was only shown goes the way his deed needs: `Gesture::give`.)
            let way = steps.as_ref().filter(|_| shown != NEW).and_then(|steps| steps.last()).map(|last| &last.way);
            let does = if order.is_empty() { Deed::Nothing } else { words::deed(&order, way).ok_or("That's no order I know, Sir.")? };
            if steps.is_none() && words::takes_hold(&shown).is_some() {
                return Err("Your open hand is what takes hold of the PC, Sir. It can't mean anything else.".into());
            }
            let Some(steps) = steps else {
                if !crate::gui::windows_supported() {
                    return Err("Gestures are shown to me at the PC, Sir.".into());
                }
                choose_webcam(tools).await?;
                open();
                start(tools, &rt, Setup::load(vault).always)?;
                remote::edit(Edit::Teach(does));
                return Ok("Show it to me, then hold still.".into());
            };
            let mut moves = Moves::clone(&moves());
            if let Some(sign) = moves.never_shown(&steps) {
                tools.focus.note_offer(crate::focus::PendingOffer { tool: TOOL.into(), args: serde_json::json!({ "action": "teach_gesture", "order": args["order"] }), terminate: None });
                return Ok(format!("I don't know your {} yet, Sir. Shall I learn a new sign for it?", sign.name().trim_start_matches("My ").to_lowercase()));
            }
            let mut new = Gesture { steps: steps.clone(), does: Deed::Nothing };
            new.give(does);
            // (Held up on its own it counts at any time, like a thumb.)
            let alone = matches!(&new.steps[..], [step] if step.other.is_none() && step.way == Way::Still && !gestures::common(step.hand));
            let line = format!("Noted. {} now means {}{}.", new.words(), means(&new.does), if alone { "" } else { " while your hand steers the PC" });
            match moves.all.iter_mut().find(|gesture| gesture.steps == steps) {
                Some(old) => *old = new,
                None => moves.all.push(new),
            }
            keep_moves(moves)?;
            return Ok(line);
        }
        // (He was shown a new gesture, and nobody has said what it is for.)
        "ask_gesture" => {
            const QUESTION: &str = "Got it. What shall it do, Sir?";
            crate::missing::run(&serde_json::json!({ "question": QUESTION, "orders": [format!("when {NEW}, {{}}")], "tool": TOOL }))?;
            let _ = tools.stark.events.send(crate::stark::StarkEvent::Say(QUESTION.into()));
            return Ok(QUESTION.into());
        }
        "videos" => {
            let on = args["on"].as_bool().unwrap_or(true);
            set(vault, |setup| setup.plays_on = !on)?;
            return Ok(match (on, watching()) {
                (false, _) => "Your videos play on when you leave the room.",
                (true, true) => "I'll pause your video when you leave the room.",
                (true, false) => "I'll pause your video when you leave the room, but for that I have to see you. Shall I start watching?",
            }
            .into());
        }
        "history" => return Ok(history(target)),
        "forget" => {
            log::clear();
            let session = session();
            match &session {
                Some(session) => {
                    let mut data = lock(&session.data);
                    data.news.clear();
                    data.objects.clear(vault);
                }
                None => objects::Objects::default().clear(vault),
            }
            return Ok("I've forgotten what I saw.".into());
        }
        "unlearn" => {
            forget(vault, target)?;
            return Ok(if target == ME { "I've forgotten your face.".into() } else { format!("I've forgotten the face of {}.", crate::kit_notes::capitalised(target)) });
        }
        "share" => return share().await,
        "reps" => {
            if args["question"].is_string() || target == "stop" {
                return reps::without_a_look(args);
            }
            let (session, camera) = glance(tools).await?;
            return reps::begin(session, args, camera);
        }
        "fingers" | "holding" | "look" | "people" | "describe" | "learn" => {
            let (session, _after) = glance(tools).await?;
            if matches!(action, "fingers" | "holding") {
                *lock(&ASKED) = Some((Instant::now(), args.clone()));
            }
            return match action {
                "fingers" => fingers(&session).await,
                "holding" => holding(&session, tools, target == "text").await,
                "learn" => learn(&session, target).await,
                "look" => answer(&session, tools, args["question"].as_str().unwrap_or("What do you see? Answer in one or two short sentences."), target == "room").await,
                _ => {
                    // (A session that has just begun has no steady reading yet.)
                    for side in session.sides() {
                        session.look(side, Want::default(), if session.now() < 5000 { 5 } else { 1 }, action == "describe", Duration::from_millis(4000)).await;
                    }
                    let shown = session.shown.load(Ordering::Acquire);
                    let preview = preview();
                    session.shown.store(shown, Ordering::Release);
                    Ok(preview.as_ref().map(if action == "describe" { describe } else { people }).unwrap_or_else(|| OFF.into()))
                }
            };
        }
        "recall" if objects::known(target) => {
            if let Some(session) = session() {
                let data = lock(&session.data);
                let mut current = objects::Objects::default();
                let (line, _) = current.locate(&data.scenes, target, session.now());
                if current.selected.is_some() { return Ok(line); }
                return Ok(data.objects.recall(target));
            }
            return Ok(objects::Objects::load(vault).recall(target));
        }
        "clear_locations" => {
            match session() {
                Some(session) => lock(&session.data).objects.clear(vault),
                None => objects::Objects::default().clear(vault),
            }
            return Ok("I've forgotten the last object locations.".into());
        }
        "recall" | "locate" if !objects::known(target) => return Err("I don't know that by sight, Sir.".into()),
        "locate" | "follow" | "find" if objects::known(target) => {
            choose_webcam(tools).await?;
            open();
            start(tools, &rt, Setup::load(vault).always)?;
        }
        _ => {}
    }
    let live = session().ok_or(OFF)?;
    if matches!(action, "aim" | "follow" | "find") && live.enabled == [false, true] && lock(&live.data).blocked && !objects::known(target) {
        return Err("This webcam has no motor, so I can't turn it. I still see everything in front of it.".into());
    }
    let mut data = lock(&live.data);
    let mode = match action {
        "manual" => Mode::Manual,
        "locate" if objects::known(target) => Mode::Show(target.into()),
        "aim" if ["left", "right", "up", "down"].contains(&target) => Mode::Manual,
        "find" | "follow" if !target.is_empty() => {
            let known = target == ME
                || objects::known(target)
                || data.scenes[live.primary].marks.iter().any(|m| m.matches(target))
                || lock(&live.profiles).people.contains_key(target);
            if !known {
                return Err("Choose a visible numbered person, a learned name or a supported object.".into());
            }
            if action == "find" {
                Mode::Find(target.into(), 0)
            } else {
                Mode::Follow(target.into())
            }
        }
        _ => return Err("Choose left, right, up, down or a tracking target.".into()),
    };
    data.cancel_moves();
    data.objects.reset();
    data.overview = false;
    data.motion = Default::default();
    data.mode = mode;
    data.blocked = false;
    data.info = match action {
        "aim" => {
            if live.frame(live.primary).is_none() {
                return Err("Wait for a live picture.".into());
            }
            let (x, y) = match target {
                "left" => (-10, 0),
                "right" => (10, 0),
                "up" => (0, 10),
                _ => (0, -10),
            };
            data.aim(x, y, live.now());
            format!("Looking {target}.")
        }
        "locate" => format!("Looking for the {target}. I'll mark it in the clearest camera view."),
        "follow" if target == ME => "I'll follow you.".into(),
        "follow" => format!("I'll follow {target} when it's in view."),
        "find" => format!("Looking for {target}."),
        _ => "Tracking stopped. I'm still watching.".into(),
    };
    Ok(data.info.clone())
}

#[cfg(test)]
#[path = "room_camera_tests.rs"]
pub(crate) mod tests;
