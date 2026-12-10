//! The PC remote: what the PC is doing (load, heat, what plays) and keys for its music, volume,
//! power, apps and saved protocols. A key goes to the PC's `/api/pc/control`, the state comes
//! from `/api/phone/pc` every three seconds while the sheet is up.

use crate::net::PcStatus;
use crate::ui;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{sel, MainThreadMarker};
use objc2_core_foundation::CGSize;
use objc2_foundation::NSString;
use objc2_ui_kit::{UIButton, UILabel, UIModalPresentationStyle, UIScreen, UIScrollView, UITextField, UITextInputTraits, UIView, UIViewController};
use std::time::Instant;

/// The fixed keys by tag (1-based): their names and the order the PC gets.
pub const KEYS: &[(&str, &str)] = &[
    ("Prev", "prev_track"),
    ("Play / Pause", "play_pause"),
    ("Next", "next_track"),
    ("Vol −", "volume_down"),
    ("Mute", "mute"),
    ("Unmute", "unmute"),
    ("Vol +", "volume_up"),
    ("Lock", "lock"),
    ("Sleep", "sleep"),
];
/// The protocols' keys are tagged from here.
pub const PROTOCOL_TAG: isize = 100;

pub struct Remote {
    pub vc: Retained<UIViewController>,
    scroll: Retained<UIScrollView>,
    name: Retained<UILabel>,
    load: Retained<UILabel>,
    playing: Retained<UILabel>,
    answer: Retained<UILabel>,
    pub app: Retained<UITextField>,
    protocol_keys: Retained<UIView>,
    pub protocols: Vec<String>,
    /// "Sleep" acts on a second press within four seconds: the key and when it was first pressed.
    pub armed: Option<(Retained<UIButton>, Instant)>,
}

/// A row of keys tagged `tags`, as wide as `w` together.
fn row(mtm: MainThreadMarker, parent: &UIView, keys: &[(&str, isize)], x: f64, y: f64, w: f64, target: &AnyObject) {
    let gap = 8.0;
    let kw = (w - gap * (keys.len() as f64 - 1.0)) / keys.len() as f64;
    for (i, (title, tag)) in keys.iter().enumerate() {
        let b = ui::key(mtm, title, ui::rect(x + i as f64 * (kw + gap), y, kw, 46.0), false, target, sel!(pcKey:));
        b.setTag(*tag);
        parent.addSubview(&b);
    }
}

pub fn build(mtm: MainThreadMarker, target: &AnyObject) -> Remote {
    let screen = UIScreen::mainScreen(mtm).bounds();
    let w = screen.size.width;
    let vc = UIViewController::new(mtm);
    vc.setModalPresentationStyle(UIModalPresentationStyle::PageSheet);
    let root = UIView::new(mtm);
    root.setBackgroundColor(Some(&ui::rgba((0.0, 0.0, 0.0), 1.0)));
    vc.setView(Some(&root));
    let scroll = UIScrollView::new(mtm);
    scroll.setFrame(ui::rect(0.0, 0.0, w, screen.size.height));
    scroll.setAlwaysBounceVertical(true);
    root.addSubview(&scroll);
    let m = 20.0;
    let iw = w - 2.0 * m;
    let mut y = 24.0;
    scroll.addSubview(&ui::caps(mtm, "PC remote", "Michroma-Regular", 14.0, ui::ACCENT, 1.0, ui::rect(m, y, iw - 100.0, 24.0)));
    scroll.addSubview(&ui::key(mtm, "Close", ui::rect(w - m - 84.0, y - 4.0, 84.0, 32.0), false, target, sel!(closeRemote)));
    y += 46.0;

    // What the PC is doing.
    let name = ui::caps(mtm, "Your PC", "Michroma-Regular", 12.0, (1.0, 1.0, 1.0), 1.0, ui::rect(m, y, iw, 18.0));
    scroll.addSubview(&name);
    let load = ui::text(mtm, "Asking the PC…", 14.0, 0.7);
    load.setFrame(ui::rect(m, y + 22.0, iw, 20.0));
    ui::style(&load, "Oxanium-Light", 14.0, (1.0, 1.0, 1.0), 0.7);
    scroll.addSubview(&load);
    let playing = ui::text(mtm, "", 15.0, 0.9);
    playing.setNumberOfLines(2);
    playing.setFrame(ui::rect(m, y + 46.0, iw, 40.0));
    scroll.addSubview(&playing);
    y += 98.0;

    let fixed = |i: usize| (KEYS[i].0, i as isize + 1);
    ui::section(mtm, &scroll, "01", "Music", m, y, iw);
    row(mtm, &scroll, &[fixed(0), fixed(1), fixed(2)], m, y + 26.0, iw, target);
    y += 26.0 + 46.0 + 22.0;
    ui::section(mtm, &scroll, "02", "Volume", m, y, iw);
    row(mtm, &scroll, &[fixed(3), fixed(4), fixed(5), fixed(6)], m, y + 26.0, iw, target);
    y += 26.0 + 46.0 + 22.0;
    ui::section(mtm, &scroll, "03", "Power", m, y, iw);
    row(mtm, &scroll, &[fixed(7), fixed(8)], m, y + 26.0, iw, target);
    y += 26.0 + 46.0 + 22.0;

    // Open an app, a folder or a site on the PC.
    ui::section(mtm, &scroll, "04", "Open on the PC", m, y, iw);
    let app = UITextField::new(mtm);
    app.setFrame(ui::rect(m, y + 26.0, iw - 96.0, 46.0));
    ui::field_look(mtm, &app, "Spotify, Downloads, youtube.com");
    unsafe { app.addTarget_action_forControlEvents(Some(target), sel!(openOnPc), objc2_ui_kit::UIControlEvents::EditingDidEndOnExit) };
    app.setReturnKeyType(objc2_ui_kit::UIReturnKeyType::Go);
    scroll.addSubview(&app);
    scroll.addSubview(&ui::key(mtm, "Open", ui::rect(w - m - 88.0, y + 26.0, 88.0, 46.0), true, target, sel!(openOnPc)));
    y += 26.0 + 46.0 + 22.0;

    ui::section(mtm, &scroll, "05", "Protocols", m, y, iw);
    let protocol_keys = UIView::new(mtm);
    protocol_keys.setFrame(ui::rect(m, y + 26.0, iw, 0.0));
    scroll.addSubview(&protocol_keys);
    let answer = ui::text(mtm, "", 15.0, 1.0);
    scroll.addSubview(&answer);
    let mut r = Remote { vc, scroll, name, load, playing, answer, app, protocol_keys, protocols: vec![], armed: None };
    r.lay_protocols(mtm, &[], target);
    r
}

