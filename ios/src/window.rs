//! A window of his on this device, as a page of the app's own: the PC (or J.A.I. inside the app) draws it for this very screen and sends
//! what changed in it (`/api/view`), and the fingers work it. Windows opened from one lie over it, and the way back leads there.

use crate::app::{after, mtm, on_main, PARTS};
use crate::screens::{self, face, full, opens_link, text, toast, Look, BODY};
use crate::talking;
use crate::wire::{Heard, Wire};
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyObject, NSObjectProtocol, ProtocolObject};
use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadOnly};
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGBitmapContextCreateImage, CGColorSpace, CGContext, CGImage};
use objc2_foundation::{NSArray, NSData, NSSet};
use objc2_ui_kit::*;
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::ptr::NonNull;
use std::sync::Arc;

/// The picture of the window so far, which what is new is painted into: the line's own, on the line's thread.
struct Sheet {
    on: CFRetained<CGContext>,
    size: (usize, usize),
}
// SAFETY: one thread has it at a time, and a drawing of Apple's may go from thread to thread.
unsafe impl Send for Sheet {}

/// A finished picture on its way to the main thread.
struct Done(CFRetained<CGImage>);
// SAFETY: a picture that nobody changes any more.
unsafe impl Send for Done {}

extern "C-unwind" {
    fn CGBitmapContextCreate(data: *mut std::ffi::c_void, width: usize, height: usize, bits: usize, row: usize, space: *const CGColorSpace, info: u32) -> *mut CGContext;
}

impl Sheet {
    fn new(w: usize, h: usize) -> Option<Self> {
        let space = CGColorSpace::new_device_rgb()?;
        // (Four bytes a dot, the fourth unused: kCGImageAlphaNoneSkipFirst, little end first, as the phone's screen has it.)
        // SAFETY: it finds the room for it itself.
        let on = NonNull::new(unsafe { CGBitmapContextCreate(std::ptr::null_mut(), w, h, 8, w * 4, &*space, 6 | 2 << 12) })?;
        // SAFETY: made just now, and ours.
        Some(Self { on: unsafe { CFRetained::from_raw(on) }, size: (w, h) })
    }
}

/// Six numbers, then a picture: where it goes in one of what size. (Only what changed comes.)
/// (In a pool of its own: this thread paints for as long as the window is open.)
fn painted(data: &[u8], sheet: &mut Option<Sheet>) -> Option<Done> {
    objc2::rc::autoreleasepool(|_| paints(data, sheet))
}

fn paints(data: &[u8], sheet: &mut Option<Sheet>) -> Option<Done> {
    let n: Vec<usize> = data.get(..12)?.chunks_exact(2).map(|b| usize::from(u16::from_le_bytes([b[0], b[1]]))).collect();
    let part = UIImage::imageWithData(&NSData::with_bytes(&data[12..]))?;
    // SAFETY: a picture out of a file has one.
    let part = unsafe { part.CGImage() }?;
    if sheet.as_ref().is_none_or(|sheet| sheet.size != (n[4], n[5])) {
        *sheet = Sheet::new(n[4], n[5]);
    }
    let sheet = sheet.as_ref()?;
    let (w, h) = (CGImage::width(Some(&part)) as f64, CGImage::height(Some(&part)) as f64);
    // (Its own way up is upside down.)
    let place = CGRect::new(CGPoint::new(n[0] as f64, n[5] as f64 - n[1] as f64 - h), CGSize::new(w, h));
    CGContext::draw_image(Some(&sheet.on), place, Some(&part));
    CGBitmapContextCreateImage(Some(&sheet.on)).map(Done)
}

thread_local! {
    /// The one line that all the windows that lie over each other share, and the one on top.
    static WIRE: RefCell<Option<Arc<Wire>>> = const { RefCell::new(None) };
    /// Which line that is: what an earlier one says yet is no longer heard.
    static TURN: Cell<u32> = const { Cell::new(0) };
    static TOP: RefCell<Option<Retained<WindowScreen>>> = const { RefCell::new(None) };
}

fn wire() -> Option<Arc<Wire>> {
    WIRE.with(|w| w.borrow().clone())
}

fn tells(what: &Value) -> bool {
    wire().is_some_and(|wire| wire.tells(what))
}

