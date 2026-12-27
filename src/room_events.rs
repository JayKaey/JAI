//! Edges, never the first frame. Unknown observations cannot stand in for
//! an empty room, a seated person or an absent headset.
use super::hands::Sign;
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
    /// Someone besides Sir.
    Visitor,
    /// He has sat with his head low for a while.
    Slouch,
    Sign(Sign),
}

impl Event {
    pub const ALL: [Self; 16] = [
        Self::Stand,
        Self::Sit,
        Self::PutOn,
        Self::TakeOff,
        Self::Leave(Some(true)),
        Self::Leave(Some(false)),
        Self::Leave(None),
        Self::Return,
        Self::Visitor,
        Self::Slouch,
        Self::Sign(Sign::ThumbUp),
        Self::Sign(Sign::ThumbDown),
        Self::Sign(Sign::Two),
        Self::Sign(Sign::Ok),
        Self::Sign(Sign::Rock),
        Self::Sign(Sign::Call),
    ];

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
            Self::Visitor => "someone else comes in",
            Self::Slouch => "I slouch",
            Self::Sign(sign) => sign.words(),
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
            Self::Visitor => "Someone else is in the room, Sir.",
            Self::Slouch => "You're slouching, Sir.",
            Self::Sign(_) => "I saw your sign.",
        }
    }

    pub fn accepts(self, happened: Self) -> bool {
        self == happened || matches!((self, happened), (Self::Leave(None), Self::Leave(_)))
    }

    /// The order first: "pause the music when I leave the room".
    pub fn at_the_end(s: &str) -> Option<(Self, &str)> {
        [" whenever ", " every time ", " each time ", " as soon as ", " when ", " if ", " jedes mal wenn ", " jedes wenn ", " immer wenn ", " wenn ", " sobald ", " falls "].iter().find_map(|joint| {
            let (order, event) = s.rsplit_once(joint)?;
            Self::said(event).filter(|(_, rest)| rest.is_empty()).map(|(event, _)| (event, order))
        })
    }

    pub fn said(s: &str) -> Option<(Self, &str)> {
        use Event::*;
        if !["i ", "im ", "ich ", "someone ", "somebody ", "anyone ", "another ", "jemand "].iter().any(|start| s.starts_with(start)) {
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
            (
                Leave(None),
                &[
                    "i leave the room",
                    "i leave my room",
                    "i walk out of the room",
                    "i walk out of my room",
                    "i go out of the room",
                    "i go out of my room",
                    "i get out of the room",
                    "i get out of my room",
                    "ich das zimmer verlasse",
                    "ich mein zimmer verlasse",
                    "ich den raum verlasse",
                    "ich aus dem zimmer gehe",
                    "ich aus meinem zimmer gehe",
                    "ich aus dem raum gehe",
                ],
            ),
            (
                Return,
                &[
                    "i return to the room",
                    "i return to my room",
                    "i come back into the room",
                    "i come back into my room",
                    "i come back to the room",
                    "i come back to my room",
                    "i come back in",
                    "i come into the room",
                    "i come into my room",
                    "i walk into the room",
                    "i walk into my room",
                    "i enter the room",
                    "i enter my room",
                    "ich ins zimmer komme",
                    "ich zurück ins zimmer komme",
                    "ich wieder ins zimmer komme",
                    "ich in mein zimmer komme",
                    "ich zurück in mein zimmer komme",
                    "ich wieder in mein zimmer komme",
                    "ich wieder reinkomme",
                    "ich das zimmer betrete",
                    "ich mein zimmer betrete",
                ],
            ),
            (
                Visitor,
                &[
                    "someone else comes in",
                    "someone comes in",
                    "somebody comes in",
                    "somebody comes into my room",
                    "anyone comes in",
                    "anyone comes into my room",
                    "someone walks in",
                    "someone is in my room",
                    "someone else enters the room",
                    "someone else enters my room",
                    "someone else comes into the room",
                    "someone else comes into my room",
                    "somebody else comes in",
                    "someone comes into my room",
                    "someone comes into the room",
                    "someone enters my room",
                    "someone enters the room",
                    "someone walks into my room",
                    "somebody enters my room",
                    "anyone enters my room",
                    "another person comes in",
                    "another person enters the room",
                    "jemand anderes ins zimmer kommt",
                    "jemand in mein zimmer kommt",
                    "jemand ins zimmer kommt",
                    "jemand mein zimmer betritt",
                    "jemand anderes reinkommt",
                    "jemand reinkommt",
                ],
            ),
            (
                Slouch,
                &[
                    "i slouch", "i am slouching", "im slouching", "i start slouching", "i start to slouch", "i begin to slouch", "i slump", "i am slumping", "im slumping", "i sit hunched over",
                    "i hunch over", "im hunched over", "i am hunched over", "i sit badly", "i have bad posture", "i have a bad posture", "ich krumm sitze", "ich krumm dasitze", "ich schlecht sitze",
                    "ich einen buckel mache",
                ],
            ),
            (Sign(super::hands::Sign::ThumbUp), &["i give a thumbs up", "i give you a thumbs up", "i show a thumbs up", "i do a thumbs up", "i put my thumb up", "ich den daumen hoch mache", "ich daumen hoch zeige", "ich einen daumen hoch zeige", "ich dir einen daumen hoch gebe"]),
            (Sign(super::hands::Sign::ThumbDown), &["i give a thumbs down", "i give you a thumbs down", "i show a thumbs down", "i do a thumbs down", "i put my thumb down", "ich den daumen runter mache", "ich daumen runter zeige", "ich einen daumen runter zeige"]),
            (Sign(super::hands::Sign::Two), &["i show a peace sign", "i make a peace sign", "i do a peace sign", "i show the peace sign", "i make the peace sign", "i do the peace sign", "i make a victory sign", "i show two fingers", "ich ein peace zeichen mache", "ich das peace zeichen mache", "ich peace zeige", "ich zwei finger zeige"]),
            (Sign(super::hands::Sign::Ok), &["i make an ok sign", "i show an ok sign", "i do an ok sign", "i make the ok sign", "i show the ok sign", "i do the ok sign", "i make an okay sign", "i make the okay sign", "ich ein ok zeichen mache", "ich das ok zeichen mache", "ich ok zeige"]),
            (Sign(super::hands::Sign::Rock), &["i make the rock sign", "i make a rock sign", "i show the rock sign", "i do the rock sign", "i make the metal sign", "i make the devil horns", "i show the horns", "ich das rock zeichen mache", "ich das metal zeichen mache"]),
            (Sign(super::hands::Sign::Call), &["i make the phone sign", "i make the call sign", "i show the phone sign", "i make a phone sign", "i make the shaka sign", "ich das telefon zeichen mache", "ich das anruf zeichen mache"]),
        ];
        let short: &[(Self, &[&str])] =
            &[
                (Leave(None), &["i leave home", "i leave the house", "i leave", "ich das haus verlasse", "ich aus dem haus gehe", "ich gehe", "ich weggehe", "ich rausgehe"]),
                (
                    Return,
                    &[
                        "i come back", "i get back", "i return", "i am back", "im back", "i come home from work", "i get home from work", "i come home from school", "i get home from school", "i come home", "i get home", "i arrive home", "im home", "i am home",
                        "ich zurückkomme", "ich wiederkomme", "ich wieder da bin", "ich zurück bin", "ich nach hause komme", "ich heimkomme", "ich zuhause bin", "ich zu hause bin", "ich daheim bin",
                    ],
                ),
            ];
        let among = |phrases: &[(Self, &[&str])]| {
            phrases.iter().find_map(|(event, choices)| {
                let tail = choices.iter().find_map(|phrase| s.strip_prefix(phrase).filter(|s| s.is_empty() || s.starts_with(' ')))?;
                Some((*event, tail.trim().trim_start_matches("then ").trim_start_matches("dann ")))
            })
        };
        // ("When I leave Discord" is the program's, "when I come back from school" is later.)
        among(phrases).or_else(|| among(short).filter(|(_, order)| order.is_empty() || order.starts_with("say ") || crate::ears::COMMAND_VERBS.contains(&order.split(' ').next().unwrap_or(""))))
    }
}

