//! What a game of chess was worth, move by move (2026-12-24), as chess.com's review shows it: his
//! own engine judges every position, a move is classed by how much of its side's chances it gave
//! away, and from that comes how accurately each side played. `chess` keeps the game,
//! `chess_board` shows all this. The openings' names (`assets/chess_openings.txt`: moves, code,
//! name) are Lichess's collection, which is free of any right (CC0).

use crate::chess_engine::{mate_in, square_of, Judge, Judged, Kind, Move, Position};
use eframe::egui::Color32;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::Duration;

// ------------------------------------------------------------------------------ the openings ----

/// A line each: its moves ("e2e4e7e5…"), its code, its name.
pub const BOOK_LINES: &str = include_str!("../assets/chess_openings.txt");

struct Book {
    names: HashMap<u64, &'static str>,
    /// Every position on the way to one that has a name.
    known: HashSet<u64>,
}

static BOOK: OnceLock<Book> = OnceLock::new();

/// Reads the openings, a few thousand lines of moves. (Not on the window's thread.)
pub fn open_book() {
    book();
}

fn book() -> &'static Book {
    BOOK.get_or_init(|| {
        let mut book = Book { names: HashMap::new(), known: HashSet::new() };
        for line in BOOK_LINES.lines() {
            let mut fields = line.split('\t');
            let (Some(moves), Some(name)) = (fields.next(), fields.nth(1)) else { continue };
            let mut p = Position::start();
            for at in (0..moves.len()).step_by(4) {
                let Some((from, to)) = moves.get(at..at + 2).and_then(square_of).zip(moves.get(at + 2..at + 4).and_then(square_of)) else { break };
                p = p.after(Move { from, to, becomes: None });
                book.known.insert(p.key());
            }
            book.names.entry(p.key()).or_insert(name);
        }
        book
    })
}

/// The opening a game is in after the last of `line`, by the name of its latest position that has
/// one; none before the book is open.
pub fn opening(line: &[Position]) -> Option<&'static str> {
    let book = BOOK.get()?;
    line.iter().skip(1).take(60).filter_map(|p| book.names.get(&p.key()).copied()).last()
}

// ----------------------------------------------------------------------- what a position is ----

static SEEN: Mutex<Option<HashMap<u64, Judged>>> = Mutex::new(None);

fn seen() -> MutexGuard<'static, Option<HashMap<u64, Judged>>> {
    SEEN.lock().unwrap_or_else(|e| e.into_inner())
}

fn judged(p: &Position) -> Option<Judged> {
    seen().as_ref()?.get(&p.key()).copied()
}

/// How many of `line` are judged.
pub fn done(line: &[Position]) -> usize {
    line.iter().filter(|p| judged(p).is_some()).count()
}

/// Judges what of `line` nobody has judged yet, the last first: what he finds out there helps him
/// with the one before. Behind everything else that runs, and on one thread beside a game.
pub fn look(line: &[Position]) {
    let gaming = crate::vram_guard::game_now().is_some();
    let cores = std::thread::available_parallelism().map_or(2, usize::from);
    let (threads, time) = if gaming { (1, 80) } else { ((cores / 2).clamp(1, 6), 250) };
    let todo: Vec<&Position> = line.iter().rev().filter(|p| judged(p).is_none()).collect();
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..threads.min(todo.len()) {
            s.spawn(|| {
                crate::platform::lower_thread_priority();
                let mut judge = Judge::new();
                while let Some(p) = todo.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let found = judge.judge(p, Duration::from_millis(time));
                    let mut seen = seen();
                    let seen = seen.get_or_insert_with(HashMap::new);
                    if seen.len() > 4_000 {
                        seen.clear();
                    }
                    seen.insert(p.key(), found);
                    crate::chess::changed();
                }
            });
        }
    });
}

/// What `p` is worth to White as far as it is known; the first to ask has it looked at.
pub fn worth(p: &Position) -> Option<i32> {
    static ASKED: AtomicU64 = AtomicU64::new(0);
    let known = judged(p).map(|found| found.worth);
    if known.is_none() && ASKED.swap(p.key(), Ordering::AcqRel) != p.key() {
        let p = p.clone();
        crate::chess::aside(move || look(&[p]));
    }
    known
}

/// White's chances where a position is worth so much, from 0 to 1. (Lichess's curve, from the
/// games of its players.)
pub fn chances(worth: i32) -> f32 {
    match mate_in(worth) {
        Some(_) => f32::from(worth > 0),
        None => 1.0 / (1.0 + (-0.003_682_08 * worth.clamp(-1_000, 1_000) as f32).exp()),
    }
}

