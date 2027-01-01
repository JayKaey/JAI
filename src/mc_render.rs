//! The graphics card's side of Block World (`Kind::World`): the world of blocks drawn as a
//! shader pack of the game draws it. The sun's soft shadows from a shadow map, the sky's light and
//! the blocks' own light as the game spreads them (`mc_world`), bumps read from each texture's own
//! texels, polished blocks mirroring the sky, emissive texels, water that mirrors the world and
//! shows what lies under it, beams of light through the haze where the sun finds a gap, bloom on
//! everything bright, depth of field, and the picture graded and tone-mapped (ACES) before it is
//! smoothed (FXAA). OpenGL 3.3 or OpenGL ES 3.0; nothing here knows egui (`gui_party_world` hands
//! the frame over from a paint callback).

use crate::mc_assets::Pack;
use crate::mc_text::Mask;
use crate::mc_world::{add, cross, dot, norm, scale, sub, Affine, Built, MeshData, Textures, Vertex, V3};
use egui_glow::glow::{self, HasContext};
use std::collections::HashMap;
use std::sync::Arc;

// ---------------------------------------------------------------------------------- frame ----

/// What one frame shows: everything the renderer needs, built by the film each frame.
#[derive(Clone)]
pub struct Frame {
    pub pack: Arc<Pack>,
    /// Seconds: textures' animations, the wind, the water.
    pub time: f32,
    pub camera: Camera,
    pub sky: Sky,
    pub post: Post,
    /// The world's meshes, each where it stands.
    pub draws: Vec<Draw>,
    /// Meshes built for this frame alone (players, wings, items, words of blocks), in the world's
    /// space: opaque, with holes, see-through.
    pub live: [MeshData; 3],
    /// Particles.
    pub sprites: Vec<Sprite>,
    /// Words of light.
    pub words: Vec<Word3>,
    /// Lights that move (her glow, a heart, a flame carried).
    pub lamps: Vec<Lamp>,
    /// The height of a surface of water whose mirror image is drawn.
    pub water: Option<f32>,
    /// The middle and the reach of what casts shadows.
    pub shadow: (V3, f32),
}

/// The eye: where it is, what it looks at, which way is up, how wide it sees (radians, up to
/// down) and how near and far.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub eye: V3,
    pub at: V3,
    pub up: V3,
    pub fov: f32,
    pub near: f32,
    pub far: f32,
}

/// The light of the place: the sky's colours (linear light), the way toward the sun (or the moon)
/// and its colour and strength, the moon and the stars (0-1), the colour of the sky's light and of
/// the blocks' light at their brightest, the least light anything gets, the haze (colour and how
/// thick, per block), how strongly the haze shows beams, the clouds (0-1), and whether the eye is
/// under water (and its surface's height).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sky {
    pub top: [f32; 3],
    pub horizon: [f32; 3],
    pub sun: V3,
    pub sun_light: [f32; 3],
    pub sun_disc: f32,
    pub moon: f32,
    pub stars: f32,
    pub ambient: [f32; 3],
    pub torch: [f32; 3],
    pub least: [f32; 3],
    pub fog: [f32; 3],
    pub fog_density: f32,
    pub beams: f32,
    pub clouds: f32,
    pub under: Option<f32>,
}

impl Default for Sky {
    /// Noon over the plains.
    fn default() -> Self {
        Sky {
            top: [0.18, 0.36, 0.85],
            horizon: [0.62, 0.74, 0.95],
            sun: norm([0.4, 0.8, 0.3]),
            sun_light: [3.2, 3.0, 2.7],
            sun_disc: 1.0,
            moon: 0.0,
            stars: 0.0,
            ambient: [0.55, 0.65, 0.9],
            torch: [1.6, 1.15, 0.7],
            least: [0.03, 0.03, 0.04],
            fog: [0.62, 0.74, 0.95],
            fog_density: 0.004,
            beams: 0.3,
            clouds: 0.5,
            under: None,
        }
    }
}

/// How the picture is finished: its exposure, bloom, colour (saturation 0 grey … 1 as it is),
/// contrast, a tint multiplied in and a lift added, the vignette, depth of field (the distance in
/// focus, and how strongly the rest blurs: 0 none), a flash of colour added (its alpha the
/// strength), a fade to black, grain.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Post {
    pub exposure: f32,
    pub bloom: f32,
    pub saturation: f32,
    pub contrast: f32,
    pub tint: [f32; 3],
    pub lift: [f32; 3],
    pub vignette: f32,
    pub focus: f32,
    pub aperture: f32,
    pub flash: [f32; 4],
    pub fade: f32,
    pub grain: f32,
}

impl Default for Post {
    fn default() -> Self {
        Post { exposure: 1.0, bloom: 0.6, saturation: 1.08, contrast: 1.05, tint: [1.0; 3], lift: [0.0; 3], vignette: 0.35, focus: 10.0, aperture: 0.0, flash: [1.0, 1.0, 1.0, 0.0], fade: 0.0, grain: 1.0 }
    }
}

/// A world's meshes and their name (the renderer keeps them on the card by it).
pub struct Mesh {
    pub id: u64,
    pub chunks: Vec<Built>,
}

/// A mesh transformed into the scene. Partial opacity uses dithered coverage on solid blocks.
#[derive(Clone)]
pub struct Draw {
    pub mesh: Arc<Mesh>,
    pub at: Affine,
    pub alpha: f32,
    pub saturation: f32,
    pub glow: f32,
    pub shadow: bool,
}

impl Draw {
    pub fn new(mesh: &Arc<Mesh>) -> Draw {
        Draw { mesh: mesh.clone(), at: Affine::ID, alpha: 1.0, saturation: 1.0, glow: 1.0, shadow: true }
    }
}

/// A particle: always facing the eye, `size` blocks across, turned by `spin`, showing a 16-texel
/// texture, its colour (linear light, may be over 1) and
/// opacity; added to what is behind it (light) or laid over it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sprite {
    pub at: V3,
    pub size: f32,
    pub spin: f32,
    pub layer: u16,
    pub colour: [f32; 4],
    pub add: bool,
}

/// A word of light in the world: its picture (`mc_text::Mask`) and its name, its middle, half its
/// width and height as ways in the world, the colour of its letters and of the glow about them
/// (alpha: strength), how much of it has been written (0-1, left to right), whether it is drawn
/// crisp (Minecraft's own letters), whether what stands before it hides it.
#[derive(Clone)]
pub struct Word3 {
    pub mask: Arc<Mask>,
    pub id: u64,
    pub at: V3,
    pub right: V3,
    pub up: V3,
    pub fill: [f32; 4],
    pub halo: [f32; 4],
    pub iridescence: f32,
    pub reveal: f32,
    pub crisp: bool,
    pub hidden: bool,
}

/// A light that moves: where, its colour (linear light) and how far it reaches.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lamp {
    pub at: V3,
    pub colour: [f32; 3],
    pub reach: f32,
}

/// Where a frame goes: a framebuffer (None: the window's own) and the part of it (x, y from the
/// bottom, width, height, in pixels), and a part outside which nothing is drawn.
#[derive(Clone, Copy, Debug)]
pub struct Target {
    pub fbo: Option<glow::Framebuffer>,
    pub viewport: [i32; 4],
    pub scissor: Option<[i32; 4]>,
}

impl Target {
    pub(crate) unsafe fn bind(&self, gl: &glow::Context) {
        gl.bind_framebuffer(glow::FRAMEBUFFER, self.fbo);
        let [x, y, w, h] = self.viewport;
        gl.viewport(x, y, w, h);
        if let Some([sx, sy, sw, sh]) = self.scissor {
            gl.enable(glow::SCISSOR_TEST);
            gl.scissor(sx, sy, sw, sh);
        }
    }
}

// --------------------------------------------------------------------------------- maths ----

type M4 = [f32; 16];

fn mul(a: &M4, b: &M4) -> M4 {
    let mut out = [0.0; 16];
    for c in 0..4 {
        for r in 0..4 {
            out[c * 4 + r] = (0..4).map(|k| a[k * 4 + r] * b[c * 4 + k]).sum();
        }
    }
    out
}

fn look_at(eye: V3, at: V3, up: V3) -> M4 {
    let f = norm(sub(at, eye));
    let s = norm(cross(f, up));
    let u = cross(s, f);
    [s[0], u[0], -f[0], 0.0, s[1], u[1], -f[1], 0.0, s[2], u[2], -f[2], 0.0, -dot(s, eye), -dot(u, eye), dot(f, eye), 1.0]
}

fn perspective(fov: f32, aspect: f32, near: f32, far: f32) -> M4 {
    let f = 1.0 / (fov / 2.0).tan();
    [f / aspect, 0.0, 0.0, 0.0, 0.0, f, 0.0, 0.0, 0.0, 0.0, (far + near) / (near - far), -1.0, 0.0, 0.0, 2.0 * far * near / (near - far), 0.0]
}

fn ortho(r: f32, near: f32, far: f32) -> M4 {
    [1.0 / r, 0.0, 0.0, 0.0, 0.0, 1.0 / r, 0.0, 0.0, 0.0, 0.0, -2.0 / (far - near), 0.0, 0.0, 0.0, -(far + near) / (far - near), 1.0]
}

fn affine(a: &Affine) -> M4 {
    let [x, y, z] = a.m;
    [x[0], x[1], x[2], 0.0, y[0], y[1], y[2], 0.0, z[0], z[1], z[2], 0.0, a.t[0], a.t[1], a.t[2], 1.0]
}

fn invert(m: &M4) -> M4 {
    // (The adjugate over the determinant.)
    let mut inv = [0.0f32; 16];
    inv[0] = m[5] * m[10] * m[15] - m[5] * m[11] * m[14] - m[9] * m[6] * m[15] + m[9] * m[7] * m[14] + m[13] * m[6] * m[11] - m[13] * m[7] * m[10];
    inv[4] = -m[4] * m[10] * m[15] + m[4] * m[11] * m[14] + m[8] * m[6] * m[15] - m[8] * m[7] * m[14] - m[12] * m[6] * m[11] + m[12] * m[7] * m[10];
    inv[8] = m[4] * m[9] * m[15] - m[4] * m[11] * m[13] - m[8] * m[5] * m[15] + m[8] * m[7] * m[13] + m[12] * m[5] * m[11] - m[12] * m[7] * m[9];
    inv[12] = -m[4] * m[9] * m[14] + m[4] * m[10] * m[13] + m[8] * m[5] * m[14] - m[8] * m[6] * m[13] - m[12] * m[5] * m[10] + m[12] * m[6] * m[9];
    inv[1] = -m[1] * m[10] * m[15] + m[1] * m[11] * m[14] + m[9] * m[2] * m[15] - m[9] * m[3] * m[14] - m[13] * m[2] * m[11] + m[13] * m[3] * m[10];
    inv[5] = m[0] * m[10] * m[15] - m[0] * m[11] * m[14] - m[8] * m[2] * m[15] + m[8] * m[3] * m[14] + m[12] * m[2] * m[11] - m[12] * m[3] * m[10];
    inv[9] = -m[0] * m[9] * m[15] + m[0] * m[11] * m[13] + m[8] * m[1] * m[15] - m[8] * m[3] * m[13] - m[12] * m[1] * m[11] + m[12] * m[3] * m[9];
    inv[13] = m[0] * m[9] * m[14] - m[0] * m[10] * m[13] - m[8] * m[1] * m[14] + m[8] * m[2] * m[13] + m[12] * m[1] * m[10] - m[12] * m[2] * m[9];
    inv[2] = m[1] * m[6] * m[15] - m[1] * m[7] * m[14] - m[5] * m[2] * m[15] + m[5] * m[3] * m[14] + m[13] * m[2] * m[7] - m[13] * m[3] * m[6];
    inv[6] = -m[0] * m[6] * m[15] + m[0] * m[7] * m[14] + m[4] * m[2] * m[15] - m[4] * m[3] * m[14] - m[12] * m[2] * m[7] + m[12] * m[3] * m[6];
    inv[10] = m[0] * m[5] * m[15] - m[0] * m[7] * m[13] - m[4] * m[1] * m[15] + m[4] * m[3] * m[13] + m[12] * m[1] * m[7] - m[12] * m[3] * m[5];
    inv[14] = -m[0] * m[5] * m[14] + m[0] * m[6] * m[13] + m[4] * m[1] * m[14] - m[4] * m[2] * m[13] - m[12] * m[1] * m[6] + m[12] * m[2] * m[5];
    inv[3] = -m[1] * m[6] * m[11] + m[1] * m[7] * m[10] + m[5] * m[2] * m[11] - m[5] * m[3] * m[10] - m[9] * m[2] * m[7] + m[9] * m[3] * m[6];
    inv[7] = m[0] * m[6] * m[11] - m[0] * m[7] * m[10] - m[4] * m[2] * m[11] + m[4] * m[3] * m[10] + m[8] * m[2] * m[7] - m[8] * m[3] * m[6];
    inv[11] = -m[0] * m[5] * m[11] + m[0] * m[7] * m[9] + m[4] * m[1] * m[11] - m[4] * m[3] * m[9] - m[8] * m[1] * m[7] + m[8] * m[3] * m[5];
    inv[15] = m[0] * m[5] * m[10] - m[0] * m[6] * m[9] - m[4] * m[1] * m[10] + m[4] * m[2] * m[9] + m[8] * m[1] * m[6] - m[8] * m[2] * m[5];
    let det = m[0] * inv[0] + m[1] * inv[4] + m[2] * inv[8] + m[3] * inv[12];
    let det = if det.abs() < 1e-12 { 1.0 } else { 1.0 / det };
    inv.map(|v| v * det)
}

/// The world's points as the eye sees them (its view and its projection together).
pub fn view_projection(c: &Camera, aspect: f32) -> M4 {
    mul(&perspective(c.fov, aspect, c.near, c.far), &look_at(c.eye, c.at, c.up))
}

/// Whether the box `lo`..`hi` (turned by `m`) may be seen: tested against the six planes of
/// what the eye sees.
fn visible(vp: &M4, m: &Affine, lo: V3, hi: V3) -> bool {
    let corners: Vec<[f32; 4]> = (0..8)
        .map(|k| {
            let p = m.apply([if k & 1 == 0 { lo[0] } else { hi[0] }, if k & 2 == 0 { lo[1] } else { hi[1] }, if k & 4 == 0 { lo[2] } else { hi[2] }]);
            std::array::from_fn(|r| vp[r] * p[0] + vp[4 + r] * p[1] + vp[8 + r] * p[2] + vp[12 + r])
        })
        .collect();
    !(0..3).any(|axis| corners.iter().all(|c| c[axis] > c[3]) || corners.iter().all(|c| c[axis] < -c[3]))
}

// --------------------------------------------------------------------------------- the GL ----

const SHADOW_SIZE: [i32; 3] = [0, 1536, 2048];

pub(crate) struct Program {
    pub(crate) id: glow::Program,
    uniforms: HashMap<&'static str, Option<glow::UniformLocation>>,
}

