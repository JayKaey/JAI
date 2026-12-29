//! The tempo and the key of the song that plays (2026-12-28): "how many BPM does this song have?",
//! "what key is this song in?". He listens to the player for ten seconds (`pc_audio`: what the PC
//! plays, never a microphone) and measures them: the beat is the step at which the attacks come
//! again, the key the scale whose notes are heard most. Both are estimates; nothing is kept.

use crate::pattern::{re, Regex};
use crate::pc_audio::{self, Source, Use, SPEECH_RATE as RATE};
use std::f32::consts::TAU;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

/// "What's the tempo of this song?", "in which key is this?": "tempo", "key" or "both".
pub fn asked(s: &str) -> Option<&'static str> {
    static TEMPO: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:(?:whats|what is|what|which|how many|how much|tell me|do you know) (?:the |is the )?(?:bpm|tempo|beats (?:a|per) minute)|how fast is (?:this|the) (?:song|track|music)|",
            r"(?:was ist das|welches|wie viele?) (?:bpm|tempo|schläge (?:pro|in der) minute)|wie schnell ist (?:das|dieses) (?:lied|stück))\b"
        ))
    });
    static KEY: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:in )?(?:what|which)|whats the|what is the|tell me the|(?:in )?welche[rs]?|was ist die) (?:musical )?(?:key|tonart)\b"));
    static BOTH: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:tempo|bpm) (?:and|und) (?:the |die )?(?:key|tonart)\b|\b(?:key|tonart) (?:and|und) (?:the |das )?(?:tempo|bpm)\b"));
    static GENRE: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:(?:whats|what is|what|which) (?:the )?(?:genre|(?:kind|type|style|sort) of (?:music|song)|music(?:al)? (?:genre|style)) (?:is|of|does)(?: (?:this|that|the|it))?(?: (?:song|track|music|band))?(?: (?:in|belong to|called|of))?|",
            r"(?:welches|was für ein) genre (?:ist|hat) (?:das|dieses|der|dieser|es)(?: (?:lied|song|stück|musik))?|(?:was|welche) (?:für eine )?musikrichtung ist (?:das|dieses)(?: (?:lied|stück))?|was für musik ist das)$"
        ))
    });
    if GENRE.is_match(s) {
        return Some("genre");
    }
    // (Of a song, not of the metronome, and no key of the keyboard: "which key opens the settings?")
    static SONG: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:song|track|music|tune|piece|lied|stück|musik)\b| (?:is|ist) (?:this|that|it|das)(?: in)?$"));
    let of_a_song = SONG.is_match(s) && s.split(' ').count() <= 11;
    match (TEMPO.is_match(s), KEY.is_match(s)) {
        (tempo, key) if (tempo || key) && of_a_song => Some(if BOTH.is_match(s) { "both" } else if tempo { "tempo" } else { "key" }),
        _ => None,
    }
}

/// What he hears, in one sentence. (Listens for ten seconds.)
pub async fn told(what: &str) -> Result<String, String> {
    let (source, _) = crate::music_lyrics::music_source().await;
    // (No player that tells of itself may still be a game or a page that plays.)
    pc_audio::listen_to(Use::Tune, if source == Source::Nothing { Source::Default } else { source });
    let (until, mut sound) = (Instant::now() + Duration::from_secs(11), Vec::new());
    while Instant::now() < until {
        pc_audio::want(Use::Tune, true);
        tokio::time::sleep(Duration::from_millis(200)).await;
        sound.extend(pc_audio::take_tune());
    }
    pc_audio::want(Use::Tune, false);
    tracing::debug!("[TUNE] Heard {} samples, {:.4} at the loudest", sound.len(), sound.iter().fold(0.0f32, |most, s| most.max(s.abs())));
    if sound.iter().all(|s| s.abs() < 0.001) {
        return Err("Nothing is playing, Sir.".into());
    }
    let (tempo, key) = tokio::task::spawn_blocking(move || (tempo(&sound), key(&sound))).await.map_err(|e| e.to_string())?;
    tracing::info!("[TUNE] {tempo:?} beats a minute, {key:?}");
    let beats = |bpm: f32| format!("about {bpm:.0} beats a minute");
    Ok(match (what, tempo, key) {
        ("both", Some(bpm), Some(key)) => format!("It has {} and sounds like {key}, Sir.", beats(bpm)),
        ("tempo", Some(bpm), _) | ("both", Some(bpm), None) => format!("It has {}, Sir.", beats(bpm)),
        ("tempo", None, _) => "I hear no steady beat in it, Sir.".into(),
        (_, _, Some(key)) => format!("It sounds like {key}, Sir."),
        _ => "I can't make out its notes, Sir.".into(),
    })
}

fn magnitudes(window: &[f32]) -> Vec<f32> {
    let n = window.len();
    let mut re: Vec<f32> = window.iter().enumerate().map(|(i, s)| s * (0.5 - 0.5 * (TAU * i as f32 / n as f32).cos())).collect();
    let mut im = vec![0.0f32; n];
    crate::fish_zero_shot_tts::fft(&mut re, &mut im, false);
    (0..n / 2).map(|k| re[k].hypot(im[k])).collect()
}

