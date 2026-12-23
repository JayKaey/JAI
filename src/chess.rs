//! Chess against J.A.I. (tool `chess`, 2026-12-23): "play chess with me", then "knight to f3",
//! "take the bishop", "castle", or a click on the board (`chess_board` draws it). The rules, his
//! play and the moves in Sir's words are here. He thinks about a second on one core (a third of
//! that beside a running game) and keeps nothing between his moves; the game itself is kept (kit
//! store `chess`), so it goes on after a restart.

use crate::kit::say;
use regex::Regex;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use Kind::{Bishop, King, Knight, Pawn, Queen, Rook};

pub const TOOL: &str = "chess";

// ------------------------------------------------------------------------------- the rules ----

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Pawn,
    Knight,
    Bishop,
    Rook,
    Queen,
    King,
}

impl Kind {
    fn name(self) -> &'static str {
        ["pawn", "knight", "bishop", "rook", "queen", "king"][self as usize]
    }
}

/// From one square to another (a1 is 0, b1 is 1, h8 is 63), and what a pawn becomes there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Move {
    pub from: u8,
    pub to: u8,
    pub becomes: Option<Kind>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Position {
    /// What stands on each square, and whether it is White's.
    pub board: [Option<(Kind, bool)>; 64],
    /// White moves.
    pub white: bool,
    /// Castling still allowed: White's short and long, Black's short and long.
    castle: [bool; 4],
    /// The square a pawn has just stepped over.
    passed: Option<u8>,
    /// Moves in a row with no pawn moved and nothing taken.
    quiet: u32,
    /// Where the black and the white king stand.
    kings: [u8; 2],
}

const START: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0";
/// The rook's four ways, then the bishop's.
const AROUND: [(i8, i8); 8] = [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)];
const JUMPS: [(i8, i8); 8] = [(1, 2), (2, 1), (2, -1), (1, -2), (-1, -2), (-2, -1), (-2, 1), (-1, 2)];

fn step(square: u8, (dx, dy): (i8, i8)) -> Option<u8> {
    let (x, y) = ((square % 8) as i8 + dx, (square / 8) as i8 + dy);
    ((0..8).contains(&x) && (0..8).contains(&y)).then_some((y * 8 + x) as u8)
}

/// "e4".
pub fn square_name(square: u8) -> String {
    format!("{}{}", (b'a' + square % 8) as char, square / 8 + 1)
}

fn square_of(name: &str) -> Option<u8> {
    let b = name.as_bytes();
    (b.len() == 2 && (b'a'..=b'h').contains(&b[0]) && (b'1'..=b'8').contains(&b[1])).then(|| (b[1] - b'1') * 8 + b[0] - b'a')
}

impl Position {
    /// From the first five fields of a FEN line.
    fn read(fen: &str) -> Option<Self> {
        let mut f = fen.split_whitespace();
        let mut p = Self { board: [None; 64], white: true, castle: [false; 4], passed: None, quiet: 0, kings: [0; 2] };
        for (down, rank) in f.next()?.split('/').enumerate() {
            let mut x = 0;
            for c in rank.chars() {
                if let Some(empty) = c.to_digit(10) {
                    x += empty as usize;
                    continue;
                }
                let kind = [Pawn, Knight, Bishop, Rook, Queen, King]["pnbrqk".find(c.to_ascii_lowercase())?];
                let (square, white) = (7usize.checked_sub(down)? * 8 + x, c.is_ascii_uppercase());
                *p.board.get_mut(square)? = Some((kind, white));
                if kind == King {
                    p.kings[usize::from(white)] = square as u8;
                }
                x += 1;
            }
        }
        p.white = f.next()? == "w";
        let castle = f.next()?;
        p.castle = ['K', 'Q', 'k', 'q'].map(|c| castle.contains(c));
        p.passed = square_of(f.next()?);
        p.quiet = f.next().and_then(|n| n.parse().ok()).unwrap_or(0);
        Some(p)
    }

    pub fn start() -> Self {
        Self::read(START).expect("the starting position")
    }

    /// Whether `white`'s pieces reach `square`.
    fn attacked(&self, square: u8, white: bool) -> bool {
        let at = |to: u8| self.board[to as usize].filter(|(_, w)| *w == white).map(|(k, _)| k);
        let below = if white { -1 } else { 1 };
        [-1, 1].iter().any(|dx| step(square, (*dx, below)).is_some_and(|to| at(to) == Some(Pawn)))
            || JUMPS.iter().any(|s| step(square, *s).is_some_and(|to| at(to) == Some(Knight)))
            || AROUND.iter().enumerate().any(|(i, way)| {
                let far = if i < 4 { Rook } else { Bishop };
                let (mut from, mut near) = (square, true);
                while let Some(to) = step(from, *way) {
                    if self.board[to as usize].is_some() {
                        return at(to).is_some_and(|k| k == far || k == Queen || (near && k == King));
                    }
                    (from, near) = (to, false);
                }
                false
            })
    }

    /// The side to move is in check.
    pub fn check(&self) -> bool {
        self.attacked(self.king(), !self.white)
    }

    /// Where the king of the side to move stands.
    pub fn king(&self) -> u8 {
        self.kings[usize::from(self.white)]
    }

    /// The side that has just moved left its own king safe.
    fn sound(&self) -> bool {
        !self.attacked(self.kings[usize::from(!self.white)], self.white)
    }

    /// The moves of the side to move, its king's safety not looked at; `taking`: only what takes
    /// something or makes a queen.
    fn moves(&self, taking: bool) -> Vec<Move> {
        let mut out = Vec::with_capacity(48);
        for from in 0..64u8 {
            let Some((kind, _)) = self.board[from as usize].filter(|(_, white)| *white == self.white) else { continue };
            let (ways, slides): (&[(i8, i8)], bool) = match kind {
                Pawn => {
                    self.pawn(from, taking, &mut out);
                    continue;
                }
                Knight => (&JUMPS, false),
                Bishop => (&AROUND[4..], true),
                Rook => (&AROUND[..4], true),
                Queen => (&AROUND, true),
                King => (&AROUND, false),
            };
            for way in ways {
                let mut at = from;
                while let Some(to) = step(at, *way) {
                    let there = self.board[to as usize];
                    if there.map_or(!taking, |(_, white)| white != self.white) {
                        out.push(Move { from, to, becomes: None });
                    }
                    if there.is_some() || !slides {
                        break;
                    }
                    at = to;
                }
            }
            if kind == King && !taking {
                self.castling(from, &mut out);
            }
        }
        out
    }

    fn pawn(&self, from: u8, taking: bool, out: &mut Vec<Move>) {
        let (up, home, last) = if self.white { (1, 1, 7) } else { (-1, 6, 0) };
        let mut push = |to: u8| {
            if to / 8 == last {
                out.extend([Queen, Knight, Rook, Bishop].map(|k| Move { from, to, becomes: Some(k) }));
            } else {
                out.push(Move { from, to, becomes: None });
            }
        };
        let free = |to: &u8| self.board[*to as usize].is_none();
        if let Some(to) = step(from, (0, up)).filter(free) {
            if !taking || to / 8 == last {
                push(to);
            }
            if !taking && from / 8 == home {
                step(to, (0, up)).filter(free).into_iter().for_each(&mut push);
            }
        }
        for dx in [-1, 1] {
            if let Some(to) = step(from, (dx, up)) {
                if self.passed == Some(to) || self.board[to as usize].is_some_and(|(_, white)| white != self.white) {
                    push(to);
                }
            }
        }
    }