impl Program {
    pub(crate) unsafe fn new(gl: &glow::Context, header: &str, vs: &str, fs: &str) -> Result<Program, String> {
        let id = gl.create_program()?;
        let mut shaders = Vec::new();
        for (kind, src) in [(glow::VERTEX_SHADER, vs), (glow::FRAGMENT_SHADER, fs)] {
            let s = gl.create_shader(kind)?;
            gl.shader_source(s, &format!("{header}{src}"));
            gl.compile_shader(s);
            if !gl.get_shader_compile_status(s) {
                let log = gl.get_shader_info_log(s);
                gl.delete_shader(s);
                gl.delete_program(id);
                return Err(format!("a party shader did not compile: {log}"));
            }
            gl.attach_shader(id, s);
            shaders.push(s);
        }
        gl.link_program(id);
        for s in shaders {
            gl.detach_shader(id, s);
            gl.delete_shader(s);
        }
        if !gl.get_program_link_status(id) {
            let log = gl.get_program_info_log(id);
            gl.delete_program(id);
            return Err(format!("a party shader did not link: {log}"));
        }
        Ok(Program { id, uniforms: HashMap::new() })
    }

    unsafe fn at(&mut self, gl: &glow::Context, name: &'static str) -> Option<glow::UniformLocation> {
        let id = self.id;
        self.uniforms.entry(name).or_insert_with(|| gl.get_uniform_location(id, name)).clone()
    }

    pub(crate) unsafe fn f1(&mut self, gl: &glow::Context, name: &'static str, v: f32) {
        let at = self.at(gl, name);
        gl.uniform_1_f32(at.as_ref(), v);
    }

    pub(crate) unsafe fn f2(&mut self, gl: &glow::Context, name: &'static str, v: [f32; 2]) {
        let at = self.at(gl, name);
        gl.uniform_2_f32(at.as_ref(), v[0], v[1]);
    }

    unsafe fn f3(&mut self, gl: &glow::Context, name: &'static str, v: [f32; 3]) {
        let at = self.at(gl, name);
        gl.uniform_3_f32(at.as_ref(), v[0], v[1], v[2]);
    }

    pub(crate) unsafe fn f4(&mut self, gl: &glow::Context, name: &'static str, v: [f32; 4]) {
        let at = self.at(gl, name);
        gl.uniform_4_f32(at.as_ref(), v[0], v[1], v[2], v[3]);
    }

    pub(crate) unsafe fn i1(&mut self, gl: &glow::Context, name: &'static str, v: i32) {
        let at = self.at(gl, name);
        gl.uniform_1_i32(at.as_ref(), v);
    }

    unsafe fn m4(&mut self, gl: &glow::Context, name: &'static str, m: &M4) {
        let at = self.at(gl, name);
        gl.uniform_matrix_4_f32_slice(at.as_ref(), false, m);
    }
}

/// A mesh on the card.
struct Gpu {
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    ebo: glow::Buffer,
    count: i32,
}

impl Gpu {
    unsafe fn new(gl: &glow::Context, mesh: &MeshData, usage: u32) -> Result<Gpu, String> {
        let vao = gl.create_vertex_array()?;
        let vbo = gl.create_buffer()?;
        let ebo = gl.create_buffer()?;
        gl.bind_vertex_array(Some(vao));
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
        gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(ebo));
        vertex_layout(gl);
        let mut gpu = Gpu { vao, vbo, ebo, count: 0 };
        gpu.fill(gl, mesh, usage);
        gl.bind_vertex_array(None);
        Ok(gpu)
    }

    unsafe fn fill(&mut self, gl: &glow::Context, mesh: &MeshData, usage: u32) {
        gl.bind_vertex_array(Some(self.vao));
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));
        gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, as_bytes(&mesh.verts), usage);
        gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(self.ebo));
        gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, as_bytes(&mesh.idx), usage);
        self.count = mesh.idx.len() as i32;
    }

    unsafe fn draw(&self, gl: &glow::Context) {
        if self.count > 0 {
            gl.bind_vertex_array(Some(self.vao));
            gl.draw_elements(glow::TRIANGLES, self.count, glow::UNSIGNED_INT, 0);
        }
    }

    unsafe fn free(self, gl: &glow::Context) {
        gl.delete_vertex_array(self.vao);
        gl.delete_buffer(self.vbo);
        gl.delete_buffer(self.ebo);
    }
}

pub(crate) fn as_bytes<T: Copy>(v: &[T]) -> &[u8] {
    // SAFETY: plain old data (`Vertex` is repr(C) of numbers, the rest are numbers), read only.
    unsafe { std::slice::from_raw_parts(v.as_ptr().cast::<u8>(), std::mem::size_of_val(v)) }
}

/// The attributes of `Vertex` (36 bytes): place, texture place, layers, normal, flags, tint, light.
unsafe fn vertex_layout(gl: &glow::Context) {
    let stride = std::mem::size_of::<Vertex>() as i32;
    gl.enable_vertex_attrib_array(0);
    gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, stride, 0);
    gl.enable_vertex_attrib_array(1);
    gl.vertex_attrib_pointer_f32(1, 2, glow::FLOAT, false, stride, 12);
    gl.enable_vertex_attrib_array(2);
    gl.vertex_attrib_pointer_i32(2, 2, glow::UNSIGNED_SHORT, stride, 20);
    gl.enable_vertex_attrib_array(3);
    gl.vertex_attrib_pointer_f32(3, 3, glow::BYTE, true, stride, 24);
    gl.enable_vertex_attrib_array(4);
    gl.vertex_attrib_pointer_i32(4, 1, glow::UNSIGNED_BYTE, stride, 27);
    gl.enable_vertex_attrib_array(5);
    gl.vertex_attrib_pointer_f32(5, 4, glow::UNSIGNED_BYTE, true, stride, 28);
    gl.enable_vertex_attrib_array(6);
    gl.vertex_attrib_pointer_f32(6, 4, glow::UNSIGNED_BYTE, true, stride, 32);
}

/// A world's chunks on the card, with when it was last drawn (frames).
struct Uploaded {
    chunks: Vec<([V3; 2], [Option<Gpu>; 4])>,
    seen: u64,
}

/// A colour picture to draw into and its depth.
pub(crate) struct Fbo {
    fbo: glow::Framebuffer,
    pub(crate) colour: glow::Texture,
    pub(crate) depth: Option<glow::Texture>,
    pub(crate) size: [i32; 2],
}

impl Fbo {
    pub(crate) unsafe fn new(gl: &glow::Context, size: [i32; 2], format: (i32, u32, u32), depth: bool) -> Result<Fbo, String> {
        let fbo = gl.create_framebuffer()?;
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
        let colour = texture_2d(gl, size, format, glow::LINEAR, glow::CLAMP_TO_EDGE)?;
        gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(colour), 0);
        let depth = if depth {
            let d = texture_2d(gl, size, (glow::DEPTH_COMPONENT24 as i32, glow::DEPTH_COMPONENT, glow::UNSIGNED_INT), glow::NEAREST, glow::CLAMP_TO_EDGE)?;
            gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::DEPTH_ATTACHMENT, glow::TEXTURE_2D, Some(d), 0);
            Some(d)
        } else {
            None
        };
        let made = Fbo { fbo, colour, depth, size };
        let status = gl.check_framebuffer_status(glow::FRAMEBUFFER);
        if status != glow::FRAMEBUFFER_COMPLETE {
            made.free(gl);
            return Err(format!("a picture to draw into could not be made ({status:#x})"));
        }
        Ok(made)
    }

    /// This picture into one of another size.
    pub(crate) unsafe fn copy_into(&self, gl: &glow::Context, to: &Fbo) {
        gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(self.fbo));
        gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(to.fbo));
        gl.blit_framebuffer(0, 0, self.size[0], self.size[1], 0, 0, to.size[0], to.size[1], glow::COLOR_BUFFER_BIT, glow::LINEAR);
    }

    /// What it holds, the lowest row first, four bytes a pixel.
    pub(crate) unsafe fn pixels(&self, gl: &glow::Context) -> Vec<u8> {
        let mut pixels = vec![0; (self.size[0] * self.size[1] * 4) as usize];
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.fbo));
        gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
        gl.read_pixels(0, 0, self.size[0], self.size[1], glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelPackData::Slice(&mut pixels));
        pixels
    }

    pub(crate) unsafe fn free(self, gl: &glow::Context) {
        gl.delete_framebuffer(self.fbo);
        gl.delete_texture(self.colour);
        if let Some(d) = self.depth {
            gl.delete_texture(d);
        }
    }

    pub(crate) unsafe fn bind(&self, gl: &glow::Context) {
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.fbo));
        gl.viewport(0, 0, self.size[0], self.size[1]);
    }
}

unsafe fn texture_2d(gl: &glow::Context, [w, h]: [i32; 2], (internal, format, ty): (i32, u32, u32), filter: u32, wrap: u32) -> Result<glow::Texture, String> {
    let t = gl.create_texture()?;
    gl.bind_texture(glow::TEXTURE_2D, Some(t));
    gl.tex_image_2d(glow::TEXTURE_2D, 0, internal, w, h, 0, format, ty, None);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, filter as i32);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, filter as i32);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, wrap as i32);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, wrap as i32);
    Ok(t)
}

/// The same thresholded HDR bloom for block worlds and the reactor.
pub(crate) unsafe fn bloom(gl: &glow::Context, hdr: &Fbo, pyramid: &[Fbo], down: &mut Program, up: &mut Program) {
    let n = pyramid.len();
    for k in 0..n {
        let (src, src_size) = if k == 0 { (hdr.colour, hdr.size) } else { (pyramid[k - 1].colour, pyramid[k - 1].size) };
        pyramid[k].bind(gl);
        let p = &mut *down;
        gl.use_program(Some(p.id));
        gl.active_texture(glow::TEXTURE0);
        gl.bind_texture(glow::TEXTURE_2D, Some(src));
        p.i1(gl, "u_src", 0);
        p.f2(gl, "u_px", [1.0 / src_size[0] as f32, 1.0 / src_size[1] as f32]);
        p.f1(gl, "u_first", if k == 0 { 1.0 } else { 0.0 });
        gl.draw_arrays(glow::TRIANGLES, 0, 3);
    }
    gl.enable(glow::BLEND);
    gl.blend_func(glow::ONE, glow::ONE);
    for k in (0..n - 1).rev() {
        pyramid[k].bind(gl);
        let p = &mut *up;
        gl.use_program(Some(p.id));
        gl.active_texture(glow::TEXTURE0);
        gl.bind_texture(glow::TEXTURE_2D, Some(pyramid[k + 1].colour));
        p.i1(gl, "u_src", 0);
        let s = pyramid[k + 1].size;
        p.f2(gl, "u_px", [1.0 / s[0] as f32, 1.0 / s[1] as f32]);
        gl.draw_arrays(glow::TRIANGLES, 0, 3);
    }
    gl.disable(glow::BLEND);
}

/// The pictures one frame is drawn through, for one size of the screen.
struct Targets {
    size: [i32; 2],
    hdr: Fbo,
    copy: Fbo,
    reflect: Fbo,
    beams: Fbo,
    blur: Fbo,
    ldr: Fbo,
    bloom: Vec<Fbo>,
}

impl Targets {
    unsafe fn free(self, gl: &glow::Context) {
        for f in [self.hdr, self.copy, self.reflect, self.beams, self.blur, self.ldr].into_iter().chain(self.bloom) {
            f.free(gl);
        }
    }
}

/// How costly the frame may be (2 everything, 1 most, 0 the least) and how sharp, settled by how
/// quickly frames came lately and how long the card took for them.
struct Pace {
    tier: usize,
    scale: f32,
    last: Option<std::time::Instant>,
    mean: f32,
    /// The screen's own pace: the shortest time between frames of late (s).
    best: f32,
    /// Whether the card keeps a clock (`Renderer::clock`), and its time for a frame of late (s).
    timed: bool,
    card: f32,
    /// Frames to wait before the next change, and frames with room to spare in a row.
    wait: u32,
    calm: u32,
}

impl Pace {
    fn new(timed: bool) -> Pace {
        Pace { tier: 2, scale: 1.0, last: None, mean: 1.0 / 60.0, best: 1.0 / 60.0, timed, card: 0.0, wait: 30, calm: 0 }
    }

    /// Takes this frame, and the card's time for one a few frames back (`card`, s). Frames slower
    /// than the screen's pace draw fewer pixels, then fewer effects; a card leaving less than 4 ms
    /// of a refresh to the rest draws fewer pixels, then coarser shadows and beams (tier 1). (J.A.I.
    /// keeps his frames to the screen's refreshes, so they come on time even while the card falls
    /// behind: with the film at full size a 180 Hz screen showed them two at a time, 90 a second,
    /// as the compositor got too little of the card.) After seconds with room to spare it draws
    /// more again. Each change of size lays out the card's pictures anew, so it changes in tenths
    /// and rests between changes.
    fn settle(&mut self, card: Option<f32>) {
        let now = std::time::Instant::now();
        let Some(last) = self.last.replace(now) else { return };
        let dt = now.duration_since(last).as_secs_f32();
        // (A frame that waited on something once, such as a world going up to the card, is no pace.)
        if dt > 0.1 {
            return;
        }
        self.mean = self.mean * 0.95 + dt * 0.05;
        self.best = (self.best + 0.0005).min(dt.max(1.0 / 400.0));
        if let Some(c) = card {
            self.card = self.card * 0.9 + c * 0.1;
        }
        let budget = (self.best - 0.004).max(self.best * 0.25);
        let late = self.mean > self.best * 1.45 && self.mean > 1.0 / 75.0;
        let busy = self.timed && self.card > budget;
        let room = self.mean < self.best * 1.08 && if self.timed { self.card < budget * 0.6 } else { self.mean < 1.0 / 100.0 };
        self.calm = if room { self.calm + 1 } else { 0 };
        self.wait = self.wait.saturating_sub(1);
        if self.wait > 0 {
            return;
        }
        if (late || busy) && self.scale > 0.65 {
            self.scale -= 0.1;
        } else if late && self.tier > 0 || busy && self.tier > 1 {
            (self.tier, self.scale) = (self.tier - 1, 0.85);
        } else if self.calm as f32 * self.best > 3.0 && (self.scale < 1.0 || self.tier < 2) {
            if self.scale < 1.0 {
                self.scale = (self.scale + 0.1).min(1.0);
            } else {
                self.tier += 1;
            }
            (self.mean, self.wait, self.calm) = (self.best * 1.2, 30, 0);
            return;
        } else {
            return;
        }
        (self.mean, self.wait) = (self.best, 30);
    }
}

// ------------------------------------------------------------------------------ renderer ----

/// Everything the world keeps on the graphics card.
pub struct Renderer {
    world: Program,
    shadow_prog: Program,
    water_prog: Program,
    sky_prog: Program,
    sprite_prog: Program,
    word_prog: Program,
    beams_prog: Program,
    down_prog: Program,
    up_prog: Program,
    dof_prog: Program,
    final_prog: Program,
    fxaa_prog: Program,
    empty: glow::VertexArray,
    sprite_vao: glow::VertexArray,
    sprite_quad: glow::Buffer,
    sprite_buf: glow::Buffer,
    word_vao: glow::VertexArray,
    small: Vec<glow::Texture>,
    per: i32,
    big: Option<glow::Texture>,
    clouds: Option<glow::Texture>,
    remap: Option<glow::Texture>,
    remap_data: Vec<u16>,
    pack: Option<usize>,
    pack_layers: usize,
    meshes: HashMap<u64, Uploaded>,
    masks: HashMap<u64, (glow::Texture, u64)>,
    live: [Option<Gpu>; 3],
    shadow: Option<(glow::Framebuffer, glow::Texture, i32)>,
    targets: Option<Targets>,
    float: u32,
    frame: u64,
    pace: Pace,
    /// The card's clock, three queries in turn (none on a card that keeps no time): how long it
    /// takes for a frame (`Pace`).
    clock: Vec<glow::Query>,
}

