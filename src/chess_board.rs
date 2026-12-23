//! The chess board (`chess`): Sir's side at the bottom, White's pieces solid light, Black's drawn
//! in outline. A click on a piece shows where it may go; a click there, or dragging it there,
//! plays it (a pawn that arrives becomes a queen; another piece is chosen by voice).

use crate::chess::{self, Game, Kind, Level};
use crate::holo::{self, a, Face, Light};
use crate::{holo_block, holo_ui};
use eframe::egui::{self, pos2, vec2, Align2, Id, Mesh, Painter, Pos2, Rect, RichText, Sense, Shape, Stroke, Ui, UiBuilder};

pub const ID: &str = "chess";
/// How long a piece glides to its square, in seconds.
const SLIDE: f32 = 0.24;
/// The column beside the board.
const COLUMN: f32 = 232.0;

/// Draws the board while it is open (each HUD frame; its window draws itself again only when
/// the game changes).
pub fn show(ctx: &egui::Context) {
    if chess::is_open() && crate::gui::own_block(ctx, ID, "Chess // against J.A.I.", [800.0, 604.0], chess::version(), true, body) {
        chess::close();
    }
}

fn body(ui: &mut Ui) {
    let Some(g) = chess::view(Clone::clone) else { return };
    holo_block::set_lamp(ID, if g.thinking { holo_block::Lamp::Busy } else { holo_block::Lamp::Rest });
    let whole = ui.available_rect_before_wrap();
    // (Where there is no room beside the board, a phone, the column stands under it.)
    let beside = whole.width() > COLUMN + 260.0;
    let side = if beside { (whole.width() - COLUMN - 16.0).min(whole.height()) } else { whole.width() }.floor();
    let squares = Rect::from_min_size(whole.min, vec2(side, side));
    let column = if beside { Rect::from_min_max(pos2(squares.right() + 16.0, whole.top()), whole.max) } else { Rect::from_min_max(pos2(whole.left(), squares.bottom() + 10.0), whole.max) };
    board(ui, &g, squares);
    ui.allocate_new_ui(UiBuilder::new().max_rect(column), |ui| beside_it(ui, &g));
}

// ------------------------------------------------------------------------------- the pieces ----

/// A part of a piece, cut from top to bottom: height, left, right, in hundredths of its square
/// (the middle is 0).
type Part = &'static [(f32, f32, f32)];

/// A part turned on a lathe: height and half its width.
const fn turned<const N: usize>(cuts: [(f32, f32); N]) -> [(f32, f32, f32); N] {
    let mut out = [(0.0, 0.0, 0.0); N];
    let mut i = 0;
    while i < N {
        out[i] = (cuts[i].0, -cuts[i].1, cuts[i].1);
        i += 1;
    }
    out
}

