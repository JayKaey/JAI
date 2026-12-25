//! The window of target practice (`target_practice.rs`): the targets, what became of every shot,
//! and how the round went.

use crate::game_sounds::{self as sounds, Sound};
use crate::holo::{self, a, lit, mix, Face, Light};
use crate::holo_motion::{ease_out_cubic, ease_out_expo, phase};
use crate::target_practice::{self as practice, End, Mark, Round, Target, TARGETS};
use crate::{holo_frame, holo_kit, room_camera};
use eframe::egui::{self, pos2, vec2, Align2, Id, Painter, Pos2, Rect, Sense, Ui};
use std::f32::consts::TAU;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

pub const ID: &str = "target_practice";
/// The line of figures over the field.
const HEAD: f32 = 58.;
/// The window's size, as it opened.
static SIZE: Mutex<Option<[f32; 2]>> = Mutex::new(None);

pub fn show(ctx: &egui::Context) {
    let mut size = SIZE.lock().unwrap_or_else(|e| e.into_inner());
    if !practice::is_open() {
        *size = None;
        return;
    }
    // (Most of the monitor he works at: where he shoots is where J.A.I. learns to read him.)
    let size = *size.get_or_insert_with(|| {
        let ppp = ctx.native_pixels_per_point().unwrap_or(1.).max(0.5);
        let monitor = crate::wallpaper::monitor_in_use(&crate::monitors::recent());
        monitor.map_or([1500., 950.], |monitor| {
            let [l, t, r, b] = monitor.work.map(|v| v as f32 / ppp);
            [(r - l) * 0.86, (b - t) * 0.86]
        })
    });
    if crate::gui::own_block(ctx, ID, "Target practice", size, practice::version(), true, body) {
        practice::close();
    }
}

