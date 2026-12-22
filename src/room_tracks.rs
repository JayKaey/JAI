//! Face templates and personal calibration live in the vault. Unknown
//! people get temporary numbers which expire with their own tracks.
use super::{
    vision::{overlap, Detection, CLASSES},
    Reading, TOOL,
};
use crate::{speaker_id::likeness, vault::Vault};
use eframe::egui::Rect;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub(super) const ME: &str = "me";
const PRINTS: &str = "recognition";
type Samples = Vec<Vec<f32>>;

#[derive(Default, Clone, Serialize, Deserialize)]
pub(super) struct Profiles {
    pub people: BTreeMap<String, Samples>,
    pub headset: [Samples; 2],
    pub levels: [Option<f32>; 2],
}

pub enum Teach {
    Face(String),
    Headset(bool),
    Height(bool),
    Link,
}

fn similarity(samples: &Samples, vector: &[f32]) -> f32 {
    samples.iter().map(|sample| likeness(sample, vector)).fold(0., f32::max)
}

fn remember(samples: &mut Samples, example: &[f32]) {
    if samples.len() >= 6 {
        samples.remove(0);
    }
    samples.push(example.to_vec());
}

impl Profiles {
    pub fn load(vault: &Vault) -> Self {
        vault.secret(TOOL, PRINTS).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    pub fn save(&self, vault: &Vault) -> Result<(), String> {
        if self.people.is_empty() {
            vault.clear_secret(TOOL, PRINTS);
            return Ok(());
        }
        vault.set_secret(TOOL, PRINTS, &serde_json::to_string(self).map_err(|_| "Could not save camera calibration.")?)
    }

    fn identify(&self, vector: &[f32]) -> Option<String> {
        let (mut best, mut next, mut who) = (0., 0., None);
        for (name, samples) in &self.people {
            let score = similarity(samples, vector);
            if score > best {
                (best, next, who) = (score, best, Some(name.clone()));
            } else if score > next {
                next = score;
            }
        }
        who.filter(|_| best >= 0.48 && best - next >= 0.08)
    }

    fn wearing(&self, vector: &[f32]) -> Option<bool> {
        if self.headset.iter().any(Vec::is_empty) {
            return None;
        }
        let [off, on] = self.headset.each_ref().map(|s| similarity(s, vector));
        (off.max(on) >= 0.65 && (on - off).abs() >= 0.035).then_some(on > off)
    }

    fn standing(&self, eye: f32) -> Option<bool> {
        let (sitting, standing) = (self.levels[0]?, self.levels[1]?);
        let progress = (eye - sitting) / (standing - sitting);
        if (-0.5..0.32).contains(&progress) {
            Some(false)
        } else if (0.68..1.5).contains(&progress) {
            Some(true)
        } else {
            None
        }
    }

    pub fn learn(&mut self, what: Teach, seen: &[Detection]) -> Result<String, String> {
        let mut people = seen.iter().filter(|d| d.label == "person");
        let p = people.next().ok_or("Stand in view and face the camera.")?;
        if people.next().is_some() || p.face.is_empty() {
            return Err("I need one person with a clear face in this view.".into());
        }
        if let Teach::Face(name) = what {
            let name = name.trim().to_lowercase();
            if name.is_empty()
                || name.len() > 36
                || name.starts_with("person ")
                || CLASSES.contains(&name.as_str())
                || !name.chars().all(|c| c.is_alphabetic() || matches!(c, ' ' | '-'))
            {
                return Err("Use a short name distinct from an object or track number.".into());
            }
            if self.identify(&p.face).is_some_and(|known| known != name) {
                return Err("This face already matches another profile.".into());
            }
            let samples = self.people.entry(name).or_default();
            if !samples.is_empty() && similarity(samples, &p.face) < 0.4 {
                return Err("That face doesn't match the saved profile. Try facing the camera.".into());
            }
            remember(samples, &p.face);
            return Ok("Face learned. Add another angle for a stronger match.".into());
        }
        if self.identify(&p.face).as_deref() != Some(ME) {
            return Err("Teach me your face first, then look at the camera.".into());
        }
        match what {
            Teach::Headset(on) => {
                if p.headset.is_empty() {
                    return Err("Keep both ears and the top of your head in view.".into());
                }
                if similarity(&self.headset[!on as usize], &p.headset) > 0.97 {
                    return Err("These views look too similar. Check the headset and try again.".into());
                }
                remember(&mut self.headset[on as usize], &p.headset);
                Ok(if self.headset.iter().any(Vec::is_empty) { "Saved. Now teach the other headset position." } else { "Headset calibrated. Add more angles as needed." }.into())
            }
            Teach::Height(up) => {
                let y = p.eye_level.ok_or("Look at the front webcam.")?;
                if self.levels[!up as usize].is_some_and(|other| if up { other - y < 0.09 } else { y - other < 0.09 }) {
                    return Err("The sitting and standing heights are too close. Adjust the webcam.".into());
                }
                self.levels[up as usize] = Some(y);
                Ok("Height saved for this fixed front view.".into())
            }
            _ => Err("Choose a calibration.".into()),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Mark {
    pub label: String,
    pub class: &'static str,
    pub rect: Rect,
    pub id: u32,
    pub score: f32,
    pub hits: u16,
}

impl Mark {
    pub fn confirmed(&self) -> bool {
        self.hits >= 2 && self.score >= 0.46
    }

    pub fn matches(&self, target: &str) -> bool {
        self.label == target || self.class == target
    }
}

#[derive(Clone, Default)]
pub(super) struct Scene {
    pub marks: Vec<Mark>,
    pub reading: Reading,
    pub at: Option<u64>,
}

impl Scene {
    pub fn fresh(&self, now: u64) -> bool {
        self.at.is_some_and(|at| now.saturating_sub(at) <= 1200)
    }

    pub fn combine(room: &Self, front: &Self) -> Reading {
        let (r, f) = (room.reading, front.reading);
        let present = if [r.present, f.present].contains(&Some(true)) {
            Some(true)
        } else if r.present == Some(false) && f.present == Some(false) {
            Some(false)
        } else {
            None
        };
        Reading { present, standing: f.standing.or(r.standing), wearing: f.wearing.or(r.wearing) }
    }
}

#[derive(Default)]
pub(super) struct Tracker {
    last: Scene,
    next: u32,
    linked: Option<u32>,
}

impl Tracker {
    pub fn follow_here(&mut self, scene: &mut Scene) -> Result<String, String> {
        let mut people = scene.marks.iter_mut().filter(|m| m.class == "person");
        let p = people.next().ok_or("Step into the room view.")?;
        if people.next().is_some() || !p.label.starts_with("person ") && p.label != ME {
            return Err("Link only when you are alone in the room view.".into());
        }
        self.linked = Some(p.id);
        p.label = ME.into();
        scene.reading.present = Some(true);
        self.last = scene.clone();
        Ok("Linked this track until I lose sight of you.".into())
    }

    pub fn update(&mut self, detected: &[Detection], profiles: &Profiles, now: u64, fixed: bool) -> Scene {
        let mut scene = Scene { at: Some(now), ..Scene::default() };
        let mut previous = if self.last.fresh(now) { std::mem::take(&mut self.last.marks) } else { Vec::new() };
        let mut people = 0;
        for d in detected {
            let mut candidates: Vec<_> = previous.iter().enumerate().filter(|(_, m)| m.class == d.label)
                .map(|(i, m)| (i, overlap(m.rect, d.rect))).filter(|(_, iou)| *iou > if d.label == "person" { 0.32 } else { 0.15 }).collect();
            candidates.sort_by(|a, b| b.1.total_cmp(&a.1));
            let matched = match candidates.as_slice() {
                &[(i, _)] => Some(previous.swap_remove(i)),
                &[(i, best), (_, second), ..] if best - second > 0.25 => Some(previous.swap_remove(i)),
                _ => None,
            };
            let id = matched.as_ref().map(|m| m.id).unwrap_or_else(|| {
                self.next += 1;
                self.next
            });
            let mut label = d.label.to_owned();
            if d.label == "person" {
                people += 1;
                let identity = profiles.identify(&d.face);
                let linked = self.linked == Some(id) && d.face.is_empty() && detected.iter().filter(|d| d.label == "person").count() == 1;
                if identity.as_deref() == Some(ME) || linked {
                    self.linked = Some(id);
                    scene.reading.present = Some(true);
                    scene.reading.standing = d.eye_level.filter(|_| fixed).and_then(|y| profiles.standing(y)).or(d.standing);
                    scene.reading.wearing = profiles.wearing(&d.headset);
                    label = ME.into();
                } else {
                    label = identity.unwrap_or_else(|| format!("person {id}"));
                }
            }
            let hits = matched.map_or(1, |m| m.hits.saturating_add(1));
            scene.marks.push(Mark { label, class: d.label, rect: d.rect, id, score: d.score, hits });
        }
        if people == 0 {
            scene.reading.present = Some(false);
        }
        if scene.marks.iter().filter(|m| m.label == ME).count() != 1 {
            self.linked = None;
            if scene.reading.present == Some(true) {
                scene.reading = Reading::default();
                for m in scene.marks.iter_mut().filter(|m| m.label == ME) {
                    m.label = format!("person {}", m.id);
                }
            }
        }
        self.last = scene.clone();
        scene
    }
}