    fn castling(&self, from: u8, out: &mut Vec<Move>) {
        let side = if self.white { 0 } else { 2 };
        if !(self.castle[side] || self.castle[side + 1]) || self.attacked(from, !self.white) {
            return;
        }
        let free = |squares: &[u8]| squares.iter().all(|s| self.board[*s as usize].is_none()) && !self.attacked(squares[0], !self.white);
        if self.castle[side] && free(&[from + 1, from + 2]) {
            out.push(Move { from, to: from + 2, becomes: None });
        }
        if self.castle[side + 1] && free(&[from - 1, from - 2, from - 3]) {
            out.push(Move { from, to: from - 2, becomes: None });
        }
    }

    pub fn legal(&self) -> Vec<Move> {
        self.moves(false).into_iter().filter(|m| self.after(*m).sound()).collect()
    }

    /// What `m` takes.
    fn taken(&self, m: Move) -> Option<Kind> {
        let passing = || (self.passed == Some(m.to) && self.kind(m.from) == Some(Pawn)).then_some(Pawn);
        self.kind(m.to).or_else(passing)
    }

    fn kind(&self, square: u8) -> Option<Kind> {
        self.board[square as usize].map(|(k, _)| k)
    }

    pub fn after(&self, m: Move) -> Self {
        let mut p = self.clone();
        let Some((kind, white)) = p.board[m.from as usize].take() else { return p };
        let took = self.taken(m).is_some();
        if kind == Pawn && self.passed == Some(m.to) {
            p.board[if white { m.to - 8 } else { m.to + 8 } as usize] = None;
        }
        p.board[m.to as usize] = Some((m.becomes.unwrap_or(kind), white));
        if kind == King {
            p.kings[usize::from(white)] = m.to;
            if m.to.abs_diff(m.from) == 2 {
                let (corner, beside) = if m.to > m.from { (m.from + 3, m.from + 1) } else { (m.from - 4, m.from - 1) };
                p.board[beside as usize] = p.board[corner as usize].take();
            }
        }
        for (i, (corner, king)) in [(7, 4), (0, 4), (63, 60), (56, 60)].into_iter().enumerate() {
            p.castle[i] &= m.from != king && m.from != corner && m.to != corner;
        }
        p.passed = (kind == Pawn && m.to.abs_diff(m.from) == 16).then_some((m.from + m.to) / 2);
        p.quiet = if took || kind == Pawn { 0 } else { self.quiet + 1 };
        p.white = !white;
        p
    }

    /// The position as one number (the same for the same position).
    fn key(&self) -> u64 {
        let mixed = |n: u64| {
            let mut z = (n + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        };
        let pieces = self.board.iter().enumerate().filter_map(|(at, piece)| piece.map(|(kind, white)| mixed((at * 12 + kind as usize + if white { 6 } else { 0 }) as u64)));
        let rights = self.castle.iter().fold(u64::from(self.white), |all, right| all * 2 + u64::from(*right));
        // (The square stepped over counts only where a pawn stands to take there.)
        let below = if self.white { -1 } else { 1 };
        let passed = self.passed.filter(|over| [-1, 1].iter().any(|dx| step(*over, (*dx, below)).is_some_and(|at| self.board[at as usize] == Some((Pawn, self.white)))));
        pieces.fold(mixed(1_000 + rights * 65 + passed.map_or(64, u64::from)), |all, one| all ^ one)
    }

    /// Neither side can win with what is left.
    fn bare(&self) -> bool {
        let left: Vec<Kind> = self.board.iter().flatten().map(|(k, _)| *k).filter(|k| *k != King).collect();
        matches!(left[..], [] | [Knight | Bishop])
    }

    /// "Nf3", "exd5", "O-O", "e8=Q+".
    fn written(&self, m: Move) -> String {
        let (kind, after) = (self.kind(m.from).unwrap_or(Pawn), self.after(m));
        let mut line = if kind == King && m.to.abs_diff(m.from) == 2 {
            if m.to > m.from { "O-O" } else { "O-O-O" }.to_string()
        } else {
            let from = square_name(m.from);
            let twins: Vec<Move> = self.legal().into_iter().filter(|o| o.to == m.to && o.from != m.from && self.kind(o.from) == Some(kind) && kind != Pawn).collect();
            let which = match (twins.is_empty(), twins.iter().any(|o| o.from % 8 == m.from % 8)) {
                _ if kind == Pawn && self.taken(m).is_some() => &from[..1],
                (true, _) => "",
                (_, false) => &from[..1],
                _ => &from[1..],
            };
            let letter = ["", "N", "B", "R", "Q", "K"];
            format!("{}{which}{}{}{}", letter[kind as usize], if self.taken(m).is_some() { "x" } else { "" }, square_name(m.to), m.becomes.map_or(String::new(), |k| format!("={}", letter[k as usize])))
        };
        if after.check() {
            line.push(if after.legal().is_empty() { '#' } else { '+' });
        }
        line
    }

    /// "Knight takes E5", as it is said.
    fn spoken(&self, m: Move) -> String {
        let kind = self.kind(m.from).unwrap_or(Pawn);
        if kind == King && m.to.abs_diff(m.from) == 2 {
            return if m.to > m.from { "I castle on the king's side" } else { "I castle on the queen's side" }.into();
        }
        let to = square_name(m.to).to_uppercase();
        let name = kind.name();
        let way = match self.taken(m) {
            Some(taken) => format!("takes the {} on {to}", taken.name()),
            None => format!("to {to}"),
        };
        format!("{}{} {way}{}", name[..1].to_uppercase(), &name[1..], m.becomes.map_or(String::new(), |k| format!(" and becomes a {}", k.name())))
    }
}

// -------------------------------------------------------------------------------- his play ----

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Easy,
    Normal,
    Hard,
}

