//! The party lyrics on Sir's TV: drawn for it alone, as large as it is and sixty times a second, with the song's sound, as
//! the film his page plays there two seconds behind (`tv_show`). Their window on this PC has no part in it. The sound
//! tells the time, and each picture is drawn for its own moment, however late a game lets it be drawn: so they move
//! evenly there.

use super::{paint, stage, styles, Motion, Style};
use crate::crash_guard::lock;
use crate::holo;
use crate::mc_render::{Fbo, Program};
use crate::music_lyrics::Timed;
use crate::party_lyrics;
use crate::screen_recorder as recorder;
use eframe::egui::{self, vec2, Pos2, Rect};
use eframe::egui_glow;
use eframe::glow::{self, HasContext};
use std::io::Write;
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::{ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, sync_channel, Receiver, Sender, SyncSender};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tokio::runtime::Handle;

const SIZE: [i32; 2] = recorder::TV;
/// Pictures a second.
const RATE: f64 = 60.0;
/// A picture as the encoder takes it: its light, a byte for each pixel, and below it the colour, two for every four.
const PACKED: [i32; 2] = [SIZE[0], SIZE[1] * 3 / 2];

const NVIDIAS: &str = "-c:v h264_nvenc -preset p5 -tune hq -rc vbr -cq 20 -b:v 0 -maxrate 24M -bufsize 24M -spatial-aq 1 -bf 0";
const PROCESSORS: &str = "-c:v libx264 -preset veryfast -crf 20 -maxrate 24M -bufsize 24M -bf 0";
/// What makes a film of them: the graphics card's own encoder before the processor.
#[cfg(windows)]
const ENCODERS: [&str; 4] = [NVIDIAS, "-c:v h264_amf -quality quality -rc cqp -qp_i 19 -qp_p 21", "-c:v h264_qsv -global_quality 20 -bf 0", PROCESSORS];
#[cfg(not(windows))]
const ENCODERS: [&str; 3] = [NVIDIAS, "-vaapi_device /dev/dri/renderD128 -vf hwupload -c:v h264_vaapi -qp 20 -bf 0", PROCESSORS];

/// The first of them that works here.
fn encoder(ffmpeg: &Path) -> &'static str {
    let works = |encoder: &&str| {
        let mut trial = Command::new(ffmpeg);
        trial.args(["-loglevel", "quiet", "-f", "lavfi", "-i", "color=s=1920x1080:r=60:d=0.05,format=nv12"]).args(encoder.split(' ')).args(["-f", "null", "-"]);
        crate::shell::hide_console_std(trial.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()));
        trial.status().is_ok_and(|done| done.success())
    };
    ENCODERS.into_iter().find(works).unwrap_or(PROCESSORS)
}

/// What ffmpeg is told: the pictures come down its pipe, the `sound` through a door of its own.
fn told(sound: &str, port: u16, encoder: &str) -> Vec<String> {
    const AT_ONCE: &str = "-probesize 32 -analyzeduration 0 -fpsprobesize 0";
    let [w, h] = SIZE;
    let pictures = format!("-f rawvideo -pix_fmt nv12 -video_size {w}x{h} -framerate {RATE} -i pipe:0");
    let colours = "-colorspace bt709 -color_primaries bt709 -color_trc bt709 -color_range tv";
    let line = format!("-hide_banner -loglevel error {AT_ONCE} {pictures} {AT_ONCE} {sound} -i tcp://127.0.0.1:{port} -map 0:v -map 1:a {encoder} -g 120 {colours} -c:a aac -b:a 256k {}", recorder::LIVE);
    line.split(' ').map(str::to_string).collect()
}

/// What is heard with them, as it plays.
struct Sound {
    /// How ffmpeg is told of it, and how many bytes of it are a second.
    form: String,
    second: usize,
    /// The next piece of it (none: it broke off).
    next: Box<dyn FnMut() -> Option<Vec<u8>> + Send>,
    /// Asked for once a second. (What listens ends with it.)
    follow: Box<dyn FnMut()>,
}

