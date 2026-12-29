//! The game's textures and the players' skins, as J.A.I. finds them on the PC.
//!
//! The textures come from Sir's own installed Minecraft (any launcher): `ensure` copies the
//! pictures out of the newest client jar into J.A.I.'s own folder once, `load_pack` stacks them
//! into the layers the renderer uploads. Skins come from `dir/skins` or from Mojang's servers.

use crate::mc_world::{Biome, Textures};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::UNIX_EPOCH;

/// J.A.I.'s own folder for the game's pictures (inside his working directory).
pub const DIR: &str = "minecraft";

const TEXTURES: &str = "assets/minecraft/textures";
const STONE: &str = "assets/minecraft/textures/block/stone.png";

// ------------------------------------------------------------------------------- finding ----

/// Where jars live: a folder and how its jars are laid out.
enum Shape {
    /// `folder/<version>/<version>.jar`
    Versions,
    /// `folder/<version>.jar`
    Flat,
    /// `folder/libraries/com/mojang/minecraft/<version>/minecraft-<version>-client.jar`
    Prism,
}

fn roots() -> Vec<(PathBuf, Shape)> {
    let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    // (A client jar dropped into J.A.I.'s own folder for the game's pictures counts as installed.)
    let mut r = vec![(PathBuf::from(DIR), Shape::Flat)];
    for h in [env("HOME"), env("USERPROFILE")].into_iter().flatten() {
        for p in [".minecraft", ".var/app/com.mojang.Minecraft/.minecraft", "Library/Application Support/minecraft"] {
            r.push((h.join(p).join("versions"), Shape::Versions));
        }
        for p in ["curseforge/minecraft", "CurseForge/Minecraft"] {
            let base=h.join(p);
            r.push((base.join("Install/versions"), Shape::Versions));
            instances(&mut r, &base.join("Instances"));
        }
        for p in [".local/share", ".var/app/org.prismlauncher.PrismLauncher/data",
                  ".var/app/com.modrinth.ModrinthApp/data", "Library/Application Support"] {
            launchers(&mut r, &h.join(p));
        }
    }
    for a in ["XDG_DATA_HOME", "APPDATA", "LOCALAPPDATA"].into_iter().filter_map(env) {
        r.push((a.join(".minecraft/versions"), Shape::Versions));
        launchers(&mut r, &a);
    }
    r
}

fn launchers(roots: &mut Vec<(PathBuf, Shape)>, base: &Path) {
    for name in ["ModrinthApp", "com.modrinth.theseus"] {
        let app = base.join(name);
        roots.push((app.join("meta/versions"), Shape::Versions));
        instances(roots, &app.join("profiles"));
    }
    roots.push((base.join("LabyMod/versions"), Shape::Flat));
    for name in ["PrismLauncher", "multimc", "PolyMC"] {
        let app = base.join(name);
        instances(roots, &app.join("instances"));
        roots.push((app, Shape::Prism));
    }
}

// Inspect only client locations. Mod, shader and resource-pack jars do not qualify.
fn instances(roots: &mut Vec<(PathBuf, Shape)>, base: &Path) {
    for instance in list(base) {
        for sub in ["versions", ".minecraft/versions", "minecraft/versions"] {
            let dir = instance.join(sub);
            if dir.is_dir() { roots.push((dir, Shape::Versions)); }
        }
    }
}

/// The entries of a folder, sorted; empty when it is not there.
fn list(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(dir).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    v.sort();
    v
}

fn is_jar(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("jar"))
}

/// The numbers in a jar's file name, so `26.3-0.20.1` is `[26, 3, 0, 20, 1]`. (None for a weekly
/// snapshot: the 24 of `24w14a` is a year, and 1.21.8 is newer.)
fn version_key(stem: &str) -> Vec<u32> {
    if stem.starts_with(|c: char| c.is_ascii_digit()) && stem.as_bytes().get(2) == Some(&b'w') {
        return Vec::new();
    }
    stem.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok()).collect()
}

/// Every installed Minecraft client jar, newest version first (then the most recently changed).
pub fn jars() -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = Vec::new();
    for (base, shape) in roots() {
        match shape {
            Shape::Versions => list(&base).iter().for_each(|d| all.extend(list(d).into_iter().filter(|p| is_jar(p)))),
            Shape::Flat => all.extend(list(&base).into_iter().filter(|p| is_jar(p))),
            Shape::Prism => {
                let libs = base.join("libraries/com/mojang/minecraft");
                list(&libs).iter().for_each(|d| all.extend(list(d).into_iter().filter(|p| is_jar(p) && p.file_name().is_some_and(|n| n.to_string_lossy().ends_with("-client.jar")))));
            }
        }
    }
    all.sort();
    all.dedup();
    let mut keyed: Vec<(Vec<u32>, u64, PathBuf)> = all
        .into_iter()
        .filter(|p| Zip::open(p).is_ok_and(|z| z.has(STONE)))
        .map(|p| (version_key(&p.file_stem().unwrap_or_default().to_string_lossy()), stamp(&p).1, p))
        .collect();
    keyed.sort_by(|a, b| (&b.0, b.1).cmp(&(&a.0, a.1)));
    keyed.into_iter().map(|k| k.2).collect()
}

/// A file's size and its modification time in seconds.
fn stamp(p: &Path) -> (u64, u64) {
    fs::metadata(p).map_or((0, 0), |m| (m.len(), m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs())))
}

// ---------------------------------------------------------------------------------- zip ----

struct Entry {
    method: u16,
    csize: u64,
    offset: u64,
}

/// A zip (a jar) opened for reading: only stored and deflated entries, no zip64.
pub struct Zip {
    file: Mutex<File>,
    entries: HashMap<String, Entry>,
    order: Vec<String>,
}

fn le16(b: &[u8], at: usize) -> usize {
    u16::from_le_bytes([b[at], b[at + 1]]) as usize
}

fn le32(b: &[u8], at: usize) -> u64 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]) as u64
}

fn bad(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what.to_string())
}

