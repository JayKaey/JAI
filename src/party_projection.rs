//! A party window and an export run on separate GL threads. Each keeps its
//! own programs and framebuffers until the show closes.
use super::{world, Cx, Rect};
use crate::mc_render::{Fbo, Program, Target};
use eframe::{
    egui, egui_glow,
    glow::{self, HasContext},
};
use std::{cell::RefCell, sync::Arc, thread::LocalKey};

pub trait Renderer: Sized + 'static {
    type Shot: Copy + Send + Sync + 'static;
    unsafe fn new(gl: &glow::Context) -> Result<Self, String>;
    unsafe fn draw(&mut self, gl: &glow::Context, target: Target, shot: Self::Shot) -> Result<(), String>;
    unsafe fn free(self, gl: &glow::Context);
}

pub type Slot<R> = RefCell<Option<Result<R, ()>>>;
pub struct Projector<R: Renderer>(pub &'static LocalKey<Slot<R>>);

impl<R: Renderer> Projector<R> {
    pub fn allocated(&self) -> bool {
        self.0.with_borrow(Option::is_some)
    }

    pub fn failed(&self) -> bool {
        self.0.with_borrow(|slot| matches!(slot, Some(Err(()))))
    }

    pub fn release(&self, gl: &glow::Context) {
        if let Some(Ok(renderer)) = self.0.take() {
            unsafe { renderer.free(gl) }
        }
    }

    pub fn project(&self, cx: &mut Cx, shot: R::Shot) {
        if self.failed() {
            return;
        }
        let state = self.0;
        let rect = Rect::from_center_size(cx.mid, cx.half * 2. * cx.u);
        let callback = egui_glow::CallbackFn::new(move |info, painter| {
            let gl = painter.gl();
            let drawn = world::with_target(gl, &info, |target| {
                // SAFETY: the painter has made this thread's context current.
                state.with_borrow_mut(|slot| unsafe {
                    if slot.is_none() {
                        *slot = Some(Ok(R::new(gl)?));
                    }
                    if let Some(Ok(renderer)) = slot {
                        renderer.draw(gl, target, shot)?;
                    }
                    Ok(())
                })
            });
            if let Err(e) = drawn {
                tracing::warn!("[party] Projection unavailable: {e}");
                Self(state).release(gl);
                state.set(Some(Err(())));
            }
        });
        cx.out.under.push(egui::Shape::Callback(egui::PaintCallback { rect, callback: Arc::new(callback) }));
    }
}

pub unsafe fn programs<const N: usize>(gl: &glow::Context, sources: [(&str, &str); N]) -> Result<[Program; N], String> {
    let header =
        if gl.version().is_embedded { "#version 300 es\nprecision highp float;\nprecision highp int;\n" } else { "#version 330 core\n" };
    let mut built = Vec::with_capacity(N);
    for (vs, fs) in sources {
        match Program::new(gl, header, vs, fs) {
            Ok(p) => built.push(p),
            Err(e) => {
                for p in built {
                    gl.delete_program(p.id);
                }
                return Err(e);
            }
        }
    }
    Ok(built.try_into().unwrap_or_else(|_| unreachable!()))
}

pub struct Pictures {
    pub scene: Fbo,
    pub pyramid: Vec<Fbo>,
}

impl Pictures {
    pub unsafe fn sized<'a>(gl: &glow::Context, current: &'a mut Option<Self>, size: [i32; 2]) -> Result<&'a Self, String> {
        if current.as_ref().is_none_or(|p| p.scene.size != size) {
            if let Some(old) = current.take() {
                old.free(gl);
            }
            *current = Some(Self::new(gl, size)?);
        }
        Ok(current.as_ref().unwrap())
    }

    pub unsafe fn free(self, gl: &glow::Context) {
        self.scene.free(gl);
        for f in self.pyramid {
            f.free(gl);
        }
    }

    unsafe fn new(gl: &glow::Context, size: [i32; 2]) -> Result<Self, String> {
        let format = (glow::RGBA16F as i32, glow::RGBA, glow::HALF_FLOAT);
        let mut p = Self { scene: Fbo::new(gl, size, format, true)?, pyramid: Vec::new() };
        for level in 1..=6 {
            match Fbo::new(gl, size.map(|x| (x >> level).max(1)), format, false) {
                Ok(fbo) => p.pyramid.push(fbo),
                Err(e) => {
                    p.free(gl);
                    return Err(e);
                }
            }
        }
        Ok(p)
    }
}
