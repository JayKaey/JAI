//! The Stark look in Core Animation layers: black glass, the owner's yellow for what is live, white
//! hairlines for structure, cut-corner plates, wide capitals. No render loop: the render server
//! animates the rings, so an idle screen costs next to nothing.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{sel, AnyThread, MainThreadMarker};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{ns_string, NSDictionary, NSNumber, NSString};
use objc2_quartz_core::{CABasicAnimation, CALayer, CAMediaTiming, CAShapeLayer, CATransaction, CATransform3D, CATransformLayer};
use objc2_ui_kit::{
    NSForegroundColorAttributeName, NSKernAttributeName, NSTextAlignment, UITextInputTraits, UIBezierPath, UIButton, UIButtonType, UIColor, UIControlEvents, UIFont, UILabel, UIScrollView,
    UITextField, UITextBorderStyle, UIView,
};
use std::cell::Cell;
use std::f64::consts::{PI, TAU};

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

fn spin(layer: &CALayer, seconds: f64, clockwise: bool) {
    let a = CABasicAnimation::animationWithKeyPath(Some(ns_string!("transform.rotation.z")));
    let to = NSNumber::numberWithDouble(if clockwise { 2.0 * PI } else { -2.0 * PI });
    unsafe { a.setToValue(Some(&*to as &AnyObject)) };
    a.setDuration(seconds);
    a.setRepeatCount(f32::INFINITY);
    layer.addAnimation_forKey(&a, Some(ns_string!("spin")));
}

/// The accent gone white-hot: a filament (`holo_theme`'s `hot`).
const HOT: (f64, f64, f64) = (1.0, 0.95, 0.72);
const NORTH: f64 = -PI / 2.0;

fn mix(a: (f64, f64, f64), b: (f64, f64, f64), t: f64) -> (f64, f64, f64) {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, a.2 + (b.2 - a.2) * t)
}

fn polar(r: f64, angle: f64) -> CGPoint {
    CGPoint::new(r * angle.cos(), r * angle.sin())
}

/// Arcs at radius `r`, each from one angle to another (radians from east, clockwise on screen).
fn arcs(r: f64, spans: &[(f64, f64)]) -> Retained<UIBezierPath> {
    let p = UIBezierPath::bezierPath();
    for &(from, to) in spans {
        p.appendPath(&UIBezierPath::bezierPathWithArcCenter_radius_startAngle_endAngle_clockwise(CGPoint::new(0.0, 0.0), r, from, to, true));
    }
    p
}

/// Strokes outward: (angle, from radius, to radius).
fn spokes(lines: impl IntoIterator<Item = (f64, f64, f64)>) -> Retained<UIBezierPath> {
    let p = UIBezierPath::bezierPath();
    for (angle, from, to) in lines {
        p.moveToPoint(polar(from, angle));
        p.addLineToPoint(polar(to, angle));
    }
    p
}

/// Bright beads of radius `size` on the circle of radius `r`.
fn beads(r: f64, angles: impl IntoIterator<Item = f64>, size: f64) -> Retained<UIBezierPath> {
    let p = UIBezierPath::bezierPath();
    for angle in angles {
        let at = polar(r, angle);
        p.appendPath(&UIBezierPath::bezierPathWithOvalInRect(rect(at.x - size, at.y - size, 2.0 * size, 2.0 * size)));
    }
    p
}

/// A level for each of `n` places round a ring, mirrored left to right like his spectrum.
fn spectrum(n: usize, i: usize, beat: f64) -> f64 {
    let mirrored = if i < n / 2 { i } else { n - 1 - i } as f64;
    0.35 + 0.65 * (mirrored * 0.83 + beat).sin().abs()
}

/// Thinking, he turns side on about a hinge a little off the vertical, as the PC's core does,
/// seen through a lens five radii away.
fn side_on(u: f64) -> CATransform3D {
    let hinge: f64 = 0.18;
    let mut t = CATransform3D::new_rotation(1.1, hinge.sin(), hinge.cos(), 0.0);
    let d = 500.0 * u;
    (t.m14, t.m24, t.m34, t.m44) = (t.m14 - t.m13 / d, t.m24 - t.m23 / d, t.m34 - t.m33 / d, t.m44 - t.m43 / d);
    t
}

