//! Carries out what Sir's hand says (`gestures`): the pointer at once, the players, the volume
//! and an answer to a question of his one after the other behind it.
#[cfg(not(windows))]
use crate::plasma as desk;
#[cfg(windows)]
use crate::win32 as desk;

use super::{
    gestures::{Act, Control, Mode, Seen},
    hands::{Hand, Sign},
    lock, Event, Look, Session,
};
use crate::{
    audio_mixer,
    media::{self, MediaAction},
    stark::StarkEvent,
    tools::ToolContext,
};
use eframe::egui::Pos2;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
use tokio::{runtime::Handle, sync::mpsc};

/// A hand holds the PC right now.
pub(super) static HELD: AtomicBool = AtomicBool::new(false);
/// How long a thumb stays up or down before it answers a question of his.
const MEANT: Duration = Duration::from_millis(700);

/// What the hand is doing, as the window and the card at the edge of the screen show it.
#[derive(Clone)]
pub struct Doing {
    pub mode: Mode,
    pub hand: Hand,
    /// What it did last, and when.
    pub last: Option<(String, Instant)>,
}

pub(super) struct Remote {
    session: Arc<Session>,
    control: Control,
    /// Where the hand that steers was last.
    place: Option<Pos2>,
    slow: mpsc::UnboundedSender<Act>,
}

/// Sir's hand among those he sees: the one that steers already, near where it was `before`, else
/// one that says something rather than one that rests at his chin, the larger first. One nearer
/// to someone else is theirs, and one as low as `floor` is at work on the desk.
fn his<'a>(look: &Look, hands: &'a [Hand], sir: Option<usize>, before: Option<Pos2>, floor: f32) -> Option<&'a Hand> {
    let whose = |hand: &Hand| {
        let far = |i: &usize| {
            let person = &look.people[*i];
            let (centre, size) = person.face.map_or((person.rect.center_top(), person.rect.width() * 0.5), |face| (face.center(), face.height()));
            centre.distance(hand.palm()) / size.max(1.)
        };
        (0..look.people.len()).min_by(|a, b| far(a).total_cmp(&far(b)))
    };
    let mine = hands.iter().filter(|hand| hand.palm().y < floor && (look.people.is_empty() || sir.is_some() && whose(hand) == sir));
    let says = |hand: &Hand| !matches!(hand.sign(), None | Some(Sign::Fist | Sign::Point));
    match before {
        Some(before) => {
            let far = |hand: &Hand| hand.palm().distance(before);
            mine.filter(|hand| far(hand) < 3. * hand.size()).min_by(|a, b| far(a).total_cmp(&far(b)))
        }
        None => mine.max_by(|a, b| says(a).cmp(&says(b)).then(a.size().total_cmp(&b.size()))),
    }
}

impl Remote {
    pub fn new(session: Arc<Session>, tools: ToolContext, rt: &Handle) -> Self {
        let (slow, acts) = mpsc::unbounded_channel();
        rt.spawn(carry_out(session.clone(), tools, acts));
        Self { session, control: Control::default(), place: None, slow }
    }

    pub fn held(&self) -> bool {
        self.control.held()
    }

    pub fn pending(&self) -> bool {
        self.control.pending()
    }

    /// The hands of one picture, taken at `at`.
    pub fn see(&mut self, at: u64, look: &Look, hands: &[Hand], sir: Option<usize>, speaking: bool) {
        // (As low as his chest.)
        let floor = sir.and_then(|i| look.people[i].face).map_or(look.size.y * 0.8, |face| face.bottom() + face.height() * 2.2);
        let hand = his(look, hands, sir, self.place.filter(|_| self.control.pending()), floor);
        self.place = hand.map(Hand::palm).or(self.place);
        let acts = self.control.update(at, hand.map(Seen::of), speaking);
        self.carry(acts);
        if let Some(hand) = hand.filter(|_| self.control.held()) {
            let mut data = lock(&self.session.data);
            let doing = data.doing.get_or_insert_with(|| Doing { mode: Mode::Open, hand: hand.clone(), last: None });
            (doing.mode, doing.hand) = (self.control.mode(), hand.clone());
            drop(data);
            if !HELD.swap(true, Ordering::AcqRel) {
                crate::gui::refresh();
            }
        }
    }

    /// The hand has no say: a game runs, Sir switched it off, or it is looked at for a question.
    pub fn let_go(&mut self) {
        let acts = self.control.let_go(self.session.now());
        self.carry(acts);
        self.place = None;
    }

    fn carry(&mut self, acts: Vec<Act>) {
        for act in acts {
            let done = match act {
                Act::Hold(true) => {
                    tracing::info!("[camera] Sir's hand steers the PC");
                    Ok(())
                }
                Act::Hold(false) => {
                    tracing::info!("[camera] Sir's hand let go of the PC");
                    HELD.store(false, Ordering::Release);
                    lock(&self.session.data).doing = None;
                    crate::gui::refresh();
                    Ok(())
                }
                _ if crate::platform::hands_off() => Ok(()),
                Act::Move(by) => desk::pointer(by.x.into(), by.y.into()),
                Act::Press(down) => desk::button(down),
                Act::Scroll(notches) => desk::wheel(notches.into()),
                act => self.slow.send(act).map_err(|e| e.to_string()),
            };
            if let Err(e) = done {
                tracing::debug!("[camera] {act:?}: {e}");
            }
        }
    }
}

