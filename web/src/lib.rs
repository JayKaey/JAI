//! His core in a browser. The TV's page and the phone's draw it from the very sources the HUD does, so it is the same
//! there to the last line. Nothing of a browser is in here: it hands over the meshes egui makes, and `assets/core.js` gives
//! them to the graphics card. `tools/web.sh` builds it.
#![allow(dead_code)] // (The HUD uses more of these files than a page does.)

extern crate self as eframe;
extern crate self as uuid;
pub use ::egui;

#[path = "../../src/fft.rs"]
mod fft;
#[path = "../../src/holo.rs"]
mod holo;
#[path = "../../src/holo_brain.rs"]
mod holo_brain;
#[path = "../../src/holo_core.rs"]
mod holo_core;
#[path = "../../src/holo_kit.rs"]
mod holo_kit;
#[path = "../../src/holo_mind.rs"]
mod holo_mind;
#[path = "../../src/holo_motion.rs"]
mod holo_motion;
#[path = "../../src/holo_theme.rs"]
mod holo_theme;
#[path = "../../src/holo_voice.rs"]
mod holo_voice;
#[path = "../../src/mind_activity.rs"]
mod mind_activity;

/// What those files ask of the HUD.
mod gui {
    pub fn small_motion() -> bool {
        true
    }
    pub fn smooth_frame(_: &egui::Context) {}
    pub fn refresh() {}
    pub fn board_keyed() -> bool {
        false
    }
}
mod room_camera {
    pub fn takes_hold(_: &egui::Response, _: bool, _: f32) {}
}

/// Chance, from the page's (a browser gives a module none of its own).
pub struct Uuid(u128);
impl Uuid {
    pub fn new_v4() -> Self {
        let n = CHANCE.get().wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(0x1405_7b7e_f767_814f);
        CHANCE.set(n);
        Self(u128::from(n >> 33))
    }
    pub fn as_u128(&self) -> u128 {
        self.0
    }
}

use egui::epaint::{ImageData, Primitive};
use egui::{pos2, vec2, Color32, LayerId, Pos2, RawInput, Rect, TextureId};
use holo_core::{Core, CoreInputs, CoreStyle, Feed, Mood, Pose};
use std::cell::{Cell, RefCell};

struct Stage {
    ctx: egui::Context,
    core: Core,
    theme: holo_theme::Theme,
    inputs: CoreInputs,
    feed: Feed,
    secs: f64,
    /// His voice's last moment, written by the page.
    sound: Vec<f32>,
    meshes: Vec<(u32, egui::Mesh)>,
    /// (Texture, x, y, width, height, 1 a whole new one and 2 a glow's bare map, its pixels.)
    pictures: Vec<(u32, [usize; 4], u32, Vec<Color32>)>,
    table: Vec<u32>,
}

thread_local! {
    static CHANCE: Cell<u64> = const { Cell::new(1) };
    static STAGE: RefCell<Stage> = RefCell::new(Stage::new());
}

fn with<T>(f: impl FnOnce(&mut Stage) -> T) -> T {
    STAGE.with_borrow_mut(f)
}

fn colour(hex: u32) -> [u8; 3] {
    [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8]
}

impl Stage {
    fn new() -> Self {
        let ctx = egui::Context::default();
        holo::install_fonts(&ctx);
        Self { ctx, core: Core::new(Pose::Front), theme: holo_theme::preset(holo_theme::DEFAULT_PRESET).expect("his own theme"), inputs: CoreInputs::default(), feed: Feed::default(), secs: 0.0, sound: Vec::new(), meshes: Vec::new(), pictures: Vec::new(), table: Vec::new() }
    }

    fn step(&mut self, dt: f32, day_secs: f32) {
        self.feed.day_secs = day_secs;
        self.secs += f64::from(dt);
        self.core.follow(self.inputs);
        self.core.step(dt, &self.feed);
    }

    fn frame(&mut self, size: egui::Vec2, ppp: f32, at: Pos2, radius: f32, voice_alone: bool) {
        let screen = Rect::from_min_size(Pos2::ZERO, size);
        let mut input = RawInput { screen_rect: Some(screen), time: Some(self.secs), max_texture_side: Some(4096), ..Default::default() };
        if let Some(root) = input.viewports.get_mut(&egui::ViewportId::ROOT) {
            root.native_pixels_per_point = Some(ppp);
        }
        let (core, theme) = (&self.core, self.theme);
        let out = self.ctx.run(input, |ctx| {
            let _worn = holo_theme::wear(Some(theme));
            let p = ctx.layer_painter(LayerId::background());
            let (look, frame) = (core.look(), core.frame(screen));
            let radius = radius * frame.radius / frame.rest;
            let id = egui::Id::new("core");
            if voice_alone {
                holo_voice::paint(&p, id.with("voice"), at, radius, &look, holo_voice::risen(&look));
            } else {
                holo_core::paint(&p, id, core.style, at, core.drawn_radius(&holo_core::CoreFrame { radius, ..frame }), &look);
            }
        });
        let of = |id: TextureId| if let TextureId::Managed(n) = id { n as u32 } else { u32::MAX };
        #[cfg(target_arch = "wasm32")]
        let named = self.ctx.tex_manager();
        #[cfg(target_arch = "wasm32")]
        let bare = |id: TextureId| holo::BY_THE_CARD.load(std::sync::atomic::Ordering::Relaxed) && named.read().meta(id).is_some_and(|meta| meta.name == "holo-bloom");
        #[cfg(not(target_arch = "wasm32"))]
        let bare = |_: TextureId| false;
        self.pictures = out
            .textures_delta
            .set
            .into_iter()
            .map(|(id, delta)| {
                let ([w, h], pixels) = match &delta.image {
                    ImageData::Color(image) => (image.size, image.pixels.clone()),
                    ImageData::Font(image) => (image.size, image.srgba_pixels(None).collect()),
                };
                let [x, y] = delta.pos.unwrap_or_default();
                (of(id), [x, y, w, h], u32::from(delta.pos.is_none()) | u32::from(bare(id)) << 1, pixels)
            })
            .collect();
        self.meshes = self.ctx.tessellate(out.shapes, ppp).into_iter().filter_map(|part| if let Primitive::Mesh(mesh) = part.primitive { Some((of(mesh.texture_id), mesh)) } else { None }).collect();
        self.table.clear();
        for (id, [x, y, w, h], whole, pixels) in &self.pictures {
            self.table.extend([*id, *x as u32, *y as u32, *w as u32, *h as u32, *whole, pixels.as_ptr() as u32]);
        }
        for (id, mesh) in &self.meshes {
            self.table.extend([*id, mesh.vertices.as_ptr() as u32, mesh.vertices.len() as u32, mesh.indices.as_ptr() as u32, mesh.indices.len() as u32]);
        }
    }
}

