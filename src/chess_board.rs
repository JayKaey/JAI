//! The chess board (`chess`), as Sir knows it from chess.com: its squares, marks, arrows and the
//! times its pieces take, the players over and under it with their Elo and what they have taken,
//! the moves beside it. A click on a piece shows where it may go; a click there, or dragging it
//! there, plays it. With the right button he marks squares and draws arrows. Beside the board he
//! also chooses whom he plays and how it all looks.

use crate::chess::{self, Clock, Game, CLOCKS};
use crate::chess_engine::{mate_in, Kind, Move, Opponent, Position, OPPONENTS};
use crate::chess_look::{self as look, arrows, Look, Mark, Pieces, Stuff, BOARDS, INKS, MOVES, SETS};
use crate::gui::{far::Seat, DeepBoard, DeepMan};
use crate::chess_openings::Lesson;
use crate::chess_puzzles::{Puzzle, State};
use crate::chess_review::{self as review, Class, Review, CLASSES};
use crate::game_sounds::{self as sounds, Sound};
use crate::holo::{self, a, mix, Face};
use crate::holo_motion::bezier;
use crate::{holo_block, holo_ui};
use eframe::egui::{self, epaint::Vertex, layers::ShapeIdx, pos2, vec2, Align2, Color32, CursorIcon, Id, Key, Mesh, Modifiers, PointerButton, Pos2, Rect, Response, RichText, Sense, Shape, Stroke, Ui, UiBuilder, Vec2, WidgetInfo, WidgetType};
use std::cell::RefCell;
use std::f32::consts::{PI, TAU};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

pub const ID: &str = "chess";
/// How a piece goes: slow, quick, slow. And how a mark of the lively board comes: a little too far.
const EASE: [f32; 4] = [0.42, 0.0, 0.58, 1.0];
const LIVELY: [f32; 4] = [0.34, 1.56, 0.64, 1.0];
/// The column beside the board.
const COLUMN: f32 = 290.0;
/// A player's line, over and under the board.
const PLAYER: f32 = 46.0;
/// The bar beside the board that shows who stands better, and what is free beside it.
const BAR: f32 = 18.0;
/// A square of the last move, and of the piece taken up; it stands on them at a half.
const LAST: Color32 = Color32::from_rgb(255, 255, 51);
/// The two of a move he has made ahead.
const AHEAD: Color32 = Color32::from_rgb(244, 42, 50);

/// The review was asked for by voice: the window turns to it.
static TO_REVIEW: AtomicBool = AtomicBool::new(false);

pub fn show_review() {
    TO_REVIEW.store(true, Ordering::Release);
}

type Squares = [Option<(Kind, bool)>; 64];

/// Draws the board while it is open (each HUD frame; its window draws itself again only when
/// the game changes).
pub fn show(ctx: &egui::Context) {
    if chess::is_open() && crate::gui::own_block(ctx, ID, "Chess", [960.0, 720.0], chess::version(), true, body) {
        chess::close();
    }
}

/// What stands in the column beside the board.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Page {
    #[default]
    Moves,
    Opponents,
    Look,
    Review,
}

/// What Sir does at the board that is no move yet. (The window's own; a game knows nothing of it.)
#[derive(Clone, Default)]
struct Hand {
    /// The page is so low that what stands beside or under the board gets by with a line for each part.
    low: bool,
    /// The piece he has taken up; and whether he had it already when he pressed on it again.
    from: Option<u8>,
    again: bool,
    /// What he pressed on; and in depth how far the man's foot was from there: he is held where he was taken.
    pressed: Option<u8>,
    grip: Vec2,
    /// The pawn that arrives with this move: he is asked what it becomes.
    arrives: Option<Move>,
    marks: Vec<Mark>,
    /// What he is drawing with the right button.
    draws: Option<Mark>,
    /// The move he has made while the other side thinks: played as soon as it is his turn.
    ahead: Option<Move>,
    /// He looks back at the position after so many moves.
    back: Option<usize>,
    /// The game had so many moves when he looked last; and the last of them he dropped there
    /// himself (that piece does not glide).
    seen: usize,
    dropped: Option<usize>,
    /// Where the game he looked at last began: another beginning is another game.
    first: Option<u64>,
    /// The board as it was drawn last; since when which pieces are on their way over it, from
    /// where to where, and which are gone.
    stood: Option<Squares>,
    since: f64,
    go: Vec<(u8, u8)>,
    gone: Vec<(u8, (Kind, bool))>,
    /// The piece he had taken up a moment ago, and since when it is this one.
    had: Option<u8>,
    took: f64,
    /// Since when his king says that it is in check; and since when the game is over.
    blinks: Option<f64>,
    over: Option<f64>,
    page: Page,
    /// Whom and which side he is choosing for the next game: a place in `OPPONENTS` (one past
    /// them: two at this PC; then: a game he has copied), and White, Black or either.
    whom: usize,
    side: Option<bool>,
    clock: Option<(u32, u32)>,
    /// Why the game he copied is not on the board.
    refused: Option<String>,
}

/// The height each page needs beside or under the board: as it is, and with a line for each part.
fn needs(page: Page, g: &Game) -> [f32; 2] {
    match page {
        Page::Moves if g.puzzle.is_some() => [345.0, 192.0],
        Page::Moves if g.lesson.is_some() => [255.0, 180.0],
        Page::Moves => [265.0, 158.0],
        Page::Review => [365.0, 232.0],
        Page::Opponents | Page::Look => [255.0, 210.0],
    }
}

fn body(ui: &mut Ui) {
    let Some(g) = chess::view(Clone::clone) else { return };
    let look = look::look();
    holo_block::set_lamp(ID, if g.thinking { holo_block::Lamp::Busy } else { holo_block::Lamp::Rest });
    let id = Id::new("chess_hand");
    let mut hand: Hand = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    // (A puzzle, or his own game again: nothing glides there from the board before.)
    if hand.first.replace(g.after(0).key()) != Some(g.after(0).key()) {
        (hand.stood, hand.seen, hand.over) = (None, usize::MAX, None);
        if g.a_task() {
            hand.page = Page::Moves;
        }
    }
    if hand.seen != g.moves.len() {
        // (What he drew while he thought about his move goes with it, and with the game; what he
        // draws while the other side thinks stays.)
        if !g.his_turn() || g.moves.is_empty() {
            hand.marks.clear();
        }
        // (A piece he has in his hand as the other side moves stays there.)
        let still = hand.from.filter(|from| g.who.is_some() && g.his_turn() && g.now().board[*from as usize].is_some_and(|(_, white)| white == g.white));
        (hand.seen, hand.from, hand.arrives, hand.back) = (g.moves.len(), still, None, None);
    }
    if g.ended.is_some() || g.moves.is_empty() {
        hand.ahead = None;
    } else if let Some(m) = hand.ahead.take_if(|_| g.his_turn()) {
        chess::play(m);
    }
    if g.runs() {
        chess::look_at_the_clock();
        // (Drawn again as this second ends, or this tenth. egui takes a frame off every wait.)
        let left = g.left(g.now().white).unwrap_or_default();
        let step = if left < SHORT { 100 } else { 1_000 };
        ui.ctx().request_repaint_after(Duration::from_millis(left.as_millis() as u64 % step + 18));
    }
    if TO_REVIEW.swap(false, Ordering::AcqRel) {
        (hand.page, hand.back) = (Page::Review, None);
    } else if hand.page == Page::Review && (g.ended.is_none() || g.review.is_none() && !g.judging) {
        // (A game that is not over, or that nobody looks through.)
        hand.page = Page::Moves;
    }
    if ui.input(|i| i.pointer.any_pressed()) {
        hand.refused = None;
    }
    // (A game he has copied somewhere, brought with Ctrl+V or from the list.)
    if let Some(text) = ui.input(|i| i.events.iter().find_map(|e| if let egui::Event::Paste(text) = e { Some(text.clone()) } else { None })) {
        hand.refused = chess::bring(&text).err();
        if hand.refused.is_none() {
            chess::aside(|| {
                chess::review();
            });
        }
    }
    look_back(ui, &g, &mut hand);

    let whole = ui.available_rect_before_wrap();
    let ppp = ui.ctx().pixels_per_point();
    // (Where there is no room beside the board, a phone, the column stands under it; and so on an iPad held upright.)
    let beside = whole.width() > COLUMN + 260.0 && !crate::gui::far::upright();
    let phone = crate::gui::far::phone();
    if phone && !beside && crate::gui::far::narrow() && hand.page == Page::Opponents {
        // (A page as narrow as a phone's is theirs alone.)
        opponents(ui, &g, &mut hand, &look);
        ui.data_mut(|d| d.insert_temp(id, hand));
        return;
    }
    // (In a puzzle it would tell him too much.)
    let bar = if g.review.is_some() || look.bar && (g.puzzle.is_none() || g.ended.is_some()) { BAR + 6.0 } else { 0.0 };
    // (On the TV the players stand in the column too, and the board is as high as the screen. The look back at a game
    // names them itself, and needs the whole column there.)
    let tv = crate::gui::far::seat() == Seat::Tv;
    let looked = tv && hand.page == Page::Review && g.review.is_some();
    // (A phone's browser with its bars leaves little under a board as wide as the page: the keys there were cut off.)
    let [all, least] = needs(hand.page, &g).map(|need| need + 6.0);
    let short = phone && !beside && crate::gui::far::narrow() && whole.height() < whole.width() - bar + 2.0 * PLAYER + all;
    let line = if tv { 0.0 } else if short { 32.0 } else { PLAYER };
    let keep = match (beside, short) {
        (true, _) => 0.0,
        (_, true) => least,
        _ => (whole.height() - 2.0 * line - 480.0).clamp(0.0, 300.0).max(if phone { all } else { 0.0 }),
    };
    let room = (if beside { whole.width() - COLUMN - 16.0 } else { whole.width() } - bar).min(whole.height() - 2.0 * line - keep);
    // Whole pixels, so that no square is a hair wider than the next.
    let side = ((room * ppp / 8.0).floor() / ppp).max(16.0) * 8.0;
    let aside = if beside { 0.0 } else { (whole.width() - bar - side).max(0.0) / 2.0 };
    let corner = pos2(holo::snap(whole.left() + bar + aside, ppp), holo::snap(whole.top() + line, ppp));
    let squares = Rect::from_min_size(corner, vec2(side, side));
    let (mut over, mut under) = (Rect::from_min_size(squares.min - vec2(0.0, line), vec2(side, line)), Rect::from_min_size(squares.left_bottom(), vec2(side, line)));
    // (Under a board that is narrower than a low page, the keys have the whole of the page.)
    let left = if short { whole.left() } else { under.left() };
    let mut column = if beside { Rect::from_min_max(pos2(squares.right() + 16.0, whole.top()), whole.max) } else { Rect::from_min_max(pos2(left, under.bottom() + 6.0), whole.max) };

    if tv {
        column.max.y = squares.bottom();
        (over, under) = (Rect::from_min_max(column.min, pos2(column.right(), column.top() + PLAYER)), Rect::from_min_max(pos2(column.left(), column.bottom() - PLAYER), column.max));
        if !looked {
            column = column.shrink2(vec2(0.0, PLAYER + 12.0));
        }
    }

    hand.low = phone && column.height() < all - 6.0;
    let shown = hand.back.unwrap_or(g.moves.len());
    let below = g.white != g.turned;
    let small = Pieces::new(ui.ctx(), "small", &look, 32.0 * ppp);
    if !looked {
        player(ui, &g, shown, !below, over, &look, &small);
        player(ui, &g, shown, below, under, &look, &small);
    }
    if bar > 0.0 {
        balance(ui, g.after(shown), Rect::from_min_size(pos2(squares.left() - bar, squares.top()), vec2(BAR, side)), below);
    }
    board(ui, &g, &mut hand, squares, &look);
    ui.allocate_new_ui(UiBuilder::new().max_rect(column), |ui| match hand.page {
        Page::Moves => match (&g.puzzle, &g.lesson) {
            (Some(puzzle), _) => solving(ui, &g, puzzle, &mut hand),
            (_, Some(lesson)) => learning(ui, &g, lesson, &mut hand),
            _ => moves(ui, &g, &mut hand),
        },
        Page::Opponents => opponents(ui, &g, &mut hand, &look),
        Page::Look => looks(ui, &mut hand, look),
        Page::Review => reviewed(ui, &g, &mut hand),
    });
    ui.data_mut(|d| d.insert_temp(id, hand));
}

/// The arrow keys go back and forth through the game, as on chess.com.
fn look_back(ui: &Ui, g: &Game, hand: &mut Hand) {
    if ui.memory(|m| m.focused().is_some()) {
        return;
    }
    let pressed = [Key::ArrowLeft, Key::ArrowRight, Key::ArrowUp, Key::ArrowDown].map(|key| ui.input_mut(|i| i.consume_key(Modifiers::NONE, key)));
    if let Some(way) = pressed.iter().position(|pressed| *pressed) {
        hand.go(g, way);
    }
}

impl Hand {
    /// One back, one on, to the start, to the game as it stands.
    fn go(&mut self, g: &Game, way: usize) {
        let (all, shown) = (g.moves.len(), self.back.unwrap_or(g.moves.len()));
        let to = [shown.saturating_sub(1), shown + 1, 0, all][way];
        (self.back, self.from, self.arrives) = ((to < all).then_some(to), None, None);
    }

    /// A mark drawn once more goes; in another colour it changes.
    fn mark(&mut self, new: Mark) {
        let had = self.marks.iter().position(|m| (m.from, m.to) == (new.from, new.to)).map(|i| self.marks.remove(i));
        if had.is_none_or(|had| had.ink != new.ink) {
            self.marks.push(new);
        }
    }
}

// -------------------------------------------------------------------------------- the board ----

/// Where `square` stands on a board, in squares from its upper left corner, White below or not.
fn stands(square: u8, white: bool) -> Vec2 {
    let (x, y) = (square % 8, square / 8);
    let (x, y) = if white { (x, 7 - y) } else { (7 - x, y) };
    vec2(f32::from(x), f32::from(y))
}

/// Where `square` stands on the board `r`.
fn place(r: Rect, square: u8, white: bool) -> Rect {
    let cell = r.width() / 8.0;
    Rect::from_min_size(r.min + stands(square, white) * cell, vec2(cell, cell))
}

