//! The EARTH block (`crate::earth`): a window of its own (a block on the board in a session without windows).
//!
//! The globe is drawn on the GPU (`earth_gl`: one paint callback, a ray-cast sphere lit by the
//! sun, its base imagery and the clipmaps of tiles around the view) against a starfield in the
//! theme's colour. Until that callback has drawn (and for good where the driver cannot) the globe
//! is a textured egui mesh: a polar grid from the middle of the view out to the limb whose
//! vertices carry their latitude and longitude as equirectangular UVs, with a fresnel rim. Below
//! ~1 600 km a flat Web Mercator map of tiles takes over, to street level. Over either: the layers
//! (earthquakes, storms, wildfires, the ISS, flights, the peaks, Sir's "YOU"), the info card (the
//! time and the coordinates of the point in view), the place chip (a card with the weather on the
//! flat map), the tour's caption, the legend, the scale, the control column and, after an area
//! query, the drawer of results under the map.

use super::far::{self, Seat};
use super::{stroke, strip_ink, strip_muted};
use crate::earth::{self as model, Bbox, Camera, Earth, EventKind, Flight, FlatView, GeoEvent, GlobeView, Iss, Layer, Look, Outlook, Overlay, Quake, TileKey, TileLayer, Tilt};
use crate::earth_gl as gl;
use eframe::egui::{self, epaint::Vertex, pos2, vec2, Align2, Color32, FontId, Frame, Galley, Margin, Mesh, Painter, Pos2, Rect, Sense, Shape, Stroke, TextureId, Ui, UiBuilder, Vec2, ViewportBuilder, ViewportClass, ViewportCommand, ViewportId};
use std::f32::consts::{PI, TAU};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::runtime::Handle;

/// The block's id on the board.
pub(super) const ID: &str = "earth";
const TITLE: &str = "Earth";
/// The closed Earth's textures have been let go (once, not every frame it stays closed).
static LET_GO: AtomicBool = AtomicBool::new(true);

/// The globe mesh: rings from the middle of the view out to the limb, segments around.
const RINGS: usize = 40;
const SEGMENTS: usize = 128;
fn space() -> Color32 {
    crate::holo::theme().void()
}
/// Cards, chips and callouts: opaque enough to hide what lies under them.
fn card() -> Color32 {
    crate::holo::a(crate::holo::theme().void(), 0.89)
}
fn quake_low() -> Color32 {
    crate::holo::theme().warn()
}
fn quake_mid() -> Color32 {
    let t = crate::holo::theme();
    crate::holo::mix(t.warn(), t.alert(), 0.5)
}
fn quake_high() -> Color32 {
    crate::holo::theme().alert()
}
/// Storm spirals: the fault colour.
fn storm() -> Color32 {
    crate::holo::theme().alert()
}
fn storm_text() -> Color32 {
    let t = crate::holo::theme();
    crate::holo::mix(t.alert(), t.hot(), 0.45)
}
fn fire() -> Color32 {
    crate::holo::theme().warn()
}
fn fire_core() -> Color32 {
    crate::holo::theme().hot()
}
fn white_ink() -> Color32 {
    crate::holo::theme().ink()
}
/// The map's dark scrim under labels and scale: the canvas at `a` of its strength.
fn scrim(a: f32) -> Color32 {
    crate::holo::a(crate::holo::theme().void(), a)
}
/// The geomagnetic north pole: the middle of the aurora's ring.
const MAGNETIC_POLE: (f64, f64) = (80.65, -72.68);
/// One beat of the halo around the strongest earthquake.
const PULSE_SECS: f64 = 1.2;
/// Inside a card: the margin, the gap between pieces of a row and between rows, an icon's box.
const PAD: f32 = 7.0;
const PIECE_GAP: f32 = 9.0;
const ROW_GAP: f32 = 2.0;
const ICON: f32 = 10.0;
/// Labels on the map at most (the strongest earthquakes first).
const MAX_LABELS: usize = 48;
/// The highest the camera stands for his home's mark to show (a country in view).
const HOME_MARK_MAX_KM: f64 = 2_500.0;

/// As large as it is read from there: the TV stands across the room.
fn sized(size: f32) -> f32 {
    super::ts(size)
        * match far::seat() {
            Seat::Pc => 1.0,
            Seat::Phone => 1.1,
            Seat::Tv => 1.3,
        }
}

fn mono(size: f32) -> FontId {
    crate::holo::font(crate::holo::Face::Mono, sized(size))
}

fn display(size: f32) -> FontId {
    crate::holo::font(crate::holo::Face::Figure, sized(size))
}

fn strong(size: f32) -> FontId {
    crate::holo::font(crate::holo::Face::Strong, sized(size))
}

use crate::holo::mix;

/// `c` as light added to what lies under it (premultiplied, covering nothing): glows, the aurora.
fn light(c: Color32, a: f32) -> Color32 {
    let a = a.clamp(0.0, 1.0);
    let ch = |x: u8| (x as f32 * a).round() as u8;
    Color32::from_rgba_premultiplied(ch(c.r()), ch(c.g()), ch(c.b()), 0)
}

/// The theme's colours for one frame.
#[derive(Clone, Copy)]
struct Ink {
    /// The rim, the graticule, the footprint: the theme's primary, a little lighter.
    rim: Color32,
    accent: Color32,
    border: Color32,
    aurora: Color32,
}

fn ink() -> Ink {
    let p = crate::holo_theme::current();
    let (_, s, _) = crate::holo_theme::to_hsv(p.accent);
    let t = crate::holo::theme();
    Ink {
        // (The primary alone: a blend with the secondary is a third hue in a two-hue theme.)
        rim: mix(t.accent(), t.hot(), 0.2),
        accent: crate::hud_board::active_colour(),
        border: crate::hud_board::border_colour(),
        // (A colourless theme gets a colourless aurora.)
        aurora: if s < 0.28 { t.ink() } else { t.deep() },
    }
}

fn quake_radius(mag: f64) -> f32 {
    (3.0 + (mag - 4.5) * 2.2).clamp(2.2, 13.0) as f32
}

fn quake_colour(mag: f64) -> Color32 {
    if mag >= 6.0 {
        quake_high()
    } else if mag >= 5.0 {
        quake_mid()
    } else {
        quake_low()
    }
}

// ------------------------------------------------------------------------------ layout ----

/// Where the parts of the block go: the map, the drawer under it, the credits at the bottom.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Layout {
    map: Rect,
    drawer: Option<Rect>,
    credits: Rect,
}

impl Layout {
    fn new(full: Rect, drawer: bool, credits_h: f32) -> Self {
        let credits = Rect::from_min_max(pos2(full.left(), full.bottom() - credits_h), full.max);
        let above = if credits_h > 0.0 { credits.top() - 4.0 } else { full.bottom() };
        let room = (above - full.top()).max(0.0);
        let (bottom, drawer) = if drawer {
            let (share, most) = if far::far() { (0.38, 300.0) } else { (0.28, 190.0) };
            let h = (room * share).clamp(80.0, most).min(room * 0.5);
            (above - h - 6.0, Some(Rect::from_min_max(pos2(full.left(), above - h), pos2(full.right(), above))))
        } else {
            (above, None)
        };
        Self { map: Rect::from_min_max(full.min, pos2(full.right(), bottom.max(full.top() + 40.0))), drawer, credits }
    }
}

/// The camera's two projections for this frame and how far the flat map has taken over.
struct Geo {
    map: Rect,
    globe: GlobeView,
    flat: FlatView,
    /// 0: the globe alone, 1: the flat map alone.
    flatness: f32,
}

impl Geo {
    /// The camera at `cam`, leaned back and turned as `tilt` says over the flat map and the globe
    /// alike, at any height (as far as the map's height lets it lean).
    fn new(cam: Camera, tilt: Tilt, map: Rect) -> Self {
        let f = model::focal_for(map.width().min(map.height()) as f64);
        let centre = (map.center().x as f64, map.center().y as f64);
        let lean = Tilt { pitch: tilt.pitch, heading: model::wrap_pi(tilt.heading) };
        let flat = FlatView::new(cam.lat, cam.lon, cam.alt, f, centre).tilted(lean, map.height() as f64 / 2.0);
        Self {
            map,
            globe: GlobeView::new(cam.lat, cam.lon, cam.alt, f, centre).tilted(Tilt { pitch: flat.pitch, heading: flat.heading }),
            flat,
            flatness: model::smoothstep(model::FLAT_FROM_KM, model::FLAT_FULL_KM, cam.alt) as f32,
        }
    }

    /// What the layers are drawn with: the flat map once it is the larger part of the picture.
    fn proj(&self) -> Proj {
        if self.flatness >= 0.5 {
            Proj::Flat(self.flat)
        } else {
            Proj::Globe(self.globe)
        }
    }

    /// The point under a screen position.
    fn at(&self, p: Pos2) -> Option<(f64, f64)> {
        match self.proj() {
            Proj::Globe(g) => g.unproject(p.x as f64, p.y as f64),
            Proj::Flat(f) => Some(f.unproject(p.x as f64, p.y as f64)),
        }
    }

    /// The map in view as a box of lat/lon, while it is small enough to ask OpenSky about.
    fn bbox(&self, cam: Camera) -> Option<Bbox> {
        let km_per_px = 1.0 / self.proj().px_per_km();
        let half_lat = self.map.height() as f64 / 2.0 * km_per_px / 111.2;
        let half_lon = self.map.width() as f64 / 2.0 * km_per_px / (111.2 * cam.lat.to_radians().cos().max(0.05));
        let small = 2.0 * half_lat <= model::FLIGHTS_MAX_SPAN_DEG && 2.0 * half_lon <= model::FLIGHTS_MAX_SPAN_DEG;
        small.then(|| Bbox::around(cam.lat, cam.lon, half_lat, half_lon))
    }
}

#[derive(Clone, Copy)]
enum Proj {
    Globe(GlobeView),
    Flat(FlatView),
}

impl Proj {
    /// Where a point is on screen and how much of it shows (it fades out at the globe's limb).
    fn at(&self, lat: f64, lon: f64) -> Option<(Pos2, f32)> {
        match self {
            Proj::Globe(g) => {
                let h = g.horizon();
                g.project(lat, lon).filter(|(_, _, z)| *z > h + 0.002).map(|(x, y, z)| (pos2(x as f32, y as f32), model::smoothstep(h, h + 0.08, z) as f32))
            }
            // (Leaned back, a point under or behind the camera is not on the map, and the far
            // ones fall back into the deep.)
            Proj::Flat(f) => {
                let (x, y, depth) = f.project(lat, lon);
                (depth >= model::NEAR).then(|| (pos2(x as f32, y as f32), model::fade(depth)))
            }
        }
    }

    fn px_per_km(&self) -> f64 {
        match self {
            Proj::Globe(g) => g.px_per_km(),
            Proj::Flat(f) => f.px_per_km(),
        }
    }

    /// A true track (degrees clockwise from north) as it points on the screen at (lat, lon):
    /// north is up only on a map that is not turned, near the middle of the globe.
    fn track(&self, (lat, lon): (f64, f64), track: f64) -> f32 {
        let ahead = model::destination((lat, lon), track, 10.0);
        match (self.at(lat, lon), self.at(ahead.0, ahead.1)) {
            (Some((a, _)), Some((b, _))) => (b.x - a.x).atan2(a.y - b.y).to_degrees(),
            _ => track as f32,
        }
    }

    /// A line of points as runs on screen: broken where it goes behind the globe, or where it
    /// leaves the flat map on one side for the other (cut where it passes under the camera).
    fn runs(&self, points: &[(f64, f64)]) -> Vec<Vec<Pos2>> {
        if let Proj::Flat(f) = self {
            let runs = f.runs(points.iter().map(|&(lat, lon)| [model::merc_x(lon), model::merc_y(lat)]));
            return runs.into_iter().map(|run| run.into_iter().map(|[x, y]| pos2(x as f32, y as f32)).collect()).collect();
        }
        let mut runs: Vec<Vec<Pos2>> = Vec::new();
        let mut run: Vec<Pos2> = Vec::new();
        for &(lat, lon) in points {
            match self.at(lat, lon) {
                Some((p, _)) => run.push(p),
                None => runs.push(std::mem::take(&mut run)),
            }
        }
        runs.push(run);
        runs.retain(|r| r.len() >= 2);
        runs
    }
}

/// A line through `points` with `steps` points of the great circle between each two.
fn densify(points: &[(f64, f64)], steps: usize) -> Vec<(f64, f64)> {
    let mut out = Vec::with_capacity(points.len() * steps + 1);
    for pair in points.windows(2) {
        for k in 0..steps {
            out.push(model::great_circle(pair[0], pair[1], k as f64 / steps as f64));
        }
    }
    out.extend(points.last().copied());
    out
}

// ---------------------------------------------------------------------------- the view ----

/// The Earth in the rest of `ui`: the map (the globe or the flat map) with its layers, cards and
/// controls, the drawer of an area query and the credits.
fn view(ui: &mut Ui, st: &mut Earth, rt: &Handle) {
    view_with(ui, st, rt, true);
}

/// `view`; without `fetch` nothing new is asked for (a closed window playing its exit).
fn view_with(ui: &mut Ui, st: &mut Earth, rt: &Handle, fetch: bool) {
    let ctx = ui.ctx().clone();
    let now = ctx.input(|i| i.time);
    let dt = st.last_time.map_or(0.0, |t| (now - t).clamp(0.0, 0.1));
    st.last_time = Some(now);
    st.frame += 1;
    st.absorb(&ctx, now);
    let mut moving = st.step(now, dt);
    let full = ui.available_rect_before_wrap();
    if full.width() < 80.0 || full.height() < 80.0 {
        return;
    }
    let ink = ink();
    // (On the TV the map goes from edge to edge, and what is written keeps off them. On the phone it fills the screen, and
    // whom the pictures are from stands under the layers.)
    let (seat, edge) = (far::seat(), if far::seat() == Seat::Tv { 20.0 } else { 0.0 });
    let credits = ui.painter().layout(credits_line(st), mono(if edge > 0.0 { 8.0 } else { 11.0 }), strip_muted(), full.width() - 2.0 * edge);
    let lay = Layout::new(full, st.area.is_some(), if seat == Seat::Phone { 0.0 } else { credits.size().y + edge * 0.4 });
    ui.allocate_rect(full, Sense::hover());
    let map_resp = ui.interact(lay.map, ui.id().with("earth_map"), Sense::click_and_drag());
    if handle_input(&ctx, st, &Geo::new(st.cam, st.tilt, lay.map), &map_resp, now, dt) {
        moving = true;
    }
    let geo = Geo::new(st.cam, st.tilt, lay.map);

    let painter = ui.painter_at(lay.map);
    painter.rect_filled(lay.map, 0.0, space());
    // The GPU draws the globe (and the flat map's base) once it has; the CPU until then, and for
    // good where the shader would not build. The offscreen HUD never runs the callback.
    let gpu = !gl::failed();
    let cpu = !gl::proven();
    let textures = globe_textures(st, now);
    if geo.flatness < 1.0 {
        stars(&painter, lay.map, mix(ink.rim, crate::holo::theme().hot(), 0.55), &geo.globe);
        if cpu {
            paint_globe(&painter, &geo.globe, &ink, st.look, textures, now);
        }
    }
    if gpu {
        let frame = gpu_frame(st, &geo, &ink, now, rt);
        painter.add(Shape::Callback(gl::callback(lay.map, frame)));
        if geo.flatness < 1.0 && !cpu {
            globe_marks(&painter, &geo.globe, &ink, st.look, now);
        }
    }
    st.ground = geo.flatness > 0.0 && paint_flat(&painter, st, &geo, textures.0, &ink, rt, cpu);
    // Tiles load ahead: a flight's end is asked for on the way, as it will be seen.
    if fetch && matches!(st.queued.or(st.motion), Some(model::Motion::Fly { .. })) {
        let end = Geo::new(st.target(), st.tilt, lay.map);
        if end.flatness > 0.0 {
            let layer = st.imagery_layer();
            prefetch(st, &end.flat, lay.map, layer, (end.flat.zoom() + 0.3).floor().clamp(0.0, layer.max_level() as f64) as u8, rt);
        }
    }
    if fetch && geo.flatness >= 1.0 && !st.demo {
        crate::earth_buildings::schedule(rt, &geo.flat, lay.map, st.overlays.buildings, st.look == Look::Holo);
    }

    let controls = controls_layout(lay.map, geo.flat.heading.abs() > 0.01);
    let search = search_rect(lay.map);
    // (Where the cards stand: beside the PC's keys, between the phone's, and off the TV's edges.)
    let within = match seat {
        Seat::Pc => Rect::from_min_max(lay.map.min + vec2(10.0, 10.0), pos2(controls.area.left() - 6.0, lay.map.bottom() - 10.0)),
        Seat::Phone => Rect::from_min_max(pos2(lay.map.left() + 10.0, search.map_or(lay.map.top(), |r| r.bottom()) + 10.0), pos2(lay.map.right() - 10.0, controls.area.top() - 6.0)),
        Seat::Tv => lay.map.shrink(edge),
    };
    let mut placer = Placer { bounds: lay.map.shrink(4.0), taken: [Some(controls.area), search.map(|r| r.expand(4.0))].into_iter().flatten().collect() };
    let cards = plan_cards(&painter, st, &geo, within, &mut placer, &ink);
    // (A finger covers what it touches and is gone at once: what it touched is told for a while.)
    let touched = egui::Id::new("earth_touched");
    if seat == Seat::Phone && (moving || map_resp.clicked()) {
        ctx.data_mut(|d| d.insert_temp(touched, map_resp.interact_pointer_pos().filter(|_| map_resp.clicked()).map(|at| (at, now))));
    }
    let told = ctx.data(|d| d.get_temp::<Option<(Pos2, f64)>>(touched)).flatten().filter(|(_, since)| now - since < 8.0);
    let mut picker = Picker { pointer: map_resp.hover_pos().or(told.map(|(at, _)| at)), best: None };
    let tour_card = plan_tour_card(&painter, st, &geo, within, &mut placer);
    // The hologram's street names, then the houses once the map is down at street level (what
    // their roofs say keeps off the cards, the keys and the names).
    if st.look == Look::Holo && st.overlays.labels {
        crate::earth_buildings::paint_names(&painter, &geo.flat, lay.map, geo.flatness, &mut placer.taken);
    }
    // (The house a place Sir asked for stands on burns brightest.)
    let chosen = st.marker.as_ref().map(|m| [model::merc_x(m.lon), model::merc_y(m.lat)]);
    let (houses, rising) = crate::earth_buildings::paint(&painter, &geo.flat, lay.map, if st.overlays.buildings { geo.flatness } else { 0.0 }, &placer.taken, chosen);
    st.houses = houses;
    let (pulsing, movers) = paint_layers(&painter, st, &geo, &ink, now, &mut placer, &mut picker);
    cards.paint(&painter, &ink);
    if let Some(card) = tour_card {
        card.paint(&painter, &ink);
    }
    paint_controls(ui, &painter, st, &controls, &ink, rt, geo.flat.heading);
    if let Some(rect) = search {
        search_field(ui, st, rect, rt);
    }
    if seat == Seat::Phone && ctx.data(|d| d.get_temp::<bool>(egui::Id::new(LAYERS))).unwrap_or_default() {
        layers(ui, st, Rect::from_min_max(lay.map.min, pos2(lay.map.right(), controls.area.top() - 4.0)), rt, &ink);
    }
    context_menu(&ctx, st, rt);
    // live layers (C1): a click picks a satellite or a train (or lets go).
    if map_resp.clicked() && !controls.area.contains(map_resp.interact_pointer_pos().unwrap_or_default()) {
        crate::earth_layers::clicked(picker.best.as_ref().and_then(|(_, h)| if let Hover::Live(hit) = h { Some(hit) } else { None }));
    }
    if let (Some((_, hover)), Some(at)) = (picker.best, picker.pointer) {
        callout(&painter, &hover, at, lay.map, &ink);
    }
    if seat == Seat::Pc {
        crate::holo::outline(&painter, &crate::holo::plate(lay.map, [0.0; 4]), ink.border);
    }
    if let Some(rect) = lay.drawer {
        drawer(ui, rect, st, &ink);
    }
    if seat != Seat::Phone {
        ui.painter().galley(lay.credits.min + vec2(edge, 0.0), credits, strip_muted());
    }

    let resting = !moving && now - st.still_since >= model::REST_SECS;
    let outlook = Outlook { lat: st.cam.lat, lon: st.cam.lon, alt: st.cam.alt, bbox: geo.bbox(st.cam), resting };
    if fetch {
        st.schedule(rt, &outlook);
    }
    // Frames only while something moves: 60 a second for the camera and a fade, fewer for the
    // halo's beat and the aircraft, one a second for the clock.
    if moving || rising || st.globe_fade.progress(now) < 1.0 || map_resp.dragged() || (gpu && gl::proven() && gl::busy()) {
        super::next_animation_frame(&ctx);
    } else if st.readings.wind {
        // (The wind's streaks drift at thirty frames a second.)
        ctx.request_repaint_after(Duration::from_millis(33));
    } else if pulsing || (st.overlays.radar && st.overlays.animate) {
        ctx.request_repaint_after(Duration::from_millis(90));
    } else if movers {
        ctx.request_repaint_after(Duration::from_millis(250));
    } else {
        ctx.request_repaint_after(Duration::from_secs(1));
    }
    // (A followed aircraft gets a frame each pixel it moves: a few a second high up, smooth low.)
    if let Some(f) = st.followed.as_ref() {
        let px_per_sec = f.fix.speed_kt * 1.852 / 3600.0 * geo.proj().px_per_km();
        ctx.request_repaint_after(Duration::from_secs_f64((1.0 / px_per_sec.max(0.01)).clamp(1.0 / 60.0, 0.5)));
    }
}

