//! His windows on another screen than the PC's: Sir's phone and his TV (Sir, 2026-12-30: "that the windows fit the screen
//! and all so depending on if it is my pc screen or my tv or phone").
//!
//! A view stands on one screen at a time. One that goes to a far screen leaves the PC's (`here`), and a thread of its own
//! draws it there, with a private OpenGL context and a second HUD, laid out for that screen (`Scene`): its pictures go to
//! the phone's page as they are asked for (`serve`), or into the film his TV plays (`gui_party_tv`). What a thread draws
//! for says `seat()`. On a far one a view's body fills the screen (`block`), what a finger must hit is larger, and on the
//! TV nothing stands that only a hand can work.

use super::*;
use crate::touch::Fingers;
use crate::ws_client::{Message, Reader, Writer};
use egui_glow::glow;
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::{Condvar, LazyLock, OnceLock};
use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};

/// The screen something is drawn for.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Seat {
    Pc,
    Phone,
    Tv,
}

/// What this thread draws on a far screen.
#[derive(Default)]
struct Stage {
    /// The view, by the dock's name for it, and its title.
    id: String,
    title: String,
    /// It was drawn in this frame, or it closed.
    drawn: bool,
    closed: bool,
    /// Where something can be typed into it, and what stands there.
    fields: Vec<(Rect, String)>,
}

thread_local! {
    static SEAT: Cell<Seat> = const { Cell::new(Seat::Pc) };
    static STAGE: RefCell<Stage> = RefCell::default();
    /// How large the far screen is, in points.
    static ROOM: Cell<Vec2> = const { Cell::new(Vec2::ZERO) };
}

pub(crate) fn seat() -> Seat {
    SEAT.get()
}

/// Drawn for Sir's phone or his iPad: his fingers are on it.
pub(crate) fn phone() -> bool {
    seat() == Seat::Phone
}

/// … which is no wider than a phone.
pub(crate) fn narrow() -> bool {
    phone() && ROOM.get().x < 620.0
}

/// … which he holds upright: what stands side by side on the PC stands one below the other there.
pub(crate) fn upright() -> bool {
    phone() && ROOM.get().y >= ROOM.get().x
}

/// How much larger he draws on a screen of that size than on a phone: an iPad is held further off, and has the room.
pub(crate) fn zoom(room: Vec2) -> f32 {
    if room.min_elem() >= 600.0 { 1.2 } else { 1.0 }
}

/// How large a screen that was `room` is by now. (The keyboard of a phone takes a part of its height: that turns nothing.)
fn held(room: Vec2, now: Vec2) -> Vec2 {
    if room.x == now.x { room.max(now) } else { now }
}

/// Drawn for his TV: nothing there can be pressed, and he sits far from it.
pub(crate) fn tv() -> bool {
    seat() == Seat::Tv
}

pub(crate) fn far() -> bool {
    seat() != Seat::Pc
}

/// A test draws as for that screen.
#[cfg(test)]
pub(crate) fn drawn_for<T>(seat: Seat, draws: impl FnOnce() -> T) -> T {
    drawn_at(seat, Vec2::ZERO, draws)
}

/// … of that size.
#[cfg(test)]
pub(crate) fn drawn_at<T>(seat: Seat, room: Vec2, draws: impl FnOnce() -> T) -> T {
    SEAT.set(seat);
    ROOM.set(room);
    let out = draws();
    SEAT.set(Seat::Pc);
    out
}

/// Whether view `id` is drawn by this thread: on the PC every one is, on a far screen the one it shows.
pub(super) fn shows(id: &str) -> bool {
    !far() || STAGE.with_borrow(|s| s.id == id)
}

/// What the view this thread draws for a far screen is called.
pub(crate) fn title() -> Option<String> {
    far().then(|| STAGE.with_borrow(|s| s.title.clone()))
}

/// The report board's name among the views.
pub(crate) const BOARD: &str = "board";

/// Himself, his runtime and the real HUD's model (what is said and done): what is drawn apart from the HUD needs them too.
pub(super) static HOME: OnceLock<(Jai, Handle, Arc<Mutex<HudModel>>)> = OnceLock::new();

// ------------------------------------------------------------------------------- which screen a view is on ----

struct Away {
    id: String,
    seat: Seat,
    /// It came from a window on the PC, and goes back there.
    back: bool,
    /// Its end there has begun.
    ends: bool,
}

#[derive(Default)]
struct Places {
    away: Vec<Away>,
    /// The views in windows of their own on the PC, and the last frame of the HUD they were in.
    here: HashMap<String, u64>,
    /// By its title, the view whose window the dock knows by that alone ("window:Earth").
    titled: HashMap<String, String>,
    /// What the far screens draw right now.
    drawn: Vec<(String, Seat)>,
    /// Orders for a far screen that are being carried out, and what opened meanwhile.
    errands: usize,
    fresh: Vec<String>,
    /// Whole orders given on the phone's page: what opens while one of their tools runs (or has just ended) is theirs.
    orders: usize,
    tools: usize,
    tool_began: Option<Instant>,
    tool_ended: Option<(Instant, u64)>,
    /// Since when the PC waits for a far screen to let go of a view.
    waits: HashMap<String, Instant>,
    /// What an order on the phone's page sent to the PC last.
    sent: Option<(String, Instant)>,
    /// From when to when the last orders of that page were carried out.
    ordered: Vec<(Instant, Instant)>,
}

impl Places {
    fn stands(&self, id: &str) -> bool {
        self.here.get(id).is_some_and(|frame| frame + 2 >= ROOT_FRAMES.load(Ordering::Acquire))
    }

    /// Whether what opens now, opens by an order for a far screen. (While a tool works for a long time, Sir may open
    /// something at the PC himself. What a quick one opened, the HUD sees in its next frame: with the PC's screens off
    /// that may be a second later.)
    fn ordered(&self) -> bool {
        let works = self.tools > 0 && self.tool_began.is_some_and(|at| at.elapsed() < Duration::from_secs(12));
        let ended = |(at, frame): (Instant, u64)| at.elapsed() < Duration::from_millis(400) || at.elapsed() < Duration::from_secs(3) && ROOT_FRAMES.load(Ordering::Acquire) <= frame + 1;
        self.errands > 0 || self.orders > 0 && (works || self.tool_ended.is_some_and(ended))
    }
}

static PLACES: LazyLock<Mutex<Places>> = LazyLock::new(Mutex::default);

/// The PC is about to show view `id` if it is `open`: whether it stands there. (One that opens by an order meant for a far
/// screen waits for that.)
pub(super) fn here(id: &str, open: bool) -> bool {
    if id.is_empty() {
        return open;
    }
    let mut places = lock(&PLACES);
    if places.away.iter().any(|away| away.id == id) {
        return false;
    }
    if open && places.ordered() && !places.stands(id) && goes(id) {
        if !places.fresh.iter().any(|fresh| fresh == id) {
            places.fresh.push(id.to_string());
        }
        return false;
    }
    // (What the graphics card holds for it there goes first.)
    if !places.drawn.iter().any(|(drawn, _)| drawn == id) {
        places.waits.remove(id);
    } else if open && places.waits.entry(id.to_string()).or_insert_with(Instant::now).elapsed() < Duration::from_millis(1500) {
        return false;
    }
    open
}

/// … and whether its window there `stands` (the exit it plays included).
pub(super) fn stood(id: &str, stands: bool) {
    let mut places = lock(&PLACES);
    if !stands {
        places.here.remove(id);
    } else if let Some(frame) = places.here.get_mut(id) {
        *frame = ROOT_FRAMES.load(Ordering::Acquire);
    } else if !id.is_empty() {
        places.here.insert(id.to_string(), ROOT_FRAMES.load(Ordering::Acquire));
    }
}

/// The window of view `id` stands with the dock by its title alone.
pub(super) fn bears(id: &str, title: &str) {
    let mut places = lock(&PLACES);
    if places.titled.get(title).is_none_or(|known| known != id) {
        places.titled.insert(title.to_string(), id.to_string());
    }
}

/// The view of that window of the dock's.
pub(crate) fn view_of(docked: String) -> String {
    docked.strip_prefix("window:").and_then(|title| lock(&PLACES).titled.get(title).cloned()).unwrap_or(docked)
}

/// Whether something is being carried out for a far screen: by word, or by a touch there.
pub(super) fn asked() -> bool {
    let places = lock(&PLACES);
    places.orders + places.errands > 0
}

/// Whether an order given on the phone's page is being carried out.
pub(crate) fn on_the_page() -> bool {
    lock(&PLACES).orders > 0
}

/// An order of the phone's page, begun at `since`, is carried out. (What came up on the PC meanwhile came by it: `there_last`.)
pub(crate) fn ordered(since: Instant) {
    let mut places = lock(&PLACES);
    places.ordered.retain(|(_, over)| over.elapsed() < LATELY);
    places.ordered.push((since, Instant::now()));
}

/// So long "it" means what an order of the phone's page did.
const LATELY: Duration = Duration::from_secs(180);

