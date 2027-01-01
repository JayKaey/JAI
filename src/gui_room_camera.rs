//! Room camera's window: what he sees, what he makes of it drawn over it, what happened, and
//! Sir's gestures (`gestures`). And the card that shows his hand while it steers the PC. Both
//! draw apart from the board. He watches just the same while neither is there.
#[path = "gui_room_gestures.rs"]
mod gestures;

use crate::{
    holo::{self, polar, Face, Light},
    holo_motion::{ease_out_cubic, phase},
    holo_ui as hud,
    room_camera::{self as camera, Deed, Doing, Hand, Reading, Setup, FRONT, ROOM},
    tools::ToolContext,
    vault::Vault,
};
use eframe::egui::{self, pos2, vec2, Align2, Color32, ColorImage, Painter, Pos2, Rect, RichText, Sense, TextureHandle, Ui, ViewportId};
use serde_json::{json, Value};
use std::{
    f32::consts::TAU,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::runtime::Handle;

static PANEL: Mutex<Option<Panel>> = Mutex::new(None);


fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

struct Panel {
    saved: Setup,
    address: String,
    username: String,
    password: String,
    hd: bool,
    usb: Option<String>,
    names: Vec<String>,
    name: String,
    target: String,
    message: String,
    screens: [Screen; 2],
    /// The page of his gestures, in the place of the pictures.
    editor: Option<gestures::Editor>,
}

/// One camera's part of the window: its picture, and the lines over it, each on its way to where
/// the last look saw it.
#[derive(Default)]
struct Screen {
    texture: Option<(Arc<ColorImage>, TextureHandle)>,
    lines: Vec<Pos2>,
    /// The seconds left before the photo.
    photo: Option<f32>,
}

impl Panel {
    fn new(vault: &Vault) -> Self {
        let saved = Setup::load(vault);
        let tapo = saved.tapo.as_ref();
        Self {
            address: tapo.map(|t| t.ip.to_string()).unwrap_or_default(),
            username: tapo.map(|t| t.user.clone()).unwrap_or_default(),
            password: String::new(),
            hd: tapo.is_some_and(|t| t.hd),
            usb: saved.usb.clone(),
            saved,
            names: camera::profiles(vault),
            name: String::new(),
            target: String::new(),
            message: String::new(),
            screens: Default::default(),
            editor: None,
        }
    }

    fn save(&mut self, vault: &Vault) -> Result<(), String> {
        if crate::smart_home::guarded() {
            return Err(crate::tools::NOT_CARRIED_OUT.into());
        }
        let tapo = if self.address.trim().is_empty() {
            if !self.username.is_empty() || !self.password.is_empty() {
                return Err("Enter the Tapo IP or clear its account.".into());
            }
            None
        } else {
            Some(self.saved.camera(&self.address, &self.username, &self.password, self.hd)?)
        };
        camera::set(vault, |setup| (setup.tapo, setup.usb) = (tapo, self.usb.clone()))?;
        self.saved = Setup::load(vault);
        self.password.clear();
        Ok(())
    }

    fn draw(&mut self, ui: &mut Ui, vault: &Vault, preview: Option<camera::Preview>) -> Option<Value> {
        if let Some(editor) = &mut self.editor {
            let order = editor.draw(ui, preview.as_ref(), &mut self.screens);
            if editor.done {
                self.editor = None;
            }
            return order;
        }
        match preview {
            Some(preview) => self.live(ui, vault, preview),
            None => self.resting(ui, vault),
        }
    }

    /// He is not watching: how to have him do it.
    fn resting(&mut self, ui: &mut Ui, vault: &Vault) -> Option<Value> {
        let devices = crate::camera_feed::devices();
        // (The only webcam there is, unless a Tapo is to do it alone.)
        if let ([only], true) = (devices.as_slice(), self.usb.is_none() && self.address.trim().is_empty()) {
            self.usb = Some(only.clone());
        }
        let mut order = None;
        ui.horizontal_wrapped(|ui| {
            if hud::key_on(ui, "Start watching", true).clicked() {
                // (What was typed here counts, saved or not.)
                self.message = self.save(vault).err().unwrap_or_default();
                if self.message.is_empty() {
                    order = Some(json!({"action":"watch"}));
                }
            }
            self.gestures(ui);
            super::muted(ui, "He watches until you tell him to stop, with this window closed too.");
        });
        if !self.message.is_empty() {
            ui.label(&self.message);
        }
        ui.add_space(6.);
        self.cameras(ui, vault, &devices).or(self.faces(ui)).or(order)
    }

    fn gestures(&mut self, ui: &mut Ui) {
        if hud::key(ui, "My gestures").on_hover_text("See, change and add what your hands do.").clicked() {
            self.editor = Some(gestures::Editor::new());
        }
    }

    fn cameras(&mut self, ui: &mut Ui, vault: &Vault, devices: &[String]) -> Option<Value> {
        let mut order = None;
        hud::titled_plate(ui, "Webcam", "01  /  FRONT", |ui| {
            ui.horizontal_wrapped(|ui| {
                hud::Picker::from_id_salt("front_camera").width((ui.available_width() - 100.).clamp(150., 360.)).selected_text(self.usb.as_deref().unwrap_or("No webcam")).show_ui(ui, |ui| {
                    if hud::device(ui, "No webcam", self.usb.is_none()).clicked() {
                        self.usb = None;
                    }
                    for name in devices {
                        if hud::device(ui, name, self.usb.as_ref() == Some(name)).clicked() {
                            self.usb = Some(name.clone());
                        }
                    }
                });
                if hud::key(ui, "Refresh").clicked() && !crate::smart_home::guarded() {
                    crate::camera_feed::refresh_devices();
                }
            });
            if cfg!(target_os = "linux") {
                super::muted(ui, format!("Discord and other programs can use it at the same time, as \"{}\".", crate::camera_feed::SHARED));
                if hud::key(ui, "Share with other programs").on_hover_text("Set up once, with your password.").clicked() {
                    order = Some(json!({"action":"share"}));
                }
            }
        });
        hud::titled_plate(ui, "Tapo camera", "02  /  ROOM", |ui| {
            super::muted(ui, "Optional. In the Tapo app, open Advanced Settings and create a Camera Account.");
            ui.columns(2, |cols| {
                let width = cols[0].available_width().min(300.);
                cols[0].label("Local camera IP");
                let address = hud::slot(&mut cols[0], egui::TextEdit::singleline(&mut self.address).hint_text("192.168.10.8").desired_width(width));
                cols[1].label("Camera username");
                let user = hud::slot(&mut cols[1], egui::TextEdit::singleline(&mut self.username).desired_width(width));
                if address.changed() || user.changed() {
                    self.password.clear();
                }
            });
            let stored = self.saved.tapo.as_ref().is_some_and(|t| t.ip.to_string() == self.address && t.user == self.username);
            ui.label("Camera password");
            super::integrations::secret_field(ui, &mut self.password, stored);
            ui.horizontal_wrapped(|ui| {
                hud::toggle(ui, &mut self.hd, "High resolution");
                if hud::key(ui, "Clear Tapo").clicked() {
                    self.address.clear();
                    self.username.clear();
                    self.password.clear();
                    self.hd = false;
                }
            });
        });
        ui.horizontal_wrapped(|ui| {
            if hud::key(ui, "Save cameras").clicked() {
                self.message = match self.save(vault) {
                    // (He looks through the new ones at once, if one is left.)
                    Ok(()) if camera::watching() => {
                        camera::end();
                        order = (self.saved.tapo.is_some() || self.saved.usb.is_some()).then(|| json!({"action":if self.saved.always { "watch" } else { "preview" }}));
                        if order.is_some() { String::new() } else { "Cameras saved.".into() }
                    }
                    Ok(()) => "Cameras saved.".into(),
                    Err(e) => e,
                };
            }
            if hud::key(ui, "Smart Home").clicked() {
                crate::gui::open_integrations(Some(crate::smart_home::TOOL));
            }
        });
        super::muted(ui, "The pictures stay on this PC and are never recorded. The first start fetches about 100 MB of vision models, and 670 MB more for putting what he sees into words.");
        order
    }

    /// The faces he knows.
    fn faces(&mut self, ui: &mut Ui) -> Option<Value> {
        let mut order = None;
        hud::head(ui, "Faces");
        ui.horizontal_wrapped(|ui| {
            if hud::key(ui, "Remember my face").clicked() {
                order = Some(json!({"action":"learn","target":"me"}));
            }
            hud::slot(ui, egui::TextEdit::singleline(&mut self.name).hint_text("Someone who agrees").desired_width(150.));
            if hud::key(ui, "Remember them").clicked() && !self.name.trim().is_empty() {
                order = Some(json!({"action":"learn","target":std::mem::take(&mut self.name)}));
            }
            for name in &self.names {
                if hud::key(ui, format!("Forget {name}")).clicked() {
                    order = Some(json!({"action":"unlearn","target":name}));
                }
            }
        });
        order
    }

    fn live(&mut self, ui: &mut Ui, vault: &Vault, preview: camera::Preview) -> Option<Value> {
        let mut order = None;
        ui.horizontal_wrapped(|ui| {
            if hud::key_on(ui, "Stop watching", true).clicked() {
                order = Some(json!({"action":"stop"}));
            }
            if hud::key(ui, "Hide").on_hover_text("He watches on.").clicked() {
                order = Some(json!({"action":"hide"}));
            }
            self.gestures(ui);
            ui.label(RichText::new(&preview.mode).font(holo::font(Face::Head, 15.)).color(holo::theme().accent()));
        });
        ui.add_space(5.);
        const COLUMN: f32 = 282.;
        if ui.available_width() >= 700. {
            ui.horizontal_top(|ui| {
                let width = ui.available_width() - COLUMN - 14.;
                ui.vertical(|ui| {
                    ui.set_width(width);
                    self.pictures(ui, &preview);
                });
                ui.add_space(6.);
                ui.vertical(|ui| {
                    ui.set_width(COLUMN);
                    readings(ui, &preview);
                });
            });
        } else {
            self.pictures(ui, &preview);
            readings(ui, &preview);
        }
        for line in [&preview.info, &self.message] {
            if !line.is_empty() {
                ui.label(line);
            }
        }
        if let Some(game) = camera::kept_out() {
            ui.label(RichText::new(format!("Your hands have no say while {game} is in front.")).color(holo::theme().accent()));
        } else if camera::cannot_tell() {
            ui.label(RichText::new("Several people are here, and I can't tell which one is you: nobody's hands steer.").color(holo::theme().accent()));
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 22.;
            let (mut always, mut hands, mut video) = (preview.always, !preview.hands_off, !preview.plays_on);

            let changed = hud::toggle(ui, &mut always, "Watch with this window closed").changed() | hud::toggle(ui, &mut hands, "My hands steer the PC").changed() | hud::toggle(ui, &mut video, "Pause my video when I leave").changed();
            if changed && !crate::smart_home::guarded() {
                let kept = camera::set(vault, |setup| (setup.always, setup.hands_off, setup.plays_on) = (always, !hands, !video));
                self.message = kept.err().unwrap_or_default();
            }
        });
        let found = hud::fold(ui, "find", "Find and follow", false, |ui| self.aim(ui, &preview)).flatten();
        let learnt = hud::fold(ui, "faces", "Faces he knows", false, |ui| self.faces(ui)).flatten();
        let devices = crate::camera_feed::devices();
        let chosen = hud::fold(ui, "cameras", "Cameras", false, |ui| self.cameras(ui, vault, &devices)).flatten();
        // (Beside a game this window takes what a slide show needs.)
        ui.ctx().request_repaint_after(Duration::from_millis(if camera::he_plays() { 150 } else { 33 }));
        order.or(found).or(learnt).or(chosen)
    }

    fn aim(&mut self, ui: &mut Ui, preview: &camera::Preview) -> Option<Value> {
        let mut order = None;
        ui.horizontal_wrapped(|ui| {
            hud::slot(ui, egui::TextEdit::singleline(&mut self.target).hint_text("Phone, mouse, person 2…").desired_width(170.));
            for (name, action) in [("Show me", "locate"), ("Follow", "follow"), ("Find", "find"), ("Last seen", "recall")] {
                if hud::key(ui, name).clicked() {
                    order = Some(json!({"action":action,"target":self.target}));
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            for direction in ["Left", "Right", "Up", "Down"] {
                if hud::key(ui, direction).clicked() {
                    order = Some(json!({"action":"aim","target":direction}));
                }
            }
            if hud::key(ui, "Follow me").clicked() {
                order = Some(json!({"action":"follow","target":"me"}));
            }
            if preview.mode != "Watching" && hud::key(ui, "Stop tracking").clicked() {
                order = Some(json!({"action":"manual"}));
            }
        });
        order
    }

    fn pictures(&mut self, ui: &mut Ui, preview: &camera::Preview) {
        let highlight = |side: usize| preview.highlight.as_ref().and_then(|(at, target)| (side == *at).then_some(target.as_str()));
        if let Some((side, at)) = preview.photo {
            if let Some(view) = &preview.views[side] {
                self.screens[side].photo = Some(at.saturating_duration_since(Instant::now()).as_secs_f32());
                self.screens[side].picture(ui, side, view, None, preview.reading);
                self.screens[side].photo = None;
            }
        } else if let Some((side, _)) = preview.highlight.as_ref().filter(|_| !preview.overview) {
            if let Some(view) = &preview.views[*side] {
                self.screens[*side].picture(ui, *side, view, highlight(*side), preview.reading);
            }
        } else if let ([Some(room), Some(front)], true) = (&preview.views, ui.available_width() >= 560.) {
            ui.columns(2, |cols| {
                for (side, view) in [(ROOM, room), (FRONT, front)] {
                    self.screens[side].picture(&mut cols[side], side, view, highlight(side), preview.reading);
                }
            });
        } else {
            for (side, view) in preview.views.iter().enumerate() {
                if let Some(view) = view {
                    self.screens[side].picture(ui, side, view, highlight(side), preview.reading);
                }
            }
        }
    }
}

/// How long since, as short as it gets: "just now", "42 min", "1:12 h".
fn since(ms: u64) -> String {
    match ms / 60_000 {
        0 => "just now".into(),
        m @ 1..=59 => format!("{m} min"),
        m => format!("{}:{:02} h", m / 60, m % 60),
    }
}

/// What he reads in the pictures, and what happened of late.
fn readings(ui: &mut Ui, preview: &camera::Preview) {
    let reading = preview.reading;
    let time = |ms: Option<u64>| ms.map(|ms| format!(" / {}", since(ms))).unwrap_or_default();
    let yes = |v: Option<bool>, on: &str, off: &str| v.map_or("\u{2014}".to_string(), |v| if v { on } else { off }.to_string());
    hud::titled_plate(ui, "Readings", if preview.always { "ALL THE TIME" } else { "WHILE OPEN" }, |ui| {
        super::row(ui, "You", match reading.present {
            Some(true) => format!("here{}", time(preview.here_for)),
            Some(false) => "not in view".into(),
            None => "looking".into(),
        });
        let sits = if reading.slouching == Some(true) { "slouching" } else { "sitting" };
        super::row(ui, "Posture", format!("{}{}", yes(reading.standing, "standing", sits), time(preview.posture_for.filter(|_| reading.standing.is_some()))));
        super::row(ui, "Headset", yes(reading.wearing, "on", "off"));
        super::row(ui, "Others", if preview.guests == 0 { "nobody".into() } else { preview.guests.to_string() });
        let hands: Vec<_> = preview.views.iter().flatten().max_by_key(|view| view.hands.len()).into_iter().flat_map(|view| &view.hands).collect();
        super::row(ui, "Hands", match (&preview.doing, hands.len()) {
            (Some(doing), _) => format!("steering / {}", mode(doing).0.to_lowercase()),
            (None, 0) => "\u{2014}".into(),
            (None, n) => format!("{n} / {} up", hands.iter().map(|hand| hand.fingers()).sum::<usize>()),
        });
    });
    hud::titled_plate(ui, "What happened", "LOG", |ui| {
        if preview.news.is_empty() {
            super::muted(ui, "Nothing yet.");
        }
        let t = holo::theme();
        let today = chrono::Local::now().date_naive();
        for (at, line) in preview.news.iter().take(6) {
            let clock = at.format(if at.date_naive() == today { "%H:%M" } else { "%a" }).to_string();
            let words = ui.painter().layout(line.clone(), holo::font(Face::Body, 13.), t.ink(), ui.available_width() - 46.);
            let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), words.size().y + 3.), Sense::hover());
            holo::text(ui.painter(), row.left_top() + vec2(0., 2.), Align2::LEFT_TOP, Face::Mono, &clock, 11., t.muted());
            ui.painter().galley(row.left_top() + vec2(46., 0.), words, t.ink());
        }
    });
}

