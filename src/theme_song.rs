//! The theme "album cover" (2027-01-02): his light takes the colours of the cover of the song that plays, and the next song's fade in.
//! A cover is looked at once for each song; while no song plays, the last one's colours stay. (The icon and Plasma's own colours stay
//! with the theme before: redone with every song they would cost more than they show.)

use crate::holo_theme::Theme;
use serde_json::json;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

/// What the setting holds for it.
pub const NAME: &str = "album_cover";

static ON: AtomicBool = AtomicBool::new(false);
/// The colours of the last cover.
static WORN: Mutex<Option<Theme>> = Mutex::new(None);
/// The song they are of, or are being looked for.
static SONG: Mutex<String> = Mutex::new(String::new());

fn lock<T>(of: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    of.lock().unwrap_or_else(|e| e.into_inner())
}

/// What the theme is now: the last cover's colours (kept from one start to the next), at first his yellow.
pub fn theme() -> Theme {
    let kept = || {
        let of = |kept: &serde_json::Value, name: &str| serde_json::from_value::<[u8; 3]>(kept[name].clone()).ok();
        let kept = crate::kit::get("theme", NAME)?;
        Some(of_light(of(&kept, "accent")?, of(&kept, "deep")?))
    };
    lock(&WORN).or_else(kept).unwrap_or(crate::holo_theme::PRESETS[0].2)
}

fn of_light(accent: [u8; 3], deep: [u8; 3]) -> Theme {
    let theme = Theme::of_colour(accent);
    // (A cover in one light gives no second one: the theme's own then.)
    if deep.iter().zip(accent).all(|(a, b)| a.abs_diff(b) < 24) { theme } else { Theme { deep, ..theme } }
}

/// From the board's frame: whether the theme is worn. From then on every song gives its colours, the one that plays at once.
pub fn follow(rt: &tokio::runtime::Handle, name: &str) {
    let on = name == NAME;
    if ON.swap(on, Ordering::Relaxed) != on && on {
        lock(&SONG).clear();
        crate::theme_store::anew();
        rt.spawn(look());
    }
}

/// A song may have begun: where the theme is worn, its cover is looked at.
pub async fn look() {
    if !ON.load(Ordering::Relaxed) || crate::song_quiz::secret() {
        return;
    }
    let Some(now) = crate::music::now_playing().await.filter(|now| now.playing) else { return };
    let song = format!("{} · {}", now.title, now.artist);
    if std::mem::replace(&mut *lock(&SONG), song.clone()) == song {
        return;
    }
    // (A player tells a new song's title at once and its cover when it has loaded it.)
    for wait in [0, 700, 1500, 3000, 6000] {
        tokio::time::sleep(Duration::from_millis(wait)).await;
        if *lock(&SONG) != song {
            return;
        }
        let Some(picture) = crate::music::cover(&now.app, &now.title).await else { continue };
        let Some((accent, deep)) = tokio::task::spawn_blocking(move || crate::party_colours::lights(&picture)).await.ok().flatten() else { continue };
        if *lock(&SONG) == song {
            *lock(&WORN) = Some(of_light(accent, deep));
            let _ = crate::kit::put("theme", NAME, &json!({ "accent": accent, "deep": deep }));
            crate::theme_store::anew();
        }
        return;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cover_gives_a_theme_that_reads() {
        let cover = |one: [u8; 3], other: [u8; 3]| {
            let picture = image::RgbImage::from_fn(64, 64, |x, _| image::Rgb(if x < 40 { one } else { other }));
            let mut bytes = std::io::Cursor::new(Vec::new());
            picture.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
            let (accent, deep) = crate::party_colours::lights(bytes.get_ref()).unwrap();
            of_light(accent, deep)
        };
        let light = |c: [u8; 3]| 0.3 * c[0] as f32 + 0.59 * c[1] as f32 + 0.11 * c[2] as f32;
        for (one, other) in [([200, 20, 30], [20, 40, 160]), ([10, 30, 90], [240, 190, 40]), ([12, 12, 12], [240, 240, 240]), ([0, 0, 0], [0, 0, 0]), ([255, 255, 255], [255, 0, 200]), ([30, 90, 40], [30, 90, 40])] {
            let t = cover(one, other);
            assert!(light(t.accent) > 95.0, "{one:?}, {other:?}: {t:?}");
            assert!(t.accent != t.deep && t.accent != t.alert && light(t.ink) > 220.0 && light(t.void) < 12.0, "{one:?}, {other:?}: {t:?}");
        }
        // Red and blue: a red light with blue behind it.
        let t = cover([200, 20, 30], [20, 40, 160]);
        assert!(t.accent[0] > t.accent[2] && t.deep[2] > t.deep[0], "{t:?}");
        assert!(crate::party_colours::lights(b"no picture").is_none());
    }
}
