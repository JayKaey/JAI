//! The Touch page: a pane for the fingers. It tells the PC where they are, as they move (`/api/touch`), and the PC knows what they
//! mean: the pointer, one of his views, or the TV's remote. Below it a line to write there.

use crate::app::{after, mtm, on_main, PARTS};
use crate::screens::{BODY, face, Look, pane, text, toast, wears};
use crate::wire::{Heard, Wire};
use block2::RcBlock;
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyObject, NSObjectProtocol, ProtocolObject};
use objc2::{define_class, msg_send, sel, AnyThread, DefinedClass, MainThreadOnly};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSArray, NSSet, NSRunLoop, NSRunLoopCommonModes};
use objc2_quartz_core::CADisplayLink;
use objc2_ui_kit::*;
use serde_json::{json, Value};
use std::cell::{OnceCell, RefCell};
use std::ptr::NonNull;
use std::sync::Arc;

#[derive(Default)]
struct Now {
    wire: Option<Arc<Wire>>,
    /// The line stands.
    open: bool,
    /// What the PC said: which of his views are there, on which the fingers are ("on"), and whether a TV is.
    said: Value,
    /// The fingers that are down: a number each, and where they are.
    down: Vec<(usize, u32, CGPoint)>,
    next: u32,
    moved: bool,
    /// Which side was taken last: it holds when he comes back.
    on: String,
}

thread_local! {
    static NOW: RefCell<Now> = RefCell::default();
    static SCREEN: OnceCell<Retained<TouchScreen>> = const { OnceCell::new() };
}

fn now<R>(f: impl FnOnce(&mut Now) -> R) -> R {
    NOW.with(|n| f(&mut n.borrow_mut()))
}

pub fn build() -> Retained<UIViewController> {
    let screen = TouchScreen::new();
    SCREEN.with(|s| _ = s.set(screen.clone()));
    Retained::into_super(screen)
}

fn screen<R>(f: impl FnOnce(&TouchScreen) -> R) -> Option<R> {
    SCREEN.with(|s| s.get().cloned()).map(|s| f(&s))
}

fn tells(what: &Value) -> bool {
    now(|n| n.wire.clone()).is_some_and(|wire| wire.tells(what))
}

/// The line stands while the page is looked at.
pub fn seen(is: bool) {
    screen(|s| _ = s.ivars().beat.get().map(|beat| beat.setPaused(!is)));
    if !is {
        now(|n| (n.open, n.down) = (false, Vec::new()));
        if let Some(wire) = now(|n| n.wire.take()) {
            wire.shuts();
        }
        return;
    }
    if now(|n| n.wire.is_some()) {
        return;
    }
    let Some(door) = PARTS.get().map(|parts| parts.door.address()) else { return };
    let wire = Wire::opens(&door, "/api/touch", |heard| on_main(move || over_it(heard)));
    now(|n| n.wire = Some(wire));
    shows();
}

fn over_it(heard: Heard) {
    match heard {
        Heard::Open => {
            now(|n| n.open = true);
            let on = now(|n| n.on.clone());
            if !on.is_empty() {
                tells(&json!({ "on": on }));
            }
        }
        Heard::Words(words) => {
            if let Some(note) = words["note"].as_str() {
                toast(note);
            }
            if words["views"].is_array() {
                now(|n| n.said = words);
            }
        }
        Heard::Bytes(_) => {}
        Heard::Shut => {
            now(|n| (n.open, n.wire) = (false, None));
            after(1500, || {
                if screen(|s| s.ivars().beat.get().is_some_and(|beat| !beat.isPaused())) == Some(true) {
                    seen(true);
                }
            });
        }
    }
    shows();
}

pub fn dresses() {
    screen(TouchScreen::dresses);
}

fn shows() {
    screen(TouchScreen::shows);
}

/// One thing the fingers can be on: a view of his, the pointer, or the TV's remote.
#[derive(Clone, Debug, PartialEq)]
struct On {
    id: String,
    name: String,
    tv: bool,
    /// (It can be moved to the other screen, and turns under two fingers.)
    view: bool,
    turns: bool,
}

