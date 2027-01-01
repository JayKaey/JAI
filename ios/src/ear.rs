//! The phone's ear: cuts what the microphone hears into sentences, and into what may be claps or a knock. Only those go to
//! J.A.I., who finds out whether one was for him. (As his page does it in a browser: `sentence`, `sharp` and `earOn` in
//! assets/satellite.html. What is changed here is changed there.)

use std::collections::VecDeque;

/// What his recogniser hears with.
pub const RATE: f64 = 16_000.0;
/// As much sound as is looked at in one go (samples of the microphone): a browser's piece, whose measures these are.
const PIECE: usize = 4096;
/// So long he is silent (ms) when what he has said so far is shown to J.A.I.: a whole order is carried out then, before the
/// pause that ends a sentence is over.
const RESTS: f32 = 420.0;
/// A phone's microphone with nothing done to it is a soft one.
const SOFT: f32 = 4.0;

/// Sorted, smallest first.
fn by_size(of: impl Iterator<Item = f32>) -> Vec<f32> {
    let mut all: Vec<f32> = of.collect();
    all.sort_by(f32::total_cmp);
    all
}

/// When a sentence is over, told by how loud each piece of sound is, also where music plays or others talk: the room is as
/// loud as the quietest fifth of the last seconds, he as the loudest of it, and silence is what lies nearer to the room.
pub struct Sentence {
    pause: f32,
    last: VecDeque<f32>,
    heard: f32,
    still: f32,
    all: f32,
}

impl Sentence {
    pub fn new(pause: f32, room: Vec<f32>) -> Self {
        Self { pause, last: room.into(), heard: 0.0, still: 0.0, all: 0.0 }
    }

    /// A piece of `ms` that is so `loud`: whether the sentence is over.
    pub fn tells(&mut self, loud: f32, ms: f32) -> bool {
        self.last.push_back(loud);
        self.all += ms;
        if self.last.len() as f32 * ms > 6000.0 {
            self.last.pop_front();
        }
        let by = by_size(self.last.iter().copied());
        let room = by[((by.len() as f32 / 5.0 - 2.0) as isize).max(0) as usize].max(0.002);
        let him = by[(by.len() as f32 * 0.92) as usize];
        let speech = loud > (if him > room * 8.0 { room * 3.0 } else { room.powf(0.45) * him.powf(0.55) }).max(room * 1.25).max(0.008);
        // (The silence before he begins is none of it, nor are the louder beats of the music there.)
        if speech {
            self.still = if self.heard > 250.0 { (self.still - 3.0 * ms).max(0.0) } else { 0.0 };
            self.heard += ms;
        } else {
            self.still += ms;
            if self.heard <= 250.0 {
                self.heard = (self.heard - ms).max(0.0);
            }
        }
        self.long() || self.still > if self.words() { self.pause } else { 7000.0 }
    }

    pub fn words(&self) -> bool {
        self.heard > 250.0
    }

    /// He has just fallen silent after some words, and perhaps he is done: told once in each pause.
    fn rests(&mut self, ms: f32) -> bool {
        self.words() && !self.long() && self.still >= RESTS && self.still - ms < RESTS
    }

    fn long(&self) -> bool {
        self.all > 15_000.0
    }
}

/// Something sharp over the quiet that is no talk: claps, a snap of the fingers, a knock. Told once nothing more follows, as
/// the milliseconds of sound that hold it; what it was, the PC finds out.
#[derive(Default)]
struct Sharp {
    floor: f32,
    prev: f32,
    now: f64,
    peak: f32,
    loud: f64,
    hits: Vec<f64>,
    told: Vec<f64>,
}

impl Sharp {
    /// `awaited`: 1 for two claps or a knock, 2 for a single sound too.
    fn hears(&mut self, piece: &[f32], ms: f64, awaited: u8) -> f64 {
        let n = (ms / 8.0).round() as usize;
        for i in 0..n {
            let part = &piece[i * piece.len() / n..(i + 1) * piece.len() / n];
            let p = part.iter().map(|x| x * x).sum::<f32>() / part.len().max(1) as f32;
            let step = ms / n as f64;
            self.now += step;
            let over = self.floor > 0.0 && p > (self.floor * 10.0).max(3e-6);
            if over && p > self.prev * 4.0 && self.hits.last().is_none_or(|last| self.now - last >= 80.0) {
                self.hits.push(self.now);
                if self.hits.len() > 8 {
                    self.hits.remove(2);
                }
            }
            if !self.hits.is_empty() {
                self.peak = self.peak.max(p);
                if p > self.peak * 0.03 {
                    self.loud += step;
                }
            }
            // (It follows the room, not the clap: up by a hundredth at a time.)
            self.floor = if self.floor == 0.0 { p } else if p < self.floor { self.floor + (p - self.floor) * 0.05 } else { self.floor * 1.01 };
            self.prev = p;
        }
        let Some(&first) = self.hits.first() else { return 0.0 };
        let wait = self.hits.get(1).map_or(960.0, |second| ((second - first) * 1.6).clamp(350.0, 900.0) + 60.0);
        if self.now - self.hits[self.hits.len() - 1] < wait {
            return 0.0;
        }
        let fits = self.hits.len() < 8 && self.hits.len() > usize::from(awaited < 2) && self.loud < (self.now - first) * 0.5;
        self.hits.clear();
        (self.peak, self.loud) = (0.0, 0.0);
        let now = self.now;
        self.told.retain(|at| now - at < 60_000.0);
        if !fits || self.told.len() > 11 {
            return 0.0;
        }
        self.told.push(now);
        (now - first + 1200.0).min(5000.0)
    }
}