#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub struct Reading {
    pub present: Option<bool>,
    pub standing: Option<bool>,
    pub wearing: Option<bool>,
    /// His head is low for how he sits when he sits upright.
    pub slouching: Option<bool>,
}

/// Something he sees that is so or is not. It is held for `KEEP` milliseconds after the last
/// look that told, and turns once three looks in a row say so.
#[derive(Default)]
struct Stable<const KEEP: u64> {
    value: Option<bool>,
    last: u64,
    /// What it seems to turn to: since when, the last look that said so, and how many did.
    turning: Option<(bool, u64, u64, usize)>,
}

impl<const KEEP: u64> Stable<KEEP> {
    fn recent(&self, now: u64) -> Option<bool> {
        self.value.filter(|_| now.saturating_sub(self.last) <= KEEP)
    }

    fn update(&mut self, now: u64, sample: Option<bool>) -> Option<bool> {
        if now.saturating_sub(self.last) > KEEP {
            self.value = None;
        }
        self.turning = self.turning.filter(|(_, _, latest, _)| now.saturating_sub(*latest) <= 2500);
        let next = sample?;
        if self.value == Some(next) {
            self.last = now;
            self.turning = None;
            return None;
        }
        let (_, since, latest, count) = match &mut self.turning {
            Some(turning) if turning.0 == next => turning,
            turning => turning.insert((next, now, now, 0)),
        };
        *latest = now;
        *count += 1;
        if *count < 3 || now.saturating_sub(*since) < 500 {
            return None;
        }
        self.turning = None;
        self.last = now;
        self.value.replace(next).map(|_| next)
    }
}