impl Level {
    pub const ALL: [(Self, &'static str); 3] = [(Self::Easy, "easy"), (Self::Normal, "normal"), (Self::Hard, "hard")];

    pub fn name(self) -> &'static str {
        Self::ALL[self as usize].1
    }

    fn named(name: &str) -> Option<Self> {
        Self::ALL.iter().find(|(_, n)| *n == name).map(|(level, _)| *level)
    }
}

/// What a piece is worth, in hundredths of a pawn.
const WORTH: [i32; 6] = [100, 320, 330, 500, 900, 0];
/// What a square adds (the well-known "simplified evaluation" tables): the ranks from the far
/// side down, the files from the edge to the middle. The last one is the king's once few pieces
/// are left.
const SQUARES: [[[i32; 4]; 8]; 7] = [
    [[0, 0, 0, 0], [50, 50, 50, 50], [10, 10, 20, 30], [5, 5, 10, 25], [0, 0, 0, 20], [5, -5, -10, 0], [5, 10, 10, -20], [0, 0, 0, 0]],
    [[-50, -40, -30, -30], [-40, -20, 0, 0], [-30, 0, 10, 15], [-30, 5, 15, 20], [-30, 0, 15, 20], [-30, 5, 10, 15], [-40, -20, 0, 5], [-50, -40, -30, -30]],
    [[-20, -10, -10, -10], [-10, 0, 0, 0], [-10, 0, 5, 10], [-10, 5, 5, 10], [-10, 0, 10, 10], [-10, 10, 10, 10], [-10, 5, 0, 0], [-20, -10, -10, -10]],
    [[0, 0, 0, 0], [5, 10, 10, 10], [-5, 0, 0, 0], [-5, 0, 0, 0], [-5, 0, 0, 0], [-5, 0, 0, 0], [-5, 0, 0, 0], [0, 0, 0, 5]],
    [[-20, -10, -10, -5], [-10, 0, 0, 0], [-10, 0, 5, 5], [-5, 0, 5, 5], [-5, 0, 5, 5], [-10, 0, 5, 5], [-10, 0, 0, 0], [-20, -10, -10, -5]],
    [[-30, -40, -40, -50], [-30, -40, -40, -50], [-30, -40, -40, -50], [-30, -40, -40, -50], [-20, -30, -30, -40], [-10, -20, -20, -20], [20, 20, 0, 0], [20, 30, 10, 0]],
    [[-50, -40, -30, -20], [-30, -20, -10, 0], [-30, -10, 20, 30], [-30, -10, 30, 40], [-30, -10, 30, 40], [-30, -10, 20, 30], [-30, -30, 0, 0], [-50, -30, -30, -30]],
];
/// All pieces but pawns and kings, at the start.
const FULL: i32 = 6_400;
const MATE: i32 = 100_000;

impl Position {
    /// How the side to move stands.
    fn standing(&self) -> i32 {
        let place = |table: usize, square: usize, white: bool| {
            let (x, y) = (square % 8, square / 8);
            SQUARES[table][if white { 7 - y } else { y }][x.min(7 - x)]
        };
        let (mut sum, mut pieces) = (0, [0, 0]);
        for (at, piece) in self.board.iter().enumerate() {
            if let Some((kind, white)) = piece.filter(|(k, _)| *k != King) {
                let worth = WORTH[kind as usize];
                sum += if white { 1 } else { -1 } * (worth + place(kind as usize, at, white));
                if kind != Pawn {
                    pieces[usize::from(white)] += worth;
                }
            }
        }
        let early = (pieces[0] + pieces[1]).min(FULL);
        for white in [false, true] {
            let at = self.kings[usize::from(white)] as usize;
            sum += if white { 1 } else { -1 } * (place(5, at, white) * early + place(6, at, white) * (FULL - early)) / FULL;
        }
        // (Against a bare king the other one comes nearer: that is how the mate is made.)
        if early < 1_500 && pieces[0] != pieces[1] {
            let [b, w] = self.kings;
            let apart = (b % 8).abs_diff(w % 8) + (b / 8).abs_diff(w / 8);
            sum += (14 - i32::from(apart)) * if pieces[1] > pieces[0] { 5 } else { -5 };
        }
        if self.white { sum } else { -sum }
    }
}

#[derive(Clone, Copy)]
struct Known {
    key: u64,
    depth: i32,
    score: i32,
    /// -1: at most `score`; 0: `score`; 1: at least.
    bound: i8,
    best: Option<Move>,
}

struct Search {
    until: Instant,
    over: bool,
    looked: u64,
    /// The positions of the game and of the line looked at (a third time is a draw, a second is
    /// as good as one).
    line: Vec<u64>,
    known: Vec<Option<Known>>,
    /// The quiet moves that refuted a line, by how deep it was.
    refuted: [[Option<Move>; 2]; 64],
}

const KNOWN: usize = 1 << 17;

impl Search {
    fn new(line: Vec<u64>, think: Duration) -> Self {
        Self { until: Instant::now() + think, over: false, looked: 0, line, known: vec![None; KNOWN], refuted: [[None; 2]; 64] }
    }

    /// The most promising first: the best known, what takes much with little, what refuted before.
    fn sort(&self, p: &Position, moves: &mut [Move], first: Option<Move>, ply: usize) {
        moves.sort_by_cached_key(|m| {
            let worth = |k: Option<Kind>| k.map_or(0, |k| WORTH[k as usize]);
            -if Some(*m) == first {
                1_000_000
            } else if p.taken(*m).is_some() || m.becomes.is_some() {
                100_000 + worth(p.taken(*m)) * 10 + worth(m.becomes) - worth(p.kind(m.from)) / 10
            } else if self.refuted[ply.min(63)].contains(&Some(*m)) {
                50_000
            } else {
                0
            }
        });
    }

    /// One more position looked at; true when his time is up.
    fn out_of_time(&mut self) -> bool {
        self.looked += 1;
        self.over = self.over || (self.looked.is_multiple_of(1024) && Instant::now() >= self.until);
        self.over
    }

    /// The exchanges to their end: no position is judged in the middle of one.
    fn exchanges(&mut self, p: &Position, mut alpha: i32, beta: i32) -> i32 {
        let standing = p.standing();
        if self.out_of_time() || standing >= beta {
            return beta;
        }
        alpha = alpha.max(standing);
        let mut moves = p.moves(true);
        self.sort(p, &mut moves, None, 63);
        for m in moves {
            // (What takes too little to matter is not looked at.)
            if standing + p.taken(m).map_or(0, |k| WORTH[k as usize]) + m.becomes.map_or(0, |k| WORTH[k as usize]) + 200 < alpha {
                continue;
            }
            let after = p.after(m);
            if after.sound() {
                alpha = alpha.max(-self.exchanges(&after, -beta, -alpha));
                if alpha >= beta {
                    return beta;
                }
            }
        }
        alpha
    }

