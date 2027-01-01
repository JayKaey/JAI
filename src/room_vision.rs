//! What one look at a picture tells: who is there and how they hold themselves, their hands, and
//! the things around them. All of it runs on one core of the processor; every point is brought
//! back to the picture (in its pixels) before anything is made of it.
use super::{aim::Eyes, hands::Hand};
use crate::speaker_id::normalised;
use eframe::egui::{pos2, vec2, Color32, ColorImage, Pos2, Rect, Vec2};
use ort::{
    session::{Session, SessionOutputs},
    value::Tensor,
};
use std::{
    borrow::Cow,
    path::Path,
    sync::{Arc, LazyLock, Mutex},
};

/// Where a model lies on Hugging Face (one fixed version), its file here, its size and its
/// SHA-256.
pub(super) type Model = (&'static str, &'static str, u64, &'static str);
const MODELS: [Model; 9] = [
    (
        "opencv/object_detection_nanodet/resolve/5bfd47077350a726ad440dd7bd1e1e35e8ebcfb2/object_detection_nanodet_2022nov.onnx",
        "object_detection_nanodet_2022nov.onnx",
        3800954,
        "4b82da9944b88577175ee23a459dce2e26e6e4be573def65b1055dc2d9720186",
    ),
    (
        "opencv/face_detection_yunet/resolve/3cc26e7f1014a5ee5d74a42acee58bafc9d0a310/face_detection_yunet_2023mar.onnx",
        "face_detection_yunet_2023mar.onnx",
        232589,
        "8f2383e4dd3cfbb4553ea8718107fc0423210dc964f9f4280604804ed2552fa4",
    ),
    (
        "opencv/face_recognition_sface/resolve/3d7082438a6e4551e840c9b2bb60b71e8da4b524/face_recognition_sface_2021dec.onnx",
        "face_recognition_sface_2021dec.onnx",
        38696353,
        "0ba9fbfa01b5270c96627c4ef784da859931e02f04419c829e83484087c34e79",
    ),
    (
        "opencv/pose_estimation_mediapipe/resolve/8cd55743af63a8578effaf144a68cb58f6450fe9/pose_estimation_mediapipe_2023mar.onnx",
        "pose_estimation_mediapipe_2023mar.onnx",
        5557238,
        "9d89c599319a18fb7d2e28451a883476164543182bafca5f09eb2cf767ed2f3f",
    ),
    (
        "opencv/palm_detection_mediapipe/resolve/233e619dcea1759bf6de707b9b904fe30881ea55/palm_detection_mediapipe_2023feb.onnx",
        "palm_detection_mediapipe_2023feb.onnx",
        3905734,
        "78ff51c38496b7fc8b8ebdb6cc8c1abb02fa6c38427c6848254cdaba57fcce7c",
    ),
    (
        "opencv/handpose_estimation_mediapipe/resolve/4b2a0b446e5cf2f11fb6b2c7251091c035d2c1f7/handpose_estimation_mediapipe_2023feb.onnx",
        "handpose_estimation_mediapipe_2023feb.onnx",
        4099621,
        "db0898ae717b76b075d9bf563af315b29562e11f8df5027a1ef07b02bef6d81c",
    ),
    // D-FINE-S, taught on Objects365: 365 kinds of everyday things.
    (
        "onnx-community/dfine_s_obj365-ONNX/resolve/a61e4cdfe4f9d3188a305d91e37dbf38688ffbb8/onnx/model.onnx",
        "dfine_s_obj365.onnx",
        42123225,
        "372feaa33ac6ba67d7df8589628f6abc395b3c6981c4edc70dfcfe2949751120",
    ),
    (
        "Tau-J/RTMPose/resolve/cd4d7095f5cfc9cfc4f46289bee91ea4a1e1d9fd/rtmposev1/onnx_sdk/rtmdet_nano_8xb32-300e_hand-267f9c8f.zip",
        "rtmdet_nano_8xb32-300e_hand-267f9c8f.zip",
        3840129,
        "9c0370a43c02b2fe42b4382aba7383d97cfa3ed35623b655cac4f0c25cfde402",
    ),
    // The larger of Google's two hand readers. It takes twice as long, and is wrong half as often
    // about how far the thumb is from the finger.
    (
        "madihoang0310/rfy-hand-landmarker-full-onnx/resolve/68bff5eed59728fbb0346f243c2ba0fbf5f58ca9/hand_landmarks_detector_full.onnx",
        "hand_landmarks_detector_full.onnx",
        10903307,
        "df3a290ce352688c66a9783a77b0567966abbfddee4673bac90e0e035cbf3aa2",
    ),
];
/// D-FINE-L finds a third more of the small things than its little brother, for twice the work and
/// 150 MB more. (Measured on 520 public pictures.)
pub(super) const FINER: Model = (
    "onnx-community/dfine_l_obj365-ONNX/resolve/32323e9a0c74b22803a2ad5b315a8fed61801e6a/onnx/model.onnx",
    "dfine_l_obj365.onnx",
    125936360,
    "cd0dfa92a2e0e2ab3d4a7c2e6252ebc094aa77b67f2f9dc1a010dd350a9a2f3e",
);
/// The net in the last but one of them, which comes packed.
const PACKED: &str = "20230831/rtmdet_onnx/rtmdet_nano_8xb32-300e_hand-267f9c8f/end2end.onnx";

/// Fetches what is not here yet.
pub(super) async fn fetch(dir: &Path, models: &[Model], what: &str, report: &(dyn Fn(String) + Sync)) -> Result<(), String> {
    let http = reqwest::Client::builder().connect_timeout(std::time::Duration::from_secs(8)).build().map_err(|e| e.to_string())?;
    for (path, file, size, hash) in models {
        crate::installer::fetch(&http, (&format!("https://huggingface.co/{path}"), *size, hash), &dir.join(file), what, report).await?;
    }
    Ok(())
}

pub(super) async fn prepare(dir: &Path, report: &(dyn Fn(String) + Sync)) -> Result<(), String> {
    let (needed, better) = MODELS.split_at(7);
    fetch(dir, needed, "vision models", report).await.map_err(|e| {
        tracing::warn!("[camera] {e}");
        "Vision models unavailable. Check your connection.".to_string()
    })?;
    // (Offline after an update that brings them, he finds and reads hands with the others alone.)
    for model in better {
        if let Err(e) = fetch(dir, std::slice::from_ref(model), "vision models", report).await {
            tracing::warn!("[camera] He does without {} for now: {e}", model.1);
        }
    }
    Ok(())
}

/// The kinds of things he knows, in the order his detector numbers them (Objects365's), each
/// with the other names people have for it. The first one is no thing at all.
static THINGS: LazyLock<Vec<Vec<&'static str>>> =
    LazyLock::new(|| include_str!("../assets/things.txt").lines().map(|line| line.split([';', ',']).collect()).collect());
pub(super) const PERSON: &str = "person";

/// The kind of thing a word means ("Handy", "cell phone": "phone").
pub(super) fn thing(word: &str) -> Option<&'static str> {
    let known = &THINGS[1..];
    known.iter().find(|names| names[0] == word).or_else(|| known.iter().find(|names| names.contains(&word))).map(|names| names[0])
}

