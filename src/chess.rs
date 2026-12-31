//! Chess with J.A.I. (tool `chess`, 2026-12-23): "play chess with me", "play chess against a 1200",
//! then "knight to f3", "take the bishop", "castle", or a click on the board (`chess_board` draws
//! it). The game, the moves in Sir's words and his orders are here; the rules and how well each
//! opponent plays are `chess_engine`. He thinks a second or two on one core (a part of that beside
//! a running game) and keeps nothing between his moves; the game itself is kept (kit store
//! `chess`), so it goes on after a restart.

use crate::chess_engine::{square_name, square_of, Kind, Move, Opponent, Position, OPPONENTS};
use crate::chess_look::{own_sets, BOARDS, MOVES, SETS};
use crate::chess_openings::{self, Lesson};
use crate::chess_puzzles::{self, Puzzle};
use crate::chess_review::{self, Class, Review};
use crate::kit::say;
use crate::pattern::{re, Regex};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use Kind::{Bishop, King, Knight, Pawn, Queen, Rook};

pub const TOOL: &str = "chess";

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
    // ("A takes d5" and "rook a to d1" name the file; "put a rook on d1" does not.)
    let a_file = |i: usize| {
        let next = words.get(i + 1).copied().unwrap_or("");
        matches!(next, "takes" | "x" | "schlägt") || (i > 0 && piece(words[i - 1]).is_some() && (matches!(next, "to" | "nach" | "auf") || square_of(next).is_some()))
    };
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
                one if one.len() == 1 && ("b"..="h").contains(&one) || (one == "a" && a_file(i)) => file = Some(one.as_bytes()[0] - b'a'),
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

// ------------------------------------------------------------------------------- the clock ----

/// The clocks he can choose: minutes for all of a side's moves, and seconds a move adds.
pub const CLOCKS: [(u32, u32); 7] = [(1, 0), (3, 0), (3, 2), (5, 0), (10, 0), (15, 10), (30, 0)];

/// The clocks of a game. They run once both sides have moved, and only while the board is there.
#[derive(Clone, Debug, PartialEq)]
pub struct Clock {
    pub minutes: u32,
    pub adds: u32,
    /// What Black and White had left as the one to move began to think, and since when he does.
    left: [Duration; 2],
    since: Option<Instant>,
}

impl Clock {
    pub fn new((minutes, adds): (u32, u32)) -> Self {
        Self { minutes, adds, left: [Duration::from_secs(u64::from(minutes) * 60); 2], since: None }
    }

    /// "10 min", "3 | 2".
    pub fn name((minutes, adds): (u32, u32)) -> String {
        if adds == 0 { format!("{minutes} min") } else { format!("{minutes} | {adds}") }
    }

    /// The nearest there is to what Sir said ("five minutes", "blitz").
    fn near(minutes: u32, adds: u32) -> (u32, u32) {
        *CLOCKS.iter().min_by_key(|(m, a)| (m.abs_diff(minutes), a.abs_diff(adds))).expect("there are clocks")
    }

    /// `white` stands still, or its side is to move and its time runs.
    fn left(&self, white: bool, to_move: bool) -> Duration {
        let ran = self.since.filter(|_| to_move).map_or(Duration::ZERO, |since| since.elapsed());
        self.left[usize::from(white)].saturating_sub(ran)
    }

    fn stop(&mut self, white: bool) {
        self.left[usize::from(white)] = self.left(white, true);
        self.since = None;
    }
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
    /// Whom he plays; none: both sides are played at this PC.
    pub who: Option<&'static Opponent>,
    /// Seen from the other side of the board.
    pub turned: bool,
    /// He is at his move.
    pub thinking: bool,
    /// How it ended; and who won: White or not, nobody in a draw.
    pub ended: Option<String>,
    pub won: Option<bool>,
    /// A game from elsewhere, to look through: Black's and White's name. It is not kept, and his
    /// own waits in the store.
    pub names: Option<[String; 2]>,
    /// The same goes for a puzzle he is to solve.
    pub puzzle: Option<Puzzle>,
    /// And for an opening he learns.
    pub lesson: Option<Lesson>,
    pub clock: Option<Clock>,
    /// What he found when he looked through it, or that he is at it.
    pub review: Option<Arc<Review>>,
    pub judging: bool,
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
    if let Some(g) = game().as_mut() {
        g.wait();
    }
}

pub fn version() -> u64 {
    CHANGES.load(Ordering::Acquire)
}

pub fn changed() {
    CHANGES.fetch_add(1, Ordering::AcqRel);
    crate::gui::refresh();
}

/// Off the window's thread: he thinks there, and the store is on a disk.
pub fn aside(work: impl FnOnce() + Send + 'static) {
    let _thread = std::thread::Builder::new().name("jai-chess".into()).spawn(work);
    #[cfg(test)]
    ASIDE.lock().unwrap_or_else(|e| e.into_inner()).extend(_thread.ok());
}

/// What the tests before this one still have him do.
#[cfg(test)]
static ASIDE: Mutex<Vec<std::thread::JoinHandle<()>>> = Mutex::new(Vec::new());

/// A game for the board's pictures, once nothing of an earlier test can change it any more.
#[cfg(test)]
fn set_up(g: Game) {
    let before = std::mem::take(&mut *ASIDE.lock().unwrap_or_else(|e| e.into_inner()));
    before.into_iter().for_each(|thread| drop(thread.join()));
    *game() = Some(g);
}

/// The game as it stands.
pub fn view<R>(look: impl FnOnce(&Game) -> R) -> Option<R> {
    game().as_ref().map(look)
}

impl Game {
    fn new(white: bool, who: Option<&'static Opponent>) -> Self {
        let line = vec![Position::start()];
        Self { line, moves: Vec::new(), written: Vec::new(), white, who, turned: false, thinking: false, ended: None, won: None, names: None, puzzle: None, lesson: None, clock: None, review: None, judging: false, hint: None, asked: Vec::new(), at: Instant::now() }
    }

    /// One he plays himself: it is kept, and goes on after a restart.
    pub fn his_own(&self) -> bool {
        self.names.is_none() && !self.a_task()
    }

    /// A puzzle or an opening: he plays what stands in a book, against nobody.
    pub fn a_task(&self) -> bool {
        self.puzzle.is_some() || self.lesson.is_some()
    }

    pub fn now(&self) -> &Position {
        self.line.last().expect("a game has its starting position")
    }

    /// The position after so many moves.
    pub fn after(&self, moves: usize) -> &Position {
        &self.line[moves.min(self.moves.len())]
    }

    /// Every position up to there, the start first.
    pub fn until(&self, moves: usize) -> &[Position] {
        &self.line[..=moves.min(self.moves.len())]
    }

    /// Whether a move of Sir's is awaited.
    pub fn his_turn(&self) -> bool {
        self.ended.is_none() && !self.thinking && (self.who.is_none() && !self.a_task() || self.now().white == self.white)
    }

    /// Somebody's time has run out.
    pub fn flagged(&self) -> bool {
        [true, false].iter().any(|white| self.left(*white) == Some(Duration::ZERO))
    }

    /// What is left on a side's clock.
    pub fn left(&self, white: bool) -> Option<Duration> {
        self.clock.as_ref().map(|clock| clock.left(white, self.now().white == white))
    }

    pub fn runs(&self) -> bool {
        self.clock.as_ref().is_some_and(|clock| clock.since.is_some())
    }

    /// The clock stands still: the board is closed, or the game is over.
    fn wait(&mut self) {
        let white = self.now().white;
        if let Some(clock) = self.clock.as_mut().filter(|clock| clock.since.is_some()) {
            clock.stop(white);
        }
    }

    /// It runs for the one to move, once both have moved.
    fn run(&mut self) {
        let goes = self.ended.is_none() && self.moves.len() >= 2 && is_open();
        if let Some(clock) = self.clock.as_mut().filter(|clock| goes && clock.since.is_none()) {
            clock.since = Some(Instant::now());
        }
    }

    /// Whose time is up has lost, unless the other side has nothing left to mate with. Whether it
    /// was so just now.
    fn falls(&mut self) -> bool {
        let white = self.now().white;
        if self.ended.is_some() || !self.runs() || self.left(white) > Some(Duration::ZERO) {
            return false;
        }
        self.wait();
        let alone = self.now().board.iter().flatten().all(|(kind, theirs)| *theirs == white || *kind == King);
        let name = self.player(white).0.to_string();
        let whose = if name == "You" { "Your".into() } else { format!("{name}'s") };
        self.ended = Some(format!("{whose} time is up, Sir.{}", if alone { " A draw: there is nothing left to mate with." } else { "" }));
        self.won = (!alone).then_some(!white);
        self.thinking = false;
        true
    }

    fn play(&mut self, m: Move) {
        let mover = self.now().white;
        let next = self.now().after(m);
        if let Some(clock) = &mut self.clock {
            if clock.since.is_some() {
                clock.stop(mover);
                clock.left[usize::from(mover)] += Duration::from_secs(u64::from(clock.adds));
            }
        }
        self.written.push(self.now().written(m));
        self.moves.push(m);
        self.line.push(next);
        (self.hint, self.review, self.at) = (None, None, Instant::now());
        self.asked.clear();
        self.ended = self.end();
        let p = self.now();
        self.won = (self.ended.is_some() && p.check() && p.legal().is_empty()).then_some(!p.white);
        self.run();
    }

    /// Given up, though the board says nothing of it: by Sir, or between two at this PC by the
    /// one to move.
    fn given_up(&mut self, how: String) {
        self.wait();
        (self.ended, self.won) = (Some(how), Some(!self.who.map_or(self.now().white, |_| self.white)));
    }

    /// Who has White or not, by name, and the Elo of one who has one.
    pub fn player(&self, white: bool) -> (&str, Option<u32>) {
        if let Some(puzzle) = &self.puzzle {
            // (How hard it was he hears afterwards.)
            return if white == self.white { ("You", Some(puzzle.score.rating as u32)) } else { ("Puzzle", self.ended.as_ref().map(|_| puzzle.rating)) };
        }
        if self.lesson.is_some() {
            return (if white == self.white { "You" } else { "The book" }, None);
        }
        match (&self.names, self.who) {
            (Some(names), _) => (&names[usize::from(white)], None),
            (None, Some(_)) if white == self.white => ("You", None),
            (None, Some(who)) => (who.name, Some(who.elo)),
            _ => (if white { "White" } else { "Black" }, None),
        }
    }

    /// The game as text (PGN): chess.com, Lichess and every other chess program read it.
    pub fn text(&self) -> String {
        let result = match (&self.ended, self.won) {
            (None, _) => "*",
            (_, Some(true)) => "1-0",
            (_, Some(false)) => "0-1",
            _ => "1/2-1/2",
        };
        let [white, black] = [true, false].map(|side| self.player(side));
        let mut text = format!("[Event \"Chess with J.A.I.\"]\n[Date \"{}\"]\n", chrono::Local::now().format("%Y.%m.%d"));
        for (side, (name, elo)) in [("White", white), ("Black", black)] {
            text += &format!("[{side} \"{}\"]\n", if name == "You" { "Me" } else { name });
            text += &elo.map_or(String::new(), |elo| format!("[{side}Elo \"{elo}\"]\n"));
        }
        text += &format!("[Result \"{result}\"]\n\n");
        for (i, pair) in self.written.chunks(2).enumerate() {
            text += &format!("{}. {} ", i + 1, pair.join(" "));
        }
        text + result
    }

    /// A game from such a text, over as far as it was played.
    fn read(text: &str) -> Result<Self, String> {
        static BESIDE: LazyLock<Regex> = LazyLock::new(|| re(r"\{[^}]*\}|\([^()]*\)|\$\d+|\d+\.+|\be\.p\."));
        let (mut game, mut names) = (Self::new(true, None), ["Black".to_string(), "White".to_string()]);
        let (mut ended, mut moves) = (None, String::new());
        for line in text.lines().map(str::trim) {
            let tag = line.strip_prefix('[').filter(|tag| !tag.starts_with('%')).and_then(|tag| tag.trim_end_matches(']').split_once(' '));
            let Some((tag, value)) = tag else {
                moves += line.split(';').next().unwrap_or("");
                moves.push(' ');
                continue;
            };
            // (The next game of a collection.)
            if !moves.trim().is_empty() {
                break;
            }
            let value = value.trim().trim_matches('"').chars().take(60).collect::<String>();
            match tag {
                "White" | "Black" if !value.is_empty() && value != "?" => names[usize::from(tag == "White")] = value,
                "WhiteElo" | "BlackElo" if rating(&value).is_some() => names[usize::from(tag == "WhiteElo")] += &format!(" ({value})"),
                "Termination" if value.contains(" won ") || value.contains("draw") => ended = Some(value),
                "FEN" => return Err("That game begins from a position of its own, Sir. I can only take one from the start.".into()),
                _ => {}
            }
        }
        // (What is said about a move, and what else could have been played, inside one another.)
        while let Some(less) = Some(BESIDE.replace_all(&moves, " ").into_owned()).filter(|less| *less != moves) {
            moves = less;
        }
        let plain = |one: &str| one.trim_end_matches(['+', '#', '!', '?']).replace('0', "O").replace('=', "");
        for one in moves.split_whitespace().take(1_000) {
            match one {
                "1-0" | "0-1" | "1/2-1/2" | "*" => {
                    if game.ended.is_none() {
                        game.won = (one != "*" && one.len() == 3).then_some(one == "1-0");
                        game.ended = Some(ended.take().unwrap_or_else(|| match game.won {
                            Some(true) => "White won, Sir.".into(),
                            Some(false) => "Black won, Sir.".into(),
                            None => if one == "*" { "As far as it was played, Sir." } else { "A draw, Sir." }.into(),
                        }));
                    }
                    break;
                }
                _ => {
                    let p = game.now();
                    let m = p.legal().into_iter().find(|m| plain(&p.written(*m)) == plain(one)).ok_or_else(|| {
                        if game.moves.is_empty() { "There's no chess game I can read on your clipboard, Sir.".into() } else { format!("I can't follow the game from move {} on, Sir: {one}.", game.moves.len() / 2 + 1) }
                    })?;
                    game.play(m);
                }
            }
        }
        if game.moves.is_empty() {
            return Err("There's no chess game I can read on your clipboard, Sir.".into());
        }
        game.ended.get_or_insert_with(|| "As far as it was played, Sir.".into());
        game.names = Some(names);
        Ok(game)
    }

