//! The world of blocks (`Kind::World`): the song's film in the game's own blocks (`fairy`), drawn
//! by the graphics card (`mc_render`) under whatever else the party draws. The game's pictures come
//! from a Minecraft installed on this PC (`mc_assets::ensure` copies them into `minecraft/`); the
//! players wear the skins of the names in the settings (`party_hero`, `party_fairy`), fetched from
//! Mojang once and kept there, or the game's own Steve and Alex. Without the game, or on a card that
//! cannot draw it, the line is shown in another style.

use super::*;
use crate::mc_assets::{self, Pack};
use eframe::egui;
use egui_glow::glow;
use crate::fairy::{Film, Song};
use crate::mc_render::{Frame, Renderer, Target};
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// The game's pictures with the players' skins (and whether each has slim arms), for the names
/// they were loaded for; `None` inside where this PC has no game.
type Loaded = ([String; 2], Option<(Arc<Pack>, [bool; 2])>);

static PACK: Mutex<Option<Loaded>> = Mutex::new(None);
static LOADING: AtomicBool = AtomicBool::new(false);
static PLAYERS: Mutex<[String; 2]> = Mutex::new([String::new(), String::new()]);
/// The film of the song on, by its words' fingerprint.
static FILM: Mutex<Option<(u64, Arc<Film>)>> = Mutex::new(None);
/// GL handles stay on the thread that owns the context. A movie can render
/// in the background while a different song is on screen.
#[derive(Default)]
struct Output {
    renderer: Option<Renderer>,
    file: Option<Arc<Film>>,
    failed: bool,
}

thread_local! { static OUTPUT: RefCell<Output> = RefCell::new(Output::default()); }

#[cfg(any(windows, target_os = "linux"))]
pub(crate) fn for_video(gl: &glow::Context, score: &Score, players: &[String; 2], cancel: &AtomicBool) -> Result<(), String> {
    if !score.film && !score.phrases.iter().any(|p| p.kind == Kind::World) { return Ok(()); }
    let Some((pack, slim)) = load(players) else {
        OUTPUT.with_borrow_mut(|out| out.failed = true);
        return if score.film { Err("I need the Minecraft textures and the configured skins for this show.".into()) } else { Ok(()) };
    };
    let film = Arc::new(Film::new(pack, slim, Song::of(score)));
    film.prepare(0.0, || !cancel.load(Ordering::Acquire));
    if cancel.load(Ordering::Acquire) { return Err("Export cancelled.".into()); }
    // SAFETY: this is the private context current on the worker.
    let mut renderer = unsafe { Renderer::new(gl)? };
    unsafe { renderer.warm(gl, &film.meshes(), usize::MAX)?; }
    OUTPUT.with_borrow_mut(|out| *out = Output { renderer: Some(renderer), file: Some(film), failed: false });
    Ok(())
}

#[cfg(any(windows, target_os = "linux"))]
pub(crate) fn video_failed() -> bool {
    OUTPUT.with_borrow(|out| out.failed && out.file.is_some()) || super::iron::reactor::STAGE.failed() || super::rhapsody::STAGE.failed()
}

/// A sung line of the world.
pub(super) fn line(cx: &mut Cx, phrase: usize) {
    if !film(cx) {
        lines::glide(cx, phrase);
    }
}

/// Before the first line, between lines and after the last: the film goes on (its opening, the
/// line before held, the end going down to black).
pub(super) fn between(cx: &mut Cx, s: &Scene) {
    let end = cx.score.phrases.last().map_or(0.0, |p| p.until);
    if film(cx) {
        return;
    }
    if cx.t < end + 1.0 {
        breaks::card(cx, s);
    } else {
        // (Without the card the show ends as its film does: the screen goes down to black.)
        let r = Rect::from_center_size(cx.mid, cx.half * 2.4 * cx.u);
        cx.out.fill(&[r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()], holo::a(egui::Color32::BLACK, smooth((cx.t - end - 1.0) / 2.0)));
    }
}

/// The names whose skins the hero and the fairy wear (the settings', each frame the party shows).
pub(crate) fn wear(hero: &str, fairy: &str) {
    let mut names = PLAYERS.lock().unwrap_or_else(PoisonError::into_inner);
    if names[0] != hero || names[1] != fairy {
        *names = [hero.to_string(), fairy.to_string()];
    }
}