/// All of them, as the PC said, and which one it is now.
fn all(said: &Value) -> (Vec<On>, usize) {
    let mut all: Vec<On> = (said["views"].as_array().into_iter().flatten())
        .map(|v| On { id: v["id"].as_str().map_or_else(|| v["id"].to_string(), str::to_string), name: v["name"].as_str().unwrap_or("").into(), tv: v["tv"] == true, view: true, turns: v["turns"] == true })
        .collect();
    let pointer = all.len();
    all.push(On { id: "pc".into(), name: "Pointer".into(), tv: false, view: false, turns: false });
    if said["tv"] == true {
        all.push(On { id: "tv".into(), name: "Remote".into(), tv: true, view: false, turns: false });
    }
    let at = all.iter().position(|v| said["on"] == v.id.as_str()).unwrap_or(pointer);
    (all, at)
}

pub struct Parts {
    pad: Retained<Pad>,
    says: Retained<UILabel>,
    sides: Retained<UISegmentedControl>,
    /// What the fingers can be on, on this side: one key each, in a row that scrolls.
    views: Retained<UIScrollView>,
    line: Retained<UIVisualEffectView>,
    field: Retained<UITextField>,
    rub: Retained<UIButton>,
    enter: Retained<UIButton>,
    foot: Retained<UIView>,
    tips: RefCell<Vec<Retained<UIView>>>,
    drawn: RefCell<Option<(Vec<On>, usize)>>,
    beat: OnceCell<Retained<CADisplayLink>>,
}

define_class!(
    // SAFETY: a plain view that hears of touches, on the main thread alone.
    #[unsafe(super(UIView))]
    #[thread_kind = MainThreadOnly]
    #[name = "JaiPad"]
    #[ivars = ()]
    pub struct Pad;

    impl Pad {
        #[unsafe(method(touchesBegan:withEvent:))]
        fn begin(&self, touches: &NSSet<UITouch>, _event: Option<&UIEvent>) {
            // (Who touches the pad writes no more: the keyboard goes, and the bar is there again.)
            screen(|s| _ = s.view().map(|view| view.endEditing(true)));
            for touch in touches.to_vec() {
                let at = touch.locationInView(Some(self));
                now(|n| {
                    n.next += 1;
                    let name = n.next;
                    n.down.push((&*touch as *const UITouch as usize, name, at));
                });
            }
            fingers();
        }
        #[unsafe(method(touchesMoved:withEvent:))]
        fn moves(&self, touches: &NSSet<UITouch>, _event: Option<&UIEvent>) {
            for touch in touches.to_vec() {
                let (which, at) = (&*touch as *const UITouch as usize, touch.locationInView(Some(self)));
                now(|n| n.down.iter_mut().filter(|(of, ..)| *of == which).for_each(|(_, _, to)| *to = at));
            }
            // (Told once for each picture of the screen: `beat`.)
            now(|n| n.moved = true);
        }
        #[unsafe(method(touchesEnded:withEvent:))]
        fn end(&self, touches: &NSSet<UITouch>, _event: Option<&UIEvent>) {
            lifted(touches);
        }
        #[unsafe(method(touchesCancelled:withEvent:))]
        fn cancel(&self, touches: &NSSet<UITouch>, _event: Option<&UIEvent>) {
            lifted(touches);
        }
    }
);

/// The pad's surface: a fine grid of dots, on a black that is plainly lighter than the page.
fn surface(look: &Look) -> Retained<UIColor> {
    const STEP: f64 = 26.0;
    let (under, dot) = (UIColor::colorWithWhite_alpha(1.0, 0.085), look.ink.colorWithAlphaComponent(0.34));
    let draws = RcBlock::new(move |_: NonNull<UIGraphicsImageRendererContext>| {
        let square = |from: f64, large: f64| CGRect::new(CGPoint::new(from, from), CGSize::new(large, large));
        under.setFill();
        UIBezierPath::bezierPathWithRect(square(0.0, STEP)).fill();
        dot.setFill();
        UIBezierPath::bezierPathWithOvalInRect(square(STEP / 2.0 - 1.0, 2.0)).fill();
    });
    // SAFETY: it draws at once, on this thread.
    let one = unsafe { UIGraphicsImageRenderer::initWithSize(UIGraphicsImageRenderer::alloc(), CGSize::new(STEP, STEP)).imageWithActions(RcBlock::as_ptr(&draws)) };
    UIColor::colorWithPatternImage(&one)
}

