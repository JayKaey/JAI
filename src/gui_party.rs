//! The party lyrics' window (`party_lyrics`): the whole of a monitor, black, the song's colours
//! flowing round its edges and the words in time with it in the style they stand in
//! (`party_styles` says what is shown when, `styles` places it, `draw` and `type_` draw it,
//! `glow` is the light). Full screen on the monitor Sir works on, or the one he sent it to;
//! Escape ends it. Where the song is comes from `music_lyrics`; nothing here waits for anything.

use crate::holo::{self, Face};
use crate::lyric_source::Lyrics;
use crate::party_lyrics;
use crate::party_styles::{self, Kind, Look, Score};
use eframe::egui::{self, pos2, vec2, Color32, Painter, Rect, ViewportBuilder, ViewportId};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::runtime::Handle;

#[path = "gui_party_draw.rs"]
mod draw;
#[cfg(any(windows, target_os = "linux"))]
#[path = "gui_party_export.rs"]
pub(crate) mod export;
#[path = "gui_party_glow.rs"]
mod glow;
#[path = "gui_party_styles.rs"]
mod styles;
#[cfg(any(windows, target_os = "linux"))]
#[path = "gui_party_tv.rs"]
pub(crate) mod tv;
#[path = "gui_party_type.rs"]
mod type_;

pub(crate) use styles::{Deep, Placed};

/// Whose they are, and where their work beside the drawing goes: known once the board has drawn.
#[cfg(any(windows, target_os = "linux"))]
static SHOWN_BY: std::sync::OnceLock<(crate::app::Jai, Handle)> = std::sync::OnceLock::new();

/// How Sir has them: the style, the colours, whether words act, and who the two players are.
pub(crate) struct Style {
    pub style: String,
    pub colours: String,
    pub acts: bool,
    pub players: [String; 2],
}

impl Style {
    pub fn now(config: &crate::config::ConfigStore) -> Self {
        config.read(|c| {
            let i = &c.interface;
            Self { style: i.party_style.clone(), colours: i.party_colours.clone(), acts: i.party_effects, players: [i.party_hero.clone(), i.party_fairy.clone()] }
        })
    }
}

/// What one frame shows.
struct Shown<'a> {
    title: &'a str,
    artist: &'a str,
    album: Option<&'a Sleeve>,
    /// Its words (None: still looked for, or, with `none`, there are none).
    score: Option<&'a Score>,
    none: bool,
    /// Where the song is (s).
    position: f32,
    /// The clock of the grain and that of the light (s).
    now: f32,
    drift: f32,
    /// The kick right now (0-1, a pulse), and how loud each band of the music is (0-1).
    kick: f32,
    bands: &'a [f32],
    /// Whether words act out what they say.
    acts: bool,
    /// The look before this one, this one, and how far it has come up over it (0-1).
    before: Look,
    look: Look,
    come: f32,
    /// A few small lines in the corner (the timing), or none.
    note: &'a str,
}

/// The lyrics' own window and how far its monitor's refreshes are apart (µs), while it stands.
#[cfg(not(windows))]
static WINDOW: Mutex<Option<(isize, f64)>> = Mutex::new(None);

/// What all his windows keep to while the lyrics show (`refresh_times`): the board rests beside
/// them, and a resting window's refreshes are not the screen's.
#[cfg(not(windows))]
pub(super) fn refreshes_under() -> Option<(isize, f64)> {
    *WINDOW.lock().unwrap_or_else(|e| e.into_inner())
}

/// Looks for that window, every two seconds once it is found (Sir may send it to another monitor),
/// and never on the thread that draws.
#[cfg(not(windows))]
fn find_window(rt: &Handle) {
    static LOOKED: Mutex<Option<Instant>> = Mutex::new(None);
    let mut looked = LOOKED.lock().unwrap_or_else(|e| e.into_inner());
    if looked.is_some_and(|at| at.elapsed().as_millis() < if refreshes_under().is_some() { 2000 } else { 300 }) {
        return;
    }
    *looked = Some(Instant::now());
    rt.spawn_blocking(|| {
        let stands = crate::x11::own_windows().into_iter().find(|w| w.title == party_lyrics::TITLE);
        let found = stands.and_then(|w| {
            crate::x11::opaque(&w);
            let [l, t, r, b] = w.rect;
            let hz = crate::x11::refresh_hz(Some([(l + r) / 2, (t + b) / 2]))?;
            Some((w.hwnd, 1e6 / hz))
        });
        *WINDOW.lock().unwrap_or_else(|e| e.into_inner()) = found;
    });
}

fn viewport(monitor: Option<usize>) -> ViewportId {
    ViewportId::from_hash_of(("jai_party_lyrics", monitor))
}

/// Wake the lyrics directly on resume or seek, even while the covered board rests.
pub(crate) fn wake() {
    // (Asked for a window that is gone, egui makes an empty one: they may stand on the TV alone.)
    if let Some(ctx) = super::context().filter(|_| party_lyrics::here()) {
        ctx.request_repaint_of(viewport(party_lyrics::monitor()));
    }
}

