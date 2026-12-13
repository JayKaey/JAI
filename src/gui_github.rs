//! `INSTALL // <project>`: an installation from GitHub at work (`github_install`). Whose project
//! it is, how much of the download or the build is there (the figure and its cells), every step
//! with what came of it, and the lines the programs print. STOP while it runs; OPEN, SHOW FOLDER
//! and REMOVE when it is in; YES and NO while a question of his waits.

use super::{strip_ink, strip_muted};
use crate::github_install::{self as install, State, Step, View};
use crate::holo::{self, Face};
use crate::holo_block::Lamp;
use crate::{holo_kit, holo_ui};
use eframe::egui::{self, pos2, vec2, Align2, Frame, Margin, Rect, RichText, Sense, Ui, ViewportBuilder, ViewportClass, ViewportCommand, ViewportId};
use std::sync::Arc;
use std::time::Duration;

const ID: &str = "github_install";
const SIZE: [f32; 2] = [600.0, 680.0];

fn heading(v: &View) -> String {
    if v.title.is_empty() { "Install".into() } else { format!("Install // {}", crate::crash_guard::clip(&v.title, 40)) }
}

/// Asking while the question stands: an answer or another question of his ends it, time alone does not
/// (Sir may read the project's page first).
fn asking(v: &View) -> bool {
    v.state == State::Asking && crate::ask_first::unanswered(|h| h.tool == install::TOOL && h.args["action"] == "install" && h.args["target"].as_str() == v.project.first().map(String::as_str))
}

fn lamp(v: &View) -> Lamp {
    match v.state {
        State::Working => Lamp::Busy,
        State::Asking if asking(v) => Lamp::Warn,
        State::Done => Lamp::Good,
        State::Failed => Lamp::Fault,
        _ => Lamp::Rest,
    }
}

/// The step at work: how much of it is there as a large figure and as cells, what it is, and
/// what is under way in it. A step that cannot tell how far it is says which one it is.
fn reading(ui: &mut Ui, number: usize, step: &Step) {
    let t = holo::theme();
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 78.0), Sense::hover());
    let p = ui.painter();
    let (figure, unit) = match step.part {
        Some(part) => (format!("{:.0}", (part * 100.0).floor()), "%"),
        None => (format!("{number:02}"), "STEP"),
    };
    let drawn = holo::text(p, pos2(rect.left(), rect.top() + 26.0), Align2::LEFT_CENTER, Face::Figure, &figure, 46.0, t.ink());
    holo::text(p, pos2(drawn.right() + 6.0, rect.top() + 38.0), Align2::LEFT_CENTER, Face::Label, unit, 8.0, t.muted());
    let left = rect.left() + 132.0;
    let wide = (rect.right() - left).max(1.0);
    let title = holo::galley_within(p, Face::Strong, &step.text, 15.0, t.ink(), wide);
    p.galley(pos2(left, rect.top() + 4.0), title, t.ink());
    // ("<file>: 28 MB of 59 MB, 8 MB a second": the numbers first, the file under them.)
    let (file, numbers) = step.detail.split_once(": ").unwrap_or(("", &step.detail));
    for (line, y, face, colour) in [(numbers, 25.0, Face::Body, t.ink()), (file, 43.0, Face::Mono, t.muted())] {
        let line = holo::galley_within(p, face, line, if face == Face::Mono { 11.0 } else { 13.0 }, colour, wide);
        p.galley(pos2(left, rect.top() + y), line, colour);
    }
    let bar = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 14.0), pos2(rect.right(), rect.bottom() - 4.0));
    let count = (bar.width() / 7.0) as usize;
    match step.part {
        Some(part) => holo_kit::cells(p, bar, part, count, t.accent(), 1.0),
        // At work, with no end to measure: one light runs along the empty cells.
        None => {
            holo_kit::cells(p, bar, 0.0, count, t.accent(), 1.0);
            let at = (ui.input(|i| i.time) * 0.45).fract() as f32;
            let light = bar.width() / count.max(1) as f32;
            let x = bar.left() + ((at * count as f32).floor() * light);
            p.rect_filled(Rect::from_min_size(pos2(holo::snap(x, holo::ppp(p)), bar.top()), vec2(light - 2.0, bar.height())), 0.0, t.accent());
        }
    }
}

