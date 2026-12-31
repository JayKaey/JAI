//! The ear of Sir's phone (its page's "Hands-free"), beside the PC's own microphones: the claps, snaps and bells it hears
//! besides words, and that what both ears hear is done once.

use crate::acoustic_radar::{AcousticEvent, AcousticRadar};
use crate::sound_sense::{self, Sound};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// A sound the phone heard: what the radar made of it, what it was (None: nothing worth one), and what that was told by.
pub struct Heard {
    pub event: AcousticEvent,
    pub sound: Option<Sound>,
    pub scores: Option<Vec<f32>>,
    pub detail: String,
}

/// The sounds in a piece of what a phone heard (16 kHz). `sharp`: claps, a snap or a knock, as its page took it for; else
/// only what lasts counts (a bell, a bark), since talk is full of small knocks.
pub fn sounds(pcm: &[f32], sharp: bool, sensitivity: f32) -> Vec<Heard> {
    // (The sound model knows a loud sound better than the same one soft: made louder first, it names three times as many
    // soft snaps of the fingers and no more keys. Measured on 484 public recordings, 2026-12-31.)
    let louder = (0.5 / pcm.iter().fold(1e-4f32, |top, v| top.max(v.abs()))).clamp(1.0, 20.0);
    let pcm: &[f32] = &pcm.iter().map(|v| v * louder).collect::<Vec<_>>();
    let mut radar = AcousticRadar::new(sensitivity);
    // (A second of silence behind it: a run of claps is over once nothing follows.)
    let still = [0.0; 16_000];
    let (mut fed, mut heard) = (0usize, Vec::new());
    for frame in pcm.chunks(512).chain(still.chunks(512)) {
        fed += frame.len();
        let Some(event) = radar.process(frame, true).filter(|event| sharp != (*event == AcousticEvent::Sound)) else { continue };
        // (Cut as `ears` cuts it: from 300 ms before it began, a second at least, three at most.)
        let end = fed.min(pcm.len());
        let from = fed.saturating_sub((((radar.span_ms() + 300.0) * 16.0) as usize).clamp(16_000, 48_000)).min(end.saturating_sub(16_000));
        let clip = &pcm[from..end];
        let scores = named(clip);
        let prints = sound_sense::prints(clip);
        let sound = sound_sense::judge_elsewhere(event, scores.as_deref(), &prints);
        heard.push(Heard { event, sound, detail: sound_sense::detail(scores.as_deref(), &prints), scores });
    }
    // (The radar judges a clap by its first moments and lets many go that echo. Here all of it is there already: its blows
    // are counted from what follows them too, and the model has to be sure of clapping.)
    if sharp && !heard.iter().any(|h| matches!(h.sound, Some(Sound::Claps(_) | Sound::Snap))) {
        if let Some((count, first)) = blows(pcm) {
            let clip = &pcm[first.saturating_sub(4_800).min(pcm.len().saturating_sub(16_000))..];
            if let Some(scores) = named(clip).filter(|scores| sound_sense::sure_of_claps(scores)) {
                let detail = sound_sense::detail(Some(&scores), &sound_sense::prints(clip));
                heard = vec![Heard { event: AcousticEvent::Claps { count }, sound: Some(Sound::Claps(count as u8)), detail, scores: Some(scores) }];
            }
        }
    }
    heard
}

fn named(clip: &[f32]) -> Option<Vec<f32>> {
    sound_sense::available().then(|| sound_sense::scores(clip)).and_then(|s| s.map_err(|e| tracing::warn!("[RADAR] The sound model: {e}")).ok())
}

/// The blows that stand out in a clip, where they come as claps do (two or three, at an even pace): how many, and where the
/// first is. An echo is no blow: it is softer, or no quiet lies before it.
fn blows(pcm: &[f32]) -> Option<(usize, usize)> {
    const BLOCK: usize = 128; // 8 ms
    const NEAR: usize = 12;
    let loud: Vec<f32> = pcm.chunks_exact(BLOCK).map(|b| b.iter().map(|v| v * v).sum::<f32>() / BLOCK as f32).collect();
    let most = loud.iter().copied().fold(0.0, f32::max);
    let at: Vec<usize> = (1..loud.len())
        .filter(|&i| {
            let before = &loud[i.saturating_sub(NEAR)..i];
            let after = &loud[i + 1..(i + 1 + NEAR).min(loud.len())];
            loud[i] >= most * 0.1 && before.iter().chain(after).all(|v| *v <= loud[i]) && loud[i] > before.iter().copied().fold(f32::MAX, f32::min) * 10.0
        })
        .collect();
    let gaps: Vec<usize> = at.windows(2).map(|w| (w[1] - w[0]) * 8).collect();
    let (least, longest) = (gaps.iter().min()?, gaps.iter().max()?);
    ((2..=3).contains(&at.len()) && *least >= 120 && *longest <= 900 && *longest <= 2 * least).then_some((at.len(), at[0] * BLOCK))
}

