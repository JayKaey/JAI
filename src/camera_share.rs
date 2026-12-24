//! "J.A.I. Camera": the webcam once more, for another program. Linux gives a webcam's pictures
//! to one program at a time, so a video call finds it taken while he watches. The kernel can
//! make a second webcam (its module `v4l2loopback`, set up once with Sir's password: `set_up`);
//! he hands every picture on to it just as the real one sent it, not decoded and not looked at.
//! While a program takes them and he is not watching, he reads the webcam for that alone.
use super::{
    platform::{self, every_node, ioc, ioctl, open, Form, Format, FORMS, MJPEG, S_FMT},
    READER, SHARED, WANTED,
};
use std::{
    os::fd::{AsRawFd, OwnedFd},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, MutexGuard, OnceLock,
    },
    thread::Thread,
    time::Duration,
};

/// linux/videodev2.h: the side of the second webcam its pictures are written into.
const OUTPUT: u32 = 2;
/// v4l2loopback.h: the event that says whether a program takes them (`v4l2_event`'s `u`).
const USAGE: u32 = 0x10E0_0001;
const SUBSCRIBE: libc::c_ulong = ioc(1, 90, 32);
const NEXT_EVENT: libc::c_ulong = ioc(2, 89, 136);

/// The second webcam's node, opened for writing, and how its pictures look.
struct Out {
    node: OwnedFd,
    form: Form,
    blank: Vec<u8>,
}

static OUT: Mutex<Option<Out>> = Mutex::new(None);
/// A program takes its pictures right now.
static USED: AtomicBool = AtomicBool::new(false);
/// The webcam whose pictures it gets, and whether that is another one since `carry` last looked.
static WEBCAM: Mutex<Option<String>> = Mutex::new(None);
static CHANGED: AtomicBool = AtomicBool::new(false);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Hands on the pictures of `webcam`, when the second webcam is there. Called again when Sir
/// chose another one, or has just set the second one up.
pub fn start(webcam: Option<String>) {
    static CARRIER: OnceLock<Option<Thread>> = OnceLock::new();
    *lock(&WEBCAM) = webcam;
    CHANGED.store(true, Ordering::Release);
    if let Some(carrier) = CARRIER.get_or_init(|| std::thread::Builder::new().name("jai-camera-share".into()).spawn(carry).map(|h| h.thread().clone()).ok()) {
        carrier.unpark();
    }
}

/// Whether other programs find the second webcam.
pub fn is_there() -> bool {
    lock(&OUT).is_some()
}

fn carry() {
    loop {
        CHANGED.store(false, Ordering::Release);
        if let Err(e) = hand_on() {
            tracing::warn!("[camera] {SHARED} is not there for other programs: {e}");
        }
        lock(&OUT).take();
        while !CHANGED.load(Ordering::Acquire) {
            std::thread::park();
        }
    }
}

/// Until another webcam is chosen (`start`); at once when there is no second webcam here.
fn hand_on() -> Result<(), String> {
    let Some((path, ..)) = every_node().into_iter().find(|(_, name, _)| name == SHARED) else { return Ok(()) };
    let mut webcam = lock(&WEBCAM).clone();
    let form = webcam.as_deref().and_then(platform::form).unwrap_or(FORMS[0]);
    let node = open(&path, libc::O_NONBLOCK)?;
    ioctl(&node, S_FMT, &mut Format::of(OUTPUT, form)).map_err(|e| e.to_string())?;
    let out = Out { node: node.try_clone().map_err(|e| e.to_string())?, form, blank: blank(form) };
    // (From its first picture on, programs list it as a webcam.)
    out.show(&out.blank);
    *lock(&OUT) = Some(out);
    ioctl(&node, SUBSCRIBE, &mut [USAGE, 0, 1, 0, 0, 0, 0, 0]).map_err(|e| e.to_string())?;
    tracing::info!("[camera] {SHARED} is there for other programs ({}x{})", form.1, form.2);
    while used(&node) || !CHANGED.load(Ordering::Acquire) {
        if used(&node) {
            // (Sir takes another webcam, or none, in the middle of a call: the old one is not
            // shown any more. One whose pictures have another form is shown after the call.)
            let chosen = lock(&WEBCAM).clone();
            if webcam != chosen {
                webcam = chosen;
                if let Some(out) = lock(&OUT).as_ref() {
                    out.show(&out.blank);
                }
            }
            // (Whoever reads the webcam already hands its pictures on: `pass`.)
            if let (Some(webcam), Ok(_reader)) = (webcam.as_deref(), READER.try_lock()) {
                let _ = platform::capture(0, Some(webcam), &mut |_, _| used(&node) && !WANTED.load(Ordering::Acquire) && lock(&WEBCAM).as_deref() == Some(webcam));
            }
            std::thread::sleep(Duration::from_millis(250));
        } else {
            let mut event = libc::pollfd { fd: node.as_raw_fd(), events: libc::POLLPRI, revents: 0 };
            // SAFETY: one valid pollfd.
            unsafe { libc::poll(&mut event, 1, 1000) };
        }
    }
    Ok(())
}

