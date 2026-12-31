//! Sir's widgets on his desktop (`tiles`): each a small window of its own, on the desktop under his other windows or in
//! front of them, dragged where he wants it. It draws only when what it shows has changed, a clock at its next tick.

use crate::crash_guard::lock;
use crate::holo::{self, a, Face};
use crate::tiles::{self, Tile, Widget};
use chrono::{Duration as Span, Utc};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Pos2, Rect, Sense, Vec2, ViewportBuilder, ViewportCommand, ViewportId};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const TITLE: &str = "J.A.I. widget";
const WIDE: f32 = 238.0;
const PAD: f32 = 15.0;
/// From the edges of the screen, and from one to the next (points).
const GAP: f32 = 22.0;

/// What stands there as last laid out: the widget, what it shows and how large that is (points).
static SHOWN: Mutex<(u64, Vec<(Widget, Tile, Vec2)>)> = Mutex::new((0, Vec::new()));
/// The one Sir drags: where it was last seen, and since when it is there.
static DRAGGED: Mutex<Option<(String, Pos2, Instant)>> = Mutex::new(None);
/// Since when each window stands the way it does (in front or not).
static DRESSED: Mutex<Option<HashMap<String, (bool, Instant)>>> = Mutex::new(None);

fn title(name: &str) -> String {
    format!("{TITLE}: {name}")
}

fn id(name: &str) -> ViewportId {
    ViewportId::from_hash_of(("jai_widget", name))
}

/// Every widget's window, on every frame of the board.
pub fn show(ctx: &egui::Context) {
    let mut shown = lock(&SHOWN);
    if shown.0 != tiles::changes() {
        let turn = tiles::changes();
        let mut measure = ctx.layer_painter(egui::LayerId::background());
        measure.set_opacity(0.0);
        let now: Vec<(Widget, Tile, Vec2)> = tiles::on_screen().into_iter().map(|(w, tile)| { let size = vec2(WIDE * w.size, paint(&measure, Pos2::ZERO, &tile, w.size)); (w, tile, size) }).collect();
        for (w, tile, _) in &now {
            if !shown.1.iter().any(|(before, was, _)| before == w && was == tile) {
                ctx.request_repaint_of(id(&w.name));
            }
        }
        *shown = (turn, now);
    }
    let all = shown.1.clone();
    drop(shown);
    // (A window that comes again is dressed again.)
    if let Some(dressed) = lock(&DRESSED).as_mut() {
        dressed.retain(|name, _| all.iter().any(|(w, ..)| w.name == *name));
    }
    if all.is_empty() {
        return;
    }
    let ppp = ctx.pixels_per_point();
    for (w, _, size) in all {
        let Some(at) = w.at else {
            // (Its first place: kept from now on, so that it never moves by itself.)
            if let Some(at) = free_spot(&w.name, w.monitor) {
                tiles::moved(&w.name, at);
            }
            continue;
        };
        let at = on_a_screen(at, size * ppp);
        let builder = ViewportBuilder::default()
            .with_title(title(&w.name))
            .with_app_id("jai")
            .with_decorations(false)
            .with_transparent(true)
            .with_window_type(egui::X11WindowType::Utility)
            .with_window_level(if w.front { egui::viewport::WindowLevel::AlwaysOnTop } else { egui::viewport::WindowLevel::AlwaysOnBottom })
            .with_taskbar(false)
            .with_resizable(false)
            .with_active(false)
            .with_position(pos2(at[0] as f32, at[1] as f32) / ppp)
            .with_inner_size(size);
        dress(ctx, &w);
        let name = w.name;
        ctx.show_viewport_deferred(id(&name), builder, move |ctx, class| {
            if class != egui::ViewportClass::Embedded {
                window(ctx, &name);
                crate::live_shots::tick(ctx);
            }
        });
    }
}

