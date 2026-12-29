//! The window of a crafting recipe (`mc_craft`): the things as they lie on the crafting table, in the pictures of
//! the installed game, what comes of them, and the amounts beside it.

use crate::holo::{self, Face};
use crate::holo_kit;
use crate::mc_craft::{self, Shown, Thing};
use eframe::egui::{self, pos2, vec2, Align2, Color32, ColorImage, Painter, Rect, TextureHandle, TextureOptions, Ui};
use std::sync::Arc;
use std::time::Instant;

type Pictures = Arc<(Instant, Vec<Option<TextureHandle>>)>;

/// The recipe's pictures as textures: the cells' in their order, then that of the thing made.
fn pictures(ui: &Ui, shown: &Shown) -> Pictures {
    let id = egui::Id::new("mc_craft_pictures");
    if let Some(held) = ui.data(|d| d.get_temp::<Pictures>(id)).filter(|held| held.0 == shown.opened) {
        return held;
    }
    let load = |thing: &Thing| thing.picture.as_ref().map(|image| ui.ctx().load_texture("mc_craft", ColorImage::from_rgba_unmultiplied([image.w as usize, image.h as usize], &image.rgba), TextureOptions::LINEAR));
    let held: Pictures = Arc::new((shown.opened, shown.cells.iter().map(|cell| cell.as_ref().and_then(load)).chain([load(&shown.makes)]).collect()));
    ui.data_mut(|d| d.insert_temp(id, held.clone()));
    held
}

