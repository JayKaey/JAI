//! The window of the light pen (`light_pen.rs`): a sheet of nothing over the whole screen that he
//! draws on, with a strip of keys at the top; or, once the drawing stays, one that lets every
//! click through.

use crate::holo::{self, a, mix, Face, Light};
use crate::light_pen::{self as light_pen, Mode, Pen};
use crate::{holo_frame, holo_ui as hud, room_camera};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Event, Id, Key, Painter, PointerButton, Pos2, Rect, Sense, Ui, ViewportId};
use std::sync::atomic::Ordering;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const TITLE: &str = "J.A.I. light pen";
pub const STAYS: &str = "J.A.I. drawing";
/// The strip of keys.
const STRIP: egui::Vec2 = vec2(652., 46.);
/// How long a finished stroke takes to cool from white to its colour.
const COOLS: f64 = 0.7;
/// The colours on the strip, by their names: none is the theme's own.
const COLOURS: [Option<&str>; 6] = [None, Some("white"), Some("red"), Some("green"), Some("blue"), Some("pink")];
/// When the window opened, and whether it is laid over everything yet.
static OPENED: Mutex<Option<(Instant, bool, Mode)>> = Mutex::new(None);
/// Windows lets a click through wherever a window is see-through, so there he draws on a
/// photograph of the screen.
#[cfg(windows)]
static PHOTO: Mutex<Option<egui::TextureHandle>> = Mutex::new(None);

pub fn show(ctx: &egui::Context) {
    let (mode, screen) = {
        let pen = light_pen::pen();
        (pen.mode, pen.screen.clone())
    };
    let mut opened = OPENED.lock().unwrap_or_else(|e| e.into_inner());
    let Some(screen) = screen.filter(|_| mode != Mode::Away) else {
        *opened = None;
        #[cfg(windows)]
        PHOTO.lock().unwrap_or_else(|e| e.into_inner()).take();
        return;
    };
    #[cfg(windows)]
    if mode == Mode::Draws && opened.is_none_or(|(.., was)| was != mode) {
        let photo = crate::screenshot::shoot(&format!("monitor {}", screen.index)).ok();
        let photo = photo.map(|photo| egui::ColorImage::from_rgba_unmultiplied([photo.width() as usize, photo.height() as usize], &photo));
        *PHOTO.lock().unwrap_or_else(|e| e.into_inner()) = photo.map(|photo| ctx.load_texture(TITLE, photo, egui::TextureOptions::LINEAR));
    }
    let title = if mode == Mode::Draws { TITLE } else { STAYS };
    let (since, dress) = {
        let (since, dressed, was) = opened.get_or_insert((Instant::now(), false, mode));
        if *was != mode {
            (*since, *dressed, *was) = (Instant::now(), false, mode);
        }
        let now = !*dressed && since.elapsed() > Duration::from_millis(200);
        *dressed |= now;
        (*since, now)
    };
    drop(opened);
    let ppp = ctx.native_pixels_per_point().unwrap_or(1.).max(0.5);
    let [left, top, right, bottom] = screen.rect.map(|v| v as f32 / ppp);
    let builder = egui::ViewportBuilder::default()
        .with_title(title)
        .with_decorations(false)
        .with_transparent(true)
        .with_window_type(egui::X11WindowType::Utility)
        .with_always_on_top()
        .with_mouse_passthrough(mode == Mode::Stays)
        .with_taskbar(false)
        .with_resizable(false)
        .with_active(mode == Mode::Draws)
        .with_position(pos2(left, top))
        .with_inner_size(vec2(right - left, bottom - top));
    let id = ViewportId::from_hash_of(title);
    if light_pen::CHANGED.swap(false, Ordering::AcqRel) {
        ctx.request_repaint_of(id);
    }
    ctx.show_viewport_deferred(id, builder, move |ctx, class| {
        // (No window of its own to be had: nothing of it inside the HUD.)
        if class == egui::ViewportClass::Embedded {
            return;
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            light_pen::pen().away();
        }
        egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| sheet(ui, mode));
    });
    if dress {
        over_everything(title, mode);
    } else if since.elapsed() < Duration::from_millis(300) {
        ctx.request_repaint_after(Duration::from_millis(60));
    }
}