/// How one board became the other: the pieces that went, from where to where, and those that are
/// gone. (Of two that look the same the nearer one went.)
fn between(was: &Squares, now: &Squares) -> (Vec<(u8, u8)>, Vec<(u8, (Kind, bool))>) {
    let moved: Vec<u8> = (0..64).filter(|s| was[*s as usize] != now[*s as usize]).collect();
    let mut ways = Vec::new();
    for (from, to) in moved.iter().flat_map(|from| moved.iter().map(|to| (*from, *to))) {
        let (Some((had, white)), Some((has, whose))) = (was[from as usize], now[to as usize]) else { continue };
        let far = (stands(from, true) - stands(to, true)).length_sq();
        // (A pawn becomes something one step on, and nowhere else.)
        let became = (had == Kind::Pawn) != (has == Kind::Pawn) && far < 3.0;
        if white == whose && (had == has || became) {
            ways.push((had != has, far, from, to));
        }
    }
    ways.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let mut go: Vec<(u8, u8)> = Vec::new();
    for (.., from, to) in ways {
        if go.iter().all(|(left, there)| *left != from && *there != to) {
            go.push((from, to));
        }
    }
    let gone = moved.into_iter().filter(|s| go.iter().all(|(from, _)| from != s)).filter_map(|s| Some((s, was[s as usize]?))).collect();
    (go, gone)
}

/// `r` made larger or smaller about `foot`, a point in it.
fn grown(r: Rect, by: f32, foot: Vec2) -> Rect {
    let foot = r.min + r.size() * foot;
    Rect::from_min_max(foot + (r.min - foot) * by, foot + (r.max - foot) * by)
}