/// The last word on the line: another one after it would take it back.
fn leaves(to: &str) -> bool {
    let said = tells(&json!({ "leave": to }));
    if let Some(wire) = WIRE.with(|w| w.borrow_mut().take()) {
        after(300, move || wire.shuts());
    }
    said
}

fn top<R>(f: impl FnOnce(&WindowScreen) -> R) -> Option<R> {
    TOP.with(|t| t.borrow().clone()).map(|t| f(&t))
}

/// Opens it over whatever page of the app's own is looked at.
pub fn opens(nav: &UINavigationController, id: &str, title: &str) {
    if top(|t| t.ivars().id == id) == Some(true) {
        return;
    }
    let over = nav.topViewController().is_some_and(|top| top.downcast_ref::<WindowScreen>().is_some());
    nav.pushViewController_animated(&WindowScreen::new(id, title, over), true);
}

/// One of them is looked at.
pub fn stands() -> bool {
    TOP.with(|t| t.borrow().is_some())
}

/// Another page comes: whatever window stands over the one before goes, and the bar is there again.
pub fn closes() {
    top(|t| t.ends(false));
}

/// The app goes behind another one, or comes back: the line stands only while the window is looked at.
pub fn awake(is: bool) {
    if TOP.with(|t| t.borrow().is_none()) {
        return;
    }
    if is {
        reaches();
    } else if let Some(wire) = WIRE.with(|w| w.borrow_mut().take()) {
        wire.shuts();
    }
}

fn reaches() {
    if wire().is_some() {
        return;
    }
    #[cfg(feature = "demo")]
    if crate::demo::part() == "window" {
        return after(1500, || {
            let Some(room) = top(WindowScreen::room) else { return };
            let mut sheet = None;
            for data in crate::demo::drawing(room["w"].as_f64().unwrap_or(0.0) * 2.0, room["h"].as_f64().unwrap_or(0.0) * 2.0) {
                painted(&data, &mut sheet).inspect(|done| _ = top(|t| t.shows(&done.0)));
            }
        });
    }
    let Some(door) = PARTS.get().map(|parts| parts.door.address()) else { return };
    let mine = TURN.with(|t| t.replace(t.get() + 1)) + 1;
    let mut sheet = None;
    let wire = Wire::opens(&door, "/api/view", move |heard| {
        let done = if let Heard::Bytes(data) = &heard { painted(data, &mut sheet) } else { None };
        on_main(move || {
            let done = done;
            if TURN.with(Cell::get) != mine || wire().is_none() {
                return;
            }
            if let Some(done) = &done {
                top(|t| t.shows(&done.0));
            }
            over_it(heard);
        });
    });
    WIRE.with(|w| *w.borrow_mut() = Some(wire));
}

fn over_it(heard: Heard) {
    match heard {
        Heard::Open => _ = top(WindowScreen::asks),
        Heard::Words(j) => {
            if let Some(fields) = j["fields"].as_array() {
                let fields = fields.iter().map(|f| ([0, 1, 2, 3].map(|k| f[k].as_f64().unwrap_or(0.0)), f[4].as_str().unwrap_or("").to_string())).collect();
                top(|t| *t.ivars().slots.borrow_mut() = fields);
            }
            if let Some(title) = j["title"].as_str() {
                top(|t| t.navigationItem().setTitle(Some(&text(title))));
            }
            if let Some(note) = j["note"].as_str() {
                toast(note);
            }
            if let Some(link) = j["link"].as_str() {
                opens_link(link);
            }
            if let Some(words) = j["ask"].as_str() {
                talking::chat(words);
            }
            if let (Some(id), Some(Some(nav))) = (j["view"]["id"].as_str(), top(|t| t.navigationController())) {
                opens(&nav, id, j["view"]["title"].as_str().unwrap_or(""));
            }
            if let Some(words) = j["write"].as_str() {
                screens::writes(words);
            } else if j["over"].is_boolean() && j["over"] == true || j["over"].is_number() {
                // (The one on top is closed; where the PC took them all away, all of them.)
                top(|t| if j["gone"] == true { t.ends(true) } else { t.back() });
            }
        }
        Heard::Bytes(_) => _ = tells(&json!({ "got": 1 })),
        Heard::Shut => {
            WIRE.with(|w| w.borrow_mut().take());
            top(|t| t.says("No connection to the PC"));
            after(1500, || {
                if TOP.with(|t| t.borrow().is_some()) {
                    reaches();
                }
            });
        }
    }
}

