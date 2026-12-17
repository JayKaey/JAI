//! When each word of a song is sung, as Whisper hears it on this PC: for the songs of which
//! only the lines are timed, and once for every other one, whose times may be another pressing's.
//! What it hears is laid against the words that are known, so a word it mishears costs that
//! word's time and never the text (Sir, 2026-12-16).

use crate::app::Jai;
use crate::lyric_source::{Line, Lyrics};
use crate::pc_audio::{self, Use, SPEECH_RATE};
use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;
use tokio::sync::oneshot;

/// How far from where its line has it a word may be heard (s): further off it is another chorus.
const NEAR: f32 = 3.0;
/// How much is heard at a time (s): whole lines of at least the first, the second at most.
const CLIP: (f32, f32) = (14.0, 26.0);
/// How much is heard before and after those lines (s).
const ROUND: f32 = 1.0;
/// What is played reaches the tap this much later (s).
const TAP: f32 = 0.03;

/// A word as it was heard, and from when to when it was sung (s).
#[derive(Clone, Debug)]
pub struct Heard {
    pub word: String,
    pub from: f32,
    pub to: f32,
}

// ---------------------------------------------------------------------------- listening ----

static RUNNING: AtomicBool = AtomicBool::new(false);
/// The clip being heard right now (its call-off flag): Sir's own speech goes first.
static HEARING: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);

/// Sir began to speak: the clip Whisper is busy with is dropped at once.
pub fn sir_speaks() {
    if let Some(flag) = HEARING.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        flag.store(true, Ordering::Release);
    }
}

/// Listens along while the party lyrics show (asked for every frame they do).
pub fn show(app: &Jai, rt: &tokio::runtime::Handle) {
    if !crate::platform::in_test_session() && !RUNNING.swap(true, Ordering::AcqRel) {
        let app = app.clone();
        rt.spawn(async move {
            let _over = Over;
            listen(app).await;
        });
    }
}

/// Tells that nobody listens any more, however it ended.
struct Over;

impl Drop for Over {
    fn drop(&mut self) {
        RUNNING.store(false, Ordering::Release);
    }
}

/// A clip, what is sung in it, its call-off flag, and where the words go.
type Clip = (Vec<f32>, String, Arc<AtomicBool>, oneshot::Sender<Vec<Heard>>);

/// Whisper's own thread, behind everything else on the PC: it ends, and its model goes, with
/// the sender.
fn whisper(app: &Jai) -> mpsc::Sender<Clip> {
    let (clips, heard) = mpsc::channel::<Clip>();
    let config = app.config().snapshot();
    let _ = std::thread::Builder::new().name("jai-lyric-ear".into()).spawn(move || {
        crate::platform::lower_thread_priority();
        let mut ear = crate::stt::WordEar::load(&config);
        for (pcm, known, called_off, reply) in heard {
            let words = crate::crash_guard::guard("the lyrics' word times", || ear.as_mut().map(|e| e.hear(&pcm, &known, &called_off)));
            let _ = reply.send(words.flatten().unwrap_or_default());
        }
    });
    clips
}

