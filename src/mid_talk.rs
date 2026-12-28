//! "So I told him we could meet at eight and then, Jay, pause, he said …": an order to him in the
//! middle of what Sir says to somebody else, or sings (Sir, 2026-12-27). Such orders were lost. A
//! sentence was looked at when it was over, and only at its ends; and the recogniser, which hears
//! whole sentences, writes an order in the middle of one as a report ("and then Jay paused").
//!
//! So the name ear (`name_ear::Follower`) goes along with the speech, and the moment it hears his
//! name in is cut out and heard again on its own, a second later: there the order stands in front
//! as it does in any sentence of his (`wake::called_in`). What is said after it may still belong
//! to it: then he looks again a moment later (`Jai::look_for_calls`). What nobody has decided when
//! the speech is over is decided with the whole of it (`Jai::process_utterance`).

use crate::name_ear::{Follower, SURE};
use crate::wake::{Called, Heard, WakeWordMatcher};
use std::time::{Duration, Instant};

/// How often the speech so far is listened to.
pub const EVERY: Duration = Duration::from_millis(300);

const MS: usize = 16;
/// The cut-out moment begins so long before the place his name was heard at: first a word or two
/// of the talk, by which "I told Jay to pause" is known; then, where that gives no order, the
/// whole phrase, in which the recogniser tells German from English. (36 made-up calls, large
/// model: 20 of 20 English ones by the first, 13 of 16 German ones by the second.)
pub const LEADS: [usize; 2] = [1200 * MS, 3500 * MS];
/// So much must follow his name before the first look ("Jay, pause" and two words of talk), so
/// much more before each further one, and by the last look all is there that he waits for.
const FIRST: usize = 1100 * MS;
const AGAIN: usize = 600 * MS;
const LOOKS: usize = 5;
const TAIL: usize = FIRST + AGAIN * (LOOKS - 1);
/// Once the speech is over, so much of what followed his name is heard: more no order takes.
const REST: usize = 6_000 * MS;
/// Two places closer than this are one call. (His name is heard as it ends: it began no longer ago
/// than this, and is over so soon after it.)
const APART: usize = 800 * MS;
const PAST: usize = 400 * MS;
/// From here on in a speech there was talk before his name: an order of its own begins with it.
/// (That one is left alone for its first looks: mostly it is over before the third.)
const WITHIN: usize = 2200 * MS;
const IN_FRONT: usize = 2;
/// Speech that begins this soon after other speech is one stretch of talk with it.
const ONE_TALK: Duration = Duration::from_millis(1500);

/// What the words of such a moment come to.
#[derive(Debug, PartialEq)]
pub enum Look {
    /// He is not named in them.
    Nothing,
    /// He may be, but not with an order he knows.
    Named,
    /// An order that may still go on.
    Waits,
    /// An order with a time right in front of his name ("in ten minutes, Jay, pause"): its own, or the
    /// end of the talk before it ("see you at eight, Jay, pause"). A longer clip tells, or the whole.
    Timed(Called),
    Order(Called),
}

/// A place his name was heard at.
struct Place {
    /// Where (samples from the beginning of the talk), and how surely.
    at: usize,
    score: f32,
    /// The speech it was said in, and whether at the beginning of it.
    speech: u64,
    front: bool,
    looks: usize,
    state: State,
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    Open,
    /// It was no call, or for nothing he knows.
    Passed,
    /// An order was carried out.
    Done,
}

/// A moment to be heard on its own.
pub struct Moment {
    at: usize,
    /// The talk from the longer lead on, and where in it his name was heard.
    pcm: Vec<f32>,
    name: usize,
    pub front: bool,
    pub last: bool,
    /// The speech it was said in is over.
    pub over: bool,
    /// His name was surely heard in it, whatever the recogniser makes of that.
    pub sure: bool,
}

impl Moment {
    /// The clip with this much in front of his name.
    pub fn clip(&self, lead: usize) -> Vec<f32> {
        self.pcm[self.name.saturating_sub(lead)..].to_vec()
    }

