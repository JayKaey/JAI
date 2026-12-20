//! The party lyrics' window (`party_lyrics`): the whole of a monitor, black, the song's colours
//! flowing round its edges and the words in time with it in the style they stand in
//! (`party_styles` says what is shown when, `styles` places it, `draw` and `type_` draw it,
//! `glow` is the light). Full screen on the monitor Sir works on, or the one he sent it to;
//! Escape ends it. Where the song is comes from `music_lyrics`; nothing here waits for anything.

use crate::holo::{self, Face};
use crate::lyric_source::Lyrics;
use crate::party_lyrics;
use crate::party_shows::{self, Show};
use crate::party_styles::{self, Backdrop, Kind, Look, Score};
use eframe::egui::{self, pos2, vec2, Color32, Painter, Rect, ViewportBuilder, ViewportId};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tokio::runtime::Handle;

#[path = "gui_party_draw.rs"]
mod draw;
#[path = "gui_party_glow.rs"]
mod glow;
#[path = "gui_party_styles.rs"]
mod styles;
#[path = "gui_party_type.rs"]
mod type_;

/// What one frame shows.
struct Shown<'a> {
    title: &'a str,
    artist: &'a str,
    /// Its words (None: still looked for, or, with `none`, there are none).
    score: Option<&'a Score>,
    none: bool,
    /// Where the song is (s).
    position: f32,
    /// The clock of the grain, and that of the light, which runs quicker the louder the music (s).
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
        let found = stands.and_then(|w| Some((w.hwnd, 1e6 / crate::x11::refresh_hz(Some([(w.rect[0] + w.rect[2]) / 2, (w.rect[1] + w.rect[3]) / 2]))?)));
        *WINDOW.lock().unwrap_or_else(|e| e.into_inner()) = found;
    });
}

/// Opens it while it is on (closed by no longer being asked for).
pub(super) fn show(ctx: &egui::Context, app: &crate::app::Jai, rt: &Handle) {
    if !party_lyrics::is_on() {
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
    crate::lyric_ear::show(app, rt);
    let (app, rt) = (app.clone(), rt.clone());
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
            let ahead = super::refresh_times().1.as_secs_f32();
            let song = crate::music_lyrics::timed(ahead);
            let (kick, _) = crate::pc_audio::pulses();
            let (style, colours, acts, players) = app.config().read(|c| (c.interface.party_style.clone(), c.interface.party_colours.clone(), c.interface.party_effects, [c.interface.party_hero.clone(), c.interface.party_fairy.clone()]));
            styles::wear(&players[0], &players[1]);
            let set = party_styles::set_named(&colours);
            thread_local! { static PLAYLIST: std::cell::RefCell<Playlist> = Default::default(); }
            let (show, score, chosen) = song.as_ref().map_or((None, None, None), |song| {
                PLAYLIST.with_borrow_mut(|list| list.frame(song, &style, &rt))
            });
            let atmospheric = show.is_some_and(|s| matches!(s.backdrop, Some(Backdrop::Scene(_))));
            let verse = chosen.is_some_and(Kind::is_verse) || atmospheric;
            let acts = acts && !verse && (!style.is_empty() || show.is_some());
            let want = set.or_else(|| {
                let mut look = show?.look?;
                if show?.artist.is_empty() {
                    if let Some(cover) = crate::party_colours::of(song.as_ref()?, &rt) {
                        look.glow = look.mixed(&cover, 0.52).glow;
                    }
                }
                Some(look)
            }).or_else(|| song.as_ref().map_or(Some(party_styles::EMBER), |s| crate::party_colours::of(s, &rt)));
            let (before, look, come) = worn(want);
            let label = match chosen { Some(kind) => kind.name(), None => &style };
            let note = corner(ctx, song.as_ref(), [label, &colours, if acts { "on" } else { "off" }]);
            let position = song.as_ref().map_or(0.0, |s| s.position);
            let now = if verse { position.max(0.0) } else { since_it_opened() + ahead };
            let shown = Shown {
                title: song.as_ref().map_or("", |s| s.title.as_str()),
                artist: song.as_ref().map_or("", |s| s.artist.as_str()),
                score: score.as_deref(),
                none: song.as_ref().is_some_and(|s| s.searched && s.lyrics.is_none()),
                position,
                now,
                // (The light's own clock runs evenly: quicker with louder music, it pumped.)
                drift: now * 0.9,
                kick,
                bands: &crate::pc_audio::bands(),
                acts,
                before,
                look,
                come: if verse { 1.0 } else { come },
                note: &note,
            };
            egui::CentralPanel::default().frame(egui::Frame::none().fill(Color32::BLACK)).show(ctx, |ui| paint(ui.painter(), ui.max_rect(), &shown));
            ctx.request_repaint();
        });
    });
}

