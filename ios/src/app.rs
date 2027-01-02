//! The app on the phone: one window with J.A.I.'s page (`door` serves it, `hub` is what it can do besides), and what the
//! phone's own frameworks do for it. All of UIKit runs on the main thread.

use crate::actions::{self, Action, Native, Plan};
use crate::door::Door;
use crate::hub::{Done, Home, Hub, Phone};
use crate::line::{Keeper, Places};
use crate::pair::{self, Link, Pairing};
use crate::sound::Sound;
use crate::{device, screens, sign};
use block2::{DynBlock, RcBlock};
use dispatch2::{DispatchQueue, DispatchTime};
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyObject, Bool, ProtocolObject};
use objc2::{define_class, msg_send, sel, ClassType, MainThreadMarker, MainThreadOnly, Message};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_location::{CLAuthorizationStatus, CLLocation, CLLocationManager, CLLocationManagerDelegate};
use objc2_foundation::{NSArray, NSAttributedString, NSBundle, NSData, NSDictionary, NSError, NSFileManager, NSObject, NSObjectProtocol, NSString, NSURL, NSUserDefaults};
use objc2_ui_kit::{
    NSDirectionalEdgeInsets, NSDirectionalRectEdge, NSFontAttributeName, NSObjectUIAccessibility, UIAccessibilityTraitButton, UIAccessibilityTraitSelected, UIAlertAction, UIAlertActionStyle, UIAlertController, UIAlertControllerStyle, UIApplication, UIApplicationDelegate,
    UIApplicationLaunchOptionsKey, UIApplicationOpenURLOptionsKey, UIApplicationShortcutItem, UIApplicationState, UIButton, UIButtonConfiguration, UIColor, UIControlEvents, UIDevice, UIFont,
    UIFontWeightMedium, UIImage, UIImageSymbolConfiguration, UIImageSymbolWeight, UIScreen, UITabBar, UITabBarDelegate, UITabBarItem,
    UIView, UIViewAnimationOptions, UIViewAutoresizing, UIViewController, UIVisualEffectView, UIWindow,
};
use objc2_user_notifications::{UNNotification, UNNotificationPresentationOptions, UNNotificationResponse, UNUserNotificationCenter, UNUserNotificationCenterDelegate};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::ptr::NonNull;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

pub fn on_main(f: impl FnOnce() + Send + 'static) {
    DispatchQueue::main().exec_async(f);
}

pub fn after(ms: u64, f: impl FnOnce() + Send + 'static) {
    if let Ok(t) = DispatchTime::try_from(Duration::from_millis(ms)) {
        let _ = DispatchQueue::main().after(t, f);
    }
}

/// Asks the main thread something and waits (never on the main thread itself).
pub(crate) fn ask_main<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (tx, rx) = std::sync::mpsc::channel();
    on_main(move || {
        let _ = tx.send(f());
    });
    rx.recv_timeout(Duration::from_secs(10)).ok()
}

// ---- what outlasts the app ----

/// The key of whoever logged in lies in the phone's keychain, the rest among the app's settings.
pub(crate) struct Drawer;

mod keychain {
    use super::{AnyObject, NSData, NSDictionary, NSString};
    use objc2::rc::Retained;
    use objc2::Message;

    #[link(name = "Security", kind = "framework")]
    extern "C" {
        static kSecClass: &'static NSString;
        static kSecClassGenericPassword: &'static NSString;
        static kSecAttrService: &'static NSString;
        static kSecAttrAccount: &'static NSString;
        static kSecAttrAccessible: &'static NSString;
        static kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly: &'static NSString;
        static kSecValueData: &'static NSString;
        static kSecReturnData: &'static NSString;
        fn SecItemAdd(what: *const AnyObject, out: *mut *mut AnyObject) -> i32;
        fn SecItemDelete(what: *const AnyObject) -> i32;
        fn SecItemCopyMatching(what: *const AnyObject, out: *mut *mut AnyObject) -> i32;
    }

    /// (Each of these is one of Apple's strings, and a dictionary of them is what its keychain reads.)
    unsafe fn about(name: &str, more: &[(&NSString, &AnyObject)]) -> Retained<NSDictionary<NSString, AnyObject>> {
        let (service, account) = (NSString::from_str("io.github.jaykaey.jai"), NSString::from_str(name));
        let mut keys: Vec<&NSString> = vec![kSecClass, kSecAttrService, kSecAttrAccount];
        let mut values: Vec<&AnyObject> = vec![kSecClassGenericPassword.as_ref(), service.as_ref(), account.as_ref()];
        for (key, value) in more {
            keys.push(key);
            values.push(value);
        }
        NSDictionary::from_slices(&keys, &values)
    }

    pub fn read(name: &str) -> Option<String> {
        // SAFETY: what comes back is the bytes that were put there, owned by us.
        unsafe {
            let yes = objc2_foundation::NSNumber::new_bool(true);
            let (what, mut out) = (about(name, &[(kSecReturnData, yes.as_ref())]), std::ptr::null_mut());
            if SecItemCopyMatching(Retained::as_ptr(&what).cast(), &mut out) != 0 {
                return None;
            }
            let data: Retained<NSData> = Retained::from_raw(out.cast())?;
            String::from_utf8(data.to_vec()).ok()
        }
    }

    pub fn keep(name: &str, value: &str) {
        // SAFETY: as above. (Where it was there already, it goes first.)
        unsafe {
            SecItemDelete(Retained::as_ptr(&about(name, &[])).cast());
            if !value.is_empty() {
                let data = NSData::with_bytes(value.as_bytes()).retain();
                // (Also while the phone is locked: he goes on listening then.)
                let what = about(name, &[(kSecValueData, data.as_ref()), (kSecAttrAccessible, kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly.as_ref())]);
                SecItemAdd(Retained::as_ptr(&what).cast(), std::ptr::null_mut());
            }
        }
    }
}