/// The sources of what is shown, the layers that are off left out.
fn credits_line(st: &Earth) -> String {
    let mut parts = vec![match (st.look, st.historic) {
        (Look::Holo, _) => "Imagery: NASA GIBS / EOSDIS",
        (_, Some(_)) => "Imagery: NASA GIBS / EOSDIS (VIIRS)",
        _ => st.imagery.credit(),
    }];
    if st.look == Look::Satellite {
        parts.push("Globe: NASA GIBS / EOSDIS (Blue Marble, Black Marble)");
    }
    if st.overlays.labels {
        parts.push(crate::earth_sources::REFERENCE_CREDIT);
    }
    if st.houses || st.ground {
        parts.push(crate::earth_buildings::CREDIT);
    }
    if st.overlays.terrain {
        parts.push(crate::earth_sources::TERRAIN_CREDIT);
        parts.push(crate::earth_sources::PEAKS_CREDIT);
    }
    if st.overlays.radar {
        parts.push(crate::earth_sources::RADAR_CREDIT);
    }
    if st.overlays.clouds {
        parts.push(crate::earth_sources::IR_CREDIT);
    }
    if st.layers.quakes {
        parts.push("Quakes: USGS");
    }
    if st.layers.storms || st.layers.fires {
        parts.push("Events: NASA EONET");
    }
    if st.layers.iss {
        parts.push("ISS: wheretheiss.at");
    }
    if st.layers.flights {
        parts.push("Flights: OpenSky Network");
    }
    parts.extend(crate::earth_layers::credits()); // live layers (C1)
    parts.push("Weather & places: Open-Meteo, BigDataCloud");
    // (Each credit stays whole on its line: only the dots between them may wrap.)
    parts.iter().map(|p| p.replace(' ', "\u{a0}")).collect::<Vec<_>>().join(" \u{b7} ")
}

/// A drag turns the globe (pans the map) and, let go, the map glides on a little; the wheel
/// zooms where the pointer is, a double click flies closer to the point under it; the keys move
/// it as a map's do. True when the camera moved.
fn handle_input(ctx: &egui::Context, st: &mut Earth, geo: &Geo, resp: &egui::Response, now: f64, dt: f64) -> bool {
    /// The glide's time constant and the speed (points a second) below which it stops.
    const GLIDE_TAU: f64 = 0.32;
    const GLIDE_MIN: f32 = 12.0;
    let mut moved = false;
    crate::room_camera::takes_hold(resp, true, model::ZOOM_STEP.ln() as f32 / 50.0);
    // (Two fingers on Sir's phone: it turns as they twist, and leans as they go up.)
    if let Some((turn, lean)) = crate::touch::turns(resp) {
        let most = geo.flat.max_pitch(geo.map.height() as f64 / 2.0);
        st.tilt = Tilt { pitch: (st.tilt.pitch.min(most) - lean as f64 * 0.006).clamp(0.0, most), heading: st.tilt.heading - turn as f64 };
        (st.tilt_to, st.inertia) = (None, None);
        moved = true;
    }
    // The right button leans the camera back and turns it, over the map and the globe alike
    // (Google Earth's 3D): up leans it further, across turns it.
    if resp.dragged_by(egui::PointerButton::Secondary) {
        let (d, most) = (resp.drag_delta(), geo.flat.max_pitch(geo.map.height() as f64 / 2.0));
        st.tilt = Tilt { pitch: (st.tilt.pitch.min(most) - d.y as f64 * 0.005).clamp(0.0, most), heading: st.tilt.heading + d.x as f64 * 0.006 };
        (st.tilt_to, st.inertia) = (None, None);
        moved = true;
    } else if resp.dragged() {
        let d = resp.drag_delta();
        let before = st.inertia.unwrap_or((0.0, 0.0));
        if d != Vec2::ZERO {
            st.grab();
            pan(st, geo, resp.interact_pointer_pos().unwrap_or(geo.map.center()), d);
            st.still_since = now;
            moved = true;
        }
        // The drag's speed, smoothed over a few frames (a pause on the spot stills it).
        st.inertia = (dt > 0.0).then(|| {
            let v = d / dt as f32;
            (before.0 + (v.x - before.0) * 0.5, before.1 + (v.y - before.1) * 0.5)
        });
    } else if let Some((vx, vy)) = st.inertia {
        let decay = (-dt / GLIDE_TAU).exp() as f32;
        let v = vec2(vx, vy) * decay;
        if v.length() < GLIDE_MIN || st.motion.is_some() {
            st.inertia = None;
        } else {
            pan(st, geo, geo.map.center(), v * dt as f32);
            st.inertia = Some((v.x, v.y));
            st.still_since = now;
            moved = true;
        }
    }
    if resp.hovered() {
        let (scroll, zoom) = ctx.input(|i| (i.raw_scroll_delta.y, i.zoom_delta()));
        let mut factor = 1.0f64;
        if scroll.abs() > 0.0 {
            // A notch of the wheel (~50 points) halves or doubles the altitude.
            factor *= model::ZOOM_STEP.powf(-scroll as f64 / 50.0);
        }
        if (zoom - 1.0).abs() > 1e-4 {
            factor /= zoom as f64;
        }
        if (factor - 1.0).abs() > 1e-6 {
            // Where the pointer is (the middle when it points past the globe).
            st.zoom_at(factor, ctx.input(|i| i.pointer.hover_pos()).and_then(|p| geo.at(p)));
            moved = true;
        }
    }
    if resp.double_clicked() {
        if let Some((lat, lon)) = resp.interact_pointer_pos().and_then(|p| geo.at(p)) {
            let alt = st.target().alt / model::ZOOM_STEP;
            st.fly_to(Camera { lat, lon, alt });
            moved = true;
        }
    }
    // A right-click (a drag tilts) opens the menu at the spot; with Shift it adds the spot to
    // the path measured.
    if resp.secondary_clicked() {
        if let Some((p, at)) = resp.interact_pointer_pos().and_then(|p| Some((p, geo.at(p)?))) {
            if ctx.input(|i| i.modifiers.shift) {
                st.path.push(at);
                st.menu = None;
            } else {
                st.menu = Some(([p.x, p.y], at));
            }
        }
    }
    // The keys, with the Earth's window in front and no text field taking them: the arrows pan
    // (half the view a second), plus and minus zoom, N turns north up, T leans the map into 3D
    // and back, Home shows the whole globe again.
    if !ctx.wants_keyboard_input() {
        use egui::Key;
        // (Esc closes the menu, else clears the path.)
        if ctx.input(|i| i.key_pressed(Key::Escape)) && st.menu.take().is_none() {
            st.path.clear();
        }
        let (dir, zoom, north, lean, whole) = ctx.input(|i| {
            let held = |k: Key| if i.key_down(k) { 1.0f32 } else { 0.0 };
            let zoom = if [Key::Plus, Key::Equals, Key::PageUp].iter().any(|k| i.key_pressed(*k)) {
                1.0 / model::ZOOM_STEP
            } else if [Key::Minus, Key::PageDown].iter().any(|k| i.key_pressed(*k)) {
                model::ZOOM_STEP
            } else {
                1.0
            };
            (vec2(held(Key::ArrowLeft) - held(Key::ArrowRight), held(Key::ArrowUp) - held(Key::ArrowDown)), zoom, i.key_pressed(Key::N), i.key_pressed(Key::T), i.key_pressed(Key::Home))
        });
        if dir != Vec2::ZERO {
            st.grab();
            pan(st, geo, geo.map.center(), dir * geo.map.height() * 0.5 * dt as f32);
            st.still_since = now;
            moved = true;
        }
        if zoom != 1.0 {
            st.zoom_by(zoom);
            moved = true;
        }
        if north {
            st.tilt_to = Some(Tilt { heading: 0.0, ..st.tilt_to.unwrap_or(st.tilt) });
            moved = true;
        }
        if lean {
            st.set_3d(!st.in_3d());
            moved = true;
        }
        if whole {
            st.go_home();
            moved = true;
        }
    }
    moved
}

/// The camera follows a drag by `d` to `at`: the point under the pointer stays under it
/// (exactly on the flat map, leaned back or not; in the middle of the globe).
fn pan(st: &mut Earth, geo: &Geo, at: Pos2, d: Vec2) {
    match geo.proj() {
        Proj::Flat(f) => {
            let (from, to) = (f.under((at.x - d.x) as f64, (at.y - d.y) as f64).0, f.under(at.x as f64, at.y as f64).0);
            let y = model::merc_y(st.cam.lat.clamp(-80.0, 80.0)) + (from[1] - to[1]) / f.world;
            st.cam.lat = model::lat_of_merc_y(y.clamp(0.0, 1.0)).clamp(-80.0, 80.0);
            st.cam.lon = model::wrap_lon(st.cam.lon + (from[0] - to[0]) / f.world * 360.0);
        }
        Proj::Globe(g) => {
            // (Turned with the heading; leaned back, the ground up the screen is foreshortened.)
            let radians_per_px = (g.d - 1.0) / g.f;
            let (sh, ch) = g.heading.sin_cos();
            let (x, y) = (d.x as f64, d.y as f64 / g.pitch.cos().max(0.35));
            let (east, north) = (y * sh - x * ch, x * sh + y * ch);
            st.cam.lat = (st.cam.lat + (north * radians_per_px).to_degrees()).clamp(-85.0, 85.0);
            st.cam.lon = model::wrap_lon(st.cam.lon + (east * radians_per_px).to_degrees() / st.cam.lat.to_radians().cos().max(0.3));
        }
    }
}

// --------------------------------------------------------------------------- the globe ----

/// The globe's texture this frame: (texture, how much of it shows, the one under it while it
/// fades in). The holographic or the satellite imagery, or the procedural globe until it came.
fn globe_textures(st: &mut Earth, now: f64) -> (TextureId, f32, Option<TextureId>) {
    let procedural = st.procedural.as_ref().map(|t| t.id());
    let holo = st.holo.tex.as_ref().map(|t| t.id()).or(procedural);
    let id = match st.look {
        Look::Holo => holo,
        Look::Satellite => st.sat.tex.as_ref().map(|t| t.id()).or(holo),
    }
    .unwrap_or_default();
    let secs = if now - st.look_changed < 0.3 { model::LOOK_FADE_SECS } else { model::ARRIVAL_FADE_SECS };
    let share = st.globe_fade.show(id, now, secs);
    if share >= 1.0 {
        st.retired.clear();
    }
    (id, share, st.globe_fade.previous.filter(|_| share < 1.0))
}

fn paint_globe(p: &Painter, g: &GlobeView, ink: &Ink, look: Look, (id, share, under): (TextureId, f32, Option<TextureId>), now: f64) {
    let (x, y) = g.centre();
    let (centre, limb) = (pos2(x as f32, y as f32), outline(g));
    // (The bands are as wide as on the globe seen straight down, whose outline is this round.)
    let r = (g.f / (g.d * g.d - 1.0).max(1e-9).sqrt()) as f32;
    // The atmosphere outside the limb.
    rim(p, centre, &limb, [0.0, r * 0.22 + 14.0], [light(ink.rim, 0.16), light(ink.rim, 0.0)]);
    rim(p, centre, &limb, [0.0, r * 0.07 + 6.0], [light(ink.rim, 0.5), light(ink.rim, 0.0)]);
    let shade = |z: f32, a: f32| {
        let lit = match look {
            Look::Holo => 0.6 + 0.4 * z.max(0.0).powf(0.6),
            Look::Satellite => 0.74 + 0.26 * z.max(0.0).powf(0.5),
        };
        let v = (lit * a * 255.0).round() as u8;
        Color32::from_rgba_premultiplied(v, v, v, (a * 255.0).round() as u8)
    };
    if let Some(under) = under {
        p.add(Shape::mesh(globe_mesh(g, under, |z| shade(z, 1.0))));
    }
    p.add(Shape::mesh(globe_mesh(g, id, |z| shade(z, share))));
    // The fresnel rim inside the limb, the graticule, the aurora, the limb itself.
    rim(p, centre, &limb, [-r * 0.2, 0.0], [light(ink.rim, 0.0), light(ink.rim, 0.42)]);
    graticule(p, g, ink.rim.gamma_multiply(0.16));
    aurora(p, g, ink.aurora, now);
    limb.stroke(p, stroke(1.2, ink.rim.gamma_multiply(0.85)));
}

/// What the GPU globe has no shader for: the hologram's graticule and outline, the aurora.
fn globe_marks(p: &Painter, g: &GlobeView, ink: &Ink, look: Look, now: f64) {
    if look == Look::Holo {
        graticule(p, g, ink.rim.gamma_multiply(0.16));
        outline(g).stroke(p, stroke(1.0, ink.rim.gamma_multiply(0.7)));
    }
    aurora(p, g, ink.aurora, now);
}

/// The globe's outline on screen (`GlobeView::limb`): a closed line, or open where it passes
/// behind the camera.
struct Outline {
    points: Vec<Pos2>,
    closed: bool,
}

fn outline(g: &GlobeView) -> Outline {
    let (points, closed) = g.limb(SEGMENTS);
    Outline { points: points.into_iter().map(|(x, y)| pos2(x as f32, y as f32)).collect(), closed }
}

impl Outline {
    fn stroke(self, p: &Painter, line: Stroke) {
        p.add(if self.closed { Shape::closed_line(self.points, line) } else { Shape::line(self.points, line) });
    }
}

fn rgb(c: Color32) -> [f32; 3] {
    [c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0]
}

/// The level of Web Mercator tiles whose pixels are the screen's in the middle of the view.
fn tile_zoom(geo: &Geo) -> f64 {
    (2.0 * std::f64::consts::PI * model::R_KM * geo.proj().px_per_km() / 256.0).max(1.0).log2()
}

/// The GPU globe's frame: the camera, the sun, the look, the textures and the clipmaps (whose
/// tiles are asked for here).
fn gpu_frame(st: &mut Earth, geo: &Geo, ink: &Ink, now: f64, rt: &Handle) -> gl::Frame {
    let g = &geo.globe;
    let photo = st.look == Look::Satellite;
    let (sun_lat, sun_lon) = crate::earth_sources::subsolar_point(chrono::Utc::now());
    let p = model::holo_palette(model::theme_hue());
    let c = |v: [u8; 3]| [v[0] as f32 / 255.0, v[1] as f32 / 255.0, v[2] as f32 / 255.0];
    let day = match (photo, st.historic) {
        (false, _) if gl::ready(gl::Slot::Relief) => gl::Slot::Relief,
        (true, Some(_)) if gl::ready(gl::Slot::Historic) => gl::Slot::Historic,
        _ => gl::Slot::Day,
    };
    // The clipmaps: the imagery once the base texture is magnified, the overlays at any height;
    // none on the flat map (its own tiles cover it) or before the GPU has drawn.
    let z = tile_zoom(geo);
    let base_z = if gl::caps().is_some_and(|c| c.dxt1 && c.max_side >= 8192) { 5.0 } else { 4.0 };
    let clips = if gl::proven() && geo.flatness < 1.0 {
        let detail = (z > base_z - 0.7).then(|| ((z + 0.5).floor().clamp(3.0, 12.0) as u8, model::smoothstep(base_z - 0.7, base_z, z) as f32));
        let overlay = Some(z.round().clamp(3.0, 7.0) as u8);
        st.update_clips(rt, (st.cam.lat, st.cam.lon), detail, overlay, now)
    } else {
        [gl::ClipUse::default(), gl::ClipUse::default()]
    };
    let live = photo && st.historic.is_none();
    gl::Frame {
        centre: [g.cx as f32, g.cy as f32],
        f: g.f as f32,
        d: g.d as f32,
        basis: gl::view_basis(g.lat0, g.lon0),
        flatness: geo.flatness,
        flat: [model::merc_x(geo.flat.lon0) as f32, model::merc_y(geo.flat.lat0) as f32, geo.flat.world as f32],
        tilt: [geo.flat.pitch as f32, geo.flat.heading as f32],
        sun: gl::world_unit(sun_lat, sun_lon),
        holo: if photo { 0.0 } else { 1.0 },
        night: if live { 1.0 } else { 0.0 },
        borders: if photo { 0.0 } else { 1.0 },
        glint: if live { 1.0 } else { 0.0 },
        rim: rgb(ink.rim),
        palette: [c(p.ocean_deep), c(p.ocean_shallow), c(p.land_dark), c(p.land), c(p.dot), c(p.coast), c(p.border)],
        day,
        detail: clips[0],
        overlay: clips[1],
        time: (now % 10_000.0) as f32,
    }
}

/// The visible cap of the globe as a polar grid around the point under the eye: the outermost
/// ring is the limb. Each vertex samples the equirectangular texture at its own lat/lon; leaned
/// back, the triangles under and behind the camera are left out.
fn globe_mesh(g: &GlobeView, texture: TextureId, tint: impl Fn(f32) -> Color32) -> Mesh {
    let mut mesh = Mesh::with_texture(texture);
    let mut ahead = Vec::with_capacity(1 + RINGS * SEGMENTS);
    let [axis, a, b] = g.around_eye();
    let theta_max = g.horizon().clamp(-1.0, 1.0).acos();
    let mut push = |mesh: &mut Mesh, v: [f64; 3]| {
        let (lat, lon) = g.from_view(v);
        let (x, y) = g.screen(v);
        let uv = pos2(((lon + 180.0) / 360.0) as f32, ((90.0 - lat) / 180.0) as f32);
        mesh.vertices.push(Vertex { pos: pos2(x as f32, y as f32), uv, color: tint(g.facing(v) as f32) });
        ahead.push(g.ahead(v));
    };
    push(&mut mesh, axis);
    for i in 1..=RINGS {
        let theta = theta_max * i as f64 / RINGS as f64;
        let (s, c) = theta.sin_cos();
        for j in 0..SEGMENTS {
            let (sp, cp) = (std::f64::consts::TAU * j as f64 / SEGMENTS as f64).sin_cos();
            push(&mut mesh, [0, 1, 2].map(|k| axis[k] * c + (a[k] * cp + b[k] * sp) * s));
        }
    }
    let at = |i: usize, j: usize| (1 + (i - 1) * SEGMENTS + j % SEGMENTS) as u32;
    let add = |mesh: &mut Mesh, ids: [u32; 3]| {
        if ids.iter().all(|k| ahead[*k as usize]) {
            triangle(mesh, ids);
        }
    };
    for j in 0..SEGMENTS {
        add(&mut mesh, [0, at(1, j), at(1, j + 1)]);
    }
    for i in 1..RINGS {
        for j in 0..SEGMENTS {
            let (a, b, c, d) = (at(i, j), at(i, j + 1), at(i + 1, j), at(i + 1, j + 1));
            add(&mut mesh, [a, c, b]);
            add(&mut mesh, [b, c, d]);
        }
    }
    mesh
}

/// A triangle of the globe. One across the date line gets copies of its western vertices a
/// texture-width on (the texture repeats), or it would smear the whole map backwards.
fn triangle(mesh: &mut Mesh, ids: [u32; 3]) {
    let u = ids.map(|k| mesh.vertices[k as usize].uv.x);
    if u[0].max(u[1]).max(u[2]) - u[0].min(u[1]).min(u[2]) <= 0.5 {
        mesh.add_triangle(ids[0], ids[1], ids[2]);
        return;
    }
    let ids = ids.map(|k| {
        let v = mesh.vertices[k as usize];
        if v.uv.x < 0.5 {
            mesh.vertices.push(Vertex { uv: pos2(v.uv.x + 1.0, v.uv.y), ..v });
            (mesh.vertices.len() - 1) as u32
        } else {
            k
        }
    });
    mesh.add_triangle(ids[0], ids[1], ids[2]);
}

/// A band along the globe's outline between two edges, px out from it (away from the Earth's
/// centre `c` on screen; inwards below 0); its colour runs from the inner edge to the outer.
fn rim(p: &Painter, c: Pos2, limb: &Outline, edges: [f32; 2], colours: [Color32; 2]) {
    let mut mesh = Mesh::default();
    let wrap = limb.points.first().filter(|_| limb.closed);
    for q in limb.points.iter().chain(wrap) {
        let out = (*q - c).normalized();
        for (px, colour) in edges.into_iter().zip(colours) {
            mesh.colored_vertex(*q + out * px, colour);
        }
    }
    for k in 0..(mesh.vertices.len() as u32 / 2).saturating_sub(1) {
        let b = 2 * k;
        mesh.add_triangle(b, b + 1, b + 2);
        mesh.add_triangle(b + 1, b + 3, b + 2);
    }
    p.add(Shape::mesh(mesh));
}

/// Parallels and meridians every 15 degrees.
fn graticule(p: &Painter, g: &GlobeView, colour: Color32) {
    let proj = Proj::Globe(*g);
    let line = stroke(1.0, colour);
    for lat in (-75..=75).step_by(15) {
        let points: Vec<(f64, f64)> = (0..=120).map(|k| (lat as f64, -180.0 + 3.0 * k as f64)).collect();
        for run in proj.runs(&points) {
            p.add(Shape::line(run, line));
        }
    }
    for lon in (-180..180).step_by(15) {
        let points: Vec<(f64, f64)> = (0..=60).map(|k| (-90.0 + 3.0 * k as f64, lon as f64)).collect();
        for run in proj.runs(&points) {
            p.add(Shape::line(run, line));
        }
    }
}

/// The northern lights: a soft band around the geomagnetic pole, brighter in slow waves.
fn aurora(p: &Painter, g: &GlobeView, colour: Color32, now: f64) {
    const STEPS: usize = 96;
    const COLAT: [f64; 5] = [13.0, 16.0, 18.0, 20.0, 24.0];
    const ALPHA: [f32; 5] = [0.0, 0.26, 0.4, 0.22, 0.0];
    let h = g.horizon();
    let mut mesh = Mesh::default();
    let mut shown = Vec::with_capacity((STEPS + 1) * COLAT.len());
    for k in 0..=STEPS {
        let bearing = 360.0 * k as f64 / STEPS as f64;
        let wave = 0.55 + 0.45 * (0.5 + 0.5 * (bearing.to_radians() * 3.0 + now * 0.4).sin()) as f32;
        for (i, colat) in COLAT.iter().enumerate() {
            let (lat, lon) = model::destination(MAGNETIC_POLE, bearing, colat * 111.195);
            let seen = g.project(lat, lon);
            let (x, y, z) = seen.unwrap_or((0.0, 0.0, h));
            let fade = model::smoothstep(h, h + 0.12, z) as f32;
            mesh.colored_vertex(pos2(x as f32, y as f32), light(colour, ALPHA[i] * wave * fade));
            shown.push(seen.is_some());
        }
    }
    let n = COLAT.len() as u32;
    for k in 0..STEPS as u32 {
        for i in 0..n - 1 {
            let (a, b, c, d) = (k * n + i, k * n + i + 1, (k + 1) * n + i, (k + 1) * n + i + 1);
            for tri in [[a, b, c], [b, d, c]] {
                if tri.iter().all(|v| shown[*v as usize]) {
                    mesh.add_triangle(tri[0], tri[1], tri[2]);
                }
            }
        }
    }
    p.add(Shape::mesh(mesh));
}

/// A fixed starfield (the same stars every frame) around the globe.
fn stars(p: &Painter, map: Rect, colour: Color32, g: &GlobeView) {
    let mut seed: u32 = 0x9E37_79B9;
    let mut next = move || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as f32 / 16_777_216.0
    };
    let count = ((map.width() * map.height()) / 3_500.0).clamp(40.0, 260.0) as usize;
    for _ in 0..count {
        let at = pos2(map.left() + next() * map.width(), map.top() + next() * map.height());
        let (size, bright) = (next(), next());
        // (None in front of the globe: where the line of sight passes within a hair of it.)
        if g.miss(at.x as f64, at.y as f64) < 1.01 {
            continue;
        }
        p.circle_filled(at, 0.45 + size * size * 1.1, colour.gamma_multiply(0.15 + 0.55 * bright * bright));
    }
}

