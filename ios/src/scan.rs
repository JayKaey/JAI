//! The camera reads a code: what it sees fills the screen until one is in it.

use crate::app::{mtm, present};
use crate::screens::{self, face, text, BODY};
use dispatch2::DispatchQueue;
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyObject, NSObjectProtocol, ProtocolObject};
use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadOnly, Message};
use objc2_av_foundation::*;
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSArray, NSNotificationCenter};
use objc2_ui_kit::*;
use std::cell::Cell;

/// The camera on its way to a thread of its own: it takes its time to begin and to end.
struct Sees(Retained<AVCaptureSession>);
// SAFETY: Apple wants it begun and ended away from the main thread; nothing else touches it meanwhile.
unsafe impl Send for Sees {}

impl Sees {
    fn runs(self, does: bool) {
        let _ = std::thread::Builder::new().name("camera".into()).spawn(move || {
            let sees = self;
            // SAFETY: as above.
            unsafe { if does { sees.0.startRunning() } else { sees.0.stopRunning() } }
        });
    }
}

pub struct Parts {
    sees: Retained<AVCaptureSession>,
    shows: Retained<AVCaptureVideoPreviewLayer>,
    says: Retained<UILabel>,
    ends: Retained<UIButton>,
    read: Cell<bool>,
}

define_class!(
    // SAFETY: one of Apple's pages, asked and answered on the main thread alone.
    #[unsafe(super(UIViewController))]
    #[thread_kind = MainThreadOnly]
    #[name = "JaiScan"]
    #[ivars = Parts]
    pub struct Scan;

    unsafe impl NSObjectProtocol for Scan {}

    impl Scan {
        #[unsafe(method(viewDidLoad))]
        fn is_there(&self) {
            // SAFETY: Apple's own beginning of it.
            let _: () = unsafe { msg_send![super(self), viewDidLoad] };
            let (Some(view), parts) = (self.view(), self.ivars()) else { return };
            view.setBackgroundColor(Some(&UIColor::blackColor()));
            view.layer().addSublayer(&parts.shows);
            parts.says.setText(Some(&text("Point the camera at the code")));
            parts.says.setTextAlignment(NSTextAlignment::Center);
            let look = screens::Look::now();
            parts.ends.setImage_forState(UIImage::systemImageNamed(&text("xmark.circle.fill")).as_deref(), UIControlState::Normal);
            parts.ends.setAccessibilityLabel(Some(&text("Close")), mtm());
            // SAFETY: plain colours, a face, and a message this page has; it outlives its key.
            unsafe {
                parts.says.setTextColor(Some(&look.ink));
                parts.says.setFont(Some(&face(BODY, 17.0)));
                parts.ends.setTintColor(Some(&look.ink));
                parts.ends.addTarget_action_forControlEvents(Some(self), sel!(ends:), UIControlEvents::TouchUpInside);
            }
            view.addSubview(&parts.says);
            view.addSubview(&parts.ends);
            // (Turned half round it keeps its size, and nothing is laid out anew by itself.)
            // SAFETY: this page has that method, and Apple forgets it with the page.
            unsafe { NSNotificationCenter::defaultCenter().addObserver_selector_name_object(self, sel!(turned:), Some(UIApplicationDidChangeStatusBarOrientationNotification), None) };
            Sees(parts.sees.clone()).runs(true);
        }
        #[unsafe(method(viewDidLayoutSubviews))]
        fn is_laid(&self) {
            // SAFETY: as above.
            let _: () = unsafe { msg_send![super(self), viewDidLayoutSubviews] };
            let (Some(view), parts) = (self.view(), self.ivars()) else { return };
            let (all, free) = (view.bounds(), view.safeAreaInsets());
            parts.shows.setFrame(all);
            // (The camera lies across the device: what it shows stands as the device is held.)
            let held = view.window().and_then(|w| w.windowScene()).map(|scene| scene.interfaceOrientation());
            let angle = match held {
                Some(UIInterfaceOrientation::LandscapeRight) => 0.0,
                Some(UIInterfaceOrientation::LandscapeLeft) => 180.0,
                Some(UIInterfaceOrientation::PortraitUpsideDown) => 270.0,
                _ => 90.0,
            };
            // SAFETY: plain messages of the line between the camera and its picture, the second only where the first says it may.
            unsafe {
                if let Some(line) = parts.shows.connection().filter(|line| line.isVideoRotationAngleSupported(angle)) {
                    line.setVideoRotationAngle(angle);
                }
            }
            parts.ends.setFrame(CGRect::new(CGPoint::new(all.size.width - free.right - 60.0, free.top + 8.0), CGSize::new(48.0, 48.0)));
            parts.says.setFrame(CGRect::new(CGPoint::new(20.0, all.size.height - free.bottom - 70.0), CGSize::new(all.size.width - 40.0, 30.0)));
        }
        #[unsafe(method(viewDidDisappear:))]
        fn went(&self, animated: bool) {
            // SAFETY: as above.
            let _: () = unsafe { msg_send![super(self), viewDidDisappear: animated] };
            Sees(self.ivars().sees.clone()).runs(false);
        }
        #[unsafe(method(turned:))]
        fn turned(&self, _note: Option<&AnyObject>) {
            self.view().inspect(|view| view.setNeedsLayout());
        }
        #[unsafe(method(ends:))]
        fn ends(&self, _key: Option<&AnyObject>) {
            self.dismissViewControllerAnimated_completion(true, None);
        }
    }

    unsafe impl AVCaptureMetadataOutputObjectsDelegate for Scan {
        #[unsafe(method(captureOutput:didOutputMetadataObjects:fromConnection:))]
        fn reads(&self, _from: &AVCaptureMetadataOutput, all: &NSArray<AVMetadataObject>, _by: &AVCaptureConnection) {
            let code = all.to_vec().into_iter().find_map(|one| {
                // SAFETY: plain readings of what the camera found.
                let (kind, one) = (unsafe { one.r#type() }.to_string(), one.downcast::<AVMetadataMachineReadableCodeObject>().ok()?);
                Some((unsafe { one.stringValue() }?.to_string(), kind))
            });
            let Some((value, kind)) = code.filter(|_| !self.ivars().read.replace(true)) else { return };
            crate::device::tap();
            self.dismissViewControllerAnimated_completion(true, None);
            screens::scanned(&value, &kind);
        }
    }
);

/// Opens it. (The phone asks Sir for its camera the first time.)
pub fn opens() {
    // SAFETY: Apple's own way to its camera: what comes into it, and what it is asked for; all of it on the main thread.
    let sees = unsafe {
        let camera = AVMediaTypeVideo.and_then(|video| AVCaptureDevice::defaultDeviceWithMediaType(video));
        let Some(Ok(from)) = camera.map(|camera| AVCaptureDeviceInput::deviceInputWithDevice_error(&camera)) else { return screens::says("The camera is not available here.") };
        let (sees, to) = (AVCaptureSession::new(), AVCaptureMetadataOutput::new());
        if !sees.canAddInput(&from) || !sees.canAddOutput(&to) {
            return screens::says("The camera is not available here.");
        }
        sees.addInput(&from);
        sees.addOutput(&to);
        let parts = Parts { shows: AVCaptureVideoPreviewLayer::layerWithSession(&sees), sees, says: UILabel::new(mtm()), ends: UIButton::buttonWithType(UIButtonType::System, mtm()), read: Cell::new(false) };
        if let Some(fills) = AVLayerVideoGravityResizeAspectFill {
            parts.shows.setVideoGravity(fills);
        }
        let this: Allocated<Scan> = Scan::alloc(mtm());
        let this: Retained<Scan> = msg_send![super(this.set_ivars(parts)), init];
        to.setMetadataObjectsDelegate_queue(Some(ProtocolObject::from_ref(&*this)), Some(DispatchQueue::main()));
        // (Codes have names like "org.iso.QRCode"; it finds faces and cats as well.)
        let codes: Vec<_> = to.availableMetadataObjectTypes().to_vec().into_iter().filter(|kind| kind.to_string().contains('.')).collect();
        to.setMetadataObjectTypes(Some(&NSArray::from_retained_slice(&codes)));
        this
    };
    sees.setModalPresentationStyle(UIModalPresentationStyle::FullScreen);
    present(&Retained::into_super(sees.retain()));
}