/// What his hands do right now, and how they go on.
fn mode(doing: &Doing) -> (String, &'static str) {
    if let Some(why) = doing.unsure {
        return ("Whose hand?".into(), why);
    }
    if let (Some(Deed::Window | Deed::Size), Some(turns)) = (&doing.deed, camera::holds_view()) {
        return ("In your hand".into(), if turns { "Turn it, let go and it spins on" } else { "It goes where your hand goes" });
    }
    let (name, then) = match (&doing.deed, doing.step) {
        (Some(Deed::Pointer), _) => ("Pointer", "It follows your hand"),
        (Some(Deed::Window), _) => ("Window", "Open your fingers to let go"),
        (Some(Deed::Drag), _) => ("Drag", "Open your fingers to let go"),
        (Some(Deed::Size), _) => ("Size", "Apart or together"),
        (Some(Deed::Scroll), _) => ("Scroll", "Move up or down"),
        (Some(Deed::Volume), _) => ("Volume", "Move up or down"),
        (_, Some((done, of))) => return (format!("Step {done} of {of}"), "Go on"),
        _ => ("Ready", "Your hands steer the PC"),
    };
    (name.into(), then)
}

/// The lines of a body: shoulders, arms, trunk, legs (MediaPipe's numbers).
const BODY: [(usize, usize); 12] = [(11, 12), (11, 13), (13, 15), (12, 14), (14, 16), (11, 23), (12, 24), (23, 24), (23, 25), (25, 27), (24, 26), (26, 28)];