/// Since iOS 26 a swipe that begins in the middle of a page leads back too. In a window of his it turns the earth; the one from the
/// edge leads back.
fn swipes_anywhere(nav: &UINavigationController, may: bool) {
    if nav.respondsToSelector(sel!(interactiveContentPopGestureRecognizer)) {
        if let Some(swipe) = nav.interactiveContentPopGestureRecognizer() {
            swipe.setEnabled(may);
        }
    }
}

type Slot = ([f64; 4], String);

pub struct Parts {
    id: String,
    /// It was opened from another window of his, which waits below it.
    over: bool,
    /// The PC has drawn it here before.
    seen: Cell<bool>,
    pane: Retained<Pane>,
    says: Retained<UILabel>,
    /// What is typed into a field of the window goes through this one, which nobody sees.
    field: Retained<UITextField>,
    slots: RefCell<Vec<Slot>>,
    /// The room it was asked for last, and how much larger each of its points is here.
    room: Cell<(i64, i64)>,
    grown: Cell<f64>,
    down: RefCell<Vec<(usize, u32, CGPoint)>>,
    next: Cell<u32>,
    foot: Retained<UIView>,
}

define_class!(
    // SAFETY: a plain view that hears of touches, on the main thread alone.
    #[unsafe(super(UIView))]
    #[thread_kind = MainThreadOnly]
    #[name = "JaiWindowPane"]
    #[ivars = ()]
    pub struct Pane;

    impl Pane {
        #[unsafe(method(touchesBegan:withEvent:))]
        fn begin(&self, touches: &NSSet<UITouch>, _event: Option<&UIEvent>) {
            top(|t| {
                for touch in touches.to_vec() {
                    let name = t.ivars().next.get() + 1;
                    t.ivars().next.set(name);
                    t.ivars().down.borrow_mut().push((&*touch as *const UITouch as usize, name, touch.locationInView(Some(self))));
                }
                t.points();
            });
            // (One that rests says so.)
            after(540, || _ = top(|t| if !t.ivars().down.borrow().is_empty() { t.points() }));
        }
        #[unsafe(method(touchesMoved:withEvent:))]
        fn moves(&self, touches: &NSSet<UITouch>, _event: Option<&UIEvent>) {
            top(|t| {
                for touch in touches.to_vec() {
                    let (which, at) = (&*touch as *const UITouch as usize, touch.locationInView(Some(self)));
                    t.ivars().down.borrow_mut().iter_mut().filter(|(of, ..)| *of == which).for_each(|(_, _, to)| *to = at);
                }
                t.points();
            });
        }
        #[unsafe(method(touchesEnded:withEvent:))]
        fn end(&self, touches: &NSSet<UITouch>, _event: Option<&UIEvent>) {
            self.lifted(touches, true);
        }
        #[unsafe(method(touchesCancelled:withEvent:))]
        fn cancel(&self, touches: &NSSet<UITouch>, _event: Option<&UIEvent>) {
            self.lifted(touches, false);
        }
    }
);

impl Pane {
    fn lifted(&self, touches: &NSSet<UITouch>, tapped: bool) {
        top(|t| {
            for touch in touches.to_vec() {
                let (which, at) = (&*touch as *const UITouch as usize, touch.locationInView(Some(self)));
                t.ivars().down.borrow_mut().retain(|(of, ..)| *of != which);
                if tapped && touch.tapCount() > 0 {
                    t.taps(at);
                }
            }
            t.points();
        });
    }
}