/// "1.3", "M3", and "1-0" where it is mate: for the one who stands better.
pub fn figure(worth: i32) -> String {
    match mate_in(worth) {
        Some(0) => if worth > 0 { "1-0" } else { "0-1" }.into(),
        Some(moves) => format!("M{}", moves.abs()),
        None => format!("{:.1}", worth.abs() as f32 / 100.0),
    }
}

// ---------------------------------------------------------------------------- what a move was ----

/// What a move was. (The first three are the best there is; the last four gave something away.)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Class {
    Brilliant,
    Great,
    Best,
    Excellent,
    Good,
    Book,
    Inaccuracy,
    Mistake,
    Miss,
    Blunder,
}
use Class::*;

/// Each with its name, its sign ("": `chess_board::badge` draws a picture) and its colour, in
/// chess.com's tones.
pub const CLASSES: [(Class, &str, &str, Color32); 10] = [
    (Brilliant, "Brilliant", "!!", Color32::from_rgb(38, 194, 163)),
    (Great, "Great", "!", Color32::from_rgb(116, 155, 191)),
    (Best, "Best", "", Color32::from_rgb(129, 182, 76)),
    (Excellent, "Excellent", "", Color32::from_rgb(129, 182, 76)),
    (Good, "Good", "", Color32::from_rgb(149, 183, 118)),
    (Book, "Book", "", Color32::from_rgb(213, 164, 125)),
    (Inaccuracy, "Inaccuracy", "?!", Color32::from_rgb(247, 198, 49)),
    (Mistake, "Mistake", "?", Color32::from_rgb(255, 164, 89)),
    (Miss, "Miss", "", Color32::from_rgb(255, 119, 105)),
    (Blunder, "Blunder", "??", Color32::from_rgb(250, 65, 45)),
];

impl Class {
    pub fn colour(self) -> Color32 {
        CLASSES[self as usize].3
    }

    /// One that is worth a sign in the list of the moves.
    pub fn tells(self) -> bool {
        !matches!(self, Best | Excellent | Good | Book)
    }

    fn slip(self) -> bool {
        matches!(self, Inaccuracy | Mistake | Miss | Blunder)
    }
}

/// A move as the review has it.
pub struct Seen {
    pub class: Class,
    /// What he would say to it.
    pub says: String,
    /// What would have been better, when that is worth an arrow.
    pub better: Option<Move>,
}

pub struct Review {
    pub moves: Vec<Seen>,
    /// White's chances at the start and after each move.
    pub chances: Vec<f32>,
    /// How accurately each side played, in per cent: Black, White. None without a move.
    pub accuracy: [Option<f32>; 2],
}

/// The whole game: every position from the start on (`line`) and the moves between them.
/// (Blocks while it looks.)
pub fn review(line: &[Position], moves: &[Move]) -> Review {
    let book = book();
    look(line);
    let all: Vec<Judged> = line.iter().map(|p| judged(p).unwrap_or_else(|| Judge::new().judge(p, Duration::from_millis(60)))).collect();
    // (Another order of the same moves leads back into the book.)
    let theory = line.iter().skip(1).take(60).rposition(|p| book.known.contains(&p.key())).map_or(0, |at| at + 1);
    let line_chances: Vec<f32> = all.iter().map(|found| chances(found.worth)).collect();
    let window = (moves.len() / 10).clamp(2, 8);
    let mut seen: Vec<Seen> = Vec::with_capacity(moves.len());
    let (mut exact, mut lost_before) = ([Vec::new(), Vec::new()], 0.0);
    for (i, m) in moves.iter().enumerate() {
        let one = Step { p: &line[i], after: &line[i + 1], m: *m, before: all[i], then: all[i + 1], back: i.checked_sub(1).map(|i| moves[i].to), lost_before };
        let class = if i < theory { Book } else { one.class() };
        let lost = if i < theory { 0.0 } else { one.lost() };
        // (A move counts by how much the chances moved around it: what somebody plays in a game long
        // won says little.)
        let around = &line_chances[(i + 2).saturating_sub(window)..][..window.min(line.len())];
        let mean = around.iter().sum::<f32>() / around.len() as f32;
        let moved = (around.iter().map(|one| (one - mean).powi(2)).sum::<f32>() / around.len() as f32).sqrt();
        exact[usize::from(line[i].white)].push(((103.1668 * (-4.354 * lost).exp() - 3.1669).clamp(0.0, 100.0), moved.clamp(0.005, 0.12)));
        let says = if class == Book { opening(&line[..i + 2]).map_or("A move from the books.".into(), |name| format!("By the book: {name}.")) } else { one.says(class) };
        seen.push(Seen { class, says, better: all[i].best.filter(|_| class.slip()) });
        lost_before = lost;
    }
    Review { moves: seen, chances: line_chances, accuracy: exact.map(|exact| accuracy(&exact)) }
}

