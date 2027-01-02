//! What the phone does when the PC asks: each plan of `actions.rs` carried out through the
//! iPhone's own frameworks. Every function ends in `done(ok, detail)` once the answer is known (a
//! link opened, a permission refused, a reminder saved), so the PC is told the truth.

use crate::actions::{Due, Native};
use block2::RcBlock;
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyObject, Bool};
use objc2::{class, msg_send, MainThreadMarker};
use objc2_avf_audio::{AVAudioSession, AVSpeechBoundary, AVSpeechSynthesisVoice, AVSpeechSynthesizer, AVSpeechUtterance};
use objc2_av_foundation::{AVCaptureDevice, AVCaptureTorchMode, AVMediaTypeVideo};
use objc2_contacts::{CNContact, CNContactPhoneNumbersKey, CNContactStore, CNEntityType};
use objc2_core_foundation::{CGFloat, CGPoint, CGRect, CGSize};
use objc2_event_kit::{EKEventStore, EKReminder};
use objc2_foundation::{NSArray, NSDateComponents, NSDictionary, NSError, NSString, NSURL};
use objc2_ui_kit::{UIApplication, UIControlEvents, UIDevice, UIDeviceBatteryState, UIImpactFeedbackGenerator, UIPasteboard, UIScreen, UISlider, UIView};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNMutableNotificationContent, UNNotificationRequest, UNNotificationSound, UNTimeIntervalNotificationTrigger,
    UNUserNotificationCenter,
};
use std::cell::RefCell;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::Duration;

pub type Done = Box<dyn FnOnce(bool, String) + Send>;

fn mtm() -> MainThreadMarker {
    MainThreadMarker::new().expect("device actions run on the main thread")
}

pub fn battery_text() -> (f32, bool, String) {
    let d = UIDevice::currentDevice(mtm());
    d.setBatteryMonitoringEnabled(true);
    let level = d.batteryLevel();
    let charging = matches!(d.batteryState(), UIDeviceBatteryState::Charging | UIDeviceBatteryState::Full);
    let text = if level < 0.0 {
        "unknown (simulator)".to_string()
    } else {
        format!("{} %{}", (level * 100.0).round() as i32, if charging { ", charging" } else { "" })
    };
    (level, charging, text)
}

pub fn open_url(url: &str, done: Done) {
    let Some(u) = NSURL::URLWithString(&NSString::from_str(url)) else {
        return done(false, "That is not a valid link.".into());
    };
    let cell = std::sync::Mutex::new(Some(done));
    let block = RcBlock::new(move |ok: Bool| {
        if let Some(d) = cell.lock().ok().and_then(|mut c| c.take()) {
            if ok.as_bool() {
                d(true, "Opened.".into());
            } else {
                d(false, "iOS did not open it (is the app installed, or did Sir cancel?).".into());
            }
        }
    });
    unsafe { UIApplication::sharedApplication(mtm()).openURL_options_completionHandler(&u, &NSDictionary::new(), Some(&block)) };
}

/// Runs a permission request that answers through a block, waiting on a background thread.
fn wait_for(rx: mpsc::Receiver<(bool, String)>) -> (bool, String) {
    rx.recv_timeout(Duration::from_secs(60)).unwrap_or((false, "No answer to the permission question.".into()))
}