/// A hand as lines of light: the palm, and each finger, lit while it is up.
fn bones(light: &mut Light, points: &[Pos2], up: [bool; 5], colour: Color32, width: f32) {
    let t = holo::theme();
    let along = |line: &[usize]| line.iter().map(|i| points[*i]).collect::<Vec<Pos2>>();
    light.neon(&along(&[0, 5, 9, 13, 17]), true, width, holo::lit(t.ink(), 0.5), 0.25);
    for (finger, up) in up.into_iter().enumerate() {
        let root = 1 + finger * 4;
        let line = if finger == 0 { along(&[0, 1, 2, 3, 4]) } else { along(&[root, root + 1, root + 2, root + 3]) };
        if up {
            light.neon(&line, false, width * 1.3, holo::lit(colour, 0.95), 0.7);
            light.spark(points[root + 3], width * 2.6, holo::lit(t.hot(), 0.9));
            light.ring(points[root + 3], width * 3.4, width * 0.6, holo::lit(colour, 0.8));
        } else {
            light.strip(&line, false, width * 0.8, holo::lit(t.ink(), 0.4));
        }
    }
}

/// Lettering over the picture, on a plate of its own at the first of `spots` that is free.
fn label(p: &Painter, dst: Rect, words: &str, ink: Color32, taken: &mut Vec<Rect>, spots: impl Fn(egui::Vec2) -> Vec<Pos2>) -> Option<Rect> {
    let g = holo::galley_within(p, Face::Mono, words, 11., ink, (dst.width() - 10.).min(240.));
    let size = g.size() + vec2(8., 4.);
    let spot = spots(size).into_iter().map(|at| Rect::from_min_size(pos2(at.x.min(dst.right() - size.x).max(dst.left()), at.y), size)).find(|r| dst.contains_rect(*r) && !taken.iter().any(|b| b.intersects(*r)))?;
    p.rect_filled(spot, 0., holo::a(holo::theme().void(), 0.82));
    p.galley(spot.min + vec2(4., 2.), g, ink);
    taken.push(spot);
    Some(spot)
}

impl Screen {
    fn picture(&mut self, ui: &mut Ui, side: usize, view: &camera::View, highlight: Option<&str>, reading: Reading) {
        let title = if side == ROOM { "Room" } else { "Front" };
        let tag = match (&view.image, highlight) {
            (None, _) => "WAITING".to_string(),
            (_, Some(_)) => "LIVE  /  BEST VIEW".to_string(),
            _ => format!("LIVE  /  {} IN VIEW", view.marks.len()),
        };
        hud::titled_plate(ui, title, &tag, |ui| {
            let w = ui.available_width();
            let (area, _) = ui.allocate_exact_size(vec2(w, (w * 0.5625).clamp(95., 560.)), Sense::hover());
            let theme = holo::theme();
            ui.painter().rect_filled(area, 0., theme.void());
            let Some(frame) = view.image.as_ref() else {
                *self = Self::default();
                crate::holo_kit::empty(ui.painter(), area, &view.status, 1.);
                return;
            };
            let options = egui::TextureOptions::LINEAR;
            let (old, tex) = self.texture.get_or_insert_with(|| (frame.clone(), ui.ctx().load_texture(title, egui::ImageData::Color(frame.clone()), options)));
            if !Arc::ptr_eq(old, frame) {
                tex.set(egui::ImageData::Color(frame.clone()), options);
                *old = frame.clone();
            }
            let size = vec2(frame.width() as f32, frame.height() as f32);
            let dst = Rect::from_center_size(area.center(), size * (area.size() / size).min_elem());
            let unit = Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
            let p = ui.painter().with_clip_rect(dst.intersect(ui.clip_rect()));
            let transform = egui::emath::RectTransform::from_to(unit, dst);
            if let Some(left) = self.photo {
                // (Himself as in a mirror, and nothing drawn over him.)
                p.image(tex.id(), dst, Rect::from_min_max(pos2(1., 0.), pos2(0., 1.)), Color32::WHITE);
                holo::corner_ticks(&p, dst.shrink(5.), 14., holo::a(theme.ink(), 0.8));
                countdown(&p, dst, left);
                return;
            }
            if let Some(target) = highlight {
                p.image(tex.id(), dst, unit, Color32::WHITE);
                let mut n = 0;
                let mut small = None;
                for mark in view.marks.iter().filter(|m| m.class == target) {
                    let bounds = transform.transform_rect(mark.rect).expand(4.).intersect(dst.shrink(2.));
                    if !bounds.is_positive() {
                        continue;
                    }
                    n += 1;
                    p.rect_stroke(bounds, 0., (5., holo::a(theme.void(), 0.74)));
                    p.rect_stroke(bounds, 0., (2.5, theme.alert()));
                    let text = if mark.confirmed() { target.to_uppercase() } else { format!("{} ?", target.to_uppercase()) };
                    let g = holo::galley_within(&p, Face::Head, &text, 14., theme.ink(), dst.width() - 16.);
                    let size = g.size() + vec2(12., 6.);
                    let x = bounds.left().min(dst.right() - size.x);
                    let y = if bounds.top() >= dst.top() + size.y { bounds.top() - size.y } else { bounds.bottom().min(dst.bottom() - size.y) };
                    let label = Rect::from_min_size(pos2(x, y), size);
                    p.rect_filled(label, 0., holo::a(theme.void(), 0.9));
                    p.rect_filled(Rect::from_min_size(label.min, vec2(3., size.y)), 0., theme.alert());
                    p.galley(label.min + vec2(7., 3.), g, theme.ink());
                    small = magnify(dst, mark.rect);
                }
                if let Some((inset, crop)) = small.filter(|_| n == 1) {
                    p.rect_filled(inset.expand(3.), 0., theme.void());
                    p.image(tex.id(), inset, crop, Color32::WHITE);
                    p.rect_stroke(inset, 0., (1.5, theme.alert()));
                }
                return;
            }
            // (A little darker than it is: what he draws over it is to be read.)
            p.image(tex.id(), dst, unit, Color32::from_gray(200));
            holo::corner_ticks(&p, dst.shrink(5.), 14., holo::a(theme.ink(), 0.8));
            let mut taken = Vec::new();
            self.figures(&p, dst, view, reading, crate::holo_motion::dt(ui.ctx()), &mut taken);
            let mut things: Vec<&camera::Mark> = view.marks.iter().filter(|m| m.class != "person").collect();
            things.sort_by(|a, b| b.score.total_cmp(&a.score));
            for mark in things.into_iter().take(16) {
                let bounds = transform.transform_rect(mark.rect).intersect(dst.shrink(2.));
                if !bounds.is_positive() {
                    continue;
                }
                // (What he is not sure of yet stays faint and without a name.)
                let sure = mark.confirmed();
                holo::corner_ticks(&p, bounds, 6_f32.min(bounds.width() * 0.22).min(bounds.height() * 0.22), holo::a(theme.ink(), if sure { 0.85 } else { 0.35 }));
                if sure {
                    label(&p, dst, &mark.label.to_uppercase(), theme.ink(), &mut taken, |size| vec![bounds.left_top(), pos2(bounds.left(), bounds.bottom() - size.y), pos2(bounds.left(), bounds.top() - size.y)]);
                }
            }
        });
    }