fn parts(kind: Kind) -> &'static [Part] {
    const PAWN: &[Part] = &[&turned([(24.0, 1.0), (25.5, 6.0), (29.0, 10.0), (33.5, 11.5), (38.0, 10.0), (42.0, 6.5), (45.0, 13.0), (49.0, 13.0), (50.0, 7.0), (60.0, 9.0), (70.0, 13.5), (77.0, 20.0), (78.0, 23.0), (86.0, 23.0)])];
    const ROOK: &[Part] = &[
        &[(17.0, -21.0, -12.0), (26.0, -21.0, -12.0)],
        &[(17.0, -4.5, 4.5), (26.0, -4.5, 4.5)],
        &[(17.0, 12.0, 21.0), (26.0, 12.0, 21.0)],
        &turned([(26.0, 21.0), (33.0, 21.0), (38.0, 14.0), (66.0, 15.0), (72.0, 18.0), (77.0, 20.0), (78.0, 25.0), (86.0, 25.0)]),
    ];
    const KNIGHT: &[Part] = &[&[
        (13.0, 1.0, 2.0),
        (19.0, -4.0, 8.0),
        (25.0, -9.5, 15.0),
        (32.0, -15.0, 20.0),
        (39.0, -21.0, 23.0),
        (45.0, -26.0, 24.5),
        (50.0, -27.0, 25.0),
        (54.0, -24.0, 25.0),
        (56.5, -12.0, 25.0),
        (59.0, -6.0, 24.5),
        (65.0, -9.0, 23.5),
        (71.0, -15.0, 22.5),
        (77.0, -20.0, 22.0),
        (78.0, -25.0, 25.0),
        (86.0, -25.0, 25.0),
    ]];
    const BISHOP: &[Part] = &[
        &turned([(10.0, 1.0), (11.0, 3.0), (13.5, 4.0), (16.0, 3.0), (17.0, 1.0)]),
        &turned([(17.0, 2.0), (22.0, 7.5), (29.0, 12.0), (35.0, 13.5), (41.0, 12.0), (46.0, 8.0), (47.0, 14.5), (51.0, 14.5), (52.0, 8.0), (62.0, 9.5), (71.0, 14.0), (77.0, 20.0), (78.0, 24.0), (86.0, 24.0)]),
    ];
    const QUEEN: &[Part] = &[
        &[(24.0, -27.0, -26.0), (50.0, -18.0, -8.0)],
        &[(17.0, -14.5, -13.0), (50.0, -14.0, -3.0)],
        &[(14.0, -1.0, 1.0), (50.0, -6.0, 6.0)],
        &[(17.0, 13.0, 14.5), (50.0, 3.0, 14.0)],
        &[(24.0, 26.0, 27.0), (50.0, 8.0, 18.0)],
        &turned([(50.0, 18.5), (56.0, 15.0), (57.0, 18.0), (61.0, 18.0), (62.0, 13.0), (71.0, 15.5), (77.0, 20.0), (78.0, 26.0), (86.0, 26.0)]),
    ];
    const KING: &[Part] = &[
        &turned([(6.0, 2.2), (24.0, 2.2)]),
        &turned([(11.0, 7.5), (15.4, 7.5)]),
        &turned([(24.0, 7.0), (27.0, 15.0), (33.0, 20.0), (40.0, 20.0), (48.0, 15.5), (53.0, 13.0), (54.0, 18.0), (58.0, 18.0), (59.0, 12.0), (70.0, 15.0), (77.0, 20.0), (78.0, 26.0), (86.0, 26.0)]),
    ];
    [PAWN, KNIGHT, BISHOP, ROOK, QUEEN, KING][kind as usize]
}

/// The lines on a piece, in the other colour: an eye, a slit, the rim of a collar.
fn lines(kind: Kind) -> &'static [[(f32, f32); 2]] {
    match kind {
        Kind::Pawn => &[[(-19.0, 78.0), (19.0, 78.0)]],
        Kind::Knight => &[[(-8.0, 32.0), (-4.0, 30.0)], [(-24.0, 49.0), (-20.0, 47.0)], [(10.0, 27.0), (16.0, 48.0)], [(-20.0, 78.0), (21.0, 78.0)]],
        Kind::Bishop => &[[(1.0, 24.0), (6.5, 34.0)], [(-8.0, 52.0), (8.0, 52.0)], [(-19.0, 78.0), (19.0, 78.0)]],
        Kind::Rook => &[[(-14.0, 38.0), (14.0, 38.0)], [(-15.0, 66.0), (15.0, 66.0)], [(-20.0, 78.0), (20.0, 78.0)]],
        Kind::Queen => &[[(-15.0, 56.0), (15.0, 56.0)], [(-13.0, 62.0), (13.0, 62.0)], [(-20.0, 78.0), (20.0, 78.0)]],
        Kind::King => &[[(-13.0, 53.0), (13.0, 53.0)], [(-12.0, 59.0), (12.0, 59.0)], [(-20.0, 78.0), (20.0, 78.0)]],
    }
}

