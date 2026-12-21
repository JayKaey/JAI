//! Native print and electronics windows. No device polls or renders while closed.
use crate::{
    circuits, esp_desk,
    holo::{self, Face},
    holo_ui,
    print_check::{Placement, BED},
    printing::Sheet,
};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Rect, RichText, Sense, Ui};
use std::sync::{Arc, Mutex};

static PRINT: Mutex<Option<Arc<Sheet>>> = Mutex::new(None);
const PRINT_ID: &str = "print_desk";

pub fn printer_open() -> bool {
    super::lock(&PRINT).is_some()
}
pub fn printer_size() -> Option<[f32; 3]> {
    Some(super::lock(&PRINT).as_ref()?.placement?.original)
}

pub fn show_print(sheet: Sheet) {
    *super::lock(&PRINT) = Some(Arc::new(sheet));
    crate::hud_dock::cancel_close(PRINT_ID);
    super::refresh();
}

fn text(ui: &mut Ui, words: &str, face: Face, px: f32, colour: Color32) {
    ui.add(egui::Label::new(RichText::new(words).font(holo::font(face, px)).color(colour)).wrap());
}

fn ask(ui: &mut Ui, label: &str, order: &str) {
    if holo_ui::key(ui, label).on_hover_text(order).clicked() {
        super::ask(order);
    }
}

fn diagram(ui: &mut Ui, placement: Placement) {
    let [w, d] = placement.footprint();
    let h = placement.axes[2];
    let t = holo::theme();
    let width = ui.available_width();
    let side = (width * 0.45).clamp(64., 194.);
    let (area, _) = ui.allocate_exact_size(vec2(width, side + 50.), Sense::hover());
    if !ui.is_rect_visible(area) {
        return;
    }
    let p = ui.painter_at(area);
    let scale = side / BED.max(w).max(d).max(h);
    let bed = BED * scale;
    for (col, name, extent) in [(0.25, "TOP   /   X Y", d), (0.75, "FRONT   /   X Z", h)] {
        let c = pos2(area.left() + col * width, area.top() + 22. + side * 0.5);
        let mut frame = Rect::from_center_size(c, vec2(bed, bed));
        let mut model = Rect::from_center_size(c, vec2(scale * w, scale * extent));
        if name.starts_with("FRONT") {
            let base = c.y + scale * BED.max(h) * 0.5;
            frame = frame.translate(vec2(0., base - frame.bottom()));
            model = model.translate(vec2(0., base - model.bottom()));
        }
        let colour = if w > BED + 0.0001 || extent > BED + 0.0001 { t.alert() } else { t.accent() };
        holo::text(&p, pos2(c.x, area.top() + 6.), Align2::CENTER_CENTER, Face::Label, name, 9., t.muted());
        for i in 0..=8 {
            let amount = i as f32 / 8.;
            let ink = holo::a(
                t.ink(),
                if i % 8 == 0 {
                    0.64
                } else if i == 4 {
                    0.30
                } else {
                    0.12
                },
            );
            let x = frame.left() + amount * bed;
            let y = frame.top() + amount * bed;
            holo::rule(&p, pos2(x, frame.top()), pos2(x, frame.bottom()), ink);
            holo::rule(&p, pos2(frame.left(), y), pos2(frame.right(), y), ink);
        }
        let rotated = placement.diagonal && name.starts_with("TOP");
        let outline = if rotated { Rect::from_center_size(c, vec2(placement.axes[0], placement.axes[1]) * scale) } else { model };
        let mut corners = [outline.min, outline.right_top(), outline.max, outline.left_bottom()];
        if rotated {
            let rot = egui::emath::Rot2::from_angle(std::f32::consts::FRAC_PI_4);
            corners = corners.map(|pos| c + rot * (pos - c));
        }
        p.add(egui::Shape::convex_polygon(corners.to_vec(), holo::a(colour, 0.11), egui::Stroke::NONE));
        holo::outline(&p, &corners, colour);
        for at in corners {
            p.rect_filled(Rect::from_center_size(at, vec2(3., 3.)), 0., colour);
        }
        let caption = format!("{w:.1} × {extent:.1} mm");
        holo::text(&p, pos2(c.x, area.bottom() - 11.), Align2::CENTER_CENTER, Face::Mono, &caption, 13., colour);
    }
}

