//! The preview is a view onto the watching session. Neither the capture
//! threads nor protocol delivery depend on the window being drawn.
use crate::{
    holo::{self, Face},
    holo_ui as hud,
    room_camera::{self as camera, Setup, Teach, FRONT, ROOM},
    tools::ToolContext,
    vault::Vault,
};
use eframe::egui::{self, pos2, vec2, ColorImage, Rect, RichText, Sense, TextureHandle, Ui};
use serde_json::{json, Value};
use std::{sync::Arc, time::Duration};
use tokio::runtime::Handle;

pub(super) struct Panel {
    saved: Setup,
    address: String,
    username: String,
    password: String,
    hd: bool,
    usb: Option<String>,
    names: Vec<String>,
    guest: String,
    target: String,
    message: String,
    teaching: usize,
    textures: [Option<(Arc<ColorImage>, TextureHandle)>; 2],
    was_live: bool,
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
            guest: String::new(),
            target: String::new(),
            message: String::new(),
            teaching: FRONT,
            textures: Default::default(),
            was_live: false,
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
        let setup = Setup { tapo, usb: self.usb.clone() };
        setup.save(vault)?;
        self.saved = setup;
        self.password.clear();
        Ok(())
    }

    fn settings(&mut self, ui: &mut Ui, vault: &Vault, devices: &[String]) -> Option<Value> {
        let mut order = None;
        hud::titled_plate(ui, "Room view", "01  /  TAPO", |ui| {
            super::muted(ui, "Optional. In the Tapo app, open Advanced Settings and create a Camera Account. Use a trusted local network.");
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
        hud::titled_plate(ui, "Front view", "02  /  USB", |ui| {
            ui.horizontal_wrapped(|ui| {
                hud::Picker::from_id_salt("front_camera")
                    .width((ui.available_width() - 100.).clamp(150., 360.))
                    .selected_text(self.usb.as_deref().unwrap_or("No USB webcam"))
                    .show_ui(ui, |ui| {
                        if hud::device(ui, "No USB webcam", self.usb.is_none()).clicked() {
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
            super::muted(ui, "Use either view or both. Aim the webcam at your face and the room camera at your chair and doorway.");
        });
        ui.horizontal_wrapped(|ui| {
            let start = hud::key_on(ui, "Start watching", true).clicked();
            if hud::key(ui, "Save cameras").clicked() || start {
                self.message = match self.save(vault) {
                    Ok(()) if start => {
                        order = Some(json!({"action":"watch"}));
                        String::new()
                    }
                    Ok(()) => "Camera selection saved.".into(),
                    Err(e) => e,
                };
            }
            if hud::key(ui, "Smart Home").clicked() {
                crate::gui::open_integrations(Some(crate::smart_home::TOOL));
            }
        });
        super::muted(ui, "Video stays on this PC. First use downloads about 62 MB of vision models. No microphone or recording. Only teach people who agree.");
        if !self.names.is_empty() {
            hud::head(ui, "Saved profiles");
            let mut remove = None;
            ui.horizontal_wrapped(|ui| {
                for name in &self.names {
                    if hud::key(ui, format!("Forget {name}")).clicked() {
                        remove = Some(name.clone());
                    }
                }
            });
            if let Some(name) = remove.filter(|_| !crate::smart_home::guarded()) {
                self.message = match camera::forget(vault, &name) {
                    Ok(()) => {
                        self.names = camera::profiles(vault);
                        "Profile removed.".into()
                    }
                    Err(e) => e,
                };
            }
        }
        order
    }

    fn picture(&mut self, ui: &mut Ui, side: usize, view: &camera::View) {
        let title = if side == ROOM { "Room" } else { "Front" };
        let tag = if view.image.is_some() { "LIVE" } else { "WAITING" };
        hud::titled_plate(ui, title, tag, |ui| {
            let w = ui.available_width();
            let (area, _) = ui.allocate_exact_size(vec2(w, (w * 0.5625).clamp(95., 360.)), Sense::hover());
            let theme = holo::theme();
            ui.painter().rect_filled(area, 0., theme.void());
            let Some(frame) = view.image.as_ref() else {
                self.textures[side] = None;
                crate::holo_kit::empty(ui.painter(), area, &view.status, 1.);
                return;
            };
            let options = egui::TextureOptions::LINEAR;
            let (old, tex) = self.textures[side].get_or_insert_with(|| (frame.clone(), ui.ctx().load_texture(title, egui::ImageData::Color(frame.clone()), options)));
            if !Arc::ptr_eq(old, frame) {
                tex.set(egui::ImageData::Color(frame.clone()), options);
                *old = frame.clone();
            }
            let size = vec2(frame.width() as f32, frame.height() as f32);
            let dst = Rect::from_center_size(area.center(), size * (area.size() / size).min_elem());
            let unit = Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
            let p = ui.painter().with_clip_rect(dst.intersect(ui.clip_rect()));
            p.image(tex.id(), dst, unit, egui::Color32::WHITE);
            let transform = egui::emath::RectTransform::from_to(unit, dst);
            let mut labels: Vec<Rect> = Vec::new();
            for mark in &view.marks {
                let bounds = transform.transform_rect(mark.rect).intersect(dst);
                let mine = mark.label == "me";
                let ink = if mine { theme.accent() } else { theme.ink() };
                holo::corner_ticks(&p, bounds, 6.0_f32.min(bounds.width() * 0.22).min(bounds.height() * 0.22), ink);
                let g = holo::galley_within(&p, Face::Mono, &mark.label.to_uppercase(), 11., ink, (dst.width() - 10.).min(146.));
                let size = g.size() + vec2(8., 4.);
                let x = bounds.left().min(dst.right() - size.x);
                for y in [bounds.top(), bounds.bottom() - size.y, bounds.top() - size.y] {
                    let r = Rect::from_min_size(pos2(x, y), size);
                    if !dst.contains_rect(r) || labels.iter().any(|b| b.intersects(r)) {
                        continue;
                    }
                    p.rect_filled(r, 0., holo::a(theme.void(), 0.86));
                    p.galley(r.min + vec2(4., 2.), g, ink);
                    labels.push(r);
                    break;
                }
            }
        });
    }

    fn live(&mut self, ui: &mut Ui, preview: camera::Preview) -> Option<Value> {
        let mut order = None;
        ui.horizontal_wrapped(|ui| {
            if hud::key_on(ui, "Stop watching", true).clicked() {
                order = Some(json!({"action":"stop"}));
            }
            if hud::key(ui, "Hide preview").clicked() {
                order = Some(json!({"action":"hide"}));
            }
            ui.label(RichText::new(&preview.mode).font(holo::font(Face::Head, 15.)).color(holo::theme().accent()));
        });
        ui.add_space(5.);
        let both = preview.views.iter().all(Option::is_some);
        if both && ui.available_width() >= 600. {
            ui.columns(2, |cols| {
                for (i, col) in cols.iter_mut().enumerate() {
                    self.picture(col, i, preview.views[i].as_ref().unwrap());
                }
            });
        } else {
            for (i, view) in preview.views.iter().enumerate() {
                if let Some(view) = view {
                    self.picture(ui, i, view);
                }
            }
        }
        ui.label(&preview.info);
        let state = |v, yes, no| match v {
            Some(true) => yes,
            Some(false) => no,
            None => "unknown",
        };
        let up = state(preview.reading.standing, "standing", "sitting");
        let wearing = state(preview.reading.wearing, "on", "off");
        super::muted(ui, format!("Posture  {up}     /     Headset  {wearing}     /     Hiding or minimizing keeps watching on."));
        ui.horizontal_wrapped(|ui| {
            for direction in ["Left", "Right", "Up", "Down"] {
                if hud::key(ui, direction).clicked() {
                    order = Some(json!({"action":"aim","target":direction}));
                }
            }
            if hud::key(ui, "Follow me").clicked() {
                order = Some(json!({"action":"follow","target":"me"}));
            }
            if hud::key(ui, "Stop tracking").clicked() {
                order = Some(json!({"action":"manual"}));
            }
        });
        ui.horizontal_wrapped(|ui| {
            hud::slot(ui, egui::TextEdit::singleline(&mut self.target).hint_text("Person 2, bottle, dog…").desired_width(170.));
            for action in ["Follow", "Find"] {
                if hud::key(ui, action).clicked() {
                    order = Some(json!({"action":action.to_lowercase(),"target":self.target}));
                }
            }
        });
        hud::rule(ui);
        let mut teach = None;
        if both {
            ui.horizontal_wrapped(|ui| {
                for (id, name) in [(FRONT, "Teach from front"), (ROOM, "Teach from room")] {
                    if hud::key_on(ui, name, self.teaching == id).clicked() {
                        self.teaching = id;
                    }
                }
            });
        } else {
            self.teaching = if preview.views[ROOM].is_some() { ROOM } else { FRONT };
        }
        super::muted(ui, "Face the camera alone. Teach your face first, then both headset positions. Save heights with the webcam fixed.");
        ui.horizontal_wrapped(|ui| {
            for (key, what) in [("Learn my face", Teach::Face("me".into())), ("Headset on", Teach::Headset(true)), ("Headset off", Teach::Headset(false))] {
                if hud::key(ui, key).clicked() {
                    teach = Some(what);
                }
            }
            if self.teaching == FRONT {
                if hud::key(ui, "Seated").clicked() {
                    teach = Some(Teach::Height(false));
                }
                if hud::key(ui, "Standing").clicked() {
                    teach = Some(Teach::Height(true));
                }
            } else if hud::key(ui, "This track is me").on_hover_text("For an overhead view with no face. Applies until the track is lost.").clicked() {
                teach = Some(Teach::Link);
            }
        });
        ui.horizontal_wrapped(|ui| {
            hud::slot(ui, egui::TextEdit::singleline(&mut self.guest).hint_text("Name with permission").desired_width(170.));
            if hud::key(ui, "Learn person").clicked() {
                teach = Some(Teach::Face(self.guest.clone()));
            }
        });
        if let Some(what) = teach {
            self.message = camera::teach(self.teaching, what).err().unwrap_or_default();
        }
        ui.ctx().request_repaint_after(Duration::from_millis(40));
        order
    }
}

pub(super) fn show(ctx: &egui::Context, panel: &mut Option<Panel>, tools: &ToolContext, rt: &Handle) {
    if !camera::is_open() {
        if panel.take().is_some() {
            crate::hud_dock::forget(camera::TOOL);
        }
        return;
    }
    let vault = tools.pim.config().vault();
    if panel.as_ref().is_some_and(|p| p.was_live) && !camera::watching() {
        *panel = Some(Panel::new(vault));
    }
    let panel = panel.get_or_insert_with(|| {
        if !crate::smart_home::guarded() {
            crate::camera_feed::refresh_devices();
        }
        Panel::new(vault)
    });
    let mut order = None;
    let closed = super::block(ctx, camera::TOOL, "Room camera", [790., 650.], |ui| {
        crate::holo_block::faded(ui, egui::ScrollArea::vertical().auto_shrink([false, true]), |ui| {
            if let Some(snapshot) = camera::preview() {
                panel.was_live = true;
                order = panel.live(ui, snapshot);
            } else {
                order = panel.settings(ui, vault, &crate::camera_feed::devices());
            }
            if !panel.message.is_empty() {
                ui.label(&panel.message);
            }
        });
    });
    if closed {
        camera::close();
    } else if let Some(args) = order {
        panel.message = camera::run(tools, rt, &args).err().unwrap_or_default();
    }
}

#[cfg(test)]
#[test]
fn room_camera_panels_fit_both_views_and_keep_the_password_private() {
    use crate::visual_ui_verifier::{self as visual, Stage};
    let _look = crate::holo_theme::look_for_pictures();
    let vault = Vault::in_memory();
    let mut panel = Panel::new(&vault);
    panel.address = "192.168.10.8".into();
    panel.username = "camera".into();
    panel.password = "fake-secret".into();
    panel.usb = Some("USB webcam".into());
    let t = holo::theme();
    let image = Arc::new(ColorImage::new([320, 180], t.glass()));
    for (width, height, live) in [(740., 430., false), (400., 500., false), (740., 540., true), (400., 880., true)] {
        let mut stage = Stage::new(vec2(width + 54., height));
        let frame = stage.frames(4, &mut |ctx| {
            egui::Window::new("room").title_bar(false).fixed_pos(pos2(20., 20.)).fixed_size(vec2(width, height - 60.)).show(ctx, |ui| {
                if live {
                    let views = std::array::from_fn(|i| {
                        Some(camera::View {
                            image: Some(image.clone()),
                            status: "Live".into(),
                            marks: vec![camera::Mark {
                                label: if i == FRONT { "me" } else { "person 2" }.into(),
                                class: "person",
                                id: 2,
                                rect: Rect::from_min_max(pos2(0.26, 0.12), pos2(0.70, 0.93)),
                            }],
                        })
                    });
                    panel.live(
                        ui,
                        camera::Preview {
                            views,
                            info: "Local recognition ready".into(),
                            mode: "Follow me".into(),
                            reading: camera::Reading { present: Some(true), standing: Some(false), wearing: Some(true) },
                        },
                    );
                } else {
                    panel.settings(ui, &vault, &["USB webcam".into()]);
                }
            });
        });
        stage.raster(&frame).save(&format!("room_camera_{}_{width}", if live { "live" } else { "setup" }));
        assert!(frame.find_text("fake-secret").is_empty());
        assert_eq!(visual::clipped_text(&frame), Vec::<String>::new(), "at {width}, live {live}");
        assert_eq!(visual::text_over_text(&frame), Vec::<String>::new(), "at {width}, live {live}");
        for key in if live { ["Local recognition", "Posture", "Face the camera", "Hide preview"] } else { ["USB webcam", "192.168.10.8", "Video stays", "Camera password"] } {
            assert!(!frame.find_text(key).is_empty(), "{key} at {width}");
        }
    }
}
