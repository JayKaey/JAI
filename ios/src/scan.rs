//! The pairing code, read by the phone's camera: AVFoundation's QR reader in a sheet of its own.
//! Every code of the PC's pairing window pairs (`pair::parse`), so Sir needs no link and no typing.

use crate::ui;
use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchQueueAttr, DispatchRetained};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, ProtocolObject};
use objc2::{sel, MainThreadMarker};
use objc2_av_foundation::{
    AVAuthorizationStatus, AVCaptureDevice, AVCaptureDeviceInput, AVCaptureMetadataOutput, AVCaptureMetadataOutputObjectsDelegate, AVCaptureSession,
    AVCaptureVideoPreviewLayer, AVLayerVideoGravityResizeAspectFill, AVMediaTypeVideo, AVMetadataObjectTypeQRCode,
};
use objc2_foundation::NSArray;
use objc2_ui_kit::{NSTextAlignment, UILabel, UIModalPresentationStyle, UIScreen, UIView, UIViewController};

pub struct Scanner {
    pub vc: Retained<UIViewController>,
    session: Retained<AVCaptureSession>,
    /// Starting and stopping the camera block for a moment: both run here, in order, off the
    /// main thread.
    queue: DispatchRetained<DispatchQueue>,
    /// What the scanner says under its frame ("That is not J.A.I.'s code.").
    pub note: Retained<UILabel>,
}

/// The session, handed to the scanner's own queue.
struct Session(Retained<AVCaptureSession>);
unsafe impl Send for Session {}

impl Session {
    fn run(self, on: bool) {
        unsafe {
            if on {
                self.0.startRunning()
            } else {
                self.0.stopRunning()
            }
        }
    }
}

impl Scanner {
    pub fn stop(&self) {
        let s = Session(self.session.clone());
        self.queue.exec_async(move || s.run(false));
    }
}

/// Whether the camera may be used: Some(true), Some(false) (refused), None (not asked yet).
pub fn allowed() -> Option<bool> {
    let video = unsafe { AVMediaTypeVideo }?;
    match unsafe { AVCaptureDevice::authorizationStatusForMediaType(video) } {
        AVAuthorizationStatus::Authorized => Some(true),
        AVAuthorizationStatus::NotDetermined => None,
        _ => Some(false),
    }
}

/// Asks iOS for the camera; `then(granted)` runs on the main thread.
pub fn ask(then: impl FnOnce(bool) + Send + 'static) {
    let Some(video) = (unsafe { AVMediaTypeVideo }) else { return then(false) };
    let cell = std::sync::Mutex::new(Some(then));
    let block = RcBlock::new(move |ok: Bool| {
        if let Some(f) = cell.lock().ok().and_then(|mut c| c.take()) {
            let ok = ok.as_bool();
            crate::app::on_main(move || f(ok));
        }
    });
    unsafe { AVCaptureDevice::requestAccessForMediaType_completionHandler(video, &block) };
}

/// The scanner's sheet, running: the camera's picture, a frame to aim with, what it reads, and
/// Close (`closeScan` to `target`). `reader` hears every code it sees.
pub fn open(mtm: MainThreadMarker, reader: &ProtocolObject<dyn AVCaptureMetadataOutputObjectsDelegate>, target: &AnyObject) -> Result<Scanner, String> {
    let session = unsafe {
        let video = AVMediaTypeVideo.ok_or("This iPhone offers no camera.")?;
        let device = AVCaptureDevice::defaultDeviceWithMediaType(video).ok_or("This iPhone has no camera J.A.I. can use: paste the link instead.")?;
        let input = AVCaptureDeviceInput::deviceInputWithDevice_error(&device).map_err(|e| e.localizedDescription().to_string())?;
        let session = AVCaptureSession::new();
        let output = AVCaptureMetadataOutput::new();
        if !session.canAddInput(&input) || !session.canAddOutput(&output) {
            return Err("The camera is busy: close the other app that uses it.".into());
        }
        session.addInput(&input);
        session.addOutput(&output);
        output.setMetadataObjectsDelegate_queue(Some(reader), Some(DispatchQueue::main()));
        // (Only once the output is in the session does it offer its types; asking for one it does
        // not offer throws.)
        let qr = AVMetadataObjectTypeQRCode;
        if !output.availableMetadataObjectTypes().containsObject(qr) {
            return Err("This camera cannot read codes.".into());
        }
        output.setMetadataObjectTypes(Some(&NSArray::from_slice(&[qr])));
        session
    };

    let screen = UIScreen::mainScreen(mtm).bounds();
    let (w, h) = (screen.size.width, screen.size.height);
    let vc = UIViewController::new(mtm);
    vc.setModalPresentationStyle(UIModalPresentationStyle::FullScreen);
    let root = UIView::new(mtm);
    root.setFrame(screen);
    root.setBackgroundColor(Some(&ui::rgba((0.0, 0.0, 0.0), 1.0)));
    vc.setView(Some(&root));
    let preview = unsafe { AVCaptureVideoPreviewLayer::layerWithSession(&session) };
    if let Some(fill) = unsafe { AVLayerVideoGravityResizeAspectFill } {
        unsafe { preview.setVideoGravity(fill) };
    }
    preview.setFrame(screen);
    root.layer().addSublayer(&preview);

    // The aim: four corner ticks round a square in the middle, the title above, the note below.
    let side = (w * 0.7).min(320.0);
    let (x, y) = ((w - side) / 2.0, (h - side) / 2.0 - 40.0);
    let aim = ui::shape(None, Some((ui::ACCENT, 1.0)), 2.0);
    aim.setPath(Some(&ui::corners(x, y, side, side * 0.14).CGPath()));
    root.layer().addSublayer(&aim);
    let title = ui::caps(mtm, "Scan the pairing code", "Michroma-Regular", 11.0, ui::ACCENT, 1.0, ui::rect(20.0, y - 48.0, w - 40.0, 18.0));
    title.setTextAlignment(NSTextAlignment::Center);
    root.addSubview(&title);
    let note = ui::text(mtm, "Point the camera at a code in J.A.I.'s pairing window on your PC.", 15.0, 0.95);
    note.setTextAlignment(NSTextAlignment::Center);
    ui::fit(&note, 28.0, y + side + 22.0, w - 56.0);
    root.addSubview(&note);
    root.addSubview(&ui::key(mtm, "Close", ui::rect(20.0, h - 116.0, w - 40.0, 50.0), false, target, sel!(closeScan)));

    let queue = DispatchQueue::new("jai.scanner", DispatchQueueAttr::SERIAL);
    let run = Session(session.clone());
    queue.exec_async(move || run.run(true));
    Ok(Scanner { vc, session, queue, note })
}