/// A contact's first phone number by name. Off the main thread: the store blocks.
pub fn find_number(name: String, then: impl FnOnce(Result<String, String>) + Send + 'static) {
    std::thread::spawn(move || {
        let (tx, rx) = mpsc::channel();
        let store = unsafe { CNContactStore::new() };
        let block = RcBlock::new(move |ok: Bool, _e: *mut NSError| {
            let _ = tx.send((ok.as_bool(), String::new()));
        });
        unsafe { store.requestAccessForEntityType_completionHandler(CNEntityType::Contacts, &block) };
        if !wait_for(rx).0 {
            return then(Err("Contacts access is off: allow it in Settings > J.A.I.".into()));
        }
        let found = unsafe {
            let pred = CNContact::predicateForContactsMatchingName(&NSString::from_str(&name));
            let key: &NSString = CNContactPhoneNumbersKey;
            let keys = NSArray::from_slice(&[objc2::runtime::ProtocolObject::from_ref(key)]);
            store.unifiedContactsMatchingPredicate_keysToFetch_error(&pred, &keys)
        };
        then(match found {
            Ok(list) => list
                .iter()
                .find_map(|c| unsafe { c.phoneNumbers().firstObject().map(|p| p.value().stringValue().to_string()) })
                .ok_or_else(|| format!("{name} is not in the contacts with a number.")),
            Err(e) => Err(e.localizedDescription().to_string()),
        });
    });
}

pub fn torch(on: bool, level: f32) -> (bool, String) {
    unsafe {
        let Some(t) = AVMediaTypeVideo else { return (false, "No camera.".into()) };
        let Some(d) = AVCaptureDevice::defaultDeviceWithMediaType(t) else { return (false, "This iPhone has no torch.".into()) };
        if !d.hasTorch() || d.lockForConfiguration().is_err() {
            return (false, "The torch is not available.".into());
        }
        let r = if on {
            d.setTorchModeOnWithLevel_error(level.clamp(0.01, 1.0))
        } else {
            d.setTorchMode(AVCaptureTorchMode::Off);
            Ok(())
        };
        d.unlockForConfiguration();
        match r {
            Ok(()) => (true, format!("Torch {}.", if on { "on" } else { "off" })),
            Err(e) => (false, e.localizedDescription().to_string()),
        }
    }
}

/// The phone's loudness: to this, or by so much, or back to what it was before it was muted. (Only its own slider may move it, so one is made that nobody sees.)
fn volume(to: Option<f32>, by: f32, back: bool) -> (bool, String) {
    thread_local! {
        static BEFORE: std::cell::Cell<f32> = const { std::cell::Cell::new(0.4) };
        static SLIDER: RefCell<Option<Retained<UIView>>> = const { RefCell::new(None) };
    }
    SLIDER.with(|kept| {
        let mut kept = kept.borrow_mut();
        // SAFETY: on the main thread; the view lies far outside the window.
        let (view, now) = unsafe {
            let view = kept.get_or_insert_with(|| {
                let new: Allocated<AnyObject> = msg_send![class!(MPVolumeView), alloc];
                let view: Retained<AnyObject> = msg_send![new, initWithFrame: CGRect::new(CGPoint::new(-2000.0, -2000.0), CGSize::new(100.0, 40.0))];
                let view: Retained<UIView> = Retained::cast_unchecked(view);
                if let Some(window) = UIApplication::sharedApplication(mtm()).keyWindow() {
                    window.addSubview(&view);
                }
                view
            });
            (view.clone(), AVAudioSession::sharedInstance().outputVolume())
        };
        let level = if back { if now > 0.01 { now } else { BEFORE.get() } } else { to.unwrap_or(now + by).clamp(0.0, 1.0) };
        if level < 0.01 && now > 0.01 {
            BEFORE.set(now);
        }
        let Some(slider) = view.subviews().iter().find_map(|v| v.downcast::<UISlider>().ok()) else { return (false, "The phone keeps its loudness to itself just now.".into()) };
        slider.setValue(level);
        slider.sendActionsForControlEvents(UIControlEvents::ValueChanged);
        (true, format!("Volume {} %.", (level * 100.0).round() as i32))
    })
}

/// A local notification in `seconds`; one with the same `id` replaces it (empty: a new one).
pub fn notify(title: &str, body: &str, seconds: f64, id: &str, done: Done) {
    notes(title, body, seconds, id, false, done);
}

/// What he has to tell stands there once, whichever way it came (`quiet`: without a sound).
pub fn tells(text: &str, quiet: bool) {
    notes("J.A.I.", text, 1.0, text, quiet, Box::new(|_, _| {}));
}

