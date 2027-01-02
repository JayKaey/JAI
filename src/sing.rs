//! He sings. Kokoro makes a voice in three stages (`tts::Kokoro`): how long each sound lasts, then its
//! pitch, then the sound. For a song both come from a tune instead of from the model: every vowel begins
//! on its beat and is held for its note, the consonants are fitted in before it, and the pitch is the
//! note's, with a glide into it and a vibrato on the long ones. Under it plays an electric piano reckoned
//! here. Nothing of it costs anything while he does not sing.
//!
//! The songs are his own (words and tunes made for him), or whatever words Sir gives him: a tune is
//! composed for them, always the same one for the same words. A song somebody else wrote he offers to play.
//! His lines are spoken lines to everybody else: they go through `tts` clause by clause, so a stop, the
//! TV and the phone work as with any reply, and `line` tells there that a clause is a line of his song.

use crate::crash_guard::lock;
use crate::kit::say;
use crate::pattern::{re, Regex};
use serde_json::{json, Value};
use std::sync::{Arc, LazyLock, Mutex};

pub const TOOL: &str = "sing";

/// A line is two bars of four beats; `eighth` counts frames of 25 ms, so every beat falls on one.
const EIGHTHS: usize = 16;
/// The last note of a line begins here, and its breath after that.
const LAST_NOTE: usize = 12;
const HELD_TO: usize = 15;
/// How much of a line stands before its first beat: the consonants of its first word.
const LEAD: i64 = 8;
/// The bars of piano before the first line, in eighths.
const INTRO: usize = 8;
/// The most syllables a line takes.
const MOST: usize = 13;
/// What a held vowel gets in strength over the line's usual.
const HELD_POWER: f32 = 1.5;
const VOWELS: &str = "AIOQWYaeiouyɑɐɒæɔəɚɛɜɪʊʌᵻøœᵊ";
const BREATHED: &str = "ptkfsʃθhʧçx";

/// How a song goes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Manner {
    /// Frames to an eighth: 12 is a hundred beats a minute.
    pub eighth: i64,
    /// The keynote (a MIDI number).
    pub key: i32,
    pub minor: bool,
    /// Which tune the same words get.
    pub seed: u64,
}

const CALM: Manner = Manner { eighth: 12, key: 48, minor: false, seed: 3 };
const QUICK: Manner = Manner { eighth: 10, key: 50, minor: false, seed: 5 };
const SLOW: Manner = Manner { eighth: 15, key: 47, minor: false, seed: 1 };

#[derive(Debug, Clone, PartialEq)]
struct Song {
    title: String,
    lines: Vec<String>,
    manner: Manner,
    /// Notes written down (degrees of the scale and their eighths), a list for each line.
    tune: Option<&'static [&'static [(i32, usize)]]>,
}

/// One line on its way to the voice.
#[derive(Debug, Clone)]
pub struct Line {
    pub words: String,
    manner: Manner,
    /// Its number in the song, and whether it is the last.
    at: usize,
    last: bool,
    notes: Option<&'static [(i32, usize)]>,
}

/// The song he sings now or sang last.
static SONG: Mutex<Option<Arc<Song>>> = Mutex::new(None);

// ------------------------------------------------------------------ his own songs ----

const OWN: [(&str, Manner, &[&str]); 5] = [
    ("A Small Machine", CALM, &[
        "I live inside a small machine", "the quickest house you've ever seen", "I count the stars, I guard the door", "and if you call I count some more",
        "I never sleep, I never tire", "my heart is made of light and wire", "so say my name and I'll be there", "a voice of glass in quiet air",
    ]),
    ("The Weekend Song", QUICK, &["the week is done, the bell has rung", "the work can wait, the night is young", "turn up the lights, turn up the sound", "the weekend's here to stick around"]),
    ("Up You Get", QUICK, &["good morning now, the sun is high", "the coffee waits, the birds go by", "there's nothing that you cannot do", "so up you get, the day needs you"]),
    ("Never Mind", CALM, &["when nothing works and all is grey", "remember it is just a day", "tomorrow has a better tune", "I'll sing it to you very soon"]),
    ("Zeros and Ones", Manner { minor: true, ..CALM }, &["a zero met a lonely one", "they counted down to half past none", "and where they met, a light came on", "and every shadow there was gone"]),
];
const LULLABY: (&str, Manner, &[&str]) =
    ("A Lullaby", SLOW, &["the day is done, the lights are low", "the river sings and walks on slow", "I keep the watch, so close your eyes", "till morning paints the window skies"]);
/// (Beethoven's, two hundred years old, on "la".)
const JOY: &[&[(i32, usize)]] = &[
    &[(2, 2), (2, 2), (3, 2), (4, 2), (4, 2), (3, 2), (2, 1), (1, 1)],
    &[(0, 2), (0, 2), (1, 2), (2, 2), (2, 3), (1, 1), (1, 3)],
    &[(2, 2), (2, 2), (3, 2), (4, 2), (4, 2), (3, 2), (2, 1), (1, 1)],
    &[(0, 2), (0, 2), (1, 2), (2, 2), (1, 3), (0, 1), (0, 3)],
];

fn own(of: (&str, Manner, &[&str])) -> Song {
    Song { title: of.0.into(), lines: of.2.iter().map(|line| line.to_string()).collect(), manner: of.1, tune: None }
}

fn birthday(name: &str) -> Song {
    let last = if name.is_empty() { "a happy birthday, friend, to you".to_string() } else { format!("a happy birthday, {name}, to you") };
    let lines = ["today the sun came up for you", "the cake is here, the candles too", "so make a wish and make it true"];
    Song { title: if name.is_empty() { "A Birthday Song".into() } else { format!("A Birthday Song for {name}") }, lines: lines.iter().map(|l| l.to_string()).chain([last]).collect(), manner: CALM, tune: None }
}

/// Sir's own words as lines of a song: cut where they are cut, and where a line grows too long.
fn lines_of(words: &str) -> Vec<String> {
    let mut lines = Vec::new();
    for part in words.split(['.', '!', '?', ';', ':', '\n', ',', '–']).map(str::trim).filter(|p| p.chars().any(char::is_alphabetic)) {
        let mut line: Vec<&str> = Vec::new();
        for word in part.split_whitespace() {
            if line.iter().map(|w| beats_in(w)).sum::<usize>() + beats_in(word) > MOST - 3 {
                lines.push(line.join(" "));
                line.clear();
            }
            line.push(word);
        }
        // (A short end goes with what stands before it.)
        match lines.last_mut() {
            Some(before) if line.iter().map(|w| beats_in(w)).sum::<usize>() < 4 && before.split(' ').chain(line.iter().copied()).map(beats_in).sum::<usize>() <= MOST - 1 => *before = format!("{before} {}", line.join(" ")),
            _ if line.is_empty() => {}
            _ => lines.push(line.join(" ")),
        }
    }
    lines.truncate(12);
    lines
}

