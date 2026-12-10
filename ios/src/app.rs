//! The app: UIKit's delegate, the one screen and the settings sheet, and the flow between the
//! microphone, the PC and the phone's own actions. Everything UIKit runs on the main thread; the
//! network runs on threads of its own and comes back through `on_main`.

use crate::actions::{self, Native, Plan, Prefs};
use crate::net::{self, Client, PcStatus, Reply};
use crate::pair::{self, Link, Pairing};
use crate::ui::{self, St, Ui};
use crate::{audio, device, pcm, remote, scan, sign, wav};
use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchTime};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{define_class, sel, ClassType, Message, MainThreadMarker, MainThreadOnly};
use objc2_av_foundation::{AVCaptureConnection, AVCaptureMetadataOutput, AVCaptureMetadataOutputObjectsDelegate, AVMetadataMachineReadableCodeObject, AVMetadataObject};
use objc2_avf_audio::{AVAudioPlayer, AVAudioSessionInterruptionNotification};
use objc2_core_location::{CLAuthorizationStatus, CLLocation, CLLocationManager, CLLocationManagerDelegate};
use objc2_foundation::{
    NSArray, NSDictionary, NSError, NSNotification, NSNotificationCenter, NSObject, NSObjectProtocol, NSString, NSURL, NSUserDefaults,
};
use objc2_ui_kit::{
    UIAlertAction, UIAlertActionStyle, UIAlertController, UIAlertControllerStyle, UIApplication, UIApplicationDelegate, UIApplicationLaunchOptionsKey, UIApplicationOpenURLOptionsKey, UIApplicationState, UIControlEvents, UIKeyboardFrameEndUserInfoKey,
    UIKeyboardWillChangeFrameNotification, UIButton, UILabel, UIModalPresentationStyle, UIPasteboard, UIScreen, UIScrollView, UISwitch, UITextField, UIView,
    UIViewController, UIWindow,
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
            "expires": sign::installed(),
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
            link("Not paired", None, "Not paired yet.");
            with(|a| a.ui.set_paired(false));
        }
        Ok(c) => {
            let c = Arc::new(c);
            NET.lock().unwrap().client = Some(c.clone());
            link("Connecting", None, "Connecting to your PC…");
            with(|a| a.ui.set_paired(true));
            std::thread::spawn(move || net_loop(generation, c));
        }
    }
}

/// The link's state: a few words in the top bar (`lamp`: linked, failed, not known), the whole
/// of it in the setup sheet.
fn link(short: &str, lamp: Option<bool>, full: &str) {
    with(|a| {
        a.ui.set_link(short, lamp);
        a.link = full.to_string();
        if let Some(s) = &a.settings {
            s.note.setText(Some(&NSString::from_str(full)));
        }
    });
}