fn lifted(touches: &NSSet<UITouch>) {
    // (Where they were last counts: a quick flick ends between two pictures.)
    if now(|n| std::mem::take(&mut n.moved)) {
        fingers();
    }
    for touch in touches.to_vec() {
        let which = &*touch as *const UITouch as usize;
        now(|n| n.down.retain(|(of, ..)| *of != which));
    }
    fingers();
}

/// Two fingers that are none, as the PC is told of them: so many points from where they were set down, and so much further apart. (They
/// are set down before they move.)
fn pretends(state: UIGestureRecognizerState, at: CGPoint, by: (f64, f64), apart: f64) {
    const THEY: [usize; 2] = [1, 2];
    let lifts = || now(|n| n.down.retain(|(of, ..)| !THEY.contains(of)));
    let lay = |by: (f64, f64), wide: f64| {
        lifts();
        now(|n| n.down.extend([(THEY[0], 1_000_001, -wide), (THEY[1], 1_000_002, wide)].map(|(of, name, aside)| (of, name, CGPoint::new(at.x + by.0 + aside, at.y + by.1)))));
    };
    let wide = (90.0 * apart).clamp(30.0, 500.0);
    match state {
        UIGestureRecognizerState::Began => {
            lay((0.0, 0.0), 90.0);
            fingers();
            // (A little aside first, which moves nothing: a very short scroll would be a tap with two fingers, which is a right click.)
            lay((10.0, 0.0), 90.0);
            fingers();
            lay(by, wide);
            fingers();
        }
        UIGestureRecognizerState::Changed => {
            lay(by, wide);
            now(|n| n.moved = true);
        }
        _ => {
            if now(|n| std::mem::take(&mut n.moved)) {
                fingers();
            }
            lifts();
            fingers();
        }
    }
}

/// Where the fingers are, to the PC; and a ring under each.
fn fingers() {
    let Some(wide) = screen(|s| s.ivars().pad.frame().size.width) else { return };
    let tenth = |v: f64| (v * 10.0).round() / 10.0;
    let all: Vec<Value> = now(|n| n.down.iter().map(|(_, name, at)| json!([name, tenth(at.x), tenth(at.y)])).collect());
    tells(&json!({ "t": crate::wire::moment(), "w": wide.round(), "f": all }));
    screen(TouchScreen::rings);
}

