//! Where J.A.I. looks on Sir's screen and what his answer is about, drawn over the window itself
//! (the video Sir sent on 2026-12-06: the assistant frames the page it reads and marks the line it
//! talks about). Brackets close round the window while he reads it; the lines his answer is about
//! are underlined, each with its index tab, for a few seconds. A window of its own over
//! everything, see-through, letting every click through and never taking the focus.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use eframe::egui::{self, pos2, vec2, Align2, Color32, Painter, Pos2, Rect, Shape, Stroke, ViewportBuilder, ViewportClass, ViewportId};

use crate::holo::{self, Face};
use crate::holo_motion::{ease_out_cubic, phase};

pub const TITLE: &str = "J.A.I. screen marks";
/// How long the brackets stand round a window he reads, and the marks on the lines he talks about.
const LOOKING: Duration = Duration::from_millis(1400);
const MARKED: Duration = Duration::from_secs(8);
/// The marks fade over their last quarter second (not on Windows: its see-through black is all or
/// nothing, so there they go at once).
const LEAVE: f32 = 0.24;

struct Marks {
    /// The window: x, y, width, height on the screen; the lines' boxes, the same way.
    window: [i32; 4],
    lines: Vec<[i32; 4]>,
    since: Instant,
}

static MARKS: Mutex<Option<Marks>> = Mutex::new(None);
/// When the marks' window opened, and whether it was dressed (over everything, clicks through).
static OPENED: Mutex<Option<(Instant, bool)>> = Mutex::new(None);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// He reads the window at `window`: brackets round it.
pub fn looking(window: [i32; 4]) {
    mark(window, Vec::new());
}

/// His answer is about `lines` of the window at `window`: each is marked.
pub fn mark(window: [i32; 4], lines: Vec<[i32; 4]>) {
    *lock(&MARKS) = Some(Marks { window, lines, since: Instant::now() });
    crate::gui::refresh();
}

/// Draws the marks while there are any (asked every HUD frame).
pub fn show(ctx: &egui::Context) {
    let shown = {
        let mut marks = lock(&MARKS);
        if marks.as_ref().is_some_and(|m| m.since.elapsed() > stays(&m.lines)) {
            *marks = None;
        }
        marks.as_ref().map(|m| (m.window, m.lines.clone(), m.since))
    };
    let Some((window, lines, since)) = shown else {
        *lock(&OPENED) = None;
        return;
    };
    let ppp = ctx.native_pixels_per_point().unwrap_or(1.0).max(0.5);
    let [x, y, w, h] = window.map(|v| v as f32 / ppp);
    let builder = ViewportBuilder::default()
        .with_title(TITLE)
        .with_decorations(false)
        .with_transparent(true)
        .with_window_type(egui::X11WindowType::Utility)
        .with_always_on_top()
        .with_mouse_passthrough(true)
        .with_taskbar(false)
        .with_resizable(false)
        .with_active(false)
        .with_position(pos2(x, y))
        .with_inner_size(vec2(w, h));
    let stay = stays(&lines).as_secs_f32();
    // (In frames of its own, not in the board's: sixty a second of a window and not of every monitor.)
    let id = ViewportId::from_hash_of("jai_screen_marks");
    ctx.request_repaint_of(id);
    ctx.show_viewport_deferred(id, builder, move |ctx, class| {
        // (No window of its own to be had: nothing of it inside the HUD.)
        if class == ViewportClass::Embedded {
            return;
        }
        let t = since.elapsed().as_secs_f32();
        if t > stay {
            return ctx.request_repaint_of(ViewportId::ROOT);
        }
        let fade = if cfg!(windows) { 1.0 } else { 1.0 - phase(t, stay - LEAVE, stay) };
        let p = ctx.layer_painter(egui::LayerId::background());
        if lines.is_empty() {
            brackets(&p, ctx.screen_rect(), t, fade);
        } else {
            let boxes: Vec<Rect> = lines.iter().map(|&[lx, ly, lw, lh]| Rect::from_min_size(pos2(lx as f32 / ppp - x, ly as f32 / ppp - y), vec2(lw as f32 / ppp, lh as f32 / ppp))).collect();
            underlines(&p, &boxes, t, fade);
        }
        // (Once they are drawn they stand still until they fade.)
        let drawn = 0.4 + 0.08 * lines.len() as f32;
        let rest = if t < drawn { 0.0 } else { stay - LEAVE - t };
        if rest > 0.0 {
            ctx.request_repaint_after(Duration::from_secs_f32(rest));
        } else {
            crate::gui::smooth_frame(ctx);
        }
    });
    // Once its window stands: over everything, clicks pass through it, and it never takes the
    // focus. (Set by hand as well: what a window is asked to be at its creation is not always what
    // it gets. On Windows it shows nothing until then.)
    let mut opened = lock(&OPENED);
    let (at, dressed) = opened.get_or_insert((Instant::now(), false));
    if *dressed {
        return;
    }
    *dressed = at.elapsed() > Duration::from_millis(250);
    if *dressed {
        dress(TITLE);
    } else {
        ctx.request_repaint_after(Duration::from_millis(60));
    }
}