/// Beats a minute. None: no steady beat.
fn tempo(sound: &[f32]) -> Option<f32> {
    const WINDOW: usize = 1024;
    // Every hundredth of a second: how much louder the pitches are than one before.
    let mut before = vec![0.0f32; WINDOW / 2];
    let mut rise: Vec<f32> = sound
        .windows(WINDOW)
        .step_by(RATE / 100)
        .map(|window| {
            let now: Vec<f32> = magnitudes(window).into_iter().map(|m| (1.0 + m).ln()).collect();
            let more = now.iter().zip(&before).map(|(now, before)| (now - before).max(0.0)).sum();
            before = now;
            more
        })
        .collect();
    if rise.len() < 500 {
        return None;
    }
    rise[0] = 0.0;
    // (Against the half second around it: a loud part is no beat.)
    let around: Vec<f32> = (0..rise.len()).map(|i| { let near = &rise[i.saturating_sub(25)..(i + 26).min(rise.len())]; near.iter().sum::<f32>() / near.len() as f32 }).collect();
    let hits: Vec<f32> = rise.iter().zip(&around).map(|(rise, around)| (rise - around).max(0.0)).collect();
    let again = |lag: f32| {
        let (whole, part) = (lag as usize, lag.fract());
        let n = hits.len().saturating_sub(whole + 1);
        (0..n).map(|i| hits[i] * (hits[i + whole] * (1.0 - part) + hits[i + whole + 1] * part)).sum::<f32>() / n.max(1) as f32
    };
    let all = again(0.0);
    // (What comes again after one, two and four steps; of two tempos one the double of the other
    // the one people tap to, which lies near 120.)
    let steps = |bpm: f32, steps: &[f32]| steps.iter().map(|step| again(step * 6_000.0 / bpm)).sum::<f32>() / steps.len() as f32;
    let score = |bpm: f32| steps(bpm, &[1.0, 2.0, 4.0]) * (-0.5 * ((bpm / 120.0).log2() / 0.8).powi(2)).exp();
    let best = |all: Vec<f32>, score: &dyn Fn(f32) -> f32| all.into_iter().map(|bpm| (score(bpm), bpm)).max_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, bpm)| bpm);
    let rough = best((0..=300).map(|k| 55.0 + k as f32 * 0.5).collect(), &score)?;
    let fine = best((-20..=20).map(|k| rough * (1.0 + k as f32 * 0.001)).collect(), &|bpm| steps(bpm, &[4.0, 8.0, 12.0]))?;
    (all > 0.0 && steps(fine, &[1.0, 2.0, 4.0]) > all * 0.2).then_some(fine)
}