define_class!(
    // SAFETY: one of Apple's pages, asked and answered on the main thread alone.
    #[unsafe(super(UIViewController))]
    #[thread_kind = MainThreadOnly]
    #[name = "JaiWindowScreen"]
    #[ivars = Parts]
    pub struct WindowScreen;

    unsafe impl NSObjectProtocol for WindowScreen {}

    impl WindowScreen {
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
                nav.setNavigationBarHidden_animated(false, animated);
                swipes_anywhere(&nav, false);
            }
            full(true);
            talking::seen(false);
            // (A new one is asked for at once. One that waited below is, once it is really there again: a swipe back may be let go halfway.)
            if !self.ivars().seen.get() {
                self.leads();
            }
        }
        #[unsafe(method(viewDidAppear:))]
        fn came(&self, animated: bool) {
            // SAFETY: as above.
            let _: () = unsafe { msg_send![super(self), viewDidAppear: animated] };
            if let Some(nav) = self.navigationController() {
                swipes_anywhere(&nav, false);
            }
            if top(|t| std::ptr::eq(t, self)) != Some(true) {
                self.leads();
            }
        }
        #[unsafe(method(viewWillDisappear:))]
        fn goes(&self, animated: bool) {
            // SAFETY: as above.
            let _: () = unsafe { msg_send![super(self), viewWillDisappear: animated] };
            if let Some(nav) = self.navigationController() {
                swipes_anywhere(&nav, true);
            }
        }
        #[unsafe(method(viewDidDisappear:))]
        fn went(&self, animated: bool) {
            // SAFETY: as above.
            let _: () = unsafe { msg_send![super(self), viewDidDisappear: animated] };
            // (Another window of his lies over it, or it is closed: and where no other stands there a moment later, the line with it.)
            let me = std::ptr::from_ref(self) as usize;
            on_main(move || {
                if top(|t| std::ptr::from_ref(t) as usize == me) == Some(true) {
                    TOP.with(|t| *t.borrow_mut() = None);
                    leaves("close");
                    full(false);
                }
            });
        }
        #[unsafe(method(toTv:))]
        fn to_tv(&self, _key: Option<&AnyObject>) {
            // (It stays here until the TV has it.)
            toast(if tells(&json!({ "leave": "tv" })) { "One moment" } else { "No connection to the PC" });
        }
        #[unsafe(method(toPc:))]
        fn to_pc(&self, _key: Option<&AnyObject>) {
            if leaves("pc") {
                toast("It is on the PC.");
                self.ends(true);
            } else {
                toast("No connection to the PC");
            }
        }
        #[unsafe(method(rolls:))]
        fn rolls(&self, wheel: &UIPanGestureRecognizer) {
            let pane = Some(&**self.ivars().pane as &UIView);
            let by = wheel.translationInView(pane);
            wheel.setTranslation_inView(CGPoint::new(0.0, 0.0), pane);
            self.turns((by.x, by.y), false, wheel.locationInView(pane));
        }
        #[unsafe(method(pinches:))]
        fn pinches(&self, pinch: &UIPinchGestureRecognizer) {
            // (He takes it as a wheel's way: two hundred points are once e.)
            let by = pinch.scale().max(0.01).ln() * 200.0;
            pinch.setScale(1.0);
            self.turns((0.0, by), true, pinch.locationInView(Some(&**self.ivars().pane as &UIView)));
        }
        #[unsafe(method(typed:))]
        fn typed(&self, field: &UITextField) {
            tells(&json!({ "type": field.text().map(|t| t.to_string()).unwrap_or_default() }));
        }
    }

    unsafe impl UITextFieldDelegate for WindowScreen {
        #[unsafe(method(textFieldShouldReturn:))]
        fn returns(&self, field: &UITextField) -> bool {
            tells(&json!({ "key": "enter" }));
            field.resignFirstResponder();
            true
        }
    }
);

impl WindowScreen {
    fn new(id: &str, title: &str, over: bool) -> Retained<Self> {
        let pane: Allocated<Pane> = Pane::alloc(mtm());
        // SAFETY: Apple's own beginning of a view.
        let pane: Retained<Pane> = unsafe { msg_send![super(pane.set_ivars(())), init] };
        let parts = Parts { id: id.into(), over, seen: Cell::new(false), pane, says: UILabel::new(mtm()), field: UITextField::new(mtm()), slots: RefCell::default(), room: Cell::new((0, 0)), grown: Cell::new(1.0), down: RefCell::default(), next: Cell::new(0), foot: UIView::new(mtm()) };
        let this: Allocated<Self> = Self::alloc(mtm());
        // SAFETY: Apple's own beginning of a page.
        let this: Retained<Self> = unsafe { msg_send![super(this.set_ivars(parts)), init] };
        this.navigationItem().setTitle(Some(&text(title)));
        this.navigationItem().setLargeTitleDisplayMode(UINavigationItemLargeTitleDisplayMode::Never);
        this
    }

