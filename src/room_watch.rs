//! The thread that looks, for as long as he watches. It chooses which pictures are worth a look
//! and what to look for in them, so that watching all day costs next to nothing, and hands on
//! what it saw.
use super::{
    about,
    aim::{self, View},
    lock, log, objects, remote, shown, steer,
    tracks::{unit, Besides, Tracker, ME},
    vision::{calm, outline, squares, Engine, Found, Person, Thing, CLOSELY, HEAD, PERSON, WIDE},
    Ask, Event, Frame, Hands, Sample, Scene, Session, Want, FRONT, ROOM,
};
use crate::{stark::StarkEvent, tools::ToolContext};
use eframe::egui::{ColorImage, Pos2, Rect};
use std::{
    sync::{atomic::Ordering, Arc},
    time::{Duration, Instant},
};
use tokio::runtime::Handle;

/// With nothing moving, a look is still taken this often (milliseconds).
const ANYWAY: u64 = 5000;
/// While a hand steers, the faces are looked at this often, and everything else this often once
/// they are not where they were.
const FACES: u64 = 300;
/// While a question of J.A.I.'s waits, his face is looked at this often for a nod, so long after
/// it was asked, and not again for a while once he has answered.
const NODDING: u64 = 30;
/// A face that is out of sight for so long is still looked for alone.
const LOST: u64 = 400;
const BETWEEN: u64 = 1500;
/// And so often whether somebody has moved the camera.
const STANDS: u64 = 4000;

/// One camera, as the thread goes by it.
#[derive(Default)]
struct Eye {
    tracker: Tracker,
    found: Found,
    scene: Scene,
    /// The picture of the last look in outline, and when that was.
    outline: Vec<u8>,
    looked: u64,
    /// While a hand steers: when all was looked at last.
    all: u64,
    /// When he last looked whether the camera stands where it stood.
    stood: u64,
    /// When the next look is due, and whether it has to be at all of it.
    due: u64,
    wanted: bool,
    /// What the log was told last of who is there, and when: whether others are, and whether he knows which one is Sir.
    told: (u64, bool, bool),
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
    /// The way of his head while a question waits, and when it was looked at last.
    nods: super::nod::Nods,
    nodding: u64,
    ask: Option<Ask>,
}

/// Whether anything moved between two pictures, in those of their squares that count. (The light
/// as a whole may change.)
pub(super) fn stirred(before: &[u8], now: &[u8], counts: impl Fn(usize) -> bool) -> bool {
    if before.len() != now.len() || now.is_empty() {
        return true;
    }
    let mean = |squares: &[u8]| squares.iter().map(|v| i32::from(*v)).sum::<i32>() / squares.len() as i32;
    let drift = mean(now) - mean(before);
    before.iter().zip(now).enumerate().filter(|(i, (a, b))| (i32::from(**b) - i32::from(**a) - drift).abs() > 5 && counts(*i)).count() >= 2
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
    *lock(&session.looker) = Some(std::thread::current());
    session.info(if lock(&session.profiles).people.contains_key(ME) { "Watching" } else { "I don't know your face yet." });
    session.ready.store(true, Ordering::Release);
    let (his, nets, with, on) = (session.clone(), engine.hands.clone(), tools.clone(), rt.clone());
    if let Err(e) = std::thread::Builder::new().name("jai-fingers".into()).spawn(move || steer::run(his, nets, with, on)) {
        tracing::warn!("[camera] Sir's hands are not followed: {e}");
    }
    let rests = crate::platform::lowering_can_be_undone();
    let mut beside = false;
    let mut looker = Looker { session, engine, tools, rt, question: Default::default(), looks: (0, 0) };
    let mut eyes = [Eye::default(), Eye::default()];
    while !looker.session.stop.is_cancelled() {
        // (Beside a game he looks with what it leaves over. Else he takes his turn as any program
        // does: at the back of the queue he saw nobody, and no hand, while the PC was at work.)
        let game = super::he_plays();
        if game != beside && (game || rests) {
            beside = game;
            if game { crate::platform::lower_thread_priority() } else { crate::platform::normal_thread_priority() }
        }
        let now = looker.session.now();
        if let Some(ask) = lock(&looker.session.ask).take() {
            let eye = &mut eyes[ask.side];
            (eye.due, eye.ask) = (now, Some(ask));
        }
        let desk = &mut eyes[looker.session.desk()];
        if looker.session.soon.swap(false, Ordering::AcqRel) {
            (desk.due, desk.wanted) = (now, true);
        }
        if desk.scene.person().is_some_and(|sir| sir.face.is_some()) && looker.asks(now) {
            desk.due = desk.due.min(desk.nodding + NODDING);
        }
        let hands = eyes.iter().any(|eye| eye.ask.as_ref().is_some_and(|ask| ask.want.hands != Hands::None));
        looker.session.asked.store(hands, Ordering::Release);
        let Some(side) = [FRONT, ROOM].into_iter().filter(|side| looker.session.enabled[*side]).min_by_key(|side| (eyes[*side].ask.is_none(), eyes[*side].due)) else { break };
        let wait = eyes[side].due.saturating_sub(now);
        if wait > 0 {
            // (A question wakes him, and so does the window. Those of J.A.I.'s own he looks out for.)
            std::thread::park_timeout(Duration::from_millis(wait.min(400)));
            continue;
        }
        match looker.session.next(side, eyes[side].taken, &looker.rt) {
            Some(frame) => {
                if let Err(e) = looker.look(side, &frame, &mut eyes[side]) {
                    tracing::warn!("[camera] A picture could not be read: {e}");
                    eyes[side].due = looker.session.now() + 1000;
                }
            }
            None => {
                eyes[side].due = looker.session.now() + 300;
                if eyes[side].ask.as_ref().is_some_and(|ask| Instant::now() > ask.until) {
                    eyes[side].ask = None;
                }
            }
        }
    }
}