/// Once it stands, and when it goes to the front or back: what a window is asked to be is not always what it gets.
fn dress(ctx: &egui::Context, w: &Widget) {
    let mut dressed = lock(&DRESSED);
    let (front, since) = dressed.get_or_insert_with(HashMap::new).entry(w.name.clone()).or_insert_with(|| (w.front, Instant::now()));
    if *front != w.front {
        (*front, *since) = (w.front, Instant::now());
    }
    let age = since.elapsed();
    if age > Duration::from_secs(3) {
        return;
    }
    ctx.request_repaint_after(Duration::from_millis(500));
    if age < Duration::from_millis(400) {
        return;
    }
    let (title, front) = (title(&w.name), w.front);
    #[cfg(windows)]
    if let Some(hwnd) = crate::win32::own_window(&title).filter(|_| front) {
        crate::win32_desktop::topmost(hwnd, true);
    }
    #[cfg(not(windows))]
    if let Some(hwnd) = crate::x11::own_window(&title) {
        crate::x11::topmost(hwnd, front);
        crate::x11::keep_below(hwnd, !front);
        crate::x11::skip_taskbar(hwnd, true);
    }
}

fn window(ctx: &egui::Context, name: &str) {
    let Some((w, tile, size)) = lock(&SHOWN).1.iter().find(|(w, ..)| w.name == name).cloned() else { return };
    egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
        let all = ui.max_rect();
        let response = ui.interact(all, egui::Id::new("widget"), Sense::drag());
        crate::room_camera::takes_hold(&response, true, 0.0);
        if response.drag_started() {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
            *lock(&DRAGGED) = Some((name.to_string(), Pos2::ZERO, Instant::now()));
        }
        let over = ctx.input(|i| i.pointer.latest_pos()).is_some_and(|at| all.contains(at));
        crate::holo_frame::card(ui.painter(), all.shrink(0.5), if over { 0.6 } else { 0.0 }, 1.0);
        paint(ui.painter(), all.min, &tile, w.size);
        if over {
            let cross = Rect::from_center_size(pos2(all.right() - 13.0, all.top() + 14.0), vec2(20.0, 20.0));
            let closes = ui.interact(cross, egui::Id::new("widget_away"), Sense::click()).on_hover_text("Take it off the screen");
            let t = holo::theme();
            let (c, arm) = (cross.center(), 3.5);
            crate::holo_frame::glass(ui.painter(), &holo::plate(cross.shrink(3.0), [0.0; 4]), 1.0);
            for (x, y) in [(1.0, 1.0), (1.0, -1.0)] {
                holo::path(ui.painter(), &[c - vec2(x, y) * arm, c + vec2(x, y) * arm], if closes.hovered() { t.hot() } else { t.muted() });
            }
            if closes.clicked() {
                tiles::put_away(name);
            }
        }
        resizes(ui, all, &w, size, over);
    });
    rests(ctx, name);
    // A clock ticks by itself: beside a game only with the minutes.
    let running = tile.rows.iter().any(|r| r.until.is_some());
    if tile.clock.is_some() || running {
        let now = Utc::now().timestamp_millis();
        let step = if running || !crate::hud_feel::game_in_front() { 1000 } else { 60_000 };
        ctx.request_repaint_after(Duration::from_millis((step - now.rem_euclid(step)) as u64 + 15));
    }
}

/// By its lower right corner Sir draws it larger or smaller; its shape stays.
fn resizes(ui: &egui::Ui, all: Rect, w: &Widget, size: Vec2, over: bool) {
    let id = egui::Id::new("widget_size");
    let response = ui.interact(Rect::from_min_max(all.max - Vec2::splat(20.0), all.max), id, Sense::drag()).on_hover_cursor(egui::CursorIcon::ResizeNwSe);
    let whole = size / w.size;
    if response.dragged() || response.drag_stopped() {
        let at = response.interact_pointer_pos().map_or(size, |at| at - all.min);
        // (How far beside the corner he took hold of it.)
        if response.drag_started() {
            ui.data_mut(|d| d.insert_temp(id, size - at));
        }
        let beside: Vec2 = ui.data(|d| d.get_temp(id)).unwrap_or_default();
        tiles::sized(&w.name, (at + beside).dot(whole) / whole.length_sq().max(1.0), response.drag_stopped());
    }
    if over || response.dragged() {
        let (t, corner) = (holo::theme(), all.max - Vec2::splat(4.5));
        for arm in [5.0, 9.0] {
            holo::path(ui.painter(), &[corner - vec2(arm, 0.0), corner - vec2(0.0, arm)], if response.hovered() || response.dragged() { t.hot() } else { t.muted() });
        }
    }
}

