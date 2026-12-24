//! The thread that looks, for as long as he watches. It chooses which pictures are worth a look
//! and what to look for in them, so that watching all day costs next to nothing, and hands on
//! what it saw.
use super::{
    about,
    aim::{self, View},
    lock, log, objects,
    remote::Remote,
    shown,
    tracks::{unit, Besides, Tracker, ME},
    vision::{calm, outline, squares, Engine, Found, Person, Thing, CLOSELY, HEAD, PERSON, WIDE},
    Ask, Event, Frame, Hands, Look, Sample, Scene, Session, Want, FRONT, ROOM,
};
use crate::{stark::StarkEvent, tools::ToolContext};
use eframe::egui::{vec2, ColorImage, Pos2, Rect};
use std::{
    sync::{atomic::Ordering, Arc},
    time::{Duration, Instant},
};
use tokio::runtime::Handle;

/// With nothing moving, a look is still taken this often (milliseconds).
const ANYWAY: u64 = 5000;
/// While a hand steers, the faces are looked at this often, and everything else this often once
/// they are not where they were.
const FACES: u64 = 400;
const BETWEEN: u64 = 1500;
/// So often he looks whether something moves beside Sir's head: a hand that goes up, perhaps.
const GLANCE: u64 = 200;
/// And so often whether somebody has moved the camera.
const STANDS: u64 = 4000;
/// While a gesture asks for his other hand, it is looked for this often.
const OTHER: u64 = 300;

/// One camera, as the thread goes by it.
#[derive(Default)]
struct Eye {
    tracker: Tracker,
    found: Found,
    scene: Scene,
    /// The picture of the last look in outline, and when that was.
    outline: Vec<u8>,
    looked: u64,
    /// The same of the last glance.
    glanced: Vec<u8>,
    /// While a hand steers: when all was looked at last, and the faces.
    all: u64,
    faces: u64,
    /// When he last looked whether the camera stands where it stood.
    stood: u64,
    /// When the next picture is due, and the next look at all of it.
    due: u64,
    whole: u64,
    /// When his other hand was last looked for.
    sought: u64,
    taken: Option<Instant>,
    /// The last look at the things: when, and how long it took.
    things: (u64, u64),
    /// The last close look at his head, how long it took, and what it told.
    head: (u64, u64),
    wearing: Option<bool>,
    /// Whether a hand is at his head, and since when that is so.
    near: (bool, u64),
    /// Something moved since the things were looked at.
    moved: bool,
    ask: Option<Ask>,
}

/// Whether anything moved between two pictures, in those of their squares that count. (The light
/// as a whole may change.)
fn stirred(before: &[u8], now: &[u8], counts: impl Fn(usize) -> bool) -> bool {
    if before.len() != now.len() || now.is_empty() {
        return true;
    }
    let mean = |squares: &[u8]| squares.iter().map(|v| i32::from(*v)).sum::<i32>() / squares.len() as i32;
    let drift = mean(now) - mean(before);
    before.iter().zip(now).enumerate().filter(|(i, (a, b))| (i32::from(**b) - i32::from(**a) - drift).abs() > 5 && counts(*i)).count() >= 2
}

/// Whether something moved beside Sir's head between two pictures.
fn beside(look: &Look, sir: Option<usize>, before: &[u8], now: &[u8]) -> bool {
    let Some(person) = sir.and_then(|i| look.people.get(i)) else { return false };
    stirred(before, now, |i| person.beside((vec2((i % 32) as f32 + 0.5, (i / 32) as f32 + 0.5) / vec2(32., 18.) * look.size).to_pos2()))
}

/// How long until the next look at all this camera sees: a look that took `cost` ms is a small
/// share of the time as a rule, a larger one while something is about to be told.
fn pause(cost: u64, pending: bool, shown: bool, game: bool) -> u64 {
    match (pending, game) {
        (true, false) => (2 * cost).max(120),
        (true, true) => (4 * cost).max(400),
        (false, true) => (10 * cost).max(1000),
        (false, false) if shown => (2 * cost).max(80),
        (false, false) => (9 * cost).max(500),
    }
    .min(2500)
}