/// Whether `ear` ("": this PC's microphones, else a page of Sir's) is the first with this order. Where he stands between two
/// ears all of them hear him, and he is to be obeyed once. (Each ear echoes an order once: what he says twice is done twice.)
pub fn first(order: &str, ear: &str) -> bool {
    static LAST: Mutex<Vec<(Instant, String, Vec<String>)>> = Mutex::new(Vec::new());
    first_of(&mut LAST.lock().unwrap_or_else(|e| e.into_inner()), Instant::now(), order, ear)
}

/// `last`: the orders of late, each with the ears it was heard by.
fn first_of(last: &mut Vec<(Instant, String, Vec<String>)>, now: Instant, order: &str, ear: &str) -> bool {
    let words = crate::ear::words(order).join(" ");
    let words = words.strip_prefix("jai").unwrap_or(&words).trim().to_string();
    last.retain(|(at, ..)| now.duration_since(*at) < Duration::from_secs(8));
    // (Two microphones, two readings of one sentence: a word may differ.)
    if let Some((.., by)) = last.iter_mut().find(|(_, said, by)| !by.iter().any(|b| b == ear) && strsim::normalized_levenshtein(said, &words) >= 0.7) {
        by.push(ear.to_string());
        return false;
    }
    last.push((now, words, vec![ear.to_string()]));
    true
}

/// The same for a clap, a knock, a bell: whether no other ear has just told of it. (One hears a knock where the other hears
/// a snap.)
pub fn first_sound(sound: Sound, ear: &str) -> bool {
    static LAST: Mutex<Vec<(Instant, Sound, Vec<String>)>> = Mutex::new(Vec::new());
    let kind = |sound| if matches!(sound, Sound::Claps(_) | Sound::Snap | Sound::Knock) { Sound::Knock } else { sound };
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    last.retain(|(at, ..)| at.elapsed() < Duration::from_secs(3));
    if let Some((.., by)) = last.iter_mut().find(|(_, heard, by)| !by.iter().any(|b| b == ear) && kind(*heard) == kind(sound)) {
        by.push(ear.to_string());
        return false;
    }
    last.push((Instant::now(), sound, vec![ear.to_string()]));
    true
}