    /// Whether words the recogniser is unsure of count all the same: the ear was sure of his name, or they
    /// are nothing but his name and an order of sound ("JPLAY").
    pub fn trusts(&self, unsure: &str, matcher: &WakeWordMatcher) -> bool {
        const SOUND: &[&str] = &["Stop", "stop_activity ", "control_music ", "control_audio_mixer ", "media_and_volume_control "];
        let of_sound = |order: &str| crate::brain::asked_of(order).is_some_and(|asked| SOUND.iter().any(|tool| asked.call.starts_with(tool)));
        self.sure || self.over && matcher.called_in(unsure, Heard::Moment { first: self.front }).is_some_and(|called| called.plain && called.rest.is_empty() && of_sound(&called.order))
    }

    /// What its words come to. (An order that came first may go on for a while, so only what
    /// plainly is not for him shows that it is over; and a note or a message he is still being told
    /// is not cut off at the last look.)
    pub fn judge(&self, words: &str, matcher: &WakeWordMatcher) -> Look {
        match matcher.called_in(words, Heard::Moment { first: self.front }) {
            Some(called) if called.timed() => Look::Timed(called),
            Some(called) if self.over || !self.front && (called.settled || self.last && (called.plain || !called.rest.is_empty())) || called.leaves_him() => Look::Order(called),
            Some(_) => Look::Waits,
            None if matcher.may_be_named(words) => Look::Named,
            None => Look::Nothing,
        }
    }
}

/// A stretch of talk, however many speeches the ears cut it into.
#[derive(Default)]
pub struct Talk {
    ear: Follower,
    places: Vec<Place>,
    /// What was said before the speech that is going on, but for its first `gone` samples; where
    /// the last speech ended (silence may follow it), and how far the ear has listened.
    before: Vec<f32>,
    gone: usize,
    end: usize,
    heard: usize,
    /// The speech that is going on or was the last, the one before it, the newest that was taken
    /// over by whoever hears it as a whole, and the newest he is done with.
    speech: u64,
    last: u64,
    settled: u64,
    decided: u64,
    ended: Option<Instant>,
    /// It is not listened to.
    off: bool,
    /// It began over his own voice.
    pub over_him: bool,
}

impl Talk {
    /// Somebody begins to speak. `listen`: an order in the middle of it would need his name, and
    /// he is not hearing himself.
    pub fn begins(&mut self, speech: u64, listen: bool, over_him: bool) {
        if self.decided >= self.speech && !self.ended.is_some_and(|at| at.elapsed() < ONE_TALK) {
            *self = Self { settled: self.settled, decided: self.decided, ..Self::default() };
        }
        (self.last, self.speech) = (self.speech, speech);
        (self.off, self.over_him, self.ended) = (!listen, over_him, None);
    }

    pub fn listens(&self, speech: u64) -> bool {
        !self.off && self.speech == speech && self.ended.is_none()
    }

    /// Where the speech that is going on begins.
    fn begin(&self) -> usize {
        self.gone + self.before.len()
    }

    /// The speech so far. (Some 4 ms for every 100 ms that are new: not on the runtime's threads.)
    fn listen(&mut self, pcm: &[f32]) -> Vec<f32> {
        let whole = [&self.before, pcm].concat();
        self.heard = self.heard.max(self.gone + whole.len());
        let begin = self.begin();
        for (at, score) in self.ear.go_on(&whole, self.gone) {
            // (A name behind the half second a speech begins with is none of the speech before: "Jay, pause." "Jay, play.")
            let anew = at >= begin + 512 * MS;
            match self.places.iter_mut().find(|p| p.at.abs_diff(at) < APART && !(anew && p.speech < self.speech)) {
                // (One that is decided stands where it was found: the next call's stretch begins behind it.)
                Some(place) if score > place.score && place.state == State::Open && place.speech > self.settled => (place.at, place.score) = (at, score),
                Some(_) => {}
                None => {
                    let front = (begin..begin + WITHIN).contains(&at);
                    let speech = if at < begin && !pcm.is_empty() { self.last } else { self.speech };
                    self.places.push(Place { at, score, speech, front, looks: if front { IN_FRONT } else { 0 }, state: State::Open });
                }
            }
        }
        whole
    }