/// Lays the window over all others; a drawing that stays lets clicks through.
fn over_everything(title: &'static str, mode: Mode) {
    if mode == Mode::Stays {
        return crate::screen_marks::dress(title);
    }
    on_top(title);
}

/// Above all other windows, and not in the task bar.
pub(crate) fn on_top(title: &str) {
    #[cfg(windows)]
    if let Some(hwnd) = crate::win32::own_window(title) {
        crate::win32_desktop::topmost(hwnd, true);
    }
    #[cfg(not(windows))]
    if let Some(hwnd) = crate::x11::own_window(title) {
        crate::x11::topmost(hwnd, true);
        crate::x11::skip_taskbar(hwnd, true);
    }
}

fn sheet(ui: &mut Ui, mode: Mode) {
    let all = ui.max_rect();
    let mut pen = light_pen::pen();
    #[cfg(windows)]
    if let Some(photo) = PHOTO.lock().unwrap_or_else(|e| e.into_inner()).as_ref().filter(|_| mode == Mode::Draws) {
        ui.painter().image(photo.id(), all, Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)), Color32::WHITE);
    }
    if mode != Mode::Draws || pen.mode != Mode::Draws {
        return drawn(ui, &pen, ui.input(|i| i.time) + COOLS);
    }
    let strip = Rect::from_min_size(pos2((all.center().x - STRIP.x / 2.).round(), all.top() + 16.), STRIP);
    let response = ui.interact(all, Id::new(TITLE), Sense::click_and_drag());
    // (A pinch that moves is the pen on the screen.)
    room_camera::takes_hold(&response, true, 0.);
    let pictured = pen.pictured;
    let on_strip = move |at: Pos2| !pictured && strip.contains(at);
    let (now, events, turned, down) = ui.input(|i| (i.time, i.events.clone(), i.raw_scroll_delta.y, i.pointer.button_down(PointerButton::Secondary)));
    let mut done = false;
    #[cfg(windows)]
    if pictured {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Screenshot);
    }
    for event in events {
        match event {
            #[cfg(windows)]
            Event::Screenshot { image, .. } => *light_pen::FRAME.lock().unwrap_or_else(|e| e.into_inner()) = Some(image).filter(|_| pictured),
            Event::PointerButton { pos, button: PointerButton::Primary, pressed: true, .. } if !on_strip(pos) => pen.press(pos, now),
            Event::PointerButton { pos, button: PointerButton::Primary, pressed: false, .. } => {
                pen.moves(pos, now);
                pen.release(now);
            }
            Event::PointerButton { pos, button: PointerButton::Secondary, pressed: true, .. } => pen.erase(pos),
            Event::PointerMoved(pos) => {
                pen.moves(pos, now);
                if down {
                    pen.erase(pos);
                }
            }
            Event::Key { key: Key::Escape, pressed: true, .. } => done = true,
            Event::Key { key: Key::Delete, pressed: true, .. } => pen.clear(),
            Event::Key { key, pressed: true, modifiers, .. } if key == Key::Backspace || (key == Key::Z && modifiers.command) => {
                pen.back();
            }
            _ => {}
        }
    }
    if turned != 0. {
        pen.thicker((turned / 240.).exp());
    }
    let pointer = ui.input(|i| i.pointer.hover_pos());
    if let Some(at) = pointer.filter(|at| !on_strip(*at)) {
        tip(ui.painter(), at, colour(pen.colour), pen.width, down);
    }
    if let Some(at) = pointer {
        // (Resting, too, is told from where the pointer is now.)
        pen.moves(at, now);
    }
    drawn(ui, &pen, now);
    if !pictured {
        done |= keys(ui, strip, &mut pen);
    }
    if done {
        pen.away();
        crate::gui::refresh();
    }
    let cooling = pen.strokes.last().is_some_and(|stroke| now - stroke.at < COOLS);
    if pen.live.is_some() || cooling {
        ui.ctx().request_repaint_after(Duration::from_millis(if cooling { 8 } else { 50 }));
    }
}

fn colour(colour: Option<[u8; 3]>) -> Color32 {
    colour.map_or_else(|| holo::theme().accent(), |[r, g, b]| Color32::from_rgb(r, g, b))
}