/// How many of `says_later` wait at most.
const LATER: usize = 7;

/// What he says by himself, each at its moment (s since 1970), whether the app runs then or not: these, and none of those from before. (Sir is
/// asked for the leave to once for all of them, and may take his time: by then it may be others.)
pub fn says_later(all: Vec<(f64, String)>) {
    static LATEST: AtomicUsize = AtomicUsize::new(0);
    let (this, named) = (LATEST.fetch_add(1, Ordering::AcqRel) + 1, |n: usize| format!("later{n}"));
    let before: Vec<_> = (0..LATER).map(|n| NSString::from_str(&named(n))).collect();
    UNUserNotificationCenter::currentNotificationCenter().removePendingNotificationRequestsWithIdentifiers(&NSArray::from_retained_slice(&before));
    if all.is_empty() {
        return;
    }
    may_tell(move |granted| {
        let now = crate::alarms::now() as f64 / 1000.0;
        for (n, (at, text)) in all.iter().take(LATER).enumerate().filter(|(_, (at, _))| granted && *at > now && LATEST.load(Ordering::Acquire) == this) {
            adds("J.A.I.", text, at - now, &named(n), false, Box::new(|_, _| {}));
        }
    });
}

fn notes(title: &str, body: &str, seconds: f64, id: &str, quiet: bool, done: Done) {
    let (title, body, id) = (title.to_string(), body.to_string(), id.to_string());
    let cell = std::sync::Mutex::new(Some(done));
    may_tell(move |granted| {
        let Some(done) = cell.lock().ok().and_then(|mut c| c.take()) else { return };
        if !granted {
            return done(false, "Notifications are off: allow them in Settings > J.A.I.".into());
        }
        adds(&title, &body, seconds, &id, quiet, done);
    });
}

/// Whether notifications of his are allowed: Sir is asked the first time.
fn may_tell(then: impl Fn(bool) + 'static) {
    let ask = RcBlock::new(move |granted: Bool, _e: *mut NSError| then(granted.as_bool()));
    UNUserNotificationCenter::currentNotificationCenter().requestAuthorizationWithOptions_completionHandler(UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound | UNAuthorizationOptions::Badge, &ask);
}