/// To 16 kHz, 16 bit. (`gain`: for a soft microphone.)
fn hearing(from: &[f32], rate: f64, gain: f32) -> Vec<i16> {
    let step = rate / RATE;
    (0..(from.len() as f64 / step) as usize)
        .map(|i| {
            let a = (i as f64 * step) as usize;
            let b = (((i + 1) as f64 * step) as usize).max(a + 1).min(from.len());
            let all: f32 = from[a..b].iter().sum();
            (all / (b - a) as f32 * 32767.0 * gain).round().clamp(-32768.0, 32767.0) as i16
        })
        .collect()
}

struct Piece {
    sound: Vec<f32>,
    loud: f32,
    top: f32,
}

/// These pieces as he hears them.
fn clip(of: &[Piece], rate: f64) -> Vec<i16> {
    let top = of.iter().fold(0.01, |top: f32, p| top.max(p.top));
    let all: Vec<f32> = of.iter().flat_map(|p| p.sound.iter().copied()).collect();
    hearing(&all, rate, (0.7 / top).min(4.0))
}

/// What he is to hear: a sentence, or a sound that is no word.
pub struct Heard {
    pub pcm: Vec<i16>,
    pub sound: bool,
    /// Which sentence it is.
    pub of: u64,
    /// It may go on (`RESTS`): the whole of it comes later under the same number, unless he is done with it (`Ear::done`).
    pub so_far: bool,
}

/// The ear that listens all the time.
pub struct Ear {
    rate: f64,
    ms: f32,
    waits: Vec<f32>,
    before: VecDeque<Piece>,
    said: Option<(Vec<Piece>, Sentence)>,
    /// The number of the sentence that is heard now, and how many pieces of it he was shown.
    of: u64,
    shown: usize,
    last: VecDeque<f32>,
    tape: VecDeque<Vec<f32>>,
    claps: Sharp,
    deaf: u8,
    /// The milliseconds of sound that came and were not nothing.
    pub got: f64,
}

impl Ear {
    pub fn new(rate: f64) -> Self {
        let ms = (PIECE as f64 / rate * 1000.0) as f32;
        Self { rate, ms, waits: Vec::new(), before: VecDeque::new(), said: None, of: 0, shown: 0, last: VecDeque::new(), tape: VecDeque::new(), claps: Sharp::default(), deaf: 0, got: 0.0 }
    }

    /// What the microphone gave. `quiet`: he speaks himself, or another key hears the same sentence. `awaited`: the sounds
    /// he waits for besides words (`Sharp::hears`; 0: none).
    pub fn hears(&mut self, sound: &[f32], quiet: bool, awaited: u8, mut each: impl FnMut(Heard)) {
        self.waits.extend_from_slice(sound);
        while self.waits.len() >= PIECE {
            let rest = self.waits.split_off(PIECE);
            let piece = std::mem::replace(&mut self.waits, rest);
            self.takes(piece, quiet, awaited, &mut each);
        }
    }

    /// Whether somebody talks just now.
    pub fn listens(&self) -> bool {
        self.said.is_some()
    }

    /// He has carried out what he was shown of this sentence: what follows is another one.
    pub fn done(&mut self, of: u64) {
        if of != self.of {
            return;
        }
        let Some((mut pieces, _)) = self.said.take() else { return };
        let rest = pieces.split_off(self.shown.min(pieces.len()));
        self.before = rest.into();
    }

    fn goes(&mut self, pieces: Vec<Piece>) {
        (self.of, self.shown) = (self.of + 1, 0);
        let room: Vec<f32> = self.last.iter().take(self.last.len().saturating_sub(pieces.len())).copied().collect();
        let mut over = Sentence::new(900.0, room[room.len().saturating_sub(60)..].to_vec());
        let _ = pieces.iter().any(|p| over.tells(p.loud, self.ms));
        self.said = Some((pieces, over));
    }