fn board(ui: &mut Ui, g: &Game, hand: &mut Hand, r: Rect, look: &Look) {
    let t = holo::theme();
    let touch = ui.allocate_rect(r, Sense::click_and_drag());
    touch.widget_info(|| WidgetInfo::labeled(WidgetType::Other, true, "Chess board"));
    let p = ui.painter_at(r);
    let (cell, ppp, below) = (r.width() / 8.0, ui.ctx().pixels_per_point(), g.white != g.turned);
    // (In depth everything is reckoned on the flat board all the same, and `laid` as it is seen.)
    let deep = look.deep.then(|| DeepBoard::new(r));
    let at = |s: u8| place(r, s, below);
    let square = |pos: Pos2| (0..64u8).find(|s| at(*s).contains(pos));
    let shown = hand.back.unwrap_or(g.moves.len());
    let (now, last) = (g.after(shown), shown.checked_sub(1).map(|i| g.moves[i]));
    // (While the other side thinks he may make his next move already.)
    let early = g.thinking && g.ended.is_none() && g.who.is_some();
    let legal = match hand.back {
        None if early => now.ahead(g.white),
        None if g.his_turn() => now.legal(),
        _ => Vec::new(),
    };
    let mine = |s: u8| !legal.is_empty() && now.board[s as usize].is_some_and(|(_, white)| white == if early { g.white } else { now.white });
    let taken_up = hand.from;
    let under = |pos: Option<Pos2>| {
        let (pos, Some(deep)) = (pos?, &deep) else { return square(pos?) };
        let ground = square(deep.flat(pos));
        // (A man is taken by his head as well, but where the one taken up may go is meant before that.)
        if ground.is_some_and(|s| legal.iter().any(|m| Some(m.from) == taken_up && m.to == s)) {
            return ground;
        }
        let seen = (0..64u8).filter(|s| now.board[*s as usize].is_some_and(|(kind, _)| deep.hides(at(*s).center(), kind, pos)));
        seen.max_by(|a, b| at(*a).top().total_cmp(&at(*b).top())).or(ground)
    };
    let (time, lively) = (ui.input(|i| i.time), look.moves == "Dynamic");

    // The right button: a square marked, or an arrow from one to another.
    let (pressed, released, keys, pointer) = ui.input(|i| (i.pointer.button_pressed(PointerButton::Secondary), i.pointer.button_released(PointerButton::Secondary), i.modifiers, i.pointer.latest_pos()));
    if pressed && touch.contains_pointer() {
        hand.draws = under(pointer).map(|s| Mark { from: s, to: s, ink: 0 });
        (hand.from, hand.arrives, hand.ahead) = (None, None, None);
    }
    if let Some(mut mark) = hand.draws.take() {
        mark.to = under(pointer).unwrap_or(mark.to);
        // (Orange for an arrow and red for a square, unless a key says otherwise.)
        let square = mark.from == mark.to;
        mark.ink = if keys.shift { 1 } else if keys.alt { 3 } else if keys.command != square { 2 } else { 0 };
        if released {
            hand.mark(mark);
        } else {
            hand.draws = Some(mark);
        }
    }

    // The left one takes a piece up as it goes down; what happens as it is let go depends on where.
    let dropped = touch.drag_stopped_by(PointerButton::Primary);
    let (down, held, origin) = ui.input(|i| (i.pointer.button_pressed(PointerButton::Primary), i.pointer.primary_down(), i.pointer.press_origin()));
    if down && touch.contains_pointer() {
        hand.marks.clear();
        hand.ahead = None;
        let own = under(origin).filter(|s| hand.arrives.is_none() && mine(*s));
        (hand.again, hand.from, hand.pressed) = (own.is_some() && own == hand.from, own.or(hand.from), under(origin));
        hand.grip = deep.as_ref().zip(own.zip(origin)).map_or(Vec2::ZERO, |(deep, (s, pos))| deep.seen(at(s).center(), 0.0).0 - pos);
    }
    let grip = hand.grip;
    let flat = |pos: Pos2| deep.as_ref().map_or(pos, |deep| deep.flat(pos + grip));
    let choice = |m: Move| {
        let by = deep.as_ref().map_or(Vec2::ZERO, |deep| deep.seen(at(m.to).center(), 0.0).0 - at(m.to).center());
        becomes(r, m, &legal, below).into_iter().map(|(tile, m)| (tile.translate(by), m)).collect::<Vec<_>>()
    };
    let mut landed = None;
    let there = if dropped { touch.interact_pointer_pos().and_then(|pos| square(flat(pos))) } else { hand.pressed };
    if let Some(there) = there.or(hand.arrives.map(|m| m.to)).filter(|_| touch.clicked() || dropped) {
        let from = hand.from.filter(|from| mine(*from));
        // (A pawn that arrives has four ways to.)
        let ways: Vec<Move> = legal.iter().filter(|m| Some(m.from) == from && m.to == there).copied().collect();
        if let Some(asked) = hand.arrives.take() {
            if let Some((_, m)) = choice(asked).into_iter().find(|(tile, _)| touch.interact_pointer_pos().is_some_and(|pos| tile.contains(pos))) {
                chess::play(m);
            }
            hand.from = None;
        } else if early && !ways.is_empty() {
            (hand.ahead, hand.from) = (ways.first().copied(), None);
        } else if let [m] = ways[..] {
            hand.dropped = dropped.then_some(shown + 1);
            hand.from = None;
            landed = dropped.then(|| (m.from, at(m.to).center()));
            chess::play(m);
        } else if let Some(m) = ways.first() {
            (hand.arrives, hand.took) = (Some(*m), time);
        } else {
            // (It would be one but for his king: the king says so.)
            if !early && from.is_some_and(|from| now.exposes(from, there)) {
                hand.blinks = Some(time);
                if look.sounds {
                    sounds::play(Sound::Wrong);
                }
            }
            // (Let go where it stood it stays taken up, until it is clicked once more.)
            hand.from = from.filter(|from| *from == there && (dropped || !hand.again));
        }
        ui.ctx().request_repaint();
    }
    let from = hand.from.filter(|from| mine(*from));
    if from != hand.had {
        (hand.had, hand.took) = (from, time);
    }
    let took = (time - hand.took) as f32;
    // (What he has just let go is already where it goes, though this frame still draws the old board.)
    let dragged = from.filter(|_| held && touch.is_pointer_button_down_on() && hand.pressed == from).zip(pointer.map(flat)).or(landed);
    let over = under(pointer).filter(|_| touch.hovered() && hand.arrives.is_none());
    crate::room_camera::takes_hold(&touch, over.is_some_and(mine), 0.0);
    if let Some(over) = over {
        let goes = legal.iter().any(|m| Some(m.from) == from && m.to == over);
        match (dragged, mine(over), goes) {
            (Some(_), ..) => ui.ctx().set_cursor_icon(CursorIcon::Grabbing),
            (_, true, _) => ui.ctx().set_cursor_icon(CursorIcon::Grab),
            (.., true) => ui.ctx().set_cursor_icon(CursorIcon::PointingHand),
            _ => {}
        }
    }

    // A game that ends before his eyes ends with its signs (one that was over long ago has them).
    hand.over = g.ended.as_ref().map(|_| hand.over.unwrap_or(if hand.stood.is_some() { time } else { f64::NEG_INFINITY }));
    // The pieces that stand elsewhere than on the board he saw last are on their way.
    if hand.stood != Some(now.board) {
        let (mut go, mut gone) = hand.stood.replace(now.board).map_or_else(Default::default, |was| between(&was, &now.board));
        let dropped = hand.dropped.take() == Some(shown);
        if look.sounds && !go.is_empty() {
            sounds::play(match last {
                _ if g.ended.is_some() && shown == g.moves.len() => Sound::Ends,
                _ if now.check() => Sound::Check,
                Some(m) if m.becomes.is_some() => Sound::Becomes,
                _ if !gone.is_empty() => Sound::Takes,
                _ if go.len() == 2 => Sound::Castles,
                _ => Sound::Moves,
            });
        }
        go.retain(|(_, to)| !dropped || last.is_none_or(|m| m.to != *to));
        gone.retain(|_| lively || !dropped && look.takes() > 0.0);
        (hand.go, hand.gone, hand.since) = (go, gone, time);
    }
    let (age, takes) = ((time - hand.since) as f32, look.takes());
    let far = if age < takes { bezier(age / takes, EASE) } else { 1.0 };

    // The squares: the last move and the piece taken up, a king that is in check, and Sir's marks.
    let (paint, glass) = (look.board(), look.glass());
    match &deep {
        None => look.paint_squares(&p, r, 8, "board"),
        Some(deep) => deep.board(&p, paint, look.stuff == Stuff::Wood, look.names.then_some(below)),
    }
    let lies = p.add(Shape::Noop);
    // (In a review the last move wears the colour of what it was.)
    let was = g.review.as_ref().zip(shown.checked_sub(1)).map(|(review, i)| &review.moves[i]);
    let light = was.map_or(LAST, |was| was.class.colour());
    let mut lights = Mesh::default();
    for s in 0..64u8 {
        let since = if from == Some(s) { took } else { age };
        if from != Some(s) && !(look.last && last.is_some_and(|m| m.from == s || m.to == s)) {
            continue;
        }
        if glass {
            holo::corner_ticks(&p, at(s).shrink(3.0), cell * 0.18, if from == Some(s) || last.is_some_and(|m| m.to == s) { t.accent() } else { a(t.accent(), 0.5) });
        } else if lively && since < 0.2 && deep.is_none() {
            p.with_clip_rect(at(s)).circle_filled(at(s).center(), cell / 2.0 * egui::lerp(0.4..=1.4142, crate::holo_motion::ease_out_cubic(since / 0.2)), a(light, 0.5));
        } else {
            lights.add_colored_rect(at(s), a(if from == Some(s) { LAST } else { light }, 0.5));
        }
    }
    let alarm = hand.blinks.map(|at| (time - at) as f32).filter(|age| *age < 1.5);
    hand.blinks = hand.blinks.filter(|_| alarm.is_some());
    if let Some(age) = alarm {
        let red = if lively { 0.4 + 0.15 * (age / 0.5 * TAU).cos() } else if age % 0.5 < 0.25 { 0.5 } else { 0.0 };
        lights.add_colored_rect(at(now.king()), a(Color32::RED, red));
    }
    // (In a puzzle his first advice is a square: the piece that goes.)
    let piece = g.hint.filter(|m| m.from == m.to).map(|m| Mark { from: m.from, to: m.to, ink: 1 });
    for mark in hand.marks.iter().chain(&hand.draws).chain(&piece).filter(|m| m.from == m.to) {
        lights.add_colored_rect(at(mark.from), a(INKS[mark.ink][1], 0.8));
    }
    for s in hand.ahead.iter().flat_map(|m| [m.from, m.to]) {
        lights.add_colored_rect(at(s), a(AHEAD, 0.6));
    }
    p.add(Shape::mesh(lights));
    if look.names && deep.is_none() {
        let size = (cell * 0.224).max(9.0);
        for i in 0..8u8 {
            let (rank, file) = if below { (i * 8, i) } else { (i * 8 + 7, 56 + i) };
            let colour = |s: u8| if glass { t.muted() } else { paint[usize::from((s / 8 + s % 8) % 2 == 1)] };
            holo::text(&p, at(rank).min + vec2(cell * 0.06, cell * 0.03), Align2::LEFT_TOP, Face::Strong, &(i + 1).to_string(), size, colour(rank));
            holo::text(&p, at(file).max - vec2(cell * 0.06, cell * 0.02), Align2::RIGHT_BOTTOM, Face::Strong, &char::from(b'a' + i).to_string(), size, colour(file));
        }
    }

    // The pieces: first those that are taken, which fade as the other comes near. (Lively: they burst.)
    let pieces = Pieces::new(ui.ctx(), "board", look, cell * ppp);
    let men = RefCell::new(Vec::new());
    // (`r`: where he stands on the flat board, larger when he is held up.)
    let put = |r: Rect, kind: Kind, white: bool, alpha: f32, angle: f32, lift: f32| match &deep {
        None => pieces.put(&p, r, kind, white, alpha, angle),
        Some(_) => men.borrow_mut().push(DeepMan { kind, white, at: r.center(), lift: lift + (r.width() / cell - 1.0).max(0.0), tip: angle, seen: alpha }),
    };
    for (s, (kind, white)) in &hand.gone {
        let burst = bezier((age / 0.4).min(1.0), EASE);
        let (by, alpha) = if lively { (1.0 + burst, 1.0 - burst) } else { (1.0, (4.0 * (1.0 - age / takes)).clamp(0.0, 1.0)) };
        if alpha > 0.0 {
            put(grown(at(*s), by, if deep.is_some() { vec2(0.5, 0.5) } else { vec2(0.5, 0.9) }), *kind, *white, alpha, 0.0, 0.0);
        }
    }
    let on_its_way = |s: u8| hand.go.iter().find(|(_, to)| *to == s);
    for s in (0..64u8).filter(|s| far >= 1.0 || on_its_way(*s).is_none()) {
        // (One in his hand is drawn there, and a pawn that arrives stands under its choice.)
        let away = dragged.map(|(from, _)| from) == Some(s) || hand.arrives.is_some_and(|m| m.from == s);
        let Some((kind, white)) = now.board[s as usize].filter(|_| !away) else { continue };
        let (mut by, mut angle) = (1.0, 0.0);
        if let Some(age) = alarm.filter(|_| lively && s == now.king()) {
            by += 0.1 * (age / 0.05).min((1.3 - age) / 0.25).clamp(0.0, 1.0);
            angle = if age < 1.05 { 4f32.to_radians() * (age / 0.2 * TAU).sin() } else { 0.0 };
        }
        if lively && last.is_some_and(|m| m.becomes.is_some() && m.to == s) && on_its_way(s).is_some() {
            by += 0.35 * ((age - takes) / 0.2 * PI).clamp(0.0, PI).sin();
        }
        put(grown(at(s), by, vec2(0.5, 0.5)), kind, white, 1.0, angle, 0.0);
    }
    // (Over those they pass. In depth a hand lifts them, a knight over the others' heads.)
    for (from, to) in hand.go.iter().filter(|_| far < 1.0) {
        if let Some((kind, white)) = now.board[*to as usize] {
            put(at(*from).translate((at(*to).min - at(*from).min) * far), kind, white, 1.0, 0.0, if kind == Kind::Knight { 1.1 } else { 0.35 } * (PI * far).sin());
        }
    }
    if let Some(from) = from.filter(|_| look.ways && hand.arrives.is_none()) {
        let shade = if glass { a(t.ink(), 0.34) } else { a(Color32::BLACK, 0.14) };
        let by = if lively { bezier((took / 0.15).min(1.0), LIVELY) } else { 1.0 };
        for to in legal.iter().filter(|m| m.from == from).map(|m| m.to) {
            // (What stands there may be taken: a ring about it.)
            if now.board[to as usize].is_some() {
                p.circle_stroke(at(to).center(), cell * 0.465 * (0.4 + 0.6 * by), Stroke::new(cell * 0.07, shade));
            } else {
                p.circle_filled(at(to).center(), cell * 0.164 * by, shade);
            }
        }
    }

    if let Some(deep) = &deep {
        laid(&p, deep, lies);
        deep.men(&p, men.take());
    }
    let lies = p.add(Shape::Noop);

    // (Green: his advice, and in a review the move that would have been better.)
    let better = was.and_then(|was| was.better).filter(|_| hand.page == Page::Review);
    let advice = g.hint.filter(|_| hand.back.is_none()).or(better).map(|m| Mark { from: m.from, to: m.to, ink: 1 });
    let marks: Vec<Mark> = hand.marks.iter().copied().chain(hand.draws).chain(advice).collect();
    arrows(&p, r, &marks, r.width() * ppp, |s| stands(s, below) + vec2(0.5, 0.5));
    if let Some(deep) = &deep {
        laid(&p, deep, lies);
    }
    // (Where the signs on a square stand.)
    let spot = |s: u8| deep.as_ref().map_or(at(s), |deep| deep.beside(at(s).center()));
    if let (Some(was), Some(m), true) = (was, last, far >= 1.0) {
        let size = cell * 0.2;
        badge(&p, corner_of(spot(m.to), r, size), size, was.class);
    }
    let verdict = g.puzzle.as_ref().and_then(|puzzle| puzzle.sign).or(g.lesson.as_ref().and_then(|lesson| lesson.sign));
    if let Some((s, right)) = verdict.filter(|_| hand.back.is_none()) {
        let size = cell * 0.2;
        badge(&p, corner_of(spot(s), r, size), size, if right { Class::Good } else { Class::Blunder });
    }

    if let Some(((kind, white), pos)) = dragged.and_then(|(from, pos)| Some((now.board[from as usize]?, pos))) {
        let lies = p.add(Shape::Noop);
        if let Some(over) = square(pos).filter(|_| held) {
            p.rect_stroke(at(over).shrink(cell * 0.025), 0.0, Stroke::new(cell * 0.05, a(Color32::WHITE, 0.65)));
        }
        if let Some(deep) = &deep {
            laid(&p, deep, lies);
        }
        put(Rect::from_center_size(pos, vec2(cell, cell)), kind, white, 1.0, 0.0, if held { 0.3 } else { 0.0 });
        if let Some(deep) = &deep {
            deep.men(&p, men.take());
        }
    }

    // A pawn arrives: from its square on the four pieces it may become, and a strip that closes them.
    let tiles = hand.arrives.map_or_else(Vec::new, choice);
    if let [(first, _), .., (end, _)] = tiles[..] {
        let way = (end.center().y - first.center().y).signum();
        let open = |tile: Rect| {
            let by = if lively { bezier(((took - 0.16) / 0.333).clamp(0.0, 1.0), LIVELY) } else { 1.0 };
            let foot = pos2(first.center().x, first.center().y - way * cell / 2.0);
            Rect::from_min_max(foot + (tile.min - foot) * by, foot + (tile.max - foot) * by)
        };
        let strip = Rect::from_center_size(end.center() + vec2(0.0, way * cell * 0.75), vec2(cell, cell / 2.0));
        let [paper, grey, ink] = if glass { [mix(t.void(), t.ink(), 0.12), mix(t.void(), t.ink(), 0.2), t.ink()] } else { [Color32::WHITE, Color32::from_gray(241), Color32::from_gray(139)] };
        p.add(egui::Shadow { offset: vec2(3.0, 3.0), blur: 10.0, spread: 0.0, color: a(Color32::BLACK, 0.65) }.as_shape(open(first.union(strip)), 3.0));
        p.rect_filled(open(first.union(strip)), 0.0, paper);
        p.rect_filled(open(strip), 0.0, grey);
        let (c, arm) = (open(strip).center(), open(strip).height() * 0.15);
        for way in [vec2(arm, arm), vec2(arm, -arm)] {
            p.line_segment([c - way, c + way], Stroke::new(cell * 0.03, ink));
        }
        for (tile, m) in tiles {
            let over = pointer.is_some_and(|pos| tile.contains(pos));
            if over {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            let by = 1.0 + 0.15 * ui.ctx().animate_bool_with_time(touch.id.with(("becomes", m.becomes.map(|k| k as usize))), over && lively, 0.15);
            pieces.put(&p, grown(open(tile), by, vec2(0.5, 0.5)), m.becomes.unwrap_or(Kind::Queen), now.white, 1.0, 0.0);
        }
    }

    // It is over: a sign on each king, and paper for Sir when he has won.
    // (A game from elsewhere may have stopped anywhere; and in a review his kings stay bare.)
    let over = hand.over.filter(|_| hand.back.is_none() && was.is_none() && !g.a_task() && (g.names.is_none() || g.won.is_some())).map(|at| (time - at) as f32 - takes);
    if let Some(age) = over {
        let (won, mate) = (g.won, now.check() && now.legal().is_empty());
        for s in (0..64u8).filter(|s| now.board[*s as usize].is_some_and(|(kind, _)| kind == Kind::King)) {
            sign(&p, r, spot(s), won.map(|won| now.board[s as usize] == Some((Kind::King, won))), mate, (age / 0.15).clamp(0.0, 1.0));
        }
        if g.who.is_some() && won == Some(g.white) {
            paper(&p, r, age);
        }
    }
    if age < takes.max(if lively { 0.6 } else { 0.0 }) || lively && took < 0.6 || alarm.is_some() || over.is_some_and(|age| age < PAPER) {
        ui.ctx().request_repaint();
    }
}

/// What was drawn flat since `from` lies on the board as it is seen in depth.
fn laid(p: &egui::Painter, deep: &DeepBoard, from: ShapeIdx) {
    /// Each corner where it is seen; what is large in parts, or a picture on it would bend.
    fn lay(deep: &DeepBoard, [a, b, c]: [Vertex; 3], most: f32, to: &mut Mesh) {
        let half = |a: &Vertex, b: &Vertex| Vertex { pos: a.pos.lerp(b.pos, 0.5), uv: a.uv.lerp(b.uv, 0.5), color: a.color };
        if [(a, b), (b, c), (c, a)].iter().any(|(a, b)| a.pos.distance(b.pos) > most) && a.color == b.color && b.color == c.color {
            let (ab, bc, ca) = (half(&a, &b), half(&b, &c), half(&c, &a));
            return [[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]].into_iter().for_each(|part| lay(deep, part, most, to));
        }
        let first = to.vertices.len() as u32;
        to.vertices.extend([a, b, c].map(|v| Vertex { pos: deep.seen(v.pos, 0.0).0, ..v }));
        to.indices.extend([first, first + 1, first + 2]);
    }
    let (ctx, to) = (p.ctx(), p.add(Shape::Noop));
    let (ppp, options, font) = (ctx.pixels_per_point(), ctx.tessellation_options(|o| *o), ctx.fonts(|f| f.font_image_size()));
    let most = p.clip_rect().width() / 12.0;
    ctx.graphics_mut(|all| {
        let list = all.entry(p.layer_id());
        for i in from.0..to.0 {
            list.mutate_shape(ShapeIdx(i), |shape| {
                let mut flat = Mesh::default();
                egui::epaint::Tessellator::new(ppp, options, font, Vec::new()).tessellate_shape(std::mem::replace(&mut shape.shape, Shape::Noop), &mut flat);
                let mut mesh = Mesh::with_texture(flat.texture_id);
                for three in flat.indices.chunks_exact(3) {
                    lay(deep, [three[0], three[1], three[2]].map(|i| flat.vertices[i as usize]), most, &mut mesh);
                }
                shape.shape = Shape::mesh(mesh);
            });
        }
    });
}

/// The sign on a king as the game is over: a crown for the one who won; "#" for mate or a white
/// flag for the one who lost; "½" for a draw.
fn sign(p: &egui::Painter, r: Rect, king: Rect, won: Option<bool>, mate: bool, alpha: f32) {
    let size = king.width() * 0.2;
    let c = corner_of(king, r, size);
    let ground = match won {
        Some(true) => INKS[1][0],
        Some(false) => INKS[2][0],
        None => Color32::from_gray(139),
    };
    let white = a(Color32::WHITE, alpha);
    let shape = |points: &[(f32, f32)]| {
        p.add(Shape::convex_polygon(points.iter().map(|(x, y)| c + vec2(*x, *y) * size).collect(), white, Stroke::NONE));
    };
    p.circle_filled(c, size, a(ground, alpha));
    match (won, mate) {
        (Some(true), _) => {
            shape(&[(-0.5, -0.3), (-0.02, 0.3), (-0.42, 0.3)]);
            shape(&[(0.0, -0.5), (0.3, 0.3), (-0.3, 0.3)]);
            shape(&[(0.5, -0.3), (0.42, 0.3), (0.02, 0.3)]);
            shape(&[(-0.42, 0.36), (0.42, 0.36), (0.42, 0.5), (-0.42, 0.5)]);
        }
        (Some(false), false) => {
            shape(&[(-0.38, -0.5), (-0.24, -0.5), (-0.24, 0.55), (-0.38, 0.55)]);
            shape(&[(-0.24, -0.5), (0.45, -0.22), (-0.24, 0.08)]);
        }
        _ => {
            holo::text(p, c, Align2::CENTER_CENTER, Face::Strong, if won.is_some() { "#" } else { "½" }, size * 1.35, white);
        }
    }
}

/// Where a sign of this size stands on a square: over its upper right corner, whole on the board.
fn corner_of(square: Rect, board: Rect, size: f32) -> Pos2 {
    (square.min + square.size() * vec2(0.94, 0.06)).clamp(board.min + vec2(size, size), board.max - vec2(size, size))
}

/// The sign of what a move was: "!!", a star, "??" …
fn badge(p: &egui::Painter, c: Pos2, size: f32, class: Class) {
    let (_, _, sign, ground) = CLASSES[class as usize];
    p.circle_filled(c, size, ground);
    let at = |(x, y): (f32, f32)| c + vec2(x, y) * size;
    let shape = |points: &[(f32, f32)]| {
        p.add(Shape::convex_polygon(points.iter().copied().map(at).collect(), Color32::WHITE, Stroke::NONE));
    };
    let line = |points: &[(f32, f32)]| {
        p.add(Shape::line(points.iter().copied().map(at).collect(), Stroke::new(size * 0.24, Color32::WHITE)));
    };
    match class {
        Class::Best => {
            let point = |i: usize| c + Vec2::angled(i as f32 * PI / 5.0 - PI / 2.0) * size * if i % 2 == 0 { 0.68 } else { 0.3 };
            let mut star = Mesh::default();
            star.colored_vertex(c, Color32::WHITE);
            (0..10).for_each(|i| star.colored_vertex(point(i), Color32::WHITE));
            (0..10).for_each(|i| star.add_triangle(0, 1 + i, 1 + (i + 1) % 10));
            p.add(Shape::mesh(star));
        }
        // (A thumb up.)
        Class::Excellent => {
            shape(&[(-0.58, -0.08), (-0.3, -0.08), (-0.3, 0.5), (-0.58, 0.5)]);
            shape(&[(-0.2, -0.08), (0.1, -0.62), (0.28, -0.56), (0.26, -0.14), (0.56, -0.12), (0.46, 0.5), (-0.2, 0.5)]);
        }
        Class::Good => line(&[(-0.42, 0.04), (-0.12, 0.34), (0.44, -0.32)]),
        Class::Miss => {
            line(&[(-0.34, -0.34), (0.34, 0.34)]);
            line(&[(-0.34, 0.34), (0.34, -0.34)]);
        }
        Class::Book => {
            shape(&[(-0.06, -0.28), (-0.06, 0.46), (-0.58, 0.34), (-0.58, -0.4)]);
            shape(&[(0.06, -0.28), (0.58, -0.4), (0.58, 0.34), (0.06, 0.46)]);
        }
        _ => {
            holo::text(p, c, Align2::CENTER_CENTER, Face::Strong, sign, size * 1.45, Color32::WHITE);
        }
    }
}

/// Who stands better, as a bar beside the board: White's share of it is White's chances, from
/// White's side on, and by the one who is ahead stands by how much.
fn balance(ui: &Ui, now: &Position, r: Rect, below: bool) {
    let (t, p, id) = (holo::theme(), ui.painter(), Id::new("chess_balance"));
    // (Until this position is judged it stands as it stood.)
    let known = review::worth(now);
    let worth = known.unwrap_or_else(|| ui.data(|d| d.get_temp(id)).unwrap_or(0));
    ui.data_mut(|d| d.insert_temp(id, worth));
    let chances = review::chances(worth);
    let share = ui.ctx().animate_value_with_time(id.with("share"), if mate_in(worth).is_some() { chances } else { chances.clamp(0.03, 0.97) }, 0.35);
    let (light, dark) = (t.ink(), mix(t.void(), t.ink(), 0.2));
    let split = if below { r.bottom() - r.height() * share } else { r.top() + r.height() * share };
    let whites = if below { Rect::from_min_max(pos2(r.left(), split), r.max) } else { Rect::from_min_max(r.min, pos2(r.right(), split)) };
    p.rect_filled(r, 0.0, dark);
    p.rect_filled(whites, 0.0, light);
    holo::rule(p, pos2(r.left(), r.center().y), pos2(r.right(), r.center().y), a(t.accent(), 0.8));
    let ahead = worth >= 0;
    let (at, anchor) = if ahead == below { (r.center_bottom() - vec2(0.0, 3.0), Align2::CENTER_BOTTOM) } else { (r.center_top() + vec2(0.0, 3.0), Align2::CENTER_TOP) };
    holo::text(p, at, anchor, Face::Strong, &review::figure(worth), 9.0, if ahead { t.void() } else { t.ink() });
}

/// From here on a clock counts tenths, and in red.
const SHORT: Duration = Duration::from_secs(20);

/// So many seconds paper falls over the board as Sir wins.
const PAPER: f32 = 3.0;

fn paper(p: &egui::Painter, r: Rect, age: f32) {
    let mut all = Mesh::default();
    for i in 1..=140 {
        // (Four numbers of its own for each piece, the same every time.)
        let [x, wait, fast, turn] = [12.9898, 78.233, 37.719, 94.673].map(|k: f32| ((i as f32 * k).sin() * 43_758.547).rem_euclid(1.0));
        let t = (age - wait * 0.8).max(0.0);
        let fallen = t * (0.35 + 0.4 * fast) + 0.15 * t * t;
        if t > 0.0 && fallen < 1.05 {
            let c = r.min + r.size() * vec2(x + 0.02 * (t * 5.0 + turn * TAU).sin(), fallen - 0.03);
            let mut piece = Mesh::default();
            piece.add_colored_rect(Rect::from_center_size(c, r.width() * vec2(0.016, 0.01 * (t * (4.0 + 6.0 * turn)).cos().abs().max(0.15))), INKS[i % INKS.len()][0]);
            piece.rotate(egui::emath::Rot2::from_angle(t * 4.0 + turn * TAU), c);
            all.append(piece);
        }
    }
    p.add(Shape::mesh(all));
}

/// The four pieces a pawn may become as it arrives by `m`, from its square towards the middle.
/// (`legal` has them in chess.com's order.)
fn becomes(r: Rect, m: Move, legal: &[Move], below: bool) -> Vec<(Rect, Move)> {
    let first = place(r, m.to, below);
    let way = if first.center().y < r.center().y { 1.0 } else { -1.0 };
    legal.iter().filter(|o| (o.from, o.to) == (m.from, m.to)).enumerate().map(|(i, o)| (first.translate(vec2(0.0, way * i as f32 * first.height())), *o)).collect()
}

/// What each side has taken in the first `moves` moves: White, then Black, the cheapest first; and
/// by how much White's pieces are worth more then, in pawns.
fn taken(g: &Game, moves: usize) -> ([Vec<Kind>; 2], i32) {
    const WORTH: [i32; 6] = [1, 3, 3, 5, 9, 0];
    let mut took = [Vec::new(), Vec::new()];
    for (i, m) in g.moves[..moves].iter().enumerate() {
        let before = g.after(i);
        took[usize::from(!before.white)].extend(before.taken(*m));
    }
    took.iter_mut().for_each(|kinds| kinds.sort_by_key(|kind| *kind as usize));
    (took, g.after(moves).board.iter().flatten().map(|(kind, white)| WORTH[*kind as usize] * if *white { 1 } else { -1 }).sum())
}

/// An opponent's picture: the stronger, the higher the piece.
fn stands_for(who: &Opponent) -> Kind {
    match who.elo {
        ..700 => Kind::Pawn,
        700..1100 => Kind::Knight,
        1100..1500 => Kind::Bishop,
        1500..1900 => Kind::Rook,
        1900..2200 => Kind::Queen,
        _ => Kind::King,
    }
}

/// Who has `white` or not, over or under the board: the name, the Elo, and what is taken.
fn player(ui: &Ui, g: &Game, shown: usize, white: bool, r: Rect, look: &Look, pieces: &Pieces) {
    let (t, p) = (holo::theme(), ui.painter());
    let now = g.after(shown);
    let (name, elo) = g.player(white);
    let kind = g.who.filter(|_| elo.is_some()).map_or(Kind::King, stands_for);
    // (On a low page all of it stands in one line.)
    let low = r.height() < 40.0;
    let tile = Rect::from_center_size(pos2(r.left() + if low { 14.0 } else { 18.0 }, r.center().y), Vec2::splat(if low { 24.0 } else { 34.0 }));
    p.rect_filled(tile, 0.0, look.board()[usize::from(white)]);
    pieces.paint(p, tile.shrink(1.0), kind, white);
    // (The one to move stands in light.)
    if g.ended.is_none() && now.white == white {
        holo::outline(p, &holo::plate(tile.expand(2.0), [0.0; 4]), t.accent());
    }
    let left = tile.right() + 10.0;
    let written = holo::text(p, pos2(left, if low { r.center().y - 9.0 } else { r.top() + 5.0 }), Align2::LEFT_TOP, Face::Strong, name, 15.0, t.ink());
    let mut end = written.right();
    if let Some(elo) = elo {
        let elo = holo::text(p, pos2(written.right() + 8.0, written.bottom() + 2.5), Align2::LEFT_BOTTOM, Face::Figure, &elo.to_string(), 14.0, t.muted());
        end = elo.right();
        if g.thinking && g.puzzle.is_none() && !low {
            holo::text(p, pos2(elo.right() + 12.0, written.center().y), Align2::LEFT_CENTER, Face::Body, "is thinking", 13.0, t.muted());
        }
    }
    if let Some(left) = g.left(white) {
        let (runs, short) = (g.runs() && g.now().white == white, left < SHORT);
        let seconds = left.as_secs();
        let text = if short { format!("0:{seconds:02}.{}", left.subsec_millis() / 100) } else { format!("{}:{:02}", seconds / 60, seconds % 60) };
        let stands = Rect::from_min_size(pos2(r.right() - 82.0, r.center().y - 14.0), vec2(82.0, 28.0));
        if runs {
            p.rect_filled(stands, 0.0, if short { t.alert() } else { t.accent() });
        } else {
            holo::outline(p, &holo::plate(stands, [0.0; 4]), a(t.ink(), 0.3));
        }
        holo::text(p, stands.right_center() - vec2(9.0, 0.0), Align2::RIGHT_CENTER, Face::Head, &text, 17.0, if runs { t.void() } else { t.muted() });
    }
    let ([whites, blacks], ahead) = taken(g, shown);
    let (took, ahead, size) = (if white { whites } else { blacks }, if white { ahead } else { -ahead }, 17.0);
    // (In light on the black beside the board, whatever stands on it.)
    let pieces = Pieces::new(ui.ctx(), "taken", &Look { pieces: "Stark".into(), ..look.clone() }, size * ui.ctx().pixels_per_point());
    let (first, top) = if low { (end + 8.0, r.center().y - size / 2.0) } else { (left - 3.0, r.bottom() - size - 3.0) };
    let mut x = first;
    let mut before = None;
    for kind in took {
        // (Those of a kind stand close together.)
        x += match before.replace(kind) {
            None => 0.0,
            Some(same) if same == kind => size * 0.42,
            Some(_) => size * 0.8,
        };
        pieces.paint(p, Rect::from_min_size(pos2(x, top), vec2(size, size)), kind, !white);
    }
    if ahead > 0 {
        let x = if before.is_some() { x + size + 4.0 } else { first.max(left) };
        holo::text(p, pos2(x, top + size / 2.0), Align2::LEFT_CENTER, Face::Body, &format!("+{ahead}"), 12.0, t.muted());
    }
}

// ------------------------------------------------------------------------------ the column ----

/// A row or a tile that can be chosen: the light it stands in, `on` with the accent at its left.
fn choice(ui: &mut Ui, size: Vec2, on: bool, name: &str) -> (Rect, Response) {
    let t = holo::theme();
    let (r, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, on, name));
    let lift = ui.ctx().animate_bool(response.id, response.hovered() || on);
    ui.painter().rect_filled(r, 0.0, a(t.ink(), 0.07 * lift));
    if on {
        ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(2.0, r.height())), 0.0, t.accent());
    }
    (r, response)
}