impl Zip {
    /// Opens a zip and reads its table of contents.
    pub fn open(path: &Path) -> io::Result<Zip> {
        let mut file = File::open(path)?;
        let len = file.metadata()?.len();
        let tail_len = len.min(65_557);
        let mut tail = vec![0u8; tail_len as usize];
        file.seek(SeekFrom::Start(len - tail_len))?;
        file.read_exact(&mut tail)?;
        let eocd = (0..tail.len().saturating_sub(21)).rev().find(|&i| tail[i..i + 4] == [0x50, 0x4b, 5, 6]).ok_or_else(|| bad("no zip directory"))?;
        let count = le16(&tail, eocd + 10);
        let (size, at) = (le32(&tail, eocd + 12), le32(&tail, eocd + 16));
        if at + size > len {
            return Err(bad("zip directory out of range"));
        }
        let mut dir = vec![0u8; size as usize];
        file.seek(SeekFrom::Start(at))?;
        file.read_exact(&mut dir)?;
        let (mut entries, mut order, mut p) = (HashMap::new(), Vec::new(), 0usize);
        for _ in 0..count {
            if p + 46 > dir.len() || dir[p..p + 4] != [0x50, 0x4b, 1, 2] {
                return Err(bad("broken zip directory"));
            }
            let (n, x, c) = (le16(&dir, p + 28), le16(&dir, p + 30), le16(&dir, p + 32));
            let name = dir.get(p + 46..p + 46 + n).ok_or_else(|| bad("broken zip directory"))?;
            let name = String::from_utf8_lossy(name).into_owned();
            entries.insert(name.clone(), Entry { method: le16(&dir, p + 10) as u16, csize: le32(&dir, p + 20), offset: le32(&dir, p + 42) });
            order.push(name);
            p += 46 + n + x + c;
        }
        Ok(Zip { file: Mutex::new(file), entries, order })
    }

    /// The names of all entries, in the order of the directory.
    pub fn names(&self) -> &[String] {
        &self.order
    }

    fn has(&self, name: &str) -> bool {
        self.entries.contains_key(name)
    }

    /// The content of one entry, or `None` when it is missing or cannot be unpacked.
    pub fn read(&self, name: &str) -> Option<Vec<u8>> {
        self.read_limited(name, usize::MAX)
    }

    pub fn read_limited(&self, name: &str, limit: usize) -> Option<Vec<u8>> {
        let e = self.entries.get(name)?;
        if e.csize > limit as u64 {
            return None;
        }
        let mut f = self.file.lock().unwrap_or_else(PoisonError::into_inner);
        let mut head = [0u8; 30];
        f.seek(SeekFrom::Start(e.offset)).ok()?;
        f.read_exact(&mut head).ok()?;
        if head[..4] != [0x50, 0x4b, 3, 4] {
            return None;
        }
        f.seek(SeekFrom::Start(e.offset + 30 + (le16(&head, 26) + le16(&head, 28)) as u64)).ok()?;
        let mut data = vec![0u8; e.csize as usize];
        f.read_exact(&mut data).ok()?;
        match e.method {
            0 => Some(data),
            8 => miniz_oxide::inflate::decompress_to_vec_with_limit(&data, limit).ok(),
            _ => None,
        }
    }
}

// ------------------------------------------------------------------------- the local copy ----

/// Where the pictures came from.
#[derive(Clone, Debug)]
pub struct Source {
    /// The jar they were copied from; `None` for a resource folder dropped in by hand.
    pub jar: Option<PathBuf>,
    /// The game's version, as the jar's file name says.
    pub version: String,
}

fn wanted(name: &str) -> bool {
    const SUBS: [&str; 13] = ["block", "item", "particle", "environment", "colormap", "entity/player", "entity/fishing", "entity/fish", "entity/enchantment", "map", "font", "painting", "misc"];
    if name.contains("..") || name.starts_with('/') || name.contains('\\') {
        return false;
    }
    let tex = name.strip_prefix(TEXTURES).and_then(|r| r.strip_prefix('/'));
    let in_textures = tex.is_some_and(|r| SUBS.iter().any(|s| r.starts_with(s) && r[s.len()..].starts_with('/')) && (name.ends_with(".png") || name.ends_with(".png.mcmeta")));
    in_textures || (name.starts_with("assets/minecraft/font/") && name.ends_with(".json"))
}

/// Writes a file through a temporary neighbour so a half-written file is never seen.
fn write_atomic(dest: &Path, data: &[u8]) -> io::Result<()> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut tmp = dest.as_os_str().to_owned();
    tmp.push(".part");
    fs::write(&tmp, data)?;
    fs::rename(&tmp, dest)
}

/// Copies every wanted file of the zip into `dir`, keeping the game's layout; returns how many.
fn extract(zip: &Zip, dir: &Path) -> Result<usize, String> {
    let mut n = 0;
    for name in zip.names().iter().filter(|n| wanted(n)) {
        let data = zip.read(name).ok_or_else(|| format!("Cannot unpack {name} from the game's jar."))?;
        write_atomic(&dir.join(name), &data).map_err(|e| format!("Cannot write {name}: {e}"))?;
        n += 1;
    }
    Ok(n)
}

/// Makes sure `dir` holds the game's pictures: copies them from the newest installed client jar
/// unless `dir/source.json` says that very jar (path, size, time) was copied already.
pub fn ensure(dir: &Path) -> Result<Source, String> {
    let Some(jar) = jars().into_iter().next() else {
        return if dir.join(STONE).is_file() {
            Ok(Source { jar: None, version: String::new() })
        } else {
            Err(format!("I found no Minecraft. Install the game with any launcher, or drop a client .jar or the textures folder into {}.", dir.display()))
        };
    };
    let version = jar.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let (size, modified) = stamp(&jar);
    let want = serde_json::json!({ "jar": jar.to_string_lossy(), "size": size, "modified": modified, "version": version, "atlas": 2 });
    let have: Option<serde_json::Value> = fs::read(dir.join("source.json")).ok().and_then(|b| serde_json::from_slice(&b).ok());
    let same = have.as_ref().is_some_and(|h| ["jar", "size", "modified", "atlas"].iter().all(|k| h[k] == want[k]));
    if !same || !dir.join(STONE).is_file() {
        let zip = Zip::open(&jar).map_err(|e| format!("Cannot read the game's jar {}: {e}", jar.display()))?;
        extract(&zip, dir)?;
        write_atomic(&dir.join("source.json"), want.to_string().as_bytes()).map_err(|e| format!("Cannot write source.json: {e}"))?;
    }
    Ok(Source { jar: Some(jar), version })
}

// --------------------------------------------------------------------------------- pictures ----

/// A picture: straight-alpha RGBA, row by row.
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    /// Width in pixels.
    pub w: u32,
    /// Height in pixels.
    pub h: u32,
    /// Four bytes a pixel.
    pub rgba: Vec<u8>,
}

