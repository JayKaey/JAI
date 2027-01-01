//! Who is in view, from look to look, and which of them is Sir. The faces he was taught live in
//! the vault; anyone else is a number that goes with them.
use super::{
    vision::{overlap, Look, Person, Thing, PERSON},
    Reading, TOOL,
};
use crate::{speaker_id::likeness, vault::Vault};
use eframe::egui::{Rect, Vec2};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::Arc};

pub(super) const ME: &str = "me";
const PRINTS: &str = "recognition";
/// A person he loses for a moment is still the same one this much later (milliseconds).
const LOST: u64 = 3000;
/// Who has not moved at all since he came into view this long ago is a photo or a figure.
const STILL: u64 = 60_000;
/// A face so like Sir's is plainly his. One less like it, but no stranger's, is his from a side or
/// in a light that is new to him, if it was plainly his so lately (milliseconds).
const PLAIN: f32 = 0.55;
const AKIN: f32 = 0.36;
const LATELY: u64 = 65_000;

/// So many views of one face he keeps.
const VIEWS: usize = 16;

#[derive(Default, Clone, Serialize, Deserialize)]
pub(super) struct Profiles {
    pub people: BTreeMap<String, Vec<Vec<f32>>>,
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
        vault.set_secret(TOOL, PRINTS, &serde_json::to_string(self).map_err(|_| "Could not save the faces.")?)
    }

    fn similarity(&self, name: &str, face: &[f32]) -> Option<f32> {
        self.people.get(name)?.iter().map(|sample| likeness(sample, face)).max_by(f32::total_cmp)
    }

    fn identify(&self, face: &[f32]) -> Option<&str> {
        let mut scores: Vec<_> = self.people.keys().filter_map(|name| Some((self.similarity(name, face)?, name.as_str()))).collect();
        scores.sort_by(|a, b| b.0.total_cmp(&a.0));
        let (best, name) = *scores.first()?;
        (best >= 0.48 && scores.get(1).is_none_or(|(next, _)| best - next >= 0.08)).then_some(name)
    }

    /// The name a face may be kept under.
    pub fn name(said: &str) -> Result<String, String> {
        let name = said.trim().to_lowercase();
        let fits = !name.is_empty() && name.len() <= 36 && !name.starts_with("person ") && super::vision::thing(&name).is_none() && name.chars().all(|c| c.is_alphabetic() || matches!(c, ' ' | '-'));
        fits.then_some(name).ok_or_else(|| "Use a short name that isn't the name of a thing.".to_string())
    }

    /// Keeps this view of a face. Err: it is someone else's. Ok(false): he knows this view well
    /// enough already.
    pub fn add(&mut self, name: &str, face: &[f32]) -> Result<bool, String> {
        if let Some(known) = self.identify(face).filter(|known| *known != name) {
            return Err(format!("I know that face as {}.", if known == ME { "yours" } else { known }));
        }
        if self.similarity(name, face).is_some_and(|s| s > 0.94) {
            return Ok(false);
        }
        let views = self.people.entry(name.to_string()).or_default();
        if views.len() >= VIEWS {
            views.remove(0);
        }
        views.push(face.to_vec());
        Ok(true)
    }

    /// One more view of Sir's own face, that he has seen for himself. With no room left it takes the
    /// place of the one most like another, and if every one tells something of its own, none.
    pub fn learn_on(&mut self, face: &[f32]) -> bool {
        let Some(views) = self.people.get_mut(ME) else { return false };
        if views.len() >= VIEWS {
            let like = |i: usize| (0..views.len()).filter(|k| *k != i).map(|k| likeness(&views[i], &views[k])).fold(-1., f32::max);
            let Some((spare, _)) = (0..views.len()).map(|i| (i, like(i))).filter(|(_, like)| *like > PLAIN).max_by(|a, b| a.1.total_cmp(&b.1)) else { return false };
            views.remove(spare);
        }
        views.push(face.to_vec());
        true
    }
}