async fn listen(app: Jai) {
    let mut whisper_thread: Option<mpsc::Sender<Clip>> = None;
    let mut samples: Vec<f32> = Vec::new();
    let (mut song, mut began) = (String::new(), 0.0f32);
    let mut off: Vec<f32> = Vec::new();
    let mut rests = true;
    let mut needed = std::time::Instant::now();
    while crate::party_lyrics::is_on() {
        tokio::time::sleep(Duration::from_millis(200)).await;
        let wanted = crate::music_lyrics::to_hear();
        let game = crate::vram_guard::game_now().is_some();
        if wanted.is_some() {
            needed = std::time::Instant::now();
        }
        let other = game || crate::hud_feel::subtitles().is_some() || app.hud_state().state == "speaking";
        if wanted.is_none() || other {
            // (A game, the subtitles' turn, or his own voice over the music. With nothing to hear, what
            // was heard is kept: one failed answer of the player is no end of the song, and whether it
            // goes on where it was is seen below.)
            if !std::mem::replace(&mut rests, true) {
                tracing::debug!("[MUSIC] Does not listen to the words ({})", if other { "something else goes first" } else { "nothing to hear" });
            }
            if other {
                samples.clear();
            }
            // (The model makes room for a game at once, and goes after a minute without use.)
            if game || needed.elapsed() > Duration::from_secs(60) {
                whisper_thread = None;
            }
            continue;
        }
        let Some((key, place, lyrics)) = wanted else { continue };
        rests = false;
        pc_audio::listen_to(Use::Speech, pc_audio::source(Use::Spectrum));
        pc_audio::want(Use::Speech, true);
        samples.extend(pc_audio::take_speech());
        let starts = place - TAP - samples.len() as f32 / SPEECH_RATE as f32;
        // (Another song or other lyrics, a jump in it, or a hole in what was heard: from here on anew.)
        if key != song || (starts - began).abs() > 0.4 {
            if key != song {
                off.clear();
            }
            if !samples.is_empty() {
                tracing::debug!("[MUSIC] Listens to the words anew from {place:.1} s ({:+.2} s off)", starts - began);
            }
            (song, began) = (key, place - TAP);
            samples.clear();
            continue;
        }
        let end = starts + samples.len() as f32 / SPEECH_RATE as f32;
        let Some(lines) = next_lines(&lyrics, starts, end) else {
            // (A break in the singing: only the last bit is kept, for the line after it.)
            let over = samples.len().saturating_sub((CLIP.1 * SPEECH_RATE as f32) as usize);
            samples.drain(..over);
            began = starts + over as f32 / SPEECH_RATE as f32;
            continue;
        };
        let at = |s: f32| (((s - starts) * SPEECH_RATE as f32).max(0.0) as usize).min(samples.len());
        let (from, to, next) = (at(lyrics.lines[lines.start].at - ROUND), at(ends(&lyrics.lines, lines.end - 1) + ROUND), at(ends(&lyrics.lines, lines.end - 1) - ROUND));
        let (clip, clip_at) = (samples[from..to].to_vec(), starts + from as f32 / SPEECH_RATE as f32);
        samples.drain(..next);
        began = starts + next as f32 / SPEECH_RATE as f32;
        let known = lyrics.lines[lines.clone()].iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join(" ");
        let sent = std::time::Instant::now();
        let (called_off, (reply, mut words)) = (Arc::new(AtomicBool::new(false)), oneshot::channel());
        *HEARING.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::clone(&called_off));
        let _ = whisper_thread.get_or_insert_with(|| whisper(&app)).send((clip, known, called_off, reply));
        // (He goes on listening meanwhile: the tap closes a few seconds after the last wish, and on
        // the processor a clip takes longer. Most of a song went unheard by that.)
        let words = loop {
            match tokio::time::timeout(Duration::from_secs(1), &mut words).await {
                Ok(heard) => break heard.unwrap_or_default(),
                Err(_) => pc_audio::want(Use::Speech, true),
            }
        };
        *HEARING.lock().unwrap_or_else(|e| e.into_inner()) = None;
        let words: Vec<Heard> = words.into_iter().map(|h| Heard { from: h.from + clip_at, to: h.to + clip_at, ..h }).collect();
        tracing::debug!("[MUSIC] Lines {} to {} heard in {:.1} s: {} words", lines.start + 1, lines.end, sent.elapsed().as_secs_f32(), words.len());
        crate::music_lyrics::heard(&lyrics, |lyrics| work_in(lyrics, lines, &words, &mut off)).await;
    }
    pc_audio::want(Use::Speech, false);
}

/// When line `i` is over (s): as the next one begins, eight seconds after its own beginning at
/// the latest.
fn ends(lines: &[Line], i: usize) -> f32 {
    lines.get(i + 1).map_or(f32::MAX, |next| next.at).min(lines[i].at + 8.0)
}

/// The lines to hear next: those that were sung whole between `from` and `to`, once they are
/// enough; none while there is nothing left to learn of them.
fn next_lines(lyrics: &Lyrics, from: f32, to: f32) -> Option<Range<usize>> {
    let lines = &lyrics.lines;
    let start = lines.iter().position(|l| l.at >= from && (!lyrics.checked || l.words.is_empty()))?;
    let count = (start..lines.len()).take_while(|i| ends(lines, *i) + ROUND <= to && ends(lines, *i) - lines[start].at <= CLIP.1 - 2.0 * ROUND).count();
    let end = start + count;
    // (Enough, or no more comes: the song's last line, or a long one after it.)
    let full = count > 0 && (ends(lines, end - 1) - lines[start].at >= CLIP.0 || end == lines.len() || ends(lines, end) - lines[start].at > CLIP.1 - 2.0 * ROUND);
    full.then_some(start..end)
}