/// What "close it" means on the phone's page, by the dock's name: the view that came there last, else the one an order there
/// has just sent to the PC or opened on it. (What Sir opened at the PC himself he does not mean from afar.)
pub(crate) fn there_last() -> Option<String> {
    let (there, sent, orders) = {
        let places = lock(&PLACES);
        let there = places.away.iter().rev().find(|away| away.seat == Seat::Phone && !away.ends).map(|away| away.id.clone());
        (there, places.sent.clone().filter(|(_, at)| at.elapsed() < LATELY), places.ordered.clone())
    };
    // (A window's first picture comes a moment after the order that opened it.)
    let came = crate::hud_dock::newest_window().filter(|(_, at)| orders.iter().any(|(since, over)| since <= at && *at <= *over + Duration::from_secs(3)));
    let id = match (there, sent, came) {
        (Some(id), ..) => id,
        (_, Some((_, at)), Some((id, came))) if came > at => return Some(id),
        (_, None, Some((id, _))) => return Some(id),
        (_, sent, _) => sent?.0,
    };
    crate::hud_dock::open_views().into_iter().map(|(docked, _)| docked).find(|docked| view_of(docked.clone()) == id).or_else(|| (id == BOARD).then_some(id))
}

/// His open views, on whichever screen: each one's id and title.
pub(crate) fn views() -> Vec<(String, String)> {
    let mut all: Vec<(String, String)> = crate::hud_dock::open_views().into_iter().map(|(id, title)| (view_of(id), title)).collect();
    // (For a moment the window it leaves stands beside the new one.)
    let mut seen = std::collections::HashSet::new();
    all.retain(|(id, _)| seen.insert(id.clone()));
    all
}

/// Whether the view is on a far screen, or on its way there.
pub(crate) fn away(id: &str) -> bool {
    seat_of(id).is_some()
}

/// The far screen the view is on.
pub(crate) fn seat_of(id: &str) -> Option<Seat> {
    lock(&PLACES).away.iter().find(|away| away.id == id).map(|away| away.seat)
}

/// The screen that shows it and is not the phone.
fn elsewhere(id: &str) -> Option<&'static str> {
    match seat_of(id) {
        Some(Seat::Tv) => Some("TV"),
        None if lock(&PLACES).stands(id) => Some("PC"),
        _ => None,
    }
}

/// Whether a far screen draws it already: the PC has nothing more to let go of.
pub(super) fn begun(id: &str) -> bool {
    lock(&PLACES).drawn.iter().any(|(drawn, _)| drawn == id)
}

/// Whether view `id` may leave the PC. (What asks for or shows a password or a key to him stays, what only makes sense
/// beside the keyboard, and his cameras: their pictures stay on this PC.)
pub(crate) fn goes(id: &str) -> bool {
    !matches!(
        id,
        crate::room_camera::TOOL | "on_call" | "accounts" | "admin" | "admin_sign_in" | "account_keys" | "login" | "pairing" | "whatsapp" | "hub" | "integrations_hub" | "console" | "voice_setup" | "kit_coach" | "target_practice" | "theme_studio" | "background" | "hotkeys" | "os_install" | "workout_coach"
    )
}

/// A tool runs.
pub(crate) struct Runs(());

impl Runs {
    pub(crate) fn begin() -> Self {
        let mut places = lock(&PLACES);
        places.tools += 1;
        places.tool_began = Some(Instant::now());
        Self(())
    }
}

impl Drop for Runs {
    fn drop(&mut self) {
        let mut places = lock(&PLACES);
        places.tools -= 1;
        places.tool_ended = Some((Instant::now(), ROOT_FRAMES.load(Ordering::Acquire)));
    }
}

/// While it lives an order is carried out for a far screen: a view that opens by it comes up on none of the PC's.
pub(crate) struct Errand {
    since: Instant,
    order: bool,
}

impl Errand {
    pub(crate) fn begin() -> Self {
        lock(&PLACES).errands += 1;
        Self { since: Instant::now(), order: false }
    }

    /// For a whole turn, however long he thinks: what opens by itself meanwhile is none of it.
    pub(crate) fn order() -> Self {
        lock(&PLACES).orders += 1;
        Self { since: Instant::now(), order: true }
    }

    /// What opened, the last one first: it is on its way to `seat` then. (`again`: a view the order was about, though it was
    /// open before.) Nobody there who takes it within a minute: the PC shows it.
    pub(crate) async fn opened(self, seat: Seat, again: Option<&str>) -> Option<String> {
        // (The HUD sees it in its next two frames; with the PC's screens off it may draw one a second.)
        let (since, frames) = (Instant::now(), || ROOT_FRAMES.load(Ordering::Acquire));
        let first = frames();
        while frames() < first + 2 && since.elapsed() < Duration::from_secs(3) {
            refresh();
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
        let id = {
            let places = lock(&PLACES);
            // (A new report on a board that stood already.)
            let report = || crate::hud_board::topic().filter(|(_, at)| *at > self.since).map(|_| BOARD.to_string());
            let there = |id: &&str| places.stands(id) || places.away.iter().any(|away| away.id == *id);
            places.fresh.last().cloned().or_else(report).or_else(|| again.filter(|id| goes(id) && there(id)).map(str::to_string))
        }?;
        take(&id, seat);
        let waits = id.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(60)).await;
            if !begun(&waits) {
                leave(&waits, seat, true);
            }
        });
        Some(id)
    }

    /// What opens by a touch on Sir's phone comes up there, over the view he touched.
    pub(super) async fn followed(self) {
        if let Some(id) = self.opened(Seat::Phone, None).await {
            tell(json!({ "view": { "title": name(&id), "id": id } }));
        }
    }
}

impl Drop for Errand {
    fn drop(&mut self) {
        let mut places = lock(&PLACES);
        if self.order {
            places.orders -= 1;
        } else {
            places.errands -= 1;
        }
        if places.errands + places.orders == 0 {
            places.fresh.clear();
        }
        drop(places);
        refresh();
    }
}

/// The view goes to that far screen: no other one draws it from here on.
fn take(id: &str, seat: Seat) {
    let mut places = lock(&PLACES);
    let back = places.stands(id);
    match places.away.iter_mut().find(|away| away.id == id) {
        Some(away) => (away.seat, away.ends) = (seat, false),
        None => places.away.push(Away { id: id.to_string(), seat, back, ends: false }),
    }
    places.fresh.retain(|fresh| fresh != id);
    drop(places);
    PHONE.1.notify_all();
    info!("[FAR] {id} goes to the {seat:?}");
    refresh();
}

/// It has left the far screen `seat`, unless another one has it by now: to the PC, if it is still open.
fn leave(id: &str, seat: Seat, stays: bool) {
    let mut places = lock(&PLACES);
    let Some(at) = places.away.iter().position(|away| away.id == id && away.seat == seat) else { return };
    places.away.remove(at);
    if stays && (places.orders > 0 || seat == Seat::Phone) {
        places.sent = Some((id.to_string(), Instant::now()));
    }
    drop(places);
    PHONE.1.notify_all();
    crate::hud_dock::forget(id);
    if !stays {
        crate::hud_dock::window_gone(id);
    }
    info!("[FAR] {id} left the {seat:?}{}", if stays { " for the PC" } else { "" });
    refresh();
}

/// The view goes to his TV, where a film of it is about to begin.
pub(crate) fn to_the_tv(id: &str) {
    if seat_of(id) != Some(Seat::Tv) {
        take(id, Seat::Tv);
    }
}

/// The TV shows view `id` no more. Who films it ends it; where nobody does just then (the TV's page is away), this does.
pub(crate) fn off_the_tv(id: &str) {
    let back = {
        let mut places = lock(&PLACES);
        if places.drawn.iter().any(|(drawn, seat)| drawn == id && *seat == Seat::Tv) {
            return;
        }
        let Some(away) = places.away.iter_mut().find(|away| away.id == id && away.seat == Seat::Tv && !away.ends) else { return };
        away.ends = true;
        away.back
    };
    if back {
        return leave(id, Seat::Tv, false);
    }
    let id = id.to_string();
    apart(move || {
        let ended = render(|gl| {
            Scene::new(gl, &id, Seat::Tv, |_| ())?.end(vec2(960.0, 540.0), false);
            Ok(())
        });
        if ended.is_err() {
            leave(&id, Seat::Tv, false);
        }
    });
}

/// The view comes back to the PC from wherever it is.
pub(crate) fn home(id: &str) {
    if let Some(seat) = seat_of(id) {
        leave(id, seat, true);
    }
}

/// Sir asked for a view he has already: one on a far screen comes to him, unless the order came from there.
pub(crate) fn asked_here(id: &str) {
    let ordered = lock(&PLACES).ordered();
    if !ordered {
        home(id);
    }
}

/// What "it" means where no window of his is in front (they take no focus): the one that came up last, a report too, no
/// longer ago than `lately`, and when.
pub(crate) fn latest(lately: Duration) -> Option<(String, Instant)> {
    let report = crate::hud_board::topic().map(|(_, at)| (BOARD.to_string(), at));
    let newest = crate::hud_dock::newest_window().map(|(id, at)| (view_of(id), at));
    newest.into_iter().chain(report).filter(|(_, at)| at.elapsed() < lately).max_by_key(|(_, at)| *at)
}

/// Whether a window came up since then that does not leave the PC. ("Close it" means that one then: `there_last`.)
pub(crate) fn at_the_pc(since: Instant) -> bool {
    let newest = crate::hud_dock::newest_window().filter(|(_, at)| *at > since).map(|(id, _)| view_of(id)).filter(|id| !goes(id));
    if let Some(id) = &newest {
        lock(&PLACES).sent = Some((id.clone(), Instant::now()));
    }
    newest.is_some()
}

/// The view that stands on a far screen, by the name he gave it. "It": the one that went there last.
pub(crate) fn far_one(name: &str) -> Option<String> {
    if crate::focus::is_pronoun(name) { out_there(Seat::Pc) } else { meant(name).map(|(id, _)| id).filter(|id| away(id)) }
}