#[cfg(target_os = "linux")]
fn heard() -> Result<Sound, String> {
    use std::io::Read;
    let (mut ear, mut sound) = crate::pipewire_graph::Ear::open().ok_or("PipeWire's recorder did not start")?;
    let next = move || {
        let mut piece = vec![0; 3840];
        let n = sound.read(&mut piece).ok().filter(|n| *n > 0)?;
        piece.truncate(n);
        Some(piece)
    };
    Ok(Sound { form: "-f s16le -ar 48000 -ac 2".into(), second: 192_000, next: Box::new(next), follow: Box::new(move || ear.follow(crate::media::mpris::player)) })
}

#[cfg(windows)]
fn heard() -> Result<Sound, String> {
    let (open, _, rate, sound) = crate::pc_audio::open(&crate::pc_audio::Source::Default).ok_or("nothing to hear this PC with")?;
    let next = move || {
        std::thread::sleep(Duration::from_millis(20));
        Some(sound.try_iter().flatten().flat_map(f32::to_le_bytes).collect())
    };
    Ok(Sound { form: format!("-f f32le -ar {rate} -ac 1"), second: rate * 4, next: Box::new(next), follow: Box::new(move || _ = &open) })
}

/// The film's time (s): that of its sound, which comes in pieces, made even.
struct Clock {
    began: Instant,
    off: f64,
}

impl Clock {
    fn at(&self, now: Instant) -> f64 {
        now.saturating_duration_since(self.began).as_secs_f64() + self.off
    }

    /// By `now` as much sound has come, `piece` of it just then: within some ten seconds it goes as that does.
    fn hear(&mut self, now: Instant, sound: f64, piece: f64) {
        self.off += (sound - self.at(now)) * (piece / 10.0).min(1.0);
    }
}

/// How many sixtieths of a second a picture stands for that is so `late` (s): itself alone, where the next ones catch up
/// unseen, and evenly more where this PC doesn't come after. Six while the song stands still.
fn stands_for(late: f64, paused: bool) -> u64 {
    let few = if late > 2.0 { (late * RATE) as u64 } else { 1 + (late * 8.0) as u64 };
    if paused { few.max(6) } else { few }
}

/// Films them to the page at the other end of `to`, until `stop`, until Sir ends them (why) or until nobody takes it any more.
pub(crate) fn film(to: &TcpStream, stop: &AtomicBool) -> Result<Option<String>, String> {
    let (app, rt) = super::SHOWN_BY.get().ok_or("his board has not drawn yet")?;
    party_lyrics::to_tv();
    let song = || {
        crate::pc_audio::want(crate::pc_audio::Use::Spectrum, true);
        crate::music_lyrics::want(true, true, rt);
        crate::lyric_ear::show(app, rt);
        crate::music_lyrics::timed()
    };
    filmed(rt, &song, &|| Style::now(app.config()), heard, &party_lyrics::still_on_tv, to, stop)
}

type Song<'a> = &'a (dyn Fn() -> Option<Timed> + Sync);

