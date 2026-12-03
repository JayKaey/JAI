//! `DUPLICATES // <folder>`: the groups of files with the same content (`duplicates::scan`), the
//! most space wasted first. Sir switches on the copies that are to go; nothing is switched on
//! for him and the last copy of a group cannot be; the alert key sends what he chose to the
//! Recycle Bin (KDE: the Trash).

use super::{strip_ink, strip_muted};
use crate::duplicates::{self, View};
use crate::file_ops::human_size;
use crate::holo::{self, Face};
use crate::holo_ui;
use eframe::egui::{self, Frame, Margin, RichText, Ui, ViewportBuilder, ViewportClass, ViewportCommand, ViewportId};
use std::sync::Arc;
use std::time::Duration;

const ID: &str = "duplicates";
/// The groups drawn, at most (the rest waste less: these come first).
const SHOWN: usize = 200;

fn title(v: &View) -> String {
    format!("Duplicates // {}", v.folder.file_name().map_or_else(|| v.folder.display().to_string(), |n| n.to_string_lossy().into_owned()))
}

fn body(ui: &mut Ui) {
    let Some(v) = duplicates::view(|v| v.clone()) else { return };
    crate::holo_block::set_lamp(ID, if v.scanning { crate::holo_block::Lamp::Busy } else { crate::holo_block::Lamp::Good });
    let copies: usize = v.groups.iter().map(|g| g.files.len() - 1).sum();
    let wasted: u64 = v.groups.iter().map(duplicates::Group::wasted).sum();
    ui.label(RichText::new(format!("{} GROUPS · {copies} COPIES · {} WASTED", v.groups.len(), human_size(wasted).to_uppercase())).font(holo::font(Face::Label, 9.0)).color(strip_ink()));
    ui.label(RichText::new(v.folder.display().to_string()).font(holo::font(Face::Mono, 11.0)).color(strip_muted()));
    ui.add_space(6.0);
    let footer = crate::holo_kit::KEY_H + 34.0;
    if v.scanning || v.groups.is_empty() {
        let r = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(ui.available_width(), (ui.available_height() - footer).max(60.0)));
        crate::holo_block::empty(ui, r, if v.scanning { "Reading the files and comparing those of the same size." } else { "No duplicates here: every file is the only one of its kind." });
        ui.allocate_rect(r, egui::Sense::hover());
        if v.scanning {
            ui.ctx().request_repaint_after(Duration::from_millis(250));
        }
    } else {
        ui.label(RichText::new("Switch on the copies that are to go. The last of each stays.").font(holo::font(Face::Body, 12.0)).color(strip_muted()));
        let area = egui::ScrollArea::vertical().max_height((ui.available_height() - footer).max(60.0)).auto_shrink([false, false]);
        crate::holo_block::faded(ui, area, |ui| {
            for (i, group) in v.groups.iter().take(SHOWN).enumerate() {
                holo_ui::head(ui, &format!("{:02} · {} COPIES · {} EACH", i + 1, group.files.len(), human_size(group.size).to_uppercase()));
                let kept = group.files.iter().filter(|f| !v.ticked.contains(*f)).count();
                for file in &group.files {
                    let on = v.ticked.contains(file);
                    let shown = duplicates::shown(&v.folder, file);
                    let text = super::disk_map_view::fit(ui.ctx(), &shown, &holo::font(Face::Body, 13.5), ui.available_width() - 64.0, true).unwrap_or_default();
                    let row = ui.add_enabled_ui(on || kept > 1, |ui| holo_ui::item_toggle(ui, &text, on)).inner;
                    if row.on_hover_text(file.display().to_string()).clicked() {
                        duplicates::flip(file);
                    }
                }
            }
            if v.groups.len() > SHOWN {
                ui.label(RichText::new(format!("And {} smaller groups: these first.", v.groups.len() - SHOWN)).font(holo::font(Face::Body, 12.0)).color(strip_muted()));
            }
        });
    }
    ui.add_space(6.0);
    let freed: u64 = v.groups.iter().map(|g| g.size * g.files.iter().filter(|f| v.ticked.contains(*f)).count() as u64).sum();
    ui.horizontal(|ui| {
        let label = format!("MOVE {} TO THE {}", v.ticked.len(), duplicates::BIN.to_uppercase());
        if ui.add_enabled_ui(!v.ticked.is_empty(), |ui| holo_ui::key_alert(ui, label)).inner.clicked() {
            std::thread::spawn(duplicates::trash_ticked);
        }
        if freed > 0 {
            ui.label(RichText::new(format!("{} FREED", human_size(freed).to_uppercase())).font(holo::font(Face::Label, 9.0)).color(strip_ink()));
        }
    });
    if !v.said.is_empty() {
        ui.label(RichText::new(&v.said).font(holo::font(Face::Body, 13.0)).color(strip_ink()));
    }
}

