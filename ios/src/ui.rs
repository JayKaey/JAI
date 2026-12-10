//! The Stark look in Core Animation layers: black glass, the owner's yellow for what is live, white
//! hairlines for structure, cut-corner plates, wide capitals. No render loop: the render server
//! animates the rings, so an idle screen costs next to nothing.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{sel, AnyThread, MainThreadMarker};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{ns_string, NSDictionary, NSNumber, NSString};
use objc2_quartz_core::{CABasicAnimation, CALayer, CAMediaTiming, CAShapeLayer, CATransform3D};
use objc2_ui_kit::{
    NSKernAttributeName, UITextInputTraits, UIBezierPath, UIButton, UIButtonType, UIColor, UIControlEvents, UIFont, UILabel,
    UITextField, UITextBorderStyle, UIView,
};
use std::cell::Cell;
use std::f64::consts::PI;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum St {
    Idle,
    Listening,
    Thinking,
    Speaking,
}

pub const ACCENT: (f64, f64, f64) = (1.0, 0.831, 0.0);
pub const DEEP: (f64, f64, f64) = (1.0, 0.541, 0.0);
const INK: (f64, f64, f64) = (1.0, 1.0, 1.0);
pub const ALERT: (f64, f64, f64) = (1.0, 0.29, 0.23);

pub fn rgba(c: (f64, f64, f64), a: f64) -> Retained<UIColor> {
    UIColor::colorWithRed_green_blue_alpha(c.0, c.1, c.2, a)
}

pub fn cg(c: &UIColor) -> Retained<objc2_core_graphics::CGColor> {
    unsafe { c.CGColor() }
}

/// Face, size and colour of a label.
pub fn style(l: &UILabel, face: &str, size: f64, c: (f64, f64, f64), a: f64) {
    unsafe {
        l.setFont(Some(&font(face, size)));
        l.setTextColor(Some(&rgba(c, a)));
    }
}

pub fn rect(x: f64, y: f64, w: f64, h: f64) -> CGRect {
    CGRect::new(CGPoint::new(x, y), CGSize::new(w, h))
}

/// Michroma for labels, Oxanium for figures, Barlow for sentences (bundled, UIAppFonts); the
/// system font stands in where a face is missing.
pub fn font(face: &str, size: f64) -> Retained<UIFont> {
    UIFont::fontWithName_size(&NSString::from_str(face), size).unwrap_or_else(|| UIFont::systemFontOfSize(size))
}

/// A wide-capitals label: letters spaced out, in `colour`.
pub fn caps(mtm: MainThreadMarker, text: &str, face: &str, size: f64, colour: (f64, f64, f64), alpha: f64, frame: CGRect) -> Retained<UILabel> {
    let l = UILabel::new(mtm);
    l.setFrame(frame);
    style(&l, face, size, colour, alpha);
    set_caps(&l, text);
    l
}

pub fn set_caps(l: &UILabel, text: &str) {
    let kern = NSNumber::numberWithDouble(2.0);
    let attrs: Retained<NSDictionary<NSString, AnyObject>> = unsafe { NSDictionary::from_slices(&[NSKernAttributeName], &[&*kern as &AnyObject]) };
    let s = unsafe { objc2_foundation::NSAttributedString::initWithString_attributes(objc2_foundation::NSAttributedString::alloc(), &NSString::from_str(&text.to_uppercase()), Some(&attrs)) };
    l.setAttributedText(Some(&s));
}

/// A rectangle with the top-left and bottom-right corners cut.
pub fn plate_path(w: f64, h: f64, cut: f64) -> Retained<UIBezierPath> {
    let p = UIBezierPath::bezierPath();
    p.moveToPoint(CGPoint::new(cut, 0.0));
    p.addLineToPoint(CGPoint::new(w, 0.0));
    p.addLineToPoint(CGPoint::new(w, h - cut));
    p.addLineToPoint(CGPoint::new(w - cut, h));
    p.addLineToPoint(CGPoint::new(0.0, h));
    p.addLineToPoint(CGPoint::new(0.0, cut));
    p.closePath();
    p
}