/// J.A.I.'s core as the PC draws it (`holo_core::paint_simple`), at 100 units to the reference
/// ring: two orbits in the deep tone, the clock, four segments of glass lit by a white-hot
/// filament, and the ring of his voice about his name. The render server turns the rings; the
/// app only steps the clock once a second and feeds the voices' levels.
pub struct Core {
    pub root: Retained<CALayer>,
    /// All but the reference ring: it turns side on while he thinks.
    turn: Retained<CATransformLayer>,
    /// Rings that turn by themselves (faster with thought).
    moving: Vec<Retained<CALayer>>,
    /// How far each layer stands off the band, side on.
    lifted: Vec<(Retained<CALayer>, f64)>,
    /// The minute's line, the hour's block and the stepping second.
    hands: [Retained<CAShapeLayer>; 3],
    /// His voice: dots that grow into bars as he speaks.
    voice: Retained<CAShapeLayer>,
    /// Sir's voice: white ticks beyond the reference ring while he listens.
    heard: Retained<CAShapeLayer>,
    pub name: Retained<UILabel>,
    pub word: Retained<UILabel>,
    u: f64,
    state: Cell<St>,
    beat: Cell<f64>,
}

impl Core {
    fn new(mtm: MainThreadMarker, centre: CGPoint, r: f64) -> Core {
        let u = r / 100.0;
        let thin = (1.15 * u.min(1.6)).max(1.0);
        let root = CALayer::new();
        root.setPosition(centre);
        root.setBounds(rect(0.0, 0.0, 0.0, 0.0));
        let layer = |parent: &CALayer, path: &UIBezierPath, line: Option<((f64, f64, f64), f64)>, fill: Option<((f64, f64, f64), f64)>, width: f64| {
            let s = shape(fill, line, width);
            s.setPath(Some(&path.CGPath()));
            parent.addSublayer(&s);
            s
        };
        let none = UIBezierPath::bezierPath();

        // The outer reference ring with its four bearings; it never tilts.
        layer(&root, &arcs(100.0 * u, &[(0.0, TAU)]), Some((INK, 0.22)), None, 1.0);
        layer(&root, &spokes((0..4).map(|q| (NORTH + q as f64 * PI / 2.0, 96.0 * u, 104.0 * u))), Some((INK, 0.60)), None, 1.0);
        let heard = layer(&root, &none, Some((INK, 0.75)), None, thin);

        let turn = CATransformLayer::new();
        root.addSublayer(&turn);
        let (mut moving, mut lifted) = (Vec::new(), Vec::new());
        // Two orbits in the deep tone, turning against each other, each ending in a bright head.
        let orbit_colour = mix(DEEP, HOT, 0.25);
        for (radius, lift, secs, clockwise, spans) in [(93.0, 62.0, 57.0, true, &[(0.0, 2.2), (3.4, 1.1)][..]), (86.0, 86.0, 37.0, false, &[(0.6, 1.5), (2.9, 0.5), (4.4, 0.9)][..])] {
            let orbit = CALayer::new();
            turn.addSublayer(&orbit);
            let spans: Vec<(f64, f64)> = spans.iter().map(|&(from, sweep)| (from, from + sweep)).collect();
            layer(&orbit, &arcs(radius * u, &spans), Some((orbit_colour, 0.95)), None, thin);
            let heads = layer(&orbit, &beads(radius * u, spans.iter().map(|s| s.1), 2.4 * u.max(0.7)), None, Some((HOT, 1.0)), 0.0);
            glow(&heads, 4.0 * u, 1.0);
            spin(&orbit, secs, clockwise);
            moving.push(orbit.clone());
            lifted.push((orbit, lift));
        }

        // The scale: the clock. Sixty ticks, twelve of them long; side on it falls back.
        let scale = CALayer::new();
        turn.addSublayer(&scale);
        let ticks = |long: bool| spokes((0..60).filter(move |i| (i % 5 == 0) == long).map(move |i| (NORTH + TAU * i as f64 / 60.0, if long { 70.0 } else { 73.0 } * u, 77.0 * u)));
        layer(&scale, &ticks(true), Some((INK, 0.70)), None, 1.0);
        layer(&scale, &ticks(false), Some((INK, 0.32)), None, 1.0);
        let minute = layer(&scale, &none, Some((HOT, 0.95)), None, thin);
        let hour = layer(&scale, &none, Some((HOT, 1.0)), None, 3.0 * u.max(0.5));
        let second = layer(&scale, &none, Some((HOT, 1.0)), None, thin * 1.3);
        glow(&minute, 3.0 * u, 0.8);
        lifted.push((scale, -70.0));

        // The band: four segments of glass lit from the filament on their inner edge, the light
        // falling off outwards through the accent into the deep tone.
        let band = CALayer::new();
        turn.addSublayer(&band);
        let segments: Vec<(f64, f64)> = (0..4).map(|k| (k as f64 * TAU / 4.0 + 0.13, (k + 1) as f64 * TAU / 4.0 - 0.13)).collect();
        let step = 9.9 * u / 5.0;
        for (i, (colour, alpha)) in [(ACCENT, 0.20), (ACCENT, 0.12), (DEEP, 0.08), (DEEP, 0.05), (DEEP, 0.03)].into_iter().enumerate() {
            layer(&band, &arcs(52.6 * u + step * (i as f64 + 0.5), &segments), Some((colour, alpha)), None, step);
        }
        let filament = layer(&band, &arcs(52.6 * u, &segments), Some((HOT, 1.0)), None, thin * 1.25);
        glow(&filament, 7.0 * u, 1.0);
        // Each segment's far edge: a dashed hairline.
        let dashes: Vec<(f64, f64)> = segments.iter().flat_map(|&(from, to)| (0..14).map(move |d| { let s = (to - from) / 14.0; (from + s * d as f64, from + s * (d as f64 + 0.55)) })).collect();
        layer(&band, &arcs(62.5 * u, &dashes), Some((INK, 0.42)), None, 1.0);
        spin(&band, 140.0, true);
        moving.push(band);

        // His voice: a ring of dots inside a bright ring.
        let inner = CALayer::new();
        turn.addSublayer(&inner);
        let voice = layer(&inner, &Self::bars(u, 0.0, 0.0), Some((ACCENT, 0.6)), None, (1.5 * u).max(1.0));
        let ring = layer(&inner, &arcs(35.0 * u, &[(0.0, TAU)]), Some((mix(ACCENT, HOT, 0.3), 0.7)), None, thin);
        glow(&ring, 4.0 * u, 0.7);
        lifted.push((inner, 6.0));

        // His name, and under it what he is doing.
        let label = |text: &str, size: f64, colour, alpha, y: f64, h: f64| {
            let l = caps(mtm, text, "Michroma-Regular", size, colour, alpha, rect(centre.x - 70.0, centre.y + y - h / 2.0, 140.0, h));
            l.setTextAlignment(objc2_ui_kit::NSTextAlignment::Center);
            l
        };
        let name = label("J.A.I.", (11.5 * u).max(7.0), INK, 0.9, -1.5 * u, 24.0);
        let word = label("", (4.6 * u).max(6.5), ACCENT, 0.9, 13.0 * u, 12.0);

        Core { root, turn, moving, lifted, hands: [minute, hour, second], voice, heard, name, word, u, state: Cell::new(St::Idle), beat: Cell::new(0.0) }
    }

