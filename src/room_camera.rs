//! An explicitly started session. The two sources, inference and protocol
//! delivery live outside the HUD so minimizing the preview changes no rules.
#[path = "room_events.rs"]
mod events;
#[path = "room_objects.rs"]
mod objects;
#[path = "room_tapo.rs"]
mod tapo;
#[path = "room_tracks.rs"]
mod tracks;
#[path = "room_vision.rs"]
mod vision;

use crate::{
    tools::ToolContext,
    vault::{Vault, TOKEN},
};
use eframe::egui::ColorImage;
pub use events::{Event, Reading};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    net::Ipv4Addr,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use tokio::{runtime::Handle, sync::watch};
use tokio_util::sync::CancellationToken;
pub use tracks::{Mark, Teach};
use tracks::{Profiles, Scene, Tracker, ME};

pub const TOOL: &str = "room_camera";
pub const ROOM: usize = 0;
pub const FRONT: usize = 1;
const OFF: &str = "The cameras are off. Say 'start watching' to use them.";
static OPEN: AtomicBool = AtomicBool::new(false);
static SESSION: Mutex<Option<Arc<Session>>> = Mutex::new(None);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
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

pub fn close() {
    OPEN.store(false, Ordering::Release);
    stop();
}

pub fn stop() {
    if let Some(session) = lock(&SESSION).take() {
        session.stop.cancel();
        let mut data = lock(&session.data);
        data.cancel_moves();
        if data.objects.save(&session.vault, session.now(), true).is_err() {
            tracing::warn!("[camera] Couldn't save the last object locations");
        }
    }
    crate::gui::refresh();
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
pub struct Setup {
    pub tapo: Option<Tapo>,
    pub usb: Option<String>,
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
        if Self::load(vault).usb != self.usb {
            let mut profiles = Profiles::load(vault);
            profiles.levels = [None; 2];
            profiles.save(vault)?;
        }
        if self.tapo.is_none() && self.usb.is_none() {
            vault.clear_secret(TOOL, TOKEN);
            return Ok(());
        }
        vault.set_secret(TOOL, TOKEN, &serde_json::to_string(self).map_err(|_| "Could not save cameras.")?)
    }
}

pub fn profiles(vault: &Vault) -> Vec<String> {
    Profiles::load(vault).people.into_keys().collect()
}