    /// How the game is over, if it is.
    fn end(&self) -> Option<String> {
        let p = self.now();
        let same = self.line.iter().filter(|o| o.key() == p.key()).count();
        Some(
            if p.legal().is_empty() {
                match (p.check(), self.who.is_some(), p.white == self.white) {
                    (true, true, true) => "Checkmate. A good game, Sir.",
                    (true, true, false) => "Checkmate. Well played, Sir.",
                    (true, false, _) if p.white => "Checkmate: Black wins, Sir.",
                    (true, false, _) => "Checkmate: White wins, Sir.",
                    _ => "Stalemate: a draw, Sir.",
                }
            } else if same >= 3 {
                "The same position for the third time: a draw, Sir."
            } else if p.quiet >= 100 {
                "Fifty moves without a capture or a pawn: a draw, Sir."
            } else if p.bare() {
                "Nobody can win with that: a draw, Sir."
            } else {
                return None;
            }
            .into(),
        )
    }

    fn castles(&self, m: Move) -> bool {
        self.now().kind(m.from) == Some(King) && m.to.abs_diff(m.from) == 2
    }

    /// The moves Sir may mean: the one he was asked about ("from d2", "not d2"), or a new one.
    fn fits(&self, said: &str) -> Option<Vec<Move>> {
        let s = as_squares(said);
        // (Asked on which side he castles, "short" or "queenside" is an answer.)
        let side = || meant(&format!("castle {s}"), self.now()).filter(|ways| ways.len() == 1 && self.asked.contains(&ways[0]) && self.castles(ways[0]));
        let fits = meant(&s, self.now()).or_else(side);
        let words: Vec<&str> = s.split_whitespace().collect();
        let not = words.iter().any(|w| ["not", "nicht"].contains(w));
        let stands: Vec<Move> = self.asked.iter().copied().filter(|m| words.contains(&square_name(m.from).as_str()) != not).collect();
        if stands.len() == 1 && words.len() <= 5 && fits.as_ref().is_none_or(|f| f.len() != 1) { Some(stands) } else { fits }
    }

    /// The game that was kept.
    fn kept() -> Option<Self> {
        let kept = crate::kit::get(TOOL, "game")?;
        // (Until 3.41 it was easy, normal or hard.)
        let who = kept["who"].as_str().or(match kept["level"].as_str() {
            Some("easy") => Some("Finn"),
            Some("normal") => Some("Clara"),
            Some(_) => Some("J.A.I."),
            None => None,
        });
        let mut game = Self::new(kept["white"].as_bool()?, who.and_then(Opponent::named));
        for word in kept["moves"].as_str()?.split_whitespace() {
            let becomes = word.get(4..5).and_then(|k| Some([Knight, Bishop, Rook, Queen]["nbrq".find(k)?]));
            let m = Move { from: square_of(word.get(..2)?)?, to: square_of(word.get(2..4)?)?, becomes };
            if !game.now().legal().contains(&m) {
                return None;
            }
            game.play(m);
        }
        if let Some(how) = kept["ended"].as_str().filter(|_| game.ended.is_none()) {
            game.given_up(how.into());
            if let Some(won) = kept.get("won") {
                game.won = won.as_bool();
            }
        }
        if let [minutes, adds, black, white] = kept["clock"].as_array().map(|all| all.iter().filter_map(Value::as_u64).collect::<Vec<_>>()).unwrap_or_default()[..] {
            game.clock = Some(Clock { left: [black, white].map(Duration::from_millis), ..Clock::new((minutes as u32, adds as u32)) });
        }
        Some(game)
    }
}

/// `now` is written down under `key`. (One writer at a time, each with what holds as its turn
/// comes: the last word is the newest.)
pub fn write_down(key: &str, now: impl FnOnce() -> Option<Value>) {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(Err(e)) = now().map(|now| crate::kit::put(TOOL, key, &now)) {
        tracing::warn!("[CHESS] The {key} was not kept: {e}");
    }
}

/// The game as it stands is written down (it goes on after a restart).
fn keep() {
    write_down("game", || {
        view(|g| {
            let moves: Vec<String> = g.moves.iter().map(|m| square_name(m.from) + &square_name(m.to) + m.becomes.map_or("", |k| ["", "n", "b", "r", "q", ""][k as usize])).collect();
            let clock = g.clock.as_ref().map(|clock| [u64::from(clock.minutes), u64::from(clock.adds), g.left(false).map_or(0, |left| left.as_millis() as u64), g.left(true).map_or(0, |left| left.as_millis() as u64)]);
            remember(g);
            g.his_own().then(|| json!({ "moves": moves.join(" "), "white": g.white, "who": g.who.map(|who| who.name), "ended": g.ended, "won": g.won, "clock": clock }))
        })?
    });
    changed();
}

/// The games that ended, by their moves: a game written down twice counts once.
const RESULTS: &str = "chess_result";

/// A game against one of the opponents that has just ended goes into the record.
fn remember(g: &Game) {
    use std::hash::{Hash, Hasher};
    let Some(who) = g.who.filter(|_| g.ended.is_some() && g.his_own() && g.moves.len() > 1) else { return };
    let mut game = std::hash::DefaultHasher::new();
    (who.name, g.white, &g.written).hash(&mut game);
    let how = g.won.map_or("drawn", |white| if white == g.white { "won" } else { "lost" });
    let _ = crate::kit::put(RESULTS, &format!("{:016x}", game.finish()), &json!({ "who": who.name, "elo": who.elo, "how": how, "at": chrono::Local::now().timestamp() }));
}

/// "What's my chess record?", "how many chess games have I won?", "who won our last game?": with whom, if he says so.
fn record_asked(s: &str) -> Option<Value> {
    static ASKED: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:(?:whats|what is|hows|show me|tell me) (?:my|our) (?P<c1>chess )?(?:record|score|results?|statistics|stats)(?P<c2> (?:in|at) chess)?(?: against (?P<a>.+))?",
            r"|how (?:many (?P<c3>chess )?(?:games|matches)(?P<c4> of chess)? (?:have i|did i) (?:won|win|lost|lose|played|play)|often (?:have i|did i) (?:won|win|lost|lose|played|play))(?P<c5> (?:in|at) chess| chess)?(?: (?:against|to) (?P<b>.+))?",
            r"|how often (?:have i|did i) beat(?:en)? (?P<c>.+)|(?P<last>who won (?:our|my|(?P<the>the)) last (?P<c6>chess )?(?:game|match)(?P<c7> of chess)?)",
            r"|wie (?:viele|oft) (?:(?P<c8>schach)?(?:partien|spiele) )?(?P<c9>schach )?habe ich (?:schon )?(?:gegen (?P<d>.+?) )?(?P<c10>im schach )?(?:gewonnen|verloren|gespielt)|(?P<last2>wer hat (?:die|unsere|unser|das) letzte[ns]? (?P<c11>schach)?(?:partie|spiel) gewonnen))$"
        ))
    });
    let c = ASKED.captures(s)?;
    let known = |name: &str| OPPONENTS.iter().find(|who| who.name.eq_ignore_ascii_case(name.trim())).map(|who| who.name);
    let who = match ["a", "b", "c", "d"].iter().find_map(|n| c.name(n)) {
        Some(name) => Some(known(name.as_str()).or_else(|| matches!(name.as_str(), "you" | "dich").then_some("J.A.I."))?),
        None => None,
    };
    let last = c.name("last").or(c.name("last2")).is_some();
    let chess = (1..=11).any(|n| c.name(&format!("c{n}")).is_some());
    // ("Who won the last game?" may be asked of a football match.)
    (chess || who.is_some() || last && c.name("the").is_none()).then(|| json!({ "action": "record", "who": who }))
}

/// How his games ended, and the last of them.
fn record(who: Option<&str>) -> String {
    let games: Vec<Value> = crate::kit::list(RESULTS).into_iter().map(|(_, game, _)| game).collect();
    told_record(games.iter().filter(|game| who.is_none_or(|who| game["who"] == who)).collect(), who)
}

fn told_record(mut games: Vec<&Value>, who: Option<&str>) -> String {
    games.sort_by_key(|game| game["at"].as_i64());
    let against = who.map_or(String::new(), |who| format!(" against {who}"));
    let Some(last) = games.last() else { return format!("I have no finished game of yours{against} yet, Sir.") };
    let of = |how: &str| games.iter().filter(|game| game["how"] == how).count();
    let (won, lost, drawn) = (of("won"), of("lost"), of("drawn"));
    let n = games.len();
    let all = if n == 1 { format!("One game{against} so far, Sir") } else { format!("{won} of {n} games{against} won, Sir, {lost} lost and {drawn} drawn") };
    let how = match last["how"].as_str() {
        Some("won") => "you won",
        Some("lost") => "you lost",
        _ => "was a draw",
    };
    let name = if who.is_some() { String::new() } else { format!(", against {} with {} Elo,", last["who"].as_str().unwrap_or("someone"), last["elo"]) };
    if n == 1 { format!("{all}: that{name} {how}.") } else { format!("{all}. The last one{name} {how}.") }
}

#[cfg(test)]
#[test]
fn the_record_counts_what_was_finished() {
    assert_eq!(record_asked("whats my chess record").map(|asked| asked["action"].clone()), Some(json!("record")));
    assert!(record_asked("whats my record").is_none() && record_asked("who won the last game").is_none(), "that may be another game");
    let game = |how: &str, at: i64| json!({ "who": "Ada", "elo": 800, "how": how, "at": at });
    let games = [game("won", 1), game("lost", 3), game("won", 2)];
    assert_eq!(told_record(games.iter().collect(), None), "2 of 3 games won, Sir, 1 lost and 0 drawn. The last one, against Ada with 800 Elo, you lost.");
    assert_eq!(told_record(games.iter().take(1).collect(), Some("Ada")), "One game against Ada so far, Sir: that you won.");
    assert!(told_record(Vec::new(), None).starts_with("I have no finished game"));
}

/// `who` thinks on a thread of its own: J.A.I. himself about a second and a half, the others only
/// as deep as they look, which is a blink. Beside a running game a part of that, and only when
/// the game leaves the core free; and never longer than `most`.
fn thought(line: &[Position], who: &'static Opponent, most: Duration) -> Option<Move> {
    let (line, gaming) = (line.to_vec(), crate::vram_guard::game_now().is_some());
    let luck = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |t| t.as_nanos() as u64);
    let work = move || {
        if gaming {
            crate::platform::lower_thread_priority();
        }
        who.choose(&line, Duration::from_millis(if gaming { 350 } else { 1_500 }).min(most), luck)
    };
    std::thread::Builder::new().name("jai-chess-think".into()).spawn(work).ok()?.join().ok()?
}