impl Renderer {
    /// Builds the shaders; an `Err` means this card cannot draw the world (the style falls back).
    ///
    /// # Safety
    /// `gl` must be current on this thread.
    pub unsafe fn new(gl: &glow::Context) -> Result<Renderer, String> {
        let version = gl.version();
        let es = version.is_embedded;
        if version.major < 3 {
            return Err(format!("the world needs OpenGL 3 or OpenGL ES 3 (this is {}.{})", version.major, version.minor));
        }
        let header = if es { "#version 300 es\nprecision highp float;\nprecision highp int;\nprecision highp sampler2DArray;\nprecision highp usampler2D;\nprecision highp sampler2DShadow;\n" } else { "#version 330 core\n" };
        let common = format!("{header}{COMMON}");
        let world_fs = format!("{LIGHT}{WORLD_FS}");
        let water_fs = format!("{LIGHT}{WATER_FS}");
        let mut float = glow::RGBA16F;
        // (A card that cannot draw into half floats gets eight bits, a quarter of the light.)
        if es && !gl.supported_extensions().iter().any(|e| e.contains("color_buffer_half_float") || e.contains("color_buffer_float")) {
            float = glow::RGBA8;
        }
        // (The card's clock, where it keeps one: OpenGL 3.3 has it.)
        let clock: Vec<glow::Query> = if !es && (version.major, version.minor) >= (3, 3) { (0..3).filter_map(|_| gl.create_query().ok()).collect() } else { Vec::new() };
        let r = Renderer {
            world: Program::new(gl, &common, WORLD_VS, &world_fs)?,
            shadow_prog: Program::new(gl, &common, WORLD_VS, SHADOW_FS)?,
            water_prog: Program::new(gl, &common, WORLD_VS, &water_fs)?,
            sky_prog: Program::new(gl, &common, SCREEN_VS, SKY_FS)?,
            sprite_prog: Program::new(gl, &common, SPRITE_VS, SPRITE_FS)?,
            word_prog: Program::new(gl, &common, WORD_VS, WORD_FS)?,
            beams_prog: Program::new(gl, &common, SCREEN_VS, BEAMS_FS)?,
            down_prog: Program::new(gl, &common, SCREEN_VS, DOWN_FS)?,
            up_prog: Program::new(gl, &common, SCREEN_VS, UP_FS)?,
            dof_prog: Program::new(gl, &common, SCREEN_VS, DOF_FS)?,
            final_prog: Program::new(gl, &common, SCREEN_VS, FINAL_FS)?,
            fxaa_prog: Program::new(gl, &common, SCREEN_VS, FXAA_FS)?,
            empty: gl.create_vertex_array()?,
            sprite_vao: gl.create_vertex_array()?,
            sprite_quad: gl.create_buffer()?,
            sprite_buf: gl.create_buffer()?,
            word_vao: gl.create_vertex_array()?,
            small: Vec::new(),
            per: gl.get_parameter_i32(glow::MAX_ARRAY_TEXTURE_LAYERS).clamp(256, 2048),
            big: None,
            clouds: None,
            remap: None,
            remap_data: Vec::new(),
            pack: None,
            pack_layers: 0,
            meshes: HashMap::new(),
            masks: HashMap::new(),
            live: [None, None, None],
            shadow: None,
            targets: None,
            float,
            frame: 0,
            pace: Pace::new(!clock.is_empty()),
            clock,
        };
        // (The sprites' corners, then each sprite's own: place, size, spin, colour, layer and kind.)
        gl.bind_vertex_array(Some(r.sprite_vao));
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(r.sprite_quad));
        gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, as_bytes(&[-1.0f32, -1.0, 1.0, -1.0, 1.0, 1.0, -1.0, -1.0, 1.0, 1.0, -1.0, 1.0]), glow::STATIC_DRAW);
        gl.enable_vertex_attrib_array(0);
        gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 8, 0);
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(r.sprite_buf));
        let stride = 40;
        for (k, (n, offset)) in [(3, 0), (1, 12), (1, 16), (4, 20), (2, 36)].into_iter().enumerate() {
            let at = k as u32 + 1;
            gl.enable_vertex_attrib_array(at);
            if k == 4 {
                gl.vertex_attrib_pointer_i32(at, n, glow::UNSIGNED_SHORT, stride, offset);
            } else {
                gl.vertex_attrib_pointer_f32(at, n, glow::FLOAT, false, stride, offset);
            }
            gl.vertex_attrib_divisor(at, 1);
        }
        gl.bind_vertex_array(None);
        Ok(r)
    }

    /// Frees everything on the card.
    ///
    /// # Safety
    /// `gl` must be the context the renderer was made in, current on this thread.
    pub unsafe fn destroy(mut self, gl: &glow::Context) {
        for p in [&self.world, &self.shadow_prog, &self.water_prog, &self.sky_prog, &self.sprite_prog, &self.word_prog, &self.beams_prog, &self.down_prog, &self.up_prog, &self.dof_prog, &self.final_prog, &self.fxaa_prog] {
            gl.delete_program(p.id);
        }
        for v in [self.empty, self.sprite_vao, self.word_vao] {
            gl.delete_vertex_array(v);
        }
        gl.delete_buffer(self.sprite_quad);
        gl.delete_buffer(self.sprite_buf);
        for t in self.small.drain(..).chain(self.big).chain(self.clouds).chain(self.remap) {
            gl.delete_texture(t);
        }
        for (_, up) in self.meshes.drain() {
            for (_, passes) in up.chunks {
                passes.into_iter().flatten().for_each(|g| g.free(gl));
            }
        }
        for (_, (t, _)) in self.masks.drain() {
            gl.delete_texture(t);
        }
        self.live.into_iter().flatten().for_each(|g| g.free(gl));
        for q in self.clock {
            gl.delete_query(q);
        }
        if let Some((f, t, _)) = self.shadow {
            gl.delete_framebuffer(f);
            gl.delete_texture(t);
        }
        if let Some(t) = self.targets {
            t.free(gl);
        }
    }

    /// Puts the game's textures on the card once (again when the pack changes).
    unsafe fn sync_pack(&mut self, gl: &glow::Context, pack: &Arc<Pack>) -> Result<(), String> {
        let key = Arc::as_ptr(pack) as usize;
        if self.pack == Some(key) {
            return Ok(());
        }
        for t in self.small.drain(..).chain(self.big.take()).chain(self.clouds.take()).chain(self.remap.take()) {
            gl.delete_texture(t);
        }
        let per = self.per as usize;
        let layers = pack.layers.max(1);
        for start in (0..layers).step_by(per).take(4) {
            let n = (layers - start).min(per);
            let t = gl.create_texture()?;
            gl.bind_texture(glow::TEXTURE_2D_ARRAY, Some(t));
            let bytes = &pack.small[start * 1024..(start + n) * 1024];
            gl.tex_image_3d(glow::TEXTURE_2D_ARRAY, 0, glow::SRGB8_ALPHA8 as i32, 16, 16, n as i32, 0, glow::RGBA, glow::UNSIGNED_BYTE, Some(bytes));
            array_filters(gl);
            self.small.push(t);
        }
        let big = gl.create_texture()?;
        gl.bind_texture(glow::TEXTURE_2D_ARRAY, Some(big));
        let n = pack.big_layers.max(1);
        let mut bytes = pack.big.clone();
        bytes.resize(n * 64 * 64 * 4, 0);
        gl.tex_image_3d(glow::TEXTURE_2D_ARRAY, 0, glow::SRGB8_ALPHA8 as i32, 64, 64, n as i32, 0, glow::RGBA, glow::UNSIGNED_BYTE, Some(&bytes));
        array_filters(gl);
        self.big = Some(big);
        if let Some(c) = pack.clouds.as_ref() {
            let t = texture_2d(gl, [c.w as i32, c.h as i32], (glow::RGBA8 as i32, glow::RGBA, glow::UNSIGNED_BYTE), glow::NEAREST, glow::REPEAT)?;
            gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, c.w as i32, c.h as i32, 0, glow::RGBA, glow::UNSIGNED_BYTE, Some(&c.rgba));
            self.clouds = Some(t);
        }
        // (Each layer's frame now, the next and how far between: one texel each.)
        let rows = layers.div_ceil(1024);
        self.remap_data = (0..rows * 1024).flat_map(|k| [k as u16, k as u16, 0, 0]).collect();
        let t = texture_2d(gl, [1024, rows as i32], (glow::RGBA16UI as i32, glow::RGBA_INTEGER, glow::UNSIGNED_SHORT), glow::NEAREST, glow::CLAMP_TO_EDGE)?;
        gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA16UI as i32, 1024, rows as i32, 0, glow::RGBA_INTEGER, glow::UNSIGNED_SHORT, Some(as_bytes(&self.remap_data)));
        self.remap = Some(t);
        self.pack = Some(key);
        self.pack_layers = layers;
        Ok(())
    }

    /// Moves every animated texture to its frame at `time`.
    unsafe fn animate(&mut self, gl: &glow::Context, pack: &Pack, time: f32) {
        let ticks = time.max(0.0) * 20.0;
        for anim in &pack.anims {
            let (a, b, k) = anim.at(ticks);
            let at = usize::from(anim.first) * 4;
            if at + 3 < self.remap_data.len() {
                self.remap_data[at..at + 3].copy_from_slice(&[a, b, (k.clamp(0.0, 1.0) * 65535.0) as u16]);
            }
        }
        gl.bind_texture(glow::TEXTURE_2D, self.remap);
        let rows = self.remap_data.len() / 4096;
        gl.tex_sub_image_2d(glow::TEXTURE_2D, 0, 0, 0, 1024, rows as i32, glow::RGBA_INTEGER, glow::UNSIGNED_SHORT, glow::PixelUnpackData::Slice(as_bytes(&self.remap_data)));
    }

    /// Puts a world's meshes on the card the first time it is drawn.
    unsafe fn sync_mesh(&mut self, gl: &glow::Context, mesh: &Mesh) -> Result<(), String> {
        let frame = self.frame;
        if let Some(up) = self.meshes.get_mut(&mesh.id) {
            up.seen = frame;
            return Ok(());
        }
        let mut chunks = Vec::new();
        for c in &mesh.chunks {
            let mut passes: [Option<Gpu>; 4] = [None, None, None, None];
            for (k, m) in [&c.solid, &c.cutout, &c.translucent, &c.water].into_iter().enumerate() {
                if !m.is_empty() {
                    passes[k] = Some(Gpu::new(gl, m, glow::STATIC_DRAW)?);
                }
            }
            chunks.push(([c.lo, c.hi], passes));
        }
        self.meshes.insert(mesh.id, Uploaded { chunks, seen: frame });
        Ok(())
    }

    /// How much it draws now: its tier of effects (0-2) and the share of the screen's pixels.
    pub fn quality(&self) -> (usize, f32) {
        (self.pace.tier, self.pace.scale)
    }

    /// Puts worlds on the card before they are drawn: each of `meshes` is kept there, and at most
    /// `budget` new ones go up this frame, so a scene's world is there by the time its line begins.
    ///
    /// # Safety
    /// `gl` must be current on this thread.
    pub unsafe fn warm(&mut self, gl: &glow::Context, meshes: &[Arc<Mesh>], mut budget: usize) -> Result<(), String> {
        for m in meshes {
            let new = !self.meshes.contains_key(&m.id);
            if new && budget == 0 {
                continue;
            }
            budget -= usize::from(new);
            self.sync_mesh(gl, m)?;
        }
        Ok(())
    }

    /// Lets go of worlds not drawn for a while.
    unsafe fn forget(&mut self, gl: &glow::Context) {
        let frame = self.frame;
        let old: Vec<u64> = self.meshes.iter().filter(|(_, u)| frame - u.seen > 900).map(|(k, _)| *k).collect();
        for k in old {
            if let Some(up) = self.meshes.remove(&k) {
                for (_, passes) in up.chunks {
                    passes.into_iter().flatten().for_each(|g| g.free(gl));
                }
            }
        }
        let old: Vec<u64> = self.masks.iter().filter(|(_, (_, seen))| frame - seen > 600).map(|(k, _)| *k).collect();
        for k in old {
            if let Some((t, _)) = self.masks.remove(&k) {
                gl.delete_texture(t);
            }
        }
    }

    unsafe fn sync_mask(&mut self, gl: &glow::Context, w: &Word3) -> Result<glow::Texture, String> {
        let frame = self.frame;
        if let Some((t, seen)) = self.masks.get_mut(&w.id) {
            *seen = frame;
            return Ok(*t);
        }
        let m = &w.mask;
        let t = texture_2d(gl, [m.w as i32, m.h as i32], (glow::RG8 as i32, glow::RG, glow::UNSIGNED_BYTE), if w.crisp { glow::NEAREST } else { glow::LINEAR }, glow::CLAMP_TO_EDGE)?;
        gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
        gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RG8 as i32, m.w as i32, m.h as i32, 0, glow::RG, glow::UNSIGNED_BYTE, Some(&m.data));
        gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 4);
        self.masks.insert(w.id, (t, frame));
        Ok(t)
    }

    unsafe fn ensure_targets(&mut self, gl: &glow::Context, size: [i32; 2]) -> Result<(), String> {
        if self.targets.as_ref().is_some_and(|t| t.size == size) {
            return Ok(());
        }
        if let Some(t) = self.targets.take() {
            t.free(gl);
        }
        let hdr = (self.float as i32, glow::RGBA, if self.float == glow::RGBA8 { glow::UNSIGNED_BYTE } else { glow::HALF_FLOAT });
        let half = [(size[0] / 2).max(1), (size[1] / 2).max(1)];
        // (hdr, copy, reflect, beams, blur and ldr, then the six bloom levels, each half the last.)
        let mut plan = vec![(size, hdr, true), (size, hdr, true), (half, hdr, true), (half, hdr, false), (half, hdr, false), (size, (glow::RGBA8 as i32, glow::RGBA, glow::UNSIGNED_BYTE), false)];
        plan.extend(std::iter::successors(Some(half), |s| Some([(s[0] / 2).max(1), (s[1] / 2).max(1)])).take(6).map(|s| (s, hdr, false)));
        let mut made = Vec::new();
        for (s, format, depth) in plan {
            match Fbo::new(gl, s, format, depth) {
                Ok(f) => made.push(f),
                Err(e) => {
                    // (What was made goes back, or a card that fails here would keep it for good.)
                    for f in made {
                        f.free(gl);
                    }
                    return Err(e);
                }
            }
        }
        let mut it = made.into_iter();
        let mut next = || it.next().expect("one of each was made");
        let (hdr, copy, reflect, beams, blur, ldr) = (next(), next(), next(), next(), next(), next());
        self.targets = Some(Targets { size, hdr, copy, reflect, beams, blur, ldr, bloom: it.collect() });
        Ok(())
    }

    unsafe fn ensure_shadow(&mut self, gl: &glow::Context, size: i32) -> Result<(), String> {
        if self.shadow.as_ref().is_some_and(|s| s.2 == size) || size == 0 {
            return Ok(());
        }
        if let Some((f, t, _)) = self.shadow.take() {
            gl.delete_framebuffer(f);
            gl.delete_texture(t);
        }
        let t = texture_2d(gl, [size, size], (glow::DEPTH_COMPONENT24 as i32, glow::DEPTH_COMPONENT, glow::UNSIGNED_INT), glow::LINEAR, glow::CLAMP_TO_EDGE)?;
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_COMPARE_MODE, glow::COMPARE_REF_TO_TEXTURE as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_COMPARE_FUNC, glow::LEQUAL as i32);
        let f = gl.create_framebuffer()?;
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(f));
        gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::DEPTH_ATTACHMENT, glow::TEXTURE_2D, Some(t), 0);
        gl.draw_buffers(&[glow::NONE]);
        gl.read_buffer(glow::NONE);
        if gl.check_framebuffer_status(glow::FRAMEBUFFER) != glow::FRAMEBUFFER_COMPLETE {
            gl.delete_framebuffer(f);
            gl.delete_texture(t);
            return Err("the shadow map could not be made".into());
        }
        self.shadow = Some((f, t, size));
        Ok(())
    }

    /// Draws `f` into `target`.
    ///
    /// # Safety
    /// `gl` must be the context the renderer was made in, current on this thread.
    pub unsafe fn draw(&mut self, gl: &glow::Context, f: &Frame, target: Target) -> Result<(), String> {
        self.frame += 1;
        // (The card's time for the frame that used this query three frames ago: this frame's
        // would make the card finish it before the next could begin.)
        let query = self.clock.get(self.frame as usize % 3).copied();
        let timed = query.filter(|&q| self.frame > 3 && gl.get_query_parameter_u32(q, glow::QUERY_RESULT_AVAILABLE) != 0);
        self.pace.settle(timed.map(|q| gl.get_query_parameter_u32(q, glow::QUERY_RESULT) as f32 / 1e9));
        if let Some(q) = query {
            gl.begin_query(glow::TIME_ELAPSED, q);
        }
        let drawn = self.draw_frame(gl, f, target);
        if query.is_some() {
            gl.end_query(glow::TIME_ELAPSED);
        }
        drawn
    }

    /// File export has no live refresh deadline. Encoding time must never change the grade,
    /// pixel count or depth of field of a frame.
    pub unsafe fn draw_full(&mut self, gl: &glow::Context, f: &Frame, target: Target) -> Result<(), String> {
        self.frame += 1;
        self.pace.tier = 2;
        self.pace.scale = 1.;
        self.draw_frame(gl, f, target)
    }

    unsafe fn draw_frame(&mut self, gl: &glow::Context, f: &Frame, target: Target) -> Result<(), String> {
        let [_, _, vw, vh] = target.viewport;
        if vw <= 0 || vh <= 0 {
            return Ok(());
        }
        let tier = self.pace.tier;
        let size = [((vw as f32 * self.pace.scale) as i32).clamp(16, 8192), ((vh as f32 * self.pace.scale) as i32).clamp(16, 8192)];
        self.sync_pack(gl, &f.pack)?;
        self.animate(gl, &f.pack, f.time);
        for d in &f.draws {
            self.sync_mesh(gl, &d.mesh)?;
        }
        for (k, m) in f.live.iter().enumerate() {
            match self.live[k].as_mut() {
                Some(g) => g.fill(gl, m, glow::STREAM_DRAW),
                None => self.live[k] = Some(Gpu::new(gl, m, glow::STREAM_DRAW)?),
            }
        }
        self.ensure_targets(gl, size)?;
        self.ensure_shadow(gl, SHADOW_SIZE[tier])?;
        let aspect = vw as f32 / vh as f32;
        let vp = view_projection(&f.camera, aspect);
        // (The sun's view of the world, fitted round what casts shadows.)
        let (middle, reach) = f.shadow;
        let reach = reach.max(1.0);
        let sun = norm(f.sky.sun);
        let up = if sun[1].abs() > 0.95 { [0.0, 0.0, 1.0] } else { [0.0, 1.0, 0.0] };
        let shadow_vp = mul(&ortho(reach, 0.5, reach * 4.0), &look_at(add(middle, scale(sun, reach * 2.0)), middle, up));
        gl.disable(glow::SCISSOR_TEST);
        gl.enable(glow::CULL_FACE);
        gl.front_face(glow::CW);
        gl.cull_face(glow::BACK);
        gl.disable(glow::BLEND);
        gl.enable(glow::DEPTH_TEST);
        gl.depth_func(glow::LEQUAL);
        gl.depth_mask(true);
        gl.color_mask(true, true, true, true);
        if tier > 0 {
            self.pass_shadow(gl, f, &shadow_vp);
        }
        self.bind_textures(gl);
        let mirror = f.water.filter(|_| tier > 0);
        if let Some(h) = mirror {
            // (The world upside down about the water's surface, seen from the same eye.)
            let flip: M4 = [1.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 2.0 * h, 0.0, 1.0];
            let rvp = mul(&vp, &flip);
            let t = self.targets.as_ref().map(|t| (t.reflect.fbo, t.reflect.size)).ok_or("no targets")?;
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(t.0));
            gl.viewport(0, 0, t.1[0], t.1[1]);
            gl.clear_color(0.0, 0.0, 0.0, 1.0);
            gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
            gl.front_face(glow::CCW);
            self.pass_sky(gl, f, &rvp, t.1);
            self.pass_world(gl, f, &rvp, &shadow_vp, Some(h), tier, false);
            gl.front_face(glow::CW);
        }
        let (hdr, hdr_size) = self.targets.as_ref().map(|t| (t.hdr.fbo, t.hdr.size)).ok_or("no targets")?;
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(hdr));
        gl.viewport(0, 0, hdr_size[0], hdr_size[1]);
        gl.clear_color(0.0, 0.0, 0.0, 1.0);
        gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
        self.pass_sky(gl, f, &vp, hdr_size);
        self.pass_world(gl, f, &vp, &shadow_vp, None, tier, true);
        self.pass_water(gl, f, &vp, &shadow_vp, mirror.is_some(), tier)?;
        self.pass_translucent(gl, f, &vp, &shadow_vp, tier);
        self.pass_sprites(gl, f, &vp);
        self.pass_words(gl, f, &vp)?;
        self.pass_post(gl, f, &vp, &shadow_vp, tier, target)?;
        self.forget(gl);
        Ok(())
    }

    unsafe fn bind_textures(&self, gl: &glow::Context) {
        for k in 0..4 {
            gl.active_texture(glow::TEXTURE0 + k);
            gl.bind_texture(glow::TEXTURE_2D_ARRAY, self.small.get(k as usize).or(self.small.first()).copied());
        }
        gl.active_texture(glow::TEXTURE4);
        gl.bind_texture(glow::TEXTURE_2D_ARRAY, self.big);
        gl.active_texture(glow::TEXTURE5);
        gl.bind_texture(glow::TEXTURE_2D, self.remap);
        gl.active_texture(glow::TEXTURE6);
        gl.bind_texture(glow::TEXTURE_2D, self.shadow.as_ref().map(|s| s.1));
        gl.active_texture(glow::TEXTURE7);
        gl.bind_texture(glow::TEXTURE_2D, self.clouds);
        gl.active_texture(glow::TEXTURE0);
    }

    /// The uniforms every program that reads blocks shares.
    unsafe fn blocks(p: &mut Program, gl: &glow::Context, per: i32) {
        for (k, name) in ["u_small0", "u_small1", "u_small2", "u_small3"].into_iter().enumerate() {
            p.i1(gl, name, k as i32);
        }
        p.i1(gl, "u_big", 4);
        p.i1(gl, "u_remap", 5);
        p.i1(gl, "u_shadow_map", 6);
        p.i1(gl, "u_per", per);
    }

    unsafe fn light_uniforms(p: &mut Program, gl: &glow::Context, f: &Frame, shadow_vp: &M4, tier: usize) {
        let s = &f.sky;
        p.f3(gl, "u_sun_dir", norm(s.sun));
        p.f3(gl, "u_sun_col", s.sun_light);
        p.f3(gl, "u_sky_col", s.ambient);
        p.f3(gl, "u_torch_col", s.torch);
        p.f3(gl, "u_least", s.least);
        p.f3(gl, "u_fog_col", s.fog);
        p.f1(gl, "u_fog", s.fog_density);
        p.f3(gl, "u_top", s.top);
        p.f3(gl, "u_horizon", s.horizon);
        p.f3(gl, "u_eye", f.camera.eye);
        p.f1(gl, "u_time", f.time);
        p.f1(gl, "u_shadow_on", if tier > 0 { 1.0 } else { 0.0 });
        p.f1(gl, "u_shadow_px", 1.0 / SHADOW_SIZE[tier].max(1) as f32);
        p.m4(gl, "u_shadow_vp", shadow_vp);
        p.f2(gl, "u_under", s.under.map_or([0.0, 0.0], |h| [1.0, h]));
        let n = f.lamps.len().min(16);
        p.i1(gl, "u_lamps", n as i32);
        for (k, l) in f.lamps.iter().take(16).enumerate() {
            let at = p.at(gl, LAMP_AT[k]);
            gl.uniform_4_f32(at.as_ref(), l.at[0], l.at[1], l.at[2], l.reach.max(0.1));
            let col = p.at(gl, LAMP_COL[k]);
            gl.uniform_3_f32(col.as_ref(), l.colour[0], l.colour[1], l.colour[2]);
        }
    }

    unsafe fn pass_shadow(&mut self, gl: &glow::Context, f: &Frame, svp: &M4) {
        let Some((fbo, _, size)) = self.shadow else { return };
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
        gl.viewport(0, 0, size, size);
        gl.clear(glow::DEPTH_BUFFER_BIT);
        gl.enable(glow::POLYGON_OFFSET_FILL);
        gl.polygon_offset(1.6, 2.5);
        gl.disable(glow::CULL_FACE);
        self.bind_textures(gl);
        let per = self.per;
        let p = &mut self.shadow_prog;
        gl.use_program(Some(p.id));
        Self::blocks(p, gl, per);
        p.m4(gl, "u_viewproj", svp);
        p.f1(gl, "u_time", f.time);
        p.f1(gl, "u_wind", 1.0);
        for d in f.draws.iter().filter(|d| d.shadow && d.alpha > 0.02) {
            let Some(up) = self.meshes.get(&d.mesh.id) else { continue };
            p.m4(gl, "u_model", &affine(&d.at));
            p.f1(gl, "u_alpha", d.alpha);
            for (bounds, passes) in &up.chunks {
                if !visible(svp, &d.at, bounds[0], bounds[1]) {
                    continue;
                }
                for g in passes[..2].iter().flatten() {
                    g.draw(gl);
                }
            }
        }
        p.m4(gl, "u_model", &affine(&Affine::ID));
        p.f1(gl, "u_alpha", 1.0);
        for g in self.live[..2].iter().flatten() {
            g.draw(gl);
        }
        gl.disable(glow::POLYGON_OFFSET_FILL);
        gl.enable(glow::CULL_FACE);
    }

    unsafe fn pass_sky(&mut self, gl: &glow::Context, f: &Frame, vp: &M4, size: [i32; 2]) {
        let p = &mut self.sky_prog;
        gl.use_program(Some(p.id));
        gl.depth_mask(false);
        gl.disable(glow::DEPTH_TEST);
        gl.disable(glow::CULL_FACE);
        p.m4(gl, "u_inv_vp", &invert(vp));
        let s = &f.sky;
        p.f3(gl, "u_top", s.top);
        p.f3(gl, "u_horizon", s.horizon);
        p.f3(gl, "u_sun_dir", norm(s.sun));
        p.f3(gl, "u_sun_col", s.sun_light);
        p.f1(gl, "u_sun_disc", s.sun_disc);
        p.f1(gl, "u_moon", s.moon);
        p.f1(gl, "u_stars", s.stars);
        p.f1(gl, "u_clouds", if self.clouds.is_some() { s.clouds } else { 0.0 });
        p.f3(gl, "u_eye", f.camera.eye);
        p.f1(gl, "u_time", f.time);
        p.f2(gl, "u_size", [size[0] as f32, size[1] as f32]);
        p.i1(gl, "u_big", 4);
        p.i1(gl, "u_cloud_tex", 7);
        p.f1(gl, "u_sun_layer", f32::from(f.pack.big("environment/sun")));
        p.f1(gl, "u_moon_layer", f32::from(f.pack.big("environment/moon_0")));
        gl.bind_vertex_array(Some(self.empty));
        gl.draw_arrays(glow::TRIANGLES, 0, 3);
        gl.depth_mask(true);
        gl.enable(glow::DEPTH_TEST);
        gl.enable(glow::CULL_FACE);
    }

    /// The opaque world and what has holes: every draw, then this frame's own meshes.
    #[allow(clippy::too_many_arguments)]
    unsafe fn pass_world(&mut self, gl: &glow::Context, f: &Frame, vp: &M4, svp: &M4, clip: Option<f32>, tier: usize, main: bool) {
        let per = self.per;
        let p = &mut self.world;
        gl.use_program(Some(p.id));
        Self::blocks(p, gl, per);
        Self::light_uniforms(p, gl, f, svp, tier);
        p.m4(gl, "u_viewproj", vp);
        p.f1(gl, "u_wind", 1.0);
        p.f4(gl, "u_clip", clip.map_or([0.0, 0.0, 0.0, 1.0], |h| {
            let up = if f.sky.under.is_some() { -1.0 } else { 1.0 };
            [0.0, up, 0.0, -h * up]
        }));
        p.f1(gl, "u_detail", if main { 1.0 } else { 0.0 });
        for pass in 0..2 {
            p.i1(gl, "u_pass", pass);
            for d in f.draws.iter().filter(|d| d.alpha > 0.004) {
                let Some(up) = self.meshes.get(&d.mesh.id) else { continue };
                p.m4(gl, "u_model", &affine(&d.at));
                p.f1(gl, "u_alpha", d.alpha);
                p.f1(gl, "u_sat", d.saturation);
                p.f1(gl, "u_glow", d.glow);
                for (bounds, passes) in &up.chunks {
                    if let Some(g) = passes[pass as usize].as_ref().filter(|_| visible(vp, &d.at, bounds[0], bounds[1])) {
                        g.draw(gl);
                    }
                }
            }
            p.m4(gl, "u_model", &affine(&Affine::ID));
            p.f1(gl, "u_alpha", 1.0);
            p.f1(gl, "u_sat", 1.0);
            p.f1(gl, "u_glow", 1.0);
            if let Some(g) = self.live[pass as usize].as_ref() {
                g.draw(gl);
            }
        }
    }

    unsafe fn pass_water(&mut self, gl: &glow::Context, f: &Frame, vp: &M4, svp: &M4, mirrored: bool, tier: usize) -> Result<(), String> {
        let any = f.draws.iter().any(|d| self.meshes.get(&d.mesh.id).is_some_and(|u| u.chunks.iter().any(|(_, p)| p[3].is_some())));
        if !any {
            return Ok(());
        }
        let t = self.targets.as_ref().ok_or("no targets")?;
        // (What lies under the water, to be seen through it.)
        gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(t.hdr.fbo));
        gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(t.copy.fbo));
        gl.blit_framebuffer(0, 0, t.size[0], t.size[1], 0, 0, t.size[0], t.size[1], glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT, glow::NEAREST);
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(t.hdr.fbo));
        let (copy, depth, reflect, size) = (t.copy.colour, t.copy.depth, t.reflect.colour, t.size);
        let per = self.per;
        let p = &mut self.water_prog;
        gl.use_program(Some(p.id));
        Self::blocks(p, gl, per);
        Self::light_uniforms(p, gl, f, svp, tier);
        p.m4(gl, "u_viewproj", vp);
        p.f1(gl, "u_wind", 1.0);
        p.f4(gl, "u_clip", [0.0, 0.0, 0.0, 1.0]);
        p.f2(gl, "u_screen", [size[0] as f32, size[1] as f32]);
        p.f1(gl, "u_mirrored", if mirrored { 1.0 } else { 0.0 });
        p.f2(gl, "u_depth_range", [f.camera.near, f.camera.far]);
        gl.active_texture(glow::TEXTURE8);
        gl.bind_texture(glow::TEXTURE_2D, Some(copy));
        gl.active_texture(glow::TEXTURE9);
        gl.bind_texture(glow::TEXTURE_2D, depth);
        gl.active_texture(glow::TEXTURE10);
        gl.bind_texture(glow::TEXTURE_2D, Some(reflect));
        gl.active_texture(glow::TEXTURE0);
        p.i1(gl, "u_scene", 8);
        p.i1(gl, "u_scene_depth", 9);
        p.i1(gl, "u_reflection", 10);
        gl.disable(glow::CULL_FACE);
        for d in f.draws.iter().filter(|d| d.alpha > 0.004) {
            let Some(up) = self.meshes.get(&d.mesh.id) else { continue };
            p.m4(gl, "u_model", &affine(&d.at));
            p.f1(gl, "u_alpha", d.alpha);
            for (bounds, passes) in &up.chunks {
                if let Some(g) = passes[3].as_ref().filter(|_| visible(vp, &d.at, bounds[0], bounds[1])) {
                    g.draw(gl);
                }
            }
        }
        gl.enable(glow::CULL_FACE);
        Ok(())
    }

    unsafe fn pass_translucent(&mut self, gl: &glow::Context, f: &Frame, vp: &M4, svp: &M4, tier: usize) {
        let per = self.per;
        let p = &mut self.world;
        gl.use_program(Some(p.id));
        Self::blocks(p, gl, per);
        Self::light_uniforms(p, gl, f, svp, tier);
        p.m4(gl, "u_viewproj", vp);
        p.f4(gl, "u_clip", [0.0, 0.0, 0.0, 1.0]);
        p.i1(gl, "u_pass", 2);
        p.f1(gl, "u_detail", 1.0);
        gl.enable(glow::BLEND);
        gl.blend_func_separate(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA, glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
        gl.depth_mask(false);
        // (Far chunks first.)
        let eye = f.camera.eye;
        let mut list: Vec<(f32, usize, usize)> = Vec::new();
        for (k, d) in f.draws.iter().enumerate().filter(|(_, d)| d.alpha > 0.004) {
            let Some(up) = self.meshes.get(&d.mesh.id) else { continue };
            for (c, (bounds, passes)) in up.chunks.iter().enumerate() {
                if passes[2].is_some() && visible(vp, &d.at, bounds[0], bounds[1]) {
                    let mid = d.at.apply(scale(add(bounds[0], bounds[1]), 0.5));
                    list.push((dot(sub(mid, eye), sub(mid, eye)), k, c));
                }
            }
        }
        list.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (_, k, c) in list {
            let d = &f.draws[k];
            p.m4(gl, "u_model", &affine(&d.at));
            p.f1(gl, "u_alpha", d.alpha);
            p.f1(gl, "u_sat", d.saturation);
            p.f1(gl, "u_glow", d.glow);
            if let Some(g) = self.meshes.get(&d.mesh.id).and_then(|u| u.chunks[c].1[2].as_ref()) {
                g.draw(gl);
            }
        }
        p.m4(gl, "u_model", &affine(&Affine::ID));
        p.f1(gl, "u_alpha", 1.0);
        p.f1(gl, "u_sat", 1.0);
        p.f1(gl, "u_glow", 1.0);
        gl.disable(glow::CULL_FACE);
        if let Some(g) = self.live[2].as_ref() {
            g.draw(gl);
        }
        gl.enable(glow::CULL_FACE);
        gl.depth_mask(true);
        gl.disable(glow::BLEND);
    }

    unsafe fn pass_sprites(&mut self, gl: &glow::Context, f: &Frame, vp: &M4) {
        if f.sprites.is_empty() {
            return;
        }
        let eye = f.camera.eye;
        let mut list: Vec<&Sprite> = f.sprites.iter().collect();
        list.sort_by(|a, b| dot(sub(b.at, eye), sub(b.at, eye)).total_cmp(&dot(sub(a.at, eye), sub(a.at, eye))));
        let mut data: Vec<u8> = Vec::with_capacity(list.len() * 40);
        for s in list {
            for v in [s.at[0], s.at[1], s.at[2], s.size, s.spin, s.colour[0], s.colour[1], s.colour[2], s.colour[3]] {
                data.extend_from_slice(&v.to_le_bytes());
            }
            data.extend_from_slice(&s.layer.to_le_bytes());
            data.extend_from_slice(&u16::from(s.add).to_le_bytes());
        }
        let fwd = norm(sub(f.camera.at, eye));
        let right = norm(cross(fwd, f.camera.up));
        let up = cross(right, fwd);
        let per = self.per;
        let p = &mut self.sprite_prog;
        gl.use_program(Some(p.id));
        Self::blocks(p, gl, per);
        p.m4(gl, "u_viewproj", vp);
        p.f3(gl, "u_right", right);
        p.f3(gl, "u_up", up);
        p.f3(gl, "u_eye", eye);
        p.f1(gl, "u_fog", f.sky.fog_density);
        gl.bind_vertex_array(Some(self.sprite_vao));
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.sprite_buf));
        gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, &data, glow::STREAM_DRAW);
        gl.enable(glow::BLEND);
        gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
        // The lens needs the ink's own depth, especially in front of the night sky.
        gl.depth_mask(true);
        gl.disable(glow::CULL_FACE);
        gl.draw_arrays_instanced(glow::TRIANGLES, 0, 6, (data.len() / 40) as i32);
        gl.enable(glow::CULL_FACE);
        gl.depth_mask(true);
        gl.disable(glow::BLEND);
    }

    unsafe fn pass_words(&mut self, gl: &glow::Context, f: &Frame, vp: &M4) -> Result<(), String> {
        if f.words.is_empty() {
            return Ok(());
        }
        let eye = f.camera.eye;
        let mut list: Vec<&Word3> = f.words.iter().collect();
        list.sort_by(|a, b| dot(sub(b.at, eye), sub(b.at, eye)).total_cmp(&dot(sub(a.at, eye), sub(a.at, eye))));
        gl.enable(glow::BLEND);
        gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
        gl.depth_mask(false);
        gl.disable(glow::CULL_FACE);
        gl.bind_vertex_array(Some(self.word_vao));
        for w in list {
            let t = self.sync_mask(gl, w)?;
            let p = &mut self.word_prog;
            gl.use_program(Some(p.id));
            p.m4(gl, "u_viewproj", vp);
            p.f3(gl, "u_at", w.at);
            p.f3(gl, "u_right", w.right);
            p.f3(gl, "u_up", w.up);
            p.f4(gl, "u_fill", w.fill);
            p.f4(gl, "u_halo", w.halo);
            p.f1(gl, "u_reveal", w.reveal);
            p.f1(gl, "u_iridescence", w.iridescence);
            p.f1(gl, "u_crisp", if w.crisp { 1.0 } else { 0.0 });
            p.f3(gl, "u_eye", eye);
            p.f1(gl, "u_fog", f.sky.fog_density);
            p.i1(gl, "u_mask", 11);
            gl.active_texture(glow::TEXTURE11);
            gl.bind_texture(glow::TEXTURE_2D, Some(t));
            gl.active_texture(glow::TEXTURE0);
            if w.hidden {
                gl.enable(glow::DEPTH_TEST);
            } else {
                gl.disable(glow::DEPTH_TEST);
            }
            gl.draw_arrays(glow::TRIANGLES, 0, 6);
        }
        gl.enable(glow::DEPTH_TEST);
        gl.enable(glow::CULL_FACE);
        gl.depth_mask(true);
        gl.disable(glow::BLEND);
        Ok(())
    }

    /// Beams, bloom, depth of field, then the grade and the smoothing onto the target.
    unsafe fn pass_post(&mut self, gl: &glow::Context, f: &Frame, vp: &M4, svp: &M4, tier: usize, target: Target) -> Result<(), String> {
        let t = self.targets.as_ref().ok_or("no targets")?;
        let hdr_colour = t.hdr.colour;
        let hdr_depth = t.hdr.depth;
        gl.disable(glow::DEPTH_TEST);
        gl.disable(glow::CULL_FACE);
        gl.depth_mask(false);
        gl.bind_vertex_array(Some(self.empty));
        let inv = invert(vp);
        // (Beams: the haze lit by the sun wherever the shadow map says it reaches.)
        let beams = tier > 0 && f.sky.beams > 0.0 && f.sky.fog_density > 0.0;
        if beams {
            t.beams.bind(gl);
            let p = &mut self.beams_prog;
            gl.use_program(Some(p.id));
            gl.active_texture(glow::TEXTURE6);
            gl.bind_texture(glow::TEXTURE_2D, self.shadow.as_ref().map(|s| s.1));
            gl.active_texture(glow::TEXTURE9);
            gl.bind_texture(glow::TEXTURE_2D, hdr_depth);
            gl.active_texture(glow::TEXTURE0);
            p.i1(gl, "u_shadow_map", 6);
            p.i1(gl, "u_depth", 9);
            p.m4(gl, "u_inv_vp", &inv);
            p.m4(gl, "u_shadow_vp", svp);
            p.f3(gl, "u_eye", f.camera.eye);
            p.f3(gl, "u_sun_dir", norm(f.sky.sun));
            p.f3(gl, "u_sun_col", f.sky.sun_light);
            p.f1(gl, "u_density", f.sky.fog_density * f.sky.beams * 1.75);
            p.f1(gl, "u_time", f.time);
            p.i1(gl, "u_steps", if tier == 2 { 28 } else { 16 });
            p.f2(gl, "u_under", f.sky.under.map_or([0.0, 0.0], |h| [1.0, h]));
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
        }
        // (Bloom: the bright halved again and again, then added back up.)
        bloom(gl, &t.hdr, &t.bloom, &mut self.down_prog, &mut self.up_prog);
        // (Depth of field: a blurred copy at half size, mixed in by how far from the focus.)
        let dof = tier > 0 && f.post.aperture > 0.0;
        if dof {
            t.blur.bind(gl);
            let p = &mut self.dof_prog;
            gl.use_program(Some(p.id));
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(hdr_colour));
            gl.active_texture(glow::TEXTURE9);
            gl.bind_texture(glow::TEXTURE_2D, hdr_depth);
            gl.active_texture(glow::TEXTURE0);
            p.i1(gl, "u_src", 0);
            p.i1(gl, "u_depth", 9);
            p.f2(gl, "u_px", [1.0 / t.size[0] as f32, 1.0 / t.size[1] as f32]);
            p.f2(gl, "u_depth_range", [f.camera.near, f.camera.far]);
            p.f2(gl, "u_focus", [f.post.focus, f.post.aperture]);
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
        }
        // (The grade, into eight bits.)
        t.ldr.bind(gl);
        let p = &mut self.final_prog;
        gl.use_program(Some(p.id));
        for (unit, tex) in [(0, Some(hdr_colour)), (1, Some(t.bloom[0].colour)), (2, Some(t.beams.colour)), (3, Some(t.blur.colour)), (9, hdr_depth)] {
            gl.active_texture(glow::TEXTURE0 + unit);
            gl.bind_texture(glow::TEXTURE_2D, tex);
        }
        gl.active_texture(glow::TEXTURE0);
        p.i1(gl, "u_hdr", 0);
        p.i1(gl, "u_bloom", 1);
        p.i1(gl, "u_beams", 2);
        p.i1(gl, "u_blur", 3);
        p.i1(gl, "u_depth", 9);
        let post = &f.post;
        let quarter = if self.float == glow::RGBA8 { 4.0 } else { 1.0 };
        p.f1(gl, "u_exposure", post.exposure * quarter);
        p.f1(gl, "u_bloom_amount", post.bloom * 0.08);
        p.f1(gl, "u_beams_on", if beams { 1.0 } else { 0.0 });
        p.f1(gl, "u_dof_on", if dof { 1.0 } else { 0.0 });
        p.f2(gl, "u_depth_range", [f.camera.near, f.camera.far]);
        p.f2(gl, "u_focus", [post.focus, post.aperture]);
        p.f1(gl, "u_sat", post.saturation);
        p.f1(gl, "u_contrast", post.contrast);
        p.f3(gl, "u_tint", post.tint);
        p.f3(gl, "u_lift", post.lift);
        p.f1(gl, "u_vignette", post.vignette);
        p.f4(gl, "u_flash", post.flash);
        p.f1(gl, "u_fade", post.fade);
        p.f1(gl, "u_grain", post.grain);
        p.f1(gl, "u_time", f.time);
        p.f2(gl, "u_under", f.sky.under.map_or([0.0, 0.0], |h| [1.0, h]));
        p.f3(gl, "u_eye", f.camera.eye);
        gl.draw_arrays(glow::TRIANGLES, 0, 3);
        // (Smoothed onto the target, at its own size.)
        let ldr = t.ldr.colour;
        let size = t.size;
        target.bind(gl);
        let p = &mut self.fxaa_prog;
        gl.use_program(Some(p.id));
        gl.active_texture(glow::TEXTURE0);
        gl.bind_texture(glow::TEXTURE_2D, Some(ldr));
        p.i1(gl, "u_src", 0);
        p.f2(gl, "u_px", [1.0 / size[0] as f32, 1.0 / size[1] as f32]);
        gl.draw_arrays(glow::TRIANGLES, 0, 3);
        gl.depth_mask(true);
        Ok(())
    }
}