// ------------------------------------------------------------------------ the flat map ----

/// The flat map: the globe's texture in Web Mercator (drawn by the GPU's pass when it runs, as a
/// mesh by `cpu`) under the tiles: the imagery, the terrain's shading, the clouds and the radar,
/// then the labels and borders, all at `geo.flatness`.
#[allow(clippy::too_many_arguments)]
/// The flat map; whether the hologram's ground (its streets and water) is on it.
fn paint_flat(p: &Painter, st: &mut Earth, geo: &Geo, base: TextureId, ink: &Ink, rt: &Handle, cpu: bool) -> bool {
    let (map, flat) = (geo.map, &geo.flat);
    let tint = Color32::WHITE.gamma_multiply(geo.flatness);
    if cpu {
        const COLS: u32 = 24;
        const ROWS: u32 = 18;
        let mut mesh = Mesh::with_texture(base);
        for r in 0..=ROWS {
            for c in 0..=COLS {
                let at = pos2(map.left() + map.width() * c as f32 / COLS as f32, map.top() + map.height() * r as f32 / ROWS as f32);
                let (lat, lon) = flat.unproject(at.x as f64, at.y as f64);
                let color = tint.gamma_multiply(model::fade(flat.under(at.x as f64, at.y as f64).1));
                mesh.vertices.push(Vertex { pos: at, uv: pos2(((lon + 180.0) / 360.0) as f32, ((90.0 - lat) / 180.0) as f32), color });
            }
        }
        for r in 0..ROWS {
            for c in 0..COLS {
                let i = r * (COLS + 1) + c;
                mesh.add_triangle(i, i + 1, i + COLS + 1);
                mesh.add_triangle(i + 1, i + COLS + 2, i + COLS + 1);
            }
        }
        p.add(Shape::mesh(mesh));
    }
    let zoom = flat.zoom();
    let level = |layer: TileLayer, bias: f64| (zoom + bias).floor().clamp(0.0, layer.max_level() as f64) as u8;
    let imagery = st.imagery_layer();
    tiles(p, st, flat, map, imagery, level(imagery, 0.3), tint, rt);
    if let Some(terrain) = st.terrain_layer() {
        tiles(p, st, flat, map, terrain, level(terrain, 0.3), tint, rt);
    }
    // The hologram up close: its imagery ends at level 8, and from a town down the land was one
    // flat field of its colour (olive, in the window of 2026-11-19). It sinks into the glass
    // there; the grid, the streets, the names and the houses carry the picture.
    let ground = st.look == Look::Holo && {
        p.rect_filled(map, 0.0, scrim(0.86 * model::smoothstep(8.0, 11.0, zoom) as f32 * geo.flatness));
        crate::earth_buildings::paint_ground(p, flat, map, geo.flatness)
    };
    // The hologram's grid (a satellite photo stays clean once it is there).
    if st.look == Look::Holo || (cpu && st.sat.tex.is_none()) {
        flat_graticule(p, flat, map, ink.rim.gamma_multiply(0.18 * geo.flatness));
    }
    let now = p.ctx().input(|i| i.time);
    for layer in st.overlay_layers(now) {
        match layer {
            TileLayer::Radar(_) => tiles(p, st, flat, map, layer, level(layer, 0.0), Color32::WHITE.gamma_multiply(0.85 * geo.flatness), rt),
            _ => tiles(p, st, flat, map, layer, level(layer, 0.5), tint, rt),
        }
    }
    ground
}

/// Parallels and meridians over the flat map (straight lines in Web Mercator), every 30 degrees
/// down to every quarter of one: as many as stay ~70 px apart in the middle. Leaned back, each
/// dims into the deep with the ground under it.
fn flat_graticule(p: &Painter, flat: &FlatView, map: Rect, colour: Color32) {
    let px_per_deg = flat.world / 360.0;
    if !px_per_deg.is_finite() || px_per_deg <= 0.0 {
        return;
    }
    let step = [0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 15.0, 30.0].into_iter().find(|s| s * px_per_deg >= 70.0).unwrap_or(30.0);
    // (The ground in view: the box round what lies under the map's corners.)
    let corners = [map.left_top(), map.right_top(), map.right_bottom(), map.left_bottom()].map(|c| flat.unproject(c.x as f64, c.y as f64));
    let (south, north) = corners.iter().fold((85.0f64, -85.0f64), |(s, n), c| (s.min(c.0), n.max(c.0)));
    let (west, east) = corners.iter().fold((f64::MAX, f64::MIN), |(w, e), c| (w.min(c.1), e.max(c.1)));
    let line = |a: (f64, f64), b: (f64, f64)| {
        let ends = [a, b].map(|(lat, lon)| [model::merc_x(lon), model::merc_y(lat)]);
        for run in flat.runs(ends) {
            let (a, b) = (pos2(run[0][0] as f32, run[0][1] as f32), pos2(run[1][0] as f32, run[1][1] as f32));
            // (In pieces, each as bright as the ground under its middle.)
            const PIECES: usize = 8;
            for k in 0..PIECES {
                let (from, to) = (a.lerp(b, k as f32 / PIECES as f32), a.lerp(b, (k + 1) as f32 / PIECES as f32));
                let mid = from.lerp(to, 0.5);
                p.line_segment([from, to], stroke(1.0, colour.gamma_multiply(model::fade(flat.under(mid.x as f64, mid.y as f64).1))));
            }
        }
    };
    for k in (west / step).ceil() as i64..=(east / step).floor() as i64 {
        line((south.max(-85.0), k as f64 * step), (north.min(85.0), k as f64 * step));
    }
    for k in (south.max(-85.0) / step).ceil() as i64..=(north.min(85.0) / step).floor() as i64 {
        line((k as f64 * step, west), (k as f64 * step, east));
    }
}

/// One tile layer over the map; a tile not here yet is asked for, and the nearest ancestor that
/// is here stands in for it.
#[allow(clippy::too_many_arguments)]
fn tiles(p: &Painter, st: &mut Earth, flat: &FlatView, map: Rect, layer: TileLayer, z: u8, tint: Color32, rt: &Handle) {
    let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    let ctx = p.ctx().clone();
    let mut missing = false;
    for (z, x, y) in tiles_over(flat, map, z) {
        let key = TileKey { layer, z, x: x.rem_euclid(1i64 << z) as u32, y: y as u32 };
        if let Some(texture) = st.tile(&ctx, key) {
            tile_picture(p, flat, (z, x, y), texture, whole, tint);
            continue;
        }
        missing = true;
        st.request_tile(key, rt);
        // An ancestor stands in (up to six levels: street level shows the town's tile blurred
        // rather than the globe's texture).
        let (mut k, mut uv) = (key, whole);
        for _ in 0..6 {
            let Some(parent) = k.parent() else { break };
            let (qx, qy) = ((k.x % 2) as f32, (k.y % 2) as f32);
            uv = Rect::from_min_size(pos2((qx + uv.min.x) / 2.0, (qy + uv.min.y) / 2.0), uv.size() / 2.0);
            k = parent;
            if let Some(texture) = st.tile(&ctx, k) {
                tile_picture(p, flat, (z, x, y), texture, uv, tint);
                break;
            }
        }
    }
    // Tiles load ahead: once the view's own are in, a ring round it (straight down; the radar's
    // frames come and go too soon for it).
    if !missing && flat.pitch <= 0.0 && !matches!(layer, TileLayer::Radar(_)) {
        prefetch(st, flat, map.expand(256.0), layer, z, rt);
    }
}

/// The tiles of `layer` over `area` asked for ahead of need, behind the view's own.
fn prefetch(st: &mut Earth, flat: &FlatView, area: Rect, layer: TileLayer, z: u8, rt: &Handle) {
    for (z, x, y) in tiles_over(flat, area, z) {
        st.prefetch_tile(TileKey { layer, z, x: x.rem_euclid(1i64 << z) as u32, y: y as u32 }, rt);
    }
}

/// The tiles to draw over `map`, up to level `z` (level, x, y). Leaned back, a tile is split
/// while it stands larger on the screen than half again its 256 pixels: the far ground takes
/// coarser ones (a bounded number, nearest first).
fn tiles_over(flat: &FlatView, map: Rect, z: u8) -> Vec<(u8, i64, i64)> {
    let rect = [map.left() as f64, map.top() as f64, map.right() as f64, map.bottom() as f64];
    if flat.pitch <= 0.0 {
        return flat.tiles(rect, z).into_iter().map(|(x, y)| (z, x, y)).collect();
    }
    let top = z.saturating_sub(4);
    let mut todo: Vec<(u8, i64, i64)> = flat.tiles(rect, top).into_iter().rev().map(|(x, y)| (top, x, y)).collect();
    let mut out = Vec::new();
    while let Some((l, x, y)) = todo.pop() {
        let corners = tile_corners(flat, (l, x, y));
        if !Rect::from_points(&corners).intersects(map) {
            continue;
        }
        let side = (0..4).map(|i| corners[i].distance(corners[(i + 1) % 4])).fold(0.0, f32::max);
        if l < z && side > 384.0 {
            todo.extend([(1, 1), (0, 1), (1, 0), (0, 0)].map(|(i, j)| (l + 1, 2 * x + i, 2 * y + j)));
        } else {
            out.push((l, x, y));
        }
    }
    out
}

/// A tile's corners on the screen, clockwise from the north-west.
fn tile_corners(flat: &FlatView, (z, x, y): (u8, i64, i64)) -> [Pos2; 4] {
    let (o, size) = flat.tile_ground(z, x, y);
    [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)].map(|(i, j)| {
        let ([sx, sy], _) = flat.lift([o[0] + i * size, o[1] + j * size], 0.0);
        pos2(sx as f32, sy as f32)
    })
}

/// A tile's picture (the part `uv` of `texture`) on the ground: one square straight down, a grid
/// of them leaned back (in perspective, the far part dimmed into the deep).
fn tile_picture(p: &Painter, flat: &FlatView, (z, x, y): (u8, i64, i64), texture: TextureId, uv: Rect, tint: Color32) {
    let (o, size) = flat.tile_ground(z, x, y);
    let cells: u32 = if flat.pitch > 0.0 { 8 } else { 1 };
    let mut mesh = Mesh::with_texture(texture);
    for r in 0..=cells {
        for c in 0..=cells {
            let t = vec2(c as f32, r as f32) / cells as f32;
            let ([sx, sy], depth) = flat.lift([o[0] + t.x as f64 * size, o[1] + t.y as f64 * size], 0.0);
            mesh.vertices.push(Vertex { pos: pos2(sx as f32, sy as f32), uv: uv.lerp_inside(t), color: tint.gamma_multiply(model::fade(depth)) });
        }
    }
    for r in 0..cells {
        for c in 0..cells {
            let k = r * (cells + 1) + c;
            mesh.add_triangle(k, k + 1, k + cells + 1);
            mesh.add_triangle(k + 1, k + cells + 2, k + cells + 1);
        }
    }
    p.add(Shape::mesh(mesh));
}

// -------------------------------------------------------------------------- the layers ----

/// What the pointer is over.
#[derive(Clone)]
enum Hover {
    Quake(Quake),
    Event(GeoEvent),
    Plane(Flight),
    Iss(Iss),
    // live layers (C1)
    Live(crate::earth_layers::Hit),
}

/// The thing nearest the pointer among those drawn.
struct Picker {
    pointer: Option<Pos2>,
    best: Option<(f32, Hover)>,
}

impl Picker {
    fn consider(&mut self, at: Pos2, r: f32, what: impl FnOnce() -> Hover) {
        let Some(pointer) = self.pointer else { return };
        let d = (pointer - at).length();
        let near = if far::far() { 14.0 } else { 3.0 };
        if d <= r.max(6.0) + near && self.best.as_ref().is_none_or(|(best, _)| d < *best) {
            self.best = Some((d, what()));
        }
    }
}

/// Room on the map: the cards and labels placed so far.
struct Placer {
    bounds: Rect,
    taken: Vec<Rect>,
}

impl Placer {
    fn fits(&self, r: Rect) -> bool {
        self.bounds.contains_rect(r) && !self.taken.iter().any(|t| t.intersects(r))
    }

    fn take(&mut self, r: Rect) -> bool {
        let fits = self.fits(r);
        if fits {
            self.taken.push(r);
        }
        fits
    }

    /// A label beside a glyph: right of it, left, above or below, wherever it fits first.
    fn label(&mut self, p: &Painter, text: &Label) {
        let galley = p.layout_no_wrap(text.text.clone(), text.font.clone(), text.colour);
        let (at, gap, s) = (text.at, text.gap, galley.size());
        let spots = [pos2(at.x + gap, at.y - s.y / 2.0), pos2(at.x - gap - s.x, at.y - s.y / 2.0), pos2(at.x - s.x / 2.0, at.y - gap - s.y), pos2(at.x - s.x / 2.0, at.y + gap)];
        for spot in spots {
            let r = Rect::from_min_size(spot, s).expand(1.5);
            if self.take(r) {
                p.rect_filled(r, 0.0, scrim(0.59));
                p.galley(spot, galley, text.colour);
                return;
            }
        }
    }
}

/// A label the layers ask for; the lowest rank is placed first.
struct Label {
    at: Pos2,
    gap: f32,
    text: String,
    font: FontId,
    colour: Color32,
    rank: f32,
}

/// The ISS now: from its last two fixes along their great circle, or its last fix.
fn iss_now(st: &Earth) -> Option<Iss> {
    let last = *st.iss.items.last()?;
    if let [a, b] = st.iss.items.as_slice() {
        let span = (b.at - a.at) as f64;
        if span > 0.5 && span < 120.0 {
            let now = chrono::Utc::now().timestamp_millis() as f64 / 1000.0;
            let t = ((now - a.at as f64) / span).clamp(0.0, 1.0 + 30.0 / span);
            let (lat, lon) = model::great_circle((a.lat, a.lon), (b.lat, b.lon), t);
            return Some(Iss { lat, lon, ..last });
        }
    }
    Some(last)
}

