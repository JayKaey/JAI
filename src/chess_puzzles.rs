//! Chess puzzles (2026-12-24): a position somebody really had, and one line of moves in it that is
//! right. The other side's move opens it, Sir finds his; where it is mate, any mate will do. They
//! are a choice of 2,991 from Lichess's collection, which is free of any right (CC0), in
//! `assets/chess_puzzles.txt`: rating, position, moves, themes. The next is always near his own
//! rating, which moves as ratings do (kit store `chess`). `chess` plays them on its board.

use crate::chess::TOOL;
use crate::chess_engine::{square_of, Kind, Move, Position};
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

static ALL: LazyLock<Vec<&'static str>> = LazyLock::new(|| include_str!("../assets/chess_puzzles.txt").lines().collect());

/// How he does.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Score {
    pub rating: f32,
    pub tried: u32,
    pub solved: u32,
    /// Solved one after the other, now and at most.
    pub streak: u32,
    pub best: u32,
    /// Those he had already, by their place in the collection.
    had: Vec<usize>,
}

impl Default for Score {
    fn default() -> Self {
        Self { rating: 800.0, tried: 0, solved: 0, streak: 0, best: 0, had: Vec::new() }
    }
}

impl Score {
    pub fn kept() -> Self {
        crate::kit::get(TOOL, "puzzles").and_then(|kept| serde_json::from_value(kept).ok()).unwrap_or_default()
    }

    pub fn keep(&self) {
        crate::chess::write_down("puzzles", || serde_json::to_value(self).ok());
    }

    /// One more, of that rating, solved or not: by how much his own moves. (Far at first, so that
    /// it soon stands where he does.)
    fn count(&mut self, rating: u32, solved: bool) -> i32 {
        let step = match self.tried {
            ..10 => 80.0,
            10..30 => 40.0,
            _ => 20.0,
        };
        let expected = 1.0 / (1.0 + 10f32.powf((rating as f32 - self.rating) / 400.0));
        let was = self.rating;
        self.rating = (self.rating + step * (f32::from(solved) - expected)).clamp(100.0, 3_200.0);
        self.tried += 1;
        self.solved += u32::from(solved);
        self.streak = if solved { self.streak + 1 } else { 0 };
        self.best = self.best.max(self.streak);
        self.rating.round() as i32 - was.round() as i32
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    /// He is at it, and has made no mistake.
    Open,
    Failed,
    Solved,
}

#[derive(Clone)]
pub struct Puzzle {
    number: usize,
    pub rating: u32,
    pub start: Position,
    /// All of it: the other side's first move, his, the answer …
    pub moves: Vec<Move>,
    pub themes: String,
    pub state: State,
    /// Where his last move went, and whether it was right: a sign stands there.
    pub sign: Option<(u8, bool)>,
    /// How far he was helped: which piece, then the move.
    pub helped: u8,
    /// His figures, and what this one did to his rating.
    pub score: Score,
    pub change: Option<i32>,
}

impl Puzzle {
    pub fn read(number: usize) -> Option<Self> {
        let [rating, position, moves, themes] = ALL.get(number)?.split('\t').collect::<Vec<_>>()[..] else { return None };
        let moves = moves.split(' ').map(|m| Some(Move { from: square_of(m.get(..2)?)?, to: square_of(m.get(2..4)?)?, becomes: m.get(4..5).and_then(|k| Some([Kind::Knight, Kind::Bishop, Kind::Rook, Kind::Queen]["nbrq".find(k)?])) })).collect::<Option<_>>()?;
        let themes = themes.split(' ').map(words).collect::<Vec<_>>().join(", ");
        Some(Self { number, rating: rating.parse().ok()?, start: Position::read(position)?, moves, themes, state: State::Open, sign: None, helped: 0, score: Score::kept(), change: None })
    }

    /// The next one: near his rating, or `harder` by so many steps; not the one before him, nor one
    /// he had.
    pub fn next(harder: i32, before: Option<&Puzzle>) -> Option<Self> {
        let mut score = Score::kept();
        if score.had.len() + 60 > ALL.len() {
            score.had.clear();
        }
        let want = score.rating as i32 + harder * 250;
        let rating = |i: usize| ALL[i].split('\t').next().and_then(|rating| rating.parse::<i32>().ok()).unwrap_or(0);
        let mut near: Vec<(i32, usize)> = (0..ALL.len()).filter(|i| !score.had.contains(i) && before.is_none_or(|p| p.number != *i)).map(|i| ((rating(i) - want).abs(), i)).collect();
        near.sort_unstable();
        near.truncate(30);
        let luck = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.subsec_micros() as usize);
        Self::read(near.get(luck % near.len().max(1))?.1)
    }

