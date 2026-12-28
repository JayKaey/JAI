//! What the chess board looks like (`chess_board` paints it): the squares, the pieces and the way
//! they move, as Sir chose them, kept in the kit store `chess`. The colours, marks and times are
//! chess.com's, read off its own board on 2026-12-24. The pieces are drawn here, in that style:
//! chess.com's own pictures are not ours to pass on, but any set Sir has as pictures can stand on
//! the board too (`OWN`).

use crate::chess::TOOL;
use crate::chess_engine::Kind;
use crate::holo::{self, mix};
use crate::procedural_textures::{fbm, generate, Pattern};
use eframe::egui::{self, pos2, vec2, Color32, ColorImage, Id, Mesh, Rect, Shape, TextureHandle, TextureOptions};
use resvg::{tiny_skia, usvg};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    /// The board stands before him as a thing of wood, with turned men on it.
    pub deep: bool,
    /// The light and the dark squares; none: black glass in his theme.
    pub squares: Option<[[u8; 3]; 2]>,
    pub stuff: Stuff,
    /// One of `SETS`, or a folder in `OWN`.
    pub pieces: String,
    /// One of `MOVES`.
    pub moves: String,
    /// The squares' letters and numbers.
    pub names: bool,
    /// Where a piece taken up may go.
    pub ways: bool,
    /// The last move in colour.
    pub last: bool,
    /// Beside the board: who stands better.
    pub bar: bool,
    pub sounds: bool,
}

impl Default for Look {
    fn default() -> Self {
        Self { deep: false, squares: BOARDS[0].squares, stuff: BOARDS[0].stuff, pieces: SETS[0].name.into(), moves: MOVES[0].0.into(), names: true, ways: true, last: true, bar: false, sounds: true }
    }
}

/// What a board is made of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Stuff {
    #[default]
    Paint,
    Wood,
    Burl,
    Marble,
    Stone,
    Metal,
    Paper,
    Print,
}

pub struct Board {
    pub name: &'static str,
    pub squares: Option<[[u8; 3]; 2]>,
    pub stuff: Stuff,
}

const fn board(name: &'static str, light: u32, dark: u32, stuff: Stuff) -> Board {
    const fn rgb(c: u32) -> [u8; 3] {
        [(c >> 16) as u8, (c >> 8) as u8, c as u8]
    }
    Board { name, squares: Some([rgb(light), rgb(dark)]), stuff }
}

/// The boards he knows by name: chess.com's, in its colours, and his own black glass.
pub const BOARDS: [Board; 24] = [
    board("Green", 0xebecd0, 0x739552, Stuff::Paint),
    board("Brown", 0xedd6b0, 0xb88762, Stuff::Paint),
    board("Blue", 0xeae9d2, 0x4b7399, Stuff::Paint),
    board("Purple", 0xf0f1f0, 0x8476ba, Stuff::Paint),
    board("Red", 0xf5dbc3, 0xbb5746, Stuff::Paint),
    board("Orange", 0xfae4ae, 0xd18815, Stuff::Paint),
    board("Tan", 0xedcba5, 0xd8a46d, Stuff::Paint),
    board("Sky", 0xf0f1f0, 0xc4d8e4, Stuff::Paint),
    board("Light", 0xd8d9d8, 0xa8a9a8, Stuff::Paint),
    board("Bubblegum", 0xfefffe, 0xfbd9e1, Stuff::Paint),
    board("8-Bit", 0xf3f3f4, 0x6a9b41, Stuff::Paint),
    board("Checkers", 0xc74c51, 0x303030, Stuff::Paint),
    board("Tournament", 0xebeae6, 0x32684a, Stuff::Paint),
    board("Wood", 0xcdae7b, 0x875d38, Stuff::Wood),
    board("Walnut", 0xbea480, 0x79583e, Stuff::Wood),
    board("Burled Wood", 0xe3bd96, 0x764225, Stuff::Burl),
    board("Marble", 0xc1b9a2, 0x6a6660, Stuff::Marble),
    board("Icy Sea", 0xd0dce2, 0x7a9cb1, Stuff::Marble),
    board("Stone", 0xb7b4ac, 0x504f4d, Stuff::Stone),
    board("Metal", 0xd6d6d6, 0x737473, Stuff::Metal),
    board("Sand", 0xdccbbd, 0xc0aa96, Stuff::Paper),
    board("Parchment", 0xe1debf, 0xc5b17b, Stuff::Paper),
    board("Newspaper", 0xcfcec6, 0xa5a49d, Stuff::Print),
    Board { name: "Stark", squares: None, stuff: Stuff::Paint },
];