fn piece(p: &Painter, r: Rect, kind: Kind, white: bool) {
    let t = holo::theme();
    let (fill, other) = if white { (t.ink(), t.void()) } else { (t.void(), t.ink()) };
    let k = r.width() / 100.0;
    let at = |x: f32, y: f32| r.min + vec2(50.0 + x, y) * k;
    let width = (1.7 * k).max(1.0);
    for part in parts(kind) {
        let mut mesh = Mesh::default();
        for (i, (y, left, right)) in part.iter().enumerate() {
            mesh.colored_vertex(at(*left, *y), fill);
            mesh.colored_vertex(at(*right, *y), fill);
            if let Some(above) = (i as u32 * 2).checked_sub(2) {
                mesh.add_triangle(above, above + 1, above + 2);
                mesh.add_triangle(above + 1, above + 2, above + 3);
            }
        }
        p.add(Shape::mesh(mesh));
        let edge: Vec<Pos2> = part.iter().map(|(y, left, _)| at(*left, *y)).chain(part.iter().rev().map(|(y, _, right)| at(*right, *y))).collect();
        p.add(Shape::closed_line(edge, Stroke::new(width, t.ink())));
    }
    for [from, to] in lines(kind) {
        p.line_segment([at(from.0, from.1), at(to.0, to.1)], Stroke::new(width, other));
    }
}

// -------------------------------------------------------------------------------- the board ----

/// Where `square` stands on the board `r`, Sir's side at the bottom.
fn place(r: Rect, square: u8, white: bool) -> Rect {
    let (x, y, cell) = (square % 8, square / 8, r.width() / 8.0);
    let (x, y) = if white { (x, 7 - y) } else { (7 - x, y) };
    Rect::from_min_size(r.min + vec2(f32::from(x), f32::from(y)) * cell, vec2(cell, cell))
}

fn board(ui: &mut Ui, g: &Game, r: Rect) {
    let t = holo::theme();
    let touch = ui.allocate_rect(r, Sense::click_and_drag());
    let p = ui.painter_at(r.expand(1.0));
    let (now, legal) = (g.now(), if g.his_turn() { g.now().legal() } else { Vec::new() });
    let under = |at: Option<Pos2>| (0..64u8).find(|s| at.is_some_and(|at| place(r, *s, g.white).contains(at)));

    // The piece Sir has taken up, and what a click or a drop does with it.
    let id = Id::new("chess_from");
    let mut from: Option<u8> = ui.data(|d| d.get_temp(id)).flatten().filter(|s| legal.iter().any(|m| m.from == *s));
    let there = if touch.drag_started() { under(ui.input(|i| i.pointer.press_origin())) } else if touch.clicked() || touch.drag_stopped() { under(touch.interact_pointer_pos()) } else { None };
    if let Some(there) = there {
        // (The first way a pawn may arrive is as a queen.)
        let played = legal.iter().find(|m| Some(m.from) == from && m.to == there).copied();
        if let Some(m) = played {
            chess::play(m);
        }
        let again = touch.clicked() && from == Some(there);
        from = (played.is_none() && !again && legal.iter().any(|m| m.from == there)).then_some(there);
        ui.ctx().request_repaint();
    }
    ui.data_mut(|d| d.insert_temp(id, from));

    for s in 0..64u8 {
        if (s / 8 + s % 8) % 2 == 1 {
            p.rect_filled(place(r, s, g.white), 0.0, a(t.ink(), 0.085));
        }
    }
    let small = |at: Pos2, align: Align2, c: u8| holo::text(&p, at, align, Face::Label, &char::from(c).to_string(), 8.0, t.faint());
    for i in 0..8u8 {
        let (rank, file) = if g.white { (i * 8, i) } else { (i * 8 + 7, 56 + i) };
        small(place(r, rank, g.white).left_top() + vec2(3.0, 3.0), Align2::LEFT_TOP, b'1' + i);
        small(place(r, file, g.white).right_bottom() - vec2(3.0, 2.0), Align2::RIGHT_BOTTOM, b'a' + i);
    }
    holo::outline(&p, &holo::plate(r, [0.0; 4]), a(t.ink(), 0.34));

    // The last move, a king in check, the piece taken up and where it may go, the hint.
    let cell = r.width() / 8.0;
    let last = g.moves.last().copied();
    if let Some(m) = last {
        holo::corner_ticks(&p, place(r, m.from, g.white).shrink(3.0), cell * 0.16, a(t.accent(), 0.5));
        holo::corner_ticks(&p, place(r, m.to, g.white).shrink(3.0), cell * 0.16, t.accent());
    }
    if now.check() {
        holo::outline(&p, &holo::plate(place(r, now.king(), g.white).shrink(1.5), [0.0; 4]), t.alert());
    }
    if let Some(from) = from {
        let mut light = Light::new(&p);
        let square = holo::plate(place(r, from, g.white).shrink(1.5), [0.0; 4]);
        light.neon(&square, true, 1.4, t.accent(), 0.5);
        for to in legal.iter().filter(|m| m.from == from).map(|m| place(r, m.to, g.white)) {
            light.grain(to.center(), cell * 0.07, t.accent());
        }
        light.paint(&p);
        for m in legal.iter().filter(|m| m.from == from && now.board[m.to as usize].is_some()) {
            holo::outline(&p, &holo::plate(place(r, m.to, g.white).shrink(1.5), [0.0; 4]), t.accent());
        }
    }

    // The pieces; those of the last move glide, a castling rook with its king.
    let since = g.at.elapsed().as_secs_f32() / SLIDE;
    if since < 1.0 && last.is_some() {
        ui.ctx().request_repaint();
    }
    let far = crate::holo_motion::ease_out_cubic(since.min(1.0));
    let came_from = |s: u8| {
        let m = last?;
        let castled = now.board[m.to as usize].is_some_and(|(k, _)| k == Kind::King) && m.to.abs_diff(m.from) == 2;
        match s {
            _ if s == m.to => Some(m.from),
            _ if castled && m.to > m.from && s == m.to - 1 => Some(m.to + 1),
            _ if castled && m.to < m.from && s == m.to + 1 => Some(m.to - 2),
            _ => None,
        }
    };
    let dragged = from.filter(|_| touch.dragged()).zip(touch.interact_pointer_pos());
    for s in 0..64u8 {
        let Some((kind, white)) = now.board[s as usize].filter(|_| dragged.is_none_or(|(from, _)| from != s)) else { continue };
        let at = place(r, s, g.white);
        let from = came_from(s).map_or(at.min, |f| place(r, f, g.white).min);
        piece(&p, Rect::from_min_size(from + (at.min - from) * far, at.size()), kind, white);
    }
    if let Some(((kind, white), at)) = dragged.and_then(|(from, at)| Some((now.board[from as usize]?, at))) {
        piece(&p, Rect::from_center_size(at, vec2(cell, cell)), kind, white);
    }
    if let Some(m) = g.hint {
        let mut light = Light::new(&p);
        light.neon(&[place(r, m.from, g.white).center(), place(r, m.to, g.white).center()], false, 1.6, t.accent(), 0.7);
        light.spark(place(r, m.to, g.white).center(), cell * 0.12, t.accent());
        light.paint(&p);
    }
}

