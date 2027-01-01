//! J.A.I. inside his app on an iPhone or iPad (`ios/`): all of him runs in the app itself, for when there is no line to the PC
//! (Sir, 2027-01-01: "All windows and so should work offline too"). The app hears, speaks and shows his page; he serves that
//! page on the phone's own address as he does on a PC, and draws his windows for it. An app on a phone starts no programs, so
//! his language engine is a part of it.

use egui_glow::glow;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use serde_json::{json, Value};
use std::ffi::{c_char, c_int, CString, OsString};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

#[link(name = "OpenGLES", kind = "framework")]
extern "C" {}

/// What he draws a window of his on, on a thread of its own: a picture in the graphics card that no screen shows.
pub(crate) fn render(draw: impl FnOnce(Arc<glow::Context>) -> Result<(), String>) -> Result<(), String> {
    const ES_3: usize = 3;
    // SAFETY: Apple's own class and messages. The context is this thread's alone: it is current here until it is let go.
    unsafe {
        let new: *mut AnyObject = msg_send![class!(EAGLContext), alloc];
        let context: *mut AnyObject = msg_send![new, initWithAPI: ES_3];
        if context.is_null() {
            return Err("This phone draws no such picture.".into());
        }
        let current: bool = msg_send![class!(EAGLContext), setCurrentContext: context];
        let result = if current {
            let gl = glow::Context::from_loader_function_cstr(|name| libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr()).cast_const());
            draw(Arc::new(gl))
        } else {
            Err("The phone's graphics are taken.".to_string())
        };
        let none: *mut AnyObject = std::ptr::null_mut();
        let _: bool = msg_send![class!(EAGLContext), setCurrentContext: none];
        let _: () = msg_send![context, release];
        result
    }
}

/// Whether the app is in front. (iOS ends one whose drawing goes on behind another.)
static FRONT: Mutex<bool> = Mutex::new(true);

/// Whether the app is in front now.
pub(crate) fn is_front() -> bool {
    *FRONT.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Held while he draws a frame; None: not now.
pub(crate) fn draws() -> Option<MutexGuard<'static, bool>> {
    Some(FRONT.lock().unwrap_or_else(PoisonError::into_inner)).filter(|front| **front)
}

/// The app comes to the front, or leaves it: a frame that is being drawn is finished first.
pub fn in_front(is: bool) {
    // (A view that waits for something to change lets go of it.)
    crate::gui::far::wakes();
    *FRONT.lock().unwrap_or_else(PoisonError::into_inner) = is;
}

/// Where the app's own libraries lie (`Frameworks`).
static BROUGHT: OnceLock<PathBuf> = OnceLock::new();

/// Starts his language engine on a thread of its own, once: it stays for as long as the app does.
pub(crate) fn start_engine(args: Vec<OsString>) -> Result<(), String> {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if ONCE.swap(true, std::sync::atomic::Ordering::AcqRel) {
        return Ok(());
    }
    // (A library of its own: it and Whisper each bring another ggml, which one program can't hold.)
    let file = BROUGHT.get().ok_or("the app has no engine")?.join("JaiEngine.framework/JaiEngine");
    // SAFETY: llama.cpp's server as the function its own program calls; the library is never let go.
    let engine = unsafe { libloading::os::unix::Library::new(&file) }.map_err(|e| e.to_string())?;
    type Main = unsafe extern "C" fn(c_int, *mut *mut c_char) -> c_int;
    // SAFETY: as above.
    let engine_main = *unsafe { engine.get::<Main>(b"jai_engine\0") }.map_err(|e| e.to_string())?;
    std::mem::forget(engine);
    std::thread::Builder::new()
        .name("jai-engine".into())
        .stack_size(8 * 1024 * 1024)
        .spawn(move || {
            let words: Vec<CString> = std::iter::once("llama-server".into()).chain(args.iter().map(|a| a.to_string_lossy().into_owned())).filter_map(|word| CString::new(word).ok()).collect();
            let mut pointers: Vec<*mut c_char> = words.iter().map(|word| word.as_ptr().cast_mut()).chain([std::ptr::null_mut()]).collect();
            // SAFETY: the words live as long as this thread, and the last pointer is null, as a program's are.
            let end = unsafe { engine_main(words.len() as c_int, pointers.as_mut_ptr()) };
            tracing::warn!("[LLM] The engine inside ended ({end})");
        })
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Starts him in the app's folder `home`, with his page on the phone's own address at `port` for whoever has the key. `brought`:
/// the app's own libraries, his engine and eSpeak NG with its data. It returns when he has shut down.
pub fn inside(home: &Path, brought: &Path, port: u16, key: &str) -> Result<(), String> {
    std::fs::create_dir_all(home).and_then(|()| std::env::set_current_dir(home)).map_err(|e| e.to_string())?;
    let _ = BROUGHT.set(brought.to_path_buf());
    let mut settings: Value = std::fs::read(crate::config::CONFIG_FILE).ok().and_then(|file| serde_json::from_slice(&file).ok()).unwrap_or_else(|| json!({}));
    // (What the phone took along from the PC since he was here last.)
    let along = Path::new("taken_along.bin");
    if let Ok(package) = std::fs::read(along) {
        match crate::phone_self::unpack(&package, Path::new("jai_memory.db")) {
            Ok(his) => {
                for (name, value) in his.as_object().into_iter().flatten() {
                    settings[name] = value.clone();
                }
            }
            Err(why) => tracing::warn!("[INSIDE] What came from the PC is not whole: {why}"),
        }
        let _ = std::fs::remove_file(along);
    }
    settings["satellite"] = json!({ "enabled": true, "port": port, "https": false, "worldwide_enabled": false, "token": key });
    // (Settings that say no version are taken for very old ones, whose keys are thrown away.)
    if settings["config_version"].is_null() {
        settings["config_version"] = json!(crate::config::CONFIG_VERSION);
    }
    for (name, value) in [("startup_greeting", json!(false)), ("num_ctx", json!(4096)), ("whisper_gpu", json!(false)), ("proactive_alerts", json!(false)), ("main_pc", json!("")), ("espeak_path", json!(brought.join("espeak-ng.framework/espeak-ng")))] {
        settings[name] = value;
    }
    std::fs::write(crate::config::CONFIG_FILE, settings.to_string()).map_err(|e| e.to_string())?;
    crate::run();
    Ok(())
}

/// What he is started with.
pub(crate) fn args() -> Vec<String> {
    ["--headless", "--no-mic", "--quiet-restart"].map(String::from).to_vec()
}
