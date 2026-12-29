//! A picture changed by word: "turn this picture to the left", "mirror it", "make it black and white", "crop
//! it to a square", "put these pictures side by side"; and read: "what does this picture say?", "describe this
//! photo". It is about the same pictures as his other picture orders (`kit_files::these_pictures`); each stays
//! as it is, a new one lies beside it.

use crate::kit::say;
use crate::kit_files::{name_of, not_in_a_test, open_picture, re, save_picture, shot_named, these_pictures, tied};
use crate::pattern::Regex;
use crate::tools::ToolContext;
use image::imageops::{self, FilterType};
use image::{DynamicImage, RgbaImage};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// The longest side of several pictures put together.
const SIDE: u32 = 8000;

static TURN: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:turn|rotate|spin)\s+{PIC}(?:\s+(?:by\s+)?(?P<by>90|180)\s+degrees?)?(?:\s+(?:to\s+the\s+)?(?P<way>left|right|around|upside\s+down|clockwise|counter\s*clockwise|anti\s*clockwise))?$|^(?:dreh|drehe|rotiere)\s+{BILD}(?:\s+(?:um\s+)?(?P<um>90|180)\s+grad)?(?:\s+(?:nach\s+)?(?P<weg>links|rechts|um|auf\s+den\s+kopf|im\s+uhrzeigersinn|gegen\s+den\s+uhrzeigersinn))?$")
});
static MIRROR: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:mirror|flip)\s+{PIC}(?:\s+(?P<how>horizontally|vertically|upside\s+down))?$|^(?:spiegle|spiegel|spiegele)\s+{BILD}$"));
static LOOK: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:make|turn)\s+{PIC}\s+(?:a\s+(?:bit|little)\s+|much\s+)?(?P<how>black\s+and\s+white|gr[ae]y|gr[ae]yscale|monochrome|brighter|darker|sharper|square|more\s+colou?rful)$|^(?P<verb>brighten|darken|sharpen)\s+{PIC}(?:\s+up)?$|^(?:mach|mache)\s+{BILD}\s+(?:etwas\s+|ein\s+bisschen\s+|viel\s+)?(?P<wie>schwarz\s*-?\s*wei(?:ß|ss)|heller|dunkler|schärfer|quadratisch|bunter)$|^(?P<crop>crop|cut|trim)\s+{PIC}\s+(?:to|into|as)\s+(?:a\s+)?square$|^(?P<schnitt>schneid|schneide)\s+{BILD}\s+(?:quadratisch|zu\s+einem\s+quadrat)(?:\s+zu)?$")
});
static TOGETHER: LazyLock<Regex> = LazyLock::new(|| {
    const THEM: &str = r"(?:these|those|the|the\s+selected|my)\s+(?:(?:last|newest|latest)\s+)?(?:(?:\d+|two|three|four|five|six|selected)\s+)?(?:pictures|images|photos|screenshots|pics)";
    const SIE: &str = r"(?:die|diese|den|diesen|meine)\s+(?:(?:letzten|neuesten)\s+)?(?:(?:\d+|zwei|drei|vier|fünf|sechs)\s+)?(?:bilder|bildern|fotos|screenshots)";
    re(&format!(r"^(?:put|place|join|stitch|combine|merge|lay)\s+{THEM}\s+(?:(?P<beside>side\s+by\s+side|next\s+to\s+each\s+other|beside\s+each\s+other)|(?P<below>on\s+top\s+of\s+each\s+other|below\s+each\s+other|under\s+each\s+other|one\s+below\s+the\s+other)|together|(?:in)?to\s+one(?:\s+(?:picture|image|photo))?)$|^(?:make|create)\s+(?:me\s+)?a\s+collage\s+(?:of|from|out\s+of|with)\s+{THEM}$|^(?:leg|lege|stell|stelle|setz|setze|füg|füge|pack|packe)\s+{SIE}\s+(?:nebeneinander|zusammen|(?P<unter>untereinander|übereinander))$|^(?:mach|mache|erstell|erstelle)\s+(?:mir\s+)?eine\s+collage\s+(?:aus|von|mit)\s+{SIE}$"))
});

