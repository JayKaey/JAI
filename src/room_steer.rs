//! The thread that follows Sir's hands. It is one of its own, so that no look at the room, at a
//! face or at the things about him makes a pointer in his hand wait. A hand that steers is read
//! in every picture; one that is lost is looked for in the same picture: where it was, about his
//! head and on both sides of it, whatever other hand is there.
use super::{
    lock,
    remote::{self, Remote},
    vision::{calm, outline, HandNets, Held, Place},
    watch::stirred,
    Look, Session,
};
use crate::tools::ToolContext;
use eframe::egui::{vec2, Pos2, Rect, Vec2};
use std::{
    sync::{atomic::Ordering, Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::runtime::Handle;

/// So often he looks whether something moves about Sir's head: a hand that goes up, perhaps. And
/// so long he looks for a hand where something moved.
const GLANCE: Duration = Duration::from_millis(200);
const AFTER: u64 = 1200;
/// While a gesture asks for his other hand, it is looked for this often.
const OTHER: u64 = 300;
/// While his hands have no say, he looks this often whether they have one again.
const ASIDE: Duration = Duration::from_millis(150);

pub(super) fn run(session: Arc<Session>, nets: Arc<Mutex<HandNets>>, tools: ToolContext, rt: Handle) {
    crate::platform::lower_thread_priority();
    let remote = Remote::new(session.clone(), tools, &rt);
    let mut fingers = Fingers { session, nets, remote, rt, known: Vec::new(), taken: None, glanced: Vec::new(), stirred: [0; 3], turn: 0, sought: 0, spoke: None, tally: Tally::default() };
    let mut quick = false;
    while !fingers.session.stop.is_cancelled() {
        let wait = fingers.look().unwrap_or_else(|e| {
            tracing::warn!("[camera] The hands could not be read: {e}");
            Duration::from_secs(1)
        });
        let follows = fingers.remote.follows();
        fingers.session.follows.store(follows, Ordering::Release);
        // (A pointer in Sir's hand waits for no compiler.)
        if follows != std::mem::replace(&mut quick, follows) {
            if quick { crate::platform::normal_thread_priority() } else { crate::platform::lower_thread_priority() }
        }
        std::thread::sleep(wait);
    }
    fingers.remote.let_go();
    remote::calibrate(false);
}

struct Fingers {
    session: Arc<Session>,
    nets: Arc<Mutex<HandNets>>,
    remote: Remote,
    rt: Handle,
    known: Vec<Held>,
    taken: Option<Instant>,
    /// The picture of the last glance in outline, and when something last moved in each of the
    /// places about his head.
    glanced: Vec<u8>,
    stirred: [u64; 3],
    /// Which of the places is searched next, and when his other hand was last looked for.
    turn: usize,
    sought: u64,
    /// When J.A.I.'s own voice last sounded.
    spoke: Option<Instant>,
    tally: Tally,
}

impl Fingers {
    /// One picture. How long until the next one is wanted.
    fn look(&mut self) -> ort::Result<Duration> {
        let session = self.session.clone();
        let desk = session.desk();
        let game = crate::vram_guard::game_now().is_some();
        // (A hand he holds up for a question means nothing else.)
        if !session.hands_steer() || session.asked.load(Ordering::Acquire) {
            self.aside();
            if game {
                remote::calibrate(false);
            }
            return Ok(ASIDE);
        }
        let Some(frame) = session.next(desk, self.taken, &self.rt) else {
            self.aside();
            return Ok(ASIDE);
        };
        let began = Instant::now();
        let after = self.taken.replace(frame.at);
        let follows = self.remote.follows();
        if follows {
            // (The next picture is made ready while this one is read.)
            session.wanted.store(true, Ordering::Release);
        }
        let at = frame.at.duration_since(session.start).as_millis() as u64;
        let (look, sir) = {
            let scene = &lock(&session.data).scenes[desk];
            (scene.look.clone(), scene.sir.filter(|i| *i < scene.look.people.len()))
        };
        let size = vec2(frame.image.width() as f32, frame.image.height() as f32);
        let around = sir.map(|i| look.people[i].around(size));
        let both = self.remote.wants_both() && at.saturating_sub(self.sought) >= OTHER;
        let places = if follows {
            self.places(size, around, both)
        } else {
            let places = self.moved(at, &outline(&frame.image), &look, sir, around, size);
            if places.is_empty() && !self.remote.pending() {
                return Ok(GLANCE.saturating_sub(began.elapsed()));
            }
            places
        };
        let steers = |hands: &[super::Hand]| self.remote.his(&look, hands, sir)[0].is_some();
        let enough = |hands: &[super::Hand]| if follows { steers(hands) && (!both || hands.len() > 1) } else { hands.len() > 1 };
        let hands = lock(&self.nets).read(&calm(&frame.image), &mut self.known, &places, enough)?;
        let seen = steers(&hands);
        if both && seen {
            self.sought = at;
        }
        if follows && (both || !seen) {
            self.turn += 1;
        }
        let speaking = self.speaking();
        self.remote.see(at, &look, &hands, sir, speaking);
        if remote::HELD.load(Ordering::Acquire) {
            let gone = after.map_or(0, |after| frame.at.duration_since(after).as_millis() as u64);
            self.tally.add(gone, began.elapsed(), frame.at.elapsed(), self.remote.place().filter(|_| seen), &look, sir, size);
        } else {
            self.tally.told();
        }
        lock(&session.data).hands[desk] = hands;
        Ok(if self.remote.follows() { Duration::ZERO } else { GLANCE.saturating_sub(began.elapsed()) / if self.remote.pending() { 4 } else { 1 } })
    }

    /// The hands have no say.
    fn aside(&mut self) {
        self.remote.let_go();
        self.tally.told();
        self.known.clear();
        self.glanced.clear();
        self.stirred = [0; 3];
    }

    /// Where a hand that is lost is looked for in this picture, two places at a time: where it
    /// was and about his head, then on both sides of it. The same for his other hand.
    fn places(&self, size: Vec2, around: Option<[Place; 3]>, both: bool) -> Vec<Place> {
        let was = self.remote.place().map(|(at, hand)| Place::upright(at, hand * 7.)).filter(|_| !both);
        let Some([head, right, left]) = around else { return was.into_iter().chain([Place::whole(size)]).collect() };
        if self.turn % 2 == 0 { was.into_iter().chain([head]).collect() } else { vec![right, left] }
    }

    /// Nothing steers: the places in which something moved a moment ago.
    fn moved(&mut self, at: u64, now: &[u8], look: &Look, sir: Option<usize>, around: Option<[Place; 3]>, size: Vec2) -> Vec<Place> {
        let before = std::mem::replace(&mut self.glanced, now.to_vec());
        let Some((person, around)) = sir.map(|i| &look.people[i]).zip(around) else {
            // (Nobody is there but perhaps a hand held into the camera.)
            if look.people.is_empty() && !look.dark && stirred(&before, now, |_| true) {
                self.stirred[0] = at;
            }
            return if look.people.is_empty() && self.stirred[0] > 0 && at.saturating_sub(self.stirred[0]) < AFTER { vec![Place::whole(size)] } else { Vec::new() };
        };
        for (i, last) in self.stirred.iter_mut().enumerate() {
            if stirred(&before, now, |square| person.beside(&around, middle(square, size)) == Some(i)) {
                *last = at;
            }
        }
        around.into_iter().zip(self.stirred).filter(|(_, last)| *last > 0 && at.saturating_sub(*last) < AFTER).map(|(place, _)| place).collect()
    }

    fn speaking(&mut self) -> bool {
        if crate::tts::output_level() > 0.003 {
            self.spoke = Some(Instant::now());
        }
        // (Between two sentences he is still speaking.)
        self.spoke.is_some_and(|at| at.elapsed() < Duration::from_millis(800))
    }
}

/// The middle of a square of a picture's outline, in the picture.
fn middle(square: usize, size: Vec2) -> Pos2 {
    (vec2((square % 32) as f32 + 0.5, (square / 32) as f32 + 0.5) / vec2(32., 18.) * size).to_pos2()
}

/// How it went while his hand steered, for the log: in numbers, for nobody looks at his pictures.
struct Tally {
    looks: u32,
    seen: u32,
    lost: u32,
    here: bool,
    /// From the first picture to the last, the longest wait between two, and how many were long.
    long: u64,
    most: u64,
    late: u32,
    /// What a look took, and how far behind the picture he was at its end (milliseconds).
    took: f32,
    behind: f32,
    /// Where the palm was, in parts of the picture, and how large it was.
    where_: Rect,
    hand: f32,
    face: Option<Rect>,
}

impl Default for Tally {
    fn default() -> Self {
        Self { looks: 0, seen: 0, lost: 0, here: false, long: 0, most: 0, late: 0, took: 0., behind: 0., where_: Rect::NOTHING, hand: 0., face: None }
    }
}

impl Tally {
    #[allow(clippy::too_many_arguments)]
    fn add(&mut self, gone: u64, took: Duration, behind: Duration, place: Option<(Pos2, f32)>, look: &Look, sir: Option<usize>, size: Vec2) {
        if self.looks > 0 {
            self.long += gone;
            self.most = self.most.max(gone);
            self.late += u32::from(gone > 80);
        }
        self.looks += 1;
        self.took += took.as_secs_f32() * 1000.;
        self.behind += behind.as_secs_f32() * 1000.;
        let was = std::mem::replace(&mut self.here, place.is_some());
        self.lost += u32::from(was && !self.here);
        if let Some((at, hand)) = place {
            self.seen += 1;
            self.hand += hand;
            self.where_.extend_with((at.to_vec2() / size).to_pos2());
        }
        self.face = sir.and_then(|i| look.people[i].face).map(|face| Rect::from_min_max((face.min.to_vec2() / size).to_pos2(), (face.max.to_vec2() / size).to_pos2())).or(self.face);
    }

    /// It is over: one line about it.
    fn told(&mut self) {
        let t = std::mem::take(self);
        if t.looks < 10 {
            return;
        }
        let (n, seen) = (t.looks as f32, t.seen.max(1) as f32);
        let face = t.face.map_or(String::from("no face"), |face| format!("face {:.2} high at {:.2}, {:.2}", face.height(), face.center().x, face.center().y));
        tracing::info!(
            "[camera] In numbers: {:.1} s, {} pictures ({:.0} a second, the longest wait {} ms, {} over 80), the hand in {:.0} of 100, lost {} times; a look {:.0} ms, {:.0} ms behind the picture; the palm at {:.2} to {:.2} across and {:.2} to {:.2} down, {:.0} points large; {face}",
            t.long as f32 / 1000., t.looks, (n - 1.) / (t.long.max(1) as f32 / 1000.), t.most, t.late, 100. * t.seen as f32 / n, t.lost, t.took / n, t.behind / n,
            t.where_.min.x, t.where_.max.x, t.where_.min.y, t.where_.max.y, t.hand / seen
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::room_camera::vision::Person;
    use eframe::egui::pos2;

    #[test]
    fn a_hand_that_goes_up_is_looked_for_where_it_moves() {
        let face = Rect::from_center_size(pos2(640., 300.), vec2(120., 160.));
        let person = Person { rect: Rect::from_center_size(pos2(640., 460.), vec2(400., 520.)), score: 0.9, face: Some(face), eyes: None, print: Vec::new(), body: None };
        let size = vec2(1280., 720.);
        let around = person.around(size);
        let before = vec![90u8; 32 * 18];
        let moves = |x: usize, y: usize| {
            let mut now = before.clone();
            (now[y * 32 + x], now[y * 32 + x + 1]) = (140, 140);
            (0..3).filter(|i| stirred(&before, &now, |square| person.beside(&around, middle(square, size)) == Some(*i))).collect::<Vec<_>>()
        };
        // Before his chest it is the first place, to the left and to the right one of the others,
        // as far as the picture goes. His head itself is none.
        assert_eq!((moves(15, 12), moves(2, 7), moves(28, 15)), (vec![0], vec![1], vec![2]));
        assert!(moves(15, 7).is_empty());
        // All of the picture belongs to one of them, but for his head.
        let head = face.expand2(face.size() * 0.3);
        assert!((0..32 * 18).map(|square| middle(square, size)).all(|at| head.contains(at) || person.beside(&around, at).is_some()));
        // Someone far off fills no picture: beyond his reach nothing counts.
        let small = Person { face: Some(Rect::from_center_size(pos2(300., 200.), vec2(30., 40.))), ..person };
        assert_eq!(small.beside(&small.around(size), pos2(900., 300.)), None);
    }
}
