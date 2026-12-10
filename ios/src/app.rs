//! The app: UIKit's delegate, the one screen and the settings sheet, and the flow between the
//! microphone, the PC and the phone's own actions. Everything UIKit runs on the main thread; the
//! network runs on threads of its own and comes back through `on_main`.

use crate::actions::{self, Native, Plan, Prefs};
use crate::net::{Client, Reply};
use crate::pair::{self, Link, Pairing};
use crate::ui::{self, St, Ui};
use crate::{audio, device, pcm};
use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchTime};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{define_class, sel, ClassType, Message, MainThreadMarker, MainThreadOnly};
use objc2_av_foundation as _;
use objc2_avf_audio::{AVAudioPlayer, AVAudioSessionInterruptionNotification};
use objc2_core_location::{CLAuthorizationStatus, CLLocation, CLLocationManager, CLLocationManagerDelegate};
use objc2_foundation::{
    NSArray, NSDictionary, NSError, NSNotification, NSNotificationCenter, NSObject, NSObjectProtocol, NSString, NSURL, NSUserDefaults,
};
use objc2_ui_kit::{
    UIApplication, UIApplicationDelegate, UIApplicationLaunchOptionsKey, UIApplicationOpenURLOptionsKey, UIApplicationState, UIControlEvents, UIKeyboardFrameEndUserInfoKey,
    UIKeyboardWillChangeFrameNotification, UILabel, UIModalPresentationStyle, UIScreen, UIScrollView, UISwitch, UITextField, UIView,
    UITextInputTraits, UIViewController, UIWindow,
};
use objc2_user_notifications::{UNNotification, UNNotificationPresentationOptions, UNUserNotificationCenter, UNUserNotificationCenterDelegate};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::ptr::NonNull;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const HELLO_EVERY: Duration = Duration::from_secs(60);

pub fn on_main(f: impl FnOnce() + Send + 'static) {
    DispatchQueue::main().exec_async(f);
}

fn after(ms: u64, f: impl FnOnce() + Send + 'static) {
    if let Ok(t) = DispatchTime::try_from(Duration::from_millis(ms)) {
        let _ = DispatchQueue::main().after(t, f);
    }
}

/// Asks the main thread something and waits (never call it on the main thread itself).
fn ask_main<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    let (tx, rx) = std::sync::mpsc::channel();
    on_main(move || {
        let _ = tx.send(f());
    });
    rx.recv().expect("the main thread answers")
}

// ---- settings kept in the app's own defaults ----

fn get_str(k: &str) -> String {
    NSUserDefaults::standardUserDefaults().stringForKey(&NSString::from_str(k)).map(|s| s.to_string()).unwrap_or_default()
}

fn put_str(k: &str, v: &str) {
    unsafe { NSUserDefaults::standardUserDefaults().setObject_forKey(Some(&NSString::from_str(v)), &NSString::from_str(k)) };
}

fn get_flag(k: &str, default: bool) -> bool {
    let d = NSUserDefaults::standardUserDefaults();
    let key = NSString::from_str(k);
    if d.objectForKey(&key).is_none() { default } else { d.boolForKey(&key) }
}

fn put_flag(k: &str, v: bool) {
    NSUserDefaults::standardUserDefaults().setBool_forKey(v, &NSString::from_str(k));
}

fn pairing() -> Pairing {
    Pairing { base: get_str("base"), key: get_str("key"), fp: get_str("fp") }
}

fn prefs() -> Prefs {
    Prefs { alarm_shortcut: if get_flag("alarm_via_shortcut", false) { get_str("alarm_shortcut") } else { String::new() } }
}

// ---- the link to the PC ----

struct Net {
    generation: u64,
    client: Option<Arc<Client>>,
}

static NET: Mutex<Net> = Mutex::new(Net { generation: 0, client: None });

fn client() -> Option<Arc<Client>> {
    NET.lock().ok().and_then(|n| n.client.clone())
}

fn hello_json() -> Value {
    ask_main(|| {
        let (level, charging, _) = device::battery_text();
        let dev = objc2_ui_kit::UIDevice::currentDevice(MainThreadMarker::new().unwrap());
        json!({
            "device": "iPhone", "model": machine(), "os": dev.systemVersion().to_string(), "app": env!("CARGO_PKG_VERSION"),
            "kinds": actions::KINDS, "battery": if level < 0.0 { Value::Null } else { json!(level) }, "charging": charging,
        })
    })
}