/// Everything he has drawn, and the stroke he is at.
fn drawn(ui: &Ui, pen: &Pen, now: f64) {
    let p = ui.painter();
    let mut light = Light::new(p);
    for stroke in &pen.strokes {
        let heat = (1. - (now - stroke.at) / COOLS).clamp(0., 1.) as f32;
        lay(&mut light, &stroke.shape, colour(stroke.colour), stroke.width, |_| heat);
    }
    if let Some(live) = &pen.live {
        let c = colour(pen.colour);
        match &live.right {
            Some(shape) => lay(&mut light, shape, c, pen.width, |_| 1.),
            None => {
                let line = light_pen::smooth(&live.points);
                // (White-hot where the pen is, cooler the further back.)
                let n = line.len();
                lay(&mut light, &(vec![line], false), c, pen.width, |i| 1. - ((n - i) as f32 / 60.).min(1.));
            }
        }
    }
    light.paint(p);
}

/// A stroke of light that shows on a bright page as on a dark one: a tube's glow in its own
/// colour, a dark edge, the line, and the filament in it. `heat`: how white it is at each of a
/// line's points.
fn lay(light: &mut Light, (lines, closed): &light_pen::Shape, colour: Color32, width: f32, heat: impl Fn(usize) -> f32) {
    let hot = mix(colour, Color32::WHITE, 0.72);
    // (His yellow falls off through its deep tone: dim yellow is olive.)
    let t = holo::theme();
    let far = if colour == t.accent() { t.deep() } else { colour };
    // (All of it one layer after the other: where its lines meet, none lies over the next.)
    for (wider, alpha, near) in [(36., 0.022, 0.), (29., 0.03, 0.), (22.5, 0.04, 0.1), (17., 0.05, 0.25), (12., 0.065, 0.45), (8., 0.08, 0.65), (4.5, 0.1, 0.85)] {
        lines.iter().for_each(|line| tube(light, line, *closed, width + wider, &[a(mix(far, colour, near), alpha)]));
    }
    lines.iter().for_each(|line| tube(light, line, *closed, width + 3., &[a(t.void(), 0.45)]));
    for (cold, wide) in [(0., width), (0.55, width * 0.34)] {
        for line in lines {
            let shades: Vec<Color32> = (0..line.len()).map(|i| mix(colour, hot, cold + (1. - cold) * heat(i))).collect();
            tube(light, line, *closed, wide, &shades);
        }
    }
}

/// A line with round ends.
fn tube(light: &mut Light, line: &[Pos2], closed: bool, width: f32, colours: &[Color32]) {
    let n = line.len();
    if closed || n < 2 {
        return light.ribbon(line, colours, closed, width);
    }
    // (How far out and how wide, as parts of a half circle.)
    const ROUND: [(f32, f32); 5] = [(0.38, 0.92), (0.71, 0.71), (0.92, 0.38), (0.99, 0.14), (1., 0.)];
    let end = |last: usize, before: usize| {
        let out = (line[last] - line[before]).normalized() * width / 2.;
        ROUND.map(|(far, wide)| (line[last] + out * far, wide * width))
    };
    let all: Vec<(Pos2, f32)> = end(0, 1).into_iter().rev().chain(line.iter().map(|at| (*at, width))).chain(end(n - 1, n - 2)).collect();
    let (points, widths): (Vec<Pos2>, Vec<f32>) = all.into_iter().unzip();
    let shades: Vec<Color32> = (0..points.len()).map(|i| colours[i.saturating_sub(ROUND.len()).min(colours.len() - 1)]).collect();
    light.tapered(&points, &shades, false, &widths);
}