fn tray(ui: &mut Ui) {
    let id = ui.make_persistent_id("tray_mm");
    let mut size = ui.data(|d| d.get_temp::<[u32; 3]>(id)).unwrap_or([100, 60, 30]);
    ui.horizontal_wrapped(|ui| {
        for (prefix, n) in ["W ", "D ", "H "].into_iter().zip(&mut size) {
            ui.add(holo_ui::Number::new(n).prefix(prefix).suffix(" mm").range(6..=256));
        }
    });
    let [x, d, h] = size;
    ui.data_mut(|s| s.insert_temp(id, size));
    text(ui, &format!("Inside {} × {} × {} mm    /    2 mm walls and floor", x - 4, d - 4, h - 2), Face::Body, 14., holo::theme().ink());
    diagram(ui, Placement::as_placed(size.map(|v| v as f32)));
    ui.horizontal_wrapped(|ui| {
        ask(ui, "CHECK FIT", &format!("Will {x} by {d} by {h} mm fit my printer?"));
        ask(ui, "SAVE TRAY STL", &format!("Make a {x} by {d} by {h} mm parts tray"));
    });
}

fn printer(ui: &mut Ui, s: &Sheet) {
    let t = holo::theme();
    crate::holo_block::faded(ui, egui::ScrollArea::vertical().id_salt(PRINT_ID), |ui| {
        ui.horizontal_wrapped(|ui| {
            text(ui, "ELEGOO  /  CENTAURI 2", Face::Label, 11., t.accent());
            text(ui, "256×256×256 mm", Face::Mono, 14., t.ink());
        });
        ui.add_space(6.);
        ui.horizontal_wrapped(|ui| {
            ask(ui, "FIRST PRINT", "Open my 3D print desk");
            ask(ui, "CHECK MODEL", "Check this model for printing");
            ask(ui, "LATEST STL", "Check my latest STL");
            ask(ui, "G-CODE", "Check my latest G-code");
            ask(ui, "SPOOLS", "Show my filament stock");
        });
        ui.add_space(8.);
        holo_ui::head(ui, &s.item.to_uppercase());
        text(ui, &s.answer, Face::Strong, 18., t.ink());
        if let Some(placement) = s.placement {
            ui.add_space(8.);
            diagram(ui, placement);
        }
        for line in s.body.lines() {
            ui.add_space(4.);
            text(ui, line, Face::Body, 15., t.ink());
        }
        ui.add_space(10.);
        holo_ui::fold(ui, "tray", "DESIGN A PARTS TRAY", false, tray);
        holo_ui::head(ui, "TROUBLESHOOT");
        ui.horizontal_wrapped(|ui| {
            ask(ui, "FIRST LAYER", "My first layer is not sticking");
            ask(ui, "LIFTING CORNERS", "My print is warping");
            ask(ui, "FINE STRINGS", "My print is stringing");
        });
    });
}

fn connections(ui: &mut Ui, d: &esp_desk::Desk, s: &circuits::Sketch) {
    let t = holo::theme();
    let id = ui.make_persistent_id(("wired", d.pin_map().key, &s.wires));
    let mut done = ui.data(|data| data.get_temp::<u128>(id)).unwrap_or(0);
    let width = ui.available_width();
    ui.horizontal_wrapped(|ui| {
        text(ui, &format!("{:02} / {:02}   CONNECTED", done.count_ones(), s.wires.len()), Face::Label, 9., t.accent());
        text(ui, "Select a wire as you connect it.", Face::Body, 13., t.muted());
        if done != 0 && holo_ui::link(ui, "RESET").clicked() {
            done = 0
        }
    });
    for (i, [a, b, c]) in s.wires.iter().enumerate() {
        let narrow = width < 560. && {
            let label = |s: &str| holo::galley(ui.painter(), Face::Strong, s, 14., t.ink()).size().x;
            let gap = 26. + holo::galley(ui.painter(), Face::Mono, b, 12., t.ink()).size().x * 0.5;
            34. + label(a) + gap > width * 0.44 || 6. + label(c) + gap > width * 0.56
        };
        let (r, response) = ui.allocate_exact_size(vec2(width, if narrow { 49. } else { 31. }), Sense::click());
        if response.clicked() {
            done ^= 1u128 << i;
        }
        if !ui.is_rect_visible(r) {
            continue;
        }
        let p = ui.painter_at(r);
        let checked = done & (1u128 << i) != 0;
        let y = r.center().y;
        let from = r.left() + 34.;
        let ink = if checked { t.muted() } else { t.ink() };
        let colour = if checked { t.accent() } else { t.muted() };
        if response.hovered() || checked {
            p.rect_filled(r, 0., holo::a(t.accent(), if checked { 0.08 } else { 0.04 }));
        }
        let index = if checked { "OK".to_owned() } else { format!("{:02}", i + 1) };
        holo::text(&p, pos2(r.left() + 6., y), Align2::LEFT_CENTER, Face::Mono, &index, 13., colour);
        let offset = if narrow { 11. } else { 0. };
        let left = holo::text(&p, pos2(from, y - offset), Align2::LEFT_CENTER, Face::Strong, a, 14., ink);
        let right = holo::text(&p, pos2(r.right() - 6., y + offset), Align2::RIGHT_CENTER, Face::Strong, c, 14., ink);
        let text_at = if narrow { pos2(from, y + offset) } else { pos2(r.left() + width * 0.44, y) };
        let mid = holo::text(&p, text_at, if narrow { Align2::LEFT_CENTER } else { Align2::CENTER_CENTER }, Face::Mono, b, 12., colour);
        for (start, end, line_y) in
            [(left.right() + 11., if narrow { r.right() - 8. } else { mid.left() - 10. }, y - offset), (mid.right() + 10., right.left() - 11., y + offset)]
        {
            if end > start {
                holo::rule(&p, pos2(start, line_y), pos2(end, line_y), colour);
                for x in [start, end] {
                    p.circle_filled(pos2(x, line_y), 2., colour);
                }
            }
        }
        holo::rule(&p, r.left_bottom(), r.right_bottom(), holo::a(t.ink(), 0.09));
    }
    ui.data_mut(|data| data.insert_temp(id, done));
}