fn stays(lines: &[[i32; 4]]) -> Duration {
    if lines.is_empty() { LOOKING } else { MARKED }
}

/// The accent at `fade`, and the near-black of the lettering on it (pure black would be see-through
/// on Windows).
fn colours(fade: f32) -> (Color32, Color32) {
    let t = holo::theme();
    (holo::a(t.accent(), fade), holo::a(holo::mix(t.void(), t.ink(), 0.04), fade))
}

/// A solid accent tab with dark lettering, its top-left at `at`; returns where it stands.
fn tab(p: &Painter, at: Pos2, label: &str, fade: f32) -> Rect {
    let (accent, letters) = colours(fade);
    let g = holo::galley(p, Face::Label, label, 9.0, letters);
    let r = Rect::from_min_size(at, g.size() + vec2(10.0, 5.0));
    holo::fill(p, &holo::plate(r, [0.0, 0.0, 3.0, 0.0]), accent);
    holo::text(p, r.center(), Align2::CENTER_CENTER, Face::Label, label, 9.0, letters);
    r
}

/// Brackets round a window. (Drawn, not shown: they close in from a little outside as their arms
/// grow, `k` from 0 to 1.)
pub fn corners(p: &Painter, frame: Rect, k: f32, colour: Color32) -> Rect {
    let r = frame.shrink(3.0 + (1.0 - k) * 14.0);
    let arm = (r.width().min(r.height()) * 0.12).min(46.0) * k;
    for (at, dx, dy) in [(r.left_top(), 1.0, 1.0), (r.right_top(), -1.0, 1.0), (r.right_bottom(), -1.0, -1.0), (r.left_bottom(), 1.0, -1.0)] {
        p.add(Shape::line(vec![pos2(at.x + dx * arm, at.y), at, pos2(at.x, at.y + dy * arm)], Stroke::new(2.0_f32, colour)));
    }
    r
}

/// Brackets closing round the window he reads, and his tab at its top-left.
fn brackets(p: &Painter, frame: Rect, t: f32, fade: f32) {
    let k = ease_out_cubic(phase(t, 0.0, 0.32));
    let r = corners(p, frame, k, colours(fade).0);
    if k > 0.6 {
        tab(p, r.left_top() + vec2(8.0, 8.0), "J.A.I. · reading", fade);
    }
}

/// The lines his answer is about: each underlined from its start as it is drawn, a hairline box
/// round it, and its index tab before it (above it where the window's edge leaves no room).
fn underlines(p: &Painter, boxes: &[Rect], t: f32, fade: f32) {
    let (accent, _) = colours(fade);
    for (i, b) in boxes.iter().enumerate() {
        let k = ease_out_cubic(phase(t, 0.08 * i as f32, 0.08 * i as f32 + 0.36));
        let r = b.expand2(vec2(4.0, 2.0));
        holo::outline(p, &holo::plate(r, [0.0, 4.0, 0.0, 4.0]), holo::a(accent, k));
        p.line_segment([pos2(r.left(), r.bottom() + 2.0), pos2(r.left() + r.width() * k, r.bottom() + 2.0)], Stroke::new(2.0_f32, accent));
        let label = format!("{:02}", i + 1);
        let width = holo::galley(p, Face::Label, &label, 9.0, accent).size().x + 10.0;
        let at = if r.left() - width - 4.0 >= 0.0 { pos2(r.left() - width - 4.0, r.top()) } else { pos2(r.left(), r.top() - 18.0) };
        tab(p, at, &label, fade * k);
    }
}