/// One look at a picture. All points and lengths are in its pixels.
#[derive(Clone, Default)]
pub struct Look {
    pub size: Vec2,
    pub people: Vec<Person>,
    pub hands: Vec<Hand>,
    /// Too dark (or covered) to tell anything by.
    pub dark: bool,
    /// When he looked (milliseconds of the session).
    pub at: u64,
    /// Somebody besides Sir is here, or was a moment ago: a hand has to be his for sure.
    pub company: bool,
}

impl Look {
    /// Whose hand that is, and whether his arm says so: the one whose face is nearest, in heights of
    /// that face. In company what speaks for each of them is added up: how near one of his arms ends
    /// to the hand's wrist, how near his face is, and against him that both his wrists are seen
    /// elsewhere. Where nobody is clearly ahead it is nobody's. (Two people side by side, put together
    /// from public pictures: of 129 hands 115 went to the right one and 3 to the wrong one. Where the
    /// hand is right beside the other's face it is 69 and 4 of 95; by the nearest face it was 64 and 31.)
    pub(super) fn whose(&self, hand: &Hand) -> Option<(usize, bool)> {
        let face = |person: &Person| {
            let (centre, size) = person.face.map_or((person.rect.center_top(), person.rect.width() * 0.5), |face| (face.center(), face.height()));
            centre.distance(hand.palm()) / size.max(1.)
        };
        if !self.company {
            return self.people.iter().map(face).enumerate().min_by(|a, b| a.1.total_cmp(&b.1)).map(|(who, _)| (who, false));
        }
        // (1 at the hand's wrist, 0 from somewhat more than a hand on.)
        let arm = |person: &Person| {
            let wrists: Vec<Pos2> = person.body.iter().flat_map(|body| [15, 16].into_iter().filter_map(|n| body.point(n))).collect();
            let far = wrists.iter().map(|at| at.distance(hand.points[0]) / hand.long()).fold(f32::INFINITY, f32::min);
            match 1. - far / 1.2 {
                near if near > 0. => near,
                _ if wrists.len() == 2 => -0.25,
                _ => 0.,
            }
        };
        let speaks = |(who, person)| {
            let arm = arm(person);
            (who, 4. * arm - face(person).clamp(0.1, 8.).ln(), arm)
        };
        let mut all: Vec<(usize, f32, f32)> = self.people.iter().enumerate().map(speaks).collect();
        all.sort_by(|a, b| b.1.total_cmp(&a.1));
        let (who, most, arm) = *all.first()?;
        // (Somebody who has gone out of the picture has hands as well.)
        let (next, other) = (all.get(1).map_or(-1.25, |one| one.1), all[1..].iter().fold(0., |most: f32, one| most.max(one.2)));
        (most - next > 0.7).then_some((who, arm - other > 0.25))
    }
}

#[derive(Clone)]
pub struct Person {
    pub rect: Rect,
    pub score: f32,
    pub face: Option<Rect>,
    pub eyes: Option<Eyes>,
    /// The face as numbers, where it was read (`Want::names`) and stands clear enough.
    pub print: Vec<f32>,
    pub body: Option<Body>,
}

#[derive(Clone)]
pub struct Thing {
    pub name: &'static str,
    pub rect: Rect,
    pub score: f32,
}

/// MediaPipe's 33 points of a body, each with how surely it is seen (0 to 1).
#[derive(Clone)]
pub struct Body(pub [(Pos2, f32); 33]);

impl Body {
    pub fn point(&self, n: usize) -> Option<Pos2> {
        let (at, sure) = self.0[n];
        (sure > 0.55).then_some(at)
    }

    /// Between the shoulders, and how wide they are: turned sideways they look narrow, so the
    /// way up to the nose counts as well.
    pub fn shoulders(&self) -> Option<(Pos2, f32)> {
        let (left, right) = (self.point(11)?, self.point(12)?);
        let middle = left + (right - left) * 0.5;
        let neck = self.point(0).map_or(0., |nose| nose.distance(middle));
        Some((middle, left.distance(right).max(neck * 1.25)))
    }

    /// A bent leg with a level thigh is evidence for sitting. Hip and knee have to be seen, so a
    /// desk that hides them gives no false posture.
    pub fn standing(&self) -> Option<bool> {
        let mut observed = None;
        for side in 0..2 {
            let (Some(shoulder), Some(hip), Some(knee)) = (self.point(11 + side), self.point(23 + side), self.point(25 + side)) else { continue };
            let torso = hip - shoulder;
            // (Lying down, or seen from above.)
            if torso.y < torso.x.abs() {
                continue;
            }
            let length = (knee - hip).dot(torso) / torso.length_sq();
            let standing = if length > 0.56 {
                true
            } else if (-0.25..0.37).contains(&length) {
                false
            } else {
                continue;
            };
            if observed.is_some_and(|s| s != standing) {
                return None;
            }
            observed = Some(standing);
        }
        observed
    }
}

/// What this look is for.
#[derive(Clone, Copy, Default)]
pub(super) struct Want {
    /// Someone's face has to be read.
    pub names: bool,
    pub hands: Hands,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Hands {
    #[default]
    None,
    /// The ones about each head: where a hand is raised.
    Near,
    /// Every one in the picture.
    All,
}

/// The sizes his detector reads a part of the picture at: all of it as a rule, small and far
/// things too for twice the work, or a head alone.
pub(super) const WIDE: [usize; 2] = [640, 384];
pub(super) const CLOSELY: [usize; 2] = [640, 640];
pub(super) const HEAD: [usize; 2] = [384, 384];

/// Where the last look found bodies and hands. The next one starts there.
#[derive(Default)]
pub(super) struct Found {
    bodies: Vec<Place>,
    hands: Vec<Held>,
    looks: usize,
}

/// A hand he follows: where it was, which way it went, in how many looks he has not seen it, and
/// how sure he has been of it in the last ones.
#[derive(Clone, Copy)]
pub(super) struct Held {
    place: Place,
    way: Vec2,
    lost: u8,
    sure: f32,
}

/// How sure he is of a hand he finds, and of one he knows already: a quick one is a blur.
const NEW: f32 = 0.6;
const KNOWN: f32 = 0.3;
/// So many looks a hand he lost is looked for where it was.
const LOST: u8 = 6;

/// A square of the picture about something, turned so that it stands upright.
#[derive(Clone, Copy, Debug)]
pub(super) struct Place {
    centre: Pos2,
    up: Vec2,
    span: f32,
}

impl Place {
    pub(super) fn upright(centre: Pos2, span: f32) -> Self {
        Self { centre, up: vec2(0., -1.), span }
    }

