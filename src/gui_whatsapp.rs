//! The WhatsApp window ("open the WhatsApp settings"): the link to his account (the code his
//! phone scans, logging out), how messages are sent, what happens when someone writes, and his
//! own names for people. All of it can be said as well ("link WhatsApp", "whenever Mom messages
//! me, read it out", "Tim is saved as Mustermann Mobile").
//! `whatsapp_link` holds the link, `whatsapp_client` the messages and the people, `kit_notes`
//! the rules; more than one thing on a message is a protocol (the PROTOCOLS key).

use super::protocols_view::{row, text};
use super::{strip_ink, strip_muted};
use crate::config::WhatsAppSettings;
use crate::holo::{self, Face};
use crate::holo_block::Lamp;
use crate::holo_ui;
use crate::kit_notes::{self, When};
use crate::whatsapp_link::State;
use eframe::egui::{self, Frame, Label, Margin, RichText, Ui, ViewportBuilder, ViewportClass, ViewportCommand, ViewportId};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

/// The window's id among his views.
const ID: &str = "whatsapp";
const TITLE: &str = "WhatsApp // link, messages, names";
static OPEN: AtomicBool = AtomicBool::new(false);

/// What he is told before he links (the client is not WhatsApp's own).
const RISK: &str = "I link to your account the way WhatsApp Web does, as one of its linked devices. I am no client of WhatsApp's own: its terms do not allow that, and an account can be suspended for it. Nothing is linked until your phone scans the code.";

/// What is typed into the window, and what its last key came to (and whether that is a fault).
#[derive(Default)]
struct Typed {
    who: String,
    always: bool,
    says: String,
    saved: String,
    said: (String, bool),
}

static TYPED: LazyLock<Mutex<Typed>> = LazyLock::new(Mutex::default);

fn typed() -> MutexGuard<'static, Typed> {
    TYPED.lock().unwrap_or_else(|e| e.into_inner())
}

/// What the window works on: the app's own in a session, stand-ins in a test.
struct Desk<'a> {
    state: State,
    settings: WhatsAppSettings,
    set: &'a dyn Fn(WhatsAppSettings),
    /// An order for the `whatsapp_link` tool.
    act: &'a dyn Fn(Value),
    /// His names for people: what he says, how they are saved.
    names: Vec<(String, String)>,
    /// The protocols that start on a message: their name and that start.
    waiting: Vec<(String, String)>,
    /// Opens the protocol window.
    protocols: &'a dyn Fn(),
}

pub(super) fn open() {
    OPEN.store(true, Ordering::Release);
}

pub(super) fn close() {
    OPEN.store(false, Ordering::Release);
}

pub(super) fn is_open() -> bool {
    OPEN.load(Ordering::Acquire)
}

fn wrapped(ui: &mut Ui, words: &str, colour: egui::Color32) {
    ui.add(Label::new(RichText::new(words).font(holo::font(Face::Body, 12.5)).color(colour)).wrap());
}

fn link(ui: &mut Ui, desk: &Desk) {
    let t = holo::theme();
    holo_ui::head(ui, "01  LINK");
    let (lamp, word) = match &desk.state {
        State::Linked => (Lamp::Good, "LINKED"),
        State::Code(_) => (Lamp::Busy, "SCAN THIS CODE"),
        State::Connecting => (Lamp::Busy, "CONNECTING"),
        State::Failed(_) => (Lamp::Fault, "NOT LINKED"),
        State::Off => (Lamp::Rest, "NOT LINKED"),
    };
    crate::holo_block::set_lamp(ID, lamp);
    text(ui, word, Face::Label, 9.0, if lamp == Lamp::Rest { strip_muted() } else { crate::holo_block::lamp_colour(lamp) });
    match &desk.state {
        State::Linked => {
            wrapped(ui, "I read and send your messages myself, as a linked device of your account. Your phone lists me under Linked devices.", strip_muted());
            if holo_ui::key_alert(ui, "LOG OUT").clicked() {
                (desk.act)(json!({"action": "logout"}));
            }
        }
        State::Code(code) => {
            ui.horizontal_top(|ui| {
                super::pairing_view::paint_qr(ui, code, 232.0);
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    wrapped(ui, "On your phone: WhatsApp, then Linked devices, then Link a device. The code renews itself for a while.", strip_ink());
                    ui.add_space(4.0);
                    wrapped(ui, RISK, t.faint());
                    ui.add_space(4.0);
                    if holo_ui::key(ui, "CANCEL").clicked() {
                        (desk.act)(json!({"action": "logout"}));
                    }
                });
            });
        }
        State::Connecting => {
            if holo_ui::key(ui, "CANCEL").clicked() {
                (desk.act)(json!({"action": "logout"}));
            }
        }
        State::Off | State::Failed(_) => {
            if let State::Failed(why) = &desk.state {
                wrapped(ui, &format!("It did not hold: {why}."), t.alert());
            }
            wrapped(ui, RISK, strip_muted());
            if holo_ui::key(ui, "LOG IN").clicked() {
                (desk.act)(json!({"action": "login"}));
            }
        }
    }
}

