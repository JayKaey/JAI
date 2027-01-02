//! A song's colours in the party lyrics, taken from its cover: the hues that stand out in it, each
//! brought to the lightness its part needs, so that every word reads whatever the picture. The
//! picture comes from the player and is read beside the window, never by what draws.

use crate::holo::contrast;
use crate::music_lyrics::Timed;
use crate::party_styles::{seed, Air, Look, Rgb, SETS};
use eframe::egui::{Color32, ColorImage};
use std::f32::consts::TAU;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// A colour as the eye orders them (OKLab): how light, how vivid, which hue (turns).
fn seen(c: Rgb) -> (f32, f32, f32) {
    let [r, g, b] = c.map(|v| { let v = f32::from(v) / 255.0; if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } });
    let (l, m, s) = ((0.4122 * r + 0.5363 * g + 0.0514 * b).cbrt(), (0.2119 * r + 0.6807 * g + 0.1074 * b).cbrt(), (0.0883 * r + 0.2817 * g + 0.63 * b).cbrt());
    let (a, b) = (1.978 * l - 2.4286 * m + 0.4506 * s, 0.0259 * l + 0.7828 * m - 0.8087 * s);
    (0.2105 * l + 0.7936 * m - 0.0041 * s, a.hypot(b), (b.atan2(a) / TAU).rem_euclid(1.0))
}

/// The colour a screen can show for it: less vivid where it cannot be that vivid.
fn tone(light: f32, vivid: f32, hue: f32) -> Rgb {
    let mut vivid = vivid;
    loop {
        let (b, a) = (hue * TAU).sin_cos();
        let (a, b) = (a * vivid, b * vivid);
        let [l, m, s] = [light + 0.3963 * a + 0.2158 * b, light - 0.1056 * a - 0.0639 * b, light - 0.0895 * a - 1.2915 * b].map(|v| v * v * v);
        let rgb = [4.0767 * l - 3.3077 * m + 0.231 * s, -1.2684 * l + 2.6098 * m - 0.3413 * s, -0.0042 * l - 0.7034 * m + 1.7076 * s];
        if vivid < 0.004 || rgb.iter().all(|v| (-0.002..=1.002).contains(v)) {
            return rgb.map(|v| { let v = v.clamp(0.0, 1.0); (if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 } * 255.0).round() as u8 });
        }
        vivid *= 0.96;
    }
}

fn apart(a: Rgb, b: Rgb) -> f32 {
    let c = |c: Rgb| Color32::from_rgb(c[0], c[1], c[2]);
    contrast(c(a), c(b))
}

/// The same hue as light as it takes to stand `least` : 1 off `ground` (lighter, or with
/// `darker` darker).
fn readable(ground: Rgb, least: f32, darker: bool, (light, vivid, hue): (f32, f32, f32)) -> Rgb {
    let step = if darker { -0.02 } else { 0.02 };
    (0..45).map(|k| tone((light + step * k as f32).clamp(0.0, 1.0), vivid, hue)).find(|c| apart(*c, ground) >= least).unwrap_or(if darker { [0; 3] } else { [255; 3] })
}

/// As light, from `light` on, as a hue must be to look like itself: where red and blue are full,
/// yellow is still olive and green dull.
fn full(light: f32, vivid: f32, hue: f32) -> f32 {
    let vivid_at = |l: f32| seen(tone(l, vivid, hue)).1;
    (1..=10).map(|k| light + 0.022 * k as f32).fold(light, |best, l| if vivid_at(l) > vivid_at(best) + 0.004 { l } else { best })
}

/// Yellow falls off through amber: dim yellow reads as olive.
fn amber(hue: f32) -> f32 {
    if YELLOW.contains(&hue) { 0.195 } else { hue }
}

const YELLOW: std::ops::Range<f32> = 0.195..0.34;