    fn stands(&self) {
        let (Some(view), parts, look) = (self.view(), self.ivars(), Look::now()) else { return };
        view.setBackgroundColor(Some(&UIColor::blackColor()));
        parts.pane.setMultipleTouchEnabled(true);
        parts.pane.setClipsToBounds(true);
        parts.says.setTextAlignment(NSTextAlignment::Center);
        // SAFETY: a plain colour, a face, and known messages of a field; this page outlives it, and has these methods.
        unsafe {
            parts.says.setTextColor(Some(&look.muted));
            parts.says.setFont(Some(&face(BODY, 17.0)));
            parts.field.addTarget_action_forControlEvents(Some(self), sel!(typed:), UIControlEvents::EditingChanged);
            let _: () = msg_send![&parts.field, setReturnKeyType: UIReturnKeyType::Go];
            let _: () = msg_send![&parts.field, setAutocorrectionType: UITextAutocorrectionType::No];
            let _: () = msg_send![&parts.field, setAutocapitalizationType: UITextAutocapitalizationType::None];
        }
        // (A mouse's wheel, or two fingers on the trackpad of an iPad's keyboard; the fingers on the glass are the pane's own.)
        // SAFETY: this page outlives its pane, and has these methods.
        unsafe {
            let wheel = UIPanGestureRecognizer::initWithTarget_action(UIPanGestureRecognizer::alloc(mtm()), Some(self), Some(sel!(rolls:)));
            wheel.setAllowedScrollTypesMask(UIScrollTypeMask::All);
            let pinch = UIPinchGestureRecognizer::initWithTarget_action(UIPinchGestureRecognizer::alloc(mtm()), Some(self), Some(sel!(pinches:)));
            for one in [&*wheel as &UIGestureRecognizer, &pinch] {
                one.setAllowedTouchTypes(&NSArray::new());
                parts.pane.addGestureRecognizer(one);
            }
        }
        parts.field.setDelegate(Some(ProtocolObject::from_ref(self)));
        parts.field.setAlpha(0.02);
        self.says("One moment");
        for part in [&*parts.field as &UIView, &parts.pane, &parts.says, &parts.foot] {
            view.addSubview(part);
        }
        parts.foot.setHidden(true);
        parts.foot.setTranslatesAutoresizingMaskIntoConstraints(false);
        let guide = view.keyboardLayoutGuide();
        // (To the very bottom, where no keyboard is: a window of his keeps clear of the line there itself.)
        for one in [
            parts.foot.topAnchor().constraintEqualToAnchor(&guide.topAnchor()),
            parts.foot.leadingAnchor().constraintEqualToAnchor(&view.leadingAnchor()),
            parts.foot.heightAnchor().constraintEqualToConstant(1.0),
            parts.foot.widthAnchor().constraintEqualToConstant(1.0),
        ] {
            one.setActive(true);
        }
        // SAFETY: this page outlives its keys, and has these methods.
        let key = |icon: &str, name: &str, does| unsafe {
            let key = UIBarButtonItem::initWithImage_style_target_action(UIBarButtonItem::alloc(mtm()), UIImage::systemImageNamed(&text(icon)).as_deref(), UIBarButtonItemStyle::Plain, Some(self), Some(does));
            let _: () = msg_send![&key, setAccessibilityLabel: &*text(name)];
            key
        };
        let keys = [key("desktopcomputer", "To the PC", sel!(toPc:)), key("tv", "To the TV", sel!(toTv:))];
        self.navigationItem().setRightBarButtonItems(Some(&NSArray::from_retained_slice(&keys)));
    }

    fn says(&self, what: &str) {
        self.ivars().says.setText(Some(&text(what)));
    }

