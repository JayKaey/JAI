//! The window tiler: Sir's open program windows arranged on a monitor in one go ("tile my
//! windows side by side", "put my windows in a grid on monitor 2", "main and stack").
//!
//! The layouts are plain geometry on the monitor's work area (the taskbar stays free): columns,
//! rows, a grid, or one main window with the others stacked beside it. Only ordinary program
//! windows that are open on that monitor are moved — never a minimised one, never JAI's own
//! HUD — front-most first, at most nine. Programs Sir names are fetched from wherever they
//! stand. A maximised window is restored first so that it takes its cell.

use crate::features::{spoken, str_arg};
use crate::monitors::Monitor;
use serde_json::{json, Value};

/// The most windows one layout takes (more would be slivers).
pub const MAX_WINDOWS: usize = 9;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// Columns of equal width.
    SideBySide,
    /// Rows of equal height.
    Rows,
    /// As square a grid as the count allows; a short last row is stretched.
    Grid,
    /// The first window on the left 60 %, the others stacked on the right.
    MainAndStack,
}

impl Layout {
    pub fn label(self) -> &'static str {
        match self {
            Layout::SideBySide => "side by side",
            Layout::Rows => "in rows",
            Layout::Grid => "in a grid",
            Layout::MainAndStack => "as main and stack",
        }
    }
}

/// The layout a word or phrase means (None: no layout named; the caller picks by count).
pub fn parse_layout(text: &str) -> Option<Layout> {
    let t = text.to_lowercase();
    if ["main", "stack", "focus", "haupt"].iter().any(|w| t.contains(w)) {
        Some(Layout::MainAndStack)
    } else if ["grid", "raster", "kachel", "quarters", "2x2"].iter().any(|w| t.contains(w)) {
        Some(Layout::Grid)
    } else if ["row", "stacked", "on top of each other", "untereinander", "übereinander", "zeilen"].iter().any(|w| t.contains(w)) {
        Some(Layout::Rows)
    } else if ["side by side", "side_by_side", "column", "next to each other", "nebeneinander", "spalten", "split"].iter().any(|w| t.contains(w)) {
        Some(Layout::SideBySide)
    } else {
        None
    }
}

/// The layout for `n` windows when none was named: two or three side by side, more in a grid.
pub fn default_layout(n: usize) -> Layout {
    if n <= 3 { Layout::SideBySide } else { Layout::Grid }
}

/// The cells of `layout` for `n` windows on the work area `[left, top, right, bottom]`, each as
/// `[x, y, width, height]`, in the order the windows take them. The cells cover the work area
/// exactly: no gap, no overlap. (KDE tiles through KWin's own quick tiles instead.)
#[cfg_attr(not(windows), allow(dead_code))]
pub fn cells(layout: Layout, [left, top, right, bottom]: [i32; 4], n: usize) -> Vec<[i32; 4]> {
    let (w, h) = ((right - left).max(1), (bottom - top).max(1));
    // `count` equal spans of `total`, the last taking the rounding remainder.
    let spans = |start: i32, total: i32, count: usize| -> Vec<(i32, i32)> {
        (0..count)
            .map(|i| {
                let a = start + (total as i64 * i as i64 / count as i64) as i32;
                let b = start + (total as i64 * (i as i64 + 1) / count as i64) as i32;
                (a, b - a)
            })
            .collect()
    };
    match (layout, n) {
        (_, 0) => Vec::new(),
        (_, 1) => vec![[left, top, w, h]],
        (Layout::SideBySide, _) => spans(left, w, n).into_iter().map(|(x, cw)| [x, top, cw, h]).collect(),
        (Layout::Rows, _) => spans(top, h, n).into_iter().map(|(y, ch)| [left, y, w, ch]).collect(),
        (Layout::Grid, _) => {
            let cols = (n as f64).sqrt().ceil() as usize;
            let rows = n.div_ceil(cols);
            let mut out = Vec::with_capacity(n);
            for (row, (y, ch)) in spans(top, h, rows).into_iter().enumerate() {
                // The last row holds what is left and fills the whole width.
                let in_row = if row + 1 == rows { n - cols * (rows - 1) } else { cols };
                out.extend(spans(left, w, in_row).into_iter().map(|(x, cw)| [x, y, cw, ch]));
            }
            out
        }
        (Layout::MainAndStack, _) => {
            let main = w * 3 / 5;
            let mut out = vec![[left, top, main, h]];
            out.extend(spans(top, h, n - 1).into_iter().map(|(y, ch)| [left + main, y, w - main, ch]));
            out
        }
    }
}

