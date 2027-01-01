//! What the PC plays, on this device: a station with one listener. When it is fetched anew, when it is given up, what a key of the lock
//! screen's means and how much of it lies ready is plain sense, tried without a phone; `sound.rs` plays it, and asks here.

/// So long after a pause or a call (s) it may still go on by itself: after that nobody waits for it any more. (The phone may tell that a
/// call is over only when the app is opened again, hours later.)
const WAITS: u64 = 900;

#[derive(Default)]
pub struct Radio {
    wanted: bool,
    /// It is paused, and until when (s) it begins anew by itself with the PC's music.
    held: Option<u64>,
    /// Whether the PC's song plays, as the PC said last (None: there is none, or it has not said so yet).
    song: Option<bool>,
    /// A call took it away, and when (s): it comes back once that is over.
    taken: Option<u64>,
    /// How often in a row it was fetched anew.
    tries: u32,
    /// How much had come when it last went on (s), and when that was (ms).
    at: f64,
    since: Option<u64>,
}

#[derive(Debug, PartialEq)]
pub enum Does {
    Nothing,
    Anew,
    GivesUp,
}

impl Radio {
    pub fn wants(&mut self, wanted: bool) {
        *self = Self { wanted, ..Self::default() };
    }

    /// It is to sound right now.
    pub fn plays(&self) -> bool {
        self.wanted && self.held.is_none()
    }

    pub fn wanted(&self) -> bool {
        self.wanted
    }

    /// It is paused, or a call has it: it keeps its place on the phone.
    pub fn waits(&self) -> bool {
        self.wanted && self.held.is_some() || self.taken.is_some()
    }

    /// Whether it stands on the lock screen as playing.
    pub fn goes(&self) -> bool {
        self.plays() && self.song != Some(false)
    }

    /// A key of the lock screen's or of headphones', at this moment (s): Sir pauses it, or goes on (None: the other way than it stands
    /// there). Whether it is paused then, and whether the player has to follow.
    pub fn holds(&mut self, is: Option<bool>, now: u64) -> (bool, bool) {
        let is = is.unwrap_or(self.goes());
        let follows = self.wanted && is != self.held.is_some();
        if follows {
            (self.tries, self.at, self.since) = (0, 0.0, None);
        }
        self.held = (is && self.wanted).then_some(now + WAITS);
        if !is {
            self.song = None;
        }
        (is, follows)
    }

    /// Headphones were pulled out: nobody wants it from the loudspeaker. It is paused until Sir himself goes on. Whether the player has to
    /// follow.
    pub fn is_unplugged(&mut self) -> bool {
        let follows = self.holds(Some(true), 0).1;
        (self.taken, self.held) = (None, self.held.map(|_| 0));
        follows
    }

    /// What the PC says of its song. One that was paused here a moment ago goes on with it (`others`: not over another app's music):
    /// whether the player has to follow.
    pub fn tells(&mut self, plays: Option<bool>, others: bool, now: u64) -> bool {
        let goes_on = !others && self.held.is_some_and(|until| now < until) && self.song == Some(false) && plays == Some(true);
        if goes_on {
            self.holds(Some(false), now);
        }
        self.song = plays;
        goes_on
    }

    /// A call or Siri takes the sound, at this moment (s): whether it was playing.
    pub fn is_taken(&mut self, now: u64) -> bool {
        let was = self.plays();
        if was {
            *self = Self { taken: Some(now), ..Self::default() };
        }
        was
    }

    /// It is over (`goes_on`: the phone says that what played before may): whether it sounds again.
    pub fn given_back(&mut self, goes_on: bool, now: u64) -> bool {
        let again = self.taken.take().is_some_and(|since| goes_on && !self.wanted && now < since + WAITS);
        if again {
            self.wants(true);
        }
        again
    }