/// The steps, one to a row, with what came of each.
fn steps(ui: &mut Ui, v: &View) {
    let t = holo::theme();
    for (i, step) in v.steps.iter().enumerate() {
        let now = step.state == State::Working;
        let meta = match step.state {
            State::Working if step.part.is_some() => format!("{:.0} %", (step.part.unwrap_or(0.0) * 100.0).floor()),
            State::Working => "NOW".into(),
            State::Done => "DONE".into(),
            State::Failed => "DID NOT WORK".into(),
            State::Stopped => "STOPPED".into(),
            _ => String::new(),
        };
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
        holo_kit::row(ui.painter(), rect, &format!("{:02}", i + 1), &step.text, &meta, if now { 1.0 } else { 0.0 }, 0.0, 1.0);
        if step.state == State::Failed && !step.detail.is_empty() {
            ui.horizontal(|ui| {
                ui.add_space(36.0);
                ui.add(egui::Label::new(RichText::new(upper(&step.detail)).font(holo::font(Face::Body, 12.5)).color(t.muted())).wrap());
            });
            ui.add_space(4.0);
        }
    }
}

fn upper(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|c| c.to_uppercase().collect::<String>() + chars.as_str()).unwrap_or_default()
}

fn body(ui: &mut Ui) {
    let v = install::view(View::clone);
    crate::holo_block::set_lamp(ID, lamp(&v));
    // (Whatever it shows: a question runs out by itself, and the next installation begins by word.)
    ui.ctx().request_repaint_after(Duration::from_millis(if v.state == State::Working { 100 } else { 500 }));
    let t = holo::theme();
    if v.state == State::Idle {
        let r = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), 110.0));
        crate::holo_block::empty(ui, r, "Nothing to install yet. Say \"install\" and a project's name.");
        ui.allocate_rect(r, Sense::hover());
        return;
    }
    if !v.project.is_empty() {
        ui.label(RichText::new(v.project.join("  ·  ")).font(holo::font(Face::Mono, 12.0)).color(strip_muted()));
    }
    if !v.about.is_empty() {
        ui.label(RichText::new(crate::crash_guard::clip(&v.about, 220)).font(holo::font(Face::Body, 13.5)).color(strip_ink()));
    }
    ui.add_space(8.0);
    match v.state {
        State::Working => {
            if let Some(step) = v.steps.last() {
                reading(ui, v.steps.len(), step);
            }
        }
        _ => {
            let words = if v.state == State::Asking && !asking(&v) { "Nothing was installed." } else { v.outcome.as_str() };
            if asking(&v) {
                holo_ui::head(ui, "SIR?");
            }
            let colour = match v.state {
                State::Failed => t.alert(),
                State::Done | State::Asking => t.accent(),
                _ => strip_ink(),
            };
            ui.label(RichText::new(words).font(holo::font(Face::Strong, 15.0)).color(colour));
            if asking(&v) {
                ui.horizontal(|ui| {
                    if holo_ui::key_on(ui, "YES", true).clicked() {
                        crate::ask_first::renew();
                        super::run_order("yes".into(), false);
                    }
                    if holo_ui::key(ui, "NO").clicked() {
                        crate::ask_first::drop_it();
                    }
                });
            }
        }
    }
    ui.add_space(8.0);
    let footer = holo_kit::KEY_H + 18.0;
    let said = if v.output.is_empty() { 0.0 } else { (ui.available_height() * 0.3).clamp(70.0, 190.0) };
    holo_ui::head(ui, "STEPS");
    let area = egui::ScrollArea::vertical().id_salt("github_steps").max_height((ui.available_height() - footer - said - 24.0).max(60.0)).auto_shrink([false, false]).stick_to_bottom(true);
    crate::holo_block::faded(ui, area, |ui| steps(ui, &v));
    if !v.output.is_empty() {
        holo_ui::head(ui, "OUTPUT");
        let area = egui::ScrollArea::vertical().id_salt("github_output").max_height((said - 22.0).max(40.0)).auto_shrink([false, false]).stick_to_bottom(true);
        crate::holo_block::faded(ui, area, |ui| {
            for line in &v.output {
                ui.add(egui::Label::new(RichText::new(line).font(holo::font(Face::Mono, 11.0)).color(strip_muted())).truncate());
            }
        });
    }
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if v.state == State::Working {
            if holo_ui::key_alert(ui, "STOP").on_hover_text("Ends it and takes away what is there of it").clicked() {
                install::stop();
            }
        }
        if let Some(app) = v.installed.as_ref().filter(|_| v.state == State::Done) {
            if !app.start.is_empty() && holo_ui::key_on(ui, "OPEN", true).clicked() {
                install::start_it(app);
            }
            if let Some(folder) = app.files.first() {
                if holo_ui::key(ui, "SHOW FOLDER").on_hover_text(folder.display().to_string()).clicked() {
                    let _ = crate::platform::open(&folder.display().to_string());
                }
            }
            if holo_ui::key(ui, "REMOVE").on_hover_text("Takes it off this PC again (he asks first)").clicked() {
                super::run_order(format!("uninstall {}", app.title), false);
            }
        }
        if let Some(repo) = v.project.first().filter(|_| v.state != State::Working) {
            if holo_ui::key(ui, "ITS PAGE").on_hover_text(format!("github.com/{repo}")).clicked() {
                let _ = crate::platform::open(&format!("https://github.com/{repo}"));
            }
        }
    });
}

