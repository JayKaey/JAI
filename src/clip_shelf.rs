//! His clips as pictures in a window of their own: "show my clips" (`gui_clips`). Each has its name, its length and a
//! picture from near its end, where what he clipped happened. While the window is open, "the clip" and "this clip" are the
//! one chosen in it. The folder is read when the window opens and after an order about clips, never else.

use crate::pattern::{re, Regex};
use chrono::{DateTime, Local};
use eframe::egui::{ColorImage, TextureHandle};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

/// A picture's size, in pixels.
pub const PICTURE: [usize; 2] = [320, 180];
// shortcut: the newest sixty, pages when somebody looks for an older one here and not in the folder.
pub const SHOWN: usize = 60;

#[derive(Clone)]
pub struct Clip {
    pub film: PathBuf,
    pub at: DateTime<Local>,
    pub bytes: u64,
    /// Its length in seconds, once ffmpeg has looked (0: it could not).
    pub secs: Option<f64>,
    pub image: Option<std::sync::Arc<ColorImage>>,
    pub texture: Option<TextureHandle>,
}

impl Clip {
    /// What he called it; one with nothing but its time for a name is a clip, or a highlight.
    pub fn name(&self) -> String {
        static STAMP: LazyLock<Regex> = LazyLock::new(|| re(r" ?\d{4}-\d\d-\d\d_\d\d-\d\d-\d\d"));
        let name = STAMP.replace(&name_of(&self.film), "").into_owned();
        if name.is_empty() || name.starts_with(' ') { format!("Clip{name}") } else { name }
    }
}

/// A clip lies in a folder of its own, which carries the name.
pub fn name_of(film: &Path) -> String {
    film.parent().and_then(Path::file_name).map_or_else(String::new, |name| name.to_string_lossy().into_owned())
}

#[derive(Clone)]
pub enum Edit {
    Name(String),
    Last(f64),
}

#[derive(Clone, Default)]
pub struct Shelf {
    pub clips: Vec<Clip>,
    /// How many there are in all, and what they take.
    pub all: usize,
    pub bytes: u64,
    pub chosen: Option<PathBuf>,
    /// The new name while he types it, or how many of its last seconds are to be kept.
    pub edit: Option<Edit>,
    /// Something is being done with one, and what came of it.
    pub busy: bool,
    pub said: String,
}

static SHELF: LazyLock<Mutex<Shelf>> = LazyLock::new(Mutex::default);
static OPEN: AtomicBool = AtomicBool::new(false);
/// Counts the readings: an older one stops looking.
static TURN: AtomicU64 = AtomicU64::new(0);
/// Something on the shelf changed since the window was drawn.
static NEWS: AtomicBool = AtomicBool::new(false);

pub fn view<R>(f: impl FnOnce(&mut Shelf) -> R) -> R {
    f(&mut SHELF.lock().unwrap_or_else(|e| e.into_inner()))
}

pub fn is_open() -> bool {
    OPEN.load(Ordering::Acquire)
}

pub fn close() {
    OPEN.store(false, Ordering::Release);
}

/// The window is gone, and its pictures with it.
pub fn clear() {
    view(|shelf| *shelf = Shelf::default());
}

/// (`changed` follows every order about clips, and reads them.)
pub fn open() {
    OPEN.store(true, Ordering::Release);
    crate::gui::sync_windows();
}

/// A clip was saved, cut, renamed or thrown away, or the window is wanted.
pub fn changed() {
    if is_open() {
        read();
    }
}

/// Whether the window is to be drawn anew.
pub fn news() -> bool {
    NEWS.swap(false, Ordering::AcqRel)
}

pub fn told() {
    NEWS.store(true, Ordering::Release);
}

/// What is said of "the clip" or "this clip" while the window is open is meant for the one chosen in it.
pub fn meant(mut args: Value, said: &str) -> Value {
    static NEWEST: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:last|latest|newest|letzte[nms]?|neue?ste[nms]?) (?:saved |screen )?clip\b"));
    let one = matches!(args["action"].as_str(), Some("play" | "rename" | "trash" | "share" | "gif")) && matches!(args["of"].as_str(), None | Some("clip"));
    if one && is_open() && !NEWEST.is_match(said) {
        args["path"] = view(|shelf| shelf.chosen.as_ref().and_then(|film| film.parent()).map(|folder| folder.to_string_lossy().into_owned())).into();
    }
    args
}

/// The clips there are, newest first.
fn found(all: &Path) -> Vec<Clip> {
    let clip = |film: PathBuf| {
        let about = film.metadata().ok()?;
        Some(Clip { at: about.modified().ok()?.into(), bytes: about.len(), film, secs: None, image: None, texture: None })
    };
    let mut clips: Vec<Clip> = std::fs::read_dir(all).into_iter().flatten().flatten().filter_map(|entry| clip(crate::instant_replay::film_in(entry.path())?)).collect();
    clips.sort_by_key(|clip| std::cmp::Reverse(clip.at));
    clips
}