    /// Once a second: how much of it has come (s; None: the line is over), at this moment (ms). A line that dies on the way from the Wi-Fi
    /// into the street says nothing: it is told by a sound that no longer comes. (The PC sends its silence too.)
    pub fn looks(&mut self, at: Option<f64>, now: u64) -> Does {
        if !self.plays() {
            return Does::Nothing;
        }
        let since = *self.since.get_or_insert(now);
        match at {
            // (Any other than before: a new line begins at nought.)
            Some(at) if (at - self.at).abs() > 0.01 => {
                (self.at, self.since) = (at, Some(now));
                if at > 9.0 {
                    self.tries = 0;
                }
                return Does::Nothing;
            }
            Some(_) if now < since + 6_000 => return Does::Nothing,
            None if now < since + 1_000 => return Does::Nothing,
            _ => {}
        }
        self.tries += 1;
        if self.tries > 5 {
            self.wants(false);
            return Does::GivesUp;
        }
        // (Each time it gets a little longer to begin.)
        (self.at, self.since) = (0.0, Some(now + u64::from(self.tries) * 1200));
        Does::Anew
    }
}

/// How much of it lies ready for the loudspeaker, in samples by the player's own clock: little, so that it is hardly later than at the PC,
/// and twice as much each time that ran out.
#[derive(Default)]
pub struct Store {
    /// Up to where sound is laid, and where the player was at the last look.
    laid: i64,
    at: i64,
    /// How often it ran out. (None: nothing was laid yet.)
    dry: Option<u32>,
}

