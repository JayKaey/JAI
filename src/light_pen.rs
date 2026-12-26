//! The light pen (`light_pen`): Sir draws with light over whatever his screen shows ("let me draw
//! on my screen"), with the mouse or a pinch of his hand. A stroke at whose end he rests is put
//! right: a level line, an arrow, a circle, a box. What he drew can stay over his windows while he
//! works on ("keep the drawing"), until he has it cleared. Its window is `gui_light_pen.rs`.

use crate::kit::say;
use crate::monitors::Monitor;
use crate::pattern::{re, Regex};
use eframe::egui::{emath::Rot2, pos2, Pos2, Rect, Vec2};
use serde_json::{json, Value};
use std::f32::consts::TAU;
use std::ops::RangeInclusive;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::time::Duration;

pub const TOOL: &str = "light_pen";
/// How long he rests at the end of a stroke for it to be put right, and how still.
const RESTS: f64 = 0.45;
const STILL: f32 = 6.;
pub const WIDTHS: RangeInclusive<f32> = 2.0..=30.0;
/// How many steps he can take back.
const BACK: usize = 80;

/// Lines and whether they close: one, or an arrow's shaft and head.
pub type Shape = (Vec<Vec<Pos2>>, bool);

pub struct Stroke {
    pub shape: Shape,
    /// None: the light of his theme.
    pub colour: Option<[u8; 3]>,
    pub width: f32,
    /// When it was finished (egui's clock): it cools from then on.
    pub at: f64,
}

/// The stroke he is at.
pub struct Live {
    pub points: Vec<Pos2>,
    /// Where the pen rests, and since when.
    rest: (Pos2, f64),
    pub right: Option<Shape>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Away,
    /// He draws.
    Draws,
    /// What he drew stays over his windows; clicks go through it.
    Stays,
}

pub struct Pen {
    pub mode: Mode,
    /// The screen he draws on.
    pub screen: Option<Monitor>,
    pub strokes: Vec<Arc<Stroke>>,
    /// The drawing as it was before each step.
    before: Vec<Vec<Arc<Stroke>>>,
    pub live: Option<Live>,
    pub colour: Option<[u8; 3]>,
    pub width: f32,
    /// The keys step out of the picture that is being taken.
    pub pictured: bool,
}

static PEN: Mutex<Pen> = Mutex::new(Pen { mode: Mode::Away, screen: None, strokes: Vec::new(), before: Vec::new(), live: None, colour: None, width: 5., pictured: false });
/// His word changed something: the window is drawn anew.
pub static CHANGED: AtomicBool = AtomicBool::new(false);

pub fn pen() -> MutexGuard<'static, Pen> {
    PEN.lock().unwrap_or_else(|e| e.into_inner())
}

impl Pen {
    pub fn press(&mut self, at: Pos2, now: f64) {
        self.live = Some(Live { points: vec![at], rest: (at, now), right: None });
    }

    /// The pen is at `at`, moved or not.
    pub fn moves(&mut self, at: Pos2, now: f64) {
        let Some(live) = self.live.as_mut().filter(|live| live.right.is_none()) else { return };
        if live.points.last().is_some_and(|last| last.distance(at) > 1.5) {
            live.points.push(at);
        }
        if live.rest.0.distance(at) > STILL {
            live.rest = (at, now);
        } else if now - live.rest.1 > RESTS {
            live.right = put_right(&live.points);
            live.rest.1 = f64::INFINITY;
        }
    }

    pub fn release(&mut self, now: f64) {
        let Some(live) = self.live.take() else { return };
        // (A press that went nowhere is a dot.)
        let dot = Rect::from_points(&live.points).size().max_elem() < 3.;
        let ring = || ((0..12).map(|i| live.points[0] + Vec2::angled(i as f32 / 12. * TAU) * 1.5).collect(), true);
        // (No more points than its bends need: each costs ten layers of light in every frame.)
        let one = || if dot { ring() } else { (corners(&smooth(&live.points), 0.2), false) };
        let shape = live.right.unwrap_or_else(|| {
            let (line, closed) = one();
            (vec![line], closed)
        });
        self.step();
        self.strokes.push(Arc::new(Stroke { shape, colour: self.colour, width: self.width, at: now }));
    }