/// "A minor", "D major or A major". None: no notes to hear.
fn key(sound: &[f32]) -> Option<String> {
    const WINDOW: usize = 8192;
    let bin = RATE as f32 / WINDOW as f32;
    // Every tone that stands out: its pitch in half steps from the A of 440 Hz, and how strong.
    let mut tones: Vec<(f32, f32)> = Vec::new();
    for window in sound.windows(WINDOW).step_by(WINDOW / 2) {
        let m = magnitudes(window);
        let loudest = m.iter().copied().fold(0.0f32, f32::max);
        for k in (70.0 / bin) as usize..(1_400.0 / bin) as usize {
            if loudest > 0.5 && m[k] > loudest * 0.03 && m[k] > m[k - 1] && m[k] >= m[k + 1] {
                let [a, b, c] = [m[k - 1], m[k], m[k + 1]].map(|m| (m + 1e-6).ln());
                let hz = (k as f32 + 0.5 * (a - c) / (a - 2.0 * b + c).min(-1e-6)) * bin;
                tones.push((12.0 * (hz / 440.0).log2(), (m[k] / loudest).sqrt()));
            }
        }
    }
    if tones.len() < 20 {
        return None;
    }
    // (A band may tune a little off 440: by how much, all its tones tell.)
    let (x, y) = tones.iter().fold((0.0, 0.0), |(x, y), (pitch, strong)| (x + strong * (TAU * pitch).cos(), y + strong * (TAU * pitch).sin()));
    let off = f32::atan2(y, x) / TAU;
    let mut notes = [0.0f32; 12];
    for (pitch, strong) in tones {
        notes[(pitch - off).round().rem_euclid(12.0) as usize % 12] += strong;
    }
    // How much each note belongs to a key (Albrecht and Shanahan, 2013), from its first note up. (On 120 free
    // songs two parts of one song agree on the key far more often than with Krumhansl's numbers.)
    const MAJOR: [f32; 12] = [0.238, 0.006, 0.111, 0.006, 0.137, 0.094, 0.016, 0.214, 0.009, 0.080, 0.008, 0.081];
    const MINOR: [f32; 12] = [0.220, 0.006, 0.104, 0.123, 0.019, 0.103, 0.012, 0.214, 0.062, 0.022, 0.061, 0.052];
    const NAMES: [[&str; 12]; 2] = [
        ["A", "B flat", "B", "C", "D flat", "D", "E flat", "E", "F", "F sharp", "G", "A flat"],
        ["A", "B flat", "B", "C", "C sharp", "D", "E flat", "E", "F", "F sharp", "G", "G sharp"],
    ];
    let alike = |first: usize, scale: &[f32; 12]| {
        let (mean_n, mean_s) = (notes.iter().sum::<f32>() / 12.0, scale.iter().sum::<f32>() / 12.0);
        let (mut both, mut n2, mut s2) = (0.0f32, 0.0f32, 0.0f32);
        for (k, s) in scale.iter().enumerate() {
            let (n, s) = (notes[(first + k) % 12] - mean_n, s - mean_s);
            (both, n2, s2) = (both + n * s, n2 + n * n, s2 + s * s);
        }
        both / (n2 * s2).sqrt().max(1e-9)
    };
    let mut keys: Vec<(f32, usize, usize)> = (0..12).flat_map(|first| [(alike(first, &MAJOR), first, 0), (alike(first, &MINOR), first, 1)]).collect();
    keys.sort_by(|a, b| b.0.total_cmp(&a.0));
    let named = |(_, first, minor): (f32, usize, usize)| format!("{} {}", NAMES[minor][first], ["major", "minor"][minor]);
    // (Two that share nearly all their notes: ten seconds don't always tell which it is.)
    let close = keys[0].0 - keys[1].0 < 0.05;
    (keys[0].0 > 0.4).then(|| if close { format!("{} or {}", named(keys[0]), named(keys[1])) } else { named(keys[0]) })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A band of four bars: chords (half steps from A3, the lowest first), a kick on every beat, a
    /// snare on two and four, tuned `off` half steps from 440.
    fn band(bpm: f32, chords: &[[i32; 3]], off: f32) -> Vec<f32> {
        let beat = 60.0 / bpm;
        let mut noise = 1u32;
        (0..RATE * 11)
            .map(|i| {
                let t = i as f32 / RATE as f32;
                let (n, since) = ((t / beat) as usize, t % beat);
                noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let kick = (TAU * 55.0 * since).sin() * (-since * 18.0).exp();
                let snare = if n % 2 == 1 { (noise as f32 / u32::MAX as f32 - 0.5) * (-since * 25.0).exp() } else { 0.0 };
                let chord = chords[n / 4 % chords.len()];
                let tones: f32 = chord.iter().flat_map(|step| [(1.0, 0.12), (2.0, 0.06), (3.0, 0.03)].map(|(over, loud)| (TAU * 220.0 * 2f32.powf((*step as f32 + off) / 12.0) * over * t).sin() * loud)).sum();
                0.4 * kick + 0.35 * snare + tones
            })
            .collect()
    }

    #[test]
    fn he_hears_the_tempo_and_the_key_of_a_song() {
        // A minor: Am F G Am; E minor: Em C D Em; G major: G C D G; half a step down as many guitars are.
        let am = [[0, 3, 7], [-4, 0, 3], [-2, 2, 5], [0, 3, 7]];
        let up = |chords: [[i32; 3]; 4], by: i32| chords.map(|chord| chord.map(|step| step + by));
        let g = [[-2, 2, 5], [3, 7, 10], [5, 9, 12], [-2, 2, 5]];
        for (bpm, chords, off, named) in [(128.0, am, 0.0, "A minor"), (96.0, up(am, 7), 0.2, "E minor"), (142.0, g, -0.3, "G major"), (110.0, up(am, -1), 0.0, "G sharp minor"), (172.0, up(g, 2), 0.0, "A major")] {
            let sound = band(bpm, &chords, off);
            let heard = tempo(&sound).unwrap_or_else(|| panic!("{bpm}: no beat"));
            // (Half or double of it is the same beat, tapped slower or faster.)
            assert!([1.0, 0.5, 2.0].iter().any(|by| (heard / by - bpm).abs() < 1.5), "{bpm}: {heard}");
            let keys = key(&sound).unwrap_or_default();
            assert!(keys.starts_with(named), "at {bpm}: {keys}");
        }
        assert!(tempo(&vec![0.0; RATE * 11]).is_none() && key(&vec![0.0; RATE * 11]).is_none(), "silence has neither");
    }

    #[test]
    fn questions_of_the_song_and_of_nothing_else() {
        for (said, what) in [
            ("how many bpm does this song have", "tempo"),
            ("whats the tempo of this song", "tempo"),
            ("how fast is this song", "tempo"),
            ("what key is this song in", "key"),
            ("what key is this in", "key"),
            ("whats the key of this song", "key"),
            ("whats the tempo and key of this song", "both"),
            ("in welcher tonart ist das lied", "key"),
            ("wie schnell ist das lied", "tempo"),
        ] {
            assert_eq!(asked(said), Some(what), "{said}");
        }
        for other in ["which key opens the settings", "what key do i press for a screenshot", "set the tempo to 120", "how fast is this pc", "how fast is a cheetah", "what is the tempo of the metronome", "whats this song"] {
            assert_eq!(asked(other), None, "{other}");
        }
    }
}