/// How a page's ear fared while another app was in front of it, for the log: known fields alone, whatever came.
pub fn report(told: &serde_json::Value) -> String {
    let number = |key: &str| told[key].as_f64().unwrap_or(0.0).clamp(0.0, 1e6);
    let is = |key: &str, words: &'static str| if told[key] == true { words } else { "" };
    let system: String = told["system"].as_str().unwrap_or("").chars().filter(|c| c.is_ascii_alphanumeric() || " ._/".contains(*c)).take(40).collect();
    format!(
        "A page of Sir's was behind other apps for {:.0} s and heard {:.0} s of them{}{}{}{} ({system})",
        number("away"),
        number("heard"),
        is("icon", ", opened from the home screen"),
        is("raw", ", with its sound as it is"),
        is("muted", ", its microphone was taken away"),
        is("ended", ", its microphone was shut"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bell_at_one_ear_hides_no_claps_at_the_other() {
        assert!(first_sound(Sound::Doorbell, "phone"));
        assert!(first_sound(Sound::Claps(2), ""), "another sound");
        assert!(!first_sound(Sound::Snap, "phone"), "the same one, heard a little differently");
        assert!(!first_sound(Sound::Doorbell, ""));
        assert!(first_sound(Sound::Claps(2), ""), "clapped once more");
    }

    #[test]
    fn what_two_ears_hear_is_done_once() {
        let (mut last, t) = (Vec::new(), Instant::now());
        let at = |s: f32| t + Duration::from_secs_f32(s);
        // The PC first, the phone a moment later with another spelling; then he says it again.
        assert!(first_of(&mut last, at(0.0), "play Thunderstruck", ""));
        assert!(!first_of(&mut last, at(0.8), "JAI, play thunder struck.", "phone"));
        assert!(first_of(&mut last, at(4.0), "play Thunderstruck", ""), "said twice, done twice");
        assert!(!first_of(&mut last, at(4.9), "JAI, play Thunderstruck", "phone"));
        // The phone first (he is in another room): the same order twice is his, another one is another.
        assert!(first_of(&mut last, at(20.0), "JAI, next song.", "phone"));
        assert!(first_of(&mut last, at(22.0), "JAI, next song.", "phone"));
        assert!(first_of(&mut last, at(23.0), "turn it up", ""));
        assert!(!first_of(&mut last, at(23.5), "next song", ""));
        // (A third ear, his iPad, hears it as well.)
        assert!(first_of(&mut last, at(30.0), "louder", "phone") && !first_of(&mut last, at(30.3), "louder", "") && !first_of(&mut last, at(30.6), "louder", "iPad"));
        assert!(first_of(&mut last, at(33.0), "louder", "") && !first_of(&mut last, at(33.2), "louder", "iPad") && !first_of(&mut last, at(33.4), "louder", "phone"));
        // His name alone counts too, and nothing is remembered for long.
        assert!(first_of(&mut last, at(40.0), "JAI", "iPad"));
        assert!(!first_of(&mut last, at(40.4), "", ""));
        assert!(first_of(&mut last, at(41.0), "what time is it", "phone") && first_of(&mut last, at(52.0), "what time is it", ""));
    }

    #[test]
    fn claps_through_a_phone_are_told_and_talk_is_not() {
        // A clap: 40 ms of noise that dies away, over a room's faint hiss.
        let mut seed = 7u32;
        let mut noise = move || {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) as f32 / 32_768.0 - 1.0
        };
        let mut room: Vec<f32> = (0..16_000 * 5 / 2).map(|_| noise() * 0.0006).collect();
        for start in [1.2, 1.6] {
            for i in 0..640 {
                room[(start * 16_000.0) as usize + i] += noise() * 0.5 * (-(i as f32) / 40.0).exp();
            }
        }
        // (The run is over when the clip is: the silence behind it says so.)
        let told = |pcm: &[f32], sharp| sounds(pcm, sharp, 1.0).into_iter().map(|h| h.event).collect::<Vec<_>>();
        assert_eq!(told(&room, true), [AcousticEvent::Claps { count: 2 }]);
        assert_eq!(told(&room[..16_000 * 19 / 10], true), [AcousticEvent::Claps { count: 2 }]);
        assert!(told(&room, false).is_empty(), "in a piece of talk only what lasts counts");
        assert!(told(&room[..16_000], true).is_empty() && told(&[0.0; 100], true).is_empty());
        // A bell of a second and a half lasts.
        let bell: Vec<f32> = room[..16_000].iter().copied().chain((0..24_000).map(|i| (i as f32 * 0.35).sin() * 0.2)).chain(room[..8_000].iter().copied()).collect();
        assert_eq!(told(&bell, false), [AcousticEvent::Sound]);
    }

    #[test]
    fn two_or_three_even_blows_are_counted_and_echoes_are_not() {
        let mut seed = 7u32;
        let mut noise = move || {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) as f32 / 32_768.0 - 1.0
        };
        // (Each clap with an echo of a third of its height, 90 ms on, and a room that dies away.)
        let mut counted = |starts: &[f32]| {
            let mut room: Vec<f32> = (0..16_000 * 4).map(|_| noise() * 0.0006).collect();
            for (start, high) in starts.iter().flat_map(|s| [(*s, 0.5), (s + 0.09, 0.15)]) {
                for i in 0..4_000 {
                    room[(start * 16_000.0) as usize + i] += noise() * high * (0.9 * (-(i as f32) / 60.0).exp() + 0.1 * (-(i as f32) / 900.0).exp());
                }
            }
            blows(&room).map(|(count, _)| count)
        };
        assert_eq!(counted(&[1.2, 1.6]), Some(2));
        assert_eq!(counted(&[1.2, 1.55, 1.95]), Some(3));
        assert_eq!(counted(&[1.2]), None, "one clap is no sign");
        assert_eq!(counted(&[1.2, 2.4]), None, "too far apart");
        assert_eq!(counted(&[1.2, 1.4, 2.0]), None, "not even");
        assert_eq!(counted(&[1.0, 1.3, 1.6, 1.9, 2.2]), None, "applause, or somebody hammers");
        assert_eq!(blows(&[0.0; 16_000]), None);
        assert_eq!(blows(&[]), None);
    }

    #[test]
    fn the_log_takes_only_what_it_knows_of_a_report() {
        let line = report(&serde_json::json!({ "away": 61.4, "heard": 2, "icon": true, "muted": true, "system": "Version/26.1\n[TOOL] x=<b>", "words": "secret" }));
        assert_eq!(line, "A page of Sir's was behind other apps for 61 s and heard 2 s of them, opened from the home screen, its microphone was taken away (Version/26.1TOOL xb)");
        assert!(report(&serde_json::Value::Null).starts_with("A page of Sir's was behind other apps for 0 s"));
    }
}