static READ: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:read|read\s+out)\s+(?:me\s+)?(?:(?:the\s+)?(?:text|words)\s+(?:in|on|of|from)\s+)?{PIC}(?:\s+(?:out|aloud|loud|to\s+me))*$|^what\s+does\s+(?:it\s+say\s+(?:in|on)\s+{PIC}|{PIC}\s+say)$|^what(?:s|\s+is)\s+written\s+(?:in|on)\s+{PIC}$|^(?P<copy>copy|extract|grab|get)\s+(?:me\s+)?(?:all\s+)?(?:the\s+)?(?:text|words)\s+(?:from|in|out\s+of|of|on)\s+{PIC}$|^lies\s+(?:mir\s+)?(?:den\s+text\s+(?:aus|in|auf)\s+(?:dem|diesem)\s+(?:bild|foto|screenshot)|{BILD})(?:\s+vor)?$|^was\s+steht\s+(?:auf|in)\s+(?:dem|diesem)\s+(?:bild|foto|screenshot)$|^(?P<kopier>kopier|kopiere)\s+den\s+text\s+(?:aus|von|in|auf)\s+(?:dem|diesem)\s+(?:bild|foto|screenshot)$")
});
static SEE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^describe\s+{PIC}(?:\s+(?:to|for)\s+me)?$|^what(?:s|\s+is)\s+(?:(?:in|on|shown\s+(?:in|on)|happening\s+(?:in|on))\s+)?{PIC}(?:\s+(?:of|showing|about))?$|^what\s+does\s+{PIC}\s+show$|^what\s+(?:can|do)\s+you\s+see\s+(?:in|on)\s+{PIC}$|^tell\s+me\s+(?:what(?:s|\s+is)\s+(?:in|on)|about)\s+{PIC}$|^was\s+(?:ist|sieht\s+man|siehst\s+du)\s+(?:auf|in)\s+(?:dem|diesem)\s+(?:bild|foto|screenshot)(?:\s+zu\s+sehen)?$|^was\s+zeigt\s+{BILD}$|^(?:beschreib|beschreibe)\s+(?:mir\s+)?{BILD}$")
});

/// What he wants done to a picture, by the normalised sentence: `file_helper`'s arguments.
pub fn command(s: &str) -> Option<Value> {
    if !["pic", "image", "photo", "screenshot", "bild", "foto"].iter().any(|word| s.contains(word)) {
        return None;
    }
    let of_shot = |mut args: Value| {
        if let Some(shot) = shot_named(s) {
            args["shot"] = json!(shot);
        }
        Some(args)
    };
    if let Some(c) = READ.captures(s) {
        return of_shot(json!({"action": "read_picture", "copy": c.name("copy").or(c.name("kopier")).is_some()}));
    }
    if SEE.is_match(s) {
        return of_shot(json!({"action": "describe_picture"}));
    }
    let how = if let Some(c) = TURN.captures(s) {
        let way = c.name("way").or(c.name("weg")).map_or("", |way| way.as_str());
        let by = c.name("by").or(c.name("um")).map_or("", |by| by.as_str());
        match way {
            // ("Turn this picture" alone says too little.)
            "" if by.is_empty() && !s.starts_with("rot") => return None,
            _ if by == "180" || matches!(way, "around" | "um") || way.starts_with("upside") || way.starts_with("auf") => "around",
            "left" | "links" => "left",
            _ if way.starts_with("counter") || way.starts_with("anti") || way.starts_with("gegen") => "left",
            _ => "right",
        }
    } else if let Some(c) = MIRROR.captures(s) {
        if c.name("how").is_some_and(|how| how.as_str() != "horizontally") { "flip" } else { "mirror" }
    } else if let Some(c) = LOOK.captures(s) {
        match ["how", "verb", "wie", "crop", "schnitt"].iter().find_map(|name| c.name(name))?.as_str() {
            "brighter" | "brighten" | "heller" => "brighter",
            "darker" | "darken" | "dunkler" => "darker",
            "sharper" | "sharpen" | "schärfer" => "sharper",
            "square" | "quadratisch" | "crop" | "cut" | "trim" | "schneid" | "schneide" => "square",
            "bunter" => "colourful",
            how if how.starts_with("more") => "colourful",
            _ => "grey",
        }
    } else if let Some(c) = TOGETHER.captures(s) {
        if c.name("below").or(c.name("unter")).is_some() { "stacked" } else { "together" }
    } else {
        return twice(s);
    };
    let args = json!({"action": "edit_picture", "how": how});
    if !matches!(how, "together" | "stacked") {
        return of_shot(args);
    }
    // ("Put my last two screenshots side by side.")
    static LAST: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:last|newest|latest|letzten|neuesten)\s+(?:(?P<n>\d+|\p{L}+)\s+)?(?:pictures|images|photos|(?P<shots>screenshots)|pics|bilder|fotos)\b"));
    let mut args = args;
    if let Some(c) = LAST.captures(s) {
        c.name("shots")?;
        args["last"] = json!(c.name("n").map_or(Some(2), |n| crate::kit_quick::num(n.as_str()))?);
    }
    Some(args)
}

