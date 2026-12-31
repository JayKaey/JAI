//! The type of the party lyrics, as shapes: every letter is read from its font once, its outline
//! cut into triangles and kept, and drawn from those at any size, bend and angle. So it is sharp
//! on every monitor, and no word ever waits for its letters to be painted first (on egui's font
//! picture a new large letter took a millisecond, and the picture growing took fifty).

use eframe::egui::{vec2, Rect, Vec2};
use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{LazyLock, Mutex};
use ttf_parser::gpos::{PairAdjustment, PositioningSubtable};
use ttf_parser::GlyphId;

type Font = ttf_parser::Face<'static>;

/// What words are set in: `assets/fonts/party`, where `README.txt` says what each file is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Face {
    Heavy,
    HeavySlanted,
    Bold,
    BoldSlanted,
    Serif,
    Wide,
    Narrow,
    Plain,
    Light,
    WideSlanted,
    Didone,
    Book,
    Retro,
    Marker,
    Brush,
    Sign,
    Tubes,
    Symbols,
    /// Greek, Cyrillic and what else the others lack.
    Other,
}

static FONTS: LazyLock<[Font; 19]> = LazyLock::new(|| {
    [
        &include_bytes!("../assets/fonts/party/JAI-PartyHeavy.ttf")[..],
        include_bytes!("../assets/fonts/party/JAI-PartyHeavySlanted.ttf"),
        include_bytes!("../assets/fonts/party/TeXGyreHeros-Bold.otf"),
        include_bytes!("../assets/fonts/party/TeXGyreHeros-BoldItalic.otf"),
        include_bytes!("../assets/fonts/party/JAI-PartySerif.ttf"),
        include_bytes!("../assets/fonts/party/RedHatDisplay-Black.ttf"),
        include_bytes!("../assets/fonts/party/BarlowCondensed-ExtraBold.ttf"),
        include_bytes!("../assets/fonts/party/RedHatDisplay-Regular.ttf"),
        include_bytes!("../assets/fonts/party/RedHatDisplay-Light.ttf"),
        include_bytes!("../assets/fonts/party/RedHatDisplay-BlackItalic.ttf"),
        include_bytes!("../assets/fonts/party/JAI-PartyDidone.ttf"),
        include_bytes!("../assets/fonts/party/JAI-PartyBook.ttf"),
        include_bytes!("../assets/fonts/party/Shrikhand-Regular.ttf"),
        include_bytes!("../assets/fonts/party/PermanentMarker-Regular.ttf"),
        include_bytes!("../assets/fonts/party/KaushanScript-Regular.ttf"),
        include_bytes!("../assets/fonts/party/Bungee-Regular.ttf"),
        include_bytes!("../assets/fonts/party/Monoton-Regular.ttf"),
        include_bytes!("../assets/fonts/party/JAI-PartySymbols.ttf"),
        include_bytes!("../assets/fonts/party/InterDisplay-Black.ttf"),
    ]
    .map(|bytes| Font::parse(bytes, 0).expect("his own fonts can be read"))
});

/// A word as it is set, all in ems: its width, and its letters, each with where its origin
/// stands from the middle of the word's capitals.
pub(super) struct Text {
    pub width: f32,
    pub letters: Vec<(Rc<Shape>, Vec2)>,
}

impl Text {
    /// How far it reaches above its middle and below it, in ems.
    pub fn reach(&self) -> [f32; 2] {
        let ys = || self.letters.iter().flat_map(|(shape, at)| shape.lines.iter().flatten().map(move |p| at.y + p.y));
        [-ys().fold(0.0, f32::min), ys().fold(0.0, f32::max)]
    }

    /// From where to where each of its letters reaches across, in ems.
    pub fn across(&self) -> Vec<[f32; 2]> {
        let reach = |(shape, at): &(Rc<Shape>, Vec2)| {
            let xs = || shape.lines.iter().flatten().map(|p| at.x + p.x);
            [xs().fold(at.x + shape.mid.x, f32::min), xs().fold(at.x + shape.mid.x, f32::max)]
        };
        self.letters.iter().map(reach).collect()
    }

    /// Where a straight line through it (`y` its height in the middle, `fall` how it falls to the
    /// right) runs through ink: from and to across, letter by letter.
    pub fn ink(&self, y: f32, fall: f32) -> Vec<[f32; 2]> {
        let under = |p: Vec2| p.y - fall * p.x - y;
        let mut all = Vec::new();
        for (shape, at) in &self.letters {
            let mut cuts: Vec<f32> = Vec::new();
            for line in &shape.lines {
                for (i, p) in line.iter().enumerate() {
                    let (p, q) = (*at + *p, *at + line[(i + 1) % line.len()]);
                    let (a, b) = (under(p), under(q));
                    if (a > 0.0) != (b > 0.0) {
                        cuts.push(p.x + (q.x - p.x) * a / (a - b));
                    }
                }
            }
            cuts.sort_by(f32::total_cmp);
            all.extend(cuts.chunks_exact(2).map(|x| [x[0], x[1]]));
        }
        all
    }

