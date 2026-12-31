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
use std::sync::Mutex;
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
/// Of so many speeches it is kept where they stood in the talk.
const SPEECHES: usize = 64;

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
    /// As it sounded, where `pcm` is his voice alone.
    raw: Option<Vec<f32>>,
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

    /// The sound of an order in it: his name and the words behind it, or those in front of it ("Next song, Jay"), without the talk
    /// around them. Whose voice it was is told by that.
    pub fn call(&self, order: &str, behind: bool) -> (Vec<f32>, Option<Vec<f32>>) {
        // (Some fourteen letters are said in a second.)
        let long = order.chars().count() * 70 * MS;
        let (before, after) = if behind { (long, 0) } else { (0, long) };
        let part = |all: &[f32]| all[self.name.saturating_sub(before + 500 * MS)..(self.name + after + PAST).min(all.len())].to_vec();
        match &self.raw {
            Some(raw) => (part(raw), Some(part(&self.pcm))),
            None => (part(&self.pcm), None),
        }
    }

    /// What its words come to. (An order that came first may go on for a while, so only what
    /// plainly is not for him shows that it is over; and a note or a message he is still being told
    /// is not cut off at the last look.) `whole`: they are those of the longest clip of it.
    pub fn judge(&self, words: &str, matcher: &WakeWordMatcher, whole: bool) -> Look {
        match matcher.called_in(words, Heard::Moment { first: self.front }).or_else(|| matcher.called_behind(words).filter(|_| whole)) {
            Some(called) if called.behind => if self.over || self.last || called.settled { Look::Order(called) } else { Look::Waits },
            Some(called) if called.timed() => Look::Timed(called),
            Some(called) if self.over || !self.front && (called.settled || self.last && (called.plain || !called.rest.is_empty())) || called.leaves_him() => Look::Order(called),
            Some(_) => Look::Waits,
            None if matcher.may_be_named(words) => Look::Named,
            None => Look::Nothing,
        }
    }
}

/// A second ear, which hears a loud room without its music and noise (`loud_room::Clear`): the samples `from..to` of the talk.
#[derive(Default)]
struct ClearEar {
    clear: crate::loud_room::Clear,
    ear: Follower,
    from: usize,
    to: usize,
}

impl ClearEar {
    fn go_on(&mut self, whole: &[f32], gone: usize) -> Vec<(usize, f32)> {
        if self.to < gone {
            *self = Self { from: gone, to: gone, ..Self::default() };
        }
        let new = &whole[(self.to - gone).min(whole.len())..];
        self.to += new.len();
        if self.clear.hear(new).is_err() {
            return Vec::new();
        }
        let places = self.ear.go_on(&self.clear.out, self.from);
        // (The ear looks back no further than this.)
        let old = self.clear.out.len().saturating_sub(3000 * MS);
        self.clear.out.drain(..old);
        self.from += old;
        places
    }
}

/// A stretch of talk, however many speeches the ears cut it into.
#[derive(Default)]
pub struct Talk {
    /// The speech it began with.
    first: u64,
    ear: Follower,
    /// (In a loud room.)
    clear: Option<ClearEar>,
    places: Vec<Place>,
    /// What was said before the speech that is going on, but for its first `gone` samples, and how
    /// far the ear has listened.
    before: Vec<f32>,
    gone: usize,
    heard: usize,
    /// The speech that is going on or was the last, the newest that was taken over by whoever hears
    /// it as a whole, and the newest he is done with.
    speech: u64,
    settled: u64,
    decided: u64,
    ended: Option<Instant>,
    /// Where each of the last speeches began.
    starts: Vec<(u64, usize)>,
    /// Where each of the last speeches ended. (Silence may follow the last.)
    ends_at: Vec<(u64, usize)>,
    /// The stretches an order of his was carried out from already: a sentence of his heard by itself, or speeches heard as a whole.
    answered: Vec<(usize, usize)>,
    /// So many orders were found in talk so far.
    served: u32,
    /// It is not listened to.
    off: bool,
    /// It began over his own voice; he hears that voice in it (only the ear for Sir's voice alone is to be trusted there); and the
    /// stretches of which that was so.
    pub over_him: bool,
    pub himself: bool,
    echoes: Vec<(usize, usize)>,
}