fn said(ui: &mut Ui, text: &str, face: Face, size: f32, colour: Color32) {
    ui.label(RichText::new(text).font(holo::font(face, size)).color(colour));
}

/// How it stands, and what it is about: over a rule, or in one line where the page is low.
fn state(ui: &mut Ui, low: bool, status: &str, colour: Color32, about: &str) {
    if low {
        let written = |text: &str, face: Face, size: f32, colour: Color32| egui::Label::new(RichText::new(text).font(holo::font(face, size)).color(colour)).truncate();
        ui.horizontal(|ui| {
            ui.add(written(status, Face::Head, 16.0, colour));
            ui.add(written(about, Face::Body, 13.0, holo::theme().muted()));
        });
        return;
    }
    said(ui, status, Face::Head, 16.0, colour);
    if !about.is_empty() {
        said(ui, about, Face::Body, 13.0, holo::theme().muted());
    }
    ui.add_space(6.0);
    holo_ui::rule(ui);
    ui.add_space(6.0);
}

/// Whose move it is, the moves so far (a click on one shows how it stood), what Sir can do.
/// The keys over the column: another game, a puzzle or his own game again, the look, the other side.
fn head(ui: &mut Ui, g: &Game, hand: &mut Hand) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        if holo_ui::key(ui, "NEW GAME").clicked() {
            hand.page = Page::Opponents;
            hand.whom = g.who.and_then(|now| OPPONENTS.iter().position(|who| who.name == now.name)).unwrap_or(OPPONENTS.len());
            hand.side = Some(!g.white);
            hand.clock = g.clock.as_ref().map(|clock| (clock.minutes, clock.adds));
        }
        if !g.his_own() {
            own_game(ui);
        } else if holo_ui::key(ui, "PUZZLES").on_hover_text("Find the best move in a position from a real game").clicked() {
            next(0);
        }
        if holo_ui::key(ui, "LOOK").clicked() {
            hand.page = Page::Look;
        }
        if holo_ui::key(ui, "FLIP").on_hover_text("The board seen from the other side").clicked() {
            chess::turn_round();
        }
    });
    ui.add_space(8.0);
}

/// Another puzzle comes, harder by so many steps.
fn next(harder: i32) {
    chess::aside(move || {
        chess::puzzle(harder);
    });
}

/// The puzzle he is at: what he is to find, how he does, and what it was about once it is over.
fn solving(ui: &mut Ui, g: &Game, puzzle: &Puzzle, hand: &mut Hand) {
    let t = holo::theme();
    head(ui, g, hand);
    let side = if g.white { "White" } else { "Black" };
    let (status, colour) = match (&g.ended, puzzle.sign) {
        (Some(end), _) => (end.clone(), t.accent()),
        _ if hand.back.is_some() => ("An earlier position".into(), t.muted()),
        (_, Some((_, false))) => ("Not that one".into(), t.alert()),
        (_, Some(_)) => ("Right, go on".into(), t.accent()),
        _ => (format!("{side} to move"), t.ink()),
    };
    let about = match &g.ended {
        Some(_) => puzzle.themes.clone(),
        None => format!("Find the best move for {side}."),
    };
    state(ui, hand.low, &status, colour, &about);
    // His rating, and what this one did to it; how many he has solved.
    let score = &puzzle.score;
    if hand.low {
        let change = puzzle.change.map_or(String::new(), |change| format!(" ({change:+})"));
        said(ui, &format!("Rating {:.0}{change}, {} of {} solved, {} in a row", score.rating, score.solved, score.tried, score.streak), Face::Body, 13.0, t.muted());
        ui.add_space(4.0);
    } else {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 50.0), Sense::hover());
        let row = [("Your puzzle rating", format!("{:.0}", score.rating)), ("Solved", format!("{} of {}", score.solved, score.tried))];
        for (half, (name, figure)) in [0.0, 0.5].into_iter().zip(row) {
            let at = r.left_top() + vec2(r.width() * half, 0.0);
            holo::text(ui.painter(), at, Align2::LEFT_TOP, Face::Body, name, 13.0, t.muted());
            let figure = holo::text(ui.painter(), at + vec2(0.0, 18.0), Align2::LEFT_TOP, Face::Figure, &figure, 26.0, t.ink());
            if let Some(change) = puzzle.change.filter(|_| half == 0.0) {
                holo::text(ui.painter(), pos2(figure.right() + 8.0, figure.center().y), Align2::LEFT_CENTER, Face::Strong, &format!("{change:+}"), 14.0, if change > 0 { t.accent() } else { t.alert() });
            }
        }
        said(ui, &format!("{} in a row, {} at most", score.streak, score.best), Face::Body, 13.0, t.muted());
        if puzzle.state == State::Solved && puzzle.change.is_none() {
            said(ui, "Solved with a hint: your rating stays.", Face::Body, 13.0, t.muted());
        }
        ui.add_space(10.0);
    }
    ui.horizontal(|ui| {
        if holo_ui::key_on(ui, "NEXT", g.ended.is_some()).clicked() {
            next(0);
        }
        for (harder, name) in [(-1, "EASIER"), (1, "HARDER")] {
            if holo_ui::key(ui, name).clicked() {
                next(harder);
            }
        }
    });
    ui.horizontal(|ui| {
        ui.add_enabled_ui(g.his_turn(), |ui| {
            if holo_ui::key(ui, "HINT").on_hover_text("The piece that goes; once more, and where to").clicked() {
                chess::aside(|| {
                    chess::hint();
                });
            }
            if holo_ui::key(ui, "SOLUTION").clicked() {
                chess::aside(|| {
                    chess::solve();
                });
            }
        });
        if hand.low {
            steps(ui, g, hand);
        }
    });
    if !hand.low {
        ui.add_space(6.0);
        back_and_forth(ui, g, hand);
    }
}

/// The opening he learns: its name, how far he is, and whether the arrows still lead him.
fn learning(ui: &mut Ui, g: &Game, lesson: &Lesson, hand: &mut Hand) {
    let t = holo::theme();
    head(ui, g, hand);
    let (status, colour) = match (&g.ended, lesson.sign) {
        (Some(end), _) => (end.clone(), t.accent()),
        _ if hand.back.is_some() => ("An earlier position".into(), t.muted()),
        (_, Some((_, false))) => ("Not here".into(), t.alert()),
        _ => (if lesson.shown { "Follow the arrow" } else { "From memory now" }.to_string(), t.ink()),
    };
    state(ui, hand.low, &status, colour, lesson.name);
    // His moves of the line, each a cell that fills.
    let his = |moves: usize| (moves + usize::from(g.white)) / 2;
    let (made, all) = (his(g.moves.len()), his(lesson.moves.len()));
    said(ui, &format!("Your move {} of {all}", (made + usize::from(g.ended.is_none())).min(all)), Face::Body, 13.0, t.muted());
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 12.0), Sense::hover());
    crate::holo_kit::cells(ui.painter(), r, made as f32 / all as f32, all, t.accent(), 1.0);
    ui.add_space(if hand.low { 4.0 } else { 10.0 });
    ui.horizontal(|ui| {
        for (next, name) in [(true, "ANOTHER LINE"), (false, "AGAIN")] {
            if holo_ui::key_on(ui, name, next && g.ended.is_some()).clicked() {
                chess::aside(move || {
                    chess::another_line(next);
                });
            }
        }
        if hand.low {
            steps(ui, g, hand);
        }
    });
    if !hand.low {
        ui.add_space(6.0);
        back_and_forth(ui, g, hand);
    }
}