    fn look(&mut self, p: &Position, depth: i32, ply: i32, mut alpha: i32, beta: i32) -> i32 {
        if self.out_of_time() {
            return 0;
        }
        let key = p.key();
        if ply > 0 && (p.quiet >= 100 || p.bare() || self.line.contains(&key)) {
            return 0;
        }
        let check = p.check();
        let depth = depth + i32::from(check);
        if depth <= 0 {
            return self.exchanges(p, alpha, beta);
        }
        let slot = key as usize % KNOWN;
        let known = self.known[slot].filter(|k| k.key == key);
        if let Some(k) = known.filter(|k| ply > 0 && k.depth >= depth && k.score.abs() < MATE - 500) {
            if k.bound == 0 || (k.bound > 0 && k.score >= beta) || (k.bound < 0 && k.score <= alpha) {
                return k.score;
            }
        }
        // (Still too good for the other side after a move given away: not looked at further.)
        if !check && depth >= 3 && ply > 0 && beta < MATE - 500 && p.standing() >= beta && p.board.iter().flatten().any(|(k, white)| *white == p.white && !matches!(k, Pawn | King)) {
            let passed = Position { white: !p.white, passed: None, ..p.clone() };
            if -self.look(&passed, depth - 3, ply + 1, -beta, 1 - beta) >= beta && !self.over {
                return beta;
            }
        }
        let mut moves = p.moves(false);
        self.sort(p, &mut moves, known.and_then(|k| k.best), ply as usize);
        let (began, mut best, mut score, mut tried) = (alpha, None, -MATE * 2, 0);
        self.line.push(key);
        for m in moves {
            let after = p.after(m);
            if !after.sound() {
                continue;
            }
            tried += 1;
            let quiet = p.taken(m).is_none() && m.becomes.is_none();
            // (The first in full; the rest only to show they are no better, late quiet ones less deep.)
            let less = i32::from(tried > 4 && quiet && depth >= 3 && !check);
            let mut found = if tried == 1 { alpha + 1 } else { -self.look(&after, depth - 1 - less, ply + 1, -alpha - 1, -alpha) };
            if found > alpha {
                found = -self.look(&after, depth - 1, ply + 1, -beta, -alpha);
            }
            if self.over {
                break;
            }
            if found > score {
                (score, best) = (found, Some(m));
            }
            alpha = alpha.max(found);
            if alpha >= beta {
                if quiet {
                    let slot = &mut self.refuted[(ply as usize).min(63)];
                    *slot = [Some(m), slot[0].filter(|o| *o != m)];
                }
                break;
            }
        }
        self.line.pop();
        if self.over {
            return 0;
        }
        if tried == 0 {
            return if check { ply - MATE } else { 0 };
        }
        let bound = if score >= beta { 1 } else if score <= began { -1 } else { 0 };
        self.known[slot] = Some(Known { key, depth, score, bound, best });
        score
    }
}

/// His move in the last of `line`. `luck` chooses among moves as good as each other (and on
/// "easy" lets him err).
fn think(line: &[Position], level: Level, time: Duration, luck: u64) -> Option<Move> {
    let p = line.last()?;
    let legal = p.legal();
    let keys: Vec<u64> = line.iter().map(Position::key).collect();
    let mut search = Search::new(keys[..keys.len() - 1].to_vec(), time);
    // The first moves are not always the same, and "easy" errs by a pawn or so.
    let (opening, easy) = (line.len() <= 6, level == Level::Easy);
    if easy || opening {
        let (depth, spread) = if easy { (1, 160) } else { (2, 25) };
        let mut found = Vec::new();
        for (i, m) in legal.iter().enumerate() {
            let score = -search.look(&p.after(*m), depth, 1, -MATE * 2, MATE * 2);
            if search.over {
                break;
            }
            let random = (luck ^ (i as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15)).wrapping_mul(0xBF58_476D_1CE4_E5B9) >> 33;
            found.push((score + (random % spread) as i32, *m));
        }
        return found.into_iter().max_by_key(|(score, _)| *score).map(|(_, m)| m).or(legal.first().copied());
    }
    let mut best = *legal.first()?;
    for depth in 1..=if level == Level::Hard { 30 } else { 4 } {
        let score = search.look(p, depth, 0, -MATE * 2, MATE * 2);
        if search.over {
            break;
        }
        best = search.known[p.key() as usize % KNOWN].filter(|k| k.key == p.key()).and_then(|k| k.best).filter(|m| legal.contains(m)).unwrap_or(best);
        if score.abs() > MATE - 500 || legal.len() == 1 {
            break;
        }
    }
    Some(best)
}

// --------------------------------------------------------------------------- a move in words ----

/// What Sir said in small letters, its squares written as squares ("see four": c4).
fn as_squares(said: &str) -> String {
    static WORDS: LazyLock<[(Regex, &str); 12]> = LazyLock::new(|| {
        [
            (r"[^a-z0-9äöüß]+", " "),
            // (Whisper writes a square as it sounds.)
            (r"\bbefore\b", "b4"),
            (r"\b(?:one|won|eins)\b", "1"),
            (r"\b(?:two|zwei)\b", "2"),
            (r"\b(?:three|drei)\b", "3"),
            (r"\b(?:four|fore|vier)\b", "4"),
            (r"\b(?:five|fünf)\b", "5"),
            (r"\b(?:six|sechs)\b", "6"),
            (r"\b(?:seven|sieben)\b", "7"),
            (r"\b(?:eight|ate|acht)\b", "8"),
            (r"\b([a-h]) for\b", "$1 4"),
            (r"\b([a-h]) too?$", "$1 2"),
        ]
        .map(|(pattern, word)| (Regex::new(pattern).expect("chess words"), word))
    });
    static SQUARE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(a|b|c|d|e|f|g|h|ay|hey|ah|bee|be|see|sea|ze|dee|the|de|he|ee|eff|if|gee|ge|ha|age|aitch|each) ?([1-8])\b").expect("chess squares"));
    let mut s = said.to_lowercase();
    for (pattern, word) in WORDS.iter() {
        s = pattern.replace_all(&s, *word).into_owned();
    }
    let letter = |heard: &str| match heard {
        "ay" | "hey" | "ah" => "a",
        "see" | "sea" | "ze" => "c",
        "the" => "d",
        "he" => "e",
        "if" | "eff" => "f",
        "age" | "aitch" | "each" => "h",
        other => &other[..1],
    }
    .to_string();
    SQUARE.replace_all(&s, |c: &regex::Captures| letter(&c[1]) + &c[2]).into_owned()
}

/// The moves of `p` that `s` (`as_squares`) may mean. None: these words are no move; an empty
/// list: a move that cannot be made; several: he has to ask.
fn meant(s: &str, p: &Position) -> Option<Vec<Move>> {
    let words: Vec<&str> = s.split_whitespace().collect();
    let piece = |word: &str| {
        Some(match word {
            "pawn" | "pawns" | "pond" | "bauer" | "bauern" => Pawn,
            "knight" | "night" | "nite" | "horse" | "springer" | "pferd" => Knight,
            "bishop" | "läufer" => Bishop,
            "rook" | "rock" | "brook" | "tower" | "turm" => Rook,
            "queen" | "dame" => Queen,
            "king" | "könig" => King,
            _ => return None,
        })
    };
    let castles = words.iter().any(|w| matches!(*w, "castle" | "castles" | "castling" | "rochade" | "rochiere"));
    let (mut squares, mut mover, mut victim, mut file, mut becomes, mut takes) = (Vec::new(), None, None, None, None, false);
    let (mut long, mut short) = (false, false);
    for (i, word) in words.iter().enumerate() {
        if let Some(square) = square_of(word) {
            squares.push(square);
        } else if let Some(kind) = piece(word) {
            match () {
                _ if castles => {
                    long |= kind == Queen;
                    short |= kind == King;
                }
                _ if takes && victim.is_none() => victim = Some(kind),
                _ if mover.is_none() && squares.is_empty() => mover = Some(kind),
                _ => becomes = Some(kind),
            }
        } else {
            match *word {
                "takes" | "take" | "took" | "captures" | "capture" | "x" | "schlägt" | "schlag" | "schlage" | "nimmt" | "nimm" => takes = true,
                "long" | "lange" | "lang" | "große" | "queenside" => long = true,
                "short" | "kurze" | "kurz" | "kleine" | "kingside" => short = true,
                one if one.len() == 1 && ("b"..="h").contains(&one) || (one == "a" && words.get(i + 1).is_some_and(|n| matches!(*n, "takes" | "x" | "schlägt"))) => file = Some(one.as_bytes()[0] - b'a'),
                "castle" | "castles" | "castling" | "rochade" | "rochiere" | "side" | "s" | "to" | "too" | "nach" | "auf" | "on" | "onto" | "from" | "von" | "move" | "moves" | "moved" | "put" | "go" | "goes" | "my" | "the" | "your" | "a" | "please" | "bitte" | "and" | "und" | "der"
                | "die" | "das" | "den" | "dem" | "mein" | "meine" | "meinen" | "deinen" | "deine" | "zieh" | "ziehe" | "setz" | "setze" | "check" | "schach" | "with" | "mit" | "promote" | "promotes" | "becomes" | "wird" | "into" | "zur" | "zum" | "i" | "ich" | "jai" | "jay" => {}
                _ => return None,
            }
        }
    }
    let legal = p.legal();
    if castles {
        let ways: Vec<Move> = legal.into_iter().filter(|m| p.kind(m.from) == Some(King) && m.to.abs_diff(m.from) == 2 && (long == short || (m.to < m.from) == long)).collect();
        return squares.is_empty().then_some(ways);
    }
    let (from, to) = match squares[..] {
        [] if takes && (victim.is_some() || mover.is_some()) => (None, None),
        [to] => (None, Some(to)),
        [from, to] => (Some(from), Some(to)),
        _ => return None,
    };
    let mut fits: Vec<Move> = legal
        .into_iter()
        .filter(|m| to.is_none_or(|to| m.to == to) && from.is_none_or(|from| m.from == from) && mover.is_none_or(|k| p.kind(m.from) == Some(k)) && file.is_none_or(|x| m.from % 8 == x))
        .filter(|m| (!takes || p.taken(*m).is_some()) && victim.is_none_or(|k| p.taken(*m) == Some(k)) && (m.becomes.is_none() || m.becomes == Some(becomes.unwrap_or(Queen))))
        .collect();
    // ("E4" is the pawn's, as it is written.)
    if mover.is_none() && from.is_none() && fits.len() > 1 && fits.iter().any(|m| p.kind(m.from) == Some(Pawn)) {
        fits.retain(|m| p.kind(m.from) == Some(Pawn));
    }
    Some(fits)
}

// -------------------------------------------------------------------------------- the game ----

#[derive(Clone)]
pub struct Game {
    /// The start, and the position after each move.
    line: Vec<Position>,
    pub moves: Vec<Move>,
    /// The moves as they are written.
    pub written: Vec<String>,
    /// Sir plays White.
    pub white: bool,
    pub level: Level,
    /// He is at his move.
    pub thinking: bool,
    /// How it ended.
    pub ended: Option<String>,
    /// The move he would play in Sir's place.
    pub hint: Option<Move>,
    /// Sir's last move could have been any of these.
    asked: Vec<Move>,
    pub at: Instant,
}

static GAME: Mutex<Option<Game>> = Mutex::new(None);
static OPEN: AtomicBool = AtomicBool::new(false);
/// Counts what changed on the board: its window is drawn again only then.
static CHANGES: AtomicU64 = AtomicU64::new(0);
/// A sentence without his name is a move only so long after the last one.
const AT_THE_BOARD: Duration = Duration::from_secs(600);

fn game() -> MutexGuard<'static, Option<Game>> {
    GAME.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn is_open() -> bool {
    OPEN.load(Ordering::Acquire)
}

pub fn close() {
    OPEN.store(false, Ordering::Release);
}

pub fn version() -> u64 {
    CHANGES.load(Ordering::Acquire)
}

fn changed() {
    CHANGES.fetch_add(1, Ordering::AcqRel);
    crate::gui::refresh();
}

/// Off the window's thread: he thinks there, and the store is on a disk.
pub fn aside(work: impl FnOnce() + Send + 'static) {
    let _ = std::thread::Builder::new().name("jai-chess".into()).spawn(work);
}

/// The game as it stands.
pub fn view<R>(look: impl FnOnce(&Game) -> R) -> Option<R> {
    game().as_ref().map(look)
}

impl Game {
    fn new(white: bool, level: Level) -> Self {
        Self { line: vec![Position::start()], moves: Vec::new(), written: Vec::new(), white, level, thinking: false, ended: None, hint: None, asked: Vec::new(), at: Instant::now() }
    }