define_class!(
    // SAFETY: one of Apple's pages, asked and answered on the main thread alone.
    #[unsafe(super(UIViewController))]
    #[thread_kind = MainThreadOnly]
    #[name = "JaiTouchScreen"]
    #[ivars = Parts]
    pub struct TouchScreen;

    unsafe impl NSObjectProtocol for TouchScreen {}

    impl TouchScreen {
        #[unsafe(method(viewDidLoad))]
        fn is_there(&self) {
            // SAFETY: Apple's own beginning of it.
            let _: () = unsafe { msg_send![super(self), viewDidLoad] };
            self.stands();
        }
        #[unsafe(method(viewDidLayoutSubviews))]
        fn is_laid(&self) {
            // SAFETY: as above.
            let _: () = unsafe { msg_send![super(self), viewDidLayoutSubviews] };
            self.lays();
        }
        #[unsafe(method(viewWillAppear:))]
        fn comes(&self, animated: bool) {
            // SAFETY: as above.
            let _: () = unsafe { msg_send![super(self), viewWillAppear: animated] };
            if let Some(nav) = self.navigationController() {
                nav.setNavigationBarHidden_animated(true, animated);
            }
        }
        /// A mouse's wheel, or two fingers on the trackpad of an iPad's keyboard: two fingers on the pad. Over a view of his they pinch.
        #[unsafe(method(rolls:))]
        fn rolls(&self, wheel: &UIPanGestureRecognizer) {
            let pad = Some(&**self.ivars().pad as &UIView);
            let (at, by) = (wheel.locationInView(pad), wheel.translationInView(pad));
            let (views, on) = now(|n| all(&n.said));
            if views[on].view {
                pretends(wheel.state(), at, (0.0, 0.0), (by.y / 300.0).exp());
            } else {
                pretends(wheel.state(), at, (by.x, by.y), 1.0);
            }
        }
        #[unsafe(method(pinches:))]
        fn pinches(&self, pinch: &UIPinchGestureRecognizer) {
            pretends(pinch.state(), pinch.locationInView(Some(&**self.ivars().pad as &UIView)), (0.0, 0.0), pinch.scale());
        }
        #[unsafe(method(beat:))]
        fn beat(&self, _link: &CADisplayLink) {
            if now(|n| std::mem::take(&mut n.moved)) {
                fingers();
            }
        }
        #[unsafe(method(sides:))]
        fn sides(&self, sides: &UISegmentedControl) {
            let tv = sides.selectedSegmentIndex() == 1;
            let (views, _) = now(|n| all(&n.said));
            if let Some(first) = views.iter().find(|v| v.tv == tv) {
                steers(first);
            }
        }
        #[unsafe(method(picks:))]
        fn picks(&self, key: &UIButton) {
            let Some((views, at)) = self.ivars().drawn.borrow().clone() else { return };
            match key.tag() {
                // (The Earth, where it does not stand yet; and the view that is steered, onto the other screen.)
                -1 => {
                    tells(&json!({ "to": if views[at].tv { "tv" } else { "pc" }, "view": "Earth" }));
                    toast("The Earth opens");
                }
                -2 => {
                    tells(&json!({ "to": if views[at].tv { "pc" } else { "tv" } }));
                    toast(&format!("{} {}", views[at].name, if views[at].tv { "comes to the PC" } else { "goes to the TV" }));
                }
                k => views.get(k as usize).into_iter().for_each(steers),
            }
        }
        #[unsafe(method(keys:))]
        fn keys(&self, key: &UIButton) {
            tells(&json!({ "key": if key.tag() == 0 { "back" } else { "enter" } }));
        }
    }

    unsafe impl UITextFieldDelegate for TouchScreen {
        #[unsafe(method(textFieldShouldReturn:))]
        fn returns(&self, field: &UITextField) -> bool {
            let what = field.text().map(|t| t.to_string()).unwrap_or_default();
            if what.is_empty() {
                field.resignFirstResponder();
            } else {
                let (views, at) = now(|n| all(&n.said));
                if tells(&if views[at].tv { json!({ "tv": { "write": what } }) } else { json!({ "type": what }) }) {
                    field.setText(None);
                } else {
                    toast("No connection to the PC");
                }
            }
            false
        }
    }
);

fn steers(what: &On) {
    now(|n| n.on = if what.id == "tv" { "tv".into() } else { String::new() });
    tells(&json!({ "on": what.id }));
}

fn small(icon: &str, name: &str, tag: isize) -> Retained<UIButton> {
    let look = UIButtonConfiguration::plainButtonConfiguration(mtm());
    look.setImage(UIImage::systemImageNamed(&text(icon)).as_deref());
    let key = UIButton::buttonWithConfiguration_primaryAction(&look, None);
    key.setAccessibilityLabel(Some(&text(name)), mtm());
    key.setTag(tag);
    key
}