unsafe fn array_filters(gl: &glow::Context) {
    gl.generate_mipmap(glow::TEXTURE_2D_ARRAY);
    gl.tex_parameter_i32(glow::TEXTURE_2D_ARRAY, glow::TEXTURE_MIN_FILTER, glow::NEAREST_MIPMAP_NEAREST as i32);
    gl.tex_parameter_i32(glow::TEXTURE_2D_ARRAY, glow::TEXTURE_MAG_FILTER, glow::NEAREST as i32);
    gl.tex_parameter_i32(glow::TEXTURE_2D_ARRAY, glow::TEXTURE_WRAP_S, glow::REPEAT as i32);
    gl.tex_parameter_i32(glow::TEXTURE_2D_ARRAY, glow::TEXTURE_WRAP_T, glow::REPEAT as i32);
    gl.tex_parameter_i32(glow::TEXTURE_2D_ARRAY, glow::TEXTURE_MAX_LEVEL, 4);
}

const LAMP_AT: [&str; 16] = ["u_lamp_at[0]", "u_lamp_at[1]", "u_lamp_at[2]", "u_lamp_at[3]", "u_lamp_at[4]", "u_lamp_at[5]", "u_lamp_at[6]", "u_lamp_at[7]", "u_lamp_at[8]", "u_lamp_at[9]", "u_lamp_at[10]", "u_lamp_at[11]", "u_lamp_at[12]", "u_lamp_at[13]", "u_lamp_at[14]", "u_lamp_at[15]"];
const LAMP_COL: [&str; 16] = ["u_lamp_col[0]", "u_lamp_col[1]", "u_lamp_col[2]", "u_lamp_col[3]", "u_lamp_col[4]", "u_lamp_col[5]", "u_lamp_col[6]", "u_lamp_col[7]", "u_lamp_col[8]", "u_lamp_col[9]", "u_lamp_col[10]", "u_lamp_col[11]", "u_lamp_col[12]", "u_lamp_col[13]", "u_lamp_col[14]", "u_lamp_col[15]"];