/// How a piece goes to its square, and how many seconds it takes. Dynamic: the marks grow, a
/// piece that is taken bursts, a king in check shivers.
pub const MOVES: [(&str, f32); 5] = [("Medium", 0.18), ("Fast", 0.1), ("Slow", 0.5), ("Dynamic", 0.18), ("None", 0.0)];

/// What a side's pieces are painted with: its light, its middle and its shaded side, the line
/// about it and the lines on it.
type Tones = [&'static str; 5];

pub struct Set {
    pub name: &'static str,
    /// White's and Black's; none: in his theme.
    tones: Option<[Tones; 2]>,
    /// How wide the line about a piece is, in hundredths of its square.
    line: f32,
    /// One even tone and one for its shaded side, as on chess.com; else light falls on it from the left.
    even: bool,
}

pub const SETS: [Set; 8] = [
    Set { name: "Clean", tones: Some([["#ffffff", "#f9f9f9", "#cfcdc8", "#3f3d3b", "#6b6863"], ["#85827d", "#5a5856", "#454341", "#262423", "#9c9994"]]), line: 2.0, even: true },
    Set { name: "Book", tones: Some([["#ffffff", "#ffffff", "#ffffff", "#101010", "#101010"], ["#161616", "#161616", "#161616", "#101010", "#f4f4f4"]]), line: 2.8, even: true },
    Set { name: "Wood", tones: Some([["#fbe6bd", "#eccb92", "#c8995a", "#7a4f24", "#a8773e"], ["#9a6238", "#764525", "#4c2a14", "#2c170a", "#c08a58"]]), line: 2.2, even: false },
    Set { name: "Metal", tones: Some([["#ffffff", "#c9d2dc", "#8896a6", "#4d5967", "#6d7b8b"], ["#e2b04a", "#a06d1c", "#5c3a0a", "#2f1d05", "#f3d68c"]]), line: 2.2, even: false },
    Set { name: "Marble", tones: Some([["#ffffff", "#f1efea", "#c9c4ba", "#7d786e", "#b0aa9e"], ["#6d6a66", "#3f3d3b", "#232221", "#0d0d0d", "#8d8a85"]]), line: 2.2, even: false },
    Set { name: "Ice", tones: Some([["#ffffff", "#e3f1f8", "#a9cfe0", "#4f86a0", "#7fb3ca"], ["#6ea6c2", "#3f7896", "#234f68", "#0f2c3d", "#9ccbe0"]]), line: 2.2, even: false },
    Set { name: "Candy", tones: Some([["#ffffff", "#ffe9f1", "#f7b9cf", "#c46a8c", "#e89ab6"], ["#e77aa5", "#c94b80", "#8f2a56", "#4f1230", "#f3a9c6"]]), line: 2.2, even: false },
    Set { name: "Stark", tones: None, line: 2.6, even: false },
];

/// Sets of Sir's own, beside his program: a folder for each, with twelve pictures in it (PNG,
/// JPEG, WebP or SVG) named as every chess program names them: "wk", "wq", "wr" … "bp".
pub const OWN: &str = "chess-pieces";

/// Pawn, knight, bishop, rook, queen, king: the outline of each, its shaded side and the lines on
/// it, in hundredths of its square.
pub(crate) const SHAPES: [[&str; 3]; 6] = [
    [
        "M50 18C58.3 18 65 24.7 65 33C65 37.6 62.9 41.7 59.6 44.4C62.8 45.2 65.5 46.6 65.5 48.7C65.5 51 62.4 52.5 58.4 53C59.8 62.5 64 68.5 69.5 73.5C73.8 77.4 76 81.5 76 86.5C76 88.4 74.8 89.5 73 89.5H27C25.2 89.5 24 88.4 24 86.5C24 81.5 26.2 77.4 30.5 73.5C36 68.5 40.2 62.5 41.6 53C37.6 52.5 34.5 51 34.5 48.7C34.5 46.6 37.2 45.2 40.4 44.4C37.1 41.7 35 37.6 35 33C35 24.7 41.7 18 50 18Z",
        "M57 16C61 28 57.5 39.5 46 45.5C52 47.5 59 46.5 66 44V30ZM41 52C47 54.5 54 54.5 66 51V60L80 92H63.5C64 76 55 63 41 56.5Z",
        "M40.4 44.4C46 46.6 54 46.6 59.6 44.4M41.6 53C47 54.2 53 54.2 58.4 53",
    ],
    [
        "M55 9.5C57 14 58 17.5 57.5 20.8C69.5 24.8 77 38 77.5 55C77.7 63 76.3 70 74 76H31C31.8 67.5 45.5 62 46.5 53.5C41.5 57 36.5 58 32 61C29.5 62.7 28.5 66 25.5 67C22.5 68 20.5 66 18.5 64C16 62.5 13.5 60.5 13.5 57C13.5 54 16.5 52 18 49C20.5 44 22.5 40 25 35.5C27 31.5 29.5 27.5 34.5 24.5C37 22.9 40 21.5 43 20.5C45.5 16 49.5 12.5 55 9.5Z",
        "M58 18C72 34 72 58 57 76H82V30ZM46.5 53.5C45.5 62 31.8 67.5 31 77H39C41.5 69.5 53 64 52 50C50.4 52 48.5 53.2 46.5 53.5Z",
        "M36 36L39.8 33.9M20 57.4L21.8 55.6M50.5 21.5C52.5 19.6 53.6 17.6 54 15.2",
    ],
    [
        "M53.4 19.6C56.6 22 59.8 25.2 62.4 28.8L51.4 42.4C50.6 43.4 50.8 44.8 51.8 45.6L53.6 47C54.6 47.8 56 47.6 56.8 46.6L66.6 35.4C69 40.4 70.3 46 70.3 51.5C70.3 61 67 69.5 62.5 76H37.5C33 69.5 29.7 61 29.7 51.5C29.7 38 37.5 26.5 46.6 19.6C44.9 18.5 43.8 16.6 43.8 14.5C43.8 11 46.6 8.2 50 8.2C53.4 8.2 56.2 11 56.2 14.5C56.2 16.6 55.1 18.5 53.4 19.6Z",
        "M61 40C61.5 56 57 68 47.5 76H82V30ZM52.5 8C54.5 13 53 17.5 48 20.5H58V8Z",
        "M46.6 19.6C48.8 20.7 51.2 20.7 53.4 19.6",
    ],
    [
        "M27.5 17.2C27.2 15.4 28.3 14.2 30 14.2H36.3C37.7 14.2 38.7 15.1 38.8 16.4L39.2 21.5H44.6V16.6C44.6 15.2 45.7 14.2 47 14.2H53C54.3 14.2 55.4 15.2 55.4 16.6V21.5H60.8L61.2 16.4C61.3 15.1 62.3 14.2 63.7 14.2H70C71.7 14.2 72.8 15.4 72.5 17.2L70.3 31C69.9 33.6 68.3 35.6 66 36.6L69.5 76H30.5L34 36.6C31.7 35.6 30.1 33.6 29.7 31Z",
        "M32 36.6H60C65 30 66.5 22 65.5 13H76V36.6L74 76H54.5C58.5 66 60 55 59 43C50 44.6 41 44 32 41.5Z",
        "M34 36.6H66",
    ],
    [
        "M32.5 76C32 68 28.5 62 25 55L17.4 38.6A5.8 5.8 0 1 1 21.6 36.6L32.4 48.6L31.2 27.2A5.8 5.8 0 1 1 35.8 26.2L44 45.4L47.8 22.4A5.9 5.9 0 1 1 52.2 22.4L56 45.4L64.2 26.2A5.8 5.8 0 1 1 68.8 27.2L67.6 48.6L78.4 36.6A5.8 5.8 0 1 1 82.6 38.6L75 55C71.5 62 68 68 67.5 76Z",
        "M69 46C67 58 61 68.5 51 76H80V38ZM85.5 27C86 31.5 84 35.5 79 37.5L82 40H92V27ZM71 15C72 20 70 24.5 65 26.5L69 28.5H72ZM53.5 10C55 15 53 20 48.5 22.4H58V10Z",
        "M36 68C45 65.6 55 65.6 64 68",
    ],
    [
        "M45.4 27V20.2H39V11.8H45.4V5.8H54.6V11.8H61V20.2H54.6V27C58.6 24.6 63.6 23.3 69 23.5C79 24 86.5 30.5 86.5 40C86.5 48.5 80.5 55.5 74 61C70.5 64 68.6 69.5 68.2 76H31.8C31.4 69.5 29.5 64 26 61C19.5 55.5 13.5 48.5 13.5 40C13.5 30.5 21 24 31 23.5C36.4 23.3 41.4 24.6 45.4 27Z",
        "M54 58C54.3 47.5 58 38.5 66.5 35.5C73.8 33 79 37.8 76.4 44.4C73.6 51.6 65 56.8 54 58ZM46 58C45.7 47.5 42 38.5 33.5 35.5C26.2 33 21 37.8 23.6 44.4C26.4 51.6 35 56.8 46 58ZM81 48C74 59 63 67 56 76H90V40ZM51 5C52 9 52 16 50.5 21H54.6V26H62V5Z",
        "M54 58C54.3 47.5 58 38.5 66.5 35.5C73.8 33 79 37.8 76.4 44.4C73.6 51.6 65 56.8 54 58ZM46 58C45.7 47.5 42 38.5 33.5 35.5C26.2 33 21 37.8 23.6 44.4C26.4 51.6 35 56.8 46 58ZM33 67.5C44 65 56 65 67 67.5",
    ],
];

/// What they all stand on but the pawn.
pub(crate) const SLAB: &str = "M27 76H73C77 76 79.5 79 79.5 82.5V87.5C79.5 88.6 78.6 89.5 77.5 89.5H22.5C21.4 89.5 20.5 88.6 20.5 87.5V82.5C20.5 79 23 76 27 76Z";

static LOOK: Mutex<Option<Look>> = Mutex::new(None);

/// How Sir has the board.
pub fn look() -> Look {
    let mut look = LOOK.lock().unwrap_or_else(|e| e.into_inner());
    look.get_or_insert_with(|| crate::kit::get(TOOL, "look").and_then(|kept| serde_json::from_value(kept).ok()).unwrap_or_default()).clone()
}

/// Sir wants it like this from now on.
pub fn set_look(new: Look) {
    *LOOK.lock().unwrap_or_else(|e| e.into_inner()) = Some(new);
    crate::chess::changed();
    crate::chess::aside(|| crate::chess::write_down("look", || Some(serde_json::json!(look()))));
}

impl Look {
    /// The light and the dark squares as they are painted.
    pub fn board(&self) -> [Color32; 2] {
        let t = holo::theme();
        self.squares.map_or([mix(t.void(), t.ink(), 0.17), mix(t.void(), t.ink(), 0.05)], |squares| squares.map(|[r, g, b]| Color32::from_rgb(r, g, b)))
    }

    /// The same with another board; black glass brings the pieces that are seen on it, and they go
    /// with it.
    pub fn on(self, board: &Board) -> Self {
        let pieces = match (self.glass(), board.squares.is_none()) {
            (_, true) => "Stark".into(),
            (true, _) if self.pieces == "Stark" => SETS[0].name.into(),
            _ => self.pieces.clone(),
        };
        Self { squares: board.squares, stuff: board.stuff, pieces, ..self }
    }

    pub fn is_on(&self, board: &Board) -> bool {
        (self.squares, self.stuff) == (board.squares, board.stuff)
    }

    /// Whether his theme's light stands on the board instead of paint.
    pub fn glass(&self) -> bool {
        self.squares.is_none()
    }

    /// How many seconds a piece is on its way.
    pub fn takes(&self) -> f32 {
        MOVES.iter().find(|(name, _)| *name == self.moves).unwrap_or(&MOVES[0]).1
    }

    fn set(&self) -> &'static Set {
        SETS.iter().find(|set| set.name == self.pieces).unwrap_or(&SETS[0])
    }

    /// The bare squares in `r`, `n` on a side, the upper left one light. (Painted ones are drawn;
    /// wood, stone and paper are a picture, made once for each `place`.)
    pub fn paint_squares(&self, p: &egui::Painter, r: Rect, n: usize, place: &str) {
        let cell = r.width() / n as f32;
        let picture = (self.stuff != Stuff::Paint && !self.glass()).then(|| {
            let from = format!("{:?} {:?}", self.squares, self.stuff);
            kept(p.ctx(), Id::new(("chess_squares", place)), from, || vec![squares_drawn(self, n, if n == 8 { 96 } else { 36 })])
        });
        let mut mesh = picture.as_ref().map_or_else(Mesh::default, |picture| Mesh::with_texture(picture[0].id()));
        let paint = self.board();
        for (x, y) in (0..n * n).map(|i| (i % n, i / n)) {
            let at = Rect::from_min_size(r.min + vec2(x as f32, y as f32) * cell, vec2(cell, cell));
            if picture.is_some() {
                // (A hair inside its own part of the picture: no colour of its neighbour.)
                let uv = Rect::from_min_size(pos2(x as f32, y as f32), vec2(1.0, 1.0)).shrink(0.01);
                mesh.add_rect_with_uv(at, Rect::from_min_max((uv.min.to_vec2() / n as f32).to_pos2(), (uv.max.to_vec2() / n as f32).to_pos2()), Color32::WHITE);
            } else {
                mesh.add_colored_rect(at, paint[(x + y) % 2]);
            }
        }
        p.add(Shape::mesh(mesh));
    }
}

