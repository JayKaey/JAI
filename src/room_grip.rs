//! A window in Sir's hand (`gestures::Act`): he carries it, or makes it larger and smaller. KWin
//! carries one as it does for a mouse with the Meta key, so it comes to the front, leaves its
//! full size and snaps in at the edges. For its size KWin asks here again and again: only a
//! script of its own may set it.
#[cfg(not(windows))]
use crate::{kde, plasma as desk};

#[cfg(not(windows))]
mod on_kde {
    use super::*;
    use eframe::egui::Vec2;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{mpsc, Mutex, Once};
    use std::time::Duration;

    const SCRIPT: &str = "jai-grip";
    const META: u32 = 125;
    /// How large the window is to be, and whether that was the last of it.
    static SIZE: Mutex<(f64, bool)> = Mutex::new((1., true));
    /// KWin's script knows the last of it.
    static TOLD: AtomicBool = AtomicBool::new(true);
    /// Who asked where the pointer is.
    static ASKS: Mutex<Option<mpsc::Sender<Vec2>>> = Mutex::new(None);

    struct Hand;

    #[zbus::interface(name = "org.jai.Hand")]
    impl Hand {
        fn size(&self) -> (f64, bool) {
            let size = *super::super::lock(&SIZE);
            TOLD.store(size.1, Ordering::Release);
            size
        }

        fn pointer(&self, at: &str) {
            let mut at = at.split(' ').filter_map(|n| n.parse().ok());
            if let (Some(x), Some(y), Some(asks)) = (at.next(), at.next(), super::super::lock(&ASKS).take()) {
                let _ = asks.send(Vec2::new(x, y));
            }
        }
    }

    /// Has KWin run a script that answers to `Hand` (`write` gets his name on the bus).
    fn run(name: &str, write: impl FnOnce(&str) -> String) -> Result<(), String> {
        static HAND: Once = Once::new();
        let bus = kde::bus()?;
        HAND.call_once(|| {
            if let Err(e) = bus.object_server().at("/org/jai/Hand", Hand) {
                tracing::warn!("[camera] {e}");
            }
        });
        // (In Sir's own runtime folder: what KWin runs is nobody else's to write.)
        let folder = std::env::var_os("XDG_RUNTIME_DIR").ok_or("no runtime folder")?;
        let file = std::path::Path::new(&folder).join(format!("{name}.js"));
        std::fs::write(&file, write(bus.unique_name().map_or("", |name| name.as_str()))).map_err(|e| e.to_string())?;
        kde::kwin_script(name, &file)
    }

    /// Where the pointer is, in KWin's points: Wayland tells it to nobody but KWin.
    pub fn pointer() -> Result<Vec2, String> {
        const WHERE: &str = "jai-pointer";
        let (tell, told) = mpsc::channel();
        *super::super::lock(&ASKS) = Some(tell);
        run(WHERE, |bus| format!("// J.A.I.: where the pointer is, for Sir's \"that\" and \"there\".\ncallDBus(\"{bus}\", \"/org/jai/Hand\", \"org.jai.Hand\", \"Pointer\", workspace.cursorPos.x + \" \" + workspace.cursorPos.y);\n"))?;
        let at = told.recv_timeout(Duration::from_millis(800)).map_err(|_| "KWin did not tell where the pointer is.".to_string());
        kde::kwin_unload(WHERE);
        at
    }

    #[derive(Default)]
    pub struct Grip {
        /// What lets go of the window.
        ends: Option<End>,
        /// KWin holds his script.
        loaded: bool,
    }

    enum End {
        /// The button that is held down goes up.
        Up,
        /// A click, which KWin keeps to itself.
        Click,
        Sized,
    }