/// … and where none did: the one that stands on a far screen other than `seat`, however long.
pub(crate) fn out_there(seat: Seat) -> Option<String> {
    lock(&PLACES).away.iter().rev().find(|away| !away.ends && away.seat != seat).map(|away| away.id.clone())
}

/// The view Sir means by `name`, if it is open and may leave the PC: its name with the dock, and its title.
pub(crate) fn meant(name: &str) -> Option<(String, String)> {
    let name = name.trim().to_lowercase();
    if matches!(name.as_str(), "it" | "that" | "this" | "that one" | "this one" | "that window" | "this window" | "es") {
        let front = plain(&crate::own_windows::find("it")?.title);
        return views().into_iter().map(|(id, title)| (id, plain(&title))).find(|(id, title)| goes(id) && front.starts_with(title.as_str()));
    }
    // (One of the list, wherever it stands: the dock may know its window by another name.)
    if let Some((title, id, _)) = known(&name).filter(|(_, id, _)| away(id) || lock(&PLACES).stands(id)) {
        return Some((id.to_string(), title.to_string()));
    }
    let open = crate::hud_dock::blocks_named(known(&name).map_or(&name, |(_, id, _)| id));
    let report = || {
        let (topic, _) = crate::hud_board::topic()?;
        let his = matches!(name.as_str(), "board" | "report" | "report board") || name.len() > 3 && topic.to_lowercase().contains(&name);
        his.then(|| (BOARD.to_string(), crate::kit_voice::capitalised(&topic)))
    };
    open.into_iter().map(|(id, title)| (view_of(id), plain(&title))).find(|(id, _)| goes(id)).or_else(report)
}