/// Works what was heard of `lines` into the lyrics: the whole song moved where it is off as a
/// whole (`off`: by how much its words were so far), and times for the words that had none.
fn work_in(lyrics: &mut Lyrics, lines: Range<usize>, heard: &[Heard], off: &mut Vec<f32>) {
    // (In lyrics timed by the line, a line before these that has words was heard before: it stands.)
    let by_word = lyrics.lines[lines.start..].iter().any(|l| !l.words.is_empty());
    if !lyrics.checked {
        off.extend(misses(&lyrics.lines[lines.clone()], heard));
        if let Some(shift) = shifted(off, if by_word { 12 } else { 4 }) {
            lyrics.checked = true;
            // (Less than this is as much Whisper's own error as the lyrics'.)
            if shift.abs() > if by_word { 0.06 } else { 0.15 } {
                for line in lyrics.lines.iter_mut().filter(|l| by_word || l.words.is_empty()) {
                    line.at += shift;
                    line.words.iter_mut().for_each(|w| *w = (w.0 + shift, w.1 + shift));
                }
                tracing::info!("[MUSIC] The lyrics were {:.0} ms {}: moved", shift.abs() * 1000.0, if shift > 0.0 { "early" } else { "late" });
            }
        }
    }
    let mut placed = lyrics.lines[lines.clone()].to_vec();
    place(&mut placed, heard);
    for (line, placed) in lyrics.lines[lines].iter_mut().zip(placed) {
        if line.words.is_empty() {
            *line = placed;
        }
    }
    // (A word misheard must not put a line before the one sung before it.)
    for l in 1..lyrics.lines.len() {
        lyrics.lines[l].at = lyrics.lines[l].at.max(lyrics.lines[l - 1].at);
    }
}

// ----------------------------------------------------------------------------- matching ----