/// How a strip of frames plays.
#[derive(Clone, Debug, PartialEq)]
pub struct Anim {
    /// Ticks a frame lasts unless it says otherwise.
    pub frametime: u32,
    /// Whether the frames blend into each other.
    pub interpolate: bool,
    /// Frame index and its length in ticks, in playing order.
    pub frames: Vec<(u32, u32)>,
}

pub(crate) fn decode(bytes: &[u8]) -> Option<Image> {
    let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Png).ok()?.into_rgba8();
    Some(Image { w: img.width(), h: img.height(), rgba: img.into_raw() })
}

#[cfg(test)]
fn encode(img: &Image) -> Vec<u8> {
    let mut out = io::Cursor::new(Vec::new());
    let _ = image::write_buffer_with_format(&mut out, &img.rgba, img.w, img.h, image::ColorType::Rgba8, image::ImageFormat::Png);
    out.into_inner()
}

/// Reads a `.mcmeta` text: its animation, with `count` frames in the strip. `None` without one.
pub fn parse_mcmeta(text: &str, count: u32) -> Option<Anim> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    let a = v.get("animation")?;
    let frametime = a.get("frametime").and_then(|t| t.as_u64()).unwrap_or(1).max(1) as u32;
    let frames = match a.get("frames").and_then(|f| f.as_array()) {
        Some(list) => list
            .iter()
            .filter_map(|f| match f.as_u64() {
                Some(i) => Some((i as u32, frametime)),
                None => Some((f.get("index")?.as_u64()? as u32, f.get("time").and_then(|t| t.as_u64()).unwrap_or(frametime as u64).max(1) as u32)),
            })
            .collect(),
        None => (0..count).map(|i| (i, frametime)).collect(),
    };
    Some(Anim { frametime, interpolate: a.get("interpolate").and_then(|i| i.as_bool()).unwrap_or(false), frames })
}

/// A texture under `textures/` (like `block/stone`) with its animation, if it has one.
pub fn texture(dir: &Path, path: &str) -> Option<(Image, Option<Anim>)> {
    if path.contains("..") {
        return None;
    }
    let file = dir.join(TEXTURES).join(format!("{path}.png"));
    let img = decode(&fs::read(&file).ok()?)?;
    let mut meta = file.into_os_string();
    meta.push(".mcmeta");
    let anim = fs::read_to_string(meta).ok().and_then(|t| parse_mcmeta(&t, img.h.checked_div(img.w).unwrap_or(0)));
    Some((img, anim))
}

/// The colour a biome map gives for a temperature and a rainfall, the game's way.
pub fn colormap(dir: &Path, which: &str, temperature: f32, downfall: f32) -> Option<[u8; 3]> {
    let (img, _) = texture(dir, &format!("colormap/{which}"))?;
    if img.w == 0 || img.h == 0 {
        return None;
    }
    let t = temperature.clamp(0.0, 1.0);
    let d = downfall.clamp(0.0, 1.0) * t;
    let x = (((1.0 - t) * 255.0) as u32).min(img.w - 1);
    let y = (((1.0 - d) * 255.0) as u32).min(img.h - 1);
    let i = ((y * img.w + x) * 4) as usize;
    Some([img.rgba[i], img.rgba[i + 1], img.rgba[i + 2]])
}

// ----------------------------------------------------------------------------------- skins ----

/// A player's skin: 64 by 64 pixels, and whether the arms are the slim ones.
#[derive(Clone, Debug)]
pub struct Skin {
    /// 64 x 64 x 4 bytes.
    pub rgba: Vec<u8>,
    /// Arms three pixels wide (Alex) instead of four (Steve).
    pub slim: bool,
}

/// Whether a 64x64 skin has the 3-pixel arms: the strip the fourth pixel would use is empty.
fn is_slim(rgba: &[u8]) -> bool {
    rgba.len() >= 64 * 64 * 4 && (16..20).all(|y| (50..52).all(|x| rgba[(y * 64 + x) * 4 + 3] == 0))
}

/// Upgrades an old 64x32 skin to 64x64 the game's way: the left leg and arm copy the right ones, mirrored.
fn upgrade(old: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; 64 * 64 * 4];
    out[..old.len()].copy_from_slice(old);
    // (x, y, offset x, offset y, width, height) of each patch, flipped left to right.
    const PATCHES: [(i32, i32, i32, i32, i32, i32); 12] =
        [(4, 16, 16, 32, 4, 4), (8, 16, 16, 32, 4, 4), (0, 20, 24, 32, 4, 12), (4, 20, 16, 32, 4, 12), (8, 20, 8, 32, 4, 12), (12, 20, 16, 32, 4, 12), (44, 16, -8, 32, 4, 4), (48, 16, -8, 32, 4, 4), (40, 20, 0, 32, 4, 12), (44, 20, -8, 32, 4, 12), (48, 20, -16, 32, 4, 12), (52, 20, -8, 32, 4, 12)];
    for (x, y, ox, oy, w, h) in PATCHES {
        for dy in 0..h {
            for dx in 0..w {
                let from = (((y + dy) * 64 + x + w - 1 - dx) * 4) as usize;
                let to = (((y + oy + dy) * 64 + x + ox + dx) * 4) as usize;
                out.copy_within(from..from + 4, to);
            }
        }
    }
    out
}

fn skin_from_png(bytes: &[u8], model: Option<&str>) -> Option<Skin> {
    skin_of(decode(bytes)?, model)
}

/// A skin picture as a skin: 64 by 64, or an old 64 by 32 one widened; any other size is none.
pub fn skin_of(img: Image, model: Option<&str>) -> Option<Skin> {
    let rgba = match (img.w, img.h) {
        (64, 64) => img.rgba,
        (64, 32) => upgrade(&img.rgba),
        _ => return None,
    };
    let slim = model.map_or_else(|| is_slim(&rgba), |m| m == "slim");
    Some(Skin { rgba, slim })
}

/// A saved skin `dir/skins/<name>.png` (any case), with its model from `<name>.json` if there is one.
pub fn skin(dir: &Path, name: &str) -> Option<Skin> {
    let folder = dir.join("skins");
    let want = name.to_ascii_lowercase();
    let png = list(&folder).into_iter().find(|p| p.extension().is_some_and(|e| e == "png") && p.file_stem().is_some_and(|s| s.to_string_lossy().to_ascii_lowercase() == want))?;
    let model = fs::read(png.with_extension("json")).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()).and_then(|v| v["model"].as_str().map(str::to_string));
    skin_from_png(&fs::read(&png).ok()?, model.as_deref())
}