    /// The first word on it counts: solved without help, or not. With help it leaves his rating as
    /// it is.
    pub fn settle(&mut self, solved: bool) {
        if self.state != State::Open {
            return;
        }
        self.state = if solved { State::Solved } else { State::Failed };
        self.score.had.push(self.number);
        if self.helped == 0 || !solved {
            self.change = Some(self.score.count(self.rating, solved));
        }
    }
}

/// A theme as Lichess names it, in words ("backRankMate": back rank mate).
fn words(theme: &str) -> String {
    match theme {
        "xRayAttack" => "X-ray attack".into(),
        "enPassant" => "en passant".into(),
        "exposedKing" => "an open king".into(),
        _ => {
            let mut out = String::new();
            for c in theme.chars() {
                if c.is_uppercase() || c.is_ascii_digit() {
                    out.push(' ');
                }
                out.extend(c.to_lowercase());
            }
            out
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_puzzle_can_be_played_as_it_is_written() {
        assert!(ALL.len() > 2_900, "{}", ALL.len());
        for number in 0..ALL.len() {
            let puzzle = Puzzle::read(number).unwrap_or_else(|| panic!("{}", ALL[number]));
            assert!(puzzle.moves.len() >= 2 && puzzle.moves.len() % 2 == 0 && !puzzle.themes.is_empty(), "{}", ALL[number]);
            let mut p = puzzle.start.clone();
            for m in &puzzle.moves {
                assert!(p.legal().contains(m), "{}: {m:?}", ALL[number]);
                p = p.after(*m);
            }
            assert!(!puzzle.themes.contains("mate in") || p.check() && p.legal().is_empty(), "{}", ALL[number]);
        }
    }

    #[test]
    fn the_next_one_is_near_his_rating() {
        let _one = crate::kit::test_lock();
        crate::kit::clear(TOOL);
        let first = Puzzle::next(0, None).unwrap();
        assert!(first.rating.abs_diff(800) < 60, "{}", first.rating);
        assert!(Puzzle::next(1, None).unwrap().rating.abs_diff(1_050) < 60 && Puzzle::next(-1, None).unwrap().rating.abs_diff(550) < 60);
        assert!((0..20).all(|_| Puzzle::next(0, Some(&first)).unwrap().number != first.number), "never the same again");
        crate::kit::clear(TOOL);
    }

    #[test]
    fn his_rating_goes_up_and_down() {
        let _one = crate::kit::test_lock();
        crate::kit::clear(TOOL);
        let settle = |puzzle: &mut Puzzle, solved: bool| {
            puzzle.settle(solved);
            puzzle.score.keep();
        };
        let mut one = Puzzle::next(0, None).unwrap();
        settle(&mut one, true);
        let kept = Score::kept();
        assert_eq!((one.state, kept.tried, kept.solved, kept.streak, kept.had.len()), (State::Solved, 1, 1, 1, 1));
        assert!((35..=45).contains(&one.change.unwrap()), "{:?}", one.change);
        settle(&mut one, false);
        assert_eq!(Score::kept(), kept, "it counts once");
        // With a hint it is solved, and his rating stays; a wrong move counts, hint or not.
        let mut helped = Puzzle::next(0, None).unwrap();
        helped.helped = 1;
        let before = Score::kept().rating;
        settle(&mut helped, true);
        assert_eq!((helped.change, Score::kept().rating), (None, before));
        let mut wrong = Puzzle::next(0, None).unwrap();
        settle(&mut wrong, false);
        assert!(wrong.change.unwrap() < 0 && Score::kept().streak == 0 && Score::kept().best >= 1);
        // Where he solves what is as hard as 1500, it soon says so.
        let mut score = Score::default();
        for turn in 0..60 {
            score.count(score.rating as u32, score.rating < 1_500.0 || turn % 2 == 0);
        }
        assert!((1_350.0..1_650.0).contains(&score.rating), "{}", score.rating);
        crate::kit::clear(TOOL);
    }

    #[test]
    fn a_theme_is_said_in_words() {
        for (theme, said) in [("mateIn2", "mate in 2"), ("backRankMate", "back rank mate"), ("fork", "fork"), ("hangingPiece", "hanging piece"), ("xRayAttack", "X-ray attack")] {
            assert_eq!(words(theme), said);
        }
    }
}