impl Keeper for Drawer {
    fn read(&self, what: &str) -> Option<String> {
        if what == "key" {
            // (A simulator has no keychain for an app without Apple's papers.)
            #[cfg(feature = "demo")]
            if crate::demo::part() != "gate" {
                return Some("demo".into());
            }
            return keychain::read(what);
        }
        NSUserDefaults::standardUserDefaults().stringForKey(&NSString::from_str(what)).map(|s| s.to_string())
    }
    fn keep(&self, what: &str, value: &str) {
        if what == "key" {
            return keychain::keep(what, value);
        }
        // SAFETY: a string is what the settings may hold.
        unsafe { NSUserDefaults::standardUserDefaults().setObject_forKey(Some(&NSString::from_str(value)), &NSString::from_str(what)) };
    }
}

// ---- the one screen ----

struct App {
    window: Retained<UIWindow>,
    glass: Glass,
    delegate: Retained<Delegate>,
    manager: Option<Retained<CLLocationManager>>,
    locate: Option<Done>,
    /// His page wants to know where the phone is.
    follows: bool,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}
pub struct Parts {
    pub places: Arc<Places>,
    pub hub: Arc<Hub>,
    pub door: Arc<Door>,
    pub sound: Arc<Sound>,
}
pub static PARTS: OnceLock<Parts> = OnceLock::new();

fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}

pub fn mtm() -> MainThreadMarker {
    MainThreadMarker::new().expect("on the main thread")
}

pub(crate) fn in_front() -> bool {
    UIApplication::sharedApplication(mtm()).applicationState() == UIApplicationState::Active
}

/// The PC is there, and its sound is played here, or paused.
pub(crate) fn hears_the_pc() -> bool {
    PARTS.get().is_some_and(|parts| parts.sound.is_radio() && !parts.places.is_inside())
}

/// What else plays on the phone falls silent: this app has the sound alone for a moment.
pub(crate) fn takes_the_sound() -> bool {
    PARTS.get().is_some_and(|parts| parts.sound.silences())
}

/// What the PC wrote into the app when it put it here: where it is, and which of Sir's phones this is ("id").
fn brought() -> Value {
    std::env::current_exe().ok().and_then(|at| std::fs::read(at.with_file_name("pc.json")).ok()).and_then(|file| serde_json::from_slice(&file).ok()).unwrap_or_default()
}

fn knows(places: &Places, pc: &Pairing) {
    places.told((!pc.home.is_empty()).then_some((&pc.home, &pc.print)), (!pc.world.is_empty()).then_some(pc.world.as_str()));
}

/// The bar at the bottom: the phone's own. From iOS 26 on it is of Liquid Glass and floats over the page, by itself, in an app
/// that was built with Apple's tools of that time (`ios.yml`); an older phone draws its older bar. On an iPad, and on a phone held
/// sideways, the same keys stand one above another at the left side, on a rail of the same glass.
struct Glass {
    bar: Retained<UITabBar>,
    rail: Retained<UIVisualEffectView>,
    /// What lies behind the key of the rail one is at.
    mark: Retained<UIView>,
    buttons: Vec<Retained<UIButton>>,
    /// The names of its keys, in their order.
    keys: Vec<&'static str>,
    /// Whether the bar stands there now, or the rail.
    stands: (bool, bool),
    /// A window of his has the whole screen.
    away: bool,
}

/// A window of his has the whole screen: the bar and the rail step back meanwhile.
pub fn full(is: bool) {
    with(|a| {
        a.glass.away = is;
        let (bar, rail) = (a.glass.bar.clone(), a.glass.rail.clone());
        let [low, side] = [a.glass.stands.0, a.glass.stands.1].map(|stands| if !is && stands { 1.0 } else { 0.0 });
        UIView::animateWithDuration_animations(
            0.25,
            &RcBlock::new(move || {
                bar.setAlpha(low);
                rail.setAlpha(side);
            }),
            mtm(),
        );
    });
}

/// How wide the rail is, how far from the edge, and how far its keys keep from its own.
const RAIL: (f64, f64, f64) = (76.0, 10.0, 6.0);

/// Apple's drawing nearest to his, for a key of the bar.
fn drawing(key: &str) -> Option<Retained<UIImage>> {
    UIImage::systemImageNamed(&NSString::from_str(match key {
        "talk" => "dot.radiowaves.left.and.right",
        "touch" => "arrow.up.and.down.and.arrow.left.and.right",
        "control" => "slider.vertical.3",
        "alarm" => "alarm",
        _ => "line.3.horizontal",
    }))
}

/// A key of the rail as it stands: its drawing above its name.
fn face(key: &str, title: &str, colour: &UIColor) -> Retained<UIButtonConfiguration> {
    let face = UIButtonConfiguration::plainButtonConfiguration(mtm());
    face.setImage(drawing(key).as_deref());
    face.setPreferredSymbolConfigurationForImage(Some(&UIImageSymbolConfiguration::configurationWithPointSize_weight(21.0, UIImageSymbolWeight::Regular)));
    face.setImagePlacement(NSDirectionalRectEdge::Top);
    face.setImagePadding(5.0);
    face.setContentInsets(NSDirectionalEdgeInsets { top: 4.0, leading: 0.0, bottom: 4.0, trailing: 0.0 });
    // SAFETY: a font is what this name stands for.
    let title = unsafe {
        let font: Retained<AnyObject> = Retained::cast_unchecked(UIFont::systemFontOfSize_weight(11.0, UIFontWeightMedium));
        NSAttributedString::new_with_attributes(&NSString::from_str(title), &NSDictionary::from_retained_objects(&[NSFontAttributeName], &[font]))
    };
    face.setAttributedTitle(Some(&title));
    face.setBaseForegroundColor(Some(colour));
    face
}