    /// Who is there, as he reads them: the way they hold themselves, their face and their hands.
    /// Sir is drawn in the accent.
    fn figures(&mut self, p: &Painter, dst: Rect, view: &camera::View, reading: Reading, dt: f32, taken: &mut Vec<Rect>) {
        let (t, look) = (holo::theme(), &view.look);
        if look.size.min_elem() < 1. {
            return;
        }
        // The looks come a few times a second, the picture more often: the lines glide between.
        let mut to = Vec::new();
        for person in &look.people {
            let head = person.face.unwrap_or(person.rect);
            to.extend([head.min, head.max]);
            to.extend(person.body.iter().flat_map(|body| body.0.map(|(at, _)| at)));
        }
        to.extend(view.hands.iter().flat_map(|hand| hand.points));
        let near = to.len() == self.lines.len();
        self.lines.resize(to.len(), Pos2::ZERO);
        for (at, to) in self.lines.iter_mut().zip(&to) {
            let glides = near && at.distance(*to) < look.size.y * 0.25;
            *at = if glides { pos2(crate::holo_motion::approach(at.x, to.x, dt, 0.22), crate::holo_motion::approach(at.y, to.y, dt, 0.22)) } else { *to };
        }
        let scale = dst.size() / look.size;
        let mut at = self.lines.iter().map(|q| dst.min + q.to_vec2() * scale);
        let mut light = Light::new(p);
        light.covers = true;
        // Whose name goes where, in his light or theirs: the places on the right and on the left
        // a line to it may begin at.
        let mut names: Vec<(String, Color32, [Pos2; 2])> = Vec::new();
        let mut counts: Vec<(String, Pos2)> = Vec::new();
        for (i, person) in look.people.iter().enumerate() {
            let mine = view.sir == Some(i);
            let colour = if mine { t.accent() } else { t.ink() };
            let head = Rect::from_min_max(at.next().unwrap_or(dst.min), at.next().unwrap_or(dst.min));
            if let Some(body) = &person.body {
                let points: Vec<Pos2> = at.by_ref().take(body.0.len()).collect();
                for (from, to) in BODY.into_iter().filter(|(from, to)| body.point(*from).is_some() && body.point(*to).is_some()) {
                    light.neon(&[points[from], points[to]], false, 1.6, holo::lit(colour, 0.8), 0.5);
                }
                for joint in (11..=16).chain(23..=28).filter(|joint| body.point(*joint).is_some()) {
                    light.ring(points[joint], 3.6, 1.2, holo::lit(t.ink(), 0.9));
                }
            }
            // (Without a mark of its own it is nobody: a jacket on a chair.)
            let middle = crate::room_camera::unit(person.rect, look.size).center();
            let Some(mark) = view.marks.iter().find(|m| m.class == "person" && m.rect.center().distance(middle) < 0.01) else { continue };
            let ends = if person.face.is_some() {
                // The ring about a face: filled as far as he is sure someone is there, a mark on
                // it that steps on with every look.
                let (c, r) = (head.center(), head.height() * 0.78);
                let top = -TAU / 4.;
                light.ring(c, r, 1., holo::lit(t.ink(), 0.35));
                light.neon_arc(c, r, top, top + TAU * person.score.clamp(0., 1.), 1.9, holo::lit(colour, 0.95), 0.6);
                light.ticks(c, r * 1.07, r * 1.14, top, top + TAU, 24, 1., holo::lit(t.ink(), 0.45));
                let step = top + TAU * f32::from(mark.hits % 24) / 24.;
                light.seg(polar(c, r * 1.05, step), polar(c, r * 1.22, step), 2., holo::lit(colour, 1.));
                [-TAU / 8., -TAU * 3. / 8.].map(|at| polar(c, r, at))
            } else {
                let bounds = head.intersect(dst.shrink(3.));
                holo::corner_ticks(p, bounds, 14_f32.min(bounds.width() * 0.2), colour);
                [bounds.right_top(), bounds.left_top()]
            };
            let mut words = if mine { "YOU".to_string() } else { mark.label.to_uppercase() };
            for told in [reading.standing.map(|up| if up { "standing" } else { "sitting" }), reading.wearing.map(|on| if on { "headset on" } else { "no headset" })].into_iter().flatten().filter(|_| mine) {
                words.push_str("  /  ");
                words.push_str(told);
            }
            names.push((words, colour, ends));
        }
        for hand in &view.hands {
            let points: Vec<Pos2> = at.by_ref().take(21).collect();
            if points.len() == 21 {
                bones(&mut light, &points, hand.up, t.accent(), 1.5);
                counts.push((hand.fingers().to_string(), points[0]));
            }
        }
        light.paint(p);
        // The lettering lies over the light.
        for (words, colour, [right, left]) in names {
            let spot = label(p, dst, &words, colour, taken, |size| {
                let beside = [right.x + 22., left.x - 22. - size.x].into_iter().filter(|x| *x > dst.left() && x + size.x < dst.right());
                let middle = (left.x + right.x - size.x) / 2.;
                beside.flat_map(|x| [pos2(x, right.y - 26.), pos2(x, right.y + 10.)]).chain([pos2(middle, dst.top() + 8.), pos2(middle, dst.bottom() - size.y - 8.)]).collect()
            });
            match spot {
                Some(spot) if spot.left() > right.x => holo::leader(p, right, spot.left_center(), holo::a(colour, 0.8)),
                Some(spot) if spot.right() < left.x => holo::leader(p, left, spot.right_center(), holo::a(colour, 0.8)),
                _ => {}
            }
        }
        for (n, wrist) in counts {
            label(p, dst, &n, t.accent(), taken, |size| vec![wrist + vec2(-size.x / 2., 10.)]);
        }
    }
}

/// The seconds left before the photo, in a ring that runs out with each of them; then the flash.
fn countdown(p: &Painter, dst: Rect, left: f32) {
    let t = holo::theme();
    if left <= 0. {
        p.rect_filled(dst, 0., holo::a(t.ink(), 0.85));
        return;
    }
    let (at, wide) = (dst.center(), dst.height() * 0.2);
    p.circle_filled(at, wide * 1.25, holo::a(t.void(), 0.5));
    p.circle_stroke(at, wide, (1., holo::a(t.ink(), 0.5)));
    let mut light = Light::new(p);
    light.arc(at, wide, -TAU / 4., TAU * (left - left.ceil() + 1.) - TAU / 4., 3., holo::lit(t.hot(), 1.));
    light.paint(p);
    holo::text(p, at, Align2::CENTER_CENTER, Face::Figure, &format!("{}", left.ceil()), wide, t.ink());
}