fn modules(ui: &mut Ui, d: &esp_desk::Desk) {
    ui.horizontal_wrapped(|ui| {
        for &name in circuits::MODULES {
            let on = d.recipe.has(name);
            if holo_ui::key_on(ui, name, on).clicked() {
                let action = if on { "Remove" } else { "Add" };
                super::ask(&format!("{action} ESP32 module {name}"));
            }
        }
    });
    ui.horizontal_wrapped(|ui| {
        ask(ui, "WEATHER STATION", "Show my ESP32 weather station wiring");
        if holo_ui::key(ui, "OWN SKETCH").clicked() {
            super::prefill_console("Load my ESP32 sketch ".into())
        }
        if holo_ui::key(ui, "CUSTOM PROGRAM").clicked() {
            super::prefill_console("Write a custom ESP32 program that ".into())
        }
    });
}

fn electronics(ui: &mut Ui, d: &esp_desk::Desk) -> bool {
    let t = holo::theme();
    let mut flash = false;
    crate::holo_block::faded(ui, egui::ScrollArea::vertical().id_salt(esp_desk::ID), |ui| {
        let name = d.board().map_or("CHOOSE YOUR BOARD", |b| b.name);
        ui.horizontal_wrapped(|ui| {
            text(ui, &name.to_uppercase(), Face::Label, 10., t.accent());
            text(ui, d.target.as_ref().map_or("USB not selected", |p| p.address.as_str()), Face::Mono, 13., t.muted());
        });
        ui.add_space(4.);
        ui.add_enabled_ui(!d.busy, |ui| {
            ui.horizontal_wrapped(|ui| {
                if holo_ui::key_on(ui, "AUTO", d.manual.is_none()).clicked() {
                    super::ask("Select ESP32 board auto")
                }
                for (&b, label) in circuits::BOARDS.iter().zip(["DEVKITC", "DOIT V1", "S3", "C3", "C6", "NANO"]) {
                    if holo_ui::key_on(ui, label, d.manual == Some(b)).on_hover_text(b.name).clicked() {
                        super::ask(&format!("Select ESP32 board {}", b.key));
                    }
                }
                ask(ui, "SCAN USB", "Detect my ESP32");
            });
            if !d.ports.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    for (i, p) in d.ports.iter().enumerate() {
                        let hint = p.board.map_or(if p.ambiguous { "Several matches" } else { "USB serial adapter" }, |b| b.name);
                        if holo_ui::key_on(ui, &p.address, Some(p) == d.target.as_ref()).on_hover_text(hint).clicked() {
                            super::ask(&format!("Select ESP32 port {}", i + 1));
                        }
                    }
                });
            }
        });
        ui.add_space(5.);
        text(ui, &d.status, Face::Body, 15., t.ink());
        if d.board().is_some_and(|b| b.key == "nano") {
            text(ui, "Nano uses GPIO numbering. Match D and A labels. Check numeric pins in imported sketches.", Face::Strong, 14., t.warn());
        }
        if let Some(build) = &d.review {
            if let Some(p) = &build.target {
                ui.horizontal_wrapped(|ui| {
                    if build.fresh() {
                        flash = holo_ui::key_alert(ui, format!("FLASH {}", p.address)).clicked();
                    } else {
                        text(ui, "Review expired", Face::Strong, 14., t.warn());
                    }
                    ask(ui, "CANCEL", "Open the ESP32 workbench");
                });
            }
        }
        ui.add_space(5.);
        ui.add_enabled_ui(!d.busy, |ui| {
            holo_ui::fold(ui, "parts", "CHOOSE MODULES", d.sketch.is_none(), |ui| modules(ui, d));
        });
        let Some(s) = &d.sketch else { return };
        if let Some(path) = &d.file {
            text(ui, &path.to_string_lossy(), Face::Mono, 12., t.muted());
        }
        let id = ui.make_persistent_id(("source_view", d.last));
        let mut code = ui.data(|data| data.get_temp::<bool>(id)).unwrap_or(d.show_code) || d.imported;
        ui.horizontal_wrapped(|ui| {
            if !d.imported && holo_ui::key_on(ui, "WIRING", !code).clicked() {
                code = false;
            }
            if holo_ui::key_on(ui, "CODE", code).clicked() {
                code = true;
            }
            // Keep each key in the wrapping row. A nested group makes them one wide widget.
            if d.busy || d.board().is_none() {
                ui.disable();
            }
            if d.file.is_none() {
                ask(ui, "SAVE", "Save my ESP32 sketch");
            }
            ask(ui, "BUILD", "Compile my ESP32 sketch");
            if d.review.is_none() {
                if d.target.is_none() {
                    ui.disable();
                }
                ask(ui, "PREPARE UPLOAD", "Prepare the upload to my ESP32");
            }
        });
        ui.data_mut(|data| data.insert_temp(id, code));
        if !s.libraries.is_empty() {
            text(ui, &format!("Libraries    /    {}", s.libraries.join(", ")), Face::Body, 13., t.muted());
        }
        if code {
            if d.imported {
                text(ui, &s.notes.join("\n"), Face::Body, 14., t.muted());
            }
            let snippet = crate::crash_guard::clip(&s.code, 20_000);
            if snippet.len() < s.code.len() {
                text(ui, "First 20,000 characters shown. Check the full file before building.", Face::Strong, 13., t.warn());
            }
            text(ui, snippet, Face::Mono, 13., t.ink());
        } else {
            if d.board().is_none() {
                text(ui, "DEVKITC EXAMPLE   /   SELECT A BOARD BEFORE WIRING", Face::Label, 9., t.warn());
            }
            if let Some(first) = s.notes.first() {
                text(ui, first, Face::Body, 14., t.ink());
            }
            ui.add_space(6.);
            connections(ui, d, s);
            ui.add_space(6.);
            for note in s.notes.iter().skip(1) {
                text(ui, note, Face::Body, 14., t.ink());
            }
        }
    });
    flash
}