/// A window as the tiler sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    pub hwnd: isize,
    pub title: String,
    pub process: String,
    /// Visible bounds `[x, y, width, height]`.
    pub rect: [i32; 4],
    pub maximised: bool,
    pub minimised: bool,
    /// One of JAI's own windows.
    pub own: bool,
}

/// Whether a window stands on the monitor `[left, top, right, bottom]`, by its centre. (A
/// maximised one hangs a few pixels over its monitor; its centre does not.)
fn stands_on(c: &Candidate, monitor: [i32; 4]) -> bool {
    let (cx, cy) = (c.rect[0] + c.rect[2] / 2, c.rect[1] + c.rect[3] / 2);
    cx >= monitor[0] && cx < monitor[2] && cy >= monitor[1] && cy < monitor[3]
}

/// The windows to tile on a monitor: open there, not minimised, not JAI's own, front-most first,
/// at most `MAX_WINDOWS`.
pub fn pick(windows: &[Candidate], monitor: [i32; 4]) -> Vec<Candidate> {
    windows.iter().filter(|c| !c.minimised && !c.own && c.rect[2] > 0 && c.rect[3] > 0 && stands_on(c, monitor)).take(MAX_WINDOWS).cloned().collect()
}

/// The windows to lay out, and on which monitor. The programs `args` names come from wherever they
/// stand to where the first of them is ("put Discord next to the browser"; `find`: a program's
/// windows among `windows`), one of each, or all of the only one named.
fn chosen(args: &Value, windows: &[Candidate], front: Option<[i32; 4]>, monitors: &[Monitor], find: impl Fn(&str) -> Vec<isize>) -> Result<(Vec<Candidate>, Monitor), String> {
    let names = only(args);
    if names.is_empty() {
        let monitor = monitor_for(args, front, monitors)?;
        return Ok((pick(windows, monitor.rect), monitor));
    }
    let open = |name: &String| {
        let of_it: Vec<Candidate> = find(name).into_iter().filter_map(|id| windows.iter().find(|c| c.hwnd == id).cloned()).collect();
        let first = of_it.first().cloned().ok_or_else(|| format!("I see no window of {} here, Sir.", crate::apps::display_name(name)))?;
        let shown: Vec<Candidate> = of_it.into_iter().filter(|c| !c.minimised).collect();
        Ok::<_, String>(if names.len() == 1 && shown.len() > 1 { shown } else { vec![first] })
    };
    let mut named = names.iter().map(open).collect::<Result<Vec<_>, _>>()?.concat();
    named.truncate(MAX_WINDOWS);
    let place = named.iter().find(|c| !c.minimised).map(|c| c.rect).or(front);
    Ok((named, monitor_for(args, place, monitors)?))
}

pub fn tool_definition() -> Value {
    json!({"type": "function", "function": {
        "name": "tile_windows",
        "description": "Arranges Sir's open program windows on one monitor: layout side_by_side, rows, grid or main_and_stack (default: side by side for up to three, a grid for more); monitor (1, 2, 'left', 'right', 'primary'; default: the monitor of the window in front); apps (only these programs). JAI's own HUD and minimised windows are left alone.",
        "parameters": {"type": "object", "properties": {
            "layout": {"type": "string", "enum": ["side_by_side", "rows", "grid", "main_and_stack"]},
            "monitor": {"type": "string"},
            "apps": {"type": "array", "items": {"type": "string"}}
        }, "required": []}
    }})
}

