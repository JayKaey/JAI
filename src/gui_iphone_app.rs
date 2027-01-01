//! The part of the window "Mobile satellite" where J.A.I. goes onto an iPhone or iPad as an app of his own (`iphone_app`):
//! the phone on the cable, Sir's Apple ID, the figures Apple sends him, and what is left for him to do on the phone. Child
//! module of `gui`.

use super::widget_view::WidgetHost;
use super::{muted, Palette};
use crate::holo::{font as face, Face};
use crate::holo_ui::{bar, key, key_on, slot};
use crate::iphone_app::{self as app, Phone, Reply, Wants, Work};
use eframe::egui::{self, RichText, TextEdit, Ui};
use std::sync::Mutex;

/// What stands there.
#[derive(Default)]
pub(super) struct Seen {
    /// The phones on the cable: number, name, "iPhone" or "iPad".
    pub cable: Vec<(String, String, String)>,
    /// Those with the app.
    pub phones: Vec<Phone>,
    pub work: Option<Work>,
    pub fault: String,
    /// Whose Apple ID signs them.
    pub account: Option<String>,
}

impl Seen {
    pub(super) fn now(host: &WidgetHost) -> Self {
        Self { cable: app::cable(&host.rt), phones: app::phones(), work: app::work(), fault: app::fault(), account: app::account(host.app.tools().pim.config().vault()) }
    }
}

/// What Sir is typing. (The password is gone from here as soon as it is sent.)
#[derive(Default)]
struct Typed {
    email: String,
    password: String,
    code: String,
}

static TYPED: Mutex<Typed> = Mutex::new(Typed { email: String::new(), password: String::new(), code: String::new() });

pub(super) enum Act {
    PutOn(String),
    Renew(String),
    Say(Reply),
    Done,
    Stop,
    SignOut,
}

impl Act {
    pub(super) fn does(self, host: &WidgetHost) {
        let (vault, config) = (host.app.tools().pim.config().vault().clone(), host.app.config().clone());
        match self {
            Act::PutOn(udid) => {
                let _inside = host.rt.enter();
                app::begin(vault, config, udid);
            }
            Act::Renew(udid) => {
                // (Where Apple wants to know him again, his name stands there already.)
                let mut typed = TYPED.lock().unwrap_or_else(|e| e.into_inner());
                if typed.email.is_empty() {
                    typed.email = app::account(&vault).unwrap_or_default();
                }
                host.rt.spawn(async move { app::renew_now(&vault, &config, &udid, true).await });
            }
            Act::Say(reply) => app::answer(reply),
            Act::Done => app::done(),
            Act::Stop => app::stop(),
            Act::SignOut => app::forget_account(&vault),
        }
    }
}

fn line(ui: &mut Ui, p: &Palette, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).font(face(Face::Body, 12.5)).color(p.text)).wrap());
}

fn steps(ui: &mut Ui, p: &Palette, all: &[String]) {
    for (n, step) in all.iter().enumerate() {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(format!("{}.", n + 1)).font(face(Face::Head, 13.0)).color(p.accent));
            ui.label(RichText::new(step).font(face(Face::Body, 12.5)).color(p.text));
        });
    }
}

/// A field and its name over it; whether Enter was pressed in it.
fn field(ui: &mut Ui, p: &Palette, name: &str, text: &mut String, hidden: bool) -> bool {
    ui.label(RichText::new(name).font(face(Face::Label, 8.5)).color(p.muted));
    let wide = ui.available_width().min(320.0);
    let left = slot(ui, TextEdit::singleline(text).password(hidden).desired_width(wide));
    ui.add_space(4.0);
    left.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
}