impl Glass {
    fn new(delegate: &Delegate, over: &UIView) -> Self {
        let bar = UITabBar::new(mtm());
        bar.setDelegate(Some(ProtocolObject::from_ref(delegate)));
        bar.setAutoresizingMask(UIViewAutoresizing::FlexibleWidth | UIViewAutoresizing::FlexibleTopMargin);
        bar.setAlpha(0.0);
        over.addSubview(&bar);
        let rail = screens::pane(RAIL.0 / 2.0);
        rail.setAlpha(0.0);
        over.addSubview(&rail);
        let mark = UIView::new(mtm());
        mark.setBackgroundColor(Some(&UIColor::colorWithWhite_alpha(0.0, 0.5)));
        mark.layer().setCornerRadius(RAIL.0 / 2.0 - RAIL.2);
        mark.setUserInteractionEnabled(false);
        rail.contentView().addSubview(&mark);
        Self { bar, rail, mark, buttons: Vec::new(), keys: Vec::new(), stands: (false, false), away: false }
    }

    /// These keys (their names, and what stands on them), the one one is at lit (None: nothing of it shows), in a bar at the bottom
    /// or a rail at the side. How much of the left and of the bottom it takes.
    fn set(&mut self, delegate: &Delegate, keys: &[(&'static str, &'static str)], at: Option<&'static str>, side: bool, tint: &UIColor) -> (f64, f64) {
        let names: Vec<&str> = keys.iter().map(|(key, _)| *key).collect();
        if names != self.keys {
            let items: Vec<Retained<UITabBarItem>> = keys
                .iter()
                .enumerate()
                .map(|(n, (key, title))| UITabBarItem::initWithTitle_image_tag(UITabBarItem::alloc(mtm()), Some(&NSString::from_str(title)), drawing(key).as_deref(), n as isize))
                .collect();
            self.bar.setItems(Some(&NSArray::from_retained_slice(&items)));
            self.buttons.drain(..).for_each(|button| button.removeFromSuperview());
            for (n, (key, title)) in keys.iter().enumerate() {
                let button = UIButton::buttonWithConfiguration_primaryAction(&face(key, title, &UIColor::labelColor()), None);
                button.setTag(n as isize);
                button.setPointerInteractionEnabled(true);
                // SAFETY: the delegate lives as long as the app, and has this method.
                unsafe { button.addTarget_action_forControlEvents(Some(delegate), sel!(railKey:), UIControlEvents::TouchUpInside) };
                self.rail.contentView().addSubview(&button);
                self.buttons.push(button);
            }
            self.keys = names;
        }
        let at = at.and_then(|at| self.keys.iter().position(|key| *key == at));
        if let Some(item) = at.and_then(|n| self.bar.items()?.iter().nth(n)) {
            if self.bar.selectedItem().is_none_or(|now| now.tag() != item.tag()) {
                self.bar.setSelectedItem(Some(&item));
            }
        }
        // SAFETY: a plain colour.
        unsafe { self.bar.setTintColor(Some(tint)) };
        self.stands = (at.is_some() && !side, at.is_some() && side);
        let Some(over) = self.bar.superview() else { return (0.0, 0.0) };
        let (all, free) = (over.bounds(), over.safeAreaInsets().bottom);
        let tall = self.bar.sizeThatFits(all.size).height.max(49.0 + free);
        self.bar.setFrame(CGRect::new(CGPoint::new(0.0, all.size.height - tall), CGSize::new(all.size.width, tall)));
        let (bar, alpha) = (self.bar.clone(), if self.stands.0 && !self.away { 1.0 } else { 0.0 });
        UIView::animateWithDuration_animations(0.2, &RcBlock::new(move || bar.setAlpha(alpha)), mtm());
        self.stand(over, at.filter(|_| side), tint);
        (if self.stands.1 { RAIL.0 + 2.0 * RAIL.1 } else { 0.0 }, if self.stands.0 { tall - free } else { 0.0 })
    }

    /// The rail, in the middle of the left side, clear of his orb above it.
    fn stand(&self, over: Retained<UIView>, at: Option<usize>, tint: &UIColor) {
        let (rail, alpha, stood) = (self.rail.clone(), if at.is_some() && !self.away { 1.0 } else { 0.0 }, self.rail.alpha() > 0.0);
        UIView::animateWithDuration_animations(0.2, &RcBlock::new(move || rail.setAlpha(alpha)), mtm());
        let Some(at) = at else { return };
        let (all, free, (wide, off, rim)) = (over.bounds().size, over.safeAreaInsets(), RAIL);
        let each = ((all.height - free.top - free.bottom - 150.0) / self.buttons.len() as f64).clamp(50.0, 78.0);
        let tall = each * self.buttons.len() as f64 + 2.0 * rim;
        self.rail.setFrame(CGRect::new(CGPoint::new(free.left + off, ((all.height - tall) / 2.0).round()), CGSize::new(wide, tall)));
        let place = |n: usize| CGRect::new(CGPoint::new(rim, rim + each * n as f64), CGSize::new(wide - 2.0 * rim, each));
        let plain = UIColor::labelColor();
        for (n, button) in self.buttons.iter().enumerate() {
            button.setFrame(place(n));
            // (Said to whoever has the screen read out. A key that is "selected" Apple would paint blue.)
            // SAFETY: two of Apple's own constants.
            button.setAccessibilityTraits(unsafe { if n == at { UIAccessibilityTraitButton | UIAccessibilityTraitSelected } else { UIAccessibilityTraitButton } }, mtm());
            if let Some(face) = button.configuration() {
                face.setBaseForegroundColor(Some(if n == at { tint } else { &plain }));
                button.setConfiguration(Some(&face));
            }
        }
        // (It glides from key to key; as the rail comes up it stands there already.)
        let (mark, to) = (self.mark.clone(), place(at));
        if !stood {
            mark.setFrame(to);
        } else {
            UIView::animateWithDuration_delay_usingSpringWithDamping_initialSpringVelocity_options_animations_completion(0.45, 0.0, 0.78, 0.0, UIViewAnimationOptions::AllowUserInteraction, &RcBlock::new(move || mark.setFrame(to)), None, mtm());
        }
    }
}