fn filmed(rt: &Handle, song: Song, style: &(dyn Fn() -> Style + Sync), sound: impl FnOnce() -> Result<Sound, String>, goes_on: &dyn Fn() -> bool, to: &TcpStream, stop: &AtomicBool) -> Result<Option<String>, String> {
    let ffmpeg = crate::features::find_tool("ffmpeg").ok_or("ffmpeg is missing")?;
    let door = TcpListener::bind("127.0.0.1:0").and_then(|door| door.set_nonblocking(true).map(|()| door)).map_err(|e| e.to_string())?;
    let port = door.local_addr().map_err(|e| e.to_string())?.port();
    let encoder = encoder(&ffmpeg);
    // (Listened to only now: what came before the film would make its sound late.)
    let Sound { form, second, next, mut follow } = sound()?;
    let log = std::env::temp_dir().join("jai-live.log");
    let errors = std::fs::File::create(&log).map_or_else(|_| Stdio::null(), Stdio::from);
    let (mut writer, gone) = recorder::sent(Command::new(&ffmpeg).args(told(&form, port, encoder)).stdin(Stdio::piped()).stderr(errors), Some(to))?;
    let pipe = writer.stdin.take().ok_or("no pipe")?;
    tracing::info!("[TV] The party lyrics are drawn for it ({})", encoder.split(' ').find(|word| word.contains("264")).unwrap_or(""));
    let (clock, over) = (&Mutex::new(None), &AtomicBool::new(false));
    std::thread::scope(|threads| {
        let (pictures, drawn) = sync_channel(2);
        let (used, empty) = channel();
        threads.spawn(|| write(pipe, drawn, used));
        threads.spawn(move || {
            listen(next, second, door, clock, over);
            over.store(true, Ordering::Release);
        });
        let drawing = threads.spawn(move || {
            let end = draw(rt, song, style, clock, over, &pictures, &empty);
            over.store(true, Ordering::Release);
            end
        });
        let mut followed: Option<Instant> = None;
        let end = loop {
            if followed.is_none_or(|at| at.elapsed() > Duration::from_secs(1)) {
                follow();
                followed = Some(Instant::now());
            }
            std::thread::sleep(Duration::from_millis(100));
            if stop.load(Ordering::Acquire) || gone.load(Ordering::Acquire) {
                break Ok(None);
            }
            if !goes_on() {
                break Ok(Some("They are off".to_string()));
            }
            if over.load(Ordering::Acquire) || !matches!(writer.try_wait(), Ok(None)) {
                break Err(recorder::fault(&log));
            }
        };
        over.store(true, Ordering::Release);
        // (Whoever still reads or writes is let go by the other side's end.)
        drop(follow);
        recorder::finish(&mut writer, Duration::ZERO);
        match (end, drawing.join()) {
            (Err(_), Ok(Err(why))) => Err(why),
            (Err(_), Err(_)) => Err("their drawing stopped".to_string()),
            (end, _) => end,
        }
    })
}

/// Hands the pictures on, each for as long as it stands.
fn write(mut pipe: ChildStdin, pictures: Receiver<(Vec<u8>, u64)>, used: Sender<Vec<u8>>) {
    #[cfg(target_os = "linux")]
    {
        use std::os::fd::AsRawFd;
        // SAFETY: the pipe's own descriptor and a size. (Fuller, it wakes both sides more seldom.)
        unsafe { libc::fcntl(pipe.as_raw_fd(), libc::F_SETPIPE_SZ, 1 << 20) };
    }
    for (picture, stands) in pictures {
        if (0..stands).any(|_| pipe.write_all(&picture).is_err()) {
            return;
        }
        let _ = used.send(picture);
    }
}

/// Hands the sound on, and sets the film's clock by it.
fn listen(mut next: impl FnMut() -> Option<Vec<u8>>, second: usize, door: TcpListener, clock: &Mutex<Option<Clock>>, over: &AtomicBool) {
    let (mut line, mut waiting, mut sound) = (None::<TcpStream>, Vec::new(), 0);
    while !over.load(Ordering::Acquire) {
        let Some(piece) = next() else { return };
        let seconds = |bytes: usize| bytes as f64 / second as f64;
        {
            let (now, mut clock) = (Instant::now(), lock(clock));
            let clock = clock.get_or_insert(Clock { began: now, off: 0.0 });
            let missing = clock.at(now) - seconds(sound + piece.len());
            // (Windows hands over nothing while nothing plays. A sample is four bytes, or both sides' two.)
            if missing > 0.25 {
                let silence = ((missing - 0.1) * second as f64) as usize / 4 * 4;
                waiting.resize(waiting.len() + silence, 0);
                sound += silence;
            } else {
                clock.hear(now, seconds(sound + piece.len()), seconds(piece.len()));
            }
        }
        sound += piece.len();
        waiting.extend(piece);
        if line.is_none() {
            line = door.accept().ok().map(|(line, _)| line).filter(|line| line.set_nonblocking(false).is_ok());
        }
        if let Some(line) = &mut line {
            if line.write_all(&waiting).is_err() {
                return;
            }
            waiting.clear();
        }
    }
}