    /// Takes the topmost stroke at `at` away.
    pub fn erase(&mut self, at: Pos2) {
        if let Some(i) = self.strokes.iter().rposition(|stroke| stroke.near(at) < 9. + stroke.width / 2.) {
            self.step();
            self.strokes.remove(i);
        }
    }

    pub fn clear(&mut self) {
        if !self.strokes.is_empty() {
            self.step();
            self.strokes.clear();
        }
        self.live = None;
    }

    /// The last step taken back: whether there was one.
    pub fn back(&mut self) -> bool {
        self.live = None;
        self.before.pop().map(|was| self.strokes = was).is_some()
    }

    fn step(&mut self) {
        if self.before.len() == BACK {
            self.before.remove(0);
        }
        self.before.push(self.strokes.clone());
    }

    /// The pen is put away. (The drawing goes with it, and is back at the first step back.)
    pub fn away(&mut self) {
        self.clear();
        self.mode = Mode::Away;
    }

    pub fn thicker(&mut self, by: f32) {
        self.width = (self.width * by).clamp(*WIDTHS.start(), *WIDTHS.end());
    }
}

impl Stroke {
    /// How far `at` is from its lines.
    fn near(&self, at: Pos2) -> f32 {
        let (lines, closed) = &self.shape;
        let ends = lines.iter().filter(|_| *closed).filter_map(|line| Some([*line.last()?, *line.first()?]));
        let sides = lines.iter().flat_map(|line| line.windows(2)).map(|side| [side[0], side[1]]).chain(ends);
        sides.map(|[from, to]| off(at, from, to)).fold(f32::INFINITY, f32::min)
    }
}

// ------------------------------------------------------------------------- the geometry ----

/// How far `at` is from the way between `from` and `to`.
fn off(at: Pos2, from: Pos2, to: Pos2) -> f32 {
    let way = to - from;
    let along = if way == Vec2::ZERO { 0. } else { ((at - from).dot(way) / way.length_sq()).clamp(0., 1.) };
    at.distance(from + way * along)
}

/// The way through `points` in even steps.
fn even(points: &[Pos2], step: f32) -> Vec<Pos2> {
    let mut out: Vec<Pos2> = points.first().copied().into_iter().collect();
    let mut left = step;
    for pair in points.windows(2) {
        let (mut from, to) = (pair[0], pair[1]);
        while from.distance(to) >= left {
            from += (to - from).normalized() * left;
            out.push(from);
            left = step;
        }
        left -= from.distance(to);
    }
    out.extend(points.last());
    out
}

/// A line without the trembling of the hand that drew it.
pub fn smooth(points: &[Pos2]) -> Vec<Pos2> {
    let mut line = even(points, 4.);
    for _ in 0..3 {
        let was = line.clone();
        for (i, at) in was.windows(3).enumerate() {
            line[i + 1] = ((at[0].to_vec2() + 2. * at[1].to_vec2() + at[2].to_vec2()) / 4.).to_pos2();
        }
    }
    line
}

/// The corners of a line: what is left of it when nothing lies further than `most` off.
fn corners(points: &[Pos2], most: f32) -> Vec<Pos2> {
    let (Some(&first), Some(&last)) = (points.first(), points.last()) else { return Vec::new() };
    let far = points.iter().enumerate().map(|(i, at)| (i, off(*at, first, last))).max_by(|a, b| a.1.total_cmp(&b.1));
    match far {
        Some((i, far)) if far > most => {
            let mut all = corners(&points[..=i], most);
            all.pop();
            all.extend(corners(&points[i..], most));
            all
        }
        _ => vec![first, last],
    }
}