/// The window while a search for duplicates is open (a block on the board in a session without
/// windows).
pub(super) fn show(ctx: &egui::Context) {
    let viewport = ViewportId::from_hash_of("jai_duplicates");
    // (Closed while it was its own window: it plays its exit first.)
    if !super::detached_keep(ctx, viewport, duplicates::is_open()) {
        crate::hud_dock::forget(ID);
        return;
    }
    let Some(title) = duplicates::view(|v| v.as_ref().map(title)) else { return };
    if !crate::hud_dock::adopt(ID) {
        if super::hud_block_window(ctx, ID, &title, [600.0, 520.0], body).close {
            duplicates::close();
        }
        return;
    }
    let mut builder = ViewportBuilder::default().with_title("Duplicates — J.A.I.").with_app_id("jai").with_inner_size([620.0, 560.0]).with_min_inner_size([480.0, 360.0]).with_decorations(false);
    if let Some(icon) = super::window_icon() {
        builder = builder.with_icon(Arc::new(icon));
    }
    let builder = super::for_test_session(builder);
    ctx.show_viewport_deferred(viewport, builder, move |ctx, class| {
        crate::crash_guard::guard("duplicates", || {
            if ctx.input(|i| i.viewport().close_requested()) || (!duplicates::is_open() && !super::detached_leaving(ctx)) {
                duplicates::close();
                ctx.send_viewport_cmd(ViewportCommand::Visible(false));
                ctx.request_repaint_of(ViewportId::ROOT);
                return;
            }
            if class == ViewportClass::Embedded {
                egui::Window::new("Duplicates").show(ctx, body);
            } else {
                egui::CentralPanel::default().frame(Frame::none().fill(super::block_slate()).inner_margin(Margin::same(14.0))).show(ctx, |ui| {
                    if super::detached_title_bar(ui, ctx, ID, &title) {
                        duplicates::close();
                    }
                    body(ui);
                });
                super::paint_window_border(ctx);
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::duplicates::Group;
    use crate::visual_ui_verifier::{self as visual, Stage};
    use std::path::PathBuf;

    /// Three groups, one copy switched on, a long name cut in its middle: every line whole, no
    /// text over text, and the key says how many go where.
    #[test]
    fn the_duplicates_window_lists_the_groups_and_what_goes() {
        let _look = crate::holo_theme::look_for_pictures();
        let root = PathBuf::from(if cfg!(windows) { r"C:\Users\Max\Downloads" } else { "/home/max/Downloads" });
        let at = |name: &str| root.join(name);
        let groups = vec![
            Group { size: 734_003_200, files: vec![at("ubuntu-24.04-desktop-amd64.iso"), at("old").join("ubuntu-24.04-desktop-amd64 (1).iso")] },
            Group { size: 4_404_019, files: vec![at("Musterstadt holiday 2026 - the long walk along the river at sunset, seen from the old bridge.jpg"), at("IMG_12345.jpg"), at("IMG_12345 (2).jpg")] },
            Group { size: 81_920, files: vec![at("invoice.pdf"), at("invoice (1).pdf")] },
        ];
        let ticked = [at("old").join("ubuntu-24.04-desktop-amd64 (1).iso")].into_iter().collect();
        duplicates::view(|v| *v = Some(View { folder: root.clone(), groups, ticked, ..View::default() }));
        let mut stage = Stage::new(egui::vec2(660.0, 600.0));
        let frame = stage.frames(4, &mut |ctx| {
            egui::Window::new("duplicates window").title_bar(false).fixed_pos(egui::pos2(20.0, 20.0)).fixed_size(egui::vec2(600.0, 540.0)).show(ctx, body);
        });
        stage.raster(&frame).save("panel_duplicates");
        duplicates::view(|v| *v = None);
        assert_eq!(visual::clipped_text(&frame), Vec::<String>::new());
        assert_eq!(visual::text_over_text(&frame), Vec::<String>::new());
        let key = format!("MOVE 1 TO THE {}", duplicates::BIN.to_uppercase());
        for text in ["3 GROUPS", "WASTED", "01 · 2 COPIES", "IMG_12345.jpg", "invoice (1).pdf", "\u{2026}", key.as_str(), "700.0 MB FREED"] {
            assert!(!frame.find_text(text).is_empty(), "{text} is not in the duplicates window");
        }
    }
}
