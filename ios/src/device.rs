//! What the phone does when the PC asks: each plan of `actions.rs` carried out through the
//! iPhone's own frameworks. Every function ends in `done(ok, detail)` once the answer is known (a
//! link opened, a permission refused, a reminder saved), so the PC is told the truth.

use crate::actions::{secs_until, Due, Native};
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
use objc2_media_player::{MPMediaPlayback, MPMediaItemPropertyArtist, MPMediaItemPropertyTitle, MPMediaPropertyPredicate, MPMediaPredicateComparison, MPMediaQuery, MPMusicPlaybackState, MPMusicPlayerController};
use objc2_ui_kit::{UIApplication, UIApplicationState, UIControlEvents, UIDevice, UIDeviceBatteryState, UIImpactFeedbackGenerator, UIPasteboard, UIScreen, UISlider, UIView};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNMutableNotificationContent, UNNotificationRequest, UNNotificationSound, UNTimeIntervalNotificationTrigger,
    UNUserNotificationCenter,
};
use std::cell::RefCell;
use std::ffi::c_void;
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

/// A key of whatever plays on the phone, its Spotify too: what headphones send when they are tapped. (Apple keeps that to
/// itself: where it is gone one day, the phone's own music player is asked instead.)
fn remote(key: u32) -> bool {
    type Send = unsafe extern "C" fn(u32, *const c_void) -> bool;
    // SAFETY: a library of the phone's own, and its function by the name and the arguments it has had for years.
    unsafe {
        let library = libc::dlopen(c"/System/Library/PrivateFrameworks/MediaRemote.framework/MediaRemote".as_ptr(), libc::RTLD_LAZY);
        let send = if library.is_null() { std::ptr::null_mut() } else { libc::dlsym(library, c"MRMediaRemoteSendCommand".as_ptr()) };
        !send.is_null() && std::mem::transmute::<*mut c_void, Send>(send)(key, std::ptr::null())
    }
}

fn music(cmd: &str, query: &str, uri: &str) -> (bool, String) {
    if query.is_empty() {
        let key = match cmd {
            "play" => 0,
            "pause" => 1,
            "toggle" => 2,
            "next" => 4,
            "like" => 0x6a,
            _ => 5,
        };
        if remote(key) {
            // (Whether the player knows that one, the phone does not say.)
            return (true, if cmd == "like" { "I asked the phone's player to like it." } else { "Done." }.into());
        }
        if cmd == "like" {
            return (false, "The phone's player takes no such key.".into());
        }
    }
    unsafe {
        let p = MPMusicPlayerController::systemMusicPlayer();
        if !query.is_empty() && cmd == "play" {
            let q = NSString::from_str(query);
            for prop in [MPMediaItemPropertyTitle, MPMediaItemPropertyArtist] {
                let mq = MPMediaQuery::songsQuery();
                mq.addFilterPredicate(&MPMediaPropertyPredicate::predicateWithValue_forProperty_comparisonType(Some(&q), prop, MPMediaPredicateComparison::Contains));
                if mq.items().is_some_and(|i| i.count() > 0) {
                    p.setQueueWithQuery(&mq);
                    p.play();
                    return (true, format!("Playing {query} from the library."));
                }
            }
            // (Given the song itself, Spotify goes to it. Of a search it only shows what it found: one touch there starts that.)
            let found = uri.starts_with("spotify:track:");
            let spotify = if found { uri.to_string() } else { format!("spotify:search:{}", crate::pair::percent_encode(query)) };
            let there = NSURL::URLWithString(&NSString::from_str(&spotify)).filter(|url| UIApplication::sharedApplication(mtm()).canOpenURL(url));
            if there.is_some() {
                if UIApplication::sharedApplication(mtm()).applicationState() != UIApplicationState::Active {
                    return (false, "The phone opens Spotify only while J.A.I. is in front there.".into());
                }
                open_url(&spotify, Box::new(|_, _| {}));
                return (true, if found { format!("Spotify opens {query}.") } else { format!("Spotify shows {query}: one tap starts it.") });
            }
            return (false, format!("Nothing called {query} in the music library."));
        }
        match cmd {
            "play" => p.play(),
            "pause" => p.pause(),
            "toggle" => {
                if p.playbackState() == MPMusicPlaybackState::Playing {
                    p.pause()
                } else {
                    p.play()
                }
            }
            "next" => p.skipToNextItem(),
            _ => p.skipToPreviousItem(),
        }
        (true, format!("Music: {cmd}."))
    }
}

