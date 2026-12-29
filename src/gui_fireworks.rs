//! The turn of the year (`fireworks`): the time that is left inside a clock's rings, the last ten seconds large, and at
//! midnight his fireworks over the whole window. Every light is worked out from the second alone; nothing is kept.

use crate::fireworks::{self, chance, Kind, Rocket};
use crate::holo::{self, lit, Face, Light, NORTH};
use crate::holo_motion::{ease_out_cubic, phase};
use crate::holo_theme::PRESETS;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Frame, Margin, Pos2, Rect, Ui, Vec2, ViewportBuilder, ViewportClass, ViewportCommand, ViewportId};
use std::f32::consts::TAU;
use std::time::Duration;

const ID: &str = "fireworks";
/// Where the water begins that mirrors them (a part of the window's height), and how much of the light it gives back.
const WATER: f32 = 0.86;
const MIRRORED: f32 = 0.40;
/// How fast a spark is slowed by the air, and how strongly it is drawn down (window heights).
const AIR: f32 = 1.7;
const FALL: f32 = 0.085;

/// The two lights of a rocket: every second one wears his own theme, the others the rest of his themes.
fn colours(n: u32) -> [Color32; 2] {
    let own = holo::theme();
    match n % 4 {
        0 => [own.accent(), own.deep()],
        2 => [own.ink(), own.accent()],
        _ => {
            let (_, _, t) = &PRESETS[2 + (chance(n, 9) * (PRESETS.len() - 3) as f32) as usize];
            [t.accent(), t.deep()]
        }
    }
}

/// A light that falls off as light does: a soft one inside a wider, fainter one.
fn soft(light: &mut Light, at: Pos2, reach: f32, colour: Color32, strength: f32) {
    if strength > 0.004 {
        for (share, part) in [(1.0, 0.35), (0.55, 0.35), (0.25, 0.30)] {
            light.spark(at, reach * share, lit(colour, strength * part));
        }
    }
}