    fn moment(&self, place: &Place, whole: &[f32], tail: usize) -> Moment {
        // (Each call in a stretch of its own: heard with the next one's it would be carried out again.)
        let others = || self.places.iter().filter(|p| p.state != State::Passed);
        let from = others().filter(|p| p.at < place.at).map(|p| p.at + PAST).max().unwrap_or(0).max(place.at.saturating_sub(LEADS[1]));
        let to = others().filter(|p| p.at > place.at).map(|p| p.at.saturating_sub(APART)).min().unwrap_or(usize::MAX).min(place.at + tail);
        let within = |at: usize| at.saturating_sub(self.gone).min(whole.len());
        let (from, name, to) = (within(from.min(place.at)), within(place.at), within(to.max(place.at)));
        Moment { at: place.at, pcm: whole[from..to].to_vec(), name: name - from, front: place.front, last: place.looks + 1 >= LOOKS, over: tail == REST, sure: place.score >= SURE }
    }

    /// `speech` goes on, `pcm` is what was said of it so far: the next moment to be heard.
    pub fn goes_on(&mut self, speech: u64, pcm: &[f32]) -> Option<Moment> {
        if !self.listens(speech) {
            return None;
        }
        let whole = self.listen(pcm);
        let now = self.gone + whole.len();
        // (A new call before another look at an old one.)
        let due = |p: &&Place| p.state == State::Open && p.looks < LOOKS && p.speech > self.settled && p.at >= self.gone && now >= p.at + FIRST + AGAIN * p.looks;
        let place = self.places.iter().filter(due).min_by_key(|p| p.looks)?;
        Some(self.moment(place, &whole, TAIL))
    }

    /// What a look at a moment came to. True: it is an order, and nobody else carries it out.
    pub fn looked(&mut self, moment: &Moment, look: &Look) -> bool {
        let settled = self.settled;
        let near = self.places.iter_mut().filter(|p| p.at.abs_diff(moment.at) < APART && p.state == State::Open && p.speech > settled);
        let Some(place) = near.min_by_key(|p| p.at.abs_diff(moment.at)) else { return false };
        place.looks += 1;
        place.state = match look {
            Look::Order(_) => State::Done,
            Look::Nothing if place.score < SURE => State::Passed,
            // (It still goes on: whoever hears the whole of it decides.)
            Look::Waits | Look::Timed(_) => State::Open,
            _ if place.looks >= LOOKS => State::Passed,
            _ => State::Open,
        };
        place.state == State::Done
    }

    /// `speech` is over, `pcm` is all of it (none: it was only a sound). Its end is kept, for
    /// talk that goes on after a breath, and all from the first moment nobody has decided about.
    pub fn ends(&mut self, speech: u64, pcm: &[f32]) {
        if self.speech != speech || self.ended.is_some() {
            return;
        }
        if !pcm.is_empty() {
            self.end = self.begin() + pcm.len();
        }
        // (Of what he was not to listen to only the length is known.)
        if self.off { self.before.resize(self.before.len() + pcm.len(), 0.0) } else { self.before.extend(pcm) }
        // (The silence at its end, which the ear has heard, is no longer in it.)
        self.before.resize(self.before.len().max(self.heard.saturating_sub(self.gone)), 0.0);
        let open = self.places.iter().filter(|p| p.state == State::Open && p.speech > self.decided).map(|p| p.at).min().unwrap_or(usize::MAX);
        let old = self.before.len().saturating_sub(LEADS[1] + TAIL).min(open.saturating_sub(self.gone + LEADS[1]));
        self.before.drain(..old);
        self.gone += old;
        self.ended = Some(Instant::now());
        // (What was said that long ago is nobody's question any more.)
        let old = self.gone.saturating_sub(120_000 * MS);
        self.places.retain(|p| p.at >= old);
    }

    /// The speeches `from..=speech` are heard as a whole now, and no look decides about them any
    /// more. How much was said after the last order that was carried out from them.
    pub fn settles(&mut self, from: u64, speech: u64) -> Option<usize> {
        self.settled = self.settled.max(speech);
        let done = self.places.iter().filter(|p| p.state == State::Done && (from..=speech).contains(&p.speech)).map(|p| p.at).max()?;
        Some(self.end.saturating_sub(done))
    }

    /// What was said from this speech on waits for the rest of it after all, while the talk goes
    /// on: the looks decide about it again.
    pub fn held(&mut self, from: u64) {
        self.settled = self.settled.min(from.saturating_sub(1));
        self.decided = self.decided.min(self.settled);
    }