/// He thinks and moves; what he says to it. (Blocks for as long as he thinks.)
fn reply() -> String {
    let his = game().as_mut().filter(|g| g.ended.is_none() && !g.thinking && g.now().white != g.white).and_then(|g| {
        let who = g.who?;
        g.thinking = true;
        let clock = g.left(g.now().white).zip(g.clock.as_ref());
        // (Of his clock he takes for a move what leaves him enough for thirty more.)
        Some((g.line.clone(), who, clock.map_or(Duration::MAX, |(left, clock)| left / 30 + Duration::from_millis(u64::from(clock.adds) * 800))))
    });
    let Some((line, who, most)) = his else {
        return view(|g| g.ended.clone()).flatten().unwrap_or_default();
    };
    changed();
    let began = Instant::now();
    let found = thought(&line, who, most);
    // (Sir's own piece has to have come to rest before the answer is seen.)
    std::thread::sleep(Duration::from_millis(500).min(most.max(Duration::from_millis(120))).saturating_sub(began.elapsed()));
    let said = {
        let mut game = game();
        // (Taken back, given up, or a new game, while he thought.)
        let Some(g) = game.as_mut().filter(|g| g.line == line && g.ended.is_none()) else { return String::new() };
        g.thinking = false;
        if g.falls() {
            return g.ended.clone().unwrap_or_default();
        }
        let Some(m) = found else { return String::new() };
        let mut said = g.now().spoken(m);
        if who.name != "J.A.I." {
            said = said.replace("I castle", &format!("{} castles", who.name));
        }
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
    {
        let mut game = game();
        let Some(g) = game.as_mut().filter(|g| g.his_turn() && g.now().legal().contains(&m)) else { return };
        if !g.falls() {
            g.play(m);
        }
    }
    aside(|| {
        if view(|g| g.puzzle.is_some()) == Some(true) {
            tried();
            return;
        }
        if view(|g| g.lesson.is_some()) == Some(true) {
            // (The other side's move he sees; how it goes on, he hears.)
            let said = followed();
            if said.contains("Sir") {
                crate::announcements::say(said);
            }
            return;
        }
        keep();
        reply();
        if let Some(end) = view(|g| g.ended.clone()).flatten() {
            crate::announcements::say(end);
        }
    });
}

/// The board looks at the clock as it draws itself; when somebody's time is up the game is over.
pub fn look_at_the_clock() {
    if game().as_mut().is_some_and(Game::falls) {
        aside(|| {
            keep();
            crate::announcements::say(view(|g| g.ended.clone()).flatten().unwrap_or_default());
        });
    }
}

// ----------------------------------------------------------------------------- the puzzles ----

/// A puzzle comes on the board, `harder` than his rating by so many steps; the other side's move
/// opens it. What he says to it. (Blocks for the moment he sees how it stood before.)
pub fn puzzle(harder: i32) -> Option<String> {
    let before = view(|g| g.puzzle.clone()).flatten();
    let new = Puzzle::next(harder, before.as_ref())?;
    let (line, first) = (vec![new.start.clone()], new.moves[0]);
    let white = !new.start.white;
    if let Some(g) = game().as_mut() {
        g.wait();
    }
    keep();
    *game() = Some(Game { line: line.clone(), thinking: true, puzzle: Some(new), ..Game::new(white, None) });
    show();
    std::thread::sleep(Duration::from_millis(700));
    if let Some(g) = game().as_mut().filter(|g| g.line == line) {
        g.play(first);
        g.thinking = false;
    }
    changed();
    Some(format!("{} to move, Sir.", if white { "White" } else { "Black" }))
}

/// Sir's move in a puzzle: the answer follows to a right one, a wrong one goes back. What he says
/// to it. (Blocks until it is his turn again.)
fn tried() -> String {
    let (line, right, done) = {
        let mut game = game();
        let Some(g) = game.as_mut() else { return String::new() };
        let (at, m, mates) = (g.moves.len(), g.moves.last().copied(), g.won == Some(g.white));
        let Some((puzzle, m)) = g.puzzle.as_mut().zip(m) else { return String::new() };
        let right = puzzle.moves.get(at - 1) == Some(&m) || mates;
        let done = right && (mates || at >= puzzle.moves.len());
        puzzle.sign = Some((m.to, right));
        if done || !right {
            puzzle.settle(done);
        }
        g.thinking = true;
        g.ended = done.then(|| "Solved, Sir.".into());
        (g.line.clone(), right, done)
    };
    changed();
    if done || !right {
        keep_score();
    }
    if done {
        return "That's it, Sir.".into();
    }
    std::thread::sleep(Duration::from_millis(if right { 450 } else { 800 }));
    let said = {
        let mut game = game();
        // (Another puzzle, or his own game, while he waited.)
        let Some(g) = game.as_mut().filter(|g| g.line == line) else { return String::new() };
        g.thinking = false;
        if right {
            let answer = g.puzzle.as_ref().and_then(|puzzle| puzzle.moves.get(g.moves.len())).copied();
            let said = answer.map(|m| format!("Right, Sir. {}.", g.now().spoken(m)));
            answer.into_iter().for_each(|m| g.play(m));
            said.unwrap_or_default()
        } else {
            g.moves.pop();
            g.written.pop();
            g.line.pop();
            (g.ended, g.won) = (None, None);
            g.puzzle.iter_mut().for_each(|puzzle| puzzle.sign = None);
            "Not that one, Sir.".into()
        }
    };
    changed();
    said
}

/// The opening he learns comes on the board. What he says to it. (Blocks for the moment the other
/// side takes, if it begins.)
pub fn teach(lesson: Lesson) -> String {
    let name = lesson.name;
    if let Some(g) = game().as_mut() {
        g.wait();
    }
    keep();
    let white = lesson.white;
    *game() = Some(Game { lesson: Some(lesson), ..Game::new(white, None) });
    show();
    lead_on(700);
    format!("{name}, Sir. The arrows show your moves.")
}

/// In a lesson: the other side's move if it is its turn, then the arrow for Sir's. Its move in
/// words. (Blocks as long as it waits.)
fn lead_on(wait: u64) -> Option<String> {
    let (line, theirs) = view(|g| (g.line.clone(), g.now().white != g.white))?;
    if theirs {
        std::thread::sleep(Duration::from_millis(wait));
    }
    let said = {
        let mut game = game();
        // (Another lesson, or his own game, while he waited.)
        let g = game.as_mut().filter(|g| g.line == line)?;
        let said = if theirs {
            let m = *g.lesson.as_ref()?.moves.get(g.moves.len())?;
            let said = g.now().spoken(m);
            g.play(m);
            Some(said)
        } else {
            None
        };
        g.thinking = false;
        g.hint = g.lesson.as_ref().filter(|lesson| lesson.shown).and_then(|lesson| lesson.moves.get(g.moves.len())).copied();
        said
    };
    changed();
    said
}

/// Sir's move in a lesson: after the line's own it goes on, any other goes back and the arrow
/// shows him the right one. What he says to it. (Blocks until it is his turn again.)
fn followed() -> String {
    let (line, right, over, shown) = {
        let mut game = game();
        let Some(g) = game.as_mut() else { return String::new() };
        let (at, m) = (g.moves.len(), g.moves.last().copied());
        let Some((lesson, m)) = g.lesson.as_mut().zip(m) else { return String::new() };
        let right = lesson.moves.get(at - 1) == Some(&m);
        lesson.sign = Some((m.to, right));
        let (over, shown) = (right && at >= lesson.moves.len(), lesson.shown);
        g.thinking = !over || shown;
        g.ended = (over && !shown).then(|| "You know this line, Sir.".into());
        (g.line.clone(), right, over, shown)
    };
    changed();
    if over && !shown {
        return "That's the whole line, Sir.".into();
    }
    if right && !over {
        return lead_on(450).unwrap_or_default();
    }
    std::thread::sleep(Duration::from_millis(if right { 1_200 } else { 800 }));
    let said = {
        let mut game = game();
        let Some(g) = game.as_mut().filter(|g| g.line == line) else { return String::new() };
        if right {
            // Once more from the start, and now without the arrows.
            let lesson = g.lesson.take().map(|lesson| Lesson { shown: false, sign: None, ..lesson });
            *g = Game { lesson, turned: g.turned, thinking: true, ..Game::new(g.white, None) };
            "Now without the arrows, Sir.".to_string()
        } else {
            g.moves.pop();
            g.written.pop();
            g.line.pop();
            (g.ended, g.won, g.thinking) = (None, None, false);
            g.lesson.iter_mut().for_each(|lesson| lesson.sign = None);
            g.hint = g.lesson.as_ref().and_then(|lesson| lesson.moves.get(g.moves.len())).copied();
            g.hint.map(|m| format!("Here it's {}, Sir.", g.now().spoken(m).replace("I castle", "castling"))).unwrap_or_default()
        }
    };
    changed();
    if right {
        lead_on(500);
    }
    said
}

/// The next variation of the opening he is at, or the same line once more.
pub fn another_line(next: bool) -> Option<String> {
    let lesson = view(|g| g.lesson.clone()).flatten()?;
    chess_openings::lesson(&lesson.asked, lesson.side, lesson.nth + usize::from(next)).map(teach)
}

/// "Again" with an opening on the board: its line from the start.
pub fn once_more(text: &str) -> bool {
    is_open() && view(|g| g.lesson.is_some()) == Some(true) && chess_openings::again(&crate::intents::normalize_phrase(text))
}

fn keep_score() {
    if let Some(score) = view(|g| g.puzzle.as_ref().map(|puzzle| puzzle.score.clone())).flatten() {
        score.keep();
    }
}

/// The rest of the puzzle, played for him. What he would have had to play. (Blocks while it goes.)
pub fn solve() -> Option<String> {
    let (said, start) = {
        let mut game = game();
        let g = game.as_mut().filter(|g| g.his_turn())?;
        let m = *g.puzzle.as_ref()?.moves.get(g.moves.len())?;
        g.puzzle.iter_mut().for_each(|puzzle| puzzle.settle(false));
        g.thinking = true;
        (format!("{}, Sir.", g.now().spoken(m).replace("I castle", "Castle")), g.line[0].clone())
    };
    keep_score();
    loop {
        let more = {
            let mut game = game();
            let g = game.as_mut()?;
            let next = g.puzzle.as_ref().and_then(|puzzle| puzzle.moves.get(g.moves.len())).copied();
            // (He may have gone on to the next puzzle.)
            match next.filter(|_| g.thinking && g.line[0] == start) {
                Some(m) => g.play(m),
                None => break,
            }
            let more = g.puzzle.as_ref().is_some_and(|puzzle| puzzle.moves.len() > g.moves.len());
            if !more {
                (g.thinking, g.ended) = (false, Some("That was the solution, Sir.".into()));
            }
            more
        };
        changed();
        if !more {
            break;
        }
        std::thread::sleep(Duration::from_millis(900));
    }
    Some(said)
}

fn open(new: Game) {
    *game() = Some(new);
    keep();
    show();
}

fn show() {
    OPEN.store(true, Ordering::Release);
    if let Some(g) = game().as_mut() {
        g.run();
    }
    aside(|| {
        chess_review::open_book();
        changed();
    });
    crate::hud_dock::cancel_close(crate::chess_board::ID);
    changed();
}

/// A new game against `who`, or between two at this PC, with a clock or without. (Blocks while the
/// other side makes the first move, if it has White, and returns it.)
pub fn start(who: Option<&'static Opponent>, white: bool, clock: Option<(u32, u32)>) -> String {
    open(Game { clock: clock.map(Clock::new), ..Game::new(white, who) });
    reply()
}

/// From now on Sir plays `who`, in the middle of a game too.
fn set_opponent(who: &'static Opponent) {
    if let Some(g) = game().as_mut() {
        g.who = Some(who);
    }
    keep();
    aside(|| {
        reply();
    });
}

/// The board seen from the other side.
pub fn turn_round() {
    if let Some(g) = game().as_mut() {
        g.turned = !g.turned;
    }
    changed();
}

/// Sir's last move and the answer to it are taken back; between two at this PC the last move.
pub fn take_back() -> bool {
    {
        let mut game = game();
        let Some(g) = game.as_mut().filter(|g| g.his_own() && !g.flagged() && g.line.iter().take(g.moves.len()).any(|p| p.white == g.white || g.who.is_none())) else { return false };
        // (The time that was thought away stays away.)
        g.wait();
        loop {
            g.moves.pop();
            g.written.pop();
            g.line.pop();
            if g.now().white == g.white || g.who.is_none() {
                break;
            }
        }
        (g.ended, g.won, g.hint, g.review, g.thinking, g.judging) = (None, None, None, None, false, false);
        g.asked.clear();
        g.run();
    }
    keep();
    true
}

/// He looks at the finished game move by move, and the board shows what he finds. (Blocks for
/// the seconds that takes.)
pub fn review() -> Option<Arc<Review>> {
    let (line, moves) = {
        let mut game = game();
        // (A puzzle has its solution, and does not begin as a game does.)
        let g = game.as_mut().filter(|g| g.ended.is_some() && !g.a_task() && !g.moves.is_empty() && !g.judging)?;
        crate::chess_board::show_review();
        if g.review.is_some() {
            return g.review.clone();
        }
        g.judging = true;
        (g.line.clone(), g.moves.clone())
    };
    changed();
    let found = Arc::new(chess_review::review(&line, &moves));
    if let Some(g) = game().as_mut().filter(|g| g.line == line) {
        (g.judging, g.review) = (false, Some(found.clone()));
    }
    changed();
    Some(found)
}

/// A game somebody has as text comes on the board, to look through; his own waits meanwhile.
pub fn bring(text: &str) -> Result<(), String> {
    let new = Game::read(text)?;
    *game() = Some(new);
    show();
    Ok(())
}

/// His own game stands on the board again, after one from elsewhere.
pub fn back_to_own() {
    let mut kept = Game::kept().unwrap_or_else(|| Game::new(true, Opponent::named("Clara")));
    kept.run();
    *game() = Some(kept);
    changed();
    // (It may have been left while the other side was thinking.)
    aside(|| {
        reply();
    });
}

/// How the side stands whose move it is not, or is: in Sir's words. (Blocks for a blink.)
fn stands() -> Option<String> {
    let now = view(|g| g.now().clone())?;
    chess_review::look(std::slice::from_ref(&now));
    let worth = chess_review::worth(&now)?;
    let mate = crate::chess_engine::mate_in(worth);
    view(|g| {
        let (name, _) = g.player(worth > 0);
        let (has, stands) = if name == "You" { ("have", "stand") } else { ("has", "stands") };
        match (mate, worth.abs()) {
            (Some(0), _) => format!("{name} won, Sir."),
            (Some(moves), _) => format!("{name} {has} mate in {}, Sir.", moves.abs()),
            (_, ..30) => "It's even, Sir.".into(),
            (_, 30..100) => format!("{name} {stands} a little better, Sir."),
            (_, 100..300) => format!("{name} {stands} clearly better, Sir."),
            _ => format!("{name} should win this, Sir."),
        }
    })
}

/// What he says of a finished game he has looked through.
fn summary(review: &Review) -> Option<String> {
    view(|g| {
        // Sir's side first; between two, White's.
        let first = g.who.is_none() || g.white;
        let exact = |white: bool| review.accuracy[usize::from(white)].map(|exact| format!("{:.0} percent", exact));
        let slips = [(Class::Blunder, "blunder"), (Class::Mistake, "mistake")].map(|(class, one)| {
            let count = g.line.iter().zip(&review.moves).filter(|(p, seen)| p.white == first && seen.class == class).count();
            match count {
                0 => String::new(),
                1 => format!("one {one}"),
                many => format!("{many} {one}s"),
            }
        });
        let slips = slips.into_iter().filter(|one| !one.is_empty()).collect::<Vec<_>>().join(" and ");
        let slips = if slips.is_empty() { "no real mistake".into() } else { slips };
        let ((mine, _), (other, _)) = (g.player(first), g.player(!first));
        let theirs = exact(!first).map_or(String::new(), |exact| format!(", {other} at {exact}"));
        format!("{mine} played at {}{theirs}, with {slips}, Sir.", exact(first).unwrap_or_else(|| "nothing".into()))
    })
}

/// Sir plays on from where it stood after so many moves, against whom he plays anyway.
pub fn from_here(moves: usize) {
    if let Some(g) = game().as_mut() {
        let (white, who) = if g.names.is_some() { (g.after(moves).white, Opponent::named("Clara")) } else { (g.white, g.who) };
        let moves = moves.min(g.moves.len());
        *g = Game { line: g.line[..=moves].to_vec(), moves: g.moves[..moves].to_vec(), written: g.written[..moves].to_vec(), ..Game::new(white, who) };
    }
    keep();
    aside(|| {
        reply();
    });
}

/// The move he would play in Sir's place, shown on the board; in a puzzle first the piece, then
/// where it goes. (Blocks while he thinks.)
pub fn hint() -> Option<String> {
    let line = view(|g| g.his_turn().then(|| g.line.clone())).flatten()?;
    if let Some(g) = game().as_mut() {
        let at = g.moves.len();
        if let Some(lesson) = &g.lesson {
            let m = *lesson.moves.get(at)?;
            g.hint = Some(m);
            changed();
            return Some(line.last()?.spoken(m).replace("I castle", "Castle"));
        }
        if let Some(puzzle) = g.puzzle.as_mut() {
            let m = *puzzle.moves.get(at)?;
            puzzle.helped += 1;
            let whole = puzzle.helped > 1;
            g.hint = Some(if whole { m } else { Move { to: m.from, becomes: None, ..m } });
            changed();
            let now = line.last()?;
            return Some(if whole { now.spoken(m).replace("I castle", "Castle") } else { format!("The {} on {}", now.kind(m.from).map_or("piece", Kind::name), square_name(m.from).to_uppercase()) });
        }
    }
    let m = thought(&line, OPPONENTS.last()?, Duration::MAX)?;
    if let Some(g) = game().as_mut().filter(|g| g.line == line) {
        g.hint = Some(m);
    }
    changed();
    Some(line.last()?.spoken(m).replace("I castle", "Castle"))
}

pub fn resign() {
    if let Some(g) = game().as_mut().filter(|g| g.ended.is_none() && !g.a_task()) {
        g.given_up(if g.who.is_some() { "You resigned, Sir." } else if g.now().white { "White resigned, Sir." } else { "Black resigned, Sir." }.into());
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

const BOARD: &[&str] = &["chess", "schach", "chessboard", "schachbrett", "schachpartie", "schachspiel"];

/// The Elo Sir names ("1500", "1500er").
fn rating(word: &str) -> Option<u32> {
    word.trim_end_matches("er").parse().ok().filter(|elo| (100..=3_500).contains(elo))
}

/// Whom Sir wants to play: by name, by Elo ("a 1500", "1200 Elo"), "on hard", or nobody but a
/// friend beside him ("two"). `words`: of a sentence that is about chess.
fn wants(words: &[&str]) -> Option<&'static str> {
    let has = |list: &[&str]| words.iter().any(|w| list.contains(w));
    let best = OPPONENTS.last()?.name;
    if has(&["two", "friend", "friends", "brother", "sister", "dad", "mom", "players", "zwei", "zweit", "freund", "freundin", "bruder", "schwester", "spieler"]) {
        return Some("two");
    }
    let named = words.iter().find_map(|w| Opponent::named(w)).or_else(|| words.iter().find_map(|w| rating(w)).map(Opponent::rated));
    let last = view(|g| g.who).flatten().or(Opponent::named("Clara")).and_then(|now| OPPONENTS.iter().position(|who| who.name == now.name))?;
    named.map(|who| who.name).or(match () {
        _ if has(&["hardest", "strongest", "best", "strength", "schwersten", "stärksten", "stärke"]) => Some(best),
        _ if has(&["easiest", "weakest", "leichtesten", "schwächsten"]) => Some(OPPONENTS[0].name),
        _ if has(&["stronger", "harder", "stärkeren", "schwereren"]) => Some(OPPONENTS[(last + 1).min(OPPONENTS.len() - 1)].name),
        _ if has(&["weaker", "easier", "schwächeren", "leichteren"]) => Some(OPPONENTS[last.saturating_sub(1)].name),
        _ if has(&["easy", "leicht"]) => Some("Finn"),
        _ if has(&["normal", "mittel"]) => Some("Clara"),
        _ if has(&["hard", "schwer"]) => Some("Viktor"),
        _ => None,
    })
}

/// "Make the chess board blue", "wooden chess pieces", "das Schachbrett in Braun", "chess
/// animations off"; `open`: the board stands before him, and "the board" is that one.
fn looks(words: &[&str], open: bool) -> Option<Value> {
    const ASK: &[&str] = &[
        "make", "change", "set", "turn", "switch", "use", "give", "put", "paint", "me", "i", "id", "want", "would", "like", "the", "a", "my", "our", "of", "to", "into", "in", "with", "please", "colour", "color", "colours", "colors", "look", "style", "back", "mach", "mache", "ändere", "stell", "nimm", "gib", "mir",
        "ich", "möchte", "das", "die", "den", "auf", "aus", "mit", "farbe", "bitte", "chess", "schach", "again", "wieder",
    ];
    const PIECES: &[&str] = &["pieces", "figures", "piece", "figuren", "schachfiguren"];
    const SQUARES: &[&str] = &["board", "chessboard", "squares", "schachbrett", "brett", "felder"];
    const MOVING: &[&str] = &["animation", "animations", "animationen", "schachanimation", "schachanimationen", "move", "moves", "moving", "bewegung", "bewegen", "slower", "faster", "langsamer", "schneller"];
    // The words for a look, its set of pieces, its board. (The first whose words are all that is said.)
    const CALLED: [(&[&str], &str, &str); 28] = [
        (&["normal", "standard", "default", "neo"], "Clean", "Green"),
        (&["green", "grün", "grüne", "grünes"], "", "Green"),
        (&["brown", "braun", "braune", "braunes"], "", "Brown"),
        (&["wood", "wooden", "holz", "hölzern", "hölzerne"], "Wood", "Wood"),
        (&["stark", "glass", "glas"], "Stark", "Stark"),
        (&["black", "dark", "schwarz", "dunkel"], "", "Stark"),
        (&["blue", "dark", "blau", "blaue", "blaues"], "", "Blue"),
        (&["purple", "violet", "lila", "violett"], "", "Purple"),
        (&["red", "rot", "rote", "rotes"], "", "Red"),
        (&["orange"], "", "Orange"),
        (&["tan", "beige"], "", "Tan"),
        (&["light", "grey", "gray", "grau", "graue", "graues"], "", "Light"),
        (&["sky", "light", "blue", "himmelblau", "hellblau"], "", "Sky"),
        (&["pink", "rosa", "bubblegum", "bubble", "gum", "candy"], "Candy", "Bubblegum"),
        (&["8", "bit", "pixel"], "", "8-Bit"),
        (&["checkers", "dame"], "", "Checkers"),
        (&["tournament", "turnier"], "", "Tournament"),
        (&["walnut", "nussbaum", "wood"], "", "Walnut"),
        (&["burled", "burl", "wood"], "", "Burled Wood"),
        (&["marble", "marmor"], "Marble", "Marble"),
        (&["icy", "ice", "sea", "eis"], "Ice", "Icy Sea"),
        (&["stone", "stein"], "", "Stone"),
        (&["metal", "metallic", "steel", "metall"], "Metal", "Metal"),
        (&["gold", "golden", "goldene"], "Metal", ""),
        (&["sand"], "", "Sand"),
        (&["parchment", "pergament"], "", "Parchment"),
        (&["newspaper", "zeitung"], "", "Newspaper"),
        (&["book", "printed", "buch", "clean", "simple", "einfache"], "Book", ""),
    ];
    const SPEEDS: [(&[&str], &str); 5] = [
        (&["slow", "slower", "slowly", "langsam", "langsame", "langsamer"], "Slow"),
        (&["fast", "faster", "quick", "quickly", "schnell", "schnelle", "schneller"], "Fast"),
        (&["medium", "normal", "mittel"], "Medium"),
        (&["dynamic", "lively", "dynamisch", "dynamische"], "Dynamic"),
        (&["off", "no", "none", "without", "aus", "ohne", "keine"], "None"),
    ];
    let has = |list: &[&str]| words.iter().any(|w| list.contains(w));
    let known = |said: &&[&str]| has(said) && words.iter().all(|w| [ASK, PIECES, SQUARES, said].iter().any(|list| list.contains(w)) || has(MOVING) && MOVING.contains(w));
    if !(open || has(BOARD) || words.iter().any(|w| w.starts_with("schach"))) {
        return None;
    }
    // ("Chess sounds off", "show the evaluation bar". "Sound off" alone is the PC's.)
    const WAYS: &[&str] = &["on", "off", "an", "aus", "show", "hide", "mute", "zeig", "without", "no", "ohne"];
    const SWITCHES: [(&[&str], &str); 2] = [(&["sound", "sounds", "noises", "ton", "töne", "geräusche", "schachtöne", "schachgeräusche"], "sounds"), (&["evaluation", "eval", "bar", "bewertung", "balken"], "bar")];
    let named = has(BOARD) || has(PIECES) || has(SQUARES) || has(&["evaluation", "eval", "schachtöne", "schachgeräusche"]);
    let switch = SWITCHES.iter().find(|(said, _)| named && has(said) && has(WAYS) && words.iter().all(|w| [ASK, PIECES, SQUARES, WAYS, said].iter().any(|list| list.contains(w))));
    if let Some((_, what)) = switch {
        return Some(json!({ "action": "look", *what: !has(&["off", "aus", "hide", "mute", "without", "no", "ohne"]) }));
    }
    // ("Make the chess board 3D", "a flat chess board".)
    const DEEP: [&[&str]; 2] = [&["3d", "dreidimensional", "depth", "tiefe"], &["2d", "flat", "flach", "flaches", "zweidimensional"]];
    if named && DEEP.iter().any(|said| has(said)) && words.iter().all(|w| [ASK, PIECES, SQUARES, WAYS, DEEP[0], DEEP[1]].iter().any(|list| list.contains(w))) {
        return Some(json!({ "action": "look", "deep": has(DEEP[0]) != has(&["off", "aus", "hide", "without", "no", "ohne"]) }));
    }
    if has(MOVING) {
        // ("Faster" alone may mean anything.)
        let about = words.iter().any(|w| w.starts_with("animation") || w.starts_with("schach")) || has(PIECES) || has(BOARD);
        return SPEEDS.iter().find(|(said, _)| about && known(said)).map(|(_, moves)| json!({ "action": "look", "moves": moves }));
    }
    let pieces = has(PIECES);
    let (_, set, squares) = CALLED.iter().find(|(said, ..)| known(said))?;
    // ("Clean" is a set of its own, and no board.)
    let set = if has(&["clean", "simple", "einfache"]) { "Clean" } else { set };
    let name = if pieces { set } else { squares };
    ((pieces || has(SQUARES)) && !name.is_empty()).then(|| json!({ "action": "look", (if pieces { "pieces" } else { "board" }): name }))
}

/// "Play chess with me", "a game of chess against a 1200 as black", "lass uns Schach spielen", and
/// at the board "knight to f3", "take my move back", "give me a hint". `s`: the fast path's
/// normalised phrase.
pub fn command(s: &str) -> Option<Value> {
    if let Some(asked) = record_asked(s).or_else(|| crate::chess_ideas::command(s)).or_else(|| chess_openings::command(s, is_open() && view(|g| g.lesson.is_some()) == Some(true))) {
        return Some(asked);
    }
    // ("Make the board flat again": the only board that has a depth.)
    static FLAT: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:make|turn|show(?: me)?|mache?|zeig(?: mir)?) (?:the|my|das|mein) (?:board|brett) (?:in |into )?(?P<deep>3 ?d|2 ?d|flat|flach)(?: again| wieder)?$"));
    if let Some(c) = FLAT.captures(s) {
        return Some(json!({ "action": "look", "deep": c["deep"].starts_with('3') }));
    }
    const ASK: &[&str] = &[
        "play", "start", "begin", "open", "show", "continue", "resume", "new", "another", "game", "match", "round", "board", "of", "a", "an", "the", "our", "my", "let", "lets", "us", "we", "can", "could", "shall", "you", "me", "i", "id", "want", "like", "would", "to", "with", "against", "please", "now",
        "as", "on", "in", "at", "level", "mode", "white", "black", "easy", "normal", "hard", "again", "spiel", "spiele", "spielen", "wir", "ich", "will", "möchte", "eine", "ein", "einen", "partie", "runde", "neue", "neues", "noch", "gegen", "mit", "mich", "mir", "dich", "dir", "uns", "lass", "wollen", "ill", "be", "take", "wanna", "around", "about", "real", "quick", "quickly", "challenge", "nehme", "bin", "kurz",
        "öffne", "zeig", "das", "weiter", "weiterspielen", "als", "weiß", "schwarz", "leicht", "mittel", "schwer", "bitte", "jetzt", "auf", "zu", "zweit", "den", "der", "die", "einem", "einer", "meinem", "meiner", "meinen", "mein", "hardest", "strongest", "best", "easiest", "weakest", "opponent",
        "player", "players", "two", "someone", "somebody", "bot", "full", "strength", "your", "elo", "rated", "rating", "friend", "friends", "brother", "sister", "dad", "mom", "gegner", "schwersten", "stärksten", "leichtesten", "schwächsten", "voller", "stärke", "zwei", "spieler", "freund", "freundin",
        "bruder", "schwester", "jemanden", "stronger", "harder", "weaker", "easier", "stärkeren", "schwereren", "schwächeren", "leichteren", "for", "für", "without", "ohne", "no", "clock", "uhr",
    ];
    // ("A 1,500" has lost its comma on the way here.)
    static THOUSANDS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b([1-3]) (\d{3})\b").expect("a number"));
    let s = &*THOUSANDS.replace_all(s.trim().trim_end_matches(['?', '.', '!']), "$1$2");
    // ("With five minutes", "a blitz game": the clock. What is left says whom he plays.)
    static CLOCK: LazyLock<Regex> = LazyLock::new(|| {
        let number = r"(\d+|one|two|three|five|ten|fifteen|thirty|eine?|zwei|drei|fünf|zehn|fünfzehn|dreißig)";
        Regex::new(&format!(r"(?:\b(?:with|on|for|at|mit|auf|für|in|each) (?:a |an |eine[rnm]? )?)?\b(?:{number}[ -]*(?:minutes?|min|minuten?)\b(?: (?:plus|and|und|with|mit) {number}(?: seconds?| sekunden?)?\b)?|(bullet|blitz|rapid)\b)(?: (?:each|per side|jeder|pro seite|clock|uhr))?")).expect("a clock")
    });
    let said = Some(s).filter(|_| !s.contains("timer")).and_then(|s| CLOCK.captures(s));
    let clock = said.as_ref().map(|c| {
        let number = |i: usize| c.get(i).map(|n| match n.as_str() {
            "one" | "ein" | "eine" => 1,
            "two" | "zwei" => 2,
            "three" | "drei" => 3,
            "five" | "fünf" => 5,
            "ten" | "zehn" => 10,
            "fifteen" | "fünfzehn" => 15,
            "thirty" | "dreißig" => 30,
            digits => digits.parse().unwrap_or(5),
        });
        let (minutes, adds) = Clock::near(number(1).unwrap_or(match c.get(3).map(|kind| kind.as_str()) {
            Some("bullet") => 1,
            Some("blitz") => 5,
            _ => 10,
        }), number(2).unwrap_or(0));
        json!([minutes, adds])
    });
    let quick = said.as_ref().is_some_and(|c| c.get(3).is_some());
    let s = &*said.as_ref().and_then(|c| c.get(0)).map_or(std::borrow::Cow::Borrowed(s), |all| format!("{} {}", s[..all.start()].trim(), s[all.end()..].trim()).trim().to_string().into());
    let words: Vec<&str> = s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let has = |list: &[&str]| words.iter().any(|w| list.contains(w));
    if let Some(look) = looks(&words, is_open()) {
        return Some(look);
    }
    let about = has(BOARD);
    let known = words.iter().all(|w| ASK.contains(w) || BOARD.contains(w) || Opponent::named(w).is_some() || rating(w).is_some());
    let white = match (has(&["white", "weiß"]), has(&["black", "schwarz"])) {
        (true, false) => json!(true),
        (false, true) => json!(false),
        _ => Value::Null,
    };
    let start = |who: Option<&str>| {
        let new = clock.is_some() || has(&["new", "another", "neue", "neues", "noch", "again"]);
        Some(match &clock {
            Some(clock) => json!({ "action": "start", "new": new, "white": white, "who": who, "clock": clock }),
            None => json!({ "action": "start", "new": new, "white": white, "who": who }),
        })
    };
    if about && known {
        // (A lone "chess" is no order, nor is "open chess on …": the words above hold no site.)
        let does = quick || has(&["play", "start", "begin", "open", "show", "continue", "resume", "new", "another", "spiel", "spiele", "spielen", "weiterspielen", "öffne", "zeig", "neue", "again", "game", "match", "round", "partie", "runde"]);
        return if does { start(wants(&words)) } else { None };
    }
    // ("A five minute game", "let's play blitz", with the board before him.)
    if clock.is_some() && is_open() && known && (quick || has(&["game", "match", "round", "partie", "runde"])) {
        return start(wants(&words));
    }
    let act = |action: &str| Some(json!({ "action": action }));
    // ("How strong are you at chess?" needs no board; without the word it is about the board.)
    let asks = s.trim_end_matches(" at chess").trim_end_matches(" in chess").trim_end_matches(" im schach").replace("chess elo", "elo").replace("schach elo", "elo").replace("chess board", "board").replace("schachbrett", "brett");
    if about || is_open() {
        match asks.as_str() {
            "how strong are you" | "how good are you" | "what elo are you" | "what is your elo" | "whats your elo" | "what elo do you play" | "what elo do you have" | "wie stark bist du" | "wie gut bist du" | "welche elo hast du" | "was ist deine elo" => return act("elo"),
            "turn the board" | "turn the board around" | "turn the board round" | "flip the board" | "dreh das brett" | "dreh das brett um" => return act("turn_round"),
            _ => {}
        }
    }
    static PUZZLE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(?:(?:can|could|shall) (?:you|i|we) |(?:lets|let us|let me|i want|i want to|id like|id like to|ich will|ich möchte|lass uns|lass mich) )?(?:(?:give|show|bring|get) (?:me|us) |(?:do|solve|play|open|start|try|have) |(?:gib|zeig|mach|stell) mir )?(?:(?:a|an|another|the|some|one|new|next|more|ein|eine|einen|noch|nächste|nächstes|das|die) ){0,3}(?:(harder|hard|difficult|more difficult|tougher|tough|schwereres|schwerere|schweres|schwere)|(easier|easy|simpler|simple|leichteres|leichtere|leichtes|leichte|einfaches))? ?(chess |schach ?)?(?:puzzles?|tactics?|problems?|rätsel|aufgaben?)(?: (?:now|please|bitte|lösen))?$").expect("a puzzle")
    });
    // ("…, an easy one": said where it stands otherwise.)
    static ONE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(.*?)(?:an? )?((?:chess |schach ?)(?:puzzle|tactic|problem|rätsel|aufgabe)),? (?:an?|ein) ((?:real(?:ly)? )?(?:easy|hard|difficult|simple|leichtes|schweres|einfaches))(?: one)?$").expect("a puzzle's afterthought"));
    let turned = ONE.captures(s).map(|c| format!("{}a {} {}", &c[1], &c[3], &c[2]));
    let s = turned.as_deref().unwrap_or(s);
    static MY_RATING: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:whats|what is|how good is|show me|tell me|wie ist|was ist|wie hoch ist) (?:my|meine) (?:chess )?(?:puzzle|tactics|rätsel)[ -]?(?:rating|elo|score|wertung)$|^how good am i at (?:chess )?(?:puzzles|tactics)$").expect("a puzzle rating"));
    if MY_RATING.is_match(s) {
        return act("puzzle_rating");
    }
    // (A puzzle to be solved or shown is a chess puzzle; one to be given may be any riddle.)
    if let Some(asked) = PUZZLE.captures(s).filter(|asked| asked.get(3).is_some() || is_open() || s.contains("puzzle") && ["solve", "do a ", "show me"].iter().any(|word| s.contains(word))) {
        return Some(json!({ "action": "puzzle", "harder": i32::from(asked.get(1).is_some()) - i32::from(asked.get(2).is_some()) }));
    }
    if about || is_open() {
        static ABOUT: LazyLock<[(Regex, &str); 7]> = LazyLock::new(|| {
            const GAME: &str = r"(?:the|my|our|this|that|last|chess|\s)*(?:game|match)";
            [
                // (Copied from chess.com, say: it comes from the clipboard.)
                (format!(r"^(?:review|analy[sz]e|show me|load|open|paste|take|look at) {GAME} (?:i copied|(?:from|on|in) (?:my|the) clipboard)$|^(?:zeig|öffne|analysiere|lade) (?:mir )?die (?:kopierte )?(?:partie|schachpartie)(?: aus der zwischenablage| die ich kopiert habe)$"), "bring"),
                (format!(r"^(?:(?:review|analy[sz]e|go over|look through) {GAME}(?: please| for me)?|(?:game )?review|how (?:did i|well did i) play|(?:show me|what were) my (?:mistakes|blunders)|where did i go wrong|analysiere (?:die|meine|unsere) (?:partie|schachpartie)|wie habe ich gespielt|zeig mir meine fehler)$"), "review"),
                (r"^(?:who(?:s| is) (?:winning|better|ahead)|who stands better|am i (?:winning|losing|better)|how do i stand|wer (?:gewinnt|steht besser)|wie stehe ich)$".into(), "stands"),
                (r"^(?:(?:what|which) opening (?:is|was) (?:this|that|it)|whats (?:this|that|the) opening(?: called)?|what is (?:this|that|the) opening(?: called)?|welche eröffnung (?:ist|war) das|wie heißt (?:diese|die) eröffnung)$".into(), "opening"),
                (format!(r"^(?:copy {GAME}|kopiere? die (?:partie|schachpartie))$"), "copy"),
                (r"^(?:whats|what is|how good is|wie ist|was ist) (?:my|meine) (?:chess )?(?:puzzle |tactics |rätsel)?(?:rating|elo|wertung)$".into(), "puzzle_rating"),
                (format!(r"^(?:back to|go back to|return to|zurück zu) {GAME}$|^zurück zu (?:meiner|unserer) partie$"), "own"),
            ]
            .map(|(pattern, action)| (Regex::new(&pattern).expect("chess orders"), action))
        });
        if let Some((_, action)) = ABOUT.iter().find(|(pattern, _)| pattern.is_match(&asks)) {
            return act(action);
        }
    }
    const HINT: [&str; 15] = [
        "give me a hint", "a hint", "a hint please", "hint", "hint please", "what should i play", "what would you play", "whats my best move", "what is my best move", "gib mir einen tipp", "tipp", "ein tipp",
        "was soll ich ziehen", "was würdest du ziehen", "help me with my move",
    ];
    if !is_open() {
        // (He has just looked away from the board: it is about that game still.)
        let lately = || view(|g| g.his_turn() && !g.moves.is_empty() && g.at.elapsed() < AT_THE_BOARD) == Some(true);
        return if HINT.contains(&s) && lately() { act("hint") } else { None };
    }
    match s {
        _ if HINT.contains(&s) => return act("hint"),
        "take that back" | "take it back" | "take my move back" | "take back my move" | "take back my last move" | "undo my move" | "undo my last move" | "nimm den zug zurück" | "nimm meinen zug zurück" | "zug zurück" => return act("back"),

        "show me the solution" | "whats the solution" | "what is the solution" | "the solution" | "solution" | "solve it" | "solve it for me" | "zeig mir die lösung" | "was ist die lösung" | "die lösung" if view(|g| g.puzzle.is_some()) == Some(true) => return act("solution"),
        "i resign" | "i give up" | "ich gebe auf" | "you win" | "du hast gewonnen" => return act("resign"),
        "new game" | "another game" | "rematch" | "neues spiel" | "neue partie" | "noch eine partie" | "revanche" => return Some(json!({ "action": "start", "new": true })),
        // (In the middle of a game that is the music's.)
        "play again" | "nochmal" | "noch einmal" if view(|g| g.ended.is_some()).unwrap_or(false) => return Some(json!({ "action": "start", "new": true })),
        "whose move is it" | "whose turn is it" | "is it my move" | "is it my turn" | "wer ist dran" | "bin ich dran" => return act("turn"),
        "make it easier" | "play easier" | "mach es leichter" | "spiel leichter" => return Some(json!({ "action": "level", "who": "easier" })),
        "make it harder" | "play harder" | "mach es schwerer" | "spiel schwerer" => return Some(json!({ "action": "level", "who": "harder" })),
        _ => {}
    }
    // ("Play against Ada", "let me play black". "Play 1979" and "play Leo" are the music's.)
    let who = wants(&words);
    let against = who.is_some() && has(&["against", "gegen", "elo", "rated", "opponent", "gegner", "bot", "players"]);
    if known && has(&["play", "spiel", "spiele", "spielen", "against", "gegen"]) && (against || (!white.is_null() && has(&["i", "me", "as", "ich", "als"]))) {
        return start(who);
    }
    view(|g| g.fits(s).is_some()).unwrap_or(false).then(|| json!({ "action": "move", "text": s }))
}