/// One move, and what the positions before and after it are worth.
struct Step<'a> {
    p: &'a Position,
    after: &'a Position,
    m: Move,
    before: Judged,
    then: Judged,
    /// Where the other side's last move went, and what it had given away.
    back: Option<u8>,
    lost_before: f32,
}

impl Step<'_> {
    /// The mover's chances.
    fn mine(&self, worth: i32) -> f32 {
        if self.p.white { chances(worth) } else { 1.0 - chances(worth) }
    }

    /// What of his chances the move gave away. (Nothing, where it is the one he would play.)
    fn lost(&self) -> f32 {
        if self.before.best == Some(self.m) { 0.0 } else { (self.mine(self.before.worth) - self.mine(self.then.worth)).max(0.0) }
    }

    /// A piece is given up: the other side can win much more than the move has taken.
    fn gives(&self) -> bool {
        let took = self.p.taken(self.m).map_or(0, |kind| [100, 320, 330, 500, 900, 0][kind as usize]);
        let stands = |s: &u8| self.after.board[*s as usize].is_some_and(|(kind, white)| white == self.p.white && !matches!(kind, Kind::Pawn | Kind::King));
        (0..64u8).filter(stands).map(|s| self.after.wins_on(s)).max().unwrap_or(0) - took >= 200
    }

    /// As chess.com has it: by what is given away of the points to expect. A brilliant move gives
    /// up a piece and is right to, in a game not won anyway; a great one is the only one that
    /// holds; a miss lets the other side off after its own mistake.
    fn class(&self) -> Class {
        let (lost, has, best) = (self.lost(), self.mine(self.then.worth), self.before.best == Some(self.m));
        let without = self.mine(if best { self.before.next } else { self.before.worth });
        if (best || lost <= 0.02) && has >= 0.5 && without < 0.9 && self.gives() {
            return Brilliant;
        }
        // (To take back, to take what hangs or to mate at once is no feat.)
        let plain = self.back == Some(self.m.to) || self.p.wins_on(self.m.to) >= 250 || mate_in(self.then.worth) == Some(0);
        match lost {
            _ if best && !plain && self.mine(self.before.worth) - without >= 0.15 => Great,
            _ if best => Best,
            _ if lost >= 0.1 && self.lost_before >= 0.1 && has >= 0.4 => Miss,
            ..=0.02 => Excellent,
            ..=0.05 => Good,
            ..=0.1 => Inaccuracy,
            ..=0.2 => Mistake,
            _ => Blunder,
        }
    }

    fn says(&self, class: Class) -> String {
        let written = self.p.written(self.m);
        let best = self.before.best.map(|m| self.p.written(m)).unwrap_or_default();
        let (had, has) = (self.mine(self.before.worth), self.mine(self.then.worth));
        let side = if self.p.white { 1 } else { -1 };
        let mates = |worth: i32| mate_in(worth).filter(|moves| *moves != 0).map(|moves| (moves * side, if moves.abs() == 1 { "mate in one".to_string() } else { format!("mate in {}", moves.abs()) }));
        let a = |kind: Option<Kind>| kind.map_or("piece", Kind::name);
        // What the slip costs: a mate, what the answer takes, or how he stands now.
        let costs = || match (mates(self.then.worth), self.then.best.filter(|m| self.after.wins_on(m.to) >= 250)) {
            (Some((moves, mate)), _) if moves < 0 => format!(": it allows {mate}"),
            (_, Some(m)) => format!(": it loses the {}", a(self.after.kind(m.to))),
            _ if had >= 0.65 && has < 0.65 => ": the advantage is gone".into(),
            _ if had >= 0.35 && has < 0.35 => format!(": now {} stands better", if self.p.white { "Black" } else { "White" }),
            _ => String::new(),
        };
        // What the best move would have brought.
        let brings = || match (mates(self.before.worth), self.before.best.filter(|m| self.p.wins_on(m.to) >= 250)) {
            (Some((moves, mate)), _) if moves > 0 => format!("was {mate}"),
            (_, Some(m)) => format!("wins the {}", a(self.p.kind(m.to))),
            _ => "was the move".into(),
        };
        match class {
            Brilliant => format!("{written} is brilliant: it gives up a piece, and rightly so."),
            Great => format!("{written} is a great move, the only one that {}.", if has >= 0.65 { "keeps the advantage" } else if has >= 0.35 { "holds the balance" } else { "keeps the game open" }),
            Best => format!("{written} is the best move."),
            Excellent => format!("{written} is excellent."),
            Good => format!("{written} is good. {best} was a little better."),
            Book => String::new(),
            Inaccuracy => format!("{written} is an inaccuracy{}. {best} was better.", costs()),
            Mistake => format!("{written} is a mistake{}. {best} was best.", costs()),
            Miss => format!("{written} misses the chance. {best} {}.", brings()),
            Blunder => format!("{written} is a blunder{}. {best} was best.", costs()),
        }
    }
}