/// Beside the board: whose move it is, how well he plays, the moves so far, what Sir can do.
fn beside_it(ui: &mut Ui, g: &Game) {
    let t = holo::theme();
    let (status, colour) = match &g.ended {
        Some(end) => (end.as_str(), t.accent()),
        None if g.now().white != g.white => ("My move", t.muted()),
        None if g.now().check() => ("Check. Your move, Sir", t.alert()),
        None => ("Your move, Sir", t.ink()),
    };
    ui.label(RichText::new(status).font(holo::font(Face::Head, 16.0)).color(colour));
    ui.label(RichText::new(if g.white { "You have white" } else { "You have black" }).font(holo::font(Face::Body, 13.0)).color(t.muted()));
    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        for (level, name) in Level::ALL {
            if holo_ui::key_on(ui, name.to_uppercase(), g.level == level).clicked() {
                chess::aside(move || chess::set_level(level));
            }
        }
    });
    ui.add_space(8.0);
    holo_ui::rule(ui);
    ui.add_space(6.0);
    let keys = 2.0 * crate::holo_kit::KEY_H + 26.0;
    let area = egui::ScrollArea::vertical().max_height((ui.available_height() - keys).max(40.0)).auto_shrink([false, false]).stick_to_bottom(true);
    holo_block::faded(ui, area, |ui| {
        if g.written.is_empty() {
            ui.label(RichText::new("Say \"knight to f3\", or click a piece and where it goes.").font(holo::font(Face::Body, 13.0)).color(t.muted()));
        }
        for (i, pair) in g.written.chunks(2).enumerate() {
            let line = format!("{:>3}  {:<8}{}", i + 1, pair[0], pair.get(1).map_or("", String::as_str));
            let newest = i == (g.written.len() - 1) / 2;
            ui.label(RichText::new(line).font(holo::font(Face::Mono, 13.0)).color(if newest { t.ink() } else { t.muted() }));
        }
    });
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        if ui.add_enabled_ui(!g.moves.is_empty(), |ui| holo_ui::key(ui, "TAKE BACK")).inner.clicked() {
            chess::aside(|| {
                chess::take_back();
            });
        }
        if ui.add_enabled_ui(g.his_turn(), |ui| holo_ui::key(ui, "HINT")).inner.clicked() {
            chess::aside(|| {
                chess::hint();
            });
        }
        if holo_ui::key(ui, "NEW GAME").clicked() {
            chess::aside(chess::again);
        }
        if g.ended.is_none() && !g.moves.is_empty() && holo_ui::key_alert(ui, "RESIGN").clicked() {
            chess::aside(chess::resign);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::visual_ui_verifier::{self as visual, Stage};

    /// A game in its middle, from Black's side too: every text whole, nothing over anything, and
    /// a click on a piece and then on a square plays it.
    #[test]
    fn the_board_shows_the_game_and_takes_a_click() {
        let _look = crate::holo_theme::look_for_pictures();
        let _one = crate::kit::test_lock();
        chess::for_pictures(&["e4", "e5", "Nf3", "Nc6", "Bc4", "Nf6", "Ng5", "d5", "exd5", "Nxd5"], true);
        let mut stage = Stage::new(vec2(780.0, 540.0));
        let mut window = |ctx: &egui::Context| {
            egui::CentralPanel::default().frame(egui::Frame::none().fill(holo::theme().glass()).inner_margin(14.0)).show(ctx, body);
        };
        let squares = Rect::from_min_size(pos2(14.0, 14.0), vec2(504.0, 504.0));
        let frame = stage.frames(4, &mut window);
        stage.raster(&frame).save("panel_chess");
        assert_eq!(visual::clipped_text(&frame), Vec::<String>::new());
        assert_eq!(visual::text_over_text(&frame), Vec::<String>::new());
        for text in ["Your move, Sir", "You have white", "NORMAL", "Nxd5", "TAKE BACK", "HINT", "NEW GAME", "RESIGN"] {
            assert!(!frame.find_text(text).is_empty(), "{text} is not beside the board");
        }
        // (The knight on g5 may take on f7: a click takes it up, another plays it.)
        stage.click(place(squares, 38, true).center(), egui::PointerButton::Primary, &mut window);
        let frame = stage.frames(3, &mut window);
        stage.raster(&frame).save("panel_chess_taken_up");
        stage.click(place(squares, 53, true).center(), egui::PointerButton::Primary, &mut window);
        assert_eq!(chess::view(|g| g.written.get(10).cloned()).flatten().as_deref(), Some("Nxf7"));
        chess::for_pictures(&["e4", "e5", "Qh5", "Nc6", "Bc4", "Nf6", "Qxf7#"], false);
        let frame = stage.frames(4, &mut window);
        stage.raster(&frame).save("panel_chess_black");
        assert!(!frame.find_text("Checkmate").is_empty() && frame.find_text("RESIGN").is_empty());
        chess::forget();
    }

    #[test]
    fn a_square_stands_where_sir_sees_it() {
        let r = Rect::from_min_size(pos2(10.0, 10.0), vec2(80.0, 80.0));
        assert_eq!(place(r, 0, true).min, pos2(10.0, 80.0), "a1 is at White's lower left");
        assert_eq!(place(r, 0, false).min, pos2(80.0, 10.0), "and at Black's upper right");
        assert_eq!(place(r, 63, true).min, pos2(80.0, 10.0));
        for kind in [Kind::Pawn, Kind::Knight, Kind::Bishop, Kind::Rook, Kind::Queen, Kind::King] {
            for (y, left, right) in parts(kind).iter().flat_map(|part| part.iter()) {
                assert!(left <= right && (0.0..=100.0).contains(y) && *left >= -50.0 && *right <= 50.0, "{kind:?} stays in its square");
            }
        }
    }
}
