//! PDFs by voice, on what is selected in the file manager (or the PDF open in front): pictures and
//! PDFs bound into one, pages taken out, one made small enough to upload, its text saved, a page
//! turned. The file he named stays as it is; what is made lies beside it.

use crate::kit::say;
use crate::kit_files::{name_of, not_in_a_test, tied, unique};
use crate::pattern::Regex;
use crate::tools::ToolContext;
use pdf_extract::{Dictionary, Document, Object, ObjectId, Stream};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

const PICTURES: [&str; 4] = ["png", "jpg", "jpeg", "webp"];
/// The longest side of a picture on a page (A4 at 190 dots an inch), and in a PDF made small.
const SIDE: u32 = 2200;
const SMALL_SIDE: u32 = 1600;

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a PDF order")
}

const PDF: &str = r"(?:(?:this|that|the|my|the selected|the open|das|dieses|diesem|dem|mein|meinem|die|diese|dieser|der) pdf(?:[ -]?(?:file|document|datei|dokument))?)";
const THINGS: &str = r"(?:(?:all )?(?:(?:this|that|these|those|the|my|both|the selected) )?(?:\w+ )?(?:pictures?|images?|photos?|pics|screenshots?|scans?|files?|documents?|pdfs?(?: files)?)|these|this|them|it)";
const DINGE: &str = r"(?:(?:alle[ns]? )?(?:(?:das|die|den|dem|diese[mnrs]?|meine[mnr]?|beiden?) )?(?:\w+ )?(?:bild(?:er|ern)?|fotos?|screenshots?|scans?|dateien|dokumenten?|pdfs?(?:[ -]?dateien)?)|diesen?|das|es|sie|allem)";
/// "Pages 2 to 5", "the first three pages", "page 4".
const PAGES: &str = r"(?:only |just |nur |out )?(?:the |die )?(?:(?P<end>first|last|erste[n]?|letzte[n]?)(?: (?P<n>\w+))? (?:pages?|seiten?)|(?:pages?|seiten?) (?P<p>[\w, –-]+?))";
const CALLED: &str = r"(?: (?:called|named|and call it|namens|mit dem namen) (?P<name>.+))?";

static JOIN: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        r"^(?:make|create|build|give me) (?:me )?(?:a|one|a single) pdf (?:file )?(?:of|from|out of|with) {THINGS}{CALLED}$|^(?:turn|convert|change|make|put|combine|merge|join|bind|save|export) {THINGS} (?:in|into|to|as) (?:a |one |a single |the same )?(?:single )?pdf(?: file)?{c2}$|^(?:merge|combine|join|bind|put) {THINGS}(?: together)?(?: (?:in|into|to) (?:a|one)(?: single)?(?: (?:file|document))?)?{c3}$|^(?:mach|mache|erstelle?) (?:mir )?(?:aus {DINGE} (?:ein|eine|eins|einen|eine einzige)(?: einziges)?(?: pdf(?:-?datei)?)?|ein pdf (?:aus|von|mit) {DINGE})$|^(?:wandle?|konvertiere?|speichere?|binde?) {DINGE} (?:in|als|zu) (?:ein |eine |einem )?pdf(?:-?datei)?(?: um| zusammen)?$|^(?:füge?|lege?|verbinde?|vereine?|kombiniere?) {DINGE}(?: zusammen)?(?: (?:zu|in) (?:einem|einer|ein|eine)(?: (?:pdf|datei))?)?(?: zusammen)?$",
        c2 = CALLED.replace("?P<name>", "?P<name2>"),
        c3 = CALLED.replace("?P<name>", "?P<name3>")
    ))
});
static TAKE: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        r"^(?P<verb>take|get|extract|pull|cut|save|copy|keep|export|give me|show me|delete|remove|drop|throw out|leave out|nimm|hole?|speichere?|extrahiere?|kopiere?|ziehe?|lösche?|entferne?) {PAGES} (?:out )?(?:of|from|in|out of|aus|von|in) {PDF}(?: (?:out|heraus|raus))?(?: (?:as|into|to|in|als) (?:a |an |its |their |eine |ein )?(?:own |new |separate |extra |eigene[ns]? |neue[ns]? )?(?:file|pdf|one|datei))?$"
    ))
});
static SPLIT: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^(?:split|teile?|zerlege?|trenne?) {PDF}(?: (?:up|auf))?(?: (?:into|in|to) (?:its |single |separate |einzelne |die einzelnen )*(?:pages|files|seiten|dateien))?(?: auf)?$")));
static SMALLER: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(r"^(?:make|get) {PDF} (?:a (?:bit|little) |much )?smaller$|^(?:compress|shrink|reduce|optimi[sz]e) (?:the (?:file )?size of )?{PDF}(?: size)?(?: (?:for|to|so) .+)?$|^mache? {PDF} (?:etwas |viel )?kleiner$|^(?:komprimiere?|verkleinere?|schrumpfe?) {PDF}$"))
});
static TEXT: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(r"^(?:save|export|extract|get|copy|speichere?|hole?) (?:the |den )?text (?:of|from|in|out of|von|aus) {PDF}(?: (?:to|into|in|as) a (?:text )?file)?$|^(?:convert|turn|change|save|export|make) {PDF} (?:in|into|to|as) (?:a )?(?:plain )?text(?: ?file)?$|^(?:mache?|wandle?|konvertiere?) (?:aus )?{PDF} (?:in |zu )?(?:eine[nr]? )?text(?: ?-?datei)?(?: um)?$"))
});
static COUNT: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^how many pages (?:does|has|are (?:there )?in|do i have in) {PDF}(?: (?:have|got|has))?$|^how long is {PDF}$|^count the pages (?:of|in) {PDF}$|^wie ?viele? seiten hat {PDF}$|^wie lang ist {PDF}$")));
static TURN: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        r"^(?:rotate|turn) (?:page (?P<p>\w+) (?:of|in) )?{PDF}(?: (?:by )?(?P<deg>\d+) ?(?:degrees|°))?(?: (?:to the )?(?P<way>left|right|around|round|upside down|over|clockwise|counterclockwise))?$|^drehe? (?:(?:die )?seite (?P<p2>\w+) (?:von|in|aus) )?{PDF}(?: (?:um )?(?P<deg2>\d+) ?(?:grad|°))?(?: (?:nach )?(?P<way2>links|rechts|um))?$"
    ))
});