/// The layers on the map; (a halo beats, something moves on its own).
fn paint_layers(p: &Painter, st: &Earth, geo: &Geo, ink: &Ink, now: f64, placer: &mut Placer, picker: &mut Picker) -> (bool, bool) {
    let proj = geo.proj();
    let map = geo.map;
    let inside = |at: Pos2, r: f32| map.expand(r).contains(at);
    super::media_view::paint_earth_cameras(p, map, &|lat, lon| proj.at(lat, lon)); // cameras (C2)
    let (mut pulsing, mut movers) = (false, false);
    let mut labels: Vec<Label> = Vec::new();
    // What no label may cover: the earthquakes, storms, fires, the ISS and the marker.
    let mut glyphs: Vec<Rect> = Vec::new();
    // readings (earth_weather.rs): the wind, the temperatures and the world clocks, under the rest.
    let view = crate::earth_layers::MapView { map, alt_km: st.cam.alt, centre: (st.cam.lat, st.cam.lon), px_per_km: proj.px_per_km(), at: &|lat, lon| proj.at(lat, lon), runs: &|pts| proj.runs(pts), pointer: picker.pointer, rim: ink.rim, accent: ink.accent, iss_layer: st.layers.iss };
    // (A forecast's card takes its spot first, so the figures keep clear of it; it is drawn last.)
    let card = crate::earth_weather::card_spot(st, map, view.at, &mut |r| placer.take(r));
    let readings = crate::earth_weather::paint(p, st, &view, now, &placer.taken);
    // The area of a query: its circle (filled while all of it shows).
    if let Some(area) = &st.area {
        let points = model::circle_points((area.lat, area.lon), area.radius_km, 120);
        let runs = proj.runs(&points);
        if let [whole] = runs.as_slice() {
            if whole.len() == points.len() {
                p.add(Shape::convex_polygon(whole.clone(), ink.accent.gamma_multiply(0.07), Stroke::NONE));
            }
        }
        for run in runs {
            p.add(Shape::line(run, stroke(1.3, ink.accent)));
        }
    }
    // The ISS's footprint and ground track.
    let iss = if st.layers.iss { iss_now(st) } else { None };
    if let Some(iss) = iss {
        let footprint = model::circle_points((iss.lat, iss.lon), model::footprint_radius_km(iss.alt_km), 96);
        for run in proj.runs(&footprint) {
            p.extend(crate::earth_layers::dashed_on(map, &run, stroke(1.0, ink.rim.gamma_multiply(0.75)), 5.0, 4.0));
        }
        for run in proj.runs(&densify(&st.track.items, 10)) {
            p.add(Shape::line(run, stroke(1.3, white_ink().gamma_multiply(0.55))));
        }
    }
    if st.layers.fires {
        for e in st.events.items.iter().filter(|e| e.kind == EventKind::Fire) {
            let Some((at, vis)) = proj.at(e.lat, e.lon).filter(|(at, _)| inside(*at, 10.0)) else { continue };
            flame(p, at, 11.0, fire().gamma_multiply(vis), Some(fire_core().gamma_multiply(vis)));
            glyphs.push(Rect::from_center_size(at, vec2(8.0, 11.0)));
            picker.consider(at, 6.0, || Hover::Event(e.clone()));
        }
    }
    if st.layers.storms {
        for e in st.events.items.iter().filter(|e| e.kind == EventKind::Storm) {
            let Some((at, vis)) = proj.at(e.lat, e.lon).filter(|(at, _)| inside(*at, 12.0)) else { continue };
            spiral(p, at, 9.0, storm().gamma_multiply(vis));
            glyphs.push(Rect::from_center_size(at, Vec2::splat(18.0)));
            labels.push(Label { at, gap: 12.0, text: e.label.clone(), font: mono(11.0), colour: storm_text().gamma_multiply(vis), rank: 1.0 });
            picker.consider(at, 9.0, || Hover::Event(e.clone()));
        }
    }
    if st.layers.quakes {
        let mut list: Vec<&Quake> = st.quakes.items.iter().collect();
        let found = st.area.as_ref().and_then(|a| a.results.as_ref());
        for q in found.into_iter().flatten() {
            if q.id.is_empty() || !list.iter().any(|k| k.id == q.id) {
                list.push(q);
            }
        }
        // The halo: the strongest of the area's quakes when a query found some, of all otherwise.
        let strongest: Option<Quake> = match found.filter(|f| !f.is_empty()) {
            Some(area) => area.iter().max_by(|a, b| a.mag.total_cmp(&b.mag)).cloned(),
            None => list.iter().copied().max_by(|a, b| a.mag.total_cmp(&b.mag)).cloned(),
        };
        list.sort_by(|a, b| a.mag.total_cmp(&b.mag));
        for q in list {
            let r = quake_radius(q.mag);
            let Some((at, vis)) = proj.at(q.lat, q.lon).filter(|(at, _)| inside(*at, r * 2.0)) else { continue };
            let c = quake_colour(q.mag);
            p.circle_filled(at, r * 2.3, c.gamma_multiply(0.10 * vis));
            p.circle_filled(at, r * 1.55, c.gamma_multiply(0.22 * vis));
            p.circle_filled(at, r, c.gamma_multiply(vis));
            p.circle_filled(at, r * 0.42, mix(c, crate::holo::theme().hot(), 0.65).gamma_multiply(vis));
            glyphs.push(Rect::from_center_size(at, Vec2::splat(2.0 * r)));
            if strongest.as_ref() == Some(q) {
                for k in 0..2 {
                    let phase = ((now / PULSE_SECS) + k as f64 * 0.5).fract() as f32;
                    p.circle_stroke(at, r * (1.2 + 2.6 * phase), stroke(1.4, crate::holo::theme().alert().gamma_multiply((1.0 - phase) * 0.9 * vis)));
                }
                pulsing = true;
            }
            labels.push(Label { at, gap: r + 4.0, text: format!("{:.1}", q.mag), font: mono(11.0), colour: white_ink().gamma_multiply(0.92 * vis), rank: 10.0 - q.mag as f32 });
            picker.consider(at, r, || Hover::Quake(q.clone()));
        }
    }
    if st.layers.flights && st.cam.alt <= model::FLIGHTS_MAX_ALT_KM * 1.15 {
        let now_s = chrono::Utc::now().timestamp_millis() as f64 / 1000.0;
        for f in &st.flights.items {
            let (lat, lon) = f.reckoned(now_s - f.at as f64);
            let Some((at, vis)) = proj.at(lat, lon).filter(|(at, _)| inside(*at, 8.0)) else { continue };
            plane(p, at, 6.5, proj.track((lat, lon), f.track), white_ink().gamma_multiply(vis));
            picker.consider(at, 7.0, || Hover::Plane(f.clone()));
        }
        movers |= !st.flights.items.is_empty();
    }
    // live layers (C1): satellites, trains, traffic (earth_layers.rs paints, the Earth places).
    {
        let view = crate::earth_layers::MapView { iss_layer: iss.is_some(), ..view };
        for live in [readings, crate::earth_layers::paint(p, &view)] {
            glyphs.extend(live.glyphs);
            labels.extend(live.labels.into_iter().map(|l| Label { at: l.at, gap: l.gap, text: l.text, font: mono(11.0), colour: l.colour, rank: l.rank }));
            if let Some((at, r, hit)) = live.hover {
                picker.consider(at, r, || Hover::Live(hit));
            }
            movers |= live.moving;
        }
    }
    if let Some(iss) = iss {
        if let Some((at, vis)) = proj.at(iss.lat, iss.lon).filter(|(at, _)| inside(*at, 12.0)) {
            p.circle_filled(at, 11.0, light(ink.rim, 0.3 * vis));
            iss_glyph(p, at, 7.0, white_ink().gamma_multiply(vis));
            glyphs.push(Rect::from_center_size(at, vec2(14.0, 8.0)));
            labels.push(Label { at, gap: 12.0, text: "ISS".into(), font: mono(11.0), colour: white_ink().gamma_multiply(vis), rank: 0.5 });
            picker.consider(at, 9.0, || Hover::Iss(iss));
        }
        movers = true;
    }
    // The followed aircraft: the way it came in the accent, the way to its airport dashed.
    if let Some(f) = &st.followed {
        let mut came = f.trail.clone();
        came.push(f.now());
        for run in proj.runs(&came) {
            p.add(Shape::line(run, stroke(1.3, ink.accent)));
        }
        if let Some(to) = f.to {
            let ahead: Vec<(f64, f64)> = (0..=64).map(|k| model::great_circle(f.now(), to, k as f64 / 64.0)).collect();
            for run in proj.runs(&ahead) {
                p.extend(crate::earth_layers::dashed_on(map, &run, stroke(1.0, white_ink().gamma_multiply(0.55)), 6.0, 4.0));
            }
        }
    }
    if let Some(m) = &st.marker {
        if let Some((at, vis)) = proj.at(m.lat, m.lon).filter(|(at, _)| inside(*at, 14.0)) {
            reticle(p, at, white_ink().gamma_multiply(vis));
            if let Some(f) = &st.followed {
                plane(p, at, 5.5, proj.track((m.lat, m.lon), f.fix.track), ink.accent.gamma_multiply(vis));
            }
            glyphs.push(Rect::from_center_size(at, Vec2::splat(28.0)));
            labels.push(Label { at, gap: 16.0, text: m.name.clone(), font: strong(11.0), colour: white_ink().gamma_multiply(vis), rank: 0.0 });
        }
    }
    // His home, from a country's height down: a house drawn in ink, "HOME" beside it (unless the
    // place marker stands on it already, after "show me my house").
    // A distance asked for: the great circle in the accent (what is measured), its ends named,
    // its length halfway along it.
    if let Some(m) = &st.measured {
        let line: Vec<(f64, f64)> = (0..=96).map(|k| model::great_circle(m.from, m.to, k as f64 / 96.0)).collect();
        for run in proj.runs(&line) {
            p.add(Shape::line(run, stroke(1.6, ink.accent)));
        }
        for (end, name) in [(m.from, &m.from_name), (m.to, &m.to_name)] {
            if let Some((at, vis)) = proj.at(end.0, end.1).filter(|(at, _)| inside(*at, 10.0)) {
                p.circle_filled(at, 4.0, ink.accent.gamma_multiply(vis));
                p.circle_filled(at, 1.6, white_ink().gamma_multiply(vis));
                glyphs.push(Rect::from_center_size(at, Vec2::splat(10.0)));
                labels.push(Label { at, gap: 9.0, text: name.to_uppercase(), font: strong(11.0), colour: white_ink().gamma_multiply(vis), rank: -0.7 });
            }
        }
        let mid = model::great_circle(m.from, m.to, 0.5);
        if let Some((at, vis)) = proj.at(mid.0, mid.1).filter(|(at, _)| inside(*at, 24.0)) {
            labels.push(Label { at, gap: 8.0, text: format!("{} KM", model::group_digits(m.km.round() as i64)), font: mono(13.0), colour: ink.accent.gamma_multiply(vis), rank: -0.9 });
        }
    }
    // "Fly me from Berlin to Tokyo": the plane in the middle of the view, nose along the route.
    if let Some(j) = st.journey.filter(|j| j.start.is_some()) {
        let t = j.progress(now);
        let (behind, ahead) = (model::great_circle(j.from, j.to, (t - 0.005).max(0.0)), model::great_circle(j.from, j.to, (t + 0.005).min(1.0)));
        if let (Some((a, vis)), Some((b, _))) = (proj.at(behind.0, behind.1), proj.at(ahead.0, ahead.1)) {
            let (at, d) = (a + (b - a) * 0.5, b - a);
            plane(p, at, 9.0, d.x.atan2(-d.y).to_degrees(), white_ink().gamma_multiply(vis));
            glyphs.push(Rect::from_center_size(at, Vec2::splat(20.0)));
        }
        movers = true;
    }
    // The path Sir measures (Shift + right-click): great circles in the accent, its points, the
    // length so far beside the last.
    if !st.path.is_empty() {
        for run in proj.runs(&densify(&st.path, 48)) {
            p.add(Shape::line(run, stroke(1.6, ink.accent)));
        }
        let km: f64 = st.path.windows(2).map(|w| model::haversine_km(w[0], w[1])).sum();
        for (k, &(lat, lon)) in st.path.iter().enumerate() {
            if let Some((at, vis)) = proj.at(lat, lon).filter(|(at, _)| inside(*at, 10.0)) {
                p.circle_filled(at, 3.5, ink.accent.gamma_multiply(vis));
                p.circle_filled(at, 1.4, white_ink().gamma_multiply(vis));
                glyphs.push(Rect::from_center_size(at, Vec2::splat(8.0)));
                if k + 1 == st.path.len() && k > 0 {
                    let text = if km < 10.0 { format!("{km:.1} KM") } else { format!("{} KM", model::group_digits(km.round() as i64)) };
                    labels.push(Label { at, gap: 9.0, text, font: mono(13.0), colour: ink.accent.gamma_multiply(vis), rank: -0.9 });
                }
            }
        }
    }
    // The places Sir saved: a pin in ink with its name.
    for m in &st.saved {
        if let Some((at, vis)) = proj.at(m.lat, m.lon).filter(|(at, _)| inside(*at, 12.0)) {
            let (c, head) = (white_ink().gamma_multiply(vis), at - vec2(0.0, 10.0));
            p.line_segment([at, head + vec2(0.0, 4.0)], stroke(1.2, c));
            p.add(Shape::convex_polygon(vec![head - vec2(0.0, 4.5), head + vec2(4.0, 0.0), head + vec2(0.0, 4.5), head - vec2(4.0, 0.0)], scrim(0.6 * vis), stroke(1.2, c)));
            p.circle_filled(at, 1.5, c);
            glyphs.push(Rect::from_center_size(at - vec2(0.0, 7.0), vec2(10.0, 18.0)));
            labels.push(Label { at: head, gap: 8.0, text: m.name.to_uppercase(), font: strong(11.0), colour: c, rank: -0.4 });
        }
    }
    if let Some((lat, lon)) = st.home.filter(|_| st.cam.alt <= HOME_MARK_MAX_KM) {
        let on = |(a, b): (f64, f64)| (a - lat).abs() < 1e-6 && (b - lon).abs() < 1e-6;
        let marked = st.marker.as_ref().is_some_and(|m| on((m.lat, m.lon))) || st.measured.as_ref().is_some_and(|m| on(m.from) || on(m.to));
        if let Some((at, vis)) = proj.at(lat, lon).filter(|(at, _)| !marked && inside(*at, 12.0)) {
            let c = white_ink().gamma_multiply(vis);
            let house = vec![at + vec2(0.0, -6.5), at + vec2(5.5, -1.5), at + vec2(5.5, 5.0), at + vec2(-5.5, 5.0), at + vec2(-5.5, -1.5)];
            p.add(Shape::convex_polygon(house, scrim(0.6 * vis), stroke(1.2, c)));
            glyphs.push(Rect::from_center_size(at, Vec2::splat(14.0)));
            labels.push(Label { at, gap: 10.0, text: "HOME".into(), font: strong(11.0), colour: c, rank: -0.5 });
        }
    }
    // The peaks in view on the shaded terrain: the highest named first.
    if st.overlays.terrain && st.cam.alt <= model::PEAKS_MAX_ALT_KM {
        let mut shown = 0;
        for peak in &st.peaks.items {
            if shown >= 40 {
                break;
            }
            let Some((at, vis)) = proj.at(peak.lat, peak.lon).filter(|(at, _)| map.shrink(6.0).contains(*at)) else { continue };
            shown += 1;
            let c = white_ink().gamma_multiply(vis);
            p.add(Shape::convex_polygon(vec![at + vec2(0.0, -4.5), at + vec2(4.0, 3.0), at + vec2(-4.0, 3.0)], c, Stroke::NONE));
            glyphs.push(Rect::from_center_size(at, Vec2::splat(9.0)));
            labels.push(Label { at, gap: 7.0, text: format!("{} {} m", peak.name, model::group_digits(peak.ele_m.round() as i64)), font: mono(11.0), colour: c, rank: 2.0 + shown as f32 * 0.01 });
        }
    }
    // Sir himself: a beating dot in the accent, his accuracy around it.
    if let Some(me) = &st.me {
        let radius_km = me.accuracy_m / 1000.0;
        let circle = model::circle_points((me.lat, me.lon), radius_km, 72);
        let r_px = (proj.px_per_km() * radius_km) as f32;
        if r_px > 6.0 {
            for run in proj.runs(&circle) {
                p.extend(crate::earth_layers::dashed_on(map, &run, stroke(1.2, ink.accent.gamma_multiply(0.85)), 6.0, 4.0));
            }
            if let [whole] = proj.runs(&circle).as_slice() {
                if whole.len() == circle.len() {
                    p.add(Shape::convex_polygon(whole.clone(), ink.accent.gamma_multiply(0.08), Stroke::NONE));
                }
            }
        }
        if let Some((at, vis)) = proj.at(me.lat, me.lon).filter(|(at, _)| inside(*at, 16.0)) {
            let phase = (((now - st.me_since) / PULSE_SECS).max(0.0).fract()) as f32;
            p.circle_stroke(at, 6.0 + 14.0 * phase, stroke(1.6, ink.accent.gamma_multiply((1.0 - phase) * vis)));
            p.circle_filled(at, 6.5, scrim(0.67 * vis));
            p.circle_filled(at, 5.0, ink.accent.gamma_multiply(vis));
            p.circle_filled(at, 2.0, white_ink().gamma_multiply(vis));
            glyphs.push(Rect::from_center_size(at, Vec2::splat(16.0)));
            labels.push(Label { at, gap: 12.0, text: "YOU".into(), font: strong(11.0), colour: white_ink().gamma_multiply(vis), rank: -1.0 });
            pulsing = true;
        }
    }
    // readings: a forecast's card beside its place, above the rest.
    if let Some(card) = card {
        crate::earth_weather::paint_card(p, st, card);
    }
    // (Each label's own glyph lies inside its gap: none of its spots touches it.)
    placer.taken.extend(glyphs);
    labels.sort_by(|a, b| a.rank.total_cmp(&b.rank));
    for label in labels.iter().take(MAX_LABELS) {
        placer.label(p, label);
    }
    (pulsing, movers)
}

/// A storm: two spiral arms around an eye.
fn spiral(p: &Painter, c: Pos2, r: f32, colour: Color32) {
    let line = stroke((r * 0.17).clamp(1.0, 1.8), colour);
    for arm in 0..2 {
        let base = arm as f32 * PI;
        let points: Vec<Pos2> = (0..=12)
            .map(|k| {
                let t = k as f32 / 12.0;
                let a = base + t * 1.25 * PI;
                c + vec2(a.cos(), -a.sin()) * (r * (0.28 + 0.72 * t))
            })
            .collect();
        p.add(Shape::line(points, line));
    }
    p.circle_filled(c, r * 0.26, colour);
}

/// A wildfire: a flame `h` tall (a point on top, a round bottom) with a brighter core.
fn flame(p: &Painter, c: Pos2, h: f32, fill: Color32, core: Option<Color32>) {
    let drop = |h: f32, centre: Pos2| -> Vec<Pos2> {
        let w = h * 0.36;
        let middle = centre.y + h * 0.5 - w;
        let mut points = vec![pos2(centre.x, centre.y - h * 0.5)];
        points.extend((0..=10).map(|k| {
            let a = PI * k as f32 / 10.0;
            pos2(centre.x + w * a.cos(), middle + w * a.sin())
        }));
        points
    };
    p.add(Shape::convex_polygon(drop(h, c), fill, Stroke::NONE));
    if let Some(core) = core {
        p.add(Shape::convex_polygon(drop(h * 0.5, c + vec2(0.0, h * 0.2)), core, Stroke::NONE));
    }
}

/// `points` (x right, y forward, in units of `size`) turned to `heading` (degrees clockwise from
/// north, which is up) around `c`.
fn turned(c: Pos2, size: f32, heading: f32, points: &[(f32, f32)]) -> Vec<Pos2> {
    let (s, k) = heading.to_radians().sin_cos();
    points.iter().map(|&(x, y)| c + vec2(x * k + y * s, x * s - y * k) * size).collect()
}

/// An aircraft seen from above, nose along its heading.
fn plane(p: &Painter, c: Pos2, size: f32, heading: f32, colour: Color32) {
    const PARTS: [&[(f32, f32)]; 5] = [
        &[(0.0, 1.1), (0.11, 0.8), (0.11, -0.8), (0.0, -0.95), (-0.11, -0.8), (-0.11, 0.8)],
        &[(0.0, 0.35), (0.95, -0.15), (0.95, -0.3), (0.0, -0.05)],
        &[(0.0, 0.35), (0.0, -0.05), (-0.95, -0.3), (-0.95, -0.15)],
        &[(0.0, -0.62), (0.36, -0.86), (0.36, -0.96), (0.0, -0.8)],
        &[(0.0, -0.62), (0.0, -0.8), (-0.36, -0.96), (-0.36, -0.86)],
    ];
    for part in PARTS {
        p.add(Shape::convex_polygon(turned(c, size, heading, part), colour, Stroke::NONE));
    }
}

/// The space station: a module between two solar wings.
fn iss_glyph(p: &Painter, c: Pos2, size: f32, colour: Color32) {
    const PARTS: [&[(f32, f32)]; 3] = [
        &[(-0.25, 0.25), (0.25, 0.25), (0.25, -0.25), (-0.25, -0.25)],
        &[(0.42, 0.2), (1.0, 0.2), (1.0, -0.2), (0.42, -0.2)],
        &[(-1.0, 0.2), (-0.42, 0.2), (-0.42, -0.2), (-1.0, -0.2)],
    ];
    for part in PARTS {
        p.add(Shape::convex_polygon(turned(c, size, 0.0, part), colour, Stroke::NONE));
    }
    p.line_segment([c - vec2(size * 0.42, 0.0), c + vec2(size * 0.42, 0.0)], stroke(1.0, colour));
}

/// The place JAI flew to: a reticle.
fn reticle(p: &Painter, c: Pos2, colour: Color32) {
    let line = stroke(1.4, colour);
    p.circle_stroke(c, 6.5, line);
    for dir in [vec2(1.0, 0.0), vec2(-1.0, 0.0), vec2(0.0, 1.0), vec2(0.0, -1.0)] {
        p.line_segment([c + dir * 9.0, c + dir * 14.0], line);
    }
    p.circle_filled(c, 1.8, colour);
}

// --------------------------------------------------------------------------- the cards ----

#[derive(Debug, Clone, Copy, PartialEq)]
enum Icon {
    Dot(Color32),
    UpDown,
    /// Where the wind comes from (degrees); the arrow shows where it goes.
    Wind(f32),
    /// Sunrise (true) or sunset.
    Sun(bool),
    Quake,
    Storm,
    Fire,
    Iss,
    Plane,
    Plus,
    Minus,
    Home,
    Globe,
    /// A crosshair round a dot: where Sir is.
    You,
    /// "Aa" over a dashed border.
    Labels,
    Mountain,
    Radar,
    Cloud,
    /// Two blocks on the ground: the houses in 3D.
    Buildings,
    /// The ground leaned back: 3D.
    Tilt,
    /// Sheets, one over the other: what lies on the map.
    Layers,
}

impl Icon {
    /// The icon in a box of `2 s` around `c`: in its own colours, or all in `mono` (a button's).
    fn paint(self, p: &Painter, c: Pos2, s: f32, mono: Option<Color32>) {
        let ink = mono.unwrap_or(strip_ink());
        let line = stroke(1.3, ink);
        match self {
            Icon::Dot(colour) => {
                p.circle_filled(c, s * 0.42, mono.unwrap_or(colour));
            }
            Icon::UpDown => {
                p.line_segment([c - vec2(0.0, s), c + vec2(0.0, s)], line);
                for dir in [-1.0, 1.0] {
                    let tip = c + vec2(0.0, s * dir);
                    p.line_segment([tip, tip + vec2(-s * 0.45, -s * 0.45 * dir)], line);
                    p.line_segment([tip, tip + vec2(s * 0.45, -s * 0.45 * dir)], line);
                }
            }
            Icon::Wind(from) => {
                let a = (from + 180.0).to_radians();
                let dir = vec2(a.sin(), -a.cos());
                let side = vec2(-dir.y, dir.x);
                let tip = c + dir * s;
                p.line_segment([c - dir * s, tip], line);
                p.line_segment([tip, tip - dir * s * 0.55 + side * s * 0.45], line);
                p.line_segment([tip, tip - dir * s * 0.55 - side * s * 0.45], line);
            }
            Icon::Sun(rise) => {
                let ground = c.y + s * 0.45;
                p.line_segment([pos2(c.x - s, ground), pos2(c.x + s, ground)], line);
                let arc: Vec<Pos2> = (0..=10).map(|k| PI * k as f32 / 10.0).map(|a| pos2(c.x - s * 0.55 * a.cos(), ground - s * 0.55 * a.sin())).collect();
                p.add(Shape::line(arc, line));
                let (from, to) = if rise { (ground - s * 0.75, c.y - s) } else { (c.y - s, ground - s * 0.75) };
                p.line_segment([pos2(c.x, from), pos2(c.x, to)], line);
            }
            Icon::Quake => {
                p.circle_filled(c, s * 0.45, mono.unwrap_or(quake_low()));
                p.circle_stroke(c, s * 0.9, stroke(1.0, mono.unwrap_or(crate::holo::theme().alert())));
            }
            Icon::Storm => spiral(p, c, s, mono.unwrap_or(storm())),
            Icon::Fire => flame(p, c, s * 2.0, mono.unwrap_or(fire()), if mono.is_some() { None } else { Some(fire_core()) }),
            Icon::Iss => iss_glyph(p, c, s, mono.unwrap_or(white_ink())),
            Icon::Plane => plane(p, c, s * 0.95, 45.0, mono.unwrap_or(white_ink())),
            Icon::Plus => {
                p.line_segment([c - vec2(s * 0.75, 0.0), c + vec2(s * 0.75, 0.0)], line);
                p.line_segment([c - vec2(0.0, s * 0.75), c + vec2(0.0, s * 0.75)], line);
            }
            Icon::Minus => {
                p.line_segment([c - vec2(s * 0.75, 0.0), c + vec2(s * 0.75, 0.0)], line);
            }
            Icon::Home => {
                p.add(Shape::line(vec![c + vec2(-s, -s * 0.05), c + vec2(0.0, -s * 0.9), c + vec2(s, -s * 0.05)], line));
                p.add(Shape::line(vec![c + vec2(-s * 0.65, -s * 0.3), c + vec2(-s * 0.65, s * 0.8), c + vec2(s * 0.65, s * 0.8), c + vec2(s * 0.65, -s * 0.3)], line));
            }
            Icon::Globe => {
                p.circle_stroke(c, s * 0.85, line);
                let meridian: Vec<Pos2> = (0..=16).map(|k| TAU * k as f32 / 16.0).map(|a| c + vec2(s * 0.38 * a.cos(), s * 0.85 * a.sin())).collect();
                p.add(Shape::line(meridian, line));
                p.line_segment([c - vec2(s * 0.85, 0.0), c + vec2(s * 0.85, 0.0)], line);
            }
            Icon::You => {
                p.circle_stroke(c, s * 0.6, line);
                p.circle_filled(c, s * 0.2, ink);
                for dir in [vec2(1.0, 0.0), vec2(-1.0, 0.0), vec2(0.0, 1.0), vec2(0.0, -1.0)] {
                    p.line_segment([c + dir * s * 0.6, c + dir * s], line);
                }
            }
            Icon::Labels => {
                // A border's dashes under a little "A".
                let base = c.y + s * 0.15;
                p.add(Shape::line(vec![pos2(c.x - s * 0.55, base), pos2(c.x, c.y - s * 0.85), pos2(c.x + s * 0.55, base)], line));
                p.line_segment([pos2(c.x - s * 0.3, c.y - s * 0.25), pos2(c.x + s * 0.3, c.y - s * 0.25)], line);
                let y = c.y + s * 0.7;
                for k in 0..3 {
                    let x = c.x - s + k as f32 * s * 0.75;
                    p.line_segment([pos2(x, y), pos2(x + s * 0.45, y)], line);
                }
            }
            Icon::Mountain => {
                let foot = c.y + s * 0.7;
                p.add(Shape::line(
                    vec![pos2(c.x - s, foot), pos2(c.x - s * 0.25, c.y - s * 0.75), pos2(c.x + s * 0.15, c.y - s * 0.1), pos2(c.x + s * 0.45, c.y - s * 0.45), pos2(c.x + s, foot)],
                    line,
                ));
                p.line_segment([pos2(c.x - s * 0.5, c.y - s * 0.3), pos2(c.x - s * 0.05, c.y - s * 0.3)], line);
            }
            Icon::Buildings => {
                let (foot, x) = (c.y + s * 0.7, |k: f32| c.x + s * k);
                p.add(Shape::line(vec![pos2(x(-0.8), foot), pos2(x(-0.8), c.y - s * 0.1), pos2(x(-0.15), c.y - s * 0.1), pos2(x(-0.15), c.y - s * 0.8), pos2(x(0.75), c.y - s * 0.8), pos2(x(0.75), foot)], line));
                p.line_segment([pos2(x(-0.15), c.y - s * 0.1), pos2(x(-0.15), foot)], line);
                p.line_segment([pos2(x(-1.0), foot), pos2(x(1.0), foot)], line);
            }
            Icon::Tilt => {
                // (A square of ground narrowing away, ruled along and across.)
                let (near, far) = (c.y + s * 0.6, c.y - s * 0.6);
                p.add(Shape::closed_line(vec![pos2(c.x - s, near), pos2(c.x - s * 0.45, far), pos2(c.x + s * 0.45, far), pos2(c.x + s, near)], line));
                p.line_segment([pos2(c.x - s * 0.725, c.y), pos2(c.x + s * 0.725, c.y)], line);
                p.line_segment([pos2(c.x, near), pos2(c.x, far)], line);
            }
            Icon::Layers => {
                for k in 0..3 {
                    let c = c + vec2(0.0, s * (0.5 - 0.5 * k as f32));
                    let sheet = [vec2(-s, 0.0), vec2(0.0, -s * 0.5), vec2(s, 0.0), vec2(0.0, s * 0.5)].map(|d| c + d);
                    // (Of the lower ones the front edges show.)
                    p.add(if k == 2 { Shape::closed_line(sheet.to_vec(), line) } else { Shape::line(vec![sheet[0], sheet[3], sheet[2]], line) });
                }
            }
            Icon::Radar => {
                for k in 1..=3 {
                    let r = s * 0.3 * k as f32;
                    let arc: Vec<Pos2> = (0..=8).map(|j| -PI * 0.25 + PI * 0.5 * j as f32 / 8.0).map(|a| c + vec2(0.0, s * 0.55) + vec2(a.sin(), -a.cos()) * r * 1.2).collect();
                    p.add(Shape::line(arc, line));
                }
                p.circle_filled(c + vec2(0.0, s * 0.55), s * 0.14, ink);
            }
            Icon::Cloud => {
                let base = c.y + s * 0.45;
                p.circle_stroke(c + vec2(-s * 0.4, s * 0.05), s * 0.4, line);
                p.circle_stroke(c + vec2(s * 0.15, -s * 0.15), s * 0.55, line);
                p.line_segment([pos2(c.x - s * 0.8, base), pos2(c.x + s * 0.7, base)], line);
            }
        }
    }
}

