//! A window in Sir's hand (`gestures::Act`): he carries it, or makes it larger and smaller, and as
//! he lets go it glides to where it was going (`guess::Goal`). Under Wayland KWin alone may place
//! a window: one script of his is with it while the hand steers, goes with the pointer by itself
//! and asks here, again and again, what else is to happen.
use super::guess::{Goal, Part};
use super::that::Found;
use eframe::egui::Vec2;

/// A side of a window from `from` to `to`, `by` times as long about its middle, between `low`
/// and `high`: where it begins and ends.
fn side(from: i32, to: i32, by: f32, least: i32, low: i32, high: i32) -> (i32, i32) {
    let long = (to - from).max(1);
    let least = long.min(least);
    let now = ((long as f32 * by).round() as i32).min(high - low).max(least);
    let start = ((from + to - now) / 2).min(high - now).max(low);
    (start, start + now)
}

/// A window `by` times as large, as far as `room` goes.
fn grown([l, t, r, b]: [i32; 4], by: f32, room: [i32; 4]) -> [i32; 4] {
    let ((l, r), (t, b)) = (side(l, r, by, 320, room[0], room[2]), side(t, b, by, 200, room[1], room[3]));
    [l, t, r, b]
}

/// The room a whole window has where this one stands. (One that was pushed half off the screens
/// has its middle on none of them: the nearest counts.)
fn room(rect: [i32; 4]) -> Option<[i32; 4]> {
    nearest(screens(), rect)
}

fn nearest(screens: Vec<crate::monitors::Monitor>, [l, t, r, b]: [i32; 4]) -> Option<[i32; 4]> {
    let (x, y) = ((l + r) / 2, (t + b) / 2);
    screens.into_iter().min_by_key(|m| (x - x.clamp(m.rect[0], m.rect[2] - 1)).abs() + (y - y.clamp(m.rect[1], m.rect[3] - 1)).abs()).map(|m| m.work)
}

#[cfg(windows)]
pub(super) use crate::monitors::recent as screens;

#[cfg(not(windows))]
mod on_kde {
    use super::super::{lock, remote::scale};
    use super::*;
    use crate::{kde, monitors};
    use std::collections::VecDeque;
    use std::sync::{mpsc, Mutex, Once};
    use std::time::{Duration, Instant};

    const SCRIPT: &str = "jai-grip";

    /// What is to happen to the window in his hand. (A place is "x y width height".)
    #[derive(Default)]
    struct Order {
        /// Counts the windows he took since his hand took hold of the PC.
        take: u32,
        window: String,
        /// It goes with the pointer, which took it at this place ("x y"; "?": where the pointer is
        /// by now). Empty: it is sized.
        carried: String,
        /// So it is sized, once it is.
        sized: String,
        /// He has let go of it: "Stay", or its part of the screen and its place there.
        goal: String,
        /// KWin knows of that.
        told: bool,
        /// Where the window he carries is.
        stands: Option<[i32; 4]>,
        /// The hand has let go of the PC.
        rests: bool,
        /// When KWin asked last.
        asked: Option<Instant>,
    }

    const NONE: Order = Order { take: 0, window: String::new(), carried: String::new(), sized: String::new(), goal: String::new(), told: true, stands: None, rests: false, asked: None };
    static ORDER: Mutex<Order> = Mutex::new(NONE);
    /// The room each monitor has for a whole window, as KWin says.
    static ROOMS: Mutex<Vec<[i32; 4]>> = Mutex::new(Vec::new());
    /// Who asked where the pointer is.
    static ASKS: Mutex<Option<mpsc::Sender<Vec2>>> = Mutex::new(None);

    /// Tells Sir's own mouse from his hand: KWin says where the pointer goes, not who moves it, so
    /// it is the mouse where J.A.I. did not put it.
    pub(super) struct Mouse {
        /// Where he put it of late. (Until his finger has places on the screen: how far he moved
        /// it in all.)
        put: VecDeque<(Instant, Vec2)>,
        /// From there to where it is: nothing, once it goes to places. None: not known.
        from: Option<Vec2>,
        /// When it was elsewhere, and how far.
        off: VecDeque<(Instant, f32)>,
        moves: bool,
    }

    static MOUSE: Mutex<Mouse> = Mutex::new(Mouse::NEW);

    impl Mouse {
        pub(super) const NEW: Self = Self { put: VecDeque::new(), from: None, off: VecDeque::new(), moves: false };

        pub(super) fn puts(&mut self, now: Instant, at: Vec2) {
            self.from = Some(Vec2::ZERO);
            self.put.push_back((now, at));
            // (KWin may be a moment behind, on a loaded PC more than one.)
            while now.duration_since(self.put[0].0) > Duration::from_secs(3) {
                self.put.pop_front();
            }
        }

