//! The Smart Home tab. Only an explicit lookup talks to the chosen local
//! address. Results are a draft until Sir picks devices and saves them.

use super::{bold, egui, muted, secret_field, text_field, Handle, RichText, Ui};
use crate::holo_ui as hud;
use crate::smart_home::{self, Device, Home, Kind, Selection};
use crate::vault::Vault;
use std::collections::BTreeMap;
use tokio::sync::oneshot;

enum Found {
    Nearby(BTreeMap<String, String>),
    Devices(Home, Vec<Device>),
}

pub(super) struct Setup {
    saved: Vec<Home>,
    kind: Kind,
    address: String,
    token: String,
    waiting: Option<oneshot::Receiver<Result<Found, String>>>,
    nearby: BTreeMap<String, String>,
    found: Option<(Home, Vec<Device>)>,
    filter: String,
    message: String,
}

impl Setup {
    pub(super) fn new(vault: &Vault) -> Self {
        Self {
            saved: Home::load(vault),
            kind: Kind::Shelly,
            address: String::new(),
            token: String::new(),
            waiting: None,
            nearby: BTreeMap::new(),
            found: None,
            filter: String::new(),
            message: String::new(),
        }
    }

    fn choose(&mut self, kind: Kind, address: String) {
        self.kind = kind;
        self.address = address;
        self.token.clear();
        self.found = None;
        self.filter.clear();
        self.message.clear();
    }

    fn start(&mut self, rt: &Handle, work: impl std::future::Future<Output = Result<Found, String>> + Send + 'static) {
        if smart_home::guarded() {
            return;
        }
        let (tx, rx) = oneshot::channel();
        self.waiting = Some(rx);
        self.found = None;
        self.message.clear();
        rt.spawn(async move {
            let _ = tx.send(work.await);
        });
    }

    fn poll(&mut self) {
        let Some(rx) = &mut self.waiting else { return };
        match rx.try_recv() {
            Err(oneshot::error::TryRecvError::Empty) => return,
            Err(_) => self.message = "Connection interrupted. Try again.".into(),
            Ok(Err(error)) => self.message = error,
            Ok(Ok(Found::Nearby(nearby))) => self.nearby = nearby,
            Ok(Ok(Found::Devices(mut home, devices))) => {
                let before = home.devices.len();
                home.devices.retain(|id, _| devices.iter().any(|d| d.entity_id == *id));
                if home.devices.len() < before {
                    self.message = "Some saved devices are missing. Saving now will remove them.".into();
                }
                self.found = Some((home, devices));
                self.filter.clear();
            }
        }
        self.waiting = None;
    }

