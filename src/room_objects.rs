//! Pick a useful live view, and keep only the latest unambiguous place
//! for each object class. A remembered location never feeds the overlay.
use super::{
    vision::{thing, PERSON},
    Mark, Scene, Vault, FRONT, TOOL,
};
use chrono::{DateTime, Local, Utc};
use eframe::egui::{pos2, ColorImage, Pos2, Rect};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const KEY: &str = "last_objects";

/// What shows people who are not in the room.
pub(super) const PICTURES: [&str; 5] = ["screen", "picture frame", "laptop", "tablet", "phone"];

/// What is about a hand without being held in it: worn, or in front of it on the desk.
pub(super) const WORN: [&str; 13] = ["glasses", "hat", "helmet", "bracelet", "gloves", "necklace", "ring", "watch", "tie", "bow tie", "belt", "shoes", "other shoes"];
pub(super) const ABOUT: [&str; 8] = ["keyboard", "mouse", "chair", "desk", "table", "couch", "bed", "screen"];

pub(super) fn known(label: &str) -> bool {
    label != PERSON && thing(label) == Some(label)
}

#[derive(Clone, Serialize, Deserialize)]
struct Place {
    camera: usize,
    where_in_view: String,
    time: i64,
}

fn camera(side: usize) -> &'static str {
    if side == FRONT {
        "front"
    } else {
        "room"
    }
}

fn describe(m: &Mark, scene: &Scene) -> String {
    let c = m.rect.center();
    let x = if c.x < 0.34 {
        "left"
    } else if c.x > 0.66 {
        "right"
    } else {
        "centre"
    };
    let y = if c.y < 0.34 {
        "top "
    } else if c.y > 0.66 {
        "bottom "
    } else {
        ""
    };
    let mut place = format!("{y}{x}");
    let nearby = scene
        .marks
        .iter()
        .filter(|o| {
            o.class != m.class
                && o.hits >= 2
                && o.score >= 0.48
                && matches!(o.class, "keyboard" | "laptop" | "screen" | "chair" | "couch" | "table" | "desk" | "bed" | "sink" | "fridge" | "cabinet" | "nightstand" | "pillow" | "printer" | "lamp")
        })
        .map(|o| (o, o.rect.distance_to_pos(c)))
        .filter(|(_, d)| *d < 0.22)
        .min_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((landmark, _)) = nearby {
        let noun = landmark.class;
        let how = if c.x < landmark.rect.left() {
            "left of"
        } else if c.x > landmark.rect.right() {
            "right of"
        } else {
            "near"
        };
        if y.is_empty() && how.starts_with(x) {
            place = format!("{how} the {noun}");
        } else {
            place.push_str(&format!(", {how} the {noun}"));
        }
    }
    place
}

/// Prefer a clear, large and unclipped detection. A small advantage for the
/// current view prevents a flicker between two cameras with similar scores.
fn quality(mark: &Mark, keep: bool) -> f32 {
    let r = mark.rect;
    let full = r.left() > 0.01 && r.right() < 0.99 && r.top() > 0.01 && r.bottom() < 0.99;
    mark.score * 0.53
        + (r.area().sqrt() / 0.32).min(1.0) * 0.31
        + if full { 0.15 } else { 0. }
        + if keep { 0.065 } else { 0. }
        + if mark.confirmed() { 0.12 } else { 0. }
}

fn best<'a>(scenes: &'a [Scene; 2], label: &str, now: u64, keep: Option<usize>) -> Option<(usize, &'a Mark)> {
    scenes
        .iter()
        .enumerate()
        .filter(|(_, s)| s.fresh(now))
        .flat_map(|(side, scene)| scene.marks.iter().filter(move |m| m.class == label).map(move |m| (side, m)))
        .max_by(|(a, x), (b, y)| quality(x, keep == Some(*a)).total_cmp(&quality(y, keep == Some(*b))))
}

#[derive(Default)]
pub(super) struct Objects {
    last: BTreeMap<String, Place>,
    saved: u64,
    dirty: bool,
    pub selected: Option<usize>,
    told: bool,
}

impl Objects {
    pub fn load(vault: &Vault) -> Self {
        Self { last: vault.secret(TOOL, KEY).and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default(), ..Self::default() }
    }

    /// The places to `keep`, where there are new ones and the last time is two minutes ago.
    pub fn unsaved(&mut self, now: u64, force: bool) -> Option<String> {
        if !self.dirty || !force && now.saturating_sub(self.saved) < 120_000 {
            return None;
        }
        (self.saved, self.dirty) = (now, false);
        serde_json::to_string(&self.last).ok()
    }

    pub fn clear(&mut self, vault: &Vault) {
        self.last.clear();
        self.dirty = false;
        vault.clear_secret(TOOL, KEY);
    }

    pub fn reset(&mut self) {
        self.selected = None;
        self.told = false;
    }

