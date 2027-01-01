//! His core on the phone: the HUD's own drawing (the crate `web/`, built in here), whose triangles go to the phone's graphics chip,
//! as `assets/core.js` gives them to a browser's. It is done on a thread of its own: where his place is out of sight the phone has no
//! picture to draw on for a whole second, and the fingers' thread must never wait for that.

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_core_foundation::CGSize;
use objc2_foundation::NSString;
use objc2_metal::*;
use objc2_quartz_core::{CAMetalDrawable, CAMetalLayer, CATransaction};
use std::collections::HashMap;
use std::ptr::NonNull;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

const SHADERS: &str = "
#include <metal_stdlib>
using namespace metal;
struct Corner { packed_float2 at; packed_float2 of; packed_uchar4 light; };
struct Spot { float4 at [[position]]; float2 of; float4 light; };
vertex Spot corner(uint n [[vertex_id]], const device Corner *all [[buffer(0)]], constant float2 &size [[buffer(1)]]) {
    Corner c = all[n]; float2 p = float2(c.at) / size; Spot s;
    s.at = float4(2.0 * p.x - 1.0, 1.0 - 2.0 * p.y, 0.0, 1.0); s.of = float2(c.of); s.light = float4(uchar4(c.light)) / 255.0; return s;
}
fragment float4 light(Spot s [[stage_in]], texture2d<float> picture [[texture(0)]]) {
    constexpr sampler soft(filter::linear, address::clamp_to_edge); return s.light * picture.sample(soft, s.of);
}";

type Chip = ProtocolObject<dyn MTLDevice>;
type Picture = ProtocolObject<dyn MTLTexture>;

/// One picture of him, as it is to be.
pub struct Moment {
    /// So many seconds after the last.
    pub dt: f32,
    /// How large his room is (points), how sharp, and where in it he stands, so large.
    pub size: (f64, f64),
    pub sharp: f64,
    pub at: (f32, f32),
    pub radius: f32,
    pub day_secs: f32,
    /// 0 nothing, 1 listening, 2 thinking, 3 speaking; and whether nobody reaches him.
    pub mood: u32,
    pub lost: bool,
    /// How hard each layer of his mind works, and how loud Sir is.
    pub mind: [f32; 4],
    pub sir: f32,
    /// His voice just then: its samples, how many a second, and how loud it is from 0 to 1.
    pub sound: Vec<f32>,
    pub rate: f32,
    pub loud: f32,
    pub says: bool,
}

/// What is to be drawn next: a newer picture takes the place of one that was not begun.
#[derive(Default)]
struct Wanted {
    look: Option<([String; 5], bool)>,
    next: Option<Moment>,
}

pub struct Him {
    pub layer: Retained<CAMetalLayer>,
    wanted: Arc<(Mutex<Wanted>, Condvar)>,
}

/// A place that is drawn on, for the thread that draws.
pub(crate) struct Place(pub Retained<CAMetalLayer>);

// SAFETY: that thread alone asks it for pictures to draw on; the main thread moves it about.
unsafe impl Send for Place {}

impl Him {
    pub fn new() -> Self {
        let him = Self { layer: CAMetalLayer::new(), wanted: Arc::default() };
        him.layer.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
        him.layer.setFramebufferOnly(true);
        him.layer.setOpaque(false);
        let (place, wanted) = (Place(him.layer.clone()), Arc::clone(&him.wanted));
        let _ = std::thread::Builder::new().name("him".into()).spawn(move || draws(place, &wanted));
        him
    }

    fn wanted(&self) -> MutexGuard<'_, Wanted> {
        self.wanted.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// His colours (accent, deep, ink, canvas, alert), and which of his cores.
    pub fn look(&self, colours: [&str; 5], complex: bool) {
        self.wanted().look = Some((colours.map(str::to_string), complex));
        self.wanted.1.notify_one();
    }

    pub fn shows(&self, mut next: Moment) {
        let mut wanted = self.wanted();
        // (The time of one that was left out is not lost.)
        next.dt = (next.dt + wanted.next.take().map_or(0.0, |was| was.dt)).min(0.1);
        wanted.next = Some(next);
        self.wanted.1.notify_one();
    }
}