pub fn forget(vault: &Vault, name: &str) -> Result<(), String> {
    if watching() {
        return Err("Stop watching before removing a profile.".into());
    }
    let mut profiles = Profiles::load(vault);
    profiles.people.remove(name);
    if name == ME {
        profiles.headset = Default::default();
        profiles.levels = Default::default();
    }
    profiles.save(vault)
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
            Self::Manual => "Manual".to_string(),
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

struct Step {
    pan: i32,
    tilt: i32,
    issued: Instant,
    cancel: CancellationToken,
}

struct Live {
    mode: Mode,
    next_move: u64,
    movement: Option<Step>,
    motor: CancellationToken,
    blocked: bool,
    moving: bool,
    usb_moved: bool,
    scenes: [Scene; 2],
    objects: objects::Objects,
    overview: bool,
    motion: [Option<objects::Motion>; 2],
    source: [String; 2],
    info: String,
    teach: Option<(usize, Teach)>,
    edges: events::Edges,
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
            usb_moved: false,
            scenes: Default::default(),
            objects: Default::default(),
            overview: false,
            motion: Default::default(),
            source: ["Connecting".into(), "Connecting".into()],
            info: "Preparing local vision".into(),
            teach: None,
            edges: Default::default(),
        }
    }

    fn cancel_moves(&mut self) {
        self.movement = None;
        self.motor.cancel();
        self.motor = CancellationToken::new();
    }

    fn aim(&mut self, pan: i32, tilt: i32, now: u64) {
        self.movement = Some(Step { pan, tilt, issued: Instant::now(), cancel: self.motor.clone() });
        self.next_move = now + 950;
    }

    fn events(&mut self, side: usize, both: bool, now: u64) -> Vec<Event> {
        let front = &self.scenes[FRONT];
        let still = !self.moving && now >= self.next_move;
        if both && front.fresh(now) && front.reading.present == Some(true) {
            // A pan upstairs cannot interrupt a clear front view, or count it a second time.
            if side == ROOM {
                return vec![];
            }
            return self.edges.update(now, front.reading, true);
        }
        let (reading, fresh) = if both {
            (Scene::combine(&self.scenes[ROOM], front), self.scenes.iter().all(|scene| scene.fresh(now)))
        } else {
            (self.scenes[side].reading, self.scenes[side].fresh(now))
        };
        self.edges.update(now, reading, still && fresh)
    }

    fn take_move(&mut self) -> Option<Step> {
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
        if let Err(why) = result {
            self.blocked = true;
            self.info = why;
            self.mode = self.mode.object().map(|t| Mode::Show(t.into())).unwrap_or(Mode::Manual);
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

struct Session {
    stop: CancellationToken,
    vault: Vault,
    start: Instant,
    frames: [watch::Receiver<Option<Frame>>; 2],
    enabled: [bool; 2],
    primary: usize,
    data: Mutex<Live>,
}

impl Session {
    fn now(&self) -> u64 {
        self.start.elapsed().as_millis() as u64
    }

    fn frame(&self, side: usize) -> Option<Frame> {
        self.frames[side].borrow().clone().filter(|f| f.at.elapsed() < Duration::from_millis(1300))
    }

    fn failed(&self, side: usize, error: String) {
        let mut data = lock(&self.data);
        data.source[side] = error;
        data.scenes[side] = Scene::default();
        data.motion[side] = None;
        if data.objects.selected == Some(side) {
            data.objects.selected = None;
            if let Some(t) = data.mode.object() {
                data.info = format!("View unavailable. {}", data.objects.recall(t));
            }
        }
        data.edges = Default::default();
        if side == self.primary {
            data.cancel_moves();
        }
    }

    async fn network(self: Arc<Self>, camera: Tapo, frames: watch::Sender<Option<Frame>>) {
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
                _ = tokio::time::sleep(Duration::from_millis(40)) => {}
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

    fn usb(self: Arc<Self>, device: String, frames: watch::Sender<Option<Frame>>) {
        while !self.stop.is_cancelled() {
            let result = crate::camera_feed::watch(&device, &mut |image, aim| {
                if self.stop.is_cancelled() {
                    return false;
                }
                if self.primary == FRONT {
                    let step = lock(&self.data).take_move();
                    if let Some(step) = step {
                        let moved = !step.cancel.is_cancelled();
                        let outcome = if moved { aim(step.pan, step.tilt) } else { Ok(()) };
                        let mut data = lock(&self.data);
                        data.usb_moved |= moved && outcome.is_ok();
                        data.moved(outcome, self.now());
                    }
                }
                frames.send_replace(Some(Frame { image: image.into(), at: Instant::now() }));
                !self.stop.is_cancelled()
            });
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

    fn process(&self, side: usize, scene: Scene, image: &ColorImage, note: Option<String>) -> (Vec<Event>, Option<String>) {
        let now = self.now();
        let mut guard = lock(&self.data);
        if self.stop.is_cancelled() { return (Vec::new(), None); }
        let data = &mut *guard;
        data.source[side] = "Live".into();
        data.motion[side] = data.mode.object().and_then(|label| objects::Motion::from(image, &scene, label));
        data.scenes[side] = scene;
        let mut found = None;
        if !data.moving || side != self.primary {
            data.objects.remember(&data.scenes, side, now, chrono::Utc::now().timestamp());
        }
        if let Some(label) = data.mode.object() {
            let (line, announce) = data.objects.locate(&data.scenes, label, now);
            if announce {
                if matches!(data.mode, Mode::Find(..)) { data.mode = Mode::Follow(label.to_string()); }
                found = Some(line.clone());
            }
            data.info = line;
        }
        if data.objects.save(&self.vault, now, false).is_err() { data.info = "Couldn't save the last object locations.".into(); }
        if let Some(note) = note {
            data.info = note;
            data.edges = Default::default();
        }
        if side == self.primary {
            found = data.steer(self.primary, now).or(found);
        }
        (data.events(side, self.enabled == [true, true], now), found)
    }

    fn analyse(self: Arc<Self>, mut engine: vision::Engine, tools: ToolContext, rt: Handle) {
        let vault = tools.pim.config().vault().clone();
        let mut profiles = Profiles::load(&vault);
        let mut trackers = [Tracker::default(), Tracker::default()];
        let mut last = [None, None];
        let mut tiles = [0; 2];
        {
            let mut data = lock(&self.data);
            data.info = if profiles.people.contains_key(ME) { "Local recognition ready" } else { "Use Learn my face to enable personal triggers." }.into();
            if self.primary == FRONT && profiles.levels != [None; 2] && matches!(&data.mode, Mode::Follow(t) if t == ME) {
                data.mode = Mode::Manual;
            }
        }
        while !self.stop.is_cancelled() {
            let started = Instant::now();
            for side in [FRONT, ROOM] {
                if self.stop.is_cancelled() {
                    return;
                }
                let Some(frame) = self.frame(side) else { continue };
                if last[side] == Some(frame.at) {
                    continue;
                }
                last[side] = Some(frame.at);
                let detail = {
                    let data = lock(&self.data);
                    data.mode.object().map(|t| (t.to_string(), objects::detail_tile(&data.scenes[side], t, &mut tiles[side])))
                };
                let Ok(seen) = engine.observe(&frame.image, detail.as_ref().map(|(s, i)| (s.as_str(), *i))) else {
                    self.failed(side, "Couldn't read the picture.".into());
                    continue;
                };
                if self.stop.is_cancelled() || frame.at.elapsed() > Duration::from_secs(1) {
                    continue;
                }
                let now = self.now();
                if side == FRONT && std::mem::take(&mut lock(&self.data).usb_moved) && profiles.levels != [None; 2] {
                    profiles.levels = [None; 2];
                    lock(&self.data).info = match profiles.save(&vault) {
                        Ok(()) => "Webcam moved. Teach both heights again in a fixed position.".into(),
                        Err(e) => e,
                    };
                }
                let fixed = side == FRONT && (self.primary != FRONT || matches!(lock(&self.data).mode, Mode::Manual | Mode::Show(_)));
                let mut scene = trackers[side].update(&seen, &profiles, now, fixed);
                let teach = {
                    let mut data = lock(&self.data);
                    if data.teach.as_ref().is_some_and(|(i, _)| *i == side) {
                        data.teach.take()
                    } else {
                        None
                    }
                };
                let note = teach.map(|(_, what)| {
                    if matches!(what, Teach::Link) {
                        return trackers[side].follow_here(&mut scene).unwrap_or_else(|s| s);
                    }
                    let mut updated = profiles.clone();
                    match updated.learn(what, &seen) {
                        Ok(message) => match updated.save(&vault) {
                            Ok(()) => {
                                profiles = updated;
                                message
                            }
                            Err(e) => e,
                        },
                        Err(e) => e,
                    }
                });
                let (events, found) = self.process(side, scene, &frame.image, note);
                if self.stop.is_cancelled() {
                    return;
                }
                if let Some(line) = found {
                    let _ = tools.stark.events.send(crate::stark::StarkEvent::Alert(line));
                }
                if !events.is_empty() {
                    let (tools, stop) = (tools.clone(), self.stop.clone());
                    rt.spawn(async move {
                        for event in events {
                            tokio::select! {
                                biased;
                                _ = stop.cancelled() => break,
                                _ = crate::kit_notes::seen(&tools,event) => {}
                            }
                        }
                    });
                }
            }
            std::thread::sleep(Duration::from_millis(115).saturating_sub(started.elapsed()));
        }
    }
}

fn start(tools: &ToolContext, rt: &Handle) -> Result<String, String> {
    if watching() { return Ok("I'm already watching.".into()); }
    let vault = tools.pim.config().vault();
    let setup = Setup::load(vault);
    let enabled = [setup.tapo.is_some(), setup.usb.is_some()];
    if enabled == [false, false] {
        return Err("Select a USB webcam or add a Tapo in Room camera first.".into());
    }
    let (a, room) = watch::channel(None);
    let (b, front) = watch::channel(None);
    let session = Arc::new(Session {
        stop: CancellationToken::new(),
        vault: vault.clone(),
        start: Instant::now(),
        frames: [room, front],
        enabled,
        primary: if enabled[0] { ROOM } else { FRONT },
        data: Mutex::new(Live { objects: objects::Objects::load(vault), ..Live::new() }),
    });
    {
        let mut slot = lock(&SESSION);
        if slot.is_some() {
            return Ok("I'm already watching.".into());
        }
        *slot = Some(session.clone());
    }
    if let Some(camera) = setup.tapo {
        rt.spawn(session.clone().network(camera.clone(), a));
        rt.spawn(session.clone().motors(camera));
    }
    if let Some(device) = setup.usb {
        let session = session.clone();
        rt.spawn_blocking(move || session.usb(device, b));
    }
    let tools = tools.clone();
    let dir = tools.config.read(|c| Path::new(&c.silero_vad_model_path).parent().unwrap_or(Path::new("models")).join("vision"));
    rt.spawn(async move {
        let report = |line| lock(&session.data).info = line;
        let prepared = tokio::select! {
            _ = session.stop.cancelled() => return,
            p = vision::prepare(&dir,&report) => p,
        };
        if let Err(e) = prepared {
            lock(&session.data).info = e;
            return;
        }
        let rt = Handle::current();
        tokio::task::spawn_blocking(move || match vision::Engine::load(&dir) {
            Ok(engine) => session.analyse(engine, tools, rt),
            Err(_) => lock(&session.data).info = "Couldn't load the vision models. Live preview only.".into(),
        });
    });
    Ok("Starting the cameras. Say stop watching to turn them off.".into())
}

pub struct View {
    pub image: Option<Arc<ColorImage>>,
    pub marks: Vec<Mark>,
    pub status: String,
}

pub struct Preview {
    pub overview: bool,
    pub views: [Option<View>; 2],
    pub highlight: Option<(usize, String)>,
    pub info: String,
    pub mode: String,
    pub reading: Reading,
}

pub fn preview() -> Option<Preview> {
    let live = lock(&SESSION).clone()?;
    let now = live.now();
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
            let marks = if image.is_some() && seen.fresh(now) { seen.marks.clone() } else { vec![] };
            View { image, marks, status }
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
    Some(Preview { views, highlight, overview: data.overview, info, mode: data.mode.label(), reading: data.edges.reading(now) })
}

pub fn reading() -> Reading {
    lock(&SESSION).as_ref().map(|s| lock(&s.data).edges.reading(s.now())).unwrap_or_default()
}

pub fn teach(side: usize, what: Teach) -> Result<(), String> {
    let live = lock(&SESSION).clone().ok_or(OFF)?;
    if side > FRONT || live.frame(side).is_none() {
        return Err("Wait for a live picture.".into());
    }
    let mut data = lock(&live.data);
    if data.teach.is_some() {
        return Err("Wait for the current sample to finish.".into());
    }
    if matches!(what, Teach::Height(_)) {
        if side != FRONT || (live.primary == FRONT && (data.moving || live.now() < data.next_move)) {
            return Err("Wait for a stationary front view.".into());
        }
        if live.primary == FRONT {
            data.cancel_moves();
            data.mode = Mode::Manual;
        }
    }
    data.info = "Reading this view".into();
    data.teach = Some((side, what));
    Ok(())
}

pub fn definition() -> Value {
    json!({"type":"function","function":{"name":TOOL,
        "description":"Watch local Tapo and USB video, describe objects, aim, follow or find. Locate opens the clearest live view and highlights an object. Recall its last known location without starting a camera. Start video only on explicit request. Never request credentials.",
        "parameters":{"type":"object","required":["action"],"additionalProperties":false,"properties":{
            "action":{"type":"string","enum":["setup","watch","preview","hide","status","describe","aim","follow","find","locate","recall","clear_locations","manual","stop"]},
            "overview":{"type":"boolean","description":"Show both views together in preview."},
            "target":{"type":"string","description":"A direction, me, a learned name, a numbered person or a common object."}
        }}
    }})
}

fn subject(name: &str) -> &str {
    let name =
        ["the ", "my ", "a ", "dem ", "der ", "die ", "den ", "das ", "meinem ", "meiner ", "meine ", "mein "].into_iter().find_map(|p| name.strip_prefix(p)).unwrap_or(name);
    match name {
        "mich" | "mir" | "myself" => ME,
        "phone" | "mobile phone" | "handy" | "telefon" => "cell phone",
        "dog" | "hund" => "dog",
        "cat" | "katze" => "cat",
        "sofa" => "couch",
        "tasse" | "becher" | "mug" => "cup",
        "water bottle" | "flasche" | "wasserflasche" => "bottle",
        "chair" | "stuhl" => "chair",
        "tastatur" => "keyboard",
        "maus" | "computermaus" | "computer mouse" | "gaming mouse" | "wireless mouse" | "pc mouse" | "gaming maus" => "mouse",
        "monitor" | "television" | "fernseher" => "tv",
        "rucksack" => "backpack",
        "buch" => "book",
        "schere" => "scissors",
        "tisch" => "dining table",
        "notebook" => "laptop",
        "remote control" | "fernbedienung" => "remote",
        "person one" | "person eins" => "person 1",
        "person two" | "person zwei" => "person 2",
        "person three" | "person drei" => "person 3",
        _ => name,
    }
}

pub fn is_stop(text: &str) -> bool {
    command(&crate::intents::normalize_phrase(text)).is_some_and(|args| args["action"] == "stop")
}

pub fn command(s: &str) -> Option<Value> {
    let s = s.strip_prefix("jay ").unwrap_or(s);
    let s = s.strip_prefix("please ").or_else(|| s.strip_prefix("bitte ")).unwrap_or(s);
    for (before, after, action) in [
        ("stop tracking ", "", "manual"), ("stop following ", "", "manual"), ("stop highlighting ", "", "manual"),
        ("show me where ", " is", "locate"), ("show me where is ", "", "locate"), ("show where ", " is", "locate"),
        ("show me ", " on camera", "locate"), ("show me ", " on the camera", "locate"), ("show me ", " in the room", "locate"),
        ("highlight ", "", "locate"), ("put a red box around ", "", "locate"), ("put a box around ", "", "locate"),
        ("zeig mir wo ", " ist", "locate"), ("zeige mir wo ", " ist", "locate"), ("markiere ", "", "locate"),
        ("where did you last see ", "", "recall"), ("where did you see ", " last", "recall"), ("where was ", " last seen", "recall"),
        ("where is ", "", "recall"), ("where's ", "", "recall"), ("wheres ", "", "recall"),
        ("wo ist ", "", "recall"), ("wo hast du ", " zuletzt gesehen", "recall"),
    ] {
        if let Some(name) = s.strip_prefix(before).and_then(|n| n.strip_suffix(after)) {
            let target = subject(name);
            if objects::known(target) { return Some(json!({"action":action,"target":target})); }
        }
    }
    let action = match s {
        "open room camera"
        | "open the room camera"
        | "open camera setup"
        | "open room camera settings"
        | "set up the camera"
        | "set up my camera"
        | "open tapo settings"
        | "öffne die raumkamera"
        | "kamera einrichten" => "setup",
        "start watching"
        | "start watching me"
        | "watch the room"
        | "start watching the room"
        | "watch my room"
        | "start the room camera"
        | "start the tapo camera"
        | "beobachte das zimmer"
        | "beobachte mich"
        | "starte die raumkamera" => "watch",
        "stop watching"
        | "stop watching me"
        | "stop watching the room"
        | "stop the room camera"
        | "turn off the room camera"
        | "stop both cameras"
        | "hör auf zu beobachten"
        | "hoer auf zu beobachten"
        | "hör auf mich zu beobachten"
        | "stoppe die raumkamera"
        | "kamera aus" => "stop",
        "show both cameras" | "show me my cameras" | "show me my camera feeds" | "show my cameras" | "zeig mir meine kameras" | "zeig mir beide kameras" => {
            return Some(json!({"action":"preview","overview":true}));
        }
        "show the camera preview"
        | "show my camera feed"
        | "show me my camera feed"
        | "show the camera feed"
        | "show the room camera"
        | "show me the room camera"
        | "show my room camera"
        | "show the tapo camera"
        | "show tapo"
        | "zeig mir die kamera"
        | "zeig die raumkamera" => "preview",
        "hide the camera preview" | "hide camera preview" | "hide the room camera" | "minimize the camera" | "kamera ausblenden" => "hide",
        "forget object locations" | "clear object locations" | "forget where you saw things" | "vergiss die objektpositionen" => "clear_locations",
        "stop following" | "stop following me" | "stop tracking" | "stop highlighting" | "remove the box" | "stop moving the camera" | "stop looking" | "stop the search" | "folge mir nicht mehr" | "kamera anhalten" => {
            "manual"
        }
        "what can you see"
        | "what do you see"
        | "what can you see in the room"
        | "who can you see"
        | "whos in the room"
        | "what do you see in my room"
        | "was siehst du"
        | "wer ist im zimmer" => "describe",
        "are you watching" | "room camera status" | "camera status" | "beobachtest du mich" => "status",
        _ => {
            for (direction, german) in [("left", "links"), ("right", "rechts"), ("up", "oben"), ("down", "unten")] {
                if ["look ", "pan ", "tilt ", "move the camera ", "turn the camera ", "point the camera ", "look to the ", "camera "]
                    .iter()
                    .any(|p| s.strip_prefix(p) == Some(direction))
                    || ["schau nach ", "schaue nach ", "kamera nach ", "schwenke die kamera nach "].iter().any(|p| s.strip_prefix(p) == Some(german))
                {
                    return Some(json!({"action":"aim","target":direction}));
                }
            }
            for (prefix, action) in [
                ("follow ", "follow"),
                ("track ", "follow"),
                ("folge ", "follow"),
                ("verfolge ", "follow"),
                ("look for ", "find"),
                ("find ", "find"),
                ("suche ", "find"),
                ("finde ", "find"),
            ] {
                if let Some(name) = s.strip_prefix(prefix) {
                    let name = name.strip_suffix(" live").unwrap_or(name);
                    let explicit = name.strip_suffix(" with the camera").or_else(|| name.strip_suffix(" in the room")).or_else(|| name.strip_suffix(" mit der kamera"));
                    let target = subject(explicit.unwrap_or(name));
                    let person = target.strip_prefix("person ").is_some_and(|n| n.parse::<u32>().is_ok());
                    let active = watching();
                    if action == "find" && !active && explicit.is_none() {
                        return None;
                    }
                    if target == ME
                        || person
                        || vision::CLASSES.contains(&target)
                        || explicit.is_some()
                        || (prefix == "follow " && active && target.split_whitespace().count() <= 2)
                    {
                        return Some(json!({"action":action,"target":target}));
                    }
                }
            }
            return None;
        }
    };
    Some(json!({"action":action}))
}

fn describe(snapshot: &Preview) -> String {
    let mut lines = Vec::new();
    for (name, view) in ["Room", "Front"].into_iter().zip(&snapshot.views) {
        let Some(view) = view else { continue };
        if view.image.is_none() {
            lines.push(format!("{name} camera. {}.", view.status));
            continue;
        }
        let objects = view.marks.iter().take(12).map(|m| if m.label == ME { "you" } else { m.label.as_str() }).collect::<Vec<_>>();
        let names = if objects.is_empty() { "No confident detections yet".into() } else { objects.join(", ") };
        lines.push(format!("{name} camera. {names}."));
    }
    if let Some(up) = snapshot.reading.standing {
        lines.push(if up { "You're standing." } else { "You're sitting." }.into());
    }
    if let Some(on) = snapshot.reading.wearing {
        lines.push(if on { "Your headset is on." } else { "Your headset is off." }.into());
    }
    lines.join(" ")
}

pub fn run(tools: &ToolContext, rt: &Handle, args: &Value) -> Result<String, String> {
    let action = args["action"].as_str().unwrap_or("");
    if !tools.caller.is_sir() {
        return Err("Only the owner can use Room camera.".into());
    }
    if action == "setup" {
        if !crate::gui::windows_supported() {
            return Err("Use Room camera on the PC.".into());
        }
        open();
        return Ok("Room camera is open.".into());
    }
    if crate::smart_home::guarded() {
        return Ok(crate::tools::NOT_CARRIED_OUT.into());
    }
    let target = args["target"].as_str().unwrap_or("").trim().to_lowercase();
    let target = subject(&target);
    let vault = tools.pim.config().vault();
    match action {
        "stop" => {
            stop();
            return Ok("I've stopped watching.".into());
        }
        "watch" | "preview" => {
            open();
            let result = start(tools, rt)?;
            if let Some(session) = lock(&SESSION).as_ref() {
                lock(&session.data).overview = args["overview"].as_bool().unwrap_or(false);
            }
            return Ok(result);
        }
        "hide" => {
            OPEN.store(false, Ordering::Release);
            crate::gui::refresh();
            return Ok(if watching() { "Preview hidden. I'm still watching." } else { "Preview hidden." }.into());
        }
        "status" => {
            return Ok(match preview() {
                None => OFF.into(),
                Some(v) => format!("{}. {}. {}", v.mode, v.views.iter().flatten().map(|view| view.status.as_str()).collect::<Vec<_>>().join(", "), v.info),
            })
        }
        "describe" => return Ok(preview().as_ref().map(describe).unwrap_or_else(|| OFF.into())),
        "recall" if objects::known(target) => {
            if let Some(session) = lock(&SESSION).clone() {
                let data = lock(&session.data);
                let mut current = objects::Objects::default();
                let (line, _) = current.locate(&data.scenes, target, session.now());
                if current.selected.is_some() { return Ok(line); }
                return Ok(data.objects.recall(target));
            }
            return Ok(objects::Objects::load(vault).recall(target));
        }
        "clear_locations" => {
            if let Some(session) = lock(&SESSION).clone() { lock(&session.data).objects.clear(vault); }
            else { objects::Objects::default().clear(vault); }
            return Ok("I've forgotten the last object locations.".into());
        }
        "recall" | "locate" if !objects::known(target) => return Err("Choose a supported object, such as a mouse, keyboard, phone or cup.".into()),
        "locate" | "follow" | "find" if objects::known(target) => {
            open();
            start(tools, rt)?;
        }
        _ => {}
    }
    let live = lock(&SESSION).clone().ok_or(OFF)?;
    let mut data = lock(&live.data);
    let mode = match action {
        "manual" => Mode::Manual,
        "locate" if objects::known(target) => Mode::Show(target.into()),
        "aim" if ["left", "right", "up", "down"].contains(&target) => Mode::Manual,
        "find" | "follow" if !target.is_empty() => {
            let known = target == ME
                || vision::CLASSES.contains(&target)
                || data.scenes[live.primary].marks.iter().any(|m| m.matches(target))
                || Profiles::load(tools.pim.config().vault()).people.contains_key(target);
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
            format!("Requested a move {target}.")
        }
        "locate" => format!("Looking for the {target}. I'll mark it in the clearest camera view."),
        "follow" if target == ME => "I'll follow you when I recognize you.".into(),
        "follow" => format!("I'll follow {target} when it's in view."),
        "find" => format!("Looking for {target}."),
        _ => "Tracking stopped. I'm still watching.".into(),
    };
    Ok(data.info.clone())
}

#[cfg(test)]
#[path = "room_camera_tests.rs"]
mod tests;
