//! His core on the phone: the HUD's own drawing (the crate `web/`, built in here), whose triangles go to the phone's graphics chip,
//! as `assets/core.js` gives them to a browser's.

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_core_foundation::CGSize;
use objc2_foundation::NSString;
use objc2_metal::*;
use objc2_quartz_core::{CAMetalDrawable, CAMetalLayer};
use std::collections::HashMap;
use std::ptr::NonNull;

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

pub struct Him {
    pub layer: Retained<CAMetalLayer>,
    chip: Retained<Chip>,
    orders: Retained<ProtocolObject<dyn MTLCommandQueue>>,
    draws: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    pictures: HashMap<u32, Retained<Picture>>,
}

fn hex(colour: &str) -> u32 {
    u32::from_str_radix(colour.trim_start_matches('#'), 16).unwrap_or(0)
}

fn bytes<T>(all: &[T]) -> Option<(NonNull<std::ffi::c_void>, usize)> {
    Some((NonNull::new(all.as_ptr() as *mut std::ffi::c_void)?, std::mem::size_of_val(all)))
}

impl Him {
    /// (None: a chip that can't do it. Then the page goes without him.)
    pub fn new() -> Option<Self> {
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
        let layer = CAMetalLayer::new();
        layer.setDevice(Some(&chip));
        layer.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
        layer.setFramebufferOnly(true);
        layer.setOpaque(false);
        Some(Self { layer, chip, orders, draws, pictures: HashMap::new() })
    }

    /// His colours (accent, deep, ink, canvas, alert), and which of his cores.
    pub fn look(&self, colours: [&str; 5], complex: bool) {
        let [accent, deep, ink, void, alert] = colours.map(hex);
        let chance = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(7, |t| t.subsec_nanos());
        jai_web::look(accent, deep, ink, void, alert, complex.into(), chance);
    }

    /// `mood`: 0 nothing, 1 listening, 2 thinking, 3 speaking. `mind`: how hard each layer of it works, and how loud Sir is.
    pub fn is(&self, mood: u32, failed: bool, mind: [f32; 4], sir: f32) {
        jai_web::state(mood, 0, 0, failed.into());
        jai_web::mind(mind[0], mind[1], mind[2], mind[3], sir);
    }

    /// His voice at this moment (its samples, and how loud it is from 0 to 1).
    pub fn voice(&self, sound: &[f32], rate: f32, loud: f32, speaks: bool) {
        let room = jai_web::sound(sound.len());
        if !room.is_null() {
            // SAFETY: it has just made room for as many.
            unsafe { std::ptr::copy_nonoverlapping(sound.as_ptr(), room, sound.len()) };
        }
        jai_web::hear(rate, loud, speaks.into());
    }

    /// One picture, `dt` seconds after the last: him `radius` large about (`x`, `y`), in a room so large (points), so sharp.
    pub fn draw(&mut self, dt: f32, size: (f64, f64), sharp: f64, at: (f32, f32), radius: f32, day_secs: f32) {
        if size.0 < 1.0 || size.1 < 1.0 {
            return;
        }
        self.layer.setDrawableSize(CGSize::new(size.0 * sharp, size.1 * sharp));
        jai_web::frame(dt, size.0 as f32, size.1 as f32, sharp as f32, at.0, at.1, radius, 0, day_secs);
        let Some(onto) = self.layer.nextDrawable() else { return };
        jai_web::drawn(|pictures, meshes| {
            for (id, [x, y, w, h], whole, pixels) in pictures {
                self.paints(*id, (*x, *y, *w, *h), whole & 1 == 1, pixels);
            }
            self.shows(&onto, size, meshes);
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