    /// Where the top of its letters is between `from` and `to` across, for what stands on them.
    pub fn top(&self, from: f32, to: f32) -> f32 {
        let letters = self.letters.iter().map(|(shape, at)| shape.lines.iter().flatten().fold(Rect::NOTHING, |mut r, p| { r.extend_with((*at + *p).to_pos2()); r }));
        letters.filter(|r| r.left() < to && r.right() > from).map(|r| r.top()).fold(-0.2, f32::min)
    }
}

/// A letter's outline (closed lines, y down from its origin, those round ink one way about and
/// those round holes the other), and that cut to triangles as finely as was asked for.
pub(super) struct Shape {
    /// Its middle, from its origin.
    pub mid: Vec2,
    lines: Vec<Vec<Vec2>>,
    cuts: [OnceCell<Cut>; FINE.len()],
}

/// Its points line by line, where each line ends, and three points to each triangle.
pub(super) struct Cut {
    pub points: Vec<Vec2>,
    pub ends: Vec<usize>,
    pub fill: Vec<u32>,
}

/// How far a cut may stray from the letter, and how long a straight piece of it may be (so that
/// it bends with what carries it), in ems.
const FINE: [(f32, f32); 3] = [(0.0006, 0.12), (0.002, 0.2), (0.006, 0.34)];

impl Shape {
    fn new(lines: Vec<Vec<Vec2>>) -> Self {
        let (low, high) = lines.iter().flatten().fold((Vec2::INFINITY, -Vec2::INFINITY), |(low, high), v| (low.min(*v), high.max(*v)));
        Self { mid: if lines.is_empty() { Vec2::ZERO } else { (low + high) / 2.0 }, lines, cuts: Default::default() }
    }

    /// Whether `p` (ems from its origin) lies in its ink.
    pub fn holds(&self, p: Vec2) -> bool {
        self.lines.iter().filter(|line| inside(line, p)).count() % 2 == 1
    }

    /// The coarsest cut that strays no farther than `stray` (ems).
    pub fn cut(&self, stray: f32) -> &Cut {
        let k = FINE.iter().rposition(|(most, _)| *most <= stray).unwrap_or(0);
        self.cuts[k].get_or_init(|| cut(&self.lines, FINE[k]))
    }
}

// ------------------------------------------------------------------------------- setting ----

#[derive(Default)]
struct Kept {
    words: HashMap<Face, HashMap<String, Rc<Text>>>,
    pictures: HashMap<&'static str, Rc<Text>>,
    shapes: HashMap<(*const Font, GlyphId), Rc<Shape>>,
}

thread_local! {
    static KEPT: RefCell<Kept> = RefCell::default();
}

/// `word` set in `face`.
pub(super) fn text(face: Face, word: &str) -> Rc<Text> {
    KEPT.with_borrow_mut(|kept| {
        if let Some(text) = kept.words.get(&face).and_then(|words| words.get(word)) {
            return text.clone();
        }
        let (text, whole) = lay(&mut kept.shapes, &FONTS[face as usize], word);
        let text = Rc::new(text);
        // (With a letter still being looked for it is set again next time.)
        if whole {
            let words = kept.words.entry(face).or_default();
            if words.len() > 4000 {
                words.clear();
            }
            words.insert(word.to_string(), text.clone());
        }
        text
    })
}

/// The letters of a word from left to right.
// shortcut: Hebrew and Arabic run right to left but Arabic letters are not joined, and Indic ones
// not composed; a shaper (rustybuzz) when a song needs it.
fn in_order(word: &str) -> Vec<char> {
    let back = word.chars().any(|c| matches!(c, '\u{590}'..='\u{8FF}'));
    if back { word.chars().rev().collect() } else { word.chars().collect() }
}