/// "2 to 5", "2-5", "1, 3 and 5", "two": as "2-5", "1,3,5".
fn page_list(said: &str) -> Option<String> {
    let mut list = String::new();
    for word in said.replace(',', " ").replace(['–', '-'], " to ").split_whitespace() {
        match word {
            "and" | "und" | "page" | "pages" | "seite" | "seiten" => {}
            "to" | "bis" | "through" | "till" | "until" if !list.is_empty() => list.push('-'),
            number => {
                let page = number.parse().ok().or_else(|| crate::reminders::number(number).map(|n| n as u32)).filter(|n| (1..=9999).contains(n))?;
                if !list.is_empty() && !list.ends_with('-') {
                    list.push(',');
                }
                list.push_str(&page.to_string());
            }
        }
    }
    (!list.is_empty() && !list.ends_with('-')).then_some(list)
}

pub fn command(s: &str, original: &str) -> Option<Value> {
    let does = |what: &str| json!({ "action": "pdf", "do": what });
    if let Some(c) = JOIN.captures(s).filter(|_| s.contains("pdf")) {
        let mut args = does("join");
        if let Some(name) = c.name("name").or(c.name("name2")).or(c.name("name3")) {
            args["name"] = json!(crate::ways::as_said(original, name.as_str()));
        }
        return Some(args);
    }
    if let Some(c) = TAKE.captures(s) {
        let gone = ["delete", "remove", "drop", "throw out", "leave out"].contains(&&c["verb"]) || c["verb"].starts_with("lösch") || c["verb"].starts_with("entfern");
        let mut args = does(if gone { "without" } else { "pages" });
        args["pages"] = match (c.name("end"), c.name("p")) {
            (Some(end), _) => {
                let n = c.name("n").map_or(Some("1".to_string()), |n| page_list(n.as_str()))?;
                json!(format!("{} {n}", if end.as_str().starts_with(['f', 'e']) { "first" } else { "last" }))
            }
            (_, Some(pages)) => json!(page_list(pages.as_str())?),
            _ => return None,
        };
        return Some(args);
    }
    if let Some(c) = TURN.captures(s) {
        let way = c.name("way").or(c.name("way2")).map_or("right", |way| way.as_str());
        let by: i64 = c.name("deg").or(c.name("deg2")).map_or(Some(if matches!(way, "around" | "round" | "upside down" | "over" | "um") { 180 } else { 90 }), |deg| deg.as_str().parse().ok())?;
        let mut args = does("turn");
        args["by"] = json!(if matches!(way, "left" | "links" | "counterclockwise") { 360 - by % 360 } else { by % 360 });
        if let Some(page) = c.name("p").or(c.name("p2")) {
            args["pages"] = json!(page_list(page.as_str())?);
        }
        return (by % 90 == 0).then_some(args);
    }
    [(&SPLIT, "split"), (&SMALLER, "smaller"), (&TEXT, "text"), (&COUNT, "count")].iter().find(|(order, _)| order.is_match(s)).map(|(_, what)| does(what))
}