/// View `id` goes to `seat`; one that is not open yet is opened first. Its name with the dock.
pub(crate) async fn bring(tools: &crate::tools::ToolContext, id: &str, seat: Seat) -> Result<String, String> {
    if !goes(id) {
        return Err("That one stays on the PC.".into());
    }
    refresh();
    tokio::time::sleep(Duration::from_millis(60)).await;
    // (Where it is just closing on another screen, it opens anew.)
    let closing = || lock(&PLACES).away.iter().any(|away| away.id == id && away.ends);
    for _ in 0..100 {
        if !closing() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    if away(id) || lock(&PLACES).stands(id) {
        take(id, seat);
        return Ok(id.to_string());
    }
    let (_, _, order) = OPENS.iter().find(|(_, known, _)| *known == id).ok_or("It is closed by now.")?;
    let errand = Errand::begin();
    let (tool, args) = crate::examples::call_of(order).ok_or("I can't open that.")?;
    let done = tools.execute(&tool, &args).await;
    if !done.success {
        return Err(done.output);
    }
    // (The order was for this very view: it goes there though the PC's HUD, which draws nothing just then, has not seen it.)
    Ok(errand.opened(seat, Some(id)).await.unwrap_or_else(|| {
        take(id, seat);
        id.to_string()
    }))
}

#[cfg(any(windows, target_os = "linux"))]
use crate::party_gl::render;
#[cfg(target_os = "ios")]
use crate::ios_inside::render;
/// (Where he runs on a phone himself there is no other screen.)
#[cfg(not(any(windows, target_os = "linux", target_os = "ios")))]
fn render(_: impl FnOnce(Arc<glow::Context>) -> Result<(), String>) -> Result<(), String> {
    Err("no screen here".into())
}

// ----------------------------------------------------------------------------------- one view, drawn there ----

/// A second HUD with a context of its own, which draws one view.
pub(super) struct Scene {
    gl: Arc<glow::Context>,
    ctx: egui::Context,
    hud: HudApp,
    painter: egui_glow::Painter,
    id: String,
    seat: Seat,
    window: ViewportId,
    born: Instant,
    /// Frames since the view was last drawn.
    missed: u32,
    /// Its own while another one is drawn.
    stage: Stage,
}

/// The window the view has there, for who steers it.
fn window(id: &str, seat: Seat) -> ViewportId {
    ViewportId::from_hash_of(("jai far", id, seat as u8))
}

impl Scene {
    /// On the thread that will draw it, whose OpenGL context is current. `wakes` is told when the view wants a frame.
    pub(super) fn new(gl: Arc<glow::Context>, id: &str, seat: Seat, wakes: impl Fn(Duration) + Send + Sync + 'static) -> Result<Self, String> {
        let (app, rt, model) = HOME.get().cloned().ok_or("his board has not drawn yet")?;
        SEAT.set(seat);
        free(id, seat);
        textures_go(id);
        let ctx = egui::Context::default();
        crate::holo::install_fonts(&ctx);
        set_still(&ctx, true);
        configure_style(&ctx, app.config().read(|c| c.interface.font_scale));
        ctx.style_mut(|s| {
            // (A fingertip is wider than a pointer; and what it drags is no text to mark.)
            s.interaction.interact_radius = 14.0;
            s.interaction.selectable_labels = false;
        });
        ctx.set_request_repaint_callback(move |asked| wakes(asked.delay));
        let painter = egui_glow::Painter::new(gl.clone(), "", None, true).map_err(|e| e.to_string())?;
        let hud = HudApp::build(app, rt, model, 0);
        let stage = Stage { id: id.to_string(), title: id.replace('_', " "), ..Default::default() };
        Ok(Self { gl, ctx, hud, painter, id: id.to_string(), seat, window: window(id, seat), born: Instant::now(), missed: 0, stage })
    }

    /// Its next picture, into the framebuffer that is bound: how long it may stand. None: the view is closed, or another
    /// screen has it.
    pub(super) fn draw(&mut self, size: Vec2, ppp: f32, events: Vec<egui::Event>) -> Option<Duration> {
        if seat_of(&self.id) != Some(self.seat) {
            return None;
        }
        SEAT.set(self.seat);
        ROOM.set(held(ROOM.get(), size));
        STAGE.set(std::mem::take(&mut self.stage));
        let screen = Rect::from_min_size(Pos2::ZERO, size);
        let mut input = egui::RawInput {
            viewport_id: self.window,
            screen_rect: Some(screen),
            time: Some(self.born.elapsed().as_secs_f64()),
            max_texture_side: Some(self.painter.max_texture_side()),
            events,
            focused: true,
            ..Default::default()
        };
        let title = STAGE.with_borrow(|s| s.title.clone());
        let about = egui::ViewportInfo { title: Some(title), native_pixels_per_point: Some(ppp), inner_rect: Some(screen), outer_rect: Some(screen), focused: Some(true), ..Default::default() };
        input.viewports.insert(self.window, about);
        crate::touch::feed(&self.ctx, &mut input);
        STAGE.with_borrow_mut(|s| (s.drawn, s.fields) = (false, Vec::new()));
        let (hud, id) = (&mut self.hud, &self.id);
        let output = self.ctx.run(input, |ctx| hud.far_frame(ctx, id));
        if let Some(link) = output.platform_output.open_url.as_ref().filter(|_| self.seat == Seat::Phone) {
            tell(json!({ "link": link.url }));
        }
        let copied = &output.platform_output.copied_text;
        if !copied.is_empty() && self.seat == Seat::Phone && !crate::platform::hands_off() {
            // (Where he copies on the PC: a browser lets nothing onto the phone's own but in the very tap.)
            let copied = copied.clone();
            self.hud.rt.spawn(async move {
                match crate::clipboard::write(&copied).await {
                    Ok(()) => _ = tell(json!({ "note": "Copied, on the PC" })),
                    Err(e) => warn!("[FAR] The clipboard: {e}"),
                }
            });
        }
        self.look_over(&output, screen);
        let shapes = self.ctx.tessellate(output.shapes, output.pixels_per_point);
        let pixels = [(size.x * ppp).round() as u32, (size.y * ppp).round() as u32];
        self.painter.clear(pixels, [0.0, 0.0, 0.0, 1.0]);
        self.painter.paint_and_update_textures(pixels, output.pixels_per_point, &shapes, &output.textures_delta);
        self.stage = STAGE.take();
        let (drawn, closed) = (self.stage.drawn, self.stage.closed);
        self.missed = if drawn { 0 } else { self.missed + 1 };
        // (One that has just been opened may need a moment until there is something to show.)
        if closed || self.missed > 20 {
            return None;
        }
        Some(if drawn { output.viewport_output.get(&self.window).map_or(Duration::MAX, |v| v.repaint_delay) } else { Duration::from_millis(50) })
    }

    /// For a trial (`JAI_LAYOUT=1`): what is cut or stands over something else in this picture, each finding once.
    fn look_over(&self, output: &egui::FullOutput, screen: Rect) {
        use crate::visual_ui_verifier as eye;
        static SEEN: LazyLock<Option<Mutex<std::collections::BTreeSet<String>>>> = LazyLock::new(|| std::env::var_os("JAI_LAYOUT").map(|_| Mutex::default()));
        let Some(seen) = SEEN.as_ref() else { return };
        let frame = eye::capture(output.clone(), screen);
        for fault in [eye::text_over_text(&frame), eye::cut_sideways(&frame), eye::clipped_text(&frame)].concat() {
            // (The same one some pixels further on, as a list moves, is the same.)
            let what: String = fault.chars().filter(|c| !c.is_ascii_digit()).collect();
            if lock(seen).insert(format!("{} {:?} {} {what}", self.id, self.seat, screen.width())) {
                info!("[LAYOUT] {} on the {:?}, {:.0} by {:.0}: {fault}", self.id, self.seat, screen.width(), screen.height());
            }
        }
    }

    /// Where something can be typed into it, in the page's points.
    fn fields(&self, zoom: f32) -> Value {
        let round = |n: f32| (n * zoom).round() as i32;
        self.stage.fields.iter().map(|(r, text)| json!([round(r.min.x), round(r.min.y), round(r.width()), round(r.height()), text])).collect()
    }

    /// It is seen again: the pictures kept beside it are those of the one that lay over it.
    fn back(&self) {
        SEAT.set(self.seat);
        textures_go(&self.id);
    }

    /// The last of it, on its thread, and of the view there: it goes back to the PC if it came from there or is wanted there
    /// (`stays`), else it closes, by its own key.
    pub(super) fn end(mut self, size: Vec2, stays: bool) {
        let back = lock(&PLACES).away.iter_mut().find(|away| away.id == self.id && away.seat == self.seat).map(|away| {
            away.ends = !away.back && !stays;
            away.back
        });
        if back == Some(false) && !stays {
            crate::hud_dock::begin_close(&self.id);
            for _ in 0..3 {
                if self.draw(size, 1.0, Vec::new()).is_none() {
                    break;
                }
            }
        }
        let (id, seat) = (self.id.clone(), self.seat);
        self.rest();
        leave(&id, seat, stays);
    }

    /// It is let go of, on its thread; the view stays where it is, for whoever shows it next there.
    pub(super) fn rest(mut self) {
        crate::touch::gone(&self.ctx);
        self.back();
        if self.id == earth_view::ID {
            earth_view::leaves(&self.gl);
        }
        if self.id == model3d_view::ID {
            crate::gpu3d::release_now(&self.gl);
        }
        self.painter.destroy();
        SEAT.set(Seat::Pc);
        lock(&PLACES).drawn.retain(|(id, seat)| (id, *seat) != (&self.id, self.seat));
        refresh();
    }
}

/// Waits until every other screen has drawn it for the last time and has let go of what the graphics card held for it.
fn free(id: &str, seat: Seat) {
    let (began, mut since) = (Instant::now(), None);
    let frames = || ROOT_FRAMES.load(Ordering::Acquire);
    while began.elapsed() < Duration::from_millis(1500) {
        refresh();
        std::thread::sleep(Duration::from_millis(10));
        let there = {
            let places = lock(&PLACES);
            places.here.contains_key(id) || places.drawn.iter().any(|(drawn, _)| drawn == id)
        };
        if there || crate::earth_gl::release_pending() || (id == model3d_view::ID && crate::gpu3d::holds_gpu_memory()) {
            since = None;
        } else if frames() >= *since.get_or_insert_with(frames) + 2 {
            break;
        }
    }
    if crate::earth_gl::release_pending() {
        warn!("[FAR] The PC did not let go of the Earth's textures in time");
        crate::earth_gl::abandon();
    }
    lock(&PLACES).drawn.push((id.to_string(), seat));
}

/// Pictures that are kept beside a view belong to the context that made them: the next one makes its own.
fn textures_go(id: &str) {
    match id {
        clips_view::ID => crate::clip_shelf::view(|shelf| shelf.clips.iter_mut().for_each(|clip| clip.texture = None)),
        model3d_view::ID => model3d_view::forget_preview(),
        _ => {}
    }
    media_view::forget_textures(seat());
}

/// A view on a far screen: its body fills it.
pub(super) fn block(ctx: &egui::Context, id: &str, title: &str, body: impl FnOnce(&mut Ui)) -> BlockAction {
    // (Its long title is cut on a phone.)
    let name = if id == "system_telemetry" { name(id) } else { plain(title) };
    let mine = STAGE.with_borrow_mut(|s| {
        if s.id == id {
            (s.drawn, s.title) = (true, name.clone());
        }
        s.id == id
    });
    if !mine {
        return BlockAction::default();
    }
    crate::hud_dock::publish_window(id, title);
    let tv = seat() == Seat::Tv;
    // (The Earth goes from edge to edge.)
    let margin = match (tv, id == earth_view::ID) {
        (_, true) => Margin::ZERO,
        (true, _) => Margin::symmetric(30.0, 20.0),
        // (Its words stand below the page's own, which keeps as far from the edge.)
        (false, _) => Margin::symmetric(20.0, 6.0),
    };
    egui::CentralPanel::default().frame(Frame::none().fill(Color32::BLACK).inner_margin(margin)).show(ctx, |ui| {
        // (The phone's page has the name above the picture.)
        if tv && margin != Margin::ZERO && !matches!(id, radar_view::ID | disk_map_view::ID) {
            holo::text(ui.painter(), ui.max_rect().left_top(), Align2::LEFT_TOP, Face::Label, &name.to_uppercase(), 11.0, holo::theme().ink());
            ui.add_space(26.0);
        }
        crate::crash_guard::guard("a view on a far screen", || body(ui));
    });
    let close = crate::hud_dock::closing_progress(id).is_some();
    STAGE.with_borrow_mut(|s| s.closed |= close);
    BlockAction { close }
}

/// Something can be typed into `rect`, where `text` stands: the phone brings up its keyboard for it. (It does so only for
/// the very touch.)
pub(crate) fn field(rect: Rect, text: &str) {
    if seat() == Seat::Phone {
        STAGE.with_borrow_mut(|s| s.fields.push((rect, text.to_string())));
    }
}

/// What a view asks him: on the phone's it is asked, and answered, there.
pub(crate) fn ask(seat: Seat, text: &str) {
    if seat != Seat::Phone || !tell(json!({ "ask": text })) {
        super::ask(text);
    }
}

/// … and what Sir is to finish and send himself.
pub(crate) fn begin_with(seat: Seat, text: &str) {
    if seat != Seat::Phone || !tell(json!({ "write": text })) {
        prefill_console(text.into());
    }
}

/// Says something to the page that shows a view.
fn tell(what: Value) -> bool {
    lock(&PHONE.0).page.as_ref().is_some_and(|page| page.send(Out::Say(what)).is_ok())
}

impl HudApp {
    /// The one view a far screen shows.
    fn far_frame(&mut self, ctx: &egui::Context, id: &str) {
        let iface = self.app.config().read(|c| c.interface.clone());
        self.palette = Palette::new(&iface);
        ctx.set_visuals(visuals(&self.palette));
        let (app, rt) = (self.app.clone(), self.rt.clone());
        match id {
            earth_view::ID => earth_view::show(ctx, &rt),
            radar_view::ID => radar_view::show(ctx, &rt),
            disk_map_view::ID => disk_map_view::show(ctx, &rt),
            departures_view::ID => departures_view::show(ctx, &rt),
            model3d_view::ID => model3d_view::show(ctx, &rt),
            clips_view::ID => clips_view::show(ctx, &app, &rt),
            widget_studio_view::ID => widget_studio_view::show(ctx),
            mixer_view::ID => mixer_view::show(ctx, &rt),
            features_view::ID => features_view::show(ctx, &app, &rt),
            protocols_view::ID => protocols_view::show(ctx, &app, &rt),
            duplicates_view::ID => duplicates_view::show(ctx),
            github_view::ID => github_view::show(ctx),
            workshop_view::ID => workshop_view::show(ctx),
            settings_panel::ID => self.settings(ctx, &iface),
            BOARD => self.far_board(ctx),
            discord_view::ID => discord_view::show(ctx, app.tools(), &rt),

            _ if media_view::holds(id) => media_view::show(ctx, &rt),
            _ => {
                crate::kit::show(ctx);
                crate::hud_notify::show(ctx);
                look_back_view::show(ctx);
                how_i_work_view::show(ctx);
                fireworks_view::show(ctx);
                big_words_view::show(ctx);
                mc_craft_view::show(ctx);
                ride_view::show(ctx);
                place_view::show(ctx);
                maker::show(ctx, &rt);
                widget_view::show_windows(ctx, &self.widget_host);
                simlab_view::show_simulations(ctx, &self.widget_host);
            }
        }
    }

    /// The report board there: on the phone its blocks stand one below the other, on the TV they share the screen.
    fn far_board(&mut self, ctx: &egui::Context) {
        if !crate::hud_board::is_active() {
            return;
        }
        let (rt, mut did) = (self.rt.clone(), None);
        let action = block(ctx, BOARD, &name(BOARD), |ui| {
            let mut paint = |ui: &mut Ui, area: Rect| {
                let (click, moves) = self.board.paint(ui, area, &rt);
                did = click;
                if moves {
                    smooth_frame(ui.ctx());
                }
            };
            if seat() == Seat::Phone {
                egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
                    let size = vec2(ui.available_width(), crate::hud_board::height_on_the_phone(ui.available_width()).max(ui.available_height()));
                    let (area, _) = ui.allocate_exact_size(size, Sense::hover());
                    paint(ui, area);
                });
            } else {
                paint(ui, ui.available_rect_before_wrap());
            }
        });
        if action.close {
            crate::hud_board::close_board();
        }
        self.board_clicked(did);
    }

    /// What a click on the board asks for.
    pub(super) fn board_clicked(&self, click: Option<crate::hud_board::BoardClick>) {
        match click {
            // A video tile clicked in the spotlight: the board has already opened it.
            Some(crate::hud_board::BoardClick::Watched(url)) => info!("[HUD] Video tile → {url}"),
            // A key of the suggestion bar: its tool call, as it stands. (The board's own
            // actions teach the bar where they are carried out; the others here.)
            Some(crate::hud_board::BoardClick::Suggested(kind, key)) => {
                info!("[HUD] Suggestion [ {} ] → {} {}", key.label, key.tool, key.args);
                if key.tool != "hud_board" {
                    crate::hud_suggestions::learned(kind, key.label);
                }
                self.run_calls(vec![(key.tool, key.args)]);
            }
            _ => {}
        }
    }
}