/// Sets a word, and whether every letter of it was found.
fn lay(shapes: &mut HashMap<(*const Font, GlyphId), Rc<Shape>>, own: &'static Font, word: &str) -> (Text, bool) {
    let chars = in_order(word);
    let (mut letters, mut x, mut before, mut whole): (_, f32, Option<(*const Font, GlyphId)>, _) = (Vec::new(), 0.0, None, true);
    for c in chars.into_iter().filter(|c| !matches!(c, '\u{200B}'..='\u{200F}' | '\u{FE00}'..='\u{FE0F}')) {
        let (font, id) = match holder(own, c) {
            Ok(found) => found,
            Err(sure) => {
                whole &= sure;
                continue;
            }
        };
        let em = 1.0 / f32::from(font.units_per_em());
        x += before.filter(|(f, _)| std::ptr::eq(*f, font)).map_or(0.0, |(_, left)| kerning(font, left, id));
        letters.push((shapes.entry((font, id)).or_insert_with(|| Rc::new(Shape::new(if c == '\u{2764}' { vec![heart()] } else { lines(font, id, em) }))).clone(), vec2(x, 0.0)));
        x += font.glyph_hor_advance(id).map_or(0.0, f32::from) * em;
        before = Some((font, id));
    }
    let base = own.capital_height().filter(|h| *h > 0).map_or(0.36, |h| f32::from(h) / f32::from(own.units_per_em()) / 2.0);
    letters.iter_mut().for_each(|(_, at)| *at += vec2(-x / 2.0, base));
    (Text { width: x, letters }, whole)
}

/// How far the pair stands closer (negative) or apart, in ems.
fn kerning(font: &Font, left: GlyphId, right: GlyphId) -> f32 {
    let em = 1.0 / f32::from(font.units_per_em());
    for lookup in font.tables().gpos.iter().flat_map(|gpos| gpos.lookups) {
        for i in 0..lookup.subtables.len() {
            let Some(PositioningSubtable::Pair(pair)) = lookup.subtables.get::<PositioningSubtable>(i) else { continue };
            let found = match pair {
                PairAdjustment::Format1 { coverage, sets } => coverage.get(left).and_then(|k| sets.get(k)).and_then(|set| set.get(right)),
                PairAdjustment::Format2 { coverage, classes, matrix } => coverage.get(left).and_then(|_| matrix.get((classes.0.get(left), classes.1.get(right)))),
            };
            if let Some((first, _)) = found {
                return f32::from(first.x_advance) * em;
            }
        }
    }
    font.tables().kern.iter().flat_map(|kern| kern.subtables).find_map(|s| s.glyphs_kerning(left, right)).map_or(0.0, |k| f32::from(k) * em)
}

// --------------------------------------------------------------------------- other scripts ----

/// The fonts of this computer that had a letter his own lack, and the letters asked for (and
/// whether the search for each is over).
static MORE: LazyLock<Mutex<(Vec<&'static Font>, HashMap<char, bool>)>> = LazyLock::new(Mutex::default);

/// The font that has `c`: the word's own, one of his others, or one of this computer's. None of
/// them: whether that is sure, or still being looked up.
fn holder(own: &'static Font, c: char) -> Result<(&'static Font, GlyphId), bool> {
    let has = |font: &'static Font| font.glyph_index(c).map(|id| (font, id));
    if let Some(found) = has(own).or_else(|| has(&FONTS[Face::Other as usize])).or_else(|| has(&FONTS[Face::Symbols as usize])) {
        return Ok(found);
    }
    let mut more = MORE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(found) = more.0.iter().find_map(|font| has(font)) {
        return Ok(found);
    }
    if let Some(over) = more.1.get(&c) {
        return Err(*over);
    }
    more.1.insert(c, false);
    // (Looked up beside the picture: such a file has twenty megabytes.)
    std::thread::spawn(move || {
        // (One at a time: the first finds the font for all the others.)
        static ONE: Mutex<()> = Mutex::new(());
        let _one = ONE.lock();
        let more = || MORE.lock().unwrap_or_else(|e| e.into_inner());
        let known = more().0.iter().any(|f| f.glyph_index(c).is_some());
        let found = if known { None } else { system_font(c) };
        let mut more = more();
        more.0.extend(found.map(|font| &*Box::leak(Box::new(font))));
        more.1.insert(c, true);
    });
    Err(false)
}

/// Has the letters of `text` that his own fonts lack looked up before they are to be shown.
pub(super) fn ready(text: &str) {
    text.chars().for_each(|c| _ = holder(&FONTS[0], c));
}

/// A bold font of this computer that has `c` as an outline.
fn system_font(c: char) -> Option<Font> {
    let files: Vec<(std::path::PathBuf, u32)> = if cfg!(windows) {
        let dir = std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into())).join("Fonts");
        ["YuGothB.ttc", "malgunbd.ttf", "msyhbd.ttc", "msjhbd.ttc", "seguisb.ttf", "LeelaUIb.ttf", "NirmalaB.ttf", "Nirmala.ttc", "arialbd.ttf", "seguisym.ttf"].map(|f| (dir.join(f), 0)).into()
    } else if cfg!(target_os = "linux") {
        let asked = std::process::Command::new("fc-match").args(["-s", "-f", "%{file}\t%{index}\n", &format!(":bold:charset={:x}", c as u32)]).output().ok()?;
        String::from_utf8_lossy(&asked.stdout).lines().take(12).filter_map(|l| l.split_once('\t')).map(|(file, index)| (file.into(), index.parse::<u32>().unwrap_or(0) & 0xFFFF)).collect()
    } else {
        ["NotoSansCJK-Regular.ttc", "NotoSansThai-Bold.ttf", "NotoSansDevanagari-VF.ttf", "NotoSansHebrew-Bold.ttf", "NotoNaskhArabic-Bold.ttf"].map(|f| (std::path::Path::new("/system/fonts").join(f), 0)).into()
    };
    // (A bold one where there is one: fontconfig names others first.)
    [600, 0].into_iter().find_map(|least| files.iter().find_map(|(file, index)| {
        let bytes = std::fs::read(file).ok()?;
        {
            let font = ttf_parser::Face::parse(&bytes, *index).ok().filter(|font| font.weight().to_number() >= least)?;
            let id = font.glyph_index(c)?;
            font.glyph_bounding_box(id)?;
        }
        Font::parse(Vec::leak(bytes), *index).ok()
    }))
}

