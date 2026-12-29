//! The picture of an item as the game's inventory shows it: the flat one, or its block seen from the corner,
//! drawn from the models and textures of the installed game. Nothing of it is kept on the disk.

use crate::mc_assets::{decode, Image, Zip};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

/// The side of a picture, and how much finer it is drawn first.
pub const SIDE: usize = 96;
const FINE: usize = 2;

/// The archives the pictures lie in, opened when one is asked for.
pub struct Shelf<'a> {
    home: &'a HashMap<String, PathBuf>,
    open: RefCell<HashMap<PathBuf, Option<Rc<Zip>>>>,
}

/// "minecraft:block/stone" in its two halves; without a namespace it is the game's own.
fn halves(id: &str) -> (&str, &str) {
    id.split_once(':').unwrap_or(("minecraft", id))
}

impl<'a> Shelf<'a> {
    pub fn new(home: &'a HashMap<String, PathBuf>) -> Self {
        Self { home, open: RefCell::default() }
    }

    fn read(&self, space: &str, path: &str) -> Option<Vec<u8>> {
        let file = self.home.get(space)?;
        let zip = self.open.borrow_mut().entry(file.clone()).or_insert_with(|| Zip::open(file).ok().map(Rc::new)).clone()?;
        zip.read_limited(&format!("assets/{space}/{path}"), 4 << 20)
    }

    fn json(&self, space: &str, path: &str) -> Option<Value> {
        serde_json::from_slice(&self.read(space, path)?).ok()
    }

    /// A texture; of a moving one the first picture.
    fn texture(&self, id: &str) -> Option<Image> {
        let (space, path) = halves(id);
        let mut image = decode(&self.read(space, &format!("textures/{path}.png"))?)?;
        if image.h > image.w && image.h % image.w == 0 && !path.starts_with("entity/") {
            image.h = image.w;
            image.rgba.truncate((image.w * image.h * 4) as usize);
        }
        Some(image)
    }

    pub fn picture(&self, id: &str) -> Option<Image> {
        let (space, path) = halves(id);
        // (Since 1.21.4 a list of its own says which model an item wears.)
        fn model(v: &Value) -> Option<&str> {
            v["model"].as_str().or_else(|| ["model", "fallback", "on_false"].iter().find_map(|key| v.get(*key).filter(|v| v.is_object()).and_then(model))).or_else(|| v["cases"][0].get("model").and_then(model))
        }
        let mut name = self.json(space, &format!("items/{path}.json")).and_then(|v| model(&v["model"]).map(String::from)).unwrap_or_else(|| format!("{space}:item/{path}"));
        let (mut textures, mut elements, mut flat) = (HashMap::<String, String>::new(), None, false);
        for _ in 0..12 {
            let (space, path) = halves(&name);
            if path == "item/generated" || path == "builtin/generated" {
                flat = true;
                break;
            }
            let Some(v) = self.json(space, &format!("models/{path}.json")) else {
                // (A chest is no model: the game draws it as it does its creatures.)
                return if id.ends_with("chest") && path == "builtin/entity" { self.chest(id) } else { None };
            };
            for (key, of) in v["textures"].as_object().into_iter().flatten() {
                if let Some(of) = of.as_str().or_else(|| of["sprite"].as_str()) {
                    textures.entry(key.clone()).or_insert_with(|| of.to_string());
                }
            }
            elements = elements.or_else(|| v["elements"].as_array().cloned());
            match v["parent"].as_str() {
                Some(parent) => name = parent.to_string(),
                None => break,
            }
        }
        let texture = |key: &str| {
            let mut of = textures.get(key.trim_start_matches('#'))?;
            for _ in 0..8 {
                match of.strip_prefix('#') {
                    Some(key) => of = textures.get(key)?,
                    None => return self.texture(of),
                }
            }
            None
        };
        if flat {
            let layers: Vec<Image> = (0..4).map_while(|n| texture(&format!("layer{n}"))).collect();
            return (!layers.is_empty()).then(|| laid(&layers));
        }
        seen(&elements?, &texture)
    }

    fn chest(&self, id: &str) -> Option<Image> {
        let kind = if id.contains("trapped") { "trapped" } else if id.contains("ender") { "ender" } else { "normal" };
        let skin = self.texture(&format!("minecraft:entity/chest/{kind}"))?;
        // A box of the skin: (w, h, d) at (u, v), its sides as the game folds them.
        let part = |from: [f32; 3], size: [f32; 3], u: f32, v: f32| {
            let ([w, h, d], at) = (size, |x0: f32, y0: f32, x1: f32, y1: f32| json!({"uv": [x0 / 4., y0 / 4., x1 / 4., y1 / 4.], "texture": "#skin"}));
            json!({"from": from, "to": [from[0] + w, from[1] + h, from[2] + d], "faces": {
                "up": at(u + d + w, v, u + d + 2. * w, v + d),
                "north": at(u + d, v + d + h, u + d + w, v + d), "south": at(u + d, v + d + h, u + d + w, v + d),
                "west": at(u, v + d + h, u + d, v + d), "east": at(u, v + d + h, u + d, v + d)}})
        };
        let boxes = [part([1., 0., 1.], [14., 10., 14.], 0., 19.), part([1., 9., 1.], [14., 5., 14.], 0., 0.), part([7., 7., 0.], [2., 4., 1.], 0., 0.)];
        seen(&boxes, &|_| Some(skin.clone()))
    }
}

