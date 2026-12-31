//! The microphones he hears only aside. He listens to one of the PC's microphones, and that used to be the same one until it
//! went silent. In a loud room, or in another corner of it, Sir may stand out much better at another. So the others are
//! listened to as well, with as little work as that takes, and when somebody speaks whom his own microphone hears badly or
//! not at all, he goes on with the one that hears him well: with all it has heard of the sentence so far.

use crate::vad::{FrameContext, SileroVad, VadEvent, VadMachine, VadParams, VoiceBand, FRAME};
use std::collections::VecDeque;
use std::path::PathBuf;

/// So long (frames) somebody has spoken before he compares: a quarter of a second.
pub const AFTER: u32 = 8;
/// A voice that stands this far over the room (dB) is heard well: he stays where he is.
const WELL: f32 = 15.0;
/// So much further it must stand over the other microphone's room.
const BETTER: f32 = 6.0;

/// How far a voice stands over the room, over its last quarter of a second.
#[derive(Default, Clone, Copy)]
pub struct Stands {
    pub over: f32,
    /// Frames since it began to speak.
    pub frames: u32,
    /// The others were compared with it: once in a sentence.
    compared: bool,
}

impl Stands {
    /// One frame at a microphone: somebody speaks there (`speaks`), this loud, over this room.
    pub fn hears(&mut self, speaks: bool, voice: bool, rms: f32, floor: f32) {
        if !speaks {
            *self = Self::default();
            return;
        }
        self.frames += 1;
        if voice {
            let now = 20.0 * (rms / floor.max(1e-5)).max(1e-3).log10();
            self.over = if self.over == 0.0 { now } else { self.over + (now - self.over) * 0.2 };
        }
    }
}

/// Which of the others he had better go on with, now that somebody speaks. `here`: how he stands at his own microphone.
pub fn better(here: &mut Stands, others: impl Iterator<Item = (usize, Stands)>) -> Option<usize> {
    let due = |s: &Stands| s.frames >= AFTER;
    if here.frames > 0 && (!due(here) || std::mem::replace(&mut here.compared, true) || here.over >= WELL) {
        return None;
    }
    // (The sentence must be whole there: it began no later than here.)
    let fits = |(_, s): &(usize, Stands)| due(s) && s.frames + 3 >= here.frames && s.over >= if here.frames > 0 { here.over + BETTER } else { BETTER };
    others.filter(fits).max_by(|(_, a), (_, b)| a.over.total_cmp(&b.over)).map(|(i, _)| i)
}

/// A room is loud from here on (the level of its quietest tenth over six seconds), and quiet again from there on.
const LOUD: f32 = 0.008;
const QUIET: f32 = 0.004;
const SIX_SECONDS: usize = 188;

/// The ear for speech of a loud room: it hears the sound without its music and noise. (Of music as loud as he is, every second
/// sentence of his was not taken for speech at all.)
struct Clearly {
    clear: crate::loud_room::Clear,
    silero: SileroVad,
    band: VoiceBand,
}

/// One of them.
pub struct Aside {
    pub pcm: Vec<f32>,
    band: VoiceBand,
    pub silero: Option<SileroVad>,
    pub machine: VadMachine,
    pub stands: Stands,
    /// How loud it was in the last six seconds, and the ear for a loud room while it is one.
    room: VecDeque<f32>,
    clearly: Option<Clearly>,
    model: PathBuf,
}

impl Aside {
    /// `model`: where the ear for speech lies.
    pub fn new(params: VadParams, silero: Option<SileroVad>, model: PathBuf) -> Self {
        Self { pcm: Vec::new(), band: VoiceBand::new(), silero, machine: VadMachine::new(params), stands: Stands::default(), room: VecDeque::new(), clearly: None, model }
    }

    /// Between two speeches: whether the room has become a loud or a quiet one.
    fn minds_the_room(&mut self, rms: f32) {
        self.room.push_back(rms);
        if self.room.len() <= SIX_SECONDS {
            return;
        }
        self.room.pop_front();
        if self.machine.in_utterance() || self.silero.is_none() || crate::loud_room::without("vad") {
            return;
        }
        let mut levels: Vec<f32> = self.room.iter().copied().collect();
        let (_, quietest, _) = levels.select_nth_unstable_by(SIX_SECONDS / 10, f32::total_cmp);
        if self.clearly.is_none() && *quietest > LOUD {
            self.clearly = SileroVad::load(&self.model).ok().map(|silero| Clearly { clear: crate::loud_room::Clear::of_the_ears(), silero, band: VoiceBand::new() });
            tracing::info!("[VAD] The room is loud ({:.0} dBFS and more): he listens without its music and noise", crate::dsp::to_dbfs(*quietest));
        } else if self.clearly.is_some() && *quietest < QUIET {
            self.clearly = None;
            tracing::info!("[VAD] The room is quiet again");
        }
    }