/// Draws what is wanted, for as long as the app lives. (A chip that can't do it: then the pages go without him.)
fn draws(place: Place, wanted: &(Mutex<Wanted>, Condvar)) {
    // SAFETY: how urgent this thread is, as the one of the fingers.
    unsafe { libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_USER_INTERACTIVE, 0) };
    let Some(mut pen) = objc2::rc::autoreleasepool(|_| Pen::new(place)) else { return };
    loop {
        let (look, next) = {
            let mut all = wanted.0.lock().unwrap_or_else(|e| e.into_inner());
            while all.look.is_none() && all.next.is_none() {
                all = wanted.1.wait(all).unwrap_or_else(|e| e.into_inner());
            }
            (all.look.take(), all.next.take())
        };
        objc2::rc::autoreleasepool(|_| {
            if let Some((colours, complex)) = look {
                pen.look(&colours, complex);
            }
            if let Some(next) = next {
                pen.draw(&next);
            }
        });
    }
}

struct Pen {
    layer: Retained<CAMetalLayer>,
    chip: Retained<Chip>,
    orders: Retained<ProtocolObject<dyn MTLCommandQueue>>,
    draws: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    pictures: HashMap<u32, Retained<Picture>>,
}

pub(crate) fn hex(colour: &str) -> u32 {
    u32::from_str_radix(colour.trim_start_matches('#'), 16).unwrap_or(0)
}

pub(crate) fn bytes<T>(all: &[T]) -> Option<(NonNull<std::ffi::c_void>, usize)> {
    Some((NonNull::new(all.as_ptr() as *mut std::ffi::c_void)?, std::mem::size_of_val(all)))
}

