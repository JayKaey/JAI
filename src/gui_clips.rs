//! `CLIPS`: his clips as pictures (`clip_shelf`), the newest first. A click chooses one, two clicks play it, and the keys
//! below are for the chosen one.

use super::{strip_ink, strip_muted};
use crate::clip_shelf::{self, Clip, Edit};
use crate::file_ops::human_size;
use crate::holo::{self, Face};
use crate::holo_ui;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Frame, Margin, Rect, RichText, Ui, Vec2, ViewportBuilder, ViewportClass, ViewportCommand, ViewportId};
use serde_json::{json, Value};

pub(super) const ID: &str = "clips";
/// A card is at least this wide.
const CARD: f32 = 216.0;
const GAP: f32 = 12.0;

fn card(ui: &mut Ui, clip: &Clip, chosen: bool, wide: f32) -> egui::Response {
    let high = (wide * 9.0 / 16.0).floor();
    let (r, resp) = ui.allocate_exact_size(vec2(wide, high + 41.0), egui::Sense::click());
    if !ui.is_rect_visible(r) {
        return resp;
    }
    let (t, p) = (holo::theme(), ui.painter());
    let picture = Rect::from_min_size(r.min, vec2(wide, high));
    p.rect_filled(picture, 0.0, holo::a(t.ink(), 0.04));
    if let Some(texture) = &clip.texture {
        p.image(texture.id(), picture.shrink(1.0), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    }
    let tag = |words: &str, colour: Color32, at: Align2| {
        let g = holo::galley(p, Face::Figure, words, 12.0, colour);
        let r = at.align_size_within_rect(g.size() + vec2(10.0, 4.0), picture.shrink(5.0));
        p.rect_filled(r, 0.0, holo::a(t.void(), 0.82));
        p.galley(r.min + vec2(5.0, 2.0), g, colour);
    };
    if let Some(secs) = clip.secs.filter(|secs| *secs > 0.0) {
        tag(&format!("{}:{:02}", secs.round() as u64 / 60, secs.round() as u64 % 60), t.ink(), Align2::RIGHT_BOTTOM);
    }
    holo::outline(p, &holo::plate(picture, [0.0; 4]), if chosen { t.accent() } else { holo::a(t.ink(), if resp.hovered() { 0.7 } else { 0.28 }) });
    let name = super::disk_map_view::fit(ui.ctx(), &clip.name(), &holo::font(Face::Body, 13.5), wide, true).unwrap_or_default();
    holo::text(p, picture.left_bottom() + vec2(0.0, 5.0), Align2::LEFT_TOP, Face::Body, &name, 13.5, if chosen { t.accent() } else { strip_ink() });
    let when = clip.at.format("%d %b · %H:%M");
    holo::text(p, picture.left_bottom() + vec2(0.0, 23.0), Align2::LEFT_TOP, Face::Figure, &format!("{when} · {}", human_size(clip.bytes)), 11.0, strip_muted());
    resp
}

/// The window's content; `act` carries out what a key says of the chosen clip (`save_instant_replay`).
fn body(ui: &mut Ui, act: &dyn Fn(Value)) {
    let ctx = ui.ctx().clone();
    let shelf = clip_shelf::view(|shelf| {
        for clip in shelf.clips.iter_mut().filter(|clip| clip.texture.is_none()) {
            clip.texture = clip.image.clone().map(|image| ctx.load_texture("clip", image, egui::TextureOptions::LINEAR));
        }
        shelf.clone()
    });
    let looking = shelf.busy || shelf.clips.iter().any(|clip| clip.secs.is_none());
    crate::holo_block::set_lamp(ID, if looking { crate::holo_block::Lamp::Busy } else { crate::holo_block::Lamp::Good });
    let more = if shelf.all > shelf.clips.len() { format!(" · THE {} NEWEST", shelf.clips.len()) } else { String::new() };
    ui.label(RichText::new(format!("{} CLIPS · {}{more}", shelf.all, human_size(shelf.bytes).to_uppercase())).font(holo::font(Face::Label, 9.0)).color(strip_ink()));
    ui.add_space(8.0);
    // (On a phone held upright its keys need three rows; the TV has none.)
    let foot = match super::far::seat() {
        super::far::Seat::Pc => crate::holo_ui::key_h() + if shelf.said.is_empty() { 36.0 } else { 56.0 },
        super::far::Seat::Phone => (if super::far::narrow() { 3.0 } else { 1.0 }) * (crate::holo_ui::key_h() + 6.0) + if shelf.said.is_empty() { 14.0 } else { 34.0 },
        super::far::Seat::Tv => 0.0,
    };
    let height = (ui.available_height() - foot).max(120.0);
    if shelf.clips.is_empty() {
        let r = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), height));
        crate::holo_block::empty(ui, r, "No clips yet.");
        ui.allocate_rect(r, egui::Sense::hover());
        return;
    }
    let area = egui::ScrollArea::vertical().max_height(height).auto_shrink([false, false]);
    crate::holo_block::faded(ui, area, |ui| {
        // (The bar that scrolls stands beside the pictures.)
        let room = ui.available_width() - 10.0 + GAP;
        let across = ((room / (CARD + GAP)) as usize).max(1);
        let wide = (room / across as f32 - GAP).floor();
        ui.spacing_mut().item_spacing = Vec2::splat(GAP);
        for row in shelf.clips.chunks(across) {
            ui.horizontal(|ui| {
                for clip in row {
                    let resp = card(ui, clip, Some(&clip.film) == shelf.chosen.as_ref(), wide);
                    if resp.clicked() {
                        clip_shelf::view(|shelf| (shelf.chosen, shelf.edit) = (Some(clip.film.clone()), None));
                    }
                    if resp.double_clicked() {
                        act(json!({ "action": "play" }));
                    }
                }
            });
        }
    });
    if super::far::tv() {
        return;
    }
    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| match shelf.edit.clone() {
        Some(mut edit) => {
            let entered = match &mut edit {
                Edit::Name(name) => {
                    let typed = holo_ui::slot(ui, egui::TextEdit::singleline(name).hint_text("its new name").desired_width(260.0));
                    typed.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
                }
                Edit::Last(secs) => {
                    let long = shelf.clips.iter().find(|clip| Some(&clip.film) == shelf.chosen.as_ref()).and_then(|clip| clip.secs).unwrap_or(0.0);
                    ui.label(RichText::new("Keep the last").font(holo::font(Face::Body, 13.0)).color(strip_ink()));
                    ui.add(holo_ui::Slider::new(secs, 1.0..=long.floor().max(2.0)).step_by(1.0).suffix(" s"));
                    false
                }
            };
            let done = holo_ui::key_on(ui, "SAVE", true).clicked() || entered;
            if holo_ui::key(ui, "BACK").clicked() || done {
                clip_shelf::view(|shelf| shelf.edit = None);
            } else {
                clip_shelf::view(|shelf| shelf.edit = Some(edit.clone()));
            }
            match edit {
                Edit::Name(name) if done && !name.trim().is_empty() => act(json!({ "action": "rename", "name": name.trim() })),
                Edit::Last(secs) if done => act(json!({ "action": "share", "seconds": secs })),
                _ => {}
            }
        }
        None => {
            for (label, args) in [("PLAY", json!({ "action": "play" })), ("COPY FOR DISCORD", json!({ "action": "share", "limit_mb": 10.0 })), ("GIF", json!({ "action": "gif" }))] {
                if holo_ui::key(ui, label).clicked() {
                    act(args);
                }
            }
            for (label, edit) in [("SHORTEN", Edit::Last(20.0)), ("RENAME", Edit::Name(String::new()))] {
                if holo_ui::key(ui, label).clicked() {
                    clip_shelf::view(|shelf| shelf.edit = Some(edit));
                }
            }
            if !super::far::phone() && holo_ui::key(ui, "FOLDER").clicked() {
                act(json!({ "action": "folder" }));
            }
            if holo_ui::key_alert(ui, "DELETE").on_hover_text(format!("Into the {}", crate::duplicates::BIN)).clicked() {
                act(json!({ "action": "trash", "confirmed": true }));
            }
        }
    });
    if !shelf.said.is_empty() {
        ui.label(RichText::new(&shelf.said).font(holo::font(Face::Body, 13.0)).color(strip_ink()));
    }
}