    pub fn now(&self) -> &Position {
        self.line.last().expect("a game has its starting position")
    }

    pub fn his_turn(&self) -> bool {
        self.ended.is_none() && !self.thinking && self.now().white == self.white
    }

    fn play(&mut self, m: Move) {
        let next = self.now().after(m);
        self.written.push(self.now().written(m));
        self.moves.push(m);
        self.line.push(next);
        (self.hint, self.at) = (None, Instant::now());
        self.asked.clear();
        self.ended = self.end();
    }

    /// How the game is over, if it is.
    fn end(&self) -> Option<String> {
        let p = self.now();
        let same = self.line.iter().filter(|o| o.key() == p.key()).count();
        Some(
            if p.legal().is_empty() {
                match (p.check(), p.white == self.white) {
                    (true, true) => "Checkmate. A good game, Sir.",
                    (true, false) => "Checkmate. Well played, Sir.",
                    _ => "Stalemate: a draw, Sir.",
                }
            } else if same >= 3 {
                "The same position for the third time: a draw, Sir."
            } else if p.quiet >= 100 {
                "Fifty moves without a capture or a pawn: a draw, Sir."
            } else if p.bare() {
                "Neither of us can win with that: a draw, Sir."
            } else {
                return None;
            }
            .into(),
        )
    }

    /// The moves Sir may mean: the one he was asked about ("from d2", "not d2"), or a new one.
    fn fits(&self, said: &str) -> Option<Vec<Move>> {
        let s = as_squares(said);
        let fits = meant(&s, self.now());
        let words: Vec<&str> = s.split_whitespace().collect();
        let not = words.iter().any(|w| ["not", "nicht"].contains(w));
        let stands: Vec<Move> = self.asked.iter().copied().filter(|m| words.contains(&square_name(m.from).as_str()) != not).collect();
        if stands.len() == 1 && words.len() <= 5 && fits.as_ref().is_none_or(|f| f.len() != 1) { Some(stands) } else { fits }
    }

    /// The game that was kept.
    fn kept() -> Option<Self> {
        let kept = crate::kit::get(TOOL, "game")?;
        let mut game = Self::new(kept["white"].as_bool()?, Level::named(kept["level"].as_str()?)?);
        for word in kept["moves"].as_str()?.split_whitespace() {
            let becomes = word.get(4..5).and_then(|k| Some([Knight, Bishop, Rook, Queen]["nbrq".find(k)?]));
            let m = Move { from: square_of(word.get(..2)?)?, to: square_of(word.get(2..4)?)?, becomes };
            if !game.now().legal().contains(&m) {
                return None;
            }
            game.play(m);
        }
        game.ended = kept["ended"].as_str().map(str::to_string);
        Some(game)
    }
}

/// The game as it stands is written down (it goes on after a restart).
fn keep() {
    let kept = view(|g| {
        let moves: Vec<String> = g.moves.iter().map(|m| square_name(m.from) + &square_name(m.to) + m.becomes.map_or("", |k| ["", "n", "b", "r", "q", ""][k as usize])).collect();
        json!({ "moves": moves.join(" "), "white": g.white, "level": g.level.name(), "ended": g.ended })
    });
    if let Some(Err(e)) = kept.map(|kept| crate::kit::put(TOOL, "game", &kept)) {
        tracing::warn!("[CHESS] The game was not kept: {e}");
    }
    changed();
}

/// He thinks on a thread of its own, about a second; beside a running game a third of that, and
/// only when the game leaves the core free.
fn thought(line: &[Position], level: Level) -> Option<Move> {
    let (line, gaming) = (line.to_vec(), crate::vram_guard::game_now().is_some());
    let luck = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |t| t.as_nanos() as u64);
    let work = move || {
        if gaming {
            crate::platform::lower_thread_priority();
        }
        think(&line, level, Duration::from_millis(if gaming { 350 } else { 1_000 }), luck)
    };
    std::thread::Builder::new().name("jai-chess-think".into()).spawn(work).ok()?.join().ok()?
}

/// He thinks and moves; what he says to it. (Blocks for as long as he thinks.)
fn reply() -> String {
    let his = game().as_mut().filter(|g| g.ended.is_none() && !g.thinking && g.now().white != g.white).map(|g| {
        g.thinking = true;
        (g.line.clone(), g.level)
    });
    let Some((line, level)) = his else {
        return view(|g| g.ended.clone()).flatten().unwrap_or_default();
    };
    changed();
    let found = thought(&line, level);
    let said = {
        let mut game = game();
        // (Taken back, given up, or a new game, while he thought.)
        let Some(g) = game.as_mut().filter(|g| g.line == line && g.ended.is_none()) else { return String::new() };
        g.thinking = false;
        let Some(m) = found else { return String::new() };
        let said = g.now().spoken(m);
        g.play(m);
        match &g.ended {
            Some(end) => format!("{said}. {end}"),
            None if g.now().check() => format!("{said}. Check."),
            None => format!("{said}."),
        }
    };
    keep();
    said
}