pub async fn run(args: &Value) -> Result<String, String> {
    let mut args = args.clone();
    match args["action"].as_str() {
        Some("bring") => args["text"] = json!(crate::clipboard::read().await?),
        Some("copy") => {
            crate::clipboard::write(&view(Game::text).ok_or("We have no game running, Sir.")?).await?;
            return Ok(say("Copied.", "Copied, Sir."));
        }
        _ => {}
    }
    tokio::task::spawn_blocking(move || order(&args)).await.map_err(|e| e.to_string())?
}

/// What he says as a game begins; `first`: the other side's first move, when it has White.
fn begins(first: &str) -> String {
    let Some((white, who)) = view(|g| Some((g.white, g.who?))).flatten() else { return "White begins, Sir.".into() };
    let against = if who.name == "J.A.I." { String::new() } else { format!(" against {}, about {}", who.name, who.elo) };
    format!("You have {}{against}, Sir. {}", if white { "white" } else { "black" }, if first.is_empty() { "Your move." } else { first })
}

fn order(args: &Value) -> Result<String, String> {
    let line = |text: &str| Ok(say(text, text));
    // Whom he asks for: somebody by name or Elo, or (none) a friend beside him.
    let asked = match args["who"].as_str() {
        Some("two") => Some(None),
        Some("easier" | "harder") => None,
        Some(name) => Some(Some(Opponent::named(name).ok_or_else(|| format!("I know no opponent called {name}, Sir."))?)),
        None => args["elo"].as_u64().map(|elo| Some(Opponent::rated(elo as u32))),
    };
    match args["action"].as_str().unwrap_or("") {
        "start" => {
            if view(Game::his_own) != Some(true) {
                let kept = Game::kept();
                *game() = kept;
            }
            // (Another opponent is another game, once this one has begun.)
            let same = |g: &Game| asked.is_none_or(|who| who.map(|who| who.name) == g.who.map(|who| who.name));
            if args["new"] != true && args["white"].is_null() && view(|g| g.ended.is_none() && same(g)).unwrap_or(false) {
                show();
                if view(|g| g.who.is_some() && !g.thinking && g.now().white != g.white).unwrap_or(false) {
                    return line(&format!("Our game goes on, Sir. {}", reply()));
                }
                return line(&if view(|g| g.moves.is_empty()) == Some(true) { begins("") } else { "Our game goes on, Sir. It's your move.".into() });
            }
            let (white, old, clock) = view(|g| (g.moves.is_empty() == g.white, g.who, g.clock.as_ref().map(|clock| (clock.minutes, clock.adds)))).unwrap_or((true, Opponent::named("Clara"), None));
            // (Another round against the same one is played by the same clock.)
            let clock = args["clock"].as_array().map_or(clock.filter(|_| asked.is_none() && args["new"] == true), |c| Some(Clock::near(c[0].as_u64()? as u32, c.get(1)?.as_u64()? as u32)));
            line(&begins(&start(asked.unwrap_or(old), args["white"].as_bool().unwrap_or(white), clock)))
        }
        "puzzle" => line(&puzzle(args["harder"].as_i64().unwrap_or(0) as i32).ok_or("I have no puzzle left, Sir.")?),
        "solution" => line(&solve().ok_or("There is nothing to solve, Sir.")?),
        "puzzle_rating" => {
            let score = chess_puzzles::Score::kept();
            line(&if score.tried == 0 { "You haven't solved one yet, Sir.".into() } else { format!("{:.0}, Sir: {} of {} solved.", score.rating, score.solved, score.tried) })
        }
        "own" => {
            if view(Game::his_own) != Some(true) {
                back_to_own();
            }
            show();
            line("Here it is, Sir.")
        }
        "look" => {
            let mut look = crate::chess_look::look();
            match [&args["board"], &args["pieces"], &args["moves"]].map(Value::as_str) {
                _ if args["sounds"].is_boolean() => look.sounds = args["sounds"] == true,
                _ if args["bar"].is_boolean() => look.bar = args["bar"] == true,
                _ if args["deep"].is_boolean() => look.deep = args["deep"] == true,
                [Some(board), ..] => look = look.on(BOARDS.iter().find(|known| known.name.eq_ignore_ascii_case(board)).ok_or_else(|| format!("I have no board called {board}, Sir."))?),
                [_, Some(set), _] => look.pieces = own_sets().into_iter().chain(SETS.iter().map(|known| known.name.into())).find(|known| known.eq_ignore_ascii_case(set)).ok_or_else(|| format!("I have no pieces called {set}, Sir."))?,
                [.., Some(moves)] => look.moves = MOVES.iter().find(|(known, _)| known.eq_ignore_ascii_case(moves)).ok_or("They can go slowly, at medium speed, fast, lively or at once, Sir.")?.0.into(),
                _ => return Err("Which board or pieces, Sir?".into()),
            }
            crate::chess_look::set_look(look);
            line("Done, Sir.")
        }
        "turn_round" => {
            turn_round();
            line("Turned, Sir.")
        }
        "bring" => {
            bring(args["text"].as_str().unwrap_or(""))?;
            line(&review().and_then(|review| summary(&review)).unwrap_or_else(|| "Here it is, Sir.".into()))
        }
        "review" => match view(|g| (g.ended.is_some(), g.moves.is_empty(), g.judging)) {
            None | Some((_, true, _)) => Err("We have no game to look at, Sir.".into()),
            Some((false, ..)) => Err("This game isn't over yet, Sir.".into()),
            Some((.., true)) => Err("I'm still looking at it, Sir.".into()),
            _ => {
                show();
                line(&review().and_then(|review| summary(&review)).ok_or("We have no game to look at, Sir.")?)
            }
        },
        "stands" => line(&stands().ok_or("We have no game running, Sir.")?),
        "record" => line(&record(args["who"].as_str())),
        "idea" => line(&crate::chess_ideas::told(args)?),
        "opening" => {
            chess_review::open_book();
            line(&view(|g| chess_review::opening(&g.line)).flatten().map_or("None I know by name, Sir.".into(), |name| format!("{name}, Sir.")))
        }
        "elo" => line(&match view(|g| g.who).flatten() {
            Some(who) if who.name == "J.A.I." => format!("About {}, Sir.", who.elo),
            Some(who) => format!("{} plays at about {}, Sir. I play at about {}.", who.name, who.elo, OPPONENTS.last().map_or(0, |best| best.elo)),
            None => format!("At my best about {}, Sir.", OPPONENTS.last().map_or(0, |best| best.elo)),
        }),
        "move" => {
            let text = args["text"].as_str().unwrap_or("");
            {
                let mut game = game();
                let g = game.as_mut().ok_or("We have no game running, Sir.")?;
                if let Some(end) = &g.ended {
                    return Err(end.clone());
                }
                if !g.his_turn() {
                    return Err("One moment, Sir: it's my move.".into());
                }
                let fits = g.fits(text).unwrap_or_default();
                match fits[..] {
                    _ if g.falls() => return Err(g.ended.clone().unwrap_or_default()),
                    [m] => g.play(m),
                    [] => return Err(if g.now().check() { "That's not possible, Sir: you're in check." } else { "That's not a legal move, Sir." }.into()),
                    _ => {
                        let kind = g.now().kind(fits[0].from).filter(|k| fits.iter().all(|m| g.now().kind(m.from) == Some(*k)));
                        let from: Vec<String> = fits.iter().map(|m| square_name(m.from).to_uppercase()).collect();
                        let ask = if g.castles(fits[0]) { "King's side or queen's side, Sir?".into() } else { format!("Which {}, Sir: from {}?", kind.map_or("piece", Kind::name), from.join(" or ")) };
                        g.asked = fits;
                        return Err(ask);
                    }
                }
            }
            if view(|g| g.puzzle.is_some()) == Some(true) {
                return line(&tried());
            }
            if view(|g| g.lesson.is_some()) == Some(true) {
                return line(&followed());
            }
            keep();
            line(&reply())
        }
        "back" if take_back() => line("Taken back, Sir. Your move."),
        "back" => Err("There's no move of yours to take back, Sir.".into()),
        "hint" => hint().map(|m| say(format!("{m}."), format!("{m}, Sir."))).ok_or_else(|| "It's not your move, Sir.".into()),
        "resign" if view(|g| g.puzzle.is_some()) == Some(true) => line(&solve().ok_or("There is nothing to solve, Sir.")?),
        "resign" => {
            resign();
            line("A good game, Sir.")
        }
        "level" if view(|g| g.puzzle.is_some()) == Some(true) => line(&puzzle(if args["who"] == "easier" { -1 } else { 1 }).ok_or("I have no puzzle left, Sir.")?),
        "level" => {
            let now = view(|g| g.who).ok_or("We have no game running, Sir.")?.and_then(|now| OPPONENTS.iter().position(|who| who.name == now.name)).ok_or("You two play each other, Sir.")?;
            let next = match args["who"].as_str() {
                Some("easier") => now.checked_sub(1).ok_or_else(|| format!("Nobody plays weaker than {}, Sir.", OPPONENTS[now].name))?,
                Some("harder") => Some(now + 1).filter(|next| *next < OPPONENTS.len()).ok_or("That's all I have, Sir.")?,
                _ => return Err("Easier or harder, Sir?".into()),
            };
            set_opponent(&OPPONENTS[next]);
            line(&format!("You play {} now, Sir, about {}.", if next + 1 == OPPONENTS.len() { "me at my best" } else { OPPONENTS[next].name }, OPPONENTS[next].elo))
        }
        "learn" if args["next"].is_boolean() => line(&another_line(args["next"] == true).ok_or("There is no opening on the board, Sir.")?),
        "learn" => {
            let name = args["name"].as_str().unwrap_or_else(|| chess_openings::some_opening());
            line(&teach(chess_openings::lesson(name, args["white"].as_bool(), 0).ok_or_else(|| format!("I know no opening called {name}, Sir."))?))
        }
        "turn" => line(&view(|g| match (&g.ended, g.who) {
            (Some(end), _) => end.clone(),
            (_, None) => format!("It's {}'s move, Sir.", if g.now().white { "White" } else { "Black" }),
            _ if g.now().white == g.white => format!("It's your move, Sir: you have {}.", if g.white { "white" } else { "black" }),
            (_, Some(who)) if who.name == "J.A.I." => "It's mine, Sir. One moment.".into(),
            (_, Some(who)) => format!("It's {}'s, Sir. One moment.", who.name),
        }).unwrap_or_else(|| "We have no game running, Sir.".into())),
        other => Err(format!("The chess board has no action '{other}'.")),
    }
}

