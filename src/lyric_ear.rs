//! Listens along to the song that plays. Its sound alone tells by how much the words' times are
//! off, all through the song (`lyric_sound`). Where only the lines are timed, Whisper hears on this
//! PC when each word is sung: what it hears is laid against the words that are known, so a word it
//! mishears costs that word's time and never the text (Sir, 2026-12-16). Words that nobody timed at
//! all it finds by what it hears, and what was played beside a game it hears when the game is over
//! (Sir, 2026-12-27).

use crate::app::Jai;
use crate::lyric_sound::{self, LOOKS, UNHEARD};
use crate::lyric_source::{Line, Lyrics, Song};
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

/// A clip, what is sung in it as far as that is known, in which language, its call-off flag, and
/// where the words go.
type Clip = (Vec<f32>, String, Option<&'static str>, Arc<AtomicBool>, oneshot::Sender<Vec<Heard>>);

/// Whisper's own thread, behind everything else on the PC: it ends, and its model goes, with
/// the sender.
fn whisper(app: &Jai) -> mpsc::Sender<Clip> {
    let (clips, heard) = mpsc::channel::<Clip>();
    let config = app.config().snapshot();
    let _ = std::thread::Builder::new().name("jai-lyric-ear".into()).spawn(move || {
        crate::platform::lower_thread_priority();
        let mut ear = crate::stt::WordEar::load(&config);
        for (pcm, known, tongue, called_off, reply) in heard {
            let words = crate::crash_guard::guard("the lyrics' word times", || ear.as_mut().map(|e| e.hear(&pcm, &known, tongue, &called_off)));
            let _ = reply.send(words.flatten().unwrap_or_default());
        }
    });
    clips
}

/// What Whisper hears in a clip that begins `at` into the song, told that `known` is sung there;
/// None when Sir's own speech went first.
async fn hear(app: &Jai, ear: &mut Option<mpsc::Sender<Clip>>, clip: &[f32], at: f32, known: &str, tongue: Option<&'static str>) -> Option<Vec<Heard>> {
    let (called_off, (reply, mut words)) = (Arc::new(AtomicBool::new(false)), oneshot::channel());
    *HEARING.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::clone(&called_off));
    let _ = ear.get_or_insert_with(|| whisper(app)).send((clip.to_vec(), known.into(), tongue, Arc::clone(&called_off), reply));
    // (He goes on listening meanwhile: the tap closes a few seconds after the last wish, and on
    // the processor a clip takes longer. Most of a song went unheard by that.)
    let words = loop {
        match tokio::time::timeout(Duration::from_secs(1), &mut words).await {
            Ok(heard) => break heard.unwrap_or_default(),
            Err(_) => pc_audio::want(Use::Speech, crate::party_lyrics::is_on()),
        }
    };
    *HEARING.lock().unwrap_or_else(|e| e.into_inner()) = None;
    (!called_off.load(Ordering::Acquire)).then(|| words.into_iter().map(|h| Heard { from: h.from + at, to: h.to + at, ..h }).collect())
}

/// Which of two hearings has more of the words that are sung there.
fn fuller(known: &str, one: Vec<Heard>, other: Vec<Heard>) -> Vec<Heard> {
    if hits(known, &other) > hits(known, &one) { other } else { one }
}

/// A part of a song whose words nobody timed that he could not hear while it played (beside a game,
/// or it was over first): heard when nothing else is to be heard.
struct PutBy {
    song: Song,
    lyrics: Arc<Lyrics>,
    began: f32,
    /// (Two bytes each: four minutes take eight megabytes.)
    samples: Vec<i16>,
}

/// How much Whisper hears of such a song at once (s).
const HEARD_AT_ONCE: f32 = 16.0;
/// How much is put by at most (s): five songs or so, and in what pieces.
const PUT_BY: f32 = 1500.0;
const PIECE: f32 = 400.0;

impl PutBy {
    /// None for a part too short to hear anything in.
    fn new((song, lyrics): (Song, Arc<Lyrics>), began: f32, samples: &[f32]) -> Option<Self> {
        (seconds(samples.len()) > 3.0).then(|| Self { song, lyrics, began, samples: samples.iter().map(|s| (s * 32_767.0) as i16).collect() })
    }

    /// Hears all of it and keeps what it learns; what is left when something else goes first.
    async fn work_through(mut self, app: &Jai, ear: &mut Option<mpsc::Sender<Clip>>) -> Option<Self> {
        let mut lyrics = crate::lyric_source::kept(&self.song).filter(|l| l.source == self.lyrics.source).unwrap_or_else(|| (*self.lyrics).clone());
        let mut by_ear = ByEar::new(&lyrics);
        while lyrics.guessed() && seconds(self.samples.len()) > ROUND && crate::vram_guard::game_now().is_none() && !crate::music_lyrics::to_hear().is_some_and(|w| for_whisper(&w.2)) {
            let clip: Vec<f32> = self.samples.iter().take(samples_in(HEARD_AT_ONCE)).map(|s| f32::from(*s) / 32_768.0).collect();
            let span = (self.began, self.began + seconds(clip.len()));
            if !by_ear.hear(app, ear, &clip, span.0).await {
                // (Sir speaks: the same clip once more, a little later.)
                tokio::time::sleep(Duration::from_secs(3)).await;
                continue;
            }
            by_ear.tell(&mut lyrics, span.1, self.song.length);
            if clip.len() == self.samples.len() {
                self.samples.clear();
                break;
            }
            let next = goes_on(&lyrics.lines, span, 0.0);
            self.samples.drain(..samples_in(next - span.0).min(self.samples.len()));
            self.began = next;
        }
        let left = lyrics.guessed() && seconds(self.samples.len()) > ROUND;
        tracing::info!("[MUSIC] Heard afterwards: {} of {} lines of '{}' have their times", lyrics.lines.iter().filter(|l| !l.words.is_empty()).count(), lyrics.lines.len(), self.song.title);
        crate::music_lyrics::learnt(self.song.clone(), lyrics).await;
        left.then_some(self)
    }
}

/// Whether nobody timed the words of a song, only its lines or not even those.
fn for_whisper(lyrics: &Lyrics) -> bool {
    (lyrics.guessed() || !lyrics.by_word()) && !lyrics.in_signs()
}

fn seconds(samples: usize) -> f32 {
    samples as f32 / SPEECH_RATE as f32
}

fn samples_in(seconds: f32) -> usize {
    (seconds.max(0.0) * SPEECH_RATE as f32) as usize
}

fn text(lines: &[Line]) -> String {
    lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join(" ")
}