        pub(super) fn goes(&mut self, now: Instant, by: Vec2) {
            let (from, at) = (self.from, self.put.back().map_or(Vec2::ZERO, |(_, at)| *at));
            self.puts(now, at + by);
            self.from = from;
        }

        /// The pointer was there. `edge`: at the edge of a screen, where KWin holds it back.
        pub(super) fn seen(&mut self, now: Instant, at: Vec2, edge: bool) -> bool {
            let Some((when, last)) = self.put.back().copied() else {
                self.puts(now, at);
                return false;
            };
            if edge {
                self.from = None;
                return false;
            }
            let Some(from) = self.from else {
                // (Known again once he has left it alone so long that KWin has caught up.)
                self.from = (now.duration_since(when) > Duration::from_millis(300)).then_some(at - last);
                return false;
            };
            let off = self.put.iter().map(|(_, put)| at - *put - from).min_by(|a, b| a.length_sq().total_cmp(&b.length_sq())).unwrap_or_default();
            if off.length() > 1.5 {
                self.from = Some(from + off);
                self.off.push_back((now, off.length()));
                self.off.retain(|(when, _)| now.duration_since(*when) < Duration::from_millis(250));
                // (No more than a knock against the desk is not he.)
                self.moves |= self.off.len() > 2 && self.off.iter().map(|(_, far)| far).sum::<f32>() > 12.;
            }
            self.moves
        }
    }

    /// J.A.I. puts the pointer there, or moves it by so much.
    pub fn puts(at: Vec2) {
        lock(&MOUSE).puts(Instant::now(), at);
    }

    pub fn goes(by: Vec2) {
        lock(&MOUSE).goes(Instant::now(), by);
    }

    /// Whether Sir has moved his mouse since he was asked last.
    pub fn mouse_moves() -> bool {
        std::mem::take(&mut lock(&MOUSE).moves)
    }

    fn place([l, t, r, b]: [i32; 4]) -> String {
        format!("{l} {t} {} {}", r - l, b - t)
    }

    fn numbers(told: &str) -> Vec<i32> {
        told.split(' ').filter_map(|n| n.parse().ok()).collect()
    }

    struct Hand;

    #[zbus::interface(name = "org.jai.Hand")]
    impl Hand {
        /// What is to happen now: `Order`. `stands`: which window KWin holds, and its place.
        /// `went`: where the pointer has been since ("x y|x y").
        fn hold(&self, stands: &str, went: &str) -> (u32, String, String, String, String, bool) {
            if !went.is_empty() {
                let (now, screens) = (Instant::now(), screens());
                let mut mouse = lock(&MOUSE);
                for [x, y] in went.split('|').filter_map(|at| <[i32; 2]>::try_from(numbers(at)).ok()) {
                    let edge = screens.iter().find(|m| m.contains(x, y)).is_none_or(|m| (x - m.rect[0]).min(m.rect[2] - x).min(y - m.rect[1]).min(m.rect[3] - y) < 3);
                    mouse.seen(now, Vec2::new(x as f32, y as f32), edge);
                }
            }
            let mut order = lock(&ORDER);
            if let [take, x, y, width, height] = numbers(stands)[..] {
                if take as u32 == order.take {
                    order.stands = Some([x, y, x + width, y + height]);
                }
            }
            order.asked = Some(Instant::now());
            order.told |= !order.goal.is_empty();
            (order.take, order.window.clone(), order.carried.clone(), order.sized.clone(), order.goal.clone(), order.rests)
        }

        fn rooms(&self, rooms: &str) {
            *lock(&ROOMS) = rooms.split('|').filter_map(|room| <[i32; 4]>::try_from(numbers(room)).ok()).map(|[x, y, w, h]| [x, y, x + w, y + h]).collect();
        }