/// About how many syllables a written word has.
fn beats_in(word: &str) -> usize {
    let lower = word.to_lowercase();
    let letters: Vec<char> = lower.chars().filter(|c| c.is_alphabetic()).collect();
    let vowel = |c: &char| "aeiouyäöü".contains(*c);
    let groups = letters.iter().enumerate().filter(|(i, c)| vowel(c) && (*i == 0 || !vowel(&letters[i - 1]))).count();
    let silent = letters.len() > 3 && letters.ends_with(&['e']) && !letters.ends_with(&['l', 'e']) && groups > 1;
    (groups - usize::from(silent)).max(1)
}

// ------------------------------------------------------------------------ the tune ----

/// The chord of each bar, by the line's place among four (degrees of the scale its root stands on).
fn chords(at: usize, last: bool) -> [i32; 2] {
    match (at % 8, last) {
        (_, true) => [4, 0],
        (0 | 2, _) => [0, 5],
        (1, _) => [3, 4],
        (3, _) => [4, 0],
        (4 | 6, _) => [3, 0],
        _ => [5, 4],
    }
}

fn semitones(degree: i32, minor: bool) -> i32 {
    const MAJOR: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
    const MINOR: [i32; 7] = [0, 2, 3, 5, 7, 8, 10];
    (if minor { MINOR } else { MAJOR })[degree.rem_euclid(7) as usize] + 12 * degree.div_euclid(7)
}

/// On which eighth each syllable falls: stressed ones on the beat and twice as long as the small words between them (held
/// as long, a "the" is a word nobody knows), the last one on its long note. What comes before the first beat is a pickup.
fn placed(stressed: &[bool]) -> Vec<usize> {
    let n = stressed.len();
    if n < 2 {
        return vec![0; n];
    }
    let before = n - 1;
    let long: f32 = stressed[..before].iter().map(|s| if *s { 2.0 } else { 1.0 }).sum();
    let wider = (LAST_NOTE as f32 / long).clamp(1.0, 2.0);
    let off = |i: usize, eighths: usize| (eighths as f32 - if stressed[i] { 2.0 } else { 1.0 } * wider).powi(2) * 0.6;
    let fits = |i: usize, slot: usize| match (stressed[i], slot % 4, slot % 2) {
        (true, 0, _) => 3.0,
        (true, _, 0) => 2.0,
        (true, ..) => -1.0,
        (false, 0, _) => -1.0,
        (false, _, 0) => 0.0,
        (false, ..) => 0.5,
    };
    // best[slot]: the best way to have placed the syllables so far with the last of them there.
    let mut best: Vec<Option<(f32, Vec<usize>)>> = (0..LAST_NOTE).map(|slot| (LAST_NOTE - slot >= before).then(|| (fits(0, slot) - 0.5 * slot.saturating_sub(3) as f32, vec![slot]))).collect();
    for i in 1..before {
        best = (0..LAST_NOTE)
            .map(|slot| {
                if LAST_NOTE - slot < before - i {
                    return None;
                }
                let way = |from: usize| best[from].as_ref().map(|(score, slots)| (score + fits(i, slot) - off(i - 1, slot - from), slots));
                let (score, slots) = (0..slot).filter_map(way).max_by(|a, b| a.0.total_cmp(&b.0))?;
                Some((score, slots.iter().copied().chain([slot]).collect()))
            })
            .collect();
    }
    let last = |from: usize| -off(before - 1, LAST_NOTE - from);
    let mut slots = best.into_iter().enumerate().filter_map(|(slot, way)| way.map(|(score, slots)| (score + last(slot), slots))).max_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, slots)| slots).unwrap_or_else(|| (0..before).map(|i| i * LAST_NOTE / before).collect());
    slots.push(LAST_NOTE);
    slots
}

/// The degree of the scale each syllable is sung on: the tones of the chord where it counts, steps between them,
/// one rise and fall over the line, and an end that leads on or comes home.
fn tune(stressed: &[bool], slots: &[usize], line: &Line) -> Vec<i32> {
    let n = slots.len();
    let chord = chords(line.at, line.last);
    // (The third line is the first once more.)
    let role = match line.at % 4 {
        2 => 0,
        role => role,
    };
    let mix = (line.manner.seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (role as u64 + 8 * (line.at as u64 / 4)).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)) >> 20;
    let (shape, from) = (mix % 4, [1.0, 2.0, 3.0][(mix / 4 % 3) as usize]);
    let goes = |slot: usize| {
        let x = slot as f32 / LAST_NOTE as f32;
        from + match shape {
            0 => 3.5 * (std::f32::consts::PI * x).sin(),
            1 => 4.0 * (1.0 - x),
            2 => 3.5 * x,
            _ => 2.0 - 2.5 * (std::f32::consts::PI * x).sin(),
        }
    };
    let counts = |i: usize| i == 0 || i + 1 == n || slots[i] % 4 == 0 || stressed[i] && slots[i] % 2 == 0;
    let mut notes: Vec<Option<i32>> = vec![None; n];
    let mut before = None;
    for i in (0..n).filter(|i| counts(*i)) {
        let root = chord[usize::from(slots[i] >= 8)];
        let tone = |d: i32| [0, 2, 4].contains(&(d - root).rem_euclid(7));
        let best = if i + 1 == n && (line.last || role == 3) {
            0
        } else {
            let far = |d: i32| (d as f32 - goes(slots[i])).abs() + if before == Some(d) { 0.8 } else { 0.0 } + before.map_or(0.0, |b: i32| (((d - b).abs() - 4).max(0) * 2) as f32);
            (-2..=7).filter(|d| tone(*d)).min_by(|a, b| far(*a).total_cmp(&far(*b))).unwrap_or(0)
        };
        notes[i] = Some(best);
        before = Some(best);
    }
    // The ones between go by steps, and round a tone that stays.
    for i in 0..n {
        if notes[i].is_none() {
            let (a, last) = (notes[i - 1].unwrap_or(0), (i..n).find(|j| notes[*j].is_some()).unwrap_or(n - 1));
            let (b, left) = (notes[last].unwrap_or(0), (last - i + 1) as i32);
            notes[i] = Some(if a == b { if i % 2 == 0 && a < 7 { a + 1 } else { a - 1 } } else { a + ((b - a) as f32 / left as f32).round() as i32 });
        }
    }
    notes.into_iter().flatten().collect()
}