pub(super) fn run(session: Arc<Session>, engine: Engine, tools: ToolContext, rt: Handle) {
    crate::platform::lower_thread_priority();
    *lock(&session.looker) = Some(std::thread::current());
    session.info(if lock(&session.profiles).people.contains_key(ME) { "Watching" } else { "I don't know your face yet." });
    session.ready.store(true, Ordering::Release);
    let mut looker = Looker { remote: Remote::new(session.clone(), tools.clone(), &rt), session, engine, tools, rt, spoke: None };
    let mut eyes = [Eye::default(), Eye::default()];
    let mut quick = false;
    while !looker.session.stop.is_cancelled() {
        let now = looker.session.now();
        if let Some(ask) = lock(&looker.session.ask).take() {
            let eye = &mut eyes[ask.side];
            (eye.due, eye.ask) = (now, Some(ask));
        }
        let Some(side) = [FRONT, ROOM].into_iter().filter(|side| looker.session.enabled[*side]).min_by_key(|side| (eyes[*side].ask.is_none(), eyes[*side].due)) else { break };
        let wait = eyes[side].due.saturating_sub(now);
        if wait > 0 {
            // (A question wakes him, and so does the window.)
            std::thread::park_timeout(Duration::from_millis(wait));
            continue;
        }
        match looker.next(side, eyes[side].taken) {
            Some(frame) => {
                if let Err(e) = looker.look(side, &frame, &mut eyes[side]) {
                    tracing::warn!("[camera] A picture could not be read: {e}");
                    eyes[side].due = looker.session.now() + 1000;
                }
                // (A pointer in Sir's hand waits for no compiler.)
                if looker.remote.follows() != std::mem::replace(&mut quick, looker.remote.follows()) {
                    if quick { crate::platform::normal_thread_priority() } else { crate::platform::lower_thread_priority() }
                }
            }
            None => {
                eyes[side].due = looker.session.now() + 300;
                if eyes[side].ask.as_ref().is_some_and(|ask| Instant::now() > ask.until) {
                    eyes[side].ask = None;
                }
                if side == looker.desk() {
                    looker.remote.let_go();
                }
            }
        }
    }
    looker.remote.let_go();
    super::remote::calibrate(false);
}

struct Looker {
    session: Arc<Session>,
    engine: Engine,
    remote: Remote,
    tools: ToolContext,
    rt: Handle,
    /// When his own voice last sounded.
    spoke: Option<Instant>,
}

impl Looker {
    /// The camera that sees him at his desk: it reads his hands.
    fn desk(&self) -> usize {
        if self.session.enabled[FRONT] { FRONT } else { ROOM }
    }

    /// The next picture of a camera, newer than `after`.
    fn next(&self, side: usize, after: Option<Instant>) -> Option<Frame> {
        let mut frames = self.session.frames[side].clone();
        self.session.wanted.store(true, Ordering::Release);
        self.rt.block_on(async {
            let new = frames.wait_for(|f| f.as_ref().is_some_and(|f| after.is_none_or(|after| f.at > after) && f.at.elapsed() < Duration::from_millis(250)));
            tokio::time::timeout(Duration::from_millis(500), new).await.ok()?.ok()?.clone()
        })
    }

    fn speaking(&mut self) -> bool {
        if crate::tts::output_level() > 0.003 {
            self.spoke = Some(Instant::now());
        }
        // (Between two sentences he is still speaking.)
        self.spoke.is_some_and(|at| at.elapsed() < Duration::from_millis(800))
    }