fn plain(word: &str) -> String {
    word.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// How many of the known words were heard at all.
pub fn hits(known: &str, heard: &[Heard]) -> usize {
    let mut left: Vec<String> = heard.iter().map(|h| plain(&h.word)).collect();
    known.split_whitespace().filter(|word| left.iter().position(|l| *l == plain(word)).map(|i| left.swap_remove(i)).is_some()).count()
}

/// Each word of `lines` (line, word, its letters, about when it is sung by its line's time).
fn known(lines: &[Line]) -> Vec<(usize, usize, String, f32)> {
    let mut all = Vec::new();
    for (l, line) in lines.iter().enumerate() {
        let ends = lines.get(l + 1).map_or(line.at + 5.0, |next| next.at).min(line.at + 10.0);
        all.extend(crate::party_styles::words_of(&line.text).iter().enumerate().map(|(w, (word, share))| (l, w, plain(word), line.at + share * (ends - line.at) * 0.85)));
    }
    all
}

/// Which heard word is which known one, in order: the pairing whose words are the most alike.
fn pair(known: &[(usize, usize, String, f32)], heard: &[Heard]) -> Vec<(usize, usize)> {
    let heard: Vec<(String, f32)> = heard.iter().map(|h| (plain(&h.word), h.from)).collect();
    let alike = |k: &(usize, usize, String, f32), h: &(String, f32)| {
        let off = (k.3 - h.1).abs();
        let same = if off > NEAR || k.2.is_empty() || h.0.is_empty() { 0.0 } else { strsim::normalized_levenshtein(&k.2, &h.0) as f32 };
        if same < 0.6 { 0.0 } else { same - 0.1 * off }
    };
    let (n, m) = (known.len(), heard.len());
    let mut best = vec![vec![0.0f32; m + 1]; n + 1];
    for i in 1..=n {
        for j in 1..=m {
            best[i][j] = best[i - 1][j].max(best[i][j - 1]).max(best[i - 1][j - 1] + alike(&known[i - 1], &heard[j - 1]));
        }
    }
    let (mut i, mut j, mut pairs) = (n, m, Vec::new());
    while i > 0 && j > 0 {
        if best[i][j] == best[i - 1][j] {
            i -= 1;
        } else if best[i][j] == best[i][j - 1] {
            j -= 1;
        } else {
            (i, j) = (i - 1, j - 1);
            pairs.push((i, j));
        }
    }
    pairs.reverse();
    pairs
}

/// Gives every line of `lines` of which at least half the words were heard the times they were
/// heard at (a word that was not stands between those about it); how many lines that is.
fn place(lines: &mut [Line], heard: &[Heard]) -> usize {
    let known = known(lines);
    let mut times: Vec<Option<(f32, f32)>> = vec![None; known.len()];
    for (k, h) in pair(&known, heard) {
        times[k] = Some((heard[h].from, heard[h].to));
    }
    let mut placed = 0;
    for l in 0..lines.len() {
        let of: Vec<usize> = (0..known.len()).filter(|k| known[*k].0 == l).collect();
        let sung: Vec<(f32, f32)> = of.iter().filter_map(|k| times[*k]).collect();
        if sung.is_empty() || sung.len() * 2 < of.len() {
            continue;
        }
        let letters = |k: usize| known[k].2.chars().count().max(1) as f32;
        // (How long a letter lasts in this line, by the words that were heard.)
        let pace = (sung.iter().map(|(from, to)| to - from).sum::<f32>() / of.iter().filter(|k| times[**k].is_some()).map(|k| letters(*k)).sum::<f32>()).clamp(0.03, 0.25);
        let mut words: Vec<(f32, f32)> = Vec::with_capacity(of.len());
        let mut i = 0;
        while i < of.len() {
            if let Some((from, to)) = times[of[i]] {
                // (Whisper stretches a line's first word back into the rest before it: it begins about where
                // its line does.)
                let rest = (lines[l].at - 0.05).min(to - 0.15);
                let from = words.last().map_or(from.max(rest), |before: &(f32, f32)| from.max(before.1.min(from + 0.2)));
                words.push((from, to.max(from + 0.05)));
                i += 1;
                continue;
            }
            // (The words up to the next one heard share the time between by their letters.)
            let next = (i..of.len()).find(|n| times[of[*n]].is_some()).unwrap_or(of.len());
            let all: f32 = (i..next).map(|n| letters(of[n])).sum();
            let wanted = all * pace;
            let (from, to) = match (words.last().map(|w| w.1), of.get(next).and_then(|k| times[*k])) {
                (Some(before), Some((after, _))) => (before.min(after), after),
                (Some(before), None) => (before, before + wanted),
                (None, Some((after, _))) => (after - wanted, after),
                (None, None) => unreachable!("a line is placed by a word that was heard"),
            };
            let mut at = from.max(0.0);
            for n in i..next {
                let ends = at + (to - from) * letters(of[n]) / all;
                words.push((at, ends));
                at = ends;
            }
            i = next;
        }
        (lines[l].at, lines[l].words) = (words[0].0, words);
        placed += 1;
    }
    placed
}

/// How far each word that was heard is off its time in the lyrics (s; more: they have it too
/// early): every word of a line that tells them, the first one of any other.
fn misses(lines: &[Line], heard: &[Heard]) -> Vec<f32> {
    let known = known(lines);
    let told = |(l, w): (usize, usize)| lines[l].words.get(w).map(|w| w.0).or((w == 0).then_some(lines[l].at));
    pair(&known, heard).into_iter().filter_map(|(k, h)| Some(heard[h].from - told((known[k].0, known[k].1))?)).collect()
}

/// By how much a whole song is off: the middle of what its words are, once there are enough of
/// them and they agree.
fn shifted(off: &[f32], enough: usize) -> Option<f32> {
    let mut off = off.to_vec();
    off.sort_by(f32::total_cmp);
    let (n, agree) = (off.len(), |a: usize, b: usize| off[b] - off[a] < 0.35);
    (n >= enough && agree(n / 4, n - 1 - n / 4)).then(|| off[n / 2])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(at: f32, text: &str) -> Line {
        Line { at, text: text.into(), words: Vec::new() }
    }

    fn heard(words: &[(&str, f32)]) -> Vec<Heard> {
        words.iter().map(|(word, from)| Heard { word: word.to_string(), from: *from, to: from + 0.3 }).collect()
    }

    #[test]
    fn heard_words_give_the_known_ones_their_times() {
        let mut lines = vec![line(10.0, "The lamps are burning low"), line(14.0, "and the lamps go out"), line(18.0, "Nobody heard a thing here")];
        // ("burning" was heard as "burnin", "are" and "go" not at all, and the third line hardly.)
        let words = heard(&[("the", 10.4), ("lamps", 10.8), ("burnin'", 12.0), ("low", 13.0), ("And", 14.3), ("the", 14.6), ("lamps,", 14.9), ("out", 16.0), ("thing", 19.0)]);
        assert_eq!(place(&mut lines, &words), 2);
        let starts: Vec<f32> = lines[0].words.iter().map(|w| w.0).collect();
        assert_eq!(starts.len(), 5);
        assert!((starts[0] - 10.4).abs() < 0.01 && (starts[1] - 10.8).abs() < 0.01 && (starts[3] - 12.0).abs() < 0.01, "{starts:?}");
        assert!(starts[2] > 10.8 && starts[2] < 12.0, "an unheard word stands between its neighbours: {starts:?}");
        assert_eq!(lines[0].at, 10.4, "the line begins with its first word");
        assert!(lines[1].words.windows(2).all(|w| w[0].0 < w[1].0), "in order: {:?}", lines[1].words);
        assert!(lines[2].words.is_empty(), "a line hardly heard keeps what it had");
        let mut lines = vec![line(10.0, "Nobody heard a thing")];
        place(&mut lines, &[Heard { word: "nobody".into(), from: 9.6, to: 10.4 }, Heard { word: "heard".into(), from: 10.4, to: 10.8 }, Heard { word: "a".into(), from: 10.8, to: 10.9 }]);
        assert!((lines[0].at - 9.95).abs() < 0.01, "not from the rest before the line: {:?}", lines[0]);
    }

    #[test]
    fn one_line_heard_over_and_over_hits_few_of_the_known_words() {
        let known = "The lamps are burning low, and the lamps go out";
        assert_eq!(hits(known, &heard(&[("the", 0.0), ("lamps", 0.4), ("are", 0.8), ("burning", 1.2), ("low", 1.6), ("and", 2.0), ("the", 2.4), ("Lamps", 2.8), ("go", 3.2), ("out.", 3.6)])), 10);
        assert_eq!(hits(known, &heard(&[("the", 0.0), ("lamps", 0.4), ("the", 0.8), ("lamps", 1.2), ("the", 1.6), ("lamps", 2.0)])), 4);
        assert_eq!(hits(known, &[]), 0);
    }

    #[test]
    fn a_whole_song_that_is_off_is_moved_and_its_words_timed() {
        let lines: Vec<Line> = ["One two", "Three four", "Five six", "Seven eight", "Nine ten"].iter().enumerate().map(|(i, t)| line(10.0 + 4.0 * i as f32, t)).collect();
        let late = heard(&[("one", 10.8), ("two", 11.3), ("three", 14.9), ("five", 18.7), ("seven", 22.8), ("nine", 27.5)]);
        let mut lyrics = Lyrics { lines: lines.clone(), source: "a test".into(), checked: false };
        work_in(&mut lyrics, 0..5, &late, &mut Vec::new());
        assert!(lyrics.checked && (lyrics.lines[1].at - 14.9).abs() < 0.01, "{:?}", lyrics.lines[1]);
        assert!(lyrics.lines.iter().all(|l| l.words.len() == 2), "each line had half its words heard");
        // (Told only by the second clip: what the first one timed stays where it was heard.)
        let (mut lyrics, mut off) = (Lyrics { lines: lines.clone(), source: "a test".into(), checked: false }, Vec::new());
        work_in(&mut lyrics, 0..2, &late[..3], &mut off);
        work_in(&mut lyrics, 2..5, &late[3..], &mut off);
        assert!(lyrics.checked && (lyrics.lines[0].at - 10.8).abs() < 0.01 && (lyrics.lines[4].at - 27.5).abs() < 0.01, "{:?}", lyrics.lines);
        // (Too few lines to tell, or other words altogether: nothing is moved.)
        for (words, n) in [(&late[..3], 2), (&heard(&[("zebra", 10.0), ("cloud", 14.0), ("paper", 18.0), ("stone", 22.0)])[..], 5)] {
            let mut lyrics = Lyrics { lines: lines.clone(), source: "a test".into(), checked: false };
            work_in(&mut lyrics, 0..n, words, &mut Vec::new());
            assert!(!lyrics.checked && lyrics.lines[4].at == 26.0, "{words:?}");
        }
        assert_eq!(shifted(&[0.0, 0.9, -0.7, 0.5, -0.4], 4), None, "words that don't agree say nothing");
    }

    #[test]
    fn whole_lines_are_heard_a_few_at_a_time() {
        let lines: Vec<Line> = (0..12).map(|i| line(10.0 + 4.0 * i as f32, "words of a line")).collect();
        let mut lyrics = Lyrics { lines, source: "a test".into(), checked: false };
        assert_eq!(next_lines(&lyrics, 9.0, 20.0), None, "too little yet");
        assert_eq!(next_lines(&lyrics, 9.0, 27.5), Some(0..4), "four whole lines, sixteen seconds");
        assert_eq!(next_lines(&lyrics, 12.0, 31.5), Some(1..5), "not the line it came in on");
        assert_eq!(next_lines(&lyrics, 45.0, 64.0), Some(9..12), "the song's last lines, however few");
        (lyrics.checked, lyrics.lines[1].words) = (true, vec![(14.0, 14.5); 4]);
        assert_eq!(next_lines(&lyrics, 12.0, 40.0), Some(2..7), "a line whose words are timed is passed over");
        lyrics.lines.iter_mut().for_each(|l| l.words = vec![(l.at, l.at); 4]);
        assert_eq!(next_lines(&lyrics, 12.0, 40.0), None, "nothing left to learn");
    }
}
