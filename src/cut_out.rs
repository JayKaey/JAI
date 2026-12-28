//! A picture's background by word: "remove the background of this picture", "make it white",
//! "blur it". It is about the picture open in front or selected in the file manager, or the last
//! screenshot where he names one. The cut-out network of `photo3d` tells the subject from the
//! rest; the picture stays as it is, the new one lies beside it.

use crate::kit::say;
use crate::kit_files::{name_of, not_in_a_test, these_pictures, tied, unique};
use crate::pattern::Regex;
use crate::photo3d;
use crate::tools::ToolContext;
use image::imageops::{self, FilterType};
use image::{GrayImage, Rgb, Rgb32FImage, RgbImage, Rgba, RgbaImage};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// The longest side the colours along the edge are worked out at.
const SIDE: u32 = 1600;
/// The memory the network takes for those seconds (6.8 GB, measured), and some to spare.
const NEEDS: u64 = 8 << 30;

const PIC: &str = r"(?:(?:this|that|these|those|the|my|the selected|the last|my last) (?:pictures?|images?|photos?|screenshots?|pics?))";
const BILD: &str = r"(?:(?:(?:das|dem|des|dieses|diesem|diesen|den|die|diese|mein|meinem|meinen|vom) )?(?:letzte[nms]? )?(?:bild(?:e?s|er|ern)?|fotos?|screenshots?))";
const WHO: &str = r"(?:me|myself|us|(?:the|that|this|my) (?:\w+ ){0,2}\w+)";
const WEN: &str = r"(?:mich|uns|(?:den|die|das|meinen?|diese[ns]?) (?:\w+ ){0,2}\w+)";

fn re(pattern: &str) -> Regex {
    let whole = r"(?:the background (?:of|from|in|on|out of) {PIC}|{PIC}'?s? background)";
    Regex::new(&pattern.replace("{BG}", whole).replace("{PIC}", PIC).replace("{BILD}", BILD).replace("{WHO}", WHO).replace("{WEN}", WEN)).expect("a cut-out order")
}

static GONE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:remove|delete|erase|clear|take away|take out|cut out|cut away|cut off|get rid of) {BG}$|^cut out {WHO} (?:of|from|in|on) {PIC}$|^cut {WHO} out (?:of|from) {PIC}$|^(?:entferne?|lösche?|nimm) den hintergrund (?:aus |von |in |bei |auf )?{BILD}(?: (?:weg|raus|heraus))?$|^schneide? {WEN} (?:aus|auf|in|von) {BILD}(?: (?:aus|raus|heraus|frei))?$|^stelle? (?:{WEN} (?:aus|auf|in|von) )?{BILD} frei$")
});
static OTHER: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:make|turn|change|set|colou?r|paint) {BG} (?:to |into )?(?:a |an )?(?P<c>.+)$|^(?:give|put) {PIC} (?:a|an|on a|on an|in front of a|in front of an) (?P<c2>.+?) background$|^replace {BG} (?:with|by) (?:a |an )?(?P<c3>.+?)(?: one| background)?$|^(?P<c4>blur) {BG}$|^(?:mache?|färbe?|stelle?) den hintergrund (?:von |in |auf |bei )?{BILD} (?P<c5>.+)$|^(?:gib|gebe) {BILD} einen (?P<c6>.+?) hintergrund$")
});

/// What stands behind the subject: nothing, the picture's own background blurred, or a colour.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Behind {
    Nothing,
    Blur,
    Colour([u8; 3]),
}

fn behind(said: &str) -> Option<Behind> {
    match said {
        "none" | "transparent" | "see through" | "invisible" | "clear" | "durchsichtig" | "durchsichtigen" | "transparenten" | "weg" => Some(Behind::Nothing),
        "blur" | "blurry" | "blurred" | "out of focus" | "unscharf" | "unscharfen" | "verschwommen" | "verschwommenen" => Some(Behind::Blur),
        colour => crate::interface::parse_color(colour).map(Behind::Colour),
    }
}

pub fn command(s: &str) -> Option<Value> {
    if !["background", "hintergrund", "cut", "schneid", "frei"].iter().any(|word| s.contains(word)) {
        return None;
    }
    let what = if GONE.is_match(s) {
        "none".to_string()
    } else {
        let c = OTHER.captures(s)?;
        let said = (1..c.len()).find_map(|n| c.get(n))?.as_str();
        match behind(said)? {
            Behind::Nothing => "none".to_string(),
            Behind::Blur => "blur".to_string(),
            Behind::Colour(_) => said.to_string(),
        }
    };
    let mut args = json!({"action": "cut_out", "behind": what});
    if let Some(shot) = crate::kit_files::shot_named(s) {
        args["shot"] = json!(shot);
    }
    Some(args)
}

