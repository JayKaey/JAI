//! What a picture shows, in words: the model that talks with Sir, with the picture part its
//! makers publish beside it. It runs in an engine of its own, only while Sir asks such things,
//! and ends ten minutes after the last question.
use crate::{
    config::{JaiConfig, PRIMARY_MODEL},
    runtime::{LlmRuntime, Phase, Profile},
};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use eframe::egui::{ColorImage, Rect};
use serde_json::json;
use std::{
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
use tokio::sync::Mutex;

/// `PRIMARY_MODEL`'s picture part.
const SIGHT: super::vision::Model =
    ("unsloth/Qwen3.5-2B-GGUF/resolve/f6d5376be1edb4d416d56da11e5397a961aca8ae/mmproj-F16.gguf", "qwen3.5-2b-sight.gguf", 668_227_264, "7035e9cb8d7c6a9681d07eef9a364783e86ea4cd73faab2eabb4f43a101830c7");
const RESTS: Duration = Duration::from_secs(600);
/// The memory it takes, its model read into it and all.
const NEEDS: u64 = 3 << 30;

struct Eyes {
    engine: Arc<LlmRuntime>,
    used: Instant,
}

static EYES: Mutex<Option<Eyes>> = Mutex::const_new(None);

pub(super) fn there(dir: &Path) -> bool {
    is_here(dir, &SIGHT)
}

fn is_here(dir: &Path, model: &super::vision::Model) -> bool {
    std::fs::metadata(dir.join(model.1)).is_ok_and(|file| file.len() == model.2)
}

/// Fetches the picture part and the finer finder of things in the background, where they are not
/// here yet.
pub(super) fn fetch(dir: &Path) {
    static FETCHING: AtomicBool = AtomicBool::new(false);
    if there(dir) && is_here(dir, &super::vision::FINER) || FETCHING.swap(true, Ordering::AcqRel) {
        return;
    }
    let dir = dir.to_path_buf();
    tokio::spawn(async move {
        if let Err(e) = super::vision::fetch(&dir, &[SIGHT, super::vision::FINER], "His picture model", &|_| {}).await {
            tracing::warn!("[camera] {e}");
        }
        FETCHING.store(false, Ordering::Release);
    });
}

async fn engine(cfg: &JaiConfig, dir: &Path) -> Result<Arc<LlmRuntime>, String> {
    // (One that takes long to start goes on starting, and the next question waits for it too.)
    let engine = running(cfg, dir).await?;
    engine.wait_ready(Duration::from_secs(60)).await.map_err(|status| status.detail)?;
    Ok(engine)
}

/// The engine as it is, or a new one that starts.
async fn running(cfg: &JaiConfig, dir: &Path) -> Result<Arc<LlmRuntime>, String> {
    let mut eyes = EYES.lock().await;
    if let Some(running) = eyes.as_mut().filter(|e| e.engine.status().phase != Phase::Unavailable) {
        running.used = Instant::now();
        return Ok(running.engine.clone());
    }
    if !there(dir) {
        fetch(dir);
        return Err("the picture model is not here yet".into());
    }
    let mut system = sysinfo::System::new();
    system.refresh_memory();
    if system.available_memory() < NEEDS + (1 << 30) {
        return Err("too little free memory".into());
    }
    // (The engine runs in its own folder.)
    let sight = crate::runtime::absolute(&dir.join(SIGHT.1)).to_string_lossy().into_owned();
    let args = ["--no-webui", "--reasoning", "off", "-fa", "on", "--image-max-tokens", "256", "--mmproj", &sight].map(String::from).to_vec();
    let game = crate::vram_guard::game_now().is_some();
    let voice = Profile::voice(cfg);
    let engine = LlmRuntime::start_with(cfg, Profile { model: PRIMARY_MODEL.into(), ctx: 2048, slots: 1, port: cfg.llm_port + 32, args, log: "jai-eyes.log", idle: game, ..voice });
    if let Some(failed) = eyes.replace(Eyes { engine: engine.clone(), used: Instant::now() }) {
        failed.engine.shutdown();
    } else {
        tokio::spawn(async {
            loop {
                tokio::time::sleep(Duration::from_secs(60)).await;
                let mut eyes = EYES.lock().await;
                if let Some(old) = eyes.take_if(|e| e.used.elapsed() > RESTS) {
                    old.engine.shutdown();
                    return;
                }
            }
        });
    }
    Ok(engine)
}

/// The part of the picture (in its pixels) as a JPEG of 200 to 500 pixels a side: about 200 of
/// the model's tokens, two to four seconds of reading.
fn jpeg(image: &ColorImage, part: Rect) -> Option<Vec<u8>> {
    let [w, h] = [image.width() as u32, image.height() as u32];
    let whole = image::RgbImage::from_raw(w, h, image.pixels.iter().flat_map(|p| [p.r(), p.g(), p.b()]).collect())?;
    let part = part.intersect(Rect::from_min_max(eframe::egui::Pos2::ZERO, eframe::egui::pos2(w as f32, h as f32)));
    let (x, y) = (part.left() as u32, part.top() as u32);
    let (cut_w, cut_h) = ((part.width() as u32).min(w - x), (part.height() as u32).min(h - y));
    if cut_w < 16 || cut_h < 16 {
        return None;
    }
    let cut = image::imageops::crop_imm(&whole, x, y, cut_w, cut_h).to_image();
    let scale = (500. / cut_w.max(cut_h) as f32).min((200. / cut_w.min(cut_h) as f32).max(1.));
    let size = [cut_w, cut_h].map(|side| ((side as f32 * scale) as u32).max(32));
    let mut cut = image::imageops::resize(&cut, size[0], size[1], image::imageops::FilterType::Triangle);
    // (What is dark in the evening it names better as by day: "a beer mug", not "a cup".)
    let mean = cut.iter().map(|v| u32::from(*v)).sum::<u32>() / cut.len() as u32;
    if mean < 90 {
        let light = 110. / mean.max(28) as f32;
        cut.iter_mut().for_each(|v| *v = (f32::from(*v) * light).min(255.) as u8);
    }
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 88).encode_image(&cut).ok()?;
    Some(bytes.into_inner())
}