/// The hues that stand out in a picture, the strongest first, three at most, each with how vivid
/// it is there.
fn hues(pixels: &[Rgb]) -> Vec<(f32, f32)> {
    const BINS: usize = 36;
    let mut bins = [(0.0f32, 0.0f32); BINS];
    for (light, vivid, hue) in pixels.iter().map(|p| seen(*p)) {
        // (Grey has no hue to speak of, and what is all but black or white neither.)
        if vivid > 0.035 && (0.18..0.97).contains(&light) {
            let bin = &mut bins[(hue * BINS as f32) as usize % BINS];
            (bin.0, bin.1) = (bin.0 + vivid, bin.1 + vivid * vivid);
        }
    }
    let about = |k: usize| [BINS - 1, 0, 1].iter().map(|d| bins[(k + d) % BINS]).fold((0.0, 0.0), |s, b| (s.0 + b.0, s.1 + b.1));
    let mut found: Vec<(usize, f32, f32)> = Vec::new();
    while found.len() < 3 {
        let free = |k: &usize| found.iter().all(|f| { let d = k.abs_diff(f.0); d.min(BINS - d) >= 4 });
        let Some(k) = (0..BINS).filter(free).max_by(|a, b| about(*a).0.total_cmp(&about(*b).0)) else { break };
        let (weight, squares) = about(k);
        if weight < pixels.len() as f32 * 0.004 || weight < found.first().map_or(0.0, |f| f.1 * 0.07) {
            break;
        }
        found.push((k, weight, squares / weight));
    }
    found.into_iter().map(|(k, _, vivid)| ((k as f32 + 0.5) / BINS as f32, vivid)).collect()
}

/// The look a cover gives its song. How the light stands and what the type is are the song's own
/// (`seed`), as without a cover.
fn from_cover(pixels: &[Rgb], seed: u64) -> Look {
    let way = own(seed);
    let black = way.air == Air::Edge;
    let found = hues(pixels);
    let Some(&(a, strong)) = found.first() else {
        // (Black and white: so is its look.)
        let ground = if black { [0; 3] } else { [0x0D, 0x0D, 0x0F] };
        return Look { sung: [0xF4, 0xF4, 0xF2], past: [0xA6, 0xA6, 0xAC], next: [0xC6, 0xC6, 0xCA], mark: [0xF4, 0xF4, 0xF2], on_mark: [0x10, 0x10, 0x12], depth: [0x86, 0x86, 0x8E], glow: [[0xA8, 0xA8, 0xB0], [0xE0, 0xE0, 0xE4], [0x6E, 0x6E, 0x78]], ground, ..way };
    };
    // (A cover in one hue gives its neighbours too: yellow the warm one, not the green.)
    let (b, some) = found.get(1).copied().unwrap_or(((a + if YELLOW.contains(&a) { 0.91 } else { 0.09 }) % 1.0, strong * 0.8));
    let (c, third) = found.get(2).copied().unwrap_or(((a + 0.94) % 1.0, strong * 0.7));
    let ground = if black { [0; 3] } else { tone(0.16, 0.018, a) };
    let vivid = (strong * 1.5).clamp(0.09, 0.27);
    let sung = readable(ground, 4.5, false, (full(0.64, vivid, a), vivid, a));
    // (Close to the sung word's hue, the others are told from it by being paler.)
    let near = (a - b).abs().min(1.0 - (a - b).abs()) < 0.12;
    let calm = (some * 1.1).clamp(0.04, 0.15) * if near { 0.65 } else { 1.0 };
    let pale = near || YELLOW.contains(&b);
    let mark = tone(0.82, (third * 1.3).clamp(0.05, 0.15), c);
    Look {
        sung,
        past: readable(ground, 4.5, false, (if pale { 0.8 } else { 0.66 }, calm, b)),
        next: readable(ground, 4.5, false, (if pale { 0.84 } else { 0.72 }, calm, b)),
        mark,
        on_mark: readable(mark, 4.5, true, (0.58, vivid, amber(a))),
        depth: tone(0.74, (some * 1.4).clamp(0.06, 0.18), b),
        glow: [tone(0.69, (third * 1.1).clamp(0.05, 0.13), amber(c)), tone(0.57, (strong * 1.2).clamp(0.07, 0.2), amber(a)), tone(0.56, (some * 1.1).clamp(0.05, 0.14), amber(b))],
        ground,
        ..way
    }
}