fn machine() -> String {
    unsafe {
        let mut buf = [0u8; 64];
        let mut len = buf.len();
        let name = b"hw.machine\0";
        if libc::sysctlbyname(name.as_ptr().cast(), buf.as_mut_ptr().cast(), &mut len, std::ptr::null_mut(), 0) != 0 {
            return "iPhone".into();
        }
        String::from_utf8_lossy(&buf[..len.saturating_sub(1)]).into_owned()
    }
}

/// (Re)connects to the paired PC: a new generation ends the old loop.
fn connect() {
    let generation = {
        let mut n = NET.lock().unwrap();
        n.generation += 1;
        n.client = None;
        n.generation
    };
    match Client::new(&pairing()) {
        Err(_) => {
            with(|a| a.ui.set_link("Not paired", None));
        }
        Ok(c) => {
            let c = Arc::new(c);
            NET.lock().unwrap().client = Some(c.clone());
            with(|a| a.ui.set_link("Connecting", None));
            std::thread::spawn(move || net_loop(generation, c));
        }
    }
}

fn current(generation: u64) -> bool {
    NET.lock().map(|n| n.generation == generation).unwrap_or(false)
}

fn net_loop(generation: u64, c: Arc<Client>) {
    let mut last_hello: Option<Instant> = None;
    // The first poll asks for nothing newer than anything: it only learns where the PC's list stands,
    // so what queued up while the app was closed is not replayed.
    let mut since: i64 = i64::MAX / 2;
    let mut first = true;
    while current(generation) {
        if last_hello.map_or(true, |t| t.elapsed() >= HELLO_EVERY) {
            match c.hello(&hello_json()) {
                Ok(v) => {
                    last_hello = Some(Instant::now());
                    on_main(move || {
                        with(|a| a.ui.set_link(&format!("Linked, J.A.I. {v}"), Some(true)));
                        refresh_battery();
                    });
                }
                Err(e) => {
                    on_main(move || {
                        with(|a| a.ui.set_link(&e, Some(false)));
                    });
                    std::thread::sleep(Duration::from_secs(5));
                    continue;
                }
            }
        }
        match c.events(since, if first { 0 } else { 25 }) {
            Ok(ev) => {
                since = ev.next;
                if !std::mem::replace(&mut first, false) {
                    for act in ev.actions {
                        let c = c.clone();
                        on_main(move || run_action(act, c));
                    }
                }
            }
            Err(e) => {
                on_main(move || {
                        with(|a| a.ui.set_link(&e, Some(false)));
                    });
                last_hello = None;
                std::thread::sleep(Duration::from_secs(5));
            }
        }
    }
}

/// Every action is answered, truthfully, once the phone knows how it went.
fn run_action(act: actions::Action, c: Arc<Client>) {
    let id = act.id;
    let done: device::Done = {
        let c = c.clone();
        Box::new(move |ok, detail| {
            std::thread::spawn(move || {
                let _ = c.ack(id, ok, &detail);
            });
        })
    };
    match actions::plan(&act, &prefs()) {
        Plan::Fail(e) => done(false, e),
        Plan::Url(u) => device::open_url(&u, done),
        Plan::Contact { name, kind, args } => device::find_number(name, move |r| {
            on_main(move || match r.and_then(|n| actions::url_for(&kind, &n, &args)) {
                Ok(u) => device::open_url(&u, done),
                Err(e) => done(false, e),
            })
        }),
        Plan::Native(Native::Show(t)) => {
            with(|a| a.ui.set_jai(&t));
            if UIApplication::sharedApplication(MainThreadMarker::new().unwrap()).applicationState() != UIApplicationState::Active {
                device::run(Native::Timer { seconds: 1, label: t }, Box::new(|_, _| {}));
            }
            done(true, "Shown.".into());
        }
        Plan::Native(Native::Speak(t)) => {
            std::thread::spawn(move || match c.tts(&t) {
                Ok(w) => on_main(move || match speak(&w) {
                    Ok(()) => done(true, "Spoken.".into()),
                    Err(e) => done(false, e),
                }),
                Err(e) => done(false, e),
            });
        }
        Plan::Native(Native::Locate) => locate(Some(done)),
        Plan::Native(n) => device::run(n, done),
    }
}