/// A name for a picture or a world that is the same for the same things (a word's text, face and
/// size; a scene's name).
pub fn id_of(parts: &[&str]) -> u64 {
    parts.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, p| p.bytes().chain([0xff]).fold(h, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)))
}

// -------------------------------------------------------------------------------- shaders ----

const COMMON: &str = r#"
float lum(vec3 c) { return dot(c, vec3(0.2126, 0.7152, 0.0722)); }
float hash12(vec2 p) { vec3 p3 = fract(vec3(p.xyx) * 0.1031); p3 += dot(p3, p3.yzx + 33.33); return fract((p3.x + p3.y) * p3.z); }
float hash13(vec3 p3) { p3 = fract(p3 * 0.1031); p3 += dot(p3, p3.zyx + 31.32); return fract((p3.x + p3.y) * p3.z); }
float ign(vec2 p) { return fract(52.9829189 * fract(dot(p, vec2(0.06711056, 0.00583715)))); }
// Keep dissolving blocks and their shadows together, including while the camera turns.
// A skin comes apart at its own texel scale, the terrain in individual voxel faces.
bool gone(float alpha, uint flags, vec3 p, vec2 uv) {
    if (alpha >= 0.999) return false;
    vec3 pixel = (flags & 4u) != 0u ? vec3(floor(uv * 64.0), 0.0) : floor(p * 4.0 + 0.005);
    return alpha <= hash13(pixel + vec3(9.3, 5.2, 1.1));
}
"#;

