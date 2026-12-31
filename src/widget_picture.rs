//! A widget of Sir's as a picture, for a page that cannot draw it by itself: the TV's page draws figures, lines and rows
//! (`tiles::on_tv`), and is sent everything else as he draws it (`tiles::drawn_on_tv`). On the processor, by the painter
//! his windows on the desktop use (`widget_face`), so that a widget looks the same everywhere.

use crate::crash_guard::lock;
use crate::ui_snapshot::Snapshot;
use crate::widget_face::{self, Shown};
use base64::Engine;
use eframe::egui::{self, vec2, Pos2, RawInput};
use image::ImageEncoder;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::sync::Mutex;

/// How many ems of the TV's page one point of a widget is: a section of it is 21 em wide, what stands in one 208 points.
const EM: f32 = 21.0 / 208.0;

/// The board they are drawn on: kept, for its letters.
static BOARD: Mutex<Option<Snapshot>> = Mutex::new(None);

/// The widget with `ppp` pixels for each point, as a data address: what moves as a JPEG on black, everything else as a PNG
/// with nothing behind it.
fn drawn(shown: &Shown, ppp: f32, moves: bool) -> Option<String> {
    let mut board = lock(&BOARD);
    let board = board.get_or_insert_with(|| Snapshot::new(vec2(100.0, 100.0)));
    board.clear = if moves { [0.0, 0.0, 0.0, 1.0] } else { [0.0; 4] };
    board.ctx.set_pixels_per_point(ppp);
    let input = |board: &Snapshot| RawInput { screen_rect: Some(board.screen()), time: Some(chrono::Utc::now().timestamp_millis() as f64 / 1000.0), ..Default::default() };
    let mut high = 0.0;
    let first = input(board);
    board.frame(first, |ctx| high = widget_face::height(ctx, shown, 1.0));
    board.sized(vec2(shown.width(1.0), high));
    let second = input(board);
    let output = board.frame(second, |ctx| {
        widget_face::paint(&ctx.layer_painter(egui::LayerId::background()), Pos2::ZERO, shown, 1.0, None);
    });
    let canvas = board.rasterise_on(output.shapes, output.pixels_per_point, 3);
    let (w, h, mut file) = (canvas.width as u32, canvas.height as u32, Vec::new());
    if moves {
        jpeg_encoder::Encoder::new(&mut file, 84).encode(&canvas.rgba(), w as u16, h as u16, jpeg_encoder::ColorType::Rgba).ok()?;
    } else {
        image::codecs::png::PngEncoder::new_with_quality(&mut file, image::codecs::png::CompressionType::Fast, image::codecs::png::FilterType::Sub).write_image(&canvas.rgba(), w, h, image::ExtendedColorType::Rgba8).ok()?;
    }
    Some(format!("data:image/{};base64,{}", if moves { "jpeg" } else { "png" }, base64::engine::general_purpose::STANDARD.encode(file)))
}

/// What one page was sent of each widget: how large, what it showed, in which colours, and when (ms since 1970).
#[derive(Default)]
pub struct Sent(HashMap<String, (f32, Shown, crate::holo_theme::Theme, i64)>);

impl Sent {
    /// The pictures that page needs now, by the widget's name, and whether one of them moves. `wide`: its pixels.
    pub async fn news(&mut self, wide: f32) -> (Map<String, Value>, bool) {
        let all = crate::tiles::drawn_on_tv();
        self.0.retain(|name, _| all.iter().any(|(there, ..)| there == name));
        let (now, theme) = (chrono::Utc::now().timestamp_millis(), crate::holo::theme());
        let (mut due, mut moving) = (Vec::new(), false);
        for (name, size, shown) in all {
            let beats = shown.beats();
            let moves = beats.is_some_and(|beat| beat < 1000);
            moving |= moves;
            // (A clock ticks with the second, not a second after the last picture.)
            let stale = |at: i64| beats.is_some_and(|beat| if moves { now - at >= 95 } else { now / beat != at / beat });
            if !self.0.get(&name).is_some_and(|(was, before, worn, at)| *was == size && *before == shown && *worn == theme && !stale(*at)) {
                due.push((name, size, shown, moves));
            }
        }
        if due.is_empty() {
            return (Map::new(), moving);
        }
        let made = tokio::task::spawn_blocking(move || due.into_iter().filter_map(|(name, size, shown, moves)| drawn(&shown, (EM * size / 100.0 * wide).clamp(0.5, 5.0), moves).map(|picture| (name, size, shown, picture))).collect::<Vec<_>>());
        let mut news = Map::new();
        for (name, size, shown, picture) in made.await.unwrap_or_default() {
            news.insert(name.clone(), json!(picture));
            self.0.insert(name, (size, shown, theme, now));
        }
        (news, moving)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tiles::Tile;
    use crate::widget_design::{part, Design, Form};

    /// Letters and light stand on nothing in a still one, on black in one that moves, and both have the size asked for.
    #[test]
    fn a_widget_becomes_a_picture() {
        let _look = crate::holo_theme::look_for_pictures();
        let shown = Shown::of(&Design::of(vec![part("cpu", Form::Ring), part("solar", Form::Best)]), |of| Some(if of == "cpu" { Tile { label: "Processor".into(), big: "42 %".into(), share: Some(0.42), ..Tile::default() } } else { Tile { scene: of.into(), ..Tile::default() } })).unwrap();
        for moves in [false, true] {
            let picture = drawn(&shown, 1.9, moves).unwrap();
            let file = base64::engine::general_purpose::STANDARD.decode(picture.split_once(',').unwrap().1).unwrap();
            let seen = image::load_from_memory(&file).unwrap().to_rgba8();
            assert_eq!(seen.width(), (238.0f32 * 1.9).round() as u32);
            assert!(seen.height() > 300, "{}", seen.height());
            assert_eq!(seen.get_pixel(1, 1).0[3], if moves { 255 } else { 0 });
            assert!(seen.pixels().any(|p| p.0[3] > 200 && p.0[..3].iter().any(|c| *c > 200)), "nothing bright is seen");
        }
    }
}