/// A move made on the board: he answers on it (and aloud only how it ended).
pub fn play(m: Move) {
    if let Some(g) = game().as_mut().filter(|g| g.his_turn() && g.now().legal().contains(&m)) {
        g.play(m);
    } else {
        return;
    }
    aside(|| {
        keep();
        reply();
        if let Some(end) = view(|g| g.ended.clone()).flatten() {
            crate::announcements::say(end);
        }
    });
}

fn open(new: Game) {
    *game() = Some(new);
    keep();
    show();
}

fn show() {
    OPEN.store(true, Ordering::Release);
    crate::hud_dock::cancel_close(crate::chess_board::ID);
    changed();
}

/// Another game, the sides turned round.
pub fn again() {
    let (white, level) = view(|g| (!g.white, g.level)).unwrap_or((true, Level::Normal));
    open(Game::new(white, level));
    reply();
}

pub fn set_level(level: Level) {
    if let Some(g) = game().as_mut() {
        g.level = level;
    }
    keep();
}

/// Sir's last move and the answer to it are taken back.
pub fn take_back() -> bool {
    {
        let mut game = game();
        let Some(g) = game.as_mut().filter(|g| g.line.iter().take(g.moves.len()).any(|p| p.white == g.white)) else { return false };
        loop {
            g.moves.pop();
            g.written.pop();
            g.line.pop();
            if g.now().white == g.white {
                break;
            }
        }
        (g.ended, g.hint, g.thinking) = (None, None, false);
        g.asked.clear();
    }
    keep();
    true
}

/// The move he would play in Sir's place, shown on the board. (Blocks while he thinks.)
pub fn hint() -> Option<String> {
    let line = view(|g| g.his_turn().then(|| g.line.clone())).flatten()?;
    let m = thought(&line, Level::Hard)?;
    if let Some(g) = game().as_mut().filter(|g| g.line == line) {
        g.hint = Some(m);
    }
    changed();
    Some(line.last()?.spoken(m).replace("I castle", "Castle"))
}

pub fn resign() {
    if let Some(g) = game().as_mut().filter(|g| g.ended.is_none()) {
        g.ended = Some("You resigned, Sir.".into());
        g.thinking = false;
    }
    keep();
}

/// Whether he waits for a move of Sir's at the board: it needs no name.
pub fn awaits() -> bool {
    is_open() && view(|g| g.his_turn() && g.at.elapsed() < AT_THE_BOARD).unwrap_or(false)
}

/// Whether `text`, said without his name, is a move Sir can make now.
pub fn would_answer(text: &str) -> bool {
    // ("Before" alone is b4 only when his name is said.)
    awaits() && !text.trim_matches(|c: char| !c.is_alphanumeric()).eq_ignore_ascii_case("before") && view(|g| g.fits(text).is_some_and(|fits| !fits.is_empty())).unwrap_or(false)
}

// --------------------------------------------------------------------------------- the orders ----

/// "Play chess with me", "a new game of chess as black", "lass uns Schach spielen", and at the
/// board "knight to f3", "take my move back", "give me a hint". `s`: the fast path's normalised phrase.
pub fn command(s: &str) -> Option<Value> {
    const ASK: &[&str] = &[
        "play", "start", "begin", "open", "show", "continue", "resume", "new", "another", "game", "match", "round", "board", "of", "a", "an", "the", "our", "my", "let", "lets", "us", "we", "can", "could", "shall", "you", "me", "i", "id", "want", "like", "would", "to", "with", "against", "please", "now",
        "as", "on", "in", "level", "mode", "white", "black", "easy", "normal", "hard", "again", "spiel", "spiele", "spielen", "wir", "ich", "will", "möchte", "eine", "ein", "partie", "runde", "neue", "neues", "noch", "gegen", "mit", "mich", "mir", "dich", "dir", "uns", "lass", "wollen", "öffne", "zeig",
        "das", "weiter", "weiterspielen", "als", "weiß", "schwarz", "leicht", "mittel", "schwer", "bitte", "jetzt", "auf",
    ];
    const BOARD: &[&str] = &["chess", "schach", "chessboard", "schachbrett", "schachpartie", "schachspiel"];
    let s = s.trim().trim_end_matches(['?', '.', '!']);
    let words: Vec<&str> = s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let has = |list: &[&str]| words.iter().any(|w| list.contains(w));
    let level = || {
        Some(match () {
            _ if has(&["easy", "easier", "leicht", "leichter"]) => "easy",
            _ if has(&["normal", "mittel"]) => "normal",
            _ if has(&["hard", "harder", "schwer", "schwerer"]) => "hard",
            _ => return None,
        })
    };
    if has(BOARD) && words.iter().all(|w| ASK.contains(w) || BOARD.contains(w)) {
        // (A lone "chess" is no order, nor is "open chess on …": the words above hold no site.)
        let does = has(&["play", "start", "begin", "open", "show", "continue", "resume", "new", "another", "spiel", "spiele", "spielen", "weiterspielen", "öffne", "zeig", "neue", "again", "game", "match", "round", "partie", "runde"]);
        let white = match (has(&["white", "weiß"]), has(&["black", "schwarz"])) {
            (true, false) => json!(true),
            (false, true) => json!(false),
            _ => Value::Null,
        };
        return does.then(|| json!({ "action": "start", "new": has(&["new", "another", "neue", "neues", "noch", "again"]), "white": white, "level": level() }));
    }
    if !is_open() {
        return None;
    }
    let act = |action: &str| Some(json!({ "action": action }));
    match s {
        "take that back" | "take it back" | "take my move back" | "take back my move" | "take back my last move" | "undo my move" | "undo my last move" | "nimm den zug zurück" | "nimm meinen zug zurück" | "zug zurück" => return act("back"),
        "give me a hint" | "a hint" | "a hint please" | "hint" | "hint please" | "what should i play" | "what would you play" | "whats my best move" | "what is my best move" | "gib mir einen tipp" | "tipp" | "ein tipp" | "was soll ich ziehen" | "was würdest du ziehen" => return act("hint"),
        "i resign" | "i give up" | "ich gebe auf" | "you win" | "du hast gewonnen" => return act("resign"),
        "new game" | "another game" | "rematch" | "neues spiel" | "neue partie" | "noch eine partie" | "revanche" => return Some(json!({ "action": "start", "new": true })),
        // (In the middle of a game that is the music's.)
        "play again" | "nochmal" | "noch einmal" if view(|g| g.ended.is_some()).unwrap_or(false) => return Some(json!({ "action": "start", "new": true })),
        "whose move is it" | "whose turn is it" | "is it my move" | "is it my turn" | "wer ist dran" | "bin ich dran" => return act("turn"),
        "make it easier" | "play easier" | "make it harder" | "play harder" | "mach es leichter" | "mach es schwerer" | "spiel leichter" | "spiel schwerer" => return Some(json!({ "action": "level", "level": level() })),
        _ => {}
    }
    view(|g| g.fits(s).is_some()).unwrap_or(false).then(|| json!({ "action": "move", "text": s }))
}

pub async fn run(args: &Value) -> Result<String, String> {
    let args = args.clone();
    tokio::task::spawn_blocking(move || order(&args)).await.map_err(|e| e.to_string())?
}

