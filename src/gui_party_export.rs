//! Render the same score and callbacks as the window, one decoded audio
//! interval per frame. The only pixels we read belong to this framebuffer.
use super::{compose, egui, holo, paint, party_styles, staging, styles, Handle, Look, Lyrics, Rect, Score, Shown};
use crate::party_export::{check, FPS, RATE, SIZE};
use crate::{music::NowPlaying, music_lyrics::Timed, party_colours, pc_audio};
use eframe::{
    egui_glow,
    glow::{self, HasContext},
};
use std::io::{BufReader, Read};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub(crate) struct Style {
    pub style: String,
    pub colours: String,
    pub acts: bool,
    pub players: [String; 2],
}

pub(crate) struct Video {
    title: String,
    artist: String,
    style: Style,
    score: Arc<Score>,
    look: Look,
    album: Option<party_colours::Album>,
}

impl Video {
    pub fn new(rt: &Handle, track: &NowPlaying, style: Style, lyrics: &Lyrics, cancel: &AtomicBool) -> Result<Self, String> {
        let title = track.title.clone();
        let artist = track.artist.clone();
        let seed = party_styles::seed(&title, &artist);
        let show = staging(&title, &artist, Some(lyrics), &style.style);
        let score = compose(lyrics, &style.style, seed, show);
        if score.words.is_empty() {
            return Err("I couldn't find the song's timed words.".into());
        }
        let song = Timed { app: track.app.clone(), title: title.clone(), artist: artist.clone(), position: 0.0, running: true, lyrics: None, searched: true };
        let start = Instant::now();
        let mut look = party_styles::set_named(&style.colours).or(show.and_then(|s| s.look));
        let display = super::shows_album(show);
        let mut album = None;
        let wait = Duration::from_secs(if display { 4 } else { 2 });
        while (look.is_none() || display) && start.elapsed() < wait {
            check(cancel)?;
            if let Some(cover) = party_colours::of(&song, rt, display) {
                look.get_or_insert(cover.look);
                album = cover.art;
                break;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        Ok(Self { title, artist, style, score, album, look: look.unwrap_or_else(|| party_colours::own(seed)) })
    }

    pub fn draw(
        self,
        audio: &Path,
        clock: impl Fn(f32) -> f32,
        cancel: &AtomicBool,
        count: u64,
        send: &mut dyn FnMut(&[u8]) -> Result<(), String>,
    ) -> Result<(), String> {
        let mut file = BufReader::new(std::fs::File::open(audio).map_err(|_| "I couldn't read the soundtrack.")?);
        crate::party_gl::render(|gl| {
            let ctx = egui::Context::default();
            holo::install_fonts(&ctx);
            let album = self.album.as_ref().map(|art| super::album_texture(&ctx, art));
            let mut painter = egui_glow::Painter::new(gl.clone(), "", None, true).map_err(|_| "I couldn't open the lyrics renderer.")?;
            let result = (|| {
                styles::world::for_video(&gl, &self.score, &self.style.players, cancel)?;
                let target = framebuffer(&gl)?;
                let mut rgba = vec![0; (SIZE[0] * SIZE[1] * 4) as usize];
                let rect = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(SIZE[0] as f32, SIZE[1] as f32));
                let mut meters = Meters::default();
                for index in 0..count {
                    check(cancel)?;
                    let time = (index as f64 / FPS as f64) as f32;
                    meters.advance(&mut file)?;
                    let shown = Shown {
                        album: album.as_ref(),
                        title: &self.title,
                        artist: &self.artist,
                        score: Some(&self.score),
                        none: false,
                        position: clock(time),
                        now: time,
                        drift: 0.9 * time,
                        kick: meters.beats.0,
                        bands: &meters.bands,
                        acts: self.style.acts,
                        before: self.look,
                        look: self.look,
                        come: 1.0,
                        note: "",
                    };
                    let input = egui::RawInput { screen_rect: Some(rect), time: Some(time as f64), predicted_dt: 1.0 / FPS as f32, ..Default::default() };
                    let output = ctx.run(input, |ctx| paint(&ctx.layer_painter(egui::LayerId::background()), rect, &shown));
                    let shapes = ctx.tessellate(output.shapes, output.pixels_per_point);
                    // SAFETY: the same private context and its target are current on this worker.
                    unsafe {
                        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(target));
                        painter.clear(SIZE.map(|i| i as u32), [0., 0., 0., 1.]);
                        painter.paint_and_update_textures(SIZE.map(|i| i as u32), output.pixels_per_point, &shapes, &output.textures_delta);
                        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(target));
                        gl.read_pixels(0, 0, SIZE[0], SIZE[1], glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelPackData::Slice(&mut rgba));
                        if gl.get_error() != glow::NO_ERROR || styles::world::video_failed() {
                            return Err("The graphics card couldn't render the song.".into());
                        }
                    }
                    send(&rgba)?;
                }
                Ok(())
            })();
            styles::world::release_gl(&gl);
            painter.destroy();
            result
        })
    }
}

/// Both objects live until this run's private GL context is closed.
fn framebuffer(gl: &glow::Context) -> Result<glow::Framebuffer, String> {
    unsafe {
        let frame = gl.create_framebuffer()?;
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(frame));
        let pixels = gl.create_renderbuffer()?;
        gl.bind_renderbuffer(glow::RENDERBUFFER, Some(pixels));
        gl.renderbuffer_storage(glow::RENDERBUFFER, glow::RGBA8, SIZE[0], SIZE[1]);
        gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::RENDERBUFFER, Some(pixels));
        if gl.check_framebuffer_status(glow::FRAMEBUFFER) != glow::FRAMEBUFFER_COMPLETE {
            return Err("I couldn't allocate the video frame.".into());
        }
        Ok(frame)
    }
}

/// The reactor and equaliser get the isolated song's beats and bands even
/// when the player is paused, has moved on, or is no longer open.
struct Meters {
    bands: [f32; pc_audio::BANDS],
    top: f32,
    filters: [f32; 4],
    averages: (f32, f32),
    beats: (f32, f32),
    samples: [f32; pc_audio::FFT],
}

impl Default for Meters {
    fn default() -> Self {
        Self { bands: [0.; pc_audio::BANDS], top: 0., filters: [0.; 4], averages: (0., 0.), beats: (0., 0.), samples: [0.; pc_audio::FFT] }
    }
}

impl Meters {
    fn advance(&mut self, file: &mut impl Read) -> Result<(), String> {
        const N: usize = (RATE / FPS) as usize;
        let mut bytes = [0; N * 4];
        if let Err(e) = file.read_exact(&mut bytes) {
            if e.kind() != std::io::ErrorKind::UnexpectedEof {
                return Err("I couldn't read the song.".into());
            }
        }
        self.samples.rotate_left(N);
        let chunk = &mut self.samples[pc_audio::FFT - N..];
        for (sample, b) in chunk.iter_mut().zip(bytes.chunks_exact(4)) {
            *sample = (i16::from_le_bytes([b[0], b[1]]) as f32 + i16::from_le_bytes([b[2], b[3]]) as f32) / 65536.0;
        }
        pc_audio::beat_in(chunk, RATE as f32, &mut self.filters, &mut self.averages, &mut self.beats);
        let dt = 1.0 / FPS as f32;
        let levels = pc_audio::scaled(pc_audio::spectrum(&self.samples, RATE as f32), &mut self.top, dt);
        pc_audio::settle(&mut self.bands, &levels, dt);
        Ok(())
    }
}