/// Opens it while it is on (closed by no longer being asked for).
pub(super) fn show(ctx: &egui::Context, app: &crate::app::Jai, rt: &Handle) {
    #[cfg(any(windows, target_os = "linux"))]
    SHOWN_BY.get_or_init(|| (app.clone(), rt.clone()));
    if !party_lyrics::here() {
        *MOTION.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *ASKED.lock().unwrap_or_else(|e| e.into_inner()) = None;
        styles::release(ctx);
        #[cfg(not(windows))]
        {
            *WINDOW.lock().unwrap_or_else(|e| e.into_inner()) = None;
        }
        return;
    }
    #[cfg(not(windows))]
    find_window(rt);
    let quiet = crate::platform::quiet_session();
    // (It opens on the monitor Sir works on and stays there until he sends it elsewhere: placed
    // by hand, so nobody's windows are pushed aside for it.)
    let monitors = crate::monitors::recent();
    if !quiet && party_lyrics::monitor().is_none() {
        if let Some(m) = crate::wallpaper::monitor_for_windows(&monitors) {
            party_lyrics::place(m.index);
        }
    }
    let monitor = party_lyrics::monitor();
    let viewport = viewport(monitor);
    let chosen = monitor.and_then(|i| monitors.iter().find(|m| m.index == i)).filter(|_| !quiet);
    // Decide once per new window. Changing the active hint later recreates it.
    let beside_game = chosen.is_some() && monitors.len() > 1 && ctx.cumulative_pass_nr_for(viewport) == 0
        && (crate::vram_guard::game_now().is_some() || crate::hud_feel::game_in_front());
    let builder = ViewportBuilder::default().with_title(party_lyrics::TITLE).with_app_id("jai").with_decorations(false).with_inner_size(vec2(1280.0, 720.0));
    // (A monitor of its own is a window of its own, opened anew there, inset on it, and full
    // screen once it stands there: one made full screen goes where the window manager likes,
    // on KDE the monitor under the pointer. With no monitor known, full screen where it opens;
    // a scripted session's stays a plain window.)
    let builder = if beside_game { builder.with_visible(false).with_active(false) } else { builder };
    let builder = match chosen {
        Some(m) => {
            let (scale, inset) = (super::points_scale(), (m.width().min(m.height()) / 8).max(40));
            builder.with_position(pos2((m.rect[0] + inset) as f32, (m.rect[1] + inset) as f32) / scale).with_inner_size(vec2((m.width() - 2 * inset) as f32, (m.height() - 2 * inset) as f32) / scale)
        }
        None => super::for_test_session(builder).with_fullscreen(!quiet),
    };
    let target = chosen.map(|m| m.rect);
    crate::lyric_ear::show(app, rt);
    let (app, rt) = (app.clone(), rt.clone());
    ctx.show_viewport_deferred(viewport, builder, move |ctx, _| {
        crate::crash_guard::guard("party lyrics", || {
            if ctx.input(|i| i.viewport().close_requested() || i.key_pressed(egui::Key::Escape)) {
                // (Those on the TV stay.)
                party_lyrics::left_here();
                ctx.request_repaint_of(ViewportId::ROOT);
                return;
            }
            if let Some(rect) = target {
                fill_monitor(ctx, rect, beside_game);
            }
            // (Left and right: the words 50 ms later or earlier in this song, with Shift in every
            // song; Backspace puts them back. D shows how the timing does.)
            let (step, back, every, timing) = ctx.input(|i| (i.num_presses(egui::Key::ArrowRight) as i32 - i.num_presses(egui::Key::ArrowLeft) as i32, i.key_pressed(egui::Key::Backspace), i.modifiers.shift, i.key_pressed(egui::Key::D)));
            if step != 0 || back {
                rt.spawn_blocking(move || crate::music_lyrics::shift((!back).then_some(step * 50), every));
            }
            if timing {
                party_lyrics::show_timing(!party_lyrics::timing_shown());
            }
            // (S: the next style, C: the next colours, E: the words' effects on or off.)
            for (key, colours) in [(egui::Key::S, false), (egui::Key::C, true)] {
                if ctx.input(|i| i.key_pressed(key)) {
                    party_lyrics::choose(app.config(), colours, "next");
                }
            }
            if ctx.input(|i| i.key_pressed(egui::Key::E)) {
                party_lyrics::set_effects(app.config(), None);
            }
            crate::pc_audio::want(crate::pc_audio::Use::Spectrum, true);
            crate::music_lyrics::want(true, true, &rt);
            // (All of it as it is when this picture is on the screen: when in a refresh it is drawn
            // changes, and whatever glides trembled with that.)
            let when = |paused| {
                let ahead = if paused { Duration::ZERO } else { super::refresh_times().1 };
                (Instant::now() + ahead, ahead.as_secs_f32())
            };
            let mut motion = MOTION.lock().unwrap_or_else(|e| e.into_inner());
            let paused = stage(ctx, &rt, &Style::now(app.config()), crate::music_lyrics::timed(), motion.get_or_insert_with(Motion::default), when, |shown| {
                egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| paint(ui.painter(), ui.max_rect(), shown));
            });
            if paused {
                // Keep the follower alive and pick up asynchronous settings and words.
                ctx.request_repaint_after(Duration::from_millis(500));
            } else {
                ctx.request_repaint();
            }
        });
    });
}