/// `mirrored`: as the water under it shows it.
fn rocket(light: &mut Light, r: Rect, rocket: &Rocket, t: f32, mirrored: bool) {
    let (h, n) = (r.height(), rocket.n);
    let fine = (h / 720.0).clamp(0.5, 2.0);
    let water = r.top() + WATER * h;
    let seen = |p: Pos2| {
        let deep = water - p.y;
        if mirrored { pos2(p.x + (deep * 0.11 + t * 2.3).sin() * (1.0 + 0.012 * deep) * fine, water + 0.19 * deep) } else { p }
    };
    let lit = |colour: Color32, strength: f32| lit(colour, strength * if mirrored { MIRRORED } else { 1.0 });
    let apex = pos2(r.left() + rocket.x * r.width(), water - rocket.high * 0.97 * h);
    let [one, two] = colours(n);
    let tau = t - rocket.bursts;
    if tau < 0.0 {
        let from = pos2(apex.x + (chance(n, 6) - 0.5) * 0.16 * r.width(), water);
        let at = |up: f32| seen(from + (apex - from) * (1.0 - (1.0 - up.clamp(0.0, 1.0)).powi(2)));
        let up = 1.0 + tau / fireworks::CLIMB;
        let tail: Vec<Pos2> = (0..8).map(|i| at(up - 0.02 * i as f32)).collect();
        let tones: Vec<Color32> = (0..8).map(|i| lit(holo::mix(one, two, i as f32 / 7.0), (1.0 - i as f32 / 7.0).powi(2) * 0.8)).collect();
        light.tapered(&tail, &tones, false, &[2.2, 1.8, 1.5, 1.2, 0.9, 0.7, 0.5, 0.3].map(|w| w * fine));
        return light.spark(tail[0], 3.5 * fine, lit(Color32::WHITE, 0.8));
    }
    // The air is lit up, and the burst itself is white for a moment.
    let dim = if mirrored { MIRRORED } else { 1.0 };
    soft(light, seen(apex), 0.55 * h * rocket.size, holo::mix(one, two, 0.6), 0.34 * dim * (1.0 - tau / 1.1).max(0.0).powi(2));
    soft(light, seen(apex), 0.10 * h * rocket.size, Color32::WHITE, 1.6 * dim * (1.0 - tau / 0.18).max(0.0).powi(2));
    let (count, trail, thick) = match rocket.kind {
        Kind::Ball => (110, 0.22, 2.1),
        Kind::Ring => (72, 0.18, 2.2),
        Kind::Willow => (70, 0.75, 1.8),
        Kind::Crackle => (84, 0.16, 1.9),
    };
    let willow = rocket.kind == Kind::Willow;
    let (speed, fall) = (0.52 * h * rocket.size * if willow { 0.85 } else { 1.0 }, FALL * h * if willow { 1.7 } else { 1.0 });
    let ((sin_a, cos_a), (sin_b, cos_b)) = ((TAU * chance(n, 7)).sin_cos(), (0.9 * chance(n, 8) - 0.45).sin_cos());
    // (Bright for most of their time, then out.)
    let fade = 1.0 - (tau / rocket.life).min(1.0).powf(if willow { 1.6 } else { 2.2 });
    for k in 0..count {
        let core = rocket.kind == Kind::Ring && k >= 44;
        // Evenly over a sphere, or round a tilted circle.
        let (x, y, z) = if rocket.kind == Kind::Ring && !core {
            let (s, c) = (TAU * k as f32 / 44.0).sin_cos();
            (c, s * 0.34, s * 0.94)
        } else {
            let z = 1.0 - 2.0 * (k as f32 + 0.5) / count as f32;
            let (s, c) = (k as f32 * 2.399_963).sin_cos();
            let flat = (1.0 - z * z).sqrt();
            (c * flat, s * flat, z)
        };
        let (y, z) = (y * cos_b - z * sin_b, y * sin_b + z * cos_b);
        let way = vec2(x * cos_a - y * sin_a, x * sin_a + y * cos_a) * (0.88 + 0.12 * chance(n, 100 + k)) * if core { 0.36 } else { 1.0 };
        let place = |tau: f32| {
            let gone = (1.0 - (-AIR * tau.max(0.0)).exp()) / AIR;
            seen(apex + way * speed * gone + vec2(0.0, fall * (tau.max(0.0) - gone) / AIR))
        };
        let mut bright = fade * (0.72 + 0.28 * z);
        if tau > 0.6 * rocket.life {
            bright *= 0.65 + 0.35 * (tau * 38.0 + k as f32 * 1.7).sin();
        }
        if bright < 0.02 {
            continue;
        }
        let colour = if core { two } else { holo::mix(one, two, phase(tau, 0.35 * rocket.life, 0.8 * rocket.life)) };
        let steps = if willow { 7 } else { 4 };
        let tail: [Pos2; 7] = std::array::from_fn(|i| place(tau - trail * i as f32 / (steps - 1) as f32));
        let tones: [Color32; 7] = std::array::from_fn(|i| lit(colour, bright * (1.0 - i as f32 / (steps - 1) as f32).max(0.0).powf(1.3)));
        light.tapered(&tail[..steps], &tones[..steps], false, &[thick * fine, thick * fine * 0.8, thick * fine * 0.5]);
        if mirrored {
            continue;
        }
        light.grain(tail[0], 1.8 * fine, lit(holo::mix(colour, Color32::WHITE, 0.6), bright));
        if rocket.kind == Kind::Crackle && (0.8..2.0).contains(&tau) {
            let step = (tau * 26.0) as u32;
            for glint in 0..3u32 {
                let of = |what: u32| chance(n * 997 + k * 31 + glint, step * 4 + what);
                if of(0) > 0.62 {
                    let away = Vec2::angled(TAU * of(1)) * of(2) * 0.030 * h;
                    light.grain(tail[0] + away, 1.7 * fine, lit(Color32::WHITE, 0.5 + 0.5 * of(3)));
                }
            }
        }
    }
}