// -------------------------------------------------------------------------------------- on Sir's phone ----

/// What the phone shows, and what came from it: between its page and the thread that draws.
#[derive(Default)]
struct Phone {
    id: String,
    /// It lies over the one before it, which waits beneath it as he left it.
    over: bool,
    /// What it is ("iPad"), as the page says.
    at: String,
    /// In the points he draws with; and how large the page is, and how much larger than on a phone he draws there.
    size: Vec2,
    ppp: f32,
    room: Vec2,
    zoom: f32,
    events: Vec<egui::Event>,
    /// When the view wants its next frame.
    asked: Option<Instant>,
    /// Its page, when the pictures on their way there went off (two at the most: no line gets a queue), and how long one
    /// takes.
    page: Option<UnboundedSender<Out>>,
    sent: VecDeque<Instant>,
    trip: f32,
    /// Which page that is, and since when there is none.
    turn: u64,
    alone: Option<Instant>,
    /// A finger is on it.
    held: bool,
    /// The page wants no more of it; it stays open on the PC.
    stays: bool,
    runs: bool,
}

impl Phone {
    /// Its page is so large, with so many pixels to a point.
    fn fits(&mut self, page: Vec2, dpr: f32) {
        self.room = held(self.room, page);
        self.zoom = zoom(self.room);
        (self.size, self.ppp) = (page / self.zoom, dpr * self.zoom);
        self.asked = Some(Instant::now());
    }
}

enum Out {
    Picture(Vec<u8>),
    Say(Value),
}

static PHONE: LazyLock<(Mutex<Phone>, Condvar)> = LazyLock::new(Default::default);

/// A page that went without a word may come back (its screen was locked, the line broke): the view waits so long for it.
const WAITS: Duration = Duration::from_secs(120);
/// So many bytes a second go to a phone that only watches.
const RESTING: f32 = 400_000.0;

/// While something moves a point of the phone is so many pixels of the picture: as the line bears it. (At rest it is as fine
/// as the phone.)
fn fineness(trip: f32) -> f32 {
    match trip {
        t if t < 0.09 => 2.0,
        t if t < 0.2 => 1.5,
        _ => 1.0,
    }
}

/// The phone's view looks again whether there is something to draw.
#[cfg(target_os = "ios")]
pub(crate) fn wakes() {
    PHONE.1.notify_all();
}

/// Draws view `id` for the phone until it is closed, there or here, or another screen has it.
fn on_the_phone(id: &str) -> Result<(), String> {
    use crate::mc_render::Fbo;
    render(|gl| {
        let (phone, wakes) = &*PHONE;
        let ring = |after: Duration| {
            let (phone, wakes) = &*PHONE;
            let mut p = lock(phone);
            let at = Instant::now().checked_add(after);
            if at.is_some() && p.asked.is_none_or(|asked| at < Some(asked)) {
                p.asked = at;
                wakes.notify_all();
            }
        };
        let mut scene = Scene::new(gl.clone(), id, Seat::Phone, ring)?;
        let mut beneath: Vec<Scene> = Vec::new();
        // The picture as the phone has it, and the smaller one that goes while something moves.
        let (mut whole, mut small): (Option<Fbo>, Option<Fbo>) = (None, None);
        let (mut last, mut told, mut turn) = ((Vec::new(), [0, 0]), None, 0);
        let (mut due, mut touched, mut fine) = (Instant::now(), Instant::now(), (2.0, Instant::now()));
        let mut size = vec2(390.0, 700.0);
        let result = loop {
            // (Inside a phone he draws only while his app is in front.)
            #[cfg(target_os = "ios")]
            let Some(_draws) = crate::ios_inside::draws() else {
                std::thread::sleep(Duration::from_millis(100));
                continue;
            };
            // (One beneath that another screen has by now is let go of.)
            while let Some(at) = beneath.iter().position(|below| seat_of(&below.id) != Some(Seat::Phone)) {
                beneath.remove(at).rest();
            }
            let gone = seat_of(&scene.id) != Some(Seat::Phone);
            let (ppp, zoom, events, finger, trip) = {
                let mut p = lock(phone);
                if p.alone.is_some_and(|since| since.elapsed() > WAITS) {
                    p.id.clear();
                }
                if p.id.is_empty() {
                    break Ok(());
                }
                if p.id != scene.id {
                    let (next, over) = (p.id.clone(), p.over);
                    drop(p);
                    match beneath.iter().position(|below| below.id == next) {
                        // Back to one beneath: what lay over it closes.
                        Some(at) => {
                            let mut above = beneath.split_off(at);
                            let below = above.remove(0);
                            above.push(std::mem::replace(&mut scene, below));
                            above.into_iter().rev().for_each(|gone| gone.end(size, false));
                            scene.back();
                        }
                        // Another one, over it or in its place: what lay there closes then. (And the lowest of four, which the
                        // way back opens anew.)
                        None => match Scene::new(gl.clone(), &next, Seat::Phone, ring) {
                            Ok(new) => {
                                beneath.push(std::mem::replace(&mut scene, new));
                                let closes = beneath.len().saturating_sub(if over { 3 } else { 0 });
                                beneath.drain(..closes).rev().for_each(|gone| gone.end(size, false));
                            }
                            Err(e) => break Err(e),
                        },
                    }
                    (last, told) = ((Vec::new(), [0, 0]), None);
                    continue;
                }
                let (now, ready) = (Instant::now(), p.page.is_some() && p.sent.len() < 2);
                if let Some(asked) = p.asked.take() {
                    due = due.min(asked);
                }
                if !gone && (!ready || (p.events.is_empty() && due > now)) {
                    // (A picture that never arrives holds nothing up for good.)
                    if p.sent.front().is_some_and(|at| at.elapsed() > Duration::from_secs(8)) {
                        p.sent.clear();
                    }
                    let most = if ready { due - now } else { Duration::from_secs(1) };
                    drop(wakes.wait_timeout(p, most.min(Duration::from_secs(1))));
                    continue;
                }
                // (A page that came anew has nothing of it yet.)
                if std::mem::replace(&mut turn, p.turn) != p.turn {
                    (last, told) = ((Vec::new(), [0, 0]), None);
                }
                size = p.size;
                (p.ppp, p.zoom, std::mem::take(&mut p.events), p.held, p.trip)
            };
            if finger || !events.is_empty() {
                touched = Instant::now();
            }
            if fineness(trip) != fine.0 && fine.1.elapsed() > Duration::from_secs(2) {
                fine = (fineness(trip), Instant::now());
            }
            let began = Instant::now();
            // SAFETY: the context that `render` made is current on this thread until it returns.
            let there = |fbo: &mut Option<Fbo>, ppp: f32| unsafe {
                let wanted = [(size.x * ppp).round() as i32, (size.y * ppp).round() as i32];
                if fbo.as_ref().is_none_or(|fbo| fbo.size != wanted) {
                    if let Some(old) = fbo.take() {
                        old.free(&gl);
                    }
                    *fbo = Some(Fbo::new(&gl, wanted, (glow::RGBA8 as i32, glow::RGBA, glow::UNSIGNED_BYTE), false)?);
                }
                Ok::<(), String>(())
            };
            // (An iPad's screen is three of a phone's: what moves on it is a little coarser, so that it stays as quick.)
            let most = |pixels: f32| ppp.min((pixels / (size.x * size.y)).sqrt());
            if let Err(e) = there(&mut whole, most(6.0e6)).and_then(|()| there(&mut small, most(1.8e6).min(fine.0))) {
                break Err(e);
            }
            let (Some(whole), Some(small)) = (&whole, &small) else { continue };
            // (A touch may open another window of his.)
            let errand = events.iter().any(|e| matches!(e, egui::Event::PointerButton { pressed: false, .. } | egui::Event::Key { key: egui::Key::Enter, .. })).then(Errand::begin);
            // SAFETY: as above.
            unsafe { whole.bind(&gl) };
            let Some(pause) = scene.draw(size, most(6.0e6), events) else {
                let below = beneath.pop();
                let mut p = lock(phone);
                if p.id == scene.id {
                    if let Some(page) = &p.page {
                        let _ = page.send(Out::Say(json!({ "over": true })));
                    }
                    p.id = below.as_ref().map(|below| below.id.clone()).unwrap_or_default();
                }
                drop(p);
                let Some(below) = below else { break Ok(()) };
                std::mem::replace(&mut scene, below).end(size, false);
                scene.back();
                (last, told) = ((Vec::new(), [0, 0]), None);
                continue;
            };
            if let (Some(errand), Some((_, rt, _))) = (errand, HOME.get()) {
                rt.spawn(errand.followed());
            }
            lock(phone).asked = None;
            let moves = pause < Duration::from_millis(45) || touched.elapsed() < Duration::from_millis(250);
            // SAFETY: as above.
            let (rows, wide) = unsafe {
                if moves {
                    whole.copy_into(&gl, small);
                    (small.pixels(&gl), small.size)
                } else {
                    (whole.pixels(&gl), whole.size)
                }
            };
            let part = if last.1 == wide { changed(&last.0, &rows, wide[0] as usize) } else { Some([0, 0, wide[0] as usize, wide[1] as usize]) };
            let mut weighs = 0.0;
            if let Some(part) = part {
                let picture = match packed(&rows, wide, part, if moves { 74 } else { 90 }) {
                    Ok(picture) => picture,
                    Err(e) => break Err(e),
                };
                weighs = picture.len() as f32;
                last = (rows, wide);
                let mut p = lock(phone);
                p.sent.push_back(Instant::now());
                if let Some(page) = &p.page {
                    let _ = page.send(Out::Picture(picture));
                }
            }
            let least = if moves { 1.0 / 60.0 } else { (weighs / RESTING).max(0.09) };
            due = began + pause.clamp(Duration::from_secs_f32(least), Duration::from_secs(1).max(Duration::from_secs_f32(least)));
            let now = Some(json!({ "fields": scene.fields(zoom), "title": scene.stage.title.clone() }));
            if now != told && now.clone().is_some_and(tell) {
                told = now;
            }
        };
        let stays = std::mem::take(&mut lock(phone).stays);
        beneath.into_iter().for_each(|below| below.end(size, false));
        scene.end(size, stays);
        // SAFETY: as above.
        unsafe { [whole, small].into_iter().flatten().for_each(|fbo| fbo.free(&gl)) };
        result
    })
}

