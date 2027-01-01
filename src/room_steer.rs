//! The thread that follows Sir's hands. It is one of its own, so that no look at the room, at a
//! face or at the things about him makes a pointer in his hand wait. A hand that steers is read
//! in every picture and moves what it holds at once. His other one, or one that is lost, is
//! looked for by a helper on a thread beside it: where it was, about his head and on both sides
//! of it. (With no hand in the picture he looks along with the helper.) Once found, it is read in
//! every picture as well.
use super::{
    gestures::Deed,
    hands::{surest, Sign},
    lock,
    remote::{self, Remote},
    vision::{calm, outline, By, HandNets, Held, Person, Place},
    watch::stirred,
    Frame, Hand, Look, Session,
};
use crate::tools::ToolContext;
use eframe::egui::{vec2, Pos2, Rect, Vec2};
use std::{
    sync::{atomic::Ordering, mpsc, Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::runtime::Handle;

/// So often he looks whether something moves about Sir's head: a hand that goes up, perhaps. And
/// so long he looks for a hand where something moved.
const GLANCE: Duration = Duration::from_millis(200);
const AFTER: u64 = 1200;
/// While there is a gesture for both, his other hand is looked for this often: in every third
/// picture, and in every one while the first hand does its part.
const OTHER: u64 = 90;
/// For so long a webcam that sends no picture leaves the PC in Sir's hand.
const STOPS: Duration = Duration::from_millis(2500);
/// While his hands have no say, he looks this often whether they have one again.
const ASIDE: Duration = Duration::from_millis(150);
/// The webcam stays quick for so long after a hand: one that is told something else every few
/// seconds flickers.
const STAYS: Duration = Duration::from_secs(60);

pub(super) fn run(session: Arc<Session>, nets: Arc<HandNets>, tools: ToolContext, rt: Handle) {
    let remote = Remote::new(session.clone(), tools, &rt);
    let ((ask, asked), (tell, found), helps) = (mpsc::channel(), mpsc::channel(), nets.clone());
    if let Err(e) = std::thread::Builder::new().name("jai-seeker".into()).spawn(move || seek(&helps, &asked, &tell)) {
        tracing::warn!("[camera] A hand that is lost is not looked for: {e}");
    }
    // (A picture that is read late is a pointer that jerks: beside a program on every core a look
    // took four times as long. The helper keeps to its turn.)
    crate::platform::raise_thread_priority(false);
    let mut fingers = Fingers { session, nets, remote, rt, known: Vec::new(), taken: None, glanced: Vec::new(), stirred: [0; 3], ask, found, seeking: false, turns: [0; 3], sought: 0, spoke: None, tally: Tally::default() };
    let (mut steered, mut held): (Option<Instant>, bool) = (None, false);
    while !fingers.session.stop.is_cancelled() {
        let wait = fingers.look().unwrap_or_else(|e| {
            tracing::warn!("[camera] The hands could not be read: {e}");
            Duration::from_secs(1)
        });
        let follows = fingers.remote.follows();
        // (Only a change: "activate game mode" may have taken the PC out of his hand meanwhile.)
        if follows != std::mem::replace(&mut held, follows) {
            fingers.session.follows.store(follows, Ordering::Release);
        }
        // (A pointer in Sir's hand waits for no webcam by lamplight.)
        steered = if follows { Some(Instant::now()) } else { steered };
        crate::camera_feed::QUICK.store(steered.is_some_and(|at| at.elapsed() < STAYS), Ordering::Release);
        std::thread::sleep(wait);
    }
    fingers.remote.let_go();
    crate::camera_feed::QUICK.store(false, Ordering::Release);
    remote::calibrate(false);
}

/// A search for a hand that is not followed: in which picture, whom and what he knows in it
/// already, in which places, and how (`searched`).
struct Search {
    frame: Frame,
    people: Vec<Person>,
    known: Vec<Held>,
    hands: Vec<Hand>,
    places: Vec<Place>,
    closely: Option<usize>,
}

/// The helper. It tells of the first new hand each search finds, or that there is none.
fn seek(nets: &HandNets, asked: &mpsc::Receiver<Search>, tell: &mpsc::Sender<Option<Held>>) {
    while let Ok(Search { frame, people, mut known, mut hands, places, closely }) = asked.recv() {
        let (had, by) = (hands.len(), closely.map_or(By::Palm, |turn| By::Whole(&people, turn)));
        if let Err(e) = nets.find(&calm(&frame.image), &mut known, &mut hands, &places, by, |hands| hands.len() > had) {
            tracing::warn!("[camera] No hand could be looked for: {e}");
        }
        if tell.send(known.get(had).copied().filter(|_| hands.len() > had)).is_err() {
            break;
        }
    }
}

struct Fingers {
    session: Arc<Session>,
    nets: Arc<HandNets>,
    remote: Remote,
    rt: Handle,
    known: Vec<Held>,
    taken: Option<Instant>,
    /// The picture of the last glance in outline, and when something last moved in each of the
    /// places about his head.
    glanced: Vec<u8>,
    stirred: [u64; 3],
    /// The helper, and whether it is at work. How often in a row it looked for a lost hand, and
    /// for his other one, and when that was; and how often he looked himself.
    ask: mpsc::Sender<Search>,
    found: mpsc::Receiver<Option<Held>>,
    seeking: bool,
    turns: [usize; 3],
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
        let game = super::he_plays();
        // (A hand he holds up for a question means nothing else.)
        if !session.hands_steer() || session.asked.load(Ordering::Acquire) {
            self.aside();
            if game {
                remote::calibrate(false);
            }
            return Ok(ASIDE);
        }
        let Some(frame) = session.next(desk, self.taken, &self.rt) else {
            // (A webcam that stops for a moment, on a PC with its hands full, is a hand out of sight.)
            if !self.remote.follows() || self.taken.is_none_or(|at| at.elapsed() > STOPS) {
                self.aside();
            }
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
        let mut places = Vec::new();
        if !follows {
            places = self.moved(at, &outline(&frame.image), &look, sir, around, size);
            if places.is_empty() && !self.remote.pending() {
                return Ok(GLANCE.saturating_sub(began.elapsed()));
            }
        }
        if let Ok(found) = self.found.try_recv() {
            self.seeking = false;
            found.into_iter().for_each(|hand| hand.join(&mut self.known));
        }
        let image = calm(&frame.image);
        let speaking = self.speaking();
        let mut hands = self.nets.known(&image, &mut self.known)?;
        // The helper looks for the hand that is lost, or for his other one.
        let helps = |own: &mut Self, hands: &[Hand], other: bool, alone: bool| {
            let turn = &mut own.turns[usize::from(other)];
            let (places, closely) = searched(if alone { *turn * 2 + 1 } else { *turn }, size, around, own.remote.place().filter(|_| !other));
            *turn += 1;
            own.seeking = own.ask.send(Search { frame: frame.clone(), people: look.people.clone(), known: own.known.clone(), hands: hands.to_vec(), places, closely }).is_ok();
        };
        if !follows {
            // (Nothing waits for him: he looks himself.)
            self.nets.find(&image, &mut self.known, &mut hands, &places, By::Palm, |hands| hands.len() > 1)?;
        }
        // (Nor does anything while no hand is in the picture: he looks by the palm, and the helper
        // by all of the hand.)
        let alone = follows && hands.is_empty();
        if alone {
            if !self.seeking {
                helps(self, &hands, false, true);
            }
            let (places, _) = searched(self.turns[2] * 2, size, around, self.remote.place());
            self.turns[2] += 1;
            let remote = &self.remote;
            self.nets.find(&image, &mut self.known, &mut hands, &places, By::Palm, |hands| remote.his(at, &look, hands, sir)[0].is_some())?;
        }
        // (In company an arm has to lead to it. His may have come up since the last look.)
        if look.company && !self.remote.held() && at.saturating_sub(look.at) > 250 && hands.iter().any(remote::raised) {
            session.soon.store(true, Ordering::Release);
            if let Some(looker) = lock(&session.looker).as_ref() {
                looker.unpark();
            }
        }
        let steers = self.remote.his(at, &look, &hands, sir)[0];
        let seen = steers.is_some();
        self.remote.see(at, &look, &hands, sir, speaking);
        self.remote.doubts(at, &look, &hands, sir);
        let behind = frame.at.elapsed();
        let both = seen && hands.len() < 2 && self.remote.wants_both() && at.saturating_sub(self.sought) >= if self.remote.waits_for_both() { 0 } else { OTHER };
        if follows && !alone && !self.seeking && (!seen || both) {
            if both {
                self.sought = at;
            }
            helps(self, &hands, both, false);
        }
        for (turn, found) in self.turns.iter_mut().zip([seen, hands.len() > 1, seen]) {
            if found {
                *turn = 0;
            }
        }
        if remote::HELD.load(Ordering::Acquire) {
            let gone = after.map_or(0, |after| frame.at.duration_since(after).as_millis() as u64);
            self.tally.others += u32::from(!seen && !hands.is_empty());
            self.tally.add(gone, began.elapsed(), behind, steers, &look, sir, size);
            self.tally.does(self.remote.does());
            self.remote.struck.drain(..).for_each(|deed| self.tally.strikes(deed));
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

    /// Nothing steers: the places in which something moved a moment ago.
    fn moved(&mut self, at: u64, now: &[u8], look: &Look, sir: Option<usize>, around: Option<[Place; 3]>, size: Vec2) -> Vec<Place> {
        let before = std::mem::replace(&mut self.glanced, now.to_vec());
        let Some((person, around)) = sir.map(|i| &look.people[i]).zip(around) else {
            // (Nobody is there but perhaps a hand held into the camera.)
            if look.people.is_empty() && !look.dark && stirred(&before, now, |_| true) {
                self.stirred[0] = at;
            }
            return if look.people.is_empty() && self.stirred[0] > 0 && at.saturating_sub(self.stirred[0]) < AFTER { vec![Place::whole(size), Place::wide(size)] } else { Vec::new() };
        };
        for (i, last) in self.stirred.iter_mut().enumerate() {
            if stirred(&before, now, |square| person.beside(&around, middle(square, size)) == Some(i)) {
                *last = at;
            }
        }
        let places = around.into_iter().zip(self.stirred).filter(|(_, last)| *last > 0 && at.saturating_sub(*last) < AFTER).map(|(place, _)| place);
        let mut places = apart(places);
        if !places.is_empty() {
            places.push(Place::wide(size));
        }
        places
    }

    fn speaking(&mut self) -> bool {
        if crate::tts::output_level() > 0.003 {
            self.spoke = Some(Instant::now());
        }
        // (Between two sentences he is still speaking.)
        self.spoke.is_some_and(|at| at.elapsed() < Duration::from_millis(800))
    }
}

/// Where a hand that is lost is looked for in this `turn`, and how: by its palm where it `was`
/// and about his head, by all of it where it was, by its palm on both sides of him, by all of it
/// about his head. His other hand was nowhere: that is looked for about his head and on both
/// sides. By its palm it is looked for right before the camera as well. (By all of it is the
/// number of that search, `By::Whole`; by its palm is None.)
fn searched(turn: usize, size: Vec2, around: Option<[Place; 3]>, was: Option<(Pos2, f32)>) -> (Vec<Place>, Option<usize>) {
    let was = was.map(|(at, hand)| Place::upright(at, hand * 7.));
    let closely = Some(turn / 2);
    let Some([head, right, left]) = around else {
        let all = Place::whole(size);
        return if turn % 2 == 0 { (apart(was.into_iter().chain([all, Place::wide(size)])), None) } else { (vec![was.unwrap_or(all)], closely) };
    };
    match turn % 4 {
        0 => (apart(was.into_iter().chain([head, Place::wide(size)])), None),
        1 => (vec![was.unwrap_or(head)], closely),
        2 => (apart([right, left, Place::wide(size)]), None),
        _ => (vec![if was.is_some() { head } else if turn % 8 < 4 { right } else { left }], closely),
    }
}

/// These places, without those that show much the same as one before them (before a large face
/// both sides of him are the whole picture).
fn apart(places: impl IntoIterator<Item = Place>) -> Vec<Place> {
    places.into_iter().fold(Vec::new(), |mut some, place| {
        if !some.iter().any(|one: &Place| one.like(&place)) {
            some.push(place);
        }
        some
    })
}

/// The middle of a square of a picture's outline, in the picture.
fn middle(square: usize, size: Vec2) -> Pos2 {
    (vec2((square % 32) as f32 + 0.5, (square / 32) as f32 + 0.5) / vec2(32., 18.) * size).to_pos2()
}

/// How it went when a hand last steered, for Sir's own question ("do you see my hand?"): when that
/// was over, in how many of a hundred pictures he had it, and how many of them came a second.
pub(super) static LATELY: Mutex<Option<(Instant, f32, f32, f32)>> = Mutex::new(None);

/// How it went while his hand steered, for the log: in numbers, for nobody looks at his pictures.
struct Tally {
    looks: u32,
    seen: u32,
    /// How many pictures there were when the hand was last in one.
    until: u32,
    /// Hands, but none that steers.
    others: u32,
    /// Each time it was lost: in which look, where (in parts of the picture), how far it had gone
    /// in the look before (in lengths of the hand), and for how many looks (0: it did not return).
    lost: Vec<(u32, Pos2, f32, u32)>,
    here: bool,
    /// From the first picture to the last, the longest wait between two, and how many were long.
    long: u64,
    most: u64,
    late: u32,
    /// What a look took, and how far behind the picture he was at its end (milliseconds).
    took: f32,
    behind: f32,
    /// Where the palm was, in parts of the picture, and how large the hand was, look by look.
    where_: Rect,
    sizes: Vec<f32>,
    /// How far the palm went from one look to the next, in lengths of the hand, and from where.
    ways: Vec<f32>,
    palm: Option<Pos2>,
    /// Where it was before it last went farther than all of its length at once, and in which look
    /// that was. How often it was back there right after: what was read was no hand.
    leapt: Option<(Pos2, u32)>,
    back: u32,
    /// How often he read which sign. The last: none.
    signs: [u32; Sign::ALL.len() + 1],
    face: Option<Rect>,
    /// What the PC did along with his hands: how often, and in how many pictures. And which of
    /// that it does now.
    did: Vec<(String, u32, u32)>,
    does: Option<usize>,
}

impl Default for Tally {
    fn default() -> Self {
        Self {
            looks: 0, seen: 0, until: 0, others: 0, lost: Vec::new(), here: false, long: 0, most: 0, late: 0, took: 0., behind: 0., where_: Rect::NOTHING,
            sizes: Vec::new(), ways: Vec::new(), palm: None, leapt: None, back: 0, signs: Default::default(), face: None, did: Vec::new(), does: None,
        }
    }
}

/// The value so far up in `v` (0 to 1), once it is sorted.
fn at_share(v: &mut [f32], share: f32) -> f32 {
    v.sort_unstable_by(f32::total_cmp);
    v.get((v.len() as f32 * share) as usize).copied().unwrap_or(0.)
}

impl Tally {
    #[allow(clippy::too_many_arguments)]
    fn add(&mut self, gone: u64, took: Duration, behind: Duration, hand: Option<&Hand>, look: &Look, sir: Option<usize>, size: Vec2) {
        if self.looks > 0 {
            self.long += gone;
            self.most = self.most.max(gone);
            self.late += u32::from(gone > 80);
        }
        self.looks += 1;
        self.took += took.as_secs_f32() * 1000.;
        self.behind += behind.as_secs_f32() * 1000.;
        let was = std::mem::replace(&mut self.here, hand.is_some());
        if was && !self.here {
            let at = self.palm.unwrap_or_default();
            self.lost.push((self.looks, (at.to_vec2() / size).to_pos2(), self.ways.last().copied().unwrap_or(0.), 0));
        } else if !was && self.here {
            if let Some((look, .., looks)) = self.lost.last_mut() {
                *looks = self.looks - *look;
            }
        }
        let before = std::mem::replace(&mut self.palm, hand.map(Hand::palm));
        if let Some(hand) = hand {
            self.seen += 1;
            self.until = self.looks;
            let was = self.sizes.last().copied().unwrap_or(0.);
            self.sizes.push(hand.long());
            if let Some(before) = before {
                let way = hand.palm().distance(before) / hand.long();
                self.ways.push(way);
                if way > 1. {
                    let back = self.leapt.take().is_some_and(|(from, look)| self.looks - look <= 3 && hand.palm().distance(from) < hand.long());
                    self.back += u32::from(back);
                    self.leapt = (!back).then_some((before, self.looks));
                    let (from, to, size, sure, sign) = (before, hand.palm(), hand.long(), hand.sure, surest(&hand.says));
                    tracing::debug!("[camera] The hand leaps {way:.1} of its length in {gone} ms, look {}: {from:.0?} to {to:.0?}, {was:.0} to {size:.0} large, {sign:?}, sure {sure:.2}, back {back}", self.looks);
                }
            }
            self.signs[surest(&hand.says).map_or(Sign::ALL.len(), |sign| sign as usize)] += 1;
            self.where_.extend_with((hand.palm().to_vec2() / size).to_pos2());
        }
        self.face = sir.and_then(|i| look.people[i].face).map(|face| Rect::from_min_max((face.min.to_vec2() / size).to_pos2(), (face.max.to_vec2() / size).to_pos2())).or(self.face);
    }

    fn does(&mut self, does: Option<(&Deed, bool)>) {
        let name = does.filter(|(deed, _)| **deed != Deed::Pointer).map(|(deed, both)| format!("{}{}", deed.name(), if both { " by both hands" } else { "" }));
        let now = name.map(|name| self.line(name));
        if let Some(i) = now {
            (self.did[i].1, self.did[i].2) = (self.did[i].1 + u32::from(self.does != now), self.did[i].2 + 1);
        }
        self.does = now;
    }

    /// A click or a swipe: it is done at once.
    fn strikes(&mut self, deed: &str) {
        let i = self.line(deed.into());
        self.did[i].1 += 1;
    }

    fn line(&mut self, name: String) -> usize {
        self.did.iter().position(|(before, ..)| *before == name).unwrap_or_else(|| {
            self.did.push((name, 0, 0));
            self.did.len() - 1
        })
    }

    /// It is over: one line about it.
    fn told(&mut self) {
        let mut t = std::mem::take(self);
        if t.looks < 10 {
            return;
        }
        // (The wait after the hand was taken down is no picture it was missed in.)
        let share = 100. * t.seen as f32 / t.until.max(1) as f32;
        let (n, seen) = (t.looks as f32, t.seen.max(1) as f32);
        let rate = (n - 1.) / (t.long.max(1) as f32 / 1000.);
        *lock(&LATELY) = Some((Instant::now(), share, rate, t.took / n));
        let face = t.face.map_or(String::from("no face"), |face| format!("face {:.2} high at {:.2}, {:.2}", face.height(), face.center().x, face.center().y));
        let (sizes, ways) = ([0.05, 0.5, 0.95].map(|share| at_share(&mut t.sizes, share)), [0.25, 0.5, 0.9].map(|share| at_share(&mut t.ways, share)));
        let mut signs: Vec<(u32, String)> = t.signs.iter().enumerate().map(|(i, n)| (*n, Sign::ALL.get(i).map_or("none".into(), |sign| format!("{sign:?}")))).collect();
        signs.sort_by_key(|(n, _)| std::cmp::Reverse(*n));
        let signs: Vec<String> = signs.iter().take(5).filter(|(n, _)| *n > 0).map(|(n, sign)| format!("{sign} {:.0}", 100. * *n as f32 / seen)).collect();
        let lasted = |looks: u32| if looks > 0 { format!(", {:.1} s", looks as f32 / rate) } else { String::new() };
        let did: String = t.did.iter().map(|(deed, times, looks)| format!("; {deed} {times} times{}", lasted(*looks))).collect();
        let gaps: Vec<String> = t.lost.iter().filter(|(.., looks)| *looks > 0).take(6).map(|(_, at, way, looks)| format!("{looks} looks at {:.2} {:.2} after a way of {way:.1}", at.x, at.y)).collect();
        let gaps = if gaps.is_empty() { gaps.concat() } else { format!(" ({})", gaps.join(", ")) };
        let ahead = super::foresees().map_or(String::new(), |(looks, off)| format!("; foreseen {off:.2?} cm off after {looks} looks (he, he at first, nothing foreseen)"));
        tracing::info!(
            "[camera] In numbers: {:.1} s, {} pictures ({:.0} a second, the longest wait {} ms, {} over 80), the hand in {:.0} of 100 (in {:.0} others alone), lost {} times{gaps}; a look {:.0} ms, {:.0} ms behind the picture; the palm at {:.2} to {:.2} across and {:.2} to {:.2} down, {:.0} to {:.0} points large, mostly {:.0}; it goes {:.3}, {:.3} and {:.2} of its length a picture (in 25, 50 and 90 of 100), {} times more than all of it, {} times back again; signs of 100: {}; {face}",
            t.long as f32 / 1000., t.looks, rate, t.most, t.late, share, 100. * t.others as f32 / n, t.lost.len(), t.took / n, t.behind / n,
            t.where_.min.x, t.where_.max.x, t.where_.min.y, t.where_.max.y, sizes[0], sizes[2], sizes[1], ways[0], ways[1], ways[2], t.ways.iter().filter(|way| **way > 1.).count(), t.back, signs.join(", ") + &did + &ahead
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
        // (Right before the camera it fills the picture: it is looked for as from farther off,
        // and in no place twice.)
        for (around, was) in [(None, None), (None, Some((pos2(600., 600.), 300.))), (Some(around), None), (Some(around), Some((pos2(600., 600.), 300.)))] {
            let (places, closely) = searched(0, size, around, was);
            assert!(closely.is_none() && places.iter().any(|place| place.like(&Place::wide(size))));
            assert!((1..places.len()).all(|i| !places[..i].iter().any(|before| before.like(&places[i]))));
        }
        // Someone far off fills no picture: beyond his reach nothing counts.
        let small = Person { face: Some(Rect::from_center_size(pos2(300., 200.), vec2(30., 40.))), ..person };
        assert_eq!(small.beside(&small.around(size), pos2(900., 300.)), None);
    }
}
