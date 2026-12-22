//! Edges, never the first frame. Unknown observations cannot stand in for
//! an empty room, a seated person or an absent headset.
use serde::{Deserialize, Serialize};

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Event {
    Stand,
    Sit,
    PutOn,
    TakeOff,
    Leave(Option<bool>),
    Return,
}

impl Event {
    pub const ALL: [Self; 8] = [Self::Stand, Self::Sit, Self::PutOn, Self::TakeOff, Self::Leave(Some(true)), Self::Leave(Some(false)), Self::Leave(None), Self::Return];

    pub fn words(self) -> &'static str {
        match self {
            Self::Stand => "I stand up",
            Self::Sit => "I sit down",
            Self::PutOn => "I put my headset on",
            Self::TakeOff => "I take my headset off",
            Self::Leave(Some(true)) => "I leave the room with my headset on",
            Self::Leave(Some(false)) => "I leave the room with my headset off",
            Self::Leave(None) => "I leave the room",
            Self::Return => "I return to the room",
        }
    }

    pub fn news(self) -> &'static str {
        match self {
            Self::Stand => "You stood up.",
            Self::Sit => "You sat down.",
            Self::PutOn => "You put your headset on.",
            Self::TakeOff => "You took your headset off.",
            Self::Leave(Some(true)) => "You left my view wearing your headset.",
            Self::Leave(Some(false)) => "You left my view without your headset on.",
            Self::Leave(None) => "You left my view.",
            Self::Return => "You're back in view.",
        }
    }

    pub fn accepts(self, happened: Self) -> bool {
        self == happened || matches!((self, happened), (Self::Leave(None), Self::Leave(_)))
    }

    pub fn said(s: &str) -> Option<(Self, &str)> {
        use Event::*;
        if !s.starts_with("i ") && !s.starts_with("ich ") {
            return None;
        }
        let phrases: &[(Self, &[&str])] = &[
            (
                Stand,
                &["i stand up from my chair", "i get up from my chair", "i get out of my chair", "i get up from my desk", "i stand up", "ich vom stuhl aufstehe", "ich aufstehe"],
            ),
            (Sit, &["i sit down in my chair", "i sit down on my chair", "i sit down at my desk", "i sit back down", "i sit down", "ich mich hinsetze", "ich mich setze"]),
            (
                PutOn,
                &[
                    "i put my headset on",
                    "i put on my headset",
                    "i put my headphones on",
                    "i put on my headphones",
                    "i put my head set on",
                    "ich mein headset aufsetze",
                    "ich meine kopfhörer aufsetze",
                ],
            ),
            (
                TakeOff,
                &[
                    "i take my headset off",
                    "i take off my headset",
                    "i remove my headset",
                    "i take my headphones off",
                    "i take off my headphones",
                    "i take my head set off",
                    "ich mein headset abnehme",
                    "ich mein headset absetze",
                    "ich meine kopfhörer abnehme",
                ],
            ),
            (
                Leave(Some(true)),
                &[
                    "i leave the room with my headset on",
                    "i leave the room wearing my headset",
                    "i leave my room with my headset on",
                    "i leave the room with my headphones on",
                    "ich mit headset das zimmer verlasse",
                    "ich mit meinem headset den raum verlasse",
                ],
            ),
            (
                Leave(Some(false)),
                &[
                    "i leave the room with my headset off",
                    "i leave my room with my headset off",
                    "i leave the room without my headset",
                    "i leave the room with my headphones off",
                    "ich ohne headset das zimmer verlasse",
                    "ich ohne mein headset den raum verlasse",
                ],
            ),
            (Leave(None), &["i leave the room", "i leave my room", "i walk out of the room", "ich das zimmer verlasse", "ich den raum verlasse"]),
            (Return, &["i return to the room", "i come back into the room", "i enter the room", "ich ins zimmer komme", "ich zurück ins zimmer komme"]),
        ];
        for (event, choices) in phrases {
            for phrase in *choices {
                if let Some(tail) = s.strip_prefix(phrase).filter(|s| s.is_empty() || s.starts_with(' ')) {
                    return Some((*event, tail.trim().trim_start_matches("then ").trim_start_matches("dann ")));
                }
            }
        }
        None
    }
}

#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub struct Reading {
    pub present: Option<bool>,
    pub standing: Option<bool>,
    pub wearing: Option<bool>,
}

#[derive(Default)]
struct Stable {
    value: Option<bool>,
    last: u64,
    candidate: Option<(bool, u64, usize)>,
}

impl Stable {
    fn recent(&self, now: u64) -> Option<bool> {
        self.value.filter(|_| now.saturating_sub(self.last) <= 1500)
    }

    fn update(&mut self, now: u64, sample: Option<bool>) -> Option<bool> {
        if now.saturating_sub(self.last) > 2500 {
            self.value = None;
        }
        let Some(next) = sample else {
            self.candidate = None;
            return None;
        };
        if self.value == Some(next) {
            self.last = now;
            self.candidate = None;
            return None;
        }
        let (wanted, since, count) = self.candidate.get_or_insert((next, now, 0));
        if *wanted != next {
            (*wanted, *since, *count) = (next, now, 0);
        }
        *count += 1;
        if *count < 3 || now.saturating_sub(*since) < 550 {
            return None;
        }
        self.candidate = None;
        self.last = now;
        self.value.replace(next).map(|_| next)
    }
}

#[derive(Default)]
pub(super) struct Edges {
    last: Option<u64>,
    here: Option<bool>,
    arriving: Option<u64>,
    leaving: Option<(u64, Option<bool>)>,
    posture: Stable,
    gear: Stable,
}

impl Edges {
    pub fn reading(&self, now: u64) -> Reading {
        if self.here != Some(true) || self.leaving.is_some() || self.last.is_none_or(|t| now.saturating_sub(t) > 1500) {
            return Reading::default();
        }
        Reading { present: self.here, standing: self.posture.recent(now), wearing: self.gear.recent(now) }
    }

    pub fn update(&mut self, now: u64, seen: Reading, continuous: bool) -> Vec<Event> {
        let mut events = Vec::new();
        if !continuous || self.last.is_some_and(|t| now.saturating_sub(t) > 1500) {
            *self = Self::default();
            if !continuous {
                return events;
            }
        }
        self.last = Some(now);
        match seen.present {
            Some(true) => {
                self.leaving = None;
                if self.here != Some(true) && now.saturating_sub(*self.arriving.get_or_insert(now)) >= 550 {
                    if self.here == Some(false) {
                        events.push(Event::Return);
                    }
                    self.here = Some(true);
                }
                if let Some(up) = self.posture.update(now, seen.standing) {
                    events.push(if up { Event::Stand } else { Event::Sit });
                }
                if let Some(on) = self.gear.update(now, seen.wearing) {
                    events.push(if on { Event::PutOn } else { Event::TakeOff });
                }
            }
            Some(false) if self.here == Some(true) => {
                let (since, wearing) = *self.leaving.get_or_insert((now, self.gear.recent(now)));
                if now.saturating_sub(since) >= 4500 {
                    events.push(Event::Leave(wearing));
                    *self = Self { here: Some(false), last: Some(now), ..Self::default() };
                }
            }
            _ => {
                self.arriving = None;
                self.leaving = None;
                if seen.present.is_none() {
                    // A stranger or a crossed track cannot turn into a departure.
                    self.here = None;
                    self.posture = Stable::default();
                    self.gear = Stable::default();
                }
            }
        }
        events
    }
}