    fn takes(&mut self, x: Vec<f32>, quiet: bool, awaited: u8, each: &mut impl FnMut(Heard)) {
        let top = x.iter().fold(0.0, |top: f32, v| top.max(v.abs()));
        if top > 0.0 {
            self.got += f64::from(self.ms);
        }
        if quiet {
            self.deaf = 4;
        }
        if self.deaf > 0 {
            self.deaf -= 1;
            self.before.clear();
            self.tape.clear();
            self.said = None;
            self.claps = Sharp::default();
            return;
        }
        if awaited > 0 {
            self.tape.push_back(x.clone());
            if self.tape.len() > 64 {
                self.tape.pop_front();
            }
            let sound = self.claps.hears(&x, f64::from(self.ms), awaited);
            if sound > 0.0 {
                let pieces = (sound / f64::from(self.ms)).ceil() as usize;
                let all: Vec<f32> = self.tape.iter().skip(self.tape.len().saturating_sub(pieces)).flatten().copied().collect();
                each(Heard { pcm: hearing(&all, self.rate, 1.0), sound: true, of: 0, so_far: false });
            }
        }
        let loud = (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt() * SOFT;
        let room = if self.last.is_empty() { 0.002 } else { by_size(self.last.iter().copied())[self.last.len() / 3] };
        self.last.push_back(loud);
        if self.last.len() as f32 * self.ms > 12_000.0 {
            self.last.pop_front();
        }
        let piece = Piece { sound: x, loud, top };
        let Some((said, over)) = self.said.as_mut() else {
            self.before.push_back(piece);
            if self.before.len() > 14 {
                self.before.pop_front();
            }
            // (It begins where something stands out of the room: three times as loud where it is quiet, a third louder where
            // music plays.)
            if loud > (room * 3.0).min(0.005 + room * 1.3).max(0.006) {
                let before = std::mem::take(&mut self.before).into();
                self.goes(before);
            }
            return;
        };
        said.push(piece);
        let (ends, of) = (over.tells(loud, self.ms), self.of);
        if !ends {
            if over.rests(self.ms) {
                self.shown = said.len();
                each(Heard { pcm: clip(said, self.rate), sound: false, of, so_far: true });
            }
            return;
        }
        let (words, long) = (over.words(), over.long());
        let Some((mut whole, _)) = self.said.take() else { return };
        // (Talk that does not end is cut at its quietest place of late, and goes on from there: an order is not cut in two.)
        if long {
            let from = whole.len().saturating_sub((5000.0 / self.ms).round() as usize).max(1);
            let at = (from..whole.len()).fold(from, |at, i| if whole[i].loud < whole[at].loud { i } else { at });
            let rest = whole.split_off(at);
            self.goes(rest);
        }
        if words {
            each(Heard { pcm: clip(&whole, self.rate), sound: false, of, so_far: false });
        }
    }
}

/// The key he talks at: everything until he lets go, or until his sentence is over (`open`).
pub struct Talk {
    rate: f64,
    all: Vec<f32>,
    done: usize,
    over: Sentence,
}

impl Talk {
    pub fn new() -> Self {
        Self { rate: 48_000.0, all: Vec::new(), done: 0, over: Sentence::new(1300.0, Vec::new()) }
    }

    /// How loud he is, whether the sentence is over, and what of it he may be shown now (as `Heard::so_far`).
    pub fn hears(&mut self, sound: &[f32], rate: f64) -> (f32, bool, Option<Vec<i16>>) {
        self.rate = rate;
        self.all.extend_from_slice(sound);
        let (mut loud, mut ends, mut rests) = (0.0, false, false);
        while self.all.len() - self.done >= PIECE {
            let piece = &self.all[self.done..self.done + PIECE];
            loud = (piece.iter().map(|v| v * v).sum::<f32>() / PIECE as f32).sqrt() * SOFT;
            self.done += PIECE;
            let ms = (PIECE as f64 / self.rate * 1000.0) as f32;
            ends |= self.over.tells(loud, ms);
            rests |= self.over.rests(ms);
        }
        (loud, ends || self.all.len() as f64 > self.rate * 60.0, rests.then(|| self.so_far()))
    }

    /// Whether he said anything.
    pub fn words(&self) -> bool {
        self.over.words()
    }

    fn so_far(&self) -> Vec<i16> {
        let top = self.all.iter().fold(0.01, |top: f32, v| top.max(v.abs()));
        hearing(&self.all, self.rate, (0.7 / top).min(4.0))
    }