    impl Grip {
        /// Picks up the window the hand `pointed` at, else the one in use: to `carry` it, or to
        /// size it.
        pub fn take(&mut self, carry: bool, pointed: bool) -> Result<(), String> {
            self.ends = None;
            if !carry {
                *super::super::lock(&SIZE) = (1., false);
                TOLD.store(false, Ordering::Release);
                (self.loaded, self.ends) = (true, Some(End::Sized));
                return run(SCRIPT, |bus| script(bus, pointed));
            }
            if pointed {
                // shortcut: KWin's own setting for this key; read `CommandAllKey` once someone has Alt.
                desk::key(META, true)?;
                desk::button(false, true)?;
                self.ends = Some(End::Up);
                return desk::key(META, false);
            }
            // (Without a window that can be moved the click at its end would be one.)
            if desk::active().is_some_and(|window| window.is(desk::state::MOVABLE) && !window.is(desk::state::KEEP_BELOW)) {
                kde::kwin_shortcut("Window Move")?;
                self.ends = Some(End::Click);
            }
            Ok(())
        }

        /// (KWin has it go with the pointer.)
        pub fn moved(&self) {}

        pub fn size(&self, by: f32) {
            super::super::lock(&SIZE).0 = by.into();
        }

        pub fn let_go(&mut self) -> Result<(), String> {
            match self.ends.take() {
                Some(End::Up) => desk::button(false, false),
                Some(End::Click) => desk::button(false, true).and_then(|_| desk::button(false, false)),
                Some(End::Sized) => {
                    super::super::lock(&SIZE).1 = true;
                    Ok(())
                }
                None => Ok(()),
            }
        }

        /// The hand has let go of the PC.
        pub fn rest(&mut self) {
            if std::mem::take(&mut self.loaded) {
                // (It asks every 16 ms, and is to have the window's last size before it goes.)
                for _ in 0..10 {
                    if TOLD.load(Ordering::Acquire) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                kde::kwin_unload(SCRIPT);
            }
        }
    }

    /// KWin's script: the window grows and shrinks about its middle, both sides alike, as far as
    /// its monitor has room. It asks for the size (`Hand`) until that was the last of it, and no
    /// more once nobody answers. (KWin's own format.)
    fn script(bus: &str, pointed: bool) -> String {
        format!(
            r#"// J.A.I.: the window in Sir's hand grows and shrinks with it.
const free = (w) => w && (w.normalWindow || w.dialog) && w.resizeable && !w.fullScreen && !w.minimized && !w.keepBelow;
const at = workspace.cursorPos;
const here = (w) => {{
  const f = w.frameGeometry;
  return (w.onAllDesktops || w.desktops.some((d) => d === workspace.currentDesktop)) && at.x >= f.x && at.x < f.x + f.width && at.y >= f.y && at.y < f.y + f.height;
}};
const window = ({pointed} && workspace.stackingOrder.filter((w) => free(w) && here(w)).pop()) || workspace.activeWindow;
if (free(window)) {{
  const room = workspace.clientArea(KWin.MaximizeArea, window), {{ x, y, width, height }} = window.frameGeometry;
  const side = (from, long, least, low, most) => {{
    const now = Math.round(Math.max(Math.min(long, least), Math.min(long * size, most)));
    return [Math.round(Math.max(low, Math.min(from + (long - now) / 2, low + most - now))), now];
  }};
  let size = 1, whole = true;
  const timer = new QTimer();
  const ask = () => callDBus("{bus}", "/org/jai/Hand", "org.jai.Hand", "Size", (to, last) => {{
    if (to !== size) {{
      size = last || Math.abs(to - size) < 0.004 ? to : size + (to - size) * 0.5;
      try {{
        if (whole) {{
          whole = false;
          window.tile = null;
          if (window.maximizeMode) window.setMaximize(false, false);
        }}
        const [left, w] = side(x, width, 320, room.x, room.width), [top, h] = side(y, height, 200, room.y, room.height);
        window.frameGeometry = {{ x: left, y: top, width: w, height: h }};
      }} catch (closed) {{
        return;
      }}
    }}
    if (!last) timer.start();
  }});
  timer.singleShot = true;
  timer.interval = 16;
  timer.timeout.connect(ask);
  workspace.activeWindow = window;
  ask();
}}
"#
        )
    }
}
#[cfg(not(windows))]
pub(super) use on_kde::{pointer, Grip};

/// A side of a window from `from` to `to`, `by` times as long about its middle, between `low`
/// and `high`.
#[cfg(any(windows, test))]
fn side(from: i32, to: i32, by: f32, least: i32, low: i32, high: i32) -> (i32, i32) {
    let long = (to - from).max(1);
    let least = long.min(least);
    let now = ((long as f32 * by).round() as i32).min(high - low).max(least);
    let start = ((from + to - now) / 2).min(high - now).max(low);
    (start, now)
}

#[cfg(windows)]
mod on_windows {
    use super::side;
    use crate::{
        win32::{self, WindowCmd},
        win32_desktop as desk,
    };