        fn pointer(&self, at: &str) {
            if let (Ok::<[i32; 2], _>([x, y]), Some(asks)) = (numbers(at).try_into(), lock(&ASKS).take()) {
                let _ = asks.send(Vec2::new(x as f32, y as f32));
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
        *lock(&ASKS) = Some(tell);
        run(WHERE, |bus| format!("// J.A.I.: where the pointer is, for Sir's \"that\" and \"there\".\ncallDBus(\"{bus}\", \"/org/jai/Hand\", \"org.jai.Hand\", \"Pointer\", Math.round(workspace.cursorPos.x) + \" \" + Math.round(workspace.cursorPos.y));\n"))?;
        let at = told.recv_timeout(Duration::from_millis(800)).map_err(|_| "KWin did not tell where the pointer is.".to_string());
        kde::kwin_unload(WHERE);
        at
    }

    /// The monitors in KWin's points, each with the room it really has. (X11 may count in its
    /// own, and has one work area for them all.)
    pub fn screens() -> Vec<monitors::Monitor> {
        let mut screens = monitors::recent();
        let points = |rect: [i32; 4]| rect.map(|side| (side as f32 / scale()).round() as i32);
        screens.iter_mut().for_each(|m| (m.rect, m.work) = (points(m.rect), points(m.work)));
        for room in lock(&ROOMS).iter() {
            if let Some(screen) = screens.iter_mut().find(|m| m.contains((room[0] + room[2]) / 2, (room[1] + room[3]) / 2)) {
                screen.work = *room;
            }
        }
        screens
    }

    /// KWin has his script and asks.
    fn there() -> bool {
        lock(&ORDER).asked.is_some_and(|asked| asked.elapsed() < Duration::from_millis(400))
    }

    #[derive(Default)]
    pub struct Grip {
        holds: bool,
        /// The window he sizes: how it was, the room it has, how it is to be.
        sized: Option<([i32; 4], [i32; 4], [i32; 4])>,
    }

    impl Grip {
        /// The hand has taken hold of the PC: KWin has his script before it takes a window.
        pub fn ready(&mut self) {
            let asked = lock(&ORDER).asked;
            *lock(&ORDER) = Order { asked, ..NONE };
            *lock(&MOUSE) = Mouse::NEW;
            std::thread::spawn(|| {
                // (One that is still there from before stays, unless it has just been told to go.)
                std::thread::sleep(Duration::from_millis(80));
                if lock(&ORDER).asked.is_none_or(|asked| asked.elapsed() > Duration::from_millis(60)) {
                    if let Err(e) = run(SCRIPT, script) {
                        tracing::warn!("[camera] Sir's hand can hold no window: {e}");
                    }
                }
            });
        }

        /// Picks a window up: to `carry` it, taken where the pointer is (`at`, if that is known),
        /// or to size it.
        pub fn take(&mut self, window: &Found, carry: bool, at: Option<Vec2>) -> Result<(), String> {
            self.let_go(None);
            if !there() {
                *lock(&ORDER) = NONE;
                run(SCRIPT, script)?;
            }
            // (KWin is to know first where the last one goes.)
            for _ in 0..10 {
                if lock(&ORDER).told {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            self.sized = if carry { None } else { Some((window.rect, room(window.rect).ok_or("The window is on no monitor.")?, window.rect)) };
            let carried = if carry { at.map_or("?".into(), |at| format!("{} {}", at.x.round(), at.y.round())) } else { String::new() };
            let mut order = lock(&ORDER);
            *order = Order { take: order.take + 1, window: window.id.clone(), carried, told: false, asked: order.asked, ..NONE };
            self.holds = true;
            Ok(())
        }

        /// (KWin has it go with the pointer.)
        pub fn moved(&self) {}

        pub fn size(&mut self, by: f32) {
            if let Some((from, room, to)) = &mut self.sized {
                *to = grown(*from, by, *room);
                lock(&ORDER).sized = place(*to);
            }
        }

        /// Where the window in his hand is.
        pub fn stands(&self) -> Option<[i32; 4]> {
            self.sized.map(|(.., to)| to).or_else(|| lock(&ORDER).stands.filter(|_| self.holds))
        }

        /// He lets go of it: it goes `to` there, or stays.
        pub fn let_go(&mut self, to: Option<&Goal>) {
            self.sized = None;
            if std::mem::take(&mut self.holds) {
                lock(&ORDER).goal = to.map_or("Stay".into(), |Goal { rect, part }| {
                    let part = match part {
                        Part::Own => "Own",
                        Part::Whole => "Whole",
                        Part::Of(part) => part,
                    };
                    format!("{part} {}", place(*rect))
                });
            }
        }

        /// The hand has let go of the PC. (The script goes once the last window is where it goes.)
        pub fn rest(&mut self) {
            self.let_go(None);
            lock(&ORDER).rests = true;
        }
    }

    /// KWin's script. A window he carries hangs from the pointer as he took it; one that fills its
    /// monitor or a half of it gets its own size back once he really carries it. No more questions
    /// once nobody answers. (KWin's own format.)
    fn script(bus: &str) -> String {
        format!(
            r#"// J.A.I.: the window in Sir's hand goes with it, and glides to where it was going.
const HAND = ["{bus}", "/org/jai/Hand", "org.jai.Hand"];
const inside = (r, x, y) => x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height;
const box = (r) => {{ return {{ x: r.x, y: r.y, width: r.width, height: r.height }}; }};
const read = (said) => {{ const [x, y, width, height] = said.split(" ").map(Number); return {{ x, y, width, height }}; }};
// (KWin's engine reads no spread within an object.)
const moved = (r, x, y) => {{ return {{ x, y, width: r.width, height: r.height }}; }};
const write = (r) => [r.x, r.y, r.width, r.height].map(Math.round).join(" ");
const place = (w, r) => {{ w.frameGeometry = {{ x: Math.round(r.x), y: Math.round(r.y), width: Math.round(r.width), height: Math.round(r.height) }}; }};
let last = 0, heard = Date.now(), held = null, going = null;

callDBus(...HAND, "Rooms", workspace.screens.map((s) => write(workspace.clientArea(KWin.MaximizeArea, s, workspace.currentDesktop))).join("|"));

const pace = new QTimer();
pace.interval = 8;
pace.timeout.connect(() => {{
  if (!going) return pace.stop();
  const {{ w, from, to, then, began, long }} = going, t = Math.min(1, (Date.now() - began) / long), s = 1 - Math.pow(1 - t, 3);
  try {{
    if (t < 1) {{
      // (Its new size only as it arrives: a program draws itself anew for each.)
      const x = (to.x + to.width / 2 - from.x - from.width / 2) * s, y = (to.y + to.height / 2 - from.y - from.height / 2) * s;
      return place(w, {{ x: from.x + x, y: from.y + y, width: from.width, height: from.height }});
    }}
    going = null;
    place(w, to);
    then();
  }} catch (closed) {{
    going = null;
  }}
}});
const glide = (w, to, then) => {{
  const from = box(w.frameGeometry), way = Math.hypot(to.x + to.width / 2 - from.x - from.width / 2, to.y + to.height / 2 - from.y - from.height / 2);
  going = {{ w, from, to, then, began: Date.now(), long: Math.min({glide}, 80 + way / 4) }};
  pace.start();
}};

const take = (id, carried) => {{
  const w = workspace.windowList().find((w) => String(w.internalId) === id);
  if (!w || w.fullScreen || !(carried ? w.moveable : w.resizeable)) return null;
  if (going && going.w === w) going = null;
  workspace.activeWindow = w;
  const [x, y] = carried === "?" ? [workspace.cursorPos.x, workspace.cursorPos.y] : carried.split(" ").map(Number);
  return {{ w, at: carried && {{ x, y }}, from: box(w.frameGeometry), is: box(w.frameGeometry), fills: !!(w.maximizeMode || w.tile), waits: null }};
}};
const follow = () => {{
  // (Nobody there any more to let go of it.)
  if (Date.now() - heard > 1000) held = null;
  if (!held || !held.at) return;
  const {{ w, at }} = held, {{ x, y }} = workspace.cursorPos;
  if (held.fills) {{
    if (Math.hypot(x - at.x, y - at.y) < {stirs}) return;
    // (KWin knows a half's own size only by way of the whole. On Wayland it comes a moment later,
    // as the program has drawn itself.)
    const {{ width, height }} = w.frameGeometry;
    if (!w.maximizeMode) w.setMaximize(true, true);
    w.setMaximize(false, false);
    held.fills = false;
    held.waits = {{ width, height, until: Date.now() + 250 }};
  }}
  if (held.waits) {{
    const {{ width, height }} = w.frameGeometry, {{ from, waits }} = held;
    if (width === waits.width && height === waits.height && Date.now() < waits.until) return;
    held.waits = null;
    held.from = {{ x: at.x - (at.x - from.x) * width / from.width, y: at.y - Math.min(at.y - from.y, height / 2), width, height }};
  }}
  const {{ from, is }} = held, to = moved(from, from.x + x - at.x, from.y + y - at.y);
  if (write(to) !== write(is)) place(w, held.is = to);
}};
workspace.cursorPosChanged.connect(follow);

// Where the pointer has been since he was asked last.
let went = [];
const passes = () => {{
  const {{ x, y }} = workspace.cursorPos;
  if (went.length < 40) went.push(Math.round(x) + " " + Math.round(y));
}};
workspace.cursorPosChanged.connect(passes);
passes();

const freed = (it) => {{
  if (!it.fills) return;
  it.fills = false;
  it.w.tile = null;
  if (it.w.maximizeMode) it.w.setMaximize(false, false);
}};
const grow = (to, now) => {{
  const {{ w, is }} = held;
  if (write(is) === write(to)) return;
  freed(held);
  const next = (from, to) => now || Math.abs(to - from) < 2 ? to : (from + to) / 2;
  place(w, held.is = {{ x: next(is.x, to.x), y: next(is.y, to.y), width: next(is.width, to.width), height: next(is.height, to.height) }});
}};

const goes = (it, goal) => {{
  const {{ w, fills, waits }} = it, part = goal.split(" ")[0], to = read(goal.slice(part.length + 1));
  if (part === "Stay") return;
  if (part === "Own") {{
    freed(it);
    return glide(w, to, () => {{}});
  }}
  const x = to.x + to.width / 2, y = to.y + to.height / 2;
  if (part === "Whole" && (fills || waits)) {{
    const screen = workspace.screens.find((s) => inside(s.geometry, x, y));
    w.setMaximize(true, true);
    if (screen && w.output !== screen) workspace.sendClientToScreen(w, screen);
    return;
  }}
  // (Its own size it keeps for later, on that screen.)
  const own = box(w.frameGeometry), there = inside(to, own.x + own.width / 2, own.y + own.height / 2);
  glide(w, there ? own : moved(own, x - own.width / 2, y - own.height / 2), () => {{
    if (part === "Whole") w.setMaximize(true, true);
    else if (workspace.activeWindow === w) workspace["slotWindowQuickTile" + part]();
  }});
}};

const timer = new QTimer();
timer.singleShot = true;
timer.interval = 16;
const ask = () => {{
  let stands = "";
  try {{
    if (held) stands = last + " " + write(held.w.frameGeometry);
  }} catch (closed) {{
    held = null;
  }}
  callDBus(...HAND, "Hold", stands, went.splice(0).join("|"), (now, id, carried, sized, goal, rests) => {{
    heard = Date.now();
    try {{
      if (now !== last) {{
        last = now;
        held = now ? take(id, carried) : null;
      }}
      if (held && held.at) follow();
      else if (held && sized) grow(read(sized), goal !== "");
      if (held && goal) {{
        const it = held;
        held = null;
        goes(it, goal);
      }}
    }} catch (closed) {{
      held = null;
    }}
    if (rests && !going) return callDBus("org.kde.KWin", "/Scripting", "org.kde.kwin.Scripting", "unloadScript", "{SCRIPT}");
    timer.start();
  }});
}};
timer.timeout.connect(ask);
ask();
"#,
            glide = crate::own_windows::GLIDE.as_millis(),
            stirs = super::super::guess::STIRS,
        )
    }
}
#[cfg(not(windows))]
pub(super) use on_kde::{goes, mouse_moves, pointer, puts, screens, Grip};

#[cfg(windows)]
mod on_windows {
    use super::*;
    use crate::{
        win32::{self, WindowCmd},
        win32_desktop as desk,
    };

    /// The window he holds: where it stood, where it is, and where the pointer was if he carries it.
    struct Held {
        window: isize,
        at: [i32; 4],
        is: [i32; 4],
        room: [i32; 4],
        from: Option<(i32, i32)>,
    }

    #[derive(Default)]
    pub struct Grip(Option<Held>);

    impl Grip {
        pub fn ready(&mut self) {}

        /// Picks a window up: to `carry` it, or to size it.
        pub fn take(&mut self, window: &Found, carry: bool, _at: Option<Vec2>) -> Result<(), String> {
            self.0 = None;
            let (x, y) = desk::cursor().ok_or("Windows does not tell where the pointer is.")?;
            let room = room(window.rect).ok_or("The window is on no monitor.")?;
            win32::focus(window.handle);
            let mut at = window.rect;
            if window.fills {
                let own = win32::window_placement(window.handle);
                win32::show_window(window.handle, WindowCmd::Restore);
                at = match own {
                    // (It hangs from the pointer where it did, in its own size.)
                    Some(([.., w, h], _)) if carry => {
                        let [l, t, r, _] = window.rect;
                        let (l, t) = (x - (x - l) * w / (r - l).max(1), y - (y - t).min(h / 2));
                        [l, t, l + w, t + h]
                    }
                    _ => room,
                };
                put(window.handle, at);
            }
            self.0 = Some(Held { window: window.handle, at, is: at, room, from: carry.then_some((x, y)) });
            Ok(())
        }

        /// The pointer has moved: the window he carries goes with it.
        pub fn moved(&mut self) {
            if let (Some(Held { window, at: [l, t, r, b], is, from: Some((x, y)), .. }), Some((to_x, to_y))) = (&mut self.0, desk::cursor()) {
                let (x, y) = (to_x - *x, to_y - *y);
                *is = [*l + x, *t + y, *r + x, *b + y];
                put(*window, *is);
            }
        }

        pub fn size(&mut self, by: f32) {
            if let Some(Held { window, at, is, room, .. }) = &mut self.0 {
                *is = grown(*at, by, *room);
                put(*window, *is);
            }
        }

        /// Where the window in his hand is.
        pub fn stands(&self) -> Option<[i32; 4]> {
            self.0.as_ref().map(|held| held.is)
        }

        /// He lets go of it: it goes `to` there, or stays.
        pub fn let_go(&mut self, to: Option<&Goal>) {
            let (Some(Held { window, is, .. }), Some(&Goal { rect: [l, t, r, b], part })) = (self.0.take(), to) else { return };
            if part == Part::Whole {
                // (Its own size it keeps for later, on that screen.)
                let (w, h) = ((is[2] - is[0]).min(r - l), (is[3] - is[1]).min(b - t));
                desk::place(window, [(l + r - w) / 2, (t + b - h) / 2, w, h]);
                win32::show_window(window, WindowCmd::Maximize);
            } else {
                std::thread::spawn(move || crate::aside::put(window, is, [l, t, r, b]));
            }
        }

        /// The hand has let go of the PC.
        pub fn rest(&mut self) {
            self.0 = None;
        }
    }

    fn put(window: isize, [l, t, r, b]: [i32; 4]) {
        desk::place(window, [l, t, r - l, b - t]);
    }

    /// (Windows knows itself who moves the pointer.)
    pub fn puts(_at: Vec2) {}
    pub fn goes(_by: Vec2) {}

    /// Whether Sir moves his mouse: more than a knock against the desk.
    pub fn mouse_moves() -> bool {
        win32::mouse_moved(250) > 7
    }
}
#[cfg(windows)]
pub(super) use on_windows::{goes, mouse_moves, puts, Grip};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_half_off_the_screens_has_the_nearest_ones_room() {
        let one = |index, rect: [i32; 4], bar: i32| crate::monitors::Monitor { index, name: String::new(), rect, work: [rect[0], rect[1], rect[2], rect[3] - bar], primary: index == 1 };
        let screens = || vec![one(1, [1080, 187, 3640, 1627], 44), one(2, [0, 0, 1080, 1920], 0)];
        assert_eq!(nearest(screens(), [2000, 600, 2800, 1100]), Some([1080, 187, 3640, 1583]));
        assert_eq!(nearest(screens(), [3500, 600, 4300, 1100]), Some([1080, 187, 3640, 1583]));
        assert_eq!(nearest(screens(), [2000, 1500, 2800, 2100]), Some([1080, 187, 3640, 1583]));
        assert_eq!(nearest(screens(), [-700, 600, 300, 1100]), Some([0, 0, 1080, 1920]));
        assert_eq!(nearest(Vec::new(), [0, 0, 1, 1]), None);
    }

    #[test]
    fn a_window_grows_about_its_middle_and_stays_on_its_monitor() {
        // Half as large again, about its middle.
        assert_eq!(side(400, 800, 1.5, 320, 0, 1920), (300, 900));
        // At the edge it grows to the other side, and no larger than the monitor.
        assert_eq!(side(0, 400, 1.5, 320, 0, 1920), (0, 600));
        assert_eq!(side(1500, 1900, 1.5, 320, 0, 1920), (1320, 1920));
        assert_eq!(side(400, 1400, 3., 320, 0, 1920), (0, 1920));
        // Not smaller than can be used, unless it was.
        assert_eq!(side(400, 800, 0.2, 320, 0, 1920), (440, 760));
        assert_eq!(side(400, 500, 0.5, 320, 0, 1920), (400, 500));
        assert_eq!(grown([100, 100, 700, 500], 2., [0, 0, 1920, 1080]), [0, 0, 1200, 800]);
    }

    #[cfg(not(windows))]
    #[test]
    fn sirs_mouse_is_told_from_his_hand() {
        use on_kde::Mouse;
        use std::time::{Duration, Instant};
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let place = |ms: u64| Vec2::new(300. + ms as f32 * 1.7, 400. + (ms as f32 / 40.).sin() * 60.);
        let round = |at: Vec2| Vec2::new(at.x.round(), at.y.round());
        // His hand has the pointer: KWin tells where it was up to 40 ms later.
        let mut mouse = Mouse::NEW;
        for ms in (0..1000).step_by(5) {
            mouse.puts(at(ms), place(ms));
            assert!(ms < 40 || !mouse.seen(at(ms), round(place(ms - 40)), false), "{ms}");
        }
        // Held back at the edge of a screen while his finger goes on to the next one.
        for ms in (1000..1200).step_by(5) {
            mouse.puts(at(ms), place(ms));
            assert!(!mouse.seen(at(ms), Vec2::new(1919., place(ms).y.round()), true));
        }
        // He knocks against the desk; then he takes the mouse, whether his finger goes on or not.
        for goes_on in [true, false] {
            let mut mouse = Mouse::NEW;
            mouse.puts(at(0), place(0));
            assert!(!mouse.seen(at(10), place(0) + Vec2::new(3., 0.), false));
            assert!(!mouse.seen(at(12), place(0) + Vec2::new(6., 1.), false));
            let moves = (100..200).step_by(4).find(|ms| {
                if goes_on && ms % 20 == 0 {
                    mouse.puts(at(*ms), place(*ms));
                }
                let from = if goes_on { place(ms - ms % 20) } else { place(0) + Vec2::new(6., 1.) };
                let by = if goes_on { ms % 20 } else { ms - 100 };
                mouse.seen(at(*ms), round(from + Vec2::new(0., by as f32)), false)
            });
            assert!(moves.is_some_and(|ms| ms < 150), "goes on: {goes_on}, {moves:?}");
        }
        // The pointer is only pushed: where it stands is known once it has stood still.
        let mut mouse = Mouse::NEW;
        let by = Vec2::new(4., -2.);
        for n in 0..100u16 {
            mouse.goes(at(u64::from(n) * 5), by);
            let still = u64::from(n) * 5 + if n == 50 { 320 } else { 0 };
            assert!(!mouse.seen(at(still), Vec2::new(500., 900.) + by * f32::from(n), false), "{n}");
        }
        assert!((0..20u16).any(|n| mouse.seen(at(900 + u64::from(n) * 8), Vec2::new(896., 702. + f32::from(n) * 5.), false)));
        // (A loaded KWin is 100 ms behind his last push: that is not the mouse.)
        let mut mouse = Mouse::NEW;
        for n in 0..60u16 {
            if n < 20 {
                mouse.goes(at(u64::from(n) * 10), by * 10.);
            }
            assert!(n < 10 || !mouse.seen(at(u64::from(n) * 10), Vec2::new(500., 900.) + by * 10. * f32::from((n - 10).min(19)), false), "{n}");
        }
    }

    /// On a hidden KWin of two monitors (1920x1080 each, side by side) with two windows of 600x400
    /// there, "one" at 100,100 under "two" at 400,300: what KWin does with them is read back.
    #[cfg(not(windows))]
    #[test]
    #[ignore = "carries and sizes real windows: JAI_REAL_PLASMA=1 JAI_REAL_POINTER=1, on a hidden KWin only"]
    fn a_hand_carries_and_sizes_a_real_window() {
        use crate::plasma::{self as desk, state};
        use std::time::Duration;
        assert!(std::env::var_os("JAI_REAL_POINTER").is_some());
        let pause = |ms| std::thread::sleep(Duration::from_millis(ms));
        let title = std::env::var("JAI_WINDOW").unwrap_or("one".into());
        let now = || {
            pause(700);
            let window = desk::windows().into_iter().find(|w| w.title.contains(&title)).expect("the window");
            println!("{title}: {:?}{}{}", window.geometry, if window.is(state::ACTIVE) { " in use" } else { "" }, if window.is(state::MAXIMIZED) { " whole" } else { "" });
            window
        };
        let found = || super::super::that::panes().into_iter().find(|w| w.title.contains(&title)).expect("the window");
        let own = |rect| Goal { rect, part: Part::Own };
        // The pointer goes there in steps, as a hand sends it.
        let way = |from: [f64; 2], to: [f64; 2]| {
            for n in 1..=30 {
                let s = f64::from(n) / 30.;
                desk::point(from[0] + (to[0] - from[0]) * s, from[1] + (to[1] - from[1]) * s).unwrap();
                pause(6);
            }
        };
        let carry = |grip: &mut Grip, from: [f64; 2], to: [f64; 2], goal: Option<Goal>| {
            desk::point(from[0], from[1]).unwrap();
            grip.take(&found(), true, Some(Vec2::new(from[0] as f32, from[1] as f32))).unwrap();
            way(from, to);
            pause(60);
            let stands = grip.stands();
            grip.let_go(goal.as_ref());
            stands
        };
        let mut grip = Grip::default();
        grip.ready();
        pause(400);
        println!("rooms: {:?}", screens().iter().map(|m| m.work).collect::<Vec<_>>());
        let [x, y, w, h] = now().geometry;
        let at = [f64::from(x) + 60., f64::from(y) + 40.];
        // Carried: it is where the hand let go of it, in front.
        let stands = carry(&mut grip, at, [at[0] + 120., at[1] + 60.], None);
        let one = now();
        assert_eq!(one.geometry, [x + 120, y + 60, w, h]);
        assert_eq!(stands, Some([x + 120, y + 60, x + 120 + w, y + 60 + h]));
        assert!(one.is(state::ACTIVE), "it comes to the front");
        // It glides on to where it was going, also to the other monitor.
        let at = [at[0] + 120., at[1] + 60.];
        carry(&mut grip, at, [at[0] + 900., at[1]], Some(own([2400, 200, 2400 + w, 200 + h])));
        assert_eq!(now().geometry, [2400, 200, w, h]);
        // A half of it, and out of that with its own size again.
        carry(&mut grip, [2440., 220.], [1930., 500.], Some(Goal { rect: [1920, 0, 2880, 1080], part: Part::Of("Left") }));
        assert_eq!(now().geometry, [1920, 0, 960, 1080]);
        carry(&mut grip, [2000., 20.], [2500., 300.], None);
        let [_, _, is_w, is_h] = now().geometry;
        assert_eq!([is_w, is_h], [w, h], "its own size");
        // The whole screen, whole on the next one, and out of it.
        let [x, y, ..] = now().geometry;
        let at = [f64::from(x) + 60., f64::from(y) + 20.];
        carry(&mut grip, at, [2900., 5.], Some(Goal { rect: [1920, 0, 3840, 1080], part: Part::Whole }));
        let one = now();
        assert!(one.is(state::MAXIMIZED) && one.geometry == [1920, 0, 1920, 1080]);
        carry(&mut grip, [2900., 10.], [900., 400.], Some(Goal { rect: [0, 0, 1920, 1080], part: Part::Whole }));
        let one = now();
        assert!(one.is(state::MAXIMIZED) && one.geometry == [0, 0, 1920, 1080]);
        // Swept aside, the pointer goes nowhere: it is a window of its own size there, and whole again here.
        for (goal, whole, stands) in [(own([2500, 200, 2500 + w, 200 + h]), false, [2500, 200, w, h]), (Goal { rect: [0, 0, 1920, 1080], part: Part::Whole }, true, [0, 0, 1920, 1080])] {
            grip.take(&found(), true, Some(Vec2::new(900., 10.))).unwrap();
            grip.let_go(Some(&goal));
            let one = now();
            assert_eq!((one.is(state::MAXIMIZED), one.geometry), (whole, stands));
        }
        carry(&mut grip, [900., 10.], [700., 300.], None);
        let one = now();
        assert!(!one.is(state::MAXIMIZED));
        assert_eq!(one.geometry[2..], [w, h], "its own size");
        // Larger about its middle, smaller again, and never beyond the monitor.
        carry(&mut grip, [700., 300.], [700., 420.], Some(own([500, 300, 500 + w, 300 + h])));
        for by in [1.4, 0.7, 5.] {
            let rect = {
                let [x, y, w, h] = now().geometry;
                [x, y, x + w, y + h]
            };
            grip.take(&found(), false, None).unwrap();
            for step in 1..=10 {
                grip.size(1. + (by - 1.) * step as f32 / 10.);
                pause(33);
            }
            let want = grown(rect, by, [0, 0, 1920, 1080]);
            assert_eq!(grip.stands(), Some(want));
            grip.let_go(None);
            let [x, y, w, h] = now().geometry;
            assert!([x, y, x + w, y + h].iter().zip(want).all(|(is, want)| (is - want).abs() <= 1), "{by}: wanted {want:?}");
        }
        // The hand lets go of the PC at the same moment as of the window: that has its last size all
        // the same, and the script is gone.
        grip.take(&found(), false, None).unwrap();
        grip.size(0.9);
        pause(300);
        grip.size(0.5);
        grip.let_go(None);
        grip.rest();
        assert_eq!(now().geometry, [480, 270, 960, 540]);
        assert!(!crate::kde::kwin_script_loaded("jai-grip"));
        // Taken hold of again at once: it is there again.
        grip.ready();
        pause(400);
        carry(&mut grip, [600., 300.], [700., 300.], None);
        assert_eq!(now().geometry, [580, 270, 960, 540]);
        // His hand moves the pointer, also over to the other monitor; then something else does.
        pause(1200);
        mouse_moves();
        for n in 0..200 {
            let at = Vec2::new(300. + n as f32 * 12., 500. + (n as f32 / 9.).sin() * 90.);
            puts(at);
            desk::point(at.x.into(), at.y.into()).unwrap();
            pause(5);
            assert!(!mouse_moves(), "{n}: {at:?}");
        }
        let after = (0..60).find(|_| {
            desk::pointer(-3., 1.).unwrap();
            pause(4);
            mouse_moves()
        });
        println!("the mouse was told after {after:?} moves");
        assert!(after.is_some());
        grip.rest();
    }
}