pub fn shape(fill: Option<((f64, f64, f64), f64)>, line: Option<((f64, f64, f64), f64)>, width: f64) -> Retained<CAShapeLayer> {
    let s = CAShapeLayer::new();
    match fill {
        Some((c, a)) => s.setFillColor(Some(&cg(&rgba(c, a)))),
        None => s.setFillColor(None),
    }
    match line {
        Some((c, a)) => s.setStrokeColor(Some(&cg(&rgba(c, a)))),
        None => s.setStrokeColor(None),
    }
    s.setLineWidth(width);
    s
}

fn glow(l: &CALayer, radius: f64, opacity: f32) {
    l.setShadowColor(Some(&cg(&rgba(ACCENT, 1.0))));
    l.setShadowOffset(CGSize::new(0.0, 0.0));
    l.setShadowRadius(radius);
    l.setShadowOpacity(opacity);
}

fn ring_path(r: f64, ticks: u32, tick_len: f64, every: u32) -> Retained<UIBezierPath> {
    let p = UIBezierPath::bezierPathWithOvalInRect(rect(-r, -r, 2.0 * r, 2.0 * r));
    for i in 0..ticks {
        let a = 2.0 * PI * i as f64 / ticks as f64;
        let len = if every > 0 && i % every == 0 { tick_len * 2.2 } else { tick_len };
        let (s, c) = a.sin_cos();
        p.moveToPoint(CGPoint::new(c * r, s * r));
        p.addLineToPoint(CGPoint::new(c * (r - len), s * (r - len)));
    }
    p
}

fn arcs_path(r: f64, parts: u32, gap: f64) -> Retained<UIBezierPath> {
    let p = UIBezierPath::bezierPath();
    for i in 0..parts {
        let a0 = 2.0 * PI * i as f64 / parts as f64 + gap;
        let a1 = 2.0 * PI * (i + 1) as f64 / parts as f64 - gap;
        p.appendPath(&UIBezierPath::bezierPathWithArcCenter_radius_startAngle_endAngle_clockwise(CGPoint::new(0.0, 0.0), r, a0, a1, true));
    }
    p
}

fn spin(layer: &CALayer, seconds: f64, clockwise: bool) {
    let a = CABasicAnimation::animationWithKeyPath(Some(ns_string!("transform.rotation.z")));
    let to = NSNumber::numberWithDouble(if clockwise { 2.0 * PI } else { -2.0 * PI });
    unsafe { a.setToValue(Some(&*to as &AnyObject)) };
    a.setDuration(seconds);
    a.setRepeatCount(f32::INFINITY);
    layer.addAnimation_forKey(&a, Some(ns_string!("spin")));
}

/// The core: concentric rings about a hub. Each ring turns at its own pace; the hub is the live light.
pub struct Core {
    pub root: Retained<CALayer>,
    rings: Vec<Retained<CAShapeLayer>>,
    hub: Retained<CAShapeLayer>,
    halo: Retained<CAShapeLayer>,
}

impl Core {
    fn new(centre: CGPoint, r: f64) -> Core {
        let root = CALayer::new();
        root.setPosition(centre);
        root.setBounds(rect(0.0, 0.0, 0.0, 0.0));
        let mk = |path: &UIBezierPath, line: ((f64, f64, f64), f64), w: f64, secs: f64, cw: bool, glow_r: f64| {
            let s = shape(None, Some(line), w);
            s.setPath(Some(&path.CGPath()));
            if glow_r > 0.0 {
                glow(&s, glow_r, 0.9);
            }
            spin(&s, secs, cw);
            root.addSublayer(&s);
            s
        };
        let rings = vec![
            mk(&ring_path(r, 72, r * 0.035, 6), (INK, 0.55), 1.0, 90.0, true, 0.0),
            mk(&arcs_path(r * 0.84, 3, 0.18), (ACCENT, 1.0), 2.5, 34.0, false, 9.0),
            mk(&ring_path(r * 0.70, 48, r * 0.05, 4), (INK, 0.35), 1.0, 55.0, true, 0.0),
            mk(&arcs_path(r * 0.56, 5, 0.3), (DEEP, 0.9), 1.5, 21.0, true, 5.0),
        ];
        // The hub: a bright rim and black inside (a disc of the accent on black reads olive).
        let hub = shape(None, Some((ACCENT, 1.0)), 2.0);
        let rr = r * 0.34;
        hub.setPath(Some(&UIBezierPath::bezierPathWithOvalInRect(rect(-rr, -rr, 2.0 * rr, 2.0 * rr)).CGPath()));
        glow(&hub, 14.0, 1.0);
        root.addSublayer(&hub);
        // The ring of the voice: shows only while someone speaks.
        let halo = shape(None, Some((ACCENT, 0.8)), 1.0);
        let hr = r * 1.06;
        halo.setPath(Some(&UIBezierPath::bezierPathWithOvalInRect(rect(-hr, -hr, 2.0 * hr, 2.0 * hr)).CGPath()));
        halo.setOpacity(0.0);
        root.addSublayer(&halo);
        Core { root, rings, hub, halo }
    }