    /// All of a picture.
    pub(super) fn whole(size: Vec2) -> Self {
        Self::upright((size * 0.5).to_pos2(), size.max_elem())
    }

    /// All of a picture as from twice as far: a hand right before the camera is no palm to its
    /// finder otherwise (of those that fill the picture it found 39 in a hundred, so 77).
    pub(super) fn wide(size: Vec2) -> Self {
        Self::upright((size * 0.5).to_pos2(), size.max_elem() * 2.)
    }

    /// Whether another place shows much the same.
    pub(super) fn like(&self, other: &Self) -> bool {
        self.near(other) && (0.75..1.33).contains(&(self.span / other.span))
    }

    pub(super) fn rect(&self) -> Rect {
        Rect::from_center_size(self.centre, Vec2::splat(self.span))
    }

    fn near(&self, other: &Self) -> bool {
        self.centre.distance(other.centre) < self.span.min(other.span) * 0.4
    }

    fn crop(self, size: usize) -> Crop {
        let turned = Crop { origin: Pos2::ZERO, dx: vec2(-self.up.y, self.up.x).normalized() * (self.span / size as f32) };
        let half = size as f32 * 0.5;
        Crop { origin: self.centre - turned.at(half, half).to_vec2(), ..turned }
    }
}

pub(super) struct Engine {
    people: Session,
    faces: Session,
    identity: Session,
    pose: Session,
    things: Session,
    /// The finer finder of things, once it is open and quick enough here.
    finer: std::sync::mpsc::Receiver<Session>,
    pub(super) fine: bool,
    /// (The thread that follows Sir's hand reads with them as well.)
    pub(super) hands: Arc<HandNets>,
}

/// What finds and reads hands.
pub(super) struct HandNets {
    palms: Mutex<Session>,
    /// Reads those he knows already, and once more for those he looks for: the hand that steers
    /// waits for no search.
    hands: [Mutex<Session>; 2],
    /// Finds all of a hand where the first sees no palm: from the side, from behind, with a
    /// finger to the lens. (None: it could not be fetched yet.)
    whole: Option<Mutex<Session>>,
}

/// The hands read in a picture, and where each is.
#[derive(Default)]
struct Read(Vec<Hand>, Vec<Held>);

struct Proposal {
    score: f32,
    rect: Rect,
    points: [Pos2; 7],
}

pub(super) fn overlap(a: Rect, b: Rect) -> f32 {
    let intersection = a.intersect(b);
    if !intersection.is_positive() {
        return 0.;
    }
    intersection.area() / (a.area() + b.area() - intersection.area()).max(f32::EPSILON)
}

fn suppress(mut boxes: Vec<Proposal>, threshold: f32) -> Vec<Proposal> {
    boxes.sort_unstable_by(|a, b| b.score.total_cmp(&a.score));
    let mut kept: Vec<Proposal> = Vec::new();
    for p in boxes {
        if p.rect.is_positive() && !kept.iter().any(|k| overlap(k.rect, p.rect) > threshold) {
            kept.push(p);
            if kept.len() == 16 {
                break;
            }
        }
    }
    kept
}

// A similarity transform from model pixels to camera pixels. Preserves aspect
// ratio for square inputs and removes head roll before comparing faces.
#[derive(Clone, Copy)]
struct Crop {
    origin: Pos2,
    dx: Vec2,
}

impl Crop {
    fn square(rect: Rect, size: usize) -> Self {
        let span = rect.width().max(rect.height());
        Self { origin: rect.center() - Vec2::splat(span * 0.5), dx: vec2(span / size as f32, 0.) }
    }

    fn at(self, x: f32, y: f32) -> Pos2 {
        self.origin + self.dx * x + vec2(-self.dx.y, self.dx.x) * y
    }

    fn face(points: &[Pos2]) -> Option<Self> {
        // Five standard SFace reference landmarks in its 112 px input.
        let reference = [pos2(38.2946, 51.6963), pos2(73.5318, 51.5014), pos2(56.0252, 71.7366), pos2(41.5493, 92.3655), pos2(70.7299, 92.2041)];
        let centre = |p: &[Pos2]| p.iter().fold(Vec2::ZERO, |v, p| v + p.to_vec2()) / 5.;
        let (src, dst) = (centre(&points[..5]), centre(&reference));
        let (mut dir, mut energy) = (Vec2::ZERO, 0.);
        for (p, r) in points.iter().zip(reference) {
            let (s, t) = (p.to_vec2() - src, r.to_vec2() - dst);
            dir += vec2(t.dot(s), t.x * s.y - t.y * s.x);
            energy += t.length_sq();
        }
        let dx = dir / energy;
        if !dx.is_finite() || dx.length() < 0.36 {
            return None;
        }
        let origin = Self { origin: src.to_pos2(), dx }.at(-dst.x, -dst.y);
        Some(Self { origin, dx })
    }
}

fn pixel(image: &ColorImage, p: Pos2) -> [f32; 3] {
    let [w, h] = image.size;
    if p.x < 0. || p.y < 0. || p.x >= (w - 1) as f32 || p.y >= (h - 1) as f32 {
        return [0.; 3];
    }
    let i = p.y as usize * w + p.x as usize;
    let (a, b) = (p.x.fract(), p.y.fract());
    let row = |index: usize, k: usize| (1. - a) * image.pixels[index][k] as f32 + a * image.pixels[index + 1][k] as f32;
    std::array::from_fn(|k| (1. - b) * row(i, k) + b * row(i + w, k))
}

fn infer<'a>(net: &'a mut Session, image: &ColorImage, crop: Crop, size: usize) -> ort::Result<SessionOutputs<'a>> {
    let mut input = vec![0.; size * size * 3];
    // MediaPipe's nets take a picture pixel by pixel, the others colour by colour.
    let pixels = matches!(size, 192 | 224 | 256);
    for y in 0..size {
        for x in 0..size {
            let index = y * size + x;
            let mut at = crop.at(x as f32, y as f32);
            if size == 224 {
                // (Beyond the edge of the picture a hand goes on, for its reader: cut off by the
                // black there, its fingers were read as bent. A palm is found better before black.)
                at = at.clamp(Pos2::ZERO, pos2(image.width() as f32 - 1.01, image.height() as f32 - 1.01));
            }
            let [r, g, b] = pixel(image, at);
            if pixels {
                input[index * 3..index * 3 + 3].copy_from_slice(&[r / 255., g / 255., b / 255.]);
                continue;
            }
            let channels = match size {
                320 | 416 => [(b - 103.53) / 57.375, (g - 116.28) / 57.12, (r - 123.675) / 58.395],
                640 => [b, g, r],
                _ => [r, g, b],
            };
            for (k, v) in channels.into_iter().enumerate() {
                input[k * size * size + index] = v;
            }
        }
    }
    if pixels {
        // (These nets learnt by daylight. What lies outside the picture is black and no measure.)
        let (sum, n) = input.iter().filter(|v| **v > 0.).fold((0., 0u32), |(sum, n), v| (sum + v, n + 1));
        let light = (0.43 * n as f32 / sum).min(4.);
        if light > 1.2 {
            input.iter_mut().for_each(|v| *v = (*v * light).min(1.));
        }
    }
    let dims = if pixels { [1, size, size, 3] } else { [1, 3, size, size] };
    net.run(ort::inputs![Tensor::from_array((dims, input))?])
}