/// The tip of the pen, as the mouse pointer: as wide as its line, or the ring that rubs out.
fn tip(p: &Painter, at: Pos2, colour: Color32, width: f32, rubs: bool) {
    let t = holo::theme();
    let (reach, colour) = if rubs { (12., t.alert()) } else { (width / 2. + 5., colour) };
    let (middle, hex) = (reach.ceil() + 4., |c: Color32| crate::interface::hex([c.r(), c.g(), c.b()]));
    let ring = |r: f32, colour: Color32, alpha: f32| format!(r#"<circle cx="{middle}" cy="{middle}" r="{r}" fill="none" stroke="{}" stroke-opacity="{alpha}" stroke-width="1.5"/>"#, hex(colour));
    let dot = |r: f32, colour: Color32, alpha: f32| format!(r#"<circle cx="{middle}" cy="{middle}" r="{r}" fill="{}" fill-opacity="{alpha}"/>"#, hex(colour));
    let drawing = [ring(reach + 1.5, t.void(), 0.5), ring(reach, colour, 1.), dot(2.6, t.void(), 0.5), dot(1.6, t.ink(), 1.)].concat();
    crate::gui_pointer::show(p, at, 2. * middle, drawing);
}

/// The strip of keys; whether he is done.
fn keys(ui: &mut Ui, strip: Rect, pen: &mut Pen) -> bool {
    let (p, t) = (ui.painter().clone(), holo::theme());
    holo::fill(&p, &holo::plate(strip, [0., 0., 10., 0.]), a(t.void(), 0.72));
    holo_frame::card(&p, strip, 0., 1.);
    let mut done = false;
    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(strip.shrink2(vec2(14., 0.))).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
        ui.spacing_mut().item_spacing.x = 6.;
        for named in COLOURS {
            let own = named.and_then(crate::interface::parse_color);
            let (r, response) = ui.allocate_exact_size(vec2(24., 24.), Sense::click());
            let on = pen.colour == own;
            holo::fill(ui.painter(), &holo::plate(r.shrink(if on { 5. } else { 7. }), [0., 0., 4., 0.]), colour(own));
            if on || response.hovered() {
                holo::outline(ui.painter(), &holo::plate(r.shrink(1.5), [0., 0., 6., 0.]), a(t.ink(), if on { 0.95 } else { 0.4 }));
            }
            if response.on_hover_text(named.unwrap_or("the light of your theme")).clicked() {
                pen.colour = own;
            }
        }
        ui.add_space(6.);
        // The width as it draws, and the wheel's hint.
        let (r, response) = ui.allocate_exact_size(vec2(58., 24.), Sense::hover());
        let mut light = Light::new(ui.painter());
        light.strip(&[pos2(r.left() + 4., r.center().y), pos2(r.right() - 4., r.center().y)], false, pen.width.min(20.), colour(pen.colour));
        light.paint(ui.painter());
        response.on_hover_text("The wheel makes the pen thicker or thinner");
        ui.add_space(6.);
        if hud::key(ui, "Undo").on_hover_text("Ctrl+Z").clicked() {
            pen.back();
        }
        if hud::key(ui, "Clear").on_hover_text("Del. The right button rubs out one stroke").clicked() {
            pen.clear();
        }
        if hud::key(ui, "Keep").on_hover_text("It stays over your windows while you work on").clicked() && !pen.strokes.is_empty() {
            pen.mode = Mode::Stays;
            crate::gui::refresh();
        }
        if hud::key(ui, "Picture").on_hover_text("The screen with your drawing, put with your screenshots").clicked() {
            std::thread::spawn(|| match light_pen::picture() {
                Ok(line) => crate::hud_notify::record(&line, false),
                Err(why) => crate::hud_notify::record(&why, true),
            });
        }
        done = hud::key(ui, "Done").on_hover_text("Esc").clicked();
    });
    if pen.strokes.is_empty() && pen.live.is_none() {
        let line = "Hold the button or a pinch and draw. Rest at the end of a line, a circle or a box, and it is put right.";
        let at = pos2(strip.center().x, strip.bottom() + 20.);
        let text = holo::galley(&p, Face::Body, line, 14., t.ink());
        p.rect_filled(Rect::from_center_size(at, text.size() + vec2(20., 10.)), 0., a(t.void(), 0.72));
        holo::text(&p, at, Align2::CENTER_CENTER, Face::Body, line, 14., t.ink());
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::visual_ui_verifier::{self as visual, Stage};

    /// He draws over a page that is light on one side and dark on the other: a line, an arrow
    /// and a circle that are put right as he rests, one stroke rubbed out, one taken back.
    #[test]
    fn he_draws_with_light_over_a_bright_and_a_dark_page() {
        let _look = crate::holo_theme::look_for_pictures();
        light_pen::reset();
        let size = vec2(1280., 720.);
        let mut stage = Stage::new(size);
        let mut window = |ctx: &egui::Context| {
            let p = ctx.layer_painter(egui::LayerId::background());
            let half = Rect::from_min_size(Pos2::ZERO, vec2(640., 720.));
            p.rect_filled(half, 0., Color32::from_gray(240));
            p.rect_filled(half.translate(vec2(640., 0.)), 0., Color32::from_gray(16));
            for (x, grey) in [(60., 60), (700., 170)] {
                for line in 0..18 {
                    p.rect_filled(Rect::from_min_size(pos2(x, 130. + 30. * line as f32), vec2(380. + (line * 53 % 120) as f32, 8.)), 0., Color32::from_gray(grey));
                }
            }
            egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| sheet(ui, Mode::Draws));
        };
        let frame = stage.frames(3, &mut window);
        stage.raster(&frame).save("light_pen_opens");
        assert_eq!(visual::clipped_text(&frame), Vec::<String>::new());
        assert_eq!(visual::text_over_text(&frame), Vec::<String>::new());
        let mut stroke = |stage: &mut Stage, way: Vec<Pos2>, rests: usize| {
            stage.move_pointer(way[0]);
            stage.press(PointerButton::Primary, true);
            stage.frame(&mut window);
            for pair in way.windows(2) {
                for i in 1..=8 {
                    stage.move_pointer(pair[0].lerp(pair[1], i as f32 / 8.));
                    stage.frame(&mut window);
                }
            }
            stage.frames(rests, &mut window);
            stage.press(PointerButton::Primary, false);
            stage.frame(&mut window)
        };
        let ring = |at: Pos2, r: f32| (0..=24).map(|i| at + egui::Vec2::angled(i as f32 / 24. * std::f32::consts::TAU) * (r + (i % 3) as f32 * 3.)).collect::<Vec<_>>();
        let shapes = || light_pen::pen().strokes.iter().map(|stroke| (stroke.shape.0.len(), stroke.shape.0[0].len(), stroke.shape.1)).collect::<Vec<_>>();
        stroke(&mut stage, ring(pos2(250., 260.), 90.), 40);
        assert_eq!(shapes(), [(1, 96, true)]);
        light_pen::pen().colour = Some([255, 40, 60]);
        stroke(&mut stage, vec![pos2(150., 600.), pos2(420., 470.), pos2(370., 465.)], 40);
        assert_eq!(shapes()[1], (2, 2, false));
        light_pen::pen().colour = None;
        stroke(&mut stage, vec![pos2(760., 180.), pos2(1100., 190.), pos2(1105., 330.), pos2(755., 325.), pos2(762., 186.)], 40);
        assert_eq!(shapes()[2], (1, 4, true));
        light_pen::pen().colour = Some([255, 255, 255]);
        let wave: Vec<Pos2> = (0..40).map(|i| pos2(760. + 9. * i as f32, 480. + 40. * (i as f32 / 3.).sin())).collect();
        stroke(&mut stage, wave, 0);
        // One more, on both pages: rubbed out by the right button, and that taken back with Ctrl+Z.
        stroke(&mut stage, vec![pos2(420., 650.), pos2(860., 655.)], 40);
        assert_eq!(shapes().len(), 5);
        let page = |stage: &mut Stage, frames: usize, sheet: &mut dyn FnMut(&egui::Context)| stage.frames(frames, sheet);
        let mut window = |ctx: &egui::Context| {
            let p = ctx.layer_painter(egui::LayerId::background());
            p.rect_filled(Rect::from_min_size(Pos2::ZERO, vec2(640., 720.)), 0., Color32::from_gray(240));
            p.rect_filled(Rect::from_min_size(pos2(640., 0.), vec2(640., 720.)), 0., Color32::from_gray(16));
            egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| sheet(ui, Mode::Draws));
        };
        stage.click(pos2(600., 652.), PointerButton::Secondary, &mut window);
        assert_eq!(shapes().len(), 4);
        light_pen::pen().back();
        assert_eq!(shapes().len(), 5);
        let frame = page(&mut stage, 80, &mut window);
        stage.raster(&frame).save("light_pen_drawn");
        // The wheel sets the width; the key on the strip clears, Esc puts the pen away.
        let width = light_pen::pen().width;
        stage.scroll(pos2(640., 400.), vec2(0., 120.));
        stage.frames(20, &mut window);
        assert!(light_pen::pen().width > width);
        let clear = frame.find_text("CLEAR")[0].center();
        stage.click(clear, PointerButton::Primary, &mut window);
        assert!(shapes().is_empty());
        stage.key(Key::Escape, true);
        stage.frame(&mut window);
        assert_eq!(light_pen::pen().mode, Mode::Away);
        light_pen::reset();
    }
}