/// One figure for all of a side's moves (each with its weight), as Lichess makes it: between their
/// mean and their harmonic mean, in which a single bad move weighs more.
fn accuracy(exact: &[(f32, f32)]) -> Option<f32> {
    let mean = exact.iter().map(|(one, weight)| one * weight).sum::<f32>() / exact.iter().map(|(_, weight)| weight).sum::<f32>();
    let harmonic = exact.len() as f32 / exact.iter().map(|(one, _)| 1.0 / one.max(10.0)).sum::<f32>();
    (!exact.is_empty()).then_some((mean + harmonic) / 2.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chess_engine::MATE;

    fn played(moves: &str) -> (Vec<Position>, Vec<Move>) {
        let (mut line, mut made) = (vec![Position::start()], Vec::new());
        for one in moves.split_whitespace() {
            let p = line.last().unwrap();
            let m = p.legal().into_iter().find(|m| p.written(*m) == one).unwrap_or_else(|| panic!("{one} in {moves}"));
            let next = p.after(m);
            (line.push(next), made.push(m));
        }
        (line, made)
    }

    #[test]
    fn an_opening_is_known_by_its_name() {
        open_book();
        for (moves, name) in [
            ("e4 e5 Nf3 Nc6 Bc4", Some("Italian Game")),
            ("Nf3 e5 e4 Nc6 Bc4", Some("Italian Game")),
            ("e4 c5", Some("Sicilian Defense")),
            ("e4 e5 Nf3 Nc6 Bc4 a6 a3 a5 h3", Some("Italian Game")),
            ("", None),
        ] {
            assert_eq!(opening(&played(moves).0), name, "{moves}");
        }
    }

    #[test]
    fn every_move_is_told_for_what_it_was() {
        let told = |moves: &str| {
            let (line, moves) = played(moves);
            review(&line, &moves)
        };
        let last = |moves: &str| {
            let was = told(moves).moves.pop().unwrap();
            (was.class, was.says)
        };
        let mate = told("e4 e5 Qh5 Nc6 Bc4 Nf6 Qxf7#");
        assert_eq!((mate.moves[0].class, mate.moves[5].class, mate.moves[6].class), (Book, Blunder, Best));
        assert!(mate.moves[5].says.starts_with("Nf6 is a blunder: it allows mate in one.") && mate.moves[5].better.is_some(), "{}", mate.moves[5].says);
        assert_eq!((mate.chances.len(), mate.chances[7]), (8, 1.0));
        assert!(mate.accuracy[1] > mate.accuracy[0], "{:?}", mate.accuracy);
        // The queen put where a knight takes her; that he takes her is no feat, and to leave her is a miss.
        let (class, says) = last("e4 e5 Nf3 Qh4");
        assert!(class == Blunder && says.contains("it loses the queen"), "{class:?} {says}");
        assert_eq!(last("e4 e5 Nf3 Qh4 Nxh4").0, Best);
        let (class, says) = last("e4 e5 Nf3 Qh4 a3");
        assert!(class == Miss && says.ends_with("Nxh4 wins the queen."), "{class:?} {says}");
        // Légal's mate: his queen is given up for it.
        let (class, says) = last("e4 e5 Nf3 d6 Bc4 Bg4 Nc3 g6 Nxe5");
        assert!(class == Brilliant && says.contains("gives up a piece"), "{class:?} {says}");
    }

    #[test]
    fn chances_and_figures_say_who_stands_better() {
        assert_eq!((chances(0), chances(MATE - 3), chances(-MATE)), (0.5, 1.0, 0.0));
        assert!(chances(100) > 0.58 && chances(100) < 0.61 && (chances(-300) + chances(300) - 1.0).abs() < 1e-5);
        assert_eq!([134, -40, MATE - 5, -MATE + 2, MATE, -MATE].map(figure), ["1.3", "0.4", "M3", "M1", "1-0", "0-1"]);
        assert_eq!(accuracy(&[]), None);
        let (clean, slip) = (accuracy(&[(100.0, 0.1); 10]).unwrap(), accuracy(&[(100.0, 0.1), (100.0, 0.1), (100.0, 0.1), (100.0, 0.1), (5.0, 0.1)]).unwrap());
        assert!((clean - 100.0).abs() < 0.01 && slip > 40.0 && slip < 81.0, "{slip}");
        let long_won = accuracy(&[(100.0, 0.005), (100.0, 0.005), (100.0, 0.005), (100.0, 0.005), (5.0, 0.12)]).unwrap();
        assert!(long_won < slip - 5.0, "the one that counted weighs more: {long_won}");
    }
}