/// `to`, so that the way there is level or upright if it nearly was.
fn level(from: Pos2, to: Pos2) -> Pos2 {
    let way = (to - from).abs();
    if way.y < 0.1 * way.x {
        pos2(to.x, from.y)
    } else if way.x < 0.1 * way.y {
        pos2(from.x, to.y)
    } else {
        to
    }
}

fn arrow(from: Pos2, to: Pos2) -> Shape {
    let way = to - from;
    let back = way.normalized() * -(0.2 * way.length()).clamp(14., 46.);
    let barb = |turn: f32| to + Rot2::from_angle(turn) * back;
    (vec![vec![from, to], vec![barb(0.5), to, barb(-0.5)]], false)
}

/// What a stroke was meant to be, where that is plain: a line, an arrow, a circle, a box, a
/// triangle, or a way with straight corners.
fn put_right(points: &[Pos2]) -> Option<Shape> {
    let frame = Rect::from_points(points);
    let size = frame.size().length();
    if size < 40. {
        return None;
    }
    let points = even(points, size / 80.);
    let (first, last) = (points[0], *points.last()?);
    let mut found = corners(&points, 0.055 * size);
    let sides: Vec<Vec2> = found.windows(2).map(|pair| pair[1] - pair[0]).collect();
    let long = sides[0].length();
    match &sides[..] {
        [_] => return Some((vec![vec![first, level(first, last)]], false)),
        // One long way, and short ones back from its end: the head he gave it.
        [shaft, barbs @ ..] if barbs.len() < 5 && barbs.iter().all(|barb| barb.length() < 0.45 * long) && shaft.dot(barbs[0]) < -0.3 * long * barbs[0].length() => {
            return Some(arrow(found[0], level(found[0], found[1])));
        }
        _ => {}
    }
    if first.distance(last) < 0.22 * size {
        // Round: every point about as far from the middle as its frame says.
        let (middle, half) = (frame.center(), frame.size() / 2.);
        let round = points.iter().map(|at| (((*at - middle) / half).length() - 1.).abs()).sum::<f32>() / points.len() as f32;
        if round < 0.1 && half.min_elem() > 0.12 * size {
            let half = if (half.x - half.y).abs() < 0.2 * half.max_elem() { Vec2::splat((half.x + half.y) / 2.) } else { half };
            return Some((vec![(0..96).map(|i| middle + Vec2::angled(i as f32 / 96. * TAU) * half).collect()], true));
        }
        // Where he began and ended is a corner only if the line turns there.
        found.pop();
        let n = found.len();
        if n > 3 && off(found[0], found[n - 1], found[1]) < 0.09 * size {
            found.remove(0);
        }
        let n = found.len();
        let upright = (0..n).all(|i| {
            let side = (found[(i + 1) % n] - found[i]).abs();
            side.min_elem() < 0.27 * side.max_elem()
        });
        return match n {
            4 if upright => Some((vec![vec![frame.left_top(), frame.right_top(), frame.right_bottom(), frame.left_bottom()]], true)),
            3..=6 => Some((vec![found], true)),
            _ => None,
        };
    }
    let straight = points.iter().map(|at| found.windows(2).map(|side| off(*at, side[0], side[1])).fold(f32::INFINITY, f32::min)).sum::<f32>() / points.len() as f32;
    (found.len() < 7 && straight < 0.012 * size && sides.iter().all(|side| side.length() > 0.14 * size)).then_some((vec![found], false))
}

// ------------------------------------------------------------------------------ the tool ----

/// Opens the pen on the screen he works at; a drawing that stays there is gone on with.
fn take_up() {
    let mut pen = pen();
    if pen.mode == Mode::Away {
        pen.screen = crate::wallpaper::monitor_in_use(&crate::monitors::recent());
    }
    pen.mode = Mode::Draws;
    drop(pen);
    shown();
}

fn shown() {
    CHANGED.store(true, Ordering::Release);
    crate::gui::refresh();
}