fn moves(ui: &mut Ui, g: &Game, hand: &mut Hand) {
    let t = holo::theme();
    head(ui, g, hand);
    let mine = g.who.is_none() || g.now().white == g.white;
    let (status, colour) = match (&g.ended, g.who) {
        _ if hand.refused.is_some() => (hand.refused.clone().unwrap_or_default(), t.alert()),
        (Some(end), _) => (end.clone(), t.accent()),
        _ if hand.back.is_some() => ("An earlier position".into(), t.muted()),
        _ if mine && g.now().check() => ("Check".into(), t.alert()),
        (_, None) => (if g.now().white { "White to move" } else { "Black to move" }.into(), t.ink()),
        _ if mine => ("Your move, Sir".into(), t.ink()),
        (_, Some(who)) => (format!("{} to move", who.name), t.muted()),
    };
    let shown = hand.back.unwrap_or(g.moves.len());
    state(ui, hand.low, &status, colour, review::opening(g.until(shown)).unwrap_or_default());
    list(ui, g, hand);
    ui.horizontal(|ui| {
        if hand.low {
            steps(ui, g, hand);
        }
        if g.ended.is_some() {
            if ui.add_enabled_ui(!g.moves.is_empty(), |ui| holo_ui::key_on(ui, "REVIEW", g.review.is_none())).inner.on_hover_text("Every move judged").clicked() {
                chess::aside(|| {
                    chess::review();
                });
            }
        } else if ui.add_enabled_ui(g.his_turn(), |ui| holo_ui::key(ui, "HINT")).inner.clicked() {
            chess::aside(|| {
                chess::hint();
            });
        }
        if g.names.is_none() && ui.add_enabled_ui(!g.moves.is_empty() && !g.flagged(), |ui| holo_ui::key(ui, "TAKE BACK")).inner.clicked() {
            chess::aside(|| {
                chess::take_back();
            });
        }
        if g.ended.is_none() && !g.moves.is_empty() && holo_ui::key_alert(ui, "RESIGN").clicked() {
            chess::aside(chess::resign);
        }
    });
}

/// Beside a game from elsewhere: back to his own.
fn own_game(ui: &mut Ui) {
    if holo_ui::key(ui, "MY GAME").on_hover_text("Back to your own game").clicked() {
        chess::aside(chess::back_to_own);
    }
}

/// The moves so far, each with the sign of what it was once the game is looked through, and the
/// keys that go through them; a click on one shows how it stood.
fn list(ui: &mut Ui, g: &Game, hand: &mut Hand) {
    let t = holo::theme();
    if hand.low {
        if g.written.is_empty() {
            return;
        }
        // In one line: as many as there is room for, the one the board shows among them.
        let p = ui.painter().clone();
        let wide = |after: usize| {
            let judged = g.review.as_ref().is_some_and(|review| review.moves[after - 1].class.tells());
            holo::galley(&p, Face::Strong, &g.written[after - 1], 14.0, t.ink()).size().x + if judged { 38.0 } else { 18.0 }
        };
        let taken = |after: usize| wide(after) + if after % 2 == 1 { 24.0 } else { 0.0 };
        let shown = hand.back.unwrap_or(g.moves.len()).clamp(1, g.written.len());
        let (mut from, mut to, mut room) = (shown, shown, ui.available_width() - taken(shown));
        while from > 1 && taken(from - 1) <= room {
            from -= 1;
            room -= taken(from);
        }
        while to < g.written.len() && taken(to + 1) <= room {
            to += 1;
            room -= taken(to);
        }
        // (White's move and its number stand first.)
        if from % 2 == 0 && from < shown {
            from += 1;
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for after in from..=to {
                if after % 2 == 1 {
                    let (r, _) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
                    holo::text(ui.painter(), r.right_center() - vec2(3.0, 0.0), Align2::RIGHT_CENTER, Face::Mono, &(after / 2 + 1).to_string(), 12.5, t.faint());
                }
                one_move(ui, g, hand, after, wide(after));
            }
        });
        return;
    }
    // (The TV has none.)
    let keys = if crate::gui::far::tv() { 0.0 } else { 2.0 * crate::holo_ui::key_h() + 26.0 };
    let area = egui::ScrollArea::vertical().id_salt("moves").max_height((ui.available_height() - keys).max(60.0)).auto_shrink([false, false]).stick_to_bottom(g.review.is_none());
    holo_block::faded(ui, area, |ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        if g.written.is_empty() {
            let how = match crate::gui::far::seat() {
                Seat::Pc => "Click a piece and where it goes, or say \"knight to f3\". The right mouse button draws arrows and marks squares; with Shift, Ctrl or Alt in other colours.",
                Seat::Phone => "Tap a piece, then where it goes.",
                Seat::Tv => "",
            };
            said(ui, how, Face::Body, 13.0, t.muted());
        }
        for (i, pair) in g.written.chunks(2).enumerate() {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(40.0, 24.0), Sense::hover());
                holo::text(ui.painter(), pos2(r.right() - 12.0, r.center().y), Align2::RIGHT_CENTER, Face::Mono, &(i + 1).to_string(), 12.5, t.faint());
                for j in 0..pair.len() {
                    one_move(ui, g, hand, i * 2 + j + 1, 100.0);
                }
            });
        }
    });
    ui.add_space(6.0);
    back_and_forth(ui, g, hand);
}

/// One move of the game, and a click on it shows how it stood `after` it.
fn one_move(ui: &mut Ui, g: &Game, hand: &mut Hand, after: usize, wide: f32) {
    let (t, written, shown) = (holo::theme(), &g.written[after - 1], hand.back.unwrap_or(g.moves.len()));
    let (r, response) = choice(ui, vec2(wide, 24.0), after == shown, written);
    holo::text(ui.painter(), r.left_center() + vec2(9.0, 0.0), Align2::LEFT_CENTER, Face::Strong, written, 14.0, if after == shown { t.accent() } else { t.ink() });
    if let Some(class) = g.review.as_ref().map(|review| review.moves[after - 1].class).filter(|class| class.tells()) {
        badge(ui.painter(), r.right_center() - vec2(14.0, 0.0), 7.5, class);
    }
    // (Gone through with the arrow keys, the move stays in sight.)
    if after == shown && hand.back.is_some() && ui.input(|i| i.keys_down.iter().any(|key| matches!(key, Key::ArrowLeft | Key::ArrowRight))) {
        ui.scroll_to_rect(r, None);
    }
    if response.clicked() {
        (hand.back, hand.from) = ((after < g.moves.len()).then_some(after), None);
    }
}

/// The keys that go through the game.
fn back_and_forth(ui: &mut Ui, g: &Game, hand: &mut Hand) {
    ui.horizontal(|ui| steps(ui, g, hand));
}

/// These keys, in the row they stand in: on a low page only those that go one move.
fn steps(ui: &mut Ui, g: &Game, hand: &mut Hand) {
    let shown = hand.back.unwrap_or(g.moves.len());
    for (way, key, tip) in [(2, "|<", "To the start"), (0, "<", "One move back"), (1, ">", "One move on"), (3, ">|", "To the game as it stands")] {
        if hand.low && way > 1 {
            continue;
        }
        let there = if way % 2 == 0 { shown > 0 } else { shown < g.moves.len() };
        if ui.add_enabled_ui(there, |ui| holo_ui::key(ui, key)).inner.on_hover_text(tip).clicked() {
            hand.go(g, way);
        }
    }
}

/// What the game was worth: how accurately each side played, how the chances went, what every
/// move was and which would have been better.
fn reviewed(ui: &mut Ui, g: &Game, hand: &mut Hand) {
    let (t, shown) = (holo::theme(), hand.back.unwrap_or(g.moves.len()));
    let Some(review) = &g.review else {
        let line = g.until(g.moves.len());
        let done = review::done(line);
        said(ui, "Looking at every move", Face::Head, 16.0, t.ink());
        ui.add_space(6.0);
        holo_ui::bar(ui, done as f32 / line.len() as f32, ui.available_width());
        said(ui, &format!("{done} of {} positions", line.len()), Face::Body, 13.0, t.muted());
        return;
    };
    // Each side's figure, over White's and Black's half of the column (on a low page beside the name).
    let (high, size) = if hand.low { (24.0, 20.0) } else { (50.0, 26.0) };
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), high), Sense::hover());
    for (half, white) in [(0.0, true), (0.5, false)] {
        let at = r.left_top() + vec2(r.width() * half, 0.0);
        let name = holo::galley_within(ui.painter(), Face::Body, g.player(white).0, 13.0, t.muted(), r.width() / 2.0 - if hand.low { 70.0 } else { 10.0 });
        let figure = if hand.low { vec2(name.size().x + 8.0, 0.0) } else { vec2(0.0, 18.0) };
        ui.painter().galley(at + vec2(0.0, if hand.low { 4.0 } else { 0.0 }), name, t.muted());
        let exact = review.accuracy[usize::from(white)].map_or("–".into(), |exact| format!("{exact:.1}"));
        holo::text(ui.painter(), at + figure, Align2::LEFT_TOP, Face::Figure, &exact, size, t.ink());
    }
    went(ui, review, shown, hand);
    ui.add_space(8.0);
    match shown.checked_sub(1).filter(|_| hand.back.is_some()).map(|i| &review.moves[i]) {
        Some(was) => {
            let (high, rows) = if hand.low { (42.0, 2) } else { (58.0, 3) };
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), high), Sense::hover());
            badge(ui.painter(), r.left_top() + vec2(12.0, 12.0), 11.0, was.class);
            holo::wrapped(ui.painter(), r.left_top() + vec2(32.0, 2.0), r.width() - 34.0, Face::Body, &was.says, 14.0, t.ink(), rows);
        }
        // Before he goes through it: how many moves of each kind, White's and Black's.
        None => {
            let count = |class: Class, white: bool| review.moves.iter().enumerate().filter(|(i, was)| was.class == class && g.after(*i).white == white).count();
            let found = CLASSES.map(|(class, name, ..)| (class, name, count(class, true), count(class, false))).into_iter().filter(|(.., whites, blacks)| whites + blacks > 0);
            if hand.low {
                ui.horizontal_wrapped(|ui| {
                    for (class, _, whites, blacks) in found {
                        let (r, _) = ui.allocate_exact_size(vec2(50.0, 19.0), Sense::hover());
                        badge(ui.painter(), r.left_center() + vec2(8.0, 0.0), 7.5, class);
                        holo::text(ui.painter(), r.left_center() + vec2(21.0, 0.0), Align2::LEFT_CENTER, Face::Figure, &format!("{whites}:{blacks}"), 14.0, class.colour());
                    }
                });
            } else {
                for (class, name, whites, blacks) in found {
                    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover());
                    let p = ui.painter();
                    holo::text(p, r.left_center(), Align2::LEFT_CENTER, Face::Body, name, 13.5, t.ink());
                    badge(p, pos2(r.left() + r.width() * 0.62, r.center().y), 8.0, class);
                    for (x, count) in [(0.5, whites), (0.74, blacks)] {
                        holo::text(p, pos2(r.left() + r.width() * x, r.center().y), Align2::CENTER_CENTER, Face::Figure, &count.to_string(), 14.0, class.colour());
                    }
                }
            }
        }
    }
    ui.add_space(6.0);
    list(ui, g, hand);
    ui.horizontal(|ui| {
        if holo_ui::key(ui, "BACK").clicked() {
            hand.page = Page::Moves;
        }
        if g.names.is_some() && hand.back.is_none() {
            own_game(ui);
        } else if ui.add_enabled_ui(shown < g.moves.len(), |ui| holo_ui::key(ui, "PLAY FROM HERE")).inner.on_hover_text("Play on from this position").clicked() {
            hand.page = Page::Moves;
            chess::aside(move || chess::from_here(shown));
        }
        if hand.low {
            steps(ui, g, hand);
        } else if holo_ui::key(ui, "COPY").on_hover_text("The game as text (PGN), for chess.com, Lichess or any chess program").clicked() {
            ui.ctx().copy_text(g.text());
        }
    });
}

/// How White's chances went, from the first move to the last; a click goes there.
fn went(ui: &mut Ui, review: &Review, shown: usize, hand: &mut Hand) {
    let (r, touch) = ui.allocate_exact_size(vec2(ui.available_width(), if hand.low { 36.0 } else { 64.0 }), Sense::click_and_drag());
    touch.widget_info(|| WidgetInfo::labeled(WidgetType::Other, true, "How the game went"));
    let (t, p, moves) = (holo::theme(), ui.painter(), review.moves.len());
    let at = |i: usize| pos2(r.left() + r.width() * i as f32 / moves.max(1) as f32, r.bottom() - r.height() * review.chances[i]);
    p.rect_filled(r, 0.0, mix(t.void(), t.ink(), 0.14));
    let mut whites = Mesh::default();
    for i in 0..=moves {
        whites.colored_vertex(at(i), mix(t.void(), t.ink(), 0.82));
        whites.colored_vertex(pos2(at(i).x, r.bottom()), mix(t.void(), t.ink(), 0.82));
    }
    for i in 0..moves as u32 * 2 {
        whites.add_triangle(i, i + 1, i + 2);
    }
    p.add(Shape::mesh(whites));
    holo::rule(p, r.left_center(), r.right_center(), a(t.accent(), 0.8));
    for (i, was) in review.moves.iter().enumerate().filter(|(_, was)| was.class.tells()) {
        p.circle_filled(at(i + 1).clamp(r.min + vec2(3.0, 3.0), r.max - vec2(3.0, 3.0)), 3.0, was.class.colour());
    }
    p.rect_filled(Rect::from_center_size(pos2(at(shown).x, r.center().y), vec2(2.0, r.height())), 0.0, t.accent());
    if let Some(pos) = touch.interact_pointer_pos().filter(|_| touch.clicked() || touch.dragged()) {
        let to = ((pos.x - r.left()) / r.width() * moves as f32).round().clamp(0.0, moves as f32) as usize;
        (hand.back, hand.from) = ((to < moves).then_some(to), None);
    }
}