/// The language most of the lines are in, as Whisper calls it (a singer it often takes for one of
/// another country); None where that is not clear.
fn tongue(lines: &[Line]) -> Option<&'static str> {
    use crate::phonemizer::{looks_english, sentence_language, Lang};
    let told: Vec<Lang> = lines.iter().filter_map(|l| Some(sentence_language(&l.text)).filter(|lang| *lang != Lang::En || looks_english(&l.text))).collect();
    let (lang, count) = told.iter().map(|lang| (*lang, told.iter().filter(|other| *other == lang).count())).max_by_key(|(_, count)| *count)?;
    (count >= 4 && count * 10 >= told.len() * 7).then_some(match lang {
        Lang::En => "en",
        Lang::De => "de",
        Lang::Fr => "fr",
        Lang::Es => "es",
        Lang::It => "it",
        Lang::Pt => "pt",
        Lang::Nl => "nl",
    })
}

async fn listen(app: Jai) {
    let mut whisper_thread: Option<mpsc::Sender<Clip>> = None;
    let mut put_by: Vec<PutBy> = Vec::new();
    let mut samples: Vec<f32> = Vec::new();
    let (mut song, mut began) = (None::<Song>, 0.0f32);
    // (The song that plays, if nobody timed its words: what is left of `samples` is heard later.)
    let mut waits: Option<(Song, Arc<Lyrics>)> = None;
    let mut by_ear: Option<ByEar> = None;
    // (What begins in the song, by the look, and where it was last looked at.)
    let (mut begun, mut looked) = (Vec::<f32>::new(), 0.0f32);
    let (mut source, mut off) = (String::new(), Vec::<f32>::new());
    let mut rests = true;
    let mut needed = std::time::Instant::now();
    loop {
        let on = crate::party_lyrics::is_on();
        if !on {
            put_by.extend(waits.take().and_then(|of| PutBy::new(of, began, &std::mem::take(&mut samples))));
            pc_audio::want(Use::Speech, false);
            if put_by.is_empty() {
                break;
            }
        }
        while put_by.iter().map(|part| seconds(part.samples.len())).sum::<f32>() > PUT_BY {
            put_by.remove(0);
        }
        tokio::time::sleep(Duration::from_millis(if on { 200 } else { 5000 })).await;
        let game = crate::vram_guard::game_now().is_some();
        let wanted = crate::music_lyrics::to_hear();
        // (Whisper is for the words nobody timed, and never beside a game.)
        let untimed = !game && wanted.as_ref().is_some_and(|w| for_whisper(&w.2));
        if !game && !untimed && !put_by.is_empty() {
            let left = put_by.remove(0).work_through(&app, &mut whisper_thread).await;
            put_by.extend(left);
            // (It may have been this very song.)
            (by_ear, needed) = (None, std::time::Instant::now());
            continue;
        }
        if untimed {
            needed = std::time::Instant::now();
        }
        // (The model makes room for a game at once, and goes after a minute without use.)
        if game || needed.elapsed() > Duration::from_secs(60) {
            whisper_thread = None;
        }
        if !on {
            continue;
        }
        let guessed = wanted.as_ref().is_some_and(|w| w.2.guessed());
        let other = crate::hud_feel::subtitles().is_some() || app.hud_state().state == "speaking";
        let Some((playing, place, lyrics, late)) = wanted.filter(|_| !other) else {
            // (The subtitles' turn, or his own voice over the music. With nothing to hear, what was heard
            // is kept: one failed answer of the player is no end of the song, and whether it goes on
            // where it was is seen below.)
            if !std::mem::replace(&mut rests, true) {
                tracing::debug!("[MUSIC] Does not listen to the words ({})", if other { "something else goes first" } else { "nothing to hear" });
            }
            if other {
                put_by.extend(waits.take().and_then(|of| PutBy::new(of, began, &samples)));
                samples.clear();
            }
            continue;
        };
        rests = false;
        pc_audio::listen_to(Use::Speech, pc_audio::source(Use::Spectrum));
        pc_audio::want(Use::Speech, true);
        let new = pc_audio::take_speech();
        let starts = place - TAP - seconds(samples.len() + new.len());
        // (Another song, a jump in it, or a hole in what was heard: from here on anew.)
        if song.as_ref() != Some(&playing) || (starts - began).abs() > 0.4 {
            put_by.extend(waits.take().and_then(|of| PutBy::new(of, began, &samples)));
            if song.as_ref() != Some(&playing) {
                begun.clear();
                by_ear = None;
            }
            if !samples.is_empty() {
                tracing::debug!("[MUSIC] Listens to the words anew from {place:.1} s ({:+.2} s off)", starts - began);
            }
            (song, began) = (Some(playing), place - TAP);
            (source, looked) = (String::new(), began);
            samples.clear();
            continue;
        }
        samples.extend(new);
        waits = guessed.then(|| (playing.clone(), Arc::clone(&lyrics)));
        if source != lyrics.source {
            source = lyrics.source.clone();
            off.clear();
        }
        // (The sound comes in blocks: one look at the clock is off by up to one, many are not.)
        began += 0.1 * (starts - began);
        let (starts, end) = (began, began + seconds(samples.len()));
        if end - looked > 1.0 {
            looked = end;
            note(&mut begun, &samples, starts);
            if let Some((place, by)) = sung_off(&begun, &lyrics, end, late) {
                crate::music_lyrics::sung_later(&lyrics, place, by).await;
            }
        }
        if guessed && game {
            // (An hour of music: in pieces, of which the newest are kept.)
            if seconds(samples.len()) > PIECE {
                put_by.extend(waits.take().and_then(|of| PutBy::new(of, starts, &std::mem::take(&mut samples))));
                began = end;
            }
            continue;
        }
        if untimed && guessed {
            let by_ear = by_ear.get_or_insert_with(|| ByEar::new(&lyrics));
            if !by_ear.due((starts, end), playing.length) {
                continue;
            }
            // (On the processor he falls behind: what is sung now goes first.)
            let over = samples.len().saturating_sub(samples_in(2.0 * HEARD_AT_ONCE));
            if over > 0 {
                let over = over + samples_in(HEARD_AT_ONCE);
                put_by.extend(PutBy::new((playing, lyrics), starts, &samples[..over]));
                samples.drain(..over);
                began += seconds(over);
                continue;
            }
            let clip = &samples[..samples.len().min(samples_in(HEARD_AT_ONCE))];
            let span = (starts, starts + seconds(clip.len()));
            let mut next = span.1 - ROUND;
            if open(&lyrics, span) {
                if !by_ear.hear(&app, &mut whisper_thread, clip, starts).await {
                    continue;
                }
                let mut heard = (*lyrics).clone();
                by_ear.tell(&mut heard, span.1, playing.length);
                next = goes_on(&heard.lines, span, by_ear.back());
                tracing::debug!("[MUSIC] {:.0} to {:.0} s heard in {:.1} s: {} lines have their times", span.0, span.1, by_ear.took, heard.lines.iter().filter(|l| !l.words.is_empty()).count());
                crate::music_lyrics::heard(&lyrics, |lyrics| *lyrics = heard).await;
            }
            samples.drain(..samples_in(next - starts).min(samples.len()));
            began = next;
            continue;
        }
        let Some(lines) = next_lines(&lyrics, starts, end).filter(|_| untimed) else {
            // (A break in the singing, or nothing for Whisper: only the last bit is kept.)
            let over = samples.len().saturating_sub(samples_in(if untimed { CLIP.1 } else { NOTED }));
            samples.drain(..over);
            began = starts + seconds(over);
            continue;
        };
        let at = |s: f32| (((s - starts) * SPEECH_RATE as f32).max(0.0) as usize).min(samples.len());
        let (from, to, next) = (at(lyrics.lines[lines.start].at - ROUND), at(ends(&lyrics.lines, lines.end - 1) + ROUND), at(ends(&lyrics.lines, lines.end - 1) - ROUND));
        let (clip, clip_at) = (samples[from..to].to_vec(), starts + seconds(from));
        samples.drain(..next);
        began = starts + seconds(next);
        let (known, tongue) = (text(&lyrics.lines[lines.clone()]), tongue(&lyrics.lines));
        let sent = std::time::Instant::now();
        let Some(mut words) = hear(&app, &mut whisper_thread, &clip, clip_at, &known, tongue).await else { continue };
        // (Told what is sung, Whisper times it best; but one time in three it takes it as said
        // already, and hears next to nothing or one line over and over. Then once more, untold.)
        if hits(&known, &words) * 10 < known.split_whitespace().count() * 9 {
            if let Some(untold) = hear(&app, &mut whisper_thread, &clip, clip_at, "", tongue).await {
                words = fuller(&known, words, untold);
            }
        }
        tracing::debug!("[MUSIC] Lines {} to {} heard in {:.1} s: {} words", lines.start + 1, lines.end, sent.elapsed().as_secs_f32(), words.len());
        crate::music_lyrics::heard(&lyrics, |lyrics| work_in(lyrics, lines, &words, &mut off)).await;
    }
}