    pub(super) fn show(&mut self, ui: &mut Ui, vault: &Vault, rt: &Handle) {
        self.poll();
        let busy = self.waiting.is_some();
        ui.add_enabled_ui(!busy, |ui| {
            if !self.saved.is_empty() {
                ui.label(RichText::new("My connections").font(bold(14.0)));
                for i in 0..self.saved.len() {
                    let h = &self.saved[i];
                    let label = format!("{}   ·   {}   ·   {} selected", h.kind.label(), h.url, h.devices.len());
                    if hud::device(ui, &label, self.address == h.url && self.kind == h.kind).clicked() {
                        self.choose(h.kind, h.url.clone());
                    }
                }
                hud::rule(ui);
            }
            ui.horizontal_wrapped(|ui| {
                for kind in [Kind::Shelly, Kind::Wled, Kind::Assistant] {
                    if hud::key_on(ui, kind.label(), self.kind == kind).clicked() && kind != self.kind {
                        self.choose(kind, String::new());
                    }
                }
            });
            let hint = match self.kind {
                Kind::Assistant => "Connect a hub for lights, plugs, fans, blinds, thermostats, sensors and scenes.",
                Kind::Wled => "Connect a WLED strip directly. Colour sets a solid colour on its main segment.",
                Kind::Shelly => "Connect a Shelly on the same Wi-Fi, including the 1 Mini Gen3. No hub needed.",
            };
            muted(ui, hint);
            if self.kind == Kind::Shelly {
                if hud::key(ui, "Find Shellys on Wi-Fi").clicked() {
                    self.nearby.clear();
                    self.start(rt, async { smart_home::nearby().await.map(Found::Nearby) });
                }
                let mut picked = None;
                for (url, name) in &self.nearby {
                    if hud::device(ui, &format!("{name}   ·   {url}"), self.address == *url).clicked() {
                        picked = Some(url.clone());
                    }
                }
                if let Some(url) = picked {
                    self.choose(Kind::Shelly, url);
                }
            }
            ui.label("Local address");
            let example = if self.kind == Kind::Assistant { "http://homeassistant.local:8123" } else { "Device IP or local hostname" };
            let changed = hud::slot(ui, egui::TextEdit::singleline(&mut self.address).hint_text(example).desired_width(300.0)).changed();
            if changed {
                // Typing another host must never carry a pasted token across.
                self.token.clear();
                self.found = None;
                self.message.clear();
            }
            let stored = self.saved.iter().position(|h| h.url == self.address && h.kind == self.kind);
            if self.kind != Kind::Wled {
                ui.label(if self.kind == Kind::Assistant { "Long-lived access token" } else { "Local device password (if set)" });
                if secret_field(ui, &mut self.token, stored.is_some_and(|i| self.saved[i].has_token())) {
                    self.found = None;
                    self.message.clear();
                }
                if self.kind == Kind::Assistant {
                    muted(ui, "Create one in your Home Assistant profile under Security. Use HTTPS or a trusted LAN.");
                }
            }
            ui.horizontal_wrapped(|ui| {
                if hud::key(ui, if busy { "Checking…" } else { "Read devices" }).clicked() {
                    match Home::connection(&self.saved, self.kind, &self.address, &self.token) {
                        Ok(mut home) => self.start(rt, async move {
                            let devices = home.discover().await?;
                            Ok(Found::Devices(home, devices))
                        }),
                        Err(error) => self.message = error,
                    }
                }
                if let Some(index) = stored {
                    if hud::key_alert(ui, "Forget connection").clicked() {
                        self.store(vault, &self.saved[index].clone(), true);
                    }
                }
            });
        });
        if self.waiting.is_some() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
        }
        if !self.message.is_empty() {
            ui.label(&self.message);
        }
        if let Some((home, devices)) = &mut self.found {
            hud::rule(ui);
            if devices.is_empty() {
                muted(ui, "Connected. No supported devices found.");
                return;
            }
            let save = ui
                .horizontal_wrapped(|ui| {
                    let clicked = hud::key_on(ui, "Save selection", true).clicked();
                    ui.label(RichText::new(format!("{} of {} selected", home.devices.len(), devices.len())).font(bold(14.0)));
                    clicked
                })
                .inner;
            muted(ui, "Select only devices safe for voice control. Give each a spoken name, such as Desk lamp.");
            if devices.len() > 5 {
                text_field(ui, &mut self.filter, "Filter by name or device ID");
            }
            let filter = self.filter.to_lowercase();
            for d in devices.iter() {
                let id = &d.entity_id;
                let name = d.name();
                if !filter.is_empty() && !name.to_lowercase().contains(&filter) && !id.contains(&filter) {
                    continue;
                }
                ui.push_id(id, |ui| {
                    let mut on = home.devices.contains_key(id);
                    if hud::toggle(ui, &mut on, format!("{}   ·   {}", name, d.reading())).on_hover_text(id).changed() {
                        if on {
                            home.devices.insert(id.clone(), Selection { name: name.to_string(), lamp: false });
                        } else {
                            home.devices.remove(id);
                        }
                    }
                    if let Some(selection) = home.devices.get_mut(id) {
                        ui.label("Spoken name");
                        text_field(ui, &mut selection.name, "Spoken name");
                        if d.domain() == "switch" {
                            hud::toggle(ui, &mut selection.lamp, "Controls a light (include in “all lights”)");
                        }
                    }
                });
            }
            if save {
                let home = home.clone();
                self.store(vault, &home, false);
            }
        }
    }

    fn store(&mut self, vault: &Vault, home: &Home, forget: bool) {
        if smart_home::guarded() {
            return;
        }
        match home.save(vault, forget) {
            Ok(()) => {
                *self = Self::new(vault);
                self.message = if forget { "Connection forgotten." } else { "Saved. Try saying “List my smart home devices”." }.into();
            }
            Err(e) => self.message = e,
        }
    }
}

#[cfg(test)]
#[tokio::test]
async fn smart_home_hub_uses_a_masked_field_and_fits_long_discovery_names() {
    use crate::visual_ui_verifier::{self as visual, Stage};
    let _look = crate::holo_theme::look_for_pictures();
    let vault = Vault::in_memory();
    let mut setup = Setup::new(&vault);
    let mut home = Home::connection(&[], Kind::Shelly, "192.168.10.8", "").unwrap();
    setup.address = home.url.clone();
    setup.token = "fake-secret".into();
    let device: Device = serde_json::from_value(serde_json::json!({"entity_id":"switch.desk","state":"off","attributes":{"friendly_name":"Desk lamp"}})).unwrap();
    home.devices.insert(device.entity_id.clone(), Selection { name: "Desk lamp".into(), lamp: true });
    setup.found = Some((home, vec![device]));
    for width in [540., 400.] {
        setup.nearby.insert(setup.address.clone(), if width < 500. { "shelly.fixture".repeat(12) } else { "shelly1minig3-desk.local".into() });
        let mut stage = Stage::new(egui::vec2(width + 54., 465.));
        let frame = stage.frames(4, &mut |ctx| {
            egui::Window::new("hub").title_bar(false).fixed_pos(egui::pos2(20., 20.)).fixed_size(egui::vec2(width, 405.)).show(ctx, |ui| {
                setup.show(ui, &vault, &Handle::current());
            });
        });
        stage.raster(&frame).save(&format!("hub_smart_home_{width}"));
        assert!(frame.find_text("fake-secret").is_empty());
        for text in ["Desk lamp", "Controls a light", "Local address", "1 of 1", "Spoken name"] {
            assert!(!frame.find_text(text).is_empty(), "{text} at {width}");
        }
        assert_eq!(visual::clipped_text(&frame), Vec::<String>::new(), "at {width}");
        assert_eq!(visual::text_over_text(&frame), Vec::<String>::new(), "at {width}");
    }
    assert!(super::Tab::of(Some(smart_home::TOOL)) == super::Tab::Home);
}