/// Where Sir let go of it is its place.
fn rests(ctx: &egui::Context, name: &str) {
    let mut dragged = lock(&DRAGGED);
    let Some((_, last, since)) = dragged.as_mut().filter(|(of, ..)| of == name) else { return };
    let (outer, ppp) = (ctx.input(|i| i.viewport().outer_rect.map(|r| r.min)), ctx.pixels_per_point());
    let Some(at) = outer else { return *dragged = None };
    if at != *last {
        (*last, *since) = (at, Instant::now());
    }
    if since.elapsed() < Duration::from_millis(500) {
        return ctx.request_repaint_after(Duration::from_millis(120));
    }
    // (He may only have paused: what follows within twenty seconds is still his hand.)
    if since.elapsed() > Duration::from_secs(20) {
        *dragged = None;
    }
    drop(dragged);
    tiles::moved(name, [(at.x * ppp).round() as i32, (at.y * ppp).round() as i32]);
}

// ----------------------------------------------------------------------------------------- where they stand ----

/// How large the widget is, in pixels: as last laid out, else about.
fn pixels(name: &str) -> [i32; 2] {
    let scale = crate::gui::points_scale();
    let size = lock(&SHOWN).1.iter().find(|(w, ..)| w.name == name).map_or(vec2(WIDE, 150.0), |(.., size)| *size);
    [(size.x * scale) as i32, (size.y * scale) as i32]
}

/// The first free place down the right edge of the monitor he named, else of the one he uses, and on in columns to its left.
fn free_spot(name: &str, on: Option<usize>) -> Option<[i32; 2]> {
    let monitors = crate::monitors::recent();
    let [l, t, r, b] = monitors.iter().find(|m| Some(m.index) == on).cloned().or_else(|| crate::wallpaper::monitor_in_use(&monitors))?.work;
    let gap = (GAP * crate::gui::points_scale()) as i32;
    let taken: Vec<[i32; 4]> = tiles::all().iter().filter(|w| w.screen && w.name != name).filter_map(|w| { let ([x, y], [w, h]) = (w.at?, pixels(&w.name)); Some([x, y, x + w, y + h]) }).collect();
    Some(first_free([l + gap, t + gap, r - gap, b - gap], pixels(name), gap, &taken))
}

fn first_free([l, t, r, b]: [i32; 4], [w, h]: [i32; 2], gap: i32, taken: &[[i32; 4]]) -> [i32; 2] {
    let mut x = r - w;
    while x >= l {
        let mut y = t;
        while y + h <= b {
            // (The next one that stands in the way: on below it.)
            match taken.iter().filter(|[tl, tt, tr, tb]| x < *tr && *tl < x + w && y < *tb && *tt < y + h).map(|[.., tb]| *tb).max() {
                Some(below) => y = below + gap,
                None => return [x, y],
            }
        }
        x -= w + gap;
    }
    [r - w, t]
}

/// "To the top left": the corner of the monitor it stands on.
pub fn corner(name: &str, spot: &str) -> Option<[i32; 2]> {
    let monitors = crate::monitors::recent();
    let at = tiles::all().into_iter().find(|w| w.name == name)?.at;
    let on = at.and_then(|[x, y]| crate::monitors::monitor_at(&monitors, x, y)).and_then(|n| monitors.iter().find(|m| m.index == n).cloned()).or_else(|| crate::wallpaper::monitor_in_use(&monitors))?;
    let ([l, t, r, b], [w, h], gap) = (on.work, pixels(name), (GAP * crate::gui::points_scale()) as i32);
    let y = if spot.contains("bottom") { b - gap - h } else if spot.contains("top") { t + gap } else { at.map_or(t + gap, |[_, y]| y) };
    Some([if spot.contains("left") { l + gap } else { r - gap - w }, y])
}

/// Kept on a monitor that is there: one that was switched off takes no widget with it.
fn on_a_screen([x, y]: [i32; 2], size: Vec2) -> [i32; 2] {
    let monitors = crate::monitors::recent();
    let (w, h) = (size.x as i32, size.y as i32);
    if monitors.iter().any(|m| x + w / 2 >= m.rect[0] && x + w / 2 < m.rect[2] && y + 20 >= m.rect[1] && y + 20 < m.rect[3]) {
        return [x, y];
    }
    let away = |m: &crate::monitors::Monitor| { let [l, t, r, b] = m.work; (l - x).max(x - r).max(0) + (t - y).max(y - b).max(0) };
    monitors.iter().min_by_key(|m| away(m)).map_or([x, y], |m| { let [l, t, r, b] = m.work; [x.min(r - w - 20).max(l + 20), y.min(b - h - 20).max(t + 20)] })
}

