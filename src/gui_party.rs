//! The party lyrics (`party_lyrics`): the whole of a monitor, the playing song's words in time
//! with it over light that moves with the music, in the song's own look: its colours (worn as a
//! theme while it draws), its type, how its words move, what moves behind them. Full screen on
//! the monitor Sir works on, or the one he sent it to; Escape ends it.
//!
//! Made the way Apple sets its lyrics (Sir, 2026-12-15: "it should look like it was made by
//! apple"): one type family, white words over a slow mesh of the song's colours, the sung word
//! filling with a soft edge, springs for every move, the light breathing with the kick. Words
//! are set once at a few sizes and drawn at any (`Text`), so the font atlas holds still.

use crate::holo::{self, Face, Light};
use crate::party_lyrics::{self, Moment, Scene, Style};
use eframe::egui::{self, emath::Rot2, epaint::{Mesh, Vertex}, pos2, vec2, Color32, Galley, Painter, Pos2, Rect, Vec2, ViewportBuilder, ViewportId};
use std::cell::RefCell;
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tokio::runtime::Handle;

/// What one frame shows.
pub(super) struct Shown<'a> {
    pub title: &'a str,
    pub artist: &'a str,
    /// The timed lines (None: still looked for, or there are none).
    pub lines: Option<&'a [(f32, String)]>,
    /// They were looked for and there are none.
    pub none: bool,
    /// Where the song is (s).
    pub position: f32,
    /// The clock of what moves by itself (s).
    pub now: f32,
    /// The clock of the light behind the words: it runs quicker the louder the music (s).
    pub drift: f32,
    pub bass: f32,
    /// The kick and the snap right now (0-1, pulses), and how loud the music is (0-1).
    pub kick: f32,
    pub snap: f32,
    pub level: f32,
    pub bands: &'a [f32],
}

/// Opens it while it is on (closed by no longer being asked for).
pub(super) fn show(ctx: &egui::Context, rt: &Handle) {
    if !party_lyrics::is_on() {
        *ASKED.lock().unwrap_or_else(|e| e.into_inner()) = None;
        return;
    }
    let quiet = crate::platform::quiet_session();
    // (It opens on the monitor Sir works on and stays there until he sends it elsewhere: placed
    // by hand, so nobody's windows are pushed aside for it.)
    let monitors = crate::monitors::recent();
    if !quiet && party_lyrics::monitor().is_none() {
        if let Some(m) = crate::wallpaper::monitor_for_windows(&monitors) {
            party_lyrics::place(m.index);
        }
    }
    let chosen = party_lyrics::monitor().and_then(|i| monitors.into_iter().find(|m| m.index == i)).filter(|_| !quiet);
    let builder = ViewportBuilder::default().with_title(party_lyrics::TITLE).with_app_id("jai").with_decorations(false).with_inner_size(vec2(1280.0, 720.0));
    // (A monitor of its own is a window of its own, opened anew there, inset on it, and full
    // screen once it stands there: one made full screen goes where the window manager likes,
    // on KDE the monitor under the pointer. With no monitor known, full screen where it opens;
    // a scripted session's stays a plain window.)
    let builder = match &chosen {
        Some(m) => {
            let (scale, inset) = (super::points_scale(), (m.width().min(m.height()) / 8).max(40));
            builder.with_position(pos2((m.rect[0] + inset) as f32, (m.rect[1] + inset) as f32) / scale).with_inner_size(vec2((m.width() - 2 * inset) as f32, (m.height() - 2 * inset) as f32) / scale)
        }
        None => super::for_test_session(builder).with_fullscreen(!quiet),
    };
    let target = chosen.map(|m| m.rect);
    let rt = rt.clone();
    ctx.show_viewport_deferred(ViewportId::from_hash_of(("jai_party_lyrics", party_lyrics::monitor())), builder, move |ctx, _| {
        crate::crash_guard::guard("party lyrics", || {
            if ctx.input(|i| i.viewport().close_requested() || i.key_pressed(egui::Key::Escape)) {
                party_lyrics::stop();
                ctx.request_repaint_of(ViewportId::ROOT);
                return;
            }
            if let Some(rect) = target {
                fill_monitor(ctx, rect);
            }
            crate::pc_audio::want(crate::pc_audio::Use::Spectrum, true);
            crate::music_lyrics::want(true, true, &rt);
            let song = crate::music_lyrics::timed();
            let bands = crate::pc_audio::bands();
            let (bass, level) = crate::pc_audio::bass_and_level();
            let (kick, snap) = crate::pc_audio::pulses();
            let (position, drift) = follow(song.as_ref().map(|s| (s.0.as_str(), s.2)), level);
            let shown = Shown {
                title: song.as_ref().map_or("", |s| s.0.as_str()),
                artist: song.as_ref().map_or("", |s| s.1.as_str()),
                lines: song.as_ref().and_then(|s| s.3.as_deref()),
                none: crate::music_lyrics::none_found(),
                position,
                now: ctx.input(|i| i.time) as f32,
                drift,
                bass,
                kick,
                snap,
                level,
                bands: &bands,
            };
            egui::CentralPanel::default().frame(egui::Frame::none().fill(Color32::BLACK)).show(ctx, |ui| paint(ui.painter(), ui.max_rect(), &shown));
            ctx.request_repaint();
        });
    });
}

/// The monitor the window was last asked to fill, when, and how many times.
static ASKED: Mutex<Option<([i32; 4], Instant, u8)>> = Mutex::new(None);

/// Full screen on the monitor `rect` (pixels): asked a moment after the window stands there
/// (once the window manager has put it there), or sent there first; a few tries a monitor,
/// never a loop.
fn fill_monitor(ctx: &egui::Context, rect: [i32; 4]) {
    // (In the window's own scale, as egui reads and moves it: monitors may differ. A window
    // whose place is not told, as on Wayland itself, is taken to stand there.)
    let (full, outer, scale) = ctx.input(|i| (i.viewport().fullscreen.unwrap_or(false), i.viewport().outer_rect, i.pixels_per_point));
    let there = outer.is_none_or(|o| {
        let c = o.center().to_vec2() * scale;
        (rect[0] as f32..rect[2] as f32).contains(&c.x) && (rect[1] as f32..rect[3] as f32).contains(&c.y)
    });
    let mut asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
    let tries = match *asked {
        Some((r, at, n)) if r == rect => {
            if n >= 6 || at.elapsed() < std::time::Duration::from_millis(400) {
                return;
            }
            n
        }
        _ => {
            *asked = Some((rect, Instant::now(), 0));
            return;
        }
    };
    if full && there {
        return;
    }
    let inset = ((rect[2] - rect[0]).min(rect[3] - rect[1]) / 8).max(40);
    ctx.send_viewport_cmd(match (full, there) {
        (false, true) => egui::ViewportCommand::Fullscreen(true),
        (true, _) => egui::ViewportCommand::Fullscreen(false),
        (false, false) => egui::ViewportCommand::OuterPosition(pos2((rect[0] + inset) as f32, (rect[1] + inset) as f32) / scale),
    });
    *asked = Some((rect, Instant::now(), tries + 1));
}

/// The song's clock and the light's, carried from one frame to the next.
fn follow(song: Option<(&str, f32)>, level: f32) -> (f32, f32) {
    struct Clock {
        song: String,
        at: f32,
        drift: f32,
        last: Instant,
    }
    static CLOCK: Mutex<Option<Clock>> = Mutex::new(None);
    let now = Instant::now();
    let mut kept = CLOCK.lock().unwrap_or_else(|e| e.into_inner());
    let c = kept.get_or_insert_with(|| Clock { song: String::new(), at: 0.0, drift: 0.0, last: now });
    let dt = now.duration_since(c.last).as_secs_f32().min(0.1);
    c.last = now;
    // (A clock of its own, so a change of pace never makes the light jump.)
    c.drift += dt * (0.55 + 1.1 * level.clamp(0.0, 1.0));
    let Some((title, heard)) = song else { return (0.0, c.drift) };
    if c.song == title {
        c.at = lean(c.at + dt, heard, dt);
    } else {
        (c.song, c.at) = (title.to_string(), heard);
    }
    (c.at, c.drift)
}