fn messages(ui: &mut Ui, desk: &Desk) {
    holo_ui::head(ui, "02  MESSAGES");
    let mut s = desk.settings.clone();
    holo_ui::toggle(ui, &mut s.ask_before_sending, "I show you a message and wait for your yes before I send it");
    holo_ui::toggle(ui, &mut s.groups, "Group chats count too");
    if s != desk.settings {
        (desk.set)(s);
    }
}

fn when_someone_writes(ui: &mut Ui, desk: &Desk, typed: &mut Typed) {
    let t = holo::theme();
    holo_ui::head(ui, "03  WHEN SOMEONE WRITES");
    let rules: Vec<(String, When, String)> = kit_notes::rules().into_iter().filter(|(_, when, _)| matches!(when, When::Writes(_))).collect();
    for (key, when, then) in &rules {
        if row(ui, "RULE", &format!("{}: {then}", kit_notes::capitalised(when.words().trim_start_matches("whenever ")))) {
            kit_notes::drop_rule(key);
        }
    }
    for (name, start) in &desk.waiting {
        ui.horizontal(|ui| {
            ui.add_sized([70.0, 22.0], Label::new(RichText::new("PROTOCOL").font(holo::font(Face::Label, 8.0)).color(t.accent())));
            text(ui, format!("{start}: the {}", crate::protocols::display_name(name)), Face::Body, 13.0, strip_ink());
        });
    }
    if rules.is_empty() && desk.waiting.is_empty() {
        text(ui, "Nothing yet: a new message only shows on the board.", Face::Body, 12.0, t.faint());
    }
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        holo_ui::slot(ui, egui::TextEdit::singleline(&mut typed.who).hint_text("Mom  (empty: anyone)").desired_width(170.0));
        for (key, order) in [("TELL ME", "tell me"), ("READ IT OUT", "read it out")] {
            if holo_ui::key(ui, key).clicked() {
                let who = crate::ear::words(&typed.who).join(" ");
                let then = if typed.always { format!("always {order}") } else { order.to_string() };
                typed.said = match kit_notes::rule(&json!({"action": "add", "when": {"kind": "writes", "who": who}, "then": then})) {
                    Ok(_) => (String::new(), false),
                    Err(e) => (e, true),
                };
                typed.who.clear();
            }
        }
    });
    holo_ui::toggle(ui, &mut typed.always, "Even while I am not listening or silent");
    ui.horizontal(|ui| {
        if holo_ui::key(ui, "PROTOCOLS").clicked() {
            (desk.protocols)();
        }
        text(ui, "more than one thing on a message, or other starts", Face::Body, 11.5, t.faint());
    });
}