/// The pages `said` ("2-5,7", "first 3") means in a document of `count`.
fn chosen(said: &str, count: u32) -> Result<Vec<u32>, String> {
    let number = |n: &str| n.parse::<u32>().map_err(|_| format!("I can't read \"{said}\" as pages, Sir."));
    let pages: Vec<u32> = if let Some(n) = said.strip_prefix("first ") {
        (1..=number(n)?.min(count)).collect()
    } else if let Some(n) = said.strip_prefix("last ") {
        (count.saturating_sub(number(n)?) + 1..=count).collect()
    } else {
        let mut pages = Vec::new();
        for part in said.split(',') {
            let (from, until) = part.split_once('-').unwrap_or((part, part));
            pages.extend(number(from)?..=number(until)?.min(9999));
        }
        pages
    };
    match pages.iter().find(|page| **page > count || **page == 0) {
        Some(_) => Err(format!("It has only {}, Sir.", many(count))),
        None if pages.is_empty() => Err(format!("I can't read \"{said}\" as pages, Sir.")),
        None => Ok(pages),
    }
}

fn many(pages: u32) -> String {
    if pages == 1 { "one page".into() } else { format!("{pages} pages") }
}

// ------------------------------------------------------------------------- the files ----

fn is_pdf(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
}

fn is_picture(path: &Path) -> bool {
    path.extension().is_some_and(|e| PICTURES.contains(&e.to_string_lossy().to_lowercase().as_str()))
}

fn load(path: &Path) -> Result<Document, String> {
    let name = name_of(path);
    // (A PDF the reader cannot take apart is one that can't be read, not a crash.)
    let doc = std::panic::catch_unwind(|| Document::load(path)).map_err(|_| format!("I can't read {name}, Sir."))?.map_err(|e| format!("I can't read {name}, Sir: {e}"))?;
    if doc.is_encrypted() {
        return Err(format!("{name} is locked with a password, Sir."));
    }
    Ok(doc)
}

fn jpeg(img: &image::DynamicImage, quality: u8) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    img.write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality)).map_err(|e| e.to_string())?;
    Ok(out)
}

fn numbers(of: &[f32]) -> Object {
    Object::Array(of.iter().map(|n| Object::Real(*n)).collect())
}

/// A picture as a document of one page: A4 the way the picture lies, the picture as large as fits.
fn picture_page(path: &Path) -> Result<Document, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("I can't read {}, Sir: {e}", name_of(path)))?;
    let img = crate::image_viewer::load_upright(&bytes).ok_or_else(|| format!("I can't read {} as a picture, Sir.", name_of(path)))?;
    let img = if img.width().max(img.height()) > SIDE { img.resize(SIDE, SIDE, image::imageops::FilterType::Triangle) } else { img };
    // (See-through parts are the paper's white.)
    let mut paper = image::RgbaImage::from_pixel(img.width(), img.height(), image::Rgba([255; 4]));
    image::imageops::overlay(&mut paper, &img.to_rgba8(), 0, 0);
    let (w, h) = paper.dimensions();
    let picture = jpeg(&image::DynamicImage::ImageRgb8(image::DynamicImage::ImageRgba8(paper).to_rgb8()), 85)?;
    let mut doc = Document::with_version("1.5");
    let entry = |pairs: Vec<(&str, Object)>| Dictionary::from_iter(pairs);
    let name = |name: &str| Object::Name(name.into());
    let looks = entry(vec![("Type", name("XObject")), ("Subtype", name("Image")), ("Width", i64::from(w).into()), ("Height", i64::from(h).into()), ("ColorSpace", name("DeviceRGB")), ("BitsPerComponent", 8.into()), ("Filter", name("DCTDecode"))]);
    let picture = doc.add_object(Stream::new(looks, picture).with_compression(false));
    let (wide, high) = if w > h { (842.0, 595.0) } else { (595.0f32, 842.0f32) };
    let scale = (wide / w as f32).min(high / h as f32);
    let (pw, ph) = (w as f32 * scale, h as f32 * scale);
    let drawn = format!("q {pw:.2} 0 0 {ph:.2} {:.2} {:.2} cm /P Do Q", (wide - pw) / 2.0, (high - ph) / 2.0);
    let drawn = doc.add_object(Stream::new(Dictionary::new(), drawn.into_bytes()));
    let uses = entry(vec![("XObject", entry(vec![("P", picture.into())]).into())]);
    let page = doc.add_object(entry(vec![("Type", name("Page")), ("MediaBox", numbers(&[0.0, 0.0, wide, high])), ("Resources", uses.into()), ("Contents", drawn.into())]));
    root(&mut doc, vec![page]);
    Ok(doc)
}