/// "Make this picture black and white and brighter", "mirror it and make it darker": one after the other.
fn twice(s: &str) -> Option<Value> {
    static AND: LazyLock<Regex> = LazyLock::new(|| re(r"\s+(?:and(?:\s+then)?|und(?:\s+dann)?)\s+"));
    static IT: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:it|them|es|sie)\b"));
    static VERB: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:make|turn|rotate|spin|mirror|flip|brighten|darken|sharpen|crop|cut|trim|mache?|drehe?|rotiere|spieg[a-z]+|schneide?)\b"));
    // (One change alone; "smaller" is an order of its own.)
    let one = |text: &str| {
        let how = if crate::kit_files::asks_smaller(text) { "smaller".to_string() } else { command(text)?["how"].as_str()?.to_string() };
        (!["together", "stacked"].iter().any(|word| how.contains(word))).then_some(how)
    };
    AND.find_iter(s).find_map(|and| {
        let (first, then) = (&s[..and.start()], &s[and.end()..]);
        let first = one(first)?;
        let german = ["mach", "dreh", "roti", "spieg", "schneid"].iter().any(|verb| s.starts_with(verb));
        let then = if VERB.is_match(then) {
            IT.replace(then, if german { "das bild" } else { "this picture" }).into_owned()
        } else if german {
            format!("mach das bild {then}")
        } else {
            format!("make this picture {then}")
        };
        let mut args = json!({"action": "edit_picture", "how": format!("{first} {}", one(&then)?)});
        if let Some(shot) = shot_named(s) {
            args["shot"] = json!(shot);
        }
        Some(args)
    })
}

/// Whether `then` is one more change to the picture `last` is about ("… black and white" and "brighter").
pub fn goes_on(last: &str, then: &str) -> bool {
    command(&crate::intents::normalize_phrase(&format!("{last} and {then}"))).is_some_and(|args| args["how"].as_str().is_some_and(|how| how.contains(' ')))
}

/// "What does this picture say?", "describe this photo".
pub async fn look(ctx: &ToolContext, args: &Value) -> Result<String, String> {
    let picture = these_pictures(ctx, args["shot"].as_str()).await?.swap_remove(0);
    if args["action"] == "describe_picture" {
        const SHOWS: &str = "Say in two short, plain sentences what this picture shows. Do not guess who a person is.";
        let open = tokio::task::spawn_blocking(move || open_picture(&picture)).await.map_err(|e| e.to_string())??;
        let told = crate::room_camera::about_picture(ctx, &open.to_rgba8(), SHOWS, "I can't put it into words right now, Sir.").await?;
        return Ok(say(told.clone(), told));
    }
    let text = crate::screen::ocr_file(&picture).await?;
    let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if words.is_empty() {
        return Err("I can read no words in it, Sir.".into());
    }
    if args["copy"] == true {
        if tied() {
            return Ok(not_in_a_test("Would copy the words of a picture"));
        }
        crate::clipboard::write(text.trim()).await?;
        return Ok(say(text.trim(), "Copied, Sir."));
    }
    let spoken = if words.chars().count() <= 600 { words } else { "It is a longer text, Sir. Here it is.".into() };
    Ok(say(text.trim(), spoken))
}

