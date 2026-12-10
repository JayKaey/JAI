//! `WORKSHOP // <task>`: his workshop at work (`workshop`). The task and its folder, where the
//! engine computes and how fast, the plan, every step (folding open to its output or change), what
//! the model writes and thinks now, the question that waits for Sir with its YES / YES TO ALL / NO,
//! and a line to add to the job. STOP, PAUSE (the card is free at once), UNDO JOB.

use super::{strip_ink, strip_muted};
use crate::holo::{self, Face};
use crate::holo_block::Lamp;
use crate::holo_ui;
use crate::workshop::{self, Answer, View};
use eframe::egui::{self, Frame, Margin, RichText, Ui, ViewportBuilder, ViewportClass, ViewportCommand, ViewportId};
use std::sync::Arc;
use std::time::Duration;

const ID: &str = "workshop";

fn heading(v: &View) -> String {
    format!("Workshop // {}", crate::crash_guard::clip(&v.task, 48))
}

fn lamp(v: &View) -> Lamp {
    match v.status.as_str() {
        "WORKING" | "STARTING" => Lamp::Busy,
        "DONE" => Lamp::Good,
        "FAILED" => Lamp::Fault,
        s if s.starts_with("PAUSED") || s.starts_with("WAITING") => Lamp::Warn,
        _ => Lamp::Rest,
    }
}

/// A change or an output, line by line: added lines in the accent, taken-out ones quieter.
fn lines(ui: &mut Ui, text: &str, max: usize) {
    let t = holo::theme();
    for line in text.lines().take(max) {
        let colour = if line.starts_with('+') {
            t.accent()
        } else if line.starts_with('-') {
            t.muted()
        } else {
            strip_ink()
        };
        ui.label(RichText::new(line).font(holo::font(Face::Mono, 11.5)).color(colour));
    }
}

/// The last `max` characters of `text`, from a whole word.
fn tail(text: &str, max: usize) -> &str {
    let count = text.chars().count();
    if count <= max {
        return text;
    }
    let from = text.char_indices().nth(count - max).map_or(0, |(i, _)| i);
    text[from..].split_once(' ').map_or(&text[from..], |(_, rest)| rest)
}