struct Looker {
    session: Arc<Session>,
    engine: Engine,
    tools: ToolContext,
    rt: Handle,
    /// What J.A.I. asked that waits for a yes or a no.
    question: super::nod::Question<remote::Waits>,
    /// For the log: since when and how often his head was looked at for this question.
    looks: (u64, u32),
}

impl Looker {
    /// Whether J.A.I. has just asked him something that he may answer with his head.
    fn asks(&mut self, now: u64) -> bool {
        let hears = !self.session.hands_off.load(Ordering::Acquire) && !super::game::playing();
        let open = self.question.open(hears.then(|| remote::waits_for_a_nod(&self.tools)).flatten(), now);
        if !open && self.looks.1 > 0 {
            let (since, looks) = std::mem::take(&mut self.looks);
            tracing::info!("[camera] His head was looked at for {:.1} s over a question, {:.0} times a second", (now - since) as f32 / 1000., looks as f32 * 1000. / (now - since).max(1) as f32);
        }
        open
    }

    /// A look at his face alone, for a nod or a shake of the head. Whether it was there to be seen.
    fn nods(&mut self, side: usize, frame: &Frame, eye: &mut Eye) -> ort::Result<bool> {
        let now = self.session.now();
        let image = &*calm(&frame.image);
        let Some(sir) = eye.scene.sir.and_then(|sir| Arc::make_mut(&mut eye.scene.look).people.get_mut(sir)) else { return Ok(false) };
        let Some((height, points)) = self.engine.face(image, sir)? else {
            // (At the lowest point of a deep nod, or in a blurred picture. It comes back.)
            return Ok(now.saturating_sub(eye.nodding) < LOST);
        };
        (eye.nodding, eye.due) = (now, now + NODDING);
        self.looks = (if self.looks.1 == 0 { now } else { self.looks.0 }, self.looks.1 + 1);
        let at = frame.at.duration_since(self.session.start).as_millis() as u64;
        if let Some(yes) = eye.nods.see(at, height, &points).filter(|yes| remote::nods(&self.tools, *yes)) {
            tracing::debug!("[camera] Read as a {}", if yes { "nod" } else { "shake of the head" });
            self.question.answered(now);
        }
        if now.saturating_sub(eye.looked) >= FACES {
            eye.looked = now;
            self.still(side, eye, now, image);
        }
        Ok(true)
    }