/// Retain the sequence across seeks, new word timings and monitor changes. Only the UI thread
/// owns the receiver. Replacing it on a skip discards late results from the previous song.
#[derive(Default)]
struct Playlist {
    track: Option<u64>,
    previous: Option<Kind>,
    chosen: Option<Kind>,
    order: Vec<Kind>,
    style: String,
    show: Option<&'static Show>,
    lyrics: Option<Arc<Lyrics>>,
    pending: Option<std::sync::mpsc::Receiver<Arc<Score>>>,
    shown: Option<Arc<Score>>,
}

impl Playlist {
    fn frame(&mut self, song: &crate::music_lyrics::Timed, style: &str, rt: &Handle) -> (Option<&'static Show>, Option<Arc<Score>>, Option<Kind>) {
        let seed = party_styles::seed(&song.title, &song.artist);
        let changed = self.track != Some(seed);
        if changed || self.style != style {
            let previous = if changed { self.chosen.or(self.previous) } else { self.previous };
            *self = Self { track: Some(seed), previous, style: style.to_owned(), ..Self::default() };
            if style.is_empty() {
                self.show = party_shows::of(&song.title, &song.artist)
                    .or_else(|| crate::party_genres::show(&song.title, &song.artist, song.lyrics.as_deref()));
            } else {
                self.chosen = Kind::named(style);
            }
            self.shown = self.show.map(|s| Arc::new(Score { backdrop: s.backdrop, ..Score::default() }));
        }
        if let Some(lyrics) = song.lyrics.as_ref().filter(|l| !self.lyrics.as_ref().is_some_and(|old| Arc::ptr_eq(l, old))) {
            if style.is_empty() && self.order.is_empty() {
                self.show = self.show.or_else(|| crate::party_genres::show(&song.title, &song.artist, Some(lyrics)));
                self.order = party_shows::presets(self.show, &song.title, lyrics, seed, self.previous);
                self.chosen = self.order.first().copied();
            }
            self.lyrics = Some(lyrics.clone());
            let (send, receive) = std::sync::mpsc::channel();
            self.pending = Some(receive);
            let (lyrics, show, automatic) = (lyrics.clone(), self.show, style.is_empty());
            let turns = if automatic { self.order.clone() } else { Kind::turns(style) };
            rt.spawn_blocking(move || {
                let _ = send.send(score_of(&lyrics, &turns, seed, show, automatic));
            });
        }
        if let Some(receive) = self.pending.take() {
            match receive.try_recv() {
                Ok(score) => self.shown = Some(score),
                Err(std::sync::mpsc::TryRecvError::Empty) => self.pending = Some(receive),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.lyrics = None,
            }
        }
        // During an instrumental remember the last visible layout, including after a seek.
        if self.order.len() > 1 {
            if let Some(score) = &self.shown {
                let next = score.phrases.partition_point(|p| p.from <= song.position);
                self.chosen = score.phrases.get(next.saturating_sub(1)).map(|p| p.kind).or_else(|| self.order.first().copied());
            }
        }
        (self.show, self.shown.clone(), self.chosen)
    }
}