    fn look(&mut self, side: usize, frame: &Frame, eye: &mut Eye) -> ort::Result<()> {
        let session = self.session.clone();
        let image = &*frame.image;
        let at = frame.at.duration_since(session.start).as_millis() as u64;
        let now = session.now();
        eye.taken = Some(frame.at);
        let game = crate::vram_guard::game_now().is_some();
        // (A hand he holds up for a question means nothing else.)
        let desk = side == self.desk();
        let steers = desk && !game && (super::remote::teaching() || !session.hands_off.load(Ordering::Acquire)) && eye.ask.as_ref().is_none_or(|ask| ask.want.hands == Hands::None);
        if desk && !steers {
            self.remote.let_go();
            if game {
                super::remote::calibrate(false);
            }
        }
        let free = steers && eye.ask.is_none();
        if free && self.remote.follows() && now.saturating_sub(eye.looked) < BETWEEN {
            let both = self.remote.wants_both() && now.saturating_sub(eye.sought) >= OTHER;
            if both {
                eye.sought = now;
            }
            let image = &*calm(image);
            self.hands(side, at, image, both, eye)?;
            if !both && now.saturating_sub(eye.faces) >= FACES {
                eye.faces = now;
                if self.engine.still_there(image, &mut Arc::make_mut(&mut eye.scene.look).people)? && now.saturating_sub(eye.all) < ANYWAY {
                    eye.looked = now;
                    self.still(side, eye, now, image);
                }
            }
            eye.due = now;
            return Ok(());
        }
        let (pending, leaving, doubts, object) = {
            let data = lock(&session.data);
            (data.edges.pending(), data.edges.leaving(), data.edges.doubts_headset(), data.mode.object().is_some())
        };
        let shown_now = session.is_shown();
        let outline = outline(image);
        // (A hand that goes up is not to wait for the next look at everything.)
        let glances = free && eye.scene.sir.is_some();
        if glances && now < eye.whole {
            let stirs = beside(&eye.scene.look, eye.scene.sir, &std::mem::replace(&mut eye.glanced, outline.clone()), &outline);
            if stirs {
                self.hands(side, at, &calm(image), true, eye)?;
            }
            eye.due = if self.remote.follows() { now } else { eye.whole.min(now + GLANCE) };
            return Ok(());
        }
        let stirs = stirred(&eye.outline, &outline, |_| true);
        eye.moved |= stirs;
        if eye.ask.is_none() && !pending && !stirs && !object && !self.remote.pending() && eye.scene.fresh(now) && now.saturating_sub(eye.looked) < ANYWAY {
            // Nothing moved: what the last look found is still so.
            self.still(side, eye, now, image);
            eye.whole = now + pause(0, false, shown_now, game);
            eye.due = if glances { eye.whole.min(now + GLANCE) } else { eye.whole };
            return Ok(());
        }

        let want = Want {
            names: eye.ask.as_ref().is_some_and(|ask| ask.want.names) || eye.tracker.names(&lock(&session.profiles), now),
            hands: match &eye.ask {
                Some(ask) if ask.want.hands != Hands::None => ask.want.hands,
                // (Where they steer nothing too: "what's this?" is about the thing in his hand.)
                _ if desk && !game => Hands::Near,
                _ => Hands::None,
            },
        };
        let began = Instant::now();
        let image = &*calm(image);
        let look = self.engine.look(image, want, &mut eye.found)?;
        let cost = began.elapsed().as_millis() as u64;
        (eye.glanced, eye.outline) = (outline.clone(), outline);
        (eye.looked, eye.all, eye.faces) = (now, now, now);
        // (A hand that steers does not wait for the things in the room.)
        let held = self.remote.held() && eye.ask.is_none();

        // (Someone leaves: a second opinion, now and then, on whether he is really gone.)
        let whole = Rect::from_min_size(Pos2::ZERO, look.size);
        let since = now.saturating_sub(eye.things.0);
        let every = if object { 3 * eye.things.1 } else { (12 * eye.things.1).max(if game { 15_000 } else if shown_now { 2500 } else { 4000 }) };
        let asked = eye.ask.as_ref().is_some_and(|ask| ask.things && ask.want.hands == Hands::None && ask.samples.len() + 1 >= ask.looks);
        let things = if !look.dark && (!held || object) && (eye.things.0 == 0 || asked || (eye.moved || object || eye.tracker.doubting()) && since >= every || leaving && since >= 1500) {
            let began = Instant::now();
            let things = self.engine.things(image, whole, if object { CLOSELY } else { WIDE })?;
            eye.things = (now.max(1), began.elapsed().as_millis() as u64);
            eye.moved = false;
            Some(things)
        } else {
            None
        };

        let besides = Besides {
            things,
            typing: !held && crate::platform::idle_seconds().is_some_and(|idle| idle < 2),
            fixed: side != session.primary || !std::mem::take(&mut lock(&session.data).moved),
        };
        let mut scene = eye.tracker.update(look, besides, &lock(&session.profiles), now);
        if let Some(person) = scene.person() {
            // (He puts it on or takes it off with his hands: right after they were at his head it
            // is looked at more often.)
            let near = person.hand_at_head();
            if near != eye.near.0 {
                eye.near = (near, now);
            }
            let hands = eye.near.1 > 0 && now.saturating_sub(eye.near.1) < 5000;
            let every = (12 * eye.head.1).max(if game { 15_000 } else { 5000 });
            let since = now.saturating_sub(eye.head.0);
            if !held && (eye.head.0 == 0 || doubts || since >= every && stirs || hands && since >= if game { 2500 } else { 700 }) {
                let began = Instant::now();
                eye.wearing = worn(&self.engine.things(image, person.head(), HEAD)?, person);
                eye.head = (now.max(1), began.elapsed().as_millis() as u64);
                scene.reading.wearing = eye.wearing;
            }
        } else {
            eye.wearing = None;
        }

        if let Some(mut ask) = eye.ask.take() {
            let last = ask.samples.len() + 1 >= ask.looks || Instant::now() >= ask.until;
            let things = if ask.things && last && ask.want.hands != Hands::None { self.engine.things(image, close_up(&scene, whole), HEAD)? } else { Vec::new() };
            ask.samples.push(Sample { image: frame.image.clone(), scene: scene.clone(), things });
            if last {
                let _ = ask.reply.send(ask.samples);
            } else {
                eye.ask = Some(ask);
            }
        }

        lock(&session.data).hands[side].clone_from(&scene.look.hands);
        eye.scene = scene.clone();
        self.tell(side, scene, &frame.image);
        if steers {
            let look = &eye.scene.look;
            if now.saturating_sub(eye.stood) >= STANDS || eye.stood == 0 {
                eye.stood = now.max(1);
                let people: Vec<Rect> = look.people.iter().map(|person| unit(person.rect, look.size)).collect();
                if let Some(view) = View::of(&squares(image, aim::WIDE, aim::HIGH), &people) {
                    self.remote.stands(view, look.size);
                }
            }
            let speaking = self.speaking();
            self.remote.see(at, &eye.scene.look, &eye.scene.look.hands, eye.scene.sir, speaking);
        }
        let pending = lock(&session.data).edges.pending() || desk && self.remote.pending();
        // (While his hand steers, the other camera waits for its turn.)
        let next = cost + pause(cost, pending, shown_now, game);
        eye.whole = now + if eye.ask.is_some() || desk && self.remote.follows() { 0 } else { next.max(if self.remote.held() { BETWEEN } else { 0 }) };
        eye.due = if steers && eye.scene.sir.is_some() { eye.whole.min(now + cost + GLANCE) } else { eye.whole };
        Ok(())
    }

