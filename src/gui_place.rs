//! The window of "guess the place" (`place_game`): the spot from above, which round it is, the points, and its name once it is told.

use crate::holo::{self, Face};
use crate::place_game::{self, Shown};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Rect, TextureHandle, TextureOptions, Ui};
use std::time::Instant;

/// The picture as a texture, kept for as long as it is the same one.
fn texture(ui: &Ui, shown: &Shown) -> TextureHandle {
    let id = egui::Id::new("place_game_picture");
    if let Some((_, held)) = ui.data(|d| d.get_temp::<(Instant, TextureHandle)>(id)).filter(|(at, _)| *at == shown.at) {
        return held;
    }
    let made = ui.ctx().load_texture("place_game", shown.picture.clone(), TextureOptions::LINEAR);
    ui.data_mut(|d| d.insert_temp(id, (shown.at, made.clone())));
    made
}

fn draw(ui: &Ui, r: Rect, shown: &Shown) {
    let (t, p) = (holo::theme(), ui.painter().with_clip_rect(r));
    let foot = 64.0;
    let side = r.width().min(r.height() - foot);
    let at = Rect::from_center_size(pos2(r.center().x, r.top() + side / 2.0), vec2(side, side)).shrink(4.0);
    p.image(texture(ui, shown).id(), at, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    holo::outline(&p, &holo::plate(at, [0.0; 4]), holo::a(t.ink(), 0.4));
    holo::corner_ticks(&p, at, 12.0, t.accent());
    // What is meant lies in the middle.
    if shown.told.is_none() {
        let c = at.center();
        for (from, to) in [(vec2(-16.0, 0.0), vec2(-6.0, 0.0)), (vec2(6.0, 0.0), vec2(16.0, 0.0)), (vec2(0.0, -16.0), vec2(0.0, -6.0)), (vec2(0.0, 6.0), vec2(0.0, 16.0))] {
            holo::path(&p, &[c + from, c + to], t.accent());
        }
    }
    let line = pos2(at.left(), at.bottom() + 12.0);
    match &shown.told {
        Some(name) => {
            let name = holo::galley_within(&p, Face::Strong, name, 16.0, t.accent(), at.width() - 120.0);
            p.galley(line, name, t.accent());
        }
        None => {
            holo::text(&p, line, Align2::LEFT_TOP, Face::Label, "Where is this?", 13.0, t.ink());
        }
    }
    holo::text(&p, pos2(at.right(), line.y), Align2::RIGHT_TOP, Face::Figure, &format!("{}", shown.points), 20.0, t.ink());
    holo::text(&p, pos2(at.left(), r.bottom() - 2.0), Align2::LEFT_BOTTOM, Face::Label, &format!("Round {} of 5", shown.round), 9.0, holo::a(t.ink(), 0.6));
    holo::text(&p, pos2(at.right(), r.bottom() - 2.0), Align2::RIGHT_BOTTOM, Face::Label, "Picture: Esri, Maxar", 9.0, holo::a(t.ink(), 0.45));
}

fn body(ui: &mut Ui) {
    let r = ui.available_rect_before_wrap();
    ui.allocate_rect(r, egui::Sense::hover());
    if let Some(shown) = place_game::shown() {
        draw(ui, r, &shown);
    }
}

pub(super) fn show(ctx: &egui::Context) {
    super::OwnView { id: "place_game", title: "Guess the place".into(), size: [680.0, 760.0], least: [340.0, 420.0], block: [560.0, 640.0], open: || place_game::shown().is_some(), close: place_game::close, body }.show(ctx);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::visual_ui_verifier::{self as visual, Stage};

    #[test]
    fn a_place_is_shown_and_told() {
        let _look = crate::holo_theme::look_for_pictures();
        for (name, told) in [("asked", false), ("told", true)] {
            let (shown, size) = (place_game::sample(told), vec2(560.0, 640.0));
            let mut stage = Stage::new(size + vec2(48.0, 48.0));
            let frame = stage.frames(2, &mut |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| draw(ui, Rect::from_min_size(pos2(24.0, 24.0), size), &shown));
            });
            stage.raster(&frame).save(&format!("panel_place_{name}"));
            assert_eq!(visual::text_over_text(&frame), Vec::<String>::new(), "{name}");
            assert_eq!(frame.find_text("Taj Mahal").is_empty(), !told, "its name only once it is told");
        }
    }
}