/// A game after `moves` (as they are written), Sir with White or not, against `who` (none: two at
/// this PC), for the board's pictures.
#[cfg(test)]
pub fn for_pictures(moves: &[&str], white: bool, who: Option<&str>) {
    let mut g = Game::new(white, who.and_then(Opponent::named));
    for one in moves {
        let m = g.now().legal().into_iter().find(|m| g.now().written(*m) == *one).unwrap_or_else(|| panic!("{one} after {:?}", g.written));
        g.play(m);
    }
    g.at = Instant::now().checked_sub(Duration::from_secs(2)).unwrap_or(g.at);
    set_up(g);
}

/// A lesson as it begins; its moves.
#[cfg(test)]
pub fn lesson_for_pictures(asked: &str, shown: bool) -> Vec<Move> {
    let lesson = Lesson { shown, ..chess_openings::lesson(asked, None, 0).unwrap() };
    let moves = lesson.moves.clone();
    set_up(Game { lesson: Some(lesson), ..Game::new(true, None) });
    lead_on(0);
    moves
}

/// The puzzle at that place, the other side's move played.
#[cfg(test)]
pub fn puzzle_for_pictures(number: usize) -> Vec<Move> {
    let puzzle = Puzzle::read(number).unwrap();
    let (white, moves) = (!puzzle.start.white, puzzle.moves.clone());
    let mut g = Game { line: vec![puzzle.start.clone()], puzzle: Some(puzzle), ..Game::new(white, None) };
    g.play(moves[0]);
    set_up(g);
    moves
}

