//! The window of a planned ride (`ride_planner`): its course true to scale, in his light where it bends, with the towns on it.

use crate::holo::{self, Face};
use crate::holo_kit;
use crate::ride_planner::{self, Ride};
use eframe::egui::{self, pos2, vec2, Align2, Pos2, Rect, Ui};

/// The course in `r`, north up and true to scale: its points, and how many pixels a kilometre is.
fn laid(ride: &Ride, r: Rect) -> (Vec<Pos2>, f32) {
    let (mut low, mut high) = ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN));
    for at in &ride.way {
        (low, high) = ((low.0.min(at.0), low.1.min(at.1)), (high.0.max(at.0), high.1.max(at.1)));
    }
    let east = 111.3 * low.0.to_radians().cos();
    let (wide, tall) = (((high.1 - low.1) * east).max(0.1), ((high.0 - low.0) * 111.2).max(0.1));
    let km = (r.width() as f64 / wide).min(r.height() as f64 / tall);
    let middle = ((low.0 + high.0) / 2.0, (low.1 + high.1) / 2.0);
    let place = |at: &(f64, f64)| r.center() + vec2(((at.1 - middle.1) * east * km) as f32, (-(at.0 - middle.0) * 111.2 * km) as f32);
    let mut points: Vec<Pos2> = Vec::new();
    // (A point a pixel and a half is enough.)
    for at in &ride.way {
        let at = place(at);
        if points.last().is_none_or(|last| last.distance(at) > 1.5) {
            points.push(at);
        }
    }
    (points, km as f32)
}

fn draw(ui: &Ui, r: Rect, ride: &Ride) {
    let (t, p) = (holo::theme(), ui.painter().with_clip_rect(r));
    let beside = r.width() > 560.0;
    let map = if beside { Rect::from_min_max(r.min, pos2(r.right() - 230.0, r.bottom())) } else { Rect::from_min_max(r.min, pos2(r.right(), r.top() + 0.62 * r.height())) };
    let (way, km) = laid(ride, map.shrink2(vec2(70.0, 34.0)));
    // In his light where it bends, in white where it runs straight on.
    let last = way.len() - 1;
    let bend = |k: usize| {
        let (come, go) = (way[k] - way[k.saturating_sub(5)], way[(k + 5).min(last)] - way[k]);
        if come.length() < 0.5 || go.length() < 0.5 { 0.0 } else { (come.normalized().dot(go.normalized()).clamp(-1.0, 1.0).acos().to_degrees() / 25.0).min(1.0) }
    };
    let colours: Vec<egui::Color32> = (0..=last).map(|k| (k.saturating_sub(3)..=(k + 3).min(last)).map(bend).fold(0.0, f32::max)).map(|bent| holo::a(t.ink(), 0.5).lerp_to_gamma(t.accent(), bent)).collect();
    let mut light = holo::Light::new(&p);
    light.halo(&way, false, 7.0, holo::lit(t.accent(), 0.10));
    light.ribbon(&way, &colours, false, 1.8);
    light.paint(&p);
    // A tick every ten kilometres, on its outer side.
    let middle = map.center();
    let tens = (ride.km / 10.0) as usize;
    for k in 1..=tens {
        let at = way[((way.len() - 1) as f64 * (k as f64 * 10.0 / ride.km).min(1.0)) as usize];
        let out = (at - middle).normalized();
        holo::path(&p, &[at + out * 3.0, at + out * 8.0], holo::a(t.ink(), 0.55));
    }
    let Some(home) = way.first().copied() else { return };
    holo::fill(&p, &holo::plate(Rect::from_center_size(home, vec2(9.0, 9.0)), [0.0; 4]), t.accent());
    let mut named: Vec<Rect> = Vec::new();
    let mut names = |at: Pos2, name: &str, strong: bool| {

        let galley = holo::galley(&p, Face::Body, name, 12.5, holo::a(t.ink(), if strong { 1.0 } else { 0.85 }));
        let size = galley.size();
        let x = if at.x < middle.x { at.x - 12.0 - size.x } else { at.x + 12.0 };

        let mut place = Rect::from_min_size(pos2(x.clamp(map.left() + 4.0, map.right() - size.x - 4.0), at.y - size.y / 2.0), size);
        // (Two towns close by: the second one below the first.)
        while let Some(other) = named.iter().find(|other| other.expand(2.0).intersects(place)) {
            place = place.translate(vec2(0.0, other.bottom() + 3.0 - place.top()));
        }
        named.push(place);
        // (The line goes on behind it.)
        p.rect_filled(place.expand2(vec2(4.0, 1.0)), 0.0, t.void());
        p.galley(place.min, galley, t.ink());
    };
    names(home, "Home", true);
    for (share, town) in &ride.towns {
        let at = way[((way.len() - 1) as f64 * share) as usize];
        p.circle_filled(at, 3.0, t.ink());
        names(at, town, false);
    }
    // How far ten kilometres are here.
    let foot = pos2(map.left() + 9.0, map.bottom() - 8.0);
    holo::path(&p, &[foot - vec2(0.0, 4.0), foot, foot + vec2(km * 10.0, 0.0), foot + vec2(km * 10.0, -4.0)], holo::a(t.ink(), 0.6));
    holo::text(&p, foot + vec2(km * 10.0 + 6.0, 1.0), Align2::LEFT_BOTTOM, Face::Label, "10 km", 9.0, holo::a(t.ink(), 0.6));

    let list = if beside { Rect::from_min_max(pos2(map.right() + 16.0, r.top() + 12.0), r.max - vec2(8.0, 12.0)) } else { Rect::from_min_max(pos2(r.left() + 9.0, map.bottom() + 12.0), r.max - vec2(9.0, 8.0)) };
    holo_kit::section(&p, list.min, list.width(), "01", "The ride", 1.0);
    let hours = format!("{}:{:02} h", ride.minutes as u64 / 60, ride.minutes as u64 % 60);
    for (k, (name, is)) in [("Distance", format!("{:.0} km", ride.km)), ("Time", hours), ("Bends", format!("{:.0}° a km", ride.bends))].iter().enumerate() {
        holo_kit::pair(&p, Rect::from_min_size(list.min + vec2(0.0, 24.0 + k as f32 * 26.0), vec2(list.width(), 24.0)), name, is, 1.0);
    }
    holo::text(&p, pos2(r.right() - 9.0, r.bottom() - 4.0), Align2::RIGHT_BOTTOM, Face::Label, "Roads: OpenStreetMap", 9.0, holo::a(t.ink(), 0.5));
}