/// The bar or the rail as it is to stand now (`Glass::set`).
pub fn bar(keys: &[(&'static str, &'static str)], at: Option<&'static str>, side: bool, tint: &UIColor) -> Option<(f64, f64)> {
    with(|a| {
        let delegate = a.delegate.clone();
        a.glass.set(&delegate, keys, at, side, tint)
    })
}

/// What the app keeps for its next start.
pub fn kept(what: &str) -> Option<String> {
    Drawer.read(what)
}

pub fn keeps(what: &str, is: &str) {
    Drawer.keep(what, is);
}

/// Where the device is, from now on, for as long as the app is looked at, or no longer. (It asks Sir for that the first time.)
pub fn follows(is: bool) {
    with(|a| {
        a.follows = is;
        if let Some(m) = a.manager.as_ref().filter(|_| !is) {
            // SAFETY: as in `locate`.
            unsafe { m.stopUpdatingLocation() };
        }
    });
    if is {
        locate(None);
    }
}

/// What the PC plays sounds on this device, or no longer.
pub fn listens(on: bool) {
    if let Some(parts) = PARTS.get() {
        parts.sound.listens(on);
        parts.hub.radio_is(on);
    }
}

/// The app's own door stands open. (The system may have taken it away while the app slept.)
pub fn opens_again() {
    if let Some(parts) = PARTS.get().filter(|parts| !parts.door.stands()) {
        parts.door.again();
    }
}

/// Sir pauses the PC's sound here, or goes on (None: the other way than it stands on the lock screen). Whether it is paused then.
pub fn holds(is: Option<bool>) -> bool {
    PARTS.get().is_some_and(|parts| parts.sound.holds(is))
}

define_class!(
    // SAFETY: a plain page that says when it was laid out anew, on the main thread alone.
    #[unsafe(super(UIViewController))]
    #[thread_kind = MainThreadOnly]
    #[name = "JaiRoot"]
    #[ivars = ()]
    struct Root;

    impl Root {
        #[unsafe(method(viewDidLayoutSubviews))]
        fn is_laid(&self) {
            // SAFETY: Apple's own part of it.
            let _: () = unsafe { msg_send![super(self), viewDidLayoutSubviews] };
            screens::laid();
        }
    }
);

fn build(delegate: &Delegate) {
    let mtm = mtm();
    let screen = UIScreen::mainScreen(mtm).bounds();
    let window = UIWindow::initWithFrame(UIWindow::alloc(mtm), screen);
    let root: Allocated<Root> = Root::alloc(mtm);
    // SAFETY: Apple's own beginning of a page.
    let root: Retained<Root> = unsafe { msg_send![super(root.set_ivars(())), init] };
    let Some(view) = root.view() else { return };
    view.setBackgroundColor(Some(&UIColor::blackColor()));
    let glass = Glass::new(delegate, &view);
    screens::build(&root, &glass.bar, ends().unwrap_or(0));
    window.setBackgroundColor(Some(&UIColor::blackColor()));
    window.setRootViewController(Some(&root));
    window.makeKeyAndVisible();
    APP.with(|a| *a.borrow_mut() = Some(App { window, glass, delegate: delegate.retain(), manager: None, locate: None, follows: false }));
    UNUserNotificationCenter::currentNotificationCenter().setDelegate(Some(ProtocolObject::from_ref(delegate)));

    let places = Places::new(Box::new(Drawer));
    let pc = brought();
    let of = |name: &str| pc[name].as_str().unwrap_or("");
    if let Some(pc) = Pairing::of(of("home"), of("print"), of("world")).filter(|_| !places.known()) {
        knows(&places, &pc);
    }
    #[cfg(feature = "inside")]
    match starts_that_failed() {
        // (Twice in a row he ended the app with his start: it goes on without him until its next version.)
        2.. => Drawer.keep("ended", "J.A.I. could not start inside the app, twice"),
        _ => places.has_inside(himself()),
    }
    // (A PC that answers nowhere, for the trial of him inside: an address nobody has.)
    #[cfg(all(feature = "demo", feature = "inside"))]
    if crate::demo::part().starts_with("inside") {
        places.told(Some(("https://192.0.2.1:8443", &"0".repeat(64))), None);
    }
    let (hub, sound) = (Hub::new(Arc::clone(&places), Arc::new(Drawer)), Sound::new());
    sound.for_hub(Arc::clone(&hub));
    #[cfg(feature = "inside")]
    {
        hub.takes_along(his_home().join("taken_along.bin"));
        sound.speaks_inside();
    }
    let Ok(door) = Door::open(made_up(), Arc::clone(&places), Arc::new(Home(Arc::clone(&hub)))) else { return };
    hub.on(Box::new(Me { sound: Arc::clone(&sound) }));
    let known = !places.key().is_empty();
    let _ = PARTS.set(Parts { places, hub, door, sound });
    crate::alarms::hears();
    // (The app opens where he is talked to.)
    on_main(move || screens::begins(known));
    watch_the_way();
    // (Each of these asks Sir for a right the first time: one after the other, and none before he is logged in.)
    if known {
        warn_before_the_end();
    }
    // (For a picture: one of the app's own pages.)
    #[cfg(feature = "demo")]
    if let Some(own) = crate::demo::own() {
        after(3000, || screens::opens(own));
    }
    #[cfg(feature = "demo")]
    match crate::demo::part().as_str() {
        "said" => after(3000, crate::talking::example),
        "writes" => after(3000, || crate::talking::write("Add milk to my shopping list")),
        "empty" => after(3000, || crate::talking::write("")),
        "hands" => after(3000, || crate::talking::frees(true)),
        "touch" => after(3000, || {
            screens::goes("touch");
            crate::touching::example();
        }),
        "control" => after(3000, || screens::goes("control")),
        "music" => after(3000, || screens::control(crate::pages::Part::Music)),
        "windows" => after(3000, || screens::control(crate::pages::Part::Windows)),
        "window" => {
            after(3000, || screens::control(crate::pages::Part::Windows));
            after(4000, || screens::window("earth", "Earth"));
        }
        "tv" => after(3000, || screens::control(crate::pages::Part::Tv)),
        "pc" => after(3000, || screens::control(crate::pages::Part::Pc)),
        "widgets" => after(3000, || screens::control(crate::pages::Part::Widgets)),
        "more" => after(3000, || screens::goes("more")),
        "alarm" | "rings" => after(3000, || screens::goes("alarm")),
        "night" => keeps("night_trial", "http://127.0.0.1:8099"),
        "timers" => {
            let now = crate::alarms::now();
            let timer = |id: &str, name: &str, long: u64, left: u64, rests: bool| crate::alarms::Timer { id: id.into(), name: name.into(), long, ends: now + left * 1000, rests: rests.then_some(left * 1000) };
            keeps("timers", &crate::alarms::written(&[timer("p", "Pizza", 720, 513, false), timer("t", "", 300, 128, true)]));
            after(3000, || screens::alarm_example("timers"));
        }
        "one-alarm" => after(3000, || screens::alarm_example("one")),
        "tones" => after(3000, || screens::alarm_example("tones")),
        "adaptive" => after(3000, || screens::alarm_example("adaptive")),
        _ => {}
    }
    // (For a picture: a touch on the third key of the bar.)
    #[cfg(feature = "demo")]
    if crate::demo::part() == "touched" {
        after(3000, || {
            let touched = with(|a| Some((a.delegate.clone(), a.glass.bar.clone(), a.glass.bar.items()?.iter().nth(2)?, a.glass.rail.alpha() > 0.0, a.glass.buttons.get(2)?.clone()))).flatten();
            if let Some((delegate, bar, item, side, button)) = touched {
                if side {
                    button.sendActionsForControlEvents(UIControlEvents::TouchUpInside);
                    return;
                }
                bar.setSelectedItem(Some(&item));
                delegate.tabBar_didSelectItem(&bar, &item);
            }
        });
    }
}

