//! CPU inference on the newest frame. All model coordinates are mapped back
//! to the original view before associating a face, a body and a headset.
use crate::speaker_id::normalised;
use eframe::egui::{pos2, vec2, ColorImage, Pos2, Rect, Vec2};
use ort::{
    session::{Session, SessionOutputs},
    value::Tensor,
};
use std::path::Path;

const MODELS: [(&str, &str, u64, &str); 5] = [
    (
        "object_detection_nanodet/resolve/5bfd47077350a726ad440dd7bd1e1e35e8ebcfb2",
        "object_detection_nanodet_2022nov.onnx",
        3800954,
        "4b82da9944b88577175ee23a459dce2e26e6e4be573def65b1055dc2d9720186",
    ),
    (
        "face_detection_yunet/resolve/3cc26e7f1014a5ee5d74a42acee58bafc9d0a310",
        "face_detection_yunet_2023mar.onnx",
        232589,
        "8f2383e4dd3cfbb4553ea8718107fc0423210dc964f9f4280604804ed2552fa4",
    ),
    (
        "face_recognition_sface/resolve/3d7082438a6e4551e840c9b2bb60b71e8da4b524",
        "face_recognition_sface_2021dec.onnx",
        38696353,
        "0ba9fbfa01b5270c96627c4ef784da859931e02f04419c829e83484087c34e79",
    ),
    (
        "pose_estimation_mediapipe/resolve/8cd55743af63a8578effaf144a68cb58f6450fe9",
        "pose_estimation_mediapipe_2023mar.onnx",
        5557238,
        "9d89c599319a18fb7d2e28451a883476164543182bafca5f09eb2cf767ed2f3f",
    ),
    (
        "image_classification_mobilenet/resolve/5fc61f53c3aa055314c5def85b9c3bc24fe61108",
        "image_classification_mobilenetv2_2022apr.onnx",
        13964571,
        "c0c3f76d93fa3fd6580652a45618618a220fced18babf65774ed169de0432ad5",
    ),
];

pub(super) async fn prepare(dir: &Path, report: &(dyn Fn(String) + Sync)) -> Result<(), String> {
    let http = reqwest::Client::builder().connect_timeout(std::time::Duration::from_secs(8)).build().map_err(|e| e.to_string())?;
    for (repo, file, size, hash) in MODELS {
        let url = format!("https://huggingface.co/opencv/{repo}/{file}");
        crate::installer::fetch(&http, (&url, size, hash), &dir.join(file), "vision models", report)
            .await
            .map_err(|_| "Vision models unavailable. Check your connection and start watching again.".to_string())?;
    }
    Ok(())
}

pub(super) const CLASSES: [&str; 80] = [
    "person",
    "bicycle",
    "car",
    "motorcycle",
    "airplane",
    "bus",
    "train",
    "truck",
    "boat",
    "traffic light",
    "fire hydrant",
    "stop sign",
    "parking meter",
    "bench",
    "bird",
    "cat",
    "dog",
    "horse",
    "sheep",
    "cow",
    "elephant",
    "bear",
    "zebra",
    "giraffe",
    "backpack",
    "umbrella",
    "handbag",
    "tie",
    "suitcase",
    "frisbee",
    "skis",
    "snowboard",
    "sports ball",
    "kite",
    "baseball bat",
    "baseball glove",
    "skateboard",
    "surfboard",
    "tennis racket",
    "bottle",
    "wine glass",
    "cup",
    "fork",
    "knife",
    "spoon",
    "bowl",
    "banana",
    "apple",
    "sandwich",
    "orange",
    "broccoli",
    "carrot",
    "hot dog",
    "pizza",
    "donut",
    "cake",
    "chair",
    "couch",
    "potted plant",
    "bed",
    "dining table",
    "toilet",
    "tv",
    "laptop",
    "mouse",
    "remote",
    "keyboard",
    "cell phone",
    "microwave",
    "oven",
    "toaster",
    "sink",
    "refrigerator",
    "book",
    "clock",
    "vase",
    "scissors",
    "teddy bear",
    "hair drier",
    "toothbrush",
];

pub(super) struct Engine {
    objects: Session,
    faces: Session,
    identity: Session,
    pose: Session,
    headset: Session,
}

#[derive(Clone)]
pub(super) struct Detection {
    pub label: &'static str,
    pub rect: Rect,
    pub score: f32,
    pub face: Vec<f32>,
    pub headset: Vec<f32>,
    pub standing: Option<bool>,
    pub eye_level: Option<f32>,
}