/// His colours, which of his cores, and a number to draw chance from.
#[cfg_attr(target_arch = "wasm32", no_mangle)]
pub extern "C" fn look(accent: u32, deep: u32, ink: u32, void: u32, alert: u32, complex: u32, chance: u32) {
    CHANCE.set(u64::from(chance) << 8 | 1);
    with(|s| {
        s.theme = holo_theme::Theme { accent: colour(accent), deep: colour(deep), ink: colour(ink), void: colour(void), alert: colour(alert) };
        s.core.style = if complex == 0 { CoreStyle::Simple } else { CoreStyle::Complex };
    });
}

/// Whether the page's graphics card blurs and colours his glow.
#[cfg(target_arch = "wasm32")]
#[no_mangle]
pub extern "C" fn glow(by_the_card: u32) {
    holo::BY_THE_CARD.store(by_the_card != 0, std::sync::atomic::Ordering::Relaxed);
}

/// What he is doing (0 nothing, 1 listening, 2 thinking, 3 speaking), whether he sleeps, whether nothing has happened for
/// a while, and whether an order has just failed.
#[cfg_attr(target_arch = "wasm32", no_mangle)]
pub extern "C" fn state(mood: u32, asleep: u32, idle: u32, failed: u32) {
    with(|s| {
        s.core.set_mood([Mood::Rest, Mood::Listening, Mood::Thinking, Mood::Speaking][mood.min(3) as usize]);
        s.inputs = CoreInputs { thinking: mood == 2, asleep: asleep != 0, idle: idle != 0, ..Default::default() };
        (s.feed.busy, s.feed.asleep) = (mood == 2, asleep != 0);
        s.feed.word = if asleep != 0 { "STANDBY" } else { ["STANDING BY", "LISTENING", "THINKING", "SPEAKING"][mood.min(3) as usize] };
        if failed != 0 {
            s.core.flash_fault();
        }
    });
}

/// How hard each layer of his mind works, and how loud Sir is (0-1).
#[cfg_attr(target_arch = "wasm32", no_mangle)]
pub extern "C" fn mind(hearing: f32, language: f32, tools: f32, memory: f32, sir: f32) {
    with(|s| (s.feed.layers, s.feed.heard) = ([hearing, language, tools, memory], sir));
}

/// Room for `n` samples of his voice.
#[cfg_attr(target_arch = "wasm32", no_mangle)]
pub extern "C" fn sound(n: usize) -> *mut f32 {
    with(|s| {
        s.sound.resize(n, 0.0);
        s.sound.as_mut_ptr()
    })
}

/// He hears the samples written there: their loudness and pitch move him.
#[cfg_attr(target_arch = "wasm32", no_mangle)]
pub extern "C" fn hear(rate: f32, loud: f32, speaking: u32) {
    with(|s| {
        s.feed.voice = loud;
        s.feed.bands = (speaking != 0 && !s.sound.is_empty()).then(|| holo_core::voice_bands(&s.sound, rate));
    });
}

/// One picture of him `radius` large about (`x`, `y`), in points; `voice_alone`: nothing but his voice. What is new in
/// textures and what is to be drawn stand in `table` then; the numbers of both, the textures' in the upper half.
#[cfg_attr(target_arch = "wasm32", no_mangle)]
#[allow(clippy::too_many_arguments)]
pub extern "C" fn frame(dt: f32, width: f32, height: f32, ppp: f32, x: f32, y: f32, radius: f32, voice_alone: u32, day_secs: f32) -> u32 {
    with(|s| {
        s.step(dt, day_secs);
        s.frame(vec2(width, height), ppp, pos2(x, y), radius, voice_alone != 0);
        (s.pictures.len() as u32) << 16 | s.meshes.len() as u32
    })
}

/// `dt` seconds on with no picture: another worker draws this one.
#[cfg_attr(target_arch = "wasm32", no_mangle)]
pub extern "C" fn skip(dt: f32, day_secs: f32) {
    with(|s| s.step(dt, day_secs));
}

#[cfg_attr(target_arch = "wasm32", no_mangle)]
pub extern "C" fn table() -> *const u32 {
    with(|s| s.table.as_ptr())
}

/// What `frame` has drawn, for a program it is built into (the phone's app): what is new in its textures (each with its place, its
/// size and whether it is a whole new one), and the meshes.
#[cfg(not(target_arch = "wasm32"))]
pub fn drawn<T>(shows: impl FnOnce(&[(u32, [usize; 4], u32, Vec<Color32>)], &[(u32, egui::Mesh)]) -> T) -> T {
    with(|s| shows(&s.pictures, &s.meshes))
}