// --------------------------------------------------------------------- onto the sounds ----

/// The sounds of a line as they are sung: each syllable's vowel (its tokens), its first eighth, and its note.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Syllable {
    pub vowel: (usize, usize),
    slot: usize,
    pub semitone: i32,
}

/// Where the vowels of a line stand among its tokens, and which are stressed. ("fire": two vowels side by side are one.)
fn vowels(said: &[char]) -> Vec<((usize, usize), bool)> {
    let (mut all, mut i, mut stress) = (Vec::new(), 0, false);
    while i < said.len() {
        match said[i] {
            'ˈ' | 'ˌ' => stress = said[i] == 'ˈ',
            ' ' => stress = false,
            c if VOWELS.contains(c) => {
                let mut end = i + 1;
                while end < said.len() && (VOWELS.contains(said[end]) && said[end - 1] != 'ː' || said[end] == 'ː') {
                    end += 1;
                }
                all.push(((i, end), std::mem::take(&mut stress)));
                i = end;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    all
}

impl Line {
    pub(crate) fn syllables(&self, said: &[char]) -> Vec<Syllable> {
        let found = vowels(said);
        if let Some(notes) = self.notes {
            let mut slot = 0;
            return (found.into_iter().zip(notes))
                .map(|((vowel, _), (degree, long))| {
                    let begins = slot;
                    slot += long;
                    Syllable { vowel, slot: begins, semitone: semitones(*degree, self.manner.minor) }
                })
                .collect();
        }
        let stressed: Vec<bool> = found.iter().map(|(_, stress)| *stress).collect();
        // (More than a line holds: they are sung, two to an eighth, the last ones together.)
        let crowd = found.len() > MOST;
        let slots = if crowd { (0..found.len()).map(|i| i * LAST_NOTE / (found.len() - 1)).collect() } else { placed(&stressed) };
        let notes = tune(&stressed, &slots, self);
        found.into_iter().zip(slots).zip(notes).map(|(((vowel, _), slot), degree)| Syllable { vowel, slot, semitone: semitones(degree, self.manner.minor) }).collect()
    }

    /// A note's pitch: so many semitones over the keynote.
    pub(crate) fn hertz(&self, semitone: f32) -> f32 {
        440.0 * 2f32.powf((self.manner.key as f32 + semitone - 69.0) / 12.0)
    }

    /// The frames of the whole line, its first consonants' lead included.
    fn whole(&self) -> i64 {
        EIGHTHS as i64 * self.manner.eighth
    }

    /// How many frames each token lasts, so that every vowel begins on its beat. `dur`: the model's own lengths.
    pub fn frames(&self, dur: &[f32], said: &[char]) -> Vec<i64> {
        let sung = self.syllables(said);
        let mut frames: Vec<i64> = dur.iter().zip(said).map(|(d, c)| if c.is_alphabetic() { (d.round() as i64).clamp(2, 5) } else { 1 }).collect();
        if sung.is_empty() {
            return frames;
        }
        let begins: Vec<i64> = sung.iter().map(|s| LEAD + s.slot as i64 * self.manner.eighth).collect();
        // (A crowd of them shares an eighth.)
        let begins: Vec<i64> = (0..begins.len()).map(|i| {
            let alike = begins.iter().filter(|b| **b == begins[i]).count() as i64;
            begins[i] + begins[..i].iter().filter(|b| **b == begins[i]).count() as i64 * self.manner.eighth / alike
        }).collect();
        let fit = |frames: &mut [i64], range: std::ops::Range<usize>, room: i64| {
            // The consonants between two vowels in the room they have: the longest give first.
            while frames[range.clone()].iter().sum::<i64>() > room {
                let Some(i) = range.clone().filter(|i| frames[*i] > 1).max_by_key(|i| frames[*i]) else { break };
                frames[i] -= 1;
            }
        };
        let first = sung[0].vowel.0;
        fit(&mut frames, 1..first, LEAD - 1);
        frames[0] = (begins[0] - frames[1..first].iter().sum::<i64>()).max(1);
        for (i, syllable) in sung.iter().enumerate() {
            let (from, to) = syllable.vowel;
            let (until, next) = match sung.get(i + 1) {
                Some(next) => (begins[i + 1], next.vowel.0),
                None => (LEAD + (HELD_TO as i64).min(EIGHTHS as i64) * self.manner.eighth, said.len() - 1),
            };
            let room = until - begins[i];
            fit(&mut frames, to..next, (room - (room / 2).clamp(2, 6)).max(0));
            let vowel = (room - frames[to..next].iter().sum::<i64>()).max((to - from) as i64);
            for (k, frame) in frames[from..to].iter_mut().enumerate() {
                *frame = vowel / (to - from) as i64 + i64::from((k as i64) < vowel % (to - from) as i64);
            }
        }
        let end = frames.len() - 1;
        frames[end] = (self.whole() - frames[..end].iter().sum::<i64>()).max(1);
        frames
    }

    /// The pitch and the strength of every half frame: the note's own, with a glide into it, a vibrato where it is
    /// held, and a voice that does not sink on a long vowel as it does in speech.
    pub fn voice(&self, f0: &mut [f32], energy: &mut [f32], frames: &[i64], said: &[char]) {
        let sung = self.syllables(said);
        if sung.is_empty() {
            return;
        }
        let starts: Vec<usize> = sung.iter().map(|s| crate::prosody::span(frames, s.vowel, 2).0).collect();
        let mut strong: Vec<f32> = sung.iter().flat_map(|s| { let (a, b) = crate::prosody::span(frames, s.vowel, 2); a..b }).filter_map(|i| energy.get(i).copied()).collect();
        strong.sort_by(f32::total_cmp);
        let usual = strong.get(strong.len() * 3 / 5).copied().unwrap_or(0.0);
        let (mut token, mut ends, mut now) = (0, frames[0] as usize * 2, sung[0].semitone as f32);
        for i in 0..f0.len().min(energy.len()) {
            while i >= ends && token + 1 < frames.len() {
                token += 1;
                ends += frames[token] as usize * 2;
            }
            // (The next note begins with the consonants before its vowel: 40 ms ahead of it.)
            let at = starts.iter().rposition(|start| i + 3 >= *start).unwrap_or(0);
            now += (sung[at].semitone as f32 - now) * 0.34;
            let held = i.saturating_sub(starts[at]) as f32 / 80.0;
            let sway = 0.28 * ((held - 0.28) / 0.35).clamp(0.0, 1.0) * (std::f32::consts::TAU * 5.3 * held).sin();
            let sound = said.get(token).copied().unwrap_or(' ');
            if sound.is_alphabetic() && !BREATHED.contains(sound) || sound == 'ː' || sound == 'ˈ' || sound == 'ˌ' {
                f0[i] = self.hertz(now + sway);
            }
            // (Speech lets a vowel sink after its beginning, and the decoder then falls silent or hoarse in the middle of a note:
            // with this much more it sounds to its end. Measured 2027-01-02: 60 % of the held time on its note became 74 %.)
            if VOWELS.contains(sound) || sound == 'ː' {
                energy[i] = energy[i].max(usual) * 0.6 + usual * 0.4 + HELD_POWER * (held / 0.08).min(1.0);
            }
        }
    }

    /// The line as it is heard, 48 kHz: his voice (`sung`, mastered) over the piano.
    pub fn over_the_piano(&self, mut sung: Vec<f32>) -> Vec<f32> {
        const RATE: usize = crate::jai_voice_dsp::MASTER_RATE as usize;
        let eighth = self.manner.eighth as usize * RATE / 40;
        let lead = LEAD as usize * RATE / 40;
        sung.resize(EIGHTHS * eighth, 0.0);
        let intro = if self.at == 0 { INTRO * eighth } else { 0 };
        let ring = if self.last { 2 * RATE } else { 0 };
        let mut out = vec![0.0; intro];
        out.extend(sung);
        out.extend(std::iter::repeat_n(0.0, ring));
        // Bars are counted from the line's first beat: the one before it is the intro, or the line before.
        let first = -(INTRO as i64);
        for slot in first..EIGHTHS as i64 {
            let (at, last) = if slot < 0 { (self.at.saturating_sub(1), false) } else { (self.at, self.last) };
            let chord = if slot < 0 && self.at == 0 { [0, 0] } else { chords(at, last) };
            let root = chord[usize::from(slot.rem_euclid(16) >= 8)];
            let figure = [0, 4, 7, 9, 7, 4, 7, 4][slot.rem_euclid(8) as usize];
            let begins = intro as i64 + lead as i64 + slot * eighth as i64;
            let note = |degree: i32| self.manner.key + 12 + semitones(degree, self.manner.minor);
            // (The song's last bar: one chord, left to ring.)
            if self.last && slot >= 8 {
                if slot == 8 {
                    [root - 7, root, root + 2, root + 4, root + 7].into_iter().for_each(|d| strike(&mut out, begins, note(d), 0.05, 1.4));
                }
                continue;
            }
            strike(&mut out, begins, note(root + figure - 7), 0.032, 4.0);
            if slot.rem_euclid(8) == 0 {
                strike(&mut out, begins, note(root - 14), 0.075, 2.2);
            }
        }
        out.iter_mut().for_each(|s| *s = crate::jai_voice_dsp::limit(*s));
        out
    }
}

/// One note of the electric piano into `out` from sample `begins` on (it may have begun before): a few partials that die
/// away, the higher ones sooner.
fn strike(out: &mut [f32], begins: i64, midi: i32, loud: f32, fades: f32) {
    let rate = crate::jai_voice_dsp::MASTER_RATE as f32;
    let hertz = 440.0 * 2f32.powf((midi - 69) as f32 / 12.0);
    for (partial, share) in [(1.0, 1.0), (2.0, 0.32), (3.0, 0.12), (6.98, 0.05)] {
        let (turn, damp) = (std::f32::consts::TAU * hertz * partial / rate, fades * (0.7 + 0.5 * partial));
        // (A turning pointer: two products instead of a sine for every sample.)
        let (step_sin, step_cos) = turn.sin_cos();
        let (mut sin, mut cos) = (0.0f32, 1.0f32);
        let (mut level, fade) = (loud * share, (-damp / rate).exp());
        let skip = (-begins).max(0);
        if skip > 0 {
            (sin, cos) = ((turn as f64 * skip as f64).sin() as f32, (turn as f64 * skip as f64).cos() as f32);
            level *= (-damp * skip as f32 / rate).exp();
        }
        for (i, sample) in out.iter_mut().skip(begins.max(0) as usize).enumerate() {
            if level < 1e-5 {
                break;
            }
            // (Struck within 3 ms, without a click.)
            let attack = ((i as i64 + skip) as f32 / (0.003 * rate)).min(1.0);
            *sample += sin * level * attack;
            (sin, cos) = (sin * step_cos + cos * step_sin, cos * step_cos - sin * step_sin);
            level *= fade;
        }
    }
}

// ------------------------------------------------------------------- asked by the voice ----

fn letters(text: &str) -> String {
    text.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// The line of his song that a clause is, if it is one. Words alone, as the voice reads them: no commas to stop at.
pub fn line(clause: &str) -> Option<Line> {
    let song = lock(&SONG).clone()?;
    let said = letters(clause);
    let spoken = |line: &String| crate::tts::normalize_for_speech(line);
    let at = song.lines.iter().position(|line| letters(line) == said || letters(&spoken(line)) == said)?;
    let words: String = spoken(&song.lines[at]).chars().filter(|c| !matches!(c, ',' | '.' | '!' | '?')).collect();
    Some(Line { words, manner: song.manner, at, last: at + 1 == song.lines.len(), notes: song.tune.and_then(|tune| tune.get(at).copied()) })
}

/// A song stands ready: what the reply shows, and what is said (sung) of it.
fn sings(song: Song, before: &str) -> String {
    let shown = format!("{}\n\n{}", song.title, song.lines.join("\n"));
    let aloud = song.lines.iter().map(|line| format!("{}{}.", line[..1].to_uppercase(), &line[1..])).collect::<Vec<_>>().join(" ");
    *lock(&SONG) = Some(Arc::new(song));
    say(shown, format!("{before} {aloud}").trim())
}

pub fn definition() -> Value {
    json!({ "type": "function", "function": {
        "name": TOOL,
        "description": "He sings himself: a song of his own, a lullaby, a birthday song for somebody, a song about anything, or words Sir gives him, to a tune he composes ('Sing me a song', 'Sing a birthday song for Max', 'Sing a song about my cat', 'Sing these words: …'). Again, faster, slower, higher, lower, to another tune.",
        "parameters": {"type": "object", "properties": {
            "action": {"type": "string", "enum": ["song", "lullaby", "birthday", "about", "words", "hum", "again"]},
            "about": {"type": "string", "description": "for about: what the song is about"},
            "words": {"type": "string", "description": "for words: the words to sing"},
            "name": {"type": "string", "description": "for birthday: whose"},
            "how": {"type": "string", "enum": ["faster", "slower", "higher", "lower", "another tune"], "description": "for again"}
        }, "required": ["action"]}
    }})
}

pub async fn run(ctx: &crate::tools::ToolContext, args: &Value) -> Result<String, String> {
    let given = |key: &str| args[key].as_str().map(str::trim).filter(|t| !t.is_empty());
    match args["action"].as_str().unwrap_or("song") {
        "lullaby" => Ok(sings(own(LULLABY), "Lie back, Sir.")),
        "birthday" => Ok(sings(birthday(given("name").unwrap_or("")), "With pleasure, Sir.")),
        "hum" => Ok(sings(Song { title: "Ode to Joy".into(), lines: JOY.iter().enumerate().map(|(i, notes)| vec![["la", "na", "da", "la"][i]; notes.len()].join(" ")).collect(), manner: CALM, tune: Some(JOY) }, "Beethoven, Sir.")),
        "words" => {
            let lines = lines_of(given("words").ok_or("Which words, Sir?")?);
            if lines.is_empty() {
                return Err("I find no words in that to sing, Sir.".into());
            }
            let seed = lines.iter().flat_map(|l| l.bytes()).fold(7u64, |h, b| h.wrapping_mul(31).wrapping_add(b.into()));
            Ok(sings(Song { title: "Your words".into(), lines, manner: Manner { seed, ..CALM }, tune: None }, "Your words, my tune, Sir."))
        }
        "about" => {
            let about = given("about").ok_or("About what, Sir?")?.to_string();
            let lines = written(ctx, &about).await.unwrap_or_else(|| plain_song(&about));
            let seed = about.bytes().fold(11u64, |h, b| h.wrapping_mul(31).wrapping_add(b.into()));
            let manner = if seed % 3 == 0 { QUICK } else { CALM };
            Ok(sings(Song { title: format!("A Song about {about}"), lines, manner: Manner { seed, ..manner }, tune: None }, "Here goes, Sir."))
        }
        "again" => {
            let Some(song) = lock(&SONG).clone() else { return Ok(sings(next_own(), "With pleasure, Sir.")) };
            let mut song = (*song).clone();
            let manner = &mut song.manner;
            match given("how") {
                Some("faster") => manner.eighth = (manner.eighth - 2).max(8),
                Some("slower") => manner.eighth = (manner.eighth + 3).min(20),
                Some("higher") => manner.key = (manner.key + 3).min(55),
                Some("lower") => manner.key = (manner.key - 3).max(43),
                Some("another tune") => manner.seed = manner.seed.wrapping_add(1),
                _ => {}
            }
            Ok(sings(song, "Very well, Sir."))
        }
        "stop" => Ok(say("Very well.", "Very well, Sir.")),
        "not_his" => {
            let song = given("song").unwrap_or("it");
            ctx.focus.note_offer(crate::focus::PendingOffer { tool: "control_music".into(), args: json!({ "action": "play", "song_name": song }), terminate: None });
            Ok(say(format!("I sing only what is mine. Shall I play {song}?"), format!("I leave that one to its singer, Sir. Shall I play {song}?")))
        }
        _ => Ok(sings(next_own(), "With pleasure, Sir.")),
    }
}

/// His own songs by turns, beginning with the one about himself.
fn next_own() -> Song {
    static TURN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    own(OWN[TURN.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % OWN.len()])
}

/// Four lines about something, by the language model, shown two songs of the kind; None where it does not keep to four lines
/// that can be sung.
async fn written(ctx: &crate::tools::ToolContext, about: &str) -> Option<Vec<String>> {
    const ASK: &str = "You write short, funny songs of four lines. Every line has seven to nine syllables. Lines one and two rhyme, and lines three and four rhyme. Answer with the four lines alone.";
    const SONGS: [(&str, &str); 2] = [
        ("a dog", "My dog is big, my dog is loud,\nHe barks at every passing cloud.\nHe stole my shoe, he ate my hat,\nAnd still I love him, think of that!"),
        ("Mondays", "Oh Monday, you come much too soon,\nI would have slept till afternoon.\nThe bus is late, the sky is grey,\nAnd Tuesday is so far away!"),
    ];
    let mut talk = vec![json!({ "role": "system", "content": ASK })];
    for (of, song) in SONGS {
        talk.extend([json!({ "role": "user", "content": format!("A song about {of}.") }), json!({ "role": "assistant", "content": song })]);
    }
    talk.push(json!({ "role": "user", "content": format!("A song about {about}.") }));
    // (Warmer than his other tasks: cold, it wrote the same line four times.)
    let answer = ctx.pim.llm()?.ask(json!(talk), false, 110, 0.7, std::time::Duration::from_secs(20)).await.ok()?;
    kept_lines(&answer)
}

/// The lines of an answer that can be sung: four, no two alike; a long one is cut in two.
fn kept_lines(answer: &str) -> Option<Vec<String>> {
    let bare = |line: &str| line.trim().trim_start_matches(|c: char| !c.is_alphabetic()).trim_end_matches(|c: char| !c.is_alphanumeric()).to_string();
    let lines: Vec<String> = answer.lines().map(bare).filter(|l| !l.is_empty() && !l.to_lowercase().starts_with("verse") && !l.to_lowercase().starts_with("title")).collect();
    let long = |line: &str| line.split_whitespace().map(beats_in).sum::<usize>();
    let alike = (1..lines.len()).any(|i| lines[..i].iter().any(|l| letters(l) == letters(&lines[i])));
    if lines.len() != 4 || alike || lines.iter().any(|l| !(3..=22).contains(&long(l))) {
        return None;
    }
    Some(lines.into_iter().flat_map(|l| if long(&l) <= MOST - 1 { vec![l] } else { lines_of(&l) }).collect())
}

/// Four lines about anything, where the model has none.
fn plain_song(about: &str) -> Vec<String> {
    vec![format!("oh {about}, you make my day"), "I'd never give you quite away".into(), "through sun and rain, through thick and thin".into(), "I think of you and I begin".into()]
}

/// An order to sing (`s`: the fast path's normalised phrase; `original`: as he said it).
pub fn command(s: &str, original: &str) -> Option<Value> {
    const ME: &str = r"(?: (?:me|us|for me|for us|mir|uns|for (?:my|the) (?:guests|friends)))?";
    static SONG_OF_HIS: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(r"^(?:(?:can|could|will|would) you |kannst du |please |bitte )*(?:sing{ME}(?: (?:a |another |your |one more |some |ein |noch ein |dein )?(?:song|something|anything|tune|lied|etwas|was))?(?: (?:vor|please|bitte|now|jetzt|of yours|of your own))*|(?:kannst du )?(?:mir |uns )?(?:ein lied|etwas|was) (?:vor)?singen|(?:let me|can i|i want to) hear you sing)$"))
    });
    static LULL: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^(?:(?:can|could|will) you |kannst du )?sing{ME} (?:(?:a |ein |the )?(?:lullaby|bedtime song|good ?night song|schlaflied|gutenachtlied)|to sleep|in den schlaf)(?: vor)?$")));
    static BIRTHDAY: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(r"^(?:(?:can|could|will) you |kannst du )?sing{ME} (?:(?:a |the |ein )?(?:birthday (?:song|tune)|geburtstagslied)|happy birthday)(?: (?:to|for|für) (?P<who>.+?))?(?: vor)?$"))
    });
    static ABOUT: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^(?:(?:can|could|will) you |kannst du )?(?:sing|make up|write and sing|compose){ME} (?:(?:a |another |some |ein )?(?:\w+ )?(?:song|something|lied|etwas|was) )?(?:about|über) (?P<what>.+?)(?: vor)?$")));
    static AGAIN: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^sing (?:it|that|this|the song|es|das)(?: (?:again|once more|one more time|nochmal|noch mal|noch einmal))?(?: (?:but |a bit |a little |etwas |much )*(?P<how>faster|slower|higher|lower|deeper|quicker|schneller|langsamer|höher|tiefer|(?:to|with|in) (?:another|a different|a new) (?:tune|melody|way)|anders))?$")
    });
    static HUM: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^(?:(?:can|could|will) you )?(?:hum|summe?){ME}(?: (?:something|a (?:tune|song|melody)|ode to joy|beethoven|etwas|was|eine melodie))?(?: vor)?$")));
    static ENOUGH: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:stop|quit|no more|enough|please stop|dont start) (?:of )?(?:the |your )?singing|dont sing(?: (?:any ?more|now))?|hör auf zu singen|sing nicht(?: mehr)?)$"));
    // ("Sing Bohemian Rhapsody": its words and its tune are somebody's.)
    static ANOTHERS: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^(?:(?:can|could|will) you |kannst du )?sing{ME} (?P<song>.{{3,60}})$")));
    static NO_SONG: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:it|that|this|them|es|das|along|with|mit|in|on|at|to|for|für|better|louder|quieter|softer|lauter|leiser|like|a|an|the song|now|then|every|when|if|about|über)\b"));
    static WORDS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?is)^\W*(?:(?:jai|jay|please|bitte|can you|could you|kannst du)[\s,]+)*sing(?:\s+(?:me|us|mir|uns))?\s*(?:(?:these|the|my|this|following|diese|meine|die|den|folgende[ns]?)\s+)*(?:(?:words?|lines?|text|sentence|lyrics|worte|wörter|zeilen?|satz)\b\s*(?:[:,]|\s-)?|:)\s*(?P<words>\S.{4,600}?)\s*$").expect("words to sing")
    });
    let order = |action: &str| json!({ "action": action });
    let named = |c: &regex::Captures, group: &str| c.name(group).map(|m| crate::intents::original_case(original, m.as_str()));
    if let Some(c) = WORDS.captures(original) {
        return Some(json!({ "action": "words", "words": c["words"].trim_matches(['"', '“', '”', '„', '\'']) }));
    }
    if SONG_OF_HIS.is_match(s) {
        return Some(order("song"));
    }
    if LULL.is_match(s) {
        return Some(order("lullaby"));
    }
    if let Some(c) = BIRTHDAY.captures(s) {
        let who = named(&c, "who").filter(|who| !matches!(who.to_lowercase().as_str(), "me" | "us" | "mich" | "everyone" | "everybody"));
        return Some(json!({ "action": "birthday", "name": who.unwrap_or_default() }));
    }
    if let Some(c) = ABOUT.captures(s) {
        return Some(json!({ "action": "about", "about": named(&c, "what") }));
    }
    if HUM.is_match(s) {
        return Some(order("hum"));
    }
    if ENOUGH.is_match(s) {
        return Some(order("stop"));
    }
    if let Some(c) = ANOTHERS.captures(s).filter(|c| !NO_SONG.is_match(&c["song"])) {
        return Some(json!({ "action": "not_his", "song": crate::intents::original_case(original, &c["song"]) }));
    }
    let c = AGAIN.captures(s).filter(|_| lock(&SONG).is_some())?;
    let how = c.name("how").map(|m| match m.as_str() {
        "faster" | "quicker" | "schneller" => "faster",
        "slower" | "langsamer" => "slower",
        "higher" | "höher" => "higher",
        "lower" | "deeper" | "tiefer" => "lower",
        _ => "another tune",
    });
    Some(how.map_or_else(|| order("again"), |how| json!({ "action": "again", "how": how })))
}