impl TouchScreen {
    fn new() -> Retained<Self> {
        let pad: Allocated<Pad> = Pad::alloc(mtm());
        // SAFETY: Apple's own beginning of a view.
        let pad: Retained<Pad> = unsafe { msg_send![super(pad.set_ivars(())), init] };
        let names: Vec<Retained<AnyObject>> = ["PC", "TV"].iter().map(|name| Retained::into_super(Retained::into_super(text(name)))).collect();
        let parts = Parts {
            pad,
            says: UILabel::new(mtm()),
            // SAFETY: names are what it takes.
            sides: unsafe { UISegmentedControl::initWithItems(UISegmentedControl::alloc(mtm()), Some(&NSArray::from_retained_slice(&names))) },
            views: UIScrollView::new(mtm()),
            line: pane(26.0),
            field: UITextField::new(mtm()),
            rub: small("delete.left", "Backspace", 0),
            enter: small("return", "Enter", 1),
            foot: UIView::new(mtm()),
            tips: RefCell::default(),
            drawn: RefCell::new(None),
            beat: OnceCell::new(),
        };
        let this: Allocated<Self> = Self::alloc(mtm());
        // SAFETY: Apple's own beginning of a page.
        unsafe { msg_send![super(this.set_ivars(parts)), init] }
    }

    fn stands(&self) {
        let (Some(view), parts) = (self.view(), self.ivars()) else { return };
        view.setBackgroundColor(Some(&UIColor::blackColor()));
        parts.pad.setMultipleTouchEnabled(true);
        parts.pad.layer().setCornerRadius(30.0);
        parts.pad.layer().setBorderWidth(1.5);
        parts.says.setNumberOfLines(0);
        parts.says.setTextAlignment(NSTextAlignment::Center);
        parts.views.setShowsHorizontalScrollIndicator(false);
        parts.field.setDelegate(Some(ProtocolObject::from_ref(self)));
        parts.field.setFont(Some(&face(BODY, 17.5)));
        parts.line.contentView().addSubview(&parts.field);
        // SAFETY: this page lives as long as the app, and has all of these methods; the rest are known messages of a field.
        unsafe {
            parts.sides.addTarget_action_forControlEvents(Some(self), sel!(sides:), UIControlEvents::ValueChanged);
            for key in [&parts.rub, &parts.enter] {
                key.addTarget_action_forControlEvents(Some(self), sel!(keys:), UIControlEvents::TouchUpInside);
            }
            let _: () = msg_send![&parts.field, setReturnKeyType: UIReturnKeyType::Send];
            let _: () = msg_send![&parts.field, setAutocorrectionType: UITextAutocorrectionType::No];
            let _: () = msg_send![&parts.field, setAutocapitalizationType: UITextAutocapitalizationType::None];
        }
        for part in [&*parts.views as &UIView, &parts.sides, &parts.pad, &parts.line, &parts.rub, &parts.enter, &parts.foot] {
            view.addSubview(part);
        }
        parts.pad.addSubview(&parts.says);
        // SAFETY: this page lives as long as the app, and has these methods.
        unsafe {
            let wheel = UIPanGestureRecognizer::initWithTarget_action(UIPanGestureRecognizer::alloc(mtm()), Some(self), Some(sel!(rolls:)));
            wheel.setAllowedScrollTypesMask(UIScrollTypeMask::All);
            let pinch = UIPinchGestureRecognizer::initWithTarget_action(UIPinchGestureRecognizer::alloc(mtm()), Some(self), Some(sel!(pinches:)));
            for one in [&*wheel as &UIGestureRecognizer, &pinch] {
                one.setAllowedTouchTypes(&NSArray::new());
                parts.pad.addGestureRecognizer(one);
            }
        }
        parts.foot.setHidden(true);
        parts.foot.setTranslatesAutoresizingMaskIntoConstraints(false);
        let guide = view.keyboardLayoutGuide();
        for one in [
            parts.foot.topAnchor().constraintEqualToAnchor(&guide.topAnchor()),
            parts.foot.leadingAnchor().constraintEqualToAnchor(&view.leadingAnchor()),
            parts.foot.heightAnchor().constraintEqualToConstant(1.0),
            parts.foot.widthAnchor().constraintEqualToConstant(1.0),
        ] {
            one.setActive(true);
        }
        // SAFETY: this page lives as long as the app, and has this method; the main thread's own loop.
        let beat = unsafe {
            let beat = CADisplayLink::displayLinkWithTarget_selector(self, sel!(beat:));
            beat.addToRunLoop_forMode(&NSRunLoop::mainRunLoop(), NSRunLoopCommonModes);
            beat
        };
        beat.setPaused(true);
        let _ = parts.beat.set(beat);
        self.dresses();
        self.shows();
    }

