//! The Mixer block ("open the mixer"): a fader and a mute key for the master volume and for every
//! app with a channel, read off the real mixer twice a second while the block is open. A fader
//! goes through `audio_mixer::slide` (a drag is a hundred changes a second), a mute key through
//! `control_audio_mixer`, the way a spoken request goes.

use super::{strip_ink, strip_muted};
use crate::audio_mixer::Channel;
use crate::holo::Face;
use eframe::egui::{self, Frame, Margin, RichText, Ui, ViewportBuilder, ViewportClass, ViewportCommand, ViewportId};
use serde_json::json;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tokio::runtime::Handle;
use tracing::warn;

/// The block's id on the board.
pub(super) const ID: &str = "audio_mixer";
const TITLE: &str = "Mixer // every channel";
/// How often the channels are read while the block is open.
const READ_EVERY: Duration = Duration::from_millis(500);
/// A fader stays where his hand left it this long (the device takes a moment to say so itself).
const HELD_FOR: Duration = Duration::from_millis(900);
const FADER_WIDTH: f32 = 240.0;
static OPEN: AtomicBool = AtomicBool::new(false);
/// A reading is under way.
static READING: AtomicBool = AtomicBool::new(false);
/// What the last reading found (and his hand changed since).
static CHANNELS: Mutex<Vec<Channel>> = Mutex::new(Vec::new());
static LAST_READ: Mutex<Option<Instant>> = Mutex::new(None);
static LAST_TOUCH: Mutex<Option<Instant>> = Mutex::new(None);

fn lock<T>(m: &'static Mutex<T>) -> MutexGuard<'static, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) fn open() {
    // (Read at once: a fader from the last time it was open is not where the sound is now.)
    *lock(&LAST_READ) = None;
    *lock(&LAST_TOUCH) = None;
    OPEN.store(true, Ordering::Release);
}

/// Closes the block.
pub(super) fn close() {
    OPEN.store(false, Ordering::Release);
}

pub(super) fn is_open() -> bool {
    OPEN.load(Ordering::Acquire)
}

/// The channels are read again when that is due and no reading is under way.
fn refresh(rt: &Handle) {
    if lock(&LAST_READ).is_some_and(|at| at.elapsed() < READ_EVERY) || READING.swap(true, Ordering::AcqRel) {
        return;
    }
    *lock(&LAST_READ) = Some(Instant::now());
    rt.spawn(async {
        match crate::audio_mixer::channels().await {
            Ok(channels) if !lock(&LAST_TOUCH).is_some_and(|at| at.elapsed() < HELD_FOR) => *lock(&CHANNELS) = channels,
            Ok(_) => {}
            Err(e) => warn!("[MIXER] The block could not read the channels: {e}"),
        }
        READING.store(false, Ordering::Release);
        super::request_repaint();
    });
}

fn touched() {
    *lock(&LAST_TOUCH) = Some(Instant::now());
}

fn name(ui: &mut Ui, channel: &Channel) {
    ui.label(RichText::new(channel.label.to_uppercase()).font(crate::holo::font(Face::Label, 9.0)).color(strip_ink()));
}

fn percent(ui: &mut Ui, channel: &Channel) {
    ui.label(RichText::new(format!("{:>3} %", channel.percent)).font(crate::holo::font(Face::Mono, 11.0)).color(strip_muted()));
}

fn fader(ui: &mut Ui, channel: &mut Channel, rt: &Handle, wide: f32) {
    ui.spacing_mut().slider_width = wide;
    let mut level = f32::from(channel.percent);
    if ui.add(crate::holo_ui::Slider::new(&mut level, 0.0..=100.0).show_value(false)).changed() {
        channel.percent = level.round() as u8;
        touched();
        let (target, percent) = (channel.target.clone(), channel.percent);
        rt.spawn(async move { crate::audio_mixer::slide(&target, percent).await });
    }
}