/// How much of the sound is looked at each time (s).
const NOTED: f32 = 4.0;

/// Notes into `begun`, the whole song's, what begins in the last seconds of `samples` (they begin
/// `starts` into the song).
fn note(begun: &mut Vec<f32>, samples: &[f32], starts: f32) {
    /// How far from either end of a piece a look knows what is usual about it.
    const EDGE: usize = 45;
    let from = samples.len().saturating_sub((NOTED * SPEECH_RATE as f32) as usize);
    let first = ((starts + from as f32 / SPEECH_RATE as f32) * LOOKS).round() as isize;
    let looks = lyric_sound::begins(&samples[from..]);
    for (i, look) in looks.iter().enumerate().take(looks.len().saturating_sub(EDGE)).skip(EDGE) {
        let Ok(at) = usize::try_from(first + i as isize) else { continue };
        if begun.len() <= at {
            begun.resize(at + 1, UNHEARD);
        }
        begun[at] = *look;
    }
}

/// How much later than their times the words up to `now` are sung, and where in the song that is
/// true (s), by the sound of the last of them; `late`: how much it was until now.
fn sung_off(begun: &[f32], lyrics: &Lyrics, now: f32, late: f32) -> Option<(f32, f32)> {
    /// How many words are asked: fewer are soon unsure, more are too slow where a song drifts.
    const LAST: usize = 60;
    let heard = |at: &f32| *at < now && begun.get((at * LOOKS) as usize).is_some_and(|b| *b != UNHEARD);
    let words: Vec<f32> = lyrics.lines.iter().flat_map(|l| &l.words).map(|w| w.0 + late).filter(heard).collect();
    let words = &words[words.len().saturating_sub(LAST)..];
    // (Apple's times are off by a tenth of a second now and then, NetEase's by a third.)
    let more = lyric_sound::off(begun, words, if lyrics.exact() { 0.1 } else { 0.2 })?;
    Some((words[words.len() / 2], late + more))
}

/// When line `i` is over (s): as the next one begins, eight seconds after its own beginning at
/// the latest.
fn ends(lines: &[Line], i: usize) -> f32 {
    lines.get(i + 1).map_or(f32::MAX, |next| next.at).min(lines[i].at + 8.0)
}

/// The lines to hear next: those without words that were sung whole between `from` and `to`, once
/// they are enough.
fn next_lines(lyrics: &Lyrics, from: f32, to: f32) -> Option<Range<usize>> {
    let lines = &lyrics.lines;
    let start = lines.iter().position(|l| l.at >= from && l.words.is_empty())?;
    let count = (start..lines.len()).take_while(|i| ends(lines, *i) + ROUND <= to && ends(lines, *i) - lines[start].at <= CLIP.1 - 2.0 * ROUND).count();
    let end = start + count;
    // (Enough, or no more comes: the song's last line, or a long one after it.)
    let full = count > 0 && (ends(lines, end - 1) - lines[start].at >= CLIP.0 || end == lines.len() || ends(lines, end) - lines[start].at > CLIP.1 - 2.0 * ROUND);
    full.then_some(start..end)
}