    fn dresses(&self) {
        let (parts, look) = (self.ivars(), Look::now());
        // SAFETY: plain colours, and faces.
        unsafe {
            parts.says.setTextColor(Some(&look.muted));
            parts.says.setFont(Some(&face(BODY, 16.0)));
            let _: () = msg_send![&parts.field, setTextColor: &*look.ink];
            parts.field.setTintColor(Some(&look.accent));
        }
        parts.pad.setBackgroundColor(Some(&surface(&look)));
        self.rings();
        wears(&parts.sides, &look);
        for key in [&parts.rub, &parts.enter] {
            if let Some(face) = key.configuration() {
                face.setBaseForegroundColor(Some(&look.ink));
                key.setConfiguration(Some(&face));
            }
        }
        *parts.drawn.borrow_mut() = None;
        self.shows();
    }

    /// What the fingers can be on, and what they do there.
    fn shows(&self) {
        let parts = self.ivars();
        let (views, at, open) = now(|n| {
            let (views, at) = all(&n.said);
            (views, at, n.open)
        });
        let on = views[at].clone();
        let says = match () {
            () if !open => "Connecting",
            () if on.view && on.turns => "Drag to move. Pinch to zoom. Twist two fingers to rotate, push them up to tilt.",
            () if on.view => "Drag to turn. Pinch to zoom. Drag two fingers to move it.",
            () if on.tv => "Swipe to choose. Tap for OK, with two fingers to go back. Drag two fingers up or down for the volume.",
            () => "Drag to move the pointer. Tap to click, with two fingers for a right-click. Drag two fingers to scroll, pinch to zoom.",
        };
        parts.says.setText(Some(&text(says)));
        parts.field.setPlaceholder(Some(&text(if on.tv { "Write on the TV" } else { "Write on the PC" })));
        if *parts.drawn.borrow() != Some((views.clone(), at)) {
            parts.sides.setHidden(!views.iter().any(|v| v.tv));
            parts.sides.setSelectedSegmentIndex(on.tv.into());
            self.chips(&views, at);
            *parts.drawn.borrow_mut() = Some((views, at));
        }
        if let Some(view) = self.view() {
            view.setNeedsLayout();
        }
    }

    fn chips(&self, views: &[On], at: usize) {
        let (parts, look) = (self.ivars(), Look::now());
        parts.views.subviews().to_vec().iter().for_each(|old| old.removeFromSuperview());
        let on = &views[at];
        let mut keys: Vec<(String, isize, bool)> = views.iter().enumerate().filter(|(_, v)| v.tv == on.tv).map(|(k, v)| (v.name.clone(), k as isize, k == at)).collect();
        if !views.iter().any(|v| v.view && v.name == "Earth") {
            keys.push(("Earth".into(), -1, false));
        }
        if on.view && views.iter().any(|v| v.id == "tv") {
            keys.push((if on.tv { "To the PC" } else { "To the TV" }.into(), -2, false));
        }
        let mut x = 0.0;
        for (name, tag, lit) in keys {
            let of = if lit { UIButtonConfiguration::filledButtonConfiguration(mtm()) } else { UIButtonConfiguration::grayButtonConfiguration(mtm()) };
            if lit {
                of.setBaseBackgroundColor(Some(&look.accent));
            }
            of.setCornerStyle(UIButtonConfigurationCornerStyle::Capsule);
            let letters = if lit { UIColor::blackColor() } else { look.ink.clone() };
            of.setAttributedTitle(Some(&crate::screens::written(&name, &face(BODY, 15.0), &letters, 0.0)));
            let key = UIButton::buttonWithConfiguration_primaryAction(&of, None);
            key.setTag(tag);
            // SAFETY: as above.
            unsafe { key.addTarget_action_forControlEvents(Some(self), sel!(picks:), UIControlEvents::TouchUpInside) };
            key.sizeToFit();
            let wide = key.frame().size.width.max(64.0);
            key.setFrame(CGRect::new(CGPoint::new(x, 3.0), CGSize::new(wide, 38.0)));
            parts.views.addSubview(&key);
            x += wide + 8.0;
        }
        parts.views.setContentSize(CGSize::new(x, 44.0));
    }

