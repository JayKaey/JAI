//! Sir's hand as a remote control. An open palm, raised and held still for half a second, takes
//! hold of the PC; what the hand does then steers it, and taking it down lets go. Only a state
//! machine over what each look saw: it knows no camera and no PC, so a test can play it a hand.
use super::hands::{Hand, Sign};
use eframe::egui::{vec2, Pos2, Vec2};

/// What the PC is to do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    /// The hand has taken hold of the PC, or let go of it.
    Hold(bool),
    /// An open palm while he speaks.
    Hush,
    Toggle,
    Next,
    Previous,
    /// Louder or quieter by so many percent.
    Volume(i32),
    /// The pointer, in points of the screen.
    Move(Vec2),
    /// The pointer's button goes down or up.
    Press(bool),
    /// Notches of the wheel, down the page above zero.
    Scroll(f32),
    /// A sign held up on its own.
    Sign(Sign),
}

/// What an armed hand is doing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Open,
    Pointer,
    Volume,
    Scroll,
}

/// One look at the hand. Places are in the picture as Sir would see it in a mirror (his right is
/// right), in its pixels.
#[derive(Clone, Copy)]
pub struct Seen {
    pub sign: Option<Sign>,
    pub gap: f32,
    pub palm: Vec2,
    /// The root of the first finger: it stays where it is when the finger bends to a pinch.
    pub knuckle: Vec2,
    pub size: f32,
    /// All five fingers up and the palm to the camera.
    pub raised: bool,
}

impl Seen {
    pub fn of(hand: &Hand) -> Self {
        let mirrored = |p: Pos2| vec2(-p.x, p.y);
        let way = hand.points[9] - hand.points[0];
        Self {
            sign: hand.sign(),
            gap: hand.gap,
            palm: mirrored(hand.palm()),
            knuckle: mirrored(hand.points[5]),
            size: hand.size().max(1.),
            raised: hand.up == [true; 5] && hand.facing && way.y < -0.8 * way.length(),
        }
    }
}

/// How long a raised palm is held before it takes hold, and how soon it silences him.
const TAKES: u64 = 450;
const HUSHES: u64 = 250;
/// A hand that does nothing lets go after this, one that is gone after a second.
const RESTS: u64 = 8000;
const GONE: u64 = 1000;

/// The One Euro filter: calm while the hand is still, close behind it when it is quick.
#[derive(Default)]
struct Steady {
    at: Option<(u64, Vec2)>,
    speed: Vec2,
}

impl Steady {
    /// Where the hand is, and how fast it moves (hands a second).
    fn step(&mut self, now: u64, to: Vec2) -> (Vec2, f32) {
        let Some((then, before)) = self.at else {
            self.at = Some((now, to));
            return (to, 0.);
        };
        let dt = (now.saturating_sub(then) as f32 / 1000.).clamp(0.005, 0.2);
        let share = |cutoff: f32| 1. / (1. + 1. / (std::f32::consts::TAU * cutoff * dt));
        self.speed += ((to - before) / dt - self.speed) * share(1.5);
        let speed = self.speed.length();
        let place = before + (to - before) * share(1.3 + 1.6 * speed);
        self.at = Some((now, place));
        (place, speed)
    }
}

#[derive(Default)]
pub struct Control {
    held: bool,
    mode: Mode,
    /// The open palm before it takes hold: since when, where, and in how many looks.
    rising: Option<(u64, Vec2, usize)>,
    /// The last look with a hand, and the last that did something.
    seen: u64,
    used: u64,
    /// The sign the hand makes: since when, in how many looks, and whether it was told.
    sign: Option<(Sign, u64, usize, bool)>,
    told: Option<(Sign, u64)>,
    size: f32,
    /// Where the palm was of late, for a swipe or its way down.
    way: Vec<(u64, Vec2)>,
    /// Nothing before this moment: the hand is on its way back.
    after: u64,
    steady: Steady,
    pressed: Option<(u64, Vec2)>,
    /// Where a pinch or two fingers began, and what of it was done.
    origin: Vec2,
    done: i32,
    owed: f32,
}