/// What the pen's window shows, when it was asked for (Windows leaves his windows out of its own
/// pictures of the screen; there the window holds a photograph of the screen itself).
#[cfg(windows)]
pub static FRAME: Mutex<Option<Arc<eframe::egui::ColorImage>>> = Mutex::new(None);

/// The screen with the drawing, put with his screenshots. Blocking.
pub fn picture() -> Result<String, String> {
    let (was, index) = {
        let mut pen = pen();
        pen.pictured = true;
        let was = pen.mode;
        if cfg!(windows) {
            pen.mode = Mode::Draws;
        }
        (was, pen.screen.as_ref().map(|screen| screen.index))
    };
    shown();
    #[cfg(windows)]
    let taken = {
        let frame = (0..40).find_map(|_| {
            std::thread::sleep(Duration::from_millis(50));
            FRAME.lock().unwrap_or_else(|e| e.into_inner()).take()
        });
        let picture = frame.and_then(|frame| image::RgbaImage::from_raw(frame.size[0] as u32, frame.size[1] as u32, frame.as_raw().to_vec()));
        picture.ok_or_else(|| format!("Monitor {} could not be photographed, Sir.", index.unwrap_or(1)))
    };
    #[cfg(not(windows))]
    let taken = {
        std::thread::sleep(Duration::from_millis(300));
        crate::screenshot::shoot(&index.map(|n| format!("monitor {n}")).unwrap_or_default())
    };
    let mut pen = pen();
    (pen.pictured, pen.mode) = (false, was);
    drop(pen);
    shown();
    Ok(format!("Saved as {}.", crate::screenshot::keep(&taken?)?.display()))
}

