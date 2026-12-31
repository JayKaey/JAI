//! The window of `look_back`: the hours of the day as rays round a clock, every day on a strip below, and the
//! figures beside them. The hour or the day under the pointer tells its own number in the middle.

use crate::holo::{self, lit, polar, Face, Light, NORTH};
use crate::holo_motion::ease_out_cubic;
use crate::look_back::{self, Review};
use chrono::Datelike;
use eframe::egui::{self, pos2, vec2, Align2, Pos2, Rect, Ui};
use std::f32::consts::TAU;

const ID: &str = "look_back";

/// `grown`: how far the rays and the days have grown (0 to 1); `at`: the pointer.
fn draw(ui: &Ui, r: Rect, review: &Review, grown: f32, at: Option<Pos2>) {
    // (The light may fall as far as the window's own border.)
    let lit_up = r.expand(super::OWN_MARGIN);
    let (t, p) = (holo::theme(), ui.painter().with_clip_rect(lit_up));
    let strip = Rect::from_min_max(pos2(r.left() + 24.0, r.bottom() - 0.20 * r.height()), pos2(r.right() - 24.0, r.bottom() - 30.0));
    let below = super::far::upright();
    let beside = r.width() > 700.0 && !below;
    let dial = Rect::from_min_max(r.min, pos2(if beside { r.left() + 0.56 * r.width() } else { r.right() }, (strip.top() - 14.0 - if below { 34.0 * review.rows.len() as f32 } else { 0.0 }).min(if below { r.top() + r.width() } else { f32::MAX })));
    let centre = dial.center();
    let wide = (dial.width().min(dial.height()) * 0.5 - 26.0).max(60.0);
    let inner = 0.47 * wide;
    let slot = strip.width() / review.days.len() as f32;
    let hour = at.map(|at| at - centre).filter(|v| (inner - 6.0..wide + 22.0).contains(&v.length())).map(|v| ((v.angle() - NORTH).rem_euclid(TAU) / TAU * 24.0) as usize % 24);
    let day = at.filter(|at| strip.expand(8.0).contains(*at)).map(|at| (((at.x - strip.left()) / slot).max(0.0) as usize).min(review.days.len() - 1));

    let mut light = Light::glowing(&p, "look-back", lit_up, 240);
    light.ring(centre, inner, 1.0, lit(t.ink(), 0.40));
    light.ring(centre, wide + 6.0, 1.0, lit(t.ink(), 0.10));
    light.ticks(centre, wide + 6.0, wide + 11.0, NORTH, NORTH + TAU, 24, 1.0, lit(t.ink(), 0.35));
    let most = review.hours.iter().copied().max().unwrap_or(1).max(1);
    let half = TAU / 24.0 * 0.30;
    for (h, n) in review.hours.iter().copied().enumerate().filter(|(_, n)| *n > 0) {
        let (angle, share) = (NORTH + TAU * (h as f32 + 0.5) / 24.0, n as f32 / most as f32);
        let end = inner + 5.0 + (wide - inner - 5.0) * share * grown;
        let chosen = hour.map_or(day.is_none() && n == most, |over| over == h);
        // A broad faint ray, a filament in it, and a bright cap that carries the number.
        light.seg(polar(centre, inner + 4.0, angle), polar(centre, end, angle), 2.0 * half * inner, lit(t.deep(), if chosen { 0.20 } else { 0.09 }));
        light.seg(polar(centre, inner + 4.0, angle), polar(centre, end, angle), 1.3, lit(t.accent(), if chosen { 0.95 } else { 0.45 }));
        light.arc(centre, end, angle - half, angle + half, if chosen { 3.2 } else { 2.0 }, lit(if chosen { t.hot() } else { t.accent() }, if chosen { 1.0 } else { 0.85 }));
    }
    let top = review.days.iter().map(|(_, n)| *n).max().unwrap_or(1).max(1);
    // (The days are plain ink: under a glow they read khaki.)
    let mut plain = Light::new(&p);
    plain.seg(strip.left_bottom(), strip.right_bottom(), 1.0, lit(t.ink(), 0.30));
    for (i, (_, n)) in review.days.iter().enumerate().filter(|(_, (_, n))| *n > 0) {
        let x = strip.left() + (i as f32 + 0.5) * slot;
        let chosen = day.map_or(hour.is_none() && *n == top, |over| over == i);
        let high = pos2(x, strip.bottom() - 2.0 - (strip.height() - 2.0) * *n as f32 / top as f32 * grown);
        let (on, colour) = if chosen { (&mut light, lit(t.accent(), 0.95)) } else { (&mut plain, lit(t.ink(), 0.42)) };
        on.seg(pos2(x, strip.bottom() - 2.0), high, (slot * 0.42).clamp(1.0, 7.0), colour);
    }
    light.spill = 0.5;
    light.paint(&p);
    plain.paint(&p);

    for h in [0, 6, 12, 18] {
        holo::text(&p, polar(centre, wide + if h % 12 == 0 { 20.0 } else { 25.0 }, NORTH + TAU * h as f32 / 24.0), Align2::CENTER_CENTER, Face::Label, &h.to_string(), 10.0, holo::a(t.ink(), 0.70));
    }
    // Each month at its first day; in a month, each Monday.
    let mut free = f32::MIN;
    for (i, (date, _)) in review.days.iter().enumerate() {
        let months = review.days.len() > 45;
        if i > 0 && !(if months { date.day() == 1 } else { date.weekday() == chrono::Weekday::Mon || review.days.len() <= 8 }) {
            continue;
        }
        let x = strip.left() + i as f32 * slot;
        if x < free || x > strip.right() - 24.0 {
            continue;
        }
        let name = if months { date.format("%b").to_string() } else { date.format("%-d %b").to_string() };
        free = holo::text(&p, pos2(x, strip.bottom() + 13.0), Align2::LEFT_CENTER, Face::Label, &name.to_uppercase(), 9.0, holo::a(t.ink(), 0.70)).right() + 14.0;
    }
    let (number, what) = match (hour, day) {
        (Some(h), _) => (review.hours[h], format!("{h}:00 TO {}:00", (h + 1) % 24)),
        (_, Some(d)) => (review.days[d].1, review.days[d].0.format("%-d %B").to_string().to_uppercase()),
        _ => (review.hours.iter().sum(), "ORDERS".to_string()),
    };
    holo::text(&p, centre - vec2(0.0, 0.06 * inner), Align2::CENTER_CENTER, Face::Figure, &crate::earth::group_digits(i64::from(number)), (inner * 0.50 / 4.0).round() * 4.0, t.ink());
    holo::text(&p, centre + vec2(0.0, 0.36 * inner), Align2::CENTER_CENTER, Face::Label, &what, (inner * 0.10).clamp(8.0, 13.0).round(), t.accent());

    if beside || below {
        let (left, right) = if below { (r.left() + 10.0, r.right() - 10.0) } else { (dial.right() + 20.0, r.right() - 30.0) };
        let room = if below { strip.top() - 14.0 - dial.bottom() } else { dial.height() - 24.0 };
        let step = (room / review.rows.len() as f32).min(46.0);
        let mut y = if below { dial.bottom() } else { centre.y - step * review.rows.len() as f32 / 2.0 };
        for (what, much) in &review.rows {
            holo::text(&p, pos2(left, y + step / 2.0), Align2::LEFT_CENTER, Face::Label, what, 10.0, holo::a(t.ink(), 0.70));
            holo::text(&p, pos2(right, y + step / 2.0), Align2::RIGHT_CENTER, Face::Figure, much, 20.0, t.ink());
            y += step;
            holo::rule(&p, pos2(left, y), pos2(right, y), holo::a(t.ink(), 0.14));
        }
    }
}