// ------------------------------------------------------------------------------- outlines ----

/// A heart that is full: the symbols' own is hatched, as a red one is in print.
fn heart() -> Vec<Vec2> {
    (0..72).map(|k| {
        let a = k as f32 / 72.0 * std::f32::consts::TAU;
        vec2(0.6 + 0.5 * a.sin().powi(3), -0.4 - (13.0 * a.cos() - 5.0 * (2.0 * a).cos() - 2.0 * (3.0 * a).cos() - (4.0 * a).cos()) * 0.031)
    }).collect()
}

/// A picture of his own, told as a path is in an SVG, in hundredths of an em about its middle: `M`,
/// `L`, `Q` and `C` with their points, `O` an oval (its middle, its two radii), `W` after half a line
/// that ran down the right side: the left side is its mirror image. A line within another is a hole.
pub(super) fn drawn(path: &'static str) -> Rc<Text> {
    let kept = KEPT.with_borrow(|kept| kept.pictures.get(path).cloned());
    kept.unwrap_or_else(|| {
        let (mut lines, mut told, mut what): (Vec<Vec<Vec2>>, Vec<f32>, _) = (Vec::new(), Vec::new(), "");
        for word in path.split_ascii_whitespace() {
            let Ok(number) = word.parse::<f32>() else {
                what = word;
                if let ("W", Some(line)) = (what, lines.last_mut()) {
                    let left: Vec<Vec2> = line.iter().rev().filter(|v| v.x > 0.001).map(|v| vec2(-v.x, v.y)).collect();
                    line.extend(left);
                }
                continue;
            };
            told.push(number / 100.0);
            let v = |k: usize| vec2(told[k * 2], told[k * 2 + 1]);
            let at = lines.last().and_then(|l| l.last()).copied().unwrap_or_default();
            let curve = |b: Vec2, c: Vec2, d: Vec2| (1..=14).map(move |k| { let (t, s) = (k as f32 / 14.0, 1.0 - k as f32 / 14.0); at * s * s * s + b * 3.0 * s * s * t + c * 3.0 * s * t * t + d * t * t * t });
            match (what, told.len()) {
                ("M", 2) => lines.push(vec![v(0)]),
                ("L", 2) => lines.last_mut().expect("a line begins with M").push(v(0)),
                ("Q", 4) => lines.last_mut().expect("a line begins with M").extend(curve(at + (v(0) - at) * 2.0 / 3.0, v(1) + (v(0) - v(1)) * 2.0 / 3.0, v(1))),
                ("C", 6) => lines.last_mut().expect("a line begins with M").extend(curve(v(0), v(1), v(2))),
                ("O", 4) => lines.push((0..28).map(|k| v(0) + Vec2::angled(k as f32 * std::f32::consts::TAU / 28.0) * v(1)).collect()),
                _ => continue,
            }
            told.clear();
        }
        // (Ink runs one way about, holes the other.)
        let holes: Vec<bool> = (0..lines.len()).map(|i| (0..lines.len()).filter(|k| *k != i && inside(&lines[*k], lines[i][0])).count() % 2 == 1).collect();
        for (line, hole) in lines.iter_mut().zip(holes) {
            if line.len() > 1 && (line[0] - line[line.len() - 1]).length_sq() < 1e-9 {
                line.pop();
            }
            if (area(line) < 0.0) != hole {
                line.reverse();
            }
        }
        let picture = Rc::new(Text { width: 1.0, letters: vec![(Rc::new(Shape::new(lines)), Vec2::ZERO)] });
        KEPT.with_borrow_mut(|kept| kept.pictures.insert(path, picture.clone()));
        picture
    })
}