/// J.A.I. inside the app, in a folder of his own: started the first time the PC answers nowhere, and he stays.
#[cfg(feature = "inside")]
fn himself() -> crate::line::Inside {
    const PORT: u16 = 18_744;
    let key = if cfg!(feature = "demo") { Some("a-key-for-the-pictures".to_string()) } else { keychain::read("inside") }.unwrap_or_else(|| {
        let key = made_up();
        keychain::keep("inside", &key);
        key
    });
    let his = key.clone();
    let start = move || {
        let (key, home) = (his.clone(), his_home());
        Drawer.keep("starts", &format!("{} {}", env!("CARGO_PKG_VERSION"), starts_that_failed() + 1));
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(40));
            Drawer.keep("starts", "");
        });
        let brought = std::env::current_exe().unwrap_or_default().with_file_name("Frameworks");
        let _ = std::thread::Builder::new().name("jai".into()).stack_size(16 * 1024 * 1024).spawn(move || {
            if let Err(why) = jai::inside(&home, &brought, PORT, &key) {
                eprintln!("J.A.I. did not start inside the app: {why}");
            }
        });
    };
    crate::line::Inside { port: PORT, key, start: Box::new(start) }
}

/// How often in a row this version of the app ended while he started inside it.
#[cfg(feature = "inside")]
fn starts_that_failed() -> u32 {
    let kept = Drawer.read("starts").unwrap_or_default();
    kept.split_once(' ').filter(|(version, _)| *version == env!("CARGO_PKG_VERSION")).and_then(|(_, count)| count.parse().ok()).unwrap_or(0)
}

/// Where J.A.I. inside the app lives, and what he takes along from the PC.
#[cfg(feature = "inside")]
fn his_home() -> std::path::PathBuf {
    let home = std::env::temp_dir().with_file_name("Library").join("Application Support").join("JAI");
    let _ = std::fs::create_dir_all(&home);
    // (Two gigabytes the PC has as well: they don't go into Sir's iCloud.)
    let url = NSURL::fileURLWithPath(&NSString::from_str(&home.to_string_lossy()));
    // SAFETY: a folder of this app's own, and Apple's name for that wish.
    let _ = unsafe { url.setResourceValue_forKey_error(Some(&objc2_foundation::NSNumber::new_bool(true)), objc2_foundation::NSURLIsExcludedFromBackupKey) };
    home
}

/// Sixteen bytes nobody can guess.
fn made_up() -> String {
    let mut pass = [0u8; 16];
    let _ = ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut pass);
    pass.iter().map(|b| format!("{b:02x}")).collect()
}

/// Tells the line when the phone is in another network, or in none.
fn watch_the_way() {
    #[link(name = "Network", kind = "framework")]
    extern "C" {
        fn nw_path_monitor_create() -> *mut AnyObject;
        fn nw_path_monitor_set_update_handler(monitor: *mut AnyObject, handler: &DynBlock<dyn Fn(*mut AnyObject)>);
        fn nw_path_monitor_set_queue(monitor: *mut AnyObject, queue: &DispatchQueue);
        fn nw_path_monitor_start(monitor: *mut AnyObject);
        fn nw_path_get_status(path: *mut AnyObject) -> i32;
    }
    let block = RcBlock::new(|path: *mut AnyObject| {
        // SAFETY: the path the phone gives with its word. (1: it leads somewhere.)
        crate::player::way_is(unsafe { nw_path_get_status(path) } == 1);
        if let Some(parts) = PARTS.get() {
            parts.places.moved();
        }
    });
    // SAFETY: Apple's monitor, which lives as long as the app; it copies the block.
    unsafe {
        let monitor = nw_path_monitor_create();
        nw_path_monitor_set_update_handler(monitor, &block);
        nw_path_monitor_set_queue(monitor, DispatchQueue::main());
        nw_path_monitor_start(monitor);
    }
}

/// Until when the signature holds: by the app's own, or by the one his PC put beside it since.
fn ends() -> Option<i64> {
    sign::installed().max(Drawer.read("until").and_then(|until| until.parse().ok()))
}