// ---- state of the one screen ----

struct Settings {
    link: Retained<UITextField>,
    hands_free: Retained<UISwitch>,
    location: Retained<UISwitch>,
    speak: Retained<UISwitch>,
    alarm_on: Retained<UISwitch>,
    alarm_name: Retained<UITextField>,
    note: Retained<UILabel>,
    vc: Retained<UIViewController>,
}

struct App {
    ui: Ui,
    window: Retained<UIWindow>,
    settings: Option<Settings>,
    mic: Option<audio::Mic>,
    player: Option<Retained<AVAudioPlayer>>,
    /// A hands-free session: after each answer J.A.I. listens again.
    session: bool,
    pressed: Option<Instant>,
    pending_listen: bool,
    turn: u64,
    manager: Option<Retained<CLLocationManager>>,
    locate_done: Option<device::Done>,
    share_location: bool,
    delegate: Retained<Delegate>,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Runs `f` on the app. Calls from inside `f` to `with` again would panic: UIKit callbacks that
/// can re-enter (a delegate called while a view changes) are taken after the borrow ends.
fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

fn refresh_battery() {
    let (level, _, _) = device::battery_text();
    let t = if level < 0.0 { String::new() } else { format!("{} %", (level * 100.0).round() as i32) };
    with(|a| a.ui.set_battery(&t));
}

fn set_state(s: St) {
    with(|a| a.ui.set_state(s));
}

fn say(you: Option<&str>, jai: &str) {
    with(|a| {
        if let Some(y) = you {
            a.ui.set_you(y);
        }
        a.ui.set_jai(jai);
    });
}

// ---- listening, asking, answering ----

fn begin_listen(hands_free: bool) {
    let Some(c) = client() else {
        return say(None, "Pair with your PC first: open SET and paste the link.");
    };
    drop(c);
    let started = with(|a| {
        if a.mic.is_some() {
            return Ok(());
        }
        if let Some(p) = a.player.take() {
            unsafe { p.stop() };
        }
        a.turn += 1;
        let turn = a.turn;
        let mic = audio::Mic::start(hands_free, move |ev| match ev {
            audio::Ev::Level(l) => on_main(move || {
                with(|a| {
                    if a.turn == turn && a.ui.state.get() == St::Listening {
                        a.ui.core.set_level(l)
                    }
                });
            }),
            audio::Ev::End => on_main(move || finish_listen(turn)),
            audio::Ev::Silent => on_main(move || cancel_listen(turn, "I heard nothing.")),
        })?;
        a.mic = Some(mic);
        a.session = hands_free;
        a.ui.set_state(St::Listening);
        Ok::<(), String>(())
    });
    if let Some(Err(e)) = started {
        say(None, &e);
        set_state(St::Idle);
    }
}

fn cancel_listen(turn: u64, why: &str) {
    let ok = with(|a| {
        if a.turn != turn {
            return false;
        }
        if let Some(m) = a.mic.take() {
            m.stop();
        }
        a.session = false;
        a.ui.set_state(St::Idle);
        true
    });
    if ok == Some(true) {
        say(None, why);
    }
}

fn finish_listen(turn: u64) {
    let taken = with(|a| {
        if a.turn != turn {
            return None;
        }
        a.mic.take().map(|m| m.stop())
    })
    .flatten();
    let Some(samples) = taken else { return };
    if samples.len() < pcm::MIN_SAMPLES {
        set_state(St::Idle);
        with(|a| a.session = false);
        return say(None, "That was too short.");
    }
    let Some(c) = client() else { return set_state(St::Idle) };
    set_state(St::Thinking);
    std::thread::spawn(move || {
        let r = c.voice(&pcm::to_bytes(&samples));
        on_main(move || got_reply(r));
    });
}

fn ask_text(text: String) {
    let Some(c) = client() else {
        return say(None, "Pair with your PC first: open SET and paste the link.");
    };
    say(Some(&text), "");
    set_state(St::Thinking);
    std::thread::spawn(move || {
        let r = c.chat(&text);
        on_main(move || got_reply(r));
    });
}

fn got_reply(r: Result<Reply, String>) {
    match r {
        Err(e) => {
            with(|a| a.session = false);
            set_state(St::Idle);
            say(None, &e);
        }
        Ok(r) => {
            if !r.heard.is_empty() {
                with(|a| a.ui.set_you(&r.heard));
            }
            let shown = if !r.error.is_empty() { r.error.clone() } else { r.reply.clone() };
            say(None, &shown);
            match r.wav {
                Some(w) if get_flag("speak_on_phone", true) => {
                    if let Err(e) = speak(&w) {
                        say(None, &format!("{shown} ({e})"));
                        after_answer();
                    }
                }
                _ => after_answer(),
            }
        }
    }
}

/// Back to rest, or to listening again in a hands-free session.
fn after_answer() {
    let again = with(|a| {
        a.ui.set_state(St::Idle);
        a.session && get_flag("hands_free_again", true)
    });
    if again == Some(true) {
        begin_listen(true);
    } else {
        with(|a| a.session = false);
    }
}

fn speak(wav: &[u8]) -> Result<(), String> {
    let p = audio::play(wav)?;
    let turn = with(|a| {
        a.player = Some(p);
        a.turn += 1;
        a.ui.set_state(St::Speaking);
        a.turn
    })
    .ok_or("not ready")?;
    after(70, move || speak_tick(turn));
    Ok(())
}

fn speak_tick(turn: u64) {
    let playing = with(|a| {
        if a.turn != turn {
            return None;
        }
        let p = a.player.as_ref()?;
        if unsafe { p.isPlaying() } {
            a.ui.core.set_level(audio::voice_level(p));
            Some(true)
        } else {
            a.player = None;
            Some(false)
        }
    })
    .flatten();
    match playing {
        Some(true) => after(70, move || speak_tick(turn)),
        Some(false) => after_answer(),
        None => {}
    }
}

// ---- location ----

fn locate(done: Option<device::Done>) {
    let mtm = MainThreadMarker::new().unwrap();
    with(|a| {
        if let Some(d) = a.locate_done.take() {
            d(false, "Replaced by a newer request.".into());
        }
        a.locate_done = done;
        let m = a.manager.get_or_insert_with(|| {
            let m = unsafe { CLLocationManager::new() };
            unsafe { m.setDelegate(Some(ProtocolObject::from_ref(&*a.delegate))) };
            m
        });
        let _ = mtm;
        unsafe {
            if m.authorizationStatus() == CLAuthorizationStatus::NotDetermined {
                m.requestWhenInUseAuthorization();
            } else {
                m.requestLocation();
            }
        }
    });
}

fn located(loc: &CLLocation) {
    let c = unsafe { loc.coordinate() };
    let opt = |v: f64| if v < 0.0 || v.is_nan() { Value::Null } else { json!(v) };
    let sample = json!({
        "latitude": c.latitude, "longitude": c.longitude, "accuracy": opt(unsafe { loc.horizontalAccuracy() }),
        "altitude": unsafe { loc.altitude() }, "speed": opt(unsafe { loc.speed() }), "heading": opt(unsafe { loc.course() }),
    });
    let done = with(|a| a.locate_done.take()).flatten();
    if let Some(cl) = client() {
        std::thread::spawn(move || {
            let r = cl.location(&sample);
            if let Some(d) = done {
                match r {
                    Ok(()) => d(true, "Location sent.".into()),
                    Err(e) => d(false, e),
                }
            }
        });
    } else if let Some(d) = done {
        d(false, "Not paired.".into());
    }
}

// ---- the delegate: UIKit's callbacks and the screen's keys ----

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = ()]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl UIApplicationDelegate for Delegate {
        #[unsafe(method(application:didFinishLaunchingWithOptions:))]
        fn did_finish(&self, _app: &UIApplication, _opts: Option<&NSDictionary<UIApplicationLaunchOptionsKey, AnyObject>>) -> bool {
            build_screen(self);
            true
        }

        #[unsafe(method(applicationDidBecomeActive:))]
        fn did_become_active(&self, _app: &UIApplication) {
            refresh_battery();
            if with(|a| std::mem::take(&mut a.pending_listen)) == Some(true) {
                begin_listen(true);
            }
            if get_flag("share_location", false) {
                locate(None);
            }
        }

        #[unsafe(method(application:openURL:options:))]
        fn open_url(&self, _app: &UIApplication, url: &NSURL, _o: &NSDictionary<UIApplicationOpenURLOptionsKey, AnyObject>) -> bool {
            let s = url.absoluteString().map(|s| s.to_string()).unwrap_or_default();
            handle_link(&s)
        }
    }

    unsafe impl UNUserNotificationCenterDelegate for Delegate {
        // A timer that fires while the app is open still shows and sounds.
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn will_present(&self, _c: &UNUserNotificationCenter, _n: &UNNotification, done: &block2::DynBlock<dyn Fn(UNNotificationPresentationOptions)>) {
            done.call((UNNotificationPresentationOptions::Banner | UNNotificationPresentationOptions::Sound | UNNotificationPresentationOptions::List,));
        }
    }

    unsafe impl CLLocationManagerDelegate for Delegate {
        #[unsafe(method(locationManager:didUpdateLocations:))]
        fn did_update(&self, _m: &CLLocationManager, locs: &NSArray<CLLocation>) {
            if let Some(l) = locs.lastObject() {
                located(&l);
            }
        }

        #[unsafe(method(locationManager:didFailWithError:))]
        fn did_fail(&self, _m: &CLLocationManager, e: &NSError) {
            if let Some(Some(d)) = with(|a| a.locate_done.take()) {
                d(false, e.localizedDescription().to_string());
            }
        }

        #[unsafe(method(locationManagerDidChangeAuthorization:))]
        fn did_change_auth(&self, m: &CLLocationManager) {
            let pending = with(|a| a.locate_done.is_some() || a.share_location).unwrap_or(false);
            let st = unsafe { m.authorizationStatus() };
            if pending && (st == CLAuthorizationStatus::AuthorizedWhenInUse || st == CLAuthorizationStatus::AuthorizedAlways) {
                unsafe { m.requestLocation() };
            }
        }
    }

    impl Delegate {
        #[unsafe(method(talkDown))]
        fn talk_down(&self) {
            let hf = with(|a| {
                a.pressed = Some(Instant::now());
                a.ui.state.get() == St::Listening && a.session
            });
            // Speaking: a press breaks in. A hands-free session being listened to: the key ends it on release.
            if hf == Some(true) {
                return;
            }
            with(|a| {
                if let Some(p) = a.player.take() {
                    unsafe { p.stop() };
                }
            });
            begin_listen(false);
        }

        #[unsafe(method(talkUp))]
        fn talk_up(&self) {
            let held = with(|a| a.pressed.take().map(|t| t.elapsed())).flatten().unwrap_or_default();
            let (turn, session, listening) = with(|a| (a.turn, a.session, a.mic.is_some())).unwrap_or((0, false, false));
            if !listening {
                return;
            }
            if session || held >= Duration::from_millis(400) {
                // Hold released, or a tap that ends a hands-free session: send what was heard.
                finish_listen(turn);
            } else {
                // A tap: stay on the line, J.A.I. decides when the sentence is over.
                with(|a| {
                    a.session = true;
                    if let Some(m) = &a.mic {
                        m.set_hands_free(true);
                    }
                });
            }
        }

        #[unsafe(method(talkCancel))]
        fn talk_cancel(&self) {
            let turn = with(|a| a.turn).unwrap_or(0);
            cancel_listen(turn, "");
        }

        #[unsafe(method(typed))]
        fn typed(&self) {
            let t = with(|a| {
                let t = a.ui.field.text().map(|s| s.to_string()).unwrap_or_default();
                a.ui.field.setText(None);
                t
            })
            .unwrap_or_default();
            let t = t.trim().to_string();
            if !t.is_empty() {
                ask_text(t);
            }
        }

        #[unsafe(method(openSettings))]
        fn open_settings(&self) {
            show_settings(self);
        }

        #[unsafe(method(closeSettings))]
        fn close_settings(&self) {
            with(|a| {
                if let Some(s) = &a.settings {
                    s.vc.dismissViewControllerAnimated_completion(true, None);
                }
            });
        }

        #[unsafe(method(pairNow))]
        fn pair_now(&self) {
            let t = with(|a| a.settings.as_ref().and_then(|s| s.link.text()).map(|s| s.to_string())).flatten().unwrap_or_default();
            let ok = handle_link(&t);
            with(|a| {
                if let Some(s) = &a.settings {
                    ui::set_caps(&s.note, if ok { "Paired. Connecting to your PC." } else { "That is not a pairing link." });
                }
            });
        }

        #[unsafe(method(settingChanged))]
        fn setting_changed(&self) {
            with(|a| {
                let Some(s) = &a.settings else { return };
                put_flag("hands_free_again", s.hands_free.isOn());
                put_flag("share_location", s.location.isOn());
                put_flag("speak_on_phone", s.speak.isOn());
                put_flag("alarm_via_shortcut", s.alarm_on.isOn());
                put_str("alarm_shortcut", &s.alarm_name.text().map(|t| t.to_string()).unwrap_or_default());
                a.share_location = s.location.isOn();
            });
            if get_flag("share_location", false) {
                locate(None);
            }
        }
    }
);