/// One place on the table: the picture of what lies there, its name where the game has no picture.
fn cell(p: &Painter, r: Rect, thing: Option<&Thing>, picture: Option<&TextureHandle>, made: bool) {
    let t = holo::theme();
    holo::outline(p, &holo::plate(r, if made { [0.0, 0.0, 10.0, 0.0] } else { [0.0; 4] }), if made { holo::a(t.accent(), 0.85) } else { holo::a(t.ink(), if thing.is_some() { 0.34 } else { 0.14 }) });
    let Some(thing) = thing else { return };
    match picture {
        Some(picture) => {
            let side = (r.width() - 14.0).min(crate::mc_items::SIDE as f32).floor();
            let at = Rect::from_min_size((r.center() - vec2(side, side) / 2.0).floor(), vec2(side, side));
            p.image(picture.id(), at, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
        None => {
            let name = holo::galley_within(p, Face::Body, &thing.name, 11.0, t.ink(), r.width() - 8.0);
            p.galley(r.center() - name.size() / 2.0, name, t.ink());
        }
    }
    if thing.count > 1 {
        holo::text(p, r.right_bottom() - vec2(if made { 13.0 } else { 5.0 }, 3.0), Align2::RIGHT_BOTTOM, Face::Figure, &format!("×{}", thing.count), if made { 20.0 } else { 14.0 }, t.ink());
    }
}

/// "320 (5×64)", "100 (1×64+36)".
fn figure(n: u64) -> String {
    match (n / 64, n % 64) {
        (0, _) => n.to_string(),
        (full, 0) => format!("{} ({full}×64)", crate::earth::group_digits(n as i64)),
        (full, rest) => format!("{} ({full}×64+{rest})", crate::earth::group_digits(n as i64)),
    }
}

fn draw(ui: &Ui, r: Rect, shown: &Shown) {
    let (t, p) = (holo::theme(), ui.painter().with_clip_rect(r));
    let pictures = pictures(ui, shown);
    let table = shown.by == "crafting";
    let own = shown.columns.max(1);
    let (columns, rows) = (own.max(if table { 3 } else { 1 }), shown.cells.len().div_ceil(own).max(if table { 3 } else { 1 }));
    let beside = r.width() > 600.0;
    let left = if beside { 0.60 * r.width() } else { r.width() };
    let room = if beside { r.height() - 70.0 } else { 0.55 * r.height() };
    let side = ((left - 60.0) / (columns as f32 + 1.4)).min(room / rows as f32).clamp(34.0, 104.0).floor();
    let grid = Rect::from_min_size(pos2(r.left() + 6.0, if beside { r.top() + ((r.height() - 24.0 - side * rows as f32) / 2.0).max(8.0) } else { r.top() + 14.0 }).floor(), vec2(side * columns as f32, side * rows as f32));
    for place in 0..columns * rows {
        let (column, row) = (place % columns, place / columns);
        let at = Rect::from_min_size(grid.min + vec2(column as f32, row as f32) * side, vec2(side, side)).shrink(3.0);
        let index = (column < own).then_some(row * own + column).filter(|index| *index < shown.cells.len());
        cell(&p, at, index.and_then(|index| shown.cells[index].as_ref()), index.and_then(|index| pictures.1[index].as_ref()), false);
    }
    // The way from the table to the thing.
    let (from, to) = (pos2(grid.right() + 8.0, grid.center().y), pos2(grid.right() + 44.0, grid.center().y));
    holo::path(&p, &[from, to], holo::a(t.accent(), 0.9));
    holo::path(&p, &[to - vec2(7.0, 5.0), to, to - vec2(7.0, -5.0)], holo::a(t.accent(), 0.9));
    let made = Rect::from_center_size(pos2(to.x + 10.0 + 0.65 * side, grid.center().y), vec2(1.3 * side, 1.3 * side));
    cell(&p, made, Some(&shown.makes), pictures.1.last().and_then(Option::as_ref), true);
    let room = if beside { r.left() + left + 8.0 } else { r.right() - 8.0 } - made.left();
    let name = holo::galley_within(&p, Face::Label, &shown.title, 10.0, t.ink(), room.max(90.0));
    p.galley(pos2(made.left(), made.bottom() + 8.0), name, t.ink());
    let way = if shown.any_order { "any order" } else { shown.by.as_str() };
    holo::text(&p, pos2(made.left(), made.top() - 8.0), Align2::LEFT_BOTTOM, Face::Label, way, 9.0, holo::a(t.ink(), 0.7));
    holo::text(&p, pos2(r.left() + 9.0, r.bottom() - 4.0), Align2::LEFT_BOTTOM, Face::Label, &format!("Minecraft {}", shown.version), 9.0, holo::a(t.ink(), 0.6));

    let list = if beside { Rect::from_min_max(pos2(r.left() + left + 16.0, r.top() + 12.0), r.max - vec2(8.0, 20.0)) } else { Rect::from_min_max(pos2(r.left() + 9.0, grid.bottom() + 44.0), r.max - vec2(8.0, 22.0)) };
    let mut y = list.top();
    for (index, title, all) in [("01", "Takes", &shown.takes), ("02", "From scratch", &shown.raw)] {
        if all.is_empty() || y + 50.0 > list.bottom() {
            continue;
        }
        holo_kit::section(&p, pos2(list.left(), y), list.width(), index, title, 1.0);
        y += 24.0;
        for (name, n) in all {
            if y + 24.0 > list.bottom() {
                break;
            }
            holo_kit::pair(&p, Rect::from_min_size(pos2(list.left(), y), vec2(list.width(), 24.0)), name, &figure(*n), 1.0);
            y += 24.0;
        }
        y += 14.0;
    }
}

fn body(ui: &mut Ui) {
    let r = ui.available_rect_before_wrap();
    ui.allocate_rect(r, egui::Sense::hover());
    if let Some(shown) = mc_craft::shown() {
        draw(ui, r, &shown);
    }
}

pub(super) fn show(ctx: &egui::Context) {
    let title = mc_craft::shown().map_or("Recipe".to_string(), |shown| format!("{} recipe", shown.title));
    super::OwnView { id: "mc_craft", title, size: [820.0, 470.0], least: [380.0, 420.0], block: [820.0, 440.0], open: || mc_craft::shown().is_some(), close: mc_craft::close, body }.show(ctx);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::visual_ui_verifier::{self as visual, Stage};

    fn picture(name: &str, shown: &Shown, size: egui::Vec2) {
        let mut stage = Stage::new(size + vec2(48.0, 48.0));
        let frame = stage.frames(2, &mut |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| draw(ui, Rect::from_min_size(pos2(24.0, 24.0), size), shown));
        });
        stage.raster(&frame).save(&format!("panel_craft_{name}"));
        assert_eq!(visual::text_over_text(&frame), Vec::<String>::new(), "{name}");
        assert!(!frame.find_text(&shown.title.split(' ').next().unwrap_or_default().to_uppercase()).is_empty(), "{name}");
    }

    #[test]
    fn a_recipe_lies_on_its_table() {
        let _look = crate::holo_theme::look_for_pictures();
        let shown = mc_craft::sample();
        picture("table", &shown, vec2(792.0, 420.0));
        picture("narrow", &shown, vec2(390.0, 470.0));
        assert_eq!((figure(63), figure(320), figure(6500)), ("63".into(), "320 (5×64)".into(), "6 500 (101×64+36)".into()));
    }

    /// `JAI_CRAFT="hopper;64 pistons"`: these, read from the game installed here, as pictures and in words.
    #[test]
    #[ignore = "reads the installed Minecraft"]
    fn from_the_installed_game() {
        let _look = crate::holo_theme::look_for_pictures();
        if std::env::var("JAI_CRAFT").is_ok_and(|asked| asked == "all") {
            let at = Instant::now();
            println!("{:?} in {} ms", mc_craft::every_one(), at.elapsed().as_millis());
            return;
        }
        for (n, asked) in std::env::var("JAI_CRAFT").unwrap_or("hopper".into()).split(';').enumerate() {
            let at = Instant::now();
            println!("{asked}: {:?} in {} ms", mc_craft::ask(asked), at.elapsed().as_millis());
            if let Some(shown) = mc_craft::shown() {
                let holes = shown.cells.iter().flatten().chain([&shown.makes]).filter(|thing| thing.picture.is_none()).count();
                println!("  {holes} without a picture");
                picture(&format!("own{n}"), &shown, vec2(792.0, 420.0));
                mc_craft::close();
            }
        }
    }
}