impl Talk {
    /// Somebody begins to speak. `listen`: an order in the middle of it would need his name.
    /// `himself`: his own voice comes back in it. True: it is another talk than the last.
    pub fn begins(&mut self, speech: u64, listen: bool, over_him: bool, himself: bool) -> bool {
        let anew = self.decided >= self.speech && !self.ended.is_some_and(|at| at.elapsed() < ONE_TALK);
        if anew {
            *self = Self { first: speech, settled: self.settled, decided: self.decided, served: self.served, ..Self::default() };
        }
        self.speech = speech;
        self.starts.push((speech, self.begin()));
        self.starts.drain(..self.starts.len().saturating_sub(SPEECHES));
        (self.off, self.over_him, self.himself, self.ended) = (!listen, over_him, himself, None);
        anew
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
        let mut places = self.ear.go_on(&whole, self.gone);
        if self.clear.is_some() || crate::loud_room::loud(&whole) && !crate::loud_room::without("clear") {
            places.extend(self.clear.get_or_insert_default().go_on(&whole, self.gone));
        }
        for (at, score) in places {
            // (An ear that begins to listen later hears it all anew: what was carried out is done. And his own words call nobody.)
            if self.answered.iter().chain(&self.echoes).any(|(from, to)| (*from..to + PAST).contains(&at)) {
                continue;
            }
            // (A name behind the half second a speech begins with is none of the speech before: "Jay, pause." "Jay, play.")
            let anew = at >= begin + 512 * MS;
            match self.places.iter_mut().find(|p| p.at.abs_diff(at) < APART && !(anew && p.speech < self.speech)) {
                // (One that is decided stands where it was found: the next call's stretch begins behind it.)
                Some(place) if score > place.score && place.state == State::Open && place.speech > self.settled => (place.at, place.score) = (at, score),
                Some(_) => {}
                None => {
                    let front = (begin..begin + WITHIN).contains(&at);
                    // (A look at something else may have kept the ear for several speeches: it is of the one it was said in.)
                    let speech = self.starts.iter().rev().find(|(_, start)| *start <= at).map_or(self.speech, |(speech, _)| *speech);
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
        Moment { at: place.at, pcm: whole[from..to].to_vec(), name: name - from, raw: None, front: place.front, last: place.looks + 1 >= LOOKS, over: tail == REST, sure: place.score >= SURE }
    }

    /// `speech` goes on, `pcm` is what was said of it so far: the next moment to be heard.
    pub fn goes_on(&mut self, speech: u64, pcm: &[f32]) -> Option<Moment> {
        if !self.listens(speech) || self.himself {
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
        let done = place.state == State::Done;
        self.served += done as u32;
        done
    }

    /// Where this speech ended, or the last one before it.
    fn end_of(&self, speech: u64) -> usize {
        self.ends_at.iter().rev().find(|(one, _)| *one <= speech).map_or(0, |(_, end)| *end)
    }


    /// Up to here the talk was heard as a whole, and whoever did that has decided about it.
    fn settled_to(&self) -> usize {
        self.end_of(self.settled)
    }

    /// A sentence of Sir's that was heard by itself (`LoneEar`) holds an order. False: that was carried out already, or whoever hears
    /// the whole of the speech decides about it.
    pub fn carried(&mut self, said: &Sentence) -> bool {
        let in_it = |p: &Place| p.at >= said.from && p.at < said.to + PAST;
        // (Half of the shorter one lies in the other: it is the same.)
        let again = |(from, to): &(usize, usize)| to.min(&said.to).saturating_sub(*from.max(&said.from)) * 2 > (said.to - said.from).min(to - from);
        if said.speech <= self.settled && !said.last || said.to <= self.settled_to() + PAST || self.answered.iter().any(again) || self.places.iter().any(|p| p.state == State::Done && in_it(p)) {
            return false;
        }
        self.served += 1;
        self.places.retain(|p| !in_it(p));
        self.answered.push((said.from, said.to));
        // (What is heard of the speech afterwards begins behind it. It may have been said in an older one than that which goes on.)
        let at = said.to.saturating_sub(PAST);
        let speech = self.ends_at.iter().find(|(_, end)| at < *end).map_or(self.speech, |(speech, _)| *speech);
        self.places.push(Place { at, score: SURE, speech, front: true, looks: LOOKS, state: State::Done });
        true
    }

    /// Whoever heard these speeches as a whole carried out an order from them: nobody finds it there again.
    pub fn answers(&mut self, from: u64, speech: u64) {
        let (begin, end) = (self.end_of(from.saturating_sub(1)), self.end_of(speech));
        if begin < end {
            self.served += 1;
            self.answered.push((begin, end));
            self.places.iter_mut().filter(|p| p.state == State::Open && (from..=speech).contains(&p.speech)).for_each(|p| p.state = State::Done);
        }
    }

    /// An order was carried out from these speeches after `settles` told `since`: whoever was still hearing them as a whole has the
    /// same one now.
    pub fn found_since(&self, from: u64, speech: u64, since: Option<usize>) -> bool {
        let Some((_, end)) = self.ends_at.iter().find(|(one, _)| *one == speech) else { return false };
        let known = since.map_or(0, |since| end.saturating_sub(since) + 1);
        self.places.iter().any(|p| p.state == State::Done && (from..=speech).contains(&p.speech) && p.at >= known)
    }

    /// `speech` is over, `pcm` is all of it (none: it was only a sound). Its end is kept, for
    /// talk that goes on after a breath, and all from the first moment nobody has decided about.
    pub fn ends(&mut self, speech: u64, pcm: &[f32]) {
        if self.speech != speech || self.ended.is_some() {
            return;
        }
        if !pcm.is_empty() {
            self.ends_at.push((speech, self.begin() + pcm.len()));
            if self.himself {
                self.echoes.push((self.begin(), self.begin() + pcm.len()));
            }
            let old = self.ends_at.len().saturating_sub(SPEECHES);
            self.ends_at.drain(..old);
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
        self.answered.retain(|(_, to)| *to >= old);
        self.echoes.retain(|(_, to)| *to >= old);
    }

    /// Where in the speeches `from..=speech`, which are over, an order was said that was found in the words behind the last one that was
    /// carried out from them. `share`: how far in, by those words. None: his name was not heard there.
    pub fn call(&self, from: u64, speech: u64, share: f32) -> Option<Moment> {
        /// So far off may that be.
        const NEAR: usize = 4000 * MS;
        let in_them = || self.places.iter().filter(|p| (from..=speech).contains(&p.speech) && p.at >= self.gone);
        let done = in_them().filter(|p| p.state == State::Done).map(|p| p.at).max();
        let (begin, end) = (done.unwrap_or_else(|| self.end_of(from.saturating_sub(1))), self.end_of(speech));
        let at = begin + (end.saturating_sub(begin) as f32 * share) as usize;
        // (One that hardly sounded like his name, or that led nowhere, only where it is plainly the nearest.)
        let off = |p: &&Place| p.at.abs_diff(at) + APART * (usize::from(p.state == State::Passed) + usize::from(p.score < SURE));
        let place = in_them().filter(|p| p.state != State::Done && p.at.abs_diff(at) < NEAR).min_by_key(off)?;
        Some(self.moment(place, &self.before, REST))
    }

    /// The speeches `from..=speech` are heard as a whole now, and no look decides about them any
    /// more. How much was said after the last order that was carried out from them.
    pub fn settles(&mut self, from: u64, speech: u64) -> Option<usize> {
        self.settled = self.settled.max(speech);
        let (begin, end) = (self.end_of(from.saturating_sub(1)), self.end_of(speech));
        let places = self.places.iter().filter(|p| p.state == State::Done && (from..=speech).contains(&p.speech)).map(|p| p.at);
        // (A sentence that began in them may go on in the next one.)
        let sentences = self.answered.iter().filter(|(from, to)| *from < end && to.saturating_sub(PAST) > begin).map(|(_, to)| to.saturating_sub(PAST));
        Some(end.saturating_sub(places.chain(sentences).max()?))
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
        let whole = if self.off || self.himself { self.before.clone() } else { self.listen(&[]) };
        let open = self.places.iter().find(|p| p.state == State::Open && (from..=speech).contains(&p.speech) && p.at >= self.gone)?;
        Some(self.moment(open, &whole, REST))
    }

    /// Such a moment was heard: whether it held an order. False: somebody else decided about it meanwhile.
    pub fn judged(&mut self, moment: &Moment, order: bool) -> bool {
        let Some(place) = self.places.iter_mut().filter(|p| p.at.abs_diff(moment.at) < APART && p.state == State::Open).min_by_key(|p| p.at.abs_diff(moment.at)) else { return false };
        place.state = if order { State::Done } else { State::Passed };
        self.served += order as u32;
        true
    }
}

/// A sentence of Sir's among other people's talk, with nothing in it but his voice.
pub struct Sentence {
    pub pcm: Vec<f32>,
    /// The same with more room around it, for a second hearing: of 69 orders among others' talk 41 were heard rightly by both,
    /// 32 by the first alone.
    pub wide: Vec<f32>,
    /// And that as it was, with all that lay over it: under music besides, his voice alone is not what is read best.
    pub raw: Vec<f32>,
    /// So much of these stands before what `pcm` holds.
    lead: usize,
    /// Where in the talk it stands, and the speech it was said in.
    from: usize,
    to: usize,
    speech: u64,
    /// That speech is over.
    last: bool,
}

impl Sentence {
    /// The sound of an order that was read out of its words, as it was and in his voice alone: whose voice that is, what others said
    /// before and after it does not tell. (Nothing in his voice: he is not in it, and somebody else gave it beside him.) `wide`: they
    /// were read from the wider clips.
    pub fn sound_of(&self, order: &str, words: &str, wide: bool) -> (Vec<f32>, Vec<f32>) {
        /// (His name stands in front of it, and not every word takes the same time.)
        const SPARE: [usize; 2] = [1_200 * MS, 700 * MS];
        let order = order.strip_prefix(crate::wake::NAME).map_or(order, |order| order.trim_start_matches([',', ' ']));
        let (begin, end) = share_of(order, words).unwrap_or((0.0, 1.0));
        let (start, long) = if wide { (0, self.wide.len()) } else { (self.lead, self.pcm.len()) };
        let at = |share: f32| start + (long as f32 * share) as usize;
        let (from, to) = (at(begin).saturating_sub(SPARE[0]).max(start), (at(end) + SPARE[1]).min(start + long));
        let part = |clip: &[f32], from: usize, to: usize| clip[from.min(clip.len())..to.min(clip.len())].to_vec();
        // (A short order may stand a little beside where its letters put it.)
        let beside = (2_000 * MS).saturating_sub(at(end) - at(begin)) / 2;
        let there = |clip: &[f32]| part(clip, at(begin).saturating_sub(beside).max(start), (at(end) + beside).min(start + long));
        let is_his = crate::loud_room::is_in(&there(&self.wide), &there(&self.raw));
        (part(&self.raw, from, to), if is_his { part(&self.wide, from, to) } else { Vec::new() })
    }
}

/// Where in these words an order stands that was taken out of them (shares of their length). None: not as it is.
pub fn share_of(order: &str, words: &str) -> Option<(f32, f32)> {
    let began = order.split_whitespace().take(3).collect::<Vec<_>>().join(" ");
    let (at, all) = (words.find(&began)?, words.len().max(1) as f32);
    Some((at as f32 / all, ((at + order.len()) as f32 / all).min(1.0)))
}

/// How often it is asked whose voice that is, and how much of it is listened to for that; so much of what was said before it was
/// known to be others' is heard as well, and so much is kept.
const WHOSE: usize = 1_500 * MS;
const VOICE: usize = 3_000 * MS;
const BEFORE: usize = 6_000 * MS;
const KEPT: usize = 24_000 * MS;
/// No order is as long as this: he follows somebody else then, and begins anew.
const TOO_LONG: usize = 10_000 * MS;
/// A processor that falls behind the talk is left alone for so long.
const TOO_SLOW: Duration = Duration::from_secs(600);
/// After so much talk without an order in it (a television's, perhaps) it listens only where his name may have been heard.
const TIRED: Duration = Duration::from_secs(1800);

/// A third ear, for talk that is not his: it hears nobody but Sir (`loud_room::Lone`), and with that where a sentence of his begins
/// and where it ends, which the voices around it hide.
#[derive(Default)]
pub struct LoneEar {
    lone: Option<crate::loud_room::Lone>,
    /// The talk it listens to, and the samples `from..to` of it.
    talk: u64,
    from: usize,
    to: usize,
    /// Up to here it was asked whose voice that is; up to here his sentences were heard.
    asked: usize,
    told: usize,
    /// From here on nothing is decided yet: a sentence of his goes on, or another may follow the one it has just found.
    open: Option<usize>,
    /// So often in a row it was nobody but Sir.
    his: usize,
    /// What was listened to, and how long that took.
    sound: Duration,
    took: Duration,
    slow: Option<Instant>,
    /// What was listened to since the last order in talk, and the how manieth that was.
    idle: Duration,
    served: u32,
}

impl LoneEar {
    /// Whether it listens to the talk that is going on.
    pub fn on(&self) -> bool {
        self.lone.is_some()
    }

    /// `speech` goes on, `pcm` is what was said of it so far: the next sentence of his in it that is over. `others`: whether
    /// anybody but him speaks in a clip. (Not on the runtime's threads: a second of talk takes it a third of one.)
    pub fn goes_on(&mut self, talk: &Mutex<Talk>, speech: u64, pcm: &[f32], others: &dyn Fn(&[f32]) -> bool) -> Option<Sentence> {
        let (first, gone, whole, settled, called, served) = {
            let talk = crate::crash_guard::lock(talk);
            if !talk.listens(speech) {
                return None;
            }
            let called = talk.places.iter().any(|p| p.state == State::Open && p.speech > talk.settled);
            (talk.first, talk.gone, [&talk.before, pcm].concat(), talk.settled_to(), called, talk.served)
        };
        if self.talk != first || self.on() && self.to < gone {
            *self = Self { talk: first, asked: gone, slow: self.slow, sound: self.sound, took: self.took, idle: self.idle, served: self.served, ..Self::default() };
        }
        if self.served != served {
            (self.served, self.idle) = (served, Duration::ZERO);
        }
        if self.idle > TIRED && !called {
            self.lone = None;
            return None;
        }
        let now = gone + whole.len();
        if self.lone.is_none() {
            if now < self.asked + WHOSE * (self.his + 1).min(4) || self.slow.is_some_and(|at| at.elapsed() < TOO_SLOW) {
                return None;
            }
            self.asked = now;
            let sample = crate::loud_room::sample()?;
            if !others(&whole[whole.len().saturating_sub(VOICE)..]) {
                self.his += 1;
                return None;
            }
            self.lone = Some(crate::loud_room::Lone::of_talk(sample));
            // (What was heard as a whole is not heard again.)
            self.from = now.saturating_sub(BEFORE).max(gone).max(settled);
            (self.to, self.told) = (self.from, self.from);
        }
        self.hears(&whole, gone, speech, false)
    }

    /// Whether it has gone past the end of a speech, and past every sentence of his that began in it.
    pub fn past(&self, talk: &Mutex<Talk>, speech: u64) -> bool {
        let talk = crate::crash_guard::lock(talk);
        let end = talk.end_of(speech);
        !self.on() || self.talk != talk.first || self.to >= end + crate::loud_room::ENDS * MS && self.open.is_none_or(|from| from >= end)
    }

    /// The talk's last speech is over: what he said at the end of it.
    pub fn rest(&mut self, talk: &Mutex<Talk>, speech: u64) -> Option<Sentence> {
        let (first, gone, whole) = {
            let talk = crate::crash_guard::lock(talk);
            (talk.first, talk.gone, talk.before.clone())
        };
        (self.on() && self.talk == first && self.to >= gone).then(|| self.hears(&whole, gone, speech, true)).flatten()
    }

    /// A moment his name was heard in, in Sir's voice alone if it is he who speaks there: others talk over him.
    pub fn alone(&self, talk: &Mutex<Talk>, mut moment: Moment) -> Moment {
        let Some(lone) = self.lone.as_ref().filter(|_| crate::crash_guard::lock(talk).first == self.talk) else { return moment };
        let (voice, start) = (lone.voice(), moment.at.saturating_sub(moment.name));
        let (from, to) = (start.max(self.from), (start + moment.pcm.len()).min(self.from + voice.len()));
        if from < to {
            let (his, there) = (&voice[from - self.from..to - self.from], from - start..to - start);
            if crate::loud_room::is_in(his, &moment.pcm[there.clone()]) {
                moment.raw = Some(moment.pcm.clone());
                moment.pcm[there].copy_from_slice(his);
            }
        }
        moment
    }

    fn hears(&mut self, whole: &[f32], gone: usize, speech: u64, last: bool) -> Option<Sentence> {
        let (lone, began) = (self.lone.as_mut()?, Instant::now());
        // (What the talk itself no longer keeps.)
        self.from += lone.forget(gone.saturating_sub(self.from));
        let new = &whole[(self.to - gone).min(whole.len())..];
        // (The first time the net gets to know him: that says nothing of how fast the processor is.)
        let first = self.to == self.from;
        self.to += new.len();
        if let Err(e) = lone.hear(new) {
            tracing::warn!("[EAR] Sir's voice alone: {e}");
            (self.lone, self.slow) = (None, Some(Instant::now()));
            return None;
        }
        let long = Duration::from_millis((new.len() / MS) as u64);
        self.idle += long;
        if !first {
            (self.sound, self.took) = (self.sound + long, self.took + began.elapsed());
        }
        let voice = lone.voice();
        // (On a processor that cannot follow he would hear it all too late.)
        if self.sound > Duration::from_secs(12) && self.took > self.sound.mul_f32(0.8) {
            tracing::info!("[EAR] Hearing Sir's voice alone takes this processor too long ({:?} for {:?}): not for now", self.took, self.sound);
            (self.lone, self.slow, self.sound, self.took) = (None, Some(Instant::now()), Duration::ZERO, Duration::ZERO);
            return None;
        }
        self.told = self.told.max(self.from);
        let said = crate::loud_room::sentence_from(&voice, &whole[(self.from - gone).min(whole.len())..], self.told - self.from);
        if said.is_some_and(|(from, to, _)| to - from > TOO_LONG) {
            (self.lone, self.asked) = (None, self.to);
            return None;
        }
        self.open = said.map(|(from, to, over)| self.from + if over { to } else { from });
        let said = said.filter(|(.., over)| *over || last).map(|(from, to, _)| {
            let wide = from.saturating_sub(1000 * MS).max((self.told - self.from).min(from))..(to + 600 * MS).min(voice.len());
            let (lead, begin) = (from - wide.start, self.from.saturating_sub(gone));
            let raw = whole.get(begin + wide.start..(begin + wide.end).min(whole.len())).unwrap_or_default().to_vec();
            Sentence { pcm: voice[from..to].to_vec(), wide: voice[wide].to_vec(), raw, lead, from: self.from + from, to: self.from + to, speech, last }
        });
        if let Some(said) = &said {
            self.told = said.to;
        }
        self.from += lone.forget(voice.len().saturating_sub(KEPT));
        said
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
        Look::Order(Called { order: "stop".into(), before: String::new(), rest: String::new(), more: false, settled: true, front: false, plain: true, behind: false })
    }

    /// The speech is handed over as the ears do it, every 300 ms: when the next moment comes.
    fn next(talk: &mut Talk, speech: u64, pcm: &[f32]) -> Option<(usize, Moment)> {
        (4_800..=pcm.len()).step_by(4_800).find_map(|to| talk.goes_on(speech, &pcm[..to]).map(|moment| (to, moment)))
    }

    fn talk(speech: u64) -> Talk {
        let mut talk = Talk::default();
        talk.begins(speech, true, false, false);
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
    fn a_sentence_heard_by_itself_is_carried_out_once() {
        let pcm = speech(&[TALK, TALK, CALL, TALK, TALK, TALK, TALK, TALK]);
        let (from, to) = (speech(&[TALK, TALK]).len(), speech(&[TALK, TALK, CALL]).len());
        let said = |last: bool| Sentence { pcm: Vec::new(), wide: Vec::new(), raw: Vec::new(), lead: 0, from, to, speech: 1, last };
        let mut talk = talk(1);
        let (_, moment) = next(&mut talk, 1, &pcm).expect("he was called");
        // It is his sentence now, and nobody looks at pieces of it any more.
        assert!(talk.carried(&said(false)) && !talk.carried(&said(false)));
        assert!(!talk.looked(&moment, &stop()) && next(&mut talk, 1, &pcm).is_none_or(|(_, moment)| moment.at > to));
        talk.ends(1, &pcm);
        // Of the speech only what came after it is still to be heard.
        let since = talk.settles(1, 1).expect("something was carried out");
        assert!(since.abs_diff(pcm.len() - to) <= PAST, "{since} of {}", pcm.len() - to);
        // Its last sentence comes before the whole of it. After that whoever hears the whole decides, also when somebody else
        // goes on and he listens back.
        let mut talk = super::tests::talk(1);
        talk.ends(1, &pcm);
        assert!(talk.carried(&said(true)));
        let mut talk = super::tests::talk(1);
        talk.ends(1, &pcm);
        talk.settles(1, 1);
        assert!(!talk.carried(&said(false)) && !talk.carried(&said(true)));
        talk.begins(2, true, false, false);
        assert!(!talk.carried(&Sentence { speech: 2, ..said(false) }));
        assert!(talk.carried(&Sentence { speech: 2, from: pcm.len(), to: pcm.len() + 2000 * MS, ..said(false) }));
        // Two orders with a breath between them are two.
        let mut talk = super::tests::talk(1);
        assert!(talk.carried(&said(false)) && talk.carried(&Sentence { from: to, to: to + 1500 * MS, ..said(false) }));
        // An order one of the looks has found stays the one.
        let mut talk = super::tests::talk(1);
        let (_, moment) = next(&mut talk, 1, &pcm).expect("he was called");
        assert!(talk.looked(&moment, &stop()) && !talk.carried(&said(false)));
    }

    #[test]
    fn a_late_ear_knows_the_speech_his_name_was_said_in() {
        let late = || {
            // Nobody listens while the first two speeches go on: a look at something else takes that long.
            let mut talk = talk(1);
            talk.ends(1, &speech(&[TALK, CALL]));
            talk.begins(2, true, false, false);
            talk.ends(2, &speech(&[TALK]));
            talk.begins(3, true, false, false);
            next(&mut talk, 3, &speech(&[TALK, TALK, TALK])).expect("he was called in the first");
            talk
        };
        let mut talk = late();
        assert!(talk.open(2, 3).is_none(), "it was in neither of these");
        let open = talk.open(1, 1).expect("it is of the first");
        // While that one is still being heard as a whole a look finds the order: it is carried out once.
        let since = talk.settles(1, 1);
        assert!(since.is_none() && !talk.found_since(1, 1, since));
        assert!(talk.judged(&open, true) && !talk.judged(&open, true));
        assert!(talk.found_since(1, 1, since) && !talk.found_since(2, 2, None));
        let since = talk.settles(1, 1);
        assert!(since.is_some() && !talk.found_since(1, 1, since), "that one is known by now");
        // The other way round: whoever hears the whole is first.
        let mut talk = late();
        let open = talk.open(1, 1).expect("it is of the first");
        talk.settles(1, 1);
        talk.answers(1, 1);
        assert!(!talk.judged(&open, true) && talk.open(1, 1).is_none());
    }

    #[test]
    fn an_order_is_found_once_by_whoever_hears_it_first() {
        let pcm = speech(&[TALK, TALK, CALL, TALK]);
        let (from, to) = (speech(&[TALK, TALK]).len(), speech(&[TALK, TALK, CALL]).len());
        let said = |from: usize, to: usize| Sentence { pcm: Vec::new(), wide: Vec::new(), raw: Vec::new(), lead: 0, from, to, speech: 2, last: false };
        let over = || {
            let mut talk = talk(1);
            talk.ends(1, &pcm);
            assert!(!talk.begins(2, true, false, false), "it is one talk");
            talk
        };
        // Found by itself while the next speech goes on already: of its own speech only what followed it is still to be heard, and an
        // ear that hears that one anew finds nothing there.
        let mut talk = over();
        assert!(talk.carried(&said(from, to)) && talk.open(1, 1).is_none());
        assert!(talk.settles(1, 1).is_some_and(|since| since.abs_diff(pcm.len() - to) <= PAST));
        // It went on into the next speech: nothing is left of the first.
        let mut talk = over();
        assert!(talk.carried(&said(from, pcm.len() + 1500 * MS)));
        assert_eq!(talk.settles(1, 1), Some(0));
        // Carried out by whoever heard the whole: it is not found by itself afterwards, the next one is.
        let mut talk = over();
        talk.answers(1, 1);
        assert!(!talk.carried(&said(from, to)) && talk.carried(&said(pcm.len() + 500 * MS, pcm.len() + 2000 * MS)));
    }

    #[test]
    fn whose_order_it_is_its_own_sound_tells() {
        let all = |sign: f32| (0..8_000).flat_map(|ms| [sign * ms as f32; MS]).collect::<Vec<f32>>();
        let mut said = Sentence { pcm: all(-1.0)[1_000 * MS..7_000 * MS].to_vec(), wide: all(-1.0), raw: all(1.0), lead: 1_000 * MS, from: 0, to: 0, speech: 1, last: true };
        let ends = |clip: &[f32]| (clip[0] as i32, clip[clip.len() - 1] as i32);
        // All of it is his.
        let words = "Jay, set a timer for ten minutes.";
        let (raw, alone) = said.sound_of(words, words, false);
        assert_eq!((ends(&raw), ends(&alone)), ((1_000, 6_999), (-1_000, -6_999)));
        // Somebody spoke before him, in the wider clip; or behind him.
        let words = "We went to the other side once. There is a small path. Jay, set a timer for ten minutes.";
        let (raw, alone) = said.sound_of("JAI, set a timer for ten minutes.", words, true);
        assert!(ends(&raw).1 == 7_999 && ends(&alone).1 == -7_999 && (3_000..5_000).contains(&ends(&raw).0), "{:?}", ends(&raw));
        // It was somebody else who gave it: in Sir's voice alone nothing is heard there, though he spoke before it.
        said.wide[4_500 * MS..].fill(0.0);
        assert!(said.sound_of("JAI, set a timer for ten minutes.", words, true).1.is_empty());
        let (raw, _) = said.sound_of("JAI, what day is it?", "Jay, what day is it? We went to the other side once. There is a small path.", false);
        assert!(ends(&raw).0 == 1_000 && (3_000..4_500).contains(&ends(&raw).1), "{:?}", ends(&raw));
    }

    #[test]
    fn his_own_voice_from_the_speakers_calls_nobody() {
        let pcm = speech(&[TALK, CALL, TALK, TALK]);
        let mut talk = Talk::default();
        talk.begins(1, true, true, true);
        // The ear for Sir's voice alone listens, the other one does not, now or when the talk goes on.
        assert!(talk.listens(1) && next(&mut talk, 1, &pcm).is_none());
        talk.ends(1, &pcm);
        assert!(talk.open(1, 1).is_none() && talk.before == pcm);
        talk.begins(2, true, false, false);
        assert!(next(&mut talk, 2, &speech(&[TALK, TALK, TALK])).is_none());
    }

    #[test]
    fn his_own_ear_goes_first_over_the_end_of_a_speech() {
        let mut talk = talk(1);
        talk.ends(1, &vec![0.0; 3000 * MS]);
        let talk = Mutex::new(talk);
        let ear = |to: usize, open: Option<usize>| LoneEar { lone: Some(crate::loud_room::Lone::that_heard(&[])), talk: 1, to: to * MS, open: open.map(|at| at * MS), ..LoneEar::default() };
        assert!(!ear(3500, None).past(&talk, 1) && ear(3700, None).past(&talk, 1), "a breath of his is no end");
        assert!(!ear(4000, Some(2900)).past(&talk, 1) && ear(4000, Some(3200)).past(&talk, 1), "a sentence that began in it goes on");
        assert!(LoneEar::default().past(&talk, 1) && LoneEar { talk: 7, ..ear(0, None) }.past(&talk, 1), "it does not listen to this talk");
    }

    #[test]
    fn a_moment_is_heard_in_his_voice_alone_where_he_speaks() {
        let pcm = speech(&[TALK, TALK, CALL, TALK, TALK, TALK, TALK, TALK]);
        let talk = Mutex::new(talk(1));
        let moment = || next(&mut super::tests::talk(1), 1, &pcm).expect("he was called").1;
        let (all, from) = (moment(), moment().at - 2 * moment().name / 3);
        let ear = |voice: Vec<f32>, talk: u64| LoneEar { to: from + voice.len(), lone: Some(crate::loud_room::Lone::that_heard(&voice)), talk, from, ..Default::default() };
        let start = all.at - all.name;
        // What it has not listened to stays as it was.
        let made = ear(vec![0.25; 160_000], 1).alone(&talk, moment()).pcm;
        assert!(made.len() == all.pcm.len() && made[..from - start] == all.pcm[..from - start] && made[from - start..].iter().all(|x| (x - 0.25).abs() < 1e-4));
        // A friend's call stays too, and so does one in another talk.
        assert!(ear(vec![0.0; 160_000], 1).alone(&talk, moment()).pcm == all.pcm && ear(vec![0.25; 160_000], 7).alone(&talk, moment()).pcm == all.pcm);
    }

    /// An order found in the words of a long talk is told by the voice around his name there, and by none beside it.
    #[test]
    fn an_orders_sound_is_cut_out_of_the_talk() {
        let mut talk = Talk::default();
        talk.begins(1, true, false, false);
        talk.ends(1, &vec![0.1; 20_000 * MS]);
        let place = |at: usize| Place { at: at * MS, score: SURE, speech: 1, front: false, looks: 0, state: State::Passed };
        talk.places = vec![place(14_000), place(18_500)];
        let near = |share: f32| talk.call(1, 1, share).map(|moment| moment.at / MS);
        assert_eq!((near(0.7), near(1.0), near(0.0)), (Some(14_000), Some(18_500), None));
        assert!(talk.call(2, 2, 0.5).is_none(), "nothing of that speech is known");
        // What hardly sounded like his name is not where he was called, with a sure one beside it.
        talk.places.extend([Place { score: 0.0, ..place(16_900) }, Place { state: State::Open, ..place(14_200) }]);
        assert_eq!([0.78, 0.85].map(|share| talk.call(1, 1, share).map(|moment| moment.at / MS)), [Some(14_200), Some(16_900)]);
        talk.places.truncate(2);
        // The words behind an order that was carried out are told by nothing in front of it, nor by that order itself.
        talk.places[0].state = State::Done;
        let near = |share: f32| talk.call(1, 1, share).map(|moment| moment.at / MS);
        assert_eq!((near(0.7), near(0.0)), (Some(18_500), None));
        // Ten letters behind his name, or in front of it: some seven tenths of a second, and his name.
        let mut moment = Moment { at: 0, pcm: (0..6_000 * MS).map(|i| i as f32).collect(), name: 3_000 * MS, raw: None, front: false, last: false, over: true, sure: true };
        let of = |behind: bool| { let (call, _) = moment.call("pause that", behind); (call[0] as usize / MS, *call.last().unwrap() as usize / MS) };
        assert_eq!((of(false), of(true)), ((2_500, 4_099), (1_800, 3_399)));
        // (In his voice alone it is given as it sounded, too.)
        moment.raw = Some(moment.pcm.iter().map(|x| -x).collect());
        let (raw, alone) = moment.call("pause that", false);
        assert!(alone.is_some_and(|alone| alone.len() == raw.len() && alone[0] == -raw[0]));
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
        talk.begins(2, true, false, false);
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
        talk.begins(3, true, false, false);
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
                talk.begins(one, true, false, false);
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
        let moment = |over, sure| Moment { at: 0, pcm: Vec::new(), name: 0, raw: None, front: true, last: false, over, sure };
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
            talk.begins(new, true, false, false);
            talk.ends(new, &other);
        }
        let open = talk.open(1, 1).expect("it is still open");
        talk.judged(&open, false);
        talk.over(1);
        assert!(talk.settles(2, 3).is_none());
        talk.over(3);
        talk.ended = Some(Instant::now() - 2 * ONE_TALK);
        talk.begins(4, true, false, false);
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
        ear.begins(2, false, true, false);
        assert!(next(&mut ear, 2, &call).is_none());
        ear.ends(2, &call);
        ear.begins(3, true, false, false);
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
        let moment = |front, last, over| Moment { at: 0, pcm: Vec::new(), name: 0, raw: None, front, last, over, sure: true };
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
            assert_eq!(told(moment(false, false, false).judge(words, &m, true)), now, "{words}");
            assert_eq!(told(moment(false, true, false).judge(words, &m, true)), at_last, "{words}, at last");
        }
        // His name came first: while the talk goes on only what plainly is not for him ends it.
        for (words, now) in [
            ("Jay, pause. Und dann hab ich ihm gesagt", "pause"),
            ("Jay, pause. He said", "Waits"),
            ("Jay, stop the music. Why is the sky so blue today", "Waits"),
        ] {
            assert_eq!(told(moment(true, true, false).judge(words, &m, true)), now, "{words}");
        }
        assert_eq!(told(moment(true, true, true).judge("Jay, pause. He said", &m, true)), "pause", "over");
        // In front of his name it is one as well, once all of the clip was heard and nothing goes on behind it.
        for (words, whole, last, now) in [
            ("He might come. Next song, Jay.", true, false, "Waits"), ("He might come. Next song, Jay.", true, true, "Next song"), ("He might come. Next song, Jay. We could", true, false, "Next song"),
            ("Next song, Jay.", false, true, "Named"), ("don't play the next song, Jay.", true, true, "Named"),
        ] {
            assert_eq!(told(moment(false, last, false).judge(words, &m, whole)), now, "{words}");
        }
        // A time in front of his name is the order's, unless more was said around it.
        for (words, timed) in [("In ten minutes, Jay, pause the music", true), ("see you at eight, Jay, pause the music", false), ("at eight, Jay, pause. We could go to the", false)] {
            assert_eq!(matches!(moment(false, true, false).judge(words, &m, true), Look::Timed(_)), timed, "{words}");
        }
    }
}