pub async fn run(ctx: &ToolContext, args: &Value) -> Result<String, String> {
    let how = args["how"].as_str().unwrap_or("").to_string();
    let pictures = match args["last"].as_u64() {
        // (The older one first.)
        Some(n) => tokio::task::spawn_blocking(move || crate::image_viewer::latest_screenshots(n.min(30) as usize)).await.map_err(|e| e.to_string())?.into_iter().rev().collect(),
        None => these_pictures(ctx, args["shot"].as_str()).await?,
    };
    let joined = matches!(how.as_str(), "together" | "stacked");
    if joined && !(2..=30).contains(&pictures.len()) {
        return Err(if pictures.len() < 2 { "One picture alone can't be put together with anything, Sir." } else { "That is more than thirty pictures, Sir." }.into());
    }
    if tied() {
        return Ok(not_in_a_test(&format!("Would change {} picture(s): {how}", pictures.len())));
    }
    let (made, failed) = tokio::task::spawn_blocking(move || {
        if joined {
            return match put_together(&pictures, how == "stacked") {
                Ok(out) => (vec![out], Vec::new()),
                Err(e) => (Vec::new(), vec![e]),
            };
        }
        let done = pictures.iter().map(|src| {
            let tail = if how.contains(' ') { " (edited)" } else { tail(&how) };
            open_picture(src).and_then(|img| save_picture(src, how.split(' ').fold(img, edited), tail, None))
        });
        let (made, failed): (Vec<_>, Vec<_>) = done.partition(|out| out.is_ok());
        (made.into_iter().flatten().collect(), failed.into_iter().filter_map(Result::err).collect())
    })
    .await
    .map_err(|e| e.to_string())?;
    let Some(first) = made.first() else { return Err(failed.into_iter().next().unwrap_or_default()) };
    ctx.focus.note_file(first);
    let shown = made.iter().map(|p| p.display().to_string()).chain(failed).collect::<Vec<_>>().join("\n");
    let spoken = if made.len() == 1 { format!("Saved {}, Sir.", name_of(first)) } else { format!("Saved {} pictures beside the originals, Sir.", made.len()) };
    Ok(say(shown, spoken))
}

fn tail(how: &str) -> &'static str {
    match how {
        "left" | "right" | "around" => " (turned)",
        "mirror" | "flip" => " (mirrored)",
        "grey" => " (black and white)",
        "brighter" => " (brighter)",
        "darker" => " (darker)",
        "sharper" => " (sharper)",
        "square" => " (square)",
        _ => " (more colour)",
    }
}

fn edited(img: DynamicImage, how: &str) -> DynamicImage {
    match how {
        "left" => img.rotate270(),
        "right" => img.rotate90(),
        "around" => img.rotate180(),
        "mirror" => img.fliph(),
        "flip" => img.flipv(),
        "grey" => img.grayscale(),
        "sharper" => img.unsharpen(1.2, 2),
        "smaller" => crate::kit_files::smaller(&img),
        "square" => {
            let side = img.width().min(img.height());
            img.crop_imm((img.width() - side) / 2, (img.height() - side) / 2, side, side)
        }
        _ => {
            // (By its curve, so that black stays black and white white.)
            let curve: Vec<u8> = (0..256).map(|v| (255.0 * (v as f32 / 255.0).powf(if how == "darker" { 1.35 } else { 0.72 })).round() as u8).collect();
            let mut img = img.to_rgba8();
            for p in img.pixels_mut() {
                if how == "colourful" {
                    let light = 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32;
                    (0..3).for_each(|k| p[k] = (light + (p[k] as f32 - light) * 1.35).round().clamp(0.0, 255.0) as u8);
                } else {
                    (0..3).for_each(|k| p[k] = curve[p[k] as usize]);
                }
            }
            DynamicImage::ImageRgba8(img)
        }
    }
}