    /// The hands of this picture, and nothing else of it.
    fn hands(&mut self, side: usize, at: u64, image: &ColorImage, both: bool, eye: &mut Eye) -> ort::Result<()> {
        let hands = self.engine.follow(image, &eye.scene.look.people, both, &mut eye.found)?;
        lock(&self.session.data).hands[side].clone_from(&hands);
        let speaking = self.speaking();
        self.remote.see(at, &eye.scene.look, &hands, eye.scene.sir, speaking);
        Ok(())
    }

    /// What the last look found is still so.
    fn still(&self, side: usize, eye: &mut Eye, now: u64, image: &ColorImage) {
        eye.scene.at = Some(now);
        eye.scene.fresh_things = false;
        eye.scene.reading.wearing = eye.wearing.filter(|_| eye.scene.sir.is_some());
        self.tell(side, eye.scene.clone(), image);
    }

    /// Hands on what a look saw: to the window, to what he remembers and to what follows from it.
    fn tell(&self, side: usize, scene: Scene, image: &ColorImage) {
        let session = &self.session;
        let now = session.now();
        let (events, found, places, visitor) = {
            let mut guard = lock(&session.data);
            if session.stop.is_cancelled() {
                return;
            }
            let data = &mut *guard;
            if data.source[side] != "Live" {
                // (Another view than before: nobody came or went by that.)
                data.source[side] = "Live".into();
                data.edges.interrupted(session.enabled == [true, true]);
            }
            data.motion[side] = data.mode.object().and_then(|label| objects::Motion::from(image, &scene, label));
            data.scenes[side] = scene;
            if !data.moving || side != session.primary {
                data.objects.remember(&data.scenes, side, now, chrono::Utc::now().timestamp());
            }
            let mut found = None;
            if let Some(label) = data.mode.object() {
                let (line, announce) = data.objects.locate(&data.scenes, label, now);
                if announce {
                    if matches!(data.mode, super::Mode::Find(..)) {
                        data.mode = super::Mode::Follow(label.to_string());
                    }
                    found = Some(line.clone());
                }
                data.info = line;
            }
            if side == session.primary {
                found = data.steer(side, now).or(found);
            }
            let both = session.enabled == [true, true] && data.source.iter().all(|s| s == "Live");
            let visitor = data.scenes[side].marks.iter().find(|m| m.class == PERSON && m.label != ME && !m.label.starts_with("person ")).map(|m| m.label.clone());
            (data.events(side, both, now), found, data.objects.unsaved(now, false), visitor)
        };
        // (The vault takes its time. The window must not wait for it.)
        if places.is_some_and(|places| objects::keep(&session.vault, &places).is_err()) {
            session.info("Couldn't save the last object locations.");
        }
        if let Some(line) = found {
            let _ = self.tools.stark.events.send(StarkEvent::Alert(line));
        }
        if !events.is_empty() {
            let (session, tools) = (session.clone(), self.tools.clone());
            self.rt.spawn(async move {
                for event in events {
                    tokio::select! {
                        biased;
                        _ = session.stop.cancelled() => break,
                        _ = happened(&session, &tools, event, visitor.as_deref().unwrap_or("")) => {}
                    }
                }
            });
        }
    }
}