    pub fn remember(&mut self, scenes: &[Scene; 2], side: usize, now: u64, time: i64) {
        let scene = &scenes[side];
        if !scene.fresh(now) || !scene.fresh_things {
            return;
        }
        for m in &scene.marks {
            if !known(m.class) || !m.confirmed() || scene.marks.iter().filter(|o| o.class == m.class).count() != 1 {
                continue;
            }
            let previous = self.last.get(m.class);
            if best(scenes, m.class, now, previous.map(|p| p.camera)).is_some_and(|(i, _)| i != side) {
                continue;
            }
            let place = describe(m, scene);
            if previous.is_some_and(|p| p.time == time && p.camera == side && p.where_in_view == place) {
                continue;
            }
            self.last.insert(m.class.to_string(), Place { camera: side, where_in_view: place, time });
            self.dirty = true;
        }
    }

    /// When it was last seen, in seconds.
    pub fn seen(&self, label: &str) -> Option<i64> {
        self.last.get(label).map(|place| place.time)
    }

    pub fn recall(&self, label: &str) -> String {
        if let Some(p) = self.last.get(label) {
            if let Some(at) = DateTime::<Utc>::from_timestamp(p.time, 0) {
                let at = at.with_timezone(&Local);
                let day = crate::weather_history::spoken_day(at.date_naive(), Local::now().date_naive());
                return format!("I last saw the {label} on the {} camera, {}, {day} at {}.", camera(p.camera), p.where_in_view, at.format("%H:%M"));
            }
        }
        format!("I have no confirmed location for the {label} yet.")
    }

    pub fn locate(&mut self, scenes: &[Scene; 2], label: &str, now: u64) -> (String, bool) {
        let Some((side, mark)) = best(scenes, label, now, self.selected) else {
            self.selected = None;
            let lost = if self.told { "I lost sight of it." } else { "Looking for it." };
            return (format!("{lost} {}", self.recall(label)), false);
        };
        self.selected = Some(side);
        let count = scenes[side].marks.iter().filter(|m| m.class == label).count();
        if count > 1 {
            return (format!("{count} possible matches for {label} on the {} camera. I've marked them all.", camera(side)), false);
        }
        let stable = mark.confirmed();
        let announce = stable && !self.told;
        self.told |= stable;
        let what = if stable { "I see the" } else { "Possible" };
        (format!("{what} {label} on the {} camera, {}.", camera(side), describe(mark, &scenes[side])), announce)
    }
}


/// Saves places for good. (The vault takes its time: never while a session's data is locked.)
pub(super) fn keep(vault: &Vault, places: &str) -> Result<(), String> {
    vault.set_secret(TOOL, KEY, places)
}

/// A sparse colour signature for motion between neural detections. Only the
/// selected object in the current frame has one. It is never serialised.
const N: usize = 13;
pub(super) struct Motion {
    id: u32,
    bounds: Rect,
    samples: [[u8; 3]; N * N],
}

fn sample(image: &ColorImage, bounds: Rect, i: usize) -> [u8; 3] {
    let v = eframe::egui::vec2((i % N) as f32 + 0.5, (i / N) as f32 + 0.5) / N as f32;
    let at = bounds.min + bounds.size() * v;
    let (x, y) = ((at.x * image.width() as f32) as usize, (at.y * image.height() as f32) as usize);
    let p = image[(x.min(image.width() - 1), y.min(image.height() - 1))];
    [p.r(), p.g(), p.b()]
}

impl Motion {
    pub fn from(image: &ColorImage, scene: &Scene, label: &str) -> Option<Self> {
        let mut matches = scene.marks.iter().filter(|m| m.class == label);
        let m = matches.next()?;
        if matches.next().is_some() || !m.rect.is_positive() {
            return None;
        }
        Some(Self { id: m.id, bounds: m.rect, samples: std::array::from_fn(|i| sample(image, m.rect, i)) })
    }

    /// The detector resets the reference on every observation. Bounded
    /// search around it prevents a tracker drifting onto another item.
    pub fn follow(&self, image: &ColorImage, mark: &mut Mark) -> bool {
        if self.id != mark.id {
            return true;
        }
        let unit = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
        let size = self.bounds.size();
        let cost = |r: Rect| -> u32 {
            self.samples
                .iter()
                .enumerate()
                .map(|(i, a)| {
                    let b = sample(image, r, i);
                    (0..3).map(|k| a[k].abs_diff(b[k]) as u32).sum::<u32>()
                })
                .sum::<u32>()
        };
        let mut best = cost(self.bounds);
        let mut at = self.bounds;
        if best > (N * N * 3 * 3) as u32 {
            for (step, span) in [(0.20, 5), (0.05, 2)] {
                let centre = at;
                for y in -span..=span {
                    for x in -span..=span {
                        let shift = eframe::egui::vec2(x as f32, y as f32) * step;
                        let r = centre.translate(size.min(eframe::egui::Vec2::splat(0.18)) * shift);
                        if !unit.contains_rect(r) {
                            continue;
                        }
                        let penalty = ((shift.length() * 3.0) * (N * N * 3) as f32) as u32;
                        let score = cost(r) + penalty;
                        if score < best {
                            best = score;
                            at = r;
                        }
                    }
                }
            }
        }
        mark.rect = at;
        best < (N * N * 3 * 34) as u32
    }
}
