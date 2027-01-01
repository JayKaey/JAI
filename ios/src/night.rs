//! The PC wakes the app. An iPhone carries a download on for an app that sleeps, and wakes that app once it is done. So one is begun when
//! Sir leaves the app, which the PC lets end as soon as his alarms are others than the app knows (`phone_alarms::waits`): a lesson that is
//! cancelled at night moves the alarm in time. (To the PC's worldwide address, whose certificate the phone can check by itself.)

use crate::alarms;
use crate::app::{on_main, PARTS};
use block2::RcBlock;
use objc2::rc::{autoreleasepool, Retained};
use objc2::runtime::{NSObjectProtocol, ProtocolObject};
use objc2::{define_class, msg_send, AnyThread};
use objc2_foundation::{NSArray, NSDate, NSError, NSHTTPURLResponse, NSMutableURLRequest, NSObject, NSString, NSURLSession, NSURLSessionConfiguration, NSURLSessionDelegate, NSURLSessionDownloadDelegate, NSURLSessionDownloadTask, NSURLSessionTask, NSURLSessionTaskDelegate, NSOperationQueue, NSURL};
use std::cell::RefCell;
use std::ptr::NonNull;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};

/// The phone knows the downloads of the app by this name, also while the app is not there.
const NAME: &str = "io.github.jaykaey.jai.alarms";
/// So long before an alarm it is worth waiting (ms): lessons are not cancelled earlier, and the phone is spared.
const BEFORE: i64 = 14 * 3_600_000;
/// So long after a wait that came to nothing the next one begins (s).
const LATER: f64 = 600.0;

define_class!(
    // SAFETY: a plain object that holds nothing. (It is asked on the main thread alone: the session's queue is the main one.)
    #[unsafe(super(NSObject))]
    #[name = "JaiNight"]
    struct Night;

    unsafe impl NSObjectProtocol for Night {}

    unsafe impl NSURLSessionDelegate for Night {
        /// Everything that woke the app is told: it may sleep on, once it has looked.
        #[unsafe(method(URLSessionDidFinishEventsForBackgroundURLSession:))]
        fn all_told(&self, _of: &NSURLSession) {
            if !LOOKS.get() {
                sleeps_on();
            }
        }
    }

    unsafe impl NSURLSessionTaskDelegate for Night {
        #[unsafe(method(URLSession:task:didCompleteWithError:))]
        fn ended(&self, _of: &NSURLSession, _it: &NSURLSessionTask, why: Option<&NSError>) {
            // (-999: called off, as soon as the app is looked at.)
            if let Some(why) = why.filter(|why| why.code() != -999) {
                eprintln!("night: it broke off: {} {}", why.domain(), why.code());
                begins(LATER);
            }
        }
    }

    unsafe impl NSURLSessionDownloadDelegate for Night {
        #[unsafe(method(URLSession:downloadTask:didFinishDownloadingToURL:))]
        fn came(&self, _of: &NSURLSession, it: &NSURLSessionDownloadTask, _to: &NSURL) {
            let status = it.response().and_then(|said| said.downcast::<NSHTTPURLResponse>().ok()).map_or(0, |said| said.statusCode());
            eprintln!("night: the PC wakes the app ({status})");
            match status {
                200 => {}
                // (A door that stands open, and nobody behind it: he starts anew, or the PC is off.)
                500..=599 => return begins(LATER),
                // (A PC that knows nothing of this, or nobody who is logged in.)
                _ => return,
            }
            #[cfg(feature = "demo")]
            if let Some((at, _)) = pretended() {
                std::thread::spawn(move || _ = crate::wire::ask(&at, "GET", "/woken", None, std::time::Duration::from_secs(5)));
            }
            LOOKS.set(true);
            std::thread::spawn(|| {
                let was = alarms::known();
                alarms::looks(true);
                on_main(move || {
                    LOOKS.set(false);
                    // (Another lesson may follow. Where nothing new was heard it waits a while first: it would end at once again.)
                    begins(if alarms::known() != was { 0.0 } else { LATER });
                    sleeps_on();
                });
            });
        }
    }
);

