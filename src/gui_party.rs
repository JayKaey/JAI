//! The party lyrics (`party_lyrics`): the whole of a monitor, the playing song's words in time
//! with it over light that moves with the music, in the song's own look: its colours (worn as a
//! theme while it draws), its type, how its words move, what moves behind them. Full screen on
//! the monitor Sir works on, or the one he sent it to; Escape ends it.

use crate::holo::{self, Face, Light};
use crate::party_lyrics::{self, Moment, Scene, Style};
use eframe::egui::{self, emath::Rot2, epaint::{Mesh, Vertex}, pos2, vec2, Color32, Galley, Painter, Pos2, Rect, Vec2, ViewportBuilder, ViewportId};
use std::f32::consts::TAU;
use std::sync::Arc;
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
    pub bass: f32,
    pub bands: &'a [f32],
}

/// Opens it while it is on (closed by no longer being asked for).
pub(super) fn show(ctx: &egui::Context, rt: &Handle) {
    if !party_lyrics::is_on() {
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
    let builder = match chosen {
        Some(m) => {
            let scale = super::points_scale();
            builder.with_position(pos2(m.rect[0] as f32, m.rect[1] as f32) / scale).with_inner_size(vec2((m.rect[2] - m.rect[0]) as f32, (m.rect[3] - m.rect[1]) as f32) / scale)
        }
        None => super::for_test_session(builder),
    };
    // (Full screen on the monitor it opens on; a monitor of its own is a window of its own,
    // opened anew there. A scripted session's stays a plain window: never Sir's screen.)
    let builder = builder.with_fullscreen(!quiet);
    let rt = rt.clone();
    ctx.show_viewport_deferred(ViewportId::from_hash_of(("jai_party_lyrics", party_lyrics::monitor())), builder, move |ctx, _| {
        crate::crash_guard::guard("party lyrics", || {
            if ctx.input(|i| i.viewport().close_requested() || i.key_pressed(egui::Key::Escape)) {
                party_lyrics::stop();
                ctx.request_repaint_of(ViewportId::ROOT);
                return;
            }
            crate::pc_audio::want(crate::pc_audio::Use::Spectrum, true);
            crate::music_lyrics::want(true, true, &rt);
            let song = crate::music_lyrics::timed();
            let bands = crate::pc_audio::bands();
            let now = ctx.input(|i| i.time) as f32;
            let shown = Shown {
                title: song.as_ref().map_or("", |s| s.0.as_str()),
                artist: song.as_ref().map_or("", |s| s.1.as_str()),
                lines: song.as_ref().and_then(|s| s.3.as_deref()),
                none: crate::music_lyrics::none_found(),
                position: song.as_ref().map_or(0.0, |s| s.2),
                now,
                bass: crate::pc_audio::bass_and_level().0,
                bands: &bands,
            };
            egui::CentralPanel::default().frame(egui::Frame::none().fill(Color32::BLACK)).show(ctx, |ui| paint(ui.painter(), ui.max_rect(), &shown));
            ctx.request_repaint();
        });
    });
}

#[path = "gui_party_styles.rs"]
mod styles;

/// A word to draw: where its middle stands, turned by `angle`, stretched by `scale`, and how much
/// it glows. `smear` drags copies of it along a motion, `soft` rings them round it (out of focus),
/// `hollow` leaves only its outline; `each` moves its letters one by one, and `onto` carries
/// each corner of them onto the screen in place of `at` (a curve, a lens, 3D; None: that corner
/// is behind the eye).
struct Piece {
    galley: Arc<Galley>,
    at: Pos2,
    angle: f32,
    scale: Vec2,
    colour: Color32,
    glow: f32,
    smear: Vec2,
    soft: f32,
    hollow: bool,
    each: Option<Box<dyn Fn(Letter) -> Option<Move>>>,
    onto: Option<Box<dyn Fn(Vec2) -> Option<Pos2>>>,
}

/// A letter of a word: the `i`th of `n`, its middle `mid` from the word's middle.
#[derive(Clone, Copy)]
struct Letter {
    i: usize,
    n: usize,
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

impl Piece {
    fn turn(&mut self, angle: f32) -> &mut Self {
        self.angle = angle;
        self
    }

    fn scale(&mut self, x: f32, y: f32) -> &mut Self {
        self.scale = vec2(x, y);
        self
    }

    fn glow(&mut self, glow: f32) -> &mut Self {
        self.glow = glow;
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

    fn hollow(&mut self) -> &mut Self {
        self.hollow = true;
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
        self.onto(move |v| {
            let d = at + turn * (vec2(v.x - v.y * lean, v.y) * scale) - c;
            Some(c + d * (1.0 + strength * (1.0 - (d.length() / radius).powi(2)).max(0.0)))
        })
    }

    /// Its letters as quads of the font atlas (`texel`: one texel of it in uv), in each copy it
    /// is drawn as.
    fn mesh(&self, texel: Vec2, mesh: &mut Mesh) {
        let mid = self.galley.rect.center().to_vec2();
        let turn = Rot2::from_angle(self.angle);
        let place = |v: Vec2| match &self.onto {
            Some(onto) => onto(v),
            None => Some(self.at + turn * (v * self.scale)),
        };
        // (A curve or a lens bends a letter too: cut into cells, it bends with it.)
        let cut = if self.onto.is_some() { 3 } else { 1 };
        let step = 1.0 / cut as f32;
        let mut cells: Vec<([Pos2; 4], [Pos2; 4], f32)> = Vec::new();
        for row in &self.galley.rows {
            let quads = row.visuals.mesh.vertices[row.visuals.glyph_vertex_range.clone()].chunks_exact(4);
            let n = quads.len();
            for (i, q) in quads.enumerate() {
                let centre = (q[0].pos.to_vec2() + q[3].pos.to_vec2()) * 0.5 - mid;
                let m = match &self.each {
                    Some(each) => match each(Letter { i, n, mid: centre }) {
                        Some(m) => m,
                        None => continue,
                    },
                    None => Move::STILL,
                };
                let spin = Rot2::from_angle(m.turn);
                // A point (u, v) of the letter's box: where it lands, and its place in the atlas.
                let corner = |u: f32, v: f32| {
                    let at = q[0].pos.lerp(q[1].pos, u).lerp(q[2].pos.lerp(q[3].pos, u), v).to_vec2() - mid;
                    let uv = q[0].uv.lerp(q[1].uv, u).lerp(q[2].uv.lerp(q[3].uv, u), v);
                    Some((place(centre + m.by + spin * ((at - centre) * m.size))?, pos2(uv.x * texel.x, uv.y * texel.y)))
                };
                for a in 0..cut {
                    for b in 0..cut {
                        let (u, v) = (a as f32 * step, b as f32 * step);
                        if let (Some(lt), Some(rt), Some(lb), Some(rb)) = (corner(u, v), corner(u + step, v), corner(u, v + step), corner(u + step, v + step)) {
                            cells.push(([lt.0, rt.0, lb.0, rb.0], [lt.1, rt.1, lb.1, rb.1], m.alpha));
                        }
                    }
                }
            }
        }
        let ring = |radius: f32, colour: Color32| (0..8).map(move |k| (Vec2::angled(k as f32 * TAU / 8.0) * radius, colour));
        let passes: Vec<(Vec2, Color32)> = if self.hollow {
            ring((self.galley.rect.height() * self.scale.y * 0.025).max(1.5), self.colour).chain([(Vec2::ZERO, Color32::BLACK)]).collect()
        } else if self.smear.length() > 1.0 {
            (0..7).map(|k| (self.smear * (k as f32 / 6.0 - 0.5), holo::a(self.colour, 0.3))).collect()
        } else if self.soft > 0.5 {
            ring(self.soft, holo::a(self.colour, 0.2)).chain([(Vec2::ZERO, holo::a(self.colour, 0.3))]).collect()
        } else {
            vec![(Vec2::ZERO, self.colour)]
        };
        for (by, colour) in passes {
            for (pos, uv, alpha) in &cells {
                let (first, color) = (mesh.vertices.len() as u32, holo::a(colour, *alpha));
                mesh.vertices.extend((0..4).map(|k| Vertex { pos: pos[k] + by, uv: uv[k], color }));
                mesh.indices.extend([first, first + 1, first + 2, first + 2, first + 1, first + 3]);
            }
        }
    }
}

/// What a look draws with: the screen, the song, its colours, the line being sung, and what it
/// has drawn so far.
struct Cx<'a> {
    p: &'a Painter,
    r: Rect,
    style: Style,
    s: &'a Shown<'a>,
    /// The size a line's words are set at: a seventh of the screen's height.
    base: f32,
    /// The word being sung; the light further back; structure and text; what has been sung; the
    /// tags and boxes words stand on.
    main: Color32,
    deep: Color32,
    ink: Color32,
    support: Color32,
    high: Color32,
    /// The line being sung (`index` of `lines`), `since` seconds ago, sung over `length`.
    lines: &'a [(f32, String)],
    index: usize,
    since: f32,
    length: f32,
    light: Light,
    out: Vec<Draw>,
}

impl<'a> Cx<'a> {
    /// Text in a face, at a size on the atlas's steps.
    fn text(&self, face: Face, text: &str, size: f32) -> Arc<Galley> {
        holo::galley(self.p, face, text, q(size), Color32::WHITE)
    }

    /// Text in the song's face.
    fn g(&self, text: &str, size: f32) -> Arc<Galley> {
        self.text(self.style.face, text, size)
    }

    /// As large as `size`, but no wider than `width`.
    fn fit(&self, face: Face, text: &str, size: f32, width: f32) -> Arc<Galley> {
        let g = self.text(face, text, size);
        if g.rect.width() <= width {
            return g;
        }
        self.text(face, text, size * width / g.rect.width())
    }

    fn put(&mut self, galley: Arc<Galley>, at: Pos2, colour: Color32) -> &mut Piece {
        self.out.push(Draw::Word(Piece { galley, at, angle: 0.0, scale: Vec2::splat(1.0), colour, glow: 0.0, smear: Vec2::ZERO, soft: 0.0, hollow: false, each: None, onto: None }));
        match self.out.last_mut() {
            Some(Draw::Word(piece)) => piece,
            _ => unreachable!("a word was just put"),
        }
    }

    fn shape(&mut self, shape: impl Into<egui::Shape>) {
        self.out.push(Draw::Shape(shape.into()));
    }

    /// A filled box of `size` about `centre`, turned by `angle`.
    fn tag(&mut self, centre: Pos2, size: Vec2, angle: f32, fill: Color32) {
        let (turn, h) = (Rot2::from_angle(angle), size / 2.0);
        let corners = [vec2(-h.x, -h.y), vec2(h.x, -h.y), vec2(h.x, h.y), vec2(-h.x, h.y)].map(|v| centre + turn * v);
        self.shape(egui::Shape::convex_polygon(corners.to_vec(), fill, egui::Stroke::NONE));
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

    /// The word being sung (the last begun) and how long ago it began.
    fn hero(&self, words: &[(&str, f32, f32)]) -> (usize, f32) {
        let i = words.iter().rposition(|w| w.1 <= self.since).unwrap_or(0);
        (i, self.since - words.get(i).map_or(0.0, |w| w.1))
    }
}

pub(super) fn paint(p: &Painter, r: Rect, s: &Shown) {
    let style = party_lyrics::style(s.title, s.artist);
    let _worn = crate::holo_theme::wear(Some(style.theme));
    let t = holo::theme();
    p.rect_filled(r, 0.0, Color32::BLACK);
    let moment = s.lines.map(|lines| (lines, party_lyrics::moment(lines, s.position)));
    let mut cx = Cx {
        p,
        r,
        style,
        s,
        base: q(r.height() / 7.0),
        main: t.accent(),
        deep: t.deep(),
        ink: t.ink(),
        support: holo::mix(t.deep(), t.ink(), 0.35),
        high: holo::mix(t.accent(), Color32::WHITE, 0.4),
        lines: &[],
        index: 0,
        since: 0.0,
        length: 1.0,
        light: Light::glowing(p, "party-light", r, 140),
        out: Vec::new(),
    };
    // (A look on paper, or in black and white, stands on a ground of its own.)
    if !(matches!(moment, Some((_, Moment::Line { .. }))) && style.motion.paper()) {
        clouds(p, r, &style, s);
        // (The kick lights the air.)
        if s.bass > 0.5 {
            p.rect_filled(r, 0.0, holo::lit(t.accent(), (s.bass - 0.5) * 0.1));
        }
        scene(p, &mut cx.light, r, &style, s);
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
    for piece in cx.out.iter().filter_map(|d| match d {
        Draw::Word(piece) if piece.glow > 0.0 => Some(piece),
        _ => None,
    }) {
        let (w, turn) = (piece.galley.rect.width() * piece.scale.x, Rot2::from_angle(piece.angle));
        for k in [-0.33, 0.0, 0.33] {
            cx.light.haze(piece.at + turn * vec2(w * k, 0.0), piece.glow * 1.2 * (1.0 + s.bass));
        }
    }
    cx.light.paint(p);
    draw(p, cx.out);
}

/// Everything a look drew, in order: its words from the font atlas as it stands now that all of
/// them are laid out (it may have grown this frame).
fn draw(p: &Painter, out: Vec<Draw>) {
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

/// A size on the font atlas's steps (4 points, 16 for large type): it keeps a few sizes, not one
/// a frame.
fn q(x: f32) -> f32 {
    let step = if x > 128.0 { 16.0 } else { 4.0 };
    ((x / step).round() * step).max(8.0)
}

/// Repeatable chance (0-1) for thing `i`.
fn rnd(i: u32, salt: u32) -> f32 {
    let x = (i.wrapping_mul(0x9E37_79B9) ^ salt.wrapping_mul(0x85EB_CA6B)).wrapping_mul(0xC2B2_AE35);
    (x >> 8) as f32 / 16_777_216.0
}

fn ease(x: f32) -> f32 {
    1.0 - (1.0 - x.clamp(0.0, 1.0)).powi(3)
}

/// Overshooting a little, then settling (0-1).
fn back(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0) - 1.0;
    1.0 + 2.7 * x * x * x + 1.7 * x * x
}

/// A spring let go `age` seconds ago: 1 at first, swinging ever smaller about 0.
fn wobble(age: f32) -> f32 {
    let age = age.max(0.0);
    (-age * 7.0).exp() * (age * 24.0).cos()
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

/// A line's words in rows about `centre`, no wider than `width`: as large as three rows allow.
fn flow(p: &Painter, face: Face, line: &str, width: f32, base: f32, centre: Pos2) -> Vec<Laid> {
    let words = party_lyrics::words_of(line);
    let sizes = [1.0, 0.8, 0.64, 0.5, 0.4, 0.32, 0.26].map(|k| q(base * k));
    for (n, size) in sizes.into_iter().enumerate() {
        let galleys: Vec<_> = words.iter().map(|(w, _)| holo::galley(p, face, w, size, Color32::WHITE)).collect();
        // (Wide tracked capitals need a wider gap to read as words.)
        let gap = size * if face == Face::Label { 0.55 } else { 0.3 };
        let mut rows: Vec<(Vec<usize>, f32)> = vec![(Vec::new(), 0.0)];
        for (i, g) in galleys.iter().enumerate() {
            let w = g.rect.width();
            match rows.last_mut() {
                Some(row) if row.0.is_empty() || row.1 + gap + w <= width => {
                    row.1 += if row.0.is_empty() { w } else { gap + w };
                    row.0.push(i);
                }
                _ => rows.push((vec![i], w)),
            }
        }
        if (rows.len() > 3 || rows.iter().any(|(_, w)| *w > width)) && n + 1 < sizes.len() {
            continue;
        }
        let pitch = size * 1.12;
        let mut laid = Vec::new();
        for (k, (row, row_width)) in rows.iter().enumerate() {
            let y = centre.y + (k as f32 - (rows.len() - 1) as f32 / 2.0) * pitch;
            let mut x = centre.x - row_width / 2.0;
            for &i in row {
                let w = galleys[i].rect.width();
                laid.push(Laid { galley: galleys[i].clone(), at: pos2(x + w / 2.0, y), from: words[i].1, to: words.get(i + 1).map_or(1.0, |next| next.1), size });
                x += w + gap;
            }
        }
        return laid;
    }
    Vec::new()
}

/// A word of a line, laid out: its middle, and when it is sung (0-1 of the line).
struct Laid {
    galley: Arc<Galley>,
    at: Pos2,
    from: f32,
    to: f32,
    size: f32,
}

/// Between the singing: the song's title and artist, what he is doing, and in the last three
/// seconds before a line three lights counting down to it, with its words coming up faintly.
fn card(cx: &mut Cx, status: &str, coming: Option<(f32, &str)>) {
    let (r, base, s) = (cx.r, cx.base, cx.s);
    let title = if s.title.is_empty() { "Party lyrics" } else { s.title };
    let laid = flow(cx.p, cx.style.face, title, r.width() * 0.8, q(base * 0.9), r.center() - vec2(0.0, r.height() * 0.08));
    let mut y = laid.iter().map(|w| w.at.y + w.galley.rect.height() / 2.0).fold(r.center().y, f32::max) + base * 0.3;
    let breath = 0.85 + 0.15 * (s.now * 1.3).sin();
    for w in laid {
        cx.put(w.galley, w.at, holo::a(cx.ink, breath)).glow(0.25);
    }
    for (text, colour, size) in [(s.artist, cx.main, base * 0.22), (status, holo::a(cx.ink, 0.55), base * 0.14)] {
        if text.is_empty() {
            continue;
        }
        let galley = cx.text(Face::Label, text, size);
        let height = galley.rect.height();
        cx.put(galley, pos2(r.center().x, y + height / 2.0), colour);
        y += height * 1.6;
    }
    let Some((wait, next)) = coming.filter(|(wait, _)| *wait < 3.0) else { return };
    for k in 0..3 {
        let on = wait < 3.0 - k as f32;
        let at = pos2(r.center().x + (k as f32 - 1.0) * base * 0.5, y + base * 0.3);
        cx.light.spark(at, base * if on { 0.09 } else { 0.04 }, holo::lit(if on { cx.main } else { cx.deep }, if on { 1.0 } else { 0.4 }));
    }
    let galley = cx.text(Face::Body, next, base * 0.2);
    let height = galley.rect.height();
    cx.put(galley, pos2(r.center().x, y + base * 0.7 + height / 2.0), holo::a(cx.ink, 0.45 * (1.0 - wait / 3.0)));
}

/// The song's colours as clouds drifting through the dark, swelling with the bass.
fn clouds(p: &Painter, r: Rect, style: &Style, s: &Shown) {
    let mut haze = Light::glowing(p, "party-clouds", r, 28);
    let strength = if style.scene == Scene::Haze { 1.6 } else { 1.0 };
    for k in 0..6 {
        let f = k as f32;
        let at = r.center() + vec2(r.width() * 0.42 * (s.now * 0.05 * (1.0 + f * 0.3) + f * 1.7).sin(), r.height() * 0.38 * (s.now * 0.04 * (1.0 + f * 0.2) + f * 2.3).cos());
        haze.haze(at, strength * (0.8 + 1.6 * s.bass) * (0.6 + 0.4 * (s.now * 0.3 + f).sin().abs()));
    }
    haze.paint(p);
}

/// What moves behind the words, and the dust rising through all of it.
fn scene(p: &Painter, light: &mut Light, r: Rect, style: &Style, s: &Shown) {
    let t = holo::theme();
    let (accent, deep, ink) = (t.accent(), t.deep(), t.ink());
    let (c, diag, beat) = (r.center(), r.size().length(), 1.0 + s.bass);
    // (Long lines across the screen glow by a halo of their own: in the bloom a screen of rings
    // or of grid would light all the air, and the words would stand in fog.)
    let mut lines = Light::new(p);
    match style.scene {
        // (The clouds are its own, stronger.)
        Scene::Haze => {}
        Scene::Edge => {
            let e = r.shrink(2.0);
            let n = 480;
            let around = 2.0 * (e.width() + e.height());
            let points: Vec<Pos2> = (0..n).map(|i| along_edge(e, around * i as f32 / n as f32)).collect();
            let colours: Vec<Color32> = (0..n)
                .map(|i| {
                    let k = 0.5 + 0.5 * (i as f32 / n as f32 * TAU * 3.0 - s.now * 1.6 * beat).sin();
                    holo::lit(holo::mix(deep, accent, k), 0.15 + 0.6 * k * k * k)
                })
                .collect();
            light.ribbon(&points, &colours, true, 2.0 + 4.0 * s.bass);
        }
        Scene::Bars => {
            let w = r.width() / s.bands.len().max(1) as f32;
            for (i, v) in s.bands.iter().enumerate() {
                let x = r.left() + (i as f32 + 0.5) * w;
                let h = v * r.height() * 0.3;
                light.seg(pos2(x, r.bottom()), pos2(x, r.bottom() - h), w * 0.55, holo::lit(holo::mix(deep, accent, *v), 0.35 + 0.65 * v));
                light.seg(pos2(x, r.top()), pos2(x, r.top() + h * 0.5), w * 0.55, holo::lit(deep, 0.3 * v));
            }
        }
        Scene::Tunnel => {
            for i in 0..10 {
                let z = (s.now * 0.16 * beat + i as f32 / 10.0).fract();
                lines.neon_arc(c, z * z * diag * 0.6, 0.0, TAU, 1.0 + 3.0 * z, holo::lit(holo::mix(deep, accent, z), (z * (1.0 - z) * 3.4).min(1.0)), 0.8);
            }
        }
        Scene::Stars => {
            for i in 0..200 {
                let dir = Rot2::from_angle(rnd(i, 1) * TAU) * vec2(1.0, 0.0);
                let d = (s.now * 0.1 * (0.6 + rnd(i, 2)) * beat + rnd(i, 3)).fract();
                let at = c + dir * d * d * diag * 0.55;
                light.seg(at, at - dir * (6.0 + 50.0 * d * beat), 0.6 + 1.6 * d, holo::lit(if i % 3 == 0 { accent } else { ink }, d * 0.55));
            }
        }
        Scene::Horizon => {
            // (Low enough that the words stand over the sun, not on the horizon's bright line.)
            let horizon = r.top() + r.height() * 0.74;
            let sun = r.height() * 0.2;
            for j in 0..12 {
                let u = (j as f32 + 0.5) / 12.0;
                let y = horizon - sun * (1.0 - u);
                let half = (sun * sun - (horizon - y).powi(2)).max(0.0).sqrt();
                lines.neon(&[pos2(c.x - half, y), pos2(c.x + half, y)], false, sun / 12.0 * (1.0 - u * 0.7), holo::lit(holo::mix(accent, deep, u), 0.5), 0.4);
            }
            for k in -14..=14 {
                lines.neon(&[pos2(c.x + k as f32 * r.width() * 0.012, horizon), pos2(c.x + k as f32 * r.width() * 0.09, r.bottom())], false, 1.2, holo::lit(deep, 0.55), 0.6);
            }
            for j in 0..14 {
                let z = (j as f32 / 14.0 + s.now * 0.25 * beat).fract();
                let y = horizon + (r.bottom() - horizon) * z.powf(2.2);
                lines.neon(&[pos2(r.left(), y), pos2(r.right(), y)], false, 1.0 + 2.0 * z, holo::lit(holo::mix(deep, accent, z), 0.2 + 0.7 * z), 0.6);
            }
            light.seg(pos2(r.left(), horizon), pos2(r.right(), horizon), 2.0, holo::lit(accent, 0.9));
        }
    }
    lines.paint(p);
    for i in 0..80 {
        let y = r.bottom() - (s.now * 0.03 * (0.5 + rnd(i, 5)) + rnd(i, 6)).fract() * r.height();
        let x = r.left() + rnd(i, 7) * r.width() + (s.now * 0.4 + i as f32).sin() * 12.0;
        light.grain(pos2(x, y), 1.0 + 2.0 * rnd(i, 8), holo::lit(if i % 4 == 0 { accent } else { ink }, 0.25 + 0.5 * s.bass));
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
            let shown = Shown { title, artist: "Max Mustermann", lines: Some(&lines), none: false, position, now: 3.7, bass, bands: &bands };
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

    /// Every look as a line begins, mid-line and as a word comes: the sung words in the song's
    /// colour (but in black and white), the rest of the screen dark enough to read them (but on
    /// paper).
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
            let accent = Color32::from_rgb(style.theme.accent[0], style.theme.accent[1], style.theme.accent[2]);
            let (mut sung, mut dark) = (0, 0);
            for y in 0..canvas.height {
                for x in 0..canvas.width {
                    let [r, g, b] = canvas.pixel(x, y);
                    sung += usize::from(r.abs_diff(accent.r()) as u32 + g.abs_diff(accent.g()) as u32 + b.abs_diff(accent.b()) as u32 <= 60);
                    dark += usize::from(u32::from(r) + u32::from(g) + u32::from(b) < 120);
                }
            }
            if !(motion == Motion::SilverType || sung > 400) {
                faults.push(format!("{motion:?} ({:?}): {sung} pixels of the sung words' colour", style.scene));
            }
            if !(motion.paper() || dark * 2 > canvas.width * canvas.height) {
                faults.push(format!("{motion:?} ({:?}): only {dark} dark pixels: most of the screen stays dark", style.scene));
            }
        }
        // The six scenes a cut-scene look cuts between, one a word of the first line.
        for (n, position) in [10.2, 10.5, 11.25, 11.7, 12.3, 12.6].into_iter().enumerate() {
            render(&song_with(Motion::Cutscene), position, 0.5, &format!("party_cutscene_{n}"));
        }
        // Between lines, the title and the countdown; before anything plays, his own card.
        render(&song_with(Motion::Sweep), 8.2, 0.0, "party_countdown");
        render("", 0.0, 0.0, "party_waiting");
        assert!(faults.is_empty(), "{faults:#?}");
    }

    /// No look trips over a line of one word, a long line at its first word and deep in it, or a
    /// line of none (a pause written into the song).
    #[test]
    fn every_look_takes_short_long_and_empty_lines() {
        for motion in MOTIONS {
            let title = song_with(motion);
            for position in [20.3, 21.9, 14.05, 17.0, 24.5] {
                render(&title, position, 0.5, "");
            }
        }
    }

    /// A long line is set as large as three rows allow, inside the screen; a short one large.
    #[test]
    fn a_line_fits_the_screen_in_at_most_three_rows() {
        let mut snap = crate::ui_snapshot::Snapshot::new(vec2(1280.0, 720.0));
        snap.render(1, |ctx| {
            holo::install_fonts(ctx);
            egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
                let p = ui.painter();
                for face in [Face::Label, Face::Head, Face::Mono].into_iter().chain((0..holo::PARTY.len()).map(|n| Face::Party(n as u8))) {
                    let long = flow(p, face, LINES[1].1, 1000.0, 104.0, pos2(640.0, 360.0));
                    let rows: std::collections::BTreeSet<i32> = long.iter().map(|w| w.at.y as i32).collect();
                    assert!(rows.len() <= 3 && long.len() == LINES[1].1.split_whitespace().count(), "{face:?}: {} rows", rows.len());
                    assert!(long.iter().all(|w| w.at.x - w.galley.rect.width() / 2.0 >= 139.0 && w.at.x + w.galley.rect.width() / 2.0 <= 1141.0), "{face:?}: inside the width");
                    // (A narrow script face may fit it in three rows at full size.)
                    assert!(long.iter().all(|w| w.size % 4.0 == 0.0 && w.size <= 104.0) && (face == Face::Party(10) || long[0].size < 104.0), "{face:?}: smaller, on a step of 4");
                    let short = flow(p, face, "Hey", 1000.0, 104.0, pos2(640.0, 360.0));
                    assert!(short.len() == 1 && short[0].size == 104.0 && (short[0].at - pos2(640.0, 360.0)).length() < 1.0, "{face:?}: one word, large, in the middle");
                }
            });
        });
    }

    /// A word's letters land where its look puts them: straight (one quad a letter, on the
    /// word), bent through `onto` (cut in cells), hidden by `each`.
    #[test]
    fn a_word_is_drawn_from_its_letters() {
        let mut snap = crate::ui_snapshot::Snapshot::new(vec2(640.0, 360.0));
        snap.render(1, |ctx| {
            holo::install_fonts(ctx);
            egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
                let g = holo::galley(ui.painter(), Face::Head, "City", 40.0, Color32::WHITE);
                let piece = |each: bool, onto: bool| Piece {
                    galley: g.clone(),
                    at: pos2(320.0, 180.0),
                    angle: 0.0,
                    scale: Vec2::splat(1.0),
                    colour: Color32::WHITE,
                    glow: 0.0,
                    smear: Vec2::ZERO,
                    soft: 0.0,
                    hollow: false,
                    each: each.then(|| Box::new(|l: Letter| (l.i % 2 == 0).then_some(Move::STILL)) as Box<dyn Fn(Letter) -> Option<Move>>),
                    onto: onto.then(|| Box::new(|v: Vec2| Some(pos2(320.0, 180.0) + v * 2.0)) as Box<dyn Fn(Vec2) -> Option<Pos2>>),
                };
                let texel = vec2(1.0, 1.0);
                let quads = |piece: Piece| {
                    let mut mesh = Mesh::default();
                    piece.mesh(texel, &mut mesh);
                    (mesh.vertices.len() / 4, mesh.vertices.iter().map(|v| v.pos.x).fold(f32::NAN, f32::min), mesh.vertices.iter().map(|v| v.pos.x).fold(f32::NAN, f32::max))
                };
                let (plain, left, right) = quads(piece(false, false));
                assert_eq!(plain, 4, "a quad a letter");
                assert!(((left + right) / 2.0 - 320.0).abs() < 2.0 && right - left > g.rect.width() * 0.8 && right - left <= g.rect.width() + 1.0, "on its middle: {left}..{right}");
                let (bent, left, right) = quads(piece(false, true));
                assert!(bent == 4 * 9 && right - left > g.rect.width() * 1.6, "cut in cells and carried: {bent}, {left}..{right}");
                assert_eq!(quads(piece(true, false)).0, 2, "every other letter hidden");
            });
        });
    }
}