/// Where it stands whole on its monitor, once it was made larger. (One that Sir drew off its edge by hand stays there.)
pub fn kept_whole(w: &Widget) -> Option<[i32; 2]> {
    let size = lock(&SHOWN).1.iter().find(|(was, ..)| was.name == w.name).map(|(was, _, size)| *size * (w.size / was.size) * crate::gui::points_scale())?;
    whole_at(w.at?, [size.x as i32, size.y as i32])
}

fn whole_at([x, y]: [i32; 2], [w, h]: [i32; 2]) -> Option<[i32; 2]> {
    let monitors = crate::monitors::recent();
    let [l, t, r, b] = monitors.iter().find(|m| { let [l, t, r, b] = m.rect; (l..r).contains(&(x + 20)) && (t..b).contains(&(y + 20)) })?.work;
    Some([x.min(r - w).max(l), y.min(b - h).max(t)])
}

/// Whether his windows hide the widget (on the desktop, where it goes).
pub fn covered(name: &str) -> bool {
    let Some(w) = tiles::all().into_iter().find(|w| w.name == name && !w.front) else { return false };
    let ([w, h], Some([x, y])) = (pixels(name), w.at.or_else(|| free_spot(name, w.monitor))) else { return false };
    crate::wallpaper::covered_share([x, y, x + w, y + h]) > 0.5
}

// ------------------------------------------------------------------------------------------- how they look ----