fn tensor<'a>(outputs: &'a SessionOutputs<'_>, index: usize) -> ort::Result<&'a [f32]> {
    Ok(outputs[index].try_extract_tensor::<f32>()?.1)
}

fn sigmoid(x: f32) -> f32 {
    1. / (1. + (-x).exp())
}

fn distance(logits: &[f32]) -> f32 {
    let max = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let (mut sum, mut weighted) = (0., 0.);
    for (i, &v) in logits.iter().enumerate() {
        let prob = (v - max).exp();
        sum += prob;
        weighted += i as f32 * prob;
    }
    weighted / sum
}

/// NanoDet, for the people alone (the first of its 80 classes).
fn people(net: &mut Session, image: &ColorImage, bounds: Rect) -> ort::Result<Vec<Proposal>> {
    let crop = Crop::square(bounds, 416);
    let out = infer(net, image, crop, 416)?;
    let mut boxes = Vec::new();
    for (layer, step) in [8, 16, 32].into_iter().enumerate() {
        let classes = tensor(&out, layer)?;
        let offsets = tensor(&out, layer + 3)?;
        let stride = step as f32;
        for (i, scores) in classes.chunks_exact(80).enumerate() {
            let score = scores[0];
            if score < 0.39 {
                continue;
            }
            let x = ((i % (416 / step)) as f32 + 0.5) * stride - 0.5;
            let y = ((i / (416 / step)) as f32 + 0.5) * stride - 0.5;
            let [l, t, r, b] = [0, 8, 16, 24].map(|j| distance(&offsets[32 * i + j..32 * i + j + 8]) * stride);
            let rect = Rect::from_min_max(crop.at(x - l, y - t), crop.at(x + r, y + b)).intersect(bounds);
            boxes.push(Proposal { score, rect, points: Default::default() });
        }
    }
    Ok(suppress(boxes, 0.5))
}

fn faces(net: &mut Session, image: &ColorImage, bounds: Rect) -> ort::Result<Vec<Proposal>> {
    let crop = Crop::square(bounds, 640);
    let out = infer(net, image, crop, 640)?;
    let mut boxes = Vec::new();
    for (layer, step) in [8, 16, 32].into_iter().enumerate() {
        let (class, object) = (tensor(&out, layer)?, tensor(&out, layer + 3)?);
        let (offsets, keys) = (tensor(&out, layer + 6)?, tensor(&out, layer + 9)?);
        let stride = step as f32;
        for (i, (&a, &b)) in class.iter().zip(object).enumerate() {
            let score = (a * b).sqrt();
            if score < 0.78 {
                continue;
            }
            let (x, y) = ((i % (640 / step)) as f32, (i / (640 / step)) as f32);
            let centre = crop.at((x + offsets[i * 4]) * stride, (y + offsets[i * 4 + 1]) * stride);
            let size = vec2(offsets[i * 4 + 2].exp(), offsets[i * 4 + 3].exp()) * stride * crop.dx.x;
            let mut points = [Pos2::ZERO; 7];
            for (j, point) in points.iter_mut().take(5).enumerate() {
                *point = crop.at((x + keys[i * 10 + j * 2]) * stride, (y + keys[i * 10 + j * 2 + 1]) * stride);
            }
            boxes.push(Proposal { score, rect: Rect::from_center_size(centre, size).intersect(bounds), points });
        }
    }
    Ok(suppress(boxes, 0.3))
}

/// The palms in a square of the picture: each one's box and its seven points (the wrist first,
/// the root of the middle finger third).
fn palms(net: &mut Session, image: &ColorImage, place: Place) -> ort::Result<Vec<Place>> {
    let crop = place.crop(192);
    let out = infer(net, image, crop, 192)?;
    let (boxes, scores) = (tensor(&out, 0)?, tensor(&out, 1)?);
    let mut found = Vec::new();
    for (i, &score) in scores.iter().enumerate() {
        let score = sigmoid(score);
        if score < 0.6 {
            continue;
        }
        // Two anchors in each square of a 24 grid, then six in each of a 12 grid.
        let (cell, grid) = if i < 1152 { (i / 2, 24) } else { ((i - 1152) / 6, 12) };
        let anchor = vec2((cell % grid) as f32 + 0.5, (cell / grid) as f32 + 0.5) * (192. / grid as f32);
        let value = &boxes[i * 18..i * 18 + 18];
        let at = |n: usize| pos2(anchor.x + value[n], anchor.y + value[n + 1]);
        found.push(Proposal { score, rect: Rect::from_center_size(at(0), vec2(value[2], value[3])), points: std::array::from_fn(|k| at(4 + 2 * k)) });
    }
    Ok(suppress(found, 0.3)
        .into_iter()
        .map(|palm| {
            let [centre, wrist, middle] = [palm.rect.center(), palm.points[0], palm.points[2]].map(|p| crop.at(p.x, p.y));
            let up = (middle - wrist).normalized();
            let size = palm.rect.size().max_elem() * crop.dx.length();
            // The whole hand, fingers and all, from its palm (MediaPipe's own measures).
            Place { centre: centre + up * size * 0.5, up, span: size * 2.6 }
        })
        .collect())
}

/// The hands in `place`, each with room about it for its reader. How they lie is not known.
fn whole(net: &mut Session, image: &ColorImage, place: Place) -> ort::Result<Vec<Place>> {
    let crop = place.crop(320);
    let out = infer(net, image, crop, 320)?;
    let hands = tensor(&out, 0)?.chunks_exact(5).filter(|hand| hand[4] > 0.3);
    Ok(hands.map(|hand| Place::upright(crop.at((hand[0] + hand[2]) / 2., (hand[1] + hand[3]) / 2.), (hand[2] - hand[0]).max(hand[3] - hand[1]) * crop.dx.length() * 1.5)).collect())
}

