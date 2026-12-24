//! Chess with J.A.I. (tool `chess`, 2026-12-23): "play chess with me", "play chess against a 1200",
//! then "knight to f3", "take the bishop", "castle", or a click on the board (`chess_board` draws
//! it). The game, the moves in Sir's words and his orders are here; the rules and how well each
//! opponent plays are `chess_engine`. He thinks a second or two on one core (a part of that beside
//! a running game) and keeps nothing between his moves; the game itself is kept (kit store
//! `chess`), so it goes on after a restart.

use crate::chess_engine::{square_name, square_of, Kind, Move, Opponent, Position, OPPONENTS};
use crate::chess_look::{own_sets, BOARDS, MOVES, SETS};
use crate::kit::say;
use crate::pattern::Regex;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard};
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

pub fn changed() {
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
    fn new(white: bool, who: Option<&'static Opponent>) -> Self {
        Self { line: vec![Position::start()], moves: Vec::new(), written: Vec::new(), white, who, turned: false, thinking: false, ended: None, hint: None, asked: Vec::new(), at: Instant::now() }
    }

    pub fn now(&self) -> &Position {
        self.line.last().expect("a game has its starting position")
    }

    /// The position after so many moves.
    pub fn after(&self, moves: usize) -> &Position {
        &self.line[moves.min(self.moves.len())]
    }

    /// Whether a move of Sir's is awaited.
    pub fn his_turn(&self) -> bool {
        self.ended.is_none() && !self.thinking && (self.who.is_none() || self.now().white == self.white)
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

    /// Who won, once it is over: White or not; nobody in a draw.
    pub fn won(&self) -> Option<bool> {
        self.ended.as_ref()?;
        let p = self.now();
        match self.end() {
            Some(_) => (p.check() && p.legal().is_empty()).then_some(!p.white),
            // (Given up: by Sir, or between two at this PC by the one to move.)
            None => Some(!self.who.map_or(p.white, |_| self.white)),
        }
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
        game.ended = kept["ended"].as_str().map(str::to_string);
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
            json!({ "moves": moves.join(" "), "white": g.white, "who": g.who.map(|who| who.name), "ended": g.ended })
        })
    });
    changed();
}

/// `who` thinks on a thread of its own: J.A.I. himself about a second and a half, the others only
/// as deep as they look, which is a blink. Beside a running game a part of that, and only when
/// the game leaves the core free.
fn thought(line: &[Position], who: &'static Opponent) -> Option<Move> {
    let (line, gaming) = (line.to_vec(), crate::vram_guard::game_now().is_some());
    let luck = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |t| t.as_nanos() as u64);
    let work = move || {
        if gaming {
            crate::platform::lower_thread_priority();
        }
        who.choose(&line, Duration::from_millis(if gaming { 350 } else { 1_500 }), luck)
    };
    std::thread::Builder::new().name("jai-chess-think".into()).spawn(work).ok()?.join().ok()?
}