async fn get(client: &reqwest::Client, url: &str) -> Result<Vec<u8>, String> {
    let r = client.get(url).send().await.map_err(|e| format!("No answer from {url}: {e}"))?;
    if !r.status().is_success() || r.status() == reqwest::StatusCode::NO_CONTENT {
        return Err(format!("{url} said {}.", r.status()));
    }
    r.bytes().await.map(|b| b.to_vec()).map_err(|e| format!("Broken answer from {url}: {e}"))
}

fn json(bytes: &[u8]) -> Result<serde_json::Value, String> {
    serde_json::from_slice(bytes).map_err(|_| "Mojang's answer made no sense.".to_string())
}

/// Fetches a player's skin from Mojang (blocking), saves it under `dir/skins` and returns it.
pub fn fetch_skin(dir: &Path, name: &str) -> Result<Skin, String> {
    if name.is_empty() || name.len() > 16 || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') {
        return Err(format!("\"{name}\" is not a Minecraft name."));
    }
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
    let (id, model, url, png) = rt.block_on(async {
        let client = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).timeout(std::time::Duration::from_secs(10)).user_agent("jai-party/1.0").build().map_err(|e| e.to_string())?;
        let profile = json(&get(&client, &format!("https://api.mojang.com/users/profiles/minecraft/{name}")).await?)?;
        let id = profile["id"].as_str().ok_or("Mojang knows no such player.")?.to_string();
        let full = json(&get(&client, &format!("https://sessionserver.mojang.com/session/minecraft/profile/{id}")).await?)?;
        let value = full["properties"].as_array().and_then(|p| p.iter().find(|p| p["name"] == "textures")).and_then(|p| p["value"].as_str()).ok_or("That player has no skin data.")?;
        let tex = json(&base64::Engine::decode(&base64::engine::general_purpose::STANDARD, value).map_err(|_| "The skin data was not readable.")?)?;
        let url = tex["textures"]["SKIN"]["url"].as_str().ok_or("That player has no skin.")?.replacen("http://", "https://", 1);
        if !url.strip_prefix("https://textures.minecraft.net/texture/").is_some_and(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_hexdigit())) {
            return Err("Unexpected skin location.".into());
        }
        let model = if tex["textures"]["SKIN"]["metadata"]["model"] == "slim" { "slim" } else { "default" };
        let png = get(&client, &url).await?;
        Ok::<_, String>((id, model, url, png))
    })?;
    let skin = skin_from_png(&png, Some(model)).ok_or("The skin picture was not a skin.")?;
    let save = |ext: &str, data: &[u8]| write_atomic(&dir.join("skins").join(format!("{name}.{ext}")), data).map_err(|e| format!("Cannot save the skin: {e}"));
    save("png", &png)?;
    save("json", serde_json::json!({ "name": name, "id": id, "model": model, "url": url }).to_string().as_bytes())?;
    Ok(skin)
}

// ----------------------------------------------------------------------------------- pack ----

/// The frames of one animated texture, as layers.
#[derive(Clone, Debug, PartialEq)]
pub struct Anim16 {
    /// The texture's first layer.
    pub first: u16,
    /// The layer of each frame and its length in ticks, in playing order.
    pub frames: Vec<(u16, u32)>,
    /// Whether one frame blends into the next.
    pub interpolate: bool,
}

impl Anim16 {
    /// At `ticks` (20 a second): this frame's layer, the next frame's layer and the blend between (0 unless interpolating).
    pub fn at(&self, ticks: f32) -> (u16, u16, f32) {
        let total: u32 = self.frames.iter().map(|f| f.1.max(1)).sum();
        if total == 0 {
            return (self.first, self.first, 0.0);
        }
        let t = ticks.rem_euclid(total as f32);
        let mut start = 0.0;
        for (i, &(layer, len)) in self.frames.iter().enumerate() {
            let len = len.max(1) as f32;
            if t < start + len {
                let blend = if self.interpolate { (t - start) / len } else { 0.0 };
                return (layer, self.frames[(i + 1) % self.frames.len()].0, blend);
            }
            start += len;
        }
        (self.first, self.first, 0.0)
    }
}

/// Everything the renderer uploads: stacks of small and big layers, and how to find them.
pub struct Pack {
    /// Small layers, 16 x 16 x 4 bytes each.
    pub small: Vec<u8>,
    /// How many small layers.
    pub layers: usize,
    /// Texture name (`block/stone`) to its first small layer.
    pub names: HashMap<String, u16>,
    /// The animated textures.
    pub anims: Vec<Anim16>,
    /// Big layers, 64 x 64 x 4 bytes each: skins, sun, moon phases, paintings, big textures.
    pub big: Vec<u8>,
    /// How many big layers.
    pub big_layers: usize,
    /// Big picture name (`skin:<role>`, `environment/sun`, `painting/<name>`...) to its layer.
    pub big_names: HashMap<String, u16>,
    /// The layer of the missing texture (always 0).
    pub missing: u16,
    /// The clouds' picture.
    pub clouds: Option<Image>,
    /// The font's ASCII sheet.
    pub font: Option<Image>,
    /// The plains in the colours of the game's own grass and foliage maps.
    pub plains: Option<Biome>,
}

impl Textures for Pack {
    fn plains(&self) -> Option<Biome> {
        self.plains
    }


    fn small(&self, path: &str) -> u16 {
        self.names.get(path).copied().unwrap_or(self.missing)
    }

    fn big(&self, name: &str) -> u16 {
        self.big_names.get(name).copied().unwrap_or(0)
    }
}

/// A part of a picture scaled to `tw` x `th` pixels, nearest neighbour.
fn scaled(img: &Image, (x0, y0, w, h): (u32, u32, u32, u32), tw: u32, th: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((tw * th * 4) as usize);
    for y in 0..th {
        for x in 0..tw {
            let i = (((y0 + y * h / th) * img.w + x0 + x * w / tw) * 4) as usize;
            out.extend_from_slice(&img.rgba[i..i + 4]);
        }
    }
    out
}

/// Every png under a folder, as paths relative to `root` without `.png`, sorted.
fn pngs(root: &Path, sub: &str) -> Vec<String> {
    fn walk(dir: &Path, rel: &str, out: &mut Vec<String>) {
        for p in list(dir) {
            let name = format!("{rel}/{}", p.file_name().unwrap_or_default().to_string_lossy());
            if p.is_dir() {
                walk(&p, &name, out);
            } else if let Some(n) = name.strip_suffix(".png") {
                out.push(n.to_string());
            }
        }
    }
    let mut out = Vec::new();
    walk(&root.join(sub), sub, &mut out);
    out
}