/// A clock runs, with so much left for Black and White (in milliseconds), and the other side is at
/// its move; then it has made it.
#[cfg(test)]
pub fn thinks_by_the_clock(clock: (u32, u32), left: [u64; 2]) {
    OPEN.store(true, Ordering::Release);
    let mut game = game();
    let g = game.as_mut().unwrap();
    g.clock = Some(Clock { left: left.map(Duration::from_millis), ..Clock::new(clock) });
    g.thinking = g.who.is_some() && g.now().white != g.white;
    g.run();
}

#[cfg(test)]
pub fn answers(written: &str) {
    let mut game = game();
    let g = game.as_mut().unwrap();
    let m = g.now().legal().into_iter().find(|m| g.now().written(*m) == written).unwrap();
    g.thinking = false;
    g.play(m);
}

#[cfg(test)]
pub fn forget() {
    *game() = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_whole_game_is_played_by_the_rules() {
        let [careful, careless] = ["Viktor", "Mia"].map(|name| Opponent::named(name).unwrap());
        let mut game = Game::new(true, Some(careless));
        for turn in 0..300 {
            if game.ended.is_some() {
                break;
            }
            let who = if game.now().white { careful } else { careless };
            // (Time enough for the whole look ahead: the same game on every PC.)
            let m = who.choose(&game.line, Duration::from_secs(20), turn).unwrap();
            assert!(game.now().legal().contains(&m), "{} in {:?}", square_name(m.to), game.written);
            game.play(m);
        }
        assert_eq!(game.ended.as_deref(), Some("Checkmate. Well played, Sir."), "the careful side wins: {:?}", game.written);
    }

    #[test]
    fn the_same_position_for_the_third_time_is_a_draw() {
        let mut game = Game::new(true, None);
        // (The first time a pawn has just stepped two squares: with nothing to take it, it is the same.)
        for line in "e4 e5 Nf3 Nc6 Ng1 Nb8 Nf3 Nc6 Ng1 Nb8".split(' ') {
            assert_eq!(game.ended, None, "{:?}", game.written);
            let m = game.now().legal().into_iter().find(|m| game.now().written(*m) == line).unwrap();
            game.play(m);
        }
        assert_eq!(game.won, None);
        assert!(game.ended.is_some_and(|end| end.contains("third time")));
    }

    #[test]
    fn who_has_won_is_known() {
        let _one = crate::kit::test_lock();
        let won = |moves: &str, white: bool, who: Option<&str>, gives_up: bool| {
            for_pictures(&moves.split_whitespace().collect::<Vec<_>>(), white, who);
            if gives_up {
                game().as_mut().unwrap().given_up("Resigned.".into());
            }
            view(|g| g.won).unwrap()
        };
        assert_eq!(won("e4 e5 Qh5 Nc6 Bc4 Nf6 Qxf7#", false, Some("Clara"), false), Some(true));
        assert_eq!(won("e4 e5", true, Some("Clara"), false), None, "it goes on");
        assert_eq!(won("e4 e5", true, Some("Clara"), true), Some(false), "Sir gave up");
        assert_eq!(won("e4", true, None, true), Some(true), "Black did");
        forget();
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
        let asked = Game { line: vec![two.clone()], asked: meant("knight to f3", &two).unwrap(), ..Game::new(true, None) };
        for (said, from) in [("d2", "d2"), ("The one on H2.", "h2"), ("from dee two", "d2"), ("no, not d2", "h2"), ("nicht h2", "d2")] {
            assert_eq!(asked.fits(said).map(|f| f.iter().map(|m| square_name(m.from)).collect::<Vec<_>>()), Some(vec![from.to_string()]), "{said}");
        }
        assert_eq!((asked.fits("I'm not sure"), asked.fits("not d2 or h2")), (None, None));
        assert_eq!(meant("castle", &castle).map(|f| f.len()), Some(2));
        let asked = Game { line: vec![castle.clone()], asked: meant("castle", &castle).unwrap(), ..Game::new(true, None) };
        for (said, line) in [("king side", "O-O"), ("Short.", "O-O"), ("the queen's side, please", "O-O-O"), ("lang", "O-O-O"), ("castle kingside", "O-O"), ("queen takes d7", "Qxd7+")] {
            assert_eq!(asked.fits(said).map(|f| f.iter().map(|m| castle.written(*m)).collect::<Vec<_>>()), Some(vec![line.to_string()]), "{said}");
        }
        assert_eq!((asked.fits("please"), asked.fits("the king is dead")), (None, None));
        for (said, words) in [("Rochade kurz", "rochade kurz"), ("Kurz.", "kurz"), ("mach kurz das Licht an", "mach das licht an")] {
            assert_eq!(crate::intents::normalize_phrase(said), words);
        }
        let rooks = Position::read("4k3/8/8/8/8/8/4K3/R4R2 w - - 0").unwrap();
        for (said, line) in [("rook a to d1", "Rad1"), ("Turm a nach d1", "Rad1"), ("rook f d1", "Rfd1"), ("put a rook on g1", "Rg1")] {
            assert_eq!(meant(&as_squares(said), &rooks).map(|f| f.iter().map(|m| rooks.written(*m)).collect::<Vec<_>>()), Some(vec![line.to_string()]), "{said}");
        }
        assert_eq!(meant("pawn to e5", &start), Some(vec![]), "a move, but none he can make");
        for said in ["play the next song", "what time is it", "queen", "the king is dead", "take a break", "knight rider", "open the door", "I have 3 apples", "e", "be careful", "rock music", "turn the volume to 4", "take it", ""] {
            assert_eq!(meant(&as_squares(said), &start), None, "{said}");
        }
    }

    #[test]
    fn a_game_goes_out_as_text_and_comes_in_again() {
        let _one = crate::kit::test_lock();
        const MATE: [&str; 7] = ["e4", "e5", "Qh5", "Nc6", "Bc4", "Nf6", "Qxf7#"];
        for_pictures(&MATE, false, Some("Clara"));
        let text = view(Game::text).unwrap();
        assert!(text.contains("[White \"Clara\"]\n[WhiteElo \"1200\"]\n[Black \"Me\"]") && text.ends_with("[Result \"1-0\"]\n\n1. e4 e5 2. Qh5 Nc6 3. Bc4 Nf6 4. Qxf7# 1-0"), "{text}");
        let again = Game::read(&text).unwrap();
        assert_eq!((again.written.join(" "), again.won, again.player(true).0), (MATE.join(" "), Some(true), "Clara (1200)"));
        // As chess.com writes one, with the clock after every move; as Lichess does, with what else was possible.
        let come = Game::read("[Event \"Live Chess\"]\n[White \"mustermann\"]\n[Black \"somebody\"]\n[BlackElo \"1024\"]\n[Result \"0-1\"]\n[Termination \"somebody won by resignation\"]\n\n1. e4 {[%clk 0:09:59.9]} 1... c5 {[%clk 0:09:58]} 2. Nf3 $1 (2. c3 d5 (2... e5 3. d4) 3. exd5) 2... Nc6\n{[%clk 0:09:50]} 3. Bb5! g6 4. 0-0 Bg7 0-1\n\n[Event \"Another\"]\n\n1. d4 *").unwrap();
        assert_eq!((come.written.join(" ").as_str(), come.won, come.ended.as_deref()), ("e4 c5 Nf3 Nc6 Bb5 g6 O-O Bg7", Some(false), Some("somebody won by resignation")));
        assert_eq!((come.player(true), come.player(false)), (("mustermann", None), ("somebody (1024)", None)));
        assert_eq!(Game::read("1.e4 e5 2.Nf3").map(|g| (g.moves.len(), g.won, g.ended.unwrap())), Ok((3, None, "As far as it was played, Sir.".into())));
        assert_eq!(Game::read("1. d4 d5 1/2-1/2").map(|g| g.ended.unwrap()), Ok("A draw, Sir.".into()));
        for (text, why) in [("", "no chess game"), ("Buy milk and 3 eggs.", "no chess game"), ("1. e4 e5 2. Ke3 Nc6", "from move 2 on, Sir: Ke3"), ("[FEN \"8/8/8/8/8/8/8/8 w - - 0 1\"]\n1. e4", "a position of its own")] {
            assert!(Game::read(text).err().unwrap().contains(why), "{text}");
        }
        // It stands on the board to look through; his own game is kept meanwhile, and comes back.
        crate::kit::clear(TOOL);
        for_pictures(&["d4", "d5"], true, Some("Mia"));
        keep();
        bring(&text).unwrap();
        keep();
        assert!(!awaits() && view(|g| g.names.is_some()) == Some(true));
        back_to_own();
        assert_eq!(view(|g| (g.written.join(" "), g.who.map(|who| who.name))), Some(("d4 d5".into(), Some("Mia"))));
        // Left while Mia was to move: she does.
        for_pictures(&["d4"], true, Some("Mia"));
        keep();
        bring(&text).unwrap();
        back_to_own();
        assert!((0..500).any(|_| { std::thread::sleep(Duration::from_millis(20)); view(|g| g.moves.len()) == Some(2) }), "she never moves");
        bring(&text).unwrap();
        assert!(order(&json!({"action": "start", "new": false})).unwrap().contains("goes on"), "his own again");
        // From here on he plays himself, the side whose move it is.
        bring(&text).unwrap();
        from_here(5);
        assert_eq!(view(|g| (g.white, g.names.is_none(), g.ended.is_none(), g.written.len(), g.who.is_some())), Some((false, true, true, 5, true)));
        forget();
        close();
        crate::kit::clear(TOOL);
    }

    #[test]
    fn a_puzzle_is_solved_move_by_move() {
        let _one = crate::kit::test_lock();
        crate::kit::clear(TOOL);
        for_pictures(&["d4", "d5"], true, Some("Mia"));
        keep();
        for (said, harder) in [
            ("give me a chess puzzle", 0), ("give me an easy chess puzzle", -1), ("give me a chess puzzle, an easy one", -1), ("give me a hard chess puzzle", 1), ("can you show me a chess puzzle", 0), ("let's do some chess puzzles", 0), ("chess tactics", 0), ("a harder chess puzzle please", 1), ("gib mir ein Schachrätsel", 0), ("ein leichteres Schachrätsel", -1),
        ] {
            let args = routed(said);
            assert_eq!((&args["action"], &args["harder"]), (&json!("puzzle"), &json!(harder)), "{said}");
        }
        assert_eq!(command("next puzzle"), None, "with no board it may be any riddle");
        assert!(order(&json!({"action": "puzzle_rating"})).unwrap().contains("haven't solved one yet"));
        assert!(order(&json!({"action": "puzzle", "harder": 0})).unwrap().contains(" to move, Sir."));
        assert_eq!((routed("next puzzle"), routed("an easier puzzle")["harder"].clone()), (json!({"action": "puzzle", "harder": 0}), json!(-1)));
        assert_eq!((routed("what's the solution")["action"].clone(), routed("what's my puzzle rating")["action"].clone(), routed("hint")["action"].clone()), (json!("solution"), json!("puzzle_rating"), json!("hint")));
        let right = view(|g| g.puzzle.as_ref().unwrap().moves.clone()).unwrap();
        let state = || view(|g| (g.moves.len(), g.his_turn(), g.puzzle.as_ref().unwrap().state)).unwrap();
        assert!(awaits() && !view(Game::his_own).unwrap() && view(|g| g.now().white == g.white).unwrap());
        // A wrong move goes back and counts; the right one is answered, till the last.
        let wrong = view(|g| g.now().legal().into_iter().find(|m| *m != right[1] && !g.now().after(*m).legal().is_empty())).flatten().unwrap();
        game().as_mut().unwrap().play(wrong);
        assert_eq!((tried().as_str(), state()), ("Not that one, Sir.", (1, true, chess_puzzles::State::Failed)));
        let hint = order(&json!({"action": "hint"})).unwrap();
        assert!(hint.starts_with("The ") && view(|g| g.hint.is_some_and(|m| m.from == m.to)).unwrap(), "{hint}");
        order(&json!({"action": "hint"})).unwrap();
        assert_eq!(view(|g| g.hint).flatten(), Some(right[1]));
        for at in (1..right.len()).step_by(2) {
            game().as_mut().unwrap().play(right[at]);
            let said = tried();
            assert_eq!(said == "That's it, Sir.", at + 1 == right.len(), "{said}");
        }
        assert!(view(|g| g.ended.as_deref() == Some("Solved, Sir.")).unwrap() && !awaits());
        assert!(order(&json!({"action": "puzzle_rating"})).unwrap().contains("0 of 1 solved"), "the first word on it counts");
        // The solution is played for him; there is nothing to take back or to resign.
        order(&json!({"action": "level", "who": "harder"})).unwrap();
        assert!(!take_back());
        let right = view(|g| g.puzzle.as_ref().unwrap().moves.len()).unwrap();
        order(&json!({"action": "resign"})).unwrap();
        assert_eq!(view(|g| (g.moves.len(), g.ended.clone())), Some((right, Some("That was the solution, Sir.".into()))));
        assert!(review().is_none(), "it began as no game does");
        // He goes on to the next one while the last is still being played for him.
        order(&json!({"action": "puzzle", "harder": 0})).unwrap();
        let played = std::thread::spawn(solve);
        std::thread::sleep(Duration::from_millis(200));
        order(&json!({"action": "puzzle", "harder": 0})).unwrap();
        played.join().unwrap();
        assert_eq!(view(|g| (g.moves.len(), g.ended.is_none())), Some((1, true)), "that one is his to solve");
        // His own game has waited.
        assert!(order(&json!({"action": "own"})).is_ok() && view(|g| g.written.join(" ")).unwrap() == "d4 d5");
        (forget(), close());
        crate::kit::clear(TOOL);
    }

    #[test]
    fn a_game_is_played_by_the_clock() {
        let _one = crate::kit::test_lock();
        (forget(), close(), crate::kit::clear(TOOL));
        for (said, clock, who) in [
            ("play chess with five minutes each", [5, 0], None), ("let's play blitz chess", [5, 0], None), ("play bullet chess against Mia", [1, 0], Some("Mia")), ("start a ten minute chess game", [10, 0], None),
            ("play chess against Ada with 3 minutes plus 2 seconds", [3, 2], Some("Ada")), ("spiel Schach mit zehn Minuten", [10, 0], None), ("play rapid chess against a 1600", [10, 0], Some("Ada")), ("play chess for half an hour", [0, 0], None),
        ] {
            if clock == [0, 0] {
                assert_eq!(command(&crate::intents::normalize_phrase(said)), None, "{said}");
                continue;
            }
            let args = routed(said);
            assert_eq!((&args["action"], &args["clock"], args["who"].as_str()), (&json!("start"), &json!(clock), who), "{said}: {args}");
        }
        assert_eq!(Clock::name((3, 2)) + ", " + &Clock::name(Clock::near(12, 0)), "3 | 2, 10 min");
        // It runs once both have moved, stands still while the board is closed, and adds its seconds.
        order(&json!({"action": "start", "new": true, "white": true, "who": "two", "clock": [3, 2]})).unwrap();
        let left = |white: bool| view(|g| g.left(white)).flatten().unwrap().as_millis() as i64;
        let moved = |written: &str| answers(written);
        assert_eq!((left(true), view(Game::runs)), (180_000, Some(false)));
        (moved("e4"), moved("e5"));
        assert_eq!(view(Game::runs), Some(true));
        std::thread::sleep(Duration::from_millis(60));
        assert!((179_000..179_950).contains(&left(true)) && left(false) == 180_000, "{}", left(true));
        moved("Nf3");
        assert!((181_000..181_950).contains(&left(true)), "{}", left(true));
        (close(), std::thread::sleep(Duration::from_millis(60)));
        let still = left(false);
        assert!(view(Game::runs) == Some(false) && still > 179_900, "{still}");
        keep();
        assert_eq!(Game::kept().unwrap().left(false).unwrap().as_millis() as i64, still, "it goes on after a restart");
        (show(), std::thread::sleep(Duration::from_millis(30)));
        assert!(left(false) < still);
        // Whose time is up has lost; against a bare king it is a draw.
        thinks_by_the_clock((3, 2), [0, 60_000]);
        assert!(order(&json!({"action": "move", "text": "nc6"})).unwrap_err().starts_with("Black's time is up, Sir."));
        assert_eq!(view(|g| (g.won, g.runs(), g.his_turn())), Some((Some(true), false, false)));
        assert!(!take_back(), "lost time comes back to nobody");
        let mut alone = Game { line: vec![Position::read("4k3/8/8/8/8/8/4Q3/4K3 w - -").unwrap()], moves: vec![Move { from: 0, to: 0, becomes: None }; 2], ..Game::new(true, Opponent::named("Mia")) };
        alone.line = vec![alone.line[0].clone(); 3];
        alone.clock = Some(Clock { left: [Duration::from_secs(9), Duration::ZERO], ..Clock::new((3, 0)) });
        alone.run();
        assert!(alone.falls() && alone.won.is_none() && alone.ended.unwrap().starts_with("Your time is up, Sir. A draw"));
        // The other side answers within its time, and another round is played by the same clock.
        order(&json!({"action": "start", "new": true, "white": true, "who": "Mia", "clock": [1, 0]})).unwrap();
        order(&json!({"action": "move", "text": "e4"})).unwrap();
        order(&json!({"action": "start", "new": true})).unwrap();
        assert_eq!(view(|g| (g.who.map(|who| who.name), g.clock.as_ref().map(|clock| clock.minutes))), Some((Some("Mia"), Some(1))));
        order(&json!({"action": "start", "new": true, "who": "Ada"})).unwrap();
        assert_eq!(view(|g| g.clock.is_none()), Some(true));
        (forget(), close(), crate::kit::clear(TOOL));
    }

    #[test]
    fn a_finished_game_is_reviewed_by_voice() {
        let _one = crate::kit::test_lock();
        for_pictures(&["e4", "e5", "Qh5", "Nc6", "Bc4"], true, Some("Clara"));
        OPEN.store(true, Ordering::Release);
        for (said, action) in [
            ("review the game", "review"), ("analyse my game", "review"), ("how did I play", "review"), ("show me my mistakes", "review"), ("wie habe ich gespielt", "review"), ("analysiere die Partie", "review"), ("who is winning", "stands"), ("wer steht besser", "stands"),
            ("what opening is this", "opening"), ("welche Eröffnung ist das", "opening"), ("copy the game", "copy"), ("review the game I copied", "bring"),
        ] {
            let args = routed(said);
            assert_eq!(args["action"], action, "{said}");
            assert!(!crate::intents::beyond_the_question(said, TOOL, &args), "{said}: as a question it would do nothing");
        }
        assert!(order(&json!({"action": "review"})).unwrap_err().contains("isn't over yet"));
        assert!(order(&json!({"action": "opening"})).unwrap().starts_with("King's Pawn Game: Wayward Queen Attack, Sir."));
        assert!(order(&json!({"action": "stands"})).unwrap().ends_with(", Sir."));
        assert_eq!(routed("show the evaluation bar"), json!({"action": "look", "bar": true}));
        order(&json!({"action": "move", "text": "a3"})).unwrap_err();
        for_pictures(&["e4", "e5", "Qh5", "Nc6", "Bc4", "Nf6", "Qxf7#"], true, Some("Clara"));
        let said = order(&json!({"action": "review"})).unwrap();
        assert!(said.starts_with("You played at ") && said.contains(", Clara at ") && said.contains(", with no real mistake, Sir."), "{said}");
        assert!(view(|g| g.review.is_some() && !g.judging) == Some(true));
        (forget(), close());
        // (With the board closed the word "chess" is needed.)
        assert_eq!(routed("review the chess game")["action"], "review");
        assert_eq!(routed("analyse the chess game from my clipboard")["action"], "bring");
        for said in ["review the game", "how did I play", "who is winning", "copy the game"] {
            assert_eq!(command(&crate::intents::normalize_phrase(said)), None, "{said}");
        }
    }

    /// What a sentence comes to on its whole way in, with his name before it.
    fn routed(said: &str) -> Value {
        let (tool, args) = crate::phrasings::route(&crate::wake::canon(&format!("JAI, {said}"))).unwrap_or_default();
        assert_eq!(tool, TOOL, "{said}: {args}");
        args
    }

    #[test]
    fn whom_he_plays_and_how_the_board_looks_is_said() {
        let _one = crate::kit::test_lock();
        (forget(), close());
        for (said, white, who) in [
            ("play chess with me", Value::Null, None),
            ("start a chess game, I'll take black", json!(false), None),
            ("let's play chess, I want to be black", json!(false), None),
            ("I wanna play chess against someone around 800", Value::Null, Some("Nora")),
            ("can we play a game of chess real quick", Value::Null, None),
            ("challenge me to a chess match", Value::Null, None),
            ("let's play a game of chess", Value::Null, None),
            ("lass uns eine Partie Schach spielen", Value::Null, None),
            ("can we play chess", Value::Null, None),
            ("open the chess board", Value::Null, None),
            ("start a new chess game as black on easy", json!(false), Some("Finn")),
            ("play chess on hard", Value::Null, Some("Viktor")),
            ("play chess against Ada", Value::Null, Some("Ada")),
            ("play chess against Victor as black", json!(false), Some("Viktor")),
            ("let's play chess against a 1000", Value::Null, Some("Leo")),
            ("play chess against a 1,400", Value::Null, Some("Otto")),
            ("play chess with me at 2000 Elo", Value::Null, Some("Irina")),
            ("spiel Schach gegen einen 1800er", Value::Null, Some("Viktor")),
            ("play chess against the strongest opponent", Value::Null, Some("J.A.I.")),
            ("I want to play chess against a stronger opponent", Value::Null, Some("Otto")),
            ("Schach gegen einen leichteren Gegner spielen", Value::Null, Some("Leo")),
            ("start a chess game for two players", Value::Null, Some("two")),
            ("play chess for two", Value::Null, Some("two")),
            ("lass uns zu zweit Schach spielen", Value::Null, Some("two")),
        ] {
            let args = routed(said);
            assert_eq!((&args["action"], &args["white"], args["who"].as_str()), (&json!("start"), &white, who), "{said}: {args}");
        }
        for (said, args) in [
            ("make the chess board blue", json!({"action": "look", "board": "Blue"})),
            ("mach das Schachbrett braun", json!({"action": "look", "board": "Brown"})),
            ("use wooden chess pieces", json!({"action": "look", "pieces": "Wood"})),
            ("change the chess pieces to metal", json!({"action": "look", "pieces": "Metal"})),
            ("can you make the chess board green again?", json!({"action": "look", "board": "Green"})),
            ("a dark blue chess board please", json!({"action": "look", "board": "Blue"})),
            ("make the chess board black", json!({"action": "look", "board": "Stark"})),
            ("give me a light blue chess board", json!({"action": "look", "board": "Sky"})),
            ("I'd like a burled wood chess board", json!({"action": "look", "board": "Burled Wood"})),
            ("change the chess board to 8-bit", json!({"action": "look", "board": "8-Bit"})),
            ("use the clean chess pieces", json!({"action": "look", "pieces": "Clean"})),
            ("make the chess pieces move faster", json!({"action": "look", "moves": "Fast"})),
            ("turn the chess animations off", json!({"action": "look", "moves": "None"})),
            ("mach die Schachfiguren langsamer", json!({"action": "look", "moves": "Slow"})),
            ("use dynamic chess animations", json!({"action": "look", "moves": "Dynamic"})),
            ("how strong are you at chess", json!({"action": "elo"})),
            ("what's your chess elo", json!({"action": "elo"})),
            ("turn the chess sounds off", json!({"action": "look", "sounds": false})),
            ("Schachgeräusche an", json!({"action": "look", "sounds": true})),
            ("show the chess evaluation bar", json!({"action": "look", "bar": true})),
            ("hide the chess evaluation bar", json!({"action": "look", "bar": false})),
            ("make the chess board 3D", json!({"action": "look", "deep": true})),
            ("show me the chess board in 3D", json!({"action": "look", "deep": true})),
            ("mach das Schachbrett dreidimensional", json!({"action": "look", "deep": true})),
            ("zeig das Schachbrett in 3D", json!({"action": "look", "deep": true})),
            ("turn off the 3D chess board", json!({"action": "look", "deep": false})),
            ("make the chess board flat", json!({"action": "look", "deep": false})),
            ("mach das Schachbrett wieder flach", json!({"action": "look", "deep": false})),
        ] {
            assert_eq!(routed(said), args, "{said}");
            assert!(!crate::intents::beyond_the_question(said, TOOL, &args), "{said}: as a question it would do nothing");
        }
        for said in [
            "what are the rules of chess", "play chess music", "who invented chess", "play the song one night in bangkok from chess", "open chess.com", "knight to f3", "give me a hint", "new game", "make the board blue", "what's your elo", "play against Ada", "turn the board", "who is the best chess player",
            "make the light blue", "call Mia", "make the chess pieces green", "turn the sound off", "hide the bar", "mute the sound",
        ] {
            assert_eq!(command(&crate::intents::normalize_phrase(said)), None, "{said}");
        }
    }

    #[test]
    fn a_game_is_played_by_voice_and_kept() {
        let _one = crate::kit::test_lock();
        crate::kit::clear(TOOL);
        *game() = None;
        close();
        assert!(order(&json!({"action": "start", "new": true, "white": true, "who": "Mia"})).unwrap().contains("You have white against Mia, about 400"));
        assert!(awaits() && would_answer("pawn to e4") && !would_answer("pawn to e5") && !would_answer("the weather is nice") && !would_answer("Before?"));
        // (Asked for again before the first move, it is the same game, not one with the sides turned round.)
        assert!(order(&json!({"action": "start", "new": false})).unwrap().contains("You have white"));
        // (The words of a move come through every reading before it: "knight" is no "night light".)
        for (said, action) in [
            ("knight to f3", "move"), ("pawn to e4", "move"), ("e4", "move"), ("night f3", "move"), ("Springer auf f3", "move"), ("give me a hint", "hint"), ("I resign", "resign"), ("take my move back", "back"), ("whose move is it", "turn"), ("make it harder", "level"), ("new game", "start"),
            ("play against Ada", "start"), ("play against a 1500", "start"), ("I want to play black", "start"), ("make the board green", "look"), ("turn the board around", "turn_round"), ("what's your Elo", "elo"),
        ] {
            assert_eq!(routed(said)["action"], action, "{said}");
        }
        // (His music goes on as it did beside the board.)
        for said in ["play 1979", "play easy on me", "play best friend", "play Leo", "play black", "play the next song", "turn it up", "make it blue", "faster", "make it slower"] {
            assert_eq!(command(&crate::intents::normalize_phrase(said)), None, "{said}");
        }
        assert!(order(&json!({"action": "move", "text": "pawn to e5"})).unwrap_err().contains("not a legal move"));
        let answer = order(&json!({"action": "move", "text": "pawn to e4"})).unwrap();
        assert_eq!(view(|g| (g.moves.len(), g.his_turn())), Some((2, true)), "{answer}");
        assert!(order(&json!({"action": "level", "who": "harder"})).unwrap().contains("You play Finn now, Sir, about 600."));
        assert!(order(&json!({"action": "elo"})).unwrap().contains("Finn plays at about 600"));
        // (After a restart it goes on where it stood, against the same one.)
        *game() = None;
        assert!(order(&json!({"action": "start", "new": false})).unwrap().contains("goes on"));
        assert_eq!(view(|g| (g.moves.len(), g.who.map(|who| who.name))), Some((2, Some("Finn"))));
        assert!(order(&json!({"action": "back"})).is_ok() && order(&json!({"action": "back"})).is_err());
        assert_eq!(view(|g| g.moves.len()), Some(0));
        assert!(order(&json!({"action": "hint"})).is_ok() && view(|g| g.hint.is_some()) == Some(true));
        assert!(order(&json!({"action": "resign"})).is_ok() && !awaits());
        // (Two at this PC: he moves for neither.)
        assert!(order(&json!({"action": "start", "who": "two"})).unwrap().contains("White begins"));
        for said in ["f3", "e5", "g4"] {
            order(&json!({"action": "move", "text": said})).unwrap();
        }
        assert!(order(&json!({"action": "move", "text": "queen to h4"})).unwrap().contains("Checkmate: Black wins, Sir."));
        assert!(order(&json!({"action": "level", "who": "harder"})).is_err());
        assert!(order(&json!({"action": "start", "who": "Nobody"})).unwrap_err().contains("no opponent called Nobody"));
        // (A game kept by 3.41 had a level.)
        crate::kit::put(TOOL, "game", &json!({"moves": "e2e4 e7e5", "white": true, "level": "hard", "ended": null})).unwrap();
        assert_eq!(Game::kept().map(|g| (g.moves.len(), g.who.map(|who| who.name))), Some((2, Some("J.A.I."))));
        *game() = None;
        close();
        crate::kit::clear(TOOL);
    }
}