/// The song's clock `at`, a frame later, leaning towards where the player says the song is
/// (`heard`). That word comes every second and a half, and some players' is a moment old:
/// followed as it came, the words jumped and ran late (Sir, 2026-12-15: "its a bit to late").
/// So a word ahead of the clock is taken within a fifth of a second, one behind it (most likely
/// an old one) only slowly, and a jump (a seek) at once.
fn lean(at: f32, heard: f32, dt: f32) -> f32 {
    let error = heard - at;
    if error.abs() > 0.6 {
        return heard;
    }
    at + error * (dt * if error > 0.0 { 6.0 } else { 0.4 }).min(1.0)
}

#[path = "gui_party_styles.rs"]
mod styles;

// ---------------------------------------------------------------------------------- type ----

/// A word set on the font atlas at one of `RUNGS`: its letters, how far each moves for the
/// face's kerning, and its width with them.
struct Set {
    word: String,
    face: Face,
    rung: f32,
    galley: Arc<Galley>,
    shifts: Vec<f32>,
    width: f32,
}

/// A word to draw at `size`: set at the rung at or above it, drawn smaller.
#[derive(Clone)]
struct Text {
    size: f32,
    set: Rc<Set>,
}

impl Text {
    fn width(&self) -> f32 {
        self.set.width * self.size / self.set.rung
    }

    fn height(&self) -> f32 {
        self.set.galley.rect.height() * self.size / self.set.rung
    }

    /// The same word at another size.
    fn sized(&self, p: &Painter, size: f32) -> Text {
        text(p, self.set.face, &self.set.word, size)
    }
}

/// The sizes words are set at, each a quarter above the last. Set at every size it was drawn
/// at, a word growing on the screen filled the atlas with sizes of itself until egui threw it
/// all away and set every letter anew: the heavy stutter (Sir, 2026-12-15, "Es ruckelt sehr
/// stark"). (egui keeps a letter once a size, whatever word it stands in.) Larger type is drawn
/// from the largest.
const RUNGS: [f32; 18] = [10.0, 12.0, 15.0, 19.0, 24.0, 30.0, 37.0, 46.0, 58.0, 72.0, 90.0, 112.0, 140.0, 175.0, 219.0, 274.0, 343.0, 429.0];

fn rung(size: f32) -> f32 {
    RUNGS.into_iter().find(|r| *r >= size * 0.96).unwrap_or(RUNGS[RUNGS.len() - 1])
}

type Atlas = std::sync::Weak<egui::mutex::Mutex<egui::epaint::TextureAtlas>>;

thread_local! {
    /// The words set so far, by face and rung, while the atlas they stand on stands.
    static SETS: RefCell<(Atlas, HashMap<(Face, u32), HashMap<String, Rc<Set>>>)> = RefCell::new((Atlas::new(), HashMap::new()));
}

/// Forgets every word set once egui has made its atlas anew (as it does when the atlas is
/// nearly full: their letters stood on the old one), and all of them now and then.
fn keep_atlas(p: &Painter) {
    let atlas = Arc::downgrade(&p.ctx().fonts(|f| f.texture_atlas()));
    SETS.with_borrow_mut(|(seen, sets)| {
        let words: usize = sets.values().map(HashMap::len).sum();
        if !seen.ptr_eq(&atlas) || words > 6000 {
            if words > 0 {
                tracing::debug!("[PARTY] Words set anew ({words} were kept)");
            }
            *seen = atlas;
            sets.clear();
        }
    });
}

/// `word` in `face` at `size`.
fn text(p: &Painter, face: Face, word: &str, size: f32) -> Text {
    let rung = rung(size);
    let kept = SETS.with_borrow(|(_, sets)| sets.get(&(face, rung.to_bits())).and_then(|words| words.get(word)).cloned());
    let set = kept.unwrap_or_else(|| {
        let set = Rc::new(lay(p, face, word, rung));
        SETS.with_borrow_mut(|(_, sets)| {
            sets.entry((face, rung.to_bits())).or_default().insert(word.to_string(), set.clone());
        });
        set
    });
    Text { size, set }
}

/// Sets `word` in `face` at `rung`, tracked as Apple tracks large type (its display face a little
/// tighter, capitals a little wider), with the face's kerning, which egui cannot read.
fn lay(p: &Painter, face: Face, word: &str, rung: f32) -> Set {
    use holo::party_face::*;
    let tracking = if [MEDIUM, SEMIBOLD, BOLD, BLACK].contains(&face) {
        -0.02
    } else if face == CAPITALS {
        0.04
    } else {
        0.0
    };
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = f32::INFINITY;
    job.append(word, 0.0, egui::TextFormat { font_id: holo::font(face, rung), extra_letter_spacing: tracking * rung, color: Color32::WHITE, ..Default::default() });
    let galley = p.layout_job(job);
    let (mut shifts, mut shift, mut before) = (Vec::new(), 0.0, None);
    for g in galley.rows.iter().flat_map(|row| &row.glyphs) {
        if let Some(left) = before {
            shift += holo::kerning(face, left, g.chr) * rung;
        }
        before = (!g.chr.is_whitespace()).then_some(g.chr);
        if !g.uv_rect.is_nothing() {
            shifts.push(shift);
        }
    }
    Set { word: word.to_string(), face, rung, width: galley.rect.width() + shift, galley, shifts }
}

// ---------------------------------------------------------------------------------- words ----

/// A word to draw: where its middle stands, turned by `angle`, stretched by `scale`. `fill` is
/// how much of it is sung (filling from the left with a soft edge) and in which colour, `glow`
/// the light about its letters; `smear` drags copies of it along a motion, `soft` rings them
/// round it (out of focus); `each` moves its letters one by
/// one, and `onto` carries each corner of them onto the screen in place of `at` (a curve, a
/// lens, 3D; None: that corner is behind the eye), `zoom` saying how much larger that shows it.
struct Piece {
    text: Text,
    at: Pos2,
    angle: f32,
    scale: Vec2,
    colour: Color32,
    fill: Option<(f32, Color32)>,
    glow: (f32, Color32),
    smear: Vec2,
    soft: f32,
    zoom: f32,
    each: Option<Box<dyn Fn(Letter) -> Option<Move>>>,
    onto: Option<Box<dyn Fn(Vec2) -> Option<Pos2>>>,
}

/// A letter of a word: the `i`th, its middle `mid` from the word's middle.
#[derive(Clone, Copy)]
struct Letter {
    i: usize,
    mid: Vec2,
}

/// How a letter stands off its place: moved `by`, turned, sized, and how strongly it shows.
#[derive(Clone, Copy)]
struct Move {
    by: Vec2,
    turn: f32,
    size: f32,
    alpha: f32,
}

impl Move {
    const STILL: Move = Move { by: Vec2::ZERO, turn: 0.0, size: 1.0, alpha: 1.0 };
}

/// What a look draws over the light, in order: words, and the shapes about them.
enum Draw {
    Word(Piece),
    Shape(egui::Shape),
}

/// One copy of a word as it is drawn: in its colours at a strength, or as light of the glow's
/// colour.
#[derive(Clone, Copy)]
enum Pass {
    Plain(f32),
    Glow(f32),
}

impl Piece {
    fn turn(&mut self, angle: f32) -> &mut Self {
        self.angle = angle;
        self
    }

    fn scale(&mut self, x: f32, y: f32) -> &mut Self {
        self.scale = vec2(x, y);
        self
    }