impl Remote {
    /// The PC's state as it last answered (or why it did not).
    pub fn show(&mut self, mtm: MainThreadMarker, s: &Result<PcStatus, String>, target: &AnyObject) {
        match s {
            Ok(s) => {
                ui::set_caps(&self.name, if s.pc.is_empty() { "Your PC" } else { &s.pc });
                self.load.setText(Some(&NSString::from_str(&s.load)));
                let playing = if s.playing.is_empty() { "Nothing is playing." } else { &s.playing };
                self.playing.setText(Some(&NSString::from_str(playing)));
                if s.protocols != self.protocols {
                    self.lay_protocols(mtm, &s.protocols, target);
                }
            }
            Err(e) => self.load.setText(Some(&NSString::from_str(e))),
        }
    }

    /// What the PC said to the last key.
    pub fn say(&self, t: &str) {
        self.answer.setText(Some(&NSString::from_str(t)));
        let f = self.answer.frame();
        ui::fit(&self.answer, f.origin.x, f.origin.y, f.size.width);
    }

    /// One key per saved protocol, two to a row; the answer line under them.
    fn lay_protocols(&mut self, mtm: MainThreadMarker, names: &[String], target: &AnyObject) {
        for v in self.protocol_keys.subviews().iter() {
            v.removeFromSuperview();
        }
        let f = self.protocol_keys.frame();
        let (x, y, w) = (f.origin.x, f.origin.y, f.size.width);
        let mut h = 0.0;
        if names.is_empty() {
            let none = ui::text(mtm, "None saved yet: teach J.A.I. one on the PC (\"save this as a protocol\").", 14.0, 0.6);
            h = ui::fit(&none, 0.0, 0.0, w);
            self.protocol_keys.addSubview(&none);
        }
        let kw = (w - 8.0) / 2.0;
        for (i, n) in names.iter().enumerate().take(12) {
            let b = ui::key(mtm, n, ui::rect((i % 2) as f64 * (kw + 8.0), (i / 2) as f64 * 54.0, kw, 46.0), false, target, sel!(pcKey:));
            b.setTag(PROTOCOL_TAG + i as isize);
            self.protocol_keys.addSubview(&b);
            h = (i / 2) as f64 * 54.0 + 46.0;
        }
        self.protocol_keys.setFrame(ui::rect(x, y, w, h));
        self.protocols = names.to_vec();
        self.answer.setFrame(ui::rect(x, y + h + 22.0, w, 20.0));
        self.say(&self.answer.text().map(|t| t.to_string()).unwrap_or_default());
        self.scroll.setContentSize(CGSize::new(f.size.width + 2.0 * x, y + h + 140.0));
    }
}