impl Pack {
    fn add_big(&mut self, name: String, rgba: &[u8]) {
        debug_assert_eq!(rgba.len(), 64 * 64 * 4, "{name} is not 64 by 64");
        self.big_names.insert(name, self.big_layers as u16);
        self.big.extend_from_slice(rgba);
        self.big_layers += 1;
    }

    fn add_small(&mut self, name: &str, img: &Image, meta: Option<&str>) {
        let anim = meta.and_then(|m| serde_json::from_str::<serde_json::Value>(m).ok()).and_then(|v| v.get("animation").cloned());
        let dim = |key: &str| anim.as_ref()?.get(key)?.as_u64().and_then(|v| u32::try_from(v).ok());
        let side = img.w.min(img.h);
        let w = dim("width").unwrap_or(if dim("height").is_some() { img.w } else { side });
        let h = dim("height").unwrap_or(if dim("width").is_some() { img.h } else { side });
        if img.w > 16 && anim.is_none() {
            if matches!(img.w, 32 | 64) {
                self.add_big(name.to_string(), &scaled(img, (0, 0, img.w, img.h), 64, 64));
            }
            return;
        }
        if w == 0 || h == 0 || img.w % w != 0 || img.h % h != 0 {
            return;
        }
        let across = img.w / w;
        let count = across * (img.h / h);
        if self.layers + count as usize >= u16::MAX as usize {
            return;
        }
        let first = self.layers as u16;
        for f in 0..count {
            let (x, y) = (f % across * w, f / across * h);
            // Flowing faces use the central tile of the game's double-size rotation area.
            let rect = if name == "block/water_flow" && w == 32 && h == 32 {
                (x + 8, y + 8, 16, 16)
            } else {
                (x, y, w, h)
            };
            self.small.extend(scaled(img, rect, 16, 16));
        }
        self.layers += count as usize;
        self.names.insert(name.to_string(), first);
        let anim = meta.and_then(|m| parse_mcmeta(m, count));
        if count > 1 || anim.is_some() {
            let a = anim.unwrap_or_else(|| Anim { frametime: 1, interpolate: false, frames: (0..count).map(|i| (i, 1)).collect() });
            let frames = a.frames.iter().map(|&(i, t)| (first + i.min(count - 1) as u16, t)).collect();
            self.anims.push(Anim16 { first, frames, interpolate: a.interpolate });
        }
    }
}

/// Stacks the game's textures (and `skins`, each as `skin:<role>`) into the layers the renderer uploads.
pub fn load_pack(dir: &Path, skins: &[(&str, &Skin)]) -> Result<Pack, String> {
    let root = dir.join(TEXTURES);
    let (stone, _) = texture(dir, "block/stone").ok_or_else(|| format!("Missing vanilla stone in {}.", dir.display()))?;
    let tile = |size| scaled(&stone, (0, 0, stone.w, stone.h), size, size);
    let mut p = Pack { small: tile(16), layers: 1, names: HashMap::new(), anims: Vec::new(), big: tile(64), big_layers: 1, big_names: HashMap::new(), missing: 0, clouds: None, font: None, plains: None };
    for name in ["block", "item", "particle", "entity/fishing"].iter().flat_map(|s| pngs(&root, s)) {
        let file = root.join(format!("{name}.png"));
        let Some(img) = fs::read(&file).ok().and_then(|b| decode(&b)) else { continue };
        let meta = fs::read_to_string(root.join(format!("{name}.png.mcmeta"))).ok();
        p.add_small(&name, &img, meta.as_deref());
    }
    for (role, s) in skins {
        p.add_big(format!("skin:{role}"), &s.rgba);
    }
    let pick = |names: &[&str]| names.iter().find_map(|n| fs::read(root.join(format!("{n}.png"))).ok().and_then(|b| decode(&b)));
    for path in ["entity/fish/tropical_a", "entity/fish/tropical_a_pattern_2", "entity/enchantment/enchanting_table_book", "map/map_background"] {
        if let Some(img) = pick(&[path]) {
            p.add_big(path.to_owned(), &scaled(&img, (0, 0, img.w, img.h), 64, 64));
        }
    }
    for (old, new) in [("chain", "iron_chain"), ("grass", "short_grass")] {
        if let Some(&layer) = p.names.get(&format!("block/{old}")) {
            p.names.entry(format!("block/{new}")).or_insert(layer);
        }
    }
    if let Some(sun) = pick(&["environment/sun", "environment/celestial/sun"]) {
        p.add_big("environment/sun".into(), &scaled(&sun, (0, 0, sun.w, sun.h), 64, 64));
    }
    if let Some(m) = pick(&["environment/moon_phases", "environment/celestial/moon_phases"]) {
        let (fw, fh) = (m.w / 4, m.h / 2);
        for i in 0..if fw > 0 && fh > 0 { 8 } else { 0 } {
            p.add_big(format!("environment/moon_{i}"), &scaled(&m, ((i % 4) * fw, (i / 4) * fh, fw, fh), 64, 64));
        }
    } else {
        // (Newer versions keep each phase in a picture of its own, in the game's order of phases.)
        const PHASES: [&str; 8] = ["full_moon", "waning_gibbous", "third_quarter", "waning_crescent", "new_moon", "waxing_crescent", "first_quarter", "waxing_gibbous"];
        for (i, phase) in PHASES.iter().enumerate() {
            if let Some(m) = pick(&[format!("environment/celestial/moon/{phase}").as_str()]) {
                p.add_big(format!("environment/moon_{i}"), &scaled(&m, (0, 0, m.w, m.h), 64, 64));
            }
        }
    }
    for name in pngs(&root, "painting") {
        let Some(img) = fs::read(root.join(format!("{name}.png"))).ok().and_then(|b| decode(&b)) else { continue };
        if img.w == 0 || img.h == 0 || 64 % img.w != 0 || 64 % img.h != 0 {
            continue;
        }
        let k = (64 / img.w).min(64 / img.h);
        let (sw, sh) = (img.w * k, img.h * k);
        let art = scaled(&img, (0, 0, img.w, img.h), sw, sh);
        let mut canvas = vec![0u8; 64 * 64 * 4];
        for y in 0..sh as usize {
            canvas[y * 64 * 4..(y * 64 + sw as usize) * 4].copy_from_slice(&art[y * sw as usize * 4..(y + 1) * sw as usize * 4]);
        }
        p.add_big(name, &canvas);
    }
    p.clouds = pick(&["environment/clouds"]);
    p.font = pick(&["font/ascii"]);
    // (The plains' climate: warm and fairly dry.)
    let at = |map| colormap(dir, map, 0.8, 0.4);
    p.plains = at("grass").zip(at("foliage")).map(|(grass, foliage)| Biome { grass, foliage, ..Biome::default() });
    Ok(p)
}