/// Up to three in one row (or each below the other), more in rows of the same width.
fn put_together(pictures: &[PathBuf], down: bool) -> Result<PathBuf, String> {
    let all = pictures.iter().map(|src| Ok(open_picture(src)?.to_rgba8())).collect::<Result<Vec<_>, String>>()?;
    let across = if all.len() > 3 { (all.len() as f32).sqrt().ceil() as usize } else { all.len() };
    let whole = if down { joined(&all, true) } else { joined(&all.chunks(across).map(|row| joined(row, false)).collect::<Vec<_>>(), true) };
    save_picture(&pictures[0], DynamicImage::ImageRgba8(whole), " (together)", None)
}

/// Pictures of one height beside each other, or of one width below each other: the smallest one's.
fn joined(parts: &[RgbaImage], down: bool) -> RgbaImage {
    let (across, along) = (|p: &RgbaImage| if down { p.width() } else { p.height() }, |p: &RgbaImage| if down { p.height() } else { p.width() });
    let least = parts.iter().map(across).min().unwrap_or(1).max(1);
    let long: f32 = parts.iter().map(|p| along(p) as f32 * least as f32 / across(p).max(1) as f32).sum();
    let least = (least as f32 * (SIDE as f32 / long).min(1.0)).max(1.0);
    let sized: Vec<RgbaImage> = parts
        .iter()
        .map(|p| {
            let by = least / across(p).max(1) as f32;
            let [w, h] = [p.width(), p.height()].map(|v| ((v as f32 * by).round() as u32).max(1));
            if (w, h) == p.dimensions() { p.clone() } else { imageops::resize(p, w, h, FilterType::CatmullRom) }
        })
        .collect();
    let total: u32 = sized.iter().map(along).sum();
    let (w, h) = if down { (least.round() as u32, total) } else { (total, least.round() as u32) };
    let mut whole = RgbaImage::from_pixel(w, h, image::Rgba([0, 0, 0, 255]));
    let mut at = 0i64;
    for part in &sized {
        let (x, y) = if down { (0, at) } else { (at, 0) };
        imageops::overlay(&mut whole, part, x, y);
        at += along(part) as i64;
    }
    whole
}