/// The shelf with these clips on it: what is known of one stays, also under another name, and a new one is the chosen one.
fn shelve(shelf: &mut Shelf, mut clips: Vec<Clip>) {
    (shelf.all, shelf.bytes) = (clips.len(), clips.iter().map(|clip| clip.bytes).sum());
    clips.truncate(SHOWN);
    let had = std::mem::take(&mut shelf.clips);
    let same = |a: &Clip, b: &Clip| (a.at, a.bytes) == (b.at, b.bytes);
    for clip in &mut clips {
        if let Some(had) = had.iter().find(|had| same(had, clip)) {
            *clip = Clip { film: std::mem::take(&mut clip.film), ..had.clone() };
        }
    }
    let new = clips.first().map(|clip| clip.at) > had.first().map(|clip| clip.at);
    let still = had.iter().find(|clip| Some(&clip.film) == shelf.chosen.as_ref()).and_then(|chosen| clips.iter().find(|clip| same(clip, chosen)));
    let chosen = still.filter(|_| !new).or(clips.first()).map(|clip| clip.film.clone());
    if chosen != shelf.chosen {
        (shelf.chosen, shelf.edit) = (chosen, None);
    }
    shelf.clips = clips;
    told();
}

fn read() {
    let clips = found(&crate::instant_replay::folder());
    let turn = TURN.fetch_add(1, Ordering::AcqRel) + 1;
    let unseen: Vec<PathBuf> = view(|shelf| {
        shelve(shelf, clips);
        shelf.clips.iter().filter(|clip| clip.secs.is_none()).map(|clip| clip.film.clone()).collect()
    });
    tokio::spawn(async move {
        let ffmpeg = crate::features::find_tool("ffmpeg");
        for film in unseen {
            if TURN.load(Ordering::Acquire) != turn || !is_open() {
                return;
            }
            let (secs, image) = match &ffmpeg {
                Some(ffmpeg) => look(ffmpeg, &film).await,
                None => (None, None),
            };
            view(|shelf| {
                if let Some(clip) = shelf.clips.iter_mut().find(|clip| clip.film == film) {
                    (clip.secs, clip.image) = (Some(secs.unwrap_or(0.0)), image.map(std::sync::Arc::new));
                }
            });
            told();
        }
    });
}

/// How long a clip is, and its picture.
pub(crate) async fn look(ffmpeg: &Path, film: &Path) -> (Option<f64>, Option<ColorImage>) {
    let [w, h] = PICTURE;
    let fit = format!("scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:-1:-1");
    let args = ["-nostdin", "-hide_banner", "-threads", "1", "-sseof", "-6", "-i", &film.to_string_lossy(), "-an", "-frames:v", "1", "-vf", &fit, "-f", "rawvideo", "-pix_fmt", "rgb24", "-"].map(String::from).to_vec();
    let Ok(told) = crate::film_share::run(ffmpeg, args, Duration::from_secs(20)).await else { return (None, None) };
    let image = (told.stdout.len() == w * h * 3).then(|| ColorImage::from_rgb(PICTURE, &told.stdout));
    (crate::film_share::length(&String::from_utf8_lossy(&told.stderr)), image)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_clip_is_the_chosen_one() {
        let clip = |name: &str, minute: i64| Clip { film: Path::new("/clips").join(name).join("clip.mp4"), at: DateTime::from_timestamp(1_798_000_000 + minute * 60, 0).unwrap().into(), bytes: 10, secs: None, image: None, texture: None };
        assert_eq!(clip("Highlight 2026-12-28_10-55-06", 0).name(), "Highlight");
        assert_eq!(clip("2026-12-28_10-55-06", 0).name(), "Clip");
        assert_eq!(clip("2026-12-28_10-55-06 last 20 s", 0).name(), "Clip last 20 s");
        assert_eq!(clip("best goal", 0).name(), "best goal");
        let mut shelf = Shelf::default();
        shelve(&mut shelf, vec![clip("b", 2), clip("a", 1)]);
        assert_eq!((shelf.all, shelf.bytes, shelf.chosen.clone()), (2, 20, Some(clip("b", 2).film)));
        // One he chose himself stays chosen, and what was seen of it is kept.
        shelf.chosen = Some(clip("a", 1).film);
        shelf.clips[1].secs = Some(30.0);
        shelve(&mut shelf, vec![clip("b", 2), clip("a", 1)]);
        assert_eq!((shelf.chosen.clone(), shelf.clips[1].secs), (Some(clip("a", 1).film), Some(30.0)));
        // … also under another name.
        shelve(&mut shelf, vec![clip("b", 2), clip("best goal", 1)]);
        assert_eq!((shelf.chosen.clone(), shelf.clips[1].secs), (Some(clip("best goal", 1).film), Some(30.0)));
        // A new one takes its place, and so does the newest where the chosen one is gone.
        shelve(&mut shelf, vec![clip("c", 3), clip("b", 2), clip("best goal", 1)]);
        assert_eq!(shelf.chosen, Some(clip("c", 3).film));
        shelve(&mut shelf, vec![clip("b", 2), clip("best goal", 1)]);
        assert_eq!(shelf.chosen, Some(clip("b", 2).film));
        shelve(&mut shelf, Vec::new());
        assert_eq!((shelf.chosen, shelf.all), (None, 0));
    }
}