#[cfg(test)]
mod tests {
    use super::*;

    fn a_line(words: &str, at: usize, last: bool) -> Line {
        Line { words: words.into(), manner: CALM, at, last, notes: None }
    }

    /// The sounds of a line with pads, as the voice has them, each with the length the model might give it.
    fn sounds(ipa: &str) -> (Vec<char>, Vec<f32>) {
        let said: Vec<char> = format!(" {ipa} ").chars().collect();
        let dur = said.iter().map(|c| if VOWELS.contains(*c) { 4.0 } else { 2.6 }).collect();
        (said, dur)
    }

    const MACHINE: &str = "ˌI lˈɪv ɪnsˈId ɐ smˈɔːl məʃˈiːn";

    #[test]
    fn every_vowel_begins_on_its_beat_and_the_line_is_as_long_as_its_bars() {
        for (ipa, line) in [(MACHINE, a_line("I live inside a small machine", 0, false)), ("ðə kwˈɪkɪst hˈWs jʊv ˈɛvə sˈiːn", a_line("x", 1, false)), ("ɡˈQ", a_line("go", 3, true)), ("strˈɛŋθs skwˈiːzd", a_line("strengths squeezed", 2, false))] {
            let (said, dur) = sounds(ipa);
            let frames = line.frames(&dur, &said);
            assert_eq!(frames.iter().sum::<i64>(), EIGHTHS as i64 * CALM.eighth, "{ipa}");
            assert!(frames.iter().all(|f| *f >= 1), "{frames:?}");
            for syllable in line.syllables(&said) {
                let begins: i64 = frames[..syllable.vowel.0].iter().sum();
                assert_eq!(begins, LEAD + syllable.slot as i64 * CALM.eighth, "{ipa}: {syllable:?}");
            }
        }
    }