/// Draws them, picture after picture, until it is `over` or nobody takes them.
fn draw(rt: &Handle, song: Song, style: &dyn Fn() -> Style, clock: &Mutex<Option<Clock>>, over: &AtomicBool, pictures: &SyncSender<(Vec<u8>, u64)>, empty: &Receiver<Vec<u8>>) -> Result<(), String> {
    crate::party_gl::render(|gl| {
        let ctx = egui::Context::default();
        holo::install_fonts(&ctx);
        let mut painter = egui_glow::Painter::new(gl.clone(), "", None, true).map_err(|_| "I couldn't open the lyrics renderer.")?;
        let (rect, size) = (Rect::from_min_size(Pos2::ZERO, vec2(SIZE[0] as f32, SIZE[1] as f32)), SIZE.map(|side| side as u32));
        let result = (|| {
            // SAFETY: this thread's own context, current here until it is closed.
            let mut card = unsafe { Card::new(&gl)? };
            let (mut motion, began, mut told) = (Motion::default(), Instant::now(), 0);
            while !over.load(Ordering::Acquire) {
                let Some(now) = lock(clock).as_ref().map(|clock| clock.at(Instant::now())) else {
                    std::thread::sleep(Duration::from_millis(5));
                    continue;
                };
                let due = told as f64 / RATE;
                if due > now {
                    std::thread::sleep(Duration::from_secs_f64((due - now).min(0.1)));
                    continue;
                }
                let (style, mut paused) = (style(), false);
                let input = egui::RawInput { screen_rect: Some(rect), time: Some(due), predicted_dt: 1.0 / RATE as f32, ..Default::default() };
                let output = ctx.run(input, |ctx| {
                    let when = |paused| (began + Duration::from_secs_f64(due), if paused { 0.0 } else { (due - now) as f32 });
                    paused = stage(ctx, rt, &style, song(), &mut motion, when, |shown| paint(&ctx.layer_painter(egui::LayerId::background()), rect, shown));
                });
                let shapes = ctx.tessellate(output.shapes, output.pixels_per_point);
                let stands = stands_for(now - due, paused);
                // SAFETY: as above.
                let back = unsafe {
                    card.picture.bind(&gl);
                    painter.clear(size, [0., 0., 0., 1.]);
                    painter.paint_and_update_textures(size, output.pixels_per_point, &shapes, &output.textures_delta);
                    card.pack(&gl, stands, || empty.try_recv().unwrap_or_else(|_| vec![0; (PACKED[0] * PACKED[1]) as usize]))
                };
                if told < 10 && unsafe { gl.get_error() } != glow::NO_ERROR {
                    return Err("The graphics card couldn't draw the party lyrics.".to_string());
                }
                told += stands;
                if back.is_some_and(|picture| pictures.send(picture).is_err()) {
                    break;
                }
            }
            Ok(())
        })();
        styles::world::release_gl(&gl);
        painter.destroy();
        result
    })
}

const CORNERS: &str = "void main() { gl_Position = vec4(vec2(gl_VertexID & 1, gl_VertexID >> 1) * 4.0 - 1.0, 0.0, 1.0); }";
/// The picture from its top row down, in the colours of a TV (BT.709, 16 to 235).
const PACKS: &str = "
uniform sampler2D seen;
out vec4 part;
vec3 at(int x, int y) { return texelFetch(seen, ivec2(x, textureSize(seen, 0).y - 1 - y), 0).rgb; }
float light(vec3 c) { return dot(c, vec3(0.2126, 0.7152, 0.0722)); }
void main() {
    ivec2 p = ivec2(gl_FragCoord.xy);
    int below = p.y - textureSize(seen, 0).y;
    if (below < 0) {
        part = vec4((16.0 + 219.0 * light(at(p.x, p.y))) / 255.0);
    } else {
        int x = p.x & ~1, y = 2 * below;
        vec3 c = 0.25 * (at(x, y) + at(x + 1, y) + at(x, y + 1) + at(x + 1, y + 1));
        float off = (p.x & 1) == 0 ? (c.b - light(c)) / 1.8556 : (c.r - light(c)) / 1.5748;
        part = vec4((128.0 + 224.0 * off) / 255.0);
    }
}";