    /// How surely somebody speaks in this frame (None: nothing here can tell), and how loud. `spare`: what is no louder than the
    /// room is no work for the model.
    pub fn hears(&mut self, frame: &[f32], spare: bool) -> (Option<f32>, f32) {
        let rms = self.band.rms(frame);
        self.minds_the_room(rms);
        // (That comes a frame later.)
        if let Some(ear) = &mut self.clearly {
            if ear.clear.hear(frame).is_ok() {
                if ear.clear.out.len() < FRAME {
                    return (Some(0.0), 0.0);
                }
                let clear: Vec<f32> = ear.clear.out.drain(..FRAME).collect();
                return (Some(ear.silero.predict(&clear)), ear.band.rms(&clear));
            }
            self.clearly = None;
        }
        let quiet = spare && !self.machine.in_utterance() && rms < self.machine.start_gate() * 0.7;
        (self.silero.as_mut().map(|silero| if quiet { 0.0 } else { silero.predict(frame) }), rms)
    }

    /// Nothing is being said there any more.
    pub fn rests(&mut self) {
        self.machine.reset();
        self.stands = Stands::default();
    }

    /// Listens to what has come in. `off`: he speaks himself, or is not to listen.
    pub fn listen(&mut self, live: (f32, f32, f32, u32), off: bool) {
        self.machine.params.apply_live(live.0, live.1, live.2, live.3);
        let whole = self.pcm.len() / FRAME * FRAME;
        if off || self.silero.is_none() {
            self.pcm.drain(..whole);
            if self.stands.frames > 0 || self.machine.in_utterance() {
                self.rests();
            }
            return;
        }
        let pcm: Vec<f32> = self.pcm.drain(..whole).collect();
        for frame in pcm.chunks_exact(FRAME) {
            let (prob, rms) = self.hears(frame, true);
            let prob = prob.unwrap_or(0.0);
            if matches!(self.machine.process(frame, prob, rms, FrameContext::default()), Some(VadEvent::SpeechEnded { .. } | VadEvent::Discarded { .. })) {
                if let Some(silero) = &mut self.silero {
                    silero.reset();
                }
            }
            self.stands.hears(self.machine.in_utterance(), prob >= live.0, rms, self.machine.noise_floor());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn he_goes_where_sir_is_heard_better() {
        let s = |over: f32, frames: u32| Stands { over, frames, compared: false };
        let others = |list: &[Stands]| list.iter().copied().enumerate().map(|(i, s)| (i + 1, s)).collect::<Vec<_>>().into_iter();
        assert_eq!(better(&mut s(25.0, AFTER), others(&[s(40.0, AFTER)])), None, "he is heard well here");
        assert_eq!(better(&mut s(5.0, AFTER), others(&[s(9.0, AFTER), s(14.0, AFTER)])), Some(2));
        assert_eq!(better(&mut s(5.0, AFTER), others(&[s(9.0, AFTER)])), None, "hardly better there");
        assert_eq!(better(&mut s(5.0, AFTER), others(&[s(20.0, 3)])), None, "the beginning would be lost");
        assert_eq!(better(&mut s(0.0, 0), others(&[s(12.0, AFTER)])), Some(1), "here nobody is heard at all");
        assert_eq!(better(&mut s(0.0, 0), others(&[s(12.0, AFTER - 1)])), None, "not yet");
        // Two frames may come at once, so that the eighth is never the last one.
        let mut here = s(5.0, AFTER - 1);
        assert_eq!(better(&mut here, others(&[s(9.0, AFTER)])), None);
        here.frames += 2;
        assert_eq!(better(&mut here, others(&[s(9.0, AFTER + 2)])), None);
        here.frames += 2;
        assert_eq!(better(&mut here, others(&[s(20.0, 20)])), None, "once in a sentence");
    }
}