#[derive(Clone, Debug)]
pub struct Mark {
    pub label: String,
    pub class: &'static str,
    /// In the picture, 0 to 1.
    pub rect: Rect,
    pub id: u32,
    pub score: f32,
    pub hits: u16,
}

impl Mark {
    pub fn confirmed(&self) -> bool {
        self.hits >= 2 && self.score >= 0.4
    }

    pub fn matches(&self, target: &str) -> bool {
        self.label == target || self.class == target
    }
}

/// What one camera shows, as the last look found it.
#[derive(Clone, Default)]
pub(super) struct Scene {
    /// The people of this look, then the things of the last look at things.
    pub marks: Vec<Mark>,
    pub reading: Reading,
    pub at: Option<u64>,
    pub look: Arc<Look>,
    /// Sir among the people of `look`.
    pub sir: Option<usize>,
    /// How long he may be out of view before he has left (milliseconds).
    pub patience: u64,
    /// People besides him.
    pub guests: usize,
    /// The things were looked at just now.
    pub fresh_things: bool,
}

impl Scene {
    pub fn fresh(&self, now: u64) -> bool {
        self.at.is_some_and(|at| now.saturating_sub(at) <= 2500)
    }

    pub fn combine(room: &Self, front: &Self) -> Reading {
        let (r, f) = (room.reading, front.reading);
        let present = match (r.present, f.present) {
            (Some(true), _) | (_, Some(true)) => Some(true),
            (Some(false), Some(false)) => Some(false),
            _ => None,
        };
        Reading { present, standing: f.standing.or(r.standing), wearing: f.wearing.or(r.wearing), slouching: f.slouching.or(r.slouching) }
    }

    pub fn person(&self) -> Option<&Person> {
        self.look.people.get(self.sir?)
    }
}

/// A rectangle of a picture of this size, from its pixels to 0 to 1.
pub(crate) fn unit(rect: Rect, size: Vec2) -> Rect {
    Rect::from_min_max((rect.min.to_vec2() / size).to_pos2(), (rect.max.to_vec2() / size).to_pos2())
}

struct Track {
    id: u32,
    rect: Rect,
    seen: u64,
    hits: u16,
    /// Whose face it showed, and when a face was last read.
    name: Option<String>,
    read: Option<u64>,
    /// How like Sir's it was then, and when it was last plainly his.
    like: f32,
    plain: Option<u64>,
    /// Came in while Sir was in view already, or showed a face that is not his.
    guest: bool,
    strange: u8,
    /// How many looks in a row the detector of things found nobody there: a jacket on a chair.
    doubt: u8,
    /// Where he was first seen, without and with his face, and since when he has kept still.
    home: [Option<Rect>; 2],
    since: u64,
    /// He has moved since: no photo does. One is a picture once that is clear.
    alive: bool,
    picture: bool,
}

/// Whether someone has left the place he was first seen at, by more than a photo ever seems to:
/// `share` of his size, or nearer or farther by about as much.
fn moved(home: Rect, now: Rect, share: f32) -> bool {
    let by = now.center() - home.center();
    (by.x / home.width()).abs().max((by.y / home.height()).abs()) > share || (now.width() / home.width()).ln().abs() > 1.4 * share
}

/// How he sat while he used the keyboard or the mouse: the middle between his shoulders (0 at
/// the top of the picture, 1 at the bottom) and how broad they were, in heights of the picture.
#[derive(Clone, Copy)]
struct Seat {
    y: f32,
    broad: f32,
}

#[derive(Default)]
pub(super) struct Tracker {
    tracks: Vec<Track>,
    next: u32,
    sir: Option<u32>,
    things: Vec<Mark>,
    things_at: u64,
    seat: Option<Seat>,
    /// How high he holds his face sitting upright (`sinks`), and when that was last looked at.
    tall: Option<(f32, u64)>,
    patience: u64,
    /// Where photos and figures show a face.
    pictures: Vec<Rect>,
    /// When the last look was.
    looked: u64,
    /// When somebody besides Sir was seen last.
    others: Option<u64>,
    /// His face from a new side, to be learnt.
    pub view: Option<Vec<f32>>,
}