const WORLD_VS: &str = r#"
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec2 a_uv;
layout(location = 2) in uvec2 a_layer;
layout(location = 3) in vec3 a_normal;
layout(location = 4) in uint a_flags;
layout(location = 5) in vec4 a_tint;
layout(location = 6) in vec4 a_light;
uniform mat4 u_model;
uniform mat4 u_viewproj;
uniform float u_time;
uniform float u_wind;
out vec3 v_world;
out vec2 v_uv;
flat out uvec2 v_layer;
out vec3 v_normal;
flat out uint v_flags;
out vec4 v_tint;
out vec3 v_local;
out vec4 v_light;
void main() {
    vec4 world = u_model * vec4(a_pos, 1.0);
    if ((a_flags & 1u) != 0u) {
        float phase = u_time * 1.7 + world.x * 0.37 + world.z * 0.29;
        float top = clamp(fract(a_pos.y - 0.001) + 0.35, 0.35, 1.0);
        world.xz += vec2(sin(phase), cos(phase * 1.31)) * 0.04 * u_wind * top;
        world.y += sin(phase * 0.83) * 0.012 * u_wind;
    }
    v_world = world.xyz;
    v_uv = a_uv;
    v_local = a_pos;
    v_layer = a_layer;
    v_normal = normalize(mat3(u_model) * a_normal);
    v_flags = a_flags;
    v_tint = a_tint;
    v_light = a_light;
    gl_Position = u_viewproj * world;
}
"#;

/// Reading the blocks' textures (animated layers moved to their frames) and lighting a point the
/// way the shaders of the game do.
const LIGHT: &str = r#"
uniform highp sampler2DArray u_small0;
uniform highp sampler2DArray u_small1;
uniform highp sampler2DArray u_small2;
uniform highp sampler2DArray u_small3;
uniform highp sampler2DArray u_big;
uniform highp usampler2D u_remap;
uniform highp sampler2DShadow u_shadow_map;
uniform int u_per;
uniform mat4 u_shadow_vp;
uniform float u_shadow_on;
uniform float u_shadow_px;
uniform vec3 u_sun_dir;
uniform vec3 u_sun_col;
uniform vec3 u_sky_col;
uniform vec3 u_torch_col;
uniform vec3 u_least;
uniform vec3 u_fog_col;
uniform float u_fog;
uniform vec3 u_top;
uniform vec3 u_horizon;
uniform vec3 u_eye;
uniform float u_time;
uniform vec2 u_under;
uniform int u_lamps;
uniform vec4 u_lamp_at[16];
uniform vec3 u_lamp_col[16];

vec4 small_at(uint layer, vec2 uv, vec2 dx, vec2 dy) {
    int k = int(layer) / u_per;
    vec3 at = vec3(uv, float(int(layer) - k * u_per));
    if (k == 0) return textureGrad(u_small0, at, dx, dy);
    if (k == 1) return textureGrad(u_small1, at, dx, dy);
    if (k == 2) return textureGrad(u_small2, at, dx, dy);
    return textureGrad(u_small3, at, dx, dy);
}

uvec4 frame_of(uint layer) {
    return texelFetch(u_remap, ivec2(int(layer) % 1024, int(layer) / 1024), 0);
}

vec4 texel(uint layer, vec2 uv, vec2 dx, vec2 dy, bool big) {
    if (big) return textureGrad(u_big, vec3(uv, float(layer)), dx, dy);
    uvec4 r = frame_of(layer);
    vec4 a = small_at(r.x, uv, dx, dy);
    if (r.z > 0u) a = mix(a, small_at(r.y, uv, dx, dy), float(r.z) / 65535.0);
    return a;
}

/// The height of a texel (its brightness), for bumps read from the texture itself.
float height_at(uint layer, vec2 uv) {
    return lum(small_at(frame_of(layer).x, uv, vec2(0.0), vec2(0.0)).rgb);
}

vec3 bumped(vec3 n, vec3 p, vec2 uv, uint layer, float strength) {
    vec3 dp1 = dFdx(p), dp2 = dFdy(p);
    vec2 duv1 = dFdx(uv), duv2 = dFdy(uv);
    vec3 dp2perp = cross(dp2, n), dp1perp = cross(n, dp1);
    vec3 t = dp2perp * duv1.x + dp1perp * duv2.x;
    vec3 b = dp2perp * duv1.y + dp1perp * duv2.y;
    float m = max(dot(t, t), dot(b, b));
    if (m < 1e-12) return n;
    float inv = inversesqrt(m);
    vec2 texel_uv = (floor(uv * 16.0) + 0.5) / 16.0;
    float h0 = height_at(layer, texel_uv);
    float hx = height_at(layer, texel_uv + vec2(1.0 / 16.0, 0.0)) - h0;
    float hy = height_at(layer, texel_uv + vec2(0.0, 1.0 / 16.0)) - h0;
    return normalize(mat3(t * inv, b * inv, n) * vec3(-hx * strength, -hy * strength, 1.0));
}

const vec2 DISK[12] = vec2[12](vec2(-0.326, -0.406), vec2(-0.840, -0.074), vec2(-0.696, 0.457), vec2(-0.203, 0.621), vec2(0.962, -0.195), vec2(0.473, -0.480), vec2(0.519, 0.767), vec2(0.185, -0.893), vec2(0.507, 0.064), vec2(0.896, 0.412), vec2(-0.322, -0.933), vec2(-0.792, -0.598));

float sun_shadow(vec3 p, vec3 n) {
    if (u_shadow_on < 0.5) return 1.0;
    float facing = dot(n, u_sun_dir);
    vec3 q = p + n * (0.045 + 0.06 * (1.0 - abs(facing))) ;
    vec4 s = u_shadow_vp * vec4(q, 1.0);
    vec3 c = s.xyz / s.w * 0.5 + 0.5;
    if (c.x <= 0.0 || c.x >= 1.0 || c.y <= 0.0 || c.y >= 1.0 || c.z >= 1.0) return 1.0;
    float a = ign(gl_FragCoord.xy) * 6.2831853;
    mat2 turn = mat2(cos(a), sin(a), -sin(a), cos(a));
    float sum = 0.0;
    for (int i = 0; i < 12; i++) {
        sum += texture(u_shadow_map, vec3(c.xy + turn * DISK[i] * u_shadow_px * 2.2, c.z - 0.0004));
    }
    return sum / 12.0;
}

/// The game's curve from a level of light to its brightness.
float bright(float l) { return l / (4.0 - 3.0 * l); }

vec3 caustics(vec3 p) {
    if (u_under.x < 0.5 || p.y > u_under.y) return vec3(0.0);
    vec2 q = p.xz * 0.9 + vec2(u_time * 0.4, u_time * 0.3);
    float c = 0.0;
    for (int i = 0; i < 3; i++) {
        q = vec2(q.x + sin(q.y * 1.7 + u_time * 0.8), q.y + cos(q.x * 1.3 - u_time * 0.6));
        c += pow(abs(sin(q.x) * cos(q.y)), 6.0);
    }
    return u_sun_col * c * 0.35;
}

/// The light falling on a point: the sun (shadowed), the sky, the blocks' own light, the lamps
/// that move, and the least light there is.
vec3 light_at(vec3 p, vec3 n, vec4 light, float plant) {
    float ndl = plant > 0.5 ? 0.6 + 0.4 * max(dot(n, u_sun_dir), 0.0) : max(dot(n, u_sun_dir), 0.0);
    float shade = mix(1.0, light.x, 0.85);
    vec3 sun = u_sun_col * ndl * sun_shadow(p, n);
    float sky = bright(light.y);
    vec3 sky_light = u_sky_col * sky * (0.55 + 0.45 * (n.y * 0.5 + 0.5));
    float flicker = 1.0 + 0.04 * sin(u_time * 13.0 + p.x * 3.1) * sin(u_time * 7.0 + p.z * 2.3);
    vec3 torch = u_torch_col * pow(bright(light.z), 1.2) * flicker;
    vec3 lamps = vec3(0.0);
    for (int i = 0; i < 16; i++) {
        if (i >= u_lamps) break;
        vec3 d = u_lamp_at[i].xyz - p;
        float r = length(d);
        float fall = clamp(1.0 - r / u_lamp_at[i].w, 0.0, 1.0);
        lamps += u_lamp_col[i] * fall * fall * (0.35 + 0.65 * max(dot(n, d / max(r, 1e-3)), 0.0));
    }
    return sun + (sky_light + torch + u_least) * shade + lamps + caustics(p);
}

vec3 fogged(vec3 c, vec3 p) {
    vec3 v = p - u_eye;
    float d = length(v);
    float f = 1.0 - exp(-d * u_fog);
    vec3 col = u_fog_col + u_sun_col * 0.08 * pow(max(dot(v / max(d, 1e-3), u_sun_dir), 0.0), 6.0);
    return mix(c, col, clamp(f, 0.0, 1.0));
}
"#;

const WORLD_FS: &str = r#"
in vec3 v_world;
in vec3 v_local;
in vec2 v_uv;
flat in uvec2 v_layer;
in vec3 v_normal;
flat in uint v_flags;
in vec4 v_tint;
in vec4 v_light;
uniform int u_pass;
uniform float u_alpha;
uniform float u_sat;
uniform float u_glow;
uniform float u_detail;
uniform vec4 u_clip;
layout(location = 0) out vec4 o_col;

void main() {
    if (dot(vec4(v_world, 1.0), u_clip) < 0.0) discard;
    bool big = (v_flags & 4u) != 0u;
    vec2 dx = dFdx(v_uv), dy = dFdy(v_uv);
    vec4 tex = texel(v_layer.x, v_uv, dx, dy, big);
    vec3 tint = pow(v_tint.rgb, vec3(2.2));
    vec3 albedo = tex.rgb;
    float alpha = tex.a;
    if (v_layer.y != 65535u) {
        vec4 over = texel(v_layer.y, v_uv, dx, dy, false);
        albedo = mix(albedo, over.rgb * tint, over.a);
    } else if ((v_flags & 2u) == 0u) {
        albedo *= tint;
    }
    alpha *= v_tint.a * u_alpha;
    if (u_pass < 2) {
        if (tex.a < 0.1) discard;
        if (gone(v_tint.a * u_alpha, v_flags, v_local, v_uv)) discard;
    } else if (alpha < 0.004) {
        discard;
    }
    vec3 n = normalize(v_normal);
    bool plant = abs(n.y) > 0.99 && (v_flags & 1u) != 0u && u_pass == 1;
    if (!big && u_detail > 0.5 && (v_flags & 8u) == 0u) {
        n = bumped(n, v_world, v_uv, v_layer.x, 1.6);
    }
    vec3 c;
    float glow = v_light.w * 8.0 * u_glow;
    if ((v_flags & 16u) != 0u) {
        c = albedo * max(glow, 0.6);
        if (u_pass == 2) {
            // Light scattered through a stained pane stays tinted even against a night sky.
            c = mix(c, sqrt(albedo) * 1.24 + 0.19, 0.74);
        }
    } else {
        c = albedo * light_at(v_world, n, v_light, plant ? 1.0 : 0.0);
        vec3 view = normalize(u_eye - v_world);
        bool gloss = (v_flags & 32u) != 0u;
        float rough = mix(gloss ? 0.29 : 0.76, gloss ? 0.15 : 0.46, sqrt(lum(tex.rgb)));
        vec3 h = normalize(u_sun_dir + view);
        float nh = max(dot(n, h), 0.0);
        float a2 = rough * rough * rough * rough;
        float dd = nh * nh * (a2 - 1.0) + 1.0;
        float spec = a2 / (3.14159 * dd * dd);
        float fres = 0.04 + 0.96 * pow(1.0 - max(dot(n, view), 0.0), 5.0);
        c += u_sun_col * spec * fres * max(dot(n, u_sun_dir), 0.0) * sun_shadow(v_world, n) * (gloss ? 0.6 : 0.12);
        if (gloss) {
            vec3 r = reflect(-view, n);
            vec3 sky = mix(u_horizon, u_top, clamp(r.y, 0.0, 1.0));
            c = mix(c, sky * bright(v_light.y) + c * 0.3, fres * 0.55);
        }
        float mask = smoothstep(0.24, 0.80, max(lum(tex.rgb), max(tex.r, tex.b) * 0.73));
        // Subsurface light in the raised letters is strongest on the front.
        if ((v_flags & 128u) != 0u) {
            float facing = max(dot(normalize(v_normal), view), 0.0);
            c += albedo * glow * (0.25 + 0.75 * facing * facing);
        } else {
            c += albedo * glow * mask;
        }
    }
    c = fogged(c, v_world);
    c = mix(vec3(lum(c)), c, u_sat);
    o_col = vec4(c, u_pass >= 2 ? alpha : 1.0);
}
"#;