/// Works out one picture of the song and hands it to `draw`; whether the song stands still. `when`, asked once that is
/// known: the moment the picture is for, and how far that is from now (s).
fn stage(ctx: &egui::Context, rt: &Handle, style: &Style, mut song: Option<crate::music_lyrics::Timed>, frame: &mut Motion, when: impl FnOnce(bool) -> (Instant, f32), draw: impl FnOnce(&Shown)) -> bool {
    let paused = song.as_ref().is_some_and(|s| !s.running);
    let (at, ahead) = when(paused);
    styles::wear(&style.players[0], &style.players[1]);
    let set = party_styles::set_named(&style.colours);
    let seed = song.as_ref().map_or(0, |s| party_styles::seed(&s.title, &s.artist));
    frame.advance(at, paused, || (crate::pc_audio::pulses().0, crate::pc_audio::bands()));
    if let Some(s) = &mut song {
        s.position += ahead;
        frame.words(seed, &mut s.lyrics);
    } else {
        frame.lyrics = None;
    }
    let show = song.as_ref().and_then(|s| staging(&s.title, &s.artist, s.lyrics.as_deref(), &style.style));
    let want = set.or(show.and_then(|s| s.look)).or_else(|| song.as_ref().map_or(Some(party_styles::EMBER), |s| crate::party_colours::of(s, rt, false).map(|c| c.look)));
    let album = frame.sleeve(ctx, song.as_ref().filter(|_| shows_album(show)), rt, seed);
    let (before, look, come) = frame.worn(want, paused && (frame.seed != seed || set.is_some() || party_lyrics::just_chosen()));
    frame.seed = seed;
    let now = frame.elapsed.as_secs_f32();
    let score = song.as_ref().and_then(|s| s.lyrics.as_ref()).map(|l| score_of(l, &style.style, seed, show));
    // (A song with a show and no words yet, or none at all, has its scene all the same.)
    let score = score.or_else(|| show.map(|s| Arc::new(Score { backdrop: s.backdrop, stage: s.stage, film: s.title == "fairy", ..Score::default() })));
    let note = corner(ctx, song.as_ref(), [&style.style, &style.colours, if style.acts { "on" } else { "off" }]);
    draw(&Shown {
        album: album.as_ref(),
        title: song.as_ref().map_or("", |s| s.title.as_str()),
        artist: song.as_ref().map_or("", |s| s.artist.as_str()),
        score: score.as_deref(),
        none: song.as_ref().is_some_and(|s| s.searched && s.lyrics.is_none()),
        position: song.as_ref().map_or(0.0, |s| s.position),
        now,
        // (The light's own clock runs evenly: quicker with louder music, it pumped.)
        drift: now * 0.9,
        kick: frame.kick,
        bands: &frame.bands,
        acts: style.acts,
        before,
        look,
        come,
        note: &note,
    });
    paused
}

fn shows_album(show: Option<&crate::party_shows::Show>) -> bool {
    show.is_some_and(|s| s.backdrop == Some(party_styles::Backdrop::Concert(party_styles::Concert::Marionette)))
}

type Sleeve = crate::party_colours::Album<egui::TextureHandle>;

fn album_texture(ctx: &egui::Context, art: &crate::party_colours::Album) -> Sleeve {
    Sleeve {
        sleeve: ctx.load_texture("party album", art.sleeve.clone(), egui::TextureOptions::LINEAR),
        light: ctx.load_texture("party album light", art.light.clone(), egui::TextureOptions::LINEAR),
    }
}

fn staging(title: &str, artist: &str, lyrics: Option<&Lyrics>, style: &str) -> Option<&'static crate::party_shows::Show> {
    if style.is_empty() {
        crate::party_shows::of(title, artist).or_else(|| crate::party_genres::show(title, artist, lyrics))
    } else if Kind::named(style) == Some(Kind::World) {
        crate::party_shows::of(title, artist).filter(|s| s.title == "fairy")
    } else {
        None
    }
}

/// The words of `lyrics` as they are shown: worked out once, and anew when they change (Whisper
/// works the words' times in) or another style is chosen; as the song's own show has it, if given.
fn score_of(lyrics: &Arc<Lyrics>, style: &str, seed: u64, show: Option<&'static crate::party_shows::Show>) -> Arc<Score> {
    type Kept = (Arc<Lyrics>, String, u64, Option<&'static crate::party_shows::Show>, Arc<Score>);
    static LAST: Mutex<Option<Kept>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, _, _, _, score)) = last.as_ref().filter(|(l, k, song, s, _)| Arc::ptr_eq(l, lyrics) && k == style && *song == seed && s.map(std::ptr::from_ref) == show.map(std::ptr::from_ref)) {
        return Arc::clone(score);
    }
    let score = compose(lyrics, style, seed, show);
    *last = Some((Arc::clone(lyrics), style.to_owned(), seed, show, Arc::clone(&score)));
    score
}

fn compose(lyrics: &Lyrics, style: &str, seed: u64, show: Option<&'static crate::party_shows::Show>) -> Arc<Score> {
    let mut score = party_styles::score(lyrics, &Kind::turns(style), seed);
    if let Some(show) = show {
        crate::party_shows::stage(&mut score, lyrics, show);
    }
    let score = Arc::new(score);
    score.words.iter().for_each(|w| type_::ready(&w.text));
    score
}

/// The background, grain, sound and colour fade share one clock. Its first frame after
/// a pause starts where it stopped, regardless of how long the player was paused.
#[derive(Default)]
struct Motion {
    last: Option<Instant>,
    elapsed: Duration,
    kick: f32,
    bands: [f32; crate::pc_audio::BANDS],
    seed: u64,
    lyrics: Option<Arc<Lyrics>>,
    album: Option<(String, Sleeve)>,
    colours: Option<(Look, Look, Duration)>,
}

static MOTION: Mutex<Option<Motion>> = Mutex::new(None);

impl Motion {
    fn advance(&mut self, at: Instant, paused: bool, audio: impl FnOnce() -> (f32, [f32; crate::pc_audio::BANDS])) {
        if paused {
            self.last = None;
            return;
        }
        if let Some(last) = self.last.replace(at) {
            self.elapsed += at.saturating_duration_since(last);
        }
        (self.kick, self.bands) = audio();
    }