    pub fn set_state(&self, s: St) {
        // A ring's clock: rest turns slowly, thinking spins fast.
        let speed = if s == St::Thinking { 7.0 } else { 1.0 };
        for r in &self.rings {
            r.setSpeed(speed);
        }
        self.halo.setOpacity(if s == St::Idle || s == St::Thinking { 0.0 } else { 1.0 });
        let scale = if s == St::Idle { 1.0 } else { 1.04 };
        self.root.setTransform(CATransform3D::new_scale(scale, scale, 1.0));
        self.set_level(0.0);
    }

    /// 0..1: the microphone's level while listening, the voice's while speaking.
    pub fn set_level(&self, level: f32) {
        let l = level.clamp(0.0, 1.0) as f64;
        self.hub.setTransform(CATransform3D::new_scale(1.0 + l * 0.35, 1.0 + l * 0.35, 1.0));
        self.halo.setTransform(CATransform3D::new_scale(1.0 + l * 0.08, 1.0 + l * 0.08, 1.0));
    }
}

/// Everything on the one screen.
pub struct Ui {
    pub root: Retained<UIView>,
    pub core: Core,
    lamp: Retained<CAShapeLayer>,
    link: Retained<UILabel>,
    battery: Retained<UILabel>,
    you: Retained<UILabel>,
    jai: Retained<UILabel>,
    /// The room the two lines have, each read from its top edge.
    heights: (f64, f64),
    pub field: Retained<UITextField>,
    talk_plate: Retained<CAShapeLayer>,
    talk_label: Retained<UILabel>,
    pub state: Cell<St>,
    pub size: (f64, f64),
}