/// "Let me draw on my screen", "a red pen", "keep the drawing", "wipe the drawing", "stop
/// drawing". `s`: the fast path's normalised phrase.
pub fn command(s: &str) -> Option<Value> {
    const LEAD: &str = r"^(?:(?:please|now|let me|lets|let us|i want to|i would like to|id like to|i need to|can i|could i|may i|can you let me|start|bitte|jetzt|lass mich|ich will|ich möchte|ich würde gerne?|kann ich|darf ich|and|und)\s+)*";
    const THE: &str = r"(?:(?:the|my|a|an|this|that|these|those|all|of|your|die|den|der|das|dem|meine?[nrm]?|eine?[nrm]?|diese?[nrms]?|alle)\s+)*";
    const DRAWING: &str = r"(?:drawings?|sketch(?:es)?|scribbles?|doodles?|annotations?|markings|pen strokes|zeichnung(?:en)?|gekritzel|gezeichnete|gemalte)";
    const PEN: &str = r"(?:(?:light|laser|screen|drawing|glowing)\s?pen(?:cil)?|pen|(?:licht|laser|leucht|zeichen|bildschirm)?stift)";
    const END: &str = r"(?:\s+(?:please|now|again|for me|there|here|bitte|jetzt|mal|da|hier))*$";
    const SCREEN: &str = r"(?:screens?|monitors?|desktop|display|bildschirm|monitor)";
    static START: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(
            concat!(
                r"{lead}(?:(?:draw(?:ing)?|write|writing|paint(?:ing)?|scribble|sketch|doodle|mark)\s+(?:(?:something|stuff|things|a bit)\s+)?(?:on|over|across|onto)\s+{the}{screen}",
                r"|(?:annotate|draw over|mark up)\s+{the}{screen}|(?:open|get|give me|hand me|show me|use|take(?: out)?|turn on|switch on|öffne|gib mir|nimm|zeig mir|i need|ich brauche)\s+{the}(?:licht|laser|leucht|light |laser |screen |drawing )(?:pen|stift)",
                r"|(?:(?:turn|switch)\s+)?{the}(?:light|laser|screen) ?pen(?: on)?|{the}(?:licht|laser|leucht)stift(?: an)?",
                r"|(?:etwas\s+)?(?:auf|über)\s+{the}{screen}\s+(?:zeichnen|malen|schreiben|kritzeln))(?:\s+(?:in|with|mit|using)\s+(?P<colour>.+?))?{end}"
            ),
            lead = LEAD, the = THE, screen = SCREEN, end = END
        ))
    });
    static COLOUR: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(
            concat!(
                r"{lead}(?:(?:draw|write|paint|zeichne|male|schreibe?)\s+(?:(?:it|that|this|something|es|das|etwas)\s+)?in\s+(?P<a>[\w# ]+?)",
                r"|(?:give me|use|take|get|hand me|gib mir|nimm)?\s*(?:a|the|my|an|einen?|den)?\s*(?P<b>[\w#]+(?: [\w#]+)?)\s+{pen}",
                r"|(?:make|turn|set|change|mach)\s+{the}{pen}(?:s colou?r)?\s+(?:to\s+)?(?P<c>[\w# ]+?)){end}"
            ),
            lead = LEAD, the = THE, pen = PEN, end = END
        ))
    });
    static WIDTH: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(
            concat!(
                r"{lead}(?:(?:make|mach)\s+)?(?:{the}{pen}\s+(?:a (?:bit|little)\s+|much\s+|viel\s+|etwas\s+)?(?P<a>thicker|wider|bigger|broader|thinner|finer|smaller|narrower|dicker|breiter|größer|dünner|feiner|kleiner)",
                r"|(?:a\s+|the\s+|einen?\s+)?(?P<b>thicker|wider|broader|thinner|finer|dicker|dünner|breiter|feiner)(?:en|er|e)?\s+(?:{pen}|lines?|strokes?|striche?|linien?)){end}"
            ),
            lead = LEAD, the = THE, pen = PEN, end = END
        ))
    });
    static OTHER: LazyLock<Vec<(&str, Regex)>> = LazyLock::new(|| {
        let all = |action, pattern: &str| {
            let pattern = pattern.replace("{the}", THE).replace("{drawing}", DRAWING).replace("{pen}", PEN).replace("{screen}", SCREEN);
            (action, re(&format!("{LEAD}(?:{pattern}){END}")))
        };
        vec![
            all("stop", r"(?:stop|finish|quit|end|im done|i am done|im finished|done|enough)\s+(?:with\s+)?{the}(?:drawing|painting|scribbling|sketching|annotating)|(?:put|leg|pack|tu)\s+{the}{pen}\s+(?:away|down|weg)|put (?:away|down) {the}{pen}|(?:close|drop|stop|turn off|switch off|hide|schlie(?:ß|ss)e?)\s+{the}(?:light |laser |screen |licht|laser)(?:pen|stift)|(?:(?:turn|switch)\s+)?{the}(?:light |laser |screen |licht|laser)(?:pen|stift) (?:off|aus)|hör auf zu (?:zeichnen|malen|kritzeln)|{the}{pen} weg|fertig (?:gezeichnet|gemalt|mit (?:dem )?(?:zeichnen|malen))"),
            all("clear", r"(?:clear|wipe|erase|delete|remove|get rid of|rub out|lösche?|entferne?|wische?|radiere?)\s+(?:(?:off|away|out|up)\s+)?{the}{drawing}(?:\s+(?:off|away|out|weg|aus|from|vom|von))?(?:\s+{the}{screen})?|{the}{drawing}\s+(?:weg|löschen|entfernen)"),
            all("undo", r"(?:undo|take back|remove|erase|delete|lösche?|entferne?)\s+{the}(?:last|letzten?|letzte[srn]?)\s+(?:line|stroke|mark|strich|linie)|nimm {the}letzte[nr]? (?:strich|linie) zurück|{the}letzte[rn]? (?:strich|linie) (?:weg|zurück)"),
            all("keep", r"(?:keep|leave)\s+{the}{drawing}(?:\s+(?:up|there|here|on|standing|visible|where it is))*(?:\s+{the}{screen})?|(?:lass|behalte?)\s+{the}{drawing}(?:\s+(?:stehen|da|hier|drauf))*"),
            all("save", r"(?:save|export|keep|speichere?|sichere?)\s+{the}{drawing}\s+(?:as|als)\s+{the}(?:picture|image|photo|file|screenshot|bild|foto|datei)|(?:save|export|speichere?|sichere?)\s+{the}{drawing}|(?:take|make|mach)\s+(?:a|an|ein|einen)\s+(?:picture|photo|screenshot|image|bild|foto)\s+(?:of|von)\s+{the}{drawing}"),
        ]
    });
    let s = s.trim();
    if let Some((action, _)) = OTHER.iter().find(|(_, words)| words.is_match(s)) {
        return Some(json!({ "action": action }));
    }
    if let Some(c) = WIDTH.captures(s) {
        let word = c.name("a").or(c.name("b"))?.as_str();
        let thicker = !matches!(word, "thinner" | "finer" | "smaller" | "narrower" | "dünner" | "feiner" | "kleiner");
        return Some(json!({ "action": if thicker { "thicker" } else { "thinner" } }));
    }
    if let Some(c) = START.captures(s) {
        let Some(colour) = c.name("colour") else { return Some(json!({ "action": "start" })) };
        return crate::interface::parse_color(colour.as_str()).map(|_| json!({ "action": "start", "colour": colour.as_str() }));
    }
    let c = COLOUR.captures(s)?;
    let colour = c.name("a").or(c.name("b")).or(c.name("c"))?.as_str();
    crate::interface::parse_color(colour).map(|_| json!({ "action": "colour", "colour": colour }))
}