/// A piece of a card's row: an icon, a text, or an icon before a text.
#[derive(Clone)]
struct Piece {
    icon: Option<Icon>,
    text: Option<Arc<Galley>>,
}

impl Piece {
    fn text(galley: Arc<Galley>) -> Self {
        Self { icon: None, text: Some(galley) }
    }

    fn with(icon: Icon, galley: Arc<Galley>) -> Self {
        Self { icon: Some(icon), text: Some(galley) }
    }

    fn width(&self) -> f32 {
        let icon = match (self.icon, &self.text) {
            (Some(_), Some(_)) => ICON + 5.0,
            (Some(_), None) => ICON,
            _ => 0.0,
        };
        icon + self.text.as_ref().map_or(0.0, |g| g.size().x)
    }

    fn height(&self) -> f32 {
        let text = self.text.as_ref().map_or(0.0, |g| g.size().y);
        if self.icon.is_some() {
            text.max(ICON)
        } else {
            text
        }
    }
}

/// A box of rows on the map.
struct Card {
    rect: Rect,
    rows: Vec<Vec<Piece>>,
    edge: Option<Color32>,
    brackets: bool,
}

impl Card {
    fn size(rows: &[Vec<Piece>]) -> Vec2 {
        let width = rows.iter().map(|r| r.iter().map(Piece::width).sum::<f32>() + PIECE_GAP * r.len().saturating_sub(1) as f32).fold(0.0, f32::max);
        let height = rows.iter().map(|r| r.iter().map(Piece::height).fold(0.0, f32::max)).sum::<f32>() + ROW_GAP * rows.len().saturating_sub(1) as f32;
        vec2(width + 2.0 * PAD, height + 2.0 * PAD)
    }

    fn new(rows: Vec<Vec<Piece>>, anchor: Pos2, align: Align2, brackets: bool) -> Self {
        let rect = align.anchor_size(anchor, Self::size(&rows));
        Self { rect, rows, edge: None, brackets }
    }

    fn paint(&self, p: &Painter, ink: &Ink) {
        let shape = crate::holo::plate(self.rect, [0.0; 4]);
        crate::holo::fill(p, &shape, card());
        crate::holo::outline(p, &shape, self.edge.unwrap_or(ink.border));
        if self.brackets {
            crate::hud_board::brackets(p, self.rect, crate::hud_board::bracket_colour());
        }
        let mut y = self.rect.top() + PAD;
        for row in &self.rows {
            let h = row.iter().map(Piece::height).fold(0.0, f32::max);
            let mut x = self.rect.left() + PAD;
            for piece in row {
                // Texts sit on the row's bottom (a big figure and its small unit share a line).
                let text_h = piece.text.as_ref().map_or(h, |g| g.size().y);
                if let Some(icon) = piece.icon {
                    icon.paint(p, pos2(x + ICON / 2.0, y + h - text_h / 2.0), ICON / 2.0, None);
                    x += ICON + if piece.text.is_some() { 5.0 } else { 0.0 };
                }
                if let Some(galley) = &piece.text {
                    p.galley(pos2(x, y + h - galley.size().y), galley.clone(), strip_ink());
                    x += galley.size().x;
                }
                x += PIECE_GAP;
            }
            y += h + ROW_GAP;
        }
    }
}

/// The scale bar: a round distance and its length on screen (in the middle of the view).
struct Scale {
    rect: Rect,
    px: f32,
    label: Arc<Galley>,
}

impl Scale {
    fn paint(&self, p: &Painter) {
        p.rect_filled(self.rect, 0.0, scrim(0.47));
        let r = self.rect.shrink2(vec2(6.0, 4.0));
        p.galley(pos2(r.right() - self.label.size().x, r.top()), self.label.clone(), strip_ink());
        let (y, x1) = (r.bottom() - 1.0, r.right());
        let x0 = x1 - self.px;
        let line = stroke(1.3, strip_ink());
        p.line_segment([pos2(x0, y), pos2(x1, y)], line);
        for x in [x0, x1] {
            p.line_segment([pos2(x, y - 5.0), pos2(x, y)], line);
        }
    }
}

struct Cards {
    list: Vec<Card>,
    scale: Option<Scale>,
}

impl Cards {
    fn paint(&self, p: &Painter, ink: &Ink) {
        if let Some(scale) = &self.scale {
            scale.paint(p);
        }
        for card in &self.list {
            card.paint(p, ink);
        }
    }
}

/// A text cut to `max_width` with an ellipsis (a long place name).
fn elided(p: &Painter, text: &str, font: FontId, colour: Color32, max_width: f32) -> Arc<Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, colour);
    job.wrap = egui::text::TextWrapping { max_width: max_width.max(12.0), max_rows: 1, break_anywhere: true, overflow_character: Some('\u{2026}') };
    p.layout_job(job)
}

/// The cards over the map, each where it fits `within` its edges: the info card top left, the place top
/// right, the imagery's state, the legend bottom left, the scale bottom right.
fn plan_cards(p: &Painter, st: &Earth, geo: &Geo, within: Rect, placer: &mut Placer, ink: &Ink) -> Cards {
    let map = geo.map;
    let mut list: Vec<Card> = Vec::new();
    let compact = map.height() < 250.0;
    let offset = st.offset_secs();
    let local = chrono::Utc::now() + chrono::Duration::seconds(offset as i64);
    let text = |s: String, font: FontId, colour: Color32| p.layout_no_wrap(s, font, colour);

    // The time and place in view.
    let mut rows = vec![vec![Piece::text(text(local.format("%H:%M").to_string(), display(22.0), white_ink())), Piece::text(text(model::utc_offset_label(offset), mono(11.0), strip_muted()))]];
    if !compact {
        rows.push(vec![Piece::text(text(local.format("%a %-d %b %Y").to_string().to_uppercase(), mono(11.0), strip_muted()))]);
    }
    rows.push(vec![Piece::with(Icon::Dot(ink.accent), text(model::coords_label(st.cam.lat, st.cam.lon), mono(11.0), strip_ink()))]);
    rows.push(vec![Piece::with(Icon::UpDown, text(model::distance_label(st.cam.alt), mono(11.0), strip_ink()))]);
    let info = Card::new(rows, within.min, Align2::LEFT_TOP, true);
    let info_rect = placer.take(info.rect).then_some(info.rect);
    if info_rect.is_some() {
        list.push(info);
    }

    // The place in view: a chip on the globe, a card with its weather on the flat map.
    let flat = geo.flatness >= 0.5;
    let name_width = (map.width() * 0.4).clamp(110.0, 260.0);
    let name = st.place.as_ref().map(|place| place.name(flat)).filter(|n| !n.trim().is_empty());
    let right = within.right_top();
    let place = if flat && (name.is_some() || st.weather.is_some()) {
        let mut rows = vec![vec![Piece::text(elided(p, name.as_deref().unwrap_or("\u{2014}"), strong(13.0), white_ink(), name_width))]];
        rows.push(vec![Piece::text(text(format!("{} {}", local.format("%H:%M"), model::utc_offset_label(offset)), mono(11.0), strip_muted()))]);
        if let Some(w) = &st.weather {
            rows.push(vec![Piece::text(text(format!("{:.1} \u{b0}C", w.temp), display(18.0), white_ink())), Piece::text(text(format!("\u{2248} {:.1} \u{b0}C", w.feels), mono(11.0), strip_muted()))]);
            let mut air = Vec::new();
            if let Some(h) = w.humidity {
                air.push(Piece::text(text(format!("{h:.0} %"), mono(11.0), strip_ink())));
            }
            if let Some(v) = w.wind_kmh {
                air.push(Piece::with(Icon::Wind(w.wind_from.unwrap_or(0.0) as f32), text(format!("{v:.0} km/h"), mono(11.0), strip_ink())));
            }
            if !air.is_empty() {
                rows.push(air);
            }
            if let (Some(rise), Some(set)) = (&w.sunrise, &w.sunset) {
                rows.push(vec![Piece::with(Icon::Sun(true), text(rise.clone(), mono(11.0), strip_ink())), Piece::with(Icon::Sun(false), text(set.clone(), mono(11.0), strip_ink()))]);
            }
        }
        Some(Card::new(rows, right, Align2::RIGHT_TOP, true))
    } else {
        name.map(|n| Card::new(vec![vec![Piece::with(Icon::Dot(ink.accent), elided(p, &n.to_uppercase(), mono(11.0), strip_ink(), name_width))]], right, Align2::RIGHT_TOP, false))
    };
    if let Some(card) = place.filter(|c| placer.take(c.rect)) {
        list.push(card);
    }

    // How the imagery is doing (or "ZOOM IN FOR FLIGHTS", the day or the radar's time shown).
    if let Some(status) = st.status(p.ctx().input(|i| i.time)) {
        let rows = vec![vec![Piece::text(text(status, mono(11.0), ink.accent))]];
        let mut spots = vec![(pos2(map.center().x, within.top()), Align2::CENTER_TOP)];
        if let Some(info) = info_rect {
            spots.push((pos2(info.left(), info.bottom() + 6.0), Align2::LEFT_TOP));
        }
        spots.push((pos2(map.center().x, within.bottom()), Align2::CENTER_BOTTOM));
        if let Some(card) = spots.into_iter().map(|(at, align)| Card::new(rows.clone(), at, align, false)).find(|c| placer.fits(c.rect)) {
            placer.take(card.rect);
            list.push(card);
        }
    }

    // The scale, then the legend beside it.
    let max_px = (map.width() * 0.16).clamp(60.0, 130.0) as f64;
    let scale = model::nice_scale(geo.proj().px_per_km(), max_px).and_then(|(km, px)| {
        let label = text(model::distance_label(km), mono(11.0), strip_ink());
        let size = vec2((px as f32).max(label.size().x) + 12.0, label.size().y + 14.0);
        let rect = Align2::RIGHT_BOTTOM.anchor_size(within.max, size);
        placer.take(rect).then_some(Scale { rect, px: px as f32, label })
    });
    let legend = legend(p, st);
    if !legend.is_empty() {
        let at = within.left_bottom();
        let half = legend.len().div_ceil(2);
        let tries = [vec![legend.clone()], vec![legend[..half].to_vec(), legend[half..].to_vec()]];
        if let Some(card) = tries.into_iter().map(|rows| Card::new(rows, at, Align2::LEFT_BOTTOM, false)).find(|c| placer.fits(c.rect)) {
            placer.take(card.rect);
            list.push(card);
        }
    }
    Cards { list, scale }
}

/// The world tour's caption at the bottom of the map: the stop, what it is, where.
fn plan_tour_card(p: &Painter, st: &Earth, geo: &Geo, within: Rect, placer: &mut Placer) -> Option<Card> {
    let tour = st.tour.as_ref()?;
    let stop = tour.current()?;
    let map = geo.map;
    let width = (map.width() * if far::far() { 0.8 } else { 0.5 }).clamp(140.0, 420.0);
    let head = format!("WORLD TOUR {}/{} \u{b7} {}", tour.index + 1, tour.stops.len(), stop.kind.label());
    let rows = vec![
        vec![Piece::text(p.layout_no_wrap(head, mono(11.0), strip_muted()))],
        vec![Piece::text(elided(p, &stop.title, strong(13.0), white_ink(), width))],
        vec![Piece::text(elided(p, &stop.caption, mono(11.0), strip_ink(), width))],
    ];
    let spots = [(pos2(map.center().x, within.bottom()), Align2::CENTER_BOTTOM), (pos2(map.center().x, within.bottom() - 50.0), Align2::CENTER_BOTTOM), (pos2(map.center().x, within.top() + 30.0), Align2::CENTER_TOP)];
    let card = spots.into_iter().map(|(at, align)| Card::new(rows.clone(), at, align, true)).find(|c| placer.fits(c.rect))?;
    placer.take(card.rect);
    Some(card)
}

/// The legend's pieces: each layer that is on with its count.
fn legend(p: &Painter, st: &Earth) -> Vec<Piece> {
    let text = |s: String| p.layout_no_wrap(s, mono(11.0), strip_ink());
    let mut pieces = Vec::new();
    if st.layers.quakes {
        let mags = st.quakes.items.iter().map(|q| q.mag);
        let (lo, hi) = mags.fold((f64::MAX, f64::MIN), |(lo, hi), m| (lo.min(m), hi.max(m)));
        let n = st.quakes.items.len();
        let label = if n == 0 { "0".to_string() } else { format!("{n} M{lo:.1}\u{2013}{hi:.1}") };
        pieces.push(Piece::with(Icon::Quake, text(label)));
    }
    let count = |kind: EventKind| st.events.items.iter().filter(|e| e.kind == kind).count();
    if st.layers.storms {
        pieces.push(Piece::with(Icon::Storm, text(count(EventKind::Storm).to_string())));
    }
    if st.layers.fires {
        pieces.push(Piece::with(Icon::Fire, text(count(EventKind::Fire).to_string())));
    }
    if st.layers.iss && !st.iss.items.is_empty() {
        pieces.push(Piece::with(Icon::Iss, text("ISS".into())));
    }
    if st.layers.flights {
        pieces.push(Piece::with(Icon::Plane, text(model::group_digits(st.flights.items.len() as i64))));
    }
    // live layers (C1)
    pieces.extend(crate::earth_layers::legend().into_iter().map(|(c, s)| Piece::with(Icon::Dot(c), text(s))));
    pieces
}

/// The card by the thing under the pointer: an aircraft's call sign, type, altitude and speed,
/// an earthquake's magnitude and place, a storm or a fire, the ISS.
fn callout(p: &Painter, hover: &Hover, at: Pos2, map: Rect, ink: &Ink) {
    let width = (map.width() - 40.0).clamp(80.0, 300.0);
    let line = |s: &str, font: FontId, colour: Color32| elided(p, s, font, colour, width);
    let now_ms = chrono::Utc::now().timestamp_millis();
    let rows: Vec<Vec<Piece>> = match hover {
        Hover::Plane(f) => vec![vec![Piece::with(Icon::Plane, line(&f.callsign, strong(12.0), white_ink()))], vec![Piece::text(line(&f.details(), mono(11.0), strip_ink()))]],
        Hover::Quake(q) => vec![
            vec![Piece::with(Icon::Quake, line(&format!("M{:.1} \u{b7} {}", q.mag, model::ago((now_ms - q.time_ms) / 1000)), strong(12.0), white_ink()))],
            vec![Piece::text(line(if q.place.is_empty() { "Unnamed place" } else { &q.place }, mono(11.0), strip_ink()))],
            vec![Piece::text(line(&format!("depth {:.0} km", q.depth_km), mono(11.0), strip_muted()))],
        ],
        Hover::Event(e) if e.kind == EventKind::Storm => vec![vec![Piece::with(Icon::Storm, line(&e.label, strong(12.0), white_ink()))], vec![Piece::text(line(&e.title, mono(11.0), strip_ink()))]],
        Hover::Event(e) => vec![vec![Piece::with(Icon::Fire, line(&e.title, strong(12.0), white_ink()))], vec![Piece::text(line("Wildfire \u{b7} NASA EONET", mono(11.0), strip_muted()))]],
        Hover::Iss(iss) => vec![
            vec![Piece::with(Icon::Iss, line("ISS", strong(12.0), white_ink()))],
            vec![Piece::text(line(&format!("{} km \u{b7} {} km/h", iss.alt_km.round(), model::group_digits(iss.speed_kmh.round() as i64)), mono(11.0), strip_ink()))],
        ],
        // live layers (C1): a satellite, a train or a road incident.
        Hover::Live(hit) => hit.lines().iter().enumerate().map(|(i, s)| vec![if i == 0 { Piece::with(Icon::Dot(ink.accent), line(s, strong(12.0), white_ink())) } else { Piece::text(line(s, mono(11.0), strip_ink())) }]).collect(),
    };
    let size = Card::size(&rows);
    let mut min = at + vec2(14.0, 14.0);
    if min.x + size.x > map.right() - 4.0 {
        min.x = at.x - 14.0 - size.x;
    }
    if min.y + size.y > map.bottom() - 4.0 {
        min.y = at.y - 14.0 - size.y;
    }
    let min = min.max(map.min + vec2(4.0, 4.0));
    Card { rect: Rect::from_min_size(min, size), rows, edge: Some(ink.accent), brackets: false }.paint(p, ink);
}

// ------------------------------------------------------------------------ the controls ----

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Control {
    ZoomIn,
    ZoomOut,
    Home,
    Locate,
    /// Google Earth's 3D: the camera leans back over the flat map (again: straight down).
    Tilt,
    Layer(Layer),
    Overlay(Overlay),
    Satellite,
    /// What lies on the map, by name (on the phone, which has no room for a key each).
    Layers,
}

/// Under Sir's thumb on the phone; what else the PC has keys for, his fingers do or `layers` holds.
const ON_THE_PHONE: [Control; 5] = [Control::Home, Control::Locate, Control::Tilt, Control::Satellite, Control::Layers];
/// The layers are open there.
const LAYERS: &str = "earth_layers";

const CONTROLS: [Control; 16] = [
    Control::ZoomIn,
    Control::ZoomOut,
    Control::Home,
    Control::Locate,
    Control::Tilt,
    Control::Layer(Layer::Quakes),
    Control::Layer(Layer::Storms),
    Control::Layer(Layer::Fires),
    Control::Layer(Layer::Iss),
    Control::Layer(Layer::Flights),
    Control::Overlay(Overlay::Labels),
    Control::Overlay(Overlay::Terrain),
    Control::Overlay(Overlay::Radar),
    Control::Overlay(Overlay::Clouds),
    Control::Overlay(Overlay::Buildings),
    Control::Satellite,
];
/// Where the column's groups start (the camera, the live layers, the overlays).
const GROUP_STARTS: [usize; 2] = [5, 10];

impl Control {
    fn icon(self) -> Icon {
        match self {
            Control::ZoomIn => Icon::Plus,
            Control::ZoomOut => Icon::Minus,
            Control::Home => Icon::Home,
            Control::Locate => Icon::You,
            Control::Tilt => Icon::Tilt,
            Control::Layer(Layer::Quakes) => Icon::Quake,
            Control::Layer(Layer::Storms) => Icon::Storm,
            Control::Layer(Layer::Fires) => Icon::Fire,
            Control::Layer(Layer::Iss) => Icon::Iss,
            Control::Layer(Layer::Flights) => Icon::Plane,
            Control::Layer(Layer::Cameras) => Icon::Globe, // cameras (C2)
            Control::Overlay(Overlay::Labels) => Icon::Labels,
            Control::Overlay(Overlay::Terrain) => Icon::Mountain,
            Control::Overlay(Overlay::Radar) => Icon::Radar,
            Control::Overlay(Overlay::Clouds) => Icon::Cloud,
            Control::Overlay(Overlay::Buildings) => Icon::Buildings,
            Control::Satellite => Icon::Globe,
            Control::Layers => Icon::Layers,
        }
    }

    /// Its name among the layers.
    fn name(self) -> &'static str {
        match self {
            Control::Layer(Layer::Quakes) => "Earthquakes",
            Control::Layer(Layer::Storms) => "Storms",
            Control::Layer(Layer::Fires) => "Wildfires",
            Control::Layer(Layer::Iss) => "Space station",
            Control::Layer(Layer::Flights) => "Aircraft",
            Control::Layer(Layer::Cameras) => "Cameras",
            Control::Overlay(Overlay::Labels) => "Names",
            Control::Overlay(Overlay::Terrain) => "Mountains",
            Control::Overlay(Overlay::Radar) => "Rain",
            Control::Overlay(Overlay::Clouds) => "Clouds",
            Control::Overlay(Overlay::Buildings) => "Houses",
            _ => "",
        }
    }

    fn hint(self) -> &'static str {
        match self {
            Control::ZoomIn => "Zoom in (+, or the mouse wheel where it points; the arrow keys move the map)",
            Control::ZoomOut => "Zoom out (-)",
            Control::Home => "Back to the whole globe (Home)",
            Control::Locate if cfg!(windows) => "Where am I? (the Windows location service, else your connection's city; a right-click on the map opens its menu, Shift + right-click measures a path)",
            Control::Locate => "Where am I? (the system's location service, else your connection's city; a right-click on the map opens its menu, Shift + right-click measures a path)",
            Control::Tilt => "3D: the camera leans back over the ground (T; the right button tilts and turns it, N turns north up); again for 2D",
            Control::Layer(layer) => layer.hint(),
            Control::Overlay(Overlay::Labels) => "Place names and borders (Esri)",
            Control::Overlay(Overlay::Terrain) => "Shaded terrain and the peaks' names (AWS Terrain Tiles, OpenStreetMap)",
            Control::Overlay(Overlay::Radar) => "Rain radar, the past two hours (RainViewer)",
            Control::Overlay(Overlay::Clouds) => "Live cloud cover: infrared from GOES and Himawari (NASA GIBS)",
            Control::Overlay(Overlay::Buildings) => "The houses as block models at street level (OpenFreeMap, OpenStreetMap)",
            Control::Satellite => "The photo globe; again for the holographic one",
            Control::Layers => "What lies on the map",
        }
    }

    /// Whether what it switches is on.
    fn on(self, st: &Earth) -> bool {
        match self {
            Control::Layer(layer) => st.layers.get(layer),
            Control::Overlay(overlay) => st.overlays.get(overlay),
            Control::Locate => st.me.is_some(),
            Control::Satellite => st.look == Look::Satellite,
            Control::Tilt => st.in_3d(),
            _ => false,
        }
    }

    /// Pressed.
    fn press(self, st: &mut Earth, rt: &Handle, ctx: &egui::Context) {
        let on = self.on(st);
        match self {
            Control::ZoomIn => st.zoom_by(1.0 / model::ZOOM_STEP),
            Control::ZoomOut => st.zoom_by(model::ZOOM_STEP),
            Control::Home => {
                st.area = None;
                st.go_home();
            }
            Control::Locate => model::locate_in_background(rt),
            Control::Tilt => st.set_3d(!on),
            Control::Layer(layer) => st.layers.set(layer, !on),
            Control::Overlay(overlay) => {
                st.overlays.set(overlay, !on);
                if overlay == Overlay::Radar {
                    st.radar_since = f64::NAN;
                }
            }
            Control::Satellite => st.set_look(if on { Look::Holo } else { Look::Satellite }),
            Control::Layers => ctx.data_mut(|d| {
                let open: &mut bool = d.get_temp_mut_or_default(egui::Id::new(LAYERS));
                *open = !*open;
            }),
        }
    }
}