/// The monitor to tile on: the one named in `args`, else the one the window in front stands
/// on (`front`: its bounds x, y, width, height), else Sir's first one.
fn monitor_for(args: &Value, front: Option<[i32; 4]>, monitors: &[Monitor]) -> Result<Monitor, String> {
    let current = front.and_then(|r| crate::monitors::monitor_at(monitors, r[0] + r[2] / 2, r[1] + r[3] / 2));
    let index = match args.get("monitor").filter(|m| !m.is_null()) {
        Some(named) => crate::monitors::resolve(named, current, monitors).ok_or_else(|| format!("I can't find monitor {named}, Sir."))?,
        None => current.or_else(|| crate::monitors::primary(monitors).map(|m| m.index)).unwrap_or(1),
    };
    monitors.iter().find(|m| m.index == index).cloned().ok_or_else(|| "That monitor is gone, Sir.".to_string())
}

/// The programs `args` names, when it names some.
fn only(args: &Value) -> Vec<String> {
    let named = |name: &&str| !name.trim().is_empty() && !crate::windows_by_word::means_everything(name);
    args["apps"].as_array().map(|a| a.iter().filter_map(Value::as_str).filter(named).map(String::from).collect()).unwrap_or_default()
}

/// What the tool says it did.
fn said(moved: &[String], layout: Layout, monitor: usize) -> String {
    if moved.is_empty() {
        return spoken(format!("No windows to tile on monitor {monitor}."), format!("There's nothing open to tile on monitor {monitor}, Sir."));
    }
    let told = match moved {
        [one] => format!("{one} has monitor {monitor} to itself."),
        _ => format!("{} stand {} on monitor {monitor}.", crate::briefing::join_and(moved), layout.label()),
    };
    spoken(told, "")
}

/// KDE's own quick tiles (halves and quarters, as KWin's shortcuts name them) for the first
/// windows of `n` in `layout`; KDE moves no window to a place a program chooses, so four at
/// most. None for one window: it is maximised.
#[cfg_attr(windows, allow(dead_code))]
fn quick_tiles(layout: Layout, n: usize) -> &'static [&'static str] {
    match (layout, n) {
        (_, 0 | 1) => &[],
        (Layout::Rows, 2) => &["Top", "Bottom"],
        (_, 2) => &["Left", "Right"],
        (Layout::Rows, 3) => &["Top", "Bottom Left", "Bottom Right"],
        (Layout::Grid, 3) => &["Top Left", "Top Right", "Bottom"],
        (_, 3) => &["Left", "Top Right", "Bottom Right"],
        _ => &["Top Left", "Top Right", "Bottom Left", "Bottom Right"],
    }
}

/// Where a quick tile of that name lies on a monitor `[left, top, right, bottom]`.
#[cfg_attr(windows, allow(dead_code))]
fn tile_place(tile: &str, [left, top, right, bottom]: [i32; 4]) -> [i32; 4] {
    let has = |side: &str| tile.contains(side);
    let (half_w, half_h) = ((right - left) / 2, (bottom - top) / 2);
    [
        if has("Right") { left + half_w } else { left },
        if has("Bottom") { top + half_h } else { top },
        if has("Left") || has("Right") { half_w } else { right - left },
        if has("Top") || has("Bottom") { half_h } else { bottom - top },
    ]
}

/// Whether a window (`[x, y, width, height]`) stands in `cell` already, but for what a panel takes
/// of the monitor's height.
#[cfg_attr(windows, allow(dead_code))]
fn in_place(at: [i32; 4], cell: [i32; 4]) -> bool {
    (0..4).all(|i| (at[i] - cell[i]).abs() <= if i % 2 == 0 { 4 } else { 90 })
}