fn body(ui: &mut Ui) {
    let v = workshop::view(View::clone);
    crate::holo_block::set_lamp(ID, lamp(&v));
    let t = holo::theme();
    ui.label(RichText::new(&v.task).font(holo::font(Face::Body, 14.0)).color(strip_ink()));
    if !v.folder.is_empty() {
        ui.label(RichText::new(&v.folder).font(holo::font(Face::Mono, 11.0)).color(strip_muted()));
    }
    ui.horizontal(|ui| {
        ui.label(RichText::new(if v.readings.is_empty() { v.status.clone() } else { format!("{} · {}", v.status, v.readings) }).font(holo::font(Face::Label, 9.0)).color(if v.status.starts_with("PAUSED") || v.status.starts_with("WAITING") { t.accent() } else { strip_ink() }));
        if v.context > 0.0 {
            holo_ui::bar(ui, v.context.clamp(0.0, 1.0), 60.0).on_hover_text(format!("{:.0} % of the context in use", v.context * 100.0));
        }
    });
    ui.add_space(4.0);
    // (The question that waits stands first: nothing goes on without it.)
    if let Some(question) = &v.question {
        holo_ui::head(ui, "SIR?");
        ui.label(RichText::new(question).font(holo::font(Face::Strong, 14.0)).color(t.accent()));
        for asked in &v.asked {
            lines(ui, asked, 14);
        }
        ui.horizontal(|ui| {
            if holo_ui::key_on(ui, "YES", true).clicked() {
                workshop::reply(Answer::Yes);
            }
            if holo_ui::key(ui, "YES TO ALL").on_hover_text("No more questions for this job, except for what cannot be undone").clicked() {
                workshop::reply(Answer::YesToAll);
            }
            if holo_ui::key_alert(ui, "NO").clicked() {
                workshop::reply(Answer::No(String::new()));
            }
        });
        ui.add_space(6.0);
    }
    if !v.todos.is_empty() {
        holo_ui::head(ui, "PLAN");
        for (step, status) in &v.todos {
            let mark = match status.as_str() {
                "completed" => "DONE",
                "in_progress" => "NOW",
                _ => "TO DO",
            };
            holo_ui::item(ui, format!("{mark} · {step}"), status == "in_progress");
        }
    }
    let footer = crate::holo_kit::KEY_H * 2.0 + 30.0;
    let area = egui::ScrollArea::vertical().max_height((ui.available_height() - footer).max(80.0)).auto_shrink([false, false]).stick_to_bottom(true);
    crate::holo_block::faded(ui, area, |ui| {
        if v.steps.is_empty() && v.live.is_empty() && v.thinking.is_empty() && v.report.is_empty() {
            let r = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(ui.available_width(), 80.0));
            crate::holo_block::empty(ui, r, if v.running { "Getting the engine ready." } else { "No job yet. Tell me what to make." });
            ui.allocate_rect(r, egui::Sense::hover());
        }
        for (i, step) in v.steps.iter().enumerate() {
            let head = format!("{:02} · {} {} · {}{}", i + 1, step.kind, crate::crash_guard::clip(&step.target, 60), if step.ms >= 1000 { format!("{:.1} S", step.ms as f32 / 1000.0) } else { format!("{} MS", step.ms) }, if step.ok { "" } else { " · FAILED" });
            holo_ui::fold(ui, ("workshop_step", i), &head, false, |ui| lines(ui, &step.output, 80));
        }
        if !v.thinking.is_empty() && v.running {
            ui.label(RichText::new(tail(&v.thinking, 400)).font(holo::font(Face::Body, 12.0)).color(strip_muted()));
        }
        if !v.live.is_empty() {
            ui.label(RichText::new(tail(&v.live, 900)).font(holo::font(Face::Body, 13.0)).color(strip_ink()));
        }
        if !v.report.is_empty() && !v.running {
            holo_ui::head(ui, "REPORT");
            ui.label(RichText::new(&v.report).font(holo::font(Face::Body, 13.5)).color(strip_ink()));
            if !v.files.is_empty() {
                holo_ui::head(ui, "FILES");
                for file in &v.files {
                    ui.label(RichText::new(file).font(holo::font(Face::Mono, 12.0)).color(strip_ink()));
                }
            }
        }
    });
    if v.running {
        ui.ctx().request_repaint_after(Duration::from_millis(200));
    }
    ui.add_space(6.0);
    // What Sir adds: for the job at work, or the last one goes on with it.
    let id = ui.make_persistent_id("workshop_line");
    let mut line: String = ui.data(|d| d.get_temp(id).unwrap_or_default());
    let sent = ui
        .horizontal(|ui| {
            let typed = holo_ui::slot(ui, egui::TextEdit::singleline(&mut line).hint_text(if v.running { "Add to the job…" } else { "Tell me what to make…" }).desired_width(ui.available_width() - 80.0));
            let enter = typed.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            holo_ui::key(ui, "SEND").clicked() || enter
        })
        .inner;
    if sent && !line.trim().is_empty() {
        workshop::send(&line);
        line.clear();
    }
    ui.data_mut(|d| d.insert_temp(id, line));
    ui.horizontal(|ui| {
        if v.running {
            if holo_ui::key_alert(ui, "STOP").clicked() {
                workshop::stop();
            }
            if v.status.starts_with("PAUSED") {
                if holo_ui::key(ui, "GO ON").clicked() {
                    workshop::go_on();
                }
            } else if holo_ui::key(ui, "PAUSE").on_hover_text("The graphics card is free at once").clicked() {
                workshop::pause();
            }
        } else {
            if !v.files.is_empty() && holo_ui::key(ui, "TO MY DESKTOP").on_hover_text("Copies the files this job wrote to your desktop").clicked() {
                workshop::give_from_window();
            }
            if !v.steps.is_empty() && holo_ui::key(ui, "UNDO JOB").on_hover_text("Puts back every file this job changed").clicked() {
                workshop::undo_from_window();
            }
        }
    });
}