    /// The 72 bars of his voice at 38 units, from dots at rest to bars as loud as `level`.
    fn bars(u: f64, level: f64, beat: f64) -> Retained<UIBezierPath> {
        spokes((0..72).map(|i| {
            let len = (1.2 + 13.0 * level * spectrum(72, i, beat)) * u;
            (NORTH + TAU * (i as f64 + 0.5) / 72.0, 38.0 * u, 38.0 * u + len)
        }))
    }

    pub fn set_state(&self, s: St) {
        self.state.set(s);
        for l in &self.moving {
            l.setSpeed(if s == St::Thinking { 4.0 } else { 1.0 });
        }
        let side = s == St::Thinking;
        CATransaction::begin();
        CATransaction::setAnimationDuration(0.7);
        self.turn.setTransform(if side { side_on(self.u) } else { CATransform3D::new_scale(1.0, 1.0, 1.0) });
        for (l, lift) in &self.lifted {
            l.setZPosition(if side { lift * self.u } else { 0.0 });
        }
        CATransaction::commit();
        // Side on, the name gives way to the rings.
        self.name.setAlpha(if side { 0.2 } else { 1.0 });
        set_caps(&self.word, match s {
            St::Idle => "",
            St::Listening => "Listening",
            St::Thinking => "Thinking",
            St::Speaking => "Speaking",
        });
        self.set_level(0.0);
    }