/// The document's pages are these, under one node of its own.
fn root(doc: &mut Document, pages: Vec<ObjectId>) {
    let above = doc.new_object_id();
    for id in &pages {
        if let Ok(page) = doc.get_object_mut(*id).and_then(Object::as_dict_mut) {
            page.set("Parent", above);
        }
    }
    let count = pages.len() as i64;
    let node = Dictionary::from_iter(vec![("Type", Object::Name("Pages".into())), ("Count", count.into()), ("Kids", Object::Array(pages.into_iter().map(Object::Reference).collect()))]);
    doc.objects.insert(above, node.into());
    let catalog = doc.add_object(Dictionary::from_iter(vec![("Type", Object::Name("Catalog".into())), ("Pages", above.into())]));
    doc.trailer.set("Root", catalog);
}

/// What a page has from the nodes above it (its size, its fonts, the way it lies) becomes its own.
fn stands_alone(doc: &mut Document, page: ObjectId) {
    let mut own = Dictionary::new();
    let mut node = Some(page);
    for _ in 0..32 {
        let Some(dict) = node.and_then(|id| doc.get_object(id).ok()).and_then(|o| o.as_dict().ok()) else { break };
        for key in ["Resources", "MediaBox", "CropBox", "Rotate"] {
            if let (Ok(value), false) = (dict.get(key.as_bytes()), own.has(key.as_bytes())) {
                own.set(key, value.clone());
            }
        }
        node = dict.get(b"Parent").and_then(Object::as_reference).ok();
    }
    if let Ok(page) = doc.get_object_mut(page).and_then(Object::as_dict_mut) {
        for (key, value) in own.iter() {
            page.set(key.clone(), value.clone());
        }
    }
}

/// One document of these, each with the pages chosen (all where none are).
fn bound(parts: Vec<(Document, Option<Vec<u32>>)>) -> Document {
    let mut whole = Document::with_version("1.7");
    let mut pages = Vec::new();
    for (mut doc, chosen) in parts {
        doc.renumber_objects_with(whole.max_id + 1);
        let all = doc.get_pages();
        let picked: Vec<ObjectId> = match chosen {
            Some(numbers) => numbers.iter().filter_map(|n| all.get(n).copied()).collect(),
            None => all.values().copied().collect(),
        };
        for page in &picked {
            stands_alone(&mut doc, *page);
        }
        pages.extend(picked);
        whole.max_id = doc.max_id;
        whole.objects.extend(doc.objects);
    }
    root(&mut whole, pages);
    whole.prune_objects();
    whole
}

/// How many colours a picture of the document has a dot (one or three); None for what stays.
fn colours(doc: &Document, space: &Object) -> Option<usize> {
    match doc.dereference(space).ok()?.1 {
        Object::Name(name) if name == b"DeviceRGB" => Some(3),
        Object::Name(name) if name == b"DeviceGray" => Some(1),
        Object::Array(parts) => match (parts.first()?.as_name().ok()?, parts.get(1)) {
            (b"CalRGB", _) => Some(3),
            (b"CalGray", _) => Some(1),
            (b"ICCBased", Some(profile)) => doc.dereference(profile).ok()?.1.as_stream().ok()?.dict.get(b"N").and_then(Object::as_i64).ok().and_then(|n| [1, 3].contains(&n).then_some(n as usize)),
            _ => None,
        },
        _ => None,
    }
}