fn handle_link(s: &str) -> bool {
    match pair::parse(s) {
        Some(Link::Pair(p)) => {
            put_str("base", &p.base);
            put_str("key", &p.key);
            put_str("fp", &p.fp);
            connect();
            true
        }
        Some(Link::Listen) => {
            let active = UIApplication::sharedApplication(MainThreadMarker::new().unwrap()).applicationState() == UIApplicationState::Active;
            if active {
                begin_listen(true);
            } else {
                with(|a| a.pending_listen = true);
            }
            true
        }
        Some(Link::Done) => {
            say(None, "The Shortcut finished.");
            true
        }
        None => false,
    }
}

/// The core's clock ring keeps the local time, as it does on the PC: once a second.
fn tick_clock() {
    let secs = unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&now, &mut tm);
        (tm.tm_hour * 3600 + tm.tm_min * 60 + tm.tm_sec) as f64
    };
    with(|a| a.ui.core.set_time(secs));
    after(1000, tick_clock);
}

fn build_screen(d: &Delegate) {
    let mtm = d.mtm();
    let screen = UIScreen::mainScreen(mtm).bounds();
    let window = UIWindow::initWithFrame(UIWindow::alloc(mtm), screen);
    let vc = UIViewController::new(mtm);
    window.setRootViewController(Some(&vc));
    window.makeKeyAndVisible();
    let insets = window.safeAreaInsets();
    let (w, h) = (screen.size.width, screen.size.height);
    let target: &AnyObject = d.as_ref();
    let ui = Ui::build(mtm, w, h, insets.top, insets.bottom.max(8.0), target);
    vc.setView(Some(&ui.root));
    ui.set_link("Not paired", None);
    let demo = std::env::args().any(|a| a == "--demo") || std::env::var_os("JAI_DEMO").is_some();
    let delegate = d.retain();
    APP.with(|a| {
        *a.borrow_mut() = Some(App {
            ui,
            window,
            settings: None,
            mic: None,
            player: None,
            session: false,
            pressed: None,
            pending_listen: false,
            turn: 0,
            manager: None,
            locate_done: None,
            share_location: get_flag("share_location", false),
            delegate,
        })
    });
    UNUserNotificationCenter::currentNotificationCenter().setDelegate(Some(ProtocolObject::from_ref(d)));
    watch_keyboard();
    watch_interruptions();
    tick_clock();
    if demo {
        // A sample exchange without a PC, for the simulator's picture.
        with(|a| {
            a.ui.set_link("Demo, no PC", Some(true));
            a.ui.set_battery("82 %");
            a.ui.set_you("Set a timer for ten minutes and turn on the torch.");
            a.ui.set_jai("Done, Sir. The timer runs for ten minutes and the torch is on.");
        });
    } else {
        refresh_battery();
        if pairing().key.is_empty() {
            say(None, "Welcome, Sir. Open SET and paste the pairing link of your PC.");
        } else {
            connect();
        }
    }
}