fn mute(ui: &mut Ui, channel: &mut Channel, rt: &Handle) {
    if crate::holo_ui::key_on(ui, if channel.muted { "MUTED" } else { "MUTE" }, channel.muted).clicked() {
        channel.muted = !channel.muted;
        touched();
        let args = if channel.is_master() {
            json!({ "action": if channel.muted { "mute_master" } else { "unmute_master" } })
        } else {
            json!({ "action": if channel.muted { "mute_app" } else { "unmute_app" }, "app": channel.target })
        };
        rt.spawn(async move {
            if let Err(e) = crate::audio_mixer::tool(&args).await {
                warn!("[MIXER] The mute key failed: {e}");
            }
        });
    }
}

fn body(ui: &mut Ui, rt: &Handle) {
    refresh(rt);
    ui.ctx().request_repaint_after(READ_EVERY);
    let mut channels = lock(&CHANNELS);
    if channels.is_empty() {
        ui.label(RichText::new("READING THE MIXER").font(crate::holo::font(Face::Label, 9.0)).color(strip_muted()));
        return;
    }
    // (A block the dock made narrower scrolls sideways instead of squeezing its faders.)
    crate::holo_block::faded(ui, egui::ScrollArea::both().auto_shrink([false; 2]), |ui| rows(ui, &mut channels, rt));
}

/// On the TV, where nobody moves a fader: each across the whole screen, as high as their number allows.
fn levels(ui: &mut Ui, channels: &[Channel]) {
    let t = crate::holo::theme();
    let high = (ui.available_height() / channels.len() as f32 - ui.spacing().item_spacing.y).clamp(38.0, 72.0);
    for channel in channels {
        let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), high), egui::Sense::hover());
        let (p, mid) = (ui.painter(), r.center().y);
        let name = crate::holo::galley_within(p, Face::Label, &channel.label, 14.0, t.ink(), r.width() * 0.30);
        p.galley(egui::pos2(r.left(), mid - name.size().y / 2.0), name, t.ink());
        let bar = egui::Rect::from_min_max(egui::pos2(r.left() + r.width() * 0.33, mid - high * 0.17), egui::pos2(r.right() - 110.0, mid + high * 0.17));
        let (level, colour) = if channel.muted { ("MUTED".to_string(), t.muted()) } else { (format!("{} %", channel.percent), t.accent()) };
        crate::holo_kit::cells(p, bar, f32::from(channel.percent) / 100.0, 60, colour, 1.0);
        crate::holo::text(p, r.right_center(), egui::Align2::RIGHT_CENTER, Face::Figure, &level, 22.0, if channel.muted { t.muted() } else { t.ink() });
    }
}

/// The channels, each a name, a fader, a level and a mute key. (On the phone the fader has a line of its own.)
fn rows(ui: &mut Ui, channels: &mut [Channel], rt: &Handle) {
    if super::far::tv() {
        return levels(ui, channels);
    }
    if super::far::phone() {
        let one = |ui: &mut Ui, channel: &mut Channel| {
            // (As high as its key, so that the name stands level with it.)
            let row = egui::vec2(ui.available_width(), crate::holo_ui::key_h());
            ui.allocate_ui_with_layout(row, egui::Layout::left_to_right(egui::Align::Center), |ui| {
                name(ui, channel);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    mute(ui, channel, rt);
                    percent(ui, channel);
                });
            });
            fader(ui, channel, rt, ui.available_width() - 12.0);
            ui.add_space(14.0);
        };
        if super::far::narrow() {
            channels.iter_mut().for_each(|channel| one(ui, channel));
        } else {
            // (An iPad has room for two beside each other.)
            let beside = std::mem::replace(&mut ui.spacing_mut().item_spacing.x, 32.0);
            ui.columns(2, |sides| {
                sides.iter_mut().for_each(|side| side.spacing_mut().item_spacing.x = beside);
                channels.iter_mut().enumerate().for_each(|(n, channel)| one(&mut sides[n % 2], channel));
            });
        }
        return;
    }
    egui::Grid::new("mixer_channels").num_columns(4).spacing([12.0, 8.0]).show(ui, |ui| {
        for channel in channels.iter_mut() {
            name(ui, channel);
            fader(ui, channel, rt, FADER_WIDTH);
            percent(ui, channel);
            mute(ui, channel, rt);
            ui.end_row();
        }
    });
}