/// The folder for the sets of Sir's own, opened before him; while there is none, one to fill.
pub fn open_own() {
    if crate::platform::hands_off() {
        return;
    }
    let folder = if own_sets().is_empty() { Path::new(OWN).join("My set") } else { OWN.into() };
    match std::fs::create_dir_all(&folder).and_then(|_| std::path::absolute(&folder)) {
        Ok(dir) => crate::gui::open_path(&dir.to_string_lossy(), false),
        Err(e) => tracing::warn!("[CHESS] No folder for his own pieces: {e}"),
    }
}

/// The names of the sets in `OWN`.
pub fn own_sets() -> Vec<String> {
    let mut sets: Vec<String> = std::fs::read_dir(OWN).into_iter().flatten().flatten().filter(|e| !pictures(&e.path()).is_empty()).filter_map(|e| e.file_name().into_string().ok()).collect();
    sets.sort();
    sets
}

/// The pictures of pieces in the folder `set`, by name.
fn pictures(set: &Path) -> Vec<(String, PathBuf)> {
    let files = std::fs::read_dir(set).into_iter().flatten().flatten().map(|e| e.path());
    let named = files.filter_map(|file| Some((file.file_stem()?.to_str()?.to_lowercase(), file)));
    named.filter(|(name, _)| matches!(name.as_bytes(), [b'w' | b'b', b'p' | b'n' | b'b' | b'r' | b'q' | b'k'])).collect()
}