impl Control {
    pub fn held(&self) -> bool {
        self.held
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// A hand is about to do something: the next looks come quickly.
    pub fn pending(&self) -> bool {
        self.held || self.rising.is_some() || self.sign.is_some_and(|(sign, .., told)| !told && !matches!(sign, Sign::Fist | Sign::Point))
    }

    /// The hand has no say any more. A palm that is still up takes hold again only once it has
    /// been down.
    pub fn let_go(&mut self, now: u64) -> Vec<Act> {
        let mut acts = Vec::new();
        self.end(&mut acts);
        (self.seen, self.after) = (now, u64::MAX);
        acts
    }

    fn end(&mut self, acts: &mut Vec<Act>) {
        self.lift(acts);
        if std::mem::take(&mut self.held) {
            acts.push(Act::Hold(false));
        }
        *self = Self { told: self.told, ..Self::default() };
    }

    /// The button comes up whatever ends the pinch.
    fn lift(&mut self, acts: &mut Vec<Act>) {
        if self.pressed.take().is_some() {
            acts.push(Act::Press(false));
        }
    }

    fn turn(&mut self, mode: Mode, now: u64, acts: &mut Vec<Act>) {
        if self.mode != mode {
            self.lift(acts);
            (self.mode, self.used, self.done, self.owed) = (mode, now, 0, 0.);
            (self.steady, self.way) = (Steady::default(), Vec::new());
        }
    }

    /// `speaking`: J.A.I. is talking. `now` in milliseconds.
    pub fn update(&mut self, now: u64, hand: Option<Seen>, speaking: bool) -> Vec<Act> {
        let mut acts = Vec::new();
        let Some(hand) = hand else {
            if now.saturating_sub(self.seen) > if self.held { GONE } else { 500 } {
                self.end(&mut acts);
            }
            return acts;
        };
        self.seen = now;
        self.size = if self.size == 0. { hand.size } else { self.size + (hand.size - self.size) * 0.2 };
        self.follow_sign(now, hand.sign, &mut acts);
        if !self.held {
            self.rise(now, &hand, speaking, &mut acts);
            return acts;
        }
        let steady_sign = self.sign.filter(|(_, since, looks, _)| *looks >= 2 && now.saturating_sub(*since) >= 120).map(|(sign, ..)| sign);
        match (self.mode, steady_sign) {
            (_, Some(Sign::Palm)) => {
                // (Opened again: the next fist is another one.)
                self.told = self.told.filter(|(sign, _)| *sign != Sign::Fist);
                self.turn(Mode::Open, now, &mut acts);
            }
            (Mode::Open, Some(Sign::Point)) => self.turn(Mode::Pointer, now, &mut acts),
            (Mode::Open | Mode::Pointer, Some(Sign::Two)) if self.pressed.is_none() => {
                self.turn(Mode::Scroll, now, &mut acts);
                self.origin = hand.palm;
            }
            (Mode::Scroll, Some(Sign::Point)) => self.turn(Mode::Pointer, now, &mut acts),
            (Mode::Open, Some(Sign::Ok)) => {
                self.turn(Mode::Volume, now, &mut acts);
                self.origin = hand.palm;
            }
            _ => {}
        }
        let down = matches!(self.mode, Mode::Volume | Mode::Scroll) && self.goes_down(now, &hand);
        match self.mode {
            _ if down => {}
            Mode::Open => self.open(now, &hand, &mut acts),
            Mode::Pointer => self.point(now, &hand, &mut acts),
            Mode::Volume => {
                // (Ten centimetres, about a hand, are thirty percent.)
                let want = ((self.origin.y - hand.palm.y) / self.size * 30.) as i32;
                if (want - self.done).abs() >= 2 {
                    acts.push(Act::Volume(want - self.done));
                    self.done = want;
                }
                if hand.gap > 0.6 {
                    self.turn(Mode::Open, now, &mut acts);
                }
            }
            Mode::Scroll => {
                // Above where the two fingers began the page goes up, below it down, and the
                // farther the faster.
                let off = (hand.palm.y - self.origin.y) / self.size;
                let (then, _) = self.steady.at.unwrap_or((now, Vec2::ZERO));
                self.steady.at = Some((now, Vec2::ZERO));
                self.owed += (off.abs() - 0.25).max(0.) * off.signum() * 14. * now.saturating_sub(then).min(200) as f32 / 1000.;
                if self.owed.abs() >= 0.25 {
                    acts.push(Act::Scroll(std::mem::take(&mut self.owed)));
                }
            }
        }
        if acts.iter().any(|act| !matches!(act, Act::Move(by) if by.length() < 3.)) {
            self.used = now;
        }
        if now.saturating_sub(self.used) > RESTS {
            acts.extend(self.let_go(now));
        }
        acts
    }

    /// The hand drops to the desk, to let go: that way turns nothing down.
    fn goes_down(&mut self, now: u64, hand: &Seen) -> bool {
        if let Some((then, palm)) = self.way.pop() {
            let by = hand.palm.y - palm.y;
            // (Five hands a second. A quick turn of the volume is three.)
            if by / self.size > now.saturating_sub(then) as f32 / 200. {
                self.after = now + 400;
            }
            // (The pages go on from where the two fingers began, if it was only a quick move.)
            if now < self.after && self.mode == Mode::Volume {
                self.origin.y += by;
            }
        }
        self.way.push((now, hand.palm));
        now < self.after
    }

    /// A palm that goes up and stays there.
    fn rise(&mut self, now: u64, hand: &Seen, speaking: bool, acts: &mut Vec<Act>) {
        if !hand.raised {
            self.rising = None;
            if hand.sign != Some(Sign::Palm) {
                self.after = self.after.min(now);
            }
            return;
        }
        if now < self.after {
            return;
        }
        let (since, start, looks) = self.rising.get_or_insert((now, hand.palm, 0));
        if (hand.palm - *start).length() > hand.size * 0.35 {
            // (A hand that waves is meant for someone else.)
            (*since, *start, *looks) = (now, hand.palm, 0);
        }
        *looks += 1;
        let still = now.saturating_sub(*since);
        if speaking && still >= HUSHES && *looks >= 2 {
            acts.push(Act::Hush);
            (self.rising, self.after) = (None, u64::MAX);
        } else if !speaking && still >= TAKES && *looks >= 3 {
            acts.push(Act::Hold(true));
            (self.held, self.mode, self.used, self.rising) = (true, Mode::Open, now, None);
        }
    }

    fn follow_sign(&mut self, now: u64, sign: Option<Sign>, acts: &mut Vec<Act>) {
        self.sign = match (self.sign, sign) {
            (Some((was, since, looks, told)), Some(is)) if was == is => Some((is, since, looks + 1, told)),
            (_, Some(is)) => Some((is, now, 1, false)),
            _ => None,
        };
        let Some((sign, since, looks, told)) = &mut self.sign else { return };
        let alone = matches!(sign, Sign::ThumbUp | Sign::ThumbDown | Sign::Rock | Sign::Call) || (!self.held && matches!(sign, Sign::Two | Sign::Ok));
        if alone && !*told && *looks >= 3 && now.saturating_sub(*since) >= 400 {
            *told = true;
            // (The same sign again within two seconds is the one still held, read badly between.)
            if self.told.is_none_or(|(last, at)| last != *sign || now.saturating_sub(at) > 2000) {
                acts.push(Act::Sign(*sign));
            }
        }
        if *told {
            self.told = Some((*sign, now));
        }
    }

    /// The open hand: a quick way to the side is the next or the last track, closing it the
    /// pause.
    fn open(&mut self, now: u64, hand: &Seen, acts: &mut Vec<Act>) {
        if let Some((Sign::Fist, since, looks, told)) = &mut self.sign {
            if !*told && *looks >= 3 && now.saturating_sub(*since) >= 150 {
                *told = true;
                // (Read badly for a moment, it is still the same fist.)
                if self.told.is_none_or(|(sign, _)| sign != Sign::Fist) {
                    acts.push(Act::Toggle);
                }
                self.told = Some((Sign::Fist, now));
            }
        }
        if hand.sign != Some(Sign::Palm) || now < self.after {
            self.way.clear();
            return;
        }
        self.way.retain(|(at, _)| now.saturating_sub(*at) <= 350);
        self.way.push((now, hand.palm));
        let by = (hand.palm - self.way[0].1) / self.size;
        if self.way.len() >= 3 && by.x.abs() > 1.5 && by.y.abs() < by.x.abs() * 0.5 {
            acts.push(if by.x > 0. { Act::Next } else { Act::Previous });
            self.after = now + 800;
            self.way.clear();
        }
    }

    /// The first finger is the pointer, and pressing the thumb against it the button.
    fn point(&mut self, now: u64, hand: &Seen, acts: &mut Vec<Act>) {
        let before = self.steady.at.map(|(_, place)| place);
        let (place, speed) = self.steady.step(now, hand.knuckle / self.size);
        match self.pressed {
            None if hand.gap < 0.28 => {
                self.pressed = Some((now, place));
                acts.push(Act::Press(true));
            }
            Some(_) if hand.gap > 0.42 => self.lift(acts),
            _ => {}
        }
        // (The pinch itself shakes the hand a little: a click stays where the pointer was.)
        let clicking = self.pressed.is_some_and(|(at, from)| now.saturating_sub(at) < 250 && (place - from).length() < 0.2);
        if let Some(before) = before.filter(|_| !clicking) {
            let by = place - before;
            // As with a mouse: slow is fine, quick goes far.
            let gain = 380. + 1100. * (speed / 5.).min(1.);
            if speed > 0.04 {
                acts.push(Act::Move(by * gain));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Plays him a hand, thirty looks a second.
    struct Player {
        control: Control,
        now: u64,
        speaking: bool,
        acts: Vec<Act>,
    }

    fn seen(sign: Option<Sign>, x: f32, y: f32) -> Seen {
        let at = vec2(x, y);
        Seen { sign, gap: if sign == Some(Sign::Ok) { 0.1 } else { 1.2 }, palm: at, knuckle: at, size: 100., raised: sign == Some(Sign::Palm) }
    }

    impl Player {
        fn new() -> Self {
            Self { control: Control::default(), now: 10_000, speaking: false, acts: Vec::new() }
        }

        /// The hand for so many milliseconds, `at` telling it by how far of the time is gone
        /// (0 to 1).
        fn plays(&mut self, ms: u64, at: impl Fn(f32) -> Option<Seen>) -> Vec<Act> {
            let from = self.acts.len();
            for step in 1..=ms / 33 {
                self.now += 33;
                let acts = self.control.update(self.now, at((step * 33) as f32 / ms as f32), self.speaking);
                self.acts.extend(acts);
            }
            self.acts[from..].to_vec()
        }

        fn holds(&mut self, ms: u64, sign: Sign, x: f32, y: f32) -> Vec<Act> {
            self.plays(ms, |_| Some(seen(Some(sign), x, y)))
        }
    }

    /// A hand that has taken hold.
    fn held() -> Player {
        let mut player = Player::new();
        assert_eq!(player.holds(700, Sign::Palm, 0., 0.), [Act::Hold(true)]);
        player
    }

    #[test]
    fn only_a_raised_palm_held_still_takes_hold() {
        // Half a second is needed.
        let mut player = Player::new();
        assert!(player.holds(400, Sign::Palm, 0., 0.).is_empty() && player.control.pending());
        assert_eq!(player.holds(200, Sign::Palm, 0., 0.), [Act::Hold(true)]);
        // A wave, a fist, a pointing finger and a hand lying flat do not.
        let mut player = Player::new();
        assert!(player.plays(3000, |t| Some(seen(Some(Sign::Palm), (t * 40.).sin() * 90., 0.))).is_empty());
        for sign in [Sign::Fist, Sign::Point] {
            assert!(player.holds(2000, sign, 0., 0.).is_empty());
        }
        assert!(player.plays(2000, |_| Some(Seen { raised: false, ..seen(Some(Sign::Palm), 0., 0.) })).is_empty());
        assert!(!player.control.held());
        // Down it lets go, after a second in which it may have been missed only.
        let mut player = held();
        assert!(player.plays(900, |_| None).is_empty() && player.control.held());
        assert_eq!(player.plays(300, |_| None), [Act::Hold(false)]);
        // Resting in the air it lets go too, and does not take hold again before it was down.
        let mut player = held();
        assert_eq!(player.holds(12_000, Sign::Palm, 0., 0.), [Act::Hold(false)]);
        player.plays(700, |_| None);
        assert_eq!(player.holds(600, Sign::Palm, 0., 0.), [Act::Hold(true)]);
    }

    #[test]
    fn a_palm_silences_him_and_then_steers_nothing() {
        let mut player = Player::new();
        player.speaking = true;
        assert_eq!(player.holds(400, Sign::Palm, 0., 0.), [Act::Hush]);
        // He is silent; the palm that is still up does not take hold of the PC.
        player.speaking = false;
        assert!(player.holds(3000, Sign::Palm, 0., 0.).is_empty());
        // Closed and raised again it does.
        player.holds(300, Sign::Fist, 0., 0.);
        assert_eq!(player.holds(600, Sign::Palm, 0., 0.), [Act::Hold(true)]);
    }

    #[test]
    fn a_swipe_is_the_next_track_and_the_way_back_is_not_the_last() {
        let mut player = held();
        let swipe = |from: f32, to: f32| move |t: f32| Some(seen(Some(Sign::Palm), from + (to - from) * t, 0.));
        let mut acts = player.plays(260, swipe(0., 260.));
        acts.extend(player.plays(400, swipe(260., 0.)));
        assert_eq!(acts, [Act::Next], "to his right, and back in his own time");
        player.holds(900, Sign::Palm, 0., 0.);
        assert_eq!(player.plays(260, swipe(0., -260.)), [Act::Previous]);
        player.holds(900, Sign::Palm, -260., 0.);
        // Slowly to the side, or up and down, is no swipe.
        assert!(player.plays(1500, swipe(-260., 100.)).is_empty());
        assert!(player.plays(260, |t| Some(seen(Some(Sign::Palm), 100., t * 260.))).is_empty());
    }

    #[test]
    fn closing_the_hand_pauses_once() {
        let mut player = held();
        assert_eq!(player.holds(900, Sign::Fist, 0., 0.), [Act::Toggle]);
        player.holds(400, Sign::Palm, 0., 0.);
        assert_eq!(player.holds(300, Sign::Fist, 0., 0.), [Act::Toggle]);
        // A single look that reads a fist is none.
        player.holds(400, Sign::Palm, 0., 0.);
        assert!(player.holds(66, Sign::Fist, 0., 0.).is_empty());
        // And one that reads the fist badly makes no second fist of it.
        assert_eq!(player.holds(300, Sign::Fist, 0., 0.), [Act::Toggle]);
        for badly in [None, Some(Sign::ThumbUp)] {
            player.plays(66, |_| Some(seen(badly, 0., 0.)));
            assert!(player.holds(500, Sign::Fist, 0., 0.).is_empty(), "{badly:?}");
        }
    }

    #[test]
    fn two_fingers_together_turn_the_volume() {
        let mut player = held();
        player.holds(300, Sign::Ok, 0., 0.);
        assert_eq!(player.control.mode(), Mode::Volume);
        let by = |acts: Vec<Act>| acts.iter().map(|act| if let Act::Volume(by) = act { *by } else { panic!("{act:?}") }).sum::<i32>();
        let ok = |y: f32| Some(seen(Some(Sign::Ok), 0., y));
        assert!((28..=30).contains(&by(player.plays(600, |t| ok(-100. * t)))), "a hand higher");
        assert!((-60..=-56).contains(&by(player.plays(900, |t| ok(-100. + 200. * t)))), "two hands lower");
        // Down to the desk with the fingers still together: that way is no volume.
        let down = by(player.plays(330, |t| ok(100. + 350. * t * t)));
        assert!((-6..=0).contains(&down), "{down}");
        player.plays(600, |_| ok(100.));
        assert_eq!(by(player.plays(400, |_| ok(100.))), 0);
        // Apart again, it leaves the volume alone.
        player.plays(100, |_| Some(seen(None, 0., 100.)));
        assert_eq!(player.control.mode(), Mode::Open);
        assert!(player.holds(300, Sign::Palm, 0., 0.).is_empty());
    }

    #[test]
    fn the_first_finger_moves_the_pointer_and_a_pinch_clicks_where_it_stands() {
        let mut player = held();
        player.holds(300, Sign::Point, 0., 0.);
        assert_eq!(player.control.mode(), Mode::Pointer);
        let way = |acts: &[Act]| acts.iter().fold(Vec2::ZERO, |sum, act| if let Act::Move(by) = act { sum + *by } else { sum });
        // Still, but for the camera's noise: the pointer stands.
        let shaking = player.plays(1000, |t| Some(seen(Some(Sign::Point), (t * 90.).sin() * 0.4, (t * 70.).cos() * 0.4)));
        assert!(way(&shaking).length() < 6., "{:?}", way(&shaking));
        // Three hands to the right in a third of a second go across the screen, slowly a hand is
        // a few hundred points: fine enough to aim.
        let quick = way(&player.plays(330, |t| Some(seen(Some(Sign::Point), 300. * t, 0.))));
        assert!(quick.x > 1500. && quick.y.abs() < 30., "{quick:?}");
        player.holds(500, Sign::Point, 300., 0.);
        let slow = way(&player.plays(2000, |t| Some(seen(Some(Sign::Point), 300. + 100. * t, 0.))));
        assert!((250. ..700.).contains(&slow.x), "{slow:?}");
        // The pinch: down, up, and the shake of it moves nothing.
        player.holds(500, Sign::Point, 400., 0.);
        let pinch = |gap: f32, x: f32, y: f32| Some(Seen { gap, ..seen(None, x, y) });
        let mut click = player.plays(200, |t| pinch(0.15, 400. + 8. * t, 9. * t));
        click.extend(player.plays(66, |_| pinch(0.6, 400., 0.)));
        let buttons: Vec<Act> = click.iter().copied().filter(|act| matches!(act, Act::Press(_))).collect();
        assert_eq!(buttons, [Act::Press(true), Act::Press(false)]);
        assert!(way(&click).length() < 25., "{:?}", way(&click));
        // Pinched and moved, it drags; and whatever ends it, the button comes up.
        let drag = player.plays(1000, |t| pinch(0.15, 400. + 200. * t, 0.));
        assert!(way(&drag).x > 400. && !drag.contains(&Act::Press(false)), "{:?}", way(&drag));
        assert_eq!(player.plays(1200, |_| None), [Act::Press(false), Act::Hold(false)]);
    }

    #[test]
    fn two_fingers_up_scroll_the_faster_the_farther() {
        let mut player = held();
        player.holds(300, Sign::Two, 0., 0.);
        assert_eq!(player.control.mode(), Mode::Scroll);
        let notches = |acts: Vec<Act>| acts.iter().map(|act| if let Act::Scroll(by) = act { *by } else { panic!("{act:?}") }).sum::<f32>();
        let mut scrolls = |from: f32, to: f32| {
            player.plays(330, |t| Some(seen(Some(Sign::Two), 0., from + (to - from) * t)));
            notches(player.holds(1000, Sign::Two, 0., to))
        };
        assert_eq!(scrolls(0., 15.), 0.);
        let (near, far) = (scrolls(15., 60.), scrolls(60., 160.));
        assert!((3. ..7.).contains(&near) && far > near * 3., "{near} {far}");
        assert!(scrolls(160., -60.) < -3.);
        // Down in a flash he waits a moment, in case the hand drops to the desk. Then he scrolls.
        scrolls(-60., 0.);
        let (at_once, then) = (notches(player.holds(400, Sign::Two, 0., 60.)), notches(player.holds(1000, Sign::Two, 0., 60.)));
        assert!(at_once < 1. && (3. ..7.).contains(&then), "{at_once} {then}");
        // The first finger alone leads back to the pointer, the open hand to the start.
        player.holds(300, Sign::Point, 0., 0.);
        assert_eq!(player.control.mode(), Mode::Pointer);
        player.holds(300, Sign::Palm, 0., 0.);
        assert_eq!(player.control.mode(), Mode::Open);
    }

    #[test]
    fn a_sign_is_told_once_and_a_question_gets_the_hand_to_itself() {
        let mut player = Player::new();
        assert_eq!(player.holds(2000, Sign::ThumbUp, 0., 0.), [Act::Sign(Sign::ThumbUp)]);
        // Read badly for a moment, it is still the same thumb.
        player.plays(100, |_| Some(seen(None, 0., 0.)));
        assert!(player.holds(1500, Sign::ThumbUp, 0., 0.).is_empty());
        player.plays(2500, |_| None);
        assert_eq!(player.holds(600, Sign::ThumbUp, 0., 0.), [Act::Sign(Sign::ThumbUp)]);
        // Three fingers up for a question let go of the PC and take no hold when it is answered.
        let mut player = held();
        assert_eq!(player.control.let_go(player.now), [Act::Hold(false)]);
        assert!(player.holds(3000, Sign::Palm, 0., 0.).is_empty());
        player.plays(700, |_| None);
        assert_eq!(player.holds(600, Sign::Palm, 0., 0.), [Act::Hold(true)]);
    }
}