/// Prepare the track off the render thread, including any search for missing glyphs.
fn score_of(lyrics: &Lyrics, turns: &[Kind], seed: u64, show: Option<&Show>, automatic: bool) -> Arc<Score> {
    let mut score = party_styles::score(lyrics, if automatic { &turns[..1] } else { turns }, seed);
    if automatic && turns.len() > 1 {
        party_shows::rotate(&mut score, lyrics, show, turns, seed);
    } else if let Some(show) = show {
        party_shows::stage(&mut score, lyrics, show);
    }
    for (i, line) in party_styles::sung_lines(lyrics).into_iter().enumerate().filter(|(_, l)| !l.syllables.is_empty()) {
        let Some(p) = score.phrases.iter().find(|p| p.line == i) else { continue };
        let mut j = p.first;
        for (index, word) in line.text.split_whitespace().enumerate() {
            let plain = party_styles::plain(word);
            if plain.is_empty() { continue }
            let prefix = word[..word.find(plain).unwrap_or(0)].chars().count();
            for &(_, ch, time) in line.syllables.iter().filter(|s| s.0 == index) {
                let fraction = ch.saturating_sub(prefix) as f32 / plain.chars().count() as f32;
                if fraction > 0.0 && fraction < 1.0 {
                    score.syllables.entry(j).or_default().push((line.at + time, fraction));
                }
            }
            j += 1;
        }
    }
    score.words.iter().for_each(|w| type_::ready(&w.text));
    Arc::new(score)
}