/// Its pictures no larger than a screen shows them.
fn make_small(doc: &mut Document) {
    let ids: Vec<ObjectId> = doc.objects.iter().filter(|(_, o)| o.as_stream().is_ok_and(|s| s.dict.get(b"Subtype").and_then(Object::as_name).is_ok_and(|n| n == b"Image"))).map(|(id, _)| *id).collect();
    for id in ids {
        let Some((jpeg, w, h, three)) = smaller_picture(doc, id) else { continue };
        let Ok(stream) = doc.get_object_mut(id).and_then(Object::as_stream_mut) else { continue };
        for (key, value) in [("Width", i64::from(w).into()), ("Height", i64::from(h).into()), ("BitsPerComponent", 8.into()), ("ColorSpace", Object::Name(if three { "DeviceRGB" } else { "DeviceGray" }.into())), ("Filter", Object::Name("DCTDecode".into()))] {
            stream.dict.set(key, value);
        }
        stream.dict.remove(b"DecodeParms");
        stream.set_content(jpeg);
        stream.allows_compression = false;
    }
    doc.compress();
}

fn smaller_picture(doc: &Document, id: ObjectId) -> Option<(Vec<u8>, u32, u32, bool)> {
    let stream = doc.get_object(id).ok()?.as_stream().ok()?;
    let dict = &stream.dict;
    let number = |key: &[u8]| dict.get(key).and_then(Object::as_i64).ok().and_then(|n| u32::try_from(n).ok());
    if stream.content.len() < 40_000 || dict.has(b"Decode") || dict.has(b"ImageMask") || number(b"BitsPerComponent") != Some(8) {
        return None;
    }
    let of = colours(doc, dict.get(b"ColorSpace").ok()?)?;
    let filter = match dict.get(b"Filter").ok()? {
        Object::Array(filters) if filters.len() == 1 => filters[0].as_name().ok()?,
        filter => filter.as_name().ok()?,
    };
    let img = match filter {
        b"DCTDecode" => image::load_from_memory_with_format(&stream.content, image::ImageFormat::Jpeg).ok()?,
        b"FlateDecode" => {
            let (w, h, dots) = (number(b"Width")?, number(b"Height")?, stream.decompressed_content().ok()?);
            if of == 3 { image::RgbImage::from_raw(w, h, dots).map(image::DynamicImage::ImageRgb8)? } else { image::GrayImage::from_raw(w, h, dots).map(image::DynamicImage::ImageLuma8)? }
        }
        _ => return None,
    };
    let img = if img.width().max(img.height()) > SMALL_SIDE { img.resize(SMALL_SIDE, SMALL_SIDE, image::imageops::FilterType::CatmullRom) } else { img };
    let img = if of == 3 { image::DynamicImage::ImageRgb8(img.to_rgb8()) } else { image::DynamicImage::ImageLuma8(img.to_luma8()) };
    let small = jpeg(&img, 70).ok()?;
    (small.len() * 5 < stream.content.len() * 4).then(|| (small, img.width(), img.height(), of == 3))
}

fn save(doc: &mut Document, out: &Path) -> Result<(), String> {
    doc.save(out).map(|_| ()).map_err(|e| format!("I couldn't save {}, Sir: {e}", name_of(out)))
}

// ------------------------------------------------------------------------- his orders ----

/// The PDF open in front, by its window's title: one he opened lately.
fn open_in_front(title: &str) -> Option<PathBuf> {
    let title = title.to_lowercase();
    crate::kit_files::opened_lately().into_iter().filter(|path| is_pdf(path)).find(|path| title.contains(&name_of(path).to_lowercase()))
}

/// What the order is about: what is selected, else the PDF open in front.
async fn these(ctx: &ToolContext) -> Result<Vec<PathBuf>, String> {
    let front = ctx.focus.foreground().map(|window| window.title).unwrap_or_default();
    if let Some(open) = tokio::task::spawn_blocking(move || open_in_front(&front)).await.ok().flatten() {
        return Ok(vec![open]);
    }
    let (_, items) = crate::kit_files::selection(ctx).await?;
    Ok(items)
}