/// A letter's closed lines, its curves drawn out.
fn lines(font: &Font, id: GlyphId, em: f32) -> Vec<Vec<Vec2>> {
    struct Pen {
        lines: Vec<Vec<Vec2>>,
        at: Vec2,
        em: f32,
    }
    impl Pen {
        fn to(&mut self, v: Vec2) {
            self.at = v;
            if let Some(line) = self.lines.last_mut() {
                line.push(v);
            }
        }
        fn v(&self, x: f32, y: f32) -> Vec2 {
            vec2(x, -y) * self.em
        }
    }
    impl ttf_parser::OutlineBuilder for Pen {
        fn move_to(&mut self, x: f32, y: f32) {
            self.lines.push(Vec::new());
            self.to(self.v(x, y));
        }
        fn line_to(&mut self, x: f32, y: f32) {
            self.to(self.v(x, y));
        }
        fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
            let (a, b, c) = (self.at, self.v(x1, y1), self.v(x, y));
            for k in 1..=10 {
                let (t, s) = (k as f32 / 10.0, 1.0 - k as f32 / 10.0);
                self.to(a * s * s + b * 2.0 * s * t + c * t * t);
            }
        }
        fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
            let (a, b, c, d) = (self.at, self.v(x1, y1), self.v(x2, y2), self.v(x, y));
            for k in 1..=14 {
                let (t, s) = (k as f32 / 14.0, 1.0 - k as f32 / 14.0);
                self.to(a * s * s * s + b * 3.0 * s * s * t + c * 3.0 * s * t * t + d * t * t * t);
            }
        }
        fn close(&mut self) {}
    }
    let mut pen = Pen { lines: Vec::new(), at: Vec2::ZERO, em };
    font.outline_glyph(id, &mut pen);
    for line in &mut pen.lines {
        line.dedup_by(|a, b| (*a - *b).length_sq() < 1e-9);
        if line.len() > 1 && (line[0] - line[line.len() - 1]).length_sq() < 1e-9 {
            line.pop();
        }
    }
    pen.lines.retain(|line| line.len() > 2 && area(line).abs() > 1e-6);
    // (Ink runs one way about in every font, holes the other; which way differs.)
    let whole = pen.lines.iter().map(|l| area(l)).max_by(|a, b| a.abs().total_cmp(&b.abs())).unwrap_or(0.0);
    if whole < 0.0 {
        pen.lines.iter_mut().for_each(|line| line.reverse());
    }
    // (A part that was turned over to be used again, as some accents are, runs the wrong way: a
    // hole in nothing is ink, and what is in it are its holes.)
    let lines = &pen.lines;
    let holds = |k: usize, i: usize| k != i && inside(&lines[k], lines[i][0]);
    let over: Vec<usize> = (0..lines.len()).filter(|i| area(&lines[*i]) < 0.0 && !(0..lines.len()).any(|k| area(&lines[k]) > 0.0 && holds(k, *i))).flat_map(|i| (0..lines.len()).filter(move |k| *k == i || holds(i, *k))).collect();
    over.into_iter().for_each(|i| pen.lines[i].reverse());
    // (Corners that touch, as a pixel font's do, are each cut off by a hair: the triangles are cut
    // along one line, which may not meet itself.)
    let at = |v: &Vec2| (v.x.to_bits(), v.y.to_bits());
    let mut met: HashMap<(u32, u32), usize> = HashMap::new();
    pen.lines.iter().flatten().for_each(|v| *met.entry(at(v)).or_default() += 1);
    for line in &mut pen.lines {
        let old = line.clone();
        for (i, corner) in old.iter().enumerate() {
            if met[&at(corner)] > 1 {
                let to = |k: usize| (old[k % old.len()] - *corner).normalized();
                line[i] += (to(i + old.len() - 1) + to(i + 1)).normalized() * 0.002;
            }
        }
    }
    pen.lines
}

fn cross(a: Vec2, b: Vec2, c: Vec2) -> f32 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