/// The screen slides up with the keyboard so the field stays in sight.
fn watch_keyboard() {
    let block = RcBlock::new(|n: NonNull<NSNotification>| {
        let n = unsafe { n.as_ref() };
        let Some(info) = n.userInfo() else { return };
        let Some(v) = (unsafe { info.objectForKey(UIKeyboardFrameEndUserInfoKey) }) else { return };
        let Ok(v) = v.downcast::<objc2_foundation::NSValue>() else { return };
        let kb = unsafe { v.rectValue() };
        with(|a| {
            let (w, h) = a.ui.size;
            let overlap = (h - kb.origin.y).max(0.0);
            a.ui.root.setFrame(ui::rect(0.0, -overlap, w, h));
        });
    });
    unsafe {
        let _ = NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(Some(UIKeyboardWillChangeFrameNotification), None, None, &block);
    }
}

/// A phone call or Siri takes the microphone: the listening ends cleanly.
fn watch_interruptions() {
    let block = RcBlock::new(|_n: NonNull<NSNotification>| {
        let turn = with(|a| a.turn).unwrap_or(0);
        cancel_listen(turn, "Listening was interrupted.");
    });
    if let Some(name) = unsafe { AVAudioSessionInterruptionNotification } {
        unsafe {
            let _ = NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(Some(name), None, None, &block);
        }
    }
}