fn order(args: &Value) -> Result<String, String> {
    let line = |text: &str| Ok(say(text, text));
    let level = args["level"].as_str().and_then(Level::named);
    match args["action"].as_str().unwrap_or("") {
        "start" => {
            if game().is_none() {
                let kept = Game::kept();
                *game() = kept;
            }
            let goes_on = view(|g| g.ended.is_none()).unwrap_or(false);
            if goes_on && args["new"] != true && args["white"].is_null() {
                if let Some(level) = level {
                    set_level(level);
                }
                show();
                if view(|g| !g.thinking && g.now().white != g.white).unwrap_or(false) {
                    return line(&format!("Our game goes on, Sir. {}", reply()));
                }
                return line(if view(|g| g.moves.is_empty()) == Some(true) { "You have white, Sir. Your move." } else { "Our game goes on, Sir. It's your move." });
            }
            let (white, old) = view(|g| (!g.white, g.level)).unwrap_or((true, Level::Normal));
            let white = args["white"].as_bool().unwrap_or(white);
            open(Game::new(white, level.unwrap_or(old)));
            if white { line("You have white, Sir. Your move.") } else { line(&format!("You have black, Sir. {}", reply())) }
        }
        "move" => {
            let text = args["text"].as_str().unwrap_or("");
            {
                let mut game = game();
                let g = game.as_mut().ok_or("We have no game running, Sir. Say \"play chess with me\".")?;
                if let Some(end) = &g.ended {
                    return Err(format!("{end} Say \"new game\" for another."));
                }
                if !g.his_turn() {
                    return Err("One moment, Sir: it's my move.".into());
                }
                let fits = g.fits(text).unwrap_or_default();
                match fits[..] {
                    [m] => g.play(m),
                    [] => return Err(if g.now().check() { "That's not possible, Sir: you're in check." } else { "That's not a legal move, Sir." }.into()),
                    _ => {
                        let kind = g.now().kind(fits[0].from).filter(|k| fits.iter().all(|m| g.now().kind(m.from) == Some(*k)));
                        let from: Vec<String> = fits.iter().map(|m| square_name(m.from).to_uppercase()).collect();
                        let ask = format!("Which {}, Sir: from {}?", kind.map_or("piece", Kind::name), from.join(" or "));
                        g.asked = fits;
                        return Err(ask);
                    }
                }
            }
            keep();
            line(&reply())
        }
        "back" if take_back() => line("Taken back, Sir. Your move."),
        "back" => Err("There's no move of yours to take back, Sir.".into()),
        "hint" => hint().map(|m| say(format!("{m}."), format!("{m}, Sir."))).ok_or_else(|| "It's not your move, Sir.".into()),
        "resign" => {
            resign();
            line("A good game, Sir. Say \"new game\" for another.")
        }
        "level" => {
            let now = view(|g| g.level).ok_or("We have no game running, Sir.")?;
            let level = level.unwrap_or(now);
            set_level(level);
            line(&format!("I play {} now, Sir.", if level == Level::Normal { "as usual".into() } else { format!("on {}", level.name()) }))
        }
        "turn" => line(&view(|g| match &g.ended {
            Some(end) => end.clone(),
            None if g.now().white == g.white => format!("It's your move, Sir: you have {}.", if g.white { "white" } else { "black" }),
            None => "It's mine, Sir. One moment.".into(),
        }).unwrap_or_else(|| "We have no game running, Sir.".into())),
        other => Err(format!("The chess board has no action '{other}'.")),
    }
}

/// A game after `moves` (as they are written), Sir with White or not, for the board's pictures.
#[cfg(test)]
pub fn for_pictures(moves: &[&str], white: bool) {
    let mut g = Game::new(white, Level::Normal);
    for one in moves {
        let m = g.now().legal().into_iter().find(|m| g.now().written(*m) == *one).unwrap_or_else(|| panic!("{one} after {:?}", g.written));
        g.play(m);
    }
    g.at = Instant::now().checked_sub(Duration::from_secs(2)).unwrap_or(g.at);
    *game() = Some(g);
}