// ----------------------------------------------------------------------------- the drawings ----

fn hex(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

/// The side of a grain, in points.
const GRAIN: usize = 256;

/// How far each point of a stuff is from its colour (out of 255), over the unit square; about as
/// much as on chess.com's boards.
fn grain(stuff: Stuff) -> Vec<f32> {
    let (pattern, much) = match stuff {
        Stuff::Wood => (Pattern::Wood, 9.0),
        Stuff::Burl => (Pattern::Marble, 14.0),
        Stuff::Marble => (Pattern::Marble, 7.0),
        Stuff::Stone => (Pattern::Concrete, 14.0),
        Stuff::Metal => (Pattern::Brushed, 7.0),
        Stuff::Paint | Stuff::Paper | Stuff::Print => (Pattern::Plain, 6.0),
    };
    let mut grey: Vec<f32> = if pattern == Pattern::Plain {
        (0..GRAIN * GRAIN).map(|i| fbm((i % GRAIN) as f32 / GRAIN as f32, (i / GRAIN) as f32 / GRAIN as f32, 9, 6, 7)).collect()
    } else {
        generate(pattern, 7, GRAIN as u32).albedo.rgba.chunks_exact(4).map(|c| 0.3 * f32::from(c[0]) + 0.59 * f32::from(c[1]) + 0.11 * f32::from(c[2])).collect()
    };
    let mean = grey.iter().sum::<f32>() / grey.len() as f32;
    let spread = (grey.iter().map(|g| (g - mean).powi(2)).sum::<f32>() / grey.len() as f32).sqrt().max(1e-6);
    grey.iter_mut().for_each(|g| *g = ((*g - mean) / spread).clamp(-2.5, 2.5) * much);
    grey
}

/// `n` by `n` squares of a board that is made of something, each `px` pixels wide and cut from
/// its own piece of it, the dark ones across the grain.
fn squares_drawn(look: &Look, n: usize, px: usize) -> ColorImage {
    /// So much of the grain is on one square.
    const CUT: usize = 96;
    let (paint, grain) = (look.board(), grain(look.stuff));
    let mut picture = ColorImage::new([n * px; 2], Color32::BLACK);
    for (i, pixel) in picture.pixels.iter_mut().enumerate() {
        let (x, y) = (i % (n * px), i / (n * px));
        let (square, dark) = ((x / px, y / px), (x / px + y / px) % 2 == 1);
        let (x, y) = if dark { (y % px, x % px) } else { (x % px, y % px) };
        let from = (square.0 * 149 + square.1 * 311, square.0 * 263 + square.1 * 97);
        let mut off = grain[(from.1 + y * CUT / px) % GRAIN * GRAIN + (from.0 + x * CUT / px) % GRAIN];
        // (A newspaper's dark squares are hatched.)
        if dark && look.stuff == Stuff::Print {
            off += if (x + y) * 24 / px % 4 < 2 { 46.0 } else { -46.0 };
        }
        let c = paint[usize::from(dark)];
        let tone = |c: u8| (f32::from(c) + off).clamp(0.0, 255.0) as u8;
        *pixel = Color32::from_rgb(tone(c.r()), tone(c.g()), tone(c.b()));
    }
    picture
}

/// A piece as a drawing of 100 by 100.
fn piece_drawn(kind: Kind, white: bool, set: &Set) -> String {
    let t = holo::theme();
    let glass = if white { [t.ink(), t.ink(), mix(t.ink(), t.void(), 0.3), t.void(), t.void()] } else { [mix(t.void(), t.ink(), 0.12), t.void(), t.void(), t.ink(), t.ink()] };
    let [light, fill, shade, line, inner] = set.tones.map_or(glass.map(hex), |tones| tones[usize::from(!white)].map(str::to_string));
    let ([outline, shaded, lines], wide) = (SHAPES[kind as usize], set.line);
    // (The lower edge of what it stands on is shaded, the upper one gleams.)
    let (slab, low, gleam) = if kind == Kind::Pawn { ("", "M24 85.4H70V90H24Z", "M29.6 78.4C28 80 27 81.6 26.6 83.4") } else { (SLAB, "M20 85.4H80V90H20Z", "M26.5 79.6H71") };
    let outline = format!("{outline}{slab}");
    let (body, deep) = if set.even {
        (format!(r##"<path d="{outline}" fill="{fill}"/>"##), 1.0)
    } else {
        (format!(r##"<linearGradient id="g" x1="0" x2="1" y1="0" y2="0.15"><stop offset="0" stop-color="{light}"/><stop offset="0.45" stop-color="{fill}"/><stop offset="1" stop-color="{shade}"/></linearGradient><path d="{outline}" fill="url(#g)"/>"##), 0.6)
    };
    let stroke = |path: &str, colour: &str| format!(r##"<path d="{path}" fill="none" stroke="{colour}" stroke-width="{wide}" stroke-linecap="round" stroke-linejoin="round"/>"##);
    format!(r##"<clipPath id="c"><path d="{outline}"/></clipPath>{body}<path clip-path="url(#c)" d="{shaded}{low}" fill="{shade}" opacity="{deep}"/>{}{}{}"##, stroke(gleam, &light), stroke(lines, &inner), stroke(&outline, &line))
}

/// A piece of a set of Sir's own, `px` pixels wide; none: its picture is not there.
fn own_piece(set: &Path, kind: Kind, white: bool, px: usize) -> Option<ColorImage> {
    let name = [if white { 'w' } else { 'b' }, ['p', 'n', 'b', 'r', 'q', 'k'][kind as usize]].iter().collect::<String>();
    let file = pictures(set).into_iter().find(|(of, _)| *of == name)?.1;
    if file.extension().is_some_and(|kind| kind.eq_ignore_ascii_case("svg")) {
        let tree = usvg::Tree::from_data(&std::fs::read(&file).ok()?, &usvg::Options::default()).ok()?;
        return Some(rendered(&tree, tree.size().width().max(tree.size().height()), px));
    }
    // (Its light is multiplied into it first: else a dark seam runs round it when it is made smaller.)
    let mut picture = image::open(&file).ok()?.to_rgba8();
    picture.pixels_mut().for_each(|p| (0..3).for_each(|c| p.0[c] = (u16::from(p.0[c]) * u16::from(p.0[3]) / 255) as u8));
    let picture = image::DynamicImage::ImageRgba8(picture).resize(px as u32, px as u32, image::imageops::FilterType::Lanczos3).to_rgba8();
    let mut square = image::RgbaImage::new(px as u32, px as u32);
    image::imageops::replace(&mut square, &picture, i64::from(px as u32 - picture.width()) / 2, i64::from(px as u32 - picture.height()) / 2);
    Some(ColorImage::from_rgba_premultiplied([px; 2], &square))
}

/// `drawing`, `size` by `size`, as a picture `px` pixels wide.
pub(crate) fn painted(drawing: &str, size: f32, px: usize) -> ColorImage {
    let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {size} {size}" width="{size}" height="{size}">{drawing}</svg>"#);
    usvg::Tree::from_str(&svg, &usvg::Options::default()).map_or_else(|_| ColorImage::example(), |tree| rendered(&tree, size, px))
}

fn rendered(tree: &usvg::Tree, size: f32, px: usize) -> ColorImage {
    let Some(mut picture) = tiny_skia::Pixmap::new(px as u32, px as u32) else { return ColorImage::example() };
    let scale = px as f32 / size;
    resvg::render(tree, tiny_skia::Transform::from_scale(scale, scale), &mut picture.as_mut());
    ColorImage::from_rgba_premultiplied([px; 2], picture.data())
}

/// The pictures of one `place`, painted by `paint` when `from` is no longer what they came from
/// (the old ones go: only one size of each is ever held).
fn kept(ctx: &egui::Context, place: Id, from: String, paint: impl FnOnce() -> Vec<ColorImage>) -> Arc<Vec<TextureHandle>> {
    let had = ctx.data(|d| d.get_temp::<(String, Arc<Vec<TextureHandle>>)>(place));
    if let Some((_, pictures)) = had.filter(|(of, _)| *of == from) {
        return pictures;
    }
    let pictures = Arc::new(paint().into_iter().map(|picture| ctx.load_texture("chess", picture, TextureOptions::LINEAR)).collect::<Vec<_>>());
    ctx.data_mut(|d| d.insert_temp(place, (from, pictures.clone())));
    pictures
}

/// The pieces for one `place` in the window, `px` pixels wide.
pub struct Pieces(Arc<Vec<TextureHandle>>);

const KINDS: [Kind; 6] = [Kind::Pawn, Kind::Knight, Kind::Bishop, Kind::Rook, Kind::Queen, Kind::King];

impl Pieces {
    pub fn new(ctx: &egui::Context, place: &str, look: &Look, px: f32) -> Self {
        let (t, set, px) = (holo::theme(), look.set(), (px.round() as usize).clamp(8, 512));
        let own = (set.name != look.pieces).then(|| PathBuf::from(OWN).join(&look.pieces));
        // (Pictures that come into the folder later are seen as well.)
        let changed = own.as_ref().and_then(|own| own.metadata().ok()?.modified().ok());
        let from = format!("{} {px} {:?} {changed:?}", look.pieces, [t.ink(), t.void()]);
        let drawn = |kind: Kind, white: bool| own.as_ref().and_then(|own| own_piece(own, kind, white, px)).unwrap_or_else(|| painted(&piece_drawn(kind, white, set), 100.0, px));
        Self(kept(ctx, Id::new(("chess_pieces", place)), from, || [true, false].iter().flat_map(|white| KINDS.map(|kind| drawn(kind, *white))).collect()))
    }

    pub fn paint(&self, p: &egui::Painter, r: Rect, kind: Kind, white: bool) {
        self.put(p, r, kind, white, 1.0, 0.0);
    }

    /// The same half gone (`alpha` under 1), or turned by an `angle` about its middle.
    pub fn put(&self, p: &egui::Painter, r: Rect, kind: Kind, white: bool, alpha: f32, angle: f32) {
        let mut mesh = Mesh::with_texture(self.0[kind as usize + if white { 0 } else { 6 }].id());
        mesh.add_rect_with_uv(r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE.gamma_multiply(alpha));
        mesh.rotate(egui::emath::Rot2::from_angle(angle), r.center());
        p.add(Shape::mesh(mesh));
    }
}

/// What Sir draws on the board: an arrow from one square to another, or (both the same) a square
/// in colour; which of `INKS`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    pub from: u8,
    pub to: u8,
    pub ink: usize,
}

/// Orange, green, red, blue: as they come, and with Shift, Ctrl and Alt (a square's own colour is
/// the red one, and Ctrl's the orange); each as an arrow's and as a square's, which stands on it
/// at 0.8.
pub const INKS: [[Color32; 2]; 4] = [
    [Color32::from_rgb(255, 170, 0), Color32::from_rgb(255, 170, 0)],
    [Color32::from_rgb(159, 207, 63), Color32::from_rgb(172, 206, 89)],
    [Color32::from_rgb(248, 85, 63), Color32::from_rgb(235, 97, 80)],
    [Color32::from_rgb(72, 193, 249), Color32::from_rgb(82, 176, 220)],
];

/// The arrows of `marks` over the whole board, `px` pixels wide; `at` is where the middle of a
/// square stands, in squares from the upper left corner.
pub fn arrows(p: &egui::Painter, r: Rect, marks: &[Mark], px: f32, at: impl Fn(u8) -> egui::Vec2) {
    let arrows: Vec<&Mark> = marks.iter().filter(|m| m.from != m.to).collect();
    if arrows.is_empty() {
        return;
    }
    let drawing: String = arrows
        .iter()
        .map(|m| {
            let (from, to) = (at(m.from), at(m.to));
            let way = to - from;
            // (A knight's goes round its corner, the long way first.)
            let corner = match (way.x.abs() + way.y.abs(), way.x.abs() > way.y.abs()) {
                (3.0, true) if way.y != 0.0 => vec2(to.x, from.y),
                (3.0, false) if way.x != 0.0 => vec2(from.x, to.y),
                _ => from,
            };
            let (first, last) = (if corner == from { way } else { corner - from }.normalized(), (to - corner).normalized());
            let (start, neck, side) = (from + first * 0.36, to - last * 0.36, last.rot90());
            let bend = if corner == from { String::new() } else { format!("L{} {}", corner.x, corner.y) };
            let (a, b) = (neck + side * 0.26, neck - side * 0.26);
            let colour = hex(INKS[m.ink % INKS.len()][0]);
            format!(
                r#"<g opacity="0.64"><path d="M{} {}{bend}L{} {}" fill="none" stroke="{colour}" stroke-width="0.22" stroke-linejoin="miter"/><path d="M{} {}L{} {}L{} {}Z" fill="{colour}"/></g>"#,
                start.x, start.y, neck.x + last.x * 0.01, neck.y + last.y * 0.01, a.x, a.y, to.x, to.y, b.x, b.y
            )
        })
        .collect();
    let px = (px.round() as usize).clamp(64, 4096);
    let picture = kept(p.ctx(), Id::new("chess_arrows"), format!("{px} {drawing}"), || vec![painted(&drawing, 8.0, px)]);
    p.image(picture[0].id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every piece of every set is drawn whole, White's and Black's stand apart, and what was
    /// kept by an older version, or by nobody, is a board all the same.
    #[test]
    fn the_pieces_are_drawn_and_the_look_is_kept() {
        for set in &SETS {
            let light = |white: bool| {
                KINDS.map(|kind| {
                    let picture = painted(&piece_drawn(kind, white, set), 100.0, 48);
                    let inked: Vec<&Color32> = picture.pixels.iter().filter(|c| c.a() > 200).collect();
                    assert!((300..1_600).contains(&inked.len()), "{} {kind:?}: {} of {} pixels", set.name, inked.len(), picture.pixels.len());
                    let edge = (0..48).flat_map(|i| [picture.pixels[i], picture.pixels[47 * 48 + i], picture.pixels[i * 48], picture.pixels[i * 48 + 47]]);
                    assert!(edge.into_iter().all(|c| c.a() == 0), "{} {kind:?} stands over its square's edge", set.name);
                    inked.iter().map(|c| u32::from(c.g())).sum::<u32>() / inked.len() as u32
                })
            };
            for (white, black) in light(true).into_iter().zip(light(false)) {
                assert!(white > black + 40, "{}: {white} beside {black}", set.name);
            }
        }
        assert_eq!(serde_json::from_str::<Look>("{}").unwrap(), Look::default());
        let own = Look { squares: Some([[1, 2, 3], [4, 5, 6]]), stuff: Stuff::Marble, pieces: "Wood".into(), names: false, ..Look::default() };
        assert_eq!(serde_json::from_value::<Look>(serde_json::json!(own)).unwrap(), own);
        let gone = serde_json::from_str::<Look>(r#"{"pieces":"gone","moves":"gone"}"#).unwrap();
        assert_eq!((gone.set().name, gone.takes()), ("Clean", 0.18));
    }

    /// Each board has its two colours on average, whatever it is made of, and grain only where it
    /// is made of something.
    #[test]
    fn every_board_has_its_colours() {
        for board in BOARDS.iter().filter(|board| board.squares.is_some()) {
            let look = Look::default().on(board);
            assert!(look.is_on(board));
            if board.stuff == Stuff::Paint {
                continue;
            }
            let picture = squares_drawn(&look, 8, 24);
            for (i, wanted) in board.squares.unwrap().iter().enumerate() {
                let of: Vec<&Color32> = picture.pixels.iter().enumerate().filter(|(at, _)| (at % 192 / 24 + at / 192 / 24) % 2 == i).map(|(_, c)| c).collect();
                let mean = |tone: fn(&Color32) -> u8| of.iter().map(|c| f32::from(tone(c))).sum::<f32>() / of.len() as f32;
                for (got, wanted) in [mean(Color32::r), mean(Color32::g), mean(Color32::b)].into_iter().zip(wanted) {
                    assert!((got - f32::from(*wanted)).abs() < 5.0, "{}: {got} for {wanted}", board.name);
                }
                let most = of.iter().map(|c| c.g()).max().unwrap() - of.iter().map(|c| c.g()).min().unwrap();
                assert!(most > 8, "{} is flat", board.name);
            }
        }
    }

    /// Twelve pictures in a folder are a set: whatever their size, whole and with clean edges; a
    /// piece without one is drawn.
    #[test]
    fn a_set_of_his_own_stands_on_the_board() {
        let dir = std::env::temp_dir().join(format!("jai-chess-pieces-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        image::RgbaImage::from_fn(60, 30, |x, _| image::Rgba([200, 10, 10, if x < 30 { 255 } else { 0 }])).save(dir.join("wK.png")).unwrap();
        std::fs::write(dir.join("bq.svg"), r##"<svg xmlns="http://www.w3.org/2000/svg" width="45" height="45"><rect width="45" height="45" fill="#0a0ac8"/></svg>"##).unwrap();
        let king = own_piece(&dir, Kind::King, true, 40).expect("the king's picture");
        assert_eq!((king.size, king[(5, 20)], king[(5, 2)], king[(35, 20)]), ([40, 40], Color32::from_rgb(200, 10, 10), Color32::TRANSPARENT, Color32::TRANSPARENT));
        let queen = own_piece(&dir, Kind::Queen, false, 40).expect("the queen's drawing");
        assert_eq!((queen[(0, 0)], queen[(39, 39)]), (Color32::from_rgb(10, 10, 200), Color32::from_rgb(10, 10, 200)));
        assert!(own_piece(&dir, Kind::Pawn, true, 40).is_none());
        // (What is no piece's picture makes no set.)
        std::fs::write(dir.join("notes.txt"), "").unwrap();
        assert_eq!((pictures(&dir).len(), pictures(&dir.join("wK.png")).len()), (2, 0));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