/// Works what was heard of `lines` into the lyrics: all the lines nobody heard yet moved where they
/// are off as a whole (`off`: by how much those heard were), and times for the words.
fn work_in(lyrics: &mut Lyrics, lines: Range<usize>, heard: &[Heard], off: &mut Vec<f32>) {
    if !lyrics.placed {
        off.extend(misses(&lyrics.lines[lines.clone()], heard));
        if let Some(shift) = shifted(off) {
            lyrics.placed = true;
            // (Less than this is as much Whisper's own error as the lyrics'.)
            if shift.abs() > 0.15 {
                lyrics.lines.iter_mut().filter(|l| l.words.is_empty()).for_each(|line| line.at += shift);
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

/// A song whose words nobody timed, as far as it was heard. All that was heard of it is laid against
/// its whole text each time, so what comes later puts right what was taken wrongly before.
struct ByEar {
    /// As they were found: the lines not heard yet keep their distances.
    lines: Vec<Line>,
    heard: Vec<Heard>,
    /// Up to where the song was heard, and when somebody sang there first and last.
    until: f32,
    sang: Option<(f32, f32)>,
    /// How long he took to hear the last clip (s).
    took: f32,
}

impl ByEar {
    fn new(lyrics: &Lyrics) -> Self {
        // (A line heard another time stands there like one heard now.)
        let heard = lyrics.lines.iter().flat_map(|l| l.text.split_whitespace().zip(&l.words)).map(|(word, (from, to))| Heard { word: word.into(), from: *from, to: *to });
        Self { heard: heard.collect(), lines: lyrics.lines.clone(), until: 0.0, sang: None, took: 1.0 }
    }

    /// How much more of the song he waits for before he hears on (s): little where that is quick, for
    /// only the lines behind what he knows come in time.
    fn step(&self) -> f32 {
        (3.0 * self.took).clamp(2.5, HEARD_AT_ONCE - 6.0)
    }

    /// How much of what he heard he hears once more with that: Whisper wants eight seconds.
    fn back(&self) -> f32 {
        (8.0 - self.step()).max(0.0)
    }

    /// Whether to hear what there is of the song; its last seconds are a clip, however short.
    fn due(&self, (from, to): (f32, f32), length: Option<f32>) -> bool {
        let (whole, new) = (to - from, to - self.until);
        whole >= HEARD_AT_ONCE || whole >= 8.0 && new >= self.step() || whole > 3.0 && new > 2.5 && length.is_some_and(|length| to > length - 2.0)
    }

    /// Hears a clip of it that begins `at` into the song; false when Sir's own speech went first.
    async fn hear(&mut self, app: &Jai, ear: &mut Option<mpsc::Sender<Clip>>, clip: &[f32], at: f32) -> bool {
        let (tongue, span, sent) = (tongue(&self.lines), (at, at + seconds(clip.len())), std::time::Instant::now());
        let Some(words) = hear(app, ear, clip, at, "", tongue).await else { return false };
        self.add(words.clone(), span);
        let known = known(&self.lines);
        let there: Vec<usize> = row(&known, &self.heard, true).into_iter().filter(|(_, h)| (span.0..span.1).contains(&self.heard[*h].from)).map(|(k, _)| known[k].0).collect();
        // (Told what it is, Whisper hears more of it and times it better.)
        if let (Some(first), Some(last)) = (there.first(), there.last()) {
            let known = text(&self.lines[*first..=*last]);
            if hits(&known, &words) * 10 < known.split_whitespace().count() * 9 {
                let Some(told) = hear(app, ear, clip, at, &known, tongue).await else { return false };
                if hits(&known, &told) > hits(&known, &words) {
                    self.add(told, span);
                }
            }
        }
        self.took = sent.elapsed().as_secs_f32();
        true
    }

    /// Notes what was heard in a part of the song, in the place of what was heard there before.
    fn add(&mut self, words: Vec<Heard>, (from, to): (f32, f32)) {
        // (In a solo Whisper hears things that nobody sings. Of the text's own longer words there are
        // at least two where somebody does.)
        let long = |word: &str| Some(plain(word)).filter(|w| w.chars().count() > 3);
        let text: Vec<String> = self.lines.iter().flat_map(|l| l.text.split_whitespace()).filter_map(long).collect();
        let sung = |h: &&Heard| long(&h.word).is_some_and(|w| text.iter().any(|t| strsim::normalized_levenshtein(t, &w) > 0.7));
        if let [first, .., last] = words.iter().filter(sung).collect::<Vec<_>>()[..] {
            self.sang = Some(self.sang.map_or((first.from, last.to), |s| (s.0.min(first.from), s.1.max(last.to))));
        }
        self.until = self.until.max(to);
        // (A part heard once more: what he understood better the first time stays.)
        let again = self.heard.iter().rfind(|h| h.from >= from && h.from < to).map_or(from, |h| h.to);
        let understood = |of: &[Heard]| of.iter().filter(|h| (from..again).contains(&h.from)).filter(sung).count();
        let from = if understood(&self.heard) > understood(&words) { again } else { from };
        self.heard.retain(|h| h.from < from || h.from >= to);
        self.heard.extend(words.into_iter().filter(|h| h.from >= from));
        self.heard.sort_by(|a, b| a.from.total_cmp(&b.from));
    }

    /// Puts what was heard into the song's words; `until` is where the last clip of it ended.
    fn tell(&self, lyrics: &mut Lyrics, until: f32, length: Option<f32>) {
        lyrics.lines = self.timed(length);
        lyrics.placed |= length.is_some_and(|length| until > length - 10.0);
    }

    /// The lines with the times they were heard at, and those not heard laid between them.
    fn timed(&self, length: Option<f32>) -> Vec<Line> {
        let mut lines: Vec<Line> = self.lines.iter().map(|l| Line { words: Vec::new(), ..l.clone() }).collect();
        let known = known(&lines);
        let mut times: Vec<Option<(f32, f32)>> = vec![None; known.len()];
        let pairs = row(&known, &self.heard, true);
        for (k, h) in pairs.iter().rev() {
            times[*k] = Some((self.heard[*h].from, self.heard[*h].to));
            lines[known[*k].0].at = self.heard[*h].from;
        }
        set_words(&mut lines, &known, &times);
        self.spread(&mut lines, length);
        // (A refrain that is sung once more than it is written: its lines stand there once more. A single
        // line does not: in a solo Whisper hears the last one over and over.)
        let ours: Vec<usize> = pairs.iter().filter(|p| !lines[known[p.0].0].words.is_empty()).map(|p| p.1).collect();
        for i in 0..=ours.len() {
            let others = i.checked_sub(1).map_or(0, |b| ours[b] + 1)..ours.get(i).copied().unwrap_or(self.heard.len());
            let mut again = again(&self.lines, &self.heard[others]);
            again.retain(|a| lines.iter().any(|l| !l.words.is_empty() && l.text == a.text));
            if again.len() > 1 {
                let behind = lines.iter().rposition(|l| !l.words.is_empty() && l.at < again[0].at).map_or(0, |b| b + 1);
                let last = again[again.len() - 1].words.last().map_or(0.0, |w| w.1);
                lines[behind..].iter_mut().take_while(|l| l.words.is_empty()).for_each(|l| l.at = l.at.max(last));
                lines.splice(behind..behind, again);
            }
        }
        lines
    }

    /// Lays the lines not heard yet between those that were, as far apart as they were found, at the
    /// pace it is sung in, or as they were sung before if they come again.
    fn spread(&self, lines: &mut [Line], length: Option<f32>) {
        let heard = |l: &Line| !l.words.is_empty();
        let found = |i: usize| self.lines[i].at - self.lines[i - 1].at;
        // How much slower it is sung than was thought: the middle of all lines heard, and of how fast songs
        // mostly are (the guess shares the solos out among the lines).
        let middle = |mut of: Vec<f32>| {
            of.sort_by(f32::total_cmp);
            (!of.is_empty()).then(|| (of[(of.len() - 1) / 2] + of[of.len() / 2]) / 2.0)
        };
        let mostly = middle((1..lines.len()).filter(|i| found(*i) > 0.1).map(|i| 0.1 * (14.0 + lines[i - 1].text.chars().count() as f32) / found(i)).collect());
        let paces = (1..lines.len()).filter(|i| heard(&lines[i - 1]) && heard(&lines[*i]) && found(*i) > 0.1).map(|i| (lines[i].at - lines[i - 1].at) / found(i));
        let pace = middle(paces.chain(mostly).collect()).map_or(1.0, |p| p.clamp(0.25, 2.5));
        let steps: Vec<f32> = (1..lines.len()).map(|i| {
            let again = (1..lines.len()).find(|j| [j - 1, *j].iter().zip([i - 1, i]).all(|(a, b)| heard(&lines[*a]) && plain(&lines[*a].text) == plain(&lines[b].text)));
            again.map_or(found(i) * pace, |j| lines[j].at - lines[j - 1].at).max(0.3)
        }).collect();
        let mut i = 0;
        while i < lines.len() {
            if heard(&lines[i]) {
                i += 1;
                continue;
            }
            let next = (i..lines.len()).find(|k| heard(&lines[*k]));
            let end = next.unwrap_or(lines.len());
            // (Where each stands behind the first of them, and the line behind them all.)
            let mut behind: Vec<f32> = (i..=end).map(|k| steps[i..k.min(steps.len())].iter().sum()).collect();
            let whole = behind[end - i].max(0.1);
            let before = i.checked_sub(1).map(|b| (lines[b].at + steps[b], lines[b].words.last().map_or(0.0, |w| w.1)));
            let (first, scale) = match (before, next) {
                // Between two that were heard: the time between them is shared out.
                (Some((_, ended)), Some(next)) => {
                    let from = ended.min(lines[next].at);
                    (from, (lines[next].at - from) / whole)
                }
                (None, Some(next)) => {
                    let from = (lines[next].at - whole).max(0.3);
                    (from, (lines[next].at - from) / whole)
                }
                // Behind the last one: in its turn. If it was due and nobody sang, no other one comes
                // before he can know more, and in a long rest not even that one.
                (before, None) => {
                    let (at, ended) = before.unwrap_or((lines[i].at.max(self.sang.map_or(0.0, |s| s.0)), 0.0));
                    let rest = if at < self.until - 1.0 || self.sang.is_none() && before.is_none() { self.until - self.sang.map_or(0.0, |s| s.1).max(ended) } else { 0.0 };
                    let later = self.until + self.step() + self.took + 1.0;
                    let first = if before.is_none() && self.sang.is_none() || rest > 8.0 { at.max(later) } else { at };
                    if rest > 3.0 && end > i + 1 {
                        let wait = (later - first - behind[1]).max(0.0);
                        behind[1..].iter_mut().for_each(|b| *b += wait);
                    }
                    let whole = behind[end - i].max(0.1);
                    let room = length.map_or(f32::MAX, |length| length - 3.0 - first);
                    (first, if whole > room { (room / whole).max(0.0) } else { 1.0 })
                }
            };
            for k in i..end {
                lines[k].at = first + scale * behind[k - i];
            }
            i = end;
        }
        for l in 1..lines.len() {
            lines[l].at = lines[l].at.max(lines[l - 1].at);
        }
    }
}

/// Which words of a text were heard, and which of the heard ones they are: the row of alike words that
/// goes best from the first to the last. `due`: the text's own times count, too.
fn row(known: &[(usize, usize, String, f32)], heard: &[Heard], due: bool) -> Vec<(usize, usize)> {
    /// So many alike pairs are looked at (a song of nothing but "la" has ten times as many).
    const MOST: usize = 6000;
    /// So many letters must agree: a few small words fit anywhere.
    const SURE: f32 = 16.0;
    /// Nobody sings faster (letters a second).
    const FASTEST: f32 = 25.0;
    struct Pair { known: usize, heard: usize, alike: f32, best: f32, before: Option<usize> }
    let letters = |word: &str| word.chars().count() as f32;
    let words: Vec<String> = heard.iter().map(|h| plain(&h.word)).collect();
    let mut seen = std::collections::HashMap::new();
    let mut all: Vec<Pair> = Vec::new();
    for (k, (_, _, word, _)) in known.iter().enumerate().filter(|(_, k)| !k.2.is_empty()) {
        for (h, other) in words.iter().enumerate() {
            let same = *seen.entry((word, other)).or_insert_with(|| strsim::normalized_levenshtein(word, other) as f32);
            if same >= 0.6 {
                all.push(Pair { known: k, heard: h, alike: letters(word) * (2.0 * same - 1.0), best: 0.0, before: None });
            }
        }
    }
    if all.len() > MOST {
        all.sort_by(|a, b| b.alike.total_cmp(&a.alike));
        all.truncate(MOST);
        all.sort_by_key(|p| (p.known, p.heard));
    }
    let mut passed = vec![0.0f32];
    known.iter().for_each(|k| passed.push(passed[passed.len() - 1] + letters(&k.2)));
    // What it costs to go from one pair to the next: the text left out between them, and how far the time
    // between them is from what the text says (a solo is no more than that).
    let step = |from: Option<&Pair>, to: &Pair| {
        let (text, time, told) = from.map_or((passed[to.known], heard[to.heard].from, known[to.known].3), |from| {
            (passed[to.known] - passed[from.known + 1], heard[to.heard].from - heard[from.heard].from, known[to.known].3 - known[from.known].3)
        });
        // (Within a line nobody rests for long.)
        let rests = if from.is_some_and(|from| known[from.known].0 == known[to.known].0) { (time - 2.0 - text / 4.0).max(0.0) * 2.0 } else { 0.0 };
        let off = if due { 0.03 * text + (0.2 * (time - told).abs()).min(20.0) } else if from.is_some() { 0.5 * text } else { 0.0 };
        (!due && from.is_none() || text <= FASTEST * time + 10.0).then_some(off + rests)
    };
    for i in 0..all.len() {
        let (before, now) = all.split_at_mut(i);
        let now = &mut now[0];
        let ways = before.iter().enumerate().filter(|(_, p)| p.known < now.known && p.heard < now.heard).filter_map(|(j, p)| Some((p.best - step(Some(p), now)?, Some(j))));
        let (best, from) = ways.chain(step(None, now).map(|cost| (-cost, None))).max_by(|a, b| a.0.total_cmp(&b.0)).unwrap_or((f32::NEG_INFINITY, None));
        (now.best, now.before) = (best + now.alike, from);
    }
    let mut at = (0..all.len()).max_by(|a, b| all[*a].best.total_cmp(&all[*b].best)).filter(|i| all[*i].best >= SURE);
    let mut pairs = Vec::new();
    while let Some(i) = at {
        pairs.push((all[i].known, all[i].heard));
        at = all[i].before;
    }
    pairs.reverse();
    pairs
}

/// The lines of the text that were heard in `heard`, one behind the other, as they were sung there.
fn again(lines: &[Line], heard: &[Heard]) -> Vec<Line> {
    let known = known(lines);
    let pairs = row(&known, heard, false);
    let (Some(first), Some(last)) = (pairs.first(), pairs.last()) else { return Vec::new() };
    let (first, last) = (known[first.0].0, known[last.0].0);
    let mut lines: Vec<Line> = lines[first..=last].iter().map(|l| Line { words: Vec::new(), ..l.clone() }).collect();
    let known: Vec<_> = known.into_iter().enumerate().filter(|(_, k)| (first..=last).contains(&k.0)).map(|(i, k)| (i, (k.0 - first, k.1, k.2, k.3))).collect();
    let times: Vec<Option<(f32, f32)>> = known.iter().map(|(i, _)| pairs.iter().find(|p| p.0 == *i).map(|p| (heard[p.1].from, heard[p.1].to))).collect();
    for ((_, k), time) in known.iter().zip(&times).rev() {
        lines[k.0].at = time.map_or(lines[k.0].at, |t| t.0);
    }
    set_words(&mut lines, &known.into_iter().map(|(_, k)| k).collect::<Vec<_>>(), &times);
    lines.retain(|l| !l.words.is_empty());
    lines.dedup_by(|b, a| a.text == b.text);
    lines
}

/// Whether a part of the song is still to be heard: not between two lines that were, one after the
/// other, and behind the last one until he has heard how the song ends.
fn open(lyrics: &Lyrics, (from, to): (f32, f32)) -> bool {
    let (lines, heard) = (&lyrics.lines, |l: &Line| !l.words.is_empty());
    let first = lines.iter().rposition(|l| heard(l) && l.at < from).map_or(0, |i| i + 1);
    let last = lines[first..].iter().position(|l| heard(l) && l.at > to).map_or(lines.len(), |i| first + i);
    let behind = last == lines.len();
    behind && !lyrics.placed || lines[if behind { 0 } else { first }..last].iter().any(|l| !heard(l))
}

/// From where on to hear next, behind a part of the song that was heard: a line that it cut in two is heard
/// once more, whole, and so is one that is sung `back` before its end.
fn goes_on(lines: &[Line], (from, to): (f32, f32), back: f32) -> f32 {
    let last = lines.iter().rev().find(|l| l.at < to && l.words.last().is_some_and(|w| w.1 > from));
    let next = last.and_then(|l| Some((l.at, l.words.last()?.1))).map_or(to - 6.0, |(at, ended)| if ended > to - 0.6 { at - 0.4 } else { ended - 0.2 });
    let sung_then = lines.iter().rfind(|l| l.at < to - back).filter(|l| l.words.last().is_some_and(|w| w.1 > to - back));
    let next = next.min(sung_then.map_or(to - back, |l| l.at - 0.4));
    next.max(to - 9.0).clamp(from, (to - 0.2).max(from))
}

/// Gives every line of `lines` of which at least half the words were heard the times they were
/// heard at; how many lines that is.
fn place(lines: &mut [Line], heard: &[Heard]) -> usize {
    let known = known(lines);
    let mut times: Vec<Option<(f32, f32)>> = vec![None; known.len()];
    for (k, h) in pair(&known, heard) {
        times[k] = Some((heard[h].from, heard[h].to));
    }
    set_words(lines, &known, &times)
}

/// The same with the times of the words that were heard (one that was not stands between those
/// about it).
fn set_words(lines: &mut [Line], known: &[(usize, usize, String, f32)], times: &[Option<(f32, f32)>]) -> usize {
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

/// How far each line's first word was heard off the line's time (s; more: the lyrics have it too
/// early).
fn misses(lines: &[Line], heard: &[Heard]) -> Vec<f32> {
    let known = known(lines);
    pair(&known, heard).into_iter().filter(|(k, _)| known[*k].1 == 0).map(|(k, h)| heard[h].from - lines[known[k].0].at).collect()
}

/// By how much a whole song is off: the middle of what its lines are, once there are four of them
/// and they agree.
fn shifted(off: &[f32]) -> Option<f32> {
    let mut off = off.to_vec();
    off.sort_by(f32::total_cmp);
    let (n, agree) = (off.len(), |a: usize, b: usize| off[b] - off[a] < 0.35);
    (n >= 4 && agree(n / 4, n - 1 - n / 4)).then(|| off[n / 2])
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
        let mut lyrics = Lyrics { lines: lines.clone(), source: "a test".into(), placed: false };
        work_in(&mut lyrics, 0..5, &late, &mut Vec::new());
        assert!(lyrics.placed && (lyrics.lines[1].at - 14.9).abs() < 0.01, "{:?}", lyrics.lines[1]);
        assert!(lyrics.lines.iter().all(|l| l.words.len() == 2), "each line had half its words heard");
        // (Told only by the second clip: what the first one timed stays where it was heard.)
        let (mut lyrics, mut off) = (Lyrics { lines: lines.clone(), source: "a test".into(), placed: false }, Vec::new());
        work_in(&mut lyrics, 0..2, &late[..3], &mut off);
        work_in(&mut lyrics, 2..5, &late[3..], &mut off);
        assert!(lyrics.placed && (lyrics.lines[0].at - 10.8).abs() < 0.01 && (lyrics.lines[4].at - 27.5).abs() < 0.01, "{:?}", lyrics.lines);
        // (Too few lines to tell, or other words altogether: nothing is moved.)
        for (words, n) in [(&late[..3], 2), (&heard(&[("zebra", 10.0), ("cloud", 14.0), ("paper", 18.0), ("stone", 22.0)])[..], 5)] {
            let mut lyrics = Lyrics { lines: lines.clone(), source: "a test".into(), placed: false };
            work_in(&mut lyrics, 0..n, words, &mut Vec::new());
            assert!(!lyrics.placed && lyrics.lines[4].at == 26.0, "{words:?}");
        }
        assert_eq!(shifted(&[0.0, 0.9, -0.7, 0.5, -0.4]), None, "words that don't agree say nothing");
    }

    /// A made-up song: two verses, a refrain that comes three times, a long solo.
    const SONG: &str = "The lamps are burning low tonight\nand nobody walks along the shore\nThe harbour sleeps beneath the snow\nand I am waiting at your door\n\nCarry me over the silver river\nCarry me home before the dawn\nEvery lantern is a promise\nEvery promise will be gone\n\nA ferry crosses with no captain\nits bell is ringing in the rain\nI count the windows on the hillside\nand hear the whistle of the train\n\nCarry me over the silver river\nCarry me home before the dawn\nEvery lantern is a promise\nEvery promise will be gone\n\nCarry me over the silver river\nCarry me home before the dawn\nEvery lantern is a promise\nEvery promise will be gone";

    /// When each of its words is sung: the verses slowly, a solo of forty seconds before the last
    /// refrain.
    fn sung() -> Vec<(usize, String, f32)> {
        let (mut at, mut line, mut all) = (31.0, 0, Vec::new());
        for (part, verse) in SONG.split("\n\n").enumerate() {
            for text in verse.lines() {
                for word in text.split_whitespace() {
                    all.push((line, word.to_string(), at));
                    at += 0.12 + if part % 2 == 0 { 0.08 } else { 0.06 } * word.len() as f32;
                }
                (at, line) = (at + 0.7, line + 1);
            }
            at += if part == 3 { 40.0 } else { 5.0 };
        }
        all
    }

    fn guess(length: f32) -> Lyrics {
        Lyrics { lines: crate::lyric_source::by_guess(SONG, length), source: crate::lyric_source::UNTIMED.into(), placed: false }
    }

    #[test]
    fn a_text_nobody_timed_is_found_by_ear() {
        let words = |text: &str, from: f32| heard(&text.split_whitespace().enumerate().map(|(i, w)| (w, from + 0.4 * i as f32)).collect::<Vec<_>>());
        let found = |text: &str, at: f32| {
            let mut by_ear = ByEar::new(&guess(210.0));
            by_ear.add(words(text, at), (at - 4.0, at + 12.0));
            by_ear.timed(Some(210.0)).iter().position(|l| !l.words.is_empty())
        };
        // (Some words wrong, one missing, one too many.)
        assert_eq!(found("the harbor sleeps benea the slow and I'm a waiting at your door", 40.0), Some(2));
        // (The refrain stands there three times: the one that is due.)
        let refrain = "carry me over the silver river carry me home before the dawn";
        assert_eq!([50.0, 125.0, 180.0].map(|at| found(refrain, at)), [Some(4), Some(12), Some(16)]);
        // (Not what cannot have been reached yet, however well it fits.)
        assert_eq!(found("a ferry crosses with no captain its bell is ringing in the rain", 2.0), None);
        // (Something else altogether, small words alone, silence.)
        for other in ["thanks for watching and please subscribe to the channel", "and the and I am a the", ""] {
            assert_eq!(found(other, 40.0), None, "{other}");
        }
    }

    /// Plays `sung` to him as `listen` does, where a hearing takes `took` seconds; in how much of the
    /// time something was sung the right line stood there.
    fn plays(sung: &[(usize, String, f32)], lyrics: &mut Lyrics, length: f32, (missing, wrong): (usize, usize), took: f32) -> f32 {
        let words: Vec<&str> = SONG.lines().filter(|l| !l.is_empty()).collect();
        let hear = |by_ear: &mut ByEar, lyrics: &Lyrics, (from, to): (f32, f32)| {
            by_ear.add(sung.iter().enumerate().filter(|(i, w)| w.2 >= from && w.2 + 0.3 <= to && i % missing != 0).map(|(i, w)| Heard {
                word: if i % wrong == 1 { "umbrella".into() } else { w.1.clone() }, from: w.2, to: w.2 + 0.3,
            }).collect(), (from, to));
            let mut heard = lyrics.clone();
            by_ear.tell(&mut heard, to, Some(length));
            assert!(heard.lines.windows(2).all(|l| l[0].at <= l[1].at) && heard.lines.last().unwrap().at < length, "in order: {:?}", heard.lines.iter().map(|l| l.at).collect::<Vec<_>>());
            heard
        };
        let mut by_ear = ByEar { took, ..ByEar::new(lyrics) };
        let (mut from, mut now, mut coming) = (0.0f32, 0.0f32, None::<(f32, Lyrics)>);
        let (mut right, mut all) = (0, 0);
        while now < length {
            now += 0.2;
            if let Some((_, heard)) = coming.take_if(|c| c.0 <= now) {
                *lyrics = heard;
            }
            if let Some(line) = sung.iter().rfind(|w| w.2 <= now && now < w.2 + 0.5).and_then(|w| words.get(w.0)) {
                all += 1;
                // (Nothing stands there for longer.)
                right += usize::from(lyrics.lines.iter().rfind(|l| l.at <= now && now < l.at + 7.0).is_some_and(|l| l.text == *line));
            }
            if coming.is_some() || !by_ear.due((from, now), Some(length)) {
                continue;
            }
            let span = (from, now.min(from + HEARD_AT_ONCE));
            if !open(lyrics, span) {
                from = span.1 - ROUND;
                continue;
            }
            let heard = hear(&mut by_ear, lyrics, span);
            from = goes_on(&heard.lines, span, by_ear.back());
            coming = Some((now + took, heard));
        }
        *lyrics = coming.map_or(lyrics.clone(), |c| c.1);
        // What is left of it he hears behind it.
        while lyrics.guessed() && length - from > ROUND {
            let span = (from, length.min(from + HEARD_AT_ONCE));
            *lyrics = hear(&mut by_ear, lyrics, span);
            from = if span.1 == length { length } else { goes_on(&lyrics.lines, span, 0.0) };
        }
        right as f32 / all as f32
    }

    #[test]
    fn a_song_nobody_timed_is_timed_while_it_plays() {
        let (sung, length) = (sung(), 210.0);
        let begins = |l: usize| sung.iter().find(|w| w.0 == l).unwrap().2;
        // How well he hears: every so many words one is missing, and another one is misheard.
        for (missing, wrong) in [(1000, 1000), (6, 9), (4, 5)] {
            // On the graphics card, and on the processor, where he cannot follow.
            for (took, least) in [(0.5, 0.65), (8.0, 0.3), (25.0, 0.0)] {
                let mut lyrics = guess(length);
                let right = plays(&sung, &mut lyrics, length, (missing, wrong), took);
                println!("{missing}, {wrong}, {took} s: the right line in {right:.2} of the time");
                assert!(right >= least, "{missing}, {wrong}, {took} s: the right line only in {right} of the time");
                let timed = lyrics.lines.iter().filter(|l| !l.words.is_empty()).count();
                assert!(timed * 10 >= lyrics.lines.len() * 9 && !lyrics.rough(), "{missing}, {wrong}, {took} s: {timed} of {}", lyrics.lines.len());
                for (l, line) in lyrics.lines.iter().enumerate() {
                    assert!((line.at - begins(l)).abs() < 1.0, "{missing}, {wrong}, {took} s: line {l} at {} instead of {}", line.at, begins(l));
                }
                // (The next time it plays, it is in time, and nothing of it is lost.)
                let before = lyrics.lines.clone();
                let right = plays(&sung, &mut lyrics, length, (missing, wrong), took);
                assert!(right > 0.9, "{missing}, {wrong}, {took} s: the second time in {right}");
                assert!(lyrics.lines.iter().zip(&before).all(|(new, old)| (new.at - old.at).abs() < 0.5 && new.words.is_empty() <= old.words.is_empty()));
            }
        }
    }

    #[test]
    fn a_refrain_sung_twice_and_written_once_is_put_right() {
        // (Both refrains come twice in a row, and the text has them once.)
        let mut twice: Vec<(usize, String, f32)> = Vec::new();
        let mut late = 0.0;
        for (i, word) in sung().iter().enumerate() {
            twice.push((word.0, word.1.clone(), word.2 + late));
            if sung().get(i + 1).is_none_or(|next| next.0 != word.0) && [7, 15].contains(&word.0) {
                let refrain: Vec<_> = sung().into_iter().filter(|w| (word.0 - 3..=word.0).contains(&w.0)).collect();
                let long = word.2 - refrain[0].2 + 1.5;
                twice.extend(refrain.into_iter().map(|w| (99, w.1, w.2 + late + long)));
                late += long;
            }
        }
        let length = 240.0;
        let mut lyrics = guess(length);
        plays(&twice, &mut lyrics, length, (1000, 1000), 1.0);
        // Each line stands where it is sung, the refrain five times.
        let words: Vec<&str> = SONG.lines().filter(|l| !l.is_empty()).collect();
        let begins: Vec<&(usize, String, f32)> = twice.iter().enumerate().filter(|(i, w)| *i == 0 || twice[i - 1].0 != w.0 || w.2 - twice[i - 1].2 > 1.4).map(|(_, w)| w).collect();
        for (line, _, at) in begins.iter().filter(|w| w.0 != 99) {
            assert!(lyrics.lines.iter().any(|l| l.text == words[*line] && (l.at - at).abs() < 1.0), "line {line} is sung at {at}: {:?}", lyrics.lines.iter().map(|l| (l.at, &l.text[..9])).collect::<Vec<_>>());
        }
        assert_eq!(lyrics.lines.iter().filter(|l| l.text == words[4]).count(), 5);
        // (And when it plays again, it stays so.)
        let before = lyrics.lines.len();
        plays(&twice, &mut lyrics, length, (1000, 1000), 1.0);
        assert_eq!(lyrics.lines.len(), before);
    }

    #[test]
    fn lines_not_heard_yet_follow_those_that_were() {
        let line_of = |l: usize, from: f32| SONG.lines().filter(|t| !t.is_empty()).nth(l).unwrap().split_whitespace().enumerate().map(|(i, w)| Heard { word: w.into(), from: from + 0.4 * i as f32, to: from + 0.4 * i as f32 + 0.3 }).collect::<Vec<_>>();
        let mut by_ear = ByEar::new(&guess(210.0));
        // (Nothing for a whole clip, or what Whisper hears in a solo: no line stands there while nobody sings.)
        by_ear.add(heard(&[("Thanks", 3.0), ("for", 4.0), ("watching", 5.0)]), (0.0, 16.0));
        assert!(by_ear.timed(Some(210.0))[0].at >= 20.0);
        // The first refrain is heard; the second one takes as long, once its first line is there.
        by_ear.add([(4, 60.0), (5, 63.0), (6, 67.5), (7, 70.0)].into_iter().flat_map(|(l, at)| line_of(l, at)).collect(), (59.0, 75.0));
        let lines = by_ear.timed(Some(210.0));
        assert!((lines[7].at - 70.0).abs() < 0.1 && lines[8].at > 71.0, "{:?}", lines[7]);
        assert!(lines[..4].iter().all(|l| l.at < 60.0 && l.words.is_empty()), "those before it still stand before it");
        let due = lines[12].at + 1.5;
        by_ear.add(line_of(12, due), (due - 8.0, due + 4.0));
        let lines = by_ear.timed(Some(210.0));
        assert!((lines[12].at - due).abs() < 0.1, "{} instead of {due}", lines[12].at);
        let gaps: Vec<f32> = lines[12..16].windows(2).map(|l| l[1].at - l[0].at).collect();
        assert!((gaps[0] - 3.0).abs() < 0.1 && (gaps[1] - 4.5).abs() < 0.1 && (gaps[2] - 2.5).abs() < 0.1, "as the first time: {gaps:?}");
        assert!(lines[15].words.is_empty() && lines.last().unwrap().at < 208.0 && (lines[4].at - 60.0).abs() < 0.1);
        assert_eq!(tongue(&lines), Some("en"));
        assert_eq!(tongue(&[line(0.0, "Lorem ipsum"), line(1.0, "Kvatro kvin ses")]), None, "a language he does not know");
    }

    /// The song is heard a second at a time, as the tap brings it; its words are 0.3 s too early.
    #[test]
    fn the_words_follow_the_sound() {
        let sung: Vec<f32> = (0..60).map(|i| 2.0 + i as f32 * 1.02 + 0.31 * (i as f32 * 2.4).sin()).collect();
        let pcm = lyric_sound::tests::song(&sung);
        let lines = sung.chunks(6).map(|l| Line { at: l[0] - 0.3, text: "six words of a line here".into(), words: l.iter().map(|w| (w - 0.3, *w)).collect() }).collect();
        let lyrics = Lyrics { lines, source: "a test".into(), placed: false };
        let (mut begun, mut late, mut first) = (Vec::new(), 0.0, None);
        for now in 2..70 {
            note(&mut begun, &pcm[(now as usize).saturating_sub(5) * SPEECH_RATE..now as usize * SPEECH_RATE], (now as f32 - 5.0).max(0.0));
            if let Some((place, by)) = sung_off(&begun, &lyrics, now as f32, late) {
                assert!(place < now as f32 && (by - 0.3).abs() < 0.04, "at {now} s: {by} about {place} s");
                (late, first) = (by, first.or(Some(now)));
            }
        }
        assert!(first.is_some_and(|s| s < 40), "told after {first:?} s");
        assert_eq!(sung_off(&begun, &lyrics, 1.0, 0.0), None, "nothing was sung yet");
        assert_eq!(sung_off(&[], &lyrics, 60.0, 0.0), None, "nothing was heard");
    }

    #[test]
    fn whole_lines_are_heard_a_few_at_a_time() {
        let lines: Vec<Line> = (0..12).map(|i| line(10.0 + 4.0 * i as f32, "words of a line")).collect();
        let mut lyrics = Lyrics { lines, source: "a test".into(), placed: false };
        assert_eq!(next_lines(&lyrics, 9.0, 20.0), None, "too little yet");
        assert_eq!(next_lines(&lyrics, 9.0, 27.5), Some(0..4), "four whole lines, sixteen seconds");
        assert_eq!(next_lines(&lyrics, 12.0, 31.5), Some(1..5), "not the line it came in on");
        assert_eq!(next_lines(&lyrics, 45.0, 64.0), Some(9..12), "the song's last lines, however few");
        (lyrics.placed, lyrics.lines[1].words) = (true, vec![(14.0, 14.5); 4]);
        assert_eq!(next_lines(&lyrics, 12.0, 40.0), Some(2..7), "a line whose words are timed is passed over");
        lyrics.lines.iter_mut().for_each(|l| l.words = vec![(l.at, l.at); 4]);
        assert_eq!(next_lines(&lyrics, 12.0, 40.0), None, "nothing left to learn");
    }
}