/// The acts that take a moment. The volume follows a quick hand in one step, not in ten.
async fn carry_out(session: Arc<Session>, tools: ToolContext, mut acts: mpsc::UnboundedReceiver<Act>) {
    let mut level: Option<(f32, Instant)> = None;
    let mut next = None;
    loop {
        let act = match next.take() {
            Some(act) => act,
            None => match acts.recv().await {
                Some(act) => act,
                None => return,
            },
        };
        let done = match act {
            Act::Volume(mut by) => {
                while let Ok(more) = acts.try_recv() {
                    match more {
                        Act::Volume(more) => by += more,
                        other => {
                            next = Some(other);
                            break;
                        }
                    }
                }
                let now = match level.filter(|(_, at)| at.elapsed() < Duration::from_secs(2)) {
                    Some((level, _)) => level,
                    None => audio_mixer::master_state().await.map_or(0.5, |(level, _)| level),
                };
                let to = (now + by as f32 / 100.).clamp(0., 1.);
                level = Some((to, Instant::now()));
                audio_mixer::set_master_volume(to).await.map(|_| format!("Volume {:.0} %", to * 100.))
            }
            Act::Toggle => media::execute(MediaAction::PlayPause).await.map(|_| "Pause / play".into()),
            Act::Next => media::execute(MediaAction::Next).await.map(|_| "Next".into()),
            Act::Previous => media::execute(MediaAction::Previous).await.map(|_| "Back".into()),
            Act::Hush => tools.stark.events.send(StarkEvent::Hush).map(|_| "Quiet".into()).map_err(|e| e.to_string()),
            Act::Sign(sign) => {
                signed(&session, &tools, sign).await;
                continue;
            }
            Act::Hold(_) | Act::Move(_) | Act::Press(_) | Act::Scroll(_) => continue,
        };
        match done {
            Ok(done) => {
                if let Some(doing) = &mut lock(&session.data).doing {
                    doing.last = Some((done, Instant::now()));
                }
            }
            Err(e) => tracing::info!("[camera] Sir's hand asked for {act:?}: {e}"),
        }
    }
}

/// A sign held up: Sir's own rules and protocols for it first. With none, a thumb answers the
/// question that waits for a yes or a no, once it has been up long enough to be meant.
async fn signed(session: &Session, tools: &ToolContext, sign: Sign) {
    if crate::kit_notes::seen(tools, Event::Sign(sign)).await {
        return;
    }
    let answer = match sign {
        Sign::ThumbUp => "yes",
        Sign::ThumbDown => "no",
        _ => return,
    };
    let asked = || crate::ask_first::would_answer(answer) || crate::workshop::would_answer(answer);
    if !asked() {
        return;
    }
    tokio::time::sleep(MEANT).await;
    let still = lock(&session.data).hands.iter().flatten().any(|hand| hand.sign() == Some(sign));
    if still && asked() {
        tracing::info!("[camera] Sir's thumb answers: {answer}");
        let _ = tools.stark.events.send(StarkEvent::RunMacro { name: "thumb".into(), steps: vec![answer.into()], quiet: false });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::room_camera::vision::Person;
    use eframe::egui::{pos2, vec2, Rect};

    fn person(x: f32) -> Person {
        Person { rect: Rect::from_center_size(pos2(x, 400.), vec2(200., 500.)), score: 0.9, face: Some(Rect::from_center_size(pos2(x, 200.), vec2(80., 100.))), print: Vec::new(), body: None }
    }

    fn hand(at: Pos2, size: f32) -> Hand {
        let mut points = [at; 21];
        points[9] = at - vec2(0., size);
        Hand { points, up: [true; 5], gap: 1., facing: true }
    }

    #[test]
    fn only_sirs_own_hand_steers() {
        let look = Look { size: vec2(1280., 720.), people: vec![person(300.), person(900.)], ..Look::default() };
        let mut hands = [hand(pos2(1000., 300.), 80.), hand(pos2(420., 300.), 60.), hand(pos2(200., 320.), 50.)];
        let x = |found: Option<&Hand>| found.map(|h| h.points[0].x);
        // The visitor's hand is larger, and stays the visitor's.
        assert_eq!(x(his(&look, &hands, Some(0), None, 600.)), Some(420.));
        assert_eq!(x(his(&look, &hands, Some(1), None, 600.)), Some(1000.));
        // The hand that steers keeps steering though his other one shows more clearly. Out of
        // view for a moment, it does not hand over to the other one far from it.
        assert_eq!(x(his(&look, &hands, Some(0), Some(pos2(210., 300.)), 600.)), Some(200.));
        assert!(his(&look, &hands[..2], Some(0), Some(pos2(210., 300.)), 600.).is_none());
        // Nobody known as Sir: nobody steers. Nobody in view but a hand before the lens: his.
        assert!(his(&look, &hands, None, None, 600.).is_none());
        let alone = Look { size: look.size, ..Look::default() };
        assert_eq!(x(his(&alone, &hands, None, None, 600.)), Some(1000.));
        // His larger hand rests at his chin, or on the desk: the raised one is meant.
        hands[1].up = [false; 5];
        assert_eq!(x(his(&look, &hands, Some(0), None, 600.)), Some(200.));
        hands[1] = hand(pos2(420., 650.), 60.);
        assert_eq!(x(his(&look, &hands, Some(0), None, 600.)), Some(200.));
    }
}