impl Ui {
    /// `target` answers the actions (`talkDown`, `talkUp`, `talkCancel`, `typed`, `openSettings`).
    pub fn build(mtm: MainThreadMarker, w: f64, h: f64, top: f64, bottom: f64, target: &AnyObject) -> Ui {
        let root = UIView::new(mtm);
        root.setFrame(rect(0.0, 0.0, w, h));
        root.setBackgroundColor(Some(&rgba((0.0, 0.0, 0.0), 1.0)));
        let m = 16.0;
        let lay = root.layer();

        // Top bar: the lamp, the name, the link, the phone's own battery, the settings key.
        let y = top + 10.0;
        let lamp = shape(Some((INK, 0.35)), None, 0.0);
        lamp.setPath(Some(&UIBezierPath::bezierPathWithOvalInRect(rect(m, y + 8.0, 8.0, 8.0)).CGPath()));
        lay.addSublayer(&lamp);
        let name = caps(mtm, "J.A.I.", "Michroma-Regular", 13.0, INK, 1.0, rect(m + 18.0, y, 90.0, 24.0));
        root.addSubview(&name);
        let link = caps(mtm, "Not paired", "Michroma-Regular", 8.0, INK, 0.6, rect(m + 18.0, y + 20.0, 180.0, 12.0));
        root.addSubview(&link);
        let battery = caps(mtm, "", "Oxanium-Light", 13.0, INK, 0.8, rect(w - 150.0, y, 70.0, 24.0));
        battery.setTextAlignment(objc2_ui_kit::NSTextAlignment::Right);
        root.addSubview(&battery);
        let gear = UIButton::buttonWithType(UIButtonType::Custom, mtm);
        gear.setFrame(rect(w - m - 64.0, y - 2.0, 64.0, 28.0));
        let gp = shape(None, Some((INK, 0.6)), 1.0);
        gp.setPath(Some(&plate_path(64.0, 28.0, 6.0).CGPath()));
        gear.layer().addSublayer(&gp);
        gear.addSubview(&caps(mtm, "SET", "Michroma-Regular", 9.0, INK, 1.0, rect(0.0, 6.0, 64.0, 16.0)));
        if let Some(l) = gear.subviews().firstObject() {
            if let Ok(l) = l.downcast::<UILabel>() {
                l.setTextAlignment(objc2_ui_kit::NSTextAlignment::Center);
            }
        }
        unsafe { gear.addTarget_action_forControlEvents(Some(target), sel!(openSettings), UIControlEvents::TouchUpInside) };
        root.addSubview(&gear);

        // The core, in the middle of the upper half.
        let core_h = (h - top - bottom) * 0.36;
        let r = (core_h * 0.5).min(w * 0.36) * 0.9;
        let core = Core::new(CGPoint::new(w / 2.0, top + 56.0 + core_h * 0.5), r);
        lay.addSublayer(&core.root);
        core.set_state(St::Idle);

        // The transcript plate with its index tab.
        let ty = top + 56.0 + core_h + 14.0;
        let th = (h - ty - bottom - 72.0 - 52.0 - 28.0).max(90.0);
        let plate = shape(Some((INK, 0.04)), Some((INK, 0.5)), 1.0);
        plate.setPath(Some(&plate_path(w - 2.0 * m, th, 12.0).CGPath()));
        plate.setPosition(CGPoint::new(m, ty));
        plate.setAnchorPoint(CGPoint::new(0.0, 0.0));
        lay.addSublayer(&plate);
        let tab = shape(Some((ACCENT, 1.0)), None, 0.0);
        tab.setPath(Some(&UIBezierPath::bezierPathWithRect(rect(0.0, 0.0, 26.0, 14.0)).CGPath()));
        tab.setAnchorPoint(CGPoint::new(0.0, 0.0));
        tab.setPosition(CGPoint::new(m + 18.0, ty - 7.0));
        lay.addSublayer(&tab);
        root.addSubview(&caps(mtm, "01", "Oxanium-SemiBold", 10.0, (0.0, 0.0, 0.0), 1.0, rect(m + 18.0, ty - 7.0, 26.0, 14.0)));
        if let Some(t) = root.subviews().lastObject() {
            if let Ok(t) = t.downcast::<UILabel>() {
                t.setTextAlignment(objc2_ui_kit::NSTextAlignment::Center);
            }
        }
        let lw = w - 2.0 * m - 28.0;
        root.addSubview(&caps(mtm, "You", "Michroma-Regular", 8.0, ACCENT, 1.0, rect(m + 14.0, ty + 14.0, 60.0, 12.0)));
        let you = UILabel::new(mtm);
        you.setFrame(rect(m + 14.0, ty + 28.0, lw, (th - 36.0) * 0.38));
        style(&you, "Barlow-Medium", 15.0, INK, 0.75);
        you.setNumberOfLines(3);
        root.addSubview(&you);
        let jy = ty + 28.0 + (th - 36.0) * 0.38 + 6.0;
        root.addSubview(&caps(mtm, "J.A.I.", "Michroma-Regular", 8.0, ACCENT, 1.0, rect(m + 14.0, jy, 60.0, 12.0)));
        let jai = UILabel::new(mtm);
        jai.setFrame(rect(m + 14.0, jy + 14.0, lw, th - (jy - ty) - 18.0));
        style(&jai, "Barlow-Medium", 16.0, INK, 1.0);
        jai.setNumberOfLines(5);
        root.addSubview(&jai);

        // Typing: a native text field in a hairline plate.
        let fy = ty + th + 12.0;
        let fp = shape(None, Some((INK, 0.35)), 1.0);
        fp.setPath(Some(&plate_path(w - 2.0 * m, 40.0, 8.0).CGPath()));
        fp.setAnchorPoint(CGPoint::new(0.0, 0.0));
        fp.setPosition(CGPoint::new(m, fy));
        lay.addSublayer(&fp);
        let field = UITextField::new(mtm);
        field.setFrame(rect(m + 14.0, fy, w - 2.0 * m - 28.0, 40.0));
        field.setBorderStyle(UITextBorderStyle::None);
        field.setFont(Some(&font("Barlow-Medium", 15.0)));
        field.setTextColor(Some(&rgba(INK, 1.0)));
        unsafe { field.setTintColor(Some(&rgba(ACCENT, 1.0))) };
        field.setKeyboardAppearance(objc2_ui_kit::UIKeyboardAppearance::Dark);
        field.setReturnKeyType(objc2_ui_kit::UIReturnKeyType::Send);
        field.setAutocorrectionType(objc2_ui_kit::UITextAutocorrectionType::No);
        field.setPlaceholder(Some(ns_string!("Type an order")));
        unsafe { field.addTarget_action_forControlEvents(Some(target), sel!(typed), UIControlEvents::EditingDidEndOnExit) };
        root.addSubview(&field);

        // The key: hold to talk, tap for hands-free.
        let ky = h - bottom - 72.0 - 8.0;
        let talk = UIButton::buttonWithType(UIButtonType::Custom, mtm);
        talk.setFrame(rect(m, ky, w - 2.0 * m, 72.0));
        let talk_plate = shape(Some((ACCENT, 0.0)), Some((ACCENT, 1.0)), 1.5);
        talk_plate.setPath(Some(&plate_path(w - 2.0 * m, 72.0, 16.0).CGPath()));
        glow(&talk_plate, 6.0, 0.5);
        talk.layer().addSublayer(&talk_plate);
        let talk_label = caps(mtm, "Hold to talk", "Michroma-Regular", 12.0, ACCENT, 1.0, rect(0.0, 18.0, w - 2.0 * m, 20.0));
        talk_label.setTextAlignment(objc2_ui_kit::NSTextAlignment::Center);
        talk.addSubview(&talk_label);
        let sub = caps(mtm, "Tap: hands-free", "Michroma-Regular", 8.0, INK, 0.55, rect(0.0, 42.0, w - 2.0 * m, 14.0));
        sub.setTextAlignment(objc2_ui_kit::NSTextAlignment::Center);
        talk.addSubview(&sub);
        unsafe {
            talk.addTarget_action_forControlEvents(Some(target), sel!(talkDown), UIControlEvents::TouchDown);
            talk.addTarget_action_forControlEvents(Some(target), sel!(talkUp), UIControlEvents::TouchUpInside);
            talk.addTarget_action_forControlEvents(Some(target), sel!(talkCancel), UIControlEvents::TouchUpOutside | UIControlEvents::TouchCancel);
        }
        root.addSubview(&talk);

        Ui { root, core, lamp, link, battery, you, jai, heights: ((th - 36.0) * 0.38, th - (jy - ty) - 18.0), field, talk_plate, talk_label, state: Cell::new(St::Idle), size: (w, h) }
    }