pub async fn run(ctx: &ToolContext, args: &Value) -> Result<String, String> {
    let what = args["do"].as_str().unwrap_or("").to_string();
    let chosen = these(ctx).await?;
    let some = !chosen.is_empty();
    let files: Vec<PathBuf> = chosen.into_iter().filter(|path| is_pdf(path) || what == "join" && is_picture(path)).collect();
    if files.is_empty() && some && what == "join" {
        return Err("I can make a PDF of pictures and PDFs only, Sir.".into());
    }
    if files.is_empty() {
        return Err(if what == "join" { "Select the pictures or PDFs first, Sir." } else { "Select the PDF first, Sir." }.into());
    }
    if tied() && what != "count" {
        return Ok(not_in_a_test(&format!("Would do \"{what}\" with {} file(s)", files.len())));
    }
    let args = args.clone();
    tokio::task::spawn_blocking(move || work(&files, &what, &args)).await.map_err(|e| e.to_string())?
}

/// The order carried out on `files`: what he reads and hears.
fn work(files: &[PathBuf], what: &str, args: &Value) -> Result<String, String> {
    let first = &files[0];
    let stem = first.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let beside = |name: String| unique(first.with_file_name(format!("{name}.pdf")));
    let made = |out: &Path, line: String| Ok(say(out.display().to_string(), line));
    if what == "join" {
        if files.len() == 1 && is_pdf(first) {
            return Err("That is one PDF already, Sir: select more than one.".into());
        }
        let parts = files.iter().map(|path| if is_pdf(path) { load(path) } else { picture_page(path) }.map(|doc| (doc, None))).collect::<Result<Vec<_>, _>>()?;
        let mut whole = bound(parts);
        let named = args["name"].as_str().map(|name| name.trim().trim_end_matches(".pdf").replace(['/', '\\'], "-")).filter(|name| !name.is_empty());
        let out = beside(named.unwrap_or(if is_pdf(first) { format!("{stem} (joined)") } else { stem }));
        whole.compress();
        save(&mut whole, &out)?;
        return made(&out, format!("One PDF of {}, Sir: {}.", many(whole.get_pages().len() as u32), name_of(&out)));
    }
    let mut doc = load(first)?;
    let count = doc.get_pages().len() as u32;
    let pages = |all: bool| match args["pages"].as_str() {
        Some(said) => chosen(said, count),
        None if all => Ok((1..=count).collect()),
        None => Err("Which pages, Sir?".to_string()),
    };
    match what {
        "count" => Ok(say(format!("{}: {}", name_of(first), many(count)), format!("It has {}, Sir.", many(count)))),
        "pages" | "without" => {
            let picked = pages(false)?;
            let kept: Vec<u32> = if what == "pages" { picked.clone() } else { (1..=count).filter(|page| !picked.contains(page)).collect() };
            if kept.is_empty() {
                return Err("Then nothing would be left of it, Sir.".into());
            }
            let said = match (picked.first(), picked.last()) {
                (Some(a), Some(b)) if a == b => format!("page {a}"),
                (Some(a), Some(b)) if picked.len() as u32 == b.saturating_sub(*a) + 1 => format!("pages {a}-{b}"),
                _ => format!("pages {}", picked.iter().map(u32::to_string).collect::<Vec<_>>().join(", ")),
            };
            let out = beside(format!("{stem} {}{said}", if what == "pages" { "" } else { "without " }));
            save(&mut bound(vec![(doc, Some(kept))]), &out)?;
            made(&out, format!("Done, Sir: {}.", name_of(&out)))
        }
        "split" => {
            if !(2..=300).contains(&count) {
                return Err(if count < 2 { "It has only one page, Sir.".into() } else { format!("It has {}, Sir: that is too many files.", many(count)) });
            }
            let folder = unique(first.with_file_name(format!("{stem} pages")));
            std::fs::create_dir(&folder).map_err(|e| format!("I couldn't make the folder, Sir: {e}"))?;
            for page in 1..=count {
                save(&mut bound(vec![(doc.clone(), Some(vec![page]))]), &folder.join(format!("{stem} page {page:0width$}.pdf", width = count.to_string().len())))?;
            }
            made(&folder, format!("{count} files, one for each page, Sir, in the folder {}.", name_of(&folder)))
        }
        "smaller" => {
            let before = std::fs::metadata(first).map_or(0, |m| m.len());
            make_small(&mut doc);
            let out = beside(format!("{stem} (small)"));
            save(&mut doc, &out)?;
            let after = std::fs::metadata(&out).map_or(0, |m| m.len());
            if after * 20 > before * 19 {
                let _ = std::fs::remove_file(&out);
                return Ok(say(format!("{} stays as it is", name_of(first)), "It is as small as I can make it, Sir."));
            }
            made(&out, format!("Saved {}, Sir: {} instead of {}.", name_of(&out), crate::disk_map::spoken_size(after), crate::disk_map::spoken_size(before)))
        }
        "text" => {
            let text = crate::docs::pages(first)?.iter().map(|page| page.trim()).filter(|page| !page.is_empty()).collect::<Vec<_>>().join("\n\n");
            if text.is_empty() {
                return Err("It holds pictures only, Sir, and no text.".into());
            }
            let out = unique(first.with_extension("txt"));
            std::fs::write(&out, text).map_err(|e| format!("I couldn't save the text, Sir: {e}"))?;
            made(&out, format!("Its text is in {}, Sir.", name_of(&out)))
        }
        "turn" => {
            let by = args["by"].as_i64().unwrap_or(90);
            let ids = doc.get_pages();
            for page in pages(true)? {
                let Some(id) = ids.get(&page).copied() else { continue };
                stands_alone(&mut doc, id);
                if let Ok(page) = doc.get_object_mut(id).and_then(Object::as_dict_mut) {
                    let lies = page.get(b"Rotate").and_then(Object::as_i64).unwrap_or(0);
                    page.set("Rotate", (lies + by).rem_euclid(360));
                }
            }
            let out = beside(format!("{stem} (turned)"));
            save(&mut doc, &out)?;
            made(&out, format!("Turned, Sir: {}.", name_of(&out)))
        }
        other => Err(format!("I know no such thing to do with a PDF as '{other}'.")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(said: &str) -> Option<Value> {
        crate::kit_files::command(&crate::intents::normalize_phrase(said), said)
    }

    #[test]
    fn orders_for_pdfs_are_read() {
        let one = |what: &str| Some(json!({ "action": "pdf", "do": what }));
        for said in ["Make a PDF of these pictures", "Turn these photos into a PDF", "Merge these PDFs", "Combine these two PDFs into one", "Put these PDFs together", "Convert this picture to a PDF", "Save these images as a PDF", "Make one PDF out of these files", "Mach aus diesen Bildern ein PDF", "Füge diese PDFs zusammen", "Wandle das Bild in ein PDF um", "Mach ein PDF aus den Fotos"] {
            assert_eq!(order(said), one("join"), "{said}");
        }
        for said in ["Make a PDF of these pictures called Homework Maths", "Combine these two PDFs into one called Homework Maths", "Turn these photos into a PDF called Homework Maths"] {
            assert_eq!(order(said), Some(json!({ "action": "pdf", "do": "join", "name": "Homework Maths" })), "{said}");
        }
        for (said, what) in [("Make this PDF smaller", "smaller"), ("Compress this PDF", "smaller"), ("Mach das PDF kleiner", "smaller"), ("Split this PDF into single pages", "split"), ("Teile das PDF in einzelne Seiten", "split"), ("Convert this PDF to text", "text"), ("Save the text of this PDF", "text"), ("How many pages does this PDF have?", "count"), ("Wie viele Seiten hat das PDF?", "count")] {
            assert_eq!(order(said), one(what), "{said}");
        }
        for (said, what, pages) in [
            ("Take pages 2 to 5 out of this PDF", "pages", "2-5"), ("Extract page 3 from this PDF", "pages", "3"), ("Save pages 1, 3 and 5 of this PDF", "pages", "1,3,5"), ("Take the first three pages out of this PDF", "pages", "first 3"),
            ("Extract pages 2-4 from this PDF", "pages", "2-4"), ("Delete the last page of this PDF", "without", "last 1"), ("Remove page 2 from this PDF", "without", "2"), ("Lösch Seite 2 aus dem PDF", "without", "2"), ("Nimm die Seiten 2 bis 5 aus dem PDF", "pages", "2-5"),
        ] {
            assert_eq!(order(said), Some(json!({ "action": "pdf", "do": what, "pages": pages })), "{said}");
        }
        assert_eq!(order("Rotate this PDF"), Some(json!({ "action": "pdf", "do": "turn", "by": 90 })));
        assert_eq!(order("Turn page 2 of this PDF upside down"), Some(json!({ "action": "pdf", "do": "turn", "by": 180, "pages": "2" })));
        assert_eq!(order("Dreh das PDF nach links"), Some(json!({ "action": "pdf", "do": "turn", "by": 270 })));
        for said in ["Summarize this PDF", "Open the PDF", "Find the PDF about history", "Put these pictures together", "Print this PDF"] {
            assert!(order(said).is_none_or(|args| args["action"] != "pdf"), "{said}");
        }
    }

    /// Two pictures become a PDF, which is joined, taken apart, turned and made small.
    #[test]
    fn pictures_become_a_pdf_that_is_joined_and_taken_apart() {
        let dir = std::env::temp_dir().join(format!("jai-pdf-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // (Grain, as a photo has it: a plain colour weighs nothing.)
        let mut seed = 7u32;
        let mut photo = |w: u32, h: u32| image::RgbImage::from_fn(w, h, |x, y| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            image::Rgb([(x / 8) as u8 ^ (seed >> 27) as u8, (y / 8) as u8 ^ (seed >> 28) as u8, 90 + (seed >> 28) as u8])
        });
        let (tall, wide) = (dir.join("sheet 1.jpg"), dir.join("sheet 2.png"));
        photo(1500, 2400).save(&tall).unwrap();
        photo(900, 500).save(&wide).unwrap();
        let shown = |answer: Result<String, String>| PathBuf::from(answer.unwrap().lines().next().unwrap());
        let does = |files: &[PathBuf], what: &str, args: Value| work(files, what, &args);
        let both = shown(does(&[tall.clone(), wide.clone()], "join", json!({ "name": "Homework" })));
        assert_eq!(name_of(&both), "Homework.pdf");
        let sizes = |path: &Path| {
            let doc = load(path).unwrap();
            doc.get_pages().values().map(|id| {
                let page = doc.get_dictionary(*id).unwrap();
                let size = page.get(b"MediaBox").unwrap().as_array().unwrap()[2..].iter().map(|n| n.as_float().unwrap() as i32).collect::<Vec<_>>();
                (size[0], size[1], page.get(b"Rotate").and_then(Object::as_i64).unwrap_or(0))
            }).collect::<Vec<_>>()
        };
        assert_eq!(sizes(&both), [(595, 842, 0), (842, 595, 0)]);
        assert!(does(&[both.clone()], "join", json!({})).is_err(), "one PDF alone is one already");
        let four = shown(does(&[both.clone(), both.clone()], "join", json!({})));
        assert_eq!(sizes(&four).len(), 4);
        assert!(does(&[four.clone()], "count", json!({})).unwrap().contains("4 pages"));
        let part = shown(does(&[four.clone()], "pages", json!({ "pages": "2-3" })));
        assert_eq!((name_of(&part).as_str(), sizes(&part)), ("Homework (joined) pages 2-3.pdf", vec![(842, 595, 0), (595, 842, 0)]));
        let rest = shown(does(&[four.clone()], "without", json!({ "pages": "last 3" })));
        assert_eq!(sizes(&rest), [(595, 842, 0)]);
        assert!(std::fs::metadata(&rest).unwrap().len() < std::fs::metadata(&four).unwrap().len(), "what is not in it is not kept");
        assert_eq!(does(&[both.clone()], "pages", json!({ "pages": "7" })).unwrap_err(), "It has only 2 pages, Sir.");
        assert!(does(&[both.clone()], "without", json!({ "pages": "1-2" })).is_err());
        let turned = shown(does(&[both.clone()], "turn", json!({ "by": 270, "pages": "2" })));
        assert_eq!(sizes(&turned), [(595, 842, 0), (842, 595, 270)]);
        let folder = shown(does(&[four.clone()], "split", json!({})));
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 4);
        let small = shown(does(&[both.clone()], "smaller", json!({})));
        assert!(std::fs::metadata(&small).unwrap().len() * 3 < std::fs::metadata(&both).unwrap().len() * 2);
        assert_eq!(sizes(&small).len(), 2);
        assert!(does(&[small.clone()], "smaller", json!({})).unwrap().contains("as small as"));
        assert!(does(&[both], "text", json!({})).is_err(), "a photo holds no text");
        // (JAI_KEEP=1: to be looked at with another reader.)
        if std::env::var_os("JAI_KEEP").is_none() {
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}