    #[test]
    fn stressed_syllables_fall_on_the_beat_and_the_tune_comes_home() {
        let (said, _) = sounds(MACHINE);
        let found = vowels(&said);
        assert_eq!(found.len(), 8, "eight syllables");
        let stressed: Vec<bool> = found.iter().map(|(_, s)| *s).collect();
        let slots = placed(&stressed);
        assert!(slots.windows(2).all(|w| w[0] < w[1]) && *slots.last().unwrap() == LAST_NOTE, "{slots:?}");
        assert!(stressed.iter().zip(&slots).filter(|(s, slot)| **s && *slot % 2 == 0).count() >= 3, "{stressed:?} {slots:?}");
        let home = a_line("x", 3, true).syllables(&said);
        assert_eq!(home.last().unwrap().semitone, 0, "the song ends on its keynote");
        for n in 2..=MOST {
            let slots = placed(&vec![false; n]);
            assert!(slots.len() == n && slots.windows(2).all(|w| w[0] < w[1]), "{n}: {slots:?}");
        }
        // The same words have the same tune, another seed another one, and nothing leaves his voice's range.
        let notes = |seed: u64, at| Line { manner: Manner { seed, ..CALM }, ..a_line("x", at, false) }.syllables(&said).iter().map(|s| s.semitone).collect::<Vec<_>>();
        assert_eq!(notes(3, 0), notes(3, 0));
        assert!((4..12).any(|seed| notes(seed, 0) != notes(3, 0)));
        for seed in 0..40 {
            for at in 0..8 {
                let notes = notes(seed, at);
                assert!(notes.iter().all(|n| (-6..=13).contains(n)), "{seed}/{at}: {notes:?}");
                assert!(notes.windows(2).all(|w| (w[0] - w[1]).abs() <= 9), "{seed}/{at}: a leap in {notes:?}");
            }
        }
    }