const SHADOW_FS: &str = r#"
in vec2 v_uv;
in vec3 v_local;
in vec4 v_tint;
uniform float u_alpha;
flat in uvec2 v_layer;
flat in uint v_flags;
uniform highp sampler2DArray u_small0;
uniform highp sampler2DArray u_small1;
uniform highp sampler2DArray u_small2;
uniform highp sampler2DArray u_small3;
uniform highp sampler2DArray u_big;
uniform highp usampler2D u_remap;
uniform int u_per;
void main() {
    if (gone(v_tint.a * u_alpha, v_flags, v_local, v_uv)) discard;
    if ((v_flags & 64u) != 0u) discard;
    vec4 t;
    if ((v_flags & 4u) != 0u) {
        t = texture(u_big, vec3(v_uv, float(v_layer.x)));
    } else {
        uint l = texelFetch(u_remap, ivec2(int(v_layer.x) % 1024, int(v_layer.x) / 1024), 0).x;
        int k = int(l) / u_per;
        vec3 at = vec3(v_uv, float(int(l) - k * u_per));
        if (k == 0) t = textureLod(u_small0, at, 0.0);
        else if (k == 1) t = textureLod(u_small1, at, 0.0);
        else if (k == 2) t = textureLod(u_small2, at, 0.0);
        else t = textureLod(u_small3, at, 0.0);
    }
    if (t.a < 0.5) discard;
}
"#;

const WATER_FS: &str = r#"
in vec3 v_world;
in vec2 v_uv;
flat in uvec2 v_layer;
in vec3 v_normal;
flat in uint v_flags;
in vec4 v_tint;
in vec4 v_light;
uniform float u_alpha;
uniform vec2 u_screen;
uniform float u_mirrored;
uniform vec2 u_depth_range;
uniform sampler2D u_scene;
uniform sampler2D u_scene_depth;
uniform sampler2D u_reflection;
layout(location = 0) out vec4 o_col;

float linear(float z) {
    float n = u_depth_range.x, f = u_depth_range.y;
    return 2.0 * n * f / (f + n - (z * 2.0 - 1.0) * (f - n));
}

float waves(vec2 p) {
    // Capillary ripples ride on three longer gravity waves. Both faces of
    // the surface use the same gradient as the eye passes through it.
    return sin(p.x * 1.3 + u_time * 1.1) * 0.5 + sin(p.y * 1.7 - u_time * 0.9) * 0.5
        + sin((p.x + p.y) * 2.9 + u_time * 1.7) * 0.25
        + sin(dot(p, vec2(-5.3, 10.1)) + u_time * 4.1 + sin(p.y * 3.2)) * 0.083
        + sin(dot(p, vec2(12.1, 4.2)) - u_time * 5.2) * 0.051;
}

void main() {
    vec2 dx = dFdx(v_uv), dy = dFdy(v_uv);
    vec4 tex = texel(v_layer.x, v_uv, dx, dy, false);
    vec3 tint = pow(v_tint.rgb, vec3(2.2));
    vec3 n = normalize(v_normal);
    if (n.y > 0.5) {
        float e = 0.05;
        vec2 p = v_world.xz;
        float h = waves(p);
        float tx = height_at(v_layer.x, fract(v_uv)) * 0.6;
        n = normalize(vec3(-(waves(p + vec2(e, 0.0)) - h) / e * 0.06 - tx * 0.05, 1.0, -(waves(p + vec2(0.0, e)) - h) / e * 0.06));
    }
    vec3 view = normalize(u_eye - v_world);
    bool below = u_under.x > 0.5;
    vec2 screen = gl_FragCoord.xy / u_screen;
    vec2 bend = n.xz * 0.035;
    float ground = linear(texture(u_scene_depth, screen + bend).r);
    float here = linear(gl_FragCoord.z);
    vec2 at = ground < here ? screen : screen + bend;
    float deep = max(linear(texture(u_scene_depth, at).r) - here, 0.0);
    vec3 under = texture(u_scene, at).rgb;
    vec3 absorb = exp(-deep * vec3(0.38, 0.11, 0.07) * 1.4);
    vec3 shallow = tint * light_at(v_world, vec3(0.0, 1.0, 0.0), v_light, 0.0) * 0.25;
    vec3 seen = below ? under : mix(shallow, under * mix(vec3(1.0), tint, 0.35), absorb);
    float cosv = max(dot(n, view), 0.0);
    float fres = 0.02 + 0.98 * pow(1.0 - cosv, 5.0);
    vec3 sky_dir = reflect(-view, n);
    vec3 sky = mix(u_horizon, u_top, clamp(sky_dir.y, 0.0, 1.0)) * bright(v_light.y);
    vec3 mirror = u_mirrored > 0.5 ? texture(u_reflection, screen + n.xz * (below ? 0.24 : 0.058)).rgb : sky;
    if (below) {
        // (From below: the sky only within the window straight up, else the water's own depths.)
        // Water to air, index 1.333. Above the critical angle there is total internal reflection.
        float mu = clamp(dot(-view, n), 0.0, 1.0);
        float window = smoothstep(0.646, 0.677, mu);
        vec3 transmitted = refract(-view, -n, 1.333);
        float caustic = pow(max(dot(transmitted, u_sun_dir), 0.0), 64.0);
        seen = mix(under, sky + u_sun_col * caustic, 0.46);
        mirror = mix(u_fog_col * 0.58, mirror, 0.81) + tex.rgb * tint * 0.1;
        fres = 1.0 - window * (0.98 - 0.98 * pow(1.0-mu, 5.0));
    }
    vec3 c = mix(seen, mirror, clamp(fres, 0.0, 1.0));
    vec3 h = normalize(u_sun_dir + view);
    c += u_sun_col * pow(max(dot(n, h), 0.0), 220.0) * 2.5 * sun_shadow(v_world, vec3(0.0, 1.0, 0.0));
    c += tex.rgb * tint * 0.05;
    c = fogged(c, v_world);
    o_col = vec4(c, 1.0) * u_alpha + vec4(under, 1.0) * (1.0 - u_alpha);
}
"#;

pub(crate) const SCREEN_VS: &str = r#"
out vec2 v_uv;
void main() {
    vec2 p = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
    v_uv = p;
    gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
}
"#;

const SKY_FS: &str = r#"
in vec2 v_uv;
uniform mat4 u_inv_vp;
uniform vec3 u_top;
uniform vec3 u_horizon;
uniform vec3 u_sun_dir;
uniform vec3 u_sun_col;
uniform float u_sun_disc;
uniform float u_moon;
uniform float u_stars;
uniform float u_clouds;
uniform vec3 u_eye;
uniform float u_time;
uniform vec2 u_size;
uniform highp sampler2DArray u_big;
uniform sampler2D u_cloud_tex;
uniform float u_sun_layer;
uniform float u_moon_layer;
layout(location = 0) out vec4 o_col;

vec3 dir_at(vec2 uv) {
    vec4 a = u_inv_vp * vec4(uv * 2.0 - 1.0, -1.0, 1.0);
    vec4 b = u_inv_vp * vec4(uv * 2.0 - 1.0, 1.0, 1.0);
    return normalize(b.xyz / b.w - a.xyz / a.w);
}

/// A square picture (the game's sun or moon) round the way `toward`, `size` wide.
vec4 disc(vec3 d, vec3 toward, float size, float layer) {
    vec3 side = normalize(cross(toward, abs(toward.y) > 0.9 ? vec3(1.0, 0.0, 0.0) : vec3(0.0, 1.0, 0.0)));
    vec3 up = cross(side, toward);
    float along = dot(d, toward);
    if (along <= 0.0) return vec4(0.0);
    vec2 p = vec2(dot(d, side), dot(d, up)) / along / size;
    if (abs(p.x) > 0.5 || abs(p.y) > 0.5) return vec4(0.0);
    return texture(u_big, vec3(p + 0.5, layer));
}

void main() {
    vec3 d = dir_at(v_uv);
    float up = d.y;
    vec3 c = mix(u_horizon, u_top, pow(clamp(up, 0.0, 1.0), 0.55));
    c = mix(c, u_horizon * 0.35, smoothstep(0.0, -0.4, up));
    float toward = max(dot(d, u_sun_dir), 0.0);
    c += u_sun_col * (pow(toward, 12.0) * 0.12 + pow(toward, 200.0) * 0.4) * u_sun_disc;
    if (u_sun_disc > 0.0) {
        vec4 s = disc(d, u_sun_dir, 0.16, u_sun_layer);
        c += s.rgb * s.a * u_sun_col * 1.6 * u_sun_disc;
    }
    if (u_moon > 0.0) {
        vec4 m = disc(d, u_sun_dir, 0.13, u_moon_layer);
        c += m.rgb * m.a * vec3(2.2, 2.3, 2.6) * u_moon;
    }
    if (u_stars > 0.0) {
        vec3 g = d * 420.0;
        vec3 cell = floor(g);
        float h = hash13(cell);
        float star = step(0.9965, h) * smoothstep(0.55, 0.0, length(fract(g) - 0.5));
        float twinkle = 0.65 + 0.35 * sin(u_time * (1.5 + h * 4.0) + h * 40.0);
        c += vec3(1.0, 0.97, 0.9) * star * twinkle * u_stars * 3.0 * smoothstep(-0.1, 0.1, up);
    }
    if (u_clouds > 0.0 && up > 0.02) {
        float t = (192.0 - u_eye.y) / up;
        vec2 p = (u_eye.xz + d.xz * t) / 12.0 + vec2(u_time * 0.04, 0.0);
        float a = texture(u_cloud_tex, p / 256.0 * 1.0).a;
        float fade = smoothstep(900.0, 200.0, t);
        c = mix(c, vec3(0.95, 0.96, 1.0) * (u_sun_col * 0.25 + u_horizon * 0.6), a * 0.8 * fade * u_clouds);
    }
    o_col = vec4(c, 1.0);
}
"#;

const SPRITE_VS: &str = r#"
layout(location = 0) in vec2 a_corner;
layout(location = 1) in vec3 a_at;
layout(location = 2) in float a_size;
layout(location = 3) in float a_spin;
layout(location = 4) in vec4 a_colour;
layout(location = 5) in uvec2 a_layer;
uniform mat4 u_viewproj;
uniform vec3 u_right;
uniform vec3 u_up;
out vec2 v_uv;
out vec4 v_colour;
flat out uvec2 v_layer;
out vec3 v_world;
void main() {
    float c = cos(a_spin), s = sin(a_spin);
    vec2 k = vec2(c * a_corner.x - s * a_corner.y, s * a_corner.x + c * a_corner.y);
    vec3 p = a_at + (u_right * k.x + u_up * k.y) * a_size * 0.5;
    v_uv = a_corner * vec2(0.5, -0.5) + 0.5;
    v_colour = a_colour;
    v_layer = a_layer;
    v_world = p;
    gl_Position = u_viewproj * vec4(p, 1.0);
}
"#;

const SPRITE_FS: &str = r#"
in vec2 v_uv;
in vec4 v_colour;
flat in uvec2 v_layer;
in vec3 v_world;
uniform highp sampler2DArray u_small0;
uniform highp sampler2DArray u_small1;
uniform highp sampler2DArray u_small2;
uniform highp sampler2DArray u_small3;
uniform highp usampler2D u_remap;
uniform int u_per;
uniform vec3 u_eye;
uniform float u_fog;
layout(location = 0) out vec4 o_col;
void main() {
    vec4 t;
    uint l = texelFetch(u_remap, ivec2(int(v_layer.x) % 1024, int(v_layer.x) / 1024), 0).x;
    int k = int(l) / u_per;
    vec3 at = vec3(v_uv, float(int(l) - k * u_per));
    if (k == 0) t = textureLod(u_small0, at, 0.0);
    else if (k == 1) t = textureLod(u_small1, at, 0.0);
    else if (k == 2) t = textureLod(u_small2, at, 0.0);
    else t = textureLod(u_small3, at, 0.0);
    if (t.a < 0.1) discard;
    float a = t.a * v_colour.a;
    float d = length(v_world - u_eye);
    float fog = clamp(exp(-d * u_fog), 0.0, 1.0);
    vec3 c = t.rgb * v_colour.rgb * fog;
    o_col = v_layer.y == 1u ? vec4(c * a, 0.0) : vec4(c * a, a);
}
"#;

const WORD_VS: &str = r#"
uniform mat4 u_viewproj;
uniform vec3 u_at;
uniform vec3 u_right;
uniform vec3 u_up;
out vec2 v_uv;
out vec3 v_world;
void main() {
    vec2 corners[6] = vec2[6](vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(1.0, 1.0), vec2(-1.0, -1.0), vec2(1.0, 1.0), vec2(-1.0, 1.0));
    vec2 k = corners[gl_VertexID];
    vec3 p = u_at + u_right * k.x + u_up * k.y;
    v_uv = vec2(k.x * 0.5 + 0.5, 0.5 - k.y * 0.5);
    v_world = p;
    gl_Position = u_viewproj * vec4(p, 1.0);
}
"#;

const WORD_FS: &str = r#"
in vec2 v_uv;
in vec3 v_world;
uniform sampler2D u_mask;
uniform vec4 u_fill;
uniform vec4 u_halo;
uniform float u_reveal;
uniform float u_crisp;
uniform vec3 u_eye;
uniform float u_iridescence;
uniform float u_fog;
layout(location = 0) out vec4 o_col;
void main() {
    vec2 m = texture(u_mask, v_uv).rg;
    float w = clamp(fwidth(m.g) * 0.52, 0.012, 0.22);
    float ink = u_crisp > 0.5 ? m.r : smoothstep(0.5 - w, 0.5 + w, m.g);
    float written = 1.0 - smoothstep(u_reveal * 1.08 - 0.08, u_reveal * 1.08 - 0.04, v_uv.x);
    float front = (1.0 - smoothstep(0.0, 0.06, abs(v_uv.x - u_reveal * 1.08 + 0.06))) * step(u_reveal, 0.999);
    float alpha = u_fill.a * written;
    if (alpha * m.g < 0.001 && ink * alpha < 0.001) discard;
    vec3 enamel = 0.63 + 0.44 * cos(6.283 * (v_uv.x + vec3(0.0, -0.37, 0.28)));
    vec3 fill = mix(u_fill.rgb, enamel, u_iridescence);
    float rim = smoothstep(0.255 - w, 0.35 + w, m.g) * (1.0 - ink) * step(0.001, u_halo.a);
    float halo = pow(smoothstep(0.0, 0.45, m.g), 3.0) * (1.0 - ink);
    vec3 c = vec3(0.028,0.005,0.037) * rim * alpha + fill * ink * alpha * (1.0 + 1.5 * front) + u_halo.rgb * halo * u_halo.a * written;
    float fog = exp(-length(v_world - u_eye) * u_fog * 0.36);
    o_col = vec4(c * fog, (ink + 0.98 * rim) * alpha * fog);
}
"#;

