//! Sir's widgets on his desktop (`tiles`): each a small window of its own, on the desktop under his other windows or in
//! front of them, dragged where he wants it. It draws only when what it shows has changed, a clock at its next tick.

use crate::crash_guard::lock;
use crate::holo;
use crate::tiles::{self, Widget};
use crate::widget_face::{self, Shown, WIDE};
use chrono::Utc;
use eframe::egui::{self, pos2, vec2, Pos2, Rect, Sense, Vec2, ViewportBuilder, ViewportCommand, ViewportId};
use serde_json::json;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const TITLE: &str = "J.A.I. widget";
/// From the edges of the screen, and from one to the next (points).
const GAP: f32 = 22.0;

/// What stands there as last laid out: the widget, what it shows and how large that is (points).
static SHOWN: Mutex<(u64, Vec<(Widget, Shown, Vec2)>)> = Mutex::new((0, Vec::new()));
/// The one Sir drags: where it was last seen, and since when it is there.
static DRAGGED: Mutex<Option<(String, Pos2, Instant)>> = Mutex::new(None);
/// Since when each window stands the way it does (in front or not).
static DRESSED: Mutex<Option<HashMap<String, (bool, Instant)>>> = Mutex::new(None);
/// One is larger than it was, or stands elsewhere: the others may have to make room.
static GROWN: AtomicBool = AtomicBool::new(false);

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
        let now: Vec<(Widget, Shown, Vec2)> = tiles::on_screen().into_iter().map(|(w, seen)| { let size = vec2(seen.width(w.size), widget_face::height(ctx, &seen, w.size)); (w, seen, size) }).collect();
        for (w, seen, _) in &now {
            if !shown.1.iter().any(|(before, was, _)| before == w && was == seen) {
                ctx.request_repaint_of(id(&w.name));
            }
        }
        if now.iter().any(|(w, _, size)| !shown.1.iter().any(|(was, _, before)| was.name == w.name && was.at == w.at && before == size)) {
            GROWN.store(true, Ordering::Relaxed);
        }
        *shown = (turn, now);
    }
    let all = shown.1.clone();
    drop(shown);
    let held = tiles::in_hand() || lock(&DRAGGED).as_ref().is_some_and(|(.., since)| since.elapsed() < Duration::from_millis(600));
    if !held && GROWN.swap(false, Ordering::Relaxed) {
        let (monitors, scale) = (crate::monitors::recent(), crate::gui::points_scale());
        let gap = (GAP * scale) as i32;
        let work = |[x, y]: [i32; 2]| {
            let [l, t, r, b] = monitors.iter().find(|m| Some(m.index) == crate::monitors::monitor_at(&monitors, x, y))?.work;
            Some([l + gap, t + gap, r - gap, b - gap])
        };
        let stand: Vec<(&Widget, [i32; 2])> = all.iter().map(|(w, _, size)| (w, [(size.x * scale) as i32, (size.y * scale) as i32])).collect();
        for (name, at) in settled(&stand, work, gap) {
            tiles::placed(&name, at);
        }
    }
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
            // (Its first place: kept from now on.)
            if let Some(at) = free_spot(&w.name, w.monitor) {
                tiles::placed(&w.name, at);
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
    let Some((w, shown, size)) = lock(&SHOWN).1.iter().find(|(w, ..)| w.name == name).cloned() else { return };
    egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
        let all = ui.max_rect();
        // (With clicks of its own it is dragged only once the pointer moves: a key in it is pressed, not carried away.)
        let response = ui.interact(all, egui::Id::new("widget"), Sense::click_and_drag());
        crate::room_camera::takes_hold(&response, true, 0.0);
        if response.drag_started() {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
            *lock(&DRAGGED) = Some((name.to_string(), Pos2::ZERO, Instant::now()));
        }
        let pointer = ctx.input(|i| i.pointer.latest_pos()).filter(|at| all.contains(*at));
        let over = pointer.is_some();
        if over || !shown.bare {
            crate::holo_frame::card(ui.painter(), all.shrink(0.5), if over { 0.6 } else { 0.0 }, 1.0);
        }
        let (_, hits) = widget_face::paint(ui.painter(), all.min, &shown, w.size, pointer);
        for (n, hit) in hits.iter().enumerate() {
            if ui.interact(hit.at, egui::Id::new(("widget_key", n)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                tiles::press(&hit.does);
            }
        }
        if over {
            for (n, (id, says)) in [("widget_away", "Take it off the screen"), ("widget_edit", "Change it in the widget studio")].into_iter().enumerate() {
                let mark = Rect::from_center_size(pos2(all.right() - 13.0 - 22.0 * n as f32, all.top() + 14.0), vec2(20.0, 20.0));
                let response = ui.interact(mark, egui::Id::new(id), Sense::click()).on_hover_text(says);
                let (t, c, p) = (holo::theme(), mark.center(), ui.painter());
                let ink = if response.hovered() { t.hot() } else { t.muted() };
                crate::holo_frame::glass(p, &holo::plate(mark.shrink(3.0), [0.0; 4]), 1.0);
                // (A cross; and two sliders.)
                for side in [1.0, -1.0] {
                    if n == 0 {
                        holo::path(p, &[c - vec2(3.5, 3.5 * side), c + vec2(3.5, 3.5 * side)], ink);
                    } else {
                        holo::rule(p, c + vec2(-4.5, 2.5 * side), c + vec2(4.5, 2.5 * side), ink);
                        p.circle_filled(c + vec2(2.0, 2.5) * side, 1.7, ink);
                    }
                }
                if response.clicked() {
                    if n == 0 { tiles::put_away(name) } else { tiles::in_studio(json!({ "action": "studio", "what": name })) }
                }
            }
        }
        widens(ui, all, &w);
        resizes(ui, all, &w, size, over);
    });
    rests(ctx, name);
    // A clock ticks by itself, a drawing moves. (Where his windows hide it, it looks once a second whether they still do.)
    if let Some(step) = shown.beats() {
        let step = if step < 1000 && covered(name) { 1000 } else { step };
        let wait = if step < 1000 { step } else { step - Utc::now().timestamp_millis().rem_euclid(step) + 15 };
        ctx.request_repaint_after(Duration::from_millis(wait as u64));
    }
}