    fn fill(&mut self, sung: f32, colour: Color32) -> &mut Self {
        self.fill = Some((sung, colour));
        self
    }

    fn glow_in(&mut self, colour: Color32, glow: f32) -> &mut Self {
        self.glow = (glow, colour);
        self
    }

    fn smear(&mut self, by: Vec2) -> &mut Self {
        self.smear = by;
        self
    }

    fn soft(&mut self, radius: f32) -> &mut Self {
        self.soft = radius;
        self
    }

    fn zoom(&mut self, zoom: f32) -> &mut Self {
        self.zoom = zoom;
        self
    }

    fn each(&mut self, each: impl Fn(Letter) -> Option<Move> + 'static) -> &mut Self {
        self.each = Some(Box::new(each));
        self
    }

    fn onto(&mut self, onto: impl Fn(Vec2) -> Option<Pos2> + 'static) -> &mut Self {
        self.onto = Some(Box::new(onto));
        self
    }

    /// Seen through a lens about `c`, bulging by `strength` within `radius`, leaning by `lean`
    /// (as it stands now: set last).
    fn bulge(&mut self, c: Pos2, radius: f32, strength: f32, lean: f32) -> &mut Self {
        let (at, turn, scale) = (self.at, Rot2::from_angle(self.angle), self.scale);
        self.zoom = 1.0 + strength;
        self.onto(move |v| {
            let d = at + turn * (vec2(v.x - v.y * lean, v.y) * scale) - c;
            Some(c + d * (1.0 + strength * (1.0 - (d.length() / radius).powi(2)).max(0.0)))
        })
    }

    /// Its letters as quads of the font atlas (`texel`: one texel of it in uv), in each copy it
    /// is drawn as.
    fn mesh(&self, texel: Vec2, mesh: &mut Mesh) {
        struct Cell {
            pos: [Pos2; 4],
            uv: [Pos2; 4],
            colour: [Color32; 4],
            lit: [f32; 4],
        }
        let set = &self.text.set;
        let unit = self.text.size / set.rung;
        let mid = vec2(set.galley.rect.min.x + set.width / 2.0, set.galley.rect.center().y);
        let turn = Rot2::from_angle(self.angle);
        let place = |v: Vec2| match &self.onto {
            Some(onto) => onto(v),
            None => Some(self.at + turn * (v * self.scale)),
        };
        // The fill's soft edge, two fifths of the type's size wide: sung left of it, waiting right.
        let soft = self.text.size * 0.4;
        let half = self.text.width() / 2.0;
        let edge = self.fill.map(|(k, _)| -half - soft / 2.0 + k.clamp(0.0, 1.0) * (2.0 * half + soft));
        let waiting = |x: f32| edge.map_or(0.0, |e| ((x - e) / soft + 0.5).clamp(0.0, 1.0));
        let tint = |x: f32| match self.fill {
            Some((_, sung)) => holo::mix(sung, self.colour, waiting(x)),
            None => self.colour,
        };
        // (A curve or a lens bends a letter too: cut into cells, it bends with it.)
        let grid: &[f32] = if self.onto.is_some() { &[0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0] } else { &[0.0, 1.0] };
        let mut cells: Vec<Cell> = Vec::new();
        let mut k = 0;
        for row in &set.galley.rows {
            let quads = row.visuals.mesh.vertices[row.visuals.glyph_vertex_range.clone()].chunks_exact(4);
            for (i, q) in quads.enumerate() {
                let shift = vec2(set.shifts.get(k).copied().unwrap_or(0.0), 0.0);
                k += 1;
                let local = |p: Pos2| (p.to_vec2() + shift - mid) * unit;
                let (lt, rb) = (local(q[0].pos), local(q[3].pos));
                let centre = (lt + rb) / 2.0;
                let m = match &self.each {
                    Some(each) => match each(Letter { i, mid: centre }) {
                        Some(m) => m,
                        None => continue,
                    },
                    None => Move::STILL,
                };
                let spin = Rot2::from_angle(m.turn);
                // (Cut where the fill's edge begins and ends, so its colours run true.)
                let mut us = grid.to_vec();
                if let Some(e) = edge {
                    for x in [e - soft / 2.0, e + soft / 2.0] {
                        let u = (x - lt.x) / (rb.x - lt.x).max(1e-3);
                        if u > 0.0 && u < 1.0 {
                            us.push(u);
                        }
                    }
                    us.sort_by(f32::total_cmp);
                }
                let corner = |u: f32, v: f32| {
                    let rest = lt + (rb - lt) * vec2(u, v);
                    let uv = q[0].uv + (q[3].uv - q[0].uv) * vec2(u, v);
                    let at = place(centre + m.by + spin * ((rest - centre) * m.size))?;
                    Some((at, pos2(uv.x * texel.x, uv.y * texel.y), holo::a(tint(rest.x), m.alpha), (1.0 - waiting(rest.x)) * m.alpha))
                };
                for across in us.windows(2) {
                    for down in grid.windows(2) {
                        if let (Some(a), Some(b), Some(c), Some(d)) = (corner(across[0], down[0]), corner(across[1], down[0]), corner(across[0], down[1]), corner(across[1], down[1])) {
                            cells.push(Cell { pos: [a.0, b.0, c.0, d.0], uv: [a.1, b.1, c.1, d.1], colour: [a.2, b.2, c.2, d.2], lit: [a.3, b.3, c.3, d.3] });
                        }
                    }
                }
            }
        }
        let em = self.text.size * self.scale.x.abs().max(self.scale.y.abs());
        let ring = |radius: f32, turned: f32| (0..8).map(move |k| Vec2::angled(turned + k as f32 * TAU / 8.0) * radius);
        let mut passes: Vec<(Vec2, Pass)> = Vec::new();
        if self.glow.0 > 0.0 {
            passes.extend(ring(em * 0.05, 0.0).chain(ring(em * 0.11, TAU / 16.0)).map(|by| (by, Pass::Glow(0.07 * self.glow.0))));
        }
        if self.smear.length() > 1.0 {
            passes.extend((0..7).map(|k| (self.smear * (k as f32 / 6.0 - 0.5), Pass::Plain(0.3))));
        } else if self.soft > 0.5 {
            passes.extend(ring(self.soft, 0.0).map(|by| (by, Pass::Plain(0.2))));
            passes.push((Vec2::ZERO, Pass::Plain(0.3)));
        } else {
            passes.push((Vec2::ZERO, Pass::Plain(1.0)));
        }
        for (by, pass) in passes {
            for cell in &cells {
                let first = mesh.vertices.len() as u32;
                mesh.vertices.extend((0..4).map(|k| Vertex {
                    pos: cell.pos[k] + by,
                    uv: cell.uv[k],
                    color: match pass {
                        Pass::Plain(a) => holo::a(cell.colour[k], a),
                        Pass::Glow(a) => holo::lit(self.glow.1, a * cell.lit[k]),
                    },
                }));
                mesh.indices.extend([first, first + 1, first + 2, first + 2, first + 1, first + 3]);
            }
        }
    }
}

// ---------------------------------------------------------------------------------- a look ----

/// What a look draws with: the screen, the song, its colours, the line being sung, and what it
/// has drawn so far.
struct Cx<'a> {
    p: &'a Painter,
    r: Rect,
    style: Style,
    s: &'a Shown<'a>,
    /// The size the line being sung is set at.
    base: f32,
    /// The song's colour; the light further back; the words.
    main: Color32,
    deep: Color32,
    ink: Color32,
    /// The line being sung (`index` of `lines`), `since` seconds ago (below 0 as it comes on),
    /// sung over `length`.
    lines: &'a [(f32, String)],
    index: usize,
    since: f32,
    length: f32,
    light: Light,
    out: Vec<Draw>,
}

