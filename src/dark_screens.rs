//! One monitor dark while the others stay lit ("turn off the left monitor"). Neither KDE nor
//! Windows switches the light of one alone: a black window lies over it, and its brightness goes
//! down as far as it can. His word brings it back, and so does a click on it.

use crate::kit_screen::ddc;
use crate::monitors::Monitor;
use eframe::egui::{self, pos2, vec2, Color32, CursorIcon, ViewportBuilder, ViewportClass, ViewportId};
use serde_json::{json, Value};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub const TITLE: &str = "J.A.I. dark screen";
/// Under it he keeps how bright each was: one that was dark when he ended is lit when he starts.
const KEPT: &str = "dark_screen";

struct Dark {
    monitor: Monitor,
    /// Since when its window is asked for.
    since: Option<Instant>,
    dressed: bool,
}

impl Dark {
    fn new(monitor: Monitor) -> Self {
        Self { monitor, since: None, dressed: false }
    }
}

static DARK: Mutex<Vec<Dark>> = Mutex::new(Vec::new());
/// One order or click at a time: setting a brightness takes up to a second.
static AT_WORK: Mutex<()> = Mutex::new(());

fn dark() -> MutexGuard<'static, Vec<Dark>> {
    DARK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether this one is dark.
pub fn is(monitor: &Monitor) -> bool {
    dark().iter().any(|d| d.monitor.name == monitor.name)
}

/// These go dark.
pub fn darken(monitors: Vec<Monitor>) {
    let _one = AT_WORK.lock().unwrap_or_else(|e| e.into_inner());
    let monitors: Vec<Monitor> = monitors.into_iter().filter(|m| !is(m)).collect();
    let numbers: Vec<usize> = monitors.iter().map(|m| m.index).collect();
    let names: Vec<String> = monitors.iter().map(|m| m.name.clone()).collect();
    dark().extend(monitors.into_iter().map(Dark::new));
    crate::gui::sync_windows();
    for (number, done) in ddc::set(&numbers, |_| 0) {
        let name = numbers.iter().zip(&names).find(|(n, _)| **n == number).map(|(_, name)| name);
        // (What is kept already it could not be given back: that is how bright it was.)
        if let (Some(name), Ok((before, _)), true) = (name, done, name.is_some_and(|name| crate::kit::get(KEPT, name).is_none())) {
            let _ = crate::kit::put(KEPT, name, &json!({ "level": before }));
        }
    }
}

/// For his next start (`goes_on`): he lights them as he quits, and they go dark again.
pub fn stands() -> Option<Value> {
    let names: Vec<String> = dark().iter().map(|d| d.monitor.name.clone()).collect();
    (!names.is_empty()).then(|| json!(names))
}

pub fn take_up(was: Value) {
    let names: Vec<String> = serde_json::from_value(was).unwrap_or_default();
    tokio::task::spawn_blocking(move || darken(crate::monitors::list().into_iter().filter(|m| names.contains(&m.name)).collect()));
}

/// These are lit again, as bright as they were.
pub fn light(names: &[String]) {
    let _one = AT_WORK.lock().unwrap_or_else(|e| e.into_inner());
    dark().retain(|d| !names.contains(&d.monitor.name));
    crate::gui::sync_windows();
    let there = crate::monitors::list();
    for (name, kept, _) in crate::kit::list(KEPT).into_iter().filter(|(name, ..)| names.contains(name)) {
        // (One that is unplugged is lit when it is there again.)
        let Some(monitor) = there.iter().find(|m| m.name == name) else { continue };
        // (One that did not answer is asked again by his next word, or at the next start.)
        if ddc::set(&[monitor.index], |_| kept["level"].as_u64().unwrap_or(100) as u32).iter().all(|(_, done)| done.is_ok()) {
            crate::kit::remove(KEPT, &name);
        }
    }
}

/// All that are dark, or were when he ended without a word.
pub fn give_back() {
    let names: Vec<String> = crate::kit::list(KEPT).into_iter().map(|(name, ..)| name).chain(dark().iter().map(|d| d.monitor.name.clone())).collect();
    if !names.is_empty() && !crate::platform::hands_off() {
        light(&names);
    }
}

/// The black windows, asked for in every frame of the HUD.
pub fn show(ctx: &egui::Context) {
    let mut dark = dark();
    if dark.is_empty() {
        return;
    }
    let there = crate::monitors::recent();
    let ppp = ctx.native_pixels_per_point().unwrap_or(1.).max(0.5);
    for d in dark.iter_mut() {
        // (One that is unplugged has no window until it is there again: it would lie over another.
        // Of one that stands elsewhere now, the window goes with it.)
        let Some(now) = there.iter().find(|m| m.name == d.monitor.name) else {
            (d.since, d.dressed) = (None, false);
            continue;
        };
        if now.rect != d.monitor.rect || now.index != d.monitor.index {
            *d = Dark::new(now.clone());
        }
        let title = format!("{TITLE} {}", d.monitor.index);
        let [left, top, right, bottom] = d.monitor.rect.map(|v| v as f32 / ppp);
        let builder = ViewportBuilder::default()
            .with_title(&title)
            .with_decorations(false)
            .with_window_type(egui::X11WindowType::Utility)
            .with_always_on_top()
            .with_taskbar(false)
            .with_resizable(false)
            .with_active(false)
            .with_position(pos2(left, top))
            .with_inner_size(vec2(right - left, bottom - top));
        let name = d.monitor.name.clone();
        ctx.show_viewport_deferred(ViewportId::from_hash_of(&title), builder, move |ctx, class| {
            // (No window of its own to be had: nothing of it inside the HUD.)
            if class == ViewportClass::Embedded {
                return;
            }
            egui::CentralPanel::default().frame(egui::Frame::none().fill(Color32::BLACK)).show(ctx, |_| {});
            ctx.set_cursor_icon(CursorIcon::None);
            if ctx.input(|i| i.pointer.any_click() || i.viewport().close_requested()) {
                let name = name.clone();
                std::thread::spawn(move || light(&[name]));
            }
        });
        if d.dressed {
            continue;
        }
        d.dressed = d.since.get_or_insert_with(Instant::now).elapsed() > Duration::from_millis(200);
        if d.dressed {
            crate::gui_light_pen::on_top(&title);
        } else {
            ctx.request_repaint_after(Duration::from_millis(60));
        }
    }
}