impl Pen {
    fn new(Place(layer): Place) -> Option<Self> {
        let chip = MTLCreateSystemDefaultDevice()?;
        let orders = chip.newCommandQueue()?;
        let library = chip.newLibraryWithSource_options_error(&NSString::from_str(SHADERS), None).map_err(|e| eprintln!("him: {e}")).ok()?;
        let way = MTLRenderPipelineDescriptor::new();
        way.setVertexFunction(library.newFunctionWithName(&NSString::from_str("corner")).as_deref());
        way.setFragmentFunction(library.newFunctionWithName(&NSString::from_str("light")).as_deref());
        // SAFETY: the first colour there always is.
        let colour = unsafe { way.colorAttachments().objectAtIndexedSubscript(0) };
        colour.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
        // (Light adds to what it lies over: egui's colours have their alpha multiplied in.)
        colour.setBlendingEnabled(true);
        colour.setSourceRGBBlendFactor(MTLBlendFactor::One);
        colour.setSourceAlphaBlendFactor(MTLBlendFactor::One);
        colour.setDestinationRGBBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);
        colour.setDestinationAlphaBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);
        let draws = chip.newRenderPipelineStateWithDescriptor_error(&way).map_err(|e| eprintln!("him: {e}")).ok()?;
        layer.setDevice(Some(&chip));
        Some(Self { layer, chip, orders, draws, pictures: HashMap::new() })
    }

    fn look(&self, colours: &[String; 5], complex: bool) {
        let [accent, deep, ink, void, alert] = colours.each_ref().map(|colour| hex(colour));
        let chance = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(7, |t| t.subsec_nanos());
        jai_web::look(accent, deep, ink, void, alert, complex.into(), chance);
    }

    fn draw(&mut self, now: &Moment) {
        let (size, sharp, mind) = (now.size, now.sharp, now.mind);
        if size.0 < 1.0 || size.1 < 1.0 {
            return;
        }
        let room = jai_web::sound(now.sound.len());
        if !room.is_null() {
            // SAFETY: it has just made room for as many.
            unsafe { std::ptr::copy_nonoverlapping(now.sound.as_ptr(), room, now.sound.len()) };
        }
        jai_web::hear(now.rate, now.loud, now.says.into());
        jai_web::state(now.mood, 0, 0, now.lost.into());
        jai_web::mind(mind[0], mind[1], mind[2], mind[3], now.sir);
        let large = CGSize::new(size.0 * sharp, size.1 * sharp);
        if self.layer.drawableSize() != large {
            // (A change of a layer's is only passed on at the end of a transaction, and this thread has no loop that would end one.)
            CATransaction::begin();
            CATransaction::setDisableActions(true);
            self.layer.setDrawableSize(large);
            CATransaction::commit();
        }
        jai_web::frame(now.dt, size.0 as f32, size.1 as f32, sharp as f32, now.at.0, now.at.1, now.radius, 0, now.day_secs);
        jai_web::drawn(|pictures, meshes| {
            // (These first: they are told once, also where there is nothing to draw on just now.)
            for (id, [x, y, w, h], whole, pixels) in pictures {
                self.paints(*id, (*x, *y, *w, *h), whole & 1 == 1, pixels);
            }
            if let Some(onto) = self.layer.nextDrawable() {
                self.shows(&onto, size, meshes);
            }
        });
    }

    fn paints(&mut self, id: u32, (x, y, w, h): (usize, usize, usize, usize), whole: bool, pixels: &[jai_web::egui::Color32]) {
        if whole || !self.pictures.contains_key(&id) {
            // SAFETY: a plain picture of a size that egui gave it.
            let of = unsafe { MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(MTLPixelFormat::RGBA8Unorm, x + w, y + h, false) };
            // (Another one each time: the chip may still be drawing with the last.)
            let Some(new) = self.chip.newTextureWithDescriptor(&of) else { return };
            self.pictures.insert(id, new);
        }
        let (Some(picture), Some((from, _))) = (self.pictures.get(&id), bytes(pixels)) else { return };
        let region = MTLRegion { origin: MTLOrigin { x, y, z: 0 }, size: MTLSize { width: w, height: h, depth: 1 } };
        // SAFETY: as many pixels as the region holds, four bytes each.
        unsafe { picture.replaceRegion_mipmapLevel_withBytes_bytesPerRow(region, 0, from, w * 4) };
    }

    fn shows(&self, onto: &ProtocolObject<dyn CAMetalDrawable>, size: (f64, f64), meshes: &[(u32, jai_web::egui::Mesh)]) {
        let pass = MTLRenderPassDescriptor::renderPassDescriptor();
        // SAFETY: the first colour there always is.
        let colour = unsafe { pass.colorAttachments().objectAtIndexedSubscript(0) };
        colour.setTexture(Some(&onto.texture()));
        colour.setLoadAction(MTLLoadAction::Clear);
        colour.setClearColor(MTLClearColor { red: 0.0, green: 0.0, blue: 0.0, alpha: 0.0 });
        colour.setStoreAction(MTLStoreAction::Store);
        let Some(order) = self.orders.commandBuffer() else { return };
        let Some(pen) = order.renderCommandEncoderWithDescriptor(&pass) else { return };
        pen.setRenderPipelineState(&self.draws);
        let room = [size.0 as f32, size.1 as f32];
        for (id, mesh) in meshes {
            let (Some(picture), Some(corners), Some(order)) = (self.pictures.get(id), self.holds(&mesh.vertices), self.holds(&mesh.indices)) else { continue };
            // SAFETY: both buffers hold this mesh whole, and its numbers stay within it.
            unsafe {
                if let Some((room, long)) = bytes(&room) {
                    pen.setVertexBytes_length_atIndex(room, long, 1);
                }
                pen.setVertexBuffer_offset_atIndex(Some(&corners), 0, 0);
                pen.setFragmentTexture_atIndex(Some(picture), 0);
                pen.drawIndexedPrimitives_indexCount_indexType_indexBuffer_indexBufferOffset(MTLPrimitiveType::Triangle, mesh.indices.len(), MTLIndexType::UInt32, &order, 0);
            }
        }
        pen.endEncoding();
        order.presentDrawable(ProtocolObject::from_ref(onto));
        order.commit();
    }

    fn holds<T>(&self, all: &[T]) -> Option<Retained<ProtocolObject<dyn MTLBuffer>>> {
        let (from, long) = bytes(all).filter(|(_, long)| *long > 0)?;
        // SAFETY: that many bytes lie there, and they are copied.
        unsafe { self.chip.newBufferWithBytes_length_options(from, long, MTLResourceOptions::StorageModeShared) }
    }
}