/// The round buttons down the map's right edge (in two or three columns on a short map), and
/// the north needle beside the first while the map is turned.
struct Controls {
    area: Rect,
    buttons: Vec<(Control, Rect)>,
    needle: Option<Rect>,
}

fn controls_layout(map: Rect, turned: bool) -> Controls {
    const GAP: f32 = 5.0;
    const GROUP: f32 = 8.0;
    match far::seat() {
        // (Nobody can press a key there; which way north is, is worth knowing.)
        Seat::Tv => {
            let needle = turned.then(|| Rect::from_min_size(map.right_bottom() - vec2(56.0, 104.0), vec2(36.0, 36.0)));
            let none = Rect::from_min_size(map.right_top(), Vec2::ZERO);
            return Controls { area: needle.map_or(none, |r| r.expand(8.0)), buttons: Vec::new(), needle };
        }
        Seat::Phone => {
            const SIZE: f32 = 46.0;
            let n = ON_THE_PHONE.len() + turned as usize;
            let step = ((map.width() - 24.0 - SIZE) / (n - 1) as f32).min(SIZE + 16.0);
            let first = pos2(map.center().x - (step * (n - 1) as f32 + SIZE) / 2.0, map.bottom() - 12.0 - SIZE);
            let mut places = (0..n).map(|k| Rect::from_min_size(first + vec2(step * k as f32, 0.0), vec2(SIZE, SIZE)));
            let needle = turned.then(|| places.next()).flatten();
            let area = Rect::from_min_max(pos2(map.left(), first.y - 6.0), map.max);
            return Controls { area, buttons: ON_THE_PHONE.into_iter().zip(places).collect(), needle };
        }
        Seat::Pc => {}
    }
    let avail = (map.height() - 20.0).max(30.0);
    let n = CONTROLS.len();
    let size_for = |cols: usize| {
        let rows = n.div_ceil(cols);
        let groups = if cols == 1 { 2.0 * GROUP } else { 0.0 };
        ((avail - (rows - 1) as f32 * GAP - groups) / rows as f32).min(28.0)
    };
    let cols = (1..=3).find(|cols| size_for(*cols) >= 17.0).unwrap_or(3);
    let (rows, size) = (n.div_ceil(cols), size_for(cols).max(10.0));
    let buttons: Vec<(Control, Rect)> = CONTROLS
        .into_iter()
        .enumerate()
        .map(|(i, control)| {
            let (col, row) = (i / rows, i % rows);
            let groups = if cols == 1 { GROUP * (u8::from(i >= GROUP_STARTS[0]) + u8::from(i >= GROUP_STARTS[1])) as f32 } else { 0.0 };
            let x = map.right() - 10.0 - size - (cols - 1 - col) as f32 * (size + GAP);
            let y = map.top() + 10.0 + row as f32 * (size + GAP) + groups;
            (control, Rect::from_min_size(pos2(x, y), vec2(size, size)))
        })
        .collect();
    let needle = turned.then(|| buttons[0].1.translate(vec2(-(size + 14.0), 0.0)));
    let area = buttons.iter().map(|(_, r)| *r).chain(needle).fold(Rect::NOTHING, |a, r| a.union(r)).expand(4.0);
    Controls { area, buttons, needle }
}

/// The control column: filled in the accent while a layer (or the satellite view, or 3D) is on.
/// While the map is turned (`heading`) the needle beside it points north: a click turns it up.
fn paint_controls(ui: &mut Ui, p: &Painter, st: &mut Earth, controls: &Controls, ink: &Ink, rt: &Handle, heading: f64) {
    if let Some(rect) = controls.needle {
        let resp = ui.interact(rect, ui.id().with("earth_north"), Sense::click());
        let (c, r) = (rect.center(), rect.width() / 2.0);
        p.circle(c, r, card(), stroke(1.0, if resp.hovered() { ink.accent } else { ink.border }));
        let north = vec2(-heading.sin() as f32, -heading.cos() as f32);
        let side = vec2(-north.y, north.x) * (r * 0.24);
        p.add(Shape::convex_polygon(vec![c + north * (r * 0.72), c + side, c - side], ink.accent, Stroke::NONE));
        p.add(Shape::convex_polygon(vec![c - north * (r * 0.72), c - side, c + side], strip_muted(), Stroke::NONE));
        p.text(c + north * (r + 6.0), Align2::CENTER_CENTER, "N", mono(9.0), ink.accent);
        if resp.on_hover_text("North is this way: a click turns it back up (N)").clicked() {
            st.tilt_to = Some(Tilt { heading: 0.0, ..st.tilt_to.unwrap_or(st.tilt) });
        }
    }
    for &(control, rect) in &controls.buttons {
        let resp = ui.interact(rect, ui.id().with(("earth_control", control)), Sense::click());
        let on = control.on(st);
        let (c, r) = (rect.center(), rect.width() / 2.0);
        let icon = if on {
            p.circle_filled(c, r, ink.accent);
            Color32::BLACK
        } else {
            p.circle(c, r, card(),stroke(1.0, if resp.hovered() { ink.accent } else { ink.border }));
            if matches!(control, Control::Layer(_) | Control::Overlay(_) | Control::Satellite | Control::Tilt) { ink.accent } else { strip_ink() }
        };
        control.icon().paint(p, c, r * 0.5, Some(icon));
        if resp.on_hover_text(control.hint()).clicked() {
            control.press(st, rt, ui.ctx());
        }
    }
}

/// The layers on Sir's phone, `above` its keys: each by its name, solid while it is on, and whom their pictures are from.
fn layers(ui: &mut Ui, st: &mut Earth, above: Rect, rt: &Handle, ink: &Ink) {
    const GAP: f32 = 6.0;
    const INSET: f32 = 12.0;
    let all = &CONTROLS[GROUP_STARTS[0]..CONTROLS.len() - 1];
    let columns = if above.width() > 560.0 { 5 } else { 2 };
    let credits = ui.painter().layout(credits_line(st), mono(8.0), strip_muted(), above.width() - 2.0 * INSET);
    let rows = all.len().div_ceil(columns) as f32;
    // (A phone on its side has little height, less yet with results below the map.)
    let around = 2.0 * INSET + 6.0 + credits.size().y;
    let row = ((above.height() - around) / rows - GAP).clamp(30.0, 44.0);
    let height = around + rows * (row + GAP);
    let sheet = Rect::from_min_max(pos2(above.left(), above.bottom() - height), above.max);
    // (What lies under it is not touched through it.)
    ui.interact(sheet, ui.id().with("earth_layers"), Sense::click_and_drag());
    let p = ui.painter_at(above);
    p.rect_filled(sheet, 0.0, crate::holo::a(crate::holo::theme().void(), 0.94));
    crate::holo::rule(&p, sheet.left_top(), sheet.right_top(), ink.border);
    let wide = (sheet.width() - 2.0 * INSET - GAP * (columns - 1) as f32) / columns as f32;
    for (n, layer) in all.iter().enumerate() {
        let at = vec2((n % columns) as f32 * (wide + GAP), (n / columns) as f32 * (row + GAP));
        let rect = Rect::from_min_size(sheet.min + vec2(INSET, INSET) + at, vec2(wide, row));
        let resp = ui.interact(rect, ui.id().with(("earth_layer", layer)), Sense::click());
        let on = layer.on(st);
        let shape = crate::holo::plate(rect, [0.0, 0.0, 8.0, 0.0]);
        if on {
            crate::holo::fill(&p, &shape, ink.accent);
        } else {
            crate::holo::outline(&p, &shape, if resp.is_pointer_button_down_on() { ink.accent } else { ink.border });
        }
        let colour = if on { crate::holo::theme().void() } else { strip_ink() };
        layer.icon().paint(&p, pos2(rect.left() + 22.0, rect.center().y), 9.0, Some(colour));
        let name = elided(&p, layer.name(), strong(13.0), colour, rect.width() - 46.0);
        p.galley(pos2(rect.left() + 40.0, rect.center().y - name.size().y / 2.0), name, colour);
        if resp.clicked() {
            layer.press(st, rt, ui.ctx());
        }
    }
    p.galley(pos2(sheet.left() + INSET, sheet.bottom() - INSET - credits.size().y), credits, strip_muted());
}

/// Where the search field stands: the middle of the map's top edge (none on a narrow map), and from edge to edge on the
/// phone.
fn search_rect(map: Rect) -> Option<Rect> {
    match far::seat() {
        Seat::Tv => return None,
        Seat::Phone => return Some(Align2::CENTER_TOP.anchor_size(map.center_top() + vec2(0.0, 10.0), vec2((map.width() - 20.0).min(420.0), 42.0))),
        Seat::Pc => {}
    }
    (map.width() >= 760.0 && map.height() >= 260.0).then(|| Rect::from_center_size(pos2(map.center().x, map.top() + 24.0), vec2((map.width() * 0.26).clamp(200.0, 280.0), 26.0)))
}

/// The search field: Enter flies to the place typed (without a word); one not found is said
/// under the field for a few seconds.
fn search_field(ui: &mut Ui, st: &mut Earth, rect: Rect, rt: &Handle) {
    crate::holo_frame::card(ui.painter(), rect, 0.0, 1.0);
    let (size, line) = if far::far() { (15.0, 34.0) } else { (12.0, rect.height() - 2.0) };
    let mut child = ui.new_child(UiBuilder::new().max_rect(Rect::from_center_size(rect.center(), vec2(rect.width() - 8.0, line))));
    let edit = egui::TextEdit::singleline(&mut st.search).hint_text("FIND A PLACE").font(mono(size)).desired_width(rect.width() - 20.0);
    let resp = crate::holo_ui::slot(&mut child, edit).on_hover_text("Type a place and press Enter: the Earth flies there");
    if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        let name = std::mem::take(&mut st.search).trim().to_string();
        if !name.is_empty() {
            st.search_note = None;
            rt.spawn(async move { model::find(&name).await });
        }
    }
    if let Some((note, _)) = st.search_note.as_ref().filter(|(_, at)| at.elapsed() < Duration::from_secs(4)) {
        ui.painter().text(rect.center_bottom() + vec2(0.0, 6.0), Align2::CENTER_TOP, note, mono(11.0), strip_ink());
    }
}

/// What the right-click menu offers; the last only while there is a path.
const MENU: [&str; 6] = ["FLY HERE", "HOW FAR FROM HOME", "LOCAL TIME", "WEATHER", "SAVE THIS PLACE\u{2026}", "CLEAR THE PATH"];

/// The right-click menu at the spot: fly there, how far it is from home, its time and its weather
/// (J.A.I. says them, as if asked "… there?"), save it (its name typed in the console), clear the
/// path. A press outside it or Esc closes it.
fn context_menu(ctx: &egui::Context, st: &mut Earth, rt: &Handle) {
    let Some(([x, y], (lat, lon))) = st.menu else { return };
    let items = if st.path.is_empty() { MENU.len() - 1 } else { MENU.len() };
    let mut chosen = None;
    let shown = egui::Area::new(egui::Id::new("earth_menu")).order(egui::Order::Foreground).fixed_pos(pos2(x, y) + vec2(4.0, 4.0)).constrain(true).show(ctx, |ui| {
        crate::holo_ui::plate(ui, 6.0, 1.0, |ui| {
            ui.set_width(180.0);
            for (k, label) in MENU.iter().take(items).enumerate() {
                if crate::holo_ui::item(ui, *label, false).clicked() {
                    chosen = Some(k);
                }
            }
        });
    });
    if ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !shown.response.rect.contains(p))) {
        st.menu = None;
    }
    let Some(k) = chosen else { return };
    st.menu = None;
    match k {
        0 => {
            let alt = st.target().alt / model::ZOOM_STEP;
            st.fly_to(Camera { lat, lon, alt });
        }
        5 => st.path.clear(),
        k => {
            // (Asked on the phone, it is answered there.)
            let seat = far::seat();
            rt.spawn(async move {
                model::mark_spot(lat, lon).await;
                match k {
                    1 => far::ask(seat, "how far is that?"),
                    2 => far::ask(seat, "what time is it there?"),
                    3 => far::ask(seat, "what's the weather there?"),
                    _ => far::begin_with(seat, "Remember this place as "),
                }
            });
        }
    }
}

// -------------------------------------------------------------------------- the drawer ----

/// The results of an area query under the map: its header ("0 - 500 KM - 7 D", when it was
/// asked, a close key) and a row per earthquake, strongest first (a click flies there).
fn drawer(ui: &mut Ui, rect: Rect, st: &mut Earth, ink: &Ink) {
    let Some(area) = st.area.clone() else { return };
    let p = ui.painter_at(rect);
    let shape = crate::holo::plate(rect, [0.0; 4]);
    crate::holo::fill(&p, &shape, card());
    crate::holo::outline(&p, &shape, ink.border);
    let (head_h, close_h, row_h) = match far::seat() {
        Seat::Pc => (24.0, 18.0, 18.0),
        Seat::Phone => (40.0, 40.0, 34.0),
        Seat::Tv => (32.0, 0.0, 24.0),
    };
    let header = Rect::from_min_size(rect.min, vec2(rect.width(), head_h));
    let mid = header.center().y;
    p.circle_filled(pos2(header.left() + 12.0, mid), 3.5, ink.accent);
    let title = p.layout_no_wrap(area.header(), mono(11.0), ink.accent);
    let title_right = header.left() + 22.0 + title.size().x;
    p.galley(pos2(header.left() + 22.0, mid - title.size().y / 2.0), title, ink.accent);
    let close = Rect::from_center_size(pos2(header.right() - close_h / 2.0 - 5.0, mid), vec2(close_h, close_h));
    let close_resp = ui.interact(close, ui.id().with("earth_area_close"), Sense::click());
    let x_ink = stroke(1.4, if close_resp.hovered() { ink.accent } else { strip_ink() });
    let k = close_h.min(24.0) / 4.0;
    p.line_segment([close.center() + vec2(-k, -k), close.center() + vec2(k, k)], x_ink);
    p.line_segment([close.center() + vec2(-k, k), close.center() + vec2(k, -k)], x_ink);
    let count = area.results.as_ref().map(|list| format!("{} FOUND  ", list.len())).unwrap_or_default();
    let asked = p.layout_no_wrap(format!("{count}{}", area.asked), mono(11.0), strip_muted());
    let asked_x = close.left() - 8.0 - asked.size().x;
    if asked_x > title_right + 12.0 {
        p.galley(pos2(asked_x, mid - asked.size().y / 2.0), asked, strip_muted());
    }
    p.line_segment([pos2(rect.left(), header.bottom()), pos2(rect.right(), header.bottom())], stroke(1.0, ink.border));
    let body = Rect::from_min_max(pos2(rect.left() + 8.0, header.bottom() + 4.0), pos2(rect.right() - 8.0, rect.bottom() - 4.0));
    let note = |text: &str, colour: Color32| {
        let galley = elided(&p, text, mono(11.0), colour, body.width());
        p.galley(pos2(body.center().x - galley.size().x / 2.0, body.top() + 6.0), galley, colour);
    };
    match (&area.results, &area.failed) {
        (_, Some(e)) => note(&format!("USGS: {e}"), strip_muted()),
        (None, None) => note("QUERYING USGS..", strip_muted()),
        (Some(list), _) if list.is_empty() => note("\u{2014}", strip_ink()),
        (Some(list), _) => {
            let now_ms = chrono::Utc::now().timestamp_millis();
            let mut child = ui.new_child(UiBuilder::new().max_rect(body));
            crate::holo_block::faded_into(&mut child, egui::ScrollArea::vertical().id_salt("earth_area_rows").auto_shrink([false; 2]), card(), |ui| {
                let width = ui.available_width();
                for q in list {
                    let (row, resp) = ui.allocate_exact_size(vec2(width, row_h), Sense::click());
                    let p = ui.painter();
                    if resp.hovered() {
                        p.rect_filled(row, 0.0, ink.accent.gamma_multiply(0.12));
                    }
                    let mid = row.center().y;
                    p.circle_filled(pos2(row.left() + 6.0, mid), 4.0, quake_colour(q.mag));
                    let mag = p.layout_no_wrap(format!("{:.1}", q.mag), mono(11.0), white_ink());
                    p.galley(pos2(row.left() + 16.0, mid - mag.size().y / 2.0), mag, white_ink());
                    let ago = p.layout_no_wrap(model::ago((now_ms - q.time_ms) / 1000), mono(11.0), strip_muted());
                    let ago_x = row.right() - ago.size().x - 4.0;
                    p.galley(pos2(ago_x, mid - ago.size().y / 2.0), ago, strip_muted());
                    let place = elided(p, if q.place.is_empty() { "Unnamed place" } else { &q.place }, mono(11.0), strip_ink(), ago_x - 10.0 - (row.left() + 50.0));
                    p.galley(pos2(row.left() + 50.0, mid - place.size().y / 2.0), place, strip_ink());
                    if resp.on_hover_text("Fly there").clicked() {
                        let alt = st.target().alt;
                        st.fly_to(Camera { lat: q.lat, lon: q.lon, alt });
                    }
                }
            });
        }
    }
    if close_resp.on_hover_text("Close the results").clicked() {
        st.area = None;
    }
}

// ----------------------------------------------------------------------------- the block ----

/// What the block shows, for the board's search and "copy".
fn summary(st: &Earth) -> String {
    let round = |v: f64| (v * 10.0).round() / 10.0;
    // (Down near the ground in metres, not "from 0 km".)
    let alt = if st.cam.alt >= 100.0 { (st.cam.alt / 100.0).round() * 100.0 } else { st.cam.alt };
    let mut lines = vec![format!("Earth: {} from {}", model::coords_label(round(st.cam.lat), round(st.cam.lon)), model::distance_label(alt))];
    if let Some(place) = &st.place {
        lines.push(place.name(false));
    }
    if st.layers.quakes {
        lines.push(format!("{} earthquakes of magnitude 4.5 and more in the past week", st.quakes.items.len()));
    }
    if st.layers.storms {
        let storms: Vec<&str> = st.events.items.iter().filter(|e| e.kind == EventKind::Storm).map(|e| e.label.as_str()).collect();
        lines.push(format!("storms: {}", if storms.is_empty() { "none".to_string() } else { storms.join(", ") }));
    }
    if st.layers.fires {
        lines.push(format!("{} wildfires", st.events.items.iter().filter(|e| e.kind == EventKind::Fire).count()));
    }
    if let Some(area) = &st.area {
        lines.push(format!("area query {} around {}: {}", area.header(), model::coords_label(area.lat, area.lon), area.results.as_ref().map_or("waiting".to_string(), |r| format!("{} found", r.len()))));
    }
    // What the imagery shows: its source or day, the overlays, the tour.
    let o = st.overlays;
    let overlays: Vec<&str> = [
        (o.labels, "labels and borders"),
        (o.terrain && !o.exaggerate, "terrain"),
        (o.terrain && o.exaggerate, "terrain (exaggerated)"),
        (o.radar && !o.animate, "rain radar"),
        (o.radar && o.animate, "rain radar (past two hours)"),
        (o.clouds, "clouds"),
        (st.houses, "buildings in 3D"),
        (st.ground, "streets and water"),
    ]
    .into_iter()
    .filter_map(|(on, name)| on.then_some(name))
    .collect();
    let imagery = match (st.look, st.historic) {
        (Look::Holo, _) => "holographic".to_string(),
        (_, Some(day)) => format!("NASA imagery of {}", day.format("%Y-%m-%d")),
        _ => st.imagery.credit().trim_start_matches("Imagery: ").to_string(),
    };
    lines.push(format!("imagery: {imagery}{}", if overlays.is_empty() { String::new() } else { format!("; overlays: {}", overlays.join(", ")) }));
    if st.me.is_some() {
        lines.push("Sir's position is marked (YOU)".into());
    }
    if let Some(tour) = &st.tour {
        if let Some(stop) = tour.current() {
            lines.push(format!("world tour, stop {} of {}: {}", tour.index + 1, tour.stops.len(), stop.title));
        }
    }
    lines.join("\n")
}

fn body(ui: &mut Ui, rt: &Handle) {
    // (Closed while it was its own window: its exit shows the Earth as it was; nothing is
    // fetched or told.)
    if !crate::earth::is_open() {
        view_with(ui, &mut crate::earth::state(), rt, false);
        return;
    }
    LET_GO.store(false, Ordering::Release);
    crate::earth::set_waker(ui.ctx());
    let changed = {
        let mut st = crate::earth::state();
        view(ui, &mut st, rt);
        let summary = summary(&st);
        (st.described != summary).then(|| {
            st.described = summary.clone();
            summary
        })
    };
    // (Told with the Earth let go: the dock has locks of its own.)
    if let Some(summary) = changed {
        crate::hud_dock::describe_block(ID, &summary);
    }
}

/// It leaves a far screen: `gl` and what of it is there go with that.
pub(super) fn leaves(gl: &egui_glow::glow::Context) {
    crate::earth::forget_waker();
    LET_GO.store(true, Ordering::Release);
    crate::earth::let_go(true);
    gl::release_now(gl);
}