pub(super) fn part(ui: &mut Ui, p: &Palette, seen: &Seen) -> Option<Act> {
    let mut act = None;
    let Some(work) = &seen.work else {
        if !seen.fault.is_empty() {
            ui.add(egui::Label::new(RichText::new(&seen.fault).font(face(Face::Body, 12.5)).color(p.warn)).wrap());
            ui.add_space(4.0);
        }
        for phone in &seen.phones {
            let day = chrono::DateTime::from_timestamp(phone.until, 0).unwrap_or_default().with_timezone(&chrono::Local);
            let over = phone.until < chrono::Utc::now().timestamp();
            line(ui, p, &format!("{}: version {}, signed until {}.", phone.name, phone.app, day.format("%-d %B, %H:%M")));
            muted(ui, if over { "The signature is over: the app opens again once it is renewed." } else { "This PC renews it by itself while the phone is at home." });
            if key(ui, "Renew it now").clicked() {
                act = Some(Act::Renew(phone.udid.clone()));
            }
            ui.add_space(6.0);
        }
        for (udid, name, kind) in &seen.cable {
            let there = seen.phones.iter().any(|phone| phone.udid == *udid);
            let called = if name.is_empty() { if kind.is_empty() { "the iPhone" } else { kind } } else { name };
            let does = if there { format!("Put him on {called} anew") } else { format!("Put him on {called}") };
            if key_on(ui, does, !there).clicked() {
                act = Some(Act::PutOn(udid.clone()));
            }
            ui.add_space(4.0);
        }
        if seen.cable.is_empty() {
            line(ui, p, if seen.phones.is_empty() { "Connect the iPhone or iPad to this PC with its cable, and unlock it." } else { "For another one: connect it with its cable, and unlock it." });
        }
        if let Some(email) = &seen.account {
            ui.add_space(6.0);
            muted(ui, format!("Signed by {email}."));
            if key(ui, "Sign out at Apple").on_hover_text("The app stays on the phones until its signature is over").clicked() {
                act = Some(Act::SignOut);
            }
        }
        return act;
    };
    line(ui, p, if work.doing.is_empty() { "One moment" } else { &work.doing });
    ui.add_space(4.0);
    bar(ui, work.part, ui.available_width().min(320.0));
    ui.add_space(6.0);
    let mut typed = TYPED.lock().unwrap_or_else(|e| e.into_inner());
    match &work.wants {
        Wants::Nothing => {}
        Wants::Trust => line(ui, p, "The phone asks whether it may trust this PC. Unlock it and tap Trust."),
        Wants::Account(why) => {
            line(ui, p, "Sign in with an Apple ID. A free one will do. The password goes to Apple alone, and I keep none of it.");
            if !why.is_empty() {
                ui.add(egui::Label::new(RichText::new(why).font(face(Face::Body, 12.5)).color(p.warn)).wrap());
            }
            ui.add_space(4.0);
            field(ui, p, "APPLE ID", &mut typed.email, false);
            let enter = field(ui, p, "PASSWORD", &mut typed.password, true);
            let whole = typed.email.contains('@') && !typed.password.is_empty();
            if (key_on(ui, "Sign in", whole).clicked() || enter) && whole {
                act = Some(Act::Say(Reply::Account(typed.email.clone(), std::mem::take(&mut typed.password))));
            }
        }
        Wants::Code { numbers, wrong } => {
            line(ui, p, if *wrong { "Those were not the right ones. Six figures stand on your other Apple device:" } else { "Apple shows six figures on your other Apple device:" });
            ui.add_space(4.0);
            let enter = field(ui, p, "THE SIX FIGURES", &mut typed.code, false);
            let whole = typed.code.chars().filter(char::is_ascii_digit).count() == 6;
            if (key_on(ui, "Go on", whole).clicked() || enter) && whole {
                act = Some(Act::Say(Reply::Code(std::mem::take(&mut typed.code))));
            }
            for (id, last) in numbers {
                if key(ui, format!("By text message to ··{last}")).clicked() {
                    act = Some(Act::Say(Reply::Sms(*id)));
                }
            }
        }
        Wants::Certificate(all) => {
            line(ui, p, "Apple lets this Apple ID sign by no further program, so one has to give way. The apps that one put on your devices open again only once it has signed them anew.");
            ui.add_space(4.0);
            for (name, number) in all {
                if key(ui, format!("Take the place of {name}")).clicked() {
                    act = Some(Act::Say(Reply::GivesWay(number.clone())));
                }
            }
        }
        Wants::Hand(left) => {
            line(ui, p, "He is on the phone. The rest the phone lets only you do, there:");
            ui.add_space(4.0);
            steps(ui, p, left);
            ui.add_space(4.0);
            if key_on(ui, "That's done", true).clicked() {
                act = Some(Act::Done);
            }
        }
    }
    if matches!(work.wants, Wants::Account(_) | Wants::Code { .. } | Wants::Certificate(_)) && key(ui, "Stop").clicked() {
        (typed.password, typed.code) = Default::default();
        act = Some(Act::Stop);
    }
    act
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::visual_ui_verifier::{self as visual, Stage};
    use eframe::egui::{vec2, Frame, Margin};

    /// Each step of it fits into the window, at its first size and at its smallest.
    #[test]
    fn every_step_of_the_way_onto_the_phone_fits() {
        let _look = crate::holo_theme::look_for_pictures();
        let p = Palette::new(&crate::interface::InterfaceSettings::default());
        let phone = || Phone { udid: "a".into(), name: "Max's iPhone".into(), kind: "iPhone".into(), app: "3.123.0".into(), until: 1_799_403_630, at: String::new() };
        let works = |doing: &str, part: f32, wants: Wants| Seen { work: Some(Work { doing: doing.into(), part, wants }), ..Default::default() };
        let all = [
            ("none", Seen::default(), "with its cable"),
            ("cable", Seen { cable: vec![("a".into(), "Max's iPhone".into(), "iPhone".into())], fault: "Apple asks for a pause. I try again tomorrow.".into(), ..Default::default() }, "PUT HIM ON"),
            ("trust", works("Asking the phone to let this PC in", 0.02, Wants::Trust), "tap Trust"),
            ("account", works("Signing in at Apple", 0.1, Wants::Account("Apple doesn't know that name with that password.".into())), "PASSWORD"),
            ("code", works("Signing in at Apple", 0.1, Wants::Code { numbers: vec![(1, "12".into())], wrong: false }), "SIX FIGURES"),
            ("certificate", works("Signing the app at Apple", 0.35, Wants::Certificate(vec![("AltStore".into(), "1".into()), ("another program".into(), "2".into())])), "TAKE THE PLACE OF"),
            ("hand", works("The app is on the phone", 1.0, Wants::Hand(vec!["Settings › General › VPN & Device Management: tap max@example.com and Trust.".into(), "Settings › Privacy & Security › Developer Mode, at the very bottom: switch it on. The phone starts anew and asks once more.".into()])), "Developer Mode"),
            ("there", Seen { phones: vec![phone()], account: Some("max@example.com".into()), ..Default::default() }, "signed until"),
        ];
        for (name, seen, holds) in &all {
            for size in [vec2(520.0, 420.0), vec2(420.0, 420.0)] {
                let mut stage = Stage::new(size);
                let frame = stage.frames(3, &mut |ctx| {
                    egui::CentralPanel::default().frame(Frame::none().inner_margin(Margin::same(16.0))).show(ctx, |ui| part(ui, &p, seen));
                });
                if size.x == 520.0 {
                    stage.raster(&frame).save(&format!("panel_iphone_app_{name}"));
                }
                assert!(frame.all_text().to_uppercase().contains(&holds.to_uppercase()), "{name}: {holds} is missing:\n{}", frame.all_text());
                assert_eq!(visual::clipped_text(&frame), Vec::<String>::new(), "{name} {size:?}");
                assert_eq!(visual::text_over_text(&frame), Vec::<String>::new(), "{name} {size:?}");
                assert!(frame.find_text("").iter().all(|row| row.left() >= 15.0 && row.right() <= size.x - 15.0), "{name} {size:?}: a row runs out of the window");
            }
        }
    }
}