pub(super) fn show(ctx: &egui::Context, rt: &tokio::runtime::Handle) {
    let sheet = super::lock(&PRINT).clone();
    if let Some(s) = sheet {
        if super::block(ctx, PRINT_ID, "3D Print Desk", [642., 655.], |ui| printer(ui, &s)) {
            *super::lock(&PRINT) = None;
            crate::hud_dock::forget(PRINT_ID);
        }
    }
    if let Some(d) = esp_desk::view() {
        let mut flash = false;
        if super::block(ctx, esp_desk::ID, "ESP32 Workbench", [754., 734.], |ui| flash = electronics(ui, &d)) {
            esp_desk::close();
        } else if flash {
            if let Some(review) = d.review.clone() {
                rt.spawn(esp_desk::flash(review));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn maker_windows_fit_and_expose_real_connections() {
        let _look = crate::holo_theme::look_for_pictures();
        let _dock = crate::hud_dock::test_lock();
        let d = esp_desk::example();
        let s = Sheet::measured("Parts tray", crate::print_check::inspect(&crate::print_check::tray([174., 104., 45.]).unwrap()).unwrap());
        let angled = Sheet::measured("Long part", crate::print_check::fit([300., 20., 25.]).unwrap());
        for (name, size, is_print) in [
            ("esp32_wiring", vec2(768., 735.), false),
            ("centauri_fit", vec2(665., 649.), true),
            ("esp32_compact", vec2(405., 652.), false),
            ("centauri_compact", vec2(360., 651.), true),
        ] {
            let mut snap = crate::ui_snapshot::Snapshot::new(size);
            let mut extent = 0.;
            let image = snap.render(3, |ctx| {
                egui::CentralPanel::default().frame(egui::Frame::none().fill(super::super::block_slate()).inner_margin(egui::Margin::same(16.))).show(
                    ctx,
                    |ui| {
                        if is_print {
                            printer(ui, if size.x < 400. { &angled } else { &s });
                        } else {
                            assert!(!electronics(ui, &d));
                        }
                        extent = ui.min_rect().right();
                    },
                );
            });
            image.save(name);
            assert!(extent <= size.x + 1., "{name} extends to {extent}");
            assert!(image.brightness(snap.screen()) > 0.);
        }
    }
}