/// Flat pictures on top of each other, every texel a square.
fn laid(layers: &[Image]) -> Image {
    let mut rgba = vec![0u8; SIDE * SIDE * 4];
    for image in layers {
        for (at, out) in rgba.chunks_exact_mut(4).enumerate() {
            let (x, y) = ((at % SIDE) * image.w as usize / SIDE, (at / SIDE) * image.h as usize / SIDE);
            let from = (y * image.w as usize + x) * 4;
            if image.rgba[from + 3] > 25 {
                out.copy_from_slice(&image.rgba[from..from + 4]);
            }
        }
    }
    Image { w: SIDE as u32, h: SIDE as u32, rgba }
}

/// A model's boxes seen from the corner above, as the inventory turns them.
fn seen(elements: &[Value], texture: &dyn Fn(&str) -> Option<Image>) -> Option<Image> {
    const N: usize = SIDE * FINE;
    let (mut colour, mut near) = (vec![[0u8; 4]; N * N], vec![f32::MIN; N * N]);
    let three = |v: &Value| Some([v[0].as_f64()? as f32, v[1].as_f64()? as f32, v[2].as_f64()? as f32]);
    let mut skins: HashMap<String, Option<Image>> = HashMap::new();
    let mut drawn = false;
    // Turned by 225 degrees about the upright and tipped by 30, at five eighths: (right, down, towards us).
    let (turn, tip) = (225f32.to_radians().sin_cos(), 30f32.to_radians().sin_cos());
    let project = |p: [f32; 3]| {
        let [x, y, z] = p.map(|v| (v - 8.) / 16.);
        let (x, z) = (x * turn.1 + z * turn.0, z * turn.1 - x * turn.0);
        let (y, z) = (y * tip.1 - z * tip.0, y * tip.0 + z * tip.1);
        [N as f32 * (0.5 + x * 0.625), N as f32 * (0.5 - y * 0.625), z]
    };
    for element in elements {
        let (Some([x1, y1, z1]), Some([x2, y2, z2])) = (three(&element["from"]), three(&element["to"])) else { continue };
        let own = &element["rotation"];
        let place = |p: [f32; 3]| {
            let (Some(origin), Some(angle), Some(axis)) = (three(&own["origin"]), own["angle"].as_f64(), own["axis"].as_str()) else { return project(p) };
            let ((sin, cos), at) = ((angle as f32).to_radians().sin_cos(), [p[0] - origin[0], p[1] - origin[1], p[2] - origin[2]]);
            let wide = if own["rescale"] == true { 1. / cos } else { 1. };
            let [x, y, z] = match axis {
                "x" => [at[0], (at[1] * cos - at[2] * sin) * wide, (at[1] * sin + at[2] * cos) * wide],
                "y" => [(at[0] * cos + at[2] * sin) * wide, at[1], (at[2] * cos - at[0] * sin) * wide],
                _ => [(at[0] * cos - at[1] * sin) * wide, (at[0] * sin + at[1] * cos) * wide, at[2]],
            };
            project([x + origin[0], y + origin[1], z + origin[2]])
        };
        for (side, face) in element["faces"].as_object().into_iter().flatten() {
            // The corner the texture begins at, the one to its right and the one below, seen from outside; the
            // part of the texture when none is named; and the light on that side.
            let (corners, part, light) = match side.as_str() {
                "up" => ([[x1, y2, z1], [x2, y2, z1], [x1, y2, z2]], [x1, z1, x2, z2], 1.0),
                "down" => ([[x1, y1, z2], [x2, y1, z2], [x1, y1, z1]], [x1, 16. - z2, x2, 16. - z1], 0.5),
                "north" => ([[x2, y2, z1], [x1, y2, z1], [x2, y1, z1]], [16. - x2, 16. - y2, 16. - x1, 16. - y1], 0.6),
                "south" => ([[x1, y2, z2], [x2, y2, z2], [x1, y1, z2]], [x1, 16. - y2, x2, 16. - y1], 0.6),
                "west" => ([[x1, y2, z1], [x1, y2, z2], [x1, y1, z1]], [z1, 16. - y2, z2, 16. - y1], 0.8),
                "east" => ([[x2, y2, z2], [x2, y2, z1], [x2, y1, z2]], [16. - z2, 16. - y2, 16. - z1, 16. - y1], 0.8),
                _ => continue,
            };
            let Some(name) = face["texture"].as_str() else { continue };
            let Some(skin) = skins.entry(name.to_string()).or_insert_with(|| texture(name)).as_ref() else { continue };
            let [u1, v1, u2, v2] = face["uv"].as_array().filter(|uv| uv.len() == 4).map_or(part, |uv| std::array::from_fn(|n| uv[n].as_f64().unwrap_or(0.) as f32));
            let [o, r, d] = corners.map(place);
            let (right, down) = ([r[0] - o[0], r[1] - o[1], r[2] - o[2]], [d[0] - o[0], d[1] - o[1], d[2] - o[2]]);
            let area = right[0] * down[1] - right[1] * down[0];
            if area <= 0.01 {
                continue;
            }
            let quarter = face["rotation"].as_i64().unwrap_or(0) / 90;
            let tint = if face["tintindex"].is_number() { [0.57, 0.74, 0.35] } else { [1.0; 3] };
            let ends = |n: usize| [0., right[n], down[n], right[n] + down[n]].map(|v| v + o[n]);
            let range = |n: usize| (ends(n).into_iter().fold(f32::MAX, f32::min).max(0.) as usize, (ends(n).into_iter().fold(f32::MIN, f32::max).ceil().max(0.) as usize).min(N));
            let ((left, end), (top, bottom)) = (range(0), range(1));
            for y in top..bottom {
                for x in left..end {
                    let (px, py) = (x as f32 + 0.5 - o[0], y as f32 + 0.5 - o[1]);
                    let (s, t) = ((px * down[1] - py * down[0]) / area, (py * right[0] - px * right[1]) / area);
                    if !(0.0..1.0).contains(&s) || !(0.0..1.0).contains(&t) {
                        continue;
                    }
                    let z = o[2] + s * right[2] + t * down[2];
                    if z <= near[y * N + x] {
                        continue;
                    }
                    let (s, t) = match quarter { 1 => (t, 1. - s), 2 => (1. - s, 1. - t), 3 => (1. - t, s), _ => (s, t) };
                    let texel = |from: f32, to: f32, at: f32, size: u32| (((from + (to - from) * at) / 16. * size as f32).max(0.) as usize).min(size as usize - 1);
                    let from = (texel(v1, v2, t, skin.h) * skin.w as usize + texel(u1, u2, s, skin.w)) * 4;
                    if skin.rgba[from + 3] > 25 {
                        near[y * N + x] = z;
                        colour[y * N + x] = [0, 1, 2, 3].map(|n| if n == 3 { 255 } else { (f32::from(skin.rgba[from + n]) * light * tint[n]) as u8 });
                        drawn = true;
                    }
                }
            }
        }
    }
    // Four points to a pixel, by how much of it is covered.
    let mut rgba = Vec::with_capacity(SIDE * SIDE * 4);
    for at in 0..SIDE * SIDE {
        let (x, y) = (at % SIDE * FINE, at / SIDE * FINE);
        let four: Vec<[u8; 4]> = (0..FINE * FINE).map(|n| colour[(y + n / FINE) * N + x + n % FINE]).collect();
        let covered = four.iter().filter(|c| c[3] > 0).count();
        let mean = |n: usize| (four.iter().map(|c| usize::from(c[n])).sum::<usize>() / covered.max(1)) as u8;
        rgba.extend([mean(0), mean(1), mean(2), (covered * 255 / (FINE * FINE)) as u8]);
    }
    drawn.then_some(Image { w: SIDE as u32, h: SIDE as u32, rgba })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_is_seen_from_its_corner() {
        let plain = |rgb: [u8; 3]| Image { w: 1, h: 1, rgba: vec![rgb[0], rgb[1], rgb[2], 255] };
        let face = |name: &str| json!({"texture": name});
        let cube = [json!({"from": [0, 0, 0], "to": [16, 16, 16], "faces": {"up": face("#up"), "north": face("#side"), "south": face("#hidden"), "east": face("#side"), "west": face("#hidden"), "down": face("#hidden")}})];
        let texture = |name: &str| Some(match name { "#up" => plain([200, 0, 0]), "#side" => plain([0, 200, 0]), _ => plain([0, 0, 200]) });
        let image = seen(&cube, &texture).expect("a picture");
        let at = |x: usize, y: usize| -> [u8; 4] { let from = (y * SIDE + x) * 4; image.rgba[from..from + 4].try_into().unwrap() };
        assert_eq!(at(48, 18), [200, 0, 0, 255], "the top");
        assert_eq!((at(21, 60), at(75, 60)), ([0, 160, 0, 255], [0, 120, 0, 255]), "the two sides, the left one lighter");
        assert_eq!(at(0, 0)[3], 0, "nothing round it");
        assert!(!image.rgba.chunks(4).any(|c| c[2] > 0), "no hidden side shows");
        // The nearer of two boxes hides the other, whichever comes first.
        let small = json!({"from": [0, 16, 0], "to": [16, 17, 16], "faces": {"up": face("#side")}});
        let two = [small, cube[0].clone()];
        assert_eq!(seen(&two, &texture).expect("a picture").rgba[(18 * SIDE + 48) * 4 + 1], 200);
        assert!(seen(&[], &texture).is_none());
        // A flat one: every texel a square, the upper layer over the lower.
        let dotted = Image { w: 2, h: 1, rgba: vec![9, 9, 9, 255, 0, 0, 0, 0] };
        let flat = laid(&[plain([1, 2, 3]), dotted]);
        assert_eq!((flat.rgba[0], flat.rgba[(SIDE - 1) * 4]), (9, 1));
    }
}