impl Store {
    /// The next piece of so many samples, with the player at `at`: how much silence goes before it. None: too much lies ready already, and
    /// this one is left out.
    pub fn takes(&mut self, at: i64, count: i64, rate: i64) -> Option<i64> {
        const FIRST: i64 = 400;
        let wants = |dry: u32| rate * (FIRST << dry) / 1000;
        // (Before its first sound a player's clock may be below nought. One that went back is a new one: what lay ready is gone with the old.)
        let at = at.max(0);
        let ready = if at < self.at { 0 } else { self.laid - at };
        self.at = at;
        match self.dry {
            Some(dry) if ready > wants(dry) + rate / 2 => return None,
            Some(_) if ready > 0 => {
                self.laid += count;
                return Some(0);
            }
            _ => {}
        }
        let dry = self.dry.map_or(0, |dry| (dry + 1).min(3));
        self.dry = Some(dry);
        self.laid = at + wants(dry) + count;
        Some(wants(dry))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn radio() -> Radio {
        let mut radio = Radio::default();
        radio.wants(true);
        radio
    }

    /// Seconds from `from` on, with so much come as `at` says: what it does, each with its moment.
    fn goes(radio: &mut Radio, from: u64, secs: u64, at: impl Fn(u64) -> Option<f64>) -> Vec<(u64, Does)> {
        (from..from + secs).map(|s| (s, radio.looks(at(s), s * 1000))).filter(|(_, does)| *does != Does::Nothing).collect()
    }

    #[test]
    fn a_sound_that_goes_on_is_left_alone_and_one_that_stands_is_fetched_anew() {
        let mut radio = radio();
        assert_eq!(goes(&mut radio, 1, 60, |s| Some(s as f64)), []);
        // It stands at sixty seconds: after six it is fetched, and goes on.
        assert_eq!(goes(&mut radio, 61, 7, |_| Some(60.0)), [(66, Does::Anew)]);
        assert_eq!(goes(&mut radio, 68, 30, |s| Some((s - 67) as f64)), []);
        // It may break off as often again as in the beginning: those before count no more.
        assert_eq!(radio.tries, 0);
    }

    #[test]
    fn without_a_pc_it_is_given_up_after_five() {
        let mut radio = radio();
        let all = goes(&mut radio, 1, 90, |_| None);
        assert_eq!(all.iter().filter(|(_, does)| *does == Does::Anew).count(), 5, "{all:?}");
        assert_eq!(all.last().unwrap().1, Does::GivesUp);
        assert!(!radio.wanted() && all.last().unwrap().0 < 40, "{all:?}");
    }

    #[test]
    fn little_lies_ready_and_more_where_that_ran_out() {
        // Pieces of 24 ms at 48 kHz, each as it comes; the player begins with the first.
        let (mut store, mut at) = (Store::default(), 0);
        assert_eq!((store.takes(at, 1152, 48_000), store.takes(-512, 0, 48_000)), (Some(19_200), Some(0)), "0.4 s first, and no more");
        for _ in 0..400 {
            at += 1152;
            assert_eq!(store.takes(at, 1152, 48_000), Some(0));
        }
        // Nothing comes for a third of a second, then all of it at once: nobody heard anything.
        at += 16_000;
        assert!((0..14).all(|_| store.takes(at, 1152, 48_000) == Some(0)));
        // For a whole second: it was silent, and twice as much lies ready from then on.
        at += 48_000;
        assert_eq!(store.takes(at, 1152, 48_000), Some(38_400));
        // What the line held back meanwhile comes at once: so much is not laid, or it would be late for good.
        let laid = (0..60).filter(|_| store.takes(at, 1152, 48_000).is_some()).count();
        assert!((19..=22).contains(&laid), "{laid}");
        // Another engine, whose clock begins anew; and it never wants more than some three seconds.
        assert_eq!(store.takes(0, 1152, 48_000), Some(76_800));
        for n in 1..5 {
            assert_eq!(store.takes(n * 1_000_000, 1152, 48_000), Some(153_600));
        }
    }

    #[test]
    fn a_pause_is_no_fault_and_ends_with_the_music() {
        let mut radio = radio();
        assert_eq!((radio.holds(Some(false), 100), radio.holds(None, 100)), ((false, false), (true, true)));
        assert_eq!((goes(&mut radio, 1, 60, |_| None), radio.plays(), radio.goes(), radio.waits()), (vec![], false, false, true));
        // What was on its way from the PC still says that it plays: that is no reason to go on.
        assert!(!radio.tells(Some(true), false, 101) && !radio.tells(Some(false), false, 103) && !radio.goes());
        // It goes on at the PC, and with it here.
        assert!(radio.tells(Some(true), false, 160) && radio.goes() && !radio.waits() && !radio.tells(Some(true), false, 161));
        // Paused at the PC alone: the one key of headphones goes on with it, and pressed again it pauses.
        assert!(!radio.tells(Some(false), false, 200) && !radio.goes() && radio.plays());
        assert_eq!((radio.holds(None, 201), radio.holds(None, 202), radio.plays()), ((false, false), (true, true), false));
        // “Next song” while it is paused.
        assert_eq!((radio.holds(Some(false), 210), radio.plays()), ((false, true), true));
        // Without a song of the PC's (a game, a film) it stands there as playing all the same.
        assert!(!radio.tells(None, false, 211) && radio.goes());
    }

    #[test]
    fn it_does_not_begin_by_itself_where_nobody_waits_for_it() {
        let paused = || {
            let mut radio = radio();
            radio.holds(Some(true), 100);
            radio.tells(Some(false), false, 101);
            radio
        };
        // Another app plays on the phone; hours later; and the headphones were pulled out, while it was paused or while it played.
        assert!(!paused().tells(Some(true), true, 120) && !paused().tells(Some(true), false, 9000));
        for (mut radio, follows) in [(paused(), false), (radio(), true)] {
            assert_eq!(radio.is_unplugged(), follows);
            assert!(!radio.tells(Some(false), false, 130) && !radio.tells(Some(true), false, 140) && !radio.goes() && radio.waits());
            // The key of the lock screen's brings it back all the same.
            assert_eq!((radio.holds(None, 9000), radio.plays()), ((false, true), true));
        }
        // Nothing was wanted: nothing is paused.
        let mut off = Radio::default();
        assert!(!off.is_unplugged() && !off.waits() && !off.wanted());
    }

    #[test]
    fn a_call_takes_it_and_gives_it_back() {
        let mut radio = radio();
        assert!(radio.is_taken(100) && !radio.wanted() && radio.waits() && !radio.is_taken(101));
        assert!(radio.given_back(true, 400) && radio.plays() && !radio.waits());
        assert!(radio.is_taken(500) && !radio.given_back(false, 510) && !radio.wanted() && !radio.waits());
        // The headphones are pulled out in the middle of it.
        radio.wants(true);
        assert!(radio.is_taken(520) && !radio.is_unplugged() && !radio.given_back(true, 530) && !radio.wanted() && !radio.waits());
        // Hours later nobody waits for it.
        radio.wants(true);
        assert!(radio.is_taken(600) && !radio.given_back(true, 600 + 3 * 3600) && !radio.wanted());
        // Switched on again by hand meanwhile: nothing comes twice. Paused before the call it stays so.
        radio.wants(true);
        assert!(radio.is_taken(700));
        radio.wants(true);
        assert!(!radio.given_back(true, 710) && radio.plays());
        radio.holds(Some(true), 720);
        assert!(!radio.is_taken(800) && !radio.given_back(true, 810) && radio.wanted() && !radio.plays());
    }
}