fn body(ui: &mut Ui) {
    let all = ui.available_rect_before_wrap();
    let field = Rect::from_min_max(pos2(all.left(), all.top() + HEAD), all.max);
    let response = ui.interact(field, Id::new(ID), Sense::click_and_drag());
    // (A pinch that moves shoots as well, and does not carry the window off.)
    room_camera::takes_hold(&response, true, 0.);
    let (now, pressed, ppp, window) = ui.input(|i| (i.time, i.pointer.primary_pressed(), i.pixels_per_point(), i.viewport().inner_rect));
    let pointer = response.hover_pos().or_else(|| response.interact_pointer_pos());
    let mut game = practice::round();
    let waits = game.as_ref().is_none_or(|round| round.over.is_some_and(|(over, _)| now - over > 0.8));
    let first = Target::first(vec2(0.5, if game.is_some() { 0.8 } else { 0.5 }));
    match (pointer.filter(|_| pressed), game.as_mut().filter(|round| round.over.is_none())) {
        (Some(at), Some(round)) => match round.shoot(field, at, now, room_camera::doing().is_some()) {
            Some(true) => sounds::play(Sound::Hit),
            Some(false) => sounds::play(Sound::Shot),
            None => {}
        },
        (Some(at), None) if waits && first.hit_by(field, at, now) => {
            practice::begins();
            let mut round = Round::new((now * 1000.) as u32, now);
            round.marks.push(Mark { at: first.at(field, now), radius: first.radius, when: now, end: End::Hit(0) });
            *game = Some(round);
            sounds::play(Sound::Hit);
        }
        _ => {}
    }
    if let Some(round) = game.as_mut().filter(|round| round.over.is_none()) {
        round.step(field, now);
        if round.over.is_some() {
            practice::keep(round.score, round.by_hand());
        }
    }
    let round = game.as_ref();
    let first = Some(first).filter(|_| waits && round.is_none_or(|round| round.over.is_some()));
    let up = || round.into_iter().flat_map(|round| &round.up).chain(&first);
    if let Some(window) = window {
        let desktop = |at: Pos2| (window.min.to_vec2() + at.to_vec2()) * ppp;
        // (One he has just hit still says what that shot meant.)
        let hit = round.into_iter().flat_map(|round| &round.marks).filter(|mark| matches!(mark.end, End::Hit(_)) && now - mark.when < 0.5);
        practice::stand(up().map(|target| (desktop(target.at(field, now)), target.radius * ppp)).chain(hit.map(|mark| (desktop(mark.at), mark.radius * ppp))).collect());
    }

    let (p, t) = (ui.painter_at(all), holo::theme());
    backdrop(&p, field);
    head(&p, all, round);
    for (i, target) in up().enumerate() {
        let (k, at) = (ease_out_expo(((now - target.since) / 0.35) as f32), target.at(field, now));
        let mut light = lamp(&p, i, at, target.radius);
        drawn(&mut light, at, target.radius * (0.4 + 0.6 * k), target.left(now), now, k);
        light.paint(&p);
    }
    let marks = || round.into_iter().flat_map(|round| &round.marks).map(|mark| (mark, (now - mark.when) as f32)).filter(|(_, age)| *age < 1.);
    for (i, (mark, age)) in marks().enumerate() {
        let mut light = lamp(&p, 10 + i, mark.at, mark.radius);
        became(&mut light, mark, age);
        light.paint(&p);
    }
    let mut light = Light::new(&p);
    for (mark, age) in marks().filter(|(mark, age)| mark.end != End::Gone && *age < 0.16) {
        // His shot, from where he stands: before the middle of the screen.
        let k = 1. - age / 0.16;
        light.neon(&[field.center_bottom(), mark.at], false, 1. + 3. * k, lit(t.hot(), k), k);
        light.spark(mark.at, 16. * k + 4., lit(t.hot(), k));
    }
    light.paint(&p);
    if let Some(at) = pointer {
        let on = up().any(|target| target.hit_by(field, at, now));
        let colour = if on { t.accent() } else { t.ink() };
        let colour = crate::interface::hex([colour.r(), colour.g(), colour.b()]);
        let sight = format!(r#"<g fill="none" stroke="{colour}" stroke-width="1.6" stroke-opacity="0.95"><circle cx="26" cy="26" r="12"/><path d="M42 26h8M10 26h-8M26 42v8M26 10v-8"/></g><circle cx="26" cy="26" r="4.5" fill="{colour}" fill-opacity="0.22"/><circle cx="26" cy="26" r="1.8" fill="{colour}"/>"#);
        crate::gui_pointer::show(&p, at, 52., sight);
    }
    marks().for_each(|(mark, age)| said(&p, mark, age));
    if let Some(at) = first.as_ref().map(|first| first.at(field, now) + vec2(0., first.radius + 22.)) {
        holo::text(&p, at, Align2::CENTER_CENTER, Face::Label, if round.is_some() { "Shoot for another round" } else { "Shoot to begin" }, 9., t.ink());
    }
    if let Some((round, (over, before))) = round.and_then(|round| Some((round, round.over?))) {
        result(&p, field, round, before, ease_out_cubic(((now - over) / 0.4) as f32));
    }
    // (A round is drawn as often as the screen shows it, the waiting target thirty times a second.)
    let still = round.is_none_or(|round| round.over.is_some_and(|(over, _)| now - over > 1.5));
    ui.ctx().request_repaint_after(Duration::from_millis(if still { 33 } else { 0 }));
}

/// The table he shoots over: a grid, and circles about its middle.
fn backdrop(p: &Painter, field: Rect) {
    let ink = holo::theme().ink();
    holo::dot_field(p, field, 40., field.center(), a(ink, 0.13));
    for part in [0.16, 0.32, 0.48] {
        p.circle_stroke(field.center(), field.height() * part, (1., a(ink, 0.08)));
    }
    holo::rule(p, field.left_center(), field.right_center(), a(ink, 0.07));
    holo::rule(p, field.center_top(), field.center_bottom(), a(ink, 0.07));
    holo::rule(p, field.left_top(), field.right_top(), a(ink, 0.2));
}

/// The line of figures.
fn head(p: &Painter, all: Rect, round: Option<&Round>) {
    let t = holo::theme();
    let best = practice::best()[usize::from(!round.map_or_else(|| room_camera::doing().is_some(), Round::by_hand))];
    let of = |value: Option<String>| value.unwrap_or_else(|| "0".into());
    let figures = [
        ("Score", of(round.map(|round| round.score.to_string())), 130.),
        ("Targets", format!("{} / {TARGETS}", round.map_or(0, Round::came)), 130.),
        ("In a row", of(round.map(|round| round.row.to_string())), 100.),
        ("Best", best.to_string(), 120.),
    ];
    let mut x = all.left() + 2.;
    for (label, value, wide) in figures {
        holo::text(p, pos2(x, all.top() + 4.), Align2::LEFT_TOP, Face::Label, label, 8., t.muted());
        holo::text(p, pos2(x, all.top() + 18.), Align2::LEFT_TOP, Face::Figure, &value, 24., t.ink());
        x += wide;
    }
    let how = match (room_camera::doing().is_some(), room_camera::watching()) {
        (true, _) => "Point and pinch",
        (_, true) => "Raise your open hand, point and pinch, or click",
        _ => "Click to shoot, or have him watch and use your hand",
    };
    if all.right() - x > 330. {
        holo::text(p, pos2(all.right() - 2., all.top() + 30.), Align2::RIGHT_CENTER, Face::Body, how, 13., t.muted());
    }
}

/// The corners of a body of twenty faces, and which of them an edge joins.
static BODY: LazyLock<(Vec<[f32; 3]>, Vec<(usize, usize)>)> = LazyLock::new(|| {
    let golden = (1. + 5f32.sqrt()) / 2.;
    let size = (1. + golden * golden).sqrt();
    let mut corners = Vec::new();
    for (one, two) in [(-1., -golden), (-1., golden), (1., -golden), (1., golden)] {
        corners.extend([[0., one, two], [one, two, 0.], [two, 0., one]].map(|corner| corner.map(|v| v / size)));
    }
    let far = |i: usize, j: usize| (0..3).map(|axis| (corners[i][axis] - corners[j][axis]).powi(2)).sum::<f32>().sqrt();
    let edges = (0..12).flat_map(|i| (i + 1..12).map(move |j| (i, j))).filter(|(i, j)| far(*i, *j) < 1.2).collect();
    (corners, edges)
});

/// The wire body of a target, turning; `apart`: how far its edges have flown from each other.
fn drone(light: &mut Light, at: Pos2, radius: f32, now: f64, apart: f32, strength: f32) {
    let t = holo::theme();
    let (corners, edges) = &*BODY;
    let turn = (now * 0.9 + f64::from(at.x) * 0.01) as f32;
    let ((s, c), (tilt_s, tilt_c)) = (turn.sin_cos(), (0.45 + 0.25 * (turn * 0.6).sin()).sin_cos());
    let turned = |[x, y, z]: [f32; 3]| {
        let (x, z) = (x * c + z * s, z * c - x * s);
        (vec2(x, y * tilt_c - z * tilt_s), y * tilt_s + z * tilt_c)
    };
    for (i, j) in edges {
        let ((from, near), (to, nearer)) = (turned(corners[*i]), turned(corners[*j]));
        let middle = (from + to) / 2.;
        // (What is nearer is brighter, what is behind falls back into the deep tone.)
        let depth = 0.5 + (near + nearer) / 4.;
        let end = |corner: egui::Vec2| at + (middle * (1. + 2.6 * apart) + (corner - middle) * (1. - 0.6 * apart)) * radius;
        light.strip(&[end(from), end(to)], false, 1. + depth, lit(mix(t.deep(), t.accent(), depth), strength * (0.25 + 0.75 * depth)));
    }
}

/// A target: the body in the ring of the time it has left.
fn drawn(light: &mut Light, at: Pos2, radius: f32, left: f32, now: f64, strength: f32) {
    let t = holo::theme();
    drone(light, at, radius * 0.6, now, 0., strength);
    light.spark(at, radius * 0.13, lit(t.hot(), 0.9 * strength));
    light.ring(at, radius, 1., lit(t.ink(), 0.28 * strength));
    light.ticks(at, radius + 4., radius + 10., 0., TAU, 4, 1., lit(t.ink(), 0.5 * strength));
    let colour = if left < 0.25 { t.alert() } else { t.accent() };
    light.arc(at, radius, -TAU / 4., -TAU / 4. + TAU * left, 2.6, lit(colour, 0.95 * strength));
}

/// The light of a target or of what is left of one: its glow is as wide as it is.
fn lamp(p: &Painter, slot: usize, at: Pos2, radius: f32) -> Light {
    let mut light = crate::holo_core::glow(p, Id::new((ID, slot)), at, radius * 3.2, false);
    light.spill = 0.42;
    light
}

/// What became of a target or a shot, `age` seconds later.
fn became(light: &mut Light, mark: &Mark, age: f32) {
    let t = holo::theme();
    let fades = |over: f32| (1. - age / over).clamp(0., 1.);
    match mark.end {
        End::Hit(_) => {
            let k = fades(0.75);
            if k > 0. {
                drone(light, mark.at, mark.radius * 0.6, mark.when, ease_out_cubic(1. - k), k * k);
            }
            let k = fades(0.5);
            light.ring(mark.at, mark.radius * (1. + 1.3 * ease_out_expo(1. - k)), 1. + 3. * k, lit(t.accent(), k * k));
        }
        End::Missed(_) => {
            let k = fades(0.9);
            light.ticks(mark.at, 3., 9., TAU / 8., TAU * 9. / 8., 4, 1.4, lit(t.ink(), 0.8 * k));
        }
        End::Gone => {
            let k = fades(0.4);
            light.ring(mark.at, mark.radius * k, 1.4, lit(t.alert(), 0.8 * k));
        }
    }
}

/// The words to it: what a hit was worth, how far off a miss was.
fn said(p: &Painter, mark: &Mark, age: f32) {
    let t = holo::theme();
    match mark.end {
        End::Hit(points) if points > 0 => {
            let at = mark.at - vec2(0., 10. + 26. * ease_out_cubic(age / 0.8));
            holo::text(p, at, Align2::CENTER_BOTTOM, Face::Figure, &format!("+{points}"), 24., a(t.ink(), 1. - phase(age, 0.5, 0.9)));
        }
        End::Missed(Some((middle, off))) if off < 400. => {
            let k = 1. - phase(age, 0.5, 0.9);
            holo::rule(p, mark.at, middle, a(t.ink(), 0.35 * k));
            holo::text(p, mark.at + vec2(0., 14.), Align2::CENTER_TOP, Face::Mono, &format!("{off:.0} px off"), 11., a(t.ink(), 0.85 * k));
        }
        _ => {}
    }
}

/// How the round went.
fn result(p: &Painter, field: Rect, round: &Round, before: u32, k: f32) {
    let t = holo::theme();
    let mut rows = vec![("Hits", format!("{} of {TARGETS}", round.hits.len())), ("Shots", round.shots.to_string())];
    if let Some((took, off)) = round.hit() {
        rows.extend([("Time to hit", format!("{took:.2} s")), ("From the middle", format!("{off:.0} px"))]);
    }
    if let Some((then, now)) = practice::learnt() {
        rows.push(("Your finger as he read it", format!("{then:.0} px off, then {now:.0}")));
    }
    let size = vec2(430., 104. + 22. * rows.len() as f32);
    let card = Rect::from_center_size(pos2(field.center().x, field.top() + field.height() * 0.36), size);
    holo_frame::card(p, card, 0., k);
    let (left, inner) = (card.left() + 22., card.width() - 44.);
    holo::text(p, pos2(left, card.top() + 18.), Align2::LEFT_TOP, Face::Label, "Round over", 9., a(t.muted(), k));
    let score = holo::text(p, pos2(left, card.top() + 34.), Align2::LEFT_TOP, Face::Figure, &round.score.to_string(), 42., a(t.ink(), k));
    if round.score > before {
        holo_kit::chip(p, pos2(score.right() + 14., score.center().y - 7.), "New best", t.accent(), true, k);
    }
    for (i, (label, value)) in rows.iter().enumerate() {
        holo_kit::pair(p, Rect::from_min_size(pos2(left, card.top() + 90. + 22. * i as f32), vec2(inner, 20.)), label, value, k);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::visual_ui_verifier::{self as visual, Stage};
    use egui::PointerButton;
    use std::cell::Cell;

    const STAGE: egui::Vec2 = vec2(1500., 950.);

    fn field() -> Rect {
        Rect::from_min_max(pos2(14., 14. + HEAD), pos2(STAGE.x - 14., STAGE.y - 14.))
    }

    /// `frame` as a picture, every text of it whole and nothing over anything.
    fn picture(stage: &Stage, frame: &visual::Frame, name: &str) {
        stage.raster(frame).save(name);
        assert_eq!(visual::clipped_text(frame), Vec::<String>::new(), "{name}");
        assert_eq!(visual::text_over_text(frame), Vec::<String>::new(), "{name}");
    }

    #[test]
    fn the_body_has_twenty_faces() {
        assert_eq!((BODY.0.len(), BODY.1.len()), (12, 30));
    }

    #[test]
    fn he_shoots_a_whole_round_and_sees_how_it_went() {
        let _look = crate::holo_theme::look_for_pictures();
        let _one = crate::kit::test_lock();
        practice::close();
        practice::forget_best();
        let (mut stage, clock) = (Stage::new(STAGE), Cell::new(0.));
        let mut window = |ctx: &egui::Context| {
            clock.set(ctx.input(|i| i.time));
            egui::CentralPanel::default().frame(egui::Frame::none().fill(holo::theme().glass()).inner_margin(14.)).show(ctx, body);
        };
        let frame = stage.frames(3, &mut window);
        assert!(!frame.find_text("SHOOT TO BEGIN").is_empty());
        picture(&stage, &frame, "panel_target_practice");
        // (Beside it nothing happens; on it a round begins.)
        stage.click(pos2(200., 300.), PointerButton::Primary, &mut window);
        assert!(practice::round().is_none());
        stage.click(field().center(), PointerButton::Primary, &mut window);
        assert!(practice::round().is_some());
        let (mut shots, mut pictured) = (0, false);
        // (Asked in a function of its own: the window takes the round itself, and waits for whoever holds it.)
        let going = || practice::round().as_ref().filter(|round| round.over.is_none()).map(|round| (round.up.clone(), round.marks.len()));
        while let Some((up, marks)) = going() {
            let frame = stage.frames(1, &mut window);
            let now = clock.get();
            assert!(now < 200., "the round never ends");
            // (He waits until three are up, once, for the picture: with a miss and a hit in it.)
            if !pictured && shots > 15 && up.len() < 3 {
                continue;
            }
            let Some(target) = up.iter().find(|target| now - target.since > 0.7) else { continue };
            shots += 1;
            let aside = if shots % 7 == 0 { vec2(0., target.radius + 40.) } else { vec2(9., 6.) };
            stage.click(target.at(field(), now) + aside, PointerButton::Primary, &mut window);
            if !pictured && up.len() == 3 && marks > 0 {
                pictured = true;
                let frame = stage.frames(6, &mut window);
                picture(&stage, &frame, "panel_target_practice_round");
            }
            drop(frame);
        }
        assert!(pictured, "three were never up at once");
        [96., 88., 70., 52., 41., 38.].into_iter().for_each(practice::read);
        let frame = stage.frames(100, &mut window);
        for text in ["ROUND OVER", "NEW BEST", "SHOOT FOR ANOTHER ROUND", "92 px off, then 40"] {
            assert!(!frame.find_text(text).is_empty(), "{text} does not stand there");
        }
        picture(&stage, &frame, "panel_target_practice_over");
        practice::close();
        practice::forget_best();
    }
}