    fn sleeve(&mut self, ctx: &egui::Context, song: Option<&crate::music_lyrics::Timed>, rt: &Handle, seed: u64) -> Option<Sleeve> {
        let Some(song) = song else {
            self.album = None;
            return None;
        };
        if self.seed == seed {
            if let Some((_, sleeve)) = self.album.as_ref().filter(|(app, _)| *app == song.app) {
                return Some(sleeve.clone());
            }
            if self.last.is_none() {
                return None;
            }
        }
        self.album = None;
        let art = crate::party_colours::of(song, rt, true)?.art?;
        let sleeve = album_texture(ctx, &art);
        self.album = Some((song.app.clone(), sleeve.clone()));
        Some(sleeve)
    }

    /// Wait until resume to replace a visible transcription with a better one.
    fn words(&mut self, seed: u64, lyrics: &mut Option<Arc<Lyrics>>) {
        if self.last.is_none() && self.seed == seed && self.lyrics.is_some() {
            *lyrics = self.lyrics.clone();
        } else {
            self.lyrics = lyrics.clone();
        }
    }

    fn worn(&mut self, want: Option<Look>, chosen: bool) -> (Look, Look, f32) {
        let first = want.unwrap_or(party_styles::EMBER);
        let (before, look, since) = self.colours.get_or_insert((first, first, self.elapsed));
        let mut come = ((self.elapsed - *since).as_secs_f32() / 0.9).min(1.0);
        if let Some(next) = want.filter(|next| next != look && (self.last.is_some() || chosen)) {
            *before = if chosen { next } else { before.mixed(look, draw::smooth(come)) };
            *look = next;
            *since = self.elapsed;
            come = 0.0;
        }
        (*before, *look, come)
    }
}

/// The monitor, when it was last asked to fill it, attempts, and who keeps the keys.
static ASKED: Mutex<Option<([i32; 4], Instant, u8, bool)>> = Mutex::new(None);

/// Full screen on the monitor `rect` (pixels): asked a moment after the window stands there
/// (once the window manager has put it there), or sent there first; a few tries a monitor,
/// never a loop.
fn fill_monitor(ctx: &egui::Context, rect: [i32; 4], beside_game: bool) {
    let first = beside_game && ctx.cumulative_pass_nr() == 0;
    if first {
        #[cfg(not(windows))]
        crate::x11::open_inactive(party_lyrics::TITLE);
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
    }
    // (In the window's own scale, as egui reads and moves it: monitors may differ. A window
    // whose place is not told, as on Wayland itself, is taken to stand there.)
    let (full, outer, scale) = ctx.input(|i| (i.viewport().fullscreen.unwrap_or(false), i.viewport().outer_rect, i.pixels_per_point));
    let there = outer.is_none_or(|o| {
        let c = o.center().to_vec2() * scale;
        (rect[0] as f32..rect[2] as f32).contains(&c.x) && (rect[1] as f32..rect[3] as f32).contains(&c.y)
    });
    let mut asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
    let (tries, keep_keys) = match *asked {
        Some((r, at, n, keep)) if r == rect && !first => {
            if n >= 6 || at.elapsed() < std::time::Duration::from_millis(400) {
                return;
            }
            (n, keep)
        }
        _ => {
            *asked = Some((rect, Instant::now(), 0, first));
            return;
        }
    };
    if full && there {
        return;
    }
    *asked = Some((rect, Instant::now(), tries + 1, keep_keys));
    if keep_keys && there {
        #[cfg(not(windows))]
        if let Some(done) = crate::x11::fullscreen_inactive(party_lyrics::TITLE) {
            if done {
                *asked = Some((rect, Instant::now(), 6, true));
            }
            return;
        }
        #[cfg(windows)]
        {
            crate::win32::run_detached(|| {
                if let Some(hwnd) = crate::win32::own_window(party_lyrics::TITLE).filter(|&w| !crate::win32::covers_monitor(w)) {
                    let _ = crate::win32::cover_monitor(hwnd);
                }
            });
            return;
        }
    }
    let inset = ((rect[2] - rect[0]).min(rect[3] - rect[1]) / 8).max(40);
    ctx.send_viewport_cmd(match (full, there) {
        (false, true) => egui::ViewportCommand::Fullscreen(true),
        (true, _) => egui::ViewportCommand::Fullscreen(false),
        (false, false) => egui::ViewportCommand::OuterPosition(pos2((rect[0] + inset) as f32, (rect[1] + inset) as f32) / scale),
    });
}

/// What stands in the corner: the words' timing while Sir looks at it, else for a moment what he
/// just changed.
fn corner(ctx: &egui::Context, song: Option<&crate::music_lyrics::Timed>, [style, colours, effects]: [&str; 3]) -> String {
    if !party_lyrics::timing_shown() && !crate::music_lyrics::just_shifted() && !party_lyrics::just_chosen() {
        return String::new();
    }
    let (told, error, delay, late, shift) = crate::music_lyrics::timing();
    let shifts = format!("Words   this song {}, every song {}", party_lyrics::shift_in_words(shift.song), party_lyrics::shift_in_words(shift.all));
    let looks = format!("Style   {}\nColours {}\nEffects {effects}", if style.is_empty() { "changing" } else { style }, if party_styles::set_named(colours).is_some() { colours } else { "from the cover" });
    if !party_lyrics::timing_shown() {
        return if crate::music_lyrics::just_shifted() { shifts } else if party_lyrics::just_chosen() { looks } else { String::new() };
    }
    let (position, found) = song.map_or((0.0, None), |s| (s.position, s.lyrics.as_deref()));
    let from = found.map_or("no timed lyrics".into(), |l| {
        let at = l.lines.iter().rposition(|l| l.at <= position);
        let word = at.and_then(|i| l.lines[i].words.iter().rposition(|w| w.0 <= position));
        format!("{}, timed by the {}, line {} of {}, word {}", l.source, if l.by_word() { "word" } else { "line" }, at.map_or(0, |i| i + 1), l.lines.len(), word.map_or(0, |w| w + 1))
    });
    let frame = if song.is_some_and(|s| !s.running) {
        "Paused".to_string()
    } else {
        let dt = ctx.input(|i| i.unstable_dt).max(1e-4);
        format!("{:.1} ms, {:.0} a second", dt * 1000.0, 1.0 / dt)
    };
    format!("Player  {told:.3} s, {delay:.0} ms ahead of the sound\nClock   {position:.3} s, {error:+.0} ms to lean\nSinging {late:+.0} ms behind the words' times, by its sound\n{shifts}\nLyrics  {from}\n{looks}\nFrame   {frame}")
}