/// The look of a song whose cover is not known: one of the four that glow.
pub(crate) fn own(seed: u64) -> Look {
    SETS[(seed / 7 % 4) as usize].1
}

/// Keep the actual sleeve only for shows that display it. Window and export
/// share the decoded pixels, but each uploads to its own graphics context.
#[derive(Clone)]
pub(crate) struct Album<T = Arc<ColorImage>> {
    pub sleeve: T,
    pub light: T,
}

#[derive(Clone)]
pub(crate) struct Cover {
    pub look: Look,
    pub art: Option<Album>,
}

fn decode(bytes: &[u8], id: u64, display: bool) -> Option<Cover> {
    let image = image::load_from_memory(bytes).ok()?;
    let small = image.thumbnail_exact(64, 64).to_rgb8();
    let look = from_cover(&small.pixels().map(|p| p.0).collect::<Vec<_>>(), id);
    let art = display.then(|| {
        let image = if image.width().max(image.height()) > 1536 { image.thumbnail(1536, 1536) } else { image };
        let size = [image.width() as usize, image.height() as usize];
        Album {
            sleeve: Arc::new(ColorImage::from_rgb(size, &image.into_rgb8())),
            light: Arc::new(ColorImage::from_rgb([64, 64], &image::imageops::blur(&small, 5.))),
        }
    });
    Some(Cover { look, art })
}

/// The two lights of a cover, for a theme: what its look sings in, and the deep one behind it.
pub(crate) fn lights(bytes: &[u8]) -> Option<(Rgb, Rgb)> {
    decode(bytes, 0, false).map(|cover| (cover.look.sung, cover.look.glow[2]))
}

struct Request {
    id: u64,
    app: String,
    since: Instant,
    cover: Option<Cover>,
}

static ASKED: [Mutex<Option<Request>>; 2] = [const { Mutex::new(None) }; 2];