/// Whom Sir plays next, with which pieces.
fn opponents(ui: &mut Ui, g: &Game, hand: &mut Hand, look: &Look) {
    let t = holo::theme();
    let small = Pieces::new(ui.ctx(), "small", look, 32.0 * ui.ctx().pixels_per_point());
    said(ui, "Choose your opponent", Face::Head, 16.0, t.ink());
    ui.add_space(6.0);
    let keys = 2.0 * crate::holo_ui::key_h() + 26.0;
    let area = egui::ScrollArea::vertical().id_salt("opponents").max_height((ui.available_height() - keys).max(60.0)).auto_shrink([false, false]);
    holo_block::faded(ui, area, |ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
        let others = [("Two players", String::new(), "You and somebody beside you, on one board.", Kind::King), ("A game you copied", String::new(), "From chess.com or elsewhere (PGN), to review.", Kind::Knight)];
        // (What is copied is on the PC: a far screen has nothing to bring from there.)
        let others = others.into_iter().take(if crate::gui::far::far() { 1 } else { 2 });
        let all = OPPONENTS.iter().map(|who| (who.name, who.elo.to_string(), who.plays, stands_for(who))).chain(others);
        for (i, (name, elo, plays, kind)) in all.enumerate() {
            let on = hand.whom == i;
            let width = ui.available_width();
            let line = holo::galley_within(ui.painter(), Face::Body, plays, 12.5, t.muted(), width - 62.0);
            let (r, response) = choice(ui, vec2(width, 45.0), on, name);
            let p = ui.painter();
            let tile = Rect::from_center_size(pos2(r.left() + 26.0, r.center().y), vec2(32.0, 32.0));
            p.rect_filled(tile, 0.0, look.board()[1]);
            small.paint(p, tile.shrink(1.0), kind, true);
            holo::text(p, pos2(r.left() + 52.0, r.top() + 5.0), Align2::LEFT_TOP, Face::Strong, name, 14.5, if on { t.accent() } else { t.ink() });
            holo::text(p, pos2(r.right() - 8.0, r.top() + 8.5), Align2::RIGHT_TOP, Face::Figure, &elo, 14.5, if on { t.accent() } else { t.ink() });
            p.galley(pos2(r.left() + 52.0, r.bottom() - 6.0 - line.size().y), line, t.muted());
            if response.on_hover_text(plays).clicked() {
                hand.whom = i;
            }
        }
    });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        for (side, name) in [(Some(true), "WHITE"), (Some(false), "BLACK"), (None, "EITHER")] {
            if holo_ui::key_on(ui, name, hand.side == side).clicked() {
                hand.side = side;
            }
        }
        let name = |clock: Option<(u32, u32)>| clock.map_or("No clock".into(), Clock::name);
        holo_ui::Picker::from_id_salt("chess_clock").width(ui.available_width().min(96.0)).selected_text(name(hand.clock)).show_ui(ui, |ui| {
            for clock in std::iter::once(None).chain(CLOCKS.map(Some)) {
                holo_ui::option(ui, &mut hand.clock, clock, name(clock));
            }
        });
    });
    ui.horizontal(|ui| {
        if hand.whom > OPPONENTS.len() {
            if holo_ui::key(ui, "OPEN").clicked() {
                hand.page = Page::Moves;
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaste);
            }
        } else if holo_ui::key(ui, "PLAY").clicked() {
            let (who, side, clock) = (OPPONENTS.get(hand.whom), hand.side, hand.clock);
            hand.page = Page::Moves;
            chess::aside(move || {
                let white = side.unwrap_or_else(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).is_ok_and(|t| t.subsec_micros() % 2 == 0));
                chess::start(who, white, clock);
            });
        }
        let back = if g.ended.is_none() && !g.moves.is_empty() { "BACK TO THE GAME" } else { "BACK" };
        if holo_ui::key(ui, back).clicked() {
            hand.page = Page::Moves;
        }
    });
}