/// The `tile_windows` tool: moves the windows and says what it did.
#[cfg(windows)]
pub async fn run_tool(args: &Value) -> Result<String, String> {
    let monitors = crate::monitors::list();
    if monitors.is_empty() {
        return Err("I can't see a monitor to tile on, Sir.".to_string());
    }
    let own = std::process::id();
    let args = args.clone();
    let (moved, layout, monitor) = crate::win32::call(move || {
        let front = crate::win32::user_window().and_then(|w| crate::win32::window_state(w.hwnd)).map(|(r, _, _)| r);
        let open = crate::win32::app_windows();
        let windows: Vec<Candidate> = open
            .iter()
            .filter_map(|w| {
                let (rect, maximised, minimised) = crate::win32::window_state(w.hwnd)?;
                Some(Candidate { hwnd: w.hwnd, title: w.title.clone(), process: w.process.clone(), rect, maximised, minimised, own: w.pid == own })
            })
            .collect();
        let (chosen, monitor) = chosen(&args, &windows, front, &monitors, |name| crate::aside::windows_of(name).unwrap_or_default())?;
        // (A program he names leaves its full screen for it.)
        if !only(&args).is_empty() {
            chosen.iter().filter_map(|c| open.iter().find(|w| w.hwnd == c.hwnd)).for_each(crate::winctl::leave_fullscreen);
        }
        let layout = str_arg(&args, &["layout"]).and_then(parse_layout).unwrap_or_else(|| default_layout(chosen.len()));
        let mut moved: Vec<String> = Vec::new();
        for (window, cell) in chosen.iter().zip(cells(layout, monitor.work, chosen.len())) {
            if window.maximised || window.minimised {
                crate::win32::show_window(window.hwnd, crate::win32::WindowCmd::Restore);
                // (One that was maximised when it was minimised comes back maximised.)
                if window.minimised && crate::win32::window_state(window.hwnd).is_some_and(|(_, maximised, _)| maximised) {
                    crate::win32::show_window(window.hwnd, crate::win32::WindowCmd::Restore);
                }
            }
            if crate::win32::set_window_rect(window.hwnd, cell).is_ok() {
                crate::win32_desktop::raise(window.hwnd);
                moved.push(crate::screen_time::app_name(&window.process));
            }
        }
        Ok::<_, String>((moved, layout, monitor.index))
    })
    .await??;
    Ok(said(&moved, layout, monitor))
}