/// An Apple ID that pays nothing signs the app for seven days, and his PC renews that by itself at home. Where it could not
/// for so long, the phone says so a day before.
pub fn warn_before_the_end() {
    let (Some(at), Ok(now)) = (ends(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)) else { return };
    let wait = at - 86_400 - now.as_secs() as i64;
    if wait > 60 {
        device::notify("J.A.I. stops tomorrow", "Your PC could not renew the app. At home with the PC on, it does that by itself.", wait as f64, "jai-expiry", Box::new(|_, _| {}));
    }
}

// ---- what the phone does for the hub ----

struct Me {
    sound: Arc<Sound>,
}

/// What an app may do here that Apple tells nobody of, for the PC's log: how many of its own tones open, folder by folder, and whether the
/// phone wakes the app at times; and whether the app and its widget have a folder in common. (His alarm is to ring with those tones, to move
/// while the app is closed, and to stand on the lock screen.)
fn may() -> String {
    static TONES: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let tones = TONES.get_or_init(|| {
        let of = |folder: &str| match std::fs::read_dir(folder) {
            Ok(all) => {
                let all: Vec<_> = all.flatten().map(|file| std::fs::File::open(file.path()).is_ok()).collect();
                format!("{folder}: {} of {} tones open", all.iter().filter(|opens| **opens).count(), all.len())
            }
            Err(why) => format!("{folder}: {why}; by its name {}", std::fs::File::open(format!("{folder}/Radar.m4r")).map_or_else(|why| why.to_string(), |_| "it opens".into())),
        };
        ["/Library/Ringtones", "/System/Library/PrivateFrameworks/ToneLibrary.framework/AlarmWakeUpRingtones", "/System/Library/Audio/UISounds/New"].map(of).join(", ")
    });
    let shared = |id: objc2::rc::Retained<NSString>| NSFileManager::defaultManager().containerURLForSecurityApplicationGroupIdentifier(&NSString::from_str(&format!("group.{id}")));
    let folder = NSBundle::mainBundle().bundleIdentifier().and_then(shared).is_some();
    format!("{tones}; woken at times: {}; a folder for the widget: {}", UIApplication::sharedApplication(mtm()).backgroundRefreshStatus().0, if folder { "yes" } else { "no" })
}

impl Phone for Me {
    fn microphone(&self, on: bool) -> Result<(), String> {
        self.sound.microphone(on)
    }
    fn speak(&self, sound: Vec<i16>, rate: u32) {
        let _ = self.sound.speak(&sound, rate);
    }
    fn hush(&self) {
        self.sound.hush();
        on_main(device::hush);
    }
    fn plainly(&self, text: &str) {
        let text = text.to_string();
        on_main(move || device::speak(&text));
    }
    fn act(&self, order: Action, done: Done) {
        on_main(move || run(order, done));
    }
    fn about(&self) -> Value {
        ask_main(|| {
            let (level, charging, _) = device::battery_text();
            let of = UIDevice::currentDevice(mtm());
            json!({
                "device": of.model().to_string(), "model": machine(), "os": of.systemVersion().to_string(), "app": env!("CARGO_PKG_VERSION"),
                "kinds": actions::KINDS, "battery": if level < 0.0 { Value::Null } else { json!(level) }, "charging": charging,
                "expires": ends(), "id": brought()["id"], "ended": Drawer.read("ended"), "may": may(), "timers": crate::alarms::told(), "rings": crate::alarms::ring(),
            })
        })
        .unwrap_or_default()
    }
    fn holds(&self, until: i64) {
        // (The PC knows by now why it stopped the last time.)
        if Drawer.read("ended").is_some() {
            Drawer.keep("ended", "");
        }
        if ends().is_none_or(|was| was < until) {
            Drawer.keep("until", &until.to_string());
            warn_before_the_end();
        }
    }
    fn tap(&self) {
        on_main(device::tap);
    }
    fn plays(&self) -> bool {
        crate::sound::others_play()
    }
    fn told(&self, what: &Value) {
        let what = what.clone();
        on_main(move || screens::told(&what));
    }
}

fn machine() -> String {
    let mut buf = [0u8; 64];
    let mut len = buf.len();
    // SAFETY: a name that ends in nought, and a buffer with its length.
    if unsafe { libc::sysctlbyname(c"hw.machine".as_ptr(), buf.as_mut_ptr().cast(), &mut len, std::ptr::null_mut(), 0) } != 0 {
        return "iPhone".into();
    }
    String::from_utf8_lossy(&buf[..len.saturating_sub(1)]).into_owned()
}

/// Every order is answered, truthfully, once the phone knows how it went.
fn run(order: Action, done: Done) {
    let Some(parts) = PARTS.get() else { return done(false, "The app is still starting.".into()) };
    match actions::plan(&order) {
        Plan::Fail(e) => done(false, e),
        Plan::Url(u) => device::open_url(&u, done),
        Plan::Contact { name, kind, args } => device::find_number(name, move |r| {
            on_main(move || match r.and_then(|n| actions::url_for(&kind, &n, &args)) {
                Ok(u) => device::open_url(&u, done),
                Err(e) => done(false, e),
            })
        }),
        Plan::Native(Native::Ring) => {
            if !in_front() {
                device::notify("J.A.I.", "Here I am: your phone is ringing.", 1.0, "", Box::new(|_, _| {}));
            }
            let sound = Arc::clone(&parts.sound);
            std::thread::spawn(move || match sound.ring() {
                Ok(()) => done(true, "It is ringing.".into()),
                Err(e) => done(false, e),
            });
        }
        Plan::Native(Native::Show(text)) => {
            if in_front() {
                notice(&text);
            } else {
                device::tells(&text, false);
            }
            done(true, "Shown.".into());
        }
        Plan::Native(Native::Speak(text)) => {
            let hub = Arc::clone(&parts.hub);
            std::thread::spawn(move || {
                hub.say(&text);
                done(true, "Spoken.".into());
            });
        }
        Plan::Native(Native::Locate) => locate(Some(done)),
        Plan::Native(n) => device::run(n, done),
    }
}