/// What the look itself does not tell.
#[derive(Default)]
pub(super) struct Besides {
    /// The things in the whole picture, when they were looked at.
    pub things: Option<Vec<Thing>>,
    /// Sir used the keyboard or the mouse within the last two seconds.
    pub typing: bool,
    /// The camera has not moved: a height in the picture is a height in the room.
    pub fixed: bool,
    /// Sir says that he sits upright now.
    pub upright: bool,
}

impl Tracker {
    /// Whether a face should be read in this look: a new one at once, a known one twice a minute,
    /// and in company every other second: whoever passes before Sir must not become him.
    pub fn names(&self, profiles: &Profiles, now: u64) -> bool {
        let seldom = if self.company(now) { 1500 } else { 30_000 };
        let old = |t: &Track| !t.picture && t.read.is_none_or(|at| now.saturating_sub(at) > if t.name.is_some() || t.strange > 2 { seldom } else { 900 });
        !profiles.people.is_empty() && (self.tracks.is_empty() || self.tracks.iter().any(old))
    }

    /// Somebody besides Sir is here, or was a moment ago.
    fn company(&self, now: u64) -> bool {
        self.others.is_some_and(|at| now.saturating_sub(at) < 10_000)
    }

    /// Whether someone may be a jacket on a chair: another look at the things tells it.
    pub fn doubting(&self) -> bool {
        self.tracks.iter().any(|t| t.doubt == 1)
    }