/// Whether a program takes the pictures. After the last one it stays black: nobody finds an old
/// picture of Sir there.
fn used(node: &OwnedFd) -> bool {
    let mut event = [0u32; 34];
    while ioctl(node, NEXT_EVENT, &mut event).is_ok() {
        let (on, out) = (event[0] == USAGE && event[2] != 0, lock(&OUT));
        if USED.swap(on, Ordering::AcqRel) != on {
            tracing::info!("[camera] {}", if on { "Another program takes the pictures of J.A.I. Camera" } else { "No program takes the pictures of J.A.I. Camera any more" });
        }
        if let Some(out) = out.as_ref().filter(|_| !on) {
            out.show(&out.blank);
        }
    }
    USED.load(Ordering::Acquire)
}

impl Out {
    fn show(&self, picture: &[u8]) {
        // SAFETY: a live descriptor and a buffer of the length given.
        unsafe { libc::write(self.node.as_raw_fd(), picture.as_ptr().cast(), picture.len()) };
    }
}

/// A picture a webcam just sent: that of the chosen one goes on, of another one none.
pub(super) fn pass(webcam: &str, form: Form, picture: &[u8]) {
    if USED.load(Ordering::Acquire) && lock(&WEBCAM).as_deref() == Some(webcam) {
        let out = lock(&OUT);
        if let Some(out) = out.as_ref().filter(|out| out.form == form && USED.load(Ordering::Acquire)) {
            out.show(picture);
        }
    }
}

fn blank((kind, width, height): Form) -> Vec<u8> {
    if kind != MJPEG {
        return [16, 128].repeat((width * height) as usize);
    }
    let mut jpeg = std::io::Cursor::new(Vec::new());
    let _ = image::RgbImage::new(width, height).write_to(&mut jpeg, image::ImageFormat::Jpeg);
    jpeg.into_inner()
}

/// What root does once, for good: the second webcam at every start from now on (and one more
/// beside it, for a program that brings a virtual webcam of its own, as OBS does).
const MAKE: &str = r#"set -e
echo 'options v4l2loopback devices=2 video_nr=42,43 exclusive_caps=1,1 card_label="J.A.I. Camera,Virtual Camera"' > /etc/modprobe.d/jai-camera.conf
echo v4l2loopback > /etc/modules-load.d/jai-camera.conf
modprobe -r v4l2loopback || true
modprobe v4l2loopback"#;

/// Makes the second webcam. The system's own window asks Sir for his password.
pub async fn set_up() -> Result<(), String> {
    if is_there() {
        return Ok(());
    }
    let has = tokio::process::Command::new("modinfo").arg("v4l2loopback").output().await;
    if !has.is_ok_and(|o| o.status.success()) {
        return Err("Linux needs its module v4l2loopback for that, from the package v4l2loopback-dkms.".into());
    }
    let made = tokio::process::Command::new("pkexec").args(["sh", "-c", MAKE]).output().await.map_err(|e| format!("The password window did not open: {e}"))?;
    if !made.status.success() {
        tracing::warn!("[camera] {SHARED} was not made ({}): {}", made.status, String::from_utf8_lossy(&made.stderr).trim());
        return Err(match made.status.code() {
            Some(126 | 127) => "Without your password I can't set it up. Nothing changed.".into(),
            _ => "Linux could not make the second webcam. The log says why.".into(),
        });
    }
    // (The session may open it once udev has seen it.)
    for _ in 0..20 {
        let webcam = lock(&WEBCAM).clone();
        start(webcam);
        tokio::time::sleep(Duration::from_millis(250)).await;
        if is_there() {
            return Ok(());
        }
    }
    Err("The second webcam is made, but I can't open it yet. It will be there after a restart.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_second_webcam_starts_black_in_the_webcams_own_form() {
        let jpeg = blank((MJPEG, 64, 48));
        let picture = image::load_from_memory(&jpeg).unwrap().into_rgb8();
        assert_eq!(picture.dimensions(), (64, 48));
        assert!(picture.pixels().all(|p| p.0.iter().all(|c| *c < 4)));
        assert_eq!(blank((0, 2, 2)), [16, 128, 16, 128, 16, 128, 16, 128]);
        assert_eq!((SUBSCRIBE, NEXT_EVENT), (0x4020_565A, 0x8088_5659));
    }

    #[test]
    fn nothing_from_outside_reaches_the_root_command() {
        assert!(MAKE.contains(SHARED) && !MAKE.contains('$') && !MAKE.contains('{'));
        pass("Max Mustermann's webcam", FORMS[0], &[1, 2, 3]);
        assert!(!is_there());
    }
}