// ---------------------------------------------------------------------------------- tests ----

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("jai-mc-assets-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn put(dir: &Path, rel: &str, data: &[u8]) {
        write_atomic(&dir.join(rel), data).unwrap();
    }

    fn solid(w: u32, h: u32, px: [u8; 4]) -> Image {
        Image { w, h, rgba: px.iter().copied().cycle().take((w * h * 4) as usize).collect() }
    }

    /// A zip file's bytes: (name, stored or deflated, content) for each entry.
    pub(crate) fn make_zip(items: &[(&str, bool, &[u8])]) -> Vec<u8> {
        let (mut out, mut dir) = (Vec::new(), Vec::new());
        for (name, deflate, data) in items {
            let packed = if *deflate { miniz_oxide::deflate::compress_to_vec(data, 6) } else { data.to_vec() };
            let method = if *deflate { 8u16 } else { 0 };
            let offset = out.len() as u32;
            out.extend([0x50, 0x4b, 3, 4, 20, 0, 0, 0]);
            out.extend(method.to_le_bytes());
            out.extend([0u8; 8]); // time, date, crc
            out.extend((packed.len() as u32).to_le_bytes());
            out.extend((data.len() as u32).to_le_bytes());
            out.extend((name.len() as u16).to_le_bytes());
            out.extend([0, 0]);
            out.extend(name.as_bytes());
            out.extend(&packed);
            dir.extend([0x50, 0x4b, 1, 2, 20, 0, 20, 0, 0, 0]);
            dir.extend(method.to_le_bytes());
            dir.extend([0u8; 8]);
            dir.extend((packed.len() as u32).to_le_bytes());
            dir.extend((data.len() as u32).to_le_bytes());
            dir.extend((name.len() as u16).to_le_bytes());
            dir.extend([0u8; 12]);
            dir.extend(offset.to_le_bytes());
            dir.extend(name.as_bytes());
        }
        let at = out.len() as u32;
        out.extend(&dir);
        out.extend([0x50, 0x4b, 5, 6, 0, 0, 0, 0]);
        out.extend((items.len() as u16).to_le_bytes());
        out.extend((items.len() as u16).to_le_bytes());
        out.extend((dir.len() as u32).to_le_bytes());
        out.extend(at.to_le_bytes());
        out.extend([0, 0]);
        out
    }

    #[test]
    fn a_zip_gives_back_its_stored_and_deflated_entries() {
        let d = scratch("zip");
        let text = b"hello hello hello hello hello".to_vec();
        put(&d, "t.zip", &make_zip(&[("a.txt", false, b"plain"), ("dir/b.txt", true, &text)]));
        let z = Zip::open(&d.join("t.zip")).unwrap();
        assert_eq!(z.names(), ["a.txt", "dir/b.txt"]);
        assert_eq!(z.read("a.txt").unwrap(), b"plain");
        assert_eq!(z.read("dir/b.txt").unwrap(), text);
        assert_eq!(z.read_limited("a.txt", 5).unwrap(), b"plain");
        assert!(z.read_limited("a.txt", 4).is_none());
        assert!(z.read_limited("dir/b.txt", text.len() - 1).is_none());
        assert!(z.read("nope").is_none());
        put(&d, "junk.zip", b"not a zip at all, just text");
        assert!(Zip::open(&d.join("junk.zip")).is_err());
    }

    #[test]
    fn extraction_keeps_only_the_wanted_files_and_the_vanilla_layout() {
        let d = scratch("extract");
        let zip = make_zip(&[
            ("assets/minecraft/textures/block/stone.png", true, b"png"),
            ("assets/minecraft/textures/block/water.png.mcmeta", false, b"{}"),
            ("assets/minecraft/textures/gui/widgets.png", false, b"no"),
            ("assets/minecraft/textures/blockx/evil.png", false, b"no"),
            ("assets/minecraft/textures/block/../../../../evil.png", false, b"no"),
            ("assets/minecraft/font/default.json", false, b"{}"),
            ("assets/minecraft/lang/en_us.json", false, b"{}"),
        ]);
        put(&d, "j.zip", &zip);
        let out = d.join("out");
        assert_eq!(extract(&Zip::open(&d.join("j.zip")).unwrap(), &out).unwrap(), 3);
        assert_eq!(fs::read(out.join(STONE)).unwrap(), b"png");
        assert!(out.join("assets/minecraft/font/default.json").is_file());
        assert!(!out.join("assets/minecraft/textures/gui").exists());
    }

    #[test]
    fn jar_names_sort_by_their_version_numbers() {
        assert_eq!(version_key("26.3-0.20.1"), [26, 3, 0, 20, 1]);
        assert_eq!(version_key("minecraft-1.21.4-client"), [1, 21, 4]);
        assert!(version_key("1.21.4") > version_key("1.21"));
        assert!(version_key("1.21.8") > version_key("24w14a"), "a snapshot is no newer release");
        assert!(version_key("26.3") > version_key("1.21.11"));
    }

    #[test]
    fn mcmeta_reads_plain_frames_objects_and_interpolation() {
        let plain = parse_mcmeta(r#"{"animation":{"frametime":3}}"#, 4).unwrap();
        assert_eq!(plain.frames, [(0, 3), (1, 3), (2, 3), (3, 3)]);
        assert!(!plain.interpolate);
        let mixed = parse_mcmeta(r#"{"animation":{"interpolate":true,"frametime":2,"frames":[0,{"index":2,"time":5},1]}}"#, 3).unwrap();
        assert_eq!(mixed.frames, [(0, 2), (2, 5), (1, 2)]);
        assert!(mixed.interpolate);
        assert!(parse_mcmeta(r#"{"villager":{}}"#, 1).is_none());
        assert!(parse_mcmeta("not json", 1).is_none());
    }

    #[test]
    fn the_biome_colour_follows_the_games_formula() {
        let d = scratch("colormap");
        let rgba: Vec<u8> = (0..256 * 256).flat_map(|i| [(i % 256) as u8, (i / 256) as u8, 7, 255]).collect();
        put(&d, "assets/minecraft/textures/colormap/grass.png", &encode(&Image { w: 256, h: 256, rgba }));
        // Hot and wet: x = 0, y = 0. Cold: x = 255. Dry takes the bottom: downfall 0 -> y = 255.
        assert_eq!(colormap(&d, "grass", 1.0, 1.0), Some([0, 0, 7]));
        assert_eq!(colormap(&d, "grass", 0.0, 1.0), Some([255, 255, 7]));
        assert_eq!(colormap(&d, "grass", 1.0, 0.0), Some([0, 255, 7]));
        assert_eq!(colormap(&d, "grass", 5.0, 9.0), Some([0, 0, 7]));
        assert_eq!(colormap(&d, "grass", 0.5, 0.5), Some([127, 191, 7]));
        assert!(colormap(&d, "foliage", 0.5, 0.5).is_none());
    }

    #[test]
    fn a_skin_with_a_hole_in_the_arm_strip_is_slim() {
        let mut classic = vec![255u8; 64 * 64 * 4];
        assert!(!is_slim(&classic));
        for y in 16..20 {
            for x in 50..52 {
                classic[(y * 64 + x) * 4 + 3] = 0;
            }
        }
        assert!(is_slim(&classic));
        assert!(!is_slim(&classic[..100]));
    }

    #[test]
    fn an_old_skin_gets_its_left_leg_from_the_right_one_mirrored() {
        let mut old = vec![0u8; 64 * 32 * 4];
        // right leg front (x 4..8, y 20..32): a ramp left to right in red.
        for y in 20..32 {
            for x in 4..8 {
                old[(y * 64 + x) * 4..][..4].copy_from_slice(&[(x - 3) as u8 * 10, 0, 0, 255]);
            }
        }
        let up = upgrade(&old);
        assert_eq!(up.len(), 64 * 64 * 4);
        // The left leg's front is at x 20..24, y 52..64 and runs the other way.
        assert_eq!(up[(52 * 64 + 20) * 4], 40);
        assert_eq!(up[(63 * 64 + 23) * 4], 10);
        assert_eq!(up[(20 * 64 + 4) * 4], 10); // the old half is kept
    }

    #[test]
    fn a_saved_skin_is_found_in_any_case_and_its_json_wins() {
        let d = scratch("skins");
        let mut px = vec![255u8; 64 * 64 * 4];
        let png = encode(&Image { w: 64, h: 64, rgba: px.clone() });
        put(&d, "skins/PlayerOne.png", &png);
        assert!(!skin(&d, "playerone").unwrap().slim);
        put(&d, "skins/PlayerOne.json", br#"{"model":"slim"}"#);
        assert!(skin(&d, "PLAYERONE").unwrap().slim);
        px[3] = 0;
        put(&d, "skins/Odd.png", &encode(&Image { w: 10, h: 10, rgba: vec![0; 400] }));
        assert!(skin(&d, "odd").is_none());
        assert!(skin(&d, "nobody").is_none());
    }

    #[test]
    fn bad_names_are_refused_without_a_request() {
        let d = scratch("names");
        for n in ["", "a b", "Player/One", "seventeen_letters", "x\u{e9}"] {
            assert!(fetch_skin(&d, n).unwrap_err().contains("not a Minecraft name"), "{n}");
        }
        assert!(!d.join("skins").exists());
    }

    #[test]
    fn an_animation_picks_its_frame_and_blends_when_asked() {
        let mut a = Anim16 { first: 10, frames: vec![(10, 2), (11, 4), (12, 2)], interpolate: false };
        assert_eq!(a.at(0.0), (10, 11, 0.0));
        assert_eq!(a.at(3.0), (11, 12, 0.0));
        assert_eq!(a.at(7.5), (12, 10, 0.0));
        assert_eq!(a.at(8.0), (10, 11, 0.0)); // it loops
        assert_eq!(a.at(-1.0), (12, 10, 0.0));
        a.interpolate = true;
        assert_eq!(a.at(4.0), (11, 12, 0.5));
        assert_eq!(Anim16 { first: 3, frames: vec![], interpolate: true }.at(5.0), (3, 3, 0.0));
    }

    #[test]
    fn fairy_launcher_profiles_only_select_client_versions() {
        let d = tempfile::tempdir().unwrap();
        let base = d.path().join("PrismLauncher/instances/local");
        for sub in ["mods", ".minecraft/versions/1.2", "shaderpacks"] {
            fs::create_dir_all(base.join(sub)).unwrap();
        }
        let mut roots=vec![];
        launchers(&mut roots, d.path());
        assert!(roots.iter().any(|(p,_)| *p==base.join(".minecraft/versions")));
        assert!(roots.iter().all(|(p,_)| !p.ends_with("mods") && !p.ends_with("shaderpacks")));
    }

    #[test]
    fn fairy_flow_and_grid_sprites_keep_their_animation_order_and_dimensions() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let mut flow=solid(32,64,[2,3,4,255]);
        flow.rgba[(32*8+8)*4]=90;
        flow.rgba[(32*40+8)*4]=180;
        put(d,&format!("{TEXTURES}/block/stone.png"),&encode(&solid(16,16,[1;4])));
        put(d,&format!("{TEXTURES}/block/water_flow.png"),&encode(&flow));
        put(d,&format!("{TEXTURES}/block/water_flow.png.mcmeta"),br#"{"animation":{"frametime":3}}"#);
        put(d,&format!("{TEXTURES}/block/fire_1.png"),&encode(&flow));
        put(d,&format!("{TEXTURES}/block/fire_1.png.mcmeta"),br#"{"animation":{"width":16,"height":16,"frames":[0,{"index":7,"time":5},2]}}"#);
        let pack=load_pack(d,&[]).unwrap();
        let flow=pack.small("block/water_flow");
        let fire=pack.small("block/fire_1");
        assert_eq!(pack.small[flow as usize*1024],90);
        assert_eq!(pack.small[(flow as usize+1)*1024],180);
        let anim=|base|pack.anims.iter().find(|a|a.first==base).unwrap();
        assert_eq!(anim(flow).at(3.0).0,flow+1);
        assert_eq!(anim(flow).at(6.0).0,flow);
        assert_eq!(anim(fire).at(5.5).0,fire+7);
        assert_eq!(anim(fire).at(6.0).0,fire+2);
    }

    #[test]
    fn the_pack_stacks_small_and_big_textures_and_names_them() {
        let d = scratch("pack");
        let t = |rel: &str, img: &Image| put(&d, &format!("{TEXTURES}/{rel}"), &encode(img));
        t("block/stone.png", &solid(16, 16, [10, 20, 30, 255]));
        t("item/apple.png", &solid(8, 8, [200, 0, 0, 255]));
        t("block/water_still.png", &solid(16, 48, [0, 0, 255, 255]));
        put(&d, &format!("{TEXTURES}/block/water_still.png.mcmeta"), br#"{"animation":{"frametime":2,"interpolate":true}}"#);
        t("block/odd.png", &solid(16, 20, [1, 1, 1, 255]));
        t("entity/ignored.png", &solid(16, 16, [1, 1, 1, 255]));
        t("block/big.png", &solid(32, 32, [0, 255, 0, 255]));
        t("environment/sun.png", &solid(32, 32, [255, 255, 0, 255]));
        let mut moon = solid(128, 64, [9, 9, 9, 255]);
        moon.rgba[(32 * 128) * 4..][..4].copy_from_slice(&[1, 2, 3, 255]); // frame 4's corner
        t("environment/moon_phases.png", &moon);
        t("painting/kebab.png", &solid(16, 16, [5, 5, 5, 255]));
        t("painting/wide.png", &solid(32, 16, [6, 6, 6, 255]));
        t("painting/huge.png", &solid(48, 48, [7, 7, 7, 255]));
        t("environment/clouds.png", &solid(4, 4, [255; 4]));
        t("font/ascii.png", &solid(128, 128, [255; 4]));
        t("colormap/grass.png", &solid(256, 256, [30, 40, 50, 255]));
        t("colormap/foliage.png", &solid(256, 256, [60, 70, 80, 255]));
        let me = Skin { rgba: vec![42; 64 * 64 * 4], slim: false };
        let p = load_pack(&d, &[("player", &me)]).unwrap();

        assert_eq!(p.small.len(), p.layers * 16 * 16 * 4);
        assert_eq!(p.layers, 1 + 1 + 1 + 3); // missing, stone, apple, three water frames
        assert_eq!((p.small("nothing"), p.missing), (0, 0));
        assert_eq!(&p.small[..4], [10, 20, 30, 255]); // layer zero is also from the installed game
        let (stone, apple, water) = (p.small("block/stone") as usize, p.small("item/apple") as usize, p.small("block/water_still") as usize);
        assert_eq!(&p.small[stone * 1024..][..4], [10, 20, 30, 255]);
        assert_eq!(&p.small[apple * 1024..][..4], [200, 0, 0, 255]);
        assert_eq!(&p.small[(apple * 1024 + 1020)..][..4], [200, 0, 0, 255]); // 8x8 became 16x16
        assert!(p.names.get("block/odd").is_none() && p.names.get("entity/ignored").is_none());
        assert_eq!(p.anims.len(), 1);
        assert_eq!(p.anims[0], Anim16 { first: water as u16, frames: (0..3).map(|i| (water as u16 + i, 2)).collect(), interpolate: true });

        assert_eq!(p.big.len(), p.big_layers * 64 * 64 * 4);
        for n in ["block/big", "skin:player", "environment/sun", "environment/moon_0", "environment/moon_7", "painting/kebab", "painting/wide"] {
            assert!(p.big_names.contains_key(n), "{n}");
        }
        assert!(!p.big_names.contains_key("painting/huge"));
        let layer = |n: &str| p.big_names[n] as usize * 64 * 64 * 4;
        assert_eq!(p.big[layer("skin:player")], 42);
        assert_eq!(&p.big[layer("environment/moon_4")..][..4], [1, 2, 3, 255]);
        assert_eq!(&p.big[layer("painting/kebab")..][..4], [5, 5, 5, 255]); // 16x16 grew to 64x64
        let wide = layer("painting/wide");
        assert_eq!(p.big[wide + 63 * 4 + 3], 255); // 32x16 grew x2 to 64x32, padded below
        assert_eq!(p.big[wide + (40 * 64) * 4 + 3], 0);
        assert_eq!(p.big("skin:player"), p.big_names["skin:player"]);
        assert_eq!(p.big("skin:nobody"), 0);
        assert_eq!((p.clouds.as_ref().unwrap().w, p.font.as_ref().unwrap().w), (4, 128));
        assert_eq!(p.plains, Some(Biome { grass: [30, 40, 50], foliage: [60, 70, 80], ..Biome::default() }));
        assert!(load_pack(&d.join("elsewhere"), &[]).is_err());
        // (A newer game keeps each phase of the moon in a picture of its own.)
        fs::remove_file(d.join(TEXTURES).join("environment/moon_phases.png")).unwrap();
        t("environment/celestial/moon/new_moon.png", &solid(16, 16, [4, 5, 6, 255]));
        let p = load_pack(&d, &[]).unwrap();
        assert_eq!(&p.big[p.big_names["environment/moon_4"] as usize * 64 * 64 * 4..][..4], [4, 5, 6, 255]);
        assert!(!p.big_names.contains_key("environment/moon_0"));
    }

    /// Needs the real game: `JAI_MC_DIR=<folder> cargo test -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn the_real_game_makes_a_pack() {
        let dir = PathBuf::from(std::env::var("JAI_MC_DIR").expect("JAI_MC_DIR"));
        let src = ensure(&dir).unwrap();
        let start = std::time::Instant::now();
        let p = load_pack(&dir, &[]).unwrap();
        println!("{:?} {}: {} small layers, {} big, {} animations, clouds {} font {} in {:?}", src.jar, src.version, p.layers, p.big_layers, p.anims.len(), p.clouds.is_some(), p.font.is_some(), start.elapsed());
        assert!(p.layers > 100 && colormap(&dir, "grass", 0.8, 0.4).is_some());
    }

    /// Needs the network: `JAI_SKIN_NAME=<a public name> cargo test -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn a_real_player_has_a_skin() {
        let name = std::env::var("JAI_SKIN_NAME").expect("JAI_SKIN_NAME");
        let d = scratch("fetch");
        let s = fetch_skin(&d, &name).unwrap();
        println!("slim: {}", s.slim);
        assert_eq!(s.rgba.len(), 64 * 64 * 4);
        assert_eq!(skin(&d, &name).unwrap().slim, s.slim);
    }
}