/// Registers the mixer while it is open (a window of its own; a block on the board in a session without windows).
pub(super) fn show(ctx: &egui::Context, rt: &Handle) {
    // (Closed while it was its own window: it plays its exit first.)
    if !super::detached_keep(ctx, ID, ViewportId::from_hash_of("jai_audio_mixer"), OPEN.load(Ordering::Acquire)) {
        crate::hud_dock::forget(ID);
        return;
    }
    if !crate::hud_dock::adopt(ID) {
        let action = super::hud_block_window(ctx, ID, TITLE, [560.0, 320.0], |ui| body(ui, rt));
        if action.close {
            OPEN.store(false, Ordering::Release);
        }
        return;
    }
    let builder = ViewportBuilder::default().with_title("Mixer — J.A.I.").with_app_id("jai").with_inner_size([580.0, 340.0]).with_min_inner_size([480.0, 200.0]).with_decorations(false);
    let builder = super::for_test_session(builder);
    let rt = rt.clone();
    ctx.show_viewport_deferred(ViewportId::from_hash_of("jai_audio_mixer"), builder, move |ctx, class| {
        crate::crash_guard::guard("mixer", || {
            if ctx.input(|i| i.viewport().close_requested()) || (!OPEN.load(Ordering::Acquire) && !super::detached_leaving(ctx)) {
                OPEN.store(false, Ordering::Release);
                ctx.send_viewport_cmd(ViewportCommand::Visible(false));
                ctx.request_repaint_of(ViewportId::ROOT);
                return;
            }
            if class == ViewportClass::Embedded {
                egui::Window::new("Mixer").show(ctx, |ui| body(ui, &rt));
            } else {
                egui::CentralPanel::default().frame(Frame::none().fill(super::block_slate()).inner_margin(Margin::same(14.0))).show(ctx, |ui| {
                    if super::detached_title_bar(ui, ctx, ID, TITLE) {
                        OPEN.store(false, Ordering::Release);
                    }
                    body(ui, &rt);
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

    fn channel(target: &str, label: &str, percent: u8, muted: bool) -> Channel {
        Channel { target: target.to_string(), label: label.to_string(), percent, muted }
    }

    #[test]
    fn every_channel_is_shown_whole() {
        let runtime = tokio::runtime::Builder::new_current_thread().build().expect("a runtime");
        let mut channels = vec![
            channel("master", "Master", 100, false),
            channel("discord", "Discord", 5, true),
            channel("applicationframehost", "Application Frame Host", 40, false),
        ];
        let _look = crate::holo_theme::look_for_pictures();
        let mut stage = Stage::new(egui::vec2(760.0, 420.0));
        let frame = stage.frames(4, &mut |ctx| {
            egui::Window::new("mixer").title_bar(false).fixed_pos(egui::pos2(20.0, 20.0)).fixed_size(egui::vec2(640.0, 320.0)).show(ctx, |ui| rows(ui, &mut channels, runtime.handle()));
        });
        stage.raster(&frame).save("panel_mixer");
        assert_eq!(visual::clipped_text(&frame), Vec::<String>::new());
        assert_eq!(visual::text_over_text(&frame), Vec::<String>::new());
        for shown in ["MASTER", "DISCORD", "100 %", "5 %", "MUTED", "MUTE"] {
            assert!(!frame.find_text(shown).is_empty(), "{shown} is not on the block");
        }
        assert_eq!(visual::on_an_ipad("mixer", &mut |ui| rows(ui, &mut channels, runtime.handle())), Vec::<String>::new());
    }
}