/// What the graphics card holds: the picture, the same packed, and three ways back. One comes two pictures later, so that
/// nobody waits for the card.
struct Card {
    picture: Fbo,
    packed: Fbo,
    packs: Program,
    corners: glow::VertexArray,
    ways: [glow::Buffer; 3],
    /// How long the picture on each of them stands.
    stand: [u64; 3],
    drawn: usize,
}

impl Card {
    /// (All of it goes with the context.)
    unsafe fn new(gl: &glow::Context) -> Result<Self, String> {
        let way = || -> Result<glow::Buffer, String> {
            let way = gl.create_buffer()?;
            gl.bind_buffer(glow::PIXEL_PACK_BUFFER, Some(way));
            gl.buffer_data_size(glow::PIXEL_PACK_BUFFER, PACKED[0] * PACKED[1], glow::STREAM_READ);
            Ok(way)
        };
        let ways = [way()?, way()?, way()?];
        gl.bind_buffer(glow::PIXEL_PACK_BUFFER, None);
        Ok(Self {
            picture: Fbo::new(gl, SIZE, (glow::RGBA8 as i32, glow::RGBA, glow::UNSIGNED_BYTE), false)?,
            packed: Fbo::new(gl, PACKED, (glow::R8 as i32, glow::RED, glow::UNSIGNED_BYTE), false)?,
            packs: Program::new(gl, "#version 330 core\n", CORNERS, PACKS)?,
            corners: gl.create_vertex_array()?,
            ways,
            stand: [0; 3],
            drawn: 0,
        })
    }