/// Lays the film's moment under the party; false while it cannot be seen yet (the game's pictures
/// are loading or missing, or the card has not drawn it once), so the line shows otherwise too.
fn film(cx: &mut Cx) -> bool {
    let (failed, warm, file) = OUTPUT.with_borrow(|out| (out.failed, out.renderer.is_some(), out.file.clone()));
    if failed { return false; }
    let film = file.or_else(|| pack().map(|(pack, slim)| film_of(cx.score, cx.title, pack, slim, cx.t)));
    let frame = film.as_ref().and_then(|f| f.frame(cx.t));
    let ready = frame.is_some();
    // Compile while the worker is still opening the atlas and building sets.
    if !ready && warm { return false; }
    let rect = Rect::from_center_size(cx.mid, cx.half * 2.0 * cx.u);
    let frame = Mutex::new(frame);
    let cb = egui_glow::CallbackFn::new(move |info, painter| {
        let frame = frame.lock().unwrap_or_else(PoisonError::into_inner).take();
        paint(painter.gl(), &info, frame.as_ref(), film.as_deref());
    });
    cx.out.under.push(egui::Shape::Callback(egui::PaintCallback { rect, callback: Arc::new(cb) }));
    ready && warm
}

/// The game's pictures for the players' names, begun loading on a thread of their own the first
/// time (and when the names change); None until they are there.
fn pack() -> Option<(Arc<Pack>, [bool; 2])> {
    if cfg!(test) {
        return None;
    }
    let names = PLAYERS.lock().unwrap_or_else(PoisonError::into_inner).clone();
    let kept = PACK.lock().unwrap_or_else(PoisonError::into_inner).clone();
    match kept {
        Some((was, loaded)) if was == names => loaded,
        _ => {
            if !LOADING.swap(true, Ordering::AcqRel) {
                let work = move || {
                    let loaded = load(&names);
                    *PACK.lock().unwrap_or_else(PoisonError::into_inner) = Some((names, loaded));
                    LOADING.store(false, Ordering::Release);
                };
                if std::thread::Builder::new().name("jai-film-pack".into()).spawn(work).is_err() {
                    LOADING.store(false, Ordering::Release);
                }
            }
            None
        }
    }
}

/// Copies the game's pictures out of its jar (once per jar) and stacks them with the skins.
pub(crate) fn load(names: &[String; 2]) -> Option<(Arc<Pack>, [bool; 2])> {
    static READ: Mutex<()> = Mutex::new(());
    let _guard = READ.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((_, Some(loaded))) = PACK.lock().unwrap_or_else(PoisonError::into_inner).as_ref().filter(|(who, _)| who == names) {
        return Some(loaded.clone());
    }
    let dir = Path::new(mc_assets::DIR);
    // (A scripted session copies nothing out of the game and fetches nothing: it draws with what is here.)
    let quiet = crate::platform::in_test_session();
    match (!quiet).then(|| mc_assets::ensure(dir)) {
        Some(Ok(mc_assets::Source { jar: Some(jar), version })) => tracing::info!("[party] Block World's textures: Minecraft {version} ({})", jar.display()),
        Some(Err(e)) => {
            tracing::warn!("[party] Block World has no blocks: {e}");
            return None;
        }
        _ => {}
    }
    let skin = |name: &str, own: &str| {
        if name.is_empty() {
            return mc_assets::texture(dir, own).and_then(|(i, _)| mc_assets::skin_of(i, None));
        }
        mc_assets::skin(dir, name).or_else(|| {
            if quiet { return None; }
            mc_assets::fetch_skin(dir, name).map_err(|_| tracing::warn!("[party] Can't load a configured player skin. Check the name or supply its PNG locally.")).ok()
        })
    };
    let hero = skin(&names[0], "entity/player/wide/steve")?;
    let fairy = skin(&names[1], "entity/player/slim/alex")?;
    match mc_assets::load_pack(dir, &[("hero", &hero), ("fairy", &fairy)]) {
        Ok(pack) => Some((Arc::new(pack), [hero.slim, fairy.slim])),
        Err(e) => {
            tracing::warn!("[party] Block World has no blocks: {e}");
            None
        }
    }
}