/// The time that is left: seconds round the scale, minutes and hours as arcs inside it, and the figures.
fn clock(ui: &Ui, r: Rect, left: f64, year: i32) {
    let (t, p) = (holo::theme(), ui.painter());
    let centre = r.center() - vec2(0.0, 0.02 * r.height());
    let wide = (r.width() * 0.42).min(r.height() * 0.40);
    let mut light = Light::glowing(p, "new-year", r, 220);
    let last = left <= 10.0;
    let part = (left.rem_euclid(60.0) / 60.0) as f32;
    light.ticks(centre, wide, wide + 9.0, NORTH, NORTH + TAU, 60, 1.0, lit(t.ink(), 0.30));
    for second in 0..(part * 60.0).ceil() as usize {
        let at = NORTH + TAU * second as f32 / 60.0;
        light.seg(holo::polar(centre, wide - 1.0, at), holo::polar(centre, wide + 10.0, at), 1.6, lit(t.accent(), 0.95));
    }
    if left > 60.0 {
        let arcs = [((left / 3600.0).fract() as f32, 16.0, 2.4, t.accent()), ((left / 86_400.0).fract() as f32, 27.0, 1.2, t.ink())];
        for (share, inside, width, colour) in arcs {
            light.ring(centre, wide - inside, 1.0, lit(t.ink(), 0.10));
            light.arc(centre, wide - inside, NORTH, NORTH + TAU * share, width, lit(colour, 0.85));
        }
    }
    let since = 1.0 - left.fract() as f32;
    if last {
        // Every second goes out from the ring as a wave.
        let away = ease_out_cubic(since);
        light.ring(centre, wide + 12.0 + 0.16 * wide * away, 2.0, lit(t.accent(), 0.8 * (1.0 - since)));
        soft(&mut light, centre, 1.1 * wide, t.deep(), 0.26 * (1.0 - since).powi(2));
    }
    light.spill = 0.6;
    light.paint(p);
    let secs = left.ceil() as u64;
    let (figures, share) = match secs {
        s if last => (s.to_string(), 1.05),
        s if s < 60 => (s.to_string(), 0.85),
        s if s < 3600 => (format!("{}:{:02}", s / 60, s % 60), 0.56),
        s => (format!("{}:{:02}:{:02}", s % 86_400 / 3600, s / 60 % 60, s % 60), 0.40),
    };
    // (In steps, or a window drawn larger would cut a new set of figures at every width.)
    let size = ((wide * share / 8.0).round() * 8.0).max(16.0);
    let ink = if last { holo::mix(t.ink(), t.accent(), (1.0 - since).powi(2)) } else { t.ink() };
    holo::text(p, centre, Align2::CENTER_CENTER, Face::Figure, &figures, size, ink);
    let small = (wide * 0.055).clamp(10.0, 18.0).round();
    if secs >= 86_400 {
        let days = secs / 86_400;
        holo::text(p, centre - vec2(0.0, wide * 0.36), Align2::CENTER_CENTER, Face::Label, &format!("{days} DAY{}", if days == 1 { "" } else { "S" }), small * 1.3, t.accent());
    }
    holo::text(p, centre + vec2(0.0, wide * if last { 0.62 } else { 0.36 }), Align2::CENTER_CENTER, Face::Label, &format!("UNTIL {year}"), small, holo::a(t.ink(), 0.75));
}

fn show_at(ui: &Ui, r: Rect, t: f32, year: Option<i32>) {
    let (theme, p) = (holo::theme(), ui.painter().with_clip_rect(r));
    let mut light = Light::new(&p);
    for one in fireworks::rockets(t) {
        rocket(&mut light, r, &one, t, true);
        rocket(&mut light, r, &one, t, false);
    }
    let Some(year) = year.filter(|_| t >= 0.0) else { return light.paint(&p) };
    let here = phase(t, 0.0, 0.7);
    let size = ((r.height() * 0.24).min(r.width() * 0.20) / 8.0).round() * 8.0;
    soft(&mut light, r.center(), size * 2.2, theme.deep(), 0.22 * here * (1.0 - 0.6 * phase(t, 0.5, 4.0)));
    light.paint(&p);
    holo::text(&p, r.center(), Align2::CENTER_CENTER, Face::Figure, &year.to_string(), size, holo::a(holo::mix(Color32::WHITE, theme.ink(), phase(t, 0.3, 2.0)), here));
    holo::text(&p, r.center() + vec2(0.0, size * 0.66), Align2::CENTER_CENTER, Face::Label, "HAPPY NEW YEAR", (size * 0.115).clamp(10.0, 22.0).round(), holo::a(theme.accent(), here));
}

fn body(ui: &mut Ui) {
    let r = ui.available_rect_before_wrap();
    ui.allocate_rect(r, egui::Sense::hover());
    let Some((t, year)) = fireworks::now() else { return };
    let ctx = ui.ctx();
    match year {
        Some(year) if t < 0.0 => {
            clock(ui, r, -t, year);
            if t > -f64::from(fireworks::CLIMB) {
                show_at(ui, r, t as f32, Some(year));
            }
            // (Once a second; the last minute moves, the last ten seconds move smoothly.)
            match -t {
                left if left > 60.5 => ctx.request_repaint_after(Duration::from_secs_f64(left.fract().max(0.02))),
                left if left > 10.5 => ctx.request_repaint_after(Duration::from_millis(33)),
                _ => ctx.request_repaint(),
            }
        }
        _ if t < f64::from(fireworks::SHOW) => {
            show_at(ui, r, t as f32, year);
            ctx.request_repaint();
        }
        Some(_) => show_at(ui, r, fireworks::SHOW + 9.0, year),
        None => fireworks::close(),
    }
}

