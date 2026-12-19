//! The world of blocks (`Kind::World`): the song's film in the game's own blocks (`mc_film`), drawn
//! by the graphics card (`mc_render`) under whatever else the party draws. The game's pictures come
//! from a Minecraft installed on this PC (`mc_assets::ensure` copies them into `minecraft/`); the
//! players wear the skins of the names in the settings (`party_hero`, `party_fairy`), fetched from
//! Mojang once and kept there, or the game's own Steve and Alex. Without the game, or on a card that
//! cannot draw it, the line is shown in another style.

use super::*;
use crate::mc_assets::{self, Pack};
use eframe::{egui, egui_glow, glow};
use crate::mc_film::{Film, Song};
use crate::mc_render::{Frame, Mesh, Renderer, Target};
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// The game's pictures with the players' skins (and whether each has slim arms), for the names
/// they were loaded for; `None` inside where this PC has no game.
type Loaded = ([String; 2], Option<(Arc<Pack>, [bool; 2])>);

static PACK: Mutex<Option<Loaded>> = Mutex::new(None);
static LOADING: AtomicBool = AtomicBool::new(false);
static PLAYERS: Mutex<[String; 2]> = Mutex::new([String::new(), String::new()]);
/// The film of the song on, by its words' fingerprint.
static FILM: Mutex<Option<(u64, Arc<Film>)>> = Mutex::new(None);
static RENDERER: Mutex<Option<Renderer>> = Mutex::new(None);
/// Whether the card draws the world: 0 not tried yet, 1 it does, 2 it cannot.
static CARD: AtomicU8 = AtomicU8::new(0);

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
    if CARD.load(Ordering::Acquire) == 2 {
        return false;
    }
    let Some((pack, slim)) = pack() else { return false };
    let film = film_of(cx.score, cx.title, pack, slim);
    let rect = Rect::from_center_size(cx.mid, cx.half * 2.0 * cx.u);
    let Some(frame) = film.frame(cx.t, cx.kick) else { return false };
    let (frame, kit) = (Mutex::new(Some(frame)), film.kit.clone());
    let cb = egui_glow::CallbackFn::new(move |info, painter| {
        if let Some(f) = frame.lock().unwrap_or_else(PoisonError::into_inner).take() {
            paint(painter.gl(), &info, &f, &kit.meshes());
        }
    });
    cx.out.under.push(egui::Shape::Callback(egui::PaintCallback { rect, callback: Arc::new(cb) }));
    CARD.load(Ordering::Acquire) == 1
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
        kept => {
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
            // (While other names load, the players keep the skins they wore.)
            kept.and_then(|(_, loaded)| loaded)
        }
    }
}

/// Copies the game's pictures out of its jar (once per jar) and stacks them with the skins.
fn load(names: &[String; 2]) -> Option<(Arc<Pack>, [bool; 2])> {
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
        let fetched = || (!quiet).then(|| mc_assets::fetch_skin(dir, name).map_err(|e| tracing::warn!("[party] No skin for {name}: {e}")).ok()).flatten();
        let named = (!name.is_empty()).then(|| mc_assets::skin(dir, name).or_else(fetched)).flatten();
        named.or_else(|| mc_assets::texture(dir, own).and_then(|(i, _)| mc_assets::skin_of(i, None)))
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
fn film_of(score: &Score, title: &str, pack: Arc<Pack>, slim: [bool; 2]) -> Arc<Film> {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (title, score.words.len(), score.phrases.len(), Arc::as_ptr(&pack) as usize).hash(&mut h);
    score.words.iter().for_each(|w| (&w.text, w.from.to_bits()).hash(&mut h));
    score.phrases.iter().for_each(|p| (p.line, p.place.map(|p| p as u8)).hash(&mut h));
    let key = h.finish();
    let mut kept = FILM.lock().unwrap_or_else(PoisonError::into_inner);
    match kept.as_ref().filter(|(k, _)| *k == key) {
        Some((_, film)) => film.clone(),
        None => {
            let film = Arc::new(Film::new(pack, slim, Song::of(score, title), false, kept.as_ref().map(|(_, was)| was.as_ref())));
            *kept = Some((key, film.clone()));
            film
        }
    }
}

/// Draws `f` where egui's callback says, on the card, taking up one more of the film's `worlds`
/// ahead of their lines; a card that cannot is told once.
fn paint(gl: &glow::Context, info: &egui::PaintCallbackInfo, f: &Frame, worlds: &[Arc<Mesh>]) {
    let drawn = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe { draw(gl, info, f, worlds) }));
    if drawn.is_err() {
        tracing::warn!("[party] Block World's renderer failed; the party shows its lines otherwise.");
        CARD.store(2, Ordering::Release);
        if let Some(r) = RENDERER.lock().unwrap_or_else(PoisonError::into_inner).take() {
            unsafe { r.destroy(gl) };
        }
    }
}

/// # Safety
/// `gl` is current (egui's callback).
unsafe fn draw(gl: &glow::Context, info: &egui::PaintCallbackInfo, f: &Frame, worlds: &[Arc<Mesh>]) {
    use glow::HasContext;
    let mut slot = RENDERER.lock().unwrap_or_else(PoisonError::into_inner);
    if slot.is_none() {
        match Renderer::new(gl) {
            Ok(r) => *slot = Some(r),
            Err(e) => {
                tracing::warn!("[party] This graphics card cannot draw Block World: {e}");
                CARD.store(2, Ordering::Release);
                return;
            }
        }
    }
    let Some(r) = slot.as_mut() else { return };
    let (vp, clip) = (info.viewport_in_pixels(), info.clip_rect_in_pixels());
    let fbo = gl.get_parameter_framebuffer(glow::FRAMEBUFFER_BINDING);
    let target = Target {
        fbo,
        viewport: [vp.left_px, vp.from_bottom_px, vp.width_px, vp.height_px],
        scissor: Some([clip.left_px, clip.from_bottom_px, clip.width_px, clip.height_px]),
    };
    let was = r.quality();
    match r.warm(gl, worlds, 1).and_then(|()| r.draw(gl, f, target)) {
        Ok(()) => CARD.store(1, Ordering::Release),
        Err(e) => {
            tracing::warn!("[party] This graphics card cannot draw Block World: {e}");
            CARD.store(2, Ordering::Release);
        }
    }
    if r.quality() != was {
        tracing::debug!("[party] Block World now draws at tier {} and {:.0} % of the pixels", r.quality().0, r.quality().1 * 100.0);
    }
    // (egui draws on into its own picture, whichever of ours a failed pass left bound.)
    gl.bind_framebuffer(glow::FRAMEBUFFER, fbo);
    crate::gpu3d::restore(gl, gl.version().is_embedded);
}

/// Once the party has closed: the film goes, and the card's memory on the next frame.
pub(crate) fn release(ctx: &egui::Context) {
    if FILM.lock().unwrap_or_else(PoisonError::into_inner).take().is_none() {
        return;
    }
    let cb = egui_glow::CallbackFn::new(|_, painter| {
        if let Some(r) = RENDERER.lock().unwrap_or_else(PoisonError::into_inner).take() {
            unsafe { r.destroy(painter.gl()) };
        }
    });
    ctx.layer_painter(egui::LayerId::background()).add(egui::PaintCallback { rect: Rect::from_min_size(Pos2::ZERO, vec2(1.0, 1.0)), callback: Arc::new(cb) });
    ctx.request_repaint();
}