/// Enlarge a small object in the unused opposite corner. Crop and destination
/// are squares in display pixels, so a mouse keeps its shape on any camera.
fn magnify(view: Rect, subject: Rect) -> Option<(Rect, Rect)> {
    let size = subject.size() * view.size();
    let side = (view.height() * 0.34).min(view.width() * 0.24).min(146.);
    if side < 56. || size.max_elem() > side * 0.56 {
        return None;
    }
    let extent = egui::Vec2::splat((size.max_elem() * 1.65).max(16.)) / view.size();
    let centre = subject.center().to_vec2().clamp(extent * 0.5, egui::Vec2::splat(1.) - extent * 0.5);
    let x = if subject.center().x > 0.5 { view.left() + 10. } else { view.right() - 10. - side };
    let y = if subject.center().y > 0.5 { view.top() + 10. } else { view.bottom() - 10. - side };
    Some((Rect::from_min_size(pos2(x, y), vec2(side, side)), Rect::from_center_size(centre.to_pos2(), extent)))
}

pub(super) fn show(ctx: &egui::Context, tools: &ToolContext, rt: &Handle) {
    if !camera::is_open() {
        if lock(&PANEL).take().is_some() {
            crate::hud_dock::forget(camera::TOOL);
        }
        return;
    }
    let version = {
        use std::hash::{Hash, Hasher};
        let mut panel = lock(&PANEL);
        let panel = panel.get_or_insert_with(|| {
            if !crate::smart_home::guarded() {
                crate::camera_feed::refresh_devices();
            }
            Panel::new(tools.pim.config().vault())
        });
        if let Some(edit) = camera::to_edit() {
            panel.editor.get_or_insert_with(gestures::Editor::new).asked(edit);
        }
        let mut drawn = std::collections::hash_map::DefaultHasher::new();
        (camera::watching(), &panel.message, &panel.names, crate::camera_feed::devices()).hash(&mut drawn);
        panel.editor.as_ref().map(|editor| (editor.is_shown_one(), Arc::as_ptr(&camera::moves()) as usize)).hash(&mut drawn);
        drawn.finish()
    };
    let (tools, rt) = (tools.clone(), rt.clone());
    let closed = super::own_block(ctx, camera::TOOL, "Room camera", [980., 700.], version, true, move |ui| {
        crate::holo_block::faded(ui, egui::ScrollArea::vertical().auto_shrink([false, true]), |ui| {
            let order = lock(&PANEL).as_mut().and_then(|panel| panel.draw(ui, tools.pim.config().vault(), camera::preview()));
            if let Some(args) = order {
                carry_out(args, &tools, &rt);
            }
        });
    });
    if closed {
        camera::close();
    }
}

/// An order of the window's, and what he says to it.
fn carry_out(args: Value, tools: &ToolContext, rt: &Handle) {
    let tools = tools.clone();
    rt.spawn(async move {
        let said = camera::run(&tools, &args).await;
        let names = camera::profiles(tools.pim.config().vault());
        if let Some(panel) = lock(&PANEL).as_mut() {
            (panel.names, panel.message) = (names, said.unwrap_or_else(|e| e));
        }
        crate::gui::refresh();
    });
}

// ------------------------------------------------------------------------------- his hand ----

pub const HAND_TITLE: &str = "J.A.I. hand control";
const CARD: egui::Vec2 = vec2(196., 252.);
pub const RING_TITLE: &str = "J.A.I. ring";
/// (The ring stands in the middle of it.)
const RING: egui::Vec2 = vec2(340., 460.);
pub const MARK_TITLE: &str = "J.A.I. hand mark";

/// While Sir's hand steers the PC: the hand as he sees it, at the edge of the screen in use. And
/// while Sir shows him his screens: the ring to point at.
pub(super) fn hand_card(ctx: &egui::Context) {
    static HAND: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
    static RINGS: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
    let ppp = ctx.native_pixels_per_point().unwrap_or(1.).max(0.5);
    let doing = camera::doing().filter(|_| !ctx.embed_viewports());
    marks(ctx, doing.is_some(), ppp);
    let shown = doing.is_some() || !ctx.embed_viewports() && camera::unsure().is_some();
    let at = shown.then(|| crate::wallpaper::monitor_in_use(&crate::monitors::recent())).flatten().map(|monitor| {
        camera::scaled(ppp);
        let [_, top, right, bottom] = monitor.work.map(|v| v as f32 / ppp);
        pos2(right - CARD.x - 24., (top + bottom - CARD.y) / 2.)
    });
    overlay(ctx, HAND_TITLE, &HAND, at.map(|at| Rect::from_min_size(at, CARD)), |ctx, open| {
        match camera::doing().or_else(camera::unsure) {
            Some(doing) => card(&ctx.layer_painter(egui::LayerId::background()), ctx.screen_rect(), &doing, open),
            // (The HUD takes the card away.)
            None => ctx.request_repaint_of(ViewportId::ROOT),
        }
        ctx.request_repaint_after(Duration::from_millis(33));
    });
    let at = camera::ring().filter(|_| !ctx.embed_viewports()).map(|(at, ..)| at.to_vec2() / ppp);
    overlay(ctx, RING_TITLE, &RINGS, at.map(|at| Rect::from_min_size((at - RING / 2.).to_pos2(), RING)), move |ctx, open| {
        if let Some((at, closed, count)) = camera::ring() {
            // (Wherever the window ended up: the ring stands where he is to point.)
            let window = ctx.input(|input| input.viewport().inner_rect).map_or(RING / 2., |inner| at.to_vec2() / ppp - inner.min.to_vec2());
            let screens = crate::monitors::recent();
            let low = screens.iter().find(|m| Rect::from_min_max(pos2(m.rect[0] as f32, m.rect[1] as f32), pos2(m.rect[2] as f32, m.rect[3] as f32)).contains(at)).is_some_and(|m| at.y * 2. > (m.rect[1] + m.rect[3]) as f32);
            let (hands, size) = camera::hands_in_view();
            ring(&ctx.layer_painter(egui::LayerId::background()), window.to_pos2(), closed, count, open, &hands, size, low);
        }
        ctx.request_repaint_after(Duration::from_millis(33));
    });
}

/// Round the window Sir's hand means, and where the one it carries goes: one window for both while
/// the hand steers, which goes from mark to mark.
fn marks(ctx: &egui::Context, steers: bool, ppp: f32) {
    static MARKS: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
    /// Where it stands, and since when what it shows is there.
    static SHOWN: Mutex<Option<(Rect, Option<Instant>)>> = Mutex::new(None);
    let guessed = camera::guessed().filter(|_| steers);
    let mut shown = lock(&SHOWN);
    let was = shown.and_then(|(_, since)| since);
    let at = guessed.map(|(mark, _)| {
        let [l, t, r, b] = mark.rect.map(|v| v as f32 / ppp);
        Rect::from_min_max(pos2(l, t), pos2(r, b)).shrink(3.)
    });
    let since = guessed.map(|(_, since)| since);
    *shown = at.or(shown.map(|(at, _)| at)).filter(|_| steers).map(|at| (at, since));
    let at = shown.map(|(at, _)| at);
    drop(shown);
    if since != was {
        ctx.request_repaint_of(ViewportId::from_hash_of(MARK_TITLE));
    }
    overlay(ctx, MARK_TITLE, &MARKS, at, |ctx, _| {
        if let Some((mark, since)) = camera::guessed() {
            let next = marked(&ctx.layer_painter(egui::LayerId::background()), ctx.screen_rect(), mark.goes, mark.held, since.elapsed().as_secs_f32());
            if let Some(next) = next {
                ctx.request_repaint_after(Duration::from_secs_f32(next.max(0.033)));
            }
        }
    });
}

/// A mark that has been there for so long, and when the next picture of it is due.
fn marked(p: &Painter, r: Rect, goes: bool, held: bool, gone: f32) -> Option<f32> {
    let t = holo::theme();
    if goes {
        // (A place he only passes over is not shown.)
        let k = ease_out_cubic(phase(gone, 0.08, 0.3));
        if k > 0. {
            let r = r.shrink(1. + (1. - k) * 12.);
            // (Where Windows sees through his black, only lines can be seen through.)
            if !cfg!(windows) {
                p.rect_filled(r, 0., holo::a(t.accent(), 0.07 * k));
            }
            p.rect_stroke(r, 0., (1., holo::a(t.ink(), 0.7 * k)));
            holo::corner_ticks(p, r, 22., holo::a(t.accent(), k));
        }
        return (gone < 0.3).then_some(0.08 - gone);
    }
    // (Once the finger rests on it, and not for long. The whole hand has no pointer to go by.)
    let (comes, goes) = (phase(gone, 0.25, 0.5), if held { 0. } else { phase(gone, 1.5, 1.9) });
    if comes > 0. && goes < 1. {
        crate::screen_marks::corners(p, r, ease_out_cubic(comes), holo::a(t.ink(), 0.85 * (1. - goes)));
    }
    match gone {
        ..0.25 => Some(0.25 - gone),
        0.5.. if held => None,
        0.5..1.5 => Some(1.5 - gone),
        ..1.9 => Some(0.),
        _ => None,
    }
}