/// The film of `score`, made once for it (its worlds built on a thread of their own).
fn film_of(score: &Score, title: &str, pack: Arc<Pack>, slim: [bool; 2], time: f32) -> Arc<Film> {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (title, score.words.len(), score.phrases.len(), Arc::as_ptr(&pack) as usize).hash(&mut h);
    for w in &score.words {
        w.text.hash(&mut h);
        if !score.film { w.from.to_bits().hash(&mut h); }
    }
    score.film.hash(&mut h);
    let key = h.finish();
    let mut kept = FILM.lock().unwrap_or_else(PoisonError::into_inner);
    match kept.as_ref().filter(|(k, _)| *k == key) {
        Some((_, film)) => film.clone(),
        None => {
            let film = Arc::new(Film::new(pack, slim, Song::of(score)));
            let work = film.clone();
            if let Err(e) = std::thread::Builder::new().name("jai-cinema".into()).spawn(move || {
                work.prepare(time, || Arc::strong_count(&work) > 1);
            }) {
                tracing::warn!("[party] Couldn't prepare Block World: {e}");
            }
            *kept = Some((key, film.clone()));
            film
        }
    }
}

/// The callback always restores the caller's framebuffer, including when
/// allocating the atlas or compiling a shader fails.
pub(super) fn with_target(gl: &glow::Context, info: &egui::PaintCallbackInfo, draw: impl FnOnce(Target) -> Result<(), String>) -> Result<(), String> {
    use glow::HasContext;
    let (vp, clip) = (info.viewport_in_pixels(), info.clip_rect_in_pixels());
    let fbo = unsafe { gl.get_parameter_framebuffer(glow::FRAMEBUFFER_BINDING) };
    let target = Target {
        fbo,
        viewport: [vp.left_px, vp.from_bottom_px, vp.width_px, vp.height_px],
        scissor: Some([clip.left_px, clip.from_bottom_px, clip.width_px, clip.height_px]),
    };
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| draw(target)));
    unsafe {
        gl.bind_framebuffer(glow::FRAMEBUFFER, fbo);
        crate::gpu3d::restore(gl, gl.version().is_embedded);
    }
    result.unwrap_or_else(|_| Err("rendering failed".into()))
}

fn paint(gl: &glow::Context, info: &egui::PaintCallbackInfo, frame: Option<&Frame>, film: Option<&Film>) {
    let result = with_target(gl, info, |target| {
        OUTPUT.with_borrow_mut(|out| unsafe {
            if out.renderer.is_none() {
                out.renderer = Some(Renderer::new(gl)?);
            }
            let (Some(r), Some(frame), Some(film)) = (&mut out.renderer, frame, film) else { return Ok(()) };
            if out.file.is_some() {
                return r.draw_full(gl, frame, target);
            }
            let was = r.quality();
            r.warm(gl, &film.meshes(), 1)?;
            r.draw(gl, frame, target)?;
            if r.quality() != was {
                tracing::debug!("[party] Block World now draws at tier {} and {:.0} % of the pixels", r.quality().0, r.quality().1 * 100.0);
            }
            Ok(())
        })
    });
    if let Err(e) = result {
        tracing::warn!("[party] This graphics card cannot draw Block World: {e}");
        OUTPUT.with_borrow_mut(|out| {
            out.failed = true;
            if let Some(renderer) = out.renderer.take() { unsafe { renderer.destroy(gl) }; }
        });
    }
}

pub(crate) fn release_gl(gl: &glow::Context) {
    if let Some(renderer) = OUTPUT.take().renderer { unsafe { renderer.destroy(gl) }; }
    super::iron::reactor::STAGE.release(gl);
    super::rhapsody::STAGE.release(gl);
}

/// Once the party has closed: the film goes, and the card's memory on the next frame.
pub(crate) fn release(ctx: &egui::Context) {
    // (Those on the TV show the same film.)
    let film = if crate::party_lyrics::on_tv() { None } else { FILM.lock().unwrap_or_else(PoisonError::into_inner).take() };
    if film.is_none() && !super::iron::reactor::STAGE.allocated() && !super::rhapsody::STAGE.allocated() && OUTPUT.with_borrow(|out| out.renderer.is_none()) {
        return;
    }
    let cb = egui_glow::CallbackFn::new(|_, painter| {
        release_gl(painter.gl());
    });
    ctx.layer_painter(egui::LayerId::background()).add(egui::PaintCallback { rect: Rect::from_min_size(Pos2::ZERO, vec2(1.0, 1.0)), callback: Arc::new(cb) });
    ctx.request_repaint();
}