/// He slouches once his head has been low this long, not when he looks at the keys for a moment.
/// Then he is not told again for a while.
const SLOUCHES: u64 = 20_000;
const LEFT_ALONE: u64 = 300_000;

/// The longest he may be without a look and still know what happened in between.
pub(super) const GAP: u64 = 4000;

#[derive(Default)]
pub(super) struct Edges {
    last: Option<u64>,
    here: Option<bool>,
    arriving: Option<u64>,
    leaving: Option<(u64, Option<bool>)>,
    posture: Stable<5000>,
    /// (What he wears is looked at closely now and then only: `watch`.)
    gear: Stable<20_000>,
    /// Whether his head is low, since when, and from when on that may be told (again).
    low: Stable<5000>,
    sunk: Option<u64>,
    tells: u64,
}

impl Edges {
    /// The looks were broken off: what he did meanwhile is unknown. That he was out is still so,
    /// unless another camera with another view came or went.
    pub fn interrupted(&mut self, other_view: bool) {
        *self = Self { here: self.here.filter(|here| !here && !other_view), tells: self.tells, ..Self::default() };
    }

    pub fn reading(&self, now: u64) -> Reading {
        let fresh = self.last.is_some_and(|t| now.saturating_sub(t) <= GAP);
        match self.here.filter(|_| fresh) {
            Some(true) if self.leaving.is_none() => Reading { present: Some(true), standing: self.posture.recent(now), wearing: self.gear.recent(now), slouching: self.low.recent(now) },
            Some(false) => Reading { present: Some(false), ..Reading::default() },
            _ => Reading::default(),
        }
    }

    /// Something is about to be told: the next looks come quickly.
    pub fn pending(&self) -> bool {
        self.leaving.is_some() || self.arriving.is_some() || self.posture.turning.is_some() || self.gear.turning.is_some()
    }

    /// Whether he seems to be leaving.
    pub fn leaving(&self) -> bool {
        self.leaving.is_some()
    }

    /// Whether his headset seems to have gone on or off.
    pub fn doubts_headset(&self) -> bool {
        self.gear.turning.is_some()
    }

    /// `patience`: how long Sir may be out of view (milliseconds) before he has left.
    pub fn update(&mut self, now: u64, seen: Reading, patience: u64) -> Vec<Event> {
        let mut events = Vec::new();
        if self.last.is_some_and(|t| now.saturating_sub(t) > GAP) {
            self.interrupted(false);
        }
        // (The dark, or a picture that says nothing, tells of no arrival and no departure.)
        let Some(present) = seen.present else {
            (self.arriving, self.leaving) = (None, None);
            return events;
        };
        self.last = Some(now);
        if present {
            self.leaving = None;
            if self.here != Some(true) && now.saturating_sub(*self.arriving.get_or_insert(now)) >= 500 {
                if self.here == Some(false) {
                    events.push(Event::Return);
                }
                (self.here, self.arriving) = (Some(true), None);
            }
            if let Some(up) = self.posture.update(now, seen.standing) {
                events.push(if up { Event::Stand } else { Event::Sit });
            }
            if let Some(on) = self.gear.update(now, seen.wearing) {
                events.push(if on { Event::PutOn } else { Event::TakeOff });
            }
            self.low.update(now, seen.slouching);
            self.sunk = self.sunk.or(Some(now)).filter(|_| self.low.recent(now) == Some(true));
            // (Not of one whose face is out of sight now: he may be getting up.)
            if seen.slouching == Some(true) && self.sunk.is_some_and(|since| now - since >= SLOUCHES) && now >= self.tells {
                self.tells = now + LEFT_ALONE;
                events.push(Event::Slouch);
            }
            return events;
        }
        self.arriving = None;
        if self.here != Some(false) {
            let wearing = self.gear.recent(now);
            let (since, wearing) = *self.leaving.get_or_insert((now, wearing));
            if now.saturating_sub(since) >= patience {
                if self.here == Some(true) {
                    events.push(Event::Leave(wearing));
                }
                *self = Self { here: Some(false), last: Some(now), ..Self::default() };
            }
        }
        events
    }
}