    /// 0..1: the microphone's level while listening (Sir's ticks), the voice's while speaking (his bars).
    pub fn set_level(&self, level: f32) {
        let (l, u) = (level.clamp(0.0, 1.0) as f64, self.u);
        let beat = self.beat.get() + 0.9;
        self.beat.set(beat);
        let heard = if self.state.get() == St::Listening && l > 0.004 {
            spokes((0..120).map(|i| (NORTH + TAU * (i as f64 + 0.5) / 120.0, 106.0 * u, 106.0 * u + (1.5 + 15.0 * spectrum(120, i, beat) * l.sqrt()) * u)))
        } else {
            UIBezierPath::bezierPath()
        };
        self.heard.setPath(Some(&heard.CGPath()));
        let speaking = if self.state.get() == St::Speaking { l } else { 0.0 };
        self.voice.setPath(Some(&Self::bars(u, speaking, beat).CGPath()));
        self.voice.setStrokeColor(Some(&cg(&rgba(mix(ACCENT, HOT, speaking), 0.6 + 0.4 * speaking))));
    }

    /// The clock ring keeps the time of day (seconds since midnight): the minute's line from
    /// twelve, the hour's short block outside the scale, the second's tick stepping round.
    pub fn set_time(&self, secs: f64) {
        let u = self.u;
        let minute = (secs / 3600.0).fract() * TAU;
        let hour = (secs / 43_200.0).fract() * TAU;
        let second = NORTH + (secs % 60.0).floor() / 60.0 * TAU;
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        self.hands[0].setPath(Some(&arcs(80.0 * u, &[(NORTH, NORTH + minute.max(0.01))]).CGPath()));
        self.hands[1].setPath(Some(&arcs(83.2 * u, &[(NORTH + hour - 0.07, NORTH + hour + 0.07)]).CGPath()));
        self.hands[2].setPath(Some(&spokes([(second, 66.0 * u, 77.0 * u)]).CGPath()));
        CATransaction::commit();
    }
}

/// A key: a cut-corner hairline plate with its name in wide capitals (`accent`: the one to press),
/// sending `action` to `target` on a tap.
pub fn key(mtm: MainThreadMarker, title: &str, frame: CGRect, accent: bool, target: &AnyObject, action: Sel) -> Retained<UIButton> {
    let b = UIButton::buttonWithType(UIButtonType::Custom, mtm);
    b.setFrame(frame);
    let (w, h) = (frame.size.width, frame.size.height);
    let c = if accent { ACCENT } else { INK };
    let plate = shape(Some((c, if accent { 0.08 } else { 0.0 })), Some((c, if accent { 1.0 } else { 0.55 })), 1.0);
    plate.setPath(Some(&plate_path(w, h, (h * 0.22).min(8.0)).CGPath()));
    b.layer().addSublayer(&plate);
    let size = if h >= 40.0 { 10.0 } else { 9.0 };
    let l = caps(mtm, title, "Michroma-Regular", size, c, 1.0, rect(4.0, (h - size * 1.7) / 2.0, w - 8.0, size * 1.7));
    l.setTextAlignment(NSTextAlignment::Center);
    l.setAdjustsFontSizeToFitWidth(true);
    l.setMinimumScaleFactor(0.6);
    l.setUserInteractionEnabled(false);
    b.addSubview(&l);
    unsafe { b.addTarget_action_forControlEvents(Some(target), action, UIControlEvents::TouchUpInside) };
    b
}

/// A text field as J.A.I.'s: Barlow in white, a yellow caret, a hint that reads on black and a
/// hairline plate round it (its frame must be set first).
pub fn field_look(mtm: MainThreadMarker, f: &UITextField, hint: &str) {
    let (w, h) = (f.frame().size.width, f.frame().size.height);
    f.setBorderStyle(UITextBorderStyle::None);
    f.setFont(Some(&font("Barlow-Medium", 15.0)));
    f.setTextColor(Some(&rgba(INK, 1.0)));
    unsafe { f.setTintColor(Some(&rgba(ACCENT, 1.0))) };
    f.setKeyboardAppearance(objc2_ui_kit::UIKeyboardAppearance::Dark);
    f.setAutocorrectionType(objc2_ui_kit::UITextAutocorrectionType::No);
    let grey = rgba(INK, 0.4);
    let attrs: Retained<NSDictionary<NSString, AnyObject>> = unsafe { NSDictionary::from_slices(&[NSForegroundColorAttributeName], &[&*grey as &AnyObject]) };
    let s = unsafe { objc2_foundation::NSAttributedString::initWithString_attributes(objc2_foundation::NSAttributedString::alloc(), &NSString::from_str(hint), Some(&attrs)) };
    f.setAttributedPlaceholder(Some(&s));
    let pad = UIView::new(mtm);
    pad.setFrame(rect(0.0, 0.0, 14.0, h));
    f.setLeftView(Some(&pad));
    f.setLeftViewMode(objc2_ui_kit::UITextFieldViewMode::Always);
    let plate = shape(None, Some((INK, 0.35)), 1.0);
    plate.setPath(Some(&plate_path(w, h, 8.0).CGPath()));
    f.layer().addSublayer(&plate);
}