fn names(ui: &mut Ui, desk: &Desk, typed: &mut Typed) {
    let t = holo::theme();
    holo_ui::head(ui, "04  YOUR NAMES FOR PEOPLE");
    for (says, saved) in &desk.names {
        if row(ui, "YOU SAY", &format!("{says}: saved as {saved}")) {
            (desk.act)(json!({"action": "forget_name", "says": says}));
        }
    }
    ui.horizontal(|ui| {
        holo_ui::slot(ui, egui::TextEdit::singleline(&mut typed.says).hint_text("Tim").desired_width(110.0));
        text(ui, "IS SAVED AS", Face::Label, 8.0, strip_muted());
        holo_ui::slot(ui, egui::TextEdit::singleline(&mut typed.saved).hint_text("Mustermann Mobile").desired_width(150.0));
        if holo_ui::key(ui, "ADD").clicked() && !typed.says.trim().is_empty() && !typed.saved.trim().is_empty() {
            (desk.act)(json!({"action": "name", "says": typed.says.trim(), "saved": typed.saved.trim()}));
            typed.says.clear();
            typed.saved.clear();
        }
    });
    wrapped(ui, "Or say it: \"Tim is saved as Mustermann Mobile\". Whoever your phone has saved I find by that name anyway.", t.faint());
}

fn body(ui: &mut Ui, desk: &Desk) {
    let mut typed = typed();
    crate::holo_block::faded(ui, egui::ScrollArea::vertical().id_salt("whatsapp_window").auto_shrink([false; 2]), |ui| {
        link(ui, desk);
        ui.add_space(8.0);
        messages(ui, desk);
        ui.add_space(8.0);
        when_someone_writes(ui, desk, &mut typed);
        ui.add_space(8.0);
        names(ui, desk, &mut typed);
        if !typed.said.0.is_empty() {
            ui.add_space(4.0);
            wrapped(ui, &typed.said.0, if typed.said.1 { holo::theme().alert() } else { strip_ink() });
        }
    });
}