/// The look of the playing song: from its cover, once that is read; its own where it has none
/// (None: not known yet).
pub(crate) fn of(song: &Timed, rt: &tokio::runtime::Handle, display: bool) -> Option<Cover> {
    /// How long a song waits for its cover in the light of the last one.
    const WAITS: Duration = Duration::from_millis(1800);
    let id = seed(&song.title, &song.artist);
    let slot = &ASKED[usize::from(display)];
    let mut asked = slot.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(a) = asked.as_ref().filter(|a| a.id == id && a.app == song.app) {
        // A missing sleeve can become available on a later play of the same
        // track. Keep trying at long intervals only while it is on screen.
        if !display || a.cover.is_some() || a.since.elapsed() < Duration::from_secs(60) {
            return a.cover.clone().or_else(|| (!display && a.since.elapsed() > WAITS).then(|| Cover { look: own(id), art: None }));
        }
    }
    let since = Instant::now();
    *asked = Some(Request { id, app: song.app.clone(), since, cover: None });
    let (app, title) = (song.app.clone(), song.title.clone());
    rt.spawn(async move {
        // (A player tells a new song's title at once and its cover when it has loaded it.)
        for wait in [0, 300, 700, 1500, 3000, 6000] {
            tokio::time::sleep(Duration::from_millis(wait)).await;
            let current = |a: &Request| a.since == since && a.id == id;
            if !slot.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(current) {
                return;
            }
            let Some(picture) = crate::music::cover(&app, &title).await else { continue };
            if let Ok(Some(cover)) = tokio::task::spawn_blocking(move || decode(&picture, id, display)).await {
                if let Some(asked) = slot.lock().unwrap_or_else(|e| e.into_inner()).as_mut().filter(|a| current(a)) {
                    asked.cover = Some(cover);
                }
                return;
            }
        }
    });
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concert_sleeve_is_bounded_and_only_kept_when_displayed() {
        let original = image::RgbImage::from_pixel(2048, 512, image::Rgb([183, 15, 73]));
        let mut bytes = std::io::Cursor::new(Vec::new());
        original.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        let colours = decode(bytes.get_ref(), 12, false).unwrap();
        let full = decode(bytes.get_ref(), 12, true).unwrap();
        assert_eq!(colours.look, full.look);
        assert!(colours.art.is_none());
        let art = full.art.unwrap();
        assert_eq!(art.sleeve.size, [1536, 384]);
        assert_eq!(art.sleeve[(768, 192)], Color32::from_rgb(183, 15, 73));
        assert_eq!(art.light.size, [64, 64]);
        assert!(decode(b"unreadable art", 12, true).is_none());
    }

    /// Whatever the cover, the words read on their ground and on their label.
    #[test]
    fn a_covers_colours_read_whatever_they_are() {
        let covers: Vec<(&str, Vec<Rgb>)> = vec![
            ("black", vec![[2, 2, 2]; 100]),
            ("white", vec![[250, 250, 250]; 100]),
            ("grey with a red speck", [vec![[120, 120, 120]; 99], vec![[230, 20, 20]]].concat()),
            ("deep blue", vec![[10, 12, 80]; 100]),
            ("pale yellow", vec![[250, 240, 170]; 100]),
            ("red, gold and black", [vec![[200, 30, 20]; 40], vec![[190, 130, 20]; 30], vec![[5, 5, 5]; 30]].concat()),
            ("green and violet", [vec![[30, 160, 70]; 50], vec![[120, 60, 190]; 50]].concat()),
            ("every hue", (0..360).map(|h| tone(0.65, 0.15, h as f32 / 360.0)).collect()),
        ];
        for (name, pixels) in covers {
            for seed in (0..4).map(|k| k * 7) {
                let look = from_cover(&pixels, seed);
                for word in [look.sung, look.past, look.next] {
                    assert!(apart(word, look.ground) >= 4.5, "{name}: {word:?} on {:?}", look.ground);
                }
                assert!(apart(look.on_mark, look.mark) >= 4.5, "{name}: {:?} on {:?}", look.on_mark, look.mark);
                assert!(look.sung != look.past, "{name}");
                assert!(seen(look.ground).0 < 0.2, "{name}: the ground is all but black");
            }
        }
    }

    /// It is the cover's colours that show: red stays red, blue blue.
    #[test]
    fn a_look_keeps_the_hues_of_its_cover() {
        let away = |a: f32, b: f32| (a - b).abs().min(1.0 - (a - b).abs());
        for cover in [[200, 30, 20], [20, 60, 200], [30, 160, 70], [190, 130, 20]] {
            let look = from_cover(&[cover; 50], 0);
            assert!(away(seen(look.sung).2, seen(cover).2) < 0.04, "{cover:?} gave {:?}", look.sung);
        }
        // (Yellow is yellow, not olive, and so is what it lights.)
        let gold = from_cover(&[[242, 200, 30]; 50], 0);
        assert!(seen(gold.sung).0 > 0.8, "{:?}", gold.sung);
        assert!(gold.glow.iter().all(|c| seen(*c).2 < 0.21), "{:?}", gold.glow);
        let two = from_cover(&[vec![[200, 30, 20]; 60], vec![[20, 60, 200]; 40]].concat(), 0);
        assert!(away(seen(two.sung).2, seen([200, 30, 20]).2) < 0.04 && away(seen(two.past).2, seen([20, 60, 200]).2) < 0.04, "{two:?}");
        // (A colour goes there and back.)
        for c in [[250, 30, 2], [12, 200, 90], [128, 128, 128], [148, 122, 174]] {
            let (l, v, h) = seen(c);
            assert!(tone(l, v, h).iter().zip(c).all(|(a, b)| a.abs_diff(b) <= 2), "{c:?} became {:?}", tone(l, v, h));
        }
    }
}