/// The part of a picture `wide` pixels across that is not as it was: left, top (from its lowest row), width and height.
fn changed(was: &[u8], is: &[u8], wide: usize) -> Option<[usize; 4]> {
    let row = wide * 4;
    let differs = |y: &usize| was[y * row..(y + 1) * row] != is[y * row..(y + 1) * row];
    let high = is.len() / row;
    let top = (0..high).find(differs)?;
    let bottom = (0..high).rev().find(differs)?;
    let (mut left, mut right) = (wide, 0);
    for y in top..=bottom {
        let (a, b) = (&was[y * row..(y + 1) * row], &is[y * row..(y + 1) * row]);
        if let Some(first) = a[..left * 4].iter().zip(&b[..left * 4]).position(|(a, b)| a != b) {
            left = first / 4;
        }
        if let Some(last) = a[right * 4..].iter().zip(&b[right * 4..]).rposition(|(a, b)| a != b) {
            right += last / 4 + 1;
        }
    }
    Some([left, top, right - left, bottom - top + 1])
}

/// That part of the rows the graphics card handed over (the lowest first) as the page takes it: where it stands in a picture
/// of what size, six numbers of two bytes each, and a JPEG.
fn packed(rows: &[u8], [wide, high]: [i32; 2], [x, y, w, h]: [usize; 4], quality: u8) -> Result<Vec<u8>, String> {
    let top = high as usize - y - h;
    let mut out: Vec<u8> = [x, top, w, h, wide as usize, high as usize].into_iter().flat_map(|n| (n as u16).to_le_bytes()).collect();
    out.append(&mut jpeg(rows, wide as usize, [x, y, w, h], quality)?);
    Ok(out)
}

/// The part of such rows, `wide` pixels across, as a JPEG.
pub(super) fn jpeg(rows: &[u8], wide: usize, [x, y, w, h]: [usize; 4], quality: u8) -> Result<Vec<u8>, String> {
    let row = wide * 4;
    let mut upright = Vec::with_capacity(w * h * 4);
    (y..y + h).rev().for_each(|y| upright.extend_from_slice(&rows[y * row + x * 4..y * row + (x + w) * 4]));
    let mut out = Vec::new();
    jpeg_encoder::Encoder::new(&mut out, quality).encode(&upright, w as u16, h as u16, jpeg_encoder::ColorType::Rgba).map_err(|e| e.to_string())?;
    Ok(out)
}

/// What can be opened there at any time: its name in the list, the dock's, and the order that opens it.
const OPENS: [(&str, &str, &str); 10] = [
    ("Earth", earth_view::ID, "show me the earth"),
    ("Home network", radar_view::ID, "show the network radar"),
    ("Disk map", disk_map_view::ID, "show the disk map"),
    ("Chess", crate::chess_board::ID, "open the chess board"),
    ("Clips", clips_view::ID, "show my clips"),
    ("Mixer", mixer_view::ID, "open the mixer"),
    ("Widget studio", widget_studio_view::ID, "open the widget studio"),
    ("Settings", settings_panel::ID, "open the settings"),
    ("Feature Lab", features_view::ID, "open the feature lab"),
    ("Changes", crate::changes::ID, "show me the changes"),
];

/// The one of them Sir means (in German too).
fn known(name: &str) -> Option<&'static (&'static str, &'static str, &'static str)> {
    // (The radar is known by any "network", the Earth by any "erde": "the network settings", "die Pferde" are neither.)
    static ITS: LazyLock<crate::pattern::Regex> = LazyLock::new(|| {
        crate::pattern::re(concat!(
            r"^(?:(?:the|my|your|our|jais|live|3d|whole|of|planet|earths?|globe|erde|globus|weltkugel|weltkarte|world|map|satellite|satellitenansicht|satellitenbild|imagery|view|home|network|netzwerk|heimnetzwerk|heimnetz|netzwerkradar",
            r"|radar|lan|scan|disk|drive|storage|space|usage|treemap|speicherkarte|festplattenkarte|window|panel|fenster|ansicht|karte|die|das|den|der|dem|meine?[mnrs]?|deine?[mnrs]?)(?: |$))+$"
        ))
    });
    let by = |wanted: &str| OPENS.iter().find(|(named, id, _)| *id == wanted || named.to_lowercase() == wanted);
    by(name).or_else(|| by(crate::jai_views::JaiSubWindow::parse(name).filter(|_| ITS.is_match(name))?.id()))
}

/// The call of an order that shows something, or of its other wording ("show the weather" is "what's the weather").
pub(crate) fn call_of(order: &str) -> Option<(String, Value)> {
    crate::examples::call_of(order).or_else(|| crate::brain::another_way(order).and_then(|(wording, _)| crate::examples::call_of(&wording)))
}

/// The order that opens the view he calls so.
pub(crate) fn order_for(name: &str) -> Option<&'static str> {
    known(name).map(|(_, _, order)| *order)
}

/// The view he calls so goes to the TV, or comes to the PC; one that is closed opens there. What there is to say of it.
pub(crate) async fn put(tools: &crate::tools::ToolContext, name: &str, on_tv: bool) -> Option<String> {
    let id = match meant(name) {
        Some((id, _)) => id,
        // (The TV shows only what is open.)
        None if on_tv => match bring(tools, known(name)?.1, Seat::Tv).await {
            Ok(id) => id,
            Err(e) => return Some(e),
        },
        None => known(name)?.1.to_string(),
    };
    let (tool, args) = match on_tv {
        true => (crate::tv::TOOL.to_string(), json!({ "action": "show", "what": "window", "view": id })),
        false if away(&id) => {
            home(&id);
            return None;
        }
        false => crate::examples::call_of(order_for(name)?)?,
    };
    let did = tools.execute(&tool, &args).await;
    (on_tv || !did.success).then(|| did.output.rsplit_once("\nSpoken: ").map_or(did.output.as_str(), |(_, line)| line).trim().to_string())
}

/// What the view with this name in the dock is called.
pub(crate) fn name(id: &str) -> String {
    if id == BOARD {
        return crate::hud_board::topic().map_or("Report".into(), |(topic, _)| crate::kit_voice::capitalised(&topic));
    }
    // (Those whose name with the dock is no name to read, for as long as they are not open.)
    const CALLED: [(&str, &str); 9] = [("missed", "What you missed"), ("workout_finance", "Gym and finances"), ("system_telemetry", "PC stats"), ("how_i_work", "How I work"), ("look_back", "Look back"), ("model3d", "3D model"), ("esp32_desk", "ESP32 workbench"), ("print_desk", "3D printing"), ("kit_privacy", "Privacy")];
    let called = CALLED.iter().find(|(known, _)| *known == id).map(|(_, name)| name.to_string());
    let open = || views().into_iter().find(|(open, _)| open == id).map(|(_, title)| plain(&title));
    OPENS.iter().find(|(_, known, _)| *known == id).map(|(name, ..)| name.to_string()).or(called).or_else(open).unwrap_or_else(|| crate::kit_voice::capitalised(&id.replace('_', " ")))
}

/// The screen a view stands on, for the phone's page.
pub(crate) fn screen_of(id: &str) -> String {
    match seat_of(id) {
        Some(Seat::Phone) => Some(lock(&PHONE.0).at.clone()).filter(|at| !at.is_empty()).unwrap_or_else(|| "phone".into()),
        Some(Seat::Tv) => "tv".into(),
        _ => "pc".into(),
    }
}

/// So many pixels of the TV are a point there: a few cards or lines are larger than a whole map.
pub(super) fn fine(id: &str) -> f32 {
    match id {
        BOARD => match crate::hud_board::block_count() {
            0..=2 => 3.0,
            3..=4 => 2.5,
            _ => 2.0,
        },
        earth_view::ID | radar_view::ID | disk_map_view::ID | crate::chess_board::ID | mixer_view::ID | clips_view::ID => 2.0,
        _ => 2.5,
    }
}

/// A view's title without what it says about itself, and not in capitals ("NEWS").
pub(crate) fn plain(title: &str) -> String {
    // ("J.A.I. // FINANCE TRACKER", "Hub // integrations and productivity".)
    let title = title.trim_start_matches("J.A.I. // ").split("//").next().unwrap_or(title).trim();
    if title.chars().filter(|c| c.is_uppercase()).count() > 3 && !title.chars().any(char::is_lowercase) {
        return crate::kit_voice::capitalised(&title.to_lowercase());
    }
    title.to_string()
}

/// What else could be opened there: its name with the dock, and in the list.
pub(crate) fn closed() -> Vec<Value> {
    let open = views();
    OPENS.iter().filter(|(_, id, _)| !open.iter().any(|(there, _)| there == id) && !(crate::platform::inside() && crate::phone_self::shows_the_pc(id))).map(|(name, id, _)| json!({ "id": id, "title": name })).collect()
}