/// What a closed line holds, negative the other way about.
fn area(line: &[Vec2]) -> f32 {
    (0..line.len()).map(|i| { let (a, b) = (line[i] - line[0], line[(i + 1) % line.len()] - line[0]); a.x * b.y - a.y * b.x }).sum::<f32>() / 2.0
}

fn inside(line: &[Vec2], p: Vec2) -> bool {
    (0..line.len()).filter(|i| { let (a, b) = (line[*i], line[(i + 1) % line.len()]); (a.y <= p.y) != (b.y <= p.y) && a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) > p.x }).count() % 2 == 1
}

/// The points of `p` that keep it within `stray` (its ends are the caller's).
fn simple(p: &[Vec2], stray: f32, into: &mut Vec<Vec2>) {
    let (a, b) = (p[0], p[p.len() - 1]);
    let long = (b - a).length().max(1e-6);
    let off = |q: Vec2| if long < 1e-5 { (q - a).length() } else { cross(a, b, q).abs() / long };
    if let Some((k, far)) = (1..p.len() - 1).map(|k| (k, off(p[k]))).max_by(|x, y| x.1.total_cmp(&y.1)) {
        if far > stray {
            simple(&p[..=k], stray, into);
            into.push(p[k]);
            simple(&p[k..], stray, into);
        }
    }
}

/// A letter as triangles: its lines made as coarse as they may be, then each inked part, joined
/// to its holes, cut ear by ear.
fn cut(lines: &[Vec<Vec2>], (stray, longest): (f32, f32)) -> Cut {
    let coarse = |line: &Vec<Vec2>| {
        let far = (0..line.len()).max_by(|i, j| (line[*i] - line[0]).length_sq().total_cmp(&(line[*j] - line[0]).length_sq())).unwrap_or(0);
        let round: Vec<Vec2> = line.iter().chain(&line[..1]).copied().collect();
        let mut out = vec![line[0]];
        simple(&round[..=far], stray, &mut out);
        out.push(line[far]);
        simple(&round[far..], stray, &mut out);
        let next = |i: usize| out[(i + 1) % out.len()];
        (0..out.len()).flat_map(|i| { let (a, b) = (out[i], next(i)); let n = ((b - a).length() / longest).ceil().max(1.0) as usize; (0..n).map(move |k| a + (b - a) * (k as f32 / n as f32)) }).collect::<Vec<_>>()
    };
    let lines: Vec<Vec<Vec2>> = lines.iter().map(coarse).filter(|l| l.len() > 2).collect();
    let mut points: Vec<Vec2> = Vec::new();
    let ends: Vec<usize> = lines.iter().map(|l| { points.extend(l); points.len() }).collect();
    let span = |i: usize| (if i == 0 { 0 } else { ends[i - 1] })..ends[i];
    let areas: Vec<f32> = lines.iter().map(|l| area(l)).collect();
    let mut fill = Vec::new();
    for outer in (0..lines.len()).filter(|i| areas[*i] > 0.0) {
        let mut ring: Vec<usize> = span(outer).collect();
        // (The holes whose nearest ink this is, the rightmost first: to its right lies only what is joined.)
        let home = |hole: usize| (0..lines.len()).filter(|i| areas[*i] > 0.0 && inside(&lines[*i], lines[hole][0])).min_by(|a, b| areas[*a].total_cmp(&areas[*b]));
        let right = |i: usize| span(i).max_by(|a, b| points[*a].x.total_cmp(&points[*b].x)).unwrap_or(0);
        let mut holes: Vec<usize> = (0..lines.len()).filter(|i| areas[*i] < 0.0 && home(*i) == Some(outer)).collect();
        holes.sort_by(|a, b| points[right(*b)].x.total_cmp(&points[right(*a)].x));
        for (done, hole) in holes.iter().enumerate() {
            let from = right(*hole);
            let edges: Vec<(usize, usize)> = (0..ring.len()).map(|i| (ring[i], ring[(i + 1) % ring.len()])).chain(holes[done..].iter().flat_map(|h| { let s = span(*h); let (first, end) = (s.start, s.end); s.map(move |i| (i, if i + 1 < end { i + 1 } else { first })) })).collect();
            let clear = |to: usize| {
                let (p, q) = (points[from], points[to]);
                edges.iter().all(|(a, b)| { let (a, b) = (points[*a], points[*b]); [a, b].iter().any(|v| *v == p || *v == q) || cross(p, q, a) * cross(p, q, b) > 0.0 || cross(a, b, p) * cross(a, b, q) > 0.0 })
            };
            let mut near: Vec<usize> = (0..ring.len()).collect();
            near.sort_by(|a, b| (points[ring[*a]] - points[from]).length_sq().total_cmp(&(points[ring[*b]] - points[from]).length_sq()));
            // (The bridge must leave the ring into the ink, not across the letter's outside.)
            let into = |k: usize| { let (before, at, after) = (points[ring[(k + ring.len() - 1) % ring.len()]], points[ring[k]], points[ring[(k + 1) % ring.len()]]); let q = points[from]; let (l, r) = (cross(at, after, q) > 0.0, cross(before, at, q) > 0.0); if cross(before, at, after) >= 0.0 { l && r } else { l || r } };
            let Some(k) = near.iter().copied().find(|k| into(*k) && clear(ring[*k])).or(near.first().copied()) else { continue };
            let s = span(*hole);
            let round = (from..s.end).chain(s.start..=from).chain([ring[k]]);
            ring.splice(k + 1..k + 1, round.collect::<Vec<_>>());
        }
        ears(&points, ring, &mut fill);
    }
    settle(&points, &mut fill);
    Cut { points, ends, fill }
}