const BEAMS_FS: &str = r#"
in vec2 v_uv;
uniform highp sampler2DShadow u_shadow_map;
uniform sampler2D u_depth;
uniform mat4 u_inv_vp;
uniform mat4 u_shadow_vp;
uniform vec3 u_eye;
uniform vec3 u_sun_dir;
uniform vec3 u_sun_col;
uniform float u_density;
uniform float u_time;
uniform int u_steps;
uniform vec2 u_under;
layout(location = 0) out vec4 o_col;

float phase(float c, float g) { return (1.0 - g * g) / (12.566 * pow(1.0 + g * g - 2.0 * g * c, 1.5)); }

void main() {
    float z = texture(u_depth, v_uv).r;
    vec4 p = u_inv_vp * vec4(v_uv * 2.0 - 1.0, z * 2.0 - 1.0, 1.0);
    vec3 end = p.xyz / p.w;
    vec3 ray = end - u_eye;
    float dist = min(length(ray), 110.0);
    vec3 dir = ray / max(length(ray), 1e-4);
    float step_len = dist / float(u_steps);
    float jitter = ign(gl_FragCoord.xy + vec2(u_time * 61.0, u_time * 37.0));
    float c = dot(dir, u_sun_dir);
    float ph = phase(c, 0.72) * 0.75 + phase(c, -0.1) * 0.25;
    float lit = 0.0, through = 1.0;
    for (int i = 0; i < 48; i++) {
        if (i >= u_steps) break;
        vec3 q = u_eye + dir * (float(i) + jitter) * step_len;
        vec4 s = u_shadow_vp * vec4(q, 1.0);
        vec3 k = s.xyz / s.w * 0.5 + 0.5;
        float sun = (k.x > 0.0 && k.x < 1.0 && k.y > 0.0 && k.y < 1.0 && k.z < 1.0) ? texture(u_shadow_map, vec3(k.xy, k.z - 0.001)) : 1.0;
        if (u_under.x > 0.5) {
            // Trace back to the rippling surface. Caustics at the same
            // intersection light successive points along a submerged shaft.
            vec2 surface = q.xz + u_sun_dir.xz * max(u_under.y - q.y, 0.0) / max(u_sun_dir.y, 0.14);
            vec2 a = surface * vec2(0.84, 0.57) + u_time * vec2(0.59,-0.43);
            float stripe = sin(2.1 * a.x + sin(a.y)) + 0.68 * sin(3.2 * a.y + a.x);
            sun *= q.y > u_under.y ? 0.0 : 0.28 + 3.8 * smoothstep(0.66, 1.68, stripe);
        }
        lit += sun * through * step_len;
        through *= exp(-u_density * step_len * 0.6);
    }
    o_col = vec4(u_sun_col * ph * u_density * lit, 1.0);
}
"#;

pub(crate) const DOWN_FS: &str = r#"
in vec2 v_uv;
uniform sampler2D u_src;
uniform vec2 u_px;
uniform float u_first;
layout(location = 0) out vec4 o_col;
vec3 at(vec2 o) { return texture(u_src, v_uv + o * u_px).rgb; }
vec3 knee(vec3 c) {
    float b = max(c.r, max(c.g, c.b));
    float soft = clamp(b - 0.8, 0.0, 1.0);
    soft = soft * soft * 0.5;
    float k = max(soft, b - 1.0) / max(b, 1e-4);
    return c * k;
}
void main() {
    vec3 a = at(vec2(-2.0, -2.0)), b = at(vec2(0.0, -2.0)), c = at(vec2(2.0, -2.0));
    vec3 d = at(vec2(-1.0, -1.0)), e = at(vec2(1.0, -1.0));
    vec3 f = at(vec2(-2.0, 0.0)), g = at(vec2(0.0, 0.0)), h = at(vec2(2.0, 0.0));
    vec3 i = at(vec2(-1.0, 1.0)), j = at(vec2(1.0, 1.0));
    vec3 k = at(vec2(-2.0, 2.0)), l = at(vec2(0.0, 2.0)), m = at(vec2(2.0, 2.0));
    vec3 s = (d + e + i + j) * 0.125 + (a + b + f + g) * 0.03125 + (b + c + g + h) * 0.03125 + (f + g + k + l) * 0.03125 + (g + h + l + m) * 0.03125;
    if (u_first > 0.5) s = knee(min(s, vec3(64.0)));
    o_col = vec4(s, 1.0);
}
"#;

pub(crate) const UP_FS: &str = r#"
in vec2 v_uv;
uniform sampler2D u_src;
uniform vec2 u_px;
layout(location = 0) out vec4 o_col;
void main() {
    vec3 s = texture(u_src, v_uv).rgb * 4.0;
    s += (texture(u_src, v_uv + vec2(u_px.x, 0.0)).rgb + texture(u_src, v_uv - vec2(u_px.x, 0.0)).rgb + texture(u_src, v_uv + vec2(0.0, u_px.y)).rgb + texture(u_src, v_uv - vec2(0.0, u_px.y)).rgb) * 2.0;
    s += texture(u_src, v_uv + u_px).rgb + texture(u_src, v_uv - u_px).rgb + texture(u_src, v_uv + vec2(u_px.x, -u_px.y)).rgb + texture(u_src, v_uv + vec2(-u_px.x, u_px.y)).rgb;
    o_col = vec4(s / 16.0, 1.0);
}
"#;

const DOF_FS: &str = r#"
in vec2 v_uv;
uniform sampler2D u_src;
uniform sampler2D u_depth;
uniform vec2 u_px;
uniform vec2 u_depth_range;
uniform vec2 u_focus;
layout(location = 0) out vec4 o_col;
float linear(float z) {
    float n = u_depth_range.x, f = u_depth_range.y;
    return 2.0 * n * f / (f + n - (z * 2.0 - 1.0) * (f - n));
}
float coc(vec2 uv) {
    float d = linear(texture(u_depth, uv).r);
    return clamp(abs(d - u_focus.x) / max(d, 0.1) * u_focus.y, 0.0, 1.0);
}
void main() {
    float here = coc(v_uv);
    vec3 sum = vec3(0.0);
    float weight = 0.0;
    float radius = 0.006 / u_px.y;
    for (int i = 0; i < 32; i++) {
        float r = sqrt((float(i) + 0.5) / 32.0);
        float a = float(i) * 2.39996;
        vec2 o = vec2(cos(a), sin(a)) * r * radius * u_px * 2.0;
        float c = coc(v_uv + o);
        float w = smoothstep(r - 0.15, r, max(c, here * 0.6));
        sum += texture(u_src, v_uv + o).rgb * w;
        weight += w;
    }
    o_col = vec4(weight > 0.0 ? sum / weight : texture(u_src, v_uv).rgb, here);
}
"#;

const FINAL_FS: &str = r#"
in vec2 v_uv;
uniform sampler2D u_hdr;
uniform sampler2D u_bloom;
uniform sampler2D u_beams;
uniform sampler2D u_blur;
uniform sampler2D u_depth;
uniform float u_exposure;
uniform float u_bloom_amount;
uniform float u_beams_on;
uniform float u_dof_on;
uniform vec2 u_depth_range;
uniform vec2 u_focus;
uniform float u_sat;
uniform float u_contrast;
uniform vec3 u_tint;
uniform vec3 u_lift;
uniform float u_vignette;
uniform vec4 u_flash;
uniform float u_fade;
uniform float u_grain;
uniform float u_time;
uniform vec2 u_under;
uniform vec3 u_eye;
layout(location = 0) out vec4 o_col;

float linear(float z) {
    float n = u_depth_range.x, f = u_depth_range.y;
    return 2.0 * n * f / (f + n - (z * 2.0 - 1.0) * (f - n));
}

// (Stephen Hill's fit of ACES: the film's tone curve.)
vec3 aces(vec3 c) {
    mat3 a = mat3(0.59719, 0.07600, 0.02840, 0.35458, 0.90834, 0.13383, 0.04823, 0.01566, 0.83777);
    mat3 b = mat3(1.60475, -0.10208, -0.00327, -0.53108, 1.10813, -0.07276, -0.07367, -0.00605, 1.07602);
    c = a * c;
    vec3 x = (c * (c + 0.0245786) - 0.000090537) / (c * (0.983729 * c + 0.4329510) + 0.238081);
    return clamp(b * x, 0.0, 1.0);
}

void main() {
    vec3 c = texture(u_hdr, v_uv).rgb;
    if (u_dof_on > 0.5) {
        vec4 b = texture(u_blur, v_uv);
        float d = linear(texture(u_depth, v_uv).r);
        float k = clamp(abs(d - u_focus.x) / max(d, 0.1) * u_focus.y, 0.0, 1.0);
        c = mix(c, b.rgb, smoothstep(0.13, 0.62, k));
    }
    if (u_beams_on > 0.5) c += texture(u_beams, v_uv).rgb;
    c += texture(u_bloom, v_uv).rgb * u_bloom_amount;
    if (u_under.x > 0.5 && u_eye.y < u_under.y) c = mix(c, c * vec3(0.55, 0.85, 1.0), 0.5);
    c *= u_exposure;
    c = c * u_tint + u_lift;
    c += u_flash.rgb * u_flash.a;
    c = aces(c);
    c = mix(vec3(lum(c)), c, u_sat);
    c = clamp((c - 0.5) * u_contrast + 0.5, 0.0, 1.0);
    float v = length(v_uv - 0.5) * 1.41;
    c *= mix(1.0, smoothstep(1.15, 0.35, v), u_vignette);
    c *= 1.0 - u_fade;
    c = pow(c, vec3(1.0 / 2.2));
    c += (hash12(gl_FragCoord.xy + u_time * 97.0) - 0.5) * u_grain / 255.0 * 3.0;
    o_col = vec4(c, lum(c));
}
"#;

// (FXAA 3.11, its quality preset 12, after Timothy Lottes.)
const FXAA_FS: &str = r#"
in vec2 v_uv;
uniform sampler2D u_src;
uniform vec2 u_px;
layout(location = 0) out vec4 o_col;
float luma(vec2 p) { return texture(u_src, p).a; }
void main() {
    vec2 p = v_uv;
    float m = luma(p), n = luma(p + vec2(0.0, u_px.y)), s = luma(p - vec2(0.0, u_px.y)), e = luma(p + vec2(u_px.x, 0.0)), w = luma(p - vec2(u_px.x, 0.0));
    float hi = max(max(n, s), max(e, max(w, m))), lo = min(min(n, s), min(e, min(w, m)));
    float range = hi - lo;
    if (range < max(0.0312, hi * 0.125)) { o_col = vec4(texture(u_src, p).rgb, 1.0); return; }
    float ne = luma(p + u_px), nw = luma(p + vec2(-u_px.x, u_px.y)), se = luma(p + vec2(u_px.x, -u_px.y)), sw = luma(p - u_px);
    float horiz = abs(n + s - 2.0 * m) * 2.0 + abs(ne + se - 2.0 * e) + abs(nw + sw - 2.0 * w);
    float vert = abs(e + w - 2.0 * m) * 2.0 + abs(ne + nw - 2.0 * n) + abs(se + sw - 2.0 * s);
    bool is_h = horiz >= vert;
    float a = is_h ? s : w, b = is_h ? n : e;
    float ga = abs(a - m), gb = abs(b - m);
    float step_len = is_h ? u_px.y : u_px.x;
    float lm;
    if (ga >= gb) { step_len = -step_len; lm = (a + m) * 0.5; } else { lm = (b + m) * 0.5; }
    float grad = max(ga, gb) * 0.25;
    vec2 at = p;
    if (is_h) at.y += step_len * 0.5; else at.x += step_len * 0.5;
    vec2 off = is_h ? vec2(u_px.x, 0.0) : vec2(0.0, u_px.y);
    vec2 p1 = at - off, p2 = at + off;
    float e1 = luma(p1) - lm, e2 = luma(p2) - lm;
    bool d1 = abs(e1) >= grad, d2 = abs(e2) >= grad;
    for (int i = 0; i < 10; i++) {
        if (d1 && d2) break;
        float q = i < 3 ? 1.0 : (i < 6 ? 1.5 : 2.0);
        if (!d1) { p1 -= off * q; e1 = luma(p1) - lm; d1 = abs(e1) >= grad; }
        if (!d2) { p2 += off * q; e2 = luma(p2) - lm; d2 = abs(e2) >= grad; }
    }
    float dist1 = is_h ? p.x - p1.x : p.y - p1.y;
    float dist2 = is_h ? p2.x - p.x : p2.y - p.y;
    bool near1 = dist1 < dist2;
    float dist = min(dist1, dist2);
    float span = dist1 + dist2;
    float offset = -dist / span + 0.5;
    bool lower = m < lm;
    bool right = ((near1 ? e1 : e2) < 0.0) != lower;
    float final_off = right ? offset : 0.0;
    float avg = (2.0 * (n + s + e + w) + ne + nw + se + sw) / 12.0;
    float sub = clamp(abs(avg - m) / range, 0.0, 1.0);
    sub = smoothstep(0.0, 1.0, sub);
    final_off = max(final_off, sub * sub * 0.75);
    vec2 q = p;
    if (is_h) q.y += final_off * step_len; else q.x += final_off * step_len;
    o_col = vec4(texture(u_src, q).rgb, 1.0);
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_eye_sees_what_lies_before_it_and_not_what_lies_behind() {
        let c = Camera { eye: [0.0, 0.0, 0.0], at: [0.0, 0.0, -10.0], up: [0.0, 1.0, 0.0], fov: 1.0, near: 0.1, far: 100.0 };
        let vp = view_projection(&c, 1.6);
        assert!(visible(&vp, &Affine::ID, [-1.0, -1.0, -6.0], [1.0, 1.0, -5.0]));
        assert!(!visible(&vp, &Affine::ID, [-1.0, -1.0, 5.0], [1.0, 1.0, 6.0]));
        assert!(!visible(&vp, &Affine::ID, [40.0, -1.0, -6.0], [41.0, 1.0, -5.0]));
    }

    #[test]
    fn a_matrix_and_its_inverse_undo_each_other() {
        let c = Camera { eye: [3.0, 4.0, 5.0], at: [0.0, 1.0, 0.0], up: [0.0, 1.0, 0.0], fov: 0.9, near: 0.1, far: 300.0 };
        let vp = view_projection(&c, 1.78);
        let id = mul(&vp, &invert(&vp));
        for (k, v) in id.iter().enumerate() {
            assert!((v - if k % 5 == 0 { 1.0 } else { 0.0 }).abs() < 1e-3, "{k}: {v}");
        }
    }

    #[test]
    fn names_of_the_same_things_are_the_same() {
        assert_eq!(id_of(&["word", "fairy"]), id_of(&["word", "fairy"]));
        assert_ne!(id_of(&["ab", "c"]), id_of(&["a", "bc"]));
    }
}
