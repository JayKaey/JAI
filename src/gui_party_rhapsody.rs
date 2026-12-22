//! Queen. A clock made from the vocal entrances drives both the words and
//! the scenery. No simulation step or wall clock to catch up on a seek.
use super::super::draw::{haze_ring, sparkle};
use super::backdrops::ellipse;
use super::projection::{Projector, Slot};
use super::*;

#[path = "rhapsody_sky.rs"]
mod sky;
use sky::Stage;

thread_local! { static STATE: Slot<Stage> = const { Slot::new(None) }; }
pub(super) const STAGE: Projector<Stage> = Projector(&STATE);

/// The gaps before the opera and the coda survive a different tempo, a
/// longer lead-in and missing lines. Use the record's clock for fragments.
fn music_time(score: &Score, t: f32) -> f32 {
    let (Some(first), Some(last)) = (score.phrases.first(), score.phrases.last()) else { return t };
    let start = first.from;
    let end = score.phrases.iter().rev().take_while(|p| p.line == last.line).last().unwrap().from;
    let span = end - start;
    if !(220.0..=520.0).contains(&span) {
        return t;
    }
    let entry = |centre: f32| {
        let target = start + span * centre / 342.8;
        score
            .phrases
            .windows(2)
            .filter(|pair| (pair[1].from - target).abs() < span * 0.065 && pair[1].from - pair[0].until > 4.)
            .max_by(|a, b| (a[1].from - a[0].until).total_cmp(&(b[1].from - b[0].until)))
            .map_or(target, |pair| pair[1].from)
    };
    let opera = entry(185.9);
    let coda = entry(299.9);
    let (a, b, from, to) = if t < opera {
        (start, opera, 0., 185.9)
    } else if t < coda {
        (opera, coda, 185.9, 299.9)
    } else {
        (coda, end, 299.9, 342.8)
    };
    mix(from, to, (t - a) / (b - a))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Cue {
    clock: [f32; 4], // time, distance, song intensity, room between lines
    light: [f32; 4], // storm, eclipse, breaks in the cloud, lightning
    scene: [f32; 4], // ivory path, gate, disintegration, sunset
}

fn cue(score: &Score, at: f32) -> Cue {
    let t = music_time(score, at);
    let rise = |a, b| smooth((t - a) / (b - a));
    let wave = |a, b, c, d| rise(a, b) * (1. - rise(c, d));
    let gap = if score.at(at).is_some() {
        0.
    } else {
        let last = score.phrases.iter().rev().find(|p| p.until <= at).map_or(-10., |p| p.until);
        smooth((at - last) * 0.46) * smooth((score.next(at).unwrap_or(f32::MAX) - at) * 0.6)
    };
    let opera = wave(178., 186., 242., 246.);
    let rock = wave(239., 247., 293., 305.);
    let solo = wave(150., 163., 181., 188.);
    let sunset = rise(294., 319.);
    let storm = (0.32 * rise(76., 126.) + 0.68 * rise(144., 176.)) * (1. - rise(272., 303.));
    // Integrate speed ramps analytically, including after the ramp.
    let travel = |start: f32, end: f32, ramp: f32| {
        let ramped = |x: f32| {
            let k = (x / ramp).clamp(0., 1.);
            ramp * k.powi(3) * (1. - 0.5 * k) + (x - ramp).max(0.)
        };
        ramped(t - start) - ramped(t - end)
    };
    let distance = 0.58 * t + 0.74 * travel(29., 285., 17.) + 3.2 * travel(148., 179., 8.) + 4.7 * travel(241., 291., 7.);
    let flash = [129.2, 148.8, 166.1, 180.5, 194.1, 196.3, 199.2, 216.7, 226.4, 237.1, 244.4, 255., 269.8, 285.3]
        .into_iter()
        .enumerate()
        .map(|(i, strike)| {
            let side = if i % 2 == 0 { 1. } else { -1. };
            side * wave(strike - 0.17, strike, strike, strike + 0.96)
        })
        .sum();
    Cue {
        clock: [t, distance, 0.55 * solo + 0.78 * opera + rock, gap],
        light: [storm, wave(217., 247., 289., 305.), wave(31., 58., 91., 159.) + sunset, flash],
        scene: [
            wave(10., 33., 172., 190.) + 0.7 * wave(287., 309., 325., 348.),
            wave(34., 58., 288., 302.),
            wave(136., 177., 284., 302.),
            sunset,
        ],
    }
}

pub(super) fn sky(cx: &mut Cx) {
    if STAGE.failed() {
        return opera::theatre(cx);
    }
    let shot = cue(cx.score, cx.t);
    if !STAGE.allocated() {
        // Software painters skip GL callbacks. Place their crescent underneath
        // the callback so the first GPU frame matches every later visit.
        let at = cx.on(cx.half * vec2(0.43 * (shot.clock[0] * 0.032).cos(), -0.58));
        let r = 0.24 * cx.half.min_elem() * cx.u;
        let ink = rgb(cx.look.past);
        let disk = eframe::egui::Shape::circle_filled;
        cx.out.under.push(disk(at, r * 1.32, holo::a(ink, 0.31)));
        cx.out.under.push(disk(at, r, ink));
        cx.out.under.push(disk(at + vec2(0.22, 0.11) * r, r * 0.94, rgb(cx.look.depth)));
    }
    STAGE.project(cx, shot);
}

/// Keep the full phrase fixed for the rapid exchanges. A small point of
/// starlight crosses just the word being sung at the speed of that word.
pub(super) fn sing(cx: &mut Cx, phrase: usize) {
    let p = &cx.score.phrases[phrase];
    let word = cx.own(phrase, 0).start;
    // Hold the face through a phrase, even if an entrance lands inside it.
    let t = music_time(cx.score, p.from);
    let rock = (244.0..300.0).contains(&t);
    let response = p.kind == Kind::Constellation;
    let face = if rock {
        Face::WideSlanted
    } else if t < 48. || t >= 300. || response && (185.9..244.).contains(&t) {
        Face::Didone
    } else {
        cx.face()
    };
    let narrow = cx.half.x < cx.half.y;
    let wide = (cx.half.x * if narrow { 1.65 } else { 1.4 }).min(1340.);
    let high = (cx.half.y * 0.69).min(if p.n == 1 { 188. } else { 480. });
    let laid = rock::laid(cx, phrase, face, rock || response, [wide, high, 1.10, 0.], None);
    let gold = rgb(cx.look.sung);
    let ice = holo::mix(rgb(cx.look.past), Color32::WHITE, 0.24);
    let ink = rgb(cx.look.ground);
    let alpha = cx.fade;
    // Lay the shadows down first. A lower row must never dim the one above.
    for row in laid.chunk_by(|a, b| a.at.y == b.at.y) {
        let w = &row[0];
        let centre = cx.on(vec2(0., w.at.y));
        let radius = vec2(w.at.x.abs() + (0.5 * w.text.width + 0.17) * w.size, 0.58 * w.size) * cx.u;
        cx.out.haze(holo::a(ink, 0.52 * alpha), &|x| ellipse(centre, radius * (0.9 + x * 0.65), 28));
    }
    for w in &laid {
        let current = word == w.j;
        let [up, down] = w.text.reach();
        let size = w.size * cx.u;
        let centre = cx.on(w.at);
        let place = |v: Vec2| Some(centre + v * size);
        let colour = if current {
            gold
        } else if w.j < word {
            Color32::WHITE
        } else {
            ice
        };
        let shine = if current {
            1.
        } else if w.j < word {
            0.96
        } else {
            0.78
        };
        cx.out.outline(&w.text, size, holo::a(ink, 0.9 * alpha), (0.048 * size).clamp(1.0, 5.0), 1., &place);
        if face == Face::Didone {
            // Keep the fine horizontal strokes intact at small window sizes.
            let weight = (0.014 * size).max(cx.out.pixel());
            cx.out.outline(&w.text, size, holo::a(colour, alpha * shine), weight, 1., &place);
        }
        let top = holo::mix(colour, Color32::WHITE, if current { 0.72 } else { 0.17 });
        let bottom = if current { gold } else { holo::mix(colour, ice, 0.41) };
        cx.out.shade = Some(Box::new(move |v| holo::mix(top, bottom, smooth((v.y + up) / (up + down).max(0.1)))));
        cx.out.word(&w.text, size, holo::a(Color32::WHITE, alpha * shine), Blur::None, &|_, _| Some(STILL), &place);
        cx.out.shade = None;
    }
    if let Some(w) = laid.iter().find(|w| w.j == word) {
        let note = &cx.score.words[word];
        let end = cx.score.words.get(word + 1).map_or(note.to, |next| note.to.min(next.from));
        let run = ((cx.t - note.from) / (end - note.from).max(0.01)).clamp(0., 1.);
        let baseline = laid.iter().filter(|l| l.at.y == w.at.y).map(|l| l.text.reach()[1]).fold(0., f32::max);
        let size = w.size * cx.u;
        let half = w.text.width * 0.5 * size;
        let at = cx.on(w.at) + vec2(half * (2. * run - 1.), (baseline + 0.067) * size);
        let r = 0.092 * size;
        let from = at.x - half * run * 2.;
        cx.out.net(10, 2, &|a, b| (Pos2::new(mix(from, at.x, a), at.y + (b - 0.5) * 0.022 * size), holo::a(gold, alpha * a)));
        cx.out.haze(holo::a(gold, alpha * 0.74), &|x| haze_ring(at, r * (0.4 + x * 3.0)));
        cx.out.fill(&sparkle(at, r), holo::a(Color32::WHITE, alpha));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lyric_source::{Line, Lyrics};
    use crate::party_styles::score;

    fn lines(times: &[f32]) -> Lyrics {
        let lines = times
            .iter()
            .map(|&at| Line { at, text: "One more step".into(), words: vec![(at, at + 0.1), (at + 0.1, at + 0.2), (at + 0.2, at + 0.36)] })
            .collect();
        Lyrics { lines, source: "test".into(), placed: true }
    }

    #[test]
    fn rhapsody_follows_the_two_entrances_without_retiming_any_word() {
        let lyrics = lines(&[6., 97., 145., 181., 207., 263., 319., 362.]);
        let mut s = score(&lyrics, &Kind::turns(""), 57);
        let before = s.words.clone();
        let show = super::super::super::staging("Bohemian Rhapsody - Remastered", "Queen", Some(&lyrics), "").unwrap();
        crate::party_shows::stage(&mut s, &lyrics, show);
        assert_eq!(s.words, before);
        assert_eq!(s.backdrop, Some(Backdrop::Rhapsody));
        assert!(s.phrases.iter().all(|p| matches!(p.kind, Kind::Aria | Kind::Constellation)));
        for (i, w) in s.words.iter().enumerate() {
            assert_eq!(s.at(w.from), Some((w.phrase, i)));
        }
        for (phrase, expected) in [(0, 0.), (3, 185.9), (6, 299.9), (7, 342.8)] {
            assert!((music_time(&s, s.phrases[phrase].from) - expected).abs() < 0.001);
        }
        assert!(super::super::super::staging("Bohemian Rhapsody", "Queen", Some(&lyrics), "Aria").is_none());
        assert!(crate::party_shows::of("Bohemian Rhapsody", "Another band").is_none());
    }

    #[test]
    fn rhapsody_seeks_cover_calm_storm_eclipse_and_coda_without_jumps() {
        let s = score(&lines(&[0., 55., 152., 185.9, 194., 214., 243., 274., 299.9, 342.8]), &Kind::turns(""), 1);
        let storm = cue(&s, 167.);
        assert!(storm.clock[3] > 0.99 && storm.light[0] > 0.6 && storm.scene[2] > 0.7);
        assert!(cue(&s, 194.1).light[3].abs() > 0.95);
        assert_eq!(cue(&s, 261.).light[1], 1.);
        assert_eq!(cue(&s, 342.).light[0], 0.);
        assert_eq!(cue(&s, 167.), storm);
        let mut prev = cue(&s, 0.);
        for frame in 1..=354 * 60 {
            let c = cue(&s, frame as f32 / 60.);
            let dt = c.clock[1] - prev.clock[1];
            assert!((0.0..0.12).contains(&dt), "camera travel at {frame} was {dt}");
            assert!(c.light.iter().chain(&c.scene).all(|x| x.is_finite() && x.abs() <= 1.));
            prev = c;
        }
        assert_eq!(music_time(&Score::default(), 190.), 190.);
        assert_eq!(music_time(&score(&lines(&[150., 163.]), &[Kind::Aria], 1), 164.), 164.);
    }
}
