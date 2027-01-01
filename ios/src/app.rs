//! The app on the phone: one window with J.A.I.'s page (`door` serves it, `hub` is what it can do besides), and what the
//! phone's own frameworks do for it. All of UIKit runs on the main thread.

use crate::actions::{self, Action, Native, Plan, Prefs};
use crate::door::Door;
use crate::hub::{Done, Home, Hub, Phone};
use crate::line::{Keeper, Places};
use crate::pair::{self, Link, Pairing};
use crate::sound::Sound;
use crate::{device, sign};
use block2::{DynBlock, RcBlock};
use dispatch2::{DispatchQueue, DispatchTime};
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{class, define_class, msg_send, sel, ClassType, MainThreadMarker, MainThreadOnly, Message};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_location::{CLAuthorizationStatus, CLLocation, CLLocationManager, CLLocationManagerDelegate};
use objc2_foundation::{NSArray, NSAttributedString, NSData, NSDictionary, NSError, NSObject, NSObjectProtocol, NSString, NSURL, NSURLRequest, NSUserDefaults};
use objc2_ui_kit::{
    NSDirectionalEdgeInsets, NSDirectionalRectEdge, NSFontAttributeName, NSObjectUIAccessibility, UIAccessibilityTraitButton, UIAccessibilityTraitSelected, UIActivityViewController, UIAlertAction, UIAlertActionStyle, UIAlertController, UIAlertControllerStyle, UIApplication, UIApplicationDelegate,
    UIApplicationLaunchOptionsKey, UIApplicationOpenURLOptionsKey, UIApplicationState, UIBlurEffect, UIBlurEffectStyle, UIButton, UIButtonConfiguration, UIColor, UIControlEvents, UICornerConfiguration, UIDevice, UIFont,
    UIFontWeightMedium, UIGlassEffect, UIGlassEffectStyle, UIImage, UIImageSymbolConfiguration, UIImageSymbolWeight, UIScreen, UIScrollView, UIScrollViewContentInsetAdjustmentBehavior, UITabBar, UITabBarDelegate, UITabBarItem,
    UIView, UIViewAnimationOptions, UIViewAutoresizing, UIViewController, UIVisualEffect, UIVisualEffectView, UIWindow,
};
use objc2_user_notifications::{UNNotification, UNNotificationPresentationOptions, UNUserNotificationCenter, UNUserNotificationCenterDelegate};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::ptr::NonNull;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

#[link(name = "WebKit", kind = "framework")]
extern "C" {}

pub fn on_main(f: impl FnOnce() + Send + 'static) {
    DispatchQueue::main().exec_async(f);
}

fn after(ms: u64, f: impl FnOnce() + Send + 'static) {
    if let Ok(t) = DispatchTime::try_from(Duration::from_millis(ms)) {
        let _ = DispatchQueue::main().after(t, f);
    }
}

/// Asks the main thread something and waits (never on the main thread itself).
fn ask_main<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (tx, rx) = std::sync::mpsc::channel();
    on_main(move || {
        let _ = tx.send(f());
    });
    rx.recv_timeout(Duration::from_secs(10)).ok()
}

// ---- what outlasts the app ----

/// The key of whoever logged in lies in the phone's keychain, the rest among the app's settings.
struct Drawer;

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
            if crate::demo::part().starts_with("inside") {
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
    web: Retained<UIView>,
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
struct Parts {
    places: Arc<Places>,
    hub: Arc<Hub>,
    door: Arc<Door>,
    sound: Arc<Sound>,
}
static PARTS: OnceLock<Parts> = OnceLock::new();

fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}

fn mtm() -> MainThreadMarker {
    MainThreadMarker::new().expect("on the main thread")
}

fn in_front() -> bool {
    UIApplication::sharedApplication(mtm()).applicationState() == UIApplicationState::Active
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
    /// What lies behind the key of the rail the page is at.
    mark: Retained<UIView>,
    buttons: Vec<Retained<UIButton>>,
    /// The page's names for its keys, in their order.
    keys: Vec<String>,
    /// What the page asked for last.
    wanted: Value,
}

/// How wide the rail is, how far from the edge, and how far its keys keep from its own. (The page leaves 96 points free there.)
const RAIL: (f64, f64, f64) = (76.0, 10.0, 6.0);