/// The top bar's words for a link that failed.
fn short(e: &str) -> &'static str {
    match e {
        net::REFUSED => "Key refused: pair again",
        e if e.starts_with("No connection") => "PC unreachable",
        _ => "PC error",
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
                Ok((v, pc)) => {
                    last_hello = Some(Instant::now());
                    let pc = if pc.is_empty() { "your PC".to_string() } else { pc };
                    // (Every line from here checks it is still the current link: an unpaired or
                    // replaced one must not speak for the new one.)
                    on_main(move || {
                        if current(generation) {
                            link(&format!("Linked · {pc}"), Some(true), &format!("Linked with {pc}, J.A.I. {v}."));
                        }
                    });
                }
                Err(e) => {
                    on_main(move || {
                        if current(generation) {
                            link(short(&e), Some(false), &e);
                        }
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
                        on_main(move || {
                            if current(generation) {
                                run_action(act, c);
                            }
                        });
                    }
                }
            }
            Err(e) => {
                on_main(move || {
                    if current(generation) {
                        link(short(&e), Some(false), &e);
                    }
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
        Plan::Native(Native::Ring) => ring(done),
        Plan::Native(Native::Show(t)) => {
            with(|a| a.ui.add(false, &t));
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
    /// The link's state in full, for the setup sheet.
    link: String,
    scanner: Option<scan::Scanner>,
    remote: Option<remote::Remote>,
    /// Which remote was opened last: an older one's refreshing stops.
    remote_gen: u64,
    /// Find my phone: the ring tone playing, and which ring it is.
    ringing: Option<Retained<AVAudioPlayer>>,
    ring_gen: u64,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Runs `f` on the app. Calls from inside `f` to `with` again would panic: UIKit callbacks that
/// can re-enter (a delegate called while a view changes) are taken after the borrow ends.
fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

fn set_state(s: St) {
    with(|a| a.ui.set_state(s));
}

/// Into the conversation: what Sir said (if anything) and J.A.I.'s line (if any).
fn say(you: Option<&str>, jai: &str) {
    with(|a| {
        if let Some(y) = you {
            a.ui.add(true, y);
        }
        a.ui.add(false, jai);
    });
}

const PAIR_FIRST: &str = "Pair with your PC first: tap SCAN CODE.";

// ---- listening, asking, answering ----

fn begin_listen(hands_free: bool) {
    let Some(c) = client() else {
        return say(None, PAIR_FIRST);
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
        return say(None, PAIR_FIRST);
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
                with(|a| a.ui.add(true, &r.heard));
            }
            let shown = if !r.error.is_empty() { r.error.clone() } else { r.reply.clone() };
            say(None, &shown);
            match r.wav {
                Some(w) if get_flag("speak_on_phone", true) => {
                    if let Err(e) = speak(&w) {
                        with(|a| a.ui.amend(&format!("{shown} ({e})")));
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

    unsafe impl AVCaptureMetadataOutputObjectsDelegate for Delegate {
        // (On the main queue: `scan::open` asks for it.)
        #[unsafe(method(captureOutput:didOutputMetadataObjects:fromConnection:))]
        fn did_read(&self, _o: &AVCaptureMetadataOutput, found: &NSArray<AVMetadataObject>, _c: &AVCaptureConnection) {
            let code = found.iter().find_map(|o| unsafe { o.downcast::<AVMetadataMachineReadableCodeObject>().ok()?.stringValue() });
            if let Some(code) = code {
                scanned(&code.to_string());
            }
        }
    }

    impl Delegate {
        #[unsafe(method(talkDown))]
        fn talk_down(&self) {
            // Ringing (find my phone): the key only stops it.
            if stop_ring() {
                return;
            }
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
            // (Unpaired, what was typed stays in the field for after the pairing.)
            if client().is_none() {
                return say(None, PAIR_FIRST);
            }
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
            show_settings();
        }

        // (A sheet is dismissed and a field let go outside `with`: the keyboard's going re-enters it.)
        #[unsafe(method(closeSettings))]
        fn close_settings(&self) {
            if let Some(vc) = with(|a| a.settings.as_ref().map(|s| s.vc.clone())).flatten() {
                vc.dismissViewControllerAnimated_completion(true, None);
            }
        }

        #[unsafe(method(scanCode))]
        fn scan_code(&self) {
            open_scanner();
        }

        #[unsafe(method(closeScan))]
        fn close_scan(&self) {
            close_scanner();
        }

        #[unsafe(method(pasteLink))]
        fn paste_link(&self) {
            let s = unsafe { UIPasteboard::generalPasteboard().string() }.map(|s| s.to_string()).unwrap_or_default();
            match pair::parse(s.trim()) {
                Some(Link::Pair(p)) => match unusable(&p) {
                    Some(why) => tell(why),
                    None => paired(p),
                },
                _ => tell("The clipboard holds no pairing link. Tap SCAN CODE and point the camera at the code on your PC."),
            }
        }

        #[unsafe(method(unpair))]
        fn unpair(&self) {
            for k in ["base", "key", "fp"] {
                put_str(k, "");
            }
            connect();
            tell("Unpaired. Tap SCAN CODE to pair again.");
        }

        #[unsafe(method(openRemote))]
        fn open_remote(&self) {
            open_remote(None);
        }

        #[unsafe(method(closeRemote))]
        fn close_remote(&self) {
            if let Some(vc) = with(|a| a.remote.as_ref().map(|r| r.vc.clone())).flatten() {
                vc.dismissViewControllerAnimated_completion(true, None);
            }
        }

        #[unsafe(method(pcKey:))]
        fn pc_key(&self, key: &UIButton) {
            press_pc_key(key);
        }

        #[unsafe(method(openOnPc))]
        fn open_on_pc(&self) {
            let Some(field) = with(|a| a.remote.as_ref().map(|r| r.app.clone())).flatten() else { return };
            let app = field.text().map(|t| t.to_string()).unwrap_or_default().trim().to_string();
            field.setText(None);
            field.resignFirstResponder();
            if !app.is_empty() {
                pc_send(json!({ "action": "open", "app": app }));
            }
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
            match unusable(&p) {
                Some(why) => tell(why),
                // (Opened from the Camera app, the link may start the app: the question waits for its screen.)
                None => after(400, move || confirm_pairing(p)),
            }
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
        Some(Link::Failed(why)) => {
            let why = if why.is_empty() { String::new() } else { format!(" ({why})") };
            say(None, &format!("A Shortcut could not run{why}. Make it in the Shortcuts app: SETUP lists the names J.A.I. uses."));
            true
        }
        None => false,
    }
}

/// Keeps a pairing and connects with it.
fn paired(p: Pairing) {
    put_str("base", &p.base);
    put_str("key", &p.key);
    put_str("fp", &p.fp);
    say(None, "Paired. Connecting to your PC…");
    connect();
}

/// Why a pairing cannot work: a home address on HTTPS needs the certificate's print, which an
/// older PC's browser code lacks.
fn unusable(p: &Pairing) -> Option<&'static str> {
    (p.fp.is_empty() && p.base.starts_with("https://") && pair::is_home(&p.base)).then_some("That code is from an older J.A.I.: scan the IPHONE APP code in the same window.")
}

/// A pairing link from outside the app (a web page, a message, the Camera app) waits for Sir's
/// yes with the address shown: a stranger's link must not take his phone over.
fn confirm_pairing(p: Pairing) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let host = p.base.trim_start_matches("https://").trim_start_matches("http://").to_string();
    let now = if pairing().key.is_empty() { "" } else { ", in place of the PC it is paired with now" };
    let alert = UIAlertController::alertControllerWithTitle_message_preferredStyle(
        Some(&NSString::from_str("Pair with this PC?")),
        Some(&NSString::from_str(&format!("J.A.I. will talk to {host}{now}. Pair only with your own PC."))),
        UIAlertControllerStyle::Alert,
        mtm,
    );
    let once = RefCell::new(Some(p));
    let yes = RcBlock::new(move |_: NonNull<UIAlertAction>| {
        if let Some(p) = once.borrow_mut().take() {
            paired(p);
        }
    });
    alert.addAction(&UIAlertAction::actionWithTitle_style_handler(Some(&NSString::from_str("Pair")), UIAlertActionStyle::Default, Some(&yes), mtm));
    alert.addAction(&UIAlertAction::actionWithTitle_style_handler(Some(&NSString::from_str("Cancel")), UIAlertActionStyle::Cancel, None, mtm));
    present(&alert);
}

/// A line about pairing: into the conversation (or onto the pairing card), and onto the setup
/// sheet while that is up, since it covers both.
fn tell(t: &str) {
    say(None, t);
    with(|a| a.settings.as_ref().filter(|s| s.vc.presentingViewController().is_some()).map(|s| s.note.setText(Some(&NSString::from_str(t)))));
}

/// Shows a sheet over whatever is on top (UIKit presents only one sheet from each controller).
fn present(vc: &UIViewController) {
    if vc.presentingViewController().is_some() {
        return;
    }
    let Some(mut top) = with(|a| a.window.rootViewController()).flatten() else { return };
    while let Some(p) = top.presentedViewController() {
        top = p;
    }
    top.presentViewController_animated_completion(vc, true, None);
}

// ---- pairing by camera ----

const NO_CAMERA: &str = "J.A.I. may not use the camera: allow it in Settings › J.A.I., or scan the code with the Camera app.";

fn open_scanner() {
    match scan::allowed() {
        Some(false) => return tell(NO_CAMERA),
        None => return scan::ask(|ok| if ok { open_scanner() } else { tell(NO_CAMERA) }),
        Some(true) => {}
    }
    let Some(d) = with(|a| a.delegate.clone()) else { return };
    match scan::open(d.mtm(), ProtocolObject::from_ref(&*d), (*d).as_ref()) {
        Ok(s) => {
            let vc = s.vc.clone();
            with(|a| a.scanner = Some(s));
            present(&vc);
        }
        Err(e) => tell(&e),
    }
}

fn close_scanner() {
    if let Some(s) = with(|a| a.scanner.take()).flatten() {
        s.stop();
        s.vc.dismissViewControllerAnimated_completion(true, None);
    }
}

/// What the camera read: one of J.A.I.'s codes pairs and closes the scanner (Sir pointed his own
/// camera at it, so no question is asked), anything else says why.
fn scanned(code: &str) {
    if with(|a| a.scanner.is_none()).unwrap_or(true) {
        return;
    }
    let why = match pair::parse(code) {
        Some(Link::Pair(p)) => match unusable(&p) {
            Some(why) => why,
            None => {
                close_scanner();
                return paired(p);
            }
        },
        _ => "That is not one of J.A.I.'s pairing codes: on your PC say “Jay, pair my phone”.",
    };
    with(|a| a.scanner.as_ref().map(|s| s.note.setText(Some(&NSString::from_str(why)))));
}

// ---- the PC remote ----
/// Opens the remote; `sample` stands in for the PC (the simulator's picture).
fn open_remote(sample: Option<PcStatus>) {
    let Some(d) = with(|a| a.delegate.clone()) else { return };
    let mtm = d.mtm();
    let r = remote::build(mtm, (*d).as_ref());
    let vc = r.vc.clone();
    let gen = with(|a| {
        a.remote = Some(r);
        a.remote_gen += 1;
        a.remote_gen
    })
    .unwrap_or(0);
    present(&vc);
    match sample {
        Some(s) => show_remote(Ok(s)),
        None if client().is_none() => show_remote(Err(PAIR_FIRST.into())),
        None => remote_tick(gen, true),
    }
}

/// Asks the PC for its state while this remote (`gen`) is up, every three seconds.
fn remote_tick(gen: u64, first: bool) {
    let up = with(|a| a.remote_gen == gen && (first || a.remote.as_ref().is_some_and(|r| r.vc.viewIfLoaded().and_then(|v| v.window()).is_some())));
    let Some(c) = client().filter(|_| up == Some(true)) else { return };
    std::thread::spawn(move || {
        let s = c.pc_status();
        on_main(move || {
            if with(|a| a.remote_gen == gen) == Some(true) {
                show_remote(s);
                after(3000, move || remote_tick(gen, false));
            }
        });
    });
}

fn show_remote(s: Result<PcStatus, String>) {
    with(|a| {
        let d = a.delegate.clone();
        if let Some(r) = a.remote.as_mut() {
            r.show(d.mtm(), &s, (*d).as_ref());
        }
    });
}

fn press_pc_key(key: &UIButton) {
    let tag = key.tag();
    let order = if (1..=remote::KEYS.len() as isize).contains(&tag) {
        let (name, action) = remote::KEYS[tag as usize - 1];
        if action == "sleep" {
            // Sleep cuts the link: it acts on a second press within four seconds.
            let sure = with(|a| {
                let r = a.remote.as_mut()?;
                let sure = r.armed.as_ref().is_some_and(|(k, t)| std::ptr::eq(&**k, key) && t.elapsed() < Duration::from_secs(4));
                r.armed = if sure { None } else { Some((key.retain(), Instant::now())) };
                Some(sure)
            })
            .flatten()
            .unwrap_or(false);
            ui::retitle(key, if sure { name } else { "Sure?" });
            if !sure {
                return after(4100, move || {
                    with(|a| {
                        let r = a.remote.as_mut()?;
                        if r.armed.as_ref().is_some_and(|(_, t)| t.elapsed() >= Duration::from_secs(4)) {
                            r.armed.take().map(|(k, _)| ui::retitle(&k, name))
                        } else {
                            None
                        }
                    });
                });
            }
        }
        json!({ "action": action })
    } else if tag >= remote::PROTOCOL_TAG {
        let name = with(|a| a.remote.as_ref().and_then(|r| r.protocols.get((tag - remote::PROTOCOL_TAG) as usize).cloned())).flatten();
        let Some(name) = name else { return };
        json!({ "action": "protocol", "protocol": name })
    } else {
        return;
    };
    pc_send(order);
}

/// One order to the PC; what it says comes back under the keys.
fn pc_send(order: Value) {
    let Some(c) = client() else { return remote_say(PAIR_FIRST) };
    remote_say("…");
    std::thread::spawn(move || {
        let r = c.pc_control(&order);
        on_main(move || remote_say(&r.unwrap_or_else(|e| e)));
    });
}

fn remote_say(t: &str) {
    with(|a| a.remote.as_ref().map(|r| r.say(t)));
}

// ---- find my phone ----

/// It rings at full strength, buzzes and flashes until the talk key is touched, for half a
/// minute at most (while the app is open: iOS lets no app ring from the background).
fn ring(done: device::Done) {
    stop_ring();
    let p = match audio::play(&wav::ring_tone()) {
        Ok(p) => p,
        Err(e) => return done(false, e),
    };
    unsafe {
        p.setNumberOfLoops(-1);
        p.setVolume(1.0);
    }
    let n = with(|a| {
        a.ring_gen += 1;
        a.ringing = Some(p);
        a.ring_gen
    })
    .unwrap_or(0);
    say(None, "Here I am, Sir. Touch the talk key to stop the ringing.");
    if UIApplication::sharedApplication(MainThreadMarker::new().unwrap()).applicationState() != UIApplicationState::Active {
        device::notify("J.A.I.", "Here I am: your phone is ringing.", 1.0, "", Box::new(|_, _| {}));
    }
    done(true, "It is ringing.".into());
    ring_tick(n, 0);
}

fn ring_tick(n: u64, i: u32) {
    if with(|a| a.ring_gen != n || a.ringing.is_none()).unwrap_or(true) {
        return;
    }
    if i >= 60 {
        stop_ring();
        return;
    }
    if i % 2 == 0 {
        device::vibrate();
    }
    let _ = device::torch(i % 2 == 0, 1.0);
    after(500, move || ring_tick(n, i + 1));
}

/// Stops the ringing; whether it was ringing.
fn stop_ring() -> bool {
    let Some(p) = with(|a| a.ringing.take()).flatten() else { return false };
    unsafe { p.stop() };
    let _ = device::torch(false, 0.0);
    true
}

/// Seconds since 1970 as the phone's local date: "Thu 17 Dec, 10:20".
fn local_date(secs: i64) -> String {
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::localtime_r(&(secs as libc::time_t), &mut tm) };
    const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    format!("{} {} {}, {:02}:{:02}", DAYS[tm.tm_wday.clamp(0, 6) as usize], tm.tm_mday, MONTHS[tm.tm_mon.clamp(0, 11) as usize], tm.tm_hour, tm.tm_min)
}

/// A day before the signature runs out the phone says so, even with J.A.I. closed.
fn warn_before_expiry() {
    let (Some(at), Ok(now)) = (sign::installed(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)) else { return };
    let wait = at - 86_400 - now.as_secs() as i64;
    if wait > 60 {
        let body = format!("J.A.I.'s signature runs out on {}: refresh it in SideStore or AltStore.", local_date(at));
        device::notify("J.A.I. runs out tomorrow", &body, wait as f64, "jai-expiry", Box::new(|_, _| {}));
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
    // `--demo [pair|remote|setup]`: a screen without a PC, for the simulator's pictures.
    let args: Vec<String> = std::env::args().collect();
    let demo = args.iter().position(|a| a == "--demo").map(|i| args.get(i + 1).cloned().unwrap_or_default()).or_else(|| std::env::var("JAI_DEMO").ok());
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
            link: "Not paired yet.".into(),
            scanner: None,
            remote: None,
            remote_gen: 0,
            ringing: None,
            ring_gen: 0,
        })
    });
    UNUserNotificationCenter::currentNotificationCenter().setDelegate(Some(ProtocolObject::from_ref(d)));
    watch_keyboard();
    watch_interruptions();
    tick_clock();
    match demo.as_deref() {
        None => {
            connect();
            warn_before_expiry();
        }
        Some("pair") => {
            with(|a| a.ui.set_paired(false));
        }
        Some(mode) => {
            with(|a| a.ui.set_paired(true));
            link("Linked · DESKTOP-1", Some(true), &format!("Linked with DESKTOP-1, J.A.I. {}.", env!("CARGO_PKG_VERSION")));
            say(Some("Set a timer for ten minutes and turn on the torch."), "Done, Sir. The timer runs for ten minutes and the torch is on.");
            say(Some("What is my PC doing?"), "It is at 12 % with Spotify playing, Sir. Nothing needs you.");
            match mode {
                "remote" => {
                    let sample = PcStatus {
                        pc: "DESKTOP-1".into(),
                        load: "CPU 12 %  ·  RAM 40 %  ·  GPU 45 °C".into(),
                        playing: "Spotify: Song — Band".into(),
                        protocols: vec!["Night".into(), "Focus".into(), "Gaming".into()],
                    };
                    after(400, move || open_remote(Some(sample)));
                }
                "setup" => after(400, show_settings),
                _ => {}
            }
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

// ---- the setup sheet ----

const HELP: &str = "HEY SIRI, JAY\nIn the Shortcuts app tap +, add Open URLs with jai://listen and name the Shortcut Jay. Then “Hey Siri, Jay” opens J.A.I. listening.\n\nYOUR PHONE'S SETTINGS\niOS lets no app switch Wi-Fi, Bluetooth or Focus, but Shortcuts can, and J.A.I. runs them. Make the ones you want, named exactly:\nJAI Wi-Fi On, JAI Wi-Fi Off (action Set Wi-Fi)\nJAI Bluetooth On / Off (Set Bluetooth)\nJAI Focus On / Off (Set Focus)\nJAI Low Power On / Off (Set Low Power Mode)\nJAI Dark Mode On / Off (Set Appearance)\nJAI Airplane Mode On / Off (Set Airplane Mode)\nJAI Mobile Data On / Off (Set Cellular Data)\nJAI Volume (Set Volume to the Shortcut Input)\nThen say “Jay, turn off Wi-Fi on my phone”.\n\nALARMS\nWithout a Shortcut an alarm is a notification with a sound. For a ringing alarm make a Shortcut named JAI Alarm: Get Text from Shortcut Input, then Create Alarm with that time, and switch on Alarm via Shortcut above.\n\nFIND MY PHONE\n“Jay, find my phone” makes it ring, buzz and flash for half a minute while J.A.I. is open.\n\nKEEPING IT INSTALLED\nAn app signed with a free Apple ID stops opening after seven days. SideStore signs it again on the phone by itself: install SideStore once from your PC with iloader, keep LocalDevVPN on, and add the automation from SideStore's guide. J.A.I. warns you a day before (section 04).";

fn show_settings() {
    let Some(d) = with(|a| a.delegate.clone()) else { return };
    let mtm = d.mtm();
    let target: &AnyObject = (*d).as_ref();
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
    scroll.addSubview(&ui::caps(mtm, "Setup", "Michroma-Regular", 14.0, ui::ACCENT, 1.0, ui::rect(m, y, iw - 100.0, 24.0)));
    scroll.addSubview(&ui::key(mtm, "Close", ui::rect(w - m - 84.0, y - 4.0, 84.0, 32.0), false, target, sel!(closeSettings)));
    y += 52.0;

    // 01: the link, and the three ways to change it.
    ui::section(mtm, &scroll, "01", "PC link", m, y, iw);
    let p = pairing();
    let note = ui::text(mtm, &with(|a| a.link.clone()).unwrap_or_default(), 15.0, 0.9);
    // (Two lines at least: a pairing error is said here too.)
    let h = ui::fit(&note, m, y + 26.0, iw).max(40.0);
    note.setFrame(ui::rect(m, y + 26.0, iw, h));
    y += 26.0 + h;
    scroll.addSubview(&note);
    if !p.key.is_empty() {
        let at = ui::text(mtm, &format!("Paired with {}", p.base), 13.0, 0.55);
        y += 4.0 + ui::fit(&at, m, y + 4.0, iw);
        scroll.addSubview(&at);
    }
    let third = (iw - 16.0) / 3.0;
    for (i, (title, action)) in [("Scan code", sel!(scanCode)), ("Paste link", sel!(pasteLink)), ("Unpair", sel!(unpair))].into_iter().enumerate() {
        scroll.addSubview(&ui::key(mtm, title, ui::rect(m + i as f64 * (third + 8.0), y + 12.0, third, 44.0), i == 0, target, action));
    }
    y += 12.0 + 44.0 + 28.0;

    let switch = |y: &mut f64, label: &str, on: bool| {
        let l = ui::text(mtm, label, 15.0, 0.9);
        l.setFrame(ui::rect(m, *y, iw - 64.0, 31.0));
        scroll.addSubview(&l);
        let s = UISwitch::new(mtm);
        s.setFrame(ui::rect(w - m - 51.0, *y, 51.0, 31.0));
        s.setOn(on);
        s.setOnTintColor(Some(&ui::rgba(ui::ACCENT, 1.0)));
        unsafe { s.addTarget_action_forControlEvents(Some(target), sel!(settingChanged), UIControlEvents::ValueChanged) };
        scroll.addSubview(&s);
        *y += 44.0;
        s
    };
    ui::section(mtm, &scroll, "02", "Voice", m, y, iw);
    y += 26.0;
    let hands_free = switch(&mut y, "Listen again after an answer", get_flag("hands_free_again", true));
    let speak = switch(&mut y, "Speak answers on the phone", get_flag("speak_on_phone", true));
    y += 16.0;

    ui::section(mtm, &scroll, "03", "Phone", m, y, iw);
    y += 26.0;
    let location = switch(&mut y, "Share my location with the PC", get_flag("share_location", false));
    let alarm_on = switch(&mut y, "Alarm via Shortcut", get_flag("alarm_via_shortcut", false));
    let alarm_name = UITextField::new(mtm);
    alarm_name.setFrame(ui::rect(m, y, iw, 44.0));
    ui::field_look(mtm, &alarm_name, "Shortcut name");
    let n = get_str("alarm_shortcut");
    alarm_name.setText(Some(&NSString::from_str(if n.is_empty() { "JAI Alarm" } else { &n })));
    unsafe { alarm_name.addTarget_action_forControlEvents(Some(target), sel!(settingChanged), UIControlEvents::EditingDidEnd) };
    scroll.addSubview(&alarm_name);
    y += 44.0 + 28.0;

    // 04: this install, and how long it keeps opening.
    ui::section(mtm, &scroll, "04", "This app", m, y, iw);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let signed = match sign::installed() {
        Some(at) => format!("Signed until {} ({} left).", local_date(at), sign::left(at, now)),
        None => "No signing profile (the simulator, or an App Store build).".into(),
    };
    let about = ui::text(mtm, &format!("J.A.I. for iPhone {}. {signed}", env!("CARGO_PKG_VERSION")), 15.0, 0.9);
    y += 26.0 + ui::fit(&about, m, y + 26.0, iw) + 28.0;
    scroll.addSubview(&about);

    ui::section(mtm, &scroll, "05", "Help", m, y, iw);
    let help = ui::text(mtm, HELP, 14.0, 0.8);
    y += 26.0 + ui::fit(&help, m, y + 26.0, iw);
    scroll.addSubview(&help);
    scroll.setContentSize(objc2_core_foundation::CGSize::new(w, y + 80.0));

    with(|a| a.settings = Some(Settings { hands_free, location, speak, alarm_on, alarm_name, note, vc: vc.clone() }));
    present(&vc);
}

/// UIApplicationMain with the delegate above; the app never returns.
pub fn run() {
    let mtm = MainThreadMarker::new().expect("main thread");
    let class = NSString::from_class(Delegate::class());
    UIApplication::main(None, Some(&class), mtm);
}