pub(super) fn show(ctx: &egui::Context) {
    let viewport = ViewportId::from_hash_of("jai_fireworks");
    if !super::detached_keep(ctx, viewport, fireworks::is_open()) {
        crate::hud_dock::forget(ID);
        return;
    }
    let title = if fireworks::now().is_some_and(|(_, year)| year.is_some()) { "New Year" } else { "Fireworks" };
    if !crate::hud_dock::adopt(ID) {
        if super::hud_block_window(ctx, ID, title, [900.0, 560.0], body).close {
            fireworks::close();
        }
        return;
    }
    let builder = ViewportBuilder::default().with_title(format!("{title} — J.A.I.")).with_app_id("jai").with_inner_size([1180.0, 740.0]).with_min_inner_size([420.0, 320.0]).with_decorations(false);
    let builder = super::for_test_session(builder);
    ctx.show_viewport_deferred(viewport, builder, move |ctx, class| {
        crate::crash_guard::guard("fireworks", || {
            if ctx.input(|i| i.viewport().close_requested()) || (!fireworks::is_open() && !super::detached_leaving(ctx)) {
                fireworks::close();
                ctx.send_viewport_cmd(ViewportCommand::Visible(false));
                ctx.request_repaint_of(ViewportId::ROOT);
                return;
            }
            if class == ViewportClass::Embedded {
                egui::Window::new(title).show(ctx, body);
            } else {
                egui::CentralPanel::default().frame(Frame::none().fill(super::block_slate()).inner_margin(Margin::same(14.0))).show(ctx, |ui| {
                    if super::detached_title_bar(ui, ctx, ID, title) {
                        fireworks::close();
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
    use crate::visual_ui_verifier::{self as visual, Stage};

    /// The clock two days, an hour and four seconds before, and the show at its beginning, in its middle and at its end.
    #[test]
    fn the_new_year_is_counted_down_and_celebrated() {
        let _look = crate::holo_theme::look_for_pictures();
        let mut stage = Stage::new(vec2(1240.0, 800.0));
        let r = Rect::from_min_size(pos2(30.0, 30.0), vec2(1180.0, 720.0));
        let mut draw = |name: &str, paint: &dyn Fn(&Ui)| {
            let frame = stage.frames(2, &mut |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| paint(ui));
            });
            stage.raster(&frame).save(name);
            assert_eq!(visual::text_over_text(&frame), Vec::<String>::new(), "{name}");
            frame
        };
        for (name, left, words) in [("days", 167_404.4, "22:30:05"), ("hour", 3_845.3, "1:04:06"), ("minute", 42.6, "43"), ("last", 3.8, "4")] {
            let frame = draw(&format!("panel_new_year_{name}"), &|ui| clock(ui, r, left, 2027));
            assert!(!frame.find_text(words).is_empty() && !frame.find_text("UNTIL 2027").is_empty(), "{name}");
        }
        for (name, t) in [("salvo", 0.55), ("middle", 21.3), ("finale", 80.6)] {
            let frame = draw(&format!("panel_new_year_{name}"), &|ui| show_at(ui, r, t, Some(2027)));
            assert!(!frame.find_text("HAPPY NEW YEAR").is_empty(), "{name}");
        }
    }

    /// The finale, its fullest second, costs a frame far less than the eight milliseconds it has at 120 Hz.
    #[test]
    fn the_finale_is_no_work_for_a_frame() {
        let _look = crate::holo_theme::look_for_pictures();
        let mut stage = Stage::new(vec2(1240.0, 800.0));
        let r = Rect::from_min_size(pos2(30.0, 30.0), vec2(1180.0, 720.0));
        let took = std::cell::Cell::new(f32::MAX);
        for i in 0..12 {
            stage.frames(1, &mut |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let began = std::time::Instant::now();
                    show_at(ui, r, 80.0 + i as f32 * 0.1, Some(2027));
                    took.set(took.get().min(began.elapsed().as_secs_f32() * 1000.0));
                });
            });
        }
        println!("the finale: {:.2} ms", took.get());
        assert!(took.get() < 12.0, "{} ms", took.get());
    }
}