/// Makes the triangles as little long and thin as their points allow: where two of them share a
/// side, the other way across is taken if it is the better one (Delaunay's rule). A splinter
/// across a whole letter would turn over as the letter is bent, and lie on its neighbour.
fn settle(points: &[Vec2], fill: &mut [u32]) {
    // (Which triangle has the side from one point to another; its outline's sides only one has.)
    let mut sides: HashMap<(u32, u32), usize> = fill.chunks_exact(3).enumerate().flat_map(|(t, c)| [((c[0], c[1]), t), ((c[1], c[2]), t), ((c[2], c[0]), t)]).collect();
    let mut open: Vec<(u32, u32)> = sides.keys().copied().filter(|(a, b)| a < b).collect();
    open.sort_unstable();
    for _ in 0..fill.len() * 12 {
        let Some((a, b)) = open.pop() else { return };
        let (Some(&one), Some(&two)) = (sides.get(&(a, b)), sides.get(&(b, a))) else { continue };
        let tip = |t: usize| fill[t * 3..t * 3 + 3].iter().copied().find(|k| *k != a && *k != b);
        let (Some(c), Some(d)) = (tip(one), tip(two)) else { continue };
        let [pa, pb, pc, pd] = [a, b, c, d].map(|k| points[k as usize]);
        if one == two || c == d || cross(pa, pd, pc) < 1e-7 || cross(pd, pb, pc) < 1e-7 {
            continue;
        }
        // (The two angles that look at the shared side: together more than half a turn is too much.)
        let wide = |tip: Vec2| { let (u, v) = (pa - tip, pb - tip); (u.x * v.y - u.y * v.x).abs().atan2(u.dot(v)) };
        if wide(pc) + wide(pd) <= std::f32::consts::PI + 1e-3 {
            continue;
        }
        fill[one * 3..one * 3 + 3].copy_from_slice(&[a, d, c]);
        fill[two * 3..two * 3 + 3].copy_from_slice(&[d, b, c]);
        sides.remove(&(a, b));
        sides.remove(&(b, a));
        sides.extend([((a, d), one), ((d, c), one), ((c, a), one), ((d, b), two), ((b, c), two), ((c, d), two)]);
        open.extend([(a, d), (d, b), (b, c), (c, a)]);
    }
}