    pub fn update(&mut self, mut look: Look, besides: Besides, profiles: &Profiles, now: u64) -> Scene {
        let size = look.size;
        let mut scene = Scene { at: Some(now), fresh_things: besides.things.is_some(), patience: self.patience.max(2000), ..Scene::default() };
        if besides.upright || !besides.fixed {
            self.tall = None;
        }
        if look.dark {
            scene.look = Arc::new(look);
            return scene;
        }
        let watched = besides.things.is_some();
        if let Some(things) = &besides.things {
            self.see(things, size, now);
            // (Someone the quick look misses: turned away, half behind something.)
            for person in things.iter().filter(|t| t.name == PERSON && t.score > 0.45) {
                if !look.people.iter().any(|p| overlap(p.rect, person.rect) > 0.25 || p.rect.intersect(person.rect).area() > p.rect.area() * 0.7) {
                    look.people.push(Person { rect: person.rect, score: person.score, face: None, eyes: None, print: Vec::new(), body: None });
                }
            }
        }
        // Someone on a screen or in a picture on the wall is not in the room. (A mirror shows
        // someone who is: only the second one is a picture of the first.)
        let several = look.people.len() > 1;
        let frames: Vec<Rect> = self.things.iter().filter(|t| super::objects::PICTURES.contains(&t.class) || (several && t.class == "mirror")).map(|t| t.rect).collect();
        look.people.retain(|p| {
            let rect = unit(p.rect, size);
            !frames.iter().any(|frame| frame.intersect(rect).is_positive() && frame.intersect(rect).area() > rect.area() * 0.85)
        });

        if !besides.fixed {
            self.pictures.clear();
        }
        // (While nothing moves he looks every five seconds only: nobody is lost by that.)
        let before = std::mem::replace(&mut self.looked, now);
        self.tracks.retain(|t| now.saturating_sub(t.seen) <= if t.seen == before { 3 * LOST } else { LOST });
        let alone = look.people.len() == 1 && self.tracks.len() == 1;
        let mut whose: Vec<Option<u32>> = vec![None; look.people.len()];
        let company = self.company(now);
        for (person, whose) in look.people.iter().zip(&mut whose) {
            let rect = unit(person.rect, size);
            let near = |t: &Track| overlap(t.rect, rect).max(0.5 - t.rect.center().distance(rect.center()) / t.rect.width().max(rect.width()));
            let same = self.tracks.iter().enumerate().filter(|(_, t)| t.seen < now || t.hits == 0).map(|(i, t)| (i, near(t))).max_by(|a, b| a.1.total_cmp(&b.1)).filter(|(_, near)| alone || *near > 0.2);
            let i = same.map_or(self.tracks.len(), |(i, _)| i);
            if same.is_none() {
                self.next += 1;
                self.tracks.push(Track { id: self.next, rect, seen: now, hits: 0, name: None, read: None, like: 0., plain: None, guest: false, strange: 0, doubt: 0, home: [None; 2], since: now, alive: false, picture: false });
            }
            let track = &mut self.tracks[i];
            (track.rect, track.seen, track.hits) = (rect, now, track.hits.saturating_add(1));
            // (Suddenly elsewhere: Sir in a hurry, or a photo he hid until now.)
            let jumped = same.is_some_and(|(_, near)| near <= 0.2);
            if jumped {
                (track.alive, track.name, track.read, track.plain, track.strange) = (false, None, None, None, 0);
            }
            if jumped || !besides.fixed {
                (track.home, track.since) = ([None; 2], now);
            }
            let spot = unit(person.face.unwrap_or(person.rect), size);
            let home = *track.home[usize::from(person.face.is_some())].get_or_insert(spot);
            if moved(home, spot, if person.face.is_some() { 0.12 } else { 0.3 }) {
                if std::mem::take(&mut track.picture) {
                    self.pictures.retain(|p| overlap(*p, home) < 0.5);
                }
                track.alive = true;
            } else if !track.alive && person.face.is_some() {
                let known = self.pictures.iter().any(|p| overlap(*p, spot) > 0.5);
                track.picture |= known || now.saturating_sub(track.since) > STILL;
                if track.picture && !known {
                    self.pictures.push(spot);
                }
            }
            if person.face.is_some() || person.body.is_some() {
                track.doubt = 0;
            } else if watched {
                let there = besides.things.iter().flatten().any(|t| t.name == PERSON && t.score > 0.35 && overlap(t.rect, person.rect) > 0.2);
                track.doubt = if there { 0 } else { track.doubt.saturating_add(1) };
            }
            if !person.print.is_empty() {
                let like = profiles.similarity(ME, &person.print);
                (track.read, track.like) = (Some(now), like.unwrap_or(0.));
                if track.like >= PLAIN {
                    track.plain = Some(now);
                } else if track.like >= AKIN && track.alive && alone && !company && track.plain.is_some_and(|at| now.saturating_sub(at) < LATELY) {
                    self.view = Some(person.print.clone());
                }
                if let Some(name) = profiles.identify(&person.print) {
                    (track.name, track.strange, track.guest) = (Some(name.to_string()), 0, name != ME);
                } else if like.is_some_and(|s| s < 0.25) {
                    track.strange = track.strange.saturating_add(1);
                    // (In company his place may have become someone else's as they passed: that face
                    // says so again and again.)
                    if company && track.strange >= 4 {
                        track.name.take_if(|name| name == ME);
                    }
                    // (Twice in a row: a blurred face is like nobody's.)
                    track.guest |= track.strange >= 2 && track.name.is_none();
                } else if !track.guest {
                    track.strange = 0;
                }
            }
            *whose = Some(track.id);
        }
        let real = |t: &&Track| t.seen == now && t.doubt < 2 && !t.picture;
        // Sir: whose face says so, the one most like him; else, of several whose faces were read, the
        // one much more like him than all the others; else the one who was him a moment ago; else the
        // only one here, or the only one of several who moves.
        // (His own photo is as like him, and does not move.)
        let like = |a: &&Track, b: &&Track| (a.like >= AKIN).cmp(&(b.like >= AKIN)).then(a.alive.cmp(&b.alive)).then(a.like.total_cmp(&b.like));
        let named = self.tracks.iter().filter(real).filter(|t| t.name.as_deref() == Some(ME)).max_by(like).map(|t| t.id);
        let read: Vec<&Track> = self.tracks.iter().filter(real).filter(|t| t.read.is_some_and(|at| now.saturating_sub(at) < 3000)).collect();
        let most = |t: &&&Track| t.like >= AKIN && read.len() > 1 && read.iter().all(|other| other.id == t.id || other.like < t.like - 0.15);
        let him = named.or_else(|| read.iter().find(most).map(|t| t.id));
        let stays = self.sir.filter(|id| self.tracks.iter().filter(real).any(|t| t.id == *id && !t.guest));
        // (Nor is it him while the first look at the face says it is someone else's.)
        let open: Vec<&Track> = self.tracks.iter().filter(real).filter(|t| !t.guest && t.strange == 0).collect();
        let only = |some: Vec<&Track>| <[&Track; 1]>::try_from(some).ok().map(|[one]| one.id);
        let sir = him.or(stays).or_else(|| only(open.clone())).or_else(|| only(open.iter().copied().filter(|t| t.alive).collect()));
        // A face that has not moved yet may be a photo's, and which of several is him may be
        // open: then he cannot tell yet whether Sir is here.
        let unsure = match sir {
            Some(id) => besides.fixed && self.tracks.iter().any(|t| t.id == id && !t.alive && t.home[1].is_some()),
            None => !open.is_empty(),
        };
        if sir.is_some() {
            self.sir = sir;
            // Who comes in beside him is someone else, and stays so when he leaves.
            for track in self.tracks.iter_mut().filter(|t| t.seen == now) {
                if Some(track.id) != sir {
                    track.guest = true;
                    track.name.take_if(|name| name == ME);
                } else if besides.typing {
                    // (However still he sits: a photo does not type.)
                    track.since = now;
                }
            }
        }
        for (person, id) in look.people.iter().zip(&whose) {
            let Some(track) = self.tracks.iter().find(|t| Some(t.id) == *id).filter(|t| real(t)) else { continue };
            let label = if sir == Some(track.id) { ME.to_string() } else { track.name.clone().unwrap_or_else(|| format!("person {}", track.id)) };
            scene.marks.push(Mark { label, class: PERSON, rect: track.rect, id: track.id, score: person.score, hits: track.hits });
        }
        // (Who comes in moves. A face that was there and does not is a photo as a rule.)
        scene.guests = self.tracks.iter().filter(real).filter(|t| Some(t.id) != sir && t.hits >= 3 && t.alive).count();
        scene.sir = sir.and_then(|id| whose.iter().position(|w| *w == Some(id)));
        // (Nobody to be seen while someone types: he leans out of the picture.)
        let typing = besides.typing && (scene.sir.is_some() || look.people.is_empty());
        scene.reading.present = (typing || !unsure).then_some(typing || scene.sir.is_some());
        if let Some(i) = scene.sir {
            let (person, rect) = (&look.people[i], unit(look.people[i].rect, size));
            scene.reading.standing = self.standing(person, size, &besides);
            scene.reading.slouching = self.sinks(person, size, &besides, scene.reading.standing, now);
            // Out at the side of the picture he walks away; gone from its middle he may only
            // have bent down, or the look missed him.
            let away = rect.left() < 0.04 || rect.right() > 0.96 || scene.reading.standing == Some(true);
            self.patience = if away { 2000 } else { 7000 };
            scene.patience = self.patience;
        }
        if now.saturating_sub(self.things_at) < 60_000 {
            scene.marks.extend(self.things.iter().cloned());
        }
        // (Someone showed a face, and not in one look only. The only one here may be Sir, not known yet.)
        let here: Vec<u32> = self.tracks.iter().filter(real).filter(|t| t.hits > 1 && t.home[1].is_some()).map(|t| t.id).collect();
        if here.iter().any(|id| Some(*id) != sir) && (sir.is_some() || here.len() > 1) {
            self.others = Some(now);
        }
        (look.at, look.company) = (now, self.company(now));
        scene.look = Arc::new(look);
        scene
    }