// ---- the settings sheet ----

const HOWTO: &str = "HEY SIRI, JAY\nOpen the Shortcuts app, tap +, add the action Open URLs and give it jai://listen, then name the Shortcut Jay. After that, Hey Siri, Jay opens J.A.I. and he starts listening (iOS asks to unlock the phone first).\n\nALARMS\nWithout a Shortcut an alarm is a notification with a sound. For a real alarm make a Shortcut named JAI Alarm: Get Text from Shortcut Input, then Create Alarm with that time. Then switch on Alarm via Shortcut above.\n\nPAIRING\nOn your PC open the pairing window and scan the IPHONE APP code with the camera, or paste the link here.";

fn show_settings(d: &Delegate) {
    let mtm = d.mtm();
    let existing = with(|a| a.settings.as_ref().map(|s| s.vc.clone())).flatten();
    if let Some(vc) = existing {
        with(|a| a.window.rootViewController().map(|r| r.presentViewController_animated_completion(&vc, true, None)));
        return;
    }
    let screen = UIScreen::mainScreen(mtm).bounds();
    let w = screen.size.width;
    let vc = UIViewController::new(mtm);
    vc.setModalPresentationStyle(UIModalPresentationStyle::PageSheet);
    let root = UIView::new(mtm);
    root.setBackgroundColor(Some(&ui::rgba((0.0, 0.0, 0.0), 1.0)));
    vc.setView(Some(&root));
    let scroll = UIScrollView::new(mtm);
    scroll.setFrame(ui::rect(0.0, 0.0, w, screen.size.height));
    scroll.setContentSize(objc2_core_foundation::CGSize::new(w, 900.0));
    root.addSubview(&scroll);
    let m = 20.0;
    let target: &AnyObject = d.as_ref();
    let mut y = 24.0;
    scroll.addSubview(&ui::caps(mtm, "Settings", "Michroma-Regular", 14.0, ui::ACCENT, 1.0, ui::rect(m, y, w - 120.0, 24.0)));
    let close = objc2_ui_kit::UIButton::buttonWithType(objc2_ui_kit::UIButtonType::Custom, mtm);
    close.setFrame(ui::rect(w - m - 70.0, y - 4.0, 70.0, 30.0));
    close.addSubview(&ui::caps(mtm, "Close", "Michroma-Regular", 9.0, (1.0, 1.0, 1.0), 1.0, ui::rect(0.0, 8.0, 70.0, 14.0)));
    unsafe { close.addTarget_action_forControlEvents(Some(target), sel!(closeSettings), UIControlEvents::TouchUpInside) };
    scroll.addSubview(&close);
    y += 44.0;

    let text_field = |y: f64, placeholder: &str, value: String| {
        let f = UITextField::new(mtm);
        f.setFrame(ui::rect(m, y, w - 2.0 * m, 38.0));
        f.setFont(Some(&ui::font("Barlow-Medium", 14.0)));
        f.setTextColor(Some(&ui::rgba((1.0, 1.0, 1.0), 1.0)));
        unsafe { f.setTintColor(Some(&ui::rgba(ui::ACCENT, 1.0))) };
        f.setBackgroundColor(Some(&ui::rgba((1.0, 1.0, 1.0), 0.07)));
        f.setAutocapitalizationType(objc2_ui_kit::UITextAutocapitalizationType::None);
        f.setAutocorrectionType(objc2_ui_kit::UITextAutocorrectionType::No);
        f.setKeyboardAppearance(objc2_ui_kit::UIKeyboardAppearance::Dark);
        f.setPlaceholder(Some(&NSString::from_str(placeholder)));
        f.setText(Some(&NSString::from_str(&value)));
        f
    };
    scroll.addSubview(&ui::caps(mtm, "PC link", "Michroma-Regular", 9.0, ui::ACCENT, 1.0, ui::rect(m, y, w, 14.0)));
    y += 20.0;
    let link = text_field(y, "jai://pair?u=...", String::new());
    scroll.addSubview(&link);
    y += 46.0;
    let pair_key = objc2_ui_kit::UIButton::buttonWithType(objc2_ui_kit::UIButtonType::Custom, mtm);
    pair_key.setFrame(ui::rect(m, y, 120.0, 34.0));
    let pl = ui::shape(Some((ui::ACCENT, 1.0)), None, 0.0);
    pl.setPath(Some(&ui::plate_path(120.0, 34.0, 8.0).CGPath()));
    pair_key.layer().addSublayer(&pl);
    let pt = ui::caps(mtm, "Pair", "Michroma-Regular", 10.0, (0.0, 0.0, 0.0), 1.0, ui::rect(0.0, 10.0, 120.0, 14.0));
    pt.setTextAlignment(objc2_ui_kit::NSTextAlignment::Center);
    pair_key.addSubview(&pt);
    unsafe { pair_key.addTarget_action_forControlEvents(Some(target), sel!(pairNow), UIControlEvents::TouchUpInside) };
    scroll.addSubview(&pair_key);
    let note = ui::caps(mtm, &if pairing().key.is_empty() { "Not paired".to_string() } else { format!("Paired with {}", pairing().base) }, "Michroma-Regular", 8.0, (1.0, 1.0, 1.0), 0.6, ui::rect(m + 132.0, y + 10.0, w - m * 2.0 - 132.0, 14.0));
    scroll.addSubview(&note);
    y += 54.0;

    let mut switch = |label: &str, on: bool| {
        scroll.addSubview(&ui::caps(mtm, label, "Michroma-Regular", 9.0, (1.0, 1.0, 1.0), 0.9, ui::rect(m, y + 8.0, w - 110.0, 16.0)));
        let s = UISwitch::new(mtm);
        s.setFrame(ui::rect(w - m - 51.0, y, 51.0, 31.0));
        s.setOn(on);
        s.setOnTintColor(Some(&ui::rgba(ui::ACCENT, 1.0)));
        unsafe { s.addTarget_action_forControlEvents(Some(target), sel!(settingChanged), UIControlEvents::ValueChanged) };
        scroll.addSubview(&s);
        y += 42.0;
        s
    };
    let hands_free = switch("Listen again after an answer", get_flag("hands_free_again", true));
    let location = switch("Share my location", get_flag("share_location", false));
    let speak = switch("Speak answers on the phone", get_flag("speak_on_phone", true));
    let alarm_on = switch("Alarm via Shortcut", get_flag("alarm_via_shortcut", false));
    let alarm_name = text_field(y, "Shortcut name", {
        let n = get_str("alarm_shortcut");
        if n.is_empty() { "JAI Alarm".into() } else { n }
    });
    unsafe { alarm_name.addTarget_action_forControlEvents(Some(target), sel!(settingChanged), UIControlEvents::EditingDidEnd) };
    scroll.addSubview(&alarm_name);
    y += 54.0;
    let how = UILabel::new(mtm);
    how.setFrame(ui::rect(m, y, w - 2.0 * m, 420.0));
    how.setNumberOfLines(0);
    ui::style(&how, "Barlow-Medium", 13.0, (1.0, 1.0, 1.0), 0.75);
    how.setText(Some(&NSString::from_str(HOWTO)));
    scroll.addSubview(&how);
    scroll.setContentSize(objc2_core_foundation::CGSize::new(w, y + 440.0));

    let present = vc.clone();
    with(|a| {
        a.settings = Some(Settings { link, hands_free, location, speak, alarm_on, alarm_name, note, vc });
        if let Some(r) = a.window.rootViewController() {
            r.presentViewController_animated_completion(&present, true, None);
        }
    });
}

/// UIApplicationMain with the delegate above; the app never returns.
pub fn run() {
    let mtm = MainThreadMarker::new().expect("main thread");
    let class = NSString::from_class(Delegate::class());
    UIApplication::main(None, Some(&class), mtm);
}