fn adds(title: &str, body: &str, seconds: f64, id: &str, quiet: bool, done: Done) {
    let content = UNMutableNotificationContent::new();
    content.setTitle(&NSString::from_str(title));
    content.setBody(&NSString::from_str(body));
    if !quiet {
        content.setSound(Some(&UNNotificationSound::defaultSound()));
    }
    let trigger = UNTimeIntervalNotificationTrigger::triggerWithTimeInterval_repeats(seconds.max(1.0), false);
    let id = if id.is_empty() { format!("jai-{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)) } else { id.to_string() };
    let req = UNNotificationRequest::requestWithIdentifier_content_trigger(&NSString::from_str(&id), &content, Some(&trigger));
    let cell = std::sync::Mutex::new(Some(done));
    let added = RcBlock::new(move |e: *mut NSError| {
        if let Some(d) = cell.lock().ok().and_then(|mut c| c.take()) {
            if e.is_null() { d(true, "Set.".into()) } else { d(false, "iOS refused the notification.".into()) }
        }
    });
    UNUserNotificationCenter::currentNotificationCenter().addNotificationRequest_withCompletionHandler(&req, Some(&added));
}

fn reminder(text: String, due: Option<Due>, done: Done) {
    std::thread::spawn(move || {
        let (tx, rx) = mpsc::channel();
        let store = unsafe { EKEventStore::new() };
        let block = RcBlock::new(move |ok: Bool, _e: *mut NSError| {
            let _ = tx.send((ok.as_bool(), String::new()));
        });
        unsafe { store.requestFullAccessToRemindersWithCompletion(RcBlock::as_ptr(&block)) };
        if !wait_for(rx).0 {
            return done(false, "Reminders access is off: allow it in Settings > J.A.I.".into());
        }
        unsafe {
            let r = EKReminder::reminderWithEventStore(&store);
            r.setTitle(Some(&NSString::from_str(&text)));
            let Some(cal) = store.defaultCalendarForNewReminders() else {
                return done(false, "There is no default reminders list.".into());
            };
            r.setCalendar(Some(&cal));
            if let Some(d) = due {
                let c = NSDateComponents::new();
                c.setYear(d.year as isize);
                c.setMonth(d.month as isize);
                c.setDay(d.day as isize);
                c.setHour(d.hour as isize);
                c.setMinute(d.minute as isize);
                r.setDueDateComponents(Some(&c));
            }
            match store.saveReminder_commit_error(&r, true) {
                Ok(()) => done(true, format!("Reminder saved in {}.", cal.title())),
                Err(e) => done(false, e.localizedDescription().to_string()),
            }
        }
    });
}

/// Carries out what needs no help from the app (everything but speak, show and locate).
pub fn run(plan: Native, done: Done) {
    let m = mtm();
    match plan {
        Native::Torch { on, level } => {
            let (ok, d) = torch(on, level);
            done(ok, d)
        }
        Native::Brightness(l) => {
            UIScreen::mainScreen(m).setBrightness(l as CGFloat);
            done(true, format!("Brightness {} %.", (l * 100.0).round() as i32));
        }
        Native::Clipboard(t) => {
            unsafe { UIPasteboard::generalPasteboard().setString(Some(&NSString::from_str(&t))) };
            done(true, "Copied.".into());
        }
        Native::Battery => {
            let (_, _, t) = battery_text();
            done(true, t)
        }
        Native::Volume { to, by, back } => {
            let (ok, d) = volume(to, by, back);
            done(ok, d)
        }
        Native::Music { cmd, query, uri, list, mixed } => crate::player::does(cmd, query, uri, list, mixed, done),
        Native::Timer { cmd, name, seconds } => crate::alarms::timer(cmd, name, seconds, None, done),
        Native::Alarms { stop } => _ = std::thread::spawn(move || {
            if stop {
                crate::alarms::silence();
            }
            let rings = crate::alarms::looks(false);
            done(rings, if rings { "It rings there.".into() } else { crate::alarms::NOT_ALLOWED.into() })
        }),
        Native::Reminder { text, due } => reminder(text, due, done),
        Native::Speak(_) | Native::Show(_) | Native::Locate | Native::Ring => done(false, "Handled by the app.".into()),
    }
}

thread_local! {
    /// The phone's own voice. (It stays: one that is let go falls silent.)
    static VOICE: RefCell<Option<Retained<AVSpeechSynthesizer>>> = const { RefCell::new(None) };
}

/// Nothing more of what the phone's own voice says.
pub fn hush() {
    // SAFETY: on the main thread, as `speak`.
    VOICE.with(|voice| _ = voice.borrow().as_ref().map(|voice| unsafe { voice.stopSpeakingAtBoundary(AVSpeechBoundary::Immediate) }));
}

/// Says it in the phone's own voice.
pub fn speak(text: &str) {
    VOICE.with(|voice| {
        // SAFETY: on the main thread, with a voice of the phone's own.
        unsafe {
            let words = AVSpeechUtterance::speechUtteranceWithString(&NSString::from_str(text));
            words.setVoice(AVSpeechSynthesisVoice::voiceWithLanguage(Some(&NSString::from_str("en-GB"))).as_deref());
            voice.borrow_mut().get_or_insert_with(|| AVSpeechSynthesizer::new()).speakUtterance(&words);
        }
    });
}

/// A small knock at the fingertip.
pub fn tap() {
    UIImpactFeedbackGenerator::new(mtm()).impactOccurred();
}

#[link(name = "AudioToolbox", kind = "framework")]
extern "C" {
    fn AudioServicesPlaySystemSound(id: u32);
}

/// One buzz of the vibration motor (kSystemSoundID_Vibrate).
pub fn vibrate() {
    unsafe { AudioServicesPlaySystemSound(4095) }
}