#[cfg(test)]
pub fn forget() {
    *game() = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count(p: &Position, depth: u32) -> u64 {
        let moves = p.legal();
        if depth == 1 { moves.len() as u64 } else { moves.iter().map(|m| count(&p.after(*m), depth - 1)).sum() }
    }

    /// The numbers of positions the chess world has agreed on: every rule is in them (castling
    /// through check, en passant with a pin, promotions).
    #[test]
    fn the_rules_are_those_of_chess() {
        for (fen, depth, positions) in [
            (START, 4, 197_281),
            ("r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0", 3, 97_862),
            ("8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0", 4, 43_238),
            ("r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0", 3, 9_467),
            ("rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 1", 3, 62_379),
            ("r4rk1/1pp1qppp/p1np1n2/2b1p1B1/2B1P1b1/P1NP1N2/1PP1QPPP/R4RK1 w - - 0", 3, 89_890),
        ] {
            assert_eq!(count(&Position::read(fen).unwrap(), depth), positions, "{fen}");
        }
        assert!(Position::read("nonsense").is_none());
    }

    #[test]
    fn he_finds_the_mate_and_does_not_give_his_queen_away() {
        let best = |fen: &str, level| square_name(think(&[Position::read(fen).unwrap()], level, Duration::from_secs(20), 7).unwrap().to);
        // (The opening's random choice is for the first positions of a game: a line of seven is past it.)
        let mated = |fen: &str, level| {
            let p = Position::read(fen).unwrap();
            let m = think(&vec![p.clone(); 7], level, Duration::from_secs(20), 7).unwrap();
            (p.written(m), m)
        };
        assert_eq!(mated("6k1/5ppp/8/8/8/8/5PPP/R5K1 w - - 0", Level::Normal).0, "Ra8#");
        // (Mate in two: a sacrifice first.)
        assert_eq!(mated("r5rk/5p1p/5R2/4B3/8/8/7P/7K w - - 0", Level::Normal).0, "Ra6+", "the only mate in three");
        let hanging = mated("rnb1kbnr/pppp1ppp/8/4p3/4P2q/5N2/PPPP1PPP/RNBQKB1R w KQkq - 0", Level::Normal);
        assert_eq!(hanging.0, "Nxh4", "the queen stands to be taken");
        assert!(["e4", "d4", "f3", "c3", "e3", "d3", "c4", "g3"].contains(&best(START, Level::Hard).as_str()));
        assert!(think(&[Position::read("7k/5Q2/6K1/8/8/8/8/8 b - - 0").unwrap()], Level::Easy, Duration::from_secs(1), 1).is_none(), "stalemate: nothing to play");
    }

    #[test]
    fn he_plays_a_whole_game_against_himself_by_the_rules() {
        let mut game = Game::new(true, Level::Normal);
        for turn in 0..300 {
            if game.ended.is_some() {
                break;
            }
            let level = if game.now().white { Level::Normal } else { Level::Easy };
            // (Time enough for the whole depth: the same game on every PC.)
            let m = think(&game.line, level, Duration::from_secs(20), turn).unwrap();
            assert!(game.now().legal().contains(&m), "{} in {:?}", square_name(m.to), game.written);
            game.play(m);
        }
        assert_eq!(game.ended.as_deref(), Some("Checkmate. Well played, Sir."), "the careful side wins: {:?}", game.written);
    }

    #[test]
    fn the_same_position_for_the_third_time_is_a_draw() {
        let mut game = Game::new(true, Level::Normal);
        // (The first time a pawn has just stepped two squares: with nothing to take it, it is the same.)
        for line in "e4 e5 Nf3 Nc6 Ng1 Nb8 Nf3 Nc6 Ng1 Nb8".split(' ') {
            assert_eq!(game.ended, None, "{:?}", game.written);
            let m = game.now().legal().into_iter().find(|m| game.now().written(*m) == line).unwrap();
            game.play(m);
        }
        assert!(game.ended.is_some_and(|end| end.contains("third time")));
    }

    #[test]
    fn a_move_is_understood_as_it_is_said() {
        let start = Position::start();
        let open = Position::read("r1bqkbnr/pppp1ppp/2n5/4p3/3PP3/5N2/PPP2PPP/RNBQKB1R b KQkq d3 0").unwrap();
        let castle = Position::read("r3k2r/pppq1ppp/2n5/8/8/2N5/PPPQ1PPP/R3K2R w KQkq - 0").unwrap();
        let two = Position::read("4k3/8/8/8/8/8/3N3N/4K3 w - - 0").unwrap();
        let queen = Position::read("8/4P2k/8/8/8/8/8/4K3 w - - 0").unwrap();
        for (p, said, line) in [
            (&start, "Pawn to e4.", "e4"), (&start, "e4", "e4"), (&start, "E 4", "e4"), (&start, "E-4!", "e4"), (&start, "e2 to e4", "e4"), (&start, "e two e four", "e4"), (&start, "he 4", "e4"), (&start, "e for", "e4"), (&start, "Bauer nach e4", "e4"), (&start, "the 4", "d4"),
            (&start, "Knight to F3", "Nf3"), (&start, "night f3", "Nf3"), (&start, "knight f three", "Nf3"), (&start, "move my knight to if 3", "Nf3"), (&start, "Springer auf f3", "Nf3"), (&start, "Knight to see three", "Nc3"), (&start, "before", "b4"), (&start, "pawn to a4", "a4"), (&start, "hey 3", "a3"),
            (&open, "e takes d4", "exd4"), (&open, "pawn takes d4", "exd4"), (&open, "takes d4", "exd4"), (&open, "Knight takes the pawn", "Nxd4"), (&open, "knight takes on d4", "Nxd4"), (&open, "Springer schlägt d4", "Nxd4"),
            (&castle, "castle king side", "O-O"), (&castle, "castle short", "O-O"), (&castle, "castle queenside", "O-O-O"), (&castle, "lange Rochade", "O-O-O"), (&castle, "queen takes queen", "Qxd7+"), (&castle, "take the queen", "Qxd7+"),
            (&two, "knight d2 to f3", "Ndf3"), (&two, "knight h to f3", "Nhf3"),
            (&queen, "e8", "e8=Q"), (&queen, "pawn to e8 and becomes a knight", "e8=N"), (&queen, "e8 becomes a knight", "e8=N"), (&queen, "e8 queen", "e8=Q"), (&queen, "Bauer nach e8 wird Turm", "e8=R"),
        ] {
            let fits = meant(&as_squares(said), p).unwrap_or_else(|| panic!("{said}: no move"));
            assert_eq!(fits.iter().map(|m| p.written(*m)).collect::<Vec<_>>(), [line], "{said}");
        }
        assert_eq!(meant("knight to f3", &two).map(|f| f.len()), Some(2), "he asks which");
        // (Asked which one, he hears the square it stands on.)
        let asked = Game { line: vec![two.clone()], asked: meant("knight to f3", &two).unwrap(), ..Game::new(true, Level::Easy) };
        for (said, from) in [("d2", "d2"), ("The one on H2.", "h2"), ("from dee two", "d2"), ("no, not d2", "h2"), ("nicht h2", "d2")] {
            assert_eq!(asked.fits(said).map(|f| f.iter().map(|m| square_name(m.from)).collect::<Vec<_>>()), Some(vec![from.to_string()]), "{said}");
        }
        assert_eq!((asked.fits("I'm not sure"), asked.fits("not d2 or h2")), (None, None));
        assert_eq!(meant("castle", &castle).map(|f| f.len()), Some(2));
        assert_eq!(meant("pawn to e5", &start), Some(vec![]), "a move, but none he can make");
        for said in ["play the next song", "what time is it", "queen", "the king is dead", "take a break", "knight rider", "open the door", "I have 3 apples", "e", "be careful", "rock music", "turn the volume to 4", "take it", ""] {
            assert_eq!(meant(&as_squares(said), &start), None, "{said}");
        }
    }

    #[test]
    fn a_game_is_played_by_voice_and_kept() {
        let _one = crate::kit::test_lock();
        crate::kit::clear(TOOL);
        *game() = None;
        close();
        for (said, white, level) in [("play chess with me", Value::Null, Value::Null), ("let's play a game of chess", Value::Null, Value::Null), ("start a new chess game as black on easy", json!(false), json!("easy")), ("lass uns eine Partie Schach spielen", Value::Null, Value::Null), ("can we play chess", Value::Null, Value::Null), ("open the chess board", Value::Null, Value::Null)] {
            let (tool, args) = crate::phrasings::route(&crate::wake::canon(&format!("JAI, {said}"))).unwrap_or_default();
            assert_eq!((tool.as_str(), &args["action"], &args["white"], &args["level"]), (TOOL, &json!("start"), &white, &level), "{said}: {args}");
        }
        for said in ["what are the rules of chess", "play chess music", "who invented chess", "play the song one night in bangkok from chess", "open chess.com", "knight to f3", "give me a hint", "new game"] {
            assert_eq!(command(&crate::intents::normalize_phrase(said)), None, "{said}");
        }
        assert!(order(&json!({"action": "start", "new": true, "white": true, "level": "easy"})).unwrap().contains("You have white"));
        assert!(awaits() && would_answer("pawn to e4") && !would_answer("pawn to e5") && !would_answer("the weather is nice") && !would_answer("Before?"));
        // (Asked for again before the first move, it is the same game, not one with the sides turned round.)
        assert!(order(&json!({"action": "start", "new": false})).unwrap().contains("You have white"));
        // (The words of a move come through every reading before it: "knight" is no "night light".)
        for said in ["knight to f3", "pawn to e4", "e4", "night f3", "Springer auf f3", "give me a hint", "I resign", "take my move back", "whose move is it", "make it harder", "new game"] {
            let (tool, args) = crate::phrasings::route(&crate::wake::canon(&format!("JAI, {said}"))).unwrap_or_default();
            assert_eq!(tool, TOOL, "{said}: {args}");
        }
        assert!(order(&json!({"action": "move", "text": "pawn to e5"})).unwrap_err().contains("not a legal move"));
        let answer = order(&json!({"action": "move", "text": "pawn to e4"})).unwrap();
        assert_eq!(view(|g| (g.moves.len(), g.his_turn())), Some((2, true)), "{answer}");
        // (After a restart it goes on where it stood.)
        *game() = None;
        assert!(order(&json!({"action": "start", "new": false})).unwrap().contains("goes on"));
        assert_eq!(view(|g| g.moves.len()), Some(2));
        assert!(order(&json!({"action": "back"})).is_ok() && order(&json!({"action": "back"})).is_err());
        assert_eq!(view(|g| g.moves.len()), Some(0));
        assert!(order(&json!({"action": "hint"})).is_ok() && view(|g| g.hint.is_some()) == Some(true));
        assert!(order(&json!({"action": "resign"})).is_ok() && !awaits());
        *game() = None;
        close();
        crate::kit::clear(TOOL);
    }
}