fn body(ui: &mut Ui) {
    let r = ui.available_rect_before_wrap();
    ui.allocate_rect(r, egui::Sense::hover());
    if let Some(ride) = ride_planner::shown() {
        draw(ui, r, &ride);
    }
}

pub(super) fn show(ctx: &egui::Context) {
    let title = ride_planner::shown().map_or("Ride".to_string(), |ride| format!("A ride of {:.0} km", ride.km));
    super::OwnView { id: "ride", title, size: [860.0, 560.0], least: [380.0, 460.0], block: [820.0, 520.0], open: || ride_planner::shown().is_some(), close: ride_planner::close, body }.show(ctx);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::visual_ui_verifier::{self as visual, Stage};

    #[test]
    fn a_ride_is_drawn_true_to_scale() {
        let _look = crate::holo_theme::look_for_pictures();
        let ride = ride_planner::sample();
        for (name, size) in [("wide", vec2(820.0, 520.0)), ("narrow", vec2(390.0, 620.0))] {
            let mut stage = Stage::new(size + vec2(48.0, 48.0));
            let frame = stage.frames(2, &mut |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| draw(ui, Rect::from_min_size(pos2(24.0, 24.0), size), &ride));
            });
            stage.raster(&frame).save(&format!("panel_ride_{name}"));
            assert_eq!(visual::text_over_text(&frame), Vec::<String>::new(), "{name}");
            for word in ["Home", "Musterstadt", "104 km", "2:29 h"] {
                assert!(!frame.find_text(word).is_empty(), "{name}: {word}");
            }
        }
        let (way, km) = laid(&ride, Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 400.0)));
        assert!(way.iter().all(|at| (-1.0..=401.0).contains(&at.x) && (-1.0..=401.0).contains(&at.y)) && km > 1.0);
    }
}