    /// The window he holds: where it stood, what room its monitor has, and where the pointer was
    /// if he carries it.
    struct Held {
        window: isize,
        at: [i32; 4],
        room: [i32; 4],
        from: Option<(i32, i32)>,
    }

    #[derive(Default)]
    pub struct Grip(Option<Held>);

    impl Grip {
        /// Picks up the window the hand `pointed` at, else the one in use: to `carry` it, or to
        /// size it.
        pub fn take(&mut self, carry: bool, pointed: bool) -> Result<(), String> {
            self.0 = None;
            let (x, y) = desk::cursor().ok_or("Windows does not tell where the pointer is.")?;
            let Some((window, [mut l, mut t, mut r, mut b], maximised)) = desk::window_at(x, y).filter(|_| pointed).or_else(|| desk::window_of(win32::foreground())) else { return Ok(()) };
            let monitors = crate::monitors::recent();
            let on = monitors.iter().find(|m| m.contains((l + r) / 2, (t + b) / 2)).ok_or("The window is on no monitor.")?;
            // (One that fills its monitor without being maximised is a game or a film.)
            if !maximised && [l, t, r, b] == on.rect {
                return Ok(());
            }
            win32::focus(window);
            if maximised {
                win32::show_window(window, WindowCmd::Restore);
                [l, t, r, b] = on.work;
                if carry {
                    // (It hangs from the pointer where it did, a little smaller.)
                    let (w, h) = ((r - l) * 7 / 10, (b - t) * 7 / 10);
                    (l, t) = (x - (x - l) * 7 / 10, y - (y - t) * 7 / 10);
                    (r, b) = (l + w, t + h);
                }
                desk::place(window, [l, t, r - l, b - t]);
            }
            self.0 = Some(Held { window, at: [l, t, r, b], room: on.work, from: carry.then_some((x, y)) });
            Ok(())
        }

        /// The pointer has moved: the window he carries goes with it.
        pub fn moved(&self) {
            let Some(Held { window, at: [l, t, r, b], from: Some((x, y)), .. }) = &self.0 else { return };
            if let Some((to_x, to_y)) = desk::cursor() {
                desk::place(*window, [l + to_x - x, t + to_y - y, r - l, b - t]);
            }
        }

        pub fn size(&self, by: f32) {
            let Some(Held { window, at: [l, t, r, b], room, .. }) = &self.0 else { return };
            let (x, w) = side(*l, *r, by, 320, room[0], room[2]);
            let (y, h) = side(*t, *b, by, 200, room[1], room[3]);
            desk::place(*window, [x, y, w, h]);
        }

        pub fn let_go(&mut self) -> Result<(), String> {
            self.0 = None;
            Ok(())
        }