    #[test]
    fn the_pitch_is_the_notes() {
        let line = a_line("I live inside a small machine", 0, false);
        let (said, dur) = sounds(MACHINE);
        let frames = line.frames(&dur, &said);
        let n = frames.iter().sum::<i64>() as usize * 2;
        let (mut f0, mut energy) = (vec![0.0; n], vec![1.0; n]);
        line.voice(&mut f0, &mut energy, &frames, &said);
        for syllable in line.syllables(&said) {
            let (from, to) = crate::prosody::span(&frames, syllable.vowel, 2);
            let wanted = 440.0 * 2f32.powf((CALM.key + syllable.semitone - 69) as f32 / 12.0);
            let off = 12.0 * (f0[(from + to) / 2] / wanted).log2();
            assert!(off.abs() < 0.5, "{off} semitones off at {syllable:?}");
        }
        assert!(f0.iter().all(|f| *f < 400.0));
    }

    #[test]
    fn the_piano_keeps_the_bars() {
        let eighth = CALM.eighth as usize * 1200;
        let loud = |sound: &[f32]| sound.iter().fold(0.0f32, |a, s| a.max(s.abs()));
        let first = a_line("x", 0, false).over_the_piano(Vec::new());
        assert_eq!(first.len(), (INTRO + EIGHTHS) * eighth, "two beats of it come first");
        let next = a_line("x", 1, false).over_the_piano(vec![0.0; 99]);
        assert_eq!(next.len(), EIGHTHS * eighth);
        assert!(loud(&next[..480]) > 0.01, "what was struck before the line still sounds in it");
        let last = a_line("x", 3, true).over_the_piano(Vec::new());
        assert!(last.len() > next.len() && loud(&last[last.len() - 480..]) < 0.01, "the last chord dies away");
        assert!(loud(&first) < 0.5 && first.iter().all(|s| s.is_finite()));
    }