    /// Whoever heard this speech as a whole is done with it, unless it waits for its rest: until
    /// then nothing of it is forgotten, though others speak meanwhile.
    pub fn over(&mut self, speech: u64) {
        if self.settled >= speech {
            self.decided = self.decided.max(speech);
        }
    }

    /// The next moment in these speeches, which are over, that nobody has decided about.
    pub fn open(&mut self, from: u64, speech: u64) -> Option<Moment> {
        let whole = if self.off { self.before.clone() } else { self.listen(&[]) };
        let open = self.places.iter().find(|p| p.state == State::Open && (from..=speech).contains(&p.speech) && p.at >= self.gone)?;
        Some(self.moment(open, &whole, REST))
    }

    /// Such a moment was heard: whether it held an order.
    pub fn judged(&mut self, moment: &Moment, order: bool) {
        if let Some(place) = self.places.iter_mut().filter(|p| p.at.abs_diff(moment.at) < APART && p.state == State::Open).min_by_key(|p| p.at.abs_diff(moment.at)) {
            place.state = if order { State::Done } else { State::Passed };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matcher() -> WakeWordMatcher {
        WakeWordMatcher::new(&["jai".to_string(), "jay".to_string()], 0.8)
    }

    /// Made-up voices (Kokoro), one after the other.
    fn speech(parts: &[&[u8]]) -> Vec<f32> {
        parts.iter().flat_map(|wav| crate::voice_clips::unwav(wav).expect("a clip")).collect()
    }

    const TALK: &[u8] = include_bytes!("../tests/fixtures/they_say_no.wav");
    const CALL: &[u8] = include_bytes!("../tests/fixtures/called_stop.wav");

    fn stop() -> Look {
        Look::Order(Called { order: "stop".into(), before: String::new(), rest: String::new(), more: false, settled: true, front: false, plain: true })
    }

    /// The speech is handed over as the ears do it, every 300 ms: when the next moment comes.
    fn next(talk: &mut Talk, speech: u64, pcm: &[f32]) -> Option<(usize, Moment)> {
        (4_800..=pcm.len()).step_by(4_800).find_map(|to| talk.goes_on(speech, &pcm[..to]).map(|moment| (to, moment)))
    }

    fn talk(speech: u64) -> Talk {
        let mut talk = Talk::default();
        talk.begins(speech, true, false);
        talk
    }

    #[test]
    fn his_name_is_heard_while_the_talk_goes_on() {
        let pcm = speech(&[TALK, TALK, CALL, TALK, TALK, TALK, TALK, TALK, TALK, TALK]);
        let name = speech(&[TALK, TALK]).len();
        let mut talk = talk(1);
        let (to, moment) = next(&mut talk, 1, &pcm).expect("he was called");
        assert!(!moment.front && !moment.last && to > name + FIRST && to < name + 3 * 16_000, "at {to}, his name from {name} on");
        assert!(moment.clip(LEADS[0]).len() >= LEADS[0] + FIRST && moment.clip(LEADS[1]).len() >= moment.clip(LEADS[0]).len());
        // Undecided, he looks again a little later, but so many times only.
        assert!(!talk.looked(&moment, &Look::Waits) && talk.goes_on(1, &pcm[..to]).is_none());
        for _ in 2..LOOKS {
            let again = talk.goes_on(1, &pcm[..to + TAIL]).expect("he looks again");
            assert!(!talk.looked(&again, &Look::Named));
        }
        // The speech is over: whoever hears the whole of it decides about what is open, however
        // long ago that was said.
        talk.ends(1, &pcm);
        assert!(talk.goes_on(1, &pcm).is_none() && talk.settles(1, 1).is_none());
        let open = talk.open(1, 1).expect("it is still open");
        assert!(open.over && !talk.looked(&moment, &stop()), "nobody else carries it out any more");
        talk.judged(&open, true);
        assert!(talk.open(1, 1).is_none(), "and it is carried out once");
    }

    #[test]
    fn each_call_is_heard_in_a_stretch_of_its_own() {
        let pcm = speech(&[TALK, CALL, TALK, CALL, TALK, TALK, TALK, TALK, TALK]);
        let (mut one, mut other) = (talk(1), talk(1));
        let (_, first) = next(&mut one, 1, &pcm).expect("the first call");
        assert!(one.looked(&first, &stop()));
        // The first was carried out: it is not in what is heard of the second.
        let (_, second) = next(&mut one, 1, &pcm).expect("the second call");
        assert!(second.at > first.at + APART && second.name + PAST <= second.at - first.at, "{} {} {}", first.at, second.at, second.name);
        // Nor is the second in what is heard of the first, once both are there.
        assert!(next(&mut other, 1, &pcm).is_some());
        other.ends(1, &pcm);
        let first = other.open(1, 1).expect("the first call");
        assert!(first.pcm.len() - first.name + APART <= second.at - first.at, "{}", first.pcm.len() - first.name);
        other.judged(&first, false);
        assert!(other.open(1, 1).is_some_and(|next| next.at > first.at));
    }

    #[test]
    fn an_order_is_carried_out_once_across_a_breath() {
        let (before, after) = (speech(&[TALK, TALK, CALL]), speech(&[TALK, TALK, TALK]));
        let mut talk = talk(1);
        // The ears cut the speech right behind the call, or Sir takes a breath there. (Silence
        // they had handed over with it is cut off its end.)
        let heard = [&before[..], &[0.0; 6_400]].concat();
        while let Some((_, moment)) = next(&mut talk, 1, &heard) {
            talk.looked(&moment, &Look::Waits);
        }
        talk.ends(1, &before);
        talk.begins(2, true, false);
        // Whoever heard the first half as a whole decides about it, until it is to wait for the rest.
        assert!(talk.settles(1, 1).is_none() && next(&mut talk, 2, &after).is_none());
        talk.held(1);
        let (_, moment) = next(&mut talk, 2, &after).expect("it is looked at again as he goes on");
        assert!(!moment.front && moment.clip(LEADS[0]).len() > LEADS[0] + FIRST);
        assert!(talk.looked(&moment, &stop()) && !talk.looked(&moment, &stop()));
        talk.ends(2, &after);
        // The held first half is not heard for it again: only what was said after it.
        let since = talk.settles(1, 2).expect("something was carried out");
        assert!(since > after.len() && since < after.len() + speech(&[CALL]).len() + 6_400, "{since} of {}", after.len());
        assert!(talk.settles(2, 2).is_none() && talk.open(1, 2).is_none());
        // After a longer silence it is another talk, once this one has been judged.
        talk.over(2);
        talk.ended = Some(Instant::now() - ONE_TALK);
        talk.begins(3, true, false);
        assert!(talk.places.is_empty() && talk.before.is_empty() && talk.settled == 2);
    }

    #[test]
    fn one_short_call_right_behind_another_is_heard_from_its_beginning() {
        let call = speech(&[CALL]);
        let short = [&[0.0; 8_192][..], &call].concat();
        let mut talk = talk(1);
        let (mut found, mut first) = (Vec::new(), None);
        for one in [1, 2, 3] {
            if one > 1 {
                talk.begins(one, true, false);
            }
            assert!(next(&mut talk, one, &short).is_none_or(|(_, moment)| !talk.looked(&moment, &Look::Waits)));
            talk.ends(one, &short);
            talk.settles(one, one);
            let moment = talk.open(one, one).unwrap_or_else(|| panic!("call {one}"));
            // All of his name is in what is heard of it, and nothing of the call before.
            // (But for the silence in front of it.)
            let whole = *first.get_or_insert(moment.name);
            assert!(moment.name + 8_192 >= whole, "{one}: {} of {whole}", moment.name);
            talk.judged(&moment, true);
            talk.over(one);
            found.push(moment.at);
        }
        assert!(found.windows(2).all(|two| (two[1] - two[0]).abs_diff(short.len()) < APART / 2), "{found:?}, each {} long", short.len());
    }

    #[test]
    fn words_he_is_unsure_of_count_where_they_are_his_name_and_an_order_of_sound() {
        let m = matcher();
        let moment = |over, sure| Moment { at: 0, pcm: Vec::new(), name: 0, front: true, last: false, over, sure };
        for (words, unsure) in [("JPLAY", true), ("J-Pause.", true), ("Jay, next song.", true), ("Jay, remind me to call Max", false), ("Jay, open Discord", false), ("Jay, pause. He said", false), ("I played it", false), ("", false)] {
            assert_eq!(moment(true, false).trusts(words, &m), unsure, "{words}");
            assert!(!moment(false, false).trusts(words, &m) && moment(false, true).trusts(words, &m), "{words}");
        }
    }

    #[test]
    fn what_is_still_being_judged_outlives_new_speech() {
        let (pcm, other) = (speech(&[TALK, CALL, TALK]), speech(&[TALK, TALK, TALK, TALK, TALK]));
        let mut talk = talk(1);
        while let Some((_, moment)) = next(&mut talk, 1, &pcm) {
            talk.looked(&moment, &Look::Waits);
        }
        talk.ends(1, &pcm);
        assert!(talk.settles(1, 1).is_none());
        // Whoever hears the whole of it takes his time, and somebody speaks again, and again.
        for new in [2, 3] {
            talk.ended = Some(Instant::now() - 2 * ONE_TALK);
            talk.begins(new, true, false);
            talk.ends(new, &other);
        }
        let open = talk.open(1, 1).expect("it is still open");
        talk.judged(&open, false);
        talk.over(1);
        assert!(talk.settles(2, 3).is_none());
        talk.over(3);
        talk.ended = Some(Instant::now() - 2 * ONE_TALK);
        talk.begins(4, true, false);
        assert!(talk.places.is_empty() && talk.before.is_empty() && talk.decided == 3);
    }

    #[test]
    fn talk_without_his_name_has_no_such_moment() {
        let other = speech(&[TALK, TALK]);
        let mut ear = talk(1);
        assert!(next(&mut ear, 1, &other).is_none());
        ear.ends(1, &other);
        assert!(ear.settles(1, 1).is_none() && ear.open(1, 1).is_none());
        // Nor has speech that is not to be listened to, not even afterwards.
        let call = speech(&[TALK, CALL, TALK, TALK]);
        ear.begins(2, false, true);
        assert!(next(&mut ear, 2, &call).is_none());
        ear.ends(2, &call);
        ear.begins(3, true, false);
        assert!(next(&mut ear, 3, &other).is_none() && ear.open(1, 3).is_none());
        // What belongs to another speech says nothing about this one.
        assert!(next(&mut ear, 4, &call).is_none());
    }

    #[test]
    fn he_acts_once_the_talk_goes_on_and_waits_where_the_order_may() {
        let m = matcher();
        let told = |look: Look| match look {
            Look::Order(called) => called.order,
            other => format!("{other:?}"),
        };
        let moment = |front, last, over| Moment { at: 0, pcm: Vec::new(), name: 0, front, last, over, sure: true };
        for (words, now, at_last) in [
            ("Jay, pause. He said he would", "pause", "pause"),
            ("then Jay pause and the stars are burning", "pause", "pause"),
            // Nothing said behind it yet, or something that may belong to it.
            ("Jay, pause", "Waits", "pause"),
            ("Jay, turn it up for", "Waits", "turn it up for"),
            // His name and nothing he knows: it may still come.
            ("Jay, remind me to", "Named", "Named"),
            ("we went to the cinema", "Nothing", "Nothing"),
            ("I told Jay to pause the game", "Named", "Named"),
        ] {
            assert_eq!(told(moment(false, false, false).judge(words, &m)), now, "{words}");
            assert_eq!(told(moment(false, true, false).judge(words, &m)), at_last, "{words}, at last");
        }
        // His name came first: while the talk goes on only what plainly is not for him ends it.
        for (words, now) in [
            ("Jay, pause. Und dann hab ich ihm gesagt", "pause"),
            ("Jay, pause. He said", "Waits"),
            ("Jay, stop the music. Why is the sky so blue today", "Waits"),
        ] {
            assert_eq!(told(moment(true, true, false).judge(words, &m)), now, "{words}");
        }
        assert_eq!(told(moment(true, true, true).judge("Jay, pause. He said", &m)), "pause", "over");
        // A time in front of his name is the order's, unless more was said around it.
        for (words, timed) in [("In ten minutes, Jay, pause the music", true), ("see you at eight, Jay, pause the music", false), ("at eight, Jay, pause. We could go to the", false)] {
            assert_eq!(matches!(moment(false, true, false).judge(words, &m), Look::Timed(_)), timed, "{words}");
        }
    }
}