struct Proposal {
    class: usize,
    score: f32,
    rect: Rect,
    points: [Pos2; 5],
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
        if p.rect.is_positive() && !kept.iter().any(|k| k.class == p.class && overlap(k.rect, p.rect) > threshold) {
            kept.push(p);
            if kept.len() == 32 {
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

    fn face(points: &[Pos2; 5]) -> Option<Self> {
        // Five standard SFace reference landmarks in its 112 px input.
        let reference = [pos2(38.2946, 51.6963), pos2(73.5318, 51.5014), pos2(56.0252, 71.7366), pos2(41.5493, 92.3655), pos2(70.7299, 92.2041)];
        let centre = |p: &[Pos2; 5]| p.iter().fold(Vec2::ZERO, |v, p| v + p.to_vec2()) / 5.;
        let (src, dst) = (centre(points), centre(&reference));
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
    for y in 0..size {
        for x in 0..size {
            let index = y * size + x;
            let [r, g, b] = pixel(image, crop.at(x as f32, y as f32));
            let channels = match size {
                416 => [(b - 103.53) / 57.375, (g - 116.28) / 57.12, (r - 123.675) / 58.395],
                640 => [b, g, r],
                224 => [(r / 255. - 0.485) / 0.229, (g / 255. - 0.456) / 0.224, (b / 255. - 0.406) / 0.225],
                256 => {
                    input[index * 3..index * 3 + 3].copy_from_slice(&[r / 255., g / 255., b / 255.]);
                    continue;
                }
                _ => [r, g, b],
            };
            for (k, v) in channels.into_iter().enumerate() {
                input[k * size * size + index] = v;
            }
        }
    }
    let dims = if size == 256 { [1, size, size, 3] } else { [1, 3, size, size] };
    net.run(ort::inputs![Tensor::from_array((dims, input))?])
}

fn tensor<'a>(outputs: &'a SessionOutputs<'_>, index: usize) -> ort::Result<&'a [f32]> {
    Ok(outputs[index].try_extract_tensor::<f32>()?.1)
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

fn objects(net: &mut Session, image: &ColorImage, bounds: Rect) -> ort::Result<Vec<Proposal>> {
    let crop = Crop::square(bounds, 416);
    let out = infer(net, image, crop, 416)?;
    let mut boxes = Vec::new();
    for (layer, step) in [8, 16, 32].into_iter().enumerate() {
        let classes = tensor(&out, layer)?;
        let offsets = tensor(&out, layer + 3)?;
        let stride = step as f32;
        for (i, scores) in classes.chunks_exact(CLASSES.len()).enumerate() {
            let mut class = 0;
            for k in 1..scores.len() {
                if scores[k] > scores[class] {
                    class = k;
                }
            }
            if scores[class] < 0.39 {
                continue;
            }
            let x = ((i % (416 / step)) as f32 + 0.5) * stride - 0.5;
            let y = ((i / (416 / step)) as f32 + 0.5) * stride - 0.5;
            let [l, t, r, b] = [0, 8, 16, 24].map(|j| distance(&offsets[32 * i + j..32 * i + j + 8]) * stride);
            let rect = Rect::from_min_max(crop.at(x - l, y - t), crop.at(x + r, y + b)).intersect(bounds);
            boxes.push(Proposal { class, score: scores[class], rect, points: [Pos2::ZERO; 5] });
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
            let rect = Rect::from_center_size(centre, size).intersect(bounds);
            let points = std::array::from_fn(|j| crop.at((x + keys[i * 10 + j * 2]) * stride, (y + keys[i * 10 + j * 2 + 1]) * stride));
            boxes.push(Proposal { class: 0, score, rect, points });
        }
    }
    Ok(suppress(boxes, 0.3))
}

// A bent leg with a horizontal thigh is evidence for sitting. Require the
// hip and knee to be visible, so a desk hiding them gives no false posture.
fn posture(landmarks: &[f32], confidence: f32) -> Option<bool> {
    if confidence < 0.65 {
        return None;
    }
    let point = |n: usize| {
        let p = &landmarks[n * 5..n * 5 + 5];
        (p[3] > 0.4 && p[4] > 0.4).then_some(pos2(p[0], p[1]))
    };
    let mut observed = None;
    for side in 0..2 {
        let (Some(shoulder), Some(hip), Some(knee)) = (point(11 + side), point(23 + side), point(25 + side)) else { continue };
        let torso = hip - shoulder;
        if torso.y < 15. {
            continue;
        }
        let thigh = knee - hip;
        let length = thigh.dot(torso) / torso.length_sq();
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

impl Engine {
    pub(super) fn load(dir: &Path) -> ort::Result<Self> {
        let env = crate::config::ort_env()?;
        let open = |i: usize| -> ort::Result<Session> {
            let mut builder = crate::config::lean(Session::builder(env)?).with_intra_threads(1).unwrap_or_else(|e| e.recover());
            let path = dir.join(MODELS[i].1);
            if i == 4 {
                // MobileNet's pooled features before the ImageNet classifier.
                let bytes = std::fs::read(path).map_err(|e| ort::Error::new(e.to_string()))?;
                let cut = crate::onnx_cut::cut(&bytes, &[], &[("464", crate::onnx_cut::F32)]).ok_or_else(|| ort::Error::new("Headset model output not found"))?;
                builder.commit_from_memory(&cut)
            } else {
                builder.commit_from_file(path)
            }
        };
        Ok(Self { objects: open(0)?, faces: open(1)?, identity: open(2)?, pose: open(3)?, headset: open(4)? })
    }

    pub(super) fn observe(&mut self, image: &ColorImage, detail: Option<(&str, usize)>) -> ort::Result<Vec<Detection>> {
        let extent = vec2(image.width() as f32, image.height() as f32);
        let bounds = Rect::from_min_size(Pos2::ZERO, extent);
        let mut found = objects(&mut self.objects, image, bounds)?;
        // A mouse on a large desk can be just a few model pixels. While
        // looking for it, examine one overlapping tile per fresh frame.
        if let Some((label, tile)) = detail.filter(|(label, _)| !found.iter().any(|p| CLASSES[p.class] == *label && p.score >= 0.46)) {
            let size = extent * vec2(0.48, 0.64);
            let origin = (extent - size) * vec2((tile % 3) as f32 * 0.5, (tile / 3 % 2) as f32);
            let part = Rect::from_min_size(origin.to_pos2(), size);
            for p in objects(&mut self.objects, image, part)? {
                if CLASSES[p.class] == label && p.score > 0.48 && part.expand(0.01).contains_rect(p.rect.expand(2.0).intersect(bounds)) {
                    found.retain(|q| q.class != p.class || overlap(q.rect, p.rect) < 0.25);
                    found.push(p);
                }
            }
        }
        let faces = faces(&mut self.faces, image, bounds)?;
        let mut detections: Vec<_> = found.into_iter()
            .map(|p| Detection { label: CLASSES[p.class], rect: p.rect, score: p.score, face: Vec::new(), headset: Vec::new(), standing: None, eye_level: None }).collect();
        for face in faces.iter().take(6) {
            let at = face.rect.center();
            let index = detections
                .iter()
                .enumerate()
                .filter(|(_, d)| d.label == "person" && d.eye_level.is_none() && d.rect.contains(at))
                .min_by(|(_, a), (_, b)| a.rect.area().total_cmp(&b.rect.area()))
                .map(|(i, _)| i)
                .unwrap_or_else(|| {
                    detections.push(Detection { label: "person", rect: face.rect, score: face.score, face: Vec::new(), headset: Vec::new(), standing: None, eye_level: None });
                    detections.len() - 1
                });
            let d = &mut detections[index];
            d.eye_level = Some(at.y / extent.y);
            let Some(aligned) = Crop::face(&face.points) else { continue };
            let output = infer(&mut self.identity, image, aligned, 112)?;
            d.face = normalised(tensor(&output, 0)?.to_vec());
            // Include the band and both ear cups, high above the eye line.
            let head = Crop { origin: aligned.at(-25., -42.), dx: aligned.dx * (162. / 224.) };
            if bounds.contains(head.at(28., 28.)) && bounds.contains(head.at(196., 180.)) {
                let output = infer(&mut self.headset, image, head, 224)?;
                d.headset = normalised(tensor(&output, 0)?.to_vec());
            }
        }
        for d in detections.iter_mut().filter(|d| d.label == "person").take(4) {
            let crop = Crop::square(d.rect.expand(d.rect.height() * 0.13), 256);
            let out = infer(&mut self.pose, image, crop, 256)?;
            d.standing = posture(tensor(&out, 0)?, tensor(&out, 1)?[0]);
        }
        for d in &mut detections {
            d.rect = Rect::from_min_max((d.rect.min.to_vec2() / extent).to_pos2(), (d.rect.max.to_vec2() / extent).to_pos2());
        }
        Ok(detections)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn room_vision_rejects_occlusion_and_ambiguous_postures() {
        let mut p = [0.; 195];
        for (index, y) in [(11, 40.), (23, 110.), (25, 175.)] {
            p[index * 5..index * 5 + 5].copy_from_slice(&[80., y, 0., 5., 4.]);
        }
        assert_eq!(posture(&p, 0.96), Some(true));
        p[126] = 115.;
        assert_eq!(posture(&p, 0.96), Some(false));
        p[126] = 141.;
        assert_eq!(posture(&p, 0.96), None);
        p[126] = 175.;
        p[128] = -6.;
        assert_eq!(posture(&p, 0.96), None);
        assert_eq!(posture(&p, 0.22), None);
        assert_eq!(overlap(Rect::from_min_size(pos2(0., 0.), Vec2::splat(1.)), Rect::from_min_size(pos2(3., 3.), Vec2::splat(1.))), 0.);
    }

    #[test]
    fn room_vision_letterboxes_and_aligns_without_stretching() {
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.));
        let crop = Crop::square(rect, 640);
        assert_eq!(crop.at(320., 320.), rect.center());
        assert_eq!(crop.at(640., 500.), rect.max);
        assert!(Crop::face(&[Pos2::ZERO; 5]).is_none());
        let points = [pos2(38.2946, 51.6963), pos2(73.5318, 51.5014), pos2(56.0252, 71.7366), pos2(41.5493, 92.3655), pos2(70.7299, 92.2041)];
        let rotate = |p: Pos2| pos2(500. - 2. * p.y, 100. + 2. * p.x);
        let crop = Crop::face(&points.map(rotate)).unwrap();
        assert!((crop.at(64., 72.) - rotate(pos2(64., 72.))).length() < 0.01);
        assert!((distance(&[0.; 8]) - 3.5).abs() < 0.01);
    }
}