/// Apple's drawing nearest to his, for a key of the page.
fn drawing(key: &str) -> Option<Retained<UIImage>> {
    UIImage::systemImageNamed(&NSString::from_str(match key {
        "talk" => "dot.radiowaves.left.and.right",
        "touch" => "arrow.up.and.down.and.arrow.left.and.right",
        "control" => "slider.vertical.3",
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
        // (It gives way under a finger, as Apple's own does. Before iOS 26 there is a blurred pane instead.)
        let of: Retained<UIVisualEffect> = if objc2::available!(ios = 26.0) {
            let glass = UIGlassEffect::effectWithStyle(UIGlassEffectStyle::Regular, mtm());
            glass.setInteractive(true);
            Retained::into_super(glass)
        } else {
            Retained::into_super(UIBlurEffect::effectWithStyle(UIBlurEffectStyle::SystemThinMaterialDark, mtm()))
        };
        let rail = UIVisualEffectView::initWithEffect(UIVisualEffectView::alloc(mtm()), Some(&of));
        if objc2::available!(ios = 26.0) {
            rail.setCornerConfiguration(&UICornerConfiguration::capsuleConfiguration());
        } else {
            rail.layer().setCornerRadius(RAIL.0 / 2.0);
            rail.setClipsToBounds(true);
        }
        rail.setAlpha(0.0);
        over.addSubview(&rail);
        let mark = UIView::new(mtm());
        mark.setBackgroundColor(Some(&UIColor::colorWithWhite_alpha(0.0, 0.5)));
        mark.layer().setCornerRadius(RAIL.0 / 2.0 - RAIL.2);
        mark.setUserInteractionEnabled(false);
        rail.contentView().addSubview(&mark);
        Self { bar, rail, mark, buttons: Vec::new(), keys: Vec::new(), wanted: Value::Null }
    }

    /// As the page wants it (`/app/bar`): how tall the bar stands there, and whether the rail does.
    fn set(&mut self, delegate: &Delegate, wanted: &Value) -> (f64, bool) {
        let text = |v: &Value| v.as_str().unwrap_or("").to_string();
        if wanted["keys"] != self.wanted["keys"] {
            let keys: Vec<(String, String)> = wanted["keys"].as_array().into_iter().flatten().map(|key| (text(&key[0]), text(&key[1]))).collect();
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
            self.keys = keys.into_iter().map(|(key, _)| key).collect();
        }
        let at = self.keys.iter().position(|key| wanted["at"] == key.as_str());
        if let Some(item) = at.and_then(|n| self.bar.items()?.iter().nth(n)) {
            if self.bar.selectedItem().is_none_or(|now| now.tag() != item.tag()) {
                self.bar.setSelectedItem(Some(&item));
            }
        }
        if wanted["tint"] != self.wanted["tint"] {
            let part = |n: usize| wanted["tint"].as_str().and_then(|hex| u8::from_str_radix(hex.get(n..n + 2)?, 16).ok()).map_or(1.0, |v| f64::from(v) / 255.0);
            // SAFETY: a plain colour.
            unsafe { self.bar.setTintColor(Some(&UIColor::colorWithRed_green_blue_alpha(part(1), part(3), part(5), 1.0))) };
        }
        self.wanted = wanted.clone();
        let Some(over) = self.bar.superview() else { return (0.0, false) };
        let (all, free) = (over.bounds(), over.safeAreaInsets().bottom);
        let tall = self.bar.sizeThatFits(all.size).height.max(49.0 + free);
        self.bar.setFrame(CGRect::new(CGPoint::new(0.0, all.size.height - tall), CGSize::new(all.size.width, tall)));
        let (bar, alpha) = (self.bar.clone(), if at.is_some() { 1.0 } else { 0.0 });
        UIView::animateWithDuration_animations(0.2, &RcBlock::new(move || bar.setAlpha(alpha)), mtm());
        (tall, self.stand(over, wanted))
    }

    /// The rail, in the middle of the left side, clear of his orb above it.
    fn stand(&self, over: Retained<UIView>, wanted: &Value) -> bool {
        let at = self.keys.iter().position(|key| wanted["side"] == key.as_str());
        let (rail, alpha, stood) = (self.rail.clone(), if at.is_some() { 1.0 } else { 0.0 }, self.rail.alpha() > 0.0);
        UIView::animateWithDuration_animations(0.2, &RcBlock::new(move || rail.setAlpha(alpha)), mtm());
        let Some(at) = at else { return false };
        let (all, free, (wide, off, rim)) = (over.bounds().size, over.safeAreaInsets(), RAIL);
        let each = ((all.height - free.top - free.bottom - 150.0) / self.buttons.len() as f64).clamp(50.0, 78.0);
        let tall = each * self.buttons.len() as f64 + 2.0 * rim;
        self.rail.setFrame(CGRect::new(CGPoint::new(free.left + off, ((all.height - tall) / 2.0).round()), CGSize::new(wide, tall)));
        let place = |n: usize| CGRect::new(CGPoint::new(rim, rim + each * n as f64), CGSize::new(wide - 2.0 * rim, each));
        let plain = UIColor::labelColor();
        let tint = self.bar.tintColor().unwrap_or_else(|| plain.clone());
        for (n, button) in self.buttons.iter().enumerate() {
            button.setFrame(place(n));
            // (Said to whoever has the screen read out. A key that is "selected" Apple would paint blue.)
            // SAFETY: two of Apple's own constants.
            button.setAccessibilityTraits(unsafe { if n == at { UIAccessibilityTraitButton | UIAccessibilityTraitSelected } else { UIAccessibilityTraitButton } }, mtm());
            if let Some(face) = button.configuration() {
                face.setBaseForegroundColor(Some(if n == at { &tint } else { &plain }));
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
        true
    }
}

/// Tells the page something: a line of its own script.
fn tell_page(script: &str) {
    if let Some(web) = with(|a| a.web.clone()) {
        // SAFETY: WebKit's own message; nobody waits for what comes of it.
        let _: () = unsafe { msg_send![&web, evaluateJavaScript: &*NSString::from_str(script), completionHandler: None::<&DynBlock<dyn Fn(*mut AnyObject, *mut NSError)>>] };
    }
}

fn open_page(web: &UIView, address: &str) {
    let Some(url) = NSURL::URLWithString(&NSString::from_str(address)) else { return };
    let ask = NSURLRequest::requestWithURL(&url);
    // SAFETY: a WKWebView takes a request.
    let _: Option<Retained<AnyObject>> = unsafe { msg_send![web, loadRequest: &*ask] };
}

/// WebKit's view with his page: it fills the window to its edges (the page itself keeps clear of the notch), sounds without
/// a touch, and does not bounce.
fn web_view(frame: CGRect, delegate: &Delegate) -> Retained<UIView> {
    // SAFETY: WebKit's own class and its documented messages, on the main thread.
    unsafe {
        let setup: Retained<AnyObject> = msg_send![class!(WKWebViewConfiguration), new];
        let _: () = msg_send![&setup, setAllowsInlineMediaPlayback: true];
        let _: () = msg_send![&setup, setMediaTypesRequiringUserActionForPlayback: 0usize];
        let web: Allocated<AnyObject> = msg_send![class!(WKWebView), alloc];
        let web: Retained<AnyObject> = msg_send![web, initWithFrame: frame, configuration: &*setup];
        let web: Retained<UIView> = Retained::cast_unchecked(web);
        let _: () = msg_send![&web, setNavigationDelegate: delegate];
        let _: () = msg_send![&web, setUIDelegate: delegate];
        let _: () = msg_send![&web, setAllowsLinkPreview: false];
        // (A swipe from the edge leads back, as everywhere on the phone: the page keeps its steps in its history.)
        let _: () = msg_send![&web, setAllowsBackForwardNavigationGestures: true];
        web.setOpaque(false);
        web.setBackgroundColor(Some(&UIColor::blackColor()));
        let scroll: Retained<UIScrollView> = msg_send![&web, scrollView];
        scroll.setBackgroundColor(Some(&UIColor::blackColor()));
        scroll.setBounces(false);
        scroll.setContentInsetAdjustmentBehavior(UIScrollViewContentInsetAdjustmentBehavior::Never);
        web.setAutoresizingMask(UIViewAutoresizing::FlexibleWidth | UIViewAutoresizing::FlexibleHeight);
        web
    }
}

fn build(delegate: &Delegate) {
    let mtm = mtm();
    let screen = UIScreen::mainScreen(mtm).bounds();
    let window = UIWindow::initWithFrame(UIWindow::alloc(mtm), screen);
    let root = UIViewController::new(mtm);
    let web = web_view(screen, delegate);
    let Some(view) = root.view() else { return };
    view.setBackgroundColor(Some(&UIColor::blackColor()));
    view.addSubview(&web);
    let glass = Glass::new(delegate, &view);
    window.setBackgroundColor(Some(&UIColor::blackColor()));
    window.setRootViewController(Some(&root));
    window.makeKeyAndVisible();
    APP.with(|a| *a.borrow_mut() = Some(App { window, web: web.clone(), glass, delegate: delegate.retain(), manager: None, locate: None, follows: false }));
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
    let home = Arc::new(Home { hub: Arc::clone(&hub), radio: OnceLock::new() });
    let kept = std::env::temp_dir().with_file_name("Library").join("Caches").join(format!("his page {}", env!("CARGO_PKG_VERSION")));
    let Ok(door) = Door::open(made_up(), Arc::clone(&places), Arc::clone(&home) as Arc<_>, kept) else { return };
    let of = Arc::clone(&door);
    let _ = home.radio.set(Box::new(move || of.address().replace("/?pass=", "/api/sound.mp3?pass=")));
    hub.on(Box::new(Me { sound: Arc::clone(&sound) }));
    open_page(&web, &door.address());
    let _ = PARTS.set(Parts { places, hub, door, sound });
    watch_the_way();
    // (Each of these asks Sir for a right the first time: one after the other, and none before he is logged in.)
    if PARTS.get().is_some_and(|parts| !parts.places.key().is_empty()) {
        warn_before_the_end();
    }
    // (For a picture: a touch on the third key of the bar.)
    #[cfg(feature = "demo")]
    if crate::demo::part() == "touched" {
        after(6000, || {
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
    }
    let block = RcBlock::new(|_: *mut AnyObject| {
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
fn warn_before_the_end() {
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

impl Phone for Me {
    fn microphone(&self, on: bool) -> Result<(), String> {
        self.sound.microphone(on)
    }
    fn speak(&self, sound: Vec<i16>, rate: u32) {
        let _ = self.sound.speak(&sound, rate);
    }
    fn hush(&self) {
        self.sound.hush();
    }
    fn plainly(&self, text: &str) {
        let text = text.to_string();
        on_main(move || device::speak(&text));
    }
    fn radio(&self, from: Option<String>) {
        self.sound.radio(from);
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
                "expires": ends(), "id": brought()["id"], "ended": Drawer.read("ended"),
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
    fn place(&self, on: bool) {
        on_main(move || {
            with(|a| a.follows = on);
            locate(None);
        });
    }
    fn tap(&self) {
        on_main(device::tap);
    }
    fn plays(&self) -> bool {
        crate::sound::others_play()
    }
    fn bar(&self, wanted: &Value) -> (f64, bool) {
        let wanted = wanted.clone();
        ask_main(move || {
            with(|a| {
                let delegate = a.delegate.clone();
                a.glass.set(&delegate, &wanted)
            })
        })
        .flatten()
        .unwrap_or_default()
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
    match actions::plan(&order, &Prefs::default()) {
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
                device::notify("J.A.I.", &text, 1.0, "", Box::new(|_, _| {}));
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

// ---- what UIKit and WebKit call ----

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = ()]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl UIApplicationDelegate for Delegate {
        #[unsafe(method(application:didFinishLaunchingWithOptions:))]
        fn did_finish(&self, _app: &UIApplication, _opts: Option<&NSDictionary<UIApplicationLaunchOptionsKey, AnyObject>>) -> bool {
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
            std::thread::spawn(move || {
                // (The system may have taken the door away while the app slept.)
                if !parts.door.stands() {
                    parts.door.again();
                }
                parts.hub.again();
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

        #[unsafe(method(applicationDidEnterBackground:))]
        fn did_leave(&self, _app: &UIApplication) {
            #[cfg(feature = "inside")]
            jai::in_front(false);
            with(|a| {
                if let Some(m) = &a.manager {
                    // SAFETY: as in `locate`.
                    unsafe { m.stopUpdatingLocation() };
                }
            });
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
    }

    impl Delegate {
        /// A key of the rail was touched.
        #[unsafe(method(railKey:))]
        fn rail_key(&self, button: &UIButton) {
            if let Some(key) = with(|a| a.glass.keys.get(button.tag() as usize).cloned()).flatten() {
                tell_page(&format!("show({})", json!(key)));
            }
        }
    }

    unsafe impl UITabBarDelegate for Delegate {
        #[unsafe(method(tabBar:didSelectItem:))]
        fn goes_to(&self, _bar: &UITabBar, item: &UITabBarItem) {
            if let Some(key) = with(|a| a.glass.keys.get(item.tag() as usize).cloned()).flatten() {
                tell_page(&format!("show({})", json!(key)));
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

    // (WebKit's delegates, by their messages: what `WKNavigationDelegate` and `WKUIDelegate` are made of.)
    impl Delegate {
        /// His page stays in the app; every other address opens where the phone opens it, and a file of his is handed over.
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn may_go(&self, _web: &AnyObject, action: &AnyObject, decide: &DynBlock<dyn Fn(isize)>) {
            // SAFETY: a WKNavigationAction has a request, and says whether the page wants a file.
            let (url, file) = unsafe {
                let ask: Retained<NSURLRequest> = msg_send![action, request];
                let file: bool = msg_send![action, shouldPerformDownload];
                (ask.URL().and_then(|u| u.absoluteString()).map(|s| s.to_string()).unwrap_or_default(), file)
            };
            let home = PARTS.get().is_none_or(|parts| url.starts_with(&format!("http://127.0.0.1:{}/", parts.door.port)));
            if file || url.contains("/api/airdrop/file") {
                decide.call((0,));
                return hand_over(&url);
            }
            decide.call((isize::from(home || url.starts_with("about:") || url.starts_with("blob:")),));
            if !home {
                device::open_url(&url, Box::new(|_, _| {}));
            }
        }

        /// A link that wants a window of its own.
        #[unsafe(method(webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:))]
        fn new_window(&self, _web: &AnyObject, _with: &AnyObject, action: &AnyObject, _how: &AnyObject) -> *mut AnyObject {
            // SAFETY: as above.
            let ask: Retained<NSURLRequest> = unsafe { msg_send![action, request] };
            if let Some(url) = ask.URL().and_then(|u| u.absoluteString()) {
                device::open_url(&url.to_string(), Box::new(|_, _| {}));
            }
            std::ptr::null_mut()
        }

        /// His own page may use the camera; the phone itself has asked Sir before.
        #[unsafe(method(webView:requestMediaCapturePermissionForOrigin:initiatedByFrame:type:decisionHandler:))]
        fn may_see(&self, _web: &AnyObject, _of: &AnyObject, _frame: &AnyObject, _kind: isize, decide: &DynBlock<dyn Fn(isize)>) {
            decide.call((1,));
        }

        /// The phone ended the page to have its memory: it comes up again.
        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        fn ended(&self, _web: &AnyObject) {
            if let Some(parts) = PARTS.get() {
                with(|a| open_page(&a.web, &parts.door.address()));
            }
        }
    }
);

/// A file of his from the PC, onto the phone: into its files, a message, wherever Sir wants it.
fn hand_over(url: &str) {
    let Some(parts) = PARTS.get() else { return };
    let Some(path) = url.split_once("://").and_then(|(_, rest)| rest.find('/').map(|at| rest[at..].to_string())) else { return };
    std::thread::spawn(move || {
        let (mut name, mut all) = (String::from("file"), Vec::new());
        let got = parts.places.stream("GET", &path, None, Duration::from_secs(30), |piece| { all.extend_from_slice(piece); true }, |head| {
            if let Some(called) = head.lines().find_map(|l| l.split_once("filename=\"")).and_then(|(_, rest)| rest.split('"').next()) {
                name = called.replace(['/', '\\'], "_");
            }
        });
        let at = std::env::temp_dir().join(&name);
        if !matches!(got, Ok(200)) || std::fs::write(&at, &all).is_err() {
            return on_main(|| notice("The file did not come through."));
        }
        let at = at.to_string_lossy().into_owned();
        on_main(move || {
            let file = NSURL::fileURLWithPath(&NSString::from_str(&at));
            let all: Retained<NSArray<AnyObject>> = NSArray::from_slice(&[file.as_ref()]);
            // SAFETY: a file that lies there, and the sheet that hands it on.
            unsafe {
                let sheet = UIActivityViewController::initWithActivityItems_applicationActivities(UIActivityViewController::alloc(mtm()), &all, None);
                // (On an iPad it grows out of a place of the page.)
                if let (Some(from), Some(web)) = (sheet.popoverPresentationController(), with(|a| a.web.clone())) {
                    from.setSourceView(Some(&web));
                    from.setSourceRect(web.bounds());
                }
                present(&sheet);
            }
        });
    });
}

fn present(sheet: &UIViewController) {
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
            parts.door.forget();
            with(|a| open_page(&a.web, &parts.door.address()));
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