/// A line set in rows: each word, where its middle stands from the block's top left, and when it
/// is sung (0-1 of the line).
struct Block {
    words: Vec<Laid>,
    size: Vec2,
}

struct Laid {
    text: Text,
    at: Vec2,
    from: f32,
    to: f32,
}

impl<'a> Cx<'a> {
    /// A word in a face.
    fn tf(&self, face: Face, word: &str, size: f32) -> Text {
        text(self.p, face, word, size)
    }

    /// A word in the song's face.
    fn t(&self, word: &str, size: f32) -> Text {
        self.tf(self.style.face, word, size)
    }

    /// As large as `size`, but no wider than `width`.
    fn fit(&self, face: Face, word: &str, size: f32, width: f32) -> Text {
        let t = self.tf(face, word, size);
        if t.width() <= width {
            return t;
        }
        t.sized(self.p, size * width / t.width())
    }

    fn put(&mut self, text: Text, at: Pos2, colour: Color32) -> &mut Piece {
        self.out.push(Draw::Word(Piece {
            text,
            at,
            angle: 0.0,
            scale: Vec2::splat(1.0),
            colour,
            fill: None,
            glow: (0.0, colour),
            smear: Vec2::ZERO,
            soft: 0.0,
            zoom: 1.0,
            each: None,
            onto: None,
        }));
        match self.out.last_mut() {
            Some(Draw::Word(piece)) => piece,
            _ => unreachable!("a word was just put"),
        }
    }

    fn shape(&mut self, shape: impl Into<egui::Shape>) {
        self.out.push(Draw::Shape(shape.into()));
    }

    /// The line `d` lines from the one being sung.
    fn line(&self, d: isize) -> Option<&'a str> {
        let lines = self.lines;
        usize::try_from(self.index as isize + d).ok().and_then(|i| lines.get(i)).map(|l| l.1.as_str())
    }

    /// The words of the line being sung, and from when to when each is sung (s into the line).
    fn words(&self) -> Vec<(&'a str, f32, f32)> {
        let words = party_lyrics::words_of(self.line(0).unwrap_or(""));
        (0..words.len()).map(|i| (words[i].0, words[i].1 * self.length, words.get(i + 1).map_or(1.0, |w| w.1) * self.length)).collect()
    }

    /// The word being sung (the last begun) and how long ago it began (below 0 before the first).
    fn hero(&self, words: &[(&str, f32, f32)]) -> (usize, f32) {
        let i = words.iter().rposition(|w| w.1 <= self.since).unwrap_or(0);
        (i, self.since - words.get(i).map_or(0.0, |w| w.1))
    }

    /// How long the line has been on the screen (s).
    fn age(&self) -> f32 {
        self.since + party_lyrics::EARLY
    }

    /// How much of a word sung from `from` to `to` (s into the line) is sung now (0-1): a breath
    /// early, as the eye reads ahead of the ear.
    fn sung(&self, from: f32, to: f32) -> f32 {
        ((self.since + 0.06 - from) / (to - from).max(0.08)).clamp(0.0, 1.0)
    }

    /// `line` set in rows no wider than `width`, at most `rows` of them, as large as `size`
    /// allows, left or centred; the rows as even as they can be, so no word stands alone.
    fn block(&self, face: Face, line: &str, size: f32, width: f32, rows: usize, centred: bool) -> Block {
        let words = party_lyrics::words_of(line);
        // (Measured once at one size and scaled: the search lays nothing out.)
        let measured: Vec<f32> = words.iter().map(|(w, _)| self.tf(face, w, 100.0).width() / 100.0).collect();
        let gap = if face == Face::Mono { 0.6 } else { 0.27 };
        let fill = |size: f32, room: f32| -> Vec<Vec<usize>> {
            let mut set: Vec<(Vec<usize>, f32)> = vec![(Vec::new(), 0.0)];
            for (i, w) in measured.iter().enumerate() {
                let w = w * size;
                match set.last_mut() {
                    Some(row) if row.0.is_empty() || row.1 + gap * size + w <= room => {
                        row.1 += if row.0.is_empty() { w } else { gap * size + w };
                        row.0.push(i);
                    }
                    _ => set.push((vec![i], w)),
                }
            }
            set.into_iter().map(|(row, _)| row).collect()
        };
        let widest = measured.iter().copied().fold(0.0, f32::max);
        let mut size = size;
        let mut set = fill(size, width);
        for _ in 0..16 {
            if set.len() <= rows.max(1) && widest * size <= width {
                break;
            }
            size *= 0.9;
            set = fill(size, width);
        }
        // Even rows: the narrowest room that still takes as many.
        if set.len() > 1 {
            let total: f32 = measured.iter().sum::<f32>() * size + gap * size * (measured.len() - 1) as f32;
            let mut room = (total / set.len() as f32).max(widest * size);
            while room < width {
                let even = fill(size, room);
                if even.len() <= set.len() {
                    set = even;
                    break;
                }
                room *= 1.04;
            }
        }
        // Placed as drawn: each size sets its letters on whole pixels, so a word is not quite as
        // wide at one size as at another; a block a hair too wide is set a hair smaller.
        let mut texts: Vec<Text> = Vec::new();
        let mut wide = 0.0;
        for attempt in 0..4 {
            texts = words.iter().map(|(w, _)| self.tf(face, w, size)).collect();
            let row_width = |row: &[usize]| row.iter().map(|&i| texts[i].width()).sum::<f32>() + gap * size * row.len().saturating_sub(1) as f32;
            wide = set.iter().map(|row| row_width(row)).fold(0.0, f32::max);
            if wide <= width || attempt == 3 {
                break;
            }
            size *= width / wide * 0.995;
        }
        let step = size * 1.13;
        let mut laid = Vec::new();
        for (k, row) in set.iter().enumerate() {
            let row_width = row.iter().map(|&i| texts[i].width()).sum::<f32>() + gap * size * row.len().saturating_sub(1) as f32;
            let mut x = if centred { (wide - row_width) / 2.0 } else { 0.0 };
            for &i in row {
                let w = texts[i].width();
                laid.push(Laid { text: texts[i].clone(), at: vec2(x + w / 2.0, (k as f32 + 0.5) * step), from: words[i].1, to: words.get(i + 1).map_or(1.0, |next| next.1) });
                x += w + gap * size;
            }
        }
        Block { size: vec2(wide, set.len() as f32 * step), words: laid }
    }
}

pub(super) fn paint(p: &Painter, r: Rect, s: &Shown) {
    let style = party_lyrics::style(s.title, s.artist);
    let _worn = crate::holo_theme::wear(Some(style.theme));
    let t = holo::theme();
    keep_atlas(p);
    p.rect_filled(r, 0.0, Color32::BLACK);
    let moment = s.lines.map(|lines| (lines, party_lyrics::moment(lines, s.position)));
    let mut cx = Cx {
        p,
        r,
        style,
        s,
        base: (r.height() * 0.085).min(r.width() * 0.07),
        main: t.accent(),
        deep: t.deep(),
        ink: t.ink(),
        lines: &[],
        index: 0,
        since: 0.0,
        length: 1.0,
        light: Light::glowing(p, "party-light", r, 140),
        out: Vec::new(),
    };
    // (A look on paper, or in black and white, stands on a ground of its own while it sings.)
    let sung = matches!(moment, Some((lines, Moment::Line { index, .. })) if !lines[index].1.trim().is_empty());
    if !(sung && style.motion.paper()) {
        aura(p, r, s, if style.scene == Scene::Haze { 1.3 } else { 1.0 });
        scene(p, &mut cx.light, r, &style, s);
        grain(p, r, s.now);
    }
    let status = match (s.lines, s.title.is_empty(), s.none) {
        (_, true, _) => "Waiting for music",
        (None, _, true) => "No timed lyrics for this song",
        (None, ..) => "Finding the lyrics",
        _ => "",
    };
    match moment {
        Some((lines, Moment::Line { index, since, length })) => {
            (cx.lines, cx.index, cx.since, cx.length) = (lines, index, since, length);
            styles::sing(&mut cx);
        }
        Some((lines, Moment::Before { next, wait })) => card(&mut cx, status, Some((wait, lines[next].1.as_str()))),
        _ => card(&mut cx, status, None),
    }
    // (A glowing word lights the air about it too.)
    for piece in cx.out.iter().filter_map(|d| match d {
        Draw::Word(piece) if piece.glow.0 > 0.0 && piece.onto.is_none() => Some(piece),
        _ => None,
    }) {
        let (w, turn) = (piece.text.width() * piece.scale.x, Rot2::from_angle(piece.angle));
        for k in [-0.33, 0.0, 0.33] {
            cx.light.haze(piece.at + turn * vec2(w * k, 0.0), piece.glow.0 * 0.5 * (1.0 + s.kick));
        }
    }
    cx.light.paint(p);
    draw(p, cx.out);
}