/// The line of a phone that shows a view, for as long as its page does and Sir is `still` logged in on it.
pub(crate) async fn serve(mut from: Reader, to: Writer, app: Jai, still: impl Fn() -> bool + Send) {
    let (page, mut pictures) = unbounded_channel();
    let (phone, wakes) = &*PHONE;
    let (mut touches, mut heard, mut shown, mut turn) = (Touches::default(), Instant::now(), String::new(), 0);
    let mut leaves = None;
    while leaves.is_none() {
        let text = tokio::select! {
            said = from.recv() => match said {
                Ok(Message::Text(text)) => text,
                Ok(Message::Binary(_)) => continue,
                Ok(Message::Close(..)) | Err(_) => break,
            },
            Some(next) = pictures.recv() => {
                let sent = match next {
                    Out::Picture(picture) => to.send_binary(&picture).await,
                    Out::Say(what) => to.send_text(&what.to_string()).await,
                };
                if sent.is_err() {
                    break;
                }
                continue;
            }
            () = tokio::time::sleep(Duration::from_secs(4)) => {
                if heard.elapsed() > Duration::from_secs(30) || !still() {
                    break;
                }
                continue;
            }
        };
        if !still() {
            break;
        }
        heard = Instant::now();
        let Ok(said) = serde_json::from_str::<Value>(&text) else { continue };
        let number = |key: &str| said[key].as_f64().filter(|n| n.is_finite()).map(|n| n as f32);
        // (How large the phone is, with the view and whenever it is turned.)
        let fits = |p: &mut Phone| {
            if let (Some(w), Some(h)) = (number("w"), number("h")) {
                p.fits(vec2(w.clamp(240.0, 1600.0), h.clamp(160.0, 1600.0)), number("dpr").unwrap_or(2.0).clamp(1.0, 3.0));
            }
        };
        if let Some(id) = said["open"].as_str() {
            // (A page that was only put away fetches nothing back that went elsewhere meanwhile.)
            let elsewhere = if said["again"] == true && lock(phone).id != id { elsewhere(id) } else { None };
            let came = match elsewhere {
                Some(there) => Err(format!("It is on the {there}.")),
                None => bring(app.tools(), id, Seat::Phone).await,
            };
            match came {
                Ok(id) => {
                    let start = {
                        let mut p = lock(phone);
                        if let Some(other) = p.page.as_ref().filter(|_| p.turn != turn) {
                            let _ = other.send(Out::Say(json!({ "over": true, "gone": true, "note": "It is on your other screen." })));
                        }
                        // (Whoever draws knows by it that this page has nothing of it yet.)
                        p.turn += 1;
                        turn = p.turn;
                        (p.id, p.page, p.alone, p.held, p.stays, p.over) = (id.clone(), Some(page.clone()), None, false, false, said["over"] == true);
                        p.sent.clear();
                        p.events.clear();
                        fits(&mut p);
                        p.at = said["at"].as_str().unwrap_or("phone").chars().take(12).collect();
                        !std::mem::replace(&mut p.runs, true)
                    };
                    shown = id;
                    if start {
                        begin();
                    }
                }
                Err(why) => {
                    let _ = to.send_text(&json!({ "note": why, "over": true }).to_string()).await;
                }
            }
        }
        // (Read before the phone is locked: what two fingers do wakes the view, and that locks it.)
        let mut events = Vec::new();
        let (wide, zoom) = {
            let p = lock(phone);
            (p.size.x, p.zoom.max(1.0))
        };
        let fingers = said["f"].as_array().map(|all| crate::touch::places(all).into_iter().map(|(id, at)| (id, at / zoom)).collect::<Vec<_>>());
        if let Some(now) = &fingers {
            touches.read(number("t").unwrap_or(0.0).into(), now, window(&shown, Seat::Phone), wide, &mut events);
        }
        // (A mouse's wheel, or the trackpad of an iPad's keyboard.)
        if let Some(wheel) = said["wheel"].as_array() {
            let along = |of: &Value, n: usize| of.get(n).and_then(Value::as_f64).unwrap_or(0.0).clamp(-4000.0, 4000.0) as f32;
            let by = vec2(along(&json!(wheel), 0), along(&json!(wheel), 1)) / zoom;
            events.push(egui::Event::PointerMoved(pos2(along(&said["over"], 0), along(&said["over"], 1)) / zoom));
            events.push(match said["pinch"] == true {
                true => egui::Event::Zoom((by.y * zoom / 200.0).clamp(-1.0, 1.0).exp()),
                false => egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: by, modifiers: egui::Modifiers::NONE },
            });
        }
        if let Some(text) = said["type"].as_str() {
            // (The whole of what stands in the phone's own field: it takes the place of what was there.)
            events.push(key(egui::Key::A, egui::Modifiers::COMMAND));
            events.push(if text.is_empty() { key(egui::Key::Backspace, egui::Modifiers::NONE) } else { egui::Event::Text(text.chars().take(2000).collect()) });
        }
        match said["key"].as_str() {
            Some("enter") => events.push(key(egui::Key::Enter, egui::Modifiers::NONE)),
            Some("escape") => events.push(key(egui::Key::Escape, egui::Modifiers::NONE)),
            _ => {}
        }
        // (It stays here until the TV has it.)
        if said["leave"] == "tv" {
            let (tools, id) = (app.tools().clone(), shown.clone());
            tokio::spawn(async move {
                if let Some(line) = put(&tools, &id, true).await {
                    tell(json!({ "note": line }));
                }
            });
            continue;
        }
        leaves = said["leave"].as_str().map(|to| to == "pc");
        let mut p = lock(phone);
        // (Another page has it by now.)
        if p.turn != turn {
            break;
        }
        fits(&mut p);
        if said["got"].is_i64() {
            if let Some(at) = p.sent.pop_front() {
                p.trip += (at.elapsed().as_secs_f32() - p.trip) * 0.2;
            }
        }
        if let Some(now) = fingers {
            p.held = !now.is_empty();
        }
        p.events.append(&mut events);
        drop(p);
        wakes.notify_all();
    }
    // (Where another page has it by now, this one is told so first.)
    while let Ok(next) = pictures.try_recv() {
        if let Out::Say(what) = next {
            let _ = to.send_text(&what.to_string()).await;
        }
    }
    let mut p = lock(phone);
    if p.turn == turn {
        (p.page, p.held, p.alone) = (None, false, Some(Instant::now()));
        if let Some(stays) = leaves {
            p.id.clear();
            p.stays = stays;
        }
    }
    drop(p);
    wakes.notify_all();
}

fn key(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }
}

/// The thread that draws for the phone, one view after another, until it shows none any more.
fn begin() {
    let began = apart(|| {
        let (phone, wakes) = &*PHONE;
        loop {
            let id = {
                let mut p = lock(phone);
                if p.id.is_empty() {
                    p.runs = false;
                    return;
                }
                p.id.clone()
            };
            let ended = crate::crash_guard::guard("a view on the phone", || on_the_phone(&id)).unwrap_or_else(|| Err("its drawing stopped".into()));
            SEAT.set(Seat::Pc);
            // (What a fault left behind there, beneath it too.)
            let mut left = if ended.is_err() { vec![id.clone()] } else { Vec::new() };
            lock(&PLACES).drawn.retain(|(drawn, seat)| {
                if *seat == Seat::Phone {
                    left.push(drawn.clone());
                }
                *seat != Seat::Phone
            });
            left.iter().for_each(|id| leave(id, Seat::Phone, true));
            let mut p = lock(phone);
            if let Err(e) = ended {
                p.id.clear();
                warn!("[FAR] {id} on the phone: {e}");
                if let Some(page) = &p.page {
                    let _ = page.send(Out::Say(json!({ "over": true, "gone": true, "note": "I can't show that one there." })));
                }
            }
            drop(p);
            wakes.notify_all();
        }
    });
    if !began {
        lock(&PHONE.0).runs = false;
    }
}

/// A frame of the HUD goes deep: a thread that draws one has more room than others.
pub(super) const DEEP: usize = 16 << 20;

fn apart(run: impl FnOnce() + Send + 'static) -> bool {
    std::thread::Builder::new().name("jai-far".into()).stack_size(DEEP).spawn(run).inspect_err(|e| warn!("[FAR] {e}")).is_ok()
}

/// Fingers on a view that lies under them: one is the pointer itself, two size, turn and lean it (`touch`).
#[derive(Default)]
struct Touches {
    /// The one finger: which, where it came down and where it is, when it came, and whether it went anywhere or has been the
    /// other button already.
    one: Option<One>,
    two: Fingers,
    last: f64,
}

#[derive(Clone, Copy)]
struct One {
    from: Pos2,
    at: Pos2,
    since: f64,
    gone: bool,
    done: bool,
}