    /// The things of a new look, each with the number it had in the last one.
    fn see(&mut self, things: &[Thing], size: Vec2, now: u64) {
        let mut before = std::mem::take(&mut self.things);
        self.things_at = now;
        for thing in things.iter().filter(|t| t.name != PERSON) {
            let rect = unit(thing.rect, size);
            let near = |m: &Mark| overlap(m.rect, rect).max(0.5 - m.rect.center().distance(rect.center()) / m.rect.width().max(rect.width()));
            let same = before.iter().enumerate().filter(|(_, m)| m.class == thing.name).map(|(i, m)| (i, near(m))).max_by(|a, b| a.1.total_cmp(&b.1)).filter(|(_, near)| *near > 0.1);
            let (id, hits) = match same {
                Some((i, _)) => {
                    let known = before.swap_remove(i);
                    (known.id, known.hits.saturating_add(1))
                }
                None => {
                    self.next += 1;
                    (self.next, 1)
                }
            };
            self.things.push(Mark { label: thing.name.to_string(), class: thing.name, rect, id, score: thing.score, hits });
        }
    }

    /// His legs tell it where they show. Else his shoulders do, against how he sat at the desk:
    /// farther back he looks smaller, and everything moves towards the middle of the picture by
    /// as much. Standing, they are a good half of their own breadth higher than that.
    fn standing(&mut self, person: &Person, size: Vec2, besides: &Besides) -> Option<bool> {
        let shoulders = person.body.as_ref().and_then(|body| body.shoulders()).map(|(middle, broad)| Seat { y: middle.y / size.y, broad: broad / size.y });
        if let Some(standing) = person.body.as_ref().and_then(|body| body.standing()) {
            return Some(standing);
        }
        if !besides.fixed {
            self.seat = None;
            return None;
        }
        // (The head above the picture and nothing but a body in it: he stands at the desk.)
        let headless = person.face.is_none() && person.rect.top() < size.y * 0.02 && person.rect.height() > size.y * 0.6;
        let typing = besides.typing && person.face.is_some();
        if let (None, true, Some(seen)) = (self.seat, typing, shoulders) {
            self.seat = Some(seen);
        }
        let seat = self.seat.as_mut()?;
        if headless {
            return Some(true);
        }
        let seen = shoulders?;
        let expected = 0.5 + (seat.y - 0.5) * seen.broad / seat.broad;
        let risen = (expected - seen.y) / seen.broad;
        if typing {
            // (Slowly while he seems to stand: a click on the way out is no new way to sit, a
            // quarter of an hour of typing is.)
            let rate = if risen > 0.3 { 0.002 } else { 0.03 };
            seat.y += (seen.y - seat.y) * rate;
            seat.broad += (seen.broad - seat.broad) * rate;
        }
        if risen > 0.55 {
            Some(true)
        } else if risen < 0.3 {
            Some(false)
        } else {
            None
        }
    }

    /// Whether he lets himself sink at his desk: his face stands lower than where he holds it when
    /// he sits upright, by three tenths of its own height (some six centimetres). How high that is
    /// he picks up by himself while Sir works: he follows him up within seconds, down within half
    /// an hour. (In 28 minutes of strangers at a desk nobody was that low for longer than 6 s.)
    fn sinks(&mut self, person: &Person, size: Vec2, besides: &Besides, standing: Option<bool>, now: u64) -> Option<bool> {
        let face = person.face.filter(|face| standing == Some(false) && face.height() > size.y * 0.12)?;
        // (Over the middle of the picture, in heights of his face: the same near the camera and far.)
        let high = (size.y / 2.0 - face.center().y) / face.height();
        let (tall, at) = self.tall.get_or_insert((high, now));
        let passed = now.saturating_sub(*at).min(1000) as f32;
        *at = now;
        if besides.typing {
            *tall += (high - *tall) * passed / if high > *tall { 10_000.0 } else { 1_800_000.0 };
        }
        match *tall - high {
            low if low > 0.3 => Some(true),
            low if low < 0.2 => Some(false),
            _ => None,
        }
    }
}