pub async fn run(ctx: &ToolContext, args: &Value) -> Result<String, String> {
    let said = args["behind"].as_str().unwrap_or("none");
    let behind = behind(said).ok_or_else(|| format!("I know no colour called {said}, Sir."))?;
    let pictures = these_pictures(ctx, args["shot"].as_str()).await?;
    let net = ctx.config.read(|c| photo3d::dir(c)).join(photo3d::CUTOUT);
    if !net.is_file() {
        return Err("The network that tells a picture's subject from its background isn't on this PC, Sir.".into());
    }
    if tied() {
        return Ok(not_in_a_test(&format!("Would cut out {} picture(s): {behind:?}", pictures.len())));
    }
    let free = crate::vram_guard::free_memory();
    if free < NEEDS {
        return Err(format!("That needs {} gigabytes of memory for a moment, Sir, and only {} are free.", NEEDS >> 30, free >> 30));
    }
    // (In a thread of its own at the lowest priority, which the network's threads take over.)
    let (made, failed) = tokio::task::spawn_blocking(move || {
        std::thread::spawn(move || {
            crate::platform::lower_thread_priority();
            work(&net, &pictures, behind)
        })
        .join()
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|_| "Cutting it out failed, Sir.".to_string())??;
    let Some(first) = made.first() else { return Err(failed.into_iter().next().unwrap_or_default()) };
    ctx.focus.note_file(first);
    let shown = made.iter().map(|p| p.display().to_string()).chain(failed).collect::<Vec<_>>().join("\n");
    let spoken = if made.len() == 1 { format!("Saved {}, Sir.", name_of(first)) } else { format!("Saved {} pictures beside the originals, Sir.", made.len()) };
    Ok(say(shown, spoken))
}

/// The new pictures, and why others were not made.
fn work(net: &Path, pictures: &[PathBuf], behind: Behind) -> Result<(Vec<PathBuf>, Vec<String>), String> {
    let started = std::time::Instant::now();
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get() / 2);
    let mut net = photo3d::session(net, threads)?;
    let (mut made, mut failed) = (Vec::new(), Vec::new());
    for src in pictures {
        let new = std::fs::read(src).ok().and_then(|bytes| crate::image_viewer::load_upright(&bytes)).ok_or_else(|| format!("I can't read {} as a picture, Sir.", name_of(src))).and_then(|img| {
            let rgba = img.to_rgba8();
            let rgb = img.into_rgb8();
            let mut alpha = photo3d::matte(&mut net, &rgb)?;
            // (What was see-through stays so.)
            alpha.pixels_mut().zip(rgba.pixels()).for_each(|(a, was)| a[0] = a[0].min(was[3]));
            let solid = alpha.pixels().filter(|a| a[0] > 127).count() as f32 / (alpha.width() * alpha.height()).max(1) as f32;
            if !(0.002..0.98).contains(&solid) {
                return Err(format!("I can't tell what stands in front in {}, Sir.", name_of(src)));
            }
            let tail = match behind {
                Behind::Nothing => "cut out",
                Behind::Blur => "blurred background",
                Behind::Colour(_) => "new background",
            };
            let out = unique(src.with_file_name(format!("{} ({tail}).png", src.file_stem().unwrap_or_default().to_string_lossy())));
            before(&rgb, &alpha, behind).save(&out).map_err(|e| format!("I couldn't save {}, Sir: {e}", name_of(&out)))?;
            Ok(out)
        });
        match new {
            Ok(out) => made.push(out),
            Err(e) => failed.push(e),
        }
    }
    tracing::info!("[CUT OUT] {} of {} picture(s) in {} ms", made.len(), pictures.len(), started.elapsed().as_millis());
    Ok((made, failed))
}