/// Draws a tile from `at` down at the size `k`, and says how high it is.
fn paint(p: &egui::Painter, at: Pos2, tile: &Tile, k: f32) -> f32 {
    let t = holo::theme();
    let seen = if tile.old { 0.5 } else { 1.0 };
    let (ink, muted) = (a(t.ink(), seen), a(t.muted(), seen));
    let (left, inner) = (at.x + PAD * k, (WIDE - 2.0 * PAD) * k);
    let right = left + inner;
    let mut y = at.y + 12.0 * k;
    if !tile.label.is_empty() {
        let label = holo::galley_within(p, Face::Label, &tile.label, 8.0 * k.max(1.0), muted, inner - 24.0 * k);
        let (w, h) = (label.size().x, label.size().y);
        p.galley(pos2(left, y), label, muted);
        holo::rule(p, pos2(left + w + 9.0 * k, y + h / 2.0), pos2(right, y + h / 2.0), a(t.ink(), 0.13));
        y += h + 9.0 * k;
    }
    if let Some((texture, size)) = cover(p.ctx(), &tile.cover) {
        // (A film's wide picture keeps its shape, as far as it is no strip.)
        let r = Rect::from_min_size(pos2(left, y), vec2(inner, inner / (size.x / size.y.max(1.0)).clamp(1.0, 1.8)));
        let (uv, corners) = (crate::hud_board::cover_uv([size.x as usize, size.y as usize], r), holo::plate(r, [0.0, 0.0, 14.0 * k, 0.0]));
        let mut mesh = egui::Mesh::with_texture(texture);
        mesh.vertices = corners.iter().map(|at| egui::epaint::Vertex { pos: *at, uv: uv.lerp_inside((*at - r.min) / r.size()), color: a(Color32::WHITE, seen) }).collect();
        (2..corners.len() as u32).for_each(|n| mesh.add_triangle(0, n - 1, n));
        p.add(mesh);
        holo::outline(p, &corners, a(t.ink(), 0.22 * seen));
        y = r.bottom() + 10.0 * k;
    }
    if let Some(ahead) = tile.clock {
        let now = Utc::now().naive_utc() + Span::seconds(ahead.into());
        let (time, small) = if tile.twelve { (now.format("%-I:%M"), now.format("%p")) } else { (now.format("%H:%M"), now.format("%S")) };
        let (time, small) = (time.to_string(), small.to_string());
        let big = holo::text(p, pos2(left - 1.0, y), Align2::LEFT_TOP, Face::Figure, &time, 50.0 * k, ink);
        if tile.twelve || !crate::hud_feel::game_in_front() {
            holo::text(p, pos2(big.right() + 7.0 * k, big.bottom() - 10.0 * k), Align2::LEFT_BOTTOM, Face::Figure, &small, 17.0 * k, a(t.accent(), seen));
        }
        y = big.bottom() + 1.0 * k;
        holo::text(p, pos2(left, y), Align2::LEFT_TOP, Face::Body, &now.format("%A, %-d %B").to_string(), 13.5 * k, muted);
        y += 19.0 * k;
    }
    if !tile.icon.is_empty() || !tile.big.is_empty() {
        let mut x = left;
        let high = 42.0 * k;
        if !tile.icon.is_empty() {
            let side = 40.0 * k;
            let mut light = holo::Light::new(p);
            for line in &tile.icon {
                let points: Vec<Pos2> = line.iter().map(|[px, py]| pos2(x + px / 24.0 * side, y + (high - side) / 2.0 + py / 24.0 * side)).collect();
                light.neon(&points, false, (1.35 * k).max(holo::px(p)), a(t.accent(), seen), 0.45);
            }
            light.paint(p);
            x += side + 11.0 * k;
        }
        // (A long figure is made to fit.)
        let mut size = 40.0 * k;
        let wide = holo::galley(p, Face::Figure, &tile.big, size, ink).size().x;
        size *= ((right - x) / wide.max(1.0)).clamp(0.4, 1.0);
        let big = holo::text(p, pos2(x, y + high / 2.0), Align2::LEFT_CENTER, Face::Figure, &tile.big, size, ink);
        let room = right - big.right() - 9.0 * k;
        if !tile.after.is_empty() && room > 30.0 * k {
            let after = holo::galley_within(p, Face::Body, &tile.after, 12.5 * k, muted, room);
            p.galley(pos2(big.right() + 9.0 * k, y + high / 2.0 + size * 0.3 - after.size().y), after, muted);
        }
        y += high + 4.0 * k;
    }
    if !tile.line.is_empty() {
        let (face, size, colour) = if tile.big.is_empty() { (Face::Strong, 15.0, ink) } else { (Face::Body, 13.0, muted) };
        y += holo::wrapped(p, pos2(left, y), inner, face, &tile.line, size * k, colour, 4) + 3.0 * k;
    }
    if !tile.rows.is_empty() && !(tile.big.is_empty() && tile.line.is_empty()) {
        y += 5.0 * k;
    }
    for row in &tile.rows {
        let value = row.until.map_or_else(|| row.right.clone(), |at| left_until(at - Utc::now().timestamp_millis()));
        let value = holo::galley_within(p, Face::Strong, &value, 13.0 * k, ink, inner * 0.62);
        let name = holo::galley_within(p, Face::Body, &row.left, 13.0 * k, if value.size().x > 1.0 { muted } else { ink }, inner - value.size().x - 10.0 * k);
        p.galley(pos2(left, y), name, muted);
        p.galley(pos2(right - value.size().x, y), value, ink);
        y += 19.0 * k;
        if let Some(share) = row.share {
            let (y1, end) = (y + 0.5, left + inner * share);
            holo::rule(p, pos2(left, y1), pos2(right, y1), a(t.ink(), 0.16));
            p.rect_filled(Rect::from_min_max(pos2(left, y1 - 1.0 * k), pos2(end, y1 + 1.0 * k)), 0.0, a(t.accent(), 0.85 * seen));
            p.rect_filled(Rect::from_min_max(pos2((end - 2.0 * k).max(left), y1 - 2.0 * k), pos2(end, y1 + 2.0 * k)), 0.0, a(t.hot(), seen));
            y += 9.0 * k;
        }
    }
    y + 10.0 * k - at.y
}

/// The song's picture as a texture of this context, and how large it is.
fn cover(ctx: &egui::Context, of: &str) -> Option<(egui::TextureId, Vec2)> {
    if of.is_empty() {
        return None;
    }
    let id = egui::Id::new("widget_cover");
    let kept: Option<(String, egui::TextureHandle)> = ctx.data(|d| d.get_temp(id));
    let there = kept.as_ref().filter(|(was, _)| was == of).map(|(_, handle)| handle.clone());
    let handle = match there {
        Some(handle) => handle,
        None => {
            let handle = ctx.load_texture("widget_cover", egui::ImageData::Color(tiles::cover(of)?), egui::TextureOptions::LINEAR);
            ctx.data_mut(|d| d.insert_temp(id, (of.to_string(), handle.clone())));
            handle
        }
    };
    Some((handle.id(), handle.size_vec2()))
}