/// The window while the workshop is open (a block on the board in a session without windows).
pub(super) fn show(ctx: &egui::Context) {
    let viewport = ViewportId::from_hash_of("jai_workshop");
    if !super::detached_keep(ctx, viewport, workshop::is_open()) {
        crate::hud_dock::forget(ID);
        return;
    }
    let title = workshop::view(heading);
    if !crate::hud_dock::adopt(ID) {
        if super::hud_block_window(ctx, ID, &title, [640.0, 700.0], body).close {
            workshop::close();
        }
        return;
    }
    let mut builder = ViewportBuilder::default().with_title("Workshop — J.A.I.").with_app_id("jai").with_inner_size([660.0, 740.0]).with_min_inner_size([480.0, 420.0]).with_decorations(false);
    if let Some(icon) = super::window_icon() {
        builder = builder.with_icon(Arc::new(icon));
    }
    let builder = super::for_test_session(builder);
    ctx.show_viewport_deferred(viewport, builder, move |ctx, class| {
        crate::crash_guard::guard("workshop", || {
            if ctx.input(|i| i.viewport().close_requested()) || (!workshop::is_open() && !super::detached_leaving(ctx)) {
                workshop::close();
                ctx.send_viewport_cmd(ViewportCommand::Visible(false));
                ctx.request_repaint_of(ViewportId::ROOT);
                return;
            }
            if class == ViewportClass::Embedded {
                egui::Window::new("Workshop").show(ctx, body);
            } else {
                let title = workshop::view(heading);
                egui::CentralPanel::default().frame(Frame::none().fill(super::block_slate()).inner_margin(Margin::same(14.0))).show(ctx, |ui| {
                    if super::detached_title_bar(ui, ctx, ID, &title) {
                        workshop::close();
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
    use crate::workshop::StepView;

    /// A job asking Sir about a change: the question with its keys and the change, the plan,
    /// the steps; every line whole and no text over text.
    #[test]
    fn the_workshop_window_shows_the_job_and_its_question() {
        let _look = crate::holo_theme::look_for_pictures();
        let _view = workshop::VIEW_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        workshop::set_view(|v| {
            *v = View {
                task: "Code me a pomodoro timer app in Rust".into(),
                folder: (if cfg!(windows) { r"C:\Users\Max\Code\pomodoro" } else { "/home/max/Code/pomodoro" }).into(),
                status: "WAITING FOR YOU".into(),
                readings: "CARD · READ 640 T/S · WRITE 31 T/S".into(),
                context: 0.18,
                todos: [("Make the project", "completed"), ("Write the timer", "in_progress"), ("Run the tests", "pending")].map(|(a, b)| (a.to_string(), b.to_string())).to_vec(),
                steps: vec![
                    StepView { kind: "RUN", target: "cargo new pomodoro".into(), ok: true, ms: 840, output: "Created binary (application) `pomodoro` package".into() },
                    StepView { kind: "READ", target: "src/main.rs".into(), ok: true, ms: 3, output: "fn main() {}".into() },
                ],
                question: Some("May I edit src/main.rs and run cargo test, Sir?".into()),
                asked: vec!["src/main.rs\n-    println!(\"Hello, world!\");\n+    let minutes = 25;\n+    timer::run(minutes);".into()],
                thinking: "The timer counts down once a second and rings at zero.".into(),
                live: "Next I'll write the timer loop.".into(),
                running: true,
                ..View::default()
            }
        });
        let mut stage = Stage::new(egui::vec2(680.0, 760.0));
        let frame = stage.frames(4, &mut |ctx| {
            egui::Window::new("workshop window").title_bar(false).fixed_pos(egui::pos2(20.0, 20.0)).fixed_size(egui::vec2(620.0, 700.0)).show(ctx, body);
        });
        stage.raster(&frame).save("panel_workshop");
        workshop::set_view(|v| *v = View::default());
        assert_eq!(visual::clipped_text(&frame), Vec::<String>::new());
        assert_eq!(visual::text_over_text(&frame), Vec::<String>::new());
        for text in ["SIR?", "YES TO ALL", "PLAN", "STOP", "PAUSE", "timer::run(minutes);", "/S"] {
            assert!(!frame.find_text(text).is_empty(), "{text} is not in the workshop window");
        }
    }

    /// The tail of a long text starts at a whole word.
    #[test]
    fn the_live_text_is_cut_at_a_word() {
        assert_eq!(tail("short", 10), "short");
        assert_eq!(tail("one two three four", 9), "four");
        assert_eq!(tail("äöü äöü", 4), "äöü");
    }
}