/// The phone's loudness: to this, or by so much. (Only its own slider may move it, so one is made that nobody sees.)
fn volume(to: Option<f32>, by: f32) -> (bool, String) {
    thread_local! {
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
        let level = to.unwrap_or(now + by).clamp(0.0, 1.0);
        let Some(slider) = view.subviews().iter().find_map(|v| v.downcast::<UISlider>().ok()) else { return (false, "The phone keeps its loudness to itself just now.".into()) };
        slider.setValue(level);
        slider.sendActionsForControlEvents(UIControlEvents::ValueChanged);
        (true, format!("Volume {} %.", (level * 100.0).round() as i32))
    })
}

/// A local notification in `seconds`; one with the same `id` replaces it (empty: a new one).
pub fn notify(title: &str, body: &str, seconds: f64, id: &str, done: Done) {
    let center = UNUserNotificationCenter::currentNotificationCenter();
    let (title, body, id) = (title.to_string(), body.to_string(), id.to_string());
    let c2 = center.clone();
    let cell = std::sync::Mutex::new(Some(done));
    let ask = RcBlock::new(move |granted: Bool, _e: *mut NSError| {
        let Some(done) = cell.lock().ok().and_then(|mut c| c.take()) else { return };
        if !granted.as_bool() {
            return done(false, "Notifications are off: allow them in Settings > J.A.I.".into());
        }
        let content = UNMutableNotificationContent::new();
        content.setTitle(&NSString::from_str(&title));
        content.setBody(&NSString::from_str(&body));
        content.setSound(Some(&UNNotificationSound::defaultSound()));
        let trigger = UNTimeIntervalNotificationTrigger::triggerWithTimeInterval_repeats(seconds.max(1.0), false);
        let id = if id.is_empty() { format!("jai-{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)) } else { id.clone() };
        let id = NSString::from_str(&id);
        let req = UNNotificationRequest::requestWithIdentifier_content_trigger(&id, &content, Some(&trigger));
        let cell = std::sync::Mutex::new(Some(done));
        let added = RcBlock::new(move |e: *mut NSError| {
            if let Some(d) = cell.lock().ok().and_then(|mut c| c.take()) {
                if e.is_null() { d(true, "Set.".into()) } else { d(false, "iOS refused the notification.".into()) }
            }
        });
        c2.addNotificationRequest_withCompletionHandler(&req, Some(&added));
    });
    center.requestAuthorizationWithOptions_completionHandler(UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound | UNAuthorizationOptions::Badge, &ask);
}

/// Seconds since midnight, local.
fn now_secs() -> u32 {
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        (tm.tm_hour * 3600 + tm.tm_min * 60 + tm.tm_sec) as u32
    }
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
        Native::Volume { to, by } => {
            let (ok, d) = volume(to, by);
            done(ok, d)
        }
        Native::Music { cmd, query, uri } => {
            let (ok, d) = music(&cmd, &query, &uri);
            done(ok, d)
        }
        Native::Timer { seconds, label } => {
            let body = if label.is_empty() { "Your timer is up.".to_string() } else { label };
            notify("J.A.I. timer", &body, seconds as f64, "", done)
        }
        Native::Alarm { hour, minute, label } => {
            let wait = secs_until(hour, minute, now_secs());
            let body = if label.is_empty() { format!("{hour:02}:{minute:02}") } else { label };
            notify("J.A.I. alarm", &body, wait as f64, "", Box::new(move |ok, d| done(ok, if ok { format!("Alarm notification for {hour:02}:{minute:02} (not a ringing alarm; make the Shortcut for that).") } else { d })))
        }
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