/// The hand at `place`, and where to look for it next time. None: he is less sure of it than
/// `least`.
fn hand(net: &mut Session, image: &ColorImage, place: Place, least: f32) -> ort::Result<Option<(Hand, Place)>> {
    let crop = place.crop(224);
    let out = infer(net, image, crop, 224)?;
    let (flat, sure, right, solid) = (tensor(&out, 0)?, tensor(&out, 1)?[0], tensor(&out, 2)?[0], tensor(&out, 3)?);
    if sure < least {
        return Ok(None);
    }
    let points: [Pos2; 21] = std::array::from_fn(|i| crop.at(flat[i * 3], flat[i * 3 + 1]));
    let solid = std::array::from_fn(|i| [solid[i * 3], solid[i * 3 + 1], solid[i * 3 + 2]]);
    let hand = Hand { sure, ..Hand::read(points, &solid, right > 0.5, vec2(image.width() as f32, image.height() as f32)) };
    // Where to look next is measured along the hand, by the wrist, the palm and the fingers' lower
    // joints: measured by the finger tips, it grew and shrank with every finger he moved until the
    // hand was lost.
    let [wrist, first, middle, ring] = [0, 5, 9, 13].map(|i| points[i].to_vec2());
    let up = (((first + ring) * 0.5 + middle) * 0.5 - wrist).normalized();
    let side = vec2(-up.y, up.x);
    let mut reach = Rect::NOTHING;
    for i in [0, 1, 2, 3, 5, 6, 9, 10, 13, 14, 17, 18] {
        let point = points[i].to_vec2();
        reach.extend_with(pos2(point.dot(side), point.dot(up)));
    }
    let centre = (side * reach.center().x + up * (reach.center().y + reach.height() * 0.1)).to_pos2();
    Ok(up.is_finite().then_some((hand, Place { centre, up, span: reach.size().max_elem() * 2.15 })))
}

/// The body at `place`, and where to look for it next time. None: there is none.
fn body(net: &mut Session, image: &ColorImage, place: Place) -> ort::Result<Option<(Body, Place)>> {
    let crop = place.crop(256);
    let out = infer(net, image, crop, 256)?;
    let (points, sure) = (tensor(&out, 0)?, tensor(&out, 1)?[0]);
    if sure < 0.5 {
        return Ok(None);
    }
    let at = |n: usize| crop.at(points[n * 5], points[n * 5 + 1]);
    let body = Body(std::array::from_fn(|n| (at(n), sigmoid(points[n * 5 + 3].min(points[n * 5 + 4])))));
    // The last points but one: the middle of the body, and one straight above it on the circle
    // that holds all of it.
    let (middle, rim) = (at(33), at(34));
    let next = Place { centre: middle, up: (rim - middle).normalized(), span: middle.distance(rim) * 2.5 };
    Ok(Some((body, next)))
}

/// How long this thread has worked so far, whatever else runs beside it. (Windows counts that in
/// steps too coarse for one look: there it is the clock on the wall.)
fn worked() -> std::time::Duration {
    #[cfg(unix)]
    {
        let mut time = libc::timespec { tv_sec: 0, tv_nsec: 0 };
        if unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut time) } == 0 {
            return std::time::Duration::new(time.tv_sec as u64, time.tv_nsec as u32);
        }
    }
    static START: std::sync::LazyLock<std::time::Instant> = std::sync::LazyLock::new(std::time::Instant::now);
    START.elapsed()
}

/// Whether this processor reads a hand with that net in less than half the time to the next
/// picture. (One look in time settles it: a busy PC only makes others slow.)
fn keeps_up(net: ort::Result<Session>) -> bool {
    let Ok(mut net) = net else { return false };
    let picture = ColorImage::new([224, 224], Color32::GRAY);
    let crop = Place { centre: pos2(112., 112.), up: vec2(0., -1.), span: 224. }.crop(224);
    let mut look = || {
        let began = worked();
        infer(&mut net, &picture, crop, 224).is_ok().then(|| worked() - began)
    };
    let mut best = std::time::Duration::MAX;
    for _ in 0..40 {
        let Some(took) = look() else { return false };
        best = best.min(took);
        if best.as_millis() < 14 {
            break;
        }
    }
    tracing::info!("[camera] The larger hand reader takes {:.1} ms a look", best.as_secs_f32() * 1000.);
    best.as_millis() < 14
}

/// A net as he opens each of them: it works on one core and keeps no memory for its own.
fn builder() -> ort::Result<ort::session::builder::SessionBuilder> {
    Ok(crate::config::lean(Session::builder(crate::config::ort_env()?)?).with_intra_threads(1).unwrap_or_else(|e| e.recover()))
}

/// The finer finder of things, where the PC has the room and the time for it: opened beside the
/// watching, which has long begun with the smaller one.
fn finer(file: std::path::PathBuf) -> std::sync::mpsc::Receiver<Session> {
    let there = file.is_file();
    let (ready, finer) = std::sync::mpsc::channel();
    let open = move || {
        crate::platform::lower_thread_priority();
        let Ok(mut net) = builder().and_then(|mut b| b.commit_from_file(file)) else { return };
        let picture = ColorImage::new([64, 36], Color32::GRAY);
        let mut look = || {
            let began = worked();
            things_by(&mut net, &picture, Rect::from_min_size(Pos2::ZERO, vec2(64., 36.)), WIDE).is_ok().then(|| worked() - began)
        };
        let Some(best) = [look(), look()].into_iter().flatten().min() else { return };
        tracing::info!("[camera] The finer finder of things takes {} ms a look", best.as_millis());
        // (The pace of the looks follows their cost, so it stays the same share of one core. On a
        // busy PC a look takes half as long again.)
        if best.as_millis() < 1200 {
            let _ = ready.send(net);
        }
    };
    if there && !crate::hud_feel::game_on_screen() && crate::vram_guard::free_memory() > 6 << 30 {
        let _ = std::thread::Builder::new().name("jai-finder".into()).spawn(open);
    }
    finer
}

impl Engine {
    pub(super) fn load(dir: &Path) -> ort::Result<Self> {
        let open = |i: usize| -> ort::Result<Session> { builder()?.commit_from_file(dir.join(MODELS[i].1)) };
        let packed = std::fs::read(dir.join(MODELS[7].1)).unwrap_or_default();
        let whole = crate::docs::zip_entry(&packed, PACKED).map(|net| builder()?.commit_from_memory(&net)).transpose()?;
        let reader = if keeps_up(open(8)) { 8 } else { 5 };
        let hands = HandNets { palms: Mutex::new(open(4)?), hands: [Mutex::new(open(reader)?), Mutex::new(open(reader)?)], whole: whole.map(Mutex::new) };
        // (Taught on Sir's own hands: numbers that are his, and stay on this PC.)
        if !cfg!(test) && super::hands::learnt(Some(&dir.join("my_hands.bin"))) {
            tracing::info!("[camera] He knows Sir's own hands");
        }
        Ok(Self { people: open(0)?, faces: open(1)?, identity: open(2)?, pose: open(3)?, things: open(6)?, finer: finer(dir.join(FINER.1)), fine: false, hands: Arc::new(hands) })
    }