/// Lays the window called `title` over everything; clicks go through it.
#[cfg(windows)]
pub fn dress(title: &'static str) {
    crate::win32::run_detached(move || match crate::win32::own_window(title) {
        Some(hwnd) => match crate::win32::make_overlay(hwnd, 255) {
            // (Its black is see-through; what is drawn is solid.)
            Ok(()) => crate::win32_desktop::key_black(hwnd, true),
            Err(why) => tracing::warn!("[SCREEN] {title} could not be made an overlay: {why}"),
        },
        None => tracing::warn!("[SCREEN] {title} has no window of its own"),
    });
}

/// Linux: over every window, letting clicks through, off the task manager (its black is
/// see-through where the compositor draws windows' own alpha, as KWin does).
#[cfg(not(windows))]
pub fn dress(title: &'static str) {
    match crate::x11::own_window(title) {
        Some(hwnd) => {
            crate::x11::topmost(hwnd, true);
            crate::x11::skip_taskbar(hwnd, true);
            if let Err(why) = crate::x11::click_through(hwnd, true) {
                tracing::warn!("[SCREEN] {title} takes clicks still: {why}");
            }
        }
        None => tracing::warn!("[SCREEN] {title} has no window of its own"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_snapshot::Snapshot;

    /// The marks over a light page, as Sir sees them: the brackets round the window while he
    /// reads it, then the two lines his answer is about, underlined, each with its tab before it.
    #[test]
    fn snapshot_screen_marks() {
        let _look = crate::holo_theme::look_for_pictures();
        let size = vec2(640.0, 300.0);
        let lines = [Rect::from_min_size(pos2(120.0, 120.0), vec2(220.0, 18.0)), Rect::from_min_size(pos2(120.0, 170.0), vec2(330.0, 18.0))];
        let shot = |marks: &dyn Fn(&Painter)| {
            Snapshot::new(size).render(1, |ctx| {
                let p = ctx.layer_painter(egui::LayerId::background());
                p.rect_filled(Rect::from_min_size(Pos2::ZERO, size), 0.0, Color32::from_gray(236));
                for (r, words) in lines.iter().zip(["Hook: nova is cool", "If u think nova is cool cta is guide"]) {
                    holo::text(&p, r.left_center(), Align2::LEFT_CENTER, Face::Body, words, 15.0, Color32::from_gray(30));
                }
                marks(&p);
            })
        };
        let reading = shot(&|p| brackets(p, Rect::from_min_size(Pos2::ZERO, size), 1.0, 1.0));
        let marked = shot(&|p| underlines(p, &lines, 2.0, 1.0));
        let accent = holo::theme().accent();
        let lit = |c: [u8; 3]| c.iter().zip([accent.r(), accent.g(), accent.b()]).all(|(a, b)| a.abs_diff(b) < 48);
        let any_lit = |canvas: &crate::ui_snapshot::Canvas, x: usize, ys: std::ops::Range<usize>| ys.into_iter().any(|y| lit(canvas.pixel(x, y)));
        // A bracket's arm along the top, the tab inside the corner; nothing in the middle.
        assert!(any_lit(&reading, 24, 1..6), "the top-left bracket");
        assert!(any_lit(&reading, 14, 12..26), "his tab");
        assert!(!any_lit(&reading, 320, 140..160), "the middle stays clear");
        // Each line's underline just under it, and its tab before it.
        for r in &lines {
            assert!(any_lit(&marked, r.center().x as usize, r.bottom() as usize + 2..r.bottom() as usize + 6), "underlined at {}", r.bottom());
            assert!(any_lit(&marked, r.left() as usize - 10, r.top() as usize..r.top() as usize + 8), "a tab before {}", r.top());
        }
        let both = image::RgbImage::from_fn(size.x as u32, size.y as u32 * 2, |x, y| {
            let (canvas, y) = if y < size.y as u32 { (&reading, y) } else { (&marked, y - size.y as u32) };
            image::Rgb(canvas.pixel(x as usize, y as usize))
        });
        let dir = std::path::PathBuf::from("target").join("ui-snapshots").join(crate::holo_theme::picture_set().unwrap_or(""));
        let _ = std::fs::create_dir_all(&dir);
        both.save(dir.join("screen_marks.png")).expect("writing the picture");
    }
}