// ---- where the phone is ----

fn locate(done: Option<Done>) {
    with(|a| {
        if let (Some(was), true) = (a.locate.take(), done.is_some()) {
            was(false, "Replaced by a newer request.".into());
        }
        a.locate = done;
        let delegate = &a.delegate;
        let m = a.manager.get_or_insert_with(|| {
            // SAFETY: the delegate lives as long as the app.
            unsafe {
                let m = CLLocationManager::new();
                m.setDelegate(Some(ProtocolObject::from_ref(&**delegate)));
                m
            }
        });
        // SAFETY: on the main thread, where the manager was made.
        unsafe {
            if m.authorizationStatus() == CLAuthorizationStatus::NotDetermined {
                m.requestWhenInUseAuthorization();
            } else if a.follows {
                m.startUpdatingLocation();
            } else {
                m.requestLocation();
            }
        }
    });
}

fn located(at: &CLLocation) {
    // (What the device still knew from before comes first: it may be from home.)
    // SAFETY: a plain reading, as below.
    if unsafe { at.timestamp() }.timeIntervalSinceNow() < -15.0 {
        return;
    }
    // SAFETY: plain readings of a location that was handed to us.
    let (c, accuracy, altitude, speed, heading) = unsafe { (at.coordinate(), at.horizontalAccuracy(), at.altitude(), at.speed(), at.course()) };
    let opt = |v: f64| if v < 0.0 || v.is_nan() { Value::Null } else { json!(v) };
    let place = json!({ "latitude": c.latitude, "longitude": c.longitude, "accuracy": opt(accuracy), "altitude": altitude, "speed": opt(speed), "heading": opt(heading) });
    let Some(parts) = PARTS.get() else { return };
    parts.hub.placed(&place);
    if let Some(done) = with(|a| a.locate.take()).flatten() {
        let places = Arc::clone(&parts.places);
        std::thread::spawn(move || match places.ask("POST", "/api/location", Some(("application/json", place.to_string().as_bytes())), Duration::from_secs(15)) {
            Ok((200, _)) => done(true, "Location sent.".into()),
            Ok((status, _)) => done(false, format!("The PC answered {status}.")),
            Err(e) => done(false, e),
        });
    }
}

// ---- what UIKit calls ----

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = ()]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl UIApplicationDelegate for Delegate {
        #[unsafe(method(application:didFinishLaunchingWithOptions:))]
        fn did_finish(&self, _app: &UIApplication, _opts: Option<&NSDictionary<UIApplicationLaunchOptionsKey, AnyObject>>) -> bool {
            crate::alarms::wakes();
            build(self);
            true
        }

        #[unsafe(method(applicationDidBecomeActive:))]
        fn did_become_active(&self, _app: &UIApplication) {
            let Some(parts) = PARTS.get() else { return };
            if with(|a| a.follows) == Some(true) {
                locate(None);
            }
            #[cfg(feature = "inside")]
            jai::in_front(true);
            parts.places.awake(Duration::from_secs(60));
            screens::awake(true);
            crate::alarms::opened();
            crate::night::ends();
            std::thread::spawn(move || {
                opens_again();
                parts.hub.again();
                crate::alarms::tidies();
                crate::alarms::looks(false);
            });
        }

        // (The next step is that iOS ends the app: the PC's log tells of it.)
        #[unsafe(method(applicationDidReceiveMemoryWarning:))]
        fn memory_is_short(&self, _app: &UIApplication) {
            extern "C" {
                fn os_proc_available_memory() -> usize;
            }
            // SAFETY: a question without arguments.
            Drawer.keep("ended", &format!("iOS warned that memory is short: {} MB left", unsafe { os_proc_available_memory() } / 1_000_000));
        }

        #[unsafe(method(applicationWillResignActive:))]
        fn leaves(&self, _app: &UIApplication) {
            crate::night::waits();
        }

        #[unsafe(method(applicationDidEnterBackground:))]
        fn did_leave(&self, _app: &UIApplication) {
            screens::awake(false);
            crate::alarms::asks_to_be_woken();
            #[cfg(feature = "inside")]
            jai::in_front(false);
            with(|a| {
                if let Some(m) = &a.manager {
                    // SAFETY: as in `locate`.
                    unsafe { m.stopUpdatingLocation() };
                }
            });
        }

        /// What the phone carried on for the app is done (`night`).
        #[unsafe(method(application:handleEventsForBackgroundURLSession:completionHandler:))]
        fn carried(&self, _app: &UIApplication, _name: &NSString, done: &DynBlock<dyn Fn()>) {
            crate::night::carried(done.copy());
        }

        /// One of the keys his icon shows while it is held down (Info.plist). The app may only just be starting: its pages first.
        #[unsafe(method(application:performActionForShortcutItem:completionHandler:))]
        fn quick(&self, _app: &UIApplication, item: &UIApplicationShortcutItem, done: &DynBlock<dyn Fn(Bool)>) {
            let key = item.r#type().to_string();
            after(400, move || match key.as_str() {
                "listen" => {
                    link("jai://listen");
                }
                "touch" => screens::goes("touch"),
                "alarm" => screens::goes("alarm"),
                "next" => {
                    screens::lies_over(Some("talk"));
                    crate::talking::chat("What should I do next?");
                }
                _ => {}
            });
            done.call((Bool::YES,));
        }

        #[unsafe(method(application:openURL:options:))]
        fn open_url(&self, _app: &UIApplication, url: &NSURL, _o: &NSDictionary<UIApplicationOpenURLOptionsKey, AnyObject>) -> bool {
            link(&url.absoluteString().map(|s| s.to_string()).unwrap_or_default())
        }
    }

    unsafe impl UNUserNotificationCenterDelegate for Delegate {
        // A timer that fires while the app is open still shows and sounds.
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn will_present(&self, _c: &UNUserNotificationCenter, _n: &UNNotification, done: &DynBlock<dyn Fn(UNNotificationPresentationOptions)>) {
            done.call((UNNotificationPresentationOptions::Banner | UNNotificationPresentationOptions::Sound | UNNotificationPresentationOptions::List,));
        }

        /// One of his was touched: what it holds of Sir's music is played, now that the app is in front.
        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn touched(&self, _c: &UNUserNotificationCenter, touched: &UNNotificationResponse, done: &DynBlock<dyn Fn()>) {
            crate::player::touched(&touched.notification().request().identifier().to_string());
            done.call(());
        }
    }

    impl Delegate {
        /// A key of the rail was touched.
        #[unsafe(method(railKey:))]
        fn rail_key(&self, button: &UIButton) {
            if let Some(key) = with(|a| a.glass.keys.get(button.tag() as usize).copied()).flatten() {
                screens::goes(key);
            }
        }
    }

    unsafe impl UITabBarDelegate for Delegate {
        #[unsafe(method(tabBar:didSelectItem:))]
        fn goes_to(&self, _bar: &UITabBar, item: &UITabBarItem) {
            if let Some(key) = with(|a| a.glass.keys.get(item.tag() as usize).copied()).flatten() {
                screens::goes(key);
            }
        }
    }

    unsafe impl CLLocationManagerDelegate for Delegate {
        #[unsafe(method(locationManager:didUpdateLocations:))]
        fn did_update(&self, _m: &CLLocationManager, all: &NSArray<CLLocation>) {
            if let Some(last) = all.lastObject() {
                located(&last);
            }
        }

        #[unsafe(method(locationManager:didFailWithError:))]
        fn did_fail(&self, _m: &CLLocationManager, e: &NSError) {
            if let Some(Some(done)) = with(|a| a.locate.take()) {
                done(false, e.localizedDescription().to_string());
            }
        }

        #[unsafe(method(locationManagerDidChangeAuthorization:))]
        fn did_change(&self, m: &CLLocationManager) {
            // SAFETY: as in `locate`.
            let may = matches!(unsafe { m.authorizationStatus() }, CLAuthorizationStatus::AuthorizedWhenInUse | CLAuthorizationStatus::AuthorizedAlways);
            if may && with(|a| a.locate.is_some() || a.follows) == Some(true) {
                let done = with(|a| a.locate.take()).flatten();
                locate(done);
            }
        }
    }

);