fn paint(p: &Painter, r: Rect, s: &Shown) {
    let come = draw::smooth(s.come);
    let status = match (s.score, s.title.is_empty(), s.none) {
        (_, true, _) => "Waiting for music",
        (None, _, true) => "No timed lyrics for this song",
        (None, ..) => "Finding the lyrics",
        _ => "",
    };
    let (silent, look) = (Score::default(), s.before.mixed(&s.look, come));
    let scene = styles::Scene { score: s.score.unwrap_or(&silent), look: &look, t: s.position, kick: s.kick, bands: s.bands, acts: s.acts, title: s.title, artist: s.artist, album: s.album, status };
    styles::paint(p, r, &scene, || {
        // The first glow is opaque over the entire viewport.
        if come < 1.0 {
            glow::paint(p, r, &s.before, (s.drift, s.now), 1.0);
        }
        if come > 0.0 {
            glow::paint(p, r, &s.look, (s.drift, s.now), come);
        }
    });
    if !s.note.is_empty() {
        let ink = holo::theme().ink();
        let at = r.left_bottom() + vec2(24.0, -24.0);
        let words = holo::galley(p, Face::Mono, s.note, 14.0, ink);
        p.rect_filled(Rect::from_min_size(at - vec2(10.0, words.size().y + 8.0), words.size() + vec2(20.0, 16.0)), 0.0, holo::a(Color32::BLACK, 0.7));
        p.galley(at - vec2(0.0, words.size().y), words, ink);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lyric_source::Line;
    use crate::ui_snapshot::Canvas;

    const LINES: [(f32, &str); 5] = [(10.0, "We light the city up tonight"), (14.0, "Every word in a colour of its own, and the bass shakes the whole room down"), (20.0, "Hey"), (24.0, "Max (you know) Mustermann"), (36.0, "One more time")];
    /// What `draw` paints on a screen of `size`.
    fn picture(size: (f32, f32), draw: impl Fn(&Painter, Rect)) -> Canvas {
        crate::ui_snapshot::Snapshot::new(vec2(size.0, size.1)).render(2, |ctx| {
            holo::install_fonts(ctx);
            egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| draw(ui.painter(), ui.max_rect()));
        })
    }

    /// The moment `position` of a song in these styles and this look, and how much of
    /// the screen its words take (0-1).
    fn moment(turns: &[Kind], look: Look, position: f32, size: (f32, f32)) -> (Canvas, f32) {
        let lyrics = Lyrics { lines: LINES.iter().map(|(at, text)| Line { at: *at, text: text.to_string(), words: Vec::new() }).collect(), source: "a test".into(), placed: true };
        let score = party_styles::score(&lyrics, turns, 1);
        let shown = Shown { title: "A Song of His Own", artist: "Max Mustermann", score: Some(&score), none: false, position, now: 3.7, drift: position, kick: 0.4, bands: &[0.6; crate::pc_audio::BANDS], acts: true, before: look, look, come: 1.0, album: None, note: "" };
        let (with, bare) = (picture(size, |p, r| paint(p, r, &shown)), picture(size, |p, r| glow::paint(p, r, &look, (position, 3.7), 1.0)));
        let words = (0..with.width * with.height).filter(|i| { let (x, y) = (i % with.width, i / with.width); with.pixel(x, y).iter().zip(bare.pixel(x, y)).any(|(a, b)| a.abs_diff(b) > 40) }).count();
        let share = words as f32 / (with.width * with.height) as f32;
        (with, share)
    }

    #[test]
    fn party_pause_holds_the_picture_through_a_fade_and_resumes_without_a_jump() {
        let _look = crate::holo_theme::look_for_pictures();
        let start = Instant::now();
        let mut frame = Motion::default();
        let beat = || (0.7, [0.2; crate::pc_audio::BANDS]);
        frame.advance(start, false, beat);
        frame.worn(Some(party_styles::EMBER), false);
        frame.worn(Some(party_styles::CLEAR), false);
        frame.advance(start + Duration::from_millis(450), false, beat);
        let render = |f: &mut Motion, position| {
            let (before, look, come) = f.worn(None, false);
            let now = f.elapsed.as_secs_f32();
            let score = party_styles::score(&every_show().0, &[Kind::Glide], 12);
            picture((384.0, 216.0), |p, r| paint(p, r, &Shown { title: "Test", artist: "", score: Some(&score), none: false, position, now, drift: 0.9 * now, kick: f.kick, bands: &f.bands, acts: true, before, look, come, album: None, note: "" }))
        };
        let same = |a: &Canvas, b: &Canvas| (0..a.width * a.height).all(|i| a.pixel(i % a.width, i / a.width) == b.pixel(i % b.width, i / b.width));
        let shown = render(&mut frame, 12.0);
        for sec in [1, 21, 3600] {
            frame.advance(start + Duration::from_secs(sec), true, || panic!("read live audio in a pause"));
            assert_eq!(frame.worn(Some(party_styles::NEON), false), (party_styles::EMBER, party_styles::CLEAR, 0.5));
            assert_eq!((frame.kick, frame.bands), beat());
            assert!(same(&shown, &render(&mut frame, 12.0)));
        }
        assert!(!same(&shown, &render(&mut frame, 18.0)));
        let resumed = start + Duration::from_secs(3601);
        frame.advance(resumed, false, beat);
        assert!(same(&shown, &render(&mut frame, 12.0)));
        frame.advance(resumed + Duration::from_millis(30), false, beat);
        assert_eq!(frame.elapsed, Duration::from_millis(480));
    }

    #[test]
    fn party_pause_accepts_a_new_song_and_keeps_a_visible_line() {
        let first = Arc::new(every_show().0);
        let later = Arc::new(every_show().0);
        let mut frame = Motion { seed: 12, ..Default::default() };
        frame.words(12, &mut Some(first.clone()));
        let mut found = Some(later.clone());
        frame.words(12, &mut found);
        assert!(Arc::ptr_eq(found.as_ref().unwrap(), &first));
        frame.words(13, &mut Some(later.clone()));
        assert!(Arc::ptr_eq(frame.lyrics.as_ref().unwrap(), &later));
    }

    #[test]
    fn party_rotation_follows_the_song_and_keeps_a_named_style() {
        let lyrics = Arc::new(every_show().0);
        let a = score_of(&lyrics, "", 17, None);
        let b = score_of(&lyrics, "", 83, None);
        assert_ne!(a.phrases, b.phrases);
        let pinned = score_of(&lyrics, "Highlighter", 83, None);
        assert!(pinned.phrases.iter().all(|p| p.kind == Kind::Highlighter));
        assert_eq!(b, score_of(&lyrics, "", 83, None));
    }

    #[test]
    fn concert_album_is_uncropped_and_reserved_for_the_automatic_show() {
        let _look = crate::holo_theme::look_for_pictures();
        let show = |style| staging("Master of Puppets", "Metallica", None, style);
        assert!(shows_album(show("")));
        assert!(!shows_album(show("Marionette")));
        assert!(!shows_album(staging("Ride the Lightning", "Metallica", None, "")));
        let show = show("").unwrap();
        let score = Score { stage: show.stage, backdrop: show.backdrop, ..Score::default() };
        let mut sleeve = egui::ColorImage::new([20, 20], Color32::WHITE);
        for y in 0..20 {
            for x in 0..20 {
                if !(2..18).contains(&x) || !(2..18).contains(&y) {
                    sleeve[(x, y)] = Color32::RED;
                }
            }
        }
        let art = crate::party_colours::Album {
            sleeve: Arc::new(sleeve),
            light: Arc::new(egui::ColorImage::new([4, 4], Color32::BLUE)),
        };
        for size in [(320., 180.), (180., 320.), (180., 180.)] {
            let frame = picture(size, |p, r| {
                let album = album_texture(p.ctx(), &art);
                let scene = styles::Scene { score: &score, look: show.look.as_ref().unwrap(), t: 1., kick: 0., bands: &[], acts: true, title: "Test", artist: "Max Mustermann", album: Some(&album), status: "" };
                styles::paint(p, r, &scene, || panic!("a full sleeve already covers the glow"));
            });
            let (x, y) = (frame.width / 2, frame.height / 2);
            assert!(frame.pixel(x, y).iter().all(|c| *c > 245));
            for (x, y) in [(x - 85, y), (x + 85, y), (x, y - 85), (x, y + 85)] {
                let [r, g, b] = frame.pixel(x, y);
                assert!(r > 245 && g < 5 && b < 5, "{size:?} at {x},{y}");
            }
            if x != y {
                let [r, g, b] = frame.pixel(5, 5);
                assert!(b > 70 && b < 150 && r < 5 && g < 5);
            }
        }
    }

    #[test]
    fn highlighter_skips_only_the_light_its_page_covers() {
        let _look = crate::holo_theme::look_for_pictures();
        let lyrics = Lyrics { lines: vec![Line { at: 2.0, text: "The rain rolls away".into(), words: Vec::new() }], source: "a test".into(), placed: true };
        let mut score = party_styles::score(&lyrics, &[Kind::Highlighter], 1);
        let end = score.phrases[0].until;
        use party_styles::Stage::{Column, Whole};
        for (stage, time, lit) in [(Whole, 0.1, true), (Whole, 2.2, false), (Column, 2.2, true), (Whole, end - 0.1, true), (Whole, end, true)] {
            score.stage = stage;
            let scene = styles::Scene { score: &score, look: &party_styles::HAZE, t: time, kick: 0.0, bands: &[0.0; crate::pc_audio::BANDS], acts: true, title: "", artist: "", album: None, status: "" };
            let called = std::cell::Cell::new(false);
            for size in [(640.0, 360.0), (270.0, 480.0)] {
                let page = picture(size, |p, r| styles::paint(p, r, &scene, || called.set(true)));
                assert_eq!(called.get(), lit, "{stage:?} at {time}");
                if !lit {
                    let original = picture(size, |p, r| {
                        p.rect_filled(r, 0.0, Color32::BLACK);
                        glow::paint(p, r, scene.look, (time, time), 1.0);
                        styles::paint(p, r, &scene, || {});
                    });
                    for y in 0..page.height {
                        for x in 0..page.width {
                            assert_eq!(page.pixel(x, y), original.pixel(x, y), "{size:?} at {x},{y}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn highlighter_band_stays_in_frame_on_wide_and_tall_pages() {
        let _look = crate::holo_theme::look_for_pictures();
        let look = party_styles::HAZE;
        for size in [(800.0, 360.0), (360.0, 640.0)] {
            let mut last = 0;
            for t in [10.1, 11.6, 12.9, 13.6] {
                let (canvas, _) = moment(&[Kind::Highlighter], look, t, size);
                let band = (0..canvas.width).filter(|&x| {
                    (canvas.height * 2 / 5..canvas.height * 3 / 5).any(|y| {
                        let [r, g, b] = canvas.pixel(x, y);
                        r > 165 && g < 190 && b > 185 && b > r
                    })
                }).collect::<Vec<_>>();
                assert!(band.len() > last, "{size:?} at {t}: {} after {last}", band.len());
                assert!(band[0] > 0 && band[band.len() - 1] + 1 < canvas.width);
                last = band.len();
            }
        }
    }

    /// Every style in every set of colours, on a wide, a tall and a small screen: its words stand
    /// there at every moment of a line.
    #[test]
    fn party_lyrics_say_their_words_in_every_style() {
        let _look = crate::holo_theme::look_for_pictures();
        for (i, kind) in Kind::all().enumerate() {
            let (set, look) = party_styles::SETS[i % party_styles::SETS.len()];
            for (n, (at, size)) in [(11.6, (1280.0, 720.0)), (15.3, (720.0, 1280.0)), (20.6, (640.0, 360.0))].into_iter().enumerate() {
                let (canvas, words) = moment(&[kind], look, at, size);
                assert!(words > 0.0015, "{kind:?} at {at} on {size:?}: {words}");
                if n == 0 {
                    canvas.save(&format!("party_lyrics_{}_{set}", kind.name().to_lowercase().replace(' ', "_")));
                }
            }
        }
    }

    /// Whatever a word can do is seen, in the dark and on paper.
    #[test]
    fn party_lyrics_draw_every_effect() {
        let _look = crate::holo_theme::look_for_pictures();
        let says = party_styles::ACTS.iter().filter_map(|(_, words)| words.split(' ').find(|word| !word.contains('_')));
        let lyrics = Lyrics { lines: says.enumerate().map(|(i, text)| Line { at: 1.0 + 2.0 * i as f32, text: text.to_string(), words: Vec::new() }).collect(), source: "a test".into(), placed: true };
        let score = party_styles::score(&lyrics, &[Kind::Visual], 1);
        let doing: Vec<_> = score.words.iter().filter(|w| w.act.is_some()).collect();
        assert!(doing.len() > 50, "{}", doing.len());
        for (i, word) in doing.into_iter().enumerate() {
            let (position, look) = (word.from + 0.4, party_styles::SETS[i % 2 * 4].1);
            let [with, bare] = [true, false].map(|acts| picture((480.0, 270.0), |p, r| paint(p, r, &Shown { title: "", artist: "", score: Some(&score), none: false, position, now: position, drift: 0.0, kick: 0.4, bands: &[0.6; crate::pc_audio::BANDS], acts, before: look, look, come: 1.0, album: None, note: "" })));
            let other = (0..480 * 270).filter(|i| with.pixel(i % 480, i / 480).iter().zip(bare.pixel(i % 480, i / 480)).any(|(a, b)| a.abs_diff(b) > 30)).count();
            assert!(other > 100, "{:?}: {other}", word.act);
        }
    }

    /// Before the singing the song's title stands there, and in a break three dots fill.
    #[test]
    fn party_lyrics_have_something_to_show_between_the_words() {
        let _look = crate::holo_theme::look_for_pictures();
        for (name, look, at) in [("party_lyrics_before", party_styles::NEON, 3.0), ("party_lyrics_break", party_styles::HAZE, 33.0)] {
            let (canvas, words) = moment(&Kind::turns(""), look, at, (1280.0, 720.0));
            assert!(words > 0.0005, "{name}: {words}");
            canvas.save(name);
        }
    }

    /// Where no graphics card draws the world of blocks (an offscreen picture has none), any song
    /// in it, and Fairy in its show, still shows every line: a line of one word, a long line of long
    /// words, one of letters no block spells and one sung all at once, each drawn as it begins and
    /// after it, on a wide and on a tall screen; and after Fairy's last line it goes dark.
    #[test]
    fn the_block_world_without_its_card_still_shows_every_line() {
        let _look = crate::holo_theme::look_for_pictures();
        let texts = ["Hey", "Über die Straße läuft ein unbeschreiblichwunderschönes Mädchen mit zweiundzwanzig Luftballons durch die Nacht", "\u{6771}\u{4eac} \u{306e} \u{591c} \u{266a} \u{bf}qué?", "all at once"];
        let lines = (0..80).map(|i| {
            let at = 2.0 + 5.0 * i as f32;
            Line { at, text: texts[i / 20].to_string(), words: if i / 20 == 3 { vec![(at, at); 3] } else { Vec::new() } }
        });
        let lyrics = Arc::new(Lyrics { lines: lines.collect(), source: "a test".into(), placed: true });
        let look = party_styles::SETS[0].1;
        let fairy = crate::party_shows::of("Fairy", "John Michael Howell");
        assert!(fairy.is_some());
        for (show, size) in [(None, (320.0, 180.0)), (fairy, (180.0, 320.0))] {
            let score = score_of(&lyrics, Kind::World.name(), 1, show);
            let moments: Vec<f32> = score.phrases.iter().flat_map(|p| [p.from + 0.05, p.until + 0.3]).chain([0.5, 450.0]).collect();
            for position in moments {
                let canvas = picture(size, |p, r| paint(p, r, &Shown { title: "A Song", artist: "Max Mustermann", score: Some(&score), none: false, position, now: position, drift: position, kick: 0.4, bands: &[0.6; crate::pc_audio::BANDS], acts: true, before: look, look, come: 1.0, album: None, note: "" }));
                let all = canvas.width * canvas.height;
                let lit = (0..all).filter(|i| canvas.pixel(i % canvas.width, i / canvas.width).iter().take(3).any(|c| *c > 24)).count() as f32 / all as f32;
                assert!(if position > 400.0 && show.is_some() { lit < 0.01 } else { lit > 0.02 }, "Fairy's show {} at {position}: {lit}", show.is_some());
            }
        }
    }

    /// A little song with a verse and a chorus twice and a break between them, and every show
    /// (Back In Black's helmet, the scenes of the kit and of the genres and the rest).
    fn every_show() -> (Lyrics, impl Iterator<Item = &'static crate::party_shows::Show>) {
        let (verse, chorus) = (["the lantern sways above the gate", "a river hums beneath the stones"], ["oh paper moon", "hold the silver line"]);
        let sung = [(4.0, verse[0]), (6.0, verse[1]), (9.0, chorus[0]), (11.0, chorus[1]), (28.0, verse[1]), (30.0, verse[0]), (33.0, chorus[0]), (35.0, chorus[1])];
        let lyrics = Lyrics { lines: sung.iter().map(|(at, text)| Line { at: *at, text: text.to_string(), words: Vec::new() }).collect(), source: "a test".into(), placed: true };
        (lyrics, crate::party_shows::SHOWS.iter().chain(crate::party_scenes::songs().chain(&crate::party_genres::SONGS).map(|s| &s.show)))
    }
    /// Before the words, in a verse, in a chorus, in a break and after the last words, on a wide
    /// and on a tall screen.
    const MOMENTS: [(f32, (f32, f32)); 5] = [(1.0, (320.0, 180.0)), (5.0, (180.0, 320.0)), (10.0, (320.0, 180.0)), (20.0, (180.0, 320.0)), (48.0, (320.0, 180.0))];

    /// Every show with a backdrop of its own draws its whole song on a wide and on a tall screen.
    #[test]
    fn every_show_draws_its_whole_song() {
        let _look = crate::holo_theme::look_for_pictures();
        let (lyrics, shows) = every_show();
        for show in shows.filter(|s| s.backdrop.is_some()) {
            let mut score = party_styles::score(&lyrics, &Kind::turns(""), 1);
            crate::party_shows::stage(&mut score, &lyrics, show);
            let look = show.look.unwrap_or(party_styles::NEON);
            for (at, size) in MOMENTS {
                let shown = Shown { title: show.title, artist: show.artist, score: Some(&score), none: false, position: at, now: at, drift: at, kick: 0.4, bands: &[0.6; crate::pc_audio::BANDS], acts: true, before: look, look, come: 1.0, album: None, note: "" };
                let (with, bare) = (picture(size, |p, r| paint(p, r, &shown)), picture(size, |p, r| glow::paint(p, r, &look, (at, at), 1.0)));
                let drawn = (0..with.width * with.height).filter(|i| { let (x, y) = (i % with.width, i / with.width); with.pixel(x, y).iter().zip(bare.pixel(x, y)).any(|(a, b)| a.abs_diff(b) > 40) }).count();
                assert!(drawn as f32 > 0.004 * (with.width * with.height) as f32, "{} at {at} on {size:?}: {drawn}", show.title);
            }
        }
    }

    /// Nothing moves with the music (the owner, 2026-12-20: nothing shakes, jumps or pumps with the
    /// beat): every show, scene and turn of styles draws the same picture on the loudest beat as in
    /// silence. Back In Black's arc reactor alone glows a little brighter on a heavy hit.
    #[test]
    fn nothing_moves_with_the_beat() {
        let _look = crate::holo_theme::look_for_pictures();
        let (lyrics, shows) = every_show();
        for (style, show) in [("", None), (party_styles::GLOWING, None)].into_iter().chain(shows.map(|s| ("", Some(s)))) {
            let mut score = party_styles::score(&lyrics, &Kind::turns(style), 1);
            if let Some(show) = show {
                crate::party_shows::stage(&mut score, &lyrics, show);
            }
            let (name, look) = (show.map_or(style, |s| s.title), show.and_then(|s| s.look).unwrap_or(party_styles::NEON));
            for (at, size) in MOMENTS {
                let [calm, loud] = [0.0, 1.0].map(|beat| picture(size, |p, r| paint(p, r, &Shown { title: "A Song of His Own", artist: "Max Mustermann", score: Some(&score), none: false, position: at, now: at, drift: at, kick: beat, bands: &[beat; crate::pc_audio::BANDS], acts: true, before: look, look, come: 1.0, album: None, note: "" })));
                let moved = (0..calm.width * calm.height).filter(|i| calm.pixel(i % calm.width, i / calm.width) != loud.pixel(i % calm.width, i / calm.width)).count();
                let bound = if name == "backinblack" { calm.width * calm.height / 25 } else { 0 };
                assert!(moved <= bound, "{name:?} at {at} on {size:?}: {moved} pixels follow the beat");
            }
        }
    }

    /// Whatever it shows, a look that comes up over another one starts as that one and ends as
    /// itself, and one asked for half-way starts where the light stands.
    #[test]
    fn one_look_comes_up_over_another() {
        use party_styles::{CLEAR, EMBER};
        assert_eq!(EMBER.mixed(&CLEAR, 1.0), CLEAR);
        let half = EMBER.mixed(&CLEAR, 0.5);
        assert!((0..3).all(|c| half.sung[c].abs_diff(((u16::from(EMBER.sung[c]) + u16::from(CLEAR.sung[c])) / 2) as u8) <= 1));
        assert_eq!(EMBER.mixed(&CLEAR, 0.0).glow, EMBER.glow);
    }
}