    fn look(&mut self, side: usize, frame: &Frame, eye: &mut Eye) -> ort::Result<()> {
        let session = self.session.clone();
        let image = &*frame.image;
        let now = session.now();
        eye.taken = Some(frame.at);
        let game = super::he_plays();
        // (Then a thread of their own reads his hands.)
        let desk = side == session.desk();
        let asks = desk && eye.ask.is_none() && self.asks(now);
        // (A whole look now and then all the same: somebody may have come in.)
        let whole_look = std::mem::take(&mut eye.wanted) || asks && now.saturating_sub(eye.all) >= ANYWAY;
        if asks && !whole_look && self.nods(side, frame, eye)? {
            return Ok(());
        }
        let steers = desk && session.hands_steer();
        let follows = steers && session.follows.load(Ordering::Acquire) && eye.ask.is_none();
        // (In company their arms count, and who is who: then all of it is looked at every time.)
        if follows && !whole_look && !eye.scene.look.company && now.saturating_sub(eye.looked) < BETWEEN {
            let image = &*calm(image);
            if self.engine.still_there(image, &mut Arc::make_mut(&mut eye.scene.look).people)? && now.saturating_sub(eye.all) < ANYWAY {
                eye.looked = now;
                self.still(side, eye, now, image);
            }
            eye.due = now + FACES;
            return Ok(());
        }
        let (pending, leaving, doubts, object) = {
            let data = lock(&session.data);
            (data.edges.pending(), data.edges.leaving(), data.edges.doubts_headset(), data.mode.object().is_some())
        };
        let shown_now = session.is_shown();
        let outline = outline(image);
        let stirs = stirred(&eye.outline, &outline, |_| true);
        eye.moved |= stirs;
        if eye.ask.is_none() && !whole_look && !pending && !stirs && !object && eye.scene.fresh(now) && now.saturating_sub(eye.looked) < ANYWAY {
            // Nothing moved: what the last look found is still so.
            self.still(side, eye, now, image);
            eye.due = now + pause(0, false, shown_now, game);
            return Ok(());
        }

        let want = Want {
            names: eye.ask.as_ref().is_some_and(|ask| ask.want.names) || eye.tracker.names(&lock(&session.profiles), now),
            hands: match &eye.ask {
                Some(ask) if ask.want.hands != Hands::None => ask.want.hands,
                // (Where they steer nothing too: "what's this?" is about the thing in his hand.)
                _ if desk && !game && !steers => Hands::Near,
                _ => Hands::None,
            },
        };
        let began = Instant::now();
        let image = &*calm(image);
        let mut look = self.engine.look(image, want, &mut eye.found)?;
        let cost = began.elapsed().as_millis() as u64;
        eye.outline = outline;
        (eye.looked, eye.all) = (now, now);
        if steers && want.hands == Hands::None {
            look.hands.clone_from(&lock(&session.data).hands[side]);
        } else {
            lock(&session.data).hands[side].clone_from(&look.hands);
        }

        // (Someone leaves: a second opinion, now and then, on whether he is really gone.)
        let whole = Rect::from_min_size(Pos2::ZERO, look.size);
        let since = now.saturating_sub(eye.things.0);
        let every = if object { 3 * eye.things.1 } else { (12 * eye.things.1).max(if game { 15_000 } else if shown_now { 2500 } else { 4000 }) };
        let asked = eye.ask.as_ref().is_some_and(|ask| ask.things && ask.want.hands == Hands::None && ask.samples.len() + 1 >= ask.looks);
        // (While a hand steers or a nod may come, the things about him wait.)
        let things = if !look.dark && (!follows && !asks || object) && (eye.things.0 == 0 || asked || (eye.moved || object || eye.tracker.doubting()) && since >= every || leaving && since >= 1500) {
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
            typing: !follows && crate::platform::idle_seconds().is_some_and(|idle| idle < 2),
            fixed: side != session.primary || !std::mem::take(&mut lock(&session.data).moved),
            upright: desk && session.upright.swap(false, Ordering::AcqRel),
        };
        let mut scene = eye.tracker.update(look, besides, &lock(&session.profiles), now);
        // (It is as old as it is from here on: on a slow PC the look itself takes its time.)
        if let Some(look) = Arc::get_mut(&mut scene.look) {
            look.at = session.now();
        }
        if let Some(view) = eye.tracker.view.take().filter(|_| !crate::platform::hands_off()) {
            let mut profiles = lock(&session.profiles);
            if profiles.learn_on(&view) {
                let kept = profiles.clone();
                drop(profiles);
                match kept.save(&session.vault) {
                    Ok(()) => tracing::info!("[camera] He has learnt one more side of Sir's face: {} views", kept.people[ME].len()),
                    Err(e) => tracing::debug!("[camera] {e}"),
                }
            }
        }
        let (others, knows) = (scene.look.company, scene.look.company && scene.sir.is_some());
        if (others, knows) != (eye.told.1, eye.told.2) && now.saturating_sub(eye.told.0) > 5000 {
            eye.told = (now, others, knows);
            tracing::info!("[camera] {}", match (others, knows) {
                (false, _) => "Nobody but Sir is there any more",
                (_, true) => "Others are there, and he knows which one is Sir",
                _ => "Others are there, and he can't tell which one is Sir",
            });
        }
        if let Some(person) = scene.person() {
            // (He puts it on or takes it off with his hands: right after they were at his head it
            // is looked at more often.)
            let near = person.hand_at_head();
            if near != eye.near.0 {
                eye.near = (near, now);
            }
            if desk {
                let mut data = lock(&session.data);
                data.fine = self.engine.fine;
                if near {
                    data.at_head = now.max(1);
                }
            }
            let hands = eye.near.1 > 0 && now.saturating_sub(eye.near.1) < 5000;
            let every = (12 * eye.head.1).max(if game { 15_000 } else { 5000 });
            let since = now.saturating_sub(eye.head.0);
            if !follows && (eye.head.0 == 0 || doubts || since >= every && stirs || hands && since >= if game { 2500 } else { 700 }) {
                let began = Instant::now();
                // (A hand there may hide it.)
                eye.wearing = worn(&self.engine.things(image, person.head(), HEAD)?, person).filter(|on| *on || !near);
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

        eye.scene = scene.clone();
        self.tell(side, scene, &frame.image);
        if steers && (now.saturating_sub(eye.stood) >= STANDS || eye.stood == 0) {
            eye.stood = now.max(1);
            let look = &eye.scene.look;
            let people: Vec<Rect> = look.people.iter().map(|person| unit(person.rect, look.size)).collect();
            if let Some(view) = View::of(&squares(image, aim::WIDE, aim::HIGH), &people) {
                remote::stands(view, look.size);
            }
        }
        let pending = lock(&session.data).edges.pending();
        eye.due = now
            + match () {
                _ if eye.ask.is_some() => 0,
                _ if follows => cost + FACES,
                // (While his hand steers, the other camera waits for its turn.)
                _ => (cost + pause(cost, pending, shown_now, game)).max(if session.follows.load(Ordering::Acquire) { BETWEEN } else { 0 }),
            };
        Ok(())
    }

    /// What the last look found is still so. (One that missed his headset is no second one that did.)
    fn still(&self, side: usize, eye: &mut Eye, now: u64, image: &ColorImage) {
        eye.scene.at = Some(now);
        eye.scene.fresh_things = false;
        let doubts = lock(&self.session.data).edges.doubts_headset();
        eye.scene.reading.wearing = eye.wearing.filter(|on| eye.scene.sir.is_some() && (*on || !doubts));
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
    let hand = scene.look.hands.iter().filter(|hand| shown(hand, scene.look.size)).max_by(|a, b| a.long().total_cmp(&b.long()));
    let part = hand.map(about).or_else(|| scene.person().map(|p| p.rect.expand2(p.rect.size() * 0.15))).unwrap_or(whole).intersect(whole);
    if part.is_positive() { part } else { whole }
}

/// Whether the close look at his head shows a headset. Not seen counts only where his face is, and round his neck it is off.
fn worn(things: &[Thing], person: &Person) -> Option<bool> {
    let on_it = |t: &&Thing| matches!(t.name, "headphones" | "earphones") && person.face.is_none_or(|face| t.rect.center().y <= face.bottom());
    let best = things.iter().filter(on_it).map(|t| t.score).fold(0., f32::max);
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
    use eframe::egui::{pos2, vec2};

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
        // Round his neck, as in a public picture: its middle a third of a face below his chin.
        let he = Person { face: Some(Rect::from_min_size(pos2(100., 50.), vec2(40., 60.))), ..person(true) };
        let at = |y: f32| [Thing { rect: Rect::from_center_size(pos2(120., y), vec2(50., 30.)), ..thing("headphones", 0.6) }];
        assert_eq!((worn(&at(45.), &he), worn(&at(88.), &he), worn(&at(130.), &he)), (Some(true), Some(true), Some(false)));
    }
}