    /// Packs the picture and sends it on its way, and takes the one that has come back meanwhile into `room`.
    unsafe fn pack(&mut self, gl: &glow::Context, stands: u64, room: impl FnOnce() -> Vec<u8>) -> Option<(Vec<u8>, u64)> {
        self.packed.bind(gl);
        for off in [glow::BLEND, glow::SCISSOR_TEST, glow::DEPTH_TEST, glow::CULL_FACE, glow::FRAMEBUFFER_SRGB] {
            gl.disable(off);
        }
        gl.use_program(Some(self.packs.id));
        gl.active_texture(glow::TEXTURE0);
        gl.bind_texture(glow::TEXTURE_2D, Some(self.picture.colour));
        gl.bind_vertex_array(Some(self.corners));
        gl.draw_arrays(glow::TRIANGLES, 0, 3);
        let way = self.drawn % 3;
        gl.bind_buffer(glow::PIXEL_PACK_BUFFER, Some(self.ways[way]));
        gl.read_pixels(0, 0, PACKED[0], PACKED[1], glow::RED, glow::UNSIGNED_BYTE, glow::PixelPackData::BufferOffset(0));
        gl.flush();
        self.stand[way] = stands;
        self.drawn += 1;
        let back = self.drawn % 3;
        let picture = (self.drawn >= 3).then(|| {
            let mut bytes = room();
            gl.bind_buffer(glow::PIXEL_PACK_BUFFER, Some(self.ways[back]));
            gl.get_buffer_sub_data(glow::PIXEL_PACK_BUFFER, 0, &mut bytes);
            (bytes, self.stand[back])
        });
        gl.bind_buffer(glow::PIXEL_PACK_BUFFER, None);
        picture
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_films_clock_goes_as_its_sound_does() {
        let began = Instant::now();
        let mut clock = Clock { began, off: 0.0 };
        // The sound card is a little quick (0.2 ms a second) and its pieces come unevenly.
        let mut last = 0.0;
        for i in 1..=6000u32 {
            let sound = f64::from(i) * 0.02;
            let now = began + Duration::from_secs_f64(sound / 1.0002 + if i % 2 == 0 { 0.009 } else { 0.0 });
            clock.hear(now, sound, 0.02);
            let at = clock.at(began + Duration::from_secs_f64(sound));
            assert!(i < 2 || (at - last - 0.02).abs() < 0.0002, "a jump at {i}: {last} to {at}");
            last = at;
        }
        assert!((last - 120.0).abs() < 0.03, "{last}");
    }

    #[test]
    fn a_late_picture_is_caught_up_and_a_slow_pc_skips_evenly() {
        assert_eq!([0.0, 0.05, 0.12].map(|late| stands_for(late, false)), [1; 3]);
        assert_eq!([0.13, 0.3, 0.9].map(|late| stands_for(late, false)), [2, 3, 8]);
        assert_eq!((stands_for(0.0, true), stands_for(3.0, false)), (6, 180));
        // One that takes 40 ms a picture settles at every third, and never falls further behind.
        let (mut now, mut told) = (0.0, 0);
        let stood: Vec<u64> = (0..200).map(|_| { let n = stands_for((now - told as f64 / RATE).max(0.0), false); told += n; now += 0.04; n }).collect();
        assert!((now - told as f64 / RATE).abs() < 0.4 && stood[100..].iter().all(|n| (2..=3).contains(n)), "{stood:?}");
    }

    #[test]
    fn the_film_is_as_large_as_the_tv_with_sixty_pictures_a_second() {
        let line = told("-f s16le -ar 48000 -ac 2", 4711, PROCESSORS).join(" ");
        for part in ["-video_size 1920x1080 -framerate 60 -i pipe:0", "-ac 2 -i tcp://127.0.0.1:4711 -map 0:v -map 1:a", "libx264", "-g 120", "frag_keyframe"] {
            assert!(line.contains(part), "{part}: {line}");
        }
    }

    /// Films a made-up song for some seconds into `JAI_TV_FILM`, with a tick at every second and none of this PC's sound.
    #[test]
    #[ignore]
    fn a_film_for_the_tv_is_made() {
        use crate::lyric_source::{Line, Lyrics};
        let file = std::env::var("JAI_TV_FILM").expect("JAI_TV_FILM");
        let seconds: u64 = std::env::var("JAI_TV_SECONDS").ok().and_then(|s| s.parse().ok()).unwrap_or(10);
        let line = |i: usize| ["We light the city up tonight", "Every word in a colour of its own", "And the bass shakes the whole room down", "Hey"][i % 4];
        let words = (0..400).map(|i| Line { at: 0.5 + 2.5 * i as f32, text: line(i).to_string(), words: Vec::new() }).collect();
        let lyrics = std::sync::Arc::new(Lyrics { lines: words, source: "a test".into(), placed: true });
        let began = Instant::now();
        let song = || Some(Timed { app: "test".into(), title: "A Song of His Own".into(), artist: "Max Mustermann".into(), position: began.elapsed().as_secs_f32(), running: true, lyrics: Some(lyrics.clone()), searched: true });
        let style = || Style { style: std::env::var("JAI_TV_STYLE").unwrap_or_default(), colours: "neon".into(), acts: true, players: Default::default() };
        let mut told = 0usize;
        let next = move || {
            std::thread::sleep(Duration::from_millis(20));
            let due = (began.elapsed().as_secs_f64() * 48_000.0) as usize;
            let piece = (told..due).flat_map(|n| { let v = if n % 48_000 < 480 { ((n as f32 * 0.13).sin() * 8000.0) as i16 } else { 0 }; [v.to_le_bytes(), v.to_le_bytes()].concat() }).collect();
            told = due;
            Some(piece)
        };
        let sound = Sound { form: "-f s16le -ar 48000 -ac 2".into(), second: 192_000, next: Box::new(next), follow: Box::new(|| ()) };
        let door = TcpListener::bind("127.0.0.1:0").unwrap();
        let to = TcpStream::connect(door.local_addr().unwrap()).unwrap();
        let taken = std::thread::spawn(move || std::io::copy(&mut door.accept().unwrap().0, &mut std::fs::File::create(file).unwrap()).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let until = move || began.elapsed().as_secs() < seconds;
        let end = filmed(rt.handle(), &song, &style, || Ok(sound), &until, &to, &AtomicBool::new(false));
        drop(to);
        println!("{end:?}, {} bytes", taken.join().unwrap());
        assert!(end.is_ok());
    }
}