/// Whether a picture of that name is one he made from another.
pub fn is_made(path: &Path) -> bool {
    path.file_stem().is_some_and(|stem| {
        let stem = stem.to_string_lossy();
        [" (cut out)", " background)", " (small)", " (turned)", " (mirrored)", " (black and white)", " (brighter)", " (darker)", " (sharper)", " (square)", " (more colour)", " (together)", " (edited)"].iter().any(|end| stem.contains(end))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn he_understands_what_is_to_happen_to_a_picture() {
        let how = |said: &str| command(&crate::intents::normalize(said)).map(|args| args["how"].as_str().unwrap_or("").to_string());
        for (said, meant) in [
            ("Turn this picture to the left", "left"),
            ("Rotate this photo", "right"),
            ("Rotate these pictures by 180 degrees", "around"),
            ("Turn this picture upside down", "around"),
            ("Rotate my last screenshot counterclockwise", "left"),
            ("Mirror this picture", "mirror"),
            ("Flip this image vertically", "flip"),
            ("Make this picture black and white", "grey"),
            ("Make this photo a bit brighter", "brighter"),
            ("Sharpen this picture", "sharper"),
            ("Crop this picture to a square", "square"),
            ("Make these photos more colourful", "colourful"),
            ("Put these pictures side by side", "together"),
            ("Put these two photos next to each other", "together"),
            ("Make a collage of these pictures", "together"),
            ("Put these screenshots below each other", "stacked"),
            ("Dreh das Bild nach links", "left"),
            ("Spiegel das Foto", "mirror"),
            ("Mach das Bild schwarz-weiß", "grey"),
            ("Mach die Bilder etwas heller", "brighter"),
            ("Leg die Bilder nebeneinander", "together"),
            ("Put my last two screenshots side by side", "together"),
            ("Make this picture black and white and brighter", "grey brighter"),
            ("Mirror this picture and make it darker", "mirror darker"),
            ("Turn this photo to the left and crop it to a square", "left square"),
            ("Make this picture smaller and black and white", "smaller grey"),
            ("Make this picture black and white and smaller", "grey smaller"),
            ("Mach das Bild schwarz-weiß und heller", "grey brighter"),
        ] {
            assert_eq!(how(said).as_deref(), Some(meant), "{said}");
        }
        assert_eq!(command("rotate my last screenshot"), Some(json!({"action": "edit_picture", "how": "right", "shot": "last"})));
        let does = |said: &str| command(&crate::intents::normalize(said)).map(|args| (args["action"].as_str().unwrap_or("").to_string(), args["copy"] == true));
        for said in ["Read this picture", "Read me the text in this photo", "What does this picture say?", "What does it say on my last screenshot?", "What's written on this picture?", "Was steht auf dem Bild?", "Lies mir das Bild vor"] {
            assert_eq!(does(said), Some(("read_picture".into(), false)), "{said}");
        }
        for said in ["Copy the text from this picture", "Kopier den Text aus dem Screenshot"] {
            assert_eq!(does(said), Some(("read_picture".into(), true)), "{said}");
        }
        for said in ["Describe this picture", "What's in this picture?", "What does this photo show?", "What can you see in this picture?", "Was ist auf dem Bild zu sehen?", "Beschreib das Foto"] {
            assert_eq!(does(said), Some(("describe_picture".into(), false)), "{said}");
        }
        assert_eq!(command("put my last two photos side by side"), None, "only screenshots have an order he knows");
        assert_eq!(command("put my last two screenshots side by side"), Some(json!({"action": "edit_picture", "how": "together", "last": 2})));
        let clauses = |said: &str| crate::compound_planner::clauses(said).len();
        assert_eq!((clauses("Make this picture black and white and brighter"), clauses("Make this picture brighter and open Firefox")), (1, 2));
        for said in ["Turn this picture", "Make this picture brighter and the screen darker", "Turn the page to the left", "Make this picture smaller", "Make the screen brighter", "Merge these pictures into one PDF", "Make this picture my wallpaper", "Flip a coin", "Mirror my screen"] {
            assert_eq!(how(said), None, "{said}");
        }
    }

    #[test]
    fn a_changed_picture_lies_beside_the_old_one() {
        let dir = std::env::temp_dir().join(format!("jai-picture-edit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // Red at the left, blue at the right.
        let two = |w: u32, h: u32| RgbaImage::from_fn(w, h, |x, _| if x < w / 2 { image::Rgba([255, 0, 0, 255]) } else { image::Rgba([0, 0, 255, 255]) });
        let (a, b) = (dir.join("A.png"), dir.join("B.png"));
        two(40, 20).save(&a).unwrap();
        two(80, 80).save(&b).unwrap();
        let img = || DynamicImage::ImageRgba8(two(40, 20));
        let left = edited(img(), "left").to_rgba8();
        assert_eq!((left.dimensions(), left.get_pixel(5, 5)[2], left.get_pixel(5, 35)[0]), ((20, 40), 255, 255), "its right side is on top then");
        assert_eq!(edited(img(), "mirror").to_rgba8().get_pixel(2, 2)[2], 255);
        assert_eq!(edited(img(), "square").to_rgba8().dimensions(), (20, 20));
        let grey = edited(img(), "grey").to_rgba8();
        assert!(grey.pixels().all(|p| p[0] == p[1] && p[1] == p[2]));
        let half = DynamicImage::ImageRgba8(RgbaImage::from_pixel(4, 4, image::Rgba([100, 100, 100, 90])));
        let (light, dark) = (edited(half.clone(), "brighter").to_rgba8(), edited(half, "darker").to_rgba8());
        assert!(light.get_pixel(0, 0)[0] > 120 && dark.get_pixel(0, 0)[0] < 85 && light.get_pixel(0, 0)[3] == 90);
        // One height beside each other, one width below each other.
        let beside = put_together(&[a.clone(), b.clone()], false).unwrap();
        assert_eq!((name_of(&beside).as_str(), image::image_dimensions(&beside).unwrap()), ("A (together).png", (60, 20)));
        assert_eq!(image::image_dimensions(put_together(&[a.clone(), b.clone()], true).unwrap()).unwrap(), (40, 60));
        let four = [a.clone(), b.clone(), a.clone(), b.clone()];
        assert_eq!(image::image_dimensions(put_together(&four, false).unwrap()).unwrap(), (60, 40), "two rows of two");
        assert!(is_made(&beside) && !is_made(&a));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