pub(super) fn show(ctx: &egui::Context, app: &crate::app::Jai, rt: &tokio::runtime::Handle) {
    let viewport = ViewportId::from_hash_of("jai_clips");
    if !super::detached_keep(ctx, ID, viewport, clip_shelf::is_open()) {
        crate::hud_dock::forget(ID);
        // (On its way to another screen it is still open.)
        if !clip_shelf::is_open() {
            clip_shelf::clear();
        }
        return;
    }
    if clip_shelf::news() {
        ctx.request_repaint_of(viewport);
    }
    let (tools, rt) = (app.tools().clone(), rt.clone());
    // (For the clip that is chosen now, whatever is by the time it is done.)
    let act = move |mut args: Value| {
        args["path"] = clip_shelf::view(|shelf| {
            (shelf.busy, shelf.said) = (true, String::new());
            shelf.chosen.as_ref().and_then(|film| film.parent()).map(|folder| folder.to_string_lossy().into_owned())
        })
        .into();
        let tools = tools.clone();
        rt.spawn(async move {
            let done = tools.execute("save_instant_replay", &args).await;
            let shows = done.success && matches!(args["action"].as_str(), Some("play" | "folder"));
            let said = done.output.lines().next().filter(|_| !shows).unwrap_or_default().to_string();
            clip_shelf::view(|shelf| (shelf.busy, shelf.said) = (false, said));
            clip_shelf::told();
        });
    };
    if !crate::hud_dock::adopt(ID) {
        if super::hud_block_window(ctx, ID, "Clips", [780.0, 600.0], |ui| body(ui, &act)).close {
            clip_shelf::close();
        }
        return;
    }
    let builder = ViewportBuilder::default().with_title("Clips — J.A.I.").with_app_id("jai").with_inner_size([780.0, 620.0]).with_min_inner_size([680.0, 380.0]).with_decorations(false);
    let builder = super::for_test_session(builder);
    ctx.show_viewport_deferred(viewport, builder, move |ctx, class| {
        crate::crash_guard::guard("clips", || {
            if ctx.input(|i| i.viewport().close_requested()) || (!clip_shelf::is_open() && !super::detached_leaving(ctx)) {
                clip_shelf::close();
                ctx.send_viewport_cmd(ViewportCommand::Visible(false));
                ctx.request_repaint_of(ViewportId::ROOT);
                return;
            }
            if class == ViewportClass::Embedded {
                egui::Window::new("Clips").show(ctx, |ui| body(ui, &act));
            } else {
                egui::CentralPanel::default().frame(Frame::none().fill(super::block_slate()).inner_margin(Margin::same(14.0))).show(ctx, |ui| {
                    if super::detached_title_bar(ui, ctx, ID, "Clips") {
                        clip_shelf::close();
                    }
                    body(ui, &act);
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

    /// Seven clips, one with a long name, one still being looked at: names and figures whole, no text over text.
    #[test]
    fn the_clips_window_shows_pictures_and_keys() {
        let _look = crate::holo_theme::look_for_pictures();
        let clip = |n: usize, name: &str, secs: Option<f64>| {
            let [w, h] = clip_shelf::PICTURE;
            let point = |i: usize| {
                let (x, y) = ((i % w) as f32 / w as f32, (i / w) as f32 / h as f32);
                let hill = 0.55 + 0.18 * ((x * 3.0 + n as f32).sin() + 0.4 * (x * 11.0 + n as f32 * 2.0).sin());
                if y > hill { Color32::from_rgb((30.0 + 40.0 * x) as u8, (44.0 + 60.0 * (1.0 - y)) as u8, 38) } else { Color32::from_rgb((40.0 + 150.0 * y) as u8, (60.0 + 100.0 * y) as u8, (110.0 + 70.0 * (1.0 - y)) as u8) }
            };
            let image = secs.is_some().then(|| std::sync::Arc::new(egui::ColorImage { size: [w, h], pixels: (0..w * h).map(point).collect() }));
            Clip { film: std::path::Path::new("/clips").join(name).join("clip.mp4"), at: chrono::DateTime::from_timestamp(1_798_000_000 - n as i64 * 5400, 0).unwrap().into(), bytes: 31_457_280 + n as u64 * 9_000_000, secs, image, texture: None }
        };
        let clips = vec![
            clip(0, "best goal", Some(20.0)),
            clip(1, "Highlight 2026-12-28_10-55-06", Some(40.5)),
            clip(2, "2026-12-28_10-12-41", Some(60.0)),
            clip(3, "the jump over the river that nobody believed would ever work", Some(31.0)),
            clip(4, "Highlight 2026-12-27_22-03-17", Some(36.0)),
            clip(5, "2026-12-27_21-40-02", None),
            clip(6, "last round", Some(125.0)),
        ];
        clip_shelf::view(|shelf| *shelf = clip_shelf::Shelf { all: 7, bytes: clips.iter().map(|clip| clip.bytes).sum(), chosen: Some(clips[1].film.clone()), clips, ..Default::default() });
        let mut stage = Stage::new(vec2(860.0, 680.0));
        let frame = stage.frames(4, &mut |ctx| {
            egui::Window::new("clips window").title_bar(false).fixed_pos(pos2(20.0, 20.0)).fixed_size(vec2(780.0, 600.0)).show(ctx, |ui| body(ui, &|_| {}));
        });
        stage.raster(&frame).save("panel_clips");
        // The keys make room for the slider that shortens one.
        clip_shelf::view(|shelf| (shelf.edit, shelf.said) = (Some(Edit::Last(20.0)), "8.4 MB, on the clipboard.".into()));
        let shorter = stage.frames(3, &mut |ctx| {
            egui::Window::new("clips window").title_bar(false).fixed_pos(pos2(20.0, 20.0)).fixed_size(vec2(780.0, 600.0)).show(ctx, |ui| body(ui, &|_| {}));
        });
        stage.raster(&shorter).save("panel_clips_shorten");
        assert_eq!(visual::text_over_text(&shorter), Vec::<String>::new());
        assert!(shorter.find_text("RENAME").is_empty() && !shorter.find_text("SAVE").is_empty() && !shorter.find_text("8.4 MB").is_empty());
        clip_shelf::view(|shelf| *shelf = Default::default());
        assert_eq!(visual::text_over_text(&frame), Vec::<String>::new());
        for text in ["7 CLIPS", "best goal", "Highlight", "0:41", "2:05", "\u{2026}", "PLAY", "COPY FOR DISCORD", "SHORTEN", "RENAME", "DELETE"] {
            assert!(!frame.find_text(text).is_empty(), "{text} is not in the clips window");
        }
    }
}