/// Registers the Earth while it is open (a window of its own; a block on the board in a session without windows).
pub(super) fn show(ctx: &egui::Context, rt: &Handle) {
    // (Closed while it was its own window: it plays its exit first, then its textures go.)
    if !super::detached_keep(ctx, ID, ViewportId::from_hash_of("jai_earth"), crate::earth::is_open()) {
        // (Another screen draws it by now, and it is that one's.)
        if super::far::begun(ID) {
            return;
        }
        // (Its window is not shown from this frame on: what arrives now wakes no window.)
        crate::earth::forget_waker();
        crate::hud_dock::forget(ID);
        if !LET_GO.swap(true, Ordering::AcqRel) {
            crate::earth::let_go(super::far::away(ID));
        }
        // (The globe's GPU textures go in a paint callback: the GL context is the painter's.)
        if gl::release_pending() {
            ctx.layer_painter(egui::LayerId::background()).add(Shape::Callback(gl::janitor(pos2(0.0, 0.0))));
            ctx.request_repaint();
        }
        return;
    }
    if !crate::hud_dock::adopt(ID) {
        let action = super::hud_block_window(ctx, ID, TITLE, [1180.0, 720.0], |ui| body(ui, rt));
        if action.close {
            crate::earth::close();
        }
        return;
    }
    let builder = ViewportBuilder::default().with_title("Earth — J.A.I.").with_app_id("jai").with_inner_size([1200.0, 740.0]).with_min_inner_size([700.0, 460.0]).with_decorations(false);
    let builder = super::for_test_session(builder);
    let rt = rt.clone();
    ctx.show_viewport_deferred(ViewportId::from_hash_of("jai_earth"), builder, move |ctx, class| {
        crate::crash_guard::guard("earth", || {
            if ctx.input(|i| i.viewport().close_requested()) || (!crate::earth::is_open() && !super::detached_leaving(ctx)) {
                crate::earth::close();
                ctx.send_viewport_cmd(ViewportCommand::Visible(false));
                ctx.request_repaint_of(ViewportId::ROOT);
                return;
            }
            if class == ViewportClass::Embedded {
                egui::Window::new(TITLE).show(ctx, |ui| body(ui, &rt));
            } else {
                egui::CentralPanel::default().frame(Frame::none().fill(super::block_slate()).inner_margin(Margin::same(14.0))).show(ctx, |ui| {
                    if super::detached_title_bar(ui, ctx, ID, TITLE) {
                        crate::earth::close();
                    }
                    body(ui, &rt);
                });
                super::paint_window_border(ctx);
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::visual_ui_verifier::{self as visual, Stage};
    use eframe::egui::PointerButton;

    /// The panel's body filling a stage of `size` (the block's content), `frames` frames.
    fn stage(size: Vec2) -> Stage {
        Stage::new(size)
    }

    fn draw(stage: &mut Stage, earth: &mut Earth, rt: &Handle, frames: usize) -> visual::Frame {
        stage.frames(frames, &mut |ctx| {
            egui::CentralPanel::default().frame(Frame::none()).show(ctx, |ui| view(ui, earth, rt));
        })
    }

    #[test]
    fn street_level_costs_no_more_than_space() {
        // At 250 m the ISS footprint was millions of pixels of dashes: 710 ms a frame (2026-11-09).
        let rt = runtime();
        for alt in [12_742.0, 20.0, 0.25, crate::earth::MIN_ALT_KM] {
            let mut earth = Earth::demo();
            earth.cam = crate::earth::Camera { lat: 40.71, lon: -74.0, alt };
            let mut stage = stage(vec2(1180.0, 720.0));
            let _ = draw(&mut stage, &mut earth, rt.handle(), 3);
            let t = std::time::Instant::now();
            let _ = draw(&mut stage, &mut earth, rt.handle(), 10);
            assert!(t.elapsed() / 10 < std::time::Duration::from_millis(40), "{alt} km: {:?} a frame", t.elapsed() / 10);
        }
    }

    /// The houses at street level: block models of light on the flat map in both looks, with
    /// their credit, gone with their key off; the right button leans the camera back and turns
    /// it, and pans nothing; a town of them costs no more than a frame.
    #[test]
    fn the_houses_stand_at_street_level_and_turn_with_the_right_button() {
        let _look = crate::holo_theme::look_for_pictures();
        let rt = runtime();
        let _town = crate::earth_buildings::tests::stand_in(48.0, 9.0, 2_500);
        let mut earth = Earth::demo();
        earth.cam = crate::earth::Camera { lat: 48.0, lon: 9.0, alt: 0.3 };
        let mut stage = stage(vec2(900.0, 620.0));
        let around = Rect::from_center_size(pos2(420.0, 300.0), vec2(520.0, 420.0));
        for (look, name) in [(Look::Satellite, "panel_earth_houses_photo"), (Look::Holo, "panel_earth_houses")] {
            earth.set_look(look);
            earth.overlays.buildings = true;
            // (Standing already: their rise has its own test.)
            let _ = stage.frames(1, &mut |ctx| crate::earth_buildings::tests::rose(ctx, 60.0));
            let frame = draw(&mut stage, &mut earth, rt.handle(), 3);
            clean(&frame);
            assert!(earth.houses, "{look:?}: no house on the map at 300 m");
            assert!(!frame.find_text("OpenFreeMap").is_empty(), "{look:?}: no credit:\n{}", frame.all_text());
            let canvas = stage.raster(&frame);
            canvas.save(name);
            let with = canvas.brightness(around);
            earth.overlays.buildings = false;
            let frame = draw(&mut stage, &mut earth, rt.handle(), 2);
            assert!(!earth.houses, "{look:?}: the key leaves them standing");
            assert_eq!(frame.find_text("OpenFreeMap").is_empty(), look == Look::Satellite, "{look:?}: the credit goes with the houses (the hologram's streets keep it)");
            let without = stage.raster(&frame).brightness(around);
            assert!((with - without).abs() > 1.0, "{look:?}: the houses change nothing on the map ({with} and {without})");
        }
        earth.overlays.buildings = true;
        let _ = stage.frames(1, &mut |ctx| crate::earth_buildings::tests::rose(ctx, 60.0));
        // The right button leans the camera back as it is dragged up and turns it as it is
        // dragged across, and the map stays where it is.
        let before = earth.cam;
        {
            let mut ui = |ctx: &egui::Context| {
                egui::CentralPanel::default().frame(Frame::none()).show(ctx, |ui| view(ui, &mut earth, rt.handle()));
            };
            stage.move_pointer(pos2(420.0, 300.0));
            stage.frame(&mut ui);
            stage.press(PointerButton::Secondary, true);
            stage.frame(&mut ui);
            for n in 1..=6 {
                stage.move_pointer(pos2(420.0 + 20.0 * n as f32, 300.0 - 25.0 * n as f32));
                stage.frame(&mut ui);
            }
            stage.press(PointerButton::Secondary, false);
            stage.frame(&mut ui);
        }
        assert_eq!((earth.cam.lat, earth.cam.lon), (before.lat, before.lon), "the right button panned the map");
        // (Dragged 150 px up and 120 px across; egui takes the first few pixels as a click.)
        assert!((0.55..0.8).contains(&earth.tilt.pitch) && (0.55..0.75).contains(&earth.tilt.heading), "the camera did not lean and turn with the drag: {:?}", earth.tilt);
        assert!(earth.in_3d(), "leaned back by hand is 3D: the key lights");
        let turned = draw(&mut stage, &mut earth, rt.handle(), 2);
        stage.raster(&turned).save("panel_earth_houses_turned");
        // Where they first stand, a whole town is in view: still a frame's work.
        let high = [1.6, 1.3, 1.0, 0.8, 0.6].into_iter().find(|alt| crate::earth_buildings::showing(&Geo::new(crate::earth::Camera { alt: *alt, ..before }, Tilt::default(), stage.screen()).flat) >= 1.0).expect("a height at which they stand");
        earth.cam.alt = high;
        let _ = draw(&mut stage, &mut earth, rt.handle(), 3);
        let t = std::time::Instant::now();
        let _ = draw(&mut stage, &mut earth, rt.handle(), 10);
        assert!(t.elapsed() / 10 < std::time::Duration::from_millis(40), "{high} km: {:?} a frame", t.elapsed() / 10);
    }

    /// The houses rise as Stark's holograms when they come into view: at the first moment none
    /// stands, a moment in those in the middle are up while the edge is still being traced, soon
    /// all of it stands. The house a place Sir asked for stands on burns brightest.
    #[test]
    fn the_houses_rise_in_a_wave_and_the_asked_for_one_burns() {
        use crate::earth_buildings::tests::rose;
        let _look = crate::holo_theme::look_for_pictures();
        let _town = crate::earth_buildings::tests::stand_in(48.0, 9.0, 2_500);
        let mut stage = stage(vec2(900.0, 620.0));
        let map = stage.screen();
        // A tower of the made-up town (its 1281st house, 36 m high) in the middle of the view.
        let tower = (48.0 + 0.00009, 9.0 + 5.0 * 0.00027 * 1.5 + 0.000135);
        let tower_at = [model::merc_x(tower.1), model::merc_y(tower.0)];
        let flat = |tilt| Geo::new(crate::earth::Camera { lat: tower.0, lon: tower.1, alt: 0.4 }, tilt, map).flat;
        // The houses alone, as if they had come into view `since` seconds ago when given.
        let mut houses = |flat: &model::FlatView, strength: f32, chosen: Option<[f64; 2]>, since: Option<f32>| {
            let frame = stage.frames(1, &mut |ctx| {
                if let Some(secs) = since {
                    rose(ctx, secs);
                }
                egui::CentralPanel::default().frame(Frame::none()).show(ctx, |ui| {
                    crate::earth_buildings::paint(ui.painter(), flat, map, strength, &[], chosen);
                });
            });
            stage.raster(&frame)
        };
        let (down, leaned) = (flat(Tilt::default()), flat(Tilt { pitch: model::TILT_3D, heading: 0.4 }));
        let risen = houses(&down, 1.0, None, Some(60.0));
        // Out of view and back: the first moment, then a moment in.
        let _ = houses(&down, 0.0, None, None);
        let first = houses(&down, 1.0, None, None);
        let rising = houses(&down, 1.0, None, Some(0.55));
        let (whole, middle, corner) = (map.shrink(10.0), Rect::from_center_size(map.center(), vec2(160.0, 160.0)), Rect::from_min_size(map.min + vec2(10.0, 10.0), vec2(180.0, 160.0)));
        assert!(first.brightness(whole) < risen.brightness(whole) * 0.05, "a house stood at the first moment ({} of {})", first.brightness(whole), risen.brightness(whole));
        assert!(rising.brightness(whole) < risen.brightness(whole) * 0.9, "the town stood at once");
        let share = |r: Rect| rising.brightness(r) / risen.brightness(r).max(1e-3);
        assert!(share(middle) > 0.5 && share(middle) > share(corner) * 2.0, "the middle did not rise first: {} in the middle, {} at the edge", share(middle), share(corner));
        // In 3D: rising, standing, and the tower Sir asked for.
        let _ = houses(&leaned, 0.0, None, None);
        let _ = houses(&leaned, 1.0, None, None);
        houses(&leaned, 1.0, None, Some(0.7)).save("panel_earth_houses_rising");
        let stood = houses(&leaned, 1.0, None, Some(60.0));
        stood.save("panel_earth_houses_hologram");
        // Leaned back, the far half falls back into the deep (it was a tangle as bright as the near).
        let (far, near) = (Rect::from_min_size(map.min, vec2(map.width(), 120.0)), Rect::from_min_size(map.left_bottom() - vec2(0.0, 120.0), vec2(map.width(), 120.0)));
        assert!(stood.brightness(far) < stood.brightness(near) * 0.5, "the far houses are as bright as the near ones ({} and {})", stood.brightness(far), stood.brightness(near));
        let chosen = houses(&leaned, 1.0, Some(tower_at), None);
        chosen.save("panel_earth_houses_chosen");
        let plain = houses(&leaned, 1.0, None, None);
        let around = Rect::from_min_max(map.center() + vec2(-40.0, -110.0), map.center() + vec2(40.0, 25.0));
        assert!(chosen.brightness(around) > plain.brightness(around) * 1.1, "the tower Sir asked for does not stand out ({} and {})", chosen.brightness(around), plain.brightness(around));
    }

    /// What a frame of the houses costs over a dense city while the camera turns (Sir,
    /// 2026-11-20: "when many buildings are shown it is laggy"): every house of the tiles in view
    /// is weighed each frame, and those drawn are one mesh sent to the GPU each frame.
    #[test]
    fn a_dense_city_turns_smoothly() {
        let _town = crate::earth_buildings::tests::stand_in(40.75, -73.99, 40_000);
        let mut stage = stage(vec2(1170.0, 650.0));
        let map = stage.screen();
        let _ = stage.frames(1, &mut |ctx| crate::earth_buildings::tests::rose(ctx, 60.0));
        let (mut took, mut vertices) = (Vec::new(), 0);
        for k in 0..24 {
            let flat = Geo::new(crate::earth::Camera { lat: 40.75, lon: -73.99, alt: 1.2 }, Tilt { pitch: model::TILT_3D, heading: k as f64 * 0.05 }, map).flat;
            let frame = stage.frames(1, &mut |ctx| {
                egui::CentralPanel::default().frame(Frame::none()).show(ctx, |ui| {
                    let t = std::time::Instant::now();
                    crate::earth_buildings::paint(ui.painter(), &flat, map, 1.0, &[], None);
                    took.push(t.elapsed().as_secs_f64() * 1000.0);
                });
            });
            vertices = vertices.max(frame.mesh_vertices);
        }
        took.sort_by(f64::total_cmp);
        let (median, worst) = (took[took.len() / 2], took[took.len() - 1]);
        eprintln!("[probe] the houses of a dense city: median {median:.1} ms, worst {worst:.1} ms a frame, {vertices} vertices");
        // (13.8 ms and 296 564 vertices before 2026-11-20: every point's sines and the view's
        // Mercator middle were worked out again for each of a hundred thousand points; 8.4 ms and
        // 158 968 vertices after, with 5 000 houses drawn. On 2026-11-26 5.9 ms alone, 9.4 ms
        // beside the whole suite: the bound lies between that and the old 13.8. GitHub's slow
        // machines, 13.3 on 2026-12-06, only count the vertices.)
        assert!(vertices < 200_000 && (median < 12.0 || std::env::var_os("CI").is_some()), "a frame of the houses: median {median:.1} ms, worst {worst:.1} ms, {vertices} vertices");
    }

    /// Down at the closest the camera comes (Sir, 2026-11-20: "zoom into the earth way more"),
    /// straight down and leaned back among the houses: a house reaching over the camera is not
    /// thrown across the window, the others stand.
    #[test]
    fn down_among_the_houses_at_the_closest_zoom() {
        let _look = crate::holo_theme::look_for_pictures();
        let rt = runtime();
        let _town = crate::earth_buildings::tests::stand_in(48.0, 9.0, 2_500);
        let mut earth = Earth::demo();
        earth.cam = crate::earth::Camera { lat: 48.0, lon: 9.0, alt: model::MIN_ALT_KM };
        earth.set_look(Look::Holo);
        let mut stage = stage(vec2(900.0, 620.0));
        let inner = stage.screen().shrink(40.0);
        let _ = stage.frames(1, &mut |ctx| crate::earth_buildings::tests::rose(ctx, 60.0));
        for (tilt, name) in [(Tilt::default(), "panel_earth_closest"), (Tilt { pitch: model::TILT_3D, heading: 0.3 }, "panel_earth_closest_3d")] {
            earth.tilt = tilt;
            earth.overlays.buildings = false;
            let frame = draw(&mut stage, &mut earth, rt.handle(), 3);
            let (bare, bare_vertices) = (stage.raster(&frame).brightness(inner), frame.mesh_vertices);
            // (Back in view they would rise again: standing already.)
            earth.overlays.buildings = true;
            let _ = stage.frames(1, &mut |ctx| crate::earth_buildings::tests::rose(ctx, 60.0));
            let frame = draw(&mut stage, &mut earth, rt.handle(), 3);
            let canvas = stage.raster(&frame);
            canvas.save(name);
            // (From above, the houses' dark glass covers the lit ground as their lines add light:
            // they stand when they are drawn; one thrown across the window would flood it.)
            assert!(frame.mesh_vertices > bare_vertices + 200, "{name}: no house stands ({} vertices, {bare_vertices} without them)", frame.mesh_vertices);
            assert!(canvas.brightness(inner) < bare * 1.6, "{name}: a house was thrown across the window ({} and {bare} without them)", canvas.brightness(inner));
        }
    }

    /// The 3D key leans the camera back over a town (the far ground falling back into the deep)
    /// in both looks, and stands it up again, north up.
    #[test]
    fn the_3d_key_leans_the_map_back_and_stands_it_up_again() {
        let _look = crate::holo_theme::look_for_pictures();
        let rt = runtime();
        let _town = crate::earth_buildings::tests::stand_in(48.0, 9.0, 2_500);
        let mut earth = Earth::demo();
        earth.cam = crate::earth::Camera { lat: 48.0, lon: 9.0, alt: 0.4 };
        earth.overlays.buildings = true;
        earth.set_look(Look::Holo);
        let mut stage = stage(vec2(1180.0, 720.0));
        let _ = draw(&mut stage, &mut earth, rt.handle(), 2);
        let column = controls_layout(Rect::from_min_size(pos2(0.0, 0.0), vec2(1180.0, 640.0)), false);
        let (_, key) = column.buttons.iter().find(|(c, _)| *c == Control::Tilt).copied().expect("a 3D key");
        let settle = |earth: &mut Earth| {
            for k in 0..200 {
                earth.step(k as f64 / 60.0, 1.0 / 60.0);
            }
        };
        assert!(!earth.in_3d());
        stage.click(key.center(), PointerButton::Primary, &mut |ctx| {
            egui::CentralPanel::default().frame(Frame::none()).show(ctx, |ui| view(ui, &mut earth, rt.handle()));
        });
        assert!(earth.in_3d(), "the 3D key did nothing");
        settle(&mut earth);
        assert!((earth.tilt.pitch - model::TILT_3D).abs() < 1e-3, "{:?}", earth.tilt);
        // (Standing already: their rise has its own test.)
        let _ = stage.frames(1, &mut |ctx| crate::earth_buildings::tests::rose(ctx, 60.0));
        for (look, name) in [(Look::Holo, "panel_earth_3d"), (Look::Satellite, "panel_earth_3d_photo")] {
            earth.set_look(look);
            let frame = draw(&mut stage, &mut earth, rt.handle(), 3);
            clean(&frame);
            assert!(earth.houses, "{look:?}: no house in 3D");
            stage.raster(&frame).save(name);
        }
        // Again: straight down, north up.
        stage.click(key.center(), PointerButton::Primary, &mut |ctx| {
            egui::CentralPanel::default().frame(Frame::none()).show(ctx, |ui| view(ui, &mut earth, rt.handle()));
        });
        assert!(!earth.in_3d(), "the 3D key does not stand the camera up");
        settle(&mut earth);
        assert!(earth.tilt.pitch.abs() < 1e-3 && earth.tilt.heading.abs() < 1e-3, "{:?}", earth.tilt);
    }

    /// Leaned back, the view keeps its angle at every height (Sir, 2026-12-03: "when i am at an
    /// angle and i zoom out it goes back to normal and when i zoom back in it goes back to the
    /// angle i had"). The lean faded out between 1000 and 1450 km, where the globe could not lean.
    #[test]
    fn zooming_keeps_the_angle() {
        let map = Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 620.0));
        let tilt = Tilt { pitch: model::TILT_3D, heading: 0.7 };
        for alt in [400.0, 1_200.0, 1_600.0, 5_000.0, model::HOME_ALT_KM, 40_000.0] {
            let geo = Geo::new(crate::earth::Camera { lat: 35.68, lon: 139.69, alt }, tilt, map);
            assert!((geo.flat.pitch - model::TILT_3D).abs() < 1e-9 && (geo.flat.heading - 0.7).abs() < 1e-9, "{alt} km: the map leans {:.2} turned {:.2}", geo.flat.pitch, geo.flat.heading);
            assert!(geo.globe.pitch == geo.flat.pitch && geo.globe.heading == geo.flat.heading, "{alt} km: the globe leans {:.2} turned {:.2}", geo.globe.pitch, geo.globe.heading);
            let (lat, lon) = geo.at(map.center()).expect("ground in the middle");
            assert!((lat - 35.68).abs() < 1e-6 && model::wrap_lon(lon - 139.69).abs() < 1e-6, "{alt} km: {lat},{lon} in the middle");
        }
        // Leaned back over the globe: its horizon, and space above it.
        let _look = crate::holo_theme::look_for_pictures();
        let rt = runtime();
        let (cam, lean) = (crate::earth::Camera { lat: 35.68, lon: 139.69, alt: 6_000.0 }, Tilt { pitch: model::TILT_3D, heading: 0.5 });
        let mut earth = Earth::demo();
        (earth.cam, earth.tilt) = (cam, lean);
        let mut stage = stage(vec2(900.0, 620.0));
        let frame = draw(&mut stage, &mut earth, rt.handle(), 3);
        clean(&frame);
        stage.raster(&frame).save("panel_earth_leaned_globe");
        let geo = Geo::new(cam, lean, map);
        assert!(geo.at(pos2(450.0, 20.0)).is_none() && geo.at(pos2(450.0, 600.0)).is_some(), "no horizon across the view");
    }

    /// His tools on the map (2026-12-03): the north needle while the map is turned, his saved
    /// places' pins, a measured path with its length, a route flown with its plane, the search
    /// field; then the right-click menu over it all.
    #[test]
    fn the_needle_pins_path_plane_search_and_menu() {
        let _look = crate::holo_theme::look_for_pictures();
        let rt = runtime();
        let mut earth = Earth::demo();
        earth.motion = None;
        earth.tilt = Tilt { pitch: 0.0, heading: 0.6 };
        earth.saved = vec![model::Marker { name: "cabin".into(), lat: 46.6, lon: 8.0 }, model::Marker { name: "office".into(), lat: 48.1, lon: 11.6 }];
        earth.path = vec![(45.5, 6.5), (46.9, 9.4), (48.3, 7.8)];
        // (Halfway along, however long the stage has run: the camera rides on the route.)
        let mut journey = model::Journey::new((45.8, 5.5), (48.6, 12.5));
        (journey.alt, journey.secs, journey.start) = (1_400.0, 1e9, Some(-0.5e9));
        earth.journey = Some(journey);
        let mut stage = stage(vec2(1180.0, 720.0));
        let frame = draw(&mut stage, &mut earth, rt.handle(), 3);
        clean(&frame);
        stage.raster(&frame).save("panel_earth_tools");
        assert!(earth.journey.is_some() && (earth.cam.lat - 47.3).abs() < 1.0, "the camera rides the route: {:?}", earth.cam);
        for text in ["CABIN", "OFFICE", "FIND A PLACE"] {
            assert!(!frame.find_text(text).is_empty(), "{text}:\n{}", frame.all_text());
        }
        assert!(frame.all_text().lines().any(|t| t.trim_end().ends_with(" KM")), "the path's length:\n{}", frame.all_text());
        earth.menu = Some(([700.0, 300.0], (47.2, 9.6)));
        let frame = draw(&mut stage, &mut earth, rt.handle(), 2);
        stage.raster(&frame).save("panel_earth_menu");
        for text in MENU {
            assert!(!frame.find_text(text).is_empty(), "{text}:\n{}", frame.all_text());
        }
    }

    /// A plane flying north points to the map's north, wherever that stands on the screen: the
    /// icons took the track as the screen's up, so on a turned map they flew sideways.
    #[test]
    fn planes_point_along_their_track_on_a_turned_map() {
        let map = Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 620.0));
        for (heading, alt) in [(0.0, 400.0), (0.6, 400.0), (-1.2, 2_000.0), (0.6, 8_000.0)] {
            let proj = Geo::new(Camera { lat: 48.0, lon: 9.0, alt }, Tilt { pitch: 0.0, heading }, map).proj();
            for track in [0.0, 90.0, 225.0] {
                let off = (proj.track((48.0, 9.0), track) as f64 - (track - heading.to_degrees()) + 180.0).rem_euclid(360.0) - 180.0;
                assert!(off.abs() < 1.0, "{alt} km turned {heading}: a track of {track} degrees drawn {off:.1} off");
            }
        }
    }

    /// The hologram's ground from a town's outline down to its houses: the streets by rank, the
    /// river and the lake, the streets' names clear of each other and of the keys, the credit; the
    /// photo shows its own streets.
    #[test]
    fn the_hologram_draws_a_towns_streets_water_and_names() {
        let _look = crate::holo_theme::look_for_pictures();
        let rt = runtime();
        let _town = crate::earth_buildings::tests::stand_in(48.0, 9.0, 2_500);
        let mut earth = Earth::demo();
        let mut stage = stage(vec2(900.0, 620.0));
        let names = ["HAUPTSTRASSE", "BAHNHOFSTRASSE", "LINDENALLEE", "GARTENWEG", "AM MARKT", "SCHULSTRASSE"];
        for (alt, picture) in [(2.5, "panel_earth_streets"), (0.6, "panel_earth_streets_near")] {
            earth.cam = crate::earth::Camera { lat: 48.0, lon: 9.0, alt };
            earth.set_look(Look::Holo);
            let frame = draw(&mut stage, &mut earth, rt.handle(), 3);
            clean(&frame);
            stage.raster(&frame).save(picture);
            assert!(earth.ground, "{alt} km: no street on the hologram");
            assert!(!frame.find_text("OpenFreeMap").is_empty(), "{alt} km: no credit:\n{}", frame.all_text());
            assert!(names.iter().any(|n| !frame.find_text(n).is_empty()), "{alt} km: no street's name:\n{}", frame.all_text());
            // Each name once.
            assert!(names.iter().all(|n| frame.find_text(n).len() <= 1), "{alt} km: a name twice:\n{}", frame.all_text());
        }
        earth.set_look(Look::Satellite);
        let _ = draw(&mut stage, &mut earth, rt.handle(), 2);
        assert!(!earth.ground, "the photo shows its own streets");
        // Up where a town is a speck, none.
        earth.set_look(Look::Holo);
        earth.cam.alt = 400.0;
        let _ = draw(&mut stage, &mut earth, rt.handle(), 2);
        assert!(!earth.ground, "streets at 400 km");
    }

    fn runtime() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread().build().expect("a runtime")
    }

    fn clean(frame: &visual::Frame) {
        assert_eq!(visual::clipped_text(frame), Vec::<String>::new());
        assert_eq!(visual::text_over_text(frame), Vec::<String>::new());
        assert_eq!(visual::pictographs(frame), Vec::<String>::new());
    }

    #[test]
    fn the_globe_with_its_cards_layers_and_controls() {
        let _look = crate::holo_theme::look_for_pictures();
        let rt = runtime();
        let mut earth = Earth::demo();
        let mut stage = stage(vec2(1180.0, 720.0));
        let frame = draw(&mut stage, &mut earth, rt.handle(), 4);
        clean(&frame);
        for shown in ["UTC", "28.0000, -78.0000", "12 742 km", "UNITED STATES", "DEMO DATA", "M4.5\u{2013}5.2", "ODALYS-26", "POLO-26", "FAY-26", "5.2", "ISS", "Globe: NASA GIBS"] {
            assert!(!frame.find_text(shown).is_empty(), "{shown} is not on the Earth:\n{}", frame.all_text());
        }
        // The globe is drawn as light on glass: its limb is lit, its middle is dark glass (never
        // a ball filled with the theme's colour), the corner beyond it is space.
        let canvas = stage.raster(&frame);
        canvas.save("panel_earth");
        let limb = canvas.brightness(Rect::from_center_size(pos2(303.0, 346.0), vec2(20.0, 60.0)));
        let middle = canvas.brightness(Rect::from_center_size(pos2(590.0, 330.0), vec2(80.0, 80.0)));
        let corner = canvas.brightness(Rect::from_min_size(pos2(4.0, 300.0), vec2(30.0, 30.0)));
        assert!(limb > corner + 20.0 && middle < limb * 0.6, "limb {limb}, glass {middle}, space {corner}");
        assert!(frame.mesh_vertices > 600, "the rim, the aurora and the rings are meshes");
    }

    /// "How far is London?": the great circle in the accent between its two named ends with its
    /// length halfway, on the globe and on the flat map.
    #[test]
    fn a_distance_is_drawn_end_to_end_with_its_length() {
        let _look = crate::holo_theme::look_for_pictures();
        let rt = runtime();
        for (to, at, picture) in [("London", (51.5072, -0.1276), "panel_earth_distance"), ("Philadelphia", (39.9526, -75.1652), "panel_earth_distance_near")] {
            let mut earth = Earth::demo();
            let home = (40.7128, -74.006);
            let km = model::haversine_km(home, at);
            earth.measured = Some(model::Measured { from: home, to: at, from_name: "Home".into(), to_name: to.into(), km });
            earth.marker = None; // as `measure` leaves it: the line, not a marker
            earth.home = Some(home);
            let (lat, lon) = model::great_circle(home, at, 0.5);
            earth.cam = crate::earth::Camera { lat, lon, alt: (km * 1.6).clamp(20.0, model::HOME_ALT_KM) };
            earth.motion = None;
            let mut stage = stage(vec2(1180.0, 720.0));
            let frame = draw(&mut stage, &mut earth, rt.handle(), 4);
            clean(&frame);
            for shown in ["HOME".to_string(), to.to_uppercase(), format!("{} KM", model::group_digits(km.round() as i64))] {
                assert_eq!(frame.find_text(&shown).len(), 1, "{shown} once on the {picture}:\n{}", frame.all_text());
            }
            stage.raster(&frame).save(picture);
        }
    }

    /// "Show the wind", "show the world clocks": streaks of light drifting with the wind over the
    /// globe, and each city's own time beside its dial (none for the cities behind it).
    #[test]
    fn the_wind_and_the_world_clocks_over_the_globe() {
        let _look = crate::holo_theme::look_for_pictures();
        let rt = runtime();
        let mut earth = Earth::demo();
        let mut stage = stage(vec2(1180.0, 720.0));
        let calm = draw(&mut stage, &mut earth, rt.handle(), 4).mesh_vertices;
        (earth.readings.wind, earth.readings.clocks) = (true, true);
        let frame = draw(&mut stage, &mut earth, rt.handle(), 90);
        clean(&frame);
        assert!(frame.mesh_vertices > calm + 2_000, "no streaks: {calm} -> {} vertices", frame.mesh_vertices);
        // (New York's own dial steps back behind its marker; Mexico City's stands free.)
        assert_eq!(frame.find_text("MEXICO CITY").len(), 1, "Mexico City's time:\n{}", frame.all_text());
        assert!(frame.find_text("TOKYO").is_empty(), "Tokyo is behind the globe");
        stage.raster(&frame).save("panel_earth_wind_clocks");
    }

    /// "What's the weather there tomorrow?": the place's next days on a card beside its marker, the
    /// temperatures across the flat map around it; another place marked, the card steps back.
    #[test]
    fn a_forecast_card_beside_its_place_among_the_temperatures() {
        let _look = crate::holo_theme::look_for_pictures();
        let rt = runtime();
        let mut earth = Earth::demo();
        let (lat, lon) = (35.6762, 139.6503);
        let days = crate::earth_weather::demo_forecast(chrono::Local::now().date_naive()).into_iter().take(3).collect();
        earth.readings.forecast = Some(crate::earth_weather::Forecast { place: "Tokyo".into(), lat, lon, days });
        earth.readings.temps = true;
        earth.marker = Some(crate::earth::Marker { name: "Tokyo".into(), lat, lon });
        earth.cam = crate::earth::Camera { lat, lon, alt: 900.0 };
        earth.motion = None;
        let mut stage = stage(vec2(1180.0, 720.0));
        let frame = draw(&mut stage, &mut earth, rt.handle(), 4);
        clean(&frame);
        assert_eq!(frame.find_text("FORECAST \u{b7} TOKYO").len(), 1, "the card:\n{}", frame.all_text());
        assert!(frame.find_text("\u{b0}").len() > 8, "the card's days and the figures around:\n{}", frame.all_text());
        stage.raster(&frame).save("panel_earth_forecast");
        earth.marker = Some(crate::earth::Marker { name: "Musterstadt".into(), lat: 34.7, lon: 135.5 });
        let frame = draw(&mut stage, &mut earth, rt.handle(), 2);
        assert!(frame.find_text("FORECAST").is_empty(), "a card beside another place");
    }

    #[test]
    fn the_area_drawer_under_the_flat_map_on_a_small_block() {
        let rt = runtime();
        let mut earth = Earth::demo();
        earth.begin_area((40.7128, -74.006), model::DEFAULT_RADIUS_KM);
        earth.cam = earth.target();
        earth.motion = None;
        earth.area.as_mut().expect("the query").results = Some(Vec::new());
        assert!(earth.cam.alt < model::FLAT_FULL_KM, "the area is shown on the flat map");
        let mut stage = stage(vec2(700.0, 460.0));
        let frame = draw(&mut stage, &mut earth, rt.handle(), 4);
        clean(&frame);
        for shown in ["0 - 500 KM - 7 D", "\u{2014}", "UTC", "New York", "18.1 \u{b0}C", "06:58", "19:10", "km"] {
            assert!(!frame.find_text(shown).is_empty(), "{shown} is not on the Earth:\n{}", frame.all_text());
        }
        // The drawer's close key closes the query.
        let head = frame.find_text("0 - 500 KM - 7 D")[0];
        let frame = stage.click(pos2(700.0 - 14.0, head.center().y), PointerButton::Primary, &mut |ctx| {
            egui::CentralPanel::default().frame(Frame::none()).show(ctx, |ui| view(ui, &mut earth, rt.handle()));
        });
        assert!(earth.area.is_none(), "the drawer stays open");
        assert!(frame.find_text("0 - 500 KM - 7 D").is_empty());
        clean(&frame);
    }

    #[test]
    fn a_drag_turns_the_globe_and_the_buttons_switch_layers() {
        let rt = runtime();
        let mut earth = Earth::demo();
        let mut stage = stage(vec2(1180.0, 720.0));
        draw(&mut stage, &mut earth, rt.handle(), 2);
        let before = earth.cam;
        stage.drag(pos2(560.0, 330.0), vec2(160.0, 0.0), 8, &mut |ctx| {
            egui::CentralPanel::default().frame(Frame::none()).show(ctx, |ui| view(ui, &mut earth, rt.handle()));
        });
        assert!(earth.cam.lon < before.lon - 10.0, "dragged east, the view turns west: {} -> {}", before.lon, earth.cam.lon);
        assert!((earth.cam.lat - before.lat).abs() < 1.0);
        // The flights key switches the flights on.
        let column = controls_layout(Rect::from_min_size(pos2(0.0, 0.0), vec2(1180.0, 640.0)), false);
        let (_, flights) = column.buttons.iter().find(|(c, _)| *c == Control::Layer(Layer::Flights)).copied().expect("a flights key");
        assert!(!earth.layers.flights);
        let frame = stage.click(flights.center(), PointerButton::Primary, &mut |ctx| {
            egui::CentralPanel::default().frame(Frame::none()).show(ctx, |ui| view(ui, &mut earth, rt.handle()));
        });
        assert!(earth.layers.flights, "the flights key did nothing");
        assert!(!frame.find_text("Flights: OpenSky Network").is_empty(), "the credit, whole on one line");
        // The photo globe is the default: its key switches to the hologram.
        let (_, satellite) = column.buttons.iter().find(|(c, _)| *c == Control::Satellite).copied().expect("a satellite key");
        assert_eq!(earth.look, Look::Satellite);
        stage.click(satellite.center(), PointerButton::Primary, &mut |ctx| {
            egui::CentralPanel::default().frame(Frame::none()).show(ctx, |ui| view(ui, &mut earth, rt.handle()));
        });
        assert_eq!(earth.look, Look::Holo);
        // The radar key switches the rain radar on (its credit shows).
        let (_, radar) = column.buttons.iter().find(|(c, _)| *c == Control::Overlay(Overlay::Radar)).copied().expect("a radar key");
        let frame = stage.click(radar.center(), PointerButton::Primary, &mut |ctx| {
            egui::CentralPanel::default().frame(Frame::none()).show(ctx, |ui| view(ui, &mut earth, rt.handle()));
        });
        assert!(earth.overlays.radar, "the radar key did nothing");
        assert!(!frame.find_text("Radar: RainViewer").is_empty());
        clean(&frame);
    }

    /// The keys move the map as a map's do (the arrows pan, plus zooms in, T leans it into 3D,
    /// N turns north up, Home shows the whole globe), and the wheel zooms where it points.
    #[test]
    fn the_keys_and_the_wheel_move_the_map_as_a_maps_do() {
        let rt = runtime();
        let mut earth = Earth::demo();
        earth.motion = None;
        earth.cam = Camera { lat: 52.5, lon: 13.4, alt: 300.0 };
        earth.home = Some((52.52, 13.405));
        let mut stage = stage(vec2(1180.0, 720.0));
        let frames = |stage: &mut Stage, earth: &mut Earth, n: usize| {
            stage.frames(n, &mut |ctx| {
                egui::CentralPanel::default().frame(Frame::none()).show(ctx, |ui| view(ui, earth, rt.handle()));
            })
        };
        let frame = frames(&mut stage, &mut earth, 2);
        assert!(!frame.find_text("HOME").is_empty(), "his home is marked where it is in view");
        let start = earth.cam;
        stage.key(egui::Key::ArrowLeft, true);
        frames(&mut stage, &mut earth, 30);
        stage.key(egui::Key::ArrowLeft, false);
        frames(&mut stage, &mut earth, 2);
        assert!(earth.cam.lon < start.lon - 0.5 && (earth.cam.lat - start.lat).abs() < 0.1, "the left arrow looks west: {start:?} -> {:?}", earth.cam);
        stage.key(egui::Key::Plus, true);
        frames(&mut stage, &mut earth, 1);
        stage.key(egui::Key::Plus, false);
        frames(&mut stage, &mut earth, 60);
        assert!((earth.cam.alt - start.alt / model::ZOOM_STEP).abs() < 1.0, "plus zooms in a step: {}", earth.cam.alt);
        let before = earth.cam;
        stage.scroll(pos2(760.0, 330.0), vec2(0.0, 50.0));
        frames(&mut stage, &mut earth, 60);
        assert!(earth.cam.alt < before.alt * 0.75 && earth.cam.lon > before.lon + 0.05, "the wheel zooms in towards the pointer, east of the middle: {before:?} -> {:?}", earth.cam);
        // A right-click opens the menu at the spot; its first key flies there.
        let menu = stage.click(pos2(760.0, 330.0), egui::PointerButton::Secondary, &mut |ctx| {
            egui::CentralPanel::default().frame(Frame::none()).show(ctx, |ui| view(ui, &mut earth, rt.handle()));
        });
        let (_, spot) = earth.menu.expect("a right-click opens the menu");
        for item in ["FLY HERE", "HOW FAR FROM HOME", "LOCAL TIME", "WEATHER", "SAVE THIS PLACE"] {
            assert!(!menu.find_text(item).is_empty(), "{item} is not in the menu:\n{}", menu.all_text());
        }
        assert!(menu.find_text("CLEAR THE PATH").is_empty(), "no path to clear");
        stage.click(menu.find_text("FLY HERE")[0].center(), egui::PointerButton::Primary, &mut |ctx| {
            egui::CentralPanel::default().frame(Frame::none()).show(ctx, |ui| view(ui, &mut earth, rt.handle()));
        });
        let to = earth.target();
        assert!(earth.menu.is_none() && (to.lat - spot.0).abs() < 1e-6 && (to.lon - spot.1).abs() < 1e-6 && to.alt < before.alt, "FLY HERE: {spot:?} -> {to:?}");
        frames(&mut stage, &mut earth, 120);
        // Shift + right-click: a path, its length beside its last point; Esc clears it.
        stage.modifiers = egui::Modifiers::SHIFT;
        for at in [pos2(520.0, 300.0), pos2(700.0, 420.0), pos2(880.0, 300.0)] {
            stage.click(at, egui::PointerButton::Secondary, &mut |ctx| {
                egui::CentralPanel::default().frame(Frame::none()).show(ctx, |ui| view(ui, &mut earth, rt.handle()));
            });
        }
        stage.modifiers = egui::Modifiers::NONE;
        assert!(earth.path.len() == 3 && earth.menu.is_none(), "{:?} {:?}", earth.path, earth.menu);
        let km: f64 = earth.path.windows(2).map(|w| model::haversine_km(w[0], w[1])).sum();
        let frame = frames(&mut stage, &mut earth, 2);
        let length = if km < 10.0 { format!("{km:.1} KM") } else { format!("{} KM", model::group_digits(km.round() as i64)) };
        assert!(!frame.find_text(&length).is_empty(), "no {length} beside the path:\n{}", frame.all_text());
        stage.key(egui::Key::Escape, true);
        frames(&mut stage, &mut earth, 1);
        stage.key(egui::Key::Escape, false);
        assert!(earth.path.is_empty(), "Esc clears the path");
        stage.key(egui::Key::T, true);
        frames(&mut stage, &mut earth, 1);
        stage.key(egui::Key::T, false);
        assert!(earth.in_3d(), "T leans the map into 3D");
        frames(&mut stage, &mut earth, 120);
        (earth.tilt.heading, earth.tilt_to) = (1.0, None);
        stage.key(egui::Key::N, true);
        frames(&mut stage, &mut earth, 1);
        stage.key(egui::Key::N, false);
        frames(&mut stage, &mut earth, 90);
        assert!(earth.tilt.heading.abs() < 1e-3 && earth.in_3d(), "N turns north up and stays in 3D: {:?}", earth.tilt);
        stage.key(egui::Key::Home, true);
        frames(&mut stage, &mut earth, 1);
        stage.key(egui::Key::Home, false);
        assert!(earth.target().alt >= model::HOME_ALT_KM * 0.99, "Home shows the whole globe: {:?}", earth.target());
    }

    /// The theme the test found, back however it ends.
    struct ThemeBack(String);

    impl Drop for ThemeBack {
        fn drop(&mut self) {
            crate::theme_store::follow(&self.0);
            crate::holo_theme::finish_fade();
        }
    }

    /// The verifier's colour check on the globe (every layer on) and on the flat map (an area,
    /// its results and the flights) in the theme on screen.
    fn off_theme(label: &str, rt: &Handle) -> Vec<String> {
        let palette = crate::holo_theme::current();
        let mut earth = Earth::demo();
        earth.layers.set(Layer::Flights, true);
        let mut stage = stage(vec2(1000.0, 640.0));
        let mut findings = visual::off_theme(&draw(&mut stage, &mut earth, rt, 2), label, &palette);
        earth.begin_area((40.7128, -74.006), model::DEFAULT_RADIUS_KM);
        earth.cam = earth.target();
        earth.motion = None;
        earth.layers.set(Layer::Flights, true);
        // (Every quake of the demo as the area's, for rows in the drawer.)
        let found = earth.local_area((40.7128, -74.006), 20_000.0);
        earth.area.as_mut().expect("the query").results = Some(found);
        findings.extend(visual::off_theme(&draw(&mut stage, &mut earth, rt, 2), label, &palette));
        findings
    }

    #[test]
    fn every_outline_and_mesh_keeps_to_the_theme() {
        let _theme = crate::holo_theme::test_lock();
        let _back = ThemeBack(crate::holo_theme::active_name());
        let rt = runtime();
        let mut findings = Vec::new();
        for (name, label) in visual::themes() {
            crate::theme_store::follow(&name);
            crate::holo_theme::finish_fade();
            findings.extend(off_theme(&label, rt.handle()));
        }
        assert_eq!(findings, Vec::<String>::new());
    }

    #[test]
    fn layouts_keep_the_map_the_drawer_and_the_controls_apart() {
        let full = Rect::from_min_size(pos2(0.0, 0.0), vec2(700.0, 460.0));
        let lay = Layout::new(full, true, 24.0);
        let drawer = lay.drawer.expect("a drawer");
        assert!(lay.map.bottom() < drawer.top() && drawer.bottom() < lay.credits.top());
        assert!(lay.map.height() >= 250.0, "{:?}", lay.map);
        assert_eq!(Layout::new(full, false, 24.0).drawer, None);
        // A short map gets two columns of keys, each inside the map (the north needle too).
        for map in [lay.map, Rect::from_min_size(pos2(0.0, 0.0), vec2(300.0, 150.0)), Rect::from_min_size(pos2(0.0, 0.0), vec2(1180.0, 690.0))] {
            let c = controls_layout(map, true);
            assert_eq!(c.buttons.len(), CONTROLS.len());
            let needle = c.needle.expect("a needle while turned");
            assert!(map.contains_rect(needle) && c.area.contains_rect(needle), "{needle:?} outside {map:?}");
            for (i, (_, a)) in c.buttons.iter().enumerate() {
                assert!(map.contains_rect(*a), "{a:?} outside {map:?}");
                assert!(!a.intersects(needle), "{a:?} on the needle");
                for (_, b) in &c.buttons[i + 1..] {
                    assert!(!a.intersects(*b), "{a:?} on {b:?}");
                }
            }
            assert_eq!(controls_layout(map, false).needle, None);
        }
        assert!(controls_layout(Rect::from_min_size(pos2(0.0, 0.0), vec2(300.0, 150.0)), false).area.width() > 50.0, "two columns");
    }

    #[test]
    fn lines_break_behind_the_globe_and_across_the_flat_map_edge() {
        let g = GlobeView::new(0.0, 0.0, model::HOME_ALT_KM, 700.0, (400.0, 300.0));
        let equator: Vec<(f64, f64)> = (0..=72).map(|k| (0.0, -180.0 + 5.0 * k as f64)).collect();
        let runs = Proj::Globe(g).runs(&equator);
        assert_eq!(runs.len(), 1, "only the front half shows");
        let flat = FlatView::new(0.0, 179.0, 1_000.0, 700.0, (400.0, 300.0));
        let line = [(0.0, 170.0), (0.0, 175.0), (0.0, 179.5), (0.0, -179.5), (0.0, -175.0)];
        let runs = Proj::Flat(flat).runs(&line);
        assert_eq!(runs.len(), 1, "the date line is not an edge of the flat map around it");
        assert!(runs[0].windows(2).all(|w| w[1].x > w[0].x));
        assert_eq!(densify(&[(0.0, 0.0), (0.0, 10.0)], 5).len(), 6);
    }
}