/// "4:05", "1:02:30".
fn left_until(ms: i64) -> String {
    let s = (ms.max(0) + 500) / 1000;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tiles::Row;
    use crate::visual_ui_verifier as visual;

    #[test]
    fn a_new_widget_finds_its_own_place() {
        let work = [20, 20, 1900, 1020];
        let first = first_free(work, [240, 150], 22, &[]);
        assert_eq!(first, [1660, 20]);
        let mut taken = vec![[1660, 20, 1900, 170]];
        for _ in 0..9 {
            let at = first_free(work, [240, 200], 22, &taken);
            let new = [at[0], at[1], at[0] + 240, at[1] + 200];
            assert!(taken.iter().all(|t| new[0] >= t[2] || t[0] >= new[2] || new[1] >= t[3] || t[1] >= new[3]), "{new:?} on {taken:?}");
            assert!(new[0] >= 20 && new[3] <= 1020, "{new:?}");
            taken.push(new);
        }
        crate::monitors::pretend(Some(vec![crate::monitors::Monitor { index: 1, name: "A".into(), rect: [0, 0, 1920, 1080], work: [0, 0, 1920, 1040], primary: true }]));
        assert_eq!(on_a_screen([1600, 40], vec2(240.0, 150.0)), [1600, 40]);
        assert_eq!(on_a_screen([3000, 40], vec2(240.0, 150.0)), [1660, 40], "its monitor is off");
        assert_eq!((whole_at([1660, 40], [476, 300]), whole_at([100, 900], [476, 300]), whole_at([100, 40], [476, 300]), whole_at([3000, 40], [476, 300])), (Some([1444, 40]), Some([100, 740]), Some([100, 40]), None));
        crate::monitors::pretend(None);
        assert_eq!((left_until(245_000), left_until(3_750_400), left_until(-5)), ("4:05".into(), "1:02:30".into(), "0:00".into()));
    }

    /// Every kind side by side: each whole in its frame, no word over another.
    #[test]
    fn every_widget_stands_whole_in_its_frame() {
        let _look = crate::holo_theme::look_for_pictures();
        let row = |left: &str, right: &str, share: Option<f32>| Row { left: left.into(), right: right.into(), share, until: None };
        let rain = tiles::tests::rain();
        let tiles = [
            Tile { clock: Some(3600), ..Tile::default() },
            rain,
            Tile { label: "Next".into(), rows: vec![row("11:00", "Call with Max", None), row("14:30", "Dentist", None), row("Thu 08:00", "Physics · 204", None)], ..Tile::default() },
            Tile { label: "This PC".into(), rows: vec![row("Processor", "12 %", Some(0.12)), row("Graphics card", "64 % · 58°", Some(0.64)), row("Memory", "14 of 31 GB", Some(0.45))], ..Tile::default() },
            Tile { label: "bitcoin price".into(), big: "82,300.50 €".into(), line: "Up 1.2 % since yesterday.".into(), ..Tile::default() },
            Tile { label: "Now playing".into(), cover: tiles::tests::a_cover([300, 300]), line: "A song with a rather long name that needs two lines".into(), rows: vec![row("The band", "", None)], ..Tile::default() },
            Tile { label: "quote of the day".into(), line: "Small steps, taken daily, carry you further than one great leap.".into(), old: true, ..Tile::default() },
        ];
        let mut stage = visual::Stage::new(vec2(1080.0, 760.0));
        let frame = stage.frames(2, &mut |ctx| {
            let p = ctx.layer_painter(egui::LayerId::background());
            p.rect_filled(ctx.screen_rect(), 0.0, Color32::BLACK);
            let mut ghost = p.clone();
            ghost.set_opacity(0.0);
            let (mut x, mut y) = (20.0, 20.0);
            for (n, tile) in tiles.iter().enumerate() {
                let k = if n == 6 { 1.25 } else { 1.0 };
                let size = vec2(WIDE * k, paint(&ghost, Pos2::ZERO, tile, k));
                if y + size.y > 740.0 {
                    (x, y) = (x + WIDE + 24.0, 20.0);
                }
                let at = Rect::from_min_size(pos2(x, y), size);
                crate::holo_frame::card(&p, at, 0.0, 1.0);
                paint(&p.with_clip_rect(at), at.min, tile, k);
                y += size.y + 22.0;
            }
        });
        stage.raster(&frame).save("widgets");
        assert_eq!(visual::clipped_text(&frame), Vec::<String>::new());
        assert_eq!(visual::text_over_text(&frame), Vec::<String>::new());
    }
}