/// The average colour (0 to 1, all that `fast_blur` keeps of a float) around every pixel, each pixel
/// counting as much as `weight` says.
fn around(colours: &Rgb32FImage, weight: &GrayImage, turned: bool, sigma: f32) -> Rgb32FImage {
    let w = |x, y| { let a = weight.get_pixel(x, y)[0] as f32 / 255.0; if turned { 1.0 - a } else { a } };
    let (width, height) = colours.dimensions();
    let sum = imageops::fast_blur(&image::Rgba32FImage::from_fn(width, height, |x, y| { let (c, w) = (colours.get_pixel(x, y), w(x, y)); Rgba([c[0] * w, c[1] * w, c[2] * w, w]) }), sigma);
    Rgb32FImage::from_fn(width, height, |x, y| { let s = sum.get_pixel(x, y); if s[3] > 1e-4 { Rgb([s[0] / s[3], s[1] / s[3], s[2] / s[3]]) } else { *colours.get_pixel(x, y) } })
}

/// The subject of `rgb` before something else. Along its edge a pixel holds some of the old
/// background (hair above all): what is the subject's own there is told from the colours on both
/// sides (Forte's fast foreground estimate, 2021: once widely, once closely).
fn before(rgb: &RgbImage, alpha: &GrayImage, behind: Behind) -> RgbaImage {
    let (w, h) = rgb.dimensions();
    let scale = (SIDE as f32 / w.max(h) as f32).min(1.0);
    let (sw, sh) = (((w as f32 * scale) as u32).max(1), ((h as f32 * scale) as u32).max(1));
    let small = imageops::resize(rgb, sw, sh, FilterType::Triangle);
    let matte = imageops::resize(alpha, sw, sh, FilterType::Triangle);
    let picture = Rgb32FImage::from_fn(sw, sh, |x, y| Rgb(small.get_pixel(x, y).0.map(|v| v as f32 / 255.0)));
    let (mut front, mut back) = (picture.clone(), picture.clone());
    for sigma in [sw.max(sh) as f32 / 40.0, 2.0] {
        (front, back) = (around(&front, &matte, false, sigma), around(&back, &matte, true, sigma));
        for (x, y, f) in front.enumerate_pixels_mut() {
            let (c, b, a) = (picture.get_pixel(x, y), back.get_pixel(x, y), matte.get_pixel(x, y)[0] as f32 / 255.0);
            for i in 0..3 {
                f[i] = (f[i] + a * (c[i] - a * f[i] - (1.0 - a) * b[i])).clamp(0.0, 1.0);
            }
        }
    }
    let whole = |img: Rgb32FImage| imageops::resize(&RgbImage::from_fn(sw, sh, |x, y| Rgb(img.get_pixel(x, y).0.map(|v| (v * 255.0).round() as u8))), w, h, FilterType::Triangle);
    let blurred = (behind == Behind::Blur).then(|| whole(around(&picture, &matte, true, sw.max(sh) as f32 / 90.0)));
    let front = whole(front);
    RgbaImage::from_fn(w, h, |x, y| {
        // (The network's faintest traces are dust, not hair.)
        let a = ((alpha.get_pixel(x, y)[0] as f32 - 10.0) / 235.0).clamp(0.0, 1.0);
        let own = if a > 0.98 { rgb.get_pixel(x, y).0 } else { front.get_pixel(x, y).0 };
        let new = match behind {
            Behind::Nothing => return Rgba([own[0], own[1], own[2], (a * 255.0).round() as u8]),
            Behind::Colour(c) => c,
            Behind::Blur => blurred.as_ref().map_or(own, |b| b.get_pixel(x, y).0),
        };
        let mix = |i: usize| (own[i] as f32 * a + new[i] as f32 * (1.0 - a)).round() as u8;
        Rgba([mix(0), mix(1), mix(2), 255])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(said: &str) -> Option<Value> {
        crate::kit::command(&crate::intents::normalize_phrase(said), said).filter(|(tool, args)| *tool == "file_helper" && args["action"] == "cut_out").map(|(_, args)| args)
    }

    #[test]
    fn a_pictures_background_is_taken_away_or_changed_by_word() {
        for said in [
            "Remove the background of this picture", "Remove the background from the photo", "Delete the background in that image", "Get rid of the background of this photo",
            "Remove this picture's background", "Cut me out of this picture", "Cut out the dog in this photo", "Cut the red car out of this picture",
            "Make the background of this picture transparent", "Give this picture a transparent background", "Entferne den Hintergrund aus dem Bild", "Entferne den Hintergrund von diesem Foto",
            "Schneide mich aus dem Bild aus", "Schneide die Person aus diesem Foto aus", "Stell das Bild frei", "Mach den Hintergrund von dem Bild durchsichtig", "Mach den Hintergrund von diesem Bild weg",
        ] {
            assert_eq!(order(said), Some(json!({"action": "cut_out", "behind": "none"})), "{said}");
        }
        for (said, what) in [
            ("Make the background of this picture white", "white"), ("Change the background of this photo to dark blue", "dark blue"), ("Give this picture a green background", "green"),
            ("Put this picture on a black background", "black"), ("Replace the background of this picture with red", "red"), ("Mach den Hintergrund von dem Bild weiß", "weiß"),
            ("Gib dem Bild einen schwarzen Hintergrund", "schwarzen"), ("Blur the background of this photo", "blur"), ("Make the background of this picture blurry", "blur"),
            ("Mach den Hintergrund von diesem Foto unscharf", "blur"),
        ] {
            assert_eq!(order(said), Some(json!({"action": "cut_out", "behind": what})), "{said}");
        }
        assert_eq!(order("Remove the background of my last screenshot"), Some(json!({"action": "cut_out", "behind": "none", "shot": "last"})));
        assert_eq!(order("Remove the background of this screenshot"), Some(json!({"action": "cut_out", "behind": "none", "shot": "this"})));
        for other in [
            "Remove the background", "Make the background white", "Remove the background noise", "Make this picture my background", "Cut the clip in half", "Cut the engine",
            "Make the background of this picture my wallpaper", "Set this picture as my background", "Mach den Hintergrund weiß", "Bin ich morgen frei",
        ] {
            assert_eq!(order(other), None, "{other}");
        }
    }

    /// A red disc on green, its edge half and half: cut out, its edge is red and not brown.
    #[test]
    fn a_subject_takes_none_of_its_background_along() {
        let near = |x: u32, y: u32| (60.0 - ((x as f32 - 100.0).powi(2) + (y as f32 - 80.0).powi(2)).sqrt()).clamp(-4.0, 4.0) / 8.0 + 0.5;
        let alpha = GrayImage::from_fn(200, 160, |x, y| image::Luma([(near(x, y) * 255.0).round() as u8]));
        let rgb = RgbImage::from_fn(200, 160, |x, y| { let a = near(x, y); Rgb([(220.0 * a + 20.0 * (1.0 - a)) as u8, (30.0 * a + 200.0 * (1.0 - a)) as u8, 30]) });
        let cut = before(&rgb, &alpha, Behind::Nothing);
        assert_eq!((cut.get_pixel(100, 80)[3], cut.get_pixel(5, 5)[3]), (255, 0));
        for (x, y, p) in cut.enumerate_pixels().filter(|(_, _, p)| (40..250).contains(&p[3])) {
            assert!(p[0] > 175 && p[1] < 75, "{x},{y}: {p:?}");
        }
        let white = before(&rgb, &alpha, Behind::Colour([255; 3]));
        assert_eq!((white.get_pixel(5, 5).0, white.get_pixel(100, 80).0), ([255; 4], [220, 30, 30, 255]));
        // Blurred, the background beside the disc keeps its own green.
        let blurred = before(&rgb, &alpha, Behind::Blur);
        let beside = blurred.get_pixel(100 + 66, 80);
        assert!(beside[1] > 185 && beside[0] < 45, "{beside:?}");
        // A tiny picture has no edge to speak of, and still comes out.
        assert_eq!(before(&RgbImage::new(1, 1), &GrayImage::new(1, 1), Behind::Blur).dimensions(), (1, 1));
    }

    #[test]
    #[ignore = "runs the real network on the picture CUT_OUT names; what it makes lies beside it"]
    fn the_network_cuts_a_real_picture_out() {
        let dir = PathBuf::from(std::env::var("PHOTO3D_DIR").unwrap_or_else(|_| "models/photo3d".into()));
        let pictures: Vec<PathBuf> = std::env::var("CUT_OUT").expect("CUT_OUT names pictures, with : between them").split(':').map(PathBuf::from).collect();
        for behind in [Behind::Nothing, Behind::Blur, Behind::Colour([255, 212, 0])] {
            let started = std::time::Instant::now();
            println!("{behind:?}: {:?} in {} ms", work(&dir.join(photo3d::CUTOUT), &pictures, behind).unwrap(), started.elapsed().as_millis());
        }
    }
}