    /// The faces alone, while a hand steers: they take less than the time to the next picture.
    /// Whether they are those of the `people` of the last look, and no others. Then each is where
    /// it is now.
    pub(super) fn still_there(&mut self, image: &ColorImage, people: &mut [Person]) -> ort::Result<bool> {
        let bounds = Rect::from_min_size(Pos2::ZERO, vec2(image.width() as f32, image.height() as f32));
        let found = faces(&mut self.faces, image, bounds)?;
        let same = |person: &Person, face: &Proposal| person.face.is_some_and(|known| known.center().distance(face.rect.center()) < known.height() * 0.8);
        let (known, whose): (usize, Vec<_>) = (people.iter().filter(|person| person.face.is_some()).count(), found.iter().filter_map(|face| people.iter().position(|person| same(person, face))).collect());
        if known == 0 || known != found.len() || whose.len() != known {
            return Ok(false);
        }
        for (i, face) in whose.into_iter().zip(found) {
            (people[i].face, people[i].eyes) = (Some(face.rect), Eyes::of(&face.points[..5]));
        }
        Ok(true)
    }

    /// His face alone and close up, where it is known to be: how high it is and its points, a few
    /// thousandths of its height sure. None: it is not there any more.
    pub(super) fn face(&mut self, image: &ColorImage, person: &mut Person) -> ort::Result<Option<(f32, [Pos2; 7])>> {
        let whole = Rect::from_min_size(Pos2::ZERO, vec2(image.width() as f32, image.height() as f32));
        let Some(known) = person.face else { return Ok(None) };
        // (Never cut at the picture's edge: a face near the camera would come out larger than the net knows.)
        let near = Rect::from_center_size(known.center(), Vec2::splat(known.height() * 2.4));
        let away = |face: &Proposal| face.rect.center().distance(known.center());
        let Some(face) = faces(&mut self.faces, image, near)?.into_iter().min_by(|a, b| away(a).total_cmp(&away(b))).filter(|face| away(face) < known.height() * 0.8) else { return Ok(None) };
        (person.face, person.eyes) = (Some(face.rect.intersect(whole)), Eyes::of(&face.points[..5]));
        Ok(Some((face.rect.height(), face.points)))
    }

    pub(super) fn look(&mut self, image: &ColorImage, want: Want, found: &mut Found) -> ort::Result<Look> {
        let size = vec2(image.width() as f32, image.height() as f32);
        let bounds = Rect::from_min_size(Pos2::ZERO, size);
        if dark(image) {
            *found = Found::default();
            return Ok(Look { size, dark: true, ..Look::default() });
        }
        let mut seen: Vec<Person> = people(&mut self.people, image, bounds)?.into_iter().map(|p| Person { rect: p.rect, score: p.score, face: None, eyes: None, print: Vec::new(), body: None }).collect();
        for face in faces(&mut self.faces, image, bounds)?.into_iter().take(6) {
            let at = face.rect.center();
            let whose = seen.iter().enumerate().filter(|(_, p)| p.face.is_none() && p.rect.contains(at)).min_by(|(_, a), (_, b)| a.rect.area().total_cmp(&b.rect.area())).map(|(i, _)| i);
            let i = whose.unwrap_or_else(|| {
                // A face alone, close to the camera: the head and the shoulders about it.
                let (w, h) = (face.rect.width(), face.rect.height());
                let rect = Rect::from_min_max(face.rect.min - vec2(w * 0.8, h * 0.5), face.rect.max + vec2(w * 0.8, h * 1.5)).intersect(bounds);
                seen.push(Person { rect, score: face.score, face: None, eyes: None, print: Vec::new(), body: None });
                seen.len() - 1
            });
            (seen[i].face, seen[i].eyes) = (Some(face.rect), Eyes::of(&face.points[..5]));
            if let Some(aligned) = Crop::face(&face.points).filter(|_| want.names) {
                let output = infer(&mut self.identity, image, aligned, 112)?;
                seen[i].print = normalised(tensor(&output, 0)?.to_vec());
            }
        }
        let known = std::mem::take(&mut found.bodies);
        let (several, faces): (bool, Vec<Rect>) = (seen.len() > 1, seen.iter().filter_map(|person| person.face).collect());
        for person in seen.iter_mut().take(4) {
            // (Of two people side by side it reads the neighbour's body every other time: his is the
            // one with the nose in his face.)
            let his = |body: &Body| {
                let nose = body.0[0].0;
                !several || person.face.map_or_else(|| !faces.iter().any(|face| face.contains(nose)), |face| face.center().distance(nose) < face.height() * 0.6)
            };
            let guess = person.stands();
            let place = known.iter().find(|p| p.near(&guess)).copied();
            let mut read = body(&mut self.pose, image, place.unwrap_or(guess))?;
            if let (None, Some((_, better))) = (place, &read) {
                // (The first guess is rough. The second look stands where the first one points.)
                read = body(&mut self.pose, image, *better)?.or(read);
            }
            if read.as_ref().is_some_and(|(body, _)| !his(body)) {
                read = body(&mut self.pose, image, guess)?.filter(|(body, _)| his(body));
            }
            if let Some((body, next)) = read.filter(|(_, next)| next.span.is_finite() && next.span > 40.) {
                person.body = Some(body);
                found.bodies.push(next);
            }
        }
        // (In the whole picture a hand across the room is too small to be found: of 98 raised ones
        // 21, about the head 50 of the 50 whose face he saw. It is searched as well when all are
        // asked for, or nobody is there but perhaps a hand held into the camera.)
        let mut about: Vec<Place> = seen.iter().take(3).map(Person::reach).collect();
        if want.hands == Hands::All || about.is_empty() {
            about.push(Place::whole(size));
        }
        let most = match want.hands {
            Hands::None => 0,
            Hands::Near => 2,
            Hands::All => 4,
        };
        let mut hands = Vec::new();
        if most > 0 {
            let nets = &self.hands;
            hands = nets.known(image, &mut found.hands)?;
            let enough = |hands: &[Hand]| hands.len() >= most;
            nets.find(image, &mut found.hands, &mut hands, &about, By::Palm, enough)?;
            if want.hands == Hands::All {
                nets.find(image, &mut found.hands, &mut hands, &about, By::Whole(&seen, found.looks), enough)?;
                found.looks += 1;
            }
        }
        Ok(Look { size, people: seen, hands, ..Look::default() })
    }

    /// The things in this part of the picture.
    pub(super) fn things(&mut self, image: &ColorImage, part: Rect, size: [usize; 2]) -> ort::Result<Vec<Thing>> {
        if let Ok(finer) = self.finer.try_recv() {
            (self.things, self.fine) = (finer, true);
        }
        things_by(&mut self.things, image, part, size)
    }
}