/// The part of the picture a question about something held up is asked of.
fn close_up(scene: &Scene, whole: Rect) -> Rect {
    let hand = scene.look.hands.iter().filter(|hand| shown(hand, scene.look.size)).max_by(|a, b| a.size().total_cmp(&b.size()));
    let part = hand.map(about).or_else(|| scene.person().map(|p| p.rect.expand2(p.rect.size() * 0.15))).unwrap_or(whole).intersect(whole);
    if part.is_positive() { part } else { whole }
}

/// Whether the close look at his head shows a headset. Not seen counts only where his face is.
fn worn(things: &[Thing], person: &Person) -> Option<bool> {
    let best = things.iter().filter(|t| matches!(t.name, "headphones" | "earphones")).map(|t| t.score).fold(0., f32::max);
    if best >= 0.4 {
        Some(true)
    } else if best == 0. && person.face.is_some() {
        Some(false)
    } else {
        None
    }
}

/// What follows from something he saw: it is written down, and Sir's own rules and protocols are
/// carried out. Where none waits for it, he does what is plainly wanted himself: a video waits
/// for Sir while he is out, and in Away Mode Sir hears of a visitor.
async fn happened(session: &Session, tools: &ToolContext, event: Event, who: &str) {
    match event {
        Event::Leave(_) => log::note("left", ""),
        Event::Return => log::note("back", ""),
        Event::Visitor => log::note("visitor", who),
        _ => {}
    }
    let his_own = crate::kit_notes::seen(tools, event).await;
    match event {
        // (With his headset on he still hears it.)
        Event::Leave(wearing) if !his_own && wearing != Some(true) && !session.plays_on.load(Ordering::Acquire) => {
            if let Some(video) = crate::situations::walked_out().await {
                lock(&session.data).tell(&format!("Paused \u{201c}{video}\u{201d} for you."));
            }
        }
        Event::Return => {
            if crate::situations::came_back().await {
                lock(&session.data).tell("Your video plays on.");
            }
        }
        Event::Visitor if crate::away_mode::is_away() => {
            let who = if who.is_empty() { "Someone I don't know".to_string() } else { crate::kit_notes::capitalised(who) };
            crate::discord_bot::notify_owner(format!("{who} is in your room, Sir ({}).", chrono::Local::now().format("%H:%M")));
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    #[test]
    fn a_look_is_spent_on_what_moves_and_not_on_the_light() {
        let quiet: Vec<u8> = (0..32 * 18).map(|i| (i % 200) as u8).collect();
        let stirred = |before: &[u8], now: &[u8]| stirred(before, now, |_| true);
        assert!(!stirred(&quiet, &quiet));
        // A lamp far away makes all of it a little brighter; noise is a step or two.
        let brighter: Vec<u8> = quiet.iter().map(|v| v + 9).collect();
        assert!(!stirred(&quiet, &brighter));
        let noisy: Vec<u8> = quiet.iter().enumerate().map(|(i, v)| v + (i % 3) as u8).collect();
        assert!(!stirred(&quiet, &noisy));
        // Something moves in two of its squares.
        let mut moved = quiet.clone();
        (moved[40], moved[41]) = (moved[40] + 20, moved[41] + 14);
        assert!(stirred(&quiet, &moved));
        assert!(stirred(&[], &quiet));
    }

    #[test]
    fn a_hand_that_goes_up_beside_his_head_is_worth_a_glance() {
        let face = Rect::from_center_size(pos2(640., 300.), vec2(120., 160.));
        let look = Look { size: vec2(1280., 720.), people: vec![Person { rect: Rect::from_center_size(pos2(640., 460.), vec2(400., 520.)), score: 0.9, face: Some(face), eyes: None, print: Vec::new(), body: None }], ..Look::default() };
        let before = vec![90u8; 32 * 18];
        let moves = |x: usize, y: usize| {
            let mut now = before.clone();
            (now[y * 32 + x], now[y * 32 + x + 1]) = (140, 140);
            beside(&look, Some(0), &before, &now)
        };
        // Beside his head and before his chest, not his head itself nor what is far off.
        assert!(moves(10, 7) && moves(21, 8) && moves(15, 12));
        assert!(!moves(15, 7) && !moves(1, 7) && !moves(29, 15));
        assert!(!beside(&look, None, &before, &[0; 32 * 18]));
    }

    #[test]
    fn watching_stays_a_small_share_of_one_core() {
        // At rest a look of 60 ms comes every half second, beside a game once a second.
        assert_eq!(pause(60, false, false, false), 540);
        assert_eq!(pause(60, false, false, true), 1000);
        assert_eq!(pause(120, false, false, true), 1200);
        // A slow PC looks more rarely, never so rarely that he loses the thread.
        assert_eq!(pause(900, false, false, false), 2500);
        // Something is about to be told, or Sir looks at the window: more often.
        assert_eq!(pause(60, true, false, false), 120);
        assert_eq!(pause(30, false, true, false), 80);
    }

    #[test]
    fn a_headset_counts_as_off_only_where_his_face_shows_it() {
        let person = |face: bool| Person { rect: Rect::ZERO, score: 0.9, face: face.then_some(Rect::ZERO), eyes: None, print: Vec::new(), body: None };
        let thing = |name, score| Thing { name, rect: Rect::ZERO, score };
        assert_eq!(worn(&[thing("headphones", 0.62), thing("microphone", 0.5)], &person(false)), Some(true));
        assert_eq!(worn(&[thing("headphones", 0.33)], &person(true)), None);
        assert_eq!(worn(&[thing("microphone", 0.8)], &person(true)), Some(false));
        assert_eq!(worn(&[], &person(false)), None);
    }
}