/// The window while the installer is open (a block on the board in a session without windows).
pub(super) fn show(ctx: &egui::Context) {
    let viewport = ViewportId::from_hash_of("jai_github_install");
    if !super::detached_keep(ctx, viewport, install::is_open()) {
        crate::hud_dock::forget(ID);
        return;
    }
    let title = install::view(heading);
    if !crate::hud_dock::adopt(ID) {
        if super::hud_block_window(ctx, ID, &title, SIZE, body).close {
            install::close();
        }
        return;
    }
    let mut builder = ViewportBuilder::default().with_title("Installer — J.A.I.").with_app_id("jai").with_inner_size(SIZE).with_min_inner_size([440.0, 400.0]).with_decorations(false);
    if let Some(icon) = super::window_icon() {
        builder = builder.with_icon(Arc::new(icon));
    }
    let builder = super::for_test_session(builder);
    ctx.show_viewport_deferred(viewport, builder, move |ctx, class| {
        crate::crash_guard::guard("github_install", || {
            if ctx.input(|i| i.viewport().close_requested()) || (!install::is_open() && !super::detached_leaving(ctx)) {
                install::close();
                ctx.send_viewport_cmd(ViewportCommand::Visible(false));
                ctx.request_repaint_of(ViewportId::ROOT);
                return;
            }
            if class == ViewportClass::Embedded {
                egui::Window::new("Installer").show(ctx, body);
            } else {
                let title = install::view(heading);
                egui::CentralPanel::default().frame(Frame::none().fill(super::block_slate()).inner_margin(Margin::same(14.0))).show(ctx, |ui| {
                    if super::detached_title_bar(ui, ctx, ID, &title) {
                        install::close();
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
    use crate::github_install::Installed;
    use crate::visual_ui_verifier::{self as visual, Stage};

    fn step(text: &str, detail: &str, part: Option<f32>, state: State) -> Step {
        Step { text: text.into(), detail: detail.into(), part, state }
    }

    /// The window in its states (a download under way, one that failed, one that is in): every
    /// line whole, no text over text, and the keys that belong to it.
    #[test]
    fn the_installer_window_shows_how_far_it_is_and_how_it_ended() {
        let _look = crate::holo_theme::look_for_pictures();
        let _view = install::VIEW_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let project = || View { title: "LocalSend".into(), project: ["localsend/localsend", "Dart", "103,678 stars"].map(String::from).to_vec(), about: "An open-source cross-platform alternative to AirDrop".into(), ..View::default() };
        let begun = || vec![step("Looking for local send on GitHub", "", None, State::Done), step("Looking whether it is here already", "", None, State::Done), step("Looking at its releases", "", None, State::Done)];
        let file = "LocalSend-1.19.1-linux-x86-64.AppImage: 28.0 MB of 58.9 MB, 10.8 MB a second";
        let lines = || ["squashfs-root/AppRun", "squashfs-root/localsend_app.desktop", "squashfs-root/usr/lib/libapp.so"].map(String::from).into();
        let states = [
            ("loading", View { state: State::Working, steps: begun().into_iter().chain([step("Downloading 58.9 MB from GitHub", file, Some(0.476), State::Working)]).collect(), ..project() }, &["47", "28.0 MB of 58.9 MB, 10.8 MB a second", "STOP"][..]),
            ("building", View { state: State::Working, steps: begun().into_iter().chain([step("Building it with Cargo", "", None, State::Working)]).collect(), output: lines(), ..project() }, &["04", "OUTPUT", "STOP"][..]),
            ("asks", View { state: State::Asking, steps: begun(), outcome: "LocalSend by localsend: An open-source cross-platform alternative to AirDrop (103,678 stars). Shall I install it?".into(), ..project() }, &["YES"][..]),
            ("failed", View { state: State::Failed, steps: begun().into_iter().chain([step("Setting it up", "it needs libwebkit2gtk-4.1.so.0, which this PC does not have", None, State::Failed)]).collect(), outcome: "I cannot install LocalSend, Sir: it needs libwebkit2gtk-4.1.so.0, which this PC does not have.".into(), ..project() }, &["DID NOT WORK", "ITS PAGE"][..]),
            ("done", View { state: State::Done, steps: begun().into_iter().chain([step("Setting it up", "", None, State::Done)]).collect(), output: lines(), outcome: "LocalSend 1.19.1 is installed, Sir. Say \"open LocalSend\" and it starts.".into(), installed: Some(Installed { title: "LocalSend".into(), start: vec!["/home/max/.local/bin/localsend_app".into()], files: vec!["/home/max/.local/opt/localsend".into()], windowed: true, ..Installed::default() }), ..project() }, &["OPEN", "SHOW FOLDER", "REMOVE"][..]),
        ];
        crate::ask_first::hold("install", install::TOOL, &serde_json::json!({"action": "install", "target": project().project[0]}), "Shall I install it, Sir?");
        for (name, view, shown) in states {
            install::set_view(|v| *v = view);
            let mut stage = Stage::new(vec2(640.0, 720.0));
            let frame = stage.frames(4, &mut |ctx| {
                egui::Window::new("installer window").title_bar(false).fixed_pos(pos2(20.0, 20.0)).fixed_size(vec2(SIZE[0] - 28.0, SIZE[1] - 60.0)).show(ctx, body);
            });
            stage.raster(&frame).save(&format!("panel_github_{name}"));
            assert_eq!(visual::clipped_text(&frame), Vec::<String>::new(), "{name}");
            assert_eq!(visual::text_over_text(&frame), Vec::<String>::new(), "{name}");
            for text in shown {
                assert!(!frame.find_text(text).is_empty(), "{text} is not in the window ({name})");
            }
        }
        install::set_view(|v| *v = View::default());
        // Empty, it still looks whether something begins (2026-12-13: it stood still there).
        let ctx = egui::Context::default();
        crate::holo::install_fonts(&ctx);
        let frame = || ctx.run(egui::RawInput { screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(640.0, 720.0))), ..Default::default() }, |ctx| drop(egui::CentralPanel::default().show(ctx, body)));
        let _ = (frame(), frame(), frame());
        assert!(frame().viewport_output.values().any(|v| v.repaint_delay <= Duration::from_millis(500)));
    }
}