/// The look on the screen and the one before it: another one wanted (the next song, another set
/// of colours) comes up over this one within a second. Nothing wanted yet: this one stays.
fn worn(want: Option<Look>) -> (Look, Look, f32) {
    static WORN: Mutex<Option<(Look, Look, Instant)>> = Mutex::new(None);
    let mut worn = WORN.lock().unwrap_or_else(|e| e.into_inner());
    let (mut before, mut look, mut since) = worn.unwrap_or_else(|| { let first = want.unwrap_or(party_styles::EMBER); (first, first, Instant::now()) });
    let come = || (since.elapsed().as_secs_f32() / 0.9).min(1.0);
    if let Some(next) = want.filter(|next| *next != look) {
        (before, look, since) = (before.mixed(&look, draw::smooth(come())), next, Instant::now());
    }
    *worn = Some((before, look, since));
    (before, look, (since.elapsed().as_secs_f32() / 0.9).min(1.0))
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

/// What stands in the corner: the words' timing while Sir looks at it, else for a moment what he
/// just changed.
fn corner(ctx: &egui::Context, song: Option<&crate::music_lyrics::Timed>, [style, colours, effects]: [&str; 3]) -> String {
    let (told, error, delay, late, shift) = crate::music_lyrics::timing();
    let shifts = format!("Words   this song {}, every song {}", party_lyrics::shift_in_words(shift.song), party_lyrics::shift_in_words(shift.all));
    let looks = format!("Style   {}\nColours {}\nEffects {effects}", if style.is_empty() { "automatic" } else { style }, if party_styles::set_named(colours).is_some() { colours } else { "from the cover" });
    if !party_lyrics::timing_shown() {
        return if crate::music_lyrics::just_shifted() { shifts } else if party_lyrics::just_chosen() { looks } else { String::new() };
    }
    let (position, found) = song.map_or((0.0, None), |s| (s.position, s.lyrics.as_deref()));
    let from = found.map_or("no timed lyrics".into(), |l| {
        let at = l.lines.iter().rposition(|l| l.at <= position);
        let word = at.and_then(|i| l.lines[i].words.iter().rposition(|w| w.0 <= position));
        format!("{}, timed by the {}, line {} of {}, word {}", l.source, if l.by_word() { "word" } else { "line" }, at.map_or(0, |i| i + 1), l.lines.len(), word.map_or(0, |w| w + 1))
    });
    let dt = ctx.input(|i| i.unstable_dt).max(1e-4);
    format!("Player  {told:.3} s, {delay:.0} ms ahead of the sound\nClock   {position:.3} s, {error:+.0} ms to lean\nSinging {late:+.0} ms behind the words' times, by its sound\n{shifts}\nLyrics  {from}\n{looks}\nFrame   {:.1} ms, {:.0} a second", dt * 1000.0, 1.0 / dt)
}

/// How long the party has been on (s). (J.A.I.'s own time is days: too coarse by then to glide by.)
fn since_it_opened() -> f32 {
    static OPEN: Mutex<Option<(Instant, Instant)>> = Mutex::new(None);
    let now = Instant::now();
    let mut open = OPEN.lock().unwrap_or_else(|e| e.into_inner());
    let since = open.filter(|o| now.duration_since(o.1).as_secs() < 5).map_or(now, |o| o.0);
    *open = Some((since, now));
    now.duration_since(since).as_secs_f32()
}


fn paint(p: &Painter, r: Rect, s: &Shown) {
    let come = draw::smooth(s.come);
    if !s.score.is_some_and(|score| matches!(score.backdrop, Some(Backdrop::Scene(_)))) {
        if come < 1.0 {
            glow::paint(p, r, &s.before, (s.drift, s.now), 1.0);
        }
        glow::paint(p, r, &s.look, (s.drift, s.now), come);
    }
    let status = match (s.score.filter(|score| !score.words.is_empty()), s.title.is_empty(), s.none) {
        (_, true, _) => "Waiting for music",
        (None, _, true) => "No timed lyrics for this song",
        (None, ..) => "Finding the lyrics",
        _ => "",
    };
    let (silent, look) = (Score::default(), s.before.mixed(&s.look, come));
    styles::paint(p, r, &styles::Scene { score: s.score.unwrap_or(&silent), look: &look, t: s.position, kick: s.kick, bands: s.bands, acts: s.acts, title: s.title, artist: s.artist, status });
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

    fn lrc(text: &str) -> Lyrics {
        Lyrics { lines: crate::lyric_source::parse_lrc(text), source: "test".into(), placed: true }
    }

    #[test]
    fn a_syllable_fills_at_its_timestamp_even_after_a_repeat_or_seek() {
        let timed = lrc("[00:01.00][00:11.00]<00:01.00>sun<00:01.20>rise<00:02.00>");
        let score = score_of(&timed, &[Kind::Ship], 8, None, false);
        assert_eq!(score.words.len(), 2);
        for j in [1, 0] {
            let start = 1.0 + j as f32 * 10.0;
            assert!((score.progress(j, start + 0.2) - 3.0 / 7.0).abs() < 1e-4);
            assert!((score.progress(j, start + 0.6) - 5.0 / 7.0).abs() < 1e-4);
            for hz in [60, 120, 144, 180] {
                let mut previous = 0.0;
                for frame in 0..=hz {
                    let t = start + frame as f32 / hz as f32;
                    let now = score.progress(j, t);
                    assert!(now >= previous && now <= 1.0);
                    previous = now;
                }
                assert_eq!(previous, 1.0);
            }
        }
        let old: Line = serde_json::from_str(r#"{"at":1.0,"text":"rain","words":[]}"#).unwrap();
        assert!(old.syllables.is_empty());
        let score = score_of(&lrc("[00:02.00]rivers flow\n[00:04.00]running"), &[Kind::Reel], 8, None, false);
        assert!(score.syllables.is_empty());
        let w = &score.words[0];
        assert!((score.progress(0, (2.0 + w.to) * 0.5) - 0.5).abs() < 0.001);
    }

    #[tokio::test]
    async fn playlist_drops_stale_work_and_keeps_the_choice_through_retiming() {
        let mut list = Playlist::default();
        let rt = Handle::current();
        let mut song = crate::music_lyrics::Timed {
            title: "It's a Long Way to the Top".into(), artist: "AC/DC".into(), app: String::new(),
            position: 11.0, lyrics: Some(Arc::new(lrc("[00:01.00]earlier"))), searched: true,
        };
        assert_eq!(list.frame(&song, "", &rt).2, Some(Kind::Ship));
        song.title = "Cool & Fresh".into();
        song.artist = "Julien Bam".into();
        song.lyrics = None;
        assert!(list.frame(&song, "", &rt).1.unwrap().words.is_empty());
        for line in ["[00:02.00]later", "[00:02.00]<00:02.00>la<00:02.10>ter"] {
            song.position -= 3.0;
            song.lyrics = Some(Arc::new(lrc(line)));
            assert_eq!(list.frame(&song, "", &rt).2, Some(Kind::FisheyeVisual));
            tokio::time::timeout(std::time::Duration::from_secs(10), async {
                while list.pending.is_some() {
                    tokio::task::yield_now().await;
                    list.frame(&song, "", &rt);
                }
            }).await.unwrap();
            let score = list.shown.as_ref().unwrap();
            assert_eq!(score.words[0].text, "later");
            assert_eq!(score.phrases[0].kind, Kind::FisheyeVisual);
        }
        assert!(!list.shown.as_ref().unwrap().syllables.is_empty());
        for name in ["Cool & Fresh", "Another song"] {
            song.title = name.into();
            assert_eq!(list.frame(&song, "Prism", &rt).2, Some(Kind::Prism));
        }
    }

    #[test]
    fn rotation_follows_seeks_and_the_next_song_skips_the_last_visible_layout() {
        let lyrics = Arc::new(lrc("[00:01.00]one\n[00:04.00]two\n[00:07.00]three\n[00:10.00]four"));
        let mut song = crate::music_lyrics::Timed {
            title: "Cool & Fresh".into(), artist: "Julien Bam".into(), app: String::new(),
            position: 1.0, lyrics: Some(lyrics.clone()), searched: true,
        };
        let show = party_shows::of(&song.title, &song.artist);
        let seed = party_styles::seed(&song.title, &song.artist);
        let order = party_shows::presets(show, &song.title, &lyrics, seed, None);
        let shown = score_of(&lyrics, &order, seed, show, true);
        let mut list = Playlist { track: Some(seed), show, order, shown: Some(shown), lyrics: Some(lyrics.clone()), ..Default::default() };
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        for (t, want) in [(1.0, Kind::Ship), (8.0, Kind::FisheyeVisual), (2.0, Kind::Ship), (30.0, Kind::FisheyeVisual)] {
            song.position = t;
            assert_eq!(list.frame(&song, "", rt.handle()).2, Some(want));
        }
        song.title = "Crab Rave".into();
        song.artist = "Noisestorm".into();
        song.position = 1.0;
        assert_eq!(list.frame(&song, "", rt.handle()).2, Some(Kind::Warp));
        assert!(score_of(&lyrics, &[Kind::Prism], seed, None, false).phrases.iter().all(|p| p.kind == Kind::Prism));
    }

    #[test]
    fn the_new_backdrop_and_verse_return_to_the_same_frame_without_extra_word_effects() {
        let _look = crate::holo_theme::look_for_pictures();
        let song = party_shows::of("Cool & Fresh", "Julien Bam").unwrap();
        let score = score_of(&lrc("[00:01.00]ice fire moon\n[00:05.00]blue sun"), &[Kind::Ship, Kind::FisheyeVisual], 0, Some(song), true);
        let look = song.look.unwrap();
        let draw = |t, acts| picture((512.0, 288.0), |p, r| styles::paint(p, r, &styles::Scene {
            score: &score, look: &look, t, kick: 0.0, bands: &[], acts, title: "", artist: "", status: "",
        }));
        let first = draw(1.5, true);
        let later = draw(5.5, true);
        let back = draw(1.5, false);
        let same = |other: Canvas| (0..first.height).all(|y| (0..first.width).all(|x| first.pixel(x, y) == other.pixel(x, y)));
        assert!(!same(later));
        assert!(same(back));
    }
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
        let lyrics = Lyrics { lines: LINES.iter().map(|(at, text)| Line { syllables: Vec::new(), at: *at, text: text.to_string(), words: Vec::new() }).collect(), source: "a test".into(), placed: true };
        let score = party_styles::score(&lyrics, turns, 1);
        let shown = Shown { title: "A Song of His Own", artist: "Max Mustermann", score: Some(&score), none: false, position, now: 3.7, drift: position, kick: 0.4, bands: &[0.6; crate::pc_audio::BANDS], acts: true, before: look, look, come: 1.0, note: "" };
        let (with, bare) = (picture(size, |p, r| paint(p, r, &shown)), picture(size, |p, r| glow::paint(p, r, &look, (position, 3.7), 1.0)));
        let words = (0..with.width * with.height).filter(|i| { let (x, y) = (i % with.width, i / with.width); with.pixel(x, y).iter().zip(bare.pixel(x, y)).any(|(a, b)| a.abs_diff(b) > 40) }).count();
        let share = words as f32 / (with.width * with.height) as f32;
        (with, share)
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
        let lyrics = Lyrics { lines: says.enumerate().map(|(i, text)| Line { syllables: Vec::new(), at: 1.0 + 2.0 * i as f32, text: text.to_string(), words: Vec::new() }).collect(), source: "a test".into(), placed: true };
        let score = party_styles::score(&lyrics, &[Kind::Visual], 1);
        let doing: Vec<_> = score.words.iter().filter(|w| w.act.is_some()).collect();
        assert!(doing.len() > 50, "{}", doing.len());
        for (i, word) in doing.into_iter().enumerate() {
            let (position, look) = (word.from + 0.4, party_styles::SETS[i % 2 * 4].1);
            let [with, bare] = [true, false].map(|acts| picture((480.0, 270.0), |p, r| paint(p, r, &Shown { title: "", artist: "", score: Some(&score), none: false, position, now: position, drift: 0.0, kick: 0.4, bands: &[0.6; crate::pc_audio::BANDS], acts, before: look, look, come: 1.0, note: "" })));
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
            Line { syllables: Vec::new(), at, text: texts[i / 20].to_string(), words: if i / 20 == 3 { vec![(at, at); 3] } else { Vec::new() } }
        });
        let lyrics = Arc::new(Lyrics { lines: lines.collect(), source: "a test".into(), placed: true });
        let look = party_styles::SETS[0].1;
        let fairy = crate::party_shows::of("Fairy", "John Michael Howell");
        assert!(fairy.is_some());
        for (show, size) in [(None, (320.0, 180.0)), (fairy, (180.0, 320.0))] {
            let score = score_of(&lyrics, &[Kind::World], 1, show, true);
            let moments: Vec<f32> = score.phrases.iter().flat_map(|p| [p.from + 0.05, p.until + 0.3]).chain([0.5, 450.0]).collect();
            for position in moments {
                let canvas = picture(size, |p, r| paint(p, r, &Shown { title: "A Song", artist: "Max Mustermann", score: Some(&score), none: false, position, now: position, drift: position, kick: 0.4, bands: &[0.6; crate::pc_audio::BANDS], acts: true, before: look, look, come: 1.0, note: "" }));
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
        let lyrics = Lyrics { lines: sung.iter().map(|(at, text)| Line { syllables: Vec::new(), at: *at, text: text.to_string(), words: Vec::new() }).collect(), source: "a test".into(), placed: true };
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
                let shown = Shown { title: show.title, artist: show.artist, score: Some(&score), none: false, position: at, now: at, drift: at, kick: 0.4, bands: &[0.6; crate::pc_audio::BANDS], acts: true, before: look, look, come: 1.0, note: "" };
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
                let [calm, loud] = [0.0, 1.0].map(|beat| picture(size, |p, r| paint(p, r, &Shown { title: "A Song of His Own", artist: "Max Mustermann", score: Some(&score), none: false, position: at, now: at, drift: at, kick: beat, bands: &[beat; crate::pc_audio::BANDS], acts: true, before: look, look, come: 1.0, note: "" })));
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