/// Loaded ahead, where a question is about to come.
pub(super) async fn opens(cfg: &JaiConfig, dir: &Path) -> Result<(), String> {
    engine(cfg, dir).await.map(|_| ())
}

/// What the model says to `question` about this part of a picture.
pub(super) async fn ask(cfg: &JaiConfig, dir: &Path, image: &ColorImage, part: Rect, question: &str) -> Result<String, String> {
    let picture = jpeg(image, part).ok_or("there is no picture")?;
    let engine = engine(cfg, dir).await?;
    let content = json!([{ "type": "image_url", "image_url": { "url": format!("data:image/jpeg;base64,{}", STANDARD.encode(picture)) } }, { "type": "text", "text": question }]);
    let body = json!({ "messages": [{ "role": "user", "content": content }], "max_tokens": 90, "temperature": 0.2, "stream": false, "cache_prompt": false });
    let answer = engine.answer(&body, Duration::from_secs(45)).await?;
    Some(answer.trim().trim_matches('"').to_string()).filter(|a| !a.is_empty()).ok_or_else(|| "nothing was said".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{pos2, Color32};

    #[test]
    fn a_part_of_a_picture_is_cut_and_brought_to_a_size_the_model_reads_quickly() {
        let mut image = ColorImage::new([1280, 720], Color32::BLACK);
        for y in 100..200 {
            for x in 300..400 {
                image[(x, y)] = Color32::RED;
            }
        }
        let size = |part: Rect| jpeg(&image, part).map(|bytes| image::load_from_memory(&bytes).unwrap().into_rgb8());
        // The hand far away is drawn larger, the whole picture smaller; both keep their shape.
        let hand = size(Rect::from_min_max(pos2(300., 100.), pos2(400., 200.))).unwrap();
        assert_eq!(hand.dimensions(), (200, 200));
        assert!(hand.get_pixel(100, 100)[0] > 200 && hand.get_pixel(100, 100)[1] < 60, "{:?}", hand.get_pixel(100, 100));
        assert_eq!(size(Rect::from_min_max(pos2(0., 0.), pos2(1280., 720.))).unwrap().dimensions(), (500, 281));
        // A part that reaches over the edge is cut at it; one outside is no picture.
        assert_eq!(size(Rect::from_min_max(pos2(1100., 500.), pos2(1500., 900.))).unwrap().dimensions(), (200, 244));
        assert!(size(Rect::from_min_max(pos2(1300., 0.), pos2(1500., 100.))).is_none());
        // By evening light it is lifted, by day it stays.
        for (light, shown) in [(30u8, 100..120), (150, 148..152)] {
            let grey = ColorImage::new([300, 300], Color32::from_gray(light));
            let seen = image::load_from_memory(&jpeg(&grey, Rect::EVERYTHING).unwrap()).unwrap().into_rgb8();
            assert!(shown.contains(&seen.get_pixel(100, 100)[1]), "{light}: {:?}", seen.get_pixel(100, 100));
        }
    }
}
