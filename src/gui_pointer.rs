//! The mouse pointer over a window of his that wants one of its own (the light pen's tip, the sight
//! at target practice), as a picture the system itself moves. One he drew into the window trailed
//! the mouse by two or three of his frames, and in a call by a tenth of a second (Sir, 2026-12-25:
//! "My mouse moves very slow there").

use eframe::egui::{pos2, Color32, CursorIcon, Id, Painter, Pos2, Rect, TextureHandle, TextureOptions, Vec2};

/// Shows `drawing` (SVG, `size` points square, its middle the tip) as the pointer, which is at `at`.
/// Where the system takes none of his it is painted there, about the system's own cross.
pub fn show(p: &Painter, at: Pos2, size: f32, drawing: String) {
    let ctx = p.ctx();
    ctx.set_cursor_icon(CursorIcon::Crosshair);
    let px = (size * ctx.pixels_per_point()).round() as usize;
    #[cfg(target_os = "linux")]
    if given(ctx, &drawing, size, px) {
        return;
    }
    let id = Id::new("a pointer of his");
    let had = ctx.data(|d| d.get_temp::<(String, TextureHandle)>(id));
    let picture = match had.filter(|(of, _)| *of == drawing) {
        Some((_, picture)) => picture,
        None => {
            let picture = ctx.load_texture("pointer", crate::chess_look::painted(&drawing, size, px), TextureOptions::LINEAR);
            ctx.data_mut(|d| d.insert_temp(id, (drawing, picture.clone())));
            picture
        }
    };
    p.image(picture.id(), Rect::from_center_size(at, Vec2::splat(size)), Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)), Color32::WHITE);
}

/// The window the pointer was last in with a drawing of his.
#[cfg(target_os = "linux")]
struct Given {
    window: eframe::egui::ViewportId,
    id: isize,
    drawing: String,
    /// Which of the window's frames asked for it last.
    pass: u64,
    /// In how many more frames it is handed over: at the end of the one in which the pointer came,
    /// egui sets its cross.
    again: u8,
    took: bool,
}

/// Hands the drawing to the system; whether that took it.
#[cfg(target_os = "linux")]
fn given(ctx: &eframe::egui::Context, drawing: &str, size: f32, px: usize) -> bool {
    static GIVEN: std::sync::Mutex<Option<Given>> = std::sync::Mutex::new(None);
    let (window, pass) = (ctx.viewport_id(), ctx.cumulative_pass_nr());
    let mut given = GIVEN.lock().unwrap_or_else(|e| e.into_inner());
    let stands = given.take().filter(|was| was.window == window && pass <= was.pass + 1);
    let come = || {
        let id = crate::x11::own_window(&ctx.viewport(|v| v.builder.title.clone())?)?;
        Some(Given { window, id, drawing: String::new(), pass, again: 3, took: false })
    };
    let Some(mut now) = stands.or_else(come) else { return false };
    now.pass = pass;
    if now.drawing != drawing {
        now.drawing = drawing.into();
        now.again = now.again.max(1);
    }
    if now.again > 0 {
        now.again -= 1;
        now.took = crate::x11::pointer_picture(now.id, px as u16, crate::chess_look::painted(drawing, size, px).as_raw()).is_some();
        ctx.request_repaint();
    }
    given.insert(now).took
}