pub async fn run(args: &Value) -> Result<String, String> {
    const NOTHING: &str = "There is no drawing on your screen, Sir.";
    let action = args["action"].as_str().unwrap_or("start");
    let colour = args["colour"].as_str().filter(|colour| !colour.is_empty()).map(|colour| crate::interface::parse_color(colour).ok_or_else(|| format!("I know no colour called {colour}, Sir."))).transpose()?;
    let nothing = {
        let pen = pen();
        pen.mode == Mode::Away || (pen.strokes.is_empty() && matches!(action, "clear" | "undo" | "keep" | "save"))
    };
    let done = match action {
        "start" | "colour" => {
            if colour.is_some() {
                pen().colour = colour;
            }
            let out = pen().mode == Mode::Draws;
            take_up();
            return Ok(if out { say("The pen has its new colour.", "Done.") } else { say("The pen is out: draw with the mouse or a pinch of your hand.", "The pen is yours, Sir.") });
        }
        _ if nothing => return Err(NOTHING.into()),
        "stop" => {
            pen().away();
            say("The pen is put away.", "Done.")
        }
        "clear" => {
            let mut pen = pen();
            if pen.mode == Mode::Stays {
                pen.away();
            }
            pen.clear();
            say("The drawing is gone.", "Gone.")
        }
        "undo" => {
            pen().back();
            say("The last stroke is taken back.", "Done.")
        }
        "keep" => {
            pen().mode = Mode::Stays;
            say("The drawing stays over your windows. Clicks go through it.", "It stays, Sir.")
        }
        "save" => {
            let saved = tokio::task::spawn_blocking(picture).await.map_err(|e| e.to_string())??;
            say(saved, "Saved with your screenshots, Sir.")
        }
        "thicker" | "thinner" => {
            pen().thicker(if action == "thicker" { 1.6 } else { 1. / 1.6 });
            say("The pen's width is changed.", "Done.")
        }
        other => return Err(format!("The light pen has no '{other}': start, colour, thicker, thinner, undo, clear, keep, save or stop.")),
    };
    shown();
    Ok(done)
}