fn body(ui: &mut Ui) {
    let r = ui.available_rect_before_wrap();
    let at = ui.allocate_rect(r, egui::Sense::hover()).hover_pos();
    let Some(review) = look_back::shown() else { return };
    let grown = ease_out_cubic((review.opened.elapsed().as_secs_f32() / 0.9).min(1.0));
    if grown < 1.0 {
        ui.ctx().request_repaint();
    }
    draw(ui, r, &review, grown, at);
}

pub(super) fn show(ctx: &egui::Context) {
    let title = look_back::shown().map_or("Your year".to_string(), |review| review.title.clone());
    super::OwnView { id: ID, title, size: [1060.0, 700.0], least: [420.0, 360.0], block: [900.0, 560.0], open: || look_back::shown().is_some(), close: look_back::close, body }.show(ctx);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::visual_ui_verifier::{self as visual, Stage};

    #[test]
    fn the_year_stands_round_a_clock() {
        let _look = crate::holo_theme::look_for_pictures();
        let review = look_back::sample();
        let mut stage = Stage::new(vec2(1100.0, 740.0));
        let r = Rect::from_min_size(pos2(24.0, 24.0), vec2(1032.0, 650.0));
        let small = Rect::from_min_size(pos2(24.0, 24.0), vec2(420.0, 420.0));
        for (name, r, at) in [("year", r, None), ("hour", r, Some(pos2(200.0, 200.0))), ("day", r, Some(pos2(700.0, 620.0))), ("small", small, None)] {
            let frame = stage.frames(2, &mut |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| draw(ui, r, &review, 1.0, at));
            });
            stage.raster(&frame).save(&format!("panel_look_back_{name}"));
            assert_eq!(visual::text_over_text(&frame), Vec::<String>::new(), "{name}");
            assert_eq!(!frame.find_text("ORDERS").is_empty(), at.is_none(), "{name}");
        }
        // On his phone the figures stand under the clock.
        let mut stage = Stage::new(vec2(390.0, 700.0));
        let frame = stage.frames(2, &mut |ctx| {
            super::super::far::drawn_for(super::super::far::Seat::Phone, || {
                egui::CentralPanel::default().show(ctx, |ui| draw(ui, Rect::from_min_size(pos2(14.0, 8.0), vec2(362.0, 684.0)), &review, 1.0, None));
            });
        });
        stage.raster(&frame).save("phone_look_back");
        assert_eq!((visual::text_over_text(&frame), visual::cut_sideways(&frame)), Default::default());
        assert!(review.rows.iter().all(|(_, much)| !frame.find_text(much).is_empty()));
        assert_eq!(visual::on_an_ipad("look_back", &mut |ui| draw(ui, ui.max_rect(), &review, 1.0, None)), Vec::<String>::new());
    }
}