/// By its right edge Sir draws it wider or narrower.
fn widens(ui: &egui::Ui, all: Rect, w: &Widget) {
    let id = egui::Id::new("widget_width");
    let edge = Rect::from_min_max(pos2(all.right() - 7.0, all.top() + 28.0), pos2(all.right(), (all.bottom() - 22.0).max(all.top() + 28.0)));
    let response = ui.interact(edge, id, Sense::drag()).on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
    if response.dragged() || response.drag_stopped() {
        let at = response.interact_pointer_pos().map_or(all.width(), |at| at.x - all.left());
        if response.drag_started() {
            ui.data_mut(|d| d.insert_temp(id, all.width() - at));
        }
        let beside: f32 = ui.data(|d| d.get_temp(id)).unwrap_or_default();
        tiles::widened(&w.name, (at + beside) / (WIDE * w.size), response.drag_stopped());
    }
    if response.hovered() || response.dragged() {
        let x = all.right() - 2.5;
        holo::rule(ui.painter(), pos2(x, all.center().y - 12.0), pos2(x, all.center().y + 12.0), holo::theme().hot());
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
    let size = pixels(name);
    Some(first_free([l + gap, t + gap, r - gap, b - gap], size, gap, &taken).unwrap_or([r - gap - size[0], t + gap]))
}

fn first_free([l, t, r, b]: [i32; 4], [w, h]: [i32; 2], gap: i32, taken: &[[i32; 4]]) -> Option<[i32; 2]> {
    let mut x = r - w;
    while x >= l {
        if let Some(at) = below([x, t], [w, h], b, gap, taken) {
            return Some(at);
        }
        x -= w + gap;
    }
    None
}

/// From there down that column: the first place with room.
fn below([x, mut y]: [i32; 2], [w, h]: [i32; 2], b: i32, gap: i32, taken: &[[i32; 4]]) -> Option<[i32; 2]> {
    while y + h <= b {
        // (The next one that stands in the way: on below it.)
        match taken.iter().filter(|other| meet(other, &[x, y, x + w, y + h], 0)).map(|[.., tb]| *tb).max() {
            Some(below) => y = below + gap,
            None => return Some([x, y]),
        }
    }
    None
}

/// Whether two of them lie over each other, or nearer than `room`.
fn meet([l, t, r, b]: &[i32; 4], [ol, ot, or, ob]: &[i32; 4], room: i32) -> bool {
    l - room < *or && ol - room < *r && t - room < *ob && ot - room < *b
}

/// Those he placed himself make room once one has grown: on down their column, else at the next free place. (What Sir put
/// somewhere stays there, and so does all of it where there is no room.)
fn settled(all: &[(&Widget, [i32; 2])], work: impl Fn([i32; 2]) -> Option<[i32; 4]>, gap: i32) -> Vec<(String, [i32; 2])> {
    let over = |[x, y]: [i32; 2], [w, h]: [i32; 2]| [x, y, x + w, y + h];
    let mut stand: Vec<(&Widget, [i32; 2], [i32; 4])> = all.iter().filter_map(|(w, size)| Some((*w, *size, over(w.at?, *size)))).collect();
    stand.sort_by_key(|(w, _, at)| (w.placed, at[1], w.turn));
    let mut moves = Vec::new();
    for n in 0..stand.len() {
        let (w, size, at) = stand[n];
        let Some(work) = work([at[0], at[1]]).filter(|_| w.placed) else { continue };
        let before: Vec<[i32; 4]> = stand[..n].iter().map(|(.., at)| *at).collect();
        if at[3] <= work[3] + gap / 2 && !before.iter().any(|other| meet(other, &at, gap / 2)) {
            continue;
        }
        let others: Vec<[i32; 4]> = stand.iter().enumerate().filter(|(other, _)| *other != n).map(|(_, (.., at))| *at).collect();
        if let Some(new) = below([at[0].min(work[2] - size[0]), at[1]], size, work[3], gap, &before).or_else(|| first_free(work, size, gap, &others)) {
            stand[n].2 = over(new, size);
            moves.push((w.name.clone(), new));
        }
    }
    moves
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
    let size = lock(&SHOWN).1.iter().find(|(was, ..)| was.name == w.name).map(|(was, _, size)| vec2(size.x / was.design.wide * w.design.wide, size.y) * (w.size / was.size) * crate::gui::points_scale())?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_widget_finds_its_own_place() {
        let work = [20, 20, 1900, 1020];
        let first = first_free(work, [240, 150], 22, &[]);
        assert_eq!(first, Some([1660, 20]));
        let mut taken = vec![[1660, 20, 1900, 170]];
        for _ in 0..9 {
            let at = first_free(work, [240, 200], 22, &taken).expect("room for ten");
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
    }

    #[test]
    fn those_below_make_room_when_one_has_grown() {
        let one = |name: &str, placed: bool, at: [i32; 2]| Widget { name: name.into(), placed, at: Some(at), ..Widget::default() };
        let work = |_: [i32; 2]| Some([20, 20, 1900, 1020]);
        let [a, b, c, own] = [one("a", true, [1660, 20]), one("b", true, [1660, 192]), one("c", true, [1660, 500]), one("own", false, [1398, 20])];
        let moves = |heights: [i32; 4]| settled(&[&a, &b, &c, &own].into_iter().zip(heights).map(|(w, h)| (w, [240, h])).collect::<Vec<_>>(), work, 22);
        let to = |name: &str, at: [i32; 2]| (name.to_string(), at);
        assert_eq!(moves([150, 280, 200, 900]), []);
        assert_eq!(moves([400, 300, 200, 900]), [to("b", [1660, 442]), to("c", [1660, 764])]);
        // No room left in that column: the next one that has some.
        assert_eq!(moves([400, 300, 300, 300]), [to("b", [1660, 442]), to("c", [1398, 342])]);
        // What Sir put there himself stays, and the others go out of its way.
        let mine = Widget { placed: false, ..b.clone() };
        assert_eq!(settled(&[(&a, [240, 400]), (&mine, [240, 300])], work, 22), [to("a", [1660, 514])]);
    }
}