/// A sheet of Apple's over everything that stands there.
pub fn present(sheet: &UIViewController) {
    let Some(mut top) = with(|a| a.window.rootViewController()).flatten() else { return };
    while let Some(over) = top.presentedViewController() {
        top = over;
    }
    top.presentViewController_animated_completion(sheet, true, None);
}

fn notice(text: &str) {
    let sheet = UIAlertController::alertControllerWithTitle_message_preferredStyle(Some(&NSString::from_str("J.A.I.")), Some(&NSString::from_str(text)), UIAlertControllerStyle::Alert, mtm());
    sheet.addAction(&UIAlertAction::actionWithTitle_style_handler(Some(&NSString::from_str("OK")), UIAlertActionStyle::Default, None, mtm()));
    present(&sheet);
}

/// A link that opens the app: whether it was one of ours.
fn link(text: &str) -> bool {
    match pair::parse(text) {
        // (Opened from the camera, it may start the app: the question waits for its screen.)
        Some(Link::Pair(pc)) => after(400, move || ask_about(pc)),
        Some(Link::Listen) => {
            if let Some(parts) = PARTS.get() {
                let hub = Arc::clone(&parts.hub);
                std::thread::spawn(move || hub.talk_now());
            }
        }
        Some(Link::Done) => {}
        // (His next alarm was touched, on the lock screen. Logged out the gate stays where it is.)
        Some(Link::Alarm) => {
            if PARTS.get().is_some_and(|parts| !parts.places.key().is_empty()) {
                after(300, || screens::goes("alarm"));
            }
        }
        Some(Link::Failed(why)) => notice(&format!("The Shortcut did not run{}.", if why.is_empty() { String::new() } else { format!(" ({why})") })),
        None => return false,
    }
    true
}

/// Where his PC is comes from outside (a code, a message): it waits for Sir's yes, with the address shown, since his password
/// is typed into what it shows.
fn ask_about(pc: Pairing) {
    let at = [pc.home.as_str(), pc.world.as_str()].into_iter().filter(|a| !a.is_empty()).collect::<Vec<_>>().join("\n").replace("https://", "");
    let sheet = UIAlertController::alertControllerWithTitle_message_preferredStyle(
        Some(&NSString::from_str("Is this your PC?")),
        Some(&NSString::from_str(&format!("{at}\n\nYour password goes there when you log in. Take only the code your own PC shows."))),
        UIAlertControllerStyle::Alert,
        mtm(),
    );
    let yes = RcBlock::new(move |_: NonNull<UIAlertAction>| {
        if let Some(parts) = PARTS.get() {
            knows(&parts.places, &pc);
            parts.places.logged_out();
            screens::logged_out("");
        }
    });
    sheet.addAction(&UIAlertAction::actionWithTitle_style_handler(Some(&NSString::from_str("Yes")), UIAlertActionStyle::Default, Some(&yes), mtm()));
    sheet.addAction(&UIAlertAction::actionWithTitle_style_handler(Some(&NSString::from_str("No")), UIAlertActionStyle::Cancel, None, mtm()));
    present(&sheet);
}

/// The app never returns from here.
pub fn run_app() {
    // (Should it ever stop by itself, J.A.I. on the PC writes into his log why, at its next greeting.)
    std::panic::set_hook(Box::new(|why| {
        eprintln!("{why}");
        Drawer.keep("ended", &why.to_string().split_whitespace().collect::<Vec<_>>().join(" "));
    }));
    let class = NSString::from_class(Delegate::class());
    UIApplication::main(None, Some(&class), mtm());
}