/// KDE: Plasma's window list and KDE's quick tiles, one window after the other (KDE tiles the
/// window in front).
#[cfg(not(windows))]
pub async fn run_tool(args: &Value) -> Result<String, String> {
    use crate::plasma::{self, state};
    if !plasma::available() {
        return Err("Tiling windows needs Windows or KDE Plasma, Sir.".to_string());
    }
    let monitors = crate::monitors::list();
    if monitors.is_empty() {
        return Err("I can't see a monitor to tile on, Sir.".to_string());
    }
    // (Those on the desktop he looks at: one on another would take him there.)
    let here = plasma::desktop();
    let all: Vec<plasma::Window> = plasma::windows().into_iter().filter(|w| !w.is(state::SKIP_TASKBAR) && w.on_desktop(&here)).collect();
    let own = std::process::id();
    // (`hwnd`: the window's place in `all`.)
    let windows: Vec<Candidate> = all
        .iter()
        .enumerate()
        .map(|(i, w)| Candidate {
            hwnd: i as isize,
            title: w.title.clone(),
            process: w.program(),
            rect: w.geometry,
            maximised: w.is(state::MAXIMIZED),
            minimised: w.is(state::MINIMIZED),
            own: w.pid == own,
        })
        .collect();
    let front = windows.iter().find(|c| !c.own && !c.minimised).map(|c| c.rect);
    let find = |name: &str| crate::aside::windows_of(name).unwrap_or_default().iter().filter_map(|id| all.iter().position(|w| w.uuid == *id)).map(|i| i as isize).collect::<Vec<_>>();
    let (chosen, monitor) = chosen(args, &windows, front, &monitors, find)?;
    let named = !only(args).is_empty();
    let layout = str_arg(args, &["layout"]).and_then(parse_layout).unwrap_or_else(|| default_layout(chosen.len()));
    let (tiles, index) = (quick_tiles(layout, chosen.len()), monitor.index);
    let moved = tokio::task::spawn_blocking(move || -> Result<Vec<String>, String> {
        let mut moved = Vec::new();
        for (i, window) in chosen.iter().take(tiles.len().max(1)).enumerate() {
            let uuid = &all[window.hwnd as usize].uuid;
            // (KDE tiles nothing that fills its screen: a program he names leaves it, another stays.)
            if all[window.hwnd as usize].is(state::FULLSCREEN) {
                if !named {
                    continue;
                }
                plasma::set_state(uuid, state::FULLSCREEN, false)?;
            }
            // (KDE tiles a window on the monitor it stands on.)
            if !stands_on(window, monitor.rect) {
                plasma::send_to_output(uuid, &monitor.name)?;
            }
            if window.minimised {
                plasma::set_state(uuid, state::MINIMIZED, false)?;
            }
            plasma::set_state(uuid, state::ACTIVE, true)?;
            std::thread::sleep(std::time::Duration::from_millis(150));
            let there = |tile: &str| plasma::windows().into_iter().find(|w| w.uuid == *uuid).is_some_and(|w| !w.is(state::MAXIMIZED) && in_place(w.geometry, tile_place(tile, monitor.rect)));
            match tiles.get(i) {
                // (One that has its place: told again, KDE would send it on to the next monitor.)
                Some(tile) if there(tile) => {}
                Some(tile) => crate::kde::kwin_shortcut(&format!("Window Quick Tile {tile}"))?,
                None => plasma::set_state(uuid, state::MAXIMIZED, true)?,
            }
            moved.push(crate::screen_time::app_name(&window.process));
        }
        Ok(moved)
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok(said(&moved, layout, index))
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: [i32; 4] = [0, 0, 2560, 1400];

    fn area(cells: &[[i32; 4]]) -> i64 {
        cells.iter().map(|c| c[2] as i64 * c[3] as i64).sum()
    }

    fn overlap(a: &[i32; 4], b: &[i32; 4]) -> bool {
        a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
    }

    #[test]
    fn every_layout_covers_the_work_area_exactly_without_overlap() {
        // Also a portrait monitor left of the main one (negative coordinates) and odd sizes.
        for work in [WORK, [-1080, -290, 0, 1590], [2560, 0, 5120, 1399], [0, 0, 1001, 777]] {
            let total = (work[2] - work[0]) as i64 * (work[3] - work[1]) as i64;
            for layout in [Layout::SideBySide, Layout::Rows, Layout::Grid, Layout::MainAndStack] {
                for n in 1..=MAX_WINDOWS {
                    let got = cells(layout, work, n);
                    assert_eq!(got.len(), n, "{layout:?} {n}");
                    assert_eq!(area(&got), total, "{layout:?} {n} on {work:?}: {got:?}");
                    for (i, a) in got.iter().enumerate() {
                        assert!(a[0] >= work[0] && a[1] >= work[1] && a[0] + a[2] <= work[2] && a[1] + a[3] <= work[3] && a[2] > 0 && a[3] > 0, "{layout:?} {n}: {a:?}");
                        assert!(got[i + 1..].iter().all(|b| !overlap(a, b)), "{layout:?} {n}: {got:?}");
                    }
                }
            }
            assert!(cells(Layout::Grid, work, 0).is_empty());
        }
        assert_eq!(cells(Layout::SideBySide, WORK, 2), vec![[0, 0, 1280, 1400], [1280, 0, 1280, 1400]]);
        assert_eq!(cells(Layout::MainAndStack, WORK, 3), vec![[0, 0, 1536, 1400], [1536, 0, 1024, 700], [1536, 700, 1024, 700]]);
        // Five in a grid: three on top, two below filling the width.
        assert_eq!(cells(Layout::Grid, WORK, 5)[3..], [[0, 700, 1280, 700], [1280, 700, 1280, 700]]);
    }

    #[test]
    fn layouts_are_understood_in_english_and_german() {
        assert_eq!(parse_layout("side by side"), Some(Layout::SideBySide));
        assert_eq!(parse_layout("nebeneinander"), Some(Layout::SideBySide));
        assert_eq!(parse_layout("in a grid"), Some(Layout::Grid));
        assert_eq!(parse_layout("im Raster"), Some(Layout::Grid));
        assert_eq!(parse_layout("in rows"), Some(Layout::Rows));
        assert_eq!(parse_layout("untereinander"), Some(Layout::Rows));
        assert_eq!(parse_layout("main_and_stack"), Some(Layout::MainAndStack));
        assert_eq!(parse_layout("somehow"), None);
        assert_eq!((default_layout(2), default_layout(3), default_layout(4)), (Layout::SideBySide, Layout::SideBySide, Layout::Grid));
    }

    #[test]
    fn the_monitor_named_or_in_front_is_the_one_tiled() {
        let m = |index: usize, rect: [i32; 4], primary: bool| Monitor { index, name: format!("DISPLAY{index}"), rect, work: rect, primary };
        let monitors = [m(1, [0, 0, 2560, 1440], true), m(2, [-1920, 0, 0, 1080], false), m(3, [2560, 0, 4480, 1080], false)];
        let tiled = |args: Value, front: Option<[i32; 4]>| monitor_for(&args, front, &monitors).map(|m| m.index);
        // (Until 2026-11-20 Sir's numbers, which count from 1, were taken as places in the list,
        // which count from 0: "monitor 2" tiled on the third, and the third was "gone".)
        assert_eq!(tiled(json!({"monitor": 2}), None), Ok(2));
        assert_eq!(tiled(json!({"monitor": "the left one"}), None), Ok(2));
        assert_eq!(tiled(json!({}), Some([2600, 100, 800, 600])), Ok(3), "the monitor of the window in front");
        assert_eq!(tiled(json!({"monitor": null}), None), Ok(1), "else Sir's first");
        assert!(tiled(json!({"monitor": 7}), None).is_err());
    }

    #[test]
    fn kde_tiles_halves_and_quarters_four_windows_at_most() {
        const KWIN: [&str; 8] = ["Left", "Right", "Top", "Bottom", "Top Left", "Top Right", "Bottom Left", "Bottom Right"];
        assert_eq!(quick_tiles(Layout::SideBySide, 2), ["Left", "Right"]);
        assert_eq!(quick_tiles(Layout::Rows, 2), ["Top", "Bottom"]);
        assert_eq!(quick_tiles(Layout::MainAndStack, 3), ["Left", "Top Right", "Bottom Right"]);
        assert!(quick_tiles(Layout::Grid, 1).is_empty(), "one window is maximised");
        for layout in [Layout::SideBySide, Layout::Rows, Layout::Grid, Layout::MainAndStack] {
            for n in 2..=MAX_WINDOWS {
                let tiles = quick_tiles(layout, n);
                assert_eq!(tiles.len(), n.min(4), "{layout:?} {n}");
                assert!(tiles.iter().all(|t| KWIN.contains(t)), "{layout:?} {n}: {tiles:?}");
            }
        }
    }

    #[test]
    fn only_open_program_windows_on_that_monitor_are_picked() {
        let window = |hwnd: isize, process: &str, rect: [i32; 4]| Candidate { hwnd, title: format!("{process} window"), process: process.to_string(), rect, maximised: false, minimised: false, own: false };
        let main = [0, 0, 2560, 1440];
        let windows = vec![
            window(1, "chrome.exe", [100, 100, 1200, 800]),
            Candidate { minimised: true, ..window(2, "Discord.exe", [200, 200, 900, 700]) },
            Candidate { own: true, ..window(3, "JAI.exe", [0, 0, 2560, 1440]) },
            window(4, "Code.exe", [2600, 50, 1500, 900]),
            // Maximised on the main monitor: it hangs 8 px over every edge.
            Candidate { maximised: true, ..window(5, "Spotify.exe", [-8, -8, 2576, 1456]) },
        ];
        let picked: Vec<isize> = pick(&windows, main).iter().map(|c| c.hwnd).collect();
        assert_eq!(picked, [1, 5], "not the minimised one, not JAI, not the one on the other monitor");
        let side = [2560, 0, 5120, 1440];
        assert_eq!(pick(&windows, side).iter().map(|c| c.hwnd).collect::<Vec<_>>(), [4]);
        let many: Vec<Candidate> = (0..14).map(|n| window(n, "notepad.exe", [10, 10, 400, 300])).collect();
        assert_eq!(pick(&many, main).len(), MAX_WINDOWS);
        // Those he names come from wherever they are to where the first of them stands.
        let monitors = [(1, main), (2, side)].map(|(index, rect)| Monitor { index, name: format!("DP-{index}"), rect, work: rect, primary: index == 1 });
        let find = |name: &str| ["", "chrome", "discord", "jai", "code", "spotify"].iter().position(|known| *known == name).map(|i| i as isize).into_iter().collect::<Vec<_>>();
        let of = |args: Value| chosen(&args, &windows, Some([0, 0, 800, 600]), &monitors, find).map(|(windows, monitor)| (windows.iter().map(|c| c.hwnd).collect::<Vec<_>>(), monitor.index));
        assert_eq!(of(json!({ "apps": ["chrome", "code"] })), Ok((vec![1, 4], 1)));
        assert_eq!(of(json!({ "apps": ["code", "chrome"] })), Ok((vec![4, 1], 2)));
        assert_eq!(of(json!({ "apps": ["discord", "code"] })), Ok((vec![2, 4], 2)), "a minimised one tells no place");
        assert_eq!(of(json!({ "apps": ["discord"] })), Ok((vec![2], 1)), "the monitor in front, then");
        assert_eq!(of(json!({ "apps": ["code", "chrome"], "monitor": 1 })), Ok((vec![4, 1], 1)));
        assert_eq!(of(json!({ "apps": ["everything"] })), Ok((vec![1, 5], 1)));
        assert_eq!(of(json!({ "apps": ["chrome", "steam"] })), Err("I see no window of Steam here, Sir.".to_string()));
        // All windows of the only program he names (not its minimised ones), one of each of several.
        let both = |args: Value| chosen(&args, &windows, None, &monitors, |name| if name == "browser" { vec![4, 1, 2] } else { vec![5] }).map(|(windows, _)| windows.iter().map(|c| c.hwnd).collect::<Vec<_>>());
        assert_eq!((both(json!({ "apps": ["browser"] })), both(json!({ "apps": ["browser", "spotify"] }))), (Ok(vec![4, 1]), Ok(vec![4, 5])));
        assert_eq!((tile_place("Left", side), tile_place("Bottom Right", main), tile_place("Top", side)), ([2560, 0, 1280, 1440], [1280, 720, 1280, 720], [2560, 0, 2560, 720]));
        // What stands in its half already is left there, whatever the panel takes of the height.
        assert!(in_place([0, 0, 1280, 1396], [0, 0, 1280, 1440]) && !in_place([1280, 0, 1280, 1396], [0, 0, 1280, 1440]) && !in_place([0, 0, 1100, 1396], [0, 0, 1280, 1440]));
        let two = ["KCalc".to_string(), "KWrite".to_string()];
        assert_eq!(said(&two, Layout::SideBySide, 2).lines().next(), Some("KCalc and KWrite stand side by side on monitor 2."));
        assert_eq!(said(&two[..1], Layout::SideBySide, 2).lines().next(), Some("KCalc has monitor 2 to itself."));
    }
}