/// A numbered section's head: its index in a solid accent tab, its title in wide capitals and a
/// hairline under both; its content starts 26 points lower.
pub fn section(mtm: MainThreadMarker, parent: &UIView, index: &str, title: &str, x: f64, y: f64, w: f64) {
    let tab = caps(mtm, index, "Oxanium-SemiBold", 9.0, (0.0, 0.0, 0.0), 1.0, rect(x, y, 24.0, 14.0));
    tab.setTextAlignment(NSTextAlignment::Center);
    tab.setBackgroundColor(Some(&rgba(ACCENT, 1.0)));
    parent.addSubview(&tab);
    parent.addSubview(&caps(mtm, title, "Michroma-Regular", 9.0, ACCENT, 1.0, rect(x + 32.0, y, w - 32.0, 14.0)));
    let rule = UIView::new(mtm);
    rule.setFrame(rect(x, y + 19.0, w, 1.0));
    rule.setBackgroundColor(Some(&rgba(INK, 0.15)));
    parent.addSubview(&rule);
}

/// Four corner ticks round a square (the scanner's aim), `len` long.
pub fn corners(x: f64, y: f64, side: f64, len: f64) -> Retained<UIBezierPath> {
    let p = UIBezierPath::bezierPath();
    for (cx, cy, dx, dy) in [(x, y, 1.0, 1.0), (x + side, y, -1.0, 1.0), (x, y + side, 1.0, -1.0), (x + side, y + side, -1.0, -1.0)] {
        p.moveToPoint(CGPoint::new(cx + dx * len, cy));
        p.addLineToPoint(CGPoint::new(cx, cy));
        p.addLineToPoint(CGPoint::new(cx, cy + dy * len));
    }
    p
}

/// A key's name, changed ("SLEEP" asks "SURE?" before it acts).
pub fn retitle(b: &UIButton, title: &str) {
    if let Some(l) = b.subviews().iter().find_map(|v| v.downcast::<UILabel>().ok()) {
        set_caps(&l, title);
    }
}

/// A label as tall as its text at its width, from its top edge (UILabel centres text in its frame).
pub fn fit(l: &UILabel, x: f64, y: f64, w: f64) -> f64 {
    let h = l.sizeThatFits(CGSize::new(w, f64::MAX)).height.ceil();
    l.setFrame(rect(x, y, w, h));
    h
}

/// A plain sentence label: Barlow, wrapping.
pub fn text(mtm: MainThreadMarker, t: &str, size: f64, alpha: f64) -> Retained<UILabel> {
    let l = UILabel::new(mtm);
    style(&l, "Barlow-Medium", size, INK, alpha);
    l.setNumberOfLines(0);
    l.setText(Some(&NSString::from_str(t)));
    l
}

/// How many lines the conversation keeps.
const MAX_LINES: usize = 40;

/// Everything on the one screen.
pub struct Ui {
    pub root: Retained<UIView>,
    pub core: Core,
    lamp: Retained<CAShapeLayer>,
    link: Retained<UILabel>,
    /// The conversation, newest last, read from the top: (Sir's words, the text).
    log: Retained<UIScrollView>,
    lines: Retained<UIView>,
    entries: Vec<(bool, String)>,
    /// Shown in the conversation's place until the app is paired.
    pair_card: Retained<UIView>,
    pair_note: Retained<UILabel>,
    pub field: Retained<UITextField>,
    talk_plate: Retained<CAShapeLayer>,
    talk_label: Retained<UILabel>,
    pub state: Cell<St>,
    pub size: (f64, f64),
}