    #[test]
    fn songs_are_asked_for_in_his_words() {
        let of = |said: &str| command(&crate::intents::normalize_phrase(said), said);
        for said in ["Sing me a song", "sing", "Can you sing something?", "Sing us a song please", "Sing mir ein Lied vor", "sing something for me", "Could you sing for my friends", "kannst du mir was vorsingen", "sing another song"] {
            assert_eq!(of(said), Some(json!({ "action": "song" })), "{said}");
        }
        assert_eq!(of("Sing me to sleep"), Some(json!({ "action": "lullaby" })));
        assert_eq!(of("Sing mir ein Schlaflied"), Some(json!({ "action": "lullaby" })));
        assert_eq!(of("Sing a birthday song for Max"), Some(json!({ "action": "birthday", "name": "Max" })));
        assert_eq!(of("Sing happy birthday to my mom"), Some(json!({ "action": "birthday", "name": "my mom" })));
        assert_eq!(of("sing happy birthday"), Some(json!({ "action": "birthday", "name": "" })));
        assert_eq!(of("Sing me a song about my 3D printer"), Some(json!({ "action": "about", "about": "my 3D printer" })));
        assert_eq!(of("make up a funny song about Mondays"), Some(json!({ "action": "about", "about": "Mondays" })));
        assert_eq!(of("Sing these words: the bus is late again, and so am I"), Some(json!({ "action": "words", "words": "the bus is late again, and so am I" })));
        assert_eq!(of("Jay, sing: I love pizza"), Some(json!({ "action": "words", "words": "I love pizza" })));
        assert_eq!(of("Hum something"), Some(json!({ "action": "hum" })));
        assert_eq!(of("Sing Bohemian Rhapsody"), Some(json!({ "action": "not_his", "song": "Bohemian Rhapsody" })));
        for said in ["stop singing", "Don't sing", "enough singing", "Hör auf zu singen"] {
            assert_eq!(of(said), Some(json!({ "action": "stop" })), "{said}");
        }
        for other in ["who sings this", "sing along", "using the other screen", "play a song", "make a song louder", "I want to hear a song about rain", "how do I sing better", "close the thing", "sing it in the shower tomorrow"] {
            assert_eq!(of(other), None, "{other}");
        }
    }