fn things_by(net: &mut Session, image: &ColorImage, part: Rect, [w, h]: [usize; 2]) -> ort::Result<Vec<Thing>> {
    let mut input = vec![0.; w * h * 3];
    let step = part.size() / vec2(w as f32, h as f32);
    for y in 0..h {
        for x in 0..w {
            let colour = pixel(image, part.min + vec2(x as f32 + 0.5, y as f32 + 0.5) * step - vec2(0.5, 0.5));
            for (k, v) in colour.into_iter().enumerate() {
                input[k * w * h + y * w + x] = v / 255.;
            }
        }
    }
    let out = net.run(ort::inputs![Tensor::from_array(([1, 3, h, w], input))?])?;
    let (scores, boxes) = (tensor(&out, 0)?, tensor(&out, 1)?);
    let kinds = THINGS.len();
    let mut found: Vec<Thing> = Vec::new();
    for (scores, at) in scores.chunks_exact(kinds).zip(boxes.chunks_exact(4)) {
        let Some((kind, score)) = scores.iter().enumerate().skip(1).max_by(|a, b| a.1.total_cmp(b.1)) else { continue };
        let score = sigmoid(*score);
        if score > 0.3 {
            let rect = Rect::from_center_size(part.min + vec2(at[0], at[1]) * part.size(), vec2(at[2], at[3]) * part.size());
            found.push(Thing { name: THINGS[kind][0], rect: rect.intersect(part), score });
        }
    }
    found.sort_unstable_by(|a, b| b.score.total_cmp(&a.score));
    let mut kept: Vec<Thing> = Vec::new();
    for thing in found {
        // (The same thing under a second name, or twice, or a part of it: one cup of a
        // headset. Someone behind someone else is no part of them.)
        let same = |k: &Thing| {
            let both = k.rect.intersect(thing.rect);
            let part = both.is_positive() && both.area() > 0.75 * k.rect.area().min(thing.rect.area());
            overlap(k.rect, thing.rect) > if k.name == thing.name { 0.5 } else { 0.8 } || part && k.name == thing.name && thing.name != PERSON
        };
        if thing.rect.is_positive() && !kept.iter().any(same) {
            kept.push(thing);
        }
    }
    Ok(kept)
}

/// How a hand is looked for: by its palm (9 ms for a place), or by all of it (10 ms and up to
/// three readings), which finds one that shows no palm. A face looks like one to that, so it has
/// to know the people; and the number of the search, for the sides it is tried from in turn.
#[derive(Clone, Copy)]
pub(super) enum By<'a> {
    Palm,
    Whole(&'a [Person], usize),
}

impl Held {
    /// A hand found in an earlier picture joins those he has `known` since: one of these it may
    /// be, seen again, or a new one.
    pub(super) fn join(self, known: &mut Vec<Self>) {
        known.retain(|held| held.lost == 0 || !held.place.near(&self.place));
        if !known.iter().any(|held| held.place.near(&self.place)) {
            known.push(self);
        }
    }
}

impl HandNets {
    /// The hands he has `known`, each where it was or where it went on to (4 ms each: one that
    /// steers is read in every picture).
    pub(super) fn known(&self, image: &ColorImage, known: &mut Vec<Held>) -> ort::Result<Vec<Hand>> {
        let (net, mut read, mut lost) = (&self.hands[0], Read::default(), Vec::new());
        for held in std::mem::take(known) {
            // (Where it was, where it was going, and when it is missed for the first time with half
            // as much room again about it: of a hundred short misses 28 are none then.)
            let (went, had) = (held.way.length() > held.place.span * 0.08, read.0.len());
            let on = if went { Place { centre: held.place.centre + held.way, ..held.place } } else { held.place };
            let found = hand_at(net, image, held.place, KNOWN, &mut read)?
                || went && hand_at(net, image, on, KNOWN, &mut read)?
                || held.lost == 0 && hand_at(net, image, Place { span: on.span * 1.5, ..on }, KNOWN, &mut read)?;
            if !found && held.lost < LOST {
                lost.push(Held { lost: held.lost + 1, ..held });
            }
            // (A blurred hand is in doubt for a moment, a fold of his shirt always.)
            if let Some((hand, now)) = read.0.get_mut(had).zip(read.1.get_mut(had)) {
                now.sure = held.sure + (now.sure - held.sure) * 0.25;
                hand.sure = now.sure;
            }
        }
        *known = read.1;
        known.append(&mut lost);
        Ok(read.0)
    }

    /// Those that show themselves in `places`, besides the `hands` read in this picture already
    /// and until there are `enough`.
    pub(super) fn find(&self, image: &ColorImage, known: &mut Vec<Held>, hands: &mut Vec<Hand>, places: &[Place], by: By, enough: impl Fn(&[Hand]) -> bool) -> ort::Result<()> {
        let (held, mut lost): (Vec<Held>, Vec<Held>) = std::mem::take(known).into_iter().partition(|held| held.lost == 0);
        let mut read = Read(std::mem::take(hands), held);
        for place in places {
            if enough(&read.0) {
                break;
            }
            match by {
                By::Palm => {
                    let found = palms(&mut super::lock(&self.palms), image, *place)?;
                    for palm in found {
                        hand_at(&self.hands[1], image, palm, NEW, &mut read)?;
                    }
                }
                By::Whole(people, turn) => {
                    let up = lost.first().map_or(vec2(0., -1.), |held| held.place.up);
                    let Some(net) = &self.whole else { continue };
                    let found = whole(&mut super::lock(net), image, *place)?;
                    for found in found {
                        self.turned(image, found, up, turn, people, &mut read)?;
                    }
                }
            }
        }
        lost.retain(|held| !read.1.iter().any(|new| new.place.near(&held.place)));
        *hands = read.0;
        *known = read.1;
        known.append(&mut lost);
        Ok(())
    }

    /// Reads a hand of which he knows where it is, but not how it lies: first as it lay `before`,
    /// then upright or turned to a side, two of these in every `turn`. What he makes of it tells
    /// how it lies, and read so it has to be one, and not the face of one of these `people`.
    fn turned(&self, image: &ColorImage, found: Place, before: Vec2, turn: usize, people: &[Person], read: &mut Read) -> ort::Result<()> {
        const SIDES: [Vec2; 5] = [vec2(0., -1.), vec2(1., -1.), vec2(-1., -1.), vec2(1., 0.3), vec2(-1., 0.3)];
        let there = |place: &Place| place.centre.distance(found.centre) < found.span * 0.4;
        let is_face = |hand: &Hand| people.iter().filter_map(|person| person.face).any(|face| face.contains(hand.palm()));
        let others = (0..5).map(|i| SIDES[(i + turn * 2) % 5].normalized()).filter(|up| up.dot(before) < 0.9).take(2);
        for up in std::iter::once(before).chain(others) {
            if read.1.iter().any(|held| there(&held.place)) {
                break;
            }
            let tried = hand(&mut super::lock(&self.hands[1]), image, Place { up, ..found }, KNOWN)?;
            if let Some((_, next)) = tried.filter(|(hand, next)| there(next) && !is_face(hand)) {
                hand_at(&self.hands[1], image, next, NEW, read)?;
            }
        }
        Ok(())
    }
}