impl Ui {
    /// `target` answers the keys (`talkDown`, `talkUp`, `talkCancel`, `typed`, `openSettings`,
    /// `openRemote`, `scanCode`, `pasteLink`).
    pub fn build(mtm: MainThreadMarker, w: f64, h: f64, top: f64, bottom: f64, target: &AnyObject) -> Ui {
        let root = UIView::new(mtm);
        root.setFrame(rect(0.0, 0.0, w, h));
        root.setBackgroundColor(Some(&rgba((0.0, 0.0, 0.0), 1.0)));
        let m = 16.0;
        let lay = root.layer();

        // Top bar: the lamp, the name and the link's state; the PC remote and the setup.
        let y = top + 10.0;
        let lamp = shape(Some((INK, 0.35)), None, 0.0);
        lamp.setPath(Some(&UIBezierPath::bezierPathWithOvalInRect(rect(m, y + 8.0, 8.0, 8.0)).CGPath()));
        lay.addSublayer(&lamp);
        root.addSubview(&caps(mtm, "J.A.I.", "Michroma-Regular", 13.0, INK, 1.0, rect(m + 18.0, y, 90.0, 24.0)));
        let link = caps(mtm, "Not paired", "Michroma-Regular", 8.5, INK, 0.65, rect(m + 18.0, y + 21.0, w - 2.0 * m - 18.0 - 140.0, 13.0));
        link.setAdjustsFontSizeToFitWidth(true);
        link.setMinimumScaleFactor(0.7);
        root.addSubview(&link);
        root.addSubview(&key(mtm, "PC", rect(w - m - 132.0, y - 2.0, 52.0, 30.0), false, target, sel!(openRemote)));
        root.addSubview(&key(mtm, "Setup", rect(w - m - 72.0, y - 2.0, 72.0, 30.0), false, target, sel!(openSettings)));

        // The core, in the middle of the upper part.
        let core_h = (h - top - bottom) * 0.32;
        // (100 units to the reference ring; Sir's voice reaches out to 121.)
        let r = (core_h * 0.5).min(w * 0.36) * 0.8;
        let core = Core::new(mtm, CGPoint::new(w / 2.0, top + 52.0 + core_h * 0.5), r);
        lay.addSublayer(&core.root);
        root.addSubview(&core.name);
        root.addSubview(&core.word);
        core.set_state(St::Idle);

        // The conversation's plate with its index tab.
        let ty = top + 52.0 + core_h + 14.0;
        let th = (h - ty - bottom - 72.0 - 52.0 - 28.0).max(150.0);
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
        let number = caps(mtm, "01", "Oxanium-SemiBold", 10.0, (0.0, 0.0, 0.0), 1.0, rect(m + 18.0, ty - 7.0, 26.0, 14.0));
        number.setTextAlignment(NSTextAlignment::Center);
        root.addSubview(&number);
        let inner = rect(m + 14.0, ty + 16.0, w - 2.0 * m - 28.0, th - 26.0);
        let log = UIScrollView::new(mtm);
        log.setFrame(inner);
        log.setShowsVerticalScrollIndicator(false);
        log.setAlwaysBounceVertical(true);
        let lines = UIView::new(mtm);
        log.addSubview(&lines);
        root.addSubview(&log);
        let (pair_card, pair_note) = pair_card(mtm, inner, target);
        root.addSubview(&pair_card);

        // Typing: a native text field in a hairline plate.
        let field = UITextField::new(mtm);
        field.setFrame(rect(m, ty + th + 12.0, w - 2.0 * m, 40.0));
        field_look(mtm, &field, "Type an order");
        field.setReturnKeyType(objc2_ui_kit::UIReturnKeyType::Send);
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
        talk_label.setTextAlignment(NSTextAlignment::Center);
        talk.addSubview(&talk_label);
        let sub = caps(mtm, "Tap: hands-free", "Michroma-Regular", 8.0, INK, 0.55, rect(0.0, 42.0, w - 2.0 * m, 14.0));
        sub.setTextAlignment(NSTextAlignment::Center);
        talk.addSubview(&sub);
        unsafe {
            talk.addTarget_action_forControlEvents(Some(target), sel!(talkDown), UIControlEvents::TouchDown);
            talk.addTarget_action_forControlEvents(Some(target), sel!(talkUp), UIControlEvents::TouchUpInside);
            talk.addTarget_action_forControlEvents(Some(target), sel!(talkCancel), UIControlEvents::TouchUpOutside | UIControlEvents::TouchCancel);
        }
        root.addSubview(&talk);

        Ui { root, core, lamp, link, log, lines, entries: Vec::new(), pair_card, pair_note, field, talk_plate, talk_label, state: Cell::new(St::Idle), size: (w, h) }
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

    /// The lamp: yellow when the PC answers, grey when it does not know yet, red on a fault.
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

    /// The pairing card stands in the conversation's place until the app is paired.
    pub fn set_paired(&self, paired: bool) {
        self.pair_card.setHidden(paired);
        self.log.setHidden(!paired);
    }

    /// A new line of the conversation: Sir's (`you`) or J.A.I.'s; an empty one adds nothing.
    pub fn add(&mut self, you: bool, text: &str) {
        let t = text.trim();
        if t.is_empty() {
            return;
        }
        // (Unpaired, the pairing card stands in the log's place: J.A.I.'s line shows on it.)
        if !you && !self.pair_card.isHidden() {
            self.pair_note.setText(Some(&NSString::from_str(t)));
        }
        self.entries.push((you, t.to_string()));
        let excess = self.entries.len().saturating_sub(MAX_LINES);
        self.entries.drain(..excess);
        self.relayout();
    }

    /// J.A.I.'s last line, said again completed ("…, but the speaker failed").
    pub fn amend(&mut self, text: &str) {
        match self.entries.last_mut() {
            Some((false, t)) => {
                *t = text.trim().to_string();
                self.relayout();
            }
            _ => self.add(false, text),
        }
    }

    fn relayout(&self) {
        let mtm = MainThreadMarker::new().expect("the screen is drawn on the main thread");
        for v in self.lines.subviews().iter() {
            v.removeFromSuperview();
        }
        let w = self.log.frame().size.width;
        let mut y = 4.0;
        for (you, t) in &self.entries {
            let (who, colour, alpha) = if *you { ("You", INK, 0.55) } else { ("J.A.I.", ACCENT, 1.0) };
            self.lines.addSubview(&caps(mtm, who, "Michroma-Regular", 8.0, colour, alpha, rect(0.0, y, w, 12.0)));
            let l = text(mtm, t, if *you { 15.0 } else { 16.0 }, if *you { 0.75 } else { 1.0 });
            y += 15.0 + fit(&l, 0.0, y + 15.0, w) + 16.0;
            self.lines.addSubview(&l);
        }
        let shown = self.log.frame().size.height;
        self.lines.setFrame(rect(0.0, 0.0, w, y));
        self.log.setContentSize(CGSize::new(w, y));
        self.log.setContentOffset_animated(CGPoint::new(0.0, (y - shown).max(0.0)), true);
    }
}

/// Until the app is paired: how, in three steps, the two keys that do it, and a line for what went
/// wrong (a refused camera, a code of another kind).
fn pair_card(mtm: MainThreadMarker, frame: CGRect, target: &AnyObject) -> (Retained<UIView>, Retained<UILabel>) {
    let v = UIView::new(mtm);
    v.setFrame(frame);
    let (w, h) = (frame.size.width, frame.size.height);
    v.addSubview(&caps(mtm, "Pair with your PC", "Michroma-Regular", 10.0, ACCENT, 1.0, rect(0.0, 0.0, w, 16.0)));
    let keys = 46.0;
    let steps = text(
        mtm,
        "1   On your PC say “Jay, pair my phone”: his pairing window opens.\n\n2   Tap SCAN CODE and point the camera at any code in it.\n\n3   That is all: from then on J.A.I. connects by himself.",
        14.0,
        0.85,
    );
    let room = h - 26.0 - keys - 10.0 - 40.0;
    if fit(&steps, 0.0, 26.0, w) > room {
        style(&steps, "Barlow-Medium", 12.0, INK, 0.85);
        fit(&steps, 0.0, 26.0, w);
    }
    v.addSubview(&steps);
    let half = (w - 10.0) / 2.0;
    v.addSubview(&key(mtm, "Scan code", rect(0.0, h - keys, half + 24.0, keys), true, target, sel!(scanCode)));
    v.addSubview(&key(mtm, "Paste link", rect(half + 34.0, h - keys, w - half - 34.0, keys), false, target, sel!(pasteLink)));
    let note = text(mtm, "", 13.0, 1.0);
    style(&note, "Barlow-Medium", 13.0, ACCENT, 1.0);
    note.setNumberOfLines(2);
    note.setFrame(rect(0.0, h - keys - 46.0, w, 38.0));
    v.addSubview(&note);
    (v, note)
}