/// He thinks and moves; what he says to it. (Blocks for as long as he thinks.)
fn reply() -> String {
    let his = game().as_mut().filter(|g| g.ended.is_none() && !g.thinking && g.now().white != g.white).and_then(|g| {
        let who = g.who?;
        g.thinking = true;
        Some((g.line.clone(), who))
    });
    let Some((line, who)) = his else {
        return view(|g| g.ended.clone()).flatten().unwrap_or_default();
    };
    changed();
    let began = Instant::now();
    let found = thought(&line, who);
    // (Sir's own piece has to have come to rest before the answer is seen.)
    std::thread::sleep(Duration::from_millis(500).saturating_sub(began.elapsed()));
    let said = {
        let mut game = game();
        // (Taken back, given up, or a new game, while he thought.)
        let Some(g) = game.as_mut().filter(|g| g.line == line && g.ended.is_none()) else { return String::new() };
        g.thinking = false;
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

/// A new game against `who`, or between two at this PC. (Blocks while the other side makes the
/// first move, if it has White, and returns it.)
pub fn start(who: Option<&'static Opponent>, white: bool) -> String {
    open(Game::new(white, who));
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
        let Some(g) = game.as_mut().filter(|g| g.line.iter().take(g.moves.len()).any(|p| p.white == g.white || g.who.is_none())) else { return false };
        loop {
            g.moves.pop();
            g.written.pop();
            g.line.pop();
            if g.now().white == g.white || g.who.is_none() {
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
    let m = thought(&line, OPPONENTS.last()?)?;
    if let Some(g) = game().as_mut().filter(|g| g.line == line) {
        g.hint = Some(m);
    }
    changed();
    Some(line.last()?.spoken(m).replace("I castle", "Castle"))
}

pub fn resign() {
    if let Some(g) = game().as_mut().filter(|g| g.ended.is_none()) {
        g.ended = Some(if g.who.is_some() { "You resigned, Sir." } else if g.now().white { "White resigned, Sir." } else { "Black resigned, Sir." }.into());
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
    const ASK: &[&str] = &[
        "play", "start", "begin", "open", "show", "continue", "resume", "new", "another", "game", "match", "round", "board", "of", "a", "an", "the", "our", "my", "let", "lets", "us", "we", "can", "could", "shall", "you", "me", "i", "id", "want", "like", "would", "to", "with", "against", "please", "now",
        "as", "on", "in", "at", "level", "mode", "white", "black", "easy", "normal", "hard", "again", "spiel", "spiele", "spielen", "wir", "ich", "will", "möchte", "eine", "ein", "einen", "partie", "runde", "neue", "neues", "noch", "gegen", "mit", "mich", "mir", "dich", "dir", "uns", "lass", "wollen",
        "öffne", "zeig", "das", "weiter", "weiterspielen", "als", "weiß", "schwarz", "leicht", "mittel", "schwer", "bitte", "jetzt", "auf", "zu", "zweit", "den", "der", "die", "einem", "einer", "meinem", "meiner", "meinen", "mein", "hardest", "strongest", "best", "easiest", "weakest", "opponent",
        "player", "players", "two", "someone", "somebody", "bot", "full", "strength", "your", "elo", "rated", "rating", "friend", "friends", "brother", "sister", "dad", "mom", "gegner", "schwersten", "stärksten", "leichtesten", "schwächsten", "voller", "stärke", "zwei", "spieler", "freund", "freundin",
        "bruder", "schwester", "jemanden", "stronger", "harder", "weaker", "easier", "stärkeren", "schwereren", "schwächeren", "leichteren", "for", "für",
    ];
    // ("A 1,500" has lost its comma on the way here.)
    static THOUSANDS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b([1-3]) (\d{3})\b").expect("a number"));
    let s = &*THOUSANDS.replace_all(s.trim().trim_end_matches(['?', '.', '!']), "$1$2");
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
    let start = |who: Option<&str>| Some(json!({ "action": "start", "new": has(&["new", "another", "neue", "neues", "noch", "again"]), "white": white, "who": who }));
    if about && known {
        // (A lone "chess" is no order, nor is "open chess on …": the words above hold no site.)
        let does = has(&["play", "start", "begin", "open", "show", "continue", "resume", "new", "another", "spiel", "spiele", "spielen", "weiterspielen", "öffne", "zeig", "neue", "again", "game", "match", "round", "partie", "runde"]);
        return if does { start(wants(&words)) } else { None };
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
    if !is_open() {
        return None;
    }
    match s {
        "take that back" | "take it back" | "take my move back" | "take back my move" | "take back my last move" | "undo my move" | "undo my last move" | "nimm den zug zurück" | "nimm meinen zug zurück" | "zug zurück" => return act("back"),
        "give me a hint" | "a hint" | "a hint please" | "hint" | "hint please" | "what should i play" | "what would you play" | "whats my best move" | "what is my best move" | "gib mir einen tipp" | "tipp" | "ein tipp" | "was soll ich ziehen" | "was würdest du ziehen" => return act("hint"),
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
    let args = args.clone();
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
            if game().is_none() {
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
            let (white, old) = view(|g| (g.moves.is_empty() == g.white, g.who)).unwrap_or((true, Opponent::named("Clara")));
            line(&begins(&start(asked.unwrap_or(old), args["white"].as_bool().unwrap_or(white))))
        }
        "look" => {
            let mut look = crate::chess_look::look();
            match [&args["board"], &args["pieces"], &args["moves"]].map(Value::as_str) {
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
            keep();
            line(&reply())
        }
        "back" if take_back() => line("Taken back, Sir. Your move."),
        "back" => Err("There's no move of yours to take back, Sir.".into()),
        "hint" => hint().map(|m| say(format!("{m}."), format!("{m}, Sir."))).ok_or_else(|| "It's not your move, Sir.".into()),
        "resign" => {
            resign();
            line("A good game, Sir.")
        }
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
    *game() = Some(g);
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
        assert_eq!(game.won(), None);
        assert!(game.ended.is_some_and(|end| end.contains("third time")));
    }

    #[test]
    fn who_has_won_is_known() {
        let _one = crate::kit::test_lock();
        let won = |moves: &str, white: bool, who: Option<&str>, gives_up: bool| {
            for_pictures(&moves.split_whitespace().collect::<Vec<_>>(), white, who);
            if gives_up {
                game().as_mut().unwrap().ended = Some("Resigned.".into());
            }
            view(Game::won).unwrap()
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
        ] {
            assert_eq!(routed(said), args, "{said}");
            assert!(!crate::intents::beyond_the_question(said, TOOL, &args), "{said}: as a question it would do nothing");
        }
        for said in [
            "what are the rules of chess", "play chess music", "who invented chess", "play the song one night in bangkok from chess", "open chess.com", "knight to f3", "give me a hint", "new game", "make the board blue", "what's your elo", "play against Ada", "turn the board", "who is the best chess player",
            "make the light blue", "call Mia", "make the chess pieces green",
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
