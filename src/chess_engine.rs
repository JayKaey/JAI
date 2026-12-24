//! The rules of chess and how J.A.I. plays (`chess` keeps the game, `chess_board` draws it): what
//! may move where, what a position is worth, the look ahead, and the opponents Sir can choose
//! from, each with the Elo it was measured at.

use std::time::{Duration, Instant};
use Kind::{Bishop, King, Knight, Pawn, Queen, Rook};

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
    pub fn name(self) -> &'static str {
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
    pub quiet: u32,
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

/// The squares from each one on to the edge of the board, each way of `AROUND`; 64 ends them.
static RAYS: [[[u8; 8]; 8]; 64] = {
    let (mut all, mut from) = ([[[64; 8]; 8]; 64], 0);
    while from < 64 {
        let mut way = 0;
        while way < 8 {
            let (dx, dy) = AROUND[way];
            let (mut x, mut y, mut n) = (from as i8 % 8 + dx, from as i8 / 8 + dy, 0);
            while x >= 0 && x < 8 && y >= 0 && y < 8 {
                all[from][way][n] = (y * 8 + x) as u8;
                (x, y, n) = (x + dx, y + dy, n + 1);
            }
            way += 1;
        }
        from += 1;
    }
    all
};

fn ray(from: u8, way: usize) -> impl Iterator<Item = u8> {
    RAYS[from as usize][way].iter().copied().take_while(|to| *to < 64)
}

/// "e4".
pub fn square_name(square: u8) -> String {
    format!("{}{}", (b'a' + square % 8) as char, square / 8 + 1)
}

pub fn square_of(name: &str) -> Option<u8> {
    let b = name.as_bytes();
    (b.len() == 2 && (b'a'..=b'h').contains(&b[0]) && (b'1'..=b'8').contains(&b[1])).then(|| (b[1] - b'1') * 8 + b[0] - b'a')
}

