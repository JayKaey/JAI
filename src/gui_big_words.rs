//! The sign of `big_words`: the words as large as they fit, white on the black glass between two lines whose light falls inward; a warning
//! in the alert colour, its light breathing while it is new.

use crate::big_words::{self as words, Sign};
use crate::holo::{self, a, lit, Face, Light};
use eframe::egui::{self, pos2, Align2, Painter, Rect, Ui};
use std::time::Duration;

/// How long a warning's light breathes (s).
const NEW: f32 = 12.0;

/// The words in lines no wider than `wide`; None where one word alone is wider.
fn lines(p: &Painter, text: &str, size: f32, wide: f32) -> Option<Vec<String>> {
    let fits = |line: &str| holo::galley(p, Face::Label, line, size, egui::Color32::WHITE).size().x <= wide;
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        let longer = lines.last().map(|line| format!("{line} {word}"));
        match longer.filter(|line| fits(line)) {
            Some(line) => *lines.last_mut()? = line,
            None if fits(word) => lines.push(word.to_string()),
            None => return None,
        }
    }
    Some(lines)
}

fn draw(ui: &Ui, r: Rect, sign: &Sign, age: f32) {
    let t = holo::theme();
    let p = &ui.painter_at(r);
    let light = if sign.alert { t.alert() } else { t.accent() };
    let breath = if sign.alert && age < NEW { 0.55 + 0.45 * (age * std::f32::consts::TAU / 1.6).cos() } else { 1.0 };
    let mut glow = Light::new(p);
    for (y, inward) in [(r.top() + 1.0, 1.0), (r.bottom() - 1.0, -1.0)] {
        holo::fade(p, r.left(), r.right(), y, y + inward * 46.0, a(light, 0.06 + 0.13 * breath));
        glow.neon(&[pos2(r.left(), y), pos2(r.right(), y)], false, 1.6, lit(light, 0.45 + 0.55 * breath), 0.5);
    }
    glow.paint(p);
    let room = Rect::from_min_max(r.min + egui::vec2(18.0, 30.0), r.max - egui::vec2(18.0, 30.0));
    let step = 1.42;
    let mut size = (room.height() / step).min(110.0);
    let found = loop {
        match lines(p, &sign.text, size, room.width()) {
            Some(lines) if lines.len() as f32 * size * step <= room.height() + 0.5 => break lines,
            _ if size <= 11.0 => break vec![sign.text.clone()],
            _ => size *= 0.93,
        }
    };
    let top = room.center().y - (found.len() as f32 - 1.0) * size * step * 0.5;
    for (n, line) in found.iter().enumerate() {
        holo::text(p, pos2(room.center().x, top + n as f32 * size * step), Align2::CENTER_CENTER, Face::Label, line, size, if sign.alert { t.alert() } else { t.ink() });
    }
}

fn body(ui: &mut Ui) {
    let r = ui.available_rect_before_wrap();
    ui.allocate_rect(r, egui::Sense::hover());
    let Some(sign) = words::shown() else { return };
    let age = sign.since.elapsed().as_secs_f32();
    draw(ui, r, &sign, age);
    if sign.alert && age < NEW {
        ui.ctx().request_repaint_after(Duration::from_millis(33));
    }
}

pub(super) fn show(ctx: &egui::Context) {
    let title = if words::shown().is_some_and(|sign| sign.alert) { "Alert" } else { "Message" };
    super::OwnView { id: "big_words", title: title.into(), size: [980.0, 360.0], least: [360.0, 180.0], block: [820.0, 300.0], open: words::is_open, close: words::close, body }.show(ctx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::visual_ui_verifier::{self as visual, Stage as Room};
    use eframe::egui::vec2;

    #[test]
    fn big_words_fit_their_window() {
        let _look = crate::holo_theme::look_for_pictures();
        let long = "The pizza has been in the oven for twenty minutes and somebody should really take it out before the kitchen fills with smoke again";
        for (name, text, alert) in [("alert", "Dinner is ready", true), ("words", "Happy birthday, Max!", false), ("long", long, true), ("word", "Donaudampfschifffahrtsgesellschaft", false)] {
            for size in [vec2(952.0, 290.0), vec2(332.0, 130.0)] {
                let mut stage = Room::new(size + vec2(48.0, 48.0));
                let sign = Sign { text: text.into(), alert, since: std::time::Instant::now() };
                let r = Rect::from_min_size(pos2(24.0, 24.0), size);
                let frame = stage.frames(2, &mut |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| draw(ui, r, &sign, 0.0));
                });
                if size.x > 900.0 {
                    stage.raster(&frame).save(&format!("panel_big_words_{name}"));
                }
                assert_eq!(visual::text_over_text(&frame), Vec::<String>::new(), "{name}");
                let found = frame.find_text(&text.split(' ').next().unwrap().to_uppercase());
                assert!(!found.is_empty(), "{name}");
            }
        }
    }
}