/// How the board looks: each choice counts at once.
fn looks(ui: &mut Ui, hand: &mut Hand, was: Look) {
    let t = holo::theme();
    let mut new = was.clone();
    let ppp = ui.ctx().pixels_per_point();
    let area = egui::ScrollArea::vertical().id_salt("look").max_height((ui.available_height() - crate::holo_ui::key_h() - 14.0).max(60.0)).auto_shrink([false, false]);
    holo_block::faded(ui, area, |ui| {
        said(ui, "The board", Face::Head, 16.0, t.ink());
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            for (name, deep) in [("FLAT", false), ("IN DEPTH", true)] {
                if holo_ui::key_on(ui, name, was.deep == deep).clicked() {
                    new.deep = deep;
                }
            }
        });
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for board in &BOARDS {
                let (r, response) = choice(ui, vec2(62.0, 62.0), was.is_on(board), board.name);
                let p = ui.painter();
                was.clone().on(board).paint_squares(p, Rect::from_center_size(pos2(r.center().x, r.top() + 23.0), vec2(36.0, 36.0)), 2, board.name);
                holo::text(p, pos2(r.center().x, r.bottom() - 4.0), Align2::CENTER_BOTTOM, Face::Body, board.name, 11.5, t.ink());
                if response.clicked() {
                    new = new.clone().on(board);
                }
            }
        });
        ui.add_space(6.0);
        for (i, name) in ["Light squares", "Dark squares"].into_iter().enumerate() {
            ui.horizontal(|ui| {
                let mut squares = was.board().map(|c| [c.r(), c.g(), c.b()]);
                if holo_ui::colour(ui, &mut squares[i]).changed() {
                    new.squares = Some(squares);
                }
                said(ui, name, Face::Body, 13.5, t.ink());
            });
        }
        ui.add_space(10.0);
        said(ui, "The pieces", Face::Head, 16.0, t.ink());
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for set in SETS.iter().map(|set| set.name.to_string()).chain(look::own_sets()) {
                let look = Look { pieces: set.clone(), ..was.clone() };
                let (r, response) = choice(ui, vec2(84.0, 66.0), was.pieces == set, &set);
                let (p, paint) = (ui.painter(), look.board());
                let pieces = Pieces::new(ui.ctx(), &set, &look, 38.0 * ppp);
                for (i, (kind, white)) in [(Kind::Knight, true), (Kind::Queen, false)].into_iter().enumerate() {
                    let tile = Rect::from_min_size(pos2(r.center().x - 38.0 + 38.0 * i as f32, r.top() + 5.0), vec2(38.0, 38.0));
                    p.rect_filled(tile, 0.0, paint[1 - i]);
                    pieces.paint(p, tile, kind, white);
                }
                let name = holo::galley_within(p, Face::Body, &set, 12.0, t.ink(), r.width() - 6.0);
                p.galley(pos2(r.center().x - name.size().x / 2.0, r.bottom() - 4.0 - name.size().y), name, t.ink());
                if response.clicked() {
                    new.pieces = set;
                }
            }
        });
        ui.add_space(6.0);
        if holo_ui::key(ui, "SETS OF MY OWN").clicked() {
            look::open_own();
        }
        said(ui, "Twelve pictures you have stand on the board just as they are: wk, wq, wr, wb, wn and wp, and the same with b.", Face::Body, 12.5, t.muted());
        ui.add_space(10.0);
        said(ui, "How they move", Face::Head, 16.0, t.ink());
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            for (name, _) in MOVES {
                if holo_ui::key_on(ui, &name.to_uppercase(), was.moves == name).clicked() {
                    new.moves = name.into();
                }
            }
        });
        ui.add_space(10.0);
        holo_ui::toggle(ui, &mut new.names, "The squares' names");
        holo_ui::toggle(ui, &mut new.ways, "Where a piece can go");
        holo_ui::toggle(ui, &mut new.last, "The last move in colour");
        holo_ui::toggle(ui, &mut new.bar, "Who stands better, beside the board");
        holo_ui::toggle(ui, &mut new.sounds, "The sound of the pieces");
    });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if holo_ui::key(ui, "BACK").clicked() {
            hand.page = Page::Moves;
        }
        if new != Look::default() && holo_ui::key(ui, "AS AT FIRST").clicked() {
            new = Look::default();
        }
    });
    if new != was {
        look::set_look(new);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::visual_ui_verifier::{self as visual, Stage};

    const STAGE: Vec2 = vec2(960.0, 700.0);
    /// Where the board stands on it.
    const SQUARES: Rect = Rect { min: pos2(14.0, 60.0), max: pos2(590.0, 636.0) };

    /// The window's inside; `seen`: what Sir has in hand after each frame.
    fn window(seen: &RefCell<Hand>) -> impl FnMut(&egui::Context) + '_ {
        |ctx| {
            egui::CentralPanel::default().frame(egui::Frame::none().fill(holo::theme().glass()).inner_margin(14.0)).show(ctx, body);
            *seen.borrow_mut() = ctx.data(|d| d.get_temp(Id::new("chess_hand"))).unwrap_or_default();
        }
    }

    fn middle(square: u8) -> Pos2 {
        place(SQUARES, square, true).center()
    }

    /// `frame` as a picture, every text of it whole and nothing over anything.
    fn picture(stage: &Stage, frame: &visual::Frame, name: &str) {
        stage.raster(frame).save(name);
        assert_eq!(visual::clipped_text(frame), Vec::<String>::new(), "{name}");
        assert_eq!(visual::text_over_text(frame), Vec::<String>::new(), "{name}");
    }

    /// So long that every piece stands where it goes and every sign is there.
    const STILL: usize = 40;

    const MIDDLE: [&str; 10] = ["e4", "e5", "Nf3", "Nc6", "Bc4", "Nf6", "Ng5", "d5", "exd5", "Nxd5"];

    #[test]
    fn the_board_shows_the_game_and_takes_a_click() {
        let _look = crate::holo_theme::look_for_pictures();
        let _one = crate::kit::test_lock();
        look::set_look(Look::default());
        chess::for_pictures(&MIDDLE, true, Some("Clara"));
        let (mut stage, seen) = (Stage::new(STAGE), RefCell::default());
        let mut window = window(&seen);
        let frame = stage.frames(4, &mut window);
        picture(&stage, &frame, "panel_chess");
        for text in ["Your move, Sir", "Clara", "1200", "You", "Nxd5", "TAKE BACK", "HINT", "NEW GAME", "RESIGN", "LOOK"] {
            assert!(!frame.find_text(text).is_empty(), "{text} is not beside the board");
        }
        // (The arrow keys and a click on a move show how it stood; what is played goes on from there no more.)
        stage.key(Key::ArrowLeft, true);
        stage.key(Key::ArrowLeft, false);
        let frame = stage.frames(3, &mut window);
        assert_eq!(seen.borrow().back, Some(9));
        assert!(!frame.find_text("An earlier position").is_empty());
        let first = frame.find_exact("e4")[0].center();
        stage.click(first, PointerButton::Primary, &mut window);
        assert_eq!(seen.borrow().back, Some(1));
        stage.click(middle(38), PointerButton::Primary, &mut window);
        assert_eq!(seen.borrow().from, None, "nothing is moved in the past");
        stage.key(Key::ArrowDown, true);
        stage.key(Key::ArrowDown, false);
        stage.frames(2, &mut window);
        assert_eq!(seen.borrow().back, None);
        // (The knight on g5 may take on f7: a click takes it up, another plays it. A second one on
        // the knight puts it down; so does letting it go where it cannot stand.)
        stage.click(middle(38), PointerButton::Primary, &mut window);
        assert_eq!(seen.borrow().from, Some(38));
        stage.click(middle(38), PointerButton::Primary, &mut window);
        assert_eq!(seen.borrow().from, None);
        stage.drag(middle(38), middle(36) - middle(38), 4, &mut window);
        assert_eq!((seen.borrow().from, chess::view(|g| g.moves.len())), (None, Some(10)));
        stage.click(middle(38), PointerButton::Primary, &mut window);
        let frame = stage.frames(STILL, &mut window);
        picture(&stage, &frame, "panel_chess_taken_up");
        stage.click(middle(53), PointerButton::Primary, &mut window);
        assert_eq!(chess::view(|g| g.written.get(10).cloned()).flatten().as_deref(), Some("Nxf7"));
        // (Mate: "#" on the king that lost, a crown on the other. Seen as it happens, and paper falls for Sir.)
        const MATE: [&str; 7] = ["e4", "e5", "Qh5", "Nc6", "Bc4", "Nf6", "Qxf7#"];
        chess::for_pictures(&MATE, false, Some("J.A.I."));
        let frame = stage.frames(STILL, &mut window);
        picture(&stage, &frame, "panel_chess_black");
        assert!(!frame.find_text("Checkmate").is_empty() && frame.find_text("RESIGN").is_empty() && !frame.find_exact("#").is_empty());
        chess::for_pictures(&MATE[..6], true, Some("J.A.I."));
        stage.frames(STILL, &mut window);
        assert_eq!(seen.borrow().over, None);
        chess::for_pictures(&MATE, true, Some("J.A.I."));
        let frame = stage.frames(75, &mut window);
        picture(&stage, &frame, "panel_chess_won");
        chess::forget();
    }

    /// Every way a board becomes another: a move, a capture, castling, a pawn that becomes a queen
    /// or is taken in passing, and the same backwards.
    #[test]
    fn every_piece_goes_where_it_is_next() {
        let _one = crate::kit::test_lock();
        chess::for_pictures(&["e4", "d5", "e5", "f5", "exf6", "Kf7", "Nf3", "a6", "Bc4", "a5", "O-O", "a4", "fxg7", "a3", "gxh8=Q"], true, None);
        let way = |from: usize, to: usize| chess::view(|g| between(&g.after(from).board, &g.after(to).board)).unwrap();
        let square = |name: &str| (name.as_bytes()[1] - b'1') * 8 + name.as_bytes()[0] - b'a';
        let go = |ways: &[(&str, &str)]| ways.iter().map(|(from, to)| (square(from), square(to))).collect::<Vec<_>>();
        assert_eq!(way(0, 1), (go(&[("e2", "e4")]), vec![]));
        assert_eq!(way(4, 5), (go(&[("e5", "f6")]), vec![(square("f5"), (Kind::Pawn, false))]), "taken in passing");
        assert_eq!(way(10, 11), (go(&[("e1", "g1"), ("h1", "f1")]), vec![]), "the rook with its king");
        assert_eq!(way(14, 15), (go(&[("g7", "h8")]), vec![(square("h8"), (Kind::Rook, false))]), "a pawn that is a queen now");
        assert_eq!(way(15, 14), (go(&[("h8", "g7")]), vec![]), "and a pawn again");
        assert_eq!(way(3, 3), (vec![], vec![]));
        let (all, gone) = way(15, 0);
        assert_eq!((all.len(), gone), (7, vec![(square("h8"), (Kind::Queen, true))]), "back to the start in one go: {all:?}");
        assert!(go(&[("d5", "d7"), ("a3", "a7")]).iter().all(|one| all.contains(one)), "each pawn on its own file: {all:?}");
        chess::forget();
    }

    /// A move takes as long as Sir wants it to; one he made with his own hand takes none; and a
    /// king in check says so when a move leaves it there.
    #[test]
    fn a_move_is_seen_as_he_wants_it() {
        let _look = crate::holo_theme::look_for_pictures();
        let _one = crate::kit::test_lock();
        look::set_look(Look { moves: "Slow".into(), ..Look::default() });
        chess::for_pictures(&["e4", "e5", "d3", "Bb4+"], true, None);
        let (mut stage, seen) = (Stage::new(STAGE), RefCell::default());
        let mut window = window(&seen);
        stage.frames(3, &mut window);
        assert!(seen.borrow().go.is_empty(), "what stood there already is still");
        stage.click(middle(8), PointerButton::Primary, &mut window);
        stage.click(middle(16), PointerButton::Primary, &mut window);
        assert!(seen.borrow().blinks.is_some() && chess::view(|g| g.moves.len()) == Some(4), "a3 leaves the king in check");
        let frame = stage.frames(3, &mut window);
        picture(&stage, &frame, "panel_chess_in_check");
        stage.frames(100, &mut window);
        assert_eq!(seen.borrow().blinks, None);
        // (c3 by a click glides, the bishop that takes it by hand is there, and its pawn is gone.)
        stage.click(middle(10), PointerButton::Primary, &mut window);
        stage.click(middle(18), PointerButton::Primary, &mut window);
        stage.frames(2, &mut window);
        assert_eq!(seen.borrow().go, [(10, 18)]);
        stage.drag(middle(25), middle(18) - middle(25), 5, &mut window);
        stage.frames(2, &mut window);
        assert_eq!((seen.borrow().go.len(), seen.borrow().gone.len()), (0, 0));
        // (Seen on its way: the knight takes the bishop, which is still there.)
        for (name, moves) in [("slow", "Slow"), ("lively", "Dynamic")] {
            chess::for_pictures(&["e4", "e5", "d3", "Bb4+", "c3", "Bxc3+"], true, None);
            look::set_look(Look { moves: moves.into(), ..Look::default() });
            stage.frames(STILL, &mut window);
            stage.click(middle(1), PointerButton::Primary, &mut window);
            stage.frames(20, &mut window);
            stage.click(middle(18), PointerButton::Primary, &mut window);
            let frame = stage.frames(if name == "slow" { 13 } else { 5 }, &mut window);
            assert_eq!((seen.borrow().go.clone(), seen.borrow().gone.clone()), (vec![(1, 18)], vec![(18, (Kind::Bishop, false))]));
            picture(&stage, &frame, &format!("panel_chess_{name}"));
        }
        look::set_look(Look::default());
        chess::forget();
    }

    #[test]
    fn a_pawn_that_arrives_becomes_what_sir_picks() {
        let _look = crate::holo_theme::look_for_pictures();
        let _one = crate::kit::test_lock();
        look::set_look(Look::default());
        chess::for_pictures(&["e4", "d5", "exd5", "c6", "dxc6", "Nf6", "cxb7", "Nbd7"], true, None);
        let (mut stage, seen) = (Stage::new(STAGE), RefCell::default());
        let mut window = window(&seen);
        stage.frames(4, &mut window);
        stage.drag(middle(49), middle(56) - middle(49), 5, &mut window);
        assert!(seen.borrow().arrives.is_some() && chess::view(|g| g.moves.len()) == Some(8), "he is asked first");
        let frame = stage.frames(STILL, &mut window);
        picture(&stage, &frame, "panel_chess_becomes");
        // (A click that slips a little while the button is held asks as well, and picks nothing.)
        stage.click(middle(36), PointerButton::Primary, &mut window);
        assert_eq!((seen.borrow().arrives, chess::view(|g| g.moves.len())), (None, Some(8)));
        stage.click(middle(49), PointerButton::Primary, &mut window);
        stage.drag(middle(56), vec2(12.0, 4.0), 3, &mut window);
        assert!(seen.borrow().arrives.is_some() && chess::view(|g| g.moves.len()) == Some(8));
        stage.click(middle(48), PointerButton::Primary, &mut window);
        assert_eq!(chess::view(|g| g.written.last().cloned()).flatten().as_deref(), Some("bxa8=N"));
        // (Two at this PC: now Black's piece is taken up and dropped.)
        stage.drag(middle(45), middle(28) - middle(45), 5, &mut window);
        assert_eq!(chess::view(|g| g.written.last().cloned()).flatten().as_deref(), Some("Ne4"));
        chess::forget();
    }

    #[test]
    fn the_right_button_draws_arrows_and_marks_squares() {
        let _look = crate::holo_theme::look_for_pictures();
        let _one = crate::kit::test_lock();
        look::set_look(Look::default());
        chess::for_pictures(&MIDDLE, true, Some("Clara"));
        let (mut stage, seen) = (Stage::new(STAGE), RefCell::default());
        let mut window = window(&seen);
        let mut draw = |stage: &mut Stage, from: u8, to: u8, keys: Modifiers| {
            stage.modifiers = keys;
            stage.move_pointer(middle(from));
            stage.frame(&mut window);
            stage.press(PointerButton::Secondary, true);
            stage.frame(&mut window);
            stage.move_pointer(middle(to));
            stage.frame(&mut window);
            stage.press(PointerButton::Secondary, false);
            stage.frames(2, &mut window)
        };
        let mark = |from, to, ink| Mark { from, to, ink };
        draw(&mut stage, 38, 53, Modifiers::NONE);
        draw(&mut stage, 26, 35, Modifiers::NONE);
        assert_eq!(seen.borrow().marks, [mark(38, 53, 0), mark(26, 35, 0)], "two arrows, orange");
        draw(&mut stage, 26, 35, Modifiers::NONE);
        assert_eq!(seen.borrow().marks, [mark(38, 53, 0)], "drawn once more, it goes");
        draw(&mut stage, 26, 35, Modifiers::SHIFT);
        draw(&mut stage, 3, 39, Modifiers::COMMAND);
        draw(&mut stage, 1, 18, Modifiers::ALT);
        draw(&mut stage, 53, 53, Modifiers::NONE);
        let frame = draw(&mut stage, 36, 36, Modifiers::COMMAND);
        assert_eq!(seen.borrow().marks[1..], [mark(26, 35, 1), mark(3, 39, 2), mark(1, 18, 3), mark(53, 53, 2), mark(36, 36, 0)]);
        picture(&stage, &frame, "panel_chess_arrows");
        stage.modifiers = Modifiers::NONE;
        stage.click(middle(40), PointerButton::Primary, &mut window);
        assert!(seen.borrow().marks.is_empty(), "a click clears the board");
        chess::forget();
    }

    #[test]
    fn he_shows_whom_to_play_and_how_the_board_can_look() {
        let _look = crate::holo_theme::look_for_pictures();
        let _one = crate::kit::test_lock();
        look::set_look(Look::default());
        chess::for_pictures(&MIDDLE, true, Some("Clara"));
        let (mut stage, seen) = (Stage::new(STAGE), RefCell::default());
        let mut window = window(&seen);
        let frame = stage.frames(4, &mut window);
        let on = |frame: &visual::Frame, text: &str| frame.find_exact(text).first().unwrap_or_else(|| panic!("{text} is not there")).center();
        stage.click(on(&frame, "NEW GAME"), PointerButton::Primary, &mut window);
        let frame = stage.frames(4, &mut window);
        picture(&stage, &frame, "panel_chess_opponents");
        stage.click(on(&frame, "Mia"), PointerButton::Primary, &mut window);
        assert_eq!(seen.borrow().whom, 1);
        stage.click(on(&frame, "BACK TO THE GAME"), PointerButton::Primary, &mut window);
        let frame = stage.frames(3, &mut window);
        stage.click(on(&frame, "LOOK"), PointerButton::Primary, &mut window);
        let frame = stage.frames(4, &mut window);
        picture(&stage, &frame, "panel_chess_look");
        stage.click(on(&frame, "Blue"), PointerButton::Primary, &mut window);
        stage.click(on(&frame, "Book"), PointerButton::Primary, &mut window);
        let now = look::look();
        assert_eq!((now.squares, now.pieces.as_str()), (BOARDS[2].squares, "Book"));
        for (board, pieces) in [("Brown", "Book"), ("Stark", "Stark"), ("Walnut", "Wood"), ("Marble", "Marble"), ("Icy Sea", "Ice"), ("Stone", "Metal"), ("Bubblegum", "Candy"), ("Newspaper", "Clean")] {
            look::set_look(Look { pieces: pieces.into(), ..Look::default().on(BOARDS.iter().find(|known| known.name == board).unwrap()) });
            stage.click(middle(38), PointerButton::Primary, &mut window);
            let frame = stage.frames(3, &mut window);
            picture(&stage, &frame, &format!("panel_chess_{}", board.to_lowercase().replace(' ', "_")));
        }
        look::set_look(Look::default());
        chess::forget();
    }

    /// The board in depth: what is seen somewhere is taken there, a man by his head as well, and he stays in the
    /// hand where he was taken.
    #[test]
    fn a_board_in_depth_is_played_on() {
        let _look = crate::holo_theme::look_for_pictures();
        let _one = crate::kit::test_lock();
        let deep = DeepBoard::new(SQUARES);
        for s in 0..64 {
            let (at, _) = deep.seen(middle(s), 0.0);
            assert!(SQUARES.contains(at) && deep.flat(at).distance(middle(s)) < 0.05, "{s}: {at:?}");
        }
        let (foot, head) = (|s: u8| deep.seen(middle(s), 0.0).0, |s: u8| deep.seen(middle(s), 0.95).0);
        look::set_look(Look { deep: true, ..Look::default() });
        chess::for_pictures(&MIDDLE, true, Some("Clara"));
        let (mut stage, seen) = (Stage::new(STAGE), RefCell::default());
        let mut window = window(&seen);
        let moves = || chess::view(|g| g.moves.len()).unwrap();
        stage.frames(2, &mut window);
        let began = std::time::Instant::now();
        let frame = stage.frames(4, &mut window);
        println!("a frame in depth: {:.1} ms", began.elapsed().as_secs_f32() * 250.0);
        picture(&stage, &frame, "panel_chess_deep");
        // (The head of the pawn on d2 is seen over d3, where it may go.)
        stage.click(head(11), PointerButton::Primary, &mut window);
        assert_eq!((seen.borrow().from, moves()), (Some(11), 10));
        let frame = stage.frames(STILL, &mut window);
        picture(&stage, &frame, "panel_chess_deep_taken_up");
        // Shaken a little he stays; carried on he takes what stands on f7.
        stage.drag(head(38), vec2(9.0, -4.0), 4, &mut window);
        assert_eq!((seen.borrow().from, moves()), (Some(38), 10));
        stage.drag(head(38), foot(53) - foot(38), 6, &mut window);
        assert_eq!(moves(), 11);
        chess::for_pictures(&MIDDLE, true, Some("Clara"));
        stage.frames(2, &mut window);
        stage.click(foot(38), PointerButton::Primary, &mut window);
        stage.click(foot(53), PointerButton::Primary, &mut window);
        assert_eq!(moves(), 11);
        for (board, white) in [("Brown", true), ("Walnut", false), ("Blue", true), ("Stark", true), ("Marble", false)] {
            chess::for_pictures(&MIDDLE, white, Some("Clara"));
            look::set_look(Look { deep: true, ..Look::default().on(BOARDS.iter().find(|known| known.name == board).unwrap()) });
            let frame = stage.frames(STILL, &mut window);
            picture(&stage, &frame, &format!("panel_chess_deep_{}", board.to_lowercase()));
        }
        look::set_look(Look::default());
        chess::forget();
    }

    /// The game he has played, move by move: what each was, the graph, the bar, the way back.
    #[test]
    fn a_finished_game_is_looked_through() {
        let _look = crate::holo_theme::look_for_pictures();
        let _one = crate::kit::test_lock();
        look::set_look(Look::default());
        const GAME: [&str; 23] = ["e4", "e5", "Nf3", "Nc6", "Bc4", "Nf6", "Ng5", "d5", "exd5", "Nxd5", "Nxf7", "Kxf7", "Qf3+", "Ke6", "Nc3", "Nb4", "a3", "Nxc2+", "Kd1", "Nxa1", "Nxd5", "c6", "Nc7+"];
        chess::for_pictures(&GAME, true, Some("Clara"));
        chess::resign();
        // (Another test may have asked for a review by voice, with no window to turn to it.)
        TO_REVIEW.store(false, Ordering::Release);
        let (mut stage, seen) = (Stage::new(STAGE), RefCell::default());
        let mut window = window(&seen);
        let frame = stage.frames(STILL, &mut window);
        picture(&stage, &frame, "panel_chess_resigned");
        let on = |frame: &visual::Frame, text: &str| frame.find_exact(text).first().unwrap_or_else(|| panic!("{text} is not there")).center();
        stage.click(on(&frame, "REVIEW"), PointerButton::Primary, &mut window);
        assert!((0..500).any(|_| { std::thread::sleep(std::time::Duration::from_millis(20)); chess::view(|g| g.review.is_some()) == Some(true) }), "it is looked through beside the window");
        let frame = stage.frames(STILL, &mut window);
        assert_eq!(seen.borrow().page, Page::Review);
        picture(&stage, &frame, "panel_chess_review");
        for text in ["Clara", "You", "Book", "PLAY FROM HERE", "COPY", "BACK"] {
            assert!(!frame.find_text(text).is_empty(), "{text} is not beside the board");
        }
        // On his TV every part of it stays on the screen, and the moves have room.
        crate::gui::far::drawn_for(Seat::Tv, || {
            TO_REVIEW.store(true, Ordering::Release);
            let (screen, seen) = (vec2(960.0, 540.0), RefCell::default());
            let mut stage = Stage::new(screen);
            let frame = stage.frames(STILL, &mut self::window(&seen));
            assert_eq!(seen.borrow().page, Page::Review);
            picture(&stage, &frame, "tv_chess_review");
            assert_eq!(visual::cut_sideways(&frame), Vec::<String>::new());
            for text in ["Clara", "You", "Book", "e4", "Nf3"] {
                let at = frame.find_text(text);
                assert!(at.first().is_some_and(|r| Rect::from_min_size(Pos2::ZERO, screen).contains_rect(*r)), "{text}: {at:?}");
            }
        });
        // Through it with the arrow key: the sign on the board, the words, and the better move.
        let mut frame = frame;
        for (back, name) in [(1, "blunder"), (6, "mistake"), (18, "book")] {
            if name == "blunder" {
                stage.key(Key::ArrowLeft, true);
                stage.key(Key::ArrowLeft, false);
            } else {
                let at = frame.find_exact(GAME[GAME.len() - back - 1])[0].center();
                stage.click(at, PointerButton::Primary, &mut window);
            }
            frame = stage.frames(STILL, &mut window);
            assert_eq!(seen.borrow().back, Some(GAME.len() - back), "{name}");
            picture(&stage, &frame, &format!("panel_chess_review_{name}"));
        }
        // He plays on from there, against whom he played, and the review is gone.
        stage.click(on(&frame, "PLAY FROM HERE"), PointerButton::Primary, &mut window);
        assert!((0..100).any(|_| { std::thread::sleep(std::time::Duration::from_millis(20)); chess::view(|g| g.ended.is_none()) == Some(true) }), "it goes on");
        stage.frames(3, &mut window);
        assert_eq!((seen.borrow().page, seen.borrow().back), (Page::Moves, None));
        look::set_look(Look::default());
        chess::forget();
    }

    /// In a game that runs, the bar beside the board stands only where he wants it, and the board
    /// makes room for it.
    #[test]
    fn the_bar_shows_who_stands_better() {
        let _look = crate::holo_theme::look_for_pictures();
        let _one = crate::kit::test_lock();
        look::set_look(Look { bar: true, ..Look::default() });
        chess::for_pictures(&["e4", "e5", "Nf3", "Qh4", "Nxh4"], true, Some("Mia"));
        let now = chess::view(|g| g.now().clone()).unwrap();
        review::look(std::slice::from_ref(&now));
        let (mut stage, seen) = (Stage::new(STAGE), RefCell::default());
        let mut window = window(&seen);
        let frame = stage.frames(STILL, &mut window);
        picture(&stage, &frame, "panel_chess_bar");
        let worth = review::worth(&now).unwrap();
        assert!(worth > 600 && !frame.find_exact(&review::figure(worth)).is_empty(), "{worth}");
        // Turned round, White's share comes from above.
        chess::turn_round();
        let frame = stage.frames(STILL, &mut window);
        let figure = frame.find_exact(&review::figure(worth))[0];
        assert!(figure.center().y < STAGE.y / 2.0, "{figure:?}");
        look::set_look(Look::default());
        chess::forget();
    }

    /// However low a phone's page is (its browser's bars, held sideways), each key of each page is there, whole.
    #[test]
    fn every_page_fits_every_phone() {
        let _look = crate::holo_theme::look_for_pictures();
        let _one = crate::kit::test_lock();
        crate::kit::clear(chess::TOOL);
        look::set_look(Look::default());
        let phones = [("tall", vec2(393.0, 784.0)), ("browser", vec2(393.0, 591.0)), ("small", vec2(375.0, 480.0)), ("sideways", vec2(852.0, 345.0)), ("small_sideways", vec2(667.0, 327.0))];
        let pages: [(&str, Page, &[&str]); 8] = [
            ("start", Page::Moves, &["NEW GAME", "FLIP", "Your move, Sir", "HINT"]),
            ("moves", Page::Moves, &["NEW GAME", "FLIP", "Your move, Sir", "Nxd5", "HINT", "TAKE BACK", "RESIGN"]),
            ("opponents", Page::Opponents, &["Choose your opponent", "Toby", "WHITE", "PLAY", "BACK TO THE GAME"]),
            ("look", Page::Look, &["The board", "FLAT", "BACK"]),
            ("puzzle", Page::Moves, &["MY GAME", "to move", "Find the best move", "800", "HARDER", "HINT", "SOLUTION", "<"]),
            ("lesson", Page::Moves, &["Follow the arrow", "Italian Game", "Your move 1 of", "ANOTHER LINE", "AGAIN", "<"]),
            ("review", Page::Review, &["Clara", "You", "BACK", "PLAY FROM HERE", "Kd1"]),
            ("step", Page::Review, &["Clara", "You", "BACK", "PLAY FROM HERE", "Bc4"]),
        ];
        let mut faults = Vec::new();
        for (page, start, texts) in pages {
            match page {
                "puzzle" => _ = chess::puzzle_for_pictures(1_000),
                "lesson" => _ = chess::lesson_for_pictures("italian game", true),
                "review" => {
                    chess::for_pictures(&["e4", "e5", "Nf3", "Nc6", "Bc4", "Nf6", "Ng5", "d5", "exd5", "Nxd5", "Nxf7", "Kxf7", "Qf3+", "Ke6", "Nc3", "Nb4", "a3", "Nxc2+", "Kd1"], true, Some("Clara"));
                    chess::resign();
                    assert!(chess::review().is_some() && (0..500).any(|_| { std::thread::sleep(Duration::from_millis(20)); chess::view(|g| g.review.is_some()) == Some(true) }));
                }
                "step" => {}
                "start" => chess::for_pictures(&[], true, Some("Mia")),
                _ => chess::for_pictures(&MIDDLE, true, Some("Mia")),
            }
            for (phone, size) in phones {
                let (mut stage, seen) = (Stage::new(size), RefCell::default());
                let mut inside = window(&seen);
                let frame = crate::gui::far::drawn_at(Seat::Phone, size, || {
                    stage.frame(&mut inside);
                    TO_REVIEW.store(false, Ordering::Release);
                    stage.frame(&mut |ctx| {
                        ctx.data_mut(|d| {
                            let hand = d.get_temp_mut_or_default::<Hand>(Id::new("chess_hand"));
                            (hand.page, hand.back) = (start, (page == "step").then_some(5));
                        });
                        inside(ctx);
                    });
                    stage.frames(STILL, &mut inside)
                });
                let name = format!("phone_chess_{page}_{phone}");
                picture(&stage, &frame, &name);
                faults.extend(visual::cut_sideways(&frame).into_iter().map(|cut| format!("{name}: {cut}")));
                faults.extend((frame.find_exact("<").len() > 1).then(|| format!("{name}: its keys stand twice")));
                for text in texts {
                    let at = if text.len() < 3 { frame.find_exact(text) } else { frame.find_text(text) };
                    if !at.iter().any(|r| Rect::from_min_size(Pos2::ZERO, size).shrink(6.0).contains_rect(*r)) {
                        faults.push(format!("{name}: {text} at {at:?}"));
                    }
                }
            }
        }
        assert_eq!(faults, Vec::<String>::new());
        chess::forget();
        crate::kit::clear(chess::TOOL);
    }

    /// A puzzle: what he is to find, the piece he is shown, a wrong move, and how it went.
    #[test]
    fn a_puzzle_stands_on_the_board() {
        let _look = crate::holo_theme::look_for_pictures();
        let _one = crate::kit::test_lock();
        crate::kit::clear(chess::TOOL);
        look::set_look(Look::default());
        let right = chess::puzzle_for_pictures(1_000);
        let (mut stage, seen) = (Stage::new(STAGE), RefCell::default());
        let mut window = window(&seen);
        let frame = stage.frames(STILL, &mut window);
        picture(&stage, &frame, "panel_chess_puzzle");
        for text in ["to move", "Find the best move for", "Your puzzle rating", "800", "NEXT", "HINT", "SOLUTION", "MY GAME"] {
            assert!(!frame.find_text(text).is_empty(), "{text} is not beside the board");
        }
        chess::hint();
        let frame = stage.frames(3, &mut window);
        picture(&stage, &frame, "panel_chess_puzzle_hint");
        let until = |what: &dyn Fn(&Game) -> bool| assert!((0..150).any(|_| { std::thread::sleep(Duration::from_millis(20)); chess::view(what) == Some(true) }));
        let wrong = chess::view(|g| g.now().legal().into_iter().find(|m| *m != right[1])).flatten().unwrap();
        chess::play(wrong);
        until(&|g| g.puzzle.as_ref().is_some_and(|puzzle| puzzle.sign.is_some()));
        let frame = stage.frames(STILL, &mut window);
        picture(&stage, &frame, "panel_chess_puzzle_wrong");
        assert!(!frame.find_text("Not that one").is_empty());
        until(&|g| g.his_turn());
        for at in (1..right.len()).step_by(2) {
            chess::play(right[at]);
            until(&|g| g.ended.is_some() || g.his_turn() && g.moves.len() > at);
        }
        let frame = stage.frames(STILL, &mut window);
        picture(&stage, &frame, "panel_chess_puzzle_solved");
        assert!(!frame.find_text("Solved, Sir").is_empty() && !frame.find_text("0 of 1").is_empty());
        chess::forget();
        crate::kit::clear(chess::TOOL);
    }

    /// An opening: first with the arrow, then from memory; a wrong move goes back.
    #[test]
    fn an_opening_is_learnt_on_the_board() {
        let _look = crate::holo_theme::look_for_pictures();
        let _one = crate::kit::test_lock();
        crate::kit::clear(chess::TOOL);
        look::set_look(Look::default());
        let line = chess::lesson_for_pictures("italian game", true);
        let (mut stage, seen) = (Stage::new(STAGE), RefCell::default());
        let mut window = window(&seen);
        let until = |what: &dyn Fn(&Game) -> bool| assert!((0..250).any(|_| { std::thread::sleep(Duration::from_millis(20)); chess::view(what) == Some(true) }));
        for shown in [true, false] {
            assert_eq!(chess::view(|g| (g.hint, g.his_turn())), Some((shown.then_some(line[0]), true)), "the arrow leads only the first time");
            for at in (0..line.len()).step_by(2) {
                if at == 4 {
                    let frame = stage.frames(STILL, &mut window);
                    picture(&stage, &frame, if shown { "panel_chess_opening" } else { "panel_chess_opening_alone" });
                    for text in [if shown { "Follow the arrow" } else { "From memory now" }, "Italian Game", "Your move 3 of", "ANOTHER LINE", "The book", "MY GAME"] {
                        assert!(!frame.find_text(text).is_empty(), "{text} is not beside the board");
                    }
                    let wrong = chess::view(|g| g.now().legal().into_iter().find(|m| *m != line[at])).flatten().unwrap();
                    chess::play(wrong);
                    until(&|g| g.moves.len() == at && g.his_turn());
                    assert_eq!(chess::view(|g| g.hint), Some(Some(line[at])), "then the arrow shows the right one");
                }
                chess::play(line[at]);
                until(&|g| g.ended.is_some() || g.his_turn() && (g.moves.len() > at || at + 2 > line.len() && g.moves.is_empty()));
            }
        }
        assert_eq!(chess::view(|g| (g.ended.clone(), g.his_own())), Some((Some("You know this line, Sir.".into()), false)));
        assert!(chess::another_line(true).is_some_and(|said| said.contains("The arrows show your moves")));
        assert_ne!(chess::view(|g| g.lesson.as_ref().unwrap().moves.clone()), Some(line));
        chess::forget();
        crate::kit::clear(chess::TOOL);
    }

    /// The clocks beside the board; and while the other side thinks, a move made ahead.
    #[test]
    fn the_clocks_run_and_a_move_is_made_ahead() {
        let _look = crate::holo_theme::look_for_pictures();
        let _one = crate::kit::test_lock();
        look::set_look(Look::default());
        chess::for_pictures(&["e4", "e5", "Nf3"], true, Some("Clara"));
        chess::thinks_by_the_clock((3, 2), [100_500, 9_700]);
        let (mut stage, seen) = (Stage::new(STAGE), RefCell::default());
        let mut window = window(&seen);
        stage.frames(3, &mut window);
        // (Bc4 before Clara has answered: both squares are red, and nothing is played yet.)
        stage.click(middle(5), PointerButton::Primary, &mut window);
        stage.click(middle(26), PointerButton::Primary, &mut window);
        let frame = stage.frames(3, &mut window);
        picture(&stage, &frame, "panel_chess_clock");
        assert!(!frame.find_text("1:4").is_empty() && !frame.find_text("0:09.").is_empty());
        assert_eq!((seen.borrow().ahead.map(|m| (m.from, m.to)), chess::view(|g| g.moves.len())), (Some((5, 26)), Some(3)));
        chess::answers("Nc6");
        stage.frames(3, &mut window);
        assert_eq!((seen.borrow().ahead, chess::view(|g| g.written.last().cloned()).flatten().as_deref()), (None, Some("Bc4")));
        // A piece in his hand as the other side moves stays there, and goes where he lets it go.
        chess::for_pictures(&["e4", "e5", "Nf3"], true, Some("Clara"));
        chess::thinks_by_the_clock((3, 2), [100_500, 9_700]);
        stage.frames(3, &mut window);
        stage.move_pointer(middle(5));
        stage.frame(&mut window);
        stage.press(PointerButton::Primary, true);
        stage.frame(&mut window);
        stage.move_pointer(middle(19));
        stage.frame(&mut window);
        chess::answers("Nc6");
        stage.frames(2, &mut window);
        stage.move_pointer(middle(26));
        stage.frame(&mut window);
        stage.press(PointerButton::Primary, false);
        stage.frames(2, &mut window);
        assert_eq!(chess::view(|g| g.written.last().cloned()).flatten().as_deref(), Some("Bc4"));
        // One that cannot be made when the time comes is dropped; so is one he clicks away.
        chess::for_pictures(&["e4", "e5", "Nf3"], true, Some("Clara"));
        chess::thinks_by_the_clock((3, 2), [100_500, 9_700]);
        stage.frames(3, &mut window);
        stage.drag(middle(21), middle(36) - middle(21), 4, &mut window);
        assert_eq!(seen.borrow().ahead.map(|m| m.to), Some(36));
        stage.click(middle(44), PointerButton::Primary, &mut window);
        assert_eq!(seen.borrow().ahead, None);
        stage.drag(middle(3), middle(39) - middle(3), 4, &mut window);
        assert_eq!(seen.borrow().ahead.map(|m| m.to), Some(39));
        chess::answers("Nc6");
        stage.frames(3, &mut window);
        assert_eq!((seen.borrow().ahead, chess::view(|g| g.moves.len())), (None, Some(4)), "the queen cannot pass her own pawn");
        chess::forget();
        chess::close();
    }

    #[test]
    fn a_square_stands_where_sir_sees_it() {
        let r = Rect::from_min_size(pos2(10.0, 10.0), vec2(80.0, 80.0));
        assert_eq!(place(r, 0, true).min, pos2(10.0, 80.0), "a1 is at White's lower left");
        assert_eq!(place(r, 0, false).min, pos2(80.0, 10.0), "and at Black's upper right");
        assert_eq!(place(r, 63, true).min, pos2(80.0, 10.0));
    }

    #[test]
    fn what_was_taken_stands_beside_the_player() {
        let _one = crate::kit::test_lock();
        chess::for_pictures(&["e4", "d5", "exd5", "Qxd5", "Nc3", "Qxg2", "Bxg2"], true, None);
        let (took, ahead) = chess::view(|g| taken(g, 7)).unwrap();
        assert_eq!((took, ahead), ([vec![Kind::Pawn, Kind::Queen], vec![Kind::Pawn, Kind::Pawn]], 8));
        // (A pawn that became a queen was not taken.)
        chess::for_pictures(&["e4", "d5", "exd5", "c6", "dxc6", "Nf6", "cxb7", "Nbd7", "bxa8=Q"], true, None);
        let (took, ahead) = chess::view(|g| taken(g, 9)).unwrap();
        assert_eq!((took, ahead), ([vec![Kind::Pawn, Kind::Pawn, Kind::Pawn, Kind::Rook], vec![]], 16));
        chess::forget();
    }
}