#[cfg(test)]
pub fn reset() {
    *pen() = tests::new();
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::vec2;

    /// A way through `through` as a hand draws it: uneven steps, a point or two off.
    fn drawn(through: &[(f32, f32)]) -> Vec<Pos2> {
        let mut out = Vec::new();
        for pair in through.windows(2) {
            let (from, to) = (pos2(pair[0].0, pair[0].1), pos2(pair[1].0, pair[1].1));
            let n = (from.distance(to) / 7.) as usize + 1;
            out.extend((0..n).map(|i| from.lerp(to, (i as f32 / n as f32).powf(1.2)) + vec2((i * 7 % 5) as f32 - 2., (i * 11 % 5) as f32 - 2.)));
        }
        out.push(pos2(through[through.len() - 1].0, through[through.len() - 1].1));
        out
    }

    fn ring(half: Vec2, from: f32, round: f32) -> Vec<Pos2> {
        (0..70).map(|i| pos2(500., 400.) + Vec2::angled(from + round * i as f32 / 69. * TAU) * half + vec2((i % 3) as f32, (i % 4) as f32)).collect()
    }

    #[test]
    fn a_stroke_he_rests_at_is_put_right() {
        // A line that nearly was level is level; a slanting one keeps its slant.
        let (lines, _) = put_right(&drawn(&[(100., 200.), (600., 220.)])).unwrap();
        assert_eq!((lines[0].len(), lines[0][0].y), (2, lines[0][1].y));
        let (lines, _) = put_right(&drawn(&[(100., 200.), (600., 500.)])).unwrap();
        assert!(lines[0].len() == 2 && (lines[0][1].y - 500.).abs() < 3.);
        // An arrow with one barb or two becomes a shaft and a head at its tip.
        for way in [&[(100., 200.), (500., 400.), (440., 340.)][..], &[(100., 200.), (500., 400.), (420., 400.), (500., 400.), (460., 330.)]] {
            let (lines, closed) = put_right(&drawn(way)).unwrap();
            assert!(!closed && lines.len() == 2 && lines[1].len() == 3, "{way:?}");
            assert!(lines[0][1].distance(pos2(500., 400.)) < 12. && lines[1][1] == lines[0][1]);
        }
        // Round: a circle where it nearly was one, else an oval, wherever he began it.
        for (half, from, round) in [(vec2(150., 140.), 0.3, 1.02), (vec2(90., 100.), 4., 0.97), (vec2(260., 110.), 2., 1.)] {
            let (lines, closed) = put_right(&ring(half, from, round)).unwrap();
            let frame = Rect::from_points(&lines[0]).size();
            assert!(closed && lines[0].len() == 96, "{half}");
            assert_eq!((frame.x - frame.y).abs() < 1., half.x < 200., "{half} {frame}");
        }
        // A box from a corner or from the middle of a side, and a triangle.
        for way in [&[(100., 100.), (500., 110.), (505., 300.), (96., 310.), (102., 108.)][..], &[(300., 100.), (500., 105.), (495., 300.), (100., 300.), (105., 98.), (290., 104.)]] {
            let (lines, closed) = put_right(&drawn(way)).unwrap();
            assert!(closed && lines[0].len() == 4 && lines[0][0].y == lines[0][1].y, "{way:?} {lines:?}");
        }
        let (lines, closed) = put_right(&drawn(&[(300., 100.), (500., 400.), (100., 390.), (296., 108.)])).unwrap();
        assert!(closed && lines[0].len() == 3, "{lines:?}");
        // A stair keeps its corners; writing and a small mark stay as he drew them.
        let (lines, closed) = put_right(&drawn(&[(100., 100.), (300., 100.), (300., 300.), (500., 300.)])).unwrap();
        assert!(!closed && lines[0].len() == 4, "{lines:?}");
        let wave: Vec<Pos2> = (0..120).map(|i| pos2(100. + i as f32 * 3., 300. + 40. * (i as f32 / 6.).sin())).collect();
        assert!(put_right(&wave).is_none() && put_right(&drawn(&[(10., 10.), (22., 20.)])).is_none());
    }

    pub fn new() -> Pen {
        Pen { mode: Mode::Draws, screen: None, strokes: Vec::new(), before: Vec::new(), live: None, colour: None, width: 5., pictured: false }
    }

    fn line(pen: &mut Pen, from: Pos2, to: Pos2, rests: f64) {
        pen.press(from, 0.);
        (1..=20).for_each(|i| pen.moves(from.lerp(to, i as f32 / 20.) + vec2(0., (i % 2) as f32), i as f64 * 0.01));
        (0..20).for_each(|i| pen.moves(to, 0.2 + rests * i as f64 / 19.));
        pen.release(1.);
    }

    #[test]
    fn he_draws_erases_and_takes_back() {
        let mut pen = new();
        line(&mut pen, pos2(100., 100.), pos2(400., 104.), 0.1);
        let drawn = &pen.strokes[0].shape.0[0];
        assert!(drawn[drawn.len() - 1].y - drawn[0].y > 3., "drawn as he drew it: {drawn:?}");
        line(&mut pen, pos2(100., 200.), pos2(400., 204.), 0.6);
        assert_eq!(pen.strokes[1].shape.0[0], [pos2(100., 200.), pos2(400., 200.)], "he rested: a level line");
        // The one under the pen goes, and comes back.
        pen.erase(pos2(250., 300.));
        assert_eq!(pen.strokes.len(), 2);
        pen.erase(pos2(250., 205.));
        assert_eq!(pen.strokes.len(), 1);
        assert!(pen.back() && pen.strokes.len() == 2);
        // Put away, the drawing goes with the pen: one step back brings it again.
        pen.away();
        assert!(pen.strokes.is_empty() && pen.mode == Mode::Away);
        assert!(pen.back() && pen.strokes.len() == 2);
        (0..200).for_each(|_| pen.thicker(1.6));
        assert_eq!(pen.width, *WIDTHS.end());
    }

    #[test]
    fn the_pen_by_his_word() {
        for (said, action, colour) in [
            ("let me draw on my screen", "start", None),
            ("i want to draw something on the screen", "start", None),
            ("can i write on my monitor in red", "start", Some("red")),
            ("annotate my screen", "start", None),
            ("give me the light pen", "start", None),
            ("light pen", "start", None),
            ("lass mich auf dem bildschirm zeichnen", "start", None),
            ("ich möchte auf meinen bildschirm malen", "start", None),
            ("gib mir den lichtstift", "start", None),
            ("draw in red", "colour", Some("red")),
            ("draw it in light blue", "colour", Some("light blue")),
            ("give me a green pen", "colour", Some("green")),
            ("make the pen blue", "colour", Some("blue")),
            ("zeichne in rot", "colour", Some("rot")),
            ("make the pen thicker", "thicker", None),
            ("a thinner pen please", "thinner", None),
            ("mach den stift dicker", "thicker", None),
            ("stop drawing", "stop", None),
            ("im done drawing", "stop", None),
            ("put the pen away", "stop", None),
            ("turn on the light pen", "start", None),
            ("turn the light pen on", "start", None),
            ("stop the light pen", "stop", None),
            ("turn the light pen off", "stop", None),
            ("light pen off", "stop", None),
            ("hör auf zu zeichnen", "stop", None),
            ("clear the drawing", "clear", None),
            ("wipe my drawings off the screen", "clear", None),
            ("lösche die zeichnung", "clear", None),
            ("undo the last stroke", "undo", None),
            ("keep the drawing", "keep", None),
            ("leave the drawing on the screen", "keep", None),
            ("lass die zeichnung stehen", "keep", None),
            ("save the drawing", "save", None),
            ("take a picture of my drawing", "save", None),
            ("speichere die zeichnung", "save", None),
        ] {
            let args = command(said).unwrap_or_else(|| panic!("{said}"));
            assert_eq!((args["action"].as_str(), args["colour"].as_str()), (Some(action), colour), "{said}");
        }
        for said in ["draw", "offer a draw", "paint it black", "write a letter", "clear the screen", "draw me a cat", "open the drawing app", "keep the music", "save the picture", "make the orb red", "make it bigger", "a red pen costs two euros", "write in english", "where is my pen", "draw a map of germany"] {
            assert_eq!(command(said), None, "{said}");
        }
    }
}