    fn lays(&self) {
        let (Some(view), parts) = (self.view(), self.ivars()) else { return };
        let (all_, free) = (view.bounds().size, view.safeAreaInsets());
        let (left, right, top) = (free.left + 16.0, all_.width - free.right - 16.0, free.top + 8.0);
        let bottom = parts.foot.frame().origin.y.min(all_.height - free.bottom) - 8.0;
        let put = |what: &UIView, x: f64, y: f64, w: f64, h: f64| what.setFrame(CGRect::new(CGPoint::new(x, y), CGSize::new(w.max(0.0), h.max(0.0))));
        let sides = if parts.sides.isHidden() { 0.0 } else { 116.0 };
        put(&parts.sides, right - sides, top + 4.0, sides, 36.0);
        put(&parts.views, left, top, right - left - if sides > 0.0 { sides + 12.0 } else { 0.0 }, 44.0);
        // (Over one of his views nothing is written, and the pointer has the keys of a keyboard beside its line.)
        let (views, at) = now(|n| all(&n.said));
        let (writes, keys) = (!views[at].view, !views[at].view && !views[at].tv);
        let line = if writes { 52.0 } else { 0.0 };
        let room = if keys { 104.0 } else { 0.0 };
        put(&parts.line, left, bottom - line, right - left - room, line);
        put(&parts.field, 18.0, 0.0, right - left - room - 36.0, line);
        put(&parts.rub, right - 100.0, bottom - line, 48.0, 52.0);
        put(&parts.enter, right - 48.0, bottom - line, 48.0, 52.0);
        parts.line.setHidden(!writes);
        parts.rub.setHidden(!keys);
        parts.enter.setHidden(!keys);
        let end = if writes { bottom - line - 12.0 } else { bottom };
        put(&parts.pad, left, top + 54.0, right - left, end - top - 54.0);
        let size = parts.pad.frame().size;
        put(&parts.says, 28.0, size.height / 2.0 - 60.0, size.width - 56.0, 120.0);
    }

    /// A ring of light under each finger.
    fn rings(&self) {
        let (parts, look) = (self.ivars(), Look::now());
        // (Under those that are really there.)
        let at: Vec<CGPoint> = now(|n| n.down.iter().filter(|(of, ..)| *of > 2).map(|(_, _, at)| *at).collect());
        let mut tips = parts.tips.borrow_mut();
        while tips.len() > at.len() {
            if let Some(tip) = tips.pop() {
                tip.removeFromSuperview();
            }
        }
        while tips.len() < at.len() {
            let tip = UIView::initWithFrame(UIView::alloc(mtm()), CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(84.0, 84.0)));
            tip.setUserInteractionEnabled(false);
            tip.layer().setCornerRadius(42.0);
            tip.layer().setBorderWidth(2.0);
            // SAFETY: a plain colour.
            let edge = unsafe { look.accent.CGColor() };
            tip.layer().setBorderColor(Some(&edge));
            tip.setBackgroundColor(Some(&look.accent.colorWithAlphaComponent(0.14)));
            parts.pad.addSubview(&tip);
            tips.push(tip);
        }
        for (tip, at) in tips.iter().zip(at) {
            tip.setCenter(at);
        }
        parts.says.setHidden(!tips.is_empty());
        // (Its edge lights up under the fingers.)
        let edge = if tips.is_empty() { look.ink.colorWithAlphaComponent(0.42) } else { look.accent.clone() };
        // SAFETY: a plain colour.
        parts.pad.layer().setBorderColor(Some(unsafe { &edge.CGColor() }));
    }
}

/// For a picture: as if the PC had said what is there.
#[cfg(feature = "demo")]
pub fn example() {
    now(|n| (n.open, n.said) = (true, json!({ "views": [{ "id": "1", "name": "Earth", "tv": false, "turns": true }], "on": "pc", "tv": true })));
    shows();
}
