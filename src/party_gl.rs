//! An export has a separate GL context and framebuffer on its own thread.
//! No shared objects, readback of a real window or dependency on its visibility.
use egui_glow::glow;
use glutin::config::ConfigTemplateBuilder;
use glutin::context::{ContextApi, ContextAttributesBuilder, PossiblyCurrentGlContext, Version};
use glutin::display::GlDisplay;
use std::sync::Arc;

const UNAVAILABLE: &str = "I couldn't open a private OpenGL 3.3 context to render the video.";

fn attributes() -> ContextAttributesBuilder {
    ContextAttributesBuilder::new().with_context_api(ContextApi::OpenGl(Some(Version::new(3, 3))))
}

#[cfg(target_os = "linux")]
pub(crate) fn render(draw: impl FnOnce(Arc<glow::Context>) -> Result<(), String>) -> Result<(), String> {
    use glutin::api::egl::{device::Device, display::Display};
    use glutin::config::ConfigSurfaceTypes;
    for device in Device::query_devices().into_iter().flatten() {
        // SAFETY: the display, context and its loaded functions live and run
        // exclusively on this worker. No window handle or drawable is shared.
        unsafe {
            let Ok(display) = Display::with_device(&device, None) else { continue };
            let template = ConfigTemplateBuilder::new().with_alpha_size(8).with_surface_type(ConfigSurfaceTypes::empty()).build();
            let Ok(mut configs) = display.find_configs(template) else { continue };
            let Some(config) = configs.next() else { continue };
            let Ok(new) = display.create_context(&config, &attributes().build(None)) else { continue };
            let Ok(current) = new.make_current_surfaceless() else { continue };
            // An X11 HUD on NVIDIA can leave EGL reporting success with no
            // current context. Loading glow there panics while reading GL_VERSION.
            if !current.is_current() {
                if std::env::var_os("DISPLAY").is_some() { break; }
                continue;
            }
            let gl = glow::Context::from_loader_function_cstr(|s| display.get_proc_address(s));
            let result = draw(Arc::new(gl));
            let _ = current.make_not_current();
            return result;
        }
    }
    render_glx(draw)
}

#[cfg(target_os = "linux")]
fn render_glx(draw: impl FnOnce(Arc<glow::Context>) -> Result<(), String>) -> Result<(), String> {
    use glutin::api::glx::display::Display;
    use glutin::config::ConfigSurfaceTypes;
    use glutin::context::NotCurrentGlContext;
    use glutin::surface::{PbufferSurface, SurfaceAttributesBuilder};
    use raw_window_handle::{RawDisplayHandle, XlibDisplayHandle};
    use std::{num::NonZeroU32, ptr::NonNull, sync::Once};
    use x11_dl::xlib;

    struct Connection(xlib::Xlib, NonNull<xlib::Display>);
    impl Drop for Connection {
        fn drop(&mut self) {
            // SAFETY: the display and all its GL objects have gone out of scope.
            unsafe { (self.0.XCloseDisplay)(self.1.as_ptr()) };
        }
    }

    // SAFETY: this worker owns the X connection. The pixel buffer is private,
    // never mapped and kept alive until its context has been released.
    unsafe {
        let x = xlib::Xlib::open().map_err(|_| UNAVAILABLE)?;
        let ptr = NonNull::new((x.XOpenDisplay)(std::ptr::null())).ok_or(UNAVAILABLE)?;
        let connection = Connection(x, ptr);
        let screen = (connection.0.XDefaultScreen)(ptr.as_ptr());
        let raw = RawDisplayHandle::Xlib(XlibDisplayHandle::new(Some(ptr.cast()), screen));
        let display = Display::new(raw, Box::new(|hook| {
            static ONCE: Once = Once::new();
            ONCE.call_once(|| winit::platform::x11::register_xlib_error_hook(hook));
        })).map_err(|_| UNAVAILABLE)?;
        let template = ConfigTemplateBuilder::new().with_alpha_size(8).with_surface_type(ConfigSurfaceTypes::PBUFFER).build();
        let config = display.find_configs(template).map_err(|_| UNAVAILABLE)?.next().ok_or(UNAVAILABLE)?;
        let surface = SurfaceAttributesBuilder::<PbufferSurface>::new().build(NonZeroU32::MIN, NonZeroU32::MIN);
        let surface = display.create_pbuffer_surface(&config, &surface).map_err(|_| UNAVAILABLE)?;
        let new = display.create_context(&config, &attributes().build(None)).map_err(|_| UNAVAILABLE)?;
        let current = new.make_current(&surface).map_err(|_| UNAVAILABLE)?;
        if !current.is_current() {
            return Err(UNAVAILABLE.into());
        }
        let gl = glow::Context::from_loader_function_cstr(|s| display.get_proc_address(s));
        let result = draw(Arc::new(gl));
        let _ = current.make_not_current();
        result
    }
}

#[cfg(windows)]
pub(crate) fn render(draw: impl FnOnce(Arc<glow::Context>) -> Result<(), String>) -> Result<(), String> {
    use glutin::api::wgl::display::Display;
    use glutin::context::NotCurrentGlContext;
    use glutin::surface::{SurfaceAttributesBuilder, WindowSurface};
    use raw_window_handle::{RawDisplayHandle, RawWindowHandle, Win32WindowHandle, WindowsDisplayHandle};
    use std::num::NonZeroIsize;
    use windows::core::w;
    use windows::Win32::Foundation::{HINSTANCE, HWND};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP};

    // WGL needs a native DC. This 1x1 window is never shown or activated.
    struct Hidden(HWND);
    impl Drop for Hidden {
        fn drop(&mut self) {
            unsafe {
                let _ = DestroyWindow(self.0);
            }
        }
    }
    // SAFETY: the hidden window outlives the surface and context on this
    // thread. Only the private framebuffer is rendered. SwapBuffers is never called.
    unsafe {
        let instance = HINSTANCE(GetModuleHandleW(None).map_err(|_| UNAVAILABLE)?.0);
        let hwnd = Hidden(CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, w!("STATIC"), w!(""), WS_POPUP, 0, 0, 1, 1, None, None, instance, None));
        let mut handle = Win32WindowHandle::new(NonZeroIsize::new(hwnd.0 .0).ok_or(UNAVAILABLE)?);
        handle.hinstance = NonZeroIsize::new(instance.0);
        let win = RawWindowHandle::Win32(handle);
        let display = Display::new(RawDisplayHandle::Windows(WindowsDisplayHandle::new()), Some(win)).map_err(|_| UNAVAILABLE)?;
        let template = ConfigTemplateBuilder::new().compatible_with_native_window(win).build();
        let config = display.find_configs(template).map_err(|_| UNAVAILABLE)?.next().ok_or(UNAVAILABLE)?;
        let attrs = SurfaceAttributesBuilder::<WindowSurface>::new().build(win, 1.try_into().unwrap(), 1.try_into().unwrap());
        let surface = display.create_window_surface(&config, &attrs).map_err(|_| UNAVAILABLE)?;
        let ctx = display.create_context(&config, &attributes().build(Some(win))).map_err(|_| UNAVAILABLE)?;
        let current = ctx.make_current(&surface).map_err(|_| UNAVAILABLE)?;
        let gl = glow::Context::from_loader_function_cstr(|s| display.get_proc_address(s));
        let result = draw(Arc::new(gl));
        let _ = current.make_not_current();
        result
    }
}