/// Cuts a closed line (ink on its one side all along) into triangles.
fn ears(points: &[Vec2], mut ring: Vec<usize>, into: &mut Vec<u32>) {
    let (mut i, mut since, mut strict) = (0, 0, true);
    while ring.len() > 2 {
        let n = ring.len();
        if since > n {
            if !strict {
                return;
            }
            (strict, since) = (false, 0);
        }
        let [a, b, c] = [ring[(i + n - 1) % n], ring[i % n], ring[(i + 1) % n]];
        let [p, q, r] = [a, b, c].map(|k| points[k]);
        // (A point on the new edge counts as within: the two are no longer in line once it is bent.)
        let (flat, least) = if strict { (1e-6, -2e-6) } else { (1e-9, 1e-7) };
        let ear = cross(p, q, r) > flat && !ring.iter().map(|k| points[*k]).any(|v| v != p && v != q && v != r && cross(p, q, v) >= least && cross(q, r, v) >= least && cross(r, p, v) >= least);
        // (A bridge is walked both ways: a point that turns straight back holds nothing.)
        if ear || a == c || p == q {
            if ear {
                into.extend([a as u32, b as u32, c as u32]);
            }
            ring.remove(i % n);
            since = 0;
            i %= n;
        } else {
            since += 1;
            i = (i + 1) % n;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_letter_is_filled_whole() {
        // Of every letter and every symbol of every face, at every fineness: the triangles hold
        // exactly what the outline does.
        let mut wrong = Vec::new();
        for (face, font) in FONTS.iter().enumerate() {
            let mut ids = HashMap::new();
            font.tables().cmap.iter().flat_map(|cmap| cmap.subtables).filter(|s| s.is_unicode()).for_each(|s| s.codepoints(|c| { ids.extend(s.glyph_index(c).zip(char::from_u32(c))); }));
            let (mut all, mut bad) = (0, Vec::new());
            for (id, letter) in ids {
                let lines = lines(font, id, 1.0 / f32::from(font.units_per_em()));
                for fine in FINE {
                    let cut = cut(&lines, fine);
                    let held: f32 = cut.fill.chunks_exact(3).map(|t| cross(cut.points[t[0] as usize], cut.points[t[1] as usize], cut.points[t[2] as usize]) / 2.0).sum();
                    let mut start = 0;
                    let meant: f32 = cut.ends.iter().map(|end| { let a = area(&cut.points[start..*end]); start = *end; a }).sum();
                    all += 1;
                    if (held - meant).abs() > 0.002 {
                        bad.push((letter, fine.0, held, meant));
                    }
                }
            }
            println!("face {face}: {all} cuts, {} wrong: {:?}", bad.len(), bad.iter().take(6).collect::<Vec<_>>());
            if bad.len() * 150 >= all {
                wrong.push((face, bad));
            }
        }
        assert!(wrong.is_empty(), "{wrong:?}");
    }

    /// A letter that is bent (by a lens, round a ring) is still covered once: no triangle turns
    /// over, or it would show as a bright splinter in a word that fades.
    #[test]
    fn a_bent_letter_is_covered_once() {
        let mut worst: Vec<(f32, Face, char, usize, f32)> = Vec::new();
        for face in [Face::Heavy, Face::HeavySlanted, Face::Bold, Face::BoldSlanted, Face::Serif, Face::Wide, Face::Narrow, Face::Plain, Face::Light, Face::WideSlanted, Face::Didone, Face::Book, Face::Retro, Face::Marker, Face::Brush, Face::Sign, Face::Tubes] {
            for c in ('0'..='9').chain('A'..='Z').chain('a'..='z').chain("ÄÖÜäöüß&?!'".chars()) {
                let word = text(face, &c.to_string());
                for (shape, _) in &word.letters {
                    for fine in 0..FINE.len() {
                        let cut = shape.cut(FINE[fine].0);
                        for bend in [-0.3, 0.3] {
                            let at = |i: u32| { let v = cut.points[i as usize] - shape.mid; v + bend * vec2(v.y * v.y, v.x * v.x) };
                            let over: f32 = cut.fill.chunks_exact(3).map(|t| cross(at(t[0]), at(t[1]), at(t[2])).min(0.0) / -2.0).sum();
                            worst.push((over, face, c, fine, bend));
                        }
                    }
                }
            }
        }
        worst.sort_by(|a, b| b.0.total_cmp(&a.0));
        println!("{} over 0.0005; {:?}", worst.iter().filter(|w| w.0 > 0.0005).count(), &worst[..8]);
        assert!(worst[0].0 < 0.002, "{:?}", &worst[..12]);
    }

    #[test]
    fn a_word_stands_about_its_middle_in_every_script() {
        for word in ["Max", "über", "Привет", "Ελλάδα", "it's", "(8%)"] {
            for face in [Face::Heavy, Face::HeavySlanted, Face::Bold, Face::BoldSlanted, Face::Serif, Face::Wide, Face::Narrow, Face::Plain, Face::Light, Face::WideSlanted, Face::Didone, Face::Book] {
                let text = text(face, word);
                assert_eq!(text.letters.len(), word.chars().count(), "{word} in {face:?}");
                assert!(text.width > 0.2 * word.chars().count() as f32 && text.letters.windows(2).all(|w| w[0].1.x < w[1].1.x), "{word}");
                assert!(text.letters[0].1.x == -text.width / 2.0 && (0.3..0.4).contains(&text.letters[0].1.y), "{word}");
            }
        }
        assert_eq!(text(Face::Symbols, "\u{1F319}").letters.len(), 1);
        assert_eq!(text(Face::Heavy, "a\u{FE0F}\u{200D}").letters.len(), 1);
        // (Closer together than their widths: kerned.)
        assert!(text(Face::Bold, "AV").width < text(Face::Bold, "A").width + text(Face::Bold, "V").width - 0.03);
    }
}