/// Everything a look drew, in order: each word first set at the size it shows at, then all of
/// them from the font atlas as it stands now (it may have grown this frame).
fn draw(p: &Painter, mut out: Vec<Draw>) {
    for d in &mut out {
        if let Draw::Word(piece) = d {
            let shown = piece.text.size * piece.scale.x.abs().max(piece.scale.y.abs()) * piece.zoom;
            if rung(shown) != piece.text.set.rung {
                piece.text.set = text(p, piece.text.set.face, &piece.text.set.word, shown).set;
            }
        }
    }
    let texel = p.ctx().fonts(|f| {
        let [w, h] = f.font_image_size();
        vec2(1.0 / w as f32, 1.0 / h as f32)
    });
    let mut words = Mesh::with_texture(egui::TextureId::default());
    for d in out {
        match d {
            Draw::Word(piece) => piece.mesh(texel, &mut words),
            Draw::Shape(shape) => {
                p.add(std::mem::replace(&mut words, Mesh::with_texture(egui::TextureId::default())));
                p.add(shape);
            }
        }
    }
    p.add(words);
}

// ---------------------------------------------------------------------------------- motion ----

/// A spring let go `t` seconds ago, from 0 towards 1, the way Apple's move: settling in about
/// `response` seconds, overshooting a little below a `damping` of 1.
fn spring(t: f32, response: f32, damping: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    let w = TAU / response;
    if damping >= 1.0 {
        return 1.0 - (1.0 + w * t) * (-w * t).exp();
    }
    let wd = w * (1.0 - damping * damping).sqrt();
    1.0 - (-damping * w * t).exp() * ((wd * t).cos() + damping * w / wd * (wd * t).sin())
}

/// The spring nearly every move rides on.
fn go(t: f32) -> f32 {
    spring(t, 0.5, 0.86)
}

/// 0 below 0, 1 above 1, smooth between.
fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Repeatable chance (0-1) for thing `i`.
fn rnd(i: u32, salt: u32) -> f32 {
    let x = (i.wrapping_mul(0x9E37_79B9) ^ salt.wrapping_mul(0x85EB_CA6B)).wrapping_mul(0xC2B2_AE35);
    (x >> 8) as f32 / 16_777_216.0
}

/// Where a point (x right, y down, z away from Sir; 0 on the screen, about `c`) is seen from an
/// eye `eye` in front of the screen (None: behind it).
fn seen(c: Pos2, eye: f32, [x, y, z]: [f32; 3]) -> Option<Pos2> {
    (z > -eye * 0.9).then(|| c + vec2(x, y) * (eye / (eye + z)))
}

/// Turned about the upright axis.
fn yaw([x, y, z]: [f32; 3], a: f32) -> [f32; 3] {
    let (s, c) = a.sin_cos();
    [x * c + z * s, y, z * c - x * s]
}

/// Tipped about the level axis: a positive angle tips the top away.
fn pitch([x, y, z]: [f32; 3], a: f32) -> [f32; 3] {
    let (s, c) = a.sin_cos();
    [x, y * c + z * s, z * c - y * s]
}

// ------------------------------------------------------------------------------ behind them ----

/// The song's colours as light drifting through the dark, the way a phone shows an album's behind
/// its lyrics: five clouds on slow paths of their own (on `drift`, quicker as the music grows),
/// one mesh of colours, darker towards the edges; the kick lifts it a breath.
fn aura(p: &Painter, r: Rect, s: &Shown, strength: f32) {
    let t = holo::theme();
    let (a, d) = (t.accent(), t.deep());
    let clouds = [(a, 1.0), (d, 1.0), (holo::mix(a, d, 0.5), 0.8), (holo::mix(d, Color32::BLACK, 0.45), 0.9), (holo::mix(a, Color32::WHITE, 0.25), 0.4)];
    let size = r.width().max(r.height());
    let centres: Vec<(Pos2, f32, [f32; 3])> = clouds
        .iter()
        .enumerate()
        .map(|(k, (colour, weight))| {
            let f = k as f32;
            let at = r.center() + vec2(r.width() * 0.4 * (s.drift * 0.05 * (1.0 + 0.23 * f) + f * 1.9).sin(), r.height() * 0.38 * (s.drift * 0.043 * (1.0 + 0.17 * f) + f * 2.7).cos());
            let radius = size * (0.34 + 0.06 * (s.drift * 0.07 + f).sin()) * (1.0 + 0.03 * s.kick);
            (at, radius, [colour.r(), colour.g(), colour.b()].map(|c| f32::from(c) / 255.0 * weight))
        })
        .collect();
    let lift = strength * (0.3 + 0.05 * s.kick + 0.04 * s.level);
    let (cols, rows) = (40, 24);
    let mut mesh = Mesh::default();
    for j in 0..=rows {
        for i in 0..=cols {
            let at = pos2(r.left() + r.width() * i as f32 / cols as f32, r.top() + r.height() * j as f32 / rows as f32);
            let mut c = [0.0f32; 3];
            for (centre, radius, colour) in &centres {
                let w = (-(at - *centre).length_sq() / (radius * radius) * 1.8).exp();
                for (sum, part) in c.iter_mut().zip(colour) {
                    *sum += part * w;
                }
            }
            let edge = ((at - r.center()) / (r.size() / 2.0)).length();
            let shade = lift * (1.0 - 0.62 * smooth((edge - 0.45) / 0.8));
            let [red, green, blue] = c.map(|x| ((x / (1.0 + x)) * 2.0 * shade * 255.0).clamp(0.0, 255.0) as u8);
            mesh.colored_vertex(at, Color32::from_rgb(red, green, blue));
        }
    }
    for j in 0..rows {
        for i in 0..cols {
            let a = (j * (cols + 1) + i) as u32;
            let below = a + cols as u32 + 1;
            mesh.add_triangle(a, a + 1, below);
            mesh.add_triangle(a + 1, below + 1, below);
        }
    }
    p.add(mesh);
}

/// A breath of film grain over the light, two hundredths at most, light and dark: a dark
/// gradient on a screen of 256 steps shows its steps as bands, and grain hides them.
fn grain(p: &Painter, r: Rect, now: f32) {
    const SIDE: usize = 128;
    let ctx = p.ctx();
    let id = egui::Id::new("party-grain");
    // (Read first, set outside: the context's lock is not re-entrant.)
    let kept: Option<egui::TextureHandle> = ctx.data_mut(|d| d.get_temp(id));
    let handle = match kept {
        Some(handle) => handle,
        None => {
            let pixels = (0..SIDE * SIDE)
                .map(|i| {
                    let a = (rnd(i as u32, 91) * 6.0) as u8;
                    if rnd(i as u32, 92) > 0.5 {
                        Color32::from_rgba_premultiplied(a, a, a, a)
                    } else {
                        Color32::from_rgba_premultiplied(0, 0, 0, a)
                    }
                })
                .collect();
            let handle = ctx.load_texture("party-grain", egui::ColorImage { size: [SIDE, SIDE], pixels }, egui::TextureOptions::NEAREST_REPEAT);
            ctx.data_mut(|d| d.insert_temp(id, handle.clone()));
            handle
        }
    };
    let jump = (now * 12.0).floor() as u32;
    let mut mesh = Mesh::with_texture(handle.id());
    mesh.add_rect_with_uv(r, Rect::from_min_size(pos2(rnd(jump, 93), rnd(jump, 94)), r.size() / SIDE as f32), Color32::WHITE);
    p.add(mesh);
}