    pub fn end(self) -> Vec<i16> {
        self.so_far()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: f64 = 48_000.0;

    /// Some hum of a room, and where it says so a voice: a tone that swells and falls as syllables do.
    fn sound(seconds: f64, room: f32, says: &[(f64, f64)]) -> Vec<f32> {
        let mut noise = 1u32;
        (0..(seconds * AT) as usize)
            .map(|i| {
                noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let (t, hum) = (i as f64 / AT, (noise >> 16) as f32 / 32_768.0 - 1.0);
                let voice = says.iter().any(|(from, to)| t >= *from && t < *to) as u8 as f32;
                hum * room + voice * 0.05 * (t * 2.0 * std::f64::consts::PI * 180.0).sin() as f32 * (0.6 + 0.4 * (t * 2.0 * std::f64::consts::PI * 4.0).sin() as f32)
            })
            .collect()
    }

    fn cuts(all: &[f32], quiet: impl Fn(f64) -> bool, awaited: u8) -> Vec<(f64, bool, f64)> {
        let (mut ear, mut out) = (Ear::new(AT), Vec::new());
        for (n, piece) in all.chunks(1024).enumerate() {
            let now = (n * 1024) as f64 / AT;
            ear.hears(piece, quiet(now), awaited, |heard| if !heard.so_far { out.push((now, heard.sound, heard.pcm.len() as f64 / RATE)) });
        }
        out
    }

    #[test]
    fn a_sentence_is_cut_out_soon_after_its_end() {
        let all = sound(9.0, 0.001, &[(3.0, 5.0)]);
        let got = cuts(&all, |_| false, 0);
        assert_eq!(got.len(), 1, "{got:?}");
        let (at, clap, long) = got[0];
        assert!(!clap && (5.8..6.4).contains(&at) && (2.9..4.6).contains(&long), "{got:?}");
        // While he speaks himself, nothing of it counts.
        assert!(cuts(&all, |now| (2.5..5.5).contains(&now), 0).is_empty());
        assert!(cuts(&sound(9.0, 0.001, &[]), |_| false, 0).is_empty(), "a quiet room is no sentence");
    }

    #[test]
    fn two_claps_are_a_sound_and_no_sentence() {
        let mut all = sound(8.0, 0.0005, &[]);
        for at in [3.0, 3.4] {
            for i in 0..700 {
                all[(at * AT) as usize + i] += 0.6 * (-(i as f32) / 120.0).exp() * if i % 7 < 3 { 1.0 } else { -1.0 };
            }
        }
        let got = cuts(&all, |_| false, 1);
        assert!(got.iter().filter(|(_, sound, _)| *sound).count() == 1, "{got:?}");
        assert!(cuts(&all, |_| false, 0).iter().all(|(_, sound, _)| !sound), "nobody waits for claps");
    }

    #[test]
    fn talk_that_does_not_end_is_handed_on_in_parts() {
        let got = cuts(&sound(40.0, 0.001, &[(2.0, 38.0)]), |_| false, 0);
        let all: f64 = got.iter().map(|(_, _, long)| long).sum();
        assert!(got.len() >= 3 && got.iter().all(|(_, _, long)| *long < 17.0) && (34.0..40.0).contains(&all), "{got:?}");
    }

    /// What he has said so far is shown in the pause, long before the sentence counts as over; and where that was a whole order,
    /// what he says next is a sentence of its own.
    #[test]
    fn in_a_pause_he_is_shown_what_was_said() {
        let all = sound(9.0, 0.001, &[(2.0, 3.5), (4.2, 5.5)]);
        for carried_out in [false, true] {
            let (mut ear, mut out) = (Ear::new(AT), Vec::new());
            for (n, piece) in all.chunks(1024).enumerate() {
                let (now, mut done) = ((n * 1024) as f64 / AT, None);
                ear.hears(piece, false, 0, |heard| {
                    out.push((now, heard.of, heard.so_far, heard.pcm.len() as f64 / RATE));
                    done = (heard.so_far && carried_out).then_some(heard.of);
                });
                if let Some(of) = done {
                    ear.done(of);
                }
            }
            assert!(out[0].2 && (3.8..4.15).contains(&out[0].0), "{out:?}");
            let whole: Vec<_> = out.iter().filter(|h| !h.2).collect();
            if carried_out {
                assert!(out[1].1 != out[0].1 && out[1].2 && out[1].3 < 2.9 && whole.is_empty(), "{out:?}");
            } else {
                assert!(whole.len() == 1 && whole[0].1 == out[0].1 && whole[0].3 > 4.0, "{out:?}");
            }
        }
    }

    #[test]
    fn the_talk_key_hears_when_he_is_done() {
        let all = sound(8.0, 0.001, &[(1.0, 3.0)]);
        let (mut talk, mut over) = (Talk::new(), None);
        for (n, piece) in all.chunks(1024).enumerate() {
            if talk.hears(piece, AT).1 && over.is_none() {
                over = Some((n * 1024) as f64 / AT);
            }
        }
        assert!(over.is_some_and(|at| (4.1..4.8).contains(&at)) && talk.words(), "{over:?}");
        assert_eq!(talk.end().len(), 8 * 16_000);
    }
}