    pub fn set_state(&self, s: St) {
        self.state.set(s);
        self.core.set_state(s);
        let on = s == St::Listening;
        self.talk_plate.setFillColor(Some(&cg(&rgba(ACCENT, if on { 1.0 } else { 0.0 }))));
        style(&self.talk_label, "Michroma-Regular", 12.0, if on { (0.0, 0.0, 0.0) } else { ACCENT }, 1.0);
        set_caps(
            &self.talk_label,
            match s {
                St::Idle => "Hold to talk",
                St::Listening => "Listening",
                St::Thinking => "Thinking",
                St::Speaking => "Speaking",
            },
        );
    }

    /// The lamp: yellow when the PC answers, grey when it does not, red on a fault.
    pub fn set_link(&self, text: &str, lamp: Option<bool>) {
        set_caps(&self.link, text);
        let c = match lamp {
            Some(true) => rgba(ACCENT, 1.0),
            Some(false) => rgba(ALERT, 1.0),
            None => rgba(INK, 0.35),
        };
        self.lamp.setFillColor(Some(&cg(&c)));
        self.lamp.setShadowColor(Some(&cg(&c)));
        glow(&self.lamp, 5.0, if lamp == Some(true) { 1.0 } else { 0.0 });
    }

    pub fn set_battery(&self, text: &str) {
        set_caps(&self.battery, text);
    }

    pub fn set_you(&self, t: &str) {
        self.you.setText(Some(&NSString::from_str(t)));
        from_the_top(&self.you, self.heights.0);
    }

    pub fn set_jai(&self, t: &str) {
        self.jai.setText(Some(&NSString::from_str(t)));
        from_the_top(&self.jai, self.heights.1);
    }
}

/// A label's text from its top edge, as a transcript reads (UILabel centres it in its frame).
fn from_the_top(l: &UILabel, most: f64) {
    let f = l.frame();
    let fit = l.sizeThatFits(CGSize::new(f.size.width, most));
    l.setFrame(rect(f.origin.x, f.origin.y, f.size.width, fit.height.min(most)));
}