impl Touches {
    /// They are here now, `t` milliseconds on the phone's clock, over the view in this `window`.
    fn read(&mut self, t: f64, now: &[(i64, Pos2)], window: ViewportId, wide: f32, events: &mut Vec<egui::Event>) {
        use egui::PointerButton::{Primary, Secondary};
        /// A finger that rests so long is the other button.
        const RESTS: f64 = 500.0;
        let button = |pos: Pos2, button: egui::PointerButton, pressed: bool| egui::Event::PointerButton { pos, button, pressed, modifiers: egui::Modifiers::NONE };
        // (Away and back at once: egui takes it for no click.)
        let never_mind = |at: Pos2| [egui::Event::PointerMoved(at + vec2(24.0, 0.0)), egui::Event::PointerMoved(at), button(at, Primary, false)];
        let seconds = ((t - self.last) / 1000.0) as f32;
        self.last = t;
        if now.len() > 1 || self.two.busy() {
            if let Some(one) = self.one.take() {
                if !one.done {
                    events.extend(never_mind(one.at));
                }
                events.push(egui::Event::PointerGone);
            }
            crate::touch::over(window, &mut self.two, t, now, wide, seconds);
            return;
        }
        match (self.one, now) {
            (None, [(_, at)]) => {
                self.one = Some(One { from: *at, at: *at, since: t, gone: false, done: false });
                events.extend([egui::Event::PointerMoved(*at), button(*at, Primary, true)]);
            }
            (Some(one), [(_, at)]) if !one.done => {
                let gone = one.gone || one.from.distance(*at) > 8.0;
                let done = !gone && t - one.since >= RESTS;
                if done {
                    events.extend(never_mind(*at));
                    events.extend([button(*at, Secondary, true), button(*at, Secondary, false)]);
                } else {
                    events.push(egui::Event::PointerMoved(*at));
                }
                self.one = Some(One { at: *at, gone, done, ..one });
            }
            (Some(one), []) => {
                self.one = None;
                if !one.done {
                    events.push(button(one.at, Primary, false));
                }
                events.push(egui::Event::PointerGone);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_window_of_the_phones_list_has_an_order_he_reads() {
        for (name, _, order) in OPENS {
            assert!(crate::examples::call_of(order).is_some(), "{name}: {order}");
        }
        assert_eq!((plain("NEWS").as_str(), plain("Earth // orbit").as_str(), plain("PC").as_str()), ("News", "Earth", "PC"));
    }

    #[test]
    fn a_finger_on_the_phone_is_the_pointer() {
        let window = ViewportId::from_hash_of("a phone that is not there");
        let does = |ways: &[(f64, &[(f32, f32)])]| {
            let (mut touches, mut events) = (Touches::default(), Vec::new());
            for (t, places) in ways {
                let now: Vec<(i64, Pos2)> = places.iter().enumerate().map(|(n, (x, y))| (n as i64, pos2(*x, *y))).collect();
                touches.read(*t, &now, window, 390.0, &mut events);
            }
            let pressed = |which: egui::PointerButton| events.iter().filter(|e| matches!(e, egui::Event::PointerButton { button, pressed: true, .. } if *button == which)).count();
            (pressed(egui::PointerButton::Primary), pressed(egui::PointerButton::Secondary), events)
        };
        // A tap is a click where it was.
        let (left, right, events) = does(&[(0.0, &[(100.0, 200.0)]), (90.0, &[])]);
        assert_eq!((left, right, events.len()), (1, 0, 4));
        assert!(matches!(events[2], egui::Event::PointerButton { pos, pressed: false, .. } if pos == pos2(100.0, 200.0)));
        // One that rests is the other button, once, and no click besides.
        let (left, right, events) = does(&[(0.0, &[(100.0, 200.0)]), (300.0, &[(101.0, 200.0)]), (520.0, &[(101.0, 200.0)]), (700.0, &[(101.0, 200.0)]), (900.0, &[])]);
        assert_eq!((left, right), (1, 1));
        assert!(events.contains(&egui::Event::PointerMoved(pos2(125.0, 200.0))), "the click it began is called off");
        // One that goes far rests no more, however long it stays.
        let (_, right, _) = does(&[(0.0, &[(100.0, 200.0)]), (100.0, &[(160.0, 200.0)]), (900.0, &[(160.0, 200.0)]), (950.0, &[])]);
        assert_eq!(right, 0);
        // A second one ends what the first held, and it is held no more when that one leaves.
        let (left, _, events) = does(&[(0.0, &[(100.0, 200.0)]), (50.0, &[(100.0, 200.0), (200.0, 300.0)]), (90.0, &[(100.0, 200.0)]), (120.0, &[])]);
        assert_eq!((left, events.last()), (1, Some(&egui::Event::PointerGone)));
    }

    #[test]
    fn an_ipad_is_no_large_phone() {
        let told = |size: Vec2| drawn_at(Seat::Phone, size, || (phone(), narrow(), upright()));
        assert_eq!([vec2(390.0, 700.0), vec2(844.0, 340.0), vec2(820.0, 1110.0), vec2(1180.0, 750.0)].map(told), [(true, true, true), (true, false, false), (true, false, true), (true, false, false)]);
        assert_eq!(drawn_at(Seat::Tv, vec2(400.0, 700.0), || (phone(), narrow(), upright())), (false, false, false));
        // He draws a fifth larger on an iPad; its keyboard changes nothing about that, and turned it is measured anew.
        let mut page = Phone::default();
        let mut fits = |w: f32, h: f32| {
            page.fits(vec2(w, h), 2.0);
            (page.zoom, (page.size.x * page.ppp).round(), (page.size.y * page.ppp).round())
        };
        assert_eq!([fits(1180.0, 752.0), fits(1180.0, 380.0), fits(820.0, 1112.0)], [(1.2, 2360.0, 1504.0), (1.2, 2360.0, 760.0), (1.2, 1640.0, 2224.0)]);
        assert_eq!([fits(390.0, 700.0), fits(390.0, 360.0), fits(844.0, 326.0), fits(507.0, 1112.0)].map(|(zoom, ..)| zoom), [1.0; 4]);
    }

    #[test]
    fn only_what_changed_goes_to_the_phone() {
        let (wide, high) = (40, 30);
        let was = vec![7u8; wide * high * 4];
        assert_eq!(changed(&was, &was, wide), None);
        let mut is = was.clone();
        for (x, y) in [(12, 5), (30, 9), (20, 7)] {
            is[(y * wide + x) * 4 + 1] = 200;
        }
        assert_eq!(changed(&was, &is, wide), Some([12, 5, 19, 5]));
        // It says where it stands from the top, and is a JPEG of that size.
        let out = packed(&is, [40, 30], [12, 5, 19, 5], 80).unwrap();
        let numbers: Vec<u16> = out[..12].chunks(2).map(|n| u16::from_le_bytes([n[0], n[1]])).collect();
        assert_eq!(numbers, [12, 20, 19, 5, 40, 30]);
        let picture = image::load_from_memory(&out[12..]).unwrap();
        assert_eq!((picture.width(), picture.height()), (19, 5));
    }

    #[test]
    fn a_view_stands_on_one_screen_at_a_time() {
        // (Names of its own: other tests' views go through the same book.)
        let (one, other) = ("far_test_one", "far_test_other");
        assert!(here(one, true));
        stood(one, true);
        take(one, Seat::Phone);
        assert!(!here(one, true) && away(one) && !begun(one));
        // (The dock knows some of them by the titles of their windows alone.)
        bears(one, "Far test");
        assert_eq!((view_of("window:Far test".into()).as_str(), view_of("window:Another".into()).as_str()), (one, "window:Another"));
        // By word it comes back, or closes there.
        for (said, args) in [
            ("Move it to the PC", json!({ "what": "it", "on": "PC" })),
            ("Put it back on my PC", json!({ "what": "it", "on": "PC" })),
            ("Bring the window back to my computer", json!({ "what": "it", "on": "PC" })),
            ("Take it off my phone", json!({ "what": "it", "on": "PC" })),
            ("Show it on my screen", json!({ "what": "it", "on": "PC" })),
            ("Schieb es auf den PC", json!({ "what": "it", "on": "PC" })),
            ("Close it on my phone", json!({ "what": "it", "close": true })),
            ("Close the window on my iPad", json!({ "what": "it", "close": true })),
            ("Mach es auf dem Handy zu", json!({ "what": "it", "close": true })),
        ] {
            assert_eq!(crate::phone_windows::command(said), Some(args), "{said}");
        }
        // The TV takes it over: the phone leaving it changes nothing.
        take(one, Seat::Tv);
        leave(one, Seat::Phone, false);
        assert_eq!(seat_of(one), Some(Seat::Tv));
        leave(one, Seat::Tv, false);
        assert!(here(one, true));
        // What opens by an order for the phone comes up on none of the PC's; what may not leave the PC does.
        let errand = Errand::begin();
        assert!(!here(other, true) && here("login", true));
        assert_eq!(lock(&PLACES).fresh.last().map(String::as_str), Some(other));
        drop(errand);
        assert!(here(other, true));
        // … and so does what a tool opens in an order given on the phone's page.
        let (order, tool) = (Errand::order(), Runs::begin());
        assert!(!here("far_test_third", true));
        drop((order, tool));
        assert!(here("far_test_third", true));
        // "Close it" there means the window that came up on the PC by its order, a moment after it; not one Sir opened himself.
        {
            let _dock = crate::hud_dock::test_lock();
            crate::hud_dock::publish_window("window:Far test four", "Far test four");
            assert_ne!(there_last().as_deref(), Some("window:Far test four"));
            crate::hud_dock::window_gone("window:Far test four");
            ordered(Instant::now());
            crate::hud_dock::publish_window("window:Far test five", "Far test five");
            assert_eq!(there_last().as_deref(), Some("window:Far test five"));
            crate::hud_dock::window_gone("window:Far test five");
        }
        // The PC waits until the far screen has let go of what the graphics card holds for it.
        lock(&PLACES).drawn.push((one.into(), Seat::Phone));
        assert!(!here(one, true));
        lock(&PLACES).drawn.retain(|(drawn, _)| drawn != one);
        assert!(here(one, true));
        stood(one, false);
    }
}