/// What moves behind the words, faintly, so they read over it; and a little dust rising.
fn scene(p: &Painter, light: &mut Light, r: Rect, style: &Style, s: &Shown) {
    let t = holo::theme();
    let (accent, deep, ink) = (t.accent(), t.deep(), t.ink());
    let (c, diag, run) = (r.center(), r.size().length(), s.drift);
    let mut lines = Light::new(p);
    match style.scene {
        // (The aura is its own, stronger.)
        Scene::Haze => {}
        // Apple's glow round the edge of the screen: the song's colours flowing round it, a
        // bright rim and a soft light falling inwards, flaring with the kick.
        Scene::Edge => {
            let n = 360;
            let hues = [accent, holo::mix(accent, deep, 0.5), deep, holo::mix(deep, Color32::WHITE, 0.35), accent];
            let colour = |i: usize, strength: f32| {
                let k = (i as f32 / n as f32 * 2.0 + run * 0.1).rem_euclid(1.0) * 4.0;
                let j = (k as usize).min(3);
                holo::lit(holo::mix(hues[j], hues[j + 1], k - j as f32), strength)
            };
            let glow = 0.5 + 0.3 * s.level + 0.4 * s.kick;
            let rim = r.shrink(1.0);
            let reach = r.height() * (0.08 + 0.04 * s.kick);
            let round = |e: Rect| -> Vec<Pos2> {
                let around = 2.0 * (e.width() + e.height());
                (0..=n).map(|i| along_edge(e, around * (i % n) as f32 / n as f32)).collect()
            };
            let (outer, near, inside) = (round(rim), round(rim.shrink(reach * 0.25)), round(rim.shrink(reach)));
            let shade = |strength: f32| -> Vec<Color32> { (0..=n).map(|i| colour(i % n, strength * glow)).collect() };
            // (A light falling off inwards, steeply and then gently: a glow, never a frame.)
            let (edge, half) = (shade(0.4), shade(0.12));
            lines.sheet(&near, &outer, &half, &edge);
            lines.sheet(&inside, &near, &[Color32::TRANSPARENT], &half);
            light.ribbon(&outer[..n], &shade(0.5)[..n], true, 1.5 + 2.0 * s.kick);
        }
        // The music's spectrum as a row of fine capsules low on the screen.
        Scene::Bars => {
            let n = s.bands.len().max(1);
            let w = r.width() * 0.56 / n as f32;
            let (left, bottom) = (c.x - r.width() * 0.28, r.bottom() - r.height() * 0.08);
            for (i, v) in s.bands.iter().enumerate() {
                let x = left + (i as f32 + 0.5) * w;
                let h = (v * r.height() * 0.09).max(w * 0.4);
                lines.seg(pos2(x, bottom), pos2(x, bottom - h), w * 0.4, holo::lit(holo::mix(ink, accent, *v), 0.12 + 0.3 * v));
            }
        }
        // A tunnel of frames the screen's own shape, rushing out of the middle.
        Scene::Tunnel => {
            for i in 0..7 {
                let z = (run * 0.09 + i as f32 / 7.0).fract();
                let k = z * z;
                let frame = Rect::from_center_size(c, r.size() * (0.04 + 1.1 * k));
                let strength = (z * (1.0 - z) * 2.4).min(1.0) * (0.13 + 0.2 * s.level + 0.25 * s.kick);
                lines.neon(&rounded(frame, frame.height() * 0.08), true, 0.6 + 1.8 * k, holo::lit(holo::mix(deep, accent, z), strength), 0.5);
            }
        }
        // Stars streaming out of the middle, faster and longer as the music grows.
        Scene::Stars => {
            for i in 0..150 {
                let dir = Vec2::angled(rnd(i, 1) * TAU);
                let d = (run * 0.08 * (0.6 + rnd(i, 2)) + rnd(i, 3)).fract();
                let at = c + dir * (0.03 + d * d) * diag * 0.55;
                let length = (3.0 + 55.0 * d * d) * (0.6 + s.level + 0.8 * s.kick);
                lines.seg(at, at - dir * length, 0.5 + 1.3 * d, holo::lit(if i % 4 == 0 { accent } else { ink }, d * 0.42));
            }
        }
        // Light rising behind a horizon, a fine bright line, and the floor running to it.
        Scene::Horizon => {
            let horizon = r.top() + r.height() * 0.8;
            let mut sky = Mesh::default();
            let (warm, glow) = (holo::lit(accent, 0.2 + 0.08 * s.kick), holo::lit(deep, 0.1));
            for (y, colour) in [(horizon - r.height() * 0.45, Color32::TRANSPARENT), (horizon, warm), (r.bottom(), glow)] {
                sky.colored_vertex(pos2(r.left(), y), colour);
                sky.colored_vertex(pos2(r.right(), y), colour);
            }
            for k in [0u32, 2] {
                sky.add_triangle(k, k + 1, k + 2);
                sky.add_triangle(k + 1, k + 3, k + 2);
            }
            p.add(sky);
            light.seg(pos2(r.left(), horizon), pos2(r.right(), horizon), 1.2, holo::lit(holo::mix(accent, Color32::WHITE, 0.4), 0.55 + 0.3 * s.kick));
            for j in 0..10 {
                let z = (j as f32 / 10.0 + run * 0.12).fract();
                let y = horizon + (r.bottom() - horizon) * z.powf(2.3);
                lines.seg(pos2(r.left(), y), pos2(r.right(), y), 0.6 + 1.2 * z, holo::lit(ink, 0.1 * z));
            }
        }
    }
    lines.paint(p);
    for i in 0..40 {
        let y = r.bottom() - (s.now * 0.025 * (0.5 + rnd(i, 5)) + rnd(i, 6)).fract() * r.height();
        let x = r.left() + rnd(i, 7) * r.width() + (s.now * 0.3 + i as f32).sin() * 10.0;
        light.grain(pos2(x, y), 0.8 + 1.4 * rnd(i, 8), holo::lit(ink, 0.12 + 0.25 * s.bass + 0.3 * s.snap));
    }
}

/// The point `d` along the edge of `e`, clockwise from its top left corner.
fn along_edge(e: Rect, d: f32) -> Pos2 {
    let (w, h) = (e.width(), e.height());
    match d {
        d if d < w => pos2(e.left() + d, e.top()),
        d if d < w + h => pos2(e.right(), e.top() + d - w),
        d if d < 2.0 * w + h => pos2(e.right() - (d - w - h), e.bottom()),
        d => pos2(e.left(), e.bottom() - (d - 2.0 * w - h)),
    }
}

/// The outline of `e` with its corners rounded by `radius`, clockwise from the top left.
fn rounded(e: Rect, radius: f32) -> Vec<Pos2> {
    let radius = radius.min(e.width() / 2.0).min(e.height() / 2.0);
    let corners = [(e.left_top() + vec2(radius, radius), 0.5), (e.right_top() + vec2(-radius, radius), 0.75), (e.right_bottom() - vec2(radius, radius), 0.0), (e.left_bottom() + vec2(radius, -radius), 0.25)];
    corners.iter().flat_map(|(c, start)| (0..=6).map(move |k| holo::polar(*c, radius, (start + k as f32 / 24.0) * TAU))).collect()
}