        /// The hand has let go of the PC.
        pub fn rest(&mut self) {
            self.0 = None;
        }
    }
}
#[cfg(windows)]
pub(super) use on_windows::Grip;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_grows_about_its_middle_and_stays_on_its_monitor() {
        // Half as large again, about its middle.
        assert_eq!(side(400, 800, 1.5, 320, 0, 1920), (300, 600));
        // At the edge it grows to the other side, and no larger than the monitor.
        assert_eq!(side(0, 400, 1.5, 320, 0, 1920), (0, 600));
        assert_eq!(side(1500, 1900, 1.5, 320, 0, 1920), (1320, 600));
        assert_eq!(side(400, 1400, 3., 320, 0, 1920), (0, 1920));
        // Not smaller than can be used, unless it was.
        assert_eq!(side(400, 800, 0.2, 320, 0, 1920), (440, 320));
        assert_eq!(side(400, 500, 0.5, 320, 0, 1920), (400, 100));
    }

    /// On a hidden KWin with two windows of 600x400 there, "one" at 100,100 under "two" at
    /// 400,300: what KWin does with them is read back from it.
    #[cfg(not(windows))]
    #[test]
    #[ignore = "carries and sizes real windows: JAI_REAL_PLASMA=1 JAI_REAL_POINTER=1, on a hidden KWin only"]
    fn a_hand_carries_and_sizes_a_real_window() {
        assert!(std::env::var_os("JAI_REAL_POINTER").is_some());
        let pause = |ms| std::thread::sleep(std::time::Duration::from_millis(ms));
        let now = |title: &str| {
            pause(400);
            let window = desk::windows().into_iter().find(|w| w.title == title).expect(title);
            println!("{title}: {:?}{}", window.geometry, if window.is(desk::state::ACTIVE) { " in use" } else { "" });
            window
        };
        let way = |grip: &Grip, x: f64, y: f64| {
            for _ in 0..20 {
                desk::pointer(x / 20., y / 20.).unwrap();
                grip.moved();
                pause(8);
            }
        };
        let mut grip = Grip::default();
        now("one");
        // The hand points at "one", and carries it.
        desk::pointer(-3000., -3000.).unwrap();
        desk::pointer(200., 200.).unwrap();
        pause(200);
        let [x, y, w, h] = now("one").geometry;
        grip.take(true, true).unwrap();
        way(&grip, 120., 60.);
        grip.let_go().unwrap();
        let one = now("one");
        assert_eq!(one.geometry, [x + 120, y + 60, w, h]);
        assert!(one.is(desk::state::ACTIVE), "it comes to the front");
        // It has not pointed anywhere: the window in use comes to the pointer.
        way(&grip, 1500., 800.);
        grip.take(true, false).unwrap();
        pause(200);
        way(&grip, 0., -50.);
        grip.let_go().unwrap();
        assert_eq!(now("one").geometry, [x + 120, y + 10, w, h]);
        // Larger about its middle, smaller again, and never beyond the monitor.
        for (by, larger) in [(1.4, Some(true)), (0.7, Some(false)), (5., None)] {
            let [x, y, w, h] = now("one").geometry;
            grip.take(false, false).unwrap();
            for step in 1..=10 {
                grip.size(1. + (by - 1.) * step as f32 / 10.);
                pause(33);
            }
            grip.let_go().unwrap();
            let [to_x, to_y, to_w, to_h] = now("one").geometry;
            match larger {
                Some(_) => {
                    let want = |long: i32| (long as f32 * by).round() as i32;
                    assert!((to_w - want(w)).abs() <= 1 && (to_h - want(h)).abs() <= 1, "{by}: {to_w}x{to_h}");
                    assert!((2 * to_x + to_w - 2 * x - w).abs() <= 2 && (2 * to_y + to_h - 2 * y - h).abs() <= 2 || to_y == 0, "about its middle");
                }
                None => assert_eq!([to_x, to_y, to_w, to_h], [0, 0, 1920, 1080]),
            }
        }
        // Out of the full size again. The hand lets go of the PC at the same moment as of the
        // window: that has its last size all the same.
        grip.take(false, false).unwrap();
        grip.size(0.9);
        pause(300);
        grip.size(0.5);
        grip.let_go().unwrap();
        grip.rest();
        assert_eq!(now("one").geometry, [480, 270, 960, 540]);
        assert!(!kde::kwin_script_loaded("jai-grip"));
    }
}
