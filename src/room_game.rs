//! Rock, paper, scissors: he counts, both of you show a hand, and he says who has won. His own is
//! chosen before he looks at Sir's.
use super::{glance, hands::Sign, lock, shown, Hands, Session, Want};
use crate::tools::ToolContext;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tracing::info;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Throw {
    Rock,
    Paper,
    Scissors,
}

const COUNT: &str = "Rock, paper, scissors, shoot.";

/// Sir's points, his own, and when the last round was.
static SCORE: Mutex<Option<([u32; 2], Instant)>> = Mutex::new(None);

/// While a round is on, what the hands show is a throw and steers nothing.
static PLAYING: AtomicBool = AtomicBool::new(false);

pub(super) fn playing() -> bool {
    PLAYING.load(Ordering::Acquire)
}

struct Round;

impl Drop for Round {
    fn drop(&mut self) {
        PLAYING.store(false, Ordering::Release);
    }
}

/// "Another round", "what's the score?", right after a round.
pub(super) fn just_played() -> bool {
    lock(&SCORE).is_some_and(|(_, at)| at.elapsed() < Duration::from_secs(120))
}

impl Throw {
    /// What a sign stands for: a fist may have its thumb out, and paper its fingers together.
    fn of(sign: Sign) -> Option<Self> {
        Some(match sign {
            Sign::Fist | Sign::ThumbUp | Sign::ThumbDown => Self::Rock,
            Sign::Palm | Sign::Four => Self::Paper,
            Sign::Two | Sign::Three | Sign::Grip => Self::Scissors,
            _ => return None,
        })
    }

    fn name(self) -> &'static str {
        ["rock", "paper", "scissors"][self as usize]
    }

    fn beats(self, other: Self) -> bool {
        (self as usize + 3 - other as usize) % 3 == 1
    }
}

/// What the looks agree on: more than half of those that showed a hand.
fn agreed(throws: &[Throw]) -> Option<Throw> {
    [Throw::Rock, Throw::Paper, Throw::Scissors].into_iter().find(|throw| 2 * throws.iter().filter(|t| *t == throw).count() > throws.len())
}

/// The round in words, and the score after it.
fn told(sir: Throw, his: Throw, score: &mut [u32; 2]) -> String {
    let line = |a: Throw, b: Throw| format!("{} {} {}", crate::kit_notes::capitalised(a.name()), if a == Throw::Scissors { "beat" } else { "beats" }, b.name());
    let who = match () {
        _ if sir == his => return format!("{} for both of us, Sir. A draw.", crate::kit_notes::capitalised(his.name())),
        _ if sir.beats(his) => {
            score[0] += 1;
            format!("{}: your point, Sir.", line(sir, his))
        }
        _ => {
            score[1] += 1;
            format!("{}: my point, Sir.", line(his, sir))
        }
    };
    format!("{who} {}.", stands(*score))
}

/// "Two to one for you".
fn stands([you, me]: [u32; 2]) -> String {
    let word = |n: u32| crate::hud_board::number_words(n as usize);
    let line = match you.cmp(&me) {
        std::cmp::Ordering::Equal => format!("{} all", word(you)),
        std::cmp::Ordering::Greater => format!("{} to {} for you", word(you), word(me)),
        std::cmp::Ordering::Less => format!("{} to {} for me", word(me), word(you)),
    };
    crate::kit_notes::capitalised(&line)
}

pub(super) fn score() -> String {
    lock(&SCORE).map_or("We haven't played yet, Sir.".into(), |(points, _)| format!("{}, Sir.", stands(points)))
}

/// What Sir shows within the next seconds: what the last five looks at a hand agree on, or three on a PC
/// that has much to do.
async fn throw(session: &Session) -> Option<Throw> {
    let until = Instant::now() + Duration::from_millis(3500);
    let mut seen: Vec<Throw> = Vec::new();
    while Instant::now() < until {
        let looks = session.look(session.desk(), Want { names: false, hands: Hands::All }, 5, false, Duration::from_millis(1500)).await;
        seen.extend(looks.iter().filter_map(|s| s.scene.look.hands.iter().filter(|h| shown(h, s.scene.look.size)).find_map(|h| Throw::of(h.sign()?))));
        seen.drain(..seen.len().saturating_sub(5));
        if let Some(throw) = agreed(&seen).filter(|_| seen.len() >= 3) {
            return Some(throw);
        }
    }
    None
}

pub(super) async fn play(tools: &ToolContext) -> Result<String, String> {
    let (session, camera) = glance(tools).await?;
    PLAYING.store(true, Ordering::Release);
    let round = Round;
    let his = [Throw::Rock, Throw::Paper, Throw::Scissors][(uuid::Uuid::new_v4().as_u128() % 3) as usize];
    let say = tools.stark.events.clone();
    let hushed = crate::speech_gate::hushed_at();
    tokio::spawn(async move {
        let _camera = camera;
        // (He counts aloud: "shoot" is his last word. Without a voice he waits as long.)
        let (began, mut heard) = (Instant::now(), None::<Instant>);
        while began.elapsed() < Duration::from_secs(9) {
            if crate::tts::output_level() > 0.01 {
                heard = Some(Instant::now());
            }
            if heard.map_or(began.elapsed() > Duration::from_secs(4), |at| at.elapsed() > Duration::from_millis(450)) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(40)).await;
        }
        // ("Stop" ends it: no throw, no point, no word.)
        let sir = if crate::speech_gate::hushed_at() == hushed { throw(&session).await } else { None };
        drop(round);
        if crate::speech_gate::hushed_at() != hushed {
            return;
        }
        info!("[camera] Rock, paper, scissors: Sir shows {sir:?}, he {his:?}");
        let line = match sir {
            Some(sir) => {
                let mut score = lock(&SCORE);
                let mut points = score.filter(|(_, at)| at.elapsed() < Duration::from_secs(600)).map_or([0, 0], |(points, _)| points);
                let line = told(sir, his, &mut points);
                *score = Some((points, Instant::now()));
                line
            }
            None => "I saw no hand I could count, Sir.".into(),
        };
        let _ = say.send(crate::stark::StarkEvent::Say(line));
    });
    Ok(crate::kit::say(COUNT, COUNT))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_throw_beats_one_and_loses_to_one() {
        use Throw::*;
        for (a, b) in [(Paper, Rock), (Scissors, Paper), (Rock, Scissors)] {
            assert!(a.beats(b) && !b.beats(a) && !a.beats(a), "{a:?} {b:?}");
        }
        let mut score = [0, 0];
        assert_eq!(told(Paper, Rock, &mut score), "Paper beats rock: your point, Sir. One to zero for you.");
        assert_eq!(told(Paper, Scissors, &mut score), "Scissors beat paper: my point, Sir. One all.");
        assert_eq!(told(Rock, Rock, &mut score), "Rock for both of us, Sir. A draw.");
        assert_eq!((told(Scissors, Rock, &mut score).as_str(), score), ("Rock beats scissors: my point, Sir. Two to one for me.", [1, 2]));
        assert_eq!(stands([0, 0]), "Zero all");
    }

    #[test]
    fn a_throw_is_what_most_looks_say() {
        use Throw::*;
        assert_eq!(agreed(&[Rock, Scissors, Scissors, Scissors, Paper]), Some(Scissors));
        assert_eq!(agreed(&[Rock, Scissors, Paper, Rock]), None);
        assert_eq!(agreed(&[]), None);
        assert_eq!(Throw::of(Sign::Palm), Some(Paper));
        assert_eq!(Throw::of(Sign::Point), None);
    }
}