thread_local! {
    /// What the phone wants to hear when the app is done with what it was woken for; and whether it still looks.
    static DONE: RefCell<Option<RcBlock<dyn Fn()>>> = const { RefCell::new(None) };
    static LOOKS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn sleeps_on() {
    if let Some(done) = DONE.take() {
        done.call(());
    }
}

fn session() -> Retained<NSURLSession> {
    let how = NSURLSessionConfiguration::backgroundSessionConfigurationWithIdentifier(&NSString::from_str(NAME));
    how.setSessionSendsLaunchEvents(true);
    how.setDiscretionary(false);
    how.setTimeoutIntervalForRequest(180.0);
    // SAFETY: a plain beginning of a plain object.
    let night: Retained<Night> = unsafe { msg_send![Night::alloc(), init] };
    // SAFETY: the queue of the main thread, where the object belongs.
    unsafe { NSURLSession::sessionWithConfiguration_delegate_delegateQueue(&how, Some(ProtocolObject::from_ref(&*night)), Some(&NSOperationQueue::mainQueue())) }
}

type Does = Box<dyn FnOnce(&NSURLSession) + Send>;

/// One thing after the other, on a thread of its own: the phone's download service may take its time, and nobody who touches the app is to
/// wait for it.
fn then(does: impl FnOnce(&NSURLSession) + Send + 'static) {
    static LINE: OnceLock<Mutex<Sender<Does>>> = OnceLock::new();
    let line = LINE.get_or_init(|| {
        let (to, from) = channel::<Does>();
        let _ = std::thread::Builder::new().name("night".into()).spawn(move || {
            let session = session();
            for does in from {
                autoreleasepool(|_| does(&session));
            }
        });
        Mutex::new(to)
    });
    let _ = line.lock().unwrap_or_else(|e| e.into_inner()).send(Box::new(does));
}

/// For a trial: a pretended PC beside the simulator, which hears when the app is woken.
#[cfg(feature = "demo")]
fn pretended() -> Option<(String, String)> {
    crate::app::kept("night_trial").filter(|at| !at.is_empty()).map(|at| (at, "none=1".into()))
}

/// The phone has woken the app for what it carried on meanwhile.
pub fn carried(done: RcBlock<dyn Fn()>) {
    eprintln!("night: the phone woke the app");
    DONE.set(Some(done));
    // (It hears what came as soon as it stands.)
    then(|_| {});
}

/// The app is looked at: it hears of everything by itself.
pub fn ends() {
    then(|session| ends_but(session, 0));
}

/// Every wait ends but this one.
fn ends_but(session: &NSURLSession, this: usize) {
    let all = RcBlock::new(move |all: NonNull<NSArray<NSURLSessionTask>>| {
        // SAFETY: a list that stands while this runs.
        unsafe { all.as_ref() }.iter().filter(|one| one.taskIdentifier() != this).for_each(|one| one.cancel());
    });
    // SAFETY: the block is kept until it is called.
    unsafe { session.getAllTasksWithCompletionHandler(&all) };
}

/// From now on the PC can wake the app, where an alarm is near and the PC is known to the world. (Begun while the app still stands in front:
/// what is begun later, an iPhone carries on only when it likes to.)
pub fn waits() {
    begins(0.0);
}

/// Where no wait stands (the last time the app was looked at no alarm was set), one begins.
pub fn stands_by() {
    then(|session| {
        let all = RcBlock::new(|all: NonNull<NSArray<NSURLSessionTask>>| {
            // SAFETY: a list that stands while this runs.
            if unsafe { all.as_ref() }.is_empty() {
                waits();
            }
        });
        // SAFETY: the block is kept until it is called.
        unsafe { session.getAllTasksWithCompletionHandler(&all) };
    });
}

/// … in so many seconds at the earliest.
fn begins(after: f64) {
    let Some(parts) = PARTS.get() else { return };
    then(move |session| {
        let world = parts.places.world();
        #[cfg(feature = "demo")]
        let world = pretended().or(world);
        let (Some((stamp, next)), Some((world, pass))) = (alarms::known(), world) else { return };
        // (None is set, or this is an iPad that rings with none.)
        if next == i64::MAX || !alarms::rings_here() {
            return;
        }
        let after = after.max((next - BEFORE - alarms::now() as i64) as f64 / 1000.0);
        let Some(url) = NSURL::URLWithString(&NSString::from_str(&format!("{world}/api/alarms/wait?stamp={stamp}"))) else { return };
        let asked = NSMutableURLRequest::requestWithURL(&url);
        asked.setValue_forHTTPHeaderField(Some(&NSString::from_str(&pass)), &NSString::from_str("Cookie"));
        let task = session.downloadTaskWithRequest(&asked);
        if after > 0.0 {
            task.setEarliestBeginDate(Some(&NSDate::dateWithTimeIntervalSinceNow(after)));
        }
        task.resume();
        ends_but(session, task.taskIdentifier());
        eprintln!("night: the PC may wake the app, from {after:.0} s on");
    });
}