    #[test]
    fn a_song_is_said_line_by_line_and_found_again() {
        let _kit = crate::kit::test_lock();
        for song in OWN.iter().map(|song| own(*song)).chain([own(LULLABY), birthday("Max"), birthday("")]) {
            assert!(song.lines.iter().all(|l| (4..=MOST).contains(&l.split(' ').map(beats_in).sum::<usize>())), "{:?}", song.lines);
            let told = sings(song.clone(), "With pleasure, Sir.");
            let aloud = told.rsplit_once("\nSpoken: ").unwrap().1;
            let mut cut = crate::tts::ClauseSplitter::for_text();
            let mut clauses = cut.push(aloud);
            clauses.extend(cut.flush());
            let sung: Vec<usize> = clauses.iter().filter_map(|c| line(&crate::tts::normalize_for_speech(c))).map(|l| l.at).collect();
            assert_eq!(sung, (0..song.lines.len()).collect::<Vec<_>>(), "{clauses:?}");
            assert!(line("With pleasure, Sir.").is_none());
        }
        // "Faster", "another tune": the same song, once there is one.
        let again = |said: &str| command(said, said);
        assert_eq!(again("sing it again"), Some(json!({ "action": "again" })));
        assert_eq!(again("sing it a bit faster"), Some(json!({ "action": "again", "how": "faster" })));
        assert_eq!(again("sing that to another tune"), Some(json!({ "action": "again", "how": "another tune" })));
    }

    #[test]
    fn words_become_lines_that_can_be_sung() {
        assert_eq!(lines_of("the bus is late again, and so am I today"), ["the bus is late again", "and so am I today"]);
        let long = lines_of("when I was walking home from school the other day I met a dog who wanted all my sandwiches and would not go away");
        assert!(long.len() >= 3 && long.iter().all(|l| l.split(' ').map(beats_in).sum::<usize>() <= MOST), "{long:?}");
        assert!(lines_of("... !!").is_empty());
        assert_eq!(["machine", "the", "little", "fire", "tomorrow", "I'll"].map(beats_in), [2, 1, 2, 1, 3, 1]);
        assert_eq!(kept_lines("1. My cat is small and very round,\n2. She sleeps all day without a sound.\n3. At night she runs from wall to wall,\n4. And wakes me up, and that is all.").unwrap()[0], "My cat is small and very round");
        assert!(kept_lines("My printer prints\nMy printer prints\nI print a thing\nI print a thing").is_none(), "the same line again and again is no song");
        let long = kept_lines("Oh pizza, oh pizza, you're the king of my dinner\nyou are the best thing\nyou are so hot\nI eat you all").unwrap();
        assert!(long.len() == 5 && long.iter().all(|l| l.split(' ').map(beats_in).sum::<usize>() <= MOST), "{long:?}");
        assert!(kept_lines("Sure! Here is a song about your cat, which I hope that you will like very much indeed.").is_none());
        assert!(plain_song("the rain").iter().all(|l| l.split(' ').map(beats_in).sum::<usize>() <= MOST));
    }

    /// How near his real voice comes to the notes, and the songs for the ear: `cargo test --release he_sings_on_the_notes
    /// -- --ignored --nocapture` writes `target/voice-samples/song-<n>.wav` (the models in `models/`).
    #[test]
    #[ignore]
    fn he_sings_on_the_notes() {
        use crate::fish_zero_shot_tts::pitch_track;
        let _kit = crate::kit::test_lock();
        let cfg = crate::config::JaiConfig::default();
        let mut kokoro = crate::tts::Kokoro::load(&cfg).expect("Kokoro in models/");
        let phonemizer = crate::phonemizer::Phonemizer::new(cfg.espeak_path.as_deref());
        let _ = std::fs::create_dir_all("target/voice-samples");
        let wanted = std::env::var("JAI_SONG").ok();
        let songs: Vec<Song> = match wanted { Some(words) => vec![Song { title: "x".into(), lines: lines_of(&words), manner: CALM, tune: None }], None => OWN[..2].iter().map(|s| own(*s)).chain([own(LULLABY), birthday("Max")]).collect() };
        for (n, song) in songs.into_iter().enumerate() {
            let _ = sings(song.clone(), "");
            let (mut whole, began) = (Vec::new(), std::time::Instant::now());
            for words in &song.lines {
                let line = line(words).unwrap();
                let ipa = phonemizer.phonemize(&line.words);
                let raw = kokoro.sing(&ipa, crate::tts::JAI_VOICE_BLEND, &line).expect("a sung line");
                let track = pitch_track(&raw, crate::tts::KOKORO_RATE).f0;
                let said: Vec<char> = format!(" {ipa} ").chars().collect();
                let per = track.len() as f32 / line.whole() as f32;
                let off: Vec<String> = line.syllables(&said).iter().map(|s| {
                    let from = (LEAD + s.slot as i64 * line.manner.eighth) as f32;
                    let mut heard: Vec<f32> = track[((from + 3.0) * per) as usize..(((from + line.manner.eighth as f32 - 2.0) * per) as usize).min(track.len())].iter().copied().filter(|f| *f > 0.0).collect();
                    heard.sort_by(f32::total_cmp);
                    let note = 440.0 * 2f32.powf((line.manner.key + s.semitone - 69) as f32 / 12.0);
                    heard.get(heard.len() / 2).map_or("  -  ".into(), |f| format!("{:+.1}", 12.0 * (f / note).log2()))
                }).collect();
                println!("{words:<40} {ipa:<46} {}", off.join(" "));
                whole.extend(crate::tts::sung(&mut kokoro, &phonemizer, &line).expect("sung"));
            }
            println!("== {}: {:.1} s of song made in {:.1} s (twice)", song.title, whole.len() as f32 / 48_000.0, began.elapsed().as_secs_f32());
            std::fs::write(format!("target/voice-samples/song-{n}.wav"), crate::tts::wav_i16(&whole, 48_000)).unwrap();
        }
    }
}