/// Reads the hand at `place`, unless it is one he has `read` already. Whether there is one.
fn hand_at(net: &Mutex<Session>, image: &ColorImage, place: Place, least: f32, read: &mut Read) -> ort::Result<bool> {
    let known = |place: &Place, read: &Read| read.1.iter().any(|held| held.place.near(place));
    if read.0.len() < 4 && !known(&place, read) {
        let Some((hand, next)) = hand(&mut super::lock(net), image, place, least)? else { return Ok(false) };
        if !known(&next, read) {
            read.1.push(Held { place: next, way: next.centre - place.centre, lost: 0, sure: hand.sure });
            read.0.push(hand);
        }
    }
    Ok(true)
}

impl Person {
    /// Where the whole body stands, though the desk or the edge of the picture hides the lower
    /// half.
    fn stands(&self) -> Place {
        match self.face {
            Some(face) => Place::upright(face.center() + vec2(0., face.height() * 2.9), face.height() * 9.6),
            None => {
                let tall = self.rect.height().max(self.rect.width() * 2.6);
                Place::upright(pos2(self.rect.center().x, self.rect.top() + tall * 0.53), tall * 1.25)
            }
        }
    }

    /// The head with room for what is worn on it: a square of three faces.
    pub(super) fn head(&self) -> Rect {
        let (centre, face) = match (self.face, &self.body) {
            (Some(face), _) => (face.center(), face.height()),
            // (From the ears and the nose of the body: turned aside, he shows no face.)
            (_, Some(body)) => {
                let ears = body.0[7].0 + (body.0[8].0 - body.0[7].0) * 0.5;
                let neck = body.shoulders().map_or(self.rect.width() * 0.3, |(neck, _)| neck.distance(ears));
                (ears, neck * 1.1)
            }
            _ => (pos2(self.rect.center().x, self.rect.top() + self.rect.width() * 0.3), self.rect.width() * 0.45),
        };
        Rect::from_center_size(centre, Vec2::splat(face * 3.))
    }

    /// A hand is at his head: perhaps he puts his headset on or takes it off.
    pub(super) fn hand_at_head(&self) -> bool {
        let head = self.head();
        self.body.as_ref().is_some_and(|body| [15, 16].into_iter().filter_map(|wrist| body.point(wrist)).any(|wrist| head.contains(wrist)))
    }

    /// Where in a picture of this `size` his hands may be: about his head, and beside that on
    /// both sides. (A square that would hang out of the picture is moved back into it.)
    pub(super) fn around(&self, size: Vec2) -> [Place; 3] {
        let Place { centre, span, .. } = self.reach();
        let within = |at: f32, long: f32| if span < long { at.clamp(span / 2., long - span / 2.) } else { long / 2. };
        [0., -0.72, 0.72].map(|by| Place::upright(pos2(within(centre.x + by * span, size.x), within(centre.y, size.y)), span))
    }

    /// Which of those places (`around`) this one belongs to. None: it is his head, or beyond them.
    pub(super) fn beside(&self, around: &[Place; 3], at: Pos2) -> Option<usize> {
        let head = self.face.map_or(Rect::NOTHING, |face| face.expand2(face.size() * 0.3));
        let near = |i: &usize| around[*i].centre.distance_sq(at);
        (0..3).filter(|i| around[*i].rect().contains(at) && !head.contains(at)).min_by(|a, b| near(a).total_cmp(&near(b)))
    }

    /// Where a raised hand would be.
    fn reach(&self) -> Place {
        match self.face {
            Some(face) => Place::upright(face.center() + vec2(0., face.height() * 0.9), face.height() * 5.),
            None => Place::upright(pos2(self.rect.center().x, self.rect.top() + self.rect.width() * 0.6), self.rect.width() * 1.7),
        }
    }
}

/// How bright the picture is as a whole (0 to 255).
fn brightness(image: &ColorImage) -> u32 {
    let step = (image.pixels.len() / 4096).max(1);
    let (mut sum, mut n) = (0u32, 0u32);
    for p in image.pixels.iter().step_by(step) {
        sum += u32::from(p.r()) + 2 * u32::from(p.g()) + u32::from(p.b());
        n += 4;
    }
    sum / n.max(1)
}

/// Whether next to nothing can be told apart: the light is out, or the lens is covered.
fn dark(image: &ColorImage) -> bool {
    brightness(image) < 9
}

/// The picture as he looks at it. In the evening a webcam's is dark and full of grain: then
/// every point is the middle of the nine about it. (Of 84 raised hands by such light he found
/// 36. With this and the light `infer` adds it is 71, by day 79.)
pub(super) fn calm(image: &ColorImage) -> Cow<'_, ColorImage> {
    let [w, h] = image.size;
    if w < 3 || h < 3 || brightness(image) > 70 {
        return Cow::Borrowed(image);
    }
    // (The sums of three points in a row, for the three rows about the one being written.)
    let mut rows: [Vec<[u16; 3]>; 3] = Default::default();
    let add = |rows: &mut [Vec<[u16; 3]>; 3], y: usize| {
        let row = &mut rows[y % 3];
        row.clear();
        row.extend(image.pixels[y * w..(y + 1) * w].windows(3).map(|p| std::array::from_fn(|k| p.iter().map(|p| u16::from(p[k])).sum())));
    };
    (add(&mut rows, 0), add(&mut rows, 1));
    let mut calm = image.clone();
    for y in 1..h - 1 {
        add(&mut rows, y + 1);
        for (x, p) in calm.pixels[y * w + 1..(y + 1) * w - 1].iter_mut().enumerate() {
            let [r, g, b]: [u8; 3] = std::array::from_fn(|k| ((rows[0][x][k] + rows[1][x][k] + rows[2][x][k]) / 9) as u8);
            *p = Color32::from_rgb(r, g, b);
        }
    }
    Cow::Owned(calm)
}

/// The brightness of 32 by 18 squares of the picture: what two pictures are compared by before
/// a look is spent on the second.
pub(super) fn outline(image: &ColorImage) -> Vec<u8> {
    squares(image, 32, 18)
}

/// How bright the picture is in so many squares across and down.
pub(super) fn squares(image: &ColorImage, wide: usize, high: usize) -> Vec<u8> {
    const BY: usize = 6;
    let [w, h] = image.size;
    let mut squares = Vec::with_capacity(wide * high);
    for y in 0..high {
        for x in 0..wide {
            let mut sum = 0u32;
            for i in 0..BY * BY {
                let (px, py) = ((x * BY + i % BY) * w / (wide * BY), (y * BY + i / BY) * h / (high * BY));
                sum += u32::from(image.pixels[py * w + px].g());
            }
            squares.push((sum / (BY * BY) as u32) as u8);
        }
    }
    squares
}