// ---------------------------------------------------------------------------------- pauses ----

/// Between the singing: the song's title and artist where the words stand, and in a pause
/// Apple's three dots, lighting one by one as the next line comes, its words waiting beneath.
fn card(cx: &mut Cx, status: &str, coming: Option<(f32, &str)>) {
    use holo::party_face::{BOLD, MEDIUM};
    let (r, base, ink) = (cx.r, cx.base, cx.ink);
    let (left, width) = (r.left() + r.width() * 0.08, r.width() * 0.7);
    let mut y = r.top() + r.height() * 0.34;
    if !coming.is_some_and(|(wait, _)| wait < 3.0) {
        let title = if cx.s.title.is_empty() { "Party lyrics" } else { cx.s.title };
        let block = cx.block(BOLD, title, base * 1.1, width, 2, false);
        for w in &block.words {
            cx.put(w.text.clone(), pos2(left, y) + w.at, holo::a(ink, 0.94));
        }
        y += block.size.y + base * 0.2;
        for (line, size, alpha) in [(cx.s.artist, 0.5, 0.62), (status, 0.32, 0.42)] {
            if line.is_empty() {
                continue;
            }
            let t = cx.fit(MEDIUM, line, base * size, width);
            let (w, h) = (t.width(), t.height());
            cx.put(t, pos2(left + w / 2.0, y + h / 2.0), holo::a(ink, alpha));
            y += h * 1.3;
        }
        y += base * 0.5;
    }
    if let Some((wait, next)) = coming {
        dots(cx, pos2(left, y + base * 0.2), 1.0 - wait.min(3.0) / 3.0);
        if wait < 3.0 {
            let block = cx.block(BOLD, next, base, width, 3, false);
            let top = y + base * 0.75;
            for w in &block.words {
                cx.put(w.text.clone(), pos2(left, top) + w.at, holo::a(ink, 0.3 * (1.0 - wait / 3.0))).soft(base * 0.04);
            }
        }
    }
}