impl Position {
    /// From the first five fields of a FEN line.
    pub fn read(fen: &str) -> Option<Self> {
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
            || (0..8).any(|way| {
                let far = if way < 4 { Rook } else { Bishop };
                let first = ray(square, way).enumerate().find(|(_, to)| self.board[*to as usize].is_some());
                first.is_some_and(|(n, to)| at(to).is_some_and(|k| k == far || k == Queen || (n == 0 && k == King)))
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
            let ways = match kind {
                Pawn => {
                    self.pawn(from, taking, &mut out);
                    continue;
                }
                Knight => 0..0,
                Bishop => 4..8,
                Rook => 0..4,
                Queen | King => 0..8,
            };
            let mut goes = |to: u8| {
                let there = self.board[to as usize];
                if there.map_or(!taking, |(_, white)| white != self.white) {
                    out.push(Move { from, to, becomes: None });
                }
                there.is_none()
            };
            if kind == Knight {
                JUMPS.iter().filter_map(|way| step(from, *way)).for_each(|to| {
                    goes(to);
                });
            }
            for way in ways {
                for to in ray(from, way) {
                    if !goes(to) || kind == King {
                        break;
                    }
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

    /// Whether the piece on `from` could go to `to`, were it not for its king.
    pub fn exposes(&self, from: u8, to: u8) -> bool {
        self.moves(false).into_iter().any(|m| (m.from, m.to) == (from, to) && !self.after(m).sound())
    }

    /// What `m` takes.
    pub fn taken(&self, m: Move) -> Option<Kind> {
        let passing = || (self.passed == Some(m.to) && self.kind(m.from) == Some(Pawn)).then_some(Pawn);
        self.kind(m.to).or_else(passing)
    }

    /// Every move a side's pieces may make once it is their turn, whatever stands in the way now:
    /// one made ahead is played only if it can be when the time comes.
    pub fn ahead(&self, white: bool) -> Vec<Move> {
        let up = if white { 1 } else { -1 };
        let from = (0..64u8).filter_map(|s| self.board[s as usize].filter(|(_, theirs)| *theirs == white).map(|(kind, _)| (s, kind)));
        from.flat_map(|(from, kind)| {
            let steps = |by: &[(i8, i8)]| by.iter().filter_map(|by| step(from, *by)).collect::<Vec<_>>();
            let to = match kind {
                Pawn => steps(&[(0, up), (-1, up), (1, up), (0, 2 * up)][..if from / 8 == if white { 1 } else { 6 } { 4 } else { 3 }]),
                Knight => steps(&JUMPS),
                King => [steps(&AROUND), if from == if white { 4 } else { 60 } { steps(&[(2, 0), (-2, 0)]) } else { Vec::new() }].concat(),
                Bishop => (4..8).flat_map(|way| ray(from, way)).collect(),
                Rook => (0..4).flat_map(|way| ray(from, way)).collect(),
                Queen => (0..8).flat_map(|way| ray(from, way)).collect(),
            };
            to.into_iter().map(move |to| Move { from, to, becomes: (kind == Pawn && matches!(to / 8, 0 | 7)).then_some(Queen) })
        })
        .collect()
    }

    pub fn kind(&self, square: u8) -> Option<Kind> {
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
    pub fn key(&self) -> u64 {
        const fn mixed(n: u64) -> u64 {
            let mut z = (n + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        }
        static PIECES: [u64; 768] = {
            let (mut all, mut n) = ([0; 768], 0);
            while n < 768 {
                all[n] = mixed(n as u64);
                n += 1;
            }
            all
        };
        let pieces = self.board.iter().enumerate().filter_map(|(at, piece)| piece.map(|(kind, white)| PIECES[at * 12 + kind as usize + if white { 6 } else { 0 }]));
        let rights = self.castle.iter().fold(u64::from(self.white), |all, right| all * 2 + u64::from(*right));
        // (The square stepped over counts only where a pawn stands to take there.)
        let below = if self.white { -1 } else { 1 };
        let passed = self.passed.filter(|over| [-1, 1].iter().any(|dx| step(*over, (*dx, below)).is_some_and(|at| self.board[at as usize] == Some((Pawn, self.white)))));
        pieces.fold(mixed(1_000 + rights * 65 + passed.map_or(64, u64::from)), |all, one| all ^ one)
    }

    /// What the side to move wins by taking on `to`: each side takes with its cheapest piece, and
    /// only as long as that pays.
    pub fn wins_on(&self, to: u8) -> i32 {
        let Some(there) = self.kind(to) else { return 0 };
        let cost = |m: &Move| self.kind(m.from).map_or(0, |kind| if kind == King { MATE } else { WORTH[kind as usize] });
        let taking = self.legal().into_iter().filter(|m| m.to == to).min_by_key(cost);
        taking.map_or(0, |m| (WORTH[there as usize] - self.after(m).wins_on(to)).max(0))
    }

    /// Neither side can win with what is left.
    pub fn bare(&self) -> bool {
        let left: Vec<Kind> = self.board.iter().flatten().map(|(k, _)| *k).filter(|k| *k != King).collect();
        matches!(left[..], [] | [Knight | Bishop])
    }

    /// "Nf3", "exd5", "O-O", "e8=Q+".
    pub fn written(&self, m: Move) -> String {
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
    pub fn spoken(&self, m: Move) -> String {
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
pub const MATE: i32 = 100_000;

/// What a piece of White's is worth on a square, by kind; the last row is the king's once few
/// pieces are left. (Black's: the square seen from the other side.)
static PLACES: [[i32; 64]; 7] = {
    let (mut all, mut kind) = ([[0; 64]; 7], 0);
    while kind < 7 {
        let mut at = 0;
        while at < 64 {
            let (x, y) = (at % 8, at / 8);
            all[kind][at] = SQUARES[kind][7 - y][if x < 4 { x } else { 7 - x }] + if kind < 5 { WORTH[kind] } else { 0 };
            at += 1;
        }
        kind += 1;
    }
    all
};

impl Position {
    /// How the side to move stands. (Where nothing outside `alpha` and `beta` matters, that is
    /// seen before the pieces' free squares are counted.)
    fn standing(&self, alpha: i32, beta: i32) -> i32 {
        let side = |white: bool| if white { 1 } else { -1 };
        let place = |table: usize, square: usize, white: bool| PLACES[table][if white { square } else { square ^ 56 }];
        // Per side: its pieces' worth, its bishops, and the ranks its pawns stand on, file by
        // file (with one beside the board on either side), seen from its own side.
        let (mut sum, mut pieces, mut bishops, mut pawns) = (0, [0, 0], [0, 0], [[0u8; 10]; 2]);
        for (at, piece) in self.board.iter().enumerate() {
            let Some((kind, white)) = piece.filter(|(k, _)| *k != King) else { continue };
            let whose = usize::from(white);
            sum += side(white) * place(kind as usize, at, white);
            match kind {
                Pawn => pawns[whose][at % 8 + 1] |= 1 << if white { at / 8 } else { 7 - at / 8 },
                _ => pieces[whose] += WORTH[kind as usize],
            }
            bishops[whose] += i32::from(kind == Bishop);
        }
        let early = (pieces[0] + pieces[1]).min(FULL);
        for white in [false, true] {
            let (mine, theirs) = (&pawns[usize::from(white)], &pawns[usize::from(!white)]);
            let mut worth = if bishops[usize::from(white)] > 1 { 30 } else { 0 };
            for x in (1..=8).filter(|x| mine[*x] != 0) {
                // (One behind another, or none beside it to guard it.)
                worth -= 12 * (mine[x].count_ones() as i32 - 1 + i32::from(mine[x - 1] | mine[x + 1] == 0));
                // Nothing before it on its way to the last rank, nor beside that way.
                let front = 7 - mine[x].leading_zeros();
                if theirs[x - 1..=x + 1].iter().all(|file| u32::from(*file) & ((1 << (7 - front)) - 1) == 0) {
                    worth += [0, 5, 10, 20, 40, 70, 110, 0][front as usize] * (2 * FULL - early) / (2 * FULL);
                }
            }
            let king = self.kings[usize::from(white)] as usize;
            worth += (place(5, king, white) * early + place(6, king, white) * (FULL - early)) / FULL;
            sum += side(white) * worth;
        }
        // (Against a bare king the other one comes nearer: that is how the mate is made.)
        if early < 1_500 && pieces[0] != pieces[1] {
            let [b, w] = self.kings;
            let apart = (b % 8).abs_diff(w % 8) + (b / 8).abs_diff(w / 8);
            sum += (14 - i32::from(apart)) * if pieces[1] > pieces[0] { 5 } else { -5 };
        }
        let so_far = side(self.white) * sum;
        if so_far <= alpha.saturating_sub(160) || so_far >= beta.saturating_add(160) {
            return so_far;
        }
        for (from, piece) in self.board.iter().enumerate() {
            let Some((kind, white)) = piece else { continue };
            let (ways, each) = match kind {
                Bishop => (4..8, 4),
                Rook => (0..4, 2),
                Queen => (0..8, 1),
                _ => continue,
            };
            for way in ways {
                for to in ray(from as u8, way) {
                    let there = self.board[to as usize];
                    sum += if there.is_none_or(|(_, w)| w != *white) { side(*white) * each } else { 0 };
                    if there.is_some() {
                        break;
                    }
                }
            }
        }
        side(self.white) * sum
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
    /// How often a quiet move has refuted a line, the deep ones counted more: side, from, to.
    often: Vec<i32>,
}

const KNOWN: usize = 1 << 18;

fn quiet_move(p: &Position, m: Move) -> usize {
    usize::from(p.white) * 4096 + m.from as usize * 64 + m.to as usize
}

impl Search {
    fn new(line: Vec<u64>, think: Duration) -> Self {
        Self { until: Instant::now() + think, over: false, looked: 0, line, known: vec![None; KNOWN], refuted: [[None; 2]; 64], often: vec![0; 2 * 4096] }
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
                self.often[quiet_move(p, *m)].min(49_000)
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
        // (Taking a queen may still bring one that stands so far below back.)
        let standing = p.standing(alpha - 1_100, beta);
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
        if p.quiet >= 100 || p.bare() || self.line.contains(&key) {
            return 0;
        }
        let check = p.check();
        let depth = depth + i32::from(check);
        if depth <= 0 {
            return self.exchanges(p, alpha, beta);
        }
        let slot = key as usize % KNOWN;
        let known = self.known[slot].filter(|k| k.key == key);
        if let Some(k) = known.filter(|k| k.depth >= depth && k.score.abs() < MATE - 500) {
            if k.bound == 0 || (k.bound > 0 && k.score >= beta) || (k.bound < 0 && k.score <= alpha) {
                return k.score;
            }
        }
        if !check && beta.abs() < MATE - 500 {
            let standing = p.standing(alpha, beta);
            // (Far too good for the other side, and near the end of the look: it will not come to this.)
            if depth <= 4 && standing - 90 * depth >= beta {
                return standing;
            }
            // (Still too good for the other side after a move given away: not looked at further.)
            if depth >= 3 && standing >= beta && p.board.iter().flatten().any(|(k, white)| *white == p.white && !matches!(k, Pawn | King)) {
                let passed = Position { white: !p.white, passed: None, ..p.clone() };
                if -self.look(&passed, depth - 3, ply + 1, -beta, 1 - beta) >= beta && !self.over {
                    return beta;
                }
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
                    self.often[quiet_move(p, m)] += depth * depth;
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

/// What a position is worth to White in hundredths of a pawn (a mate: `MATE`, less one for each
/// half-move to it), the best move there, and what it would be worth without that move.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Judged {
    pub worth: i32,
    pub best: Option<Move>,
    pub next: i32,
}

/// In how many moves it is mate; below nothing by Black.
pub fn mate_in(worth: i32) -> Option<i32> {
    let left = MATE - worth.abs();
    (left < 500).then(|| worth.signum() * ((left + 1) / 2))
}

/// He who judges positions: what he finds out about one helps him with its neighbours.
pub struct Judge(Search);

impl Judge {
    pub fn new() -> Self {
        Self(Search::new(Vec::new(), Duration::ZERO))
    }

    pub fn judge(&mut self, p: &Position, time: Duration) -> Judged {
        let (side, search) = (if p.white { 1 } else { -1 }, &mut self.0);
        let mut moves = p.legal();
        let mut found = Judged { worth: if moves.is_empty() && p.check() { -side * MATE } else { 0 }, best: None, next: 0 };
        if moves.is_empty() || p.bare() {
            return found;
        }
        (search.until, search.over, search.line) = (Instant::now() + time, false, vec![p.key()]);
        search.sort(p, &mut moves, None, 0);
        for deep in 0..60 {
            // The best and the second best: only what may be one of the two is looked at in full.
            let mut top = [(-MATE * 2, None); 2];
            for m in &moves {
                let (after, least) = (p.after(*m), top[1].0);
                if top[1].1.is_some() && -search.look(&after, deep, 1, -least - 1, -least) <= least {
                    continue;
                }
                let score = -search.look(&after, deep, 1, -MATE * 2, -least);
                if score > top[0].0 {
                    top = [(score, Some(*m)), top[0]];
                } else if score > top[1].0 {
                    top[1] = (score, Some(*m));
                }
            }
            if search.over {
                break;
            }
            found = Judged { worth: side * top[0].0, best: top[0].1, next: side * top[usize::from(top[1].1.is_some())].0 };
            moves.sort_by_key(|m| top.iter().position(|(_, of)| *of == Some(*m)).unwrap_or(2));
            if mate_in(found.worth).is_some() {
                break;
            }
        }
        found
    }
}

/// Someone Sir can play against.
pub struct Opponent {
    pub name: &'static str,
    /// Measured (see `OPPONENTS`).
    pub elo: u32,
    /// How he plays, as Sir reads it.
    pub plays: &'static str,
    /// So many moves he looks ahead, his own and the other side's; what is taken then is followed
    /// to its end.
    deep: i32,
    /// By so much he misjudges a move, in hundredths of a pawn.
    errs: i32,
    /// Of a thousand moves he weighs, so many whose answer he does not see.
    blind: i32,
}

const fn who(name: &'static str, elo: u32, plays: &'static str, [deep, errs, blind]: [i32; 3]) -> Opponent {
    Opponent { name, elo, plays, deep, errs, blind }
}

/// From the weakest up; the last is J.A.I. himself, with nothing held back.
pub const OPPONENTS: [Opponent; 11] = [
    who("Toby", 250, "Just learnt the rules. Misses most threats.", [1, 290, 580]),
    who("Mia", 400, "Takes what hangs, and leaves much hanging.", [1, 165, 320]),
    who("Finn", 600, "Thinks of your answer, most of the time.", [2, 110, 110]),
    who("Nora", 800, "Gives a piece away now and then.", [2, 64, 30]),
    who("Leo", 1_000, "Plans a little, and overlooks a little.", [3, 62, 27]),
    who("Clara", 1_200, "Steady, with a slip now and then.", [3, 28, 7]),
    who("Otto", 1_400, "Looks two moves ahead and rarely slips.", [4, 18, 2]),
    who("Ada", 1_600, "Sees most tricks coming.", [5, 12, 1]),
    who("Viktor", 1_800, "Takes every chance you leave.", [6, 10, 0]),
    who("Irina", 2_000, "Sees over three moves ahead, misses nothing.", [7, 6, 0]),
    who("J.A.I.", 2_200, "My best: up to a second and a half a move.", [60, 0, 0]),
];

impl Opponent {
    /// By name, however it is written ("jai", "Victor", "Klara").
    pub fn named(name: &str) -> Option<&'static Self> {
        let letters = |name: &str| name.chars().filter(|c| c.is_alphabetic()).collect::<String>().to_lowercase().replace('c', "k");
        OPPONENTS.iter().find(|who| letters(who.name) == letters(name))
    }

    /// Whoever comes nearest to `elo`.
    pub fn rated(elo: u32) -> &'static Self {
        OPPONENTS.iter().min_by_key(|who| who.elo.abs_diff(elo)).expect("somebody to play")
    }

    /// His move in the last of `line`, after so much `time` at the most.
    pub fn choose(&self, line: &[Position], time: Duration, luck: u64) -> Option<Move> {
        let p = line.last()?;
        let mut dice = luck | 1;
        let mut roll = |sides: i32| {
            dice ^= dice << 13;
            dice ^= dice >> 7;
            dice ^= dice << 17;
            (dice >> 33) as i32 % sides
        };
        // (The first moves are not always the same.)
        let errs = if line.len() <= 6 { self.errs.max(12) } else { self.errs };
        let mut search = Search::new(line.iter().map(Position::key).collect(), time);
        let mut legal = p.legal();
        search.sort(p, &mut legal, None, 0);
        // A move, how he misjudges it, whether he sees the answer, and what he makes of it.
        let mut moves: Vec<(Move, i32, bool, i32)> = legal.into_iter().map(|m| (m, roll(errs + 1) + roll(errs + 1) - errs, roll(1_000) >= self.blind, 0)).collect();
        let mut best = moves.first()?.0;
        // Deeper and deeper, the best of the last look first.
        for deep in 0..if moves.len() > 1 { self.deep } else { 0 } {
            let mut top = -MATE * 2;
            for (m, slip, sees, makes) in &mut moves {
                let after = p.after(*m);
                // (What is worse than this no slip can make the best.)
                let least = top - 2 * errs;
                let mut score = least;
                if !*sees {
                    score = -after.standing(-MATE, MATE);
                } else if top == -MATE * 2 || -search.look(&after, deep, 1, -least - 1, -least) > least {
                    score = -search.look(&after, deep, 1, -MATE * 2, -least);
                }
                if search.over {
                    return Some(best);
                }
                *makes = score + *slip;
                if *makes > top {
                    (top, best) = (*makes, *m);
                }
            }
            moves.sort_by_key(|(.., makes)| -makes);
            if top.abs() > MATE - 500 {
                break;
            }
        }
        Some(best)
    }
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

    /// What `who` plays there, with time enough for the whole look ahead.
    fn plays(who: &str, fen: &str, secs: u64) -> Option<String> {
        // (A game's first moves are never quite the same: a line of seven is past them.)
        let line = vec![Position::read(fen).unwrap(); 7];
        let m = Opponent::named(who).unwrap().choose(&line, Duration::from_secs(secs), 7)?;
        Some(line[0].written(m))
    }

    #[test]
    fn the_strong_ones_find_the_mate_and_the_hanging_queen() {
        for (fen, best) in [
            ("6k1/5ppp/8/8/8/8/5PPP/R5K1 w - - 0", "Ra8#"),
            // (Mate in two: a sacrifice first.)
            ("r5rk/5p1p/5R2/4B3/8/8/7P/7K w - - 0", "Ra6+"),
            ("rnb1kbnr/pppp1ppp/8/4p3/4P2q/5N2/PPPP1PPP/RNBQKB1R w KQkq - 0", "Nxh4"),
        ] {
            assert_eq!(plays("Irina", fen, 20).as_deref(), Some(best), "{fen}");
            assert_eq!(plays("J.A.I.", fen, 1).as_deref(), Some(best), "{fen}");
        }
        for who in &OPPONENTS {
            assert_eq!(plays(who.name, "7k/5Q2/6K1/8/8/8/8/8 b - - 0", 1), None, "stalemate: nothing to play");
            assert!(plays(who.name, "k7/8/1K6/8/8/8/8/7R b - - 0", 1).is_some_and(|m| m == "Kb8"), "the only move");
            let sensible = plays(who.name, START, 1).unwrap();
            assert!(sensible.len() >= 2, "{} begins with {sensible}", who.name);
        }
    }

    #[test]
    fn a_position_is_judged() {
        let mut judge = Judge::new();
        let mut judged = |fen: &str| {
            let p = Position::read(fen).unwrap();
            let found = judge.judge(&p, Duration::from_millis(400));
            (found.best.map(|m| p.written(m)), found)
        };
        let (best, start) = judged(START);
        assert!(best.is_some() && start.worth.abs() < 80 && (start.worth - start.next).abs() < 60, "{start:?}");
        // (White takes the queen, or has much less; and the same with the sides changed.)
        let (best, hangs) = judged("rnb1kbnr/pppp1ppp/8/4p3/4P2q/5N2/PPPP1PPP/RNBQKB1R w KQkq - 0");
        assert!(best.as_deref() == Some("Nxh4") && hangs.worth > 600 && hangs.next < 200, "{hangs:?}");
        let (best, hangs) = judged("rnbqkb1r/pppp1ppp/5n2/4p2Q/4P3/8/PPPP1PPP/RNB1KBNR b KQkq - 0");
        assert!(best.as_deref() == Some("Nxh5") && hangs.worth < -600 && hangs.next > -200, "{hangs:?}");
        // A mate, so many moves away, for either side; and what is over.
        let (best, mate) = judged("6k1/5ppp/8/8/8/8/5PPP/R5K1 w - - 0");
        assert_eq!((best.as_deref(), mate_in(mate.worth)), (Some("Ra8#"), Some(1)));
        assert_eq!(mate_in(judged("r5k1/5ppp/8/8/8/8/5PPP/6K1 b - - 0").1.worth), Some(-1));
        assert_eq!(mate_in(judged("r5rk/5p1p/5R2/4B3/8/8/7P/7K w - - 0").1.worth), Some(3));
        assert_eq!(mate_in(judged("R5k1/5ppp/8/8/8/8/5PPP/6K1 b - - 0").1.worth), Some(0));
        assert_eq!(judged("7k/5Q2/6K1/8/8/8/8/8 b - - 0").1, Judged { worth: 0, best: None, next: 0 });
        assert_eq!((mate_in(300), mate_in(-MATE + 4)), (None, Some(-2)));
    }

    #[test]
    fn a_move_made_ahead_may_go_wherever_the_piece_can() {
        let p = Position::start();
        let to = |from: u8| p.ahead(true).into_iter().filter(|m| m.from == from).map(|m| m.to).collect::<std::collections::BTreeSet<_>>();
        assert_eq!(to(12), [20, 28, 19, 21].into(), "e2: on by one or two, and either way to take");
        assert_eq!((to(0).len(), to(1).len(), to(3).len()), (14, 3, 21), "past whatever stands there");
        assert!(to(4).contains(&6) && p.ahead(false).iter().all(|m| m.from >= 48));
        let becomes = Position::read("7k/P7/8/8/8/8/8/K7 b - -").unwrap().ahead(true);
        assert!(becomes.iter().any(|m| m.to == 56 && m.becomes == Some(Queen)));
    }

    #[test]
    fn what_is_won_by_taking_is_counted_to_the_end() {
        let wins = |fen: &str, on: &str| Position::read(fen).unwrap().wins_on(square_of(on).unwrap());
        assert_eq!(wins("4k3/8/3p4/4n3/8/8/4R3/4K3 w - - 0", "e5"), 0, "a rook for a knight that is guarded");
        assert_eq!(wins("4k3/8/8/4n3/8/8/4R3/4K3 w - - 0", "e5"), 320);
        assert_eq!(wins("4k3/8/3p4/4r3/3P4/8/8/4K3 w - - 0", "e5"), 400, "a pawn for the rook, and it is taken");
        assert_eq!(wins("4k3/8/8/4n3/8/8/8/4K3 w - - 0", "e5"), 0, "out of reach");
    }

    #[test]
    fn every_opponent_is_found_by_name_and_by_elo() {
        assert!(OPPONENTS.windows(2).all(|two| two[0].elo < two[1].elo), "from the weakest up");
        for who in &OPPONENTS {
            assert_eq!(Opponent::named(&who.name.to_uppercase()).map(|o| o.name), Some(who.name));
            assert_eq!(Opponent::rated(who.elo).name, who.name);
        }
        for (said, name) in [("jai", "J.A.I."), ("victor", "Viktor"), ("Klara", "Clara")] {
            assert_eq!(Opponent::named(said).map(|o| o.name), Some(name));
        }
        assert!(Opponent::named("nobody").is_none() && Opponent::named("").is_none());
        assert_eq!((Opponent::rated(100).name, Opponent::rated(3_000).name), ("Toby", "J.A.I."));
    }
}