/// A window over everything, that lets clicks through and draws by itself. `opened`: since when
/// it is there, and whether it is laid over the others yet.
fn overlay(ctx: &egui::Context, title: &'static str, opened: &Mutex<Option<(Instant, bool)>>, at: Option<Rect>, draw: impl Fn(&egui::Context, f32) + Send + Sync + 'static) {
    let Some(at) = at else {
        *lock(opened) = None;
        return;
    };
    let builder = egui::ViewportBuilder::default()
        .with_title(title)
        .with_decorations(false)
        .with_transparent(true)
        .with_window_type(egui::X11WindowType::Utility)
        .with_always_on_top()
        .with_mouse_passthrough(true)
        .with_taskbar(false)
        .with_resizable(false)
        .with_active(false)
        .with_position(at.min)
        .with_inner_size(at.size());
    let (since, dress_now) = {
        let mut opened = lock(opened);
        let (at, dressed) = opened.get_or_insert((Instant::now(), false));
        let now = !*dressed && at.elapsed() > Duration::from_millis(250);
        *dressed |= now;
        (*at, now)
    };
    ctx.show_viewport_deferred(ViewportId::from_hash_of(title), builder, move |ctx, class| {
        // (No window of its own to be had: nothing of it inside the HUD.)
        if class == egui::ViewportClass::Embedded {
            return;
        }
        draw(ctx, since.elapsed().as_secs_f32());
    });
    if dress_now {
        crate::screen_marks::dress(title);
    } else if since.elapsed() < Duration::from_millis(300) {
        ctx.request_repaint_after(Duration::from_millis(60));
    }
}

/// The ring Sir holds his fingertip over: it closes while he does. Beside it what the camera sees
/// of his hand, as in a mirror (`size`: how large its picture is): out of that frame it sees
/// nothing. `low`: the ring stands low on the screen, the words above it.
#[allow(clippy::too_many_arguments)]
fn ring(p: &Painter, at: Pos2, closed: f32, (done, of): (usize, usize), open: f32, hands: &[Hand], size: egui::Vec2, low: bool) {
    let t = holo::theme();
    let open = (open / 0.35).clamp(0., 1.);
    let ink = |alpha: f32| holo::a(t.ink(), alpha * open);
    let wide = 46. + 26. * (1. - open);
    p.circle_filled(at, wide + 16., holo::a(t.glass(), 0.82 * open));
    p.circle_stroke(at, wide + 16., (1., ink(0.22)));
    p.circle_stroke(at, wide, (1., ink(0.6)));
    for n in 0..60 {
        let (long, bright) = if n % 15 == 0 { (9., 0.9) } else if n % 5 == 0 { (5., 0.5) } else { (3., 0.25) };
        let way = n as f32 / 60. * TAU;
        p.line_segment([polar(at, wide + 4., way), polar(at, wide + 4. + long, way)], (1., ink(bright)));
    }
    let mut light = Light::new(p);
    if closed > 0. {
        let arc: Vec<Pos2> = (0..=(closed * 72.) as usize).map(|n| polar(at, wide, n as f32 / 72. * TAU - TAU / 4.)).collect();
        light.neon(&arc, false, 3., holo::lit(t.hot(), open), 1.);
    }
    let dot: Vec<Pos2> = (0..12).map(|n| polar(at, 3., n as f32 / 12. * TAU)).collect();
    light.neon(&dot, true, 2., holo::lit(t.accent(), open), 0.6);
    light.paint(p);
    let way = if low { -1. } else { 1. };
    let words = Rect::from_center_size(at + vec2(0., way * (wide + 92.)), vec2(264., 118.));
    crate::holo_frame::card(p, words, 0.8, 1.);
    let line = match (hands.iter().any(camera::points), hands.is_empty()) {
        (true, _) => "Hold your fingertip over the ring",
        // (Low down it leaves the picture at the bottom.)
        (false, true) if low => "Hold your hand higher",
        (false, true) => "Your hand is out of the picture",
        (false, false) => "Point at it with one finger",
    };
    holo::text(p, words.center_top() + vec2(0., 9.), Align2::CENTER_TOP, Face::Body, line, 14., ink(0.9));
    holo::text(p, words.left_bottom() + vec2(16., -14.), Align2::LEFT_BOTTOM, Face::Figure, &format!("{} / {of}", (done + 1).min(of)), 16., holo::a(t.accent(), open));
    // What the camera sees.
    let frame = Rect::from_min_size(words.right_bottom() - vec2(146., 84.), vec2(130., 72.));
    let size = if size.min_elem() > 1. { size } else { vec2(16., 9.) };
    p.rect_stroke(frame, 0., (1., ink(0.3)));
    holo::corner_ticks(p, frame, 8., ink(0.9));
    let inside = p.with_clip_rect(frame.intersect(p.clip_rect()));
    let mut light = Light::new(&inside);
    for hand in hands {
        let points: Vec<Pos2> = hand.points.iter().map(|at| frame.lerp_inside(vec2(1. - at.x / size.x, at.y / size.y))).collect();
        bones(&mut light, &points, hand.up, t.accent(), 0.8);
    }
    light.paint(&inside);
}