/// Apple's three dots in a pause, breathing; each lights as a third of the wait passes.
fn dots(cx: &mut Cx, at: Pos2, progress: f32) {
    let size = cx.base * 0.15;
    let breathe = 1.0 + 0.1 * (cx.s.now * TAU / 1.8).sin() + 0.08 * cx.s.kick;
    for k in 0..3 {
        let lit = (progress * 3.0 - k as f32).clamp(0.0, 1.0);
        let centre = at + vec2(size * (0.5 + 2.3 * k as f32), 0.0);
        let colour = holo::a(cx.ink, 0.3 + 0.7 * lit);
        cx.shape(egui::Shape::circle_filled(centre, size * 0.5 * breathe * (0.85 + 0.15 * lit), colour));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::party_lyrics::{Motion, MOTIONS};

    const LINES: [(f32, &str); 4] = [(10.0, "We light the city up tonight"), (14.0, "Every word in a colour of its own and the bass shakes the whole room down"), (20.0, "Hey"), (24.0, "")];

    /// The song `title` at `position` (s), saved as a picture called `name` (none: no picture).
    fn render(title: &str, position: f32, bass: f32, name: &str) -> crate::ui_snapshot::Canvas {
        let lines: Vec<(f32, String)> = LINES.iter().map(|(t, l)| (*t, l.to_string())).collect();
        let bands: Vec<f32> = (0..32).map(|i| 0.2 + 0.6 * ((i as f32 * 0.7).sin() * 0.5 + 0.5)).collect();
        let mut snap = crate::ui_snapshot::Snapshot::new(vec2(1280.0, 720.0));
        let canvas = snap.render(2, |ctx| {
            holo::install_fonts(ctx);
            let shown = Shown { title, artist: "Max Mustermann", lines: Some(&lines), none: false, position, now: 3.7, drift: 3.7, bass, kick: bass * 0.8, snap: 0.2, level: 0.6, bands: &bands };
            egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| paint(ui.painter(), ui.max_rect(), &shown));
        });
        if !name.is_empty() {
            canvas.save(name);
        }
        canvas
    }

    /// A title whose look moves its words this way.
    fn song_with(motion: Motion) -> String {
        (0..).map(|i| format!("Song {i}")).find(|title| party_lyrics::style(title, "Max Mustermann").motion == motion).expect("a song of every motion")
    }

    /// Every look as a line comes on, mid-line and as a word comes: the words being read bright
    /// and sharp (or dark on a light card or page), and white words reading at 4.5 : 1 or better
    /// (black ones at 7 : 1 on a card) over most of the screen (but on paper).
    #[test]
    fn party_lyrics_fill_the_screen_in_every_look() {
        let _look = crate::holo_theme::look_for_pictures();
        // (Every look is drawn before any is judged: the pictures are wanted whole.)
        let mut faults = Vec::new();
        for motion in MOTIONS {
            let title = song_with(motion);
            let style = party_lyrics::style(&title, "Max Mustermann");
            let name = format!("party_{motion:?}").to_lowercase();
            render(&title, 10.5, 0.3, &format!("{name}_a"));
            render(&title, 12.45, 0.9, &format!("{name}_c"));
            let canvas = render(&title, 12.0, 0.7, &format!("{name}_b"));
            let sum = |x: usize, y: usize| canvas.pixel(x, y).iter().map(|&v| u32::from(v)).sum::<u32>();
            let (mut bright, mut inked, mut reads) = (0, 0, 0);
            for y in 0..canvas.height {
                for x in 0..canvas.width {
                    let [r, g, b] = canvas.pixel(x, y);
                    bright += usize::from(r.min(g).min(b) > 215);
                    // (Dark letters on a light card or page: dark beside light.)
                    inked += usize::from(sum(x, y) < 90 && [x.saturating_sub(5), (x + 5).min(canvas.width - 1)].into_iter().any(|n| sum(n, y) > 330));
                    // (White reads on it, or black does, as on a card: neither on a murky middle.)
                    let colour = Color32::from_rgb(r, g, b);
                    reads += usize::from(holo::contrast(colour, Color32::WHITE) >= 4.5 || holo::contrast(colour, Color32::BLACK) >= 7.0);
                }
            }
            let words = if motion.paper() { inked } else { bright + inked };
            let share = reads as f32 / (canvas.width * canvas.height) as f32;
            eprintln!("{motion:?} ({:?}): {words} pixels of words, words read on {:.1} % of the screen", style.scene, share * 100.0);
            if words < 400 {
                faults.push(format!("{motion:?} ({:?}): only {words} pixels of words to read", style.scene));
            }
            if !motion.paper() && share < 0.85 {
                faults.push(format!("{motion:?} ({:?}): words read on only {:.1} % of the screen", style.scene, share * 100.0));
            }
        }
        // The compositions a cut-scene look cuts between, one a word of the first line.
        for (n, position) in [10.2, 10.5, 11.25, 11.7, 12.3, 12.6].into_iter().enumerate() {
            render(&song_with(Motion::Cutscene), position, 0.5, &format!("party_cutscene_{n}"));
        }
        // Between lines, the title and the countdown; before anything plays, his own card.
        render(&song_with(Motion::Sweep), 8.2, 0.0, "party_countdown");
        render(&song_with(Motion::Sweep), 4.0, 0.0, "party_title");
        render("", 0.0, 0.0, "party_waiting");
        assert!(faults.is_empty(), "{faults:#?}");
    }

    /// No look trips over a line of one word, a long line at its first word and deep in it, a
    /// line of none (a pause written into the song), or a line still coming on.
    #[test]
    fn every_look_takes_short_long_and_empty_lines() {
        for motion in MOTIONS {
            let title = song_with(motion);
            for position in [19.8, 20.3, 21.9, 13.8, 14.05, 17.0, 24.5] {
                render(&title, position, 0.5, "");
            }
        }
    }

    /// A long line is set as large as three rows allow, inside its room, its rows even; a short
    /// one at the size asked; and words are set at a few sizes only, whatever size they show at.
    #[test]
    fn a_line_is_set_in_even_rows_at_a_few_sizes() {
        let mut snap = crate::ui_snapshot::Snapshot::new(vec2(1280.0, 720.0));
        snap.render(1, |ctx| {
            holo::install_fonts(ctx);
            egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
                let p = ui.painter();
                let s = Shown { title: "", artist: "", lines: None, none: false, position: 0.0, now: 0.0, drift: 0.0, bass: 0.0, kick: 0.0, snap: 0.0, level: 0.0, bands: &[] };
                let style = party_lyrics::style("", "");
                let cx = Cx { p, r: ui.max_rect(), style, s: &s, base: 60.0, main: Color32::WHITE, deep: Color32::WHITE, ink: Color32::WHITE, lines: &[], index: 0, since: 0.0, length: 1.0, light: Light::new(p), out: Vec::new() };
                for face in [Face::Mono].into_iter().chain((0..holo::PARTY.len()).map(|n| Face::Party(n as u8))) {
                    let long = cx.block(face, LINES[1].1, 104.0, 1000.0, 3, true);
                    let rows: std::collections::BTreeSet<i32> = long.words.iter().map(|w| w.at.y as i32).collect();
                    assert!(rows.len() <= 3 && long.words.len() == LINES[1].1.split_whitespace().count(), "{face:?}: {} rows", rows.len());
                    assert!(long.size.x <= 1000.0 && long.words.iter().all(|w| w.at.x - w.text.width() / 2.0 >= -1.0 && w.at.x + w.text.width() / 2.0 <= long.size.x + 1.0), "{face:?}: inside its room");
                    // (Even: no row less than half as wide as the widest.)
                    let width_of = |y: i32| long.words.iter().filter(|w| w.at.y as i32 == y).map(|w| w.text.width()).sum::<f32>();
                    let widest = rows.iter().map(|y| width_of(*y)).fold(0.0, f32::max);
                    assert!(rows.iter().all(|y| width_of(*y) > widest * 0.45), "{face:?}: even rows");
                    let short = cx.block(face, "Hey", 104.0, 1000.0, 3, true);
                    assert!(short.words.len() == 1 && (short.words[0].text.size - 104.0).abs() < 0.01, "{face:?}: one word, at the size asked");
                }
            });
        });
        assert!(RUNGS.windows(2).all(|w| w[1] > w[0] && w[1] <= w[0] * 1.3));
        for size in [9.0, 33.0, 100.0, 180.0, 274.0, 400.0] {
            assert!(rung(size) >= size * 0.96 && rung(size) <= size.max(10.0) * 1.3, "{size}: {}", rung(size));
        }
        assert_eq!(rung(900.0), 429.0, "giants are drawn from the largest");
    }

    /// A word's letters land where its look puts them: straight (one quad a letter, on the
    /// word), bent through `onto` (cut in cells), hidden by `each`; a fill cuts the letter its
    /// edge runs through, and colours each side of it.
    #[test]
    fn a_word_is_drawn_from_its_letters() {
        let mut snap = crate::ui_snapshot::Snapshot::new(vec2(640.0, 360.0));
        snap.render(1, |ctx| {
            holo::install_fonts(ctx);
            egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
                let t = text(ui.painter(), holo::party_face::BOLD, "City", 40.0);
                let piece = |each: bool, onto: bool, fill: Option<f32>| Piece {
                    text: t.clone(),
                    at: pos2(320.0, 180.0),
                    angle: 0.0,
                    scale: Vec2::splat(1.0),
                    colour: Color32::from_gray(90),
                    fill: fill.map(|k| (k, Color32::WHITE)),
                    glow: (0.0, Color32::WHITE),
                    smear: Vec2::ZERO,
                    soft: 0.0,
                    zoom: 1.0,
                    each: each.then(|| Box::new(|l: Letter| (l.i % 2 == 0).then_some(Move::STILL)) as Box<dyn Fn(Letter) -> Option<Move>>),
                    onto: onto.then(|| Box::new(|v: Vec2| Some(pos2(320.0, 180.0) + v * 2.0)) as Box<dyn Fn(Vec2) -> Option<Pos2>>),
                };
                let texel = vec2(1.0, 1.0);
                let drawn = |piece: Piece| {
                    let mut mesh = Mesh::default();
                    piece.mesh(texel, &mut mesh);
                    mesh
                };
                let span = |mesh: &Mesh| (mesh.vertices.iter().map(|v| v.pos.x).fold(f32::NAN, f32::min), mesh.vertices.iter().map(|v| v.pos.x).fold(f32::NAN, f32::max));
                let plain = drawn(piece(false, false, None));
                let (left, right) = span(&plain);
                assert_eq!(plain.vertices.len() / 4, 4, "a quad a letter");
                assert!(((left + right) / 2.0 - 320.0).abs() < t.width() * 0.08 && right - left > t.width() * 0.8 && right - left <= t.width() * 1.1 + 2.0, "on its middle: {left}..{right}");
                let bent = drawn(piece(false, true, None));
                let (left, right) = span(&bent);
                assert!(bent.vertices.len() / 4 == 4 * 9 && right - left > t.width() * 1.6, "cut in cells and carried: {}, {left}..{right}", bent.vertices.len() / 4);
                assert_eq!(drawn(piece(true, false, None)).vertices.len() / 4, 2, "every other letter hidden");
                let half = drawn(piece(false, false, Some(0.5)));
                assert!(half.vertices.len() / 4 > 4, "the fill's edge cuts the letters it runs through");
                let (first, last) = (half.vertices.first().unwrap().color, half.vertices.last().unwrap().color);
                assert!(first.r() > 200 && last.r() < 120, "sung white on the left, waiting grey on the right: {first:?} {last:?}");
            });
        });
    }

    /// The song's clock takes a word of the player's ahead of it quickly, one behind it (an old
    /// reading) slowly, and a jump at once.
    #[test]
    fn the_songs_clock_leans_to_the_freshest_word() {
        let frames = |mut at: f32, heard: f32, n: usize| {
            for _ in 0..n {
                at = lean(at + 1.0 / 60.0, heard, 1.0 / 60.0);
            }
            at
        };
        // (The player's word stands still here: compare with the clock as it ran on.)
        let ahead = frames(10.0, 10.0 + 0.3 + 12.0 / 60.0, 12) - (10.0 + 12.0 / 60.0);
        assert!(ahead > 0.2, "ahead by 0.3 s: taken within a fifth of a second ({ahead})");
        let behind = frames(10.0, 10.0 - 0.3 + 12.0 / 60.0, 12) - (10.0 + 12.0 / 60.0);
        assert!(behind > -0.05, "behind by 0.3 s: hardly followed ({behind})");
        assert_eq!(lean(10.0, 42.0, 1.0 / 60.0), 42.0, "a seek is taken at once");
        assert_eq!(lean(10.0, 9.0, 1.0 / 60.0), 9.0, "back as well");
    }

    /// The faces' kerning, which egui cannot read, is read: Inter sets "AV" and "To" closer.
    #[test]
    fn the_party_faces_are_kerned() {
        use holo::party_face::{BLACK, BOLD};
        for face in [BOLD, BLACK] {
            assert!(holo::kerning(face, 'A', 'V') < -0.01 && holo::kerning(face, 'T', 'o') < -0.01, "{face:?}: {} {}", holo::kerning(face, 'A', 'V'), holo::kerning(face, 'T', 'o'));
        }
        assert_eq!(holo::kerning(Face::Body, 'A', 'V'), 0.0, "his own faces as they are");
    }
}