    fn lays(&self) {
        let (Some(view), parts) = (self.view(), self.ivars()) else { return };
        let (all, free) = (view.frame().size, view.window().map_or(view.safeAreaInsets(), |w| w.safeAreaInsets()));
        // (The bar with its title lies over the page: below it the window begins.)
        let top_ = view.safeAreaInsets().top;
        let bottom = parts.foot.frame().origin.y.min(all.height - free.bottom);
        let size = CGSize::new(all.width - free.left - free.right, (bottom - top_).max(0.0));
        parts.pane.setFrame(CGRect::new(CGPoint::new(free.left, top_), size));
        parts.says.setFrame(CGRect::new(CGPoint::new(20.0, top_ + size.height / 2.0 - 20.0), CGSize::new(all.width - 40.0, 40.0)));
        parts.field.setFrame(CGRect::new(CGPoint::new(0.0, top_), CGSize::new(40.0, 30.0)));
        if size.width < 1.0 || size.height < 1.0 {
            return;
        }
        // (He draws 1600 points at most: on a larger screen each of them is a little larger.)
        let grown = (size.width / 1600.0).max(size.height / 1600.0).max(1.0);
        parts.grown.set(grown);
        let room = ((size.width / grown).round() as i64, (size.height / grown).round() as i64);
        if parts.room.replace(room) != room && top(|t| std::ptr::eq(t, self)) == Some(true) && parts.seen.get() {
            tells(&self.room());
        }
    }

    fn room(&self) -> Value {
        let (w, h) = self.ivars().room.get();
        let sharp = self.view().and_then(|v| v.window()).map_or(3.0, |w| w.screen().scale());
        json!({ "w": w, "h": h, "dpr": (sharp * self.ivars().grown.get()).min(3.0), "at": screens::at() })
    }

    /// This is the window one looks at from here on.
    fn leads(&self) {
        TOP.with(|t| *t.borrow_mut() = Some(objc2::Message::retain(self)));
        if wire().is_some() { self.asks() } else { reaches() }
    }

    /// The PC is to draw this one now.
    fn asks(&self) {
        if let Some(view) = self.view() {
            view.layoutIfNeeded();
        }
        let parts = self.ivars();
        let mut what = self.room();
        (what["open"], what["over"], what["again"]) = (json!(parts.id), json!(parts.over && !parts.seen.get()), json!(parts.seen.get()));
        tells(&what);
        parts.seen.set(true);
    }

    fn shows(&self, done: &CGImage) {
        // SAFETY: a picture is what a layer shows.
        unsafe { self.ivars().pane.layer().setContents(Some(&*std::ptr::from_ref(done).cast::<AnyObject>())) };
        if self.ivars().says.text().is_some() {
            self.ivars().says.setText(None);
        }
    }

    /// Where the fingers are, in the window's own points.
    fn points(&self) {
        let grown = self.ivars().grown.get();
        let tenth = |v: f64| (10.0 * v / grown).round() / 10.0;
        let all: Vec<Value> = self.ivars().down.borrow().iter().map(|(_, name, at)| json!([name, tenth(at.x), tenth(at.y)])).collect();
        tells(&json!({ "t": crate::wire::moment(), "f": all }));
    }

    fn turns(&self, by: (f64, f64), pinch: bool, at: CGPoint) {
        let grown = self.ivars().grown.get();
        tells(&json!({ "wheel": [by.0 / grown, by.1 / grown], "pinch": pinch, "over": [at.x / grown, at.y / grown] }));
    }

    /// A tap on a field of the window brings the keyboard, and one beside it takes it away.
    fn taps(&self, at: CGPoint) {
        let parts = self.ivars();
        let (x, y) = (at.x / parts.grown.get(), at.y / parts.grown.get());
        let slot = parts.slots.borrow().iter().find(|([a, b, w, h], _)| x >= *a && x <= a + w && y >= *b && y <= b + h).map(|(_, is)| is.clone());
        match slot {
            Some(is) => {
                parts.field.setText(Some(&text(&is)));
                parts.field.becomeFirstResponder();
            }
            None => _ = parts.field.resignFirstResponder(),
        }
    }

    fn back(&self) {
        if let Some(nav) = self.navigationController() {
            nav.popViewControllerAnimated(true);
        }
    }

    /// Away with it, and with all the windows below it.
    fn ends(&self, glides: bool) {
        let Some(nav) = self.navigationController() else { return };
        let below = nav.viewControllers().to_vec().into_iter().rev().find(|one| one.downcast_ref::<WindowScreen>().is_none());
        if let Some(below) = below {
            nav.popToViewController_animated(&below, glides);
        }
    }
}