/// The WhatsApp window while it is open (a window of its own; a block on the board in a session
/// without windows).
pub(super) fn show(ctx: &egui::Context, app: &crate::app::Jai, rt: &tokio::runtime::Handle) {
    let viewport = ViewportId::from_hash_of("jai_whatsapp");
    if !super::detached_keep(ctx, viewport, is_open()) {
        crate::hud_dock::forget(ID);
        return;
    }
    let (tools, rt, config) = (app.tools().clone(), rt.clone(), app.config().clone());
    let act = {
        let tools = tools.clone();
        move |order: Value| {
            let tools = tools.clone();
            rt.spawn(async move {
                let done = tools.execute("whatsapp_link", &order).await;
                let line = done.output.lines().find_map(|l| l.strip_prefix("Spoken: ")).or(done.output.lines().next()).unwrap_or("").to_string();
                typed().said = (line, !done.success);
            });
        }
    };
    let set = {
        let config = config.clone();
        move |s: WhatsAppSettings| config.update(|c| c.whatsapp = s.clone())
    };
    let desk = move |body: &mut dyn FnMut(&Desk)| {
        body(&Desk {
            state: crate::whatsapp_link::state(),
            settings: config.read(|c| c.whatsapp.clone()),
            set: &set,
            act: &act,
            names: tools.stark.whatsapp.names().into_iter().map(|(says, saved)| (kit_notes::capitalised(&says), saved)).collect(),
            waiting: tools.protocols.list().into_iter().filter_map(|p| p.when.iter().find(|line| matches!(kit_notes::when_of(line), Some(When::Writes(_)))).cloned().map(|line| (p.name, line))).collect(),
            protocols: &|| super::show_protocols(None),
        })
    };
    if !crate::hud_dock::adopt(ID) {
        let mut shut = false;
        desk(&mut |desk| shut = super::hud_block_window(ctx, ID, TITLE, [520.0, 640.0], |ui| body(ui, desk)).close);
        if shut {
            close();
        }
        return;
    }
    let mut builder = ViewportBuilder::default().with_title("WhatsApp — J.A.I.").with_app_id("jai").with_inner_size([560.0, 720.0]).with_min_inner_size([480.0, 480.0]).with_decorations(false);
    if let Some(icon) = super::window_icon() {
        builder = builder.with_icon(Arc::new(icon));
    }
    let builder = super::for_test_session(builder);
    ctx.show_viewport_deferred(viewport, builder, move |ctx, class| {
        crate::crash_guard::guard("whatsapp", || {
            if ctx.input(|i| i.viewport().close_requested()) || (!is_open() && !super::detached_leaving(ctx)) {
                close();
                ctx.send_viewport_cmd(ViewportCommand::Visible(false));
                ctx.request_repaint_of(ViewportId::ROOT);
                return;
            }
            // (The link's state and its code change by themselves.)
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
            desk(&mut |desk| {
                if class == ViewportClass::Embedded {
                    egui::Window::new("WhatsApp").show(ctx, |ui| body(ui, desk));
                } else {
                    egui::CentralPanel::default().frame(Frame::none().fill(super::block_slate()).inner_margin(Margin::same(14.0))).show(ctx, |ui| {
                        if super::detached_title_bar(ui, ctx, ID, TITLE) {
                            close();
                        }
                        body(ui, desk);
                    });
                    super::paint_window_border(ctx);
                }
            });
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::visual_ui_verifier::{self as visual, Stage};

    /// The window in its three states: not linked (what he is told first), the code to scan, and
    /// linked with a rule, a protocol and a name of his.
    #[test]
    fn the_whatsapp_window_shows_the_link_his_rules_and_his_names() {
        let _look = crate::holo_theme::look_for_pictures();
        let _kit = crate::kit::test_lock();
        kit_notes::rule(&json!({"action": "add", "when": {"kind": "writes", "who": "mom"}, "then": "always read it out"})).unwrap();
        let acted = Mutex::new(Vec::new());
        let mut stage = Stage::new(egui::vec2(600.0, 760.0));
        let mut draw = |state: State, name: &str| {
            let desk = Desk {
                state,
                settings: WhatsAppSettings::default(),
                set: &|_| {},
                act: &|order| acted.lock().unwrap().push(order),
                names: vec![("Tim".into(), "Mustermann Mobile".into())],
                waiting: vec![("door watch".into(), "Max messages me".into())],
                protocols: &|| {},
            };
            let frame = stage.frames(4, &mut |ctx| {
                egui::Window::new("whatsapp").title_bar(false).fixed_pos(egui::pos2(20.0, 20.0)).fixed_size(egui::vec2(560.0, 720.0)).show(ctx, |ui| body(ui, &desk));
            });
            stage.raster(&frame).save(name);
            assert_eq!(visual::clipped_text(&frame), Vec::<String>::new(), "{name}");
            assert_eq!(visual::text_over_text(&frame), Vec::<String>::new(), "{name}");
            frame
        };
        let frame = draw(State::Off, "panel_whatsapp");
        for words in ["LINK", "NOT LINKED", "LOG IN", "can be suspended", "MESSAGES", "wait for your yes", "Group chats", "WHEN SOMEONE WRITES", "Mom messages me: always read it out", "Max messages me: the Door Watch Protocol", "TELL ME", "READ IT OUT", "PROTOCOLS", "YOUR NAMES FOR PEOPLE", "Tim: saved as Mustermann Mobile", "IS SAVED AS"] {
            assert!(!frame.find_text(words).is_empty(), "{words} is not in the WhatsApp window");
        }
        let frame = draw(State::Code("2@abc,def,ghi,jkl".into()), "panel_whatsapp_code");
        for words in ["SCAN THIS CODE", "Linked devices", "CANCEL"] {
            assert!(!frame.find_text(words).is_empty(), "{words} is not beside the code");
        }
        let frame = draw(State::Linked, "panel_whatsapp_linked");
        for words in ["LINKED", "LOG OUT"] {
            assert!(!frame.find_text(words).is_empty(), "{words} is not on the linked window");
        }
        let frame = draw(State::Failed("the phone has unlinked me".into()), "panel_whatsapp_failed");
        assert!(!frame.find_text("It did not hold: the phone has unlinked me.").is_empty());
        assert!(kit_notes::rule(&json!({"action": "remove", "all": true})).is_ok());
    }
}
