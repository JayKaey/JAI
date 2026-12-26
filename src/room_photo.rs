//! "Take a photo of me": a few seconds over the live picture to get ready, then the webcam's own
//! picture, kept in Pictures/JAI. It is the only one that is ever kept, and only on Sir's word.
use super::{close, glance, is_open, lock, open, Session};
use crate::tools::ToolContext;
use eframe::egui::ColorImage;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::runtime::Handle;

/// Out of so many pictures he keeps the clearest: Sir moves, and the light is still settling.
const TRIES: usize = 6;

/// When he took the last one: "another one" is one more of it.
static TAKEN: Mutex<Option<Instant>> = Mutex::new(None);

pub(super) fn just_taken() -> bool {
    lock(&TAKEN).is_some_and(|at| at.elapsed() < Duration::from_secs(120))
}

/// The count over the picture. Told to stop, he takes none and leaves the window as it was.
struct Count(Arc<Session>, bool);

impl Count {
    fn from(session: Arc<Session>, at: Instant) -> Self {
        let was_open = is_open();
        if crate::gui::windows_supported() {
            open();
        }
        lock(&session.data).photo = Some(at);
        Self(session, was_open)
    }
}

impl Drop for Count {
    fn drop(&mut self) {
        lock(&self.0.data).photo = None;
        if !self.1 {
            close();
        }
    }
}

/// Sir has gone on to something else: "another one" is of that.
pub fn over() {
    *lock(&TAKEN) = None;
}

/// How much of a picture is edges: a blurred one has few.
fn clear(image: &ColorImage) -> f32 {
    let w = image.width();
    let steps = image.pixels.chunks_exact(w).step_by(3).flat_map(|row| row.windows(3).step_by(2).map(|p| p[0].g().abs_diff(p[2].g()) as f32));
    let (sum, n) = steps.fold((0., 0u32), |(sum, n), step| (sum + step * step, n + 1));
    sum / n.max(1) as f32
}

fn clearest(session: &Session, side: usize, rt: &Handle) -> Option<Arc<ColorImage>> {
    let (mut after, mut best) = (Instant::now(), None::<(f32, Arc<ColorImage>)>);
    for _ in 0..TRIES {
        let Some(frame) = session.next(side, Some(after), rt) else { break };
        after = frame.at;
        let edges = clear(&frame.image);
        if best.as_ref().is_none_or(|(most, _)| edges > *most) {
            best = Some((edges, frame.image));
        }
    }
    best.map(|(_, image)| image)
}

fn save(image: &ColorImage, dir: &Path) -> Result<PathBuf, String> {
    let bytes: Vec<u8> = image.pixels.iter().flat_map(|p| [p.r(), p.g(), p.b()]).collect();
    let picture = image::RgbImage::from_raw(image.width() as u32, image.height() as u32, bytes).ok_or("The webcam's picture was broken.")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("Photo {}.png", chrono::Local::now().format("%Y-%m-%d %H-%M-%S")));
    picture.save(&path).map_err(|e| format!("I couldn't save the photo, Sir: {e}"))?;
    Ok(path)
}

pub(super) async fn take(tools: &ToolContext, seconds: u64) -> Result<String, String> {
    let (session, _camera) = glance(tools).await?;
    let side = session.desk();
    let at = Instant::now() + Duration::from_secs(seconds.clamp(1, 60));
    let count = Count::from(session.clone(), at);
    tokio::time::sleep_until(at.into()).await;
    let rt = Handle::current();
    let picture = tokio::task::spawn_blocking(move || clearest(&session, side, &rt)).await.map_err(|e| e.to_string())?.ok_or("I get no picture from the camera.")?;
    let path = tokio::task::spawn_blocking(move || save(&picture, &crate::image_viewer::folder("Pictures").join("JAI"))).await.map_err(|e| e.to_string())??;
    drop(count);
    *lock(&TAKEN) = Some(Instant::now());
    tracing::info!("[camera] A photo, as Sir asked");
    crate::image_viewer::run_tool(tools, &json!({ "path": path, "query": "Photo" })).await?;
    Ok(crate::kit::say(format!("Saved as {}", path.display()), "There you are, Sir."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Color32;

    #[test]
    fn the_clearest_picture_is_the_one_with_the_most_edges() {
        let stripes = |soft: usize| {
            ColorImage { size: [64, 32], pixels: (0..64 * 32).map(|i| { let x = i % 64; let up = (x / 8) % 2 == 0; Color32::from_gray(if soft > 0 && x % 8 < soft { 128 } else if up { 220 } else { 30 }) }).collect() }
        };
        assert!(clear(&stripes(0)) > clear(&stripes(3)) && clear(&stripes(3)) > clear(&ColorImage::new([64, 32], Color32::from_gray(90))));
    }

    #[test]
    fn another_one_is_a_photo_only_right_after_one() {
        let _store = crate::kit::test_lock();
        let photo = || super::super::words::command("another one").is_some();
        over();
        assert!(!photo());
        *lock(&TAKEN) = Some(Instant::now());
        assert!(photo());
        over();
        assert!(!photo());
    }

    #[test]
    fn a_photo_is_kept_as_the_webcam_gave_it() {
        let dir = tempfile::tempdir().unwrap();
        let image = ColorImage { size: [2, 1], pixels: vec![Color32::from_rgb(200, 10, 20), Color32::from_rgb(1, 2, 3)] };
        let path = save(&image, &dir.path().join("JAI")).unwrap();
        assert_eq!(image::open(path).unwrap().to_rgb8().into_raw(), [200, 10, 20, 1, 2, 3]);
    }
}