fn card(p: &Painter, r: Rect, doing: &Doing, open: f32) {
    let t = holo::theme();
    let open = (open / 0.35).clamp(0., 1.);
    let r = r.shrink(1.);
    crate::holo_frame::card(p, crate::holo_frame::unfolded(r, open), 0.75, 1.);
    let ink = |alpha: f32| holo::a(t.ink(), alpha * ((open - 0.6) / 0.4).max(0.));
    let (name, next) = mode(doing);
    // (Yellow is what is live: a hand that takes no hold is not.)
    let live = if doing.unsure.is_some() { t.ink() } else { t.accent() };
    let name = holo::galley_within(p, Face::Label, &name, 11., holo::a(live, open), r.width() - 28.);
    p.galley(r.min + vec2(14., 13.), name, live);
    holo::rule(p, r.min + vec2(14., 32.), pos2(r.right() - 14., r.top() + 32.), ink(0.16));
    // His hands as in a mirror, always as large.
    let mut light = Light::new(p);
    let mut show = |hand: &Hand, x: f32, size: f32| {
        let (palm, scale, middle) = (hand.palm(), size / hand.long(), pos2(r.center().x + x, r.top() + 146.));
        let points: Vec<Pos2> = hand.points.iter().map(|q| middle + vec2(palm.x - q.x, q.y - palm.y) * scale).collect();
        bones(&mut light, &points, hand.up, live, if size < 50. { 1.3 } else { 1.8 });
        if hand.up[1] && hand.gap < 1. {
            // How near the thumb is to a pinch.
            let near = 1. - hand.gap.clamp(0., 1.);
            light.neon(&[points[4], points[8]], false, 1. + near, holo::lit(if hand.gap < 0.3 { t.hot() } else { t.ink() }, 0.3 + 0.7 * near), near);
        }
    };
    match &doing.other {
        Some(other) => {
            // (Which of them is on his right.)
            let side = if doing.hand.palm().x < other.palm().x { 42. } else { -42. };
            show(&doing.hand, side, 36.);
            show(other, -side, 36.);
        }
        None => show(&doing.hand, 0., 58.),
    }
    light.paint(p);
    let done = doing.last.as_ref().filter(|(_, at)| at.elapsed() < Duration::from_secs(2)).map(|(what, _)| what.as_str());
    let (words, colour) = done.map_or((next, ink(if doing.unsure.is_some() { 1. } else { 0.7 })), |done| (done, t.accent()));
    let g = holo::galley_within(p, Face::Body, words, 13., colour, r.width() - 24.);
    p.galley(pos2(r.center().x - g.size().x / 2., r.bottom() - 28.), g, colour);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        room_camera::{Look, Mark, Person, Preview, View},
        visual_ui_verifier::{self as visual, Stage},
    };

    /// A right hand held up, its middle at `at` and `size` tall from the wrist to the knuckles.
    pub(super) fn hand(at: Pos2, size: f32, up: [bool; 5]) -> Hand {
        let mut points = [at; 21];
        let place = |x: f32, y: f32| at + vec2(x, y) * size;
        points[0] = place(0., 0.55);
        for (k, (x, y)) in [(0.22, 0.38), (0.42, 0.16), (0.56, -0.02), (0.68, -0.18)].into_iter().enumerate() {
            points[1 + k] = if up[0] || k < 2 { place(x, y) } else { place(0.42 - 0.16 * (k as f32 - 1.), 0.02) };
        }
        for (finger, x) in [(1, 0.24), (2, 0.04), (3, -0.15), (4, -0.32)] {
            let long = [0., 0.8, 0.9, 0.82, 0.62][finger];
            for k in 0..4 {
                let along = [0., 0.45, 0.75, 1.][k] * long;
                let y = if up[finger] { -0.42 - along } else { -0.42 + [0., -0.16, 0.08, 0.2][k] };
                points[1 + finger * 4 + k] = place(x * (1. + 0.35 * along), y);
            }
        }
        Hand { points, scale: size / 9.5, up, gap: if up[0] { 0.9 } else { 0.2 }, second: 1., facing: true, ..Hand::default() }
    }

    pub(super) fn preview(views: [Option<View>; 2]) -> Preview {
        Preview {
            views,
            highlight: None,
            photo: None,
            overview: false,
            info: "Watching".into(),
            mode: "Watching you".into(),
            reading: Reading { present: Some(true), standing: Some(false), wearing: Some(true), slouching: None },
            here_for: Some(72 * 60_000),
            posture_for: Some(12 * 60_000),
            guests: 1,
            always: true,
            hands_off: false,
            plays_on: false,
            in_games: false,
            doing: None,
            news: ["Someone else is in the room, Sir.", "You're back in view.", "Paused \u{201c}A film with a very long name indeed\u{201d} for you.", "You left my view."].map(|line| (chrono::Local::now(), line.to_string())).into(),
        }
    }

    fn mark(label: &str, class: &'static str, rect: Rect) -> Mark {
        Mark { label: label.into(), class, id: 2, score: 0.9, hits: 7, rect }
    }

    #[test]
    fn room_camera_panels_fit_both_views_and_keep_the_password_private() {
        let _look = crate::holo_theme::look_for_pictures();
        let vault = Vault::in_memory();
        let mut panel = Panel::new(&vault);
        panel.address = "192.168.10.8".into();
        panel.username = "camera".into();
        panel.password = "fake-secret".into();
        panel.usb = Some("USB webcam".into());
        panel.names = vec!["me".into(), "max".into()];
        let image = Arc::new(ColorImage::new([1280, 720], holo::theme().glass()));
        let size = vec2(1280., 720.);
        let person = |x: f32| Person {
            rect: Rect::from_min_max(pos2(x - 190., 90.), pos2(x + 190., 720.)),
            score: 0.88,
            face: Some(Rect::from_center_size(pos2(x, 210.), vec2(120., 160.))),
            eyes: None,
            print: Vec::new(),
            body: None,
        };
        let look = Arc::new(Look { size, people: vec![person(420.), person(960.)], ..Look::default() });
        let view = || {
            Some(View {
                image: Some(image.clone()),
                status: "Live".into(),
                marks: vec![
                    mark("me", "person", crate::room_camera::unit(look.people[0].rect, size)),
                    mark("max", "person", crate::room_camera::unit(look.people[1].rect, size)),
                    mark("mug", "mug", Rect::from_min_max(pos2(0.05, 0.72), pos2(0.12, 0.86))),
                    mark("keyboard", "keyboard", Rect::from_min_max(pos2(0.3, 0.86), pos2(0.6, 0.97))),
                ],
                hands: vec![hand(pos2(700., 420.), 90., [true, true, true, false, false])],
                look: look.clone(),
                sir: Some(0),
            })
        };
        for (width, height, live, both) in [(740., 560., false, false), (400., 760., false, false), (940., 700., true, false), (740., 760., true, true), (400., 1080., true, true)] {
            let mut stage = Stage::new(vec2(width + 54., height));
            let frame = stage.frames(4, &mut |ctx| {
                egui::Window::new("room").title_bar(false).fixed_pos(pos2(20., 20.)).fixed_size(vec2(width, height - 60.)).show(ctx, |ui| {
                    panel.draw(ui, &vault, live.then(|| preview([view().filter(|_| both), view()])));
                });
            });
            let name = format!("{}_{width}{}", if live { "live" } else { "setup" }, if both { "_both" } else { "" });
            stage.raster(&frame).save(&format!("room_camera_{name}"));
            assert!(frame.find_text("fake-secret").is_empty());
            assert_eq!(visual::clipped_text(&frame), Vec::<String>::new(), "{name}");
            assert_eq!(visual::text_over_text(&frame), Vec::<String>::new(), "{name}");
            for key in if live { ["YOU", "Headset", "What happened", "Watch with this window closed"] } else { ["USB webcam", "192.168.10.8", "never recorded", "Camera password"] } {
                assert!(!frame.find_text(key).is_empty(), "{key} in {name}");
            }
        }
    }

    #[test]
    fn room_object_highlight_enlarges_small_targets_on_the_correct_feed_without_covering_them() {
        let _look = crate::holo_theme::look_for_pictures();
        let dst = Rect::from_min_size(pos2(40., 20.), vec2(640., 360.));
        let unit = Rect::from_min_size(pos2(0., 0.), vec2(1., 1.));
        for (x, y) in [(0., 0.), (0.95, 0.9), (0.96, 0.), (0.01, 0.9), (0.48, 0.47)] {
            let subject = Rect::from_min_size(pos2(x, y), vec2(0.04, 0.09));
            let (inset, crop) = magnify(dst, subject).unwrap();
            assert!(unit.expand(1e-6).contains_rect(crop) && crop.expand(1e-6).contains_rect(subject));
            let size = crop.size() * dst.size();
            assert!((size.x - size.y).abs() < 0.001 && inset.width() > size.x);
            assert!(dst.contains_rect(inset) && !inset.intersects(egui::emath::RectTransform::from_to(unit, dst).transform_rect(subject)));
        }
        assert!(magnify(dst, unit).is_none());
        let t = holo::theme();
        let mut image = ColorImage::new([640, 360], t.glass());
        for y in 0..360_i32 {
            for x in 0..640_i32 {
                let px = &mut image[(x as usize, y as usize)];
                if (90..410).contains(&x) && (132..262).contains(&y) && x % 20 > 1 && y % 26 > 1 {
                    *px = t.muted();
                }
                if ((x - 483) as f32 / 14.).powi(2) + ((y - 189) as f32 / 23.).powi(2) < 1. {
                    *px = if x == 483 && y < 186 { t.void() } else { t.ink() };
                }
            }
        }
        let image = Arc::new(image);
        let mouse = Mark { class: "mouse", label: "mouse".into(), id: 2, score: 0.91, hits: 4, rect: Rect::from_min_max(pos2(469. / 640., 166. / 360.), pos2(497. / 640., 212. / 360.)) };
        let vault = Vault::in_memory();
        let mut panel = Panel::new(&vault);
        let mut stage = Stage::new(vec2(800., 900.));
        let frame = stage.frames(4, &mut |ctx| {
            // Measure the exact highlight colour after the window entrance.
            egui::Window::new("locate").fade_in(false).title_bar(false).fixed_pos(pos2(20., 20.)).fixed_size(vec2(740., 830.)).show(ctx, |ui| {
                let views = std::array::from_fn(|i| Some(View { image: Some(image.clone()), status: "Live".into(), marks: if i == FRONT { vec![mouse.clone()] } else { Vec::new() }, hands: Vec::new(), look: Default::default(), sir: None }));
                panel.draw(ui, &vault, Some(Preview { highlight: Some((FRONT, "mouse".into())), info: "I see the mouse on the front camera, right of the keyboard.".into(), ..preview(views) }));
            });
        });
        let pixels = stage.raster(&frame);
        pixels.save("room_camera_locate");
        assert_eq!(visual::clipped_text(&frame), Vec::<String>::new());
        assert_eq!(visual::text_over_text(&frame), Vec::<String>::new());
        assert!(!frame.find_text("MOUSE").is_empty());
        assert!(panel.screens[ROOM].texture.is_none() && panel.screens[FRONT].texture.is_some());
        let [r, g, b, _] = t.alert().to_array();
        let count = (0..pixels.height).map(|y| (0..pixels.width).filter(|x| pixels.pixel(*x, y) == [r, g, b]).count()).sum::<usize>();
        assert!(count > 120, "{count} highlight pixels");
    }

    /// The window over real pictures, read by his real models: every one in `JAI_PICTURES`, the
    /// models in `JAI_VISION`.
    #[test]
    #[ignore = "needs pictures and the vision models"]
    fn snapshot_room_camera_over_real_pictures() {
        let _look = crate::holo_theme::look_for_pictures();
        let folder = |name: &str| std::path::PathBuf::from(std::env::var(name).expect(name));
        let vault = Vault::in_memory();
        for file in std::fs::read_dir(folder("JAI_PICTURES")).unwrap().flatten() {
            let name = file.path().file_stem().unwrap().to_string_lossy().into_owned();
            let seen = camera::tests::seen_in(&folder("JAI_VISION"), &file.path());
            let v = seen.views[FRONT].as_ref().unwrap();
            let mut panel = Panel::new(&vault);
            let mut stage = Stage::new(vec2(1000., 760.));
            let frame = stage.frames(4, &mut |ctx| {
                egui::Window::new("room").title_bar(false).fixed_pos(pos2(20., 20.)).fixed_size(vec2(940., 700.)).show(ctx, |ui| {
                    let view = View { image: v.image.clone(), marks: v.marks.clone(), hands: v.hands.clone(), look: v.look.clone(), sir: v.sir, status: v.status.clone() };
                    panel.draw(ui, &vault, Some(Preview { reading: seen.reading, guests: seen.guests, ..preview([None, Some(view)]) }));
                });
            });
            stage.raster(&frame).save(&format!("room_camera_real_{name}"));
            assert_eq!(visual::clipped_text(&frame), Vec::<String>::new(), "{name}");
            assert_eq!(visual::text_over_text(&frame), Vec::<String>::new(), "{name}");
        }
    }

    /// Before a photo: a second to go, the figure and its ring, and the flash.
    #[test]
    fn snapshot_the_count_before_a_photo() {
        let _look = crate::holo_theme::look_for_pictures();
        let size = vec2(420., 236.);
        let mut stage = Stage::new(vec2(3. * size.x, size.y));
        let frame = stage.frames(2, &mut |ctx| {
            let p = ctx.layer_painter(egui::LayerId::background());
            for (i, left) in [2.7, 0.35, 0.].into_iter().enumerate() {
                let r = Rect::from_min_size(pos2(i as f32 * size.x, 0.), size).shrink(6.);
                p.rect_filled(r, 0., Color32::from_gray(96));
                countdown(&p, r, left);
            }
        });
        stage.raster(&frame).save("room_photo");
        assert_eq!(visual::clipped_text(&frame), Vec::<String>::new());
        assert!(!frame.find_text("3").is_empty() && !frame.find_text("1").is_empty());
    }

    /// The ring he points at: as it stands there, half closed, and the last one, nearly closed.
    #[test]
    fn snapshot_the_ring_he_points_at() {
        let _look = crate::holo_theme::look_for_pictures();
        let mut stage = Stage::new(vec2(3. * RING.x, RING.y));
        let frame = stage.frames(3, &mut |ctx| {
            for (i, (closed, count)) in [(0., (0, 13)), (0.55, (4, 13)), (0.95, (12, 13))].into_iter().enumerate() {
                let p = ctx.layer_painter(egui::LayerId::background());
                let (hands, low) = (if i == 1 { vec![] } else { vec![hand(pos2(300. + 340. * i as f32, 380.), 110., [false, true, false, false, false])] }, i == 2);
                ring(&p, pos2((i as f32 + 0.5) * RING.x, RING.y / 2.), closed, count, 2., &hands, vec2(1280., 720.), low);
            }
        });
        stage.raster(&frame).save("room_ring");
        assert_eq!(visual::clipped_text(&frame), Vec::<String>::new());
        assert_eq!(visual::text_over_text(&frame), Vec::<String>::new());
        assert!(!frame.find_text("13 / 13").is_empty());
    }

    /// Round the window a finger means, as it comes and as it stands; and where one goes.
    #[test]
    fn snapshot_what_his_hand_control_guesses() {
        let _look = crate::holo_theme::look_for_pictures();
        let size = vec2(420., 260.);
        let shots = [(false, false, 0.32), (false, true, 30.), (true, false, 0.14), (true, false, 2.)];
        let mut stage = Stage::new(vec2(size.x * shots.len() as f32, size.y));
        let frame = stage.frames(1, &mut |ctx| {
            let p = ctx.layer_painter(egui::LayerId::background());
            p.rect_filled(ctx.screen_rect(), 0., Color32::from_gray(38));
            for (i, (goes, held, gone)) in shots.into_iter().enumerate() {
                let r = Rect::from_min_size(pos2(i as f32 * size.x, 0.), size).shrink(16.);
                if !goes {
                    p.rect_filled(r, 0., Color32::from_gray(90));
                }
                marked(&p, r.shrink(3.), goes, held, gone);
            }
        });
        stage.raster(&frame).save("hand_marks");
        // When the next picture of a mark is due: none once it stands or is gone.
        let due = |goes, gone| marked(&egui::Context::default().debug_painter(), Rect::from_min_size(Pos2::ZERO, size), goes, false, gone);
        assert!(due(false, 0.).is_some_and(|due| due > 0.2) && due(false, 0.3).is_some() && due(false, 1.).is_some_and(|due| due > 0.4) && due(false, 2.).is_none());
        assert!(due(true, 0.1).is_some() && due(true, 0.5).is_none());
    }

    /// The card while the hand does this and that, side by side.
    #[test]
    fn snapshot_hand_card() {
        let _look = crate::holo_theme::look_for_pictures();
        let deeds = [
            (None, None, [true; 5], None),
            (Some(Deed::Pointer), None, [false, true, false, false, false], None),
            (Some(Deed::Volume), None, [false, true, true, true, false], Some("Volume 42 %")),
            (Some(Deed::Size), None, [true, true, false, false, false], None),
            (None, Some((1, 3)), [false; 5], None),
            (None, None, [true; 5], None),
        ];
        let mut stage = Stage::new(vec2(6. * (CARD.x + 16.) + 16., CARD.y + 32.));
        let frame = stage.frames(2, &mut |ctx| {
            let p = ctx.layer_painter(egui::LayerId::background());
            p.rect_filled(ctx.screen_rect(), 0., Color32::from_gray(70));
            for (i, (deed, step, up, last)) in deeds.iter().enumerate() {
                let r = Rect::from_min_size(pos2(16. + i as f32 * (CARD.x + 16.), 16.), CARD);
                let hand = |x: f32| hand(pos2(x, 300.), 110., *up);
                let doing = Doing { deed: deed.clone(), step: *step, hand: hand(600.), other: (*deed == Some(Deed::Size)).then(|| hand(900.)), last: last.map(|l| (l.to_string(), Instant::now())), unsure: (i == 5).then_some("I can't tell if it's yours") };
                card(&p, r, &doing, 2.);
            }
        });
        stage.raster(&frame).save("hand_card");
        assert_eq!(visual::clipped_text(&frame), Vec::<String>::new());
        for words in ["Ready", "Pointer", "Volume 42 %", "Apart or together", "Step 1 of 3", "Whose hand?"] {
            assert!(!frame.find_text(words).is_empty(), "{words}");
        }
    }
}
